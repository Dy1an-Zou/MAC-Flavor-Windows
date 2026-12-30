# MAC-Flavor Windows · 隐私说明

[English](#english) · [更新记录](CHANGELOG.zh-CN.md#alpha-3)

**0.2.0-alpha.3** 与原版 Muelle、早期预览版共用本机的 `%APPDATA%\Muelle`（偏好）和 `%LOCALAPPDATA%\Muelle`（缓存等）。换目录解压后，旧设置仍可能生效。分享屏幕、截图或诊断报告前，请检查任务名、通知、文件路径、设备名和账号信息。

### 安装与角色创作

- **安装器**只为当前 Windows 用户安装。常规首次安装会启动程序坞并设置登录自启，可在设置里关闭。第一次创建配置时，可以同时关闭更新检查、AI 额度和天气。已有配置不会被这个选项改写。便携包也会读取已有设置。
- **创建吉祥物**时，所选的本机 Codex 或 Claude Code 客户端会处理你的描述和可选的参考图，使用对应账号和额度。使用手动方式时，由你决定把说明和图片发到哪里。浏览在线图库会连接 `muelle.crafter.run`。选择发布时会上传角色设计，撤回用的密钥保存在本机。

### 蜂巢、额度和 Claude 通知

- **蜂群**只读本机 Codex 的任务索引和相关会话事件，位置取自 `CODEX_HOME` 或 `%USERPROFILE%\.codex`。面板显示任务名、成员关系、时间和协作状态，隐藏消息正文。家居搭配等偏好另存为 `%APPDATA%\Muelle\hive-life.json`。启动程序坞前设置 `MUELLE_DISABLE_HIVE=1` 可关闭蜂群观察，移除此环境变量并重启即可恢复。
- **AI 额度**有单独的开关。程序使用本机已登录客户端的身份向对应服务查询。Codex 离线时可从本机会话末尾读取额度和重置时间。额度缓存不保存登录令牌。想停止后台查询，请同时关闭菜单栏的「AI 额度余量」和程序坞的「AI 剩余额度」。
- **Claude 通知**默认关闭。启用时可在 `%USERPROFILE%\.claude\settings.json` 添加 Claude Code 钩子。首次修改已有文件前会保留 `settings.json.bak-muelle`。项目名、会话标识和通知类型等暂存于 `%LOCALAPPDATA%\Muelle\claude`。问题和权限请求仍由你在 Claude Code 中回答。移走便携包之前，关闭此选项可移除应用添加的钩子。

### 桌面、声音和文件

- **液态玻璃**的程序坞边缘折射和菜单栏字色取样用的是本机壁纸。实时背景模糊由 Windows 提供。这两项效果无需抓取应用窗口。
- **窗口动画**使用进程外的 Windows 事件通知，不再需要旧版窗口动画 DLL。「神奇效果」会使用 DWM 缩略图，复制窗口所在屏幕区域，最小化时可在内存中保留快照，供还原动画使用。可在设置中关闭此效果。
- **下载列表**读取下载文件夹中的项目名和缩略图。Windows 没有缓存预览时，程序可以在本机读取图片生成缩略图。
- **文件架**会把拖入的文件复制到 `%LOCALAPPDATA%\Muelle\Shelf`。移除项目、关闭文件架或正常退出会清理副本。异常退出后，下次启动时清理遗留副本。
- **声音和外设**读取 Windows 提供的应用音频会话、设备状态、音量和静音信息。音量控制无需录制麦克风声音。

### 通知、菜单和快捷键

- **Mac 风格通知**只处理 Windows 正在显示的横幅。绘制普通文字通知时，程序通过 Windows 辅助功能接口读取发送方、标题和正文。渲染用的文字只保留在内存中，不写入日志或上传。此功能不申请通知历史权限。只在卡片显示期间检查指针是否靠近。预览就绪后，原横幅暂移到屏幕边缘之外。指针靠近、键盘聚焦或读取失败时恢复原横幅，点击、关闭和回复都由 Windows 处理。带回复框和自定义操作的通知直接显示 Windows 控件。
- **通知中心**是另一个功能。只有 Windows 支持且已授权时，面板才能读取当前通知的应用名、标题和正文。文字只留在打开的面板里。便携版可能无法申请此权限。
- **全局应用菜单**使用当前窗口的系统菜单、辅助功能接口或内置应用快捷键。展开「窗口」时会显示该应用的窗口标题。菜单标签和窗口列表只在本机使用。
- **Mac 键盘快捷键**默认关闭。启用后，程序通过本机键盘钩子识别支持的 Win 组合键，交给当前应用执行。此功能不记录输入内容，不读取剪贴板，也不改系统键位映射。搜索和开始菜单的按键设置独立生效。

### 其他联网功能

- **天气和城市搜索**可能向天气或地理编码服务发送近似坐标或搜索词。在线壁纸从 GitHub 下载，程序会核对文件摘要。联网时，对应服务能看到请求方 IP。
- **更新**只查询本项目的发布渠道。新配置默认关闭自动检查和自动安装，升级用户请检查已保存的选项。本次预发布提供未签名的 EXE 安装包和便携 ZIP，请到[发布页](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.3)手动下载并核对 SHA-256。

## English

[Release notes](CHANGELOG.en.md#alpha-3)

**0.2.0-alpha.3** shares its local preferences in `%APPDATA%\Muelle` and caches in `%LOCALAPPDATA%\Muelle` with Muelle and earlier previews. Your saved options can carry over to a fresh program directory. Check task titles, notifications, file paths, device names and account details before sharing your screen, screenshots or diagnostic reports.

### Installer and mascot creation

- **Setup** installs for the current Windows account. A normal first install starts the Dock and enables launch at sign-in. You can turn that off in Settings. The first-run privacy option disables update checks, AI usage and weather when creating a new profile. It leaves existing choices alone. The portable build also reads the shared profile.
- **Mascot creation** can send your description and optional reference image through the local Codex or Claude Code client using your own account and quota. With manual prompts, you choose where to send them. The online gallery connects to `muelle.crafter.run`. Publishing sends the character design to the gallery. The key for removing it stays on your computer.

### Hive, quota and Claude notices

- **Hive** reads the local Codex task index and related session events under `CODEX_HOME` or `%USERPROFILE%\.codex`. The panel shows task names, team relationships, timing and activity. Message bodies stay hidden. Room preferences are saved separately in `%APPDATA%\Muelle\hive-life.json`. Set `MUELLE_DISABLE_HIVE=1` before launch to disable the reader. Remove that variable and restart the dock to restore it.
- **AI quota** uses separate controls. The app can query providers with your signed-in clients’ credentials. When Codex is offline, it can read quota and reset times from the end of local session files. The quota cache excludes access tokens. To stop background queries, turn off both **AI quota** in the menu bar and **Remaining AI quota** in the dock.
- **Claude notices** are off by default. Enabling them can add Claude Code hooks to `%USERPROFILE%\.claude\settings.json`. The first edit to an existing file keeps a `settings.json.bak-muelle` backup. Short-lived files under `%LOCALAPPDATA%\Muelle\claude` include project names, session IDs and notice types. You answer questions and grant permissions in Claude Code. Turn notices off before moving the portable app to remove its hooks.

### Desktop, audio and files

- **Liquid Glass** samples local wallpaper for dock edge refraction and menu bar text colors. Windows supplies live background blur. These effects do not require capturing application windows.
- **Window animations** use out-of-process Windows event notifications. The old animation DLL is no longer required. The **Genie effect** uses a DWM thumbnail and copies the screen area occupied by the window. A snapshot may stay in memory while the window is minimized for use in the restore animation. You can disable this effect in Settings.
- **Downloads** reads names and thumbnails in the Downloads folder. If the Windows thumbnail cache has no preview, the dock can read a local image to generate one.
- **File shelf** copies dropped files to `%LOCALAPPDATA%\Muelle\Shelf`. Removing an item deletes its copy. Disabling the shelf or quitting normally clears the copies. After a crash, the dock clears leftovers on its next launch.
- **Sound and accessories** use Windows audio session data, device status, volume and mute settings. Adjusting volume does not require recording microphone input.

### Notifications, menus and shortcuts

- **Mac-style notifications** use Windows accessibility APIs to read the sender, title and body of an on-screen text banner. The renderer keeps this text in memory, never logs or uploads it, and does not request access to notification history. Only while a preview is active does the dock check for pointer proximity. Once a preview has rendered, the original banner moves just beyond the display edge. Pointer approach, keyboard focus or a read failure brings the original back. Windows handles all actions, including dismissal and replies. Interactive notifications retain their native controls throughout.
- **Notification Center** is separate. Where Windows supports it and grants access, the panel can read app names, titles and bodies of current notifications. Text stays in the open panel. Portable builds may lack the ability to request this permission.
- **Global menus** use the foreground window’s native menus, accessibility APIs or built-in shortcuts. The Window menu lists that application’s windows. Menu labels and window titles stay local.
- **Mac keyboard shortcuts** are off by default. When enabled, a local keyboard hook recognizes supported Windows-key combinations and passes the actions to the active application. This feature does not record typed content, inspect clipboard data or change the system keyboard layout. Search and Start key settings work independently.

### Other online features

- **Weather and city lookup** may send approximate coordinates or search terms to weather and geocoding providers. GitHub serves selected online wallpapers. The app verifies their file digests. Remote services see the requesting IP address.
- **Updates** check only this project’s release channel. Automatic checks and installation are off in new profiles. Review saved options after upgrading. For this prerelease, download the unsigned EXE installer or portable ZIP manually and check its SHA-256 on the [release page](https://github.com/Dy1an-Zou/MAC-Flavor-Windows/releases/tag/mac-flavor-windows-0.2.0-alpha.3).
