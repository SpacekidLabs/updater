# SpaceKidLabs app

A Mac app that keeps the [SpaceKidLabs](https://spacekidlabs.com/tools) plugins up to date. Free, macOS 11 or later, Apple Silicon and Intel.

![The app's window: a new plugin on top, ten plugins with an update, and the ones that are up to date](docs/editor.png)

- Shows which of your plugins have an update and what's new in it.
- Installs one or all of them, with your password once.
- Gets the plugins you don't have yet.
- Shows a new plugin on top for two weeks, with its video.
- Has the manuals, with pages you can flip.
- Sends me a question, a request or a problem, with pictures, and shows my answer.
- Offers to send a crash report when a plugin took your DAW down. You see what's in it first.
- Can stay in the menu bar and look for updates once a day. It asks first.
- Updates itself.

Download the disk image from [Releases](https://github.com/SpacekidLabs/updater/releases), open it and drag SpaceKidLabs to Applications.

You don't need the app: every plugin still tells you when it has an update, and its installer stays on its own page.

## Building it

Rust + egui.

- `scripts/bundle.sh` builds and installs `~/Applications/SpaceKidLabs.app` (local, not notarized).
- The list of tools (names, colours, pictures) comes from the site's `/api/updates`, so a new release shows up without a new version of the app. `src/catalog.rs` has the ones built in for the first start without a connection.
- `src/own.rs`: the app updates itself from its own releases (`SpaceKidLabs-<version>.dmg`, made, signed and notarized by `scripts/dmg.sh`). A version that doesn't start is undone.
- The manuals' text comes from the site's `/manuals/books.json`.
- Messages (`src/messages.rs`, `src/talk.rs`), pictures (`src/pictures.rs`) and crash reports (`src/crash.rs`) go to spacekidlabs.com, and only when you press Send.
- `scripts/licenses.py` collects the license texts of the fonts and libraries, which ship inside the app. Run it after changing `Cargo.lock`.
- `scripts/test-root.sh <folder>` makes a scratch copy of the installed plugins. Start the app with `SKL_ROOT=<folder>` and it works only in there and never asks for a password.
- Before installing: size, SHA-256 from GitHub, our Apple team signature, notarization. The packages are then installed by macOS's own `installer`, with one password for all.

## License

GPL-3.0-or-later, see [LICENSE](LICENSE). The licenses of the fonts and libraries are in [assets/licenses.txt](assets/licenses.txt).
