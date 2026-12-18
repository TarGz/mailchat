// Real IMAP accounts: settings on disk, passwords in the system keychain, sync on a background thread.
use crate::Background;
use chrono::{DateTime, Duration, Local, TimeZone};
use eframe::egui::Theme;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::Sender;

const KEYCHAIN_SERVICE: &str = "mailchat-imap";

#[derive(Clone, Serialize, Deserialize)]
pub struct ImapAccount {
    pub email: String,
    #[serde(default)]
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    /// Outgoing (SMTP) server; empty means the provider's usual one (see smtp_for).
    #[serde(default)]
    pub smtp_host: String,
    #[serde(default)]
    pub smtp_port: u16,
    /// Added under every mail sent from this account, after a "-- " line. Empty: none.
    #[serde(default)]
    pub signature: String,
    /// Which of Lofimail's account colours marks this account's mail; None: by its place.
    #[serde(default)]
    pub color: Option<usize>,
    /// What the signature was made from in Settings → Signatures (its style and fields), so it
    /// opens again as it was. The signature itself is `signature`.
    #[serde(default)]
    pub sig_fields: SigFields,
}

/// A signature made from a style: "simple", "pro", "creator", or "custom" (written by hand).
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct SigFields {
    pub style: String,
    pub name: String,
    pub role: String,
    pub company: String,
    pub website: String,
    pub phone: String,
    pub social: String,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct SyncSettings {
    /// 0 = only when asked.
    pub interval_minutes: u32,
    pub days: u32,
    pub max_messages: u32,
}

impl Default for SyncSettings {
    fn default() -> Self {
        SyncSettings { interval_minutes: 5, days: 30, max_messages: 250 }
    }
}

/// Banners for new mail. Defaults chosen so a fresh install is quiet but not silent:
/// on, Primary only, no sound.
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct NotifySettings {
    pub on: bool,
    pub primary_only: bool,
    pub sound: bool,
}

impl Default for NotifySettings {
    fn default() -> Self {
        NotifySettings { on: true, primary_only: true, sound: false }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    System,
    Light,
    Dark,
}

/// Light, Dark or the system's choice, and the background each one uses.
#[derive(Clone, Copy, Serialize, PartialEq, Debug)]
pub struct Appearance {
    pub mode: Mode,
    pub light: Background,
    pub dark: Background,
}

impl Default for Appearance {
    fn default() -> Self {
        Appearance { mode: Mode::Light, light: Background::LightGray, dark: Background::Graphite }
    }
}

/// Read by hand, and never fails: a value this version doesn't know (written by a newer
/// Lofimail on another Mac) takes its default. An error here would make the whole settings
/// file unreadable, accounts included.
impl<'de> Deserialize<'de> for Appearance {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        fn field<T: serde::de::DeserializeOwned>(v: &serde_json::Value, key: &str) -> Option<T> {
            v.get(key).and_then(|x| serde_json::from_value(x.clone()).ok())
        }
        let v = serde_json::Value::deserialize(d)?;
        let base = Appearance::default();
        Ok(Appearance {
            mode: field(&v, "mode").unwrap_or(base.mode),
            light: field(&v, "light").filter(|b: &Background| !b.dark()).unwrap_or(base.light),
            dark: field(&v, "dark").filter(|b: &Background| b.dark()).unwrap_or(base.dark),
        })
    }
}

impl Appearance {
    /// The background to draw with. A system that doesn't say counts as light.
    pub fn background(&self, system: Option<Theme>) -> Background {
        let dark = match self.mode {
            Mode::System => system == Some(Theme::Dark),
            Mode::Light => false,
            Mode::Dark => true,
        };
        if dark { self.dark } else { self.light }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub accounts: Vec<ImapAccount>,
    #[serde(default)]
    pub sync: SyncSettings,
    #[serde(default)]
    pub notify: NotifySettings,
    /// Senders marked as spam: their new mail goes straight to Spam.
    #[serde(default)]
    pub spam_senders: Vec<String>,
    #[serde(default)]
    pub appearance: Appearance,
    #[serde(default)]
    pub todo: TodoSettings,
    /// The mail row look in light mode.
    #[serde(default)]
    pub rows: RowLook,
    /// The mail row look in dark mode: colours read weaker on a dark background.
    #[serde(default = "RowLook::dark_default")]
    pub rows_dark: RowLook,
    /// The Lofimail account this Mac is signed in to (Settings → Accounts); None: signed out.
    #[serde(default)]
    pub cloud_email: Option<String>,
}

/// How a mail row shows its account and its corners (Settings → Appearance → Mail rows).
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct RowLook {
    /// The account colour's wash at the left edge, in % of the colour.
    pub wash: f32,
    /// How far the wash reaches before it is gone, in points.
    pub wash_len: f32,
    /// The outline at the left edge, in % of the colour.
    pub line: f32,
    /// How far the outline reaches before it is gone, in points.
    pub line_len: f32,
    /// The corner radius of the first and last row; the list card is this + 8.
    pub end_r: f32,
    /// The corner radius between rows.
    pub mid_r: f32,
}

impl Default for RowLook {
    fn default() -> Self {
        RowLook { wash: 1.5, wash_len: 40.0, line: 8.0, line_len: 40.0, end_r: 10.0, mid_r: 3.0 }
    }
}

impl RowLook {
    pub fn dark_default() -> Self {
        RowLook { wash: 0.0, wash_len: 370.0, line: 40.0, line_len: 70.0, end_r: 11.0, mid_r: 1.0 }
    }
}

/// Where "Add to todo" sends a mail.
#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Debug)]
pub enum TodoTarget {
    #[default]
    Reminders,
    OpenTodo,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct TodoSettings {
    #[serde(default)]
    pub target: TodoTarget,
    /// The OpenTodo server, e.g. https://todo.example.com. Its token is in the keychain.
    #[serde(default)]
    pub opentodo_url: String,
}

/// Where settings.json lives: the Lofimail folder in iCloud Drive when iCloud Drive is on
/// (so every Mac signed in to the same iCloud account shares it), otherwise the local
/// settings folder.
pub fn config_path() -> Option<PathBuf> {
    if let Some(home) = dirs::home_dir() {
        let drive = home.join("Library/Mobile Documents/com~apple~CloudDocs");
        // Only use iCloud Drive if it already exists: creating it ourselves would fake it.
        if drive.is_dir() {
            let dir = drive.join("MailChat");
            if std::fs::create_dir_all(&dir).is_ok() {
                return Some(dir.join("settings.json"));
            }
        }
    }
    dirs::config_dir().map(|d| d.join("mailchat").join("settings.json"))
}

/// What reading settings.json gave.
pub enum Loaded {
    Ok(Config),
    /// No file yet (first run on any Mac).
    Missing,
    /// A file exists but can't be read yet: iCloud is still downloading it, or it is half-written.
    Pending(String),
}

pub fn modified() -> Option<std::time::SystemTime> {
    config_path().and_then(|p| std::fs::metadata(p).ok()).and_then(|m| m.modified().ok())
}

pub fn load_config() -> Loaded {
    let Some(p) = config_path() else { return Loaded::Missing };
    match std::fs::read_to_string(&p) {
        Ok(s) => match serde_json::from_str::<Config>(&s) {
            Ok(c) => {
                eprintln!("[mailchat] settings loaded from {} ({} accounts)", p.display(), c.accounts.len());
                Loaded::Ok(c)
            }
            Err(e) => {
                eprintln!("[mailchat] settings at {} not readable yet: {e}", p.display());
                Loaded::Pending(e.to_string())
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // iCloud keeps a not-yet-downloaded file as ".settings.json.icloud"; ask for it.
            let placeholder = p.with_file_name(".settings.json.icloud");
            if placeholder.exists() {
                eprintln!("[mailchat] settings at {} are still in iCloud; asking for a download", p.display());
                let _ = std::process::Command::new("brctl").arg("download").arg(&p).spawn();
                Loaded::Pending("iCloud is downloading the settings".into())
            } else {
                eprintln!("[mailchat] no settings yet at {}", p.display());
                Loaded::Missing
            }
        }
        Err(e) => {
            eprintln!("[mailchat] settings at {} not readable: {e}", p.display());
            Loaded::Pending(e.to_string())
        }
    }
}

/// Write the whole file (last write wins): to a temporary file first, then swapped in, so
/// another Mac never reads half a file.
pub fn save_config(c: &Config) -> Result<(), String> {
    let p = config_path().ok_or("No settings folder on this computer")?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let s = serde_json::to_string_pretty(c).map_err(|e| e.to_string())?;
    let tmp = p.with_file_name("settings.json.tmp");
    std::fs::write(&tmp, s).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
    eprintln!("[mailchat] settings saved to {} ({} accounts)", p.display(), c.accounts.len());
    Ok(())
}

/// Signed in to Lofimail: mailbox passwords come from the Lofimail account and stay in
/// memory; this Mac's keychain is not read or written for them.
static CLOUD_MODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static MEM_PASSWORDS: std::sync::Mutex<Option<std::collections::HashMap<String, String>>> = std::sync::Mutex::new(None);

pub fn set_cloud_mode(on: bool) {
    CLOUD_MODE.store(on, std::sync::atomic::Ordering::SeqCst);
    if !on {
        *MEM_PASSWORDS.lock().unwrap() = None;
    }
}

pub fn cloud_mode() -> bool {
    CLOUD_MODE.load(std::sync::atomic::Ordering::SeqCst)
}

pub fn remember_password(email: &str, password: &str) {
    MEM_PASSWORDS.lock().unwrap().get_or_insert_with(Default::default).insert(email.to_lowercase(), password.to_string());
}

pub fn save_password(email: &str, password: &str) -> Result<(), String> {
    if cloud_mode() {
        remember_password(email, password);
        return Ok(());
    }
    keyring::Entry::new(KEYCHAIN_SERVICE, email)
        .and_then(|e| e.set_password(password))
        .map_err(|e| format!("Couldn't save the password in the keychain: {e}"))
}

/// Why a password couldn't be read: missing on this Mac (enter it again), or another keychain error.
pub enum PwError {
    Missing,
    Other(String),
}

pub fn load_password(email: &str) -> Result<String, PwError> {
    if let Some(pw) = MEM_PASSWORDS.lock().unwrap().as_ref().and_then(|m| m.get(&email.to_lowercase()).cloned()) {
        return Ok(pw);
    }
    if cloud_mode() {
        return Err(PwError::Missing);
    }
    match keyring::Entry::new(KEYCHAIN_SERVICE, email).and_then(|e| e.get_password()) {
        Ok(p) => Ok(p),
        Err(keyring::Error::NoEntry) => Err(PwError::Missing),
        Err(e) => Err(PwError::Other(format!("Keychain error: {e}"))),
    }
}

/// Rewrite a keychain entry so that Lofimail owns it.
///
/// An entry remembers which applications may read it, and that list was fixed when the
/// entry was created — at a time when the app was signed ad-hoc, i.e. under an identity
/// that no longer exists. Every launch then asks for the login password again. The
/// partition-list repair that works for Developer ID apps does nothing here, because a
/// self-signed certificate carries no Team ID.
///
/// Deleting and writing the entry again makes the running app its owner, and the question
/// stops. Done once per Mac, guarded by a marker file, and only after the password has been
/// read successfully: the value is in hand before anything is deleted.
pub fn reclaim_passwords(emails: &[String]) {
    if cloud_mode() {
        return;
    }
    let Some(marker) = dirs::cache_dir().map(|d| d.join("MailChat").join("keychain-reclaimed")) else { return };
    if marker.exists() {
        return;
    }
    for email in emails {
        match load_password(email) {
            Ok(pw) => {
                delete_password(email);
                match save_password(email, &pw) {
                    Ok(()) => eprintln!("[mailchat] keychain entry for {email} rewritten under this app"),
                    Err(e) => eprintln!("[mailchat] could not rewrite the keychain entry for {email}: {e}"),
                }
            }
            Err(_) => eprintln!("[mailchat] no keychain entry to rewrite for {email}"),
        }
    }
    if let Some(d) = marker.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(&marker, "done");
}

pub fn delete_password(email: &str) {
    if let Ok(e) = keyring::Entry::new(KEYCHAIN_SERVICE, email) {
        let _ = e.delete_credential();
    }
}

/// Providers offered as one-click presets in Settings → Accounts → Add mail account:
/// name, IMAP server, port (all IMAP over TLS).
pub const PROVIDERS: [(&str, &str, u16); 6] = [
    ("Gmail", "imap.gmail.com", 993),
    ("Infomaniak", "mail.infomaniak.com", 993),
    ("iCloud", "imap.mail.me.com", 993),
    ("Outlook", "outlook.office365.com", 993),
    ("Yahoo", "imap.mail.yahoo.com", 993),
    ("Fastmail", "imap.fastmail.com", 993),
];

/// Server presets for well-known providers (IMAP over TLS on port 993).
pub fn guess_server(email: &str) -> Option<&'static str> {
    let domain = email.rsplit('@').next()?.to_lowercase();
    Some(match domain.as_str() {
        "gmail.com" | "googlemail.com" => "imap.gmail.com",
        "outlook.com" | "hotmail.com" | "live.com" | "msn.com" => "outlook.office365.com",
        "icloud.com" | "me.com" | "mac.com" => "imap.mail.me.com",
        "yahoo.com" | "yahoo.fr" => "imap.mail.yahoo.com",
        "fastmail.com" | "fastmail.fm" => "imap.fastmail.com",
        // Infomaniak: its own free domains, plus the domains known to be hosted there.
        "ik.me" | "etik.com" | "ikmail.com" | "targz.fr" => "mail.infomaniak.com",
        _ => return None,
    })
}

pub struct Fetched {
    pub uid: u32,
    pub from_name: String,
    pub from_addr: String,
    pub to: String,
    pub subject: String,
    pub body: String,
    pub received: DateTime<Local>,
    pub seen: bool,
    pub flagged: bool,
    pub bulk: bool,
    pub raw: std::sync::Arc<Vec<u8>>,
    /// Read here and nowhere else: the raw source is gone once the message comes back
    /// from the local cache, so the invitation has to be extracted while we hold it.
    pub invite: Option<crate::invite::Invite>,
}

/// What one sync brought back for an account.
pub struct SyncResult {
    /// Inbox messages this Mac didn't have yet.
    pub inbox_new: Vec<Fetched>,
    /// Read / starred state of the Inbox messages this Mac already has (uid, seen, flagged).
    pub inbox_flags: Vec<(u32, bool, bool)>,
    /// Every Inbox message the server has, whatever its age: anything this Mac shows in its
    /// Inbox that isn't here was archived, moved or deleted elsewhere.
    pub inbox_uids: std::collections::HashSet<u32>,
    /// Start of the download window.
    pub since: DateTime<Local>,
    /// Sent messages this Mac didn't have yet, and the Sent folder's name on the server.
    pub sent_new: Vec<Fetched>,
    pub sent_box: Option<String>,
    /// The server's archive folder (Gmail: All Mail, minus what is in the Inbox or Sent): its
    /// name, the messages this Mac didn't have yet, the read / starred state of the others, and
    /// every id it has in the download window.
    pub archive_box: Option<String>,
    pub archive_new: Vec<Fetched>,
    pub archive_flags: Vec<(u32, bool, bool)>,
    pub archive_uids: std::collections::HashSet<u32>,
    /// The Drafts folder: its name, the drafts this Mac didn't have yet, and every id it holds.
    pub drafts_box: Option<String>,
    pub drafts_new: Vec<Fetched>,
    pub drafts_uids: std::collections::HashSet<u32>,
}

/// What a message must look like on the server before it is changed. For mail a search found:
/// its id is the only thing held on to, and a server may give an id to another message.
#[derive(Clone)]
pub struct Expect {
    pub uid: u32,
    pub from_addr: String,
    pub subject: String,
    pub received: DateTime<Local>,
}

impl Expect {
    fn is(&self, uid: u32, from_addr: &str, subject: &str, received: DateTime<Local>) -> bool {
        self.uid == uid && self.from_addr == from_addr && self.subject == subject && self.received == received
    }
}

/// A change made in Lofimail that goes back to the server.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Change {
    Seen(bool),
    Flagged(bool),
    Move(Dest),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dest {
    Archive,
    Trash,
    Spam,
}

impl Dest {
    pub fn name(self) -> &'static str {
        match self {
            Dest::Archive => "Archive",
            Dest::Trash => "Trash",
            Dest::Spam => "Spam",
        }
    }
}

pub enum SyncEvent {
    Done { email: String, result: SyncResult, connect_only: bool },
    Failed { email: String, error: String, connect_only: bool },
    /// A change sent to the server finished (error is None) or failed.
    Changed { email: String, mailbox: String, uids: Vec<u32>, change: Change, error: Option<String> },
    /// A message from the outbox was sent (its raw text) or refused.
    Sent { email: String, out_id: usize, result: Result<Vec<u8>, String> },
    /// An invitation answer went out (or did not). No outbox entry stands behind it.
    Replied { email: String, result: Result<(), String> },
    /// A draft went to the server's Drafts folder: (folder, its id there when found), or the error.
    DraftSaved { id: usize, result: Result<(String, Option<u32>), String> },
    /// One message downloaded again in full, for the message with this id here.
    Source { id: usize, result: Result<Fetched, String> },
    /// The Lofimail account: signed in, or mailboxes given to the server.
    Cloud(crate::cloud::CloudEvent),
}

fn connect(a: &ImapAccount, password: &str) -> Result<imap::Session<native_tls::TlsStream<std::net::TcpStream>>, String> {
    let tls = native_tls::TlsConnector::builder().build().map_err(|e| e.to_string())?;
    let client = imap::connect((a.host.as_str(), a.port), a.host.as_str(), &tls).map_err(|e| format!("Couldn't reach {}:{} — {e}", a.host, a.port))?;
    client.login(&a.username, password).map_err(|e| format!("Sign-in refused: {}", e.0))
}

/// Start a sync (or, with connect_only, just a sign-in test) on its own thread.
/// known_inbox / known_sent are the server ids this Mac already has, so only new mail is downloaded.
pub fn start(
    account: ImapAccount,
    password: String,
    settings: SyncSettings,
    connect_only: bool,
    known_inbox: std::collections::HashSet<u32>,
    known_sent: std::collections::HashSet<u32>,
    known_archive: std::collections::HashSet<u32>,
    known_drafts: std::collections::HashSet<u32>,
    tx: Sender<SyncEvent>,
    ctx: eframe::egui::Context,
) {
    std::thread::spawn(move || {
        let email = account.email.clone();
        let ev = match fetch(&account, &password, settings, connect_only, &known_inbox, &known_sent, &known_archive, &known_drafts) {
            Ok(result) => {
                if !connect_only {
                    eprintln!(
                        "[mailchat] {email}: synced · {} new in Inbox · {} read/star states · {} in server Inbox window · {} new in Sent ({}) · {} new, {} in window in Archive ({})",
                        result.inbox_new.len(),
                        result.inbox_flags.len(),
                        result.inbox_uids.len(),
                        result.sent_new.len(),
                        result.sent_box.as_deref().unwrap_or("no Sent folder found"),
                        result.archive_new.len(),
                        result.archive_uids.len(),
                        result.archive_box.as_deref().unwrap_or("no Archive folder found")
                    );
                }
                SyncEvent::Done { email, result, connect_only }
            }
            Err(error) => {
                eprintln!("[mailchat] {email}: sync failed: {error}");
                SyncEvent::Failed { email, error, connect_only }
            }
        };
        let _ = tx.send(ev);
        ctx.request_repaint();
    });
}

/// Send one change for some messages of one folder to the server, on its own thread. Nothing is
/// changed unless every message in `expect` is still the one described.
pub fn send_change(account: ImapAccount, password: String, mailbox: String, uids: Vec<u32>, expect: Vec<Expect>, change: Change, tx: Sender<SyncEvent>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let error = apply_change(&account, &password, &mailbox, &uids, &expect, change).err();
        match &error {
            None => eprintln!("[mailchat] {}: server updated · {change:?} · {} message(s) in {mailbox}", account.email, uids.len()),
            Some(e) => eprintln!("[mailchat] {}: server update failed · {change:?} · {e}", account.email),
        }
        let _ = tx.send(SyncEvent::Changed { email: account.email.clone(), mailbox, uids, change, error });
        ctx.request_repaint();
    });
}

