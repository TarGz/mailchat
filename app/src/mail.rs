// Sample mail and the local (non-AI) sorting rule. See MECHANICS.md.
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
            Bucket::Primary => "Primary",
            Bucket::Orders => "Orders",
            Bucket::Other => "Other",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Folder {
    Inbox,
    Sent,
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
}

const ORDER_WORDS: [&str; 10] = [
    "order", "receipt", "invoice", "shipped", "delivery", "payment", "pickup", "booking", "renewal", "refund",
];

/// Estimated local rule: learned sender memory > order words > bulk headers / no-reply > Primary.
pub fn classify(m: &Msg, memories: &HashMap<String, Bucket>) -> Bucket {
    if let Some(b) = memories.get(&m.from_addr) {
        return *b;
    }
    let text = format!("{} {}", m.subject, m.from_addr).to_lowercase();
    if ORDER_WORDS.iter().any(|w| text.contains(w)) {
        return Bucket::Orders;
    }
    let addr = m.from_addr.to_lowercase();
    if m.bulk || addr.starts_with("noreply") || addr.starts_with("no-reply") || addr.starts_with("news") {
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
    });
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

/// Strip the link plumbing out of the text rendition of an HTML mail.
///
/// A newsletter has no real plain-text part, so the parser builds one, and every link comes
/// out in full: tracking parameters, campaign ids, a CDN path three lines long. Nobody reads
/// a URL. The anchor text stays, the address goes; the Original view still has everything.
pub fn readable(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(at) = rest.find("http") {
        // Only a URL that stands on its own or sits in brackets is plumbing. One written
        // inside a sentence is part of what the sender wrote.
        let (before, from) = rest.split_at(at);
        let end = from.find(|c: char| c.is_whitespace() || c == ')' || c == '>').unwrap_or(from.len());
        let (url, after) = from.split_at(end);
        let bracketed = before.ends_with('(') || before.ends_with('<') || before.ends_with('[');
        if url.len() < 12 || !url.starts_with("http") {
            out.push_str(before);
            out.push_str(url);
            rest = after;
            continue;
        }
        if bracketed {
            // Drop the opening bracket too, and the closing one just after.
            out.push_str(&before[..before.len() - 1]);
            rest = after.strip_prefix(')').or_else(|| after.strip_prefix('>')).or_else(|| after.strip_prefix(']')).unwrap_or(after);
        } else {
            out.push_str(before);
            rest = after;
        }
    }
    out.push_str(rest);

    // What is left behind: a label with nothing after it, and runs of blank lines.
    let mut lines: Vec<&str> = Vec::new();
    for line in out.lines() {
        let t = line.trim_end();
        let bare = t.trim();
        if bare.ends_with(':') && bare.len() < 30 && !bare.contains(' ') {
            continue;
        }
        if bare.is_empty() && lines.last().map_or(true, |l: &&str| l.trim().is_empty()) {
            continue;
        }
        lines.push(t);
    }
    lines.join("\n").trim().to_string()
}
