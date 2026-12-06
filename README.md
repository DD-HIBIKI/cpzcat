# BT Keyboard — 把 Cardputer Zero 当蓝牙键盘

在 CPZ（Raspberry Pi CM0 / Debian 13 aarch64）上跑一个**纯用户态**的
**BLE HID over GATT（HOGP，HID 服务 0x1812）键盘**：
读启动器终端里的输入，转成标准 HID 报文发给手机 / 平板 / 电脑。

- ✅ iPhone 实测：字母、大小写、数字、Fn 符号、回车/退格/方向键全部正确
- ✅ 不需要内核模块、不需要 uinput、不需要经典蓝牙 HID
- ✅ 启动器里有独立图标，退出后不占资源

> 与 `cybercam/` 同级，属于 Cardputer Zero 的自写 App。
> 首次完成 2026-11-22。

## 装到设备

```bash
# 从手机 iSH（能 ssh cpz）：
sh install.sh
```

`install.sh` 会 `scp` 三个文件到设备再 `sudo` 安装：

| 目标 | 内容 |
|---|---|
| `/usr/lib/cpzbtkbd/cpzbtkbd.py` | 主程序 |
| `/usr/local/bin/cpzbtkbd` | 启动包装（exec python3） |
| `/usr/share/APPLaunch/applications/btkbd.desktop` | 启动器图标 |
| `/usr/share/APPLaunch/share/images/btkbd.png` | 图标（由 `mkicon.py` 生成） |

依赖：`python3-dbus`、`python3-gi`（Raspberry Pi OS 自带）、bluez ≥ 5.5x。
装完**重启启动器**（或重启设备）图标才出现。

## 一条命令同步（`sync-pc.sh`）

```sh
sh sync-pc.sh                 # 生成图标 → 装设备 → 推 PC 仓库副本 → 三处校验 md5
sh sync-pc.sh --check         # 只比对三处 md5
sh sync-pc.sh --device / --pc # 只做一半
SUDO_PASS='设备密码' sh sync-pc.sh   # 设备 sudo 需要密码时
```

## 用法

1. 设备上点 **BT Keyboard**
2. 手机：设置 → 蓝牙 → 点 **CPZ Keyboard** → 手机弹 6 位码，设备屏幕同时显示
   `PAIRING code: xxxxxx` → 确认（程序自动接受，码只用于核对）
3. 之后打开 App、手机连上即可打字
4. **退出：`Ctrl+\`**（Ctrl+C 照常发给手机）

配对信息（bond）由 BlueZ 保存，重启设备不用重配。

## 实现要点

- 读 **stdin**（启动器 VT 已解好 Fn 符号与方向键转义序列），字符 → HID usage 表按 US 布局
- Report Map：标准 6 键 + 修饰键，Report ID = 1，8 字节（modifiers, 0, key1..key6）
- 每个字符发「按下 + 10ms 抬起」两帧（无长按重复）
- 特性：`2A4A` HID Info、`2A4B` Report Map、`2A4C` Control Point、`2A4D` Report(in/out)、
  `2A4E` Protocol Mode、`2A22/2A32` Boot Report；全部带 `encrypt-*` 权限
- 广播：`LocalName=CPZ Keyboard`、`Appearance=0x03C1`、`ServiceUUIDs=[0x1812]`
- 日志：`/tmp/cpzbtkbd.log`（连接/订阅/每次按键），排障先看它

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

## 已知限制

- 多设备是广播式通知：所有已订阅主机都会收到（没做按设备切换，优先级低）
- 无长按重复；无 Shift+方向键这类组合
- App 必须在前台（启动器 VT 只把按键给前台程序）
- 不发中文：手机端用自己的输入法即可
