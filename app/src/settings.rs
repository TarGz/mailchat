// Settings window (its own window, like the original): Accounts, Sync, Memory, Blocked Senders, License, Appearance.
use super::*;
use crate::sync::{self, Fetched, ImapAccount, Mode, SyncEvent};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    Accounts,
    Sync,
    Notifications,
    Memory,
    Blocked,
    Signatures,
    License,
    Appearance,
    Todo,
}

/// Settings → Accounts → Lofimail account, while signed out: the sign-in form.
#[derive(Default)]
pub struct CloudForm {
    pub email: String,
    pub password: String,
    /// Only to create an account.
    pub invite: String,
    /// The form creates an account (true) or signs in (false).
    pub creating: bool,
    pub busy: bool,
    pub error: Option<String>,
}

/// The signature editor while it is open: which account, the style and fields being edited,
/// and the signature as it was (put back by Cancel).
pub struct SigSheet {
    pub ai: usize,
    pub fields: sync::SigFields,
    pub before: String,
}

#[derive(Clone)]
pub enum AcctStatus {
    Never,
    Syncing,
    Ok { at: DateTime<Local>, total: usize, new: usize },
    Error(String),
    /// The account is in the shared settings but its password isn't in this Mac's keychain.
    NeedsPassword,
}

#[derive(Default)]
pub struct AddForm {
    pub email: String,
    pub name: String,
    pub host: String,
    pub port: String,
    pub username: String,
    pub password: String,
    pub error: Option<String>,
    pub testing: bool,
    pub host_touched: bool,
    pub smtp_host: String,
    pub smtp_port: String,
}

pub const ACCOUNT_COLORS: [Color32; 5] = [
    Color32::from_rgb(0x2F, 0x6F, 0xEB),
    Color32::from_rgb(0xE0, 0x8A, 0x3A),
    Color32::from_rgb(0x3E, 0x9E, 0x5E),
    Color32::from_rgb(0x8A, 0x5C, 0xC8),
    Color32::from_rgb(0xD0, 0x5A, 0x7A),
];

pub fn account_from_cfg(i: usize, a: &ImapAccount) -> Account {
    Account {
        alias: if a.name.trim().is_empty() { a.email.clone() } else { a.name.clone() },
        address: a.email.clone(),
        color: ACCOUNT_COLORS[a.color.unwrap_or(i) % ACCOUNT_COLORS.len()],
    }
}

fn interval_label(m: u32) -> &'static str {
    match m {
        0 => "Only when I ask",
        1 => "Every minute",
        5 => "Every 5 minutes",
        15 => "Every 15 minutes",
        _ => "Every 30 minutes",
    }
}

fn days_label(d: u32) -> &'static str {
    match d {
        7 => "Last 7 days",
        30 => "Last 30 days",
        90 => "Last 90 days",
        _ => "Last year",
    }
}

