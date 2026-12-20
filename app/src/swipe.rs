//! Reader gestures, tried out in examples/swipe_lab.rs.
//!
//! - Swipe right: Archive (the dark band shows on the left).
//! - Swipe left: Read, the mail stays in Read (the green band shows on the right).
//! - Both bring the next message.
//! - ⌘ + scroll down: the next message. ⌘ + scroll up: the previous one. From anywhere in the
//!   message: plain scrolling only reads, it never changes message.
//!
//! On the trackpad nothing depends on time: macOS says when the fingers touch, move, rest and
//! lift, and when the momentum starts. The action goes when the fingers lift past the threshold;
//! lifted before it, the card comes back; a pause does nothing; momentum never moves the card.
//! A mouse has no phases: Shift + wheel swipes, and the gesture ends after a short silence.

use crate::icons::{self, Icon};
use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Rounding, Shape, Stroke, Vec2};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const T_SIDE: f32 = 110.0;
const T_PULL: f32 = 160.0;
const WHEEL_IDLE: f64 = 0.32;
/// How much of the movement still moves the card past the threshold.
const RESIST: f32 = 0.75;
const ARCHIVE_INK: Color32 = Color32::from_rgb(0x1C, 0x1C, 0x1E);

// NSEventPhase
const P_BEGAN: u64 = 1;
const P_CHANGED: u64 = 4;
const P_ENDED: u64 = 8;
const P_CANCELLED: u64 = 16;
const P_MAYBEGIN: u64 = 32;

#[derive(Clone, Copy, Debug)]
pub struct Ev {
    dx: f32,
    dy: f32,
    phase: u64,
    mom: u64,
    precise: bool,
    shift: bool,
    cmd: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Out {
    Archive,
    Read,
    Next,
    Prev,
}

#[derive(Clone, Copy, PartialEq)]
enum Axis {
    None,
    H,
    V,
}

#[derive(Clone, Copy, PartialEq)]
enum Zone {
    None,
    PreLeft,
    Read,
    PreRight,
    Archive,
}

/// What the reader knows this frame.
pub struct Ctx<'a> {
    pub card_w: f32,
    pub next: Option<&'a str>,
    pub prev: Option<&'a str>,
    pub allow_archive: bool,
    pub allow_read: bool,
    /// A menu, a popup or a dialog is over the reader.
    pub covered: bool,
}

pub struct Swipe {
    q: Arc<Mutex<Vec<Ev>>>,
    active: Arc<AtomicBool>,
    #[cfg(target_os = "macos")]
    _monitor: Option<objc2::rc::Retained<objc2::runtime::AnyObject>>,
    shown: bool,

    axis: Axis,
    touching: bool,
    raw: f32,
    over: f32,
    pull: i32,
    wheel_active: bool,
    wheel_last: f64,
    zone: Zone,
    pop: f32,
    pending: Option<Out>,
    allow_archive: bool,
    allow_read: bool,
    next_subject: String,
    prev_subject: String,

    dx: f32,
    dx_target: f32,
    dy: f32,

    /// Filled by the reader from its scroll area, read on the next frame.
    pub at_top: bool,
    pub at_bottom: bool,
    pub content_h: f32,
}

impl Swipe {
    pub fn new(ctx: &egui::Context) -> Self {
        let q = Arc::new(Mutex::new(Vec::new()));
        let active = Arc::new(AtomicBool::new(false));
        #[cfg(target_os = "macos")]
        let monitor = mac::install(q.clone(), active.clone(), ctx.clone());
        #[cfg(not(target_os = "macos"))]
        let _ = ctx;
        Self {
            q,
            active,
            #[cfg(target_os = "macos")]
            _monitor: monitor,
            shown: false,
            axis: Axis::None,
            touching: false,
            raw: 0.0,
            over: 0.0,
            pull: 0,
            wheel_active: false,
            wheel_last: 0.0,
            zone: Zone::None,
            pop: 0.0,
            pending: None,
            allow_archive: true,
            allow_read: true,
            next_subject: String::new(),
            prev_subject: String::new(),
            dx: 0.0,
            dx_target: 0.0,
            dy: 0.0,
            at_top: true,
            at_bottom: true,
            content_h: 0.0,
        }
    }

    /// At the start of every frame. When the reader was not drawn last frame, what came in
    /// meanwhile is dropped and the card is home.
    pub fn begin_frame(&mut self) {
        if !self.shown {
            if let Ok(mut v) = self.q.lock() {
                v.clear();
            }
            self.reset();
            self.dx = 0.0;
            self.dy = 0.0;
        }
        self.shown = false;
        self.active.store(false, Ordering::Relaxed);
    }