/// Download one message again: the local cache keeps its text, not its source.
pub fn fetch_source(account: ImapAccount, password: String, mailbox: String, uid: u32, id: usize, tx: Sender<SyncEvent>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let result = connect(&account, &password).and_then(|mut s| {
            s.examine(&mailbox).map_err(|e| format!("{mailbox}: {e}"))?;
            let got = s.uid_fetch(uid.to_string(), "(UID FLAGS INTERNALDATE BODY.PEEK[])").map_err(|e| e.to_string())?;
            let f = got.iter().find_map(|f| parse_fetch(f, &account.email)).ok_or("it is no longer in that folder on the server".to_string());
            let _ = s.logout();
            f
        });
        if let Err(e) = &result {
            eprintln!("[mailchat] {}: message {uid} couldn't be downloaded again: {e}", account.email);
        }
        let _ = tx.send(SyncEvent::Source { id, result });
        ctx.request_repaint();
    });
}

/// Are these still the messages we mean? Read in the folder that is open, just before a change.
fn check_expected(session: &mut Session, expect: &[Expect]) -> Result<(), String> {
    for e in expect {
        let got = session
            .uid_fetch(e.uid.to_string(), "(UID INTERNALDATE BODY.PEEK[HEADER.FIELDS (FROM SUBJECT)])")
            .map_err(|e| e.to_string())?;
        let same = got.iter().any(|f| {
            let (Some(uid), Some(date), Some(header)) = (f.uid, f.internal_date(), f.header()) else { return false };
            let msg = mail_parser::MessageParser::default().parse(header);
            let from = msg.as_ref().and_then(|m| m.from()).and_then(|a| a.first()).and_then(|x| x.address()).unwrap_or("").to_lowercase();
            let subject = msg.as_ref().and_then(|m| m.subject()).unwrap_or("(no subject)");
            e.is(uid, &from, subject, date.with_timezone(&Local))
        });
        if !same {
            return Err("this message is no longer where the search found it".into());
        }
    }
    Ok(())
}

