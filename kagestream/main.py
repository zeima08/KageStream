import argparse
import sys

import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk

from kagestream.app import KageStreamWindow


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


def main(argv=None):
    args = parse_args(argv)
    if args.self_test:
        from kagestream.selftest import run_and_report

        sys.exit(run_and_report(args.self_test_report))

    win = KageStreamWindow()
    # L'arrêt des sous-processus à la fermeture est géré par KageStreamWindow
    # (signal "destroy" -> shutdown puis Gtk.main_quit).
    win.show_all()
    Gtk.main()


if __name__ == "__main__":
    main()
