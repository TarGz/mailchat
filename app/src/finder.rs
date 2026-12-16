// Finding mail: the field at the top left with what it drops down, and the page of results
// that Enter opens, where the mail of this Mac and of the servers is put together.
use super::*;
use crate::search::{FolderKind, Hit, SearchEvent};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

/// The field at rest, and while typing: then as wide as the list under it.
pub const IDLE_W: f32 = 196.0;
const OPEN_W: f32 = 540.0;
/// Mail rows under the field. The results page has the rest.
const MAIL_ROWS: usize = 8;
/// Two messages from one sender, with one subject, received within this long are the same one.
const SAME_WITHIN_SECONDS: i64 = 120;

const COMMANDS: [(&str, fn(&mut App, f64)); 5] = [
    ("Compose", |a, _| a.new_compose()),
    ("Reply to current message", |a, _| {
        if let Some(id) = a.current() {
            a.open_reply(id);
        }
    }),
    ("Archive current message", |a, t| {
        if let Some(id) = a.current() {
            a.move_to(id, Folder::Archive, t);
        }
    }),
    ("Reclassify All Mail", |a, t| a.reclassify_all(t)),
    ("Settings", |a, _| a.settings_open = true),
];

#[derive(Default)]
pub struct Field {
    pub open: bool,
    query: String,
    /// The chosen row under the field; None is the field itself.
    cursor: Option<usize>,
    /// Just opened: take the text left there as a whole, to type over it.
    select_all: bool,
    /// When ⌘K last came in. The menu bar and the window may both report one press.
    toggled: f64,
    local: LocalHits,
    /// Where the field was last drawn (the tests click there).
    #[allow(dead_code)]
    at: Option<Rect>,
}

/// What a row under the field does.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Entry {
    Mail(usize),
    Command(usize),
    SearchAll,
}

/// The mail of this Mac with all the words, newest first. Reading every body takes time: worked
/// out again only for another text or when mail came in.
#[derive(Default)]
struct LocalHits(RefCell<Option<((String, usize, usize), Rc<Vec<usize>>)>>);

impl LocalHits {
    fn get(&self, query: &str, app: &App) -> Rc<Vec<usize>> {
        let key = (query.to_string(), app.next_id, app.msgs.len());
        if let Some((k, v)) = &*self.0.borrow() {
            if *k == key {
                return v.clone();
            }
        }
        let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
        let mut hits: Vec<&Msg> = app.msgs.iter().filter(|m| m.found.is_none() && has_words(m, &words)).collect();
        hits.sort_by(|a, b| b.received.cmp(&a.received));
        let v = Rc::new(hits.into_iter().map(|m| m.id).collect::<Vec<_>>());
        *self.0.borrow_mut() = Some((key, v.clone()));
        v
    }
}

/// All of the words, wherever they are: the way the servers search. `words` in lowercase.
fn has_words(m: &Msg, words: &[String]) -> bool {
    if words.is_empty() {
        return false;
    }
    let head = format!("{}\n{}\n{}\n{}", m.subject, m.from_name, m.from_addr, m.to).to_lowercase();
    let mut body = None;
    words.iter().all(|w| head.contains(w) || body.get_or_insert_with(|| m.body.to_lowercase()).contains(w))
}

pub struct Results {
    run: u64,
    query: String,
    accounts: Vec<AccountSearch>,
    local: LocalHits,
    /// The chosen row, and where it was: once it is gone, the one that took its place is chosen.
    cursor: Option<(RowKey, usize)>,
    /// Bring the chosen row into view.
    reveal: bool,
    /// The page's rows, for the current frame.
    pub rows: RefCell<Option<Rc<Vec<Row>>>>,
}

struct AccountSearch {
    email: String,
    hits: Vec<Hit>,
    state: SearchState,
}

enum SearchState {
    Searching,
    Done { total: usize, shown: usize, note: Option<String> },
    Failed(String),
}

/// One line of the page: a message we have (its id), or one only seen on a server (account in
/// the search, place among its hits).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Row {
    Msg(usize),
    Hit(usize, usize),
}

#[derive(Clone, PartialEq, Debug)]
enum RowKey {
    Msg(usize),
    Hit(String, String, u32),
}

// ---------------- the pure parts ----------------

/// The row chosen after Up or Down. None is the field: it sits between the last and the first.
fn step(cursor: Option<usize>, rows: usize, down: bool) -> Option<usize> {
    match (cursor, down) {
        _ if rows == 0 => None,
        (None, true) => Some(0),
        (None, false) => Some(rows - 1),
        (Some(i), true) => (i + 1 < rows).then_some(i + 1),
        (Some(i), false) => i.min(rows).checked_sub(1),
    }
}

/// The rows under the field: mail first, then the commands, and the search of everything last.
fn entries(query: &str, mail: &[usize]) -> Vec<Entry> {
    let q = query.trim().to_lowercase();
    let mut v: Vec<Entry> = mail.iter().take(MAIL_ROWS).map(|&id| Entry::Mail(id)).collect();
    v.extend(COMMANDS.iter().enumerate().filter(|(_, (name, _))| name.to_lowercase().contains(&q)).map(|(i, _)| Entry::Command(i)));
    if !q.is_empty() {
        v.push(Entry::SearchAll);
    }
    v
}