    /// The card's offset from its place.
    pub fn offset(&self) -> Vec2 {
        Vec2::new(self.dx, self.dy)
    }

    /// The next message comes in, from the side opposite to where the last one left.
    pub fn enter(&mut self, out: Out, card_w: f32) {
        self.reset();
        match out {
            Out::Archive => self.dx = -(card_w + 80.0),
            Out::Read => self.dx = card_w + 80.0,
            Out::Next => self.dy = 90.0,
            Out::Prev => self.dy = -90.0,
        }
        self.dx_target = 0.0;
    }

    fn reset(&mut self) {
        self.axis = Axis::None;
        self.touching = false;
        self.raw = 0.0;
        self.dx_target = 0.0;
        self.over = 0.0;
        self.pull = 0;
        self.wheel_active = false;
        self.zone = Zone::None;
        self.pending = None;
    }

    /// Read what macOS sent and move the card. Returns the action to take now.
    pub fn frame(&mut self, ctx: &egui::Context, r: Ctx) -> Option<Out> {
        self.shown = true;
        self.active.store(!r.covered, Ordering::Relaxed);
        self.allow_archive = r.allow_archive;
        self.allow_read = r.allow_read;
        self.next_subject = r.next.unwrap_or_default().to_string();
        self.prev_subject = r.prev.unwrap_or_default().to_string();
        let (now, dt) = ctx.input(|i| (i.time, i.stable_dt.min(0.05)));

        let evs: Vec<Ev> = self.q.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default();
        let mut out = None;
        if r.covered {
            if self.pending.is_none() {
                self.reset();
            }
        } else {
            for e in evs {
                if let Some(o) = self.handle(e, now, r.next.is_some(), r.prev.is_some(), r.card_w) {
                    out = Some(o);
                }
            }
            if self.wheel_active && now - self.wheel_last > WHEEL_IDLE {
                self.wheel_active = false;
                if let Some(o) = self.release(r.card_w) {
                    out = Some(o);
                }
            }
        }

        let k = 1.0 - (-dt * 14.0).exp();
        let dragging = self.axis == Axis::H && (self.touching || self.wheel_active);
        if !dragging {
            self.dx += (self.dx_target - self.dx) * k;
        }
        self.dy -= self.dy * k;
        self.pop = (self.pop - dt * 4.0).max(0.0);
        if let Some(p) = self.pending {
            if (self.dx - self.dx_target).abs() < 4.0 {
                self.pending = None;
                out = Some(p);
            }
        }
        if (self.dx - self.dx_target).abs() > 0.5 || self.dy.abs() > 0.5 || self.pop > 0.0 || self.wheel_active || self.pending.is_some() {
            ctx.request_repaint();
        }
        out
    }

    fn resist(&self, v: f32) -> f32 {
        let lim = T_SIDE + 30.0;
        let a = v.abs();
        v.signum() * if a <= lim { a } else { lim + (a - lim) * RESIST }
    }

    fn zone_of(&self, v: f32) -> Zone {
        if v < 0.0 {
            if self.allow_read && -v >= T_SIDE { Zone::Read } else { Zone::PreLeft }
        } else if v > 0.0 {
            if self.allow_archive && v >= T_SIDE { Zone::Archive } else { Zone::PreRight }
        } else {
            Zone::None
        }
    }

    fn begin(&mut self) {
        self.axis = Axis::None;
    }

    fn feed_h(&mut self, h: f32) {
        if self.pending.is_some() {
            return;
        }
        self.raw += h;
        self.dx = self.resist(self.raw);
        self.dx_target = self.dx;
        let z = self.zone_of(self.raw);
        if z != self.zone {
            if matches!(z, Zone::Read | Zone::Archive) {
                #[cfg(target_os = "macos")]
                mac::haptic();
                self.pop = 1.0;
            }
            self.zone = z;
        }
    }

    /// `v` > 0: further down. Only ⌘ + scroll changes message; plain scrolling reads.
    fn feed_v(&mut self, v: f32, cmd: bool, can_next: bool, can_prev: bool) {
        if self.pull == 0 && cmd {
            if v > 0.0 && can_next {
                self.pull = 1;
            } else if v < 0.0 && can_prev {
                self.pull = -1;
            }
        }
        if self.pull != 0 {
            self.over = (self.over + v * self.pull as f32).clamp(0.0, T_PULL * 1.6);
        }
    }

