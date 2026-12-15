//! swipe_lab — fenêtre de test des gestes de la vue lecture.
//!
//!     cargo run --example swipe_lab
//!
//! Le geste ne dépend d'aucune minuterie au trackpad : macOS dit quand les doigts
//! se posent, bougent, s'arrêtent, se lèvent, et quand l'inertie commence.
//! - doigts levés après le seuil  -> l'action part
//! - doigts levés avant le seuil  -> la carte revient
//! - pause (doigts posés)         -> rien
//! - inertie                      -> ignorée pour le geste horizontal

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Shape, Stroke, Vec2};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug)]
struct Ev {
    dx: f32,
    dy: f32,
    phase: u64,
    mom: u64,
    precise: bool,
    shift: bool,
    t: f64,
}

// NSEventPhase
const P_BEGAN: u64 = 1;
const P_STATIONARY: u64 = 2;
const P_CHANGED: u64 = 4;
const P_ENDED: u64 = 8;
const P_CANCELLED: u64 = 16;
const P_MAYBEGIN: u64 = 32;

fn phase_name(p: u64) -> &'static str {
    match p {
        0 => "—",
        P_BEGAN => "posés",
        P_STATIONARY => "pause",
        P_CHANGED => "bouge",
        P_ENDED => "levés",
        P_CANCELLED => "annulé",
        P_MAYBEGIN => "contact",
        _ => "?",
    }
}
fn mom_name(p: u64) -> &'static str {
    match p {
        0 => "—",
        P_BEGAN => "début",
        P_CHANGED => "en cours",
        P_ENDED => "fin",
        P_CANCELLED => "coupée",
        _ => "?",
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::Ev;
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{
        NSEvent, NSEventMask, NSEventModifierFlags, NSHapticFeedbackManager,
        NSHapticFeedbackPattern, NSHapticFeedbackPerformanceTime, NSHapticFeedbackPerformer,
    };
    use std::ptr::NonNull;
    use std::sync::{Arc, Mutex};

    /// Écoute tous les défilements de l'app, avec leur phase.
    pub fn install(q: Arc<Mutex<Vec<Ev>>>, ctx: eframe::egui::Context) -> Option<Retained<AnyObject>> {
        let block = RcBlock::new(move |ev: NonNull<NSEvent>| -> *mut NSEvent {
            let e = unsafe { ev.as_ref() };
            let item = Ev {
                dx: e.scrollingDeltaX() as f32,
                dy: e.scrollingDeltaY() as f32,
                phase: e.phase().0 as u64,
                mom: e.momentumPhase().0 as u64,
                precise: e.hasPreciseScrollingDeltas(),
                shift: e.modifierFlags().contains(NSEventModifierFlags::Shift),
                t: e.timestamp(),
            };
            if let Ok(mut v) = q.lock() {
                v.push(item);
            }
            ctx.request_repaint();
            ev.as_ptr()
        });
        unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::ScrollWheel, &block) }
    }

    pub fn haptic() {
        NSHapticFeedbackManager::defaultPerformer().performFeedbackPattern_performanceTime(
            NSHapticFeedbackPattern::Alignment,
            NSHapticFeedbackPerformanceTime::Now,
        );
    }
}

#[cfg(not(target_os = "macos"))]
mod mac {
    pub fn haptic() {}
}

// ---------------------------------------------------------------- réglages

#[derive(Clone, Copy)]
struct Settings {
    t1: f32,
    t2: f32,
    tv: f32,
    idle_wheel: f32,
    resist: f32,
}
const DEFAULTS: Settings = Settings { t1: 110.0, t2: 140.0, tv: 160.0, idle_wheel: 320.0, resist: 25.0 };

// ---------------------------------------------------------------- données

#[derive(Clone)]
struct Msg {
    from: &'static str,
    init: &'static str,
    col: Color32,
    mail: &'static str,
    time: &'static str,
    subject: &'static str,
    chip: &'static str,
    unread: bool,
    body: String,
}

