# macOS 开发、封装与验收

[返回首页](../README.md) · [播放及保存偏好](configuration.md) · [依赖来源](dependencies.md) · [独立封装](#独立封装) · [DMG 与发布流程](macos-release.md)

面向 Apple Silicon 的 0.8.0。Qt Quick 和 MpvQt 负责交互与播放，CXX-Qt 连接 Rust 媒体核心。开发应用依赖本机 SDK 和 Homebrew。需要在「应用程序」中使用时，先封装独立包。macOS 本地包未做 Developer ID 签名或公证。

## 从仓库根目录构建

使用原生 arm64 终端，准备 Xcode、iconutil、Git、Python 3.9 以上、CMake 3.24 以上、Ninja、Meson、pkg-config、7zz、curl、tar、FFmpeg 和 ffprobe。编译 libmpv 要能通过 pkg-config 找到 FFmpeg 开发库、FreeType、HarfBuzz。建议使用 Homebrew 默认 arm64 前缀 `/opt/homebrew` 提供系统外的 FFmpeg 及其动态依赖。早期开发与验证使用 FFmpeg 9.0.2，0.7.0 和 0.8.0 本机安装包复核使用 9.1。实际版本可运行包内的 `Contents/MacOS/Tools/ffmpeg -version` 查看。样片生成需要 testsrc2、drawbox、anoisesrc、aeval、libx264、10 位 libx265、FLAC 和 AAC。首次准备需要网络。请先确认下列命令都成功。

```sh
test "$(uname -m)" = arm64
xcrun --show-sdk-path
for tool in python3 cmake ninja meson pkg-config 7zz ffmpeg ffprobe iconutil; do
    command -v "$tool" || exit 1
done
pkg-config --exists libavcodec libavformat libavutil libavfilter libswscale libswresample freetype2 harfbuzz
```

首次生成普通版的最短路径

```sh
python3 -B scripts/build-macos.py --setup
python3 -B scripts/package-macos.py out/macOS/FrameDeck.app --zip
open out/macOS/FrameDeck.app
```

需要拖放安装包时，在 macOS 14 以上用 Python 3.11 以上执行以下命令。详见[制作与验证 DMG](macos-release.md)。

```sh
python3 -B scripts/dmg-macos.py out/macOS/FrameDeck.app --output out/macOS
```

可整体复制 `out/macOS/FrameDeck.app` 到「应用程序」。已有同名应用时先退出并备份。再次封装请使用新路径。仅改动项目源码时省略 `--setup`。以下是包含前台交互的开发验证流程。

```sh
python3 scripts/build-macos.py --smoke
python3 scripts/test-macos.py
python3 scripts/test-macos-workflow.py
python3 scripts/build-macos.py
python3 scripts/test-macos.py --decode-only
open build-macos/FrameDeck.app
```

1. [准备脚本](../scripts/macos_sdk.py)将开发工具放到忽略版本控制的 `.deps/macos/`，按 SHA-256 或完整 Git 版本核对下载。Rust 与 Qt 使用项目内路径，不改系统默认版本。保持项目路径不变，迁移后需要重新配置构建目录。
2. [构建脚本](../scripts/build-macos.py)使用 CMake、Ninja 和 Cargo 锁文件。首次运行加 `--setup`，已有本地依赖时省略。普通版和测试版复用 `build-macos/`，切换时重新构建。默认最低系统版本随本机系统主、次版本设置，实际要求还受动态库限制。
3. 测试版需要 `--smoke`。在已登录、有音频设备的桌面运行[专项脚本](../scripts/test-macos.py)，保持窗口在前台。测试会播放低音量正弦音，进入全屏并返回 10 次。各轮使用新的目录，默认在 `out/playback/` 下保存合成视频、隔离数据、窗口截图与日志。按 `--output` 指定其他测试根目录。
4. 最后一条构建命令关闭测试入口。构建脚本只使用本机临时签名并校验应用包，不使用开发者证书。普通版也能运行 `--decode-only`，无须前台窗口。传入 `--app <路径>/FrameDeck.app` 可直接检查交付副本。样片默认由 PATH 中的 ffmpeg 生成，可用 `--ffmpeg` 指定其他生成器。结果由目标应用中的工具复核。
5. 普通版设置和进度默认在 `~/Library/Application Support/FrameDeck/`，截图和片段默认保存到 `~/Movies/FrameDeck/`。可用绝对路径 `FRAMEDECK_DATA_DIR` 指定独立数据目录。仅在本机使用。

## 软件更新

- 普通 Mac 包使用 Qt Network 和系统 TLS 后端访问 GitHub 的最新正式版接口。只有用户手动检查或打开自动检查才会请求。设置保存规则和故障提示见[配置手册](configuration.md#mac-软件更新)。
- 自动检查每 15 分钟判断一次是否已过 24 小时，启动后首次判断延迟 15 秒。有文件任务时推迟。单次请求最长 15 秒，接收上限 512 KiB，禁用 Cookie 和重定向。仅在规范版本号高于本机且精确匹配本项目已上传的 arm64 DMG 时提示。点击发布页只打开预设仓库下的网页。
- [窗口专项](../scripts/test-macos-workflow.py)默认离线检验开关、重启、损坏配置、临时实例和发布数据解析。加 `--online` 可单独纳入一次真实手动检查，连接失败或请求受限会使该测试失败。没有正式版时，GitHub 的 404 是预期结果。
- 0.8.0 在同一台 M5 上先用独立测试包验证了开关与真实手动检查，返回暂无正式版。重测时也遇到匿名接口限额。关闭 mpv 额外的同目录封面扫描后，原路径的 4K 10 位 HEVC 样片恢复启动，最后一轮 4.5 秒观察期内渲染和解码均无新增掉帧。这是短时样片记录。
- 可选 Sparkle 构建的发布分支、验签与复测边界见[发行流程](macos-release.md)。普通包和测试包均不能单凭本地临时签名公开分发。

## 浏览与剪辑

使用「文件」菜单、⌘O 或 ⇧⌘O 添加视频或打开目录。将单个目录拖入窗口会切换目录列表，拖入多个文件会按顺序加入临时列表。通过 Finder 的「打开方式」也可以添加视频。应用声明为可选播放器，不要求改变系统默认播放器。

| 操作 | 快捷键 | 行为 |
| --- | --- | --- |
| 播放或暂停 | K | 两种列表通用。空格在目录列表复制原片并前进，在临时列表播放或暂停 |
| 快速片段 | G | 请求前 2 秒、后 3 秒，沿用现有关键帧对齐规则 |
| 逐帧及标记 | 逗号、句号、左右方括号 | 左方括号标记包含的起点，右方括号标记排除的终点 |
| 精确导出与复制 | ⌘E、⇧⌘E | 也支持 F5、F4 或「剪辑」菜单。预览静音和倍速不影响输出 |
| 截图 | S 或中间两区右键 | 保存 JPG 或 PNG，并复制原始分辨率图像 |
| 查看任务 | T | 返回、等待完成或取消退出。重新启动时只提示被中断的目录任务 |

Mac 使用绝对路径保存目录进度。打开时上次指定的输出目录若已失效，会在下次保存前要求重选。双开时次实例使用临时模式。工具由应用包内的 FrameDeckWatch 监督，通过管道感知主进程退出，工具和独立解码器均按应用包绝对路径启动。可用空间按目标卷的 statfs 结果计算。libc 沿用 Cargo.lock 中的 0.2.192。

## 依赖与兼容处理

| 模块 | 版本与用途 |
| --- | --- |
| 桌面与桥接 | Qt 6.8.3 的 qtbase、qtdeclarative、qtsvg，Rust 1.101.0，CXX-Qt 0.9.1，Corrosion 0.5.2 与 ECM 6.15.0。沿用 Cargo.lock |
| 播放 | [mpv](https://github.com/mpv-player/mpv) 使用与 Windows 版相同的上游提交，开启 CoreAudio、Cocoa OpenGL、VideoToolbox 和 Swift 编译，关闭脚本引擎。精简构建没有 load-scripts 和 ytdl 选项。所有存在的相关选项仍须成功禁用 |
| 渲染和字幕 | [libplacebo](https://github.com/haasn/libplacebo) 7.387.0 的 OpenGL 后端、[libass](https://github.com/libass/libass) 0.17.5、[FriBidi](https://github.com/fribidi/fribidi) 1.0.16。Vulkan 头文件供构建占位接口使用 |
| Qt 视频控件 | [MpvQt](https://github.com/KDE/mpvqt) 1.2.1 导出副本不加载宿主 mpvqt.conf，沿用 Qt 6.8 的日志宏适配，跳过不兼容新版 CMake 的 clang-format 目标。SDK 缺少 AGL 时不添加过时的链接参数。Apple Clang 编译桥接层时预先包含 arm_acle.h |
| 媒体工具 | 复制开发机 ffmpeg 与 ffprobe 到 `Contents/MacOS/Tools`。开发构建从 Homebrew 和本机 SDK 加载库，独立包使用包内相对路径。发布前仍需完成许可、对应源码、签名及干净系统复测 |

## 判定与边界

PLAY-07 首轮环境为 Apple M5、macOS 27.2.1、Xcode 27.3、FFmpeg 9.0.2、内屏 2 倍缩放。三组分别记录解码器、启动掉帧和约 5 秒稳定区间的掉帧。按日志的 `hwdec` 判断是否真正使用 VideoToolbox。窗口测试读取合成后的 Qt 图像，检查红蓝标识方向及画面中部运动，同时读取 CoreAudio 输出和音频时间戳。系统音量、扬声器听感及长时间稳定性另行验证。

进度条依次点 78%、33%、90%，再从 86% 拖到 25%。实测播放头与进度条目标相差应小于 0.18 秒。逐帧应按 78、79、78 返回。全屏要求覆盖屏幕可用区域，允许系统保留摄像头区域。焦点丢失会阻断键盘测试，需恢复前台后重跑。该测试没有覆盖 UI-03 的全部拖动、右键和穿透场景。

独立解码对两组样片各取 3.25 到 4.25 秒。用包内 ffprobe 核对 FFV1 中间片的尺寸、位深和帧数，再用 ffmpeg 逐帧比较解码后画面的 SHA-256，必须与原视频第 78 至 101 帧一致。再次指定同一工作目录应返回 2，原片和中间片的摘要都应不变。该入口关闭硬解且只输出视频。另运行 `cargo test --release --locked -p framedeck-core --test decoder -- --ignored` 验证故障恢复后的成品保留 24 帧和音轨。命令需将 `.deps/macos/prefix/bin` 加入当前进程 PATH 并将 CARGO_HOME 指向 `.deps/macos/cargo` 的绝对路径。

2026-12-27 的完整前台测试中，1080p H.264 软件解码启动时渲染丢 2 帧，另两组实际使用 VideoToolbox，启动时均无掉帧。三组各约 5 秒的稳定区间内渲染和解码掉帧均为 0。12 次定位最大偏差为 0.10032 秒，1080p 自动解码完成 10 次全屏往返。后续签名测试版复测受焦点丢失阻塞，有一轮软件解码记录到 122 次渲染掉帧。单独的 `PASS steady playback` 仅检查音视频时钟。应检查掉帧计数，并确认每组最终均出现 `PASS playback`。普通版的独立解码验证与窗口自动化分别记录。

## 目录、偏好与成品回归

[窗口专项](../scripts/test-macos-workflow.py)需要带测试入口的应用。在已登录的 Mac 上后台启动实际 Qt 窗口，使用独立的输出与数据库。脚本将新目录放在 `out/workflow` 或 `--output` 指定的根目录。测试不向其他应用发按键，不读写通用剪贴板。普通版可通过 `--decode-only` 复核独立解码和子进程回收。后者会在隔离目录保留一个中断的测试文件用于检查写入是否停止。

- DATA-08 和 DATA-09 在独立进程间复核 37% 音量、静音、1.25 倍速、零值、损坏配置与临时模式。检查默认保存目录的选择、取消、恢复和重启后的实际副本。窗口脚本使用 Qt 的文件夹对话框和合成的选择结果。DATA-10 另用普通包和系统原生面板验证。
- DATA-07 验证目录拖入、隐藏项过滤、Launch Services 打开、临时列表隔离、双开、重启恢复、刷新和失效目录重选。
- SAFE-09 使用 12 秒、24 fps 的二进制帧号和两条不同频率的测试音。逐帧解码成品，分别核对 120 帧和 24 帧、音频时长与频率、重复复制的摘要、截图帧号和独立 AppKit 粘贴板读回。
- JOB-09 对两个待处理请求发送退出事件，分别验证返回、取消与等待。对未处理完的目录请求测试重新打开时只提示。另在工具写入中关闭管道，验证 FFmpeg 已退出，临时输出停止增长。

早期浏览、剪辑和退出专项在 M5 上通过。当时 Rust 默认回归通过 39 项，备用解码另通过 1 项。AV1 样片使用 libsvtav1，10 位测试通过 setparams 写入并检查实际传递函数。当时的 FFmpeg 9.0.2 缺少 zscale，两项依赖它的 HDR 测试在适配 Mac 色彩转换后补测。

### 正式版偏好复核

使用[独立数据目录](configuration.md#数据文件和覆盖路径)和内置样片的副本。在没有测试入口的普通包上执行 DATA-10。

1. 暂停样片，调整播放器音量，再按 M 静音，选择 1.5 倍速。打开「设置 → 默认保存目录 → 选择目录…」，用 macOS 原生面板选择一个名称含中文和空格的空文件夹。
2. 正常退出并使用同一数据目录重新启动。检查首段的音量、静音、倍速和保存路径。依次执行快速片段、A/B 精确导出和复制，在任务面板检查实际区间。
3. 核对三份文件均在自选位置，副本与源文件逐字节一致。用随包 ffprobe 检查精剪的帧数和声画时长，再解码音轨，按 20 毫秒分段比较成品与源片同段波形的均方根值。预览静音和倍速不应写入成品。

2026-12-28 在 Apple M5、macOS 27.2.1、0.7.0 普通包上验证。重启后界面保留 32% 音量、静音和 1.5 倍速。24 fps 样片从 0 开始编号，精剪从第 109 帧到第 228 帧之前，共 119 帧、4.958 秒，保留 48 kHz AAC，原片副本校验一致。快剪按关键帧对齐后为 8 秒。该结果只适用于本次素材和选区。

同一版的独立测试包通过窗口专项。一次预热后约 4.5 秒的内置样片测试记录到 16 帧渲染掉帧，解码掉帧为 0。三次单独复测以及最终封装后的样片和 4K 短测均无新增掉帧。长时间播放仍需验证。Rust 默认回归通过 42 项，备用解码另通过 1 项。三项依赖专用 4K 素材和设备的测试未运行。通用剪贴板跨应用粘贴、真实外置盘断开、物理按键和触控板、Intel Mac 与跨机分发另行验证。

## 胶片、编码和色彩

### 试用与快捷键

- 从首页点播放图标，或在「文件」菜单选「播放试剪样片」。[构建时绘制](../scripts/macos-art.cpp)的《暮光航线》为 12 秒、1600 × 900、24 fps，放在应用的 Resources 中。在构建时用固定种子的粉红噪声和缓变增益合成轻声海浪。只在用户点击后加入临时列表。程序图标沿用 FrameDeck 原有徽记，在本地构建时按不同尺寸生成。
- 选中视频后，顶部显示尺寸、编码和标称帧率。胶片条上的珊瑚色竖线是播放头，薄荷色两端是 A 和 B。悬停时先看带 ≈ 标记的邻近采样，停稳 65 毫秒后请求该时间的预览。时码是指针目标，实际起止帧由播放窗口确认。移动指针不改变播放位置，拖动时沿用原来的限频定位。
- 使用 ⇧⌘B 隐藏或恢复缩略图。进入全屏时继续使用原有紧凑剪辑条。视频缩略图由 [AVFoundation 预览器](../app/previews.mm)按本地 URL 读取，支持旋转，HDR 缩略图使用系统的 SDR 显示结果。macOS 不能识别的容器或轨道可能只显示底色和时码，仍可通过 libmpv 播放与定位。
- 胶片按宽度取 6 至 18 个样本。可见列表与悬停预览共用最多两个低优先级工作线程，近景预览优先。应用的缩略图缓存按文件身份、状态变更时间及采样位置区分，像素数据预算为 16 MiB。Qt 纹理、解码器和图形驱动另占内存。不生成磁盘缩略图或全片代理文件。

### 输出策略

Mac 新偏好为「智能剪辑」和「硬件优先」，保留已写入的硬件开关。切换到「设置 → 转码 → 软件 · 高质量」可继续用 x264 或 x265。要让选区所有帧都走所选编码器，可在高级设置中改为整段编码。智能剪辑会先尝试安全的直拷或局部拼接。WebM 仍用 VP9，硬件开关不生效。

在实际源格式上先试编码并检查，再写完整成品。H.264 和 HEVC 使用 VideoToolbox 的质量值 72 和 70，明确禁用其内部软件替代。兼容输入优先在 VideoToolbox 的原生像素缓冲区内传递帧。滤镜映射及位深转换会使用可供 CPU 访问的画面。HEVC 10 位使用 Main 10，MP4 的 HEVC 编码使用 hvc1 标签。失败时由原有策略检查是否能回退，任务显示最终方式。保留源检查、无覆盖写入、时间戳检查、成品全程解码和进程退出监督。[FrameDeckWatch](../app/watch.cpp)只需 QtCore，启动 ffprobe 不再加载播放器和 Qt Quick。

Mac 映射依赖本机 FFmpeg 9 的 scale 滤镜，需支持 out_transfer、out_primaries 以及 intent=perceptual。以实际像素转换至有限范围 BT.709，并移除 HDR 元数据。Windows 继续用 zscale 与 tonemap。未经标注的 10 位素材仍按原规则拒绝推断传递函数。R31 覆盖 PQ 和 HLG、软件及硬件优先、保留及映射两种输出，核对截图、颜色、位深与静态元数据。R47 用 16 级灰阶验证高亮细节与两条不同曲线。

### 复测

在仓库根目录执行。下列 `RUN` 指向[播放脚本](../scripts/test-macos.py)生成的某个完整合成样片目录，里面应有脚本原样生成的两段 12 秒 MP4。请勿替换为私人素材。对照脚本只对已知 SDR 的合成 10 位片创建一份带 BT.709 标签的副本。原片不变。

```sh
export PATH="$PWD/.deps/macos/prefix/bin:$PATH" CARGO_HOME="$PWD/.deps/macos/cargo"
python3 -B scripts/build-macos.py --smoke
python3 -B scripts/test-macos.py --decode-only
# 将 RUN 设置为上一行打印的 run- 开头的目录路径
python3 -B scripts/test-macos-workflow.py --preview-4k "$RUN/测试 HEVC 4K.mp4"
python3 -B scripts/build-macos.py
python3 -B scripts/test-macos.py --decode-only
cargo test --release --locked -p framedeck-core -- --test-threads=2
cargo test --release --locked -p framedeck-core --test decoder -- --ignored
cargo build --release --locked -p framedeck-core --example compare
python3 -B scripts/compare-macos.py "$RUN" --output out/measurements
```

[对照入口](../scripts/compare-macos.py)通过同一 [Rust 导出任务](../core/examples/compare.rs)及指定应用的随包工具测量。默认每种整段编码跑三轮，按轮次调整先后顺序。另跑一次智能剪辑，分开标出最终方式。计时从捕获 2 至 6 秒区间开始，到校验和保存完毕为止，不含窗口操作和独立复查。对所有成品再次检查 96 帧、分辨率、编码、位深、声画起点、时长、523 Hz 音频与 SSIM。SSIM 仅在同一源素材的不同编码结果间作参考。若有旧版应用及用旧核心编译的 compare，可传入 --baseline-app 和 --baseline-runner 比较旧版软件路径。

2026-12-28 的 Mac 测试版中，已核对内置试剪片、编号片和 4K HEVC 的窗口。PQ 保留使用 hevc_videotoolbox，HLG 保留时试编码未通过并改用 libx265。两者的 SDR 映射均实际用到了 h264_videotoolbox。对照结果仅代表本机特定合成素材，不代表显示器的 HDR 呈现，也不代表任意长片或不同 Mac 的性能。

## 波形与剪辑边界

1. 在时间轴上竖向滚动，以指针所指时间为中心缩放，横向滚动平移。⌘= 和 ⌘− 以可见播放头为中心缩放。也可点左侧的加减号，最小可见时长为 0.25 秒，短于此值时保留全片。放大后拖底部滑块平移视野，不改变播放位置。点倍率、「全片」或按 ⇧⌘0 复位。
2. 用 [ 和 ] 标记后点「选区」放大，拖 A 或 B 的字母手柄。拖动只看候选画面与时码，按 Esc 或切出应用放弃。松开后停止区间循环并暂停，按 libmpv 确认的实际帧时间写入。落在另一边界的同一帧、交叉、定位被取代或超时都保留原值。A 包含，B 排除，B 可以拖至片尾。切换视频时清空选区、倍率和峰值。
3. 不支持音频分析时仍能播放剪辑。⇧⌘B 隐藏视频缩略图和波形并取消后台计算。全屏使用紧凑条，退出全屏后同一片源可沿用峰值。胶片在缩放、平移停止 140 毫秒后重新采样，单格小于 0.4 秒时取消缩略图的时间容差。

[波形分析](../app/waveform.cpp)在打开有音轨的视频 180 毫秒后启动。通过监督进程调用包内 FFmpeg，按播放器选中音轨的 FFmpeg 索引读取双声道 12 kHz PCM，计入起点偏移。一个低优先级任务顺序读取本地音频，按两声道绝对值取峰，每秒最多 500 个，长片按片长增大采样间距。总计最多 36 万个 16 位峰值，峰值数组有效载荷约 703 KiB，解码器、传输缓冲、队列和视图另占内存。只在内存中保留当前文件的峰值，不另存音频。波形高度按当前可见区归一化，仅用于找起伏和静音，不表示绝对响度。长片刚打开时，后半段波形需等待后台分析。动态播放头独立于波形绘图。

## 独立封装

构建脚本和封装脚本分开运行。以下示例使用新路径，重跑须换用其他目录。封装所需的 Xcode 命令行工具包括 otool、install_name_tool、lipo 和 codesign。窗口测试需要桌面会话。

```sh
python3 -B scripts/build-macos.py --smoke
python3 -B scripts/package-macos.py "out/测试 副本/FrameDeck.app" --smoke
python3 -B scripts/test-macos-workflow.py --app "out/测试 副本/FrameDeck.app"
python3 -B scripts/build-macos.py
python3 -B scripts/package-macos.py out/M4/FrameDeck.app --zip
ditto -x -k out/M4/FrameDeck.zip "out/移动 校验"
python3 -B scripts/package-macos.py "out/移动 校验/FrameDeck.app" --verify
python3 -B scripts/test-macos.py --decode-only --app "out/移动 校验/FrameDeck.app" \
    --ffmpeg "out/移动 校验/FrameDeck.app/Contents/MacOS/Tools/ffmpeg"
```

[封装脚本](../scripts/package-macos.py)扫描 app/ 的 QML 导入，收集 Qt Basic 与必需插件，递归处理主程序、监督程序、FFmpeg、ffprobe、各插件与框架的 Mach-O 加载命令。保留 arm64，非系统依赖改用相对加载路径，移除开发路径并从内到外做本地临时签名。`--verify` 核查依赖清单、最低系统版本、符号链接、测试入口和严格签名。测试版需要显式加 `--smoke`，不可用该脚本将它打成普通 ZIP。独立包只需整体复制 .app，不要单独移动 Contents 下的文件。

Qt 框架从项目内的 Qt SDK 收集。Sparkle 仅在构建时指定公钥才收集，按固定框架布局签署嵌套工具及服务。其他动态库使用 `@rpath` 时，脚本按引用方的 `LC_RPATH` 顺序查找，按原库位置展开 `@loader_path`。只接受实际位于 `.deps/macos/prefix/lib` 或 `/opt/homebrew` 下的文件。例如 FreeType 间接使用的 Brotli 会随应用一起复制。遇到 `Unknown dependency` 时，可用 `otool -L` 和 `otool -l` 核对报错库的依赖与搜索路径，再重新封装。

本次最低版本由开发机和库共同决定，为 macOS 27.2。换 Mac 还要核对操作系统和架构。0.7.0 的窗口脚本使用独立测试包。普通包另做解压、解码、启动和[原生目录选择与导出验证](#正式版偏好复核)。没有用第二台干净设备验证。公开发布前需另做全部依赖许可与对应源码核查、Developer ID 签名、公证和跨机验证。
