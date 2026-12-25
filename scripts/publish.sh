#!/usr/bin/env bash
# Publishes the version of Cargo.toml in GitHub: pushes the commits and creates the tag and the
# release, with the two files of dist and what the metainfo file says is new. It shows everything
# and asks before. Run scripts/build-release.sh first.
#
#   scripts/publish.sh             publishes it
#   scripts/publish.sh --dry-run   only shows what it would publish
#
# It needs the GitHub CLI (gh), after `gh auth login`.
set -euo pipefail
cd "$(dirname "$0")/.."
REPO=nergalzin/lambda
METAINFO=data/io.github.nergalzin.Lambda.metainfo.xml
die() { printf 'Error: %s\n' "$*" >&2; exit 1; }
DRY=
case "${1:-}" in
    '') ;;
    --dry-run) DRY=1 ;;
    *) die "Unknown option: $1" ;;
esac

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
TAG="v$VERSION"
FILES=("dist/Lambda-$VERSION-x86_64.AppImage" "dist/Lambda-$VERSION-x86_64.flatpak")

[ -z "$(git status --porcelain)" ] || die "There are changes without a commit"
[ "$(git branch --show-current)" = main ] || die "This is not the branch main"
COMMITTED="$(git log -1 --format=%ct)"
for file in "${FILES[@]}"; do
    [ -f "$file" ] || die "$file is missing. Run scripts/build-release.sh"
    [ "$(stat -c %Y "$file")" -ge "$COMMITTED" ] ||
        die "$file is older than the last commit. Run scripts/build-release.sh"
done
NOTES="$(python3 - "$METAINFO" "$VERSION" <<'PYTHON'
import sys
import xml.etree.ElementTree as ET

release = ET.parse(sys.argv[1]).find(f"releases/release[@version='{sys.argv[2]}']")
if release is None:
    sys.exit(f"Error: the metainfo file says nothing about version {sys.argv[2]}")
blocks = []
for block in release.find("description"):
    if block.tag == "ul":
        blocks.append("\n".join("- " + " ".join(item.text.split()) for item in block))
    else:
        blocks.append(" ".join(block.text.split()))
print("\n\n".join(blocks))
PYTHON
)"

echo "Lambda $VERSION, with the tag $TAG, in github.com/$REPO"
echo
printf '%s\n' "$NOTES"
echo
ls -lh "${FILES[@]}"
echo
echo "Commits to push:"
git log --oneline origin/main..HEAD
[ -z "$DRY" ] || exit 0

command -v gh >/dev/null || die "The GitHub CLI is missing (in Arch, the package github-cli)"
gh auth status >/dev/null 2>&1 || die "Run: gh auth login"
TAGS="$(git ls-remote --tags origin "refs/tags/$TAG")" || die "GitHub does not answer"
[ -z "$TAGS" ] || die "$TAG is already published"
read -rp "Publish it? [y/N] " answer
[[ "$answer" =~ ^[Yy]$ ]] || { echo "Nothing was published"; exit 0; }
git push origin main
gh release create "$TAG" "${FILES[@]}" --repo "$REPO" --target "$(git rev-parse HEAD)" \
    --title "Lambda $VERSION" --notes "$NOTES"
git fetch --quiet --tags origin
