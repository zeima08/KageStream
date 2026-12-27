#!/bin/sh
# Télécharge et extrait le runtime Qt 6.13.0 macOS arm64 utilisé pour
# construire le paquet Rust + Qt. Les archives sont vérifiées avec les sommes
# SHA-1 publiées par download.qt.io.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
QT_OUT="${KAGESTREAM_QT_ROOT:-$ROOT/.tools/Qt/6.13.0/macos}"
QT_ARCHIVES="${KAGESTREAM_QT_ARCHIVE_DIR:-$ROOT/.tools/qt-archives-macos}"
QT_BUILD="6.13.0-0-202612150921"
QT_TAG="MacOS-MacOS_26-Clang-MacOS-MacOS_26-ARM64"
QT_BASE="https://download.qt.io/online/qtsdkrepository/mac_x64/desktop/qt6_6130/qt6_6130/qt.qt6.6130.clang_64"
QT_ADDONS="https://download.qt.io/online/qtsdkrepository/mac_x64/desktop/qt6_6130/qt6_6130/qt.qt6.6130.addons.qtmultimedia.clang_64"

mkdir -p "$QT_OUT" "$QT_ARCHIVES"

sha1_of() {
    if command -v shasum >/dev/null 2>&1; then
        shasum -a 1 "$1" | awk '{print $1}'
    elif command -v sha1sum >/dev/null 2>&1; then
        sha1sum "$1" | awk '{print $1}'
    else
        echo "Erreur : ni shasum ni sha1sum n'est disponible." >&2
        exit 1
    fi
}

fetch_archive() {
    url="$1"
    archive="$QT_ARCHIVES/$2"
    if [ ! -s "$archive" ]; then
        echo "Téléchargement de $(basename "$archive")…"
        curl -fsSL --retry 3 "$url" -o "$archive.part"
        mv "$archive.part" "$archive"
    fi
    checksum=$(curl -fsSL --retry 3 "$url.sha1")
    expected=$(printf '%s\n' "$checksum" | awk 'NR == 1 { print $1 }')
    actual=$(sha1_of "$archive")
    if [ -z "$expected" ] || [ "$actual" != "$expected" ]; then
        rm -f "$archive"
        echo "Erreur : somme SHA-1 incorrecte pour $(basename "$archive")." >&2
        exit 1
    fi
    echo "SHA-1 OK : $(basename "$archive")"
}

extract_archive() {
    archive="$QT_ARCHIVES/$1"
    if command -v bsdtar >/dev/null 2>&1; then
        bsdtar -xf "$archive" -C "$QT_OUT"
    elif command -v 7z >/dev/null 2>&1; then
        7z x -y -o"$QT_OUT" "$archive" >/dev/null
    elif command -v 7zz >/dev/null 2>&1; then
        7zz x -y -o"$QT_OUT" "$archive" >/dev/null
    elif command -v python3 >/dev/null 2>&1 \
        && python3 -c 'import py7zr' >/dev/null 2>&1; then
        python3 - "$archive" "$QT_OUT" <<'PY'
import sys
import py7zr

with py7zr.SevenZipFile(sys.argv[1]) as archive:
    archive.extractall(path=sys.argv[2])
PY
    else
        echo "Erreur : installe bsdtar (libarchive) ou 7z pour extraire les archives Qt." >&2
        exit 1
    fi
    echo "Extrait : $(basename "$archive")"
}

for name in \
    "${QT_BUILD}qtbase-${QT_TAG}.7z" \
    "${QT_BUILD}qtdeclarative-${QT_TAG}.7z" \
    "${QT_BUILD}qtsvg-${QT_TAG}.7z"; do
    fetch_archive "$QT_BASE/$name" "$name"
done

QT_MULTIMEDIA="${QT_BUILD}qtmultimedia-${QT_TAG}.7z"
fetch_archive "$QT_ADDONS/$QT_MULTIMEDIA" "$QT_MULTIMEDIA"

for name in \
    "${QT_BUILD}qtbase-${QT_TAG}.7z" \
    "${QT_BUILD}qtdeclarative-${QT_TAG}.7z" \
    "${QT_BUILD}qtsvg-${QT_TAG}.7z" \
    "$QT_MULTIMEDIA"; do
    extract_archive "$name"
done

if [ ! -x "$QT_OUT/bin/qml" ]; then
    echo "Erreur : Qt extrait mais $QT_OUT/bin/qml est introuvable." >&2
    exit 1
fi
echo "Runtime Qt macOS prêt : $QT_OUT"
