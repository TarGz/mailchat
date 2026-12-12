// The designed (HTML) version of a message, shown inside the window by the system's WebKit.
//
// egui cannot draw HTML, so this is a native view laid over the egui surface. It always sits
// on top: whoever draws a menu or a dialog across it has to hide it first (see App::web_sync).
use base64::Engine;
use mail_parser::{MimeHeaders, PartType};

/// The message's HTML, made ready to show, or None when it only has text.
pub fn page(msg: &mail_parser::Message) -> Option<String> {
    let PartType::Html(html) = &msg.html_part(0)?.body else { return None };
    let mut html = html.to_string();
    // Pictures that travel inside the mail are referred to as cid:<Content-ID>.
    for p in &msg.parts {
        let (Some(id), Some(ct)) = (p.content_id(), p.content_type()) else { continue };
        if !ct.ctype().eq_ignore_ascii_case("image") {
            continue;
        }
        let link = format!("cid:{}", id.trim_matches(|c| c == '<' || c == '>'));
        if html.contains(&link) {
            let data = base64::engine::general_purpose::STANDARD.encode(p.contents());
            html = html.replace(&link, &format!("data:image/{};base64,{data}", ct.subtype().unwrap_or("png")));
        }
    }
    // A mail has no business sending the reader to another page by itself (meta refresh).
    let lower = html.to_ascii_lowercase();
    for (at, word) in lower.match_indices("http-equiv") {
        html.replace_range(at..at + word.len(), "data-equiv");
    }
    // No scripts, frames or forms: text, styles, fonts and pictures only.
    Some(format!(
        "<!doctype html><meta charset=\"utf-8\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src http: https: data:; style-src 'unsafe-inline' http: https:; font-src http: https: data:; form-action 'none'; upgrade-insecure-requests\">\
         <meta name=\"referrer\" content=\"no-referrer\">\
         <style>:root{{color-scheme:light;background:#fff}}body{{font-family:-apple-system,sans-serif;overflow-wrap:break-word}}img{{max-width:100%}}</style>{html}"
    ))
}

/// Hand a link to the system. Only web and mail addresses: a message must not be able to
/// open a file or launch an app.
pub fn open_link(url: &str) {
    let l = url.to_ascii_lowercase();
    if !(l.starts_with("https://") || l.starts_with("http://") || l.starts_with("mailto:")) {
        return;
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

#[cfg(target_os = "macos")]
pub struct MailWeb {
    view: wry::WebView,
    /// The message it holds.
    id: usize,
    rect: eframe::egui::Rect,
    visible: bool,
}

#[cfg(target_os = "macos")]
impl MailWeb {
    fn bounds(r: eframe::egui::Rect) -> wry::Rect {
        wry::Rect {
            position: wry::dpi::LogicalPosition::new(r.left() as f64, r.top() as f64).into(),
            size: wry::dpi::LogicalSize::new(r.width() as f64, r.height() as f64).into(),
        }
    }

    pub fn new(frame: &eframe::Frame, id: usize, rect: eframe::egui::Rect, html: &str) -> Option<Self> {
        let built = wry::WebViewBuilder::new()
            .with_bounds(Self::bounds(rect))
            .with_focused(false)
            .with_accept_first_mouse(true)
            .with_incognito(true)
            .with_javascript_disabled()
            // The message itself loads as about:blank. Anything else is a click on a link.
            .with_navigation_handler(|url| {
                if url.starts_with("about:") {
                    return true;
                }
                open_link(&url);
                false
            })
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_html(html)
            .build_as_child(frame);
        match built {
            Ok(view) => Some(Self { view, id, rect, visible: true }),
            Err(e) => {
                eprintln!("[mailchat] the HTML view couldn't be created: {e}");
                None
            }
        }
    }

    pub fn show(&mut self, id: usize, rect: eframe::egui::Rect, html: &str) {
        if self.id != id {
            self.id = id;
            let _ = self.view.load_html(html);
        }
        if self.rect != rect {
            self.rect = rect;
            let _ = self.view.set_bounds(Self::bounds(rect));
        }
        if !self.visible {
            self.visible = true;
            let _ = self.view.set_visible(true);
        }
    }

    /// Hide it and give the keyboard back to the app.
    pub fn hide(&mut self) {
        if self.visible {
            self.visible = false;
            let _ = self.view.set_visible(false);
            let _ = self.view.focus_parent();
        }
    }
}
