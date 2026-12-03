#!/usr/bin/env bash
# Package the app with its engine, as CI does for each platform:
#
#   package.sh PLATFORM BIN_DIR ENGINE_ARCHIVE OUT_DIR
#
# PLATFORM is linux-x86_64, macos-arm64 or windows-x86_64; BIN_DIR holds the built
# pcbferry-app and pcbferry (target/release); ENGINE_ARCHIVE is that platform's
# pcbferry-engine-PLATFORM.tar.xz. Writes into OUT_DIR:
#
#   linux:   pcbferry-app-linux-x86_64.tar.xz     pcbferry-app-linux-x86_64/{pcbferry-app,
#            pcbferry, engine/, pcbferry-app.desktop, pcbferry-app.png, pcbferry-app.svg,
#            install.sh, LICENSE}
#   windows: pcbferry-app-windows-x86_64.zip      pcbferry-app-windows-x86_64/{pcbferry-app.exe,
#            pcbferry.exe, engine/, LICENSE}
#            pcbferry-app-windows-x86_64-setup.exe the same, as an installer (Inno Setup's
#            ISCC on PATH or in its usual folder)
#   macos:   pcbferry-app-macos-arm64.zip         pcbferry.app/Contents/{Info.plist,
#            MacOS/{pcbferry-app,pcbferry}, Resources/{engine/,pcbferry.icns}}
#
# engine/ is the archive's pcbferry-engine folder, which the app finds next to itself.
set -euo pipefail
unset KICAD_CLI PCBFERRY_ENGINE_DIR

[ $# -eq 4 ] || { sed -n '2,22s/^# \{0,1\}//p' "$0"; exit 2; }
platform=$1
bin=$(cd "$2" && pwd)
engine=$(cd "$(dirname "$3")" && pwd)/$(basename "$3")
mkdir -p "$4"
out=$(cd "$4" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
app=$(cd "$here/.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$app/Cargo.toml" | head -1)
name=pcbferry-app-$platform

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# A path for a Windows program (Git Bash's own are /c/..., /tmp/...)
win() { if command -v cygpath >/dev/null; then cygpath -w "$1"; else echo "$1"; fi; }

# The packaged pcbferry must use the engine beside it (rather than download one)
check_found() {  # pcbferry-binary
    local cli
    cli=$("$1" --install-engine)
    echo "$1 uses $cli"
    case "$cli" in
        *engine[/\\]bin[/\\]kicad-cli*) ;;
        *) echo "package.sh: the packaged pcbferry didn't find its engine" >&2; exit 1 ;;
    esac
}

# The engine, unpacked as DIR/engine
unpack_engine() {  # DIR
    case "$platform" in
        windows-*) 7z x -so "$(win "$engine")" | 7z x -si -ttar -bso0 -bsp0 "-o$(win "$work")" ;;  # Git Bash's tar has no xz
        *) tar -xf "$engine" -C "$work" ;;
    esac
    [ -d "$work/pcbferry-engine/bin" ] || { echo "package.sh: $engine holds no pcbferry-engine/bin" >&2; exit 1; }
    # The engine's own pcbferry (for the KiCad plugin): the app has its own, next to it
    rm -f "$work/pcbferry-engine/bin/pcbferry" "$work/pcbferry-engine/bin/pcbferry.exe"
    mv "$work/pcbferry-engine" "$1/engine"
}

case "$platform" in
    linux-*)
        d=$work/$name
        mkdir -p "$d"
        cp "$bin/pcbferry-app" "$bin/pcbferry" "$d/"
        unpack_engine "$d"
        cp "$here/linux/pcbferry-app.desktop" "$here/linux/install.sh" "$d/"
        cp "$here/icons/pcbferry-256.png" "$d/pcbferry-app.png"
        cp "$here/icon.svg" "$d/pcbferry-app.svg"
        cp "$app/../LICENSE" "$d/"
        chmod 755 "$d/pcbferry-app" "$d/pcbferry" "$d/install.sh"
        "$d/engine/bin/kicad-cli" version >/dev/null
        check_found "$d/pcbferry"
        tar -C "$work" -cf - "$name" | xz -6 -T0 > "$out/$name.tar.xz"
        ;;
    windows-*)
        d=$work/$name
        mkdir -p "$d"
        cp "$bin/pcbferry-app.exe" "$bin/pcbferry.exe" "$d/"
        unpack_engine "$d"
        cp "$app/../LICENSE" "$d/LICENSE.txt"
        "$d/engine/bin/kicad-cli.exe" version >/dev/null
        check_found "$d/pcbferry.exe"
        (cd "$work" && 7z a -bso0 -bsp0 "$(win "$out/$name.zip")" "$name")
        iscc=$(command -v iscc || command -v ISCC || true)
        if [ -z "$iscc" ]; then
            for c in "/c/Program Files (x86)/Inno Setup 6/ISCC.exe" "/c/Program Files/Inno Setup 6/ISCC.exe"; do
                [ -f "$c" ] && iscc=$c && break
            done
        fi
        [ -n "$iscc" ] || { echo "package.sh: Inno Setup (ISCC) not found" >&2; exit 1; }
        MSYS_NO_PATHCONV=1 "$iscc" -Q "-DAppVersion=$version" "-DSourceDir=$(win "$d")" "-DIconFile=$(win "$here/icons/pcbferry.ico")" \
            "-O$(win "$out")" "-F$name-setup" "$(win "$here/windows/pcbferry-app.iss")"
        ;;
    macos-*)
        c=$work/pcbferry.app/Contents
        mkdir -p "$c/MacOS" "$c/Resources"
        cp "$bin/pcbferry-app" "$bin/pcbferry" "$c/MacOS/"
        unpack_engine "$c/Resources"
        cp "$here/icons/pcbferry.icns" "$c/Resources/"
        sed "s/@VERSION@/$version/" "$here/Info.plist" > "$c/Info.plist"
        "$c/Resources/engine/bin/kicad-cli" version >/dev/null
        check_found "$c/MacOS/pcbferry"
        (cd "$work" && ditto -c -k --keepParent pcbferry.app "$out/$name.zip")
        ;;
    *)
        echo "package.sh: unknown platform $platform" >&2
        exit 2
        ;;
esac
ls -l "$out"