fn card(pal: Pal, ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    egui::Frame::none().fill(pal.card).stroke(Stroke::new(1.0, pal.faint.linear_multiply(0.7))).rounding(22.0).inner_margin(egui::Margin::symmetric(20.0, 14.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

// ---- which messages a sync and the cache deal with: never the ones a search found ----

/// The ids an account's sync doesn't have to download: (Inbox, Sent).
pub(super) fn known_ids(msgs: &[Msg], ai: usize) -> (HashSet<u32>, HashSet<u32>) {
    let mine = || msgs.iter().filter(|m| m.account == ai && m.found.is_none());
    let inbox = mine().filter(|m| m.server_box.as_deref().map_or(true, |b| b.starts_with('→'))).filter_map(|m| m.uid).collect();
    let sent = mine().filter(|m| m.folder == Folder::Sent && m.server_box.is_some()).filter_map(|m| m.uid).collect();
    (inbox, sent)
}

/// The ids of the server's archive folder this Mac already has: archived mail that came from
/// that folder (mail archived here has no id there until the folder is read again).
pub(super) fn known_archive(msgs: &[Msg], ai: usize) -> HashSet<u32> {
    msgs.iter()
        .filter(|m| m.account == ai && m.found.is_none() && m.folder == Folder::Archive)
        .filter(|m| m.server_box.as_deref().map_or(false, |b| !b.starts_with('→')))
        .filter_map(|m| m.uid)
        .collect()
}

/// The ids of the server's Drafts folder this Mac already has.
pub(super) fn known_drafts(msgs: &[Msg], ai: usize) -> HashSet<u32> {
    msgs.iter().filter(|m| m.account == ai && m.found.is_none() && m.folder == Folder::Drafts && m.server_box.is_some()).filter_map(|m| m.uid).collect()
}

/// Drafts of an account gone from the server's Drafts folder (sent or deleted elsewhere), and
/// copies saved here that the folder now stands for.
pub(super) fn stale_drafts(msgs: &[Msg], ai: usize, drafts_box: &str, on_server: &HashSet<u32>) -> Vec<usize> {
    msgs.iter()
        .enumerate()
        .filter(|(_, m)| m.found.is_none() && m.account == ai && m.folder == Folder::Drafts)
        .filter(|(_, m)| match (m.uid, m.server_box.as_deref()) {
            (Some(u), Some(b)) => b != drafts_box || !on_server.contains(&u),
            _ => true,
        })
        .map(|(i, _)| i)
        .collect()
}

/// Archived mail of an account that the server's archive folder must now stand for: copies
/// this Mac archived itself (no id there yet) and server copies gone from the folder. Only in the
/// download window, and never one whose move is still on its way.
pub(super) fn stale_archive(msgs: &[Msg], ai: usize, archive_box: &str, on_server: &HashSet<u32>, since: DateTime<Local>) -> Vec<usize> {
    msgs.iter()
        .enumerate()
        .filter(|(_, m)| m.found.is_none() && m.account == ai && m.folder == Folder::Archive && m.received >= since)
        .filter(|(_, m)| match (m.uid, m.server_box.as_deref()) {
            (Some(u), Some(b)) if b == archive_box => !on_server.contains(&u),
            (None, b) => b.map_or(true, |b| !b.starts_with('→')),
            _ => false,
        })
        .map(|(i, _)| i)
        .collect()
}

/// Where the message the server's Inbox calls `uid` is in the list.
pub(super) fn in_inbox(msgs: &[Msg], ai: usize, uid: u32) -> Option<usize> {
    msgs.iter().position(|m| m.found.is_none() && m.account == ai && m.uid == Some(uid) && m.server_box.is_none())
}

/// Messages the server's Inbox no longer has, though it should: they were moved elsewhere.
/// `on_server` is every UID of the server's Inbox, whatever its age.
pub(super) fn left_inbox(msgs: &[Msg], ai: usize, on_server: &HashSet<u32>, pending: impl Fn(u32) -> bool) -> Vec<usize> {
    msgs.iter()
        .enumerate()
        .filter(|(_, m)| m.found.is_none() && m.account == ai && m.server_box.is_none() && m.folder == Folder::Inbox)
        .filter(|(_, m)| m.uid.map_or(false, |u| !on_server.contains(&u) && !pending(u)))
        .map(|(i, _)| i)
        .collect()
}

/// The mail of one account worth keeping between launches.
pub(super) fn cacheable(msgs: &[Msg], ai: usize) -> Vec<&Msg> {
    msgs.iter().filter(|m| m.found.is_none() && m.account == ai && m.uid.is_some()).collect()
}

impl App {
    // ---------------- sync plumbing ----------------
    pub(super) fn real_mode(&self) -> bool {
        !self.cfg.accounts.is_empty()
    }

    /// Save settings.json (shared through iCloud). Refused while the shared file hasn't been
    /// read yet, so a Mac that is still downloading it can't overwrite it with nothing.
    pub(super) fn save_cfg(&mut self) -> Result<(), String> {
        if self.cfg_pending {
            return Err("your settings are still downloading from iCloud".into());
        }
        // --test-mail never touches the real settings.
        if crate::mail::test_mail_mode() {
            return Ok(());
        }
        sync::save_config(&self.cfg)?;
        self.cfg_mtime = sync::modified();
        Ok(())
    }

    /// Re-read settings.json if another Mac changed it (last write wins, no merging).
    pub(super) fn reload_config(&mut self, ctx: &egui::Context, t: f64) {
        let mtime = sync::modified();
        if crate::mail::test_mail_mode() || (!self.cfg_pending && mtime == self.cfg_mtime) {
            return;
        }
        match sync::load_config() {
            sync::Loaded::Ok(new) => {
                let was_pending = self.cfg_pending;
                self.cfg_pending = false;
                self.cfg_mtime = mtime;
                eprintln!("[mailchat] settings reloaded (changed on disk)");
                self.apply_config(new, ctx);
                if !was_pending {
                    self.toast(t, "Settings updated from another Mac", None);
                }
            }
            sync::Loaded::Missing => {
                self.cfg_pending = false;
            }
            sync::Loaded::Pending(_) => {
                self.cfg_pending = true;
            }
        }
    }

    /// Take a freshly read settings file: keep the mail of accounts that are still there,
    /// drop the mail of accounts removed elsewhere, and sync accounts added elsewhere.
    fn apply_config(&mut self, new: sync::Config, ctx: &egui::Context) {
        let old: Vec<String> = self.cfg.accounts.iter().map(|a| a.email.clone()).collect();
        let fresh: Vec<String> = new.accounts.iter().map(|a| a.email.clone()).collect();
        self.cfg = new;
        if old == fresh {
            return;
        }
        self.close_results();
        self.forget_views();
        if old.is_empty() {
            self.msgs.clear();
        } else {
            self.msgs.retain(|m| old.get(m.account).map_or(false, |e| fresh.contains(e)));
            for m in self.msgs.iter_mut() {
                m.account = fresh.iter().position(|e| e == &old[m.account]).unwrap_or(0);
            }
        }
        if fresh.is_empty() {
            let (accounts, mut msgs) = sample_mail(Local::now());
            for m in msgs.iter_mut() {
                m.bucket = classify(m, &self.memories);
            }
            self.next_id = msgs.iter().map(|m| m.id).max().unwrap_or(0) + 1;
            self.accounts = accounts;
            self.msgs = msgs;
        } else {
            self.accounts = self.cfg.accounts.iter().enumerate().map(|(i, a)| account_from_cfg(i, a)).collect();
        }
        self.acct_status.retain(|k, _| fresh.contains(k));
        self.account_filter = None;
        self.open = None;
        self.selected = None;
        for (i, e) in fresh.iter().enumerate() {
            if !old.contains(e) {
                self.sync_account(i, ctx);
            }
        }
    }

    /// True the first time this mail (mailbox, IMAP uid) is announced, from either path.
    fn first_announce(&mut self, mailbox: &str, uid: u32) -> bool {
        let key = (mailbox.to_lowercase(), uid);
        if self.announced.contains(&key) {
            return false;
        }
        self.announced.push_back(key);
        if self.announced.len() > 500 {
            self.announced.pop_front();
        }
        true
    }

    /// A banner was clicked: its mail opens. The server can announce a mail before this Mac has
    /// it, so the click waits for the sync, 30 s at most.
    pub(super) fn open_clicked(&mut self, ctx: &egui::Context, t: f64) {
        if let Some(mail) = crate::notify::clicked() {
            self.clicked_mail = Some((mail, t + 30.0));
        }
        let Some(((mailbox, uid), until)) = self.clicked_mail.clone() else { return };
        let ai = self.cfg.accounts.iter().position(|a| a.email.eq_ignore_ascii_case(&mailbox));
        if let Some(i) = ai.and_then(|ai| in_inbox(&self.msgs, ai, uid)) {
            let id = self.msgs[i].id;
            self.clicked_mail = None;
            self.settings_open = false;
            self.go_inbox(None);
            self.open_message(id);
        } else if t > until {
            self.clicked_mail = None;
            self.toast(t, "That message is no longer in the Inbox", None);
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    pub(super) fn sync_account(&mut self, ai: usize, ctx: &egui::Context) {
        let Some(acc) = self.cfg.accounts.get(ai).cloned() else { return };
        if matches!(self.acct_status.get(&acc.email), Some(AcctStatus::Syncing)) {
            return;
        }
        match sync::load_password(&acc.email) {
            Ok(pw) => {
                self.acct_status.insert(acc.email.clone(), AcctStatus::Syncing);
                let (known_inbox, known_sent) = known_ids(&self.msgs, ai);
                let known_archive = known_archive(&self.msgs, ai);
                let known_drafts = known_drafts(&self.msgs, ai);
                sync::start(acc, pw, self.cfg.sync, false, known_inbox, known_sent, known_archive, known_drafts, self.sync_tx.clone(), ctx.clone());
            }
            Err(sync::PwError::Missing) => {
                eprintln!("[mailchat] {}: password missing from this Mac's keychain", acc.email);
                self.acct_status.insert(acc.email.clone(), AcctStatus::NeedsPassword);
            }
            Err(sync::PwError::Other(e)) => {
                self.acct_status.insert(acc.email.clone(), AcctStatus::Error(e));
            }
        }
    }

    pub(super) fn sync_all(&mut self, ctx: &egui::Context, t: f64) {
        self.last_auto_sync = t;
        // Senders moved on the iPhone count here too.
        if let Some(token) = self.cloud_token.clone() {
            crate::cloud::categories(token, self.sync_tx.clone(), ctx.clone());
        }
        for ai in 0..self.cfg.accounts.len() {
            self.sync_account(ai, ctx);
        }
    }

    /// The green dot: green when every account is fine, amber while syncing, red on an error.
    pub(super) fn sync_dot(&self, pal: Pal) -> (Color32, String) {
        if !self.real_mode() {
            return (pal.green, "Sample mail · add an account in Settings → Accounts".into());
        }
        let st: Vec<&AcctStatus> = self.cfg.accounts.iter().filter_map(|a| self.acct_status.get(&a.email)).collect();
        if st.iter().any(|s| matches!(s, AcctStatus::Error(_) | AcctStatus::NeedsPassword)) {
            (Color32::from_rgb(0xC8, 0x3A, 0x2E), "Mail server sync needs attention".into())
        } else if st.iter().any(|s| matches!(s, AcctStatus::Syncing)) {
            (Color32::from_rgb(0xE0, 0x9A, 0x2A), "Checking mail servers".into())
        } else {
            (pal.green, "All accounts up to date".into())
        }
    }

    /// The sync state in a few words, beside the tabs.
    pub(super) fn sync_label(&self) -> String {
        if !self.real_mode() {
            return "Sample mail".into();
        }
        let st: Vec<&AcctStatus> = self.cfg.accounts.iter().filter_map(|a| self.acct_status.get(&a.email)).collect();
        if st.iter().any(|s| matches!(s, AcctStatus::Error(_) | AcctStatus::NeedsPassword)) {
            "Needs attention".into()
        } else if st.iter().any(|s| matches!(s, AcctStatus::Syncing)) {
            "Syncing…".into()
        } else {
            match st.iter().filter_map(|s| if let AcctStatus::Ok { at, .. } = s { Some(*at) } else { None }).max() {
                Some(at) => format!("Synced {}", fmt_time(at)),
                None => "Not synced yet".into(),
            }
        }
    }

    pub(super) fn handle_sync_events(&mut self, ctx: &egui::Context, t: f64) {
        while let Ok(ev) = self.sync_rx.try_recv() {
            match ev {
                SyncEvent::Done { email, connect_only: true, .. } => self.finish_add(&email, ctx, t),
                SyncEvent::Failed { email, error, connect_only: true } => {
                    if let Some(f) = self.add_form.as_mut() {
                        if f.email.trim().eq_ignore_ascii_case(&email) {
                            f.error = Some(error);
                            f.testing = false;
                        }
                    }
                }
                SyncEvent::Done { email, result, .. } => self.apply_fetched(&email, result, t),
                SyncEvent::Changed { email, mailbox, uids, change, error } => self.change_done(&email, &mailbox, uids, change, error, t),
                SyncEvent::Sent { out_id, result, .. } => self.sent_done(out_id, result, t),
                SyncEvent::DraftSaved { id, result } => self.draft_saved(id, result, t),
                SyncEvent::Source { id, result } => self.source_arrived(id, result),
                SyncEvent::Replied { result, .. } => match result {
                    Ok(()) => self.toast(t, "Answer sent to the organiser", None),
                    Err(e) => self.toast(t, format!("The answer couldn't be sent: {e}"), None),
                },
                SyncEvent::Failed { email, error, .. } => {
                    self.acct_status.insert(email, AcctStatus::Error(error));
                }
                SyncEvent::Cloud(ev) => self.cloud_event(ev, ctx, t),
            }
        }
        // Scheduled checks.
        let every = self.cfg.sync.interval_minutes;
        if self.real_mode() && every > 0 && t - self.last_auto_sync >= every as f64 * 60.0 {
            self.sync_all(ctx, t);
        }
        if self.real_mode() {
            ctx.request_repaint_after(std::time::Duration::from_secs(5));
        }
    }

    /// Write the mail of every configured account to the local cache. Called after a sync,
    /// which is also the only moment the list can have changed on the server's side.
    pub(super) fn save_cache(&self) {
        if crate::mail::test_mail_mode() {
            return;
        }
        let cap = self.cfg.sync.max_messages as usize;
        let mut by_email: std::collections::HashMap<String, Vec<crate::cache::Cached>> = Default::default();
        for (i, a) in self.cfg.accounts.iter().enumerate() {
            let mut list = cacheable(&self.msgs, i);
            // Newest first, then cut: the cache should never outgrow what sync would keep.
            list.sort_by_key(|m| std::cmp::Reverse(m.received));
            list.truncate(cap.max(50) * 2);
            by_email.insert(a.email.clone(), list.into_iter().map(crate::cache::from_msg).collect());
        }
        crate::cache::save(by_email);
    }

    fn msg_from_fetched(&mut self, ai: usize, f: Fetched, folder: Folder, server_box: Option<String>) -> Msg {
        let mut m = Msg {
            id: self.next_id,
            account: ai,
            from_name: f.from_name,
            from_addr: f.from_addr,
            to: f.to,
            subject: f.subject,
            body: f.body,
            received: f.received,
            unread: !f.seen && folder != Folder::Sent && folder != Folder::Drafts,
            starred: f.flagged,
            bulk: f.bulk,
            folder,
            bucket: Bucket::Primary,
            snoozed_until: None,
            attention: None,
            tags: vec![],
            uid: Some(f.uid),
            raw: Some(f.raw),
            server_box,
            invite: f.invite,
            found: None,
        };
        m.bucket = classify(&m, &self.memories);
        self.next_id += 1;
        m
    }

    /// Take what a sync brought back: new Inbox and Sent mail, read/star changes made on other
    /// devices, and Inbox mail archived or deleted elsewhere.
    fn apply_fetched(&mut self, email: &str, r: sync::SyncResult, t: f64) {
        let Some(ai) = self.cfg.accounts.iter().position(|a| a.email == email) else { return };
        // Read / starred elsewhere (skipped while one of our own changes is on its way).
        for (uid, seen, flagged) in r.inbox_flags {
            if self.pending_flags.contains(&(email.to_string(), "INBOX".to_string(), uid)) {
                continue;
            }
            if let Some(i) = in_inbox(&self.msgs, ai, uid) {
                self.msgs[i].unread = !seen;
                self.msgs[i].starred = flagged;
            }
        }
        // Gone from the server's Inbox: archived, moved or deleted on another device. It leaves
        // the list; if it was archived, the archive folder brings it back below.
        let pending = |u: u32| self.pending_flags.contains(&(email.to_string(), "INBOX".to_string(), u));
        let left = left_inbox(&self.msgs, ai, &r.inbox_uids, pending);
        let gone = left.len();
        let mut drop: HashSet<usize> = left.into_iter().collect();
        // Archive is the server's archive folder: what it holds, nothing else.
        if let Some(archive_box) = r.archive_box.clone() {
            drop.extend(stale_archive(&self.msgs, ai, &archive_box, &r.archive_uids, r.since));
        }
        if let Some(drafts_box) = r.drafts_box.as_deref() {
            drop.extend(stale_drafts(&self.msgs, ai, drafts_box, &r.drafts_uids));
        }
        if !drop.is_empty() {
            let mut i = 0;
            self.msgs.retain(|_| {
                let keep = !drop.contains(&i);
                i += 1;
                keep
            });
            self.forget_lists();
        }
        // New mail. An account's very first sync brings the whole window down at once, so
        // notifying then would mean one banner per message: only announce once we have
        // synced this account before.
        let announce = matches!(self.acct_status.get(email), Some(AcctStatus::Ok { .. }));
        let mut fresh: Vec<crate::notify::Fresh> = Vec::new();
        let mut new = 0;
        let mut to_spam = Vec::new();
        for f in r.inbox_new {
            if in_inbox(&self.msgs, ai, f.uid).is_some() {
                continue;
            }
            let spam = self.cfg.spam_senders.contains(&f.from_addr);
            let m = self.msg_from_fetched(ai, f, if spam { Folder::Spam } else { Folder::Inbox }, None);
            if spam {
                to_spam.push(m.id);
            } else if m.unread && (!self.cfg.notify.primary_only || m.bucket == Bucket::Primary) {
                // Not if the server's channel showed it already.
                if m.uid.map_or(true, |u| self.first_announce(email, u)) {
                    fresh.push(crate::notify::Fresh { who: m.from_name.clone(), subject: m.subject.clone(), mailbox: email.to_string(), uid: m.uid });
                }
            }
            self.msgs.push(m);
            new += 1;
        }
        if let Some(archive_box) = r.archive_box {
            for (uid, seen, flagged) in r.archive_flags {
                if let Some(m) = self.msgs.iter_mut().find(|m| m.found.is_none() && m.account == ai && m.uid == Some(uid) && m.server_box.as_deref() == Some(archive_box.as_str())) {
                    m.unread = !seen;
                    m.starred = flagged;
                }
            }
            for f in r.archive_new {
                if self.msgs.iter().any(|m| m.found.is_none() && m.account == ai && m.uid == Some(f.uid) && m.server_box.as_deref() == Some(archive_box.as_str())) {
                    continue;
                }
                let m = self.msg_from_fetched(ai, f, Folder::Archive, Some(archive_box.clone()));
                self.msgs.push(m);
            }
        }
        if let Some(drafts_box) = r.drafts_box {
            for f in r.drafts_new {
                if self.msgs.iter().any(|m| m.found.is_none() && m.account == ai && m.uid == Some(f.uid) && m.server_box.as_deref() == Some(drafts_box.as_str())) {
                    continue;
                }
                let m = self.msg_from_fetched(ai, f, Folder::Drafts, Some(drafts_box.clone()));
                self.msgs.push(m);
            }
        }
        if let Some(sent_box) = r.sent_box {
            for f in r.sent_new {
                if self.msgs.iter().any(|m| m.found.is_none() && m.account == ai && m.uid == Some(f.uid) && m.server_box.as_deref() == Some(sent_box.as_str())) {
                    continue;
                }
                let m = self.msg_from_fetched(ai, f, Folder::Sent, Some(sent_box.clone()));
                self.msgs.push(m);
            }
        }
        // Senders marked as spam: their new mail goes to the server's spam folder too.
        if !to_spam.is_empty() {
            self.server_move(&to_spam, sync::Dest::Spam);
        }
        if announce && self.cfg.notify.on && !fresh.is_empty() {
            crate::notify::announce(&fresh, self.cfg.notify.sound);
        }
        self.save_cache();
        let total = cacheable(&self.msgs, ai).len();
        self.acct_status.insert(email.to_string(), AcctStatus::Ok { at: Local::now(), total, new });
        if new > 0 {
            self.toast(t, format!("Synced {new} new messages"), None);
        } else if gone > 0 {
            self.toast(t, format!("{gone} messages left the Inbox on another device"), None);
        }
    }

    /// A change sent to the server came back.
    pub(super) fn change_done(&mut self, email: &str, mailbox: &str, uids: Vec<u32>, change: sync::Change, error: Option<String>, t: f64) {
        for u in &uids {
            self.pending_flags.remove(&(email.to_string(), mailbox.to_string(), *u));
        }
        let Some(ai) = self.cfg.accounts.iter().position(|a| a.email == email) else { return };
        // The same id in another folder is another message.
        let ours = |m: &Msg| {
            let from = m.found.as_ref().map_or("INBOX", |f| canonical_box(&f.mailbox));
            m.account == ai && from == mailbox && m.uid.map_or(false, |u| uids.contains(&u))
        };
        if let sync::Change::Move(dest) = change {
            for m in self.msgs.iter_mut() {
                if !ours(m) || !m.server_box.as_deref().map_or(false, |b| b.starts_with('→')) {
                    continue;
                }
                if error.is_none() {
                    // Now in another folder on the server, with a new id there: keep it local from here.
                    m.uid = None;
                    m.server_box = Some(dest.name().to_string());
                } else if let Some(f) = &m.found {
                    m.server_box = Some(f.mailbox.clone());
                    m.folder = f.folder();
                } else {
                    // The server refused: put it back where the server still has it.
                    m.server_box = None;
                    m.folder = Folder::Inbox;
                }
            }
        } else if error.is_some() {
            // No later sync will put right the state of mail a search found: do it here.
            for m in self.msgs.iter_mut().filter(|m| m.found.is_some() && ours(m)) {
                match change {
                    sync::Change::Seen(on) => m.unread = on,
                    sync::Change::Flagged(on) => m.starred = !on,
                    sync::Change::Move(_) => {}
                }
            }
        }
        if let Some(e) = error {
            self.toast(t, format!("Couldn't update the mail server: {e}"), None);
        }
    }

    fn start_add(&mut self, ctx: &egui::Context) {
        let Some(f) = self.add_form.as_mut() else { return };
        let email = f.email.trim().to_lowercase();
        let host = f.host.trim().to_string();
        let port: u16 = f.port.trim().parse().unwrap_or(0);
        let username = if f.username.trim().is_empty() { email.clone() } else { f.username.trim().to_string() };
        f.error = None;
        if !email.contains('@') || !email.contains('.') {
            f.error = Some("Enter a valid email address.".into());
        } else if host.is_empty() {
            f.error = Some("Enter the IMAP server, for example imap.example.com.".into());
        } else if port == 0 {
            f.error = Some("Enter the IMAP port (993 for most servers).".into());
        } else if f.password.is_empty() {
            f.error = Some("Enter the password or app password.".into());
        } else if self.cfg_pending {
            f.error = Some("Your settings are still downloading from iCloud. Try again in a moment.".into());
        } else if self.cfg.accounts.iter().any(|a| a.email == email) {
            f.error = Some(format!("{email} has already been added."));
        }
        if f.error.is_some() {
            return;
        }
        f.testing = true;
        f.email = email.clone();
        let acc = ImapAccount { email, name: f.name.trim().to_string(), host, port, username, smtp_host: f.smtp_host.trim().to_string(), smtp_port: f.smtp_port.trim().parse().unwrap_or(465), signature: String::new(), color: None, sig_fields: Default::default() };
        sync::start(acc, f.password.clone(), self.cfg.sync, true, Default::default(), Default::default(), Default::default(), Default::default(), self.sync_tx.clone(), ctx.clone());
    }

    fn cloud_event(&mut self, ev: crate::cloud::CloudEvent, ctx: &egui::Context, t: f64) {
        use crate::cloud::CloudEvent;
        match ev {
            CloudEvent::SignedIn { email, token } => {
                self.cloud_form.busy = false;
                if let Err(e) = crate::cloud::save_token(&email, &token) {
                    self.cloud_form.error = Some(e);
                    return;
                }
                self.cloud_form = CloudForm::default();
                self.cloud_token = Some(token);
                self.todo_asked = false;
                self.todo_token_saved = None;
                self.cfg.cloud_email = Some(email.clone());
                if let Err(e) = self.save_cfg() {
                    self.toast(t, format!("Not saved: {e}"), None);
                }
                self.toast(t, format!("Signed in to Lofimail as {email}"), None);
                // This Mac's mailboxes go to the account first; then the account's come back.
                let all: Vec<usize> = (0..self.cfg.accounts.len()).collect();
                self.cloud_push(&all, ctx);
                if !self.cloud_pushing {
                    crate::cloud::credentials(self.cloud_token.clone().unwrap_or_default(), self.sync_tx.clone(), ctx.clone());
                }
            }
            CloudEvent::SignInFailed(e) => {
                self.cloud_form.busy = false;
                self.cloud_form.error = Some(e);
            }
            CloudEvent::Status(list) => {
                self.cloud_status = list.into_iter().map(|(e, st, err, at)| (e.to_lowercase(), (st, err, at))).collect();
            }
            CloudEvent::Credentials(Ok(list)) => {
                sync::set_cloud_mode(true);
                let mut fresh = Vec::new();
                for c in list {
                    sync::remember_password(&c.email, &c.password);
                    if self.cfg.accounts.iter().any(|a| a.email.eq_ignore_ascii_case(&c.email)) {
                        continue;
                    }
                    if !self.real_mode() {
                        // First real account on this Mac: the sample mail goes away.
                        self.msgs.clear();
                        self.accounts.clear();
                        self.open = None;
                        self.selected = None;
                    }
                    let acc = ImapAccount { email: c.email, name: String::new(), host: c.host, port: c.port, username: c.username, smtp_host: String::new(), smtp_port: 465, signature: String::new(), color: None, sig_fields: Default::default() };
                    let i = self.cfg.accounts.len();
                    self.accounts.push(account_from_cfg(i, &acc));
                    self.cfg.accounts.push(acc);
                    fresh.push(i);
                }
                if !fresh.is_empty() {
                    if let Err(e) = self.save_cfg() {
                        self.toast(t, format!("Not saved: {e}"), None);
                    }
                    self.toast(t, format!("{} mailbox(es) added from your Lofimail account", fresh.len()), None);
                }
                let first = !self.cloud_creds_ready;
                self.cloud_creds_ready = true;
                if !first {
                    // Signed in while running: sync what was waiting for a password.
                    for ai in 0..self.cfg.accounts.len() {
                        let waiting = matches!(self.acct_status.get(&self.cfg.accounts[ai].email), None | Some(AcctStatus::NeedsPassword | AcctStatus::Never));
                        if waiting || fresh.contains(&ai) {
                            self.sync_account(ai, ctx);
                        }
                    }
                }
            }
            CloudEvent::Credentials(Err(e)) => {
                // No answer from the server: this Mac's keychain, as before signing in.
                sync::set_cloud_mode(false);
                self.cloud_creds_ready = true;
                self.toast(t, format!("Couldn't get your mailboxes from Lofimail ({e}): using this Mac's keychain"), None);
            }
            CloudEvent::Expired => {
                sync::set_cloud_mode(false);
                self.cloud_creds_ready = true;
                if let Some(email) = self.cfg.cloud_email.take() {
                    crate::cloud::delete_token(&email);
                }
                self.cloud_token = None;
                self.todo_token_saved = None;
                let _ = self.save_cfg();
                self.toast(t, "Signed out of Lofimail: sign in again", None);
            }
            CloudEvent::Categories(map) => {
                // The server holds the list: what it says replaces what this Mac had.
                self.memories = map.iter().filter_map(|(a, c)| Some((a.clone(), Bucket::from_key(c)?))).collect();
                for i in 0..self.msgs.len() {
                    if self.msgs[i].found.is_none() {
                        self.msgs[i].bucket = classify(&self.msgs[i], &self.memories);
                    }
                }
            }
            CloudEvent::CategoryFailed(addr, e) => {
                self.toast(t, format!("Couldn't tell Lofimail where {addr} goes ({e}): only this Mac knows"), None);
            }
            CloudEvent::NewMail(mails) => {
                let n = &self.cfg.notify;
                let (on, sound, primary_only) = (n.on, n.sound, n.primary_only);
                let mut items: Vec<crate::notify::Fresh> = Vec::new();
                for (mailbox, uid, who, subject, kind) in &mails {
                    // Not if this Mac's own sync showed it already.
                    if (!primary_only || kind == "people") && self.first_announce(mailbox, *uid) {
                        items.push(crate::notify::Fresh { who: who.clone(), subject: subject.clone(), mailbox: mailbox.clone(), uid: Some(*uid) });
                    }
                }
                if on && !items.is_empty() {
                    crate::notify::announce(&items, sound);
                }
                // And the mail itself, now rather than at the next sync.
                let mut boxes: Vec<usize> = mails
                    .iter()
                    .filter_map(|(mailbox, ..)| self.cfg.accounts.iter().position(|a| a.email.eq_ignore_ascii_case(mailbox)))
                    .collect();
                boxes.sort();
                boxes.dedup();
                for ai in boxes {
                    self.sync_account(ai, ctx);
                }
            }
            CloudEvent::OpenTodo { url, has_token } => {
                if !url.is_empty() && url != self.cfg.todo.opentodo_url {
                    self.cfg.todo.opentodo_url = url;
                    let _ = self.save_cfg();
                }
                self.todo_token_saved = Some(has_token);
            }
            CloudEvent::OpenTodoSaved { with_token, result } => match result {
                Ok(has) if with_token => {
                    self.todo_token.clear();
                    self.todo_token_saved = Some(has);
                    self.toast(t, "OpenTodo token saved in your Lofimail account", None);
                }
                Ok(has) => self.todo_token_saved = Some(has),
                Err(e) => self.toast(t, format!("OpenTodo settings not saved: {e}"), None),
            },
            CloudEvent::Pushed { saved, failed } => {
                self.cloud_pushing = false;
                for (email, e) in &failed {
                    self.cloud_refused.insert(email.to_lowercase(), e.clone());
                }
                for email in &saved {
                    self.cloud_refused.remove(&email.to_lowercase());
                }
                if let Some(token) = self.cloud_token.clone() {
                    if !sync::cloud_mode() {
                        // Just signed in: now take the account's mailboxes and passwords.
                        crate::cloud::credentials(token.clone(), self.sync_tx.clone(), ctx.clone());
                    }
                    crate::cloud::status(token, self.sync_tx.clone(), ctx.clone());
                }
                eprintln!("[mailchat] Lofimail server: {} mailbox(es) saved, {} failed", saved.len(), failed.len());
                for (email, e) in &failed {
                    eprintln!("[mailchat] Lofimail server refused {email}: {e}");
                }
                if let Some((email, e)) = failed.first() {
                    self.toast(t, format!("{email} not saved on the Lofimail server: {e}"), None);
                } else if !saved.is_empty() {
                    self.toast(t, format!("Saved on the Lofimail server: {}", saved.join(", ")), None);
                }
            }
        }
    }

    /// Give the Lofimail server these mailboxes (by place in the account list), with the
    /// passwords from the keychain. Nothing when signed out.
    pub(super) fn cloud_push(&mut self, which: &[usize], ctx: &egui::Context) {
        let Some(token) = self.cloud_token.clone() else { return };
        let boxes: Vec<(ImapAccount, String)> = which
            .iter()
            .filter_map(|&ai| self.cfg.accounts.get(ai))
            .filter_map(|a| sync::load_password(&a.email).ok().map(|pw| (a.clone(), pw)))
            .collect();
        if !boxes.is_empty() {
            self.cloud_pushing = true;
            crate::cloud::push_mailboxes(token, boxes, self.sync_tx.clone(), ctx.clone());
        }
    }

    /// This mailbox on the Lofimail server, in a few words, and whether something is wrong.
    /// None when signed out.
    fn cloud_line(&self, email: &str) -> Option<(String, bool)> {
        self.cloud_token.as_ref()?;
        let key = email.to_lowercase();
        Some(match (self.cloud_refused.get(&key), self.cloud_status.get(&key)) {
            (Some(e), _) => (format!("Lofimail server: not saved · {e}"), true),
            (None, Some((st, err, at))) => match st.as_str() {
                "ok" => (match at {
                    Some(at) => format!("Lofimail server: fetched {}", chrono::DateTime::from_timestamp(*at, 0).map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default()),
                    None => "Lofimail server: first fetch on its way".to_string(),
                }, false),
                "auth_failed" => (format!("Lofimail server: password refused · {}", err.clone().unwrap_or_default()), true),
                _ => (format!("Lofimail server: fetching fails · {}", err.clone().unwrap_or_default()), true),
            },
            (None, None) => ("Lofimail server: not saved yet".to_string(), true),
        })
    }

    fn cloud_card(&mut self, ui: &mut Ui, ctx: &egui::Context, t: f64) {
        let pal = self.pal();
        self.section(ui, "Lofimail account");
        let signed = self.cloud_token.is_some().then(|| self.cfg.cloud_email.clone().unwrap_or_default());
        let (mut sign_out, mut go, mut create, mut push_all) = (false, false, false, false);
        // Once per visit to the page: ask the server how the mailboxes stand.
        if let Some(token) = self.cloud_token.clone() {
            if !self.cloud_asked {
                self.cloud_asked = true;
                crate::cloud::status(token, self.sync_tx.clone(), ctx.clone());
            }
        }
        card(pal, ui, |ui| {
            if let Some(email) = &signed {
                self.row(ui, Icon::Person, email, &format!("Signed in on {}", crate::cloud::SERVER.trim_start_matches("https://")), |ui| {
                    if self.soft_button(ui, None, "Sign Out").clicked() {
                        sign_out = true;
                    }
                });
                ui.add_space(6.0);
                let busy = self.cloud_pushing;
                ui.horizontal(|ui| {
                    ui.add_space(44.0);
                    if busy {
                        ui.spinner();
                        ui.label(RichText::new("Sending your mailboxes…").size(13.0).color(pal.muted));
                    } else if self.soft_button(ui, Some(Icon::Refresh), "Send My Mailboxes to the Server").clicked() {
                        push_all = true;
                    }
                });
                return;
            }
            let creating = self.cloud_form.creating;
            // Sign in / Create account, as two halves of one control.
            let seg_w = 300.0_f32.min(ui.available_width());
            let (seg, _) = ui.allocate_exact_size(vec2(seg_w, 34.0), Sense::hover());
            ui.painter().rect_filled(seg, 17.0, pal.hover);
            for (i, label) in ["Sign in", "Create account"].into_iter().enumerate() {
                let half = Rect::from_min_size(seg.min + vec2(seg_w / 2.0 * i as f32, 0.0), vec2(seg_w / 2.0, 34.0));
                let on = creating == (i == 1);
                let r = ui.interact(half, egui::Id::new(("cloud_seg", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                if on {
                    let k = half.shrink(3.0);
                    ui.painter().add(egui::epaint::Shadow { offset: vec2(0.0, 1.0), blur: 4.0, spread: 0.0, color: Color32::from_black_alpha(25) }.as_shape(k, 14.0));
                    ui.painter().rect_filled(k, 14.0, pal.card);
                }
                ui.painter().text(half.center(), Align2::CENTER_CENTER, label, FontId::proportional(13.5), if on { pal.ink } else { pal.muted });
                if r.clicked() && !on && !self.cloud_form.busy {
                    self.cloud_form.creating = i == 1;
                    self.cloud_form.error = None;
                }
            }
            ui.add_space(14.0);
            ui.label(RichText::new(if creating {
                "Create your Lofimail account. Your mailboxes are then kept on the Lofimail server, for the iPhone app."
            } else {
                "Sign in to keep your mailboxes on the Lofimail server, for the iPhone app."
            }).size(13.0).color(pal.muted));
            ui.add_space(14.0);
            let w = 360.0_f32.min(ui.available_width());
            let busy = self.cloud_form.busy;
            let f = &mut self.cloud_form;
            // A label above, the field in a soft box with a clear border when it has the focus.
            let mut field = |ui: &mut Ui, label: &str, v: &mut String, hint: &str, secret: bool| -> Response {
                ui.label(RichText::new(label).size(12.5).color(pal.muted));
                ui.add_space(4.0);
                let id = egui::Id::new(("cloud_field", label));
                let focused = ui.memory(|m| m.has_focus(id));
                let out = egui::Frame::none()
                    .fill(pal.bg)
                    .stroke(Stroke::new(if focused { 1.5 } else { 1.0 }, if focused { pal.link } else { pal.faint }))
                    .rounding(10.0)
                    .inner_margin(egui::Margin::symmetric(12.0, 9.0))
                    .show(ui, |ui| {
                        ui.add_enabled(
                            !busy,
                            egui::TextEdit::singleline(v).id(id).frame(false).password(secret).desired_width(w - 26.0).font(FontId::proportional(14.5)).hint_text(RichText::new(hint).color(pal.muted)),
                        )
                    })
                    .inner;
                ui.add_space(12.0);
                out
            };
            field(ui, "Email", &mut f.email, "you@example.com", false);
            let pw = field(ui, "Password", &mut f.password, if creating { "10 characters or more" } else { "Your Lofimail password" }, true);
            let mut last = pw.clone();
            if creating {
                last = field(ui, "Invitation code", &mut f.invite, "The code you were given", false);
            }
            if (pw.lost_focus() || last.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter)) {
                if creating {
                    create = true;
                } else {
                    go = true;
                }
            }
            if let Some(e) = &f.error {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let red = Color32::from_rgb(0xC8, 0x3A, 0x2E);
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 7.0, red);
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, "!", FontId::proportional(11.0), Color32::WHITE);
                    ui.add(egui::Label::new(RichText::new(e).size(13.0).color(red)).wrap());
                });
                ui.add_space(12.0);
            }
            // The one action, full width, dark.
            let text = if busy { if creating { "Creating account…" } else { "Signing in…" } } else if creating { "Create Account" } else { "Sign In" };
            let fill = if busy { pal.pill.linear_multiply(0.6) } else { pal.pill };
            let r = shape_button(ui, vec2(w, 40.0), fill, pal.pill.linear_multiply(0.85), |p, r| {
                p.text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(14.5), pal.pill_ink);
                p.text(r.center() + vec2(0.5, 0.0), Align2::CENTER_CENTER, text, FontId::proportional(14.5), pal.pill_ink);
            });
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !busy {
                if creating {
                    create = true;
                } else {
                    go = true;
                }
            }
        });
        if push_all {
            let all: Vec<usize> = (0..self.cfg.accounts.len()).collect();
            self.cloud_push(&all, ctx);
        }
        if sign_out {
            sync::set_cloud_mode(false);
            self.cloud_status.clear();
            self.cloud_refused.clear();
            self.cloud_asked = false;
            if let (Some(token), Some(email)) = (self.cloud_token.take(), self.cfg.cloud_email.take()) {
                crate::cloud::sign_out(token);
                crate::cloud::delete_token(&email);
                self.todo_token_saved = None;
            }
            if let Err(e) = self.save_cfg() {
                self.toast(t, format!("Not saved: {e}"), None);
            }
            self.toast(t, "Signed out of Lofimail", None);
        }
        if (go || create) && !self.cloud_form.busy {
            let f = &mut self.cloud_form;
            f.error = None;
            if f.email.trim().is_empty() || f.password.is_empty() {
                f.error = Some("Enter your email and password".into());
            } else if create && f.invite.trim().is_empty() {
                f.error = Some("Creating an account needs the invitation code".into());
            } else {
                f.busy = true;
                let invite = create.then(|| f.invite.trim().to_string());
                crate::cloud::sign_in(f.email.trim().to_string(), f.password.clone(), invite, self.sync_tx.clone(), ctx.clone());
            }
        }
    }

    fn finish_add(&mut self, email: &str, ctx: &egui::Context, t: f64) {
        let Some(f) = self.add_form.take() else { return };
        if !f.email.eq_ignore_ascii_case(email) {
            self.add_form = Some(f);
            return;
        }
        if let Err(e) = sync::save_password(&f.email, &f.password) {
            self.add_form = Some(AddForm { error: Some(e), testing: false, ..f });
            return;
        }
        let username = if f.username.trim().is_empty() { f.email.clone() } else { f.username.trim().to_string() };
        let acc = ImapAccount { email: f.email.clone(), name: f.name.trim().to_string(), host: f.host.trim().to_string(), port: f.port.trim().parse().unwrap_or(993), username, smtp_host: f.smtp_host.trim().to_string(), smtp_port: f.smtp_port.trim().parse().unwrap_or(465), signature: String::new(), color: None, sig_fields: Default::default() };
        self.close_results();
        self.forget_views();
        if !self.real_mode() {
            // First real account: the sample mail goes away.
            self.msgs.clear();
            self.accounts.clear();
            self.open = None;
            self.selected = None;
        }
        let i = self.cfg.accounts.len();
        self.accounts.push(account_from_cfg(i, &acc));
        self.cfg.accounts.push(acc);
        if let Err(e) = self.save_cfg() {
            self.toast(t, format!("Account added, but settings couldn't be saved: {e}"), None);
        } else {
            self.toast(t, format!("{} connected", f.email), None);
        }
        self.sync_account(i, ctx);
        self.cloud_push(&[i], ctx);
    }

    fn remove_account(&mut self, ai: usize, t: f64) {
        self.close_results();
        self.forget_views();
        let acc = self.cfg.accounts.remove(ai);
        sync::delete_password(&acc.email);
        self.acct_status.remove(&acc.email);
        self.msgs.retain(|m| m.account != ai);
        for m in self.msgs.iter_mut() {
            if m.account > ai {
                m.account -= 1;
            }
        }
        self.open = None;
        self.selected = None;
        self.account_filter = None;
        let _ = self.save_cfg();
        if self.cfg.accounts.is_empty() {
            let (accounts, mut msgs) = sample_mail(Local::now());
            for m in msgs.iter_mut() {
                m.bucket = classify(m, &self.memories);
            }
            self.next_id = msgs.iter().map(|m| m.id).max().unwrap_or(0) + 1;
            self.accounts = accounts;
            self.msgs = msgs;
        } else {
            self.accounts = self.cfg.accounts.iter().enumerate().map(|(i, a)| account_from_cfg(i, a)).collect();
        }
        self.toast(t, format!("Removed {} and its mail from this Mac", acc.email), None);
    }

    // ---------------- window ----------------
    pub(super) fn settings_window(&mut self, ctx: &egui::Context, now: DateTime<Local>, t: f64) {
        if !self.settings_open {
            return;
        }
        let mut builder = egui::ViewportBuilder::default()
            .with_title("Settings")
            .with_inner_size([940.0, 680.0])
            .with_min_inner_size([760.0, 480.0]);
        #[cfg(target_os = "macos")]
        {
            builder = builder.with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false);
        }
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("settings_viewport"), builder, |ctx, class| {
            if class == egui::ViewportClass::Embedded {
                let mut open = true;
                egui::Window::new("Settings").open(&mut open).default_size([860.0, 600.0]).show(ctx, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(196.0);
                            self.settings_nav(ui);
                        });
                        ui.vertical(|ui| self.settings_page_ui(ui, ctx, now, t));
                    });
                });
                if !open {
                    self.settings_open = false;
                }
                return;
            }
            self.settings_panels(ctx, now, t);
            if ctx.input(|i| i.viewport().close_requested() || i.key_pressed(Key::Escape)) {
                self.settings_open = false;
            }
        });
    }

    /// Sidebar and page, drawn into whichever window holds the settings.
    pub(super) fn settings_panels(&mut self, ctx: &egui::Context, now: DateTime<Local>, t: f64) {
        let pal = self.pal();
        let side = if self.background.dark() { Color32::from_rgb(0x1E, 0x1E, 0x21) } else { Color32::from_rgb(0xFA, 0xFA, 0xF8) };
        egui::SidePanel::left("settings_nav")
            .exact_width(230.0)
            .resizable(false)
            .frame(egui::Frame::none().fill(side).stroke(Stroke::new(1.0, pal.faint)).inner_margin(egui::Margin { left: 12.0, right: 12.0, top: 18.0, bottom: 12.0 }))
            .show(ctx, |ui| self.settings_nav(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(pal.bg).inner_margin(egui::Margin { left: 26.0, right: 26.0, top: 0.0, bottom: 0.0 }))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.add_space(34.0);
                    // Follow the window instead of demanding 820: the page is never cut, and
                    // on a wide window the text still stops before it gets unreadable.
                    let w = ui.available_width().min(680.0);
                    ui.set_max_width(w);
                    self.settings_page_ui(ui, ctx, now, t);
                    ui.add_space(40.0);
                });
            });
        self.sig_sheet_ui(ctx, t);
    }

    fn settings_nav(&mut self, ui: &mut Ui) {
        let pal = self.pal();
        if cfg!(target_os = "macos") {
            ui.add_space(46.0);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                bold(ui, "Lofimail", 15.0, pal.ink);
                ui.label(RichText::new("Settings").size(13.0).color(pal.muted));
            });
        });
        ui.add_space(18.0);
        let group = |ui: &mut Ui, name: &str| {
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                bold(ui, name, 12.5, pal.muted);
            });
            ui.add_space(4.0);
        };
        let items_mail = [
            (SettingsPage::Accounts, Icon::Person, "Accounts"),
            (SettingsPage::Sync, Icon::Refresh, "Sync"),
            (SettingsPage::Notifications, Icon::Bell, "Notifications"),
            (SettingsPage::Memory, Icon::Card, "Memory & Preferences"),
            (SettingsPage::Blocked, Icon::Hand, "Blocked Senders"),
            (SettingsPage::Signatures, Icon::Signature, "Signatures"),
        ];
        let items_app = [(SettingsPage::License, Icon::Key, "About"), (SettingsPage::Appearance, Icon::Palette, "Appearance"), (SettingsPage::Todo, Icon::CheckCircle, "To-do")];
        group(ui, "Mail");
        for (page, icon, name) in items_mail {
            self.nav_item(ui, page, icon, name);
        }
        ui.add_space(14.0);
        group(ui, "App");
        for (page, icon, name) in items_app {
            self.nav_item(ui, page, icon, name);
        }
    }

    fn nav_item(&mut self, ui: &mut Ui, page: SettingsPage, icon: Icon, name: &str) {
        let pal = self.pal();
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
        let sel = self.settings_page == page;
        if sel {
            ui.painter().rect_filled(r, 10.0, if self.background.dark() { pal.faint } else { Color32::from_rgb(0xEE, 0xED, 0xE9) });
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 10.0, pal.hover);
        }
        icons::draw(ui.painter(), Rect::from_center_size(r.left_center() + vec2(20.0, 0.0), Vec2::splat(18.0)), icon, pal.ink);
        ui.painter().text(r.left_center() + vec2(44.0, 0.0), Align2::LEFT_CENTER, name, FontId::proportional(14.5), pal.ink);
        if resp.clicked() {
            self.settings_page = page;
        }
        ui.add_space(2.0);
    }

    fn settings_page_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, now: DateTime<Local>, t: f64) {
        match self.settings_page {
            SettingsPage::Accounts => self.page_accounts(ui, ctx, t),
            SettingsPage::Sync => self.page_sync(ui, ctx, t),
            SettingsPage::Notifications => self.page_notifications(ui, t),
            SettingsPage::Memory => self.page_memory(ui, t),
            SettingsPage::Blocked => self.page_blocked(ui, t),
            SettingsPage::Signatures => self.page_signatures(ui, t),
            SettingsPage::License => self.page_license(ui, ctx, now),
            SettingsPage::Appearance => self.page_appearance(ui, t),
            SettingsPage::Todo => self.page_todo(ui, t),
        }
    }

    // ---------------- building blocks ----------------
    fn page_header(&self, ui: &mut Ui, icon: Icon, title: &str, sub: &str) {
        let pal = self.pal();
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
            icons::draw(ui.painter(), r.shrink(3.0), icon, pal.muted);
            ui.add_space(4.0);
            bold(ui, title, 28.0, pal.ink);
        });
        ui.add_space(4.0);
        ui.label(RichText::new(sub).size(14.5).color(pal.muted));
        ui.add_space(14.0);
    }

    fn section(&self, ui: &mut Ui, title: &str) {
        let pal = self.pal();
        ui.add_space(20.0);
        bold(ui, &title.to_uppercase(), 13.0, pal.muted);
        ui.add_space(8.0);
    }

    /// One settings row: icon tile, title and description on the left, a control on the right.
    fn row(&self, ui: &mut Ui, icon: Icon, title: &str, desc: &str, control: impl FnOnce(&mut Ui)) {
        let pal = self.pal();
        // Rows after the first in a card are parted by a hairline, from the text to the edge.
        if ui.cursor().top() > ui.min_rect().top() + 1.0 {
            ui.add_space(6.0);
            let y = ui.cursor().top();
            let x0 = ui.min_rect().left() + 44.0;
            ui.painter().hline(x0..=ui.max_rect().right() + 20.0, y, Stroke::new(1.0, pal.faint));
            ui.add_space(8.0);
        } else {
            ui.add_space(2.0);
        }
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
            ui.painter().rect_filled(r, 9.0, pal.chip_bg);
            icons::draw(ui.painter(), r.shrink(9.0), icon, pal.chip_ink);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.set_max_width((ui.available_width() - 190.0).max(170.0));
                ui.label(RichText::new(title).size(15.0).color(pal.ink));
                if !desc.is_empty() {
                    ui.label(RichText::new(desc).size(13.0).color(pal.muted));
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
        });
    }

    pub(super) fn soft_button(&self, ui: &mut Ui, icon: Option<Icon>, text: &str) -> Response {
        let pal = self.pal();
        let g = ui.fonts(|f| f.layout_no_wrap(text.to_string(), FontId::proportional(13.5), pal.ink));
        let w = g.size().x + if icon.is_some() { 44.0 } else { 26.0 };
        shape_button(ui, vec2(w, 30.0), pal.faint, pal.faint.linear_multiply(0.85), |p, r| {
            let mut x = r.left() + 13.0;
            if let Some(i) = icon {
                icons::draw(p, Rect::from_center_size(pos2(x + 6.0, r.center().y), Vec2::splat(11.0)), i, pal.ink);
                x += 18.0;
            }
            p.galley(pos2(x, r.center().y - g.size().y / 2.0), g, pal.ink);
        })
    }

    // ---------------- pages ----------------
    fn page_accounts(&mut self, ui: &mut Ui, ctx: &egui::Context, t: f64) {
        let pal = self.pal();
        self.page_header(ui, Icon::Person, "Accounts", "Connect mailboxes, review their status, and manage accounts saved on this Mac.");

        // Account status card
        let n = self.cfg.accounts.len();
        let errors = self.cfg.accounts.iter().filter(|a| matches!(self.acct_status.get(&a.email), Some(AcctStatus::Error(_) | AcctStatus::NeedsPassword))).count();
        let (mark, line) = if n == 0 {
            (pal.muted, "No mail account yet. Sample mail is shown until you add one.".to_string())
        } else if errors > 0 {
            (Color32::from_rgb(0xC8, 0x3A, 0x2E), format!("{n} accounts connected · {errors} need attention. Sync settings apply to all accounts."))
        } else {
            (pal.green, format!("{n} account{} connected. Sync settings apply to all accounts.", if n == 1 { "" } else { "s" }))
        };
        let mut open_form = false;
        let tint = if self.background.dark() { Color32::from_rgb(0x24, 0x24, 0x28) } else { Color32::from_rgb(0xEF, 0xEE, 0xEA) };
        egui::Frame::none().fill(tint).stroke(Stroke::new(1.0, pal.faint)).rounding(20.0).inner_margin(egui::Margin::symmetric(20.0, 18.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 9.0, mark);
                ui.painter().line_segment([r.center() + vec2(-4.0, 0.0), r.center() + vec2(-1.0, 3.0)], Stroke::new(1.6, Color32::WHITE));
                ui.painter().line_segment([r.center() + vec2(-1.0, 3.0), r.center() + vec2(4.5, -3.0)], Stroke::new(1.6, Color32::WHITE));
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    bold(ui, "Account status", 14.5, pal.ink);
                    ui.label(RichText::new(line).size(13.5).color(pal.muted));
                    ui.add_space(4.0);
                    if self.add_form.is_none() && self.soft_button(ui, Some(Icon::Plus), "Add Account").clicked() {
                        open_form = true;
                    }
                });
            });
        });
        if open_form {
            self.add_form = Some(AddForm { port: "993".into(), ..Default::default() });
        }

        if self.add_form.is_some() {
            self.section(ui, "Add mail account");
            self.add_form_ui(ui, ctx);
        }

        self.section(ui, "Mail accounts");
        if self.cfg.accounts.is_empty() {
            card(pal, ui, |ui| {
                ui.label(RichText::new("Sample mailboxes (Personal and Work) are shown. They go away when you add a real account.").size(13.5).color(pal.muted));
            });
            // A new Mac: signing in to Lofimail brings the mailboxes back.
            self.cloud_card(ui, ctx, t);
            return;
        }
        let mut sync_one: Option<usize> = None;
        let mut remove: Option<usize> = None;
        let mut save_pw: Option<usize> = None;
        let mut save_smtp: Option<usize> = None;
        let mut cancel_smtp = false;
        let mut save_color = false;
        for ai in 0..self.cfg.accounts.len() {
            let acc = self.cfg.accounts[ai].clone();
            let color = self.accounts.get(ai).map(|a| a.color).unwrap_or(pal.blue);
            let status = self.acct_status.get(&acc.email).cloned().unwrap_or(AcctStatus::Never);
            let confirming = self.confirm_remove.as_deref() == Some(acc.email.as_str());
            card(pal, ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 16.0, color);
                    let initial: String = acc.email.chars().next().unwrap_or('?').to_uppercase().collect();
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, initial, FontId::proportional(15.0), Color32::WHITE);
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        bold(ui, &acc.email, 15.0, pal.ink);
                        let who = if acc.name.is_empty() { String::new() } else { format!("{} · ", acc.name) };
                        ui.label(RichText::new(format!("{who}IMAP {}:{} · {}", acc.host, acc.port, acc.username)).size(12.5).color(pal.muted));
                        let (sh, sp) = sync::smtp_for(&acc);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("Sending: SMTP {sh}:{sp} ({})", if sp == 465 { "SSL/TLS" } else { "STARTTLS" })).size(12.5).color(pal.muted));
                            if self.smtp_edit.as_ref().map_or(true, |e| e.0 != acc.email) && ui.add(egui::Label::new(RichText::new("Change").size(12.5).color(pal.blue)).sense(Sense::click())).clicked() {
                                self.smtp_edit = Some((acc.email.clone(), sh.clone(), sp.to_string()));
                            }
                        });
                        let (txt, col) = match &status {
                            AcctStatus::Never => ("Not synced yet".to_string(), pal.muted),
                            AcctStatus::Syncing => ("Syncing…".to_string(), Color32::from_rgb(0xC0, 0x80, 0x20)),
                            AcctStatus::Ok { at, total, new } => (format!("Synced {} · {total} messages · {new} new", fmt_time(*at)), pal.green),
                            AcctStatus::Error(e) => (e.clone(), Color32::from_rgb(0xC8, 0x3A, 0x2E)),
                            AcctStatus::NeedsPassword => ("Password missing on this Mac · enter it below to sync".to_string(), Color32::from_rgb(0xC8, 0x3A, 0x2E)),
                        };
                        ui.label(RichText::new(txt).size(12.5).color(col));
                        // Signed in to Lofimail: how this mailbox stands on the Lofimail server.
                        if let Some((line, bad)) = self.cloud_line(&acc.email) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let c = if bad { Color32::from_rgb(0xC8, 0x3A, 0x2E) } else { pal.muted };
                                let (r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                ui.painter().circle_filled(r.center(), 3.5, if bad { c } else { pal.green });
                                ui.add(egui::Label::new(RichText::new(line).size(12.5).color(c)).wrap());
                            });
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if confirming {
                            let r = shape_button(ui, vec2(84.0, 30.0), Color32::from_rgb(0xC8, 0x3A, 0x2E), Color32::from_rgb(0xB0, 0x30, 0x26), |p, r| {
                                p.text(r.center(), Align2::CENTER_CENTER, "Remove", FontId::proportional(13.5), Color32::WHITE);
                            });
                            if r.clicked() {
                                remove = Some(ai);
                            }
                            if self.soft_button(ui, None, "Cancel").clicked() {
                                self.confirm_remove = None;
                            }
                        } else {
                            if self.soft_button(ui, None, "Remove").clicked() {
                                self.confirm_remove = Some(acc.email.clone());
                            }
                            let busy = matches!(status, AcctStatus::Syncing);
                            if !busy && self.soft_button(ui, Some(Icon::Refresh), "Sync now").clicked() {
                                sync_one = Some(ai);
                            }
                        }
                    });
                });
                // Colour: the soft band on the left of this account's mail in the list.
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(44.0);
                    ui.label(RichText::new("Colour").size(12.5).color(pal.muted));
                    ui.add_space(6.0);
                    let current = acc.color.unwrap_or(ai) % ACCOUNT_COLORS.len();
                    for (ci, &c) in ACCOUNT_COLORS.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        ui.painter().circle_filled(r.center(), 9.0, c);
                        if ci == current {
                            ui.painter().circle_stroke(r.center(), 12.0, Stroke::new(2.0, pal.ink));
                        }
                        if resp.clicked() && ci != current {
                            self.cfg.accounts[ai].color = Some(ci);
                            if let Some(a) = self.accounts.get_mut(ai) {
                                a.color = c;
                            }
                            save_color = true;
                        }
                    }
                });
                if confirming {
                    ui.add_space(6.0);
                    ui.label(RichText::new("This removes the account from Lofimail on all your Macs (the settings are shared through iCloud), and its password and mail from this Mac. Nothing is deleted on the server.").size(12.5).color(pal.muted));
                }
                if let Some((email, host, port)) = self.smtp_edit.as_mut().filter(|e| e.0 == acc.email) {
                    let _ = email;
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add_space(44.0);
                        ui.label(RichText::new("SMTP server").size(12.5).color(pal.muted));
                        ui.add(egui::TextEdit::singleline(host).desired_width(200.0));
                        ui.label(RichText::new("Port").size(12.5).color(pal.muted));
                        ui.add(egui::TextEdit::singleline(port).desired_width(48.0));
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(44.0);
                        if ui.button("Save").clicked() {
                            save_smtp = Some(ai);
                        }
                        if ui.button("Cancel").clicked() {
                            cancel_smtp = true;
                        }
                        ui.label(RichText::new("465 = SSL/TLS, 587 = STARTTLS").size(12.0).color(pal.muted));
                    });
                }
                if matches!(status, AcctStatus::NeedsPassword) {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_space(44.0);
                        let input = self.pw_inputs.entry(acc.email.clone()).or_default();
                        let te = ui.add(egui::TextEdit::singleline(input).password(true).hint_text(RichText::new("Password or app password").color(pal.muted)).desired_width(240.0));
                        let enter = te.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        if (self.soft_button(ui, None, "Save password").clicked() || enter) && !self.pw_inputs.get(&acc.email).map_or(true, |p| p.is_empty()) {
                            save_pw = Some(ai);
                        }
                    });
                }
            });
            ui.add_space(10.0);
        }
        if cancel_smtp {
            self.smtp_edit = None;
        }
        if save_color {
            if let Err(e) = self.save_cfg() {
                self.toast(t, format!("Colour not saved: {e}"), None);
            }
        }
        if let (Some(ai), Some((_, host, port))) = (save_smtp, self.smtp_edit.take()) {
            if let Some(a) = self.cfg.accounts.get_mut(ai) {
                a.smtp_host = host.trim().to_string();
                a.smtp_port = port.trim().parse().unwrap_or(465);
            }
            match self.save_cfg() {
                Ok(()) => self.toast(t, "Outgoing server saved", None),
                Err(e) => self.toast(t, format!("Not saved: {e}"), None),
            }
        }
        if let Some(ai) = save_pw {
            let email = self.cfg.accounts[ai].email.clone();
            let pw = self.pw_inputs.remove(&email).unwrap_or_default();
            match sync::save_password(&email, &pw) {
                Ok(()) => {
                    self.acct_status.insert(email, AcctStatus::Never);
                    sync_one = Some(ai);
                    self.cloud_push(&[ai], ctx);
                }
                Err(e) => {
                    self.acct_status.insert(email, AcctStatus::Error(e));
                }
            }
        }
        self.cloud_card(ui, ctx, t);
        if let Some(ai) = sync_one {
            self.sync_account(ai, ctx);
        }
        if let Some(ai) = remove {
            self.confirm_remove = None;
            self.remove_account(ai, t);
        }
    }

    fn add_form_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let pal = self.pal();
        let mut connect = false;
        let mut cancel = false;
        let Some(f) = self.add_form.as_mut() else { return };
        egui::Frame::none().fill(pal.card).stroke(Stroke::new(1.0, pal.faint)).rounding(18.0).inner_margin(egui::Margin::symmetric(20.0, 16.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Provider presets: one click fills the server and port.
            ui.label(RichText::new("Provider").size(13.5).color(pal.muted));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                let known = sync::PROVIDERS.iter().any(|(_, h, _)| *h == f.host);
                let mut chips: Vec<(&str, Option<(&str, u16)>)> = sync::PROVIDERS.iter().map(|(n, h, p)| (*n, Some((*h, *p)))).collect();
                chips.push(("Other IMAP", None));
                for (name, preset) in chips {
                    let sel = match preset {
                        Some((h, _)) => f.host == h,
                        None => !known && (f.host_touched || !f.host.is_empty()),
                    };
                    let g = ui.fonts(|fo| fo.layout_no_wrap(name.to_string(), FontId::proportional(13.5), if sel { pal.pill_ink } else { pal.ink }));
                    let r = shape_button(ui, vec2(g.size().x + 26.0, 30.0), if sel { pal.pill } else { pal.chip_bg }, if sel { pal.pill } else { pal.faint }, |p, r| {
                        p.galley(r.center() - g.size() / 2.0, g, if sel { pal.pill_ink } else { pal.ink });
                    });
                    if r.clicked() {
                        match preset {
                            Some((h, port)) => {
                                f.host = h.to_string();
                                f.port = port.to_string();
                                f.host_touched = true;
                                if let Some((sh, sp)) = sync::smtp_preset(h) {
                                    f.smtp_host = sh.to_string();
                                    f.smtp_port = sp.to_string();
                                }
                            }
                            None => {
                                f.host.clear();
                                f.port = "993".into();
                                f.smtp_host.clear();
                                f.smtp_port = "465".into();
                                f.host_touched = true;
                            }
                        }
                    }
                }
            });
            ui.add_space(12.0);
            egui::Grid::new("add_account_grid").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                let label = |ui: &mut Ui, s: &str| {
                    ui.label(RichText::new(s).size(13.5).color(pal.muted));
                };
                label(ui, "Email");
                let r = ui.add(egui::TextEdit::singleline(&mut f.email).hint_text(RichText::new("you@example.com").color(pal.muted)).desired_width(320.0));
                if r.changed() && !f.host_touched {
                    f.host = sync::guess_server(&f.email).unwrap_or("").to_string();
                    if let Some((sh, sp)) = sync::smtp_preset(&f.host) {
                        f.smtp_host = sh.to_string();
                        f.smtp_port = sp.to_string();
                    }
                }
                ui.end_row();
                label(ui, "Name");
                ui.add(egui::TextEdit::singleline(&mut f.name).hint_text(RichText::new("Optional, shown in the mailbox menu").color(pal.muted)).desired_width(320.0));
                ui.end_row();
                label(ui, "IMAP server");
                ui.horizontal(|ui| {
                    if ui.add(egui::TextEdit::singleline(&mut f.host).hint_text(RichText::new("imap.example.com").color(pal.muted)).desired_width(232.0)).changed() {
                        f.host_touched = true;
                    }
                    ui.label(RichText::new("Port").size(13.5).color(pal.muted));
                    ui.add(egui::TextEdit::singleline(&mut f.port).desired_width(48.0));
                });
                ui.end_row();
                label(ui, "SMTP server");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut f.smtp_host).hint_text(RichText::new("smtp.example.com").color(pal.muted)).desired_width(232.0));
                    ui.label(RichText::new("Port").size(13.5).color(pal.muted));
                    ui.add(egui::TextEdit::singleline(&mut f.smtp_port).hint_text(RichText::new("465").color(pal.muted)).desired_width(48.0));
                });
                ui.end_row();
                label(ui, "Username");
                ui.add(egui::TextEdit::singleline(&mut f.username).hint_text(RichText::new("Same as the email if empty").color(pal.muted)).desired_width(320.0));
                ui.end_row();
                label(ui, "Password");
                ui.add(egui::TextEdit::singleline(&mut f.password).password(true).hint_text(RichText::new("Password or app password").color(pal.muted)).desired_width(320.0));
                ui.end_row();
            });
            ui.add_space(8.0);
            if f.host == "imap.gmail.com" {
                ui.label(RichText::new("Gmail: turn on 2-Step Verification, then create an app password in your Google Account (Security → App passwords) and paste it here.").size(12.5).color(pal.muted));
            } else if f.host == "mail.infomaniak.com" {
                ui.label(RichText::new("Infomaniak: username is the full email address; password is the one set for this mail address, not your Infomaniak account login.").size(12.5).color(pal.muted));
            } else if f.host == "imap.mail.me.com" {
                ui.label(RichText::new("iCloud: create an app-specific password at account.apple.com (Sign-In and Security) and paste it here.").size(12.5).color(pal.muted));
            } else if f.host == "outlook.office365.com" {
                ui.label(RichText::new("Outlook: Microsoft often refuses plain password sign-in for IMAP, so this may not connect.").size(12.5).color(pal.muted));
            } else if f.host == "imap.mail.yahoo.com" {
                ui.label(RichText::new("Yahoo: generate an app password in Account Security and paste it here.").size(12.5).color(pal.muted));
            } else if f.host == "imap.fastmail.com" {
                ui.label(RichText::new("Fastmail: create an app password (Settings → Privacy & Security) with IMAP access and paste it here.").size(12.5).color(pal.muted));
            } else {
                ui.label(RichText::new("Uses IMAP over TLS. The password is kept in the system keychain, never in a file.").size(12.5).color(pal.muted));
            }
            if let Some(e) = &f.error {
                ui.add_space(4.0);
                ui.label(RichText::new(e).size(13.0).color(Color32::from_rgb(0xC8, 0x3A, 0x2E)));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if f.testing {
                    ui.spinner();
                    ui.label(RichText::new("Signing in…").size(13.5).color(pal.muted));
                } else {
                    let r = shape_button(ui, vec2(96.0, 32.0), pal.pill, pal.pill.linear_multiply(0.85), |p, r| {
                        p.text(r.center(), Align2::CENTER_CENTER, "Connect", FontId::proportional(14.0), pal.pill_ink);
                    });
                    connect = r.clicked();
                    let c = shape_button(ui, vec2(84.0, 32.0), pal.chip_bg, pal.faint, |p, r| {
                        p.text(r.center(), Align2::CENTER_CENTER, "Cancel", FontId::proportional(14.0), pal.ink);
                    });
                    cancel = c.clicked();
                }
            });
        });
        if cancel {
            self.add_form = None;
        } else if connect {
            self.start_add(ctx);
        }
    }

    fn page_signatures(&mut self, ui: &mut Ui, _t: f64) {
        let pal = self.pal();
        self.page_header(ui, Icon::Signature, "Signatures", "One signature per account, added under every mail you send from it.");
        self.section(ui, "Account signatures");
        if self.cfg.accounts.is_empty() {
            card(pal, ui, |ui| {
                ui.label(RichText::new("Add a mail account first (Settings → Accounts).").size(13.5).color(pal.muted));
            });
            return;
        }
        let mut edit = None;
        card(pal, ui, |ui| {
            for ai in 0..self.cfg.accounts.len() {
                let email = self.cfg.accounts[ai].email.clone();
                self.row(ui, Icon::Mail, &email, "", |ui| {
                    if self.soft_button(ui, None, "Edit").clicked() {
                        edit = Some(ai);
                    }
                });
            }
        });
        ui.add_space(6.0);
        ui.label(RichText::new("Edit opens the editor: pick a style, fill in the fields, and see the mail as it will be sent.").size(12.5).color(pal.muted));
        if let Some(ai) = edit {
            let acc = &self.cfg.accounts[ai];
            let mut fields = acc.sig_fields.clone();
            if fields.style.is_empty() {
                fields.style = if acc.signature.trim().is_empty() { "simple".into() } else { "custom".into() };
                if fields.name.is_empty() && !acc.name.contains('@') {
                    fields.name = acc.name.clone();
                }
            }
            self.sig_sheet = Some(SigSheet { ai, fields, before: acc.signature.clone() });
        }
    }

    /// The signature written by hand: bold (⌘B) and links (⌘K) on the selected words.
    fn sig_free_editor(&mut self, ui: &mut Ui, ai: usize, t: f64) {
        let pal = self.pal();
        let width = ui.available_width();
        let sig_id = egui::Id::new(("signature", ai));
        let link_id = egui::Id::new(("signature_link", ai));
        // You edit the signature as it looks; it is kept as HTML (bold, links).
        let stored = self.cfg.accounts[ai].signature.clone();
        let mut doc = match self.sig_docs.get(&ai) {
            Some(d) if crate::sigedit::to_html(d) == stored => d.clone(),
            _ => crate::sigedit::parse(&stored),
        };
        let mut action = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Signature").size(12.5).color(pal.muted));
            ui.add_space(8.0);
            if ui.small_button(RichText::new("B").strong()).on_hover_text("Bold (⌘B)").clicked() {
                action = Some(SigEdit::Bold);
            }
            if ui.small_button("Link").on_hover_text("Link (⌘K): select the words first").clicked() {
                action = Some(SigEdit::Link);
            }
        });
        let old = doc.text.clone();
        let (ink, link_c) = (pal.ink, pal.link);
        let dot = 1.0 / ui.ctx().pixels_per_point();
        let shift = (14.5 * 0.03 / dot).round().max(1.0) * dot;
        let look = doc.clone();
        let mut layouter = |ui: &Ui, text: &str, wrap: f32| {
            let j = crate::sigedit::job(text, &look, wrap, 14.5, ink, link_c, shift, false);
            ui.fonts(|f| f.layout_job(j))
        };
        let out = egui::TextEdit::multiline(&mut doc.text)
            .id(sig_id)
            .desired_rows(5)
            .desired_width(width)
            .hint_text("Added under every mail you send from this account")
            .layouter(&mut layouter)
            .show(ui);
        if doc.text != old {
            crate::sigedit::follow_edit(&mut doc, &old);
        }
        // The typeface has no bold: bold letters are drawn a second time, a hair to the right.
        if !doc.bold.is_empty() {
            let j = crate::sigedit::job(&doc.text, &doc, out.galley.job.wrap.max_width, 14.5, ink, link_c, shift, true);
            let g = ui.fonts(|f| f.layout_job(j));
            ui.painter_at(out.response.rect).galley(out.galley_pos + vec2(shift, 0.0), g, ink);
        }
        if out.response.has_focus() {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::B)) {
                action = Some(SigEdit::Bold);
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K)) {
                action = Some(SigEdit::Link);
            }
        }
        let sel = out.cursor_range.map(|r| r.as_sorted_char_range()).or_else(|| {
            egui::text_edit::TextEditState::load(ui.ctx(), sig_id).and_then(|st| st.cursor.char_range()).map(|r| {
                let (a, b) = (r.primary.index, r.secondary.index);
                a.min(b)..a.max(b)
            })
        });
        let mut focus_link = false;
        if let (Some(kind), Some(r)) = (action, sel.clone()) {
            match kind {
                SigEdit::Bold => crate::sigedit::toggle_bold(&mut doc, r.start, r.end),
                SigEdit::Link => {
                    if r.start < r.end {
                        crate::sigedit::add_link(&mut doc, r.start, r.end);
                        focus_link = true;
                    } else {
                        self.toast(t, "Select the words to link first", None);
                    }
                }
            }
            let _ = ();
        }
        if out.response.lost_focus() {
            let _ = ();
        }
        // The caret in a link: its address, to change or take off.
        if let Some(li) = sel.and_then(|r| crate::sigedit::link_at(&doc, r.start, r.end)) {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Link to").size(12.5).color(pal.muted));
                let f = ui.add(egui::TextEdit::singleline(&mut doc.links[li].2).id(link_id).desired_width((width - 130.0).max(120.0)));
                if focus_link {
                    f.request_focus();
                }
                if f.lost_focus() {
                    let _ = ();
                }
                if ui.small_button("Remove link").clicked() {
                    doc.links.remove(li);
                    let _ = ();
                }
            });
        }
        let html = crate::sigedit::to_html(&doc);
        if html != stored {
            self.cfg.accounts[ai].signature = html;
        }
        self.sig_docs.insert(ai, doc);
    }

    /// The signature editor, over the Settings page: a style, its fields, and the mail as sent.
    pub(super) fn sig_sheet_ui(&mut self, ctx: &egui::Context, t: f64) {
        let Some(sheet) = self.sig_sheet.as_ref() else { return };
        let ai = sheet.ai;
        if ai >= self.cfg.accounts.len() {
            self.sig_sheet = None;
            return;
        }
        let pal = self.pal();
        let email = self.cfg.accounts[ai].email.clone();
        let screen = ctx.screen_rect();
        // The dimmed page behind; a click on it does nothing.
        egui::Area::new(egui::Id::new("sig_scrim")).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(60));
        });
        let size = vec2((screen.width() - 60.0).min(940.0), (screen.height() - 60.0).min(600.0));
        let (mut cancel, mut save, mut none) = (false, false, false);
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            cancel = true;
        }
        egui::Area::new(egui::Id::new("sig_sheet")).order(egui::Order::Foreground).fixed_pos(screen.center() - size / 2.0).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().add(egui::epaint::Shadow { offset: vec2(0.0, 18.0), blur: 50.0, spread: 0.0, color: Color32::from_black_alpha(60) }.as_shape(rect, 24.0));
            ui.painter().rect_filled(rect, 24.0, pal.bg);
            let line = Stroke::new(1.0, pal.faint);
            // Header
            let head = Rect::from_min_size(rect.min, vec2(size.x, 76.0));
            let mut hu = ui.child_ui(head.shrink2(vec2(28.0, 16.0)), egui::Layout::top_down(egui::Align::Min), None);
            bold(&mut hu, "Edit signature", 22.0, pal.ink);
            hu.label(RichText::new(&email).size(13.0).color(pal.muted));
            let x = Rect::from_center_size(pos2(head.right() - 36.0, head.center().y), Vec2::splat(30.0));
            let xr = ui.interact(x, egui::Id::new("sig_close"), Sense::click());
            if xr.hovered() {
                ui.painter().circle_filled(x.center(), 15.0, pal.hover);
            }
            icons::draw(ui.painter(), x.shrink(9.0), Icon::Close, pal.ink);
            if xr.clicked() {
                cancel = true;
            }
            ui.painter().hline(rect.x_range(), head.bottom(), line);
            // Footer
            let foot = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 64.0), rect.max);
            ui.painter().hline(rect.x_range(), foot.top(), line);
            // Body: the style and fields on the left, the mail as sent on the right.
            let body = Rect::from_min_max(pos2(rect.left(), head.bottom()), pos2(rect.right(), foot.top()));
            let split = body.left() + body.width() * 0.54;
            ui.painter().rect_filled(Rect::from_min_max(pos2(split, body.top()), body.max), 0.0, pal.hover);
            ui.painter().vline(split, body.y_range(), line);
            let left = Rect::from_min_max(body.min, pos2(split, body.bottom())).shrink2(vec2(28.0, 20.0));
            let mut lu = ui.child_ui(left, egui::Layout::top_down(egui::Align::Min), None);
            egui::ScrollArea::vertical().id_salt("sig_left").auto_shrink([false, false]).show(&mut lu, |ui| {
                ui.label(RichText::new("Style").size(12.5).color(pal.muted));
                ui.add_space(6.0);
                let styles = [("simple", "Simple", "Name and website"), ("pro", "Business", "Name, role, company, phone"), ("creator", "Creator", "Name, role, links"), ("custom", "Custom", "Write it yourself")];
                let w = (ui.available_width() - 30.0) / 4.0;
                let cur = self.sig_sheet.as_ref().map(|s| s.fields.style.clone()).unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for (key, name, desc) in styles {
                        let (r, resp) = ui.allocate_exact_size(vec2(w, 92.0), Sense::click());
                        let on = cur == key;
                        ui.painter().rect_filled(r, 14.0, if on { pal.hover } else { pal.card });
                        if on {
                            ui.painter().rect_stroke(r.shrink(0.75), 14.0, Stroke::new(1.5, pal.ink));
                        } else if resp.hovered() {
                            ui.painter().rect_stroke(r.shrink(0.5), 14.0, Stroke::new(1.0, pal.faint));
                        }
                        let mut cu = ui.child_ui(r.shrink(12.0), egui::Layout::top_down(egui::Align::Min), None);
                        bold(&mut cu, name, 13.5, pal.ink);
                        cu.add(egui::Label::new(RichText::new(desc).size(11.5).color(pal.muted)).wrap());
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            if let Some(s) = self.sig_sheet.as_mut() {
                                s.fields.style = key.to_string();
                            }
                        }
                    }
                });
                ui.add_space(16.0);
                if cur == "custom" {
                    ui.label(RichText::new("Your text · select words, then ⌘B for bold or ⌘K for a link").size(12.5).color(pal.muted));
                    ui.add_space(6.0);
                    self.sig_free_editor(ui, ai, t);
                } else {
                    ui.label(RichText::new("Details").size(12.5).color(pal.muted));
                    ui.add_space(6.0);
                    let Some(s) = self.sig_sheet.as_mut() else { return };
                    let f = &mut s.fields;
                    let col = (ui.available_width() - 10.0) / 2.0;
                    let mut field = |ui: &mut Ui, v: &mut String, hint: &str| {
                        egui::Frame::none().fill(pal.card).stroke(Stroke::new(1.0, pal.faint)).rounding(10.0).inner_margin(egui::Margin::symmetric(10.0, 7.0)).show(ui, |ui| {
                            ui.add(egui::TextEdit::singleline(v).frame(false).desired_width(col - 22.0).font(FontId::proportional(14.5)).hint_text(RichText::new(hint).color(pal.muted)));
                        });
                    };
                    let sync::SigFields { name, role, company, website, phone, social, .. } = f;
                    for (a, ah, b, bh) in [(name, "Name", role, "Role"), (company, "Company", website, "Website"), (phone, "Phone", social, "Social profile link")] {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            field(ui, a, ah);
                            field(ui, b, bh);
                        });
                        ui.add_space(4.0);
                    }
                }
            });
            // The signature the style makes, kept up to date as the fields change.
            if let Some(s) = self.sig_sheet.as_ref() {
                if s.fields.style != "custom" {
                    let html = crate::sigedit::from_fields(&s.fields);
                    if self.cfg.accounts[ai].signature != html {
                        self.cfg.accounts[ai].signature = html;
                    }
                }
            }
            // Right: the mail as it will be sent.
            let right = Rect::from_min_max(pos2(split, body.top()), body.max).shrink2(vec2(28.0, 20.0));
            let mut ru = ui.child_ui(right, egui::Layout::top_down(egui::Align::Min), None);
            ru.label(RichText::new("As sent").size(12.5).color(pal.muted));
            ru.add_space(6.0);
            egui::Frame::none().fill(pal.card).rounding(16.0).inner_margin(egui::Margin::symmetric(20.0, 18.0)).show(&mut ru, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("To").size(12.0).color(pal.muted));
                ui.label(RichText::new("someone@example.com").size(14.0).color(pal.link));
                ui.add_space(10.0);
                ui.label(RichText::new("Hi Camille,\nThanks for yesterday, I'll send the files tonight.").size(14.0).color(pal.ink));
                ui.add_space(12.0);
                let y = ui.cursor().top();
                ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, pal.faint));
                ui.add_space(12.0);
                let sig = self.cfg.accounts[ai].signature.clone();
                if sig.trim().is_empty() {
                    ui.label(RichText::new("No signature").size(13.5).color(pal.muted));
                } else {
                    crate::sigedit::show(ui, &sig, 14.0, pal.ink, pal.link);
                }
            });
            // Footer buttons.
            let mut fu = ui.child_ui(foot.shrink2(vec2(28.0, 14.0)), egui::Layout::left_to_right(egui::Align::Center), None);
            if fu.add(egui::Label::new(RichText::new("Cancel").size(14.5).color(pal.ink)).sense(Sense::click())).clicked() {
                cancel = true;
            }
            fu.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let r = shape_button(ui, vec2(78.0, 34.0), pal.pill, pal.pill.linear_multiply(0.85), |p, r| {
                    p.text(r.center(), Align2::CENTER_CENTER, "Save", FontId::proportional(14.5), pal.pill_ink);
                    p.text(r.center() + vec2(0.5, 0.0), Align2::CENTER_CENTER, "Save", FontId::proportional(14.5), pal.pill_ink);
                });
                if r.clicked() {
                    save = true;
                }
                if self.soft_button(ui, None, "No signature").clicked() {
                    none = true;
                }
            });
        });
        if cancel {
            if let Some(s) = self.sig_sheet.take() {
                self.cfg.accounts[ai].signature = s.before;
                self.sig_docs.remove(&ai);
            }
        } else if save || none {
            if let Some(s) = self.sig_sheet.take() {
                if none {
                    self.cfg.accounts[ai].signature.clear();
                }
                self.cfg.accounts[ai].sig_fields = s.fields;
                self.sig_docs.remove(&ai);
                match self.save_cfg() {
                    Ok(()) => self.toast(t, if none { "Signature removed" } else { "Signature saved" }, None),
                    Err(e) => self.toast(t, format!("Signature not saved: {e}"), None),
                }
            }
        }
    }

    fn page_sync(&mut self, ui: &mut Ui, ctx: &egui::Context, t: f64) {
        let pal = self.pal();
        self.page_header(ui, Icon::Refresh, "Sync", "Choose how often Lofimail checks your accounts and how much mail it keeps on this Mac.");
        let before = self.cfg.sync;
        let mut s = self.cfg.sync;
        self.section(ui, "Schedule");
        card(pal, ui, |ui| {
            self.row(ui, Icon::Clock, "Check for new mail", "How often every account is checked while Lofimail is open.", |ui| {
                egui::ComboBox::from_id_salt("sync_interval").width(170.0).selected_text(interval_label(s.interval_minutes)).show_ui(ui, |ui| {
                    for m in [1, 5, 15, 30, 0] {
                        ui.selectable_value(&mut s.interval_minutes, m, interval_label(m));
                    }
                });
            });
            ui.add_space(8.0);
            hline(ui, pal.faint);
            ui.add_space(8.0);
            self.row(ui, Icon::Inbox, "Download mail from", "Older messages stay on the server and aren't shown.", |ui| {
                egui::ComboBox::from_id_salt("sync_days").width(170.0).selected_text(days_label(s.days)).show_ui(ui, |ui| {
                    for d in [7, 30, 90, 365] {
                        ui.selectable_value(&mut s.days, d, days_label(d));
                    }
                });
            });
            ui.add_space(8.0);
            hline(ui, pal.faint);
            ui.add_space(8.0);
            self.row(ui, Icon::Doc, "Most messages per account", "When there are more, the newest ones are kept.", |ui| {
                egui::ComboBox::from_id_salt("sync_max").width(170.0).selected_text(format!("{} messages", s.max_messages)).show_ui(ui, |ui| {
                    for n in [100, 250, 500, 1000] {
                        ui.selectable_value(&mut s.max_messages, n, format!("{n} messages"));
                    }
                });
            });
        });
        if s != before {
            self.cfg.sync = s;
            if let Err(e) = self.save_cfg() {
                self.toast(t, format!("Settings couldn't be saved: {e}"), None);
            }
        }

        self.section(ui, "Status");
        let mut sync_all = false;
        let mut sync_one = None;
        card(pal, ui, |ui| {
            if self.cfg.accounts.is_empty() {
                ui.label(RichText::new("No mail account yet. Add one in Accounts to start syncing.").size(13.5).color(pal.muted));
                return;
            }
            let (dot, txt) = self.sync_dot(pal);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 4.0, dot);
                bold(ui, &txt, 14.5, pal.ink);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    sync_all = self.soft_button(ui, Some(Icon::Refresh), "Sync all now").clicked();
                });
            });
            for (ai, acc) in self.cfg.accounts.iter().enumerate() {
                ui.add_space(8.0);
                hline(ui, pal.faint);
                ui.add_space(8.0);
                let st = self.acct_status.get(&acc.email).cloned().unwrap_or(AcctStatus::Never);
                ui.horizontal(|ui| {
                    let color = self.accounts.get(ai).map(|a| a.color).unwrap_or(pal.blue);
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 5.0, color);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new(&acc.email).size(14.0));
                        let (txt, col) = match &st {
                            AcctStatus::Never => ("Not synced yet".to_string(), pal.muted),
                            AcctStatus::Syncing => ("Syncing…".to_string(), Color32::from_rgb(0xC0, 0x80, 0x20)),
                            AcctStatus::Ok { at, total, .. } => (format!("Last sync {} · {total} messages on this Mac", fmt_time(*at)), pal.muted),
                            AcctStatus::Error(e) => (e.clone(), Color32::from_rgb(0xC8, 0x3A, 0x2E)),
                            AcctStatus::NeedsPassword => ("Password missing on this Mac · enter it in Accounts".to_string(), Color32::from_rgb(0xC8, 0x3A, 0x2E)),
                        };
                        ui.label(RichText::new(txt).size(12.5).color(col));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if matches!(st, AcctStatus::Syncing) {
                            ui.spinner();
                        } else if self.soft_button(ui, None, "Sync now").clicked() {
                            sync_one = Some(ai);
                        }
                    });
                });
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new("Lofimail downloads each account's Inbox and Sent folder. Read, star, archive, delete and spam go back to the server (moves after the 5-second Undo); changes made on other devices come in at the next check. Snooze stays on this Mac. Search covers the mail downloaded here.").size(12.5).color(pal.muted));
        if sync_all {
            self.sync_all(ctx, t);
        }
        if let Some(ai) = sync_one {
            self.sync_account(ai, ctx);
        }
    }

    fn page_notifications(&mut self, ui: &mut Ui, t: f64) {
        let pal = self.pal();
        self.page_header(ui, Icon::Bell, "Notifications",
            "Banners when new mail arrives. macOS has the last word: System Settings \u{2192} Notifications \u{2192} Lofimail.");
        let before = self.cfg.notify;
        let mut n = self.cfg.notify;
        self.section(ui, "New mail");
        card(pal, ui, |ui| {
            self.row(ui, Icon::Mail, "Notify about new mail",
                "One banner for one message, a counted banner when several land together.", |ui| {
                onoff(ui, "notify_on", &mut n.on);
            });
            ui.add_space(8.0);
            hline(ui, pal.faint);
            ui.add_space(8.0);
            self.row(ui, Icon::Bookmark, "People only",
                "Orders and Other arrive without a banner. Spam never notifies.", |ui| {
                onoff(ui, "notify_primary", &mut n.primary_only);
            });
            ui.add_space(8.0);
            hline(ui, pal.faint);
            ui.add_space(8.0);
            self.row(ui, Icon::Refresh, "Play a sound",
                "The system sound, at the system volume.", |ui| {
                onoff(ui, "notify_sound", &mut n.sound);
            });
        });
        if n != before {
            // Turning them on is a request to be notified: ask macOS there and then, rather
            // than leaving the switch on with nothing registered until the next launch.
            if n.on && !before.on {
                crate::notify::request();
                self.notify_status = None;
            }
            self.cfg.notify = n;
            if let Err(e) = self.save_cfg() {
                self.toast(t, format!("Settings couldn't be saved: {e}"), None);
            }
        }
        // What macOS says, which is not what our own switch says. Read once and kept: the
        // query waits on a callback, so doing it per frame would stutter the page.
        let st = *self.notify_status.get_or_insert_with(crate::notify::status);
        self.section(ui, "Permission");
        let mut ask = false;
        let mut open = false;
        let mut test = false;
        card(pal, ui, |ui| {
            let (dot, _) = match st {
                crate::notify::Status::Authorized => (pal.green, ()),
                crate::notify::Status::Denied => (pal.rust, ()),
                _ => (pal.muted, ()),
            };
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 4.0, dot);
                ui.label(RichText::new(st.line()).size(13.5).color(pal.ink));
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if matches!(st, crate::notify::Status::NotDetermined) {
                    ask = ui.button("Ask macOS").clicked();
                }
                if !matches!(st, crate::notify::Status::Unbundled) {
                    open = ui.button("Open System Settings").clicked();
                }
                if matches!(st, crate::notify::Status::Authorized) {
                    test = ui.button("Send Test Banner").clicked();
                }
            });
        });
        if test {
            crate::notify::test_banner(self.cfg.notify.sound);
        }
        if ask {
            crate::notify::request();
            self.notify_status = None;
        }
        if open {
            crate::notify::open_system_settings();
            self.notify_status = None;
        }

        ui.add_space(10.0);
        ui.label(RichText::new("The first sync of a new account never notifies: it would post one banner per message in the whole window.").size(12.5).color(pal.muted));
    }

    fn page_memory(&mut self, ui: &mut Ui, t: f64) {
        let pal = self.pal();
        self.page_header(ui, Icon::Card, "Memory & Preferences", "Review what Lofimail learned when you moved a sender to another category.");
        let mut revoke = None;
        card(pal, ui, |ui| {
            if self.memories.is_empty() {
                ui.label(RichText::new("Nothing learned yet. Open a message, press ⋯ and choose another category to teach a sender.").size(13.5).color(pal.muted));
            }
            for (addr, b) in &self.memories {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{addr}  →  {}", b.name())).size(14.0));
                    ui.label(RichText::new("Active").size(12.5).color(pal.green));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.soft_button(ui, None, "Revoke memory").clicked() {
                            revoke = Some(addr.clone());
                        }
                    });
                });
            }
        });
        if let Some(r) = revoke {
            self.memories.remove(&r);
            if let Some(token) = self.cloud_token.clone() {
                crate::cloud::set_category(token, r.clone(), None, self.sync_tx.clone(), self.ectx.clone());
            }
            self.toast(t, "Memory revoked", None);
        }
    }

    fn page_blocked(&mut self, ui: &mut Ui, t: f64) {
        let pal = self.pal();
        self.page_header(ui, Icon::Hand, "Blocked Senders", "Mail from these senders is hidden on this Mac.");
        let mut unblock = None;
        let mut add = false;
        card(pal, ui, |ui| {
            if self.blocked.is_empty() {
                ui.label(RichText::new("No blocked senders yet.").size(13.5).color(pal.muted));
            }
            for b in &self.blocked {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(b).size(14.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.soft_button(ui, None, "Unblock…").clicked() {
                            unblock = Some(b.clone());
                        }
                    });
                });
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.block_add).hint_text(RichText::new("Sender address").color(pal.muted)).desired_width(260.0));
                add = self.soft_button(ui, Some(Icon::Plus), "Add").clicked();
            });
        });
        ui.add_space(8.0);
        ui.label(RichText::new("Rules currently apply on this Mac only.").size(12.5).color(pal.muted));
        if let Some(u) = unblock {
            self.blocked.remove(&u);
            self.toast(t, format!("Unblocked {u}"), None);
        }
        if add {
            let a = self.block_add.trim().to_lowercase();
            if a.contains('@') && a.contains('.') {
                self.block_add.clear();
                self.block(a, t);
            } else {
                self.toast(t, "Enter a valid address.", None);
            }
        }
    }

    fn page_license(&mut self, ui: &mut Ui, ctx: &egui::Context, now: DateTime<Local>) {
        let pal = self.pal();
        self.page_header(ui, Icon::Key, "About", "Version, updates and what's new.");
        let _ = now;
        let mut check = false;
        let mut install: Option<String> = None;
        let mut open_page: Option<String> = None;
        let state = self.update_state.clone();
        card(pal, ui, |ui| {
            ui.horizontal(|ui| {
                bold(ui, &format!("Lofimail {}", crate::update::VERSION), 15.0, pal.ink);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if state == UpdateState::Checking {
                        ui.spinner();
                        ui.label(RichText::new("Checking…").size(12.5).color(pal.muted));
                    } else if self.soft_button(ui, Some(Icon::Refresh), "Check for updates").clicked() {
                        check = true;
                    }
                });
            });
            match &state {
                UpdateState::Available { tag, url, asset } => {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("Lofimail {} is available.", tag.trim_start_matches('v'))).size(13.5).color(pal.blue));
                        // Installing needs a bundle to replace. From a bare binary there is
                        // nothing to swap, so only the page is offered.
                        if asset.is_some() && crate::update::current_bundle().is_some() {
                            if self.soft_button(ui, Some(Icon::ArrowRight), "Update and restart").clicked() {
                                install = asset.clone();
                            }
                        }
                        if self.soft_button(ui, None, "Open release page").clicked() {
                            open_page = Some(url.clone());
                        }
                    });
                }
                UpdateState::Installing => {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Downloading the update. Lofimail will restart on its own.").size(13.5).color(pal.muted));
                    });
                }
                UpdateState::InstallFailed(e) => {
                    ui.add_space(6.0);
                    ui.label(RichText::new(format!("The update could not be installed: {e}")).size(13.0).color(pal.rust));
                }
                UpdateState::UpToDate => {
                    ui.add_space(4.0);
                    ui.label(RichText::new("You're up to date.").size(12.5).color(pal.muted));
                }
                _ => {}
            }
            ui.add_space(8.0);
            hline(ui, pal.faint);
            ui.add_space(8.0);
            bold(ui, "What's new", 14.0, pal.ink);
            ui.add_space(6.0);
            for (version, date, changes) in changelog() {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    bold(ui, &version, 13.5, pal.ink);
                    ui.label(RichText::new(date).size(12.5).color(pal.muted));
                });
                for c in changes {
                    ui.horizontal_top(|ui| {
                        ui.label(RichText::new("•").size(13.0).color(pal.muted));
                        ui.add(egui::Label::new(RichText::new(c).size(13.0).color(pal.ink.linear_multiply(0.8))).wrap());
                    });
                }
                ui.add_space(6.0);
            }
        });
        if check {
            self.update_state = UpdateState::Checking;
            crate::update::start(self.update_tx.clone(), ctx.clone());
        }
        if let Some(asset) = install {
            self.update_state = UpdateState::Installing;
            crate::update::install(asset, self.update_tx.clone(), ctx.clone());
        }
        if let Some(url) = open_page {
            if !url.is_empty() {
                let _ = std::process::Command::new("open").arg(url).spawn();
            }
        }
    }

    fn page_appearance(&mut self, ui: &mut Ui, t: f64) {
        let pal = self.pal();
        self.page_header(ui, Icon::Palette, "Appearance", "Choose the mode and its background colors. Changes apply immediately.");
        let before = self.cfg.appearance;
        let mut a = before;
        card(pal, ui, |ui| {
            self.row(ui, Icon::Palette, "Mode", "Follow system switches with this computer.", |ui| {
                egui::ComboBox::from_id_salt("appearance_mode").width(170.0).selected_text(mode_label(a.mode)).show_ui(ui, |ui| {
                    for m in [Mode::Light, Mode::Dark, Mode::System] {
                        ui.selectable_value(&mut a.mode, m, mode_label(m));
                    }
                });
            });
            ui.add_space(8.0);
            hline(ui, pal.faint);
            ui.add_space(8.0);
            swatches(ui, pal, "Light mode color", &Background::LIGHT, &mut a.light);
            ui.add_space(12.0);
            swatches(ui, pal, "Dark mode color", &Background::DARK, &mut a.dark);
        });
        // Mail rows: the corners, one set per mode.
        // The sliders set the mode on screen now; every change shows at once.
        let dark = self.background.dark();
        self.section(ui, if dark { "Mail rows · dark mode" } else { "Mail rows · light mode" });
        let look_before = if dark { self.cfg.rows_dark } else { self.cfg.rows };
        let mut l = look_before;
        card(pal, ui, |ui| {
            let slider = |ui: &mut Ui, title: &str, desc: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, step: f64, unit: &str| {
                self.row(ui, Icon::Palette, title, desc, |ui| {
                    ui.add(egui::Slider::new(v, range).step_by(step).suffix(unit));
                });
            };
            slider(ui, "Corners, list ends", "The first and last row. The list card follows: this + 8.", &mut l.end_r, 0.0..=22.0, 1.0, " pt");
            slider(ui, "Corners, between rows", "The rows in the middle of a list.", &mut l.mid_r, 0.0..=12.0, 1.0, " pt");
            ui.add_space(4.0);
            ui.label(RichText::new(if dark { "These are for dark mode. Switch the mode above to set light mode." } else { "These are for light mode. Switch the mode above to set dark mode." }).size(12.5).color(pal.muted));
            ui.add_space(4.0);
            if ui.add(egui::Label::new(RichText::new("Back to defaults").size(13.5).color(pal.blue)).sense(Sense::click())).clicked() {
                l = if dark { sync::RowLook::dark_default() } else { sync::RowLook::default() };
            }
        });
        if l != look_before {
            if dark {
                self.cfg.rows_dark = l;
            } else {
                self.cfg.rows = l;
            }
            if self.real_mode() {
                if let Err(e) = self.save_cfg() {
                    self.toast(t, format!("Settings couldn't be saved: {e}"), None);
                }
            }
        }
        if a != before {
            self.cfg.appearance = a;
            if self.real_mode() {
                if let Err(e) = self.save_cfg() {
                    self.toast(t, format!("Settings couldn't be saved: {e}"), None);
                }
            }
            // The new colours are worked out at the start of a frame: ask for one now.
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
        }
    }
}

