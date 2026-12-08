# CardputerZero 应用商店上架要点（2026-12-08 实测）

> 这份文档记录**实际提交时踩到的规则**，与官方仓库里的旧文档有出入，以本文为准。
> 适用：CPZ Cat（`cpzcat`）以及后续所有要在 CardputerZero AppStore 发布的应用。

---

## 一、安装路径规范（商店硬性拒绝）

商店会对 `.deb` 做安装路径检查，不合规直接拒绝上传。规则要点：

### 允许的路径

| 路径 | 用途 | 命名要求 |
|---|---|---|
| `usr/bin/<名字>` | 可执行文件（Debian Policy 10.1 标准位置） | 名字必须与包名相关 |
| `usr/share/<与包名相关目录>/**` | 图片、字体、音频等只读资源 | 目录名须与包名相关 |
| `usr/lib/<与包名相关目录>/**` | 私有库、插件 | 同上 |
| `opt/<与包名相关目录>/**` | 整体打包自带 | 同上 |
| `etc/<与包名相关目录>/**` 或 `etc/<包名>.conf` | 配置文件 | 同上 |
| `var/lib/<与包名相关目录>/**` | 运行时数据 | 同上 |
| **`usr/share/APPLaunch/**`** | **CardputerZero 启动器资源** | **必须有 `<名字>.desktop`** |
| `usr/share/doc/**` | 文档 | — |
| Debian 标准共享目录 | `etc/default/<PKG>`、`etc/logrotate.d/<PKG>`、`usr/share/lintian/overrides/<PKG>`、`usr/share/bash-completion/completions/<PKG>`、`usr/lib/tmpfiles.d/<PKG>.conf`、`usr/share/man/manN/<PKG>.N.gz` | 目录照旧，文件名以包名开头 |

### 明确禁止

| 禁止项 | 原因 |
|---|---|
| **`usr/local/**`** | Debian Policy 9.1.2 明令禁止软件包写入 |
| `bin/` `sbin/` `lib/` `lib32/` `lib64/` `libx32/` 开头 | Debian Policy 10.1（usr-merge 别名路径），改用 `usr/` 下对应位置 |
| 直接散落在 `usr/share/` 或 `usr/lib/` 下的文件 | 必须收进以包名命名的子目录 |
| `usr/bin/` 下建子目录 | — |
| 名字与包名无关的共享目录 / 可执行文件 / 服务名 | 防止覆盖系统文件 |
| setuid/setgid 文件、设备文件 | — |
| systemd 服务不写 `User=` 或写成 root | 商店拒绝以 root 运行的服务 |
| `DEBIAN/postinst` 等 maintainer script | 门户的安全检查会标记 |

### 「与包名相关」怎么判

名字**以包名开头**，比对时**忽略 `-` `_` `.` 的差异**。

```
PKG = fontpreview 时：
  font_preview/     ✅ 合规
  fontpreview-data/ ✅ 合规
  preview/          ❌ 不合规（不以包名开头）
```

---

## 二、CardputerZero 启动器契约（APPLaunch）

### 标准设备路径

```ini
[Desktop Entry]
Name=MyApp
Exec=bin/run-myapp                    ← 相对路径，解析到 /usr/share/APPLaunch/bin/
Terminal=false
Icon=share/images/myapp.png           ← 相对路径，解析到 /usr/share/APPLaunch/share/images/
Type=Application
```

| 资源 | 路径 |
|---|---|
| 启动器数据根 | `/usr/share/APPLaunch` |
| 桌面项 | `/usr/share/APPLaunch/applications/*.desktop` |
| 可执行文件 / wrapper | `/usr/share/APPLaunch/bin` |
| 图标 | `/usr/share/APPLaunch/share/images` |
| 字体 | `/usr/share/APPLaunch/share/font` |

### Exec 解析规则

- 空 或 **绝对路径** → 原样使用
- 第一个 token **没有斜杠** → 当 PATH 命令（如 `python3`）
- 第一个 token **有斜杠且相对** → 解析到 `/usr/share/APPLaunch` 下

⚠️ `Terminal=false` 时 APPLaunch 直接 `execlp`，**不拆分参数、不走 shell**。
需要参数 / 环境变量 / `cd` 时，必须用 wrapper 脚本。

