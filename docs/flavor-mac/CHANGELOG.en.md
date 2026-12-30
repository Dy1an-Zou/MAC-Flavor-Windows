[MAC-Flavor Windows home](../../README.en.md) · [简体中文](CHANGELOG.zh-CN.md) · **English**

# MAC-Flavor Windows release notes

[Illustrated Hive Log](updates.en.md) · [This release](#alpha-3) · [Alpha 2](#alpha-2) · [Alpha 1](#alpha-1) · [In development](#unreleased) · [Build instructions](BUILD.md) · [Privacy](PRIVACY.md#english)

<a id="alpha-3"></a>
## 0.2.0-alpha.3 · Xiatiao, hit it!

[EXE installer](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64-setup.exe) · [Portable ZIP](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64.zip) · [Release & SHA-256](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.3) · [Install and roll back](../../README.en.md#install)

- **Setup**　The portable ZIP now has company. The per-user installer supports Simplified Chinese, English, Spanish and French. New profiles can opt out of update checks, AI usage and weather together. Existing preferences carry over.
- **Menu bar**　Clock and input labels can update independently at the same width. Full redraws fell from 1,000 to zero in a paired offscreen replay. All 1,000 frame pairs matched pixel for pixel. Width or layout changes still take the full path.
- **Dock**　Unchanged icon properties stay put. A 240-frame sweep over 24 icons at 100% scaling went from 17,280 position, size and opacity writes to 3,814, a 77.9% drop. Cards check visibility across displays when hiding or returning. [Replay the tests](BUILD.md#replay)
- **Audio**　Right-click the speaker to open the per-app mixer directly. Left-click still lists devices. Apps at zero volume now look silent.
- **Desktop**　Pin a date to your wallpaper, add a quote or accessory battery card, or make a mascot.
- **Antigravity**　Checks prefer the desktop session. The CLI fallback only requests usage and suppresses self-update for that call so the updater does not open a terminal.

This release rebuilds both the Dock and Settings. Both downloads are unsigned Windows x64 community prereleases. Quit the previous version and back up `%APPDATA%\Muelle` first.

<a id="alpha-2"></a>
## 0.2.0-alpha.2 · Under the starry quilt

[Download the Windows x64 portable ZIP](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.2/MAC-Flavor-Windows-0.2.0-alpha.2-windows-x64.zip) · [Release notes and SHA-256](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.2) · [Source for this build](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/mac-flavor-windows-0.2.0-alpha.2)

- Bees can fly in from either side of the menu bar. They dive headfirst under the quilt, turn around underneath and peek out beside the pillow.
- Workers get a green starry quilt and the queen gets a berry-red one. A little bump follows the bee under the covers. The hem stays in place, even when the bee gets up.
- With animations off, the bee appears already asleep. The app keeps its original sprites and follows the bedtime sequence from the [illustrated short](hive/dorm.gif). The bedroom in Life is unchanged.

This is an unsigned Windows x64 portable ZIP. Quit the old build and back up `%APPDATA%\Muelle` before switching. [Setup and rollback](../../README.en.md#install)

<a id="alpha-1"></a>
## 0.2.0-alpha.1 · Public prerelease

[Download the Windows x64 portable ZIP](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.1/MAC-Flavor-Windows-0.2.0-alpha.1-windows-x64.zip) · [Release notes and SHA-256](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.1) · [Source for this build](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/mac-flavor-windows-0.2.0-alpha.1)

The dock and Settings now use the name **MAC-Flavor Windows**. This prerelease comes as an unsigned portable ZIP without an installer. It keeps your preferences, pinned items and cache locations.

### Upgrade or roll back

1. Disable startup at login in the old version. Quit both the dock and Settings. Back up the shared `%APPDATA%\Muelle` folder and keep the old program directory.
2. Check the ZIP’s SHA-256 and extract it to a fresh folder. Keep `mac-flavor-windows.exe` and `mac-flavor-windows-settings.exe` from the same archive together. Run the first file. Settings requires WebView2.
3. Window animations now use out-of-process Windows event notifications. Leave the old animation DLL in the old directory. Enable startup at login for only one version.
4. To roll back, disable startup at login for this version, quit the dock and Settings, then launch the old copy. Restore saved preferences only while both versions are closed.

### Dock and menu bar

- In Liquid Glass, Windows blurs the live background. The dock refracts your local wallpaper at its edges. Turn on **Dock shimmer** to make the highlight follow the pointer.
- Icon tiles have smoother corners, revised padding, highlights and shadows. You can keep the original app icons.
- With default opacity, each end of the Liquid Glass menu bar can choose light or dark text independently based on the wallpaper beneath it. Custom tints and high contrast retain the theme or system colors.
- Control Center cards follow the curve of the outer panel. Borders are lighter, brightness and sound use pill-shaped sliders, and text keeps its proportions as the panel opens.
- Expand App Volume to adjust individual apps. Click an app’s icon to mute or unmute it. Speaker and microphone controls remain independent.
- Tray-only apps no longer take up extra dock slots. Pinned icons stay put. Downloads checks the Windows thumbnail cache first and can generate missing previews from local images in the background.

### Hive Life

- Switch to Life in the Hive panel. Xiaokui can visit Lizi, eat out, stop by the pub or catch a movie. Choose from three designs in each of seven furnishing categories. The room is saved locally in `hive-life.json`.
- Wing colors distinguish visiting bees and member portraits. Workers lose their headgear and the colored strips under their feet. The queen keeps her crown. Workers on the task strip still have blue wings.

### System features and fixes

- Settings → System adds Mac-style banners in the upper right. Recognized text banners use a light or dark frosted preview. The original banner returns as the pointer approaches. Windows retains native replies, media and actions. High contrast, displays without a free right edge and unsupported layouts keep their Windows interface.
- Settings → Menu Bar adds global menus that follow the active app. Move across headings to switch open menus. File Explorer gets a Go menu. The Window menu lists the app’s windows. Narrow screens put extra headings under the ellipsis.
- Settings → System adds optional Mac keyboard shortcuts. Use either Windows key as ⌘ and Alt as ⌥. Press ⌘ Space for search. In File Explorer, ⇧⌘N creates a folder and ⌘I opens Properties. Win+L still locks the computer. The feature starts off.
- File drops respect the requested copy or move and the operations allowed by the source. Ambiguous uninstall entries open Windows settings. Temporarily missing shortcuts no longer dissolve a pinned group.
- Recovery checks the watchdog before hiding the taskbar. The dock renews the reserved area on each display after sleep or an Explorer restart. Genie releases windows that leave its control.
- The wheel reads the current output and preserves mute. Microphone status follows external changes. A cancelled tray gesture cannot activate another icon. Switching libraries releases the previous track.
- Pinned Hive panels stay open on outside clicks. Recent handoffs survive large output. The shared watcher suspends when all displays hide the capsule. Offline quota follows the event time and ignores reset windows.
- Search drops stale results, handles IME replacement and respects calculator parentheses. Import validates before rotating the backup and waits for pending saves.
- Pinned folder lists open beside the clicked icon on secondary screens. A failed pet window creation no longer triggers an immediate retry loop.
- Settings loads languages on demand. Uninstall preserves shared preferences and recovery files.

<a id="unreleased"></a>
<a id="mac-flavor-windows--unreleased"></a>
## In development

Follow the [`flavor-mac` commits](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/commits/flavor-mac/) for ongoing work. See the [release page](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases) for the contents of each download.

---

The file names, animation DLL, update channel and verification results below apply only to their respective historical builds.

## 0.1.46 Preview 2 · December 25, 2026

[Download for Windows x64](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/flavormac-0.1.46-preview.2/Muelle-FlavorMAC-0.1.46-preview.2-windows-x64.zip) · [Release and checksums](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/flavormac-0.1.46-preview.2) · [Source for this build](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/flavormac-0.1.46-preview.2)

### A bed for every bee

![Codex Hive · Gallery illustration](hive/codex-hive.png)

Turn on the menu bar and **Show the island**, leaving space for the meadow. The queen represents the main Codex task. Each worker represents a subtask. A solo task has just the queen. The camera follows one bee while the meadow scrolls behind it. Workers visit the queen to report in, then fly back to work. After delivery, a worker returns to its room, folds its wings and pulls up the quilt.

| What you want to see | How to get there |
| --- | --- |
| Elapsed time and who is busy | Hover over the meadow for the current run, member status and recent handoffs. |
| A different task | Select the task name at the top left or choose 自动选任务 for automatic selection. Changing the view leaves work running. |
| A particular worker | Select a cell or a name. 恢复自动跟拍 returns to automatic tracking. |
| A visit you missed | Pin the panel with 固定. Open 更多记录 for more events. Select a worker to replay its report or delivery. |

The Hive panel currently uses Chinese labels. [Panel](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.1/docs/flavor-mac/hive/panel.png) · [Task picker](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.1/docs/flavor-mac/hive/picker.png) · [Report](hive/report.gif) · [Bedtime](hive/dorm.gif) · [Layered LibreSprite artwork and credits](hive/README.md)

### Local data and motion

- The Hive reads the local Codex index and session files under `CODEX_HOME`, falling back to `%USERPROFILE%\.codex`. It uses read-only access and shows task names, member names, times and event types. It omits message bodies. Task names can be visible during screen sharing.
- One background reader serves all displays. It starts near the end of session files and follows changes. Missing or incompatible data can leave the panel disconnected or waiting for a sync. Changes to Codex’s local format may affect detection.
- Disabling animations in Windows or Muelle keeps a static status. Switching tasks or reconnecting avoids replaying old handoffs. The Hive yields space to other controls on a crowded bar.
- To turn off just the Hive, quit Muelle and run the following from the extracted directory in PowerShell. Quit and launch normally from Explorer to restore it.

```powershell
$env:MUELLE_DISABLE_HIVE = '1'
.\muelle.exe
```

### Tray menus and drag-and-drop

Move icons between the hidden and pinned groups and drag to reorder within either group. Empty groups accept drops. Use the wheel or drag to the edge to scroll a long list. This release fixes context menus losing interaction and accidental clicks at the end of a drag.

### Install, roll back and verify

Settings still displays the upstream version, 0.1.46. Quit Muelle and Settings, back up the shared profile, extract the whole unsigned Windows x64 ZIP to a new folder and run `muelle.exe`. Turn off upstream automatic installation and update checks in existing profiles. To roll back, quit this copy and start the one in your previous folder. The setup steps below still apply.

This package rebuilds `muelle.exe`. The Settings executable and hook DLL match the published Preview 1 files byte for byte. Windows native tests recorded 784 passes, 0 failures and 140 skips. Coverage included local Codex data, offscreen hover interactions, tracking, animation transitions and tray drag-and-drop. Applying the cumulative patch to upstream 0.1.46 reproduced all 184 changed files.

---

## 0.1.46 Preview 1 · December 22, 2026

[Download for Windows x64](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/flavormac-0.1.46-preview.1/Muelle-FlavorMAC-0.1.46-preview.1-windows-x64.zip) · [Release and checksums](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/flavormac-0.1.46-preview.1) · [Source for this build](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/flavormac-0.1.46-preview.1)

This first public preview of 风味MAC is based on [Muelle 0.1.46](https://github.com/crafter-station/Muelle/tree/v0.1.46). The fork lives on the [flavor-mac branch](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/flavor-mac). Settings displays the upstream version number, 0.1.46.

### Drag files straight out of Downloads

Click **Downloads** in the Dock to fan out up to 15 recent files. The newest sits closest to the Dock. Hold a **filename or thumbnail**, drag it into a folder or an app that accepts files, then release. Press `Esc` to cancel. A click still opens the file.

We fixed a bug that interrupted a drag as soon as the pointer left the fan. The fan now gets out of the way while Windows takes over. The drop target and modifier keys determine whether Windows copies, moves or links the file.

### Watch the ring and the bounce

<p align="center"><img src="progress.png" width="480" alt="Left to right, 25%, 65%, paused, error, and unknown progress"></p>

| On the Downloads icon | What it means |
| --- | --- |
| White ring filling clockwise | Windows has a progress value from the browser. It may cover several downloads in that browser. |
| Spinning arc | A download is active, but no reliable percentage is available. This can happen when windows report different values. |
| Yellow or red ring | The browser reports a pause or an error, respectively. |
| One bounce and a smaller rebound | A temporary file got its final name. Canceling a download or copying an ordinary file into Downloads won't trigger a bounce. |

The Dock watches the top level of the Windows Downloads folder for `.crdownload`, `.opdownload`, `.part`, `.partial`, `.download` and `.aria2` files. Saving elsewhere, writing directly to the final filename or deleting a separate marker may leave the Dock without a progress or completion signal. The bounce is suppressed during full-screen use, desktop transitions or when system animations are off.

### Charging status for each device

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="charging-dark.png">
    <img src="charging-light.png" width="324" alt="Chinese example of a charging mouse at 40% and a keyboard at 20% on the same receiver">
  </picture>
</p>

Turn on **Accessory battery** in **Menu bar** settings. When a supported Logitech HID++ device reports that it is charging, a green bolt appears in the menu bar. Click to see **Charging**. A mouse and keyboard can share one receiver and still report separate states. A USB connection alone won't trigger the bolt. The screenshot uses sample data.

### Also in this release

- **AI quota** shows how much you have left. Rearrange menu bar items and adjust speaker and microphone levels separately in Sound.
- **Menu bar icons** use recognizable app names where available. Interact with hidden icons from the menu. One panel groups the mouse and keyboard on a shared receiver.
- **Xiatiao** joins the existing mascots. The cat walks through gaps in the menu bar and sometimes stops to lift weights. We fixed a sideways jump at the edges and when changing poses. Saved characters stay selected.
- **Recycle Bin** opens the Windows Recycle Bin with one click.

### First launch and upgrades

1. This is an unsigned community preview for Windows x64. Quit any running copy of Muelle and its Settings window. Back up `%APPDATA%\Muelle\config.json` if you have one.
2. **Extract the entire ZIP into a new folder** and keep the three binaries together. Run `muelle.exe`. To open Settings directly, run `muelle-settings.exe`. Settings requires the WebView2 Runtime. Keep the original installation intact.
3. If an item is missing, enable **Show Downloads** under **Dock** and **Show the menu bar** under **Menu bar**. The fan uses a horizontal Dock. New profiles start with Xiatiao.
4. **Both editions share your settings.** The built-in updater points to upstream Muelle and could replace this edition. Both update switches start off in new profiles. For an existing profile, turn off **Install automatically** first, then **Check automatically** under **Updates**. Get future builds from [this fork's releases](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases) and switch folders after quitting.
5. To switch back, disable startup for the extracted copy if you enabled it, quit FlavorMAC, then start the original. To restore earlier preferences, restore your backup while both editions are closed.

New profiles inherit Muelle's enabled AI quota and weather options. Quota checks use credentials from signed-in clients to contact their providers. Weather uses online services. You can turn both features off in Settings. The package includes no personal profiles or sign-in data.

### What we verified

On Windows, we dragged a test file with spaces and Chinese characters in its name into a separate process using the same drag implementation. The copy's SHA-256 matched the original. We also checked charging, indeterminate activity, completion and cancellation on the running local build. The fixed percentages, pause and error states above come from offscreen Windows rendering tests. Actual progress reporting varies by browser.

[Build from source](BUILD.md) · [Upstream changelog](../../CHANGELOG.md) · [MIT license](../../LICENSE)
