#!/usr/bin/env python3
"""cpzbtkbd - Cardputer Zero as a Bluetooth (BLE HID / HOGP) keyboard.

Reads physical keystrokes directly from Linux evdev (/dev/input/cardputer-zero-internal,
tca8418c 3-layer matrix; --stdin VT fallback available) and forwards them over
BLE HID over GATT (service 0x1812) while driving the on-device cpzcat pet HUD.

Local hotkeys (intercepted on device, never forwarded to the paired host):
  - Alt+1 / Alt+2 / Alt+3 : switch between up to 3 paired BLE host slots
  - Alt+P                 : pair a new host (prefers an empty slot)
  - Alt+Backspace         : unbind/clear active slot and re-open pairing
  - Alt+D                 : toggle 2D / 3D renderer
  - Alt+C / Shift+Alt+C   : cycle 6 official KuroCat coats
  - Alt+M                 : mute / unmute mechanical key sounds
  - Alt+H                 : toggle gaming headset (3.5mm jack auto-detects)
  - Alt+Q / Alt+W / Alt+E : orbit 3D camera left / reset / right
  - Alt+/ or Shift+Alt+H  : toggle on-screen shortcut help overlay

Quit by holding Esc for 3 seconds (visual countdown), Alt+Esc, or Ctrl+\\
(a short Esc tap still forwards ESC to the paired host).
"""

import argparse
import fcntl
import json
import math
import os
import queue
import re
import select
import shutil
import signal
import socket
import struct
import subprocess
import sys
import termios
import threading
import time
import tty

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

LOG_PATH = "/tmp/cpzbtkbd.log"


def log(msg):
    try:
        line = time.strftime("%H:%M:%S ") + str(msg) + "\n"
        with open(LOG_PATH, "a") as f:
            f.write(line)
    except Exception:
        pass


# --------------------------------------------------------------- screen hook
# Every keystroke and BT status update is announced to the on-device pet
# (cpzcat) over a unix datagram socket. Best effort: if the pet is not running,
# the send is dropped silently without ever affecting BLE typing.

KEY_SOCK = "/tmp/cpzcat.keys"
_key_sock = [None]


def _key_socket():
    if _key_sock[0] is None:
        try:
            s = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
            s.setblocking(False)
            _key_sock[0] = s
        except OSError:
            _key_sock[0] = False
    return _key_sock[0] or None


def _send_ui(payload):
    s = _key_socket()
    if not s:
        return
    try:
        s.sendto(payload, KEY_SOCK)
    except OSError:
        pass


def notify_ui(mods=0, usage=0):
    if usage:
        _send_ui(("K %02x %02x\n" % (usage & 0xff, mods & 0xff)).encode("ascii"))
    else:
        _send_ui(b"k")


def notify_ui_up(usage=0):
    if usage:
        _send_ui(("U %02x\n" % (usage & 0xff)).encode("ascii"))


def notify_cmd(cmd):
    _send_ui((cmd + "\n").encode("ascii"))


def notify_toast(text):
    safe = (text or "").replace("\n", " ").replace("\r", " ")[:24]
    if safe:
        _send_ui(("T %s\n" % safe).encode("ascii", "ignore"))


def notify_exit_hold(pct, rem_secs):
    _send_ui(("E %d %d\n" % (int(pct), int(rem_secs))).encode("ascii"))


def notify_slots(active_slot, slot_mask, link_mode, host):
    safe_host = (host or "-").replace("\n", " ").replace("\r", " ")[:24]
    msg = "D %d %d %s %s\n" % (int(active_slot), int(slot_mask), link_mode, safe_host)
    _send_ui(msg.encode("ascii", "ignore"))


def notify_status(connected, notify, sent, passkey, host):
    pk = ("%06d" % passkey) if passkey is not None else "-"
    safe_host = (host or "-").replace("\n", " ").replace("\r", " ")[:32]
    msg = "S %d %d %d %s %s\n" % (
        1 if connected else 0,
        1 if notify else 0,
        int(sent),
        pk,
        safe_host,
    )
    _send_ui(msg.encode("utf-8", "ignore"))


def _find_cpzcat():
    cands = (
        "/usr/share/APPLaunch/bin/cpzcat",
        "/usr/local/bin/cpzcat",
        "/home/pi/cpzcat/target/release/cpzcat",
        os.path.join(os.path.dirname(os.path.abspath(__file__)),
                     "cpzcat", "target", "release", "cpzcat"),
    )
    for p in cands:
        if os.path.isfile(p) and os.access(p, os.X_OK):
            return p
    return None

BLUEZ = "org.bluez"
ADAPTER = "/org/bluez/hci0"
HID_UUID = "00001812-0000-1000-8000-00805f9b34fb"
# Pin the HID GATT service to a fixed handle (BlueZ 5.55+ GattService1.Handle).
# Without a fixed handle, BlueZ allocates monotonically higher handles on every
# app restart (0x001d -> 0x0047 -> ... -> 0x02d2), causing Windows to spawn
# ghost BTHLEDEVICE HID instances / stall in WAIT.. after Service Changed, and
# causing iOS to keep stale cached HID handles. 0x0500 stays far above BlueZ's
# built-in GAP/GATT/DIS and PipeWire MIDI handles; falls back to auto if rejected.
HID_SERVICE_HANDLE = 0x0500

APP_PATH = "/org/cpz/btkbd"
SVC_PATH = APP_PATH + "/service0"
ADV_PATH = APP_PATH + "/advertisement"
AGENT_PATH = APP_PATH + "/agent"

# ---------------------------------------------------- BLE & Wi-Fi radio tuning
# On Raspberry Pi CM0 (Broadcom/Cypress 2.4 GHz Wi-Fi/BLE combo), hosts such as
# iPhone initially negotiate a short supervision timeout (e.g. 420 ms) that
# drops under 2.4 GHz Wi-Fi/BLE coexistence jitter, while Windows BthLEHid.sys
# actively overrides the link back to 45 ms / latency=4 (~225 ms wake delay)
# ~1.5 s after StartNotify. As a BLE Peripheral, CPZ requests low-latency,
# high-tolerance parameters via `hcitool lecup` (min=12/15ms, max=12/15ms with
# max=24/30ms fallback, latency=0, timeout=600/6s) AFTER GATT discovery,
# StartNotify, LE advertising OFF, and Windows's BthLEHid parameter request
# have all settled (~4.0 s after StartNotify, or ~5.0 s after cached reconnect
# when StartNotify is already True). Never firing lecup mid-discovery prevents
# Instant Passed (0x28 / ENOSYS 38) drops on Windows 10/11.
# Requires one-time file capabilities on hcitool (no root app needed):
#   sudo setcap cap_net_admin,cap_net_raw+ep /usr/bin/hcitool
# Controlled by env CPZ_BT_TUNE: set to "0"/"off"/"false" to disable tuning.
BLE_CONN_MIN_INTERVAL = 12     # 15 ms (units of 1.25 ms; Apple BLE HID compliant)
BLE_CONN_MAX_INTERVAL = 12     # 15 ms (keeps Windows at 15 ms instead of 30 ms)
BLE_CONN_FALLBACK_MAX = 24     # 30 ms fallback if a Central rejects min == max
BLE_CONN_LATENCY = 0           # 0 skipped events for crisp low-latency typing
BLE_SUPERVISION_TIMEOUT = 600  # 6000 ms = 6 s (units of 10 ms)
BLE_LECUP_TIMEOUT_S = 8.0      # hcitool cmd_lecup waits up to 5000 ms internally
BLE_LECUP_CONNECT_DELAY_S = 5.0  # cached reconnect delay (only when StartNotify already True)
BLE_LECUP_NOTIFY_DELAY_S = 4.0   # post-StartNotify delay (beats Windows 45ms/lat=4 override)
BLE_LECUP_ENC_WAIT_S = 6.0       # poll up to 6 s for ENCRYPT before giving up
BLE_KEY_HOLD_S = 0.022           # 22 ms press hold (> 15 ms BLE interval -> distinct events)
BLE_KEY_GAP_S = 0.018            # 18 ms post-release gap (prevents release/press collision)
BLE_ADV_MIN_INTERVAL_MS = 20   # 20 ms fast-connectable HID advertising (BlueZ default is 1280 ms)
BLE_ADV_MAX_INTERVAL_MS = 40   # 40 ms max interval for fast Windows/iOS discovery & reconnect
HCITOOL_SETCAP_CMD = "sudo setcap cap_net_admin,cap_net_raw+ep /usr/bin/hcitool"
WIFI_POWERSAVE_CMD = "sudo iw dev wlan0 set power_save off"


def _bt_tune_enabled():
    raw = os.environ.get("CPZ_BT_TUNE", "").strip().lower()
    return raw not in ("0", "false", "off", "no")


def _find_sys_bin(name):
    found = shutil.which(name)
    if found:
        return found
    for d in ("/usr/sbin", "/sbin", "/usr/bin", "/bin"):
        cand = os.path.join(d, name)
        if os.path.isfile(cand) and os.access(cand, os.X_OK):
            return cand
    return None


def _run_sys_cmd(argv, timeout=3.0):
    """Run a system command best-effort; returns (rc, stdout, stderr, timed_out)."""
    try:
        res = subprocess.run(
            argv,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            timeout=timeout,
        )
        return res.returncode, (res.stdout or "").strip(), (res.stderr or "").strip(), False
    except subprocess.TimeoutExpired as e:
        out = (e.stdout.decode("utf-8", "ignore") if isinstance(e.stdout, bytes) else (e.stdout or "")).strip()
        err = (e.stderr.decode("utf-8", "ignore") if isinstance(e.stderr, bytes) else (e.stderr or "")).strip()
        return 110, out, err or "timeout", True
    except (OSError, subprocess.SubprocessError) as e:
        return -1, "", str(e), False


def _has_file_cap(getcap_out, cap_name):
    """Return True if `getcap` output grants `cap_name` with both e and p flags."""
    target = cap_name.lower()
    for token in (getcap_out or "").split():
        m = re.match(r"^([a-z0-9_,]+)[+=]([a-z]+)$", token.lower())
        if not m:
            continue
        names = [n.strip() for n in m.group(1).split(",") if n.strip()]
        flags = m.group(2)
        if target in names and "e" in flags and "p" in flags:
            return True
    return False


def _check_hcitool_caps(hcitool_bin):
    """Verify hcitool has cap_net_admin,cap_net_raw+ep (re-checked every time; apt upgrades reset caps).

    Returns (ok, reason). When already running as root, returns (True, "root").
    When `getcap` is unavailable, returns (None, "no-getcap") so caller may still try.
    """
    if hasattr(os, "geteuid") and os.geteuid() == 0:
        return True, "root"
    getcap_bin = _find_sys_bin("getcap")
    if not getcap_bin:
        return None, "getcap not found"
    real_path = os.path.realpath(hcitool_bin)
    rc, out, err, _timed_out = _run_sys_cmd([getcap_bin, real_path], timeout=2.0)
    if rc != 0:
        return None, err or ("getcap rc=%d" % rc)
    if _has_file_cap(out, "cap_net_admin") and _has_file_cap(out, "cap_net_raw"):
        return True, out
    return False, out or "none"


def _is_perm_error(msg):
    low = (msg or "").lower()
    return (
        "operation not permitted" in low
        or "permission denied" in low
        or "(1)" in low
        or "(-1)" in low
    )


def _is_lecup_timeout(rc, msg, timed_out):
    if timed_out or rc == 110:
        return True
    low = (msg or "").lower()
    return "(110)" in low or "connection timed out" in low


def _disable_wifi_powersave():
    """Turn off 2.4 GHz Wi-Fi power_save on wlan0 if present (suggest sudo if unprivileged)."""
    if not os.path.isdir("/sys/class/net/wlan0"):
        return False
    iw_bin = _find_sys_bin("iw")
    if not iw_bin:
        log("wifi tune: iw not found; suggest: %s" % WIFI_POWERSAVE_CMD)
        return False
    rc_g, out_g, _err_g, _to_g = _run_sys_cmd([iw_bin, "dev", "wlan0", "get", "power_save"], timeout=2.0)
    if rc_g == 0 and "power save: off" in out_g.lower():
        log("wifi tune: wlan0 power_save already off")
        return True
    rc, out, err, _to = _run_sys_cmd([iw_bin, "dev", "wlan0", "set", "power_save", "off"], timeout=2.0)
    if rc == 0:
        log("wifi tune: wlan0 power_save off")
        return True
    detail = (err or out or ("rc=%d" % rc)).splitlines()[0][:120]
    if _is_perm_error(detail) or (hasattr(os, "geteuid") and os.geteuid() != 0):
        log("wifi tune: wlan0 power_save off requires root (%s); suggest: %s" % (detail, WIFI_POWERSAVE_CMD))
    else:
        log("wifi tune: wlan0 power_save off failed (%s)" % detail)
    return False


