#!/bin/sh
# Wraps the binary into MacMonitor.app and zips it.
#   usage: scripts/package-macos.sh <version> <path-to-binary> [output-dir]
# Signing: ad-hoc, or the certificate named by $SIGN_IDENTITY when it exists in the keychain.
# Mac Monitor needs no special permission, so an ad-hoc signature is enough to run it.
set -eu

version=${1:?usage: package-macos.sh <version> <binary> [output-dir]}
bin=${2:?usage: package-macos.sh <version> <binary> [output-dir]}
out=${3:-dist}

app="$out/MacMonitor.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$bin" "$app/Contents/MacOS/MacMonitor"
chmod 755 "$app/Contents/MacOS/MacMonitor"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Mac Monitor</string>
  <key>CFBundleDisplayName</key><string>Mac Monitor</string>
  <key>CFBundleIdentifier</key><string>io.github.mta6454.mac-monitor</string>
  <key>CFBundleExecutable</key><string>MacMonitor</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

identity="${SIGN_IDENTITY:-}"
if [ -n "$identity" ] && security find-certificate -c "$identity" >/dev/null 2>&1; then
  codesign --force --sign "$identity" "$app"
else
  codesign --force --sign - "$app"
fi
codesign --verify --strict "$app"

zip="MacMonitor-$version-macos.zip"
rm -f "$out/$zip"
ditto -c -k --keepParent "$app" "$out/$zip"
echo "$out/$zip"
