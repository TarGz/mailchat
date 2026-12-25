// Lofimail server. Listens on 127.0.0.1 only: Caddy, in front, answers on
// https://mailchat.terraz.org and passes the requests here.
//
// Settings, from the environment:
//   MAILCHAT_DATA    folder for the database and the key (default ./data)
//   MAILCHAT_ADDR    where to listen (default 127.0.0.1:8787)
//   MAILCHAT_INVITE  the code needed to create a Lofimail account; unset: no one can sign up
//   APNS_*           notifications to the iPhone app: see push.rs
mod actions;
mod calendar;
mod crypto;
mod db;
mod events;
mod fetch;
mod find;
mod mail;
mod push;
mod send;
mod todo;

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct App {
    pub db: Arc<Mutex<rusqlite::Connection>>,
    pub key: Arc<crypto::Key>,
    pub invite: Option<String>,
    pub push: Option<Arc<push::Apns>>,
    pub events: Arc<events::Events>,
}

type Res = Result<Json<Value>, (StatusCode, Json<Value>)>;

fn fail(code: StatusCode, msg: impl Into<String>) -> (StatusCode, Json<Value>) {
    (code, Json(json!({ "error": msg.into() })))
}

fn internal(e: impl std::fmt::Display) -> (StatusCode, Json<Value>) {
    fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

/// The Lofimail account behind the request's "Authorization: Bearer <token>".
fn user_of(app: &App, h: &HeaderMap) -> Result<i64, (StatusCode, Json<Value>)> {
    let token = h.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    let db = app.db.lock().unwrap();
    db.query_row("SELECT user_id FROM tokens WHERE hash = ?1", [crypto::token_hash(token)], |r| r.get(0))
        .map_err(|_| fail(StatusCode::UNAUTHORIZED, "Sign in again"))
}

fn sign_in(app: &App, user: i64) -> Res {
    let (token, hash) = crypto::new_token();
    let db = app.db.lock().unwrap();
    db.execute("INSERT INTO tokens (hash, user_id, created) VALUES (?1, ?2, ?3)", rusqlite::params![hash, user, db::now()]).map_err(internal)?;
    Ok(Json(json!({ "token": token })))
}

#[derive(Deserialize)]
struct SignUp {
    email: String,
    password: String,
    invite: Option<String>,
}

async fn signup(State(app): State<App>, Json(b): Json<SignUp>) -> Res {
    match (&app.invite, &b.invite) {
        (Some(code), Some(given)) if code == given => {}
        _ => return Err(fail(StatusCode::FORBIDDEN, "Wrong invitation code")),
    }
    let email = b.email.trim().to_lowercase();
    if !email.contains('@') || b.password.chars().count() < 10 {
        return Err(fail(StatusCode::BAD_REQUEST, "An email, and a password of 10 characters or more"));
    }
    let hash = crypto::hash_password(&b.password);
    let user = {
        let db = app.db.lock().unwrap();
        db.execute("INSERT INTO users (email, pw_hash, created) VALUES (?1, ?2, ?3)", rusqlite::params![email, hash, db::now()])
            .map_err(|_| fail(StatusCode::CONFLICT, "This email already has an account"))?;
        db.last_insert_rowid()
    };
    sign_in(&app, user)
}

#[derive(Deserialize)]
struct Login {
    email: String,
    password: String,
}

async fn login(State(app): State<App>, Json(b): Json<Login>) -> Res {
    let found: Option<(i64, String)> = {
        let db = app.db.lock().unwrap();
        db.query_row("SELECT id, pw_hash FROM users WHERE email = ?1", [b.email.trim().to_lowercase()], |r| Ok((r.get(0)?, r.get(1)?))).ok()
    };
    match found {
        Some((id, hash)) if crypto::check_password(&b.password, &hash) => sign_in(&app, id),
        _ => Err(fail(StatusCode::UNAUTHORIZED, "Wrong email or password")),
    }
}

async fn logout(State(app): State<App>, h: HeaderMap) -> Res {
    let token = h.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    let db = app.db.lock().unwrap();
    let hash = crypto::token_hash(token);
    db.execute("DELETE FROM tokens WHERE hash = ?1", [&hash]).map_err(internal)?;
    db.execute("DELETE FROM devices WHERE session = ?1", [&hash]).map_err(internal)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct Device {
    token: String,
    env: String,
    /// people, orders, others; missing: people only.
    #[serde(default)]
    kinds: Option<Vec<String>>,
}

/// This iPhone wants notifications of new mail. Signing out of it stops them.
async fn add_device(State(app): State<App>, h: HeaderMap, Json(b): Json<Device>) -> Res {
    let user = user_of(&app, &h)?;
    let token = b.token.trim().to_lowercase();
    if token.is_empty() || !token.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(fail(StatusCode::BAD_REQUEST, "Not a device token"));
    }
    let env = if b.env == "sandbox" { "sandbox" } else { "production" };
    let kinds: Vec<String> = b.kinds.unwrap_or_else(|| vec!["people".into()]).into_iter().filter(|k| ["people", "orders", "others"].contains(&k.as_str())).collect();
    let kinds = kinds.join(",");
    let session = crypto::token_hash(h.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or(""));
    let db = app.db.lock().unwrap();
    db.execute(
        "INSERT OR REPLACE INTO devices (token, user_id, session, env, created, kinds) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![token, user, session, env, db::now(), kinds],
    )
    .map_err(internal)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct Attachment {
    name: String,
    mime: String,
    /// base64
    data: String,
}

#[derive(Deserialize)]
struct SendBody {
    mailbox: i64,
    #[serde(default)]
    to: Vec<String>,
    #[serde(default)]
    cc: Vec<String>,
    #[serde(default)]
    bcc: Vec<String>,
    #[serde(default)]
    subject: String,
    #[serde(default)]
    text: String,
    html: Option<String>,
    #[serde(default)]
    attachments: Vec<Attachment>,
    /// Our id of the mail answered.
    in_reply_to: Option<i64>,
}

/// Sending and drafts take files: up to this much JSON (files are base64, a third bigger).
const BIG_BODY: usize = 40 * 1024 * 1024;

fn clean(list: &[String]) -> Vec<String> {
    list.iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect()
}

/// The mail to build from the request: its files decoded, and In-Reply-To / References
/// taken from the mail answered.
fn outgoing(app: &App, user: i64, from: String, b: SendBody) -> Result<send::Out, (StatusCode, Json<Value>)> {
    use base64::Engine;
    let mut files = Vec::new();
    for a in b.attachments {
        let data = base64::engine::general_purpose::STANDARD
            .decode(a.data.trim())
            .map_err(|_| fail(StatusCode::BAD_REQUEST, format!("“{}” isn't valid base64", a.name)))?;
        files.push((a.name, a.mime, data));
    }
    let (mut in_reply_to, mut references) = (None, None);
    if let Some(orig) = b.in_reply_to {
        // The mail answered may be gone by now (moved, out of the window): then the reply
        // goes without them rather than not at all.
        let raw = mail::raw_of(app, user, orig).unwrap_or_default();
        if let Some(msg) = mail_parser::MessageParser::default().parse(&raw) {
            if let Some(id) = msg.message_id() {
                let id = format!("<{id}>");
                let mut refs: Vec<String> = msg.references().as_text_list().unwrap_or_default().iter().map(|r| format!("<{r}>")).collect();
                refs.push(id.clone());
                in_reply_to = Some(id);
                references = Some(refs.join(" "));
            }
        }
    }
    Ok(send::Out {
        from,
        to: clean(&b.to),
        cc: clean(&b.cc),
        bcc: clean(&b.bcc),
        subject: b.subject,
        text: b.text,
        html: b.html.filter(|h| !h.trim().is_empty()),
        attachments: files,
        in_reply_to,
        references,
    })
}

/// Send a mail from one of the user's mailboxes.
async fn send_mail(State(app): State<App>, h: HeaderMap, Json(b): Json<SendBody>) -> Res {
    let user = user_of(&app, &h)?;
    if clean(&b.to).is_empty() && clean(&b.cc).is_empty() && clean(&b.bcc).is_empty() {
        return Err(fail(StatusCode::BAD_REQUEST, "Add someone to send it to"));
    }
    let mailbox = b.mailbox;
    let (imap, email, password) = mail::mailbox_of(&app, user, mailbox)?;
    let out = outgoing(&app, user, email, b)?;
    let msg = send::build(&out, false).map_err(|e| fail(StatusCode::BAD_REQUEST, e))?;
    let r = tokio::task::spawn_blocking(move || send::deliver(&imap, &password, &msg, true)).await.map_err(internal)?;
    match r {
        Ok(()) => {
            println!("[send] mailbox {mailbox} sent a mail");
            Ok(Json(json!({ "ok": true })))
        }
        Err(e) => {
            println!("[send] mailbox {mailbox}: {e}");
            Err(fail(StatusCode::BAD_GATEWAY, format!("Not sent: {e}")))
        }
    }
}

/// Keep a draft in the mailbox's Drafts folder; it shows in the drafts list after the fetch
/// that follows.
async fn save_draft(State(app): State<App>, h: HeaderMap, Json(b): Json<SendBody>) -> Res {
    let user = user_of(&app, &h)?;
    let mailbox = b.mailbox;
    let (imap, email, password) = mail::mailbox_of(&app, user, mailbox)?;
    let out = outgoing(&app, user, email, b)?;
    let msg = send::build(&out, true).map_err(|e| fail(StatusCode::BAD_REQUEST, e))?;
    let r = tokio::task::spawn_blocking(move || send::save_draft(&imap, &password, &msg)).await.map_err(internal)?;
    if let Err(e) = r {
        println!("[drafts] mailbox {mailbox}: {e}");
        return Err(fail(StatusCode::BAD_GATEWAY, format!("Draft not saved: {e}")));
    }
    sync_soon(&app, mailbox);
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct TestPush {
    token: String,
}

/// A notification to this iPhone now, to see that the whole chain works.
async fn test_push(State(app): State<App>, h: HeaderMap, Json(b): Json<TestPush>) -> Res {
    let user = user_of(&app, &h)?;
    let Some(push) = app.push.clone() else { return Err(fail(StatusCode::SERVICE_UNAVAILABLE, "Notifications aren't set up on the server")) };
    let token = b.token.trim().to_lowercase();
    let env: String = {
        let db = app.db.lock().unwrap();
        db.query_row("SELECT env FROM devices WHERE token = ?1 AND user_id = ?2", rusqlite::params![token, user], |r| r.get(0))
            .map_err(|_| fail(StatusCode::NOT_FOUND, "This iPhone isn't registered on the server yet"))?
    };
    let alert = push::Alert { title: "Lofimail".into(), body: "Test notification: notifications work.".into(), thread: "test".into(), message_id: 0 };
    let sent = tokio::task::spawn_blocking(move || push.send(&token, &env, &alert)).await.map_err(internal)?;
    match sent {
        push::Sent::Ok => Ok(Json(json!({ "ok": true }))),
        push::Sent::Gone => Err(fail(StatusCode::GONE, "Apple says this iPhone no longer takes notifications from Lofimail")),
        push::Sent::Failed(e) => {
            println!("[push] test: {e}");
            Err(fail(StatusCode::BAD_GATEWAY, format!("Apple refused it: {e}")))
        }
    }
}

async fn remove_device(State(app): State<App>, h: HeaderMap, Path(token): Path<String>) -> Res {
    let user = user_of(&app, &h)?;
    let db = app.db.lock().unwrap();
    db.execute("DELETE FROM devices WHERE token = ?1 AND user_id = ?2", rusqlite::params![token.to_lowercase(), user]).map_err(internal)?;
    Ok(Json(json!({ "ok": true })))
}

async fn mailboxes(State(app): State<App>, h: HeaderMap) -> Res {
    let user = user_of(&app, &h)?;
    let db = app.db.lock().unwrap();
    let mut q = db.prepare("SELECT id, email, host, status, last_error, last_sync FROM mailboxes WHERE user_id = ?1 ORDER BY id").map_err(internal)?;
    let rows = q
        .query_map([user], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?, "email": r.get::<_, String>(1)?, "host": r.get::<_, String>(2)?,
                "status": r.get::<_, String>(3)?, "last_error": r.get::<_, Option<String>>(4)?, "last_sync": r.get::<_, Option<i64>>(5)?,
            }))
        })
        .map_err(internal)?;
    Ok(Json(json!({ "mailboxes": rows.filter_map(Result::ok).collect::<Vec<_>>() })))
}

