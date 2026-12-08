# CPZ Cat — Cardputer Zero App Store Publishing Sheet

> Metadata values below mirror [`app-builder.json`](app-builder.json). Update both together when bumping versions.

## Status

| Item | Value |
|---|---|
| 上架前审阅修正 | ✅ `758213b`（12 文件，已推送） |
| 静态验证 | ✅ `cargo check/build --release` 零警告；`py_compile` 通过 |
| CLI 探测 | ✅ `cpzcat --version` 立即退出，不碰 EGL/fb0/音频 |
| 3.5 mm 耳机插拔实测 | ✅ **已通过**（真机插拔 → 2D/3D 耳机形态与 `HP` 徽章正确） |
| 蓝牙名统一 | ✅ **已通过**（`Adapter1.Alias=CPZ Cat` + GAP 0x2A00 一致，手机与 PC 均显示 `CPZ Cat`） |
| 多设备切换实测 | ✅ **已通过**（`Alt+2` 断开旧主机并重开广播 → Windows 搜索 `CPZ Cat` 配对 → `Alt+1/2` 切回） |
| Windows 连接与打字 | ✅ **已通过**（配对、连接、快打无丢键；后置 lecup 4s/5s + 22ms/18ms 分帧） |
| BLE 断联修复 | ✅ **已通过**（`hcitool lecup` min=max=12/15ms、lat=0、6s 超时；Wi-Fi 共存下无秒级重连） |
| 重新编译并打包 `.deb` | ✅ 设备上 `cargo build --release` + `make_package.py --version 1.3.1` |
| 推送 GitHub | ✅ HEAD `83040a4`（https://github.com/DD-HIBIKI/cpzcat） |
| 提交商店 | ⬜ **待提交**（见 `docs/STORE-LISTING.md` → 路线 A 网页端） |

> 所有功能 gate 已通过，可以上传商店。

## Package

| Field | Value |
|---|---|
| Package Name (`package_name`) | `cpzcat` |
| App Name (`app_name`) | `CPZ Cat` (`zh-CN`: `CPZ Cat 猫咪键盘`) |
| Binary Name (`bin_name`) | `cpzcat` (launched via `usr/share/APPLaunch/bin/cpzbtkbd`) |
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

- **蓝牙改名与 iOS 缓存**：`cpzbtkbd.py` 现已将 `LEAdvertisement1.LocalName` 与 BlueZ `Adapter1.Alias`（GAP `0x2A00` Device Name）以及 `cpzcat` HUD 初始占位名全部收敛为单一来源 `CPZ Cat`（可通过 `--name` 覆写）。但 iOS 会缓存已配对设备的旧名称（例如 `CPZ Keyboard`），升级/改名后**必须在手机蓝牙里「忽略此设备」再重新配对一次**才能看到新名。
- **多设备配对顺序**：单连接 BLE 外设在已连主机时会主动关闭 LE 广播以防串键与抢连；配对第 2 / 第 3 台主机（如 Windows PC）前必须先在 CPZ 上按 **`Alt+P`**（或空槽 `Alt+2`/`Alt+3`）断开当前主机并开启可发现广播，再在新主机上搜索 `CPZ Cat`。
- `cpzcat/scripts/pack_typing_sounds.py` 已改为读环境变量 `KUROCAT_SRC` / 命令行参数，默认不再指向作者本机路径。
