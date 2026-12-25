// Fetching mail: each mailbox's Inbox, Sent, Drafts, Archive, Trash and Spam, over IMAP,
// every few minutes and right after its password changes. Same calls as the Mac app
// (app/src/sync.rs).
use crate::App;
use std::collections::{HashMap, HashSet};

/// The sync settings of a mailbox's owner: (check every N minutes, days kept, most messages).
/// Same choices and defaults as the Mac app (app/src/sync.rs SyncSettings): 5, 30, 250.
pub fn settings_of(db: &rusqlite::Connection, mailbox: i64) -> (i64, i64, i64) {
    db.query_row(
        "SELECT s.interval_minutes, s.days, s.max_messages FROM mailboxes b JOIN sync_settings s ON s.user_id = b.user_id WHERE b.id = ?1",
        [mailbox],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .unwrap_or((5, 30, 250))
}

pub struct Imap {
    pub host: String,
    pub port: u16,
    pub username: String,
}

pub(crate) type Session = imap::Session<native_tls::TlsStream<std::net::TcpStream>>;

/// Connect with a time limit: each address gets 10 s, IPv4 first (from this server, IPv6 to
/// some mail hosts hangs), and a server that stops answering is dropped after 60 s.
pub fn connect(a: &Imap, password: &str) -> Result<Session, String> {
    use std::net::ToSocketAddrs;
    use std::time::Duration;
    let fail = |e: String| format!("Couldn't reach {}:{} — {e}", a.host, a.port);
    let mut addrs: Vec<std::net::SocketAddr> = (a.host.as_str(), a.port).to_socket_addrs().map_err(|e| fail(e.to_string()))?.collect();
    addrs.sort_by_key(|x| x.is_ipv6());
    let mut last = "no address".to_string();
    let mut tcp = None;
    for addr in addrs {
        match std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(10)) {
            Ok(t) => {
                tcp = Some(t);
                break;
            }
            Err(e) => last = format!("{addr}: {e}"),
        }
    }
    let tcp = tcp.ok_or_else(|| fail(last))?;
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = tcp.set_write_timeout(Some(Duration::from_secs(60)));
    let tls = native_tls::TlsConnector::builder().build().map_err(|e| e.to_string())?;
    let stream = tls.connect(a.host.as_str(), tcp).map_err(|e| fail(e.to_string()))?;
    let mut client = imap::Client::new(stream);
    client.read_greeting().map_err(|e| fail(e.to_string()))?;
    client.login(&a.username, password).map_err(|e| format!("Sign-in refused: {}", e.0))
}

/// The IMAP server of well-known providers (TLS, port 993).
pub fn guess_server(email: &str) -> Option<&'static str> {
    let domain = email.rsplit('@').next()?.to_lowercase();
    Some(match domain.as_str() {
        "gmail.com" | "googlemail.com" => "imap.gmail.com",
        "outlook.com" | "hotmail.com" | "live.com" | "msn.com" => "outlook.office365.com",
        "icloud.com" | "me.com" | "mac.com" => "imap.mail.me.com",
        "yahoo.com" | "yahoo.fr" => "imap.mail.yahoo.com",
        "fastmail.com" | "fastmail.fm" => "imap.fastmail.com",
        "ik.me" | "etik.com" | "ikmail.com" | "targz.fr" => "mail.infomaniak.com",
        _ => return None,
    })
}

pub(crate) struct New {
    pub uid: u32,
    pub from_name: String,
    pub from_addr: String,
    pub to: String,
    pub subject: String,
    pub date: i64,
    pub preview: String,
    pub unread: bool,
    pub starred: bool,
    pub bulk: bool,
    pub raw: Vec<u8>,
}

/// Mail sent to a list: it has an unsubscribe link or a Precedence header. Same test as the Mac.
pub fn is_bulk(msg: &mail_parser::Message) -> bool {
    msg.header("List-Unsubscribe").is_some() || msg.header("Precedence").is_some()
}

