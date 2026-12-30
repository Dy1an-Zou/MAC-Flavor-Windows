# MAC-Flavor Windows

**简体中文** · [English](README.en.md) · [这次改了什么](docs/flavor-mac/CHANGELOG.zh-CN.md#alpha-3) · [蜂巢施工日志](docs/flavor-mac/updates.md) · [角色画集](docs/flavor-mac/hive/README.md)

![虾条拍下点火键，玻璃程序坞冲出蜂巢，五只蜜蜂从星星被里弹了起来](docs/flavor-mac/ignition/ignition.webp)

## 虾条，点火。

上一版，我们哄睡了五只蜜蜂。**这一版，我们把 Windows 的油门踩穿了。**

一座跟着鼠标起伏的玻璃程序坞，一条把音量、设备、AI 额度都收进来的菜单栏，还有一窝替你盯着 Codex 干活的像素蜜蜂。现在，双击一个安装包就能把它们搬上桌面。

### [↓ 下载 EXE 安装包 · Windows x64](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64-setup.exe)

[便携 ZIP](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64.zip)　·　[发布说明与 SHA-256](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.3)　·　[安装与回退](#install)　·　[隐私与关闭方法](docs/flavor-mac/PRIVACY.md)

**0.2.0-alpha.3**　未签名的社区预发布版。已有旧版？先退出程序坞和设置，备份 `%APPDATA%\Muelle`。

## 时间跳了一分钟，凭什么整条菜单栏都得陪着重画？

![蜂后举起时钟，计分牌上的整栏重绘次数从 1000 变成 0](docs/flavor-mac/ignition/clock.webp)

**整栏重绘，1,000 次 → 0 次。** 时钟走了，输入法换了，只重画变动的那一小块。字宽一变、位置得挪，整条菜单栏才重新排队。

我们让两条菜单栏跑了同一组 1,000 次等宽更新。一条每次整栏重画，一条用新版。把每一对画面叠起来逐像素核对，**1,000 对，全部相同**。

## 鼠标划过去，图标照样跳舞。白干的活，砍掉 77.9%。

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/launch/hover.png">
    <img src="docs/flavor-mac/launch/hover.gif" width="840" alt="在模拟指针下，程序坞图标依次放大，光效沿着底板移动">
  </picture>
</p>

旧版每一帧都把所有图标的位置、大小、透明度重新写一遍。现在谁动了才给谁写，连哪一项没动都算清楚。

**24 个图标，横扫 240 帧。** 在 100% 缩放下，动画属性写入从 **17,280 次降到 3,814 次**。放大到哪儿，鼠标就点到哪儿。

<details>
<summary>把账摊开看 · 测法、原始计数和复现入口</summary>

两组数字都来自本版 Windows x64 离屏测试。菜单栏对照组强制整栏重画，新版局部更新 1,000 次。另查了菜单命中区、键盘焦点和辅助功能文本。程序坞对照组沿用 [alpha.2 的逐帧写法](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.2/apps/dock/src/scene.rs#L2151-L2159)，每帧 24 × 3 次。新版横扫时写位置 2,376 次、大小 1,414 次、透明度 24 次。24 组测试覆盖四种图标数量、两档缩放和三种动作，逐帧核对显示值与命中结果。

这里统计的是**整栏重绘次数和动画属性写入次数**。实际帧率、整机 CPU 占用和续航得在你的机器上另测。

[查看测试和复现命令](docs/flavor-mac/BUILD.md#replay) · [菜单栏像素比对](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.3/apps/dock/src/menubar/flyout/label_tests.rs) · [程序坞逐帧比对](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.3/apps/dock/src/scene/slot_tests.rs)

</details>

## 游戏开大，队友留着。浏览器那首歌，给我小点声。

![虾条戴着耳机坐在调音台后，把音乐推子拉回爪边，游戏那路推到最远，蜂后在旁边跳舞](docs/flavor-mac/ignition/mix.webp)

以前要先打开声音面板，再展开「应用音量」。现在对着菜单栏的喇叭，**右键直达混音器，左键切换设备**。再也不用为了压住一个网页，把整支队伍一起拧小声。

## 还往蜂巢里塞了什么？

- **反重力，别弹窗。** 查询 Antigravity 额度时优先读桌面端。需要调用命令行时，单独关掉这一次查询的自动更新，免得后台查个余量还蹦出一扇终端。
- **主屏全屏了，副屏接着干。** 程序坞卡片会看两块屏幕。副屏还看得见的卡片继续更新，藏起来的少做无用功。
- **把日期印在壁纸上。** 字色能从壁纸里取。位置锁好，点下去还能选中后面的桌面图标。
- **给自己留句话。** 往程序坞塞一张短句卡，点一下换一句。键盘、鼠标和耳机也有了专门的电量卡，支持的设备连上才出现。
- **给虾条找个搭档。** 在设置里描述一只新吉祥物，交给本机的 Codex 或 Claude Code 绘制。也能复制说明，带回你在别处画好的角色。

**配料表第一位是 Windows。Mac？那是口味。这次加了火箭燃料。**

<details>
<summary>第一次来？进蜂巢看蜜蜂送信、串门，再看看虾条怎么举铁</summary>

**戴皇冠的蜂后代表 Codex 主任务，每只工蜂代表一个子任务。** 鼠标停在花田上，点一下成员的名字，跟着它飞。它去见蜂后时，带的是一条消息，还是一罐蜂蜜？

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/hive/report.png">
    <img src="docs/flavor-mac/hive/report.gif" width="752" alt="小葵送来一封信，蜂王点头回应，皇冠上的红宝石闪了一下">
  </picture>
</p>

汇报完，接着干。交完活呢？一头钻进被窝，掉个头，再从枕头边探出脸来。

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/hive/dorm.png">
    <img src="docs/flavor-mac/hive/dorm.gif" width="752" alt="蓝莓钻进被窝，掉头露出小脸，闭眼睡着了">
  </picture>
</p>

**小葵**　「先别替我关灯。今晚约了栗子。」

点开「生活」，陪小葵去串门、吃饭、看场电影。回家换床品，点一盏蜂蜜灯。朋友上门时，看看翅膀的颜色，猜猜来的是谁。你去逛你的，Codex 继续跑任务。

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/launch/visit.png">
    <img src="docs/flavor-mac/launch/visit.gif" width="704" alt="栗子来串门，两只小蜜蜂在月亮窗前碰面">
  </picture>
</p>

[去看看小葵睡着的样子和她常去的地方](docs/flavor-mac/updates.md#after-hours)

在「外观」里选 **液态玻璃**，打开「程序坞光效」。沿着程序坞慢慢划过去，一小片光跟着指针走。再看玻璃边缘，壁纸的倒影在那里轻轻拐了个弯。

壁纸左边是雪山，右边是夜空。液态玻璃菜单栏可以一边用黑字，一边用白字。点开控制中心，拖动胶囊滑块调亮度和音量。

<p align="center">
  <img src="docs/flavor-mac/launch/center-light.png" width="43%" alt="浅色控制中心">
  <img src="docs/flavor-mac/launch/center-dark.png" width="43%" alt="深色控制中心">
</p>

下载图标跳了一下，文件到了。**拽住文件名或缩略图，直接拖进应用。** 改主意就按 `Esc`。

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/zh/downloads.png">
    <img src="docs/flavor-mac/downloads-zh.gif" width="325" alt="程序坞里的下载列表沿弧线展开，最新的海报紧挨着下载图标">
  </picture>
</p>

量词没印错。包装上那只猫会跑到菜单栏散步，偶尔还举个铁。

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/flavor-mac/xiatiao.png">
    <img src="docs/flavor-mac/xiatiao.gif" width="520" alt="像素猫虾条蹦起来，眼睛变成爱心，转身举铁">
  </picture>
</p>

[再看七项亮点](docs/flavor-mac/launch/highlights.png) · [翻开角色画集](docs/flavor-mac/hive/README.md)

</details>

<a id="install"></a>
## 把虾条接回家

1. **先退出旧版。** 退出 Muelle 或 MAC-Flavor Windows 和设置窗口，备份共用的 `%APPDATA%\Muelle`。在[发布页](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.3)核对所选文件的 SHA-256。设置程序需要 WebView2。
2. **两种装法，选一种。** [EXE](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64-setup.exe) 安装到当前用户。普通首次安装会启动程序坞并开启登录自启，可以在设置里关闭。用[便携 ZIP](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64.zip) 时，完整解压到新文件夹，把两个程序放在一起，运行 `mac-flavor-windows.exe`。
3. **想看蜜蜂？** 开启菜单栏和「显示灵动岛」，给花田留些空位。蜂群读取本机 Codex 任务，分享屏幕前留意任务名。
4. **想回退？** 先关闭本版自启并退出程序。安装版从 Windows「已安装的应用」卸载，便携版直接换回原目录。两版都退出后，按需还原备份。只给在用的版本开自启。

首次用安装包新建配置时，可以勾选关闭更新检查、AI 额度和天气。已有配置沿用原选择。AI 额度会用已登录客户端的凭据向对应服务查询，天气也会联网。[完整隐私说明](docs/flavor-mac/PRIVACY.md)

<details>
<summary>演示说明与美术来源</summary>

点火、计分牌和调音台是本版主题插画。程序坞跟光动图沿用此前的模拟指针演示，文中的计数来自本版单独测试。

程序坞演示在离屏合成树里使用透明模式。控制中心由程序用示例数据离屏绘制。蜂巢小剧场是为画集创作的动画，程序内的汇报和交付由任务进度触发。菜单动图来自早期预览版的离屏绘制，指针和字幕为后期添加。92% 来自一次实际快照。外设、文件名等使用示例数据，下载动画已放慢，虾条的动作来自设置页。

下载版 0.2.0-alpha.3 沿用原来的蜂形，菜单栏里的入睡动作和画集短片一致。工蜂飞行动画使用 Re-Logic《泰拉瑞亚》的 Honey Bee 素材。游戏美术版权归原权利人所有。[美术来源与分层原稿](docs/flavor-mac/hive/README.md)

</details>

基于 [Muelle 0.1.55](https://github.com/crafter-station/Muelle/tree/6aeb2459ae4e1b3dacbc999a43687a18bb88022e) 改作。感谢 [Cristian Olivera](https://github.com/CristianOlivera1) 和 [Muelle 的贡献者们](https://github.com/crafter-station/Muelle/graphs/contributors)。

[改版源码](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/flavor-mac) · [构建指南](docs/flavor-mac/BUILD.md) · [上游说明](README.upstream.md) · [代码许可 MIT](LICENSE)
