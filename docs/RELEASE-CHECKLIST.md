# CPZ Cat Release Checklist (`v1.3.1`)

发布前必须逐项确认的门禁清单（Release Gates）。涉及硬件交互的条目必须在真实 M5Stack Cardputer Zero 设备上实测通过后再对外提交商店包。

---

## 1. 硬件功能实测门禁（Blocking Gates）

- [ ] **多设备切换实测**
  - 在真实 CPZ 上配对至少 2 台不同主机（如手机 + 电脑/平板）到槽位 `[1]` / `[2]`（或 `[3]`）。
  - 验证 `Alt+1` / `Alt+2` / `Alt+3` 通道切换：切走时旧设备立即断开且不会抢连，按键绝不串发到非目标主机；连上新目标并收到 `StartNotify` 后 HUD 显示绿灯 `BLE OK` 与对应槽位号。
  - 验证 `Alt+P` 配对新设备（优先自动选中空槽位，不覆盖已有通道）与 `Alt+Backspace` 解绑当前通道。
  - 退出 CPZ Cat 后用 `bluetoothctl info <MAC>` 确认所有已配对设备均为 `Blocked: no`，无残留屏蔽状态。
- [ ] **耳机插拔实测**
  - 运行中实际插入 / 拔出 3.5 mm 耳机，确认硬件开关 `ES8389-Audio Headphones`（`EV_SW / SW_HEADPHONE_INSERT`）实时触发：2D 与 3D 模式下猫咪自动戴上 / 摘下 RGB 电竞耳机，HUD `HP` 徽章与 `HP: JACK IN` / `HP: JACK OUT` 提示同步更新。
  - 确认机械按键音（PipeWire `pw-cat` / ALSA）随 3.5 mm 插拔自动在扬声器与耳机间切换，无卡顿或无声；验证 `Alt+M` 静音与恢复状态持久化。

## 2. 打包与运行安全门禁

- [ ] **设备上重新编译并打包 `.deb`**
  - 在 CPZ 上 `cargo build --release` 零警告通过，并用 `packaging/make_package.py --version 1.3.1` 生成新的 `cpzcat_1.3.1_arm64.deb`。
  - 检查 `dpkg-deb -I cpzcat_1.3.1_arm64.deb`：`Version: 1.3.1`，`Depends` 不含 `libx11-6` 且包含 `alsa-utils, pipewire-bin`，且无 `DEBIAN/postinst` 等 maintainer script（`dpkg-deb --control` 仅含 `control`）。
- [ ] **CLI 快速探测不碰硬件**
  - 运行 `cpzcat --version` 与 `cpzcat --help`，确认直接打印并退出码为 `0`，不初始化 EGL、不打开 `/dev/fb0`、不挂起桌面面板、不启动音频流。
- [ ] **异常退出恢复检查**
  - 确认 `panic = "abort"` 下已注册 panic hook 调用 `hw::resume_all_held()`，不会把 `wf-panel-pi` / `pcmanfm --desktop` / `M5CardputerZero-APPLaunch` 留在 `SIGSTOP` 状态。
- [ ] **常规功能与无闪屏回归**
  - 从 APPLaunch 打开 `CPZ Cat`（`Terminal=false`），观察 ≥1 分钟确认无顶部时间/电量/WiFi 状态栏闪烁。
  - 验证短按 `Esc` 正常发送给配对主机，长按 `Esc` 3 秒显示 `HOLD ESC 3S/2S/1S` 进度条并安全退出。
  - 验证默认 BLE 广播名为 `CPZ Cat`（且 `--name` 覆写仍有效）。

## 3. 商店元数据与安全合规门禁

- [ ] `app-builder.json` 中 `store.source_repo` 为 `https://github.com/DD-HIBIKI/cpzcat`，`version` 与 `Cargo.toml` / `.deb` 均为 `1.3.1`。
- [ ] `.device_pass` 未被 git 跟踪且不在提交历史中；仓库内无个人绝对路径、局域网 IP 或明文密钥。
- [ ] 6 张 `320×170` 截图与 `256×256` 图标完整，且与 `PUBLISH.md` / `docs/STORE-LISTING.md` / `app-builder.json` 一致。
- [ ] 若开发机上曾安装过旧版独立蓝牙键盘入口，已手动清理 `/usr/share/APPLaunch/applications/btkbd.desktop` 与 `/usr/share/APPLaunch/share/images/btkbd.png`。
