// Lofimail: a small native mail client. IMAP accounts, local sorting, no cloud.
// Rules follow MECHANICS.md; the look follows the person's screenshots of the original.
mod icons;
mod cache;
mod cloud;
mod finder;
mod invite;
mod notify;
mod mail;
mod menubar;
mod rich;
mod search;
mod settings;
mod swipe;
mod avatars;
mod shape;
mod sigedit;
mod sync;
mod todo;
mod update;
mod webview;

use chrono::{DateTime, Duration, Local, NaiveTime, TimeZone};
use eframe::egui::{
    self, pos2, text::LayoutJob, vec2, Align2, Color32, FontFamily, FontId, Key, Rect, Response,
    RichText, Rounding, Sense, Stroke, TextFormat, Ui, Vec2,
};
use icons::Icon;
use mail_parser::MimeHeaders;
use mail::*;
use settings::{AcctStatus, AddForm, SettingsPage};
use std::collections::{BTreeSet, HashMap};
use std::sync::mpsc::{channel, Receiver, Sender};

// ---- values from mechanics.json ----
const SNOOZE_MIN_LEAD_MIN: i64 = 30;
const LATER_TODAY_HOUR: u32 = 18;
const TOMORROW_MORNING_HOUR: u32 = 9;
const TOMORROW_AFTERNOON_HOUR: u32 = 13;
const TOMORROW_EVENING_HOUR: u32 = 19;
const NEXT_WEEK_DAYS: i64 = 7;
const NEXT_WEEK_HOUR: u32 = 9;
const TRIAL_SECONDS: f64 = 604_800.0;
const SECONDS_PER_DAY: f64 = 86_400.0;
const UNDO_SEND_SECONDS: f64 = 5.0;
const DOUBLE_PRESS_SECONDS: f64 = 0.4;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum View {
    Today,
    Bucket(Bucket),
    Snoozed,
    Starred,
    Sent,
    Drafts,
    Archive,
    Spam,
    Trash,
}

/// Written by name in settings.json ("light_gray"): renaming one loses the person's choice.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Background {
    Paper,
    Sand,
    LightGray,
    Graphite,
    Black,
}

impl Background {
    const LIGHT: [Background; 3] = [Background::LightGray, Background::Paper, Background::Sand];
    const DARK: [Background; 2] = [Background::Graphite, Background::Black];
    fn name(self) -> &'static str {
        match self {
            Background::Paper => "Paper",
            Background::Sand => "Sand",
            Background::LightGray => "Light Gray",
            Background::Graphite => "Graphite",
            Background::Black => "Black",
        }
    }
    fn dark(self) -> bool {
        matches!(self, Background::Graphite | Background::Black)
    }
    fn base(self) -> Color32 {
        match self {
            Background::Paper => Color32::from_rgb(0xF5, 0xF4, 0xF0),
            Background::Sand => Color32::from_rgb(0xF0, 0xEA, 0xDF),
            Background::LightGray => Color32::from_rgb(0xEF, 0xEF, 0xF1),
            Background::Graphite => Color32::from_rgb(0x26, 0x27, 0x2B),
            Background::Black => Color32::from_rgb(0x0F, 0x0F, 0x11),
        }
    }
}

/// Colours read off the screenshots of the original (light) and mirrored for dark.
#[derive(Clone, Copy)]
struct Pal {
    bg: Color32,
    card: Color32,
    ink: Color32,
    muted: Color32,
    faint: Color32,
    hover: Color32,
    rust: Color32,
    rust_bg: Color32,
    chip_bg: Color32,
    chip_ink: Color32,
    pill: Color32,
    pill_ink: Color32,
    blue: Color32,
    green: Color32,
    link: Color32,
}

impl Pal {
    /// Chip colours of a category: People rust, Orders green, Others blue.
    fn bucket(&self, b: Bucket) -> (Color32, Color32) {
        let dark = self.card != Color32::WHITE;
        let rgb = Color32::from_rgb;
        match (b, dark) {
            (Bucket::Primary, _) => (self.rust_bg, self.rust),
            (Bucket::Orders, true) => (rgb(0x22, 0x38, 0x2B), rgb(0x6F, 0xB8, 0x8A)),
            (Bucket::Orders, false) => (rgb(0xE3, 0xF2, 0xE8), rgb(0x2E, 0x7D, 0x4F)),
            (Bucket::Other, true) => (rgb(0x28, 0x2E, 0x45), rgb(0x8A, 0x9F, 0xE0)),
            (Bucket::Other, false) => (rgb(0xE6, 0xEA, 0xF8), rgb(0x4A, 0x5F, 0xB8)),
        }
    }

    fn of(b: Background) -> Self {
        if b.dark() {
            Pal {
                bg: b.base(),
                card: Color32::from_rgb(0x1C, 0x1C, 0x1F),
                ink: Color32::from_rgb(0xF2, 0xF2, 0xF4),
                muted: Color32::from_rgb(0x9A, 0x9A, 0xA0),
                faint: Color32::from_rgb(0x3A, 0x3A, 0x40),
                hover: Color32::from_rgb(0x2A, 0x2A, 0x2F),
                rust: Color32::from_rgb(0xD9, 0x7A, 0x5C),
                rust_bg: Color32::from_rgb(0x45, 0x2A, 0x22),
                chip_bg: Color32::from_rgb(0x30, 0x30, 0x35),
                chip_ink: Color32::from_rgb(0xB0, 0xB0, 0xB6),
                pill: Color32::from_rgb(0xF2, 0xF2, 0xF4),
                pill_ink: Color32::from_rgb(0x1C, 0x1C, 0x1E),
                blue: Color32::from_rgb(0x3D, 0x5C, 0xE0),
                green: Color32::from_rgb(0x4C, 0xA0, 0x6A),
                link: Color32::from_rgb(0x5A, 0x9C, 0xE0),
            }
        } else {
            Pal {
                bg: b.base(),
                card: Color32::WHITE,
                ink: Color32::from_rgb(0x1D, 0x1D, 0x1F),
                muted: Color32::from_rgb(0x8A, 0x8A, 0x8E),
                faint: Color32::from_rgb(0xE6, 0xE5, 0xE1),
                hover: Color32::from_rgb(0xF4, 0xF3, 0xF0),
                rust: Color32::from_rgb(0xB0, 0x52, 0x38),
                rust_bg: Color32::from_rgb(0xFB, 0xEA, 0xE5),
                chip_bg: Color32::from_rgb(0xF0, 0xEF, 0xEC),
                chip_ink: Color32::from_rgb(0x6E, 0x6E, 0x73),
                pill: Color32::from_rgb(0x1C, 0x1C, 0x1E),
                pill_ink: Color32::WHITE,
                blue: Color32::from_rgb(0x34, 0x55, 0xD8),
                green: Color32::from_rgb(0x3E, 0x8E, 0x5A),
                link: Color32::from_rgb(0x2C, 0x7B, 0xC9),
            }
        }
    }
}

struct Toast {
    text: String,
    until: f64,
    undo: Option<UndoAction>,
}

#[derive(Clone)]
enum UndoAction {
    Restore(Vec<(usize, Msg)>),
    /// Put the unread flag back on exactly these, locally and on the server.
    SetUnread(Vec<usize>),
    /// Put the read flag back on exactly these (Undo of "All unread").
    SetRead(Vec<usize>),
    CancelSend(usize),
}

struct Outgoing {
    id: usize,
    /// Handed to the outgoing server (Undo no longer possible).
    sending: bool,
    /// The whole draft, so Undo puts it back exactly as it was.
    draft: Compose,
    send_at: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum ReplyMode {
    #[default]
    Reply,
    ReplyAll,
    Forward,
}

#[derive(Default)]
struct Compose {
    open: bool,
    to: String,
    cc: String,
    bcc: String,
    show_cc: bool,
    from_account: usize,
    mode: ReplyMode,
    attachments: Vec<std::path::PathBuf>,
    /// The "Before sending" panel on the right.
    review_open: bool,
    subject: String,
    body: String,
    /// The message being answered; its text is shown in the left card.
    reply_to: Option<usize>,
    hide_context: bool,
    show_full: bool,
    focus_body: bool,
    /// The sender took the signature off this mail.
    no_signature: bool,
    /// The signature block put into the body at Send, taken out again if the send is undone.
    signed: Option<String>,
    /// Opened from Drafts: the server copy (folder, id) to remove once sent, saved again or
    /// discarded, and the draft's row here.
    draft_of: Option<(String, u32)>,
    draft_msg: Option<usize>,
}

struct SnoozeDialog {
    msg: usize,
    date: String,
    time: String,
    error: Option<String>,
}

struct App {
    msgs: Vec<Msg>,
    accounts: Vec<Account>,
    view: View,
    account_filter: Option<usize>,
    selected: Option<usize>,
    open: Option<usize>,
    memories: HashMap<String, Bucket>,
    blocked: BTreeSet<String>,
    toast: Option<Toast>,
    compose: Compose,
    outbox: Vec<Outgoing>,
    next_id: usize,
    snooze: Option<SnoozeDialog>,
    /// The search field at the top left, and the page Enter opens.
    find: finder::Field,
    results: Option<finder::Results>,
    /// Number of the newest server search.
    last_run: u64,
    search_tx: Sender<search::SearchEvent>,
    search_rx: Receiver<search::SearchEvent>,
    settings_open: bool,
    /// The background in use this frame, worked out from cfg.appearance and the system theme.
    background: Background,
    show_read_today: bool,
    /// The Archived fold of the home, open.
    archived_open: bool,
    /// The height the Read and Archived folds took last frame, to keep them at the bottom.
    folds_h: f32,
    compact: bool,
    unread_only: bool,
    trial_started: DateTime<Local>,
    alt_was_down: bool,
    last_alt_press: f64,
    block_add: String,
    shot_path: Option<String>,
    frame: u32,
    shot_requested: bool,
    // real accounts and sync
    cfg: sync::Config,
    acct_status: HashMap<String, AcctStatus>,
    sync_tx: Sender<sync::SyncEvent>,
    sync_rx: Receiver<sync::SyncEvent>,
    last_auto_sync: f64,
    sync_started: bool,
    settings_page: SettingsPage,
    add_form: Option<AddForm>,
    /// Settings → Accounts → Lofimail account: the sign-in token (from the keychain), and the
    /// sign-in form while signed out.
    cloud_token: Option<String>,
    cloud_form: settings::CloudForm,
    /// What the server says of each mailbox (by address): state, last error, last fetch.
    cloud_status: HashMap<String, (String, Option<String>, Option<i64>)>,
    /// Mailboxes the server refused when sent, with its reason.
    cloud_refused: HashMap<String, String>,
    cloud_pushing: bool,
    cloud_asked: bool,
    /// Signed in: the mailbox passwords came from the account (or couldn't), so syncing can start.
    cloud_creds_ready: bool,
    cloud_creds_asked: bool,
    confirm_remove: Option<String>,
    preview_settings: bool,
    original_view: bool,
    show_source: bool,
    /// Messages whose source is being downloaded again: None while on its way, or what went wrong.
    sources: HashMap<usize, Option<String>>,
    /// The open message's HTML page: (message, had its source, page if it has one).
    page: Option<(usize, bool, Option<std::rc::Rc<String>>)>,
    /// Text views already worked out: message → (had its source, what to draw).
    texts: std::cell::RefCell<HashMap<usize, (bool, std::rc::Rc<rich::Text>)>>,
    /// The open message's attached files: (message, had its source, name and size of each).
    files: std::cell::RefCell<Option<(usize, bool, std::rc::Rc<Vec<(String, usize)>>)>>,
    /// Where this frame wants the HTML view; None hides it.
    web_want: Option<(usize, Rect, std::rc::Rc<String>)>,
    #[cfg(target_os = "macos")]
    web: Option<webview::MailWeb>,
    spam_undo_sender: Option<String>,
    menu_open: bool,
    menu_rx: Receiver<menubar::MenuAction>,
    _menubar: Option<menubar::MenuBar>,
    // settings.json shared through iCloud Drive
    /// The file exists but couldn't be read yet (iCloud still downloading): don't overwrite it.
    cfg_pending: bool,
    cfg_mtime: Option<std::time::SystemTime>,
    was_focused: bool,
    last_cfg_retry: f64,
    /// Passwords typed for accounts whose password is missing on this Mac.
    pw_inputs: HashMap<String, String>,
    // update check
    /// What macOS says about notifications. Read once, not every frame: the query blocks.
    notify_status: Option<notify::Status>,
    /// Show every message this sender wrote today, instead of the one that was opened.
    /// Off on every open: a thread here groups by sender and day, so entering it on a click
    /// drops you on somebody else's mail.
    thread_view: bool,
    /// The sender page, by address. Set it and the reader gives way to it.
    sender_open: Option<String>,
    /// The recipient being typed, before it becomes a chip. compose.to holds the committed
    /// ones, so sending and the outbox see the same string they always did.
    to_draft: String,
    /// Drafts on their way to the server, by their row id: back in the editor if the save fails.
    draft_backup: std::collections::HashMap<usize, Compose>,
    /// Where the completion list was drawn last frame. Pressing a row takes the focus off the
    /// field, which used to close the list before the click landed; keeping it open while the
    /// pointer is inside this rectangle is what makes a suggestion clickable at all.
    to_list: Rect,
    /// Asked once, on the first frame: during App::new the app has not finished launching
    /// and UserNotifications quietly drops the request.
    notify_asked: bool,
    /// The mail of a clicked banner, until it is here to open, and when to give up.
    clicked_mail: Option<((String, u32), f64)>,
    update_state: UpdateState,
    update_tx: Sender<update::UpdateEvent>,
    update_rx: Receiver<update::UpdateEvent>,
    // changes going back to the mail server
    ectx: egui::Context,
    /// The list as it stood when the first message was opened from it: next and previous
    /// follow it, though opening marks each message read and so moves it in the live list.
    reader_order: Vec<usize>,
    /// "Add to todo": the outcome of a task sent to Reminders or OpenTodo.
    todo_tx: Sender<todo::Outcome>,
    todo_rx: Receiver<todo::Outcome>,
    /// The OpenTodo token being typed in Settings → To-do (never saved in the settings file).
    todo_token: String,
    /// Whether an OpenTodo token is saved (in the Lofimail account when signed in, else in this
    /// Mac's keychain); None: not looked yet.
    todo_token_saved: Option<bool>,
    /// The Lofimail account was asked for its OpenTodo settings (once per sign-in).
    todo_asked: bool,
    /// The token the server's new-mail listener runs with, if one runs.
    listening: Option<String>,
    /// Mail already announced, (mailbox, IMAP uid): the server's channel and this Mac's own
    /// sync both see new mail, and whichever comes first shows the banner.
    announced: std::collections::VecDeque<(String, u32)>,
    /// The signatures being edited in Settings → Accounts, by account, as text plus bold and links.
    sig_docs: HashMap<usize, sigedit::Doc>,
    /// Settings → Signatures: the editor, while open.
    sig_sheet: Option<settings::SigSheet>,
    /// Sender photos and company logos.
    avatars: avatars::Avatars,
    /// Reader gestures: swipe right archives, swipe left keeps it in Read, ⌘ + scroll opens the next or previous.
    swipe: swipe::Swipe,
    /// (account, folder, id there) of messages with a read/star/move change on its way.
    pending_flags: std::collections::HashSet<(String, String, u32)>,
    /// Moves held back until the Undo window has passed: (message id, when, where to).
    pending_moves: Vec<(usize, f64, sync::Dest)>,
    // speed: message id → position, and each view's list for the current frame
    id_index: HashMap<usize, usize>,
    /// Outgoing server being edited in Settings → Accounts: (email, host, port).
    smtp_edit: Option<(String, String, String)>,
    list_cache: std::cell::RefCell<HashMap<(View, bool, Option<usize>), Vec<usize>>>,
}

#[derive(Clone, PartialEq)]
enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available { tag: String, url: String, asset: Option<String> },
    /// Downloading and swapping the bundle. Ends by relaunching, so it has no success state.
    Installing,
    InstallFailed(String),
}

impl App {
    fn new(ctx: &egui::Context, shot_path: Option<String>) -> Self {
        // Inter, the typeface the original ships (SIL Open Font License, see assets/Inter-OFL.txt).
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("inter".into(), egui::FontData::from_static(include_bytes!("../assets/Inter.ttf")));
        fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "inter".into());
        ctx.set_fonts(fonts);

