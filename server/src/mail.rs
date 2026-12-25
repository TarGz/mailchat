// What the iPhone reads and does beyond the Inbox list: folders, search, snooze, blocked
// senders, a person's mail, attachments, the raw source, invitations, drafts.
// Sender, subject and preview are kept encrypted, so every filter on them is done here, in
// Rust, after opening them, never in SQL.
use crate::{fail, internal, user_of, App, Res};
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use mail_parser::MimeHeaders;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;

/// Every summary query: the user is ?1, `tail` adds the rest (more conditions, order, limit).
const SELECT: &str = "SELECT m.id, m.mailbox_id, b.email, m.from_name, m.from_addr, m.subject, m.date, m.preview, m.unread, m.starred, m.folder, m.to_addr, s.until, m.bulk, b.user_id
     FROM messages m JOIN mailboxes b ON b.id = m.mailbox_id LEFT JOIN snoozes s ON s.message_id = m.id
     WHERE b.user_id = ?1 ";

/// The list entry of a mail, the same everywhere (list, search, a person's mail).
fn summaries(app: &App, db: &rusqlite::Connection, tail: &str, params: Vec<rusqlite::types::Value>) -> Result<Vec<Value>, (StatusCode, Json<Value>)> {
    let now = crate::db::now();
    let k = &app.key;
    let mut learned: Option<std::collections::HashMap<String, String>> = None;
    let mut st = db.prepare(&format!("{SELECT}{tail}")).map_err(internal)?;
    let rows = st
        .query_map(rusqlite::params_from_iter(params), |r| {
            let until: Option<i64> = r.get(12)?;
            let from = k.open_str(&r.get::<_, Vec<u8>>(4)?);
            let subject = k.open_str(&r.get::<_, Vec<u8>>(5)?);
            let bulk = r.get::<_, Option<bool>>(13)?.unwrap_or(false);
            let user: i64 = r.get(14)?;
            let learned = learned.get_or_insert_with(|| learned_set(db, user));
            let category = crate::push::category(learned.get(&from.to_lowercase()).map(String::as_str), &from, &subject, bulk);
            Ok(json!({
                "id": r.get::<_, i64>(0)?, "mailbox_id": r.get::<_, i64>(1)?, "mailbox": r.get::<_, String>(2)?,
                "from_name": k.open_str(&r.get::<_, Vec<u8>>(3)?), "from_addr": from, "category": category,
                "subject": subject,
                "date": r.get::<_, i64>(6)?, "preview": k.open_str(&r.get::<_, Vec<u8>>(7)?), "unread": r.get::<_, bool>(8)?,
                "starred": r.get::<_, bool>(9)?, "folder": r.get::<_, String>(10)?, "to": k.open_str(&r.get::<_, Vec<u8>>(11)?),
                "snoozed_until": until.filter(|u| *u > now),
            }))
        })
        .map_err(internal)?;
    Ok(rows.filter_map(Result::ok).collect())
}

fn text<'a>(v: &'a Value, field: &str) -> &'a str {
    v[field].as_str().unwrap_or("")
}

/// The senders this account blocked, lower case.
fn blocked_set(db: &rusqlite::Connection, user: i64) -> HashSet<String> {
    db.prepare("SELECT addr FROM blocked WHERE user_id = ?1")
        .and_then(|mut q| q.query_map([user], |r| r.get::<_, String>(0))?.collect())
        .unwrap_or_default()
}

#[derive(Deserialize)]
pub struct ListQuery {
    mailbox: Option<i64>,
    before: Option<i64>,
    limit: Option<i64>,
    folder: Option<String>,
}

