#!/usr/bin/env bash
# The part of scripts/build-appimage.sh that runs inside of Debian. The code is in /code, which
# can only be read, and the work is in /build.
set -euo pipefail
APP_ID="$1"
APP=/build/AppDir
LIBS=/usr/lib/x86_64-linux-gnu
export CARGO_TARGET_DIR=/build/target
export PKG_CONFIG_PATH=/opt/toolkit/lib/pkgconfig LD_LIBRARY_PATH=/opt/toolkit/lib

rm -rf "$APP" /build/lambda.squashfs
/code/scripts/install.sh --prefix "$APP/usr" >/dev/null
# These are for a program that is installed
rm -r "$APP/usr/share/lambda-launcher" "$APP/usr/share/dbus-1" "$APP/usr/share/gnome-shell"
sed -i 's|^Exec=.*|Exec=lambda|' "$APP/usr/share/applications/$APP_ID.desktop"
cp "$APP/usr/share/applications/$APP_ID.desktop" "$APP/"
cp "$APP/usr/share/icons/hicolor/scalable/apps/$APP_ID.svg" "$APP/"
ln -s "$APP_ID.svg" "$APP/.DirIcon"
ln -s usr/bin/lambda "$APP/AppRun"

# The modules that read images
mkdir -p "$APP/usr/lib/gdk-pixbuf"
cp "$LIBS"/gdk-pixbuf-2.0/2.10.0/loaders/*.so "$APP/usr/lib/gdk-pixbuf/"
"$LIBS/gdk-pixbuf-2.0/gdk-pixbuf-query-loaders" "$LIBS"/gdk-pixbuf-2.0/2.10.0/loaders/*.so |
    sed "s|\"$LIBS/gdk-pixbuf-2.0/2.10.0/loaders/|\"@FOLDER@/|" > "$APP/usr/lib/gdk-pixbuf/loaders.cache.in"

# These have to be the ones of the computer: the C library, and what its graphics drivers use
SYSTEM='^(ld-linux.*|lib(c|m|dl|rt|pthread|resolv|util|stdc\+\+|gcc_s|GL|EGL|GLX|GLdispatch|OpenGL|GLESv2|drm.*|gbm|X11.*|xcb|Xau|Xdmcp|z|zstd|expat|udev|fontconfig|freetype|uuid)\.so.*)$'
changed=1
while [ "$changed" = 1 ]; do
    changed=0
    for file in "$APP/usr/bin/lambda" "$APP"/usr/lib/*.so* "$APP"/usr/lib/gdk-pixbuf/*.so; do
        [ -f "$file" ] || continue
        while read -r name _ path _; do
            [ -n "$path" ] && [ -f "$path" ] || continue
            [[ ! "$name" =~ $SYSTEM ]] && [ ! -e "$APP/usr/lib/$name" ] || continue
            cp -L "$path" "$APP/usr/lib/$name"
            changed=1
        done < <(LD_LIBRARY_PATH="$APP/usr/lib:/opt/toolkit/lib" ldd "$file")
    done
done
# They find each other by where they are. A variable for it would also reach the games
strip --strip-unneeded "$APP"/usr/lib/*.so* "$APP"/usr/lib/gdk-pixbuf/*.so
for file in "$APP"/usr/lib/*.so*; do patchelf --set-rpath '$ORIGIN' "$file"; done
for file in "$APP"/usr/lib/gdk-pixbuf/*.so; do patchelf --set-rpath '$ORIGIN/..' "$file"; done
patchelf --set-rpath '$ORIGIN/../lib' "$APP/usr/bin/lambda"

mkdir -p "$APP/usr/share/glib-2.0/schemas" "$APP/usr/share/icons/Adwaita"
cp /opt/toolkit/share/glib-2.0/schemas/org.gtk.gtk4.*.xml "$APP/usr/share/glib-2.0/schemas/"
glib-compile-schemas --strict "$APP/usr/share/glib-2.0/schemas"
cp -r /usr/share/icons/Adwaita/{index.theme,symbolic} "$APP/usr/share/icons/Adwaita/"
# The licenses of what comes inside
mkdir -p "$APP/usr/share/doc/lambda"
cp /code/LICENSE /code/data/fonts/OFL.txt "$APP/usr/share/doc/lambda/"
for file in "$APP"/usr/lib/*.so*; do
    # The files of dpkg may be listed under /lib or under /usr/lib
    name="$(basename "$file")"
    package="$(dpkg -S "*/$name" 2>/dev/null | head -1 | cut -d: -f1)"
    if [ -n "$package" ] && [ -f "/usr/share/doc/$package/copyright" ]; then
        cp "/usr/share/doc/$package/copyright" "$APP/usr/share/doc/lambda/$package.txt"
    fi
done
mksquashfs "$APP" /build/lambda.squashfs -root-owned -noappend -comp zstd -Xcompression-level 19 -quiet -no-progress
