# 依赖与对应源码

macOS 的依赖与复测条件见[本机构建](macos.md)和[版本清单](../scripts/macos_sdk.py)。0.8.0 的[本地封装脚本](../scripts/package-macos.py)收集 Qt 6.8.3 Basic、Cocoa、图片插件、Qt Network 与 Secure Transport 插件、MpvQt、libmpv、FFmpeg 及它们引用的非系统库。Apple 的 AVFoundation、CoreMedia、VideoToolbox 等由系统提供。波形通过已有媒体工具解码，无需额外音频库。应用包内的 `Contents/Resources/runtime.txt` 仅列出本次实际装入的程序和动态库。Licenses 目录保留了 MpvQt、mpv、libplacebo、libass、FriBidi 和媒体工具的许可资料。公开分发前仍需核对全部传递依赖、对应源码和声明。

## Mac 发行工具

| 组件 | 版本与来源 | 使用范围与许可 |
| --- | --- | --- |
| 磁盘映像 | [dmgbuild 2.0.0](https://pypi.org/project/dmgbuild/2.0.0/)、[ds_store 1.3.4](https://pypi.org/project/ds-store/1.3.4/)、[mac_alias 2.2.4](https://pypi.org/project/mac-alias/2.2.4/) | MIT。仅参与构建和复核，不进入应用。使用 Python 3.11 及以上和 macOS 14 及以上 |
| 可选更新 | [Sparkle 2.11.1 二进制包](https://github.com/sparkle-project/Sparkle/releases/tag/2.11.1) · [对应源码](https://github.com/sparkle-project/Sparkle/tree/2.11.1) | MIT 及随附第三方声明。仅在指定公钥时装入 Sparkle.framework 与辅助程序，同时复制上游 LICENSE 至 `Licenses/Sparkle.txt`。签名工具仅用于维护机 |

[发行工具清单](../scripts/mac_distribution.py)固定每个归档的 SHA-256。首次使用下载到项目内的 `.deps/macos`，不向全局 Python 安装包。普通封装无需 Sparkle。签名、公证和 GitHub CLI 的操作见[发行说明](macos-release.md)。

## Windows 来源

FrameDeck 原创代码采用 [GPL-3.0-or-later](../LICENSE)。已发布版本的应用源码和构建脚本见[发布页](https://github.com/xiaobiG/framedeck/releases)的对应标签。自行构建时应保留所用提交及依赖清单。

本页记录 Windows x64 绿色包的来源和本项目对依赖的处理。应用本身的源码使用发布页同标签的源码归档，构建入口为 [setup.ps1](../scripts/setup.ps1)、[build.ps1](../scripts/build.ps1) 和 [portable.ps1](../scripts/portable.ps1)。包内 Licenses 保留第三方作者与许可声明。

| 组件 | 版本与构建来源 | 源码、修改与声明 |
| --- | --- | --- |
| Qt | 6.8.3，MSVC 2022 x64，动态链接，aqtinstall 3.3.0 | [qtbase、qtdeclarative、qtsvg 和 qttools 源码](https://download.qt.io/archive/qt/6.8/6.8.3/submodules/)，保留 Qt-components.json，参见 [Qt 许可说明](https://doc.qt.io/qt-6/licensing.html)。 |
| MpvQt | [1.2.1 上游源码](https://github.com/KDE/mpvqt/tree/8a4d1ae9d1a1c5c94cd96bccb5330b83c1704b99) | 动态链接。禁用外部 mpvqt.conf，适配 Qt 6.8 日志宏。包内包含修改后的 MpvQt-source.zip、许可文本与[构建脚本](../scripts/mpvqt.ps1)。 |
| libmpv | [上游 Windows 构建](https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261210)，启用 GPL 特性 | [mpv 源码](https://github.com/mpv-player/mpv/tree/afd386480c27e8556e9fdef503a9ca82ab754d4f)、[构建配置和子依赖脚本](https://github.com/shinchiro/mpv-winbuild-cmake/tree/75033c1e5b207aee88d0c44a5839331ba64dfb5d)，包内 mpv-Copyright.txt、mpv-LICENSE.GPL 及 mpv-LICENSE.LGPL。 |
| FFmpeg 与 ffprobe | 独立进程，[Gyan 2024-01-17 完整版](https://github.com/GyanD/codexffmpeg/releases/tag/2024-01-17-git-8e23ebe6f9) | [对应 FFmpeg 源码](https://github.com/FFmpeg/FFmpeg/tree/8e23ebe6f971ec4177be73b453960d83c264b7b5)，包内 FFmpeg-build.txt 列出配置和外部库版本，FFmpeg-LICENSE.txt 为随附许可。见 [FFmpeg 说明](https://ffmpeg.org/legal.html)。 |
| Rust 与 CXX-Qt | Rust 1.101.0、CXX-Qt 0.9.1 与 [Cargo.lock](../Cargo.lock) | [Rust 源码](https://github.com/rust-lang/rust/tree/1.101.0)，锁定的 crates 可通过 cargo vendor --locked 获取。包内 Rust-packages.json 和 Rust-notices.zip 含依赖与声明。SQLite 由 libsqlite3-sys 编译。 |
| 构建辅助 | [ECM 6.15.0](https://download.kde.org/stable/frameworks/6.15/)、[Corrosion](https://github.com/corrosion-rs/corrosion/tree/a1a1aaa057a5da656c06c3d8505b767a4e941709)、[CXX-Qt CMake](https://github.com/KDAB/cxx-qt-cmake/tree/06a121ef560a0b368008ca3de35fb185fe91de21) | 构建时使用，固定版本及校验值见 setup.ps1。 |
| Visual C++ 运行库 | Visual Studio 2022 x64 CRT，版本见 build.json | 从 VS 的可再分发目录取应用本地 DLL，参见[微软清单](https://learn.microsoft.com/en-us/visualstudio/releases/2022/redistribution)。 |

请保留对应源码、构建脚本与许可资料的获取方式。更换第三方二进制前检查编译选项、传递依赖、许可、源码可用性和发行条件。上游项目分别适用自己的授权条款。
