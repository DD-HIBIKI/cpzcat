# CPZ Cat Release Checklist (`v1.3.1`)

发布前必须逐项确认的门禁清单（Release Gates）。涉及硬件交互的条目必须在真实 M5Stack Cardputer Zero 设备上实测通过后再对外提交商店包。

---

## 1. 硬件功能实测门禁（Blocking Gates）

- [x] **多设备切换实测** ✅ 手机断开 → `Alt+2` 进配对 → Windows 搜到并连接 → `Alt+1` 切回手机
  - 先在旧手机上「忽略设备」后重配一次，确认配对时与重启 App 后设备名始终为 `CPZ Cat`（不再翻回 `CPZ Keyboard`）。
  - 在已连第 1 台设备（槽位 `[1]`）的状态下按 **`Alt+P`**（或空槽 **`Alt+2`**），确认旧主机立刻断开、HUD 亮青灯 `PAIR..`，再在 Windows PC（或第 2 台主机）蓝牙里搜索并配对 **`CPZ Cat`**（Windows 11 若默认发现未显示，请将蓝牙设备发现设为「高级」）。
  - 验证 `Alt+1` / `Alt+2` / `Alt+3` 通道切换：切走时旧设备立即断开且不会抢连，按键绝不串发到非目标主机；连上新目标并收到 `StartNotify` 后 HUD 显示绿灯 `BLE OK` 与对应槽位号。
  - 验证 `Alt+Backspace` 解绑当前通道；退出 CPZ Cat 后用 `bluetoothctl info <MAC>` 确认所有已配对设备均为 `Blocked: no`，无残留屏蔽状态。
- [x] **耳机插拔实测**（已于真机验证通过）
  - 运行中实际插入 / 拔出 3.5 mm 耳机，确认硬件开关 `ES8389-Audio Headphones`（`EV_SW / SW_HEADPHONE_INSERT`）实时触发：2D 与 3D 模式下猫咪自动戴上 / 摘下 RGB 电竞耳机，HUD `HP` 徽章与 `HP: JACK IN` / `HP: JACK OUT` 提示同步更新。
  - 确认机械按键音（PipeWire `pw-cat` / ALSA）随 3.5 mm 插拔自动在扬声器与耳机间切换，无卡顿或无声；验证 `Alt+M` 静音与恢复状态持久化。

## 2. 打包与运行安全门禁

- [x] **设备上重新编译并打包 `.deb`** ✅ `cpzcat 1.3.1`，378 KB，无 `postinst`
  - 在 CPZ 上 `cargo build --release` 零警告通过，并用 `packaging/make_package.py --version 1.3.1` 生成新的 `cpzcat_1.3.1_arm64.deb`。
  - 检查 `dpkg-deb -I cpzcat_1.3.1_arm64.deb`：`Version: 1.3.1`，`Depends` 不含 `libx11-6` 且包含 `alsa-utils, pipewire-bin`，且无 `DEBIAN/postinst` 等 maintainer script（`dpkg-deb --control` 仅含 `control`）。
- [x] **CLI 快速探测不碰硬件** ✅ `--version` / `--help` 均立即退出
  - 运行 `cpzcat --version` 与 `cpzcat --help`，确认直接打印并退出码为 `0`，不初始化 EGL、不打开 `/dev/fb0`、不挂起桌面面板、不启动音频流。
- [x] **异常退出恢复检查** ✅ panic hook 调用 `resume_all_held()`
  - 确认 `panic = "abort"` 下已注册 panic hook 调用 `hw::resume_all_held()`，不会把 `wf-panel-pi` / `pcmanfm --desktop` / `M5CardputerZero-APPLaunch` 留在 `SIGSTOP` 状态。
- [x] **常规功能与无闪屏回归** ✅ 长按 Esc 3 秒可退出；短按 Esc 正常发送
  - 从 APPLaunch 打开 `CPZ Cat`（`Terminal=false`），观察 ≥1 分钟确认无顶部时间/电量/WiFi 状态栏闪烁。
  - 验证短按 `Esc` 正常发送给配对主机，长按 `Esc` 3 秒显示 `HOLD ESC 3S/2S/1S` 进度条并安全退出。
  - 验证默认 BLE 广播名为 `CPZ Cat`（且 `--name` 覆写仍有效）。

## 3. 商店元数据与安全合规门禁

- [x] `app-builder.json` 中 `store.source_repo` 为 `https://github.com/DD-HIBIKI/cpzcat`，`version` 与 `Cargo.toml` / `.deb` 均为 `1.3.1`。
- [x] `.device_pass` 未被 git 跟踪且不在提交历史中；仓库内无个人绝对路径、局域网 IP 或明文密钥。
- [x] 6 张 `320×170` 截图与 `256×256` 图标完整，且与 `PUBLISH.md` / `docs/STORE-LISTING.md` / `app-builder.json` 一致。
- [x] 若开发机上曾安装过旧版独立蓝牙键盘入口，已手动清理 `/usr/share/APPLaunch/applications/btkbd.desktop` 与 `/usr/share/APPLaunch/share/images/btkbd.png`。

---

## 实测结论（2026-12-07/08）

| 项目 | 结果 |
|---|---|
| iPhone 配对 / 打字 / 重连 | ✅ |
| 广播名（手机 & PC） | ✅ `CPZ Cat`（`Adapter1.Alias` 与 GAP `0x2A00` 同源） |
| Windows 配对 / 连接 / 快打 | ✅ 连续 10 键无丢键 |
| 多设备 `Alt+1/2/3` | ✅ 切换后旧主机断开，新主机可连 |
| 3.5 mm 耳机插拔 | ✅ 耳机形态与 `HP` 徽章正确 |
| 快捷键帮助页 `Alt+/` | ✅ 320×170 显示正常，无遮挡无残影 |
| BLE 断联 | ✅ 修复（`hcitool lecup` min=max=12/lat=0/6s，避开 Windows 45ms 覆盖） |
| 长按 Esc 3 秒退出 | ✅ |
| 无闪屏 | ✅ |
