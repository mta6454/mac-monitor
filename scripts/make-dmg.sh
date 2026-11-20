#!/bin/sh
# Builds the drag-to-install disk image: a window with MacMonitor.app and an Applications shortcut.
#   usage: scripts/make-dmg.sh <version> [dist-dir]      (run scripts/package-macos.sh first)
# The background arrow and icon layout are set through Finder (AppleScript). That is cosmetic and
# best effort: when Finder automation is not allowed the image is still built, with default icons.
set -eu

version=${1:?usage: make-dmg.sh <version> [dist-dir]}
dist=${2:-dist}
app="$dist/MacMonitor.app"
[ -d "$app" ] || { echo "missing $app: run scripts/package-macos.sh first" >&2; exit 1; }

vol="Mac Monitor"
rw="$dist/.MacMonitor-rw.dmg"
out="$dist/MacMonitor-$version.dmg"
mnt="/Volumes/$vol"

[ -d "$mnt" ] && hdiutil detach "$mnt" -force >/dev/null 2>&1 || true
rm -f "$rw" "$out"

hdiutil create -size 24m -fs HFS+ -volname "$vol" "$rw" >/dev/null
hdiutil attach "$rw" -mountpoint "$mnt" >/dev/null
trap 'hdiutil detach "$mnt" -force >/dev/null 2>&1 || true; rm -f "$rw"' EXIT

ditto "$app" "$mnt/MacMonitor.app"
ln -s /Applications "$mnt/Applications"
mkdir "$mnt/.background"
python3 -I "$(dirname "$0")/make-dmg-background.py" "$mnt/.background/background.png"

# Finder needs a moment to notice the new volume; each try is capped at 25 s so a Finder
# automation prompt nobody answers cannot hang the build.
layout() {
perl -e 'alarm 25; exec @ARGV' osascript <<OSA
tell application "Finder"
  tell disk "$vol"
    open
    set current view of container window to icon view
    set toolbar visible of container window to false
    set statusbar visible of container window to false
    set the bounds of container window to {200, 140, 740, 468}
    set opts to the icon view options of container window
    set arrangement of opts to not arranged
    set icon size of opts to 112
    set background picture of opts to file ".background:background.png"
    set position of item "MacMonitor.app" of container window to {140, 150}
    set position of item "Applications" of container window to {400, 150}
    update without registering applications
    delay 1
    close
  end tell
end tell
OSA
}
sleep 2
laid_out=0
for try in 1 2 3; do
  if layout >/dev/null 2>&1; then laid_out=1; break; fi
  sleep 2
done
[ "$laid_out" = 1 ] || echo "note: Finder layout skipped (automation not allowed or Finder did not see the volume)" >&2

sync
hdiutil detach "$mnt" >/dev/null
trap 'rm -f "$rw"' EXIT
hdiutil convert "$rw" -format UDZO -imagekey zlib-level=9 -o "$out" >/dev/null
echo "$out"
