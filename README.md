# MAC-Flavor Windows

**简体中文** · [English](README.en.md) · [原版说明](README.upstream.md)

![MAC-Flavor Windows，包装袋上是戴着墨镜的虾条](docs/flavor-mac/flavor.webp)

**配料表第一位是 Windows。Mac？那是口味。**

我们给 [Muelle 0.1.46](https://github.com/crafter-station/Muelle/tree/v0.1.46) 加了点料，取名「MAC-Flavor Windows」。抬头看 AI 余量，低头从程序坞挑刚下载的文件。包装袋上那只猫也会跑到菜单栏上。

**当前源码版** · [编译 MAC-Flavor Windows](docs/flavor-mac/BUILD.md) · [修复内容与兼容说明](docs/flavor-mac/CHANGELOG.zh-CN.md#unreleased) · [隐私说明](docs/flavor-mac/PRIVACY.md)

**[下载 Windows x64 预览版 2](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/flavormac-0.1.46-preview.2/Muelle-FlavorMAC-0.1.46-preview.2-windows-x64.zip)** · [更新记录](docs/flavor-mac/CHANGELOG.zh-CN.md) · [发布页和校验值](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/flavormac-0.1.46-preview.2) · [MAC-Flavor Windows 源码](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/flavor-mac)

> **0.1.46 预览版 2** 是更名前的历史版本。退出已运行的程序坞，完整解压到新目录，运行 `muelle.exe`。这是未签名的社区版。已有用户请先看[更新和回退说明](docs/flavor-mac/CHANGELOG.zh-CN.md)，两版共用偏好设置。`main` 保留上游程序，改版在 `flavor-mac` 分支。

## 这包加了蜂蜜

![Now with Codex Hive · 琥珀色蜂巢里，工蜂给戴皇冠的蜂后送信](docs/flavor-mac/hive/codex-hive.png)

**蜂后是 Codex 的主任务，每只工蜂是一个子任务。** 点一只跟着它飞，花田从身后掠过。它飞去找蜂后时，留意它带的是一句话，还是一罐蜂蜜。

<table>
  <tr>
    <td width="50%" valign="top" align="center">
      <a href="docs/flavor-mac/hive/bee-mail.png"><img src="docs/flavor-mac/hive/bee-mail.png" width="560" alt="Now with Bee Mail"></a><br>
      <picture>
        <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/hive/report.png">
        <img src="docs/flavor-mac/hive/report.gif" width="560" alt="工蜂飞到蜂后面前汇报，掉头飞回花田">
      </picture><br>
      汇报完，掉头接着干。
    </td>
    <td width="50%" valign="top" align="center">
      <a href="docs/flavor-mac/hive/paid-naps.png"><img src="docs/flavor-mac/hive/paid-naps.png" width="560" alt="Now with Paid Naps"></a><br>
      <picture>
        <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/hive/dorm.png">
        <img src="docs/flavor-mac/hive/dorm.gif" width="560" alt="工蜂送出蜂蜜，回到亮着灯的宿舍，盖好被子睡觉">
      </picture><br>
      交完活，回宿舍带薪睡觉。
    </td>
  </tr>
</table>

**鼠标停在花田上**，就能看本轮用时、成员状态和最近协作。点左上角换任务，点蜂房或成员换跟拍对象。可以固定面板，也可以重看刚才的汇报。切换视角不会打断任务。

<details>
<summary>展开看蜂巢面板和任务切换</summary>

<p align="center">
  <img src="docs/flavor-mac/hive/panel.png" width="646" alt="蜂后和三只工蜂，本轮用时 12 分 30 秒，正在跟拍蓝莓">
</p>
<p align="center">
  <img src="docs/flavor-mac/hive/picker.png" width="646" alt="左上角展开的任务列表可以切换任务，也能恢复自动选择">
</p>

面板由程序离屏绘制，图里用的是示例任务。上面两段动画用同一套精灵图演示流程，实际飞行时机跟着任务走。

</details>

打开菜单栏和「显示灵动岛」，给小蜜蜂留一点空位。蜂巢只读本机 Codex 索引和会话记录，面板会显示任务名，隐藏消息正文。 [查看预览版 2 的改动和关闭方法](docs/flavor-mac/CHANGELOG.zh-CN.md) · [像素画与分层源文件](docs/flavor-mac/hive/README.md)

**托盘也可以直接整理了。** 在「菜单栏图标」里拖动排序，在「已收纳」和「菜单栏」之间来回拖。右键打开应用自己的菜单后，可以接着操作。

## 看剩余额度，省一道减法

截图时，Codex 本周的额度已经用了 8%。菜单栏直接告诉你，**还剩 92%**。

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/zh/menu.png">
    <img src="docs/flavor-mac/menu-zh.gif" width="1152" alt="菜单栏展示 Codex 周额度余量、蓝牙连接、扬声器和麦克风音量，以及鼠标和键盘电量">
  </picture>
</p>

耳机连上了没，点开蓝牙就知道。声音菜单里，扬声器和麦克风各有一根滑杆。鼠标和键盘的电量也放在一起了。支持的鼠标在充电时，旁边会亮起[绿色闪电](docs/flavor-mac/CHANGELOG.zh-CN.md)。

<details>
<summary>查看原图 · 浅色模式</summary>
<br>
<a href="docs/flavor-mac/bar-light.png"><img src="docs/flavor-mac/bar-light.png" alt="菜单栏，Codex 剩余 92%"></a>
<table>
  <tr>
    <td width="50%" valign="top"><a href="docs/flavor-mac/zh/center-light.png"><img src="docs/flavor-mac/zh/center-light.png" alt="控制中心 · 浅色"></a><br><a href="docs/flavor-mac/zh/devices-light.png"><img src="docs/flavor-mac/zh/devices-light.png" alt="外设 · 浅色"></a></td>
    <td width="50%" valign="top"><a href="docs/flavor-mac/zh/audio-light.png"><img src="docs/flavor-mac/zh/audio-light.png" alt="声音 · 浅色"></a><br><a href="docs/flavor-mac/zh/bluetooth-light.png"><img src="docs/flavor-mac/zh/bluetooth-light.png" alt="蓝牙 · 浅色"></a></td>
  </tr>
</table>
</details>

<details>
<summary>查看原图 · 深色模式</summary>
<br>
<a href="docs/flavor-mac/bar-dark.png"><img src="docs/flavor-mac/bar-dark.png" alt="菜单栏，Codex 剩余 92%"></a>
<table>
  <tr>
    <td width="50%" valign="top"><a href="docs/flavor-mac/zh/center-dark.png"><img src="docs/flavor-mac/zh/center-dark.png" alt="控制中心 · 深色"></a><br><a href="docs/flavor-mac/zh/devices-dark.png"><img src="docs/flavor-mac/zh/devices-dark.png" alt="外设 · 深色"></a></td>
    <td width="50%" valign="top"><a href="docs/flavor-mac/zh/audio-dark.png"><img src="docs/flavor-mac/zh/audio-dark.png" alt="声音 · 深色"></a><br><a href="docs/flavor-mac/zh/bluetooth-dark.png"><img src="docs/flavor-mac/zh/bluetooth-dark.png" alt="蓝牙 · 深色"></a></td>
  </tr>
</table>
</details>

## 刚下好的文件，离手最近

点一下「下载」，最近下好的文件就沿着弧线展开，最多 15 项。最新的那个离鼠标最近。**按住文件名或缩略图，就能直接拖到别的应用里。** 轻点打开，拖动时按 `Esc` 取消。

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/zh/downloads.png">
    <img src="docs/flavor-mac/downloads-zh.gif" width="325" alt="下载叠放沿弧线展开和收起，椒盐海报离程序坞最近，最上方可在文件资源管理器中打开">
  </picture>
</p>

下载时，图标上会出现进度环。浏览器没给出可靠的进度时，圆弧就转起来。文件下好，图标跳一下，再轻轻弹回原位。[查看进度环和充电提示](docs/flavor-mac/CHANGELOG.zh-CN.md)

## 本品内含虾条一只

没印错，量词就是「只」。虾条是那只戴墨镜的像素猫。它会在菜单栏的空当里溜达，偶尔停下来举个铁。

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/xiatiao.png">
    <img src="docs/flavor-mac/xiatiao.gif" width="520" alt="虾条走了几步，跳起来，眼睛变成爱心，走回来举铁">
  </picture>
</p>

---

菜单由程序坞离屏绘制，字幕和指针为后期添加。Codex 余量为真实快照，设备名称、电量、音量、时间和文件名均为示例。下载动画放慢了速度，虾条的动作取自设置页。

工蜂的飞行动画来自 Re-Logic 的《泰拉瑞亚》Honey Bee。蜂后、睡姿和三张横幅用 LibreSprite 制作。[美术来源](docs/flavor-mac/hive/README.md)

感谢 [Cristian Olivera](https://github.com/CristianOlivera1) 和 [Muelle 的贡献者们](https://github.com/crafter-station/Muelle/graphs/contributors)。[上游项目](https://github.com/crafter-station/Muelle) · [MIT 许可](LICENSE)
