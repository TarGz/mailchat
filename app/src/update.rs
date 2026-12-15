// Update: asks GitHub for the latest release, compares its tag with this build, and can
// install it in place — download the zip, swap the bundle, relaunch.
//
// The swap happens next to the running app, never through /tmp: a rename across volumes
// fails, and /var/folders is a different volume from your home folder.
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Duration;

pub const REPO: &str = "targz/mailchat";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub enum UpdateEvent {
    /// The newest release's tag (e.g. "v0.3.0"), its page, and the .zip to install.
    Latest { tag: String, url: String, asset: Option<String> },
    /// Offline, no release yet, or GitHub refused: stays silent.
    Failed,
    /// The install could not finish. The app is untouched.
    InstallFailed(String),
}

pub fn start(tx: Sender<UpdateEvent>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let ev = match fetch() {
            Ok((tag, url, asset)) => {
                eprintln!("[mailchat] update check: latest release {tag}, this build {VERSION}, newer: {}", is_newer(&tag, VERSION));
                UpdateEvent::Latest { tag, url, asset }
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

fn fetch() -> Result<(String, String, Option<String>), String> {
    let resp = agent()?.get(&format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .set("User-Agent", concat!("MailChat/", env!("CARGO_PKG_VERSION")))
        .set("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(10))
        .call()
        .map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_reader(resp.into_reader()).map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().ok_or("no tag_name")?.to_string();
    let url = v["html_url"].as_str().unwrap_or("").to_string();
    // The first .zip asset is the build. A release with no asset can only be opened.
    let asset = v["assets"]
        .as_array()
        .and_then(|a| {
            a.iter()
                .find(|x| x["name"].as_str().map_or(false, |n| n.ends_with(".zip")))
                .and_then(|x| x["browser_download_url"].as_str())
        })
        .map(|s| s.to_string());
    Ok((tag, url, asset))
}

/// The .app we are running from, or None when running as a bare binary.
pub fn current_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    // .../MailChat.app/Contents/MacOS/MailChat
    let app = exe.parent()?.parent()?.parent()?;
    if app.extension().map_or(false, |e| e == "app") {
        Some(app.to_path_buf())
    } else {
        None
    }
}

/// Download the release and put it in place of the running bundle, then relaunch.
/// On success this process does not return: it execs the new copy and exits.
pub fn install(asset: String, tx: Sender<UpdateEvent>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        if let Err(e) = do_install(&asset) {
            eprintln!("[mailchat] update install failed: {e}");
            let _ = tx.send(UpdateEvent::InstallFailed(e));
            ctx.request_repaint();
        }
    });
}

fn do_install(asset: &str) -> Result<(), String> {
    let current = current_bundle().ok_or("MailChat is not running from its .app bundle")?;
    let parent = current.parent().ok_or("no folder above the app")?.to_path_buf();
    // Same folder as the app, so every move below is a rename on one volume.
    let work = parent.join(".mailchat-update");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("cannot write next to the app: {e}"))?;

    let zip = work.join("update.zip");
    download(asset, &zip)?;

    let out = work.join("unpacked");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let st = std::process::Command::new("ditto")
        .args(["-x", "-k"])
        .arg(&zip)
        .arg(&out)
        .status()
        .map_err(|e| format!("ditto: {e}"))?;
    if !st.success() {
        return Err("the downloaded archive could not be unpacked".into());
    }

    let fresh = find_app(&out).ok_or("no .app inside the archive")?;
    // Downloaded with curl-like tooling it carries no quarantine, but a zip from a browser
    // would: strip it either way, or the first launch is refused.
    let _ = std::process::Command::new("xattr").args(["-dr", "com.apple.quarantine"]).arg(&fresh).status();

    let old = parent.join(format!(".mailchat-old-{}.app", std::process::id()));
    std::fs::rename(&current, &old).map_err(|e| format!("cannot move the old app aside: {e}"))?;
    if let Err(e) = std::fs::rename(&fresh, &current) {
        // Put it back rather than leave the Mac with no MailChat at all.
        let _ = std::fs::rename(&old, &current);
        return Err(format!("cannot put the new app in place: {e}"));
    }

    eprintln!("[mailchat] updated in place, relaunching");
    let _ = std::process::Command::new("open").arg("-n").arg(&current).spawn();
    let _ = std::fs::remove_dir_all(&old);
    let _ = std::fs::remove_dir_all(&work);
    std::thread::sleep(Duration::from_millis(400));
    std::process::exit(0);
}

/// HTTPS through macOS's own trust store (Keychain), not ureq's built-in list: a network that
/// inspects traffic signs with a root only the Keychain knows, and ureq's list refused it.
fn agent() -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
    Ok(ureq::AgentBuilder::new().tls_connector(std::sync::Arc::new(tls)).build())
}

fn download(url: &str, to: &Path) -> Result<(), String> {
    let resp = agent()?.get(url)
        .set("User-Agent", concat!("MailChat/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(120))
        .call()
        .map_err(|e| format!("download: {e}"))?;
    let mut file = std::fs::File::create(to).map_err(|e| e.to_string())?;
    std::io::copy(&mut resp.into_reader(), &mut file).map_err(|e| format!("writing the download: {e}"))?;
    Ok(())
}

fn find_app(dir: &Path) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.extension().map_or(false, |x| x == "app") {
            return Some(p);
        }
    }
    None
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
