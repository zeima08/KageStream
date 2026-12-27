#!/bin/sh
# Construit une AppImage Linux autoportante pour l'application Rust + Qt.
# Prérequis : cargo (release), curl, une racine Qt 6 avec QtDeclarative et
# QtMultimedia (KAGESTREAM_QT_ROOT ou .tools/Qt/6.13.0/gcc_64).
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

APP_NAME="KageStream"
BIN_NAME="kagestream-rs"
VERSION="${KAGESTREAM_VERSION:-$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n 1)}"
VERSION="${VERSION#v}"
OUT_DIR="${KAGESTREAM_DIST_DIR:-$ROOT/dist/rust-qt}"
APPDIR="$OUT_DIR/AppDir"
OUTPUT="$OUT_DIR/KageStream-Rust-Qt-${VERSION}-x86_64.AppImage"
PORTABLE_TAR="$OUT_DIR/KageStream-Rust-Qt-${VERSION}-x86_64-portable.tar.gz"

QTROOT="${KAGESTREAM_QT_ROOT:-}"
if [ -z "$QTROOT" ]; then
    for candidate in \
        "$ROOT/.tools/Qt/6.13.0/gcc_64" \
        "$ROOT/.tools/Qt/6.12.2/gcc_64" \
        "$ROOT/.tools/Qt/6.12.1/gcc_64" \
        "$ROOT/.tools/Qt/6.9.3/gcc_64"; do
        if [ -x "$candidate/bin/qml" ]; then
            QTROOT="$candidate"
            break
        fi
    done
fi
if [ -z "$QTROOT" ] || [ ! -x "$QTROOT/bin/qml" ]; then
    echo "Erreur : Qt 6 (bin/qml) introuvable. Définis KAGESTREAM_QT_ROOT." >&2
    exit 1
fi

if ! command -v cargo >/dev/null 2>&1; then
    echo "Erreur : cargo introuvable." >&2
    exit 1
fi