/// Move exactly these messages, or nothing. Without MOVE, the usual way ends with an EXPUNGE
/// that also erases whatever else was marked deleted in the folder: not for a folder the
/// person may be using in another app.
fn move_only(session: &mut Session, set: &str, target: &str) -> Result<(), String> {
    let (has_move, has_uidplus) = session.capabilities().map(|c| (c.has_str("MOVE"), c.has_str("UIDPLUS"))).map_err(|e| e.to_string())?;
    if has_move {
        return session.uid_mv(set, target).map_err(|e| e.to_string());
    }
    if !has_uidplus {
        return Err("this server can't move a single message safely".into());
    }
    let quoted = format!("\"{}\"", target.replace('\\', "\\\\").replace('"', "\\\""));
    session.uid_copy(set, quoted).map_err(|e| e.to_string())?;
    session.uid_store(set, "+FLAGS.SILENT (\\Deleted)").map_err(|e| e.to_string())?;
    session.uid_expunge(set).map(|_| ()).map_err(|e| e.to_string())
}

fn apply_change(a: &ImapAccount, password: &str, mailbox: &str, uids: &[u32], expect: &[Expect], change: Change) -> Result<(), String> {
    let mut session = connect(a, password)?;
    let set = uids.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(",");
    let result = (|| -> Result<(), String> {
        match change {
            Change::Seen(_) | Change::Flagged(_) => {
                session.select(mailbox).map_err(|e| format!("{mailbox}: {e}"))?;
                check_expected(&mut session, expect)?;
                let q = match change {
                    Change::Seen(true) => "+FLAGS.SILENT (\\Seen)",
                    Change::Seen(false) => "-FLAGS.SILENT (\\Seen)",
                    Change::Flagged(true) => "+FLAGS.SILENT (\\Flagged)",
                    _ => "-FLAGS.SILENT (\\Flagged)",
                };
                session.uid_store(&set, q).map_err(|e| e.to_string())?;
            }
            Change::Move(dest) => {
                let target = find_box(&mut session, dest_kind(dest)).ok_or(format!("No {} folder on the server", dest.name()))?;
                session.select(mailbox).map_err(|e| format!("{mailbox}: {e}"))?;
                check_expected(&mut session, expect)?;
                if !expect.is_empty() {
                    // Already there (archiving what is in the archive): nothing to do.
                    if target != mailbox {
                        move_only(&mut session, &set, &target)?;
                    }
                } else if session.uid_mv(&set, &target).is_err() {
                    // Servers without MOVE: copy, mark deleted, expunge.
                    session.uid_copy(&set, &target).map_err(|e| e.to_string())?;
                    session.uid_store(&set, "+FLAGS.SILENT (\\Deleted)").map_err(|e| e.to_string())?;
                    session.expunge().map_err(|e| e.to_string())?;
                }
            }
        }
        Ok(())
    })();
    let _ = session.logout();
    result
}

