#!/bin/sh
# Builds the app and installs it as ~/Applications/SpaceKidLabs.app, or as the .app given (local only, not notarized).
set -e
cd "$(dirname "$0")/.."
T="${CARGO_TARGET_DIR:-target}"; BIN="$T/release/updater"
export MACOSX_DEPLOYMENT_TARGET=11.0
if [ "$SKL_RELEASE" = 1 ]; then # Apple Silicon and Intel in one file
  cargo build --release --quiet --target aarch64-apple-darwin --target x86_64-apple-darwin
  mkdir -p "$T/universal"; BIN="$T/universal/updater"
  lipo -create -output "$BIN" "$T/aarch64-apple-darwin/release/updater" "$T/x86_64-apple-darwin/release/updater"
else cargo build --release --quiet; fi
APP="${1:-$HOME/Applications/SpaceKidLabs.app}"
VERSION=$(grep '^version' Cargo.toml | head -1 | cut -d'"' -f2)
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/updater"
cp assets/icon.icns "$APP/Contents/Resources/icon.icns"
cp assets/licenses.txt "$APP/Contents/Resources/licenses.txt"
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
# The app only updates itself to a copy signed by SpaceKidLabs, so the certificate has to be that one.
SIGN_ID="Developer ID Application: yohai carmel (86824VTUD6)"
if security find-identity -v -p codesigning | grep -qF "\"$SIGN_ID\""; then codesign --force ${SKL_RELEASE:+--options runtime --timestamp} --sign "$SIGN_ID" "$APP"
else echo "note: no SpaceKidLabs certificate here, so this copy is not signed by it" >&2; codesign --force --sign - "$APP"; fi
echo "Installed $APP"