/// Every mailbox of the account with its password, for an app that signs in: the Lofimail
/// password is then the only one the person keeps.
async fn credentials(State(app): State<App>, h: HeaderMap) -> Res {
    let user = user_of(&app, &h)?;
    let db = app.db.lock().unwrap();
    let mut q = db.prepare("SELECT email, host, port, username, pw_sealed FROM mailboxes WHERE user_id = ?1 ORDER BY id").map_err(internal)?;
    let k = &app.key;
    let rows = q
        .query_map([user], |r| {
            Ok(json!({
                "email": r.get::<_, String>(0)?, "host": r.get::<_, String>(1)?, "port": r.get::<_, i64>(2)?,
                "username": r.get::<_, String>(3)?, "password": k.open_str(&r.get::<_, Vec<u8>>(4)?),
            }))
        })
        .map_err(internal)?;
    Ok(Json(json!({ "mailboxes": rows.filter_map(Result::ok).collect::<Vec<_>>() })))
}

#[derive(Deserialize)]
struct AddMailbox {
    email: String,
    password: String,
    host: Option<String>,
    port: Option<u16>,
    username: Option<String>,
}

/// Try the password on the mail server before keeping it.
async fn try_login(imap: fetch::Imap, password: String) -> Result<fetch::Imap, (StatusCode, Json<Value>)> {
    tokio::task::spawn_blocking(move || fetch::connect(&imap, &password).map(|mut s| {
        let _ = s.logout();
        imap
    }))
    .await
    .map_err(internal)?
    .map_err(|e| fail(StatusCode::BAD_REQUEST, e))
}

