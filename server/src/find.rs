// Search on the mail servers themselves, however old the mail, as the Mac app does
// (app/src/search.rs). The iPhone's search used to see only the mail the sync keeps (the last
// 30 days by default): "hitachi" found nothing on the iPhone and everything on the Mac.
//
// Read-only on the server: folders are opened with EXAMINE and mail read with BODY.PEEK. A mail
// found here and not already kept is stored with `found` set: search shows it, the reader opens
// it like any other, folder lists never show it, and the sync drops it after a week.
use crate::fetch::{connect, parse, Imap, Session};
use crate::App;
use std::collections::HashSet;

/// Newest matches taken from one folder.
const PER_FOLDER: usize = 30;

/// The database ids of the mail the servers found for these words, across every mailbox of
/// the user. A mailbox that can't be reached is skipped: the search still answers.
pub fn search(app: &App, user: i64, words: &[String]) -> HashSet<i64> {
    let boxes: Vec<(i64, Imap, Vec<u8>)> = {
        let db = app.db.lock().unwrap();
        db.prepare("SELECT id, host, port, username, pw_sealed FROM mailboxes WHERE user_id = ?1 AND status IS NOT 'auth_failed'")
            .and_then(|mut q| {
                q.query_map([user], |r| {
                    Ok((r.get(0)?, Imap { host: r.get(1)?, port: r.get::<_, i64>(2)? as u16, username: r.get(3)? }, r.get::<_, Vec<u8>>(4)?))
                })?
                .collect()
            })
            .unwrap_or_default()
    };
    let mut ids = HashSet::new();
    for (mailbox, imap, sealed) in boxes {
        let Ok(pw) = app.key.open(&sealed) else { continue };
        match one_mailbox(app, mailbox, &imap, &String::from_utf8_lossy(&pw), words) {
            Ok(found) => ids.extend(found),
            Err(e) => println!("[mailbox {mailbox}] search: {e}"),
        }
    }
    ids
}

fn one_mailbox(app: &App, mailbox: i64, imap: &Imap, password: &str, words: &[String]) -> Result<Vec<i64>, String> {
    let mut s = connect(imap, password)?;
    let list = crate::actions::boxes(&mut s);
    let gmail = s.capabilities().map(|c| c.has_str("X-GM-EXT-1")).unwrap_or(false);
    let mut ids = Vec::new();
    for folder in crate::actions::FOLDERS {
        let Some(name) = crate::actions::pick(&list, folder) else { continue };
        let all_mail = crate::actions::is_all_mail(&list, &name);
        // Gmail's All Mail also holds the Inbox and Sent mail: as in the sync, only the rest.
        if all_mail && !gmail {
            continue;
        }
        let Some(query) = criteria(words, gmail, all_mail) else { return Ok(ids) };
        match one_folder(app, mailbox, &mut s, folder, &name, &query) {
            Ok(found) => ids.extend(found),
            Err(e) => println!("[mailbox {mailbox}] search {folder}: {e}"),
        }
    }
    let _ = s.logout();
    Ok(ids)
}

/// The IMAP search for all the words. Gmail: its own search, like its web app. Elsewhere: each
/// word anywhere in the mail (TEXT). Only plain letters are sent: a word with accents is
/// searched by its longest plain piece, and dropped if none is 3 letters long.
fn criteria(words: &[String], gmail: bool, all_mail: bool) -> Option<String> {
    let plain: Vec<String> = words.iter().filter_map(|w| ascii_piece(w)).collect();
    if plain.is_empty() {
        return None;
    }
    Some(if gmail {
        let extra = if all_mail { " -in:inbox -in:sent -in:drafts" } else { "" };
        format!("X-GM-RAW {}", quoted(&format!("{}{extra}", plain.join(" "))))
    } else {
        plain.iter().map(|w| format!("TEXT {}", quoted(w))).collect::<Vec<_>>().join(" ")
    })
}

fn ascii_piece(w: &str) -> Option<String> {
    if w.is_ascii() {
        return Some(w.to_string());
    }
    let best = w.split(|c: char| !c.is_ascii()).max_by_key(|p| p.len()).unwrap_or("");
    (best.len() >= 3).then(|| best.to_string())
}

fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The newest matches of one folder: the ones already here by id, the others fetched and kept.
fn one_folder(app: &App, mailbox: i64, s: &mut Session, folder: &str, name: &str, query: &str) -> Result<Vec<i64>, String> {
    s.examine(name).map_err(|e| format!("Can't open {name}: {e}"))?;
    let mut uids: Vec<u32> = s.uid_search(query).map_err(|e| format!("Search failed: {e}"))?.into_iter().collect();
    uids.sort_unstable();
    let newest: Vec<u32> = uids.into_iter().rev().take(PER_FOLDER).collect();
    if newest.is_empty() {
        return Ok(Vec::new());
    }
    let id_of = |uid: u32| -> Option<i64> {
        app.db
            .lock()
            .unwrap()
            .query_row("SELECT id FROM messages WHERE mailbox_id = ?1 AND folder = ?2 AND uid = ?3", rusqlite::params![mailbox, folder, uid], |r| r.get(0))
            .ok()
    };
    let mut ids = Vec::new();
    let mut missing = Vec::new();
    for uid in newest {
        match id_of(uid) {
            Some(id) => ids.push(id),
            None => missing.push(uid),
        }
    }
    if missing.is_empty() {
        return Ok(ids);
    }
    let set = missing.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(",");
    let fetches = s.uid_fetch(set, "(UID FLAGS INTERNALDATE BODY.PEEK[])").map_err(|e| format!("Download failed: {e}"))?;
    let now = crate::db::now();
    let db = app.db.lock().unwrap();
    for m in fetches.iter().filter_map(parse) {
        let k = &app.key;
        let (from_name, from_addr, to, subject, preview) =
            (k.seal_str(&m.from_name), k.seal_str(&m.from_addr), k.seal_str(&m.to), k.seal_str(&m.subject), k.seal_str(&m.preview));
        let n = db
            .execute(
                // A new id each time, never one a deleted mail had (as fetch.rs).
                "INSERT OR IGNORE INTO messages (id, mailbox_id, folder, uid, from_name, from_addr, to_addr, subject, date, preview, unread, raw_sealed, starred, bulk, found)
                 VALUES ((SELECT MAX(i.last, IFNULL((SELECT MAX(id) FROM messages), 0)) + 1 FROM ids i), ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                rusqlite::params![mailbox, folder, m.uid, from_name, from_addr, to, subject, m.date, preview, m.unread, k.seal(&m.raw), m.starred, m.bulk, now],
            )
            .unwrap_or(0);
        if n > 0 {
            let id = db.last_insert_rowid();
            let _ = db.execute("UPDATE ids SET last = ?1", [id]);
            ids.push(id);
        }
    }
    Ok(ids)
}
