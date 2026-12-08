import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import urllib.request

from kagestream.constants import APP_NAME, RUN_STREAMLINK_FLAG
from kagestream.utils.paths import app_dir, is_frozen, user_bin_dir

# Une app lancée depuis le Finder hérite d'un PATH minimal
# (/usr/bin:/bin:/usr/sbin:/sbin) : les outils Homebrew n'y figurent pas.
# /opt/homebrew/bin : Apple Silicon ; /usr/local/bin : Homebrew Intel et
# installations manuelles.
MACOS_EXTRA_TOOL_DIRS = ("/opt/homebrew/bin", "/usr/local/bin")


def embedded_streamlink_launcher():
    """Lanceur du Streamlink embarqué dans le .app macOS, ou None ailleurs.

    Les appelants exécutent [chemin_streamlink, arguments…] : un petit script
    dans le dossier d'outils de l'utilisateur relaie donc vers
    « KageStream --run-streamlink ». Il est réécrit dès que l'app a changé de
    place (son chemin est inscrit dedans) ; rien n'est ajouté dans le bundle,
    dont la signature resterait sinon à refaire."""
    if sys.platform != "darwin" or not is_frozen():
        return None

    launcher_path = os.path.join(user_bin_dir(), "streamlink")
    content = (
        "#!/bin/sh\n"
        "# Créé par KageStream : Streamlink embarqué dans l'application.\n"
        f"exec {shlex.quote(sys.executable)} {RUN_STREAMLINK_FLAG} \"$@\"\n"
    )

    try:
        with open(launcher_path, encoding="utf-8") as handle:
            if handle.read() == content:
                return launcher_path
    except (OSError, ValueError):
        pass

    temporary_path = launcher_path + ".download"
    try:
        os.makedirs(os.path.dirname(launcher_path), exist_ok=True)
        with open(temporary_path, "w", encoding="utf-8") as handle:
            handle.write(content)
        os.chmod(temporary_path, 0o755)
        os.replace(temporary_path, launcher_path)
    except OSError:
        return None

    return launcher_path


def find_tool(name):
    if name == "streamlink":
        launcher = embedded_streamlink_launcher()
        if launcher:
            return launcher

    for path in [
        os.path.join(user_bin_dir(), name),
        os.path.join(user_bin_dir(), name + ".exe"),
        os.path.join(app_dir(), "bin", name),
        os.path.join(app_dir(), "bin", name + ".exe"),
    ]:
        if os.path.exists(path):
            return path

    path = shutil.which(name)
    if path or sys.platform != "darwin":
        return path

    for directory in MACOS_EXTRA_TOOL_DIRS:
        candidate = os.path.join(directory, name)
        if os.path.isfile(candidate) and os.access(candidate, os.X_OK):
            return candidate

    return None


def find_javascript_runtime():
    candidates = [
        ("deno", ["deno"]),
        ("node", ["node", "nodejs"]),
        ("quickjs", ["qjs", "quickjs"]),
        ("bun", ["bun"]),
    ]

    for runtime_name, binaries in candidates:
        for binary in binaries:
            path = find_tool(binary)
            if path:
                return runtime_name, path

    return None, None


def get_tool_version(path, args):
    if not path:
        return "Non détecté"

    try:
        result = subprocess.run(
            [path] + args,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            timeout=5
        )
        return result.stdout.splitlines()[0].strip() if result.stdout.splitlines() else "Détecté"
    except Exception:
        return "Détecté"


def extract_version_number(text):
    match = re.search(r"(\d+(?:\.\d+)+)", text or "")
    return match.group(1) if match else ""


def version_tuple(version):
    parts = re.findall(r"\d+", version or "")
    return tuple(int(p) for p in parts[:4]) if parts else tuple()


def is_newer_version(latest, current):
    latest_tuple = version_tuple(latest)
    current_tuple = version_tuple(current)

    if not latest_tuple or not current_tuple:
        return False

    return latest_tuple > current_tuple


def fetch_json(url, timeout=12):
    request = urllib.request.Request(
        url,
        headers={
            "User-Agent": f"{APP_NAME} Update Checker"
        }
    )

    with urllib.request.urlopen(request, timeout=timeout) as response:
        return json.loads(response.read().decode("utf-8"))


def get_latest_streamlink_version():
    data = fetch_json("https://pypi.org/pypi/streamlink/json")
    return data.get("info", {}).get("version", "")


def get_latest_ytdlp_version():
    data = fetch_json("https://pypi.org/pypi/yt-dlp/json")
    return data.get("info", {}).get("version", "")


def get_latest_gui_version():
    """
    Fonction prête pour plus tard.
    Si tu publies KageStream sur GitHub, remplace l'URL par :
    https://api.github.com/repos/TON_COMPTE/KageStream/releases/latest
    """
    return ""


def get_streamlink_installed_version(streamlink_path):
    if not streamlink_path:
        return ""

    output = get_tool_version(streamlink_path, ["--version"])
    return extract_version_number(output)


def get_ffmpeg_installed_version(ffmpeg_path):
    if not ffmpeg_path:
        return ""

    output = get_tool_version(ffmpeg_path, ["-version"])
    return extract_version_number(output)


def get_ytdlp_installed_version(ytdlp_path):
    if not ytdlp_path:
        return ""

    output = get_tool_version(ytdlp_path, ["--version"])
    return extract_version_number(output)
