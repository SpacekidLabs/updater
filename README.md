# SpaceKidLabs updater

Mac app that keeps the released SpaceKidLabs plugins up to date. Rust + egui.

- `scripts/bundle.sh` builds and installs `~/Applications/SpaceKidLabs.app` (local, not notarized).
- `src/catalog.rs` is the list of tools: a new release needs one line and a picture in `assets/shots`.
- `scripts/test-root.sh <folder>` makes a scratch copy of the installed plugins. Start the app with `SKL_ROOT=<folder>` and it works only in there and never asks for a password.
- Before installing: size, SHA-256 from GitHub, our Apple team signature, notarization. The packages are then installed by macOS's own `installer`, with one password for all.