echo "== Build Rust release =="
cargo build --release
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
case "$TARGET_DIR" in
    /*) ;;
    *) TARGET_DIR="$ROOT/$TARGET_DIR" ;;
esac
BINARY="$TARGET_DIR/release/$BIN_NAME"
if [ ! -x "$BINARY" ]; then
    echo "Erreur : binaire introuvable après build : $BINARY" >&2
    exit 1
fi

echo "== Préparation de l'AppDir =="
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" \
    "$APPDIR/usr/share/applications" \
    "$APPDIR/usr/share/icons/hicolor/256x256/apps" \
    "$APPDIR/usr/qt/bin" \
    "$APPDIR/usr/qt/lib" \
    "$APPDIR/usr/qt/runtime-libs"

cp "$BINARY" "$APPDIR/usr/bin/$BIN_NAME"

# Runtime Qt uniquement : le runtime QML, les bibliothèques partagées, les
# plugins et les modules QML. Les en-têtes et les archives statiques de outils
# de développement ne sont pas embarqués.
cp "$QTROOT/bin/qml" "$APPDIR/usr/qt/bin/qml"
for file in "$QTROOT"/lib/*.so*; do
    [ -e "$file" ] && cp -a "$file" "$APPDIR/usr/qt/lib/"
done
for file in "$QTROOT"/libicu*.so*; do
    [ -e "$file" ] && cp -a "$file" "$APPDIR/usr/qt/"
done
if [ -d "$QTROOT/runtime-libs" ]; then
    cp -a "$QTROOT/runtime-libs/." "$APPDIR/usr/qt/runtime-libs/"
fi

# Certaines bibliothèques système sont requises par Qt Network/QML mais ne
# sont pas garanties sur toutes les distributions minimales (libselinux,
# notamment). On les embarque pour que le runtime QML démarre même sans elles.
copy_host_library() {
    local soname="$1"
    local source=""
    if [ -e "$APPDIR/usr/qt/runtime-libs/$soname" ]; then
        return 0
    fi
    if command -v ldconfig >/dev/null 2>&1; then
        source=$(ldconfig -p 2>/dev/null | awk -v name="$soname" '$1 == name { print $NF; exit }')
    fi
    if [ -z "$source" ]; then
        source=$(find /usr/lib /lib -name "$soname" 2>/dev/null | head -n 1)
    fi
    if [ -z "$source" ] || [ ! -e "$source" ]; then
        echo "Erreur : $soname introuvable sur la machine de build. Installe la bibliothèque correspondante ou fournis un runtime Qt qui la contient." >&2
        exit 1
    fi
    cp -L "$source" "$APPDIR/usr/qt/runtime-libs/$soname"
    echo "  $soname embarqué depuis $source"
}
copy_host_library libselinux.so.1
copy_host_library libpcre2-8.so.0
copy_host_library libgssapi_krb5.so.2
copy_host_library libkrb5.so.3
copy_host_library libk5crypto.so.3
copy_host_library libkrb5support.so.0
copy_host_library libkeyutils.so.1
copy_host_library libcom_err.so.2
copy_host_library libFLAC.so.14
copy_host_library libogg.so.0
copy_host_library libopus.so.0
copy_host_library libpulse.so.0
copy_host_library libpulsecommon-17.0.so
copy_host_library libsndfile.so.1
copy_host_library libva.so.2
copy_host_library libva-drm.so.2
copy_host_library libvorbis.so.0
copy_host_library libvorbisenc.so.2

cp -a "$QTROOT/plugins" "$APPDIR/usr/qt/plugins"
cp -a "$QTROOT/qml" "$APPDIR/usr/qt/qml"

cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE=$(dirname "$(readlink -f "$0")")
export KAGESTREAM_QT_ROOT="$HERE/usr/qt"
exec "$HERE/usr/bin/kagestream-rs" "$@"
EOF
chmod +x "$APPDIR/AppRun"

cat > "$APPDIR/$APP_NAME.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=KageStream
GenericName=Simple but powerful stream recorder
Comment=Capture de flux, téléchargements vidéo et musique
Exec=kagestream-rs
Icon=KageStream
Categories=AudioVideo;Recorder;Video;
Terminal=false
StartupNotify=true
EOF
cp "$APPDIR/$APP_NAME.desktop" "$APPDIR/usr/share/applications/$APP_NAME.desktop"

if [ -f "$ROOT/assets/icons/kagestream.png" ]; then
    cp "$ROOT/assets/icons/kagestream.png" "$APPDIR/$APP_NAME.png"
    cp "$ROOT/assets/icons/kagestream.png" \
        "$APPDIR/usr/share/icons/hicolor/256x256/apps/$APP_NAME.png"
fi

echo "== Archive portable (sans FUSE) =="
rm -f "$PORTABLE_TAR"
tar --transform="s,^AppDir,KageStream-Rust-Qt-${VERSION}," \
    -czf "$PORTABLE_TAR" -C "$OUT_DIR" AppDir

echo "== appimagetool =="
APPIMAGETOOL="${KAGESTREAM_APPIMAGETOOL:-}"
if [ -z "$APPIMAGETOOL" ]; then
    if command -v appimagetool >/dev/null 2>&1; then
        APPIMAGETOOL=$(command -v appimagetool)
    else
        APPIMAGETOOL="$ROOT/.tools/appimagetool-x86_64.AppImage"
        if [ ! -f "$APPIMAGETOOL" ]; then
            mkdir -p "$ROOT/.tools"
            curl -fsSL \
                "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage" \
                -o "$APPIMAGETOOL"
            chmod +x "$APPIMAGETOOL"
        fi
        expected="ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0"
        actual=$(sha256sum "$APPIMAGETOOL" | awk '{print $1}')
        if [ "$actual" != "$expected" ]; then
            echo "Erreur : empreinte SHA-256 d'appimagetool incorrecte." >&2
            exit 1
        fi
    fi
fi

mkdir -p "$OUT_DIR" "$ROOT/.tools/appimagetool-tmp"
rm -f "$OUTPUT"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 TMPDIR="$ROOT/.tools/appimagetool-tmp" \
    "$APPIMAGETOOL" "$APPDIR" "$OUTPUT"

echo "== Résultat =="
ls -lh "$OUTPUT" "$PORTABLE_TAR"
sha256sum "$OUTPUT" "$PORTABLE_TAR"
