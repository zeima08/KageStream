import sys
import types
import unittest
from unittest.mock import patch

import kagestream.main as kagestream_main


def fake_streamlink_cli(seen):
    def fake_main():
        seen.append(list(sys.argv))
        raise SystemExit(0)

    cli = types.ModuleType("streamlink_cli")
    cli_main = types.ModuleType("streamlink_cli.main")
    cli_main.main = fake_main
    cli.main = cli_main
    return {"streamlink_cli": cli, "streamlink_cli.main": cli_main}


class RunStreamlinkDispatchTests(unittest.TestCase):
    def test_forwards_arguments_to_streamlink_cli(self):
        seen = []
        with patch.dict(sys.modules, fake_streamlink_cli(seen)), \
                patch.object(sys, "argv", ["KageStream"]), \
                patch.object(kagestream_main, "parse_args") as parse_args:
            with self.assertRaises(SystemExit) as raised:
                kagestream_main.main(["--run-streamlink", "--version"])

        self.assertEqual(raised.exception.code, 0)
        self.assertEqual(seen, [["streamlink", "--version"]])
        # Les options de Streamlink ne passent pas par l'argparse de KageStream.
        parse_args.assert_not_called()

    def test_streamlink_options_are_kept_verbatim(self):
        seen = []
        args = ["--run-streamlink", "--can-handle-url", "https://www.twitch.tv/x", "--self-test"]
        with patch.dict(sys.modules, fake_streamlink_cli(seen)), \
                patch.object(sys, "argv", ["KageStream"]):
            with self.assertRaises(SystemExit):
                kagestream_main.main(args)
        self.assertEqual(seen, [["streamlink", *args[1:]]])

    def test_flag_only_counts_in_first_position(self):
        with patch.object(kagestream_main, "run_streamlink") as run_streamlink, \
                patch("kagestream.selftest.run_and_report", return_value=0):
            with self.assertRaises(SystemExit):
                kagestream_main.main(["--self-test"])
        run_streamlink.assert_not_called()

    def test_main_module_does_not_import_gtk(self):
        # --run-streamlink doit pouvoir démarrer sans charger GTK.
        self.assertFalse(hasattr(kagestream_main, "Gtk"))


if __name__ == "__main__":
    unittest.main()