#[derive(Clone, Copy)]
enum BoxKind {
    Sent,
    Drafts,
    Archive,
    Trash,
    Junk,
}

fn dest_kind(d: Dest) -> BoxKind {
    match d {
        Dest::Archive => BoxKind::Archive,
        Dest::Trash => BoxKind::Trash,
        Dest::Spam => BoxKind::Junk,
    }
}

/// The archive folder, and whether it is Gmail's All Mail (which also holds the Inbox and Sent).
/// The same folder archiving moves mail to.
fn find_archive(session: &mut Session) -> Option<(String, bool)> {
    let name = find_box(session, BoxKind::Archive)?;
    let names = session.list(Some(""), Some("*")).ok()?;
    let all = names.iter().filter(|n| n.name() == name).any(|n| {
        n.attributes().iter().any(|a| matches!(a, imap::types::NameAttribute::Custom(c) if c.to_lowercase() == "\\all"))
    }) || name.to_lowercase().ends_with("all mail");
    Some((name, all))
}

/// Find a special folder: by the flag the server gives it (\Sent, \Archive, \Trash, \Junk, or
/// Gmail's \All for archiving), else by the usual names.
fn find_box(session: &mut imap::Session<native_tls::TlsStream<std::net::TcpStream>>, kind: BoxKind) -> Option<String> {
    let names = session.list(Some(""), Some("*")).ok()?;
    let (flags, words): (&[&str], &[&str]) = match kind {
        BoxKind::Sent => (&["\\sent"], &["sent", "sent items", "sent messages", "sent mail", "envoyés", "messages envoyés"]),
        BoxKind::Drafts => (&["\\drafts"], &["drafts", "draft", "brouillons"]),
        BoxKind::Archive => (&["\\archive", "\\all"], &["archive", "archives", "all mail"]),
        BoxKind::Trash => (&["\\trash"], &["trash", "deleted items", "deleted messages", "bin", "corbeille"]),
        BoxKind::Junk => (&["\\junk"], &["junk", "spam", "junk e-mail", "junk email", "pourriel"]),
    };
    for flag in flags {
        for n in names.iter() {
            let has = n.attributes().iter().any(|a| match a {
                imap::types::NameAttribute::Custom(c) => c.to_lowercase() == *flag,
                _ => false,
            });
            if has {
                return Some(n.name().to_string());
            }
        }
    }
    for n in names.iter() {
        let full = n.name().to_lowercase();
        let leaf = full.rsplit(|c| c == '/' || c == '.').next().unwrap_or(&full).to_string();
        if words.contains(&leaf.as_str()) {
            return Some(n.name().to_string());
        }
    }
    None
}

