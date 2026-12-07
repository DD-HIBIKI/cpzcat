// cpzcat — Faithful KuroCat 2D & Native GLES2 KuroCat 3D on the Cardputer
// Zero's 320x170 SPI ST7789 panel (/dev/fb0, RGB565).
//
// Features:
//   - Instant runtime 2D <-> 3D switching (zero external 3D models or crates)
//   - 6 official KuroCat coat skins (Black, Orange Tabby, Calico, Tuxedo, Ragdoll, Siamese)
//   - Automatic hardware 3.5mm headphone jack detection (ES8389-Audio Headphones EV_SW)
//     that equips/unequips the sculpted gaming headset in both 2D & 3D!
//   - 2x supersampled VC4/GLES2 pbuffer (640x340 -> 320x170) + crisp 1x pixel BT HUD

use std::collections::VecDeque;
use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::os::raw::{c_char, c_int, c_uint, c_void};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

mod audio;
mod cat2d;
mod cat3d;
mod hud;
mod hw;
mod skin;

use skin::{CatSkin, ALL_SKINS};

// ------------------------------------------------------------------- FFI
type EGLDisplay = *mut c_void;
type EGLConfig = *mut c_void;
type EGLSurface = *mut c_void;
type EGLContext = *mut c_void;

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_sig(_sig: c_int) {
    STOP.store(true, Ordering::Relaxed);
}

extern "C" {
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn mmap(
        addr: *mut c_void,
        len: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        off: i64,
    ) -> *mut c_void;
    fn signal(sig: c_int, handler: usize) -> usize;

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
    fn eglCreatePbufferSurface(
        d: EGLDisplay,
        cfg: EGLConfig,
        attribs: *const c_int,
    ) -> EGLSurface;
    fn eglCreateContext(
        d: EGLDisplay,
        cfg: EGLConfig,
        share: EGLContext,
        attribs: *const c_int,
    ) -> EGLContext;
    fn eglMakeCurrent(
        d: EGLDisplay,
        draw: EGLSurface,
        read: EGLSurface,
        ctx: EGLContext,
    ) -> c_uint;
    fn eglQueryString(d: EGLDisplay, name: c_int) -> *const c_char;

    fn glGetString(name: c_uint) -> *const u8;
    fn glViewport(x: c_int, y: c_int, w: c_int, h: c_int);
    fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    fn glClear(mask: c_uint);
    fn glEnable(cap: c_uint);
    fn glDisable(cap: c_uint);
    fn glBlendFunc(s: c_uint, d: c_uint);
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
    fn glUniform2f(loc: c_int, a: f32, b: f32);
    fn glDrawArrays(mode: c_uint, first: c_int, count: c_int);
    fn glReadPixels(
        x: c_int,
        y: c_int,
        w: c_int,
        h: c_int,
        fmt: c_uint,
        ty: c_uint,
        px: *mut c_void,
    );
}

// ------------------------------------------------------------------ consts
const GL_RGBA: c_uint = 0x1908;
const GL_UNSIGNED_BYTE: c_uint = 0x1401;
const GL_FLOAT: c_uint = 0x1406;
const GL_ARRAY_BUFFER: c_uint = 0x8892;
const GL_DYNAMIC_DRAW: c_uint = 0x88E8;
const GL_TRIANGLES: c_uint = 0x0004;
const GL_COLOR_BUFFER_BIT: c_uint = 0x4000;
const GL_DEPTH_TEST: c_uint = 0x0B71;
const GL_BLEND: c_uint = 0x0BE2;
const GL_ONE: c_uint = 1;
const GL_ONE_MINUS_SRC_ALPHA: c_uint = 0x0303;
const GL_VERTEX_SHADER: c_uint = 0x8B31;
const GL_FRAGMENT_SHADER: c_uint = 0x8B30;
const GL_COMPILE_STATUS: c_uint = 0x8B81;
const GL_LINK_STATUS: c_uint = 0x8B82;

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
const KEY_SOCK_PATH: &str = "/tmp/cpzcat.keys";

const PROT_RW: c_int = 3;
const MAP_SHARED: c_int = 1;
const SIGINT: c_int = 2;
const SIGPIPE: c_int = 13;
const SIGTERM: c_int = 15;
const SIG_IGN: usize = 1;

// ------------------------------------------------------------ Config persist
fn config_path() -> String {
    let home = env::var("HOME").unwrap_or_else(|_| "/home/pi".to_string());
    format!("{home}/.config/cpzcat.conf")
}

fn load_prefs() -> (Option<bool>, Option<CatSkin>, Option<bool>) {
    let txt = match fs::read_to_string(config_path()) {
        Ok(s) => s,
        Err(_) => return (None, None, None),
    };
    let mut mode_3d = None;
    let mut skin = None;
    let mut muted = None;
    for line in txt.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("mode=") {
            mode_3d = Some(v.trim().eq_ignore_ascii_case("3d"));
        } else if let Some(v) = l.strip_prefix("skin=") {
            skin = CatSkin::from_str(v);
        } else if let Some(v) = l.strip_prefix("muted=") {
            let t = v.trim();
            muted = Some(t == "1" || t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("on"));
        }
    }
    (mode_3d, skin, muted)
}

fn save_prefs(mode_3d: bool, skin: CatSkin, muted: bool) {
    let path = config_path();
    if let Some(parent) = std::path::Path::new(&path).parent() {
        let _ = fs::create_dir_all(parent);
    }
    let content = format!(
        "mode={}\nskin={}\nmuted={}\n",
        if mode_3d { "3d" } else { "2d" },
        skin.id(),
        if muted { 1 } else { 0 },
    );
    let _ = fs::write(path, content);
}

