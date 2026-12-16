# ChromaCraft Color Picker

A lightweight cross-platform screen color picker: a global hotkey summons a pixel loupe for precise picking, one-click copy in many formats, and a system-tray resident.

![Rust](https://img.shields.io/badge/Rust-1.85%2B-orange) ![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-blue) ![License](https://img.shields.io/badge/license-MIT-green)

English | [中文](#中文说明)

## Screenshots

| Pixel-level picking | Multi-format values | Palette editor |
|:---:|:---:|:---:|
| ![Loupe picking](docs/screenshots/loupe.png) | ![Detail panel](docs/screenshots/detail.png) | ![Palette](docs/screenshots/palette.png) |

| Settings | WCAG contrast rating | History & export |
|:---:|:---:|:---:|
| ![Settings](docs/screenshots/settings.png) | ![WCAG contrast](docs/screenshots/wcag.png) | ![History and export](docs/screenshots/history-export.png) |

| Update prompt | Tray menu | macOS permission guidance |
|:---:|:---:|:---:|
| ![Update dialog](docs/screenshots/update-dialog.png) | ![Tray menu](docs/screenshots/tray-menu.png) | ![macOS permissions](docs/screenshots/macos-permission.png) |

| Loupe (dark) | Detail (dark) | Palette (dark) |
|:---:|:---:|:---:|
| ![Loupe dark](docs/screenshots/loupe-dark.png) | ![Detail dark](docs/screenshots/detail-dark.png) | ![Palette dark](docs/screenshots/palette-dark.png) |

## Features

- **Global-hotkey picking**: `Ctrl+Alt+C` summons the pixel loupe (7×7 by default); left-click confirms, `ESC` cancels. While picking, **arrow keys** nudge the cursor by 1px (hold to repeat) and the **mouse wheel** adjusts the sampling area from 3×3 to 15×15 (remembered across sessions; Windows / macOS / X11)
- **No click-through**: left clicks are intercepted while picking (Windows low-level mouse hook / Linux X11 pointer grab / macOS event tap), so windows underneath are never triggered
- **Many color formats**: HEX / RGB / HSL / HSV / CMYK with one-click copy; auto-copy additionally supports developer formats Android / SwiftUI / Flutter
- **WCAG contrast rating** (toggle in Settings, off by default): live preview of the current color as text over a selectable background (eyedropper/palette, black by default), with the contrast ratio and an AAA / AA / AA Large / Fail badge
- **Palette**: visual color editing, a persistent 20-color history, export to .gpl (GIMP/Krita) or a HEX list
- **Start at login** (toggle in Settings): starts silently in the tray (`--tray`); re-enable the toggle after moving the executable
- **Update check**: queries GitHub Releases in the background at startup; a new version triggers a dialog (with a "skip this version" option) and a one-click link to the download page; also shown in Settings → About (never auto-updates)
- **System-tray resident**: single instance, minimize to tray, low-power background heartbeat
- **English / Chinese UI and light / dark themes**: switch instantly; settings are saved automatically. English is the default language

## Build

Requires Rust **1.85+** (edition 2024).

### Windows

```bash
cargo build --release
```

### Linux (X11)

System dependencies (Debian/Ubuntu/Kali):

```bash
sudo apt install libx11-dev libxrandr-dev libxcursor-dev libxi-dev \
  libxkbcommon-dev libwayland-dev libdbus-1-dev pkg-config
cargo build --release
```

Notes:
- The tray uses the D-Bus StatusNotifier (ksni) backend, natively supported by Xfce/KDE; GNOME needs the AppIndicator extension
- Hardware `ESC` events require read access to `/dev/input` (root or the `input` group); without it the app falls back to polling (very short presses may be missed; Settings shows a hint). Recommended: `sudo usermod -aG input $USER`, then log out and back in
- **Wayland sessions**: picking goes through the **system-native picker (PickColor portal)**: triggering a pick opens the system magnifier — aim, click to pick, ESC to cancel; both the wallpaper and native Wayland windows can be sampled (Wayland's security model forbids direct screen reads, so the loupe is provided by the system and looks different from the built-in one on Windows/X11). The global hotkey goes through the GlobalShortcuts portal (GNOME 45+/KDE; the first bind may show a confirmation dialog). If the compositor lacks support, bind a custom system shortcut to `chromacraft --pick` instead (wakes the single instance and picks directly)
- **Virtual machines (VirtualBox etc.)**: under a Wayland guest the virtual GPU driver may render windows fully black (silent GL context failure); start with software rendering: `LIBGL_ALWAYS_SOFTWARE=1 ./chromacraft`

### macOS

```bash
cargo build --release
```

> Note: macOS requires the **Screen Recording** permission (System Settings → Privacy & Security → Screen Recording). Without it the main window shows a guidance banner with a "grant" button; restart the app after granting. Releases ship as a `.app` bundle (ad-hoc signed; if Gatekeeper blocks the first launch, right-click → Open).
>
> **Do not use `cargo run` directly for development testing**: a bare binary has no bundle identity, so the Screen Recording grant is recorded against the host terminal and the app still appears unauthorized. Run `bash tools/macos_bundle.sh` (optionally with `release`), then `open target/ChromaCraft.app` and grant the permission to ChromaCraft itself.

## Development

```bash
cargo check --all-targets   # type check
cargo test                  # color conversion unit tests
cargo clippy --all-targets  # lint
```

- CI: GitHub Actions on all three platforms (Windows / Ubuntu / macOS) — check + test + clippy
- Releases: pushing a `v*` tag builds four artifacts (Win x64 / Linux x64 / macOS arm64 / macOS x64) with SHA256 checksums
- UI font: `assets/ui_font.ttf` is an embedded CJK subset (derived from [Noto Sans CJK SC](https://github.com/notofonts/noto-cjk), a.k.a. Source Han Sans, SIL OFL 1.1, freely redistributable), generated by `python tools/gen_font_subset.py` (regenerate after adding new UI strings); distributions must include `assets/OFL.txt` (the release workflow bundles it automatically)

## Config storage

| Platform | Path |
|---|---|
| Windows | `%APPDATA%\ChromaCraft\ColorPicker\config\settings.json` |
| Linux | `~/.config/colorpicker/settings.json` |
| macOS | `~/Library/Application Support/com.ChromaCraft.ColorPicker/settings.json` |

## License

The source code is licensed under the [MIT License](LICENSE). The embedded UI font (`assets/ui_font.ttf`) is a Noto Sans CJK subset and is separately covered by the [SIL OFL 1.1](assets/OFL.txt), not by the MIT license.

---

# 中文说明

轻量跨平台屏幕取色工具：全局热键唤起放大镜，像素级取色，多格式复制，常驻系统托盘。

## 截图

| 多格式色值 | 调色板编辑 | 设置面板 |
|:---:|:---:|:---:|
| ![详情面板](docs/screenshots/detail-zh.png) | ![调色板](docs/screenshots/palette-zh.png) | ![设置面板](docs/screenshots/settings-zh.png) |

| 历史与导出 | 更新提示 | 暗色主题 |
|:---:|:---:|:---:|
| ![历史与导出](docs/screenshots/history-export-zh.png) | ![更新弹窗](docs/screenshots/update-dialog-zh.png) | ![暗色详情](docs/screenshots/detail-zh-dark.png) |

## 功能

- **全局热键取色**：`Ctrl+Alt+C` 唤起像素放大镜（默认 7×7），左键确认、`ESC` 取消；取色态按**方向键**微调光标 1px（支持按住连续），**滚轮**调节采样范围 3×3 至 15×15（档位记忆；Windows / macOS / X11）
- **点击不穿透**：取色期间左键被拦截（Windows 低级鼠标钩子 / Linux X11 指针抓取 / macOS 事件拦截），不会误触下层窗口
- **多颜色格式**：HEX / RGB / HSL / HSV / CMYK，一键复制；自动复制另支持开发者格式 Android / SwiftUI / Flutter
- **WCAG 对比度评级**（设置页开关，默认关闭）：当前色作文字、可选背景色（吸管/调色板，默认黑）作底的实时预览，附对比比值与 AAA / AA / AA大字 / 不达标评级
- **调色板**：可视化编辑颜色，历史色板 20 色持久化，可导出 .gpl（GIMP/Krita）/ HEX 列表
- **开机自启**（设置页开关）：登录时静默进托盘（`--tray`）；移动程序位置后重新勾选即可
- **更新检查**：启动后台查 GitHub Releases，发现新版主动弹窗提示（可跳过此版本），一键跳转下载；设置关于区同步提示（不自动更新）
- **系统托盘常驻**：单实例运行，最小化到托盘，后台低功耗心跳
- **中英双语 / 明暗主题**：即时切换，配置自动保存；默认语言为英文

## 构建

要求 Rust **1.85+**（edition 2024）。Windows / macOS 直接 `cargo build --release`。

### Linux (X11)

系统依赖（Debian/Ubuntu/Kali）：

```bash
sudo apt install libx11-dev libxrandr-dev libxcursor-dev libxi-dev \
  libxkbcommon-dev libwayland-dev libdbus-1-dev pkg-config
cargo build --release
```

说明：
- 托盘使用 D-Bus StatusNotifier（ksni）后端，Xfce/KDE 原生支持；GNOME 需安装 AppIndicator 扩展
- `ESC` 硬件事件监听需读取 `/dev/input`（root 或 `input` 组）；无权限时自动回退轮询（短按可能漏检，设置页会显示提示），建议：`sudo usermod -aG input $USER` 后重新登录
- **Wayland 会话**：取色走**系统原生取色器（PickColor portal）**：触发取色后弹出系统放大镜，实时瞄准、点击取色、ESC 取消，壁纸与原生 Wayland 窗口均可取色（Wayland 安全模型禁止应用直接读屏，放大镜外观由系统提供，与 Windows/X11 的自带放大镜不同）。全局热键走 GlobalShortcuts portal（GNOME 45+/KDE 支持，首次可能弹绑定确认）。若 compositor 不支持，可在系统设置里绑自定义快捷键执行 `chromacraft --pick`（单实例唤醒直接取色）
- **虚拟机（VirtualBox 等）**：Wayland 客户机下虚拟显卡驱动可能导致窗口全黑（GL 上下文静默失败），用软件渲染启动即可：`LIBGL_ALWAYS_SOFTWARE=1 ./chromacraft`

### macOS 注意事项

macOS 需要授予**屏幕录制权限**（系统设置 → 隐私与安全性 → 屏幕录制）。未授权时主界面显示引导横幅与“去授权”按钮，授权后需重新启动应用。发布产物为 `.app` bundle（ad-hoc 签名，首次打开若被 Gatekeeper 拦截，右键 → 打开即可）。

**开发测试请勿直接 `cargo run`**：裸二进制没有 bundle 身份，屏幕录制授权会被系统记在宿主终端上，导致授权后仍提示未授权。请用 `bash tools/macos_bundle.sh`（可加 `release` 参数）打包后 `open target/ChromaCraft.app` 运行，对 ChromaCraft 本体授权。

## 开发与发布

- 开发命令：`cargo check --all-targets`（类型检查）/ `cargo test`（单元测试）/ `cargo clippy --all-targets`（Lint）
- CI：GitHub Actions 三平台（Windows / Ubuntu / macOS）check + test + clippy
- 发布：推送 `v*` 标签自动构建四产物（Win x64 / Linux x64 / macOS arm64 / macOS x64）并附 SHA256
- 界面字体：`assets/ui_font.ttf` 为内嵌 CJK 子集（源自 [Noto Sans CJK SC](https://github.com/notofonts/noto-cjk)，即思源黑体，SIL OFL 1.1），由 `python tools/gen_font_subset.py` 生成（界面新增文案后需重新生成）；分发时需附带 `assets/OFL.txt`（release workflow 已自动打包）

## 配置存储

| 平台 | 路径 |
|---|---|
| Windows | `%APPDATA%\ChromaCraft\ColorPicker\config\settings.json` |
| Linux | `~/.config/colorpicker/settings.json` |
| macOS | `~/Library/Application Support/com.ChromaCraft.ColorPicker/settings.json` |

## 许可

本项目源码采用 [MIT License](LICENSE)。内嵌界面字体（`assets/ui_font.ttf`）为 Noto Sans CJK 子集，单独适用 [SIL OFL 1.1](assets/OFL.txt)，不在 MIT 覆盖范围内。