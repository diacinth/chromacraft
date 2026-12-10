# Changelog

本项目的所有显著变更记录于此文件，格式遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

## [Unreleased]

### Fixed
- Windows：屏幕抓取（BitBlt/GetDIBits）失败时不再把无效数据当作取色结果，放大镜显示"屏幕抓取失败"警示并禁止确认（锁屏、安全桌面等场景）；macOS/Linux 同步补齐失败判定

## [0.6.0] - 2026-12-10

首个公开版本。

### Added
- **全局热键取色**：`Ctrl+Alt+C` 唤起 7×7 像素放大镜，左键确认、`ESC` 取消
- **点击不穿透**：取色期间左键被拦截（Windows 低级鼠标钩子 / Linux X11 指针抓取），不会误触下层窗口
- **多颜色格式**：HEX / RGB / HSL / HSV / CMYK 一键复制
- **调色板**：可视化编辑颜色，历史色板持久化
- **系统托盘常驻**：单实例运行、最小化到托盘、后台低功耗心跳、优雅退出
- **中英双语 / 明暗主题**：即时切换（界面、托盘菜单、悬浮提示全量同步），配置自动保存
- **macOS 屏幕录制权限引导**：未授权时主界面显示警示横幅与"去授权"按钮，并阻止进入取色态
- **多显示器支持**：三平台放大镜窗口在光标所在显示器内做边缘翻转与 Clamp（支持负坐标副屏）
- **macOS Retina 支持**：高分屏下像素采样按物理像素换算，取色准确
- **内嵌 CJK 字体子集**：Linux 无中文字体环境也能正常显示界面（Noto Sans CJK 子集，SIL OFL 1.1，随包附带许可）

### 平台与分发
- 发布产物：Windows x64 / Linux x64（zip 绿色版）、macOS arm64 / x64（`.app` bundle，ad-hoc 签名）
- GitHub Actions 三平台 CI（check / test / clippy）与 tag 触发的自动发布（附 SHA256 校验）
- Linux 托盘走 D-Bus StatusNotifier（ksni），Xfce/KDE 原生支持
- 源码 MIT 许可；内嵌字体单独适用 SIL OFL 1.1

### Known Limitations
- Linux Wayland 会话：取色经由 XWayland，仅能抓取 X 应用窗口；点击拦截不可用（原生 Portal 支持计划中）
- Linux `ESC` 硬件事件监听需 `/dev/input` 读权限，无权限时自动回退轮询
- macOS 产物未做 Apple 公证，首次打开需右键 → 打开绕过 Gatekeeper

[Unreleased]: https://github.com/diacinth/chromacraft/compare/v0.6.0...HEAD
[0.6.0]: https://github.com/diacinth/chromacraft/releases/tag/v0.6.0