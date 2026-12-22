[FlavorMAC home](../../README.en.md) · [简体中文](CHANGELOG.zh-CN.md) · **English**

# FlavorMAC release notes

## 0.1.46 Preview 1 · December 22, 2026

[Download for Windows x64](https://github.com/Dy1an-Zou/Muelle/releases/download/flavormac-0.1.46-preview.1/Muelle-FlavorMAC-0.1.46-preview.1-windows-x64.zip) · [Release and checksums](https://github.com/Dy1an-Zou/Muelle/releases/tag/flavormac-0.1.46-preview.1) · [Source for this build](https://github.com/Dy1an-Zou/Muelle/tree/flavormac-0.1.46-preview.1)

This first public preview of 风味MAC is based on [Muelle 0.1.46](https://github.com/crafter-station/Muelle/tree/v0.1.46). The fork lives on the [flavor-mac branch](https://github.com/Dy1an-Zou/Muelle/tree/flavor-mac). Settings displays the upstream version number, 0.1.46.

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
4. **Both editions share your settings.** The built-in updater points to upstream Muelle and could replace this edition. Both update switches start off in new profiles. For an existing profile, turn off **Install automatically** first, then **Check automatically** under **Updates**. Get future builds from [this fork's releases](https://github.com/Dy1an-Zou/Muelle/releases) and switch folders after quitting.
5. To switch back, disable startup for the extracted copy if you enabled it, quit FlavorMAC, then start the original. To restore earlier preferences, restore your backup while both editions are closed.

New profiles inherit Muelle's enabled AI quota and weather options. Quota checks use credentials from signed-in clients to contact their providers. Weather uses online services. You can turn both features off in Settings. The package includes no personal profiles or sign-in data.

### What we verified

On Windows, we dragged a test file with spaces and Chinese characters in its name into a separate process using the same drag implementation. The copy's SHA-256 matched the original. We also checked charging, indeterminate activity, completion and cancellation on the running local build. The fixed percentages, pause and error states above come from offscreen Windows rendering tests. Actual progress reporting varies by browser.

[Build from source](BUILD.md) · [Upstream changelog](../../CHANGELOG.md) · [MIT license](../../LICENSE)
