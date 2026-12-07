# BLE HID (HOGP) 键盘层 —— 实现要点与踩坑记录

`cpzbtkbd.py` 用纯用户态 BlueZ D-Bus 实现 HID over GATT（服务 `0x1812`），
不需要内核模块、不需要 `uinput`、不需要经典蓝牙 HID。

## 实现要点

- 输入来自 evdev（`/dev/input/cardputer-zero-internal`，`tca8418c` 三层键位），
  不是终端 stdin；`Alt+` 组合在本地消费掉，其余照常发 HID
- Report Map：标准 6 键 + 修饰键，Report ID = 1，8 字节（modifiers, 0, key1..key6）
- 每个字符发「按下 + 22 ms 保持 + 抬起 + 18 ms 间隔」两帧（无长按重复），避开 15 ms BLE 连接间隔内的同帧碰撞与 Windows `BthLEHid` 丢键
- 特性：`2A4A` HID Info、`2A4B` Report Map、`2A4C` Control Point、`2A4D` Report(in/out)、
  `2A4E` Protocol Mode、`2A22/2A32` Boot Report；全部带 `encrypt-*` 权限
- 广播：`LocalName=CPZ Cat`、`Appearance=0x03C1`、`ServiceUUIDs=[0x1812]`、`Discoverable=True`（仅 LE 标志，不影响经典蓝牙 `Adapter1.Discoverable=False`）；同时在 `_power_on()` 同步设置 `Adapter1.Alias=CPZ Cat`（GAP `0x2A00` Device Name）
- 多主机：最多 3 个通道槽位（`~/.config/cpzbtkbd_hosts.json`）；主机连上并 `StartNotify` 后停广播防串键，按 `Alt+P` / 空槽 `Alt+2/3` 先断旧再开广播配对新主机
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
6. **固定 GATT 服务句柄 `Handle = 0x0500`（防止句柄漂移导致 `WAIT..`）**：BlueZ 默认每次
   `UnregisterApplication` + `RegisterApplication` 都单调递增句柄（`0x001d → 0x0047 → ... → 0x02d2`）绝不复用，
   会导致 Windows 每次重启 App 都在设备管理器里残留幽灵 `BTHLEDEVICE\...&XXXX` 并在 `Service Changed` 重枚举时撞上 ATT 崩溃卡死在 `WAIT..`，也会让 iOS 因旧缓存句柄不再订阅 `StartNotify`。现已在 `GattService1` 固定
   `HID_SERVICE_HANDLE = 0x0500`（旧版 BlueZ 若不支持则自动回退），连续重启 3 次实测所有特征句柄恒定 `0x0500..0x0514`，Windows 仅保持单个 `...&0500` 实例且秒级自动回连并触发 `StartNotify`。
7. **GAP `0x2A00` Device Name 与 `LocalName` 必须同源**：扫描时手机看的是 `LEAdvertisement1.LocalName`，
   但配对连接后 iOS 会读取 BlueZ `Adapter1.Alias` 提供的 GAP `0x2A00` 名称；若适配器此前被设过旧 Alias
   （如 `CPZ Keyboard`），重启 App 后手机名就会翻回旧名。`_power_on()` 现已把 `Adapter1.Alias` 同步为
   `self.name`（默认 `CPZ Cat`）；iOS 端还需「忽略此设备」后重配一次才能清掉本地缓存。
8. **Windows 10/11 发现与建链要求 `LE General Discoverable`（`0x02`）+ 快速广播间隔（20–40 ms）**：
   因为我们把经典蓝牙 `Adapter1.Discoverable` 固定为 `False`，BlueZ 默认不会在 LE 广播 AD Flags 中置位
   `0x02`——iOS 仍会显示，但 Windows 会直接过滤掉。在 `LEAdvertisement1` 上显式设置 `Discoverable=True`
   与 `DiscoverableTimeout=0` 只置位 LE 标志（`Type="peripheral"` 下 BlueZ 始终发可连接 `ADV_IND`，不会打开经典蓝牙）。
   同时 BlueZ 未指定 `MinInterval`/`MaxInterval` 时默认 `1280 ms`，在 2.4 GHz Wi-Fi 共存下 Windows 8 秒仅能收到 1–2 包，
   极易在建链阶段超时报 `0x8007048F`（"请尝试重新连接设备"）；显式设 `MinInterval=20`、`MaxInterval=40`（ms）后
   8 秒收包提升约 20×，首包 ~240 ms，且 `StartNotify` 1 秒后自动停广播不影响功耗。
