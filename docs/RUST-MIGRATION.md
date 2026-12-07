# 纯 Rust 重构评估（Python → Rust 迁移 BLE 键盘层）

> 记录时间：2026-12-07。当前版本 **1.3.1**（Python 键盘 + Rust 渲染的双进程架构）。
> 本文是评估，不代表已决定执行。

---

## 一、现状：为什么是两种语言

| 层 | 语言 | 文件 | 职责 |
|---|---|---|---|
| BLE 协议栈 | Python | `cpzbtkbd.py`（2381 行） | BlueZ D-Bus：HOGP 服务注册、HID 报告发送、配对/认证 Agent、3 通道槽位、临时拉黑旧主机 |
| 输入采集 | Python | 同上 | evdev 直读 `/dev/input/cardputer-zero-internal`，物理键码 → HID usage，拦截 `Alt+` 热键 |
| 渲染 | Rust | `cpzcat/src/{cat2d,cat3d,skin,hud}.rs` | 独占 `/dev/fb0`：2D 矢量猫、3D 程序化猫、HUD 面板、帮助页覆盖层 |
| 音频 | Rust | `audio.rs` | 18 段机械键音，PipeWire `pw-cat` / ALSA `aplay` |
| 硬件 | Rust | `hw.rs` | 3.5mm 耳机孔 `EV_SW` 检测、DesktopGuard（暂停面板进程防闪屏） |

**通信**：单向非阻塞，Unix 数据报 `/tmp/cpzcat.keys`。Python 发
`notify_ui / notify_cmd / notify_slots / notify_status / notify_exit_hold`，
Rust 用 `UnixDatagram::bind` + 120ms 读超时接收，收不到也继续按 33fps 渲染。

**为何当初这么切**：Python 侧是 2026-11 就写好的、已在 iPhone 上验证过的 BLE 实现；
渲染是后加的（12-06 移植 KuroCat），性能敏感所以用 Rust。两边通过 socket 解耦，
互不阻塞——Python 挂了猫照样动，Rust 挂了键盘照样能发。

---

## 二、纯 Rust 能带来什么

| 项 | 现在 | 纯 Rust | 说明 |
|---|---|---|---|
| 进程数 | 2 | **1** | 去掉 supervisor 逻辑与锁 |
| 常驻内存 | Python 约 35–45 MB | 省掉 | 512 MB 设备上，跑 3D + 音频后可用内存只剩 ~130 MB |
| 启动到可打字 | 约 1.5–2 s | 约 100 ms | Python 要注册 GATT + 初始化 |
| 进程间协议 | Unix 数据报 + 2 个锁 + 连接代数 | 直接函数调用 | 少一层状态同步 |
| 运行时依赖 | `python3-dbus` `python3-gi` | 无 | `.deb` 依赖更短 |
| 崩溃语义 | 一方挂另一方还活着 | 单进程 | 要么都活要么都死（更可预测） |
| 状态一致性 | HUD 与键盘状态靠 socket 同步 | 共享内存结构 | 不用再处理"事件乱序" |

## 三、代价与风险

### 1. 要重写的正是踩坑最多的一层

BLE 这七条全部是 **2026-11-22 ~ 12-07 之间用真机调试换来的**，换成 Rust 要重新实现一遍：

| # | 坑 | 后果 |
|---|---|---|
| ① | `dbus-python` 没有 `PropertiesChanged`，必须自己声明信号 | 通知发不出去 → 配对成功但打不了字 |
| ② | iOS 拒绝 BLE Just Works，Agent 必须 `DisplayYesNo` + `RequestConfirmation` | 报 `0x05 Authentication Failure` |
| ③ | GATT 描述符必须带 `Flags` 属性 | BlueZ 报 `No valid service object found` |
| ④ | 必须单实例（flock） | 两个实例 = 两套同 UUID HID 服务，iOS 订阅到旧句柄 |
| ⑤ | 广播名 `LocalName` 与 `Adapter1.Alias`（GAP `0x2A00`）必须同源 | 配对后手机显示旧名字 |
| ⑥ | `Discoverable` 只影响 AD Flags 的 `0x02` 位，不影响可连接性（`Type=peripheral` 恒发 `ADV_IND`） | 误删会导致 Flags 变成 `0x04`，Windows 更难发现 |
| ⑦ | 连接参数要 `hcitool lecup`（L2CAP 请求），改 adapter 默认值（`btmgmt set-sysconfig`）无效 | 断联问题解决不了 |

### 2. Rust 侧 D-Bus 调试比 Python 难

