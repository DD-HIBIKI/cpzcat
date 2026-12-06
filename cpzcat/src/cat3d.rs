// cat3d.rs — Faithful 1:1 port of upstream KuroCat 3D (src/catEngine3d.ts +
// src/furShader3d.ts + src/keyboard3d.ts, MIT © qianyiai & contributors) to
// zero-dependency Rust + OpenGL ES 2.0 (VC4 V3D 2.1 on Cardputer Zero).
//
// Zero external 3D model files: 100% procedural geometry (one-piece mochi-pear
// Lathe body with GPU vertex-shader spine bend & head YXZ rotation, procedural
// ears, dynamic parallel-transport TaperTube3D arms & tail, curved surface-
// conforming analytical GLSL eyes, 3D collar + swinging golden bell, sculpted
// 3D gaming headset, and 3D beveled 65% mechanical keyboard).

use std::f32::consts::{PI, TAU};
use std::ffi::CString;
use std::os::raw::{c_char, c_int, c_uint, c_void};

use crate::cat2d::{find_key_index, KeyAccent, KB_TOTAL_ROWS, KB_TOTAL_UNITS, KEYS_65};
use crate::skin::{hex_to_linear, CatSkin};

// --------------------------------------------------------------- GLES2 FFI
extern "C" {
    fn glEnable(cap: c_uint);
    fn glDisable(cap: c_uint);
    fn glBlendFunc(s: c_uint, d: c_uint);
    fn glDepthFunc(f: c_uint);
    fn glDepthMask(flag: u8);
    fn glPolygonOffset(factor: f32, units: f32);
    fn glClear(mask: c_uint);
    fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    fn glViewport(x: c_int, y: c_int, w: c_int, h: c_int);
    fn glGenBuffers(n: c_int, b: *mut c_uint);
    fn glBindBuffer(target: c_uint, b: c_uint);
    fn glBufferData(target: c_uint, size: isize, data: *const c_void, usage: c_uint);
    fn glEnableVertexAttribArray(i: c_uint);
    fn glDisableVertexAttribArray(i: c_uint);
    fn glVertexAttribPointer(
        i: c_uint,
        size: c_int,
        ty: c_uint,
        norm: u8,
        stride: c_int,
        ptr: *const c_void,
    );
    fn glCreateShader(ty: c_uint) -> c_uint;
    fn glShaderSource(s: c_uint, count: c_int, src: *const *const c_char, len: *const c_int);
    fn glCompileShader(s: c_uint);
    fn glGetShaderiv(s: c_uint, pname: c_uint, out: *mut c_int);
    fn glGetShaderInfoLog(s: c_uint, max: c_int, len: *mut c_int, log: *mut c_char);
    fn glCreateProgram() -> c_uint;
    fn glAttachShader(p: c_uint, s: c_uint);
    fn glLinkProgram(p: c_uint);
    fn glGetProgramiv(p: c_uint, pname: c_uint, out: *mut c_int);
    fn glGetProgramInfoLog(p: c_uint, max: c_int, len: *mut c_int, log: *mut c_char);
    fn glUseProgram(p: c_uint);
    fn glGetAttribLocation(p: c_uint, name: *const c_char) -> c_int;
    fn glGetUniformLocation(p: c_uint, name: *const c_char) -> c_int;
    fn glUniform1f(loc: c_int, a: f32);
    fn glUniform2f(loc: c_int, a: f32, b: f32);
    fn glUniform3f(loc: c_int, a: f32, b: f32, c: f32);
    fn glUniform4f(loc: c_int, a: f32, b: f32, c: f32, d: f32);
    fn glUniformMatrix3fv(loc: c_int, n: c_int, tr: u8, v: *const f32);
    fn glUniformMatrix4fv(loc: c_int, n: c_int, tr: u8, v: *const f32);
    fn glDrawElements(mode: c_uint, count: c_int, ty: c_uint, idx: *const c_void);
    fn glDrawArrays(mode: c_uint, first: c_int, count: c_int);
}

const GL_ARRAY_BUFFER: c_uint = 0x8892;
const GL_ELEMENT_ARRAY_BUFFER: c_uint = 0x8893;
const GL_STATIC_DRAW: c_uint = 0x88E4;
const GL_DYNAMIC_DRAW: c_uint = 0x88E8;
const GL_TRIANGLES: c_uint = 0x0004;
const GL_UNSIGNED_SHORT: c_uint = 0x1403;
const GL_FLOAT: c_uint = 0x1406;
const GL_COLOR_BUFFER_BIT: c_uint = 0x4000;
const GL_DEPTH_BUFFER_BIT: c_uint = 0x0100;
const GL_DEPTH_TEST: c_uint = 0x0B71;
const GL_BLEND: c_uint = 0x0BE2;
const GL_POLYGON_OFFSET_FILL: c_uint = 0x8037;
const GL_ONE: c_uint = 1;
const GL_ONE_MINUS_SRC_ALPHA: c_uint = 0x0303;
const GL_LEQUAL: c_uint = 0x0203;
const GL_VERTEX_SHADER: c_uint = 0x8B31;
const GL_FRAGMENT_SHADER: c_uint = 0x8B30;
const GL_COMPILE_STATUS: c_uint = 0x8B81;
const GL_LINK_STATUS: c_uint = 0x8B82;

// ----------------------------------------------------------------- 3D Math
const Z_SCALE: f32 = 0.82;
const BODY_H: f32 = 1.98;
const HEAD_CY: f32 = 1.56;
const EYE_MAX_RX: f32 = 0.175;
const EYE_MAX_RY: f32 = 0.160;
const COLLAR_Y: f32 = 1.32;

#[derive(Clone, Copy, Default)]
struct V3 {
    x: f32,
    y: f32,
    z: f32,
}

impl V3 {
    #[inline]
    const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    #[inline]
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    #[inline]
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    #[inline]
    fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
    #[inline]
    fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    #[inline]
    fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    #[inline]
    fn len(self) -> f32 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }
    #[inline]
    fn dist(self, o: Self) -> f32 {
        self.sub(o).len()
    }
    #[inline]
    fn norm(self) -> Self {
        let l = self.len();
        if l > 1e-6 {
            self.scale(1.0 / l)
        } else {
            Self::new(0.0, 1.0, 0.0)
        }
    }
    #[inline]
    fn lerp(self, o: Self, t: f32) -> Self {
        Self::new(
            self.x + (o.x - self.x) * t,
            self.y + (o.y - self.y) * t,
            self.z + (o.z - self.z) * t,
        )
    }
}

type M4 = [f32; 16];

fn m4_id() -> M4 {
    let mut m = [0.0f32; 16];
    m[0] = 1.0;
    m[5] = 1.0;
    m[10] = 1.0;
    m[15] = 1.0;
    m
}

fn m4_mul(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0f32; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = a[r] * b[c * 4]
                + a[4 + r] * b[c * 4 + 1]
                + a[8 + r] * b[c * 4 + 2]
                + a[12 + r] * b[c * 4 + 3];
        }
    }
    o
}

fn m4_translate(x: f32, y: f32, z: f32) -> M4 {
    let mut m = m4_id();
    m[12] = x;
    m[13] = y;
    m[14] = z;
    m
}

fn m4_scale(x: f32, y: f32, z: f32) -> M4 {
    let mut m = m4_id();
    m[0] = x;
    m[5] = y;
    m[10] = z;
    m
}

fn m4_rot_x(a: f32) -> M4 {
    let (s, c) = a.sin_cos();
    let mut m = m4_id();
    m[5] = c;
    m[6] = s;
    m[9] = -s;
    m[10] = c;
    m
}

fn m4_rot_y(a: f32) -> M4 {
    let (s, c) = a.sin_cos();
    let mut m = m4_id();
    m[0] = c;
    m[2] = -s;
    m[8] = s;
    m[10] = c;
    m
}

fn m4_rot_z(a: f32) -> M4 {
    let (s, c) = a.sin_cos();
    let mut m = m4_id();
    m[0] = c;
    m[1] = s;
    m[4] = -s;
    m[5] = c;
    m
}

/// R = Ry(yaw) * Rx(pitch) * Rz(roll) — exact match to THREE.Euler(pitch, yaw, roll, 'YXZ').
fn m4_euler_yxz(pitch: f32, yaw: f32, roll: f32) -> M4 {
    m4_mul(&m4_mul(&m4_rot_y(yaw), &m4_rot_x(pitch)), &m4_rot_z(roll))
}

/// R = Rx(rx) * Ry(ry) * Rz(rz) — exact match to THREE.Euler(rx, ry, rz, 'XYZ').
fn m4_euler_xyz(rx: f32, ry: f32, rz: f32) -> M4 {
    m4_mul(&m4_mul(&m4_rot_x(rx), &m4_rot_y(ry)), &m4_rot_z(rz))
}

fn m4_trs_xyz(pos: V3, rot: V3, scl: V3) -> M4 {
    m4_mul(
        &m4_translate(pos.x, pos.y, pos.z),
        &m4_mul(&m4_euler_xyz(rot.x, rot.y, rot.z), &m4_scale(scl.x, scl.y, scl.z)),
    )
}

fn m4_trs_yxz(pos: V3, pitch: f32, yaw: f32, roll: f32, scl: V3) -> M4 {
    m4_mul(
        &m4_translate(pos.x, pos.y, pos.z),
        &m4_mul(&m4_euler_yxz(pitch, yaw, roll), &m4_scale(scl.x, scl.y, scl.z)),
    )
}

fn m4_transform_pt(m: &M4, p: V3) -> V3 {
    V3::new(
        m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12],
        m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13],
        m[2] * p.x + m[6] * p.y + m[10] * p.z + m[14],
    )
}

fn m4_persp(fovy: f32, aspect: f32, near: f32, far: f32) -> M4 {
    let f = 1.0 / (fovy * 0.5).tan();
    let mut m = [0.0f32; 16];
    m[0] = f / aspect;
    m[5] = f;
    m[10] = (far + near) / (near - far);
    m[11] = -1.0;
    m[14] = 2.0 * far * near / (near - far);
    m
}

fn m4_look_at(eye: V3, target: V3, up: V3) -> M4 {
    let f = target.sub(eye).norm();
    let s = f.cross(up).norm();
    let u = s.cross(f);
    let mut m = m4_id();
    m[0] = s.x;
    m[4] = s.y;
    m[8] = s.z;
    m[12] = -s.dot(eye);
    m[1] = u.x;
    m[5] = u.y;
    m[9] = u.z;
    m[13] = -u.dot(eye);
    m[2] = -f.x;
    m[6] = -f.y;
    m[10] = -f.z;
    m[14] = f.dot(eye);
    m
}