    fn release(&mut self, card_w: f32) -> Option<Out> {
        let mut out = None;
        match self.axis {
            Axis::H => {
                let v = self.raw;
                self.raw = 0.0;
                self.dx_target = 0.0;
                match self.zone_of(v) {
                    Zone::Read => {
                        self.pending = Some(Out::Read);
                        self.dx_target = -(card_w + 80.0);
                    }
                    Zone::Archive => {
                        self.pending = Some(Out::Archive);
                        self.dx_target = card_w + 80.0;
                    }
                    _ => {}
                }
                self.zone = Zone::None;
            }
            Axis::V => {
                if self.pull != 0 && self.over >= T_PULL {
                    out = Some(if self.pull > 0 { Out::Next } else { Out::Prev });
                }
                self.pull = 0;
                self.over = 0.0;
            }
            Axis::None => {}
        }
        self.axis = Axis::None;
        out
    }

    fn handle(&mut self, e: Ev, now: f64, can_next: bool, can_prev: bool, card_w: f32) -> Option<Out> {
        if e.phase != 0 || e.mom != 0 {
            // Momentum: the fingers are off. It scrolls the text (egui gets it), nothing else.
            if e.mom != 0 {
                return None;
            }
            match e.phase {
                P_MAYBEGIN | P_BEGAN => {
                    self.touching = true;
                    self.begin();
                }
                P_CHANGED => {
                    if self.axis == Axis::None && (e.dx != 0.0 || e.dy != 0.0) {
                        self.axis = if e.dx.abs() > e.dy.abs() { Axis::H } else { Axis::V };
                    }
                    match self.axis {
                        Axis::H => self.feed_h(e.dx),
                        Axis::V => self.feed_v(-e.dy, e.cmd, can_next, can_prev),
                        Axis::None => {}
                    }
                }
                P_ENDED => {
                    self.touching = false;
                    return self.release(card_w);
                }
                P_CANCELLED => {
                    self.touching = false;
                    self.raw = 0.0;
                    self.dx_target = 0.0;
                    self.zone = Zone::None;
                    self.pull = 0;
                    self.over = 0.0;
                    self.axis = Axis::None;
                }
                _ => {}
            }
            None
        } else {
            let k = if e.precise { 1.0 } else { 12.0 };
            let (mut h, mut v) = (e.dx * k, e.dy * k);
            if e.shift && v.abs() > h.abs() {
                h = v;
                v = 0.0;
            }
            if !self.wheel_active {
                self.begin();
                self.axis = if h.abs() > v.abs() { Axis::H } else { Axis::V };
                self.wheel_active = true;
            }
            self.wheel_last = now;
            match self.axis {
                Axis::H => self.feed_h(h),
                Axis::V => self.feed_v(-v, e.cmd, can_next, can_prev),
                Axis::None => {}
            }
            None
        }
    }

    /// The band behind the card, with the action it will take. Paint before the card.
    pub fn paint_lane(&self, p: &Painter, card: Rect, faint: Color32, muted: Color32, green: Color32) {
        if self.dx.abs() <= 1.0 {
            return;
        }
        let z = match self.pending {
            Some(Out::Archive) => Zone::Archive,
            Some(Out::Read) => Zone::Read,
            _ if self.raw != 0.0 => self.zone_of(self.raw),
            // Coming back: the band stays grey.
            _ => if self.dx < 0.0 { Zone::PreLeft } else { Zone::PreRight },
        };
        let (fill, fg) = match z {
            Zone::Read => (green, Color32::WHITE),
            Zone::Archive => (ARCHIVE_INK, Color32::WHITE),
            _ => (faint, muted),
        };
        p.rect_filled(card, Rounding::same(18.0), fill);
        let a = self.dx.abs();
        let off = ((a - 96.0) / 2.0).max(8.0) + 48.0;
        // Swipe left uncovers the right side, and the other way round.
        let cx = if self.dx < 0.0 { card.right() - off } else { card.left() + off };
        let fg = fg.gamma_multiply((a / 24.0).min(1.0));
        let c = Pos2::new(cx, card.center().y.min(card.top() + 220.0));
        let (icon, label) = if self.dx < 0.0 { (Icon::CheckCircle, "Read · next") } else { (Icon::Archive, "Archive") };
        let sc = 1.0 + 0.28 * (self.pop * std::f32::consts::PI).sin().max(0.0);
        if fill != faint {
            p.circle_filled(c, 24.0 * sc, Color32::from_white_alpha(50));
        }
        icons::draw(p, Rect::from_center_size(c, Vec2::splat(20.0 * sc)), icon, fg);
        p.text(c + Vec2::new(0.0, 38.0), Align2::CENTER_CENTER, label, FontId::proportional(13.0), fg);
    }

