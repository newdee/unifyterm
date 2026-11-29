#!/usr/bin/env bash
# Makes unifyterm.app and unifyterm-VERSION-macos-ARCH.dmg from a release build
# (run on macOS after `cargo build --release`).
#
#   packaging/macos/make-app.sh 0.1.0
#
# The .app holds unifyterm and ut in Contents/MacOS, Info.plist and the icon.
# With SIGN_IDENTITY set (a Developer ID in a keychain this shell can use), ut
# and then the app are signed, with the hardened runtime and a timestamp as
# notarizing wants; the release does that. Without it the app is not signed,
# and macOS asks once: open it with right-click > Open.
set -euo pipefail
version="${1:?usage: make-app.sh VERSION}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
arch="$(uname -m)"
out="$root/target/release/macos"
app="$out/UnifyTerm.app"
rm -rf "$out"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$root/target/release/unifyterm" "$root/target/release/ut" "$app/Contents/MacOS/"
sed "s/VERSION/$version/g" "$root/packaging/macos/Info.plist" > "$app/Contents/Info.plist"
cp "$root/LICENSE" "$root/THIRD-PARTY-NOTICES" "$app/Contents/Resources/"
# The icon: every size iconutil wants, from the 512-pixel picture.
set_dir="$out/unifyterm.iconset"; mkdir -p "$set_dir"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" "$root/packaging/icons/unifyterm-512.png" --out "$set_dir/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2)); [ "$double" -le 512 ] && sips -z "$double" "$double" "$root/packaging/icons/unifyterm-512.png" --out "$set_dir/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$set_dir" -o "$app/Contents/Resources/unifyterm.icns"
rm -rf "$set_dir"
if [ -n "${SIGN_IDENTITY:-}" ]; then
  # The program inside first, then the app (whose own program takes the bundle's identifier).
  codesign --force --options runtime --timestamp -s "$SIGN_IDENTITY" -i io.github.newdee.ut "$app/Contents/MacOS/ut"
  codesign --force --options runtime --timestamp -s "$SIGN_IDENTITY" "$app"
  codesign --verify --strict --verbose=2 "$app"
fi
dmg="$root/target/release/unifyterm-$version-macos-$arch.dmg"
hdiutil create -volname UnifyTerm -srcfolder "$app" -ov -format UDZO "$dmg" >/dev/null
echo "made $app and $dmg"