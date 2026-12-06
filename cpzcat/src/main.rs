// cpzcat — KuroCat's plush seat cat on the Cardputer Zero's 320x170 panel.
//
// The CPZ has no compositor on its panel: a native app owns /dev/fb0 (RGB565)
// and pushes frames itself (same contract FilmBox uses). So this app renders
// with VC4/GLES2 into an offscreen pbuffer, converts to RGB565 and memcpy's the
// panel buffer. While it owns the panel it SIGSTOPs the desktop helpers
// (wf-panel-pi / pcmanfm / a non-ancestor APPLaunch) so their clock repaints do
// not flicker over the cat, and SIGCONTs them on exit.
//
// Modes: --mode 2d (flat sprite) | --mode 3d (relief mesh in a perspective stage)
// Assets are pre-baked (see bake.py): raw RGBA + float mesh, no decoders needed.
//
// All sprites are PREMULTIPLIED RGBA -> blend (ONE, 1-SRC_ALPHA).

use std::env;
use std::fs;
use std::io::{self, Read};
use std::os::raw::{c_char, c_int, c_uint, c_void};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Instant;

mod cat2d;

// ------------------------------------------------------------------- FFI
type EGLDisplay = *mut c_void;
type EGLConfig = *mut c_void;
type EGLSurface = *mut c_void;
type EGLContext = *mut c_void;

extern "C" {
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn mmap(addr: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, off: i64)
        -> *mut c_void;
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn getpid() -> c_int;

    fn eglGetDisplay(d: *mut c_void) -> EGLDisplay;
    fn eglGetProcAddress(name: *const c_char) -> *mut c_void;
    fn eglInitialize(d: EGLDisplay, major: *mut c_int, minor: *mut c_int) -> c_uint;
    fn eglChooseConfig(
        d: EGLDisplay,
        attribs: *const c_int,
        configs: *mut EGLConfig,
        n: c_int,
        num: *mut c_int,
    ) -> c_uint;
    fn eglCreatePbufferSurface(d: EGLDisplay, cfg: EGLConfig, attribs: *const c_int) -> EGLSurface;
    fn eglCreateContext(
        d: EGLDisplay,
        cfg: EGLConfig,
        share: EGLContext,
        attribs: *const c_int,
    ) -> EGLContext;
    fn eglMakeCurrent(d: EGLDisplay, draw: EGLSurface, read: EGLSurface, ctx: EGLContext) -> c_uint;
    fn eglQueryString(d: EGLDisplay, name: c_int) -> *const c_char;

    fn glGetString(name: c_uint) -> *const u8;
    fn glViewport(x: c_int, y: c_int, w: c_int, h: c_int);
    fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    fn glClear(mask: c_uint);
    fn glEnable(cap: c_uint);
    fn glDisable(cap: c_uint);
    fn glBlendFunc(s: c_uint, d: c_uint);
    fn glDepthFunc(f: c_uint);
    fn glGenTextures(n: c_int, t: *mut c_uint);
    fn glBindTexture(target: c_uint, t: c_uint);
    fn glActiveTexture(unit: c_uint);
    fn glTexImage2D(
        target: c_uint,
        level: c_int,
        internal: c_int,
        w: c_int,
        h: c_int,
        border: c_int,
        format: c_uint,
        ty: c_uint,
        pixels: *const c_void,
    );
    fn glTexParameteri(target: c_uint, pname: c_uint, param: c_int);
    fn glGenBuffers(n: c_int, b: *mut c_uint);
    fn glBindBuffer(target: c_uint, b: c_uint);
    fn glBufferData(target: c_uint, size: isize, data: *const c_void, usage: c_uint);
    fn glEnableVertexAttribArray(i: c_uint);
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
    fn glUniform1f(loc: c_int, v: f32);
    fn glUniform1i(loc: c_int, v: c_int);
    fn glUniform3f(loc: c_int, a: f32, b: f32, c: f32);
    fn glUniform4f(loc: c_int, a: f32, b: f32, c: f32, d: f32);
    fn glUniformMatrix4fv(loc: c_int, n: c_int, tr: u8, v: *const f32);
    fn glDrawElements(mode: c_uint, count: c_int, ty: c_uint, idx: *const c_void);
    fn glDrawArrays(mode: c_uint, first: c_int, count: c_int);
    fn glReadPixels(x: c_int, y: c_int, w: c_int, h: c_int, fmt: c_uint, ty: c_uint, px: *mut c_void);
}

