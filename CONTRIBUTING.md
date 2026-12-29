# 参与 FrameDeck 开发

先看[使用说明](README.md)、[配置手册](docs/configuration.md)和[设计矩阵](docs/qa-matrix.md)。项目采用 [GPL-3.0-or-later](LICENSE)，请确认有权按该许可贡献代码和测试素材。涉及安全风险时请先读[安全说明](SECURITY.md)。

## 报告问题

请在 [Issues](https://github.com/xiaobiG/framedeck/issues) 搜索是否已有相同问题。填写复现步骤时尽量让维护者能用内置样片或合成文件重现。

| 建议提供 | 示例 |
| --- | --- |
| 版本和运行环境 | 0.8.0、Apple Silicon、macOS 27.2.1、独立应用 |
| 触发条件 | 在临时列表打开内置片，音量调为 37%，开启静音，退出再打开 |
| 预期与实际 | 预期首段静音且音量为 37%，实际音量回到 100% |
| 编码相关问题 | 容器、画面编码、位深、帧率、音轨、选区时码、任务显示的最终方法 |
| 复测范围 | 对应用例编号、是否仅在硬件加速或某种输出格式下出现 |

不要提交真实媒体、个人目录、数据库、完整日志、签名材料或设备序列号。提供截图前遮盖私人内容，优先使用内置样片。

## 准备改动

1. 从最新的 `main` 创建工作分支。Windows 见[构建与验收](docs/building.md)，Apple Silicon 见[本地构建](docs/macos.md)。只用独立的素材和输出目录测试。
2. 先确认问题对应的[用例](docs/qa-cases.md)和受影响模块。媒体与文件行为放在 `core`，后台任务和 UI 通知放在 `bridge`，交互与平台适配放在 `app`。
3. 让变更聚焦单一行为。Rust 代码按 rustfmt 排版。C++、QML 和 Python 沿用相邻文件的四空格缩进。不要混入大范围格式调整、构建产物、工具链或媒体缓存。
4. 保持源文件只读、同名成品不覆盖、任务提交后参数不变。时间边界按真实显示时间戳处理。不得为提高速度而跳过成品校验。
5. 添加或改变偏好时，记录默认值、合法范围、升级回退和临时模式行为。新增依赖时同步版本、来源、校验值、许可与对应源码，更新[依赖清单](docs/dependencies.md)。

## 选择验证范围

| 改动 | 需要核对 |
| --- | --- |
| 文档与脚本 | 项目清单、相对链接、示例命令及版本号。新增文档须纳入 Git 索引 |
| Rust 核心与桥接 | 格式、Clippy、相关合成媒体测试，必要时跑完整回归 |
| 播放与交互 | 窗口自动化、最小窗口、换片和恢复。修改时间轴时核对导出帧号及声音 |
| 偏好与保存位置 | 用不同进程验证重启、无效配置、第二实例、可写目录和失效目录 |
| 封装 | 用新路径生成实际 ZIP，解压后复验。Windows 检查 DLL、摘要与出片。Mac 检查架构、相对依赖、签名、独立解码与测试入口，发行改动另跑[DMG 与更新检查](docs/macos-release.md) |

在已准备好平台环境的仓库根目录执行。Windows 先运行 `. ./scripts/env.ps1`。Mac 的 PATH 和 CARGO_HOME 见[本机说明](docs/macos.md)。

```sh
git diff --cached --check
python3 -B scripts/check-project.py
cargo fmt --all -- --check
cargo clippy --release --locked --workspace --all-targets -- -D warnings
cargo test --release --locked -p framedeck-core -- --test-threads=2
```

Windows 可用 `python` 代替 `python3`。交互、备用解码和大样片测试有独立条件，见[测试入口](docs/qa-evidence.md)。检查脚本读取索引文件名和工作树内容，提交前请核对有无未暂存差异。

## 提交与评审

- 提交前检查作者身份和公开邮箱。用 `git status --short`、`git diff --cached` 确认仅包含预期文件。
- 在 PR 中说明目的、用户可观察的变化、复现步骤、覆盖的用例以及运行过的命令。分列通过、失败和未验证项。性能对照请给出机器、素材、方法、计时边界和多轮原始数据。
- 界面图片仅使用合成片，核对画面和 PNG 元数据后再提交。不要上传填写过的 QA 表格、偏好、缓存或依赖目录。
- 新增测试时同步[矩阵](docs/qa-matrix.md)、[用例](docs/qa-cases.md)和[证据](docs/qa-evidence.md)。保留历史基线，获得实测证据后再标记通过。面向用户的变更同步更新 [CHANGELOG](CHANGELOG.md)。
- 普通源码推送与发布分开。版本标签会触发 Windows 预发布流程，详见[发布说明](docs/building.md#github-actions)。