fn sync_soon(app: &App, id: i64) {
    let app = app.clone();
    std::thread::spawn(move || fetch::sync_mailbox(&app, id));
}

async fn add_mailbox(State(app): State<App>, h: HeaderMap, Json(b): Json<AddMailbox>) -> Res {
    let user = user_of(&app, &h)?;
    let email = b.email.trim().to_lowercase();
    let host = match b.host.filter(|s| !s.trim().is_empty()) {
        Some(h) => h.trim().to_string(),
        None => fetch::guess_server(&email).map(str::to_string).ok_or_else(|| fail(StatusCode::BAD_REQUEST, "Give the IMAP server (host) for this address"))?,
    };
    let imap = fetch::Imap { host, port: b.port.unwrap_or(993), username: b.username.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| email.clone()) };
    let imap = try_login(imap, b.password.clone()).await?;
    let sealed = app.key.seal(b.password.as_bytes());
    let id = {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO mailboxes (user_id, email, host, port, username, pw_sealed) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![user, email, imap.host, imap.port, imap.username, sealed],
        )
        .map_err(|_| fail(StatusCode::CONFLICT, "This mailbox is already added"))?;
        db.last_insert_rowid()
    };
    sync_soon(&app, id);
    Ok(Json(json!({ "id": id })))
}

