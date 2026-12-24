#!/usr/bin/env bash
# Makes the pictures of the README again, in docs/screenshots.
#
# Every game in them is made up. The window opens on a virtual display with a home of its own: it
# does not see your library, your theme or your files, and it does not use the internet.
set -euo pipefail
cd "$(dirname "$0")/.."

WORK="$(mktemp -d)"
# What the display started may still be writing there for a moment
trap 'rm -rf "$WORK" 2>/dev/null || { sleep 2; rm -rf "$WORK"; }' EXIT
mkdir -p docs/screenshots "$WORK/config" "$WORK/data" "$WORK/cache"
cargo build --release --example screenshots
${PYTHON:-python3} scripts/demo-library.py "$WORK/library"
XDG_CONFIG_HOME="$WORK/config" XDG_DATA_HOME="$WORK/data" XDG_CACHE_HOME="$WORK/cache" \
    scripts/virtual-display.sh target/release/examples/screenshots "$WORK/library" docs/screenshots
