#!/bin/sh
# Packs the app as dist/SpaceKidLabs-<version>.dmg, the file a release needs and the app updates itself from.
# Local only: signing for other people (hardened runtime, notarization) still has to be added before the first release.
set -e
cd "$(dirname "$0")/.."
OUT="${1:-dist}"; mkdir -p "$OUT"
VERSION=$(grep '^version' Cargo.toml | head -1 | cut -d'"' -f2)
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
sh scripts/bundle.sh "$T/SpaceKidLabs.app" >/dev/null
ln -s /Applications "$T/Applications"
rm -f "$OUT/SpaceKidLabs-$VERSION.dmg"
hdiutil create -quiet -volname SpaceKidLabs -srcfolder "$T" -format UDZO "$OUT/SpaceKidLabs-$VERSION.dmg"
echo "$OUT/SpaceKidLabs-$VERSION.dmg"
