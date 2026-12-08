# CPZ Cat · KuroCat on Cardputer Zero

**Turns an M5Stack Cardputer Zero into a desk cat that types along with you — and a real Bluetooth keyboard while it's at it.**

> **Unofficial port.** This project brings [KuroCat](https://github.com/qianyiai/KuroCat)'s 2D/3D engines,
> artwork and mechanical key sounds to the Cardputer Zero (upstream MIT, © qianyiai and contributors).
> KuroCat itself is a desktop app; its official site is kurocat.org — this project is not affiliated with it.

[简体中文](README.md) · [English](README.en.md)

![CPZ Cat](screenshots/hero.png)

## What it is

The Cardputer Zero (CPZ) is a thumb-sized Linux handheld: Raspberry Pi CM0, quad Cortex-A53, 512 MB RAM,
a 320×170 RGB565 panel, plus Bluetooth, a microphone and a 3.5 mm jack.

This project puts two things on it and stitches them together:

1. **A BLE HID keyboard** (HID over GATT, service `0x1812`) — pair it with a phone, tablet or PC and just type.
2. **A cat** — KuroCat's 2D vector engine and 3D procedural engine, ported 1:1 onto the VC4 GPU.

The cat eats the keys you press: keycaps light up, paws lift, WPM climbs, it yawns when bored,
puts on gaming headphones when you plug in a 3.5 mm jack, changes coat colour, and follows you
across three paired devices. Every `Alt+` chord is consumed locally and never leaks to the host.

> The desktop KuroCat is Rust + Tauri with a WebView and ~76 MB RSS. There is none of that here:
> the 2D mode is a parametric vector cat, the 3D mode is procedural geometry with hand-written GLSL,
> and the whole binary is 773 KB.

## Highlights

| | |
|---|---|
| **2D / 3D engines** | `Alt+D` switches live; the choice is remembered in `~/.config/cpzcat.conf` |
| **6 official coats** | `KURO` black / `TABBY` orange / `CALICO` / `TUXEDO` / `RAGDOLL` / `SIAMESE`, cycled with `Alt+C` |
| **3 host slots** | Up to three paired devices, switched with `Alt+1/2/3`; the old host is muted while switching so keys never cross over |
| **Native HUD** | 1× pixel-art panel: BLE state, slot lamps, host name, pairing code, keycap, KEY/WPM, mode/coat/mute/headset |
| **Mechanical key sounds** | 18 samples from upstream, 48 kHz low-latency mix (PipeWire `pw-cat` ~10 ms, ALSA fallback), `Alt+M` to mute |
| **3.5 mm detection** | Reads `EV_SW / SW_HEADPHONE_INSERT`; the cat puts on RGB headphones when you plug in, and takes them off when you pull out |
| **No status-bar flicker** | Runs as a native `Terminal=false` fullscreen app plus `DesktopGuard`, which pauses launcher repaints |
| **Safe exit** | Hold `Esc` for 3 s (with `3S/2S/1S` countdown) to quit; a short tap still sends `ESC` to the host |
| **3D camera nudge** | `Alt+Q` / `Alt+E` orbit, `Alt+W` recentres |

## Screenshots

3D procedural engine — one-piece pear-shaped body, GPU vertex bending and head turns, velvet studio
lighting, analytic surface eyes, dynamic paws and tail, red collar with a golden bell:

![3D skins](screenshots/skins_3d.png)

2D vector engine — 240 Hz spring spine, bezier ears, gaze that follows the last key, yawns, airplane ears:

![2D skins](screenshots/skins_2d.png)

Moods and hardware reactions (headphones / yawn / grumpy):

![moods](screenshots/moods_3d.png)

## Requirements

- **M5Stack Cardputer Zero** (Raspberry Pi CM0 · 4×Cortex-A53 · 512 MB · 320×170 RGB565 · BLE · 3.5 mm jack)
- Debian 13 (trixie) aarch64, BlueZ ≥ 5.5x, PipeWire *or* ALSA
- Runtime packages: `python3-dbus`, `python3-gi` (preinstalled on the device)
- Build: Rust stable (tested on 1.100, native `cargo` on the device) and Python 3

## Install

**One command (Windows → CPZ, recommended)**

```powershell
.\deploy.ps1
```

It builds the ARM64 `cpzcat`, packs `cpzcat_<ver>_arm64.deb`, installs it over `sudo -S`, and restarts
`APPLaunch` so the **CPZ Cat** icon shows up on the desktop.

**Manual**

```sh
# on the device, with the sources synced to ~/cpzcat
cd ~/cpzcat && cargo build --release
python3 packaging/make_package.py          # produces cpzcat_<ver>_arm64.deb
sudo dpkg -i cpzcat_<ver>_arm64.deb
sudo systemctl --user restart APPLaunch.service
```

Everything installs under `/usr/share/APPLaunch/` (AppStore path policy):
`bin/cpzcat` (renderer), `lib/cpzcat/cpzbtkbd.py` (BLE keyboard), `bin/cpzbtkbd` (wrapper),
`applications/cpzcat.desktop` and `share/images/cpzcat.png`.

> Version and flags: `cpzcat --version` / `cpzcat --help` — they print and exit without
> initialising the GPU, framebuffer, evdev headphone listener or audio.

## Usage

1. Tap **CPZ Cat** on the desktop — the cat appears.
2. On your phone: Settings → Bluetooth → **CPZ Cat**. The phone shows a 6-digit code and the device
   HUD shows `PAIRING CODE`; confirm on the phone (the app accepts automatically — the code is only for checking).
3. Type on the phone; the cat reacts.
4. Quit: **hold `Esc` for 3 seconds** (or `Alt+Esc` / `Ctrl+\`).

> Pairings are stored by BlueZ, so reboots don't need re-pairing. The app must stay in the foreground —
> the launcher only delivers keys to the focused app.
>
> **Bluetooth device name**: On startup, `cpzbtkbd.py` sets both the LE advertising `LocalName` and BlueZ's
> `Adapter1.Alias` (served over GAP `0x2A00` Device Name) to **CPZ Cat** (overrideable via `--name`).
> iOS caches the old device name (such as `CPZ Keyboard`) for already-bonded peripherals — after renaming,
> you **must tap "Forget This Device" on your phone and pair once more** to refresh the name.
>
> **Pairing & switching multiple hosts**: While an active host (e.g. your iPhone) is connected, CPZ Cat
> intentionally stops LE advertising to prevent keystroke crosstalk and background reconnect fights, so a
> second PC or tablet will not see it until you enter pairing mode. To add a 2nd or 3rd host:
> 1. Press **`Alt + P`** on CPZ (or switch to an empty slot with **`Alt + 2`** / **`Alt + 3`**) — CPZ
>    disconnects and temporarily shields the current host, selects an empty slot (cyan `PAIR..` lamp on
>    the HUD), and starts discoverable LE advertising.
> 2. On the new host (Windows PC / Mac / tablet / phone), scan for **`CPZ Cat`** and pair (on Windows 11,
>    if it does not appear under Default discovery, set *Settings → Bluetooth & devices → Devices →
>    Bluetooth devices discovery* to **Advanced**).
> 3. Once paired, switch hosts anytime with **`Alt + 1`** / **`Alt + 2`** / **`Alt + 3`**.

### Shortcuts (all consumed locally, never sent to the host)

| Shortcut | Action |
|---|---|
| `Alt + 1/2/3` | Switch Bluetooth host slot (an empty slot starts pairing) |
| `Alt + P` | Pair a new device (picks an empty slot, never overwrites an existing one) |
| `Alt + Backspace` | Unbind the current slot and reopen pairing |
| `Alt + D` | Toggle 2D / 3D |
| `Alt + C` | Cycle coat (`Shift+Alt+C` goes backwards) |
| `Alt + M` | Mute / unmute key sounds (remembered) |
| `Alt + H` | Toggle the gaming headset (3.5 mm plug events still drive it) |
| `Alt + Q` / `E` / `W` | 3D camera left / right / recentre |
| `Alt + /` · `Shift + Alt + H` | Toggle on-screen shortcut help overlay (left HUD column) |
| Hold `Esc` 3 s · `Alt + Esc` · `Ctrl + \` | Quit back to the desktop |

## Bluetooth Disconnect Troubleshooting

If the link to an iPhone (or other host) drops intermittently and reconnects on its own within a few seconds (`/tmp/cpzbtkbd.log` shows `disconnected` → `connected` + `StartNotify`), the cause is usually radio contention rather than pairing failure:

1. **Broadcom/Cypress 2.4 GHz Wi-Fi/BLE coexistence truncation**: `dmesg` shows `Bluetooth: hci0: ACL packet for unknown connection handle ...` / `Unexpected continuation frame (len 0)` when Wi-Fi and BLE collide on the shared 2.4 GHz radio.
2. **Tight initial BLE connection parameters (primary cause)**: CPZ acts as a BLE **Peripheral** while the phone/PC is the **Central**. Tight initial parameters (`interval 24..40` = 30–50 ms, `conn_latency=0`, `supervision_timeout=42` = 420 ms) require a response on every event and drop the link as soon as a brief Wi-Fi collision delays a couple of events.
3. **Wi-Fi power save on the same 2.4 GHz channel**: `brcmfmac` enables `power_save` by default, which amplifies collisions — especially if CPZ's Wi-Fi and BLE are both connected to the same iPhone's 2.4 GHz hotspot.

**What CPZ Cat does automatically**:
- **BLE connection parameter update request (`hcitool lecup`)**: as a BLE Peripheral, CPZ cannot force link parameters unilaterally — the Central (e.g. iPhone / Windows) makes the final decision. Once the link is **paired and encrypted** (1.5 s after paired reconnect or initial `StartNotify`, deduplicated to once per connection), `cpzbtkbd.py` sends a non-blocking `hcitool lecup --handle <H> --min 12 --max 24 --latency 0 --timeout 600` request (15–30 ms low-latency interval, latency 0 for snappy typing on PC and phone, 6 s supervision timeout to prevent 2.4 GHz coexistence drops).
  - Note: `hcitool lecup` often exits with `Connection timed out(110)` when it misses the HCI Command Complete event even though the Central applied the parameters; CPZ Cat logs this as likely applied and does **not** retry.
  - Set `CPZ_BT_TUNE=0` to disable automatic tuning.
- **Wi-Fi power save**: on startup (`_power_on()`), if `wlan0` exists, attempts `iw dev wlan0 set power_save off`; if unprivileged, logs an explicit `sudo` hint to `/tmp/cpzbtkbd.log` without affecting typing.

**One-time setup & user-side steps**:
1. **Grant file capabilities to `hcitool` (required once, safer than running the app as root)**:
   ```sh
   sudo setcap cap_net_admin,cap_net_raw+ep /usr/bin/hcitool
   ```
   Once set, the normal `pi` user under APPLaunch can run `hcitool lecup` directly without `sudo`. Because `bluez` package upgrades reset file capabilities, `cpzbtkbd.py` re-checks `getcap /usr/bin/hcitool` on every connection and logs the `setcap` command whenever capabilities are missing.
2. **Turn off Wi-Fi power save** (`iw` requires `sudo`):
   ```sh
   sudo iw dev wlan0 set power_save off
   ```
3. **Avoid 2.4 GHz Wi-Fi/BLE overlap**: connect CPZ to a **5 GHz** network (or turn Wi-Fi off while using it purely as a Bluetooth keyboard) instead of sharing a 2.4 GHz phone hotspot with BLE.

## How it works

```
/dev/input/cardputer-zero-internal   (evdev, tca8418c key matrix)
        │
        ├──► cpzbtkbd.py ── HID over GATT notifications ──► phone / tablet / PC
        │        │
        │        └── unix datagram (/tmp/cpzcat.keys + state) ──► cpzcat
        │
        └──► cpzcat (Rust) ── EGL/GLES2 offscreen 640×340 (2× SSAA)
                                  │
                                  └── RGB565 ──► /dev/fb0 ──► 320×170 panel
```

Two facts drive the design:

- **The CPZ panel has no compositor.** Native apps `mmap("/dev/fb0")` and treat it as an RGB565
  framebuffer (the same contract FilmBox uses). So instead of opening a window, the renderer draws
  offscreen, `glReadPixels`, converts to RGB565 and memcpy's the panel.
- **There is exactly one stream of keys.** `cpzbtkbd.py` reads evdev, consumes `Alt+` chords locally and
  both sends HID reports to the host and writes a datagram for the cat.

## Performance (measured on the CM0)

| | |
|---|---|
| Frame rate | 33 fps cap (`--fps` adjustable); the panel itself runs at roughly 50 Hz |
| Rendering | 640×340 offscreen + 2× box downscale (anti-aliasing) on VC4 GLES2 |
| Resident memory | `VmRSS ≈ 28 MB` |
| Binary | 773 KB, linked against `libEGL` / `libGLESv2`, zero third-party crates |
| Build | ~1 minute for `cargo build --release` on the device |

## Layout

```
cpzbtkbd.py              BLE HID (HOGP) keyboard + 3 host slots + shortcut interception (Python / BlueZ D-Bus)
cpzcat/src/main.rs       fb0, EGL/GLES2, engine switching, audio wiring, config persistence
cpzcat/src/cat2d.rs      2D engine (spring spine, bezier ears, gaze, FX)
cpzcat/src/cat3d.rs      3D engine (procedural meshes, fur/eye/solid shaders)
cpzcat/src/skin.rs       6 coats (2D/3D palettes, linear colour conversion)
cpzcat/src/hud.rs        320×170 pixel HUD
cpzcat/src/audio.rs      48 kHz polyphonic key audio (PipeWire / ALSA)
cpzcat/src/hw.rs         3.5 mm detection (EVIOCGSW) + DesktopGuard
packaging/               .deb builder and 256×256 icon
deploy.ps1               one-command build + package + deploy from Windows
screenshots/             on-device renders used by this README (`--demo-snapshots`)
proto/                   early feasibility probes and sketches (kept as evidence, not built)
docs/ble-hid-notes.md    BLE HID implementation notes and pitfalls (Chinese)
docs/STORE-LISTING.md   M5 store listing copy (zh + en) and submission checklist
app-builder.json         Machine-readable store manifest (title/summary/category/permissions/shots)
```

## Known limits

- Three paired devices max; switching disconnects the old host rather than sending to both
- No key repeat, and no chords such as `Shift+arrow`
- No CJK output — use the phone's own IME
- The 2D/3D modes are algorithm ports, not pixel-perfect clones; 320×170 limits how much detail fits
- Audio needs PipeWire or ALSA; with neither, it runs silent
- Must be launched by APPLaunch (`Terminal=false`), otherwise it can't get foreground keyboard focus

## Security note

`deploy.ps1` / `install.sh` need the device sudo password and read it from `.device_pass` in the repo root.
That file **is git-ignored and has never been committed** — a normal `git clone` / `git push` will not carry it.
If you upload the folder as a zip instead of pushing, double-check the archive doesn't contain `.device_pass`.

## Credits & licence

- **KuroCat** ([qianyiai/KuroCat](https://github.com/qianyiai/KuroCat), MIT) — the 2D/3D engine algorithms,
  artwork and mechanical key sounds are ported from upstream; © qianyiai and contributors.
- This project's code is released under **MIT**; see `LICENSE` and `THIRD-PARTY-NOTICES.md`.
