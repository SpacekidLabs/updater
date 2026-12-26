//! A page that turns. Both sides are drawn like any other page, then taken as triangles and laid over a sheet that bends around
//! the fold, so the words and pictures bend with it.
use super::*;
use egui::epaint::{Mesh, Primitive, Vertex};

const PARTS: usize = 30;
/// How far away the eye is: smaller makes the lifted page larger.
const EYE: f32 = 2600.0;

/// A page between two spreads: `t` = 0 lies on the right and shows `a`, 1 lies on the left and shows `b`.
pub struct Turn { pub a: usize, pub b: usize, pub t: f32, how: How }
enum How {
    /// The mouse holds the page `far` from the fold, `off` beside itself.
    Held { far: f32, off: f32, speed: f32, last: f64 },
    Falls { from: f32, to: f32, since: f64, long: f64, thrown: bool },
}
impl Turn {
    pub fn go(from: usize, to: usize, now: f64) -> Self { let on = to > from; let (x, y) = if on { (0.0, 1.0) } else { (1.0, 0.0) }; Turn { a: from.min(to), b: from.max(to), t: x, how: How::Falls { from: x, to: y, since: now, long: 0.62, thrown: false } } }
    pub fn hold(a: usize, right: bool, press: f32, mid: f32, half: f32, now: f64) -> Self {
        let far = (press - mid).abs().clamp(110.0, half);
        Turn { a, b: a + 1, t: if right { 0.0 } else { 1.0 }, how: How::Held { far, off: if right { mid + far } else { mid - far } - press, speed: 0.0, last: now } }
    }
    pub fn held(&self) -> bool { matches!(self.how, How::Held { .. }) }
    /// The next moment. True when the page lies still again.
    pub fn step(&mut self, now: f64, mouse: Option<f32>, mid: f32, half: f32) -> bool {
        match &mut self.how {
            How::Held { far, off, speed, last } => {
                let dt = (now - *last).clamp(0.001, 0.1) as f32;
                if let Some(m) = mouse {
                    let was = self.t;
                    self.t += (under(m + *off - mid, *far, half) - self.t) * (1.0 - (-dt * 40.0).exp());
                    *speed += ((self.t - was) / dt - *speed) * (1.0 - (-dt * 18.0).exp());
                }
                *last = now;
                false
            }
            How::Falls { from, to, since, long, thrown } => {
                let s = ((now - *since) / *long).clamp(0.0, 1.0) as f32;
                let e = if *thrown { 1.0 - (1.0 - s).powi(3) } else { s * s * (3.0 - 2.0 * s) };
                self.t = *from + (*to - *from) * e;
                s >= 1.0
            }
        }
    }
    /// Let go: it falls to the side it is on, or the way it was thrown. Gives back the spread that will show.
    pub fn release(&mut self, now: f64) -> usize {
        let How::Held { speed, .. } = self.how else { return self.b };
        let to = if self.t + speed * 0.18 > 0.5 { 1.0 } else { 0.0 };
        self.how = How::Falls { from: self.t, to, since: now, long: 0.18 + 0.42 * (to - self.t).abs() as f64, thrown: true };
        if to > 0.5 { self.b } else { self.a }
    }
}

/// The page from the fold to its edge, seen from above: across, how much larger, how high, and its slope.
fn bend(t: f32, half: f32) -> Vec<(f32, f32, f32, f32)> {
    let (turn, lead) = (t * std::f32::consts::PI, 1.15 * (t * std::f32::consts::TAU).sin());
    let (mut x, mut z, d) = (0.0, 0.0, half / PARTS as f32);
    let mut v = Vec::with_capacity(PARTS + 1);
    for k in 0..=PARTS {
        // the edge goes first while it is lifted, and comes last while it falls
        let a = (turn + lead * ((k as f32 + 0.5) / PARTS as f32 - 0.5)).clamp(0.0, std::f32::consts::PI);
        let s = 1.0 / (1.0 - z / EYE);
        v.push((x * s, s, z, a));
        x += d * a.cos();
        z += d * a.sin();
    }
    v
}
/// The turn that brings the place `far` from the fold to `x`.
fn under(x: f32, far: f32, half: f32) -> f32 {
    let at = |t: f32| { let v = bend(t, half); let k = far / half * PARTS as f32; let n = (k as usize).min(PARTS - 1); v[n].0 + (v[n + 1].0 - v[n].0) * (k - n as f32) };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..18 { let m = (lo + hi) / 2.0; if at(m) > x { lo = m } else { hi = m } }
    (lo + hi) / 2.0
}

