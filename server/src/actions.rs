// What the iPhone does to a mail, done on the mail server: read, unread, star, unstar,
// archive, spam, trash. Same IMAP calls as the Mac app (app/src/sync.rs, apply_change).
use crate::fetch::{connect, Imap};

type Session = imap::Session<native_tls::TlsStream<std::net::TcpStream>>;

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Read,
    Unread,
    Star,
    Unstar,
    Archive,
    Spam,
    Trash,
}

impl Action {
    pub fn parse(s: &str) -> Option<Action> {
        Some(match s {
            "read" => Action::Read,
            "unread" => Action::Unread,
            "star" => Action::Star,
            "unstar" => Action::Unstar,
            "archive" => Action::Archive,
            "spam" => Action::Spam,
            "trash" => Action::Trash,
            _ => return None,
        })
    }

    /// Archive, spam and trash take the mail out of the Inbox.
    pub fn leaves_inbox(self) -> bool {
        matches!(self, Action::Archive | Action::Spam | Action::Trash)
    }
}

/// Do it on the mail in the Inbox with this UID.
pub fn apply(imap: &Imap, password: &str, uid: u32, action: Action) -> Result<(), String> {
    let mut s = connect(imap, password)?;
    let result = (|| -> Result<(), String> {
        let set = uid.to_string();
        match action {
            Action::Read | Action::Unread | Action::Star | Action::Unstar => {
                s.select("INBOX").map_err(|e| format!("Can't open the Inbox: {e}"))?;
                let q = match action {
                    Action::Read => "+FLAGS.SILENT (\\Seen)",
                    Action::Unread => "-FLAGS.SILENT (\\Seen)",
                    Action::Star => "+FLAGS.SILENT (\\Flagged)",
                    _ => "-FLAGS.SILENT (\\Flagged)",
                };
                s.uid_store(&set, q).map_err(|e| e.to_string())?;
            }
            Action::Archive | Action::Spam | Action::Trash => {
                let missing = match action {
                    Action::Archive => "No Archive folder on the mail server",
                    Action::Spam => "No Spam folder on the mail server",
                    _ => "No Trash folder on the mail server",
                };
                let target = find_box(&mut s, action).ok_or(missing)?;
                s.select("INBOX").map_err(|e| format!("Can't open the Inbox: {e}"))?;
                move_only(&mut s, &set, &target)?;
            }
        }
        Ok(())
    })();
    let _ = s.logout();
    result
}

/// Move exactly this message, or nothing. Without MOVE, the usual way ends with an EXPUNGE
/// that would also erase whatever else was marked deleted in the Inbox.
fn move_only(s: &mut Session, set: &str, target: &str) -> Result<(), String> {
    let (has_move, has_uidplus) = s.capabilities().map(|c| (c.has_str("MOVE"), c.has_str("UIDPLUS"))).map_err(|e| e.to_string())?;
    if has_move {
        return s.uid_mv(set, target).map_err(|e| e.to_string());
    }
    if !has_uidplus {
        return Err("This mail server can't move a single message safely".into());
    }
    let quoted = format!("\"{}\"", target.replace('\\', "\\\\").replace('"', "\\\""));
    s.uid_copy(set, quoted).map_err(|e| e.to_string())?;
    s.uid_store(set, "+FLAGS.SILENT (\\Deleted)").map_err(|e| e.to_string())?;
    s.uid_expunge(set).map(|_| ()).map_err(|e| e.to_string())
}

/// The archive, spam or trash folder: by the flag the server gives it (\Archive, Gmail's
/// \All, \Junk, \Trash), else by the usual names.
fn find_box(s: &mut Session, action: Action) -> Option<String> {
    let names = s.list(Some(""), Some("*")).ok()?;
    let (flags, words): (&[&str], &[&str]) = match action {
        Action::Archive => (&["\\archive", "\\all"], &["archive", "archives", "all mail"]),
        Action::Trash => (&["\\trash"], &["trash", "deleted items", "deleted messages", "bin", "corbeille"]),
        _ => (&["\\junk"], &["junk", "spam", "junk e-mail", "junk email", "pourriel"]),
    };
    for flag in flags {
        for n in names.iter() {
            if n.attributes().iter().any(|a| matches!(a, imap::types::NameAttribute::Custom(c) if c.to_lowercase() == *flag)) {
                return Some(n.name().to_string());
            }
        }
    }
    names
        .iter()
        .find(|n| {
            let full = n.name().to_lowercase();
            words.contains(&full.rsplit(|c| c == '/' || c == '.').next().unwrap_or(&full))
        })
        .map(|n| n.name().to_string())
}
