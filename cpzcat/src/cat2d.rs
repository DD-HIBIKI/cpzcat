// cat2d.rs — Faithful 1:1 port of KuroCat's 2D vector engine (src/catEngine.ts
// + src/catNameTag2d.ts + src/keyboardLayout.ts, MIT © qianyiai & contributors)
// to zero-dependency Rust for the Cardputer Zero's 320x170 panel.
//
// Coordinates inside this module match KuroCat's logical 2D canvas space (y-down,
// catCenterX = 196, catTopY = 82, catBaseY = 308, kbCenter = (214, 353)), and
// are transformed cleanly to the target viewport when emitting batched RGBA
// vertices `[x, y, r, g, b, a]` for 2x supersampled GLES2 rendering.

use std::f32::consts::{PI, TAU};
use crate::skin::CatSkin;

pub type Color = [f32; 4];

#[derive(Clone, Copy, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    #[inline]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[inline]
fn clamp(v: f32, lo: f32, hi: f32) -> f32 {
    v.max(lo).min(hi)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp((x - a) / (b - a).max(1e-6), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn rgba_hex(rgb: u32, a: f32) -> Color {
    [
        ((rgb >> 16) & 0xff) as f32 / 255.0,
        ((rgb >> 8) & 0xff) as f32 / 255.0,
        (rgb & 0xff) as f32 / 255.0,
        a,
    ]
}

#[inline]
fn with_alpha(c: Color, mult: f32) -> Color {
    [c[0], c[1], c[2], clamp(c[3] * mult, 0.0, 1.0)]
}

#[inline]
fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let u = clamp(t, 0.0, 1.0);
    [
        lerp(a[0], b[0], u),
        lerp(a[1], b[1], u),
        lerp(a[2], b[2], u),
        lerp(a[3], b[3], u),
    ]
}

// ------------------------------------------------------------ PRNG (xorshift32)
struct Rng(u32);

impl Rng {
    fn new(seed: u32) -> Self {
        Self(if seed == 0 { 0x6d2b_79f5 } else { seed })
    }
    fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    fn f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }
    fn usize(&mut self, n: usize) -> usize {
        (self.next_u32() as usize) % n.max(1)
    }
}

// -------------------------------------------------- 240Hz damped harmonic spring
#[derive(Clone, Copy)]
struct Spring {
    x: f32,
    v: f32,
    hz: f32,
    damping: f32,
}

impl Spring {
    const fn new(initial: f32, hz: f32, damping: f32) -> Self {
        Self {
            x: initial,
            v: 0.0,
            hz,
            damping,
        }
    }

    fn step(&mut self, target: f32, dt: f32) -> f32 {
        let w = TAU * self.hz;
        let n = ((dt * 240.0).ceil() as usize).clamp(1, 32);
        let h = dt / n as f32;
        for _ in 0..n {
            self.v += (w * w * (target - self.x) - 2.0 * self.damping * w * self.v) * h;
            self.x += self.v * h;
        }
        self.x
    }

    fn kick(&mut self, dv: f32) {
        self.v += dv;
    }
}

// ------------------------------------------------------ 2D Canvas batch builder
#[derive(Clone, Copy)]
struct Mat2D {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    tx: f32,
    ty: f32,
}

impl Mat2D {
    const ID: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
    };

    #[inline]
    fn mul(self, o: Self) -> Self {
        Self {
            a: self.a * o.a + self.c * o.b,
            b: self.b * o.a + self.d * o.b,
            c: self.a * o.c + self.c * o.d,
            d: self.b * o.c + self.d * o.d,
            tx: self.a * o.tx + self.c * o.ty + self.tx,
            ty: self.b * o.tx + self.d * o.ty + self.ty,
        }
    }

    #[inline]
    fn apply(self, x: f32, y: f32) -> Vec2 {
        Vec2::new(self.a * x + self.c * y + self.tx, self.b * x + self.d * y + self.ty)
    }
}

/// Immediate-mode 2D vector canvas emitting interleaved `[x, y, r, g, b, a]`
/// triangle vertices in screen pixels (x right 0..320, y down 0..170).
pub struct Canvas2D {
    pub verts: Vec<f32>,
    xf: Mat2D,
    alpha: f32,
    stack: Vec<(Mat2D, f32)>,
}

impl Canvas2D {
    pub fn new(cap_verts: usize) -> Self {
        Self {
            verts: Vec::with_capacity(cap_verts * 6),
            xf: Mat2D::ID,
            alpha: 1.0,
            stack: Vec::with_capacity(16),
        }
    }

    pub fn clear(&mut self) {
        self.verts.clear();
        self.xf = Mat2D::ID;
        self.alpha = 1.0;
        self.stack.clear();
    }

    fn save(&mut self) {
        self.stack.push((self.xf, self.alpha));
    }

    fn restore(&mut self) {
        if let Some((xf, a)) = self.stack.pop() {
            self.xf = xf;
            self.alpha = a;
        }
    }

    fn translate(&mut self, x: f32, y: f32) {
        self.xf = self.xf.mul(Mat2D {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx: x,
            ty: y,
        });
    }

    fn rotate(&mut self, rad: f32) {
        let (s, c) = rad.sin_cos();
        self.xf = self.xf.mul(Mat2D {
            a: c,
            b: s,
            c: -s,
            d: c,
            tx: 0.0,
            ty: 0.0,
        });
    }

    fn scale(&mut self, sx: f32, sy: f32) {
        self.xf = self.xf.mul(Mat2D {
            a: sx,
            b: 0.0,
            c: 0.0,
            d: sy,
            tx: 0.0,
            ty: 0.0,
        });
    }

    fn mul_alpha(&mut self, a: f32) {
        self.alpha *= clamp(a, 0.0, 1.0);
    }

    #[inline]
    fn push_v(&mut self, x: f32, y: f32, col: Color) {
        let p = self.xf.apply(x, y);
        let a = col[3] * self.alpha;
        self.verts.extend_from_slice(&[p.x, p.y, col[0], col[1], col[2], a]);
    }

    #[inline]
    fn tri(&mut self, p0: Vec2, c0: Color, p1: Vec2, c1: Color, p2: Vec2, c2: Color) {
        self.push_v(p0.x, p0.y, c0);
        self.push_v(p1.x, p1.y, c1);
        self.push_v(p2.x, p2.y, c2);
    }

    fn fill_fan(&mut self, center: Vec2, ring: &[Vec2], col: Color) {
        if ring.len() < 3 {
            return;
        }
        for i in 0..ring.len() {
            let p0 = ring[i];
            let p1 = ring[(i + 1) % ring.len()];
            self.tri(center, col, p0, col, p1, col);
        }
    }

    fn fill_convex(&mut self, pts: &[Vec2], col: Color) {
        if pts.len() < 3 {
            return;
        }
        let mut cx = 0.0;
        let mut cy = 0.0;
        for p in pts {
            cx += p.x;
            cy += p.y;
        }
        let inv = 1.0 / pts.len() as f32;
        self.fill_fan(Vec2::new(cx * inv, cy * inv), pts, col);
    }

    fn fill_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, rot: f32, seg: usize, col: Color) {
        if rx <= 0.01 || ry <= 0.01 || self.alpha * col[3] <= 0.002 {
            return;
        }
        let (sr, cr) = rot.sin_cos();
        let center = Vec2::new(cx, cy);
        let mut prev = Vec2::new(cx + rx * cr, cy + rx * sr);
        for i in 1..=seg {
            let a = (i as f32 / seg as f32) * TAU;
            let ex = a.cos() * rx;
            let ey = a.sin() * ry;
            let cur = Vec2::new(cx + ex * cr - ey * sr, cy + ex * sr + ey * cr);
            self.tri(center, col, prev, col, cur, col);
            prev = cur;
        }
    }

    fn fill_soft_shadow_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, rot: f32, seg: usize, alpha: f32) {
        if alpha <= 0.004 || rx <= 0.1 || ry <= 0.1 {
            return;
        }
        let inner = [0.04, 0.05, 0.08, alpha];
        let outer = [0.04, 0.05, 0.08, 0.0];
        let (sr, cr) = rot.sin_cos();
        let center = Vec2::new(cx, cy);
        let mut prev = Vec2::new(cx + rx * cr, cy + rx * sr);
        for i in 1..=seg {
            let a = (i as f32 / seg as f32) * TAU;
            let ex = a.cos() * rx;
            let ey = a.sin() * ry;
            let cur = Vec2::new(cx + ex * cr - ey * sr, cy + ex * sr + ey * cr);
            self.tri(center, inner, prev, outer, cur, outer);
            prev = cur;
        }
    }

    fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, col: Color) {
        let p0 = Vec2::new(x, y);
        let p1 = Vec2::new(x + w, y);
        let p2 = Vec2::new(x + w, y + h);
        let p3 = Vec2::new(x, y + h);
        self.tri(p0, col, p1, col, p2, col);
        self.tri(p0, col, p2, col, p3, col);
    }

    fn fill_round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, col: Color) {
        let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
        if r <= 0.25 {
            self.fill_rect(x, y, w, h, col);
            return;
        }
        let mut pts = Vec::with_capacity(16);
        let corners = [
            (x + w - r, y + r, -PI * 0.5, 0.0),
            (x + w - r, y + h - r, 0.0, PI * 0.5),
            (x + r, y + h - r, PI * 0.5, PI),
            (x + r, y + r, PI, PI * 1.5),
        ];
        for (cx, cy, a0, a1) in corners {
            for k in 0..=3 {
                let a = lerp(a0, a1, k as f32 / 3.0);
                pts.push(Vec2::new(cx + a.cos() * r, cy + a.sin() * r));
            }
        }
        self.fill_fan(Vec2::new(x + w * 0.5, y + h * 0.5), &pts, col);
    }

    fn trapezoid_pts(top_hw: f32, bot_hw: f32, top_y: f32, bot_y: f32, r: f32) -> Vec<Vec2> {
        let mut pts = Vec::with_capacity(32);
        let mut push_quad = |p0: Vec2, p1: Vec2, p2: Vec2| {
            for k in 0..=4 {
                let t = k as f32 / 4.0;
                let mt = 1.0 - t;
                pts.push(Vec2::new(
                    mt * mt * p0.x + 2.0 * mt * t * p1.x + t * t * p2.x,
                    mt * mt * p0.y + 2.0 * mt * t * p1.y + t * t * p2.y,
                ));
            }
        };
        // Exact trapezoidPath from catEngine.ts lines 7311-7330
        push_quad(
            Vec2::new(top_hw - r, top_y),
            Vec2::new(top_hw, top_y),
            Vec2::new(top_hw + 1.0, top_y + r),
        );
        push_quad(
            Vec2::new(bot_hw, bot_y - r),
            Vec2::new(bot_hw, bot_y),
            Vec2::new(bot_hw - r, bot_y),
        );
        push_quad(
            Vec2::new(-bot_hw + r, bot_y),
            Vec2::new(-bot_hw, bot_y),
            Vec2::new(-bot_hw, bot_y - r),
        );
        push_quad(
            Vec2::new(-top_hw - 1.0, top_y + r),
            Vec2::new(-top_hw, top_y),
            Vec2::new(-top_hw + r, top_y),
        );
        pts
    }

    fn fill_trapezoid(&mut self, top_hw: f32, bot_hw: f32, top_y: f32, bot_y: f32, r: f32, col: Color) {
        let pts = Self::trapezoid_pts(top_hw, bot_hw, top_y, bot_y, r);
        self.fill_fan(Vec2::new(0.0, (top_y + bot_y) * 0.5), &pts, col);
    }

    fn stroke_closed_loop(&mut self, pts: &[Vec2], width: f32, col: Color) {
        if pts.len() < 3 {
            return;
        }
        let hw = width * 0.5;
        let n = pts.len();
        let mut inner = Vec::with_capacity(n);
        let mut outer = Vec::with_capacity(n);
        for i in 0..n {
            let p_prev = pts[(i + n - 1) % n];
            let p_cur = pts[i];
            let p_next = pts[(i + 1) % n];
            let d0 = Vec2::new(p_cur.x - p_prev.x, p_cur.y - p_prev.y);
            let d1 = Vec2::new(p_next.x - p_cur.x, p_next.y - p_cur.y);
            let l0 = (d0.x * d0.x + d0.y * d0.y).sqrt().max(1e-4);
            let l1 = (d1.x * d1.x + d1.y * d1.y).sqrt().max(1e-4);
            let n0 = Vec2::new(-d0.y / l0, d0.x / l0);
            let n1 = Vec2::new(-d1.y / l1, d1.x / l1);
            let mx = n0.x + n1.x;
            let my = n0.y + n1.y;
            let ml = (mx * mx + my * my).sqrt().max(1e-4);
            let nx = mx / ml;
            let ny = my / ml;
            outer.push(Vec2::new(p_cur.x + nx * hw, p_cur.y + ny * hw));
            inner.push(Vec2::new(p_cur.x - nx * hw, p_cur.y - ny * hw));
        }
        for i in 0..n {
            let j = (i + 1) % n;
            self.tri(outer[i], col, outer[j], col, inner[j], col);
            self.tri(outer[i], col, inner[j], col, inner[i], col);
        }
    }

    /// Stroke an open polyline with smooth normals, per-vertex color/alpha gradient, and optional round caps.
    fn stroke_polyline_grad(
        &mut self,
        pts: &[Vec2],
        width: f32,
        cols: &[Color],
        round_caps: bool,
    ) {
        let n = pts.len();
        if n < 2 || cols.len() != n {
            return;
        }
        let hw = width * 0.5;
        let mut left = Vec::with_capacity(n);
        let mut right = Vec::with_capacity(n);
        for i in 0..n {
            let (tx, ty) = if i == 0 {
                (pts[1].x - pts[0].x, pts[1].y - pts[0].y)
            } else if i == n - 1 {
                (pts[n - 1].x - pts[n - 2].x, pts[n - 1].y - pts[n - 2].y)
            } else {
                let d0x = pts[i].x - pts[i - 1].x;
                let d0y = pts[i].y - pts[i - 1].y;
                let l0 = (d0x * d0x + d0y * d0y).sqrt().max(1e-4);
                let d1x = pts[i + 1].x - pts[i].x;
                let d1y = pts[i + 1].y - pts[i].y;
                let l1 = (d1x * d1x + d1y * d1y).sqrt().max(1e-4);
                (d0x / l0 + d1x / l1, d0y / l0 + d1y / l1)
            };
            let l = (tx * tx + ty * ty).sqrt().max(1e-4);
            let nx = -ty / l * hw;
            let ny = tx / l * hw;
            left.push(Vec2::new(pts[i].x + nx, pts[i].y + ny));
            right.push(Vec2::new(pts[i].x - nx, pts[i].y - ny));
        }
        for i in 0..n - 1 {
            let c0 = cols[i];
            let c1 = cols[i + 1];
            self.tri(left[i], c0, left[i + 1], c1, right[i + 1], c1);
            self.tri(left[i], c0, right[i + 1], c1, right[i], c0);
        }
        if round_caps {
            let cap_seg = if width > 8.0 { 14 } else { 8 };
            if cols[0][3] > 0.01 {
                self.fill_ellipse(pts[0].x, pts[0].y, hw, hw, 0.0, cap_seg, cols[0]);
            }
            if cols[n - 1][3] > 0.01 {
                self.fill_ellipse(pts[n - 1].x, pts[n - 1].y, hw, hw, 0.0, cap_seg, cols[n - 1]);
            }
        }
    }

    fn stroke_polyline(&mut self, pts: &[Vec2], width: f32, col: Color, round_caps: bool) {
        let cols = vec![col; pts.len()];
        self.stroke_polyline_grad(pts, width, &cols, round_caps);
    }

    fn stroke_quad(&mut self, p0: Vec2, p1: Vec2, p2: Vec2, width: f32, col: Color, segs: usize, round_caps: bool) {
        let mut pts = Vec::with_capacity(segs + 1);
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let mt = 1.0 - t;
            pts.push(Vec2::new(
                mt * mt * p0.x + 2.0 * mt * t * p1.x + t * t * p2.x,
                mt * mt * p0.y + 2.0 * mt * t * p1.y + t * t * p2.y,
            ));
        }
        self.stroke_polyline(&pts, width, col, round_caps);
    }

    fn stroke_cubic(
        &mut self,
        p0: Vec2,
        p1: Vec2,
        p2: Vec2,
        p3: Vec2,
        width: f32,
        col: Color,
        segs: usize,
        round_caps: bool,
    ) {
        let mut pts = Vec::with_capacity(segs + 1);
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let mt = 1.0 - t;
            pts.push(Vec2::new(
                mt * mt * mt * p0.x
                    + 3.0 * mt * mt * t * p1.x
                    + 3.0 * mt * t * t * p2.x
                    + t * t * t * p3.x,
                mt * mt * mt * p0.y
                    + 3.0 * mt * mt * t * p1.y
                    + 3.0 * mt * t * t * p2.y
                    + t * t * t * p3.y,
            ));
        }
        self.stroke_polyline(&pts, width, col, round_caps);
    }

    fn stroke_line(&mut self, a: Vec2, b: Vec2, width: f32, col: Color, round_caps: bool) {
        self.stroke_polyline(&[a, b], width, col, round_caps);
    }
}

/// Sutherland-Hodgman clip a convex polygon against half-plane `a*x + b*y + c >= 0`.
fn clip_poly_halfplane(poly: &[Vec2], a: f32, b: f32, c: f32) -> Vec<Vec2> {
    if poly.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(poly.len() + 2);
    let n = poly.len();
    for i in 0..n {
        let p0 = poly[i];
        let p1 = poly[(i + 1) % n];
        let d0 = a * p0.x + b * p0.y + c;
        let d1 = a * p1.x + b * p1.y + c;
        if d0 >= 0.0 {
            out.push(p0);
        }
        if (d0 >= 0.0) != (d1 >= 0.0) {
            let t = d0 / (d0 - d1);
            out.push(Vec2::new(p0.x + (p1.x - p0.x) * t, p0.y + (p1.y - p0.y) * t));
        }
    }
    out
}

// ---------------------------------------------- Exact KuroCat 65% keyboard map
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KeyAccent {
    Normal,
    Mod,
    Orange,
}

#[derive(Clone, Copy)]
pub struct KeySpec {
    pub id: &'static str,
    pub row: u8,
    pub u_start: f32,
    pub u_width: f32,
    pub accent: KeyAccent,
    pub hid: u8,
}

pub const KB_TOTAL_UNITS: f32 = 15.0;
pub const KB_TOTAL_ROWS: f32 = 5.0;

