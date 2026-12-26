#!/bin/sh
# Packs the app as dist/SpaceKidLabs-<version>.dmg, the file a release needs and the app updates itself from: for Apple Silicon
# and Intel, signed, and sent to Apple for notarization (keychain profile "spacekidlabs", as for the plugins).
# SKL_NO_NOTARIZE=1 leaves Apple out: for tests, never for a release.
set -e
cd "$(dirname "$0")/.."
OUT="${1:-dist}"; mkdir -p "$OUT"
VERSION=$(grep '^version' Cargo.toml | head -1 | cut -d'"' -f2)
DMG="$OUT/SpaceKidLabs-$VERSION.dmg"
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
SKL_RELEASE=1 sh scripts/bundle.sh "$T/SpaceKidLabs.app" >/dev/null
codesign --verify --deep --strict -R='anchor apple generic and certificate leaf[subject.OU] = "86824VTUD6"' "$T/SpaceKidLabs.app"
# Apple's answer goes into the app as well as the disk image, so a first start without internet gives no warning
apple() { xcrun notarytool submit "$1" --keychain-profile "${SKL_NOTARY_PROFILE:-spacekidlabs}" --wait --timeout 2h; }
if [ "$SKL_NO_NOTARIZE" != 1 ]; then
  Z=$(mktemp -d); trap 'rm -rf "$T" "$Z"' EXIT
  ditto -c -k --keepParent "$T/SpaceKidLabs.app" "$Z/SpaceKidLabs.zip"
  apple "$Z/SpaceKidLabs.zip"
  xcrun stapler staple -q "$T/SpaceKidLabs.app" # fails when Apple said no
fi
ln -s /Applications "$T/Applications"
rm -f "$DMG"
# the version is in the disk's name: macOS guards an app it has seen at the same path before, and refused to make the image
hdiutil create -quiet -volname "SpaceKidLabs $VERSION" -srcfolder "$T" -format UDZO "$DMG"
codesign --force --timestamp --sign "Developer ID Application: yohai carmel (86824VTUD6)" "$DMG"
if [ "$SKL_NO_NOTARIZE" = 1 ]; then echo "note: $DMG is NOT notarized: don't publish it" >&2; exit 0; fi
apple "$DMG"
xcrun stapler staple -q "$DMG" # fails when Apple said no
spctl --assess --type open --context context:primary-signature "$DMG"
echo "Signed, notarized and stapled: $DMG"
