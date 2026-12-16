// Rounded rectangles drawn as paths, so a box can round only its top or only its bottom corners
// (the first and last mail of a list; the ones between have straight edges). The corners are
// circular arcs, like the tab bar and its pills. Every rounded box that nests in another one
// uses the inner radius = outer radius − the gap between them, so the curves stay parallel.
use eframe::egui::{epaint::Mesh, pos2, Color32, Painter, Pos2, Rect, Shape, Stroke, TextureId};

/// How far a corner reaches along each edge, for a radius that looks like `r`.
const REACH: f32 = 1.0;
/// The superellipse exponent: 2 is a circle (what the tab bar uses).
const N: f32 = 2.0;
const STEPS: usize = 12;

fn reach(rect: Rect, r: f32) -> f32 {
    (r * REACH).min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0)
}

/// One corner's curve: (along x, along y) from the corner's inner point, t from 0 to 1.
fn curve(s: f32, t: f32) -> (f32, f32) {
    let a = t * std::f32::consts::FRAC_PI_2;
    // cos(π/2) comes out a hair below zero, and a power of a negative number is NaN: clamp.
    (s * a.cos().max(0.0).powf(2.0 / N), s * a.sin().max(0.0).powf(2.0 / N))
}

/// The outline, clockwise from the top of the left edge.
pub fn outline(rect: Rect, r: f32) -> Vec<Pos2> {
    outline2(rect, r, r)
}

/// The outline with its own radius for the top corners and for the bottom ones.
pub fn outline2(rect: Rect, rt: f32, rb: f32) -> Vec<Pos2> {
    let (st, sb) = (reach(rect, rt), reach(rect, rb));
    let mut pts = Vec::with_capacity(4 * (STEPS + 1));
    let (l, t, rt_, b) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    for i in 0..=STEPS {
        let (x, y) = curve(st, i as f32 / STEPS as f32);
        pts.push(pos2(l + st - x, t + st - y));
    }
    for i in (0..=STEPS).rev() {
        let (x, y) = curve(st, i as f32 / STEPS as f32);
        pts.push(pos2(rt_ - st + x, t + st - y));
    }
    for i in 0..=STEPS {
        let (x, y) = curve(sb, i as f32 / STEPS as f32);
        pts.push(pos2(rt_ - sb + x, b - sb + y));
    }
    for i in (0..=STEPS).rev() {
        let (x, y) = curve(sb, i as f32 / STEPS as f32);
        pts.push(pos2(l + sb - x, b - sb + y));
    }
    pts.dedup_by(|a, b| (*a - *b).length() < 0.01);
    pts
}

pub fn fill(p: &Painter, rect: Rect, r: f32, color: Color32) {
    fill2(p, rect, r, r, color);
}

pub fn fill2(p: &Painter, rect: Rect, rt: f32, rb: f32, color: Color32) {
    p.add(Shape::convex_polygon(outline2(rect, rt, rb), color, Stroke::NONE));
}

pub fn stroke(p: &Painter, rect: Rect, r: f32, stroke: Stroke) {
    p.add(Shape::closed_line(outline(rect, r), stroke));
}

/// A picture filling the shape, its corners cut by the same curve.
pub fn image(p: &Painter, rect: Rect, r: f32, tex: TextureId) {
    let pts = outline(rect, r);
    let mut mesh = Mesh::with_texture(tex);
    let uv = |q: Pos2| pos2((q.x - rect.left()) / rect.width(), (q.y - rect.top()) / rect.height());
    mesh.vertices.push(eframe::egui::epaint::Vertex { pos: rect.center(), uv: uv(rect.center()), color: Color32::WHITE });
    for q in &pts {
        mesh.vertices.push(eframe::egui::epaint::Vertex { pos: *q, uv: uv(*q), color: Color32::WHITE });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(mesh);
}

/// Top and bottom of the shape at `x`, near its left end.
pub fn left_span(rect: Rect, rt: f32, rb: f32, x: f32) -> (f32, f32) {
    let edge = |s: f32| {
        let dx = s - (x - rect.left());
        if dx <= 0.0 || s <= 0.0 {
            return 0.0;
        }
        let k = (dx / s).clamp(0.0, 1.0);
        s - s * (1.0 - k.powf(N)).max(0.0).powf(1.0 / N)
    };
    (rect.top() + edge(reach(rect, rt)), rect.bottom() - edge(reach(rect, rb)))
}

/// The left part of the outline, from the top edge at `end` round to the bottom edge at `end`.
pub fn left_path(rect: Rect, rt: f32, rb: f32, end: f32) -> Vec<Pos2> {
    let (st, sb) = (reach(rect, rt), reach(rect, rb));
    let (l, t, b) = (rect.left(), rect.top(), rect.bottom());
    let mut pts = vec![pos2(end.max(l + st), t)];
    for i in (0..=STEPS).rev() {
        let (x, y) = curve(st, i as f32 / STEPS as f32);
        pts.push(pos2(l + st - x, t + st - y));
    }
    for i in 0..=STEPS {
        let (x, y) = curve(sb, i as f32 / STEPS as f32);
        pts.push(pos2(l + sb - x, b - sb + y));
    }
    pts.push(pos2(end.max(l + sb), b));
    pts.dedup_by(|a, b| (*a - *b).length() < 0.01);
    pts
}
