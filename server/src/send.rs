// Sending from the iPhone: the mail goes out through the mailbox's own outgoing (SMTP) server,
// signed in with the same password as for reading, as the Mac app does (app/src/sync.rs).
// A copy goes in the Sent folder, except on Gmail, which keeps one by itself. Drafts go in
// the Drafts folder.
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
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub text: String,
    pub html: Option<String>,
    /// (file name, MIME type, bytes)
    pub attachments: Vec<(String, String, Vec<u8>)>,
    /// "<id@host>" of the mail answered, and the References line to give.
    pub in_reply_to: Option<String>,
    pub references: Option<String>,
}

fn mailbox(a: &str) -> Result<lettre::message::Mailbox, String> {
    a.trim().parse().map_err(|e| format!("“{}” isn't a valid address ({e})", a.trim()))
}

/// The mail as it goes out: plain text, or text and HTML (multipart/alternative), and the
/// attachments around it (multipart/mixed). A draft keeps its Bcc line and may have no one
/// to send to yet.
pub fn build(m: &Out, draft: bool) -> Result<lettre::Message, String> {
    use lettre::message::header::ContentType;
    use lettre::message::{Attachment, MultiPart, SinglePart};
    let from = mailbox(&m.from).map_err(|_| format!("Your address “{}” isn't valid", m.from))?;
    let mut b = lettre::Message::builder().from(from.clone()).subject(m.subject.clone());
    for t in &m.to {
        b = b.to(mailbox(t)?);
    }
    for t in &m.cc {
        b = b.cc(mailbox(t)?);
    }
    for t in &m.bcc {
        b = b.bcc(mailbox(t)?);
    }
    if let Some(id) = &m.in_reply_to {
        b = b.in_reply_to(id.clone());
    }
    if let Some(r) = &m.references {
        b = b.references(r.clone());
    }
    if draft {
        b = b.keep_bcc();
        if m.to.is_empty() && m.cc.is_empty() && m.bcc.is_empty() {
            let env = lettre::address::Envelope::new(Some(from.email.clone()), vec![from.email.clone()]).map_err(|e| e.to_string())?;
            b = b.envelope(env);
        }
    }
    let text = SinglePart::builder().header(ContentType::TEXT_PLAIN).body(m.text.clone());
    let body = match &m.html {
        Some(h) => MultiPart::alternative().singlepart(text).singlepart(SinglePart::builder().header(ContentType::TEXT_HTML).body(h.clone())),
        None if m.attachments.is_empty() => return b.singlepart(text).map_err(|e| e.to_string()),
        None => MultiPart::mixed().singlepart(text),
    };
    let body = if m.attachments.is_empty() {
        body
    } else {
        let mut mixed = if m.html.is_some() { MultiPart::mixed().multipart(body) } else { body };
        for (name, mime, data) in &m.attachments {
            let ct = ContentType::parse(mime).unwrap_or_else(|_| ContentType::parse("application/octet-stream").unwrap());
            mixed = mixed.singlepart(Attachment::new(name.clone()).body(data.clone(), ct));
        }
        mixed
    };
    b.multipart(body).map_err(|e| e.to_string())
}

/// Send it, then keep a copy in Sent when asked (`keep`). Gmail keeps one by itself. The
/// copy failing does not undo the sending.
pub fn deliver(imap: &Imap, password: &str, msg: &lettre::Message, keep: bool) -> Result<(), String> {
    use lettre::transport::smtp::authentication::Credentials;
    use lettre::transport::smtp::client::{Tls, TlsParameters};
    use lettre::Transport;
    let (host, port) = smtp_for(&imap.host);
    // Talk to the address that answers, IPv4 first (from this server, IPv6 to some mail hosts
    // hangs), and still check the certificate against the host name.
    let ip = reachable(&host, port)?;
    let tls = TlsParameters::new(host.clone()).map_err(|e| format!("Outgoing server {host}: {e}"))?;
    let transport = lettre::SmtpTransport::builder_dangerous(ip.to_string())
        .tls(if port == 465 { Tls::Wrapper(tls) } else { Tls::Required(tls) })
        .port(port)
        .credentials(Credentials::new(imap.username.clone(), password.to_string()))
        .timeout(Some(std::time::Duration::from_secs(30)))
        .build();
    transport.send(msg).map_err(|e| format!("{host}:{port} refused it: {e}"))?;
    if keep && imap.host != "imap.gmail.com" {
        if let Err(e) = append(imap, password, "sent", &msg.formatted(), &[imap::types::Flag::Seen]) {
            println!("[send] sent, but no copy in Sent: {e}");
        }
    }
    Ok(())
}