fn seed() -> Vec<Msg> {
    let long: Vec<String> = (0..16)
        .map(|i| {
            [
                format!("Point {} — Nous avons relu le planning. La maquette doit partir avant vendredi.", i + 1),
                "Le client veut une version plus courte de l’introduction. Il garde la musique actuelle.".into(),
                "Pour le tournage, on prend le studio B. Il est libre le jeudi matin.".into(),
                "Les fichiers source restent dans le dossier partagé. Ne les renomme pas.".into(),
            ][i % 4]
                .clone()
        })
        .collect();
    vec![
        Msg { from: "Atelier Céramique", init: "A", col: Color32::from_rgb(0xC2, 0x73, 0x3A), mail: "bonjour@atelier-ceramique.fr", time: "09:12", subject: "Votre commande est prête", chip: "Updates", unread: true,
              body: "Bonjour,\n\nVotre commande n° 4821 est prête. Vous pouvez la retirer à l’atelier du mardi au samedi, de 10 h à 18 h.\n\nÀ bientôt,\nL’équipe de l’atelier".into() },
        Msg { from: "Marie Dupont", init: "M", col: Color32::from_rgb(0x7A, 0x5A, 0xF8), mail: "marie.dupont@example.com", time: "10:40", subject: "Notes de la réunion de lundi", chip: "Primary", unread: true,
              body: format!("{}\n\nBonne journée,\nMarie", long.join("\n\n")) },
        Msg { from: "Typo Hebdo", init: "T", col: Color32::from_rgb(0x1F, 0x8A, 0x70), mail: "lettre@typo-hebdo.fr", time: "11:05", subject: "Cinq fontes pour l’hiver", chip: "Promotions", unread: true,
              body: "Cette semaine, cinq familles à essayer pour vos titres.\n\n1. Une grotesque étroite, pour les affiches.\n2. Une didone avec de vrais contrastes.\n3. Une mono, pour le code et les légendes.\n4. Une humane, pour le texte long.\n5. Une display, pour un seul mot à la fois.".into() },
        Msg { from: "Super Gagnant", init: "S", col: Color32::from_rgb(0xD6, 0x00, 0x9B), mail: "winner@promo-xyz.biz", time: "12:35", subject: "Vous avez gagné un téléphone !!!", chip: "Other", unread: true,
              body: "FÉLICITATIONS !!!\n\nVous êtes le 1 000 000e visiteur.\nCliquez vite pour recevoir votre cadeau.".into() },
        Msg { from: "GitHub", init: "G", col: Color32::from_rgb(0x24, 0x29, 0x2f), mail: "notifications@github.com", time: "13:02", subject: "[mailchat] CI passed on main", chip: "Updates", unread: true,
              body: "All checks have passed.\n\nWorkflow « release » on main.\nDuration: 4 min 12 s.".into() },
    ]
}

// ---------------------------------------------------------------- état

#[derive(Clone, Copy, PartialEq, Debug)]
enum Zone {
    None,
    PreLeft,
    Archive,
    Spam,
    PreRight,
}
#[derive(Clone, Copy, PartialEq)]
enum Axis {
    None,
    H,
    V,
}
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Archive,
    Spam,
}
enum Undo {
    Removed { msg: Msg, index: usize, kind: Kind },
}

/// Archiver : glisser à gauche (bande à droite). Spam : glisser à droite (bande à gauche).
fn side(k: Kind) -> f32 {
    if k == Kind::Archive { -1.0 } else { 1.0 }
}

const BG: Color32 = Color32::from_rgb(0xF3, 0xF1, 0xEE);
const INK: Color32 = Color32::from_rgb(0x1d, 0x1b, 0x19);
const MUTE: Color32 = Color32::from_rgb(0x8a, 0x85, 0x7e);
const LINE: Color32 = Color32::from_rgb(0xe7, 0xe3, 0xde);
const GREY: Color32 = Color32::from_rgb(0xE4, 0xE0, 0xDA);
const GREEN: Color32 = Color32::from_rgb(0x2E, 0x9E, 0x5B);
const RED: Color32 = Color32::from_rgb(0xD9, 0x3A, 0x3A);
const BLUE: Color32 = Color32::from_rgb(0x2B, 0x5B, 0xF2);
const CHIP: Color32 = Color32::from_rgb(0xF1, 0xEF, 0xEC);

struct Lab {
    q: Arc<Mutex<Vec<Ev>>>,
    #[cfg(target_os = "macos")]
    _monitor: Option<objc2::rc::Retained<objc2::runtime::AnyObject>>,
    s: Settings,
    msgs: Vec<Msg>,
    idx: usize,
    undo: Vec<Undo>,

    // geste
    axis: Axis,
    touching: bool,
    raw: f32,
    over: f32,
    pull: i32,
    started_bottom: bool,
    started_top: bool,
    wheel_active: bool,
    wheel_last: f64,
    zone: Zone,
    pop: f32,

