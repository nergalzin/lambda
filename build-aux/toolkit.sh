#!/usr/bin/env bash
# Builds GTK inside of the Debian of scripts/build-appimage.sh. The one of Debian 13 (4.18) crashes
# when it opens in a KWin of today.
set -euo pipefail
WAYLAND=1.26.0 WAYLAND_SUM=64176eaa46e4969903e286f8e5ef8331affc17fdf03ac9b58381d2b23162b7a3
GTK=4.22.5 GTK_SUM=7fd725deb2cb3f8dc218ad862c5056ff8548f49d3b0e4081796e444c22d19686
ADW=1.9.4 ADW_SUM=f5ab3453ee743dc293cdf96d6821789cd20e8d125d9b41637703c12bfa4162ee
export PKG_CONFIG_PATH=/opt/toolkit/lib/pkgconfig LD_LIBRARY_PATH=/opt/toolkit/lib
export PATH="/opt/toolkit/bin:$PATH"

build() {
    local name="$1" sum="$2" url="$3"
    shift 3
    curl -fsSL -o "$name.tar.xz" "$url"
    echo "$sum  $name.tar.xz" | sha256sum -c --quiet
    rm -rf "$name"
    tar -xf "$name.tar.xz"
    meson setup "$name/build" "$name" --prefix=/opt/toolkit --libdir=lib --buildtype=release \
        --wrap-mode=nodownload "$@"
    ninja -C "$name/build" install
    rm -rf "$name" "$name.tar.xz"
}
rm -rf /opt/toolkit
mkdir -p /build/toolkit
cd /build/toolkit
build "wayland-$WAYLAND" "$WAYLAND_SUM" \
    "https://gitlab.freedesktop.org/wayland/wayland/-/releases/$WAYLAND/downloads/wayland-$WAYLAND.tar.xz" \
    -Dtests=false -Ddocumentation=false -Ddtd_validation=false
# Without Vulkan, which needs more of the computer: it draws with OpenGL
build "gtk-$GTK" "$GTK_SUM" "https://download.gnome.org/sources/gtk/${GTK%.*}/gtk-$GTK.tar.xz" \
    -Dvulkan=disabled -Dmedia-gstreamer=disabled -Dprint-cups=disabled -Dintrospection=disabled \
    -Dbuild-demos=false -Dbuild-testsuite=false -Dbuild-examples=false -Dbuild-tests=false
build "libadwaita-$ADW" "$ADW_SUM" \
    "https://download.gnome.org/sources/libadwaita/${ADW%.*}/libadwaita-$ADW.tar.xz" \
    -Dintrospection=disabled -Dvapi=false -Dtests=false -Dexamples=false