/// Put a draft in the Drafts folder, marked as a draft and read.
pub fn save_draft(imap: &Imap, password: &str, msg: &lettre::Message) -> Result<(), String> {
    append(imap, password, "drafts", &msg.formatted(), &[imap::types::Flag::Draft, imap::types::Flag::Seen])
}

/// Add this mail to one of our folders (sent, drafts) on the mail server.
fn append(imap: &Imap, password: &str, folder: &str, raw: &[u8], flags: &[imap::types::Flag]) -> Result<(), String> {
    let mut s = connect(imap, password)?;
    let r = (|| {
        let list = crate::actions::boxes(&mut s);
        let name = crate::actions::pick(&list, folder).ok_or(format!("no {folder} folder on the mail server"))?;
        s.append_with_flags(&name, raw, flags).map_err(|e| e.to_string())
    })();
    let _ = s.logout();
    r
}

/// The first address of the host that takes a connection within 5 s, IPv4 ones first.
fn reachable(host: &str, port: u16) -> Result<std::net::IpAddr, String> {
    use std::net::ToSocketAddrs;
    let mut addrs: Vec<std::net::SocketAddr> = (host, port).to_socket_addrs().map_err(|e| format!("Couldn't find {host}: {e}"))?.collect();
    addrs.sort_by_key(|a| a.is_ipv6());
    let mut last = "no address".to_string();
    for a in addrs {
        match std::net::TcpStream::connect_timeout(&a, std::time::Duration::from_secs(5)) {
            Ok(_) => return Ok(a.ip()),
            Err(e) => last = format!("{a}: {e}"),
        }
    }
    Err(format!("Couldn't reach {host}:{port} — {last}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out() -> Out {
        Out {
            from: "me@example.com".into(),
            to: vec!["ann@example.com".into()],
            cc: vec![],
            bcc: vec![],
            subject: "Hi".into(),
            text: "Hello".into(),
            html: None,
            attachments: vec![],
            in_reply_to: None,
            references: None,
        }
    }

    fn raw(m: &Out, draft: bool) -> String {
        String::from_utf8(build(m, draft).unwrap().formatted()).unwrap()
    }

    #[test]
    fn plain_text() {
        let r = raw(&out(), false);
        assert!(r.contains("Content-Type: text/plain"));
        assert!(!r.contains("multipart"));
    }

    #[test]
    fn html_and_attachment() {
        let mut m = out();
        m.html = Some("<b>Hello</b>".into());
        m.attachments = vec![("a.pdf".into(), "application/pdf".into(), b"%PDF".to_vec())];
        m.in_reply_to = Some("<x@y>".into());
        m.references = Some("<w@y> <x@y>".into());
        m.cc = vec!["bob@example.com".into()];
        let r = raw(&m, false);
        assert!(r.contains("multipart/mixed"));
        assert!(r.contains("multipart/alternative"));
        assert!(r.contains("text/html"));
        assert!(r.contains("application/pdf"));
        assert!(r.contains("filename=\"a.pdf\""));
        assert!(r.contains("In-Reply-To: <x@y>"));
        assert!(r.contains("References: <w@y> <x@y>"));
        assert!(r.contains("Cc: bob@example.com"));
    }

    #[test]
    fn attachment_without_html() {
        let mut m = out();
        m.attachments = vec![("a.txt".into(), "text/plain".into(), b"x".to_vec())];
        let r = raw(&m, false);
        assert!(r.contains("multipart/mixed"));
        assert!(!r.contains("multipart/alternative"));
    }

    #[test]
    fn draft_keeps_bcc_and_needs_no_one() {
        let mut m = out();
        m.bcc = vec!["secret@example.com".into()];
        assert!(raw(&m, true).contains("Bcc: secret@example.com"));
        assert!(!raw(&m, false).contains("Bcc:"));
        m.to.clear();
        m.bcc.clear();
        assert!(build(&m, true).is_ok());
        assert!(build(&m, false).is_err());
    }
}