impl App {
    fn page_todo(&mut self, ui: &mut Ui, t: f64) {
        let pal = self.pal();
        self.page_header(ui, Icon::CheckCircle, "To-do", "Where Add to todo (T, or the check button under a mail) sends the mail.");
        let before = self.cfg.todo.clone();
        let mut target = before.target;
        let mut save = false;
        card(pal, ui, |ui| {
            self.row(ui, Icon::CheckCircle, "Send to", "The mail's subject becomes the task, its sender and date the note.", |ui| {
                egui::ComboBox::from_id_salt("todo_target").width(170.0).selected_text(todo_label(target)).show_ui(ui, |ui| {
                    for x in [sync::TodoTarget::Reminders, sync::TodoTarget::OpenTodo] {
                        ui.selectable_value(&mut target, x, todo_label(x));
                    }
                });
            });
        });
        if target != before.target {
            self.cfg.todo.target = target;
            save = true;
        }
        if target == sync::TodoTarget::OpenTodo {
            self.section(ui, "OpenTodo");
            let account = self.cloud_token.is_some();
            let mut save_token = false;
            card(pal, ui, |ui| {
                ui.label(RichText::new("Server address").size(13.5).color(pal.muted));
                let r = ui.add(egui::TextEdit::singleline(&mut self.cfg.todo.opentodo_url).hint_text("https://todo.example.com").desired_width(360.0));
                if r.changed() && !account {
                    self.todo_token_saved = None;
                }
                // Saved when the field is left: comparing with the start of the frame would never
                // see a change, since every keystroke is already in the settings.
                if r.lost_focus() {
                    let url = self.cfg.todo.opentodo_url.trim().trim_end_matches('/').to_string();
                    self.cfg.todo.opentodo_url = if url.is_empty() || url.contains("://") { url } else { format!("https://{url}") };
                    save = true;
                    match self.cloud_token.clone() {
                        Some(token) => crate::cloud::set_opentodo(token, self.cfg.todo.opentodo_url.clone(), None, self.sync_tx.clone(), ui.ctx().clone()),
                        None => self.todo_token_saved = None,
                    }
                }
                ui.add_space(10.0);
                ui.label(RichText::new("Token").size(13.5).color(pal.muted));
                // Looked up once, not every frame: each look reads the keychain. Signed in, the
                // account's answer fills it in (asked at start, see todo_asked).
                let saved = if account { self.todo_token_saved == Some(true) } else { *self.todo_token_saved.get_or_insert_with(|| crate::todo::has_token(&self.cfg.todo.opentodo_url)) };
                if saved {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(if account { "Saved in your Lofimail account" } else { "Saved on this Mac" }).size(13.5).color(pal.green));
                        if ui.add(egui::Label::new(RichText::new("Replace").size(13.5).color(pal.blue)).sense(Sense::click())).clicked() {
                            self.todo_token_saved = Some(false);
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.todo_token).password(true).hint_text("ot_…").desired_width(280.0));
                        if !self.todo_token.trim().is_empty() && ui.button("Save token").clicked() {
                            save_token = true;
                        }
                    });
                }
                ui.add_space(6.0);
                ui.label(
                    RichText::new(if account {
                        "Create it in OpenTodo: Settings → Integrations → API tokens → New token. Your Lofimail account keeps it: every iPhone, iPad and Mac signed in uses it."
                    } else {
                        "Create it in OpenTodo: Settings → Integrations → API tokens → New token. The token stays in this Mac's keychain; paste it once on each Mac."
                    })
                    .size(12.5)
                    .color(pal.muted),
                );
            });
            if save_token && account {
                if let Some(token) = self.cloud_token.clone() {
                    crate::cloud::set_opentodo(token, self.cfg.todo.opentodo_url.clone(), Some(self.todo_token.trim().to_string()), self.sync_tx.clone(), ui.ctx().clone());
                }
            } else if save_token {
                match crate::todo::save_token(&self.cfg.todo.opentodo_url, &self.todo_token) {
                    Ok(()) => {
                        self.todo_token.clear();
                        self.todo_token_saved = Some(true);
                        self.toast(t, "OpenTodo token saved on this Mac", None);
                    }
                    Err(e) => self.toast(t, format!("Token not saved: {e}"), None),
                }
            }
        }
        if save {
            if let Err(e) = self.save_cfg() {
                self.toast(t, format!("Settings couldn't be saved: {e}"), None);
            }
        }
    }
}

