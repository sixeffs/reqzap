#!/usr/bin/env bash
# Makes the .tar.gz for Linux systems that use neither .deb nor .rpm, such as Arch.
# It holds the same files as the .deb, so run this after `npm run bundle`.
set -euo pipefail

version="$(node -p 'require("./package.json").version')"
bundle=target/release/bundle
name="Reqzap-$version-linux-x86_64"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

mkdir -p "$work/$name" "$bundle/tar"
cp -r "$bundle/deb/Reqzap_${version}_amd64/data/usr" "$work/$name/files"
cp LICENSE NOTICE "$work/$name/"
install -m 755 scripts/linux-install.sh "$work/$name/install.sh"
tar -C "$work" --owner=0 --group=0 --sort=name -czf "$bundle/tar/$name.tar.gz" "$name"
echo "$bundle/tar/$name.tar.gz"
