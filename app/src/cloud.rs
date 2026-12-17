// The MailChat account, on the MailChat server (https://mailchat.terraz.org): sign up, sign in,
// and keep the server's copy of each mailbox (its address, server and password) up to date,
// so the server can fetch the mail when this Mac is off. Mail itself is still read here
// directly from each mailbox. The sign-in token stays in this Mac's keychain.
use crate::sync::{ImapAccount, SyncEvent};
use serde_json::{json, Value};
use std::sync::mpsc::Sender;

pub const SERVER: &str = "https://mailchat.terraz.org";
const KEYCHAIN_SERVICE: &str = "mailchat-account";

pub enum CloudEvent {
    /// Signed in (or signed up) as this address, with this token.
    SignedIn { email: String, token: String },
    SignInFailed(String),
    /// The server now has these mailboxes, or could not take them (address, error).
    Pushed { saved: Vec<String>, failed: Vec<(String, String)> },
    /// The mailboxes the server has: address, its state ("ok", "error", "auth_failed"), the
    /// last error, and when it last fetched (Unix time).
    Status(Vec<(String, String, Option<String>, Option<i64>)>),
    /// The token no longer works (signed out elsewhere, account gone).
    Expired,
    /// The account's mailboxes with their passwords, or why they couldn't be had.
    Credentials(Result<Vec<Cred>, String>),
}

pub struct Cred {
    pub email: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
}

/// Ask the server for the account's mailboxes and their passwords.
pub fn credentials(token: String, tx: Sender<SyncEvent>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let r = agent().map_err(|e| (0, e)).and_then(|a| call(a.get(&format!("{SERVER}/api/credentials")).set("Authorization", &format!("Bearer {token}")), None));
        let ev = match r {
            Ok(v) => CloudEvent::Credentials(Ok(v["mailboxes"]
                .as_array()
                .map(|l| {
                    l.iter()
                        .map(|m| Cred {
                            email: m["email"].as_str().unwrap_or("").to_string(),
                            host: m["host"].as_str().unwrap_or("").to_string(),
                            port: m["port"].as_u64().unwrap_or(993) as u16,
                            username: m["username"].as_str().unwrap_or("").to_string(),
                            password: m["password"].as_str().unwrap_or("").to_string(),
                        })
                        .filter(|c| !c.email.is_empty())
                        .collect()
                })
                .unwrap_or_default())),
            Err((401, _)) => CloudEvent::Expired,
            Err((_, e)) => CloudEvent::Credentials(Err(e)),
        };
        let _ = tx.send(SyncEvent::Cloud(ev));
        ctx.request_repaint();
    });
}

/// Ask the server which mailboxes it has, and how their fetching goes.
pub fn status(token: String, tx: Sender<SyncEvent>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let r = agent().map_err(|e| (0, e)).and_then(|a| call(a.get(&format!("{SERVER}/api/mailboxes")).set("Authorization", &format!("Bearer {token}")), None));
        let ev = match r {
            Ok(v) => CloudEvent::Status(
                v["mailboxes"]
                    .as_array()
                    .map(|l| {
                        l.iter()
                            .map(|m| (m["email"].as_str().unwrap_or("").to_string(), m["status"].as_str().unwrap_or("").to_string(), m["last_error"].as_str().map(str::to_string), m["last_sync"].as_i64()))
                            .collect()
                    })
                    .unwrap_or_default(),
            ),
            Err((401, _)) => CloudEvent::Expired,
            Err(_) => return,
        };
        let _ = tx.send(SyncEvent::Cloud(ev));
        ctx.request_repaint();
    });
}

fn agent() -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
    Ok(ureq::AgentBuilder::new().tls_connector(std::sync::Arc::new(tls)).timeout(std::time::Duration::from_secs(30)).build())
}

/// The server's answer as JSON, or its error message.
fn call(req: ureq::Request, body: Option<Value>) -> Result<Value, (u16, String)> {
    let res = match body {
        Some(b) => req.set("Content-Type", "application/json").send_string(&b.to_string()),
        None => req.call(),
    };
    let json = |r: ureq::Response| r.into_string().ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
    match res {
        Ok(r) => json(r).ok_or((0, "The server's answer couldn't be read".to_string())),
        Err(ureq::Error::Status(code, r)) => {
            let msg = json(r).and_then(|v| v["error"].as_str().map(str::to_string)).unwrap_or_else(|| format!("server error {code}"));
            Err((code, msg))
        }
        Err(e) => Err((0, format!("Couldn't reach the MailChat server: {e}"))),
    }
}

