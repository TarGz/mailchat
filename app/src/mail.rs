// Sample mail and the local (non-AI) sorting rule. See MECHANICS.md.
use crate::search::FolderKind;
use chrono::{DateTime, Duration, Local};
use serde::{Deserialize, Serialize};
use eframe::egui::Color32;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Bucket {
    Primary,
    Orders,
    Other,
}

impl Bucket {
    pub const ALL: [Bucket; 3] = [Bucket::Primary, Bucket::Orders, Bucket::Other];
    pub fn name(self) -> &'static str {
        match self {
            Bucket::Primary => "People",
            Bucket::Orders => "Orders",
            Bucket::Other => "Others",
        }
    }

    /// The server's word for it.
    pub fn key(self) -> &'static str {
        match self {
            Bucket::Primary => "people",
            Bucket::Orders => "orders",
            Bucket::Other => "others",
        }
    }

    pub fn from_key(k: &str) -> Option<Bucket> {
        Bucket::ALL.into_iter().find(|b| b.key() == k)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Folder {
    Inbox,
    Sent,
    Drafts,
    Archive,
    Spam,
    Trash,
}

#[derive(Clone)]
pub struct Account {
    pub alias: String,
    pub address: String,
    pub color: Color32,
}

#[derive(Clone)]
pub struct Msg {
    pub id: usize,
    pub account: usize,
    pub from_name: String,
    pub from_addr: String,
    pub to: String,
    pub subject: String,
    pub body: String,
    pub received: DateTime<Local>,
    pub unread: bool,
    pub starred: bool,
    /// Has List-Unsubscribe / Precedence: bulk headers.
    pub bulk: bool,
    pub folder: Folder,
    pub bucket: Bucket,
    pub snoozed_until: Option<DateTime<Local>>,
    pub attention: Option<&'static str>,
    pub tags: Vec<&'static str>,
    /// Server id for mail fetched over IMAP; None for sample and sent mail.
    pub uid: Option<u32>,
    /// The message exactly as the server sent it (IMAP mail only).
    pub raw: Option<std::sync::Arc<Vec<u8>>>,
    /// For server mail outside the Inbox (Sent): its folder there. "→..." while a move is on its way.
    pub server_box: Option<String>,
    /// Set when the message carries a calendar invitation.
    pub invite: Option<crate::invite::Invite>,
    /// Set for mail that only came from a search on the server. It is here to be read and
    /// answered, and is no part of the mailbox: every list, count, sync and cache leaves it out.
    pub found: Option<Found>,
}

/// Where a search found a message. Kept as it was even once the message has been moved.
#[derive(Clone, PartialEq, Debug)]
pub struct Found {
    /// The folder's name exactly as the server writes it.
    pub mailbox: String,
    pub uid: u32,
    pub kind: FolderKind,
}

impl Found {
    /// The folder it stands for here. Only mail that can be archived counts as Inbox: in
    /// Gmail's All Mail nothing tells an archived message from one that isn't.
    pub fn folder(&self) -> Folder {
        match self.kind {
            FolderKind::Inbox | FolderKind::Other => Folder::Inbox,
            FolderKind::Sent => Folder::Sent,
            FolderKind::Archive | FolderKind::All => Folder::Archive,
        }
    }
}

/// INBOX is the one folder name whose case doesn't count.
pub fn canonical_box(name: &str) -> &str {
    if name.eq_ignore_ascii_case("INBOX") { "INBOX" } else { name }
}

impl Msg {
    /// The server folder and the id there that a read, star or move change must go to. Ids mean
    /// nothing outside their folder. None when the change stays on this Mac: sample mail, Sent,
    /// mail already moved, or a move on its way.
    pub fn server_place(&self) -> Option<(&str, u32)> {
        let uid = self.uid?;
        match (&self.found, &self.server_box) {
            (Some(f), Some(b)) if *b == f.mailbox => Some((canonical_box(b), uid)),
            (None, None) => Some(("INBOX", uid)),
            _ => None,
        }
    }

    /// Found by a search, then archived, deleted or marked as spam.
    pub fn moved_away(&self) -> bool {
        self.found.as_ref().map_or(false, |f| self.folder != f.folder())
    }

    /// Found by a search and not downloaded yet: there is only its headers.
    pub fn headers_only(&self) -> bool {
        self.found.is_some() && self.raw.is_none()
    }
}

const ORDER_WORDS: [&str; 16] = [
    "order", "receipt", "invoice", "shipped", "delivery", "payment", "pickup", "booking", "renewal", "refund", "commande", "facture",
    "livraison", "colis", "billet", "reçu",
];
const BULK_SENDERS: [&str; 9] = ["noreply", "no-reply", "news", "newsletter", "notification", "info@", "marketing", "hello@", "contact@"];

/// The server's rule (server/src/push.rs, category), word for word: the category chosen for the
/// sender (Move to…) > order words > bulk mail (unsubscribe link, no-reply address) > People.
pub fn classify(m: &Msg, memories: &HashMap<String, Bucket>) -> Bucket {
    let addr = m.from_addr.to_lowercase();
    if let Some(b) = memories.get(&addr) {
        return *b;
    }
    let text = format!("{} {}", m.subject, m.from_addr).to_lowercase();
    if ORDER_WORDS.iter().any(|w| text.contains(w)) {
        return Bucket::Orders;
    }
    if m.bulk || BULK_SENDERS.iter().any(|b| addr.starts_with(b)) || addr.contains("noreply") {
        return Bucket::Other;
    }
    Bucket::Primary
}

pub fn sample_mail(now: DateTime<Local>) -> (Vec<Account>, Vec<Msg>) {
    let accounts = vec![
        Account { alias: "Personal".into(), address: "me@example.com".into(), color: Color32::from_rgb(0x2F, 0x6F, 0xEB) },
        Account { alias: "Work".into(), address: "me@work.example".into(), color: Color32::from_rgb(0xE0, 0x8A, 0x3A) },
    ];
    #[allow(clippy::type_complexity)]
    let raw: Vec<(usize, &str, &str, &str, &str, i64, bool, bool, Option<&'static str>, Vec<&'static str>)> = vec![
        (1, "Nora Lindqvist", "nora@work.example", "Q1 planning — draft agenda", "Hi,\n\nHere is the draft agenda for Thursday's planning session. Could you add the two items we discussed yesterday?\n\n1. Roadmap review\n2. Hiring\n3. Budget\n\nThanks,\nNora", 25, true, false, None, vec!["Work"]),
        (1, "Nora Lindqvist", "nora@work.example", "Re: Q1 planning — room booked", "Room 4B is booked from 10:00 to 12:00. Coffee will be there.", 70, true, false, None, vec!["Work"]),
        (0, "Sam Okafor", "sam.okafor@example.net", "Dinner on Saturday?", "Hey! We're thinking of trying the new place on the corner this Saturday around 8. Are you in?\n\nSam", 95, true, false, None, vec![]),
        (0, "Parcel Desk", "orders@parcel.example", "Your order #48213 has shipped", "Good news — your order is on its way.\n\nEstimated delivery: tomorrow before 18:00.\nTracking: 1Z 999 AA1 0123 4567 84", 130, true, false, Some("Out for delivery"), vec!["Orders"]),
        (0, "Weekly Digest", "news@digest.example", "This week: 7 stories worth your time", "A short selection of reads for the weekend.\n\nUnsubscribe at any time.", 180, true, true, None, vec!["Newsletters"]),
        (1, "Build Bot", "noreply@ci.example", "Nightly build passed", "All 412 tests passed in 6m 12s.", 240, false, true, None, vec!["Notices"]),
        (0, "Account Security", "security@id.example", "New sign-in on a Mac", "We noticed a new sign-in to your account from a Mac. If this was you, you can ignore this message.", 300, false, false, None, vec!["Security"]),
        (0, "Mia Rossi", "mia.rossi@example.org", "Photos from the trip", "Finally sorted the photos! I'll share the album tonight. The sunset ones came out great.", 360, false, false, None, vec![]),
        (0, "Cloud Storage", "billing@cloud.example", "Payment failed for your plan", "We couldn't charge your card for the monthly plan. Please update your payment method to keep your storage.", 60 * 26, true, false, Some("Payment failed"), vec!["Orders"]),
        (0, "Rail Travel", "tickets@rail.example", "Booking confirmed: Lyon → Paris", "Your seats are confirmed.\nDeparture Friday 08:12, coach 7, seats 41–42.", 60 * 30, false, false, Some("Departing soon"), vec!["Travel"]),
        (0, "Shop Deals", "promo@shop.example", "Up to 40% off this weekend only", "Our biggest sale of the season starts now.", 60 * 34, false, true, None, vec!["Promotions"]),
        (1, "Leo Martin", "leo@work.example", "Contract review", "Could you take a look at section 4 before Monday? I left comments in the margin.", 60 * 50, true, false, None, vec!["Work"]),
        (1, "Team Calendar", "calendar@work.example", "Invitation: Design sync (Wed 15:00)", "You have been invited to Design sync, Wednesday 15:00–15:30.", 60 * 52, false, false, None, vec!["Events"]),
        (0, "Grocery Box", "receipts@grocery.example", "Your receipt — 3 items", "Thanks for shopping with us. Total: 42.90", 60 * 75, false, false, None, vec!["Orders"]),
        (0, "Community Forum", "news@forum.example", "5 new replies in threads you follow", "See what people are saying.", 60 * 80, false, true, None, vec!["Notices"]),
        (0, "Jo Park", "jo.park@example.com", "Book recommendation", "You have to read the one I mentioned — I'll lend you my copy.", 60 * 100, false, false, None, vec![]),
    ];
    let mut msgs = Vec::new();
    for (i, (acc, name, addr, subject, body, minutes_ago, unread, bulk, attention, tags)) in raw.into_iter().enumerate() {
        let received = now - Duration::minutes(minutes_ago);
        msgs.push(Msg {
            id: i + 1,
            account: acc,
            from_name: name.into(),
            from_addr: addr.into(),
            to: accounts[acc].address.clone(),
            subject: subject.into(),
            body: body.into(),
            received,
            unread,
            starred: i == 2,
            bulk,
            folder: Folder::Inbox,
            bucket: Bucket::Primary,
            snoozed_until: None,
            attention,
            tags,
            uid: None,
            raw: None,
            server_box: None,
            invite: None,
            found: None,
        });
    }
    // One message already snoozed, one archived, one sent.
    let n = msgs.len();
    msgs.push(Msg {
        id: n + 1,
        account: 1,
        from_name: "Ana Silva".into(),
        from_addr: "ana@work.example".into(),
        to: accounts[1].address.clone(),
        subject: "Follow up on the vendor quote".into(),
        body: "Let's revisit this when the new numbers are in.".into(),
        received: now - Duration::days(3),
        unread: false,
        starred: false,
        bulk: false,
        folder: Folder::Inbox,
        bucket: Bucket::Primary,
        snoozed_until: Some(now + Duration::days(1)),
        attention: None,
        tags: vec!["Work"],
        uid: None,
            raw: None,
            server_box: None,
            invite: None,
            found: None,
    });
    msgs.push(Msg {
        id: n + 2,
        account: 0,
        from_name: "Me".into(),
        from_addr: accounts[0].address.clone(),
        to: "sam.okafor@example.net".into(),
        subject: "Re: Moving day".into(),
        body: "Happy to help, see you at 9!".into(),
        received: now - Duration::days(4),
        unread: false,
        starred: false,
        bulk: false,
        folder: Folder::Sent,
        bucket: Bucket::Primary,
        snoozed_until: None,
        attention: None,
        tags: vec![],
        uid: None,
            raw: None,
            server_box: None,
            invite: None,
            found: None,
    });
    (accounts, msgs)
}

/// `--test-mail`: the app runs on made-up mail named after where it shows up, and never
/// reads or writes the real settings, cache or keychain.
pub fn test_mail_mode() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::args().any(|a| a == "--test-mail"))
}

