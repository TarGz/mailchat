// macOS notifications, through UserNotifications.framework.
//
// The old NSUserNotification path (what notify-rust uses) posts a banner without ever
// registering: the app never appears in System Settings → Notifications and the user has
// nothing to allow or refuse. UNUserNotificationCenter is the one that registers, asks, and
// can be queried — at the price of two conditions:
//   * the binary must run from a .app bundle with a CFBundleIdentifier. Outside one,
//     currentNotificationCenter() has no bundle to attach to, so everything here is a no-op
//     rather than a crash: `cargo run` stays usable.
//   * the bundle must be signed, ad-hoc is enough (`codesign -s - MailChat.app`).
use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_foundation::{NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent,
    UNNotificationRequest, UNNotificationSettings, UNNotificationSound, UNUserNotificationCenter,
};

/// What macOS says about us, which is not the same as what our own setting says.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Not running from a .app bundle: macOS has nothing to register.
    Unbundled,
    /// Never asked yet. Asking is what puts MailChat in the System Settings list.
    NotDetermined,
    Denied,
    Authorized,
    Unknown,
}

impl Status {
    pub fn line(self) -> &'static str {
        match self {
            Status::Authorized => "Allowed by macOS.",
            Status::Denied => "Refused in System Settings. Banners will not appear until you allow them there.",
            Status::NotDetermined => "macOS has not been asked yet.",
            Status::Unbundled => "Running outside MailChat.app, so macOS has nothing to register. Banners are off.",
            Status::Unknown => "macOS did not answer.",
        }
    }
}

pub fn bundle_id() -> Option<String> {
    NSBundle::mainBundle().bundleIdentifier().map(|s| s.to_string())
}

fn center() -> Option<Retained<UNUserNotificationCenter>> {
    bundle_id()?;
    Some(UNUserNotificationCenter::currentNotificationCenter())
}

/// Ask macOS. The first call shows the system prompt and registers the app in
/// System Settings → Notifications; later calls are answered from what was decided then.
pub fn request() {
    let Some(c) = center() else {
        eprintln!("[notify] no bundle identifier: running outside MailChat.app, nothing to register");
        return;
    };
    eprintln!("[notify] asking macOS, bundle {:?}, path {:?}", bundle_id(), bundle_path());
    let opts = UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound | UNAuthorizationOptions::Badge;
    let block = RcBlock::new(|granted: Bool, err: *mut NSError| {
        if err.is_null() {
            eprintln!("[notify] macOS answered: granted={}", granted.as_bool());
        } else {
            let e = unsafe { &*err };
            eprintln!("[notify] macOS refused the request: {}", e.localizedDescription());
        }
    });
    unsafe { c.requestAuthorizationWithOptions_completionHandler(opts, &block) };
    // The answer comes back long after this function returns. Dropping the block here can
    // free it before the framework calls it, and then nothing ever happens: no answer, no
    // error, no registration. One leaked block per launch is the cheap, correct trade.
    std::mem::forget(block);
}

/// Where macOS thinks we are. An app launched from /tmp or still carrying a quarantine flag
/// gets translocated to a random read-only path, and a translocated app has no stable
/// identity to register under.
pub fn bundle_path() -> Option<String> {
    NSBundle::mainBundle().bundlePath().to_string().into()
}

/// Read the current permission. The call is asynchronous; we wait briefly rather than
/// thread a callback through the UI for a value that is read once per settings page draw.
pub fn status() -> Status {
    let Some(c) = center() else { return Status::Unbundled };
    let (tx, rx) = mpsc::channel();
    let block = RcBlock::new(move |s: NonNull<UNNotificationSettings>| {
        let st = unsafe { s.as_ref() }.authorizationStatus();
        let _ = tx.send(st);
    });
    unsafe { c.getNotificationSettingsWithCompletionHandler(&block) };
    let block = std::mem::ManuallyDrop::new(block);
    let _ = &block;
    match rx.recv_timeout(Duration::from_millis(800)) {
        Ok(UNAuthorizationStatus::Authorized) => Status::Authorized,
        Ok(UNAuthorizationStatus::Denied) => Status::Denied,
        Ok(UNAuthorizationStatus::NotDetermined) => Status::NotDetermined,
        Ok(_) => Status::Unknown,
        Err(_) => Status::Unknown,
    }
}

/// The pane for this app, not the top of System Settings.
pub fn open_system_settings() {
    let id = bundle_id().unwrap_or_default();
    let url = format!("x-apple.systempreferences:com.apple.Notifications-Settings.extension?id={id}");
    let _ = std::process::Command::new("open").arg(url).spawn();
}

fn post(title: &str, body: &str, sound: bool) {
    let Some(c) = center() else {
        eprintln!("[notify] not bundled, banner dropped: {title}");
        return;
    };
    let content = UNMutableNotificationContent::new();
    unsafe {
        content.setTitle(&NSString::from_str(title));
        content.setBody(&NSString::from_str(body));
        if sound {
            content.setSound(Some(&UNNotificationSound::defaultSound()));
        }
    }
    let id = NSString::from_str(&format!(
        "mailchat-{}",
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
    ));
    let req = unsafe { UNNotificationRequest::requestWithIdentifier_content_trigger(&id, &content, None) };
    let done = RcBlock::new(|err: *mut NSError| {
        if !err.is_null() {
            eprintln!("[notify] banner refused: {}", unsafe { &*err }.localizedDescription());
        }
    });
    unsafe { c.addNotificationRequest_withCompletionHandler(&req, Some(&done)) };
    std::mem::forget(done);
}

/// One banner for one message, one counted banner for several: a stack of twenty is noise.
pub fn announce(items: &[(String, String)], sound: bool) {
    match items.len() {
        0 => {}
        1 => post(
            if items[0].0.is_empty() { "New message" } else { &items[0].0 },
            if items[0].1.is_empty() { "(no subject)" } else { &items[0].1 },
            sound,
        ),
        n => {
            let who: Vec<&str> = items.iter().take(3).map(|(a, _)| a.as_str()).filter(|s| !s.is_empty()).collect();
            post(&format!("{n} new messages"), &who.join(", "), sound);
        }
    }
}
