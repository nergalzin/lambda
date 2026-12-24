#!/usr/bin/env bash
# Builds dist/Lambda-VERSION-x86_64.AppImage, one file that runs without being installed.
#
# It is built in a Debian 13 of its own, in ~/.cache/lambda-appimage, so that it also runs on
# systems that are older than this one: it needs glibc 2.39, or newer. Nothing is installed in your
# system, and there is no sudo. The first time it downloads about 700 MB.
#
#   scripts/build-appimage.sh           builds it
#   scripts/build-appimage.sh --clean   deletes that Debian
set -euo pipefail
APP_ID=io.github.nergalzin.Lambda
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WORK="${XDG_CACHE_HOME:-$HOME/.cache}/lambda-appimage"
RUNTIME_URL=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
RUNTIME_SUM=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
RUST=1.92.0
die() { printf 'Error: %s\n' "$*" >&2; exit 1; }

[ "$(uname -m)" = x86_64 ] || die "Only x86_64 is supported"
for tool in unshare newuidmap bwrap curl python3; do
    command -v "$tool" >/dev/null || die "Missing: $tool (they are in util-linux, shadow, bubblewrap, curl and python)"
done
# The files of the Debian belong to its own users, which are numbers of yours
as_root() { unshare --map-auto --map-root-user "$@"; }
if [ "${1:-}" = --clean ]; then
    [ ! -d "$WORK" ] || as_root rm -rf "$WORK"
    echo "Deleted: $WORK"
    exit 0
fi
mkdir -p "$WORK/home" "$ROOT/dist"

in_debian() {
    as_root bwrap --bind "$WORK/debian" / --dev /dev --proc /proc --tmpfs /tmp --tmpfs /run \
        --ro-bind /etc/resolv.conf /etc/resolv.conf --bind "$WORK/home" /build \
        --ro-bind "$ROOT" /code --clearenv --setenv HOME /build --setenv LC_ALL C.UTF-8 \
        --setenv PATH /build/.cargo/bin:/usr/sbin:/usr/bin:/sbin:/bin --chdir /build \
        --die-with-parent "$@"
}

if [ ! -f "$WORK/debian.ready" ]; then
    echo "Getting Debian 13..."
    # The official image, which is checked with the sum that names it
    python3 - "$WORK/debian.tar.gz" <<'PYTHON'
import hashlib, json, sys, urllib.request

BASE = "https://registry-1.docker.io/v2/library/debian"
KINDS = "application/vnd.oci.image.index.v1+json, application/vnd.oci.image.manifest.v1+json"
login = "https://auth.docker.io/token?service=registry.docker.io&scope=repository:library/debian:pull"
token = json.load(urllib.request.urlopen(login))["token"]


def get(path):
    request = urllib.request.Request(f"{BASE}/{path}", headers={"Accept": KINDS})
    # Not sent to where the files are, which refuses it
    request.add_unredirected_header("Authorization", f"Bearer {token}")
    return urllib.request.urlopen(request).read()


def checked(path):
    data = get(path)
    if "sha256:" + hashlib.sha256(data).hexdigest() != path.split("/")[-1]:
        sys.exit("The download is not right: " + path)
    return data


images = json.loads(get("manifests/trixie-slim"))["manifests"]
image = next(i["digest"] for i in images if i["platform"]["architecture"] == "amd64")
layers = json.loads(checked("manifests/" + image))["layers"]
assert len(layers) == 1
open(sys.argv[1], "wb").write(checked("blobs/" + layers[0]["digest"]))
PYTHON
    [ ! -d "$WORK/debian" ] || as_root rm -rf "$WORK/debian"
    mkdir "$WORK/debian"
    as_root tar -xpf "$WORK/debian.tar.gz" -C "$WORK/debian"
    rm "$WORK/debian.tar.gz"
    in_debian bash -euc '
        export DEBIAN_FRONTEND=noninteractive
        echo "APT::Sandbox::User \"root\";" > /etc/apt/apt.conf.d/90sandbox
        apt-get -q update
        apt-get -qy install --no-install-recommends build-essential pkg-config curl ca-certificates \
            patchelf squashfs-tools meson gettext sassc bison libexpat1-dev libgtk-4-dev \
            libadwaita-1-dev libappstream-dev wayland-protocols libdrm-dev libssl-dev libsqlite3-dev \
            libudev-dev libfontconfig-dev libglib2.0-dev-bin librsvg2-common adwaita-icon-theme
        apt-get clean'
    touch "$WORK/debian.ready"
fi
if ! cmp -s "$ROOT/build-aux/toolkit.sh" "$WORK/toolkit.done"; then
    echo "Building GTK..."
    in_debian bash /code/build-aux/toolkit.sh
    cp "$ROOT/build-aux/toolkit.sh" "$WORK/toolkit.done"
fi
if ! in_debian rustc --version 2>/dev/null | grep -qF "$RUST"; then
    in_debian bash -euo pipefail -c "curl -fsSL https://sh.rustup.rs |
        sh -s -- -qy --profile minimal --no-modify-path --default-toolchain $RUST"
fi
if ! echo "$RUNTIME_SUM  $WORK/home/runtime" | sha256sum -c --status 2>/dev/null; then
    curl -fsSL -o "$WORK/home/runtime" "$RUNTIME_URL"
    echo "$RUNTIME_SUM  $WORK/home/runtime" | sha256sum -c --status || die "The runtime is not the expected one"
fi

echo "Building..."
in_debian bash /code/build-aux/appdir.sh "$APP_ID"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)"
FILE="$ROOT/dist/Lambda-$VERSION-x86_64.AppImage"
rm -f "$FILE"
cat "$WORK/home/runtime" "$WORK/home/lambda.squashfs" > "$FILE"
chmod 755 "$FILE"
echo "Done: $FILE"