### wrapper 推荐写法（相对定位，可整体迁移）

```sh
#!/bin/sh
set -eu
APP_DIR=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
exec /usr/bin/python3 "$APP_DIR/lib/myapp/main.py" "$@"
```

### Icon 解析规则

- 空 → 空
- 绝对路径 → `A:/绝对路径.png`
- 相对路径 → `A:/usr/share/APPLaunch/<相对路径>`

---

## 三、商店分类与 `app-builder.json` 是两套体系

**这是最容易踩的坑。** `app-builder.json` 里写的 `categories` 用的是 **Debian 分类**
（`Utility`、`Entertainment`…），而**商店网页表单的分类是另一套**：

```
System Tools / Development / Hardware & IoT / Security / Radio & Comms / AI /
Creative & Office / Media / Games / Emulators / Education / Lifestyle / Other
```

表单要求**选 1–2 个**。`Utility` 和 `Entertainment` 在表单里**根本不存在**。

CPZ Cat 选了：**System Tools + Other**（本质是蓝牙键盘，桌宠是彩蛋）。

⚠️ 以后改分类要**改网页表单**，改 `app-builder.json` 只影响 `.deb` 的 control 段。

---

## 四、提交流程已从 PR 改为网页表单

**旧流程**（官方仓库文档仍这么写，已过期）：

```
czdev publish --deb xxx.deb  →  fork packages 仓库  →  创建 metadata PR  →  管理员合并
```

**现在实际流程**：

1. 打开 https://dev.cardputer.cc/#/upload
2. **GitHub 登录**（OAuth 授权，只读邮箱）
3. **选择 `.deb`**（页面在本地解析，不上传）
4. 表单里填：源码仓库、应用名称、一句话简介、详细描述、分类、作者显示名、许可证、分享码、权限、图标、截图
5. 点「提交到 AppStore」

**表单字段限制**：

| 字段 | 限制 |
|---|---|
| 应用名称 | 全商店唯一 |
| 一句话简介 | ≤ 80 字符 |
| 详细描述 | 支持多行 |
| 分类 | 1–2 个，从上表选 |
| 分享码 | 4 位字母/数字，全商店唯一 |
| 图标 | 正方形 PNG，自动裁成 256×256 |
| 截图 | 320×170，1–6 张，可排序 |
| 邮箱 | 默认隐藏，取消勾选才公开 GitHub 邮箱 |

**源码仓库**字段可以填 `https://github.com/<user>/<repo>`，
如果那个仓库有 `app-builder.json` 的 `store` 段，页面可自动带入截图等商店信息。

---

## 五、CPZ Cat 的实际打包布局（参考实现）

```
usr/share/APPLaunch/bin/cpzcat                     native ARM64 渲染器（Rust）
usr/share/APPLaunch/bin/cpzbtkbd                   shell wrapper
usr/share/APPLaunch/lib/cpzcat/cpzbtkbd.py         BLE HOGP 键盘后端
usr/share/APPLaunch/applications/cpzcat.desktop    启动器条目
usr/share/APPLaunch/share/images/cpzcat.png        图标 100×100
DEBIAN/control                                      无 maintainer script
```

`.desktop`：

```ini
[Desktop Entry]
Type=Application
Name=CPZ Cat
Comment=KuroCat 2D/3D animated BLE HID keyboard for Cardputer Zero
Exec=bin/cpzbtkbd
Icon=share/images/cpzcat.png
Terminal=false
Categories=Utility;
StartupNotify=false
```

打包脚本：`packaging/make_package.py`（2026-12-08 重写，路径全部符合本文规范）。

---

## 六、提交前自查清单

- [ ] `dpkg-deb -c xxx.deb` 输出里**没有** `usr/local`、`bin/`、`lib/` 开头的路径
- [ ] 共享目录名以包名开头（`lib/cpzcat` ✅ / `lib/cpzbtkbd` ❌）
- [ ] 有 `usr/share/APPLaunch/applications/<名字>.desktop`
- [ ] `.desktop` 的 `Exec` 指向包内真实存在的文件
- [ ] 图标 PNG 且正方形
- [ ] 截图 320×170
- [ ] 无 `DEBIAN/postinst`
- [ ] 无 setuid/setgid、无设备文件
- [ ] 一句话简介 ≤ 80 字符