fn todo_label(x: sync::TodoTarget) -> &'static str {
    match x {
        sync::TodoTarget::Reminders => "Reminders (macOS)",
        sync::TodoTarget::OpenTodo => "OpenTodo",
    }
}

fn mode_label(m: Mode) -> &'static str {
    match m {
        Mode::Light => "Light",
        Mode::Dark => "Dark",
        Mode::System => "Follow system",
    }
}

/// One labelled line of background colours; the chosen one has the blue outline.
fn swatches(ui: &mut Ui, pal: Pal, title: &str, choices: &[Background], chosen: &mut Background) {
    ui.label(RichText::new(title).size(13.5).color(pal.muted));
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        for &b in choices {
            let (r, resp) = ui.allocate_exact_size(vec2(96.0, 62.0), Sense::click());
            ui.painter().rect_filled(r, 12.0, b.base());
            let stroke = if *chosen == b { Stroke::new(2.0, pal.blue) } else { Stroke::new(1.0, pal.faint) };
            ui.painter().rect_stroke(r, 12.0, stroke);
            ui.painter().text(r.center_bottom() - vec2(0.0, 11.0), Align2::CENTER_CENTER, b.name(), FontId::proportional(11.5), if b.dark() { Color32::WHITE } else { Color32::BLACK });
            if resp.clicked() {
                *chosen = b;
            }
        }
    });
}