pub(crate) fn parse_fetch(f: &imap::types::Fetch, own: &str) -> Option<Fetched> {
    let uid = f.uid?;
    let raw = f.body().unwrap_or_default();
    let msg = mail_parser::MessageParser::default().parse(raw)?;
    let (from_name, from_addr) = msg
        .from()
        .and_then(|a| a.first())
        .map(|x| {
            let addr = x.address().unwrap_or("").to_string();
            let name = x.name().map(|n| n.to_string()).unwrap_or_else(|| addr.split('@').next().unwrap_or("").to_string());
            (name, addr)
        })
        .unwrap_or_else(|| ("(unknown sender)".into(), String::new()));
    let to = msg.to().and_then(|a| a.first()).and_then(|x| x.address()).unwrap_or(own).to_string();
    let received = f
        .internal_date()
        .map(|d| d.with_timezone(&Local))
        .or_else(|| msg.date().and_then(|d| Local.timestamp_opt(d.to_timestamp(), 0).single()))
        .unwrap_or_else(Local::now);
    let flags = f.flags();
    Some(Fetched {
        uid,
        from_name,
        from_addr: from_addr.to_lowercase(),
        to,
        subject: msg.subject().unwrap_or("(no subject)").to_string(),
        body: crate::mail::body_of(&msg),
        received,
        seen: flags.iter().any(|f| matches!(f, imap::types::Flag::Seen)),
        flagged: flags.iter().any(|f| matches!(f, imap::types::Flag::Flagged)),
        bulk: msg.header("List-Unsubscribe").is_some() || msg.header("Precedence").is_some(),
        raw: std::sync::Arc::new(raw.to_vec()),
        invite: calendar_part(&msg).and_then(|t| crate::invite::parse(&t, own)),
    })
}

/// The text/calendar part of a message, wherever it sits: an alternative next to the text,
/// or an attachment named invite.ics. Senders do both.
fn calendar_part(msg: &mail_parser::Message) -> Option<String> {
    use mail_parser::MimeHeaders;
    msg.parts.iter().find_map(|p| {
        let ct = p.content_type()?;
        let is_cal = ct.ctype().eq_ignore_ascii_case("text")
            && ct.subtype().map_or(false, |s| s.eq_ignore_ascii_case("calendar"));
        if !is_cal {
            return None;
        }
        match &p.body {
            mail_parser::PartType::Text(t) => Some(t.to_string()),
            mail_parser::PartType::Binary(b) | mail_parser::PartType::InlineBinary(b) => {
                Some(String::from_utf8_lossy(b).to_string())
            }
            _ => None,
        }
    })
}

type Session = imap::Session<native_tls::TlsStream<std::net::TcpStream>>;

/// The newest `keep` messages of the selected folder matching `criteria` (an IMAP search, the
/// download window at least): download the ones not in `known`, and read the flags of the others.
fn fetch_folder(session: &mut Session, criteria: &str, keep: usize, known: &std::collections::HashSet<u32>, own: &str) -> Result<(Vec<Fetched>, Vec<(u32, bool, bool)>, std::collections::HashSet<u32>), String> {
    let mut uids: Vec<u32> = session.uid_search(criteria).map_err(|e| format!("Search failed: {e}"))?.into_iter().collect();
    uids.sort_unstable();
    let all: std::collections::HashSet<u32> = uids.iter().copied().collect();
    if uids.len() > keep {
        uids = uids[uids.len() - keep..].to_vec();
    }
    let (have, missing): (Vec<u32>, Vec<u32>) = uids.into_iter().partition(|u| known.contains(u));
    let mut new = Vec::new();
    for chunk in missing.chunks(50) {
        let set = chunk.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(",");
        let fetches = session.uid_fetch(set, "(UID FLAGS INTERNALDATE BODY.PEEK[])").map_err(|e| format!("Download failed: {e}"))?;
        new.extend(fetches.iter().filter_map(|f| parse_fetch(f, own)));
    }
    let mut flags = Vec::new();
    for chunk in have.chunks(200) {
        let set = chunk.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(",");
        let fetches = session.uid_fetch(set, "(UID FLAGS)").map_err(|e| format!("Reading flags failed: {e}"))?;
        for f in fetches.iter() {
            if let Some(uid) = f.uid {
                let fl = f.flags();
                flags.push((uid, fl.iter().any(|x| matches!(x, imap::types::Flag::Seen)), fl.iter().any(|x| matches!(x, imap::types::Flag::Flagged))));
            }
        }
    }
    Ok((new, flags, all))
}

fn fetch(
    a: &ImapAccount,
    password: &str,
    s: SyncSettings,
    connect_only: bool,
    known_inbox: &std::collections::HashSet<u32>,
    known_sent: &std::collections::HashSet<u32>,
    known_archive: &std::collections::HashSet<u32>,
    known_drafts: &std::collections::HashSet<u32>,
) -> Result<SyncResult, String> {
    let mut session = connect(a, password)?;
    session.select("INBOX").map_err(|e| format!("Inbox folder not found: {e}"))?;
    let since_dt = Local::now() - Duration::days(s.days as i64);
    let mut result = SyncResult {
        inbox_new: vec![],
        inbox_flags: vec![],
        inbox_uids: Default::default(),
        since: since_dt,
        sent_new: vec![],
        sent_box: None,
        archive_box: None,
        archive_new: vec![],
        archive_flags: vec![],
        archive_uids: Default::default(),
        drafts_box: None,
        drafts_new: vec![],
        drafts_uids: Default::default(),
    };
    if connect_only {
        let _ = session.logout();
        return Ok(result);
    }
    let since = since_dt.format("%d-%b-%Y").to_string();
    let window = format!("SINCE {since}");
    let (new, mut flags, _) = fetch_folder(&mut session, &window, s.max_messages as usize, known_inbox, &a.email)?;
    // Mail kept here from before the window: still in the Inbox on the server, and read or
    // starred there since? Without this, a mail older than the window stays unread here for
    // good once it is read on the iPhone, and stays here once it is archived elsewhere.
    let exists: std::collections::HashSet<u32> = session.uid_search("ALL").map_err(|e| format!("Search failed: {e}"))?.into_iter().collect();
    let seen: std::collections::HashSet<u32> = flags.iter().map(|f| f.0).collect();
    let older: Vec<u32> = known_inbox.iter().copied().filter(|u| exists.contains(u) && !seen.contains(u)).collect();
    for chunk in older.chunks(200) {
        let set = chunk.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(",");
        let fetches = session.uid_fetch(set, "(UID FLAGS)").map_err(|e| format!("Reading flags failed: {e}"))?;
        for f in fetches.iter() {
            if let Some(uid) = f.uid {
                let fl = f.flags();
                flags.push((uid, fl.iter().any(|x| matches!(x, imap::types::Flag::Seen)), fl.iter().any(|x| matches!(x, imap::types::Flag::Flagged))));
            }
        }
    }
    result.inbox_new = new;
    result.inbox_flags = flags;
    // Every UID in the server's Inbox, whatever its age: what is not there has left it.
    result.inbox_uids = exists;
    // Sent: the same window, half as many messages.
    if let Some(sent) = find_box(&mut session, BoxKind::Sent) {
        if session.select(&sent).is_ok() {
            if let Ok((new, _, _)) = fetch_folder(&mut session, &window, (s.max_messages as usize / 2).max(50), known_sent, &a.email) {
                result.sent_new = new;
            }
        }
        result.sent_box = Some(sent);
    }
    // Drafts: all of them, whatever their age; there are few.
    if let Some(drafts) = find_box(&mut session, BoxKind::Drafts) {
        if session.select(&drafts).is_ok() {
            match fetch_folder(&mut session, "ALL", 200, known_drafts, &a.email) {
                Ok((new, _, all)) => {
                    result.drafts_new = new;
                    result.drafts_uids = all;
                    result.drafts_box = Some(drafts);
                }
                Err(e) => eprintln!("[mailchat] {}: drafts folder not read: {e}", a.email),
            }
        }
    }
    // Archive: the server's archive folder, the same window, half as many messages. Gmail has
    // none: archived mail is what All Mail holds outside the Inbox and Sent.
    if let Some((archive, gmail)) = find_archive(&mut session) {
        if session.select(&archive).is_ok() {
            let criteria = if gmail { format!("{window} X-GM-RAW \"-in:inbox -in:sent -in:drafts\"") } else { window.clone() };
            match fetch_folder(&mut session, &criteria, (s.max_messages as usize / 2).max(50), known_archive, &a.email) {
                Ok((new, flags, all)) => {
                    result.archive_new = new;
                    result.archive_flags = flags;
                    result.archive_uids = all;
                    result.archive_box = Some(archive);
                }
                Err(e) => eprintln!("[mailchat] {}: archive folder not read: {e}", a.email),
            }
        }
    }
    let _ = session.logout();
    Ok(result)
}

