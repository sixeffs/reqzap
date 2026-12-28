#!/bin/sh
# Installs Reqzap for your own account. It needs no administrator rights and changes nothing else.
#   ./install.sh          installs or updates it
#   ./install.sh remove   removes it. Your saved requests and settings stay
# Set PREFIX to use another place than ~/.local.
set -eu

prefix="${PREFIX:-$HOME/.local}"
here="$(cd "$(dirname "$0")" && pwd)"
entry="$prefix/share/applications/Reqzap.desktop"

remove() {
  rm -f "$prefix/bin/reqzap" "$entry"
  rm -rf "$prefix/lib/Reqzap"
  rm -f "$prefix"/share/icons/hicolor/*/apps/reqzap.png
}

if [ "${1:-}" = remove ]; then
  remove
  echo "Reqzap is removed. Your saved requests are still in their folder."
  exit 0
fi

needs="$(ldd "$here/files/bin/reqzap" 2>&1)" && runs=yes || runs=
missing="$(echo "$needs" | grep 'not found' || true)"
if [ -n "$missing" ]; then
  echo "Something that Reqzap needs is missing:" >&2
  echo "$missing" >&2
  echo >&2
  echo "Install WebKitGTK 4.1 and GTK 3 first, then run this again:" >&2
  echo "  Arch, Manjaro    sudo pacman -S webkit2gtk-4.1 gtk3" >&2
  echo "  Void             sudo xbps-install libwebkit2gtk41 gtk+3" >&2
  echo "  Gentoo           sudo emerge net-libs/webkit-gtk:4.1 x11-libs/gtk+:3" >&2
  echo "If they are already installed, this system is too old for Reqzap." >&2
  exit 1
fi
if [ -z "$runs" ]; then
  echo "Reqzap can't run here. It needs a 64-bit Intel or AMD system with glibc." >&2
  exit 1
fi

remove
mkdir -p "$prefix"
cp -R "$here/files/." "$prefix/"
# The full path works even where ~/.local/bin isn't searched for programs.
sed "s|^Exec=.*|Exec=\"$prefix/bin/reqzap\"|" "$here/files/share/applications/Reqzap.desktop" > "$entry"
echo "Reqzap is installed. Start it from your applications, or with: $prefix/bin/reqzap"
