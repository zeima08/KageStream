"""Spike macOS : que peut faire GTK 3 sur un runner GitHub ? (jetable)

Affiche des lignes « SPIKE cle = valeur » faciles à lire dans les logs. Ne
fait jamais échouer le job : c'est de l'information, pas un test.
"""

import sys
import traceback


def report(key, value):
    print(f"SPIKE {key} = {value}", flush=True)


def main():
    try:
        import gi
        gi.require_version("Gtk", "3.0")
        gi.require_version("Gdk", "3.0")
        from gi.repository import Gdk, GLib, Gtk
    except Exception:
        report("import_gtk", "ECHEC")
        traceback.print_exc()
        return

    report("python", sys.version.split()[0])
    report("gtk_version", f"{Gtk.get_major_version()}.{Gtk.get_minor_version()}.{Gtk.get_micro_version()}")

    try:
        ok, _argv = Gtk.init_check()
        report("Gtk.init_check", ok)
    except Exception:
        report("Gtk.init_check", "EXCEPTION")
        traceback.print_exc()
        return

    display = Gdk.Display.get_default()
    report("Gdk.Display.get_default", display)
    if display is None:
        report("window_shown", "non (pas de display)")
        return
    report("display_type", type(display).__name__)
    try:
        report("display_name", display.get_name())
        report("monitors", display.get_n_monitors())
    except Exception as exc:
        report("display_info_error", exc)

    state = {"shown": False, "destroyed": False}
    try:
        win = Gtk.Window(title="Spike")
        win.set_default_size(400, 200)
        win.add(Gtk.Label(label="spike macOS"))
        win.connect("destroy", lambda _w: state.__setitem__("destroyed", True))
        win.show_all()

        def check_visible():
            gdk_window = win.get_window()
            state["shown"] = bool(win.get_visible() and gdk_window is not None
                                  and gdk_window.is_visible())
            win.destroy()
            Gtk.main_quit()
            return False

        GLib.timeout_add(1500, check_visible)
        GLib.timeout_add_seconds(20, Gtk.main_quit)
        Gtk.main()
    except Exception:
        report("window_error", "EXCEPTION")
        traceback.print_exc()
    report("window_shown", state["shown"])
    report("window_destroyed", state["destroyed"])


if __name__ == "__main__":
    main()