def _parse_le_conn(hcitool_con_out, peer_addr=""):
    """Extract (handle, encrypted) for active LE peer from `hcitool con` output.

    `encrypted` is True if `lm` includes `ENCRYPT`, False if `lm` is present
    without `ENCRYPT`, or None if `lm` flags are absent in the output line.
    """
    matched_line = None
    if peer_addr:
        pat = re.compile(
            r"\bLE\s+" + re.escape(peer_addr) + r"\b.*?\bhandle\s+(\d+)(.*)$",
            re.IGNORECASE,
        )
        for line in (hcitool_con_out or "").splitlines():
            m = pat.search(line)
            if m:
                matched_line = (m.group(1), m.group(2))
                break
    if matched_line is None:
        # Single-connection fallback (e.g. if controller reports an unmapped RPA)
        all_le = re.findall(
            r"\bLE\s+[0-9A-Fa-f:]{17}\s+handle\s+(\d+)(.*)$",
            hcitool_con_out or "",
            re.MULTILINE,
        )
        if len(all_le) == 1:
            matched_line = all_le[0]
    if matched_line is None:
        return None, None
    handle, tail = matched_line
    lm = re.search(r"\blm\s+(.*)$", tail, re.IGNORECASE)
    if not lm:
        return handle, None
    flags = set(lm.group(1).upper().split())
    return handle, ("ENCRYPT" in flags)


def _parse_le_handle(hcitool_con_out, peer_addr=""):
    """Extract active LE connection handle from `hcitool con` output."""
    handle, _encrypted = _parse_le_conn(hcitool_con_out, peer_addr)
    return handle


def _tune_ble_active_conn(peer_addr, trigger="connect", require_encrypted=True, abort_fn=None):
    """Request low-latency BLE connection parameters from Central via `hcitool lecup`.

    Re-checks file capabilities on `hcitool` every invocation (bluez upgrades
    reset capabilities). Polls briefly for ENCRYPT instead of giving up when
    re-encryption takes >1.5 s, retries once on transient LMP collisions, and
    falls back from min=max=12 (15 ms) to min=12..max=24 (15-30 ms) if a
    Central rejects min == max. Treats ETIMEDOUT(110) as likely applied.
    """
    hcitool_bin = _find_sys_bin("hcitool")
    if not hcitool_bin:
        log("ble tune[%s]: hcitool not found; skipped" % trigger)
        return False

    cap_ok, cap_info = _check_hcitool_caps(hcitool_bin)
    if cap_ok is False:
        log("ble tune[%s]: %s missing cap_net_admin,cap_net_raw+ep (%s); suggest: %s" % (
            trigger, hcitool_bin, cap_info, HCITOOL_SETCAP_CMD))
        return False

    def _aborted():
        return bool(abort_fn and abort_fn())

    def _sleep_abortable(sec):
        end = time.monotonic() + sec
        while time.monotonic() < end:
            if _aborted():
                return True
            time.sleep(min(0.2, max(0.0, end - time.monotonic())))
        return _aborted()

    def _find_encrypted_handle(wait_s):
        deadline = time.monotonic() + wait_s
        last_handle = None
        last_unenc = False
        while True:
            if _aborted():
                return None, "aborted"
            rc, con_out, con_err, _to = _run_sys_cmd([hcitool_bin, "con"], timeout=2.0)
            if rc != 0:
                detail = (con_err or con_out or ("rc=%d" % rc)).splitlines()[0][:120]
                if _is_perm_error(detail):
                    log("ble tune[%s]: hcitool con no permission (%s); suggest: %s" % (
                        trigger, detail, HCITOOL_SETCAP_CMD))
                else:
                    log("ble tune[%s]: hcitool con failed (%s)" % (trigger, detail))
                return None, "error"
            handle, is_encrypted = _parse_le_conn(con_out, peer_addr)
            if handle:
                last_handle = handle
                if (not require_encrypted) or (is_encrypted is not False):
                    return handle, "ok"
                last_unenc = True
            if time.monotonic() >= deadline:
                if last_handle and last_unenc:
                    log("ble tune[%s]: handle=%s still unencrypted after %.1fs; deferring lecup" % (
                        trigger, last_handle, wait_s))
                else:
                    log("ble tune[%s]: no active LE handle found for %s" % (trigger, peer_addr or "?"))
                return None, "defer"
            if _sleep_abortable(0.4):
                return None, "aborted"

    handle, status = _find_encrypted_handle(BLE_LECUP_ENC_WAIT_S)
    if status != "ok" or not handle:
        return False

    attempts = [
        (BLE_CONN_MIN_INTERVAL, BLE_CONN_MAX_INTERVAL),
        (BLE_CONN_MIN_INTERVAL, BLE_CONN_MAX_INTERVAL),
        (BLE_CONN_MIN_INTERVAL, BLE_CONN_FALLBACK_MAX),
    ]
    for idx, (min_iv, max_iv) in enumerate(attempts):
        if idx > 0:
            if _sleep_abortable(1.5 if idx == 1 else 1.0):
                return False
            handle, status = _find_encrypted_handle(1.0)
            if status != "ok" or not handle:
                return False
        rc, out, err, timed_out = _run_sys_cmd(
            [
                hcitool_bin, "lecup",
                "--handle", str(handle),
                "--min", str(min_iv),
                "--max", str(max_iv),
                "--latency", str(BLE_CONN_LATENCY),
                "--timeout", str(BLE_SUPERVISION_TIMEOUT),
            ],
            timeout=BLE_LECUP_TIMEOUT_S,
        )
        if rc == 0:
            log("ble tune[%s]: hcitool lecup handle=%s ok (min=%d max=%d lat=%d timeout=%d)" % (
                trigger, handle, min_iv, max_iv, BLE_CONN_LATENCY, BLE_SUPERVISION_TIMEOUT))
            return True

        detail = (err or out or ("rc=%d" % rc)).splitlines()[0][:120]
        if _is_lecup_timeout(rc, detail, timed_out):
            # hcitool lecup commonly returns ETIMEDOUT(110) when it misses the HCI
            # Command Complete event even though the Central accepted the update.
            # Do NOT retry to avoid spamming the Central with repeated L2CAP requests.
            log("ble tune[%s]: hcitool lecup handle=%s timed out (110); likely applied, not retrying (%s)" % (
                trigger, handle, detail))
            return True

        if _is_perm_error(detail):
            log("ble tune[%s]: hcitool lecup handle=%s no permission (%s); suggest: %s" % (
                trigger, handle, detail, HCITOOL_SETCAP_CMD))
            return False

        if idx < len(attempts) - 1:
            log("ble tune[%s]: hcitool lecup handle=%s attempt %d (min=%d max=%d) failed (%s); retrying" % (
                trigger, handle, idx + 1, min_iv, max_iv, detail))
        else:
            log("ble tune[%s]: hcitool lecup handle=%s failed (%s)" % (trigger, handle, detail))
    return False

# ---------------------------------------------------------------- HID report

MOD_LCTRL, MOD_LSHIFT, MOD_LALT, MOD_LMETA = 0x01, 0x02, 0x04, 0x08
MOD_RCTRL, MOD_RSHIFT, MOD_RALT, MOD_RMETA = 0x10, 0x20, 0x40, 0x80

REPORT_MAP = bytes([
    0x05, 0x01,        # Usage Page (Generic Desktop)
    0x09, 0x06,        # Usage (Keyboard)
    0xA1, 0x01,        # Collection (Application)
    0x85, 0x01,        #   Report ID (1)
    0x05, 0x07,        #   Usage Page (Key Codes)
    0x19, 0xE0,        #   Usage Minimum (224)
    0x29, 0xE7,        #   Usage Maximum (231)
    0x15, 0x00,        #   Logical Minimum (0)
    0x25, 0x01,        #   Logical Maximum (1)
    0x75, 0x01,        #   Report Size (1)
    0x95, 0x08,        #   Report Count (8)
    0x81, 0x02,        #   Input (Data,Var,Abs)  ; modifier byte
    0x95, 0x01,        #   Report Count (1)
    0x75, 0x08,        #   Report Size (8)
    0x81, 0x01,        #   Input (Const)         ; reserved
    0x95, 0x05,        #   Report Count (5)
    0x75, 0x01,        #   Report Size (1)
    0x05, 0x08,        #   Usage Page (LEDs)
    0x19, 0x01,        #   Usage Minimum (1)
    0x29, 0x05,        #   Usage Maximum (5)
    0x91, 0x02,        #   Output (Data,Var,Abs) ; LEDs
    0x95, 0x01,        #   Report Count (1)
    0x75, 0x03,        #   Report Size (3)
    0x91, 0x01,        #   Output (Const)        ; padding
    0x95, 0x06,        #   Report Count (6)
    0x75, 0x08,        #   Report Size (8)
    0x15, 0x00,        #   Logical Minimum (0)
    0x25, 0x65,        #   Logical Maximum (101)
    0x05, 0x07,        #   Usage Page (Key Codes)
    0x19, 0x00,        #   Usage Minimum (0)
    0x29, 0x65,        #   Usage Maximum (101)
    0x81, 0x00,        #   Input (Data,Array)
    0xC0,              # End Collection
])

# key usage ids
K_ENTER, K_ESC, K_BACKSPACE, K_TAB, K_SPACE = 0x28, 0x29, 0x2A, 0x2B, 0x2C
K_CAPS = 0x39
K_UP, K_DOWN, K_LEFT, K_RIGHT = 0x52, 0x51, 0x50, 0x4F
K_INSERT, K_HOME, K_PGUP, K_DELETE, K_END, K_PGDN = 0x49, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E

_CHARS = {}
for _i, _c in enumerate("abcdefghijklmnopqrstuvwxyz"):
    _CHARS[_c] = (0, 0x04 + _i)
for _i, _c in enumerate("1234567890"):
    _CHARS[_c] = (0, 0x1E + _i)
for _c, _k in {"-": 0x2D, "=": 0x2E, "[": 0x2F, "]": 0x30, "\\": 0x31,
               ";": 0x33, "'": 0x34, "`": 0x35, ",": 0x36, ".": 0x37, "/": 0x38,
               " ": K_SPACE, "\n": K_ENTER, "\r": K_ENTER, "\t": K_TAB,
               "\x7f": K_BACKSPACE, "\x08": K_BACKSPACE}.items():
    _CHARS[_c] = (0, _k)
for _c, _k in {"!": 0x1E, "@": 0x1F, "#": 0x20, "$": 0x21, "%": 0x22, "^": 0x23,
               "&": 0x24, "*": 0x25, "(": 0x26, ")": 0x27, "_": 0x2D, "+": 0x2E,
               "{": 0x2F, "}": 0x30, "|": 0x31, ":": 0x33, '"': 0x34, "~": 0x35,
               "<": 0x36, ">": 0x37, "?": 0x38}.items():
    _CHARS[_c] = (MOD_LSHIFT, _k)
for _i, _c in enumerate("ABCDEFGHIJKLMNOPQRSTUVWXYZ"):
    _CHARS[_c] = (MOD_LSHIFT, 0x04 + _i)

_SEQS = {
    "\x1b[A": (0, K_UP), "\x1b[B": (0, K_DOWN),
    "\x1b[C": (0, K_RIGHT), "\x1b[D": (0, K_LEFT),
    "\x1b[H": (0, K_HOME), "\x1b[F": (0, K_END),
    "\x1bOH": (0, K_HOME), "\x1bOF": (0, K_END),
    "\x1b[1~": (0, K_HOME), "\x1b[4~": (0, K_END),
    "\x1b[2~": (0, K_INSERT), "\x1b[3~": (0, K_DELETE),
    "\x1b[5~": (0, K_PGUP), "\x1b[6~": (0, K_PGDN),
    "\x1b[Z": (MOD_LSHIFT, K_TAB),
    "\x1bOP": (0, 0x3A), "\x1bOQ": (0, 0x3B),
    "\x1bOR": (0, 0x3C), "\x1bOS": (0, 0x3D),
    "\x1b[15~": (0, 0x3E), "\x1b[17~": (0, 0x3F), "\x1b[18~": (0, 0x40),
    "\x1b[19~": (0, 0x41), "\x1b[20~": (0, 0x42), "\x1b[21~": (0, 0x43),
    "\x1b[23~": (0, 0x44), "\x1b[24~": (0, 0x45),
}


def char_to_key(ch):
    """Return (modifier, usage) or None."""
    if ch in _CHARS:
        return _CHARS[ch]
    o = ord(ch)
    if 0x01 <= o <= 0x1A:            # Ctrl+letter
        return (MOD_LCTRL, 0x04 + o - 1)
    return None


# --------------------------------------------------------- Linux evdev input
# Direct hardware keyboard reading (Cardputer Zero tca8418c 3-layer matrix:
# base + SYM layer per /usr/share/keymaps/tca8418_keypad_m5stack_keymap.map +
# FN layer). Reading evdev directly fixes Alt+<key> hotkeys (which APPLaunch's
# embedded Terminal=true PTY swallows) and provides genuine key-up events for
# mechanical switch release audio.

EV_KEY = 0x01
_EV_STRUCT = struct.Struct("llHHi")