// Exact 65% mechanical keyboard from KuroCat src/keyboardLayout.ts (with
// orange gamer WASD + Enter accents matching user's KuroCat screenshot!)
pub const KEYS_65: &[KeySpec] = &[
    // Row 0: Esc + 1..0 + - + = + Backspace (15U)
    KeySpec { id: "esc", row: 0, u_start: 0.0, u_width: 1.0, accent: KeyAccent::Mod, hid: 0x29 },
    KeySpec { id: "1", row: 0, u_start: 1.0, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x1e },
    KeySpec { id: "2", row: 0, u_start: 2.0, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x1f },
    KeySpec { id: "3", row: 0, u_start: 3.0, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x20 },
    KeySpec { id: "4", row: 0, u_start: 4.0, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x21 },
    KeySpec { id: "5", row: 0, u_start: 5.0, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x22 },
    KeySpec { id: "6", row: 0, u_start: 6.0, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x23 },
    KeySpec { id: "7", row: 0, u_start: 7.0, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x24 },
    KeySpec { id: "8", row: 0, u_start: 8.0, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x25 },
    KeySpec { id: "9", row: 0, u_start: 9.0, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x26 },
    KeySpec { id: "0", row: 0, u_start: 10.0, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x27 },
    KeySpec { id: "minus", row: 0, u_start: 11.0, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x2d },
    KeySpec { id: "equal", row: 0, u_start: 12.0, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x2e },
    KeySpec { id: "bs", row: 0, u_start: 13.0, u_width: 2.0, accent: KeyAccent::Mod, hid: 0x2a },
    // Row 1: Tab + Q..P + [ ] \ (15U)
    KeySpec { id: "tab", row: 1, u_start: 0.0, u_width: 1.5, accent: KeyAccent::Mod, hid: 0x2b },
    KeySpec { id: "q", row: 1, u_start: 1.5, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x14 },
    KeySpec { id: "w", row: 1, u_start: 2.5, u_width: 1.0, accent: KeyAccent::Orange, hid: 0x1a },
    KeySpec { id: "e", row: 1, u_start: 3.5, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x08 },
    KeySpec { id: "r", row: 1, u_start: 4.5, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x15 },
    KeySpec { id: "t", row: 1, u_start: 5.5, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x17 },
    KeySpec { id: "y", row: 1, u_start: 6.5, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x1c },
    KeySpec { id: "u", row: 1, u_start: 7.5, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x18 },
    KeySpec { id: "i", row: 1, u_start: 8.5, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x0c },
    KeySpec { id: "o", row: 1, u_start: 9.5, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x12 },
    KeySpec { id: "p", row: 1, u_start: 10.5, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x13 },
    KeySpec { id: "lb", row: 1, u_start: 11.5, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x2f },
    KeySpec { id: "rb", row: 1, u_start: 12.5, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x30 },
    KeySpec { id: "bslash", row: 1, u_start: 13.5, u_width: 1.5, accent: KeyAccent::Mod, hid: 0x31 },
    // Row 2: Caps + A..L + ; ' + Enter (15U)
    KeySpec { id: "caps", row: 2, u_start: 0.0, u_width: 1.75, accent: KeyAccent::Mod, hid: 0x39 },
    KeySpec { id: "a", row: 2, u_start: 1.75, u_width: 1.0, accent: KeyAccent::Orange, hid: 0x04 },
    KeySpec { id: "s", row: 2, u_start: 2.75, u_width: 1.0, accent: KeyAccent::Orange, hid: 0x16 },
    KeySpec { id: "d", row: 2, u_start: 3.75, u_width: 1.0, accent: KeyAccent::Orange, hid: 0x07 },
    KeySpec { id: "f", row: 2, u_start: 4.75, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x09 },
    KeySpec { id: "g", row: 2, u_start: 5.75, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x0a },
    KeySpec { id: "h", row: 2, u_start: 6.75, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x0b },
    KeySpec { id: "j", row: 2, u_start: 7.75, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x0d },
    KeySpec { id: "k", row: 2, u_start: 8.75, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x0e },
    KeySpec { id: "l", row: 2, u_start: 9.75, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x0f },
    KeySpec { id: "semi", row: 2, u_start: 10.75, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x33 },
    KeySpec { id: "quote", row: 2, u_start: 11.75, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x34 },
    KeySpec { id: "enter", row: 2, u_start: 12.75, u_width: 2.25, accent: KeyAccent::Orange, hid: 0x28 },
    // Row 3: LShift + Z..M + , . / + RShift (15U)
    KeySpec { id: "lshift", row: 3, u_start: 0.0, u_width: 2.25, accent: KeyAccent::Mod, hid: 0xe1 },
    KeySpec { id: "z", row: 3, u_start: 2.25, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x1d },
    KeySpec { id: "x", row: 3, u_start: 3.25, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x1b },
    KeySpec { id: "c", row: 3, u_start: 4.25, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x06 },
    KeySpec { id: "v", row: 3, u_start: 5.25, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x19 },
    KeySpec { id: "b", row: 3, u_start: 6.25, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x05 },
    KeySpec { id: "n", row: 3, u_start: 7.25, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x11 },
    KeySpec { id: "m", row: 3, u_start: 8.25, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x10 },
    KeySpec { id: "comma", row: 3, u_start: 9.25, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x36 },
    KeySpec { id: "dot", row: 3, u_start: 10.25, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x37 },
    KeySpec { id: "slash", row: 3, u_start: 11.25, u_width: 1.0, accent: KeyAccent::Normal, hid: 0x38 },
    KeySpec { id: "rshift", row: 3, u_start: 12.25, u_width: 2.75, accent: KeyAccent::Mod, hid: 0xe5 },
    // Row 4: Ctrl Win Alt Space Alt Left Down Up Right (15U)
    KeySpec { id: "lctrl", row: 4, u_start: 0.0, u_width: 1.25, accent: KeyAccent::Mod, hid: 0xe0 },
    KeySpec { id: "lwin", row: 4, u_start: 1.25, u_width: 1.25, accent: KeyAccent::Mod, hid: 0xe3 },
    KeySpec { id: "lalt", row: 4, u_start: 2.5, u_width: 1.25, accent: KeyAccent::Mod, hid: 0xe2 },
    KeySpec { id: "space", row: 4, u_start: 3.75, u_width: 6.25, accent: KeyAccent::Normal, hid: 0x2c },
    KeySpec { id: "ralt", row: 4, u_start: 10.0, u_width: 1.0, accent: KeyAccent::Mod, hid: 0xe6 },
    KeySpec { id: "left", row: 4, u_start: 11.0, u_width: 1.0, accent: KeyAccent::Mod, hid: 0x50 },
    KeySpec { id: "down", row: 4, u_start: 12.0, u_width: 1.0, accent: KeyAccent::Mod, hid: 0x51 },
    KeySpec { id: "up", row: 4, u_start: 13.0, u_width: 1.0, accent: KeyAccent::Mod, hid: 0x52 },
    KeySpec { id: "right", row: 4, u_start: 14.0, u_width: 1.0, accent: KeyAccent::Mod, hid: 0x4f },
];

pub fn hid_label(usage: u8, mods: u8) -> &'static str {
    let shift = (mods & 0x02) != 0;
    match usage {
        0x04 => "A",
        0x05 => "B",
        0x06 => "C",
        0x07 => "D",
        0x08 => "E",
        0x09 => "F",
        0x0a => "G",
        0x0b => "H",
        0x0c => "I",
        0x0d => "J",
        0x0e => "K",
        0x0f => "L",
        0x10 => "M",
        0x11 => "N",
        0x12 => "O",
        0x13 => "P",
        0x14 => "Q",
        0x15 => "R",
        0x16 => "S",
        0x17 => "T",
        0x18 => "U",
        0x19 => "V",
        0x1a => "W",
        0x1b => "X",
        0x1c => "Y",
        0x1d => "Z",
        0x1e => if shift { "!" } else { "1" },
        0x1f => if shift { "@" } else { "2" },
        0x20 => if shift { "#" } else { "3" },
        0x21 => if shift { "$" } else { "4" },
        0x22 => if shift { "%" } else { "5" },
        0x23 => if shift { "^" } else { "6" },
        0x24 => if shift { "&" } else { "7" },
        0x25 => if shift { "*" } else { "8" },
        0x26 => if shift { "(" } else { "9" },
        0x27 => if shift { ")" } else { "0" },
        0x28 => "ENT",
        0x29 => "ESC",
        0x2a => "DEL",
        0x2b => "TAB",
        0x2c => "SPC",
        0x2d => if shift { "_" } else { "-" },
        0x2e => if shift { "+" } else { "=" },
        0x2f => if shift { "{" } else { "[" },
        0x30 => if shift { "}" } else { "]" },
        0x31 => if shift { "|" } else { "\\" },
        0x33 => if shift { ":" } else { ";" },
        0x34 => if shift { "\"" } else { "'" },
        0x35 => if shift { "~" } else { "`" },
        0x36 => if shift { "<" } else { "," },
        0x37 => if shift { ">" } else { "." },
        0x38 => if shift { "?" } else { "/" },
        0x39 => "CAP",
        0x4f => "RT",
        0x50 => "LT",
        0x51 => "DN",
        0x52 => "UP",
        0x4a => "HOM",
        0x4c => "DEL",
        0x4d => "END",
        _ => "KEY",
    }
}

pub fn find_key_index(hid: u8) -> Option<usize> {
    if hid == 0x35 {
        return Some(0); // grave -> esc
    }
    if hid == 0x4c {
        return KEYS_65.iter().position(|k| k.id == "bs");
    }
    KEYS_65.iter().position(|k| k.hid == hid)
}

// --------------------------------------------------- Exact KuroCat BODY_SLICES
// Exact measured pixel silhouette half-width profile from KuroCat src/catEngine.ts
const BODY_SLICES: &[(f32, f32)] = &[
    (0.12, 49.0), // forehead / ear base
    (0.21, 56.0), // eye line
    (0.30, 60.0), // chubby cheeks widest
    (0.38, 52.0), // gentle neck indent
    (0.47, 54.0), // upper chest
    (0.57, 62.0), // mid chest
    (0.68, 70.0), // plump belly
    (0.79, 73.0), // widest soft thighs
    (0.90, 69.0), // lower thigh curve
    (0.97, 58.0), // tapers softly inward at base
    (1.00, 46.0), // cozy bottom rest
];

const CAT_CENTER_X: f32 = 196.0;
const CAT_TOP_Y: f32 = 82.0;
const CAT_BASE_Y: f32 = 308.0;
const CAT_HEIGHT: f32 = 226.0;

const KB_CENTER_X: f32 = 214.0;
const KB_CENTER_Y: f32 = 353.0;
const KB_WIDTH: f32 = 266.0;
const KB_HEIGHT: f32 = 74.0;
const KB_TILT_RAD: f32 = 3.4 * PI / 180.0;

// --------------------------------------------------------- Paw, Tail & FX state
#[derive(Clone, Copy, PartialEq, Eq)]
enum PawSide {
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PawMode {
    Idle,
    Curled,
    Poke,
    Groom,
    Stretch,
}

#[derive(Clone, Copy)]
struct SmearFrame {
    sx: f32,
    sy: f32,
    px: f32,
    py: f32,
    alpha: f32,
}

struct PawState {
    side: PawSide,
    shoulder_norm_y: f32,
    shoulder_half_x: f32,
    pos: Vec2,
    target: Vec2,
    mode: PawMode,
    idle_weight: f32,
    curl_weight: f32,
    poke_time: f32,
    hold_until: f32,
    impact_squash: f32,
    smears: Vec<SmearFrame>,
}

struct TailState {
    active: bool,
    target_x: f32,
    target_y: f32,
    tip_x: f32,
    tip_y: f32,
    reach: f32,
    hover: f32,
    tap_at: f32,
    pat_at: f32,
    release_at: f32,
    impact_squash: f32,
    cross_left: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IdleKind {
    Tilt,
    Ear,
    SlowBlink,
    Look,
    Tail,
    Doze,
    Yawn,
    Stretch,
    Groom,
}

#[derive(Clone, Copy)]
struct IdleAct {
    kind: IdleKind,
    t0: f32,
    dur: f32,
    side: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FxKind {
    Bang,
    Dust,
    SleepZ,
    Sparkle,
}

#[derive(Clone, Copy)]
struct FxParticle {
    kind: FxKind,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    size: f32,
    created_at: f32,
    lifetime: f32,
}

// ------------------------------------------------------------ Main 2D Engine
pub struct KuroCat2D {
    elapsed: f32,
    rng: Rng,

    // 240Hz spring hierarchy (exact frequencies & damping from catEngine.ts)
    eye_x_spring: Spring,
    eye_y_spring: Spring,
    ear_perk_spring: Spring,
    head_tilt_spring: Spring,
    face_turn_spring: Spring,
    spine_lean_spring: Spring,
    hunch_spring: Spring,
    squash_spring: Spring,
    cross_spring: Spring,
    desk_hop_spring: Spring,
    bell_spring: Spring,

    // Live animation channels
    eye_look_x: f32,
    eye_look_y: f32,
    face_turn_x: f32,
    spine_lean: f32,
    head_tilt: f32,
    typing_hunch: f32,
    typing_sway: f32,
    typing_sway_vel: f32,
    typing_groove_phase: f32,
    last_key_bias: f32,
    strike_rock: f32,
    strike_rock_vel: f32,
    body_bob: f32,
    kb_bounce: f32,
    desk_hop_y: f32,
    prev_neck_x: f32,
    has_prev_neck: bool,

    // Oscillators & blinking
    breath_phase: f32,
    tail_drift_phase: f32,
    next_blink_at: f32,
    blink_progress: f32,
    is_blinking: bool,
    ear_twitch_l: f32,
    ear_twitch_r: f32,

    // Typing cadence, WPM, grumpy mode, sleep
    recent_keys: Vec<f32>,
    wpm_keys: Vec<f32>,
    typing_energy: f32,
    last_key_at: f32,
    last_space_left: bool,
    annoy: f32,
    last_poke_at: f32,
    is_cross: bool,
    cross_since: f32,
    cross_amount: f32,
    cross_huff_dir: f32,
    thump_phase: f32,
    thump_lift: f32,
    thump_lash: f32,
    last_slam_at: f32,

    asleep: bool,
    sleep_amount: f32,
    wake_at: f32,
    next_z_at: f32,

    // Idle life vignettes
    idle_act: Option<IdleAct>,
    next_idle_at: f32,
    yawn_done_idle: bool,
    doze_done_idle: bool,
    doze_jolt_fired: bool,
    groom_sparkle_fired: bool,
    doze_lid_close: f32,
    doze_nod: f32,
    yawn_amount: f32,
    stretch_amount: f32,
    groom_amount: f32,
    groom_lick_amount: f32,
    groom_ear_l: f32,
    groom_ear_r: f32,

    // Limbs & keyboard state
    left_paw: PawState,
    right_paw: PawState,
    tail: TailState,
    key_press: [f32; 64],
    key_hold_until: [f32; 64],
    fx: Vec<FxParticle>,

    // Accessories & appearance
    pub collar_enabled: bool,
    pub skin: CatSkin,
    headset_on: bool,
    headset_spring: Spring,
}

impl KuroCat2D {
    pub fn new() -> Self {
        Self {
            elapsed: 0.0,
            rng: Rng::new(0x51a7_c0de),

            eye_x_spring: Spring::new(0.0, 9.5, 0.96),
            eye_y_spring: Spring::new(0.0, 9.5, 0.96),
            ear_perk_spring: Spring::new(0.0, 5.2, 0.36),
            head_tilt_spring: Spring::new(0.0, 2.6, 0.62),
            face_turn_spring: Spring::new(0.0, 2.9, 0.74),
            spine_lean_spring: Spring::new(0.0, 1.9, 0.72),
            hunch_spring: Spring::new(0.0, 2.0, 0.68),
            squash_spring: Spring::new(0.0, 2.6, 0.54),
            cross_spring: Spring::new(0.0, 1.9, 0.86),
            desk_hop_spring: Spring::new(0.0, 9.2, 0.34),
            bell_spring: Spring::new(0.0, 2.9, 0.32),

            eye_look_x: 0.0,
            eye_look_y: 0.0,
            face_turn_x: 0.0,
            spine_lean: 0.0,
            head_tilt: 0.0,
            typing_hunch: 0.0,
            typing_sway: 0.0,
            typing_sway_vel: 0.0,
            typing_groove_phase: 0.0,
            last_key_bias: 0.0,
            strike_rock: 0.0,
            strike_rock_vel: 0.0,
            body_bob: 0.0,
            kb_bounce: 0.0,
            desk_hop_y: 0.0,
            prev_neck_x: CAT_CENTER_X,
            has_prev_neck: false,

            breath_phase: 0.0,
            tail_drift_phase: 0.0,
            next_blink_at: 2.6,
            blink_progress: 0.0,
            is_blinking: false,
            ear_twitch_l: 0.0,
            ear_twitch_r: 0.0,

            recent_keys: Vec::with_capacity(32),
            wpm_keys: Vec::with_capacity(64),
            typing_energy: 0.0,
            last_key_at: -10.0,
            last_space_left: false,
            annoy: 0.0,
            last_poke_at: -10.0,
            is_cross: false,
            cross_since: -10.0,
            cross_amount: 0.0,
            cross_huff_dir: -1.0,
            thump_phase: 0.0,
            thump_lift: 0.0,
            thump_lash: 0.0,
            last_slam_at: -10.0,

            asleep: false,
            sleep_amount: 0.0,
            wake_at: -10.0,
            next_z_at: 0.0,

            idle_act: None,
            next_idle_at: 4.5,
            yawn_done_idle: false,
            doze_done_idle: false,
            doze_jolt_fired: false,
            groom_sparkle_fired: false,
            doze_lid_close: 0.0,
            doze_nod: 0.0,
            yawn_amount: 0.0,
            stretch_amount: 0.0,
            groom_amount: 0.0,
            groom_lick_amount: 0.0,
            groom_ear_l: 0.0,
            groom_ear_r: 0.0,

            left_paw: PawState {
                side: PawSide::Left,
                shoulder_norm_y: 0.65,
                shoulder_half_x: -43.0,
                pos: Vec2::new(CAT_CENTER_X - 18.0, CAT_BASE_Y),
                target: Vec2::new(CAT_CENTER_X - 18.0, CAT_BASE_Y),
                mode: PawMode::Idle,
                idle_weight: 1.0,
                curl_weight: 0.0,
                poke_time: 1.0,
                hold_until: -10.0,
                impact_squash: 0.0,
                smears: Vec::with_capacity(4),
            },
            right_paw: PawState {
                side: PawSide::Right,
                shoulder_norm_y: 0.65,
                shoulder_half_x: 43.0,
                pos: Vec2::new(CAT_CENTER_X + 18.0, CAT_BASE_Y),
                target: Vec2::new(CAT_CENTER_X + 18.0, CAT_BASE_Y),
                mode: PawMode::Idle,
                idle_weight: 1.0,
                curl_weight: 0.0,
                poke_time: 1.0,
                hold_until: -10.0,
                impact_squash: 0.0,
                smears: Vec::with_capacity(4),
            },
            tail: TailState {
                active: false,
                target_x: 320.0,
                target_y: 345.0,
                tip_x: 320.0,
                tip_y: 250.0,
                reach: 0.0,
                hover: 0.0,
                tap_at: -10.0,
                pat_at: -10.0,
                release_at: -10.0,
                impact_squash: 0.0,
                cross_left: 0.0,
            },
            key_press: [0.0; 64],
            key_hold_until: [-10.0; 64],
            fx: Vec::with_capacity(16),
            collar_enabled: true,
            skin: CatSkin::Black,
            headset_on: false,
            headset_spring: Spring::new(0.0, 5.4, 0.70),
        }
    }

    pub fn set_skin(&mut self, skin: CatSkin) {
        self.skin = skin;
    }

    pub fn set_headset(&mut self, on: bool) {
        if on != self.headset_on {
            self.headset_on = on;
            if on {
                self.headset_spring.kick(2.2);
            }
        }
    }

    pub fn force_headset_settled(&mut self, on: bool) {
        self.headset_on = on;
        self.headset_spring.x = if on { 1.0 } else { 0.0 };
        self.headset_spring.v = 0.0;
    }

    /// Current live typing speed in WPM (5 chars = 1 word, rolling 5s window).
    pub fn wpm(&self) -> u32 {
        let count = self.wpm_keys.len() as f32;
        ((count / 5.0) * 12.0).round() as u32
    }

    pub fn typing_energy(&self) -> f32 {
        self.typing_energy
    }

    pub fn mood_label(&self) -> &'static str {
        if self.sleep_amount > 0.55 {
            "ZZZ..."
        } else if self.cross_amount > 0.35 {
            "GRUMPY!"
        } else if self.yawn_amount > 0.25 {
            "YAWN"
        } else if self.stretch_amount > 0.25 {
            "STRETCH"
        } else if self.groom_amount > 0.25 {
            "GROOM"
        } else if self.elapsed - self.last_key_at < 0.75 {
            "TYPING"
        } else {
            "IDLE"
        }
    }

