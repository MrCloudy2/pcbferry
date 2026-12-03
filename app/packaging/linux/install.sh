#!/bin/sh
# Install pcbferry-app from this folder, for you (default) or for everyone:
#
#   ./install.sh                        into ~/.local: lib/pcbferry-app (the app, the command
#                                       line and the engine), bin/ links, the menu entry, icon
#   sudo PREFIX=/usr/local ./install.sh for everyone
#   ./install.sh --uninstall            remove it again (with the same PREFIX)
#
# The KiCad plugin's engine (~/.local/share/pcbferry) is left alone.
set -eu

PREFIX=${PREFIX:-$HOME/.local}
LIB=$PREFIX/lib/pcbferry-app
BIN=$PREFIX/bin
APPS=$PREFIX/share/applications
ICONS=$PREFIX/share/icons/hicolor
here=$(cd "$(dirname "$0")" && pwd -P)

# Caches the desktop keeps there are brought up to date (none is created)
refresh() {
    if [ -f "$APPS/mimeinfo.cache" ] && command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database -q "$APPS" 2>/dev/null || true
    fi
    if [ -f "$ICONS/icon-theme.cache" ] && command -v gtk-update-icon-cache >/dev/null 2>&1; then
        gtk-update-icon-cache -q "$ICONS" 2>/dev/null || true
    fi
}

# Remove BIN/NAME only if it is our link
unlink_ours() {
    if [ -L "$BIN/$1" ] && [ "$(readlink "$BIN/$1")" = "$LIB/$1" ]; then
        rm -f "$BIN/$1"
    fi
}

uninstall() {
    unlink_ours pcbferry-app
    unlink_ours pcbferry
    rm -f "$APPS/pcbferry-app.desktop" "$ICONS/256x256/apps/pcbferry-app.png" \
        "$ICONS/scalable/apps/pcbferry-app.svg"
    rm -rf "$LIB"
    refresh
}

case "${1:-}" in
    --uninstall)
        uninstall
        echo "pcbferry-app removed from $PREFIX"
        exit 0
        ;;
    "") ;;
    *)
        sed -n '2,10s/^# \{0,1\}//p' "$0"
        exit 2
        ;;
esac

if ! [ -x "$here/pcbferry-app" ] || ! [ -d "$here/engine" ]; then
    echo "install.sh: run it from the unpacked pcbferry-app folder" >&2
    exit 1
fi
if [ "$here" = "$LIB" ]; then
    echo "install.sh: this is the installed copy; run the one in the unpacked folder" >&2
    exit 1
fi

# A new version replaces the old one whole (the engine changes with it)
rm -rf "$LIB"
mkdir -p "$LIB" "$BIN" "$APPS" "$ICONS/256x256/apps" "$ICONS/scalable/apps"
cp -R "$here/." "$LIB/"

for name in pcbferry-app pcbferry; do
    if [ -e "$BIN/$name" ] && ! [ -L "$BIN/$name" ]; then
        echo "install.sh: $BIN/$name exists and isn't a link; left as it is" >&2
        echo "            (pcbferry-app's is $LIB/$name)" >&2
        continue
    fi
    ln -sfn "$LIB/$name" "$BIN/$name"
done

sed -e "s|^Exec=pcbferry-app|Exec=$LIB/pcbferry-app|" -e "/^Exec=/a TryExec=$LIB/pcbferry-app" \
    "$here/pcbferry-app.desktop" > "$APPS/pcbferry-app.desktop"
cp "$here/pcbferry-app.png" "$ICONS/256x256/apps/pcbferry-app.png"
cp "$here/pcbferry-app.svg" "$ICONS/scalable/apps/pcbferry-app.svg"
refresh

echo "pcbferry-app installed in $LIB"
case ":$PATH:" in
    *":$BIN:"*) ;;
    *) echo "note: $BIN isn't on your PATH; the menu entry works anyway" ;;
esac
