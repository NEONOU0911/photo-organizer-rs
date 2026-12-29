#!/usr/bin/env bash
# 在 macOS 上构建「照片智能归档」通用版 .app（Intel + Apple Silicon 二合一）。
#
# 用法：  bash packaging/macos/build_app.sh
# 产物：  dist/macos/照片智能归档.app
#        dist/macos/照片智能归档-macos-universal.zip
#
# 需要：Xcode Command Line Tools（提供 lipo / codesign / ditto）与 rustup。
set -euo pipefail

cd "$(dirname "$0")/../.."          # 回到工程根目录

APP_NAME="照片智能归档"
BIN_NAME="photo-organizer"
BUNDLE_ID="local.photoorganizer.app"
OUT="dist/macos"

VERSION="$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' Cargo.toml | head -1)"
VERSION="${VERSION:-1.0.0}"
echo "==> 版本 $VERSION"

echo "==> 检查 rustup target"
rustup target add aarch64-apple-darwin x86_64-apple-darwin

echo "==> 编译 arm64"
cargo build --release --target aarch64-apple-darwin
echo "==> 编译 x86_64"
cargo build --release --target x86_64-apple-darwin

mkdir -p "$OUT"
echo "==> 合并为通用二进制"
lipo -create \
  "target/aarch64-apple-darwin/release/$BIN_NAME" \
  "target/x86_64-apple-darwin/release/$BIN_NAME" \
  -output "$OUT/$BIN_NAME"
lipo -info "$OUT/$BIN_NAME"

APP="$OUT/$APP_NAME.app"
echo "==> 组装 $APP"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$OUT/$BIN_NAME" "$APP/Contents/MacOS/$BIN_NAME"
cp icon/app.icns "$APP/Contents/Resources/app.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>$APP_NAME</string>
    <key>CFBundleDisplayName</key><string>$APP_NAME</string>
    <key>CFBundleExecutable</key><string>$BIN_NAME</string>
    <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
    <key>CFBundleIconFile</key><string>app.icns</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$VERSION</string>
    <key>CFBundleVersion</key><string>$VERSION</string>
    <key>LSMinimumSystemVersion</key><string>10.15</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSRequiresAquaSystemAppearance</key><false/>
    <key>LSApplicationCategoryType</key><string>public.app-category.photography</string>
    <key>LSHasLocalizedDisplayName</key><true/>
</dict>
</plist>
PLIST

chmod +x "$APP/Contents/MacOS/$BIN_NAME"

echo "==> ad-hoc 签名（本机运行足够；分发给别人需开发者证书）"
codesign --force --deep --sign - "$APP"
codesign --verify --verbose "$APP" || true

echo "==> 打 zip"
# 压缩包名用 ASCII：GitHub 上传 Release 资产时会把中文名吃掉，.app 本身仍叫中文名
ZIP="$OUT/photo-organizer-v$VERSION-macos-universal.zip"
rm -f "$ZIP"
ditto -c -k --sequesterRsrc --keepParent "$APP" "$ZIP"

echo "==> 完成"
ls -lh "$OUT"
echo
echo "用法：把 $APP_NAME.app 拖进要整理的照片文件夹，打开后默认源目录就是这个文件夹（.app 所在目录）。"
echo "      目标目录默认是它的上一层，可在界面里改。"
