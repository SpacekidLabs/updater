# SpaceKidLabs updater

Mac app that keeps the released SpaceKidLabs plugins up to date. Rust + egui.

- `scripts/bundle.sh` builds and installs `~/Applications/SpaceKidLabs.app` (local, not notarized).
- The list of tools (names, colours, pictures) comes from the site's `/api/updates`, so a new release shows up without a new version of the app. `src/catalog.rs` has the ones built in for the first start without a connection.
- `src/own.rs`: the app updates itself from its own releases (`SpaceKidLabs-<version>.dmg`, made, signed and notarized by `scripts/dmg.sh`). A version that doesn't start is undone.
- `scripts/licenses.py` collects the license texts of the fonts and libraries, which ship inside the app. Run it after changing `Cargo.lock`.
- `scripts/test-root.sh <folder>` makes a scratch copy of the installed plugins. Start the app with `SKL_ROOT=<folder>` and it works only in there and never asks for a password.
- Before installing: size, SHA-256 from GitHub, our Apple team signature, notarization. The packages are then installed by macOS's own `installer`, with one password for all.
