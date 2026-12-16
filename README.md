# 炫彩取色器 (ChromaCraft Color Picker)

轻量跨平台屏幕取色工具：全局热键唤起放大镜，像素级取色，多格式复制，常驻系统托盘。

![Rust](https://img.shields.io/badge/Rust-1.85%2B-orange) ![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-blue) ![License](https://img.shields.io/badge/license-MIT-green)

## 截图

| 像素级取色 | 多格式色值 | 调色板编辑 |
|:---:|:---:|:---:|
| ![放大镜取色](docs/screenshots/loupe.png) | ![详情面板](docs/screenshots/detail.png) | ![调色板](docs/screenshots/palette.png) |

## 功能

- **全局热键取色**：`Ctrl+Alt+C` 唤起像素放大镜（默认 7×7），左键确认、`ESC` 取消；取色态按**方向键**微调光标 1px（支持按住连续），**滚轮**调节采样范围 3×3 至 15×15（档位记忆；Windows / macOS / X11）
- **点击不穿透**：取色期间左键被拦截（Windows 低级鼠标钩子 / Linux X11 指针抓取），不会误触下层窗口
- **多颜色格式**：HEX / RGB / HSL / HSV / CMYK，一键复制；自动复制另支持开发者格式 Android / SwiftUI / Flutter
- **WCAG 对比度评级**（设置页开关，默认关闭）：当前色作文字、可选背景色（吸管/调色板，默认黑）作底的实时预览，附对比比值与 AAA / AA / AA大字 / 不达标评级
- **调色板**：可视化编辑颜色，历史色板 20 色持久化，可导出 .gpl（GIMP/Krita）/ HEX 列表
- **开机自启**（设置页开关）：登录时静默进托盘（`--tray`）；移动程序位置后重新勾选即可
- **更新检查**：启动后台查 GitHub Releases，发现新版主动弹窗提示（可跳过此版本），一键跳转下载；设置关于区同步提示（不自动更新）
- **系统托盘常驻**：单实例运行，最小化到托盘，后台低功耗心跳
- **中英双语 / 明暗主题**：即时切换，配置自动保存

## 构建

要求 Rust **1.85+**（edition 2024）。

### Windows

```bash
cargo build --release
```

### Linux (X11)

系统依赖（Debian/Ubuntu/Kali）：

```bash
sudo apt install libx11-dev libxrandr-dev libxcursor-dev libxi-dev \
  libxkbcommon-dev libwayland-dev libdbus-1-dev pkg-config
cargo build --release
```

说明：
- 托盘使用 D-Bus StatusNotifier（ksni）后端，Xfce/KDE 原生支持；GNOME 需安装 AppIndicator 扩展
- `ESC` 硬件事件监听需读取 `/dev/input`（root 或 `input` 组）；无权限时自动回退轮询（短按可能漏检，设置页会显示提示），建议：`sudo usermod -aG input $USER` 后重启
- **Wayland 会话**：取色走**系统原生取色器（PickColor portal）**：触发取色后弹出系统放大镜，实时瞄准、点击取色、ESC 取消，壁纸与原生 Wayland 窗口均可取色（Wayland 安全模型禁止应用直接读屏，放大镜外观由系统提供，与 Windows/X11 的自带放大镜不同）。全局热键走 GlobalShortcuts portal（GNOME 45+/KDE 支持，首次可能弹绑定确认）。若 compositor 不支持，可在系统设置里绑自定义快捷键执行 `chromacraft --pick`（单实例唤醒直接取色）
- **虚拟机（VirtualBox 等）**：Wayland 客户机下虚拟显卡驱动可能导致窗口全黑（GL 上下文静默失败），用软件渲染启动即可：`LIBGL_ALWAYS_SOFTWARE=1 ./chromacraft`

### macOS

```bash
cargo build --release
```

> 注意：macOS 需要授予**屏幕录制权限**（系统设置 → 隐私与安全性 → 屏幕录制）。未授权时应用会在主界面显示引导横幅并提供“去授权”按钮，授权后需重新启动应用。发布产物为 `.app` bundle（ad-hoc 签名，首次打开若被 Gatekeeper 拦截，右键 → 打开即可）。
>
> **开发测试请勿直接 `cargo run`**：裸二进制没有 bundle 身份，屏幕录制授权会被系统记在宿主终端上，导致授权后仍提示未授权。请用 `bash tools/macos_bundle.sh`（可加 `release` 参数）打包后 `open target/ChromaCraft.app` 运行，对 ChromaCraft 本体授权。

## 开发

```bash
cargo check --all-targets   # 类型检查
cargo test                  # 颜色转换单元测试
cargo clippy --all-targets  # Lint
```

- CI：GitHub Actions 三平台（Windows / Ubuntu / macOS）check + test + clippy
- 发布：推送 `v*` 标签自动构建四产物（Win x64 / Linux x64 / macOS arm64 / macOS x64）并附 SHA256
- 界面字体：`assets/ui_font.ttf` 为内嵌 CJK 子集（源自 [Noto Sans CJK SC](https://github.com/notofonts/noto-cjk)，即思源黑体，SIL OFL 1.1，可自由再分发），由 `python tools/gen_font_subset.py` 生成（界面新增文案后需重新生成）；分发时需附带 `assets/OFL.txt`（release workflow 已自动打包）

## 配置存储

| 平台 | 路径 |
|---|---|
| Windows | `%APPDATA%\ChromaCraft\ColorPicker\config\settings.json` |
| Linux | `~/.config/colorpicker/settings.json` |
| macOS | `~/Library/Application Support/com.ChromaCraft.ColorPicker/settings.json` |

## 许可

本项目源码采用 [MIT License](LICENSE)。内嵌界面字体（`assets/ui_font.ttf`）为 Noto Sans CJK 子集，单独适用 [SIL OFL 1.1](assets/OFL.txt)，不在 MIT 覆盖范围内。