// ------------------------------------------------------------------ events
enum ModeCmd {
    Set2D,
    Set3D,
    Toggle,
}

enum SkinCmd {
    Next,
    Prev,
    Set(CatSkin),
}

enum HeadsetCmd {
    On,
    Off,
    Toggle,
}

enum OrbitCmd {
    Left,
    Right,
    Reset,
}

enum AudioCmd {
    On,
    Off,
    Toggle,
}

enum HelpCmd {
    On,
    Off,
    Toggle,
}

enum InputEvent {
    HidKey { hid: u8, mods: u8 },
    HidKeyUp { hid: u8 },
    GenericKey,
    BtStatus {
        connected: bool,
        notify: bool,
        sent: u32,
        passkey: Option<String>,
        host: String,
    },
    DeviceSlots {
        active_slot: u8,
        slot_mask: u8,
        link_mode: String,
        host: String,
    },
    ExitHold {
        pct: u8,
        rem_secs: u8,
    },
    Toast(String),
    Mode(ModeCmd),
    Skin(SkinCmd),
    Headset(HeadsetCmd),
    Orbit(OrbitCmd),
    Audio(AudioCmd),
    Help(HelpCmd),
}

fn ascii_to_hid(b: u8) -> Option<(u8, u8)> {
    match b {
        b'a'..=b'z' => Some((0x04 + (b - b'a'), 0)),
        b'A'..=b'Z' => Some((0x04 + (b - b'A'), 0x02)),
        b'1'..=b'9' => Some((0x1e + (b - b'1'), 0)),
        b'0' => Some((0x27, 0)),
        b'\r' | b'\n' => Some((0x28, 0)),
        0x1b => Some((0x29, 0)),
        0x08 | 0x7f => Some((0x2a, 0)),
        b'\t' => Some((0x2b, 0)),
        b' ' => Some((0x2c, 0)),
        b'-' => Some((0x2d, 0)),
        b'=' => Some((0x2e, 0)),
        b'[' => Some((0x2f, 0)),
        b']' => Some((0x30, 0)),
        b'\\' => Some((0x31, 0)),
        b';' => Some((0x33, 0)),
        b'\'' => Some((0x34, 0)),
        b',' => Some((0x36, 0)),
        b'.' => Some((0x37, 0)),
        b'/' => Some((0x38, 0)),
        _ => None,
    }
}

fn parse_datagram(data: &[u8], out: &mut VecDeque<InputEvent>) {
    if let Ok(s) = std::str::from_utf8(data) {
        let mut parsed_any = false;
        for raw_line in s.lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("K ") {
                let mut it = rest.split_whitespace();
                if let Some(h_str) = it.next() {
                    if let Ok(hid) = u8::from_str_radix(h_str, 16) {
                        let mods = it
                            .next()
                            .and_then(|m| u8::from_str_radix(m, 16).ok())
                            .unwrap_or(0);
                        out.push_back(InputEvent::HidKey { hid, mods });
                        parsed_any = true;
                        continue;
                    }
                }
            } else if let Some(rest) = line.strip_prefix("U ") {
                let mut it = rest.split_whitespace();
                if let Some(h_str) = it.next() {
                    if let Ok(hid) = u8::from_str_radix(h_str, 16) {
                        out.push_back(InputEvent::HidKeyUp { hid });
                        parsed_any = true;
                        continue;
                    }
                }
            } else if let Some(rest) = line.strip_prefix("S ") {
                let parts: Vec<&str> = rest.splitn(5, ' ').collect();
                if parts.len() >= 4 {
                    let connected = parts[0] == "1";
                    let notify = parts[1] == "1";
                    let sent = parts[2].parse().unwrap_or(0);
                    let passkey = if parts[3] == "-" || parts[3].is_empty() {
                        None
                    } else {
                        Some(parts[3].to_string())
                    };
                    let host = parts.get(4).copied().unwrap_or("-").trim().to_string();
                    out.push_back(InputEvent::BtStatus {
                        connected,
                        notify,
                        sent,
                        passkey,
                        host,
                    });
                    parsed_any = true;
                    continue;
                }
            } else if let Some(rest) = line.strip_prefix("M ") {
                let cmd = match rest.trim().to_ascii_lowercase().as_str() {
                    "2d" => ModeCmd::Set2D,
                    "3d" => ModeCmd::Set3D,
                    _ => ModeCmd::Toggle,
                };
                out.push_back(InputEvent::Mode(cmd));
                parsed_any = true;
                continue;
            } else if let Some(rest) = line.strip_prefix("C ") {
                let arg = rest.trim();
                let cmd = match arg.to_ascii_lowercase().as_str() {
                    "prev" => SkinCmd::Prev,
                    "next" => SkinCmd::Next,
                    _ => CatSkin::from_str(arg).map(SkinCmd::Set).unwrap_or(SkinCmd::Next),
                };
                out.push_back(InputEvent::Skin(cmd));
                parsed_any = true;
                continue;
            } else if let Some(rest) = line.strip_prefix("H ") {
                let cmd = match rest.trim().to_ascii_lowercase().as_str() {
                    "on" | "1" => HeadsetCmd::On,
                    "off" | "0" => HeadsetCmd::Off,
                    _ => HeadsetCmd::Toggle,
                };
                out.push_back(InputEvent::Headset(cmd));
                parsed_any = true;
                continue;
            } else if let Some(rest) = line.strip_prefix("O ") {
                let cmd = match rest.trim().to_ascii_lowercase().as_str() {
                    "left" | "l" => OrbitCmd::Left,
                    "right" | "r" => OrbitCmd::Right,
                    _ => OrbitCmd::Reset,
                };
                out.push_back(InputEvent::Orbit(cmd));
                parsed_any = true;
                continue;
            } else if let Some(rest) = line.strip_prefix("A ") {
                let cmd = match rest.trim().to_ascii_lowercase().as_str() {
                    "on" | "1" | "unmute" => AudioCmd::On,
                    "off" | "0" | "mute" => AudioCmd::Off,
                    _ => AudioCmd::Toggle,
                };
                out.push_back(InputEvent::Audio(cmd));
                parsed_any = true;
                continue;
            } else if let Some(rest) = line.strip_prefix("D ") {
                let parts: Vec<&str> = rest.splitn(4, ' ').collect();
                if parts.len() >= 3 {
                    let active_slot = parts[0].parse::<u8>().unwrap_or(1).clamp(1, 3);
                    let slot_mask = parts[1].parse::<u8>().unwrap_or(0) & 0x07;
                    let link_mode = parts[2].trim().to_ascii_lowercase();
                    let host = parts.get(3).copied().unwrap_or("").trim().to_string();
                    out.push_back(InputEvent::DeviceSlots {
                        active_slot,
                        slot_mask,
                        link_mode,
                        host,
                    });
                    parsed_any = true;
                    continue;
                }
            } else if let Some(rest) = line.strip_prefix("E ") {
                let mut it = rest.split_whitespace();
                let pct = it.next().and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(100);
                let rem_secs = it.next().and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                out.push_back(InputEvent::ExitHold { pct, rem_secs });
                parsed_any = true;
                continue;
            } else if let Some(rest) = line.strip_prefix("T ") {
                let msg = rest.trim().to_string();
                if !msg.is_empty() {
                    out.push_back(InputEvent::Toast(msg));
                    parsed_any = true;
                    continue;
                }
            } else if let Some(rest) = line.strip_prefix("? ") {
                let cmd = match rest.trim().to_ascii_lowercase().as_str() {
                    "on" | "1" | "show" => HelpCmd::On,
                    "off" | "0" | "hide" => HelpCmd::Off,
                    _ => HelpCmd::Toggle,
                };
                out.push_back(InputEvent::Help(cmd));
                parsed_any = true;
                continue;
            }
        }
        if parsed_any {
            return;
        }
    }
    for &b in data.iter().take(8) {
        if b == b'k' {
            out.push_back(InputEvent::GenericKey);
        } else if let Some((hid, mods)) = ascii_to_hid(b) {
            out.push_back(InputEvent::HidKey { hid, mods });
        } else {
            out.push_back(InputEvent::GenericKey);
        }
    }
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