/// `Lofimail --check-sync`: for each account, the mail server's unread Inbox mail of the download
/// window against what
/// this Mac's cache shows as unread in its Inbox. Read-only (EXAMINE); prints counts and UIDs,
/// never a subject or a password. Exit code 1 when they differ.
pub fn check_sync() -> i32 {
    let Loaded::Ok(cfg) = load_config() else {
        eprintln!("no settings");
        return 2;
    };
    let cache = crate::cache::load();
    let mut differ = false;
    for a in &cfg.accounts {
        let pw = match load_password(&a.email) {
            Ok(p) => p,
            Err(_) => {
                println!("{}: no password on this Mac", a.email);
                continue;
            }
        };
        let r = (|| -> Result<(std::collections::HashSet<u32>, std::collections::HashSet<u32>), String> {
            let mut s = connect(a, &pw)?;
            s.examine("INBOX").map_err(|e| e.to_string())?;
            // The download window, as the Mac and the Lofimail server use it.
            let since = (Local::now() - chrono::Duration::days(cfg.sync.days as i64)).format("%d-%b-%Y").to_string();
            let unseen = s.uid_search(&format!("UNSEEN SINCE {since}")).map_err(|e| e.to_string())?.into_iter().collect();
            let all = s.uid_search("ALL").map_err(|e| e.to_string())?.into_iter().collect();
            let _ = s.logout();
            Ok((unseen, all))
        })();
        let (unseen, all) = match r {
            Ok(x) => x,
            Err(e) => {
                println!("{}: {e}", a.email);
                differ = true;
                continue;
            }
        };
        let mine: Vec<&crate::cache::Cached> = cache.get(&a.email).map(|v| v.iter().filter(|m| m.folder == crate::mail::Folder::Inbox && m.server_box.is_none()).collect()).unwrap_or_default();
        let mac_unread: std::collections::HashSet<u32> = mine.iter().filter(|m| m.unread && m.snoozed_until.is_none()).filter_map(|m| m.uid).collect();
        let mac_all: std::collections::HashSet<u32> = mine.iter().filter_map(|m| m.uid).collect();
        let read_here: Vec<u32> = unseen.iter().copied().filter(|u| mac_all.contains(u) && !mac_unread.contains(u)).collect();
        let missing: Vec<u32> = unseen.iter().copied().filter(|u| !mac_all.contains(u)).collect();
        let unread_here: Vec<u32> = mac_unread.iter().copied().filter(|u| !unseen.contains(u) && all.contains(u)).collect();
        let gone: Vec<u32> = mac_all.iter().copied().filter(|u| !all.contains(u)).collect();
        println!(
            "{}: server unread {} · Mac unread {} · unread on server but read here {:?} · unread on server, missing here {:?} · read on server but unread here {:?} · gone from server Inbox, still here {}",
            a.email,
            unseen.len(),
            mac_unread.len(),
            read_here,
            missing,
            unread_here,
            gone.len()
        );
        differ |= !read_here.is_empty() || !missing.is_empty() || !unread_here.is_empty() || !gone.is_empty();
    }
    if differ { 1 } else { 0 }
}

// ---------------- sending (SMTP) ----------------

/// The outgoing server for a known incoming one: (host, port). 465 = SSL/TLS, 587 = STARTTLS.
pub fn smtp_preset(imap_host: &str) -> Option<(&'static str, u16)> {
    Some(match imap_host {
        "imap.gmail.com" => ("smtp.gmail.com", 465),
        "mail.infomaniak.com" => ("mail.infomaniak.com", 465),
        "imap.mail.me.com" => ("smtp.mail.me.com", 587),
        "outlook.office365.com" => ("smtp.office365.com", 587),
        "imap.mail.yahoo.com" => ("smtp.mail.yahoo.com", 465),
        "imap.fastmail.com" => ("smtp.fastmail.com", 465),
        _ => return None,
    })
}

/// The account's outgoing server: what was saved, else the provider's, else imap.→smtp. on 465.
pub fn smtp_for(a: &ImapAccount) -> (String, u16) {
    if !a.smtp_host.trim().is_empty() {
        return (a.smtp_host.trim().to_string(), if a.smtp_port == 0 { 465 } else { a.smtp_port });
    }
    match smtp_preset(&a.host) {
        Some((h, p)) => (h.to_string(), p),
        None => (a.host.replacen("imap.", "smtp.", 1), 465),
    }
}

/// One message to send.
pub struct OutMail {
    pub from_name: String,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub body: String,
    pub attachments: Vec<std::path::PathBuf>,
    /// Message-ID of the mail being answered, without the angle brackets.
    pub in_reply_to: Option<String>,
    /// An iMIP payload: (METHOD, the iCalendar document). Sent as a text/calendar part
    /// alongside the text, which is what a calendar server reads to record your answer.
    pub calendar: Option<(String, String)>,
    /// The same mail as HTML, sent beside the text when the signature has HTML (links).
    pub html: Option<String>,
}

/// A signature with HTML in it (a link, bold…), as opposed to plain text.
pub fn sig_is_html(sig: &str) -> bool {
    let l = sig.to_ascii_lowercase();
    ["<a ", "<b>", "<i>", "<br", "<strong", "<em", "<span", "<div", "<p>", "<img", "<font"].iter().any(|t| l.contains(t))
}