_EVDEV_MODS = {
    29: MOD_LCTRL,   # KEY_LEFTCTRL
    42: MOD_LSHIFT,  # KEY_LEFTSHIFT
    56: MOD_LALT,    # KEY_LEFTALT
    125: MOD_LMETA,  # KEY_LEFTMETA
    97: MOD_RCTRL,   # KEY_RIGHTCTRL
    54: MOD_RSHIFT,  # KEY_RIGHTSHIFT
    100: MOD_RALT,   # KEY_RIGHTALT
    126: MOD_RMETA,  # KEY_RIGHTMETA
}

# Hardware layer toggles & system media/backlight keys (never sent as HID keys)
_EVDEV_IGNORE = frozenset({
    383,  # KEY_FN  (CPZ SYM layer toggle)
    389,  # KEY_DVD (CPZ FN layer toggle)
    113, 114, 115,  # MUTE / VOLDOWN / VOLUP
    138,            # HELP
    163, 164, 165,  # NEXT / PLAYPAUSE / PREV
    224, 225,       # BRIGHTNESSDOWN / BRIGHTNESSUP
})

_EVDEV_BASE = {
    1: K_ESC,
    2: 0x1E, 3: 0x1F, 4: 0x20, 5: 0x21, 6: 0x22,
    7: 0x23, 8: 0x24, 9: 0x25, 10: 0x26, 11: 0x27,
    14: K_BACKSPACE,
    15: K_TAB,
    16: 0x14, 17: 0x1A, 18: 0x08, 19: 0x15, 20: 0x17,  # Q W E R T
    21: 0x1C, 22: 0x18, 23: 0x0C, 24: 0x12, 25: 0x13,  # Y U I O P
    28: K_ENTER,
    30: 0x04, 31: 0x16, 32: 0x07, 33: 0x09, 34: 0x0A,  # A S D F G
    35: 0x0B, 36: 0x0D, 37: 0x0E, 38: 0x0F,            # H J K L
    44: 0x1D, 45: 0x1B, 46: 0x06, 47: 0x19, 48: 0x05,  # Z X C V B
    49: 0x11, 50: 0x10,                                # N M
    57: K_SPACE,
    58: K_CAPS,
    59: 0x3A, 60: 0x3B, 61: 0x3C, 62: 0x3D, 63: 0x3E,  # F1..F5
    64: 0x3F, 65: 0x40, 66: 0x41, 67: 0x42, 68: 0x43,  # F6..F10
    87: 0x44, 88: 0x45,                                # F11..F12
    99: 0x46,                                          # SYSRQ
    102: K_HOME, 103: K_UP, 104: K_PGUP,
    105: K_LEFT, 106: K_RIGHT,
    107: K_END, 108: K_DOWN, 109: K_PGDN,
    110: K_INSERT, 111: K_DELETE,
}

# Exact Cardputer Zero tca8418_keypad_m5stack SYM layer (keymap1) -> (shift_mod, hid_usage)
_EVDEV_CPZ_SYM = {
    26: (MOD_LSHIFT, 0x1E),  # !
    27: (MOD_LSHIFT, 0x1F),  # @
    39: (MOD_LSHIFT, 0x20),  # #
    40: (MOD_LSHIFT, 0x21),  # $
    41: (MOD_LSHIFT, 0x22),  # %
    43: (MOD_LSHIFT, 0x23),  # ^
    51: (MOD_LSHIFT, 0x24),  # &
    52: (MOD_LSHIFT, 0x25),  # *
    53: (MOD_LSHIFT, 0x26),  # (
    94: (MOD_LSHIFT, 0x27),  # )
    55: (MOD_LSHIFT, 0x35),  # ~
    69: (0, 0x35),           # `
    70: (MOD_LSHIFT, 0x2D),  # _
    71: (0, 0x2D),           # -
    72: (MOD_LSHIFT, 0x2E),  # +
    73: (0, 0x2E),           # =
    74: (0, 0x2F),           # [
    75: (0, 0x30),           # ]
    76: (MOD_LSHIFT, 0x2F),  # {
    77: (MOD_LSHIFT, 0x30),  # }
    78: (MOD_LSHIFT, 0x2E),  # + (fallback)
    79: (0, 0x33),           # ;
    80: (MOD_LSHIFT, 0x33),  # :
    81: (0, 0x34),           # '
    82: (MOD_LSHIFT, 0x34),  # "
    83: (MOD_LSHIFT, 0x36),  # <
    85: (MOD_LSHIFT, 0x37),  # >
    86: (0, 0x31),           # \
    89: (MOD_LSHIFT, 0x31),  # |
    90: (0, 0x36),           # ,
    91: (0, 0x37),           # .
    92: (0, 0x38),           # /
    93: (MOD_LSHIFT, 0x38),  # ?
}

# Standard PC keyboard punctuation (used if an external USB keyboard is selected)
_EVDEV_STD_PUNCT = {
    12: 0x2D, 13: 0x2E, 26: 0x2F, 27: 0x30,
    39: 0x33, 40: 0x34, 41: 0x35, 43: 0x31,
    51: 0x36, 52: 0x37, 53: 0x38,
}

# Local CPZ Cat hotkeys triggered by Alt+<key> in evdev mode (never sent to BLE host).
# Tuple: (cmd_string, allow_repeat)
_EVDEV_ALT_HOTKEYS = {
    32: ("M toggle", False),  # Alt+D: 2D <-> 3D
    46: ("C next", False),    # Alt+C: cycle cat coat (Shift+Alt+C -> C prev)
    35: ("H toggle", False),  # Alt+H: toggle headset
    50: ("A toggle", False),  # Alt+M: mute / unmute typing sound
    16: ("O left", True),     # Alt+Q: orbit 3D camera left
    18: ("O right", True),    # Alt+E: orbit 3D camera right
    17: ("O reset", False),   # Alt+W: reset 3D camera front
}

# Local BLE multi-device slot hotkeys triggered by Alt+<key> in evdev mode.
_EVDEV_ALT_SLOT_KEYS = {
    2: 1,   # Alt+1 -> Device Slot 1
    3: 2,   # Alt+2 -> Device Slot 2
    4: 3,   # Alt+3 -> Device Slot 3
}
_EVDEV_ALT_PAIR_KEY = 25      # Alt+P -> Pair new device into active slot
_EVDEV_ALT_FORGET_KEY = 14    # Alt+Backspace -> Forget/clear active slot

HOSTS_CONF_PATH = os.path.expanduser("~/.config/cpzbtkbd_hosts.json")
NUM_SLOTS = 3
ESC_HOLD_SHOW_S = 0.28
ESC_HOLD_EXIT_S = 3.0


def _ascii_host_label(name, addr="", slot=1):
    """Extract a clean ASCII label for the 5x7 HUD font, falling back to DEV N (XX:XX)."""
    raw = (name or "").strip()
    cleaned = "".join(ch for ch in raw if 32 <= ord(ch) <= 126).strip()
    alnum = sum(1 for ch in cleaned if ch.isalnum())
    if alnum >= 2:
        return cleaned[:16]
    tail = (addr or "").replace("_", ":")[-5:]
    if tail:
        return ("DEV %d %s" % (slot, tail))[:16]
    return "DEV %d" % slot


def _evdev_name(path):
    try:
        real = os.path.realpath(path)
        ev = os.path.basename(real)
        with open("/sys/class/input/%s/device/name" % ev, "r", encoding="utf-8", errors="ignore") as f:
            return f.read().strip()
    except OSError:
        return ""


