# CPZ Cat — Cardputer Zero App Store Publishing Sheet

> Metadata values below mirror [`app-builder.json`](app-builder.json). Update both together when bumping versions.

## Package

| Field | Value |
|---|---|
| Package Name (`package_name`) | `cpzcat` |
| App Name (`app_name`) | `CPZ Cat` (`zh-CN`: `CPZ Cat 猫咪键盘`) |
| Binary Name (`bin_name`) | `cpzcat` (launched via `/usr/local/bin/cpzbtkbd`) |
| Architecture | `arm64` |
| Categories | `Utility`, `Entertainment` |
| License | `MIT` |
| Share Code | `CPZC` |
| Author | `HIBIKI` (`@DD-HIBIKI`) |
| Summary (en) | `Desk cat that types with you + BLE keyboard: 6 coats, key sounds, 3 hosts` |
| Summary (zh-CN) | `会跟着你敲键盘的 KuroCat 桌宠 + 蓝牙键盘：6 花色、机械键音、3 台设备切换` |
| Runtime Depends | `python3, python3-dbus, python3-gi, bluez, libegl1, libgles2, alsa-utils, pipewire-bin` |
| Maintainer Scripts | None (`DEBIAN/postinst` intentionally omitted for store portal compliance) |
| Permissions | `camera: false`, `microphone: false`, `imu: false`, `network: false`, `additional_hardware: false`, `background_service: false`, `external_display: false` |

## Version

- **Version**: `1.3.1`
- **Target artifact**: `cpzcat_1.3.1_arm64.deb` (build on Cardputer Zero ARM64 via `cargo build --release` + `python3 packaging/make_package.py --version 1.3.1`)
- **Version sync points**:
  - `app-builder.json` (`"version": "1.3.1"`)
  - `cpzcat/Cargo.toml` (`version = "1.3.1"`)
  - `packaging/make_package.py` (`VERSION = "1.3.1"`)
  - `deploy.ps1` (`$Version = "1.3.1"`)

## Source

- **Source Repository (`store.source_repo`)**: `https://github.com/DD-HIBIKI/cpzcat`
- **Upstream Attribution**: Unofficial Cardputer Zero port of [KuroCat](https://github.com/qianyiai/KuroCat) 2D/3D engines, artwork, and mechanical key sounds (MIT, © qianyiai and contributors); see `LICENSE` and `THIRD-PARTY-NOTICES.md`.

## Screenshots

- **App Icon (`store.icon`)**: `packaging/icon-256.png` (`256×256` PNG)
- **Store Screenshots (`store.screenshots`, 6 × `320×170` PNG)**:
  1. `screenshots/store/01-3d-idle-hud.png` — 3D Kuro idle + native 1× pixel HUD
  2. `screenshots/store/02-3d-typing.png` — 3D active typing with glowing keycap & WPM
  3. `screenshots/store/03-3d-headset.png` — 3.5 mm jack detection & 3D RGB gaming headset
  4. `screenshots/store/04-2d-kuro-headset.png` — 2D vector engine + 2D headset
  5. `screenshots/store/05-2d-calico.png` — 2D Calico coat switch showcase
  6. `screenshots/store/06-3d-yawn.png` — 3D yawn idle animation

## Preflight

Run before building the final store `.deb` and uploading to <https://dev.cardputer.cc> (or `czdev publish`):

1. **Hardware Release Gates**: Complete all blocking checks in [`docs/RELEASE-CHECKLIST.md`](docs/RELEASE-CHECKLIST.md) — specifically on-device **multi-device switching** (`Alt+1/2/3`, `Alt+P`, `Alt+Backspace`) and **3.5 mm headphone jack plug/unplug**.
2. **Code & Build Checks**:
   - `python3 -m py_compile cpzbtkbd.py mkicon.py packaging/make_package.py cpzcat/scripts/pack_typing_sounds.py`
   - `cargo check --release` and on-device `cargo build --release` (zero warnings)
   - On-device smoke check: `cpzcat --version` prints `cpzcat 1.3.1` and exits `0` without initializing EGL, `/dev/fb0`, or audio; `cpzcat --help` prints usage and exits `0`.
3. **Package Inspection**:
   - Rebuild `cpzcat_1.3.1_arm64.deb` on device via `python3 packaging/make_package.py --version 1.3.1`.
   - Confirm `dpkg-deb -I` reports `Package: cpzcat`, `Version: 1.3.1`, `Architecture: arm64`, updated `Depends` (no `libx11-6`, includes `alsa-utils, pipewire-bin`), and zero maintainer scripts (`postinst` absent).
   - Note: legacy dev-machine `btkbd.desktop` / `btkbd.png` cleanup is manual (`sudo rm -f /usr/share/APPLaunch/applications/btkbd.desktop /usr/share/APPLaunch/share/images/btkbd.png`).
4. **Metadata & Security Hygiene**:
   - Confirm `app-builder.json` `store.source_repo` is `https://github.com/DD-HIBIKI/cpzcat`, summaries are ≤80 chars, 6 screenshots are `320×170`, icon is `256×256`.
   - Confirm `.device_pass`, `**/target/`, `**/packaging/stage/`, and `*.deb` are ignored and untracked, and no personal paths or secrets appear in tracked files.
