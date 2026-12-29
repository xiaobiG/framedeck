# Mac 安装包与 GitHub Releases

[构建环境](macos.md) · [用户设置](configuration.md#mac-软件更新) · [依赖清单](dependencies.md) · [安全说明](../SECURITY.md)

| 目标 | 构建与检查 | 对外操作 |
| --- | --- | --- |
| 本机安装 | 普通 Release、临时签名、手动下载更新 | 首次准备依赖需要联网。生成和核验本地 DMG 不上传文件 |
| 本地检查 | `release-macos.py` 默认验证普通包并生成 `notes.md` | 不使用钥匙串，不访问 GitHub，不创建标签 |
| 签名更新 | 含 Sparkle 公钥的 Release，加 `--sign` 签署最终 DMG 和更新清单 | 使用已有的本机钥匙串签名项。单独使用此参数不上传 |
| 创建草稿 | 另加 `--draft`，需已签名、公证、装订的应用和映像，以及对应的远端标签 | 将 DMG、摘要、签名清单和说明上传为 GitHub 草稿。公开发布由维护者另行操作 |

## 本地制作和复核

在仓库根目录运行。先按[构建说明](macos.md)准备依赖。DMG 工具需要 macOS 14 以上和 Python 3.11 以上。所有输出使用新路径，避免覆盖上一份安装包。

```sh
python3 -B scripts/build-macos.py
python3 -B scripts/package-macos.py out/local/FrameDeck.app
python3 -B scripts/dmg-macos.py out/local/FrameDeck.app --output out/local
python3 -B scripts/dmg-macos.py out/local/FrameDeck.app --output out/local --verify
python3 -B scripts/test-macos-release.py -v
python3 -B scripts/release-macos.py out/local/FrameDeck.app --artifacts out/local --output out/review
```

[DMG 脚本](../scripts/dmg-macos.py)按包内版本命名映像。生成后只读挂载，检查可见项目、应用程序链接、图标坐标、背景、严格代码签名、依赖及逐文件内容。单独使用 `--verify` 先检查同目录的 SHA-256 文件，还需要本机已缓存的构建依赖。核验成功后会弹出映像。在存放 DMG 的目录也可用 `shasum -a 256 -c FrameDeck-0.8.0-macOS-arm64.dmg.sha256` 复核下载。

安装前退出旧版并保留备份。打开 DMG，将左侧 FrameDeck 拖入右侧「应用程序」。从「应用程序」启动。留意 macOS 对未经公证软件的提示，不要关闭系统安全保护。升级和回退前分别备份[数据、原片与成品](configuration.md#数据文件和覆盖路径)。

## 在本地验证更新组件

[更新组件启动测试](../scripts/test-macos-sparkle.py)使用安装包内的 Sparkle、实际的 [Mac 更新代码](../app/updates.mm)和独立的临时应用标识。它验证框架能启动、默认不检查也不下载，且没有退回普通检查模式。不申请签名身份，不访问登录钥匙串，不执行升级。

在准备好 SDK 的仓库内运行。以下随机值只用于检验公钥字段和初始化路径，没有对应的发行私钥。测试包不可安装或发布。测试结束后执行普通构建以清除测试配置。

```sh
python3 -B scripts/build-macos.py --sparkle-public-key "$(openssl rand -base64 32)"
python3 -B scripts/package-macos.py out/update-test/FrameDeck.app
python3 -B scripts/test-macos-sparkle.py out/update-test/FrameDeck.app
python3 -B scripts/build-macos.py
```

Sparkle 2.11.1 要求启用签名清单时同时开启解压前校验。构建和封装都核对 `SURequireSignedFeed`、`SURequireFeedBundleIdentifier`、`SUVerifyUpdateBeforeExtraction`，并禁用安装器包和解压前密钥轮换。

## 准备可发布版本

以下步骤只用于有发布权限的维护者。按需独立执行。当前仓库未附带证书、签名私钥、公证凭据或正式版更新源文件。

1. 确认 CMake 版本、CHANGELOG、对应源码与许可资料，完成 [Mac 测试](qa-cases.md#pkg)及跨机复测。使用干净检出的提交。脚本仅在构建前后工作树干净且提交一致时写入 `FrameDeckSourceRevision`。
2. 准备 Apple Developer ID Application 身份、保存在本机的 notarytool 配置和 GitHub CLI。私钥与令牌不写入仓库、环境示例或构建日志。若尚无专用 Sparkle 密钥，先确认保管和恢复安排。经授权后仅首次执行以下初始化命令，它会在登录钥匙串中创建密钥。以后沿用同一公钥。

```sh
python3 -B -c 'import sys; sys.path.insert(0, "scripts"); import mac_distribution as m; m.prepare_sparkle()'
.deps/macos/Sparkle-2.11.1/bin/generate_keys --account io.github.xiaobig.FrameDeck
```

3. 在当前终端将 `IDENTITY` 设为本机的完整 Developer ID Application 身份名，将 `NOTARY_PROFILE` 设为已准备的钥匙串配置名称。先读取现有公钥，再从干净源码构建。不要将私钥传给构建命令。

```sh
set -eu
account=io.github.xiaobig.FrameDeck
pub="$(.deps/macos/Sparkle-2.11.1/bin/generate_keys --account "$account" -p)"
python3 -B scripts/build-macos.py --sparkle-public-key "$pub"
app=out/signed/FrameDeck.app
python3 -B scripts/package-macos.py "$app" --identity "$IDENTITY" --zip
```

4. 确认包内许可、源码提供方式和独立系统验收记录。以下步骤会访问 Apple 并提交二进制文件。先公证应用，装订后再制作 DMG。签署并公证 DMG 后字节会改变，必须重新计算摘要，再执行签名清单流程。示例中的版本号需与应用一致。

```sh
xcrun notarytool submit out/signed/FrameDeck.zip --keychain-profile "$NOTARY_PROFILE" --wait
xcrun stapler staple "$app"
xcrun stapler validate "$app"
python3 -B scripts/dmg-macos.py "$app" --output out/signed
image=FrameDeck-0.8.0-macOS-arm64.dmg
codesign --sign "$IDENTITY" --timestamp "out/signed/$image"
xcrun notarytool submit "out/signed/$image" --keychain-profile "$NOTARY_PROFILE" --wait
xcrun stapler staple "out/signed/$image"
xcrun stapler validate "out/signed/$image"
(cd out/signed && shasum -a 256 "$image" > "$image.sha256")
python3 -B scripts/release-macos.py "$app" --artifacts out/signed --output out/signed-review --sign
```

5. [发布脚本](../scripts/release-macos.py)校验包内公钥与账号匹配，用 Sparkle 的 `sign_update` 对 DMG 和 `appcast.xml` 签名并复验。清单指定应用标识、版本、最低系统、下载地址、长度和 Ed25519 签名。不要手改已签名的文件。修改版本或内容后从新目录重新构建。

## GitHub 草稿与发布

- 明确获准对外提交后，为该提交创建远端标签 `macos-vX.Y.Z`。例如 0.8.0 对应 `macos-v0.8.0`。`vX.Y.Z` 保留给 [Windows 自动预发布](building.md#github-actions)。推送 main 不会发布 Mac 包。
- 以下命令会重新签署更新资料，检查 Developer ID、装订凭证、Gatekeeper、远端标签所指提交，然后通过 `gh release create --draft --verify-tag` 创建新草稿。它不创建标签、不覆盖已有版本。上传前确认附件不含个人数据，目标仓库为 `xiaobiG/framedeck`。

```sh
python3 -B scripts/release-macos.py out/signed/FrameDeck.app --artifacts out/signed \
  --output out/draft --sign --draft
```

- 在 GitHub 审核草稿及附件。公开发布时将本次 Mac 正式版设为 Latest。普通版读取 `/releases/latest`，只接受已上传且名称、仓库、标签与架构都匹配的 DMG。Sparkle 使用 [Latest 的更新清单](https://github.com/xiaobiG/framedeck/releases/latest/download/appcast.xml)。这两个入口共享仓库级 Latest，Windows 预发布不占用它。若改用多平台正式版，先调整更新通道。
- 发布后从独立设备重新下载、核验摘要及签名，在旧版测试库实测更新与重启，再验证文件任务保护、设置与续播。若发布有误，暂停更新并发布更高版本的修复包。保留旧版本的校验记录，不原地替换已发布附件。
- 0.8.0 本机已验证普通包、更新查询和带临时测试公钥的框架封装及启动。测试公钥不进入普通包。真实 Developer ID、公证、签名更新安装和 GitHub 发布需要另行验收。
