#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
npm run build
cargo build --locked --release
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)"
dest="target/release/Rustlings GUI.app"
# iCloud Drive can add Finder metadata during signing in a synced project folder.
stage="$(mktemp -d "${TMPDIR:-/tmp}/rustlings-gui.XXXXXX")"
cleanup() {
  if [[ ! -e "$dest" && -d "$stage/previous.app" ]]; then
    mv "$stage/previous.app" "$dest" || return 1
  fi
  rm -rf "$stage"
}
trap cleanup EXIT
app="$stage/Rustlings GUI.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/rustlings-gui "$app/Contents/MacOS/rustlings-gui"
cp ui/LICENSE-dm-sans.txt LICENSE MANUAL.md "$app/Contents/Resources/"
cp icons/rustlings-gui.icns "$app/Contents/Resources/"
cp dist/*.LEGAL.txt "$app/Contents/Resources/"
node scripts/notices.mjs > "$app/Contents/Resources/Third-party notices.txt"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>uk.co.paradoxica.rustlings-gui</string>
<key>CFBundleExecutable</key><string>rustlings-gui</string>
<key>CFBundleIconFile</key><string>rustlings-gui.icns</string>
<key>CFBundleName</key><string>Rustlings GUI</string>
<key>CFBundleDisplayName</key><string>Rustlings GUI</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSHighResolutionCapable</key><true/>
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
<key>NSAppTransportSecurity</key><dict><key>NSAllowsLocalNetworking</key><true/></dict>
<key>NSHumanReadableCopyright</key><string>PARADOXICA Ltd.</string>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
xattr -d com.apple.FinderInfo "$app" 2>/dev/null || true
identity="$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application:[^"]*\)".*/\1/p' | head -1)"
if [[ -n "$identity" ]]; then
  codesign --force --options runtime --timestamp --sign "$identity" "$app"
else
  codesign --force --sign - "$app"
fi
codesign --verify --deep --strict "$app"
# Never overwrite mapped executable pages in a running, signed app.
if [[ -d "$dest" ]]; then mv "$dest" "$stage/previous.app"; fi
mv "$app" "$dest"
du -sh "$dest"
