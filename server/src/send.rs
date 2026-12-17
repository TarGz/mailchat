// Sending from the iPhone: the mail goes out through the mailbox's own outgoing (SMTP) server,
// signed in with the same password as for reading, as the Mac app does (app/src/sync.rs).
// A copy goes in the Sent folder, except on Gmail, which keeps one by itself.
use crate::fetch::{connect, Imap};

/// The outgoing server for an incoming one: (host, port). 465 = SSL/TLS, 587 = STARTTLS.
fn smtp_for(imap_host: &str) -> (String, u16) {
    let (h, p) = match imap_host {
        "imap.gmail.com" => ("smtp.gmail.com", 465),
        "mail.infomaniak.com" => ("mail.infomaniak.com", 465),
        "imap.mail.me.com" => ("smtp.mail.me.com", 587),
        "outlook.office365.com" => ("smtp.office365.com", 587),
        "imap.mail.yahoo.com" => ("smtp.mail.yahoo.com", 465),
        "imap.fastmail.com" => ("smtp.fastmail.com", 465),
        _ => return (imap_host.replacen("imap.", "smtp.", 1), 465),
    };
    (h.to_string(), p)
}

pub struct Out {
    pub from: String,
    pub to: Vec<String>,
    pub subject: String,
    pub text: String,
}

/// Send it, then keep a copy in Sent. The copy failing does not undo the sending.
pub fn send(imap: &Imap, password: &str, m: &Out) -> Result<(), String> {
    use lettre::message::header::ContentType;
    use lettre::transport::smtp::authentication::Credentials;
    use lettre::Transport;
    let from: lettre::message::Mailbox = m.from.parse().map_err(|e| format!("Your address “{}” isn't valid ({e})", m.from))?;
    let mut b = lettre::Message::builder().from(from).subject(m.subject.clone());
    for t in &m.to {
        let to: lettre::message::Mailbox = t.trim().parse().map_err(|e| format!("“{t}” isn't a valid address ({e})"))?;
        b = b.to(to);
    }
    let msg = b.header(ContentType::TEXT_PLAIN).body(m.text.clone()).map_err(|e| e.to_string())?;
    let (host, port) = smtp_for(&imap.host);
    let builder = if port == 465 { lettre::SmtpTransport::relay(&host) } else { lettre::SmtpTransport::starttls_relay(&host) }
        .map_err(|e| format!("Outgoing server {host}: {e}"))?;
    let transport = builder
        .port(port)
        .credentials(Credentials::new(imap.username.clone(), password.to_string()))
        .timeout(Some(std::time::Duration::from_secs(30)))
        .build();
    transport.send(&msg).map_err(|e| format!("{host}:{port} refused it: {e}"))?;
    if imap.host != "imap.gmail.com" {
        let raw = msg.formatted();
        let saved = connect(imap, password).and_then(|mut s| {
            let sent = sent_box(&mut s).ok_or("no Sent folder")?;
            s.append_with_flags(&sent, &raw, &[imap::types::Flag::Seen]).map_err(|e| e.to_string())?;
            let _ = s.logout();
            Ok(sent)
        });
        if let Err(e) = saved {
            println!("[send] sent, but no copy in Sent: {e}");
        }
    }
    Ok(())
}

fn sent_box(s: &mut imap::Session<native_tls::TlsStream<std::net::TcpStream>>) -> Option<String> {
    let names = s.list(Some(""), Some("*")).ok()?;
    for n in names.iter() {
        if n.attributes().iter().any(|a| matches!(a, imap::types::NameAttribute::Custom(c) if c.to_lowercase() == "\\sent")) {
            return Some(n.name().to_string());
        }
    }
    const WORDS: [&str; 6] = ["sent", "sent items", "sent messages", "sent mail", "envoyés", "messages envoyés"];
    names
        .iter()
        .find(|n| {
            let full = n.name().to_lowercase();
            WORDS.contains(&full.rsplit(|c| c == '/' || c == '.').next().unwrap_or(&full))
        })
        .map(|n| n.name().to_string())
}
