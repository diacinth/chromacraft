#!/usr/bin/env bash
# 本地开发用：把 cargo 产物打成 ChromaCraft.app 并 ad-hoc 签名。
# 裸二进制（cargo run）没有 bundle 身份：TCC 把屏幕录制授权记在宿主终端上，
# 授权后仍显示未授权、且表现为命令行进程而非应用程序。开发测试请运行本脚本后 open .app。
# 用法: tools/macos_bundle.sh [debug|release]   （默认 debug）
set -euo pipefail
cd "$(dirname "$0")/.."

PROFILE="${1:-debug}"
if [ "$PROFILE" = "release" ]; then
  cargo build --release
  BIN="target/release/chromacraft"
else
  cargo build
  BIN="target/debug/chromacraft"
fi

APP="target/ChromaCraft.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/chromacraft"
cp assets/macos/Info.plist "$APP/Contents/Info.plist"
cp assets/icon.icns "$APP/Contents/Resources/icon.icns"
# 同步 bundle 版本号（与 release.yml 打包逻辑一致）
VER=$(grep -m1 '^version' Cargo.toml | sed 's/.*"\(.*\)"/\1/')
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $VER" "$APP/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $VER" "$APP/Contents/Info.plist"
# ad-hoc 签名：固定 bundle 身份，屏幕录制授权对 ChromaCraft.app 生效且重编后尽量保留
codesign --force --sign - "$APP"

echo "✓ $APP 已就绪，运行: open $APP"