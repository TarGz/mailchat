// macOS notifications, through UserNotifications.framework.
//
// The old NSUserNotification path (what notify-rust uses) posts a banner without ever
// registering: the app never appears in System Settings → Notifications and the user has
// nothing to allow or refuse. UNUserNotificationCenter is the one that registers, asks, and
// can be queried — at the price of two conditions:
//   * the binary must run from a .app bundle with a CFBundleIdentifier. Outside one,
//     currentNotificationCenter() has no bundle to attach to, so everything here is a no-op
//     rather than a crash: `cargo run` stays usable.
//   * the bundle must be signed, ad-hoc is enough (`codesign -s - Lofimail.app`).
use std::ptr::NonNull;
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, MainThreadOnly};
use objc2_foundation::{MainThreadMarker, NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse, UNNotificationSettings, UNNotificationSound,
    UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};

/// The mail whose banner was clicked: (mailbox, IMAP uid). The app takes it on its next frame.
static CLICKED: Mutex<Option<(String, u32)>> = Mutex::new(None);
/// What draws that next frame.
static WAKE: OnceLock<eframe::egui::Context> = OnceLock::new();

/// The mail a banner is about, kept in the banner's identifier: "mail:<uid>:<time>:<mailbox>".
fn target(id: &str) -> Option<(String, u32)> {
    let mut p = id.strip_prefix("mail:")?.splitn(3, ':');
    let uid = p.next()?.parse().ok()?;
    p.next()?;
    Some((p.next()?.to_string(), uid))
}

/// The clicked mail, once.
pub fn clicked() -> Option<(String, u32)> {
    CLICKED.lock().ok()?.take()
}

/// Clicks draw a frame of this window.
pub fn wake(ctx: &eframe::egui::Context) {
    let _ = WAKE.set(ctx.clone());
}

/// Before the app starts: a click that launches Lofimail is only told to a delegate that is
/// already there.
pub fn listen() {
    if let Some(c) = center() {
        install_delegate(&c);
    }
}

// Without a delegate, macOS drops every banner while Lofimail is the front app: no error,
// nothing in Notification Center. The delegate answers "show it anyway".
define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "LofimailNotificationDelegate"]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            handler: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            handler.call((UNNotificationPresentationOptions::Banner
                | UNNotificationPresentationOptions::List
                | UNNotificationPresentationOptions::Sound,));
        }

        /// A click on a banner: macOS brings the app forward, the app opens the mail.
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(&self, _center: &UNUserNotificationCenter, response: &UNNotificationResponse, handler: &block2::DynBlock<dyn Fn()>) {
            let id = response.notification().request().identifier().to_string();
            if let Some(mail) = target(&id) {
                if let Ok(mut c) = CLICKED.lock() {
                    *c = Some(mail);
                }
                if let Some(ctx) = WAKE.get() {
                    ctx.request_repaint();
                }
            }
            handler.call(());
        }
    }
);

/// Set the delegate once. The center holds it weakly, so it is kept for the app's life.
fn install_delegate(c: &UNUserNotificationCenter) {
    static DONE: std::sync::Once = std::sync::Once::new();
    let Some(mtm) = MainThreadMarker::new() else { return };
    DONE.call_once(|| {
        let d: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(mtm), init] };
        c.setDelegate(Some(ProtocolObject::from_ref(&*d)));
        std::mem::forget(d);
    });
}

/// What macOS says about us, which is not the same as what our own setting says.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Not running from a .app bundle: macOS has nothing to register.
    Unbundled,
    /// Never asked yet. Asking is what puts Lofimail in the System Settings list.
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
            Status::Unbundled => "Running outside Lofimail.app, so macOS has nothing to register. Banners are off.",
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
        eprintln!("[notify] no bundle identifier: running outside Lofimail.app, nothing to register");
        return;
    };
    install_delegate(&c);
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

/// `mail`: the one a click opens.
fn post(title: &str, body: &str, sound: bool, mail: Option<(&str, u32)>) {
    let Some(c) = center() else {
        eprintln!("[notify] not bundled, banner dropped: {title}");
        return;
    };
    install_delegate(&c);
    let content = UNMutableNotificationContent::new();
    unsafe {
        content.setTitle(&NSString::from_str(title));
        content.setBody(&NSString::from_str(body));
        if sound {
            content.setSound(Some(&UNNotificationSound::defaultSound()));
        }
    }
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let id = NSString::from_str(&match mail {
        Some((mailbox, uid)) => format!("mail:{uid}:{ms}:{mailbox}"),
        None => format!("mailchat-{ms}"),
    });
    let req = unsafe { UNNotificationRequest::requestWithIdentifier_content_trigger(&id, &content, None) };
    let done = RcBlock::new(|err: *mut NSError| {
        if !err.is_null() {
            eprintln!("[notify] banner refused: {}", unsafe { &*err }.localizedDescription());
        }
    });
    unsafe { c.addNotificationRequest_withCompletionHandler(&req, Some(&done)) };
    std::mem::forget(done);
}

/// A new mail to announce.
pub struct Fresh {
    pub who: String,
    pub subject: String,
    pub mailbox: String,
    pub uid: Option<u32>,
}

/// One banner for one message, one counted banner for several: a stack of twenty is noise.
pub fn announce(items: &[Fresh], sound: bool) {
    match items.len() {
        0 => {}
        1 => post(
            if items[0].who.is_empty() { "New message" } else { &items[0].who },
            if items[0].subject.is_empty() { "(no subject)" } else { &items[0].subject },
            sound,
            items[0].uid.map(|u| (items[0].mailbox.as_str(), u)),
        ),
        n => {
            let who: Vec<&str> = items.iter().take(3).map(|f| f.who.as_str()).filter(|s| !s.is_empty()).collect();
            post(&format!("{n} new messages"), &who.join(", "), sound, None);
        }
    }
}

/// A banner on demand, to check that macOS shows them.
pub fn test_banner(sound: bool) {
    post("Lofimail", "Test banner: notifications work.", sound, None);
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_banner_says_which_mail_it_is_about() {
        assert_eq!(super::target("mail:42:1766480000000:me@example.org"), Some(("me@example.org".into(), 42)));
        assert_eq!(super::target("mailchat-1766480000000"), None);
    }
}
