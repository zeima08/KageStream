import argparse
import sys

from kagestream.constants import RUN_STREAMLINK_FLAG


def parse_args(argv=None):
    parser = argparse.ArgumentParser(prog="KageStream")
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="vérifie que l'application démarre (GTK, ressources, fenêtre), "
             "puis quitte avec le code 0 (succès) ou 1 (échec)",
    )
    parser.add_argument(
        "--self-test-report",
        metavar="FICHIER",
        help="écrit aussi le rapport de --self-test dans ce fichier "
             "(utile pour un exécutable sans console)",
    )
    return parser.parse_args(argv)


def run_streamlink(streamlink_args):
    """Exécute la ligne de commande de Streamlink embarquée (build macOS).

    Le .app macOS embarque Streamlink comme bibliothèque Python : KageStream
    lance « KageStream --run-streamlink … » là où les autres plateformes
    lancent un exécutable streamlink. streamlink_cli.main.main est le point
    d'entrée console_scripts de Streamlink ; il lit sys.argv et termine
    toujours par SystemExit."""
    from streamlink_cli.main import main as streamlink_main

    sys.argv = ["streamlink", *streamlink_args]
    streamlink_main()


def main(argv=None):
    argv = sys.argv[1:] if argv is None else list(argv)
    # Avant argparse et avant GTK : les options de Streamlink ne sont pas
    # celles de KageStream, et une commande Streamlink n'ouvre aucune fenêtre.
    if argv[:1] == [RUN_STREAMLINK_FLAG]:
        run_streamlink(argv[1:])
        return

    args = parse_args(argv)
    if args.self_test:
        from kagestream.selftest import run_and_report

        sys.exit(run_and_report(args.self_test_report))

    import gi
    gi.require_version("Gtk", "3.0")
    from gi.repository import Gtk

    from kagestream.app import KageStreamWindow

    win = KageStreamWindow()
    # L'arrêt des sous-processus à la fermeture est géré par KageStreamWindow
    # (signal "destroy" -> shutdown puis Gtk.main_quit).
    win.show_all()
    Gtk.main()


if __name__ == "__main__":
    main()
