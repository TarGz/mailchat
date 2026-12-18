// Invitations: the event of a mail's text/calendar part (iMIP, METHOD:REQUEST), and the
// answer that goes back to the organizer (METHOD:REPLY) when the person accepts, maybe
// comes, or declines. RFC 5545 (iCalendar) and RFC 6047 (iMIP).
use chrono::{NaiveDate, NaiveDateTime, TimeZone};

/// The event of an invitation, and what the answer needs to repeat.
#[derive(Debug, Default)]
pub struct Event {
    pub method: String,
    pub summary: String,
    pub start: Option<i64>,
    pub end: Option<i64>,
    pub all_day: bool,
    pub location: String,
    pub organizer: String,
    pub uid: String,
    pub sequence: i64,
    /// The original lines, unfolded, repeated as they were in the answer.
    dtstart: Option<String>,
    dtend: Option<String>,
    recurrence_id: Option<String>,
    organizer_line: Option<String>,
    timezones: Vec<String>,
}

/// Lines of the calendar with their folding undone (a line starting with a space or tab
/// goes on the one before).
fn unfold(ics: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in ics.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if (line.starts_with(' ') || line.starts_with('\t')) && !out.is_empty() {
            out.last_mut().unwrap().push_str(&line[1..]);
        } else if !line.is_empty() {
            out.push(line.to_string());
        }
    }
    out
}

/// "NAME;P1=a;P2="b:c":value" → ("NAME", [("P1","a"),("P2","b:c")], "value"). The value
/// starts at the first colon outside quotes.
fn split(line: &str) -> (String, Vec<(String, String)>, String) {
    let mut quoted = false;
    let mut cut = line.len();
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ':' if !quoted => {
                cut = i;
                break;
            }
            _ => {}
        }
    }
    let head = &line[..cut];
    let value = line.get(cut + 1..).unwrap_or("").to_string();
    let mut parts = head.split(';');
    let name = parts.next().unwrap_or("").to_uppercase();
    let params = parts
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.to_uppercase(), v.trim_matches('"').to_string()))
        .collect();
    (name, params, value)
}