/// Put together what is on this Mac (`local`: ids) and what the servers answered (for each
/// searched account: its number here, its hits). One row per message, newest first. Mail we
/// have is always shown as we have it, so that a hit never brings back what was just deleted.
fn merge(msgs: &[Msg], local: &[usize], servers: &[(Option<usize>, &[Hit])], blocked: &BTreeSet<String>) -> Vec<Row> {
    let shown = |m: &Msg| !matches!(m.folder, Folder::Trash | Folder::Spam) && !blocked.contains(&m.from_addr);
    let mut places: HashMap<(usize, &str, u32), usize> = HashMap::new();
    let mut texts: HashMap<(usize, &str, &str), Vec<usize>> = HashMap::new();
    let mut found: HashMap<(usize, &str, u32), usize> = HashMap::new();
    let mut ids: HashMap<usize, usize> = HashMap::new();
    // Where our copy of a message is on the server. A move on its way started in the Inbox.
    let place = |m: &Msg| -> Option<(String, u32)> {
        let b = m.server_box.as_deref().filter(|b| !b.starts_with('→')).unwrap_or("INBOX");
        Some((canonical_box(b).to_string(), m.uid?))
    };
    let boxes: Vec<Option<(String, u32)>> = msgs.iter().map(|m| if m.found.is_none() { place(m) } else { None }).collect();
    for (i, m) in msgs.iter().enumerate() {
        if let Some(f) = &m.found {
            found.insert((m.account, canonical_box(&f.mailbox), f.uid), i);
            continue;
        }
        ids.insert(m.id, i);
        if let Some((b, uid)) = &boxes[i] {
            places.insert((m.account, b, *uid), i);
        }
        texts.entry((m.account, &m.from_addr, &m.subject)).or_default().push(i);
    }
    let mut rows: Vec<(DateTime<Local>, Row)> = Vec::new();
    let mut listed: HashSet<usize> = HashSet::new();
    for i in local.iter().filter_map(|id| ids.get(id).copied()) {
        if shown(&msgs[i]) && listed.insert(i) {
            rows.push((msgs[i].received, Row::Msg(msgs[i].id)));
        }
    }
    // Mail of ours already standing for a hit: two hits are two messages.
    let mut taken: HashSet<usize> = HashSet::new();
    let hits = || servers.iter().enumerate().flat_map(|(a, (ai, hits))| hits.iter().enumerate().map(move |(h, hit)| (a, *ai, h, hit)));
    let mut ours: HashMap<(usize, usize), usize> = HashMap::new();
    for (a, ai, h, hit) in hits() {
        let Some(ai) = ai else { continue };
        if let Some(&i) = places.get(&(ai, canonical_box(&hit.mailbox), hit.uid)) {
            taken.insert(i);
            ours.insert((a, h), i);
        }
    }
    for (a, ai, h, hit) in hits() {
        let Some(ai) = ai else { continue };
        if ours.contains_key(&(a, h)) {
            continue;
        }
        // All Mail has its own numbers: there, only the message itself can be recognised.
        let away = |i: usize| (msgs[i].received - hit.received).num_seconds().abs();
        let same = texts
            .get(&(ai, hit.from_addr.as_str(), hit.subject.as_str()))
            .into_iter()
            .flatten()
            .copied()
            .filter(|i| !taken.contains(i) && away(*i) <= SAME_WITHIN_SECONDS)
            // Two numbers in one folder are two messages, however alike.
            .filter(|i| boxes[*i].as_ref().map_or(true, |(b, _)| b != canonical_box(&hit.mailbox)))
            .min_by_key(|i| away(*i));
        if let Some(i) = same {
            taken.insert(i);
            ours.insert((a, h), i);
        }
    }
    for (a, ai, h, hit) in hits() {
        if let Some(&i) = ours.get(&(a, h)) {
            if shown(&msgs[i]) && listed.insert(i) {
                rows.push((msgs[i].received, Row::Msg(msgs[i].id)));
            }
        } else if let Some(&i) = ai.and_then(|ai| found.get(&(ai, canonical_box(&hit.mailbox), hit.uid))) {
            if !msgs[i].moved_away() && shown(&msgs[i]) && listed.insert(i) {
                rows.push((msgs[i].received, Row::Msg(msgs[i].id)));
            }
        } else if !blocked.contains(&hit.from_addr) {
            rows.push((hit.received, Row::Hit(a, h)));
        }
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    rows.into_iter().map(|r| r.1).collect()
}

/// A folder name in plain text: servers write accents in "modified UTF-7" (Envoy&AOk-s).
fn readable(raw: &str) -> Option<String> {
    use base64::Engine;
    let mut out = String::new();
    let mut rest = raw;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let len = rest[i..].find('-')?;
        let code = &rest[i + 1..i + len];
        if code.is_empty() {
            out.push('&');
        } else {
            let bytes = base64::engine::general_purpose::STANDARD_NO_PAD.decode(code.replace(',', "/")).ok()?;
            let units: Vec<u16> = bytes.chunks(2).map(|b| b.try_into().map(u16::from_be_bytes)).collect::<Result<_, _>>().ok()?;
            out.push_str(&String::from_utf16(&units).ok()?);
        }
        rest = &rest[i + len + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// Where a message is, in a word or two.
pub fn place_name(mailbox: &str, kind: FolderKind) -> String {
    match kind {
        FolderKind::Inbox => "Inbox".into(),
        FolderKind::Sent => "Sent".into(),
        FolderKind::Archive => "Archive".into(),
        FolderKind::All | FolderKind::Other => {
            let full = readable(mailbox).unwrap_or_else(|| mailbox.to_string());
            // Only the last part of "INBOX.Clients.Dupont" or "Clients/Dupont". Without INBOX in
            // front, a dot may as well belong to the name.
            let leaf = match full.strip_prefix("INBOX.") {
                Some(rest) => rest.rsplit('.').next(),
                None => full.rsplit('/').next(),
            };
            leaf.filter(|l| !l.is_empty()).unwrap_or(&full).to_string()
        }
    }
}

/// Like fmt_when, with the year for mail of another year.
pub fn fmt_dated(d: DateTime<Local>) -> String {
    let now = Local::now();
    let year = |d: DateTime<Local>| d.format("%Y").to_string();
    if year(d) != year(now) && (now - d).num_days() >= 7 {
        d.format("%b %-d, %Y").to_string()
    } else {
        fmt_when(d)
    }
}

fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn status_text(state: &SearchState, so_far: usize) -> String {
    match state {
        SearchState::Searching if so_far > 0 => format!("Searching… {} so far", thousands(so_far)),
        SearchState::Searching => "Searching…".into(),
        SearchState::Failed(e) => e.clone(),
        SearchState::Done { total, shown, note } => {
            let mut s = match (*total, *shown) {
                (_, 0) => "Nothing found".to_string(),
                (t, s) if t > s => format!("{} shown of {}", thousands(s), thousands(t)),
                (_, s) => format!("{} found", thousands(s)),
            };
            if let Some(n) = note {
                s.push_str(&format!(" · {n}"));
            }
            s
        }
    }
}

fn password_trouble(e: sync::PwError) -> String {
    match e {
        sync::PwError::Missing => "The password is missing on this Mac (Settings → Accounts)".into(),
        sync::PwError::Other(e) => e,
    }
}

impl App {
    // ---------------- the field ----------------
    /// ⌘K, or Search in the menu bar.
    pub(super) fn toggle_find(&mut self, t: f64) {
        // The writing screen has no field, and the snooze dialog would cover its list.
        if self.compose.open || self.snooze.is_some() || t - self.find.toggled < 0.1 {
            return;
        }
        self.find.toggled = t;
        if self.find.open {
            self.find.open = false;
        } else {
            self.open_find();
        }
    }

    fn open_find(&mut self) {
        self.find.open = true;
        self.find.cursor = None;
        // On the results page, what was searched: to correct it, or to type over it.
        self.find.query = self.results.as_ref().map(|r| r.query.clone()).unwrap_or_default();
        self.find.select_all = true;
        self.menu_open = false;
    }

    /// The field in the top bar, `idle` being its place at rest, and the list under it.
    pub(super) fn find_field(&mut self, ui: &mut Ui, idle: Rect, t: f64) {
        let pal = self.pal();
        self.find.at = Some(idle);
        let rect = if self.find.open { Rect::from_min_size(idle.min, vec2(OPEN_W.max(idle.width()), idle.height())) } else { idle };
        // The big field of the home page reads larger than the small one of the other pages.
        let big = idle.height() >= 34.0;
        let size = if big { 15.0 } else { 12.5 };
        let hint = if big { "Search mail, or ask a question" } else { "Search or ask" };
        // Also keeps the window from being dragged by the pill.
        let pill = ui.interact(rect, egui::Id::new("find_pill"), Sense::click()).on_hover_cursor(egui::CursorIcon::Text);
        let p = ui.painter();
        p.rect_filled(rect, rect.height() / 2.0, pal.card);
        if big {
            p.rect_stroke(rect, rect.height() / 2.0, Stroke::new(1.0, pal.faint));
        }
        icons::draw(p, Rect::from_center_size(rect.left_center() + vec2(if big { 22.0 } else { 16.0 }, 0.0), Vec2::splat(if big { 15.0 } else { 12.0 })), Icon::Search, pal.chip_ink);
        let k = Rect::from_center_size(rect.right_center() - vec2(22.0, 0.0), vec2(26.0, 16.0));
        p.rect_filled(k, 4.0, pal.chip_bg);
        p.text(k.center(), Align2::CENTER_CENTER, "⌘K", FontId::proportional(10.0), pal.muted);
        let inside = Rect::from_min_max(rect.min + vec2(if big { 40.0 } else { 30.0 }, 0.0), pos2(k.left() - 8.0, rect.bottom()));
        if !self.find.open {
            let (text, ink) = match &self.results {
                Some(r) => (r.query.as_str(), pal.ink),
                None => (hint, pal.chip_ink),
            };
            let g = ui.fonts(|f| f.layout_job(one_line(text, size, ink, inside.width())));
            ui.painter().galley(pos2(inside.left(), inside.center().y - g.size().y / 2.0), g, ink);
            if pill.clicked() {
                self.open_find();
            }
            return;
        }

        let ctx = ui.ctx().clone();
        let id = egui::Id::new("find_text");
        if std::mem::take(&mut self.find.select_all) {
            use egui::text::{CCursor, CCursorRange};
            let mut state = egui::text_edit::TextEditState::load(&ctx, id).unwrap_or_default();
            let all = CCursorRange::two(CCursor::new(0), CCursor::new(self.find.query.chars().count()));
            state.cursor.set_char_range(Some(all));
            state.store(&ctx, id);
        }
        // Taken before the text sees them: there they would move its cursor.
        let (up, down) = ctx.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, Key::ArrowUp), i.consume_key(egui::Modifiers::NONE, Key::ArrowDown)));
        let edit = egui::TextEdit::singleline(&mut self.find.query)
            .id(id)
            .frame(false)
            .margin(egui::Margin::ZERO)
            .vertical_align(egui::Align::Center)
            .desired_width(inside.width())
            .hint_text(RichText::new(hint).color(pal.chip_ink))
            .font(FontId::proportional(size));
        // In a layout of its own: the page below must not move.
        let mut inner = ui.child_ui(inside, egui::Layout::left_to_right(egui::Align::Center), None);
        let text = inner.put(inside, edit);
        text.request_focus();
        if text.changed() {
            self.find.cursor = None;
        }
        let mail: Vec<usize> = self.find_mail();
        let rows = entries(&self.find.query, &mail);
        if up || down {
            self.find.cursor = step(self.find.cursor, rows.len(), down);
        }
        let (clicked, list) = self.find_list(&ctx, rect, &rows);
        let (enter, esc, pressed_at) = ctx.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape), if i.pointer.any_pressed() { i.pointer.interact_pos() } else { None }));
        let chosen = clicked.or_else(|| {
            let typed = (!self.find.query.trim().is_empty()).then_some(Entry::SearchAll);
            enter.then(|| self.find.cursor.and_then(|i| rows.get(i).copied()).or(typed)).flatten()
        });
        // A press on a row takes the focus off the field: what closes the list is a press
        // elsewhere, never the lost focus, or it would be gone before the click lands.
        let outside = pressed_at.map_or(false, |p| !rect.contains(p) && !list.contains(p));
        if chosen.is_some() || esc || outside {
            self.find.open = false;
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        match chosen {
            Some(Entry::Mail(id)) => {
                self.close_results();
                if let Some(i) = self.idx(id) {
                    let m = &self.msgs[i];
                    self.view = match m.folder {
                        Folder::Inbox if m.snoozed_until.is_some() => View::Snoozed,
                        Folder::Inbox => View::Bucket(m.bucket),
                        Folder::Sent => View::Sent,
                        Folder::Archive => View::Archive,
                        Folder::Spam => View::Spam,
                        Folder::Trash => View::Trash,
                    };
                    self.account_filter = None;
                    self.open_message(id);
                }
            }
            Some(Entry::Command(i)) => COMMANDS[i].1(self, t),
            Some(Entry::SearchAll) => self.start_search(self.find.query.clone()),
            None => {}
        }
    }

    /// The mail of this Mac for the text in the field: any account, but neither Trash, Spam nor
    /// blocked senders.
    fn find_mail(&self) -> Vec<usize> {
        let hits = self.find.local.get(self.find.query.trim(), self);
        let shown = |m: &Msg| !matches!(m.folder, Folder::Trash | Folder::Spam) && !self.blocked.contains(&m.from_addr);
        hits.iter().copied().filter(|id| self.idx(*id).map_or(false, |i| shown(&self.msgs[i]))).take(MAIL_ROWS).collect()
    }

    /// Draws the rows under the field. Returns the one clicked, and the place they take.
    fn find_list(&self, ctx: &egui::Context, field: Rect, rows: &[Entry]) -> (Option<Entry>, Rect) {
        let pal = self.pal();
        let mut clicked = None;
        let query = self.find.query.trim();
        let title = |ui: &mut Ui, text: &str| {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
            ui.painter().text(r.left_center() + vec2(12.0, 1.0), Align2::LEFT_CENTER, text, FontId::proportional(11.5), pal.muted);
        };
        // Foreground: above the toast, and above whatever the page shows.
        let area = egui::Area::new(egui::Id::new("find_list")).order(egui::Order::Foreground).fixed_pos(field.left_bottom() + vec2(0.0, 6.0)).show(ctx, |ui| {
            egui::Frame::none()
                .fill(pal.card)
                .rounding(16.0)
                // In dark colours the shadow alone doesn't part it from the cards behind.
                .stroke(Stroke::new(1.0, pal.faint))
                .shadow(egui::epaint::Shadow { offset: vec2(0.0, 10.0), blur: 30.0, spread: 0.0, color: Color32::from_black_alpha(30) })
                .inner_margin(egui::Margin::same(6.0))
                .show(ui, |ui| {
                    ui.set_width(field.width() - 12.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if !query.is_empty() {
                        title(ui, "Mail on this Mac");
                        if !rows.iter().any(|r| matches!(r, Entry::Mail(_))) {
                            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
                            ui.painter().text(r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, "No matching mail", FontId::proportional(13.0), pal.muted);
                        }
                    }
                    let mut commands = false;
                    for (n, row) in rows.iter().enumerate() {
                        if matches!(row, Entry::Command(_)) && !commands {
                            commands = true;
                            title(ui, "Commands");
                        }
                        if *row == Entry::SearchAll {
                            ui.add_space(5.0);
                            hline(ui, pal.faint);
                            ui.add_space(5.0);
                        }
                        let h = if matches!(row, Entry::Command(_)) { 30.0 } else { 34.0 };
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
                        if self.find.cursor == Some(n) || resp.hovered() {
                            ui.painter().rect_filled(r, 10.0, pal.hover);
                        }
                        match row {
                            Entry::Mail(id) => {
                                if let Some(i) = self.idx(*id) {
                                    self.find_mail_row(ui, r, &self.msgs[i]);
                                }
                            }
                            Entry::Command(i) => {
                                ui.painter().text(r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, COMMANDS[*i].0, FontId::proportional(13.5), pal.ink);
                            }
                            Entry::SearchAll => {
                                let p = ui.painter();
                                icons::draw(p, Rect::from_center_size(r.left_center() + vec2(22.0, 0.0), Vec2::splat(13.0)), Icon::Mail, pal.ink);
                                let g = ui.fonts(|f| f.layout_job(one_line(&format!("Search all mail for “{query}”"), 13.5, pal.ink, r.width() - 84.0)));
                                p.galley(pos2(r.left() + 42.0, r.center().y - g.size().y / 2.0), g, pal.ink);
                                // Enter does this one while no other row is chosen.
                                if self.find.cursor.map_or(true, |c| c == n) {
                                    let k = Rect::from_center_size(r.right_center() - vec2(22.0, 0.0), vec2(24.0, 18.0));
                                    p.rect_filled(k, 4.0, pal.chip_bg);
                                    p.text(k.center(), Align2::CENTER_CENTER, "↩", FontId::proportional(11.0), pal.chip_ink);
                                }
                            }
                        }
                        if resp.clicked() {
                            clicked = Some(*row);
                        }
                    }
                });
        });
        (clicked, area.response.rect)
    }

    fn find_mail_row(&self, ui: &Ui, r: Rect, m: &Msg) {
        let pal = self.pal();
        let p = ui.painter_at(r);
        let cy = r.center().y;
        let badge = (self.accounts.len() > 1).then(|| self.accounts[m.account].color);
        paint_avatar(&p, pos2(r.left() + 22.0, cy), 10.0, &m.from_name, badge, pal.card, self.avatars.pic(&m.from_addr));
        let name = ui.fonts(|f| f.layout_job(one_line(&m.from_name, 13.5, pal.ink, 118.0)));
        p.galley(pos2(r.left() + 42.0, cy - name.size().y / 2.0), name, pal.ink);
        let when = ui.fonts(|f| f.layout_no_wrap(fmt_dated(m.received), FontId::proportional(12.5), pal.muted));
        let x = r.right() - 12.0 - when.size().x;
        p.galley(pos2(x, cy - when.size().y / 2.0), when, pal.muted);
        let sx = r.left() + 172.0;
        let subject = ui.fonts(|f| f.layout_job(one_line(&m.subject, 13.5, pal.ink, x - 12.0 - sx)));
        p.galley(pos2(sx, cy - subject.size().y / 2.0), subject, pal.ink);
    }

    // ---------------- searching the servers ----------------
    /// Open the results page for these words, and ask every account's server.
    fn start_search(&mut self, query: String) {
        let query = query.trim().to_string();
        if query.is_empty() {
            return;
        }
        self.close_results();
        self.open = None;
        self.sender_open = None;
        self.drop_found();
        self.last_run += 1;
        let run = self.last_run;
        let mut accounts = Vec::new();
        // The screenshot check never goes near a server.
        if self.real_mode() && self.shot_path.is_none() {
            for acc in self.cfg.accounts.iter().cloned() {
                accounts.push(AccountSearch { email: acc.email.clone(), hits: vec![], state: SearchState::Searching });
                let (query, tx, ctx) = (query.clone(), self.search_tx.clone(), self.ectx.clone());
                // The keychain may wait for the person to answer macOS: not on this thread.
                std::thread::spawn(move || match sync::load_password(&acc.email) {
                    Ok(pw) => search::start(run, acc, pw, query, tx, ctx),
                    Err(e) => {
                        let _ = tx.send(SearchEvent::Failed { run, email: acc.email, error: password_trouble(e) });
                        ctx.request_repaint();
                    }
                });
            }
        }
        self.results = Some(Results { run, query, accounts, local: Default::default(), cursor: None, reveal: false, rows: Default::default() });
    }

    /// Leave the results page: its searches stop, and no row of it stays chosen.
    pub(super) fn close_results(&mut self) {
        if let Some(r) = self.results.take() {
            search::stop(r.run);
            self.selected = None;
        }
    }

    pub(super) fn handle_search_events(&mut self) {
        while let Ok(ev) = self.search_rx.try_recv() {
            let (run, email) = match &ev {
                SearchEvent::Found { run, email, .. } | SearchEvent::Done { run, email, .. } | SearchEvent::Failed { run, email, .. } => (*run, email.clone()),
                SearchEvent::Opened { .. } => {
                    if let SearchEvent::Opened { email, mailbox, uid, result } = ev {
                        self.found_arrived(&email, &mailbox, uid, result);
                    }
                    continue;
                }
            };
            let Some(r) = self.results.as_mut().filter(|r| r.run == run) else { continue };
            r.rows.borrow_mut().take();
            let Some(a) = r.accounts.iter_mut().find(|a| a.email == email) else { continue };
            match ev {
                SearchEvent::Found { hits, .. } => a.hits = hits,
                SearchEvent::Done { total, shown, note, .. } => a.state = SearchState::Done { total, shown, note },
                SearchEvent::Failed { error, .. } => a.state = SearchState::Failed(error),
                SearchEvent::Opened { .. } => {}
            }
        }
    }

    // ---------------- mail that is only on the server ----------------
    /// Forget the search results that were opened, once nothing needs them any more.
    pub(super) fn drop_found(&mut self) {
        if self.results.is_some() || !self.msgs.iter().any(|m| m.found.is_some()) {
            return;
        }
        let mut needed: Vec<usize> = self.open.iter().chain(&self.compose.reply_to).copied().collect();
        needed.extend(self.outbox.iter().filter_map(|o| o.draft.reply_to));
        needed.extend(self.pending_moves.iter().map(|(id, _, _)| *id));
        if let Some(UndoAction::Restore(snaps)) = self.toast.as_ref().and_then(|t| t.undo.as_ref()) {
            needed.extend(snaps.iter().map(|(_, m)| m.id));
        }
        let moving = |m: &Msg| m.server_box.as_deref().map_or(false, |b| b.starts_with('→')) && m.uid.is_some();
        self.msgs.retain(|m| m.found.is_none() || needed.contains(&m.id) || moving(m));
    }

    /// Download a search result in full, unless that is done, on its way, or has just failed.
    pub(super) fn download_found(&mut self, id: usize) {
        let Some(m) = self.idx(id).map(|i| &self.msgs[i]) else { return };
        let (Some(f), true, Some(_)) = (&m.found, m.headers_only(), m.server_place()) else { return };
        let Some(acc) = self.cfg.accounts.get(m.account).cloned() else { return };
        let (mailbox, uid) = (f.mailbox.clone(), f.uid);
        self.sources.insert(id, None);
        let (tx, ctx) = (self.search_tx.clone(), self.ectx.clone());
        std::thread::spawn(move || match sync::load_password(&acc.email) {
            Ok(pw) => search::fetch(acc, pw, mailbox, uid, tx, ctx),
            Err(e) => {
                let _ = tx.send(SearchEvent::Opened { email: acc.email, mailbox, uid, result: Err(password_trouble(e)) });
                ctx.request_repaint();
            }
        });
    }

    fn found_arrived(&mut self, email: &str, mailbox: &str, uid: u32, result: Result<sync::Fetched, String>) {
        let Some(ai) = self.cfg.accounts.iter().position(|a| a.email == email) else { return };
        let here = |m: &&Msg| m.account == ai && m.headers_only() && m.uid == Some(uid) && m.found.as_ref().map_or(false, |f| f.mailbox == mailbox);
        // Gone if the person left the page meanwhile.
        if let Some(id) = self.msgs.iter().find(here).map(|m| m.id) {
            self.source_arrived(id, result);
        }
    }

    /// In place of the text of a message that isn't here yet.
    pub(super) fn downloading(&mut self, ui: &mut Ui, id: usize) {
        let pal = self.pal();
        match self.sources.get(&id) {
            Some(Some(e)) => {
                ui.label(RichText::new(format!("This message couldn't be downloaded. {e}.")).size(13.5).color(pal.rust));
                ui.add_space(8.0);
                if self.soft_button(ui, Some(Icon::Refresh), "Retry").clicked() {
                    self.sources.remove(&id);
                }
            }
            _ => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Downloading…").size(13.5).color(pal.muted));
                });
            }
        }
    }

    // ---------------- the results page ----------------
    fn result_rows(&self) -> Rc<Vec<Row>> {
        let Some(r) = &self.results else { return Default::default() };
        if let Some(v) = &*r.rows.borrow() {
            return v.clone();
        }
        let servers: Vec<(Option<usize>, &[Hit])> = r.accounts.iter().map(|a| (self.accounts.iter().position(|x| x.address == a.email), a.hits.as_slice())).collect();
        let v = Rc::new(merge(&self.msgs, &r.local.get(&r.query, self), &servers, &self.blocked));
        *r.rows.borrow_mut() = Some(v.clone());
        v
    }

    fn row_key(&self, row: Row) -> Option<RowKey> {
        Some(match row {
            Row::Msg(id) => RowKey::Msg(id),
            Row::Hit(a, h) => {
                let hit = self.results.as_ref()?.accounts.get(a)?.hits.get(h)?;
                RowKey::Hit(hit.email.clone(), hit.mailbox.clone(), hit.uid)
            }
        })
    }

    /// Which row is chosen now that the rows may have changed.
    fn result_cursor(&self, rows: &[Row]) -> Option<usize> {
        let (key, was) = self.results.as_ref()?.cursor.as_ref()?;
        rows.iter().position(|r| self.row_key(*r).as_ref() == Some(key)).or_else(|| rows.len().checked_sub(1).map(|last| last.min(*was)))
    }

    fn choose_row(&mut self, rows: &[Row], n: usize) {
        let key = rows.get(n).and_then(|r| self.row_key(*r));
        if let (Some(r), Some(key)) = (self.results.as_mut(), key) {
            r.cursor = Some((key, n));
            r.reveal = true;
        }
    }

    /// Next (1) or previous (-1) result: opened when one is being read, else only chosen.
    pub(super) fn step_result(&mut self, by: i32) {
        let rows = self.result_rows();
        let pos = match self.open {
            Some(id) => rows.iter().position(|r| *r == Row::Msg(id)),
            None => self.result_cursor(&rows),
        };
        let to = match pos {
            Some(p) => p as i32 + by,
            None if self.open.is_none() => 0,
            None => return,
        };
        if to < 0 || to as usize >= rows.len() {
            return;
        }
        if self.open.is_some() {
            self.open_result(&rows, to as usize);
        } else {
            self.choose_row(&rows, to as usize);
        }
    }

    pub(super) fn result_keys(&mut self, ctx: &egui::Context) {
        let pressed = |keys: &[Key]| ctx.input(|i| keys.iter().any(|k| i.key_pressed(*k)));
        if pressed(&[Key::J, Key::ArrowDown]) {
            self.step_result(1);
        }
        if pressed(&[Key::K, Key::ArrowUp]) {
            self.step_result(-1);
        }
        if self.open.is_none() && pressed(&[Key::Enter, Key::O]) {
            let rows = self.result_rows();
            if let Some(n) = self.result_cursor(&rows) {
                self.open_result(&rows, n);
            }
        }
    }

    /// Esc, or ⌘[: from a message to the list it was opened from, from the results to the mailbox.
    pub(super) fn go_back(&mut self) {
        if self.open.is_none() && self.sender_open.is_none() && !self.compose.open {
            self.close_results();
        }
        self.open = None;
    }

    fn open_result(&mut self, rows: &[Row], n: usize) {
        let id = match rows.get(n) {
            Some(Row::Msg(id)) => *id,
            Some(Row::Hit(a, h)) => {
                let Some(hit) = self.results.as_ref().and_then(|r| r.accounts.get(*a)).and_then(|a| a.hits.get(*h)).cloned() else { return };
                let Some(account) = self.accounts.iter().position(|a| a.address == hit.email) else { return };
                let id = self.next_id;
                self.next_id += 1;
                self.msgs.push(msg_from_hit(hit, id, account));
                id
            }
            None => return,
        };
        if let Some(r) = self.results.as_mut() {
            r.cursor = Some((RowKey::Msg(id), n));
            r.reveal = true;
            r.rows.borrow_mut().take();
        }
        self.open_message(id);
    }

    pub(super) fn results_page(&mut self, ui: &mut Ui) {
        let pal = self.pal();
        let col = self.column_rect(ui);
        let mut ui = ui.child_ui(col, egui::Layout::top_down(egui::Align::Min), None);
        ui.add_space(16.0);
        let Some(r) = &self.results else { return };
        let title = format!("Results for “{}”", r.query);
        let mut back = false;
        ui.horizontal(|ui| {
            back = icon_button(ui, pal, Icon::ChevronLeft, 30.0, true).on_hover_text("Back (Esc)").clicked();
            ui.add_space(4.0);
            let g = ui.fonts(|f| f.layout_job(one_line(&title, 22.0, pal.ink, ui.available_width() - 4.0)));
            let (at, _) = ui.allocate_exact_size(g.size(), Sense::hover());
            ui.painter().galley(at.min, g.clone(), pal.ink);
            ui.painter().galley(at.min + vec2(0.8, 0.0), g, pal.ink);
        });
        if back {
            self.close_results();
            return;
        }
        ui.add_space(8.0);
        if r.accounts.is_empty() {
            let text = "Sample mail: only what is on this Mac was searched. Add an account in Settings → Accounts to search its server.";
            ui.add(egui::Label::new(RichText::new(text).size(13.0).color(pal.muted)).wrap());
        }
        ui.spacing_mut().item_spacing.y = 3.0;
        for a in &r.accounts {
            let alias = self.accounts.iter().find(|x| x.address == a.email).map_or(a.email.as_str(), |x| x.alias.as_str());
            let dot = match a.state {
                SearchState::Searching => Color32::from_rgb(0xE0, 0x9A, 0x2A),
                SearchState::Done { .. } => pal.green,
                SearchState::Failed(_) => Color32::from_rgb(0xC8, 0x3A, 0x2E),
            };
            let ink = if matches!(a.state, SearchState::Failed(_)) { pal.rust } else { pal.muted };
            let mut job = LayoutJob::default();
            job.append(alias, 0.0, TextFormat { font_id: FontId::proportional(13.0), color: pal.ink, ..Default::default() });
            job.append(&status_text(&a.state, a.hits.len()), 10.0, TextFormat { font_id: FontId::proportional(13.0), color: ink, ..Default::default() });
            ui.horizontal(|ui| {
                let (d, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                ui.painter().circle_filled(d.center(), 3.5, dot);
                // Shows the whole text on hover when there is no room for it.
                ui.add(egui::Label::new(job).truncate());
            });
        }
        let searching = r.accounts.iter().any(|a| matches!(a.state, SearchState::Searching));
        let failed = r.accounts.iter().any(|a| matches!(a.state, SearchState::Failed(_)));
        let reveal = r.reveal;
        let run = r.run;
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.add_space(12.0);

        let rows = self.result_rows();
        let cursor = self.result_cursor(&rows);
        let mut clicked = None;
        // Named after the search: coming back finds the place, and a new search starts at the top.
        egui::ScrollArea::vertical().id_salt(("results", run)).auto_shrink([false, false]).show(&mut ui, |ui| {
            if rows.is_empty() {
                egui::Frame::none().fill(pal.card).rounding(18.0).shadow(soft_shadow()).inner_margin(egui::Margin::symmetric(24.0, 28.0)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let (title, sub) = if searching {
                        ("Searching…", "Nothing on this Mac. The mail servers are still looking.")
                    } else if failed {
                        ("Nothing found", "Not every account could be searched.")
                    } else {
                        ("Nothing found", "No mail has all of these words.")
                    };
                    ui.label(RichText::new(title).size(15.0).strong());
                    ui.label(RichText::new(sub).size(13.0).color(pal.muted));
                });
            } else {
                egui::Frame::none().fill(pal.card).rounding(crate::list_r()).shadow(soft_shadow()).inner_margin(egui::Margin::symmetric(0.0, 6.0)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let total = rows.len();
                    for (n, row) in rows.iter().enumerate() {
                        if self.result_row(ui, *row, cursor == Some(n), reveal, crate::row_corners(n == 0, n + 1 == total)) {
                            clicked = Some(n);
                        }
                    }
                });
            }
            ui.add_space(30.0);
        });
        if let Some(r) = self.results.as_mut() {
            r.reveal = false;
        }
        if let Some(n) = clicked {
            self.open_result(&rows, n);
        }
    }

    /// One result, drawn like a row of the mailbox lists. Returns true when it was clicked.
    fn result_row(&self, ui: &mut Ui, row: Row, chosen: bool, reveal: bool, corners: (f32, f32)) -> bool {
        let pal = self.pal();
        let h = if self.compact { 34.0 } else { 44.0 };
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
        if chosen && reveal {
            ui.scroll_to_rect(rect, None);
        }
        // Rows outside the visible part only take their space.
        if !ui.is_rect_visible(rect) {
            return false;
        }
        let made;
        let m = match row {
            Row::Msg(id) => match self.idx(id) {
                Some(i) => &self.msgs[i],
                None => return false,
            },
            Row::Hit(a, h) => {
                let Some(hit) = self.results.as_ref().and_then(|r| r.accounts.get(a)).and_then(|a| a.hits.get(h)) else { return false };
                let account = self.accounts.iter().position(|a| a.address == hit.email).unwrap_or(0);
                made = msg_from_hit(hit.clone(), 0, account);
                &made
            }
        };
        let p = ui.painter_at(rect);
        let band = rect.shrink2(vec2(8.0, 2.0));
        if resp.hovered() || chosen {
            crate::shape::fill2(&p, band, corners.0, corners.1, pal.hover);
        }
        if self.accounts.len() > 1 {
            if let Some(a) = self.accounts.get(m.account) {
                super::account_fade(&p, band, corners, a.color);
            }
        }
        let cy = rect.center().y;
        let x0 = rect.left();
        if m.unread {
            p.circle_filled(pos2(x0 + 22.0, cy), 3.5, pal.blue);
        }
        paint_avatar(&p, pos2(x0 + 47.0, cy), if self.compact { 11.0 } else { 13.5 }, &m.from_name, None, pal.card, self.avatars.pic(&m.from_addr));
        let name = ui.fonts(|f| f.layout_job(one_line(&m.from_name, 14.0, pal.ink, 135.0)));
        p.galley(pos2(x0 + 70.0, cy - name.size().y / 2.0), name, pal.ink);

        // right side: where it is, the date in a column of its own, the star
        let place = match &m.found {
            Some(f) => place_name(&f.mailbox, f.kind),
            None if m.folder == Folder::Inbox && m.snoozed_until.is_some() => "Snoozed".into(),
            None => format!("{:?}", m.folder),
        };
        let chip = ui.fonts(|f| f.layout_job(one_line(&place, 11.5, pal.chip_ink, 110.0)));
        let chip_rect = Rect::from_min_size(pos2(rect.right() - 22.0 - chip.size().x - 16.0, cy - 10.0), vec2(chip.size().x + 16.0, 20.0));
        p.rect_filled(chip_rect, 6.0, pal.chip_bg);
        p.galley(chip_rect.center() - chip.size() / 2.0, chip, pal.chip_ink);
        let time = ui.fonts(|f| f.layout_no_wrap(fmt_dated(m.received), FontId::proportional(13.0), pal.muted));
        let time_x = chip_rect.left() - 10.0 - time.size().x;
        p.galley(pos2(time_x, cy - time.size().y / 2.0), time, pal.muted);
        let mut right_edge = time_x - 12.0;
        if m.starred {
            icons::draw(&p, Rect::from_center_size(pos2(right_edge - 8.0, cy), Vec2::splat(13.0)), Icon::StarFilled, Color32::from_rgb(0xE8, 0xA8, 0x20));
            right_edge -= 22.0;
        }
        // subject, and the start of the text when it is here
        let sx = x0 + 216.0;
        let mut job = one_line(&m.subject, 14.0, pal.ink, (right_edge - sx).max(40.0));
        let head: String = mail::readable(&m.body.chars().take(3000).collect::<String>()).chars().take(300).collect();
        let snippet = head.split_whitespace().collect::<Vec<_>>().join(" ");
        job.append(&snippet, 10.0, TextFormat { font_id: FontId::proportional(13.0), color: pal.muted, ..Default::default() });
        let g = ui.fonts(|f| f.layout_job(job));
        p.galley(pos2(sx, cy - g.size().y / 2.0), g, pal.ink);
        resp.clicked()
    }

    // ---------------- check aids, with --screenshot only ----------------
    /// --find <text>: the field open with this text. --results <text>: the results page, with
    /// --open-first its first message. --server-hits adds made-up answers from servers.
    pub(super) fn find_checks(&mut self, ctx: &egui::Context) {
        let args: Vec<String> = std::env::args().collect();
        let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1).cloned());
        let has = |flag: &str| args.iter().any(|a| a == flag);
        if let Some(q) = value("--results") {
            self.start_search(q.clone());
            if has("--server-hits") {
                let hits = [made_up_hits(&self.accounts[0].address, &q), made_up_hits(&self.accounts[1].address, &q)];
                let [first, second] = hits;
                let done = SearchState::Done { total: 1312, shown: 200, note: Some("1 folder couldn't be fully searched".into()) };
                let accounts = vec![
                    AccountSearch { email: self.accounts[0].address.clone(), hits: first, state: done },
                    AccountSearch { email: self.accounts[1].address.clone(), hits: second, state: SearchState::Searching },
                    AccountSearch { email: "old@mail.example".into(), hits: vec![], state: SearchState::Failed("Couldn't reach imap.mail.example".into()) },
                ];
                if let Some(r) = self.results.as_mut() {
                    r.accounts = accounts;
                }
            }
            if has("--open-first") {
                self.open_result(&self.result_rows(), 0);
            } else {
                self.step_result(1);
            }
        }
        if let Some(q) = value("--find") {
            self.open_find();
            self.find.query = q;
        }
        ctx.request_repaint();
    }
}