pub(crate) fn parse(f: &imap::types::Fetch) -> Option<New> {
    let uid = f.uid?;
    let raw = f.body().unwrap_or_default();
    let msg = mail_parser::MessageParser::default().parse(raw)?;
    let (from_name, from_addr) = msg
        .from()
        .and_then(|a| a.first())
        .map(|x| {
            let addr = x.address().unwrap_or("").to_lowercase();
            let name = x.name().map(|n| n.to_string()).unwrap_or_else(|| addr.split('@').next().unwrap_or("").to_string());
            (name, addr)
        })
        .unwrap_or_else(|| ("(unknown sender)".into(), String::new()));
    // Who it went to (To and Cc), lower case, comma-separated.
    let to = [msg.to(), msg.cc()]
        .into_iter()
        .flatten()
        .flat_map(|a| a.iter())
        .filter_map(|x| x.address())
        .map(|a| a.trim().to_lowercase())
        .filter(|a| !a.is_empty())
        .collect::<Vec<_>>()
        .join(",");
    let date = f.internal_date().map(|d| d.timestamp()).or_else(|| msg.date().map(|d| d.to_timestamp())).unwrap_or_else(crate::db::now);
    let text = msg.body_text(0).map(|t| t.to_string()).unwrap_or_default();
    let preview: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect();
    Some(New {
        uid,
        from_name,
        from_addr,
        to,
        subject: msg.subject().unwrap_or("(no subject)").to_string(),
        date,
        preview,
        unread: !f.flags().iter().any(|x| matches!(x, imap::types::Flag::Seen)),
        starred: f.flags().iter().any(|x| matches!(x, imap::types::Flag::Flagged)),
        bulk: is_bulk(&msg),
        raw: raw.to_vec(),
    })
}

/// Fetch one mailbox now. A refused password marks it 'auth_failed': it waits for a new one.
pub fn sync_mailbox(app: &App, id: i64) {
    let row = {
        let db = app.db.lock().unwrap();
        db.query_row("SELECT host, port, username, pw_sealed FROM mailboxes WHERE id = ?1", [id], |r| {
            Ok((Imap { host: r.get(0)?, port: r.get::<_, i64>(1)? as u16, username: r.get(2)? }, r.get::<_, Vec<u8>>(3)?))
        })
    };
    let Ok((imap, sealed)) = row else { return };
    let result = app.key.open(&sealed).and_then(|pw| fetch_all(app, id, &imap, &String::from_utf8_lossy(&pw)));
    let db = app.db.lock().unwrap();
    let _ = match result {
        Ok(n) => {
            if n > 0 {
                println!("[mailbox {id}] {n} new");
            }
            db.execute("UPDATE mailboxes SET status = 'ok', last_error = NULL, last_sync = ?2 WHERE id = ?1", rusqlite::params![id, crate::db::now()])
        }
        Err(e) => {
            println!("[mailbox {id}] {e}");
            let status = if e.starts_with("Sign-in refused") { "auth_failed" } else { "error" };
            db.execute("UPDATE mailboxes SET status = ?2, last_error = ?3 WHERE id = ?1", rusqlite::params![id, status, e])
        }
    };
}

/// Every folder of the mailbox, in one connection. The Inbox failing fails the whole fetch;
/// another folder failing is only logged, and a folder the server doesn't have is skipped.
fn fetch_all(app: &App, id: i64, imap: &Imap, password: &str) -> Result<usize, String> {
    let mut s = connect(imap, password)?;
    let list = crate::actions::boxes(&mut s);
    let gmail_search = s.capabilities().map(|c| c.has_str("X-GM-EXT-1")).unwrap_or(false);
    let mut added = 0;
    for folder in crate::actions::FOLDERS {
        let Some(name) = crate::actions::pick(&list, folder) else {
            let _ = app.db.lock().unwrap().execute("DELETE FROM folders WHERE mailbox_id = ?1 AND folder = ?2", rusqlite::params![id, folder]);
            continue;
        };
        // Gmail's archive is All Mail, which also holds the Inbox and Sent mail: only what is
        // in neither is archived. Without Gmail's search, it would be every mail twice.
        let only = if crate::actions::is_all_mail(&list, &name) {
            if !gmail_search {
                continue;
            }
            " X-GM-RAW \"-in:inbox -in:sent -in:drafts\""
        } else {
            ""
        };
        if folder != "inbox" {
            let _ = app.db.lock().unwrap().execute(
                "INSERT INTO folders (mailbox_id, folder, name) VALUES (?1, ?2, ?3) ON CONFLICT(mailbox_id, folder) DO UPDATE SET name = ?3",
                rusqlite::params![id, folder, name],
            );
        }
        match fetch_folder(app, id, &mut s, folder, &name, only) {
            Ok(n) => added += n,
            Err(e) if folder == "inbox" => {
                let _ = s.logout();
                return Err(e);
            }
            Err(e) => println!("[mailbox {id}] {folder}: {e}"),
        }
    }
    let _ = s.logout();
    Ok(added)
}

