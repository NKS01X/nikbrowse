#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
version="${1:?Usage: package-linux.sh VERSION [BROWSER_BINARY] [OUTPUT_DIR]}"
binary="${2:-$root/target/release/browser}"
output="${3:-$root/dist}"
cef="${CEF_PATH:?Set CEF_PATH to the exported Linux CEF runtime}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+([~+.-][a-zA-Z0-9.+~-]+)?$ ]]
test -x "$binary"
test -f "$cef/libcef.so"
test -f "$cef/icudtl.dat"
test -f "$cef/locales/en-US.pak"
mkdir -p "$output"
stage="$(mktemp -d "$output/.package.XXXXXXXX")"
trap 'rm -rf -- "$stage"' EXIT

name="rustbrowser-${version}-linux-x86_64"
app="$stage/$name"
mkdir -p "$app/locales"
install -m 755 "$binary" "$app/browser"
if [[ "${NIKBROWSE_STRIP:-1}" == "1" ]]; then
  strip "$app/browser"
fi
shopt -s nullglob
for path in "$cef"/*.so "$cef"/*.so.* "$cef"/*.pak "$cef"/*.bin "$cef"/*.dat "$cef"/*.json; do
  [[ "$(basename "$path")" == "archive.json" ]] || install -m 644 "$path" "$app/"
done
for path in "$cef"/locales/*.pak; do
  install -m 644 "$path" "$app/locales/"
done
for path in LICENSE.txt CREDITS.html; do
  if [[ -f "$cef/$path" ]]; then
    install -m 644 "$cef/$path" "$app/$path"
  fi
done
install -m 644 "$root/README.md" "$root/CHANGELOG.md" "$app/"
install -d "$app/licenses"
install -m 644 "$root/frontend/assets/fonts/"*-LICENSE.txt "$app/licenses/"
cat > "$app/rustbrowser" <<'WRAPPER'
#!/bin/sh
set -eu
dir="$(dirname "$(readlink -f "$0")")"
export LD_LIBRARY_PATH="$dir${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$dir/browser" "$@"
WRAPPER
chmod 755 "$app/rustbrowser"

if [[ "${NIKBROWSE_PACKAGE_TAR:-1}" == "1" ]]; then
  tar -C "$stage" -czf "$output/$name.tar.gz" "$name"
fi

pkg="$stage/deb"
mkdir -p "$pkg/DEBIAN" "$pkg/opt" "$pkg/usr/bin"
mv "$app" "$pkg/opt/rustbrowser"
ln -s /opt/rustbrowser/rustbrowser "$pkg/usr/bin/rustbrowser"
install -D -m 644 "$root/debian/rustbrowser.desktop" "$pkg/usr/share/applications/rustbrowser.desktop"
install -D -m 644 "$root/packaging/apparmor/rustbrowser" "$pkg/etc/apparmor.d/rustbrowser"
install -D -m 644 "$root/assets/icon.png" "$pkg/usr/share/icons/hicolor/128x128/apps/rustbrowser.png"
cat > "$pkg/DEBIAN/control" <<CONTROL
Package: rustbrowser
Version: $version
Section: web
Priority: optional
Architecture: amd64
Depends: libc6, libnss3, libnspr4, libgbm1, libdrm2, libxkbcommon0, libasound2t64 | libasound2, libgtk-3-0t64 | libgtk-3-0, libatk-bridge2.0-0t64, libcups2t64, libx11-6, libxcomposite1, libxdamage1, libxfixes3, libxrandr2, xdg-utils
Recommends: apparmor
Maintainer: NKS01X <noreply@users.noreply.github.com>
Description: NikBrowse desktop web browser
 A browser for Ubuntu with workspace tabs and a Rust shell built on CEF.
CONTROL
cat > "$pkg/DEBIAN/postinst" <<'POSTINST'
#!/bin/sh
set -eu
if command -v apparmor_parser >/dev/null 2>&1 && [ -r /sys/module/apparmor/parameters/enabled ] &&
   [ "$(cat /sys/module/apparmor/parameters/enabled)" = Y ]; then
  apparmor_parser -r /etc/apparmor.d/rustbrowser
fi
POSTINST
cat > "$pkg/DEBIAN/prerm" <<'PRERM'
#!/bin/sh
set -eu
if [ "$1" = remove ] && command -v apparmor_parser >/dev/null 2>&1 &&
   [ -r /sys/module/apparmor/parameters/enabled ] &&
   [ "$(cat /sys/module/apparmor/parameters/enabled)" = Y ]; then
  apparmor_parser -R /etc/apparmor.d/rustbrowser || true
fi
PRERM
chmod 755 "$pkg/DEBIAN/"{postinst,prerm}
find "$pkg" -type d -exec chmod 755 {} +
package="rustbrowser_${version}_amd64.deb"
dpkg-deb -Zxz -z3 --threads-max=2 --root-owner-group --build "$pkg" "$output/$package"
(
  cd "$output"
  files=("$package")
  if [[ "${NIKBROWSE_PACKAGE_TAR:-1}" == "1" ]]; then
    files+=("$name.tar.gz")
  fi
  sha256sum "${files[@]}" > SHA256SUMS.txt
)
