// hw.rs — Cardputer Zero hardware utilities (zero external crates):
//   1. HeadphoneJack: non-blocking 3.5mm jack plug monitor via
//      /sys/class/input/event*/device/name + EVIOCGSW bit 2 (SW_HEADPHONE_INSERT).
//   2. DesktopGuard: reversibly SIGSTOPs background desktop helpers (`wf-panel-pi`,
//      `pcmanfm --desktop`, and non-ancestor `M5CardputerZero-APPLaunch`) while
//      cpzcat owns /dev/fb0, preventing clock/battery/WiFi panel repaints from
//      flashing over the framebuffer, and ALWAYS resumes them via SIGCONT on drop.

use std::collections::HashSet;
use std::ffi::CString;
use std::fs;
use std::os::raw::{c_char, c_int, c_ulong, c_void};
use std::os::unix::fs::MetadataExt;
use std::sync::Mutex;

const O_RDONLY: c_int = 0;
const O_NONBLOCK: c_int = 0o4000;
const SW_HEADPHONE_INSERT_BIT: u64 = 1 << 2;
// Linux aarch64/x86_64: _IOC(_IOC_READ=2, 'E'=0x45, 0x1b, 8) = 0x8008451b
const EVIOCGSW_8: c_ulong = 0x8008_451b;

const SIGCONT: c_int = 18;
const SIGSTOP: c_int = 19;

extern "C" {
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn getpid() -> c_int;
    fn getuid() -> u32;
}

// --------------------------------------------------------- HeadphoneJack

pub struct HeadphoneJack {
    fd: c_int,
    dev_path: Option<String>,
    last_state: Option<bool>,
}

impl HeadphoneJack {
    pub fn open() -> Self {
        let mut jack = Self {
            fd: -1,
            dev_path: None,
            last_state: None,
        };
        jack.try_discover();
        jack
    }

    fn try_discover(&mut self) {
        if self.fd >= 0 {
            return;
        }
        let entries = match fs::read_dir("/sys/class/input") {
            Ok(e) => e,
            Err(_) => return,
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.starts_with("event"))
            .collect();
        names.sort();

        for ev in names {
            let name_path = format!("/sys/class/input/{ev}/device/name");
            let dev_name = match fs::read_to_string(&name_path) {
                Ok(s) => s.trim().to_string(),
                Err(_) => continue,
            };
            let lower = dev_name.to_ascii_lowercase();
            if lower.contains("headphone") || lower.contains("headset") {
                let dev = format!("/dev/input/{ev}");
                if let Ok(cpath) = CString::new(dev.as_str()) {
                    let fd = unsafe { open(cpath.as_ptr(), O_RDONLY | O_NONBLOCK) };
                    if fd >= 0 {
                        eprintln!("cpzcat: headphone jack monitor bound to {dev} ({dev_name})");
                        self.fd = fd;
                        self.dev_path = Some(dev);
                        return;
                    }
                }
            }
        }
    }

    /// Read current physical 3.5mm headphone plug state (`Some(true)` = plugged in).
    pub fn read_inserted(&mut self) -> Option<bool> {
        if self.fd < 0 {
            self.try_discover();
        }
        if self.fd < 0 {
            return None;
        }
        let mut buf = [0u8; 8];
        let rc = unsafe { ioctl(self.fd, EVIOCGSW_8, buf.as_mut_ptr() as *mut c_void) };
        if rc < 0 {
            unsafe {
                close(self.fd);
            }
            self.fd = -1;
            return None;
        }
        let bits = u64::from_le_bytes(buf);
        Some((bits & SW_HEADPHONE_INSERT_BIT) != 0)
    }

    /// Returns `Some(new_state)` only when the hardware plug state changes
    /// (including the very first valid read).
    pub fn poll_change(&mut self) -> Option<bool> {
        let cur = self.read_inserted()?;
        if self.last_state != Some(cur) {
            self.last_state = Some(cur);
            Some(cur)
        } else {
            None
        }
    }

    pub fn is_available(&self) -> bool {
        self.fd >= 0
    }
}

impl Drop for HeadphoneJack {
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe {
                close(self.fd);
            }
            self.fd = -1;
        }
    }
}

// --------------------------------------------------------- DesktopGuard

static HELD_PIDS: Mutex<Vec<c_int>> = Mutex::new(Vec::new());

fn ancestor_pids() -> HashSet<c_int> {
    let mut anc = HashSet::new();
    let mut cur = unsafe { getpid() };
    for _ in 0..32 {
        if cur <= 1 || !anc.insert(cur) {
            break;
        }
        let st = fs::read_to_string(format!("/proc/{cur}/status")).unwrap_or_default();
        let mut ppid: c_int = 0;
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
    anc
}

fn is_process_stopped(pid: c_int) -> bool {
    let st = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    for line in st.lines() {
        if let Some(rest) = line.strip_prefix("State:") {
            if let Some(ch) = rest.trim_start().chars().next() {
                return ch == 'T' || ch == 't';
            }
        }
    }
    false
}

fn read_cmdline(pid: c_int) -> Vec<String> {
    let raw = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    raw.split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect()
}

pub fn resume_all_held() {
    let mut guard = match HELD_PIDS.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    for &pid in guard.iter() {
        if pid > 1 {
            unsafe {
                kill(pid, SIGCONT);
            }
        }
    }
    guard.clear();
}

pub struct DesktopGuard {
    active: bool,
}

impl DesktopGuard {
    /// Reversibly SIGSTOP same-user desktop panel helpers (`wf-panel-pi`,
    /// `pcmanfm --desktop`, and non-ancestor `M5CardputerZero-APPLaunch`) while
    /// cpzcat owns `/dev/fb0`. Never stops ancestor processes.
    pub fn suspend() -> Self {
        let my_uid = unsafe { getuid() };
        let ancestors = ancestor_pids();
        let mut stopped = Vec::new();

        if let Ok(entries) = fs::read_dir("/proc") {
            for ent in entries.flatten() {
                let name = ent.file_name();
                let pid: c_int = match name.to_string_lossy().parse() {
                    Ok(p) if p > 1 => p,
                    _ => continue,
                };
                if ancestors.contains(&pid) {
                    continue;
                }
                let pdir = format!("/proc/{pid}");
                let uid = match fs::metadata(&pdir) {
                    Ok(m) => m.uid(),
                    Err(_) => continue,
                };
                if uid != my_uid {
                    continue;
                }
                let args = read_cmdline(pid);
                if args.is_empty() {
                    continue;
                }
                let base = args[0].rsplit('/').next().unwrap_or(&args[0]);
                let matched = if base == "wf-panel-pi" {
                    true
                } else if base == "pcmanfm" {
                    args.iter().skip(1).any(|a| a == "--desktop")
                } else {
                    base == "M5CardputerZero-APPLaunch"
                };
                if !matched || is_process_stopped(pid) {
                    continue;
                }
                if unsafe { kill(pid, SIGSTOP) } == 0 {
                    stopped.push(pid);
                    if let Ok(mut guard) = HELD_PIDS.lock() {
                        guard.push(pid);
                    }
                }
            }
        }

        if !stopped.is_empty() {
            eprintln!("cpzcat: DesktopGuard suspended helper pids={stopped:?}");
        }
        Self { active: true }
    }

    pub fn resume(&mut self) {
        if self.active {
            self.active = false;
            resume_all_held();
        }
    }
}

impl Drop for DesktopGuard {
    fn drop(&mut self) {
        self.resume();
    }
}
