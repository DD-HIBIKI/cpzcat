// audio.rs — Low-latency polyphonic KuroCat mechanical keyboard audio engine
// for Cardputer Zero (zero external crates).
//
// Embeds upstream KuroCat's 18 genuine mechanical switch clips (k0..k7, up0..up3,
// space0/1, space_up, enter, enter_up, backspace), pre-resampled to 48 kHz mono S16_LE.
//
// Architecture mirrors FilmBox's proven CPZ audio pipeline:
//   - Primary backend: persistent `pw-cat -p --raw --rate 48000 --channels 1 --format s16
//     --latency 10ms --media-role Notification -` (coexists cleanly with APPLaunch &
//     automatically follows PipeWire speaker <-> 3.5mm headphone routing).
//   - Fallback backend: `aplay -q -D plughw:CARD=ES8389Audio,DEV=0 -t raw -f S16_LE
//     -r 48000 -c 1 -B 20000 -F 5000` when PipeWire is unavailable.
//   - Kernel pipe shrunk to 4096 B (`F_SETPIPE_SZ`) + 5 ms (240-frame) wall-clock paced
//     polyphonic mixing -> <20 ms trigger-to-ear latency, keeps ES8389 Class-D amp awake
//     so crisp 35 ms key clicks are never clipped by amp unmute delay.
//   - When muted (`Alt+M`), the feeder thread and playback child are stopped immediately,
//     releasing the audio stream cleanly.

use std::env;
use std::fs;
use std::io::Write;
use std::os::raw::c_int;
use std::os::unix::io::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const PACKED_CLIPS: &[u8] = include_bytes!("typing_sounds.bin");

const SAMPLE_RATE: u32 = 48_000;
const CHUNK_FRAMES: usize = 240; // 5 ms at 48 kHz
const MAX_VOICES: usize = 8;

const F_SETPIPE_SZ: c_int = 1031;
const PR_SET_PDEATHSIG: c_int = 1;
const SIGTERM: c_int = 15;
const X_OK: c_int = 1;

// Slot indices matching pack_typing_sounds.py
const SLOT_K0: usize = 0; // 0..8
const SLOT_UP0: usize = 8; // 8..12
const SLOT_SPACE0: usize = 12; // 12..14
const SLOT_SPACE_UP: usize = 14;
const SLOT_ENTER: usize = 15;
const SLOT_ENTER_UP: usize = 16;
const SLOT_BACKSPACE: usize = 17;
const NUM_SLOTS: usize = 18;

extern "C" {
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    fn prctl(option: c_int, ...) -> c_int;
    fn getuid() -> u32;
    fn access(path: *const std::os::raw::c_char, mode: c_int) -> c_int;
}

#[derive(Clone, Copy)]
struct Voice {
    clip: usize,
    pos: f32,
    rate: f32,
    gain: f32,
}

#[derive(Clone)]
enum Backend {
    PipeWire { xdg_runtime_dir: String },
    Alsa { device: String },
    None,
}

fn parse_packed_clips(raw: &[u8]) -> Vec<Vec<i16>> {
    if raw.len() < 8 || &raw[0..4] != b"KTPS" {
        return Vec::new();
    }
    let count = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]) as usize;
    let header_end = 8 + count * 4;
    if count == 0 || raw.len() < header_end {
        return Vec::new();
    }
    let mut lengths = Vec::with_capacity(count);
    for i in 0..count {
        let o = 8 + i * 4;
        lengths.push(u32::from_le_bytes([raw[o], raw[o + 1], raw[o + 2], raw[o + 3]]) as usize);
    }
    let mut clips = Vec::with_capacity(count);
    let mut off = header_end;
    for len in lengths {
        let bytes = len * 2;
        if off + bytes > raw.len() {
            break;
        }
        let mut pcm = Vec::with_capacity(len);
        for j in 0..len {
            let p = off + j * 2;
            pcm.push(i16::from_le_bytes([raw[p], raw[p + 1]]));
        }
        off += bytes;
        clips.push(pcm);
    }
    clips
}

fn is_executable(path: &str) -> bool {
    if let Ok(c) = std::ffi::CString::new(path) {
        unsafe { access(c.as_ptr(), X_OK) == 0 }
    } else {
        false
    }
}

