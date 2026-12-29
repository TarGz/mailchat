// Add to Todo, for the account: its OpenTodo server address and token are kept here, so each
// iPhone, iPad and Mac signed in to the account uses them without pasting the token again.
// The token is sealed (crypto.rs) and never sent back: the apps send the task here, and this
// server posts it to OpenTodo (POST /api/v1/tasks).
use crate::{fail, internal, user_of, App, Res};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

const KIND: &str = "opentodo";

/// "todo.example.com/" and "https://todo.example.com" are the same server.
fn normalize(url: &str) -> String {
    let u = url.trim().trim_end_matches('/');
    if u.is_empty() || u.contains("://") {
        u.to_string()
    } else {
        format!("https://{u}")
    }
}

/// The address and sealed token of this account's OpenTodo, if set.
fn stored(app: &App, user: i64) -> Option<(String, Option<Vec<u8>>)> {
    let db = app.db.lock().unwrap();
    db.query_row("SELECT url, token_sealed FROM integrations WHERE user_id = ?1 AND kind = ?2", rusqlite::params![user, KIND], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })
    .ok()
}

/// → {"url": "https://…", "has_token": true}. Never the token.
pub async fn get(State(app): State<App>, h: HeaderMap) -> Res {
    let user = user_of(&app, &h)?;
    let (url, sealed) = stored(&app, user).unwrap_or_default();
    Ok(Json(json!({ "url": url, "has_token": sealed.is_some_and(|s| !s.is_empty()) })))
}

#[derive(Deserialize)]
pub struct Settings {
    url: String,
    /// Empty or missing: keep the token already saved.
    #[serde(default)]
    token: Option<String>,
}

pub async fn put(State(app): State<App>, h: HeaderMap, Json(b): Json<Settings>) -> Res {
    let user = user_of(&app, &h)?;
    let url = normalize(&b.url);
    if !url.is_empty() && !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(fail(StatusCode::BAD_REQUEST, "The OpenTodo address must start with https://"));
    }
    let token = b.token.as_deref().map(str::trim).filter(|t| !t.is_empty());
    let db = app.db.lock().unwrap();
    match token {
        Some(t) => db.execute(
            "INSERT INTO integrations (user_id, kind, url, token_sealed) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(user_id, kind) DO UPDATE SET url = ?3, token_sealed = ?4",
            rusqlite::params![user, KIND, url, app.key.seal_str(t)],
        ),
        // A token goes only to the server it was made on: a new address drops it.
        None => db.execute(
            "INSERT INTO integrations (user_id, kind, url) VALUES (?1, ?2, ?3)
             ON CONFLICT(user_id, kind) DO UPDATE SET url = ?3, token_sealed = CASE WHEN url = ?3 THEN token_sealed ELSE NULL END",
            rusqlite::params![user, KIND, url],
        ),
    }
    .map_err(internal)?;
    let has: bool = db
        .query_row("SELECT token_sealed IS NOT NULL AND length(token_sealed) > 0 FROM integrations WHERE user_id = ?1 AND kind = ?2", rusqlite::params![user, KIND], |r| r.get(0))
        .unwrap_or(false);
    Ok(Json(json!({ "ok": true, "has_token": has })))
}

