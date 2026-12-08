# CPZ Cat · KuroCat on Cardputer Zero

**把 M5Stack Cardputer Zero 变成一只会敲键盘的 KuroCat 桌宠 —— 顺手，它还是一把真正的蓝牙键盘。**

> **非官方移植**：本项目把 [KuroCat](https://github.com/qianyiai/KuroCat) 的 2D/3D 引擎、美术与
> 机械键音搬到 Cardputer Zero 上（上游 MIT，© qianyiai 与贡献者）。KuroCat 本体是桌面程序，
> 官方站点为 kurocat.org —— 与本项目无隶属关系。

[简体中文](README.md) · [English](README.en.md)

![CPZ Cat](screenshots/hero.png)

## 它是什么

Cardputer Zero（简称 CPZ）是一台拇指大小的 Linux 掌机：Raspberry Pi CM0、四核 Cortex-A53、512 MB 内存、
一块 320×170 的 RGB565 小屏，外加蓝牙、麦克风和 3.5 mm 耳机孔。

这个项目给它装上两样东西，并且把它们缝在一起：

1. **一把 BLE HID 键盘**（HID over GATT，服务 `0x1812`）——手机 / 平板 / 电脑配对后直接打字；
2. **一只猫**——KuroCat 的 2D 矢量引擎与 3D 程序化引擎，1:1 移植到 VC4 GPU 上。

猫吃的就是你敲的键：键帽亮起、爪子抬起、WPM 攀升，困了打哈欠、插上耳机就戴上电竞耳机、
还能换花色、切设备。所有 `Alt+` 组合都在本地拦截，绝不会漏给配对的手机。

> KuroCat 桌面版跑在 PC 上（Rust + Tauri，~76 MB）。这里没有 WebView、没有模型文件：
> 2D 是参数化矢量猫，3D 是纯程序化网格 + 手写 GLSL，整个二进制 773 KB。

## 亮点

| | |
|---|---|
| **2D / 3D 双引擎** | `Alt+D` 实时切换，自动记住上次选择（`~/.config/cpzcat.conf`） |
| **6 套官方花色** | `KURO` 黑猫 / `TABBY` 橘猫 / `CALICO` 三花 / `TUXEDO` 奶牛 / `RAGDOLL` 布偶 / `SIAMESE` 暹罗，`Alt+C` 循环 |
| **3 通道多设备** | 最多 3 台已配对设备一键切换（`Alt+1/2/3`），切设备时屏蔽旧设备抢连，绝不串键 |
| **原生 HUD** | 左侧 1× 像素面板：BLE 状态、通道灯、主机名、配对码、键帽、KEY/WPM、模式/花色/静音/耳机 |
| **机械键盘音效** | 18 段上游采样，48 kHz 低延迟混音（PipeWire `pw-cat` 10 ms，回退 ALSA），`Alt+M` 静音 |
| **3.5 mm 硬件检测** | 读 `EV_SW / SW_HEADPHONE_INSERT`，插耳机猫就戴上 RGB 电竞耳机，拔出自动摘 |
| **不闪屏** | `Terminal=false` 原生全屏 + `DesktopGuard` 暂停启动器重绘，顶部状态栏不再闪 |
| **安全退出** | 长按 `Esc` 3 秒（带 `3S/2S/1S` 倒计时）回桌面；短按 `Esc` 仍正常发给主机 |
| **3D 视角** | `Alt+Q` / `Alt+E` 左右微转，`Alt+W` 回正 |

## 截图

3D 程序化引擎 —— 一体梨形猫身、GPU 顶点弯腰/转头、丝绒棚拍光照、解析式曲面眼睛、动态爪与尾、红项圈金铃铛：

![3D skins](screenshots/skins_3d.png)

2D 矢量引擎 —— 240 Hz 弹簧脊柱、贝塞尔猫耳、追键目光、打哈欠、飞机耳：

![2D skins](screenshots/skins_2d.png)

情绪与交互（耳机检测 / 打哈欠 / 生气）：

![moods](screenshots/moods_3d.png)

## 硬件与系统要求

- **M5Stack Cardputer Zero**（Raspberry Pi CM0 · 4×Cortex-A53 · 512 MB · 320×170 RGB565 · BLE · 3.5 mm）
- Debian 13 (trixie) aarch64，BlueZ ≥ 5.5x，PipeWire 或 ALSA 任一
- 运行时依赖：`python3-dbus`、`python3-gi`（系统自带）
- 构建：Rust stable（实测 1.100，设备本机 `cargo`）+ Python 3

## 安装

**一键（Windows → CPZ，推荐）**

```powershell
.\deploy.ps1
```

它会：编译 ARM64 版 `cpzcat` → 打包 `cpzcat_<ver>_arm64.deb` → 用 `sudo -S` 安装到设备 →
重启 `APPLaunch`，桌面上出现 **CPZ Cat** 图标。

**手动**

```sh
# 在设备上（源码已同步到 ~/cpzcat）
cd ~/cpzcat && cargo build --release
python3 packaging/make_package.py          # 产出 cpzcat_<ver>_arm64.deb
sudo dpkg -i cpzcat_<ver>_arm64.deb
sudo systemctl --user restart APPLaunch.service
```

安装内容（全部在 `/usr/share/APPLaunch/` 下，符合商店路径规范）：
`bin/cpzcat`（渲染器）、`lib/cpzcat/cpzbtkbd.py`（BLE 键盘）、`bin/cpzbtkbd`（启动包装）、
`applications/cpzcat.desktop` + `share/images/cpzcat.png`。

> 注：安装包不包含 `DEBIAN/postinst` 维护脚本；如开发机上曾安装过旧版 `btkbd.desktop` / `btkbd.png`，请手动删除：
> `sudo rm -f /usr/share/APPLaunch/applications/btkbd.desktop /usr/share/APPLaunch/share/images/btkbd.png`

> 版本与参数：`cpzcat --version` / `cpzcat --help` —— 只打印后退出，
> 不会初始化 GPU、framebuffer、evdev 耳机监听或音频。

## 使用

1. 桌面点 **CPZ Cat**，猫出现；
2. 手机：设置 → 蓝牙 → 选 **CPZ Cat** → 手机弹 6 位码，设备 HUD 同时显示 `PAIRING CODE`
   → 在手机上确认（程序自动接受，码只用于核对）；
3. 之后在手机上打字即可，猫会跟着动；
4. 退出：**长按 `Esc` 3 秒**（或 `Alt+Esc` / `Ctrl+\`）。

> 配对信息由 BlueZ 保存，重启不用重配。App 必须在前台——按键只给前台程序。
>
> **关于蓝牙名称**：程序启动时会把 LE 广播 `LocalName` 与 BlueZ 适配器 `Alias`（GAP `0x2A00` Device Name）
> 统一设为 **CPZ Cat**（可用 `--name` 覆写）。iOS 会缓存已配对设备的旧名字（如早期的 `CPZ Keyboard`），
> 改名后**必须在手机蓝牙设置中「忽略此设备」并重新配对一次**，名称才会刷新为 `CPZ Cat`。
>
> **多设备配对与切换顺序**：已有主机连着时，CPZ Cat 会自动停止 LE 广播（避免串键与旧主机抢连），
> 因此另一台电脑/平板此时搜不到它是正常行为。要配对第 2 / 第 3 台设备，请按以下顺序：
> 1. 在 CPZ 上按 **`Alt + P`**（或切到空槽位 **`Alt + 2`** / **`Alt + 3`**）——程序会自动断开并临时屏蔽当前主机，
>    选定空槽位（HUD 亮青灯 `PAIR..`），重新开启可发现的 LE 广播；
> 2. 在新主机（Windows PC / Mac / 平板 / 手机）的蓝牙里搜索 **`CPZ Cat`** 并配对
>    （Windows 11 若在默认模式下未显示，请到「设置 → 蓝牙和其他设备 → 设备 → 蓝牙设备发现」切到**高级**）；
> 3. 配对完成后，按 **`Alt + 1`** / **`Alt + 2`** / **`Alt + 3`** 即可在多台主机间切换。

### 快捷键（全部本地拦截，不会发给配对的主机）

| 快捷键 | 功能 |
|---|---|
| `Alt + 1/2/3` | 切换蓝牙主机通道（空通道自动进入配对） |
| `Alt + P` | 配对新设备（优先选空通道，不覆盖已有设备） |
| `Alt + Backspace` | 解绑当前通道并重新开放配对 |
| `Alt + D` | 2D / 3D 切换 |
| `Alt + C` | 切换花色（`Shift+Alt+C` 逆序） |
| `Alt + M` | 静音 / 恢复按键音（记忆状态） |
| `Alt + H` | 手动切换电竞耳机（插拔 3.5 mm 仍自动联动） |
| `Alt + Q` / `E` / `W` | 3D 视角左转 / 右转 / 回正 |
| `Alt + /` · `Shift + Alt + H` | 显示 / 隐藏屏内快捷键帮助页（左侧 HUD 区） |
| 长按 `Esc` 3 秒 · `Alt + Esc` · `Ctrl + \` | 退出回桌面 |

## 蓝牙断联排查

若连接 iPhone 等主机时出现**不定时断连、数秒内自动重连**（`/tmp/cpzbtkbd.log` 反复出现 `disconnected` → 几秒后 `connected` + `StartNotify`），通常不是配对或程序主动断开，而是以下三层叠加所致：

1. **Broadcom/Cypress 芯片 2.4 GHz Wi-Fi/BLE 共存截断**：内核 `dmesg` 可见 `Bluetooth: hci0: ACL packet for unknown connection handle ...` / `Unexpected continuation frame (len 0)`，说明同颗射频芯片在 2.4 GHz 频段上出现碰撞丢帧。
2. **初始 BLE 连接参数偏紧（主因）**：CPZ 作为 BLE **Peripheral（从设备）**、iPhone 作为 **Central（主设备）**，初始协商的连接参数偏紧（`interval 24..40` 即 30–50 ms、`conn_latency=0`、`supervision_timeout=42` 即 420 ms）。`latency=0` 要求每个连接事件都必须应答，只要主机因 Wi-Fi 调度错开一两个窗口，420 ms 内就会立刻判为断链。
3. **Wi-Fi 省电加剧同频干扰**：`brcmfmac` 默认开启 `power_save enabled`，尤其当 CPZ 的 Wi-Fi 与 BLE 同时连着同一部手机的 2.4 GHz 热点时，冲突会越来越频繁。

**代码里自动做了什么**：
- **BLE 连接参数更新请求（`hcitool lecup`）**：CPZ 作为 Peripheral 不能单方面强改参数，最终由 Central（如 iPhone / Windows）决定是否接受。程序会在链路**已配对且加密**后（已配对重连或首次配对 `StartNotify` 后 1.5 s，同一连接周期去重只发一次），于后台非阻塞向 Central 发送一次 L2CAP/LE 连接参数更新请求：`hcitool lecup --handle <H> --min 12 --max 24 --latency 0 --timeout 600`（请求 15–30 ms 低延迟间隔、零跳帧、6 秒超时，在保持 PC/手机打字跟手的同时抵御 2.4 GHz 共存丢包断联）。
  - 注：`hcitool lecup` 有时会返回 `Connection timed out(110)`，这通常只是未等到 HCI Command Complete 事件、Central 实际已接受参数；程序将其按「可能已生效」记日志且**不重复发请求**。
  - 若不希望自动发参数更新请求，可设环境变量 `CPZ_BT_TUNE=0` 关闭。
- **Wi-Fi 省电尝试关闭**：启动 `_power_on()` 时若检测到 `wlan0`，会尝试执行 `iw dev wlan0 set power_save off`；若当前非 root 权限不足，会在 `/tmp/cpzbtkbd.log` 明确提示手动命令，不影响主流程。

**你需要手动做的一次性配置与改善**：
1. **给 `hcitool` 授予能力（必做，一次性，无需让整个 App 跑 root）**：
   ```sh
   sudo setcap cap_net_admin,cap_net_raw+ep /usr/bin/hcitool
   ```
   授权后，APPLaunch 下的普通 `pi` 用户即可直接执行 `hcitool lecup`。注意：`apt upgrade` 升级 `bluez` 包后会重置文件 capability，因此程序**每次建链前都会用 `getcap` 实时检查**；若发现能力丢失，会在 `/tmp/cpzbtkbd.log` 打印上述 `setcap` 提示命令，重新执行一次即可。
2. **关闭 Wi-Fi 省电**（`iw` 需要 `sudo`）：
   ```sh
   sudo iw dev wlan0 set power_save off
   ```
3. **避开 2.4 GHz 同频共存**：让 CPZ 改连 **5 GHz Wi-Fi**，或者纯当蓝牙键盘使用时暂时关闭 Wi-Fi，避免 Wi-Fi 与 BLE 同时连着同一部手机的 2.4 GHz 热点。

## 它是怎么工作的

```
/dev/input/cardputer-zero-internal   (evdev, tca8418c 三层键位)
        │
        ├──► cpzbtkbd.py ── HID over GATT 通知 ──► 手机 / 平板 / PC
        │        │
        │        └── unix datagram (/tmp/cpzcat.keys + 状态) ──► cpzcat
        │
        └──► cpzcat (Rust) ── EGL/GLES2 离屏 640×340（2× 超采样）
                                  │
                                  └── RGB565 ──► /dev/fb0 ──► 320×170 面板
```

两个关键事实：

- **CPZ 的面板没有合成器。** 原生应用自己 `mmap("/dev/fb0")`，把它当作 RGB565 帧缓冲直接写
  （FilmBox 也是这个契约）。所以这里不开窗口，而是离屏渲染 → `glReadPixels` → RGB565 → memcpy。
- **按键只有一份。** `cpzbtkbd.py` 从 evdev 拿到物理按键，`Alt+` 组合在本地消费掉，
  剩下的既发 HID 报告给主机，也顺手写一条 datagram 给猫。

## 性能（CM0 实测）

| 项 | 数值 |
|---|---|
| 帧率 | 33 fps 上限（`--fps` 可调），320×170 面板约 50 Hz |
| 渲染 | 640×340 离屏 + 2× 箱式滤波下采样（抗锯齿），VC4 GLES2 |
| 常驻内存 | `VmRSS ≈ 28 MB` |
| 二进制 | 773 KB（静态链接 `libEGL` / `libGLESv2`，零第三方 crate） |
| 启动 | 设备本机 `cargo build --release` ≈ 1 分钟 |

## 目录

```
cpzbtkbd.py              BLE HID (HOGP) 键盘 + 3 通道 + 快捷键拦截（Python / BlueZ D-Bus）
cpzcat/src/main.rs       fb0、EGL/GLES2、双引擎切换、音频联动、配置持久化
cpzcat/src/cat2d.rs      2D 引擎（弹簧脊柱、贝塞尔耳、目光、FX）
cpzcat/src/cat3d.rs      3D 引擎（程序化网格、Fur/Eye/Solid shader）
cpzcat/src/skin.rs       6 套花色（2D/3D 调色板、线性色彩转换）
cpzcat/src/hud.rs        320×170 像素 HUD
cpzcat/src/audio.rs      48 kHz 多复音键音（PipeWire / ALSA）
cpzcat/src/hw.rs         3.5 mm 检测（EVIOCGSW）+ DesktopGuard
packaging/               .deb 打包脚本与 256×256 图标
deploy.ps1               Windows 一键编译 + 打包 + 部署
screenshots/             README 用的实机渲染图（`--demo-snapshots` 生成）
proto/                   早期的可行性探针与草图（保留作证据，不参与构建）
docs/ble-hid-notes.md    BLE HID 层的实现要点与踩坑记录
docs/STORE-LISTING.md   M5 商店上架文案（中英）与提交清单
app-builder.json         M5 商店机器可读清单（标题/简介/分类/权限/截图）
```

## 已知限制

- 最多 3 台已配对设备；切换是断旧连新，不是同时发送
- 无长按连发，也没有 `Shift+方向键` 这类组合
- 不发送中文——在手机上用系统输入法
- 猫的 2D/3D 是上游算法的移植，不是逐像素复刻；面板只有 320×170，细节有限
- 音效需要 PipeWire 或 ALSA 之一；两者都没有时静音运行
- 必须由 APPLaunch 启动（`Terminal=false`），否则拿不到前台键盘焦点

## 安全提示

`deploy.ps1` / `install.sh` 需要设备 sudo 密码，会从仓库根目录的 `.device_pass` 读取。
该文件**已被 `.gitignore` 忽略，且从未进入 git 历史**——正常 `git clone/push` 不会带走它。
如果你用「压缩包整目录上传」而不是 `git push`，请先确认包里没有 `.device_pass`。

## 致谢与许可

- **KuroCat**（[qianyiai/KuroCat](https://github.com/qianyiai/KuroCat)，MIT）——2D/3D 引擎算法、
  美术、机械键盘音效均移植自上游，版权归 © qianyiai 及贡献者所有。
- 本项目代码以 **MIT** 发布，详见 `LICENSE` 与 `THIRD-PARTY-NOTICES.md`。
