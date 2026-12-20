// Small line icons drawn with the painter (the look of the original's outline icons).
use eframe::egui::{epaint::Mesh, pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Clock,
    Bookmark,
    Bag,
    Card,
    Doc,
    Archive,
    Star,
    StarFilled,
    Dots,
    ChevronLeft,
    ChevronDown,
    ChevronUp,
    Refresh,
    CheckCircle,
    Mail,
    Layout,
    Compose,
    Reply,
    Sparkle,
    Trash,
    Inbox,
    Person,
    Ban,
    Key,
    Palette,
    Plus,
    Spam,
    Lines,
    Sidebar,
    Collapse,
    ArrowRight,
    Paperclip,
    Close,
    Send,
    ArchiveX,
    Gear,
    Search,
    Bell,
    Hand,
    Signature,
}

fn arc(c: Pos2, r: f32, a0: f32, a1: f32) -> Vec<Pos2> {
    (0..=24)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / 24.0;
            pos2(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect()
}

pub fn draw(p: &Painter, r: Rect, icon: Icon, c: Color32) {
    let s = Stroke::new(1.5, c);
    let m = r.center();
    let h = r.width().min(r.height()) / 2.0;
    let l = |a: Pos2, b: Pos2| p.line_segment([a, b], s);
    match icon {
        Icon::Clock => {
            p.circle_stroke(m, h * 0.8, s);
            l(m, m + vec2(0.0, -h * 0.45));
            l(m, m + vec2(h * 0.35, h * 0.2));
        }
        Icon::Bookmark => {
            let (x0, x1, y0, y1) = (m.x - h * 0.5, m.x + h * 0.5, m.y - h * 0.75, m.y + h * 0.75);
            p.add(Shape::closed_line(
                vec![pos2(x0, y0), pos2(x1, y0), pos2(x1, y1), pos2(m.x, y1 - h * 0.4), pos2(x0, y1)],
                s,
            ));
        }
        Icon::Bag => {
            let body = Rect::from_min_max(pos2(m.x - h * 0.72, m.y - h * 0.3), pos2(m.x + h * 0.72, m.y + h * 0.85));
            p.rect_stroke(body, 2.0, s);
            p.add(Shape::line(arc(pos2(m.x, m.y - h * 0.3), h * 0.38, -std::f32::consts::PI, 0.0), s));
        }
        Icon::Card => {
            let rr = Rect::from_center_size(m, vec2(h * 1.6, h * 1.2));
            p.rect_stroke(rr, 2.5, s);
            l(pos2(rr.left(), rr.top() + h * 0.4), pos2(rr.right(), rr.top() + h * 0.4));
            l(pos2(rr.left() + h * 0.3, rr.bottom() - h * 0.3), pos2(rr.left() + h * 0.7, rr.bottom() - h * 0.3));
        }
        Icon::Doc => {
            let rr = Rect::from_center_size(m, vec2(h * 1.2, h * 1.6));
            p.rect_stroke(rr, 2.0, s);
            for i in 0..3 {
                let y = rr.top() + h * 0.45 + i as f32 * h * 0.35;
                l(pos2(rr.left() + h * 0.3, y), pos2(rr.right() - h * 0.3, y));
            }
        }
        Icon::Archive => {
            let top = Rect::from_center_size(m + vec2(0.0, -h * 0.5), vec2(h * 1.7, h * 0.45));
            p.rect_stroke(top, 1.5, s);
            let body = Rect::from_min_max(pos2(top.left() + h * 0.12, top.bottom()), pos2(top.right() - h * 0.12, m.y + h * 0.75));
            p.rect_stroke(body, 1.5, s);
            l(pos2(m.x - h * 0.3, m.y), pos2(m.x + h * 0.3, m.y));
        }
        Icon::Star | Icon::StarFilled => {
            let pts: Vec<Pos2> = (0..10)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                    let rad = if i % 2 == 0 { h * 0.85 } else { h * 0.38 };
                    pos2(m.x + rad * a.cos(), m.y + 0.05 * h + rad * a.sin())
                })
                .collect();
            if icon == Icon::StarFilled {
                let mut mesh = Mesh::default();
                mesh.colored_vertex(m + vec2(0.0, 0.05 * h), c);
                for q in &pts {
                    mesh.colored_vertex(*q, c);
                }
                for i in 0..10u32 {
                    mesh.add_triangle(0, 1 + i, 1 + (i + 1) % 10);
                }
                p.add(Shape::mesh(mesh));
            }
            p.add(Shape::closed_line(pts, s));
        }
        Icon::Dots => {
            for dx in [-1.0, 0.0, 1.0] {
                p.circle_filled(m + vec2(dx * h * 0.55, 0.0), 1.4, c);
            }
        }
        Icon::ChevronLeft => {
            l(m + vec2(h * 0.2, -h * 0.4), m + vec2(-h * 0.2, 0.0));
            l(m + vec2(-h * 0.2, 0.0), m + vec2(h * 0.2, h * 0.4));
        }
        Icon::ChevronDown => {
            l(m + vec2(-h * 0.4, -h * 0.15), m + vec2(0.0, h * 0.25));
            l(m + vec2(0.0, h * 0.25), m + vec2(h * 0.4, -h * 0.15));
        }
        Icon::ChevronUp => {
            l(m + vec2(-h * 0.4, h * 0.15), m + vec2(0.0, -h * 0.25));
            l(m + vec2(0.0, -h * 0.25), m + vec2(h * 0.4, h * 0.15));
        }
        Icon::Refresh => {
            let r0 = h * 0.7;
            for (a0, a1) in [(-2.6_f32, 0.2_f32), (0.55, 3.35)] {
                let pts = arc(m, r0, a0, a1);
                let end = *pts.last().unwrap();
                p.add(Shape::line(pts, s));
                // arrow head pointing along the arc
                let dir = vec2(-a1.sin(), a1.cos());
                let out = vec2(a1.cos(), a1.sin());
                l(end, end - dir * h * 0.35 + out * h * 0.2);
                l(end, end - dir * h * 0.35 - out * h * 0.2);
            }
        }
        Icon::CheckCircle => {
            p.circle_stroke(m, h * 0.8, s);
            l(m + vec2(-h * 0.35, 0.0), m + vec2(-h * 0.08, h * 0.28));
            l(m + vec2(-h * 0.08, h * 0.28), m + vec2(h * 0.38, -h * 0.28));
        }
        Icon::Mail => {
            let rr = Rect::from_center_size(m, vec2(h * 1.6, h * 1.2));
            p.rect_stroke(rr, 2.0, s);
            l(rr.left_top() + vec2(1.0, 1.0), m + vec2(0.0, h * 0.05));
            l(m + vec2(0.0, h * 0.05), rr.right_top() + vec2(-1.0, 1.0));
        }
        Icon::Inbox => {
            let rr = Rect::from_center_size(m, vec2(h * 1.6, h * 1.3));
            p.rect_stroke(rr, 2.0, s);
            p.add(Shape::line(
                vec![
                    pos2(rr.left(), m.y + h * 0.1),
                    pos2(m.x - h * 0.35, m.y + h * 0.1),
                    pos2(m.x - h * 0.2, m.y + h * 0.35),
                    pos2(m.x + h * 0.2, m.y + h * 0.35),
                    pos2(m.x + h * 0.35, m.y + h * 0.1),
                    pos2(rr.right(), m.y + h * 0.1),
                ],
                s,
            ));
        }
        Icon::Layout => {
            p.rect_stroke(Rect::from_center_size(m + vec2(0.0, -h * 0.35), vec2(h * 1.5, h * 0.6)), 2.0, s);
            p.rect_stroke(Rect::from_center_size(m + vec2(0.0, h * 0.4), vec2(h * 1.5, h * 0.6)), 2.0, s);
        }
        Icon::Compose => {
            let rr = Rect::from_center_size(m + vec2(-h * 0.1, h * 0.1), vec2(h * 1.4, h * 1.4));
            p.add(Shape::line(
                vec![pos2(m.x, rr.top()), rr.left_top(), rr.left_bottom(), rr.right_bottom(), pos2(rr.right(), m.y + h * 0.1)],
                s,
            ));
            l(m + vec2(-h * 0.15, h * 0.25), m + vec2(h * 0.75, -h * 0.65));
        }
        Icon::Reply => {
            let mut pts = vec![m + vec2(h * 0.75, h * 0.6)];
            pts.extend(arc(m + vec2(h * 0.15, h * 0.6), h * 0.6, 0.0, -std::f32::consts::FRAC_PI_2));
            pts.push(m + vec2(-h * 0.7, 0.0));
            p.add(Shape::line(pts, s));
            l(m + vec2(-h * 0.7, 0.0), m + vec2(-h * 0.25, -h * 0.45));
            l(m + vec2(-h * 0.7, 0.0), m + vec2(-h * 0.25, h * 0.45));
        }
        Icon::Sparkle => {
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let (r0, r1) = if i % 2 == 0 { (h * 0.25, h * 0.85) } else { (h * 0.25, h * 0.6) };
                l(m + vec2(a.cos() * r0, a.sin() * r0), m + vec2(a.cos() * r1, a.sin() * r1));
            }
        }
        Icon::Person => {
            p.circle_stroke(m, h * 0.85, s);
            p.circle_stroke(m + vec2(0.0, -h * 0.22), h * 0.28, s);
            p.add(Shape::line(arc(m + vec2(0.0, h * 0.62), h * 0.5, -2.6, -0.54), s));
        }
        Icon::Ban => {
            p.circle_stroke(m, h * 0.8, s);
            l(m + vec2(-h * 0.56, h * 0.56), m + vec2(h * 0.56, -h * 0.56));
        }
        Icon::Key => {
            p.circle_stroke(m + vec2(-h * 0.4, h * 0.4), h * 0.32, s);
            l(m + vec2(-h * 0.17, h * 0.17), m + vec2(h * 0.7, -h * 0.7));
            l(m + vec2(h * 0.45, -h * 0.45), m + vec2(h * 0.7, -h * 0.2));
            l(m + vec2(h * 0.25, -h * 0.25), m + vec2(h * 0.45, -h * 0.05));
        }
        Icon::Palette => {
            p.circle_stroke(m, h * 0.8, s);
            for (dx, dy) in [(-0.35, -0.2), (0.0, -0.42), (0.35, -0.2), (-0.3, 0.25)] {
                p.circle_filled(m + vec2(dx * h, dy * h), 1.3, c);
            }
        }
        Icon::Spam => {
            let pts: Vec<Pos2> = (0..8)
                .map(|i| {
                    let a = std::f32::consts::PI / 8.0 + i as f32 * std::f32::consts::FRAC_PI_4;
                    pos2(m.x + h * 0.85 * a.cos(), m.y + h * 0.85 * a.sin())
                })
                .collect();
            p.add(Shape::closed_line(pts, s));
            l(m + vec2(0.0, -h * 0.42), m + vec2(0.0, h * 0.1));
            p.circle_filled(m + vec2(0.0, h * 0.38), 1.1, c);
        }
        Icon::Lines => {
            for (i, w) in [1.5_f32, 1.1, 1.5].iter().enumerate() {
                let y = m.y + (i as f32 - 1.0) * h * 0.5;
                l(pos2(m.x - h * 0.75, y), pos2(m.x - h * 0.75 + h * w, y));
            }
        }
        Icon::Sidebar => {
            let rr = Rect::from_center_size(m, vec2(h * 1.6, h * 1.4));
            p.rect_stroke(rr, 2.5, s);
            l(pos2(rr.left() + h * 0.55, rr.top()), pos2(rr.left() + h * 0.55, rr.bottom()));
        }
        Icon::Collapse => {
            // two arrows pointing in to the middle
            let a = m + vec2(h * 0.15, -h * 0.15);
            l(a, a + vec2(h * 0.6, -h * 0.6));
            l(a, a + vec2(h * 0.45, 0.0));
            l(a, a + vec2(0.0, -h * 0.45));
            let b = m + vec2(-h * 0.15, h * 0.15);
            l(b, b + vec2(-h * 0.6, h * 0.6));
            l(b, b + vec2(-h * 0.45, 0.0));
            l(b, b + vec2(0.0, h * 0.45));
        }
        Icon::ArrowRight => {
            l(m + vec2(-h * 0.6, 0.0), m + vec2(h * 0.6, 0.0));
            l(m + vec2(h * 0.6, 0.0), m + vec2(h * 0.2, -h * 0.4));
            l(m + vec2(h * 0.6, 0.0), m + vec2(h * 0.2, h * 0.4));
        }
        Icon::Paperclip => {
            let mut pts = vec![m + vec2(h * 0.35, -h * 0.2), m + vec2(h * 0.35, h * 0.45)];
            pts.extend(arc(m + vec2(h * 0.1, h * 0.45), h * 0.25, 0.0, std::f32::consts::PI));
            pts.push(m + vec2(-h * 0.15, -h * 0.5));
            pts.extend(arc(m + vec2(h * 0.15, -h * 0.5), h * 0.3, std::f32::consts::PI, 2.0 * std::f32::consts::PI));
            pts.push(m + vec2(h * 0.45, h * 0.55));
            // tilt it like the usual paperclip
            let (sn, cs) = (-0.6_f32).sin_cos();
            let pts: Vec<Pos2> = pts.into_iter().map(|q| { let d = q - m; m + vec2(d.x * cs - d.y * sn, d.x * sn + d.y * cs) }).collect();
            p.add(Shape::line(pts, s));
        }
        Icon::Send => {
            let a = m + vec2(h * 0.8, -h * 0.8);
            let b = m + vec2(-h * 0.8, -h * 0.05);
            let c2 = m + vec2(-h * 0.05, h * 0.05);
            let d = m + vec2(h * 0.05, h * 0.8);
            p.add(Shape::closed_line(vec![a, b, c2, d], s));
            l(c2, a);
        }
        Icon::ArchiveX => {
            let top = Rect::from_center_size(m + vec2(0.0, -h * 0.5), vec2(h * 1.7, h * 0.45));
            p.rect_stroke(top, 1.5, s);
            let body = Rect::from_min_max(pos2(top.left() + h * 0.12, top.bottom()), pos2(top.right() - h * 0.12, m.y + h * 0.75));
            p.rect_stroke(body, 1.5, s);
            let x = m + vec2(0.0, h * 0.28);
            l(x + vec2(-h * 0.25, -h * 0.22), x + vec2(h * 0.25, h * 0.22));
            l(x + vec2(-h * 0.25, h * 0.22), x + vec2(h * 0.25, -h * 0.22));
        }
        Icon::Close => {
            l(m + vec2(-h * 0.5, -h * 0.5), m + vec2(h * 0.5, h * 0.5));
            l(m + vec2(-h * 0.5, h * 0.5), m + vec2(h * 0.5, -h * 0.5));
        }
        Icon::Gear => {
            // Seven flat-topped teeth with sloped sides on a ring, and the hole in the middle.
            let (inner, outer, n) = (h * 0.66, h * 0.92, 7);
            let step = std::f32::consts::TAU / n as f32;
            let mut pts = Vec::new();
            for i in 0..n {
                let a = i as f32 * step - std::f32::consts::FRAC_PI_2;
                let at = |ang: f32, r: f32| m + vec2(ang.cos() * r, ang.sin() * r);
                pts.push(at(a - step * 0.27, inner));
                pts.push(at(a - step * 0.16, outer));
                pts.push(at(a + step * 0.16, outer));
                pts.push(at(a + step * 0.27, inner));
                for k in 1..4 {
                    pts.push(at(a + step * (0.27 + 0.46 * k as f32 / 4.0), inner));
                }
            }
            p.add(Shape::closed_line(pts, s));
            p.circle_stroke(m, h * 0.3, s);
        }
        Icon::Bell => {
            // A bell: a dome on a flared rim, and the clapper under it.
            let mut pts = Vec::new();
            for i in 0..=12 {
                let a = std::f32::consts::PI * i as f32 / 12.0;
                pts.push(m + vec2(-a.cos() * h * 0.5, -h * 0.25 - a.sin() * h * 0.5));
            }
            let mut body = vec![m + vec2(-h * 0.72, h * 0.45), m + vec2(-h * 0.5, h * 0.15)];
            body.extend(pts);
            body.push(m + vec2(h * 0.5, h * 0.15));
            body.push(m + vec2(h * 0.72, h * 0.45));
            p.add(Shape::closed_line(body, s));
            p.circle_stroke(m + vec2(0.0, h * 0.68), h * 0.14, s);
        }
        Icon::Hand => {
            // An open hand: four fingers, the thumb, the palm.
            let base = m.y + h * 0.1;
            for (i, (dx, top)) in [(-0.42, -0.55), (-0.14, -0.8), (0.14, -0.75), (0.42, -0.5)].iter().enumerate() {
                let _ = i;
                let x = m.x + h * dx;
                l(pos2(x, base), pos2(x, m.y + h * top));
            }
            l(pos2(m.x - h * 0.42, base), pos2(m.x - h * 0.72, m.y - h * 0.05));
            let mut palm = Vec::new();
            for i in 0..=10 {
                let a = std::f32::consts::PI * i as f32 / 10.0;
                palm.push(pos2(m.x + a.cos() * h * 0.5, base + a.sin() * h * 0.6));
            }
            p.add(Shape::line(palm, s));
        }
        Icon::Signature => {
            // A handwritten stroke over a base line.
            let pts: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let u = i as f32 / 24.0;
                    let x = m.x - h * 0.8 + u * h * 1.6;
                    let y = m.y - h * 0.05 - (u * std::f32::consts::TAU * 1.5).sin() * h * 0.35 * (1.0 - u * 0.4);
                    pos2(x, y)
                })
                .collect();
            p.add(Shape::line(pts, s));
            l(m + vec2(-h * 0.85, h * 0.62), m + vec2(h * 0.85, h * 0.62));
        }
        Icon::Search => {
            let c0 = m + vec2(-h * 0.15, -h * 0.15);
            p.circle_stroke(c0, h * 0.55, s);
            l(c0 + vec2(h * 0.4, h * 0.4), m + vec2(h * 0.8, h * 0.8));
        }
        Icon::Plus => {
            l(m + vec2(-h * 0.6, 0.0), m + vec2(h * 0.6, 0.0));
            l(m + vec2(0.0, -h * 0.6), m + vec2(0.0, h * 0.6));
        }
        Icon::Trash => {
            l(m + vec2(-h * 0.8, -h * 0.5), m + vec2(h * 0.8, -h * 0.5));
            l(m + vec2(-h * 0.25, -h * 0.8), m + vec2(h * 0.25, -h * 0.8));
            p.add(Shape::line(
                vec![m + vec2(-h * 0.6, -h * 0.5), m + vec2(-h * 0.5, h * 0.8), m + vec2(h * 0.5, h * 0.8), m + vec2(h * 0.6, -h * 0.5)],
                s,
            ));
        }
    }
}