        let now = Local::now();
        // The screenshot check always uses the sample mail; otherwise saved accounts replace it.
        let (cfg, cfg_pending) = if shot_path.is_some() || test_mail_mode() {
            let mut c = sync::Config::default();
            // --dark: the check in Dark mode. Only here, so it can never reach the real settings.
            if std::env::args().any(|a| a == "--dark") {
                c.appearance.mode = sync::Mode::Dark;
            }
            (c, false)
        } else {
            match sync::load_config() {
                sync::Loaded::Ok(c) => (c, false),
                sync::Loaded::Missing => (sync::Config::default(), false),
                sync::Loaded::Pending(_) => (sync::Config::default(), true),
            }
        };
        let cfg_mtime = sync::modified();
        let (update_tx, update_rx) = channel();
        let update_state = if shot_path.is_none() && !test_mail_mode() {
            update::start(update_tx.clone(), ctx.clone());
            UpdateState::Checking
        } else {
            UpdateState::Idle
        };
        let (mut accounts, mut msgs) = if test_mail_mode() { test_mail(now) } else { sample_mail(now) };
        if !cfg.accounts.is_empty() {
            accounts = cfg.accounts.iter().enumerate().map(|(i, a)| settings::account_from_cfg(i, a)).collect();
            msgs.clear();
            // The mail we already have. Without it the first sync re-downloads the whole
            // window because the "already known" check reads this very list.
            let mut cached = cache::load();
            let mut id = 1;
            for (i, a) in cfg.accounts.iter().enumerate() {
                if let Some(list) = cached.remove(&a.email) {
                    for c in list {
                        msgs.push(cache::to_msg(c, id, i));
                        id += 1;
                    }
                }
            }
            eprintln!("[mailchat] {} messages read from the local cache", msgs.len());
        }
        // Signed in to Lofimail: the mailbox passwords come from the account, not the keychain.
        let cloud_token = if shot_path.is_none() { cfg.cloud_email.as_deref().and_then(cloud::load_token) } else { None };
        sync::set_cloud_mode(cloud_token.is_some());
        // Once per Mac, and only when there is something to read: take ownership of the
        // keychain entries so macOS stops asking for the login password at every launch.
        if !cfg.accounts.is_empty() && shot_path.is_none() {
            let emails: Vec<String> = cfg.accounts.iter().map(|a| a.email.clone()).collect();
            sync::reclaim_passwords(&emails);
        }
        let cloud_creds_ready = cloud_token.is_none();
        let (sync_tx, sync_rx) = channel();
        let (menu_tx, menu_rx) = channel();
        let (search_tx, search_rx) = channel();
        let (todo_tx, todo_rx) = channel();
        // macOS only lets the main thread make menus, and tests run on others.
        let menubar = if cfg!(test) { None } else { menubar::install(ctx.clone(), menu_tx) };
        let memories = HashMap::new();
        for m in msgs.iter_mut() {
            m.bucket = classify(m, &memories);
        }
        let next_id = msgs.iter().map(|m| m.id).max().unwrap_or(0) + 1;
        Self {
            msgs,
            accounts,
            view: View::Today,
            account_filter: None,
            selected: None,
            open: None,
            memories,
            blocked: BTreeSet::new(),
            toast: None,
            compose: Compose::default(),
            outbox: Vec::new(),
            next_id,
            snooze: None,
            find: Default::default(),
            results: None,
            last_run: 0,
            search_tx,
            search_rx,
            settings_open: false,
            background: Background::LightGray,
            show_read_today: false,
            archived_open: false,
            folds_h: 0.0,
            compact: false,
            unread_only: false,
            trial_started: now - Duration::hours(30),
            alt_was_down: false,
            last_alt_press: -10.0,
            block_add: String::new(),
            shot_path,
            frame: 0,
            shot_requested: false,
            cfg,
            acct_status: HashMap::new(),
            sync_tx,
            sync_rx,
            notify_status: None,
            thread_view: false,
            sender_open: None,
            to_draft: String::new(),
            draft_backup: Default::default(),
            to_list: Rect::NOTHING,
            notify_asked: false,
            clicked_mail: None,
            last_auto_sync: 0.0,
            sync_started: false,
            settings_page: SettingsPage::Accounts,
            add_form: None,
            cloud_token,
            cloud_form: Default::default(),
            cloud_status: HashMap::new(),
            cloud_refused: HashMap::new(),
            cloud_pushing: false,
            cloud_asked: false,
            cloud_creds_ready,
            cloud_creds_asked: false,
            confirm_remove: None,
            preview_settings: std::env::args().any(|a| a == "--settings-preview"),
            original_view: false,
            show_source: false,
            sources: HashMap::new(),
            page: None,
            texts: Default::default(),
            files: Default::default(),
            web_want: None,
            #[cfg(target_os = "macos")]
            web: None,
            spam_undo_sender: None,
            menu_open: false,
            menu_rx,
            _menubar: menubar,
            cfg_pending,
            cfg_mtime,
            was_focused: true,
            last_cfg_retry: 0.0,
            pw_inputs: HashMap::new(),
            update_state,
            update_tx,
            update_rx,
            ectx: ctx.clone(),
            swipe: swipe::Swipe::new(ctx),
            reader_order: Vec::new(),
            todo_tx,
            todo_rx,
            todo_token: String::new(),
            todo_token_saved: None,
            todo_asked: false,
            listening: None,
            announced: Default::default(),
            sig_docs: HashMap::new(),
            sig_sheet: None,
            avatars: avatars::Avatars::new(ctx.clone()),
            pending_flags: Default::default(),
            pending_moves: Vec::new(),
            id_index: HashMap::new(),
            smtp_edit: None,
            list_cache: Default::default(),
        }
    }

    fn pal(&self) -> Pal {
        Pal::of(self.background)
    }

    /// Where a message sits in the list: one step through the index built each frame; a full
    /// scan only for a message added or moved since then.
    fn idx(&self, id: usize) -> Option<usize> {
        if let Some(&i) = self.id_index.get(&id) {
            if self.msgs.get(i).map_or(false, |m| m.id == id) {
                return Some(i);
            }
        }
        self.msgs.iter().position(|m| m.id == id)
    }

    /// Rebuild the lookup index and forget last frame's lists (called once at the start of a frame).
    fn refresh_caches(&mut self) {
        if self.id_index.len() != self.msgs.len() || self.msgs.iter().enumerate().any(|(i, m)| self.id_index.get(&m.id) != Some(&i)) {
            self.id_index = self.msgs.iter().enumerate().map(|(i, m)| (m.id, i)).collect();
        }
        self.forget_lists();
    }

    fn forget_lists(&mut self) {
        self.list_cache.borrow_mut().clear();
        if let Some(r) = &self.results {
            r.rows.borrow_mut().take();
        }
    }

    fn visible(&self, m: &Msg) -> bool {
        !self.blocked.contains(&m.from_addr) && self.account_filter.map_or(true, |a| m.account == a)
    }

    fn in_view(&self, m: &Msg, view: View, now: DateTime<Local>) -> bool {
        if m.found.is_some() || !self.visible(m) {
            return false;
        }
        let inbox = m.folder == Folder::Inbox && m.snoozed_until.is_none();
        match view {
            View::Today => inbox && m.received.date_naive() == now.date_naive(),
            View::Bucket(b) => inbox && m.bucket == b,
            View::Snoozed => m.folder == Folder::Inbox && m.snoozed_until.is_some(),
            View::Starred => m.starred && m.folder != Folder::Trash && m.folder != Folder::Spam,
            View::Spam => m.folder == Folder::Spam,
            View::Sent => m.folder == Folder::Sent,
            View::Drafts => m.folder == Folder::Drafts,
            View::Archive => m.folder == Folder::Archive,
            View::Trash => m.folder == Folder::Trash,
        }
    }

    /// The messages of a view, newest first. Worked out once per frame and reused by the tabs,
    /// the list and the keyboard handling.
    fn list(&self, view: View, now: DateTime<Local>) -> Vec<usize> {
        let key = (view, self.unread_only, self.account_filter);
        if let Some(v) = self.list_cache.borrow().get(&key) {
            return v.clone();
        }
        let v = self.list_uncached(view, now);
        self.list_cache.borrow_mut().insert(key, v.clone());
        v
    }

    fn list_uncached(&self, view: View, now: DateTime<Local>) -> Vec<usize> {
        let mut v: Vec<&Msg> = self
            .msgs
            .iter()
            .filter(|m| self.in_view(m, view, now))
            .filter(|m| !self.unread_only || m.unread || view == View::Today)
            .collect();
        if view == View::Snoozed {
            v.sort_by_key(|m| m.snoozed_until);
        } else {
            v.sort_by(|a, b| b.received.cmp(&a.received));
        }
        v.into_iter().map(|m| m.id).collect()
    }

    /// Rows shown in the list: one per sender in Today (with a count), one per message elsewhere.
    /// Today, Primary, Orders and Other put unread mail on top and fold read mail below.
    fn rows(&self, now: DateTime<Local>) -> (Vec<(usize, usize)>, Vec<usize>) {
        let list = self.list(self.view, now);
        if !matches!(self.view, View::Today | View::Bucket(_)) {
            return (list.into_iter().map(|id| (id, 1)).collect(), vec![]);
        }
        let (unread, read): (Vec<usize>, Vec<usize>) = list.iter().partition(|&&id| self.msgs[self.idx(id).unwrap()].unread);
        if self.view != View::Today {
            return (unread.into_iter().map(|id| (id, 1)).collect(), read);
        }
        let mut rows: Vec<(usize, usize)> = Vec::new();
        let mut seen: HashMap<&str, usize> = HashMap::new();
        for id in &unread {
            let addr = self.msgs[self.idx(*id).unwrap()].from_addr.as_str();
            if let Some(&p) = seen.get(addr) {
                rows[p].1 += 1;
            } else {
                seen.insert(addr, rows.len());
                rows.push((*id, 1));
            }
        }
        (rows, read)
    }

    /// Messages of the same conversation (same sender, same day, same place) for the bubble view.
    fn thread(&self, id: usize) -> Vec<usize> {
        let Some(i) = self.idx(id) else { return vec![] };
        let m = &self.msgs[i];
        if m.found.is_some() {
            return vec![id];
        }
        let mut v: Vec<&Msg> = self
            .msgs
            .iter()
            .filter(|o| {
                o.found.is_none()
                    && o.from_addr == m.from_addr
                    && o.folder == m.folder
                    && o.received.date_naive() == m.received.date_naive()
                    && o.snoozed_until == m.snoozed_until
            })
            .collect();
        v.sort_by_key(|o| o.received);
        v.into_iter().map(|o| o.id).collect()
    }

    fn trial_days_left(&self, now: DateTime<Local>) -> i64 {
        let elapsed = (now - self.trial_started).num_seconds() as f64;
        ((TRIAL_SECONDS - elapsed).max(0.0) / SECONDS_PER_DAY).ceil() as i64
    }

    fn toast(&mut self, t: f64, text: impl Into<String>, undo: Option<UndoAction>) {
        self.toast = Some(Toast { text: text.into(), until: t + 5.0, undo });
    }

    fn snapshot(&self, id: usize) -> Option<(usize, Msg)> {
        self.idx(id).map(|i| (i, self.msgs[i].clone()))
    }

    fn after_remove(&mut self, id: usize) {
        let now = Local::now();
        let list = self.list(self.view, now);
        let next = list.into_iter().find(|&x| x != id);
        if self.open == Some(id) {
            self.open = None;
        }
        self.selected = if self.results.is_some() { None } else { next };
    }

    /// The message an action from the keyboard, the menu bar or the search field is about: the
    /// open one, else the row chosen in the list when that list is on screen.
    fn current(&self) -> Option<usize> {
        self.open.or(if self.results.is_none() { self.selected } else { None })
    }

    fn move_to(&mut self, id: usize, folder: Folder, t: f64) {
        if let Some(snap) = self.snapshot(id) {
            if folder == Folder::Archive && snap.1.found.is_some() && snap.1.folder != Folder::Inbox {
                self.toast(t, "This search result can't be archived from Lofimail", None);
                return;
            }
            self.msgs[snap.0].folder = folder;
            self.msgs[snap.0].snoozed_until = None;
            let text = match folder {
                Folder::Archive => "Archived",
                Folder::Trash => "Deleted",
                Folder::Spam => "Marked as spam",
                _ => "Moved to Inbox",
            };
            self.toast(t, text, Some(UndoAction::Restore(vec![snap])));
            match folder {
                Folder::Archive => self.queue_move(id, sync::Dest::Archive, t),
                Folder::Trash => self.queue_move(id, sync::Dest::Trash, t),
                _ => {}
            }
            self.after_remove(id);
        }
    }

    fn do_snooze(&mut self, id: usize, until: DateTime<Local>, t: f64) {
        if let Some(snap) = self.snapshot(id) {
            self.msgs[snap.0].snoozed_until = Some(until);
            self.toast(t, format!("Message snoozed until {}", fmt_when(until)), Some(UndoAction::Restore(vec![snap])));
            self.after_remove(id);
        }
    }

    /// Move to Spam and send this sender's future mail there too.
    fn mark_spam(&mut self, id: usize, t: f64) {
        let Some(snap) = self.snapshot(id) else { return };
        if snap.1.found.is_some() && snap.1.folder == Folder::Sent {
            self.toast(t, "Sent mail can't be marked as spam", None);
            return;
        }
        let addr = snap.1.from_addr.clone();
        self.msgs[snap.0].folder = Folder::Spam;
        self.msgs[snap.0].snoozed_until = None;
        self.msgs[snap.0].unread = false;
        let added = !self.cfg.spam_senders.contains(&addr);
        if added && !addr.is_empty() {
            self.cfg.spam_senders.push(addr.clone());
            if self.real_mode() {
                let _ = self.save_cfg();
            }
        }
        self.spam_undo_sender = if added { Some(addr.clone()) } else { None };
        self.toast(t, format!("Marked as spam · new mail from {addr} goes to Spam"), Some(UndoAction::Restore(vec![snap])));
        self.queue_move(id, sync::Dest::Spam, t);
        self.after_remove(id);
    }

    fn not_spam(&mut self, id: usize, t: f64) {
        let Some(i) = self.idx(id) else { return };
        let addr = self.msgs[i].from_addr.clone();
        self.msgs[i].folder = Folder::Inbox;
        self.cfg.spam_senders.retain(|a| a != &addr);
        if self.real_mode() {
            let _ = self.save_cfg();
        }
        self.toast(t, format!("Not spam · {addr} goes to the Inbox again"), None);
        self.after_remove(id);
    }

    fn reclassify(&mut self, id: usize, bucket: Bucket, t: f64) {
        if let Some(i) = self.idx(id) {
            let sender = self.msgs[i].from_addr.clone();
            self.memories.insert(sender.to_lowercase(), bucket);
            // Signed in: the server keeps it, for the iPhone and the mail still to come.
            if let Some(token) = self.cloud_token.clone() {
                cloud::set_category(token, sender.to_lowercase(), Some(bucket.key()), self.sync_tx.clone(), self.ectx.clone());
            }
            let mut backfilled = 0;
            for m in self.msgs.iter_mut() {
                if m.found.is_none() && m.from_addr.eq_ignore_ascii_case(&sender) {
                    if m.bucket != bucket && m.id != id {
                        backfilled += 1;
                    }
                    m.bucket = bucket;
                }
            }
            let mut text = format!("Moved this message to {}.", bucket.name());
            if backfilled > 0 {
                text.push_str(&format!(" Also corrected {backfilled} matching messages"));
            }
            self.toast(t, text, None);
        }
    }

    fn reclassify_all(&mut self, t: f64) {
        let mut changed = 0;
        for i in 0..self.msgs.len() {
            if self.msgs[i].found.is_some() {
                continue;
            }
            let b = classify(&self.msgs[i], &self.memories);
            if self.msgs[i].bucket != b {
                changed += 1;
            }
            self.msgs[i].bucket = b;
        }
        self.toast(t, format!("Reclassified all mail · {changed} changed"), None);
    }

    fn block(&mut self, addr: String, t: f64) {
        let n = self.msgs.iter().filter(|m| m.found.is_none() && m.from_addr == addr).count();
        self.blocked.insert(addr.clone());
        self.toast(t, format!("Blocked {addr} · {n} messages hidden on this Mac"), None);
        if let Some(o) = self.open {
            if self.idx(o).map_or(false, |i| self.msgs[i].from_addr == addr) {
                self.open = None;
            }
        }
    }

    /// Compose: carry on with a kept draft, or start a new message.
    fn new_compose(&mut self) {
        let c = &self.compose;
        if !c.open && (!c.body.trim().is_empty() || !c.to.is_empty() || !c.subject.is_empty()) {
            self.compose.open = true;
            self.compose.focus_body = true;
        } else {
            self.compose = Compose { open: true, focus_body: true, ..Default::default() };
        }
    }

    fn open_reply(&mut self, id: usize) {
        // Its text and its Message-ID are still on the server: an answer needs both.
        if self.idx(id).map_or(false, |i| self.msgs[i].headers_only()) {
            let t = self.ectx.input(|i| i.time);
            self.toast(t, "This message isn't downloaded yet", None);
            return;
        }
        if let Some(i) = self.idx(id) {
            let m = &self.msgs[i];
            self.compose = Compose {
                open: true,
                to: m.from_addr.clone(),
                subject: if m.subject.starts_with("Re: ") { m.subject.clone() } else { format!("Re: {}", m.subject) },
                body: String::new(),
                reply_to: Some(id),
                from_account: m.account,
                focus_body: true,
                ..Default::default()
            };
        }
    }

    fn open_message(&mut self, id: usize) {
        self.show_message(id, true);
    }

    /// Opens a message. `mark`: it becomes read. Only the message on screen: the other mails of
    /// its sender that day stay as they are until "N other messages" shows them.
    fn show_message(&mut self, id: usize, mark: bool) {
        // A draft opens in the editor, to carry on writing it.
        if self.idx(id).map_or(false, |i| self.msgs[i].folder == Folder::Drafts) {
            self.edit_draft(id);
            return;
        }
        // Opened from the list: keep its order before this message is marked read.
        if !self.reader_order.contains(&id) && self.results.is_none() {
            let (rows, read) = self.rows(Local::now());
            let mut order: Vec<usize> = rows.iter().map(|r| r.0).collect();
            // Opened among the new mail: the end of the new mail is the end, then the list.
            if !order.contains(&id) {
                order.extend(read);
            }
            self.reader_order = order;
        }
        self.show_source = false;
        // Every mail opens on the text view, whatever the last one was showing.
        self.original_view = false;
        // A download that failed gets another chance.
        self.sources.retain(|_, e| e.is_none());
        self.selected = Some(id);
        self.open = Some(id);
        self.thread_view = false;
        self.sender_open = None;
        // A search result is marked read once it has been downloaded (source_arrived).
        if mark && self.idx(id).map_or(false, |i| !self.msgs[i].headers_only()) {
            self.set_unread(&[id], false);
        }
    }

    fn undo(&mut self, action: UndoAction) {
        match action {
            UndoAction::Restore(snaps) => {
                if let Some(addr) = self.spam_undo_sender.take() {
                    if snaps.iter().any(|(_, m)| m.from_addr == addr) {
                        self.cfg.spam_senders.retain(|a| a != &addr);
                        if self.real_mode() {
                            let _ = self.save_cfg();
                        }
                    }
                }
                for (_, m) in snaps {
                    if let Some(i) = self.idx(m.id) {
                        if m.found.is_none() {
                            self.selected = Some(m.id);
                        }
                        self.msgs[i] = m;
                    }
                }
            }
            UndoAction::SetUnread(ids) => {
                self.set_unread(&ids, true);
            }
            UndoAction::SetRead(ids) => {
                self.set_unread(&ids, false);
            }
            UndoAction::CancelSend(id) => {
                if let Some(p) = self.outbox.iter().position(|o| o.id == id && !o.sending) {
                    let mut o = self.outbox.remove(p);
                    if let Some(block) = o.draft.signed.take() {
                        o.draft.body = o.draft.body.replacen(&block, "", 1);
                    }
                    self.compose = Compose { open: true, focus_body: true, ..o.draft };
                }
            }
        }
    }

    fn open_snooze(&mut self, id: usize, now: DateTime<Local>) {
        // Snoozing hides a mail in the mailbox on this Mac, and a search result isn't in it.
        if self.idx(id).map_or(false, |i| self.msgs[i].found.is_some()) {
            let t = self.ectx.input(|i| i.time);
            self.toast(t, "A mail found on the server can't be snoozed", None);
            return;
        }
        let d = now + Duration::days(1);
        self.snooze = Some(SnoozeDialog { msg: id, date: d.format("%Y-%m-%d").to_string(), time: "09:00".into(), error: None });
    }

    fn tick(&mut self, now: DateTime<Local>, t: f64) {
        for m in self.msgs.iter_mut() {
            if let Some(u) = m.snoozed_until {
                if u <= now {
                    m.snoozed_until = None;
                    m.unread = true;
                }
            }
        }
        // Messages whose Undo time is over: real accounts hand them to their outgoing server;
        // the sample accounts only file them under Sent.
        let due: Vec<usize> = self.outbox.iter().filter(|o| o.send_at <= t && !o.sending).map(|o| o.id).collect();
        for id in due {
            if self.real_mode() {
                self.dispatch_send(id, t);
                continue;
            }
            if let Some(p) = self.outbox.iter().position(|o| o.id == id) {
                let o = self.outbox.remove(p);
                self.file_sent(o, None, now);
                self.toast(t, "Sample account · filed under Sent, nothing was sent", None);
            }
        }
        let expired = self.toast.as_ref().map_or(false, |to| match to.undo {
            Some(UndoAction::CancelSend(id)) => to.until < t && !self.outbox.iter().any(|o| o.id == id && !o.sending),
            _ => to.until < t,
        });
        if expired {
            self.toast = None;
        }
    }
}

// ---------- snooze presets (SnoozePresetFactory.options @ 0x101bafb2c) ----------
fn at_hour(day: DateTime<Local>, hour: u32) -> DateTime<Local> {
    let naive = day.date_naive().and_time(NaiveTime::from_hms_opt(hour, 0, 0).unwrap());
    Local.from_local_datetime(&naive).earliest().unwrap_or(day)
}

fn snooze_presets(now: DateTime<Local>) -> Vec<(&'static str, DateTime<Local>)> {
    let minimum = now + Duration::minutes(SNOOZE_MIN_LEAD_MIN);
    let tomorrow = now + Duration::days(1);
    let next_week = now + Duration::days(NEXT_WEEK_DAYS);
    let v = vec![
        ("Later today", at_hour(now, LATER_TODAY_HOUR)),
        ("Tomorrow morning", at_hour(tomorrow, TOMORROW_MORNING_HOUR)),
        ("Tomorrow afternoon", at_hour(tomorrow, TOMORROW_AFTERNOON_HOUR)),
        ("Tomorrow evening", at_hour(tomorrow, TOMORROW_EVENING_HOUR)),
        ("Next week", at_hour(next_week, NEXT_WEEK_HOUR)),
    ];
    v.into_iter().filter(|(_, d)| *d >= minimum).collect()
}

fn fmt_time(d: DateTime<Local>) -> String {
    d.format("%-I:%M %p").to_string()
}

/// One line of a menu, drawn like a macOS menu: no box at rest, a soft highlight under the
/// pointer, the shortcut on the right. `danger` (Delete, Block) reads in red.
fn menu_item(ui: &mut Ui, pal: Pal, label: &str, key: &str, danger: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().rect_filled(r, 7.0, pal.hover);
    }
    let ink = if danger { pal.rust } else { pal.ink };
    ui.painter().text(r.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, label, FontId::proportional(14.0), ink);
    if !key.is_empty() {
        ui.painter().text(r.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, key, FontId::proportional(12.5), pal.muted);
    }
    resp.clicked()
}

fn menu_separator(ui: &mut Ui, pal: Pal) {
    ui.add_space(4.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment([r.left_center() + vec2(8.0, 0.0), r.right_center() - vec2(8.0, 0.0)], Stroke::new(1.0, pal.faint));
    ui.add_space(4.0);
}

fn fmt_when(d: DateTime<Local>) -> String {
    let now = Local::now();
    if d.date_naive() == now.date_naive() {
        fmt_time(d)
    } else if (d.date_naive() - now.date_naive()).num_days().abs() < 7 {
        d.format("%a %-I:%M %p").to_string()
    } else {
        d.format("%b %-d").to_string()
    }
}

fn avatar_color(name: &str) -> Color32 {
    let h = name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let palette = [
        Color32::from_rgb(0x2F, 0x6C, 0xC8),
        Color32::from_rgb(0x3E, 0x9E, 0x5E),
        Color32::from_rgb(0x1E, 0x1E, 0x22),
        Color32::from_rgb(0xD0, 0x6E, 0x3E),
        Color32::from_rgb(0x8A, 0x5C, 0xC8),
        Color32::from_rgb(0xE8, 0xEC, 0xE6),
    ];
    palette[(h as usize) % palette.len()]
}

fn paint_avatar(p: &egui::Painter, center: egui::Pos2, r: f32, name: &str, badge: Option<Color32>, card: Color32, pic: Option<avatars::Pic>) {
    if let Some(pic) = pic {
        // A company logo sits on white in a rounded square with a faint edge; a photo is round.
        let rect = Rect::from_center_size(center, Vec2::splat(r * 2.0));
        if !pic.logo {
            let mut img = egui::epaint::RectShape::filled(rect, r, Color32::WHITE);
            img.fill_texture_id = pic.tex;
            img.uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            p.add(img);
            return;
        }
        // A logo is round too, like photos and initials: every avatar has the same shape.
        // A logo with its own background fills the circle; one drawn on transparency sits on
        // white, inset so its square fits inside the circle.
        if pic.bleed {
            shape::image(p, rect, r, pic.tex);
        } else {
            let inset = (r * 0.3).round();
            p.circle_filled(center, r, Color32::WHITE);
            shape::image(p, rect.shrink(inset), 0.0, pic.tex);
        }
        p.circle_stroke(center, r - 0.5, Stroke::new(1.0, Color32::from_black_alpha(20)));
        return;
    }
    let c = avatar_color(name);
    p.circle_filled(center, r, c);
    let ink = if c.r() > 200 { Color32::from_rgb(0x3E, 0x7A, 0x4E) } else { Color32::WHITE };
    let initial: String = name.chars().next().unwrap_or('?').to_uppercase().collect();
    p.text(center, Align2::CENTER_CENTER, initial, FontId::proportional(r * 0.95), ink);
    if let Some(b) = badge {
        let bc = center + vec2(r * 0.72, r * 0.72);
        p.circle_filled(bc, r * 0.34, card);
        p.circle_filled(bc, r * 0.24, b);
    }
}

thread_local! {
    /// The mail row look from the settings, set at the start of each frame.
    static ROW_LOOK: std::cell::Cell<sync::RowLook> = std::cell::Cell::new(sync::RowLook::default());
}

pub fn row_look() -> sync::RowLook {
    ROW_LOOK.with(|l| l.get())
}

/// The corners of a row: rounded at the ends of its list (end_r), barely between (mid_r).
/// The rows sit 8 px in from the list card, whose radius is end_r + 8: the curves stay
/// parallel, as the tab bar's pills are its 20 minus 4.
pub fn row_corners(first: bool, last: bool) -> (f32, f32) {
    let l = row_look();
    (if first { l.end_r } else { l.mid_r }, if last { l.end_r } else { l.mid_r })
}

/// The list card's corner radius.
pub fn list_r() -> f32 {
    row_look().end_r + 8.0
}

fn one_line(text: &str, size: f32, color: Color32, max_w: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.append(text, 0.0, TextFormat { font_id: FontId::proportional(size), color, ..Default::default() });
    job.wrap.max_width = max_w;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    job
}

/// A round or pill-shaped button drawn by hand.
/// A round action button for a list row. Idle it is flat and grey; hovered, a pale disc
/// appears under it and the icon goes to full ink. Nothing more: these five sit next to
/// each other and any colour here turns the row into a traffic light.
fn row_action(ui: &mut Ui, pal: Pal, icon: Icon, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.circle_filled(rect.center(), size / 2.0 - 2.0, pal.faint);
    }
    let col = if resp.hovered() { pal.ink } else { pal.chip_ink };
    icons::draw(p, Rect::from_center_size(rect.center(), Vec2::splat(15.0)), icon, col);
    resp
}

fn shape_button(ui: &mut Ui, size: Vec2, fill: Color32, hover_fill: Color32, draw: impl FnOnce(&egui::Painter, Rect)) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    let f = if resp.hovered() { hover_fill } else { fill };
    p.rect_filled(rect, Rounding::same(size.y / 2.0), f);
    draw(p, rect);
    resp
}

fn icon_button(ui: &mut Ui, pal: Pal, icon: Icon, size: f32, filled: bool) -> Response {
    let (fill, hover) = if filled { (pal.card, pal.hover) } else { (Color32::TRANSPARENT, pal.faint.linear_multiply(0.6)) };
    shape_button(ui, Vec2::splat(size), fill, hover, |p, r| {
        icons::draw(p, Rect::from_center_size(r.center(), Vec2::splat(15.0)), icon, pal.ink);
    })
}

/// One suggestion. Returns true when it was clicked.
fn completion_row(ui: &mut egui::Ui, pal: &Pal, name: &str, addr: &str) -> bool {
    let shown = if name.is_empty() { addr.to_string() } else { format!("{name}  ·  {addr}") };
    let g = ui.fonts(|f| f.layout_no_wrap(shown, FontId::proportional(13.0), pal.ink));
    let w = ui.available_width().max(g.size().x + 20.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 7.0, pal.hover);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().galley(pos2(rect.left() + 8.0, rect.center().y - g.size().y / 2.0), g, pal.ink);
    resp.clicked()
}

fn soft_shadow() -> egui::epaint::Shadow {
    egui::epaint::Shadow { offset: vec2(0.0, 1.0), blur: 8.0, spread: 0.0, color: Color32::from_black_alpha(10) }
}

/// Heavier text: Inter here is drawn at one weight, so bold is painted twice, a hair apart.
fn bold(ui: &mut Ui, text: &str, size: f32, color: Color32) -> Response {
    let job = LayoutJob::simple(text.to_owned(), FontId::proportional(size), color, ui.available_width().max(40.0));
    let g = ui.fonts(|f| f.layout_job(job));
    let (r, resp) = ui.allocate_exact_size(g.size(), Sense::hover());
    let off = (size / 28.0).clamp(0.45, 0.9);
    ui.painter().galley(r.min, g.clone(), color);
    ui.painter().galley(r.min + vec2(off, 0.0), g, color);
    resp
}

