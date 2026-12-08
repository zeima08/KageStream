"""Auto-test de démarrage : ``KageStream --self-test``.

Prouve qu'un exécutable (PyInstaller notamment) démarre vraiment : GTK 3 est
chargeable, les ressources sont embarquées, et la vraie fenêtre se construit,
s'affiche et se ferme dans la boucle principale. Sans clic dans l'interface.
"""

import traceback


def _check_gtk():
    import gi
    gi.require_version("Gtk", "3.0")
    gi.require_version("Gdk", "3.0")
    from gi.repository import Gtk

    ok, _argv = Gtk.init_check()
    if not ok:
        raise RuntimeError("Gtk.init_check() a échoué (aucun affichage ?)")
    return f"GTK {Gtk.get_major_version()}.{Gtk.get_minor_version()}.{Gtk.get_micro_version()}"


def _check_resources():
    import os

    from gi.repository import GdkPixbuf

    from kagestream.constants import ICON_PATH

    if not os.path.isfile(ICON_PATH):
        raise FileNotFoundError(f"icône non embarquée : {ICON_PATH}")
    GdkPixbuf.Pixbuf.new_from_file(ICON_PATH)
    return "icône PNG chargée (loader gdk-pixbuf)"


def _check_timezone():
    from zoneinfo import ZoneInfo

    ZoneInfo("Asia/Tokyo")
    return "base de fuseaux horaires disponible"


def _check_window():
    from gi.repository import GLib, Gtk

    from kagestream.app import KageStreamWindow

    state = {"closed": False}
    win = KageStreamWindow()
    win.connect("destroy", lambda _w: state.__setitem__("closed", True))
    win.show_all()
    GLib.idle_add(win.destroy)
    # Garde-fou : une boucle principale qui ne rend jamais la main ne doit pas
    # figer l'appelant.
    watchdog = GLib.timeout_add_seconds(30, Gtk.main_quit)
    Gtk.main()
    GLib.source_remove(watchdog)
    if not state["closed"]:
        raise RuntimeError("la fenêtre ne s'est pas fermée dans la boucle GTK")
    return "fenêtre principale construite, affichée puis fermée"


CHECKS = (
    ("gtk", _check_gtk),
    ("ressources", _check_resources),
    ("fuseaux horaires", _check_timezone),
    ("fenêtre", _check_window),
)


def run_self_test(checks=CHECKS):
    """Exécute les vérifications. Retourne ``(ok, lignes_de_rapport)``."""
    lines = []
    ok = True
    for name, check in checks:
        try:
            detail = check()
        except Exception:
            ok = False
            lines.append(f"FAIL {name}\n{traceback.format_exc()}")
        else:
            lines.append(f"OK {name}: {detail}")
    lines.append("SELF-TEST OK" if ok else "SELF-TEST FAIL")
    return ok, lines


def run_and_report(report_path=None, checks=CHECKS):
    """Lance l'auto-test, écrit le rapport (stdout et/ou fichier), retourne le
    code de sortie. Un exécutable « fenêtré » n'a pas de stdout : le fichier
    est alors le seul moyen de lire le résultat."""
    ok, lines = run_self_test(checks)
    text = "\n".join(lines) + "\n"
    if report_path:
        with open(report_path, "w", encoding="utf-8") as handle:
            handle.write(text)
    try:
        print(text, end="", flush=True)
    except (AttributeError, OSError):
        pass
    return 0 if ok else 1