fn loc(p: c_uint, n: &str) -> i32 {
    let c = std::ffi::CString::new(n).unwrap();
    unsafe { glGetUniformLocation(p, c.as_ptr()) }
}

fn attr(p: c_uint, n: &str) -> u32 {
    let c = std::ffi::CString::new(n).unwrap();
    unsafe { glGetAttribLocation(p, c.as_ptr()) as u32 }
}

/// Box-filter GLES2 RGBA pbuffer (bottom-up, `rs`x supersampled) -> 320x170 RGB888 (top-down).
fn downsample_to_rgb(rgba: &[u8], rs: usize, out_rgb: &mut [u8]) {
    let rw = W as usize * rs;
    let rh = H as usize * rs;
    let n = (rs * rs) as u32;
    for y in 0..H as usize {
        for x in 0..W as usize {
            let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
            for sy in 0..rs {
                let row = rh - 1 - (y * rs + sy);
                let base = (row * rw + x * rs) * 4;
                for sx in 0..rs {
                    let i = base + sx * 4;
                    r += rgba[i] as u32;
                    g += rgba[i + 1] as u32;
                    b += rgba[i + 2] as u32;
                }
            }
            let dst = (y * W as usize + x) * 3;
            out_rgb[dst] = (r / n) as u8;
            out_rgb[dst + 1] = (g / n) as u8;
            out_rgb[dst + 2] = (b / n) as u8;
        }
    }
}

