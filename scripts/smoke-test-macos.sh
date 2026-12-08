#!/usr/bin/env bash
# Test de fumée du .dmg : monte l'image, vérifie la signature et le contenu,
# lance --self-test, puis un démarrage normal qui doit rester en vie 15 s.
#
# Usage : scripts/smoke-test-macos.sh dist/KageStream-macOS-arm64.dmg
# Les captures d'écran et le journal vont dans $SMOKE_OUT (défaut :
# $RUNNER_TEMP/kagestream-smoke ou /tmp/kagestream-smoke).
# Toute anomalie fait échouer le script, sauf les captures d'écran.
set -euo pipefail

DMG="${1:?usage: smoke-test-macos.sh chemin/vers/KageStream.dmg}"
OUT="${SMOKE_OUT:-${RUNNER_TEMP:-/tmp}/kagestream-smoke}"
MAX_MINOS="15.0"
mkdir -p "$OUT"

MOUNT="$(mktemp -d /tmp/kagestream-dmg.XXXXXX)"
APP_PID=""

cleanup() {
    set +e
    if [ -n "$APP_PID" ] && kill -0 "$APP_PID" 2>/dev/null; then
        kill "$APP_PID" 2>/dev/null
        sleep 2
        kill -9 "$APP_PID" 2>/dev/null
    fi
    if [ -d "$MOUNT/KageStream.app" ]; then
        for attempt in 1 2 3; do
            hdiutil detach "$MOUNT" -quiet && break
            sleep 2
        done
        hdiutil detach "$MOUNT" -force -quiet 2>/dev/null
    fi
    rmdir "$MOUNT" 2>/dev/null
}
trap cleanup EXIT

fail() { echo "::error::$*"; exit 1; }

screenshot() { # fichier
    # Seule étape tolérante : une capture manquée ne doit pas bloquer le test.
    screencapture -x "$OUT/$1" || echo "::warning::capture d'écran $1 impossible"
}

echo "== Montage de $DMG =="
hdiutil attach -nobrowse -readonly -mountpoint "$MOUNT" "$DMG"
APP="$MOUNT/KageStream.app"
EXE="$APP/Contents/MacOS/KageStream"
PLIST="$APP/Contents/Info.plist"

echo "== Contenu de l'image =="
ls -la "$MOUNT"
[ -d "$APP" ] || fail "KageStream.app absent du .dmg"
[ -x "$EXE" ] || fail "exécutable absent : $EXE"
[ "$(readlink "$MOUNT/Applications")" = "/Applications" ] \
    || fail "le raccourci Applications est absent ou incorrect"

echo "== Info.plist =="
plutil -lint "$PLIST"
for key in CFBundleIdentifier CFBundleShortVersionString LSMinimumSystemVersion; do
    value="$(plutil -extract "$key" raw -o - "$PLIST")" || fail "clé $key absente de Info.plist"
    echo "$key = $value"
done
[ "$(plutil -extract LSMinimumSystemVersion raw -o - "$PLIST")" = "$MAX_MINOS" ] \
    || fail "LSMinimumSystemVersion différent de $MAX_MINOS"

echo "== Architecture et versions minimales de macOS =="
lipo -archs "$EXE"
[ "$(lipo -archs "$EXE")" = "arm64" ] || fail "l'exécutable n'est pas arm64 seul"
PYTHON_LIBS=("$APP"/Contents/Frameworks/Python.framework/Versions/*/Python)
for lib in "$APP/Contents/Frameworks/libgtk-3.0.dylib" \
           "$APP/Contents/Frameworks/libglib-2.0.0.dylib" \
           "${PYTHON_LIBS[0]}"; do
    [ -e "$lib" ] || fail "bibliothèque attendue absente : $lib"
    minos="$(vtool -show-build "$lib" | awk '$1 == "minos" { print $2 }')"
    echo "$(basename "$lib") : minos $minos"
    [ -n "$minos" ] || fail "minos illisible pour $lib"
    highest="$(printf '%s\n%s\n' "$minos" "$MAX_MINOS" | sort -V | tail -n 1)"
    [ "$highest" = "$MAX_MINOS" ] || fail "$lib exige macOS $minos (> $MAX_MINOS)"
done

echo "== Signature =="
codesign --verify --deep --strict --verbose=2 "$APP"

echo "== Streamlink embarqué (--run-streamlink) =="
streamlink_version="$(gtimeout 120 "$EXE" --run-streamlink --version)" \
    || fail "« KageStream --run-streamlink --version » a échoué"
echo "$streamlink_version"
case "$streamlink_version" in
    streamlink\ *) ;;
    *) fail "réponse inattendue de Streamlink : $streamlink_version" ;;
esac
# Vérifie aussi que les plugins sont chargés depuis le bundle (sans réseau).
gtimeout 120 "$EXE" --run-streamlink --can-handle-url "https://www.twitch.tv/kagestream" \
    || fail "le plugin Twitch du Streamlink embarqué ne reconnaît pas une URL Twitch"
echo "Plugin Twitch : URL reconnue"

echo "== Auto-test (--self-test) =="
selftest_ok=0
for attempt in 1 2; do
    rm -f "$OUT/selftest.txt"
    set +e
    gtimeout 180 "$EXE" --self-test --self-test-report "$OUT/selftest.txt"
    code=$?
    set -e
    echo "Tentative $attempt : code de sortie $code"
    echo "---- rapport ----"
    cat "$OUT/selftest.txt" 2>/dev/null || echo "(aucun rapport écrit)"
    if [ "$code" -eq 0 ]; then
        selftest_ok=1
        break
    fi
done
[ "$selftest_ok" -eq 1 ] || fail "l'auto-test a échoué (code $code)"
# Rien ne tourne ici : si une boîte de dialogue système est visible sur cette
# capture, c'est l'auto-test seul qui l'a provoquée.
screenshot "after-selftest.png"

echo "== Démarrage normal (15 s) =="
"$EXE" > "$OUT/app.log" 2>&1 &
APP_PID=$!
sleep 15
if ! kill -0 "$APP_PID" 2>/dev/null; then
    echo "---- journal ----"
    cat "$OUT/app.log" || true
    fail "KageStream s'est arrêté avant 15 s"
fi
echo "KageStream est toujours en vie après 15 s (pid $APP_PID)"
screenshot "after-launch.png"

kill "$APP_PID"
for _ in 1 2 3 4 5 6 7 8 9 10; do
    kill -0 "$APP_PID" 2>/dev/null || break
    sleep 1
done
if kill -0 "$APP_PID" 2>/dev/null; then
    kill -9 "$APP_PID"
fi
wait "$APP_PID" 2>/dev/null || true
APP_PID=""
echo "---- journal de l'app ----"
tail -n 40 "$OUT/app.log" || true
echo "== Test de fumée réussi =="