fn runtime_dir_for_uid() -> String {
    if let Ok(v) = env::var("XDG_RUNTIME_DIR") {
        let t = v.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    let uid = unsafe { getuid() };
    format!("/run/user/{uid}")
}

fn detect_alsa_device() -> Option<String> {
    if let Ok(v) = env::var("CPZCAT_AUDIO_DEVICE") {
        let t = v.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("none") || t == "0" {
            return None;
        }
        return Some(t.to_string());
    }

    let cards_txt = fs::read_to_string("/proc/asound/cards").ok()?;
    let mut card_ids: Vec<(i32, String)> = Vec::new();
    for line in cards_txt.lines() {
        let lb = match line.find('[') {
            Some(v) => v,
            None => continue,
        };
        let rb = match line[lb + 1..].find(']') {
            Some(v) => lb + 1 + v,
            None => continue,
        };
        let idx_str = line[..lb].trim().split_whitespace().next().unwrap_or("");
        if let Ok(idx) = idx_str.parse::<i32>() {
            let cid = line[lb + 1..rb].trim();
            if !cid.is_empty() {
                card_ids.push((idx, cid.to_string()));
            }
        }
    }

    let pcm_txt = fs::read_to_string("/proc/asound/pcm").ok()?;
    let mut cands: Vec<(i32, String)> = Vec::new();
    for line in pcm_txt.lines() {
        if !line.contains("playback") {
            continue;
        }
        let prefix = match line.split(':').next() {
            Some(p) => p.trim(),
            None => continue,
        };
        let mut parts = prefix.split('-');
        let card: i32 = match parts.next().and_then(|s| s.parse().ok()) {
            Some(v) => v,
            None => continue,
        };
        let dev: i32 = match parts.next().and_then(|s| s.parse().ok()) {
            Some(v) => v,
            None => continue,
        };
        let cid = match card_ids.iter().find(|(c, _)| *c == card) {
            Some((_, s)) => s,
            None => continue,
        };
        let low = cid.to_ascii_lowercase();
        let rank = if low.contains("es8389") || low.contains("cardputer") {
            0
        } else if low.contains("headphone")
            || low.contains("usb")
            || low.contains("codec")
            || low.contains("audio")
        {
            5
        } else if low.contains("hdmi") {
            90
        } else {
            20
        };
        cands.push((rank, format!("plughw:CARD={cid},DEV={dev}")));
    }
    cands.sort_by_key(|(r, _)| *r);
    cands.into_iter().next().map(|(_, d)| d)
}

fn detect_backend() -> Backend {
    if let Ok(v) = env::var("CPZCAT_AUDIO_DEVICE") {
        let t = v.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("none") || t == "0" {
            return Backend::None;
        }
        if is_executable("/usr/bin/aplay") {
            return Backend::Alsa {
                device: t.to_string(),
            };
        }
    }

    let xdg = runtime_dir_for_uid();
    let pw_sock = format!("{xdg}/pipewire-0");
    if is_executable("/usr/bin/pw-cat") && Path::new(&pw_sock).exists() {
        return Backend::PipeWire {
            xdg_runtime_dir: xdg,
        };
    }

    if is_executable("/usr/bin/aplay") {
        if let Some(dev) = detect_alsa_device() {
            return Backend::Alsa { device: dev };
        }
    }

    Backend::None
}

fn spawn_player(backend: &Backend) -> Option<Child> {
    let mut cmd = match backend {
        Backend::PipeWire { xdg_runtime_dir } => {
            let mut c = Command::new("/usr/bin/pw-cat");
            c.env("XDG_RUNTIME_DIR", xdg_runtime_dir);
            c.args([
                "-p",
                "--raw",
                "--rate",
                "48000",
                "--channels",
                "1",
                "--format",
                "s16",
                "--latency",
                "10ms",
                "--media-role",
                "Notification",
                "-",
            ]);
            c
        }
        Backend::Alsa { device } => {
            let mut c = Command::new("/usr/bin/aplay");
            c.args([
                "-q",
                "-D",
                device.as_str(),
                "-t",
                "raw",
                "-f",
                "S16_LE",
                "-r",
                "48000",
                "-c",
                "1",
                "-B",
                "20000",
                "-F",
                "5000",
            ]);
            c
        }
        Backend::None => return None,
    };

    cmd.stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    // Ensure playback helper exits immediately if cpzcat dies unexpectedly.
    unsafe {
        cmd.pre_exec(|| {
            prctl(PR_SET_PDEATHSIG, SIGTERM);
            Ok(())
        });
    }

    cmd.spawn().ok()
}

pub struct TypingAudio {
    clips: Arc<Vec<Vec<i16>>>,
    backend: Backend,
    fallback_alsa: Option<String>,
    muted: bool,
    voices: Arc<Mutex<Vec<Voice>>>,
    stop_flag: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    last_start_attempt: Option<Instant>,
    key_down_idx: usize,
    key_up_idx: usize,
    space_idx: usize,
    rng: u32,
}

impl TypingAudio {
    pub fn new(start_muted: bool) -> Self {
        let clips = Arc::new(parse_packed_clips(PACKED_CLIPS));
        let backend = detect_backend();
        let fallback_alsa = if is_executable("/usr/bin/aplay") {
            detect_alsa_device()
        } else {
            None
        };

        let backend_desc = match &backend {
            Backend::PipeWire { .. } => "pipewire(pw-cat)".to_string(),
            Backend::Alsa { device } => format!("alsa({device})"),
            Backend::None => "none".to_string(),
        };
        eprintln!(
            "cpzcat: typing audio clips={} backend={} muted={}",
            clips.len(),
            backend_desc,
            start_muted
        );

        let mut engine = Self {
            clips,
            backend,
            fallback_alsa,
            muted: start_muted,
            voices: Arc::new(Mutex::new(Vec::with_capacity(MAX_VOICES))),
            stop_flag: Arc::new(AtomicBool::new(false)),
            running: Arc::new(AtomicBool::new(false)),
            worker: None,
            last_start_attempt: None,
            key_down_idx: 0,
            key_up_idx: 0,
            space_idx: 0,
            rng: 0x9e37_79b9,
        };
        if !start_muted {
            engine.start_stream();
        }
        engine
    }

    pub fn set_muted(&mut self, muted: bool) {
        if self.muted == muted {
            if !muted && !self.running.load(Ordering::Relaxed) {
                self.start_stream();
            }
            return;
        }
        self.muted = muted;
        if muted {
            self.stop_stream();
        } else {
            self.start_stream();
        }
    }

    fn rand_f32(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x as f32) / (u32::MAX as f32)
    }

    fn rand_range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.rand_f32()
    }

    fn trigger_slot(&mut self, slot: usize, base_gain: f32) {
        if self.muted || self.clips.len() < NUM_SLOTS || slot >= self.clips.len() {
            return;
        }
        if matches!(self.backend, Backend::None) {
            return;
        }
        if !self.running.load(Ordering::Relaxed) {
            self.start_stream();
        }
        let gain = base_gain * self.rand_range(0.93, 1.05);
        let rate = self.rand_range(0.985, 1.015);
        if let Ok(mut guard) = self.voices.lock() {
            if guard.len() >= MAX_VOICES {
                guard.remove(0);
            }
            guard.push(Voice {
                clip: slot,
                pos: 0.0,
                rate,
                gain,
            });
        }
    }

    /// Play KuroCat mechanical key-down sound for USB HID usage code.
    pub fn play_key_down(&mut self, hid: u8) {
        let slot = match hid {
            0x2c => {
                let s = SLOT_SPACE0 + (self.space_idx & 1);
                self.space_idx = self.space_idx.wrapping_add(1);
                s
            }
            0x28 => SLOT_ENTER,
            0x2a => SLOT_BACKSPACE,
            _ => {
                let s = SLOT_K0 + (self.key_down_idx % 8);
                self.key_down_idx = self.key_down_idx.wrapping_add(1);
                s
            }
        };
        // Clips peak ~0.42..0.61 -> 0.96 gain delivers crisp tactile thock without clipping
        self.trigger_slot(slot, 0.96);
    }

    /// Play KuroCat mechanical key-up return click for USB HID usage code.
    pub fn play_key_up(&mut self, hid: u8) {
        let slot = match hid {
            0x2c => SLOT_SPACE_UP,
            0x28 => SLOT_ENTER_UP,
            _ => {
                let s = SLOT_UP0 + (self.key_up_idx % 4);
                self.key_up_idx = self.key_up_idx.wrapping_add(1);
                s
            }
        };
        self.trigger_slot(slot, 0.84);
    }

    /// Soft confirmation click when unmuting sound via Alt+M.
    pub fn play_unmute_tick(&mut self) {
        self.trigger_slot(SLOT_K0, 0.72);
    }

    fn start_stream(&mut self) {
        if self.running.load(Ordering::Relaxed)
            || self.clips.is_empty()
            || matches!(self.backend, Backend::None)
        {
            return;
        }
        let now = Instant::now();
        if let Some(prev) = self.last_start_attempt {
            if now.duration_since(prev) < Duration::from_millis(1200) {
                return;
            }
        }
        self.last_start_attempt = Some(now);

        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }

        self.stop_flag.store(false, Ordering::Relaxed);
        self.running.store(true, Ordering::Relaxed);

        let clips = self.clips.clone();
        let voices = self.voices.clone();
        let stop_flag = self.stop_flag.clone();
        let running = self.running.clone();
        let backend = self.backend.clone();
        let fallback_alsa = self.fallback_alsa.clone();

        self.worker = Some(thread::spawn(move || {
            feeder_loop(clips, voices, stop_flag, running, backend, fallback_alsa);
        }));
    }

    pub fn stop_stream(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
        self.running.store(false, Ordering::Relaxed);
        if let Ok(mut guard) = self.voices.lock() {
            guard.clear();
        }
    }
}

