# Changelog

All notable changes to this project are documented in this file. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versioning follows [Semantic Versioning](https://semver.org/).

本项目的所有显著变更记录于此文件，格式遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

## [0.10.0] - 2026-12-16

### Added
- History palette expanded from 7 to 20 colors (smaller swatches fit on one row; the oldest is evicted when full) plus export: the ⤓ button on the history row exports .gpl (GIMP/Krita palette) or a HEX list .txt via a non-blocking background file dialog with success/failure toasts (Linux uses xdg-portal, no GTK dependency)
- Developer formats for auto-copy: Android (0xFFRRGGBB) / SwiftUI (Color(red:green:blue:)) / Flutter (Color(0xFFRRGGBB)); copy-channel only, no detail cards; old configs stay compatible
- Start-at-login toggle (Settings → General): Windows registry Run / macOS LaunchAgent / Linux XDG autostart, with state read live from the system; every entry carries --tray so login starts silently in the tray
- Lightweight update check: queries GitHub Releases once in the background at startup (8s timeout); a newer version pops a dialog — Download opens the release page, Skip this version is persisted (no more nagging for that version), or Later; Settings → About shows the same hint in orange; no dialog while picking (deferred until back on the detail page); silent when up to date or on failure; never auto-updates
- Linux X11: without /dev/input read permission the picking section in Settings shows a warning suggesting joining the input group (sudo usermod -aG input $USER) and re-login, so short ESC presses are not missed

### Changed
- The loupe sends viewport commands only when position/size actually changes (prevents window jitter on X11; smoother cursor tracking)
- History swatches size themselves to the available width (few colors = larger dots; a full 20 stays on one row without wrapping); hovering shows the color value (follows the copy-format setting); format cards align with the toolbar's right edge; the light/dark gradient strip is wider
- Settings panel widened with a right margin so long English labels are no longer clipped; combo boxes / checkboxes are right-aligned to the panel edge, with widths measured from all options in the current language (no width jumps when switching options)

### Fixed
- Hotkeys, tray menu and second-instance wake-up all stopped working after hiding/minimizing (always on macOS): eframe 0.38 runs only the logic hook while the window is invisible, so the event pump now runs from both entry points and background wake-up is reliable again
- No UI rendering while minimized (only the hotkey/tray heartbeat keeps running): avoids crashes from render-layer buffer allocation failures after minimize/system sleep on faulty GPU state; the window repaints automatically on restore
- Linux X11 input-group hint now probes keyboard device readability live: the hint disappears on relaunch after joining the input group (no system reboot needed) and no longer false-alarms outside picking mode
- Wayland: the first-frame size request under --tray is retried when ignored by the compositor, so the window reliably shrinks to invisible instead of leaving the main panel on screen; transient input no longer flashes the main window back after minimize/hide (only the first mouse press after a 1s grace period wakes it); hotkey/tray wake-up is unaffected
- macOS: the menu-bar tray item shows only the icon, without the app name text
- macOS: pick clicks/wheel no longer pass through to windows underneath (CGEventTap interception, requires Accessibility permission); without the grant the detail page shows an orange one-click link to System Settings, and granting takes effect immediately without a restart (interception is retried automatically)

### 新增
- 历史色板扩容 7→20 色（色点缩小单行容纳，满后淘汰最旧）+ 导出：历史行 ⤓ 按钮可导出 .gpl（GIMP/Krita 调色板）或 HEX 列表 .txt，后台文件对话框不阻塞界面，完成/失败 toast 提示（Linux 走 xdg-portal，不引入 GTK 依赖）
- 自动复制新增开发者格式：Android（0xFFRRGGBB）/ SwiftUI（Color(red:green:blue:)）/ Flutter（Color(0xFFRRGGBB)），仅复制通道不加详情卡，旧配置兼容
- 开机自启开关（设置常规区）：Windows 注册表 Run / macOS LaunchAgent / Linux XDG autostart，状态以系统为准；自启项统一携带 --tray 参数，登录时静默进托盘不弹窗
- 轻量更新检查：启动后台查一次 GitHub Releases（超时 8 秒），发现更高版本主动弹窗提示：前往下载一键跳 Release 页 / 跳过此版本（持久化，同版本不再打扰）/ 稍后；设置关于区同步橙字提示；取色态不弹窗（回详情页再提），无更新/失败静默不打扰，不自动更新
- Linux X11：无 /dev/input 读权限时设置取色区显示警示，提示加入 input 组（sudo usermod -aG input $USER）后重新登录，避免 ESC 短按漏检

### 变更
- 取色放大镜 viewport 命令改为仅位置/尺寸变化时下发（X11 防窗口抖动，跟手更稳）
- 历史色点按可用宽度自适应大小（色少大点、满 20 色单行铺开不换行），hover 显示颜色值（跟随复制格式设置）；格式卡右缘与工具栏对齐，明暗渐变竖条加宽
- 设置面板加宽并留右边距：英文长文案不再被窗口右缘裁切；下拉框/勾选框统一右对齐贴面板右缘，宽度按当前语言全部选项实测自适应（切换选项不跳宽）

### 修复
- 隐藏/最小化后热键、托盘菜单、第二实例唤醒全部失效（macOS 必现）：eframe 0.38 窗口不可见时只跑 logic 钩子不跑 ui，事件泵已移入双入口，后台唤醒恢复可靠
- 最小化期间不再绘制界面（仅保留热键/托盘心跳）：避免最小化/系统睡眠后 GPU 异常时渲染层分配缓冲失败导致进程崩溃，恢复窗口时自动重绘
- Linux X11 input 组提示改为实时探测键盘设备可读性：加入 input 组后重开软件提示即消失（无需重启系统），未进取色态时不再误报
- Wayland：--tray 启动首帧尺寸请求被 compositor 忽略时自动重试，窗口可靠缩至隐形不再残留主面板；最小化/隐藏后不再被瞬时输入误触发闪弹回主界面（隐藏 1 秒保护期后的首次鼠标按下才唤回），热键/托盘唤回不受影响
- macOS：菜单栏托盘只显示图标不再附带应用名文字
- macOS：取色点击/滚轮不再穿透到下层窗口（CGEventTap 拦截，需辅助功能权限）；未授权时详情页橙字引导一键跳转系统设置，授权后无需重启即时生效（自动重试安装拦截）

## [0.9.0] - 2026-12-14

### Added
- 详情页 WCAG 对比度评级（设置页开关，默认关闭）：开启后色卡下方新增单行——可点击背景色块（默认黑，点击可选吸管取色或调色板选色，只改对比背景不影响当前取色）+ 当前色作文字的 Sample Text 预览条 + 对比比值与 AAA / AA / AA大字 / 不达标评级徽章（中英双语）；背景色持久化，关闭时面板保持原高度
- 取色态方向键微调：按方向键将光标移动 1px（真实移动，所见即所取），支持按住连续微调（首按立即，250ms 后每 50ms 一步；Windows / macOS / X11）
- 取色态滚轮调节采样范围：3×3 至 15×15 七档，放大镜窗口尺寸固定、格子随档数缩小，footer 显示当前档位；档位持久化，恢复默认回到 7×7（Windows / macOS / X11；Wayland 系统取色器不适用）

### Fixed
- 调色板 CMYK 模式：第四行滑条不再撑破面板导致底部确定/取消按钮被裁切（CMYK 下自动压缩预览条高度与行距，总高不变）

## [0.8.0] - 2026-12-14

### Added
- 设置面板（工具栏 ⚙ 按钮，与调色板面板互斥展开）：全局热键 / 取色 / 常规 / 关于分区
- 取色全局热键可配置：设置页按键录制即时生效（Windows/X11 重注册，失败自动回滚并提示被占用；Wayland 经 GlobalShortcuts portal，新热键下次启动生效）；托盘菜单文案随配置动态同步；启动注册失败在设置页显示警示
- 取色后自动复制（可选开关）+ 复制格式记忆：手动复制过的格式即下次自动复制的格式，也可在设置页指定
- 设置页常规项：语言 / 主题 / 关闭按钮行为（每次询问 / 最小化到托盘 / 退出）下拉配置
- 恢复默认设置（二次确认；重置热键/语言/主题/关闭行为/复制选项，历史色板保留）
- 关于分区：版本号 / 简介 / 作者 / 仓库链接 / 许可说明

### Fixed
- 热键录制：Ctrl+C / Ctrl+X / Ctrl+V 可被正确录制（egui 默认将其转为剪贴板事件并吞掉按键事件，录制态已反向还原；macOS 对应 Cmd 组合）
- 热键录制：按下与当前热键相同的组合不再被系统吞掉（录制期间临时注销全局热键，退出录制自动恢复）
- 热键录制：不再对修饰键自身及同帧后续主键误报“无效组合”；错误提示期间其它 UI 交互（如切换语言）即时响应
- 热键录制：Win/Super 系统组合键不参与录制且不误报（Win+R 等由系统处理，无法注册为全局热键）
- 设置页切换语言：面板内所有文案（含已显示的热键错误提示）同帧即时跟随新语言（错误改存类型而非文案，渲染时按当前语言现取）

## [0.7.0] - 2026-12-11

### Added
- Linux Wayland：**取色功能完整可用**——系统原生 PickColor portal（GNOME/KDE 自带取色器，实时瞄准、点击取色、ESC 取消，壁纸与原生 Wayland 窗口均可取色；Wayland 安全模型禁止应用直接读屏，放大镜外观由系统提供）
- Linux Wayland：全局热键 Ctrl+Alt+C 走 GlobalShortcuts portal（GNOME 45+/KDE）；另支持 `--pick` 参数经单实例唤醒直接取色（供系统自定义快捷键绑定）
- Linux：Wayland 会话检测；托盘隐藏态下从 Dash 点窗口项/Alt-Tab 切回时自动恢复主界面（失焦→重新获焦即唤回）
- Linux：.desktop 提供“取色 / 打开主界面”动作项（GNOME Dash 右键菜单）；窗口 app_id 对齐 .desktop，Dash 显示应用自己的图标
- 命令行：支持 `--help` / `--version` 标准参数（打印即退，不起 GUI）

### Changed
- 关闭确认对话框：“记住我的选择”勾选框完全决定持久化——勾选写入所选行为，不勾选清除已记住行为（下次关闭重新询问）；右键关闭按钮可随时重选

### Fixed
- Linux：Wayland 会话下启动直接显示详情面板（原“取色态+隐藏窗口”启动在 X11 热键不可达时会永久失联）
- Linux：Wayland 会话下跳过 X11 指针/键盘抓取（XWayland 下抓取会“成功”但截不到事件，导致点击确认与 ESC 失效、永久卡在取色态）
- Linux：Wayland 下最小化/关闭到托盘生效（winit 在 Wayland 上隐藏/最小化窗口为空操作，改用 1×1 透明小窗等效隐藏）
- Linux：自动安装用户级 .desktop 与图标（portal 注册 app_id 需校验应用存在）
- 单实例唤醒区分 `--pick`/展示载荷，第二实例不再静默退出无响应
- Windows：屏幕抓取（BitBlt/GetDIBits）失败时不再把无效数据当作取色结果，放大镜显示"屏幕抓取失败"警示并禁止确认（锁屏、安全桌面等场景）；macOS/Linux 同步补齐失败判定
- 文档：README 补充虚拟机（VirtualBox）Wayland 客户机窗口全黑的软件渲染解法（`LIBGL_ALWAYS_SOFTWARE=1`）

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
- Linux `ESC` 硬件事件监听需 `/dev/input` 读权限，无权限时自动回退轮询
- macOS 产物未做 Apple 公证，首次打开需右键 → 打开绕过 Gatekeeper

[0.10.0]: https://github.com/diacinth/chromacraft/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/diacinth/chromacraft/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/diacinth/chromacraft/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/diacinth/chromacraft/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/diacinth/chromacraft/releases/tag/v0.6.0