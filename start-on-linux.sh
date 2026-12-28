#!/usr/bin/env bash
# Runs as root in a fresh container of one Linux distribution. Installs the finished app the way a person would,
# starts it, and checks that its window draws something. Usage: start-on-linux.sh FOLDER_WITH_FILES OUT_FOLDER
set -euo pipefail
files="$1"; out="$2"; mkdir -p "$out"
. /etc/os-release
echo "== $PRETTY_NAME, $(ldd --version 2>&1 | head -1)"
app=/usr/bin/reqzap
fail() { echo "FAIL | $PRETTY_NAME | $1"; exit 1; }
tar_install() { mkdir /tmp/tar; tar -xzf "$files"/*.tar.gz -C /tmp/tar; bash -c "/tmp/tar/*/install.sh"; }

case " $ID ${ID_LIKE:-} " in
  *" debian "*)
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq; apt-get install -y -qq "$files"/*.deb > /tmp/log 2>&1 || { tail -20 /tmp/log; fail "the .deb doesn't install"; }
    apt-get install -y -qq xvfb xdotool imagemagick > /dev/null 2>&1; kind=.deb ;;
  *" fedora "* | *" rhel "*)
    dnf install -y -q "$files"/*.rpm > /tmp/log 2>&1 || { tail -20 /tmp/log; fail "the .rpm doesn't install"; }
    dnf install -y -q xorg-x11-server-Xvfb xdotool ImageMagick > /dev/null 2>&1; kind=.rpm ;;
  *suse*)
    zypper -n --no-gpg-checks install --allow-unsigned-rpm "$files"/*.rpm > /tmp/log 2>&1 || { tail -20 /tmp/log; fail "the .rpm doesn't install"; }
    zypper -n install xorg-x11-server-Xvfb xdotool ImageMagick > /tmp/log 2>&1 || zypper -n install xvfb-run xdotool ImageMagick > /tmp/log 2>&1 || tail /tmp/log; kind=.rpm ;;
  *" arch "*)
    pacman -Syu --noconfirm > /dev/null 2>&1
    ! tar_install > /tmp/log 2>&1 || fail "it didn't notice that WebKitGTK is missing"
    grep -q 'pacman -S webkit2gtk-4.1 gtk3' /tmp/log || { cat /tmp/log; fail "it doesn't say what is missing"; }
    pacman -S --noconfirm webkit2gtk-4.1 gtk3 xorg-server-xvfb xdotool imagemagick > /dev/null 2>&1
    rm -rf /tmp/tar; tar_install; app="$HOME/.local/bin/reqzap"; kind=.tar.gz ;;
  *" void "*)
    xbps-install -Syu xbps > /dev/null 2>&1; xbps-install -Syu > /dev/null 2>&1
    xbps-install -Sy bash tar libwebkit2gtk41 gtk+3 xorg-server-xvfb xdotool ImageMagick > /tmp/log 2>&1 || { tail /tmp/log; fail "WebKitGTK isn't there"; }
    tar_install; app="$HOME/.local/bin/reqzap"; kind=.tar.gz ;;
  *) fail "this script doesn't know that system" ;;
esac

export DISPLAY=:7 LANG=C.UTF-8
Xvfb :7 -screen 0 1280x860x24 > /dev/null 2>&1 & sleep 2
"$app" > /tmp/app.log 2>&1 & pid=$!
window=
for _ in $(seq 60); do
  kill -0 $pid 2> /dev/null || { cat /tmp/app.log; fail "the app closed by itself"; }
  window="$(xdotool search --onlyvisible --name '^Reqzap$' 2> /dev/null | head -1)" && [ -n "$window" ] && break
  sleep 1
done
[ -n "$window" ] || { cat /tmp/app.log; fail "no window appeared"; }
colors=0
for _ in $(seq 30); do
  import -window root "$out/window.png" 2> /dev/null || magick import -window root "$out/window.png" || true
  colors="$( (magick "$out/window.png" -format %k info: 2> /dev/null || convert "$out/window.png" -format %k info: 2> /dev/null) || echo 0)"
  # A blank window has a handful of colors. The tour over the app has hundreds.
  [ "$colors" -gt 200 ] && break
  sleep 1
done
[ "$colors" -gt 200 ] || { cat /tmp/app.log; fail "the window stays blank ($colors colors)"; }
sleep 5; kill -0 $pid 2> /dev/null || fail "the app closed soon after it started"
kill $pid; wait $pid 2> /dev/null || true

case "$kind" in
  .tar.gz)
    grep -qx "Exec=\"$app\"" "$HOME/.local/share/applications/Reqzap.desktop" || fail "the menu entry is wrong"
    bash -c "/tmp/tar/*/install.sh remove" > /dev/null; [ ! -e "$app" ] || fail "it wasn't removed"
    left="$(find "$HOME/.local" -iname '*reqzap*' -not -path '*/share/io.github.sixeffs.reqzap*')"; [ -z "$left" ] || fail "left behind: $left" ;;
esac
echo "PASS | $PRETTY_NAME | $kind installs, starts and shows its window ($colors colors)"