    // affichage
    dx: f32,
    dx_target: f32,
    dy: f32,
    pending: Option<Kind>,
    scroll_y: f32,
    scroll_max: f32,
    card_w: f32,
    toast: Option<(String, f64)>,

    // lecture des valeurs
    source: &'static str,
    last_phase: u64,
    last_mom: u64,
    ignored: u32,
    log: VecDeque<String>,
}

impl Lab {
    fn new(cc: &eframe::CreationContext) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::light());
        let q = Arc::new(Mutex::new(Vec::new()));
        #[cfg(target_os = "macos")]
        let monitor = mac::install(q.clone(), cc.egui_ctx.clone());
        let msgs = seed();
        Self {
            q,
            #[cfg(target_os = "macos")]
            _monitor: monitor,
            s: DEFAULTS,
            msgs,
            idx: 0,
            undo: vec![],
            axis: Axis::None,
            touching: false,
            raw: 0.0,
            over: 0.0,
            pull: 0,
            started_bottom: false,
            started_top: false,
            wheel_active: false,
            wheel_last: 0.0,
            zone: Zone::None,
            pop: 0.0,
            dx: 0.0,
            dx_target: 0.0,
            dy: 0.0,
            pending: None,
            scroll_y: 0.0,
            scroll_max: 0.0,
            card_w: 900.0,
            toast: None,
            source: "—",
            last_phase: 0,
            last_mom: 0,
            ignored: 0,
            log: VecDeque::new(),
        }
    }

    fn at_bottom(&self) -> bool {
        self.scroll_y >= self.scroll_max - 1.0
    }
    fn at_top(&self) -> bool {
        self.scroll_y <= 0.5
    }

    fn resist(&self, v: f32) -> f32 {
        let lim = if v < 0.0 { self.s.t1 + 30.0 } else { self.s.t2 + 30.0 };
        let a = v.abs();
        let k = 1.0 - self.s.resist / 100.0;
        v.signum() * if a <= lim { a } else { lim + (a - lim) * k }
    }

    fn zone_of(&self, v: f32) -> Zone {
        let a = v.abs();
        if v < 0.0 {
            if a >= self.s.t1 { Zone::Archive } else { Zone::PreLeft }
        } else if v > 0.0 {
            if a >= self.s.t2 { Zone::Spam } else { Zone::PreRight }
        } else {
            Zone::None
        }
    }

    fn set_raw(&mut self, v: f32) {
        self.raw = v;
        self.dx = self.resist(v);
        self.dx_target = self.dx;
        let z = self.zone_of(v);
        if z != self.zone {
            if matches!(z, Zone::Archive | Zone::Spam) {
                mac::haptic();
                self.pop = 1.0;
            }
            self.zone = z;
        }
    }

    fn begin(&mut self) {
        self.axis = Axis::None;
        self.started_bottom = self.at_bottom();
        self.started_top = self.at_top();
    }

    fn feed_h(&mut self, h: f32) {
        if self.msgs.is_empty() || self.pending.is_some() {
            return;
        }
        self.set_raw(self.raw + h);
    }

    fn feed_v(&mut self, v: f32) {
        // v > 0 : on lit plus bas
        if self.pull == 0 {
            if self.started_bottom && v > 0.0 && self.idx + 1 < self.msgs.len() {
                self.pull = 1;
            } else if self.started_top && v < 0.0 && self.idx > 0 {
                self.pull = -1;
            }
        }
        if self.pull != 0 {
            self.over = (self.over + v * self.pull as f32).clamp(0.0, self.s.tv * 1.6);
        } else {
            self.scroll_y = (self.scroll_y + v).clamp(0.0, self.scroll_max);
        }
    }

    /// Doigts levés (trackpad) ou fin de molette.
    fn release(&mut self) {
        match self.axis {
            Axis::H => {
                let v = self.raw;
                self.raw = 0.0;
                if v <= -self.s.t1 {
                    self.commit(Kind::Archive);
                } else if v >= self.s.t2 {
                    self.commit(Kind::Spam);
                } else {
                    self.dx_target = 0.0;
                }
                self.zone = Zone::None;
            }
            Axis::V => {
                if self.pull != 0 && self.over >= self.s.tv {
                    let d = self.pull;
                    self.go(d);
                }
                self.pull = 0;
                self.over = 0.0;
            }
            Axis::None => {}
        }
        self.axis = Axis::None;
    }

    fn cancel(&mut self) {
        self.raw = 0.0;
        self.dx_target = 0.0;
        self.zone = Zone::None;
        self.pull = 0;
        self.over = 0.0;
        self.axis = Axis::None;
    }

    fn commit(&mut self, k: Kind) {
        if self.msgs.is_empty() {
            return;
        }
        self.pending = Some(k);
        self.dx_target = side(k) * (self.card_w + 80.0);
    }

    fn finish_commit(&mut self, k: Kind, now: f64) {
        let m = self.msgs.remove(self.idx);
        self.undo.push(Undo::Removed { msg: m, index: self.idx, kind: k });
        if self.idx >= self.msgs.len() && self.idx > 0 {
            self.idx -= 1;
        }
        self.open_current();
        // le mail suivant entre par le côté opposé
        self.dx = -side(k) * (self.card_w + 80.0);
        self.dx_target = 0.0;
        self.toast = Some((if k == Kind::Spam { "Marqué comme spam" } else { "Archivé" }.into(), now));
    }

    fn go(&mut self, d: i32) {
        let n = self.idx as i32 + d;
        if n < 0 || n as usize >= self.msgs.len() {
            return;
        }
        if d > 0 { if let Some(m) = self.msgs.get_mut(self.idx) { m.unread = false; } } // défiler vers le bas = lu
        self.idx = n as usize;
        self.open_current();
        self.dy = 90.0 * d as f32;
    }

    fn open_current(&mut self) {
        self.scroll_y = 0.0;
        if let Some(m) = self.msgs.get_mut(self.idx) {
            let _ = m; // ouvrir ne marque plus lu
        }
    }

    fn undo(&mut self) {
        match self.undo.pop() {
            Some(Undo::Removed { msg, index, kind }) => {
                self.msgs.insert(index, msg);
                self.idx = index;
                self.scroll_y = 0.0;
                // il revient du côté où il est parti
                self.dx = side(kind) * (self.card_w + 80.0);
                self.dx_target = 0.0;
                self.toast = None;
            }
            None => {}
        }
    }

    fn log_ev(&mut self, e: &Ev, note: &str) {
        self.log.push_front(format!(
            "{:>8.3}  {:<7} {:<8} dx {:>6.1} dy {:>6.1} {}",
            e.t % 1000.0,
            phase_name(e.phase),
            mom_name(e.mom),
            e.dx,
            e.dy,
            note
        ));
        self.log.truncate(18);
    }

    fn handle(&mut self, e: Ev, now: f64) {
        let pad = e.phase != 0 || e.mom != 0;
        self.last_phase = e.phase;
        self.last_mom = e.mom;
        if pad {
            self.source = "trackpad";
            if e.mom != 0 {
                // inertie : jamais pour le geste horizontal ni pour « suivant »
                if self.axis == Axis::None && self.pull == 0 && e.dy.abs() > e.dx.abs() {
                    self.scroll_y = (self.scroll_y - e.dy).clamp(0.0, self.scroll_max);
                    self.log_ev(&e, "défile le texte");
                } else {
                    self.ignored += 1;
                    self.log_ev(&e, "inertie ignorée");
                }
                return;
            }
            match e.phase {
                P_MAYBEGIN | P_BEGAN => {
                    self.touching = true;
                    self.begin();
                }
                P_CHANGED => {
                    if self.axis == Axis::None && (e.dx.abs() > 0.0 || e.dy.abs() > 0.0) {
                        self.axis = if e.dx.abs() > e.dy.abs() { Axis::H } else { Axis::V };
                    }
                    match self.axis {
                        Axis::H => self.feed_h(e.dx),
                        Axis::V => self.feed_v(-e.dy),
                        Axis::None => {}
                    }
                }
                P_STATIONARY => {}
                P_ENDED => {
                    self.touching = false;
                    self.release();
                }
                P_CANCELLED => {
                    self.touching = false;
                    self.cancel();
                }
                _ => {}
            }
            self.log_ev(&e, "");
        } else {
            // souris : pas de phase, on attend un silence
            let k = if e.precise { 1.0 } else { 12.0 };
            let (mut h, mut v) = (e.dx * k, e.dy * k);
            if e.shift && v.abs() > h.abs() {
                h = v;
                v = 0.0;
            }
            self.source = if e.shift { "souris + Shift" } else { "molette" };
            if !self.wheel_active {
                self.begin();
                self.axis = if h.abs() > v.abs() { Axis::H } else { Axis::V };
                self.wheel_active = true;
            }
            self.wheel_last = now;
            match self.axis {
                Axis::H => self.feed_h(h),
                Axis::V => self.feed_v(-v),
                Axis::None => {}
            }
            self.log_ev(&e, "molette");
        }
    }
}

