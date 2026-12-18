// What the iPhone does to a mail, done on the mail server: read, unread, star, unstar,
// archive, spam, not spam, trash. Same IMAP calls as the Mac app (app/src/sync.rs, apply_change).
// Also where each mailbox keeps its special folders (Sent, Drafts, Archive, Trash, Spam).
use crate::fetch::{connect, Imap};

pub type Session = imap::Session<native_tls::TlsStream<std::net::TcpStream>>;

/// Our names for the folders kept, in the order they are fetched.
pub const FOLDERS: [&str; 6] = ["inbox", "sent", "drafts", "archive", "trash", "spam"];

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Read,
    Unread,
    Star,
    Unstar,
    Archive,
    Spam,
    NotSpam,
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
            "notspam" => Action::NotSpam,
            "trash" => Action::Trash,
            _ => return None,
        })
    }

    /// The folder it moves the mail to, if it moves it.
    pub fn target(self) -> Option<&'static str> {
        match self {
            Action::Archive => Some("archive"),
            Action::Spam => Some("spam"),
            Action::Trash => Some("trash"),
            Action::NotSpam => Some("inbox"),
            _ => None,
        }
    }
}

/// A folder of the mail server: its name, and its flags in lower case (\sent, \noselect…).
pub struct ServerBox {
    pub name: String,
    pub flags: Vec<String>,
}

/// Every folder of the mail server, in one LIST.
pub fn boxes(s: &mut Session) -> Vec<ServerBox> {
    let Ok(names) = s.list(Some(""), Some("*")) else { return Vec::new() };
    names
        .iter()
        .map(|n| ServerBox {
            name: n.name().to_string(),
            flags: n
                .attributes()
                .iter()
                .map(|a| match a {
                    imap::types::NameAttribute::Custom(c) => c.to_lowercase(),
                    imap::types::NameAttribute::NoSelect => "\\noselect".into(),
                    _ => String::new(),
                })
                .collect(),
        })
        .collect()
}

/// The server's name for one of our folders: by the flag the server gives it (\Sent,
/// \Drafts, \Archive, Gmail's \All, \Trash, \Junk), else by the usual names. None: there
/// is no such folder.
pub fn pick(boxes: &[ServerBox], folder: &str) -> Option<String> {
    let (flags, words): (&[&str], &[&str]) = match folder {
        "inbox" => return Some("INBOX".into()),
        "sent" => (&["\\sent"], &["sent", "sent items", "sent messages", "sent mail", "envoyés", "messages envoyés"]),
        "drafts" => (&["\\drafts"], &["drafts", "draft", "brouillons"]),
        "archive" => (&["\\archive", "\\all"], &["archive", "archives", "all mail"]),
        "trash" => (&["\\trash"], &["trash", "deleted items", "deleted messages", "bin", "corbeille"]),
        "spam" => (&["\\junk"], &["junk", "spam", "junk e-mail", "junk email", "pourriel"]),
        _ => return None,
    };
    let usable = |b: &&ServerBox| !b.flags.iter().any(|f| f == "\\noselect");
    for flag in flags {
        if let Some(b) = boxes.iter().filter(usable).find(|b| b.flags.iter().any(|f| f == flag)) {
            return Some(b.name.clone());
        }
    }
    boxes
        .iter()
        .filter(usable)
        .find(|b| {
            let full = b.name.to_lowercase();
            words.contains(&full.rsplit(|c| c == '/' || c == '.').next().unwrap_or(&full))
        })
        .map(|b| b.name.clone())
}

/// Gmail's "All Mail", which holds every mail, the Inbox and Sent ones too.
pub fn is_all_mail(boxes: &[ServerBox], name: &str) -> bool {
    boxes.iter().any(|b| b.name == name && b.flags.iter().any(|f| f == "\\all"))
}

