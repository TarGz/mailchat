// Search every message on the IMAP server, however old. Read-only: folders are opened with
// EXAMINE, messages are read with BODY.PEEK, and nothing here ever changes the mailbox.
use crate::sync::{Fetched, ImapAccount};
use chrono::{DateTime, Local, TimeZone};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

/// Most results shown for one account.
const SHOWN: usize = 200;
/// Messages whose details are asked for in one command.
const CHUNK: usize = 50;
/// Matches of one folder put in date order before the newest are picked.
const RANKED: usize = 5000;
/// Messages looked at in one folder, when some turn out to be duplicates or no match.
const LOOKED_AT: usize = 1000;
/// Longest query sent, in characters.
const QUERY_MAX: usize = 500;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// A server without an index reads every message of a folder before it answers.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(90);
/// New connections allowed after one is lost, per search.
const RECONNECTS: usize = 2;

const HEADERS: &str = "(UID FLAGS INTERNALDATE BODY.PEEK[HEADER.FIELDS (FROM TO SUBJECT DATE MESSAGE-ID)])";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FolderKind {
    Inbox,
    Sent,
    Archive,
    /// Gmail's All Mail: the message may be in the Inbox, archived, or under any label.
    All,
    Other,
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub email: String,
    /// The folder's name exactly as the server writes it: for commands, not for display.
    pub mailbox: String,
    pub uid: u32,
    pub from_name: String,
    pub from_addr: String,
    pub to: String,
    pub subject: String,
    pub received: DateTime<Local>,
    pub seen: bool,
    pub flagged: bool,
    pub kind: FolderKind,
    pub message_id: Option<String>,
}

pub enum SearchEvent {
    /// Everything found so far for this account, newest first, without duplicates and never
    /// more than 200. Each event REPLACES the one before it.
    Found { run: u64, email: String, hits: Vec<Hit> },
    /// total: matches on the server. note: what is missing from the results, if anything.
    Done { run: u64, email: String, total: usize, shown: usize, note: Option<String> },
    Failed { run: u64, email: String, error: String },
    /// The answer to fetch().
    Opened { email: String, mailbox: String, uid: u32, result: Result<Fetched, String> },
}

/// The newest search. Older ones stop before their next command.
static CURRENT: AtomicU64 = AtomicU64::new(0);

/// Search one account on its own thread. Call it once per account with the same `run`; a higher
/// `run` abandons the searches before it. An abandoned search sends nothing more.
pub fn start(run: u64, account: ImapAccount, password: String, query: String, tx: Sender<SearchEvent>, ctx: eframe::egui::Context) {
    CURRENT.fetch_max(run, Ordering::SeqCst);
    std::thread::spawn(move || {
        let email = account.email.clone();
        let mut emit = |ev: SearchEvent| {
            if CURRENT.load(Ordering::SeqCst) == run {
                let _ = tx.send(ev);
                ctx.request_repaint();
            }
        };
        // The imap crate panics on some malformed answers: that must not leave a search
        // which never ends.
        let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            search_account(&mut || connect(&account, &password), run, &CURRENT, &email, &query, &mut emit)
        }));
        if ended.is_err() {
            eprintln!("[mailchat] {email}: search stopped on an answer that makes no sense");
            emit(SearchEvent::Failed { run, email: email.clone(), error: "The server sent an answer Lofimail doesn't understand".into() });
        }
    });
}

/// Abandon search `run` (and older ones) without starting another.
pub fn stop(run: u64) {
    CURRENT.fetch_max(run + 1, Ordering::SeqCst);
}

/// Download one result in full, on its own thread, without marking it read. Answers with Opened.
pub fn fetch(account: ImapAccount, password: String, mailbox: String, uid: u32, tx: Sender<SearchEvent>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut session = connect(&account, &password)?;
            let got = fetch_one(&mut session, &mailbox, uid, &account.email);
            if got.is_ok() {
                let _ = session.logout();
            }
            got
        }))
        .unwrap_or_else(|_| Err("The server sent an answer Lofimail doesn't understand".into()));
        if let Err(e) = &result {
            eprintln!("[mailchat] {}: search result {uid} couldn't be downloaded: {e}", account.email);
        }
        let _ = tx.send(SearchEvent::Opened { email: account.email.clone(), mailbox, uid, result });
        ctx.request_repaint();
    });
}

// ---------------- connection ----------------

type Tls = native_tls::TlsStream<TcpStream>;

/// Like sync's connection, with time limits: a search must end even if the network stalls.
fn connect(a: &ImapAccount, password: &str) -> Result<imap::Session<Tls>, String> {
    let unreachable = || format!("Couldn't reach {}", a.host);
    let tcp = (a.host.as_str(), a.port)
        .to_socket_addrs()
        .map_err(|_| unreachable())?
        .find_map(|addr| TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT).ok())
        .ok_or_else(unreachable)?;
    tcp.set_read_timeout(Some(ANSWER_TIMEOUT)).map_err(|_| unreachable())?;
    tcp.set_write_timeout(Some(ANSWER_TIMEOUT)).map_err(|_| unreachable())?;
    let insecure = || format!("Couldn't open a secure connection to {}", a.host);
    let tls = native_tls::TlsConnector::new().map_err(|_| insecure())?;
    let stream = tls.connect(&a.host, tcp).map_err(|_| insecure())?;
    sign_in(stream, &a.username, password)
}

fn sign_in<T: Read + Write>(stream: T, username: &str, password: &str) -> Result<imap::Session<T>, String> {
    let mut client = imap::Client::new(stream);
    client.read_greeting().map_err(|e| trouble(&e))?;
    client.login(username, password).map_err(|(e, _)| match e {
        imap::Error::No(_) | imap::Error::Bad(_) => "The server refused the sign-in".to_string(),
        e => trouble(&e),
    })
}

/// A short sentence for a broken connection. Never the server's own text: some servers repeat
/// the command in it, and with it the words searched.
fn trouble(e: &imap::Error) -> String {
    use std::io::ErrorKind::{TimedOut, WouldBlock};
    match e {
        imap::Error::Io(io) if matches!(io.kind(), TimedOut | WouldBlock) => "The server took too long to answer",
        imap::Error::Io(_) | imap::Error::ConnectionLost => "The connection to the server was lost",
        imap::Error::No(_) | imap::Error::Bad(_) => "The server refused the request",
        _ => "The server sent an answer Lofimail doesn't understand",
    }
    .into()
}