/// One folder: the new mail in, flags refreshed, and the mail no longer in it out.
/// `only` narrows the server search (Gmail's archive).
fn fetch_folder(app: &App, id: i64, s: &mut Session, folder: &str, name: &str, only: &str) -> Result<usize, String> {
    s.select(name).map_err(|e| format!("Can't open {name}: {e}"))?;
    // The folder kept: the newest `max` messages of the last `days` days, as on the Mac.
    let (_, days, max) = settings_of(&app.db.lock().unwrap(), id);
    let since = (chrono::Local::now() - chrono::Duration::days(days)).format("%d-%b-%Y").to_string();
    let newest = |s: &mut Session, q: &str, keep: usize| -> Result<Vec<u32>, String> {
        let mut v: Vec<u32> = s.uid_search(q).map_err(|e| format!("Search failed: {e}"))?.into_iter().collect();
        v.sort_unstable();
        Ok(if v.len() > keep { v[v.len() - keep..].to_vec() } else { v })
    };
    let uids = newest(s, &format!("SINCE {since}{only}"), max as usize)?;
    let window: HashSet<u32> = uids.iter().copied().collect();
    let known: HashSet<u32> = {
        let db = app.db.lock().unwrap();
        let mut q = db.prepare("SELECT uid FROM messages WHERE mailbox_id = ?1 AND folder = ?2").map_err(|e| e.to_string())?;
        let rows = q.query_map(rusqlite::params![id, folder], |r| r.get::<_, i64>(0)).map_err(|e| e.to_string())?;
        rows.filter_map(Result::ok).map(|u| u as u32).collect()
    };
    let (have, missing): (Vec<u32>, Vec<u32>) = uids.into_iter().partition(|u| known.contains(u));
    let mut added = 0;
    // Only new Inbox mail notifies, and not on the first fetch, which brings old mail.
    let notifies = folder == "inbox" && !known.is_empty();
    let blocked = blocked_of(&app.db.lock().unwrap(), id);
    let learned = learned_of(&app.db.lock().unwrap(), id);
    let mut fresh: Vec<(i64, String, String, &str, u32)> = Vec::new();
    for chunk in missing.chunks(50) {
        let set = chunk.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(",");
        let fetches = s.uid_fetch(set, "(UID FLAGS INTERNALDATE BODY.PEEK[])").map_err(|e| format!("Download failed: {e}"))?;
        let news: Vec<New> = fetches.iter().filter_map(parse).collect();
        let db = app.db.lock().unwrap();
        for m in news {
            let k = &app.key;
            let sealed = k.seal(&m.raw);
            let (from_name, from_addr, to, subject, preview) =
                (k.seal_str(&m.from_name), k.seal_str(&m.from_addr), k.seal_str(&m.to), k.seal_str(&m.subject), k.seal_str(&m.preview));
            let n = db
                .execute(
                    // A new id each time, never one a deleted mail had.
                    "INSERT OR IGNORE INTO messages (id, mailbox_id, folder, uid, from_name, from_addr, to_addr, subject, date, preview, unread, raw_sealed, starred, bulk)
                     VALUES ((SELECT MAX(i.last, IFNULL((SELECT MAX(id) FROM messages), 0)) + 1 FROM ids i), ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                    rusqlite::params![id, folder, m.uid, from_name, from_addr, to, subject, m.date, preview, m.unread, sealed, m.starred, m.bulk],
                )
                .unwrap_or(0);
            if n > 0 {
                let _ = db.execute("UPDATE ids SET last = ?1", [db.last_insert_rowid()]);
            }
            added += n;
            if n > 0 && notifies && m.unread && m.date > crate::db::now() - 86400 && !blocked.contains(&m.from_addr) {
                let who = if m.from_name.trim().is_empty() { m.from_addr.clone() } else { m.from_name.clone() };
                fresh.push((db.last_insert_rowid(), who, m.subject.clone(), crate::push::category(learned.get(&m.from_addr).map(String::as_str), &m.from_addr, &m.subject, m.bulk), m.uid));
            }
        }
    }
    // Read and starred state of the mail already here, as it is on the server now.
    for chunk in have.chunks(200) {
        let set = chunk.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(",");
        let fetches = s.uid_fetch(set, "(UID FLAGS)").map_err(|e| format!("Reading flags failed: {e}"))?;
        let db = app.db.lock().unwrap();
        for f in fetches.iter() {
            if let Some(uid) = f.uid {
                let unread = !f.flags().iter().any(|x| matches!(x, imap::types::Flag::Seen));
                let starred = f.flags().iter().any(|x| matches!(x, imap::types::Flag::Flagged));
                let _ = db.execute(
                    "UPDATE messages SET unread = ?4, starred = ?5, found = NULL WHERE mailbox_id = ?1 AND folder = ?2 AND uid = ?3",
                    rusqlite::params![id, folder, uid, unread, starred],
                );
            }
        }
    }
    // Mail no longer in this folder (moved, deleted elsewhere) goes. Mail a search brought
    // from outside the window stays a week, so a result can still be opened.
    {
        let db = app.db.lock().unwrap();
        let week_ago = crate::db::now() - 7 * 86400;
        for uid in known.difference(&window) {
            let _ = db.execute(
                "DELETE FROM messages WHERE mailbox_id = ?1 AND folder = ?2 AND uid = ?3 AND (found IS NULL OR found < ?4)",
                rusqlite::params![id, folder, uid, week_ago],
            );
        }
    }
    notify(app, id, fresh);
    Ok(added)
}

/// The senders the mailbox's owner blocked, lower case.
pub fn blocked_of(db: &rusqlite::Connection, mailbox: i64) -> HashSet<String> {
    db.prepare("SELECT l.addr FROM blocked l JOIN mailboxes b ON b.user_id = l.user_id WHERE b.id = ?1")
        .and_then(|mut q| q.query_map([mailbox], |r| r.get::<_, String>(0))?.collect())
        .unwrap_or_default()
}

/// The categories the mailbox's owner chose for senders (Move to…), by lower-case address.
pub fn learned_of(db: &rusqlite::Connection, mailbox: i64) -> HashMap<String, String> {
    db.prepare("SELECT c.addr, c.category FROM categories c JOIN mailboxes b ON b.user_id = c.user_id WHERE b.id = ?1")
        .and_then(|mut q| q.query_map([mailbox], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect())
        .unwrap_or_default()
}

/// Once, for the mail fetched before the server kept it: is it bulk mail? Read from the mail
/// itself, 100 at a time, so the database is never held long.
pub fn backfill_bulk(app: &App) {
    loop {
        let rows: Vec<(i64, Vec<u8>)> = {
            let db = app.db.lock().unwrap();
            db.prepare("SELECT id, raw_sealed FROM messages WHERE bulk IS NULL LIMIT 100")
                .and_then(|mut q| q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
                .unwrap_or_default()
        };
        if rows.is_empty() {
            return;
        }
        let done: Vec<(i64, bool)> = rows
            .iter()
            .map(|(id, sealed)| {
                let bulk = app.key.open(sealed).ok().and_then(|raw| mail_parser::MessageParser::default().parse(&raw).map(|m| is_bulk(&m)));
                (*id, bulk.unwrap_or(false))
            })
            .collect();
        let db = app.db.lock().unwrap();
        for (id, bulk) in done {
            let _ = db.execute("UPDATE messages SET bulk = ?2 WHERE id = ?1", rusqlite::params![id, bulk]);
        }
    }
}

/// Every mailbox whose password works, as often as its owner chose (Settings → Sync).
/// `every` is how often the list is looked at.
pub fn poll_forever(app: App, every: std::time::Duration) {
    loop {
        let ids: Vec<i64> = {
            let db = app.db.lock().unwrap();
            let mut q = db.prepare("SELECT id, last_sync FROM mailboxes WHERE status != 'auth_failed'").unwrap();
            let rows = q.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?))).unwrap();
            let now = crate::db::now();
            rows.filter_map(Result::ok)
                .filter(|(id, last)| {
                    let (minutes, _, _) = settings_of(&db, *id);
                    // 0: only when asked (Refresh Now).
                    minutes > 0 && last.map_or(true, |t| now - t >= minutes * 60 - 30)
                })
                .map(|(id, _)| id)
                .collect()
        };
        for id in ids {
            sync_mailbox(&app, id);
        }
        std::thread::sleep(every);
    }
}

