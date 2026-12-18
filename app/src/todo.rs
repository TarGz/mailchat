// Add to todo: turn the mail being read into a task, in Reminders (macOS) or in OpenTodo.
//
// Reminders is driven through AppleScript (osascript): the first time, macOS asks whether
// Lofimail may control Reminders. OpenTodo is your own server: POST /api/v1/tasks with a token
// you create there (Settings → Integrations → API tokens). The token stays in this Mac's
// keychain; only the server address is in the shared settings.
use crate::sync::TodoTarget;
use std::sync::mpsc::Sender;
use std::time::Duration;

const KEYCHAIN_SERVICE: &str = "mailchat-opentodo";

/// A task to create, made from one mail.
pub struct Task {
    pub title: String,
    pub note: String,
    /// The mail's Message-ID, when known: OpenTodo keeps it as the task's origin.
    pub message_id: Option<String>,
}

/// Where the task went ("Reminders", "OpenTodo"), or why it didn't.
pub type Outcome = Result<String, String>;

/// The keychain entry is named after the server, written one way only: "https://x.y/" and
/// " https://x.y" are the same server.
fn key(server: &str) -> String {
    server.trim().trim_end_matches('/').to_string()
}

pub fn save_token(server: &str, token: &str) -> Result<(), String> {
    keyring::Entry::new(KEYCHAIN_SERVICE, &key(server)).and_then(|e| e.set_password(token.trim())).map_err(|e| e.to_string())
}

fn load_token(server: &str) -> Result<String, String> {
    keyring::Entry::new(KEYCHAIN_SERVICE, &key(server)).and_then(|e| e.get_password()).map_err(|_| "No OpenTodo token on this Mac: add it in Settings → To-do".to_string())
}

/// Whether this Mac already holds a token for that server.
pub fn has_token(server: &str) -> bool {
    !key(server).is_empty() && load_token(server).is_ok()
}

/// Create the task on its own thread; the outcome comes back on `tx`.
pub fn add(target: TodoTarget, server: String, task: Task, tx: Sender<Outcome>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let out = match target {
            TodoTarget::Reminders => to_reminders(&task),
            TodoTarget::OpenTodo => to_opentodo(&server, &task),
        };
        match &out {
            Ok(w) => eprintln!("[mailchat] todo added in {w}: “{}”", task.title),
            Err(e) => eprintln!("[mailchat] todo not added: {e}"),
        }
        let _ = tx.send(out);
        ctx.request_repaint();
    });
}

fn to_reminders(task: &Task) -> Outcome {
    // The text goes in as arguments, never inside the script: nothing in a subject can run.
    let out = std::process::Command::new("osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "tell application \"Reminders\" to make new reminder with properties {name:item 1 of argv, body:item 2 of argv}",
            "-e",
            "end run",
            &task.title,
            &task.note,
        ])
        .output()
        .map_err(|e| format!("Reminders couldn't be reached: {e}"))?;
    if out.status.success() {
        return Ok("Reminders".into());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    if err.contains("-1743") {
        Err("Lofimail may not control Reminders: allow it in System Settings → Privacy & Security → Automation".into())
    } else {
        Err(format!("Reminders refused: {}", err.trim()))
    }
}

fn to_opentodo(server: &str, task: &Task) -> Outcome {
    let base = server.trim().trim_end_matches('/');
    if !base.starts_with("https://") && !base.starts_with("http://") {
        return Err("Set your OpenTodo server address in Settings → To-do".into());
    }
    let token = load_token(base)?;
    let mut body = serde_json::json!({ "title": task.title, "description": task.note });
    if let Some(id) = task.message_id.as_ref().filter(|i| !i.is_empty() && i.len() <= 512) {
        let title: String = task.title.chars().take(500).collect();
        body["origin"] = serde_json::json!({ "kind": "email", "id": id, "title": title });
    }
    // The same mail twice gives the same task, not a second one.
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        task.message_id.as_deref().unwrap_or(&task.title).hash(&mut h);
        format!("mailchat-{:016x}", h.finish())
    };
    let tls = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
    let agent = ureq::AgentBuilder::new().tls_connector(std::sync::Arc::new(tls)).timeout(Duration::from_secs(15)).build();
    match agent
        .post(&format!("{base}/api/v1/tasks"))
        .set("Authorization", &format!("Bearer {token}"))
        .set("Idempotency-Key", &key)
        .set("User-Agent", concat!("Lofimail/", env!("CARGO_PKG_VERSION")))
        .set("Content-Type", "application/json")
        .send_string(&body.to_string())
    {
        Ok(_) => Ok("OpenTodo".into()),
        Err(ureq::Error::Status(code, resp)) => {
            let msg = resp
                .into_string()
                .ok()
                .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                .and_then(|v| v["error"]["message"].as_str().map(String::from))
                .unwrap_or_default();
            Err(match code {
                401 => "OpenTodo refused the token: create a new one and paste it in Settings → To-do".into(),
                403 => format!("OpenTodo doesn't let this token create tasks ({msg})"),
                _ => format!("OpenTodo answered {code}: {msg}"),
            })
        }
        Err(e) => Err(format!("OpenTodo couldn't be reached: {e}")),
    }
}