    // --------------------------------------------------- Demo / snapshot helpers
    #[allow(dead_code)]
    pub fn force_yawn(&mut self) {
        self.wake_cat(false);
        self.idle_act = Some(IdleAct {
            kind: IdleKind::Yawn,
            t0: self.elapsed,
            dur: 2.5,
            side: 1.0,
        });
    }

    #[allow(dead_code)]
    pub fn force_cross(&mut self) {
        self.wake_cat(false);
        self.is_cross = true;
        self.annoy = 0.95;
        self.cross_since = self.elapsed;
        self.last_poke_at = self.elapsed;
        self.cross_huff_dir = -1.0;
        self.idle_act = None;
    }

    #[allow(dead_code)]
    pub fn force_sleep(&mut self) {
        self.asleep = true;
        self.is_cross = false;
        self.idle_act = None;
        self.next_z_at = self.elapsed;
    }

    // ------------------------------------------------------- Spine & keyboard math
    fn spine_point(&self, t: f32, breath: f32) -> Vec2 {
        let u = clamp(1.0 - t, 0.0, 1.0);
        let shear = u * u * (3.0 - 2.0 * u);
        let lean_x = (self.spine_lean * 46.0 + self.typing_sway * 25.0 + self.strike_rock * 10.0) * shear;
        let sway_dip_y = self.typing_sway.abs() * 4.0 * shear;
        let sleep_sink_y = self.sleep_amount * 16.5 * shear;
        let squash_dip_y = self.squash_spring.x * 6.5 * shear;
        let doze_drop_y = self.doze_nod * 15.5 * shear;
        let yawn_lift_y = -self.yawn_amount * 6.5 * shear;
        let stretch_curve_y = self.stretch_amount * (-9.5 * shear + 8.5 * (t * PI).sin());
        let hunch_y = (self.typing_hunch * 13.0 + self.body_bob * 3.2 + breath) * shear
            + sway_dip_y
            + sleep_sink_y
            + squash_dip_y
            + doze_drop_y
            + yawn_lift_y
            + stretch_curve_y;
        let lean_drop_y = self.spine_lean.abs() * 6.0 * shear;
        Vec2::new(
            CAT_CENTER_X + lean_x,
            CAT_TOP_Y + t * CAT_HEIGHT + hunch_y + lean_drop_y,
        )
    }

    fn live_shoulder(&self, paw: &PawState, breath: f32) -> Vec2 {
        let sp = self.spine_point(paw.shoulder_norm_y, breath);
        Vec2::new(sp.x + paw.shoulder_half_x, sp.y)
    }

    fn live_curled_pos(&self, paw: &PawState, breath: f32) -> Vec2 {
        let sp = self.spine_point(0.84, breath);
        let phase_off = if paw.side == PawSide::Left { 0.0 } else { PI };
        let bob = (self.elapsed * 12.0 + phase_off).sin() * (1.5 + self.typing_energy * 2.0);
        let x_off = if paw.side == PawSide::Left { -24.0 } else { 24.0 };
        Vec2::new(sp.x + x_off, sp.y + bob)
    }

    fn project_kb_point(u_col: f32, row_pos: f32) -> Vec2 {
        // Cat-facing (180 deg rotated, matching user's KuroCat screenshot!)
        let screen_u = KB_TOTAL_UNITS - u_col;
        let screen_row = KB_TOTAL_ROWS - row_pos;
        let pad_x = 7.0;
        let pad_y = 6.0;
        let inner_w = KB_WIDTH - pad_x * 2.0;
        let inner_h = KB_HEIGHT - pad_y * 2.0;
        let local_x = -inner_w * 0.5 + (screen_u / KB_TOTAL_UNITS) * inner_w;
        let local_y = -inner_h * 0.5 + (screen_row / KB_TOTAL_ROWS) * inner_h;
        let depth = 0.94 + (screen_row / KB_TOTAL_ROWS) * 0.09;
        let px = local_x * depth;
        let py = local_y;
        let (s, c) = KB_TILT_RAD.sin_cos();
        Vec2::new(KB_CENTER_X + px * c - py * s, KB_CENTER_Y + px * s + py * c)
    }

    fn key_world_center(spec: &KeySpec) -> Vec2 {
        let u_clamped = clamp(spec.u_start + spec.u_width * 0.5, 0.65, KB_TOTAL_UNITS - 0.65);
        let mut row_pos = spec.row as f32 + 0.5;
        if spec.row == 0 {
            row_pos = 0.68;
        }
        Self::project_kb_point(u_clamped, row_pos)
    }

    fn clamp_to_kb_surface(pt: Vec2) -> Vec2 {
        let dx = pt.x - KB_CENTER_X;
        let dy = pt.y - KB_CENTER_Y;
        let (s, c) = (-KB_TILT_RAD).sin_cos();
        let lx = dx * c - dy * s;
        let ly = dx * s + dy * c;
        let cx = clamp(lx, -(KB_WIDTH * 0.5 - 15.0), KB_WIDTH * 0.5 - 15.0);
        let cy = clamp(ly, -(KB_HEIGHT * 0.5 - 8.0), KB_HEIGHT * 0.5 - 14.0);
        let (rs, rc) = KB_TILT_RAD.sin_cos();
        Vec2::new(KB_CENTER_X + cx * rc - cy * rs, KB_CENTER_Y + cx * rs + cy * rc)
    }

    fn tail_target_point(spec: &KeySpec) -> Vec2 {
        if spec.id == "space" {
            let space_u = spec.u_start + spec.u_width * 0.24;
            return Self::clamp_to_kb_surface(Self::project_kb_point(space_u, spec.row as f32 + 0.5));
        }
        Self::clamp_to_kb_surface(Self::key_world_center(spec))
    }

    // ------------------------------------------------------------- Input events
    fn wake_cat(&mut self, abrupt: bool) {
        if self.asleep {
            self.asleep = false;
            if abrupt {
                self.wake_at = self.elapsed;
                self.squash_spring.kick(-1.9);
                self.ear_perk_spring.kick(2.4);
            }
        }
        self.yawn_done_idle = false;
        self.doze_done_idle = false;
        if let Some(act) = self.idle_act {
            if matches!(
                act.kind,
                IdleKind::Doze | IdleKind::Yawn | IdleKind::Stretch | IdleKind::Groom
            ) {
                self.idle_act = None;
            }
        }
    }

    pub fn on_generic_key(&mut self) {
        // Fallback when only raw pulse arrives: cycle realistic keys so both paws & tail play!
        const DEMO_HIDS: &[u8] = &[
            0x04, 0x16, 0x07, 0x1a, 0x09, 0x0d, 0x0e, 0x0f, 0x14, 0x08, 0x15, 0x17, 0x2c, 0x28,
        ];
        let hid = DEMO_HIDS[self.rng.usize(DEMO_HIDS.len())];
        self.on_hid_key(hid, 0);
    }

    pub fn on_hid_key(&mut self, hid: u8, _mods: u8) {
        let now = self.elapsed;
        self.wake_cat(true);
        let key_idx = find_key_index(hid).unwrap_or_else(|| {
            // Map any unmapped usage cleanly across main alpha keys
            15 + (hid as usize % 26)
        });
        let spec = KEYS_65[key_idx];

        self.key_press[key_idx] = 1.0;
        self.key_hold_until[key_idx] = now + 0.11;

        self.last_key_at = now;
        self.recent_keys.push(now);
        if self.recent_keys.len() > 28 {
            self.recent_keys.remove(0);
        }
        self.wpm_keys.push(now);
        if self.wpm_keys.len() > 80 {
            self.wpm_keys.remove(0);
        }

        // Key mashing (4+ keys within 180ms) irritates the cat slightly
        let burst = self
            .recent_keys
            .iter()
            .rev()
            .take_while(|&&t| now - t <= 0.18)
            .count();
        if burst >= 4 {
            self.annoy = (self.annoy + 0.32).min(1.0);
            self.last_poke_at = now;
        }

        self.body_bob = (self.body_bob + 0.65).min(1.15);
        self.kb_bounce = (self.kb_bounce + 0.45).min(1.0);
        self.squash_spring.kick(1.85);

        if self.rng.f32() < 0.16 {
            if self.rng.f32() < 0.5 {
                self.ear_twitch_l = 1.0;
            } else {
                self.ear_twitch_r = 1.0;
            }
        }

        let key_col_center = spec.u_start + spec.u_width * 0.5;
        let screen_key_col = KB_TOTAL_UNITS - key_col_center; // cat-facing
        let key_bias = clamp((screen_key_col - KB_TOTAL_UNITS * 0.5) / (KB_TOTAL_UNITS * 0.34), -1.0, 1.0);
        self.last_key_bias = key_bias;
        self.typing_groove_phase += 1.22;

        // Smart tail-patting: Enter, Esc, Backspace, Tab, Caps, LShift (cat-facing right edge!),
        // or rapid 3rd-hand hits when both paws are busy!
        let left_busy = self.left_paw.mode == PawMode::Poke && now < self.left_paw.hold_until;
        let right_busy = self.right_paw.mode == PawMode::Poke && now < self.right_paw.hold_until;
        let is_tail_key = matches!(spec.id, "enter" | "esc" | "tab" | "caps" | "lshift" | "lctrl")
            || (spec.id == "bs" && (left_busy || right_busy))
            || (left_busy && right_busy);

        if is_tail_key {
            let pt = Self::tail_target_point(&spec);
            if !self.tail.active && self.tail.reach < 0.08 {
                let hip = self.spine_point(0.84, 0.0);
                self.tail.tip_x = hip.x + 126.0;
                self.tail.tip_y = hip.y - 37.0;
            }
            self.tail.active = true;
            self.tail.target_x = pt.x;
            self.tail.target_y = pt.y;
            let since_pat = now - self.tail.pat_at;
            self.tail.pat_at = now;
            if since_pat >= 0.26 {
                self.tail.tap_at = now;
            }
            self.tail.release_at = now + 0.16;
            self.tail.impact_squash = 1.0;

            let side_sign = if pt.x >= CAT_CENTER_X { 1.0 } else { -1.0 };
            self.strike_rock_vel += side_sign * (0.95 + self.typing_energy * 0.65);
            self.squash_spring.kick(0.95);
            self.head_tilt_spring.kick(side_sign * 0.32);
            self.bell_spring.kick(side_sign * 1.15);
            self.typing_sway_vel +=
                (key_bias * 1.15 + self.typing_groove_phase.cos() * 0.75) * (0.85 + self.typing_energy * 0.35);
            return;
        }

        // Choose left or right paw
        let use_left = if spec.id == "space" {
            self.last_space_left = !self.last_space_left;
            self.last_space_left
        } else {
            screen_key_col < 7.5
        };

        let target_raw = if spec.id == "space" {
            let space_u = if use_left {
                spec.u_start + spec.u_width * 0.68
            } else {
                spec.u_start + spec.u_width * 0.32
            };
            Self::project_kb_point(space_u, spec.row as f32 + 0.5)
        } else {
            Self::key_world_center(&spec)
        };
        let target_pt = Self::clamp_to_kb_surface(target_raw);

        let side_sign = if use_left { -1.0 } else { 1.0 };
        self.strike_rock_vel += side_sign * (1.75 + self.typing_energy * 1.25);
        self.head_tilt_spring.kick(side_sign * 0.42);
        self.bell_spring.kick(side_sign * 1.05);
        self.typing_sway_vel +=
            (key_bias * 2.1 + self.typing_groove_phase.cos() * 1.65) * (0.9 + self.typing_energy * 0.45);

        let prev_sh = if use_left {
            self.live_shoulder(&self.left_paw, 0.0)
        } else {
            self.live_shoulder(&self.right_paw, 0.0)
        };
        let curled_start = if use_left {
            self.live_curled_pos(&self.left_paw, 0.0)
        } else {
            self.live_curled_pos(&self.right_paw, 0.0)
        };

        let (chosen, other) = if use_left {
            (&mut self.left_paw, &mut self.right_paw)
        } else {
            (&mut self.right_paw, &mut self.left_paw)
        };

        if chosen.mode == PawMode::Poke {
            let dist = ((target_pt.x - chosen.pos.x).powi(2) + (target_pt.y - chosen.pos.y).powi(2)).sqrt();
            if dist > 22.0 {
                chosen.smears.push(SmearFrame {
                    sx: prev_sh.x,
                    sy: prev_sh.y,
                    px: chosen.pos.x,
                    py: chosen.pos.y,
                    alpha: 0.28,
                });
                if chosen.smears.len() > 3 {
                    chosen.smears.remove(0);
                }
            }
        }
        if chosen.mode == PawMode::Curled || chosen.mode == PawMode::Idle {
            chosen.pos = curled_start;
        }
        chosen.mode = PawMode::Poke;
        chosen.idle_weight = 0.0;
        chosen.curl_weight = 0.0;
        chosen.target = target_pt;
        chosen.poke_time = 0.0;
        chosen.hold_until = now + 0.11;
        chosen.impact_squash = 0.85;

        if other.mode == PawMode::Idle {
            other.mode = PawMode::Curled;
        }
    }

