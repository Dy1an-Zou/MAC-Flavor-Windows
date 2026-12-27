# MAC-Flavor Windows

**简体中文** · [English](README.en.md) · [一图看懂七项更新](docs/flavor-mac/launch/highlights.svg) · [蜂巢施工日志](docs/flavor-mac/updates.md) · [角色画集](docs/flavor-mac/hive/README.md)

![全新包装。虾条戴上墨镜，和小蜜蜂们一起登台。](docs/flavor-mac/launch/hero.webp)

**配料表第一位是 Windows。Mac？那是口味。**<br>
现已加入蜂蜜，口感更加丝滑。

给 Windows 加上一座程序坞、一条菜单栏，还有一群替你盯着 Codex 进度的像素蜜蜂。

**[下载 Windows x64 便携版](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.1/MAC-Flavor-Windows-0.2.0-alpha.1-windows-x64.zip)** · [发布说明与校验值](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.1) · [安装与回退](#install) · [隐私](docs/flavor-mac/PRIVACY.md)

0.2.0-alpha.1 · 未签名的社区预发布版。切换前请先退出旧版，备份共用设置。

> **虾条**　「我负责代言。今天的发布会，交给酿蜂蜜的各位。」

![02　这一口，Mac 味更浓了](docs/flavor-mac/launch/02-glass.svg)

在「外观」里选 **液态玻璃**，打开「程序坞光效」。沿着程序坞慢慢划过去，一小片光跟着指针走。再看玻璃边缘，壁纸的倒影在那里轻轻拐了个弯。

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/launch/hover.png">
    <img src="docs/flavor-mac/launch/hover.gif" width="840" alt="在模拟指针下，程序坞图标依次放大，光效沿着底板移动">
  </picture>
</p>

程序坞实绘演示，用示例背景和模拟指针展示放大与跟光。开启液态玻璃后，边缘折射的颜色取自你的壁纸。

![03　每一颗都重新打磨](docs/flavor-mac/launch/03-icons.svg)

图标有的瘦，有的圆。我们重新调过圆角、留白和阴影，让它们并排站好。偏爱某个应用的原样？右键就能单独撤掉它的底板。

![上排是应用原图标，下排是加上浅色底板的效果，分别在亮、暗背景上展示](docs/flavor-mac/launch/tiles.png)

![04　抬头就能看见](docs/flavor-mac/launch/04-menu.svg)

壁纸左边是雪山，右边是夜空。液态玻璃菜单栏可以一边用黑字，一边用白字。点开控制中心，拖动胶囊滑块调亮度和音量。

<p align="center">
  <img src="docs/flavor-mac/launch/center-light.png" width="43%" alt="浅色控制中心">
  <img src="docs/flavor-mac/launch/center-dark.png" width="43%" alt="深色控制中心">
</p>

<details>
<summary>透过这块玻璃，能看到什么？</summary>

把窗口拖到程序坞背后，Windows 会实时模糊窗口的颜色。沿玻璃边缘弯过去的那一小圈来自本机壁纸，窗口里的字不会跟着弯。程序坞按边缘的曲面角度计算光线方向，折射率取 1.46。读不到壁纸时，保留系统背景效果。

我们还拿一台 Mac mini 对照过图标。两台机器都按 200% 缩放，在这组样本里，相邻图标中心相距 136 像素，可见图形约宽 104 像素。按这个比例调过底板以后，Windows 应用仍然用自己的图标。

读读我们的[折射代码](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.1/apps/dock/src/scene/refraction.rs)和[图标绘制代码](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.1/crates/muelle-shell/src/tiles.rs)。设计时还比较了 [Windows 桌面合成示例](https://github.com/microsoft/Windows.UI.Composition-Win32-Samples)、[liquid-glass](https://github.com/ziuus/liquid-glass) 和 [Dual Kawase Blur](https://github.com/alex47/Dual-Kawase-Blur)。

</details>

![05　你的 AI 正在辛勤采蜜](docs/flavor-mac/launch/05-hive.svg)

**戴皇冠的蜂后代表 Codex 主任务，每只工蜂代表一个子任务。** 鼠标停在花田上，点一下成员的名字，跟着它飞。它去见蜂后时，带的是一条消息，还是一罐蜂蜜？

**蜂巢小剧场**　[认识五只工蜂和蜂王](docs/flavor-mac/hive/cast/README.md) · [查看下载版画面](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.1/docs/flavor-mac/hive/panel.png)

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/hive/report.png">
    <img src="docs/flavor-mac/hive/report.gif" width="752" alt="小葵送来一封信，蜂王点头回应，皇冠上的红宝石闪了一下">
  </picture>
</p>

汇报完，接着干。交完活呢？

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/hive/dorm.png">
    <img src="docs/flavor-mac/hive/dorm.gif" width="752" alt="工蜂回到宿舍，盖好被子睡觉">
  </picture>
</p>

![06　工蜂也有自己的生活](docs/flavor-mac/launch/06-life.svg)

**小葵**　「先别替我关灯。今晚约了栗子。」

点开「生活」，陪小葵去串门、吃饭、看场电影。回家换床品，点一盏蜂蜜灯。朋友上门时，看看翅膀的颜色，猜猜来的是谁。你去逛你的，Codex 继续跑任务。

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/launch/visit.png">
    <img src="docs/flavor-mac/launch/visit.gif" width="704" alt="栗子来串门，两只小蜜蜂在月亮窗前碰面">
  </picture>
</p>

[去看看小葵睡着的样子和她常去的地方](docs/flavor-mac/updates.md#after-hours)

![07　今天还剩多少蜂蜜](docs/flavor-mac/launch/07-quota.svg)

开启「同时显示本周余量」，左边看当前周期，右边看这周。**省一道减法。**

<details>
<summary>看一段菜单栏演示，顺便查查耳机连上了没</summary>

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/zh/menu.png">
  <img src="docs/flavor-mac/menu-zh.gif" width="1152" alt="早期预览版的 Codex 余量、蓝牙、声音和外设电量菜单">
</picture>

</details>

![08　刚下好的，趁热拿走](docs/flavor-mac/launch/08-download.svg)

下载图标跳了一下，文件到了。**拽住文件名或缩略图，直接拖进应用。** 改主意就按 `Esc`。

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/zh/downloads.png">
    <img src="docs/flavor-mac/downloads-zh.gif" width="325" alt="程序坞里的下载列表沿弧线展开，最新的海报紧挨着下载图标">
  </picture>
</p>

![09　本品内含虾条一只](docs/flavor-mac/launch/09-cat.svg)

量词没印错。包装上那只猫会跑到菜单栏散步，偶尔还举个铁。

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/xiatiao.png">
    <img src="docs/flavor-mac/xiatiao.gif" width="520" alt="像素猫虾条蹦起来，眼睛变成爱心，转身举铁">
  </picture>
</p>

![10　还有好多小心思](docs/flavor-mac/launch/10-more.svg)

开会时，单独把浏览器拧小声。鼠标充电时，键盘旁边不会跟着亮闪电。想让常用的托盘图标留在外面，直接拖到菜单栏那一组。

**[翻翻蜂巢施工日志](docs/flavor-mac/updates.md)**，看看全局菜单、Mac 快捷键和通知这次都加了什么。

<a id="install"></a>
## 拆包就能用

1. 退出旧程序坞和设置窗口。旧版与本版共用 `%APPDATA%\Muelle`，先备份这个文件夹。
2. 核对[发布页](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.1)的 SHA-256，把 ZIP 完整解压到新目录，双击 `mac-flavor-windows.exe`。设置程序需 WebView2，请和主程序放在一起。
3. 想看蜂群，打开菜单栏和「显示灵动岛」，给花田留点空位。要回退，退出本版后从保留的旧目录启动，必要时在两版都退出后还原备份。

**分享屏幕前请留意任务名。** 蜂巢在本机读取 Codex 索引和会话事件，面板隐藏消息正文。AI 额度会使用已登录客户端的凭据向对应服务查询，天气也会联网。详见[隐私与关闭方法](docs/flavor-mac/PRIVACY.md)。

<details>
<summary>演示说明与美术来源</summary>

程序坞演示在离屏合成树里使用透明模式。控制中心由程序用示例数据离屏绘制。蜂巢小剧场是为画集创作的动画，程序内的汇报和交付由任务进度触发。菜单动图来自早期预览版的离屏绘制，指针和字幕为后期添加。92% 来自一次实际快照。外设、文件名等使用示例数据，下载动画已放慢，虾条的动作来自设置页。

下载版 0.2.0-alpha.1 的工蜂飞行动画使用 Re-Logic《泰拉瑞亚》的 Honey Bee 素材。游戏美术版权归原权利人所有。[美术来源与分层原稿](docs/flavor-mac/hive/README.md)

</details>

基于 [Muelle 0.1.46](https://github.com/crafter-station/Muelle/tree/v0.1.46) 改作。感谢 [Cristian Olivera](https://github.com/CristianOlivera1) 和 [Muelle 的贡献者们](https://github.com/crafter-station/Muelle/graphs/contributors)。

[改版源码](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/flavor-mac) · [构建指南](docs/flavor-mac/BUILD.md) · [上游说明](README.upstream.md) · [代码许可 MIT](LICENSE)
