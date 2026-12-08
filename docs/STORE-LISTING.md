# M5Stack Cardputer Zero 商店上架文案与发布流程 / Store Listing & Publishing Guide

> 机器可读元数据以 [`app-builder.json`](../app-builder.json) 为准；本文档是人工审阅用的文案、
> 更新日志与上架核对清单（对应 **CPZ Cat v1.3.1**）。

---

## 一、商店文案（中文 / `zh-CN`）

**应用名称**：`CPZ Cat 猫咪键盘`

**一句话简介**（约 40 字，≤80 字符限制）：

> 会跟着你敲键盘的 KuroCat 桌宠 + 蓝牙键盘：6 花色、机械键音、3 台设备切换

**详细介绍**：

> CPZ Cat 一次给你的 M5Stack Cardputer Zero 两样东西：一把能直接给手机、平板、电脑打字的
> BLE HID 蓝牙键盘，和一只会跟着你敲键盘的 KuroCat 桌宠。
>
> 核心特性：
> • **2D / 3D 双引擎，1:1 移植 KuroCat**：2D 是参数化矢量猫（240 Hz 弹簧脊柱、贝塞尔猫耳、
> 追键目光、打哈欠、飞机耳），3D 是纯程序化网格（GPU 顶点弯腰转头、丝绒棚拍光照、解析式曲面
> 眼睛、动态爪与尾、红项圈金铃铛）。Alt+D 实时切换并记住选择。
> • **6 套官方花色**：KURO 黑猫 / TABBY 橘猫 / CALICO 三花 / TUXEDO 奶牛 / RAGDOLL 布偶 /
> SIAMESE 暹罗，2D 与 3D 各有独立调色，Alt+C 循环切换。
> • **3 个蓝牙主机通道**：手机、平板、电脑一键切换（Alt+1/2/3）；切换时先静音旧设备，按键绝不
> 串台；Alt+P 配对新设备，Alt+Backspace 解绑当前通道。
> • **原生 1× 像素 HUD**：BLE 状态、通道灯、主机名、配对码、键帽、KEY/WPM、模式、花色、
> 静音与耳机徽章，一眼看清当前状态。
> • **机械键音**：18 段上游采样，48 kHz 低延迟混音（PipeWire 约 10 ms，自动回退 ALSA），
> 空格/回车/退格有大键卫星轴声；Alt+M 静音并记住。
> • **3.5 mm 耳机孔硬件检测**：插上耳机，猫自动戴上 RGB 电竞耳机；拔出自动摘掉。
> • **不闪屏**：以原生全屏应用（`Terminal=false`）运行，`DesktopGuard` 暂停启动器重绘，
> 顶部时间/电量状态栏不再闪。
> • **安全退出**：长按 Esc 3 秒（`3S/2S/1S` 倒计时）回桌面；短按 Esc 仍正常发送给主机；
> 也支持 Alt+Esc / Ctrl+\。
> • **快捷键本地拦截**：所有 `Alt+` 组合在设备上消费掉，绝不会发给配对的手机或电脑。
>
> 全部 320×170 商店截图均由应用自带引擎直接渲染。2D/3D 引擎、美术与机械键音移植自
> KuroCat（MIT，© qianyiai 与贡献者）；本应用是非官方移植，同样以 MIT 开源。

**v1.3.1 更新说明（中文）**：

> • 首个公开版本：KuroCat 2D 矢量引擎 + 3D 程序化引擎双引擎，Alt+D 实时切换
> • 6 套官方花色（2D / 3D 完整支持），Alt+C 循环、Shift+Alt+C 逆序
> • 3 通道蓝牙多设备切换（Alt+1/2/3 / Alt+P / Alt+Backspace）与原生像素 HUD
> • 18 段机械键音（PipeWire / ALSA 自适应）、3.5 mm 耳机自动检测与 RGB 电竞耳机
> • `DesktopGuard` 防状态栏闪烁、长按 Esc 3 秒安全退出
> • 提供 `.deb` 安装包与 Windows 一键部署脚本（`deploy.ps1`）

**分类**：`Utility`、`Entertainment`
**权限**：相机 ✗、麦克风 ✗、IMU ✗、网络 ✗、其它硬件 ✗、后台服务 ✗、外接显示 ✗
（仅使用设备自带的 BLE、音频输出与键盘设备，无额外硬件声明）
**分享码**：`CPZC`（占位，提交前请与 M5 确认是否可用）

---

## 二、Store Listing (English / Default)

**Title**: `CPZ Cat`

