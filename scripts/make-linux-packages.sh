#!/usr/bin/env bash
# Builds the Linux packages from the release programs in target/release:
#   Knowlify-linux-amd64.deb (Ubuntu, Zorin, Mint, Debian), Knowlify-linux-x86_64.rpm (Fedora),
#   Knowlify-linux-x86_64.tar.gz (a folder that runs without installing); all in target/packages.
# Usage: scripts/make-linux-packages.sh <build number>   (needs dpkg-deb and rpmbuild)
set -euo pipefail

cd "$(dirname "$0")/.."
build="${1:?build number missing}"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1).$build"
out="$PWD/target/packages"
work="$PWD/target/linux-pkg"
rm -rf "$work"
mkdir -p "$out" "$work"

# The program's folder.
app="$work/Knowlify"
for f in knowlify knowlify-cli; do
    install -Dm755 --strip "target/release/$f" "$app/$f"
done
printf '%s\n' "$build" > "$app/build.txt"
install -m644 LICENSE-MIT LICENSE-APACHE "$app/"
install -m644 crates/knowlify-app/assets/fonts/OFL.txt "$app/FONT-LICENSE.txt"
tar -czf "$out/Knowlify-linux-x86_64.tar.gz" --owner=0 --group=0 -C "$work" Knowlify

# The installed files, the same in both packages.
stage="$work/stage"
mkdir -p "$stage/opt" "$stage/usr/bin"
cp -r "$app" "$stage/opt/knowlify"
for f in knowlify knowlify-cli; do
    ln -s "/opt/knowlify/$f" "$stage/usr/bin/$f"
done
install -Dm644 packaging/linux/knowlify.desktop "$stage/usr/share/applications/knowlify.desktop"
install -Dm644 crates/knowlify-app/assets/icon-256.png \
    "$stage/usr/share/icons/hicolor/256x256/apps/knowlify.png"

# Menu and icons are looked up in caches.
caches='command -v update-desktop-database >/dev/null && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t /usr/share/icons/hicolor || true'

deb="$work/deb"
cp -a "$stage" "$deb"
mkdir "$deb/DEBIAN"
cat > "$deb/DEBIAN/control" <<CONTROL
Package: knowlify
Version: $version
Architecture: amd64
Maintainer: Knowlify <knowlify@users.noreply.github.com>
Installed-Size: $(du -sk "$stage" | cut -f1)
Section: editors
Priority: optional
Homepage: https://github.com/spoerkfabian-oss/Knowlify
Depends: libc6 (>= 2.35), libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrandr2, libwayland-client0, libwayland-cursor0, libwayland-egl1, libegl1, libgl1
Recommends: xdg-desktop-portal
Description: Knowlify - your notes as ordinary files
 A fast notebook for a folder of Markdown files, with search and tags.
CONTROL
for s in postinst postrm; do
    printf '#!/bin/sh\n%s\n' "$caches" > "$deb/DEBIAN/$s"
    chmod 755 "$deb/DEBIAN/$s"
done
dpkg-deb -Zxz --root-owner-group --build "$deb" "$out/Knowlify-linux-amd64.deb"

rpm="$work/rpm"
mkdir -p "$rpm"
cat > "$rpm/knowlify.spec" <<SPEC
Name:           knowlify
Version:        $version
Release:        1
Summary:        Knowlify - your notes as ordinary files
License:        (MIT OR Apache-2.0) AND OFL-1.1
URL:            https://github.com/spoerkfabian-oss/Knowlify
BuildArch:      x86_64
AutoReqProv:    no
Requires:       glibc >= 2.35, libxkbcommon, libxkbcommon-x11, libX11, libX11-xcb, libXcursor, libXi, libXrandr, libwayland-client, libwayland-cursor, libwayland-egl, libglvnd-egl, libglvnd-glx
Recommends:     xdg-desktop-portal

%description
A fast notebook for a folder of Markdown files, with search and tags.

%install
cp -a "$stage/." "%{buildroot}/"

%post
$caches

%postun
$caches

%files
/opt/knowlify
/usr/bin/knowlify
/usr/bin/knowlify-cli
/usr/share/applications/knowlify.desktop
/usr/share/icons/hicolor/256x256/apps/knowlify.png
SPEC
rpmbuild --quiet -bb --define "_topdir $rpm" --define "debug_package %{nil}" \
    --define "_build_id_links none" "$rpm/knowlify.spec"
cp "$rpm"/RPMS/x86_64/*.rpm "$out/Knowlify-linux-x86_64.rpm"
ls -l "$out"
