#!/usr/bin/env bash
# Builds Lambda and installs it for your user: no sudo. Running it again updates it.
#
#   scripts/install.sh                 installs in ~/.local
#   scripts/install.sh --prefix DIR    installs in another folder (advanced)
#
# Your library and settings are never touched.
set -euo pipefail

APP_ID=io.github.nergalzin.Lambda
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PREFIX="$HOME/.local"
die() { printf 'Error: %s\n' "$*" >&2; exit 1; }

while [ $# -gt 0 ]; do
    case "$1" in
        --prefix) [ $# -ge 2 ] || die "--prefix needs a folder"; PREFIX="$2"; shift ;;
        -h|--help) sed -n '2,7s/^# \{0,1\}//p' "$0"; exit 0 ;;
        *) die "Unknown option: $1 (see --help)" ;;
    esac
    shift
done
mkdir -p "$PREFIX"
PREFIX="$(cd "$PREFIX" && pwd)"
case "$PREFIX" in *[!A-Za-z0-9/._-]*) die "Choose a folder without spaces or symbols in its name: $PREFIX" ;; esac

missing=()
for tool in cargo pkg-config glib-compile-resources; do
    command -v "$tool" >/dev/null || missing+=("$tool")
done
[ ${#missing[@]} -eq 0 ] || die "Missing: ${missing[*]}. The README lists what is needed."
pkg-config --exists 'gtk4 >= 4.14' 'libadwaita-1 >= 1.6' openssl libudev sqlite3 fontconfig ||
    die "GTK 4.14, libadwaita 1.6, OpenSSL, udev, SQLite or fontconfig is missing, or is too old. The README lists what is needed."

LIST="$PREFIX/share/lambda-launcher/installed-files"
if [ -e "$PREFIX/bin/lambda" ] && [ ! -f "$LIST" ]; then
    die "$PREFIX/bin/lambda belongs to another program. Nothing was changed."
fi

echo "Building (the first time takes a few minutes)..."
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
(cd "$ROOT" && CARGO_TARGET_DIR="$TARGET" cargo build --release --locked --bin lambda)

ICONS=share/icons/hicolor
install -Dm755 "$TARGET/release/lambda" "$PREFIX/bin/lambda"
for icon in "scalable/apps/$APP_ID.svg" "symbolic/apps/$APP_ID-symbolic.svg"; do
    install -Dm644 "$ROOT/data/icons/hicolor/$icon" "$PREFIX/$ICONS/$icon"
done
# With the whole path: ~/.local/bin is not always in the PATH of the desktop
install -Dm644 "$ROOT/data/$APP_ID.desktop" "$PREFIX/share/applications/$APP_ID.desktop"
sed -i "s|^Exec=lambda|Exec=$PREFIX/bin/lambda|" "$PREFIX/share/applications/$APP_ID.desktop"
install -Dm644 "$ROOT/data/$APP_ID.metainfo.xml" "$PREFIX/share/metainfo/$APP_ID.metainfo.xml"
# GNOME only looks for these in the folders of the system, and in the Flatpak
SEARCH="$APP_ID.SearchProvider"
install -Dm644 "$ROOT/data/$SEARCH.ini" "$PREFIX/share/gnome-shell/search-providers/$SEARCH.ini"
install -Dm644 "$ROOT/data/$SEARCH.service" "$PREFIX/share/dbus-1/services/$SEARCH.service"
sed -i "s|^Exec=lambda|Exec=$PREFIX/bin/lambda|" "$PREFIX/share/dbus-1/services/$SEARCH.service"
mkdir -p "$(dirname "$LIST")"
# Where the app finds the script that updates it
printf '%s\n' "$ROOT" > "$(dirname "$LIST")/source"
printf '%s\n' bin/lambda "$ICONS/scalable/apps/$APP_ID.svg" "$ICONS/symbolic/apps/$APP_ID-symbolic.svg" \
    "share/applications/$APP_ID.desktop" "share/metainfo/$APP_ID.metainfo.xml" \
    "share/gnome-shell/search-providers/$SEARCH.ini" "share/dbus-1/services/$SEARCH.service" \
    share/lambda-launcher/source share/lambda-launcher/installed-files > "$LIST"

# So that the menu notices it now. Not having these tools is fine
update-desktop-database -q "$PREFIX/share/applications" 2>/dev/null || true
if [ -f "$PREFIX/$ICONS/icon-theme.cache" ]; then
    gtk4-update-icon-cache -qtf "$PREFIX/$ICONS" 2>/dev/null || true
fi

echo
echo "Lambda is installed. Open it from the applications menu, or run: $PREFIX/bin/lambda"
echo "To update: scripts/update.sh    To remove: scripts/uninstall.sh"
