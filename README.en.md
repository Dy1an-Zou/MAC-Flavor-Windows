# MAC-Flavor Windows

[简体中文](README.md) · **English** · [Upstream README](README.upstream.md)

![MAC-Flavor Windows, with Xiatiao in sunglasses on the snack bag](docs/flavor-mac/flavor.webp)

**Windows is the first ingredient. Mac is the flavor.**

We call our take on [Muelle 0.1.46](https://github.com/crafter-station/Muelle/tree/v0.1.46) **MAC-Flavor Windows**. Look up to check your remaining AI quota. Look down to pick a file from the Dock. The cat on the bag? It’s up there on your menu bar.

**Unreleased source** · [Build MAC-Flavor Windows](docs/flavor-mac/BUILD.md) · [Fixes and compatibility](docs/flavor-mac/CHANGELOG.en.md#unreleased) · [Privacy](docs/flavor-mac/PRIVACY.md)

**[Download Preview 2 for Windows x64](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/flavormac-0.1.46-preview.2/Muelle-FlavorMAC-0.1.46-preview.2-windows-x64.zip)** · [What's new](docs/flavor-mac/CHANGELOG.en.md) · [Release and checksums](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/flavormac-0.1.46-preview.2) · [MAC-Flavor Windows source](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/flavor-mac)

> **0.1.46 Preview 2** predates the rename. Quit the running dock, extract the entire ZIP to a new folder and run `muelle.exe`. This community preview is unsigned. Both editions share preferences, so check the [upgrade and rollback notes](docs/flavor-mac/CHANGELOG.en.md) first. The upstream app stays on `main`. The fork lives on `flavor-mac`.

## A little honey in the mix

![Now with Codex Hive · A worker carries a letter to the queen above a pool of honey](docs/flavor-mac/hive/codex-hive.png)

**The queen is your main Codex task. Each worker is a subtask.** Pick a bee to follow and the meadow scrolls past behind it. When it heads back to the queen, watch what it brings.

<table>
  <tr>
    <td width="50%" valign="top" align="center">
      <a href="docs/flavor-mac/hive/bee-mail.png"><img src="docs/flavor-mac/hive/bee-mail.png" width="560" alt="Now with Bee Mail"></a><br>
      <picture>
        <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/hive/report.png">
        <img src="docs/flavor-mac/hive/report.gif" width="560" alt="A worker gives the queen an update and heads back out">
      </picture><br>
      An update, then back to the flowers.
    </td>
    <td width="50%" valign="top" align="center">
      <a href="docs/flavor-mac/hive/paid-naps.png"><img src="docs/flavor-mac/hive/paid-naps.png" width="560" alt="Now with Paid Naps"></a><br>
      <picture>
        <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/hive/dorm.png">
        <img src="docs/flavor-mac/hive/dorm.gif" width="560" alt="After delivery, the worker flies home and tucks into bed">
      </picture><br>
      One last delivery, then a paid nap.
    </td>
  </tr>
</table>

**Hover over the meadow** to see elapsed time, member status and recent handoffs. Switch tasks at the top left. Select a cell or a name to follow that bee. Pin the panel or replay a visit. Switching views leaves work running.

<details>
<summary>See the Hive panel and task picker</summary>

<p align="center">
  <img src="docs/flavor-mac/hive/panel.png" width="646" alt="The queen and three workers, 12 minutes and 30 seconds into the task, following Blueberry">
</p>
<p align="center">
  <img src="docs/flavor-mac/hive/picker.png" width="646" alt="Task picker with the option to return to automatic selection">
</p>

The dock rendered the panel offscreen with sample tasks. The two loops use the same sprites to illustrate the sequence. Live timing follows the task.

</details>

Enable the menu bar and **Show the island**. Leave a little room on the bar. The Hive reads local Codex data in read-only mode. The panel uses Chinese labels and shows task names without message bodies. [What changed and how to hide the Hive](docs/flavor-mac/CHANGELOG.en.md) · [Artwork and layered files](docs/flavor-mac/hive/README.md)

**Rearrange tray icons directly.** In the menu bar icon panel, drag to reorder or move icons between hidden and pinned groups. Right-click an icon to use its app’s own menu.

## 92% left, at a glance

When we took these screenshots, we’d used 8% of our weekly Codex quota. The menu bar showed **92%**. No subtraction required.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/en/menu.png">
    <img src="docs/flavor-mac/menu-en.gif" width="1152" alt="Menu bar showing the remaining weekly Codex quota, Bluetooth connections, separate audio levels, and battery levels for a mouse and keyboard">
  </picture>
</p>

Are your headphones connected? Check Bluetooth. Sound has separate sliders for your speakers and microphone. Accessories shows both battery levels together. A [green bolt](docs/flavor-mac/CHANGELOG.en.md) appears when a supported mouse reports it is charging.

<details>
<summary>Full-size screenshots · Light mode</summary>
<br>
<a href="docs/flavor-mac/bar-light.png"><img src="docs/flavor-mac/bar-light.png" alt="Menu bar with 92% of the Codex quota left"></a>
<table>
  <tr>
    <td width="50%" valign="top"><a href="docs/flavor-mac/en/center-light.png"><img src="docs/flavor-mac/en/center-light.png" alt="Control Center · Light"></a><br><a href="docs/flavor-mac/en/devices-light.png"><img src="docs/flavor-mac/en/devices-light.png" alt="Accessories · Light"></a></td>
    <td width="50%" valign="top"><a href="docs/flavor-mac/en/audio-light.png"><img src="docs/flavor-mac/en/audio-light.png" alt="Sound · Light"></a><br><a href="docs/flavor-mac/en/bluetooth-light.png"><img src="docs/flavor-mac/en/bluetooth-light.png" alt="Bluetooth · Light"></a></td>
  </tr>
</table>
</details>

<details>
<summary>Full-size screenshots · Dark mode</summary>
<br>
<a href="docs/flavor-mac/bar-dark.png"><img src="docs/flavor-mac/bar-dark.png" alt="Menu bar with 92% of the Codex quota left"></a>
<table>
  <tr>
    <td width="50%" valign="top"><a href="docs/flavor-mac/en/center-dark.png"><img src="docs/flavor-mac/en/center-dark.png" alt="Control Center · Dark"></a><br><a href="docs/flavor-mac/en/devices-dark.png"><img src="docs/flavor-mac/en/devices-dark.png" alt="Accessories · Dark"></a></td>
    <td width="50%" valign="top"><a href="docs/flavor-mac/en/audio-dark.png"><img src="docs/flavor-mac/en/audio-dark.png" alt="Sound · Dark"></a><br><a href="docs/flavor-mac/en/bluetooth-dark.png"><img src="docs/flavor-mac/en/bluetooth-dark.png" alt="Bluetooth · Dark"></a></td>
  </tr>
</table>
</details>

## Downloads fan out

Click Downloads and up to 15 recent files fan out from the Dock. The newest one lands right by your pointer. **Drag a filename or thumbnail straight into another app.** Click to open, or press `Esc` during a drag to cancel.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/en/downloads.png">
    <img src="docs/flavor-mac/downloads-en.gif" width="325" alt="The Downloads stack opening and closing, with Salt and Pepper.png closest to the Dock and Open in File Explorer at the top">
  </picture>
</p>

Watch the ring fill as you download. If the browser can't supply a reliable percentage, the arc spins. Once the file is ready, the icon bounces and settles back into place. [See the progress and charging indicators](docs/flavor-mac/CHANGELOG.en.md)

## One cat per bag

“Xiatiao” (虾条) means shrimp chips. It’s also the name of the little cat in sunglasses. Between strolls along the menu bar, Xiatiao squeezes in a few reps.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/xiatiao.png">
    <img src="docs/flavor-mac/xiatiao.gif" width="520" alt="Xiatiao takes a walk, hops, flashes heart-shaped eyes, walks back and lifts weights">
  </picture>
</p>

---

The dock rendered the menus offscreen. We added captions and a pointer. The Codex balance is a real snapshot. Device names, battery and audio levels, the clock and filenames are examples. We slowed down the Downloads animation and used the Settings preview for Xiatiao’s routine.

The worker’s flight uses the Honey Bee sprite from Terraria by Re-Logic. The queen, sleep poses and banners were made with LibreSprite. [Art credits](docs/flavor-mac/hive/README.md)

Thanks to [Cristian Olivera](https://github.com/CristianOlivera1) and [everyone who contributes to Muelle](https://github.com/crafter-station/Muelle/graphs/contributors). [Upstream project](https://github.com/crafter-station/Muelle) · [MIT license](LICENSE)