// ------------------------------------------------------------------ consts
const GL_TEXTURE_2D: c_uint = 0x0DE1;
const GL_RGBA: c_uint = 0x1908;
const GL_UNSIGNED_BYTE: c_uint = 0x1401;
const GL_UNSIGNED_SHORT: c_uint = 0x1403;
const GL_FLOAT: c_uint = 0x1406;
const GL_TEXTURE_MIN_FILTER: c_uint = 0x2801;
const GL_TEXTURE_MAG_FILTER: c_uint = 0x2800;
const GL_TEXTURE_WRAP_S: c_uint = 0x2802;
const GL_TEXTURE_WRAP_T: c_uint = 0x2803;
const GL_LINEAR: c_int = 0x2601;
const GL_CLAMP_TO_EDGE: c_int = 0x812F;
const GL_ARRAY_BUFFER: c_uint = 0x8892;
const GL_ELEMENT_ARRAY_BUFFER: c_uint = 0x8893;
const GL_STATIC_DRAW: c_uint = 0x88E4;
const GL_DYNAMIC_DRAW: c_uint = 0x88E8;
const GL_TRIANGLES: c_uint = 0x0004;
const GL_COLOR_BUFFER_BIT: c_uint = 0x4000;
const GL_DEPTH_BUFFER_BIT: c_uint = 0x0100;
const GL_DEPTH_TEST: c_uint = 0x0B71;
const GL_BLEND: c_uint = 0x0BE2;
const GL_ONE: c_uint = 1;
const GL_ONE_MINUS_SRC_ALPHA: c_uint = 0x0303;
const GL_LEQUAL: c_uint = 0x0203;
const GL_VERTEX_SHADER: c_uint = 0x8B31;
const GL_FRAGMENT_SHADER: c_uint = 0x8B30;
const GL_COMPILE_STATUS: c_uint = 0x8B81;
const GL_LINK_STATUS: c_uint = 0x8B82;
const GL_TEXTURE0: c_uint = 0x84C0;

const EGL_SURFACE_TYPE: c_int = 0x3033;
const EGL_PBUFFER_BIT: c_int = 0x0001;
const EGL_RED_SIZE: c_int = 0x3024;
const EGL_GREEN_SIZE: c_int = 0x3023;
const EGL_BLUE_SIZE: c_int = 0x3022;
const EGL_RENDERABLE_TYPE: c_int = 0x3040;
const EGL_OPENGL_ES2_BIT: c_int = 0x0004;
const EGL_DEPTH_SIZE: c_int = 0x3025;
const EGL_NONE: c_int = 0x3038;
const EGL_WIDTH: c_int = 0x3057;
const EGL_HEIGHT: c_int = 0x3056;
const EGL_CONTEXT_CLIENT_VERSION: c_int = 0x3098;

const W: i32 = 320;
const H: i32 = 170;
const FB_BYTES: usize = (W as usize) * (H as usize) * 2;

const PROT_RW: c_int = 3;
const MAP_SHARED: c_int = 1;
const SIGCONT: c_int = 18;
const SIGSTOP: c_int = 19;

// -------------------------------------------------------------------- math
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

fn m4_translate(x: f32, y: f32, z: f32) -> M4 {
    let mut m = m4_id();
    m[12] = x;
    m[13] = y;
    m[14] = z;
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

fn m4_scale(x: f32, y: f32, z: f32) -> M4 {
    let mut m = m4_id();
    m[0] = x;
    m[5] = y;
    m[10] = z;
    m
}

// ------------------------------------------------------------------ assets
struct Scene {
    body_w: u32,
    body_h: u32,
    tail_w: u32,
    tail_h: u32,
    tail_dx: f32,
    tail_dy: f32,
    feet_x: f32,
    feet_y: f32,
}

fn load_scene(path: &str) -> Scene {
    let txt = fs::read_to_string(path).expect("scene.txt");
    let mut sc = Scene {
        body_w: 1,
        body_h: 1,
        tail_w: 1,
        tail_h: 1,
        tail_dx: 0.0,
        tail_dy: 0.0,
        feet_x: 160.0,
        feet_y: 164.0,
    };
    for line in txt.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 2 {
            continue;
        }
        match f[0] {
            "body_size" => {
                sc.body_w = f[1].parse().unwrap();
                sc.body_h = f[2].parse().unwrap();
            }
            "tail_size" => {
                sc.tail_w = f[1].parse().unwrap();
                sc.tail_h = f[2].parse().unwrap();
            }
            "tail_offset" => {
                sc.tail_dx = f[1].parse().unwrap();
                sc.tail_dy = f[2].parse().unwrap();
            }
            "feet_x" => sc.feet_x = f[1].parse().unwrap(),
            "feet_y" => sc.feet_y = f[1].parse().unwrap(),
            _ => {}
        }
    }
    sc
}

struct Mesh {
    verts: Vec<f32>,
    idx: Vec<u16>,
}

fn load_mesh(path: &str) -> Mesh {
    let b = fs::read(path).expect("body.mesh");
    let nv = u32::from_le_bytes(b[0..4].try_into().unwrap()) as usize;
    let ni = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
    let mut verts = Vec::with_capacity(nv * 8);
    for i in 0..nv * 8 {
        let o = 8 + i * 4;
        verts.push(f32::from_le_bytes(b[o..o + 4].try_into().unwrap()));
    }
    let ib = 8 + nv * 8 * 4;
    let mut idx = Vec::with_capacity(ni);
    for i in 0..ni {
        let o = ib + i * 2;
        idx.push(u16::from_le_bytes(b[o..o + 2].try_into().unwrap()));
    }
    Mesh { verts, idx }
}

