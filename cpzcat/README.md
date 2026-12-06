# cpzcat — KuroCat 2D & 3D on the Cardputer Zero's 320×170 panel

零第三方 crate 的 Rust 原生应用，直接写 `/dev/fb0`（RGB565）+ VC4/GLES2 离屏 2× 超采样（640×340）渲染，并与 `cpzbtkbd.py`（蓝牙 HID 键盘）深度联动。

| 模式 | 实现 | 说明 |
|---|---|---|
| `--mode 3d` | **1:1 移植上游 KuroCat 3D 程序化引擎**（`catEngine3d.ts` + `furShader3d.ts` + `keyboard3d.ts`） | 零外部 `.glb` 模型：一体梨形 Lathe 猫身 + GPU 顶点弯腰/转头变形、丝绒棚拍光影、解析 GLSL 曲面眼睛、动态变径 3D 爪与尾、3D 红项圈金铃铛、3D 电竞耳机、67 键 3D 机械键盘 |
| `--mode 2d` | **1:1 移植上游 KuroCat 2D 矢量引擎**（`catEngine.ts` + `catNameTag2d.ts` + `keyboardLayout.ts`） | 240Hz 弹簧脊柱、圆润贝塞尔猫耳、红项圈金铃铛、2D 电竞耳机、追键目光/打哈欠/飞机耳/睡觉、65% 倾斜机械键盘 |

## 核心特性

- **实时 2D / 3D 无缝切换**：在蓝牙键盘中按 `Alt+D` 瞬间切换 2D 与 3D 模式，自动记住上次选择（`~/.config/cpzcat.conf`）。
- **6 种猫咪花色切换**：按 `Alt+C` 在 6 套官方 KuroCat 花色间循环切换（2D 与 3D 均完整支持）：
  `KURO 黑猫` → `TABBY 橘猫` → `CALICO 三花` → `TUXEDO 奶牛` → `RAGDOLL 布偶` → `SIAMESE 暹罗`。
- **3.5mm 耳机插孔硬件自动检测**：直接读取 CPZ 硬件音频插孔开关 `ES8389-Audio Headphones`（`EV_SW / SW_HEADPHONE_INSERT`），插入 3.5mm 耳机时小猫自动弹落戴上发光 RGB 电竞耳机，拔出时自动摘下；也可按 `Alt+H` 手动预览开关。
- **机械键盘真实按键音效 + 一键静音**：内置 18 段上游 KuroCat 机械轴按键/松键录音（48 kHz 零依赖低延迟混音，优先走 PipeWire `pw-cat` 10 ms 流，自动跟随扬声器 / 3.5mm 耳机切换，无 PipeWire 时自动回退 ALSA `ES8389Audio`），支持按下/松开差异音效与空格/回车/退格大键卫星轴声；按 `Alt+M` 随时静音/取消静音并自动记住状态。
- **原生全屏防闪屏 & 硬件 evdev 快捷键**：以 `Terminal=false` 原生全屏应用接入 APPLaunch，并配合 `DesktopGuard` 暂停后台面板重绘，彻底消除顶部时间/电量/WiFi 状态栏闪烁；直接读取 `/dev/input/cardputer-zero-internal`（`tca8418c` 三层键位），`Alt+<键>` 快捷键本地精准拦截且绝不泄漏给配对主机。
- **多设备 3 通道切换（`Alt+1/2/3`、`Alt+P`）**：支持在最多 3 台已配对的手机 / 平板 / 电脑之间一键切换（持久化到 `~/.config/cpzbtkbd_hosts.json`），HUD 顶部实时显示 `[1] [2] [3]` 通道指示灯；切设备或新配对时临时屏蔽旧设备抢连，连上目标设备后自动关闭广播并恢复所有设备状态，绝不串键。
- **长按 `Esc` 3 秒退出进度条**：轻点 `Esc` 仍正常向配对主机发送 `ESC`；按住 `Esc` 超过 0.28 秒弹出 `HOLD ESC 3S/2S/1S` 红色进度条，满 3 秒安全退出回桌面（提前松开则取消并提示）。也支持 `Alt+Esc` 或 `Ctrl+\` 立刻退出。
- **3D 相机视角微转**：`Alt+Q` / `Alt+E` 左右旋转视角，`Alt+W` 回正。
- **蓝牙键盘联动（`--hud`）**：左侧原生 1× 像素 HUD 实时显示 BLE 连接状态、3 通道槽位 `[1][2][3]`、主机名、6 位配对码、键帽灯、KEY/WPM、当前 2D/3D、花色、静音/音效与耳机状态。

## 快捷键（本地拦截，不会发给配对手机/电脑）

| 快捷键 | 功能 |
|---|---|
| `Alt + 1` / `2` / `3` | 切换 **蓝牙主机通道 1 / 2 / 3**（空通道自动进入配对模式） |
| `Alt + P` | **配对新设备**（优先自动选空通道，防止覆盖已配对的通道 1） |
| `Alt + Backspace` | **清除/解绑当前通道**并重新开放配对 |
| `Alt + D` | 切换 **2D / 3D** 渲染模式 |
| `Alt + C` | 切换 **6 种猫咪花色**（`Shift + Alt + C` 逆序） |
| `Alt + M` | 切换 **按键音效静音 / 开启**（自动记住） |
| `Alt + H` | 手动切换 **电竞耳机**（插拔 3.5mm 耳机仍自动联动） |
| `Alt + Q` / `E` / `W` | 3D 视角左转 / 右转 / 回正 |
| **长按 `Esc` 3 秒**（或 `Alt + Esc` / `Ctrl + \`） | 带倒计时进度条退出 CPZ Cat 并返回桌面（短按 `Esc` 仍正常发送） |

## 构建与一键部署（Windows → CPZ）

```powershell
# 自动编译 ARM64 发布版、打包 cpzcat_1.3.0_arm64.deb、安装到 CPZ 并重启 APPLaunch
.\deploy.ps1
```

## 目录

```
src/skin.rs      6 套官方猫咪花色（2D/3D 调色板与线性色彩转换）
src/hw.rs        3.5mm 耳机插孔硬件开关监控（EVIOCGSW）+ DesktopGuard 防闪屏守护
src/audio.rs     零依赖 48 kHz 低延迟多复音机械键盘音效引擎（PipeWire pw-cat / ALSA 回退）
src/cat2d.rs     KuroCat 2D 引擎（240Hz 弹簧、6 花色、2D 电竞耳机、65% 键盘、FX）
src/cat3d.rs     KuroCat 3D 引擎（纯程序化 3D 网格 + VC4 GLES2 Fur/Eye/Solid Shader）
src/hud.rs       320×170 原生 1× 像素蓝牙键盘 HUD（BLE 状态、模式/花色/静音/耳机徽章与提示）
src/main.rs      fb0、EGL/GLES2、双引擎切换、音频联动、配置持久化、Unix datagram 协议
```

## 许可

美术与 2D/3D 动画算法移植自 KuroCat（MIT，© qianyiai 与贡献者）。