/// Why a command gave nothing.
enum Stop {
    /// A newer search started.
    Abandoned,
    /// The server said no: the connection still works.
    Refused,
    /// The connection is of no more use.
    Lost(String),
}

impl From<imap::Error> for Stop {
    fn from(e: imap::Error) -> Self {
        match e {
            imap::Error::No(_) | imap::Error::Bad(_) => Stop::Refused,
            // After an answer it can't read, the crate leaves the rest of it on the line.
            e => Stop::Lost(trouble(&e)),
        }
    }
}

// ---------------- the words ----------------

/// The query as separate words, safe to send: no line break, no control character.
fn words(query: &str) -> Vec<String> {
    let query: String = query.chars().take(QUERY_MAX).collect();
    query
        .split_whitespace()
        .map(|w| w.chars().filter(|c| !c.is_control()).collect::<String>())
        .filter(|w| !w.is_empty())
        .collect()
}

fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Text as an IMAP string: quoted, or for accents, if `literal`, announced by its length in
/// bytes. Only the "+" form, which doesn't wait for the server: imap 2.4 can't wait.
fn string(s: &str, literal: bool) -> String {
    if literal && !s.is_ascii() {
        format!("{{{}+}}\r\n{s}", s.len())
    } else {
        quoted(s)
    }
}

/// One way to ask for the words.
struct Attempt {
    criteria: String,
    /// Words the server couldn't be asked for: checked here, in the headers.
    check: Vec<String>,
}

/// Ways to ask for all of the words, best first. The next one is for when the server refuses.
fn attempts(words: &[String], gmail: bool, literals: bool) -> Vec<Attempt> {
    let ascii = words.iter().all(|w| w.is_ascii());
    let charset = if ascii { "" } else { "CHARSET UTF-8 " };
    let forms: &[bool] = match (ascii, literals) {
        (false, true) => &[true, false],
        _ => &[false],
    };
    let mut all = Vec::new();
    if gmail {
        for &l in forms {
            all.push(Attempt { criteria: format!("{charset}X-GM-RAW {}", string(&words.join(" "), l)), check: vec![] });
        }
    }
    for &l in forms {
        let text: Vec<String> = words.iter().map(|w| format!("TEXT {}", string(w, l))).collect();
        all.push(Attempt { criteria: format!("{charset}{}", text.join(" ")), check: vec![] });
    }
    if !ascii {
        // A server that only reads ASCII: look for the longest plain piece of each accented
        // word in the headers, the only place where the whole word can be checked here.
        let mut criteria = Vec::new();
        for w in words {
            if w.is_ascii() {
                criteria.push(format!("TEXT {}", quoted(w)));
            } else if let Some(p) = w.split(|c: char| !c.is_ascii()).filter(|p| !p.is_empty()).max_by_key(|p| p.len()) {
                let p = quoted(p);
                criteria.push(format!("OR SUBJECT {p} OR FROM {p} TO {p}"));
            }
        }
        if criteria.is_empty() {
            criteria.push("ALL".into());
        }
        let check = words.iter().filter(|w| !w.is_ascii()).map(|w| w.to_lowercase()).collect();
        all.push(Attempt { criteria: criteria.join(" "), check });
    }
    all
}

// ---------------- the folders ----------------

struct Listed {
    name: String,
    delimiter: Option<String>,
    /// Lowercase.
    flags: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Role {
    Sent,
    Archive,
    Trash,
    Junk,
    Drafts,
}

const ROLES: [(Role, &[&str], &[&str]); 5] = [
    (
        Role::Sent,
        &["\\sent"],
        &["sent", "sent items", "sent messages", "sent mail", "sent-mail", "envoyés", "messages envoyés", "éléments envoyés", "courrier envoyé"],
    ),
    (Role::Archive, &["\\archive"], &["archive", "archives"]),
    (
        Role::Trash,
        &["\\trash"],
        &["trash", "deleted", "deleted items", "deleted messages", "bin", "corbeille", "éléments supprimés", "messages supprimés"],
    ),
    (
        Role::Junk,
        &["\\junk", "\\spam"],
        &["junk", "spam", "junk e-mail", "junk email", "bulk mail", "pourriel", "courrier indésirable", "indésirables"],
    ),
    (Role::Drafts, &["\\drafts"], &["draft", "drafts", "brouillon", "brouillons"]),
];

/// A folder name in plain text: servers write accents in "modified UTF-7" (Envoy&AOk-s).
fn readable_name(raw: &str) -> String {
    use base64::Engine;
    let mut out = String::new();
    let mut rest = raw;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let Some(end) = rest[i..].find('-') else { return raw.to_string() };
        let code = &rest[i + 1..i + end];
        if code.is_empty() {
            out.push('&');
        } else {
            let Ok(bytes) = base64::engine::general_purpose::STANDARD_NO_PAD.decode(code.replace(',', "/")) else { return raw.to_string() };
            let units: Vec<u16> = bytes.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect();
            out.push_str(&String::from_utf16_lossy(&units));
        }
        rest = &rest[i + end + 1..];
    }
    out.push_str(rest);
    out
}

impl Listed {
    fn selectable(&self) -> bool {
        !self.flags.iter().any(|f| f == "\\noselect" || f == "\\nonexistent")
    }

    /// (parent, last part) of the name, readable and in lowercase.
    fn parts(&self) -> (String, String) {
        let full = readable_name(&self.name).to_lowercase();
        match self.delimiter.as_deref().filter(|d| !d.is_empty()).and_then(|d| full.rsplit_once(d)) {
            Some((p, l)) => (p.to_string(), l.to_string()),
            None => (String::new(), full),
        }
    }

    /// The role its name suggests. Only near the top: "Clients/Drafts" is the user's own folder.
    fn role_by_name(&self) -> Option<Role> {
        let (parent, leaf) = self.parts();
        if !(parent.is_empty() || parent == "inbox" || parent.starts_with('[')) {
            return None;
        }
        ROLES.iter().find(|(_, _, names)| names.contains(&leaf.as_str())).map(|r| r.0)
    }

    fn is_all_mail(&self) -> bool {
        let (parent, leaf) = self.parts();
        self.flags.iter().any(|f| f == "\\all" || f == "\\allmail")
            || (matches!(parent.as_str(), "[gmail]" | "[google mail]") && matches!(leaf.as_str(), "all mail" | "tous les messages"))
    }
}

