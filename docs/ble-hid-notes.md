# BLE HID (HOGP) 键盘层 —— 实现要点与踩坑记录

`cpzbtkbd.py` 用纯用户态 BlueZ D-Bus 实现 HID over GATT（服务 `0x1812`），
不需要内核模块、不需要 `uinput`、不需要经典蓝牙 HID。

## 实现要点

- 输入来自 evdev（`/dev/input/cardputer-zero-internal`，`tca8418c` 三层键位），
  不是终端 stdin；`Alt+` 组合在本地消费掉，其余照常发 HID
- Report Map：标准 6 键 + 修饰键，Report ID = 1，8 字节（modifiers, 0, key1..key6）
- 每个字符发「按下 + 10 ms 抬起」两帧（无长按重复）
- 特性：`2A4A` HID Info、`2A4B` Report Map、`2A4C` Control Point、`2A4D` Report(in/out)、
  `2A4E` Protocol Mode、`2A22/2A32` Boot Report；全部带 `encrypt-*` 权限
- 广播：`LocalName=CPZ Keyboard`、`Appearance=0x03C1`、`ServiceUUIDs=[0x1812]`
- 多主机：最多 3 个通道槽位（`~/.config/cpzbtkbd_hosts.json`），切槽时先断开旧连接再连新目标
- 日志：`/tmp/cpzbtkbd.log`（连接 / 订阅 / 每次按键），排障先看它

## 踩过的坑（改代码前先读）

1. 🔴 **`dbus-python` 没有 `PropertiesChanged`** —— HOGP 通知靠「改 Value + 发信号」，
   必须自己声明 `@dbus.service.signal("org.freedesktop.DBus.Properties", signature="sa{sv}as")`。
   不声明 → `StartNotify` 抛 `AttributeError` → iOS 订阅后立刻退订 → 配对成功但打不了字。
2. 🔴 **iOS 拒绝 Just Works**：agent 必须 `DisplayYesNo` + `RequestConfirmation` 自动接受，
   `NoInputNoOutput` 直接 0x05 Authentication Failure。
3. **`Discoverable=True` 是经典蓝牙开关**，与 LE 广播无关；开着的话 iPhone 会先配成
   `HIBIKI` 音频设备。程序里固定 `False`，`DiscoverableTimeout`/`PairableTimeout` 设 0。
4. **GATT 描述符必须带 `Flags` 属性**，否则 BlueZ 报 `No valid service object found`
   （内部是 `desc_create → Failed to parse characteristic properties`）。
5. **单实例**（flock `/tmp/cpzbtkbd.lock`）：两个实例 = 两套同 UUID 的 HID 服务，
   iOS 订阅到旧句柄 → 收不到按键。
6. BlueZ 句柄单调递增不复用：**App 重启后 iOS 可能还用旧缓存句柄**，重连一次手机蓝牙即可。

## 渲染侧的两个约束

- **面板没有合成器**：原生应用自己 `mmap("/dev/fb0")`（RGB565，320×170）。窗口/合成器那条路
  （X11 / Wayland / `grim`）只能截到跑在 1920×1080 NOOP 输出上的 `labwc` 虚拟桌面，**不是**设备屏幕。
- **启动器会重绘**：`APPLaunch` 空闲时会画自己的时钟/状态栏，约 2 KB 一次，会闪。所以用
  `Terminal=false` 全屏 + `DesktopGuard` 暂停启动器重绘，而不是用 SIGSTOP 冻它——
  一旦本进程被 kill，SIGSTOP 会让桌面永久冻住。

## 已知限制

- 3 个通道，切换是断旧连新，不是同时广播给所有主机
- 无长按连发；无 `Shift+方向键` 这类组合
- 不发中文：手机端用自己的输入法
- App 必须在前台（启动器只把按键给前台程序）
