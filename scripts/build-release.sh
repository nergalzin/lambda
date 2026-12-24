#!/usr/bin/env bash
# Builds what a release has, in dist: the AppImage and the Flatpak, named as the updates of the
# app look for them. Publishing them is up to you: see "Publish a version" in the README.
set -euo pipefail
cd "$(dirname "$0")/.."
scripts/build-appimage.sh
scripts/build-flatpak.sh
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
grep -q "<release version=\"$VERSION\"" data/io.github.nergalzin.Lambda.metainfo.xml ||
    echo "Warning: the metainfo file says nothing about version $VERSION" >&2
echo
echo "For the release v$VERSION:"
ls -lh dist/Lambda-"$VERSION"-*