fn blit_rgb_to_fb565(rgb: &[u8], fb_slice: &mut [u8]) {
    for i in 0..(W as usize * H as usize) {
        let r = rgb[i * 3] as u16;
        let g = rgb[i * 3 + 1] as u16;
        let b = rgb[i * 3 + 2] as u16;
        let p = ((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3);
        fb_slice[i * 2] = (p & 0xff) as u8;
        fb_slice[i * 2 + 1] = (p >> 8) as u8;
    }
}

fn write_ppm(path: &str, rgb: &[u8]) {
    let mut f = fs::File::create(path).expect("create ppm");
    write!(f, "P6\n{} {}\n255\n", W, H).unwrap();
    f.write_all(rgb).unwrap();
}

fn print_help() {
    println!(
        "cpzcat {} - KuroCat 2D/3D native framebuffer renderer for Cardputer Zero\n\
         \n\
         Usage: cpzcat [OPTIONS]\n\
         \n\
         Options:\n\
           -V, --version           Print version and exit without touching EGL/fb0/audio\n\
           -h, --help              Print this help message and exit\n\
               --mode <2d|3d>      Renderer mode (default: saved pref or 3d)\n\
               --skin <name>       Coat skin: black|orange-tabby|calico|tuxedo|ragdoll|siamese\n\
               --bg <theme>        Backdrop theme: teal|dark|warm (default: teal)\n\
               --hud / --no-hud    Enable or disable left-column 1x pixel BT HUD\n\
               --no-collar         Hide red collar and bell\n\
               --headset           Force gaming headset on\n\
               --no-headset        Force gaming headset off\n\
               --mute / --no-sound Start with mechanical key sounds muted\n\
               --sound             Start with mechanical key sounds enabled\n\
               --fps <num>         Frame rate cap (default: 33)\n\
               --seconds <num>     Auto-exit after N seconds (0 = run until signal)\n\
               --demo-snapshots <dir> Render offline 2D/3D PPM snapshots without /dev/fb0",
        env!("CARGO_PKG_VERSION")
    );
}

// -------------------------------------------------------------------- main
fn main() {
    let args: Vec<String> = env::args().collect();
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "-V" | "--version" => {
                println!("cpzcat {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "-h" | "--help" => {
                print_help();
                return;
            }
            _ => {}
        }
    }

    // panic = "abort" skips Drop on panic, so ensure any SIGSTOPped desktop helpers
    // are always resumed via SIGCONT before aborting.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        hw::resume_all_held();
        default_hook(info);
    }));

    let (saved_mode_3d, saved_skin, saved_muted) = load_prefs();
    let mut mode_3d = saved_mode_3d.unwrap_or(true); // Default 3D when fresh, preserves user's choice
    let mut skin = saved_skin.unwrap_or(CatSkin::Black);
    let mut muted = saved_muted.unwrap_or(false);
    let mut bg = "teal".to_string();
    let mut show_hud = false;
    let mut collar = true;
    let mut force_headset: Option<bool> = None;
    let mut seconds = 0.0f32;
    let mut fps_cap = 33.0f32;
    let mut demo_snapshots: Option<String> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--mode" if i + 1 < args.len() => {
                mode_3d = args[i + 1].eq_ignore_ascii_case("3d");
                i += 1;
            }
            "--skin" if i + 1 < args.len() => {
                if let Some(sk) = CatSkin::from_str(&args[i + 1]) {
                    skin = sk;
                }
                i += 1;
            }
            "--bg" if i + 1 < args.len() => {
                bg = args[i + 1].clone();
                i += 1;
            }
            "--hud" => show_hud = true,
            "--no-hud" => show_hud = false,
            "--no-collar" => collar = false,
            "--headset" => force_headset = Some(true),
            "--no-headset" => force_headset = Some(false),
            "--mute" | "--no-sound" => muted = true,
            "--sound" => muted = false,
            "--seconds" if i + 1 < args.len() => {
                seconds = args[i + 1].parse().unwrap_or(0.0);
                i += 1;
            }
            "--fps" if i + 1 < args.len() => {
                fps_cap = args[i + 1].parse().unwrap_or(33.0);
                i += 1;
            }
            "--demo-snapshots" if i + 1 < args.len() => {
                demo_snapshots = Some(args[i + 1].clone());
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }

    unsafe {
        signal(SIGINT, handle_sig as *const () as usize);
        signal(SIGTERM, handle_sig as *const () as usize);
        signal(SIGPIPE, SIG_IGN);
    }

    // --- EGL surfaceless + 640x340 pbuffer (2x supersampling for BOTH 2D & 3D!)
    unsafe {
        let getpd: Option<unsafe extern "C" fn(c_uint, *mut c_void, *const c_int) -> EGLDisplay> =
            std::mem::transmute(eglGetProcAddress(
                b"eglGetPlatformDisplayEXT\0".as_ptr() as *const c_char,
            ));
        let dpy = match getpd {
            Some(f) => f(0x31DD, std::ptr::null_mut(), std::ptr::null()),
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
        eprintln!(
            "cpzcat: {renderer} | EGL {eglv} | mode={} skin={} hud={show_hud} bg={bg} fps_cap={fps_cap}",
            if mode_3d { "3d" } else { "2d" },
            skin.id()
        );

        // --- Per-vertex RGBA 2D shader
        let p_vcol = program(
            "attribute vec2 aPos;
             attribute vec4 aCol;
             uniform vec2 uScreen;
             varying vec4 vCol;
             void main(){
                 vec2 ndc = vec2(aPos.x / uScreen.x * 2.0 - 1.0, 1.0 - aPos.y / uScreen.y * 2.0);
                 vCol = aCol;
                 gl_Position = vec4(ndc, 0.0, 1.0);
             }",
            "precision mediump float;
             varying vec4 vCol;
             void main(){
                 gl_FragColor = vec4(vCol.rgb * vCol.a, vCol.a);
             }",
        );
        let a_vcol_pos = attr(p_vcol, "aPos");
        let a_vcol_col = attr(p_vcol, "aCol");
        let u_vcol_screen = loc(p_vcol, "uScreen");

        let mut vbo_dyn = 0u32;
        glGenBuffers(1, &mut vbo_dyn);

        glEnable(GL_BLEND);
        glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);

        let mut rgba = vec![0u8; (W * 2 * H * 2 * 4) as usize];
        let mut rgb = vec![0u8; (W * H * 3) as usize];
        let mut canvas = cat2d::Canvas2D::new(4096);

        let mut cat2 = cat2d::KuroCat2D::new();
        let mut cat3 = cat3d::KuroCat3D::new();
        cat2.collar_enabled = collar;
        cat3.collar_enabled = collar;
        cat2.set_skin(skin);
        cat3.set_skin(skin);

        let render_2d_frame = |cat: &cat2d::KuroCat2D,
                               hud_st: Option<&hud::HudState>,
                               t: f32,
                               bg_theme: &str,
                               canvas: &mut cat2d::Canvas2D,
                               rgba: &mut [u8],
                               rgb: &mut [u8]| {
            glViewport(0, 0, W * 2, H * 2);
            glDisable(GL_DEPTH_TEST);
            glEnable(GL_BLEND);
            glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
            glClearColor(0.08, 0.25, 0.33, 1.0);
            glClear(GL_COLOR_BUFFER_BIT);

            canvas.clear();
            cat2d::draw_backdrop(canvas, W as f32, H as f32, bg_theme);
            let (anchor, sc) = if hud_st.is_some() {
                (cat2d::Vec2::new(220.0, 81.5), 0.465)
            } else {
                (cat2d::Vec2::new(156.0, 82.0), 0.475)
            };
            cat.render(canvas, anchor, sc);

            let nv = (canvas.verts.len() / 6) as c_int;
            if nv >= 3 {
                glUseProgram(p_vcol);
                glUniform2f(u_vcol_screen, W as f32, H as f32);
                glBindBuffer(GL_ARRAY_BUFFER, vbo_dyn);
                glBufferData(
                    GL_ARRAY_BUFFER,
                    (canvas.verts.len() * 4) as isize,
                    canvas.verts.as_ptr() as *const c_void,
                    GL_DYNAMIC_DRAW,
                );
                glEnableVertexAttribArray(a_vcol_pos);
                glVertexAttribPointer(a_vcol_pos, 2, GL_FLOAT, 0, 24, std::ptr::null());
                glEnableVertexAttribArray(a_vcol_col);
                glVertexAttribPointer(a_vcol_col, 4, GL_FLOAT, 0, 24, 8 as *const c_void);
                glDrawArrays(GL_TRIANGLES, 0, nv);
                glDisableVertexAttribArray(a_vcol_col);
                glDisableVertexAttribArray(a_vcol_pos);
            }

            glReadPixels(
                0,
                0,
                W * 2,
                H * 2,
                GL_RGBA,
                GL_UNSIGNED_BYTE,
                rgba.as_mut_ptr() as *mut c_void,
            );
            downsample_to_rgb(rgba, 2, rgb);
            if let Some(st) = hud_st {
                hud::draw(rgb, st, t);
            }
        };

        let render_3d_frame = |cat: &mut cat3d::KuroCat3D,
                               hud_st: Option<&hud::HudState>,
                               t: f32,
                               bg_theme: &str,
                               rgba: &mut [u8],
                               rgb: &mut [u8]| {
            cat.render(W * 2, H * 2, bg_theme, hud_st.is_some());
            glReadPixels(
                0,
                0,
                W * 2,
                H * 2,
                GL_RGBA,
                GL_UNSIGNED_BYTE,
                rgba.as_mut_ptr() as *mut c_void,
            );
            downsample_to_rgb(rgba, 2, rgb);
            if let Some(st) = hud_st {
                hud::draw(rgb, st, t);
            }
        };

        // --- Offline showcase snapshot generator (does NOT touch /dev/fb0!)
        if let Some(out_dir) = demo_snapshots {
            let _ = fs::create_dir_all(&out_dir);
            let step3 = |c: &mut cat3d::KuroCat3D, secs: f32| {
                let steps = (secs * 60.0).round() as usize;
                for _ in 0..steps {
                    c.update(1.0 / 60.0);
                }
            };
            let step2 = |c: &mut cat2d::KuroCat2D, secs: f32| {
                let steps = (secs * 60.0).round() as usize;
                for _ in 0..steps {
                    c.update(1.0 / 60.0);
                }
            };

            // 1) 3D Kuro Idle + HUD
            cat3.set_skin(CatSkin::Black);
            cat3.force_headset_settled(false);
            cat3.set_orbit_settled(0.0, 24.5);
            step3(&mut cat3, 0.8);
            let st_base = hud::HudState {
                connected: true,
                notify: true,
                sent: 1284,
                host: "iPhone".into(),
                active_slot: 1,
                slot_mask: 0b011,
                link_mode: "ready".into(),
                mood: cat3.mood_label(),
                mode_3d: true,
                skin_name: CatSkin::Black.hud_name(),
                ..Default::default()
            };
            render_3d_frame(&mut cat3, Some(&st_base), 12.2, &bg, &mut rgba, &mut rgb);
            write_ppm(&format!("{out_dir}/3d_01_kuro_idle_hud.ppm"), &rgb);

            // 2) 3D Kuro Active Typing (W keycap glow + paw strike)
            cat3.on_hid_key(0x0d, 0); // J
            step3(&mut cat3, 0.12);
            cat3.on_hid_key(0x1a, 0); // W
            step3(&mut cat3, 0.05);
            let st_type = hud::HudState {
                connected: true,
                notify: true,
                sent: 1286,
                host: "iPhone".into(),
                last_key_label: "W".into(),
                last_key_flash: 0.9,
                recent_chars: "HELLO JW".into(),
                wpm: 74,
                typing_energy: 0.68,
                mood: cat3.mood_label(),
                mode_3d: true,
                skin_name: CatSkin::Black.hud_name(),
                ..Default::default()
            };
            render_3d_frame(&mut cat3, Some(&st_type), 1.4, &bg, &mut rgba, &mut rgb);
            write_ppm(&format!("{out_dir}/3d_02_kuro_typing.ppm"), &rgb);

            // 3) 3D Kuro Headset ON + Tail Patting Esc + Orbit +22 deg
            cat3.force_headset_settled(true);
            cat3.set_orbit_settled(22.0, 24.5);
            cat3.on_hid_key(0x29, 0); // Esc -> tail pat!
            step3(&mut cat3, 0.10);
            let st_hp = hud::HudState {
                connected: false,
                notify: false,
                sent: 1287,
                host: "PAIR SLOT 2...".into(),
                active_slot: 2,
                slot_mask: 0b001,
                link_mode: "pair".into(),
                last_key_label: "ESC".into(),
                last_key_flash: 0.88,
                recent_chars: "HP PLUGGED".into(),
                wpm: 72,
                typing_energy: 0.72,
                mood: cat3.mood_label(),
                mode_3d: true,
                skin_name: CatSkin::Black.hud_name(),
                headset_on: true,
                exit_hold_pct: 64,
                exit_hold_rem: 2,
                exit_hold_until: 5.0,
                ..Default::default()
            };
            render_3d_frame(&mut cat3, Some(&st_hp), 1.8, &bg, &mut rgba, &mut rgb);
            write_ppm(&format!("{out_dir}/3d_03_kuro_headset_orbit.ppm"), &rgb);

            // 4) 3D All 6 Skins Showcase (front angle, centered no-HUD & with-HUD)
            cat3.set_orbit_settled(0.0, 24.5);
            cat3.force_headset_settled(false);
            step3(&mut cat3, 1.0);
            for (idx, &sk) in ALL_SKINS.iter().enumerate() {
                cat3.set_skin(sk);
                cat3.force_headset_settled(sk == CatSkin::Ragdoll);
                step3(&mut cat3, 0.15);
                let st = hud::HudState {
                    connected: sk != CatSkin::Tuxedo,
                    notify: sk != CatSkin::Tuxedo,
                    sent: 1290 + idx as u32,
                    host: if sk == CatSkin::Tuxedo { "MacBook Pro".into() } else { "iPhone".into() },
                    active_slot: if sk == CatSkin::Tuxedo { 2 } else { 1 },
                    slot_mask: 0b111,
                    link_mode: if sk == CatSkin::Tuxedo { "conn".into() } else { "ready".into() },
                    mood: cat3.mood_label(),
                    mode_3d: true,
                    skin_name: sk.hud_name(),
                    headset_on: sk == CatSkin::Ragdoll,
                    muted: sk == CatSkin::Ragdoll || sk == CatSkin::Tuxedo,
                    toast: if sk == CatSkin::Ragdoll { "SOUND: OFF".into() } else { String::new() },
                    toast_until: if sk == CatSkin::Ragdoll { 5.0 } else { -1.0 },
                    ..Default::default()
                };
                render_3d_frame(&mut cat3, Some(&st), 2.0, &bg, &mut rgba, &mut rgb);
                write_ppm(&format!("{out_dir}/3d_skin_{idx}_{}.ppm", sk.id()), &rgb);
            }

            // 5) 3D Grumpy + Yawn
            cat3.set_skin(CatSkin::Black);
            cat3.force_headset_settled(false);
            cat3.force_yawn();
            step3(&mut cat3, 1.0);
            render_3d_frame(&mut cat3, None, 2.5, &bg, &mut rgba, &mut rgb);
            write_ppm(&format!("{out_dir}/3d_04_yawn_standalone.ppm"), &rgb);

            cat3.force_cross();
            step3(&mut cat3, 0.85);
            render_3d_frame(&mut cat3, None, 3.0, &bg, &mut rgba, &mut rgb);
            write_ppm(&format!("{out_dir}/3d_05_grumpy_standalone.ppm"), &rgb);

            // 6) 2D All 6 Skins + 2D Headset Verification
            for (idx, &sk) in ALL_SKINS.iter().enumerate() {
                let mut c2 = cat2d::KuroCat2D::new();
                c2.collar_enabled = collar;
                c2.set_skin(sk);
                c2.force_headset_settled(sk == CatSkin::Black || sk == CatSkin::Ragdoll);
                step2(&mut c2, 0.3);
                if sk == CatSkin::OrangeTabby || sk == CatSkin::Calico {
                    c2.on_hid_key(0x1a, 0); // W paw strike
                    step2(&mut c2, 0.05);
                }
                let st = hud::HudState {
                    connected: true,
                    notify: true,
                    sent: 800 + idx as u32,
                    host: "iPhone".into(),
                    mood: c2.mood_label(),
                    mode_3d: false,
                    skin_name: sk.hud_name(),
                    headset_on: sk == CatSkin::Black || sk == CatSkin::Ragdoll,
                    ..Default::default()
                };
                render_2d_frame(&c2, Some(&st), 1.0, &bg, &mut canvas, &mut rgba, &mut rgb);
                write_ppm(&format!("{out_dir}/2d_skin_{idx}_{}.ppm", sk.id()), &rgb);
            }

            eprintln!("cpzcat: wrote 2D+3D showcase snapshots to {out_dir}");
            return;
        }

        // --- Hardware 3.5mm headphone jack monitor
        let mut jack = hw::HeadphoneJack::open();
        let mut headset_on = if let Some(forced) = force_headset {
            forced
        } else {
            jack.poll_change().unwrap_or(false)
        };
        cat2.force_headset_settled(headset_on);
        cat3.force_headset_settled(headset_on);
        eprintln!(
            "cpzcat: headphone jack available={} initial_headset={}",
            jack.is_available(),
            headset_on
        );

        // --- Live mode: input listeners (/tmp/cpzcat.keys + stdin)
        let events: Arc<Mutex<VecDeque<InputEvent>>> =
            Arc::new(Mutex::new(VecDeque::with_capacity(64)));

        {
            let q = events.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 64];
                let mut stdin = io::stdin();
                loop {
                    if STOP.load(Ordering::Relaxed) {
                        break;
                    }
                    match stdin.read(&mut buf) {
                        Ok(0) => std::thread::sleep(std::time::Duration::from_millis(100)),
                        Ok(n) => {
                            if let Ok(mut guard) = q.lock() {
                                parse_datagram(&buf[..n], &mut guard);
                            }
                        }
                        Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
                    }
                }
            });
        }

        {
            let q = events.clone();
            std::thread::spawn(move || {
                let _ = fs::remove_file(KEY_SOCK_PATH);
                match std::os::unix::net::UnixDatagram::bind(KEY_SOCK_PATH) {
                    Ok(sock) => {
                        let _ = sock.set_read_timeout(Some(std::time::Duration::from_millis(120)));
                        let mut buf = [0u8; 256];
                        while !STOP.load(Ordering::Relaxed) {
                            match sock.recv(&mut buf) {
                                Ok(n) if n > 0 => {
                                    if let Ok(mut guard) = q.lock() {
                                        parse_datagram(&buf[..n], &mut guard);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    Err(e) => eprintln!("key socket bind failed: {e}"),
                }
            });
        }

        // --- Suspend background desktop helpers while we own /dev/fb0 (always resumed on exit)
        let mut desktop_guard = hw::DesktopGuard::suspend();

        // --- Persistent low-latency mechanical typing audio (PipeWire pw-cat / ALSA fallback)
        let mut typing_audio = audio::TypingAudio::new(muted);

        // --- Framebuffer (/dev/fb0, 320x170 RGB565)
        let fb_path = std::ffi::CString::new("/dev/fb0").unwrap();
        let fb = open(fb_path.as_ptr(), 2); // O_RDWR
        if fb < 0 {
            typing_audio.stop_stream();
            desktop_guard.resume();
            eprintln!("cannot open /dev/fb0");
            std::process::exit(3);
        }
        let fb_mem = mmap(std::ptr::null_mut(), 110592, PROT_RW, MAP_SHARED, fb, 0);
        if fb_mem.is_null() || fb_mem as isize == -1 {
            close(fb);
            typing_audio.stop_stream();
            desktop_guard.resume();
            eprintln!("mmap /dev/fb0 failed");
            std::process::exit(3);
        }
        let fb_slice = std::slice::from_raw_parts_mut(fb_mem as *mut u8, FB_BYTES);

        let mut hud_state = hud::HudState {
            mode_3d,
            skin_name: skin.hud_name(),
            headset_on,
            muted,
            ..Default::default()
        };

        let frame_dt = std::time::Duration::from_secs_f32(1.0 / fps_cap);
        let start = Instant::now();
        let mut prev_t = 0.0f32;
        let mut last = Instant::now();
        let mut frames: u32 = 0;
        let mut fps_t = Instant::now();
        let mut next_jack_poll = 0.25f32;

        while !STOP.load(Ordering::Relaxed) {
            let t = start.elapsed().as_secs_f32();
            let dt = (t - prev_t).clamp(0.001, 0.05);
            prev_t = t;

            // Poll hardware 3.5mm headphone jack every 150ms (instant EVIOCGSW ioctl)
            if force_headset.is_none() && t >= next_jack_poll {
                next_jack_poll = t + 0.15;
                if let Some(plugged) = jack.poll_change() {
                    headset_on = plugged;
                    cat2.set_headset(headset_on);
                    cat3.set_headset(headset_on);
                    hud_state.headset_on = headset_on;
                    hud_state.toast = if headset_on {
                        "HP: JACK IN".to_string()
                    } else {
                        "HP: JACK OUT".to_string()
                    };
                    hud_state.toast_until = t + 1.8;
                    eprintln!("cpzcat: headphone jack -> {}", if headset_on { "IN" } else { "OUT" });
                }
            }

            // Drain incoming key / BT status / control events
            let mut drained = Vec::new();
            if let Ok(mut guard) = events.lock() {
                while let Some(ev) = guard.pop_front() {
                    drained.push(ev);
                }
            }
            for ev in drained {
                match ev {
                    InputEvent::HidKey { hid, mods } => {
                        typing_audio.play_key_down(hid);
                        cat2.on_hid_key(hid, mods);
                        cat3.on_hid_key(hid, mods);
                        let lbl = cat2d::hid_label(hid, mods);
                        hud_state.last_key_label = lbl.to_string();
                        hud_state.last_key_flash = 1.0;
                        if lbl.len() == 1 {
                            hud_state.recent_chars.push_str(lbl);
                        } else if lbl == "SPC" {
                            hud_state.recent_chars.push(' ');
                        } else if lbl == "DEL" {
                            hud_state.recent_chars.pop();
                        }
                        if hud_state.recent_chars.len() > 16 {
                            let excess = hud_state.recent_chars.len() - 16;
                            hud_state.recent_chars.drain(0..excess);
                        }
                    }
                    InputEvent::HidKeyUp { hid } => {
                        typing_audio.play_key_up(hid);
                    }
                    InputEvent::GenericKey => {
                        typing_audio.play_key_down(0);
                        cat2.on_generic_key();
                        cat3.on_generic_key();
                        hud_state.last_key_label = "KEY".to_string();
                        hud_state.last_key_flash = 1.0;
                    }
                    InputEvent::BtStatus {
                        connected,
                        notify,
                        sent,
                        passkey,
                        host,
                    } => {
                        hud_state.connected = connected;
                        hud_state.notify = notify;
                        hud_state.sent = sent;
                        if !host.is_empty() && host != "-" {
                            hud_state.host = host;
                        } else if !connected {
                            hud_state.host = "CPZ Cat".to_string();
                        }
                        if let Some(pk) = passkey {
                            if hud_state.passkey.as_deref() != Some(pk.as_str()) {
                                hud_state.passkey_until = t + 9.0;
                            }
                            hud_state.passkey = Some(pk);
                        } else if connected {
                            hud_state.passkey = None;
                        }
                    }
                    InputEvent::DeviceSlots {
                        active_slot,
                        slot_mask,
                        link_mode,
                        host,
                    } => {
                        hud_state.active_slot = active_slot;
                        hud_state.slot_mask = slot_mask;
                        if !link_mode.is_empty() {
                            hud_state.link_mode = link_mode;
                        }
                        if !host.is_empty() && host != "-" {
                            hud_state.host = host;
                        }
                    }
                    InputEvent::ExitHold { pct, rem_secs } => {
                        hud_state.exit_hold_pct = pct;
                        hud_state.exit_hold_rem = rem_secs;
                        hud_state.exit_hold_until = if pct > 0 { t + 0.65 } else { -1.0 };
                    }
                    InputEvent::Toast(msg) => {
                        hud_state.toast = msg;
                        hud_state.toast_until = t + 1.8;
                    }
                    InputEvent::Mode(cmd) => {
                        mode_3d = match cmd {
                            ModeCmd::Set2D => false,
                            ModeCmd::Set3D => true,
                            ModeCmd::Toggle => !mode_3d,
                        };
                        hud_state.mode_3d = mode_3d;
                        hud_state.toast = if mode_3d {
                            "MODE: 3D".to_string()
                        } else {
                            "MODE: 2D".to_string()
                        };
                        hud_state.toast_until = t + 1.6;
                        save_prefs(mode_3d, skin, muted);
                    }
                    InputEvent::Skin(cmd) => {
                        skin = match cmd {
                            SkinCmd::Next => skin.next(),
                            SkinCmd::Prev => skin.prev(),
                            SkinCmd::Set(s) => s,
                        };
                        cat2.set_skin(skin);
                        cat3.set_skin(skin);
                        hud_state.skin_name = skin.hud_name();
                        hud_state.toast = format!("CAT: {}", skin.hud_name());
                        hud_state.toast_until = t + 1.6;
                        save_prefs(mode_3d, skin, muted);
                    }
                    InputEvent::Headset(cmd) => {
                        headset_on = match cmd {
                            HeadsetCmd::On => true,
                            HeadsetCmd::Off => false,
                            HeadsetCmd::Toggle => !headset_on,
                        };
                        cat2.set_headset(headset_on);
                        cat3.set_headset(headset_on);
                        hud_state.headset_on = headset_on;
                        hud_state.toast = if headset_on {
                            "HEADSET: ON".to_string()
                        } else {
                            "HEADSET: OFF".to_string()
                        };
                        hud_state.toast_until = t + 1.6;
                    }
                    InputEvent::Orbit(cmd) => {
                        match cmd {
                            OrbitCmd::Left => cat3.nudge_orbit(-16.0),
                            OrbitCmd::Right => cat3.nudge_orbit(16.0),
                            OrbitCmd::Reset => cat3.reset_orbit(),
                        }
                        if mode_3d {
                            hud_state.toast = match cmd {
                                OrbitCmd::Left => "CAM: LEFT".to_string(),
                                OrbitCmd::Right => "CAM: RIGHT".to_string(),
                                OrbitCmd::Reset => "CAM: FRONT".to_string(),
                            };
                            hud_state.toast_until = t + 1.1;
                        }
                    }
                    InputEvent::Audio(cmd) => {
                        let next_muted = match cmd {
                            AudioCmd::On => false,
                            AudioCmd::Off => true,
                            AudioCmd::Toggle => !muted,
                        };
                        muted = next_muted;
                        typing_audio.set_muted(muted);
                        if !muted {
                            typing_audio.play_unmute_tick();
                        }
                        hud_state.muted = muted;
                        hud_state.toast = if muted {
                            "SOUND: OFF".to_string()
                        } else {
                            "SOUND: ON".to_string()
                        };
                        hud_state.toast_until = t + 1.6;
                        save_prefs(mode_3d, skin, muted);
                    }
                    InputEvent::Help(cmd) => {
                        hud_state.show_help = match cmd {
                            HelpCmd::On => true,
                            HelpCmd::Off => false,
                            HelpCmd::Toggle => !hud_state.show_help,
                        };
                    }
                }
            }

            // Step active engine (and light step inactive so transitions stay smooth)
            hud_state.last_key_flash = (hud_state.last_key_flash - dt * 3.8).max(0.0);
            if mode_3d {
                cat3.update(dt);
                hud_state.wpm = cat3.wpm();
                hud_state.typing_energy = cat3.typing_energy();
                hud_state.mood = cat3.mood_label();
                let hopt = if show_hud { Some(&hud_state) } else { None };
                render_3d_frame(&mut cat3, hopt, t, &bg, &mut rgba, &mut rgb);
            } else {
                cat2.update(dt);
                hud_state.wpm = cat2.wpm();
                hud_state.typing_energy = cat2.typing_energy();
                hud_state.mood = cat2.mood_label();
                let hopt = if show_hud { Some(&hud_state) } else { None };
                render_2d_frame(&cat2, hopt, t, &bg, &mut canvas, &mut rgba, &mut rgb);
            }

            blit_rgb_to_fb565(&rgb, fb_slice);

            frames += 1;
            if fps_t.elapsed().as_secs_f32() >= 3.0 {
                eprintln!(
                    "{} frames in {:.1}s = {:.1} fps (mode={}, skin={}, hp={}, muted={}, mood={})",
                    frames,
                    fps_t.elapsed().as_secs_f32(),
                    frames as f32 / fps_t.elapsed().as_secs_f32(),
                    if mode_3d { "3d" } else { "2d" },
                    skin.id(),
                    headset_on,
                    muted,
                    hud_state.mood,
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
        typing_audio.stop_stream();
        close(fb);
        let _ = fs::remove_file(KEY_SOCK_PATH);
        desktop_guard.resume();
    }
}
