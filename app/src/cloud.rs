// The Lofimail account, on the Lofimail server (https://mailchat.terraz.org): sign up, sign in,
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
    /// The account's OpenTodo server address, and whether it holds a token.
    OpenTodo { url: String, has_token: bool },
    /// Settings → To-do saved in the account (with a token or not), or why not.
    /// has_token: whether the account still holds a token (a new address drops it).
    OpenTodoSaved { with_token: bool, result: Result<bool, String> },
    /// The categories the account chose for senders (Move to…), by lower-case address.
    Categories(std::collections::HashMap<String, String>),
    /// Move to… did not reach the server: (address, why).
    CategoryFailed(String, String),
    /// New mail the server just fetched: (mailbox, IMAP uid, sender, subject, kind: people/orders/others).
    NewMail(Vec<(String, u32, String, String, String)>),
}

/// Bumped to stop the listener: a listener whose number is no longer this one ends.
static LISTEN_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// When the server last answered the listener (Unix time).
static LISTEN_OK: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

pub fn stop_listening() {
    LISTEN_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    LISTEN_OK.store(0, std::sync::atomic::Ordering::SeqCst);
}

/// Listen to the server for new mail, until stop_listening or sign-out. The server answers
/// at once when mail comes, or empty after 25 s; on an error, wait and try again, slower each time.
pub fn listen(token: String, tx: Sender<SyncEvent>, ctx: eframe::egui::Context) {
    use std::sync::atomic::Ordering::SeqCst;
    let gen = LISTEN_GEN.fetch_add(1, SeqCst) + 1;
    std::thread::spawn(move || {
        let auth = format!("Bearer {token}");
        let Ok(tls) = native_tls::TlsConnector::new() else { return };
        let a = ureq::AgentBuilder::new().tls_connector(std::sync::Arc::new(tls)).timeout(std::time::Duration::from_secs(80)).build();
        let mut after: Option<u64> = None;
        let mut pause = 5;
        while LISTEN_GEN.load(SeqCst) == gen {
            let url = match after {
                Some(n) => format!("{SERVER}/api/events?after={n}"),
                None => format!("{SERVER}/api/events"),
            };
            match call(a.get(&url).set("Authorization", &auth), None) {
                Ok(v) => {
                    if LISTEN_GEN.load(SeqCst) != gen {
                        return;
                    }
                    LISTEN_OK.store(chrono::Utc::now().timestamp(), SeqCst);
                    pause = 5;
                    let s = |m: &Value, k: &str| m[k].as_str().unwrap_or_default().to_string();
                    let mails: Vec<(String, u32, String, String, String)> = v["mails"]
                        .as_array()
                        .map(|l| l.iter().map(|m| (s(m, "mailbox"), m["uid"].as_u64().unwrap_or(0) as u32, s(m, "who"), s(m, "subject"), s(m, "kind"))).collect())
                        .unwrap_or_default();
                    after = v["seq"].as_u64().or(after);
                    if !mails.is_empty() {
                        let _ = tx.send(SyncEvent::Cloud(CloudEvent::NewMail(mails)));
                        ctx.request_repaint();
                    }
                }
                Err((401, _)) => {
                    LISTEN_OK.store(0, SeqCst);
                    return;
                }
                Err((code, e)) => {
                    LISTEN_OK.store(0, SeqCst);
                    eprintln!("[listen] {code} {e}: trying again in {pause} s");
                    std::thread::sleep(std::time::Duration::from_secs(pause));
                    pause = (pause * 2).min(120);
                }
            }
        }
    });
}