    // ---------------------------------------------------------- Physics update
    pub fn update(&mut self, dt_raw: f32) {
        let dt = clamp(dt_raw, 0.001, 0.05);
        self.elapsed += dt;
        let now = self.elapsed;

        // Keycap animations decay
        for i in 0..KEYS_65.len() {
            if now > self.key_hold_until[i] && self.key_press[i] > 0.0 {
                self.key_press[i] = (self.key_press[i] - dt * 5.2).max(0.0);
            }
        }

        // Rolling typing cadence & WPM windows
        self.recent_keys.retain(|&t| now - t <= 0.95);
        self.wpm_keys.retain(|&t| now - t <= 5.0);
        let target_energy = (self.recent_keys.len() as f32 / 7.0).min(1.0);
        self.typing_energy += (target_energy - self.typing_energy) * (1.0 - (-9.0 * dt).exp());

        let is_typing_recently = (now - self.last_key_at < 0.65) || self.tail.active;

        // Sleep after 24s idle (unless an active vignette is playing)
        let idle_s = now - self.last_key_at;
        let blocking_sleep = self.idle_act.map_or(false, |a| {
            matches!(a.kind, IdleKind::Doze | IdleKind::Yawn | IdleKind::Stretch | IdleKind::Groom)
        });
        if !self.asleep && !blocking_sleep && idle_s > 24.0 {
            self.asleep = true;
            self.is_cross = false;
            self.idle_act = None;
            self.next_z_at = now + 0.8;
        }
        let want_sleep = if self.asleep { 1.0 } else { 0.0 };
        let sleep_rate = if self.asleep { 1.5 } else { 6.5 };
        self.sleep_amount += (want_sleep - self.sleep_amount) * (1.0 - (-sleep_rate * dt).exp());
        if self.sleep_amount < 0.002 && !self.asleep {
            self.sleep_amount = 0.0;
        }

        // Phase-integrated breath & tail drift
        let breath_freq = 2.1 - self.sleep_amount * 0.95;
        self.breath_phase = (self.breath_phase + dt * breath_freq) % TAU;
        let tail_freq = 0.9 + self.typing_energy * 1.4;
        self.tail_drift_phase = (self.tail_drift_phase + dt * tail_freq) % TAU;

        // Grumpy mode from sustained fast typing (>8.5 CPS)
        if !self.asleep {
            let cps = self.recent_keys.len() as f32 / 0.95;
            if cps > 8.5 {
                self.annoy = (self.annoy + (cps - 8.5) * 0.055 * dt).min(1.0);
                self.last_poke_at = now;
            } else if self.is_cross && now - self.last_key_at < 0.9 && self.recent_keys.len() >= 4 {
                self.last_poke_at = now;
            }
            if now - self.last_poke_at > 2.2 {
                self.annoy = (self.annoy - 0.15 * dt).max(0.0);
            }
            if !self.is_cross && self.annoy >= 0.62 {
                self.is_cross = true;
                self.cross_since = now;
                self.cross_huff_dir = if self.rng.f32() < 0.5 { -1.0 } else { 1.0 };
                self.thump_phase = 0.0;
                self.idle_act = None;
            } else if self.is_cross && self.annoy < 0.26 && now - self.cross_since > 3.2 {
                self.is_cross = false;
            }
        } else {
            self.is_cross = false;
            self.annoy = (self.annoy - 0.35 * dt).max(0.0);
        }
        self.cross_amount = clamp(
            self.cross_spring.step(if self.is_cross { 1.0 } else { 0.0 }, dt),
            0.0,
            1.0,
        );

        // Idle life vignettes scheduler
        if let Some(act) = self.idle_act {
            if now > act.t0 + act.dur {
                self.idle_act = None;
            }
        }
        if self.idle_act.is_none() && !self.asleep && !self.is_cross && !is_typing_recently {
            if !self.doze_done_idle && idle_s > 17.0 && idle_s < 22.5 {
                self.doze_done_idle = true;
                self.doze_jolt_fired = false;
                let side = if self.rng.f32() < 0.5 { -1.0 } else { 1.0 };
                self.idle_act = Some(IdleAct { kind: IdleKind::Doze, t0: now, dur: 3.5, side });
                self.next_idle_at = now + 4.8;
            } else if !self.yawn_done_idle && idle_s > 11.5 && idle_s < 16.5 {
                self.yawn_done_idle = true;
                let side = if self.rng.f32() < 0.5 { -1.0 } else { 1.0 };
                self.idle_act = Some(IdleAct { kind: IdleKind::Yawn, t0: now, dur: 2.5, side });
                self.next_idle_at = now + 4.2;
            } else if now >= self.next_idle_at && idle_s > 2.6 {
                const POOL_SHORT: &[IdleKind] = &[
                    IdleKind::Tilt,
                    IdleKind::Tilt,
                    IdleKind::Ear,
                    IdleKind::SlowBlink,
                    IdleKind::Look,
                    IdleKind::Tail,
                ];
                const POOL_LONG: &[IdleKind] = &[
                    IdleKind::Tilt,
                    IdleKind::Ear,
                    IdleKind::SlowBlink,
                    IdleKind::Look,
                    IdleKind::Tail,
                    IdleKind::Groom,
                    IdleKind::Stretch,
                    IdleKind::Yawn,
                ];
                let pool = if idle_s > 7.5 { POOL_LONG } else { POOL_SHORT };
                let kind = pool[self.rng.usize(pool.len())];
                let dur = match kind {
                    IdleKind::Tilt => 1.9,
                    IdleKind::Ear => 0.46,
                    IdleKind::SlowBlink => 1.45,
                    IdleKind::Look => 2.1,
                    IdleKind::Tail => 1.1,
                    IdleKind::Doze => 3.5,
                    IdleKind::Yawn => 2.5,
                    IdleKind::Stretch => 2.7,
                    IdleKind::Groom => 3.4,
                };
                self.doze_jolt_fired = false;
                self.groom_sparkle_fired = false;
                let side = if self.rng.f32() < 0.5 { -1.0 } else { 1.0 };
                self.idle_act = Some(IdleAct { kind, t0: now, dur, side });
                self.next_idle_at = now + dur + 3.0 + self.rng.f32() * 4.0;
            }
        }

        let act = self.idle_act;
        let act_u = act.map_or(0.0, |a| clamp((now - a.t0) / a.dur, 0.0, 1.0));
        let act_env = if act.is_some() {
            smoothstep(0.0, 0.25, act_u) * (1.0 - smoothstep(0.7, 1.0, act_u))
        } else {
            0.0
        };

        let mut target_doze_lid = 0.0f32;
        let mut target_doze_nod = 0.0f32;
        let mut target_yawn = 0.0f32;
        let mut target_stretch = 0.0f32;
        let mut target_groom = 0.0f32;
        let mut target_groom_lick = 0.0f32;
        let mut target_ear_l = 0.0f32;
        let mut target_ear_r = 0.0f32;
        let mut groom_head_bob = 0.0f32;
        let mut groom_head_tilt = 0.0f32;
        let mut doze_tilt = 0.0f32;

        if let Some(a) = act {
            match a.kind {
                IdleKind::Doze => {
                    if act_u < 0.54 {
                        let p = act_u / 0.54;
                        let dip = if p < 0.42 {
                            (p / 0.42 * PI).sin() * 0.45
                        } else {
                            smoothstep(0.38, 1.0, p)
                        };
                        target_doze_lid = (0.25 + dip * 0.65).min(0.86);
                        target_doze_nod = dip;
                        doze_tilt = a.side * 0.14 * dip;
                    } else {
                        if !self.doze_jolt_fired {
                            self.doze_jolt_fired = true;
                            self.squash_spring.kick(-2.2);
                            self.head_tilt_spring.kick(-a.side * 1.6);
                            self.ear_perk_spring.kick(2.6);
                            self.ear_twitch_l = 1.0;
                            self.ear_twitch_r = 1.0;
                        }
                        let post = (act_u - 0.54) / 0.46;
                        target_doze_lid = if post > 0.72 {
                            ((post - 0.72) / 0.28 * PI).sin() * 0.75
                        } else {
                            0.0
                        };
                        target_doze_nod = -0.18 * (1.0 - smoothstep(0.0, 0.35, post));
                        doze_tilt = -a.side * 0.12 * ((post / 0.55).min(1.0) * PI).sin();
                    }
                }
                IdleKind::Yawn => {
                    target_yawn = smoothstep(0.06, 0.34, act_u) * (1.0 - smoothstep(0.68, 0.94, act_u));
                    if act_u > 0.82 && act_u < 0.96 {
                        doze_tilt = ((act_u - 0.82) * 58.0).sin() * 0.08 * (1.0 - (act_u - 0.82) / 0.14);
                    }
                }
                IdleKind::Stretch => {
                    target_stretch = smoothstep(0.06, 0.28, act_u) * (1.0 - smoothstep(0.74, 0.96, act_u));
                }
                IdleKind::Groom => {
                    target_groom = smoothstep(0.0, 0.14, act_u) * (1.0 - smoothstep(0.86, 1.0, act_u));
                    if (0.12..0.44).contains(&act_u) {
                        let lp = ((act_u - 0.12) / 0.32) * 2.0;
                        let beat = (lp.fract() * PI).sin();
                        target_groom_lick = beat;
                        groom_head_bob = beat * 0.45;
                        groom_head_tilt = a.side * 0.13;
                    } else if (0.44..0.84).contains(&act_u) {
                        let wp = ((act_u - 0.44) / 0.40) * 2.0;
                        let frac = wp.fract();
                        let contact = (smoothstep(0.18, 0.78, frac) * PI).sin();
                        if a.side < 0.0 {
                            target_ear_l = contact;
                        } else {
                            target_ear_r = contact;
                        }
                        groom_head_tilt = a.side * (-0.10 + (frac * PI).sin() * 0.18);
                    } else if act_u >= 0.84 && !self.groom_sparkle_fired {
                        self.groom_sparkle_fired = true;
                        let hp = self.spine_point(0.24, 0.0);
                        for k in 0..2 {
                            let kf = k as f32;
                            self.fx.push(FxParticle {
                                kind: FxKind::Sparkle,
                                x: hp.x + a.side * (34.0 + kf * 14.0),
                                y: hp.y - 10.0 + kf * 16.0,
                                vx: a.side * (10.0 + kf * 6.0),
                                vy: -18.0 - kf * 8.0,
                                size: 10.0 - kf * 2.0,
                                created_at: now,
                                lifetime: 0.64,
                            });
                        }
                    }
                }
                _ => {}
            }
        }

        let vig = 1.0 - (-12.0 * dt).exp();
        self.doze_lid_close += (target_doze_lid - self.doze_lid_close) * vig;
        self.doze_nod += (target_doze_nod - self.doze_nod) * (1.0 - (-9.0 * dt).exp());
        self.yawn_amount += (target_yawn - self.yawn_amount) * vig;
        self.stretch_amount += (target_stretch - self.stretch_amount) * (1.0 - (-8.0 * dt).exp());
        self.groom_amount += (target_groom - self.groom_amount) * vig;
        self.groom_lick_amount += (target_groom_lick - self.groom_lick_amount) * (1.0 - (-18.0 * dt).exp());
        self.groom_ear_l += (target_ear_l - self.groom_ear_l) * (1.0 - (-16.0 * dt).exp());
        self.groom_ear_r += (target_ear_r - self.groom_ear_r) * (1.0 - (-16.0 * dt).exp());

        // Posture springs
        let target_hunch = if is_typing_recently {
            0.45 + self.typing_energy * 0.55
        } else {
            groom_head_bob * 0.52
        };
        self.typing_hunch = clamp(self.hunch_spring.step(target_hunch, dt), 0.0, 1.2);
        self.squash_spring.step(
            self.sleep_amount * 0.35 - self.yawn_amount * 0.30 - self.stretch_amount * 0.38,
            dt,
        );

        let rock_acc = -self.strike_rock * 140.0 - self.strike_rock_vel * 14.0;
        self.strike_rock_vel += rock_acc * dt;
        self.strike_rock = clamp(self.strike_rock + self.strike_rock_vel * dt, -1.0, 1.0);

        self.body_bob = (self.body_bob - dt * 11.5).max(0.0);
        self.kb_bounce = (self.kb_bounce - dt * 15.0).max(0.0);

        if is_typing_recently {
            self.typing_groove_phase += dt * (4.8 + self.typing_energy * 5.2);
        }
        let groove = self.typing_groove_phase.sin() * (0.58 + self.typing_energy * 0.44);
        let target_sway = if is_typing_recently {
            clamp(groove * 0.72 + self.last_key_bias * 0.55, -1.1, 1.1)
        } else {
            0.0
        };
        let sway_acc = (target_sway - self.typing_sway) * 118.0 - self.typing_sway_vel * 12.5;
        self.typing_sway_vel += sway_acc * dt;
        self.typing_sway = clamp(self.typing_sway + self.typing_sway_vel * dt, -1.2, 1.2);

        let target_lean = if self.tail.reach > 0.05 {
            let dir = clamp((self.tail.tip_x - CAT_CENTER_X) / (KB_WIDTH * 0.5), -1.0, 1.0);
            dir * 0.14 * self.tail.reach
        } else {
            0.0
        };
        self.spine_lean = self.spine_lean_spring.step(target_lean, dt);

        // Head tilt
        let wake_el = now - self.wake_at;
        let wake_shake = if (0.0..0.55).contains(&wake_el) {
            (wake_el * 36.0).sin() * 0.18 * (1.0 - wake_el / 0.55)
        } else {
            0.0
        };
        let fidget_tilt = match act {
            Some(a) if a.kind == IdleKind::Tilt => a.side * 0.19 * act_env,
            _ => 0.0,
        };
        let desired_tilt = self.typing_sway * 0.18
            + self.typing_hunch * (self.strike_rock * 0.065 - 0.02)
            + self.spine_lean * 0.085
            + fidget_tilt
            + self.sleep_amount * 0.08
            + doze_tilt
            + groom_head_tilt;
        self.head_tilt = self.head_tilt_spring.step(desired_tilt, dt) + wake_shake;

        // Collar bell pendulum reacts smoothly to neck motion
        let neck_x = self.spine_point(0.38, 0.0).x;
        let neck_vx = if self.has_prev_neck {
            (neck_x - self.prev_neck_x) / dt
        } else {
            0.0
        };
        self.prev_neck_x = neck_x;
        self.has_prev_neck = true;
        let bell_target = clamp(-neck_vx * 0.0025, -0.45, 0.45);
        self.bell_spring.step(bell_target, dt);

        // Ear perk / airplane ears & headset drop-on spring
        self.headset_spring
            .step(if self.headset_on { 1.0 } else { 0.0 }, dt);
        let ear_target = 0.12 * self.typing_energy * (1.0 - self.cross_amount)
            - 0.58 * self.cross_amount
            - 0.26 * self.yawn_amount
            - 0.22 * self.stretch_amount
            - 0.12 * self.sleep_amount;
        self.ear_perk_spring.step(ear_target, dt);
        self.ear_twitch_l = (self.ear_twitch_l - dt * 8.0).max(0.0);
        self.ear_twitch_r = (self.ear_twitch_r - dt * 8.0).max(0.0);

        // Tail physics (patting + grumpy 3-beat desk-thump)
        if self.asleep {
            self.tail.active = false;
        }
        let tail_age = (now - self.tail.tap_at).max(0.0);
        let since_pat = now - self.tail.pat_at;
        let tail_pressing = self.tail.active && (since_pat < 0.155 || now < self.tail.release_at);
        let since_rel = (now - self.tail.release_at.max(self.tail.pat_at + 0.155)).max(0.0);
        if self.tail.active && !tail_pressing && since_rel > 0.42 {
            self.tail.active = false;
        }
        let target_reach = if self.tail.active { 1.0 } else { 0.0 };
        let reach_rate = if self.tail.active { 28.0 } else { 9.5 };
        self.tail.reach += (target_reach - self.tail.reach) * (1.0 - (-reach_rate * dt).exp());
        if self.tail.reach < 0.002 && !self.tail.active {
            self.tail.reach = 0.0;
        }
        let target_hover = if self.tail.active {
            if tail_age < 0.075 {
                (tail_age / 0.075 * PI).sin() * 24.0
            } else if tail_pressing {
                0.0
            } else {
                13.0 + (now * 12.0).sin() * 2.2
            }
        } else {
            0.0
        };
        let hover_rate = if tail_age < 0.075 {
            45.0
        } else if tail_pressing {
            52.0
        } else {
            16.0
        };
        self.tail.hover += (target_hover - self.tail.hover) * (1.0 - (-hover_rate * dt).exp());
        let tip_follow = 1.0 - (-34.0 * dt).exp();
        self.tail.tip_x += (self.tail.target_x - self.tail.tip_x) * tip_follow;
        self.tail.tip_y += (self.tail.target_y - self.tail.tip_y) * tip_follow;
        self.tail.impact_squash = (self.tail.impact_squash - dt * 6.5).max(0.0);

        let tail_start_x = self.spine_point(0.84, 0.0).x + 56.0;
        let tip_rel = tail_start_x - 10.0 - self.tail.tip_x;
        let target_cross_left = clamp(tip_rel / (KB_WIDTH * 0.65), 0.0, 1.0);
        self.tail.cross_left += (target_cross_left - self.tail.cross_left) * (1.0 - (-9.0 * dt).exp());

        // Grumpy 3-beat desk-thump
        let mut target_thump_lift = 0.0;
        let mut target_thump_lash = 0.0;
        if self.cross_amount > 0.08 && self.tail.reach < 0.25 {
            let prev = self.thump_phase;
            self.thump_phase += dt * 2.55;
            let beat = self.thump_phase.floor();
            let u = self.thump_phase - beat;
            let resting = (beat as i32) % 4 == 3;
            if !resting {
                target_thump_lift = if u < 0.58 {
                    smoothstep(0.0, 0.58, u)
                } else if u < 0.72 {
                    1.0 - ((u - 0.58) / 0.14).powi(2)
                } else {
                    0.0
                };
            }
            target_thump_lash = (self.thump_phase * PI * 0.5).sin();
            let slam_at = beat + 0.72;
            if !resting && self.is_cross && prev < slam_at && self.thump_phase >= slam_at {
                self.on_tail_desk_slam(now);
            }
        }
        self.thump_lift += (target_thump_lift - self.thump_lift) * (1.0 - (-38.0 * dt).exp());
        self.thump_lash += (target_thump_lash - self.thump_lash) * (1.0 - (-18.0 * dt).exp());
        self.desk_hop_y = self.desk_hop_spring.step(0.0, dt);

        // Sleep Zzz emitter
        if self.sleep_amount > 0.68 && now >= self.next_z_at {
            self.next_z_at = now + 1.35;
            let hp = self.spine_point(0.18, 0.0);
            self.fx.push(FxParticle {
                kind: FxKind::SleepZ,
                x: hp.x + 42.0,
                y: hp.y - 18.0,
                vx: 9.0,
                vy: -24.0,
                size: 13.0,
                created_at: now,
                lifetime: 2.4,
            });
        }

        // Update FX particles
        for p in &mut self.fx {
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            if p.kind == FxKind::Dust {
                p.vx *= (-2.2 * dt).exp();
                p.vy *= (-1.5 * dt).exp();
            }
        }
        self.fx.retain(|p| now - p.created_at < p.lifetime);

        // Blinking
        if !self.is_blinking && now >= self.next_blink_at {
            self.is_blinking = true;
            self.blink_progress = 0.0;
        }
        if self.is_blinking {
            self.blink_progress += dt * 12.0;
            if self.blink_progress >= 2.0 {
                self.is_blinking = false;
                self.blink_progress = 0.0;
                self.next_blink_at = now + 2.8 + self.rng.f32() * 3.6;
            }
        }

        // Silky gaze tracking & 2.5D face turn
        let glance = self.typing_hunch;
        let mut target_gx = glance * clamp(self.typing_sway * 0.55 + self.last_key_bias * 0.35, -1.0, 1.0);
        let mut target_gy = glance * 0.68;
        if let Some(a) = act {
            if a.kind == IdleKind::Look {
                target_gx = lerp(target_gx, a.side * 0.85, act_env);
                target_gy = lerp(target_gy, -0.22, act_env);
            } else if a.kind == IdleKind::Doze && act_u >= 0.54 {
                let post = (act_u - 0.54) / 0.46;
                target_gx = ((post / 0.65).min(1.0) * TAU).sin() * 0.72;
                target_gy = -0.14;
            }
        }
        if self.cross_amount > 0.05 {
            let huff = self.cross_huff_dir * 0.72 * self.cross_amount;
            target_gx = lerp(target_gx, huff, self.cross_amount * 0.62);
        }
        self.eye_look_x = clamp(self.eye_x_spring.step(target_gx, dt), -1.05, 1.05);
        self.eye_look_y = clamp(self.eye_y_spring.step(target_gy, dt), -1.05, 1.05);

        let look_face = match act {
            Some(a) if a.kind == IdleKind::Look => a.side * 5.5 * act_env,
            _ => 0.0,
        };
        let target_face = self.cross_amount * self.cross_huff_dir * 7.5
            + look_face
            + self.spine_lean * 8.0
            + self.typing_sway * 8.5
            + glance * 1.5;
        self.face_turn_x = self.face_turn_spring.step(target_face, dt);

        // Update paws
        let left_groom = matches!(act, Some(a) if a.kind == IdleKind::Groom && a.side < 0.0)
            && self.groom_amount > 0.08;
        let right_groom = matches!(act, Some(a) if a.kind == IdleKind::Groom && a.side > 0.0)
            && self.groom_amount > 0.08;
        let hp = self.spine_point(0.24, 0.0);
        let base_sp = self.spine_point(1.0, 0.0);
        let left_curled = self.live_curled_pos(&self.left_paw, 0.0);
        let right_curled = self.live_curled_pos(&self.right_paw, 0.0);
        let last_key = self.last_key_at;
        let face_x = self.face_turn_x;
        let stretch = self.stretch_amount;

        Self::update_paw(
            &mut self.left_paw,
            dt,
            now,
            last_key,
            left_groom,
            act_u,
            stretch,
            hp,
            base_sp,
            left_curled,
            face_x,
        );
        Self::update_paw(
            &mut self.right_paw,
            dt,
            now,
            last_key,
            right_groom,
            act_u,
            stretch,
            hp,
            base_sp,
            right_curled,
            face_x,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn update_paw(
        paw: &mut PawState,
        dt: f32,
        now: f32,
        last_key_at: f32,
        do_groom: bool,
        act_u: f32,
        stretch: f32,
        head_pt: Vec2,
        base_sp: Vec2,
        curled_pos: Vec2,
        face_turn_x: f32,
    ) {
        let side_sign = if paw.side == PawSide::Left { -1.0 } else { 1.0 };
        let holding = now < paw.hold_until;

        if do_groom && !holding {
            paw.mode = PawMode::Groom;
            let mouth_x = head_pt.x + face_turn_x * 0.55 + side_sign * 14.0;
            let mouth_y = head_pt.y + 20.0;
            if act_u < 0.44 {
                let lick = if act_u > 0.12 {
                    (((act_u - 0.12) / 0.32 * 2.0).fract() * PI).sin()
                } else {
                    0.0
                };
                paw.target = Vec2::new(mouth_x, mouth_y - lick * 5.5);
            } else {
                let wp = (((act_u - 0.44) / 0.40) * 2.0).min(1.999);
                let frac = wp.fract();
                if frac < 0.35 {
                    let u = frac / 0.35;
                    paw.target = Vec2::new(mouth_x + side_sign * 26.0 * u, mouth_y - 52.0 * u);
                } else {
                    let u = (frac - 0.35) / 0.65;
                    paw.target = Vec2::new(
                        head_pt.x + side_sign * (42.0 - u * 16.0),
                        head_pt.y - 34.0 + u * 50.0,
                    );
                }
            }
        } else if stretch > 0.10 && !holding {
            paw.mode = PawMode::Stretch;
            let kb_top_y = KB_CENTER_Y - KB_HEIGHT * 0.28;
            paw.target = Vec2::new(
                CAT_CENTER_X + side_sign * (24.0 + stretch * 34.0),
                CAT_BASE_Y + stretch * (kb_top_y - CAT_BASE_Y + 12.0),
            );
        } else if paw.mode == PawMode::Groom || paw.mode == PawMode::Stretch {
            paw.mode = if holding { PawMode::Poke } else { PawMode::Idle };
        }

        if paw.mode != PawMode::Groom && paw.mode != PawMode::Stretch {
            if holding {
                paw.mode = PawMode::Poke;
                paw.poke_time = (paw.poke_time + dt).min(0.10);
            } else if paw.mode == PawMode::Poke {
                paw.poke_time += dt;
                if paw.poke_time > 0.13 {
                    if now - last_key_at < 0.65 {
                        paw.mode = PawMode::Curled;
                    } else {
                        paw.mode = PawMode::Idle;
                    }
                }
            } else if paw.mode == PawMode::Curled && now - last_key_at > 0.68 {
                paw.mode = PawMode::Idle;
            }

            if paw.mode == PawMode::Curled {
                paw.target = curled_pos;
            } else if paw.mode == PawMode::Idle {
                paw.target = Vec2::new(base_sp.x + side_sign * 19.0, base_sp.y);
            }
        }

        let want_idle = if paw.mode == PawMode::Idle { 1.0 } else { 0.0 };
        let want_curl = if paw.mode == PawMode::Curled { 1.0 } else { 0.0 };
        let blend = 1.0 - (-20.0 * dt).exp();
        paw.idle_weight += (want_idle - paw.idle_weight) * blend;
        paw.curl_weight += (want_curl - paw.curl_weight) * blend;

        let follow_rate = match paw.mode {
            PawMode::Poke => 42.0,
            PawMode::Groom => 24.0,
            _ => 22.0,
        };
        let follow = 1.0 - (-follow_rate * dt).exp();
        paw.pos.x += (paw.target.x - paw.pos.x) * follow;
        paw.pos.y += (paw.target.y - paw.pos.y) * follow;

        if paw.mode == PawMode::Poke {
            let c = Self::clamp_to_kb_surface(paw.pos);
            paw.pos.x = c.x;
            paw.pos.y = paw.pos.y.min(c.y);
        }

        paw.impact_squash = (paw.impact_squash - dt * 7.5).max(0.0);
        for sm in &mut paw.smears {
            sm.alpha -= dt * 3.8;
        }
        paw.smears.retain(|sm| sm.alpha > 0.02);
    }

    fn on_tail_desk_slam(&mut self, now: f32) {
        self.last_slam_at = now;
        let hip = self.spine_point(0.84, 0.0);
        let sx = (hip.x + 128.0).min(388.0);
        let sy = hip.y + 30.0;
        self.fx.push(FxParticle {
            kind: FxKind::Bang,
            x: sx,
            y: sy - 4.0,
            vx: 0.0,
            vy: -8.0,
            size: 16.0,
            created_at: now,
            lifetime: 0.24,
        });
        for s in [-1.0f32, 0.0, 1.0] {
            let r1 = self.rng.f32();
            let r2 = self.rng.f32();
            let r3 = self.rng.f32();
            self.fx.push(FxParticle {
                kind: FxKind::Dust,
                x: sx + s * 6.0,
                y: sy,
                vx: s * 36.0 + (r1 - 0.5) * 14.0,
                vy: -24.0 - r2 * 18.0,
                size: 6.5 + r3 * 2.5,
                created_at: now,
                lifetime: 0.46,
            });
        }
        self.desk_hop_spring.kick(-38.0);
        self.squash_spring.kick(2.4);
    }

    // -------------------------------------------------------------- Rendering
    /// Emit the complete KuroCat 2D scene into `c` mapped to screen space.
    /// `anchor_screen` is where logical `(214, 226)` lands on the 320x170 panel.
    pub fn render(&self, c: &mut Canvas2D, anchor_screen: Vec2, scale: f32) {
        c.save();
        c.translate(anchor_screen.x, anchor_screen.y);
        c.scale(scale, scale);
        c.translate(-214.0, -226.0);

        let breath = self.breath_phase.sin() * (1.0 + self.sleep_amount * 0.65);

        // Layer 1: Tilted 65% mechanical keyboard
        self.draw_keyboard(c);

        // Layer 2: Plush cubic-bezier tail
        self.draw_tail(c);

        // Layer 3: Exact KuroCat body silhouette + hind feet + ears + collar/bell + whiskers + eyes
        self.draw_cat_body(c, breath);

        // Layer 4: Left & right paws (idle 4-line legs / curled belly arm / plump typing arm)
        self.draw_paw(c, &self.left_paw, breath);
        self.draw_paw(c, &self.right_paw, breath);

        // Layer 5: Alive comic FX (anger vein, starburst, dust, Zzz, groom sparkles)
        self.draw_alive_fx(c, breath);

        c.restore();
    }

    // --------------------------------------------------------- Layer 1: Keyboard
    fn draw_keyboard(&self, c: &mut Canvas2D) {
        let pad_x = 7.0;
        let pad_y = 6.0;
        let inner_w = KB_WIDTH - pad_x * 2.0;
        let inner_h = KB_HEIGHT - pad_y * 2.0;
        let top_hw = (KB_WIDTH * 0.955) * 0.5;
        let bot_hw = (KB_WIDTH * 1.035) * 0.5;
        let half_h = KB_HEIGHT * 0.5;
        let row_h = inner_h / KB_TOTAL_ROWS;
        let unit_w = inner_w / KB_TOTAL_UNITS;
        let gap = 1.05;

        c.save();
        c.translate(KB_CENTER_X, KB_CENTER_Y + self.kb_bounce * 1.1 + self.desk_hop_y);
        c.rotate(KB_TILT_RAD);

        // Soft cast shadow under keyboard
        c.fill_soft_shadow_ellipse(0.0, half_h * 0.35 + 5.0, bot_hw * 1.04, half_h * 0.92, 0.0, 24, 0.30);

        // 3D chassis lower lip
        c.fill_trapezoid(top_hw, bot_hw, -half_h + 3.5, half_h + 5.5, 6.5, rgba_hex(0x191a1e, 1.0));
        // Chassis top surface + crisp rim
        let chassis = Canvas2D::trapezoid_pts(top_hw, bot_hw, -half_h, half_h, 6.5);
        c.fill_fan(Vec2::new(0.0, 0.0), &chassis, rgba_hex(0x24262c, 1.0));
        c.stroke_closed_loop(&chassis, 1.3, rgba_hex(0x363840, 1.0));
        // Inner light grey plate
        c.fill_trapezoid(
            top_hw - 5.0,
            bot_hw - 5.0,
            -half_h + 4.0,
            half_h - 4.0,
            3.5,
            rgba_hex(0xd4d6d1, 1.0),
        );

        // Individual keycaps (cat-facing 180° rotated, perspective trapezoid depthScale)
        for (idx, key) in KEYS_65.iter().enumerate() {
            let press = self.key_press[idx];
            let screen_row_top = KB_TOTAL_ROWS - (key.row as f32 + 1.0);
            let screen_u_start = KB_TOTAL_UNITS - (key.u_start + key.u_width);
            let row_center_frac = (screen_row_top + 0.5) / KB_TOTAL_ROWS;
            let depth_scale = 0.94 + row_center_frac * 0.09;

            let raw_x = -inner_w * 0.5 + screen_u_start * unit_w + gap * 0.5;
            let raw_w = key.u_width * unit_w - gap;
            let x = raw_x * depth_scale;
            let w = raw_w * depth_scale;
            let y = -inner_h * 0.5 + screen_row_top * row_h + gap * 0.5 + press * 2.0;
            let h = row_h - gap - 0.8;

            let accent_hex = match self.skin {
                CatSkin::Ragdoll | CatSkin::Siamese => (0x7ac7ff, 0x4690d8),
                _ => (0xd2f244, 0x8cb014),
            };
            let (top_col, side_col) = if press > 0.14 {
                (rgba_hex(accent_hex.0, 1.0), rgba_hex(accent_hex.1, 1.0))
            } else {
                match key.accent {
                    KeyAccent::Orange => (rgba_hex(0xf4a524, 1.0), rgba_hex(0xc27a10, 1.0)),
                    KeyAccent::Mod => (rgba_hex(0xefefeb, 1.0), rgba_hex(0xc7c9c3, 1.0)),
                    KeyAccent::Normal => (rgba_hex(0xf8f8f5, 1.0), rgba_hex(0xd0d2cc, 1.0)),
                }
            };

            c.fill_round_rect(x, y + 1.5, w, h, 1.8, side_col);
            c.fill_round_rect(x, y, w, h - 1.0, 1.8, top_col);

            // Subtle minimalist legend mark on keycaps (readable even at 0.48x!)
            if key.id != "space" {
                let ink = if press > 0.14 {
                    rgba_hex(0x111214, 0.85)
                } else if key.accent == KeyAccent::Orange {
                    rgba_hex(0xffffff, 0.92)
                } else {
                    rgba_hex(0x3a3e48, 0.62)
                };
                let cx = x + w * 0.5;
                let cy = y + (h - 1.0) * 0.5;
                let bar_w = (w * 0.36).clamp(2.4, 7.5);
                c.fill_rect(cx - bar_w * 0.5, cy - 0.85, bar_w, 1.7, ink);
            }
        }

        c.restore();
    }

    // ------------------------------------------------------------- Layer 2: Tail
    fn draw_tail(&self, c: &mut Canvas2D) {
        let now = self.elapsed;
        let act = self.idle_act;
        let act_u = act.map_or(0.0, |a| clamp((now - a.t0) / a.dur, 0.0, 1.0));
        let tail_flick = match act {
            Some(a) if a.kind == IdleKind::Tail => (act_u * TAU).sin() * 7.5,
            _ => 0.0,
        };
        let sway_amp = (1.4 + self.typing_energy * 2.2) * (1.0 - self.sleep_amount * 0.85);
        let drift = self.tail_drift_phase.sin() * sway_amp;
        let hip = self.spine_point(0.84, 0.0);

        let start_x = hip.x + 56.0;
        let start_y = hip.y - 2.0 + self.sleep_amount * 14.0;
        let mut r_cp1_x = start_x + 34.0;
        let mut r_cp1_y = start_y + 4.0 + drift * 0.25;
        let mut r_cp2_x = start_x + 38.0;
        let mut r_cp2_y = start_y - 34.0 + drift * 0.45;
        let mut r_end_x = start_x + 70.0 + drift * 0.35 + tail_flick * 0.4;
        let mut r_end_y = start_y - 35.0 + drift + tail_flick;

        // Sleep curl
        if self.sleep_amount > 0.01 {
            let sl = self.sleep_amount;
            r_cp1_x = lerp(r_cp1_x, start_x + 42.0, sl);
            r_cp1_y = lerp(r_cp1_y, start_y + 14.0, sl);
            r_cp2_x = lerp(r_cp2_x, start_x + 54.0, sl);
            r_cp2_y = lerp(r_cp2_y, start_y + 28.0, sl);
            r_end_x = lerp(r_end_x, start_x + 26.0, sl);
            r_end_y = lerp(r_end_y, start_y + 26.0, sl);
        }

        // Stretch high question-mark tail
        if self.stretch_amount > 0.01 {
            let st = self.stretch_amount;
            let quiver = (self.elapsed * 20.0).sin() * 3.2 * st;
            r_cp1_x = lerp(r_cp1_x, start_x + 24.0, st);
            r_cp1_y = lerp(r_cp1_y, start_y - 26.0, st);
            r_cp2_x = lerp(r_cp2_x, start_x + 44.0, st);
            r_cp2_y = lerp(r_cp2_y, start_y - 76.0, st);
            r_end_x = lerp(r_end_x, start_x + 26.0 + quiver, st);
            r_end_y = lerp(r_end_y, start_y - 82.0, st);
        }

        // Grumpy desk-thump pose
        let r = clamp(self.tail.reach, 0.0, 1.0);
        let smooth_r = r * r * (3.0 - 2.0 * r);
        let thump_blend = self.cross_amount * (1.0 - smooth_r);
        if thump_blend > 0.01 {
            let lift = self.thump_lift;
            let lash = self.thump_lash;
            let max_edge = 392.0f32;
            r_cp1_x = lerp(r_cp1_x, (start_x + 36.0).min(max_edge), thump_blend);
            r_cp1_y = lerp(r_cp1_y, start_y + 14.0 - lift * 16.0, thump_blend);
            r_cp2_x = lerp(r_cp2_x, (start_x + 64.0 - lift * 10.0).min(max_edge), thump_blend);
            r_cp2_y = lerp(r_cp2_y, start_y + 24.0 - lift * 52.0, thump_blend);
            r_end_x = lerp(r_end_x, (start_x + 78.0 - lift * 16.0 + lash * 6.0).min(max_edge), thump_blend);
            r_end_y = lerp(r_end_y, start_y + 30.0 - lift * 76.0, thump_blend);
        }

        // Swan-neck key-patting arch
        let pat_end_x = self.tail.tip_x;
        let pat_end_y = self.tail.tip_y - self.tail.hover - 2.0;
        let max_edge_x = 396.0f32;
        let cross_l = self.tail.cross_left;

        let near_cp1_x = (start_x + 44.0).max(pat_end_x + 32.0).min(max_edge_x);
        let near_cp1_y = start_y - 12.0 - self.tail.hover * 0.35;
        let near_cp2_x = (start_x + 54.0).max(pat_end_x + 40.0).min(max_edge_x);
        let near_cp2_y = (start_y + 24.0).min((start_y + pat_end_y) * 0.5 - 30.0 - self.tail.hover * 0.55);

        let far_cp1_x = (start_x + 56.0).min(max_edge_x);
        let far_cp1_y = start_y + 36.0 - self.tail.hover * 0.25;
        let far_cp2_x = (start_x + pat_end_x) * 0.5 + 24.0;
        let far_cp2_y = (KB_CENTER_Y - KB_HEIGHT * 0.34).max(pat_end_y - 22.0 - self.tail.hover * 0.45);

        let pat_cp1_x = lerp(near_cp1_x, far_cp1_x, cross_l);
        let pat_cp1_y = lerp(near_cp1_y, far_cp1_y, cross_l);
        let pat_cp2_x = lerp(near_cp2_x, far_cp2_x, cross_l);
        let pat_cp2_y = lerp(near_cp2_y, far_cp2_y, cross_l);

        let cp1 = Vec2::new(lerp(r_cp1_x, pat_cp1_x, smooth_r), lerp(r_cp1_y, pat_cp1_y, smooth_r));
        let cp2 = Vec2::new(lerp(r_cp2_x, pat_cp2_x, smooth_r), lerp(r_cp2_y, pat_cp2_y, smooth_r));
        let end = Vec2::new(lerp(r_end_x, pat_end_x, smooth_r), lerp(r_end_y, pat_end_y, smooth_r));
        let tip_angle = (end.y - cp2.y).atan2(end.x - cp2.x);
        let tip_squash = self.tail.impact_squash * smooth_r;

        // Tactile contact shadow directly on the keycap when patting down
        if smooth_r > 0.35 {
            let prox = (1.0 - self.tail.hover / 28.0).max(0.0);
            let sa = smooth_r * prox * 0.34;
            if sa > 0.02 {
                c.fill_ellipse(
                    self.tail.tip_x,
                    self.tail.tip_y + 3.5,
                    12.5 + tip_squash * 3.5,
                    6.2 + tip_squash * 1.4,
                    0.0,
                    18,
                    rgba_hex(0x121620, sa),
                );
            }
        }

        let (tail_col, tail_tip_col, tail_outline, tail_w, has_stripes, is_calico) = match self.skin {
            CatSkin::Black => (rgba_hex(0x141314, 1.0), rgba_hex(0x141314, 1.0), None, 16.0, false, false),
            CatSkin::OrangeTabby => (rgba_hex(0xef9e4b, 1.0), rgba_hex(0xb75816, 1.0), Some(rgba_hex(0xa65c20, 0.85)), 16.5, true, false),
            CatSkin::Calico => (rgba_hex(0x262324, 1.0), rgba_hex(0xea9445, 1.0), Some(rgba_hex(0x7c7067, 0.75)), 16.2, false, true),
            CatSkin::Tuxedo => (rgba_hex(0x191a1f, 1.0), rgba_hex(0xfaf9f5, 1.0), None, 16.0, false, false),
            CatSkin::Ragdoll => (rgba_hex(0x8a786a, 1.0), rgba_hex(0x766456, 1.0), Some(rgba_hex(0x685b50, 0.78)), 20.0, false, false),
            CatSkin::Siamese => (rgba_hex(0x3d2c22, 1.0), rgba_hex(0x32221a, 1.0), Some(rgba_hex(0x6d5848, 0.72)), 15.8, false, false),
        };
        let p0 = Vec2::new(start_x, start_y);
        if let Some(oc) = tail_outline {
            c.stroke_cubic(p0, cp1, cp2, end, tail_w + 3.0, oc, 22, true);
        }
        c.stroke_cubic(p0, cp1, cp2, end, tail_w, tail_col, 22, true);

        // Coat-specific tail markings (tabby stripes, calico bands, tuxedo white tip)
        if has_stripes || is_calico || self.skin == CatSkin::Tuxedo {
            let mut pts = Vec::with_capacity(23);
            for i in 0..=22 {
                let t = i as f32 / 22.0;
                let mt = 1.0 - t;
                pts.push(Vec2::new(
                    mt * mt * mt * p0.x + 3.0 * mt * mt * t * cp1.x + 3.0 * mt * t * t * cp2.x + t * t * t * end.x,
                    mt * mt * mt * p0.y + 3.0 * mt * mt * t * cp1.y + 3.0 * mt * t * t * cp2.y + t * t * t * end.y,
                ));
            }
            if has_stripes {
                let stripe_col = rgba_hex(0xb75816, 0.88);
                for band in [4usize, 9, 14, 19] {
                    if band + 2 < pts.len() {
                        c.stroke_polyline(&pts[band..=band + 1], tail_w * 0.94, stripe_col, false);
                    }
                }
            } else if is_calico {
                c.stroke_polyline(&pts[5..=12], tail_w * 0.96, rgba_hex(0xea9445, 1.0), false);
                c.stroke_polyline(&pts[17..=22], tail_w * 0.94, rgba_hex(0xfcfaf4, 1.0), true);
            } else if self.skin == CatSkin::Tuxedo {
                c.stroke_polyline(&pts[18..=22], tail_w * 0.95, tail_tip_col, true);
            }
        }

        if tip_squash > 0.05 {
            let tip_c = if self.skin == CatSkin::Tuxedo {
                tail_tip_col
            } else if is_calico {
                rgba_hex(0xfcfaf4, 1.0)
            } else {
                tail_col
            };
            c.fill_ellipse(
                end.x,
                end.y,
                (tail_w * 0.55) * (1.0 + tip_squash * 0.16),
                (tail_w * 0.50) * (1.0 - tip_squash * 0.12),
                tip_angle,
                16,
                tip_c,
            );
        }
    }

    // --------------------------------------------------------- Layer 3: Cat Body
    fn draw_cat_body(&self, c: &mut Canvas2D, breath: f32) {
        let pal = self.skin.palette3d();
        let fur_col = rgba_hex(
            if self.skin == CatSkin::Black { 0x141314 } else { pal.fur },
            1.0,
        );
        let paw_col = rgba_hex(
            if self.skin == CatSkin::Black { 0x141314 } else { pal.paw },
            1.0,
        );
        let outline_col: Option<Color> = match self.skin {
            CatSkin::Black | CatSkin::Tuxedo => None,
            CatSkin::OrangeTabby => Some(rgba_hex(0xa65c20, 0.90)),
            CatSkin::Calico => Some(rgba_hex(0x7c7067, 0.85)),
            CatSkin::Ragdoll => Some(rgba_hex(0x685b50, 0.88)),
            CatSkin::Siamese => Some(rgba_hex(0x6d5848, 0.85)),
        };

        let belly_swell = 1.0 + self.typing_hunch * 0.04 + self.sleep_amount * 0.085;
        let head_center = self.spine_point(0.24, breath);
        let hcx = head_center.x;
        let hcy = head_center.y;

        let mut left_ctrl = Vec::with_capacity(BODY_SLICES.len());
        let mut right_ctrl = Vec::with_capacity(BODY_SLICES.len());

        for &(t, base_hw) in BODY_SLICES {
            let sp = self.spine_point(t, breath);
            let widen = if t > 0.45 { belly_swell } else { 1.0 };
            let hw = base_hw * widen;
            if t <= 0.38 {
                let tilt_w = if t <= 0.30 { 1.0 } else { (0.42 - t) / 0.12 };
                let ang = self.head_tilt * tilt_w;
                let (sa, ca) = ang.sin_cos();
                let rel_y = sp.y - hcy;
                let lx0 = sp.x - hw - hcx;
                let rx0 = sp.x + hw - hcx;
                left_ctrl.push(Vec2::new(hcx + lx0 * ca - rel_y * sa, hcy + lx0 * sa + rel_y * ca));
                right_ctrl.push(Vec2::new(hcx + rx0 * ca - rel_y * sa, hcy + rx0 * sa + rel_y * ca));
            } else {
                left_ctrl.push(Vec2::new(sp.x - hw, sp.y));
                right_ctrl.push(Vec2::new(sp.x + hw, sp.y));
            }
        }

        let crown_rel_y = self.spine_point(0.11, breath).y - hcy;
        let crown_pt = Vec2::new(
            hcx - crown_rel_y * self.head_tilt.sin(),
            hcy + crown_rel_y * self.head_tilt.cos(),
        );
        let base_pt = self.spine_point(1.0, breath);

        // 0) Gaming headset rear headband (behind ears & crown!)
        c.save();
        c.translate(hcx, hcy);
        c.rotate(self.head_tilt);
        self.draw_headphones_back(c);
        c.restore();

        // 1) Cute rounded grounded hind paws
        if let Some(oc) = outline_col {
            c.fill_ellipse(base_pt.x - 42.0, base_pt.y - 3.0, 16.0, 13.0, 0.0, 18, oc);
            c.fill_ellipse(base_pt.x + 32.0, base_pt.y - 1.0, 16.5, 13.0, 0.0, 18, oc);
        }
        c.fill_ellipse(base_pt.x - 42.0, base_pt.y - 3.0, 14.5, 11.5, 0.0, 18, paw_col);
        c.fill_ellipse(base_pt.x + 32.0, base_pt.y - 1.0, 15.0, 11.5, 0.0, 18, paw_col);

        // 2) Exact smooth quadratic-midpoint spline body silhouette!
        let sample_side = |ctrl: &[Vec2]| -> Vec<Vec2> {
            let mut out = Vec::with_capacity(ctrl.len() * 5);
            out.push(ctrl[0]);
            let mut prev = ctrl[0];
            for i in 0..ctrl.len() - 1 {
                let p0 = ctrl[i];
                let p1 = ctrl[i + 1];
                let mid = Vec2::new((p0.x + p1.x) * 0.5, (p0.y + p1.y) * 0.5);
                for k in 1..=4 {
                    let t = k as f32 / 4.0;
                    let mt = 1.0 - t;
                    out.push(Vec2::new(
                        mt * mt * prev.x + 2.0 * mt * t * p0.x + t * t * mid.x,
                        mt * mt * prev.y + 2.0 * mt * t * p0.y + t * t * mid.y,
                    ));
                }
                prev = mid;
            }
            out.push(*ctrl.last().unwrap());
            out
        };
        let left_chain = sample_side(&left_ctrl);
        let right_chain = sample_side(&right_ctrl);

        // Crown rounded dome cap
        let (cs, cc) = self.head_tilt.sin_cos();
        let crown_l = Vec2::new(
            left_ctrl[0].x + 14.0 * cc + 6.0 * cs,
            left_ctrl[0].y + 14.0 * cs - 6.0 * cc,
        );
        let crown_r = Vec2::new(
            right_ctrl[0].x - 14.0 * cc + 6.0 * cs,
            right_ctrl[0].y - 14.0 * cs - 6.0 * cc,
        );
        let crown_ctrl = Vec2::new(crown_pt.x, crown_pt.y - 2.0);
        let mut crown_poly = Vec::with_capacity(14);
        crown_poly.push(left_ctrl[0]);
        for k in 0..=8 {
            let t = k as f32 / 8.0;
            let mt = 1.0 - t;
            crown_poly.push(Vec2::new(
                mt * mt * crown_l.x + 2.0 * mt * t * crown_ctrl.x + t * t * crown_r.x,
                mt * mt * crown_l.y + 2.0 * mt * t * crown_ctrl.y + t * t * crown_r.y,
            ));
        }
        crown_poly.push(right_ctrl[0]);
        let crown_mid = Vec2::new(
            (left_ctrl[0].x + right_ctrl[0].x) * 0.5,
            (left_ctrl[0].y + right_ctrl[0].y) * 0.5,
        );
        c.fill_fan(crown_mid, &crown_poly, fur_col);

        // Main torso strip (left_chain[i] .. right_chain[i])
        for i in 0..left_chain.len() - 1 {
            c.tri(left_chain[i], fur_col, right_chain[i], fur_col, right_chain[i + 1], fur_col);
            c.tri(left_chain[i], fur_col, right_chain[i + 1], fur_col, left_chain[i + 1], fur_col);
        }

        // Cozy rounded bottom cap
        let last_l = *left_ctrl.last().unwrap();
        let last_r = *right_ctrl.last().unwrap();
        let bot_ctrl = Vec2::new(base_pt.x, base_pt.y + 6.0);
        let bot_mid = Vec2::new((last_l.x + last_r.x) * 0.5, (last_l.y + last_r.y) * 0.5 - 2.0);
        let mut bot_poly = Vec::with_capacity(12);
        for k in 0..=8 {
            let t = k as f32 / 8.0;
            let mt = 1.0 - t;
            bot_poly.push(Vec2::new(
                mt * mt * last_r.x + 2.0 * mt * t * bot_ctrl.x + t * t * last_l.x,
                mt * mt * last_r.y + 2.0 * mt * t * bot_ctrl.y + t * t * last_l.y,
            ));
        }
        c.fill_fan(bot_mid, &bot_poly, fur_col);

        // 2b) Coat markings analytically clipped inside the body silhouette!
        let bounds_at_y = |y: f32| -> (f32, f32) {
            let n = left_chain.len();
            let y_top = left_chain[0].y.min(right_chain[0].y);
            let y_bot = left_chain[n - 1].y.max(right_chain[n - 1].y);
            let yc = clamp(y, y_top, y_bot);
            for i in 0..n - 1 {
                let ya = (left_chain[i].y + right_chain[i].y) * 0.5;
                let yb = (left_chain[i + 1].y + right_chain[i + 1].y) * 0.5;
                if (yc >= ya && yc <= yb) || (yc <= ya && yc >= yb) {
                    let span = yb - ya;
                    let u = if span.abs() > 1e-4 { clamp((yc - ya) / span, 0.0, 1.0) } else { 0.0 };
                    return (
                        lerp(left_chain[i].x, left_chain[i + 1].x, u),
                        lerp(right_chain[i].x, right_chain[i + 1].x, u),
                    );
                }
            }
            (left_chain[n - 1].x, right_chain[n - 1].x)
        };
        let fill_body_clipped_ellipse = |c: &mut Canvas2D, cx: f32, cy: f32, rx: f32, ry: f32, col: Color| {
            let y_top = (left_chain[0].y.min(right_chain[0].y)) + 2.0;
            let y_bot = (left_chain[left_chain.len() - 1].y.max(right_chain[right_chain.len() - 1].y)) - 1.5;
            let mut pts = Vec::with_capacity(24);
            for k in 0..24 {
                let a = (k as f32 / 24.0) * TAU;
                let py = clamp(cy + a.sin() * ry, y_top, y_bot);
                let (lx, rx_b) = bounds_at_y(py);
                let px = clamp(cx + a.cos() * rx, lx + 1.0, rx_b - 1.0);
                pts.push(Vec2::new(px, py));
            }
            c.fill_convex(&pts, col);
        };

        let mid_torso = self.spine_point(0.70, breath);
        let chest_sp = self.spine_point(0.56, breath);

        match self.skin {
            CatSkin::OrangeTabby => {
                // Warm cream chest bib
                fill_body_clipped_ellipse(c, chest_sp.x, chest_sp.y + 34.0, 34.0, 56.0, rgba_hex(0xfff4e0, 0.96));
                // Flank tabby tiger stripes
                let stripe_col = rgba_hex(0xb75816, 0.72);
                for sgn in [-1.0f32, 1.0] {
                    for i in 0..4 {
                        let ty = mid_torso.y - 24.0 + i as f32 * 18.0;
                        let (lx, rx_b) = bounds_at_y(ty);
                        let edge = if sgn < 0.0 { lx + 2.0 } else { rx_b - 2.0 };
                        let inner = mid_torso.x + sgn * 36.0;
                        c.stroke_quad(
                            Vec2::new(edge, ty),
                            Vec2::new((edge + inner) * 0.5, ty + 2.5),
                            Vec2::new(inner, ty + 6.5),
                            4.5,
                            stripe_col,
                            8,
                            true,
                        );
                    }
                }
            }
            CatSkin::Calico => {
                // Iconic left orange & right charcoal flank patches clipped inside body!
                fill_body_clipped_ellipse(c, mid_torso.x - 46.0, mid_torso.y + 8.0, 40.0, 52.0, rgba_hex(0xea9445, 0.98));
                fill_body_clipped_ellipse(c, mid_torso.x + 48.0, mid_torso.y - 4.0, 38.0, 56.0, rgba_hex(0x262324, 0.98));
            }
            CatSkin::Tuxedo => {
                // Snow-white tuxedo chest bib
                fill_body_clipped_ellipse(c, chest_sp.x, chest_sp.y + 34.0, 33.0, 58.0, rgba_hex(0xfaf9f5, 0.98));
            }
            CatSkin::Ragdoll => {
                // Soft warm cocoa-taupe flanks + snowy chest bib
                fill_body_clipped_ellipse(c, mid_torso.x - 52.0, mid_torso.y + 8.0, 38.0, 62.0, rgba_hex(0x8a786a, 0.45));
                fill_body_clipped_ellipse(c, mid_torso.x + 52.0, mid_torso.y + 8.0, 38.0, 62.0, rgba_hex(0x8a786a, 0.45));
                fill_body_clipped_ellipse(c, chest_sp.x, chest_sp.y + 34.0, 36.0, 60.0, rgba_hex(0xfdfbf7, 0.96));
            }
            CatSkin::Black | CatSkin::Siamese => {}
        }

        // Crisp body outline for light-coated breeds
        if let Some(oc) = outline_col {
            let mut perimeter = Vec::with_capacity(left_chain.len() + right_chain.len() + 20);
            for p in &crown_poly {
                perimeter.push(*p);
            }
            for p in &right_chain {
                perimeter.push(*p);
            }
            for p in &bot_poly {
                perimeter.push(*p);
            }
            for p in left_chain.iter().rev() {
                perimeter.push(*p);
            }
            c.stroke_closed_loop(&perimeter, 1.9, oc);
        }

        // 3) Compact plush rounded cat ears + head markings + nose/mouth + whiskers + eyes (in head-local space)
        c.save();
        c.translate(hcx, hcy);
        c.rotate(self.head_tilt);

        let w_shift = self.face_turn_x * 0.72;

        // Head-space coat markings (rotate seamlessly with head_tilt!)
        match self.skin {
            CatSkin::OrangeTabby => {
                // Soft cream muzzle pads + forehead "M" & cheek tiger stripes
                c.fill_ellipse(w_shift - 9.0, 15.0, 12.0, 9.0, 0.0, 14, rgba_hex(0xfff4e0, 0.92));
                c.fill_ellipse(w_shift + 9.0, 15.0, 12.0, 9.0, 0.0, 14, rgba_hex(0xfff4e0, 0.92));
                let stripe_col = rgba_hex(0xb75816, 0.85);
                c.stroke_line(Vec2::new(w_shift - 11.0, -30.0), Vec2::new(w_shift - 8.0, -18.5), 3.1, stripe_col, true);
                c.stroke_line(Vec2::new(w_shift, -32.0), Vec2::new(w_shift, -17.5), 3.3, stripe_col, true);
                c.stroke_line(Vec2::new(w_shift + 11.0, -30.0), Vec2::new(w_shift + 8.0, -18.5), 3.1, stripe_col, true);
                for sgn in [-1.0f32, 1.0] {
                    c.stroke_line(Vec2::new(sgn * 53.0, 6.0), Vec2::new(sgn * 38.0, 9.0), 2.7, stripe_col, true);
                    c.stroke_line(Vec2::new(sgn * 51.0, 14.0), Vec2::new(sgn * 37.0, 16.0), 2.5, stripe_col, true);
                }
            }
            CatSkin::Calico => {
                // Asymmetric head patches (clipped cleanly inside head oval rx=55, ry=37)
                let fill_head_patch = |c: &mut Canvas2D, px: f32, py: f32, prx: f32, pry: f32, col: Color| {
                    let mut pts = Vec::with_capacity(20);
                    for k in 0..20 {
                        let a = (k as f32 / 20.0) * TAU;
                        let mut x = px + a.cos() * prx;
                        let mut y = py + a.sin() * pry;
                        let n = (x / 54.0).powi(2) + ((y + 3.0) / 36.0).powi(2);
                        if n > 1.0 {
                            let inv = 1.0 / n.sqrt();
                            x *= inv;
                            y = -3.0 + (y + 3.0) * inv;
                        }
                        pts.push(Vec2::new(x, y));
                    }
                    c.fill_convex(&pts, col);
                };
                fill_head_patch(c, -30.0 + w_shift * 0.3, -16.0, 30.0, 24.0, rgba_hex(0xea9445, 0.98));
                fill_head_patch(c, 32.0 + w_shift * 0.3, -15.0, 28.0, 23.0, rgba_hex(0x262324, 0.98));
            }
            CatSkin::Tuxedo => {
                // Soft snow-white inverted-V muzzle & chin blaze
                let blaze = [
                    Vec2::new(w_shift - 4.0, 2.0),
                    Vec2::new(w_shift + 4.0, 2.0),
                    Vec2::new(w_shift + 22.0, 17.0),
                    Vec2::new(w_shift + 17.0, 30.0),
                    Vec2::new(w_shift - 17.0, 30.0),
                    Vec2::new(w_shift - 22.0, 17.0),
                ];
                c.fill_convex(&blaze, rgba_hex(0xfaf9f5, 0.98));
                c.fill_ellipse(w_shift, 19.5, 22.5, 13.5, 0.0, 16, rgba_hex(0xfaf9f5, 0.98));
            }
            CatSkin::Ragdoll => {
                // Warm cocoa-taupe left & right temple/eye masks forming signature inverted-V white blaze!
                let mask_col = rgba_hex(0x8a786a, 0.90);
                for sgn in [-1.0f32, 1.0] {
                    let raw = [
                        Vec2::new(sgn * 5.0 + w_shift * 0.6, -34.0),
                        Vec2::new(sgn * 46.0, -30.0),
                        Vec2::new(sgn * 54.0, -6.0),
                        Vec2::new(sgn * 50.0, 14.0),
                        Vec2::new(sgn * 26.0 + w_shift * 0.5, 11.0),
                        Vec2::new(sgn * 13.0 + w_shift * 0.7, -8.0),
                        Vec2::new(sgn * 6.0 + w_shift * 0.7, -22.0),
                    ];
                    let mut pts = Vec::with_capacity(raw.len());
                    for p in raw {
                        let mut x = p.x;
                        let mut y = p.y;
                        let n = (x / 54.5).powi(2) + ((y + 3.0) / 36.5).powi(2);
                        if n > 1.0 {
                            let inv = 1.0 / n.sqrt();
                            x *= inv;
                            y = -3.0 + (y + 3.0) * inv;
                        }
                        pts.push(Vec2::new(x, y));
                    }
                    c.fill_convex(&pts, mask_col);
                }
            }
            CatSkin::Siamese => {
                // Iconic dark chocolate Siamese face mask
                c.fill_ellipse(w_shift, 2.0, 40.0, 26.0, 0.0, 22, rgba_hex(0x3d2c22, 0.96));
            }
            CatSkin::Black => {}
        }

        let act = self.idle_act;
        let ear_u = match act {
            Some(a) if a.kind == IdleKind::Ear => clamp((self.elapsed - a.t0) / a.dur, 0.0, 1.0),
            _ => 0.0,
        };
        let l_flick = match act {
            Some(a) if a.kind == IdleKind::Ear && a.side < 0.0 => (ear_u * PI * 3.0).sin() * 0.24 * (1.0 - ear_u),
            _ => 0.0,
        };
        let r_flick = match act {
            Some(a) if a.kind == IdleKind::Ear && a.side > 0.0 => (ear_u * PI * 3.0).sin() * 0.24 * (1.0 - ear_u),
            _ => 0.0,
        };
        let l_twitch = (self.ear_twitch_l * PI).sin() * 0.12 + l_flick + self.groom_ear_l * 0.44;
        let r_twitch = (self.ear_twitch_r * PI).sin() * 0.12 + r_flick + self.groom_ear_r * 0.44;
        let ear_perk = self.ear_perk_spring.x;
        let airplane_drop = (-ear_perk).max(0.0) * 11.0;
        let airplane_spread = (-ear_perk).max(0.0) * 6.0;

        for (side, twitch) in [(-1.0f32, l_twitch), (1.0f32, r_twitch)] {
            let ear_col = match self.skin {
                CatSkin::Calico => {
                    if side < 0.0 { rgba_hex(0xea9445, 1.0) } else { rgba_hex(0x262324, 1.0) }
                }
                CatSkin::Ragdoll => rgba_hex(0x8a786a, 1.0),
                CatSkin::Siamese => rgba_hex(0x3d2c22, 1.0),
                _ => fur_col,
            };
            let ear_inner = if self.skin == CatSkin::Black {
                None
            } else {
                Some(rgba_hex(pal.inner, 0.92))
            };
            c.save();
            c.translate(
                side * (33.0 + airplane_spread) + self.face_turn_x * 0.18,
                -28.0 + airplane_drop,
            );
            c.rotate(side * (0.08 - ear_perk + twitch));
            Self::fill_kuro_ear(c, side, ear_col, ear_inner, outline_col);
            c.restore();
        }

        // Cute cat nose & gentle 'w' mouth for light/non-black breeds (hidden when yawning)
        if let Some(nose_hex) = pal.nose {
            let ny = 10.5 - self.yawn_amount * 2.5;
            let nose_pts = [
                Vec2::new(w_shift - 4.4, ny - 1.4),
                Vec2::new(w_shift + 4.4, ny - 1.4),
                Vec2::new(w_shift, ny + 3.0),
            ];
            c.fill_convex(&nose_pts, rgba_hex(nose_hex, 1.0));
        }
        if self.yawn_amount < 0.18 {
            if let Some(mouth_hex) = pal.mouth {
                let mcol = rgba_hex(mouth_hex, 0.85);
                c.stroke_quad(
                    Vec2::new(w_shift - 7.5, 15.8),
                    Vec2::new(w_shift - 3.6, 19.8),
                    Vec2::new(w_shift, 15.2),
                    1.55,
                    mcol,
                    8,
                    true,
                );
                c.stroke_quad(
                    Vec2::new(w_shift, 15.2),
                    Vec2::new(w_shift + 3.6, 19.8),
                    Vec2::new(w_shift + 7.5, 15.8),
                    1.55,
                    mcol,
                    8,
                    true,
                );
            }
        }

        // Yawn or groom lick mouth
        self.draw_yawn_or_lick(c, w_shift);

        // Delicate wispy cheek whiskers (3 per side)
        let whisk_col = rgba_hex(pal.whisker, pal.whisker_alpha);
        let left_len = (12.0 - self.face_turn_x * 0.55).max(8.0);
        let right_len = (12.0 + self.face_turn_x * 0.55).max(8.0);
        for i in 0..3 {
            let fi = i as f32;
            let wy = 16.0 + fi * 5.0;
            let slant = 2.0 + fi * 1.1;
            c.stroke_line(
                Vec2::new(-34.0 + w_shift, wy),
                Vec2::new(-34.0 + w_shift - left_len, wy + slant),
                1.35,
                whisk_col,
                true,
            );
            c.stroke_line(
                Vec2::new(34.0 + w_shift, wy),
                Vec2::new(34.0 + w_shift + right_len, wy + slant),
                1.35,
                whisk_col,
                true,
            );
        }

        // Expressive skin-aware eyes
        self.draw_eyes(c, w_shift, -1.0);

        // Gaming headset front earcups + glowing RGB rings + curved boom mic!
        self.draw_headphones_front(c);

        c.restore(); // end head-local space

        // 4) Iconic red collar + swinging golden bell (catNameTag2d.ts + user's screenshot!)
        if self.collar_enabled {
            let neck = self.spine_point(0.38, breath);
            self.draw_collar_and_bell(c, neck.x, neck.y - 2.0, 52.0);
        }
    }

    fn fill_kuro_ear(
        c: &mut Canvas2D,
        s: f32,
        col: Color,
        inner_col: Option<Color>,
        outline_col: Option<Color>,
    ) {
        // Exact cubic bezier ear contour from catEngine.ts lines 4393-4396
        let p0 = Vec2::new(s * 19.0, 20.0);
        let c1 = Vec2::new(s * 19.0, -8.0);
        let c2 = Vec2::new(s * 12.0, -23.0);
        let p1 = Vec2::new(s * 3.0, -21.0);
        let c3 = Vec2::new(s * -8.0, -18.0);
        let c4 = Vec2::new(s * -16.0, -6.0);
        let p2 = Vec2::new(s * -21.0, 8.0);

        let mut pts = Vec::with_capacity(26);
        for k in 0..=12 {
            let t = k as f32 / 12.0;
            let mt = 1.0 - t;
            pts.push(Vec2::new(
                mt * mt * mt * p0.x + 3.0 * mt * mt * t * c1.x + 3.0 * mt * t * t * c2.x + t * t * t * p1.x,
                mt * mt * mt * p0.y + 3.0 * mt * mt * t * c1.y + 3.0 * mt * t * t * c2.y + t * t * t * p1.y,
            ));
        }
        for k in 1..=12 {
            let t = k as f32 / 12.0;
            let mt = 1.0 - t;
            pts.push(Vec2::new(
                mt * mt * mt * p1.x + 3.0 * mt * mt * t * c3.x + 3.0 * mt * t * t * c4.x + t * t * t * p2.x,
                mt * mt * mt * p1.y + 3.0 * mt * mt * t * c3.y + 3.0 * mt * t * t * c4.y + t * t * t * p2.y,
            ));
        }
        c.fill_fan(Vec2::new(s * 1.0, 2.0), &pts, col);
        if let Some(oc) = outline_col {
            c.stroke_polyline(&pts, 1.8, oc, true);
        }
        if let Some(ic) = inner_col {
            let inner_pts = [
                Vec2::new(s * 10.5, 9.0),
                Vec2::new(s * 3.0, -11.0),
                Vec2::new(s * -8.5, 3.0),
            ];
            c.fill_convex(&inner_pts, ic);
        }
    }

    fn headset_led_colors(&self) -> (Color, Color) {
        let rgb_mix = 0.5 + 0.5 * (self.elapsed * 2.3 + self.typing_energy * 2.0).sin();
        let pulse = 0.88 + 0.12 * (self.elapsed * 5.2).sin() + self.typing_energy * 0.16;
        let r = clamp(lerp(0.83, 0.24, rgb_mix * 0.58) * pulse, 0.0, 1.0);
        let g = clamp(lerp(0.96, 0.95, rgb_mix * 0.58) * pulse, 0.0, 1.0);
        let b = clamp(lerp(0.24, 0.92, rgb_mix * 0.58) * pulse, 0.0, 1.0);
        let mic_p = 0.78 + 0.22 * (self.elapsed * 3.8).sin();
        ([r, g, b, 1.0], [0.22 * mic_p, 0.97 * mic_p, 0.82 * mic_p, 1.0])
    }

    /// Pass 1 (behind ears): sleek arched padded gaming headband + titanium sliders!
    fn draw_headphones_back(&self, c: &mut Canvas2D) {
        let hs = clamp(self.headset_spring.x, 0.0, 1.18);
        if hs <= 0.015 {
            return;
        }
        let settled = hs.min(1.0);
        let drop_y = -(1.0 - settled) * 38.0;
        let sc = 0.86 + 0.14 * settled + (hs - 1.0).max(0.0) * 0.12;

        c.save();
        c.mul_alpha((settled * 1.45).min(1.0));
        c.translate(0.0, drop_y);
        c.scale(sc, sc);

        let arch_l = (Vec2::new(-64.0, 4.0), Vec2::new(-66.0, -34.0), Vec2::new(-34.0, -56.0), Vec2::new(0.0, -56.0));
        let arch_r = (Vec2::new(0.0, -56.0), Vec2::new(34.0, -56.0), Vec2::new(66.0, -34.0), Vec2::new(64.0, 4.0));

        // Subtle light slate specular rim so headband reads crisply even on pure Black Cat
        c.stroke_cubic(arch_l.0, arch_l.1, arch_l.2, arch_l.3, 12.2, rgba_hex(0x6f7e99, 1.0), 14, true);
        c.stroke_cubic(arch_r.0, arch_r.1, arch_r.2, arch_r.3, 12.2, rgba_hex(0x6f7e99, 1.0), 14, true);
        // Matte-charcoal outer headband shell
        c.stroke_cubic(arch_l.0, arch_l.1, arch_l.2, arch_l.3, 9.8, rgba_hex(0x242a36, 1.0), 14, true);
        c.stroke_cubic(arch_r.0, arch_r.1, arch_r.2, arch_r.3, 9.8, rgba_hex(0x242a36, 1.0), 14, true);
        // Top satin highlight
        c.stroke_quad(Vec2::new(-26.0, -54.2), Vec2::new(0.0, -58.5), Vec2::new(26.0, -54.2), 2.2, rgba_hex(0xd8e4f8, 0.36), 10, true);
        // Inner plush under-crown foam pad
        c.stroke_quad(Vec2::new(-28.0, -48.5), Vec2::new(0.0, -52.5), Vec2::new(28.0, -48.5), 5.4, rgba_hex(0x3b4454, 1.0), 10, true);
        // Brushed-titanium slider brackets
        for s in [-1.0f32, 1.0] {
            c.stroke_line(Vec2::new(s * 62.5, -14.0), Vec2::new(s * 64.0, 2.0), 6.2, rgba_hex(0xa2afc4, 1.0), true);
        }
        c.restore();
    }

    /// Pass 2 (in front of cheeks): plush over-ear cups, glowing LED rings & curved boom mic!
    fn draw_headphones_front(&self, c: &mut Canvas2D) {
        let hs = clamp(self.headset_spring.x, 0.0, 1.18);
        if hs <= 0.015 {
            return;
        }
        let settled = hs.min(1.0);
        let drop_y = -(1.0 - settled) * 38.0;
        let sc = 0.86 + 0.14 * settled + (hs - 1.0).max(0.0) * 0.12;
        let (led_ring, mic_led) = self.headset_led_colors();
        let turn_shift = self.face_turn_x * 0.25;

        c.save();
        c.mul_alpha((settled * 1.45).min(1.0));
        c.translate(0.0, drop_y);
        c.scale(sc, sc);

        for s in [-1.0f32, 1.0] {
            c.save();
            c.translate(s * 60.0 + turn_shift * 0.5, 5.0);
            c.rotate(s * 0.09);

            // Inner plush memory-foam cheek cushion
            c.fill_ellipse(-s * 3.5, 0.0, 11.8, 20.8, 0.0, 18, rgba_hex(0x1b1f29, 1.0));
            c.fill_ellipse(-s * 3.5, 0.0, 10.3, 19.3, 0.0, 18, rgba_hex(0x384050, 1.0));

            // Domed matte-charcoal outer earcup shell + titanium rim
            c.fill_ellipse(s * 4.2, 0.0, 11.4, 19.4, 0.0, 18, rgba_hex(0x8fa0bd, 1.0));
            c.fill_ellipse(s * 4.2, 0.0, 9.8, 17.8, 0.0, 18, rgba_hex(0x242934, 1.0));

            // Breathing KuroCat-lime / electric-cyan gaming LED ring!
            let mut ring_pts = Vec::with_capacity(20);
            for k in 0..20 {
                let a = (k as f32 / 20.0) * TAU;
                ring_pts.push(Vec2::new(s * 6.0 + a.cos() * 5.4, a.sin() * 11.4));
            }
            c.stroke_closed_loop(&ring_pts, 2.5, led_ring);
            c.fill_ellipse(s * 6.4, 0.0, 2.0, 3.0, 0.0, 10, led_ring);
            c.restore();
        }

        // Sleek curved flexible boom mic extending from left earcup (-X)
        let mx0 = -60.0 + turn_shift * 0.5;
        let mx_tip = -22.0 + self.face_turn_x * 0.55;
        c.stroke_quad(Vec2::new(mx0, 14.0), Vec2::new(mx0 + 6.0, 29.0), Vec2::new(mx_tip, 23.0), 4.6, rgba_hex(0x5c6980, 1.0), 10, true);
        c.stroke_quad(Vec2::new(mx0, 14.0), Vec2::new(mx0 + 6.0, 29.0), Vec2::new(mx_tip, 23.0), 2.8, rgba_hex(0x1f242f, 1.0), 10, true);
        c.fill_ellipse(mx0, 14.0, 3.2, 3.2, 0.0, 10, rgba_hex(0xa2afc4, 1.0));
        c.fill_ellipse(mx_tip, 22.8, 5.2, 3.5, 0.15, 12, rgba_hex(0x384050, 1.0));
        c.fill_ellipse(mx_tip + 3.6, 22.2, 1.6, 1.6, 0.0, 8, mic_led);

        c.restore();
    }

    fn draw_collar_and_bell(&self, c: &mut Canvas2D, neck_x: f32, neck_y: f32, neck_hw: f32) {
        c.save();
        c.translate(neck_x, neck_y);
        c.rotate(self.head_tilt * 0.32);

        let rx = neck_hw * 0.96;
        let dip = 10.5;

        // Collar drop shadow
        c.stroke_quad(
            Vec2::new(-rx, 1.8),
            Vec2::new(0.0, dip + 6.8),
            Vec2::new(rx, 1.8),
            6.8,
            [0.0, 0.0, 0.0, 0.28],
            16,
            true,
        );
        // Deep crimson edge (#8d1f18)
        c.stroke_quad(
            Vec2::new(-rx, 0.0),
            Vec2::new(0.0, dip + 5.2),
            Vec2::new(rx, 0.0),
            6.0,
            rgba_hex(0x8d1f18, 1.0),
            16,
            true,
        );
        // Vibrant red leather strap (#c9382e)
        c.stroke_quad(
            Vec2::new(-rx, -0.5),
            Vec2::new(0.0, dip + 4.4),
            Vec2::new(rx, -0.5),
            4.2,
            rgba_hex(0xc9382e, 1.0),
            16,
            true,
        );

        // Petite swinging golden bell centered right under collar dip (matching user's screenshot!)
        c.save();
        c.translate(2.0, dip + 3.2);
        c.rotate(self.bell_spring.x - self.head_tilt * 0.32);

        // Bell shadow
        c.fill_ellipse(0.0, 6.4, 5.2, 4.9, 0.0, 14, [0.0, 0.0, 0.0, 0.28]);
        // Dark brass rim (#735012)
        c.fill_ellipse(0.0, 5.4, 5.4, 5.4, 0.0, 16, rgba_hex(0x735012, 1.0));
        // Golden body (#e8b842)
        c.fill_ellipse(0.0, 5.4, 4.3, 4.3, 0.0, 16, rgba_hex(0xe8b842, 1.0));
        // Dark bell slit (#332208)
        c.fill_rect(-2.5, 6.2, 5.0, 1.35, rgba_hex(0x332208, 1.0));
        c.fill_ellipse(0.0, 6.8, 1.25, 1.25, 0.0, 10, rgba_hex(0x332208, 1.0));
        // Bright specular highlight (#fff8dc)
        c.fill_ellipse(-1.4, 3.8, 1.35, 1.35, 0.0, 10, rgba_hex(0xfff8dc, 0.96));

        c.restore();
        c.restore();
    }

    fn draw_yawn_or_lick(&self, c: &mut Canvas2D, cx: f32) {
        if self.yawn_amount > 0.04 {
            let y = self.yawn_amount.min(1.0);
            let top_y = 17.2;
            let w = 4.2 + y * 5.2;
            let h = 2.0 + y * 11.4;
            c.fill_ellipse(cx, top_y + h * 0.55, w, h * 0.55, 0.0, 16, rgba_hex(0x6d2c3e, 1.0));
            c.fill_ellipse(cx, top_y + h * 0.78, w * 0.72, h * 0.34, 0.0, 14, rgba_hex(0xff9bb3, 1.0));
            return;
        }
        if self.groom_lick_amount > 0.08 {
            let l = self.groom_lick_amount.min(1.0);
            c.fill_ellipse(
                cx,
                19.4 + l * 2.6,
                3.6 * l + 1.8,
                4.2 * l + 1.7,
                0.0,
                14,
                rgba_hex(0x6c2a3a, 1.0),
            );
            c.fill_ellipse(
                cx,
                19.4 + l * 2.6,
                3.6 * l + 0.9,
                4.2 * l + 0.8,
                0.0,
                14,
                rgba_hex(0xff9bb3, 1.0),
            );
        }
    }

    fn draw_eyes(&self, c: &mut Canvas2D, cx: f32, eye_y: f32) {
        let slow_blink = match self.idle_act {
            Some(a) if a.kind == IdleKind::SlowBlink => {
                0.92 * (clamp((self.elapsed - a.t0) / a.dur, 0.0, 1.0) * PI).sin()
            }
            _ => 0.0,
        };
        let blink_val = if self.is_blinking {
            (1.0 - (self.blink_progress - 1.0).abs()).max(slow_blink)
        } else {
            slow_blink
        };
        let yawn_close = (self.yawn_amount * 1.45).min(1.0);
        let stretch_close = (self.stretch_amount * 1.25).min(1.0);
        let groom_close = (self.groom_amount * 0.95).min(0.85);
        let closedness = blink_val
            .max(self.sleep_amount)
            .max(self.doze_lid_close)
            .max(yawn_close)
            .max(stretch_close)
            .max(groom_close);

        let pal = self.skin.palette3d();
        let iris_top = rgba_hex(pal.eye_top, 1.0);
        let iris_bot = rgba_hex(pal.eye_bottom, 1.0);
        let iris_mid = lerp_color(iris_top, iris_bot, 0.5);
        let lid_col = rgba_hex(pal.lid, 1.0);
        let pupil_col = rgba_hex(pal.pupil, 1.0);
        let eye_rim = if pal.is_dark_fur { None } else { Some(rgba_hex(0x2a2e3a, 0.72)) };

        let rx = 14.8 + self.typing_hunch * 1.0;
        let ry = 13.4 - self.typing_hunch * 0.5;
        let eye_xs = [cx - 23.0, cx + 23.0];

        for (idx, &ex) in eye_xs.iter().enumerate() {
            c.save();
            c.translate(ex, eye_y);

            // Deep sleep downward arc
            if self.sleep_amount > 0.52 {
                c.stroke_quad(
                    Vec2::new(-13.5, -0.5),
                    Vec2::new(0.0, 5.2),
                    Vec2::new(13.5, -0.5),
                    3.0,
                    lid_col,
                    12,
                    true,
                );
                c.restore();
                continue;
            }

            // Happy squeezed-shut arcs during yawn or big stretch
            if yawn_close > 0.48 || stretch_close > 0.52 {
                c.stroke_quad(
                    Vec2::new(-12.5, 2.0),
                    Vec2::new(0.0, -5.2),
                    Vec2::new(12.5, 2.0),
                    3.1,
                    lid_col,
                    12,
                    true,
                );
                c.restore();
                continue;
            }

            // Content lazy slits during groom
            if groom_close > 0.48 && blink_val < 0.3 {
                c.stroke_quad(
                    Vec2::new(-13.5, -0.5),
                    Vec2::new(0.0, 1.4),
                    Vec2::new(13.5, 1.2),
                    3.0,
                    lid_col,
                    12,
                    true,
                );
                c.restore();
                continue;
            }

            let open_ry = (ry * (1.0 - closedness)).max(1.2);
            let curious_tilt = (if idx == 0 { -0.1 } else { 0.1 }) * (0.25 + self.typing_hunch * 0.75);
            c.rotate(curious_tilt);

            // Grumpy slanted top eyelid half-plane (y >= m*x + b)
            let lid_eff = self.cross_amount;
            let has_lid = lid_eff > 0.04;
            let inner_drop = -open_ry + open_ry * 0.90 * lid_eff;
            let outer_drop = -open_ry + open_ry * 0.56 * lid_eff;
            let left_drop = if idx == 0 { outer_drop } else { inner_drop };
            let right_drop = if idx == 0 { inner_drop } else { outer_drop };

            // Build eye iris polygon (28 segments), clipped below slanted eyelid if cross
            let mut iris_pts = Vec::with_capacity(28);
            for k in 0..28 {
                let a = (k as f32 / 28.0) * TAU;
                iris_pts.push(Vec2::new(a.cos() * rx, a.sin() * open_ry));
            }
            let (lid_a, lid_b, lid_c) = if has_lid {
                let dx = (rx + 4.0) * 2.0;
                let dy = right_drop - left_drop;
                (-dy, dx, dy * (-rx - 4.0) - dx * left_drop)
            } else {
                (0.0, 1.0, 1e6)
            };

            let clipped_iris = if has_lid {
                clip_poly_halfplane(&iris_pts, lid_a, lid_b, lid_c)
            } else {
                iris_pts
            };
            // Vertical iris gradient (top -> bottom)
            if clipped_iris.len() >= 3 {
                let mut sum_x = 0.0;
                let mut sum_y = 0.0;
                for p in &clipped_iris {
                    sum_x += p.x;
                    sum_y += p.y;
                }
                let center = Vec2::new(sum_x / clipped_iris.len() as f32, sum_y / clipped_iris.len() as f32);
                let col_at = |y: f32| lerp_color(iris_top, iris_bot, clamp((y + open_ry) / (2.0 * open_ry).max(0.5), 0.0, 1.0));
                let cc = iris_mid;
                for i in 0..clipped_iris.len() {
                    let p0 = clipped_iris[i];
                    let p1 = clipped_iris[(i + 1) % clipped_iris.len()];
                    c.tri(center, cc, p0, col_at(p0.y), p1, col_at(p1.y));
                }
                if let Some(rc) = eye_rim {
                    c.stroke_closed_loop(&clipped_iris, 1.5, rc);
                }
            }

            // Expressive dark oval pupil, cleanly clipped inside iris & below eyelid!
            if open_ry > 3.2 {
                let pupil_rx = (rx - 2.4).min((6.2 + self.typing_energy * 0.8) * (1.0 - lid_eff * 0.34));
                let pupil_ry = (open_ry - 1.4).min(8.8 * (1.0 - lid_eff * 0.08));
                let max_tx = (rx - pupil_rx - 1.0).max(2.6);
                let max_ty = (open_ry - pupil_ry - 0.6).max(2.2);
                let px = clamp(self.eye_look_x * max_tx, -max_tx, max_tx);
                let py = clamp(self.eye_look_y * max_ty, -max_ty, max_ty);

                let mut pupil_pts = Vec::with_capacity(24);
                for k in 0..24 {
                    let a = (k as f32 / 24.0) * TAU;
                    let mut x = px + a.cos() * pupil_rx;
                    let mut y = py + a.sin() * pupil_ry;
                    let norm = (x / (rx - 0.3)).powi(2) + (y / (open_ry - 0.3)).powi(2);
                    if norm > 1.0 {
                        let inv = 1.0 / norm.sqrt();
                        x *= inv;
                        y *= inv;
                    }
                    pupil_pts.push(Vec2::new(x, y));
                }
                let clipped_pupil = if has_lid {
                    clip_poly_halfplane(&pupil_pts, lid_a, lid_b, lid_c)
                } else {
                    pupil_pts
                };
                c.fill_convex(&clipped_pupil, pupil_col);

                // Luminous catchlights for light breeds / Ragdoll / Tuxedo / Tabby / Calico / Siamese
                if pal.eye_catchlight && open_ry > 5.0 {
                    let hx = px * 0.42 - rx * 0.28;
                    let hy = py * 0.42 - open_ry * 0.30;
                    if !has_lid || (lid_a * hx + lid_b * hy + lid_c) > 1.5 {
                        c.fill_ellipse(hx, hy, 2.9, 2.7, 0.0, 12, rgba_hex(0xffffff, 0.94));
                    }
                    c.fill_ellipse(px * 0.32 + rx * 0.28, py * 0.32 + open_ry * 0.28, 1.4, 1.4, 0.0, 8, rgba_hex(0xffffff, 0.80));
                }
            }

            c.restore();
        }
    }

    // ------------------------------------------------------------- Layer 4: Paws
    fn draw_paw(&self, c: &mut Canvas2D, paw: &PawState, breath: f32) {
        // 1) Seated idle vertical front legs (exact 4 subtle gradient lines from KuroCat!)
        if paw.idle_weight > 0.05 {
            c.save();
            c.mul_alpha(paw.idle_weight);
            let top_sp = self.spine_point(0.66, breath);
            let mid_sp = self.spine_point(0.84, breath);
            let bot_sp = self.spine_point(1.0, breath);
            let sign = if paw.side == PawSide::Left { -1.0 } else { 1.0 };

            let outer_top = Vec2::new(top_sp.x + sign * 41.0, top_sp.y);
            let outer_mid = Vec2::new(mid_sp.x + sign * 41.0, mid_sp.y);
            let outer_bot = Vec2::new(bot_sp.x + sign * 35.0, bot_sp.y - 1.0);
            let inner_top = Vec2::new(top_sp.x + sign * 6.5, top_sp.y + 10.0);
            let inner_bot = Vec2::new(bot_sp.x + sign * 9.5, bot_sp.y - 1.0);

            let leg_hex = if self.skin.palette3d().is_dark_fur { 0xd2d4d8 } else { 0x60544a };
            let line_col = |t: f32| -> Color {
                let a = if t < 0.18 {
                    lerp(0.0, 0.64, t / 0.18)
                } else if t < 0.92 {
                    lerp(0.64, 0.62, (t - 0.18) / 0.74)
                } else {
                    lerp(0.62, 0.25, (t - 0.92) / 0.08)
                };
                rgba_hex(leg_hex, a)
            };

            // Outer front-leg separation curve
            let segs = 10usize;
            let mut pts = Vec::with_capacity(segs + 1);
            let mut cols = Vec::with_capacity(segs + 1);
            for k in 0..=segs {
                let t = k as f32 / segs as f32;
                let mt = 1.0 - t;
                pts.push(Vec2::new(
                    mt * mt * outer_top.x + 2.0 * mt * t * outer_mid.x + t * t * outer_bot.x,
                    mt * mt * outer_top.y + 2.0 * mt * t * outer_mid.y + t * t * outer_bot.y,
                ));
                cols.push(line_col(t));
            }
            c.stroke_polyline_grad(&pts, 1.55, &cols, true);

            // Inner front-leg gap line
            pts.clear();
            cols.clear();
            for k in 0..=6 {
                let t = k as f32 / 6.0;
                pts.push(Vec2::new(lerp(inner_top.x, inner_bot.x, t), lerp(inner_top.y, inner_bot.y, t)));
                cols.push(line_col(0.15 + t * 0.85));
            }
            c.stroke_polyline_grad(&pts, 1.55, &cols, true);

            c.restore();
        }

        // 2) Continuous bent articulated curled chest arm (matching user's screenshot right belly curl!)
        if paw.curl_weight > 0.05 {
            self.draw_bent_curled_arm(c, paw, breath, paw.curl_weight);
        }

        // 3) Plump velvety striking cat arm + smears!
        let active_w = (1.0 - paw.idle_weight - paw.curl_weight).max(0.0);
        if active_w > 0.05 {
            let sh = self.live_shoulder(paw, breath);
            c.save();
            c.mul_alpha((active_w * 1.2).min(1.0));
            for sm in &paw.smears {
                c.save();
                c.mul_alpha(sm.alpha);
                self.draw_plump_arm(c, paw.side, sm.sx, sm.sy, sm.px, sm.py, 0.0, false, true);
                c.restore();
            }
            self.draw_plump_arm(
                c,
                paw.side,
                sh.x,
                sh.y,
                paw.pos.x,
                paw.pos.y,
                paw.impact_squash,
                true,
                false,
            );
            c.restore();
        }
    }

    fn arm_paw_colors(&self, side: PawSide) -> (Color, Color, Color, Option<Color>) {
        match self.skin {
            CatSkin::Black => (
                rgba_hex(0x141314, 1.0),
                rgba_hex(0x141314, 1.0),
                rgba_hex(0xd8dade, 1.0),
                None,
            ),
            CatSkin::OrangeTabby => (
                rgba_hex(0xef9e4b, 1.0),
                rgba_hex(0xfff5e4, 1.0),
                rgba_hex(0x9b541e, 0.85),
                Some(rgba_hex(0xa65c20, 0.85)),
            ),
            CatSkin::Calico => (
                if side == PawSide::Left { rgba_hex(0xea9445, 1.0) } else { rgba_hex(0x262324, 1.0) },
                rgba_hex(0xfcfaf4, 1.0),
                rgba_hex(0x6e625a, 0.85),
                Some(rgba_hex(0x7c7067, 0.85)),
            ),
            CatSkin::Tuxedo => (
                rgba_hex(0x191a1f, 1.0),
                rgba_hex(0xfaf9f5, 1.0),
                rgba_hex(0xd0d4dc, 0.90),
                Some(rgba_hex(0x5c606c, 0.75)),
            ),
            CatSkin::Ragdoll => (
                rgba_hex(0xfaf7f0, 1.0),
                rgba_hex(0xfdfbf7, 1.0),
                rgba_hex(0x74665a, 0.85),
                Some(rgba_hex(0x685b50, 0.82)),
            ),
            CatSkin::Siamese => (
                rgba_hex(0x3d2c22, 1.0),
                rgba_hex(0x3d2c22, 1.0),
                rgba_hex(0xb49e8c, 0.82),
                Some(rgba_hex(0x2c1e16, 0.80)),
            ),
        }
    }

    fn draw_bent_curled_arm(&self, c: &mut Canvas2D, paw: &PawState, breath: f32, alpha: f32) {
        let sh = self.live_shoulder(paw, breath);
        let cp = self.live_curled_pos(paw, breath);
        let sign = if paw.side == PawSide::Left { -1.0 } else { 1.0 };
        let elbow = Vec2::new(sh.x + sign * 8.0, cp.y + 8.0);
        let (arm_col, paw_col, crease_col, paw_rim) = self.arm_paw_colors(paw.side);

        c.save();
        c.mul_alpha(alpha);
        c.stroke_quad(sh, elbow, cp, 20.0, arm_col, 12, true);
        if self.skin == CatSkin::Ragdoll && paw.side == PawSide::Right {
            c.fill_ellipse((sh.x + cp.x) * 0.5 + 3.0, (sh.y + cp.y) * 0.5, 6.5, 8.5, 0.25, 12, rgba_hex(0x8a786a, 0.85));
        }
        if let Some(rc) = paw_rim {
            c.fill_ellipse(cp.x, cp.y, 13.7, 12.2, sign * 0.2, 16, rc);
        }
        c.fill_ellipse(cp.x, cp.y, 12.5, 11.0, sign * 0.2, 16, paw_col);

        // Iconic subtle curved belly-paw contour
        let p0 = Vec2::new(elbow.x + sign * 8.0, elbow.y - 16.0);
        let q1 = Vec2::new(elbow.x + sign * 4.0, elbow.y + 12.0);
        let p1 = Vec2::new(cp.x + sign * 2.0, cp.y + 10.0);
        let q2 = Vec2::new(cp.x - sign * 11.0, cp.y + 8.0);
        let p2 = Vec2::new(cp.x - sign * 12.0, cp.y - 4.0);

        let mut pts = Vec::with_capacity(17);
        let mut cols = Vec::with_capacity(17);
        for k in 0..=8 {
            let t = k as f32 / 8.0;
            let mt = 1.0 - t;
            pts.push(Vec2::new(
                mt * mt * p0.x + 2.0 * mt * t * q1.x + t * t * p1.x,
                mt * mt * p0.y + 2.0 * mt * t * q1.y + t * t * p1.y,
            ));
            let u = t * 0.6;
            let a = if u < 0.30 { lerp(0.0, 0.65, u / 0.30) } else { lerp(0.65, 0.72, (u - 0.30) / 0.55) };
            cols.push(with_alpha(crease_col, a));
        }
        for k in 1..=8 {
            let t = k as f32 / 8.0;
            let mt = 1.0 - t;
            pts.push(Vec2::new(
                mt * mt * p1.x + 2.0 * mt * t * q2.x + t * t * p2.x,
                mt * mt * p1.y + 2.0 * mt * t * q2.y + t * t * p2.y,
            ));
            let u = 0.6 + t * 0.4;
            let a = if u < 0.85 { 0.72 } else { lerp(0.72, 0.25, (u - 0.85) / 0.15) };
            cols.push(with_alpha(crease_col, a));
        }
        c.stroke_polyline_grad(&pts, 1.6, &cols, true);
        c.restore();
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_plump_arm(
        &self,
        c: &mut Canvas2D,
        side: PawSide,
        sx: f32,
        sy: f32,
        px: f32,
        py: f32,
        squash: f32,
        with_crease: bool,
        is_smear: bool,
    ) {
        let dx = px - sx;
        let dy = py - sy;
        let len = (dx * dx + dy * dy).sqrt().max(1.0);
        let ux = dx / len;
        let uy = dy / len;
        let nx = -uy;
        let ny = ux;

        let wrist_dist = (len - 8.0).max(6.0);
        let wx = sx + ux * wrist_dist;
        let wy = sy + uy * wrist_dist;

        let r_sh = 15.0;
        let r_wr = 10.6;
        let paw_rx = 14.8 * (1.0 + squash * 0.14);
        let paw_ry = 12.0 * (1.0 - squash * 0.12);

        let bow_side = if side == PawSide::Left { -1.0 } else { 1.0 };
        let bow_amp = (len * 0.052).min(7.5);
        let mid_x = (sx + wx) * 0.5 + bow_side * bow_amp * uy.abs();
        let mid_y = (sy + wy) * 0.5 + bow_amp * 0.45 * ux.abs();

        let l0 = Vec2::new(sx + nx * r_sh, sy + ny * r_sh);
        let l1 = Vec2::new(mid_x + nx * (r_sh * 0.86), mid_y + ny * (r_sh * 0.86));
        let l2 = Vec2::new(wx + nx * r_wr, wy + ny * r_wr);

        let r0 = Vec2::new(sx - nx * r_sh, sy - ny * r_sh);
        let r1 = Vec2::new(mid_x - nx * (r_sh * 0.86), mid_y - ny * (r_sh * 0.86));
        let r2 = Vec2::new(wx - nx * r_wr, wy - ny * r_wr);

        let (arm_col, paw_col, crease_col, paw_rim) = self.arm_paw_colors(side);
        let segs = 12usize;
        let mut prev_l = l0;
        let mut prev_r = r0;
        let mut prev_col = if is_smear { with_alpha(arm_col, 0.0) } else { arm_col };

        for k in 1..=segs {
            let t = k as f32 / segs as f32;
            let mt = 1.0 - t;
            let cur_l = Vec2::new(
                mt * mt * l0.x + 2.0 * mt * t * l1.x + t * t * l2.x,
                mt * mt * l0.y + 2.0 * mt * t * l1.y + t * t * l2.y,
            );
            let cur_r = Vec2::new(
                mt * mt * r0.x + 2.0 * mt * t * r1.x + t * t * r2.x,
                mt * mt * r0.y + 2.0 * mt * t * r1.y + t * t * r2.y,
            );
            let seg_base = lerp_color(arm_col, paw_col, smoothstep(0.45, 0.88, t));
            let cur_col = if is_smear {
                let a = if t < 0.40 {
                    0.0
                } else if t < 0.72 {
                    lerp(0.0, 0.65, (t - 0.40) / 0.32)
                } else {
                    lerp(0.65, 1.0, (t - 0.72) / 0.28)
                };
                with_alpha(seg_base, a)
            } else {
                seg_base
            };
            c.tri(prev_l, prev_col, cur_l, cur_col, cur_r, cur_col);
            c.tri(prev_l, prev_col, cur_r, cur_col, prev_r, prev_col);
            prev_l = cur_l;
            prev_r = cur_r;
            prev_col = cur_col;
        }

        if !is_smear {
            c.fill_ellipse(sx, sy, r_sh, r_sh, 0.0, 14, arm_col);
            if self.skin == CatSkin::Ragdoll && side == PawSide::Right {
                c.fill_ellipse(lerp(sx, px, 0.56), lerp(sy, py, 0.56), 6.5, 8.2, uy.atan2(ux), 12, rgba_hex(0x8a786a, 0.85));
            }
            if let Some(rc) = paw_rim {
                c.fill_ellipse(px, py, paw_rx + 1.3, paw_ry + 1.3, 0.0, 18, rc);
            }
        }
        c.fill_ellipse(px, py, paw_rx, paw_ry, 0.0, 18, paw_col);

        // Subtle separation crease lines ONLY where arm crosses torso
        if !is_smear && with_crease && len > 28.0 {
            let start_f = 0.16;
            let max_torso_f = if dy > 1.0 {
                ((CAT_BASE_Y - 4.0 - sy) / dy).clamp(start_f + 0.05, 0.64)
            } else {
                0.60
            };
            let end_f = max_torso_f;
            if end_f > start_f + 0.08 {
                for sgn in [-1.0f32, 1.0] {
                    let csx = sx + ux * (len * start_f) + nx * sgn * (r_sh * 0.86);
                    let csy = sy + uy * (len * start_f) + ny * sgn * (r_sh * 0.86);
                    let cex = sx + ux * (len * end_f) + nx * sgn * lerp(r_sh, r_wr, end_f);
                    let cey = sy + uy * (len * end_f) + ny * sgn * lerp(r_sh, r_wr, end_f);
                    let mut pts = Vec::with_capacity(7);
                    let mut cols = Vec::with_capacity(7);
                    for k in 0..=6 {
                        let t = k as f32 / 6.0;
                        pts.push(Vec2::new(lerp(csx, cex, t), lerp(csy, cey, t)));
                        let a = if t < 0.22 {
                            lerp(0.0, 0.62, t / 0.22)
                        } else if t < 0.78 {
                            lerp(0.62, 0.52, (t - 0.22) / 0.56)
                        } else {
                            lerp(0.52, 0.0, (t - 0.78) / 0.22)
                        };
                        cols.push(with_alpha(crease_col, a));
                    }
                    c.stroke_polyline_grad(&pts, 1.45, &cols, true);
                }
            }
        }
    }

    // --------------------------------------------------------- Layer 5: Alive FX
    fn draw_alive_fx(&self, c: &mut Canvas2D, breath: f32) {
        let now = self.elapsed;

        // 1) Pulsing comic anger vein (💢) when grumpy
        if self.cross_amount > 0.12 {
            let hp = self.spine_point(0.18, breath);
            let slam_pulse = 1.0 + 0.24 * (1.0 - (now - self.last_slam_at) / 0.25).max(0.0);
            let sc = self.cross_amount * slam_pulse;
            c.save();
            c.translate(hp.x - 57.0 + self.face_turn_x * 0.4, hp.y - 34.0);
            c.rotate(-0.14);
            c.scale(sc, sc);
            c.mul_alpha((self.cross_amount * 1.1).min(1.0));
            let draw_vein = |c: &mut Canvas2D, col: Color, w: f32| {
                let r = 5.2;
                let off = 6.0;
                for (ox, oy, a0, a1) in [
                    (-off, -off, 0.05 * PI, 0.45 * PI),
                    (off, -off, 0.55 * PI, 0.95 * PI),
                    (off, off, 1.05 * PI, 1.45 * PI),
                    (-off, off, 1.55 * PI, 1.95 * PI),
                ] {
                    let mut pts = Vec::with_capacity(7);
                    for k in 0..=6 {
                        let a = lerp(a0, a1, k as f32 / 6.0);
                        pts.push(Vec2::new(ox + a.cos() * r, oy + a.sin() * r));
                    }
                    c.stroke_polyline(&pts, w, col, true);
                }
            };
            draw_vein(c, rgba_hex(0xfbfaf3, 1.0), 5.2);
            draw_vein(c, rgba_hex(0xe2483d, 1.0), 2.6);
            c.restore();
        }

        // 2) Particles (bang, dust, Zzz, groom sparkles)
        for p in &self.fx {
            let age = now - p.created_at;
            let u = clamp(age / p.lifetime, 0.0, 1.0);
            c.save();
            match p.kind {
                FxKind::Bang => {
                    let s = p.size * (0.55 + 0.65 * (u / 0.35).min(1.0));
                    let a = if u < 0.45 { 1.0 } else { (1.0 - (u - 0.45) / 0.55).max(0.0) };
                    c.mul_alpha(a);
                    c.translate(p.x, p.y);
                    let mut pts = Vec::with_capacity(16);
                    for i in 0..16 {
                        let ang = (i as f32 / 16.0) * TAU;
                        let rad = if i % 2 == 0 { s } else { s * 0.46 };
                        pts.push(Vec2::new(ang.cos() * rad, ang.sin() * rad));
                    }
                    c.fill_fan(Vec2::new(0.0, 0.0), &pts, rgba_hex(0xfbfaf3, 1.0));
                    c.stroke_closed_loop(&pts, 2.0, rgba_hex(0x1d1d1b, 1.0));
                }
                FxKind::Dust => {
                    let r = p.size * (0.65 + 0.85 * u);
                    c.mul_alpha(0.85 * (1.0 - u));
                    c.fill_ellipse(p.x, p.y, r + 1.0, r + 1.0, 0.0, 12, rgba_hex(0xb9b4a4, 1.0));
                    c.fill_ellipse(p.x, p.y, r, r, 0.0, 12, rgba_hex(0xf4f1e6, 1.0));
                }
                FxKind::SleepZ => {
                    let sway_x = (age * 2.8).sin() * 6.5;
                    let sc = 0.72 + u * 0.55;
                    let a = (u / 0.16).min(1.0) * clamp((1.0 - u) / 0.25, 0.0, 1.0);
                    c.mul_alpha(a);
                    c.translate(p.x + sway_x, p.y);
                    c.scale(sc, sc);
                    let z_pts = [
                        Vec2::new(-6.0, -7.0),
                        Vec2::new(6.0, -7.0),
                        Vec2::new(-6.0, 7.0),
                        Vec2::new(6.0, 7.0),
                    ];
                    c.stroke_polyline(&z_pts, 5.4, rgba_hex(0x1d1d1b, 1.0), true);
                    c.stroke_polyline(&z_pts, 2.8, rgba_hex(0xfbfaf3, 1.0), true);
                }
                FxKind::Sparkle => {
                    let pop = (u * PI).sin().max(0.0);
                    let s = p.size * (0.4 + 0.75 * pop);
                    c.mul_alpha(pop);
                    c.translate(p.x, p.y);
                    c.rotate(u * 0.75);
                    let mut pts = Vec::with_capacity(8);
                    for i in 0..8 {
                        let ang = (i as f32 / 8.0) * TAU;
                        let rad = if i % 2 == 0 { s } else { s * 0.28 };
                        pts.push(Vec2::new(ang.cos() * rad, ang.sin() * rad));
                    }
                    c.fill_fan(Vec2::new(0.0, 0.0), &pts, rgba_hex(0xfff5b8, 1.0));
                    c.stroke_closed_loop(&pts, 1.3, rgba_hex(0x332e22, 1.0));
                }
            }
            c.restore();
        }
    }
}

/// Draw a sleek ocean-teal studio backdrop (matching user's KuroCat screenshot!)
/// or dark/warm backdrop directly into the batched 2D canvas.
pub fn draw_backdrop(c: &mut Canvas2D, w: f32, h: f32, theme: &str) {
    let (top, mid, bot) = match theme {
        "dark" => (
            rgba_hex(0x1a2232, 1.0),
            rgba_hex(0x141b28, 1.0),
            rgba_hex(0x0d121c, 1.0),
        ),
        "warm" => (
            rgba_hex(0x4b423c, 1.0),
            rgba_hex(0x3b332e, 1.0),
            rgba_hex(0x2b2522, 1.0),
        ),
        _ => (
            // Default "teal": rich ocean-teal inspired by user's KuroCat screenshot!
            rgba_hex(0x287b99, 1.0),
            rgba_hex(0x216b87, 1.0),
            rgba_hex(0x18536a, 1.0),
        ),
    };
    let my = h * 0.55;
    c.tri(Vec2::new(0.0, 0.0), top, Vec2::new(w, 0.0), top, Vec2::new(w, my), mid);
    c.tri(Vec2::new(0.0, 0.0), top, Vec2::new(w, my), mid, Vec2::new(0.0, my), mid);
    c.tri(Vec2::new(0.0, my), mid, Vec2::new(w, my), mid, Vec2::new(w, h), bot);
    c.tri(Vec2::new(0.0, my), mid, Vec2::new(w, h), bot, Vec2::new(0.0, h), bot);
}

#[allow(dead_code)]
pub fn color_lerp_pub(a: Color, b: Color, t: f32) -> Color {
    lerp_color(a, b, t)
}