/// The newest mail first, of one folder (inbox by default, or snoozed), from all the
/// account's mailboxes or one; `before` (a date) pages back. The Inbox leaves out snoozed
/// mail and blocked senders.
pub async fn messages(State(app): State<App>, h: HeaderMap, Query(q): Query<ListQuery>) -> Res {
    use rusqlite::types::Value as V;
    let user = user_of(&app, &h)?;
    let folder = q.folder.unwrap_or_else(|| "inbox".into());
    if folder != "snoozed" && !crate::actions::FOLDERS.contains(&folder.as_str()) {
        return Err(fail(StatusCode::BAD_REQUEST, "No such folder"));
    }
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let now = crate::db::now();
    let base = "AND m.found IS NULL AND (?2 IS NULL OR m.mailbox_id = ?2) AND (?3 IS NULL OR m.date < ?3) ";
    let mut params = vec![V::Integer(user), q.mailbox.map_or(V::Null, V::Integer), q.before.map_or(V::Null, V::Integer), V::Integer(now)];
    let db = app.db.lock().unwrap();
    let blocked = blocked_set(&db, user);
    let tail = match folder.as_str() {
        "snoozed" => format!("{base}AND s.until > ?4 ORDER BY m.date DESC LIMIT {limit}"),
        "inbox" => {
            let cut = if blocked.is_empty() { format!(" LIMIT {limit}") } else { String::new() };
            format!("{base}AND m.folder = 'inbox' AND (s.until IS NULL OR s.until <= ?4) ORDER BY m.date DESC{cut}")
        }
        _ => {
            params.push(V::Text(folder.clone()));
            format!("{base}AND ?4 = ?4 AND m.folder = ?5 ORDER BY m.date DESC LIMIT {limit}")
        }
    };
    let mut list = summaries(&app, &db, &tail, params)?;
    if folder == "inbox" && !blocked.is_empty() {
        list.retain(|m| !blocked.contains(text(m, "from_addr")));
        list.truncate(limit as usize);
    }
    Ok(Json(json!({ "messages": list })))
}

/// Every word of the search is somewhere in one of the fields, whatever the case.
pub fn matches(words: &[String], fields: &[&str]) -> bool {
    let all = fields.iter().map(|f| f.to_lowercase()).collect::<Vec<_>>().join("\n");
    words.iter().all(|w| all.contains(w.as_str()))
}

#[derive(Deserialize)]
pub struct SearchQuery {
    q: String,
    limit: Option<usize>,
}

/// Mail of every folder whose sender, subject or preview has every word searched, newest first,
/// and what the mail servers themselves find, however old (find.rs), as the Mac app searches.
/// A server that fails only loses its own results: the rest still come back.
pub async fn search(State(app): State<App>, h: HeaderMap, Query(q): Query<SearchQuery>) -> Res {
    let user = user_of(&app, &h)?;
    let words: Vec<String> = q.q.split_whitespace().map(|w| w.to_lowercase()).collect();
    if words.is_empty() {
        return Ok(Json(json!({ "messages": [] })));
    }
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let on_server: HashSet<i64> = {
        let (app, words) = (app.clone(), words.clone());
        tokio::task::spawn_blocking(move || crate::find::search(&app, user, &words)).await.unwrap_or_default()
    };
    let db = app.db.lock().unwrap();
    let all = summaries(&app, &db, "ORDER BY m.date DESC", vec![user.into()])?;
    let found: Vec<Value> = all
        .into_iter()
        .filter(|m| {
            on_server.contains(&m["id"].as_i64().unwrap_or(-1))
                || matches(&words, &[text(m, "from_name"), text(m, "from_addr"), text(m, "subject"), text(m, "preview")])
        })
        .take(limit)
        .collect();
    Ok(Json(json!({ "messages": found })))
}