9. **退出时先 `Device1.Disconnect()` 再 `UnregisterApplication`**：若已连着 Windows 直接注销 `0x1812`，
   BlueZ 会发 GATT `Service Changed` 通知服务已消失，导致 Windows 卸载 `BthLEHid.sys` 后下次启动不再自动回连；
   `cleanup_slots()` 现已先断开活动主机再注销 GATT，Windows 下次启动约 4 秒自动回连。
10. **为什么连接期间不保留第二条可连接广播实例，且活动期间保持非活动槽位 `Blocked=True`**：虽然 CM0 BlueZ 报 `SupportedInstances=4`，但所有实例共享
   同一公有 MAC 与同一套 `GattCharacteristic1`（`PropertiesChanged` 会群发给所有已连主机），且已配对的另一台
   主机会在后台反复自动连上又被踢掉形成死循环。同时若在切槽连上新主机 1 秒后就解封旧槽位的双模手机（如 iPhone），
   BlueZ/WirePlumber 会立刻探测旧手机的 Classic Audio（A2DP/HFP）并抢占同一块 2.4 GHz 射频，导致切到电脑后前 5–10 秒
   GATT/打字发卡。因此保持单连接策略，非活动槽位在整个使用期间保持临时 `Blocked=True`，仅在 `switch_slot()`、
   `forget_active_slot()` 与退出时的 `cleanup_slots()` 解封（异常断电时由 `_init_slots()` 启动自愈）。
11. **2.4 GHz Wi-Fi/BLE 共存与 Peripheral 连接参数更新（`hcitool lecup`）**：Broadcom/Cypress 芯片在
    `brcmfmac` 开启 Wi-Fi 省电（尤其同连同一台 iPhone 2.4 GHz 热点）时容易出现 ACL 截断，而初始短超时
    （如 `supervision_timeout=42` / 420 ms）会瞬间判链丢失并秒级自愈重连；另外 Windows `BthLEHid.sys` 会在
    `StartNotify` 后约 1.5 s 主动发 `LE Remote Connection Parameter Request` 把链路覆盖回 `45 ms / latency=4`
    （有效唤醒 225 ms），配合过短的 12 ms 按下脉冲和 4 ms 键间间隔极易在快打时导致同连接事件挤压与丢键。
    CPZ 是 BLE Peripheral，`btmgmt set-sysconfig` 仅影响 Central 侧，真正生效的是对活动 LE 句柄发
    `hcitool lecup --handle <H> --min 12 --max 12 --latency 0 --timeout 600`（若 Central 拒绝 `min==max` 自动回退
    `--max 24`）向 Central（iPhone/Windows）请求 `15 ms / latency=0 / 6000 ms` 低延迟高容忍参数：
    - 仅在 `StartNotify` 完成后延迟 `4.0 s`（或重连且 `StartNotify` 已缓存时延迟 `5.0 s`，轮询等待 `ENCRYPT` 最多 6 s）触发，
      彻底避开 Windows GATT 发现期（避免 `Instant Passed 0x28 / ENOSYS 38` 断链），并在 Windows `BthLEHid` 的
      `45 ms / lat=4` 覆盖之后将其拉回 `15 ms / lat=0`，实测空口延迟从 80–126 ms 降至 19–44 ms；
    - 发送线程通过 `GLib.idle_add` 回到主循环发 `PropertiesChanged`，并采用 `22 ms` 按下保持 + `18 ms` 抬起间隔（~25 键/秒），
      确保按下、抬起、下一键落在不同的 15 ms BLE 连接事件中（`ETIMEDOUT(110)` 视为可能已生效不重试；每次均用
      `getcap` 实时校验 `cap_net_admin,cap_net_raw+ep`；`CPZ_BT_TUNE=0` 可关闭）。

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