/// Takes back everything painted on this layer since `from`, as triangles.
pub fn lift(ctx: &egui::Context, layer: egui::LayerId, from: usize) -> Vec<Mesh> {
    let shapes = ctx.graphics_mut(|g| {
        let l = g.entry(layer);
        let n = l.next_idx().0;
        (from..n).map(|k| { let mut s = None; l.mutate_shape(egui::layers::ShapeIdx(k), |c| s = Some(c.clone())); l.reset_shape(egui::layers::ShapeIdx(k)); s }).collect::<Option<Vec<_>>>().unwrap_or_default()
    });
    ctx.tessellate(shapes, ctx.pixels_per_point()).into_iter().filter_map(|p| match p.primitive { Primitive::Mesh(m) => Some(m), _ => None }).collect()
}
pub fn mark(ctx: &egui::Context, layer: egui::LayerId) -> usize { ctx.graphics_mut(|g| g.entry(layer).next_idx().0) }

/// What of a triangle is left of (`keep` = -1) or right of (1) a line across.
fn cut(v: &[Vertex], x: f32, keep: f32) -> Vec<Vertex> {
    let mut out = Vec::with_capacity(v.len() + 1);
    for (n, a) in v.iter().enumerate() {
        let b = &v[(n + 1) % v.len()];
        let (da, db) = ((a.pos.x - x) * keep, (b.pos.x - x) * keep);
        if da >= 0.0 { out.push(*a) }
        if da * db < 0.0 {
            let k = da / (da - db);
            let c = |p: u8, q: u8| (p as f32 + (q as f32 - p as f32) * k).round() as u8;
            let (p, q) = (a.color.to_array(), b.color.to_array());
            out.push(Vertex { pos: a.pos + (b.pos - a.pos) * k, uv: a.uv + (b.uv - a.uv) * k, color: Color32::from_rgba_premultiplied(c(p[0], q[0]), c(p[1], q[1]), c(p[2], q[2]), c(p[3], q[3])) });
        }
    }
    out
}