/// Mail for `--test-mail`: each subject says the tab it belongs to, read or unread, and a number.
pub fn test_mail(now: DateTime<Local>) -> (Vec<Account>, Vec<Msg>) {
    let (accounts, _) = sample_mail(now);
    let mut msgs = Vec::new();
    let mut add = |kind: &str, state: &str, n: usize, minutes_ago: i64, bulk: bool, folder: Folder, starred: bool, snoozed: bool| {
        let id = msgs.len() + 1;
        let unread = state == "unread";
        let addr = format!("{}{}{}@test.example", kind.to_lowercase(), state, n);
        msgs.push(Msg {
            id,
            account: id % 2,
            from_name: format!("{kind} sender {n}"),
            from_addr: addr,
            to: accounts[id % 2].address.clone(),
            subject: format!("{kind} {state} mail #{n}"),
            body: format!("This is test mail: {kind}, {state}, number {n}."),
            received: now - Duration::minutes(minutes_ago),
            unread,
            starred,
            bulk,
            folder,
            bucket: Bucket::Primary,
            snoozed_until: if snoozed { Some(now + Duration::days(1)) } else { None },
            attention: None,
            tags: vec![],
            uid: None,
            raw: None,
            server_box: None,
            invite: None,
            found: None,
        });
    };
    // Today: received in the last minutes, so it is today whatever the hour.
    for n in 1..=3 {
        add("Today", "unread", n, n as i64, false, Folder::Inbox, false, false);
    }
    for n in 1..=3 {
        add("Today", "read", n, 3 + n as i64, false, Folder::Inbox, false, false);
    }
    // Primary, Orders and Other: from earlier days, so they stay out of Today.
    // "Orders" puts the word order in the subject; Other is bulk mail.
    for (kind, bulk) in [("Primary", false), ("Orders", false), ("Other", true)] {
        for n in 1..=3 {
            add(kind, "unread", n, 60 * 24 * n as i64 + 60, bulk, Folder::Inbox, false, false);
        }
        for n in 1..=3 {
            add(kind, "read", n, 60 * 24 * (3 + n as i64) + 60, bulk, Folder::Inbox, false, false);
        }
    }
    for n in 1..=2 {
        add("Starred", if n == 1 { "unread" } else { "read" }, n, 60 * 24 * 2 + n as i64, false, Folder::Inbox, true, false);
        add("Snoozed", "read", n, 60 * 24 * 2 + n as i64, false, Folder::Inbox, false, true);
        add("Archive", "read", n, 60 * 24 * 8 + n as i64, false, Folder::Archive, false, false);
        add("Sent", "read", n, 60 * 24 * 8 + n as i64, false, Folder::Sent, false, false);
        add("Trash", "read", n, 60 * 24 * 9 + n as i64, false, Folder::Trash, false, false);
        add("Spam", "unread", n, 60 * 24 * 9 + n as i64, true, Folder::Spam, false, false);
    }
    (accounts, msgs)
}