pub fn save_token(email: &str, token: &str) -> Result<(), String> {
    keyring::Entry::new(KEYCHAIN_SERVICE, email).and_then(|e| e.set_password(token)).map_err(|e| format!("Couldn't save the sign-in in the keychain: {e}"))
}

pub fn load_token(email: &str) -> Option<String> {
    keyring::Entry::new(KEYCHAIN_SERVICE, email).and_then(|e| e.get_password()).ok()
}

pub fn delete_token(email: &str) {
    if let Ok(e) = keyring::Entry::new(KEYCHAIN_SERVICE, email) {
        let _ = e.delete_credential();
    }
}

/// Sign in, or create the account when `invite` is given.
pub fn sign_in(email: String, password: String, invite: Option<String>, tx: Sender<SyncEvent>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let ev = (|| {
            let a = agent().map_err(|e| (0, e))?;
            let v = match &invite {
                Some(code) => call(a.post(&format!("{SERVER}/api/signup")), Some(json!({ "email": email, "password": password, "invite": code })))?,
                None => call(a.post(&format!("{SERVER}/api/login")), Some(json!({ "email": email, "password": password })))?,
            };
            v["token"].as_str().map(str::to_string).ok_or((0, "The server sent no token".to_string()))
        })();
        let _ = tx.send(SyncEvent::Cloud(match ev {
            Ok(token) => CloudEvent::SignedIn { email: email.trim().to_lowercase(), token },
            Err((_, e)) => CloudEvent::SignInFailed(e),
        }));
        ctx.request_repaint();
    });
}

/// Sign out on the server (the token stops working). The keychain entry is removed by the caller.
pub fn sign_out(token: String) {
    std::thread::spawn(move || {
        if let Ok(a) = agent() {
            let _ = call(a.post(&format!("{SERVER}/api/logout")).set("Authorization", &format!("Bearer {token}")), Some(json!({})));
        }
    });
}

/// Give the server these mailboxes with their passwords: added the first time, the password
/// replaced after. The server tests each password on the mailbox before keeping it.
pub fn push_mailboxes(token: String, boxes: Vec<(ImapAccount, String)>, tx: Sender<SyncEvent>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let (mut saved, mut failed) = (Vec::new(), Vec::new());
        let auth = format!("Bearer {token}");
        let a = match agent() {
            Ok(a) => a,
            Err(e) => {
                let _ = tx.send(SyncEvent::Cloud(CloudEvent::Pushed { saved, failed: boxes.into_iter().map(|(b, _)| (b.email, e.clone())).collect() }));
                return;
            }
        };
        for (acc, pw) in boxes {
            let body = json!({ "email": acc.email, "password": pw, "host": acc.host, "port": acc.port, "username": acc.username });
            let r = match call(a.post(&format!("{SERVER}/api/mailboxes")).set("Authorization", &auth), Some(body)) {
                Err((409, _)) => (|| {
                    // Already there: change its password.
                    let list = call(a.get(&format!("{SERVER}/api/mailboxes")).set("Authorization", &auth), None)?;
                    let id = list["mailboxes"]
                        .as_array()
                        .and_then(|v| v.iter().find(|m| m["email"].as_str().is_some_and(|e| e.eq_ignore_ascii_case(&acc.email))))
                        .and_then(|m| m["id"].as_i64())
                        .ok_or((0, "mailbox not found on the server".to_string()))?;
                    call(a.put(&format!("{SERVER}/api/mailboxes/{id}/password")).set("Authorization", &auth), Some(json!({ "password": pw })))
                })(),
                r => r,
            };
            match r {
                Ok(_) => saved.push(acc.email),
                Err((_, e)) => failed.push((acc.email, e)),
            }
        }
        let _ = tx.send(SyncEvent::Cloud(CloudEvent::Pushed { saved, failed }));
        ctx.request_repaint();
    });
}
