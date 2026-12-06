// cat2d.rs — KuroCat's "2D 经典" cat, which upstream draws procedurally from a
// skin config (src/catSkins.ts: faceShape / earShape / pupilShape / ...) instead
// of using the 3D plush sprites. This is a compact shape rig: ellipses, triangles,
// tapered strokes, all emitted as world-space triangles grouped by colour.
//
// Units: screen pixels, origin at the cat's feet, +x right, +y up.

pub type Color = [f32; 4];

pub struct Group {
    pub color: Color,
    pub tris: Vec<f32>,
}

// ---------------------------------------------------------------- primitives
fn ellipse(out: &mut Vec<f32>, cx: f32, cy: f32, rx: f32, ry: f32, seg: usize, rot: f32) {
    let (s, c) = rot.sin_cos();
    let mut pts = Vec::with_capacity(seg);
    for i in 0..seg {
        let a = i as f32 / seg as f32 * std::f32::consts::TAU;
        let (x, y) = (a.cos() * rx, a.sin() * ry);
        pts.push((cx + x * c - y * s, cy + x * s + y * c));
    }
    for i in 0..seg {
        let p0 = pts[i];
        let p1 = pts[(i + 1) % seg];
        out.extend_from_slice(&[cx, cy, p0.0, p0.1, p1.0, p1.1]);
    }
}

fn tri(out: &mut Vec<f32>, a: (f32, f32), b: (f32, f32), c: (f32, f32)) {
    out.extend_from_slice(&[a.0, a.1, b.0, b.1, c.0, c.1]);
}

/// Thick line as a quad (world units).
fn stroke(out: &mut Vec<f32>, a: (f32, f32), b: (f32, f32), w: f32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = (dx * dx + dy * dy).sqrt().max(1e-4);
    let (nx, ny) = (-dy / l * w * 0.5, dx / l * w * 0.5);
    let (p0, p1) = ((a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny));
    let (p2, p3) = ((b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny));
    out.extend_from_slice(&[p0.0, p0.1, p1.0, p1.1, p2.0, p2.1]);
    out.extend_from_slice(&[p0.0, p0.1, p2.0, p2.1, p3.0, p3.1]);
}

/// Tapered strip along a quadratic bezier — the tail.
fn tail(out: &mut Vec<f32>, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), w0: f32, w1: f32, n: usize) {
    let mut prev: Option<((f32, f32), (f32, f32), (f32, f32))> = None;
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let mt = 1.0 - t;
        let x = mt * mt * p0.0 + 2.0 * mt * t * p1.0 + t * t * p2.0;
        let y = mt * mt * p0.1 + 2.0 * mt * t * p1.1 + t * t * p2.1;
        // tangent
        let tx = 2.0 * mt * (p1.0 - p0.0) + 2.0 * t * (p2.0 - p1.0);
        let ty = 2.0 * mt * (p1.1 - p0.1) + 2.0 * t * (p2.1 - p1.1);
        let l = (tx * tx + ty * ty).sqrt().max(1e-4);
        let w = (w0 * (1.0 - t) + w1 * t) * 0.5;
        let (nx, ny) = (-ty / l * w, tx / l * w);
        let a = (x + nx, y + ny);
        let b = (x - nx, y - ny);
        if let Some((pa, pb, _)) = prev {
            out.extend_from_slice(&[pa.0, pa.1, a.0, a.1, b.0, b.1]);
            out.extend_from_slice(&[pa.0, pa.1, b.0, b.1, pb.0, pb.1]);
        }
        prev = Some((a, b, (x, y)));
    }
    // rounded tip
    let (tx, ty) = (p2.0, p2.1);
    ellipse(out, tx, ty, w1 * 0.5, w1 * 0.5, 10, 0.0);
}

// -------------------------------------------------------------------- rig
struct Rig {
    s: f32,   // global scale
    bob: f32, // vertical offset
}

impl Rig {
    fn p(&self, x: f32, y: f32) -> (f32, f32) {
        (x * self.s, y * self.s + self.bob)
    }
}