// ---------------------------------------------------------------- dessin

fn icon(p: &egui::Painter, kind: &str, c: Pos2, s: f32, col: Color32) {
    let st = Stroke::new(1.8, col);
    match kind {
        "archive" => {
            p.rect_stroke(Rect::from_center_size(c + Vec2::new(0.0, -s * 0.28), Vec2::new(s, s * 0.26)), 2.0, st);
            p.rect_stroke(Rect::from_min_max(c + Vec2::new(-s * 0.42, -s * 0.15), c + Vec2::new(s * 0.42, s * 0.42)), 2.0, st);
            p.line_segment([c + Vec2::new(-s * 0.12, s * 0.08), c + Vec2::new(s * 0.12, s * 0.08)], st);
        }
        "spam" => {
            p.circle_stroke(c, s * 0.45, st);
            p.line_segment([c + Vec2::new(0.0, -s * 0.22), c + Vec2::new(0.0, s * 0.06)], st);
            p.circle_filled(c + Vec2::new(0.0, s * 0.2), 1.4, col);
        }
        "mail" => {
            let r = Rect::from_center_size(c, Vec2::new(s, s * 0.7));
            p.rect_stroke(r, 2.0, st);
            p.line_segment([r.left_top() + Vec2::new(1.0, 2.0), c + Vec2::new(0.0, s * 0.05)], st);
            p.line_segment([r.right_top() + Vec2::new(-1.0, 2.0), c + Vec2::new(0.0, s * 0.05)], st);
        }
        "star" => {
            let pts: Vec<Pos2> = (0..10)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                    let r = if i % 2 == 0 { s * 0.5 } else { s * 0.22 };
                    c + Vec2::new(a.cos() * r, a.sin() * r)
                })
                .collect();
            p.add(Shape::closed_line(pts, st));
        }
        "clock" => {
            p.circle_stroke(c, s * 0.45, st);
            p.line_segment([c, c + Vec2::new(0.0, -s * 0.25)], st);
            p.line_segment([c, c + Vec2::new(s * 0.18, s * 0.1)], st);
        }
        _ => {}
    }
}

