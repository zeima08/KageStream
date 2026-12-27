#!/usr/bin/env bash
# Construit KageStream.app (Rust + Qt) et son .dmg pour macOS arm64.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

VERSION="${KAGESTREAM_VERSION:-}"
if [ -z "$VERSION" ]; then
    VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n 1)"
fi
VERSION="${VERSION#v}"

QTROOT="${KAGESTREAM_QT_ROOT:-$ROOT_DIR/.tools/Qt/6.13.0/macos}"
DIST_DIR="${KAGESTREAM_DIST_DIR:-$ROOT_DIR/dist/rust-qt}"
BUILD_DIR="$ROOT_DIR/build/rust-qt-macos"
APP="$BUILD_DIR/KageStream.app"
OUTPUT="$DIST_DIR/KageStream-Rust-Qt-${VERSION}-macOS-arm64.dmg"

if [ "$(uname -s)" != "Darwin" ]; then
    echo "Erreur : ce script ne fonctionne que sous macOS." >&2
    exit 1
fi
if [ "$(uname -m)" != "arm64" ]; then
    echo "Erreur : le paquet Rust + Qt vise arm64, machine détectée : $(uname -m)." >&2
    exit 1
fi
if [ ! -x "$QTROOT/bin/qml" ]; then
    echo "Erreur : runtime Qt macOS introuvable ($QTROOT/bin/qml). Lance scripts/get-qt-macos.sh." >&2
    exit 1
fi
for tool in sips iconutil hdiutil ditto codesign shasum xattr; do
    command -v "$tool" >/dev/null 2>&1 || {
        echo "Erreur : $tool introuvable." >&2
        exit 1
    }
done

echo "== Build Rust release =="
cargo build --release
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}"
case "$TARGET_DIR" in
    /*) ;;
    *) TARGET_DIR="$ROOT_DIR/$TARGET_DIR" ;;
esac
BINARY="$TARGET_DIR/release/kagestream-rs"
if [ ! -x "$BINARY" ]; then
    echo "Erreur : binaire introuvable après build : $BINARY" >&2
    exit 1
fi

rm -rf "$BUILD_DIR"
mkdir -p "$BUILD_DIR" "$DIST_DIR"

echo "== Icône =="
ICON_SRC="$ROOT_DIR/assets/icons/kagestream.png"
ICONSET="$BUILD_DIR/KageStream.iconset"
mkdir -p "$ICONSET"
make_icon() {
    sips -z "$1" "$1" "$ICON_SRC" --out "$ICONSET/$2" >/dev/null
}
make_icon 16 icon_16x16.png
make_icon 32 icon_16x16@2x.png
make_icon 32 icon_32x32.png
make_icon 64 icon_32x32@2x.png
make_icon 128 icon_128x128.png
make_icon 256 icon_128x128@2x.png
make_icon 256 icon_256x256.png
iconutil -c icns "$ICONSET" -o "$BUILD_DIR/KageStream.icns"

echo "== Bundle KageStream.app =="
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
install -m 755 "$BINARY" "$APP/Contents/MacOS/KageStream"
cp "$BUILD_DIR/KageStream.icns" "$APP/Contents/Resources/KageStream.icns"

mkdir -p "$APP/Contents/Resources/qt"
ditto "$QTROOT/bin" "$APP/Contents/Resources/qt/bin"
ditto "$QTROOT/lib" "$APP/Contents/Resources/qt/lib"
ditto "$QTROOT/plugins" "$APP/Contents/Resources/qt/plugins"
ditto "$QTROOT/qml" "$APP/Contents/Resources/qt/qml"

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>fr</string>
    <key>CFBundleDisplayName</key>
    <string>KageStream</string>
    <key>CFBundleExecutable</key>
    <string>KageStream</string>
    <key>CFBundleIconFile</key>
    <string>KageStream</string>
    <key>CFBundleIdentifier</key>
    <string>io.github.zeima08.kagestream.rust-qt</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>KageStream</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleVersion</key>
    <string>${VERSION}</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.video</string>
    <key>LSMinimumSystemVersion</key>
    <string>14.4</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSLocalNetworkUsageDescription</key>
    <string>KageStream se connecte à une source du réseau local (par exemple une box IPTV) lorsque tu lui donnes son adresse.</string>
</dict>
</plist>
EOF

echo "== Signature ad hoc =="
xattr -cr "$APP"
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"

echo "== Auto-test =="
"$APP/Contents/MacOS/KageStream" --self-test

echo "== Lancement QML =="
SMOKE_LOG="$BUILD_DIR/smoke.log"
unset QT_QPA_PLATFORM
"$APP/Contents/MacOS/KageStream" > "$SMOKE_LOG" 2>&1 &
PID=$!
sleep 12
if ! kill -0 "$PID" 2>/dev/null; then
    cat "$SMOKE_LOG"
    echo "Erreur : l'application Rust + Qt s'est arrêtée avant 12 s." >&2
    exit 1
fi
kill "$PID" 2>/dev/null || true
wait "$PID" 2>/dev/null || true
pkill -f "Contents/Resources/qt/bin/qml" 2>/dev/null || true
if grep -Eq 'TypeError|ReferenceError|Le runtime QML a quitté' "$SMOKE_LOG"; then
    cat "$SMOKE_LOG"
    echo "Erreur : le runtime QML a signalé une erreur." >&2
    exit 1
fi

echo "== DMG =="
STAGE="$BUILD_DIR/dmg"
rm -rf "$STAGE"
mkdir -p "$STAGE"
ditto "$APP" "$STAGE/KageStream.app"
ln -s /Applications "$STAGE/Applications"

rm -f "$OUTPUT"
for attempt in 1 2 3; do
    if hdiutil create -volname "KageStream Rust + Qt" -srcfolder "$STAGE" \
        -fs HFS+ -format UDZO -ov "$OUTPUT"; then
        break
    fi
    if [ "$attempt" = 3 ]; then
        echo "Erreur : hdiutil create a échoué 3 fois." >&2
        exit 1
    fi
    echo "hdiutil create a échoué, nouvelle tentative ($attempt/3)..." >&2
    sleep 5
done

ls -lh "$OUTPUT"
shasum -a 256 "$OUTPUT"
echo "== Terminé : $OUTPUT =="