/// Save the message's designed (HTML) version to a temporary file and open it in the default browser.
fn open_html(id: usize, page: &str) {
    let path = std::env::temp_dir().join(format!("mail-original-{id}.html"));
    if std::fs::write(&path, page).is_err() {
        return;
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(&path).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd").args(["/C", "start", ""]).arg(&path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(&path).spawn();
}

/// Points around a rounded rectangle, for the dashed drop zone.
fn rounded_path(r: Rect, rad: f32) -> Vec<egui::Pos2> {
    let mut pts = Vec::new();
    let corners = [
        (pos2(r.right() - rad, r.top() + rad), -std::f32::consts::FRAC_PI_2),
        (pos2(r.right() - rad, r.bottom() - rad), 0.0),
        (pos2(r.left() + rad, r.bottom() - rad), std::f32::consts::FRAC_PI_2),
        (pos2(r.left() + rad, r.top() + rad), std::f32::consts::PI),
    ];
    for (c, a0) in corners {
        for i in 0..=6 {
            let a = a0 + std::f32::consts::FRAC_PI_2 * i as f32 / 6.0;
            pts.push(pos2(c.x + rad * a.cos(), c.y + rad * a.sin()));
        }
    }
    pts.push(pts[0]);
    pts
}

fn hline(ui: &mut Ui, color: Color32) {
    let (l, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(l, 0.0, color);
}

impl eframe::App for App {
    #[cfg(target_os = "macos")]
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.web_want = None;
        self.draw(ctx);
        self.web_sync(ctx, frame);
    }
}

impl App {
    /// Everything of a frame but the native HTML view, which needs the window itself.
    fn draw(&mut self, ctx: &egui::Context) {
        let now = Local::now();
        let t = ctx.input(|i| i.time);
        self.swipe.begin_frame();
        self.avatars.enabled = self.real_mode();
        ROW_LOOK.with(|l| l.set(if self.background.dark() { self.cfg.rows_dark } else { self.cfg.rows }));
        self.avatars.poll(ctx);
        while let Ok(out) = self.todo_rx.try_recv() {
            match out {
                Ok(place) => self.toast(t, format!("Added to {place}"), None),
                Err(e) => self.toast(t, e, None),
            }
        }
        // Back on the list: the next message opened takes the list as it is then.
        if self.open.is_none() {
            self.reader_order.clear();
        }
        // Asking macOS is what registers the app in System Settings. It has to happen once
        // the app is really up: from App::new the request is dropped without an answer.
        if !self.notify_asked && t > 0.5 {
            self.notify_asked = true;
            notify::wake(ctx);
            if self.cfg.notify.on {
                notify::request();
            }
        }
        self.drop_found();
        self.refresh_caches();
        self.tick(now, t);
        self.handle_sync_events(ctx, t);
        self.handle_search_events();
        self.open_clicked(ctx, t);
        self.flush_moves(t);
        while let Ok(a) = self.menu_rx.try_recv() {
            self.menu_action(a, ctx, t);
        }
        // Settings shared through iCloud: re-read when the window comes back to the front, and
        // keep trying every 5 s while iCloud is still downloading the file.
        let focused = ctx.input(|i| i.focused);
        if self.shot_path.is_none() && ((focused && !self.was_focused) || (self.cfg_pending && t - self.last_cfg_retry > 5.0)) {
            self.last_cfg_retry = t;
            self.reload_config(ctx, t);
        }
        self.was_focused = focused;
        while let Ok(ev) = self.update_rx.try_recv() {
            self.update_state = match ev {
                update::UpdateEvent::Latest { tag, url, asset } if update::is_newer(&tag, update::VERSION) => UpdateState::Available { tag, url, asset },
                update::UpdateEvent::Latest { .. } => UpdateState::UpToDate,
                update::UpdateEvent::Failed => UpdateState::Idle,
                update::UpdateEvent::InstallFailed(e) => UpdateState::InstallFailed(e),
            };
        }
        if !self.cloud_creds_ready && !self.cloud_creds_asked {
            if let Some(token) = self.cloud_token.clone() {
                self.cloud_creds_asked = true;
                cloud::credentials(token, self.sync_tx.clone(), ctx.clone());
            }
        }
        // The account's OpenTodo settings, and this Mac's old token moved to it.
        if !self.todo_asked {
            if let Some(token) = self.cloud_token.clone() {
                self.todo_asked = true;
                cloud::opentodo(token, self.cfg.todo.opentodo_url.clone(), self.sync_tx.clone(), ctx.clone());
            }
        }
        // New mail from the server as soon as it fetches it, while signed in.
        if self.listening != self.cloud_token {
            match self.cloud_token.clone() {
                Some(token) => cloud::listen(token, self.sync_tx.clone(), ctx.clone()),
                None => cloud::stop_listening(),
            }
            self.listening = self.cloud_token.clone();
        }
        if !self.sync_started && self.cloud_creds_ready && self.real_mode() {
            self.sync_started = true;
            self.sync_all(ctx, t);
        }
        self.background = self.cfg.appearance.background(ctx.input(|i| i.raw.system_theme));
        self.apply_style(ctx);

        if let Some(path) = self.shot_path.clone() {
            self.frame += 1;
            ctx.request_repaint();
            if self.frame >= 120 && !self.shot_requested {
                self.shot_requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            }
            let shot = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = shot {
                let [w, h] = img.size;
                let mut buf = Vec::with_capacity(w * h * 4);
                for p in &img.pixels {
                    buf.extend_from_slice(&p.to_array());
                }
                if let Some(dir) = std::path::Path::new(&path).parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = image::save_buffer(&path, &buf, w as u32, h as u32, image::ExtendedColorType::Rgba8);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if self.frame > 600 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        // Check aids: --menu opens the mailbox menu, --open-first opens the first Today row,
        // --original starts in the Original view, --about and --appearance pick the Settings page.
        if self.frame == 1 && std::env::args().any(|a| a == "--menu") {
            self.menu_open = true;
        }
        if self.frame == 1 && std::env::args().any(|a| a == "--about") {
            self.settings_page = SettingsPage::License;
        }
        if self.frame == 1 && std::env::args().any(|a| a == "--appearance") {
            self.settings_page = SettingsPage::Appearance;
        }
        if self.frame == 1 && std::env::args().any(|a| a == "--add-account") {
            self.add_form = Some(AddForm { port: "993".into(), host: "mail.infomaniak.com".into(), smtp_host: "mail.infomaniak.com".into(), smtp_port: "465".into(), host_touched: true, ..Default::default() });
        }
        if self.frame == 1 {
            self.find_checks(ctx);
        }
        if self.frame <= 1 && self.open.is_none() && self.results.is_none() && std::env::args().any(|a| a == "--open-first") {
            if let Some(&(id, _)) = self.rows(now).0.first() {
                self.open_message(id);
                // --eml <file>: that message's source, to check both views on a real layout.
                let args: Vec<String> = std::env::args().collect();
                let eml = args.iter().position(|a| a == "--eml").and_then(|p| args.get(p + 1));
                if let (true, Some(raw), Some(i)) = (self.shot_path.is_some(), eml.and_then(|p| std::fs::read(p).ok()), self.idx(id)) {
                    self.msgs[i].raw = Some(std::sync::Arc::new(raw));
                }
            }
            self.original_view = std::env::args().any(|a| a == "--original");
            if std::env::args().any(|a| a == "--reply") {
                if let Some(id) = self.open {
                    self.open_reply(id);
                    self.compose.review_open = std::env::args().any(|a| a == "--review");
                }
            }
        }
        self.handle_keys(ctx, t, now);
        // Sync, menu and keyboard changes above may have moved mail: lists are worked out afresh below.
        self.forget_lists();
        let pal = self.pal();
        if self.preview_settings {
            // --settings-preview: draw the Settings window's content in the main window (for checks).
            self.settings_panels(ctx, now, t);
            self.toast_area(ctx, t);
            return;
        }
        let body_fill = if cfg!(target_os = "macos") { window_shape(ctx, pal.bg) } else { pal.bg };
        egui::CentralPanel::default().frame(egui::Frame::none().fill(body_fill)).show(ctx, |ui| {
            if self.compose.open {
                // The field isn't on this screen: it must not stay open unseen.
                self.find.open = false;
                self.compose_screen(ui, t);
                return;
            }
            let home = self.sender_open.is_none() && self.open.is_none() && self.results.is_none();
            self.top_bar(ui, t, home);
            if self.sender_open.is_some() {
                self.sender_page(ui, now, t);
            } else if self.open.is_some() {
                self.reader(ui, now, t);
            } else if self.results.is_some() {
                self.results_page(ui);
            } else {
                self.home(ui, now, t);
            }
        });
        self.snooze_window(ctx, now, t);
        self.settings_window(ctx, now, t);
        self.toast_area(ctx, t);
        // A click or key may have changed mail while drawing: draw once more so it shows at once.
        if ctx.input(|i| !i.events.is_empty()) {
            ctx.request_repaint();
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}

impl App {
    fn apply_style(&self, ctx: &egui::Context) {
        let pal = self.pal();
        // egui keeps one style per theme and picks by the system's: pin it to ours, or the style
        // below lands on one and a window (Settings) draws with the other.
        ctx.set_theme(if self.background.dark() { egui::Theme::Dark } else { egui::Theme::Light });
        let mut v = if self.background.dark() { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.panel_fill = pal.bg;
        v.window_fill = pal.card;
        v.window_stroke = Stroke::new(1.0, pal.faint);
        v.window_shadow = egui::epaint::Shadow { offset: vec2(0.0, 8.0), blur: 28.0, spread: 0.0, color: Color32::from_black_alpha(28) };
        v.popup_shadow = soft_shadow();
        v.window_rounding = Rounding::same(16.0);
        v.menu_rounding = Rounding::same(12.0);
        v.extreme_bg_color = if self.background.dark() { Color32::from_rgb(0x26, 0x26, 0x2A) } else { Color32::from_rgb(0xF6, 0xF5, 0xF2) };
        v.override_text_color = Some(pal.ink);
        v.selection.bg_fill = pal.blue.linear_multiply(0.25);
        v.selection.stroke = Stroke::new(1.0, pal.blue);
        v.hyperlink_color = pal.link;
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.rounding = Rounding::same(10.0);
        }
        v.widgets.inactive.weak_bg_fill = pal.chip_bg;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.hovered.weak_bg_fill = pal.faint;
        v.widgets.hovered.bg_stroke = Stroke::NONE;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.faint);
        // Scroll bar handle: light grey at rest, grey on hover, darker grey while dragging.
        let (rest, hover, drag) = if self.background.dark() {
            (Color32::from_rgb(0x4A, 0x4A, 0x50), Color32::from_rgb(0x66, 0x66, 0x6C), Color32::from_rgb(0x80, 0x80, 0x86))
        } else {
            (Color32::from_rgb(0xD8, 0xD7, 0xD3), Color32::from_rgb(0xB6, 0xB5, 0xB1), Color32::from_rgb(0x9A, 0x99, 0x95))
        };
        v.widgets.inactive.bg_fill = rest;
        v.widgets.hovered.bg_fill = hover;
        v.widgets.active.bg_fill = drag;
        ctx.set_visuals(v);
        ctx.style_mut(|s| {
            s.spacing.item_spacing = vec2(8.0, 6.0);
            s.spacing.button_padding = vec2(12.0, 6.0);
            s.spacing.window_margin = egui::Margin::same(18.0);
            // Scroll bars always shown at full width, in their own lane with a gap from the content.
            s.spacing.scroll = egui::style::ScrollStyle {
                floating: false,
                bar_width: 8.0,
                handle_min_length: 32.0,
                bar_inner_margin: 12.0,
                bar_outer_margin: 2.0,
                foreground_color: false,
                ..egui::style::ScrollStyle::solid()
            };
            s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.0));
            s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(14.0));
            s.text_styles.insert(egui::TextStyle::Heading, FontId::proportional(18.0));
        });
    }

    fn handle_keys(&mut self, ctx: &egui::Context, t: f64, now: DateTime<Local>) {
        let (cmd, k, n, comma, bracket) = ctx.input(|i| {
            (i.modifiers.command, i.key_pressed(Key::K), i.key_pressed(Key::N), i.key_pressed(Key::Comma), i.key_pressed(Key::OpenBracket))
        });
        // Open at the start of the frame: whatever key closes it must do nothing else.
        let finding = self.find.open;
        if cmd && k {
            self.toggle_find(t);
        }
        if cmd && n {
            self.new_compose();
        }
        if cmd && comma {
            self.settings_open = true;
        }
        if cmd && bracket {
            self.go_back();
        }
        // Alt+Cmd 1-4: All Inboxes, Sent, Starred, Drafts. Cmd 1-9: one account's inbox.
        let nums = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
        let alt_down = ctx.input(|i| i.modifiers.alt);
        for (n, key) in nums.iter().enumerate() {
            if cmd && ctx.input(|i| i.key_pressed(*key)) {
                if alt_down {
                    match n {
                        0 => self.go_inbox(None),
                        1 => self.go_view(View::Sent),
                        2 => self.go_view(View::Starred),
                        3 => self.go_view(View::Drafts),
                        _ => {}
                    }
                } else if n < self.accounts.len() {
                    self.go_inbox(Some(n));
                }
                self.menu_open = false;
            }
        }
        // Reply: double press ⌥ (shown on the original's Reply button).
        let alt = ctx.input(|i| i.modifiers.alt && !i.modifiers.command && !i.modifiers.shift);
        // Not while writing: ⌥ also moves by word, and a new reply would replace the draft.
        let writing = ctx.wants_keyboard_input() || finding || self.find.open || self.compose.open;
        if alt && !self.alt_was_down && !writing {
            if t - self.last_alt_press < DOUBLE_PRESS_SECONDS {
                if let Some(id) = self.open {
                    self.open_reply(id);
                }
                self.last_alt_press = -10.0;
            } else {
                self.last_alt_press = t;
            }
        }
        self.alt_was_down = alt;

        if ctx.wants_keyboard_input() || finding || self.find.open || self.snooze.is_some() || cmd || self.compose.open {
            return;
        }
        let pressed = |key| ctx.input(|i| i.key_pressed(key));
        if pressed(Key::Escape) {
            self.go_back();
        }
        if pressed(Key::C) {
            self.new_compose();
        }
        if self.results.is_some() && self.sender_open.is_none() {
            self.result_keys(ctx);
        }
        let (rows, read) = if self.results.is_some() { (vec![], vec![]) } else { self.rows(now) };
        let mut order: Vec<usize> = rows.iter().map(|r| r.0).collect();
        if self.show_read_today {
            order.extend(read);
        }
        let cur = self.current();
        let pos = cur.and_then(|s| order.iter().position(|&x| x == s));
        let mut moved = None;
        if pressed(Key::J) || pressed(Key::ArrowDown) {
            moved = order.get(pos.map_or(0, |p| (p + 1).min(order.len().saturating_sub(1)))).copied();
        }
        if pressed(Key::K) || pressed(Key::ArrowUp) {
            moved = order.get(pos.map_or(0, |p| p.saturating_sub(1))).copied();
        }
        if let Some(m) = moved {
            if self.open.is_some() {
                self.open_message(m);
            } else {
                self.selected = Some(m);
            }
        }
        if self.open.is_none() && self.results.is_none() && (pressed(Key::Enter) || pressed(Key::O)) {
            if let Some(s) = self.selected {
                self.open_message(s);
            }
        }
        if let Some(id) = cur {
            if pressed(Key::U) {
                if let Some(i) = self.idx(id) {
                    let u = !self.msgs[i].unread;
                    self.set_unread(&[id], u);
                }
            }
            if pressed(Key::E) {
                self.move_to(id, Folder::Archive, t);
            }
            if pressed(Key::R) {
                self.open_reply(id);
            }
        }
        // A and S act on the mail being read, never on a row of the list, nor on a mail hidden
        // behind its sender's page. Both close it, so a second press does nothing.
        let reading = if self.sender_open.is_none() { self.open } else { None };
        if let Some((id, folder)) = reading.and_then(|id| self.idx(id).map(|i| (id, self.msgs[i].folder))) {
            if pressed(Key::T) {
                self.add_todo(id, t);
            }
            if pressed(Key::A) {
                if !matches!(folder, Folder::Archive | Folder::Trash | Folder::Spam | Folder::Sent) {
                    self.move_to(id, Folder::Archive, t);
                }
            } else if pressed(Key::S) && folder != Folder::Spam && folder != Folder::Sent {
                self.mark_spam(id, t);
            }
        }
        let bang = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(t) if t == "!")));
        if let (true, Some(id)) = (bang, cur) {
            if self.idx(id).map_or(false, |i| self.msgs[i].folder == Folder::Spam) {
                self.not_spam(id, t);
            } else {
                self.mark_spam(id, t);
            }
        }
        let tabs = [View::Today, View::Bucket(Bucket::Primary), View::Bucket(Bucket::Orders), View::Bucket(Bucket::Other), View::Starred];
        for (k, v) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5].iter().zip(tabs) {
            if pressed(*k) {
                self.close_results();
                self.view = v;
                self.open = None;
            }
        }
    }

    /// The strip at the very top: "…" quick actions and the "Search or ask" field.
    fn top_bar(&mut self, ui: &mut Ui, t: f64, home: bool) {
        let pal = self.pal();
        let full = ui.max_rect();
        let strip = Rect::from_min_size(full.min, vec2(full.width(), 44.0));
        let drag = ui.interact(strip, egui::Id::new("drag_strip"), Sense::click_and_drag());
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if home {
            ui.add_space(44.0);
            return;
        }
        let left = 16.0;
        let mut child = ui.child_ui(Rect::from_min_size(full.min + vec2(left, 9.0), vec2(400.0, 28.0)), egui::Layout::left_to_right(egui::Align::Center), None);
        child.spacing_mut().item_spacing.x = 8.0;
        if icon_button(&mut child, pal, Icon::Gear, 26.0, true).on_hover_text("Settings (⌘,)").clicked() {
            self.settings_open = true;
        }
        let at = child.cursor().left_top();
        self.find_field(ui, Rect::from_min_size(pos2(at.x, strip.top() + 10.0), vec2(finder::IDLE_W, 26.0)), t);
        ui.add_space(44.0);
    }

    fn column_rect(&self, ui: &Ui) -> Rect {
        let r = ui.available_rect_before_wrap();
        let margin = (r.width() * 0.055).clamp(24.0, 100.0);
        Rect::from_min_max(pos2(r.left() + margin, r.top()), pos2(r.right() - margin, r.bottom()))
    }

    fn view_title(&self) -> String {
        match self.view {
            View::Today | View::Bucket(_) => match self.account_filter {
                None => "All Inboxes".to_string(),
                Some(a) => self.accounts[a].alias.clone(),
            },
            View::Snoozed => "Snoozed".into(),
            View::Starred => "Starred".into(),
            View::Sent => "Sent".into(),
            View::Drafts => "Drafts".into(),
            View::Archive => "Archive".into(),
            View::Spam => "Spam".into(),
            View::Trash => "Trash".into(),
        }
    }

    fn home(&mut self, ui: &mut Ui, now: DateTime<Local>, t: f64) {
        let pal = self.pal();
        let col = self.column_rect(ui);
        let mut ui = ui.child_ui(col, egui::Layout::top_down(egui::Align::Min), None);
        ui.add_space(16.0);
        // Header: title + chooser on the left, status, tools and Compose on the right.
        let mut menu_anchor_y = 0.0;
        let title_left = ui.cursor().left();
        ui.horizontal(|ui| {
            let title = self.view_title();
            bold(ui, &title, 28.0, pal.ink);
            ui.add_space(4.0);
            let open = self.menu_open;
            let chooser = shape_button(ui, Vec2::splat(28.0), if open { pal.pill } else { pal.faint.linear_multiply(0.7) }, if open { pal.pill } else { pal.faint }, |p, r| {
                icons::draw(p, Rect::from_center_size(r.center(), Vec2::splat(11.0)), if open { Icon::ChevronUp } else { Icon::ChevronDown }, if open { pal.pill_ink } else { pal.ink });
            });
            menu_anchor_y = chooser.rect.bottom();
            if chooser.on_hover_text("Mailboxes and accounts").clicked() {
                self.menu_open = !self.menu_open;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let compose = shape_button(ui, vec2(138.0, 40.0), pal.pill, pal.pill.linear_multiply(0.85), |p, r| {
                    icons::draw(p, Rect::from_center_size(r.left_center() + vec2(20.0, 0.0), Vec2::splat(14.0)), Icon::Compose, pal.pill_ink);
                    p.text(r.left_center() + vec2(34.0, 0.0), Align2::LEFT_CENTER, "Compose", FontId::proportional(14.0), pal.pill_ink);
                    p.text(r.left_center() + vec2(34.5, 0.0), Align2::LEFT_CENTER, "Compose", FontId::proportional(14.0), pal.pill_ink);
                    let k = Rect::from_center_size(r.right_center() - vec2(20.0, 0.0), vec2(18.0, 18.0));
                    p.rect_filled(k, 4.0, pal.pill_ink.linear_multiply(0.18));
                    p.text(k.center(), Align2::CENTER_CENTER, "C", FontId::proportional(10.5), pal.pill_ink);
                });
                if compose.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.new_compose();
                }
                let gear = shape_button(ui, Vec2::splat(40.0), pal.card, pal.hover, |p, r| {
                    icons::draw(p, Rect::from_center_size(r.center(), Vec2::splat(17.0)), Icon::Gear, pal.ink);
                });
                if gear.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Settings (⌘,)").clicked() {
                    self.settings_open = true;
                }
                // The search takes the rest of the row.
                ui.add_space(6.0);
                let w = (ui.available_width() - 16.0).max(160.0);
                let (r, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
                self.find_field(ui, r, t);
            });
        });
        if self.menu_open {
            let ctx = ui.ctx().clone();
            self.mailbox_menu(&ctx, pos2(title_left - 16.0, menu_anchor_y + 10.0));
        }
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            self.tabs(ui, now);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.list_tools(ui, now, t);
            });
        });
        ui.add_space(14.0);

        let (rows, read) = self.rows(now);
        let archived = self.archived_fold(now);
        let view_h = ui.available_height();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut ui, |ui| {
            let top = ui.cursor().top();
            if rows.is_empty() {
                egui::Frame::none().fill(pal.card).rounding(18.0).shadow(soft_shadow()).inner_margin(egui::Margin::symmetric(24.0, 28.0)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let (title, sub) = match self.view {
                        View::Today | View::Bucket(_) if !read.is_empty() || !archived.is_empty() => ("All caught up", "Nothing new."),
                        View::Today => ("No mail today", "Earlier mail is still available in People, Orders, and Others."),
                        View::Snoozed => ("Nothing snoozed", "Messages you snooze will wait here until they return to your inbox."),
                        _ => ("Everything is read", "Nothing here right now."),
                    };
                    ui.label(RichText::new(title).size(15.0).strong());
                    ui.label(RichText::new(sub).size(13.0).color(pal.muted));
                });
            } else {
                egui::Frame::none().fill(pal.card).rounding(list_r()).shadow(soft_shadow()).inner_margin(egui::Margin::symmetric(0.0, 6.0)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let n = rows.len();
                    for (k, (id, count)) in rows.into_iter().enumerate() {
                        self.list_row(ui, id, count, t, (k == 0, k + 1 == n));
                    }
                });
            }
            if !read.is_empty() || !archived.is_empty() {
                // Read and Archived sit at the bottom of the window while there is room, and go
                // down with the list when the new mail fills it.
                let used = ui.cursor().top() - top;
                ui.add_space((view_h - used - self.folds_h - 30.0).max(12.0));
                let start = ui.cursor().top();
                self.home_folds(ui, &read, &archived, t);
                let h = ui.cursor().top() - start;
                if (h - self.folds_h).abs() > 0.5 {
                    self.folds_h = h;
                    ui.ctx().request_repaint();
                }
            }
            ui.add_space(30.0);
        });
    }

    /// What each item of the Mac menu bar does.
    fn menu_action(&mut self, a: menubar::MenuAction, ctx: &egui::Context, t: f64) {
        use menubar::MenuAction as M;
        let now = Local::now();
        let cur = self.current();
        match a {
            M::Settings => self.settings_open = true,
            M::NewMessage => self.new_compose(),
            M::AddAccount => {
                self.settings_open = true;
                self.settings_page = SettingsPage::Accounts;
                if self.add_form.is_none() {
                    self.add_form = Some(AddForm { port: "993".into(), ..Default::default() });
                }
            }
            M::AllInboxes => self.go_inbox(None),
            M::Sent => self.go_view(View::Sent),
            M::Starred => self.go_view(View::Starred),
            M::Search => self.toggle_find(t),
            M::CompactLayout => self.compact = !self.compact,
            M::CheckMail => {
                if self.real_mode() {
                    self.sync_all(ctx, t);
                } else {
                    self.toast(t, "Sample mail · add an account in Settings → Accounts", None);
                }
            }
            M::Reply | M::ReplyAll | M::Forward => {
                if let Some(id) = cur {
                    self.open_reply(id);
                    if a != M::Reply && self.compose.open {
                        if let Some(i) = self.idx(id) {
                            let m = self.msgs[i].clone();
                            self.set_mode(if a == M::ReplyAll { ReplyMode::ReplyAll } else { ReplyMode::Forward }, &m);
                        }
                    }
                } else {
                    self.toast(t, "Select a message first", None);
                }
            }
            M::Archive | M::ToggleRead | M::MarkSpam | M::Snooze => {
                let Some(id) = cur else {
                    self.toast(t, "Select a message first", None);
                    return;
                };
                match a {
                    M::Archive => self.move_to(id, Folder::Archive, t),
                    M::ToggleRead => {
                        if let Some(i) = self.idx(id) {
                            let u = !self.msgs[i].unread;
                            self.set_unread(&[id], u);
                        }
                    }
                    M::MarkSpam => {
                        if self.idx(id).map_or(false, |i| self.msgs[i].folder == Folder::Spam) {
                            self.not_spam(id, t);
                        } else {
                            self.mark_spam(id, t);
                        }
                    }
                    _ => self.open_snooze(id, now),
                }
            }
        }
    }

    /// Send a read/star change for these messages to their mail servers (IMAP mail only).
    fn server_change(&mut self, ids: &[usize], change: sync::Change) {
        if !self.real_mode() {
            return;
        }
        for (ai, mailbox, uids, expect) in self.by_folder(ids) {
            self.send_change(ai, mailbox, uids, expect, change);
        }
    }

    /// These messages grouped for the server: (account, folder, ids there, what they must look
    /// like). Those the server has no settled place for are left out.
    fn by_folder(&self, ids: &[usize]) -> Vec<(usize, String, Vec<u32>, Vec<sync::Expect>)> {
        let mut groups: HashMap<(usize, &str, bool), (Vec<u32>, Vec<sync::Expect>)> = HashMap::new();
        for m in ids.iter().filter_map(|id| self.idx(*id)).map(|i| &self.msgs[i]) {
            let Some((mailbox, uid)) = m.server_place() else { continue };
            let g = groups.entry((m.account, mailbox, m.found.is_some())).or_default();
            g.0.push(uid);
            if m.found.is_some() {
                g.1.push(sync::Expect { uid, from_addr: m.from_addr.clone(), subject: m.subject.clone(), received: m.received });
            }
        }
        groups.into_iter().map(|((ai, mailbox, _), (uids, expect))| (ai, mailbox.to_string(), uids, expect)).collect()
    }

    fn send_change(&mut self, ai: usize, mailbox: String, uids: Vec<u32>, expect: Vec<sync::Expect>, change: sync::Change) {
        let Some(acc) = self.cfg.accounts.get(ai).cloned() else { return };
        let Ok(pw) = sync::load_password(&acc.email) else {
            // What a search found has no later sync to put it right.
            if !expect.is_empty() {
                let t = self.ectx.input(|i| i.time);
                self.change_done(&acc.email, &mailbox, uids, change, Some("the password is missing on this Mac".into()), t);
            }
            return;
        };
        for u in &uids {
            self.pending_flags.insert((acc.email.clone(), mailbox.clone(), *u));
        }
        sync::send_change(acc, pw, mailbox, uids, expect, change, self.sync_tx.clone(), self.ectx.clone());
    }

    /// Move these messages on the server now (no Undo window).
    fn server_move(&mut self, ids: &[usize], dest: sync::Dest) {
        let groups = self.by_folder(ids);
        for id in ids {
            if let Some(i) = self.idx(*id) {
                if self.msgs[i].server_place().is_some() {
                    self.msgs[i].server_box = Some(format!("→{}", dest.name()));
                }
            }
        }
        for (ai, mailbox, uids, expect) in groups {
            self.send_change(ai, mailbox, uids, expect, sync::Change::Move(dest));
        }
    }

    /// Hold a server move until the Undo toast has gone.
    fn queue_move(&mut self, id: usize, dest: sync::Dest, t: f64) {
        if self.real_mode() && self.idx(id).map_or(false, |i| self.msgs[i].server_place().is_some()) {
            self.pending_moves.retain(|(m, _, _)| *m != id);
            self.pending_moves.push((id, t + 5.5, dest));
        }
    }

    /// Moves whose Undo window has passed go to the server, unless they were undone.
    fn flush_moves(&mut self, t: f64) {
        let due: Vec<(usize, f64, sync::Dest)> = self.pending_moves.iter().filter(|(_, at, _)| *at <= t).copied().collect();
        if due.is_empty() {
            return;
        }
        self.pending_moves.retain(|(_, at, _)| *at > t);
        for (id, _, dest) in due {
            let still = self.idx(id).map_or(false, |i| {
                let f = self.msgs[i].folder;
                matches!((dest, f), (sync::Dest::Archive, Folder::Archive) | (sync::Dest::Trash, Folder::Trash) | (sync::Dest::Spam, Folder::Spam))
            });
            if still {
                self.server_move(&[id], dest);
            }
        }
    }

    /// Returns the messages it actually changed, which is what an Undo has to put back:
    /// marking a whole mailbox read must not then mark as unread the ones already read.
    fn set_unread(&mut self, ids: &[usize], unread: bool) -> Vec<usize> {
        let mut changed = Vec::new();
        for id in ids {
            if let Some(i) = self.idx(*id) {
                if self.msgs[i].unread != unread {
                    self.msgs[i].unread = unread;
                    changed.push(*id);
                }
            }
        }
        self.server_change(&changed, sync::Change::Seen(!unread));
        changed
    }

    /// Add to todo: the mail becomes a task in Reminders or OpenTodo (Settings → To-do).
    fn add_todo(&mut self, id: usize, t: f64) {
        let Some(i) = self.idx(id) else { return };
        let m = &self.msgs[i];
        let title = if m.subject.trim().is_empty() { format!("Mail from {}", m.from_name) } else { m.subject.clone() };
        let message_id = m.raw.as_ref().and_then(|r| mail_parser::MessageParser::default().parse(r.as_slice()).and_then(|p| p.message_id().map(|x| x.to_string())));
        let account = self.cfg.accounts.get(m.account);
        let enc = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
        let mut note = format!("From: {} <{}>\n", m.from_name, m.from_addr);
        if !m.to.trim().is_empty() {
            note.push_str(&format!("To: {}\n", m.to.trim()));
        }
        note.push_str(&format!("Date: {}\n", m.received.format("%a %-d %b %Y, %H:%M")));
        if let Some(a) = account {
            note.push_str(&format!("Account: {}\n", a.email));
        }
        // Where to find the mail again: Gmail on the web, and Apple Mail (message: link).
        if let Some(mid) = &message_id {
            note.push('\n');
            if let Some(a) = account.filter(|a| a.host == "imap.gmail.com") {
                note.push_str(&format!("Open in Gmail: https://mail.google.com/mail/u/{}/#search/rfc822msgid%3A{}\n", a.email, enc(mid)));
            }
            note.push_str(&format!("Open in Mail: message://%3C{}%3E\n", enc(mid)));
        }
        // The links the mail gives (tracking and unsubscribe links left out).
        let mut links: Vec<String> = Vec::new();
        for w in m.body.split(|c: char| c.is_whitespace() || c == '<' || c == '>' || c == '"' || c == '(' || c == ')') {
            let w = w.trim_end_matches(|c: char| ".,;:!?]'".contains(c));
            let low = w.to_ascii_lowercase();
            if (low.starts_with("https://") || low.starts_with("http://")) && w.len() < 300 && !low.contains("unsubscribe") && !links.iter().any(|l| l == w) {
                links.push(w.to_string());
            }
            if links.len() == 5 {
                break;
            }
        }
        if !links.is_empty() {
            note.push_str("\nLinks in the mail:\n");
            for l in &links {
                note.push_str(&format!("- {l}\n"));
            }
        }
        // The start of the mail itself.
        let text: String = m.body.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n");
        if !text.is_empty() {
            let mut cut: String = text.chars().take(1200).collect();
            if cut.len() < text.len() {
                cut.push_str(" …");
            }
            note.push_str(&format!("\n---\n{cut}\n"));
        }
        let target = self.cfg.todo.target;
        self.toast(t, match target { sync::TodoTarget::Reminders => "Adding to Reminders…", sync::TodoTarget::OpenTodo => "Adding to OpenTodo…" }, None);
        todo::add(target, self.cfg.todo.opentodo_url.clone(), self.cloud_token.clone(), todo::Task { title, note, message_id }, self.todo_tx.clone(), self.ectx.clone());
    }

    fn toggle_star(&mut self, id: usize) {
        if let Some(i) = self.idx(id) {
            let on = !self.msgs[i].starred;
            self.msgs[i].starred = on;
            self.server_change(&[id], sync::Change::Flagged(on));
        }
    }

    /// Put a sent message in the Sent list (raw = the text the server got, for the Original view).
    fn file_sent(&mut self, o: Outgoing, raw: Option<Vec<u8>>, now: DateTime<Local>) {
        let account = o.draft.from_account.min(self.accounts.len().saturating_sub(1));
        self.msgs.push(Msg {
            id: o.id,
            account,
            from_name: "Me".into(),
            from_addr: self.accounts.get(account).map(|a| a.address.clone()).unwrap_or_default(),
            to: o.draft.to,
            subject: o.draft.subject,
            body: o.draft.body,
            received: now,
            unread: false,
            starred: false,
            bulk: false,
            folder: Folder::Sent,
            bucket: Bucket::Primary,
            snoozed_until: None,
            attention: None,
            tags: vec![],
            uid: None,
            raw: raw.map(std::sync::Arc::new),
            server_box: None,
            invite: None,
            found: None,
        });
    }

    /// Hand one outbox message to its account's outgoing server.
    fn dispatch_send(&mut self, id: usize, t: f64) {
        let Some(p) = self.outbox.iter().position(|o| o.id == id) else { return };
        let ai = self.outbox[p].draft.from_account;
        let Some(acc) = self.cfg.accounts.get(ai).cloned() else {
            let o = self.outbox.remove(p);
            self.compose = Compose { open: true, focus_body: true, ..o.draft };
            self.toast(t, "Choose which account it comes from, then send again", None);
            return;
        };
        let pw = match sync::load_password(&acc.email) {
            Ok(pw) => pw,
            Err(_) => {
                let o = self.outbox.remove(p);
                self.compose = Compose { open: true, focus_body: true, ..o.draft };
                self.toast(t, format!("Not sent: the password for {} is missing on this Mac (Settings → Accounts)", acc.email), None);
                return;
            }
        };
        let d = &self.outbox[p].draft;
        let in_reply_to = d.reply_to.and_then(|rid| self.idx(rid)).and_then(|i| {
            let raw = source_of(&self.msgs[i]);
            mail_parser::MessageParser::default().parse(&raw).and_then(|m| m.message_id().map(|s| s.to_string()))
        });
        let mail = sync::OutMail {
            calendar: None,
            html: match (&d.signed, self.signature(ai)) {
                (Some(block), Some(sig)) if sync::sig_is_html(&sig) => Some(sync::body_html(&d.body, block, &sig)),
                _ => None,
            },
            from_name: acc.name.clone(),
            to: d.to.clone(),
            cc: d.cc.clone(),
            bcc: d.bcc.clone(),
            subject: d.subject.clone(),
            body: d.body.clone(),
            attachments: d.attachments.clone(),
            in_reply_to,
        };
        self.outbox[p].sending = true;
        self.toast = Some(Toast { text: "Sending…".into(), until: t + 60.0, undo: None });
        sync::send_mail(acc, pw, mail, id, self.sync_tx.clone(), self.ectx.clone());
    }

    /// Open a draft in the editor.
    fn edit_draft(&mut self, id: usize) {
        self.close_results();
        let Some(i) = self.idx(id) else { return };
        let m = &self.msgs[i];
        let cc = m.raw.as_ref().and_then(|raw| {
            let p = mail_parser::MessageParser::default().parse(raw.as_slice())?;
            let list: Vec<String> = p.cc()?.iter().filter_map(|a| a.address().map(|x| x.to_string())).collect();
            Some(list.join(", "))
        }).unwrap_or_default();
        self.compose = Compose {
            open: true,
            to: m.to.clone(),
            show_cc: !cc.is_empty(),
            cc,
            subject: m.subject.clone(),
            body: m.body.trim_end().to_string(),
            from_account: m.account,
            focus_body: true,
            draft_of: m.uid.zip(m.server_box.clone()).map(|(u, b)| (b, u)),
            draft_msg: Some(id),
            ..Default::default()
        };
        self.to_draft.clear();
    }

    /// A draft is done with (sent or discarded): out of the list here and off the server.
    fn forget_draft(&mut self, server: Option<(String, u32)>, local: Option<usize>) {
        if let Some(i) = local.and_then(|id| self.idx(id)) {
            let ai = self.msgs[i].account;
            self.msgs.remove(i);
            if let Some((b, u)) = server {
                if let Some(acc) = self.cfg.accounts.get(ai).cloned() {
                    if let Ok(pw) = sync::load_password(&acc.email) {
                        sync::delete_draft(acc, pw, b, u);
                    }
                }
            }
            self.save_cache();
        }
    }

    /// Save what is in the editor to the account's Drafts folder, and close the editor.
    fn save_draft(&mut self, t: f64) {
        self.commit_to_draft();
        let ai = self.compose.from_account.min(self.cfg.accounts.len().saturating_sub(1));
        let Some(acc) = self.cfg.accounts.get(ai).cloned() else {
            self.toast(t, "Add an account to save drafts", None);
            return;
        };
        let Ok(pw) = sync::load_password(&acc.email) else {
            self.toast(t, format!("Not saved: the password for {} is missing on this Mac (Settings → Accounts)", acc.email), None);
            return;
        };
        let c = std::mem::take(&mut self.compose);
        self.to_draft.clear();
        let mail = sync::OutMail {
            calendar: None,
            html: None,
            from_name: acc.name.clone(),
            to: c.to.clone(),
            cc: c.cc.clone(),
            bcc: c.bcc.clone(),
            subject: c.subject.clone(),
            body: c.body.clone(),
            attachments: c.attachments.clone(),
            in_reply_to: None,
        };
        // The row in Drafts shows at once; the server's id comes back with DraftSaved.
        if let Some(i) = c.draft_msg.and_then(|id| self.idx(id)) {
            self.msgs.remove(i);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.msgs.push(Msg {
            id,
            account: ai,
            from_name: "Me".into(),
            from_addr: acc.email.clone(),
            to: c.to.clone(),
            subject: c.subject.clone(),
            body: c.body.clone(),
            received: Local::now(),
            unread: false,
            starred: false,
            bulk: false,
            folder: Folder::Drafts,
            bucket: Bucket::Primary,
            snoozed_until: None,
            attention: None,
            tags: vec![],
            uid: None,
            raw: None,
            server_box: None,
            invite: None,
            found: None,
        });
        self.draft_backup.insert(id, c);
        self.toast(t, "Saving to Drafts…", None);
        let replaces = self.draft_backup.get(&id).and_then(|c| c.draft_of.clone());
        sync::save_draft(acc, pw, mail, replaces, id, self.sync_tx.clone(), self.ectx.clone());
    }

    /// The server answered a Save draft.
    fn draft_saved(&mut self, id: usize, result: Result<(String, Option<u32>), String>, t: f64) {
        let c = self.draft_backup.remove(&id);
        match result {
            Ok((b, uid)) => {
                if let Some(i) = self.idx(id) {
                    self.msgs[i].server_box = Some(b);
                    self.msgs[i].uid = uid;
                }
                self.save_cache();
                self.toast(t, "Saved in Drafts", None);
            }
            Err(e) => {
                // Nothing is lost: the draft comes back in the editor.
                if let Some(i) = self.idx(id) {
                    self.msgs.remove(i);
                }
                if let Some(c) = c {
                    if !self.compose.open {
                        self.compose = Compose { open: true, focus_body: true, draft_msg: None, ..c };
                    }
                }
                self.toast = Some(Toast { text: format!("Draft not saved: {e}"), until: t + 12.0, undo: None });
            }
        }
    }

    /// The outgoing server answered for one outbox message.
    fn sent_done(&mut self, out_id: usize, result: Result<Vec<u8>, String>, t: f64) {
        let Some(p) = self.outbox.iter().position(|o| o.id == out_id) else { return };
        let o = self.outbox.remove(p);
        match result {
            Ok(raw) => {
                let (server, local) = (o.draft.draft_of.clone(), o.draft.draft_msg);
                self.forget_draft(server, local);
                self.file_sent(o, Some(raw), Local::now());
                self.toast(t, "Sent", None);
            }
            Err(e) => {
                // Nothing is lost: the draft comes back in the editor.
                self.compose = Compose { open: true, focus_body: true, ..o.draft };
                self.toast = Some(Toast { text: format!("Not sent: {e}"), until: t + 12.0, undo: None });
            }
        }
    }

    fn go_inbox(&mut self, account: Option<usize>) {
        self.close_results();
        self.account_filter = account;
        self.view = View::Today;
        self.open = None;
        self.selected = None;
    }

    fn go_view(&mut self, v: View) {
        self.close_results();
        self.view = v;
        self.open = None;
        self.selected = None;
    }

    /// One row of the mailbox menu: round icon, shortcut badge, name, and a count or dot.
    fn menu_row(&self, ui: &mut Ui, icon: Icon, key: &str, label: &str, right: Option<String>, dot: bool, selected: bool) -> bool {
        let pal = self.pal();
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
        let p = ui.painter();
        if selected {
            p.rect_filled(r, 14.0, if self.background.dark() { pal.faint } else { Color32::from_rgb(0xEE, 0xED, 0xE9) });
        } else if resp.hovered() {
            p.rect_filled(r, 14.0, pal.hover);
        }
        let c = r.left_center() + vec2(26.0, 0.0);
        p.circle_filled(c, 16.0, if selected { pal.card } else { pal.chip_bg });
        icons::draw(p, Rect::from_center_size(c, Vec2::splat(14.0)), icon, pal.ink);
        let mut x = r.left() + 52.0;
        if !key.is_empty() {
            let kg = ui.fonts(|f| f.layout_no_wrap(key.to_string(), FontId::proportional(11.5), pal.muted));
            let kr = Rect::from_min_size(pos2(x, r.center().y - 11.0), vec2(kg.size().x + 14.0, 22.0));
            p.rect_filled(kr, 6.0, pal.chip_bg);
            p.galley(kr.center() - kg.size() / 2.0, kg, pal.muted);
            x = kr.right() + 12.0;
        }
        let ink = if selected { pal.ink } else { pal.ink.linear_multiply(0.75) };
        let reserve = if right.is_some() { 80.0 } else if dot { 34.0 } else { 16.0 };
        let lg = ui.fonts(|f| f.layout_job(one_line(label, 15.0, ink, (r.right() - x - reserve).max(60.0))));
        let lp = pos2(x, r.center().y - lg.size().y / 2.0);
        let lw = lg.size().x;
        p.galley(lp, lg.clone(), ink);
        if selected {
            p.galley(lp + vec2(0.5, 0.0), lg, ink);
        }
        if dot {
            p.circle_filled(pos2(lp.x + lw + 12.0, r.center().y), 3.0, pal.rust);
        }
        if let Some(txt) = right {
            p.text(r.right_center() - vec2(14.0, 0.0), Align2::RIGHT_CENTER, &txt, FontId::proportional(14.5), pal.rust);
            p.text(r.right_center() - vec2(13.5, 0.0), Align2::RIGHT_CENTER, &txt, FontId::proportional(14.5), pal.rust);
        }
        resp.clicked()
    }

    /// The mailbox menu under the title, as in the original: folders with their shortcuts,
    /// a row of icons for the other folders, the accounts, and Add Account.
    fn mailbox_menu(&mut self, ctx: &egui::Context, at: egui::Pos2) {
        let pal = self.pal();
        let mut close = false;
        let all_unread = self.msgs.iter().filter(|m| m.found.is_none() && m.folder == Folder::Inbox && m.snoozed_until.is_none() && m.unread && !self.blocked.contains(&m.from_addr)).count();
        let inbox_view = matches!(self.view, View::Today | View::Bucket(_));
        let area = egui::Area::new(egui::Id::new("mailbox_menu_area")).order(egui::Order::Foreground).fixed_pos(at).show(ctx, |ui| {
            egui::Frame::none()
                .fill(pal.card)
                .rounding(22.0)
                .shadow(egui::epaint::Shadow { offset: vec2(0.0, 10.0), blur: 30.0, spread: 0.0, color: Color32::from_black_alpha(30) })
                .inner_margin(egui::Margin::same(10.0))
                .show(ui, |ui| {
                    ui.set_width(330.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let new_txt = (all_unread > 0).then(|| format!("{all_unread} new"));
                    if self.menu_row(ui, Icon::Inbox, "⌥⌘1", "All Inboxes", new_txt, false, inbox_view && self.account_filter.is_none()) {
                        self.go_inbox(None);
                        close = true;
                    }
                    if self.menu_row(ui, Icon::Send, "⌥⌘2", "Sent", None, false, self.view == View::Sent) {
                        self.go_view(View::Sent);
                        close = true;
                    }
                    if self.menu_row(ui, Icon::Star, "⌥⌘3", "Starred", None, false, self.view == View::Starred) {
                        self.go_view(View::Starred);
                        close = true;
                    }
                    let drafts = self.msgs.iter().filter(|m| m.folder == Folder::Drafts && m.found.is_none() && self.account_filter.map_or(true, |a| m.account == a)).count();
                    if self.menu_row(ui, Icon::Compose, "⌥⌘4", "Drafts", (drafts > 0).then(|| drafts.to_string()), false, self.view == View::Drafts) {
                        self.go_view(View::Drafts);
                        close = true;
                    }
                    // The other folders, as a row of icons.
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let items = [(View::Trash, Icon::Trash, "Trash"), (View::Archive, Icon::Archive, "Archive"), (View::Spam, Icon::ArchiveX, "Spam"), (View::Snoozed, Icon::Clock, "Snoozed")];
                        let slot = ui.available_width() / items.len() as f32;
                        ui.spacing_mut().item_spacing.x = 0.0;
                        for (v, icon, name) in items {
                            let (r, resp) = ui.allocate_exact_size(vec2(slot, 36.0), Sense::click());
                            let sel = self.view == v;
                            let c = r.center();
                            if sel {
                                ui.painter().circle_filled(c, 16.0, pal.pill);
                            } else if resp.hovered() {
                                ui.painter().circle_filled(c, 16.0, pal.hover);
                            }
                            icons::draw(ui.painter(), Rect::from_center_size(c, Vec2::splat(15.0)), icon, if sel { pal.pill_ink } else { pal.ink });
                            if resp.on_hover_text(name).clicked() {
                                self.go_view(v);
                                close = true;
                            }
                        }
                    });
                    ui.add_space(6.0);
                    hline(ui, pal.faint);
                    ui.add_space(6.0);
                    for a in 0..self.accounts.len() {
                        let address = self.accounts[a].address.clone();
                        let unread = self.msgs.iter().any(|m| m.found.is_none() && m.account == a && m.folder == Folder::Inbox && m.snoozed_until.is_none() && m.unread);
                        let key = if a < 9 { format!("⌘{}", a + 1) } else { String::new() };
                        if self.menu_row(ui, Icon::Mail, &key, &address, None, unread, inbox_view && self.account_filter == Some(a)) {
                            self.go_inbox(Some(a));
                            close = true;
                        }
                    }
                    ui.add_space(6.0);
                    hline(ui, pal.faint);
                    ui.add_space(4.0);
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(r, 12.0, pal.hover);
                    }
                    icons::draw(ui.painter(), Rect::from_center_size(r.left_center() + vec2(22.0, 0.0), Vec2::splat(14.0)), Icon::Plus, pal.muted);
                    ui.painter().text(r.left_center() + vec2(44.0, 0.0), Align2::LEFT_CENTER, "Add Account", FontId::proportional(15.0), pal.muted);
                    if resp.clicked() {
                        self.settings_open = true;
                        self.settings_page = SettingsPage::Accounts;
                        if self.add_form.is_none() {
                            self.add_form = Some(AddForm { port: "993".into(), ..Default::default() });
                        }
                        close = true;
                    }
                });
        });
        // Close on Esc or a click outside the menu (the title button toggles it itself).
        let (esc, pressed_at) = ctx.input(|i| (i.key_pressed(Key::Escape), if i.pointer.any_pressed() { i.pointer.interact_pos() } else { None }));
        if let Some(p) = pressed_at {
            let on_title_row = p.y < at.y && p.y > at.y - 60.0 && p.x < at.x + 420.0;
            if !area.response.rect.contains(p) && !on_title_row {
                close = true;
            }
        }
        if close || esc {
            self.menu_open = false;
        }
    }

    /// The tabs: each says its name and how many unread mails it holds.
    fn tabs(&mut self, ui: &mut Ui, now: DateTime<Local>) {
        let pal = self.pal();
        let tabs = [
            (View::Today, "Today", Icon::Clock),
            (View::Bucket(Bucket::Primary), "People", Icon::Person),
            (View::Bucket(Bucket::Orders), "Orders", Icon::Bag),
            (View::Bucket(Bucket::Other), "Others", Icon::Doc),
            (View::Starred, "Starred", Icon::Star),
        ];
        egui::Frame::none().fill(pal.card).rounding(20.0).inner_margin(egui::Margin::same(4.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (v, name, icon) in tabs {
                    // Icons, as before; only Today also says its name. The others name themselves on hover.
                    let icon = if v == View::Starred && self.view == v { Icon::StarFilled } else { icon };
                    let named = v == View::Today;
                    let sel = self.view == v;
                    let count = if v == View::Starred { 0 } else { self.list(v, now).iter().filter(|&&id| self.idx(id).map_or(false, |i| self.msgs[i].unread)).count() };
                    let label = ui.fonts(|f| f.layout_no_wrap(if named { name.to_string() } else { String::new() }, FontId::proportional(14.0), pal.ink));
                    let lw = if named { label.size().x + 6.0 } else { 0.0 };
                    let badge = (count > 0).then(|| ui.fonts(|f| f.layout_no_wrap(count.to_string(), FontId::proportional(11.0), pal.ink)));
                    let bw = badge.as_ref().map_or(0.0, |g| (g.size().x + 10.0).max(18.0) + 6.0);
                    let w = 12.0 + 15.0 + lw + 12.0 + bw;
                    let r = shape_button(ui, vec2(w, 32.0), if sel { pal.pill } else { Color32::TRANSPARENT }, if sel { pal.pill } else { pal.hover }, |p, r| {
                        let ink = if sel { pal.pill_ink } else { pal.ink };
                        icons::draw(p, Rect::from_center_size(pos2(r.left() + 12.0 + 7.5, r.center().y), Vec2::splat(15.0)), icon, ink);
                        let x = r.left() + 12.0 + 15.0 + if named { 6.0 } else { 0.0 };
                        if named {
                            p.text(pos2(x, r.center().y), Align2::LEFT_CENTER, name, FontId::proportional(14.0), ink);
                            if sel {
                                p.text(pos2(x + 0.5, r.center().y), Align2::LEFT_CENTER, name, FontId::proportional(14.0), ink);
                            }
                        }
                        if let Some(g) = badge {
                            let bwid = (g.size().x + 10.0).max(18.0);
                            let br = Rect::from_center_size(pos2(x + if named { label.size().x } else { 0.0 } + 6.0 + bwid / 2.0, r.center().y), vec2(bwid, 18.0));
                            let (bg, fg) = if sel { (pal.pill_ink, pal.pill) } else { (pal.chip_bg, pal.ink) };
                            p.rect_filled(br, 9.0, bg);
                            p.text(br.center(), Align2::CENTER_CENTER, count.to_string(), FontId::proportional(11.0), fg);
                        }
                    });
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(name).clicked() {
                        self.view = v;
                    }
                }
            });
        });
    }

    /// Right of the tabs: unread only, mark all read, the sync state, refresh and compact.
    fn list_tools(&mut self, ui: &mut Ui, now: DateTime<Local>, t: f64) {
        let pal = self.pal();
        egui::Frame::none().fill(pal.card).rounding(20.0).inner_margin(egui::Margin::symmetric(6.0, 4.0)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let r = icon_button(ui, pal, Icon::Mail, 32.0, self.unread_only).on_hover_text(if self.unread_only { "Show all mail" } else { "Show unread mail only" });
            if self.unread_only {
                ui.painter().circle_filled(r.rect.right_top() + vec2(-7.0, 7.0), 3.0, pal.rust);
            }
            if r.clicked() {
                self.unread_only = !self.unread_only;
            }
            if icon_button(ui, pal, Icon::CheckCircle, 32.0, false).on_hover_text("Mark all as read").clicked() {
                let ids = self.list(self.view, now);
                let changed = self.set_unread(&ids, false);
                if changed.is_empty() {
                    self.toast(t, "Everything is already read", None);
                } else {
                    let n = changed.len();
                    self.toast(t, format!("{n} marked as read"), Some(UndoAction::SetUnread(changed)));
                }
            }
            let (sep, _) = ui.allocate_exact_size(vec2(10.0, 32.0), Sense::hover());
            ui.painter().line_segment([sep.center_top() + vec2(0.0, 8.0), sep.center_bottom() - vec2(0.0, 8.0)], Stroke::new(1.0, pal.faint));
            let (dot_color, dot_tip) = self.sync_dot(pal);
            let label = self.sync_label();
            let g = ui.fonts(|f| f.layout_no_wrap(label, FontId::proportional(13.0), pal.chip_ink));
            let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 26.0, 32.0), Sense::click());
            ui.painter().circle_filled(pos2(r.left() + 9.0, r.center().y), 3.5, dot_color);
            ui.painter().galley(pos2(r.left() + 18.0, r.center().y - g.size().y / 2.0), g, pal.chip_ink);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(dot_tip).clicked() {
                self.settings_page = SettingsPage::Sync;
                self.settings_open = true;
            }
            if icon_button(ui, pal, Icon::Refresh, 32.0, false).on_hover_text("Refresh").clicked() {
                if self.real_mode() {
                    let ctx = ui.ctx().clone();
                    self.sync_all(&ctx, t);
                } else {
                    self.toast(t, "Sample mail · add an account in Settings → Accounts", None);
                }
            }
            if icon_button(ui, pal, Icon::Lines, 32.0, false).on_hover_text(if self.compact { "Comfortable layout" } else { "Compact layout" }).clicked() {
                self.compact = !self.compact;
            }
        });
    }

    fn list_row(&mut self, ui: &mut Ui, id: usize, count: usize, t: f64, (first, last): (bool, bool)) {
        let pal = self.pal();
        let h = if self.compact { 34.0 } else { 44.0 };
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        // Rows outside the visible part of the list only take their space: nothing is drawn or laid out.
        if !ui.is_rect_visible(rect) {
            return;
        }
        let Some(i) = self.idx(id) else { return };
        let m = self.msgs[i].clone();
        let p = ui.painter_at(rect);
        // Geometry, not resp.hovered(): the action buttons sit inside this row, and egui
        // gives the hover to the top-most widget. Asking the row whether it is hovered made
        // the pill vanish the moment the pointer reached a button, which un-hovered the
        // button, which brought the pill back: a flicker loop.
        let over = ui.rect_contains_pointer(rect);
        let band = rect.shrink2(vec2(8.0, 2.0));
        if over || self.selected == Some(id) {
            let (rt, rb) = row_corners(first, last);
            shape::fill2(&p, band, rt, rb, pal.hover);
        }
        let cy = rect.center().y;
        let x0 = rect.left();
        if m.unread {
            p.circle_filled(pos2(x0 + 22.0, cy), 3.5, pal.blue);
        }
        let ar = if self.compact { 11.0 } else { 13.5 };
        paint_avatar(&p, pos2(x0 + 47.0, cy), ar, &m.from_name, None, pal.card, self.avatars.pic(&m.from_addr));
        // Unread mail: sender and subject in bold (drawn twice, a hair apart: Inter has one weight here).
        let name_ink = if m.unread { pal.ink } else { pal.chip_ink };
        let name = ui.fonts(|f| f.layout_job(one_line(&m.from_name, 14.0, name_ink, 135.0)));
        if m.unread {
            p.galley(pos2(x0 + 70.5, cy - name.size().y / 2.0), name.clone(), name_ink);
        }
        p.galley(pos2(x0 + 70.0, cy - name.size().y / 2.0), name, name_ink);

        // right side: chip, time, count
        let in_box = m.folder == Folder::Inbox && m.snoozed_until.is_none();
        let chip_text = if in_box { m.bucket.name().to_string() } else { self.view_title() };
        let (chip_bg, chip_ink) = if in_box { pal.bucket(m.bucket) } else { (pal.chip_bg, pal.chip_ink) };
        let chip = ui.fonts(|f| f.layout_no_wrap(chip_text, FontId::proportional(11.5), chip_ink));
        let chip_rect = Rect::from_min_size(pos2(rect.right() - 22.0 - chip.size().x - 16.0, cy - 10.0), vec2(chip.size().x + 16.0, 20.0));
        p.rect_filled(chip_rect, 6.0, chip_bg);
        p.galley(chip_rect.center() - chip.size() / 2.0, chip, chip_ink);
        let when = m.snoozed_until.map(|u| format!("Until {}", fmt_when(u))).unwrap_or_else(|| fmt_when(m.received));
        let time = ui.fonts(|f| f.layout_no_wrap(when, FontId::proportional(13.0), pal.chip_ink));
        let time_x = chip_rect.left() - 10.0 - time.size().x;
        p.galley(pos2(time_x, cy - time.size().y / 2.0), time, pal.chip_ink);
        let mut right_edge = time_x - 12.0;
        if count > 1 {
            let c = ui.fonts(|f| f.layout_no_wrap(count.to_string(), FontId::proportional(11.0), pal.chip_ink));
            let cr = Rect::from_min_size(pos2(right_edge - c.size().x - 12.0, cy - 9.0), vec2(c.size().x + 12.0, 18.0));
            p.rect_filled(cr, 9.0, pal.chip_bg);
            p.galley(cr.center() - c.size() / 2.0, c, pal.chip_ink);
            right_edge = cr.left() - 10.0;
        }
        if m.starred {
            icons::draw(&p, Rect::from_center_size(pos2(right_edge - 8.0, cy), Vec2::splat(13.0)), Icon::StarFilled, Color32::from_rgb(0xE8, 0xA8, 0x20));
            right_edge -= 22.0;
        }
        // subject + snippet
        let sx = x0 + 216.0;
        let head: String = mail::readable(&m.body.chars().take(3000).collect::<String>()).chars().take(300).collect();
        let snippet: String = head.split_whitespace().collect::<Vec<_>>().join(" ");
        let subject_ink = if m.unread { pal.ink } else { pal.chip_ink };
        // Only the start of the body can fit on one line: don't lay out the whole message.
        let line = |subject: Color32, rest: Color32| {
            let mut job = LayoutJob::default();
            job.append(&m.subject, 0.0, TextFormat { font_id: FontId::proportional(14.0), color: subject, ..Default::default() });
            job.append(&snippet, 10.0, TextFormat { font_id: FontId::proportional(13.0), color: rest, ..Default::default() });
            job.wrap.max_width = (right_edge - sx).max(40.0);
            job.wrap.max_rows = 1;
            job.wrap.break_anywhere = true;
            job.wrap.overflow_character = Some('…');
            job
        };
        let g = ui.fonts(|f| f.layout_job(line(subject_ink, pal.chip_ink)));
        if m.unread {
            // The subject alone, again, a hair to the right: bold.
            let again = ui.fonts(|f| f.layout_job(line(subject_ink, Color32::TRANSPARENT)));
            p.galley(pos2(sx + 0.5, cy - g.size().y / 2.0), again, subject_ink);
        }
        p.galley(pos2(sx, cy - g.size().y / 2.0), g, pal.ink);

        // Hover actions, over the right end of the row: the six things done without opening
        // a message. Painted after the subject so the pill covers it rather than fighting it.
        let mut acted = false;
        if over {
            let bw = 30.0;
            let w = 6.0 * bw + 10.0;
            let pill = Rect::from_min_size(pos2(rect.right() - 18.0 - w, cy - 16.0), vec2(w, 32.0));
            p.rect_filled(pill, 16.0, pal.card);
            p.rect_stroke(pill, 16.0, Stroke::new(1.0, pal.faint));
            let mut bar = ui.child_ui(pill.shrink2(vec2(5.0, 1.0)), egui::Layout::left_to_right(egui::Align::Center), None);
            bar.spacing_mut().item_spacing.x = 0.0;
            let (read_icon, read_tip) = if m.unread { (Icon::CheckCircle, "Read") } else { (Icon::Mail, "Mark as unread") };
            if row_action(&mut bar, pal, read_icon, bw).on_hover_text(read_tip).clicked() {
                self.set_unread(&[id], !m.unread);
                acted = true;
            }
            if row_action(&mut bar, pal, Icon::Archive, bw).on_hover_text("Archive").clicked() {
                self.move_to(id, Folder::Archive, t);
                acted = true;
            }
            if row_action(&mut bar, pal, Icon::Spam, bw).on_hover_text("Mark as spam").clicked() {
                self.mark_spam(id, t);
                acted = true;
            }
            if row_action(&mut bar, pal, Icon::Reply, bw).on_hover_text("Reply").clicked() {
                self.open_reply(id);
                acted = true;
            }
            let star = if m.starred { Icon::StarFilled } else { Icon::Star };
            if row_action(&mut bar, pal, star, bw).on_hover_text(if m.starred { "Remove star" } else { "Star" }).clicked() {
                self.toggle_star(id);
                acted = true;
            }
            if row_action(&mut bar, pal, Icon::Trash, bw).on_hover_text("Delete").clicked() {
                self.move_to(id, Folder::Trash, t);
                acted = true;
            }
        }

        if resp.clicked() && !acted {
            self.open_message(id);
        }
    }

    /// The Archived fold's mail: archived mail of this tab (Today: received today), newest first.
    fn archived_fold(&self, now: DateTime<Local>) -> Vec<usize> {
        if self.unread_only {
            return vec![];
        }
        let keep: Box<dyn Fn(&Msg) -> bool> = match self.view {
            View::Today => Box::new(move |m: &Msg| m.received.date_naive() == now.date_naive()),
            View::Bucket(b) => Box::new(move |m: &Msg| m.bucket == b),
            _ => return vec![],
        };
        self.list(View::Archive, now).into_iter().filter(|&id| self.idx(id).map_or(false, |i| keep(&self.msgs[i]))).take(50).collect()
    }

    /// Read and Archived, folded, at the bottom of the home. Read only shows when it holds
    /// something. The mouse over Read shows Archive all and All unread (a two-finger swipe on
    /// the iPhone).
    fn home_folds(&mut self, ui: &mut Ui, read: &[usize], archived: &[usize], t: f64) {
        let pal = self.pal();
        let names = |me: &Self, ids: &[usize]| {
            let mut who: Vec<String> = Vec::new();
            for id in ids {
                if let Some(i) = me.idx(*id) {
                    let n = &me.msgs[i].from_name;
                    if !who.contains(n) {
                        who.push(n.clone());
                    }
                }
            }
            if who.len() > 2 { format!("{}, {} and {} more", who[0], who[1], who.len() - 2) } else { who.join(", ") }
        };
        if !read.is_empty() {
            let sub = names(self, read);
            let open = self.show_read_today;
            egui::Frame::none().fill(pal.card).rounding(list_r()).shadow(soft_shadow()).inner_margin(egui::Margin::symmetric(0.0, 6.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                let over = ui.rect_contains_pointer(rect);
                let mut acted = false;
                self.fold_head(ui, rect, Icon::CheckCircle, pal.green, &format!("Read · {}", read.len()), &sub, open);
                if over {
                    // Two text buttons left of the chevron.
                    let mut x = rect.right() - 60.0;
                    for (label, all_unread) in [("All unread", true), ("Archive all", false)] {
                        let g = ui.fonts(|f| f.layout_no_wrap(label.to_string(), FontId::proportional(13.0), pal.ink));
                        let w = g.size().x + 24.0;
                        let r = Rect::from_min_size(pos2(x - w, rect.center().y - 14.0), vec2(w, 28.0));
                        x -= w + 8.0;
                        let b = ui.interact(r, ui.id().with(label), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        ui.painter().rect_filled(r, 14.0, if b.hovered() { pal.faint } else { pal.chip_bg });
                        ui.painter().galley(r.center() - g.size() / 2.0, g, pal.ink);
                        if b.clicked() {
                            acted = true;
                            self.show_read_today = false;
                            if all_unread {
                                let changed = self.set_unread(read, true);
                                let n = changed.len();
                                self.toast(t, format!("{n} marked as unread"), Some(UndoAction::SetRead(changed)));
                            } else {
                                self.archive_all(read, t);
                            }
                        }
                    }
                }
                if resp.clicked() && !acted {
                    self.show_read_today = !self.show_read_today;
                }
                if open && !acted {
                    let n = read.len();
                    for (k, id) in read.iter().enumerate() {
                        self.list_row(ui, *id, 1, t, (false, k + 1 == n));
                    }
                    ui.add_space(4.0);
                }
            });
        }
        if !archived.is_empty() {
            if !read.is_empty() {
                ui.add_space(12.0);
            }
            let sub = names(self, archived);
            let open = self.archived_open;
            egui::Frame::none().fill(pal.card).rounding(list_r()).shadow(soft_shadow()).inner_margin(egui::Margin::symmetric(0.0, 6.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                self.fold_head(ui, rect, Icon::Archive, pal.ink, "Archived", &sub, open);
                if resp.clicked() {
                    self.archived_open = !self.archived_open;
                }
                if open {
                    let n = archived.len();
                    for (k, id) in archived.iter().enumerate() {
                        self.list_row(ui, *id, 1, t, (false, k + 1 == n));
                    }
                    ui.add_space(4.0);
                }
            });
        }
    }

    /// The title line of a fold: icon, title, who is in it, and the chevron.
    fn fold_head(&self, ui: &Ui, rect: Rect, icon: Icon, col: Color32, title: &str, sub: &str, open: bool) {
        let pal = self.pal();
        let p = ui.painter_at(rect);
        let cy = rect.center().y;
        icons::draw(&p, Rect::from_center_size(pos2(rect.left() + 30.0, cy), Vec2::splat(16.0)), icon, col);
        let t = ui.fonts(|f| f.layout_no_wrap(title.to_string(), FontId::proportional(14.5), pal.ink));
        let tw = t.size().x;
        p.galley(pos2(rect.left() + 52.0, cy - t.size().y / 2.0), t.clone(), pal.ink);
        p.galley(pos2(rect.left() + 52.5, cy - t.size().y / 2.0), t, pal.ink);
        p.text(pos2(rect.left() + 64.0 + tw, cy), Align2::LEFT_CENTER, sub, FontId::proportional(13.0), pal.muted);
        let b = pos2(rect.right() - 32.0, cy);
        p.circle_filled(b, 13.0, pal.chip_bg);
        icons::draw(&p, Rect::from_center_size(b, Vec2::splat(10.0)), if open { Icon::ChevronUp } else { Icon::ChevronDown }, pal.ink);
    }

    /// Archive all of these at once, with one Undo that brings them all back.
    fn archive_all(&mut self, ids: &[usize], t: f64) {
        let mut snaps = Vec::new();
        for &id in ids {
            if let Some(snap) = self.snapshot(id) {
                if snap.1.folder == Folder::Archive || (snap.1.found.is_some() && snap.1.folder != Folder::Inbox) {
                    continue;
                }
                self.msgs[snap.0].folder = Folder::Archive;
                self.msgs[snap.0].snoozed_until = None;
                self.queue_move(id, sync::Dest::Archive, t);
                snaps.push(snap);
            }
        }
        if snaps.is_empty() {
            return;
        }
        let n = snaps.len();
        self.toast(t, format!("{n} archived"), Some(UndoAction::Restore(snaps)));
        if self.open.map_or(false, |o| ids.contains(&o)) {
            self.open = None;
        }
    }

    // ---------------- reader ----------------
    /// Everything this app knows about one correspondent: who they are, how much you have
    /// written to each other, and every message of theirs still on this Mac. Built only
    /// from the mail already here — no address book, no permission to ask for.
    fn sender_page(&mut self, ui: &mut Ui, now: DateTime<Local>, t: f64) {
        let pal = self.pal();
        let Some(addr) = self.sender_open.clone() else { return };
        let col = self.column_rect(ui);
        let mut ui = ui.child_ui(col, egui::Layout::top_down(egui::Align::Min), None);
        ui.add_space(16.0);

        let mut from_them: Vec<usize> = Vec::new();
        let mut to_them = 0usize;
        let (mut unread, mut starred) = (0usize, 0usize);
        let mut name = addr.clone();
        let (mut first, mut last): (Option<DateTime<Local>>, Option<DateTime<Local>>) = (None, None);
        for m in self.msgs.iter().filter(|m| m.found.is_none()) {
            if m.from_addr == addr {
                if !m.from_name.is_empty() {
                    name = m.from_name.clone();
                }
                if m.unread {
                    unread += 1;
                }
                if m.starred {
                    starred += 1;
                }
                first = Some(first.map_or(m.received, |f: DateTime<Local>| f.min(m.received)));
                last = Some(last.map_or(m.received, |l: DateTime<Local>| l.max(m.received)));
                from_them.push(m.id);
            } else if m.folder == Folder::Sent && m.to.to_lowercase().contains(&addr) {
                to_them += 1;
            }
        }
        from_them.sort_by_key(|id| std::cmp::Reverse(self.idx(*id).map(|i| self.msgs[i].received)));

        ui.horizontal(|ui| {
            if icon_button(ui, pal, Icon::ChevronLeft, 30.0, true).on_hover_text("Back").clicked() {
                self.sender_open = None;
            }
            ui.add_space(4.0);
            let (r, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
            paint_avatar(ui.painter(), r.center(), 17.0, &name, None, pal.card, self.avatars.pic(&addr));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                bold(ui, &name, 22.0, pal.ink);
                ui.label(RichText::new(&addr).size(13.0).color(pal.muted));
            });
        });
        ui.add_space(16.0);

        egui::Frame::none().fill(pal.card).rounding(16.0).shadow(soft_shadow()).inner_margin(egui::Margin::symmetric(18.0, 14.0)).show(&mut ui, |ui| {
            ui.set_width(ui.available_width());
            let line = |ui: &mut Ui, k: &str, v: String| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(k).size(13.0).color(pal.muted));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(v).size(13.5).color(pal.ink));
                    });
                });
                ui.add_space(5.0);
            };
            line(ui, "Messages from them", format!("{}", from_them.len()));
            line(ui, "Messages you sent them", format!("{to_them}"));
            if unread > 0 {
                line(ui, "Unread", format!("{unread}"));
            }
            if starred > 0 {
                line(ui, "Starred", format!("{starred}"));
            }
            if let (Some(f), Some(l)) = (first, last) {
                line(ui, "First message", fmt_when(f));
                line(ui, "Last message", fmt_when(l));
            }
            if let Some(b) = self.memories.get(&addr) {
                line(ui, "Learned category", b.name().to_string());
            }
            if self.cfg.spam_senders.iter().any(|a| a == &addr) {
                line(ui, "Marked as spam", "yes, their mail goes to Spam".into());
            }
        });

        ui.add_space(18.0);
        bold(&mut ui, &format!("{} messages", from_them.len()), 15.0, pal.ink);
        ui.add_space(8.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut ui, |ui| {
            egui::Frame::none().fill(pal.card).rounding(list_r()).shadow(soft_shadow()).inner_margin(egui::Margin::symmetric(0.0, 6.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                let n = from_them.len();
                for (k, id) in from_them.iter().enumerate() {
                    self.list_row(ui, *id, 1, t, (k == 0, k + 1 == n));
                }
            });
            ui.add_space(24.0);
        });
        let _ = now;
    }

    fn reader(&mut self, ui: &mut Ui, now: DateTime<Local>, t: f64) {
        let pal = self.pal();
        let Some(id) = self.open else { return };
        if self.idx(id).is_none() {
            self.open = None;
            return;
        }
        let area = ui.available_rect_before_wrap();
        // top: back and up/down
        let mut top = ui.child_ui(Rect::from_min_size(area.min + vec2(26.0, 6.0), vec2(area.width() - 52.0, 34.0)), egui::Layout::left_to_right(egui::Align::Center), None);
        if icon_button(&mut top, pal, Icon::ChevronLeft, 30.0, true).on_hover_text("Back to list ⌘[").clicked() {
            self.open = None;
            return;
        }
        let (rows, read) = if self.results.is_some() { (vec![], vec![]) } else { self.rows(now) };
        let mut order: Vec<usize> = rows.iter().map(|r| r.0).collect();
        order.extend(read);
        // Follow the list as it was when it was opened, without what has left it since.
        if self.results.is_none() && self.reader_order.contains(&id) {
            let live: std::collections::HashSet<usize> = order.iter().copied().collect();
            order = self.reader_order.iter().copied().filter(|x| *x == id || live.contains(x)).collect();
        }
        let pos = order.iter().position(|&x| x == id);
        let mut go: Option<usize> = None;
        let mut step = 0;
        // HTML / Text: only for a mail that has a designed version.
        let has_html = self.html_page(id).is_some();
        let mut flip_view = false;
        top.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            egui::Frame::none().fill(pal.card).rounding(15.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if icon_button(ui, pal, Icon::ChevronDown, 30.0, false).on_hover_text("Next message").clicked() {
                    go = pos.and_then(|p| order.get(p + 1)).copied();
                    step = 1;
                }
                if icon_button(ui, pal, Icon::ChevronUp, 30.0, false).on_hover_text("Previous message").clicked() {
                    go = pos.and_then(|p| p.checked_sub(1)).and_then(|p| order.get(p)).copied();
                    step = -1;
                }
            });
            if has_html {
                ui.add_space(10.0);
                egui::Frame::none().fill(pal.card).rounding(15.0).inner_margin(egui::Margin::same(3.0)).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    // Right to left: Text first, then HTML.
                    for (label, on) in [("Text", !self.original_view), ("HTML", self.original_view)] {
                        let g = ui.fonts(|f| f.layout_no_wrap(label.to_string(), FontId::proportional(12.5), if on { pal.ink } else { pal.muted }));
                        let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 22.0, 24.0), Sense::click());
                        if on {
                            ui.painter().rect_filled(r, 12.0, pal.hover);
                        }
                        ui.painter().galley(r.center() - g.size() / 2.0, g, pal.ink);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
                            flip_view = true;
                        }
                    }
                });
            }
        });
        if flip_view {
            self.original_view = !self.original_view;
        }
        // Reading a search result: next and previous follow the results.
        if step != 0 && self.results.is_some() {
            self.step_result(step);
            return;
        }
        if let Some(n) = go {
            self.open_message(n);
            return;
        }

        self.want_source(id);
        let page = if self.original_view && !self.show_source { self.html_page(id) } else { None };
        // Newsletters are laid out about 600 wide: give them that plus their own margins.
        let col_w = (area.width() - 120.0).clamp(360.0, if page.is_some() { 760.0 } else { 660.0 });
        let col = Rect::from_min_max(pos2(area.center().x - col_w / 2.0, area.top() + 54.0), pos2(area.center().x + col_w / 2.0, area.bottom() - 74.0));

        // Gestures: swipe right archives, swipe left keeps it in Read, ⌘ + scroll down (or up)
        // opens the next (or the previous) message.
        let Some(cur) = self.idx(id).map(|i| self.msgs[i].clone()) else { return };
        let next_id = pos.and_then(|p| order.get(p + 1)).copied();
        let prev_id = pos.and_then(|p| p.checked_sub(1)).and_then(|p| order.get(p)).copied();
        let subject = |x: Option<usize>| x.and_then(|n| self.idx(n)).map(|i| self.msgs[i].subject.clone());
        // On the last message, pulling past the end goes back to the list (an empty subject).
        let (next_s, prev_s) = if self.results.is_some() { (None, None) } else { (subject(next_id).or(Some(String::new())), subject(prev_id)) };
        let covered = self.menu_open || self.find.open || self.snooze.is_some() || ui.ctx().memory(|m| m.any_popup_open());
        let gesture = self.swipe.frame(
            ui.ctx(),
            swipe::Ctx {
                card_w: col_w,
                next: next_s.as_deref(),
                prev: prev_s.as_deref(),
                allow_archive: cur.folder != Folder::Archive && !(cur.found.is_some() && cur.folder != Folder::Inbox),
                allow_read: cur.folder != Folder::Sent,
                covered,
            },
        );
        if let Some(g) = gesture {
            match g {
                swipe::Out::Next | swipe::Out::Prev => {
                    if let Some(n) = if g == swipe::Out::Next { next_id } else { prev_id } {
                        self.open_message(n);
                        self.swipe.enter(g, col_w);
                    } else if g == swipe::Out::Next {
                        // Read to the end of the last one: back to the list.
                        self.open = None;
                    }
                }
                swipe::Out::Archive | swipe::Out::Read => {
                    let after = next_id.or(prev_id);
                    if g == swipe::Out::Archive {
                        self.move_to(id, Folder::Archive, t);
                    } else {
                        // Swipe left: it stays here, read, and the next one comes in.
                        self.set_unread(&[id], false);
                        if let Some(n) = after {
                            self.show_message(n, false);
                            self.swipe.enter(g, col_w);
                        } else {
                            self.open = None;
                        }
                        return;
                    }
                    // Swiped away: the next message comes in, as in a stack of cards. It stays
                    // unread: it came by itself, it was not chosen.
                    if self.open.is_none() && self.results.is_none() {
                        if let Some(n) = after {
                            self.show_message(n, false);
                        }
                    }
                    if self.open.is_some() {
                        self.swipe.enter(g, col_w);
                    }
                }
            }
            return;
        }
        let card_col = col.translate(self.swipe.offset());
        let lane = if page.is_some() { card_col } else { Rect::from_min_size(card_col.min, vec2(col_w, (self.swipe.content_h - 20.0).clamp(80.0, col.height()))) };
        self.swipe.paint_lane(ui.painter(), lane.translate(-vec2(self.swipe.offset().x, 0.0)), pal.faint, pal.muted, pal.green);

        let mut body = ui.child_ui(card_col, egui::Layout::top_down(egui::Align::Min), None);
        let thread = self.thread(id);
        if let Some(page) = page {
            self.swipe.at_top = false;
            self.swipe.at_bottom = false;
            self.html_card(&mut body, id, page);
        } else {
        // One scroll position per message, so the next one opens at its top. No scroll bar.
        let scrolled = egui::ScrollArea::vertical()
            .id_salt(("reader", id))
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .auto_shrink([false, false])
            .show(&mut body, |ui| {
            if thread.len() > 1 && self.thread_view && !self.original_view {
                self.bubbles(ui, &thread);
            } else {
                self.message_card(ui, id, true);
                // The way into the sender view, and the only way: a line under the message.
                if thread.len() > 1 {
                    ui.add_space(10.0);
                    let n = thread.len() - 1;
                    let who = self.msgs[self.idx(id).unwrap()].from_name.clone();
                    let label = format!("{n} other message{} from {who} today", if n > 1 { "s" } else { "" });
                    if ui.add(egui::Label::new(RichText::new(label).size(13.0).color(pal.blue)).sense(Sense::click())).clicked() {
                        self.thread_view = true;
                        self.original_view = false;
                        // Now on screen, all of them.
                        self.set_unread(&thread, false);
                    }
                }
            }
            ui.add_space(20.0);
        });
        let (off, content, view) = (scrolled.state.offset.y, scrolled.content_size.y, scrolled.inner_rect.height());
        self.swipe.at_top = off <= 0.5;
        self.swipe.at_bottom = off >= content - view - 1.0;
        self.swipe.content_h = content;
        }
        self.swipe.paint_peek(ui.painter(), col, pal.card, pal.ink, pal.blue);

        // bottom: action pills and Reply
        let bottom = Rect::from_min_size(pos2(col.left(), area.bottom() - 62.0), vec2(col_w, 42.0));
        let mut bar = ui.child_ui(bottom, egui::Layout::left_to_right(egui::Align::Center), None);
        bar.spacing_mut().item_spacing.x = 8.0;
        let Some(i) = self.idx(id) else { return };
        let m = self.msgs[i].clone();
        egui::Frame::none().fill(pal.card).rounding(20.0).shadow(soft_shadow()).inner_margin(egui::Margin::symmetric(4.0, 3.0)).show(&mut bar, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // What a search found has fewer actions: some mean nothing on mail that isn't in
            // the mailbox here, or can't be done on the server without a doubt.
            if m.found.is_some() && m.folder != Folder::Inbox {
            } else if m.folder == Folder::Archive {
                if icon_button(ui, pal, Icon::Inbox, 34.0, false).on_hover_text("Move to Inbox").clicked() {
                    self.move_to(id, Folder::Inbox, t);
                }
            } else if icon_button(ui, pal, Icon::Archive, 34.0, false).on_hover_text("Archive (A)").clicked() {
                self.move_to(id, Folder::Archive, t);
            }
            let star = if m.starred { Icon::StarFilled } else { Icon::Star };
            if icon_button(ui, pal, star, 34.0, false).on_hover_text("Star").clicked() {
                self.toggle_star(id);
            }
            if m.found.is_none() && m.folder == Folder::Inbox && icon_button(ui, pal, Icon::Clock, 34.0, false).on_hover_text("Snooze").clicked() {
                self.open_snooze(id, now);
            }
            if m.folder == Folder::Spam {
                if icon_button(ui, pal, Icon::Inbox, 34.0, false).on_hover_text("Not spam (!)").clicked() {
                    self.not_spam(id, t);
                }
            } else if m.folder != Folder::Sent && icon_button(ui, pal, Icon::Spam, 34.0, false).on_hover_text("Mark as spam (S)").clicked() {
                self.mark_spam(id, t);
            }
        });
        let (dot, _) = bar.allocate_exact_size(vec2(6.0, 6.0), Sense::hover());
        bar.painter().circle_filled(dot.center(), 2.5, pal.faint);
        let more = shape_button(&mut bar, Vec2::splat(40.0), pal.card, pal.hover, |p, r| {
            icons::draw(p, Rect::from_center_size(r.center(), Vec2::splat(15.0)), Icon::Dots, pal.ink);
        });
        let menu_id = egui::Id::new("more_menu");
        if more.clicked() {
            bar.memory_mut(|mem| mem.toggle_popup(menu_id));
        }
        egui::popup::popup_above_or_below_widget(&bar, menu_id, &more, egui::AboveOrBelow::Above, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            ui.set_min_width(230.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            if menu_item(ui, pal, "Reply All", "", false) {
                self.reply_as(id, ReplyMode::ReplyAll);
            }
            if menu_item(ui, pal, "Forward", "", false) {
                self.reply_as(id, ReplyMode::Forward);
            }
            if menu_item(ui, pal, if m.unread { "Mark as read" } else { "Mark as unread" }, "U", false) {
                self.set_unread(&[id], !m.unread);
            }
            let to = match self.cfg.todo.target { sync::TodoTarget::Reminders => "Reminders", sync::TodoTarget::OpenTodo => "OpenTodo" };
            if menu_item(ui, pal, &format!("Add to todo · {to}"), "T", false) {
                self.add_todo(id, t);
            }
            if m.folder == Folder::Spam {
                if menu_item(ui, pal, "Not spam", "!", false) {
                    self.not_spam(id, t);
                }
            } else if m.folder != Folder::Sent && menu_item(ui, pal, "Mark as spam", "S", false) {
                self.mark_spam(id, t);
            }
            if menu_item(ui, pal, if self.original_view { "Show reader view" } else { "Show original message" }, "", false) {
                self.original_view = !self.original_view;
            }
            if m.found.is_none() {
                menu_separator(ui, pal);
                ui.add_space(2.0);
                ui.label(RichText::new("Wrong category? Move to").size(11.5).color(pal.muted));
                ui.add_space(2.0);
                for b in Bucket::ALL {
                    if b != m.bucket && menu_item(ui, pal, b.name(), "", false) {
                        self.reclassify(id, b, t);
                    }
                }
            }
            menu_separator(ui, pal);
            if m.folder != Folder::Sent && menu_item(ui, pal, "Block sender…", "", true) {
                self.block(m.from_addr.clone(), t);
            }
            if m.folder != Folder::Trash && menu_item(ui, pal, "Delete", "", true) {
                self.move_to(id, Folder::Trash, t);
            }
        });
        let mut reply_clicked = false;
        bar.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let reply = shape_button(ui, vec2(110.0, 40.0), pal.blue, pal.blue.linear_multiply(0.9), |p, r| {
                icons::draw(p, Rect::from_center_size(r.left_center() + vec2(20.0, 0.0), Vec2::splat(15.0)), Icon::Reply, Color32::WHITE);
                p.text(r.left_center() + vec2(36.0, -6.0), Align2::LEFT_CENTER, "Reply", FontId::proportional(14.5), Color32::WHITE);
                p.text(r.left_center() + vec2(36.0, 9.0), Align2::LEFT_CENTER, "Double press", FontId::proportional(9.5), Color32::from_white_alpha(210));
                let k = Rect::from_center_size(r.left_center() + vec2(88.0, -6.0), vec2(15.0, 13.0));
                p.rect_filled(k, 3.0, Color32::from_white_alpha(60));
                p.text(k.center(), Align2::CENTER_CENTER, "⌥", FontId::proportional(9.0), Color32::WHITE);
            });
            reply_clicked = reply.on_hover_text("Reply (R, or press ⌥ twice)").clicked();
        });
        if reply_clicked {
            self.open_reply(id);
        }
    }

    /// The text view of a message: its designed version read as text, with its titles, lists and
    /// links, or failing that its plain text. Worked out once, and again when its source arrives.
    fn body_text(&self, ui: &mut Ui, m: &Msg, size: f32, line_height: f32) {
        let pal = self.pal();
        let had = m.raw.is_some();
        let known = self.texts.borrow().get(&m.id).filter(|(h, _)| *h == had).map(|(_, t)| t.clone());
        let text = known.unwrap_or_else(|| {
            let designed = m.raw.as_ref().and_then(|r| mail_parser::MessageParser::default().parse(r.as_slice()).as_ref().and_then(rich::markdown));
            let text = std::rc::Rc::new(rich::Text::new(&designed.unwrap_or_else(|| rich::markdown_from_text(&m.body))));
            let mut texts = self.texts.borrow_mut();
            // Only what is on screen is worth keeping.
            if texts.len() >= 64 {
                texts.clear();
            }
            texts.insert(m.id, (had, text.clone()));
            text
        });
        rich::show(ui, &text, &rich::Theme { ink: pal.ink, link: pal.link, muted: pal.muted, faint: pal.faint, size, line_height });
    }

    /// Accounts changed: message ids may start over, and nothing kept by id may outlive that.
    fn forget_views(&mut self) {
        self.texts.borrow_mut().clear();
        self.page = None;
        self.sources.clear();
    }

    /// Ask the server for a message's source when only its text came back from the cache.
    fn want_source(&mut self, id: usize) {
        if !self.real_mode() || self.sources.contains_key(&id) {
            return;
        }
        let Some(i) = self.idx(id) else { return };
        let m = &self.msgs[i];
        if m.found.is_some() {
            self.download_found(id);
            return;
        }
        let (None, Some(uid)) = (&m.raw, m.uid) else { return };
        let mailbox = m.server_box.clone().unwrap_or("INBOX".into());
        // On its way to another folder: it has no settled place to be read from.
        if mailbox.starts_with('→') {
            return;
        }
        let Some(acc) = self.cfg.accounts.get(m.account).cloned() else { return };
        match sync::load_password(&acc.email) {
            Ok(pw) => {
                self.sources.insert(id, None);
                sync::fetch_source(acc, pw, mailbox, uid, id, self.sync_tx.clone(), self.ectx.clone());
            }
            Err(_) => {
                self.sources.insert(id, Some("the password is missing on this Mac".into()));
            }
        }
    }

    fn source_arrived(&mut self, id: usize, result: Result<sync::Fetched, String>) {
        let Some(i) = self.idx(id) else { return };
        let m = &mut self.msgs[i];
        let found = m.found.is_some();
        match result {
            // The server may have renumbered its folder: make sure it is the same message.
            Ok(f) if m.uid == Some(f.uid) && m.from_addr == f.from_addr && m.subject == f.subject => {
                m.raw = Some(f.raw);
                m.body = f.body;
                if found {
                    m.to = f.to;
                    m.bulk = f.bulk;
                    m.invite = f.invite;
                }
                self.sources.remove(&id);
                // Now it is certain which message this is.
                if found && self.open == Some(id) {
                    self.set_unread(&[id], false);
                }
            }
            Ok(_) => {
                self.sources.insert(id, Some("the server returned a different message".into()));
            }
            Err(e) => {
                self.sources.insert(id, Some(e));
            }
        }
    }

    /// The HTML page of a message, when it has one and this system can show it in the window.
    fn html_page(&mut self, id: usize) -> Option<std::rc::Rc<String>> {
        if !cfg!(target_os = "macos") {
            return None;
        }
        let raw = self.msgs[self.idx(id)?].raw.clone();
        let fresh = matches!(&self.page, Some((i, had, _)) if *i == id && *had == raw.is_some());
        if !fresh {
            let msg = raw.as_ref().and_then(|r| mail_parser::MessageParser::default().parse(r.as_slice()));
            let page = msg.as_ref().and_then(webview::page);
            self.page = Some((id, raw.is_some(), page.map(std::rc::Rc::new)));
        }
        self.page.as_ref().and_then(|p| p.2.clone())
    }

    /// The message as designed: the card fills the column and the page scrolls inside it.
    fn html_card(&mut self, ui: &mut Ui, id: usize, page: std::rc::Rc<String>) {
        let pal = self.pal();
        let m = self.msgs[self.idx(id).unwrap()].clone();
        let card = ui.max_rect();
        ui.painter().add(soft_shadow().as_shape(card, Rounding::same(18.0)));
        ui.painter().rect_filled(card, 18.0, pal.card);
        let mut head = ui.child_ui(Rect::from_min_max(card.min + vec2(18.0, 16.0), card.max - vec2(22.0, 0.0)), egui::Layout::top_down(egui::Align::Min), None);
        self.card_header(&mut head, &m, true);
        let top = head.min_rect().bottom() + 12.0;
        let foot = Rect::from_min_max(pos2(card.left() + 18.0, card.bottom() - 46.0), pos2(card.right() - 18.0, card.bottom() - 8.0));
        let mut foot_ui = ui.child_ui(foot, egui::Layout::left_to_right(egui::Align::Center), None);
        if self.soft_button(&mut foot_ui, Some(Icon::Doc), "Open original in browser").clicked() {
            open_html(id, &page);
        }
        self.source_buttons(&mut foot_ui, &m);
        // The files sit under the page, above the buttons, in one row that scrolls sideways.
        let mut bottom = foot.top() - 8.0;
        if !self.attachments_of(&m).is_empty() {
            let files = Rect::from_min_max(pos2(card.left() + 18.0, foot.top() - 92.0), pos2(card.right() - 18.0, foot.top() - 4.0));
            ui.painter().line_segment([pos2(card.left(), files.top() - 6.0), pos2(card.right(), files.top() - 6.0)], Stroke::new(1.0, pal.faint));
            let mut files_ui = ui.child_ui(files, egui::Layout::top_down(egui::Align::Min), None);
            self.attachment_block(&mut files_ui, &m, true);
            bottom = files.top() - 8.0;
        }
        let web = Rect::from_min_max(pos2(card.left(), top), pos2(card.right(), bottom));
        if web.height() > 40.0 {
            self.web_want = Some((id, web, page));
        }
    }

    /// Put the HTML view where this frame asked for it, or hide it. It is drawn above
    /// everything egui draws, so it also goes while a menu or a dialog is open.
    #[cfg(target_os = "macos")]
    fn web_sync(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let covered = self.menu_open || self.find.open || self.snooze.is_some() || ctx.memory(|m| m.any_popup_open());
        match self.web_want.take().filter(|_| !covered && self.shot_path.is_none()) {
            Some((id, rect, page)) => {
                let z = ctx.zoom_factor();
                let rect = Rect::from_min_max((rect.min.to_vec2() * z).round().to_pos2(), (rect.max.to_vec2() * z).round().to_pos2());
                match self.web.as_mut() {
                    Some(w) => w.show(id, rect, &page),
                    None => self.web = webview::MailWeb::new(frame, id, rect, &page),
                }
            }
            None => {
                if let Some(w) = self.web.as_mut() {
                    w.hide();
                }
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn web_sync(&mut self, _ctx: &egui::Context, _frame: &eframe::Frame) {}

    /// Reader / Original switch, like the two-icon pill on the original's message card.
    fn view_toggle(&mut self, ui: &mut Ui) {
        let pal = self.pal();
        egui::Frame::none().fill(pal.chip_bg).rounding(10.0).inner_margin(egui::Margin::same(3.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let mut items = vec![(false, Icon::Lines, "Reader view"), (true, Icon::Doc, "Original message")];
                if ui.layout().prefer_right_to_left() {
                    items.reverse();
                }
                for (orig, icon, tip) in items {
                    let sel = self.original_view == orig;
                    let r = shape_button(ui, vec2(32.0, 26.0), if sel { pal.card } else { Color32::TRANSPARENT }, if sel { pal.card } else { pal.faint }, |p, r| {
                        icons::draw(p, Rect::from_center_size(r.center(), Vec2::splat(14.0)), icon, pal.ink);
                    });
                    if r.on_hover_text(tip).clicked() {
                        self.original_view = orig;
                    }
                }
            });
        });
    }

    /// The invitation panel: what the meeting is, and the three answers. Drawn inside the
    /// message card, above the body, because the body of an invitation mail is usually a
    /// wall of generated text nobody reads.
    fn invite_card(&mut self, ui: &mut Ui, id: usize) {
        let pal = self.pal();
        let Some(i) = self.idx(id) else { return };
        let Some(inv) = self.msgs[i].invite.clone() else { return };
        let cancelled = inv.method == invite::Method::Cancel;
        let mut answer: Option<invite::Part> = None;

        egui::Frame::none()
            .fill(if cancelled { pal.rust_bg } else { pal.chip_bg })
            .rounding(12.0)
            .inner_margin(egui::Margin::symmetric(16.0, 14.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                    icons::draw(ui.painter(), r, Icon::Clock, if cancelled { pal.rust } else { pal.ink });
                    bold(ui, &inv.summary, 15.0, if cancelled { pal.rust } else { pal.ink });
                });
                ui.add_space(4.0);
                ui.label(RichText::new(inv.when()).size(13.5).color(pal.ink));
                if !inv.location.is_empty() {
                    ui.label(RichText::new(&inv.location).size(12.5).color(pal.muted));
                }
                let who = if inv.organizer_name.is_empty() { inv.organizer.clone() } else { format!("{} ({})", inv.organizer_name, inv.organizer) };
                if !who.is_empty() {
                    ui.label(RichText::new(format!("From {who}")).size(12.5).color(pal.muted));
                }
                if !inv.attendees.is_empty() {
                    let n = inv.attendees.len();
                    let list = inv.attendees.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
                    let more = if n > 4 { format!(" and {} more", n - 4) } else { String::new() };
                    ui.label(RichText::new(format!("{n} invited: {list}{more}")).size(12.5).color(pal.muted));
                }

                ui.add_space(10.0);
                if cancelled {
                    ui.label(RichText::new("This meeting was cancelled. Your calendar will drop it on its own.").size(13.0).color(pal.rust));
                } else {
                    ui.horizontal(|ui| {
                        for (part, label) in [
                            (invite::Part::Accepted, "Accept"),
                            (invite::Part::Tentative, "Maybe"),
                            (invite::Part::Declined, "Decline"),
                        ] {
                            let current = inv.partstat == part;
                            let text = if current { format!("✓ {label}") } else { label.to_string() };
                            if self.soft_button(ui, None, &text).clicked() {
                                answer = Some(part);
                            }
                        }
                    });
                    if inv.partstat != invite::Part::NeedsAction {
                        ui.add_space(4.0);
                        ui.label(RichText::new(format!("You answered: {}", inv.partstat.verb())).size(12.0).color(pal.muted));
                    }
                }
            });

        if let Some(part) = answer {
            self.answer_invite(id, part, ui.ctx().clone(), ui.input(|i| i.time));
        }
    }

    /// Answer the organiser, and add the event when this account is set to.
    fn answer_invite(&mut self, id: usize, part: invite::Part, ctx: egui::Context, t: f64) {
        let Some(i) = self.idx(id) else { return };
        let Some(inv) = self.msgs[i].invite.clone() else { return };
        let ai = self.msgs[i].account;
        let Some(acc) = self.cfg.accounts.get(ai).cloned() else {
            self.toast(t, "This is sample mail: add the account to answer invitations", None);
            return;
        };
        if inv.organizer.is_empty() {
            self.toast(t, "The invitation names no organiser to answer to", None);
            return;
        }
        let password = match sync::load_password(&acc.email) {
            Ok(p) => p,
            Err(sync::PwError::Missing) => {
                self.toast(t, "Password missing from the keychain for this account", None);
                return;
            }
            Err(sync::PwError::Other(e)) => {
                self.toast(t, e, None);
                return;
            }
        };
        let name = if acc.name.trim().is_empty() { acc.email.clone() } else { acc.name.trim().to_string() };
        let ics = invite::reply_ics(&inv, &acc.email, &name, part);
        let mail = sync::OutMail {
            from_name: name.clone(),
            to: inv.organizer.clone(),
            cc: String::new(),
            bcc: String::new(),
            subject: format!("{}: {}", part.verb(), inv.summary),
            body: format!("{name} has {} the invitation.\n\n{}\n{}", part.verb().to_lowercase(), inv.summary, inv.when()),
            attachments: vec![],
            in_reply_to: None,
            calendar: Some(("REPLY".into(), ics)),
            html: None,
        };
        sync::send_reply(acc.clone(), password, mail, self.sync_tx.clone(), ctx);

        // Show the new state at once: the answer is on its way and the organiser's opinion
        // of it does not change what we chose.
        if let Some(m) = self.msgs.get_mut(i) {
            if let Some(v) = m.invite.as_mut() {
                v.partstat = part;
            }
        }
        self.save_cache();

    }

    /// Top of a message card: subject, chips, view switch, sender, and the invitation if any.
    fn card_header(&mut self, ui: &mut Ui, m: &Msg, show_toggle: bool) {
        let pal = self.pal();
        let to = if m.to == self.accounts[m.account].address { "Me".to_string() } else { m.to.clone() };
        let w = ui.available_width();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2((w - 200.0).max(120.0), 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.add_space(4.0);
                bold(ui, &m.subject, 16.5, pal.ink);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if show_toggle {
                    self.view_toggle(ui);
                }
                let chip = |ui: &mut Ui, text: &str, bg: Color32, ink: Color32| {
                    egui::Frame::none().fill(bg).rounding(6.0).inner_margin(egui::Margin::symmetric(8.0, 2.0)).show(ui, |ui| {
                        ui.label(RichText::new(text).size(11.5).color(ink));
                    });
                };
                if m.folder == Folder::Spam {
                    chip(ui, "Spam", Color32::from_rgb(0xFB, 0xE4, 0xE1), Color32::from_rgb(0xC8, 0x3A, 0x2E));
                } else if let Some(f) = &m.found {
                    chip(ui, &finder::place_name(&f.mailbox, f.kind), pal.chip_bg, pal.chip_ink);
                } else {
                    let (bg, ink) = pal.bucket(m.bucket);
                    chip(ui, m.bucket.name(), bg, ink);
                }
                if let Some(a) = m.attention {
                    chip(ui, a, pal.rust_bg, pal.rust);
                }
            });
        });
        ui.add_space(8.0);
        hline(ui, pal.faint);
        ui.add_space(14.0);
        let mut open_sender = false;
        ui.horizontal(|ui| {
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
            paint_avatar(ui.painter(), r.center(), 15.0, &m.from_name, None, pal.card, self.avatars.pic(&m.from_addr));
            if resp.on_hover_text("About this sender").clicked() {
                open_sender = true;
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal(|ui| {
                    if ui.add(egui::Label::new(RichText::new(&m.from_name).size(14.0).strong()).sense(Sense::click()))
                        .on_hover_text("About this sender")
                        .clicked()
                    {
                        open_sender = true;
                    }
                    if m.attention == Some("Payment failed") || m.folder == Folder::Spam {
                        ui.label(RichText::new("⚠").size(12.0).color(Color32::from_rgb(0xC8, 0x3A, 0x2E)));
                    }
                    let when = if m.found.is_some() { finder::fmt_dated(m.received) } else { fmt_when(m.received) };
                    ui.label(RichText::new(when).size(12.5).color(pal.muted));
                });
                ui.label(RichText::new(format!("{to}, {}", m.from_addr)).size(12.5).color(pal.muted));
            });
        });
        if open_sender {
            self.sender_open = Some(m.from_addr.clone());
        }
        if m.invite.is_some() {
            ui.add_space(12.0);
            self.invite_card(ui, m.id);
        }
    }

    fn message_card(&mut self, ui: &mut Ui, id: usize, show_toggle: bool) {
        let pal = self.pal();
        let m = self.msgs[self.idx(id).unwrap()].clone();
        egui::Frame::none().fill(pal.card).rounding(18.0).shadow(soft_shadow()).inner_margin(egui::Margin { left: 18.0, right: 22.0, top: 16.0, bottom: 24.0 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            self.card_header(ui, &m, show_toggle && !m.headers_only());
            ui.add_space(10.0);
            ui.horizontal_top(|ui| {
                ui.add_space(48.0);
                let bw = ui.available_width();
                ui.allocate_ui_with_layout(vec2(bw, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_max_width(bw);
                    if m.headers_only() {
                        self.downloading(ui, id);
                    } else if self.original_view {
                        self.original_body(ui, &m);
                    } else {
                        self.body_text(ui, &m, 15.5, 24.0);
                    }
                    if !m.headers_only() && !self.attachments_of(&m).is_empty() {
                        ui.add_space(24.0);
                        self.attachment_block(ui, &m, false);
                    }
                });
            });
        });
    }

    fn source_buttons(&mut self, ui: &mut Ui, m: &Msg) {
        let label = if self.show_source { "Hide source" } else { "Show source" };
        if self.soft_button(ui, None, label).clicked() {
            self.show_source = !self.show_source;
        }
        if self.soft_button(ui, None, "Copy source").clicked() {
            ui.ctx().copy_text(String::from_utf8_lossy(&source_of(m)).into_owned());
        }
        let size = m.raw.as_ref().map_or(m.body.len(), |r| r.len());
        ui.label(RichText::new(format!("{} KB", (size + 1023) / 1024)).size(12.5).color(self.pal().muted));
    }

    /// The files attached to a message, as (name, size), worked out once per message and
    /// again when its source arrives. Empty while only the cached text is here.
    fn attachments_of(&self, m: &Msg) -> std::rc::Rc<Vec<(String, usize)>> {
        let had = m.raw.is_some();
        if let Some((_, _, f)) = self.files.borrow().as_ref().filter(|(i, h, _)| *i == m.id && *h == had) {
            return f.clone();
        }
        let list: Vec<(String, usize)> = m
            .raw
            .as_ref()
            .and_then(|r| mail_parser::MessageParser::default().parse(r.as_slice()))
            .map(|msg| msg.attachments().filter(|a| is_file(a)).map(|a| (file_name(a), a.contents().len())).collect())
            .unwrap_or_default();
        let list = std::rc::Rc::new(list);
        *self.files.borrow_mut() = Some((m.id, had, list.clone()));
        list
    }

    /// The files at the bottom of the message: "2 attachments · Save all", then one tile per
    /// file with its kind, name and size. A click on a tile asks where to save it.
    /// `one_row`: a single row that scrolls sideways (under the HTML view, where height is short).
    fn attachment_block(&mut self, ui: &mut Ui, m: &Msg, one_row: bool) {
        let pal = self.pal();
        let files = self.attachments_of(m);
        if files.is_empty() {
            return;
        }
        let t = ui.ctx().input(|i| i.time);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
            icons::draw(ui.painter(), r, Icon::Paperclip, pal.muted);
            let n = files.len();
            ui.label(RichText::new(format!("{n} attachment{}", if n > 1 { "s" } else { "" })).size(13.5).color(pal.muted));
            if n > 1 {
                ui.label(RichText::new("·").size(13.5).color(pal.muted));
                let all = ui.add(egui::Label::new(RichText::new("Save all").size(13.5).color(pal.blue)).sense(Sense::click()));
                if all.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Choose a folder for all of them").clicked() {
                    self.save_all_attachments(t, m);
                }
            }
        });
        ui.add_space(6.0);
        let mut tiles = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for (n, (name, size)) in files.iter().enumerate() {
                if self.attachment_tile(ui, name, *size).clicked() {
                    self.save_attachment(t, m, n, name);
                }
            }
        };
        if one_row {
            egui::ScrollArea::horizontal().id_salt(("files_row", m.id)).show(ui, |ui| ui.horizontal(|ui| tiles(ui)));
        } else {
            ui.horizontal_wrapped(|ui| tiles(ui));
        }
    }

    /// One attached file: a page in the colour of its kind, its name on one line, its size under.
    fn attachment_tile(&self, ui: &mut Ui, name: &str, size: usize) -> egui::Response {
        let pal = self.pal();
        let w = ui.available_width().clamp(180.0, 280.0);
        let (r, resp) = ui.allocate_exact_size(vec2(w, 50.0), Sense::click());
        let p = ui.painter().clone();
        p.rect(r, 8.0, if resp.hovered() { pal.hover } else { pal.card }, Stroke::new(1.0, pal.faint));
        let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        let kind = match ext.as_str() {
            "pdf" => Color32::from_rgb(0xD2, 0x3F, 0x31),
            "png" | "jpg" | "jpeg" | "gif" | "heic" | "webp" | "svg" | "tif" | "tiff" => Color32::from_rgb(0x2E, 0x9E, 0x5B),
            "doc" | "docx" | "pages" | "txt" | "rtf" => Color32::from_rgb(0x2B, 0x5B, 0xF2),
            "xls" | "xlsx" | "csv" | "numbers" => Color32::from_rgb(0x1F, 0x8A, 0x4C),
            "ppt" | "pptx" | "key" => Color32::from_rgb(0xD9, 0x7A, 0x1E),
            "zip" | "rar" | "7z" | "gz" => Color32::from_rgb(0x8A, 0x85, 0x7E),
            _ => pal.muted,
        };
        // A page with its corner folded.
        let doc = Rect::from_min_size(r.left_center() + vec2(14.0, -14.0), vec2(22.0, 28.0));
        p.rect_filled(doc, 3.0, kind);
        let c = doc.right_top();
        p.add(egui::Shape::convex_polygon(vec![c + vec2(-7.0, 0.0), c, c + vec2(0.0, 7.0)], if resp.hovered() { pal.hover } else { pal.card }, Stroke::NONE));
        p.add(egui::Shape::convex_polygon(vec![c + vec2(-7.0, 0.0), c + vec2(0.0, 7.0), c + vec2(-7.0, 7.0)], Color32::from_white_alpha(110), Stroke::NONE));
        if !ext.is_empty() && ext.len() <= 4 {
            p.text(doc.center() + vec2(0.0, 5.0), Align2::CENTER_CENTER, ext.to_uppercase(), FontId::proportional(7.0), Color32::WHITE);
        }
        let mut job = egui::text::LayoutJob::simple_singleline(name.to_string(), FontId::proportional(13.5), pal.ink);
        job.wrap = egui::text::TextWrapping { max_width: w - 58.0, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
        let g = ui.fonts(|f| f.layout_job(job));
        p.galley(pos2(r.left() + 48.0, r.top() + 8.0), g, pal.ink);
        p.text(pos2(r.left() + 48.0, r.top() + 35.0), Align2::LEFT_CENTER, fmt_size(size), FontId::proportional(11.5), pal.muted);
        resp.on_hover_text("Save to disk").on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    /// Ask for a folder, then write every attached file there. A name already taken gets " 2".
    fn save_all_attachments(&mut self, t: f64, m: &Msg) {
        let Some(raw) = m.raw.clone() else { return };
        let mut dialog = rfd::FileDialog::new().set_title("Save all attachments");
        if let Some(d) = dirs::download_dir() {
            dialog = dialog.set_directory(d);
        }
        let Some(dir) = dialog.pick_folder() else { return };
        let Some(msg) = mail_parser::MessageParser::default().parse(raw.as_slice()) else {
            self.toast(t, "Couldn't read the attachments", None);
            return;
        };
        let (mut saved, mut failed) = (0, None);
        for a in msg.attachments().filter(|a| is_file(a)) {
            let name = file_name(a);
            let mut path = dir.join(&name);
            let mut k = 2;
            while path.exists() {
                let p = std::path::Path::new(&name);
                let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                path = dir.join(match p.extension() {
                    Some(e) => format!("{stem} {k}.{}", e.to_string_lossy()),
                    None => format!("{stem} {k}"),
                });
                k += 1;
            }
            match std::fs::write(&path, a.contents()) {
                Ok(()) => saved += 1,
                Err(e) => failed = Some(e.to_string()),
            }
        }
        let folder = dir.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        match failed {
            None => self.toast(t, format!("Saved {saved} files to {folder}"), None),
            Some(e) => self.toast(t, format!("Saved {saved} files to {folder}, one failed: {e}"), None),
        }
    }

    /// Ask where, then write the n-th attached file there.
    fn save_attachment(&mut self, t: f64, m: &Msg, n: usize, name: &str) {
        let Some(raw) = m.raw.clone() else { return };
        let mut dialog = rfd::FileDialog::new().set_title("Save attachment").set_file_name(name);
        if let Some(d) = dirs::download_dir() {
            dialog = dialog.set_directory(d);
        }
        let Some(path) = dialog.save_file() else { return };
        let data = mail_parser::MessageParser::default()
            .parse(raw.as_slice())
            .and_then(|msg| msg.attachments().filter(|a| is_file(a)).nth(n).map(|a| a.contents().to_vec()));
        let shown = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        match data.map(|d| std::fs::write(&path, d)) {
            Some(Ok(())) => self.toast(t, format!("Saved {shown}"), None),
            Some(Err(e)) => self.toast(t, format!("Couldn't save {shown}: {e}"), None),
            None => self.toast(t, "Couldn't read that attachment", None),
        }
    }

    /// The message as it was sent: its headers, its text untouched, its attachments,
    /// its designed (HTML) version in the browser, and the full source.
    fn original_body(&mut self, ui: &mut Ui, m: &Msg) {
        let pal = self.pal();
        match self.sources.get(&m.id) {
            Some(None) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Downloading the original…").size(13.5).color(pal.muted));
                });
                ui.add_space(12.0);
            }
            Some(Some(e)) => {
                ui.label(RichText::new(format!("The original couldn't be downloaded: {e}. This is the text kept on this Mac.")).size(13.0).color(pal.rust));
                ui.add_space(12.0);
            }
            None => {}
        }
        let raw = source_of(m);
        let parsed = mail_parser::MessageParser::default().parse(&raw);
        let Some(msg) = parsed else {
            ui.label(RichText::new("This message's source couldn't be read.").color(pal.muted));
            return;
        };
        let addrs = |a: Option<&mail_parser::Address>| -> String {
            a.map(|a| {
                a.iter()
                    .map(|x| match (x.name(), x.address()) {
                        (Some(n), Some(e)) => format!("{n} <{e}>"),
                        (None, Some(e)) => e.to_string(),
                        (Some(n), None) => n.to_string(),
                        _ => String::new(),
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default()
        };
        let rows = [
            ("From", addrs(msg.from())),
            ("To", addrs(msg.to())),
            ("Cc", addrs(msg.cc())),
            ("Reply-To", addrs(msg.reply_to())),
            ("Date", msg.date().map(|d| d.to_rfc822()).unwrap_or_default()),
            ("Subject", msg.subject().unwrap_or("").to_string()),
            ("Message-ID", msg.message_id().map(|s| format!("<{s}>")).unwrap_or_default()),
        ];
        egui::Frame::none().fill(pal.chip_bg).rounding(10.0).inner_margin(egui::Margin::symmetric(12.0, 10.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::Grid::new(("orig_headers", m.id)).num_columns(2).spacing([14.0, 4.0]).show(ui, |ui| {
                for (k, v) in rows.iter().filter(|(_, v)| !v.is_empty()) {
                    ui.label(RichText::new(*k).size(12.5).color(pal.muted));
                    ui.add(egui::Label::new(RichText::new(v).size(12.5)).wrap().selectable(true));
                    ui.end_row();
                }
            });
        });
        ui.add_space(12.0);

        let has_html = msg.html_part(0).map_or(false, |p| matches!(p.body, mail_parser::PartType::Html(_)));
        if has_html {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("This message has a designed version.").size(13.5));
                if self.soft_button(ui, Some(Icon::Doc), "Open original in browser").clicked() {
                    if let Some(page) = webview::page(&msg) {
                        open_html(m.id, &page);
                    }
                }
            });
            ui.label(RichText::new("Your browser shows it exactly as sent, and may load its remote images, which can tell the sender you opened it.").size(12.0).color(pal.muted));
            ui.add_space(12.0);
        }

        let text = msg.body_text(0).map(|t| t.to_string()).unwrap_or_default();
        ui.add(egui::Label::new(RichText::new(text.trim_end()).size(14.5).line_height(Some(22.0))).wrap().selectable(true));
        ui.add_space(14.0);

        ui.horizontal(|ui| self.source_buttons(ui, m));
        if self.show_source {
            ui.add_space(8.0);
            let shown = &raw[..raw.len().min(300 * 1024)];
            egui::Frame::none().fill(pal.chip_bg).rounding(10.0).inner_margin(egui::Margin::same(10.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::both().max_height(420.0).id_salt(("source", m.id)).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(String::from_utf8_lossy(shown)).monospace().size(11.5)).extend().selectable(true));
                });
            });
            if raw.len() > shown.len() {
                ui.label(RichText::new("Source cut at 300 KB here; Copy source copies all of it.").size(12.0).color(pal.muted));
            }
        }
    }

    fn bubbles(&mut self, ui: &mut Ui, thread: &[usize]) {
        let pal = self.pal();
        let first = self.msgs[self.idx(thread[0]).unwrap()].clone();
        ui.add_space(10.0);
        let w = ui.available_width();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2((w - 90.0).max(120.0), 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.add_space(4.0);
                bold(ui, &first.subject, 17.0, pal.ink);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| self.view_toggle(ui));
        });
        ui.add_space(22.0);
        for (n, id) in thread.iter().enumerate() {
            let m = self.msgs[self.idx(*id).unwrap()].clone();
            // The card belongs to its own message, never to the thread: a thread groups by
            // sender and day, so a newsletter and an invitation from the same person on the
            // same morning sit together, and a thread-level card lands above the wrong mail.
            if m.invite.is_some() {
                ui.horizontal_top(|ui| {
                    ui.add_space(46.0);
                    let w = (ui.available_width() - 56.0).clamp(160.0, 520.0);
                    ui.allocate_ui_with_layout(vec2(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        self.invite_card(ui, *id);
                    });
                });
                ui.add_space(10.0);
            }
            ui.horizontal(|ui| {
                ui.add_space(46.0);
                if n == 0 {
                    ui.label(RichText::new(&m.from_name).size(12.5));
                }
                ui.label(RichText::new(format!("Today {}", fmt_time(m.received))).size(12.5).color(pal.muted));
            });
            ui.add_space(2.0);
            let bubble_w = (ui.available_width() - 56.0).clamp(160.0, 520.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (slot, _) = ui.allocate_exact_size(vec2(36.0, 10.0), Sense::hover());
                let inner = ui.allocate_ui_with_layout(vec2(bubble_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    egui::Frame::none().fill(pal.card).rounding(18.0).shadow(soft_shadow()).inner_margin(egui::Margin::symmetric(18.0, 14.0)).show(ui, |ui| {
                        ui.set_max_width(bubble_w - 36.0);
                        self.body_text(ui, &m, 14.0, 21.0);
                    })
                });
                let b = inner.inner.response.rect;
                paint_avatar(ui.painter(), pos2(slot.center().x, b.bottom() - 16.0), 15.0, &m.from_name, None, pal.card, self.avatars.pic(&m.from_addr));
            });
            ui.add_space(18.0);
        }
    }

    // ---------------- windows ----------------
    /// Writing screen, as in the original: it takes the whole window, the message being answered
    /// sits in a card on the left, Next opens the "Before sending" panel on the right.
    fn compose_screen(&mut self, ui: &mut Ui, t: f64) {
        let pal = self.pal();
        let full = ui.max_rect();
        let strip = Rect::from_min_size(full.min, vec2(full.width(), 50.0));
        if ui.interact(strip, egui::Id::new("compose_drag"), Sense::click_and_drag()).drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let reply = self.compose.reply_to.and_then(|id| self.idx(id)).map(|i| self.msgs[i].clone());
        let (mut collapse, mut discard, mut send) = (false, false, false);
        let (esc, cmd_enter) = ui.input(|i| (i.key_pressed(Key::Escape), i.modifiers.command && i.key_pressed(Key::Enter)));
        let mut save = ui.input(|i| i.modifiers.command && i.key_pressed(Key::S));
        if esc {
            if self.compose.review_open {
                self.compose.review_open = false;
            } else {
                collapse = true;
            }
        }
        if cmd_enter {
            if self.compose.review_open {
                send = true;
            } else {
                self.compose.review_open = true;
            }
        }
        // Files dropped anywhere on the window are attached.
        let dropped: Vec<std::path::PathBuf> = ui.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !dropped.is_empty() {
            self.add_attachments(dropped);
            self.compose.review_open = true;
        }
        let review = self.compose.review_open;
        let panel_w = (full.width() * 0.25).clamp(340.0, 420.0);
        let content_right = if review { full.right() - panel_w - 16.0 } else { full.right() };

        // ---- top bar
        let left = 16.0;
        let bar_rect = Rect::from_min_max(full.min + vec2(left, 10.0), pos2(content_right - 16.0, full.top() + 46.0));
        let title = if self.compose.subject.trim().is_empty() { "New message".to_string() } else { self.compose.subject.clone() };
        let tg = ui.fonts(|f| f.layout_job(one_line(&title, 13.0, pal.muted, (bar_rect.width() - 520.0).max(120.0))));
        let mid = (full.left() + content_right) / 2.0;
        let tpos = pos2(mid - tg.size().x / 2.0, bar_rect.center().y - tg.size().y / 2.0);
        ui.painter().galley(tpos, tg.clone(), pal.muted);
        icons::draw(ui.painter(), Rect::from_center_size(pos2(tpos.x + tg.size().x + 10.0, bar_rect.center().y), Vec2::splat(8.0)), Icon::ChevronDown, pal.muted);

        let mut bar = ui.child_ui(bar_rect, egui::Layout::left_to_right(egui::Align::Center), None);
        let back = reply.as_ref().map(|m| m.from_name.clone()).unwrap_or_else(|| self.view_title());
        let bg = bar.fonts(|f| f.layout_job(one_line(&back, 14.0, pal.ink, 180.0)));
        let bw = bg.size().x + 40.0;
        let r = shape_button(&mut bar, vec2(bw, 30.0), pal.card, pal.hover, |p, r| {
            icons::draw(p, Rect::from_center_size(r.left_center() + vec2(15.0, 0.0), Vec2::splat(11.0)), Icon::ChevronLeft, pal.ink);
            p.galley(pos2(r.left() + 26.0, r.center().y - bg.size().y / 2.0), bg, pal.ink);
        });
        if r.on_hover_text("Collapse (Esc) and keep draft").clicked() {
            collapse = true;
        }
        if !review {
            // Right to left, every control 32 pt tall on the bar's centre line.
            let cy = bar_rect.center().y;
            let mut x = bar_rect.right();
            let mut slot = |w: f32, h: f32| {
                x -= w;
                let r = Rect::from_min_size(pos2(x, cy - h / 2.0), vec2(w, h));
                x -= 10.0;
                bar.child_ui(r, egui::Layout::left_to_right(egui::Align::Center), None)
            };
            let mut ui = slot(84.0, 32.0);
            let next = shape_button(&mut ui, vec2(84.0, 32.0), pal.pill, pal.pill.linear_multiply(0.85), |p, r| {
                p.text(r.left_center() + vec2(18.0, 0.0), Align2::LEFT_CENTER, "Next", FontId::proportional(14.0), pal.pill_ink);
                p.text(r.left_center() + vec2(18.5, 0.0), Align2::LEFT_CENTER, "Next", FontId::proportional(14.0), pal.pill_ink);
                icons::draw(p, Rect::from_center_size(r.right_center() - vec2(22.0, 0.0), Vec2::splat(12.0)), Icon::ArrowRight, pal.pill_ink);
            });
            if next.on_hover_text("Recipients, attachments and send (⌘↩)").clicked() {
                self.compose.review_open = true;
            }
            let mut ui = slot(104.0, 32.0);
            let keep = shape_button(&mut ui, vec2(104.0, 32.0), pal.card, pal.hover, |p, r| {
                p.text(r.center(), Align2::CENTER_CENTER, "Save draft", FontId::proportional(14.0), pal.ink);
            });
            if keep.on_hover_text("Save in Drafts and close (⌘S)").clicked() {
                save = true;
            }
            // The icon group: one card, 32 pt tall like the buttons beside it.
            let n = if reply.is_some() { 3.0 } else { 2.0 };
            let gw = 8.0 + n * 32.0 + (n - 1.0) * 2.0;
            let mut ui = slot(gw, 32.0);
            egui::Frame::none().fill(pal.card).rounding(16.0).inner_margin(egui::Margin::symmetric(4.0, 0.0)).show(&mut ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if icon_button(ui, pal, Icon::Paperclip, 32.0, false).on_hover_text("Attach files").clicked() {
                    self.pick_files();
                }
                if icon_button(ui, pal, Icon::Collapse, 32.0, false).on_hover_text("Collapse (Esc) and keep draft").clicked() {
                    collapse = true;
                }
                if reply.is_some() {
                    let on = !self.compose.hide_context;
                    let r = shape_button(ui, Vec2::splat(32.0), if on { pal.pill } else { Color32::TRANSPARENT }, if on { pal.pill } else { pal.hover }, |p, r| {
                        icons::draw(p, Rect::from_center_size(r.center(), Vec2::splat(15.0)), Icon::Sidebar, if on { pal.pill_ink } else { pal.ink });
                    });
                    if r.on_hover_text(if on { "Hide the original message" } else { "Show the original message" }).clicked() {
                        self.compose.hide_context = on;
                    }
                }
            });
            let mut ui = slot(32.0, 32.0);
            if icon_button(&mut ui, pal, Icon::Trash, 32.0, false).on_hover_text("Discard draft").clicked() {
                discard = true;
            }
        }

        // ---- left card: the message being answered (hidden while the panel is open)
        let body_top = full.top() + 62.0;
        let mut area_left = full.left();
        if let (Some(m), false, false) = (&reply, self.compose.hide_context, review) {
            let card_rect = Rect::from_min_max(pos2(full.left() + 12.0, body_top), pos2(full.left() + 312.0, full.bottom() - 16.0));
            area_left = card_rect.right();
            let mut cu = ui.child_ui(card_rect, egui::Layout::top_down(egui::Align::Min), None);
            egui::Frame::none().fill(pal.card).rounding(20.0).inner_margin(egui::Margin::symmetric(16.0, 16.0)).show(&mut cu, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical().max_height(card_rect.height() - 32.0).auto_shrink([false, true]).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                        paint_avatar(ui.painter(), r.center(), 14.0, &m.from_name, None, pal.card, self.avatars.pic(&m.from_addr));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            bold(ui, &m.from_name, 13.5, pal.ink);
                            ui.label(RichText::new(m.received.format("%a, %b %-d at %-I:%M %p").to_string()).size(12.5).color(pal.muted));
                        });
                    });
                    ui.add_space(8.0);
                    let body = mail::readable(&m.body);
                    let long = body.chars().count() > 420;
                    let text: String = if long && !self.compose.show_full { format!("{}…", body.chars().take(420).collect::<String>().trim_end()) } else { body };
                    ui.add(egui::Label::new(RichText::new(text).size(13.0).line_height(Some(19.0))).wrap().selectable(true));
                    if long {
                        ui.add_space(8.0);
                        let label = if self.compose.show_full { "Show less" } else { "Show full email  →" };
                        if ui.add(egui::Label::new(RichText::new(label).size(13.0).color(pal.rust)).sense(Sense::click())).clicked() {
                            self.compose.show_full = !self.compose.show_full;
                        }
                    }
                });
            });
        }

        // ---- writing column
        let area = Rect::from_min_max(pos2(area_left, body_top), pos2(content_right, full.bottom() - 16.0));
        let col_w = (area.width() - 80.0).clamp(300.0, 620.0);
        let col = Rect::from_min_max(pos2(area.center().x - col_w / 2.0, area.top() + 48.0), pos2(area.center().x + col_w / 2.0, area.bottom()));
        let mut cu = ui.child_ui(col, egui::Layout::top_down(egui::Align::Min), None);
        let mut to_focus = false;
        let mut commit_to = false;
        cu.horizontal(|ui| {
            ui.label(RichText::new("To").size(13.5).color(pal.muted));
            let first = self.compose.to.split(',').next().unwrap_or("").trim().to_string();
            let more = self.compose.to.split(',').filter(|s| !s.trim().is_empty()).count().saturating_sub(1);
            // The chip stands for what has been *committed*, never for what is being typed.
            // Deciding it from the text meant the field turned into a chip the moment an "@"
            // was typed — the address looked accepted and you could not finish writing it.
            let chip_name = (!first.is_empty()).then(|| {
                reply.as_ref().filter(|m| m.from_addr == first).map(|m| m.from_name.clone()).unwrap_or_else(|| first.clone())
            });
            if let Some(name) = chip_name {
                let label = if more > 0 { format!("{name}  +{more}") } else { name.clone() };
                let g = ui.fonts(|f| f.layout_no_wrap(label, FontId::proportional(14.0), pal.ink));
                let r = shape_button(ui, vec2(g.size().x + 40.0, 28.0), pal.card, pal.hover, |p, r| {
                    paint_avatar(p, r.left_center() + vec2(14.0, 0.0), 8.5, &name, None, pal.card, None);
                    p.galley(pos2(r.left() + 28.0, r.center().y - g.size().y / 2.0), g, pal.ink);
                });
                let r = r.on_hover_text(&self.compose.to);
                let (cr, cresp) = ui.allocate_exact_size(vec2(18.0, 28.0), Sense::click());
                icons::draw(ui.painter(), Rect::from_center_size(cr.center(), Vec2::splat(9.0)), Icon::ChevronDown, pal.ink);
                if r.clicked() || cresp.clicked() {
                    self.compose.review_open = true;
                }
            } else {
                let r = ui.add(egui::TextEdit::singleline(&mut self.to_draft).frame(false).hint_text(RichText::new("name@example.com").color(pal.muted)).desired_width((col_w * 0.45).max(180.0)).font(FontId::proportional(14.0)));
                to_focus = r.has_focus();
                // Enter or a separator commits. Nothing else does.
                commit_to = self.to_draft.contains(',')
                    || self.to_draft.contains(';')
                    || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(&self.compose.subject).size(13.0).color(pal.muted)).truncate());
            });
        });

        // The suggestions belong under the field being typed in. This header and the review
        // panel both edit compose.to, and a list that appears in the other pane reads as a
        // bug, which is exactly what it was.
        let over_list = cu.input(|i| i.pointer.hover_pos()).is_some_and(|p| self.to_list.contains(p));
        let mut list_shown = Rect::NOTHING;
        if to_focus || over_list {
            let tail = self.to_draft.trim().to_string();
            let matches = if tail.is_empty() { vec![] } else { self.contact_matches(&tail) };
            if !matches.is_empty() {
                let mut pick: Option<String> = None;
                cu.add_space(4.0);
                let frame = egui::Frame::none().fill(pal.card).rounding(10.0).shadow(soft_shadow()).inner_margin(egui::Margin::symmetric(8.0, 6.0)).show(&mut cu, |ui| {
                    ui.set_max_width((col_w * 0.6).max(260.0));
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for (name, addr) in &matches {
                        if completion_row(ui, &pal, name, addr) {
                            pick = Some(addr.clone());
                        }
                    }
                });
                list_shown = frame.response.rect;
                if let Some(a) = pick {
                    self.to_draft = a;
                    commit_to = true;
                    list_shown = Rect::NOTHING;
                }
            }
        }
        self.to_list = list_shown;
        if commit_to {
            self.commit_to_draft();
        }
        if !self.compose.attachments.is_empty() && !review {
            cu.add_space(6.0);
            let names: Vec<String> = self.compose.attachments.iter().map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).collect();
            cu.label(RichText::new(format!("📎 {}", names.join(" · "))).size(12.5).color(pal.muted));
        }
        cu.add_space(28.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut cu, |ui| {
            let te = ui.add(
                egui::TextEdit::multiline(&mut self.compose.body)
                    .frame(false)
                    .desired_width(f32::INFINITY)
                    .desired_rows(18)
                    .font(FontId::proportional(15.5))
                    .hint_text(RichText::new(if reply.is_some() { "Write your reply" } else { "Write your message" }).color(pal.muted.linear_multiply(0.8))),
            );
            if self.compose.focus_body {
                te.request_focus();
                self.compose.focus_body = false;
            }
            // The signature of the From account, under the text. It follows the From field and
            // goes into the mail at Send.
            ui.add_space(10.0);
            let link = |ui: &mut Ui, text: &str| ui.add(egui::Label::new(RichText::new(text).size(12.5).color(pal.blue)).sense(Sense::click())).clicked();
            match self.signature(self.compose.from_account) {
                Some(sig) if !self.compose.no_signature => {
                    ui.label(RichText::new("-- ").size(15.5).color(pal.muted));
                    sigedit::show(ui, &sig, 15.5, pal.muted, pal.link);
                    if link(ui, "Remove signature") {
                        self.compose.no_signature = true;
                    }
                }
                Some(_) => {
                    if link(ui, "Add signature") {
                        self.compose.no_signature = false;
                    }
                }
                None if !self.cfg.accounts.is_empty() => {
                    if link(ui, "Add a signature for this account") {
                        self.settings_page = SettingsPage::Accounts;
                        self.settings_open = true;
                    }
                }
                None => {}
            }
        });

        // ---- "Before sending" panel
        if review {
            let pr = Rect::from_min_max(pos2(full.right() - panel_w - 8.0, full.top() + 8.0), pos2(full.right() - 8.0, full.bottom() - 8.0));
            send |= self.review_panel(ui, pr, reply.as_ref(), t);
        }

        // ---- actions
        if send {
            self.send_draft(t);
        } else if save {
            self.save_draft(t);
        } else if discard {
            let (server, local) = (self.compose.draft_of.take(), self.compose.draft_msg.take());
            self.forget_draft(server, local);
            self.compose = Compose::default();
        self.to_draft.clear();
            self.toast(t, "Draft discarded", None);
        } else if collapse {
            self.compose.open = false;
            self.compose.review_open = false;
            if !self.compose.body.trim().is_empty() {
                self.toast(t, "Draft kept · press C or Compose to carry on", None);
            }
        }
    }

    fn add_attachments(&mut self, paths: Vec<std::path::PathBuf>) {
        for p in paths {
            if p.is_file() && !self.compose.attachments.contains(&p) {
                self.compose.attachments.push(p);
            }
        }
    }

    fn pick_files(&mut self) {
        if let Some(files) = rfd::FileDialog::new().set_title("Attach files").pick_files() {
            self.add_attachments(files);
        }
    }

    /// Everyone the draft goes to, checked: each entry must hold an email address.
    fn bad_addresses(list: &str) -> Vec<String> {
        list.split(',').map(|s| s.trim()).filter(|s| !s.is_empty() && !(s.contains('@') && s.contains('.'))).map(|s| s.to_string()).collect()
    }

    /// Move what is being typed into the recipient list. The only way an address becomes a
    /// chip, so that typing one is never mistaken for accepting one.
    fn commit_to_draft(&mut self) {
        let typed: Vec<String> =
            self.to_draft.split(|c| c == ',' || c == ';').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
        if typed.is_empty() {
            return;
        }
        let mut all: Vec<String> =
            self.compose.to.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
        all.extend(typed);
        self.compose.to = all.join(", ");
        self.to_draft.clear();
    }

    /// The signature of an account, when it has one.
    fn signature(&self, ai: usize) -> Option<String> {
        self.cfg.accounts.get(ai).map(|a| a.signature.trim_end().to_string()).filter(|s| !s.trim().is_empty())
    }

    fn send_draft(&mut self, t: f64) {
        // Hitting Send straight after typing an address, without Enter, used to send to nobody.
        self.commit_to_draft();
        let c = &self.compose;
        let bad: Vec<String> = [&c.to, &c.cc, &c.bcc].iter().flat_map(|l| Self::bad_addresses(l)).collect();
        if !c.to.contains('@') {
            self.compose.review_open = true;
            self.toast(t, "Add at least one recipient.", None);
            return;
        }
        if !bad.is_empty() {
            self.compose.review_open = true;
            self.toast(t, format!("Check this address: {}", bad.join(", ")), None);
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        let mut draft = std::mem::take(&mut self.compose);
        draft.open = false;
        draft.review_open = false;
        // The signature goes in now: under the text, above a forwarded message.
        if let (false, Some(sig)) = (draft.no_signature, self.signature(draft.from_account)) {
            let block = format!("\n\n-- \n{}", sync::sig_plain(&sig));
            match draft.body.find("\n\n---------- Forwarded message ----------") {
                Some(p) => draft.body.insert_str(p, &block),
                None => {
                    let end = draft.body.trim_end().len();
                    draft.body.truncate(end);
                    draft.body.push_str(&block);
                }
            }
            draft.signed = Some(block);
        }
        self.outbox.push(Outgoing { id, sending: false, draft, send_at: t + UNDO_SEND_SECONDS });
        self.toast = Some(Toast { text: String::new(), until: t + UNDO_SEND_SECONDS, undo: Some(UndoAction::CancelSend(id)) });
    }

    /// Open the reply panel already set to Reply All or Forward.
    fn reply_as(&mut self, id: usize, mode: ReplyMode) {
        self.open_reply(id);
        if self.compose.open {
            if let Some(i) = self.idx(id) {
                let m = self.msgs[i].clone();
                self.set_mode(mode, &m);
            }
        }
    }

    /// Reply / Reply All / Forward: who it goes to and what the subject says.
    fn set_mode(&mut self, mode: ReplyMode, m: &Msg) {
        let base = m.subject.trim_start_matches("Re: ").trim_start_matches("Fwd: ").to_string();
        let own: Vec<String> = self.accounts.iter().map(|a| a.address.to_lowercase()).collect();
        match mode {
            ReplyMode::Reply => {
                self.compose.to = m.from_addr.clone();
                self.compose.cc.clear();
                self.compose.subject = format!("Re: {base}");
            }
            ReplyMode::ReplyAll => {
                self.compose.to = m.from_addr.clone();
                let raw = source_of(m);
                let mut others: Vec<String> = Vec::new();
                if let Some(parsed) = mail_parser::MessageParser::default().parse(&raw) {
                    for list in [parsed.to(), parsed.cc()].into_iter().flatten() {
                        for a in list.iter() {
                            if let Some(e) = a.address() {
                                let e = e.to_lowercase();
                                if !own.contains(&e) && e != m.from_addr && !others.contains(&e) {
                                    others.push(e);
                                }
                            }
                        }
                    }
                }
                self.compose.cc = others.join(", ");
                self.compose.show_cc |= !self.compose.cc.is_empty();
                self.compose.subject = format!("Re: {base}");
            }
            ReplyMode::Forward => {
                self.compose.to.clear();
                self.compose.cc.clear();
                self.compose.subject = format!("Fwd: {base}");
                if !self.compose.body.contains("---------- Forwarded message ----------") {
                    self.compose.body.push_str(&format!(
                        "\n\n---------- Forwarded message ----------\nFrom: {} <{}>\nDate: {}\nSubject: {}\nTo: {}\n\n{}",
                        m.from_name,
                        m.from_addr,
                        m.received.format("%a, %b %-d, %Y at %-I:%M %p"),
                        m.subject,
                        m.to,
                        m.body
                    ));
                }
            }
        }
        self.compose.mode = mode;
    }

    /// The panel Next opens: Reply / Reply All / Forward, From, To, CC/BCC, Subject, Attachments, Send.
    fn review_panel(&mut self, ui: &mut Ui, pr: Rect, reply: Option<&Msg>, t: f64) -> bool {
        let pal = self.pal();
        let mut send = false;
        let mut pu = ui.child_ui(pr, egui::Layout::top_down(egui::Align::Min), None);
        let field_bg = if self.background.dark() { Color32::from_rgb(0x28, 0x28, 0x2C) } else { Color32::from_rgb(0xF4, 0xF3, 0xEF) };
        let label = |ui: &mut Ui, s: &str| {
            ui.label(RichText::new(s).size(12.5).color(pal.muted));
        };
        let field = |ui: &mut Ui, value: &mut String, hint: &str| {
            egui::Frame::none().fill(field_bg).rounding(12.0).inner_margin(egui::Margin::symmetric(12.0, 10.0)).show(ui, |ui| {
                ui.add(egui::TextEdit::singleline(value).frame(false).desired_width(f32::INFINITY).font(FontId::proportional(14.0)).hint_text(RichText::new(hint).color(pal.muted)));
            });
            ui.add_space(10.0);
        };
        egui::Frame::none().fill(pal.card).rounding(22.0).shadow(soft_shadow()).inner_margin(egui::Margin::symmetric(20.0, 18.0)).show(&mut pu, |ui| {
            ui.set_min_size(vec2(pr.width() - 40.0, pr.height() - 36.0));
            ui.set_max_width(pr.width() - 40.0);
            // header
            ui.horizontal(|ui| {
                bold(ui, "Before sending", 15.0, pal.ink);
                ui.label(RichText::new("You can still edit the body").size(12.5).color(pal.muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = shape_button(ui, Vec2::splat(28.0), pal.chip_bg, pal.faint, |p, r| {
                        icons::draw(p, Rect::from_center_size(r.center(), Vec2::splat(10.0)), Icon::Close, pal.ink);
                    });
                    if r.on_hover_text("Close (Esc)").clicked() {
                        self.compose.review_open = false;
                    }
                });
            });
            ui.add_space(12.0);
            let bottom_reserved = 70.0;
            let scroll_h = (ui.available_height() - bottom_reserved).max(120.0);
            egui::ScrollArea::vertical().max_height(scroll_h).auto_shrink([false, false]).show(ui, |ui| {
                // Reply / Reply All / Forward
                if let Some(m) = reply {
                    let mut pick = None;
                    egui::Frame::none().fill(pal.chip_bg).rounding(14.0).inner_margin(egui::Margin::same(3.0)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for (mode, name) in [(ReplyMode::Reply, "Reply"), (ReplyMode::ReplyAll, "Reply All"), (ReplyMode::Forward, "Forward")] {
                                let sel = self.compose.mode == mode;
                                let g = ui.fonts(|f| f.layout_no_wrap(name.to_string(), FontId::proportional(13.5), if sel { pal.ink } else { pal.muted }));
                                let r = shape_button(ui, vec2(g.size().x + 26.0, 28.0), if sel { pal.card } else { Color32::TRANSPARENT }, if sel { pal.card } else { pal.faint }, |p, r| {
                                    p.galley(r.center() - g.size() / 2.0, g, pal.ink);
                                });
                                if r.clicked() && !sel {
                                    pick = Some(mode);
                                }
                            }
                        });
                    });
                    if let Some(mode) = pick {
                        self.set_mode(mode, m);
                    }
                    ui.add_space(14.0);
                }
                // From
                label(ui, "From");
                let accounts = self.accounts.clone();
                let cur = self.compose.from_account.min(accounts.len().saturating_sub(1));
                egui::Frame::none().fill(field_bg).rounding(12.0).inner_margin(egui::Margin::symmetric(12.0, 8.0)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if let Some(a) = accounts.get(cur) {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                            ui.painter().circle_filled(r.center(), 4.0, a.color);
                        }
                        let text = accounts.get(cur).map(|a| format!("{} · {}", a.alias, a.address)).unwrap_or_default();
                        let wv = &mut ui.visuals_mut().widgets;
                        for w in [&mut wv.inactive, &mut wv.hovered, &mut wv.active, &mut wv.open] {
                            w.weak_bg_fill = Color32::TRANSPARENT;
                            w.bg_fill = Color32::TRANSPARENT;
                            w.bg_stroke = Stroke::NONE;
                        }
                        egui::ComboBox::from_id_salt("from_account").width(ui.available_width() - 6.0).selected_text(RichText::new(text).size(14.0)).show_ui(ui, |ui| {
                            for (i, a) in accounts.iter().enumerate() {
                                ui.selectable_value(&mut self.compose.from_account, i, format!("{} · {}", a.alias, a.address));
                            }
                        });
                    });
                });
                ui.add_space(10.0);
                // To + CC/BCC + contacts
                let mut add_contact: Option<String> = None;
                ui.horizontal(|ui| {
                    label(ui, "To");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let r = icon_button(ui, pal, Icon::Person, 24.0, false).on_hover_text("Pick from people you've had mail from");
                        let pid = egui::Id::new("contacts_popup");
                        if r.clicked() {
                            ui.memory_mut(|m| m.toggle_popup(pid));
                        }
                        let contacts = self.known_contacts();
                        egui::popup::popup_below_widget(ui, pid, &r, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                            ui.set_min_width(260.0);
                            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                                if contacts.is_empty() {
                                    ui.label(RichText::new("No contacts yet").color(pal.muted));
                                }
                                for (name, addr) in &contacts {
                                    if ui.selectable_label(false, format!("{name}  ·  {addr}")).clicked() {
                                        add_contact = Some(addr.clone());
                                    }
                                }
                            });
                        });
                        let cc_text = RichText::new("CC/BCC").size(12.5).color(if self.compose.show_cc { pal.blue } else { pal.ink });
                        if ui.add(egui::Label::new(cc_text).sense(Sense::click())).on_hover_text("Show Cc and Bcc").clicked() {
                            self.compose.show_cc = !self.compose.show_cc;
                        }
                    });
                });
                if let Some(a) = add_contact {
                    let to = self.compose.to.trim().trim_end_matches(',').to_string();
                    self.compose.to = if to.is_empty() { a } else { format!("{to}, {a}") };
                    self.to_draft.clear();
                }
                // Recipients as chips: a comma-separated string is fine to send, but it is a
                // poor thing to edit — you cannot see where one address ends and the next
                // begins, and removing the middle one means counting commas.
                let mut recipients: Vec<String> = self.compose.to.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
                let mut drop_at: Option<usize> = None;
                if !recipients.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        for (i, a) in recipients.iter().enumerate() {
                            egui::Frame::none().fill(pal.chip_bg).rounding(13.0).inner_margin(egui::Margin::symmetric(10.0, 4.0)).show(ui, |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.label(RichText::new(a).size(13.0).color(pal.ink));
                                let (r, resp) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::click());
                                icons::draw(ui.painter(), r, Icon::Close, if resp.hovered() { pal.rust } else { pal.chip_ink });
                                if resp.on_hover_text("Remove").clicked() {
                                    drop_at = Some(i);
                                }
                            });
                        }
                    });
                    ui.add_space(6.0);
                }
                if let Some(i) = drop_at {
                    recipients.remove(i);
                    self.compose.to = recipients.join(", ");
                }

                // One line for the next address. Enter, comma or semicolon turns it into a chip.
                let te = ui.add(
                    egui::TextEdit::singleline(&mut self.to_draft)
                        .desired_width(ui.available_width())
                        .hint_text(RichText::new(if self.compose.to.is_empty() { "name@example.com" } else { "Add another" }).color(pal.muted))
                        .font(FontId::proportional(14.0)),
                );
                let committed = self.to_draft.contains(',') || self.to_draft.contains(';');
                let entered = te.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if committed || entered {
                    self.commit_to_draft();
                }

                // Completion on what is being typed.
                let typed = self.to_draft.trim().to_string();
                let matches = if typed.is_empty() { vec![] } else { self.contact_matches(&typed) };
                if !matches.is_empty() {
                    let mut pick: Option<String> = None;
                    ui.add_space(4.0);
                    egui::Frame::none().fill(pal.chip_bg).rounding(10.0).inner_margin(egui::Margin::symmetric(8.0, 6.0)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 1.0;
                        for (name, addr) in &matches {
                            if completion_row(ui, &pal, name, addr) {
                                pick = Some(addr.clone());
                            }
                        }
                    });
                    if let Some(a) = pick {
                        self.to_draft = a;
                        self.commit_to_draft();
                    }
                    ui.add_space(4.0);
                }
                if self.compose.show_cc {
                    label(ui, "Cc");
                    field(ui, &mut self.compose.cc, "Copied, everyone sees them");
                    label(ui, "Bcc");
                    field(ui, &mut self.compose.bcc, "Hidden copy, nobody sees them");
                }
                label(ui, "Subject");
                field(ui, &mut self.compose.subject, "What it's about");
                // Attachments
                label(ui, "Attachments");
                let hovering = ui.input(|i| !i.raw.hovered_files.is_empty());
                let (zone, zresp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                let stroke = Stroke::new(1.2, if hovering || zresp.hovered() { pal.blue } else { pal.muted.linear_multiply(0.7) });
                ui.painter().add(egui::Shape::dashed_line(&rounded_path(zone.shrink(1.0), 12.0), stroke, 5.0, 4.0));
                icons::draw(ui.painter(), Rect::from_center_size(zone.left_center() + vec2(22.0, 0.0), Vec2::splat(14.0)), Icon::Paperclip, pal.muted);
                ui.painter().text(zone.left_center() + vec2(40.0, 0.0), Align2::LEFT_CENTER, if hovering { "Drop to attach" } else { "Drop files here, or click to choose" }, FontId::proportional(13.5), pal.muted);
                if zresp.clicked() {
                    self.pick_files();
                }
                ui.add_space(6.0);
                let mut remove = None;
                for (i, path) in self.compose.attachments.iter().enumerate() {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                    let size_txt = if size >= 1_048_576 { format!("{:.1} MB", size as f64 / 1_048_576.0) } else { format!("{} KB", (size + 1023) / 1024) };
                    egui::Frame::none().fill(field_bg).rounding(10.0).inner_margin(egui::Margin::symmetric(10.0, 6.0)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                            icons::draw(ui.painter(), r, Icon::Paperclip, pal.ink);
                            ui.add(egui::Label::new(RichText::new(name).size(13.5)).truncate());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let x = shape_button(ui, Vec2::splat(22.0), Color32::TRANSPARENT, pal.faint, |p, r| {
                                    icons::draw(p, Rect::from_center_size(r.center(), Vec2::splat(8.0)), Icon::Close, pal.muted);
                                });
                                if x.on_hover_text("Remove").clicked() {
                                    remove = Some(i);
                                }
                                ui.label(RichText::new(size_txt).size(12.0).color(pal.muted));
                            });
                        });
                    });
                    ui.add_space(4.0);
                }
                if let Some(i) = remove {
                    self.compose.attachments.remove(i);
                }
                let total: u64 = self.compose.attachments.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
                if total > 25 * 1_048_576 {
                    ui.label(RichText::new("Over 25 MB: many mail servers refuse messages this big.").size(12.0).color(Color32::from_rgb(0xC8, 0x3A, 0x2E)));
                }
            });
            // Send
            ui.add_space(10.0);
            ui.vertical_centered(|ui| {
                let r = shape_button(ui, vec2(118.0, 40.0), pal.pill, pal.pill.linear_multiply(0.85), |p, r| {
                    p.text(r.center() - vec2(14.0, 0.0), Align2::CENTER_CENTER, "Send", FontId::proportional(14.5), pal.pill_ink);
                    p.text(r.center() - vec2(13.5, 0.0), Align2::CENTER_CENTER, "Send", FontId::proportional(14.5), pal.pill_ink);
                    p.text(r.center() + vec2(24.0, 0.0), Align2::CENTER_CENTER, "⌘↩", FontId::proportional(11.0), pal.pill_ink.linear_multiply(0.7));
                });
                if r.clicked() {
                    send = true;
                }
            });
        });
        let _ = t;
        send
    }

    /// People you've had mail from, for the To picker.
    /// Addresses worth suggesting, ranked. Built from the mail already on this Mac: who
    /// wrote to you, and who you wrote to. No address book and no permission to ask for —
    /// the people you actually correspond with are already in the mailbox.
    fn contact_matches(&self, typed: &str) -> Vec<(String, String)> {
        let q = typed.trim().to_lowercase();
        if q.len() < 2 {
            return vec![];
        }
        // address -> (name, how many times seen, most recent)
        let mut seen: std::collections::HashMap<String, (String, usize, DateTime<Local>)> = Default::default();
        let mut note = |addr: &str, name: &str, when: DateTime<Local>| {
            let a = addr.trim().to_lowercase();
            // Your own addresses stay in: writing to yourself is a normal thing to do, and
            // leaving them out meant julien@ could never complete to your own account.
            if a.is_empty() || !a.contains('@') {
                return;
            }
            let e = seen.entry(a).or_insert_with(|| (name.to_string(), 0, when));
            e.1 += 1;
            if when > e.2 {
                e.2 = when;
            }
            if e.0.is_empty() && !name.is_empty() {
                e.0 = name.to_string();
            }
        };
        for m in self.msgs.iter().filter(|m| m.found.is_none()) {
            if m.folder == Folder::Spam {
                continue;
            }
            if m.folder == Folder::Sent {
                // Who you write to counts for more than who writes to you.
                for part in m.to.split(|c| c == ',' || c == ';') {
                    note(part, "", m.received);
                }
            } else {
                note(&m.from_addr, &m.from_name, m.received);
            }
        }
        // Matching has to survive an @ being typed. A plain substring test fails there:
        // "julien@" is inside neither "Julien Terraz" nor "julien.terraz@razorfish.fr", so
        // the list emptied exactly when the address was half written.
        let hit = |addr: &str, name: &str| -> bool {
            let n = name.to_lowercase();
            if addr.starts_with(&q) || addr.contains(&q) || n.contains(&q) {
                return true;
            }
            // Each word of the name, so "terraz" finds "Julien Terraz", and the local part
            // on its own, so "julien@" finds julien@anything.
            if let Some((local, _)) = addr.split_once('@') {
                if let Some(typed_local) = q.strip_suffix('@') {
                    if local.starts_with(typed_local) {
                        return true;
                    }
                }
                if local.replace(['.', '_', '-'], "").starts_with(&q.replace(['.', '_', '-'], "")) {
                    return true;
                }
            }
            n.split_whitespace().any(|w| w.starts_with(&q))
        };
        let mut v: Vec<(String, String, usize, DateTime<Local>)> = seen
            .into_iter()
            .filter(|(addr, (name, _, _))| hit(addr, name))
            .map(|(addr, (name, n, when))| (name, addr, n, when))
            .collect();
        // Often first, then recently. A one-off from last year should not win over someone
        // you write to every week.
        v.sort_by(|a, b| b.2.cmp(&a.2).then(b.3.cmp(&a.3)));
        v.truncate(6);
        v.into_iter().map(|(n, a, _, _)| (n, a)).collect()
    }

    fn known_contacts(&self) -> Vec<(String, String)> {
        let own: Vec<String> = self.accounts.iter().map(|a| a.address.to_lowercase()).collect();
        let mut v: Vec<(String, String)> = Vec::new();
        for m in self.msgs.iter().filter(|m| m.found.is_none()) {
            if m.folder == Folder::Spam || m.from_addr.is_empty() || own.contains(&m.from_addr) || v.iter().any(|(_, a)| a == &m.from_addr) {
                continue;
            }
            v.push((m.from_name.clone(), m.from_addr.clone()));
        }
        v.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        v.truncate(60);
        v
    }

    fn snooze_window(&mut self, ctx: &egui::Context, now: DateTime<Local>, t: f64) {
        let pal = self.pal();
        let Some(d) = self.snooze.as_mut() else { return };
        let mut open = true;
        let mut chosen: Option<DateTime<Local>> = None;
        let mut confirm_custom = false;
        egui::Window::new(RichText::new("When should it return?").size(15.0).strong())
            .id(egui::Id::new("snooze_win"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(320.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                for (name, when) in snooze_presets(now) {
                    let (r, resp) = ui.allocate_exact_size(vec2(320.0, 36.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(r, 10.0, pal.hover);
                    }
                    ui.painter().text(r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, name, FontId::proportional(14.0), pal.ink);
                    ui.painter().text(r.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, when.format("%a %-I:%M %p").to_string(), FontId::proportional(13.0), pal.muted);
                    if resp.clicked() {
                        chosen = Some(when);
                    }
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Choose an exact date and time").size(12.5).color(pal.muted));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut d.date).desired_width(110.0).hint_text("YYYY-MM-DD"));
                    ui.add(egui::TextEdit::singleline(&mut d.time).desired_width(60.0).hint_text("HH:MM"));
                    let r = shape_button(ui, vec2(80.0, 28.0), pal.pill, pal.pill, |p, r| {
                        p.text(r.center(), Align2::CENTER_CENTER, "Snooze", FontId::proportional(13.0), pal.pill_ink);
                    });
                    if r.clicked() {
                        confirm_custom = true;
                    }
                });
                if let Some(e) = &d.error {
                    ui.label(RichText::new(e).color(Color32::from_rgb(0xC8, 0x3A, 0x2E)).size(12.5));
                }
            });
        if confirm_custom {
            let parsed = chrono::NaiveDateTime::parse_from_str(&format!("{} {}", d.date.trim(), d.time.trim()), "%Y-%m-%d %H:%M")
                .ok()
                .and_then(|n| Local.from_local_datetime(&n).earliest());
            match parsed {
                Some(when) if when > now => chosen = Some(when),
                Some(_) => d.error = Some("Choose a time in the future.".into()),
                None => d.error = Some("Use the form 2026-12-31 and 09:00.".into()),
            }
        }
        let id = d.msg;
        if let Some(when) = chosen {
            self.snooze = None;
            self.do_snooze(id, when, t);
        } else if !open {
            self.snooze = None;
        }
    }

    fn toast_area(&mut self, ctx: &egui::Context, t: f64) {
        let Some(toast) = &self.toast else { return };
        let mut do_undo = None;
        let text = match toast.undo {
            Some(UndoAction::CancelSend(_)) => format!("Sending in {} seconds", (toast.until - t).ceil().max(0.0) as i64),
            _ => toast.text.clone(),
        };
        let undo = toast.undo.clone();
        let y = if self.open.is_some() { -90.0 } else { -28.0 };
        egui::Area::new(egui::Id::new("toast")).anchor(Align2::CENTER_BOTTOM, [0.0, y]).show(ctx, |ui| {
            egui::Frame::none().fill(Color32::from_rgb(0x1C, 0x1C, 0x1E)).rounding(18.0).inner_margin(egui::Margin::symmetric(16.0, 9.0)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(text).size(13.5).color(Color32::WHITE));
                    if let Some(u) = undo {
                        if ui.add(egui::Button::new(RichText::new("Undo").size(13.5).strong().color(Color32::from_rgb(0x9D, 0xB4, 0xFF))).frame(false)).clicked() {
                            do_undo = Some(u);
                        }
                    }
                });
            });
        });
        if let Some(u) = do_undo {
            self.toast = None;
            self.undo(u);
        }
    }
}