pub async fn delete(State(app): State<App>, h: HeaderMap) -> Res {
    let user = user_of(&app, &h)?;
    app.db.lock().unwrap().execute("DELETE FROM integrations WHERE user_id = ?1 AND kind = ?2", rusqlite::params![user, KIND]).map_err(internal)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct Task {
    title: String,
    #[serde(default)]
    description: String,
    /// The mail's Message-ID: OpenTodo keeps it as the task's origin.
    #[serde(default)]
    message_id: Option<String>,
    /// The same key twice gives the same task, not a second one.
    #[serde(default)]
    key: Option<String>,
}

/// POST /api/todo: the task goes to the account's OpenTodo. OpenTodo's refusals come back as
/// 502 with its reason, never as 401, which the apps take as "signed out of Lofimail".
pub async fn add(State(app): State<App>, h: HeaderMap, Json(b): Json<Task>) -> Res {
    let user = user_of(&app, &h)?;
    let (url, sealed) = stored(&app, user).ok_or_else(|| fail(StatusCode::BAD_REQUEST, "Set your OpenTodo server in Settings → To-do"))?;
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(fail(StatusCode::BAD_REQUEST, "Set your OpenTodo server in Settings → To-do"));
    }
    let sealed = sealed.filter(|s| !s.is_empty()).ok_or_else(|| fail(StatusCode::BAD_REQUEST, "Paste your OpenTodo token in Settings → To-do"))?;
    let token = app.key.open_str(&sealed);
    if token.is_empty() {
        return Err(internal("the OpenTodo token can't be read"));
    }
    let title: String = if b.title.trim().is_empty() { "(no subject)".into() } else { b.title.chars().take(500).collect() };
    // For today: a task without a date waits unseen at the bottom of Later in TADAH.
    let today = chrono::Utc::now().with_timezone(&chrono_tz::Europe::Paris).format("%Y-%m-%d").to_string();
    let mut body: Value = json!({ "title": title, "description": b.description, "due": { "date": today } });
    if let Some(id) = b.message_id.as_ref().filter(|i| !i.is_empty() && i.len() <= 512) {
        body["origin"] = json!({ "kind": "email", "id": id, "title": title });
    }
    let key = b.key.filter(|k| !k.is_empty() && k.len() <= 200);
    tokio::task::spawn_blocking(move || post(&url, &token, key.as_deref(), &body)).await.map_err(internal)?.map(|_| Json(json!({ "ok": true })))
}

/// The same mail added again another day: its key is known, only the due date differs. One mail
/// stays one task. The other refusals (a task deleted for good) are still told.
fn already_there(answer: &str) -> bool {
    answer.contains("idempotency_conflict") && !answer.contains("permanently deleted")
}

fn post(base: &str, token: &str, key: Option<&str>, body: &Value) -> Result<(), (StatusCode, Json<Value>)> {
    let gate = StatusCode::BAD_GATEWAY;
    // IPv4 only, as for the mail servers: this machine's IPv6 route is not to be trusted.
    let http = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
        .user_agent(concat!("Lofimail-server/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(internal)?;
    let mut req = http.post(format!("{base}/api/v1/tasks")).bearer_auth(token).json(body);
    if let Some(k) = key {
        req = req.header("Idempotency-Key", k);
    }
    let r = req.send().map_err(|e| fail(gate, format!("OpenTodo couldn't be reached: {e}")))?;
    let code = r.status().as_u16();
    if r.status().is_success() {
        return Ok(());
    }
    let text = r.text().unwrap_or_default();
    if already_there(&text) {
        return Ok(());
    }
    let msg = serde_json::from_str::<Value>(&text).ok().and_then(|v| v["error"]["message"].as_str().map(String::from)).unwrap_or_default();
    println!("[todo] OpenTodo answered {code}");
    Err(fail(
        gate,
        match code {
            401 => "OpenTodo refused the token: create a new one and paste it in Settings → To-do".to_string(),
            403 => format!("OpenTodo doesn't let this token create tasks ({msg})"),
            _ => format!("OpenTodo answered {code}: {msg}"),
        },
    ))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_same_mail_another_day_is_already_there() {
        assert!(super::already_there(r#"{"error":{"code":"idempotency_conflict","message":"this Idempotency-Key was already used for a create with different content; nothing was changed (use a new key)"}}"#));
        assert!(!super::already_there(r#"{"error":{"code":"idempotency_conflict","message":"this Idempotency-Key was used for an entity that has since been permanently deleted; use a new key"}}"#));
        assert!(!super::already_there(r#"{"error":{"code":"unauthorized","message":"bad token"}}"#));
    }
}
