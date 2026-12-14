// The mail, kept on this Mac between launches.
//
// Without this the app starts empty and re-downloads the whole window every time: the UID
// comparison that is supposed to skip what we already have reads the in-memory list, which
// is empty at launch, so nothing is ever skipped. Three hundred bodies pulled from the
// server to show what was already on screen five minutes ago.
//
// Deliberately NOT in the settings folder: settings live in iCloud Drive and follow you
// between Macs, and a mail cache has no business crossing the network. This goes in the
// system cache folder, which is local and which the OS may clear — losing it costs one
// full sync, nothing more.
use std::collections::HashMap;
use std::path::PathBuf;

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use crate::mail::{Bucket, Folder, Msg};

/// What is worth keeping. The raw RFC822 source is not: it doubles the file for something
/// only the message view needs, and it comes back on the next fetch of that message.
#[derive(Serialize, Deserialize)]
pub struct Cached {
    pub uid: Option<u32>,
    pub from_name: String,
    pub from_addr: String,
    pub to: String,
    pub subject: String,
    pub body: String,
    pub received: DateTime<Local>,
    pub unread: bool,
    pub starred: bool,
    pub bulk: bool,
    pub folder: Folder,
    pub bucket: Bucket,
    pub snoozed_until: Option<DateTime<Local>>,
    pub server_box: Option<String>,
    #[serde(default)]
    pub invite: Option<crate::invite::Invite>,
}

#[derive(Serialize, Deserialize, Default)]
struct File {
    /// Keyed by address, not by index: accounts can be removed and reordered.
    accounts: HashMap<String, Vec<Cached>>,
}

fn path() -> Option<PathBuf> {
    Some(dirs::cache_dir()?.join("MailChat").join("mail.json"))
}

pub fn load() -> HashMap<String, Vec<Cached>> {
    path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<File>(&s).ok())
        .map(|f| f.accounts)
        .unwrap_or_default()
}

/// Write the whole cache. Through a temporary file and a rename, so a crash mid-write
/// leaves the previous cache rather than half a file that fails to parse.
pub fn save(accounts: HashMap<String, Vec<Cached>>) {
    let Some(p) = path() else { return };
    if let Some(d) = p.parent() {
        if std::fs::create_dir_all(d).is_err() {
            return;
        }
    }
    let Ok(text) = serde_json::to_string(&File { accounts }) else { return };
    let tmp = p.with_extension("json.tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, &p);
    }
}

pub fn from_msg(m: &Msg) -> Cached {
    Cached {
        uid: m.uid,
        from_name: m.from_name.clone(),
        from_addr: m.from_addr.clone(),
        to: m.to.clone(),
        subject: m.subject.clone(),
        body: m.body.clone(),
        received: m.received,
        unread: m.unread,
        starred: m.starred,
        bulk: m.bulk,
        folder: m.folder,
        bucket: m.bucket,
        snoozed_until: m.snoozed_until,
        server_box: m.server_box.clone(),
        invite: m.invite.clone(),
    }
}

pub fn to_msg(c: Cached, id: usize, account: usize) -> Msg {
    Msg {
        id,
        account,
        from_name: c.from_name,
        from_addr: c.from_addr,
        to: c.to,
        subject: c.subject,
        body: c.body,
        received: c.received,
        unread: c.unread,
        starred: c.starred,
        bulk: c.bulk,
        folder: c.folder,
        bucket: c.bucket,
        snoozed_until: c.snoozed_until,
        attention: None,
        tags: vec![],
        uid: c.uid,
        // Fetched again the next time this message is opened from the server.
        raw: None,
        server_box: c.server_box,
        invite: c.invite,
        found: None,
    }
}
