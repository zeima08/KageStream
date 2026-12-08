"""Tests du modèle YouTubeSession — aucun import GTK."""

import threading
import unittest

from kagestream.youtube_session import YouTubeSession


class YouTubeSessionModelTests(unittest.TestCase):
    def test_default_is_none(self):
        session = YouTubeSession()
        self.assertIsNone(session.cookies_browser)

    def test_set_and_get_browser(self):
        session = YouTubeSession()
        session.set_browser("firefox")
        self.assertEqual(session.cookies_browser, "firefox")
        session.set_browser(None)
        self.assertIsNone(session.cookies_browser)

    def test_none_aliases(self):
        session = YouTubeSession()
        session.set_browser("chrome")
        for value in (None, "none", ""):
            with self.subTest(value=value):
                session.set_browser("chrome")
                session.set_browser(value)
                self.assertIsNone(session.cookies_browser)

    def test_listener_notified_on_change(self):
        session = YouTubeSession()
        seen = []
        session.add_listener(seen.append)
        session.set_browser("brave")
        session.set_browser("brave")  # inchangé → pas de second appel
        session.set_browser(None)
        self.assertEqual(seen, ["brave", None])

    def test_listener_exception_does_not_stop_others(self):
        session = YouTubeSession()
        seen = []

        def boom(_browser):
            raise RuntimeError("affichage cassé")

        session.add_listener(boom)
        session.add_listener(seen.append)
        session.set_browser("edge")
        self.assertEqual(session.cookies_browser, "edge")
        self.assertEqual(seen, ["edge"])

    def test_remove_listener(self):
        session = YouTubeSession()
        seen = []
        session.add_listener(seen.append)
        session.remove_listener(seen.append)
        session.set_browser("opera")
        self.assertEqual(seen, [])

    def test_listener_may_unsubscribe_during_notify(self):
        session = YouTubeSession()
        calls = []

        def flaky(browser):
            calls.append(browser)
            session.remove_listener(flaky)

        session.add_listener(flaky)
        session.add_listener(calls.append)
        session.set_browser("vivaldi")
        self.assertEqual(calls, ["vivaldi", "vivaldi"])
        session.set_browser("firefox")
        self.assertEqual(calls, ["vivaldi", "vivaldi", "firefox"])

    def test_concurrent_set_and_subscribe(self):
        session = YouTubeSession()
        barrier = threading.Barrier(3)
        errors = []

        def mutator():
            try:
                barrier.wait(timeout=2)
                for i in range(200):
                    session.set_browser("chrome" if i % 2 == 0 else "firefox")
            except Exception as exc:  # pragma: no cover - diagnostic concurrent
                errors.append(exc)

        def subscriber():
            try:
                barrier.wait(timeout=2)
                for _ in range(200):
                    def _noop(_browser):
                        return None
                    session.add_listener(_noop)
                    session.remove_listener(_noop)
            except Exception as exc:  # pragma: no cover
                errors.append(exc)

        threads = [
            threading.Thread(target=mutator),
            threading.Thread(target=subscriber),
            threading.Thread(target=subscriber),
        ]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join(timeout=5)
            self.assertFalse(thread.is_alive())
        self.assertEqual(errors, [])
        self.assertIn(session.cookies_browser, ("chrome", "firefox"))


if __name__ == "__main__":
    unittest.main()