/// The folders to search, in order. With an All Mail folder, that one alone: it has everything
/// but Spam and Trash. Else all of them except Trash, Junk and Drafts and what is inside those.
fn choose_folders(listed: &[Listed]) -> Vec<(String, FolderKind)> {
    if let Some(all) = listed.iter().find(|f| f.selectable() && f.is_all_mail()) {
        return vec![(all.name.clone(), FolderKind::All)];
    }
    // The server's own flags first; names only for the roles it doesn't flag.
    let flagged = |f: &Listed| ROLES.iter().find(|(_, flags, _)| f.flags.iter().any(|x| flags.contains(&x.as_str()))).map(|r| r.0);
    let known: Vec<Role> = listed.iter().filter_map(|f| flagged(f)).collect();
    let roles: Vec<(&Listed, Role)> = listed
        .iter()
        .filter_map(|f| flagged(f).or_else(|| f.role_by_name().filter(|r| !known.contains(r))).map(|r| (f, r)))
        .collect();
    let role_of = |f: &Listed| {
        roles.iter().find(|(x, _)| x.name == f.name).map(|r| r.1).or_else(|| {
            roles
                .iter()
                .find(|(x, _)| f.delimiter.as_deref().map_or(false, |d| !d.is_empty() && f.name.strip_prefix(&x.name).map_or(false, |r| r.starts_with(d))))
                .map(|r| r.1)
        })
    };
    let mut out: Vec<(String, FolderKind)> = Vec::new();
    for f in listed.iter().filter(|f| f.selectable()) {
        let kind = if f.name.eq_ignore_ascii_case("INBOX") {
            FolderKind::Inbox
        } else {
            match role_of(f) {
                Some(Role::Trash | Role::Junk | Role::Drafts) => continue,
                Some(Role::Sent) => FolderKind::Sent,
                Some(Role::Archive) => FolderKind::Archive,
                None => FolderKind::Other,
            }
        };
        if !out.iter().any(|(n, _)| *n == f.name) {
            out.push((f.name.clone(), kind));
        }
    }
    if !out.iter().any(|(_, k)| *k == FolderKind::Inbox) {
        out.push(("INBOX".into(), FolderKind::Inbox));
    }
    out.sort_by_key(|(_, k)| match k {
        FolderKind::Inbox => 0,
        FolderKind::Sent => 1,
        FolderKind::Archive => 2,
        _ => 3,
    });
    out
}

/// The crate leaves the backslashes of a quoted name in place and adds its own on the way
/// back: take the server's off.
fn unescaped(name: &str) -> String {
    let mut out = String::new();
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some('\\' | '"')) => out.extend(chars.next()),
            _ => out.push(c),
        }
    }
    out
}

fn list<T: Read + Write>(session: &mut imap::Session<T>) -> Result<Vec<Listed>, Stop> {
    use imap::types::NameAttribute;
    let names = session.list(Some(""), Some("*"))?;
    Ok(names
        .iter()
        .map(|n| Listed {
            name: unescaped(n.name()),
            delimiter: n.delimiter().map(unescaped),
            flags: n
                .attributes()
                .iter()
                .filter_map(|a| match a {
                    NameAttribute::NoSelect => Some("\\noselect".to_string()),
                    NameAttribute::Custom(c) => Some(c.to_lowercase()),
                    _ => None,
                })
                .collect(),
        })
        .collect())
}

// ---------------- the results ----------------

/// What is shown for an account: newest first, one line per message, 200 at most.
#[derive(Default)]
struct Results {
    hits: Vec<Hit>,
    /// Message-IDs met so far, shown or not.
    ids: HashSet<String>,
    total: usize,
}

impl Results {
    /// Add some messages; says how many were not there yet.
    fn add(&mut self, hits: Vec<Hit>) -> usize {
        let before = hits.len();
        let new: Vec<Hit> = hits.into_iter().filter(|h| h.message_id.as_ref().map_or(true, |id| self.ids.insert(id.clone()))).collect();
        let added = new.len();
        self.total = self.total.saturating_sub(before - added);
        self.hits.extend(new);
        self.hits.sort_by(|a, b| b.received.cmp(&a.received));
        self.hits.truncate(SHOWN);
        added
    }

    /// Nothing this old can be shown any more.
    fn too_old(&self, t: DateTime<Local>) -> bool {
        self.hits.len() == SHOWN && self.hits.last().map_or(false, |h| t <= h.received)
    }
}

/// The message behind one answer, and the text of its headers in lowercase.
fn parse_hit(f: &imap::types::Fetch, email: &str, mailbox: &str, kind: FolderKind) -> Option<(Hit, String)> {
    use imap::types::Flag;
    let uid = f.uid?;
    // The crate files HEADER.FIELDS under header().
    let msg = mail_parser::MessageParser::default().parse(f.header()?);
    let msg = msg.as_ref();
    let mut from_addr = String::new();
    let mut from_name = "(unknown sender)".to_string();
    if let Some(x) = msg.and_then(|m| m.from()).and_then(|a| a.first()) {
        from_addr = x.address().unwrap_or("").to_lowercase();
        from_name = x.name().map(|n| n.to_string()).unwrap_or_else(|| from_addr.split('@').next().unwrap_or("").to_string());
    }
    let subject = msg.and_then(|m| m.subject()).unwrap_or("(no subject)").to_string();
    let mut text = format!("{from_name} {from_addr} {subject}");
    for x in msg.and_then(|m| m.to()).into_iter().flat_map(|a| a.iter()) {
        text.push_str(&format!(" {} {}", x.name().unwrap_or(""), x.address().unwrap_or("")));
    }
    let received = f
        .internal_date()
        .map(|d| d.with_timezone(&Local))
        .or_else(|| msg.and_then(|m| m.date()).and_then(|d| Local.timestamp_opt(d.to_timestamp(), 0).single()))
        .unwrap_or_else(|| Local.timestamp_opt(0, 0).unwrap());
    let hit = Hit {
        email: email.to_string(),
        mailbox: mailbox.to_string(),
        uid,
        to: msg.and_then(|m| m.to()).and_then(|a| a.first()).and_then(|x| x.address()).unwrap_or(email).to_string(),
        subject,
        received,
        seen: f.flags().iter().any(|x| matches!(x, Flag::Seen)),
        flagged: f.flags().iter().any(|x| matches!(x, Flag::Flagged)),
        // In All Mail, only the sender tells what was sent.
        kind: if kind == FolderKind::All && from_addr == email.to_lowercase() { FolderKind::Sent } else { kind },
        message_id: msg.and_then(|m| m.message_id()).map(|s| s.to_string()),
        from_name,
        from_addr,
    };
    Some((hit, text.to_lowercase()))
}

