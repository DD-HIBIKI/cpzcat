# CPZ Cat — Cardputer Zero App Store Publishing Sheet

> Metadata values below mirror [`app-builder.json`](app-builder.json). Update both together when bumping versions.

## Status

| Item | Value |
|---|---|
| 上架前审阅修正 | ✅ 已提交 `758213b`（12 文件 +246/−44，**未 push**） |
| 静态验证 | ✅ 设备 `cargo check --release` / `cargo build --release` 零警告；`py_compile` 通过 |
| CLI 探测 | ✅ `cpzcat --version` → `cpzcat 1.3.1` 立即退出，不碰 EGL/fb0/音频 |
| 多设备切换实测 | ⬜ **未测**（`Alt+1/2/3` / `Alt+P` / `Alt+Backspace`） |
| 3.5 mm 耳机插拔实测 | ⬜ **未测**（`EV_SW` / `SW_HEADPHONE_INSERT`） |
| 重新编译并打包 `.deb` | ⬜ 待前两项通过后在设备上做 |
| 推送 GitHub / 提交商店 | ⬜ 待所有 gate 通过 |

> ⚠️ 现阶段**不要上传**：商店文案与 `.deb` Description 已把「3 主机切换」「耳机自动戴耳机」
> 写成既成功能。两项实测通过后即可提交；若任一不通过，先改这两处文案再上架。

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

## Known loose ends

- `cpzcat/src/hud.rs` 与 `cpzcat/src/main.rs` 里 HUD 主机的初始占位字符串仍是 `CPZ Keyboard`
  （真机连上后会立即被真实设备名覆盖，仅断连时短暂可见）。属代码文案，未在本次文档提交中修改。
- `bt-keyboard/cpzcat/scripts/pack_typing_sounds.py` 已改为读环境变量/参数，默认不再指向作者本机路径。