    /// The pill that fills while pulling past the end (or the top). Paint after the card.
    pub fn paint_peek(&self, p: &Painter, col: Rect, card_bg: Color32, ink: Color32, blue: Color32) {
        if self.pull == 0 || self.over <= 0.0 {
            return;
        }
        let subject = if self.pull > 0 { &self.next_subject } else { &self.prev_subject };
        let prog = (self.over / T_PULL).min(1.0);
        let mut s: String = subject.chars().take(60).collect();
        if subject.chars().count() > 60 {
            s.push('…');
        }
        // No next message: the pull leads back to the list.
        let txt = if s.is_empty() { "Back to the list".to_string() } else { format!("{} · {}", if self.pull > 0 { "Next" } else { "Previous" }, s) };
        let g = p.layout_no_wrap(txt, FontId::proportional(13.5), ink);
        let size = Vec2::new(g.size().x + 54.0, 38.0);
        let cy = if self.pull > 0 { col.bottom() - 30.0 } else { col.top() + 30.0 };
        let r = Rect::from_center_size(Pos2::new(col.center().x, cy), size);
        p.add(crate::soft_shadow().as_shape(r, Rounding::same(19.0)));
        p.rect_filled(r, 19.0, card_bg);
        if prog >= 1.0 {
            p.rect_stroke(r, 19.0, Stroke::new(2.0, blue));
        }
        let c = Pos2::new(r.left() + 21.0, r.center().y);
        p.circle_stroke(c, 9.0, Stroke::new(3.0, ink.gamma_multiply(0.12)));
        let n = 40;
        let pts: Vec<Pos2> = (0..=n)
            .map(|i| {
                let a = -std::f32::consts::FRAC_PI_2 + prog * std::f32::consts::TAU * i as f32 / n as f32;
                c + Vec2::new(a.cos() * 9.0, a.sin() * 9.0)
            })
            .collect();
        p.add(Shape::line(pts, Stroke::new(3.0, if prog >= 1.0 { blue } else { ink })));
        p.galley(Pos2::new(r.left() + 38.0, r.center().y - g.size().y / 2.0), g, ink);
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::{Ev, P_BEGAN, P_CHANGED, P_MAYBEGIN};
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{
        NSEvent, NSEventMask, NSEventModifierFlags, NSHapticFeedbackManager, NSHapticFeedbackPattern,
        NSHapticFeedbackPerformanceTime, NSHapticFeedbackPerformer,
    };
    use std::cell::Cell;
    use std::ptr::NonNull;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    /// Sees every scroll of the app before egui or the HTML view does. While the reader is on
    /// screen it keeps a copy, and it keeps sideways gestures to itself: the text under the
    /// card must not slide too.
    pub fn install(q: Arc<Mutex<Vec<Ev>>>, active: Arc<AtomicBool>, ctx: eframe::egui::Context) -> Option<Retained<AnyObject>> {
        // 0: not decided, 1: sideways, 2: up and down, 3: ⌘ + up and down (changes message,
        // so the text must not scroll). Momentum keeps the last gesture's.
        let lock = Cell::new(0u8);
        let block = RcBlock::new(move |ev: NonNull<NSEvent>| -> *mut NSEvent {
            let e = unsafe { ev.as_ref() };
            let item = Ev {
                dx: e.scrollingDeltaX() as f32,
                dy: e.scrollingDeltaY() as f32,
                phase: e.phase().0 as u64,
                mom: e.momentumPhase().0 as u64,
                precise: e.hasPreciseScrollingDeltas(),
                shift: e.modifierFlags().contains(NSEventModifierFlags::Shift),
                cmd: e.modifierFlags().contains(NSEventModifierFlags::Command),
            };
            let on = active.load(Ordering::Relaxed);
            let swallow = if item.phase != 0 || item.mom != 0 {
                if item.phase == P_BEGAN || item.phase == P_MAYBEGIN {
                    lock.set(0);
                }
                if item.phase == P_CHANGED && lock.get() == 0 && (item.dx != 0.0 || item.dy != 0.0) {
                    lock.set(if item.dx.abs() > item.dy.abs() { 1 } else if item.cmd { 3 } else { 2 });
                }
                on && (lock.get() == 1 || lock.get() == 3)
            } else {
                on && (item.shift || item.cmd || item.dx.abs() > item.dy.abs())
            };
            if on {
                if let Ok(mut v) = q.lock() {
                    v.push(item);
                }
                ctx.request_repaint();
            }
            if swallow { std::ptr::null_mut() } else { ev.as_ptr() }
        });
        unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::ScrollWheel, &block) }
    }

    pub fn haptic() {
        NSHapticFeedbackManager::defaultPerformer()
            .performFeedbackPattern_performanceTime(NSHapticFeedbackPattern::Alignment, NSHapticFeedbackPerformanceTime::Now);
    }
}
