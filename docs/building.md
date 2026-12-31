# 构建、测试与发布

## macOS · Apple Silicon

Apple Silicon 的播放、剪辑和恢复验证见[本地构建与测试](macos.md)。开发构建依赖本机动态库。完成普通构建后可用 `python3 -B scripts/package-macos.py out/macOS/FrameDeck.app --zip` 生成本地 arm64 应用和 ZIP，目标路径必须尚未使用。当前发布流程仅生成 Windows 绿色包。

## Windows 构建环境

使用 Windows x64 和 PowerShell 7，从仓库根目录执行命令。安装 Visual Studio 2022 的「使用 C++ 的桌面开发」工作负载、MSVC v143、Windows SDK 和 C++ CMake 工具，需要 CMake 3.24 或更高版本、Ninja、Git、Python 3.12（含 pip）、curl、tar 及安装在默认位置的 7-Zip。运行窗口和交互测试需要 OpenGL。

```powershell
./scripts/setup.ps1
./scripts/build.ps1
./scripts/run.ps1
```

- 首次运行下载依赖，目录为 `.deps`。设置仅对当前进程生效，无需全局安装 Rust、Qt、mpv 或 FFmpeg。开发者依赖和固定版本见[组件表](dependencies.md)。
- `env.ps1` 通过 vswhere 选择 VS 2022，设置当前 PowerShell 会话的工具目录。执行 Cargo 和媒体脚本前重新载入它。
- `build.ps1` 默认生成不带测试入口的 Release 程序。开发目录依赖当前环境。分发只使用完整绿色包。
- 网络中断后重新执行 setup。若哈希不匹配，先核对来源并移走对应下载缓存，不能跳过校验。切换 SDK 或仓库位置时建议从新的工作目录重新构建。

## Windows 开发回归

```powershell
. ./scripts/env.ps1
python ./scripts/check-project.py
cargo fmt --all -- --check
cargo clippy --release --locked --workspace --all-targets -- -D warnings
cargo test --locked -p framedeck-core -- --test-threads=2
```

检查脚本使用 Git 的跟踪文件清单。在 Git 工作副本执行，新文档和测试要先加入索引。完整回归命令、专用素材与判定依据见[测试入口](qa-evidence.md)。默认 Rust 回归不需要显卡编码。额外 4 项中，播放器解码需要下列 FrameDeck-Test 目录，另 3 项使用 `test-media.ps1 -Large` 生成的 4K 文件，要求可用 NVENC 和超过 8 GiB 可用空间。

```powershell
./scripts/build.ps1 -Smoke
./scripts/stage.ps1 -Name FrameDeck-Test
python -B scripts/test-windows-editor.py
cargo test --locked -p framedeck-core --test decoder -- --ignored
./scripts/smoke-library.ps1 -Staged -Name FrameDeck-Test
./scripts/smoke-library.ps1 -Staged -Name FrameDeck-Test -TasksOnly
./scripts/smoke-library.ps1 -Staged -Name FrameDeck-Test -PrecisionOnly
./scripts/smoke-library.ps1 -Staged -Name FrameDeck-Test -FormatsOnly
```

这些测试会打开独立窗口。快捷键测试需要窗口保持前台；日志中出现 `active=0` 时请在窗口不受打扰的桌面复测。任务恢复测试会中断自己的测试进程。使用隔离数据与合成视频，不要传入个人资料。

`test-windows-editor.py` 使用新建的 `build/editor-*` 目录。`--only switching` 测量换片期间的界面位移；`--only timeline` 检查胶片、悬停、全屏、变帧率和长音轨；`--only preferences` 跨进程检查设置、导出原速及音轨；`--only updates` 模拟混合平台发布及损坏文件。仅显式传入 `--online` 时测试手动 HTTPS 请求。可设置 `QT_SCALE_FACTOR` 复测缩放。Windows 构建脚本通过 `FrameDeckArt` 和 `scripts/practice_clip.py` 生成 12 秒样片，包内唯一允许的视频路径为 `Tools/FrameDeck-demo.mp4`。

## Windows 绿色包

```powershell
./scripts/portable.ps1
$zip = (Get-ChildItem out/FrameDeck-*-win64-portable.zip | Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName
python ./scripts/check-release.py $zip
./scripts/test-portable.ps1 -Archive $zip
./scripts/test-portable.ps1 -Archive $zip -WebmSource
```

另行验证迁移时，可对两个受信任的本地发行包执行 `./scripts/test-portable.ps1 -Archive $zip -PreviousArchive out/FrameDeck-0.6.0-win64-portable.zip`。脚本会分别解压，运行旧版建立合成目录记录，复制旧 Data 后用新版恢复，最后检查旧包可独立回退。

打包会重新关闭测试驱动，按清单复制程序、运行库、许可文件及媒体工具。输出为 `out/FrameDeck-<版本>-win64-portable.zip` 和同名 `.sha256`。仅对受信任的 ZIP 运行验收脚本，它会运行解压后的程序。检查摘要可用 `Get-FileHash -Algorithm SHA256 -LiteralPath $zip`，与同版本摘要文件首列核对。

- `check-release.py` 核对摘要、清单覆盖范围、临时文件、构建路径和内嵌许可压缩包，并在隔离 PATH 下用包内媒体工具生成和解码样片。
- `test-portable.ps1` 使用临时目录检查真实窗口、加载的 DLL、目录迁移、只读、双开、缺件、快剪与精剪。需要具备图形能力的交互桌面。运行期间让测试窗口保持前台，锁屏或焦点被抢占时按环境阻塞处理，恢复后重测。
- 需要 Windows Sandbox 时，给打包命令加 `-Sandbox`。生成的 .wsb 含当前机器路径，只能留在本地。全新系统断网、不同显卡和系统剪贴板等场景另见[人工点检](qa-cases.md)。

## macOS 发布

Mac 版通过[本地发布脚本](macos-release.md)核验 DMG 和更新清单。标签采用 `macos-vX.Y.Z`，与下方的 Windows 工作流分开。默认只进行本地检查，维护者可明确选择签名和创建草稿。

## GitHub Actions

[Windows 工作流](../.github/workflows/windows.yml) 在合入 main、向 main 发起 PR、手动触发或推送 v 开头的标签时执行。在 Windows 托管环境从仓库源码生成 ZIP，执行项目检查、格式检查、Clippy、常规核心测试和压缩包核验。运行环境不保证具备交互桌面或硬件编码器，窗口、播放器备用解码和专用硬件回归需另外执行。

| 触发 | 输出与权限 |
| --- | --- |
| PR | 只读构建与检查，不上传产物、不发布 |
| main 或手动运行 | 保留 ZIP 和摘要 7 天，不创建 Release |
| 推送与 CMake 版本完全相符的 vX.Y.Z 标签 | 构建成功后由独立发布任务重新核对摘要，使用该任务的 GITHUB_TOKEN 创建预发布 |

维护者更新 CMake 项目版本、版本记录及测试说明后，在同一提交完成手动验收。确认第三方源码入口与发行文件吻合，再从该提交推送版本标签。使用普通轻量标签可避免引入额外的标签签名人信息。已发布的版本不要原地覆盖。

工作流不需要个人令牌。只有发布任务具有仓库内容写权限，该任务不检出源码、不执行构建脚本。禁止把整个 out、日志、机器配置、样片、Data 或离线沙盒目录作为附件。