/// Ids as a set for a command, neighbours joined: 4:7,9.
fn uid_set(uids: &[u32]) -> String {
    let mut sorted = uids.to_vec();
    sorted.sort_unstable();
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for u in sorted {
        match runs.last_mut() {
            Some((_, end)) if u <= end.saturating_add(1) => *end = u,
            _ => runs.push((u, u)),
        }
    }
    runs.iter().map(|(a, b)| if a == b { a.to_string() } else { format!("{a}:{b}") }).collect::<Vec<_>>().join(",")
}

// ---------------- the search ----------------

/// EXAMINE, the read-only way to open a folder. Not the crate's: that one panics on a warning.
fn examine<T: Read + Write>(session: &mut imap::Session<T>, mailbox: &str) -> Result<(), Stop> {
    if mailbox.chars().any(|c| c == '\r' || c == '\n') {
        return Err(Stop::Refused);
    }
    Ok(session.run_command_and_check_ok(format!("EXAMINE {}", quoted(mailbox)))?)
}

/// UID SEARCH. Not the crate's: that one fails on the progress a server may report during a
/// long search ("* OK Searched 37% of the mailbox").
fn uid_search<T: Read + Write>(session: &mut imap::Session<T>, criteria: &str) -> Result<Vec<u32>, Stop> {
    let answer = session.run_command_and_read_response(format!("UID SEARCH {criteria}"))?;
    let mut ids: Vec<u32> = String::from_utf8_lossy(&answer)
        .lines()
        .filter(|l| l.get(..8).map_or(false, |p| p.eq_ignore_ascii_case("* SEARCH")))
        .flat_map(|l| l[8..].split_whitespace().filter_map(|n| n.parse().ok()).collect::<Vec<u32>>())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

fn fetch_one<T: Read + Write>(session: &mut imap::Session<T>, mailbox: &str, uid: u32, own: &str) -> Result<Fetched, String> {
    let why = |s: Stop| match s {
        Stop::Lost(e) => e,
        _ => "The server refused to open this message".to_string(),
    };
    examine(session, mailbox).map_err(why)?;
    let got = session.uid_fetch(uid.to_string(), "(UID FLAGS INTERNALDATE BODY.PEEK[])").map_err(|e| why(e.into()))?;
    let found = got.iter().filter(|f| f.uid == Some(uid) && f.body().is_some()).find_map(|f| crate::sync::parse_fetch(f, own));
    found.ok_or_else(|| "This message is no longer in that folder on the server".to_string())
}

struct Search<'a> {
    run: u64,
    current: &'a AtomicU64,
    email: &'a str,
    attempts: Vec<Attempt>,
    /// The first attempt this server accepted: the refused ones are not sent again.
    attempt: usize,
    results: Results,
    emit: &'a mut dyn FnMut(SearchEvent),
}

impl Search<'_> {
    /// To call before every command.
    fn go_on(&self) -> Result<(), Stop> {
        if self.current.load(Ordering::SeqCst) == self.run { Ok(()) } else { Err(Stop::Abandoned) }
    }

    /// The ids matching in the open folder, with the first attempt the server accepts.
    fn matches<T: Read + Write>(&mut self, session: &mut imap::Session<T>) -> Result<Vec<u32>, Stop> {
        for i in self.attempt..self.attempts.len() {
            self.go_on()?;
            match uid_search(session, &self.attempts[i].criteria) {
                Ok(ids) => {
                    self.attempt = i;
                    return Ok(ids);
                }
                Err(Stop::Refused) => {}
                Err(e) => return Err(e),
            }
        }
        Err(Stop::Refused)
    }

    /// Newest first. Ids follow arrival in the folder, not the date, once messages have been
    /// moved: with more matches than can be shown, ask for the dates.
    fn newest<T: Read + Write>(&self, session: &mut imap::Session<T>, mut uids: Vec<u32>) -> Result<Vec<(u32, Option<DateTime<Local>>)>, Stop> {
        uids.sort_unstable_by(|a, b| b.cmp(a));
        if uids.len() <= SHOWN {
            return Ok(uids.into_iter().map(|u| (u, None)).collect());
        }
        uids.truncate(RANKED);
        let mut dated = Vec::new();
        for chunk in uids.chunks(500) {
            self.go_on()?;
            match session.uid_fetch(uid_set(chunk), "(UID INTERNALDATE)").map_err(Stop::from) {
                Ok(got) => dated.extend(got.iter().filter_map(|f| Some((f.uid?, Some(f.internal_date()?.with_timezone(&Local)))))),
                Err(Stop::Refused) => return Ok(uids.into_iter().map(|u| (u, None)).collect()),
                Err(e) => return Err(e),
            }
        }
        dated.sort_by(|a, b| b.1.cmp(&a.1));
        Ok(dated)
    }

    fn folder<T: Read + Write>(&mut self, session: &mut imap::Session<T>, mailbox: &str, kind: FolderKind) -> Result<(), Stop> {
        self.go_on()?;
        examine(session, mailbox)?;
        let uids = self.matches(session)?;
        let check = self.attempts[self.attempt].check.clone();
        if check.is_empty() {
            self.results.total += uids.len();
        }
        let order = self.newest(session, uids)?;
        let mut added = 0;
        let mut refused = false;
        for chunk in order[..order.len().min(LOOKED_AT)].chunks(CHUNK) {
            if added >= SHOWN || chunk[0].1.map_or(false, |t| self.results.too_old(t)) {
                break;
            }
            self.go_on()?;
            let set: Vec<u32> = chunk.iter().map(|c| c.0).collect();
            let got = match session.uid_fetch(uid_set(&set), HEADERS).map_err(Stop::from) {
                Ok(got) => got,
                Err(Stop::Refused) => {
                    refused = true;
                    continue;
                }
                Err(e) => return Err(e),
            };
            let hits: Vec<Hit> = got
                .iter()
                .filter_map(|f| parse_hit(f, self.email, mailbox, kind))
                .filter(|(_, text)| check.iter().all(|w| text.contains(w)))
                .map(|(h, _)| h)
                .collect();
            if !check.is_empty() {
                self.results.total += hits.len();
            }
            let new = self.results.add(hits);
            added += new;
            if new > 0 {
                self.go_on()?;
                (self.emit)(SearchEvent::Found { run: self.run, email: self.email.to_string(), hits: self.results.hits.clone() });
            }
        }
        if refused { Err(Stop::Refused) } else { Ok(()) }
    }
}