Python 可以 `busctl introspect` / 交互式 REPL 逐条试；Rust 改一次要编译（本项目 LTO 1分50秒），
迭代成本高。`bluez-async` / `bluer` 的抽象若与 BlueZ 5.82 的实际行为有偏差，排查会更费时。

### 3. 发布后重构成本更高

商店一旦有用户，就要考虑：`.deb` 升级路径、`~/.config/cpzbtkbd_hosts.json` 兼容、
已配对设备（BlueZ bond）保留、旧版 `.desktop` 清理。现在重构反而简单。

### 4. 认证 Agent 的可用性存疑

`bluez-async` 主要覆盖 GATT application / advertisement，**Agent1（配对）不一定封装**。
若不支持，需要用 `zbus` 自己实现 `org.bluez.Agent1` 的
`RequestConfirmation / DisplayPasskey / RequestPasskey / Cancel`。

---

## 四、生态（2026-12-07 查询 crates.io）

| crate | 版本 | 说明 |
|---|---|---|
| `bluez-async` | 0.9.1（2026-11-30） | 封装 BlueZ D-Bus，支持 GATT 应用与广播 |
| `bluer` | 0.17.4（2025-06） | BlueZ 绑定，含 GATT server |
| `zbus` | 6.6.0（2026-11-30） | 底层 D-Bus，需要自己写 Agent 时用 |
| `evdev` | 0.13.2（2025-09） | `/dev/input/event*` |

---

## 五、迁移方案（分阶段，每步可独立回退）

```
Phase 1  Rust 实现 evdev → HID 报告（不含 BLE），--dry-run 打日志核对键码与热键
Phase 2  接 bluez-async 注册 GATT 应用 + 广播；先用 Android / Linux 主机联调（易调试）
Phase 3  iOS 配对：Agent1 + DisplayYesNo + 数字比对
Phase 4  多槽位：Blocked 切换、临时拉黑、异常自愈、开机清理残留 Blocked
Phase 5  cpzcat.desktop 指向 Rust 二进制；Python 版本保留 --legacy 开关
```

**Phase 5 之前不删 `cpzbtkbd.py`**，两条路径并行，共用同一套验收清单。

## 六、验收清单（两版都必须过）

- [ ] iPhone：配对（数字比对弹窗）、打字、锁屏后重连、忽略设备重配
- [ ] 广播名手机与 PC 都显示 `CPZ Cat`
- [ ] `Alt+1/2/3` 三主机切换，旧主机真的断开而非仅 Blocked
- [ ] `Alt+P` 进入配对模式后，Windows 能发现**并连接**
- [ ] 拔插 3.5mm 耳机，HUD 徽章与音频路由正确
- [ ] 长按 Esc 3 秒退出，`APPLaunch` 正常恢复（DesktopGuard 的 SIGSTOP 全部 SIGCONT）
- [ ] 异常退出（`kill -9`）后重启，无残留 `Blocked=True`、无残留锁文件
- [ ] 连续使用 1 小时无秒级断联重连

## 七、工作量估算

`cpzbtkbd.py` 2381 行拆解：

| 部分 | 行数 | Rust 等价 |
|---|---|---|
| BLE D-Bus（GATT / 广播 / Agent） | ~600 | 800–1000 |
| evdev + 键码映射 | ~250 | ~200 |
| 槽位管理 | ~400 | ~350 |
| 文本 UI 兜底 | ~200 | 可删 |
| 杂项（日志 / 参数 / socket） | ~900 | ~400 |

**合计约 1800 行 Rust**。熟悉代码者 3–5 天；走"agent 改 → 审阅 → 编译 → 真机验证"的循环约 2–3 天。

---

## 八、结论与建议

**建议：先发布 1.3.1，再开 `v2` 分支做纯 Rust。**

理由：

1. 当前最大风险不是技术债，是**还没上架**。商店有用户后再重构，要额外处理升级兼容。
2. BLE 层的七个坑已有明确结论，Rust 重写本质上是"照抄已知答案"，但这需要 2–3 轮真机验证，
   而现在的 Python 版本正好可以作为**对照实现**——验证成本最低。
3. 省 40 MB 内存和 1.5 秒启动是真实收益，但不阻塞上架。

**触发条件**（满足任一即可启动 v2）：

- 需要加新功能而 Python 侧改不动（例如需要更低延迟的 HID 批处理）
- 内存吃紧导致 3D + 音频同时跑时掉帧
- 双进程出现难以复现的同步 bug
- 商店用户反馈启动慢 / 依赖问题

**不做**的情形：只要 1.3.1 稳定、功能不再大改，Python + Rust 这个切分本身是合理的——
"对外通信"与"对内呈现"分离，两边互不阻塞，这是优点不是债务。