/// The message as sent: the server's copy, or one written out for sample and sent mail.
pub fn source_of(m: &Msg) -> Vec<u8> {
    if let Some(r) = &m.raw {
        return r.as_ref().clone();
    }
    let mut out = String::new();
    out.push_str(&format!("From: {} <{}>\r\n", m.from_name, m.from_addr));
    out.push_str(&format!("To: {}\r\n", m.to));
    out.push_str(&format!("Subject: {}\r\n", m.subject));
    out.push_str(&format!("Date: {}\r\n", m.received.to_rfc2822()));
    out.push_str(&format!("Message-ID: <sample-{}@mail.local>\r\n", m.id));
    if m.bulk {
        out.push_str("List-Unsubscribe: <mailto:unsubscribe@example.com>\r\n");
    }
    out.push_str("MIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n");
    out.push_str(&m.body.replace('\n', "\r\n"));
    out.push_str("\r\n");
    out.into_bytes()
}

/// A run of text in a message, and where it leads when it is a link.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub text: String,
    pub url: Option<String>,
    /// The address stood alone, so the text is one we made up from it.
    made_up: bool,
}

impl Span {
    fn plain(t: &str) -> Self {
        Span { text: t.into(), url: None, made_up: false }
    }
}

/// The text of a message for storing. Same as the parser's, except that a mail with only an
/// HTML version keeps its links, written [label](address): the parser drops them.
pub fn body_of(msg: &mail_parser::Message) -> String {
    let text = match msg.text_part(0).map(|p| &p.body) {
        Some(mail_parser::PartType::Html(h)) => mail_parser::decoders::html::html_to_text(&label_links(h)),
        _ => msg.body_text(0).map(|b| b.to_string()).unwrap_or_default(),
    };
    text.trim().to_string()
}