**Summary** (72 chars, ≤80 char limit):

> Desk cat that types with you + BLE keyboard: 6 coats, key sounds, 3 hosts

**Description**:

> CPZ Cat turns your M5Stack Cardputer Zero into two things at once: a real BLE HID keyboard for
> your phone, tablet or PC, and a KuroCat desk cat that types along with you.
>
> Pair a phone over Bluetooth (HID over GATT, service 0x1812) and type on the Cardputer's own keys:
> the cat lights up the key you pressed, lifts a paw, tracks your WPM and reacts when you stop.
>
> Key features:
> - **2D and 3D engines ported 1:1 from KuroCat**: a parametric vector cat with a 240 Hz spring
> spine, bezier ears and a gaze that follows your keys, plus a procedural 3D cat with GPU vertex
> bending and head turns, velvet studio lighting, analytic surface eyes, dynamic paws and tail, and
> a red collar with a golden bell. Switch live with Alt+D; the choice is remembered.
> - **Six official coats** (KURO, TABBY, CALICO, TUXEDO, RAGDOLL, SIAMESE) with separate 2D and 3D
> palettes, cycled with Alt+C (Shift+Alt+C goes backwards).
> - **Three Bluetooth host slots** (Alt+1/2/3): switch between phone, tablet and PC; the previous
> host is muted while switching so keystrokes never cross over. Alt+P pairs a new device,
> Alt+Backspace unbinds the current slot.
> - **Native 1x pixel HUD**: BLE state, slot lamps, host name, pairing code, keycap, KEY/WPM, mode,
> coat, mute and headphone badges.
> - **Mechanical key sounds**: 18 samples, 48 kHz low-latency mix through PipeWire (~10 ms) with an
> ALSA fallback, including space/enter/backspace stabiliser sounds; Alt+M mutes and is remembered.
> - **3.5 mm jack detection**: plug in headphones and the cat puts on RGB gaming headphones; unplug
> and they come off.
> - **No status-bar flicker**: runs as a native fullscreen app (`Terminal=false`) with DesktopGuard
> pausing launcher repaints.
> - **Safe exit**: hold Esc for 3 seconds (with a 3S/2S/1S countdown), or Alt+Esc / Ctrl+\; a short
> Esc tap still reaches the host.
> - **Local shortcut interception**: every Alt+ chord is consumed on the device and never sent to
> the paired phone or computer.
>
> All 320x170 store screenshots are rendered directly by the app's own engines. The 2D/3D engines,
> artwork and key sounds are ported from KuroCat (MIT, (c) qianyiai and contributors); this is an
> unofficial port, MIT licensed as well.

**v1.3.1 Release Notes (English)**:

> - First public release: KuroCat 2D vector engine + 3D procedural engine, switched live with Alt+D
> - Six official coats with complete 2D and 3D support (Alt+C / Shift+Alt+C)
> - Three-host Bluetooth switching (Alt+1/2/3 / Alt+P / Alt+Backspace) with a native pixel HUD
> - 18 mechanical key samples (PipeWire / ALSA auto-fallback), 3.5 mm jack detection and RGB headset
> - DesktopGuard anti-flicker and hold-Esc-for-3s safe exit
> - Ships as a `.deb` with a one-command Windows deploy script (`deploy.ps1`)

**Categories**: `Utility`, `Entertainment`
**Permissions**: `camera: false`, `microphone: false`, `imu: false`, `network: false`,
`additional_hardware: false`, `background_service: false`, `external_display: false`
**Share Code**: `CPZC` (placeholder — confirm with M5 before submitting)

---

## 三、商店截图清单（6 张标准 `320×170` PNG + 256×256 图标）

| 文件 | 尺寸 | 展示内容 |
|---|---|---|
| `screenshots/store/01-3d-idle-hud.png` | `320×170` | 3D 黑猫静坐 + HUD（BLE 已连 iPhone、通道 `[1]`、KEY/WPM） |
| `screenshots/store/02-3d-typing.png` | `320×170` | 3D 打字态：按下 W 键帽发光、双爪落键、WPM 74、`CAT: TYPING` |
| `screenshots/store/03-3d-headset.png` | `320×170` | 3.5 mm 插入检测：猫戴上 RGB 电竞耳机 + `HP PLUGGED` 徽章 |
| `screenshots/store/04-2d-kuro-headset.png` | `320×170` | 2D 矢量引擎 + 65% 机械键盘 + 2D 电竞耳机 |
| `screenshots/store/05-2d-calico.png` | `320×170` | 2D 三花花色（`CALICO`）打字态，展示花色切换 |
| `screenshots/store/06-3d-yawn.png` | `320×170` | 3D 打哈欠情绪（`CAT: YAWN`），展示行为动画 |
| `packaging/icon-256.png` | `256×256` | 商店图标：黑猫 + 红项圈金铃铛 + 键盘 + 蓝牙符号 |

