# MAC-Flavor Windows

[简体中文](README.md) · **English** · [What changed](docs/flavor-mac/CHANGELOG.en.md#alpha-3) · [Hive log](docs/flavor-mac/updates.en.md) · [Meet the bees](docs/flavor-mac/hive/README.md)

![Xiatiao hits the ignition switch. A glass Dock takes off and five bees pop out of their star quilt.](docs/flavor-mac/ignition/ignition.webp)

## Xiatiao, hit it!

Last time, we tucked five bees into bed. **This time, we strapped a rocket to the Dock.**

A glass Dock that ripples under your pointer. A menu bar with audio, devices and AI limits within reach. A pixel hive that keeps an eye on your Codex tasks. Now they’re all one installer away.

### [↓ Download the EXE installer · Windows x64](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64-setup.exe)

[Portable ZIP](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64.zip)　·　[Release & SHA-256](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.3)　·　[Install or roll back](#install)　·　[Privacy](docs/flavor-mac/PRIVACY.md#english)

**0.2.0-alpha.3**　Unsigned community prerelease. Upgrading? Quit the Dock and Settings first and back up `%APPDATA%\Muelle`.

## The minute changed. Why repaint the whole menu bar?

![The Queen holds up a clock as the full redraw counter drops from 1000 to 0.](docs/flavor-mac/ignition/clock.webp)

**Full redraws went from 1,000 to zero.** When the clock ticks or you switch input languages, only the changed labels need fresh pixels. If a wider label shifts the layout, the bar still gets a full pass.

We fed two menu bars the same 1,000 equal-width updates. One redrew the whole bar every time. The other took the new shortcut. We checked every pair of frames, pixel by pixel. **All 1,000 matched.**

## Same dance. 77.9% fewer writes.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/launch/hover.png">
    <img src="docs/flavor-mac/launch/hover.gif" width="840" alt="Dock icons magnify as the simulated pointer travels across the bar">
  </picture>
</p>

The old Dock sent position, size and opacity for every icon on every frame. Now each icon sends just the properties that changed.

**24 icons. One sweep. 240 frames.** At 100% display scaling, that’s **3,814 writes, down from 17,280**. The hit targets follow the icons all the way.

<details>
<summary>Open the lab notebook · Counts, controls and replay commands</summary>

Both checks ran offscreen on Windows x64. For the menu bar, the control forced full redraws, while the new path handled 1,000 updates locally. We also compared hit regions, keyboard focus and accessibility labels. The Dock control uses [the alpha.2 loop](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.2/apps/dock/src/scene.rs#L2151-L2159) with 24 × 3 writes per frame. The new sweep sent 2,376 positions, 1,414 sizes and 24 opacity values. The full suite checks visual properties and hit targets on every frame of 24 sequences with four icon counts, two scales and three motions.

The numbers count **whole-bar redraws and animation property writes**. Frame rate, CPU load and battery life depend on your system.

[Replay the tests](docs/flavor-mac/BUILD.md#replay) · [Pixel comparison](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.3/apps/dock/src/menubar/flyout/label_tests.rs) · [Dock frame checks](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.3/apps/dock/src/scene/slot_tests.rs)

</details>

## Game up. Squad clear. Browser, turn it down.

![Xiatiao pulls the music fader close and pushes the game channel all the way up. The Queen keeps dancing.](docs/flavor-mac/ignition/mix.webp)

You used to open Sound and expand App Volume. Now **right-click the speaker for the mixer, left-click for devices**. Turn down the browser without taking your team with it.

## More cargo on board

- **No surprise terminal with your morning quota.** Antigravity usage checks prefer the desktop session. When the CLI is needed, its updater stays out of that one call.
- **One screen in a game, one still on duty.** Dock cards now check both screens. Visible cards keep ticking while hidden ones skip work.
- **Put the date on your wallpaper.** Pull a color from the background and lock the date in place. Clicks go through to the icons underneath.
- **Leave yourself a line.** Put your own quotes on a Dock card and click to cycle through them. A separate battery card appears for connected mice, keyboards and headsets that report a charge.
- **Find Xiatiao a roommate.** Describe a mascot in Settings and ask a local Codex or Claude Code client to draw it. You can also copy the prompt and bring a character back from another chat.

**Windows is the main ingredient. Mac is the flavor. This batch comes with rocket fuel.**

<details>
<summary>New here? Meet the bees, try the glass and watch Xiatiao lift weights</summary>

**The queen in the crown is your main Codex task. Each worker represents a subtask.** Hover over the meadow and click a worker’s name to follow it. What will it bring the queen this time? A progress report, or a jar of honey?

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/hive/report.png">
    <img src="docs/flavor-mac/hive/report.gif" width="752" alt="A worker reports to the queen and heads back out to the flowers">
  </picture>
</p>

After a report, it’s back to the flowers. After delivery? Headfirst under the quilt, a quick turn, then a peek from the pillow.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/hive/dorm.png">
    <img src="docs/flavor-mac/hive/dorm.gif" width="752" alt="Blueberry burrows under the quilt, turns around and falls asleep on the pillow">
  </picture>
</p>

**Xiaokui**　“Leave the light on. I’m seeing Lizi tonight.”

Open Life (生活) to visit a neighbor, grab a bite or catch a movie with Xiaokui. Back home, change the bedding and turn on the honey lamp. A visitor at the door? See if you recognize those wings. Your Codex tasks keep running while you’re out.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/launch/visit.png">
    <img src="docs/flavor-mac/launch/visit.gif" width="704" alt="Xiaokui welcomes Lizi by the moonlit window">
  </picture>
</p>

[See Xiaokui’s favorite places and bedtime routine](docs/flavor-mac/updates.en.md#after-hours)

Choose **Liquid Glass** in Appearance and enable Dock lighting. Run the pointer along the Dock and watch a glint follow it. Look closer and you’ll see the reflection of your wallpaper bend at the edge.

Snowy peak on the left, night sky on the right? The Liquid Glass menu bar can use dark text on one end and white on the other. Open Control Center to slide the brightness and volume up or down.

<p align="center">
  <img src="docs/flavor-mac/launch/center-light.png" width="43%" alt="Light Control Center">
  <img src="docs/flavor-mac/launch/center-dark.png" width="43%" alt="Dark Control Center">
</p>

A bounce means your file is ready. **Drag its name or thumbnail straight into an app.** Press `Esc` to cancel.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/en/downloads.png">
    <img src="docs/flavor-mac/downloads-en.gif" width="325" alt="The Downloads stack opens in an arc with the newest file closest to the Dock">
  </picture>
</p>

“Xiatiao” (虾条) means shrimp chips. It’s also the name of the cat on the bag. Between walks along your menu bar, Xiatiao squeezes in a few reps.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/xiatiao.png">
    <img src="docs/flavor-mac/xiatiao.gif" width="520" alt="Xiatiao hops, flashes heart-shaped eyes and starts lifting weights">
  </picture>
</p>

[More highlights](docs/flavor-mac/launch/highlights.en.png) · [Meet the full cast](docs/flavor-mac/hive/README.md)

</details>

<a id="install"></a>
## Bring the hive home

1. **Quit the old version.** Close Muelle or MAC-Flavor Windows and Settings. Back up the shared `%APPDATA%\Muelle` folder. Check your download’s SHA-256 against the [release](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.3). Settings needs WebView2.
2. **Pick a package.** The [EXE](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64-setup.exe) installs for your Windows account. A normal first install starts the Dock and enables launch at sign-in. You can turn that off in Settings. For the [portable ZIP](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64.zip), extract both programs into a new folder, keep them together and run `mac-flavor-windows.exe`.
3. **Looking for the bees?** Turn on the menu bar and **Show the island**, leaving room for the meadow. Hive reads local Codex activity. Check task titles before sharing your screen.
4. **Rolling back?** Disable launch at sign-in and quit. Remove the installed edition in Windows Installed apps or switch back to your old portable folder. Restore your backup with both versions closed if necessary. Enable launch at sign-in for just one copy.

When creating a new profile, the installer lets you turn off update checks, AI usage and weather. Existing preferences carry over. Usage checks can contact providers with your signed-in clients’ credentials. Weather also goes online. [Privacy and opt-outs](docs/flavor-mac/PRIVACY.md#english)

<details>
<summary>Demo notes and art credits</summary>

The three pixel-art banners illustrate this release. The Dock animation below the score is an earlier visual demo with a simulated pointer. The counters come from separate tests.

The Dock animation uses translucent mode in a private composition tree. The app renders Control Center offscreen with sample data. The hive shorts use the new gallery characters. Codex events determine when the bees report and deliver work in the app. The menu demo uses offscreen renders from an earlier preview with captions and a pointer added. The 92% reading came from a real snapshot. Other details such as devices and filenames are examples. Downloads plays in slow motion. Xiatiao’s routine comes from Settings.

Version 0.2.0-alpha.3 keeps the original in-app sprites. The menu bar follows the same bedtime sequence as the short. Worker flight uses the Honey Bee sprite from Terraria by Re-Logic. The original game art belongs to its respective rights holders. [Art credits and layered source files](docs/flavor-mac/hive/README.md)

</details>

Based on [Muelle 0.1.55](https://github.com/crafter-station/Muelle/tree/6aeb2459ae4e1b3dacbc999a43687a18bb88022e). Thanks to [Cristian Olivera](https://github.com/CristianOlivera1) and [everyone who contributes to Muelle](https://github.com/crafter-station/Muelle/graphs/contributors).

[Fork source](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/flavor-mac) · [Build guide](docs/flavor-mac/BUILD.md) · [Upstream README](README.upstream.md) · [MIT code license](LICENSE)
