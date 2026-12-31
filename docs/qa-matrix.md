# 设计与回归矩阵

面向 FrameDeck Desktop 0.8.0。按模块找到入口和约束，再用相同前缀定位[逐项用例](qa-cases.md)和[自动化证据](qa-evidence.md)。本文的优先级与联测范围是给维护者的建议。

## 怎样选用例

Mac 安装包与更新功能按 PKG-08 至 PKG-11、DATA-11 复核。[离线测试](../scripts/test-macos-release.py)覆盖发布检查的输入与拒绝路径，[窗口专项](../scripts/test-macos-workflow.py)默认离线，附加 `--online` 才请求 GitHub。真实证书、公证、联网安装与重启单独记录，详见[发行说明](macos-release.md)。

修改[播放与保存偏好](../app/Preferences.qml)时，运行 DATA-07 至 DATA-10 和 SAFE-09。跨进程核对预览音量、静音、倍速和默认目录，分别验证临时实例、失效路径与原音导出。Mac 窗口脚本使用 Qt 文件夹对话框及合成路径。另用[普通包](macos.md#正式版偏好复核)验证 macOS 原生文件夹选择器。Windows 运行[编辑器专项](../scripts/test-windows-editor.py)复测 DATA-12、DATA-13 和 SEEK-07，绿色包迁移见[构建说明](building.md)。

Windows 切换视频时运行 UI-06。新文件的时长和音轨需要重新读取，期间标题、视频区、侧栏与时间轴应保持位置，波形只改变胶片内部的空间分配。复测需覆盖加载中的画面，仅比较切换前后两帧会漏掉短暂的跳动。

macOS 首轮先跑[播放专项](macos.md)，对应 PLAY-07、SEEK-01、RANGE-01、UI-03 的相关步骤和 OUT-06。窗口自动化覆盖范围与人工未测项分开记录，保留 Windows 基线。

macOS 浏览与剪辑运行 [Mac 窗口和成品专项](../scripts/test-macos-workflow.py)，对应 DATA-07、SAFE-09、JOB-09。目录拖放、系统打开事件与导出菜单都使用原播放列表和队列。Mac 数据与默认保存位置、退出监督和快捷键见[平台说明](macos.md)。

Mac 胶片、悬停、内置试剪片和实际编码器对应 SEEK-04、OUT-07。缩略图解码不能移动播放头或更改选区。编码器回退后应能在任务中确认实际方法。硬件与软件对照运行[计时脚本](../scripts/compare-macos.py)。HDR 文件、截图、色彩及灰阶覆盖 COLOR-01、COLOR-02、COLOR-03、COLOR-07，显示设备观感仍需独立核验。

Mac [时间轴](../app/Filmstrip.qml)与[波形分析](../app/waveform.cpp)运行 SEEK-05、SEEK-06、RANGE-11。缩放、平移及悬停不定位，手柄仅在松开并确认画面后更新边界。切换源时丢弃待定标记与旧的音频分析。普通包按 PKG-06 验证[封装及解压](../scripts/package-macos.py)，不同机器上的兼容情况另记 PKG-07。

| 场景 | 建议执行 | 判定与记录 |
| --- | --- | --- |
| 日常点检 | PKG-03、DATA-04、LIB-04、PLAY-03、SEEK-01、QUICK-08、RANGE-03、OUT-05、TRACK-04、SAFE-01、JOB-02、FMT-13 | 12 项覆盖解压、浏览、切片、复制与恢复。缺专用环境时记阻塞。 |
| 修改功能 | 本模块全部用例，再查下表的联测模块 | 至少重跑关联的 P0 和缺陷复现步骤。变更预期时一并更新测试与编号。 |
| 候选版本 | 运行核心和窗口回归、解压实际 ZIP 复测，优先核对全部 P0 | 未验证项与已知问题分列。出现覆盖文件、选错源、音画错误时应停止分发并调查。 |
| 扩展格式 | 按 FMT 的容器、视频、音频和色彩组合增加样片 | 分开记录发现、播放、G 与 F5。对成品探测并完整解码。 |

## 设计与功能

```text
本地文件 → 后台扫描与双列表 → Qt Quick 界面 → MpvQt / libmpv 预览
                 ↕                  ↓ 提交时固定源、选区、目标与偏好
           SQLite 目录记录      CXX-Qt 桥接 → Rust 串行队列
                                              ├─ F4 按字节复制
                                              └─ G / F5 探测 → 直拷、拼接或转码 → 校验
                                                  ↓
                                        输出目录临时文件 → 无覆盖保存
```

| 模块 | 职责 | 用户入口与行为 | 设计约束 | 代码入口 | 联测模块 |
| --- | --- | --- | --- | --- | --- |
| [PKG](qa-cases.md#pkg) | 免安装与启动 | Windows 完整解压后运行 FrameDeck.exe。Mac 打开独立封装的 FrameDeck.app。Qt Quick 负责窗口，MpvQt 与 libmpv 渲染，媒体工具随包交付。 | 依赖从包内加载。正式包排除用户数据和测试入口。缺工具须明确提示并停止相关导出。 | [app/main.cpp](../app/main.cpp)、[core/src/tools.rs](../core/src/tools.rs)、[Windows 封装](../scripts/portable.ps1)、[Mac 封装](../scripts/package-macos.py) | DATA, OUT, SAFE |
| [DATA](qa-cases.md#data) | 便携数据与恢复 | SQLite 存书签、保存位置和未完成目录任务，INI 存偏好。默认[数据目录](configuration.md#默认保存目录)在 Windows 程序旁的 Data 或 Mac 的 Application Support 下，可用 FRAMEDECK_DATA_DIR 指定绝对路径。 | 独占写入。第二实例或无写权限用临时模式。Windows 绿色包内位置可迁移，包外及 Mac 保留绝对路径。临时列表不入库。 | [app/main.cpp](../app/main.cpp)、[app/Session.qml](../app/Session.qml)、[core/src/history.rs](../core/src/history.rs) | LIB, JOB, PKG |
| [LIB](qa-cases.md#lib) | 媒体发现与双列表 | Ctrl+Shift+O 打开目录，Ctrl+O 或拖放追加临时文件。Ctrl+1/2 切换，Ctrl+B 切侧栏。 | 目录逐层排序，后台每批最多 64 条，旧扫描不能回写。显式导入保序、可重复，未知后缀尝试文件头识别。 | [app/Playlist.qml](../app/Playlist.qml)、[app/Session.qml](../app/Session.qml)、[bridge/src/library.rs](../bridge/src/library.rs)、[core/src/library.rs](../core/src/library.rs) | DATA, PLAY, FMT |
| [PLAY](qa-cases.md#play) | 播放与预览控制 | K 播放或暂停。↑↓ 换片，←→ 向前后随机定位。单条、列表循环或随机。倍速 0.1× 至 4×，M 静音。 | 目录默认单条循环，临时默认列表循环。空格在目录复制并前进，在临时列表控制播放。预览参数与导出隔离。 | [app/Main.qml](../app/Main.qml)、[app/PlaybackControls.qml](../app/PlaybackControls.qml)、[app/player.cpp](../app/player.cpp) | LIB, SEEK, RANGE, SAFE |
| [SEEK](qa-cases.md#seek) | 进度条与定位 | 拖动或点击定位。请求期间显示最新目标，确认后再跟随播放头。 | 合并连续请求，禁用旧帧快照。超时要解除忙碌状态，换片丢弃旧定位结果。 | [app/player.cpp](../app/player.cpp)、[app/PlaybackControls.qml](../app/PlaybackControls.qml) | PLAY, UI, SHOT, RANGE |
| [UI](qa-cases.md#ui) | 透明四区与快捷键 | 两侧各 1/3 换片。中左 1/6 纵向定位，上端片尾。中右 1/6 微调，上端 +2 秒、下端 −2 秒。F 全屏，C 切剪辑条。 | 按下时锁定区域。中部右键截图，最右区右键播放暂停。浮层拦截点击，弹窗拦截导出键。可切回单击播放。 | [app/ControlZones.qml](../app/ControlZones.qml)、[app/Main.qml](../app/Main.qml)、[app/Preferences.qml](../app/Preferences.qml) | SEEK, SHOT, QUICK, RANGE |
| [SHOT](qa-cases.md#shot) | 截图与剪贴板 | S 或中区右键截取源画面。保存 JPG 或 PNG，同时复制 PNG。截图和片段使用同一保存目录。 | 排除控件，按帧时间命名，重名避让。支持的 HDR 映射为 SDR。系统剪贴板单独实测。 | [app/frame.cpp](../app/frame.cpp)、[app/player.cpp](../app/player.cpp)、[app/Main.qml](../app/Main.qml) | SEEK, COLOR, SAFE |
| [QUICK](qa-cases.md#quick) | G 快速片段 | G 或快速片段按钮取前 2 秒、后 3 秒，超片头片尾时截断。优先按安全关键帧向外对齐。 | 额外时长超过 5 秒自动按请求区间剪辑，手动模式先询问。明确选择长片直拷后失败不得静默改短片。 | [core/src/clip.rs](../core/src/clip.rs)、[bridge/src/lib.rs](../bridge/src/lib.rs)、[app/Tasks.qml](../app/Tasks.qml) | SEEK, OUT, TRACK, JOB, SAFE |
| [RANGE](qa-cases.md#range) | 逐帧、选区与精剪 | 逗号和句号逐帧，方括号设 A、B，Ctrl+] 到片尾，L 循环，F5 按 [A,B) 导出。 | 以实际显示时间戳为准，包含 A 帧，排除 B 帧。换片清标记。变帧率不能按平均帧率推算。 | [app/player.cpp](../app/player.cpp)、[app/Main.qml](../app/Main.qml)、[core/src/clip.rs](../core/src/clip.rs)、[core/src/clip/encode.rs](../core/src/clip/encode.rs) | SEEK, SMART, TRACK, FMT |
| [SMART](qa-cases.md#smart) | 智能剪辑与回退 | 精剪可切智能或整段编码。符合条件时保留完整帧组，必要时只重编码首尾。 | 混合拼接限兼容 MP4 系列 H.264、8 位 SDR、4:2:0 到 MP4。验证接缝和帧数，失败整段重做。音频连续编码。 | [core/src/clip/smart.rs](../core/src/clip/smart.rs)、[core/src/clip/encode.rs](../core/src/clip/encode.rs)、[core/src/clip.rs](../core/src/clip.rs) | RANGE, OUT, COLOR, SAFE |
| [OUT](qa-cases.md#out) | 容器与质量偏好 | 设置可选 MP4、MKV、WebM。首次默认 MP4。Windows 默认软件高质量，Mac 默认硬件优先。F4 不受容器选择影响。 | 按实际流选直拷、只转音频或全转。硬件优先仅适用 MP4、MKV，试编码或校验失败再用软件。 | [app/Preferences.qml](../app/Preferences.qml)、[core/src/clip.rs](../core/src/clip.rs)、[core/src/clip/encode.rs](../core/src/clip/encode.rs)、[core/src/task.rs](../core/src/task.rs) | FMT, COLOR, TRACK, JOB |
| [TRACK](qa-cases.md#track) | 音轨与字幕 | FFprobe 识别主画面和内嵌音轨。默认沿用播放画面和一条音轨，手动模式可选音轨。 | 忽略封面。找不到当前轨道时优先默认轨，音频再考虑中文。无声不补轨，字幕不写入片段。需全部原始流用 F4。 | [core/src/clip.rs](../core/src/clip.rs)、[core/src/task.rs](../core/src/task.rs)、[app/Main.qml](../app/Main.qml) | OUT, RANGE, JOB |
| [COLOR](qa-cases.md#color) | 色彩与编码设备 | 保留可确认的 HDR10 或 HLG，也可选择兼容 SDR 映射到 BT.709。 | 保留 HDR 转码需 10 位 4:2:0、BT.2020 与范围标签。自动模式遇到 WebM 转码、保留失败或可识别的动态 HDR 兼容层时尝试转 SDR。区分标签检查和真机观感。 | [core/src/clip/encode.rs](../core/src/clip/encode.rs)、[core/src/clip.rs](../core/src/clip.rs)、[app/Preferences.qml](../app/Preferences.qml) | SMART, SHOT, OUT |
| [SAFE](qa-cases.md#safe) | 复制与文件安全 | F4 按字节复制。目录输出保留相对层级，临时输出放目标根目录。剪辑按实际区间命名。 | 源只读，执行时复核身份。同目录临时文件，成功后防覆盖提交。同名加 -2 等后缀。失败或取消不得发布残片。 | [core/src/task.rs](../core/src/task.rs)、[core/src/clip.rs](../core/src/clip.rs) | QUICK, RANGE, JOB, DATA |
| [JOB](qa-cases.md#job) | 后台队列与任务面板 | T 查看进度、方式和结果。可取消、重试、换目录重试、清记录。关闭可等待、取消退出或返回。 | 提交时锁定源、区间、目标和导出选项。串行处理，待用户选择的任务不阻塞下一项。中断恢复只提示目录任务。 | [bridge/src/lib.rs](../bridge/src/lib.rs)、[app/Tasks.qml](../app/Tasks.qml)、[app/Main.qml](../app/Main.qml)、[core/src/history.rs](../core/src/history.rs) | DATA, QUICK, OUT, SAFE |
| [FMT](qa-cases.md#fmt) | 输入格式覆盖 | 目录识别扩展名，显式导入还检查文件头，G 与 F5 依据实际流和时间戳决策。 | 发现、播放、快剪、精剪分开判断。每个容器和编码组合需要各自的成品证据。 | [core/src/library.rs](../core/src/library.rs)、[core/src/clip.rs](../core/src/clip.rs)、[core/tests/formats.rs](../core/tests/formats.rs) | LIB, QUICK, RANGE, OUT |

## 导出决策

| 输出 | 可尝试直拷的视频 | 需要软件转码时 | 音频策略 |
| --- | --- | --- | --- |
| MP4 默认 | H.264、HEVC | H.264 或 HEVC，medium，CRF 16 | 快剪可保留 AAC，其他转 AAC |
| MKV | H.264、HEVC、VP8、VP9、AV1 | H.264 或 HEVC，medium，CRF 16 | 快剪可保留 AAC、Opus、Vorbis、FLAC、AC-3、E-AC-3、MP3 及部分 PCM，其他转 AAC |
| WebM | VP8、VP9、AV1 | VP9，CRF 20，目标码率 0 | 快剪可保留 Opus 或 Vorbis，其他转 Opus |

直拷还受时间戳、独立关键帧、容器和导出偏好限制。精剪有声音时连续编码一条音轨。转码使用 48 kHz，双声道 AAC-LC 256 kb/s 或 Opus 192 kb/s，多声道优先保留。普通 8 位 SDR 通常使用 H.264，HEVC 源或支持的 10 位源优先 HEVC。转码有损。优先保留原编码并不保证耗时更短。

### 自动重试和停止条件

| 场景 | 默认动作 | 验证重点 |
| --- | --- | --- |
| 轨道与目录 | 提交时冻结当前视频、内嵌音轨和目标目录。首次保存默认在 Windows 程序旁创建 Clips，在 Mac 的「影片」下创建 FrameDeck。 | TRACK-04 至 TRACK-06、PKG-03 |
| 直拷或拼接失败 | 优先保留视频并转音频，失败后按原请求及编码偏好尝试智能剪辑和整段转码。F5 不向外扩。 | QUICK-08、OUT-05、SMART-01 |
| 编码、色彩或时间戳异常 | 按需尝试立体声、兼容 SDR、容错解码和音频重采样。优先在容错解码前试用最多两条备用音轨。 | TRACK-06、TRACK-07、COLOR-02、OUT-05 |
| 启用抢救片段 | MP4 可改存 MKV。单视频且选区不超过 30 秒时，空间允许可用独立 libmpv 进程解码到临时 FFV1，复用原音轨。最后才尝试无声导出。 | OUT-05、OUT-06、JOB-08 |
| 停止 | 取消、源变化、读写或空间错误不继续转码。无法核实区间或色彩时拒绝相应路径。手动确认仅执行明确的轨道、格式和选择。 | SAFE-03 至 SAFE-06、TRACK-02 |

[重试实现](../core/src/clip/recovery.rs)复用同一份临时输出，按路径检查音视频参数、帧时间及选区时长，完整解码导出的片段。只有完成检查后才无覆盖保存。[独立解码](../app/decode.cpp)使用随包动态库，不读取预览窗口，不录制桌面。F4 始终只复制原片。

## 点检记录

| 版本或标签 | 用例 | 操作系统与测试条件 | 实际结果 | 状态 | 脱敏证据或问题编号 | 复测 |
| --- | --- | --- | --- | --- | --- | --- |
|  |  |  |  | 未开始 |  |  |

- **P0** 保护原片、核心使用路径与内容正确性。**P1** 覆盖功能边界及可恢复性。**P2** 关注兼容性、设备与持续使用。
- 用例状态依次记录未开始、进行中、通过、失败、阻塞或不适用。不适用写明理由。程序符合限制而未出片时，拒绝路径可通过，格式支持仍不能记通过。
- 使用可丢弃样片和独立的 Data、输出目录。执行前后比较源文件和已有成品的 SHA-256。不要在真实资料盘做磁盘满或断开测试。
- 提交缺陷请用合成素材、相对路径和最短复现步骤。移除用户名、绝对路径、设备标识、原始媒体和数据库。请勿提交填写过的工作簿。
- 新增用例只追加模块内序号，删除时保留变更记录。测试名称或实现入口变更后同步检查[证据索引](qa-evidence.md)。