/// The version history, read from version.js at the project root when Lofimail is built, so it
/// always matches the release: (version, date, changes), newest first.
fn changelog() -> Vec<(String, String, Vec<String>)> {
    const SRC: &str = include_str!("../../version.js");
    let quoted = |line: &str| -> Option<String> {
        let a = line.find('"')?;
        let b = line.rfind('"')?;
        (b > a).then(|| line[a + 1..b].replace("\\\"", "\""))
    };
    let mut out: Vec<(String, String, Vec<String>)> = Vec::new();
    let mut in_changes = false;
    for line in SRC.split("const CHANGELOG").nth(1).unwrap_or("").lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("version:").and_then(quoted) {
            out.push((v, String::new(), Vec::new()));
        } else if let Some(d) = l.strip_prefix("date:").and_then(quoted) {
            if let Some(e) = out.last_mut() {
                e.1 = d;
            }
        } else if l.starts_with("changes:") {
            in_changes = true;
        } else if in_changes && l.starts_with(']') {
            in_changes = false;
        } else if in_changes && l.starts_with('"') {
            if let (Some(c), Some(e)) = (quoted(l), out.last_mut()) {
                e.2.push(c);
            }
        }
    }
    out
}

/// On / Off in the same shape as the other settings controls, so the page reads as one row
/// of choices rather than a mix of switches and menus.
fn onoff(ui: &mut Ui, id: &str, v: &mut bool) {
    egui::ComboBox::from_id_salt(id)
        .width(170.0)
        .selected_text(if *v { "On" } else { "Off" })
        .show_ui(ui, |ui| {
            ui.selectable_value(v, true, "On");
            ui.selectable_value(v, false, "Off");
        });
}

#[derive(Clone, Copy)]
enum SigEdit {
    Bold,
    Link,
}

