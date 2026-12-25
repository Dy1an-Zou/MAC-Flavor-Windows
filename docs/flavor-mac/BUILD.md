[简体中文更新记录](CHANGELOG.zh-CN.md) · [Release notes in English](CHANGELOG.en.md)

# 风味MAC · Build from source

**0.1.46-preview.2** · [Windows x64 ZIP](https://github.com/Dy1an-Zou/Muelle/releases/download/flavormac-0.1.46-preview.2/Muelle-FlavorMAC-0.1.46-preview.2-windows-x64.zip) · [Git tag](https://github.com/Dy1an-Zou/Muelle/tree/flavormac-0.1.46-preview.2)

要构建这一版，请检出下方标签。日常开发用 `flavor-mac` 分支，`main` 保留上游程序和双语介绍。上游的安装脚本与 WinGet 发布流程面向原版 Muelle。公开预览包只分发三个运行文件、许可和说明。

Check out the tag below for this preview. The `flavor-mac` branch contains the fork. The `main` branch keeps the upstream application and the bilingual tour. Upstream installer and WinGet scripts target the original Muelle. This ZIP ships three runtime files, the license and documentation.

预览版 2 重新编译了 `muelle.exe`，`muelle-settings.exe` 和 `muelle_hook.dll` 与预览版 1 的公开包逐字节一致。下方命令从源码构建全部三个文件。蜂巢的精灵图直接嵌入程序，运行和构建都无需安装 LibreSprite。[美术来源及分层原稿](hive/README.md)

Preview 2 rebuilds `muelle.exe`. The Settings executable and hook DLL are byte-identical to the Preview 1 downloads. The steps below build all three files from source. The program embeds its Hive sprites. Building and running it requires no LibreSprite installation. [Art credits and layered files](hive/README.md)

## 准备环境 · Prerequisites

Windows x64 · Git · Rust MSVC (`rust-toolchain.toml`) · Visual Studio C++ Build Tools · Windows SDK · Node.js · pnpm · WebView2 Runtime

## 构建 · Build

在 PowerShell 里进入一个新的工作目录。先构建设置页，再编译程序坞、设置程序和窗口动画组件。

Start in a fresh directory in PowerShell. Build the Settings frontend first so Tauri can embed it in the executable.

```powershell
git clone --branch flavormac-0.1.46-preview.2 --depth 1 https://github.com/Dy1an-Zou/Muelle.git Muelle-FlavorMAC
Set-Location Muelle-FlavorMAC
Push-Location apps/settings
pnpm install --frozen-lockfile
pnpm build
Pop-Location
cargo build --release --locked -p muelle -p muelle-settings -p muelle-hook
```

将下面三个文件从 Cargo 的 `release` 目录复制到同一文件夹。退出已运行的 Muelle 后启动 `muelle.exe`。程序使用 `%APPDATA%\Muelle` 下的偏好设置。更新与还原方法见[更新记录](CHANGELOG.zh-CN.md)。

Copy these three files from Cargo's `release` directory into the same folder. Quit any running copy of Muelle before starting `muelle.exe`. Both editions read preferences from `%APPDATA%\Muelle`. See the [release notes](CHANGELOG.en.md) for updates and rollback.

| 文件 · File | 用途 · Purpose |
| --- | --- |
| `muelle.exe` | 程序坞和菜单栏 · Dock and menu bar |
| `muelle-settings.exe` | 设置窗口 · Settings |
| `muelle_hook.dll` | 最小化动画 · Minimize animation |

## 可选源码补丁 · Optional source patch

已经有上游 0.1.46 的干净检出时，可以用[源码补丁](https://github.com/Dy1an-Zou/Muelle/releases/download/flavormac-0.1.46-preview.2/Muelle-FlavorMAC-0.1.46-preview.2-from-v0.1.46.patch)替代上面的克隆步骤。它包含应用改动和测试，不包含介绍页与下载包。把补丁放在源码目录的上一级。请核对基线，先检查可否应用，再应用一次。请勿对风味MAC 分支重复打补丁。

If you already have a clean checkout of upstream 0.1.46, you can use the [source patch](https://github.com/Dy1an-Zou/Muelle/releases/download/flavormac-0.1.46-preview.2/Muelle-FlavorMAC-0.1.46-preview.2-from-v0.1.46.patch) instead of cloning the tag. It includes application changes and tests. The tour and binaries are separate. Save the patch one directory above the checkout. Run the commands below from the checkout root. Skip this step on the FlavorMAC branch.

```powershell
if ((git rev-parse HEAD) -ne "163475836f1905cfc0cbb725d06813cb2a1b46d6" -or (git status --porcelain)) { throw "Expected a clean upstream v0.1.46 checkout" }
$patch = "..\Muelle-FlavorMAC-0.1.46-preview.2-from-v0.1.46.patch"
git apply --check $patch
if ($LASTEXITCODE -eq 0) { git apply $patch }
```

## 检查 · Checks

```powershell
cargo test --config profile.test.debug=0 --locked -p muelle -p muelle-shell -p muelle-config -p muelle-search --lib --bin muelle --features muelle/motion-lab -- --test-threads=1
```

公开构建用 Rust 的 `--remap-path-prefix` 替换用户目录、源码目录和构建目录，用 MSVC 的 `/DEBUG:NONE` 关闭链接调试信息。原生 C 依赖使用 clang-cl 的路径映射。重新编译时，工具链、路径和时间戳可能改变二进制哈希。发布页上的 SHA-256 用于校验下载到的压缩包。

The published build uses Rust's `--remap-path-prefix` for home, source and target directories and MSVC's `/DEBUG:NONE` to omit linker debug data. The native C dependency uses clang-cl file prefix mapping. Local toolchains, paths and timestamps can change the binary hash. The published SHA-256 verifies the downloadable ZIP.

`scripts/local` 是本地补丁模板，依赖单独生成的校验值和文件，不用于安装这个 ZIP。`scripts/local` contains local patch templates that require separate payloads and hashes. They are not part of the ZIP installation.

[MIT · Muelle contributors](../../LICENSE)