/// The window on macOS: the body, and above it a tab for the red / yellow / green buttons,
/// joined to the body by a concave curve. The tab is hidden: it slides up out of the body when
/// the pointer comes near the top-left corner, and the buttons fade in with it. Paints it all,
/// takes a drag on the tab as a window drag, and keeps the content panels below the tab.
/// Returns the panels' fill: none, the body is painted here.
const TAB_W: f32 = 80.0;
const TAB_H: f32 = 30.0;
fn window_shape(ctx: &egui::Context, fill: Color32) -> Color32 {
    let (tab_r, fillet, body_r) = (13.0_f32, 14.0_f32, 18.0_f32);
    let screen = ctx.screen_rect();
    let top = screen.top() + TAB_H;
    // Open while the pointer is near the corner, or on the open tab.
    let tab_full = Rect::from_min_size(screen.min, vec2(TAB_W, TAB_H));
    let near = Rect::from_min_max(pos2(screen.left(), top), pos2(screen.left() + TAB_W + 60.0, top + 50.0));
    let was_open = ctx.data(|d| d.get_temp::<bool>(egui::Id::new("window_tab_open")).unwrap_or(false));
    let open = ctx.input(|i| i.pointer.hover_pos()).map_or(false, |p| near.contains(p) || (was_open && tab_full.expand(6.0).contains(p)));
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("window_tab_open"), open));
    let k = ctx.animate_bool_with_time(egui::Id::new("window_tab_anim"), open, 0.24);
    let e = 1.0 - (1.0 - k).powi(3); // ease out
    // The buttons wait for the tab: they fade in over the last quarter of the opening, once the
    // tab is up (98 % there), and fade out first on the way back.
    let b = ((k - 0.75) / 0.25).clamp(0.0, 1.0);
    set_window_buttons(b * b * (3.0 - 2.0 * b));

    egui::TopBottomPanel::top("window_tab").exact_height(TAB_H).frame(egui::Frame::none()).show_separator_line(false).show(ctx, |ui| {
        if k > 0.5 && ui.interact(tab_full, egui::Id::new("window_tab_drag"), Sense::click_and_drag()).drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
    });
    let p = ctx.layer_painter(egui::LayerId::background());
    // The body; its top-left corner turns square as the tab comes out of it.
    p.rect_filled(Rect::from_min_max(pos2(screen.left(), top), screen.max), egui::Rounding { nw: body_r * (1.0 - e), ne: body_r, sw: body_r, se: body_r }, fill);
    if e > 0.01 {
        // The tab, rising from the body's top edge (and run down into it, so there is no seam).
        let h = TAB_H * e;
        p.rect_filled(Rect::from_min_max(pos2(screen.left(), top - h), pos2(screen.left() + TAB_W, top + body_r)), egui::Rounding { nw: tab_r.min(h), ne: tab_r.min(h), sw: 0.0, se: 0.0 }, fill);
        // The concave curve from the tab's side into the body's top edge: a fan from the
        // corner where they meet, out to a quarter circle.
        let f = (fillet * e).max(0.5);
        let corner = pos2(screen.left() + TAB_W, top);
        let centre = pos2(corner.x + f, top - f);
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(corner, fill);
        let n = 24;
        for i in 0..=n {
            let a = std::f32::consts::FRAC_PI_2 * i as f32 / n as f32;
            mesh.colored_vertex(pos2(centre.x - f * a.cos(), centre.y + f * a.sin()), fill);
        }
        for i in 1..=n as u32 {
            mesh.add_triangle(0, i, i + 1);
        }
        p.add(mesh);
    }
    Color32::TRANSPARENT
}