/// Draws the turning page: `front` is the right page of `a`, `back` the left page of `b`, both where they lie when flat.
pub fn draw(p: &egui::Painter, t: f32, sheet: Rect, front: &[Mesh], back: &[Mesh]) {
    let (mid, half, cy) = (sheet.center().x, sheet.width() / 2.0, sheet.center().y);
    let v = bend(t, half);
    let d = half / PARTS as f32;
    // the shadow it throws on the pages below, softest where the edge is high
    let (edge, high) = (v[PARTS].0, v.iter().map(|q| q.2).fold(0.0, f32::max) / half);
    let far = if edge >= 0.0 { (edge + 26.0 + 90.0 * high).min(half) } else { (edge - 26.0 - 90.0 * high).max(-half) };
    let mut m = Mesh::default();
    let dark = Color32::from_black_alpha((95.0 * (1.0 - 0.45 * high) * (high * 6.0).min(1.0)) as u8);
    for (x, c) in [(0.0, dark), (edge * 0.9, dark), (far, Color32::TRANSPARENT)] { for y in [sheet.top(), sheet.bottom()] { m.colored_vertex(pos2(mid + x, y), c) } }
    for k in [0, 2] { m.add_triangle(k, k + 1, k + 2); m.add_triangle(k + 1, k + 2, k + 3) }
    p.add(m);
    // from the lowest part to the highest
    let mut parts: Vec<usize> = (0..PARTS).collect();
    parts.sort_by(|a, b| (v[*a].2 + v[*a + 1].2).total_cmp(&(v[*b].2 + v[*b + 1].2)));
    for k in parts {
        let (l, r) = (v[k], v[k + 1]);
        let up = r.0 >= l.0;
        // where this part lies on the flat page; the last one takes the soft edge along
        let (u0, u1) = (k as f32 * d, if k + 1 == PARTS { half + 3.0 } else { (k + 1) as f32 * d });
        let side = if up { 1.0 } else { -1.0 };
        let light = 1.0 - 0.26 * l.3.sin().abs() * if up { 0.75 } else { 1.0 };
        let shade = |c: Color32| { let [r, g, b, a] = c.to_array(); let f = |x: u8| (x as f32 * light) as u8; Color32::from_rgba_premultiplied(f(r), f(g), f(b), a) };
        for from in if up { front } else { back } {
            let mut m = Mesh::with_texture(from.texture_id);
            for i in from.indices.chunks_exact(3) {
                let tri = [from.vertices[i[0] as usize], from.vertices[i[1] as usize], from.vertices[i[2] as usize]];
                let u = tri.map(|q| (q.pos.x - mid) * side);
                let (lo, hi) = (u[0].min(u[1]).min(u[2]), u[0].max(u[1]).max(u[2]));
                if hi <= u0 || lo >= u1 { continue }
                let poly = if lo >= u0 && hi <= u1 { tri.to_vec() } else { cut(&cut(&tri, mid + side * u0, side), mid + side * u1, -side) };
                if poly.len() < 3 { continue }
                let n = m.vertices.len() as u32;
                for q in &poly {
                    let k = ((q.pos.x - mid) * side - u0) / d;
                    m.vertices.push(Vertex { pos: pos2(mid + l.0 + (r.0 - l.0) * k, cy + (q.pos.y - cy) * (l.1 + (r.1 - l.1) * k)), uv: q.uv, color: shade(q.color) });
                }
                for j in 1..poly.len() as u32 - 1 { m.add_triangle(n, n + j, n + j + 1) }
            }
            if !m.is_empty() { p.add(m); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_page_stays_under_the_mouse() {
        for far in [110.0, 200.0, 333.0, 422.0] {
            let mut was = f32::MAX;
            for n in 0..=50 { let t = n as f32 / 50.0; let v = bend(t, 422.0); let k = far / 422.0 * PARTS as f32; let i = (k as usize).min(PARTS - 1); let x = v[i].0 + (v[i + 1].0 - v[i].0) * (k - i as f32); // it grows a little as it comes nearer
                assert!(x < was + 5.0, "{far} {t}"); was = was.min(x) }
            for x in [-0.95, -0.4, 0.0, 0.3, 0.95f32] { let x = x * far; let v = bend(under(x, far, 422.0), 422.0); let k = far / 422.0 * PARTS as f32; let i = (k as usize).min(PARTS - 1); let got = v[i].0 + (v[i + 1].0 - v[i].0) * (k - i as f32); assert!((got - x).abs() < 1.0, "{far} {x} {got}") }
        }
        // flat at both ends
        for (t, s) in [(0.0, 1.0), (1.0, -1.0)] { let v = bend(t, 422.0); assert!((v[PARTS].0 - 422.0 * s).abs() < 0.1 && v[PARTS].2.abs() < 0.1) }
    }
    #[test]
    fn let_go() {
        let mut t = Turn::hold(3, true, 800.0, 450.0, 422.0, 0.0);
        t.step(0.016, Some(790.0), 450.0, 422.0);
        assert_eq!(t.release(0.02), 3);
        let mut t = Turn::hold(3, true, 800.0, 450.0, 422.0, 0.0);
        for n in 1..40 { t.step(n as f64 * 0.016, Some(800.0 - n as f32 * 14.0), 450.0, 422.0); }
        assert_eq!(t.release(0.7), 4);
        assert!(!t.step(0.75, None, 450.0, 422.0) && t.step(2.0, None, 450.0, 422.0) && t.t == 1.0);
        // thrown: only a little way, but fast
        let mut t = Turn::hold(3, true, 860.0, 450.0, 422.0, 0.0);
        for n in 1..6 { t.step(n as f64 * 0.016, Some(860.0 - n as f32 * 50.0), 450.0, 422.0); }
        assert!(t.t < 0.5 && t.release(0.08) == 4);
        assert_eq!((Turn::go(5, 2, 0.0).a, Turn::go(5, 2, 0.0).t), (2, 1.0));
    }
    #[test]
    fn cutting_keeps_the_middle() {
        let q = |x: f32, y: f32| Vertex { pos: pos2(x, y), uv: pos2(x, y), color: Color32::WHITE };
        let v = cut(&cut(&[q(0.0, 0.0), q(10.0, 0.0), q(0.0, 10.0)], 2.0, 1.0), 5.0, -1.0);
        assert!(v.iter().all(|q| (2.0..=5.0).contains(&q.pos.x) && q.pos == q.uv));
        let area = (0..v.len()).map(|n| { let (a, b) = (v[n].pos, v[(n + 1) % v.len()].pos); a.x * b.y - b.x * a.y }).sum::<f32>().abs() / 2.0;
        assert!((area - 19.5).abs() < 0.01, "{area}");
    }
}