fn msg_from_hit(h: Hit, id: usize, account: usize) -> Msg {
    let found = Found { mailbox: h.mailbox.clone(), uid: h.uid, kind: h.kind };
    Msg {
        id,
        account,
        from_name: h.from_name,
        from_addr: h.from_addr,
        to: h.to,
        subject: h.subject,
        body: String::new(),
        received: h.received,
        unread: !h.seen,
        starred: h.flagged,
        bulk: false,
        folder: found.folder(),
        bucket: Bucket::Primary,
        snoozed_until: None,
        attention: None,
        tags: vec![],
        uid: Some(h.uid),
        raw: None,
        server_box: Some(h.mailbox),
        invite: None,
        found: Some(found),
    }
}

/// Answers for the screenshot check: old years, a long subject, folders of every kind.
fn made_up_hits(email: &str, query: &str) -> Vec<Hit> {
    let now = Local::now();
    let long = "a very long subject that goes on about the quarterly figures, the venue, the catering and everything else that was left open after the last call";
    let kinds = [
        ("INBOX", FolderKind::Inbox),
        ("[Gmail]/Tous les messages", FolderKind::All),
        ("Clients/Soci&AOk-t&AOk- Dupont et associ&AOk-s", FolderKind::Other),
        ("Archive", FolderKind::Archive),
        ("Envoy&AOk-s", FolderKind::Sent),
    ];
    (0..60u32)
        .map(|n| {
            let (mailbox, kind) = kinds[n as usize % kinds.len()];
            Hit {
                email: email.into(),
                mailbox: mailbox.into(),
                uid: n + 1,
                from_name: ["Nora Lindqvist", "Association des Amis du Musée", "Sam Okafor"][n as usize % 3].into(),
                from_addr: "someone@example.net".into(),
                to: email.into(),
                subject: format!("{query}: {}", if n % 4 == 1 { long } else { "notes" }),
                received: now - Duration::days(20 + 170 * n as i64),
                seen: n % 3 != 0,
                flagged: n % 5 == 2,
                kind,
                message_id: None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{cacheable, in_inbox, known_archive, known_ids, left_inbox, stale_archive};

    fn at(seconds: i64) -> DateTime<Local> {
        Local.timestamp_opt(1_700_000_000 + seconds, 0).unwrap()
    }

    fn hit(mailbox: &str, kind: FolderKind, uid: u32, subject: &str, seconds: i64) -> Hit {
        Hit {
            email: "me@example.com".into(),
            mailbox: mailbox.into(),
            uid,
            from_name: "Ann".into(),
            from_addr: "ann@example.com".into(),
            to: "me@example.com".into(),
            subject: subject.into(),
            received: at(seconds),
            seen: true,
            flagged: false,
            kind,
            message_id: None,
        }
    }

    /// A message of this Mac's Inbox.
    fn inbox(id: usize, uid: u32, subject: &str, seconds: i64) -> Msg {
        Msg { found: None, server_box: None, folder: Folder::Inbox, ..msg_from_hit(hit("INBOX", FolderKind::Inbox, uid, subject, seconds), id, 0) }
    }

    fn rows(msgs: &[Msg], local: &[usize], hits: &[Hit]) -> Vec<Row> {
        merge(msgs, local, &[(Some(0), hits)], &BTreeSet::new())
    }

    #[test]
    fn one_row_for_the_same_place() {
        let msgs = [inbox(1, 10, "Budget", 0)];
        assert_eq!(rows(&msgs, &[1], &[hit("INBOX", FolderKind::Inbox, 10, "Budget", 0)]), [Row::Msg(1)]);
        // Found by the server only (in an attachment, say): still our copy.
        assert_eq!(rows(&msgs, &[], &[hit("Inbox", FolderKind::Inbox, 10, "Budget", 0)]), [Row::Msg(1)]);
        // Another account's 10 is another message.
        let hits = [hit("INBOX", FolderKind::Inbox, 10, "Budget", 0)];
        assert_eq!(merge(&msgs, &[], &[(Some(1), &hits)], &BTreeSet::new()), [Row::Hit(0, 0)]);
    }

    #[test]
    fn all_mail_has_its_own_numbers() {
        let msgs = [inbox(1, 10, "Budget", 0), inbox(2, 11, "Lunch", 500)];
        // Its 10 is an older mail; our Budget is 812 there.
        let hits = [hit("[Gmail]/All Mail", FolderKind::All, 812, "Budget", 60), hit("[Gmail]/All Mail", FolderKind::All, 10, "Old", -9000)];
        assert_eq!(rows(&msgs, &[1], &hits), [Row::Msg(1), Row::Hit(0, 1)]);
        // Three minutes apart: the next mail with that subject.
        assert_eq!(rows(&msgs, &[1], &[hit("[Gmail]/All Mail", FolderKind::All, 812, "Budget", 180)]), [Row::Hit(0, 0), Row::Msg(1)]);
    }

    #[test]
    fn two_hits_are_two_messages() {
        // Two alerts a few seconds apart; we have the second.
        let msgs = [inbox(1, 11, "Alert", 5)];
        let same_box = [hit("INBOX", FolderKind::Inbox, 11, "Alert", 5), hit("INBOX", FolderKind::Inbox, 10, "Alert", 0)];
        assert_eq!(rows(&msgs, &[1], &same_box), [Row::Msg(1), Row::Hit(0, 1)]);
        let elsewhere = [hit("Work", FolderKind::Other, 4, "Alert", 5), hit("Work", FolderKind::Other, 3, "Alert", 0)];
        assert_eq!(rows(&msgs, &[1], &elsewhere), [Row::Msg(1), Row::Hit(0, 1)]);
        // We have none of Work's, but the same numbers: no confusion.
        assert_eq!(rows(&[inbox(1, 4, "Other", 99)], &[], &elsewhere), [Row::Hit(0, 0), Row::Hit(0, 1)]);
    }

    #[test]
    fn what_was_deleted_stays_away() {
        let mut gone = inbox(1, 10, "Budget", 0);
        gone.folder = Folder::Trash;
        gone.server_box = Some("→Trash".into());
        let hits = [hit("INBOX", FolderKind::Inbox, 10, "Budget", 0)];
        assert!(rows(&[gone.clone()], &[1], &hits).is_empty());
        gone.uid = None;
        gone.server_box = Some("Trash".into());
        assert!(rows(&[gone], &[1], &hits).is_empty());
        // An opened result: its row is the message we made, until it is moved.
        let mut opened = msg_from_hit(hit("Work", FolderKind::Other, 3, "Plan", 0), 7, 0);
        let hits = [hit("Work", FolderKind::Other, 3, "Plan", 0)];
        assert_eq!(rows(&[opened.clone()], &[], &hits), [Row::Msg(7)]);
        opened.folder = Folder::Archive;
        assert!(rows(&[opened], &[], &hits).is_empty());
    }

    #[test]
    fn blocked_senders_and_order() {
        let msgs = [inbox(1, 10, "Budget", 100)];
        let hits = [hit("Work", FolderKind::Other, 1, "New", 200), hit("Work", FolderKind::Other, 2, "Old", -200)];
        assert_eq!(rows(&msgs, &[1], &hits), [Row::Hit(0, 0), Row::Msg(1), Row::Hit(0, 1)]);
        let blocked = BTreeSet::from(["ann@example.com".to_string()]);
        assert!(merge(&msgs, &[1], &[(Some(0), &hits)], &blocked).is_empty());
    }

    #[test]
    fn folder_names() {
        assert_eq!(place_name("Envoy&AOk-s", FolderKind::Other), "Envoyés");
        assert_eq!(place_name("[Gmail]/Tous les messages", FolderKind::All), "Tous les messages");
        assert_eq!(place_name("INBOX.Clients.Soci&AOk-t&AOk-", FolderKind::Other), "Société");
        assert_eq!(place_name("Q&-A", FolderKind::Other), "Q&A");
        assert_eq!(place_name("&ZeVnLIqe-", FolderKind::Other), "日本語");
        assert_eq!(place_name("v1.2 notes", FolderKind::Other), "v1.2 notes");
        // Not modified UTF-7 at all: as it came.
        for odd in ["R&D", "a&!!-b", "&AOkA-"] {
            assert_eq!(place_name(odd, FolderKind::Other), odd);
        }
        assert_eq!(place_name("INBOX", FolderKind::Inbox), "Inbox");
    }

    #[test]
    fn moving_through_the_rows() {
        assert_eq!(step(None, 3, true), Some(0));
        assert_eq!(step(Some(0), 3, true), Some(1));
        assert_eq!(step(Some(2), 3, true), None);
        assert_eq!(step(None, 3, false), Some(2));
        assert_eq!(step(Some(0), 3, false), None);
        assert_eq!(step(None, 0, true), None);
        // Fewer rows than before.
        assert_eq!(step(Some(9), 3, true), None);
        assert_eq!(step(Some(9), 3, false), Some(2));
    }

    #[test]
    fn rows_under_the_field() {
        assert_eq!(entries("", &[]).len(), COMMANDS.len());
        assert!(entries(" ", &[]).iter().all(|e| matches!(e, Entry::Command(_))));
        let many: Vec<usize> = (0..40).collect();
        let rows = entries("sett", &many);
        assert_eq!(rows.len(), MAIL_ROWS + 2);
        assert_eq!(rows[MAIL_ROWS..], [Entry::Command(4), Entry::SearchAll]);
        assert_eq!(entries("zzz", &[]), [Entry::SearchAll]);
    }

    #[test]
    fn all_words_wherever_they_are() {
        let mut m = inbox(1, 1, "Budget 2024", 0);
        m.body = "Réunion jeudi".into();
        let w = |q: &str| q.split_whitespace().map(|w| w.to_lowercase()).collect::<Vec<_>>();
        assert!(has_words(&m, &w("RÉUNION budget ann")));
        assert!(!has_words(&m, &w("budget friday")));
        assert!(!has_words(&m, &[]));
    }

    #[test]
    fn mail_found_by_a_search_is_not_the_mailbox() {
        let old = inbox(1, 10, "Budget", 0);
        let found = msg_from_hit(hit("INBOX", FolderKind::Inbox, 5, "Old", -10), 2, 0);
        let mut sent = msg_from_hit(hit("Sent", FolderKind::Sent, 6, "Re: Old", -5), 3, 0);
        let msgs = [old, found, sent.clone()];
        assert_eq!(cacheable(&msgs, 0).iter().map(|m| m.id).collect::<Vec<_>>(), [1]);
        // The sync must still download them if they come into its window.
        assert_eq!(known_ids(&msgs, 0), (HashSet::from([10]), HashSet::new()));
        assert_eq!(in_inbox(&msgs, 0, 5), None);
        // The server's Inbox window is empty: only our own mail has left it.
        assert_eq!(left_inbox(&msgs, 0, &HashSet::new(), at(-1000), |_| false), [0]);
        assert!(left_inbox(&msgs, 0, &HashSet::new(), at(-1000), |u| u == 10).is_empty());
        sent.found = None;
        assert_eq!(known_ids(&[sent], 0).1, HashSet::from([6]));
    }

    #[test]
    fn archive_is_the_server_archive_folder() {
        let from_server = |id, uid| {
            let mut m = inbox(id, uid, "Archived", 0);
            m.folder = Folder::Archive;
            m.server_box = Some("Archive".into());
            m
        };
        let kept = from_server(1, 7);
        let gone = from_server(2, 8);
        // Archived here: the move is done, the folder gives it a new id at the next sync.
        let mut here = inbox(3, 9, "Archived here", 0);
        here.folder = Folder::Archive;
        here.uid = None;
        here.server_box = Some("Archive".into());
        // Still on its way to the server: left alone.
        let mut moving = here.clone();
        moving.id = 4;
        moving.server_box = Some("→Archive".into());
        let msgs = [kept, gone, here, moving];
        assert_eq!(known_archive(&msgs, 0), HashSet::from([7, 8]));
        assert_eq!(stale_archive(&msgs, 0, "Archive", &HashSet::from([7]), at(-1000)), [1, 2]);
        // Outside the download window nothing is dropped: the sync can't bring it back.
        assert!(stale_archive(&msgs, 0, "Archive", &HashSet::from([7]), at(1000)).is_empty());
    }

    #[test]
    fn changes_go_to_the_folder_of_the_message() {
        assert_eq!(inbox(1, 10, "Budget", 0).server_place(), Some(("INBOX", 10)));
        let mut m = msg_from_hit(hit("[Gmail]/All Mail", FolderKind::All, 10, "Budget", 0), 2, 0);
        assert_eq!(m.server_place(), Some(("[Gmail]/All Mail", 10)));
        // While it moves, and once it has moved, its old number is worth nothing.
        m.server_box = Some("→Trash".into());
        assert_eq!(m.server_place(), None);
        m.server_box = Some("Trash".into());
        m.uid = None;
        assert_eq!(m.server_place(), None);
        // Sent mail of this Mac: changes stay here, as before.
        let mut sent = inbox(3, 6, "Re", 0);
        sent.server_box = Some("Sent".into());
        assert_eq!(sent.server_place(), None);
    }

    // ---- the whole window, driven by hand on the sample mail ----

    struct Window {
        ctx: egui::Context,
        app: App,
        time: f64,
    }

    impl Window {
        fn new() -> Self {
            let ctx = egui::Context::default();
            // With a screenshot path the real settings and mail are never read.
            let mut app = App::new(&ctx, Some(String::new()));
            app.shot_requested = true;
            app.notify_asked = true;
            let mut w = Window { ctx, app, time: 0.0 };
            w.send(vec![]);
            w.send(vec![]);
            w
        }

        fn send(&mut self, events: Vec<egui::Event>) {
            self.time += 0.2;
            let modifiers = events.iter().find_map(|e| if let egui::Event::Key { modifiers, .. } = e { Some(*modifiers) } else { None }).unwrap_or_default();
            let screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1360.0, 860.0)));
            let input = egui::RawInput { screen_rect, time: Some(self.time), events, modifiers, focused: true, ..Default::default() };
            let app = &mut self.app;
            let _ = self.ctx.run(input, |ctx| app.draw(ctx));
        }

        fn key(&mut self, key: Key, modifiers: egui::Modifiers) {
            let event = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
            let mut events = vec![event(true)];
            if modifiers == egui::Modifiers::NONE && key.name().len() == 1 {
                events.push(egui::Event::Text(key.name().to_lowercase()));
            }
            self.send(events);
            self.send(vec![event(false)]);
        }

        fn press(&mut self, key: Key) {
            self.key(key, egui::Modifiers::NONE);
        }

        fn click(&mut self, at: egui::Pos2) {
            self.send(vec![egui::Event::PointerMoved(at)]);
            for pressed in [true, false] {
                self.send(vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]);
                self.send(vec![]);
            }
        }

        fn type_text(&mut self, text: &str) {
            self.send(vec![egui::Event::Text(text.into())]);
        }

        /// The folders, stars and read state of all mail: what a stray shortcut would change.
        fn state(&self) -> Vec<(Folder, bool, bool)> {
            self.app.msgs.iter().map(|m| (m.folder, m.starred, m.unread)).collect()
        }
    }


    #[test]
    fn a_click_on_a_row_opens_it() {
        let mut w = Window::new();
        let field = w.app.find.at.expect("the field is drawn");
        w.click(field.center());
        assert!(w.app.find.open);
        w.type_text("dinner");
        w.send(vec![]);
        assert_eq!(w.app.find.query, "dinner");
        // The first mail row, under the title.
        w.click(pos2(field.left() + 80.0, field.bottom() + 6.0 + 6.0 + 22.0 + 17.0));
        assert!(!w.app.find.open);
        let id = w.app.open.expect("the mail is open");
        assert_eq!(w.app.msgs[w.app.idx(id).unwrap()].subject, "Dinner on Saturday?");
    }

    #[test]
    fn letters_typed_never_act_on_mail() {
        let mut w = Window::new();
        w.app.open_message(3);
        let before = w.state();
        w.key(Key::K, egui::Modifiers::COMMAND);
        assert!(w.app.find.open);
        for k in [Key::A, Key::S, Key::E, Key::J, Key::R, Key::U, Key::C, Key::O, Key::Num2] {
            w.press(k);
        }
        assert_eq!(w.app.find.query, "asejruco2");
        // A letter in the very frame that closes the field.
        let down = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        w.send(vec![down(Key::E), down(Key::Escape)]);
        assert!(!w.app.find.open);
        // Esc closed the field and nothing else.
        assert_eq!(w.app.open, Some(3));
        assert!(!w.app.compose.open);
        assert_eq!(w.state(), before);
        // And the shortcuts are back.
        w.press(Key::Escape);
        assert_eq!(w.app.open, None);
    }

    #[test]
    fn a_click_elsewhere_or_a_second_press_closes() {
        let mut w = Window::new();
        w.key(Key::K, egui::Modifiers::COMMAND);
        w.click(pos2(1200.0, 800.0));
        assert!(!w.app.find.open);
        w.key(Key::K, egui::Modifiers::COMMAND);
        assert!(w.app.find.open);
        w.key(Key::K, egui::Modifiers::COMMAND);
        assert!(!w.app.find.open);
        // The writing screen has no field to open.
        w.press(Key::C);
        w.key(Key::K, egui::Modifiers::COMMAND);
        assert!(w.app.compose.open && !w.app.find.open);
    }

    #[test]
    fn the_results_by_keyboard() {
        let mut w = Window::new();
        w.key(Key::K, egui::Modifiers::COMMAND);
        w.type_text("planning");
        w.press(Key::Enter);
        assert!(w.app.results.is_some() && w.app.open.is_none());
        let rows = w.app.result_rows();
        assert_eq!(rows.len(), 2);
        w.press(Key::J);
        w.press(Key::J);
        w.press(Key::Enter);
        assert_eq!(Some(rows[1]), w.app.open.map(Row::Msg));
        w.press(Key::K);
        assert_eq!(Some(rows[0]), w.app.open.map(Row::Msg));
        w.press(Key::Escape);
        assert!(w.app.open.is_none() && w.app.results.is_some());
        w.press(Key::Escape);
        assert!(w.app.results.is_none());
        // No row of the page is left for a shortcut to act on.
        let before = w.state();
        w.press(Key::E);
        assert_eq!(w.state(), before);
        // Down, Enter in the list under the field opens the row itself.
        w.key(Key::K, egui::Modifiers::COMMAND);
        w.type_text("dinner");
        w.press(Key::ArrowDown);
        w.press(Key::Enter);
        assert!(w.app.open == Some(3) && w.app.results.is_none());
    }

    #[test]
    fn a_result_from_the_server_from_opening_to_undo() {
        let mut w = Window::new();
        let email = w.app.accounts[0].address.clone();
        w.app.start_search("zz".into());
        let mut h = hit("Work", FolderKind::Other, 3, "zz", 0);
        h.email = email.clone();
        let mut all = hit("All", FolderKind::All, 4, "zz 2", -500);
        all.email = email.clone();
        w.app.results.as_mut().unwrap().accounts = vec![AccountSearch { email, hits: vec![h, all], state: SearchState::Searching }];
        w.send(vec![]);
        let lists = w.app.list(View::Bucket(Bucket::Primary), Local::now());
        w.press(Key::J);
        w.press(Key::Enter);
        let id = w.app.open.unwrap();
        assert!(w.app.msgs[w.app.idx(id).unwrap()].headers_only());
        assert_eq!(w.app.list(View::Bucket(Bucket::Primary), Local::now()), lists);
        // No answering a message that isn't here.
        w.press(Key::R);
        assert!(!w.app.compose.open);
        w.press(Key::A);
        assert!(w.app.open.is_none() && w.app.results.is_some());
        assert_eq!(*w.app.result_rows(), [Row::Hit(0, 1)]);
        // Leaving the page keeps it as long as Undo may ask for it.
        w.press(Key::Escape);
        assert!(w.app.idx(id).is_some() && w.app.results.is_none());
        let undo = w.app.toast.as_mut().and_then(|t| t.undo.take()).unwrap();
        w.app.undo(undo);
        w.send(vec![]);
        assert!(w.app.idx(id).is_none());
        assert!(w.app.msgs.iter().all(|m| m.found.is_none()));
    }

    #[test]
    fn a_downloaded_result_reads_and_answers_like_any_mail() {
        let mut w = Window::new();
        let email = "me@example.com";
        w.app.cfg.accounts = vec![serde_json::from_str(r#"{"email":"me@example.com","host":"h","port":993,"username":"u"}"#).unwrap()];
        let mut m = msg_from_hit(hit("Work", FolderKind::Other, 3, "Plan", 0), 900, 0);
        // Already read: opening it has nothing to tell a server.
        m.unread = false;
        w.app.msgs.push(m);
        w.app.open = Some(900);
        let raw = "From: Ann <ann@example.com>\r\nTo: me@example.com\r\nSubject: Plan\r\nMessage-ID: <real@example.com>\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nThe whole plan\r\n--b\r\nContent-Type: application/pdf; name=plan.pdf\r\nContent-Disposition: attachment; filename=plan.pdf\r\n\r\nx\r\n--b--\r\n";
        let full = |subject: &str| sync::Fetched {
            uid: 3,
            from_name: "Ann".into(),
            from_addr: "ann@example.com".into(),
            to: email.into(),
            subject: subject.into(),
            body: "The whole plan".into(),
            received: at(0),
            seen: true,
            flagged: false,
            bulk: false,
            raw: std::sync::Arc::new(raw.as_bytes().to_vec()),
            invite: None,
        };
        let get = |w: &Window| w.app.msgs[w.app.idx(900).unwrap()].clone();
        // The server answers with another message, or for another folder: not taken.
        w.app.found_arrived(email, "Work", 3, Ok(full("Something else")));
        assert!(get(&w).headers_only() && matches!(w.app.sources.get(&900), Some(Some(_))));
        w.app.sources.clear();
        w.app.found_arrived(email, "INBOX", 3, Ok(full("Plan")));
        assert!(get(&w).headers_only());
        w.app.found_arrived(email, "Work", 3, Ok(full("Plan")));
        let m = get(&w);
        assert!(!m.headers_only() && !w.app.sources.contains_key(&900));
        let source = source_of(&m);
        let parsed = mail_parser::MessageParser::default().parse(&source).unwrap();
        assert_eq!(parsed.message_id(), Some("real@example.com"));
        assert_eq!(parsed.attachments().next().and_then(|a| a.attachment_name()), Some("plan.pdf"));
        w.app.open_reply(900);
        assert!(w.app.compose.open && w.app.compose.reply_to == Some(900));
        w.app.set_mode(ReplyMode::Forward, &m);
        assert!(w.app.compose.body.contains("The whole plan"));
        // Kept while it is being answered, and no longer.
        w.app.open = None;
        w.app.drop_found();
        assert!(w.app.idx(900).is_some());
        w.app.compose = Compose::default();
        w.app.drop_found();
        assert!(w.app.idx(900).is_none());
    }

    #[test]
    fn the_page_keeps_its_place() {
        let mut w = Window::new();
        let email = w.app.accounts[0].address.clone();
        w.app.start_search("zz".into());
        w.app.results.as_mut().unwrap().accounts = vec![AccountSearch { email: email.clone(), hits: made_up_hits(&email, "zz"), state: SearchState::Searching }];
        w.send(vec![egui::Event::PointerMoved(pos2(600.0, 500.0))]);
        let wheel = || egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -900.0), modifiers: Default::default() };
        w.send(vec![wheel()]);
        for _ in 0..20 {
            w.send(vec![]);
        }
        // What is under the pointer says where the page is.
        let under = |w: &mut Window| {
            w.click(pos2(600.0, 500.0));
            let m = &w.app.msgs[w.app.idx(w.app.open.expect("a row is there")).unwrap()];
            let uid = m.uid.unwrap();
            w.press(Key::Escape);
            uid
        };
        let first = under(&mut w);
        assert!(first > 15, "scrolled: {first}");
        assert_eq!(under(&mut w), first);
        // The field opened over the page, and closed.
        w.key(Key::K, egui::Modifiers::COMMAND);
        w.send(vec![]);
        w.press(Key::Escape);
        assert!(w.app.results.is_some());
        assert_eq!(under(&mut w), first);
    }

    #[test]
    fn mail_in_all_mail_is_not_archived() {
        let mut w = Window::new();
        w.app.msgs.push(msg_from_hit(hit("All", FolderKind::All, 4, "zz", 0), 900, 0));
        w.app.open = Some(900);
        w.press(Key::E);
        w.press(Key::A);
        assert_eq!(w.app.open, Some(900));
        assert!(!w.app.msgs[w.app.idx(900).unwrap()].moved_away());
    }

    #[test]
    fn an_answer_only_touches_its_own_folder() {
        let mut w = Window::new();
        let acc = serde_json::from_str(r#"{"email":"me@example.com","host":"h","port":993,"username":"u"}"#).unwrap();
        let mut ours = inbox(901, 7, "Ours", 0);
        let mut other = msg_from_hit(hit("Work", FolderKind::Other, 7, "Other", 0), 902, 0);
        for m in [&mut ours, &mut other] {
            m.folder = Folder::Trash;
            m.server_box = Some("→Trash".into());
        }
        w.app.msgs = vec![ours, other];
        w.app.cfg.accounts = vec![acc];
        let moved = sync::Change::Move(sync::Dest::Trash);
        w.app.change_done("me@example.com", "Work", vec![7], moved, Some("no".into()), 0.0);
        assert_eq!((w.app.msgs[0].folder, w.app.msgs[0].uid), (Folder::Trash, Some(7)));
        assert_eq!(w.app.msgs[0].server_box.as_deref(), Some("→Trash"));
        // Refused: back where it was found, and ready for another try.
        assert_eq!(w.app.msgs[1].server_place(), Some(("Work", 7)));
        assert!(!w.app.msgs[1].moved_away());
        w.app.change_done("me@example.com", "INBOX", vec![7], moved, None, 0.0);
        assert_eq!(w.app.msgs[0].uid, None);
        assert_eq!(w.app.msgs[1].uid, Some(7));
    }

    #[test]
    fn status_in_plain_words() {
        let done = |total, shown| status_text(&SearchState::Done { total, shown, note: None }, shown);
        assert_eq!(done(1312, 200), "200 shown of 1,312");
        assert_eq!(done(42, 42), "42 found");
        assert_eq!(done(0, 0), "Nothing found");
        assert_eq!(status_text(&SearchState::Searching, 0), "Searching…");
    }
}
