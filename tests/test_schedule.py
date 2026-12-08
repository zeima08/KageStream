"""Tests des horaires de programmation — aucun import GTK."""

import unittest
from datetime import datetime, time

from kagestream.capture.schedule import next_occurrence, parse_time_of_day


class ParseTimeOfDayTests(unittest.TestCase):
    def test_happy_path_hm(self):
        self.assertEqual(parse_time_of_day("14:30"), time(14, 30))

    def test_happy_path_hms(self):
        self.assertEqual(parse_time_of_day("09:05:07"), time(9, 5, 7))

    def test_strips_whitespace(self):
        self.assertEqual(parse_time_of_day("  23:59  "), time(23, 59))

    def test_invalid_format(self):
        for text in ("", None, "abc", "25:00", "12:60", "12", "12:30:99"):
            with self.subTest(text=text):
                self.assertIsNone(parse_time_of_day(text))


class NextOccurrenceTests(unittest.TestCase):
    def test_happy_path_same_day(self):
        reference = datetime(2026, 12, 8, 10, 0, 0)
        self.assertEqual(
            next_occurrence(time(15, 30), reference),
            datetime(2026, 12, 8, 15, 30, 0),
        )

    def test_midnight_wrap(self):
        reference = datetime(2026, 12, 8, 22, 0, 0)
        self.assertEqual(
            next_occurrence(time(1, 15), reference),
            datetime(2026, 12, 9, 1, 15, 0),
        )

    def test_equal_reference_rolls_to_next_day(self):
        reference = datetime(2026, 12, 8, 8, 0, 0)
        self.assertEqual(
            next_occurrence(time(8, 0), reference),
            datetime(2026, 12, 9, 8, 0, 0),
        )


if __name__ == "__main__":
    unittest.main()
