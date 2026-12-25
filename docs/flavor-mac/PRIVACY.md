# MAC-Flavor Windows · 隐私说明

程序坞把偏好和缓存保存在本机。为兼容原版和早期预览版，仍使用 `%APPDATA%\Muelle` 和 `%LOCALAPPDATA%\Muelle`。两个版本共用这些目录。提交问题前请检查诊断报告，特别是文件路径、截图、设备名和账号信息。

- **蜂群**在本机读取 Codex 的任务索引和相关事件，提取任务名、成员关系、时间和协作状态。面板可能显示私有任务名。运行前设置 `MUELLE_DISABLE_HIVE=1` 可关闭观察。
- **AI 额度**使用已登录客户端的本地身份向对应服务查询。Codex 离线时可从本机的会话尾部提取额度和重置时间。额度缓存不会保存登录令牌。
- **天气和壁纸**会访问天气、城市定位或图片服务。选择天气定位时可能发送近似坐标。所选壁纸从 GitHub 下载，应用会核对文件摘要。
- **更新**只检查本项目的发布渠道。旧的便携预览包没有签名安装程序。联网请求会让相应服务看到请求方 IP。
- **通知与外设**依赖 Windows 权限和本地设备状态。Claude Code 通知可在启用时写入本地钩子。关闭该选项会移除应用写入的钩子。

## English

Preferences and caches stay in the original `Muelle` folders for compatibility. Inspect diagnostic reports and screenshots for private details before sharing them.

Hive reads the local Codex thread index and event metadata. The panel may display task titles. Set `MUELLE_DISABLE_HIVE=1` before launching to disable the reader. Usage indicators can query a provider with local credentials and use local quota events as a fallback. Access tokens are excluded from the quota cache.

Weather and city lookup may send approximate coordinates to their providers. GitHub serves selected wallpapers and release information. Remote services see the requesting IP address. Notifications and accessory status use Windows permissions and local device information. Enabling Claude Code notices can add local hooks. Turning them off removes the app’s hooks.
