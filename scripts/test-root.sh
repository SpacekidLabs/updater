#!/bin/bash
# A scratch Mac to try updates on: copies of the plugins installed here, in $1 and $1/home. Nothing real is changed.
set -e; shopt -s nullglob; R="$1"; [ -n "$R" ] && [ ! -e "$R" ] || { echo "usage: test-root.sh <new folder>"; exit 1; }
for d in VST3 CLAP Components; do mkdir -p "$R/Library/Audio/Plug-Ins/$d" "$R/home/Library/Audio/Plug-Ins/$d"; for n in "ALIAS" "ALIAS FILTER" BIRD COIL FAX GENDY-1 "Granular Drums" "ODD DIODE" PHASER "PV Synth" "WEIRD FUZZ"; do
  for f in "/Library/Audio/Plug-Ins/$d/$n".*; do cp -Rc "$f" "$R/Library/Audio/Plug-Ins/$d/"; done
  for f in "$HOME/Library/Audio/Plug-Ins/$d/$n".*; do cp -Rc "$f" "$R/home/Library/Audio/Plug-Ins/$d/"; done
done; done; mkdir -p "$R/Applications"; echo "$R"