/// Build one frame. `t` seconds, `pulse` 0..1 typing envelope, `blink` 0..1.
pub fn build(t: f32, pulse: f32, blink: f32) -> Vec<Group> {
    let mut g: Vec<Group> = Vec::new();
    let breath = (t * std::f32::consts::TAU * 0.5).sin();
    let s = 0.98 + 0.02 * breath + 0.015 * pulse;
    let rig = Rig { s, bob: 1.1 * breath + 1.6 * pulse };
    let sway = 0.045 * (t * std::f32::consts::TAU * 0.23).sin() + 0.05 * pulse;

    let fur: Color = [0.077, 0.077, 0.094, 1.0];
    let outline: Color = [0.165, 0.165, 0.20, 1.0];
    let ear_in: Color = [0.36, 0.20, 0.24, 1.0];
    let iris: Color = [0.80, 0.88, 0.34, 1.0];
    let pupil: Color = [0.03, 0.03, 0.045, 1.0];
    let white: Color = [1.0, 1.0, 1.0, 0.92];
    let nose: Color = [0.86, 0.42, 0.48, 1.0];
    let whisker: Color = [0.78, 0.78, 0.82, 0.45];
    let shadow: Color = [0.0, 0.0, 0.0, 0.42];

    // ---- ground shadow
    let mut v = Vec::new();
    ellipse(&mut v, 0.0, 3.0, 62.0 * s, 9.0, 24, 0.0);
    g.push(Group { color: shadow, tris: v });

    // ---- tail (behind the body)
    let tail_tip = (86.0 + 6.0 * (t * 2.4).sin() + 10.0 * pulse, 66.0 + 8.0 * sway * 10.0);
    let mut v = Vec::new();
    tail(
        &mut v,
        (30.0, 30.0),
        (72.0, 4.0 + 14.0 * (t * 1.7).sin() + 12.0 * pulse),
        tail_tip,
        15.0,
        5.0,
        14,
    );
    scale_tris(&mut v, &rig);
    g.push(Group { color: outline, tris: v });
    let mut v = Vec::new();
    tail(
        &mut v,
        (30.0, 30.0),
        (72.0, 4.0 + 14.0 * (t * 1.7).sin() + 12.0 * pulse),
        tail_tip,
        11.5,
        3.6,
        14,
    );
    scale_tris(&mut v, &rig);
    g.push(Group { color: fur, tris: v });

    // ---- body (outline then fill)
    let mut v = Vec::new();
    ellipse(&mut v, 0.0, 44.0, 49.0, 48.0, 34, 0.0);
    scale_tris(&mut v, &rig);
    g.push(Group { color: outline, tris: v });
    let mut v = Vec::new();
    ellipse(&mut v, 0.0, 44.0, 46.0, 45.0, 34, 0.0);
    scale_tris(&mut v, &rig);
    g.push(Group { color: fur, tris: v });

    // ---- paws
    let lift_l = if pulse > 0.25 { 5.0 * pulse } else { 0.0 };
    let lift_r = if pulse > 0.55 { 5.0 * pulse } else { 0.0 };
    for (px, lift) in [(-22.0f32, lift_l), (22.0, lift_r)] {
        let mut v = Vec::new();
        ellipse(&mut v, px, 13.0 + lift, 15.5, 10.5, 20, 0.0);
        scale_tris(&mut v, &rig);
        g.push(Group { color: outline, tris: v });
        let mut v = Vec::new();
        ellipse(&mut v, px, 13.0 + lift, 13.5, 8.8, 20, 0.0);
        scale_tris(&mut v, &rig);
        g.push(Group { color: fur, tris: v });
    }

    // ---- ears (behind the head)
    let head = (0.0f32, 104.0f32, 41.0f32);
    let ear_tilt = 0.03 * (t * 2.0).sin() + 0.10 * pulse;
    for side in [-1.0f32, 1.0] {
        let base_x = side * 24.0;
        let tip = (side * (34.0 + 6.0 * ear_tilt), 150.0);
        let mut v = Vec::new();
        tri(
            &mut v,
            rig.p(base_x - 13.0, 128.0),
            rig.p(base_x + 15.0, 132.0),
            rig.p(tip.0, tip.1),
        );
        g.push(Group { color: outline, tris: v });
        let mut v = Vec::new();
        tri(
            &mut v,
            rig.p(base_x - 9.0, 129.0),
            rig.p(base_x + 11.0, 132.5),
            rig.p(tip.0 * 0.92, tip.1 - 3.0),
        );
        g.push(Group { color: fur, tris: v });
        let mut v = Vec::new();
        tri(
            &mut v,
            rig.p(base_x - 4.0, 130.5),
            rig.p(base_x + 6.0, 132.5),
            rig.p(tip.0 * 0.82, tip.1 - 9.0),
        );
        g.push(Group { color: ear_in, tris: v });
    }

    // ---- head
    let mut v = Vec::new();
    ellipse(&mut v, head.0, head.1, head.2, head.2, 34, 0.0);
    scale_tris(&mut v, &rig);
    g.push(Group { color: outline, tris: v });
    let mut v = Vec::new();
    ellipse(&mut v, head.0, head.1, head.2 - 2.4, head.2 - 2.4, 34, 0.0);
    scale_tris(&mut v, &rig);
    g.push(Group { color: fur, tris: v });

    // ---- face
    let eye_y = 108.0;
    let open = (1.0 - blink).clamp(0.0, 1.0);
    for side in [-1.0f32, 1.0] {
        let ex = side * 16.5;
        let ry = 10.5 * open.max(0.10);
        let mut v = Vec::new();
        ellipse(&mut v, ex, eye_y, 9.2, ry, 20, 0.0);
        scale_tris(&mut v, &rig);
        g.push(Group { color: iris, tris: v });
        if open > 0.35 {
            let mut v = Vec::new();
            ellipse(&mut v, ex, eye_y, 3.9, 8.4 * open, 16, 0.0);
            scale_tris(&mut v, &rig);
            g.push(Group { color: pupil, tris: v });
            let mut v = Vec::new();
            ellipse(&mut v, ex + side * 2.6, eye_y + 3.6, 2.3, 2.3 * open, 10, 0.0);
            scale_tris(&mut v, &rig);
            g.push(Group { color: white, tris: v });
        }
    }

    // nose + "w" mouth
    let mut v = Vec::new();
    tri(
        &mut v,
        rig.p(-4.0, 95.0),
        rig.p(4.0, 95.0),
        rig.p(0.0, 90.0),
    );
    g.push(Group { color: nose, tris: v });
    let mut v = Vec::new();
    stroke(&mut v, rig.p(0.0, 89.6), rig.p(-5.5, 86.0), 1.6 * s);
    stroke(&mut v, rig.p(0.0, 89.6), rig.p(5.5, 86.0), 1.6 * s);
    stroke(&mut v, rig.p(-5.5, 86.0), rig.p(-9.5, 88.0), 1.6 * s);
    stroke(&mut v, rig.p(5.5, 86.0), rig.p(9.5, 88.0), 1.6 * s);
    g.push(Group { color: outline, tris: v });

    // whiskers
    let mut v = Vec::new();
    for side in [-1.0f32, 1.0] {
        for (dy, len) in [(3.0f32, 24.0f32), (-1.0, 26.0), (-5.0, 23.0)] {
            stroke(
                &mut v,
                rig.p(side * 30.0, 96.0 + dy),
                rig.p(side * (30.0 + len), 96.0 + dy * 1.9),
                1.1 * s,
            );
        }
    }
    g.push(Group { color: whisker, tris: v });

    g
}

fn scale_tris(v: &mut [f32], rig: &Rig) {
    for i in (0..v.len()).step_by(2) {
        v[i] *= rig.s;
        v[i + 1] = v[i + 1] * rig.s + rig.bob;
    }
}