/// Exact 3x3 normal matrix (inverse-transpose of upper-left 3x3 of ModelView).
fn m3_normal_matrix(mv: &M4) -> [f32; 9] {
    let a00 = mv[0];
    let a10 = mv[1];
    let a20 = mv[2];
    let a01 = mv[4];
    let a11 = mv[5];
    let a21 = mv[6];
    let a02 = mv[8];
    let a12 = mv[9];
    let a22 = mv[10];

    // Cofactors of A -> transpose of cofactor / det is inv(A), so cofactor / det is inv(A)^T!
    let c00 = a11 * a22 - a12 * a21;
    let c10 = -(a01 * a22 - a02 * a21);
    let c20 = a01 * a12 - a02 * a11;
    let c01 = -(a10 * a22 - a12 * a20);
    let c11 = a00 * a22 - a02 * a20;
    let c21 = -(a00 * a12 - a02 * a10);
    let c02 = a10 * a21 - a11 * a20;
    let c12 = -(a00 * a21 - a01 * a20);
    let c22 = a00 * a11 - a01 * a10;

    let det = a00 * c00 + a01 * c01 + a02 * c02;
    if det.abs() < 1e-8 {
        return [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    }
    let inv = 1.0 / det;
    // Column-major 3x3
    [
        c00 * inv, c10 * inv, c20 * inv,
        c01 * inv, c11 * inv, c21 * inv,
        c02 * inv, c12 * inv, c22 * inv,
    ]
}

#[inline]
fn clamp(v: f32, lo: f32, hi: f32) -> f32 {
    v.max(lo).min(hi)
}

#[inline]
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp((x - a) / (b - a).max(1e-6), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn approach(rate: f32, dt: f32) -> f32 {
    1.0 - (-rate * dt).exp()
}

// ------------------------------------------------------------ PRNG & Springs
struct Rng(u32);
impl Rng {
    fn new(seed: u32) -> Self {
        Self(if seed == 0 { 0x9e37_79b9 } else { seed })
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

#[derive(Clone, Copy)]
struct Spring1D {
    x: f32,
    v: f32,
    hz: f32,
    damping: f32,
}

impl Spring1D {
    const fn new(x: f32, hz: f32, damping: f32) -> Self {
        Self { x, v: 0.0, hz, damping }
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

#[derive(Clone, Copy)]
struct Spring3D {
    x: V3,
    v: V3,
    hz: f32,
    damping: f32,
}

impl Spring3D {
    const fn new(x: V3, hz: f32, damping: f32) -> Self {
        Self { x, v: V3::new(0.0, 0.0, 0.0), hz, damping }
    }
    fn step(&mut self, target: V3, dt: f32) -> V3 {
        let w = TAU * self.hz;
        let n = ((dt * 240.0).ceil() as usize).clamp(1, 32);
        let h = dt / n as f32;
        for _ in 0..n {
            self.v.x += (w * w * (target.x - self.x.x) - 2.0 * self.damping * w * self.v.x) * h;
            self.v.y += (w * w * (target.y - self.x.y) - 2.0 * self.damping * w * self.v.y) * h;
            self.v.z += (w * w * (target.z - self.x.z) - 2.0 * self.damping * w * self.v.z) * h;
            self.x.x += self.v.x * h;
            self.x.y += self.v.y * h;
            self.x.z += self.v.z * h;
        }
        self.x
    }
}

// ------------------------------------------------------ Catmull-Rom Splines
fn catmull_rom_eval(pts: &[V3], t_norm: f32, centripetal: bool) -> V3 {
    let n = pts.len();
    if n == 0 {
        return V3::default();
    }
    if n == 1 {
        return pts[0];
    }
    let segs = (n - 1) as f32;
    let u_all = clamp(t_norm, 0.0, 1.0) * segs;
    let i = (u_all.floor() as usize).min(n - 2);
    let local_t = u_all - i as f32;

    let p1 = pts[i];
    let p2 = pts[i + 1];
    let p0 = if i == 0 { p1.sub(p2.sub(p1)) } else { pts[i - 1] };
    let p3 = if i + 2 >= n { p2.add(p2.sub(p1)) } else { pts[i + 2] };

    if !centripetal {
        let t = local_t;
        let t2 = t * t;
        let t3 = t2 * t;
        return V3::new(
            0.5 * ((2.0 * p1.x) + (-p0.x + p2.x) * t + (2.0 * p0.x - 5.0 * p1.x + 4.0 * p2.x - p3.x) * t2 + (-p0.x + 3.0 * p1.x - 3.0 * p2.x + p3.x) * t3),
            0.5 * ((2.0 * p1.y) + (-p0.y + p2.y) * t + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2 + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3),
            0.5 * ((2.0 * p1.z) + (-p0.z + p2.z) * t + (2.0 * p0.z - 5.0 * p1.z + 4.0 * p2.z - p3.z) * t2 + (-p0.z + 3.0 * p1.z - 3.0 * p2.z + p3.z) * t3),
        );
    }

    // Centripetal Catmull-Rom (alpha = 0.5) matching Three.js 'centripetal'
    let dt0 = p0.dist(p1).sqrt().max(1e-4);
    let dt1 = p1.dist(p2).sqrt().max(1e-4);
    let dt2 = p2.dist(p3).sqrt().max(1e-4);
    let t0 = 0.0;
    let t1 = t0 + dt0;
    let t2 = t1 + dt1;
    let t3 = t2 + dt2;
    let t = mix(t1, t2, local_t);

    let a1 = p0.scale((t1 - t) / (t1 - t0)).add(p1.scale((t - t0) / (t1 - t0)));
    let a2 = p1.scale((t2 - t) / (t2 - t1)).add(p2.scale((t - t1) / (t2 - t1)));
    let a3 = p2.scale((t3 - t) / (t3 - t2)).add(p3.scale((t - t2) / (t3 - t2)));
    let b1 = a1.scale((t2 - t) / (t2 - t0)).add(a2.scale((t - t0) / (t2 - t0)));
    let b2 = a2.scale((t3 - t) / (t3 - t1)).add(a3.scale((t - t1) / (t3 - t1)));
    b1.scale((t2 - t) / (t2 - t1)).add(b2.scale((t - t1) / (t2 - t1)))
}

fn catmull_rom_spaced(pts: &[V3], count: usize, centripetal: bool) -> Vec<V3> {
    let fine = (count * 6).max(64);
    let mut samples = Vec::with_capacity(fine + 1);
    let mut cum = Vec::with_capacity(fine + 1);
    let mut total = 0.0f32;
    for i in 0..=fine {
        let p = catmull_rom_eval(pts, i as f32 / fine as f32, centripetal);
        if i > 0 {
            total += p.dist(samples[i - 1]);
        }
        samples.push(p);
        cum.push(total);
    }
    let mut out = Vec::with_capacity(count + 1);
    for k in 0..=count {
        let target = total * (k as f32 / count as f32);
        let mut idx = 0usize;
        while idx + 1 < cum.len() && cum[idx + 1] < target {
            idx += 1;
        }
        if idx + 1 >= cum.len() {
            out.push(*samples.last().unwrap());
        } else {
            let span = (cum[idx + 1] - cum[idx]).max(1e-6);
            let u = clamp((target - cum[idx]) / span, 0.0, 1.0);
            out.push(samples[idx].lerp(samples[idx + 1], u));
        }
    }
    out
}

// -------------------------------------------------- Procedural Mesh Builders
// Fur vertex: [px, py, pz, nx, ny, nz, rx, ry, rz, along] (10 floats = 40 bytes)
struct FurMeshData {
    verts: Vec<f32>,
    idx: Vec<u16>,
}

// Solid vertex: [px, py, pz, nx, ny, nz, r, g, b] (9 floats = 36 bytes)
struct SolidMeshData {
    verts: Vec<f32>,
    idx: Vec<u16>,
}

impl SolidMeshData {
    fn new() -> Self {
        Self { verts: Vec::new(), idx: Vec::new() }
    }

    fn append_transformed(&mut self, other: &SolidMeshData, m: &M4, color_override: Option<[f32; 3]>) {
        let base = (self.verts.len() / 9) as u16;
        let nm = m3_normal_matrix(m);
        for chunk in other.verts.chunks_exact(9) {
            let p = m4_transform_pt(m, V3::new(chunk[0], chunk[1], chunk[2]));
            let nx = nm[0] * chunk[3] + nm[3] * chunk[4] + nm[6] * chunk[5];
            let ny = nm[1] * chunk[3] + nm[4] * chunk[4] + nm[7] * chunk[5];
            let nz = nm[2] * chunk[3] + nm[5] * chunk[4] + nm[8] * chunk[5];
            let n = V3::new(nx, ny, nz).norm();
            let c = color_override.unwrap_or([chunk[6], chunk[7], chunk[8]]);
            self.verts.extend_from_slice(&[p.x, p.y, p.z, n.x, n.y, n.z, c[0], c[1], c[2]]);
        }
        for &i in &other.idx {
            self.idx.push(base + i);
        }
    }
}

fn compute_smooth_normals(pos: &[V3], idx: &[u16]) -> Vec<V3> {
    let mut acc = vec![V3::default(); pos.len()];
    for tri in idx.chunks_exact(3) {
        let a = pos[tri[0] as usize];
        let b = pos[tri[1] as usize];
        let c = pos[tri[2] as usize];
        let n = b.sub(a).cross(c.sub(a));
        acc[tri[0] as usize] = acc[tri[0] as usize].add(n);
        acc[tri[1] as usize] = acc[tri[1] as usize].add(n);
        acc[tri[2] as usize] = acc[tri[2] as usize].add(n);
    }
    acc.into_iter().map(|v| v.norm()).collect()
}

fn build_lathe_fur(profile: &[(f32, f32)], radial: usize, z_scale: f32) -> FurMeshData {
    let rings = profile.len();
    let cols = radial + 1;
    let mut pos = Vec::with_capacity(rings * cols);
    for &(r, y) in profile {
        for j in 0..=radial {
            let phi = (j as f32 / radial as f32) * TAU;
            let x = r * phi.sin();
            let z = r * phi.cos() * z_scale;
            pos.push(V3::new(x, y, z));
        }
    }
    let mut idx = Vec::with_capacity((rings - 1) * radial * 6);
    for i in 0..(rings - 1) {
        for j in 0..radial {
            let a = (i * cols + j) as u16;
            let b = ((i + 1) * cols + j) as u16;
            let c = ((i + 1) * cols + j + 1) as u16;
            let d = (i * cols + j + 1) as u16;
            idx.extend_from_slice(&[a, d, b, b, d, c]);
        }
    }
    let nrms = compute_smooth_normals(&pos, &idx);
    // Seam normal stitch (j=0 and j=radial)
    let mut nrms_fixed = nrms;
    for i in 0..rings {
        let i0 = i * cols;
        let i1 = i * cols + radial;
        let avg = nrms_fixed[i0].add(nrms_fixed[i1]).norm();
        nrms_fixed[i0] = avg;
        nrms_fixed[i1] = avg;
    }
    let mut verts = Vec::with_capacity(pos.len() * 10);
    for k in 0..pos.len() {
        let p = pos[k];
        let n = nrms_fixed[k];
        verts.extend_from_slice(&[p.x, p.y, p.z, n.x, n.y, n.z, p.x, p.y, p.z, 0.0]);
    }
    FurMeshData { verts, idx }
}

fn build_sphere_fur(radius: f32, seg_w: usize, seg_h: usize, along: f32, plush_paw: bool) -> FurMeshData {
    let cols = seg_w + 1;
    let mut pos = Vec::with_capacity((seg_h + 1) * cols);
    for iy in 0..=seg_h {
        let v = iy as f32 / seg_h as f32;
        let theta = v * PI;
        let st = theta.sin();
        let ct = theta.cos();
        for ix in 0..=seg_w {
            let u = ix as f32 / seg_w as f32;
            let phi = u * TAU;
            let mut x = -radius * phi.cos() * st;
            let mut y = radius * ct;
            let z = radius * phi.sin() * st;
            if plush_paw {
                x *= 1.0 + 0.10 * z;
                if y < 0.0 {
                    y *= 0.48;
                }
            }
            pos.push(V3::new(x, y, z));
        }
    }
    let mut idx = Vec::with_capacity(seg_w * seg_h * 6);
    for iy in 0..seg_h {
        for ix in 0..seg_w {
            let a = (iy * cols + ix) as u16;
            let b = (iy * cols + ix + 1) as u16;
            let c = ((iy + 1) * cols + ix) as u16;
            let d = ((iy + 1) * cols + ix + 1) as u16;
            if iy != 0 {
                idx.extend_from_slice(&[a, c, b]);
            }
            if iy != seg_h - 1 {
                idx.extend_from_slice(&[b, c, d]);
            }
        }
    }
    let nrms = compute_smooth_normals(&pos, &idx);
    let mut verts = Vec::with_capacity(pos.len() * 10);
    for k in 0..pos.len() {
        let p = pos[k];
        let n = nrms[k];
        verts.extend_from_slice(&[p.x, p.y, p.z, n.x, n.y, n.z, p.x, p.y, p.z, along]);
    }
    FurMeshData { verts, idx }
}

fn build_sphere_solid(radius: f32, seg_w: usize, seg_h: usize, color: [f32; 3]) -> SolidMeshData {
    let f = build_sphere_fur(radius, seg_w, seg_h, 0.0, false);
    let mut verts = Vec::with_capacity((f.verts.len() / 10) * 9);
    for c in f.verts.chunks_exact(10) {
        verts.extend_from_slice(&[c[0], c[1], c[2], c[3], c[4], c[5], color[0], color[1], color[2]]);
    }
    SolidMeshData { verts, idx: f.idx }
}

fn build_torus_solid(r_major: f32, r_tube: f32, radial: usize, tubular: usize, color: [f32; 3]) -> SolidMeshData {
    let cols = tubular + 1;
    let mut verts = Vec::with_capacity((radial + 1) * cols * 9);
    let mut idx = Vec::with_capacity(radial * tubular * 6);
    for j in 0..=radial {
        let v = (j as f32 / radial as f32) * TAU;
        let (sv, cv) = v.sin_cos();
        for i in 0..=tubular {
            let u = (i as f32 / tubular as f32) * TAU;
            let (su, cu) = u.sin_cos();
            let x = (r_major + r_tube * cv) * cu;
            let y = (r_major + r_tube * cv) * su;
            let z = r_tube * sv;
            let cx = r_major * cu;
            let cy = r_major * su;
            let n = V3::new(x - cx, y - cy, z).norm();
            verts.extend_from_slice(&[x, y, z, n.x, n.y, n.z, color[0], color[1], color[2]]);
        }
    }
    for j in 0..radial {
        for i in 0..tubular {
            let a = (j * cols + i) as u16;
            let b = ((j + 1) * cols + i) as u16;
            let c = ((j + 1) * cols + i + 1) as u16;
            let d = (j * cols + i + 1) as u16;
            idx.extend_from_slice(&[a, b, d, b, c, d]);
        }
    }
    SolidMeshData { verts, idx }
}

fn build_cylinder_solid(r_top: f32, r_bot: f32, height: f32, radial: usize, color: [f32; 3]) -> SolidMeshData {
    let mut verts = Vec::new();
    let mut idx = Vec::new();
    let half_h = height * 0.5;
    let slope = (r_bot - r_top) / height.max(1e-5);
    for i in 0..=radial {
        let a = (i as f32 / radial as f32) * TAU;
        let (sa, ca) = a.sin_cos();
        let n = V3::new(sa, slope, ca).norm();
        verts.extend_from_slice(&[r_top * sa, half_h, r_top * ca, n.x, n.y, n.z, color[0], color[1], color[2]]);
        verts.extend_from_slice(&[r_bot * sa, -half_h, r_bot * ca, n.x, n.y, n.z, color[0], color[1], color[2]]);
    }
    for i in 0..radial {
        let a = (i * 2) as u16;
        let b = a + 1;
        let c = a + 2;
        let d = a + 3;
        idx.extend_from_slice(&[a, b, c, c, b, d]);
    }
    // Top & bottom caps
    let top_c = (verts.len() / 9) as u16;
    verts.extend_from_slice(&[0.0, half_h, 0.0, 0.0, 1.0, 0.0, color[0], color[1], color[2]]);
    for i in 0..=radial {
        let a = (i as f32 / radial as f32) * TAU;
        verts.extend_from_slice(&[r_top * a.sin(), half_h, r_top * a.cos(), 0.0, 1.0, 0.0, color[0], color[1], color[2]]);
    }
    for i in 0..radial {
        idx.extend_from_slice(&[top_c, top_c + 1 + i as u16, top_c + 2 + i as u16]);
    }
    let bot_c = (verts.len() / 9) as u16;
    verts.extend_from_slice(&[0.0, -half_h, 0.0, 0.0, -1.0, 0.0, color[0], color[1], color[2]]);
    for i in 0..=radial {
        let a = (i as f32 / radial as f32) * TAU;
        verts.extend_from_slice(&[r_bot * a.sin(), -half_h, r_bot * a.cos(), 0.0, -1.0, 0.0, color[0], color[1], color[2]]);
    }
    for i in 0..radial {
        idx.extend_from_slice(&[bot_c, bot_c + 2 + i as u16, bot_c + 1 + i as u16]);
    }
    SolidMeshData { verts, idx }
}

/// Build a static TaperTube along a curve into SolidMeshData (for collar, whiskers, headset arch, arcs, mouth).
fn build_tube_solid<F, R>(segs: usize, radial: usize, point: F, radius: R, color: [f32; 3], cap_ends: bool) -> SolidMeshData
where
    F: Fn(f32) -> V3,
    R: Fn(f32) -> f32,
{
    let mut pts = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        pts.push(point(i as f32 / segs as f32));
    }
    let mut verts = Vec::with_capacity((segs + 1) * radial * 9);
    let mut idx = Vec::with_capacity(segs * radial * 6);
    let mut n_vec = V3::new(1.0, 0.0, 0.0);
    for i in 0..=segs {
        let p_prev = pts[i.saturating_sub(1)];
        let p_next = pts[(i + 1).min(segs)];
        let t_vec = p_next.sub(p_prev).norm();
        if i == 0 {
            let mut up = V3::new(0.0, 1.0, 0.0);
            if t_vec.dot(up).abs() > 0.9 {
                up = V3::new(1.0, 0.0, 0.0);
            }
            n_vec = t_vec.cross(up).norm();
        } else {
            let b_tmp = n_vec.cross(t_vec);
            n_vec = t_vec.cross(b_tmp).norm();
        }
        let b_vec = t_vec.cross(n_vec).norm();
        let u = i as f32 / segs as f32;
        let r = radius(u).max(0.0008);
        let p = pts[i];
        for j in 0..radial {
            let a = (j as f32 / radial as f32) * TAU;
            let (sa, ca) = a.sin_cos();
            let dir = n_vec.scale(ca).add(b_vec.scale(sa));
            let vp = p.add(dir.scale(r));
            verts.extend_from_slice(&[vp.x, vp.y, vp.z, dir.x, dir.y, dir.z, color[0], color[1], color[2]]);
        }
    }
    for i in 0..segs {
        for j in 0..radial {
            let a = (i * radial + j) as u16;
            let b = (i * radial + ((j + 1) % radial)) as u16;
            let c = a + radial as u16;
            let d = b + radial as u16;
            idx.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    let mut mesh = SolidMeshData { verts, idx };
    if cap_ends {
        let cap = build_sphere_solid(1.0, 8, 6, color);
        let r0 = radius(0.0).max(0.001);
        let r1 = radius(1.0).max(0.001);
        mesh.append_transformed(&cap, &m4_trs_xyz(pts[0], V3::default(), V3::new(r0, r0, r0)), None);
        mesh.append_transformed(&cap, &m4_trs_xyz(pts[segs], V3::default(), V3::new(r1, r1, r1)), None);
    }
    mesh
}

/// Build rounded 3D slab (for keyboard chassis base, bezel, plate).
fn build_rounded_slab(w: f32, d: f32, h: f32, r: f32, y_base: f32, color: [f32; 3]) -> SolidMeshData {
    let hw = w * 0.5;
    let hd = d * 0.5;
    let r = r.min(hw * 0.9).min(hd * 0.9);
    let corner_segs = 5usize;
    let corners = [
        (hw - r, hd - r, 0.0f32, PI * 0.5),
        (-hw + r, hd - r, PI * 0.5, PI),
        (-hw + r, -hd + r, PI, PI * 1.5),
        (hw - r, -hd + r, PI * 1.5, TAU),
    ];
    let mut ring = Vec::with_capacity(4 * (corner_segs + 1));
    for (cx, cz, a0, a1) in corners {
        for k in 0..=corner_segs {
            let a = mix(a0, a1, k as f32 / corner_segs as f32);
            ring.push((cx + a.cos() * r, cz + a.sin() * r));
        }
    }
    let mut verts = Vec::new();
    let mut idx = Vec::new();
    let y_top = y_base + h;

    // Top face fan
    let top_center = 0u16;
    verts.extend_from_slice(&[0.0, y_top, 0.0, 0.0, 1.0, 0.0, color[0], color[1], color[2]]);
    for &(x, z) in &ring {
        verts.extend_from_slice(&[x, y_top, z, 0.0, 1.0, 0.0, color[0], color[1], color[2]]);
    }
    let n = ring.len();
    for i in 0..n {
        let a = 1 + i as u16;
        let b = 1 + ((i + 1) % n) as u16;
        idx.extend_from_slice(&[top_center, b, a]);
    }

    // Side wall strip
    for i in 0..n {
        let (x0, z0) = ring[i];
        let (x1, z1) = ring[(i + 1) % n];
        let dx = x1 - x0;
        let dz = z1 - z0;
        let sn = V3::new(dz, 0.0, -dx).norm();
        let base = (verts.len() / 9) as u16;
        let side_c = [color[0] * 0.78, color[1] * 0.78, color[2] * 0.78];
        verts.extend_from_slice(&[x0, y_top, z0, sn.x, sn.y, sn.z, side_c[0], side_c[1], side_c[2]]);
        verts.extend_from_slice(&[x1, y_top, z1, sn.x, sn.y, sn.z, side_c[0], side_c[1], side_c[2]]);
        verts.extend_from_slice(&[x1, y_base, z1, sn.x, sn.y, sn.z, side_c[0], side_c[1], side_c[2]]);
        verts.extend_from_slice(&[x0, y_base, z0, sn.x, sn.y, sn.z, side_c[0], side_c[1], side_c[2]]);
        idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    SolidMeshData { verts, idx }
}

/// Dynamic variable-radius 3D fur tube rebuilt cleanly in place each frame (zero heap churn).
struct DynamicFurTube {
    segs: usize,
    radial: usize,
    cos_t: Vec<f32>,
    sin_t: Vec<f32>,
    pts: Vec<V3>,
    verts: Vec<f32>,
    idx: Vec<u16>,
    vbo: c_uint,
    ibo: c_uint,
}

impl DynamicFurTube {
    unsafe fn new(segs: usize, radial: usize) -> Self {
        let mut cos_t = Vec::with_capacity(radial);
        let mut sin_t = Vec::with_capacity(radial);
        for j in 0..radial {
            let a = (j as f32 / radial as f32) * TAU;
            cos_t.push(a.cos());
            sin_t.push(a.sin());
        }
        let count = (segs + 1) * radial;
        let mut verts = vec![0.0f32; count * 10];
        for i in 0..=segs {
            let along = i as f32 / segs as f32;
            for j in 0..radial {
                verts[(i * radial + j) * 10 + 9] = along;
            }
        }
        let mut idx = Vec::with_capacity(segs * radial * 6);
        for i in 0..segs {
            for j in 0..radial {
                let a = (i * radial + j) as u16;
                let b = (i * radial + ((j + 1) % radial)) as u16;
                let c = a + radial as u16;
                let d = b + radial as u16;
                idx.extend_from_slice(&[a, b, c, b, d, c]);
            }
        }
        let mut vbo = 0u32;
        let mut ibo = 0u32;
        glGenBuffers(1, &mut vbo);
        glGenBuffers(1, &mut ibo);
        glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, ibo);
        glBufferData(
            GL_ELEMENT_ARRAY_BUFFER,
            (idx.len() * 2) as isize,
            idx.as_ptr() as *const c_void,
            GL_STATIC_DRAW,
        );
        glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, 0);
        Self {
            segs,
            radial,
            cos_t,
            sin_t,
            pts: vec![V3::default(); segs + 1],
            verts,
            idx,
            vbo,
            ibo,
        }
    }

    unsafe fn update<F, R>(&mut self, point: F, radius: R)
    where
        F: Fn(f32) -> V3,
        R: Fn(f32) -> f32,
    {
        let n = self.segs;
        let m = self.radial;
        for i in 0..=n {
            self.pts[i] = point(i as f32 / n as f32);
        }
        let mut n_vec = V3::new(1.0, 0.0, 0.0);
        for i in 0..=n {
            let t_vec = self.pts[(i + 1).min(n)].sub(self.pts[i.saturating_sub(1)]).norm();
            if i == 0 {
                let mut tmp = V3::new(0.0, 1.0, 0.0);
                if t_vec.dot(tmp).abs() > 0.9 {
                    tmp = V3::new(1.0, 0.0, 0.0);
                }
                n_vec = t_vec.cross(tmp).norm();
            } else {
                let b_tmp = n_vec.cross(t_vec);
                n_vec = t_vec.cross(b_tmp).norm();
            }
            let b_vec = t_vec.cross(n_vec).norm();
            let u = i as f32 / n as f32;
            let r = radius(u).max(0.0008);
            let p = self.pts[i];
            for j in 0..m {
                let ca = self.cos_t[j];
                let sa = self.sin_t[j];
                let nx = n_vec.x * ca + b_vec.x * sa;
                let ny = n_vec.y * ca + b_vec.y * sa;
                let nz = n_vec.z * ca + b_vec.z * sa;
                let px = p.x + nx * r;
                let py = p.y + ny * r;
                let pz = p.z + nz * r;
                let k = (i * m + j) * 10;
                self.verts[k] = px;
                self.verts[k + 1] = py;
                self.verts[k + 2] = pz;
                self.verts[k + 3] = nx;
                self.verts[k + 4] = ny;
                self.verts[k + 5] = nz;
                self.verts[k + 6] = px;
                self.verts[k + 7] = py;
                self.verts[k + 8] = pz;
                self.verts[k + 9] = u;
            }
        }
        glBindBuffer(GL_ARRAY_BUFFER, self.vbo);
        glBufferData(
            GL_ARRAY_BUFFER,
            (self.verts.len() * 4) as isize,
            self.verts.as_ptr() as *const c_void,
            GL_DYNAMIC_DRAW,
        );
    }
}

struct GpuMesh {
    vbo: c_uint,
    ibo: c_uint,
    idx_count: c_int,
}

impl GpuMesh {
    unsafe fn upload_fur(m: &FurMeshData) -> Self {
        let mut vbo = 0u32;
        let mut ibo = 0u32;
        glGenBuffers(1, &mut vbo);
        glGenBuffers(1, &mut ibo);
        glBindBuffer(GL_ARRAY_BUFFER, vbo);
        glBufferData(GL_ARRAY_BUFFER, (m.verts.len() * 4) as isize, m.verts.as_ptr() as *const c_void, GL_STATIC_DRAW);
        glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, ibo);
        glBufferData(GL_ELEMENT_ARRAY_BUFFER, (m.idx.len() * 2) as isize, m.idx.as_ptr() as *const c_void, GL_STATIC_DRAW);
        glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, 0);
        Self { vbo, ibo, idx_count: m.idx.len() as c_int }
    }

    unsafe fn upload_solid(m: &SolidMeshData) -> Self {
        let mut vbo = 0u32;
        let mut ibo = 0u32;
        glGenBuffers(1, &mut vbo);
        glGenBuffers(1, &mut ibo);
        glBindBuffer(GL_ARRAY_BUFFER, vbo);
        glBufferData(GL_ARRAY_BUFFER, (m.verts.len() * 4) as isize, m.verts.as_ptr() as *const c_void, GL_STATIC_DRAW);
        glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, ibo);
        glBufferData(GL_ELEMENT_ARRAY_BUFFER, (m.idx.len() * 2) as isize, m.idx.as_ptr() as *const c_void, GL_STATIC_DRAW);
        glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, 0);
        Self { vbo, ibo, idx_count: m.idx.len() as c_int }
    }
}

// ------------------------------------------------------------------ Shaders
unsafe fn compile_shader(ty: c_uint, src: &str) -> c_uint {
    let s = glCreateShader(ty);
    let c = CString::new(src).unwrap();
    let p = c.as_ptr();
    glShaderSource(s, 1, &p, std::ptr::null());
    glCompileShader(s);
    let mut ok = 0;
    glGetShaderiv(s, GL_COMPILE_STATUS, &mut ok);
    if ok == 0 {
        let mut log = [0u8; 2048];
        glGetShaderInfoLog(s, 2048, std::ptr::null_mut(), log.as_mut_ptr() as *mut c_char);
        let msg = std::ffi::CStr::from_ptr(log.as_ptr() as *const c_char).to_string_lossy().into_owned();
        panic!("cat3d shader compile failed: {msg}\n{src}");
    }
    s
}

unsafe fn link_program(vs: &str, fs: &str) -> c_uint {
    let p = glCreateProgram();
    glAttachShader(p, compile_shader(GL_VERTEX_SHADER, vs));
    glAttachShader(p, compile_shader(GL_FRAGMENT_SHADER, fs));
    glLinkProgram(p);
    let mut ok = 0;
    glGetProgramiv(p, GL_LINK_STATUS, &mut ok);
    if ok == 0 {
        let mut log = [0u8; 2048];
        glGetProgramInfoLog(p, 2048, std::ptr::null_mut(), log.as_mut_ptr() as *mut c_char);
        let msg = std::ffi::CStr::from_ptr(log.as_ptr() as *const c_char).to_string_lossy().into_owned();
        panic!("cat3d link failed: {msg}");
    }
    p
}

fn uloc(p: c_uint, n: &str) -> i32 {
    let c = CString::new(n).unwrap();
    unsafe { glGetUniformLocation(p, c.as_ptr()) }
}

fn aloc(p: c_uint, n: &str) -> u32 {
    let c = CString::new(n).unwrap();
    unsafe { glGetAttribLocation(p, c.as_ptr()) as u32 }
}

const FUR_VS: &str = "
precision highp float;
attribute vec3 aPos;
attribute vec3 aNrm;
attribute vec3 aRest;
attribute float aAlong;
uniform mat4 uMV;
uniform mat4 uProj;
uniform mat3 uNrmMat;
uniform float uPart;
uniform vec4 uBend;
uniform vec3 uHeadRot;
varying vec3 vRest;
varying vec3 vNormal;
varying vec3 vViewDir;
varying float vAlong;

void main() {
    vRest = (uPart < 2.5) ? aRest : aPos;
    vAlong = aAlong;

    vec3 localPos = aPos;
    vec3 localNrm = aNrm;

    if (uPart < 0.5) {
        const float HEAD_CY = 1.56;
        const float BODY_H = 1.98;
        const float W_HEAD = 0.8226517;
        const float S_HEAD = 0.8588995;

        float x0 = aPos.x;
        float y0 = aPos.y;
        float z0 = aPos.z;

        float headW = smoothstep(1.14, 1.44, y0);
        float sSpine = smoothstep(0.14, 1.75, y0);
        float wTorso = pow(max(0.0, sSpine), 1.45);
        float w = mix(wTorso, W_HEAD, headW);
        float sw = smoothstep(0.18, BODY_H, y0);
        float headSinkY = HEAD_CY * (1.0 - uBend.z * S_HEAD);
        float swell = 1.0 + uBend.w * smoothstep(1.30, 0.65, y0) * smoothstep(0.0, 0.25, y0);

        vec3 pDef = vec3(x0 * swell, y0, z0 * swell);

        if (headW > 0.001) {
            float ax = uHeadRot.x * headW;
            float ay = uHeadRot.y * headW;
            float az = uHeadRot.z * headW;
            float cx = cos(ax), sx = sin(ax);
            float cy = cos(ay), sy = sin(ay);
            float cz = cos(az), sz = sin(az);
            mat3 rot = mat3(
                cy * cz + sy * sx * sz,   cx * sz,   -sy * cz + cy * sx * sz,
                -cy * sz + sy * sx * cz,  cx * cz,    sy * sz + cy * sx * cz,
                sy * cx,                 -sx,         cy * cx
            );
            vec3 rel = vec3(pDef.x, pDef.y - HEAD_CY, pDef.z);
            rel = rot * rel;
            pDef = vec3(rel.x, rel.y + HEAD_CY, rel.z);
            localNrm = rot * localNrm;
        }

        float torsoFactor = 1.0 - headW;
        if (torsoFactor > 0.001) {
            float dwApprox = 0.68 * torsoFactor;
            localNrm.y -= (uBend.x * localNrm.x + uBend.y * localNrm.z) * dwApprox;
            localNrm.y /= max(0.75, 1.0 - uBend.z * sw * torsoFactor);
        }

        float torsoY = pDef.y * (1.0 - uBend.z * sw);
        float headRigidY = pDef.y - HEAD_CY + headSinkY;
        localPos = vec3(pDef.x + uBend.x * w, mix(torsoY, headRigidY, headW), pDef.z + uBend.y * w);
    }

    vNormal = normalize(uNrmMat * localNrm);
    vec4 mv = uMV * vec4(localPos, 1.0);
    if (uPart > 3.5 && uPart < 5.5) {
        float rootK = 1.0 - smoothstep(0.0, 0.28, aAlong);
        float rootPush = 0.34 * rootK * rootK;
        mv.xyz += normalize(mv.xyz) * rootPush;
    }
    vViewDir = normalize(-mv.xyz);
    gl_Position = uProj * mv;
}
";

const FUR_FS: &str = "
precision highp float;
uniform vec3 uFur;
uniform vec3 uLight;
uniform vec3 uDark;
uniform vec3 uPatchA;
uniform vec3 uPatchB;
uniform vec3 uPoint;
uniform vec3 uInner;
uniform vec3 uPawColor;
uniform vec4 uPatA; // stripes, muzzle, bib, calico
uniform vec4 uPatB; // tuxedo, points, innerAmt, shade
uniform vec4 uPatC; // isDarkFur, partId (0=body,1=earL,2=earR,3=tail,4=armL,5=armR,6=paw), 0, 0
varying vec3 vRest;
varying vec3 vNormal;
varying vec3 vViewDir;
varying float vAlong;

float blob(vec2 p, vec2 c, vec2 r) {
    return 1.0 - smoothstep(0.92, 1.0, length((p - c) / r));
}
float blob3(vec3 p, vec3 c, float r) {
    return 1.0 - smoothstep(r * 0.92, r, length(p - c));
}
float stroke2(vec2 p, vec2 a, vec2 b, float w, float taper) {
    vec2 ab = b - a;
    float h = clamp(dot(p - a, ab) / dot(ab, ab), 0.0, 1.0);
    float r = w * mix(1.0, taper, h);
    return 1.0 - smoothstep(r * 0.84, r, length(p - a - ab * h));
}
float rings(float x, float n, float fill) {
    float f = fract(x * n);
    float d = abs(f - 0.5);
    return 1.0 - smoothstep(fill * 0.5 - 0.03, fill * 0.5, d);
}

void main() {
    float uStripes = uPatA.x;
    float uMuzzle = uPatA.y;
    float uBib = uPatA.z;
    float uCalico = uPatA.w;
    float uTuxedo = uPatB.x;
    float uPoints = uPatB.y;
    float uInnerAmt = uPatB.z;
    float uShade = uPatB.w;
    float uIsDarkFur = uPatC.x;
    float part = uPatC.y;

    vec3 col = uFur;
    vec3 p = vRest;
    float light = 0.0, dark = 0.0, inner = 0.0, point = 0.0;
    float pa = 0.0, pb = 0.0;

    if (part < 0.5) {
        // CAT_BODY
        vec3 hp = vec3(p.x / 0.62, (p.y - 1.56) / 0.44, p.z / 0.50);
        float headZone = smoothstep(1.22, 1.42, p.y);
        float torsoZone = 1.0 - smoothstep(1.18, 1.42, p.y);
        float hasHeadMark = uPoints + uMuzzle + uTuxedo + uStripes;
        if (hasHeadMark > 0.01 && hp.z > -0.10) {
            vec2 q = hp.xy;
            if (uPoints > 0.01) {
                float maskDist = length((q - vec2(0.0, 0.08)) / vec2(0.95, 0.86));
                float facePoint = (1.0 - smoothstep(0.62, 1.04, maskDist))
                    * smoothstep(-0.35, 0.05, q.y)
                    * smoothstep(-0.08, 0.25, hp.z);
                point = max(point, facePoint * headZone);
            }
            if (uMuzzle > 0.01 || uTuxedo > 0.01) {
                float m = max(
                    max(blob(q, vec2(-0.18, -0.34), vec2(0.28, 0.24)), blob(q, vec2(0.18, -0.34), vec2(0.28, 0.24))),
                    blob(q, vec2(0.0, -0.54), vec2(0.32, 0.24))
                );
                light = max(light, m * uMuzzle * headZone);
                if (uTuxedo > 0.01) {
                    float blazePeak = (1.0 - smoothstep(0.0, 0.14, abs(q.x) - max(0.0, (0.34 - q.y) * 0.72)))
                        * smoothstep(-0.75, -0.25, q.y)
                        * (1.0 - smoothstep(0.26, 0.42, q.y))
                        * smoothstep(0.12, 0.36, hp.z);
                    light = max(light, max(m, blazePeak) * uTuxedo * headZone);
                }
            }
            if (uStripes > 0.01) {
                float mk = stroke2(q, vec2(0.0, 0.36), vec2(0.0, 0.82), 0.072, 0.52);
                mk = max(mk, stroke2(vec2(abs(q.x), q.y), vec2(0.16, 0.34), vec2(0.30, 0.80), 0.062, 0.44));
                mk = max(mk, stroke2(vec2(abs(q.x), q.y), vec2(0.66, 0.04), vec2(0.96, 0.14), 0.058, 0.42));
                mk = max(mk, stroke2(vec2(abs(q.x), q.y), vec2(0.68, -0.18), vec2(0.96, -0.12), 0.052, 0.42));
                dark = max(dark, mk * uStripes * headZone * smoothstep(0.05, 0.30, hp.z));
            }
        }
        float bib = 0.0;
        if (uBib > 0.01 || uTuxedo > 0.01 || uStripes > 0.01 || uCalico > 0.01 || (uPoints > 0.5 && uTuxedo > 0.5)) {
            float ang = abs(atan(p.x, p.z));
            if (uBib > 0.01 || uTuxedo > 0.01 || uCalico > 0.01) {
                float bibW = mix(0.46, 0.74, smoothstep(0.45, 1.35, p.y));
                bib = (1.0 - smoothstep(bibW * 0.88, bibW, ang)) * (1.0 - smoothstep(1.30, 1.48, p.y));
                light = max(light, bib * max(uBib, uTuxedo));
            }
            if (uPoints > 0.5 && uTuxedo > 0.5) {
                float flank = smoothstep(0.75, 1.35, ang) * smoothstep(0.08, 0.45, p.y) * (1.0 - smoothstep(0.85, 1.25, p.y));
                point = max(point, flank * 0.62);
            }
            if (uStripes > 0.01) {
                float wave = p.y * 0.88 + 0.05 * sin(ang * 3.0);
                float reach = smoothstep(0.55, 1.05, ang);
                float band = rings(wave, 5.2, 0.36 * reach) * step(0.18, p.y) * torsoZone;
                dark = max(dark, band * uStripes);
            }
        }
        if (uCalico > 0.01) {
            pa = max(
                blob3(p, vec3(-0.38, 1.82, 0.14), 0.44),
                blob3(p, vec3(-0.54, 0.76, 0.08), 0.62) * (1.0 - bib * 0.85)
            );
            pb = max(
                blob3(p, vec3(0.44, 1.76, 0.06), 0.40),
                blob3(p, vec3(0.56, 0.72, 0.06), 0.62) * (1.0 - bib * 0.85)
            );
        }
    } else if (part < 2.5) {
        // EAR_L (1) / EAR_R (2)
        point = smoothstep(0.02, 0.15, p.y);
        float rMax = mix(0.24, 0.0, clamp((p.y + 0.05) / 0.36, 0.0, 1.0));
        inner = (1.0 - smoothstep(0.46, 0.58, abs(p.x) / max(rMax, 0.001)))
            * smoothstep(0.04, 0.08, p.y)
            * (1.0 - smoothstep(0.22, 0.25, p.y))
            * smoothstep(-0.02, 0.04, p.z);
        if (part < 1.5) { pa = 1.0; } else { pb = 1.0; }
    } else if (part < 3.5) {
        // TAIL (3)
        dark = max(dark, rings(vAlong, 5.0, 0.40) * step(0.16, vAlong) * uStripes);
        dark = max(dark, smoothstep(0.88, 0.91, vAlong) * uStripes);
        pa = rings(vAlong + 0.14, 1.0, 0.32);
        pb = 1.0 - pa;
        point = smoothstep(0.0, 0.34, vAlong);
        light = max(light, smoothstep(0.85, 0.90, vAlong) * uTuxedo * (1.0 - uPoints));
    } else if (part < 5.5) {
        // ARM_L (4) / ARM_R (5)
        dark = max(dark, rings(vAlong, 3.0, 0.34) * step(0.32, vAlong) * uStripes);
        if (part < 4.5) {
            pa = 1.0 - smoothstep(0.24, 0.48, vAlong);
        } else {
            pb = 1.0 - smoothstep(0.24, 0.48, vAlong);
        }
        if (uPoints > 0.5 && uTuxedo < 0.5) {
            point = smoothstep(0.20, 0.78, vAlong);
        } else if (uPoints > 0.5 && uTuxedo > 0.5) {
            light = smoothstep(0.18, 0.48, vAlong);
            if (part > 4.5) {
                float spotBand = 1.0 - smoothstep(0.05, 0.14, abs(vAlong - 0.62));
                float frontFace = smoothstep(-0.15, 0.45, normalize(vNormal).z);
                point = spotBand * frontFace * 0.82;
                light *= (1.0 - point);
            }
        }
    }

    if (part > 5.5) {
        col = uPawColor;
    } else {
        col = mix(col, uPatchA, pa * uCalico);
        col = mix(col, uPatchB, pb * uCalico);
        col = mix(col, uPoint, point * uPoints);
        col = mix(col, uDark, dark);
        col = mix(col, uLight, light);
        col = mix(col, uInner, inner * uInnerAmt);
    }

    // Designer-vinyl / soft matte-velvet 3D studio lighting (exact furShader3d.ts!)
    vec3 n = normalize(vNormal);
    vec3 v = normalize(vViewDir);
    float ndv = clamp(dot(n, v), 0.0, 1.0);
    float keyLit = dot(n, vec3(-0.2785, 0.7361, 0.6167));
    float fillLit = dot(n, vec3(0.7510, 0.3108, 0.5827));

    float baseAO = 1.0;
    if (part < 0.5) {
        float earJoin = smoothstep(1.66, 1.94, p.y);
        keyLit = mix(keyLit, max(keyLit, 0.56), earJoin * 0.55);
        baseAO = mix(0.84, 1.0, smoothstep(0.0, 0.24, p.y));
    } else if (part < 2.5) {
        keyLit = mix(keyLit, 0.56, 0.48);
    }

    if (uIsDarkFur > 0.5) {
        float velvetKey = pow(max(0.0, keyLit), 1.65);
        float velvetFill = max(0.0, fillLit) * 0.16;
        vec3 sheen = vec3(0.0155, 0.0170, 0.0220) * (velvetKey + velvetFill);
        vec3 rimGlow = vec3(0.026, 0.030, 0.042) * pow(1.0 - ndv, 2.5);
        col += (sheen + rimGlow) * uShade;
        col *= mix(1.0, baseAO, uShade);
    } else {
        float wrap = keyLit * 0.5 + 0.5;
        float shadeMul = mix(0.84, 1.08, smoothstep(0.12, 0.92, wrap));
        col *= mix(1.0, shadeMul * baseAO, uShade);
        col += vec3(0.036, 0.032, 0.028) * max(0.0, keyLit) * uShade * 0.45;
        col *= 1.0 - uShade * 0.14 * pow(1.0 - ndv, 2.2);
    }

    vec3 srgb = pow(max(col, vec3(0.0)), vec3(1.0 / 2.2));
    gl_FragColor = vec4(srgb, 1.0);
}
";

const EYE_VS: &str = "
precision highp float;
attribute vec3 aPos;
attribute vec2 aUV;
uniform mat4 uMV;
uniform mat4 uProj;
varying vec2 vEye;
void main() {
    vEye = aUV * 2.0 - 1.0;
    gl_Position = uProj * uMV * vec4(aPos, 1.0);
}
";

const EYE_FS: &str = "
precision highp float;
uniform float uSide;
uniform vec2 uScale;
uniform float uTilt;
uniform vec3 uEyeTop;
uniform vec3 uEyeBottom;
uniform vec3 uPupilCol;
uniform vec3 uLashCol;
uniform vec2 uPupilCenter;
uniform vec2 uPupilRad;
uniform float uCross;
uniform float uShineAmt;
uniform float uLimbalAmt;
varying vec2 vEye;

void main() {
    float ct = cos(uTilt);
    float st = sin(uTilt);
    vec2 rotEye = vec2(vEye.x * ct - vEye.y * st, vEye.x * st + vEye.y * ct);
    vec2 p = rotEye / max(uScale, vec2(0.05));

    float r = length(p);
    float aa = 0.032;
    float outerMask = 1.0 - smoothstep(1.0 - aa, 1.0 + aa, r);
    if (outerMask < 0.004) discard;

    float lidAlpha = 1.0;
    float lashMask = 0.0;
    float lidShadow = 0.0;
    if (uCross > 0.01) {
        float lidY = mix(1.18, 0.22, uCross) + uSide * p.x * 0.34 * uCross;
        float lashH = 0.105 * smoothstep(0.05, 0.32, uCross);
        float lidDist = p.y - lidY;
        if (lidDist > lashH + aa) discard;
        lidAlpha = 1.0 - smoothstep(lashH - aa, lashH + aa, lidDist);
        lashMask = smoothstep(-aa, aa, lidDist);
        lidShadow = smoothstep(-0.24, 0.0, lidDist) * 0.22 * uCross;
    }

    float ty = clamp(0.5 - p.y * 0.5, 0.0, 1.0);
    vec3 col = mix(uEyeTop, uEyeBottom, ty);
    col *= mix(1.0, 0.88, smoothstep(0.26, 0.94, p.y));
    float crescent = smoothstep(0.08, 0.85, -p.y) * (1.0 - smoothstep(0.68, 0.94, r));
    col = mix(col, min(col * 1.18 + vec3(0.04), vec3(1.0)), crescent * 0.36);
    float limbal = smoothstep(0.84, 0.98, r);
    col = mix(col, col * 0.50 + vec3(0.01), limbal * uLimbalAmt);

    vec2 pd = (p - uPupilCenter) / max(uPupilRad, vec2(0.05));
    float pr = length(pd);
    float paa = 0.048;
    float pupilMask = (1.0 - smoothstep(1.0 - paa, 1.0 + paa, pr)) * (1.0 - smoothstep(0.90, 0.96, r));
    col = mix(col, uPupilCol, pupilMask);

    col *= (1.0 - lidShadow);

    if (uShineAmt > 0.02) {
        float sAmt = clamp(uShineAmt, 0.0, 1.35);
        vec2 d1 = p - (uPupilCenter * 0.42 + vec2(-0.28, 0.32));
        float r1 = 0.205 * sAmt;
        float h1 = 1.0 - smoothstep(r1 - 0.030, r1 + 0.024, length(d1));

        vec2 d2 = p - (uPupilCenter * 0.34 + vec2(0.29, -0.30));
        float r2 = 0.10 * sAmt;
        float h2 = 1.0 - smoothstep(r2 - 0.024, r2 + 0.020, length(d2));

        float hi = clamp(max(h1, h2), 0.0, 1.0) * (1.0 - smoothstep(0.90, 0.97, r));
        col = mix(col, vec3(1.0), hi * min(1.0, uShineAmt * 1.15));
    }

    col = mix(col, uLashCol, lashMask);
    float alpha = outerMask * lidAlpha;
    if (alpha < 0.008) discard;
    vec3 srgb = pow(max(col, vec3(0.0)), vec3(1.0 / 2.2));
    gl_FragColor = vec4(srgb * alpha, alpha);
}
";

const SOLID_VS: &str = "
precision highp float;
attribute vec3 aPos;
attribute vec3 aNrm;
attribute vec3 aCol;
uniform mat4 uMV;
uniform mat4 uProj;
uniform mat3 uNrmMat;
uniform float uTowardEye;
varying vec3 vNrm;
varying vec3 vViewPos;
varying vec3 vCol;
void main() {
    vec4 mv = uMV * vec4(aPos, 1.0);
    if (uTowardEye > 0.0001) {
        mv.xyz -= normalize(mv.xyz) * uTowardEye;
    }
    vViewPos = -mv.xyz;
    vNrm = normalize(uNrmMat * aNrm);
    vCol = aCol;
    gl_Position = uProj * mv;
}
";

const SOLID_FS: &str = "
precision highp float;
uniform vec4 uTint;     // linear tint rgb + alpha
uniform vec4 uRimSpec;  // rimColor.rgb, specStrength
uniform vec2 uLitMode;  // x: 0=flat, 1=headset, 2=soft wrap; y: rimStrength
varying vec3 vNrm;
varying vec3 vViewPos;
varying vec3 vCol;
void main() {
    vec3 base = vCol * uTint.rgb;
    vec3 col = base;
    if (uLitMode.x > 0.5 && uLitMode.x < 1.5) {
        vec3 N = normalize(vNrm);
        vec3 V = normalize(vViewPos);
        vec3 L = normalize(vec3(-0.35, 0.72, 0.60));
        float ndl = dot(N, L);
        float wrap = clamp(ndl * 0.52 + 0.58, 0.22, 1.15);
        col = base * mix(0.62, 1.18, wrap);
        vec3 H = normalize(L + V);
        float spec = pow(max(dot(N, H), 0.0), 26.0) * uRimSpec.w;
        float fres = pow(1.0 - max(dot(N, V), 0.0), 2.4) * uLitMode.y;
        col += vec3(spec) + uRimSpec.rgb * fres;
    } else if (uLitMode.x >= 1.5) {
        vec3 N = normalize(vNrm);
        vec3 L = normalize(vec3(-0.30, 0.85, 0.45));
        float ndl = dot(N, L);
        float wrap = clamp(ndl * 0.40 + 0.68, 0.42, 1.12);
        col = base * wrap;
    }
    vec3 srgb = pow(max(col, vec3(0.0)), vec3(1.0 / 2.2));
    float a = uTint.a;
    gl_FragColor = vec4(srgb * a, a);
}
";

const SHADOW_VS: &str = "
precision highp float;
attribute vec3 aPos;
attribute vec2 aUV;
uniform mat4 uMV;
uniform mat4 uProj;
varying vec2 vUV;
void main() {
    vUV = aUV;
    gl_Position = uProj * uMV * vec4(aPos, 1.0);
}
";

const SHADOW_FS: &str = "
precision highp float;
uniform float uAlpha;
varying vec2 vUV;
void main() {
    float r = length((vUV - 0.5) * 2.0);
    float a = (1.0 - smoothstep(0.18, 1.0, r)) * uAlpha;
    if (a < 0.004) discard;
    gl_FragColor = vec4(0.0, 0.0, 0.0, a);
}
";

const BG_VS: &str = "
precision highp float;
attribute vec2 aPos;
varying float vY;
void main() {
    vY = aPos.y * 0.5 + 0.5;
    gl_Position = vec4(aPos, 0.999, 1.0);
}
";

const BG_FS: &str = "
precision highp float;
uniform vec3 uTop;
uniform vec3 uMid;
uniform vec3 uBot;
varying float vY;
void main() {
    vec3 col = vY > 0.45 ? mix(uMid, uTop, (vY - 0.45) / 0.55) : mix(uBot, uMid, vY / 0.45);
    gl_FragColor = vec4(col, 1.0);
}
";

// --------------------------------------------------- Animation & Rig State
#[derive(Clone, Copy)]
struct PawTrack3D {
    side: f32, // -1 left, +1 right
    pos: V3,
    from: V3,
    spring: Spring3D,
    key_idx: Option<usize>,
    t0: f32,
    dur: f32,
    down: bool,
    hold_until: f32,
    tuck_weight: f32,
}

#[derive(Clone, Copy)]
struct TailTap3D {
    key_idx: Option<usize>,
    down: bool,
    hold_until: f32,
    land_at: f32,
    reach: f32,
    hover: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IdleKind3D {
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
struct IdleAct3D {
    kind: IdleKind3D,
    t0: f32,
    dur: f32,
    side: f32,
}

#[derive(Clone, Copy)]
struct KeyState3D {
    x: f32,
    z: f32,
    sx: f32,
    sy: f32,
    sz: f32,
    accent: KeyAccent,
    depth: f32,
    glow: f32,
    hold_until: f32,
}

// --------------------------------------------------------- Main 3D Engine
pub struct KuroCat3D {
    // Shaders & uniform/attrib locations
    p_bg: c_uint,
    a_bg_pos: u32,
    u_bg_top: i32,
    u_bg_mid: i32,
    u_bg_bot: i32,

    p_shadow: c_uint,
    a_sh_pos: u32,
    a_sh_uv: u32,
    u_sh_mv: i32,
    u_sh_proj: i32,
    u_sh_alpha: i32,

    p_fur: c_uint,
    a_fur_pos: u32,
    a_fur_nrm: u32,
    a_fur_rest: u32,
    a_fur_along: u32,
    u_fur_mv: i32,
    u_fur_proj: i32,
    u_fur_nrm: i32,
    u_fur_part: i32,
    u_fur_bend: i32,
    u_fur_hrot: i32,
    u_fur_col: [i32; 8],
    u_fur_pata: i32,
    u_fur_patb: i32,
    u_fur_patc: i32,

    p_eye: c_uint,
    a_eye_pos: u32,
    a_eye_uv: u32,
    u_eye_mv: i32,
    u_eye_proj: i32,
    u_eye_side: i32,
    u_eye_scale: i32,
    u_eye_tilt: i32,
    u_eye_top: i32,
    u_eye_bot: i32,
    u_eye_pupil: i32,
    u_eye_lash: i32,
    u_eye_pcenter: i32,
    u_eye_prad: i32,
    u_eye_cross: i32,
    u_eye_shine: i32,
    u_eye_limbal: i32,

    p_solid: c_uint,
    a_sol_pos: u32,
    a_sol_nrm: u32,
    a_sol_col: u32,
    u_sol_mv: i32,
    u_sol_proj: i32,
    u_sol_nrm: i32,
    u_sol_toward: i32,
    u_sol_tint: i32,
    u_sol_rimspec: i32,
    u_sol_litmode: i32,

    // Static GPU meshes
    vbo_bg: c_uint,
    vbo_shadow: c_uint,
    ibo_shadow: c_uint,

    m_body: GpuMesh,
    m_ear: GpuMesh,
    m_paw: GpuMesh,
    m_cap_start: GpuMesh,
    m_cap_end: GpuMesh,
    m_eye_l: GpuMesh,
    m_eye_r: GpuMesh,
    m_closed_l: GpuMesh,
    m_closed_r: GpuMesh,
    m_squint_l: GpuMesh,
    m_squint_r: GpuMesh,
    m_happy_l: GpuMesh,
    m_happy_r: GpuMesh,
    m_whiskers: GpuMesh,
    m_nose: GpuMesh,
    m_mouth: GpuMesh,
    m_yawn_outer: GpuMesh,
    m_yawn_tongue: GpuMesh,
    m_collar_band: GpuMesh,
    m_bell_ball: GpuMesh,
    m_bell_dark: GpuMesh,
    m_bell_glint: GpuMesh,

    // Gaming headset static merged meshes
    m_hs_shell: GpuMesh,
    m_hs_pad: GpuMesh,
    m_hs_metal: GpuMesh,
    m_hs_led: GpuMesh,
    m_hs_mic_led: GpuMesh,

    // 3D mechanical keyboard meshes
    m_kb_chassis: GpuMesh,
    vbo_keys: c_uint,
    keys_verts: Vec<f32>,
    keys_state: Vec<KeyState3D>,
    board_mat: M4,
    board_h: f32,
    cap_h: f32,
    board_w: f32,
    board_d: f32,

    // Dynamic articulated tubes
    tail_tube: DynamicFurTube,
    arm_l_tube: DynamicFurTube,
    arm_r_tube: DynamicFurTube,
    tail_pts: [V3; 6],

    // Profile lookup for collar/surfaceZ
    outline_pts: Vec<(f32, f32)>,
    collar_r: f32,

    // Appearance & config
    pub skin: CatSkin,
    pub collar_enabled: bool,
    headset_on: bool,
    orbit_az_target: f32,
    orbit_el_target: f32,

    // 240Hz Springs
    s_shift: Spring1D,
    s_hunch: Spring1D,
    s_squash: Spring1D,
    s_yaw: Spring1D,
    s_pitch: Spring1D,
    s_roll: Spring1D,
    s_gaze_x: Spring1D,
    s_gaze_y: Spring1D,
    s_ears: Spring1D,
    s_cross: Spring1D,
    s_desk_hop: Spring1D,
    s_headset: Spring1D,
    s_orbit_az: Spring1D,
    s_orbit_el: Spring1D,

    // Live animation state
    elapsed: f32,
    rng: Rng,
    bend_x: f32,
    bend_z: f32,
    bend_squash: f32,
    bend_swell: f32,
    head_pitch: f32,
    head_yaw: f32,
    head_roll: f32,

    paw_l: PawTrack3D,
    paw_r: PawTrack3D,
    tail_tap: TailTap3D,
    last_space_left: bool,

    strokes: Vec<f32>,
    wpm_keys: Vec<f32>,
    excite: f32,
    last_key_at: f32,
    annoy: f32,
    last_poke_at: f32,
    is_cross: bool,
    cross_since: f32,
    cross_huff_dir: f32,
    tail_phase: f32,
    thump_phase: f32,
    thump_lift: f32,
    thump_lash: f32,

    asleep: bool,
    sleep_amt: f32,
    wake_at: f32,
    next_blink: f32,
    idle_act: Option<IdleAct3D>,
    next_idle_act: f32,
    doze_lid: f32,
    doze_nod: f32,
    doze_jolt_fired: bool,
    yawn_amt: f32,
    stretch_amt: f32,
    groom_amt: f32,
    groom_ear_l: f32,
    groom_ear_r: f32,
    yawn_done_idle: bool,
    doze_done_idle: bool,
}

const TAIL_REST: [V3; 6] = [
    V3::new(0.56, 0.24, -0.14),
    V3::new(0.84, 0.16, -0.18),
    V3::new(1.10, 0.24, -0.20),
    V3::new(1.26, 0.42, -0.18),
    V3::new(1.36, 0.56, -0.16),
    V3::new(1.48, 0.62, -0.14),
];
const TAIL_SLEEP: [V3; 6] = [
    V3::new(0.56, 0.12, -0.14),
    V3::new(0.96, 0.10, 0.02),
    V3::new(1.14, 0.10, 0.30),
    V3::new(1.04, 0.10, 0.58),
    V3::new(0.82, 0.10, 0.72),
    V3::new(0.56, 0.10, 0.76),
];
const TAIL_THUMP: [V3; 6] = [
    V3::new(0.56, 0.24, -0.14),
    V3::new(0.84, 0.12, -0.12),
    V3::new(1.08, 0.06, -0.02),
    V3::new(1.26, 0.05, 0.10),
    V3::new(1.42, 0.05, 0.18),
    V3::new(1.56, 0.06, 0.22),
];
const TAIL_STRETCH: [V3; 6] = [
    V3::new(0.54, 0.28, -0.16),
    V3::new(0.76, 0.56, -0.24),
    V3::new(0.92, 0.92, -0.28),
    V3::new(0.98, 1.24, -0.26),
    V3::new(0.90, 1.46, -0.20),
    V3::new(0.76, 1.54, -0.14),
];

impl KuroCat3D {
    pub unsafe fn new() -> Self {
        let p_bg = link_program(BG_VS, BG_FS);
        let p_shadow = link_program(SHADOW_VS, SHADOW_FS);
        let p_fur = link_program(FUR_VS, FUR_FS);
        let p_eye = link_program(EYE_VS, EYE_FS);
        let p_solid = link_program(SOLID_VS, SOLID_FS);

        // Fullscreen backdrop VBO
        let bg_v: [f32; 12] = [-1.0, -1.0, 1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, 1.0];
        let mut vbo_bg = 0u32;
        glGenBuffers(1, &mut vbo_bg);
        glBindBuffer(GL_ARRAY_BUFFER, vbo_bg);
        glBufferData(GL_ARRAY_BUFFER, (bg_v.len() * 4) as isize, bg_v.as_ptr() as *const c_void, GL_STATIC_DRAW);

        // Unit ground shadow quad (XZ plane, y=0)
        let sh_v: [f32; 20] = [
            -0.5, 0.0, -0.5, 0.0, 0.0,
             0.5, 0.0, -0.5, 1.0, 0.0,
             0.5, 0.0,  0.5, 1.0, 1.0,
            -0.5, 0.0,  0.5, 0.0, 1.0,
        ];
        let sh_i: [u16; 6] = [0, 2, 1, 0, 3, 2];
        let mut vbo_shadow = 0u32;
        let mut ibo_shadow = 0u32;
        glGenBuffers(1, &mut vbo_shadow);
        glGenBuffers(1, &mut ibo_shadow);
        glBindBuffer(GL_ARRAY_BUFFER, vbo_shadow);
        glBufferData(GL_ARRAY_BUFFER, (sh_v.len() * 4) as isize, sh_v.as_ptr() as *const c_void, GL_STATIC_DRAW);
        glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, ibo_shadow);
        glBufferData(GL_ELEMENT_ARRAY_BUFFER, (sh_i.len() * 2) as isize, sh_i.as_ptr() as *const c_void, GL_STATIC_DRAW);
        glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, 0);

        // 1) Exact KuroCat BODY_SLICES 3D Lathe profile (catEngine3d.ts lines 1021-1040)
        let body_ctrl = [
            V3::new(0.0, 0.0, 0.0),
            V3::new(0.46, 0.006, 0.0),
            V3::new(0.60, 0.06, 0.0),
            V3::new(0.74, 0.19, 0.0),
            V3::new(0.80, 0.43, 0.0),
            V3::new(0.76, 0.67, 0.0),
            V3::new(0.68, 0.91, 0.0),
            V3::new(0.60, 1.12, 0.0),
            V3::new(0.57, 1.32, 0.0),
            V3::new(0.65, 1.50, 0.0),
            V3::new(0.61, 1.69, 0.0),
            V3::new(0.52, 1.87, 0.0),
            V3::new(0.34, 1.948, 0.0),
            V3::new(0.0, BODY_H, 0.0),
        ];
        let outline_v3 = catmull_rom_spaced(&body_ctrl, 160, true);
        let outline_pts: Vec<(f32, f32)> = outline_v3.iter().map(|p| (p.x.max(0.0), p.y)).collect();
        let prof_v3 = catmull_rom_spaced(&body_ctrl, 38, true);
        let mut prof_2d: Vec<(f32, f32)> = prof_v3.iter().map(|p| (p.x.max(0.0), p.y)).collect();
        prof_2d[0].0 = 0.0;
        let last_i = prof_2d.len() - 1;
        prof_2d[last_i].0 = 0.0;

        let body_data = build_lathe_fur(&prof_2d, 44, Z_SCALE);
        let m_body = GpuMesh::upload_fur(&body_data);

        let radius_at_y = |y: f32| -> f32 {
            let cy = clamp(y, 0.0, BODY_H);
            for i in 0..outline_pts.len() - 1 {
                let a = outline_pts[i];
                let b = outline_pts[i + 1];
                if (cy >= a.1 && cy <= b.1) || (cy <= a.1 && cy >= b.1) {
                    let span = b.1 - a.1;
                    let t = if span.abs() > 1e-6 { clamp((cy - a.1) / span, 0.0, 1.0) } else { 0.0 };
                    return mix(a.0, b.0, t);
                }
            }
            outline_pts.last().unwrap().0
        };
        let surface_z = |x: f32, y_head: f32| -> f32 {
            let r = radius_at_y(HEAD_CY + y_head).max(0.05);
            let ux = clamp(x / r, -0.985, 0.985);
            r * Z_SCALE * (1.0 - ux * ux).max(0.0).sqrt()
        };

        // 2) Compact rounded KuroCat 3D ears (catEngine3d.ts lines 1807-1823)
        let ear_ctrl = [
            V3::new(0.0, -0.05, 0.0),
            V3::new(0.23, -0.05, 0.0),
            V3::new(0.21, 0.03, 0.0),
            V3::new(0.18, 0.12, 0.0),
            V3::new(0.135, 0.21, 0.0),
            V3::new(0.082, 0.28, 0.0),
            V3::new(0.036, 0.322, 0.0),
            V3::new(0.012, 0.336, 0.0),
            V3::new(0.0, 0.340, 0.0),
        ];
        let ear_prof: Vec<(f32, f32)> = catmull_rom_spaced(&ear_ctrl, 16, false)
            .iter()
            .map(|p| (p.x.max(0.0), p.y))
            .collect();
        let ear_data = build_lathe_fur(&ear_prof, 22, 1.0);
        let m_ear = GpuMesh::upload_fur(&ear_data);

        // 3) Plush paw & limb end caps
        let m_paw = GpuMesh::upload_fur(&build_sphere_fur(1.0, 16, 10, 0.0, true));
        let m_cap_start = GpuMesh::upload_fur(&build_sphere_fur(1.0, 10, 8, 0.0, false));
        let m_cap_end = GpuMesh::upload_fur(&build_sphere_fur(1.0, 10, 8, 1.0, false));

        // 4) Curved surface-conforming eye patches + closed/squint/happy arcs
        let make_eye_patch = |cx: f32, cy: f32, rx: f32, ry: f32, z_off: f32| -> GpuMesh {
            let segs = 12usize;
            let cols = segs + 1;
            let mut verts = Vec::with_capacity(cols * cols * 5);
            let mut idx = Vec::with_capacity(segs * segs * 6);
            for iy in 0..=segs {
                let v = iy as f32 / segs as f32;
                let y = cy + (v * 2.0 - 1.0) * ry;
                for ix in 0..=segs {
                    let u = ix as f32 / segs as f32;
                    let x = cx + (u * 2.0 - 1.0) * rx;
                    let z = surface_z(x, y) + z_off;
                    verts.extend_from_slice(&[x, y, z, u, v]);
                }
            }
            for iy in 0..segs {
                for ix in 0..segs {
                    let a = (iy * cols + ix) as u16;
                    let b = a + 1;
                    let c = ((iy + 1) * cols + ix) as u16;
                    let d = c + 1;
                    idx.extend_from_slice(&[a, b, d, a, d, c]);
                }
            }
            let mut vbo = 0u32;
            let mut ibo = 0u32;
            glGenBuffers(1, &mut vbo);
            glGenBuffers(1, &mut ibo);
            glBindBuffer(GL_ARRAY_BUFFER, vbo);
            glBufferData(GL_ARRAY_BUFFER, (verts.len() * 4) as isize, verts.as_ptr() as *const c_void, GL_STATIC_DRAW);
            glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, ibo);
            glBufferData(GL_ELEMENT_ARRAY_BUFFER, (idx.len() * 2) as isize, idx.as_ptr() as *const c_void, GL_STATIC_DRAW);
            glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, 0);
            GpuMesh { vbo, ibo, idx_count: idx.len() as c_int }
        };

        let m_eye_l = make_eye_patch(-0.232, 0.105, EYE_MAX_RX, EYE_MAX_RY, 0.024);
        let m_eye_r = make_eye_patch(0.232, 0.105, EYE_MAX_RX, EYE_MAX_RY, 0.024);

        let white = [1.0, 1.0, 1.0];
        let make_arc = |s: f32, kind: u8| -> GpuMesh {
            let lx = s * 0.232;
            let ly = 0.105;
            let mesh = build_tube_solid(
                14,
                6,
                |t| {
                    let x = lx + mix(-0.132, 0.132, t);
                    let y = match kind {
                        0 => ly - 0.042 * (t * PI).sin(),                                       // closed sleep U
                        1 => ly - 0.012 * (t * PI).sin() - s * (t - 0.5) * 0.016,               // lazy squint
                        _ => ly - 0.014 + 0.050 * (t * PI).sin(),                               // happy upturned
                    };
                    V3::new(x, y, surface_z(x, y) + 0.028)
                },
                |t| 0.012 + 0.005 * (t * PI).sin(),
                white,
                true,
            );
            GpuMesh::upload_solid(&mesh)
        };
        let m_closed_l = make_arc(-1.0, 0);
        let m_closed_r = make_arc(1.0, 0);
        let m_squint_l = make_arc(-1.0, 1);
        let m_squint_r = make_arc(1.0, 1);
        let m_happy_l = make_arc(-1.0, 2);
        let m_happy_r = make_arc(1.0, 2);

        // 5) Whiskers (6 curved tubes merged into 1 draw call)
        let mut whisk = SolidMeshData::new();
        for s in [-1.0f32, 1.0] {
            for i in 0..3 {
                let fi = i as f32;
                let y0 = -0.085 - fi * 0.048;
                let x0 = s * 0.38;
                let z0 = surface_z(x0, y0) + 0.012;
                let a = V3::new(x0, y0, z0);
                let c = V3::new(s * 0.48, y0 - (0.008 + fi * 0.006), z0 - 0.03);
                let b = V3::new(s * 0.58, y0 - (0.022 + fi * 0.016), z0 - 0.09);
                let tmesh = build_tube_solid(
                    7,
                    4,
                    |t| {
                        let u = 1.0 - t;
                        V3::new(
                            u * u * a.x + 2.0 * u * t * c.x + t * t * b.x,
                            u * u * a.y + 2.0 * u * t * c.y + t * t * b.y,
                            u * u * a.z + 2.0 * u * t * c.z + t * t * b.z,
                        )
                    },
                    |t| 0.0044 * (1.0 - 0.35 * t),
                    white,
                    false,
                );
                whisk.append_transformed(&tmesh, &m4_id(), None);
            }
        }
        let m_whiskers = GpuMesh::upload_solid(&whisk);

        // 6) Nose, 'w' mouth, and yawn mouth + tongue
        let ny = -0.042f32;
        let nz = surface_z(0.0, ny) + 0.025;
        let nose_mesh = SolidMeshData {
            verts: vec![
                -0.040, ny + 0.011, nz, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0,
                 0.040, ny + 0.011, nz, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0,
                 0.000, ny - 0.026, nz, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0,
                 0.000, ny + 0.022, nz, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0,
            ],
            idx: vec![0, 2, 1, 0, 1, 3],
        };
        let m_nose = GpuMesh::upload_solid(&nose_mesh);

        let mouth_mesh = build_tube_solid(
            20,
            4,
            |t| {
                let half_w = 0.064;
                let x = mix(-half_w, half_w, t);
                let y = ny - 0.032 - 0.020 * ((x.abs() / half_w) * PI).sin();
                V3::new(x, y, surface_z(x, y) + 0.025)
            },
            |_| 0.0052,
            white,
            true,
        );
        let m_mouth = GpuMesh::upload_solid(&mouth_mesh);

        let make_oval_disc = |rx: f32, ry: f32, oy: f32, oz: f32, col: [f32; 3]| -> GpuMesh {
            let seg = 16usize;
            let mut verts = Vec::with_capacity((seg + 2) * 9);
            let mut idx = Vec::with_capacity(seg * 3);
            verts.extend_from_slice(&[0.0, oy, oz, 0.0, 0.0, 1.0, col[0], col[1], col[2]]);
            for i in 0..=seg {
                let a = (i as f32 / seg as f32) * TAU;
                verts.extend_from_slice(&[a.cos() * rx, oy + a.sin() * ry, oz, 0.0, 0.0, 1.0, col[0], col[1], col[2]]);
            }
            for i in 0..seg {
                idx.extend_from_slice(&[0, 1 + i as u16, 2 + i as u16]);
            }
            GpuMesh::upload_solid(&SolidMeshData { verts, idx })
        };
        let m_yawn_outer = make_oval_disc(0.068, 0.056, -0.050, 0.0, hex_to_linear(0x6d2c3e));
        let m_yawn_tongue = make_oval_disc(0.044, 0.026, -0.072, 0.005, hex_to_linear(0xff9bb3));

        // 7) 3D Red Collar + Swinging Golden Bell (catEngine3d.ts lines 1077-1127)
        let collar_r = radius_at_y(COLLAR_Y);
        let collar_mesh = build_tube_solid(
            30,
            8,
            |t| {
                let a = mix(-1.38, 1.38, t);
                V3::new(
                    a.sin() * (collar_r + 0.012),
                    0.012 * (1.0 - a.cos()),
                    a.cos() * (collar_r + 0.012) * Z_SCALE,
                )
            },
            |t| 0.034 * (0.28 + 0.72 * smoothstep(0.0, 0.22, t.min(1.0 - t))),
            hex_to_linear(0xd9483b),
            true,
        );
        let m_collar_band = GpuMesh::upload_solid(&collar_mesh);

        let rb = 0.068f32;
        let m_bell_ball = GpuMesh::upload_solid(&build_sphere_solid(rb, 14, 10, hex_to_linear(0xedb938)));
        let mut bell_dark = SolidMeshData::new();
        let loop_t = build_torus_solid(0.019, 0.006, 6, 12, hex_to_linear(0x1d1d1b));
        bell_dark.append_transformed(&loop_t, &m4_translate(0.0, rb + 0.009, 0.0), None);
        // Slit across front bottom of bell
        let slit_z = (rb * rb - 0.02 * 0.02).sqrt() + 0.004;
        let dc = hex_to_linear(0x1d1d1b);
        let slit_m = SolidMeshData {
            verts: vec![
                -0.036, -0.026, slit_z, 0.0, 0.0, 1.0, dc[0], dc[1], dc[2],
                 0.036, -0.026, slit_z, 0.0, 0.0, 1.0, dc[0], dc[1], dc[2],
                 0.036, -0.014, slit_z, 0.0, 0.0, 1.0, dc[0], dc[1], dc[2],
                -0.036, -0.014, slit_z, 0.0, 0.0, 1.0, dc[0], dc[1], dc[2],
            ],
            idx: vec![0, 1, 2, 0, 2, 3],
        };
        bell_dark.append_transformed(&slit_m, &m4_id(), None);
        let m_bell_dark = GpuMesh::upload_solid(&bell_dark);
        let glint_z = (rb * rb - 0.02 * 0.02 - 0.022 * 0.022).sqrt() + 0.004;
        let m_bell_glint = make_oval_disc(0.016, 0.016, 0.022, glint_z, hex_to_linear(0xfff6d8));

        // 8) Sculpted 3D Gaming Headset (exact buildGamingHeadset() from catEngine3d.ts lines 1402-1565!)
        let (m_hs_shell, m_hs_pad, m_hs_metal, m_hs_led, m_hs_mic_led) = Self::build_headset_meshes();

        // 9) 3D Mechanical Keyboard (exact 65% layout from keyboard3d.ts!)
        let u_unit = 0.150f32;
        let cap_u = u_unit * 0.87;
        let board_w = KB_TOTAL_UNITS * u_unit + 0.14;
        let board_d = KB_TOTAL_ROWS * u_unit + 0.14;
        let board_h = 0.112f32;
        let cap_h = 0.056f32;
        let board_mat = m4_trs_xyz(V3::new(0.24, 0.015, 1.08), V3::new(0.06, -0.042, 0.0), V3::new(1.0, 1.0, 1.0));

        let mut chassis = SolidMeshData::new();
        chassis.append_transformed(&build_rounded_slab(board_w, board_d, board_h, 0.068, 0.0, hex_to_linear(0x202229)), &m4_id(), None);
        chassis.append_transformed(&build_rounded_slab(board_w - 0.014, board_d - 0.014, 0.014, 0.060, board_h - 0.008, hex_to_linear(0x2c2f38)), &m4_id(), None);
        chassis.append_transformed(&build_rounded_slab(board_w - 0.062, board_d - 0.062, 0.008, 0.044, board_h + 0.004, hex_to_linear(0x181a20)), &m4_id(), None);
        let m_kb_chassis = GpuMesh::upload_solid(&chassis);

        let mut keys_state = Vec::with_capacity(KEYS_65.len());
        for spec in KEYS_65 {
            let u_center = spec.u_start + spec.u_width * 0.5;
            let r_center = spec.row as f32 + 0.5;
            let screen_u = KB_TOTAL_UNITS - u_center;
            let screen_r = KB_TOTAL_ROWS - r_center;
            let x = (screen_u - KB_TOTAL_UNITS * 0.5) * u_unit;
            let z = (screen_r - KB_TOTAL_ROWS * 0.5) * u_unit;
            let sx = (spec.u_width * u_unit - (u_unit - cap_u)).max(0.06);
            let sz = (u_unit - (u_unit - cap_u)).max(0.06);
            keys_state.push(KeyState3D {
                x,
                z,
                sx,
                sy: cap_h,
                sz,
                accent: spec.accent,
                depth: 0.0,
                glow: 0.0,
                hold_until: -10.0,
            });
        }
        let mut vbo_keys = 0u32;
        glGenBuffers(1, &mut vbo_keys);
        // 10 triangles * 3 verts * 9 floats per keycap = 270 floats per key
        let keys_verts = Vec::with_capacity(KEYS_65.len() * 270);

        // 10) Dynamic articulated fur tubes (tail + left/right arms)
        let tail_tube = DynamicFurTube::new(20, 10);
        let arm_l_tube = DynamicFurTube::new(14, 10);
        let arm_r_tube = DynamicFurTube::new(14, 10);

        let mk_paw = |side: f32| PawTrack3D {
            side,
            pos: V3::new(side * 0.28, 0.34, 0.62),
            from: V3::new(side * 0.28, 0.34, 0.62),
            spring: Spring3D::new(V3::new(side * 0.28, 0.34, 0.62), 3.6, 0.78),
            key_idx: None,
            t0: -100.0,
            dur: 0.08,
            down: false,
            hold_until: -10.0,
            tuck_weight: 1.0,
        };

        Self {
            p_bg,
            a_bg_pos: aloc(p_bg, "aPos"),
            u_bg_top: uloc(p_bg, "uTop"),
            u_bg_mid: uloc(p_bg, "uMid"),
            u_bg_bot: uloc(p_bg, "uBot"),

            p_shadow,
            a_sh_pos: aloc(p_shadow, "aPos"),
            a_sh_uv: aloc(p_shadow, "aUV"),
            u_sh_mv: uloc(p_shadow, "uMV"),
            u_sh_proj: uloc(p_shadow, "uProj"),
            u_sh_alpha: uloc(p_shadow, "uAlpha"),

            p_fur,
            a_fur_pos: aloc(p_fur, "aPos"),
            a_fur_nrm: aloc(p_fur, "aNrm"),
            a_fur_rest: aloc(p_fur, "aRest"),
            a_fur_along: aloc(p_fur, "aAlong"),
            u_fur_mv: uloc(p_fur, "uMV"),
            u_fur_proj: uloc(p_fur, "uProj"),
            u_fur_nrm: uloc(p_fur, "uNrmMat"),
            u_fur_part: uloc(p_fur, "uPart"),
            u_fur_bend: uloc(p_fur, "uBend"),
            u_fur_hrot: uloc(p_fur, "uHeadRot"),
            u_fur_col: [
                uloc(p_fur, "uFur"),
                uloc(p_fur, "uLight"),
                uloc(p_fur, "uDark"),
                uloc(p_fur, "uPatchA"),
                uloc(p_fur, "uPatchB"),
                uloc(p_fur, "uPoint"),
                uloc(p_fur, "uInner"),
                uloc(p_fur, "uPawColor"),
            ],
            u_fur_pata: uloc(p_fur, "uPatA"),
            u_fur_patb: uloc(p_fur, "uPatB"),
            u_fur_patc: uloc(p_fur, "uPatC"),

            p_eye,
            a_eye_pos: aloc(p_eye, "aPos"),
            a_eye_uv: aloc(p_eye, "aUV"),
            u_eye_mv: uloc(p_eye, "uMV"),
            u_eye_proj: uloc(p_eye, "uProj"),
            u_eye_side: uloc(p_eye, "uSide"),
            u_eye_scale: uloc(p_eye, "uScale"),
            u_eye_tilt: uloc(p_eye, "uTilt"),
            u_eye_top: uloc(p_eye, "uEyeTop"),
            u_eye_bot: uloc(p_eye, "uEyeBottom"),
            u_eye_pupil: uloc(p_eye, "uPupilCol"),
            u_eye_lash: uloc(p_eye, "uLashCol"),
            u_eye_pcenter: uloc(p_eye, "uPupilCenter"),
            u_eye_prad: uloc(p_eye, "uPupilRad"),
            u_eye_cross: uloc(p_eye, "uCross"),
            u_eye_shine: uloc(p_eye, "uShineAmt"),
            u_eye_limbal: uloc(p_eye, "uLimbalAmt"),

            p_solid,
            a_sol_pos: aloc(p_solid, "aPos"),
            a_sol_nrm: aloc(p_solid, "aNrm"),
            a_sol_col: aloc(p_solid, "aCol"),
            u_sol_mv: uloc(p_solid, "uMV"),
            u_sol_proj: uloc(p_solid, "uProj"),
            u_sol_nrm: uloc(p_solid, "uNrmMat"),
            u_sol_toward: uloc(p_solid, "uTowardEye"),
            u_sol_tint: uloc(p_solid, "uTint"),
            u_sol_rimspec: uloc(p_solid, "uRimSpec"),
            u_sol_litmode: uloc(p_solid, "uLitMode"),

            vbo_bg,
            vbo_shadow,
            ibo_shadow,
            m_body,
            m_ear,
            m_paw,
            m_cap_start,
            m_cap_end,
            m_eye_l,
            m_eye_r,
            m_closed_l,
            m_closed_r,
            m_squint_l,
            m_squint_r,
            m_happy_l,
            m_happy_r,
            m_whiskers,
            m_nose,
            m_mouth,
            m_yawn_outer,
            m_yawn_tongue,
            m_collar_band,
            m_bell_ball,
            m_bell_dark,
            m_bell_glint,
            m_hs_shell,
            m_hs_pad,
            m_hs_metal,
            m_hs_led,
            m_hs_mic_led,
            m_kb_chassis,
            vbo_keys,
            keys_verts,
            keys_state,
            board_mat,
            board_h,
            cap_h,
            board_w,
            board_d,
            tail_tube,
            arm_l_tube,
            arm_r_tube,
            tail_pts: TAIL_REST,
            outline_pts,
            collar_r,

            skin: CatSkin::Black,
            collar_enabled: true,
            headset_on: false,
            orbit_az_target: 0.0,
            orbit_el_target: 24.5,

            s_shift: Spring1D::new(0.0, 1.85, 0.72),
            s_hunch: Spring1D::new(0.0, 1.75, 0.78),
            s_squash: Spring1D::new(0.0, 2.3, 0.54),
            s_yaw: Spring1D::new(0.0, 2.8, 0.72),
            s_pitch: Spring1D::new(-0.04, 2.6, 0.70),
            s_roll: Spring1D::new(0.0, 2.4, 0.62),
            s_gaze_x: Spring1D::new(0.0, 9.2, 0.94),
            s_gaze_y: Spring1D::new(0.0, 9.2, 0.94),
            s_ears: Spring1D::new(0.0, 5.2, 0.36),
            s_cross: Spring1D::new(0.0, 1.8, 0.88),
            s_desk_hop: Spring1D::new(0.0, 9.2, 0.34),
            s_headset: Spring1D::new(0.0, 5.4, 0.70),
            s_orbit_az: Spring1D::new(0.0, 4.2, 0.86),
            s_orbit_el: Spring1D::new(24.5, 4.2, 0.86),

            elapsed: 0.0,
            rng: Rng::new(0x3d_c0de),
            bend_x: 0.0,
            bend_z: 0.0,
            bend_squash: 0.0,
            bend_swell: 0.0,
            head_pitch: -0.04,
            head_yaw: 0.0,
            head_roll: 0.0,

            paw_l: mk_paw(-1.0),
            paw_r: mk_paw(1.0),
            tail_tap: TailTap3D {
                key_idx: None,
                down: false,
                hold_until: -10.0,
                land_at: -100.0,
                reach: 0.0,
                hover: 0.12,
            },
            last_space_left: false,

            strokes: Vec::with_capacity(32),
            wpm_keys: Vec::with_capacity(64),
            excite: 0.0,
            last_key_at: -10.0,
            annoy: 0.0,
            last_poke_at: -10.0,
            is_cross: false,
            cross_since: -10.0,
            cross_huff_dir: -1.0,
            tail_phase: 0.0,
            thump_phase: 0.0,
            thump_lift: 0.0,
            thump_lash: 0.0,

            asleep: false,
            sleep_amt: 0.0,
            wake_at: -10.0,
            next_blink: 2.8,
            idle_act: None,
            next_idle_act: 4.5,
            doze_lid: 0.0,
            doze_nod: 0.0,
            doze_jolt_fired: false,
            yawn_amt: 0.0,
            stretch_amt: 0.0,
            groom_amt: 0.0,
            groom_ear_l: 0.0,
            groom_ear_r: 0.0,
            yawn_done_idle: false,
            doze_done_idle: false,
        }
    }

    unsafe fn build_headset_meshes() -> (GpuMesh, GpuMesh, GpuMesh, GpuMesh, GpuMesh) {
        let mut shell = SolidMeshData::new();
        let mut pad = SolidMeshData::new();
        let mut metal = SolidMeshData::new();
        let mut led = SolidMeshData::new();
        let white = [1.0, 1.0, 1.0];

        let arch_ctrl = [
            V3::new(-0.675, 0.09, -0.015),
            V3::new(-0.635, 0.33, -0.068),
            V3::new(-0.36, 0.495, -0.106),
            V3::new(0.0, 0.535, -0.114),
            V3::new(0.36, 0.495, -0.106),
            V3::new(0.635, 0.33, -0.068),
            V3::new(0.675, 0.09, -0.015),
        ];
        // Main headband arch curving behind ears
        let band = build_tube_solid(
            24,
            8,
            |u| {
                let mut p = catmull_rom_eval(&arch_ctrl, u, true);
                let crown_w = smoothstep(0.18, 0.52, p.y);
                p.z -= crown_w * 0.012;
                p
            },
            |_| 0.046,
            white,
            false,
        );
        shell.append_transformed(&band, &m4_id(), None);

        // Inner plush cushion pad under crown
        let inner_pad = build_tube_solid(
            14,
            7,
            |u| {
                let p = catmull_rom_eval(&arch_ctrl, mix(0.24, 0.76, u), true);
                V3::new(p.x * 0.96, p.y - 0.036, p.z + 0.012)
            },
            |_| 0.032,
            white,
            true,
        );
        pad.append_transformed(&inner_pad, &m4_id(), None);

        // Brushed-titanium slider brackets
        for s in [-1.0f32, 1.0] {
            let u0 = if s < 0.0 { 0.02 } else { 0.98 };
            let u1 = if s < 0.0 { 0.16 } else { 0.84 };
            let slider = build_tube_solid(
                6,
                7,
                |u| catmull_rom_eval(&arch_ctrl, mix(u0, u1, u), true),
                |_| 0.052,
                white,
                false,
            );
            metal.append_transformed(&slider, &m4_id(), None);
        }

        // Over-ear plush earcups
        let mut cushion_g = build_torus_solid(0.145, 0.058, 10, 18, white);
        {
            let rot = m4_rot_y(PI * 0.5);
            let mut tmp = SolidMeshData::new();
            tmp.append_transformed(&cushion_g, &rot, None);
            cushion_g = tmp;
        }
        let shell_g = build_sphere_solid(0.185, 14, 10, white);
        let mut rim_g = build_torus_solid(0.155, 0.022, 8, 18, white);
        {
            let rot = m4_rot_y(PI * 0.5);
            let mut tmp = SolidMeshData::new();
            tmp.append_transformed(&rim_g, &rot, None);
            rim_g = tmp;
        }
        let mut led_ring_g = build_torus_solid(0.112, 0.016, 7, 18, white);
        {
            let rot = m4_rot_y(PI * 0.5);
            let mut tmp = SolidMeshData::new();
            tmp.append_transformed(&led_ring_g, &rot, None);
            led_ring_g = tmp;
        }
        let mut cap_g = build_cylinder_solid(0.068, 0.078, 0.032, 12, white);
        {
            let rot = m4_rot_z(PI * 0.5);
            let mut tmp = SolidMeshData::new();
            tmp.append_transformed(&cap_g, &rot, None);
            cap_g = tmp;
        }
        let dot_g = build_sphere_solid(0.024, 8, 6, white);
        let yoke_g = build_cylinder_solid(0.036, 0.042, 0.09, 8, white);

        for s in [-1.0f32, 1.0] {
            let cup_m = m4_trs_xyz(
                V3::new(s * 0.652, 0.045, 0.012),
                V3::new(0.0, s * 0.08, -s * 0.10),
                V3::new(1.0, 1.0, 1.0),
            );
            pad.append_transformed(&cushion_g, &m4_mul(&cup_m, &m4_scale(0.95, 1.18, 0.94)), None);
            shell.append_transformed(
                &shell_g,
                &m4_mul(&cup_m, &m4_trs_xyz(V3::new(s * 0.048, 0.0, 0.0), V3::default(), V3::new(0.56, 1.12, 0.90))),
                None,
            );
            metal.append_transformed(
                &rim_g,
                &m4_mul(&cup_m, &m4_trs_xyz(V3::new(s * 0.068, 0.0, 0.0), V3::default(), V3::new(0.85, 1.12, 0.91))),
                None,
            );
            metal.append_transformed(
                &cap_g,
                &m4_mul(&cup_m, &m4_trs_xyz(V3::new(s * 0.132, 0.0, 0.0), V3::default(), V3::new(1.0, 1.08, 0.92))),
                None,
            );
            led.append_transformed(
                &led_ring_g,
                &m4_mul(&cup_m, &m4_trs_xyz(V3::new(s * 0.138, 0.0, 0.0), V3::default(), V3::new(1.0, 1.10, 0.92))),
                None,
            );
            led.append_transformed(
                &dot_g,
                &m4_mul(&cup_m, &m4_trs_xyz(V3::new(s * 0.150, 0.0, 0.0), V3::default(), V3::new(0.45, 1.0, 1.0))),
                None,
            );
            metal.append_transformed(
                &yoke_g,
                &m4_mul(&cup_m, &m4_trs_xyz(V3::new(s * 0.032, 0.195, -0.025), V3::new(0.0, 0.0, s * 0.16), V3::new(1.0, 1.0, 1.0))),
                None,
            );
        }

        // Curved boom mic on left earcup (-X)
        let mic_ctrl = [
            V3::new(-0.64, -0.065, 0.075),
            V3::new(-0.585, -0.148, 0.31),
            V3::new(-0.415, -0.168, 0.495),
            V3::new(-0.235, -0.132, 0.562),
        ];
        let mic_arm = build_tube_solid(14, 7, |u| catmull_rom_eval(&mic_ctrl, u, false), |_| 0.018, white, false);
        shell.append_transformed(&mic_arm, &m4_id(), None);
        metal.append_transformed(&build_sphere_solid(0.032, 8, 6, white), &m4_translate(-0.645, -0.062, 0.072), None);
        pad.append_transformed(
            &build_sphere_solid(0.044, 10, 8, white),
            &m4_trs_xyz(V3::new(-0.222, -0.128, 0.568), V3::new(0.0, -0.35, 0.22), V3::new(1.32, 0.88, 0.88)),
            None,
        );
        let mut mic_led = SolidMeshData::new();
        mic_led.append_transformed(&build_sphere_solid(0.015, 8, 6, white), &m4_translate(-0.172, -0.118, 0.588), None);

        (
            GpuMesh::upload_solid(&shell),
            GpuMesh::upload_solid(&pad),
            GpuMesh::upload_solid(&metal),
            GpuMesh::upload_solid(&led),
            GpuMesh::upload_solid(&mic_led),
        )
    }

    // --------------------------------------------------- Public Controls
    pub fn set_skin(&mut self, skin: CatSkin) {
        self.skin = skin;
    }

    pub fn set_headset(&mut self, on: bool) {
        if on != self.headset_on {
            self.headset_on = on;
            if on {
                self.s_headset.kick(1.8);
            }
        }
    }

    pub fn force_headset_settled(&mut self, on: bool) {
        self.headset_on = on;
        self.s_headset.x = if on { 1.0 } else { 0.0 };
        self.s_headset.v = 0.0;
    }

    pub fn nudge_orbit(&mut self, delta_deg: f32) {
        self.orbit_az_target = clamp(self.orbit_az_target + delta_deg, -48.0, 48.0);
    }

    pub fn reset_orbit(&mut self) {
        self.orbit_az_target = 0.0;
        self.orbit_el_target = 24.5;
    }

    pub fn set_orbit_settled(&mut self, az_deg: f32, el_deg: f32) {
        self.orbit_az_target = az_deg;
        self.orbit_el_target = el_deg;
        self.s_orbit_az.x = az_deg;
        self.s_orbit_az.v = 0.0;
        self.s_orbit_el.x = el_deg;
        self.s_orbit_el.v = 0.0;
    }

    pub fn wpm(&self) -> u32 {
        let count = self.wpm_keys.len() as f32;
        ((count / 5.0) * 12.0).round() as u32
    }

    pub fn typing_energy(&self) -> f32 {
        self.excite
    }

    pub fn mood_label(&self) -> &'static str {
        if self.sleep_amt > 0.55 {
            "ZZZ..."
        } else if self.s_cross.x > 0.35 {
            "GRUMPY!"
        } else if self.yawn_amt > 0.25 {
            "YAWN"
        } else if self.stretch_amt > 0.25 {
            "STRETCH"
        } else if self.groom_amt > 0.25 {
            "GROOM"
        } else if self.elapsed - self.last_key_at < 0.75 {
            "TYPING"
        } else {
            "IDLE"
        }
    }

    pub fn force_yawn(&mut self) {
        self.wake_cat(false);
        self.idle_act = Some(IdleAct3D { kind: IdleKind3D::Yawn, t0: self.elapsed, dur: 2.5, side: 1.0 });
    }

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
    }

    // --------------------------------------------------------- Input Events
    fn wake_cat(&mut self, abrupt: bool) {
        if self.asleep {
            self.asleep = false;
            if abrupt {
                self.wake_at = self.elapsed;
                self.s_squash.kick(-0.55);
                self.s_ears.kick(2.0);
            }
        }
        self.yawn_done_idle = false;
        self.doze_done_idle = false;
        if let Some(a) = self.idle_act {
            if matches!(a.kind, IdleKind3D::Doze | IdleKind3D::Yawn | IdleKind3D::Stretch | IdleKind3D::Groom) {
                self.idle_act = None;
            }
        }
    }

    fn key_top_world(&self, key_idx: usize) -> V3 {
        let k = &self.keys_state[key_idx];
        let local = V3::new(k.x, self.board_h + 0.008 + self.cap_h - k.depth, k.z);
        let mut w = m4_transform_pt(&self.board_mat, local);
        w.y += self.s_desk_hop.x;
        w
    }

    pub fn on_generic_key(&mut self) {
        const DEMO_HIDS: &[u8] = &[0x04, 0x16, 0x07, 0x1a, 0x09, 0x0d, 0x0e, 0x0f, 0x14, 0x08, 0x2c, 0x28];
        let hid = DEMO_HIDS[self.rng.usize(DEMO_HIDS.len())];
        self.on_hid_key(hid, 0);
    }

    pub fn on_hid_key(&mut self, hid: u8, _mods: u8) {
        let now = self.elapsed;
        self.wake_cat(true);
        let key_idx = find_key_index(hid).unwrap_or_else(|| 15 + (hid as usize % 26));
        let spec = KEYS_65[key_idx];

        self.keys_state[key_idx].hold_until = now + 0.115;
        self.last_key_at = now;
        self.strokes.push(now);
        if self.strokes.len() > 28 {
            self.strokes.remove(0);
        }
        self.wpm_keys.push(now);
        if self.wpm_keys.len() > 80 {
            self.wpm_keys.remove(0);
        }

        let burst = self.strokes.iter().rev().take_while(|&&t| now - t <= 0.18).count();
        if burst >= 4 {
            self.annoy = (self.annoy + 0.30).min(1.0);
            self.last_poke_at = now;
        }

        self.s_squash.kick(0.45);
        let kt = self.key_top_world(key_idx);

        // Smart tail-patting for right-edge keys (cat-facing: Esc, Tab, Caps, LShift, LCtrl, or Enter!)
        let left_busy = self.paw_l.down;
        let right_busy = self.paw_r.down;
        let is_tail_key = matches!(spec.id, "esc" | "tab" | "caps" | "lshift" | "lctrl")
            || (left_busy && right_busy && self.keys_state[key_idx].x >= self.board_w * 0.18);

        if is_tail_key {
            self.tail_tap.key_idx = Some(key_idx);
            self.tail_tap.down = true;
            self.tail_tap.hold_until = now + 0.15;
            self.tail_tap.land_at = now;
            self.s_roll.kick(0.28);
            return;
        }

        let use_left = if spec.id == "space" {
            self.last_space_left = !self.last_space_left;
            self.last_space_left
        } else {
            kt.x < 0.20
        };

        let paw = if use_left { &mut self.paw_l } else { &mut self.paw_r };
        paw.from = paw.pos;
        paw.key_idx = Some(key_idx);
        paw.t0 = now;
        paw.dur = 0.068;
        paw.down = true;
        paw.hold_until = now + 0.115;
        paw.tuck_weight = 0.0;

        let sgn = if use_left { -1.0 } else { 1.0 };
        self.s_roll.kick(sgn * 0.34);
        self.s_pitch.kick(0.22);
    }

    // -------------------------------------------------------- Helpers
    fn radius_at_y(&self, y: f32) -> f32 {
        let cy = clamp(y, 0.0, BODY_H);
        for i in 0..self.outline_pts.len() - 1 {
            let a = self.outline_pts[i];
            let b = self.outline_pts[i + 1];
            if (cy >= a.1 && cy <= b.1) || (cy <= a.1 && cy >= b.1) {
                let span = b.1 - a.1;
                let t = if span.abs() > 1e-6 { clamp((cy - a.1) / span, 0.0, 1.0) } else { 0.0 };
                return mix(a.0, b.0, t);
            }
        }
        self.outline_pts.last().unwrap().0
    }

    fn spine_weight(y: f32) -> f32 {
        smoothstep(0.14, 1.75, y).powf(1.45)
    }

    fn sink_weight(y: f32) -> f32 {
        smoothstep(0.18, BODY_H, y)
    }

    fn cat_root_mat(&self) -> M4 {
        m4_trs_xyz(V3::new(0.02, 0.0, -0.02), V3::default(), V3::new(0.90, 0.90, 0.90))
    }

    fn attach_local(&self, local: V3) -> V3 {
        let w = Self::spine_weight(local.y);
        let swell = 1.0 + self.bend_swell * smoothstep(1.30, 0.65, local.y) * smoothstep(0.0, 0.25, local.y);
        let deformed = V3::new(
            local.x * swell + self.bend_x * w,
            local.y * (1.0 - self.bend_squash * Self::sink_weight(local.y)),
            local.z * swell + self.bend_z * w,
        );
        m4_transform_pt(&self.cat_root_mat(), deformed)
    }

    fn head_world_mat(&self) -> M4 {
        let w_head = Self::spine_weight(HEAD_CY);
        let s_head = Self::sink_weight(HEAD_CY);
        let head_local = m4_trs_yxz(
            V3::new(
                self.bend_x * w_head,
                HEAD_CY * (1.0 - self.bend_squash * s_head),
                self.bend_z * w_head,
            ),
            self.head_pitch,
            self.head_yaw,
            self.head_roll,
            V3::new(1.0, 1.0, 1.0),
        );
        m4_mul(&self.cat_root_mat(), &head_local)
    }

    // -------------------------------------------------------- Physics Update
    pub fn update(&mut self, dt_raw: f32) {
        let dt = clamp(dt_raw, 0.001, 0.05);
        self.elapsed += dt;
        let t = self.elapsed;

        // Release held keys / paws / tail
        if self.paw_l.down && t > self.paw_l.hold_until {
            self.paw_l.down = false;
        }
        if self.paw_r.down && t > self.paw_r.hold_until {
            self.paw_r.down = false;
        }
        if self.tail_tap.down && t > self.tail_tap.hold_until {
            self.tail_tap.down = false;
        }

        // Update 3D keycap depression & glow
        let k_down_d = approach(62.0, dt);
        let k_up_d = approach(24.0, dt);
        let k_down_g = approach(44.0, dt);
        let k_up_g = approach(6.5, dt);
        for k in &mut self.keys_state {
            let down = t < k.hold_until;
            let td = if down { 0.032 } else { 0.0 };
            k.depth += (td - k.depth) * if down { k_down_d } else { k_up_d };
            k.glow += ((if down { 1.0 } else { 0.0 }) - k.glow) * if down { k_down_g } else { k_up_g };
            if !down && k.depth < 0.0003 {
                k.depth = 0.0;
            }
            if !down && k.glow < 0.002 {
                k.glow = 0.0;
            }
        }

        // Rolling typing cadence & WPM
        self.strokes.retain(|&s| t - s < 1.0);
        self.wpm_keys.retain(|&s| t - s <= 5.0);
        let cps = self.strokes.len() as f32;
        self.excite += ((cps / 7.5).min(1.0) - self.excite) * approach(7.5, dt);

        // Sleep after 24s idle
        let idle_sec = t - self.last_key_at;
        let blocking = self.idle_act.map_or(false, |a| {
            matches!(a.kind, IdleKind3D::Doze | IdleKind3D::Yawn | IdleKind3D::Stretch | IdleKind3D::Groom)
        });
        if !self.asleep && !blocking && idle_sec > 24.0 {
            self.asleep = true;
            self.is_cross = false;
            self.idle_act = None;
        }
        let sleep_rate = if self.asleep { 1.5 } else { 6.5 };
        self.sleep_amt += ((if self.asleep { 1.0 } else { 0.0 }) - self.sleep_amt) * approach(sleep_rate, dt);

        // Grumpy mode from sustained fast typing (>8.5 CPS)
        if !self.asleep {
            if cps > 8.5 {
                self.annoy = (self.annoy + (cps - 8.5) * 0.055 * dt).min(1.0);
                self.last_poke_at = t;
            }
            if t - self.last_poke_at > 2.2 {
                self.annoy = (self.annoy - 0.15 * dt).max(0.0);
            }
            if !self.is_cross && self.annoy >= 0.62 {
                self.is_cross = true;
                self.cross_since = t;
                self.cross_huff_dir = if self.rng.f32() < 0.5 { -1.0 } else { 1.0 };
                self.thump_phase = 0.0;
                self.idle_act = None;
            } else if self.is_cross && self.annoy < 0.26 && t - self.cross_since > 3.2 {
                self.is_cross = false;
            }
        } else {
            self.is_cross = false;
            self.annoy = (self.annoy - 0.35 * dt).max(0.0);
        }
        let cross = clamp(self.s_cross.step(if self.is_cross { 1.0 } else { 0.0 }, dt), 0.0, 1.0);

        // Idle life vignettes
        if let Some(a) = self.idle_act {
            if t > a.t0 + a.dur {
                self.idle_act = None;
            }
        }
        let typing_active = (t - self.last_key_at < 0.65) || self.paw_l.down || self.paw_r.down || self.tail_tap.down;
        if self.idle_act.is_none() && !self.asleep && !self.is_cross && !typing_active {
            if !self.doze_done_idle && idle_sec > 17.0 && idle_sec < 22.5 {
                self.doze_done_idle = true;
                self.doze_jolt_fired = false;
                let side = if self.rng.f32() < 0.5 { -1.0 } else { 1.0 };
                self.idle_act = Some(IdleAct3D { kind: IdleKind3D::Doze, t0: t, dur: 3.5, side });
                self.next_idle_act = t + 4.8;
            } else if !self.yawn_done_idle && idle_sec > 11.5 && idle_sec < 16.5 {
                self.yawn_done_idle = true;
                let side = if self.rng.f32() < 0.5 { -1.0 } else { 1.0 };
                self.idle_act = Some(IdleAct3D { kind: IdleKind3D::Yawn, t0: t, dur: 2.5, side });
                self.next_idle_act = t + 4.2;
            } else if t >= self.next_idle_act && idle_sec > 2.6 {
                const SHORT: &[IdleKind3D] = &[IdleKind3D::Tilt, IdleKind3D::Ear, IdleKind3D::SlowBlink, IdleKind3D::Look, IdleKind3D::Tail];
                const LONG: &[IdleKind3D] = &[IdleKind3D::Tilt, IdleKind3D::Ear, IdleKind3D::SlowBlink, IdleKind3D::Look, IdleKind3D::Tail, IdleKind3D::Groom, IdleKind3D::Stretch, IdleKind3D::Yawn];
                let pool = if idle_sec > 7.5 { LONG } else { SHORT };
                let kind = pool[self.rng.usize(pool.len())];
                let dur = match kind {
                    IdleKind3D::Tilt => 1.9,
                    IdleKind3D::Ear => 0.46,
                    IdleKind3D::SlowBlink => 1.45,
                    IdleKind3D::Look => 2.1,
                    IdleKind3D::Tail => 1.1,
                    IdleKind3D::Doze => 3.5,
                    IdleKind3D::Yawn => 2.5,
                    IdleKind3D::Stretch => 2.7,
                    IdleKind3D::Groom => 3.4,
                };
                self.doze_jolt_fired = false;
                let side = if self.rng.f32() < 0.5 { -1.0 } else { 1.0 };
                self.idle_act = Some(IdleAct3D { kind, t0: t, dur, side });
                self.next_idle_act = t + dur + 3.2 + self.rng.f32() * 4.2;
            }
        }

        let act = self.idle_act;
        let act_u = act.map_or(0.0, |a| clamp((t - a.t0) / a.dur, 0.0, 1.0));
        let act_env = if act.is_some() { smoothstep(0.0, 0.25, act_u) * (1.0 - smoothstep(0.7, 1.0, act_u)) } else { 0.0 };

        let mut target_doze_lid = 0.0;
        let mut target_doze_nod = 0.0;
        let mut target_yawn = 0.0;
        let mut target_stretch = 0.0;
        let mut target_groom = 0.0;
        let mut target_ear_l = 0.0;
        let mut target_ear_r = 0.0;
        let mut groom_pitch = 0.0;
        let mut groom_roll = 0.0;
        let mut doze_roll = 0.0;

        if let Some(a) = act {
            match a.kind {
                IdleKind3D::Doze => {
                    if act_u < 0.54 {
                        let p = act_u / 0.54;
                        let dip = if p < 0.42 { (p / 0.42 * PI).sin() * 0.45 } else { smoothstep(0.38, 1.0, p) };
                        target_doze_lid = (0.25 + dip * 0.65).min(0.86);
                        target_doze_nod = dip;
                        doze_roll = a.side * 0.14 * dip;
                    } else {
                        if !self.doze_jolt_fired {
                            self.doze_jolt_fired = true;
                            self.s_squash.kick(-0.62);
                            self.s_pitch.kick(-1.55);
                            self.s_ears.kick(2.4);
                        }
                        let post = (act_u - 0.54) / 0.46;
                        target_doze_lid = if post > 0.72 { ((post - 0.72) / 0.28 * PI).sin() * 0.75 } else { 0.0 };
                        target_doze_nod = -0.18 * (1.0 - smoothstep(0.0, 0.35, post));
                        doze_roll = -a.side * 0.12 * ((post / 0.55).min(1.0) * PI).sin();
                    }
                }
                IdleKind3D::Yawn => {
                    target_yawn = smoothstep(0.06, 0.34, act_u) * (1.0 - smoothstep(0.68, 0.94, act_u));
                    if act_u > 0.82 && act_u < 0.96 {
                        doze_roll = ((act_u - 0.82) * 58.0).sin() * 0.09 * (1.0 - (act_u - 0.82) / 0.14);
                    }
                }
                IdleKind3D::Stretch => {
                    target_stretch = smoothstep(0.06, 0.28, act_u) * (1.0 - smoothstep(0.74, 0.96, act_u));
                }
                IdleKind3D::Groom => {
                    target_groom = smoothstep(0.0, 0.14, act_u) * (1.0 - smoothstep(0.86, 1.0, act_u));
                    if (0.12..0.44).contains(&act_u) {
                        let beat = ((((act_u - 0.12) / 0.32) * 2.0).fract() * PI).sin();
                        groom_pitch = 0.16 * beat;
                        groom_roll = a.side * 0.14;
                    } else if (0.44..0.84).contains(&act_u) {
                        let frac = (((act_u - 0.44) / 0.40) * 2.0).fract();
                        let contact = (smoothstep(0.18, 0.78, frac) * PI).sin();
                        if a.side < 0.0 { target_ear_l = contact; } else { target_ear_r = contact; }
                        groom_roll = a.side * (-0.12 + (frac * PI).sin() * 0.18);
                    }
                }
                _ => {}
            }
        }
        self.doze_lid += (target_doze_lid - self.doze_lid) * approach(12.0, dt);
        self.doze_nod += (target_doze_nod - self.doze_nod) * approach(9.0, dt);
        self.yawn_amt += (target_yawn - self.yawn_amt) * approach(12.0, dt);
        self.stretch_amt += (target_stretch - self.stretch_amt) * approach(8.0, dt);
        self.groom_amt += (target_groom - self.groom_amt) * approach(12.0, dt);
        self.groom_ear_l += (target_ear_l - self.groom_ear_l) * approach(16.0, dt);
        self.groom_ear_r += (target_ear_r - self.groom_ear_r) * approach(16.0, dt);

        self.s_desk_hop.step(0.0, dt);
        self.s_orbit_az.step(self.orbit_az_target, dt);
        self.s_orbit_el.step(self.orbit_el_target, dt);
        self.s_headset.step(if self.headset_on { 1.0 } else { 0.0 }, dt);

        // Spine lean, hunch, squash & breathing
        let striking_key = if self.paw_l.down && (!self.paw_r.down || self.paw_l.t0 >= self.paw_r.t0) {
            self.paw_l.key_idx
        } else if self.paw_r.down {
            self.paw_r.key_idx
        } else {
            None
        };

        let target_shift = if let Some(ki) = striking_key {
            let kt = self.key_top_world(ki);
            clamp((kt.x - 0.14) * 0.15, -0.22, 0.22)
        } else if self.tail_tap.reach > 0.1 {
            0.08 * self.tail_tap.reach
        } else {
            0.0
        };
        let target_hunch = if typing_active {
            0.09 + 0.08 * self.excite
        } else {
            self.stretch_amt * 0.16
        };
        let target_squash = self.sleep_amt * 0.20 + self.doze_nod * 0.07 - self.yawn_amt * 0.06 - self.stretch_amt * 0.12
            + (t * 2.0).sin() * 0.014;

        self.bend_x = self.s_shift.step(target_shift, dt);
        self.bend_z = self.s_hunch.step(target_hunch, dt);
        self.bend_squash = self.s_squash.step(target_squash, dt);
        self.bend_swell = self.sleep_amt * 0.095 + if typing_active { 0.035 } else { 0.0 } - self.stretch_amt * 0.05;

        // Head pose & silky eye gaze
        let mut target_yaw = 0.0f32;
        let mut target_pitch = -0.03f32;
        let mut target_roll = 0.0f32;
        let mut target_gx = 0.0f32;
        let mut target_gy = 0.0f32;

        if self.asleep {
            target_pitch = 0.16;
            target_roll = 0.08;
        } else if let Some(ki) = striking_key {
            let kt = self.key_top_world(ki);
            let bias = clamp((kt.x - 0.12) * 0.42, -1.0, 1.0);
            target_yaw = bias * 0.18;
            target_pitch = 0.04;
            target_roll = bias * 0.07;
            target_gx = bias * 0.68;
            target_gy = -0.52;
        }
        if let Some(a) = act {
            match a.kind {
                IdleKind3D::Tilt => target_roll += a.side * 0.19 * act_env,
                IdleKind3D::Look => {
                    target_yaw += a.side * 0.22 * act_env;
                    target_gx = mix(target_gx, a.side * 0.85, act_env);
                }
                IdleKind3D::Doze => {
                    target_pitch += self.doze_nod * 0.30;
                    target_roll += doze_roll;
                    if act_u >= 0.54 {
                        let post = (act_u - 0.54) / 0.46;
                        target_gx = ((post / 0.65).min(1.0) * TAU).sin() * 0.78;
                        target_gy = 0.12;
                    }
                }
                IdleKind3D::Yawn => {
                    target_pitch -= self.yawn_amt * 0.22;
                    target_roll += doze_roll;
                }
                IdleKind3D::Stretch => target_pitch -= self.stretch_amt * 0.16,
                IdleKind3D::Groom => {
                    target_pitch += groom_pitch;
                    target_roll += groom_roll;
                }
                _ => {}
            }
        }
        if cross > 0.05 {
            target_yaw = mix(target_yaw, self.cross_huff_dir * 0.20, cross * 0.65);
            target_gx = mix(target_gx, self.cross_huff_dir * 0.72, cross * 0.65);
        }
        let wake_el = t - self.wake_at;
        let wake_shake = if (0.0..0.55).contains(&wake_el) {
            (wake_el * 36.0).sin() * 0.20 * (1.0 - wake_el / 0.55)
        } else {
            0.0
        };
        self.head_pitch = self.s_pitch.step(target_pitch, dt);
        self.head_yaw = self.s_yaw.step(target_yaw, dt);
        self.head_roll = self.s_roll.step(target_roll, dt) + wake_shake;
        self.s_gaze_x.step(target_gx, dt);
        self.s_gaze_y.step(target_gy, dt);

        // Ears spring
        let ear_target = 0.12 * self.excite * (1.0 - cross) - 0.56 * cross - 0.24 * self.yawn_amt - 0.20 * self.stretch_amt - 0.10 * self.sleep_amt;
        self.s_ears.step(ear_target, dt);

        // Tail physics & control points
        let mut target_thump_lift = 0.0;
        let mut target_thump_lash = 0.0;
        if cross > 0.08 && self.tail_tap.reach < 0.25 {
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
                self.s_desk_hop.kick(0.55);
                self.s_squash.kick(0.35);
            }
        }
        self.thump_lift += (target_thump_lift - self.thump_lift) * approach(38.0, dt);
        self.thump_lash += (target_thump_lash - self.thump_lash) * approach(18.0, dt);

        let sway_rate = mix(1.0, 2.5, self.excite) * (1.0 - 0.75 * self.sleep_amt);
        self.tail_phase += dt * sway_rate;
        let tail_sway = (1.0 - 0.7 * self.sleep_amt) + match act {
            Some(a) if a.kind == IdleKind3D::Tail => 1.35 * act_env,
            _ => 0.0,
        };

        let root_pos = V3::new(0.02, 0.0, -0.02);
        for i in 0..6 {
            let w = i as f32 / 5.0;
            let mut pt = TAIL_REST[i].lerp(TAIL_SLEEP[i], self.sleep_amt);
            if self.stretch_amt > 0.01 {
                let mut ts = TAIL_STRETCH[i];
                ts.x += (t * 18.0).sin() * 0.05 * w * self.stretch_amt;
                pt = pt.lerp(ts, self.stretch_amt);
            }
            if cross > 0.01 {
                let mut tt = TAIL_THUMP[i];
                tt.y += self.thump_lift * 1.02 * w.powf(1.4);
                tt.x -= self.thump_lift * 0.18 * w * w;
                tt.z += self.thump_lash * 0.34 * w.powf(1.5);
                pt = pt.lerp(tt, cross);
            }
            pt.x += (self.tail_phase * 1.5 + i as f32 * 0.68).sin() * 0.045 * w * tail_sway;
            pt.y += (self.tail_phase * 1.25 + i as f32 * 0.85).sin() * 0.05 * w * w * tail_sway;
            let attached = self.attach_local(pt);
            let loose = pt.scale(0.90).add(root_pos);
            self.tail_pts[i] = attached.lerp(loose, smoothstep(0.1, 0.7, w));
        }

        let tail_active = self.tail_tap.down || (t - self.tail_tap.land_at < 0.28);
        self.tail_tap.reach += ((if tail_active { 1.0 } else { 0.0 }) - self.tail_tap.reach) * approach(if tail_active { 24.0 } else { 9.0 }, dt);
        let tail_hover_t = if self.tail_tap.down { 0.0 } else { 0.095 };
        self.tail_tap.hover += (tail_hover_t - self.tail_tap.hover) * approach(34.0, dt);

        if self.tail_tap.reach > 0.01 {
            if let Some(ki) = self.tail_tap.key_idx {
                let mut tip_w = self.key_top_world(ki);
                tip_w.y += self.tail_tap.hover + 0.045;
                let root = self.tail_pts[0];
                let path = [
                    V3::new(root.x + 0.36, 0.28, root.z + 0.22),
                    V3::new(tip_w.x + 0.36, 0.30, mix(root.z, tip_w.z, 0.52)),
                    V3::new(tip_w.x + 0.26, 0.32, tip_w.z - 0.06),
                    V3::new(tip_w.x + 0.12, mix(0.32, tip_w.y + 0.02, 0.5), tip_w.z + 0.02),
                    tip_w,
                ];
                for i in 1..6 {
                    self.tail_pts[i] = self.tail_pts[i].lerp(path[i - 1], self.tail_tap.reach);
                }
            }
        }

        // Update paws (left & right)
        let head_m = self.head_world_mat();
        let tuck_l = self.attach_local(V3::new(-0.24, 0.16 - self.sleep_amt * 0.06, 0.54));
        let tuck_r = self.attach_local(V3::new(0.24, 0.16 - self.sleep_amt * 0.06, 0.54));
        let key_l = self.paw_l.key_idx.map(|i| self.key_top_world(i));
        let key_r = self.paw_r.key_idx.map(|i| self.key_top_world(i));
        let asleep = self.asleep;
        let groom_amt = self.groom_amt;
        let stretch_amt = self.stretch_amt;

        let update_paw = |paw: &mut PawTrack3D, is_left: bool, tuck_home: V3, key_world: Option<V3>| {
            let active_key = key_world.is_some() && (paw.down || t - paw.t0 < 0.52) && !asleep;
            let active_groom = !active_key
                && matches!(act, Some(a) if a.kind == IdleKind3D::Groom && ((a.side < 0.0) == is_left))
                && groom_amt > 0.08;
            let active_stretch = !active_key && stretch_amt > 0.10;
            let want_tuck = if !active_key && !active_groom && !active_stretch { 1.0 } else { 0.0 };
            paw.tuck_weight += (want_tuck - paw.tuck_weight) * approach(if want_tuck > 0.5 { 6.5 } else { 20.0 }, dt);

            if active_groom {
                let s = paw.side;
                let local_p = if act_u < 0.44 {
                    let beat = if act_u > 0.12 { ((((act_u - 0.12) / 0.32) * 2.0).fract() * PI).sin() } else { 0.0 };
                    V3::new(s * 0.16, -0.11 + beat * 0.06, 0.56)
                } else {
                    let frac = ((((act_u - 0.44) / 0.40) * 2.0).min(1.999)).fract();
                    if frac < 0.35 {
                        let u = frac / 0.35;
                        V3::new(s * mix(0.16, 0.44, u), mix(-0.10, 0.36, u), mix(0.56, 0.38, u))
                    } else {
                        let u = (frac - 0.35) / 0.65;
                        V3::new(s * mix(0.44, 0.24, u), mix(0.36, -0.06, u), mix(0.38, 0.56, u))
                    }
                };
                let target = m4_transform_pt(&head_m, local_p);
                paw.pos = paw.spring.step(target, dt);
                return;
            }
            if active_stretch {
                let target = V3::new(
                    0.02 + paw.side * (0.28 + stretch_amt * 0.26),
                    0.18 + (1.0 - stretch_amt) * 0.06,
                    -0.02 + 0.54 + stretch_amt * 0.62,
                );
                paw.pos = paw.spring.step(target, dt);
                return;
            }
            if active_key {
                if let Some(kt) = key_world {
                    if paw.down {
                        let u = clamp((t - paw.t0) / paw.dur, 0.0, 1.0);
                        let mut p = paw.from.lerp(kt, smoothstep(0.0, 1.0, u));
                        p.y += (u * PI).sin() * 0.22;
                        paw.pos = p;
                        paw.spring.x = p;
                        paw.spring.v = V3::default();
                    } else {
                        let hover = V3::new(kt.x, kt.y + 0.14, kt.z - 0.05);
                        paw.pos = paw.spring.step(hover, dt);
                    }
                    return;
                }
            }
            paw.pos = paw.spring.step(tuck_home, dt);
        };
        update_paw(&mut self.paw_l, true, tuck_l, key_l);
        update_paw(&mut self.paw_r, false, tuck_r, key_r);
    }

    // --------------------------------------------------------- GL Draw Calls
    unsafe fn draw_fur_mesh(&self, m: &GpuMesh, mv: &M4, proj: &M4, part_id: f32) {
        let nm = m3_normal_matrix(mv);
        glUniformMatrix4fv(self.u_fur_mv, 1, 0, mv.as_ptr());
        glUniformMatrix4fv(self.u_fur_proj, 1, 0, proj.as_ptr());
        glUniformMatrix3fv(self.u_fur_nrm, 1, 0, nm.as_ptr());
        glUniform1f(self.u_fur_part, part_id);
        let pal = self.skin.palette3d();
        glUniform4f(self.u_fur_patc, if pal.is_dark_fur { 1.0 } else { 0.0 }, part_id, 0.0, 0.0);

        glBindBuffer(GL_ARRAY_BUFFER, m.vbo);
        glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, m.ibo);
        glEnableVertexAttribArray(self.a_fur_pos);
        glVertexAttribPointer(self.a_fur_pos, 3, GL_FLOAT, 0, 40, std::ptr::null());
        glEnableVertexAttribArray(self.a_fur_nrm);
        glVertexAttribPointer(self.a_fur_nrm, 3, GL_FLOAT, 0, 40, 12 as *const c_void);
        glEnableVertexAttribArray(self.a_fur_rest);
        glVertexAttribPointer(self.a_fur_rest, 3, GL_FLOAT, 0, 40, 24 as *const c_void);
        glEnableVertexAttribArray(self.a_fur_along);
        glVertexAttribPointer(self.a_fur_along, 1, GL_FLOAT, 0, 40, 36 as *const c_void);
        glDrawElements(GL_TRIANGLES, m.idx_count, GL_UNSIGNED_SHORT, std::ptr::null());
        glDisableVertexAttribArray(self.a_fur_along);
        glDisableVertexAttribArray(self.a_fur_rest);
        glDisableVertexAttribArray(self.a_fur_nrm);
        glDisableVertexAttribArray(self.a_fur_pos);
        glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, 0);
    }

    unsafe fn draw_fur_tube(&self, tube: &DynamicFurTube, mv: &M4, proj: &M4, part_id: f32) {
        let gm = GpuMesh { vbo: tube.vbo, ibo: tube.ibo, idx_count: tube.idx.len() as c_int };
        self.draw_fur_mesh(&gm, mv, proj, part_id);
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_solid_mesh(
        &self,
        m: &GpuMesh,
        mv: &M4,
        proj: &M4,
        tint: [f32; 4],
        toward_eye: f32,
        lit_mode: f32,
        rim_col: [f32; 3],
        spec_strength: f32,
        rim_strength: f32,
    ) {
        let nm = m3_normal_matrix(mv);
        glUseProgram(self.p_solid);
        glUniformMatrix4fv(self.u_sol_mv, 1, 0, mv.as_ptr());
        glUniformMatrix4fv(self.u_sol_proj, 1, 0, proj.as_ptr());
        glUniformMatrix3fv(self.u_sol_nrm, 1, 0, nm.as_ptr());
        glUniform1f(self.u_sol_toward, toward_eye);
        glUniform4f(self.u_sol_tint, tint[0], tint[1], tint[2], tint[3]);
        glUniform4f(self.u_sol_rimspec, rim_col[0], rim_col[1], rim_col[2], spec_strength);
        glUniform2f(self.u_sol_litmode, lit_mode, rim_strength);

        glBindBuffer(GL_ARRAY_BUFFER, m.vbo);
        glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, m.ibo);
        glEnableVertexAttribArray(self.a_sol_pos);
        glVertexAttribPointer(self.a_sol_pos, 3, GL_FLOAT, 0, 36, std::ptr::null());
        glEnableVertexAttribArray(self.a_sol_nrm);
        glVertexAttribPointer(self.a_sol_nrm, 3, GL_FLOAT, 0, 36, 12 as *const c_void);
        glEnableVertexAttribArray(self.a_sol_col);
        glVertexAttribPointer(self.a_sol_col, 3, GL_FLOAT, 0, 36, 24 as *const c_void);
        glDrawElements(GL_TRIANGLES, m.idx_count, GL_UNSIGNED_SHORT, std::ptr::null());
        glDisableVertexAttribArray(self.a_sol_col);
        glDisableVertexAttribArray(self.a_sol_nrm);
        glDisableVertexAttribArray(self.a_sol_pos);
        glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, 0);
    }

    unsafe fn upload_and_draw_keycaps(&mut self, view: &M4, proj: &M4) {
        self.keys_verts.clear();
        let pal = self.skin.palette3d();
        let hit_col = hex_to_linear(pal.accent);
        let base_y = self.board_h + 0.008;

        let push_tri = |buf: &mut Vec<f32>, p0: V3, p1: V3, p2: V3, n: V3, c: [f32; 3]| {
            buf.extend_from_slice(&[p0.x, p0.y, p0.z, n.x, n.y, n.z, c[0], c[1], c[2]]);
            buf.extend_from_slice(&[p1.x, p1.y, p1.z, n.x, n.y, n.z, c[0], c[1], c[2]]);
            buf.extend_from_slice(&[p2.x, p2.y, p2.z, n.x, n.y, n.z, c[0], c[1], c[2]]);
        };

        let top_norm = hex_to_linear(0xf9f8f3);
        let top_mod = hex_to_linear(0xe6e4db);
        let top_org = hex_to_linear(0xf59b2e);
        let side_norm = hex_to_linear(0xdad7cd);
        let side_mod = hex_to_linear(0xc4c0b4);
        let side_org = hex_to_linear(0xc4741a);

        for k in &self.keys_state {
            let (base_top, base_side) = match k.accent {
                KeyAccent::Orange => (top_org, side_org),
                KeyAccent::Mod => (top_mod, side_mod),
                KeyAccent::Normal => (top_norm, side_norm),
            };
            let g = k.glow * 0.90;
            let tc = [
                mix(base_top[0], hit_col[0], g),
                mix(base_top[1], hit_col[1], g),
                mix(base_top[2], hit_col[2], g),
            ];
            let sc = [
                mix(base_side[0], hit_col[0] * 0.72, g),
                mix(base_side[1], hit_col[1] * 0.72, g),
                mix(base_side[2], hit_col[2] * 0.72, g),
            ];

            let y0 = base_y - k.depth;
            let y1 = y0 + k.sy;
            let bx = k.sx * 0.5;
            let bz = k.sz * 0.5;
            let tx = bx * 0.80;
            let tz = bz * 0.80;

            let b0 = V3::new(k.x - bx, y0, k.z - bz);
            let b1 = V3::new(k.x + bx, y0, k.z - bz);
            let b2 = V3::new(k.x + bx, y0, k.z + bz);
            let b3 = V3::new(k.x - bx, y0, k.z + bz);

            let t0 = V3::new(k.x - tx, y1, k.z - tz);
            let t1 = V3::new(k.x + tx, y1, k.z - tz);
            let t2 = V3::new(k.x + tx, y1, k.z + tz);
            let t3 = V3::new(k.x - tx, y1, k.z + tz);

            // Top face
            let n_up = V3::new(0.0, 1.0, 0.0);
            push_tri(&mut self.keys_verts, t0, t2, t1, n_up, tc);
            push_tri(&mut self.keys_verts, t0, t3, t2, n_up, tc);
            // 4 beveled frustum sides
            let n_bk = V3::new(0.0, 0.25, -0.97);
            push_tri(&mut self.keys_verts, b0, t1, t0, n_bk, sc);
            push_tri(&mut self.keys_verts, b0, b1, t1, n_bk, sc);
            let n_rt = V3::new(0.97, 0.25, 0.0);
            push_tri(&mut self.keys_verts, b1, t2, t1, n_rt, sc);
            push_tri(&mut self.keys_verts, b1, b2, t2, n_rt, sc);
            let n_ft = V3::new(0.0, 0.25, 0.97);
            push_tri(&mut self.keys_verts, b2, t3, t2, n_ft, sc);
            push_tri(&mut self.keys_verts, b2, b3, t3, n_ft, sc);
            let n_lt = V3::new(-0.97, 0.25, 0.0);
            push_tri(&mut self.keys_verts, b3, t0, t3, n_lt, sc);
            push_tri(&mut self.keys_verts, b3, b0, t0, n_lt, sc);
        }

        let mut kb_m = self.board_mat;
        kb_m[13] += self.s_desk_hop.x;
        let mv = m4_mul(view, &kb_m);
        let nm = m3_normal_matrix(&mv);

        glUseProgram(self.p_solid);
        glUniformMatrix4fv(self.u_sol_mv, 1, 0, mv.as_ptr());
        glUniformMatrix4fv(self.u_sol_proj, 1, 0, proj.as_ptr());
        glUniformMatrix3fv(self.u_sol_nrm, 1, 0, nm.as_ptr());
        glUniform1f(self.u_sol_toward, 0.0);
        glUniform4f(self.u_sol_tint, 1.0, 1.0, 1.0, 1.0);
        glUniform4f(self.u_sol_rimspec, 0.0, 0.0, 0.0, 0.0);
        glUniform2f(self.u_sol_litmode, 2.0, 0.0);

        glBindBuffer(GL_ARRAY_BUFFER, self.vbo_keys);
        glBufferData(
            GL_ARRAY_BUFFER,
            (self.keys_verts.len() * 4) as isize,
            self.keys_verts.as_ptr() as *const c_void,
            GL_DYNAMIC_DRAW,
        );
        glEnableVertexAttribArray(self.a_sol_pos);
        glVertexAttribPointer(self.a_sol_pos, 3, GL_FLOAT, 0, 36, std::ptr::null());
        glEnableVertexAttribArray(self.a_sol_nrm);
        glVertexAttribPointer(self.a_sol_nrm, 3, GL_FLOAT, 0, 36, 12 as *const c_void);
        glEnableVertexAttribArray(self.a_sol_col);
        glVertexAttribPointer(self.a_sol_col, 3, GL_FLOAT, 0, 36, 24 as *const c_void);
        glDrawArrays(GL_TRIANGLES, 0, (self.keys_verts.len() / 9) as c_int);
        glDisableVertexAttribArray(self.a_sol_col);
        glDisableVertexAttribArray(self.a_sol_nrm);
        glDisableVertexAttribArray(self.a_sol_pos);
    }

    /// Render the complete KuroCat 3D scene into the active GLES2 viewport (`vp_w x vp_h`).
    pub unsafe fn render(&mut self, vp_w: i32, vp_h: i32, bg_theme: &str, with_hud: bool) {
        glViewport(0, 0, vp_w, vp_h);
        glDepthMask(1);
        glClearColor(0.08, 0.25, 0.33, 1.0);
        glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
        glEnable(GL_BLEND);
        glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);

        // 1) Backdrop gradient (depth disabled)
        glDisable(GL_DEPTH_TEST);
        glUseProgram(self.p_bg);
        let (top, mid, bot) = match bg_theme {
            "dark" => ([0.102, 0.133, 0.196], [0.078, 0.106, 0.157], [0.051, 0.071, 0.110]),
            "warm" => ([0.294, 0.259, 0.235], [0.231, 0.200, 0.180], [0.169, 0.145, 0.133]),
            _ => ([0.157, 0.482, 0.600], [0.129, 0.420, 0.529], [0.094, 0.325, 0.416]),
        };
        glUniform3f(self.u_bg_top, top[0], top[1], top[2]);
        glUniform3f(self.u_bg_mid, mid[0], mid[1], mid[2]);
        glUniform3f(self.u_bg_bot, bot[0], bot[1], bot[2]);
        glBindBuffer(GL_ARRAY_BUFFER, self.vbo_bg);
        glEnableVertexAttribArray(self.a_bg_pos);
        glVertexAttribPointer(self.a_bg_pos, 2, GL_FLOAT, 0, 8, std::ptr::null());
        glDrawArrays(GL_TRIANGLES, 0, 6);
        glDisableVertexAttribArray(self.a_bg_pos);

        // 2) Camera perspective & turntable orbit (tight near/far = 0.5..22.0 for crisp 16-bit Z!)
        let aspect = vp_w as f32 / vp_h as f32;
        let fov_rad = 22.0f32.to_radians();
        let proj = m4_persp(fov_rad, aspect, 0.5, 22.0);
        let az = self.s_orbit_az.x.to_radians();
        let el = self.s_orbit_el.x.to_radians();
        // When HUD occupies the left 122px, shift camera target slightly left so the 3D cat
        // and keyboard frame cleanly in the open right 198px stage!
        let dist = if with_hud { 8.18 } else { 7.45 };
        let cam_anchor = if with_hud {
            V3::new(-0.70, 0.78, 0.38)
        } else {
            V3::new(0.14, 0.78, 0.38)
        };
        let eye = V3::new(
            cam_anchor.x + az.sin() * el.cos() * dist,
            cam_anchor.y + el.sin() * dist,
            cam_anchor.z + az.cos() * el.cos() * dist,
        );
        let view = m4_look_at(eye, cam_anchor, V3::new(0.0, 1.0, 0.0));

        // 3) Soft desk contact shadows under cat & keyboard
        glEnable(GL_DEPTH_TEST);
        glDepthFunc(GL_LEQUAL);
        glDepthMask(0);
        glUseProgram(self.p_shadow);
        glUniformMatrix4fv(self.u_sh_proj, 1, 0, proj.as_ptr());
        glBindBuffer(GL_ARRAY_BUFFER, self.vbo_shadow);
        glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, self.ibo_shadow);
        glEnableVertexAttribArray(self.a_sh_pos);
        glVertexAttribPointer(self.a_sh_pos, 3, GL_FLOAT, 0, 20, std::ptr::null());
        glEnableVertexAttribArray(self.a_sh_uv);
        glVertexAttribPointer(self.a_sh_uv, 2, GL_FLOAT, 0, 20, 12 as *const c_void);

        let cat_root = self.cat_root_mat();
        let cat_sh_m = m4_mul(&cat_root, &m4_trs_xyz(V3::new(0.0, 0.003, 0.02), V3::default(), V3::new(2.15, 1.0, 1.75)));
        let cat_sh_mv = m4_mul(&view, &cat_sh_m);
        glUniformMatrix4fv(self.u_sh_mv, 1, 0, cat_sh_mv.as_ptr());
        glUniform1f(self.u_sh_alpha, 0.42);
        glDrawElements(GL_TRIANGLES, 6, GL_UNSIGNED_SHORT, std::ptr::null());

        let mut kb_m = self.board_mat;
        kb_m[13] += self.s_desk_hop.x;
        let kb_sh_m = m4_mul(&kb_m, &m4_trs_xyz(V3::new(0.0, 0.002, 0.025), V3::default(), V3::new(self.board_w * 1.16, 1.0, self.board_d * 1.34)));
        let kb_sh_mv = m4_mul(&view, &kb_sh_m);
        glUniformMatrix4fv(self.u_sh_mv, 1, 0, kb_sh_mv.as_ptr());
        glUniform1f(self.u_sh_alpha, 0.38);
        glDrawElements(GL_TRIANGLES, 6, GL_UNSIGNED_SHORT, std::ptr::null());

        glDisableVertexAttribArray(self.a_sh_uv);
        glDisableVertexAttribArray(self.a_sh_pos);
        glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, 0);
        glDepthMask(1);

        // 4) 3D Mechanical Keyboard (chassis + 67 beveled keycaps)
        let kb_mv = m4_mul(&view, &kb_m);
        self.draw_solid_mesh(&self.m_kb_chassis, &kb_mv, &proj, [1.0, 1.0, 1.0, 1.0], 0.0, 2.0, [0.0; 3], 0.0, 0.0);
        self.upload_and_draw_keycaps(&view, &proj);

        // 5) Upload Fur Shader palette uniforms once for all fur parts
        let pal = self.skin.palette3d();
        glUseProgram(self.p_fur);
        let cols = [
            hex_to_linear(pal.fur),
            hex_to_linear(pal.light),
            hex_to_linear(pal.dark),
            hex_to_linear(pal.patch_a),
            hex_to_linear(pal.patch_b),
            hex_to_linear(pal.point),
            hex_to_linear(pal.inner),
            hex_to_linear(pal.paw),
        ];
        for i in 0..8 {
            glUniform3f(self.u_fur_col[i], cols[i][0], cols[i][1], cols[i][2]);
        }
        glUniform4f(self.u_fur_pata, pal.stripes, pal.muzzle, pal.bib, pal.calico);
        glUniform4f(self.u_fur_patb, pal.tuxedo, pal.points, pal.inner_amt, pal.shade);
        glUniform4f(self.u_fur_bend, self.bend_x, self.bend_z, self.bend_squash, self.bend_swell);
        glUniform3f(self.u_fur_hrot, self.head_pitch, self.head_yaw, self.head_roll);

        // 5a) One-piece GPU-deformed mochi-pear cat body+head!
        let body_mv = m4_mul(&view, &cat_root);
        self.draw_fur_mesh(&self.m_body, &body_mv, &proj, 0.0);

        // 5b) Grounded side hind paws
        for s in [-1.0f32, 1.0] {
            let hp_m = m4_mul(
                &cat_root,
                &m4_trs_xyz(V3::new(s * 0.56, 0.065, 0.34), V3::new(0.0, s * 0.24, 0.0), V3::new(0.185, 0.11, 0.165)),
            );
            let hp_mv = m4_mul(&view, &hp_m);
            self.draw_fur_mesh(&self.m_paw, &hp_mv, &proj, 6.0);
        }

        // 5c) Compact rounded 3D Ears attached to head_world
        let head_world = self.head_world_mat();
        let cross = clamp(self.s_cross.x, 0.0, 1.0);
        let ear_state = self.s_ears.x;
        let act = self.idle_act;
        let act_u = act.map_or(0.0, |a| clamp((self.elapsed - a.t0) / a.dur, 0.0, 1.0));
        let ear_flick = match act {
            Some(a) if a.kind == IdleKind3D::Ear => (act_u * TAU).sin() * 0.22,
            _ => 0.0,
        };
        for s in [-1.0f32, 1.0] {
            let flick = match act {
                Some(a) if a.kind == IdleKind3D::Ear && (a.side * s > 0.0) => ear_flick,
                _ => 0.0,
            };
            let groom_p = if s < 0.0 { self.groom_ear_l } else { self.groom_ear_r };
            let fold = cross * 0.56 + groom_p * 0.52;
            let rz = -s * (0.06 + fold - ear_state * 0.28 + flick);
            let rx = -0.06 - cross * 0.14 - self.yawn_amt * 0.16;
            let ear_g = m4_trs_xyz(
                V3::new(s * (0.295 + cross * 0.06), 0.255 - cross * 0.045 - groom_p * 0.035, -0.015),
                V3::new(rx, 0.0, rz),
                V3::new(1.0, 1.04, 0.56),
            );
            let ear_mv = m4_mul(&view, &m4_mul(&head_world, &ear_g));
            self.draw_fur_mesh(&self.m_ear, &ear_mv, &proj, if s < 0.0 { 1.0 } else { 2.0 });
        }

        // 5d) Graceful dynamic 3D Tail
        let fluffy_mul = if pal.tail_fluffy { 1.38 } else { 1.0 };
        let tail_pts = self.tail_pts;
        self.tail_tube.update(
            |u| catmull_rom_eval(&tail_pts, u, false),
            |u| mix(0.068, 0.044, u) * fluffy_mul * (1.0 - 0.12 * (u * PI).sin()),
        );
        self.draw_fur_tube(&self.tail_tube, &view, &proj, 3.0);
        let tip_p = catmull_rom_eval(&tail_pts, 1.0, false);
        let tip_r = 0.044 * fluffy_mul;
        let tip_mv = m4_mul(&view, &m4_trs_xyz(tip_p, V3::default(), V3::new(tip_r, tip_r, tip_r)));
        self.draw_fur_mesh(&self.m_cap_end, &tip_mv, &proj, 3.0);

        // 5e) Sleek 3D Articulated Arms + Plush Paws
        for is_left in [true, false] {
            let paw = if is_left { self.paw_l } else { self.paw_r };
            let s = paw.side;
            let sh = self.attach_local(V3::new(s * 0.54, 0.78, 0.22));
            let hand = paw.pos;
            let tuck = paw.tuck_weight;
            let reach = sh.dist(hand);
            let flare = 1.0 - tuck * 0.85;
            let lift = mix(0.24, 0.06, clamp((reach - 0.85) / 0.85, 0.0, 1.0)) * (1.0 - tuck * 0.65);

            let c1 = sh.lerp(hand, 0.36).add(V3::new(s * 0.14 * flare, -0.06 + lift * 0.32, mix(0.18, 0.02, tuck)));
            let c2 = sh.lerp(hand, 0.72).add(V3::new(s * 0.05 * (1.0 - tuck), lift * 0.85, mix(0.12, 0.02, tuck)));
            let arm_r = move |u: f32| mix(0.118, 0.082, smoothstep(0.0, 0.88, u)) * mix(1.0, 0.76, tuck * (1.0 - u * 0.4));

            let part = if is_left { 4.0 } else { 5.0 };
            let tube = if is_left { &mut self.arm_l_tube } else { &mut self.arm_r_tube };
            tube.update(
                |u| {
                    let m = 1.0 - u;
                    let m2 = m * m;
                    let u2 = u * u;
                    V3::new(
                        m2 * m * sh.x + 3.0 * m2 * u * c1.x + 3.0 * m * u2 * c2.x + u2 * u * hand.x,
                        m2 * m * sh.y + 3.0 * m2 * u * c1.y + 3.0 * m * u2 * c2.y + u2 * u * hand.y,
                        m2 * m * sh.z + 3.0 * m2 * u * c1.z + 3.0 * m * u2 * c2.z + u2 * u * hand.z,
                    )
                },
                arm_r,
            );
            glUseProgram(self.p_fur);
            if is_left {
                self.draw_fur_tube(&self.arm_l_tube, &view, &proj, part);
            } else {
                self.draw_fur_tube(&self.arm_r_tube, &view, &proj, part);
            }
            // Start/end caps + sculpted plush paw
            let r0 = arm_r(0.0);
            let r1 = arm_r(1.0);
            let cs_mv = m4_mul(&view, &m4_trs_xyz(sh, V3::default(), V3::new(r0, r0, r0)));
            self.draw_fur_mesh(&self.m_cap_start, &cs_mv, &proj, part);
            let ce_mv = m4_mul(&view, &m4_trs_xyz(hand, V3::default(), V3::new(r1, r1, r1)));
            self.draw_fur_mesh(&self.m_cap_end, &ce_mv, &proj, part);

            let paw_sc = mix(1.0, 0.94, tuck);
            let paw_ry = (hand.x - c2.x).atan2((hand.z - c2.z).max(0.1)) * 0.42;
            let paw_m = m4_trs_xyz(
                V3::new(hand.x, hand.y - 0.010, hand.z + 0.014),
                V3::new(0.0, paw_ry, 0.0),
                V3::new(0.126 * paw_sc, 0.080 * paw_sc, 0.118 * paw_sc),
            );
            let paw_mv = m4_mul(&view, &paw_m);
            self.draw_fur_mesh(&self.m_paw, &paw_mv, &proj, 6.0);
        }

        // 6) 3D Red Collar + Swinging Golden Bell (with toward-eye lift so zero Z-fighting!)
        if self.collar_enabled {
            let cy = COLLAR_Y - 0.18 * clamp(self.head_pitch + 0.06, 0.0, 0.45);
            let s_rad = self.radius_at_y(cy) / self.collar_r.max(0.05);
            let w = Self::spine_weight(cy);
            let dw = (Self::spine_weight(cy + 0.01) - Self::spine_weight(cy - 0.01)) / 0.02;
            let tx = clamp((self.bend_z * dw).atan() * 0.45, -0.16, 0.16);
            let tz = clamp((-self.bend_x * dw).atan() * 0.45, -0.16, 0.16);
            let collar_local = m4_trs_xyz(
                V3::new(self.bend_x * w, cy * (1.0 - self.bend_squash * Self::sink_weight(cy)), self.bend_z * w),
                V3::new(tx, 0.0, tz),
                V3::new(s_rad, 1.0, s_rad),
            );
            let collar_world = m4_mul(&cat_root, &collar_local);
            let collar_mv = m4_mul(&view, &collar_world);
            self.draw_solid_mesh(&self.m_collar_band, &collar_mv, &proj, [1.0, 1.0, 1.0, 1.0], 0.055, 2.0, [0.0; 3], 0.0, 0.0);

            // Hanging golden bell
            let bell_pivot = m4_trs_xyz(
                V3::new(0.0, -0.012, (self.collar_r + 0.044) * Z_SCALE),
                V3::new(-tx, 0.0, -tz),
                V3::new(1.0, 1.0, 1.0),
            );
            let bell_hang = m4_translate(0.0, -(0.068 + 0.016), 0.0);
            let bell_mv = m4_mul(&view, &m4_mul(&collar_world, &m4_mul(&bell_pivot, &bell_hang)));
            self.draw_solid_mesh(&self.m_bell_ball, &bell_mv, &proj, [1.0, 1.0, 1.0, 1.0], 0.060, 1.0, [1.0, 0.92, 0.6], 0.35, 0.22);
            self.draw_solid_mesh(&self.m_bell_dark, &bell_mv, &proj, [1.0, 1.0, 1.0, 1.0], 0.068, 0.0, [0.0; 3], 0.0, 0.0);
            self.draw_solid_mesh(&self.m_bell_glint, &bell_mv, &proj, [1.0, 1.0, 1.0, 1.0], 0.070, 0.0, [0.0; 3], 0.0, 0.0);
        }

        // 7) Curved Surface-Conforming Face Features (Eyes, Whiskers, Nose, Mouth, Yawn)
        let head_mv = m4_mul(&view, &head_world);
        glEnable(GL_POLYGON_OFFSET_FILL);
        glPolygonOffset(-2.0, -2.0);

        // Blink / expression selection (exact catEngine3d.ts lines 3946-4062)
        let mut blink_close = 0.0f32;
        if self.elapsed >= self.next_blink {
            let bt = self.elapsed - self.next_blink;
            if bt < 0.14 {
                blink_close = ((bt / 0.14) * PI).sin();
            } else {
                self.next_blink = self.elapsed + 2.8 + self.rng.f32() * 3.8;
            }
        }
        if matches!(act, Some(a) if a.kind == IdleKind3D::SlowBlink) {
            blink_close = blink_close.max((act_u * PI).sin());
        }
        let yawn_close = (self.yawn_amt * 1.45).min(1.0);
        let stretch_close = (self.stretch_amt * 1.25).min(1.0);
        let groom_close = (self.groom_amt * 0.95).min(0.85);

        let is_sleep = self.sleep_amt > 0.45;
        let is_happy = !is_sleep && (yawn_close > 0.48 || stretch_close > 0.52);
        let is_squint = !is_sleep && !is_happy && groom_close > 0.48 && blink_close < 0.3;
        let is_blink = !is_sleep && !is_happy && !is_squint && blink_close > 0.58;
        let show_open_eye = !is_sleep && !is_happy && !is_squint && !is_blink;

        if show_open_eye {
            let lid_close = (blink_close * 0.8).max(self.doze_lid * 0.86);
            let iris_rx = 0.156f32;
            let iris_ry = (0.136 * (1.0 - lid_close)).max(0.018);
            let p_rx = clamp((0.064 + self.excite * 0.008) * (1.0 - cross * 0.32), 0.026, iris_rx - 0.018);
            let p_ry = clamp(0.094 * (1.0 - cross * 0.08), 0.034, iris_ry - 0.008);
            let max_tx = (iris_rx - p_rx - 0.012).max(0.020);
            let max_ty = (iris_ry - p_ry - 0.008).max(0.014);
            let px = clamp(self.s_gaze_x.x * max_tx, -max_tx, max_tx);
            let py = clamp(self.s_gaze_y.x * max_ty, -max_ty, max_ty);
            let eye_top = hex_to_linear(pal.eye_top);
            let eye_bot = hex_to_linear(pal.eye_bottom);
            let pup_c = hex_to_linear(pal.pupil);
            let lash_c = hex_to_linear(if pal.is_dark_fur { 0x0b0c10 } else { pal.lid });
            let typing_act = (self.elapsed - self.last_key_at) < 0.65;

            glDepthMask(0);
            glUseProgram(self.p_eye);
            glUniformMatrix4fv(self.u_eye_mv, 1, 0, head_mv.as_ptr());
            glUniformMatrix4fv(self.u_eye_proj, 1, 0, proj.as_ptr());
            glUniform2f(self.u_eye_scale, iris_rx / EYE_MAX_RX, iris_ry / EYE_MAX_RY);
            glUniform3f(self.u_eye_top, eye_top[0], eye_top[1], eye_top[2]);
            glUniform3f(self.u_eye_bot, eye_bot[0], eye_bot[1], eye_bot[2]);
            glUniform3f(self.u_eye_pupil, pup_c[0], pup_c[1], pup_c[2]);
            glUniform3f(self.u_eye_lash, lash_c[0], lash_c[1], lash_c[2]);
            glUniform2f(self.u_eye_pcenter, px / iris_rx, py / iris_ry);
            glUniform2f(self.u_eye_prad, p_rx / iris_rx, p_ry / iris_ry);
            glUniform1f(self.u_eye_cross, cross);
            glUniform1f(self.u_eye_shine, if pal.eye_catchlight { 1.0 } else { 0.0 });
            glUniform1f(self.u_eye_limbal, if pal.is_dark_fur { 0.22 } else { 0.56 });

            for (s, m) in [(-1.0f32, &self.m_eye_l), (1.0f32, &self.m_eye_r)] {
                glUniform1f(self.u_eye_side, s);
                glUniform1f(self.u_eye_tilt, s * -(0.06 + if typing_act { 0.06 } else { 0.0 }));
                glBindBuffer(GL_ARRAY_BUFFER, m.vbo);
                glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, m.ibo);
                glEnableVertexAttribArray(self.a_eye_pos);
                glVertexAttribPointer(self.a_eye_pos, 3, GL_FLOAT, 0, 20, std::ptr::null());
                glEnableVertexAttribArray(self.a_eye_uv);
                glVertexAttribPointer(self.a_eye_uv, 2, GL_FLOAT, 0, 20, 12 as *const c_void);
                glDrawElements(GL_TRIANGLES, m.idx_count, GL_UNSIGNED_SHORT, std::ptr::null());
                glDisableVertexAttribArray(self.a_eye_uv);
                glDisableVertexAttribArray(self.a_eye_pos);
                glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, 0);
            }
            glDepthMask(1);
        } else {
            let lc = hex_to_linear(if is_squint { pal.squint_line } else { pal.lid });
            let (ml, mr) = if is_happy {
                (&self.m_happy_l, &self.m_happy_r)
            } else if is_squint {
                (&self.m_squint_l, &self.m_squint_r)
            } else {
                (&self.m_closed_l, &self.m_closed_r)
            };
            self.draw_solid_mesh(ml, &head_mv, &proj, [lc[0], lc[1], lc[2], 1.0], 0.0, 0.0, [0.0; 3], 0.0, 0.0);
            self.draw_solid_mesh(mr, &head_mv, &proj, [lc[0], lc[1], lc[2], 1.0], 0.0, 0.0, [0.0; 3], 0.0, 0.0);
        }

        // Whiskers (translucent)
        let wc = hex_to_linear(pal.whisker);
        glDepthMask(0);
        self.draw_solid_mesh(&self.m_whiskers, &head_mv, &proj, [wc[0], wc[1], wc[2], pal.whisker_alpha], 0.0, 0.0, [0.0; 3], 0.0, 0.0);
        glDepthMask(1);

        // Nose & Mouth (for non-black skins)
        if let Some(nh) = pal.nose {
            let nc = hex_to_linear(nh);
            let nm = m4_mul(&head_mv, &m4_translate(0.0, self.yawn_amt * 0.014, 0.0));
            self.draw_solid_mesh(&self.m_nose, &nm, &proj, [nc[0], nc[1], nc[2], 1.0], 0.0, 0.0, [0.0; 3], 0.0, 0.0);
        }
        if self.yawn_amt < 0.18 {
            if let Some(mh) = pal.mouth {
                let mc = hex_to_linear(mh);
                self.draw_solid_mesh(&self.m_mouth, &head_mv, &proj, [mc[0], mc[1], mc[2], 1.0], 0.0, 0.0, [0.0; 3], 0.0, 0.0);
            }
        }
        if self.yawn_amt > 0.04 {
            let y = self.yawn_amt.min(1.0);
            let yz = self.radius_at_y(HEAD_CY - 0.092) * Z_SCALE + 0.032;
            let ym = m4_mul(
                &head_mv,
                &m4_trs_xyz(V3::new(0.0, -0.092, yz), V3::new(0.14, 0.0, 0.0), V3::new(0.45 + 0.55 * y, 0.14 + 0.86 * y, 1.0)),
            );
            self.draw_solid_mesh(&self.m_yawn_outer, &ym, &proj, [1.0, 1.0, 1.0, 1.0], 0.0, 0.0, [0.0; 3], 0.0, 0.0);
            self.draw_solid_mesh(&self.m_yawn_tongue, &ym, &proj, [1.0, 1.0, 1.0, 1.0], 0.0, 0.0, [0.0; 3], 0.0, 0.0);
        }

        glDisable(GL_POLYGON_OFFSET_FILL);

        // 8) Sculpted 3D Gaming Headset (auto-equipped when 3.5mm headphones plugged in!)
        let hs_val = clamp(self.s_headset.x, 0.0, 1.18);
        if hs_val > 0.015 {
            let settled = hs_val.min(1.0);
            let drop_y = (1.0 - settled) * 0.42;
            let sc = mix(0.84, 1.0, settled) + (hs_val - 1.0).max(0.0) * 0.14;
            let hs_local = m4_trs_xyz(V3::new(0.0, drop_y, 0.0), V3::default(), V3::new(sc, sc, sc));
            let hs_mv = m4_mul(&head_mv, &hs_local);

            let c_shell = hex_to_linear(0x242934);
            let c_pad = hex_to_linear(0x384050);
            let c_metal = hex_to_linear(0xa2afc4);
            let r_shell = hex_to_linear(0x8da4c9);
            let r_pad = hex_to_linear(0x7f8da6);
            let r_metal = hex_to_linear(0xe6f0ff);

            self.draw_solid_mesh(&self.m_hs_shell, &hs_mv, &proj, [c_shell[0], c_shell[1], c_shell[2], 1.0], 0.0, 1.0, r_shell, 0.28, 0.28);
            self.draw_solid_mesh(&self.m_hs_pad, &hs_mv, &proj, [c_pad[0], c_pad[1], c_pad[2], 1.0], 0.0, 1.0, r_pad, 0.12, 0.16);
            self.draw_solid_mesh(&self.m_hs_metal, &hs_mv, &proj, [c_metal[0], c_metal[1], c_metal[2], 1.0], 0.0, 1.0, r_metal, 0.58, 0.34);

            // Breathing neon-lime <-> electric-cyan RGB earcup LEDs + cyan mic LED
            let rgb_mix = 0.5 + 0.5 * (self.elapsed * 2.3 + self.excite * 2.0).sin();
            let pulse = 0.88 + 0.12 * (self.elapsed * 5.2).sin() + self.excite * 0.16;
            let lr = clamp(mix(0.83, 0.24, rgb_mix * 0.58) * pulse, 0.0, 1.0).powf(2.2);
            let lg = clamp(mix(0.96, 0.95, rgb_mix * 0.58) * pulse, 0.0, 1.0).powf(2.2);
            let lb = clamp(mix(0.24, 0.92, rgb_mix * 0.58) * pulse, 0.0, 1.0).powf(2.2);
            self.draw_solid_mesh(&self.m_hs_led, &hs_mv, &proj, [lr, lg, lb, 1.0], 0.0, 0.0, [0.0; 3], 0.0, 0.0);

            let mp = 0.78 + 0.22 * (self.elapsed * 3.8).sin();
            let mr = (0.22 * mp).powf(2.2);
            let mg = (0.97 * mp).powf(2.2);
            let mb = (0.82 * mp).powf(2.2);
            self.draw_solid_mesh(&self.m_hs_mic_led, &hs_mv, &proj, [mr, mg, mb, 1.0], 0.0, 0.0, [0.0; 3], 0.0, 0.0);
        }
    }
}
