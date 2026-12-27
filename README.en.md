# MAC-Flavor Windows

[简体中文](README.md) · **English** · [Seven updates in one image](docs/flavor-mac/launch/highlights.en.png) · [Hive log](docs/flavor-mac/updates.en.md) · [Meet the bees](docs/flavor-mac/hive/README.md)

![A new look for the bag. Xiatiao takes the stage in sunglasses, flanked by bees.](docs/flavor-mac/launch/hero.webp)

**Windows is the first ingredient. Mac is the flavor.**<br>
Now with honey for a smoother finish.

A Dock, a menu bar and a crew of pixel bees to keep an eye on your Codex tasks, all on Windows.

**[Download the portable ZIP for Windows x64](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.1/MAC-Flavor-Windows-0.2.0-alpha.1-windows-x64.zip)** · [Release and checksums](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.1) · [Setup and rollback](#install) · [Privacy](docs/flavor-mac/PRIVACY.md#english)

0.2.0-alpha.1 · Unsigned community prerelease. Quit the old Dock and back up your shared settings before switching.

> **Xiatiao**　“I’m the face on the bag. Today I’ll hand the mic to the bees who made the honey.”

![02　A little more Mac in every bite](docs/flavor-mac/launch/02-glass.en.svg)

Choose **Liquid Glass** in Appearance and enable Dock lighting. Run the pointer along the Dock and watch a glint follow it. Look closer and you’ll see the reflection of your wallpaper bend at the edge.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/launch/hover.png">
    <img src="docs/flavor-mac/launch/hover.gif" width="840" alt="Dock icons magnify as the simulated pointer travels across the bar">
  </picture>
</p>

The Dock renders this motion preview with a sample background and a simulated pointer. Liquid Glass takes its refracted edge colors from your own wallpaper.

![03　Polished down to the last icon](docs/flavor-mac/launch/03-icons.en.svg)

Tall icons, round icons, icons with a little too much space around them. We adjusted the corners, padding and shadows to bring them into line. Like an app just as it is? Right-click its icon to remove the tile.

![Original icons above, light tiles below, on light and dark backgrounds](docs/flavor-mac/launch/tiles.png)

![04　Just look up](docs/flavor-mac/launch/04-menu.en.svg)

Snowy peak on the left, night sky on the right? The Liquid Glass menu bar can use dark text on one end and white on the other. Open Control Center to slide the brightness and volume up or down.

<p align="center">
  <img src="docs/flavor-mac/launch/center-light.png" width="43%" alt="Light Control Center">
  <img src="docs/flavor-mac/launch/center-dark.png" width="43%" alt="Dark Control Center">
</p>

<details>
<summary>What do you see through the glass?</summary>

Move a window behind the Dock and Windows blurs it in real time. The curve at the very edge comes from the local wallpaper. Text in the window stays straight. The Dock calculates how light bends across the curved rim using a refractive index of 1.46. When the wallpaper is unavailable, the system backdrop remains.

We also checked icon spacing against a Mac mini. At 2× scale, the icons we measured on both machines were about 104 pixels wide with their centers 136 pixels apart. We used those proportions to tune the tiles around the apps’ own Windows icons.

Read our [refraction code](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.1/apps/dock/src/scene/refraction.rs) and [tile renderer](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.1/crates/muelle-shell/src/tiles.rs). We compared approaches in the [Windows desktop composition samples](https://github.com/microsoft/Windows.UI.Composition-Win32-Samples), [liquid-glass](https://github.com/ziuus/liquid-glass) and [Dual Kawase Blur](https://github.com/alex47/Dual-Kawase-Blur).

</details>

![05　Your AI is out gathering nectar](docs/flavor-mac/launch/05-hive.en.png)

**The queen in the crown is your main Codex task. Each worker represents a subtask.** Hover over the meadow and click a worker’s name to follow it. What will it bring the queen this time? A progress report, or a jar of honey?

**Hive shorts**　[Meet the five workers and their queen](docs/flavor-mac/hive/cast/README.md) · [See the app as shipped](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.1/docs/flavor-mac/hive/panel.png)

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/hive/report.png">
    <img src="docs/flavor-mac/hive/report.gif" width="752" alt="A worker reports to the queen and heads back out to the flowers">
  </picture>
</p>

After a report, it’s back to the flowers. After delivery?

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/hive/dorm.png">
    <img src="docs/flavor-mac/hive/dorm.gif" width="752" alt="A worker tucks in for a nap in the hive">
  </picture>
</p>

![06　Bees have a life outside work](docs/flavor-mac/launch/06-life.en.svg)

**Xiaokui**　“Leave the light on. I’m seeing Lizi tonight.”

Open Life (生活) to visit a neighbor, grab a bite or catch a movie with Xiaokui. Back home, change the bedding and turn on the honey lamp. A visitor at the door? See if you recognize those wings. Your Codex tasks keep running while you’re out.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/launch/visit.png">
    <img src="docs/flavor-mac/launch/visit.gif" width="704" alt="Xiaokui welcomes Lizi by the moonlit window">
  </picture>
</p>

[See Xiaokui’s favorite places and bedtime routine](docs/flavor-mac/updates.en.md#after-hours)

![07　How much honey is left?](docs/flavor-mac/launch/07-quota.en.svg)

Turn on **Also show weekly balance** to see the current window on the left and the week on the right. No mental math.

<details>
<summary>Watch the menu bar demo and check whether the headphones connected</summary>

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/en/menu.png">
  <img src="docs/flavor-mac/menu-en.gif" width="1152" alt="An earlier preview showing the Codex balance, Bluetooth, audio and accessory batteries">
</picture>

</details>

![08　Fresh from Downloads](docs/flavor-mac/launch/08-download.en.svg)

A bounce means your file is ready. **Drag its name or thumbnail straight into an app.** Press `Esc` to cancel.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/en/downloads.png">
    <img src="docs/flavor-mac/downloads-en.gif" width="325" alt="The Downloads stack opens in an arc with the newest file closest to the Dock">
  </picture>
</p>

![09　One cat per bag](docs/flavor-mac/launch/09-cat.en.svg)

“Xiatiao” (虾条) means shrimp chips. It’s also the name of the cat on the bag. Between walks along your menu bar, Xiatiao squeezes in a few reps.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/xiatiao.png">
    <img src="docs/flavor-mac/xiatiao.gif" width="520" alt="Xiatiao hops, flashes heart-shaped eyes and starts lifting weights">
  </picture>
</p>

![10　A few more tricks](docs/flavor-mac/launch/10-more.en.svg)

Turn down just the browser during a call. Charge the mouse and only its battery gets a lightning bolt. Drag your favorite tray icons into the menu bar group to keep them in sight.

**[Open the hive log](docs/flavor-mac/updates.en.md)** for global app menus, Mac keyboard shortcuts and notifications.

<a id="install"></a>
## Open the bag

1. Quit the running Dock and Settings. Back up `%APPDATA%\Muelle`, the folder these editions share.
2. Check the ZIP’s SHA-256 against the [release](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.1). Extract the entire ZIP to a new folder and run `mac-flavor-windows.exe`. Keep the Settings app beside it. Settings requires WebView2.
3. To see the hive, enable the menu bar and **Show the island**, leaving room for the meadow. To roll back, quit this version and launch the old one from its own folder. Restore your backup with both versions closed if needed.

**Task titles may be visible during screen sharing.** Hive reads local Codex indexes and session events. The panel hides message bodies. Quota checks can contact providers with your signed-in clients’ credentials. Weather also goes online. [Privacy and opt-outs](docs/flavor-mac/PRIVACY.md#english)

<details>
<summary>Demo notes and art credits</summary>

The Dock animation uses translucent mode in a private composition tree. The app renders Control Center offscreen with sample data. The hive shorts use the new gallery characters. Codex events determine when the bees report and deliver work in the app. The menu demo uses offscreen renders from an earlier preview with captions and a pointer added. The 92% reading came from a real snapshot. Other details such as devices and filenames are examples. Downloads plays in slow motion. Xiatiao’s routine comes from Settings.

Worker flight in the 0.2.0-alpha.1 app uses the Honey Bee sprite from Terraria by Re-Logic. The original game art belongs to its respective rights holders. [Art credits and layered source files](docs/flavor-mac/hive/README.md)

</details>

Based on [Muelle 0.1.46](https://github.com/crafter-station/Muelle/tree/v0.1.46). Thanks to [Cristian Olivera](https://github.com/CristianOlivera1) and [everyone who contributes to Muelle](https://github.com/crafter-station/Muelle/graphs/contributors).

[Fork source](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/flavor-mac) · [Build guide](docs/flavor-mac/BUILD.md) · [Upstream README](README.upstream.md) · [MIT code license](LICENSE)