fn unescape(v: &str) -> String {
    let mut out = String::new();
    let mut it = v.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') | Some('N') => out.push('\n'),
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

/// A time zone name as the calendar gives it: IANA names, Mozilla's prefixed ones, and the
/// usual Windows (Outlook) names. None: unknown, then the time is read as UTC.
fn zone(tzid: &str) -> Option<chrono_tz::Tz> {
    let windows = match tzid {
        "Romance Standard Time" => "Europe/Paris",
        "W. Europe Standard Time" => "Europe/Berlin",
        "Central Europe Standard Time" => "Europe/Budapest",
        "GMT Standard Time" => "Europe/London",
        "Eastern Standard Time" => "America/New_York",
        "Central Standard Time" => "America/Chicago",
        "Mountain Standard Time" => "America/Denver",
        "Pacific Standard Time" => "America/Los_Angeles",
        "UTC" | "Coordinated Universal Time" => "UTC",
        other => other,
    };
    if let Ok(z) = windows.parse() {
        return Some(z);
    }
    // "/mozilla.org/20050126_1/Europe/Paris" and the like: the last two parts.
    let parts: Vec<&str> = tzid.trim_matches('/').split('/').collect();
    (parts.len() >= 2).then(|| parts[parts.len() - 2..].join("/")).and_then(|n| n.parse().ok())
}

/// A DTSTART/DTEND value in unix seconds, and whether it is a whole day.
fn time(params: &[(String, String)], value: &str) -> Option<(i64, bool)> {
    let v = value.trim();
    if v.len() == 8 {
        let d = NaiveDate::parse_from_str(v, "%Y%m%d").ok()?;
        return Some((d.and_hms_opt(0, 0, 0)?.and_utc().timestamp(), true));
    }
    if let Some(u) = v.strip_suffix('Z') {
        return Some((NaiveDateTime::parse_from_str(u, "%Y%m%dT%H%M%S").ok()?.and_utc().timestamp(), false));
    }
    let local = NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S").ok()?;
    let tz = params.iter().find(|(k, _)| k == "TZID").and_then(|(_, z)| zone(z));
    Some(match tz {
        Some(z) => (z.from_local_datetime(&local).earliest()?.timestamp(), false),
        None => (local.and_utc().timestamp(), false),
    })
}

/// "P1D", "PT1H30M", "-PT15M", "P2W" in seconds.
fn duration(v: &str) -> Option<i64> {
    let (sign, v) = match v.strip_prefix('-') {
        Some(r) => (-1, r),
        None => (1, v.strip_prefix('+').unwrap_or(v)),
    };
    let v = v.strip_prefix('P')?;
    let mut total = 0i64;
    let mut n = String::new();
    for c in v.chars() {
        match c {
            '0'..='9' => n.push(c),
            'T' => {}
            u => {
                let k: i64 = n.parse().ok()?;
                n.clear();
                total += k * match u {
                    'W' => 604800,
                    'D' => 86400,
                    'H' => 3600,
                    'M' => 60,
                    'S' => 1,
                    _ => return None,
                };
            }
        }
    }
    Some(sign * total)
}

/// The first event of a calendar, with the calendar's METHOD. None: no event in it.
pub fn parse(ics: &str) -> Option<Event> {
    let mut ev = Event::default();
    let mut in_event = false;
    let mut seen_event = false;
    // Inside the event, components of its own (an alarm): their lines are not the event's.
    let mut nested = 0usize;
    let mut in_tz = false;
    let mut duration_s = None;
    for line in unfold(ics) {
        let (name, params, value) = split(&line);
        if in_tz {
            ev.timezones.push(line.clone());
            if name == "END" && value.eq_ignore_ascii_case("VTIMEZONE") {
                in_tz = false;
            }
            continue;
        }
        if !in_event {
            match name.as_str() {
                "BEGIN" if value.eq_ignore_ascii_case("VTIMEZONE") => {
                    in_tz = true;
                    ev.timezones.push(line.clone());
                }
                "BEGIN" if value.eq_ignore_ascii_case("VEVENT") && !seen_event => {
                    in_event = true;
                    seen_event = true;
                }
                "METHOD" => ev.method = value.trim().to_uppercase(),
                _ => {}
            }
            continue;
        }
        match name.as_str() {
            "BEGIN" => nested += 1,
            "END" if nested > 0 => nested -= 1,
            "END" => in_event = false,
            _ if nested > 0 => {}
            "SUMMARY" => ev.summary = unescape(&value),
            "LOCATION" => ev.location = unescape(&value),
            "UID" => ev.uid = value.clone(),
            "SEQUENCE" => ev.sequence = value.trim().parse().unwrap_or(0),
            "ORGANIZER" => {
                let v = value.trim();
                ev.organizer = v.get(..7).filter(|p| p.eq_ignore_ascii_case("mailto:")).map(|_| &v[7..]).unwrap_or(v).to_lowercase();
                ev.organizer_line = Some(line.clone());
            }
            "DTSTART" => {
                if let Some((t, day)) = time(&params, &value) {
                    ev.start = Some(t);
                    ev.all_day = day;
                }
                ev.dtstart = Some(line.clone());
            }
            "DTEND" => {
                ev.end = time(&params, &value).map(|(t, _)| t);
                ev.dtend = Some(line.clone());
            }
            "DURATION" => duration_s = duration(value.trim()),
            "RECURRENCE-ID" => ev.recurrence_id = Some(line.clone()),
            _ => {}
        }
    }
    if !seen_event {
        return None;
    }
    if ev.end.is_none() {
        ev.end = ev.start.zip(duration_s).map(|(s, d)| s + d);
    }
    Some(ev)
}

#[derive(Clone, Copy)]
pub enum Answer {
    Accept,
    Tentative,
    Decline,
}

impl Answer {
    pub fn parse(s: &str) -> Option<Answer> {
        Some(match s {
            "accept" => Answer::Accept,
            "tentative" => Answer::Tentative,
            "decline" => Answer::Decline,
            _ => return None,
        })
    }

    fn partstat(self) -> &'static str {
        match self {
            Answer::Accept => "ACCEPTED",
            Answer::Tentative => "TENTATIVE",
            Answer::Decline => "DECLINED",
        }
    }

    /// The word the subject of the answer starts with, as calendar apps write it.
    pub fn word(self) -> &'static str {
        match self {
            Answer::Accept => "Accepted",
            Answer::Tentative => "Tentative",
            Answer::Decline => "Declined",
        }
    }
}

/// A content line folded at 75 octets, with CRLF (RFC 5545 3.1).
fn fold(line: &str, out: &mut String) {
    let mut width = 0;
    for c in line.chars() {
        let n = c.len_utf8();
        if width + n > 75 {
            out.push_str("\r\n ");
            width = 1;
        }
        out.push(c);
        width += n;
    }
    out.push_str("\r\n");
}

fn escape(v: &str) -> String {
    v.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\n', "\\n")
}