/// Settings → Sync: how often the server checks this account's mailboxes, and which mail it keeps.
async fn sync_get(State(app): State<App>, h: HeaderMap) -> Res {
    let user = user_of(&app, &h)?;
    let db = app.db.lock().unwrap();
    let (m, d, n) = db
        .query_row("SELECT interval_minutes, days, max_messages FROM sync_settings WHERE user_id = ?1", [user], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
        })
        .unwrap_or((5, 30, 250));
    Ok(Json(json!({ "interval_minutes": m, "days": d, "max_messages": n })))
}

#[derive(Deserialize)]
struct SyncBody {
    interval_minutes: i64,
    days: i64,
    max_messages: i64,
}

async fn sync_put(State(app): State<App>, h: HeaderMap, Json(b): Json<SyncBody>) -> Res {
    let user = user_of(&app, &h)?;
    // The Mac app's choices only.
    if ![0, 1, 5, 15, 30].contains(&b.interval_minutes) || ![7, 30, 90, 365].contains(&b.days) || ![100, 250, 500, 1000].contains(&b.max_messages) {
        return Err(fail(StatusCode::BAD_REQUEST, "unknown value"));
    }
    app.db
        .lock()
        .unwrap()
        .execute(
            "INSERT INTO sync_settings (user_id, interval_minutes, days, max_messages) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(user_id) DO UPDATE SET interval_minutes = ?2, days = ?3, max_messages = ?4",
            rusqlite::params![user, b.interval_minutes, b.days, b.max_messages],
        )
        .map_err(internal)?;
    // The new window applies now, not at the next check.
    tokio::task::spawn_blocking(move || sync_user(&app, user));
    Ok(Json(json!({ "ok": true })))
}