fn ring(p: &egui::Painter, c: Pos2, r: f32, prog: f32, col: Color32) {
    p.circle_stroke(c, r, Stroke::new(3.0, Color32::from_rgb(0xEC, 0xE9, 0xE4)));
    if prog > 0.0 {
        let n = 40;
        let pts: Vec<Pos2> = (0..=n)
            .map(|i| {
                let a = -std::f32::consts::FRAC_PI_2 + prog * std::f32::consts::TAU * i as f32 / n as f32;
                c + Vec2::new(a.cos() * r, a.sin() * r)
            })
            .collect();
        p.add(Shape::line(pts, Stroke::new(3.0, col)));
    }
}

impl eframe::App for Lab {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = ctx.input(|i| i.time);
        let dt = ctx.input(|i| i.stable_dt).min(0.05);

        // 1. événements macOS
        let evs: Vec<Ev> = self.q.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default();
        for e in evs {
            self.handle(e, now);
        }
        if self.wheel_active && (now - self.wheel_last) * 1000.0 > self.s.idle_wheel as f64 {
            self.wheel_active = false;
            self.release();
        }

        // 2. animations
        let k = 1.0 - (-dt * 14.0).exp();
        if !(self.touching && self.axis == Axis::H) && !(self.wheel_active && self.axis == Axis::H) {
            self.dx += (self.dx_target - self.dx) * k;
        }
        self.dy += (0.0 - self.dy) * k;
        self.pop = (self.pop - dt * 4.0).max(0.0);
        if let Some(kd) = self.pending {
            if (self.dx - self.dx_target).abs() < 4.0 {
                self.pending = None;
                self.finish_commit(kd, now);
            }
        }
        if let Some((_, t)) = &mut self.toast {
            if t.is_nan() {
                *t = now;
            }
            if now - *t > 5.0 {
                self.toast = None;
            }
        }
        let animating = (self.dx - self.dx_target).abs() > 0.5 || self.dy.abs() > 0.5 || self.pop > 0.0 || self.wheel_active || self.toast.is_some();
        if animating {
            ctx.request_repaint();
        }

        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) {
            self.undo();
        }

        // 3. panneau de réglages
        egui::SidePanel::left("tune").exact_width(260.0).show(ctx, |ui| {
            ui.add_space(8.0);
            ui.heading("Réglages");
            ui.add_space(6.0);
            ui.label("Seuil Archiver : glisser à gauche (px)");
            ui.add(egui::Slider::new(&mut self.s.t1, 40.0..=300.0).step_by(5.0));
            ui.label("Seuil Spam : glisser à droite (px)");
            ui.add(egui::Slider::new(&mut self.s.t2, 40.0..=300.0).step_by(5.0));
            ui.label("Seuil vertical : Suivant (px)");
            ui.add(egui::Slider::new(&mut self.s.tv, 60.0..=400.0).step_by(10.0));
            ui.label("Fin du geste, souris seulement (ms)");
            ui.add(egui::Slider::new(&mut self.s.idle_wheel, 100.0..=800.0).step_by(10.0));
            ui.label("Résistance après le dernier seuil (%)");
            ui.add(egui::Slider::new(&mut self.s.resist, 0.0..=100.0).step_by(5.0));
            ui.add_space(8.0);
            if ui.button("Valeurs par défaut").clicked() {
                self.s = DEFAULTS;
            }
            ui.add_space(10.0);
            ui.label(egui::RichText::new("Le trackpad n'a pas de minuterie : macOS dit quand les doigts se lèvent.").small().color(MUTE));
        });

        // 4. panneau de lecture
        egui::SidePanel::right("hud").exact_width(380.0).show(ctx, |ui| {
            ui.add_space(8.0);
            ui.heading("Ce que macOS envoie");
            ui.add_space(6.0);
            let zone = match self.zone {
                Zone::Archive => "Archiver",
                Zone::Spam => "Spam",
                Zone::PreLeft | Zone::PreRight => "rien (sous le seuil)",
                Zone::None => "—",
            };
            let mono = |t: String| egui::RichText::new(t).monospace();
            ui.label(mono(format!("source        : {}", self.source)));
            ui.label(mono(format!("doigts        : {}", phase_name(self.last_phase))));
            ui.label(mono(format!("inertie       : {}", mom_name(self.last_mom))));
            ui.label(mono(format!("axe           : {}", match self.axis { Axis::H => "horizontal", Axis::V => "vertical", Axis::None => "—" })));
            ui.label(mono(format!("dx            : {:.0} px  (Archiver −{:.0} / Spam +{:.0})", self.raw, self.s.t1, self.s.t2)));
            ui.label(mono(format!("au lâcher     : {}", zone)));
            ui.label(mono(format!("vertical      : {:.0} / {:.0} px", self.over, self.s.tv)));
            ui.label(mono(format!("inertie ignorée : {} évts", self.ignored)));
            ui.label(mono(format!("mail          : {} / {}", if self.msgs.is_empty() { 0 } else { self.idx + 1 }, self.msgs.len())));
            ui.add_space(10.0);
            ui.label(egui::RichText::new("Derniers événements").strong());
            for l in &self.log {
                ui.label(egui::RichText::new(l).monospace().size(10.5).color(MUTE));
            }
        });

        // 5. la vue lecture
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG)).show(ctx, |ui| {
            let full = ui.max_rect();
            let w = (full.width() - 60.0).min(900.0);
            self.card_w = w;
            let base = Rect::from_min_size(Pos2::new(full.center().x - w / 2.0, full.top() + 50.0), Vec2::new(w, full.height() - 50.0 - 150.0));
            let p = ui.painter().clone();
            let rnd = Rounding::same(22.0);

            // bande derrière la carte
            if self.dx.abs() > 1.0 && !self.msgs.is_empty() {
                let z = match self.pending {
                    Some(Kind::Spam) => Zone::Spam,
                    Some(Kind::Archive) => Zone::Archive,
                    None if self.raw != 0.0 => self.zone_of(self.raw),
                    // la carte revient : la bande reste grise
                    None => if self.dx < 0.0 { Zone::PreLeft } else { Zone::PreRight },
                };
                let (fill, fg) = match z {
                    Zone::Archive => (GREEN, Color32::WHITE),
                    Zone::Spam => (RED, Color32::WHITE),
                    _ => (GREY, MUTE),
                };
                p.rect_filled(base, rnd, fill);
                let a = self.dx.abs();
                let off = ((a - 96.0) / 2.0).max(8.0) + 48.0;
                let cx = if self.dx < 0.0 { base.right() - off } else { base.left() + off };
                let alpha = (a / 24.0).min(1.0);
                let fg = fg.gamma_multiply(alpha);
                let c = Pos2::new(cx, base.center().y - 10.0);
                let (ik, lbl) = match z {
                    Zone::Spam | Zone::PreRight => ("spam", "Spam"),
                    _ => ("archive", "Archiver"),
                };
                let sc = 1.0 + 0.28 * (self.pop * std::f32::consts::PI).sin().max(0.0);
                p.circle_filled(c, 24.0 * sc, Color32::from_white_alpha(if fill == GREY { 0 } else { 50 }));
                icon(&p, ik, c, 22.0 * sc, fg);
                p.text(c + Vec2::new(0.0, 38.0), Align2::CENTER_CENTER, lbl, FontId::proportional(13.0), fg);
            }

            // la carte
            let card = base.translate(Vec2::new(self.dx, self.dy));
            p.rect_filled(card, rnd, Color32::WHITE);
            p.rect_stroke(card, rnd, Stroke::new(1.0, LINE));
            let cp = p.with_clip_rect(card.intersect(full));
            if let Some(m) = self.msgs.get(self.idx).cloned() {
                let l = card.left() + 28.0;
                cp.text(Pos2::new(l, card.top() + 38.0), Align2::LEFT_CENTER, m.subject, FontId::proportional(20.0), INK);
                let chip = cp.layout_no_wrap(m.chip.into(), FontId::proportional(13.0), MUTE);
                let cr = Rect::from_min_size(Pos2::new(card.right() - 28.0 - chip.size().x - 18.0, card.top() + 27.0), chip.size() + Vec2::new(18.0, 4.0));
                cp.rect_filled(cr, 7.0, CHIP);
                cp.galley(cr.min + Vec2::new(9.0, 2.0), chip, MUTE);
                cp.line_segment([Pos2::new(card.left(), card.top() + 74.0), Pos2::new(card.right(), card.top() + 74.0)], Stroke::new(1.0, LINE));

                let body = Rect::from_min_max(Pos2::new(card.left(), card.top() + 75.0), card.right_bottom());
                let bp = cp.with_clip_rect(body.intersect(full));
                let y0 = body.top() + 22.0 - self.scroll_y;
                bp.circle_filled(Pos2::new(l + 21.0, y0 + 21.0), 21.0, m.col);
                bp.text(Pos2::new(l + 21.0, y0 + 21.0), Align2::CENTER_CENTER, m.init, FontId::proportional(17.0), Color32::WHITE);
                let name = bp.layout_no_wrap(m.from.into(), FontId::proportional(16.0), INK);
                let nw = name.size().x;
                bp.galley(Pos2::new(l + 58.0, y0), name, INK);
                bp.text(Pos2::new(l + 66.0 + nw, y0 + 10.0), Align2::LEFT_CENTER, m.time, FontId::proportional(14.0), MUTE);
                if m.unread {
                    let x = l + 110.0 + nw;
                    bp.circle_filled(Pos2::new(x, y0 + 10.0), 4.0, BLUE);
                    bp.text(Pos2::new(x + 9.0, y0 + 10.0), Align2::LEFT_CENTER, "Non lu", FontId::proportional(12.0), BLUE);
                }
                bp.text(Pos2::new(l + 58.0, y0 + 32.0), Align2::LEFT_CENTER, format!("Me, {}", m.mail), FontId::proportional(14.0), MUTE);
                let tw = (card.width() - 58.0 - 56.0).min(720.0);
                let g = bp.layout(m.body.clone(), FontId::proportional(16.0), INK, tw);
                let gh = g.size().y;
                bp.galley(Pos2::new(l + 58.0, y0 + 70.0), g, INK);
                let content = 22.0 + 70.0 + gh + 40.0;
                self.scroll_max = (content - body.height()).max(0.0);
            } else {
                cp.text(card.center(), Align2::CENTER_CENTER, "Boîte vide. Tout est traité.", FontId::proportional(16.0), MUTE);
                self.scroll_max = 0.0;
            }

            // suivant / précédent
            if self.pull != 0 && self.over > 0.0 {
                let j = self.idx as i32 + self.pull;
                if let Some(n) = self.msgs.get(j as usize) {
                    let prog = (self.over / self.s.tv).min(1.0);
                    let txt = format!("{} · {}", if self.pull > 0 { "Marquer lu · Suivant" } else { "Précédent" }, n.subject);
                    let g = p.layout_no_wrap(txt, FontId::proportional(14.0), INK);
                    let sz = Vec2::new(g.size().x + 54.0, 40.0);
                    let cy = if self.pull > 0 { base.bottom() + 34.0 } else { base.top() - 28.0 };
                    let r = Rect::from_center_size(Pos2::new(base.center().x, cy), sz);
                    p.rect_filled(r, 20.0, Color32::WHITE);
                    if prog >= 1.0 {
                        p.rect_stroke(r, 20.0, Stroke::new(2.0, BLUE));
                    }
                    ring(&p, Pos2::new(r.left() + 22.0, r.center().y), 10.0, prog, if prog >= 1.0 { BLUE } else { INK });
                    p.galley(Pos2::new(r.left() + 40.0, r.center().y - g.size().y / 2.0), g, INK);
                }
            }

            // barre du bas
            let by = full.bottom() - 58.0;
            let bar = Rect::from_min_size(Pos2::new(base.left(), by - 28.0), Vec2::new(4.0 * 44.0 + 12.0, 56.0));
            p.rect_filled(bar, 28.0, Color32::WHITE);
            let kinds = ["archive", "star", "clock", "spam"];
            for (i, k) in kinds.iter().enumerate() {
                let c = Pos2::new(bar.left() + 6.0 + 22.0 + i as f32 * 44.0, bar.center().y);
                let hot = (*k == "archive" && self.zone == Zone::Archive) || (*k == "spam" && self.zone == Zone::Spam);
                if hot {
                    p.circle_filled(c, 22.0, if *k == "spam" { RED } else { GREEN });
                }
                icon(&p, k, c, 19.0, if hot { Color32::WHITE } else { INK });
                let resp = ui.interact(Rect::from_center_size(c, Vec2::splat(44.0)), ui.id().with(k), Sense::click());
                if resp.clicked() {
                    match *k {
                        "archive" => self.commit(Kind::Archive),
                        "spam" => self.commit(Kind::Spam),
                        _ => {}
                    }
                }
            }
            let rr = Rect::from_min_size(Pos2::new(base.right() - 150.0, by - 26.0), Vec2::new(150.0, 52.0));
            p.rect_filled(rr, 26.0, BLUE);
            p.text(rr.center(), Align2::CENTER_CENTER, "Reply", FontId::proportional(17.0), Color32::WHITE);

            // toast
            if let Some((t, _)) = self.toast.clone() {
                let g = p.layout_no_wrap(t, FontId::proportional(14.0), Color32::WHITE);
                let r = Rect::from_center_size(Pos2::new(full.center().x, by - 70.0), Vec2::new(g.size().x + 150.0, 42.0));
                p.rect_filled(r, 14.0, INK);
                p.galley(Pos2::new(r.left() + 16.0, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
                let ub = Rect::from_min_size(Pos2::new(r.right() - 116.0, r.top() + 6.0), Vec2::new(108.0, 30.0));
                p.rect_filled(ub, 9.0, Color32::from_white_alpha(36));
                p.text(ub.center(), Align2::CENTER_CENTER, "Annuler  ⌘Z", FontId::proportional(13.0), Color32::WHITE);
                if ui.interact(ub, ui.id().with("undo"), Sense::click()).clicked() {
                    self.undo();
                }
            }

            if self.msgs.is_empty() {
                let rb = Rect::from_center_size(base.center() + Vec2::new(0.0, 40.0), Vec2::new(240.0, 34.0));
                p.rect_filled(rb, 10.0, CHIP);
                p.text(rb.center(), Align2::CENTER_CENTER, "Remettre les mails de démo", FontId::proportional(13.0), INK);
                if ui.interact(rb, ui.id().with("reset"), Sense::click()).clicked() {
                    self.msgs = seed();
                    self.idx = 0;
                    self.undo.clear();
                    self.open_current();
                }
            }
        });
    }
}

fn main() -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1500.0, 920.0]).with_title("swipe_lab — gestes de la vue lecture"),
        ..Default::default()
    };
    eframe::run_native("swipe_lab", opts, Box::new(|cc| Ok(Box::new(Lab::new(cc)))))
}
