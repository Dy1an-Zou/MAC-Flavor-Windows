[简体中文更新记录](CHANGELOG.zh-CN.md) · [English release notes](CHANGELOG.en.md)

# MAC-Flavor Windows

**0.2.0-alpha.3** 同时发布 [Windows x64 安装包](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64-setup.exe)和[便携 ZIP](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64.zip)。两个包均未签名，使用同一次编译的程序坞和设置程序。下方命令取本版标签，开发分支为 `flavor-mac`。`main` 保留上游程序及双语首页。

**0.2.0-alpha.3** ships an unsigned [Windows x64 installer](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64-setup.exe) and [portable ZIP](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64.zip). Both contain the same two newly compiled executables. Use the tag below to build this release or `flavor-mac` for development. The `main` branch retains the upstream application and bilingual overview.

## 准备环境 · Prerequisites

Windows x64 · Git · Rust MSVC (`rust-toolchain.toml`) · Visual Studio C++ Build Tools · Windows SDK · Node.js x64 (Vite 7) · pnpm · WebView2 Runtime

## 构建 · Build

在 PowerShell 里进入一个新的工作目录。先构建设置页，再编译程序坞、设置程序。

Start in a fresh directory in PowerShell. Build the Settings frontend first so Tauri can embed it in the executable.

```powershell
git clone --branch mac-flavor-windows-0.2.0-alpha.3 --depth 1 https://github.com/Dy1an-Zou/MAC-Flavor-Windows.git MAC-Flavor-Windows
Set-Location MAC-Flavor-Windows
Push-Location apps/settings
pnpm install --frozen-lockfile
pnpm run verify
Pop-Location
cargo build --release --locked -p mac-flavor-windows -p mac-flavor-windows-settings
$release = Join-Path ((cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory) 'release'
Write-Output $release
```

从上面输出的 `release` 目录把下面两个文件复制到同一个新文件夹。退出已运行的 Muelle 或 MAC-Flavor Windows 和设置窗口，备份共用的 `%APPDATA%\Muelle`，启动 `mac-flavor-windows.exe`。窗口动画使用进程外事件通知，不需要旧版的窗口动画 DLL。[更新与回退](CHANGELOG.zh-CN.md#alpha-3)

Copy the two files below from the printed `release` directory to the same fresh folder. Quit Muelle or MAC-Flavor Windows and Settings, back up the shared `%APPDATA%\Muelle` folder, then start `mac-flavor-windows.exe`. Window animations use out-of-process event notifications. Leave the old animation DLL behind. [Upgrade and rollback](CHANGELOG.en.md#alpha-3)

| 文件 · File | 用途 · Purpose |
| --- | --- |
| `mac-flavor-windows.exe` | 程序坞和菜单栏 · Dock and menu bar |
| `mac-flavor-windows-settings.exe` | 设置窗口 · Settings |

## 安装包 · Installer

从仓库根目录使用 PowerShell 7 运行安装器检查并打包。运行隐私页检查需要 NSIS，可使用 Tauri 缓存的版本或把 `makensis` 加入 PATH。打包命令生成当前用户的安装器，不会安装程序。安装前退出旧版。

From the repository root, use PowerShell 7 to check the installer and create a per-user package. The privacy fixture needs NSIS in Tauri’s cache or `makensis` on PATH. Packaging leaves the current installation alone. Quit the previous version before running the installer.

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

配置继续保存在 `%APPDATA%\Muelle`，缓存沿用 `%LOCALAPPDATA%\Muelle`。不要同时运行两个版本。启动前设置 `MUELLE_DISABLE_HIVE=1` 可关闭蜂群观察。AI 额度查询有独立开关。部分安装、签名和 WinGet 脚本里仍有上游标识，本次发布的 EXE 和 ZIP 均不通过 WinGet 分发。

Both editions share preferences and caches. Run only one at a time. Set `MUELLE_DISABLE_HIVE=1` before starting the dock to disable the Hive reader. Quota checks have their own setting. Both packages are distributed outside the legacy WinGet and signing workflows. [Art credits](hive/README.md) · [MIT](../../LICENSE)

<a id="replay"></a>
## 重现主页数字 · Replay the homepage checks

在 Windows x64 交互式图形会话中从仓库根目录执行。像素比对只采集测试创建的离屏画面，需要可用的 Windows 图形捕获和合成支持。计数使用测试构建，不代表整机性能。

Run from the repository root in a Windows x64 graphics session. The pixel comparison captures only detached test surfaces and needs Windows composition and graphics capture support. The counts come from test builds and measure specific operations.

```powershell
cargo test --locked -p mac-flavor-windows --bin mac-flavor-windows mfw4_visible_pixels_1000_hidden_bar_updates_match_forced_full -- --ignored --nocapture --test-threads=1
cargo test --locked -p mac-flavor-windows --bin mac-flavor-windows mfw7_all_24_trajectories_match_every_property_and_hit -- --nocapture --test-threads=1
```

看第一条里的 `baseline_full=1000 local=1000 full=0`。第二条取 `slots=24 scale=1 sweep`，对 240 帧累计。位置、大小和透明度合计 2,376 + 1,414 + 24 = 3,814 次，旧路径为 24 × 240 × 3 = 17,280 次。其他尺寸和动作的结果分别列出。

Look for `baseline_full=1000 local=1000 full=0` in the first run. In the second, use `slots=24 scale=1 sweep`. Across 240 frames the new loop wrote position, size and opacity 2,376 + 1,414 + 24 = 3,814 times. The old loop issued 24 × 240 × 3 = 17,280 writes. Other icon counts and motions appear separately.

### 单独测一次属性提交 · Isolated setter timings

另一组离屏实测只计时提交属性的循环，包含新版比较开销。10 个图标 × 4 档缩放 × 底、左、右 3 个方位，每组 240 帧，合计 2,880 对帧。每帧交替两种方法的先后次序。这个样本的总耗时下降 28.5%，不含布局、合成和屏幕呈现。P95 的变化小于中位数的变化。

This separate offscreen check times the property loop, including comparison costs. Ten icons, four scaling factors, three Dock positions and 240 frames per group yield 2,880 frame pairs. The two methods alternate which runs first. Total time dropped 28.5% in this sample. The timing excludes layout, composition and presentation. The P95 changed less than the median.

| 写法 · Method | 合计 · Total | 中位数 · Median | P95 |
| --- | ---: | ---: | ---: |
| 逐项提交 · Full | 8.6971 ms | 2.3 µs | 12.9 µs |
| 只提交变化项 · Changed only | 6.2182 ms | 1.3 µs | 12.6 µs |

```powershell
cargo test --locked -p mac-flavor-windows --bin mac-flavor-windows mfw7_native_scene_matches_full_setters_across_drag_reorder_and_rebuild -- --ignored --nocapture --test-threads=1
```
