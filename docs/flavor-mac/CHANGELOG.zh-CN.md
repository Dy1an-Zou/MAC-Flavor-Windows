[MAC-Flavor Windows 首页](../../README.md) · **简体中文** · [English](CHANGELOG.en.md)

# MAC-Flavor Windows 更新记录

[蜂巢施工日志](updates.md) · [本版](#alpha-3) · [Alpha 2](#alpha-2) · [Alpha 1](#alpha-1) · [开发中](#unreleased) · [构建方法](BUILD.md) · [隐私说明](PRIVACY.md)

<a id="alpha-3"></a>
## 0.2.0-alpha.3 · 虾条，点火。

[EXE 安装包](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64-setup.exe) · [便携 ZIP](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.3/MAC-Flavor-Windows-0.2.0-alpha.3-windows-x64.zip) · [发布说明与 SHA-256](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.3) · [安装与回退](../../README.md#install)

- **安装**　从仅提供 ZIP 到同时提供当前用户的 EXE 安装包。安装向导支持简体中文、英语、西班牙语和法语。新配置可一次关闭更新检查、AI 额度和天气，升级保留已有选择。
- **菜单栏**　等宽时钟和输入法标签可以单独更新。两条离屏菜单栏对照 1,000 次，整栏重绘从 1,000 次降到 0 次，1,000 对画面逐像素一致。文字宽度或布局变化时仍会整栏重绘。
- **程序坞**　相同的图标属性不再每帧重写。24 个图标、100% 缩放、横扫 240 帧时，位置、大小、透明度合计从 17,280 次写入降至 3,814 次，减少 77.9%。隐藏和恢复时核对主副屏卡片的可见性。[测试与复现](BUILD.md#replay)
- **声音**　右键喇叭直达应用混音器，左键保留设备列表。把某个应用的音量拉到零后，更容易看清它的静音状态。
- **桌面**　添加可锁定的桌面日期、短句卡、受支持配件的电量卡和吉祥物创作工具。
- **Antigravity**　先查可用的桌面会话。命令行回退仅执行额度读取，并为这次调用禁用 CLI 自更新，避免更新程序另开终端。

本次同时重建程序坞和设置程序。两个下载均为未签名的 Windows x64 社区预发布包。请先退出旧版并备份 `%APPDATA%\Muelle`。

<a id="alpha-2"></a>
## 0.2.0-alpha.2 · 一头钻进星星被

[下载 Windows x64 便携包](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.2/MAC-Flavor-Windows-0.2.0-alpha.2-windows-x64.zip) · [发布说明与 SHA-256](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.2) · [本版源码](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/mac-flavor-windows-0.2.0-alpha.2)

- 菜单栏里的蜜蜂从左边或右边飞回宿舍，头朝里钻进被窝，在里面掉头，再从枕头边探出脸来。
- 工蜂盖绿色星星被，蜂后盖莓红色。被面随蜜蜂移动而鼓起，被边固定在床沿，起床时也不会被扯走。
- 关闭动画后直接显示安睡姿势。程序沿用原来的蜂形，入睡动作和[画集短片](hive/dorm.gif)一致。「生活」里的卧室没有改动。

这是未签名的 Windows x64 便携包。切换前请退出旧版并备份 `%APPDATA%\Muelle`。[安装与回退](../../README.md#install)

<a id="alpha-1"></a>
## 0.2.0-alpha.1 · 公开预发布版

[下载 Windows x64 便携包](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/mac-flavor-windows-0.2.0-alpha.1/MAC-Flavor-Windows-0.2.0-alpha.1-windows-x64.zip) · [发布说明与 SHA-256](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.1) · [本版源码](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/mac-flavor-windows-0.2.0-alpha.1)

程序坞和设置程序改名为 **MAC-Flavor Windows**。这一版提供未签名的便携 ZIP，不含安装器。沿用原来的偏好、固定项目和缓存目录。

### 从预览版更新，或切回旧版

1. 在旧版里关闭开机启动，退出程序坞和设置窗口，备份共用的 `%APPDATA%\Muelle`。保留旧版目录。
2. 核对 ZIP 的 SHA-256，解压到新目录。把同一包里的 `mac-flavor-windows.exe` 和 `mac-flavor-windows-settings.exe` 放在一起，启动前者。设置窗口需要 WebView2。
3. 窗口动画改用进程外的 Windows 事件通知。旧版的窗口动画 DLL 已停用，无需复制。只给正在使用的版本开启开机启动。
4. 回退时先关闭本版的开机启动，退出程序坞和设置，从旧目录启动原程序。要还原偏好，请在两个版本都退出时恢复备份。

### 程序坞与菜单栏

- 液态玻璃主题下，Windows 提供实时背景模糊，程序坞边缘折射本机壁纸。开启「程序坞光效」后，指针移到哪儿，高光就跟到哪儿。
- 图标底板的圆角过渡更平滑，重新调整了留白、高光和阴影。也可以保留应用原始图标。
- 使用液态玻璃菜单栏和默认透明度时，左右两端能按各自下方的壁纸分别选择浅色或深色文字。自定义着色、高对比度等情况沿用主题或系统配色。
- 控制中心的面板和内层卡片采用同心圆角，减淡白边。亮度和声音改用胶囊滑块，面板展开时文字等比缩放。
- 展开「应用音量」后可以分别调节正在发声的应用，点应用图标切换静音。扬声器和麦克风仍可单独调节。
- 仅驻留托盘的应用不再额外占一个程序坞位置，已固定的图标仍然保留。下载列表优先读取 Windows 缓存的缩略图，缺图时在后台尝试从本地图片生成预览。

### 蜂巢生活

- 在「蜂群」面板切到「生活」。小葵可以到栗子家串门，也能去餐厅、酒吧或影院。七类家居各有三种选择，搭配保存在本机的 `hive-life.json`。
- 访客和成员头像用翅膀颜色区分工蜂。工蜂摘下头饰，脚下不再显示色条。蜂后保留皇冠，任务条上的工蜂沿用蓝色翅膀。

### 系统交互与修复

- 「设置 → 系统」增加 Mac 风格通知。可识别的普通文字通知在右上角显示，支持浅色、深色和磨砂背景。指针靠近时显示 Windows 原通知。带回复、媒体或操作按钮的横幅保留原控件。高对比度、显示器右侧缺少安全空间或无法确认通知内容时保留系统界面。
- 「设置 → 菜单栏」增加全局应用菜单。菜单随前台应用切换，可在已展开的菜单之间横移。文件资源管理器有「前往」，「窗口」能切换同一应用的多个窗口。空间不足时，菜单收进省略号。
- 「设置 → 系统」可开启 Mac 键盘快捷键。用左或右 Win 作为 ⌘，用 Alt 作为 ⌥。⌘ 空格搜索，⇧⌘N 在文件资源管理器中新建文件夹，⌘I 打开属性。Win+L 仍锁屏。此项默认关闭。
- 拖文件时尊重复制、移动和来源限制。遇到同名卸载项会转到 Windows 设置。快捷方式暂时失联时保留固定分组。
- 隐藏任务栏前检查守护进程。唤醒或资源管理器重启后，主屏和副屏重新预留程序坞空间。窗口离开管理范围时释放 Genie 对它的动画设置。
- 滚轮从当前设备的音量起算并保留静音。声音和隐私面板跟随系统麦克风状态。取消拖动托盘图标后不会误点其他图标。换音乐目录时先保存并释放旧曲目。
- 固定蜂群面板后可以回编辑器工作。大段输出保留之前的汇报。所有屏幕都隐藏组件时暂停读取。离线额度按事件时间选择，跳过已重置的窗口。
- 搜索清理过期结果，修正拼音替换和函数括号计算。导入设置会等之前的保存结束，并在验证通过后才更新备份。
- 在副屏点击固定文件夹时，列表跟着副屏图标打开。宠物窗口创建失败后会等下一次机会再试。
- 设置页按需加载语言包。退出和卸载时保留共享配置与恢复备份。

<a id="unreleased"></a>
<a id="mac-flavor-windows--尚未发布"></a>
## 开发中

后续工作见 [`flavor-mac` 提交记录](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/commits/flavor-mac/)。下载包的内容以对应的[发布记录](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases)为准。

---

以下是历史版本。旧版文件名、窗口动画 DLL、更新渠道和验证结果只适用于当时的包。

## 0.1.46 预览版 2 · 2026 年 12 月 25 日

[下载 Windows x64 压缩包](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/flavormac-0.1.46-preview.2/Muelle-FlavorMAC-0.1.46-preview.2-windows-x64.zip) · [发布说明和校验值](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/flavormac-0.1.46-preview.2) · [本版源码](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/flavormac-0.1.46-preview.2)

### 工蜂交完活，有宿舍睡了

![Codex Hive · 新版纪念插画](hive/codex-hive.png)

打开菜单栏和「显示灵动岛」，给花田留出一段空位。**蜂后代表主任务，工蜂代表子任务。** 没有子任务时，只有蜂后。工作时镜头跟着一只蜜蜂走，花田在它身后滚动。工蜂去找蜂后汇报，聊完继续飞。交付时带上蜂蜜，回到宿舍，收起翅膀，盖上被子，最后才冒出 Zzz。

| 想看什么 | 怎么操作 |
| --- | --- |
| 这轮跑了多久，谁还在忙 | 悬停在花田上，看本轮用时、成员状态和最近协作。 |
| 换个任务 | 点面板左上角的任务名，或选「自动选任务」。切换显示不会暂停或重启任务。 |
| 盯住某个子任务 | 点蜂房或成员名字。选「恢复自动跟拍」交回自动选择。 |
| 留着面板 | 点「固定」。点「更多记录」查看最近的协作，选中工蜂后可以重看汇报或交付。 |

[查看面板](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.1/docs/flavor-mac/hive/panel.png) · [切换任务](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/blob/mac-flavor-windows-0.2.0-alpha.1/docs/flavor-mac/hive/picker.png) · [汇报动画](hive/report.gif) · [回宿舍动画](hive/dorm.gif) · [LibreSprite 分层原稿和素材来源](hive/README.md)

### 本机读取与动画

- 蜂巢只读 `CODEX_HOME` 下的 Codex 索引与会话文件，未设置时使用 `%USERPROFILE%\.codex`。面板会展示任务名、成员、时间和事件类型，隐藏消息正文。分享屏幕时请留意任务名。
- 多块屏幕共用一个后台读取线程。首次读取从会话文件末尾开始，后续只处理变化。没有匹配的本机数据时会显示未连接或待同步。Codex 的本地格式变化可能影响识别。
- 关闭系统或组件动画后保留静态状态。切换任务、重新连接时不会自动重播旧的交付。空位不够时会让出位置，避免盖住其他菜单栏组件。
- 单独关闭蜂巢时，先退出 Muelle，在解压目录的 PowerShell 里运行下面两行。要恢复，退出程序，从资源管理器正常启动即可。

```powershell
$env:MUELLE_DISABLE_HIVE = '1'
.\muelle.exe
```

### 托盘右键和拖动

在「菜单栏图标」中把应用拖到「菜单栏」可常驻，拖回「已收纳」可收起。两组内都能拖动排序，空组也能接收图标。列表较长时，可用滚轮或拖到边缘滚动。修复了右键菜单容易失去响应、拖动结束后误点图标的问题。

### 下载、回退和验证

本包保持上游版本号 0.1.46。先退出 Muelle 和设置窗口，备份共享配置，完整解压到新目录后运行 `muelle.exe`。这是未签名的 Windows x64 社区预览版。已有配置请关闭上游自动安装和自动检查更新。回退时退出当前版本，从保留的旧目录重新启动。下方「第一次用，或者从原版切换」的步骤仍然适用。

本次重新编译了 `muelle.exe`。设置程序和窗口动画 DLL 与预览版 1 的发布包逐字节一致。Windows 原生测试通过 784 项，失败 0 项，跳过 140 项，涵盖本机任务读取、离屏悬停与跟拍、动画切换和托盘拖放。完整源码补丁从上游 0.1.46 回放后，184 个文件与发布分支一致。

---

## 0.1.46 预览版 1 · 2026 年 12 月 22 日

[下载 Windows x64 压缩包](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/download/flavormac-0.1.46-preview.1/Muelle-FlavorMAC-0.1.46-preview.1-windows-x64.zip) · [发布说明和校验值](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/flavormac-0.1.46-preview.1) · [本版源码](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/flavormac-0.1.46-preview.1)

第一次把「风味MAC」打成公开版。它基于 [Muelle 0.1.46](https://github.com/crafter-station/Muelle/tree/v0.1.46)，有独立的[开发分支](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/tree/flavor-mac)。设置里显示的 0.1.46 是上游版本号。

### 文件下好了，直接拖走

点一下程序坞的「下载」，最多 15 个最近的文件会沿弧线展开，最新的离程序坞最近。按住**文件名或缩略图**，拖到资源管理器文件夹或支持接收文件的应用里再松手。想取消就按 `Esc`。轻点仍然打开文件。

修复了指针刚离开扇形列表，拖动就中断的问题。现在列表会先收起，让 Windows 接手拖放。复制、移动或创建快捷方式取决于目标和按下的修饰键。

### 看进度，等它跳一下

<p align="center"><img src="progress.png" width="480" alt="从左到右分别是 25%、65%、暂停、出错、进度未知"></p>

| 下载图标 | 含义 |
| --- | --- |
| 白色圆环顺时针增长 | 浏览器向 Windows 报告了进度。这个比例可能包含同一浏览器的多项下载。 |
| 短圆弧转动 | 检测到下载，但总量未知，或几个窗口报告的数值不一致。 |
| 黄色或红色圆环 | 浏览器报告暂停或出错。 |
| 图标跳起，轻轻回弹 | 临时文件变成了正式文件。取消下载或直接复制一个文件进来不会触发。 |

识别范围是 Windows「下载」文件夹的第一层。支持识别 `.crdownload`、`.opdownload`、`.part`、`.partial`、`.download` 和 `.aria2`。另存到别处、直接写入最终文件名，或下载器只删除临时标记时，可能看不到圆环或完成提示。全屏、切换桌面或关闭系统动画时，程序会跳过弹跳提示。

### 鼠标充电，键盘照常显示

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="charging-dark.png">
    <img src="charging-light.png" width="324" alt="鼠标正在充电，电量 40%。同一接收器上的键盘电量 20%，未显示充电标记。">
  </picture>
</p>

在设置的「菜单栏」里打开「配件电量」。支持的 Logitech HID++ 设备报告正在充电时，菜单栏会出现绿色闪电，点开能看到「充电中」。同一接收器上的鼠标和键盘分别判断。只插上 USB 线、设备没有报告充电状态时，不会凭连接方式猜测。图中数据为示例。

### 这包还有什么

- **AI 额度余量**显示还剩多少。菜单栏项目可调整顺序，声音菜单里可以分别调扬声器和麦克风。
- **菜单栏图标**会尽量显示应用名称，收纳的图标可直接操作。外设菜单合并显示同一接收器下的鼠标和键盘。
- **虾条**加入原有的吉祥物。它会在菜单栏空位走动、停下、举铁。修复了走到边缘或切换动作时的横向跳位。已有角色选择会保留。
- **回收站**沿用单击打开系统回收站的操作。

### 第一次用，或者从原版切换

1. 这是未签名的社区预览包，面向 Windows x64。先退出已运行的 Muelle 和设置窗口。已有配置可先备份 `%APPDATA%\Muelle\config.json`。
2. 把 ZIP **完整解压到新目录**，保留三个程序文件在一起，双击 `muelle.exe`。`muelle-settings.exe` 打开设置，需要 WebView2 运行时。不要覆盖原安装目录。
3. 看不到入口时，确认「程序坞」里的「显示下载」和「菜单栏」里的「显示菜单栏」已打开。扇形展开适用于横向程序坞。新配置默认选中虾条。
4. **旧配置与原版共用。** 原版的更新通道可能把程序换回上游版本。新配置默认关闭「自动检查更新」和「自动安装更新」。若旧配置已开启，请在「更新」里先关闭「自动安装更新」，再关闭「自动检查更新」。以后从[这里](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases)下载新版，退出后换到新目录。
5. 回到原版时，先退出风味MAC，再启动原版。如果给解压版开过开机启动，先在设置中关闭它。要恢复原来的偏好，请在两边都退出后还原备份。

新配置沿用 Muelle 的 AI 余量和天气选项，默认开启。前者会使用本机已登录客户端的凭据向对应服务查询，后者会请求天气服务。不需要时可在设置中关闭。压缩包不附带用户配置或登录信息。

### 这次怎么验证的

在同一套拖放代码的 Windows 本机版上，手动把带中文和空格的测试文件拖到另一个进程，接收副本的 SHA-256 与源文件一致。还实测了鼠标充电、未知进度转圈、完成跳动和取消无跳动。上面的固定百分比、暂停和出错来自 Windows 离屏绘制测试，各浏览器的进度上报方式会有差异。

[从源码构建](BUILD.md) · [上游更新记录](../../CHANGELOG.md) · [MIT 许可](../../LICENSE)