/// The answer to the organizer: same UID, SEQUENCE, DTSTART (and its time zone), with this
/// attendee's PARTSTAT. `now` is unix seconds, for DTSTAMP.
pub fn reply(ev: &Event, attendee: &str, answer: Answer, now: i64) -> String {
    let stamp = chrono::Utc.timestamp_opt(now, 0).single().unwrap_or_default().format("%Y%m%dT%H%M%SZ").to_string();
    let mut lines: Vec<String> = vec!["BEGIN:VCALENDAR".into(), "PRODID:-//Lofimail//EN".into(), "VERSION:2.0".into(), "METHOD:REPLY".into()];
    lines.extend(ev.timezones.iter().cloned());
    lines.push("BEGIN:VEVENT".into());
    lines.push(format!("UID:{}", ev.uid));
    lines.push(format!("SEQUENCE:{}", ev.sequence));
    lines.push(format!("DTSTAMP:{stamp}"));
    lines.extend(ev.dtstart.iter().cloned());
    lines.extend(ev.dtend.iter().cloned());
    lines.extend(ev.recurrence_id.iter().cloned());
    lines.push(ev.organizer_line.clone().unwrap_or_else(|| format!("ORGANIZER:mailto:{}", ev.organizer)));
    lines.push(format!("ATTENDEE;PARTSTAT={}:mailto:{}", answer.partstat(), attendee));
    if !ev.summary.is_empty() {
        lines.push(format!("SUMMARY:{}", escape(&ev.summary)));
    }
    lines.push("END:VEVENT".into());
    lines.push("END:VCALENDAR".into());
    let mut out = String::new();
    for l in &lines {
        fold(l, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const INVITE: &str = "BEGIN:VCALENDAR\r\nMETHOD:REQUEST\r\nPRODID:x\r\nBEGIN:VTIMEZONE\r\nTZID:Europe/Paris\r\nBEGIN:STANDARD\r\nDTSTART:19701025T030000\r\nTZOFFSETTO:+0100\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\nBEGIN:VEVENT\r\nUID:abc-123@example.com\r\nSEQUENCE:2\r\nSUMMARY:Point projet\\, semaine 51\r\nLOCATION:Salle 4\r\nORGANIZER;CN=\"Doe, Ann\":mailto:Ann@Example.com\r\nATTENDEE;PARTSTAT=NEEDS-ACTION:mailto:me@example.com\r\nDTSTART;TZID=Europe/Paris:20261218T100000\r\nDURATION:PT1H30M\r\nDESCRIPTION:A very long description that goes on and on and on, folded over\r\n  two lines.\r\nBEGIN:VALARM\r\nTRIGGER:-PT15M\r\nDESCRIPTION:Reminder\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    #[test]
    fn reads_an_invitation() {
        let ev = parse(INVITE).unwrap();
        assert_eq!(ev.method, "REQUEST");
        assert_eq!(ev.summary, "Point projet, semaine 51");
        assert_eq!(ev.location, "Salle 4");
        assert_eq!(ev.organizer, "ann@example.com");
        assert_eq!(ev.uid, "abc-123@example.com");
        assert_eq!(ev.sequence, 2);
        // 10:00 in Paris in winter is 09:00 UTC.
        assert_eq!(ev.start, Some(1797584400));
        assert_eq!(ev.end, Some(1797584400 + 5400));
        assert!(!ev.all_day);
        // The time zone's own DTSTART is not the event's.
        assert_eq!(ev.dtstart.as_deref(), Some("DTSTART;TZID=Europe/Paris:20261218T100000"));
    }

    #[test]
    fn times() {
        assert_eq!(time(&[], "20261218T090000Z"), Some((1797584400, false)));
        assert_eq!(time(&[], "20261218"), Some((1797552000, true)));
        let win = vec![("TZID".to_string(), "Romance Standard Time".to_string())];
        assert_eq!(time(&win, "20261218T100000"), Some((1797584400, false)));
        assert_eq!(duration("P1D"), Some(86400));
        assert_eq!(duration("-PT15M"), Some(-900));
    }

    #[test]
    fn answers_the_organizer() {
        let ev = parse(INVITE).unwrap();
        let r = reply(&ev, "me@example.com", Answer::Tentative, 1797500000);
        assert!(r.contains("METHOD:REPLY\r\n"));
        assert!(r.contains("UID:abc-123@example.com\r\n"));
        assert!(r.contains("SEQUENCE:2\r\n"));
        assert!(r.contains("DTSTART;TZID=Europe/Paris:20261218T100000\r\n"));
        assert!(r.contains("BEGIN:VTIMEZONE\r\nTZID:Europe/Paris\r\n"));
        assert!(r.contains("ATTENDEE;PARTSTAT=TENTATIVE:mailto:me@example.com\r\n"));
        assert!(r.contains("ORGANIZER;CN=\"Doe, Ann\":mailto:Ann@Example.com\r\n"));
        assert!(r.contains("SUMMARY:Point projet\\, semaine 51\r\n"));
        assert!(r.lines().all(|l| l.len() <= 76));
        assert!(!r.contains("TRIGGER"));
    }

    #[test]
    fn folds_long_lines() {
        let mut out = String::new();
        fold(&"x".repeat(160), &mut out);
        let lines: Vec<&str> = out.split("\r\n").collect();
        assert_eq!(lines[0].len(), 75);
        assert!(lines[1].starts_with(' ') && lines[1].len() == 75);
    }
}