> 另附 `screenshots/store/07-3d-grumpy.png`（`320×170`）供 GitHub README 展示生气情绪，
> 不计入 `app-builder.json` 的 6 图上限。

生成方式（不占用设备屏幕，离屏渲染直接写 PPM）：

```sh
# 在设备上
/usr/share/APPLaunch/bin/cpzcat --demo-snapshots /tmp/shots   # 21 帧 2D/3D 展示图
# 转成商店图：320x170 PNG，按上表重命名
```

---

## 四、上架提交步骤

### 路线 A — 网页端（<https://dev.cardputer.cc>，推荐）

1. GitHub 账号登录 <https://dev.cardputer.cc>，进入「上传 / 管理」。
2. 拖入 ARM64 安装包 **`cpzcat_1.3.1_arm64.deb`**，页面自动解析包名 `cpzcat` 与版本 `1.3.1`。
3. 选择本目录的 **`app-builder.json`**，自动填充中英文标题、简介、详情、分类、权限与分享码。
4. 上传 `screenshots/store/01~06*.png`（6 张 `320×170`）与 **`packaging/icon-256.png`**（`256×256`）。
5. 核对权限（全 `false`）后提交，生成 metadata PR 并自动把 `.deb` 传到 Release。

### 路线 B — 命令行 `czdev`

```bash
# 1. 在设备上编译并打包（或直接在 Windows 跑 deploy.ps1，产物会拉回仓库根目录）
cd ~/cpzcat && cargo build --release
python3 packaging/make_package.py --version 1.3.1
# -> ./cpzcat_1.3.1_arm64.deb

# 2. 用 CardputerZero-AppBuilder 发布
cd CardputerZero-AppBuilder
./czdev publish --deb /path/to/cpzcat_1.3.1_arm64.deb
```

> `package_name` / `version` 必须与 `.deb` 内的 `control` 一致（当前 `cpzcat` / `1.3.1`）。
>
> 为满足商店门户对 maintainer script 的检查要求，`.deb` 不再包含 `DEBIAN/postinst`；如开发机上仍残留旧版 `btkbd.desktop` / `btkbd.png`，需手动删除：
> `sudo rm -f /usr/share/APPLaunch/applications/btkbd.desktop /usr/share/APPLaunch/share/images/btkbd.png`

---

## 五、发布前合规自检清单

```bash
# 0) 凭据检查（最重要）：.device_pass 绝不能出现在仓库或提交历史里
git ls-files --error-unmatch .device_pass 2>/dev/null && echo "!! TRACKED - STOP" || echo "ok: untracked"
git log --all --oneline -- .device_pass              # 期望：无输出
git grep -n -I -E 'device_pass=|PASSWORD=|SUDO_PASS=.{6,}' -- . ':!*.md' || echo "ok: no inline secrets"

# 1) 隐私检查：文档/配置里不得出现个人局域网 IP、本机路径或私钥
git grep -n -E '192\.168\.|/home/pi/|C:\\\\|BEGIN .*PRIVATE|ghp_' -- '*.json' '*.md'

# 2) 归属检查：商店文案必须保留 KuroCat (MIT) 归属，并写明“非官方移植 / unofficial port”
git grep -n -i 'kurocat' -- app-builder.json docs/STORE-LISTING.md | wc -l   # 期望 >= 4
git grep -n -i 'unofficial\|非官方' -- app-builder.json docs/STORE-LISTING.md | wc -l  # 期望 >= 2

# 3) 清单一致性：summary 长度、截图尺寸、图标尺寸、版本号
python3 - <<'PY'
import json
from PIL import Image
cfg = json.load(open('app-builder.json'))
st = cfg['store']
print('version        :', cfg['version'])
print('summary len    :', len(st['summary']))
print('zh summary len :', len(st['locales']['zh-CN']['summary']))
for p in st['screenshots']:
    print('shot           :', p, Image.open(p).size)
print('icon           :', st['icon'], Image.open(st['icon']).size)
PY
```

期望结果：`.device_pass` 未跟踪且历史无记录；中英文 summary 均 ≤80；6 张截图全部 `320×170`；
图标 `256×256`；`version` 与 `.deb` 一致。
