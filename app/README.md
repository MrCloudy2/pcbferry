# pcbferry app

pcbferry in Rust: a desktop app (`pcbferry-app`) and a command line (`pcbferry`), for Linux,
macOS and Windows, converting Altium → KiCad and KiCad → Altium.

| Crate | |
|---|---|
| `crates/core` (pcbferry-core) | The conversions. `a2k`: Altium → KiCad, a port of the [`pcbferry`](../pcbferry) script (the same kicad-cli steps, files and `import-reports/summary.json`). `rules`: the custom-rules translator, a port of [`pcbferry_dru.py`](../pcbferry_dru.py). `engine`: finding (bundled or downloaded), downloading (the release's `engine.json`, SHA-256 checked) and unpacking the engine. `k2a`: KiCad → Altium with [kicad2altium](../k2a/README.md) and its read-back checks. `update`: the check for a newer release. |
| `crates/cli` (pcbferry) | The script's options, plus KiCad inputs, `--verbose`, `--install-engine`, `--check-update` and `--custom-rules BOARD.PcbDoc`. |
| `crates/gui` (pcbferry-app) | egui/eframe with native file dialogs (rfd). `pcbferry-app DESIGN` starts with that design chosen; `--convert` also starts converting it. |

Altium → KiCad needs the engine: pcbferry's patched kicad-cli, built for each platform with
every release. The packages carry it (see below), so the app works offline from the start.
KiCad → Altium needs no engine, except to check the result. The engine used is the first of:

1. `KICAD_CLI`: another kicad-cli (one built with the [patches](../PATCHES.md));
2. `PCBFERRY_ENGINE_DIR`: an unpacked engine (its `pcbferry-engine` folder);
3. the engine bundled with the app: `engine/` next to the executable (symlinks to the
   executable, as in `~/.local/bin`, are followed), on macOS
   `pcbferry.app/Contents/Resources/engine`;
4. the engine downloaded for this version into the folder the KiCad plugin uses
   (`~/.local/share/pcbferry`, `~/Library/Application Support/pcbferry`,
   `%LOCALAPPDATA%\pcbferry`), so the two share it;
5. otherwise (a cargo-built binary) the app downloads that engine on first use, from the
   release's `engine.json` (SHA-256 checked); `pcbferry --install-engine` does it from the
   command line.

## Command line

`pcbferry [options] INPUT OUTPUT_DIR` (`pcbferry --help` lists the options). Altium → KiCad
prints one line for each step (importing the board, the schematics, checking) and pcbferry's
notes, warnings and errors, then where the result is:

```
pcbferry: note: ATTiny85.PrjPcb lists ATTiny85.OutJob, which was not found
pcbferry: importing the board ATTiny85.PcbDoc
pcbferry: custom rules: 1 written to ATTiny85.kicad_dru, 12 imported as board settings and netclasses
pcbferry: importing the schematics of ATTiny85.PrjPcb
pcbferry: checking: netlist, ERC, DRC with schematic parity
pcbferry: ERC: 78 violations (6 errors, 72 warnings); 69 endpoint_off_grid, 6 power_pin_not_driven, 3 unconnected_wire_endpoint
pcbferry: DRC: 204 violations (33 errors, 171 warnings), 0 unconnected items; 101 silk_over_copper, 34 silk_overlap, 30 text_height, ...
pcbferry: schematic parity: 36 issues; 19 net_conflict, 17 footprint_symbol_field_mismatch
pcbferry: check reports: attiny/import-reports/erc.json, drc.json
pcbferry: library links: all clean
pcbferry: done: /home/me/attiny (2 warnings, 0 errors; see attiny/import-reports/summary.json)
```

The ERC, DRC and schematic parity lines come with `--check`, counted from the reports in
`OUTPUT_DIR/import-reports`. `-v` (`--verbose`) also shows each kicad-cli command pcbferry runs
and everything it prints. Without it, a step that fails still shows its command and output.
The app's log shows all of it.

## Packages

Each release has, for each platform, the app, the command line and the engine together
(`packaging/package.sh` builds them, in CI for every change to `app/`):

| File | Holds |
|---|---|
| `pcbferry-app-linux-x86_64.tar.xz` | `pcbferry-app-linux-x86_64/`: `pcbferry-app`, `pcbferry`, `engine/`, `pcbferry-app.desktop`, `pcbferry-app.png`, `pcbferry-app.svg`, `install.sh`, `LICENSE` |
| `pcbferry-app-windows-x86_64-setup.exe` | An installer: for the current user (no administrator), into `%LOCALAPPDATA%\Programs\pcbferry`, with a Start menu entry and an uninstaller (Settings → Apps) |
| `pcbferry-app-windows-x86_64.zip` | The same files, portable: `pcbferry-app.exe`, `pcbferry.exe`, `engine\`, `LICENSE.txt` |
| `pcbferry-app-macos-arm64.zip` | `pcbferry.app`: `Contents/MacOS/{pcbferry-app,pcbferry}`, `Contents/Resources/{engine,pcbferry.icns}`. Not signed or notarized yet: open it with right-click → Open the first time |

The app runs from the unpacked folder as it is. On Linux, `./install.sh` installs it for you:

| | |
|---|---|
| `~/.local/lib/pcbferry-app/` | the unpacked folder (app, command line, engine) |
| `~/.local/bin/pcbferry-app`, `~/.local/bin/pcbferry` | links into it (an existing file that isn't a link is left alone) |
| `~/.local/share/applications/pcbferry-app.desktop` | the menu entry |
| `~/.local/share/icons/hicolor/{256x256,scalable}/apps/pcbferry-app.*` | the icon |

`./install.sh --uninstall` removes all of that (the KiCad plugin's engine in
`~/.local/share/pcbferry` is not touched); installing a new version replaces the old one.
`sudo PREFIX=/usr/local ./install.sh` installs for everyone (and `--uninstall` with the same
`PREFIX` removes it).

The pull request and main builds bundle the latest release's engines; a release bundles the
engines built for it.

## Updates

At start the app asks GitHub for the latest release (once, in the background, giving up after
a few seconds; offline it says nothing). If that release is newer, a link to its page appears
next to the version at the top right. The app doesn't update itself: download the new package
(on Linux, run its `install.sh` again; on Windows, its setup, which replaces the old version).
The check is turned off with the checkbox at the bottom of the window (kept in `app.json` in
the folder above) or with `PCBFERRY_NO_UPDATE_CHECK=1`. `pcbferry --check-update` asks from
the command line.

## Icon

`packaging/icon.svg` is the KiCad plugin's ferry, as a vector. `packaging/make_icons.sh`
(rsvg-convert and Python with Pillow) renders the committed `packaging/icons/`: the PNG the
window shows, `pcbferry.ico` (built into `pcbferry-app.exe` by `crates/gui/build.rs`, and the
installer's) and `pcbferry.icns` (the macOS bundle's).

## Build and test

```bash
cd app
cargo build --release          # target/release/pcbferry-app and target/release/pcbferry
cargo test --release
```

On Linux the app needs nothing beyond a desktop (X11 or Wayland, OpenGL); it opens the
desktop's own file dialogs through the XDG portal.

With an engine archive, `PCBFERRY_TEST_ENGINE_ARCHIVE=…/pcbferry-engine-linux-x86_64.tar.xz
cargo test --release --test engine` unpacks it with the app's own code and runs its kicad-cli.
`tests/script_parity.py` runs the script and the Rust converter on Altium projects with one
engine (the Rust one with `--verbose`, so it prints its kicad-cli commands) and checks that
they run the same commands and write the same files, summaries and custom rules (CI does this
for every change). kicad-cli's ERC and DRC counts vary by a few percent between runs of the
same command, so those are printed, not compared.