/// The whole search of one account, over any connection `open` makes.
fn search_account<T: Read + Write>(
    open: &mut dyn FnMut() -> Result<imap::Session<T>, String>,
    run: u64,
    current: &AtomicU64,
    email: &str,
    query: &str,
    emit: &mut dyn FnMut(SearchEvent),
) {
    let words = words(query);
    if words.is_empty() {
        emit(SearchEvent::Done { run, email: email.to_string(), total: 0, shown: 0, note: None });
        return;
    }
    let mut s = Search { run, current, email, attempts: vec![], attempt: 0, results: Results::default(), emit };
    match all_folders(&mut s, open, &words) {
        Ok(note) => {
            let (total, shown) = (s.results.total, s.results.hits.len());
            eprintln!("[mailchat] {email}: searched the server · {total} found · {shown} shown{}", note.as_ref().map(|n| format!(" · {n}")).unwrap_or_default());
            (s.emit)(SearchEvent::Done { run, email: email.to_string(), total, shown, note });
        }
        Err(Stop::Abandoned) => eprintln!("[mailchat] {email}: search abandoned"),
        Err(stop) => {
            let error = match stop {
                Stop::Lost(e) => e,
                _ => "The server refused the search".into(),
            };
            eprintln!("[mailchat] {email}: search failed: {error}");
            (s.emit)(SearchEvent::Failed { run, email: email.to_string(), error });
        }
    }
}