/// Each folder of each mailbox, with how many mails and unread ones. The Inbox is always
/// there; its counts leave out snoozed mail and blocked senders, as its list does.
pub async fn folders(State(app): State<App>, h: HeaderMap) -> Res {
    let user = user_of(&app, &h)?;
    let db = app.db.lock().unwrap();
    let blocked = blocked_set(&db, user);
    let now = crate::db::now();
    let mut list: Vec<(i64, String)> = db
        .prepare(
            "SELECT id, 'inbox' FROM mailboxes WHERE user_id = ?1
             UNION ALL SELECT f.mailbox_id, f.folder FROM folders f JOIN mailboxes b ON b.id = f.mailbox_id WHERE b.user_id = ?1",
        )
        .and_then(|mut q| q.query_map([user], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
        .map_err(internal)?;
    let order = |f: &str| crate::actions::FOLDERS.iter().position(|x| *x == f).unwrap_or(99);
    list.sort_by_key(|(m, f)| (*m, order(f)));
    let rows: Vec<(i64, String, bool, Vec<u8>, Option<i64>)> = db
        .prepare(
            "SELECT m.mailbox_id, m.folder, m.unread, m.from_addr, s.until FROM messages m JOIN mailboxes b ON b.id = m.mailbox_id
             LEFT JOIN snoozes s ON s.message_id = m.id WHERE b.user_id = ?1 AND m.found IS NULL",
        )
        .and_then(|mut q| q.query_map([user], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect())
        .map_err(internal)?;
    let mut counts: std::collections::HashMap<(i64, String), (i64, i64)> = Default::default();
    for (mailbox, folder, unread, from, until) in rows {
        if folder == "inbox" && (until.is_some_and(|u| u > now) || (!blocked.is_empty() && blocked.contains(&app.key.open_str(&from)))) {
            continue;
        }
        let c = counts.entry((mailbox, folder)).or_default();
        c.0 += 1;
        c.1 += unread as i64;
    }
    let out: Vec<Value> = list
        .into_iter()
        .map(|(m, f)| {
            let (total, unread) = counts.get(&(m, f.clone())).copied().unwrap_or_default();
            json!({ "mailbox_id": m, "folder": f, "total": total, "unread": unread })
        })
        .collect();
    Ok(Json(json!({ "folders": out })))
}

/// The message, if it is one of this user's: (mailbox id, folder, uid).
fn own(app: &App, user: i64, id: i64) -> Result<(i64, String, u32), (StatusCode, Json<Value>)> {
    let db = app.db.lock().unwrap();
    db.query_row(
        "SELECT m.mailbox_id, m.folder, m.uid FROM messages m JOIN mailboxes b ON b.id = m.mailbox_id WHERE m.id = ?1 AND b.user_id = ?2",
        rusqlite::params![id, user],
        |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as u32)),
    )
    .map_err(|_| fail(StatusCode::NOT_FOUND, "No such message"))
}

#[derive(Deserialize)]
pub struct Snooze {
    until: i64,
}

/// Out of the Inbox list until then (unix seconds). Only on this server.
pub async fn snooze(State(app): State<App>, h: HeaderMap, Path(id): Path<i64>, Json(b): Json<Snooze>) -> Res {
    let user = user_of(&app, &h)?;
    own(&app, user, id)?;
    if b.until <= crate::db::now() {
        return Err(fail(StatusCode::BAD_REQUEST, "Snooze until a time to come"));
    }
    let db = app.db.lock().unwrap();
    db.execute("INSERT OR REPLACE INTO snoozes (message_id, until) VALUES (?1, ?2)", rusqlite::params![id, b.until]).map_err(internal)?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn unsnooze(State(app): State<App>, h: HeaderMap, Path(id): Path<i64>) -> Res {
    let user = user_of(&app, &h)?;
    own(&app, user, id)?;
    app.db.lock().unwrap().execute("DELETE FROM snoozes WHERE message_id = ?1", [id]).map_err(internal)?;
    Ok(Json(json!({ "ok": true })))
}

/// The categories this account chose for senders (Move to…), by lower-case address.
fn learned_set(db: &rusqlite::Connection, user: i64) -> std::collections::HashMap<String, String> {
    db.prepare("SELECT addr, category FROM categories WHERE user_id = ?1")
        .and_then(|mut q| q.query_map([user], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect())
        .unwrap_or_default()
}

pub async fn categories(State(app): State<App>, h: HeaderMap) -> Res {
    let user = user_of(&app, &h)?;
    let db = app.db.lock().unwrap();
    Ok(Json(json!({ "categories": learned_set(&db, user) })))
}

#[derive(Deserialize)]
pub struct SetCategory {
    addr: String,
    /// people, orders or others; null forgets the sender (the rule decides again).
    category: Option<String>,
}

/// Move to…: this sender's mail, past and future, goes to this category on every device.
pub async fn set_category(State(app): State<App>, h: HeaderMap, Json(c): Json<SetCategory>) -> Res {
    let user = user_of(&app, &h)?;
    let addr = c.addr.trim().to_lowercase();
    if !addr.contains('@') {
        return Err(fail(StatusCode::BAD_REQUEST, "Not an address"));
    }
    let db = app.db.lock().unwrap();
    match c.category.as_deref() {
        Some(cat @ ("people" | "orders" | "others")) => db
            .execute(
                "INSERT INTO categories (user_id, addr, category) VALUES (?1, ?2, ?3) ON CONFLICT (user_id, addr) DO UPDATE SET category = ?3",
                rusqlite::params![user, addr, cat],
            )
            .map_err(internal)?,
        None => db.execute("DELETE FROM categories WHERE user_id = ?1 AND addr = ?2", rusqlite::params![user, addr]).map_err(internal)?,
        Some(_) => return Err(fail(StatusCode::BAD_REQUEST, "No such category")),
    };
    Ok(Json(json!({ "ok": true })))
}

pub async fn blocked_list(State(app): State<App>, h: HeaderMap) -> Res {
    let user = user_of(&app, &h)?;
    let db = app.db.lock().unwrap();
    let mut list: Vec<String> = blocked_set(&db, user).into_iter().collect();
    list.sort();
    Ok(Json(json!({ "blocked": list })))
}

#[derive(Deserialize)]
pub struct Block {
    addr: String,
}

/// No more Inbox listing nor notification for mail from this address.
pub async fn block(State(app): State<App>, h: HeaderMap, Json(b): Json<Block>) -> Res {
    let user = user_of(&app, &h)?;
    let addr = b.addr.trim().to_lowercase();
    if !addr.contains('@') {
        return Err(fail(StatusCode::BAD_REQUEST, "Not an address"));
    }
    app.db.lock().unwrap().execute("INSERT OR IGNORE INTO blocked (user_id, addr) VALUES (?1, ?2)", rusqlite::params![user, addr]).map_err(internal)?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn unblock(State(app): State<App>, h: HeaderMap, Path(addr): Path<String>) -> Res {
    let user = user_of(&app, &h)?;
    app.db
        .lock()
        .unwrap()
        .execute("DELETE FROM blocked WHERE user_id = ?1 AND addr = ?2", rusqlite::params![user, addr.trim().to_lowercase()])
        .map_err(internal)?;
    Ok(Json(json!({ "ok": true })))
}

/// One person: how much mail came from them (every folder but Sent), how much went to them
/// (Sent, To or Cc), since when, and their mail, newest first.
pub async fn person(State(app): State<App>, h: HeaderMap, Path(addr): Path<String>) -> Res {
    let user = user_of(&app, &h)?;
    let addr = addr.trim().to_lowercase();
    let db = app.db.lock().unwrap();
    let all = summaries(&app, &db, "ORDER BY m.date DESC", vec![user.into()])?;
    let (mut from_them, mut from_you, mut since, mut name) = (0, 0, None::<i64>, String::new());
    let mut theirs = Vec::new();
    for m in all {
        let date = m["date"].as_i64().unwrap_or(0);
        let sent = text(&m, "folder") == "sent";
        let theirs_now = !sent && text(&m, "from_addr").eq_ignore_ascii_case(&addr);
        let to_them = sent && text(&m, "to").split(',').any(|t| t.trim() == addr);
        if theirs_now {
            from_them += 1;
            if name.is_empty() {
                name = text(&m, "from_name").to_string();
            }
        }
        if to_them {
            from_you += 1;
        }
        if theirs_now || to_them {
            since = Some(since.map_or(date, |s| s.min(date)));
        }
        if theirs_now && theirs.len() < 100 {
            theirs.push(m);
        }
    }
    Ok(Json(json!({ "addr": addr, "name": name, "from_them": from_them, "from_you": from_you, "since": since, "messages": theirs })))
}

/// The source of one of this user's messages.
pub fn raw_of(app: &App, user: i64, id: i64) -> Result<Vec<u8>, (StatusCode, Json<Value>)> {
    let sealed: Vec<u8> = {
        let db = app.db.lock().unwrap();
        db.query_row(
            "SELECT m.raw_sealed FROM messages m JOIN mailboxes b ON b.id = m.mailbox_id WHERE m.id = ?1 AND b.user_id = ?2",
            rusqlite::params![id, user],
            |r| r.get(0),
        )
        .map_err(|_| fail(StatusCode::NOT_FOUND, "No such message"))?
    };
    app.key.open(&sealed).map_err(internal)
}

fn mime_of(part: &mail_parser::MessagePart) -> String {
    part.content_type()
        .map(|c| format!("{}/{}", c.ctype(), c.subtype().unwrap_or("octet-stream")).to_lowercase())
        .unwrap_or_else(|| "application/octet-stream".into())
}

/// The files of a mail: parts with a file name, except pictures shown in its HTML (cid:).
/// (index in the mail's parts, name, MIME type, size in bytes)
pub fn attachments(msg: &mail_parser::Message) -> Vec<(usize, String, String, usize)> {
    let html = msg.body_html(0).map(|h| h.to_string()).unwrap_or_default();
    msg.parts
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.is_multipart())
        .filter_map(|(i, p)| {
            let name = p.attachment_name()?.to_string();
            let shown = p.content_id().map(|c| c.trim().trim_start_matches('<').trim_end_matches('>')).is_some_and(|c| !c.is_empty() && html.contains(&format!("cid:{c}")));
            (!shown).then(|| (i, name, mime_of(p), p.contents().len()))
        })
        .collect()
}

/// The invitation of a mail, if it has one asking for an answer (METHOD:REQUEST).
pub fn invitation(msg: &mail_parser::Message) -> Option<crate::calendar::Event> {
    msg.parts.iter().find_map(|p| {
        let mime = mime_of(p);
        if mime != "text/calendar" && mime != "application/ics" {
            return None;
        }
        let ev = crate::calendar::parse(p.text_contents()?)?;
        let method = p.content_type().and_then(|c| c.attribute("method")).map(str::to_uppercase).unwrap_or_else(|| ev.method.clone());
        (method == "REQUEST").then_some(ev)
    })
}

pub fn event_json(ev: &crate::calendar::Event) -> Value {
    json!({
        "summary": ev.summary, "start": ev.start, "end": ev.end, "all_day": ev.all_day,
        "location": ev.location, "organizer": ev.organizer, "uid": ev.uid,
    })
}

/// "filename" for a header: quotes and line breaks out, plus the UTF-8 form for other letters.
fn disposition(name: &str) -> String {
    let plain: String = name.chars().map(|c| if c.is_ascii() && !c.is_ascii_control() && c != '"' && c != '\\' { c } else { '_' }).collect();
    let encoded: String = name
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect();
    format!("attachment; filename=\"{plain}\"; filename*=UTF-8''{encoded}")
}

/// One file of a mail, as it is.
pub async fn attachment(State(app): State<App>, h: HeaderMap, Path((id, index)): Path<(i64, usize)>) -> Result<Response, (StatusCode, Json<Value>)> {
    let user = user_of(&app, &h)?;
    let raw = raw_of(&app, user, id)?;
    let msg = mail_parser::MessageParser::default().parse(&raw).ok_or_else(|| internal("unreadable message"))?;
    let (_, name, mime, _) = attachments(&msg).into_iter().find(|a| a.0 == index).ok_or_else(|| fail(StatusCode::NOT_FOUND, "No such attachment"))?;
    let bytes = msg.parts[index].contents().to_vec();
    Ok(([(header::CONTENT_TYPE, mime), (header::CONTENT_DISPOSITION, disposition(&name))], bytes).into_response())
}

/// The mail's source, as received.
pub async fn raw(State(app): State<App>, h: HeaderMap, Path(id): Path<i64>) -> Result<Response, (StatusCode, Json<Value>)> {
    let user = user_of(&app, &h)?;
    let raw = raw_of(&app, user, id)?;
    Ok(([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], String::from_utf8_lossy(&raw).into_owned()).into_response())
}

/// A mailbox of this user: how to reach it, its address, its password.
pub fn mailbox_of(app: &App, user: i64, id: i64) -> Result<(crate::fetch::Imap, String, String), (StatusCode, Json<Value>)> {
    let (imap, email, sealed) = {
        let db = app.db.lock().unwrap();
        db.query_row("SELECT host, port, username, email, pw_sealed FROM mailboxes WHERE id = ?1 AND user_id = ?2", rusqlite::params![id, user], |r| {
            Ok((crate::fetch::Imap { host: r.get(0)?, port: r.get::<_, i64>(1)? as u16, username: r.get(2)? }, r.get::<_, String>(3)?, r.get::<_, Vec<u8>>(4)?))
        })
        .map_err(|_| fail(StatusCode::NOT_FOUND, "No such mailbox"))?
    };
    let password = String::from_utf8_lossy(&app.key.open(&sealed).map_err(internal)?).to_string();
    Ok((imap, email, password))
}

#[derive(Deserialize)]
pub struct Rsvp {
    answer: String,
}

/// Answer an invitation: a METHOD:REPLY to its organizer, from the mailbox that got it.
pub async fn rsvp(State(app): State<App>, h: HeaderMap, Path(id): Path<i64>, Json(b): Json<Rsvp>) -> Res {
    use lettre::message::header::ContentType;
    use lettre::message::{MultiPart, SinglePart};
    let user = user_of(&app, &h)?;
    let answer = crate::calendar::Answer::parse(&b.answer).ok_or_else(|| fail(StatusCode::BAD_REQUEST, "accept, tentative or decline"))?;
    let (mailbox, _, _) = own(&app, user, id)?;
    let raw = raw_of(&app, user, id)?;
    let ev = {
        let msg = mail_parser::MessageParser::default().parse(&raw).ok_or_else(|| internal("unreadable message"))?;
        invitation(&msg).ok_or_else(|| fail(StatusCode::BAD_REQUEST, "This mail has no invitation"))?
    };
    if ev.organizer.is_empty() || ev.uid.is_empty() {
        return Err(fail(StatusCode::BAD_REQUEST, "This invitation has no organizer to answer"));
    }
    let (imap, email, password) = mailbox_of(&app, user, mailbox)?;
    let ics = crate::calendar::reply(&ev, &email, answer, crate::db::now());
    let subject = format!("{}: {}", answer.word(), ev.summary);
    let built = (|| -> Result<lettre::Message, String> {
        let from: lettre::message::Mailbox = email.parse().map_err(|e| format!("{e}"))?;
        let to: lettre::message::Mailbox = ev.organizer.parse().map_err(|e| format!("{e}"))?;
        let cal = ContentType::parse("text/calendar; method=REPLY; charset=UTF-8").map_err(|e| e.to_string())?;
        lettre::Message::builder()
            .from(from)
            .to(to)
            .subject(subject.clone())
            .multipart(
                MultiPart::alternative()
                    .singlepart(SinglePart::builder().header(ContentType::TEXT_PLAIN).body(format!("{subject}\n")))
                    .singlepart(SinglePart::builder().header(cal).body(ics)),
            )
            .map_err(|e| e.to_string())
    })()
    .map_err(|e| fail(StatusCode::BAD_REQUEST, e))?;
    let r = tokio::task::spawn_blocking(move || crate::send::deliver(&imap, &password, &built, false)).await.map_err(internal)?;
    match r {
        Ok(()) => {
            println!("[rsvp] message {id} answered");
            Ok(Json(json!({ "ok": true })))
        }
        Err(e) => {
            println!("[rsvp] message {id}: {e}");
            Err(fail(StatusCode::BAD_GATEWAY, format!("Not sent: {e}")))
        }
    }
}

/// Erase a draft on the mail server, then here.
pub async fn delete_draft(State(app): State<App>, h: HeaderMap, Path(id): Path<i64>) -> Res {
    let user = user_of(&app, &h)?;
    let (mailbox, folder, uid) = own(&app, user, id)?;
    if folder != "drafts" {
        return Err(fail(StatusCode::BAD_REQUEST, "This mail isn't a draft"));
    }
    let (imap, _, password) = mailbox_of(&app, user, mailbox)?;
    let r = tokio::task::spawn_blocking(move || crate::actions::delete_draft(&imap, &password, uid)).await.map_err(internal)?;
    if let Err(e) = r {
        println!("[drafts] message {id}: {e}");
        return Err(fail(StatusCode::BAD_GATEWAY, e));
    }
    app.db.lock().unwrap().execute("DELETE FROM messages WHERE id = ?1", [id]).map_err(internal)?;
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_somewhere() {
        let w = |q: &str| q.split_whitespace().map(|x| x.to_lowercase()).collect::<Vec<_>>();
        let f = ["Ann Doe", "ann@example.com", "Facture Décembre", "Bonjour, voici la facture"];
        assert!(matches(&w("ann décembre"), &f));
        assert!(matches(&w("FACTURE example"), &f));
        assert!(!matches(&w("ann janvier"), &f));
        assert!(matches(&w(""), &f));
    }

    #[test]
    fn finds_files_and_invitation() {
        let raw = b"From: a@b.c\r\nTo: me@example.com\r\nSubject: x\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=XX\r\n\r\n--XX\r\nContent-Type: text/plain\r\n\r\nHello\r\n--XX\r\nContent-Type: text/calendar; method=REQUEST; charset=UTF-8\r\n\r\nBEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:u1\r\nSUMMARY:Lunch\r\nORGANIZER:mailto:a@b.c\r\nDTSTART:20261218T120000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n--XX\r\nContent-Type: application/pdf; name=\"f.pdf\"\r\nContent-Disposition: attachment; filename=\"f.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\nJVBERg==\r\n--XX--\r\n";
        let msg = mail_parser::MessageParser::default().parse(&raw[..]).unwrap();
        let files = attachments(&msg);
        assert_eq!(files.len(), 1);
        assert_eq!((files[0].1.as_str(), files[0].2.as_str(), files[0].3), ("f.pdf", "application/pdf", 4));
        let ev = invitation(&msg).unwrap();
        assert_eq!((ev.summary.as_str(), ev.uid.as_str(), ev.organizer.as_str()), ("Lunch", "u1", "a@b.c"));
        assert_eq!(disposition("été \"x\".pdf"), "attachment; filename=\"_t_ _x_.pdf\"; filename*=UTF-8''%C3%A9t%C3%A9%20%22x%22.pdf");
    }
}
