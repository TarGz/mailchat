// Sender pictures: the person's Gravatar photo, or else the logo of the sender's website.
//
// Asked for once per sender, on one background thread, and kept on this Mac (the cache folder,
// "avatars"), so a sender's site is asked again only after two weeks. Who is asked:
// gravatar.com, with a hash of the address (never the address itself), and the sender's own
// website for its logo. Shared mail providers (gmail.com…) are never asked for a logo: theirs
// would stand for every person writing from them.
use eframe::egui::{self, ColorImage, TextureHandle, TextureId, TextureOptions};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

/// A picture ready to draw: a person's photo (round) or a company logo (rounded square).
#[derive(Clone, Copy)]
pub struct Pic {
    pub tex: TextureId,
    pub logo: bool,
    /// The logo has its own background up to its edges: it fills its tile.
    pub bleed: bool,
}

enum Slot {
    Asked,
    None,
    Ready(TextureHandle, bool, bool),
}

pub struct Avatars {
    /// Off for sample and test mail: nothing is asked of the network for made-up senders.
    pub enabled: bool,
    slots: RefCell<HashMap<String, Slot>>,
    ask: Sender<String>,
    done: Receiver<(String, Option<(Vec<u8>, bool)>)>,
}

const SIZE: u32 = 96;
const KEEP_DAYS: u64 = 14;
const FREE_MAIL: &[&str] = &[
    "gmail.com", "googlemail.com", "outlook.com", "outlook.fr", "hotmail.com", "hotmail.fr", "live.com", "live.fr", "msn.com",
    "yahoo.com", "yahoo.fr", "ymail.com", "icloud.com", "me.com", "mac.com", "aol.com", "gmx.com", "gmx.fr", "gmx.de",
    "proton.me", "protonmail.com", "pm.me", "orange.fr", "wanadoo.fr", "free.fr", "sfr.fr", "neuf.fr", "laposte.net",
    "bbox.fr", "numericable.fr", "yandex.com", "zoho.com", "fastmail.com", "hey.com", "mail.com", "tutanota.com",
];

fn dir() -> Option<PathBuf> {
    let d = dirs::cache_dir()?.join("MailChat").join("avatars");
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn sha256(s: &str) -> String {
    use sha2::Digest;
    hex(&sha2::Sha256::digest(s.as_bytes()))
}

/// The part of a domain a website lives at: news.example.co.uk → example.co.uk.
fn site_of(domain: &str) -> String {
    let parts: Vec<&str> = domain.split('.').filter(|p| !p.is_empty()).collect();
    if parts.len() <= 2 {
        return parts.join(".");
    }
    let n = parts.len();
    let second = parts[n - 2];
    let take = if parts[n - 1].len() == 2 && ["co", "com", "org", "net", "gov", "ac", "edu", "gouv"].contains(&second) { 3 } else { 2 };
    parts[n - take..].join(".")
}

impl Avatars {
    pub fn new(ctx: egui::Context) -> Self {
        let (ask, jobs) = channel::<String>();
        let (out, done) = channel();
        std::thread::spawn(move || {
            let agent = native_tls::TlsConnector::new()
                .ok()
                .map(|tls| ureq::AgentBuilder::new().tls_connector(std::sync::Arc::new(tls)).timeout(Duration::from_secs(6)).redirects(4).build());
            let Some(agent) = agent else { return };
            for email in jobs {
                let got = find(&agent, &email);
                let _ = out.send((email, got));
                ctx.request_repaint();
            }
        });
        Avatars { enabled: true, slots: RefCell::new(HashMap::new()), ask, done }
    }

    /// The picture of this sender, if there is one yet. The first call asks for it.
    pub fn pic(&self, email: &str) -> Option<Pic> {
        let key = email.trim().to_lowercase();
        if !self.enabled || !key.contains('@') {
            return None;
        }
        let mut slots = self.slots.borrow_mut();
        match slots.get(&key) {
            Some(Slot::Ready(t, logo, bleed)) => Some(Pic { tex: t.id(), logo: *logo, bleed: *bleed }),
            Some(_) => None,
            None => {
                slots.insert(key.clone(), Slot::Asked);
                let _ = self.ask.send(key);
                None
            }
        }
    }

    /// Take in the pictures found since the last frame.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((email, got)) = self.done.try_recv() {
            let slot = got
                .and_then(|(png, logo)| {
                    let img = image::load_from_memory(&png).ok()?.into_rgba8();
                    let (w, h) = img.dimensions();
                    // Opaque at all four corners: the picture brings its own background.
                    let bleed = [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)].iter().all(|&(x, y)| img.get_pixel(x, y)[3] > 240);
                    let ci = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
                    Some(Slot::Ready(ctx.load_texture(format!("avatar:{email}"), ci, TextureOptions::LINEAR), logo, bleed))
                })
                .unwrap_or(Slot::None);
            self.slots.borrow_mut().insert(email, slot);
        }
    }
}

fn fresh(p: &PathBuf) -> bool {
    p.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map_or(false, |age| age < Duration::from_secs(KEEP_DAYS * 86_400))
}

