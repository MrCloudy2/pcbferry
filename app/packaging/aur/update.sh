#!/bin/sh
# Point the PKGBUILD at a release: ./update.sh 0.4.0
# Takes the app tarball's sha256 from the release, resets pkgrel and rewrites .SRCINFO.
set -eu
cd "$(dirname "$0")"
ver=${1:?usage: ./update.sh VERSION}
sum=$(gh release view "v$ver" -R MrCloudy2/pcbferry --json assets \
    --jq '.assets[] | select(.name == "pcbferry-app-linux-x86_64.tar.xz") | .digest')
case "$sum" in
    sha256:*) sum=${sum#sha256:} ;;
    *) echo "update.sh: v$ver has no pcbferry-app-linux-x86_64.tar.xz" >&2; exit 1 ;;
esac
sed -i -e "s/^pkgver=.*/pkgver=$ver/" -e "s/^pkgrel=.*/pkgrel=1/" \
    -e "s/^sha256sums=.*/sha256sums=('$sum')/" PKGBUILD
makepkg --printsrcinfo > .SRCINFO
echo "PKGBUILD and .SRCINFO now at $ver"
