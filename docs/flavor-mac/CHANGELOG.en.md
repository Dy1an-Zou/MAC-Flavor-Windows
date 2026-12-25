[MAC-Flavor Windows home](../../README.en.md) · [简体中文](CHANGELOG.zh-CN.md) · **English**

# MAC-Flavor Windows release notes

<a id="unreleased"></a>
## MAC-Flavor Windows · Unreleased

The dock, Settings, minimize hook and GitHub project now use MAC-Flavor Windows. The existing preference and cache folders stay in place. Quit the old dock before switching. Keep the three matching binaries together. [Build instructions](BUILD.md)

- File drops respect the requested copy or move and the operations allowed by the source. Ambiguous uninstall entries open Windows settings. Temporarily missing shortcuts no longer dissolve a pinned group.
- Recovery checks the watchdog before hiding the taskbar. The dock renews the reserved area on each display after sleep or an Explorer restart. Genie releases windows that leave its control.
- The wheel reads the current output and preserves mute. Microphone status follows external changes. A cancelled tray gesture cannot activate another icon. Switching libraries releases the previous track.
- Pinned Hive panels stay open on outside clicks. Recent handoffs survive large output. The shared watcher suspends when all displays hide the capsule. Offline quota follows the event time and ignores reset windows.
- Search drops stale results, handles IME replacement and respects calculator parentheses. Import validates before rotating the backup and waits for pending saves.
- Pinned folder lists open beside the clicked icon on secondary screens. A failed pet window creation no longer triggers an immediate retry loop.
- Settings loads languages on demand. Uninstall preserves shared preferences and recovery files.

## 0.1.46 Preview 2 · December 25, 2026

[Download for Windows x64](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/flavormac-0.1.46-preview.2/Muelle-FlavorMAC-0.1.46-preview.2-windows-x64.zip) · [Release and checksums](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/flavormac-0.1.46-preview.2) · [Source for this build](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/flavormac-0.1.46-preview.2)

### A bed for every bee

![Now with Codex Hive](hive/codex-hive.png)

Turn on the menu bar and **Show the island**, leaving space for the meadow. The queen represents the main Codex task. Each worker represents a subtask. A solo task has just the queen. The camera follows one bee while the meadow scrolls behind it. Workers visit the queen to report in, then fly back to work. After delivery, a worker returns to its room, folds its wings and pulls up the quilt.

| What you want to see | How to get there |
| --- | --- |
| Elapsed time and who is busy | Hover over the meadow for the current run, member status and recent handoffs. |
| A different task | Select the task name at the top left or choose 自动选任务 for automatic selection. Changing the view leaves work running. |
| A particular worker | Select a cell or a name. 恢复自动跟拍 returns to automatic tracking. |
| A visit you missed | Pin the panel with 固定. Open 更多记录 for more events. Select a worker to replay its report or delivery. |

The Hive panel currently uses Chinese labels. [Panel](hive/panel.png) · [Task picker](hive/picker.png) · [Report](hive/report.gif) · [Bedtime](hive/dorm.gif) · [Layered LibreSprite artwork and credits](hive/README.md)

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