// --------------------------------------------------------------- GL helpers
unsafe fn compile(ty: c_uint, src: &str) -> c_uint {
    let s = glCreateShader(ty);
    let c = std::ffi::CString::new(src).unwrap();
    let p = c.as_ptr();
    glShaderSource(s, 1, &p, std::ptr::null());
    glCompileShader(s);
    let mut ok = 0;
    glGetShaderiv(s, GL_COMPILE_STATUS, &mut ok);
    if ok == 0 {
        let mut log = [0u8; 2048];
        glGetShaderInfoLog(s, 2048, std::ptr::null_mut(), log.as_mut_ptr() as *mut c_char);
        let msg = std::ffi::CStr::from_ptr(log.as_ptr() as *const c_char)
            .to_string_lossy()
            .into_owned();
        panic!("shader compile failed: {msg}\n{src}");
    }
    s
}

unsafe fn program(vs: &str, fs: &str) -> c_uint {
    let p = glCreateProgram();
    glAttachShader(p, compile(GL_VERTEX_SHADER, vs));
    glAttachShader(p, compile(GL_FRAGMENT_SHADER, fs));
    glLinkProgram(p);
    let mut ok = 0;
    glGetProgramiv(p, GL_LINK_STATUS, &mut ok);
    if ok == 0 {
        let mut log = [0u8; 2048];
        glGetProgramInfoLog(p, 2048, std::ptr::null_mut(), log.as_mut_ptr() as *mut c_char);
        let msg = std::ffi::CStr::from_ptr(log.as_ptr() as *const c_char)
            .to_string_lossy()
            .into_owned();
        panic!("link failed: {msg}");
    }
    p
}

unsafe fn tex_from(w: u32, h: u32, px: &[u8]) -> c_uint {
    let mut t = 0u32;
    glGenTextures(1, &mut t);
    glBindTexture(GL_TEXTURE_2D, t);
    glTexImage2D(
        GL_TEXTURE_2D,
        0,
        GL_RGBA as c_int,
        w as c_int,
        h as c_int,
        0,
        GL_RGBA,
        GL_UNSIGNED_BYTE,
        px.as_ptr() as *const c_void,
    );
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    t
}

fn loc(p: c_uint, n: &str) -> i32 {
    let c = std::ffi::CString::new(n).unwrap();
    unsafe { glGetUniformLocation(p, c.as_ptr()) }
}

fn attr(p: c_uint, n: &str) -> u32 {
    let c = std::ffi::CString::new(n).unwrap();
    unsafe { glGetAttribLocation(p, c.as_ptr()) as u32 }
}

fn m4_look(eye: (f32, f32, f32), center: (f32, f32, f32), up: (f32, f32, f32)) -> M4 {
    let f = (center.0 - eye.0, center.1 - eye.1, center.2 - eye.2);
    let l = (f.0 * f.0 + f.1 * f.1 + f.2 * f.2).sqrt();
    let f = (f.0 / l, f.1 / l, f.2 / l);
    let s = (
        f.1 * up.2 - f.2 * up.1,
        f.2 * up.0 - f.0 * up.2,
        f.0 * up.1 - f.1 * up.0,
    );
    let l = (s.0 * s.0 + s.1 * s.1 + s.2 * s.2).sqrt();
    let s = (s.0 / l, s.1 / l, s.2 / l);
    let v = (
        s.1 * f.2 - s.2 * f.1,
        s.2 * f.0 - s.0 * f.2,
        s.0 * f.1 - s.1 * f.0,
    );
    let mut m = m4_id();
    m[0] = s.0;
    m[4] = s.1;
    m[8] = s.2;
    m[12] = -(s.0 * eye.0 + s.1 * eye.1 + s.2 * eye.2);
    m[1] = v.0;
    m[5] = v.1;
    m[9] = v.2;
    m[13] = -(v.0 * eye.0 + v.1 * eye.1 + v.2 * eye.2);
    m[2] = -f.0;
    m[6] = -f.1;
    m[10] = -f.2;
    m[14] = f.0 * eye.0 + f.1 * eye.1 + f.2 * eye.2;
    m
}

fn push_ground_quad(v: &mut Vec<f32>, cx: f32, cz: f32, w: f32, d: f32, y: f32, ang: f32) {
    let (s, c) = ang.sin_cos();
    let hw = w * 0.5;
    let hd = d * 0.5;
    for (x, z, u, vv) in [
        (-hw, -hd, 0.0f32, 0.0f32),
        (hw, -hd, 1.0, 0.0),
        (hw, hd, 1.0, 1.0),
        (-hw, hd, 0.0, 1.0),
    ] {
        v.extend_from_slice(&[cx + x * c - z * s, y, cz + x * s + z * c, u, vv]);
    }
}