/// Show the window's red / yellow / green buttons at this opacity (0 hides them).
#[cfg(target_os = "macos")]
fn set_window_buttons(alpha: f32) {
    use objc2_app_kit::{NSApplication, NSWindowButton};
    thread_local! { static LAST: std::cell::Cell<f32> = std::cell::Cell::new(-1.0); }
    if LAST.with(|l| (l.get() - alpha).abs() < 0.005) {
        return;
    }
    let Some(mtm) = objc2::MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    for w in app.windows().iter() {
        if w.title().to_string() != "Lofimail" {
            continue;
        }
        for b in [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton] {
            if let Some(btn) = w.standardWindowButton(b) {
                btn.setAlphaValue(alpha as f64);
                btn.setHidden(alpha < 0.01);
            }
        }
        LAST.with(|l| l.set(alpha));
    }
}
#[cfg(not(target_os = "macos"))]
fn set_window_buttons(_alpha: f32) {}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--check-sync") {
        std::process::exit(sync::check_sync());
    }
    notify::listen();
    let shot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1).cloned());
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([980.0, 600.0])
        .with_title("Lofimail");
    // Inside the .app the Dock shows the bundle icon, which follows light and dark
    // (Assets.car, built in release.yml). An icon set here would replace it with one
    // fixed picture; no icon makes eframe set the egui logo; an EMPTY one makes
    // eframe leave the Dock alone. Outside a bundle (cargo run): the dark icon.
    let in_bundle = std::env::current_exe()
        .map(|p| p.to_string_lossy().contains(".app/Contents/MacOS/"))
        .unwrap_or(false);
    if in_bundle {
        viewport = viewport.with_icon(egui::IconData::default());
    } else if let Ok(img) = image::load_from_memory(include_bytes!("../assets/icon.png")) {
        let img = img.into_rgba8();
        let (w, h) = img.dimensions();
        viewport = viewport.with_icon(egui::IconData { rgba: img.into_raw(), width: w, height: h });
    }
    #[cfg(target_os = "macos")]
    {
        // Transparent: the window is drawn as a body with a tab on top for the window buttons.
        viewport = viewport.with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false).with_transparent(true);
    }
    let mut options = eframe::NativeOptions::default();
    if shot.is_some() {
        viewport = viewport.with_active(false);
        // --small: the check at the smallest window size.
        if args.iter().any(|a| a == "--small") {
            viewport = viewport.with_inner_size([980.0, 600.0]);
        }
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
        #[cfg(target_os = "macos")]
        {
            options.event_loop_builder = Some(Box::new(|b| {
                use winit::platform::macos::EventLoopBuilderExtMacOS;
                b.with_activate_ignoring_other_apps(false);
            }));
        }
        options.run_and_return = true;
    }
    options.viewport = viewport;
    eframe::run_native("mailchat", options, Box::new(move |cc| Ok(Box::new(App::new(&cc.egui_ctx, shot)))))
}

/// A part worth listing as a file. Pictures placed inside the page (an image with a Content-ID
/// that isn't marked as an attachment) are not; a PDF with a Content-ID still is: Apple Mail
/// and Outlook give one to every part.
fn is_file(a: &mail_parser::MessagePart) -> bool {
    let image = a.content_type().map_or(false, |c| c.ctype().eq_ignore_ascii_case("image"));
    let attached = a.content_disposition().map_or(false, |d| d.is_attachment());
    !(image && a.content_id().is_some() && !attached)
}

/// The name to save a part under: its own, without anything that would make it a path.
fn file_name(a: &mail_parser::MessagePart) -> String {
    let name: String = a.attachment_name().unwrap_or("").chars().map(|c| if matches!(c, '/' | '\\' | ':') { '-' } else { c }).collect();
    let name = name.trim().trim_start_matches('.').to_string();
    if !name.is_empty() {
        return name;
    }
    match a.content_type().and_then(|c| c.subtype()) {
        Some(ext) => format!("attachment.{}", ext.to_ascii_lowercase()),
        None => "attachment".into(),
    }
}

fn fmt_size(bytes: usize) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KB", (bytes + 1023) / 1024)
    }
}