/// The text version of an HTML signature: a link reads "text (address)", tags go.
pub fn sig_plain(sig: &str) -> String {
    let mut out = String::new();
    let mut rest = sig;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let Some(len) = rest[start..].find('>') else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let tag = &rest[start + 1..start + len];
        let low = tag.to_ascii_lowercase();
        rest = &rest[start + len + 1..];
        if low.starts_with("br") || low.starts_with("/p") || low.starts_with("/div") {
            out.push('\n');
        } else if low.starts_with("a ") {
            let href = tag.split(|c| c == '"' || c == '\'').nth(1).unwrap_or("").to_string();
            let close = rest.to_ascii_lowercase().find("</a>").unwrap_or(rest.len());
            let text = sig_plain(&rest[..close]);
            let bare = href.trim_start_matches("mailto:");
            if href.is_empty() || text.trim() == bare || text.trim() == href {
                out.push_str(&text);
            } else {
                out.push_str(&format!("{} ({bare})", text.trim()));
            }
            rest = rest.get(close + 4..).unwrap_or("");
        }
    }
    out.push_str(rest);
    out.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ").replace("&quot;", "\"")
}

/// The mail's text as HTML, with the signature block (its text version, as in the body)
/// replaced by the signature's own HTML.
pub fn body_html(body: &str, plain_block: &str, sig_html: &str) -> String {
    let esc = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\n', "<br>\n");
    let inner = match body.find(plain_block) {
        Some(p) => format!("{}<br>\n<br>\n-- <br>\n{}{}", esc(&body[..p]), sig_html.replace('\n', "<br>\n"), esc(&body[p + plain_block.len()..])),
        None => esc(body),
    };
    format!("<!DOCTYPE html><html><body><div style=\"font-family:-apple-system,Helvetica,Arial,sans-serif;font-size:14px\">{inner}</div></body></html>")
}

fn mailboxes(list: &str) -> Result<Vec<lettre::message::Mailbox>, String> {
    list.split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<lettre::message::Mailbox>().map_err(|e| format!("“{s}” isn't a valid address ({e})")))
        .collect()
}

fn build_mail(a: &ImapAccount, m: &OutMail) -> Result<lettre::Message, String> {
    use lettre::message::{header::ContentType, Attachment, MultiPart, SinglePart};
    let from_addr: lettre::Address = a.email.parse().map_err(|e| format!("Your address “{}” isn't valid ({e})", a.email))?;
    let name = if m.from_name.trim().is_empty() { None } else { Some(m.from_name.trim().to_string()) };
    let mut b = lettre::Message::builder().from(lettre::message::Mailbox::new(name, from_addr.clone())).subject(m.subject.clone());
    // A draft may have nobody to send to yet: it is only stored, never sent like this, so the
    // envelope (which needs a recipient) points back at the sender. No header is written for it.
    if [&m.to, &m.cc, &m.bcc].iter().all(|l| l.trim().is_empty()) {
        let env = lettre::address::Envelope::new(Some(from_addr.clone()), vec![from_addr]).map_err(|e| e.to_string())?;
        b = b.envelope(env);
    }
    for mb in mailboxes(&m.to)? {
        b = b.to(mb);
    }
    for mb in mailboxes(&m.cc)? {
        b = b.cc(mb);
    }
    for mb in mailboxes(&m.bcc)? {
        b = b.bcc(mb);
    }
    if let Some(id) = &m.in_reply_to {
        b = b.in_reply_to(format!("<{id}>")).references(format!("<{id}>"));
    }
    // An iMIP reply. The calendar part must be an *alternative* to the text, not an
    // attachment: servers read the part, humans read the text, and both are the same answer.
    if let Some((method, ics)) = &m.calendar {
        let ct = ContentType::parse(&format!("text/calendar; charset=utf-8; method={method}"))
            .map_err(|e| e.to_string())?;
        let parts = MultiPart::alternative()
            .singlepart(SinglePart::plain(m.body.clone()))
            .singlepart(SinglePart::builder().header(ct).body(ics.clone()));
        return b.multipart(parts).map_err(|e| e.to_string());
    }
    if let Some(html) = &m.html {
        let alt = MultiPart::alternative().singlepart(SinglePart::plain(m.body.clone())).singlepart(SinglePart::html(html.clone()));
        if m.attachments.is_empty() {
            return b.multipart(alt).map_err(|e| e.to_string());
        }
        let mut parts = MultiPart::mixed().multipart(alt);
        for p in &m.attachments {
            let data = std::fs::read(p).map_err(|e| format!("Couldn't read the attachment {}: {e}", p.display()))?;
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "attachment".into());
            let ct = ContentType::parse("application/octet-stream").map_err(|e| e.to_string())?;
            parts = parts.singlepart(Attachment::new(name).body(data, ct));
        }
        return b.multipart(parts).map_err(|e| e.to_string());
    }
    if m.attachments.is_empty() {
        return b.header(ContentType::TEXT_PLAIN).body(m.body.clone()).map_err(|e| e.to_string());
    }
    let mut parts = MultiPart::mixed().singlepart(SinglePart::plain(m.body.clone()));
    for p in &m.attachments {
        let data = std::fs::read(p).map_err(|e| format!("Couldn't read the attachment {}: {e}", p.display()))?;
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "attachment".into());
        let ct = ContentType::parse("application/octet-stream").map_err(|e| e.to_string())?;
        parts = parts.singlepart(Attachment::new(name).body(data, ct));
    }
    b.multipart(parts).map_err(|e| e.to_string())
}

/// Send one message on its own thread, then keep a copy in the server's Sent folder (Gmail
/// keeps one by itself).
/// Send an invitation answer. Same delivery path as a normal mail, but nothing is filed
/// in Sent and no outbox entry is involved.
pub fn send_reply(account: ImapAccount, password: String, mail: OutMail, tx: Sender<SyncEvent>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let result = deliver(&account, &password, &mail).map(|_| ());
        match &result {
            Ok(()) => eprintln!("[mailchat] {}: invitation answer sent to {}", account.email, mail.to),
            Err(e) => eprintln!("[mailchat] {}: invitation answer failed: {e}", account.email),
        }
        let _ = tx.send(SyncEvent::Replied { email: account.email.clone(), result });
        ctx.request_repaint();
    });
}

pub fn send_mail(account: ImapAccount, password: String, mail: OutMail, out_id: usize, tx: Sender<SyncEvent>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let result = deliver(&account, &password, &mail);
        match &result {
            Ok(_) => eprintln!("[mailchat] {}: sent “{}” via {}:{}", account.email, mail.subject, smtp_for(&account).0, smtp_for(&account).1),
            Err(e) => eprintln!("[mailchat] {}: sending failed: {e}", account.email),
        }
        if let Ok(raw) = &result {
            if account.host != "imap.gmail.com" {
                let saved = connect(&account, &password).and_then(|mut s| {
                    let sent = find_box(&mut s, BoxKind::Sent).ok_or("no Sent folder")?;
                    s.append_with_flags(&sent, raw, &[imap::types::Flag::Seen]).map_err(|e| e.to_string())?;
                    let _ = s.logout();
                    Ok(sent)
                });
                match saved {
                    Ok(b) => eprintln!("[mailchat] {}: copy saved in {b}", account.email),
                    Err(e) => eprintln!("[mailchat] {}: couldn't save a copy in Sent: {e}", account.email),
                }
            }
        }
        let _ = tx.send(SyncEvent::Sent { email: account.email.clone(), out_id, result });
        ctx.request_repaint();
    });
}