/// New mail: a notification on each iPhone of the mailbox's owner, for the kinds it chose
/// (people by default). More than three at once: one notification that says how many.
fn notify(app: &App, mailbox: i64, fresh: Vec<(i64, String, String, &str, u32)>) {
    if fresh.is_empty() {
        return;
    }
    // The apps that listen (the Mac) hear it at once, whatever APNs does.
    {
        let (user, email) = {
            let db = app.db.lock().unwrap();
            db.query_row("SELECT user_id, email FROM mailboxes WHERE id = ?1", [mailbox], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
                .unwrap_or((0, String::new()))
        };
        if user != 0 {
            let mails = fresh
                .iter()
                .map(|(id, who, subject, kind, uid)| serde_json::json!({ "id": id, "mailbox": email, "uid": uid, "who": who, "subject": subject, "kind": kind }))
                .collect();
            app.events.publish(user, mails);
        }
    }
    let Some(push) = app.push.as_ref() else { return };
    let (email, devices) = {
        let db = app.db.lock().unwrap();
        let email: String = db.query_row("SELECT email FROM mailboxes WHERE id = ?1", [mailbox], |r| r.get(0)).unwrap_or_default();
        let devices: Vec<(String, String, String)> = db
            .prepare("SELECT d.token, d.env, d.kinds FROM devices d JOIN mailboxes m ON m.user_id = d.user_id WHERE m.id = ?1")
            .and_then(|mut q| q.query_map([mailbox], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect())
            .unwrap_or_default();
        (email, devices)
    };
    for (token, env, kinds) in devices {
        let wanted: Vec<&(i64, String, String, &str, u32)> = fresh.iter().filter(|f| kinds.split(',').any(|k| k == f.3)).collect();
        if wanted.is_empty() {
            continue;
        }
        let alerts: Vec<crate::push::Alert> = if wanted.len() > 3 {
            vec![crate::push::Alert {
                title: format!("{} new mails", wanted.len()),
                body: wanted.iter().map(|f| f.1.as_str()).take(4).collect::<Vec<_>>().join(", "),
                thread: email.clone(),
                message_id: wanted[0].0,
            }]
        } else {
            wanted
                .iter()
                .map(|(id, who, subject, _, _)| crate::push::Alert {
                    title: who.clone(),
                    body: if subject.trim().is_empty() { "(no subject)".into() } else { subject.clone() },
                    thread: email.clone(),
                    message_id: *id,
                })
                .collect()
        };
        for a in &alerts {
            match push.send(&token, &env, a) {
                crate::push::Sent::Ok => {}
                crate::push::Sent::Gone => {
                    let _ = app.db.lock().unwrap().execute("DELETE FROM devices WHERE token = ?1", [&token]);
                    println!("[push] device gone, removed");
                    break;
                }
                crate::push::Sent::Failed(e) => println!("[push] {e}"),
            }
        }
    }
}
