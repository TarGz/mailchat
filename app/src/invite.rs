// Calendar invitations: reading the text/calendar part of a message, and writing the reply.
//
// Hand-rolled rather than through an iCalendar crate: eight properties are read and the
// reply is a fixed template, so the format's real difficulties here are line folding and
// the three shapes a date can take. A crate would not remove those and would add an API.
//
// The reply is where the care goes. Four things decide whether the organiser's server
// records your answer or creates a stray second event:
//   UID and SEQUENCE copied exactly from the request;
//   DTSTAMP fresh, not the one from the invitation (Gmail drops the reply otherwise);
//   one ATTENDEE line, yours, with the chosen PARTSTAT;
//   ORGANIZER copied verbatim.
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Method {
    Request,
    Cancel,
    Reply,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Part {
    Accepted,
    Tentative,
    Declined,
    NeedsAction,
}

impl Part {
    pub fn ical(self) -> &'static str {
        match self {
            Part::Accepted => "ACCEPTED",
            Part::Tentative => "TENTATIVE",
            Part::Declined => "DECLINED",
            Part::NeedsAction => "NEEDS-ACTION",
        }
    }
    pub fn verb(self) -> &'static str {
        match self {
            Part::Accepted => "Accepted",
            Part::Tentative => "Tentative",
            Part::Declined => "Declined",
            Part::NeedsAction => "",
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Invite {
    pub method: Method,
    pub uid: String,
    pub sequence: i64,
    pub summary: String,
    pub location: String,
    pub organizer: String,
    pub organizer_name: String,
    pub attendees: Vec<String>,
    pub start: Option<DateTime<Local>>,
    pub end: Option<DateTime<Local>>,
    pub all_day: bool,
    /// Where we stand on it, as the invitation itself records it.
    pub partstat: Part,
}

impl Invite {
    /// "Tuesday 10 December, 14:00 – 15:00", or the date alone for an all-day event.
    pub fn when(&self) -> String {
        let Some(s) = self.start else { return "Date unknown".into() };
        if self.all_day {
            return s.format("%A %-d %B").to_string();
        }
        match self.end {
            Some(e) if e.date_naive() == s.date_naive() => {
                format!("{} – {}", s.format("%A %-d %B, %H:%M"), e.format("%H:%M"))
            }
            Some(e) => format!("{} – {}", s.format("%A %-d %B, %H:%M"), e.format("%A %-d %B, %H:%M")),
            None => s.format("%A %-d %B, %H:%M").to_string(),
        }
    }
}

// ── reading ─────────────────────────────────────────────────────────────
/// Undo RFC 5545 folding: a line split across several is continued by one leading space.
fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.replace("\r\n", "\n").split('\n') {
        if (raw.starts_with(' ') || raw.starts_with('\t')) && !out.is_empty() {
            let last = out.last_mut().unwrap();
            last.push_str(&raw[1..]);
        } else {
            out.push(raw.to_string());
        }
    }
    out
}

fn unescape(v: &str) -> String {
    v.replace("\\n", "\n").replace("\\,", ",").replace("\\;", ";").replace("\\\\", "\\")
}

/// Split "DTSTART;TZID=Europe/Paris:20261210T150000" into name, params, value.
fn split_line(line: &str) -> Option<(String, Vec<(String, String)>, String)> {
    let colon = {
        // A colon inside a quoted parameter value does not end the name part.
        let (mut quoted, mut at) = (false, None);
        for (i, c) in line.char_indices() {
            match c {
                '"' => quoted = !quoted,
                ':' if !quoted => {
                    at = Some(i);
                    break;
                }
                _ => {}
            }
        }
        at?
    };
    let (head, value) = line.split_at(colon);
    let mut bits = head.split(';');
    let name = bits.next()?.to_ascii_uppercase();
    let params = bits
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.to_ascii_uppercase(), v.trim_matches('"').to_string()))
        .collect();
    Some((name, params, value[1..].to_string()))
}

fn param<'a>(params: &'a [(String, String)], key: &str) -> Option<&'a str> {
    params.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// The three shapes a date takes: UTC with a Z, a wall time in a named zone, a bare date.
fn parse_dt(params: &[(String, String)], value: &str) -> (Option<DateTime<Local>>, bool) {
    if param(params, "VALUE") == Some("DATE") || value.len() == 8 {
        if let Ok(d) = NaiveDate::parse_from_str(value, "%Y%m%d") {
            let dt = d.and_hms_opt(0, 0, 0).unwrap();
            return (Local.from_local_datetime(&dt).single(), true);
        }
        return (None, true);
    }
    if let Some(stripped) = value.strip_suffix('Z') {
        if let Ok(n) = NaiveDateTime::parse_from_str(stripped, "%Y%m%dT%H%M%S") {
            return (Some(Utc.from_utc_datetime(&n).with_timezone(&Local)), false);
        }
        return (None, false);
    }
    let Ok(n) = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S") else { return (None, false) };
    // A named zone has to be resolved, or an event written in another country shows at the
    // wrong hour. Without TZID the time is floating and means local time by definition.
    if let Some(tz) = param(params, "TZID").and_then(|t| t.parse::<chrono_tz::Tz>().ok()) {
        if let Some(dt) = tz.from_local_datetime(&n).single() {
            return (Some(dt.with_timezone(&Local)), false);
        }
    }
    (Local.from_local_datetime(&n).single(), false)
}

