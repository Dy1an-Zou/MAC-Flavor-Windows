[简体中文更新记录](CHANGELOG.zh-CN.md) · [English release notes](CHANGELOG.en.md)

# MAC-Flavor Windows

本页对应 **0.2.0-alpha.2** 的 Windows x64 便携包。只想使用程序，可以直接[下载 ZIP](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.2)。发布包未签名，不含安装器。本版只重新编译了主程序。设置程序沿用 alpha.1 便携包中经过 SHA-256 核对的原文件。下方命令按版本标签取源码，完整构建两个程序。要跟进开发，把标签换成 `flavor-mac`。`main` 保留上游程序和双语介绍。复现旧版请看 [Preview 2 原构建说明](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/flavormac-0.1.46-preview.2/docs/flavor-mac/BUILD.md)。

For **0.2.0-alpha.2**, you can [download the unsigned Windows x64 portable ZIP](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.2) without building an installer. Only the Dock was rebuilt for this ZIP. The unchanged Settings executable comes from the alpha.1 portable ZIP and was checked against its SHA-256 digest. The commands below check out the release tag and rebuild both applications. Substitute `flavor-mac` for the latest development sources. The `main` branch preserves the upstream application and bilingual tour. Use the [original Preview 2 build guide](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/flavormac-0.1.46-preview.2/docs/flavor-mac/BUILD.md) to reproduce the older release.

## 准备环境 · Prerequisites

Windows x64 · Git · Rust MSVC (`rust-toolchain.toml`) · Visual Studio C++ Build Tools · Windows SDK · Node.js x64 (Vite 7) · pnpm · WebView2 Runtime

## 构建 · Build

在 PowerShell 里进入一个新的工作目录。先构建设置页，再编译程序坞、设置程序。

Start in a fresh directory in PowerShell. Build the Settings frontend first so Tauri can embed it in the executable.

```powershell
git clone --branch mac-flavor-windows-0.2.0-alpha.2 --depth 1 https://github.com/Dy1an-Zou/MAC-Flavor-Windows.git MAC-Flavor-Windows
Set-Location MAC-Flavor-Windows
Push-Location apps/settings
pnpm install --frozen-lockfile
pnpm build
Pop-Location
cargo build --release --locked -p mac-flavor-windows -p mac-flavor-windows-settings
$release = Join-Path ((cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory) 'release'
Write-Output $release
```

从上面输出的 `release` 目录把下面两个文件复制到同一个新文件夹。退出已运行的 Muelle 或 MAC-Flavor Windows 和设置窗口，备份共用的 `%APPDATA%\Muelle`，启动 `mac-flavor-windows.exe`。窗口动画使用进程外事件通知，不需要旧版的窗口动画 DLL。[更新与回退](CHANGELOG.zh-CN.md#alpha-2)

Copy the two files below from the printed `release` directory to the same fresh folder. Quit Muelle or MAC-Flavor Windows and Settings, back up the shared `%APPDATA%\Muelle` folder, then start `mac-flavor-windows.exe`. Window animations use out-of-process event notifications. Leave the old animation DLL behind. [Upgrade and rollback](CHANGELOG.en.md#alpha-2)

| 文件 · File | 用途 · Purpose |
| --- | --- |
| `mac-flavor-windows.exe` | 程序坞和菜单栏 · Dock and menu bar |
| `mac-flavor-windows-settings.exe` | 设置窗口 · Settings |

## 本地安装包 · Local installer

这一步可选，发布的便携 ZIP 不含安装器。需要本地安装器时，在仓库根目录执行下面的命令。检查脚本需要 PowerShell 7（`pwsh`）。打包脚本使用刚编译的两个文件生成当前用户的 NSIS 安装包。运行安装器前退出旧版，只给要使用的版本开启自动启动。

This optional step is separate from the published portable ZIP. From the repository root, run the checks with PowerShell 7 (`pwsh`), then package the two release binaries into a per-user NSIS installer. Close the old dock first. Leave automatic startup enabled for only the version you intend to use.

```powershell
$release = Join-Path ((cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory) 'release'
Push-Location apps/settings
pnpm run test:installer
pnpm run bundle:windows $release
Pop-Location
```

以下参数仅适用于这个未签名的本地安装包。静默部署时，`/S /NOLAUNCH` 只安装文件和快捷方式，保留自动启动偏好。卸载不会清理旧版共用的配置与恢复备份。

This produces an unsigned local build. For unattended staging, `/S /NOLAUNCH` installs the files and shortcut without launching the dock or changing the login preference. Uninstall keeps the shared profile and recovery backups.

## 兼容性 · Compatibility

配置继续保存在 `%APPDATA%\Muelle`，缓存沿用 `%LOCALAPPDATA%\Muelle`。不要同时运行两个版本。启动前设置 `MUELLE_DISABLE_HIVE=1` 可关闭蜂群观察。AI 额度查询有独立开关。部分安装、签名和 WinGet 脚本里仍有上游标识，本项目提供的便携包不使用 WinGet 发布流程。

Both editions share preferences and caches. Run only one at a time. Set `MUELLE_DISABLE_HIVE=1` before starting the dock to disable the Hive reader. Quota checks have their own setting. The portable build does not use the legacy WinGet or signing workflows. [Art credits](hive/README.md) · [MIT](../../LICENSE)
