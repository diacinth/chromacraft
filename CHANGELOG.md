# Changelog

本项目的所有显著变更记录于此文件，格式遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循 [语义化版本](https://semver.org/lang/zh-CN/)。

## [Unreleased]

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

[Unreleased]: https://github.com/diacinth/chromacraft/compare/v0.7.0...HEAD
[0.7.0]: https://github.com/diacinth/chromacraft/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/diacinth/chromacraft/releases/tag/v0.6.0