fn addr(value: &str) -> String {
    value.trim().trim_start_matches("mailto:").trim_start_matches("MAILTO:").to_lowercase()
}

/// Read the first VEVENT of an iCalendar document. `own` is the address of the account the
/// mail arrived on, used to find which ATTENDEE line is ours.
pub fn parse(text: &str, own: &str) -> Option<Invite> {
    let lines = unfold(text);
    let mut inv = Invite {
        method: Method::Other,
        uid: String::new(),
        sequence: 0,
        summary: String::new(),
        location: String::new(),
        organizer: String::new(),
        organizer_name: String::new(),
        attendees: vec![],
        start: None,
        end: None,
        all_day: false,
        partstat: Part::NeedsAction,
    };
    let mut in_event = false;
    let own = own.to_lowercase();
    for line in &lines {
        let Some((name, params, value)) = split_line(line) else { continue };
        match name.as_str() {
            "METHOD" => {
                inv.method = match value.trim().to_ascii_uppercase().as_str() {
                    "REQUEST" => Method::Request,
                    "CANCEL" => Method::Cancel,
                    "REPLY" => Method::Reply,
                    _ => Method::Other,
                }
            }
            "BEGIN" if value.trim().eq_ignore_ascii_case("VEVENT") => in_event = true,
            "END" if value.trim().eq_ignore_ascii_case("VEVENT") => break,
            _ if !in_event => {}
            "UID" => inv.uid = value.trim().to_string(),
            "SEQUENCE" => inv.sequence = value.trim().parse().unwrap_or(0),
            "SUMMARY" => inv.summary = unescape(value.trim()),
            "LOCATION" => inv.location = unescape(value.trim()),
            "ORGANIZER" => {
                inv.organizer = addr(&value);
                inv.organizer_name = param(&params, "CN").map(unescape).unwrap_or_default();
            }
            "ATTENDEE" => {
                let a = addr(&value);
                if a == own {
                    inv.partstat = match param(&params, "PARTSTAT").unwrap_or("") {
                        "ACCEPTED" => Part::Accepted,
                        "TENTATIVE" => Part::Tentative,
                        "DECLINED" => Part::Declined,
                        _ => Part::NeedsAction,
                    };
                }
                let shown = param(&params, "CN").map(unescape).filter(|c| !c.is_empty()).unwrap_or_else(|| a.clone());
                inv.attendees.push(shown);
            }
            "DTSTART" => {
                let (dt, all_day) = parse_dt(&params, value.trim());
                inv.start = dt;
                inv.all_day = all_day;
            }
            "DTEND" => inv.end = parse_dt(&params, value.trim()).0,
            _ => {}
        }
    }
    if inv.uid.is_empty() || !matches!(inv.method, Method::Request | Method::Cancel) {
        return None;
    }
    if inv.summary.is_empty() {
        inv.summary = "(no title)".into();
    }
    Some(inv)
}

// ── writing the reply ───────────────────────────────────────────────────
fn esc(v: &str) -> String {
    v.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\n', "\\n")
}

/// The iMIP REPLY body. One attendee: us.
pub fn reply_ics(inv: &Invite, me: &str, my_name: &str, part: Part) -> String {
    let stamp = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let cn = if my_name.is_empty() { String::new() } else { format!(";CN={}", esc(my_name)) };
    let organizer = if inv.organizer.is_empty() { String::new() } else { format!("ORGANIZER:mailto:{}\r\n", inv.organizer) };
    let start = inv
        .start
        .map(|s| format!("DTSTART:{}\r\n", s.with_timezone(&Utc).format("%Y%m%dT%H%M%SZ")))
        .unwrap_or_default();
    format!(
        "BEGIN:VCALENDAR\r\n\
         VERSION:2.0\r\n\
         PRODID:-//MailChat//EN\r\n\
         METHOD:REPLY\r\n\
         BEGIN:VEVENT\r\n\
         UID:{uid}\r\n\
         SEQUENCE:{seq}\r\n\
         DTSTAMP:{stamp}\r\n\
         {start}{organizer}\
         ATTENDEE{cn};PARTSTAT={part}:mailto:{me}\r\n\
         SUMMARY:{summary}\r\n\
         END:VEVENT\r\n\
         END:VCALENDAR\r\n",
        uid = inv.uid,
        seq = inv.sequence,
        stamp = stamp,
        start = start,
        organizer = organizer,
        cn = cn,
        part = part.ical(),
        me = me,
        summary = esc(&inv.summary),
    )
}
