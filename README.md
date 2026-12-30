# FrameDeck Desktop

**浏览本地视频，保存刚看到的几秒，或精确剪出一段。** 打开素材目录，按 `G` 快速留下一段，继续看下一条。要精剪时用 `[` 和 `]` 标记边界。任务在后台运行，原文件保持不变。

[下载 Windows 预览版](https://github.com/xiaobiG/framedeck/releases) · [构建 Mac 版](docs/macos.md) · [配置手册](docs/configuration.md) · [开发与测试](docs/building.md) · [更新记录](CHANGELOG.md)

![FrameDeck 在 macOS 上播放内置样片，底部显示波形、A/B 选区和悬停预览](docs/images/macos.png)

## 选择你的平台

| 平台 | 获取与运行 | 默认成品位置 |
| --- | --- | --- |
| Windows x64 | 从 [Releases](https://github.com/xiaobiG/framedeck/releases) 下载 `FrameDeck-<版本>-win64-portable.zip` 和同名 `.sha256`。完整解压到可写目录，双击 `FrameDeck.exe`。需要 OpenGL 驱动 | 程序旁的 `Clips` |
| macOS · Apple Silicon | 按 [Mac 构建说明](docs/macos.md)生成独立应用或 [DMG 安装包](docs/macos-release.md)。打开 DMG，将 FrameDeck 拖入「应用程序」。本机在 macOS 27.2.1 验证，默认使用临时签名，未公证 | `~/Movies/FrameDeck` |

本页描述 `main` 分支 0.8.0。GitHub 已发布的 0.6.0 预览版为 Windows 版本，使用旧版本请查阅[对应说明](https://github.com/xiaobiG/framedeck/blob/v0.6.0/README.md)。GitHub 自动生成的源码 ZIP 需要自行构建。当前没有公开发布 Mac 安装包。

Mac 版可从「帮助 → 检查更新…」查询正式版。在「设置 → 软件更新」可开启[每天自动检查](docs/configuration.md#mac-软件更新)，默认关闭。普通包提醒后需要手动下载并安装。

Windows 0.8.0 可在「设置 → 软件更新」[查询和校验绿色包](docs/configuration.md#windows-软件更新)，包含 Windows 预发布。默认不自动检查。

## 第一次剪辑

1. **打开视频**。选择「打开目录」递归浏览素材，或拖入视频建立临时列表。Mac 可从「文件 → 播放试剪样片」打开内置的《暮光航线》。
2. **选好保存位置**。点「设置 → 默认保存目录 → 选择目录…」。片段、原片副本和截图共用这个位置。可随时恢复平台默认目录。
3. **选一种保存方式**。按 `K` 播放或暂停。下表的快捷键在主窗口生效。
4. **检查成品**。按 `T` 查看任务、实际编码方式、区间与结果。可以取消、重试或为失败的任务换目录。已提交任务继续使用提交时的设置。

| 目标 | macOS | Windows | 输出 |
| --- | --- | --- | --- |
| 留下刚看到的片段 | `G` | `G` | 请求当前点前 2 秒、后 3 秒，优先关键帧直拷 |
| 精确导出 | `⌘E` | `F5` | 从 A 帧开始，到 B 帧之前结束。按 `L` 循环检查 |
| 复制完整原片 | `⇧⌘E` | `F4` | 保留全部轨道和原始字节 |
| 保存截图 | `S` | `S` | 原始分辨率 JPG 或 PNG，复制 PNG 到剪贴板 |

> **目录列表里的空格键会复制原文件并切换下一条。** 临时列表用空格播放或暂停。两种列表都可以用 `K` 暂停。

## 浏览与定位

| 操作 | 用法 |
| --- | --- |
| 文件与目录 | `Ctrl+O` 添加文件，`Ctrl+Shift+O` 打开目录。也可以向程序传入一个目录或多个文件。Mac 将本表中的 Ctrl 换为 ⌘ |
| 列表 | `Ctrl+1` 目录，`Ctrl+2` 临时，`Ctrl+B` 收放侧栏。目录旁的刷新按钮重新扫描并保留进度。临时列表可重复添加，退出清空 |
| 切换与播放 | `↑` / `↓` 换片。单条循环、列表循环或随机播放。点击时间轴定位，`←` / `→` 在当前点前后随机跳转 |
| 四区操作 | 左右两侧各占 1/3，点击换片。中左纵向拖动定位，中右微调 ±2 秒。中间右键截图，右侧右键播放或暂停。设置可改回单击播放 |
| 预览声音 | 拖音量条或按 `-` / `+` 调节，`M` 静音。音量、静音、倍速在下次启动时恢复，导出始终按原速和原音量处理 |
| 倍速 | 点击倍速按钮选择 0.1× 至 4×，`Ctrl+←` / `Ctrl+→` 切换，`Ctrl+0` 恢复原速 |
| 逐帧 | `,` 退一帧，`.` 进一帧。`[` 设置 A，`]` 设置 B，`Ctrl+]` 将 B 设在片尾。切换视频清除标记 |
| 全屏 | `F` 切换，`Esc` 退出，`C` 显示或隐藏浮动剪辑条。拖动顶部手柄调整位置 |

**时间轴**　悬停查看预览，竖向滚动以指针为中心缩放，横向滚动或拖动概览平移。点「选区」放大，拖动 A/B 手柄微调，松开后按实际帧时间确认。按 Esc 取消拖动。点「全片」复位，Windows 用 `Ctrl+Shift+B`、Mac 用 `⇧⌘B` 隐藏或恢复视频缩略图与波形。

## 成品与数据

- 默认输出 MP4，也可选 MKV 或 WebM。快剪关键帧对齐后若额外增加超过 5 秒，会改剪请求区间。智能精剪优先复制兼容的完整帧组，需要时重编码。手动确认、音轨、HDR 与转码回退见[配置手册](docs/configuration.md)。
- 目录列表保留相对子目录，临时列表直接写入目标。重名自动追加编号，原片只读。退出时可以等待、取消或返回。异常中断后，目录任务需确认后重试。
- 设置和进度保存在本机。「设置 → 数据目录」可查看位置。**升级前请退出应用，分别备份数据目录和成品目录。** 数据目录不可写或已被占用时使用临时模式，当前修改不会跨重启保留。

## 参与开发

| 位置 | 负责内容 |
| --- | --- |
| [app](app) | Qt Quick 界面、MpvQt 播放、帧定位、截图和时间轴 |
| [bridge](bridge/src) | CXX-Qt 接口、任务调度与界面通知 |
| [core](core/src) | Rust 素材扫描、SQLite、FFmpeg 剪辑、文件保护 |
| [scripts](scripts) · [packaging](packaging) | 依赖准备、构建、封装与验收 |
| [core/tests](core/tests) · [tests](tests) | 合成样片、帧号、音画同步、任务恢复与窗口测试 |

从[参与开发](CONTRIBUTING.md)开始，按[构建说明](docs/building.md)准备环境。回归范围见[设计矩阵](docs/qa-matrix.md)、[用例表](docs/qa-cases.md)和[证据索引](docs/qa-evidence.md)。报告安全问题请先看[安全说明](SECURITY.md)。

## 许可证

Copyright © FrameDeck Contributors。原创代码采用 [GPL-3.0-or-later](LICENSE)，不提供担保。第三方组件按各自许可证使用，来源和构建差异见[依赖说明](docs/dependencies.md)。