/// Do it on the mail with this UID in this folder of ours (inbox, sent, …). Ok(false): the
/// mail is already in the folder it would go to, nothing was done.
pub fn apply(imap: &Imap, password: &str, folder: &str, uid: u32, action: Action) -> Result<bool, String> {
    let mut s = connect(imap, password)?;
    let result = (|| -> Result<bool, String> {
        let set = uid.to_string();
        let list = boxes(&mut s);
        let from = pick(&list, folder).ok_or("This folder is no longer on the mail server")?;
        match action.target() {
            None => {
                s.select(&from).map_err(|e| format!("Can't open {from}: {e}"))?;
                let q = match action {
                    Action::Read => "+FLAGS.SILENT (\\Seen)",
                    Action::Unread => "-FLAGS.SILENT (\\Seen)",
                    Action::Star => "+FLAGS.SILENT (\\Flagged)",
                    _ => "-FLAGS.SILENT (\\Flagged)",
                };
                s.uid_store(&set, q).map_err(|e| e.to_string())?;
                Ok(true)
            }
            Some(to) => {
                let missing = match to {
                    "archive" => "No Archive folder on the mail server",
                    "spam" => "No Spam folder on the mail server",
                    _ => "No Trash folder on the mail server",
                };
                let target = pick(&list, to).ok_or(missing)?;
                if target == from {
                    return Ok(false);
                }
                s.select(&from).map_err(|e| format!("Can't open {from}: {e}"))?;
                move_only(&mut s, &set, &target)?;
                Ok(true)
            }
        }
    })();
    let _ = s.logout();
    result
}

/// Erase this draft from the Drafts folder. Only with UIDPLUS: a plain EXPUNGE would also
/// erase every other draft marked deleted.
pub fn delete_draft(imap: &Imap, password: &str, uid: u32) -> Result<(), String> {
    let mut s = connect(imap, password)?;
    let result = (|| -> Result<(), String> {
        let list = boxes(&mut s);
        let drafts = pick(&list, "drafts").ok_or("No Drafts folder on the mail server")?;
        s.select(&drafts).map_err(|e| format!("Can't open {drafts}: {e}"))?;
        let has_uidplus = s.capabilities().map(|c| c.has_str("UIDPLUS")).map_err(|e| e.to_string())?;
        if !has_uidplus {
            return Err("This mail server can't erase a single draft safely".into());
        }
        let set = uid.to_string();
        s.uid_store(&set, "+FLAGS.SILENT (\\Deleted)").map_err(|e| e.to_string())?;
        s.uid_expunge(&set).map(|_| ()).map_err(|e| e.to_string())
    })();
    let _ = s.logout();
    result
}

/// Move exactly this message, or nothing. Without MOVE, the usual way ends with an EXPUNGE
/// that would also erase whatever else was marked deleted in the folder.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn b(name: &str, flags: &[&str]) -> ServerBox {
        ServerBox { name: name.into(), flags: flags.iter().map(|f| f.to_string()).collect() }
    }

    #[test]
    fn folders_by_flag_then_name() {
        let gmail = vec![
            b("INBOX", &[]),
            b("[Gmail]", &["\\noselect"]),
            b("[Gmail]/All Mail", &["\\all"]),
            b("[Gmail]/Sent Mail", &["\\sent"]),
            b("[Gmail]/Drafts", &["\\drafts"]),
            b("[Gmail]/Spam", &["\\junk"]),
            b("[Gmail]/Trash", &["\\trash"]),
        ];
        assert_eq!(pick(&gmail, "sent").as_deref(), Some("[Gmail]/Sent Mail"));
        assert_eq!(pick(&gmail, "archive").as_deref(), Some("[Gmail]/All Mail"));
        assert!(is_all_mail(&gmail, "[Gmail]/All Mail"));
        assert_eq!(pick(&gmail, "spam").as_deref(), Some("[Gmail]/Spam"));
        let plain = vec![b("INBOX", &[]), b("INBOX.Brouillons", &[]), b("INBOX.Sent", &[]), b("Junk", &[])];
        assert_eq!(pick(&plain, "drafts").as_deref(), Some("INBOX.Brouillons"));
        assert_eq!(pick(&plain, "sent").as_deref(), Some("INBOX.Sent"));
        assert_eq!(pick(&plain, "spam").as_deref(), Some("Junk"));
        assert_eq!(pick(&plain, "trash"), None);
        assert_eq!(pick(&plain, "inbox").as_deref(), Some("INBOX"));
    }
}