/// From the cache, else from the network: (PNG bytes, is a logo).
fn find(agent: &ureq::Agent, email: &str) -> Option<(Vec<u8>, bool)> {
    let d = dir()?;
    let id = sha256(email);
    let photo = d.join(format!("p_{id}.png"));
    let no_photo = d.join(format!("p_{id}.none"));
    if photo.exists() && fresh(&photo) {
        return std::fs::read(&photo).ok().map(|b| (b, false));
    }
    if !(no_photo.exists() && fresh(&no_photo)) {
        match gravatar(agent, &id) {
            Some(png) => {
                let _ = std::fs::write(&photo, &png);
                return Some((png, false));
            }
            None => {
                let _ = std::fs::write(&no_photo, b"");
            }
        }
    }
    let domain = email.rsplit('@').next()?.to_string();
    if FREE_MAIL.contains(&domain.as_str()) {
        return None;
    }
    let site = site_of(&domain);
    let logo = d.join(format!("d_{site}.png"));
    let no_logo = d.join(format!("d_{site}.none"));
    if logo.exists() && fresh(&logo) {
        return std::fs::read(&logo).ok().map(|b| (b, true));
    }
    if no_logo.exists() && fresh(&no_logo) {
        return None;
    }
    match site_logo(agent, &site) {
        Some(png) => {
            let _ = std::fs::write(&logo, &png);
            eprintln!("[mailchat] sender logo found for {site}");
            Some((png, true))
        }
        None => {
            let _ = std::fs::write(&no_logo, b"");
            None
        }
    }
}

fn get(agent: &ureq::Agent, url: &str, limit: u64) -> Option<(Vec<u8>, String)> {
    let r = agent.get(url).set("User-Agent", concat!("MailChat/", env!("CARGO_PKG_VERSION"))).call().ok()?;
    let ct = r.content_type().to_string();
    let mut buf = Vec::new();
    use std::io::Read;
    r.into_reader().take(limit).read_to_end(&mut buf).ok()?;
    Some((buf, ct))
}

/// A picture made square, at most SIZE, as PNG; None when it is too small to look sharp.
fn normalize(bytes: &[u8], min: u32) -> Option<Vec<u8>> {
    let img = image::load_from_memory(bytes).ok()?;
    if img.width().min(img.height()) < min {
        return None;
    }
    let side = img.width().min(img.height());
    let img = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side);
    let img = if side > SIZE { img.resize_exact(SIZE, SIZE, image::imageops::FilterType::Triangle) } else { img };
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

fn gravatar(agent: &ureq::Agent, id: &str) -> Option<Vec<u8>> {
    let (b, _) = get(agent, &format!("https://gravatar.com/avatar/{id}?d=404&s={SIZE}"), 512 * 1024)?;
    normalize(&b, 32)
}

/// The site's own icon: its Apple touch icon, an icon its home page names, or favicon.ico.
fn site_logo(agent: &ureq::Agent, site: &str) -> Option<Vec<u8>> {
    let base = format!("https://{site}");
    if let Some(png) = get(agent, &format!("{base}/apple-touch-icon.png"), 512 * 1024).and_then(|(b, _)| normalize(&b, 48)) {
        return Some(png);
    }
    if let Some((html, _)) = get(agent, &format!("{base}/"), 400 * 1024) {
        let html = String::from_utf8_lossy(&html);
        for href in icon_links(&html) {
            let url = if href.starts_with("http") {
                href
            } else if let Some(rest) = href.strip_prefix("//") {
                format!("https://{rest}")
            } else if href.starts_with('/') {
                format!("{base}{href}")
            } else {
                format!("{base}/{href}")
            };
            if let Some(png) = get(agent, &url, 512 * 1024).and_then(|(b, _)| normalize(&b, 32)) {
                return Some(png);
            }
        }
    }
    get(agent, &format!("{base}/favicon.ico"), 256 * 1024).and_then(|(b, _)| normalize(&b, 32))
}

/// The icons a home page names in its <link> tags, biggest first. SVG ones are left out.
fn icon_links(html: &str) -> Vec<String> {
    let low = html.to_ascii_lowercase();
    let mut found: Vec<(u32, String)> = Vec::new();
    let mut at = 0;
    while let Some(i) = low[at..].find("<link") {
        let start = at + i;
        let Some(len) = low[start..].find('>') else { break };
        let tag = &html[start..start + len];
        let tl = &low[start..start + len];
        at = start + len;
        if !tl.contains("icon") {
            continue;
        }
        let attr = |name: &str| -> Option<String> {
            let p = tl.find(&format!("{name}="))? + name.len() + 1;
            let q = tag[p..].chars().next()?;
            if q == '"' || q == '\'' {
                let rest = &tag[p + 1..];
                rest.find(q).map(|e| rest[..e].to_string())
            } else {
                Some(tag[p..].split(|c: char| c.is_whitespace() || c == '>').next()?.to_string())
            }
        };
        let Some(href) = attr("href") else { continue };
        if href.to_ascii_lowercase().ends_with(".svg") || href.starts_with("data:") {
            continue;
        }
        let size = attr("sizes").and_then(|s| s.split('x').next().and_then(|n| n.parse().ok())).unwrap_or(if tl.contains("apple-touch-icon") { 180 } else { 32 });
        found.push((size, href.replace("&amp;", "&")));
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|(_, h)| h).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sites_and_icon_links() {
        assert_eq!(site_of("news.therundown.ai"), "therundown.ai");
        assert_eq!(site_of("mail.shop.co.uk"), "shop.co.uk");
        assert_eq!(site_of("amazon.fr"), "amazon.fr");
        let html = r#"<link rel="icon" href="/fav-32.png" sizes="32x32"><link rel='apple-touch-icon' href='/touch.png'><link rel="icon" href="/logo.svg">"#;
        assert_eq!(icon_links(html), vec!["/touch.png".to_string(), "/fav-32.png".to_string()]);
    }
}
