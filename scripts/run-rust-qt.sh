#!/bin/sh
# Lance l'application Rust + Qt en développement.
# - utilise la chaîne Rust du PATH (cargo) ;
# - utilise Qt trouvé dans .tools/Qt, KAGESTREAM_QT_ROOT ou le PATH.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

BIN=""
for candidate in \
    "$ROOT/.tools/cargo-target/debug/kagestream-rs" \
    "$ROOT/.tools/cargo-target/release/kagestream-rs" \
    "$ROOT/target/debug/kagestream-rs" \
    "$ROOT/target/release/kagestream-rs"; do
    if [ -x "$candidate" ]; then
        BIN="$candidate"
        break
    fi
done

if [ -z "$BIN" ]; then
    if ! command -v cargo >/dev/null 2>&1; then
        echo "Rust introuvable : installe rustup/cargo puis relance ce script." >&2
        exit 1
    fi
    cargo build
    BIN="$ROOT/target/debug/kagestream-rs"
fi

if [ -z "${KAGESTREAM_QT_ROOT:-}" ] && [ -d "$ROOT/.tools/Qt/6.13.0/gcc_64" ]; then
    export KAGESTREAM_QT_ROOT="$ROOT/.tools/Qt/6.13.0/gcc_64"
fi

if [ -z "${KAGESTREAM_PLAYLIST_DIR:-}" ]; then
    export KAGESTREAM_PLAYLIST_DIR="$ROOT"
fi

exec "$BIN" "$@"