impl Drop for TypingAudio {
    fn drop(&mut self) {
        self.stop_stream();
    }
}

fn feeder_loop(
    clips: Arc<Vec<Vec<i16>>>,
    voices: Arc<Mutex<Vec<Voice>>>,
    stop_flag: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    backend: Backend,
    fallback_alsa: Option<String>,
) {
    let mut child = match spawn_player(&backend) {
        Some(c) => c,
        None => {
            if let Some(dev) = fallback_alsa {
                match spawn_player(&Backend::Alsa { device: dev }) {
                    Some(c) => c,
                    None => {
                        running.store(false, Ordering::Relaxed);
                        return;
                    }
                }
            } else {
                running.store(false, Ordering::Relaxed);
                return;
            }
        }
    };

    let mut stdin = match child.stdin.take() {
        Some(s) => s,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            running.store(false, Ordering::Relaxed);
            return;
        }
    };

    // Shrink kernel pipe buffer from default 64 KB (683 ms) down to 4 KB (42 ms max)
    unsafe {
        let _ = fcntl(stdin.as_raw_fd(), F_SETPIPE_SZ, 4096);
    }

    let chunk_dur = Duration::from_micros((CHUNK_FRAMES as u64 * 1_000_000) / SAMPLE_RATE as u64);
    let mut mix_f32 = [0.0f32; CHUNK_FRAMES];
    let mut out_bytes = [0u8; CHUNK_FRAMES * 2];

    // Pre-prime only 10 ms (2 chunks), then pace strictly at 5 ms wall-clock cadence
    let mut next_tick = Instant::now() - chunk_dur * 2;

    while !stop_flag.load(Ordering::Relaxed) {
        mix_f32.fill(0.0);
        if let Ok(mut guard) = voices.lock() {
            let mut vi = 0usize;
            while vi < guard.len() {
                let v = &mut guard[vi];
                let pcm = &clips[v.clip];
                let len = pcm.len();
                let mut finished = false;
                for sample_out in mix_f32.iter_mut() {
                    let idx = v.pos as usize;
                    if idx >= len {
                        finished = true;
                        break;
                    }
                    let frac = v.pos - idx as f32;
                    let s0 = pcm[idx] as f32;
                    let s1 = if idx + 1 < len { pcm[idx + 1] as f32 } else { 0.0 };
                    *sample_out += (s0 + (s1 - s0) * frac) * v.gain;
                    v.pos += v.rate;
                }
                if finished || (v.pos as usize) >= len {
                    guard.remove(vi);
                } else {
                    vi += 1;
                }
            }
        }

        for (i, &s) in mix_f32.iter().enumerate() {
            let clamped = s.clamp(-32767.0, 32767.0) as i16;
            let le = clamped.to_le_bytes();
            out_bytes[i * 2] = le[0];
            out_bytes[i * 2 + 1] = le[1];
        }

        if stdin.write_all(&out_bytes).is_err() {
            break;
        }

        next_tick += chunk_dur;
        let now = Instant::now();
        if next_tick > now {
            thread::sleep(next_tick - now);
        } else if now.duration_since(next_tick) > Duration::from_millis(20) {
            // Re-anchor after a heavy stall so we never burst-fill the pipe buffer
            next_tick = now;
        }
    }

    drop(stdin);
    for _ in 0..16 {
        if let Ok(Some(_)) = child.try_wait() {
            running.store(false, Ordering::Relaxed);
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
    let _ = child.kill();
    let _ = child.wait();
    running.store(false, Ordering::Relaxed);
}
