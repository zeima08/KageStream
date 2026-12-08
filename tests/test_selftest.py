import os
import tempfile
import unittest

from kagestream.main import parse_args
from kagestream.selftest import run_and_report, run_self_test


def _ok():
    return "détail"


def _boom():
    raise RuntimeError("cassé")


class RunSelfTestTests(unittest.TestCase):
    def test_all_checks_pass(self):
        ok, lines = run_self_test((("a", _ok), ("b", _ok)))
        self.assertTrue(ok)
        self.assertEqual(lines[-1], "SELF-TEST OK")
        self.assertEqual(lines[0], "OK a: détail")

    def test_failing_check_is_reported_and_others_still_run(self):
        ok, lines = run_self_test((("a", _boom), ("b", _ok)))
        self.assertFalse(ok)
        self.assertTrue(lines[0].startswith("FAIL a"))
        self.assertIn("RuntimeError: cassé", lines[0])
        self.assertEqual(lines[1], "OK b: détail")
        self.assertEqual(lines[-1], "SELF-TEST FAIL")

    def test_exit_code_and_report_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "rapport.txt")
            self.assertEqual(run_and_report(path, (("a", _ok),)), 0)
            with open(path, encoding="utf-8") as handle:
                self.assertIn("SELF-TEST OK", handle.read())
            self.assertEqual(run_and_report(path, (("a", _boom),)), 1)
            with open(path, encoding="utf-8") as handle:
                self.assertIn("SELF-TEST FAIL", handle.read())


class ParseArgsTests(unittest.TestCase):
    def test_defaults_launch_the_app(self):
        args = parse_args([])
        self.assertFalse(args.self_test)
        self.assertIsNone(args.self_test_report)

    def test_self_test_flags(self):
        args = parse_args(["--self-test", "--self-test-report", "r.txt"])
        self.assertTrue(args.self_test)
        self.assertEqual(args.self_test_report, "r.txt")


if __name__ == "__main__":
    unittest.main()
