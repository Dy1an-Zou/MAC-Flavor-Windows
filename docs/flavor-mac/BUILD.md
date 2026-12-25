[简体中文更新记录](CHANGELOG.zh-CN.md) · [English release notes](CHANGELOG.en.md)

# MAC-Flavor Windows

新版源码在 `flavor-mac` 分支。`main` 保留上游程序和双语介绍。下面的构建命令仅适用于更名后的源码。要复现之前的版本，请按 [Preview 2 原构建说明](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/flavormac-0.1.46-preview.2/docs/flavor-mac/BUILD.md) 操作。

Build the renamed app from `flavor-mac`. The `main` branch preserves the upstream application and bilingual tour. Use the [original Preview 2 build guide](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/flavormac-0.1.46-preview.2/docs/flavor-mac/BUILD.md) to reproduce the older release.

## 准备环境 · Prerequisites

Windows x64 · Git · Rust MSVC (`rust-toolchain.toml`) · Visual Studio C++ Build Tools · Windows SDK · Node.js · pnpm · WebView2 Runtime

## 构建 · Build

在 PowerShell 里进入一个新的工作目录。先构建设置页，再编译程序坞、设置程序和窗口动画组件。

Start in a fresh directory in PowerShell. Build the Settings frontend first so Tauri can embed it in the executable.

```powershell
git clone --branch flavor-mac --depth 1 https://github.com/Dy1an-Zou/MAC-Flavor-Windows.git MAC-Flavor-Windows
Set-Location MAC-Flavor-Windows
Push-Location apps/settings
pnpm install --frozen-lockfile
pnpm build
Pop-Location
cargo build --release --locked -p mac-flavor-windows -p mac-flavor-windows-settings -p mac-flavor-windows-hook
```

将下面三个文件从 Cargo 的 `release` 目录复制到同一文件夹。退出已运行的 Muelle 后启动 `mac-flavor-windows.exe`。程序使用 `%APPDATA%\Muelle` 下的偏好设置。更新与还原方法见[更新记录](CHANGELOG.zh-CN.md)。

Copy these three files from Cargo's `release` directory into the same folder. Quit any running copy of Muelle before starting `mac-flavor-windows.exe`. Both editions read preferences from `%APPDATA%\Muelle`. See the [release notes](CHANGELOG.en.md) for updates and rollback.

| 文件 · File | 用途 · Purpose |
| --- | --- |
| `mac-flavor-windows.exe` | 程序坞和菜单栏 · Dock and menu bar |
| `mac-flavor-windows-settings.exe` | 设置窗口 · Settings |
| `mac_flavor_windows_hook.dll` | 最小化动画 · Minimize animation |
## 本地安装包 · Local installer

在 Windows x64 上运行下面的命令。它使用刚编译好的三个文件生成当前用户的 NSIS 安装包。运行安装器前，请先退出旧版，并确认只给要使用的版本打开自动启动。

On Windows x64, package the three release binaries into a per-user NSIS installer. Close the old dock first. Leave automatic startup enabled for only the version you intend to use.

```powershell
$release = Join-Path ((cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory) 'release'
Push-Location apps/settings
pnpm run test:installer
pnpm run bundle:windows $release
Pop-Location
```

这条命令生成未签名的本地安装包。静默部署时，`/S /NOLAUNCH` 只安装文件和快捷方式，保留自动启动偏好。卸载不会清理旧版共用的配置与恢复备份。

This produces an unsigned local build. For unattended staging, `/S /NOLAUNCH` installs the files and shortcut without launching the dock or changing the login preference. Uninstall keeps the shared profile and recovery backups.

## 兼容性 · Compatibility

配置继续保存在 `%APPDATA%\Muelle`，缓存沿用 `%LOCALAPPDATA%\Muelle`。不要同时运行两个版本。开发者可以用 `MUELLE_DISABLE_HIVE=1` 关闭蜂群观察。部分安装、签名和 WinGet 脚本里仍有上游标识，本项目提供的便携包不使用 WinGet 发布流程。

Both editions share preferences and caches. Run only one at a time. Set `MUELLE_DISABLE_HIVE=1` to disable the Hive reader. The portable build does not use the legacy WinGet or signing workflows. [Art credits](hive/README.md) · [MIT](../../LICENSE)
