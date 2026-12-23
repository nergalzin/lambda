#!/usr/bin/env bash
# Gets the new version of the code and installs it. Your library and settings stay.
# The options are the ones of scripts/install.sh.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
git -C "$ROOT" pull --ff-only || {
    echo "Error: the new version could not be downloaded (see above). Nothing was changed." >&2
    exit 1
}
exec "$ROOT/scripts/install.sh" "$@"
