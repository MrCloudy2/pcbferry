# pcbferry-bin for Arch Linux

`PKGBUILD` packages the released Linux app (`pcbferry-app-linux-x86_64.tar.xz`) as it is:
the app, the `pcbferry` command line and the engine go to `/opt/pcbferry`, with
`pcbferry-app` and `pcbferry` in `/usr/bin`, the menu entry and the icons. The app's own
check for new releases is off there (`PCBFERRY_NO_UPDATE_CHECK`), since pacman updates it.

Install it from here:

    cd app/packaging/aur && makepkg -si

## Publishing to the AUR

The package isn't on the AUR yet: new AUR accounts can't be registered at the moment. Once
there is an account with an SSH key:

    git clone ssh://aur@aur.archlinux.org/pcbferry-bin.git
    cp PKGBUILD .SRCINFO pcbferry-bin/
    cd pcbferry-bin && git add PKGBUILD .SRCINFO && git commit -m 'pcbferry-bin 0.3.0' && git push

For each release, after its assets are up: `./update.sh VERSION` (sets `pkgver`, the
tarball's sha256 from the release and `pkgrel=1`, and rewrites `.SRCINFO`), commit it here,
and push the two files to the AUR repository the same way.

namcap reports ELF files under `/opt` and unstripped binaries: both on purpose for a `-bin`
package that carries its own engine.