fn push_quad(v: &mut Vec<f32>, cx: f32, cy: f32, w: f32, h: f32, z: f32, ang: f32) {
    let (s, c) = ang.sin_cos();
    let hw = w * 0.5;
    let hh = h * 0.5;
    for (x, y, u, vv) in [
        (-hw, -hh, 0.0f32, 1.0f32),
        (hw, -hh, 1.0, 1.0),
        (hw, hh, 1.0, 0.0),
        (-hw, hh, 0.0, 0.0),
    ] {
        v.extend_from_slice(&[cx + x * c - y * s, cy + x * s + y * c, z, u, vv]);
    }
}

// --------------------------------------------------------- desktop helpers
#[allow(dead_code)]
struct HeldPids(Vec<i32>);

impl Drop for HeldPids {
    fn drop(&mut self) {
        for &p in &self.0 {
            unsafe { kill(p, SIGCONT) };
        }
    }
}

/// The launcher pauses itself while a foreign process owns /dev/fb0 and can end
/// up stopped after we exit; nudge it back with SIGCONT (no-op when running).
fn resume_launcher_once() {
    let me = unsafe { getpid() };
    let mut anc = std::collections::HashSet::new();
    let mut cur = me;
    for _ in 0..32 {
        anc.insert(cur);
        if cur <= 1 {
            break;
        }
        let st = fs::read_to_string(format!("/proc/{cur}/status")).unwrap_or_default();
        let mut ppid = 0;
        for line in st.lines() {
            if let Some(rest) = line.strip_prefix("PPid:") {
                ppid = rest.trim().parse().unwrap_or(0);
                break;
            }
        }
        if ppid <= 1 {
            break;
        }
        cur = ppid;
    }
    for e in fs::read_dir("/proc").into_iter().flatten().flatten() {
        let pid: i32 = match e.file_name().to_string_lossy().parse() {
            Ok(p) => p,
            Err(_) => continue,
        };
        if anc.contains(&pid) {
            continue;
        }
        let cmd = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        let st = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        if String::from_utf8_lossy(&cmd).contains("APPLaunch")
            && st.contains("State:\tT")
        {
            unsafe {
                kill(pid, SIGCONT);
            }
        }
    }
}