/// Write each <a href="U">label</a> as <a>[label](U)</a>. Links around a picture have no label
/// and stay as they are.
fn label_links(html: &str) -> String {
    // ASCII lowering keeps every byte offset.
    let low = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len() + html.len() / 4);
    let mut done = 0;
    let mut from = 0;
    while let Some(a) = low[from..].find("<a").map(|i| i + from) {
        from = a + 2;
        if !low[from..].starts_with(|c: char| c.is_ascii_whitespace()) {
            continue;
        }
        let Some(open_end) = low[from..].find('>').map(|i| i + from + 1) else { break };
        let Some(close) = low[open_end..].find("</a").map(|i| i + open_end) else { break };
        let Some(url) = href(&html[a..open_end], &low[a..open_end]) else { continue };
        // First and last visible characters of the label.
        let (mut first, mut last, mut in_tag) = (None, 0, false);
        for (i, c) in html[open_end..close].char_indices() {
            match c {
                '<' => in_tag = true,
                '>' if in_tag => in_tag = false,
                c if !in_tag && !c.is_whitespace() => {
                    first.get_or_insert(open_end + i);
                    last = open_end + i + c.len_utf8();
                }
                _ => {}
            }
        }
        let Some(first) = first else { continue };
        out.push_str(&html[done..first]);
        out.push('[');
        out.push_str(&html[first..last]);
        out.push_str(&format!("]({url})"));
        done = last;
        from = close;
    }
    out.push_str(&html[done..]);
    out
}