/// Search folder after folder. One that fails is skipped; the search only fails if all do.
fn all_folders<T: Read + Write>(s: &mut Search, open: &mut dyn FnMut() -> Result<imap::Session<T>, String>, words: &[String]) -> Result<Option<String>, Stop> {
    s.go_on()?;
    let mut session = open().map_err(Stop::Lost)?;
    s.go_on()?;
    // A refused question here only means fewer ways to search.
    let (gmail, literals) = match session.capabilities().map(|c| (c.has_str("X-GM-EXT-1"), c.has_str("LITERAL+") || c.has_str("LITERAL-"))).map_err(Stop::from) {
        Ok(c) => c,
        Err(Stop::Refused) => (false, false),
        Err(e) => return Err(e),
    };
    s.attempts = attempts(words, gmail, literals);
    s.go_on()?;
    let folders = match list(&mut session) {
        Ok(l) => choose_folders(&l),
        Err(Stop::Refused) => choose_folders(&[]),
        Err(e) => return Err(e),
    };
    let mut failed = 0;
    let mut last = None;
    let mut reconnects = 0;
    let mut alive = true;
    for (mailbox, kind) in &folders {
        if !alive {
            if reconnects == RECONNECTS {
                failed += 1;
                continue;
            }
            reconnects += 1;
            s.go_on()?;
            match open() {
                Ok(new) => {
                    session = new;
                    alive = true;
                }
                Err(e) => {
                    failed += 1;
                    last = Some(Stop::Lost(e));
                    continue;
                }
            }
        }
        match s.folder(&mut session, mailbox, *kind) {
            Ok(()) => {}
            Err(Stop::Abandoned) => return Err(Stop::Abandoned),
            Err(e) => {
                if let Stop::Lost(why) = &e {
                    eprintln!("[mailchat] {}: searching {mailbox} failed: {why}", s.email);
                    alive = false;
                } else {
                    eprintln!("[mailchat] {}: the server refused to search {mailbox}", s.email);
                }
                failed += 1;
                last = Some(e);
            }
        }
    }
    if alive {
        s.go_on()?;
        let _ = session.logout();
    }
    if failed == folders.len() && s.results.hits.is_empty() {
        return Err(last.unwrap_or(Stop::Refused));
    }
    let mut notes = Vec::new();
    if failed > 0 {
        notes.push(format!("{failed} folder{} couldn't be fully searched", if failed > 1 { "s" } else { "" }));
    }
    if !s.attempts[s.attempt].check.is_empty() {
        notes.push("This server can't search for accents: those words were only looked for in names, addresses and subjects".into());
    }
    Ok(if notes.is_empty() { None } else { Some(notes.join(". ")) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::sync::{Arc, Mutex};

    fn w(q: &str) -> Vec<String> {
        words(q)
    }

    fn criteria(q: &str, gmail: bool, literals: bool) -> Vec<String> {
        attempts(&w(q), gmail, literals).into_iter().map(|a| a.criteria).collect()
    }

    // ---- words ----

    #[test]
    fn every_word_must_match() {
        assert_eq!(criteria("budget  2024 ", false, true), [r#"TEXT "budget" TEXT "2024""#]);
        assert_eq!(criteria("budget 2024", true, true), [r#"X-GM-RAW "budget 2024""#, r#"TEXT "budget" TEXT "2024""#]);
        assert!(w(" \r\n\t ").is_empty());
    }

    #[test]
    fn quotes_and_line_breaks_stay_inside_the_string() {
        assert_eq!(criteria(r#"a"b\c"#, false, false), [r#"TEXT "a\"b\\c""#]);
        assert_eq!(criteria("x\"\r\na1 DELETE INBOX\0", false, false), [r#"TEXT "x\"" TEXT "a1" TEXT "DELETE" TEXT "INBOX""#]);
        for c in criteria("\u{e9}\r\na1\u{85}b\u{7} {3}", true, false) {
            assert!(!c.chars().any(|c| c.is_control()), "{c}");
        }
    }

    #[test]
    fn accents() {
        assert_eq!(
            criteria("\u{e9}t\u{e9} budget", false, true),
            [
                "CHARSET UTF-8 TEXT {5+}\r\n\u{e9}t\u{e9} TEXT \"budget\"",
                "CHARSET UTF-8 TEXT \"\u{e9}t\u{e9}\" TEXT \"budget\"",
                "OR SUBJECT \"t\" OR FROM \"t\" TO \"t\" TEXT \"budget\"",
            ]
        );
        assert_eq!(criteria("\u{e9}t\u{e9}", true, true)[0], "CHARSET UTF-8 X-GM-RAW {5+}\r\n\u{e9}t\u{e9}");
        // No literal unless the server says it takes them.
        assert!(criteria("\u{e9}t\u{e9}", true, false).iter().all(|c| !c.contains('{')));
        assert_eq!(criteria("\u{65e5}\u{672c}", false, false).last().unwrap(), "ALL");
    }

    // ---- folders ----

    fn listed(all: &[(&str, &str)], delimiter: &str) -> Vec<Listed> {
        all.iter()
            .map(|(name, flags)| Listed { name: name.to_string(), delimiter: Some(delimiter.into()), flags: flags.split_whitespace().map(|f| f.to_lowercase()).collect() })
            .collect()
    }

    fn chosen(all: &[(&str, &str)], delimiter: &str) -> Vec<(String, FolderKind)> {
        choose_folders(&listed(all, delimiter))
    }

    fn names(all: &[(String, FolderKind)]) -> Vec<&str> {
        all.iter().map(|f| f.0.as_str()).collect()
    }

    #[test]
    fn gmail_is_searched_in_all_mail_only() {
        let flagged = [("INBOX", ""), ("[Gmail]", "\\Noselect"), ("[Gmail]/Tous les messages", "\\All"), ("[Gmail]/Corbeille", "\\Trash"), ("Clients", "")];
        assert_eq!(chosen(&flagged, "/"), [("[Gmail]/Tous les messages".to_string(), FolderKind::All)]);
        assert_eq!(names(&chosen(&[("INBOX", ""), ("[Gmail]/All Mail", "")], "/")), ["[Gmail]/All Mail"]);
        // Someone's own folder of that name is just a folder.
        assert_eq!(chosen(&[("INBOX", ""), ("All Mail", "")], "/").len(), 2);
    }

    #[test]
    fn flagged_folders_come_in_order() {
        let got = chosen(
            &[
                ("Clients", ""),
                ("Clients/Drafts", ""),
                ("Drafts", "\\Drafts"),
                ("Trash", "\\Trash"),
                ("Trash/Old", ""),
                ("Trashy novels", ""),
                ("Spam", "\\Junk"),
                ("Archives", "\\Archive"),
                ("Archives/2009", ""),
                ("Sent", "\\Sent"),
                ("Shared", "\\NoSelect"),
                ("INBOX", ""),
            ],
            "/",
        );
        assert_eq!(names(&got), ["INBOX", "Sent", "Archives", "Archives/2009", "Clients", "Clients/Drafts", "Trashy novels"]);
        assert_eq!(got[1].1, FolderKind::Sent);
        assert_eq!(got[3].1, FolderKind::Archive);
    }

    #[test]
    fn names_are_enough_without_flags() {
        let french = [("INBOX", ""), ("INBOX.Corbeille", ""), ("INBOX.Brouillons", ""), ("INBOX.Courrier ind&AOk-sirable", ""), ("INBOX.&AMk-t&AOk-", ""), ("INBOX.&AMk-l&AOk-ments envoy&AOk-s", "")];
        let got = chosen(&french, ".");
        assert_eq!(names(&got), ["INBOX", "INBOX.&AMk-l&AOk-ments envoy&AOk-s", "INBOX.&AMk-t&AOk-"]);
        assert_eq!(got[1].1, FolderKind::Sent);
        let english = [("Deleted Items", ""), ("Junk E-mail", ""), ("Sent Items", ""), ("Archive", ""), ("INBOX", "")];
        assert_eq!(names(&chosen(&english, "/")), ["INBOX", "Sent Items", "Archive"]);
        assert_eq!(names(&choose_folders(&[])), ["INBOX"]);
    }

    #[test]
    fn folder_names_are_decoded() {
        assert_eq!(readable_name("Envoy&AOk-s"), "Envoy\u{e9}s");
        assert_eq!(readable_name("R&-D"), "R&D");
        assert_eq!(readable_name("a&b"), "a&b");
        assert_eq!(unescaped(r#"a\"b\\c"#), r#"a"b\c"#);
    }

    // ---- results ----

    fn hit(uid: u32, day: i64, id: Option<&str>) -> Hit {
        Hit {
            email: "me@x.y".into(),
            mailbox: "INBOX".into(),
            uid,
            from_name: String::new(),
            from_addr: String::new(),
            to: String::new(),
            subject: String::new(),
            received: Local.timestamp_opt(day * 86400, 0).unwrap(),
            seen: false,
            flagged: false,
            kind: FolderKind::Inbox,
            message_id: id.map(|s| s.to_string()),
        }
    }

    #[test]
    fn newest_first_without_duplicates() {
        let mut r = Results { total: 5, ..Default::default() };
        assert_eq!(r.add(vec![hit(1, 10, Some("a")), hit(2, 30, None)]), 2);
        assert_eq!(r.add(vec![hit(3, 10, Some("a")), hit(4, 20, Some("b")), hit(5, 5, None)]), 2);
        assert_eq!(r.hits.iter().map(|h| h.uid).collect::<Vec<_>>(), [2, 4, 1, 5]);
        assert_eq!(r.total, 4);
    }

    #[test]
    fn uid_sets_are_short() {
        assert_eq!(uid_set(&[9, 4, 5, 6, 7]), "4:7,9");
    }

    // ---- a small IMAP server ----

    #[derive(Clone, Default)]
    struct Mail {
        uid: u32,
        /// Days after 1 January 2020.
        day: i64,
        id: String,
        subject: String,
    }

    #[derive(Clone, Default)]
    struct Fake {
        caps: &'static str,
        /// (LIST flags, name, messages)
        folders: Vec<(&'static str, &'static str, Vec<Mail>)>,
        /// Commands containing one of these get a NO.
        refuse: Vec<&'static str>,
        /// Commands containing this close the connection.
        hang_up: Option<&'static str>,
        /// Seeing this starts a newer search.
        newer_at: Option<&'static str>,
        current: Arc<AtomicU64>,
        seen: Arc<Mutex<Vec<String>>>,
    }

    impl Fake {
        fn serve(&self, stream: TcpStream) -> std::io::Result<()> {
            let mut input = BufReader::new(stream.try_clone()?);
            let mut out = stream;
            let mut open: Option<usize> = None;
            out.write_all(b"* OK ready\r\n")?;
            loop {
                let mut bytes = Vec::new();
                loop {
                    if input.read_until(b'\n', &mut bytes)? == 0 {
                        return Ok(());
                    }
                    // {n+}: n more bytes, then the rest of the line.
                    let line = String::from_utf8_lossy(&bytes).to_string();
                    let Some(n) = line.strip_suffix("+}\r\n").and_then(|l| l.rsplit_once('{')).and_then(|(_, n)| n.parse::<usize>().ok()) else { break };
                    let mut literal = vec![0; n];
                    input.read_exact(&mut literal)?;
                    bytes.extend(literal);
                }
                let line = String::from_utf8(bytes).unwrap().trim_end().to_string();
                let (tag, cmd) = line.split_once(' ').unwrap();
                self.seen.lock().unwrap().push(cmd.to_string());
                if self.newer_at.map_or(false, |x| cmd.contains(x)) {
                    self.current.fetch_add(1, Ordering::SeqCst);
                }
                if self.hang_up.map_or(false, |x| cmd.contains(x)) {
                    return Ok(());
                }
                if self.refuse.iter().any(|x| cmd.contains(x)) {
                    write!(out, "{tag} NO [BADCHARSET (US-ASCII)] not here\r\n")?;
                    continue;
                }
                let mut answer: Vec<u8> = Vec::new();
                let mails = |open: Option<usize>| open.map(|i| self.folders[i].2.clone()).unwrap_or_default();
                if cmd == "CAPABILITY" {
                    write!(answer, "{}\r\n", format!("* CAPABILITY IMAP4rev1 {}", self.caps).trim_end())?;
                } else if cmd.starts_with("LIST") {
                    for (flags, name, _) in &self.folders {
                        write!(answer, "* LIST ({flags}) \"/\" \"{name}\"\r\n")?;
                    }
                } else if let Some(name) = cmd.strip_prefix("EXAMINE ") {
                    open = self.folders.iter().position(|f| format!("\"{}\"", f.1) == name);
                    // A warning in the middle: the crate's own examine() panics on it.
                    write!(answer, "* 3 EXISTS\r\n* NO almost full\r\n")?;
                } else if cmd.starts_with("UID SEARCH") {
                    let ids: String = mails(open).iter().map(|m| format!(" {}", m.uid)).collect();
                    write!(answer, "* OK Searched 50% of the mailbox, ETA 0:10\r\n* 4 EXISTS\r\n* SEARCH{ids}\r\n")?;
                } else if let Some(rest) = cmd.strip_prefix("UID FETCH ") {
                    let (set, what) = rest.split_once(' ').unwrap();
                    let wanted = |u: u32| {
                        set.split(',').any(|r| {
                            let (a, b) = r.split_once(':').unwrap_or((r, r));
                            (a.parse::<u32>().unwrap()..=b.parse().unwrap()).contains(&u)
                        })
                    };
                    for m in mails(open).iter().filter(|m| wanted(m.uid)) {
                        let date = (chrono::Utc.with_ymd_and_hms(2020, 1, 1, 12, 0, 0).unwrap() + chrono::Duration::days(m.day)).format("%d-%b-%Y %H:%M:%S +0000");
                        if what == "(UID INTERNALDATE)" {
                            write!(answer, "* 1 FETCH (UID {} INTERNALDATE \"{date}\")\r\n", m.uid)?;
                            continue;
                        }
                        let id = if m.id.is_empty() { String::new() } else { format!("Message-ID: <{}>\r\n", m.id) };
                        let head = format!("From: =?utf-8?Q?Ren=C3=A9?= <Rene@X.fr>\r\nTo: me@x.y\r\nSubject: {}\r\n{id}\r\n", m.subject);
                        let (section, text) = if what.contains("HEADER.FIELDS") {
                            ("BODY[HEADER.FIELDS (FROM TO SUBJECT DATE MESSAGE-ID)]", head)
                        } else {
                            ("BODY[]", format!("{head}The body\r\n"))
                        };
                        write!(answer, "* 1 FETCH (UID {} FLAGS (\\Seen) INTERNALDATE \"{date}\" {section} {{{}}}\r\n{text})\r\n", m.uid, text.len())?;
                    }
                } else if cmd == "LOGOUT" {
                    write!(answer, "* BYE\r\n")?;
                }
                write!(answer, "{tag} OK done\r\n")?;
                out.write_all(&answer)?;
            }
        }

        fn open(&self) -> Result<imap::Session<TcpStream>, String> {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let fake = self.clone();
            std::thread::spawn(move || {
                let _ = fake.serve(listener.accept().unwrap().0);
            });
            let stream = TcpStream::connect(addr).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            sign_in(stream, "me", "secret")
        }

        fn search(&self, query: &str) -> Ended {
            let mut end = Ended::default();
            let run = self.current.load(Ordering::SeqCst);
            search_account(&mut || self.open(), run, &self.current, "me@x.y", query, &mut |ev| match ev {
                SearchEvent::Found { hits, .. } => end.found.push(hits),
                SearchEvent::Done { total, shown, note, .. } => end.done = Some((total, shown, note)),
                SearchEvent::Failed { error, .. } => end.failed = Some(error),
                SearchEvent::Opened { .. } => panic!("not asked"),
            });
            self.only_reads();
            end
        }

        fn commands(&self) -> Vec<String> {
            self.seen.lock().unwrap().clone()
        }

        /// Every command ever sent is one that can't change anything.
        fn only_reads(&self) {
            for c in self.commands() {
                let ok = ["LOGIN ", "CAPABILITY", "LIST ", "EXAMINE ", "UID SEARCH ", "UID FETCH ", "LOGOUT"].iter().any(|p| c.starts_with(p));
                assert!(ok, "{c}");
                assert!(!c.contains("BODY[") && !c.contains("RFC822"), "{c}");
            }
        }
    }

    #[derive(Default)]
    struct Ended {
        found: Vec<Vec<Hit>>,
        done: Option<(usize, usize, Option<String>)>,
        failed: Option<String>,
    }

    fn mail(uid: u32, day: i64, id: &str, subject: &str) -> Mail {
        Mail { uid, day, id: id.into(), subject: subject.into() }
    }

    fn two_folders() -> Fake {
        Fake {
            caps: "LITERAL+",
            folders: vec![
                ("\\HasNoChildren", "INBOX", vec![mail(1, 1, "a", "=?utf-8?Q?R=C3=A9union?="), mail(2, 9, "b", "Budget")]),
                ("\\Sent", "Envoy&AOk-s", vec![mail(7, 5, "c", "Re: Budget"), mail(8, 1, "a", "copy")]),
                ("\\Trash", "Trash", vec![mail(1, 1, "z", "gone")]),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn a_search_from_end_to_end() {
        let f = two_folders();
        let end = f.search("budget");
        assert_eq!(end.done, Some((3, 3, None)));
        assert_eq!(end.found.len(), 2);
        let hits = &end.found[1];
        assert_eq!(hits.iter().map(|h| h.uid).collect::<Vec<_>>(), [2, 7, 1]);
        assert_eq!(hits[1].mailbox, "Envoy&AOk-s");
        assert_eq!(hits[1].kind, FolderKind::Sent);
        let h = &hits[2];
        assert_eq!((h.from_name.as_str(), h.from_addr.as_str(), h.subject.as_str()), ("Ren\u{e9}", "rene@x.fr", "R\u{e9}union"));
        assert_eq!((h.to.as_str(), h.seen, h.flagged, h.message_id.as_deref()), ("me@x.y", true, false, Some("a")));
        assert_eq!(h.received, chrono::Utc.with_ymd_and_hms(2020, 1, 2, 12, 0, 0).unwrap());
        let c = f.commands();
        assert!(c.contains(&"EXAMINE \"Envoy&AOk-s\"".to_string()));
        assert!(!c.contains(&"EXAMINE \"Trash\"".to_string()));
        assert_eq!(c.last().unwrap(), "LOGOUT");
    }

    #[test]
    fn nothing_typed_nothing_sent() {
        let f = two_folders();
        assert_eq!(f.search(" \r\n").done, Some((0, 0, None)));
        assert!(f.commands().is_empty());
    }

    #[test]
    fn a_refused_folder_is_skipped() {
        let f = Fake { refuse: vec!["EXAMINE \"INBOX\""], ..two_folders() };
        let end = f.search("budget");
        assert_eq!(end.done, Some((2, 2, Some("1 folder couldn't be fully searched".into()))));
        let f = Fake { refuse: vec!["EXAMINE"], ..two_folders() };
        assert_eq!(f.search("budget").failed.as_deref(), Some("The server refused the search"));
    }

    #[test]
    fn a_lost_connection_is_opened_again() {
        let f = Fake { hang_up: Some("EXAMINE \"INBOX\""), ..two_folders() };
        let end = f.search("budget");
        assert_eq!(end.done.map(|d| d.0), Some(2));
        assert_eq!(f.commands().iter().filter(|c| c.starts_with("LOGIN")).count(), 2);
        let f = Fake { hang_up: Some("EXAMINE"), ..two_folders() };
        assert_eq!(f.search("budget").failed.as_deref(), Some("The connection to the server was lost"));
    }

    #[test]
    fn a_newer_search_ends_this_one() {
        let f = Fake { newer_at: Some("UID SEARCH"), ..two_folders() };
        let end = f.search("budget");
        assert!(end.found.is_empty() && end.done.is_none() && end.failed.is_none());
        assert!(f.commands().last().unwrap().starts_with("UID SEARCH"));
    }

    #[test]
    fn two_hundred_shown_all_counted() {
        // Ids in the opposite order of dates, as after moving old mail around.
        let many = |from: u32, tag: &str| (0..450).map(|i| mail(from + i, 1000 - i as i64, &format!("{tag}{i}"), "x")).collect::<Vec<_>>();
        let f = Fake { folders: vec![("", "INBOX", many(1, "a")), ("", "Old", many(1000, "b"))], ..Default::default() };
        let end = f.search("x");
        assert_eq!(end.done, Some((900, 200, None)));
        assert!(end.found.iter().all(|h| h.len() <= 200 && h.windows(2).all(|w| w[0].received >= w[1].received)));
        // The newest of both folders together: 100 days of each.
        let last = end.found.last().unwrap();
        assert_eq!(last.iter().filter(|h| h.mailbox == "Old").count(), 100);
        assert_eq!(last.iter().map(|h| h.uid).min(), Some(1));
    }

    #[test]
    fn accents_on_the_wire() {
        let f = two_folders();
        f.search("\u{e9}t\u{e9}");
        assert!(f.commands().contains(&"UID SEARCH CHARSET UTF-8 TEXT {5+}\r\n\u{e9}t\u{e9}".to_string()));
        // A server that knows only ASCII: the word is checked here.
        let f = Fake { refuse: vec!["CHARSET"], ..two_folders() };
        let end = f.search("r\u{e9}UNION");
        let (total, shown, note) = end.done.unwrap();
        assert_eq!((total, shown), (1, 1));
        assert!(note.unwrap().contains("accents"));
        assert_eq!(end.found.last().unwrap()[0].uid, 1);
        // Refused once, not asked again in the next folder.
        assert_eq!(f.commands().iter().filter(|c| c.contains("CHARSET")).count(), 2);
    }

    #[test]
    fn gmail_uses_its_own_search() {
        let gmail = Fake {
            caps: "X-GM-EXT-1 LITERAL-",
            folders: vec![("", "INBOX", vec![]), ("\\All", "[Gmail]/All Mail", vec![mail(3, 1, "a", "x")])],
            ..Default::default()
        };
        let end = gmail.search("from:rene budget");
        assert_eq!(end.found[0][0].kind, FolderKind::All);
        let c = gmail.commands();
        assert!(c.contains(&"UID SEARCH X-GM-RAW \"from:rene budget\"".to_string()));
        assert_eq!(c.iter().filter(|c| c.starts_with("EXAMINE")).count(), 1);
        let f = Fake { refuse: vec!["X-GM-RAW"], seen: Default::default(), ..gmail };
        assert_eq!(f.search("budget").done.map(|d| d.0), Some(1));
        assert!(f.commands().contains(&"UID SEARCH TEXT \"budget\"".to_string()));
    }

    #[test]
    fn opening_a_result() {
        let f = two_folders();
        let mut s = f.open().unwrap();
        let got = fetch_one(&mut s, "Envoy&AOk-s", 7, "me@x.y").ok().unwrap();
        assert_eq!((got.uid, got.subject.as_str(), got.body.as_str()), (7, "Re: Budget", "The body"));
        assert!(fetch_one(&mut s, "INBOX", 99, "me@x.y").is_err());
        f.only_reads();
    }
}