def _evdev_has_keys(fd, required_codes):
    # EVIOCGBIT(EV_KEY=1, len=96) = _IOC(READ=2, 'E'=0x45, 0x21, 96)
    try:
        kbuf = bytearray(96)
        fcntl.ioctl(fd, 0x80004521 | (96 << 16), kbuf)
        for code in required_codes:
            if not (kbuf[code // 8] & (1 << (code % 8))):
                return False
        return True
    except OSError:
        return False


def open_evdev_keyboard(explicit_path=None):
    """Open Cardputer Zero internal keyboard (or explicit evdev path).

    Does NOT call EVIOCGRAB so APPLaunch's emergency return shortcut, system
    volume/brightness controls, and cz-battery-saver idle detection keep working.
    Returns (fd, path, name, is_tca8418) or (None, None, None, False).
    """
    candidates = []
    if explicit_path:
        candidates.append((0, explicit_path, _evdev_name(explicit_path)))
    else:
        cpz_link = "/dev/input/cardputer-zero-internal"
        if os.path.exists(cpz_link):
            candidates.append((0, cpz_link, _evdev_name(cpz_link) or "tca8418c"))
        try:
            for ent in sorted(os.listdir("/dev/input")):
                if not ent.startswith("event"):
                    continue
                p = "/dev/input/" + ent
                name = _evdev_name(p)
                low = name.lower()
                rank = 1 if ("tca8418" in low or "cardputer" in low) else 2
                candidates.append((rank, p, name))
        except OSError:
            pass

    seen_real = set()
    candidates.sort(key=lambda x: (x[0], x[1]))
    for _rank, path, name in candidates:
        real = os.path.realpath(path)
        if real in seen_real:
            continue
        seen_real.add(real)
        try:
            fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
        except OSError:
            continue
        if not explicit_path and not _evdev_has_keys(fd, (1, 28)):
            os.close(fd)
            continue
        # Drain any stale events queued prior to launch (e.g. Enter that launched the app)
        try:
            while os.read(fd, _EV_STRUCT.size * 64):
                pass
        except BlockingIOError:
            pass
        except OSError:
            pass
        low = name.lower()
        is_tca = ("tca8418" in low) or ("cardputer" in low) or (path == "/dev/input/cardputer-zero-internal")
        return fd, path, name, is_tca
    return None, None, None, False


def evdev_to_hid(code, held_mods, is_tca8418):
    """Map Linux evdev keycode + held modifier bitmask -> (hid_mods, hid_usage) or None."""
    if code in _EVDEV_IGNORE or code in _EVDEV_MODS:
        return None
    if is_tca8418 and code in _EVDEV_CPZ_SYM:
        sym_shift, usage = _EVDEV_CPZ_SYM[code]
        mods = (held_mods & ~(MOD_LSHIFT | MOD_RSHIFT)) | sym_shift
        return (mods, usage)
    if code in _EVDEV_BASE:
        return (held_mods, _EVDEV_BASE[code])
    if (not is_tca8418) and code in _EVDEV_STD_PUNCT:
        return (held_mods, _EVDEV_STD_PUNCT[code])
    return None


# ------------------------------------------------------------ dbus plumbing

class GattObject(dbus.service.Object):
    """One object path that serves both Properties and its own interface."""

    def __init__(self, bus, path, iface, props):
        dbus.service.Object.__init__(self, bus, path)
        self.iface = iface
        self._props = props

    # dbus-python has no built-in PropertiesChanged helper: declare the
    # standard signal explicitly, otherwise every notification raises
    # AttributeError and BlueZ reports the StartNotify/Value update as failed.
    @dbus.service.signal("org.freedesktop.DBus.Properties",
                         signature="sa{sv}as")
    def PropertiesChanged(self, interface, changed, invalidated):
        pass

    @dbus.service.method("org.freedesktop.DBus.Properties",
                         in_signature="ss", out_signature="v")
    def Get(self, iface, name):
        if name in self._props:
            return self._props[name]
        raise dbus.exceptions.DBusException(
            "org.freedesktop.DBus.Error.InvalidArgs", "no property " + name)

    @dbus.service.method("org.freedesktop.DBus.Properties",
                         in_signature="s", out_signature="a{sv}")
    def GetAll(self, iface):
        return self._props if iface in (self.iface,) else {}

    @dbus.service.method("org.freedesktop.DBus.Properties",
                         in_signature="ssv", out_signature="")
    def Set(self, iface, name, value):
        self._props[name] = value


class Descriptor(GattObject):
    IFACE = "org.bluez.GattDescriptor1"

    def __init__(self, bus, index, uuid, char_path, value, parent):
        self.parent = parent
        path = "%s/desc%d" % (char_path, index)
        super().__init__(bus, path, self.IFACE, {
            "UUID": dbus.String(uuid),
            "Characteristic": dbus.ObjectPath(char_path),
            "Value": _bytes(value),
            "Flags": dbus.Array(["read"], signature="s"),
        })
        self.path = path

    @dbus.service.method(IFACE, in_signature="a{sv}", out_signature="ay")
    def ReadValue(self, options):
        return self._props["Value"]

    @dbus.service.method(IFACE, in_signature="aya{sv}", out_signature="")
    def WriteValue(self, value, options):
        self.parent.on_descriptor_write(self, bytes(value))


def _bytes(v):
    return dbus.Array([dbus.Byte(b) for b in bytes(v)], signature="y")


class Characteristic(GattObject):
    IFACE = "org.bluez.GattCharacteristic1"

    def __init__(self, bus, index, uuid, flags, service_path, value=b"",
                 descriptors=(), on_write=None, on_notify=None, parent=None):
        self.index = index
        self.path = "%s/char%d" % (service_path, index)
        self.parent = parent
        self._on_write = on_write
        self._on_notify = on_notify
        self._flags = list(flags)
        super().__init__(bus, self.path, self.IFACE, {
            "UUID": dbus.String(uuid),
            "Service": dbus.ObjectPath(service_path),
            "Value": _bytes(value),
            "Flags": dbus.Array(self._flags, signature="s"),
            "Notifying": dbus.Boolean(False),
            "Descriptors": dbus.Array([], signature="o"),
        })
        self.desc_objs = []
        for i, (duuid, dval) in enumerate(descriptors):
            d = Descriptor(bus, i, duuid, self.path, dval, self)
            self.desc_objs.append(d)
        self._props["Descriptors"] = dbus.Array(
            [dbus.ObjectPath(d.path) for d in self.desc_objs], signature="o")

    # --- GATT methods -----------------------------------------------------
    @dbus.service.method(IFACE, in_signature="a{sv}", out_signature="ay")
    def ReadValue(self, options):
        return self._props["Value"]

    @dbus.service.method(IFACE, in_signature="aya{sv}", out_signature="")
    def WriteValue(self, value, options):
        if self._on_write:
            self._on_write(bytes(value))

    @dbus.service.method(IFACE, in_signature="", out_signature="")
    def StartNotify(self):
        if not self._props["Notifying"]:
            self._props["Notifying"] = dbus.Boolean(True)
            self.PropertiesChanged(self.IFACE,
                                   {"Notifying": dbus.Boolean(True)}, [])
            if self._on_notify:
                self._on_notify(True)

    @dbus.service.method(IFACE, in_signature="", out_signature="")
    def StopNotify(self):
        if self._props["Notifying"]:
            self._props["Notifying"] = dbus.Boolean(False)
            self.PropertiesChanged(self.IFACE,
                                   {"Notifying": dbus.Boolean(False)}, [])
            if self._on_notify:
                self._on_notify(False)

    # --- helpers ----------------------------------------------------------
    def send(self, data):
        data = bytes(data)
        self._props["Value"] = _bytes(data)
        try:
            self.PropertiesChanged(self.IFACE, {"Value": _bytes(data)}, [])
        except Exception:
            pass


class Service(GattObject):
    IFACE = "org.bluez.GattService1"

    def __init__(self, bus, path, uuid, primary=True, handle=None):
        props = {
            "UUID": dbus.String(uuid),
            "Primary": dbus.Boolean(primary),
            "Characteristics": dbus.Array([], signature="o"),
        }
        if handle is not None:
            props["Handle"] = dbus.UInt16(handle)
        super().__init__(bus, path, self.IFACE, props)
        self.path = path
        self.chars = []

    def drop_handle(self):
        if "Handle" in self._props:
            del self._props["Handle"]
            return True
        return False

    def add(self, char):
        self.chars.append(char)
        self._props["Characteristics"] = dbus.Array(
            [dbus.ObjectPath(c.path) for c in self.chars], signature="o")


class Application(dbus.service.Object):
    IFACE = "org.freedesktop.DBus.ObjectManager"

    def __init__(self, bus):
        dbus.service.Object.__init__(self, bus, APP_PATH)
        self.services = []
        self._extra = []            # descriptors
        self._by_path = {}

    def add_service(self, svc):
        self.services.append(svc)
        self._by_path[svc.path] = (svc.IFACE, svc)

    def add_char(self, ch):
        self._by_path[ch.path] = (ch.IFACE, ch)

    def add_desc(self, d):
        self._by_path[d.path] = (d.IFACE, d)

    @dbus.service.method(IFACE, in_signature="", out_signature="a{oa{sa{sv}}}")
    def GetManagedObjects(self):
        out = {}
        for path, (iface, obj) in self._by_path.items():
            out[dbus.ObjectPath(path)] = {iface: obj._props}
        return out


class Advertisement(dbus.service.Object):
    IFACE = "org.bluez.LEAdvertisement1"

    def __init__(self, bus, name, discoverable=True):
        dbus.service.Object.__init__(self, bus, ADV_PATH)
        self._props = {
            "Type": dbus.String("peripheral"),
            "ServiceUUIDs": dbus.Array([HID_UUID], signature="s"),
            "LocalName": dbus.String(name),
            "Appearance": dbus.UInt16(0x03C1),      # keyboard
            "Includes": dbus.Array(["tx-power"], signature="s"),
            # Without explicit intervals, BlueZ/Linux defaults to 1280 ms, which
            # makes Windows 10/11 LE Create Connection time out (0x8007048F) under
            # 2.4 GHz Wi-Fi/BLE coexistence. Advertising stops 1 s after StartNotify.
            "MinInterval": dbus.UInt32(BLE_ADV_MIN_INTERVAL_MS),
            "MaxInterval": dbus.UInt32(BLE_ADV_MAX_INTERVAL_MS),
        }
        if discoverable:
            # With Type="peripheral", BlueZ always sets MGMT_ADV_FLAG_CONNECTABLE
            # and broadcasts connectable ADV_IND (src/advertising.c:get_adv_flags).
            # Discoverable only adds 0x02 (LE General Discoverable) to AD Flags
            # -> 0x06 instead of 0x04, which Windows 10/11 expects for discovery,
            # while leaving Classic BR/EDR Adapter1.Discoverable=False untouched.
            self._props["Discoverable"] = dbus.Boolean(True)
            self._props["DiscoverableTimeout"] = dbus.UInt16(0)

    def drop_intervals(self):
        changed = False
        for k in ("MinInterval", "MaxInterval"):
            if k in self._props:
                del self._props[k]
                changed = True
        return changed

    def drop_discoverable(self):
        changed = False
        for k in ("Discoverable", "DiscoverableTimeout"):
            if k in self._props:
                del self._props[k]
                changed = True
        return changed

    @dbus.service.method(IFACE, in_signature="", out_signature="")
    def Release(self):
        pass

    @dbus.service.method("org.freedesktop.DBus.Properties",
                         in_signature="ss", out_signature="v")
    def Get(self, iface, name):
        return self._props[name]

    @dbus.service.method("org.freedesktop.DBus.Properties",
                         in_signature="s", out_signature="a{sv}")
    def GetAll(self, iface):
        return self._props


_PASSKEY = {"code": None}


_RERENDER = [lambda: None]


def show_passkey(code):
    """Pairing code from the phone, shown on screen for reference."""
    _PASSKEY["code"] = code
    _RERENDER[0]()
    if not _QUIET[0]:
        ui("\x1b[2J\x1b[H \x1b[1;37m PAIRING\x1b[0m\r\n\r\n"
           " code: \x1b[1;37m%06d\x1b[0m\r\n\r\n"
           " confirm it on the phone\r\n" % code)

    def _clear_passkey():
        if _PASSKEY["code"] == code:
            _PASSKEY["code"] = None
        _RERENDER[0]()
        return False

    GLib.timeout_add(9000, _clear_passkey)


_QUIET = [False]


class Agent(dbus.service.Object):
    IFACE = "org.bluez.Agent1"

    def __init__(self, bus):
        dbus.service.Object.__init__(self, bus, AGENT_PATH)

    @dbus.service.method(IFACE, in_signature="", out_signature="")
    def Release(self):
        pass

    @dbus.service.method(IFACE, in_signature="o", out_signature="s")
    def RequestPinCode(self, device):
        return "0000"

    @dbus.service.method(IFACE, in_signature="os", out_signature="")
    def DisplayPinCode(self, device, pincode):
        pass

    @dbus.service.method(IFACE, in_signature="o", out_signature="u")
    def RequestPasskey(self, device):
        return dbus.UInt32(0)

    @dbus.service.method(IFACE, in_signature="ouq", out_signature="")
    def DisplayPasskey(self, device, passkey, entered):
        log("display passkey %06d for %s" % (int(passkey), device))
        show_passkey(int(passkey))

    @dbus.service.method(IFACE, in_signature="ou", out_signature="")
    def RequestConfirmation(self, device, passkey):
        log("confirm passkey %06d for %s -> accepted" % (int(passkey), device))
        show_passkey(int(passkey))

    @dbus.service.method(IFACE, in_signature="o", out_signature="")
    def RequestAuthorization(self, device):
        pass

    @dbus.service.method(IFACE, in_signature="os", out_signature="")
    def AuthorizeService(self, device, uuid):
        pass

    @dbus.service.method(IFACE, in_signature="", out_signature="")
    def Cancel(self):
        pass


# ------------------------------------------------------------------ screen

def ui(text, clear=False):
    if clear:
        sys.stdout.write("\x1b[2J\x1b[H")
    else:
        sys.stdout.write("\x1b[H")
    sys.stdout.write(text)
    sys.stdout.write("\x1b[J")
    sys.stdout.flush()


# ------------------------------------------------------------------- app

class BtKeyboard(object):
    def __init__(self, name="CPZ Cat", quiet=False):
        self.name = name
        self.quiet = quiet
        self.sent = 0
        self.last = []
        self.connected = []
        self.connected_paths = {}   # dbus device path -> raw name
        self.known_devices = {}     # dbus device path -> {addr, name, paired, connected}
        self.slots = {i: None for i in range(1, NUM_SLOTS + 1)}
        self.active_slot = 1
        self.pair_mode = False
        self.adv_registered = False
        self.temp_blocked = set()   # device paths WE temporarily blocked while switching/pairing
        self._settle_timer = None
        self._watched_paths = set()
        self._tune_enabled = _bt_tune_enabled()
        self._tune_lock = threading.Lock()
        self._lecup_lock = threading.Lock()
        self._tuned_stages = set()   # (dbus_path, "connect" | "notify")
        self._conn_gen = {}          # dbus_path -> monotonic generation counter
        self._tuned_ok_gen = {}      # dbus_path -> generation already tuned via lecup
        self.lock = threading.Lock()
        self.q = queue.Queue()
        self.leds = 0
        self.boot_mode = False
        self._notify = False

        self.bus = dbus.SystemBus()
        self.app = Application(self.bus)

        self.svc = Service(self.bus, SVC_PATH, HID_UUID, handle=HID_SERVICE_HANDLE)
        svc = self.svc
        self.app.add_service(svc)
        self._add_char(svc, "00002a4a-0000-1000-8000-00805f9b34fb",
                       ["read", "encrypt-read"],
                       bytes([0x11, 0x01, 0x00, 0x03]))            # HID info
        self._add_char(svc, "00002a4b-0000-1000-8000-00805f9b34fb",
                       ["read", "encrypt-read"],
                       REPORT_MAP)                                 # report map
        self._add_char(svc, "00002a4c-0000-1000-8000-00805f9b34fb",
                       ["write-without-response", "encrypt-write"], b"")            # control point
        # input report (id 1)
        self.report = self._add_char(
            svc, "00002a4d-0000-1000-8000-00805f9b34fb",
            ["read", "notify", "encrypt-read", "encrypt-notify"], bytes(8),
            descriptors=[("00002908-0000-1000-8000-00805f9b34fb",
                          bytes([0x01, 0x01]))],
            on_notify=self._set_notify)
        # output report (LEDs, id 1)
        self._add_char(svc, "00002a4d-0000-1000-8000-00805f9b34fb",
                       ["read", "write", "write-without-response",
                        "encrypt-read", "encrypt-write"], bytes([0, 0]),
                       descriptors=[("00002908-0000-1000-8000-00805f9b34fb",
                                     bytes([0x01, 0x02]))],
                       on_write=self._on_led)
        self._add_char(svc, "00002a4e-0000-1000-8000-00805f9b34fb",
                       ["read", "write-without-response",
                        "encrypt-read", "encrypt-write"], bytes([1]),
                       on_write=self._on_proto)                    # protocol mode
        self.boot = self._add_char(
            svc, "00002a22-0000-1000-8000-00805f9b34fb",
            ["read", "notify", "encrypt-read", "encrypt-notify"], bytes(8),
            on_notify=self._set_notify)
        self._add_char(svc, "00002a32-0000-1000-8000-00805f9b34fb",
                       ["read", "write", "write-without-response",
                        "encrypt-read", "encrypt-write"], bytes([0]),
                       on_write=self._on_led)

        self.adv = Advertisement(self.bus, name)
        self.agent = Agent(self.bus)

        adapter = self.bus.get_object(BLUEZ, ADAPTER)
        self.adapter = dbus.Interface(adapter, "org.freedesktop.DBus.Properties")
        self.adapter_iface = dbus.Interface(adapter, "org.bluez.Adapter1")
        self.gatt_mgr = dbus.Interface(adapter, "org.bluez.GattManager1")
        self.adv_mgr = dbus.Interface(adapter, "org.bluez.LEAdvertisingManager1")

        self._register_agent()
        self._power_on()
        self._register_gatt()
        self._watch_devices()
        self._init_slots()
        _RERENDER[0] = self._render
        log("started name=%r adv=%s active_slot=%d" % (self.name, APP_PATH, self.active_slot))

    # -- helpers ---------------------------------------------------------
    def _add_char(self, svc, uuid, flags, value=b"", descriptors=(),
                  on_write=None, on_notify=None):
        ch = Characteristic(self.bus, len(svc.chars), uuid, flags, svc.path,
                            value=value, descriptors=descriptors,
                            on_write=on_write, on_notify=on_notify, parent=self)
        svc.add(ch)
        self.app.add_char(ch)
        for d in ch.desc_objs:
            self.app.add_desc(d)
        return ch

    def _register_agent(self):
        try:
            mgr = dbus.Interface(self.bus.get_object(BLUEZ, "/org/bluez"),
                                 "org.bluez.AgentManager1")
            # iOS refuses Just Works (NoInputNoOutput) for HID keyboards:
            # it wants an authenticated pairing.  DisplayYesNo gives LE Secure
            # Connections "numeric comparison" -> the phone shows a 6-digit
            # code and we confirm it (auto-accept, code is logged/shown).
            mgr.RegisterAgent(dbus.ObjectPath(AGENT_PATH), "DisplayYesNo")
            mgr.RequestDefaultAgent(dbus.ObjectPath(AGENT_PATH))
        except Exception as e:
            print("agent:", e, file=sys.stderr)

    def _power_on(self):
        # Discoverable stays off on purpose: that flag controls *classic*
        # BR/EDR visibility, and the phone would otherwise pair with the
        # audio/HFP side of the adapter.  LE advertising is separate (and sets
        # its own LE-only Discoverable AD flag on LEAdvertisement1).
        #
        # Sync Adapter1.Alias to self.name so BlueZ's GAP 0x2A00 Device Name
        # matches LEAdvertisement1.LocalName (single source of truth; prevents
        # iOS from flipping back to a stale system alias like "CPZ Keyboard"
        # after connecting/reconnecting).
        for k, v in (("Powered", dbus.Boolean(True)),
                     ("Alias", dbus.String(self.name)),
                     ("Pairable", dbus.Boolean(True)),
                     ("PairableTimeout", dbus.UInt32(0)),
                     ("Discoverable", dbus.Boolean(False)),
                     ("DiscoverableTimeout", dbus.UInt32(0))):
            try:
                self.adapter.Set("org.bluez.Adapter1", k, v)
            except Exception as e:
                print("set %s: %s" % (k, e), file=sys.stderr)
        if self._tune_enabled:
            threading.Thread(
                target=self._startup_radio_tune,
                name="radio-tune",
                daemon=True,
            ).start()
        else:
            log("radio tune: disabled via CPZ_BT_TUNE=0")

    def _startup_radio_tune(self):
        _disable_wifi_powersave()
        hcitool_bin = _find_sys_bin("hcitool")
        if hcitool_bin:
            cap_ok, cap_info = _check_hcitool_caps(hcitool_bin)
            if cap_ok is False:
                log("ble tune[startup]: %s missing cap_net_admin,cap_net_raw+ep (%s); suggest: %s" % (
                    hcitool_bin, cap_info, HCITOOL_SETCAP_CMD))
        else:
            log("ble tune[startup]: hcitool not found; BLE lecup unavailable")

    def _clear_ble_tune_state(self, path=None, stage=None):
        """Reset per-connection lecup markers so reconnects / resubscribes re-run lecup."""
        with self._tune_lock:
            if path is not None and stage is None:
                self._conn_gen[path] = self._conn_gen.get(path, 0) + 1
                self._tuned_ok_gen.pop(path, None)
            if path is None and stage is None:
                self._tuned_stages.clear()
                self._tuned_ok_gen.clear()
            else:
                self._tuned_stages = {
                    item for item in self._tuned_stages
                    if not ((path is None or item[0] == path) and (stage is None or item[1] == stage))
                }

    def _schedule_ble_tune(self, path, trigger="connect", delay_s=0.0):
        """Non-blocking `hcitool lecup` once GATT discovery, StartNotify & BthLEHid settle.

        Never runs before StartNotify completes (avoids Instant Passed 0x28 / ENOSYS 38
        drops during Windows GATT discovery). Waits ~4 s after StartNotify (or ~5 s after
        cached reconnect when StartNotify is already True) so Windows BthLEHid.sys's
        45 ms / latency=4 request completes first and is cleanly overridden to 15 ms / lat=0.
        """
        if not self._tune_enabled or not path:
            return
        with self._tune_lock:
            if trigger == "connect":
                # Fresh connection: bump generation and clear stale markers for this peer
                self._conn_gen[path] = self._conn_gen.get(path, 0) + 1
                self._tuned_ok_gen.pop(path, None)
                self._tuned_stages = {item for item in self._tuned_stages if item[0] != path}
            key = (path, trigger)
            if key in self._tuned_stages:
                return
            self._tuned_stages.add(key)
            gen = self._conn_gen.get(path, 0)

        peer_addr = ""
        info = self.known_devices.get(path)
        if info and info.get("addr"):
            peer_addr = info["addr"]
        elif "/dev_" in path:
            peer_addr = path.rsplit("/dev_", 1)[-1].replace("_", ":")

        def _is_stale():
            with self._tune_lock:
                if self._conn_gen.get(path, 0) != gen:
                    return True
                if self._tuned_ok_gen.get(path) == gen:
                    return True
                if trigger == "connect" and (path, "notify") in self._tuned_stages:
                    return True
            if path not in self.connected_paths:
                return True
            if not self._notify:
                return True
            return False

        def _worker():
            if delay_s > 0.0:
                end = time.monotonic() + delay_s
                while time.monotonic() < end:
                    if _is_stale():
                        return
                    time.sleep(min(0.25, max(0.0, end - time.monotonic())))
            with self._lecup_lock:
                if _is_stale():
                    return
                dev_info = self.known_devices.get(path, {})
                if self.pair_mode and not dev_info.get("paired"):
                    return
                ok = _tune_ble_active_conn(
                    peer_addr, trigger=trigger, require_encrypted=True, abort_fn=_is_stale)
                if ok:
                    with self._tune_lock:
                        if self._conn_gen.get(path, 0) == gen:
                            self._tuned_ok_gen[path] = gen

        threading.Thread(
            target=_worker,
            name="ble-lecup-" + trigger,
            daemon=True,
        ).start()

    def _register_gatt(self):
        for _attempt in range(2):
            loop = GLib.MainLoop()
            done = {}

            def ok():
                done["ok"] = True
                loop.quit()

            def err(e):
                done["err"] = str(e)
                loop.quit()

            self.gatt_mgr.RegisterApplication(
                dbus.ObjectPath(APP_PATH), {}, reply_handler=ok, error_handler=err)
            GLib.timeout_add(5000, loop.quit)
            loop.run()
            if "ok" in done:
                return
            if "err" in done and self.svc.drop_handle():
                log("RegisterApplication rejected fixed Handle=0x%04x (%s); retrying auto handle" % (
                    HID_SERVICE_HANDLE, done["err"]))
                continue
            if "err" in done:
                raise RuntimeError("RegisterApplication failed: " + done["err"])
            raise RuntimeError("RegisterApplication timed out")

    def _register_adv(self):
        if self.adv_registered:
            return
        for _attempt in range(3):
            loop = GLib.MainLoop()
            done = {}

            def ok():
                done["ok"] = True
                loop.quit()

            def err(e):
                done["err"] = str(e)
                loop.quit()

            self.adv_mgr.RegisterAdvertisement(
                dbus.ObjectPath(ADV_PATH), {}, reply_handler=ok, error_handler=err)
            GLib.timeout_add(5000, loop.quit)
            loop.run()
            if "ok" in done:
                self.adv_registered = True
                log("LE advertising ON")
                return
            if "err" not in done:
                log("RegisterAdvertisement timed out")
                return
            if "AlreadyExists" in done["err"]:
                self.adv_registered = True
                return
            if self.adv.drop_intervals():
                log("RegisterAdvertisement rejected MinInterval/MaxInterval (%s); retrying default interval" % done["err"])
                continue
            if self.adv.drop_discoverable():
                log("RegisterAdvertisement rejected Discoverable (%s); retrying without" % done["err"])
                continue
            log("RegisterAdvertisement failed: " + done["err"])
            return

    def _ensure_adv(self, on):
        """Register or unregister LE advertisement asynchronously inside the main loop."""
        if on:
            if self.adv_registered:
                return
            self.adv_registered = True

            def _ok():
                log("LE advertising ON")

            def _err(e):
                msg = str(e)
                if "AlreadyExists" in msg:
                    return
                if self.adv.drop_intervals():
                    log("RegisterAdvertisement err (%s); retrying without MinInterval/MaxInterval" % msg)
                    self.adv_registered = False
                    self._ensure_adv(True)
                    return
                if self.adv.drop_discoverable():
                    log("RegisterAdvertisement err (%s); retrying without Discoverable" % msg)
                    self.adv_registered = False
                    self._ensure_adv(True)
                    return
                self.adv_registered = False
                log("RegisterAdvertisement err: %s" % msg)

            try:
                self.adv_mgr.RegisterAdvertisement(
                    dbus.ObjectPath(ADV_PATH), {}, reply_handler=_ok, error_handler=_err)
            except Exception as e:
                self.adv_registered = False
                log("RegisterAdvertisement exc: %s" % e)
        else:
            if not self.adv_registered:
                return
            self.adv_registered = False

            def _ok():
                log("LE advertising OFF")

            def _err(e):
                log("UnregisterAdvertisement err: %s" % e)

            try:
                self.adv_mgr.UnregisterAdvertisement(
                    dbus.ObjectPath(ADV_PATH), reply_handler=_ok, error_handler=_err)
            except Exception as e:
                log("UnregisterAdvertisement exc: %s" % e)

    # -- multi-device slot persistence & BlueZ helpers -------------------
    def _load_slots_file(self):
        try:
            with open(HOSTS_CONF_PATH, "r", encoding="utf-8") as f:
                data = json.load(f)
            act = int(data.get("active", 1))
            if 1 <= act <= NUM_SLOTS:
                self.active_slot = act
            raw_slots = data.get("slots", {})
            for i in range(1, NUM_SLOTS + 1):
                entry = raw_slots.get(str(i))
                if isinstance(entry, dict) and entry.get("path"):
                    self.slots[i] = {
                        "path": str(entry["path"]),
                        "addr": str(entry.get("addr", "")),
                        "name": str(entry.get("name", "")),
                    }
        except Exception:
            pass

    def _save_slots_file(self):
        try:
            os.makedirs(os.path.dirname(HOSTS_CONF_PATH), exist_ok=True)
            payload = {
                "active": self.active_slot,
                "slots": {str(i): self.slots[i] for i in range(1, NUM_SLOTS + 1)},
            }
            with open(HOSTS_CONF_PATH, "w", encoding="utf-8") as f:
                json.dump(payload, f, ensure_ascii=False, indent=2)
        except Exception as e:
            log("save slots failed: %s" % e)

    def _set_dev_prop(self, path, prop, val):
        try:
            props = dbus.Interface(
                self.bus.get_object(BLUEZ, path), "org.freedesktop.DBus.Properties")
            props.Set("org.bluez.Device1", prop, val)
            return True
        except Exception as e:
            log("set %s.%s=%r failed: %s" % (path, prop, val, e))
            return False

    def _dev_disconnect_async(self, path):
        try:
            dev = dbus.Interface(self.bus.get_object(BLUEZ, path), "org.bluez.Device1")
            dev.Disconnect(
                reply_handler=lambda: log("disconnected %s" % path),
                error_handler=lambda e: None,
            )
        except Exception:
            pass

    def _block_temp(self, path):
        if self._set_dev_prop(path, "Blocked", dbus.Boolean(True)):
            self.temp_blocked.add(path)

    def _unblock_temp(self, path):
        self._set_dev_prop(path, "Blocked", dbus.Boolean(False))
        self.temp_blocked.discard(path)

    def _unblock_all_temp(self):
        for p in list(self.temp_blocked):
            self._set_dev_prop(p, "Blocked", dbus.Boolean(False))
        self.temp_blocked.clear()

    def _cancel_settle_timer(self):
        if self._settle_timer is not None:
            try:
                GLib.source_remove(self._settle_timer)
            except Exception:
                pass
            self._settle_timer = None

    def _schedule_adv_settle(self, delay_ms=1000):
        self._cancel_settle_timer()

        def _do_settle():
            self._settle_timer = None
            target = self.slots.get(self.active_slot)
            if self.pair_mode or not target:
                return False
            tpath = target["path"]
            # CRITICAL: ONLY stop LE advertising once HID StartNotify (self._notify) has
            # actually fired! On dual-mode phones (iPhone/Android), Device1.Connected can
            # turn True on Classic BR/EDR Audio long before BLE HOGP subscribes to 0x1812.
            if tpath in self.connected_paths and self._notify:
                self._ensure_adv(False)
                # Keep inactive slots temporarily Blocked=True while this slot is active:
                # unblocking an idle dual-mode phone here triggers immediate BlueZ/WirePlumber
                # Classic Audio (A2DP/HFP) probing on the shared 2.4 GHz radio, causing ~5-10s
                # of GATT/typing lag right after switching hosts. Inactive slots are restored
                # on switch_slot(), forget_active_slot(), and cleanup_slots().
                self._render()
            return False

        self._settle_timer = GLib.timeout_add(delay_ms, _do_settle)

    def _find_slot_by_path(self, path):
        for i in range(1, NUM_SLOTS + 1):
            if self.slots[i] and self.slots[i]["path"] == path:
                return i
        return None

    def _slot_mask(self):
        mask = 0
        for i in range(1, NUM_SLOTS + 1):
            if self.slots[i]:
                mask |= (1 << (i - 1))
        return mask

    def _init_slots(self):
        self._load_slots_file()

        # Prune stale slots no longer known to BlueZ (or unpaired)
        for i in range(1, NUM_SLOTS + 1):
            entry = self.slots[i]
            if not entry:
                continue
            info = self.known_devices.get(entry["path"])
            if not info or not info.get("paired"):
                self.slots[i] = None
            else:
                entry["name"] = info["name"]
                entry["addr"] = info["addr"]
                # Self-heal any Blocked=True leftover from an unexpected power loss
                if info.get("blocked"):
                    self._set_dev_prop(entry["path"], "Blocked", dbus.Boolean(False))
                if not info.get("trusted"):
                    self._set_dev_prop(entry["path"], "Trusted", dbus.Boolean(True))

        # Auto-assign any existing paired BlueZ devices into free slots
        for path, info in sorted(self.known_devices.items()):
            if not info.get("paired"):
                continue
            if self._find_slot_by_path(path) is not None:
                continue
            for i in range(1, NUM_SLOTS + 1):
                if self.slots[i] is None:
                    self.slots[i] = {
                        "path": path,
                        "addr": info["addr"],
                        "name": info["name"],
                    }
                    self._set_dev_prop(path, "Trusted", dbus.Boolean(True))
                    break

        # If a device is already connected at startup, prefer its slot so we never drop it!
        connected_now = list(self.connected_paths.keys())
        if connected_now:
            first_path = connected_now[0]
            s = self._find_slot_by_path(first_path)
            if s is not None:
                self.active_slot = s
            else:
                for i in range(1, NUM_SLOTS + 1):
                    if self.slots[i] is None:
                        info = self.known_devices.get(first_path, {})
                        self.slots[i] = {
                            "path": first_path,
                            "addr": info.get("addr", ""),
                            "name": info.get("name", self.connected_paths[first_path]),
                        }
                        self.active_slot = i
                        break
            self.pair_mode = False
            self._save_slots_file()
            # Keep BLE clean: block inactive slots and disconnect any extra peers so
            # idle dual-mode phones do not probe/contend on the shared 2.4 GHz radio.
            for i in range(1, NUM_SLOTS + 1):
                if i != self.active_slot and self.slots[i] and self.slots[i]["path"] != first_path:
                    self._block_temp(self.slots[i]["path"])
            for p in connected_now[1:]:
                self._block_temp(p)
                self._dev_disconnect_async(p)
            # ALWAYS keep LE advertising ON at startup until HID StartNotify fires!
            # If the phone was already linked over Classic Audio/stale GATT before launch
            # and still hasn't called StartNotify within 2.5s, bounce that stale link once
            # so iOS/Android reconnects cleanly onto our newly registered BLE HID 0x1812.
            self._register_adv()

            def _bounce_stale_link():
                if not self._notify and first_path in self.connected_paths and not self.pair_mode:
                    log("bouncing stale non-HID link %s so host resubscribes on BLE HID" % first_path)
                    self._ensure_adv(True)
                    self._dev_disconnect_async(first_path)
                return False

            GLib.timeout_add(2500, _bounce_stale_link)
            return

        self._save_slots_file()
        target = self.slots.get(self.active_slot)
        if target:
            self.pair_mode = False
            for i in range(1, NUM_SLOTS + 1):
                if i != self.active_slot and self.slots[i]:
                    self._block_temp(self.slots[i]["path"])
            self._unblock_temp(target["path"])
            # NEVER call Device1.Connect() on dual-mode phones: BlueZ dials Classic
            # BR/EDR Audio (A2DP/HFP) instead of BLE HOGP! Always advertise 0x1812
            # and let the Central (phone/Mac/PC) initiate the BLE HID connection.
            self._register_adv()
        else:
            self.pair_mode = True
            for i in range(1, NUM_SLOTS + 1):
                if self.slots[i]:
                    self._block_temp(self.slots[i]["path"])
            self._register_adv()

    def switch_slot(self, slot):
        """Switch active BLE keyboard host to slot 1..3 (Alt+1 / Alt+2 / Alt+3)."""
        if slot < 1 or slot > NUM_SLOTS:
            return
        self._cancel_settle_timer()
        _PASSKEY["code"] = None
        self.active_slot = slot
        target = self.slots.get(slot)
        log("switch_slot -> %d target=%r" % (slot, target))

        if not target:
            self.enter_pair_mode(slot=slot, clear_slot=False)
            return

        self.pair_mode = False
        self._save_slots_file()
        tpath = target["path"]
        disp = _ascii_host_label(target.get("name"), target.get("addr"), slot)

        # Temporarily block & disconnect all OTHER paired/connected peers so they cannot hijack
        other_paths = set()
        for i in range(1, NUM_SLOTS + 1):
            if i != slot and self.slots[i]:
                other_paths.add(self.slots[i]["path"])
        for p in list(self.connected_paths.keys()):
            if p != tpath:
                other_paths.add(p)
        for p in other_paths:
            self._block_temp(p)
            self._dev_disconnect_async(p)

        self._unblock_temp(tpath)
        self._set_dev_prop(tpath, "Trusted", dbus.Boolean(True))

        if tpath in self.connected_paths and self._notify:
            notify_toast("SLOT %d: %s" % (slot, disp[:12]))
            self._schedule_adv_settle(800)
        else:
            # If the target is linked without HID StartNotify (e.g. stale Classic Audio link),
            # bounce its connection once so the host reconnects cleanly on BLE HOGP 0x1812.
            if tpath in self.connected_paths and not self._notify:
                self._dev_disconnect_async(tpath)
            self._ensure_adv(True)
            notify_toast("SLOT %d: %s" % (slot, disp[:12]))
        self._render()

    def enter_pair_mode(self, slot=None, clear_slot=False, smart_empty=False):
        """Enter pairing mode on `slot` (Alt+P or selecting an empty slot).

        When `smart_empty=True` (Alt+P), if the current slot already has a paired
        host and another slot is empty, automatically target the first empty slot
        so pairing a 2nd/3rd device never accidentally overwrites Slot 1.
        """
        if slot is None:
            slot = self.active_slot
            if smart_empty and self.slots.get(slot) is not None:
                for i in range(1, NUM_SLOTS + 1):
                    if self.slots[i] is None:
                        slot = i
                        break
                else:
                    clear_slot = True
        self._cancel_settle_timer()
        _PASSKEY["code"] = None
        self.active_slot = slot
        self.pair_mode = True

        # Temporarily block & disconnect ALL currently known paired/connected hosts so a
        # previously bonded phone doesn't immediately steal the advertisement!
        all_paths = set(self.connected_paths.keys())
        for i in range(1, NUM_SLOTS + 1):
            if self.slots[i]:
                all_paths.add(self.slots[i]["path"])
        if clear_slot:
            self.slots[slot] = None
        self._save_slots_file()

        for p in all_paths:
            self._block_temp(p)
            self._dev_disconnect_async(p)

        try:
            self.adapter.Set("org.bluez.Adapter1", "Pairable", dbus.Boolean(True))
        except Exception:
            pass
        self._ensure_adv(True)
        notify_toast("PAIR SLOT %d..." % slot)
        log("enter_pair_mode slot=%d blocked=%d" % (slot, len(all_paths)))
        self._render()

    def forget_active_slot(self):
        """Clear & unpair the currently selected slot (Alt+Backspace) and open it for pairing."""
        slot = self.active_slot
        entry = self.slots.get(slot)
        self._cancel_settle_timer()
        if entry:
            path = entry["path"]
            self._unblock_temp(path)
            self._dev_disconnect_async(path)
            try:
                self.adapter_iface.RemoveDevice(dbus.ObjectPath(path))
                log("removed BlueZ device %s from slot %d" % (path, slot))
            except Exception as e:
                log("RemoveDevice %s failed: %s" % (path, e))
            self.slots[slot] = None
            self.known_devices.pop(path, None)
            self.connected_paths.pop(path, None)
            self._clear_ble_tune_state(path=path)
        self.enter_pair_mode(slot=slot, clear_slot=True)
        notify_toast("SLOT %d CLEARED" % slot)

    def cleanup_slots(self):
        """Guaranteed shutdown cleanup: stop LE adv, disconnect peers, restore Blocked=False."""
        self._cancel_settle_timer()
        if self.adv_registered:
            self.adv_registered = False
            try:
                self.adv_mgr.UnregisterAdvertisement(dbus.ObjectPath(ADV_PATH))
            except Exception:
                pass
        # Disconnect active peers BEFORE UnregisterApplication removes 0x1812 from
        # BlueZ's GATT DB; otherwise BlueZ sends GATT Service Changed while Windows
        # is still connected, causing BthLEHid.sys to unload and stop auto-reconnecting.
        active_paths = list(self.connected_paths.keys())
        self.connected_paths.clear()
        for p in active_paths:
            try:
                dev = dbus.Interface(self.bus.get_object(BLUEZ, p), "org.bluez.Device1")
                dev.Disconnect()
            except Exception:
                pass
        if active_paths:
            time.sleep(0.15)
        # Restore Blocked=False after teardown so no idle peer sneaks in mid-shutdown.
        self._unblock_all_temp()

    # -- device tracking -------------------------------------------------
    def _watch_devices(self):
        om = dbus.Interface(self.bus.get_object(BLUEZ, "/"),
                            "org.freedesktop.DBus.ObjectManager")
        om.connect_to_signal("InterfacesAdded", self._dev_added)
        om.connect_to_signal("InterfacesRemoved", self._dev_removed)
        try:
            objs = om.GetManagedObjects()
        except Exception:
            objs = {}
        for path, ifaces in objs.items():
            if "org.bluez.Device1" in ifaces:
                self._dev_added(path, ifaces)

    def _dev_removed(self, path, interfaces):
        p = str(path)
        if "org.bluez.Device1" in interfaces:
            self._watched_paths.discard(p)
            self.known_devices.pop(p, None)
            if p in self.connected_paths:
                self._mark(self.connected_paths[p], p, False)

    def _dev_added(self, path, ifaces):
        dev = ifaces.get("org.bluez.Device1")
        if not dev:
            return
        p = str(path)
        addr = str(dev.get("Address") or "")
        name = str(dev.get("Alias") or dev.get("Name") or addr)
        self.known_devices[p] = {
            "addr": addr,
            "name": name,
            "paired": bool(dev.get("Paired")),
            "trusted": bool(dev.get("Trusted")),
            "blocked": bool(dev.get("Blocked")),
            "connected": bool(dev.get("Connected")),
        }
        if p not in self._watched_paths:
            try:
                props = dbus.Interface(
                    self.bus.get_object(BLUEZ, p), "org.freedesktop.DBus.Properties")
                props.connect_to_signal("PropertiesChanged", self._dev_changed, path_keyword="path")
                self._watched_paths.add(p)
            except Exception:
                return
        if dev.get("Connected"):
            self._mark(name, p, True)

    def _dev_changed(self, iface, changed, invalidated, path=None):
        if iface != "org.bluez.Device1" or not path:
            return
        p = str(path)
        info = self.known_devices.setdefault(p, {
            "addr": "", "name": "", "paired": False, "trusted": False,
            "blocked": False, "connected": False,
        })
        if "Alias" in changed:
            info["name"] = str(changed["Alias"])
        elif "Name" in changed and not info["name"]:
            info["name"] = str(changed["Name"])
        if "Address" in changed:
            info["addr"] = str(changed["Address"])
        if "Paired" in changed:
            info["paired"] = bool(changed["Paired"])
        if "Trusted" in changed:
            info["trusted"] = bool(changed["Trusted"])
        if "Blocked" in changed:
            info["blocked"] = bool(changed["Blocked"])

        # Refresh slot display name if this device is stored in a slot
        slot = self._find_slot_by_path(p)
        if slot is not None and info["name"] and self.slots[slot]["name"] != info["name"]:
            self.slots[slot]["name"] = info["name"]
            self._save_slots_file()

        name = info["name"] or self._dev_name(p)
        if "Connected" in changed:
            info["connected"] = bool(changed["Connected"])
            self._mark(name, p, info["connected"])
        elif "Paired" in changed and info["paired"] and info["connected"]:
            self._on_target_paired_connected(p, info)
            self._render()
        elif "Name" in changed or "Alias" in changed:
            if p in self.connected_paths:
                self.connected_paths[p] = name
                with self.lock:
                    self.connected = list(self.connected_paths.values())
            self._render()

    def _dev_name(self, path):
        try:
            props = dbus.Interface(
                self.bus.get_object(BLUEZ, path), "org.freedesktop.DBus.Properties")
            d = props.GetAll("org.bluez.Device1")
            return str(d.get("Alias") or d.get("Name") or d.get("Address"))
        except Exception:
            return str(path).split("/")[-1].replace("_", ":")

    def _on_target_paired_connected(self, path, info):
        is_ready = bool(info.get("paired")) or self._notify
        if self.pair_mode and path not in self.temp_blocked:
            if not is_ready:
                # Still completing initial BLE pairing / numeric comparison — wait for Paired=True
                return
            # Remove from any old slot first if the same host re-paired
            old_slot = self._find_slot_by_path(path)
            if old_slot is not None and old_slot != self.active_slot:
                self.slots[old_slot] = None
            self.slots[self.active_slot] = {
                "path": path,
                "addr": info.get("addr", ""),
                "name": info.get("name", "") or self._dev_name(path),
            }
            self.pair_mode = False
            self._set_dev_prop(path, "Trusted", dbus.Boolean(True))
            self._save_slots_file()
            disp = _ascii_host_label(self.slots[self.active_slot]["name"],
                                     self.slots[self.active_slot]["addr"], self.active_slot)
            notify_toast("S%d PAIRED: %s" % (self.active_slot, disp[:9]))
            log("bound paired host %s -> slot %d" % (path, self.active_slot))
        target = self.slots.get(self.active_slot)
        if target and target["path"] == path and self._notify:
            self._schedule_adv_settle(1000)

    def _mark(self, name, path, on):
        log("device %s %s (%s)" % (name, "connected" if on else "disconnected", path))
        info = self.known_devices.get(path, {"addr": "", "name": name, "paired": False})
        if on:
            # Enforce single active slot! Reject unexpected peers if we are targeting a specific slot.
            target = self.slots.get(self.active_slot)
            if self.pair_mode:
                if path in self.temp_blocked:
                    log("ignoring/disconnecting temporarily blocked peer %s during pair mode" % path)
                    self._dev_disconnect_async(path)
                    return
                self.connected_paths[path] = name
                self._on_target_paired_connected(path, info)
                # Do NOT run hcitool lecup during initial pairing: an unencrypted
                # LL_CONNECTION_PARAM_REQ can collide with SMP/MTU handshake on
                # Windows 10/11 (reason 0 / ENOSYS). lecup runs after StartNotify.
            else:
                if target and target["path"] != path:
                    log("disconnecting non-target peer %s (active slot %d is %s)" % (
                        path, self.active_slot, target["path"]))
                    self._dev_disconnect_async(path)
                    return
                self.connected_paths[path] = name
                if info.get("paired") and self._notify:
                    # Only schedule on connect when StartNotify is already cached (slot switch /
                    # reconnect). On fresh launch (self._notify=False), wait for StartNotify so
                    # lecup never collides with Windows GATT Service Changed discovery.
                    self._schedule_ble_tune(
                        path, trigger="connect", delay_s=BLE_LECUP_CONNECT_DELAY_S)
                else:
                    # Still bump generation on fresh connect so any stale worker exits.
                    self._clear_ble_tune_state(path=path)
                if target is None:
                    self._on_target_paired_connected(path, info)
                else:
                    self._set_dev_prop(path, "Trusted", dbus.Boolean(True))
                    if self._notify:
                        self._schedule_adv_settle(1000)
        else:
            self.connected_paths.pop(path, None)
            self._clear_ble_tune_state(path=path)
            target = self.slots.get(self.active_slot)
            if target and target["path"] == path and not self.pair_mode:
                # Active target disconnected: re-enable advertising (keeping others blocked)
                # so the active target can seamlessly auto-reconnect.
                self._cancel_settle_timer()
                for i in range(1, NUM_SLOTS + 1):
                    if i != self.active_slot and self.slots[i]:
                        self._block_temp(self.slots[i]["path"])
                self._ensure_adv(True)

        with self.lock:
            self.connected = list(self.connected_paths.values())
        self._render()

    # -- report callbacks ------------------------------------------------
    def _set_notify(self, on):
        self._notify = on
        log("StartNotify" if on else "StopNotify")
        if on:
            if self.pair_mode:
                for p in list(self.connected_paths.keys()):
                    if p not in self.temp_blocked:
                        info = self.known_devices.get(p, {"addr": "", "name": self.connected_paths[p], "paired": True})
                        self._on_target_paired_connected(p, info)
                        break
            target = self.slots.get(self.active_slot)
            if target and target["path"] in self.connected_paths:
                self._schedule_adv_settle(1000)
                self._schedule_ble_tune(
                    target["path"], trigger="notify", delay_s=BLE_LECUP_NOTIFY_DELAY_S)
            elif self.connected_paths:
                first_path = next(iter(self.connected_paths.keys()))
                self._schedule_ble_tune(
                    first_path, trigger="notify", delay_s=BLE_LECUP_NOTIFY_DELAY_S)
        else:
            # HID notifications stopped -> keep LE advertising ON so target host can resubscribe
            self._clear_ble_tune_state(stage="notify")
            self._cancel_settle_timer()
            self._ensure_adv(True)
        self._render()

    def _on_led(self, data):
        if data:
            self.leds = data[0]
        self._render()

    def _on_proto(self, data):
        if data:
            self.boot_mode = (data[0] == 0)
        self._render()

    # -- sending ---------------------------------------------------------
    def _send_raw(self, mods, keys, boot=False):
        rep = bytes([mods, 0] + list(keys) + [0] * (6 - len(keys)))
        self.report.send(rep)
        if self.boot_mode:
            self.boot.send(bytes([mods, 0] + list(keys) + [0] * (6 - len(keys))))

    def _send_raw_sync(self, mods, keys):
        """Marshal D-Bus PropertiesChanged onto the GLib main loop thread."""
        done = threading.Event()

        def _dispatch():
            try:
                self._send_raw(mods, keys)
            finally:
                done.set()
            return False

        GLib.idle_add(_dispatch, priority=GLib.PRIORITY_HIGH)
        done.wait(0.25)

    def key(self, mods, usage):
        self.q.put((mods, usage))
        notify_ui(mods, usage)

    def _sender_loop(self):
        while True:
            item = self.q.get()
            if item is None:
                break
            mods, usage = item
            log("key mods=%02x usage=%02x queue=%d" % (mods, usage, self.q.qsize()))
            if usage:
                self._send_raw_sync(mods, [usage])
                time.sleep(BLE_KEY_HOLD_S)
            self._send_raw_sync(0, [])
            with self.lock:
                self.sent += 1
                if usage:
                    ch = REVERSEMAP.get(usage)
                    if mods & MOD_LSHIFT and ch and ch.isalpha():
                        ch = ch.upper()
                    self.last.append(ch or "?")
                    self.last = self.last[-10:]
            self._render()
            time.sleep(BLE_KEY_GAP_S)

    # -- screen ----------------------------------------------------------
    def _render(self):
        with self.lock:
            n = self.sent
            last = "".join(self.last)
            conn = ", ".join(self.connected) if self.connected else "-"
            is_conn = bool(self.connected)
        code = _PASSKEY["code"]
        target = self.slots.get(self.active_slot)
        if is_conn:
            link_mode = "ready"
            if target:
                disp_host = _ascii_host_label(target.get("name"), target.get("addr"), self.active_slot)
            else:
                disp_host = _ascii_host_label(conn, "", self.active_slot)
        elif self.pair_mode or not target:
            link_mode = "pair"
            disp_host = "PAIR SLOT %d..." % self.active_slot
        else:
            link_mode = "conn"
            disp_host = _ascii_host_label(target.get("name"), target.get("addr"), self.active_slot)

        notify_status(is_conn, self._notify, n, code, disp_host)
        notify_slots(self.active_slot, self._slot_mask(), link_mode, disp_host)
        if self.quiet:
            return
        if is_conn:
            head = "\x1b[1;32mCONNECTED\x1b[0m"
        elif link_mode == "pair":
            head = "\x1b[1;36mPAIRING SLOT %d\x1b[0m" % self.active_slot
        else:
            head = "\x1b[1;33mCONNECTING S%d\x1b[0m" % self.active_slot
        lines = [
            "\x1b[1;37m BT Keyboard\x1b[0m  " + self.name,
            "",
            " " + head + "   notify: " + ("yes" if self._notify else "no"),
            " host: " + disp_host[:24],
            "",
            " sent %-6d%s" % (n, ("  pair %06d" % code) if code else ""),
            " " + last[:30],
            "",
            " slots: Alt+1/2/3   pair: Alt+P",
            " quit: Hold Esc 3s or Alt+Esc",
        ]
        ui("\r\n".join(lines) + "\r\n")

    # Local CPZ Cat hotkeys (Alt+<key> = ESC + <key> in Linux VT fallback mode)
    # — intercepted locally and NEVER forwarded to the paired BLE host.
    _CAT_HOTKEYS = {
        b"d": "M toggle",
        b"D": "M toggle",
        b"c": "C next",
        b"C": "C prev",
        b"h": "H toggle",
        b"H": "? toggle",
        b"m": "A toggle",
        b"M": "A toggle",
        b"q": "O left",
        b"Q": "O left",
        b"e": "O right",
        b"E": "O right",
        b"w": "O reset",
        b"W": "O reset",
        b"/": "? toggle",
        b"?": "? toggle",
    }

    # -- stdin -----------------------------------------------------------
    def _decode(self, buf):
        """Split a byte buffer into key events; returns leftover."""
        while buf:
            if buf[0:1] == b"\x1b":
                if len(buf) >= 2 and buf[1:2] in (b"1", b"2", b"3"):
                    self.switch_slot(int(buf[1:2].decode()))
                    buf = buf[2:]
                    continue
                if len(buf) >= 2 and buf[1:2] in (b"p", b"P"):
                    self.enter_pair_mode(smart_empty=True)
                    buf = buf[2:]
                    continue
                if len(buf) >= 2 and buf[1:2] in self._CAT_HOTKEYS:
                    cmd = self._CAT_HOTKEYS[buf[1:2]]
                    notify_cmd(cmd)
                    log("cat hotkey %r -> %s" % (buf[0:2], cmd))
                    buf = buf[2:]
                    continue
                seq = self._match_seq(buf)
                if seq is None:
                    if len(buf) == 1:
                        break               # wait briefly for escape seq or Alt+key
                    if buf.startswith(b"\x1b[") or buf.startswith(b"\x1bO"):
                        if len(buf) < 6:
                            break           # incomplete CSI/SS3 sequence
                    self.key(0, K_ESC)
                    buf = buf[1:]
                    continue
                name, key = seq
                buf = buf[name:]
                if key:
                    self.key(*key)
                continue
            b0 = buf[0]
            try:
                ch = buf.decode("utf-8", "ignore")[0]
                ln = len(ch.encode("utf-8"))
            except Exception:
                ch, ln = chr(b0), 1
            buf = buf[ln:]
            key = char_to_key(ch)
            if key:
                self.key(*key)
        return buf

    def _match_seq(self, buf):
        # longest sequence first
        for seq in sorted(_SEQS, key=len, reverse=True):
            s = seq.encode()
            if buf.startswith(s):
                return (len(s), _SEQS[seq])
            if s.startswith(buf):           # incomplete: wait for more bytes
                return None
        return None


REVERSEMAP = {v[1]: k for k, v in _CHARS.items() if not k.isupper()}


# -------------------------------------------------------------------- main

QUIT_KEYS = (b"\x1c",)          # Ctrl+\


def dump_keys():
    """Debug: print raw bytes the launcher's VT delivers for each key."""
    fd = sys.stdin.fileno()
    saved = termios.tcgetattr(fd) if sys.stdin.isatty() else None
    if saved:
        tty.setraw(fd)
    sys.stdout.write("raw key dump (Ctrl+\\ quits)\r\n")
    sys.stdout.flush()
    try:
        while True:
            data = os.read(fd, 64)
            if not data or any(k in data for k in QUIT_KEYS):
                break
            hexs = " ".join("%02x" % b for b in data)
            sys.stdout.write("%-26s %s\r\n" % (hexs, data.decode("utf-8", "replace")))
            sys.stdout.flush()
    finally:
        if saved:
            termios.tcsetattr(fd, termios.TCSADRAIN, saved)
    return 0


def main():
    ap = argparse.ArgumentParser(description="CPZ as a BLE HID keyboard")
    ap.add_argument("--name", default="CPZ Cat")
    ap.add_argument("--quiet", action="store_true", help="no screen output")
    ap.add_argument("--no-cat", action="store_true",
                    help="use plain text terminal UI instead of KuroCat fb0 UI")
    ap.add_argument("--cat-mode", choices=("2d", "3d"), default=None,
                    help="KuroCat renderer mode (default: saved preference or 3d)")
    ap.add_argument("--cat-skin", default=None,
                    help="KuroCat coat skin (black/orange-tabby/calico/tuxedo/ragdoll/siamese)")
    ap.add_argument("--cat-bg", choices=("teal", "dark", "warm"), default="teal",
                    help="KuroCat backdrop theme (default: teal)")
    ap.add_argument("--stdin", action="store_true",
                    help="force VT stdin input instead of direct Linux evdev keyboard")
    ap.add_argument("--evdev", default=None,
                    help="explicit /dev/input/eventN keyboard device path")
    ap.add_argument("--dump", action="store_true",
                    help="only dump raw key bytes (no bluetooth)")
    args = ap.parse_args()

    if args.dump:
        return dump_keys()

    # one instance only: a second copy would register a second HID service
    # and iOS would see two keyboards (and subscribe to the wrong handles)
    global _LOCKFILE
    _LOCKFILE = open("/tmp/cpzbtkbd.lock", "w")
    try:
        fcntl.flock(_LOCKFILE, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        print("BT Keyboard is already running (second instance refused).")
        return 1

    # Auto-launch KuroCat on /dev/fb0 when available unless --no-cat/--quiet
    cat_proc = None
    cat_log = None
    if not args.quiet and not args.no_cat:
        cat_bin = _find_cpzcat()
        if cat_bin and os.path.exists("/dev/fb0"):
            try:
                cat_log = open("/tmp/cpzcat.log", "a")
                cmd = [cat_bin, "--hud", "--bg", args.cat_bg]
                if args.cat_mode:
                    cmd.extend(["--mode", args.cat_mode])
                if args.cat_skin:
                    cmd.extend(["--skin", args.cat_skin])
                cat_proc = subprocess.Popen(
                    cmd,
                    stdin=subprocess.DEVNULL,
                    stdout=subprocess.DEVNULL,
                    stderr=cat_log,
                )
                args.quiet = True
                if sys.stdout.isatty():
                    sys.stdout.write("\x1b[?25l")
                    sys.stdout.flush()
                log("launched cpzcat pid=%d cmd=%r" % (cat_proc.pid, cmd))
            except Exception as e:
                log("cpzcat launch failed: %s" % e)
                cat_proc = None

    _QUIET[0] = args.quiet

    dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
    dbus.mainloop.glib.threads_init()

    try:
        kb = BtKeyboard(name=args.name, quiet=args.quiet)
    except Exception as e:
        if cat_proc is not None:
            try:
                cat_proc.terminate()
                cat_proc.wait(timeout=1.0)
            except Exception:
                pass
        print("failed to start: %s" % e)
        return 1

    loop = GLib.MainLoop()
    state = {"buf": b"", "stop": False, "esc_timer": None}

    def _flush_bare_esc():
        state["esc_timer"] = None
        if state["buf"] == b"\x1b":
            state["buf"] = b""
            kb.key(0, K_ESC)
        return False

    def shutdown(reason=""):
        if state["stop"]:
            return
        state["stop"] = True
        log("shutdown: %s" % reason)
        kb.q.put(None)
        notify_exit_hold(0, 0)
        try:
            kb.cleanup_slots()
        except Exception:
            pass
        try:
            kb.gatt_mgr.UnregisterApplication(dbus.ObjectPath(APP_PATH))
        except Exception:
            pass
        try:
            kb.adapter.Set("org.bluez.Adapter1", "Discoverable", dbus.Boolean(False))
        except Exception:
            pass
        loop.quit()

    def on_signal(*_):
        shutdown("signal")
        return True

    for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        GLib.unix_signal_add(GLib.PRIORITY_HIGH, sig, on_signal)

    fd = None
    saved = None
    ev_fd = None
    use_evdev = False

    if not args.stdin:
        ev_fd, ev_path, ev_name, is_tca8418 = open_evdev_keyboard(args.evdev)
        if ev_fd is not None:
            use_evdev = True
            log("input=evdev path=%s name=%r tca8418=%s" % (ev_path, ev_name, is_tca8418))

    if use_evdev:
        ev_state = {
            "mods": 0,
            "active_hid": {},   # evdev code -> hid usage (for key-up sound)
            "consumed": set(),  # evdev codes swallowed by local hotkeys
            "esc_start": None,  # monotonic timestamp while bare ESC is held
            "esc_timer": None,
            "esc_shown": False,
        }

        def _cancel_esc_hold(send_clear=True):
            if ev_state["esc_timer"] is not None:
                try:
                    GLib.source_remove(ev_state["esc_timer"])
                except Exception:
                    pass
                ev_state["esc_timer"] = None
            was_shown = ev_state["esc_shown"]
            ev_state["esc_start"] = None
            ev_state["esc_shown"] = False
            if send_clear and was_shown:
                notify_exit_hold(0, 0)
            return was_shown

        def _tick_esc_hold():
            t0 = ev_state["esc_start"]
            if t0 is None or state["stop"]:
                ev_state["esc_timer"] = None
                return False
            elapsed = time.monotonic() - t0
            if elapsed < ESC_HOLD_SHOW_S:
                return True
            ev_state["esc_shown"] = True
            if elapsed >= ESC_HOLD_EXIT_S:
                ev_state["esc_timer"] = None
                ev_state["esc_start"] = None
                notify_exit_hold(100, 0)
                log("hold ESC 3s -> exiting")
                shutdown("hold esc 3s")
                return False
            pct = max(1, min(99, int((elapsed / ESC_HOLD_EXIT_S) * 100.0)))
            rem = max(1, int(math.ceil(ESC_HOLD_EXIT_S - elapsed)))
            notify_exit_hold(pct, rem)
            return True

        def on_evdev(_fd, _cond):
            try:
                raw = os.read(_fd, _EV_STRUCT.size * 64)
            except BlockingIOError:
                return True
            except OSError:
                return False
            if not raw:
                return True
            n = len(raw) - (len(raw) % _EV_STRUCT.size)
            for off in range(0, n, _EV_STRUCT.size):
                _sec, _usec, kind, code, value = _EV_STRUCT.unpack_from(raw, off)
                if kind != EV_KEY:
                    continue
                if code in _EVDEV_MODS:
                    bit = _EVDEV_MODS[code]
                    if value == 0:
                        ev_state["mods"] &= ~bit
                    else:
                        ev_state["mods"] |= bit
                    continue
                if code in _EVDEV_IGNORE:
                    continue

                if value == 0:
                    # Release of bare ESC: quick tap (<0.28s) sends real ESC to BLE host;
                    # partial hold (>=0.28s) cancels exit cleanly with a helpful hint!
                    if code == 1 and ev_state["esc_start"] is not None:
                        elapsed = time.monotonic() - ev_state["esc_start"]
                        was_shown = _cancel_esc_hold(send_clear=True)
                        if elapsed < ESC_HOLD_SHOW_S and not was_shown:
                            kb.key(0, K_ESC)
                            notify_ui_up(K_ESC)
                        else:
                            notify_toast("HOLD ESC 3S:EXIT")
                        continue
                    if code in ev_state["consumed"]:
                        ev_state["consumed"].discard(code)
                        continue
                    usage = ev_state["active_hid"].pop(code, 0)
                    if usage:
                        notify_ui_up(usage)
                    continue

                # Any non-ESC press cancels an in-progress ESC hold
                if code != 1 and value == 1 and ev_state["esc_start"] is not None:
                    _cancel_esc_hold(send_clear=True)

                held_mods = ev_state["mods"]
                alt_held = bool(held_mods & (MOD_LALT | MOD_RALT))
                ctrl_held = bool(held_mods & (MOD_LCTRL | MOD_RCTRL))
                shift_held = bool(held_mods & (MOD_LSHIFT | MOD_RSHIFT))

                # Bare ESC hold-to-exit (3s countdown with visual bar; quick tap still sends ESC!)
                if code == 1 and not alt_held and not ctrl_held and not shift_held:
                    if value == 1 and ev_state["esc_start"] is None:
                        ev_state["esc_start"] = time.monotonic()
                        ev_state["esc_shown"] = False
                        ev_state["esc_timer"] = GLib.timeout_add(50, _tick_esc_hold)
                    continue

                # Instant quit shortcuts: Alt+Esc or Ctrl+\
                if (alt_held and not ctrl_held and code == 1) or (
                    ctrl_held and ((is_tca8418 and code == 86) or ((not is_tca8418) and code == 43))
                ):
                    ev_state["consumed"].add(code)
                    log("quit shortcut code=%d mods=%02x" % (code, held_mods))
                    shutdown("quit key")
                    return False

                # Multi-device BLE slot switching & pairing: Alt+1/2/3, Alt+P, Alt+Backspace
                if alt_held and not ctrl_held and code in _EVDEV_ALT_SLOT_KEYS:
                    if value == 1:
                        kb.switch_slot(_EVDEV_ALT_SLOT_KEYS[code])
                    ev_state["consumed"].add(code)
                    continue
                if alt_held and not ctrl_held and code == _EVDEV_ALT_PAIR_KEY:
                    if value == 1:
                        kb.enter_pair_mode(smart_empty=True)
                    ev_state["consumed"].add(code)
                    continue
                if alt_held and not ctrl_held and code == _EVDEV_ALT_FORGET_KEY:
                    if value == 1:
                        kb.forget_active_slot()
                    ev_state["consumed"].add(code)
                    continue

                # On-screen shortcut help overlay: Alt+/ (or Alt+?); Shift+Alt+H also toggles below
                is_help_slash = (is_tca8418 and code in (92, 93)) or ((not is_tca8418) and code == 53)
                if alt_held and not ctrl_held and is_help_slash:
                    if value == 1:
                        notify_cmd("? toggle")
                        log("cat evdev hotkey code=%d mods=%02x -> ? toggle" % (code, held_mods))
                    ev_state["consumed"].add(code)
                    continue

                # Local CPZ Cat hotkeys: Alt + D/C/H/M/Q/E/W (never sent to BLE host!)
                if alt_held and not ctrl_held and code in _EVDEV_ALT_HOTKEYS:
                    cmd, allow_rep = _EVDEV_ALT_HOTKEYS[code]
                    if value == 1 or allow_rep:
                        if code == 46 and shift_held:
                            cmd = "C prev"
                        elif code == 35 and shift_held:
                            cmd = "? toggle"
                        notify_cmd(cmd)
                        log("cat evdev hotkey code=%d mods=%02x -> %s" % (code, held_mods, cmd))
                    ev_state["consumed"].add(code)
                    continue

                mapped = evdev_to_hid(code, held_mods, is_tca8418)
                if mapped:
                    mods, usage = mapped
                    ev_state["active_hid"][code] = usage
                    kb.key(mods, usage)
            return True

        GLib.io_add_watch(ev_fd, GLib.IO_IN, on_evdev)
    else:
        log("input=stdin fallback")
        fd = sys.stdin.fileno()
        if sys.stdin.isatty():
            saved = termios.tcgetattr(fd)
            tty.setraw(fd)

        def on_stdin(_fd, _cond):
            try:
                data = os.read(_fd, 512)
            except OSError:
                return False
            if not data:
                return False
            if any(k in data for k in QUIT_KEYS):
                shutdown("quit key")
                return False
            state["buf"] = kb._decode(state["buf"] + data)
            if state["esc_timer"] is not None:
                GLib.source_remove(state["esc_timer"])
                state["esc_timer"] = None
            if state["buf"] == b"\x1b":
                state["esc_timer"] = GLib.timeout_add(45, _flush_bare_esc)
            return True

        GLib.io_add_watch(fd, GLib.IO_IN, on_stdin)

    threading.Thread(target=kb._sender_loop, daemon=True).start()
    kb._render()

    # Periodic BT state sync so cpzcat receives initial state once its socket binds
    def _sync_pet():
        if state["stop"]:
            return False
        if cat_proc is not None and cat_proc.poll() is not None:
            log("cpzcat exited unexpectedly rc=%s -> shutting down" % cat_proc.returncode)
            shutdown("cpzcat exited")
            return False
        kb._render()
        return True

    GLib.timeout_add(300, lambda: (kb._render(), False)[1])
    GLib.timeout_add(1500, _sync_pet)

    try:
        loop.run()
    finally:
        try:
            kb.cleanup_slots()
        except Exception:
            pass
        if ev_fd is not None:
            try:
                os.close(ev_fd)
            except OSError:
                pass
        if cat_proc is not None:
            try:
                cat_proc.terminate()
                cat_proc.wait(timeout=1.5)
            except Exception:
                try:
                    cat_proc.kill()
                except Exception:
                    pass
        if cat_log is not None:
            try:
                cat_log.close()
            except Exception:
                pass
        if saved is not None and fd is not None:
            try:
                termios.tcsetattr(fd, termios.TCSADRAIN, saved)
            except Exception:
                pass
        if sys.stdout.isatty():
            try:
                sys.stdout.write("\x1b[?25h")
                sys.stdout.flush()
            except Exception:
                pass
        if not args.quiet:
            ui("\x1b[2J\x1b[H BT Keyboard stopped\r\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