/// The web address in an opening <a> tag.
fn href<'a>(tag: &'a str, low: &str) -> Option<&'a str> {
    let at = low.find("href")? + 4;
    let eq = at + low[at..].find('=')? + 1;
    let v = tag[eq..].trim_start();
    let v = match v.chars().next()? {
        q @ ('"' | '\'') => v[1..].split(q).next()?,
        _ => v.split(|c: char| c.is_whitespace() || c == '>').next()?,
    }
    .trim();
    let web = low.contains("http") && v.get(..4).map_or(false, |h| h.eq_ignore_ascii_case("http"));
    (web && !v.contains(|c: char| c.is_whitespace() || c == '(' || c == ')')).then_some(v)
}

/// What to show for an address that has no label: its site, without the tracking tail.
fn site(url: &str) -> String {
    let host = url.split("://").nth(1).unwrap_or(url).split(['/', '?', '#']).next().unwrap_or(url);
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

fn is_image(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    [".jpg", ".jpeg", ".png", ".gif", ".webp", ".svg"].iter().any(|e| path.ends_with(e))
}

/// Where the '[' matching a "](" at the end of `s` is.
fn label_start(s: &str) -> Option<usize> {
    let mut depth = 0;
    for (i, c) in s.char_indices().rev() {
        match c {
            ']' => depth += 1,
            '[' if depth == 0 => return Some(i),
            '[' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// The message's text with its links put back where they belong. Three ways of writing one:
/// [label](address), label (address) or <address>, and an address on its own. Nobody reads a
/// URL, so the address itself never shows: the label carries it, or failing that the site.
fn spans(body: &str) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut rest = body;
    let mut pending = String::new();
    while let Some(at) = rest.find("http") {
        let (before, from) = rest.split_at(at);
        pending.push_str(before);
        let end = from.find(|c: char| c.is_whitespace() || matches!(c, ')' | '>' | ']' | '"')).unwrap_or(from.len());
        let (mut url, mut after) = from.split_at(end);
        if url.len() < 12 || !(url.starts_with("http://") || url.starts_with("https://")) {
            pending.push_str(url);
            rest = after;
            continue;
        }
        let link = |text: &str, made_up| Span { text: text.into(), url: Some(url.to_string()), made_up };
        if pending.ends_with(['(', '<', '[']) {
            pending.pop();
            after = after.strip_prefix([')', '>', ']']).unwrap_or(after);
            let labelled = pending.ends_with(']').then(|| label_start(&pending[..pending.len() - 1])).flatten();
            if let Some(i) = labelled {
                let label = pending[i + 1..pending.len() - 1].split_whitespace().collect::<Vec<_>>().join(" ");
                out.push(Span::plain(&pending[..i]));
                out.push(link(&label, false));
            } else {
                // The words before the bracket are the label, when they are short enough to be one.
                let line = pending.rfind('\n').map_or(0, |i| i + 1);
                let label = pending[line..].trim();
                if is_image(url) {
                    out.push(Span::plain(&pending));
                } else if label.chars().any(|c| c.is_alphanumeric()) && label.chars().count() <= 60 {
                    let start = line + (pending[line..].len() - pending[line..].trim_start().len());
                    out.push(Span::plain(&pending[..start]));
                    out.push(link(label, false));
                } else {
                    out.push(Span::plain(&pending));
                    out.push(link(&site(url), true));
                }
            }
        } else {
            // On its own in a sentence: the punctuation that follows is not part of it.
            let kept = url.trim_end_matches(['.', ',', ';', ':', '!', '?']).len();
            after = &from[kept..];
            url = &url[..kept];
            out.push(Span::plain(&pending));
            out.push(Span { text: site(url), url: Some(url.to_string()), made_up: true });
        }
        pending.clear();
        rest = after;
    }
    pending.push_str(rest);
    out.push(Span::plain(&pending));
    out.retain(|s| !s.text.is_empty());
    out
}

/// The message line by line, links included, without what the link plumbing leaves behind:
/// a label with nothing after it, and runs of blank lines.
pub fn lines(body: &str) -> Vec<Vec<Span>> {
    let mut all: Vec<Vec<Span>> = vec![vec![]];
    for s in spans(body) {
        if s.url.is_some() {
            all.last_mut().unwrap().push(s);
            continue;
        }
        for (i, part) in s.text.split('\n').enumerate() {
            if i > 0 {
                all.push(vec![]);
            }
            let part = part.trim_end_matches('\r');
            if !part.is_empty() {
                all.last_mut().unwrap().push(Span::plain(part));
            }
        }
    }
    let blank = |l: &Vec<Span>| l.iter().all(|s| s.text.trim().is_empty());
    let mut kept: Vec<Vec<Span>> = Vec::new();
    for mut line in all {
        if line.iter().all(|s| s.url.is_none()) {
            let t: String = line.iter().map(|s| s.text.as_str()).collect();
            let t = t.trim();
            if t.ends_with(':') && t.len() < 30 && !t.contains(' ') {
                continue;
            }
        }
        if blank(&line) {
            if kept.last().map_or(true, blank) {
                continue;
            }
            line.clear();
        }
        kept.push(line);
    }
    while kept.last().map_or(false, blank) {
        kept.pop();
    }
    kept
}

/// The same as plain text, for previews and quotes: labels stay, bare addresses go.
pub fn readable(body: &str) -> String {
    lines(body)
        .iter()
        .map(|l| l.iter().filter(|s| !s.made_up).map(|s| s.text.as_str()).collect::<String>().trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(body: &str) -> Vec<(String, String)> {
        lines(body).into_iter().flatten().filter_map(|s| s.url.clone().map(|u| (s.text, u))).collect()
    }

    #[test]
    fn links_keep_their_label() {
        let u = "https://example.com/a?b=1&c=2";
        assert_eq!(links(&format!("Hello [read this]({u}) now")), [("read this".into(), u.into())]);
        assert_eq!(links(&format!("Intro\nRead more ({u})")), [("Read more".into(), u.into())]);
        assert_eq!(links(&format!("See {u}.")), [("example.com".into(), u.into())]);
        assert_eq!(links("View image: (https://example.com/a.jpg?t=1)"), []);
        assert_eq!(readable(&format!("Hello [read this]({u}) now")), "Hello read this now");
    }

    #[test]
    fn html_only_mail_keeps_its_links() {
        let raw = "From: a@b.c\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<p>\u{c9}t\u{e9} <a class=x href=\"https://example.com/a?b=1&amp;c=2\"><b>read this</b></a> now</p><a href='https://example.com/i'><img src=x></a>";
        let msg = mail_parser::MessageParser::default().parse(raw.as_bytes()).unwrap();
        assert_eq!(links(&body_of(&msg)), [("read this".into(), "https://example.com/a?b=1&c=2".into())]);
        let page = crate::webview::page(&msg).unwrap();
        assert!(page.contains("<b>read this</b>"));
    }
}
