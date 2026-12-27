#!/bin/sh
# Télécharge et extrait le runtime Qt 6.13.0 utilisé pour construire
# l'AppImage Linux de la version Rust + Qt. Les archives sont vérifiées avec
# les sommes SHA-1 publiées par download.qt.io.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
QT_VERSION="6.13.0"
QT_BUILD="6.13.0-0-202612141029"
QT_OUT="${KAGESTREAM_QT_ROOT:-$ROOT/.tools/Qt/$QT_VERSION/gcc_64}"
QT_ARCHIVES="${KAGESTREAM_QT_ARCHIVE_DIR:-$ROOT/.tools/qt-archives}"
QT_BASE="https://download.qt.io/online/qtsdkrepository/linux_x64/desktop/qt6_6130/qt6_6130/qt.qt6.6130.linux_gcc_64"
QT_ADDONS="https://download.qt.io/online/qtsdkrepository/linux_x64/desktop/qt6_6130/qt6_6130/qt.qt6.6130.addons.qtmultimedia.linux_gcc_64"

mkdir -p "$QT_OUT" "$QT_ARCHIVES"

sha1_of() {
    if command -v sha1sum >/dev/null 2>&1; then
        sha1sum "$1" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 1 "$1" | awk '{print $1}'
    else
        echo "Erreur : ni sha1sum ni shasum n'est disponible." >&2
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
        echo "Erreur : installe bsdtar (libarchive-tools) ou 7z (p7zip-full) pour extraire les archives Qt." >&2
        exit 1
    fi
    echo "Extrait : $(basename "$archive")"
}

for name in \
    "${QT_BUILD}qtbase-Linux-RHEL_9_6-GCC-Linux-RHEL_9_6-X86_64.7z" \
    "${QT_BUILD}qtdeclarative-Linux-RHEL_9_6-GCC-Linux-RHEL_9_6-X86_64.7z" \
    "${QT_BUILD}qtsvg-Linux-RHEL_9_6-GCC-Linux-RHEL_9_6-X86_64.7z" \
    "${QT_BUILD}qttools-Linux-RHEL_9_6-GCC-Linux-RHEL_9_6-X86_64.7z" \
    "${QT_BUILD}qtwayland-Linux-RHEL_9_6-GCC-Linux-RHEL_9_6-X86_64.7z" \
    "${QT_BUILD}icu-linux-Rhel8.6-x86_64.7z"; do
    fetch_archive "$QT_BASE/$name" "$name"
done

QT_MULTIMEDIA="${QT_BUILD}qtmultimedia-Linux-RHEL_9_6-GCC-Linux-RHEL_9_6-X86_64.7z"
fetch_archive "$QT_ADDONS/$QT_MULTIMEDIA" "$QT_MULTIMEDIA"

for name in \
    "${QT_BUILD}qtbase-Linux-RHEL_9_6-GCC-Linux-RHEL_9_6-X86_64.7z" \
    "${QT_BUILD}qtdeclarative-Linux-RHEL_9_6-GCC-Linux-RHEL_9_6-X86_64.7z" \
    "${QT_BUILD}qtsvg-Linux-RHEL_9_6-GCC-Linux-RHEL_9_6-X86_64.7z" \
    "${QT_BUILD}qttools-Linux-RHEL_9_6-GCC-Linux-RHEL_9_6-X86_64.7z" \
    "${QT_BUILD}qtwayland-Linux-RHEL_9_6-GCC-Linux-RHEL_9_6-X86_64.7z" \
    "${QT_BUILD}icu-linux-Rhel8.6-x86_64.7z" \
    "$QT_MULTIMEDIA"; do
    extract_archive "$name"
done

if [ ! -x "$QT_OUT/bin/qml" ]; then
    echo "Erreur : Qt extrait mais $QT_OUT/bin/qml est introuvable." >&2
    exit 1
fi
echo "Runtime Qt prêt : $QT_OUT"