/// Remove one draft from the server for good: flagged deleted, then expunged.
fn drop_draft(session: &mut Session, mailbox: &str, uid: u32) -> Result<(), String> {
    session.select(mailbox).map_err(|e| e.to_string())?;
    session.uid_store(uid.to_string(), "+FLAGS (\\Deleted)").map_err(|e| e.to_string())?;
    if session.uid_expunge(uid.to_string()).is_err() {
        session.expunge().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Put a draft in the server's Drafts folder, and take out the copy it replaces.
pub fn save_draft(account: ImapAccount, password: String, mail: OutMail, replaces: Option<(String, u32)>, id: usize, tx: Sender<SyncEvent>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let result = (|| {
            let msg = build_mail(&account, &mail)?;
            let raw = msg.formatted();
            let mut s = connect(&account, &password)?;
            let drafts = find_box(&mut s, BoxKind::Drafts).ok_or("no Drafts folder on the server")?;
            s.append_with_flags(&drafts, &raw, &[imap::types::Flag::Seen, imap::types::Flag::Draft]).map_err(|e| e.to_string())?;
            // Its id there, found by its Message-ID, so it can be replaced or removed later.
            let mid = mail_parser::MessageParser::default().parse(&raw).and_then(|m| m.message_id().map(|x| x.to_string()));
            let uid = mid.and_then(|mid| {
                s.select(&drafts).ok()?;
                s.uid_search(format!("HEADER Message-ID \"{mid}\"")).ok()?.into_iter().max()
            });
            if let Some((b, u)) = &replaces {
                if let Err(e) = drop_draft(&mut s, b, *u) {
                    eprintln!("[mailchat] {}: the older copy of the draft stays: {e}", account.email);
                }
            }
            let _ = s.logout();
            Ok((drafts, uid))
        })();
        match &result {
            Ok((b, _)) => eprintln!("[mailchat] {}: draft “{}” saved in {b}", account.email, mail.subject),
            Err(e) => eprintln!("[mailchat] {}: draft not saved: {e}", account.email),
        }
        let _ = tx.send(SyncEvent::DraftSaved { id, result });
        ctx.request_repaint();
    });
}

/// A draft was sent or thrown away: remove it from the server's Drafts folder.
pub fn delete_draft(account: ImapAccount, password: String, mailbox: String, uid: u32) {
    std::thread::spawn(move || {
        let r = connect(&account, &password).and_then(|mut s| {
            let r = drop_draft(&mut s, &mailbox, uid);
            let _ = s.logout();
            r
        });
        match r {
            Ok(()) => eprintln!("[mailchat] {}: draft removed from {mailbox}", account.email),
            Err(e) => eprintln!("[mailchat] {}: draft not removed from {mailbox}: {e}", account.email),
        }
    });
}

fn deliver(a: &ImapAccount, password: &str, m: &OutMail) -> Result<Vec<u8>, String> {
    use lettre::transport::smtp::authentication::Credentials;
    use lettre::Transport;
    let msg = build_mail(a, m)?;
    let (host, port) = smtp_for(a);
    let builder = if port == 465 { lettre::SmtpTransport::relay(&host) } else { lettre::SmtpTransport::starttls_relay(&host) }
        .map_err(|e| format!("Outgoing server {host}: {e}"))?;
    let transport = builder
        .port(port)
        .credentials(Credentials::new(a.username.clone(), password.to_string()))
        .timeout(Some(std::time::Duration::from_secs(30)))
        .build();
    transport.send(&msg).map_err(|e| format!("{host}:{port} refused it: {e}"))?;
    Ok(msg.formatted())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A settings file with one account, and whatever else is passed in.
    fn read(extra: &str) -> Config {
        let s = format!(
            r#"{{"accounts":[{{"email":"a@example.com","host":"imap.example.com","port":993,"username":"a"}}],
                "sync":{{"interval_minutes":15,"days":90,"max_messages":500}},"spam_senders":["x@example.com"]{extra}}}"#
        );
        let c: Config = serde_json::from_str(&s).expect("settings must stay readable");
        assert_eq!(c.accounts.len(), 1);
        assert_eq!(c.accounts[0].email, "a@example.com");
        assert_eq!(c.sync.days, 90);
        assert_eq!(c.spam_senders, ["x@example.com"]);
        c
    }

    #[test]
    fn settings_without_appearance_keep_accounts_and_look() {
        let a = read("").appearance;
        assert_eq!(a, Appearance { mode: Mode::Light, light: Background::LightGray, dark: Background::Graphite });
        // Light mode until chosen otherwise, whatever macOS is set to; Light Gray is the default.
        assert_eq!(a.background(Some(Theme::Dark)), Background::LightGray);
    }

    #[test]
    fn unknown_appearance_values_keep_accounts() {
        // One bad value costs only itself.
        let a = read(r#","appearance":{"mode":"sepia","light":"sand","dark":"black"}"#).appearance;
        assert_eq!(a, Appearance { mode: Mode::Light, light: Background::Sand, dark: Background::Black });
        // A missing one, an unknown colour, a light colour in the dark place.
        let a = read(r#","appearance":{"mode":"dark","light":"mauve","dark":"paper"}"#).appearance;
        assert_eq!(a, Appearance { mode: Mode::Dark, ..Default::default() });
        for odd in ["null", "3", r#""dark""#, "[]", "{}", r#"{"mode":7,"light":null,"dark":{}}"#] {
            assert_eq!(read(&format!(r#","appearance":{odd}"#)).appearance, Appearance::default(), "{odd}");
        }
    }

    #[test]
    fn appearance_round_trip() {
        for mode in [Mode::System, Mode::Light, Mode::Dark] {
            for light in Background::LIGHT {
                for dark in Background::DARK {
                    let mut c = read("");
                    c.appearance = Appearance { mode, light, dark };
                    let back: Config = serde_json::from_str(&serde_json::to_string_pretty(&c).unwrap()).unwrap();
                    assert_eq!(back.appearance, c.appearance);
                    assert_eq!(back.accounts.len(), 1);
                }
            }
        }
    }

    #[test]
    fn a_change_needs_the_very_same_message() {
        let at = Local::now();
        let e = Expect { uid: 7, from_addr: "a@example.com".into(), subject: "Hello".into(), received: at };
        assert!(e.is(7, "a@example.com", "Hello", at));
        assert!(!e.is(8, "a@example.com", "Hello", at));
        assert!(!e.is(7, "b@example.com", "Hello", at));
        assert!(!e.is(7, "a@example.com", "Hello again", at));
        // The next issue of the same newsletter.
        assert!(!e.is(7, "a@example.com", "Hello", at + Duration::days(7)));
    }

    #[test]
    fn background_follows_mode_and_system() {
        let a = |mode| Appearance { mode, light: Background::Sand, dark: Background::Black };
        for sys in [None, Some(Theme::Light), Some(Theme::Dark)] {
            assert_eq!(a(Mode::Light).background(sys), Background::Sand);
            assert_eq!(a(Mode::Dark).background(sys), Background::Black);
        }
        assert_eq!(a(Mode::System).background(None), Background::Sand);
        assert_eq!(a(Mode::System).background(Some(Theme::Light)), Background::Sand);
        assert_eq!(a(Mode::System).background(Some(Theme::Dark)), Background::Black);
    }
}
