#!/usr/bin/env bash
# Construit KageStream.app (PyInstaller) puis dist/KageStream-macOS-arm64.dmg.
#
# Prérequis (Homebrew) : gtk+3 pygobject3 gobject-introspection
# adwaita-icon-theme. Plateforme visée : macOS 15+, Apple Silicon (arm64).
#
# Usage : scripts/build-macos.sh [NOM_DU_DMG]
# Variables facultatives :
#   KAGESTREAM_VERSION   version de l'app (défaut : dernière version du CHANGELOG)
#   DMG_NAME             nom du .dmg (défaut : KageStream-macOS-arm64.dmg) ;
#                        un release peut passer KageStream-v0.10.0-macOS-arm64.dmg
#   PYINSTALLER_VERSION  version de PyInstaller (défaut : 6.22.3, la version
#                        validée par le spike CI)
#   STREAMLINK_VERSION   version de Streamlink embarquée (défaut : 8.6.3)
#   PYTHON               interpréteur (défaut : python3, celui de Homebrew)
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

PYTHON="${PYTHON:-python3}"
PYINSTALLER_VERSION="${PYINSTALLER_VERSION:-6.22.3}"
STREAMLINK_VERSION="${STREAMLINK_VERSION:-8.6.3}"
DMG_NAME="${1:-${DMG_NAME:-KageStream-macOS-arm64.dmg}}"
VENV_DIR="$ROOT_DIR/.venv-macos"
BUILD_DIR="$ROOT_DIR/build/macos"
DIST_DIR="$ROOT_DIR/dist"
ICON_SRC="$ROOT_DIR/assets/icons/kagestream.png"
SPEC_FILE="$ROOT_DIR/kagestream-macos.spec"

echo "== KageStream macOS build =="

if [ "$(uname -s)" != "Darwin" ]; then
    echo "Erreur : ce script ne fonctionne que sous macOS." >&2
    exit 1
fi
if [ "$(uname -m)" != "arm64" ]; then
    echo "Erreur : le build vise arm64 (Apple Silicon), machine détectée : $(uname -m)." >&2
    exit 1
fi
for tool in sips iconutil hdiutil ditto codesign; do
    command -v "$tool" >/dev/null 2>&1 || { echo "Erreur : $tool introuvable." >&2; exit 1; }
done

if [ -z "${KAGESTREAM_VERSION:-}" ]; then
    KAGESTREAM_VERSION="$(awk '/^## \[[0-9]+\.[0-9]+\.[0-9]+\]/ { gsub(/^## \[|\].*$/, ""); print; exit }' CHANGELOG.md)"
fi
if [ -z "$KAGESTREAM_VERSION" ]; then
    echo "Erreur : version introuvable (CHANGELOG.md ou KAGESTREAM_VERSION)." >&2
    exit 1
fi
export KAGESTREAM_VERSION
echo "Version : $KAGESTREAM_VERSION"
echo "DMG     : $DIST_DIR/$DMG_NAME"

rm -rf "$BUILD_DIR"
mkdir -p "$BUILD_DIR" "$DIST_DIR"

# --- Icône .icns, générée à partir du PNG (rien de binaire dans le dépôt) ---
# Le PNG source fait 256 x 256 : on n'agrandit pas au-delà (pas de 512/1024),
# macOS réduit ou agrandit lui-même si besoin.
echo "== Icône =="
ICONSET="$BUILD_DIR/KageStream.iconset"
mkdir -p "$ICONSET"
make_icon() { # taille_en_pixels nom_de_fichier
    sips -z "$1" "$1" "$ICON_SRC" --out "$ICONSET/$2" >/dev/null
}
make_icon 16  icon_16x16.png
make_icon 32  icon_16x16@2x.png
make_icon 32  icon_32x32.png
make_icon 64  icon_32x32@2x.png
make_icon 128 icon_128x128.png
make_icon 256 icon_128x128@2x.png
make_icon 256 icon_256x256.png
iconutil -c icns "$ICONSET" -o "$BUILD_DIR/KageStream.icns"
export KAGESTREAM_ICNS="$BUILD_DIR/KageStream.icns"

# --- Environnement Python ---
# --system-site-packages : PyGObject et GTK viennent de Homebrew (aucun paquet
# PyPI officiel).
echo "== Environnement Python =="
"$PYTHON" -m venv --system-site-packages "$VENV_DIR"
# Streamlink est embarqué dans le .app (KageStream --run-streamlink) : il n'a
# ni AppImage ni build portable pour macOS. Version figée, comme PyInstaller.
"$VENV_DIR/bin/python" -m pip install --quiet \
    "pyinstaller==$PYINSTALLER_VERSION" "streamlink==$STREAMLINK_VERSION"
"$VENV_DIR/bin/python" -c "import gi; print('PyGObject :', gi.__file__)"
"$VENV_DIR/bin/python" -m streamlink --version
"$VENV_DIR/bin/python" -m PyInstaller --version

# --- .app ---
echo "== PyInstaller =="
"$VENV_DIR/bin/python" -m PyInstaller --clean --noconfirm \
    --distpath "$BUILD_DIR/dist" --workpath "$BUILD_DIR/work" "$SPEC_FILE"

APP="$BUILD_DIR/dist/KageStream.app"
if [ ! -x "$APP/Contents/MacOS/KageStream" ]; then
    echo "Erreur : $APP/Contents/MacOS/KageStream n'a pas été produit." >&2
    exit 1
fi
echo "== Signature =="
codesign --verify --deep --strict --verbose=2 "$APP"

# --- .dmg ---
# Dossier source : l'app + un raccourci vers /Applications (glisser-déposer).
# ditto conserve les liens symboliques du bundle (cp -R aussi, mais ditto est
# l'outil d'Apple pour les .app).
echo "== DMG =="
STAGE="$BUILD_DIR/dmg"
rm -rf "$STAGE"
mkdir -p "$STAGE"
ditto "$APP" "$STAGE/KageStream.app"
ln -s /Applications "$STAGE/Applications"

OUT="$DIST_DIR/$DMG_NAME"
rm -f "$OUT"
# hdiutil échoue parfois avec « Ressource occupée » juste après la copie.
for attempt in 1 2 3; do
    if hdiutil create -volname "KageStream" -srcfolder "$STAGE" \
        -fs HFS+ -format UDZO -ov "$OUT"; then
        break
    fi
    if [ "$attempt" = 3 ]; then
        echo "Erreur : hdiutil create a échoué 3 fois." >&2
        exit 1
    fi
    echo "hdiutil create a échoué, nouvelle tentative ($attempt/3)..." >&2
    sleep 5
done

ls -lh "$OUT"
shasum -a 256 "$OUT"
echo "== Terminé : $OUT =="
