// Update check: asks GitHub for the latest release on its own thread and compares its tag
// with this build's version. It only reports; nothing is downloaded or installed.
use std::sync::mpsc::Sender;
use std::time::Duration;

pub const REPO: &str = "targz/mailchat";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub enum UpdateEvent {
    /// The newest release's tag (e.g. "v0.3.0") and its page.
    Latest { tag: String, url: String },
    /// Offline, no release yet, or GitHub refused: stays silent.
    Failed,
}

pub fn start(tx: Sender<UpdateEvent>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let ev = match fetch() {
            Ok((tag, url)) => {
                eprintln!("[mailchat] update check: latest release {tag}, this build {VERSION}, newer: {}", is_newer(&tag, VERSION));
                UpdateEvent::Latest { tag, url }
            }
            Err(e) => {
                eprintln!("[mailchat] update check failed (ignored): {e}");
                UpdateEvent::Failed
            }
        };
        let _ = tx.send(ev);
        ctx.request_repaint();
    });
}

fn fetch() -> Result<(String, String), String> {
    let resp = ureq::get(&format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .set("User-Agent", concat!("MailChat/", env!("CARGO_PKG_VERSION")))
        .set("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(10))
        .call()
        .map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_reader(resp.into_reader()).map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().ok_or("no tag_name")?.to_string();
    let url = v["html_url"].as_str().unwrap_or("").to_string();
    Ok((tag, url))
}

fn parse(v: &str) -> (u64, u64, u64) {
    let core = v.trim().trim_start_matches('v').split(['-', '+']).next().unwrap_or("");
    let mut it = core.split('.').map(|n| n.parse::<u64>().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
}

/// True when the release tag is a higher version than this build.
pub fn is_newer(tag: &str, current: &str) -> bool {
    parse(tag) > parse(current)
}
