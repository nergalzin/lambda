#!/usr/bin/env bash
# Every check. The window opens on a virtual display, never on your screen.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fmt --check
cargo clippy --all-targets -- -D warnings
scripts/virtual-display.sh cargo test