/// Refresh Now: fetch every mailbox of this account, then answer.
async fn sync_now(State(app): State<App>, h: HeaderMap) -> Res {
    let user = user_of(&app, &h)?;
    tokio::task::spawn_blocking(move || sync_user(&app, user)).await.map_err(internal)?;
    Ok(Json(json!({ "ok": true })))
}

fn sync_user(app: &App, user: i64) {
    let ids: Vec<i64> = {
        let db = app.db.lock().unwrap();
        let mut q = match db.prepare("SELECT id FROM mailboxes WHERE user_id = ?1 AND status != 'auth_failed'") {
            Ok(q) => q,
            Err(_) => return,
        };
        let rows = q.query_map([user], |r| r.get(0));
        rows.map(|r| r.filter_map(Result::ok).collect()).unwrap_or_default()
    };
    for id in ids {
        fetch::sync_mailbox(app, id);
    }
}

#[derive(Deserialize)]
struct NewPassword {
    password: String,
}

/// A mailbox's password changed: test the new one, keep it, and fetch again at once.
async fn change_password(State(app): State<App>, h: HeaderMap, Path(id): Path<i64>, Json(b): Json<NewPassword>) -> Res {
    let user = user_of(&app, &h)?;
    let imap = {
        let db = app.db.lock().unwrap();
        db.query_row("SELECT host, port, username FROM mailboxes WHERE id = ?1 AND user_id = ?2", rusqlite::params![id, user], |r| {
            Ok(fetch::Imap { host: r.get(0)?, port: r.get::<_, i64>(1)? as u16, username: r.get(2)? })
        })
        .map_err(|_| fail(StatusCode::NOT_FOUND, "No such mailbox"))?
    };
    try_login(imap, b.password.clone()).await?;
    let sealed = app.key.seal(b.password.as_bytes());
    {
        let db = app.db.lock().unwrap();
        db.execute("UPDATE mailboxes SET pw_sealed = ?2, status = 'ok', last_error = NULL WHERE id = ?1", rusqlite::params![id, sealed]).map_err(internal)?;
    }
    sync_soon(&app, id);
    Ok(Json(json!({ "ok": true })))
}