// -------------------------------------------------------------------- main
fn main() {
    let args: Vec<String> = env::args().collect();
    let mut mode: &str = "3d";
    let mut dir = "assets".to_string();
    let mut seconds = 0.0f32;
    let mut fps_cap = 33.0f32;
    let mut pause_desktop = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--mode" if i + 1 < args.len() => {
                mode = if args[i + 1] == "2d" { "2d" } else { "3d" };
                i += 1;
            }
            "--dir" if i + 1 < args.len() => {
                dir = args[i + 1].clone();
                i += 1;
            }
            "--seconds" if i + 1 < args.len() => {
                seconds = args[i + 1].parse().unwrap_or(0.0);
                i += 1;
            }
            "--pause-desktop" => {
                pause_desktop = true;
            }
            "--fps" if i + 1 < args.len() => {
                fps_cap = args[i + 1].parse().unwrap_or(33.0);
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }

    let sc = load_scene(&format!("{dir}/scene.txt"));
    let body_px = fs::read(format!("{dir}/body.rgba")).expect("body.rgba");
    let tail_px = fs::read(format!("{dir}/tail.rgba")).expect("tail.rgba");
    let mesh = load_mesh(&format!("{dir}/body.mesh"));

    let keys = Arc::new(AtomicU32::new(0));
    {
        let k = keys.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 64];
            let mut stdin = io::stdin();
            loop {
                match stdin.read(&mut buf) {
                    Ok(0) => std::thread::sleep(std::time::Duration::from_millis(100)),
                    Ok(n) => {
                        k.fetch_add(n as u32, Ordering::Relaxed);
                    }
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
                }
            }
        });
    }

    // key events from cpzbtkbd (unix datagram); stdin above stays as a fallback
    {
        let k = keys.clone();
        std::thread::spawn(move || {
            let path = "/tmp/cpzcat.keys";
            let _ = std::fs::remove_file(path);
            match std::os::unix::net::UnixDatagram::bind(path) {
                Ok(sock) => {
                    let mut buf = [0u8; 64];
                    loop {
                        match sock.recv(&mut buf) {
                            Ok(n) => {
                                k.fetch_add(n as u32, Ordering::Relaxed);
                            }
                            Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
                        }
                    }
                }
                Err(e) => eprintln!("key socket bind failed: {e}"),
            }
        });
    }

    // NOTE: the SIGSTOP-the-launcher trick was dropped -- if this process is ever
    // killed, the desktop stays frozen. The launcher only repaints a small area.
    let _ = pause_desktop;
    std::thread::spawn(|| loop {
        resume_launcher_once();
        std::thread::sleep(std::time::Duration::from_millis(1500));
    });

    // --- framebuffer
    let fb_path = std::ffi::CString::new("/dev/fb0").unwrap();
    let fb = unsafe { open(fb_path.as_ptr(), 2) }; // O_RDWR
    if fb < 0 {
        eprintln!("cannot open /dev/fb0");
        std::process::exit(3);
    }
    let fb_mem = unsafe { mmap(std::ptr::null_mut(), 110592, PROT_RW, MAP_SHARED, fb, 0) };
    if fb_mem.is_null() || fb_mem as isize == -1 {
        eprintln!("mmap /dev/fb0 failed");
        std::process::exit(3);
    }
    let fb_slice = unsafe { std::slice::from_raw_parts_mut(fb_mem as *mut u8, FB_BYTES) };

    unsafe {
        // --- EGL surfaceless + pbuffer
        let getpd: Option<unsafe extern "C" fn(c_uint, *mut c_void, *const c_int) -> EGLDisplay> =
            std::mem::transmute(eglGetProcAddress(
                b"eglGetPlatformDisplayEXT\0".as_ptr() as *const c_char
            ));
        let dpy = match getpd {
            Some(f) => f(0x31DD, std::ptr::null_mut(), std::ptr::null()), // EGL_PLATFORM_SURFACELESS_MESA
            None => eglGetDisplay(std::ptr::null_mut()),
        };
        let (mut maj, mut min) = (0, 0);
        if eglInitialize(dpy, &mut maj, &mut min) == 0 {
            eprintln!("eglInitialize failed");
            std::process::exit(3);
        }
        let cfg_attribs = [
            EGL_SURFACE_TYPE,
            EGL_PBUFFER_BIT,
            EGL_RED_SIZE,
            8,
            EGL_GREEN_SIZE,
            8,
            EGL_BLUE_SIZE,
            8,
            EGL_DEPTH_SIZE,
            16,
            EGL_RENDERABLE_TYPE,
            EGL_OPENGL_ES2_BIT,
            EGL_NONE,
        ];
        let mut cfg: EGLConfig = std::ptr::null_mut();
        let mut n = 0;
        eglChooseConfig(dpy, cfg_attribs.as_ptr(), &mut cfg, 1, &mut n);
        if n < 1 {
            eprintln!("no EGL config");
            std::process::exit(3);
        }
        let pb_attribs = [EGL_WIDTH, W * 2, EGL_HEIGHT, H * 2, EGL_NONE];
        let surf = eglCreatePbufferSurface(dpy, cfg, pb_attribs.as_ptr());
        let ca = [EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE];
        let ctx = eglCreateContext(dpy, cfg, std::ptr::null_mut(), ca.as_ptr());
        if surf.is_null() || ctx.is_null() || eglMakeCurrent(dpy, surf, surf, ctx) == 0 {
            eprintln!("egl surface/context failed");
            std::process::exit(3);
        }
        let renderer = std::ffi::CStr::from_ptr(glGetString(0x1F01) as *const c_char)
            .to_string_lossy()
            .into_owned();
        let eglv = std::ffi::CStr::from_ptr(eglQueryString(dpy, 0x3054) as *const c_char)
            .to_string_lossy()
            .into_owned();
        eprintln!("cpzcat: {renderer} | EGL {eglv} | mode={mode} fps_cap={fps_cap}");

        // --- programs
        let p_sprite = program(
            "attribute vec3 aPos; attribute vec2 aUV; uniform mat4 uVP; uniform mat4 uModel;
             varying vec2 vUV;
             void main(){ vUV = aUV; gl_Position = uVP * uModel * vec4(aPos, 1.0); }",
            "precision mediump float; varying vec2 vUV; uniform sampler2D uTex; uniform vec4 uTint;
             void main(){ gl_FragColor = texture2D(uTex, vUV) * uTint; }",
        );
        let p_relief = program(
            "attribute vec3 aPos; attribute vec3 aNrm; attribute vec2 aUV;
             uniform mat4 uVP; uniform mat4 uModel; varying vec3 vN; varying vec3 vP;
             varying vec2 vUV;
             void main(){ vec4 wp = uModel * vec4(aPos,1.0); vP = wp.xyz;
                          vN = mat3(uModel) * aNrm; vUV = aUV; gl_Position = uVP * wp; }",
            "precision highp float; varying vec3 vN; varying vec3 vP; varying vec2 vUV;
             uniform sampler2D uTex; uniform vec3 uLight; uniform vec4 uTint;
             void main(){
                 vec4 t = texture2D(uTex, vUV);
                 if (t.a < 0.02) discard;
                 vec3 N = normalize(vN);
                 vec3 V = normalize(vec3(0.0, 0.0, 1.0) - vP);
                 float d = dot(N, uLight);
                 float band = 0.55 + 0.45 * smoothstep(-0.3, 0.8, d);
                 float rim = pow(1.0 - max(dot(N, V), 0.0), 3.0) * 0.18;
                 vec3 col = t.rgb * band + vec3(0.55, 0.66, 0.95) * rim * t.a + t.rgb * 0.12;
                 gl_FragColor = vec4(col, t.a) * uTint;
             }",
        );
        let p_shadow = program(
            "attribute vec3 aPos; attribute vec2 aUV; uniform mat4 uVP; uniform mat4 uModel;
             varying vec2 vUV;
             void main(){ vUV = aUV; gl_Position = uVP * uModel * vec4(aPos,1.0); }",
            "precision mediump float; varying vec2 vUV; uniform vec4 uTint;
             void main(){
                 float r = length((vUV - 0.5) * 2.0);
                 float a = smoothstep(1.0, 0.05, r);
                 gl_FragColor = vec4(0.0, 0.0, 0.0, a * uTint.a);
             }",
        );

        let p_bg = program(
            "attribute vec3 aPos; attribute vec2 aUV; varying vec2 vUV;
             void main(){ vUV = aUV; gl_Position = vec4(aPos.xy, 0.0, 1.0); }",
            "precision mediump float; varying vec2 vUV;
             void main(){
                 float t = clamp(vUV.y, 0.0, 1.0);
                 vec3 top = vec3(0.075, 0.085, 0.135);
                 vec3 bot = vec3(0.020, 0.022, 0.035);
                 gl_FragColor = vec4(mix(bot, top, t), 1.0);
             }",
        );
        let a_bg = (attr(p_bg, "aPos"), attr(p_bg, "aUV"));
        let p_flat = program(
            "attribute vec2 aPos; uniform mat4 uVP;
             void main(){ gl_Position = uVP * vec4(aPos, 0.0, 1.0); }",
            "precision mediump float; uniform vec4 uColor;
             void main(){ gl_FragColor = vec4(uColor.rgb * uColor.a, uColor.a); }",
        );
        let u_flat_vp = loc(p_flat, "uVP");
        let u_flat_col = loc(p_flat, "uColor");
        let a_flat = (attr(p_flat, "aPos"), 0u32);
        let u_sprite = (
            loc(p_sprite, "uVP"),
            loc(p_sprite, "uModel"),
            loc(p_sprite, "uTint"),
            loc(p_sprite, "uTex"),
        );
        let u_relief = (
            loc(p_relief, "uVP"),
            loc(p_relief, "uModel"),
            loc(p_relief, "uTint"),
            loc(p_relief, "uTex"),
            loc(p_relief, "uLight"),
        );
        let u_shadow = (loc(p_shadow, "uVP"), loc(p_shadow, "uModel"), loc(p_shadow, "uTint"));
        let a_sprite = (attr(p_sprite, "aPos"), attr(p_sprite, "aUV"));
        let a_relief = (attr(p_relief, "aPos"), attr(p_relief, "aNrm"), attr(p_relief, "aUV"));
        let a_shadow = (attr(p_shadow, "aPos"), attr(p_shadow, "aUV"));

        let tex_body = tex_from(sc.body_w, sc.body_h, &body_px);
        let tex_tail = tex_from(sc.tail_w, sc.tail_h, &tail_px);

        let mut vbo_mesh = 0u32;
        let mut ibo_mesh = 0u32;
        glGenBuffers(1, &mut vbo_mesh);
        glBindBuffer(GL_ARRAY_BUFFER, vbo_mesh);
        glBufferData(
            GL_ARRAY_BUFFER,
            (mesh.verts.len() * 4) as isize,
            mesh.verts.as_ptr() as *const c_void,
            GL_STATIC_DRAW,
        );
        glGenBuffers(1, &mut ibo_mesh);
        glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, ibo_mesh);
        glBufferData(
            GL_ELEMENT_ARRAY_BUFFER,
            (mesh.idx.len() * 2) as isize,
            mesh.idx.as_ptr() as *const c_void,
            GL_STATIC_DRAW,
        );
        glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, 0);

        let mut vbo_quad = 0u32;
        glGenBuffers(1, &mut vbo_quad);
        let quad_idx: [u16; 6] = [0, 1, 2, 0, 2, 3];

        glEnable(GL_BLEND);
        glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);

        let d: f32 = 900.0;
        let fovy = 2.0 * ((H as f32 * 0.5) / d).atan();
        let proj = m4_persp(fovy, W as f32 / H as f32, 1.0, 4000.0);
        let view = m4_look((0.0, 58.0, d), (0.0, 6.0, 0.0), (0.0, 1.0, 0.0));
        let vp3d = m4_mul(&proj, &view);
        let mut vp2d = m4_id();
        vp2d[0] = 2.0 / W as f32;
        vp2d[5] = 2.0 / H as f32;

        let feet = m4_translate(sc.feet_x - W as f32 * 0.5, H as f32 * 0.5 - sc.feet_y, 0.0);

        let mut rgba = vec![0u8; (W * 2 * H * 2 * 4) as usize];
        let frame_dt = std::time::Duration::from_secs_f32(1.0 / fps_cap);
        let start = Instant::now();
        let mut last = Instant::now();
        let mut last_keys = keys.load(Ordering::Relaxed);
        let mut pulse = 0.0f32;
        let mut frames: u32 = 0;
        let mut fps_t = Instant::now();

        loop {
            let t = start.elapsed().as_secs_f32();
            let k = keys.load(Ordering::Relaxed);
            if k != last_keys {
                pulse = (pulse + 0.55 * ((k - last_keys) as f32).min(3.0)).min(1.0);
                last_keys = k;
            }
            pulse *= 0.92;

            let breath = (t * 6.28318 * 0.5).sin();
            let yaw = 0.075 * (t * 6.28318 * 0.17).sin()
                + 0.02 * (t * 6.28318 * 0.61).sin()
                + 0.06 * pulse;
            let pitch = 0.02 * (t * 6.28318 * 0.23).sin();
            let bob = 0.9 * breath + 1.8 * pulse;
            let squash = 1.0 + 0.010 * breath + 0.035 * pulse;
            let tail_ang = 0.10 * (t * 6.28318 * 0.75).sin() + 0.22 * pulse;

            glClearColor(0.045, 0.05, 0.075, 1.0);
            glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
            glActiveTexture(GL_TEXTURE0);
            let rs = if mode == "2d" { 2 } else { 1 };
            glViewport(0, 0, W * rs, H * rs);

            glDisable(GL_DEPTH_TEST);
            glUseProgram(p_bg);
            {
                let mut bv: Vec<f32> = Vec::with_capacity(20);
                for (x, y, u, v) in [
                    (-1.0f32, -1.0f32, 0.0f32, 0.0f32),
                    (1.0, -1.0, 1.0, 0.0),
                    (1.0, 1.0, 1.0, 1.0),
                    (-1.0, 1.0, 0.0, 1.0),
                ] {
                    bv.extend_from_slice(&[x, y, 0.0, u, v]);
                }
                glBindBuffer(GL_ARRAY_BUFFER, vbo_quad);
                glBufferData(GL_ARRAY_BUFFER, (bv.len() * 4) as isize, bv.as_ptr() as *const c_void, GL_DYNAMIC_DRAW);
                glEnableVertexAttribArray(a_bg.0);
                glVertexAttribPointer(a_bg.0, 3, GL_FLOAT, 0, 20, std::ptr::null());
                glEnableVertexAttribArray(a_bg.1);
                glVertexAttribPointer(a_bg.1, 2, GL_FLOAT, 0, 20, 12 as *const c_void);
                glDrawElements(GL_TRIANGLES, 6, GL_UNSIGNED_SHORT, quad_idx.as_ptr() as *const c_void);
            }

            if mode == "2d" {
                glDisable(GL_DEPTH_TEST);
                glUseProgram(p_flat);
                let model = m4_translate(
                    sc.feet_x - W as f32 * 0.5,
                    H as f32 * 0.5 - sc.feet_y,
                    0.0,
                );
                let vpm = m4_mul(&vp2d, &model);
                glUniformMatrix4fv(u_flat_vp, 1, 0, vpm.as_ptr());
                let blink = {
                    let ph = (t * 0.27).fract();
                    if ph < 0.05 {
                        (ph / 0.05 * std::f32::consts::PI).sin()
                    } else {
                        0.0
                    }
                };
                for grp in cat2d::build(t, pulse, blink) {
                    let nv = grp.tris.len() as i32 / 2;
                    if nv < 3 {
                        continue;
                    }
                    glUniform4f(
                        u_flat_col,
                        grp.color[0],
                        grp.color[1],
                        grp.color[2],
                        grp.color[3],
                    );
                    glBindBuffer(GL_ARRAY_BUFFER, vbo_quad);
                    glBufferData(
                        GL_ARRAY_BUFFER,
                        (grp.tris.len() * 4) as isize,
                        grp.tris.as_ptr() as *const c_void,
                        GL_DYNAMIC_DRAW,
                    );
                    glEnableVertexAttribArray(a_flat.0);
                    glVertexAttribPointer(a_flat.0, 2, GL_FLOAT, 0, 8, std::ptr::null());
                    glDrawArrays(GL_TRIANGLES, 0, nv);
                }
            } else {
                glDisable(GL_DEPTH_TEST);
                glUseProgram(p_shadow);
                glUniformMatrix4fv(u_shadow.0, 1, 0, vp3d.as_ptr());
                glUniform4f(u_shadow.2, 0.0, 0.0, 0.0, 0.5);
                let shadow_model = feet;
                glUniformMatrix4fv(u_shadow.1, 1, 0, shadow_model.as_ptr());
                let mut sv = Vec::new();
                push_ground_quad(
                    &mut sv,
                    0.0,
                    0.0,
                    sc.body_w as f32 * 1.25,
                    sc.body_h as f32 * 0.55,
                    0.5,
                    yaw,
                );
                glBindBuffer(GL_ARRAY_BUFFER, vbo_quad);
                glBufferData(
                    GL_ARRAY_BUFFER,
                    (sv.len() * 4) as isize,
                    sv.as_ptr() as *const c_void,
                    GL_DYNAMIC_DRAW,
                );
                glEnableVertexAttribArray(a_shadow.0);
                glVertexAttribPointer(a_shadow.0, 3, GL_FLOAT, 0, 20, std::ptr::null());
                glEnableVertexAttribArray(a_shadow.1);
                glVertexAttribPointer(a_shadow.1, 2, GL_FLOAT, 0, 20, 12 as *const c_void);
                glDrawElements(GL_TRIANGLES, 6, GL_UNSIGNED_SHORT, quad_idx.as_ptr() as *const c_void);

                glEnable(GL_DEPTH_TEST);
                glDepthFunc(GL_LEQUAL);
                glUseProgram(p_relief);
                glUniformMatrix4fv(u_relief.0, 1, 0, vp3d.as_ptr());
                glUniform1i(u_relief.3, 0);
                glUniform4f(u_relief.2, 1.0, 1.0, 1.0, 1.0);
                glUniform3f(u_relief.4, -0.42, 0.72, 0.55);
                let model = m4_mul(
                    &feet,
                    &m4_mul(
                        &m4_translate(0.0, bob, 0.0),
                        &m4_mul(
                            &m4_mul(&m4_rot_y(yaw), &m4_rot_x(pitch)),
                            &m4_scale(1.0 / squash, squash, 1.0),
                        ),
                    ),
                );
                glUniformMatrix4fv(u_relief.1, 1, 0, model.as_ptr());
                glBindTexture(GL_TEXTURE_2D, tex_body);
                glBindBuffer(GL_ARRAY_BUFFER, vbo_mesh);
                glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, ibo_mesh);
                glEnableVertexAttribArray(a_relief.0);
                glVertexAttribPointer(a_relief.0, 3, GL_FLOAT, 0, 32, std::ptr::null());
                glEnableVertexAttribArray(a_relief.1);
                glVertexAttribPointer(a_relief.1, 3, GL_FLOAT, 0, 32, 12 as *const c_void);
                glEnableVertexAttribArray(a_relief.2);
                glVertexAttribPointer(a_relief.2, 2, GL_FLOAT, 0, 32, 24 as *const c_void);
                glDrawElements(
                    GL_TRIANGLES,
                    mesh.idx.len() as c_int,
                    GL_UNSIGNED_SHORT,
                    std::ptr::null(),
                );
                glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, 0);

                // 3D tail: the detached strip of seats/*.webp needs the exact
                // anchor from seats/layout.json; until then the body's own tail stub is used.
            }

            // --- present: GL -> RGB565 -> /dev/fb0 (box-filtered when supersampled)
            let rs = if mode == "2d" { 2usize } else { 1usize };
            let rw = W as usize * rs;
            let rh = H as usize * rs;
            glReadPixels(
                0,
                0,
                rw as c_int,
                rh as c_int,
                GL_RGBA,
                GL_UNSIGNED_BYTE,
                rgba.as_mut_ptr() as *mut c_void,
            );
            for y in 0..H as usize {
                let dst = y * W as usize * 2;
                for x in 0..W as usize {
                    let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
                    for sy in 0..rs {
                        let row = rh - 1 - (y * rs + sy);
                        for sx in 0..rs {
                            let i = (row * rw + x * rs + sx) * 4;
                            r += rgba[i] as u32;
                            g += rgba[i + 1] as u32;
                            b += rgba[i + 2] as u32;
                            n += 1;
                        }
                    }
                    let (r, g, b) = (r / n, g / n, b / n);
                    let p = (((r as u16) >> 3) << 11) | (((g as u16) >> 2) << 5) | ((b as u16) >> 3);
                    fb_slice[dst + x * 2] = (p & 0xff) as u8;
                    fb_slice[dst + x * 2 + 1] = (p >> 8) as u8;
                }
            }
            frames += 1;
            if fps_t.elapsed().as_secs_f32() >= 3.0 {
                eprintln!(
                    "{} frames in {:.1}s = {:.1} fps (pulse {:.2})",
                    frames,
                    fps_t.elapsed().as_secs_f32(),
                    frames as f32 / fps_t.elapsed().as_secs_f32(),
                    pulse
                );
                frames = 0;
                fps_t = Instant::now();
            }

            let now = Instant::now();
            let spent = now - last;
            if spent < frame_dt {
                std::thread::sleep(frame_dt - spent);
            }
            last = Instant::now();

            if seconds > 0.0 && t > seconds {
                break;
            }
        }
        close(fb);
    }
}