/// The account's OpenTodo settings. A token this Mac kept in its keychain before 0.37 goes to
/// the account first, once, and leaves the keychain only when the server has it (an account
/// that already has one keeps its own).
pub fn opentodo(token: String, old_url: String, tx: Sender<SyncEvent>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let auth = format!("Bearer {token}");
        let Ok(a) = agent() else { return };
        let get = || call(a.get(&format!("{SERVER}/api/integrations/opentodo")).set("Authorization", &auth), None);
        let mut r = get();
        if let (Ok(v), Some(old)) = (&r, crate::todo::old_token(&old_url)) {
            let moved = if v["has_token"].as_bool() == Some(true) {
                true
            } else {
                call(a.put(&format!("{SERVER}/api/integrations/opentodo")).set("Authorization", &auth), Some(json!({ "url": old_url, "token": old })))
                    .is_ok()
            };
            if moved {
                crate::todo::forget_old_token(&old_url);
                eprintln!("[mailchat] OpenTodo token moved from this Mac's keychain to the Lofimail account");
                r = get();
            }
        }
        let ev = match r {
            Ok(v) => CloudEvent::OpenTodo { url: v["url"].as_str().unwrap_or("").to_string(), has_token: v["has_token"].as_bool().unwrap_or(false) },
            Err((401, _)) => CloudEvent::Expired,
            Err(_) => return,
        };
        let _ = tx.send(SyncEvent::Cloud(ev));
        ctx.request_repaint();
    });
}

/// Keep the OpenTodo server address in the account, and the token when one is given.
pub fn set_opentodo(token: String, url: String, todo_token: Option<String>, tx: Sender<SyncEvent>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let with_token = todo_token.is_some();
        let mut body = json!({ "url": url });
        if let Some(t) = todo_token {
            body["token"] = json!(t.trim());
        }
        let r = agent()
            .map_err(|e| (0, e))
            .and_then(|a| call(a.put(&format!("{SERVER}/api/integrations/opentodo")).set("Authorization", &format!("Bearer {token}")), Some(body)));
        let ev = match r {
            Ok(v) => CloudEvent::OpenTodoSaved { with_token, result: Ok(v["has_token"].as_bool().unwrap_or(false)) },
            Err((401, _)) => CloudEvent::Expired,
            Err((_, e)) => CloudEvent::OpenTodoSaved { with_token, result: Err(e) },
        };
        let _ = tx.send(SyncEvent::Cloud(ev));
        ctx.request_repaint();
    });
}

/// Add to todo through the account: the Lofimail server posts the task with its OpenTodo token.
/// Err((404, _)): a server older than 0.37.
pub fn add_todo(token: &str, body: Value) -> Result<(), (u16, String)> {
    let a = agent().map_err(|e| (0, e))?;
    call(a.post(&format!("{SERVER}/api/todo")).set("Authorization", &format!("Bearer {token}")), Some(body)).map(|_| ())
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

/// Ask the server which category each corrected sender goes to.
pub fn categories(token: String, tx: Sender<SyncEvent>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let r = agent().map_err(|e| (0, e)).and_then(|a| call(a.get(&format!("{SERVER}/api/categories")).set("Authorization", &format!("Bearer {token}")), None));
        let ev = match r {
            Ok(v) => CloudEvent::Categories(
                v["categories"]
                    .as_object()
                    .map(|o| o.iter().filter_map(|(k, c)| Some((k.to_lowercase(), c.as_str()?.to_string()))).collect())
                    .unwrap_or_default(),
            ),
            Err((401, _)) => CloudEvent::Expired,
            Err(_) => return,
        };
        let _ = tx.send(SyncEvent::Cloud(ev));
        ctx.request_repaint();
    });
}

/// Move to… on the server: this sender's mail goes to `category` on every device; None forgets it.
pub fn set_category(token: String, addr: String, category: Option<&'static str>, tx: Sender<SyncEvent>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let r = agent().map_err(|e| (0, e)).and_then(|a| {
            call(a.put(&format!("{SERVER}/api/categories")).set("Authorization", &format!("Bearer {token}")), Some(json!({ "addr": addr, "category": category })))
        });
        let ev = match r {
            Ok(_) => return,
            Err((401, _)) => CloudEvent::Expired,
            Err((_, e)) => CloudEvent::CategoryFailed(addr, e),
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
        Err(e) => Err((0, format!("Couldn't reach the Lofimail server: {e}"))),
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
