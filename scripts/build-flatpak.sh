#!/usr/bin/env bash
# Builds dist/Lambda-VERSION-ARCHITECTURE.flatpak, one file that installs Lambda on any computer with Flatpak.
# The first time it downloads about 2 GB of tools, for your user only.
set -euo pipefail
APP_ID=io.github.nergalzin.Lambda
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
die() { printf 'Error: %s\n' "$*" >&2; exit 1; }

command -v flatpak >/dev/null || die "Flatpak is not installed. See https://flatpak.org/setup/"
if command -v flatpak-builder >/dev/null; then
    builder=(flatpak-builder)
elif flatpak info org.flatpak.Builder >/dev/null 2>&1; then
    builder=(flatpak run org.flatpak.Builder)
else
    die "flatpak-builder is missing. Run: flatpak install --user flathub org.flatpak.Builder"
fi
cd "$ROOT"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
FILE="dist/Lambda-$VERSION-$(uname -m).flatpak"
mkdir -p dist
"${builder[@]}" --user --install-deps-from=flathub --force-clean --disable-rofiles-fuse \
    --state-dir=.flatpak-builder --repo=.flatpak-repo .flatpak-build "build-aux/$APP_ID.json"
flatpak build-bundle --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo \
    .flatpak-repo "$FILE" "$APP_ID"
echo "Done. To install or update it: flatpak install --user $FILE"
