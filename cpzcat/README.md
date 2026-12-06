# cpzcat — KuroCat on the Cardputer Zero's 320×170 panel

Rust (zero third-party crates), writing `/dev/fb0` directly + VC4/GLES2 rendering.
Two engines, mirroring how upstream KuroCat splits them:

| 模式 | 实现 | 素材 |
|---|---|---|
| `--mode 2d` | **参数化矢量猫**：椭圆/三角形/锥形笔画拼出的骨架，2× 超采样后箱式滤波下采样 | 无贴图（对应 `src/catSkins.ts` + `catEngine.ts` 的画法） |
| `--mode 3d` | **烘焙浮雕网格**（4016 tri）在透视相机里渲染，卡通光照 + 边缘光 + 地面投影 | `seats/black.webp` → `bake.py` → `body.rgba` + `body.mesh` |

> KuroCat 的 2D 经典模式是**代码画的矢量猫**（`catSkins.ts` 定义脸型/耳型/瞳孔/嘴型），
> 不是把 3D 贴图拍平——所以这里也单独实现了一套形状骨架，而不是复用 `seats/*.webp`。

## 实测（CM0 · VC4 V3D 2.1 · GLES2 · 320×170 SPI 面板）

| 项 | 值 |
|---|---|
| 帧率 | 33 fps 满帧（`--fps` 可调）；不限速 163 fps（6.1 ms/帧） |
| CPU | 163 fps 时 0.84 核 → 33 fps 时约 0.17 核 |
| 内存 | VmRSS **1.9 MB** |
| 产物 | 398 KB 静态二进制，设备上 `cargo build --release` ≈ 40 s |
| 动画 | 呼吸、打字脉冲（抬爪/挤压/加速甩尾）、2D 眨眼、3D yaw/pitch 摆动、地面投影随动 |

## 构建 / 运行（设备上）

```sh
curl -sSf https://sh.rustup.rs -o /tmp/rustup-init.sh
RUSTUP_DIST_SERVER=https://rsproxy.cn RUSTUP_UPDATE_ROOT=https://rsproxy.cn/rustup \
  sh /tmp/rustup-init.sh -y --profile minimal      # 国内镜像，约 1 分钟

cd ~/cpzcat
~/.cargo/bin/cargo build --release --offline
./target/release/cpzcat --mode 2d --dir assets --seconds 20
```

## 设备显示契约

内置屏是 SPI 的 ST7789（`/dev/fb0`，320×170 RGB565），**没有合成器**：原生 app 自己
mmap `/dev/fb0` 并 memcpy（FilmBox 的 `fb_display.hpp` 也这么做）。本程序：
EGL pbuffer（640×340，2D 超采样用）→ GLES2 → `glReadPixels` → RGB565 → fb0。

启动器 `APPLaunch` 空闲时会重画自己的时钟（约 2 KB），会闪一下；正式接入应由启动器
以 `Sysplause` 暂停自己。**不要**用 SIGSTOP 去冻它——一旦本进程被 kill，桌面会一直冻住。

## 打字联动

`cpzbtkbd.py` 每按一个键，额外往 unix 数据报 `/tmp/cpzcat.keys` 发 1 字节；
`cpzcat` 绑这个地址收包（没有就退回读 stdin）。发送失败静默忽略，宠物没开也不影响打字。

## 目录

```
bake.py          KuroCat 资产 → body.rgba / body.mesh / scene.txt
assets/          烘焙产物（约 200 KB）
src/main.rs      fb0、EGL/GLES2 FFI、3D 网格与光照、主循环
src/cat2d.rs     2D 矢量猫骨架（形状 → 三角形组）
cpzcat.desktop   启动器条目（未安装）
```

## 还没做

- 3D 模式的**独立尾巴条**：锚点在 `seats/layout.json`（`[488,0,239,236,131,395]`），
  没对准前先不画；2D 模式的尾巴是自绘的，不受影响。
- 3D 的眨眼/表情：需要 `cast-guest` 的分层脸（`coat/face/eyes/lids`）。
- 耳机/项圈：`accessories/gear.webp` 有 17 个角度，可做转头换图。
- 启动器安装（`cpzcat.desktop` 需要 sudo 放进 `/usr/share/APPLaunch/applications/`）。
- 音频（KuroCat 有 `purr.mp3` / 打字音）。

## 许可

美术来自 KuroCat（MIT，© qianyiai 与贡献者），本目录只做烘焙与重绘。