/// Read, unread, star, unstar, archive, spam, not spam or trash one message, in whatever
/// folder it is: done on the mail server, then here. A moved mail leaves its folder's list
/// at once; the fetch brings it back in the folder it went to.
async fn act(State(app): State<App>, h: HeaderMap, Path((id, action)): Path<(i64, String)>) -> Res {
    let user = user_of(&app, &h)?;
    let action = actions::Action::parse(&action).ok_or_else(|| fail(StatusCode::NOT_FOUND, "No such action"))?;
    let (imap, uid, sealed, folder, mailbox) = {
        let db = app.db.lock().unwrap();
        db.query_row(
            "SELECT b.host, b.port, b.username, m.uid, b.pw_sealed, m.folder, m.mailbox_id FROM messages m JOIN mailboxes b ON b.id = m.mailbox_id WHERE m.id = ?1 AND b.user_id = ?2",
            rusqlite::params![id, user],
            |r| {
                Ok((
                    fetch::Imap { host: r.get(0)?, port: r.get::<_, i64>(1)? as u16, username: r.get(2)? },
                    r.get::<_, i64>(3)? as u32,
                    r.get::<_, Vec<u8>>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?,
                ))
            },
        )
        .map_err(|_| fail(StatusCode::NOT_FOUND, "No such message"))?
    };
    let password = String::from_utf8_lossy(&app.key.open(&sealed).map_err(internal)?).to_string();
    let r = tokio::task::spawn_blocking(move || actions::apply(&imap, &password, &folder, uid, action)).await.map_err(internal)?;
    let done = match r {
        Ok(done) => done,
        Err(e) => {
            println!("[act] message {id}: {e}");
            return Err(fail(StatusCode::BAD_GATEWAY, e));
        }
    };
    let db = app.db.lock().unwrap();
    let _ = match action {
        actions::Action::Read => db.execute("UPDATE messages SET unread = 0 WHERE id = ?1", [id]),
        actions::Action::Unread => db.execute("UPDATE messages SET unread = 1 WHERE id = ?1", [id]),
        actions::Action::Star => db.execute("UPDATE messages SET starred = 1 WHERE id = ?1", [id]),
        actions::Action::Unstar => db.execute("UPDATE messages SET starred = 0 WHERE id = ?1", [id]),
        _ if done => db.execute("DELETE FROM messages WHERE id = ?1", [id]),
        _ => Ok(0),
    };
    drop(db);
    // Back in the Inbox: fetched now rather than at the next check.
    if done && action == actions::Action::NotSpam {
        sync_soon(&app, mailbox);
    }
    Ok(Json(json!({ "ok": true })))
}

/// One message, whole: who it went to, its text and its HTML, its files, its invitation.
async fn message(State(app): State<App>, h: HeaderMap, Path(id): Path<i64>) -> Res {
    let user = user_of(&app, &h)?;
    let raw = mail::raw_of(&app, user, id)?;
    let msg = mail_parser::MessageParser::default().parse(&raw).ok_or_else(|| internal("unreadable message"))?;
    let list = |a: Option<&mail_parser::Address>| -> Vec<String> { a.map(|a| a.iter().filter_map(|x| x.address().map(str::to_string)).collect()).unwrap_or_default() };
    let from = msg.from().and_then(|a| a.first());
    let files: Vec<Value> = mail::attachments(&msg).into_iter().map(|(i, name, mime, size)| json!({ "index": i, "name": name, "mime": mime, "size": size })).collect();
    Ok(Json(json!({
        "id": id,
        "from_name": from.and_then(|x| x.name()).unwrap_or(""),
        "from_addr": from.and_then(|x| x.address()).unwrap_or(""),
        "to": list(msg.to()),
        "cc": list(msg.cc()),
        "subject": msg.subject().unwrap_or("(no subject)"),
        "date": msg.date().map(|d| d.to_timestamp()),
        "text": msg.body_text(0).map(|t| t.to_string()),
        "html": msg.body_html(0).map(|t| inline_images(&msg, &t)),
        "attachments": files,
        "event": mail::invitation(&msg).map(|e| mail::event_json(&e)),
    })))
}

/// Images pasted in the mail are named in its HTML as cid:…, a part of the same mail. The
/// iPhone gets the HTML alone, so each one goes in it as a data: address.
fn inline_images(msg: &mail_parser::Message, html: &str) -> String {
    use base64::Engine;
    use mail_parser::MimeHeaders;
    if !html.contains("cid:") {
        return html.to_string();
    }
    let mut out = html.to_string();
    for part in &msg.parts {
        let Some(id) = part.content_id() else { continue };
        let id = id.trim().trim_start_matches('<').trim_end_matches('>');
        let cid = format!("cid:{id}");
        if id.is_empty() || !out.contains(&cid) {
            continue;
        }
        let mime = part.content_type().map(|c| format!("{}/{}", c.c_type, c.subtype().unwrap_or("octet-stream"))).unwrap_or_else(|| "application/octet-stream".into());
        let data = base64::engine::general_purpose::STANDARD.encode(part.contents());
        out = out.replace(&cid, &format!("data:{mime};base64,{data}"));
    }
    out
}

