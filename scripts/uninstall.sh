#!/usr/bin/env bash
# Removes Lambda installed with scripts/install.sh.
#
#   scripts/uninstall.sh                 asks whether to also delete your data
#   scripts/uninstall.sh --keep-data     keeps the library and the settings
#   scripts/uninstall.sh --delete-data   deletes them too, without asking
#   scripts/uninstall.sh --prefix DIR    if you installed in another folder
#
# Your games and the other launchers are never touched.
set -euo pipefail

PREFIX="$HOME/.local"
MODE=ask
die() { printf 'Error: %s\n' "$*" >&2; exit 1; }

while [ $# -gt 0 ]; do
    case "$1" in
        --keep-data) MODE=keep ;;
        --delete-data) MODE=delete ;;
        --prefix) [ $# -ge 2 ] || die "--prefix needs a folder"; PREFIX="$2"; shift ;;
        -h|--help) sed -n '2,9s/^# \{0,1\}//p' "$0"; exit 0 ;;
        *) die "Unknown option: $1 (see --help)" ;;
    esac
    shift
done

LIST="$PREFIX/share/lambda-launcher/installed-files"
if [ -f "$LIST" ]; then
    mapfile -t files < "$LIST"
    for file in "${files[@]}"; do
        case "$file" in ""|/*|*..*) continue ;; esac
        rm -f -- "$PREFIX/$file"
    done
    rmdir "$PREFIX/share/lambda-launcher" 2>/dev/null || true
    update-desktop-database -q "$PREFIX/share/applications" 2>/dev/null || true
    if [ -f "$PREFIX/share/icons/hicolor/icon-theme.cache" ]; then
        gtk4-update-icon-cache -qtf "$PREFIX/share/icons/hicolor" 2>/dev/null || true
    fi
    echo "Lambda was removed."
else
    echo "Lambda is not installed in $PREFIX."
fi

data=()
for folder in "${XDG_DATA_HOME:-$HOME/.local/share}/lambda" "${XDG_CONFIG_HOME:-$HOME/.config}/lambda" \
    "${XDG_CACHE_HOME:-$HOME/.cache}/lambda"; do
    if [ -d "$folder" ]; then data+=("$folder"); fi
done
[ ${#data[@]} -gt 0 ] || exit 0
if [ "$MODE" = ask ]; then
    echo "Your library, covers and settings are in:"
    printf '    %s\n' "${data[@]}"
    printf 'Delete them too? This cannot be undone. [y/N] '
    read -r answer || answer=n
    case "$answer" in [yYsS]*) MODE=delete ;; *) MODE=keep ;; esac
fi
if [ "$MODE" = delete ]; then
    rm -r -- "${data[@]}"
    echo "Your data was deleted."
else
    echo "Your data was kept."
fi
