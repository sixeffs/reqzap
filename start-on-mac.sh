#!/usr/bin/env bash
# Installs the finished app from its disk image, starts it and checks that a window opens.
set -eu
dmg="$(ls build/target/release/bundle/dmg/*.dmg)"
echo "$SHA256  $dmg" | shasum -a 256 -c

# The disk image asks people to accept the license before it opens.
mkdir -p /tmp/disk out
if ! (yes || true) | PAGER=cat hdiutil attach "$dmg" -mountpoint /tmp/disk -nobrowse > attach.log 2>&1; then
  tail -3 attach.log
  hdiutil convert "$dmg" -quiet -format UDTO -o /tmp/plain
  hdiutil attach /tmp/plain.cdr -mountpoint /tmp/disk -nobrowse > /dev/null
fi
cp -R /tmp/disk/Reqzap.app /Applications/
codesign --verify --deep --strict --verbose=2 /Applications/Reqzap.app || echo "NOTE: the signature isn't complete"

open /Applications/Reqzap.app
cat > windows.swift <<'S'
import CoreGraphics
let all = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] ?? []
for window in all where (window["kCGWindowOwnerName"] as? String)?.lowercased() == "reqzap" {
  let bounds = window["kCGWindowBounds"] as? [String: Double] ?? [:]
  let shown = window["kCGWindowIsOnscreen"] as? Bool ?? false
  if shown, bounds["Width", default: 0] > 300, bounds["Height", default: 0] > 300 { print("WINDOW \(bounds)") }
}
S
found=""
for _ in 1 2 3 4 5 6; do
  sleep 10
  found="$(swift windows.swift)"
  [ -z "$found" ] || break
done
screencapture -x out/mac.png || true
pgrep -il reqzap || { echo "The app isn't running"; ls ~/Library/Logs/DiagnosticReports | tail -5; exit 1; }
[ -n "$found" ] || { echo "The app runs but has no window"; exit 1; }
echo "$found"
# It has to keep running, too.
sleep 15
pgrep -il reqzap
echo "The app started and stayed open."