/// Every route of the API (server/API.md).
fn router(app: App) -> Router {
    Router::new()
        .route("/api/health", get(|| async { Json(json!({ "ok": true })) }))
        .route("/api/signup", post(signup))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/mailboxes", get(mailboxes).post(add_mailbox))
        .route("/api/mailboxes/:id/password", put(change_password))
        .route("/api/credentials", get(credentials))
        .route("/api/folders", get(mail::folders))
        .route("/api/search", get(mail::search))
        .route("/api/messages", get(mail::messages))
        .route("/api/messages/:id", get(message))
        .route("/api/messages/:id/raw", get(mail::raw))
        .route("/api/messages/:id/attachments/:index", get(mail::attachment))
        .route("/api/messages/:id/snooze", post(mail::snooze))
        .route("/api/messages/:id/unsnooze", post(mail::unsnooze))
        .route("/api/messages/:id/rsvp", post(mail::rsvp))
        .route("/api/messages/:id/:action", post(act))
        .route("/api/drafts", post(save_draft).layer(DefaultBodyLimit::max(BIG_BODY)))
        .route("/api/drafts/:id", delete(mail::delete_draft))
        .route("/api/blocked", get(mail::blocked_list).post(mail::block))
        .route("/api/blocked/:addr", delete(mail::unblock))
        .route("/api/people/:addr", get(mail::person))
        .route("/api/categories", get(mail::categories).put(mail::set_category))
        .route("/api/devices", post(add_device))
        .route("/api/send", post(send_mail).layer(DefaultBodyLimit::max(BIG_BODY)))
        .route("/api/sync", get(sync_get).put(sync_put))
        .route("/api/sync/now", post(sync_now))
        .route("/api/devices/test", post(test_push))
        .route("/api/devices/:token", delete(remove_device))
        .route("/api/integrations/opentodo", get(todo::get).put(todo::put).delete(todo::delete))
        .route("/api/todo", post(todo::add))
        .route("/api/events", get(events::wait))
        .with_state(app)
}

#[tokio::main]
async fn main() {
    let dir = std::path::PathBuf::from(std::env::var("MAILCHAT_DATA").unwrap_or_else(|_| "data".into()));
    std::fs::create_dir_all(&dir).expect("can't create the data folder");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    let key = crypto::load_key(&dir).unwrap_or_else(|e| panic!("{e}"));
    let conn = db::open(&dir).unwrap_or_else(|e| panic!("database: {e}"));
    let invite = std::env::var("MAILCHAT_INVITE").ok().filter(|s| !s.is_empty());
    if invite.is_none() {
        println!("MAILCHAT_INVITE is not set: no one can create an account");
    }
    let push = push::Apns::from_env().map(Arc::new);
    println!("{}", if push.is_some() { "Notifications on (APNs)" } else { "APNS_KEY_PATH, APNS_KEY_ID or APNS_TEAM_ID not set: no notifications" });
    let app = App { db: Arc::new(Mutex::new(conn)), key: Arc::new(key), invite, push, events: Arc::new(events::Events::new()) };

    let poller = app.clone();
    std::thread::spawn(move || fetch::poll_forever(poller, std::time::Duration::from_secs(60)));
    let backfill = app.clone();
    std::thread::spawn(move || fetch::backfill_bulk(&backfill));

    let routes = router(app);

    let addr = std::env::var("MAILCHAT_ADDR").unwrap_or_else(|_| "127.0.0.1:8787".into());
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap_or_else(|e| panic!("can't listen on {addr}: {e}"));
    println!("Lofimail server on http://{addr} (data in {})", dir.display());
    axum::serve(listener, routes).await.unwrap();
}

#[cfg(test)]
mod tests {
    /// The routes fit together (axum checks that when the router is built, not when compiling).
    #[test]
    fn routes_build() {
        let dir = std::env::temp_dir().join(format!("mailchat-router-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let app = super::App {
            db: std::sync::Arc::new(std::sync::Mutex::new(super::db::open(&dir).unwrap())),
            key: std::sync::Arc::new(super::crypto::load_key(&dir).unwrap()),
            invite: None,
            push: None,
            events: std::sync::Arc::new(super::events::Events::new()),
        };
        let _ = super::router(app);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
