[Home](../../README.en.md) · [简体中文](updates.md) · **English**

# Hive log

[Current build](#alpha-3) · [Alpha 2](#alpha-2) · [Alpha 1](#alpha-1) · [Preview 2](#preview-2) · [Preview 1](#preview-1) · [In development](#development) · [Detailed release notes](CHANGELOG.en.md)

<a id="alpha-3"></a>
## 0.2.0-alpha.3 · Xiatiao, hit it!

![Xiatiao lights the fuse and wakes up the dorm](ignition/ignition.webp)

Five bees were sound asleep. One cat found a big red button.

![The full redraw counter falls from 1000 to zero](ignition/clock.webp)

The clock kept ticking. The rest of the menu bar finally got some sleep. In 1,000 equal-width updates, the new path repainted the entire bar zero times. All 1,000 frame pairs matched the full redraw control.

![Xiatiao brings the music down at the mixing desk](ignition/mix.webp)

Right-click the speaker for the mixer. The Queen can keep dancing at a perfectly reasonable volume.

[Installer](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64-setup.exe) · [Portable ZIP](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64.zip) · [Changes and measurements](CHANGELOG.en.md#alpha-3)

<a id="alpha-2"></a>
## 0.2.0-alpha.2 · Under the starry quilt

**[Download the portable ZIP for Windows x64](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.2/MAC-Flavor-Windows-0.2.0-alpha.2-windows-x64.zip)** · [Release and SHA-256](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.2) · [Source for this version](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/mac-flavor-windows-0.2.0-alpha.2)

After a delivery, a bee dives headfirst under the quilt. Watch the little bump travel across the bed and back. Once the bee turns around, a face peeks out beside the pillow.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="hive/dorm.png">
    <img src="hive/dorm.gif" width="752" alt="Blueberry dives under a green quilt, turns around and peeks out beside the pillow in the illustrated short">
  </picture>
</p>

Workers get a green quilt and the queen gets a berry-red one. The bees can fly in from either side. The hem stays put, even at wake-up time. With animations off, you’ll see the bee already asleep.

The menu bar uses the same moves as the short, with the original in-app sprites. The bedroom in Life is unchanged. [Setup and rollback](../../README.en.md#install)

<a id="alpha-1"></a>
## 0.2.0-alpha.1 · Public prerelease

![Hive log. The Dock picks up wallpaper colors and each end of the menu bar adapts to its background.](launch/updates.en.svg)

[Download the alpha.1 archive](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.1/MAC-Flavor-Windows-0.2.0-alpha.1-windows-x64.zip) · [Release and SHA-256](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.1) · [Source for this version](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/mac-flavor-windows-0.2.0-alpha.1)

![Seven updates from the hive](launch/highlights.en.png)

Fresh packaging, a new name and the same preferences. **MAC-Flavor Windows** keeps your pinned apps.

- **Liquid Glass.** With the Dock shimmer effect on, a highlight follows your pointer. Windows supplies the live blur. The curved rim refracts a local image of your wallpaper. Icon tiles have new corners, padding and shadows. You can still keep the original icons.
- **Menu bar and Control Center.** In Liquid Glass, the two ends of the menu bar can adjust independently to wallpaper brightness. Control Center gets capsule sliders. Panels open from the button you clicked without stretching the text. You can also keep a separate frosted theme for the menu bar.
- **Life in the hive.** Switch from 蜂群 to 生活 to join Xiaokui at Lizi’s place, the restaurant, the bar or the movies. Pick from three options in each of seven decor categories. Your choices stay on your PC. Look for different wing colors on visiting bees and member portraits. Only the queen wears a crown.
- **Sound.** Open the application mixer to turn down one app or click its icon to mute it. Speakers and microphones keep separate controls.
- **Global menus and shortcuts.** Menus follow the active app. File Explorer gets a Go menu. Find another window of the same app under Window. Optional Mac shortcuts map Win to ⌘ and Alt to ⌥. Win + L still locks your PC.
- **Notifications.** Simple text banners can appear in a Mac-style panel. Move the pointer close to bring back the original Windows banner. Replies and custom actions keep their native controls.
- **Dock fixes.** Unpinned apps that live only in the tray no longer take up an extra slot. We fixed folder placement on secondary displays, stray clicks after a cancelled drag and reserved space after waking from sleep.

<a id="after-hours"></a>
### An evening with Xiaokui

Dinner | Movie night
:--: | :--:
![Restaurant](launch/cafe.png) | ![Cinema](launch/movie.png)

Back home, the lights go low. Time to tuck in.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="launch/doze.png">
    <img src="launch/doze.gif" width="704" alt="Xiaokui settles into bed">
  </picture>
</p>

The shorts pair [the new cast](hive/cast/README.md) with scenery from the app. [Version 0.2.0-alpha.1](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.1/docs/flavor-mac/launch/visit.png) uses the earlier sprites.

### Switching from an earlier build

Quit the running Dock and Settings. Back up the shared `%APPDATA%\Muelle` folder. Verify the ZIP’s SHA-256 and extract the entire unsigned package to a new folder. Keep `mac-flavor-windows.exe` and `mac-flavor-windows-settings.exe` together. Start the first one. Settings requires WebView2.

To roll back, disable startup for this edition, quit it and launch the older copy from its own folder. Restore the backup with both editions closed if needed. [Privacy](PRIVACY.md#english) · [Build guide](BUILD.md)

<a id="preview-2"></a>
## 0.1.46 Preview 2 · December 25, 2026

![A hive of their own](launch/preview-2.en.png)

- **Codex Hive arrives.** The queen represents your main task. Each worker represents a subtask. Pick a task, pin the panel, follow a worker or replay its last report.
- **Tray organizing.** Drag icons between the menu bar and the overflow list. Reorder either group. This release also fixed unresponsive context menus.

[Archived release and checksums](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/flavormac-0.1.46-preview.2) · [Sample panel](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.1/docs/flavor-mac/hive/panel.png) · [Report](hive/report.gif) · [Back to the dorm](hive/dorm.gif)

<a id="preview-1"></a>
## 0.1.46 Preview 1 · December 22, 2026

![Our first public preview](launch/preview-1.en.svg)

- **Downloads fan.** Drag recent files out of the horizontal Dock. The fan shows up to 15 files. A ring tracks progress when the browser reports it. The icon bounces when a download finishes.
- **New faces in the menu bar.** AI usage shows the quota left. A green bolt appears when supported Logitech HID++ devices report charging. Xiatiao starts lifting weights.

[Archived release and checksums](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/flavormac-0.1.46-preview.1) · [Progress rings](progress.png) · [Charging indicator](charging-dark.png)

Both older previews launch from `muelle.exe` and share preferences with the current build. Keep them in separate folders and run only one at a time. [Original instructions and test notes](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/flavormac-0.1.46-preview.2/docs/flavor-mac/CHANGELOG.en.md)

<a id="development"></a>
## In development

Follow ongoing work on [`flavor-mac`](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/commits/flavor-mac/). For the changes included in a specific download, check its [release notes](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases).

[Upstream Muelle 0.1.46](https://github.com/crafter-station/Muelle/tree/v0.1.46) · [Art credits](hive/README.md) · [MIT code license](../../LICENSE)
