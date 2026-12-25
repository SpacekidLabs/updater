#!/bin/sh
# Builds the app and installs it as ~/Applications/SpaceKidLabs.app (local only, not notarized).
set -e
cd "$(dirname "$0")/.."
cargo build --release
APP="$HOME/Applications/SpaceKidLabs.app"
VERSION=$(grep '^version' Cargo.toml | head -1 | cut -d'"' -f2)
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/updater "$APP/Contents/MacOS/updater"
cp assets/icon.icns "$APP/Contents/Resources/icon.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>SpaceKidLabs</string>
<key>CFBundleDisplayName</key><string>SpaceKidLabs</string>
<key>CFBundleIdentifier</key><string>com.spacekidlabs.updater</string>
<key>CFBundleExecutable</key><string>updater</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$VERSION</string>
<key>CFBundleVersion</key><string>$VERSION</string>
<key>NSHighResolutionCapable</key><true/>
<key>LSMinimumSystemVersion</key><string>11.0</string>
</dict></plist>
PLIST
SIGN_ID=$(security find-identity -v -p codesigning 2>/dev/null | awk -F'"' 'NR==1 && /"/ {print $2}')
codesign --force --sign "${SIGN_ID:--}" "$APP" >/dev/null 2>&1 || codesign --force --sign - "$APP"
echo "Installed $APP"
