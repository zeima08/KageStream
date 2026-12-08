"""Tests YoutubeDownloadManager — mocks subprocess, pas de vrai yt-dlp."""

import os
import tempfile
import threading
import time
import unittest
from unittest.mock import MagicMock, patch

from gi.repository import GLib

from kagestream.media.ytdlp_command import YtdlpTools
from kagestream.youtube.files import (
    download_size_bytes,
    find_recent_media_file,
    find_recent_partial_file,
)
from kagestream.youtube.job import YoutubeDownloadState
from kagestream.youtube.manager import YoutubeDownloadManager
from kagestream.youtube_session import YouTubeSession


def _drain_glib(timeout_s=0.5):
    """Exécute les idle_add en attente (alertes) sans Gtk.main()."""
    ctx = GLib.MainContext.default()
    deadline = time.time() + timeout_s
    while time.time() < deadline:
        if not ctx.pending():
            break
        ctx.iteration(False)

CONFIG = {
    "source_mode": "youtube_video",
    "resolution": "best",
    "container": "mkv",
    "subtitles": "none",
    "auto_subs": False,
    "embed_subs": False,
    "embed_metadata": False,
    "embed_thumbnail": False,
    "write_infojson": False,
    "filename": "",
}


class FindRecentFilesTests(unittest.TestCase):
    def test_find_recent_media_and_partial(self):
        with tempfile.TemporaryDirectory() as folder:
            media = os.path.join(folder, "clip.mkv")
            partial = os.path.join(folder, "clip.mkv.part")
            with open(media, "w", encoding="utf-8") as handle:
                handle.write("x")
            with open(partial, "w", encoding="utf-8") as handle:
                handle.write("y")
            started = time.time()
            self.assertEqual(find_recent_media_file(folder, started), media)
            self.assertEqual(find_recent_partial_file(folder, started), partial)

    def test_missing_folder(self):
        self.assertEqual(find_recent_media_file("/no/such/dir", time.time()), "")

    def test_exclude_and_substring(self):
        with tempfile.TemporaryDirectory() as folder:
            a = os.path.join(folder, "ks-aaaaaaaaaa.mkv")
            b = os.path.join(folder, "ks-bbbbbbbbbb.mkv")
            for path in (a, b):
                with open(path, "w", encoding="utf-8") as handle:
                    handle.write("x")
            started = time.time()
            self.assertEqual(
                find_recent_media_file(folder, started, exclude_paths=[a]),
                b,
            )
            self.assertEqual(
                find_recent_media_file(
                    folder, started, name_substring="bbbbbbbbbb"
                ),
                b,
            )

    def test_download_size_sums_format_parts(self):
        """bestvideo+bestaudio : .fNNN.ext.part, pas target.mkv.part."""
        with tempfile.TemporaryDirectory() as folder:
            stem = "Title [vid]"
            target = os.path.join(folder, stem + ".mkv")
            video = os.path.join(folder, stem + ".f137.mp4.part")
            audio = os.path.join(folder, stem + ".f251.webm.part")
            with open(video, "wb") as handle:
                handle.write(b"v" * 1000)
            with open(audio, "wb") as handle:
                handle.write(b"a" * 400)
            # target.mkv.part n'existe pas — l'ancienne heuristique donnait 0.
            self.assertFalse(os.path.isfile(target + ".part"))
            self.assertEqual(download_size_bytes(target, ""), 1400)

    def test_download_size_prefers_final_file(self):
        with tempfile.TemporaryDirectory() as folder:
            stem = "Done [id]"
            final = os.path.join(folder, stem + ".mkv")
            part = os.path.join(folder, stem + ".f399.mp4.part")
            with open(final, "wb") as handle:
                handle.write(b"f" * 500)
            with open(part, "wb") as handle:
                handle.write(b"p" * 9000)
            self.assertEqual(download_size_bytes(final, final), 500)


class YoutubeDownloadManagerTests(unittest.TestCase):
    """Pas de fenêtre GTK : seulement GLib.idle_add via le manager."""

    def setUp(self):
        self.logs = []
        self.alerts = []
        self.session = YouTubeSession()
        tools = YtdlpTools(ytdlp="yt-dlp", ffmpeg="ffmpeg")
        self.manager = YoutubeDownloadManager(
            lambda: tools,
            self.session,
            self.logs.append,
            alert_callback=lambda t, m, l: self.alerts.append((t, m, l)),
        )

    def tearDown(self):
        self.manager.shutdown()

    def _wait_done(self, job, timeout=3.0):
        deadline = time.time() + timeout
        while job.state in (
            YoutubeDownloadState.EN_ATTENTE,
            YoutubeDownloadState.TELECHARGEMENT,
        ) and time.time() < deadline:
            time.sleep(0.02)

    def _fake_popen_success(self, cmd, **kwargs):
        proc = MagicMock()
        proc.stdout = iter([
            "KAGESTREAM_TARGET:/tmp/Title [abc123].mkv",
            "[download]  50.0% of 10MiB at 1MiB/s ETA 00:05",
            "KAGESTREAM_FINAL:/tmp/Title [abc123].mkv",
        ])
        proc.wait.return_value = 0
        proc.returncode = 0
        proc.poll.return_value = 0
        return proc

    @patch("kagestream.youtube.manager.subprocess.Popen")
    @patch("kagestream.youtube.manager.os.path.isfile", return_value=True)
    def test_successful_download_sets_termine(self, _isfile, popen):
        popen.side_effect = self._fake_popen_success
        job = self.manager.start_download(
            "https://www.youtube.com/watch?v=test",
            "/tmp",
            dict(CONFIG),
            source_label="YouTube",
        )
        self._wait_done(job)
        self.assertEqual(job.state, YoutubeDownloadState.TERMINE)
        self.assertEqual(job.target_file, "/tmp/Title [abc123].mkv")
        self.assertEqual(job.final_file, "/tmp/Title [abc123].mkv")
        self.assertTrue(any("50.0%" in line for line in self.logs))
        # Pas de forçage ks-… : filename vide → template yt-dlp côté commande.
        self.assertEqual(job.config.get("filename"), "")

    @patch("kagestream.youtube.manager.subprocess.Popen")
    @patch("kagestream.youtube.manager.os.path.isfile", return_value=True)
    def test_before_dl_print_sets_target_before_final(self, _isfile, popen):
        """Le --print before_dl fixe la cible dès le début (Mo / .part)."""
        saw_target = threading.Event()

        def popen_with_pause(cmd, **kwargs):
            proc = MagicMock()
            lines = [
                "KAGESTREAM_TARGET:/tmp/Video [id1].mkv",
                "[download]  10.0% of 5MiB at 1MiB/s ETA 00:04",
                "KAGESTREAM_FINAL:/tmp/Video [id1].mkv",
            ]

            def gen():
                for line in lines:
                    if line.startswith("KAGESTREAM_TARGET:"):
                        # Laisser le test observer target_file avant la suite.
                        yield line
                        self.assertTrue(saw_target.wait(timeout=2))
                    else:
                        yield line

            proc.stdout = gen()
            proc.wait.return_value = 0
            proc.returncode = 0
            proc.poll.return_value = 0
            return proc

        popen.side_effect = popen_with_pause
        job = self.manager.start_download(
            "https://youtu.be/early", "/tmp", dict(CONFIG)
        )
        deadline = time.time() + 2
        while not job.target_file and time.time() < deadline:
            time.sleep(0.01)
        self.assertEqual(job.target_file, "/tmp/Video [id1].mkv")
        self.assertEqual(job.final_file, "/tmp/Video [id1].mkv")
        saw_target.set()
        self._wait_done(job)
        self.assertEqual(job.state, YoutubeDownloadState.TERMINE)

    @patch("kagestream.youtube.manager.subprocess.Popen")
    def test_parallel_jobs(self, popen):
        # 3 parties : les deux téléchargements ET le test. Les jobs restent
        # donc actifs tant que le test n'a pas fini ses vérifications (sinon
        # ils pouvaient se terminer avant active_jobs(), test instable en CI).
        barrier = threading.Barrier(3)
        state = {"n": 0}

        def slow_popen(cmd, **kwargs):
            state["n"] += 1
            proc = MagicMock()
            proc.stdout = iter([])

            def wait():
                barrier.wait(timeout=2)
                return 0

            proc.wait.side_effect = wait
            proc.returncode = 0
            proc.poll.return_value = 0
            return proc

        popen.side_effect = slow_popen
        with patch("kagestream.youtube.manager.os.path.isfile", return_value=False):
            j1 = self.manager.start_download("https://youtu.be/a", "/tmp", dict(CONFIG))
            j2 = self.manager.start_download("https://youtu.be/b", "/tmp", dict(CONFIG))
            deadline = time.time() + 2
            while state["n"] < 2 and time.time() < deadline:
                time.sleep(0.02)
            self.assertEqual(state["n"], 2)
            self.assertEqual(len(self.manager.active_jobs()), 2)
            barrier.wait(timeout=2)
            self._wait_done(j1)
            self._wait_done(j2)
        self.assertIn(j1.state, (
            YoutubeDownloadState.TERMINE,
            YoutubeDownloadState.ERREUR,
        ))
        self.assertIn(j2.state, (
            YoutubeDownloadState.TERMINE,
            YoutubeDownloadState.ERREUR,
        ))

    @patch("kagestream.youtube.manager.subprocess.Popen")
    def test_cancel_before_popen_never_starts_process(self, popen):
        """Régression : cancel() pendant process is None ne doit pas Popen."""
        pre = threading.Event()
        go = threading.Event()
        popen_calls = []
        original = self.manager._run_ytdlp

        def gated(job, cmd):
            pre.set()
            self.assertTrue(go.wait(timeout=2))
            return original(job, cmd)

        self.manager._run_ytdlp = gated

        def fake(cmd, **kwargs):
            popen_calls.append(cmd)
            proc = MagicMock()
            proc.stdout = iter(["KAGESTREAM_FINAL:/tmp/x.mkv"])
            proc.wait.return_value = 0
            proc.returncode = 0
            proc.poll.return_value = 0
            return proc

        popen.side_effect = fake
        with patch("kagestream.youtube.manager.os.path.isfile", return_value=True):
            job = self.manager.start_download(
                "https://youtu.be/race", "/tmp", dict(CONFIG)
            )
            self.assertTrue(pre.wait(timeout=2))
            self.manager.cancel(job)
            go.set()
            self._wait_done(job)

        self.assertEqual(
            len(popen_calls), 0,
            "Popen must not run after cancel-before-process",
        )
        self.assertEqual(job.state, YoutubeDownloadState.ANNULE)
        self.assertTrue(job.cancel_requested)

    @patch("kagestream.youtube.manager.subprocess.Popen")
    def test_cancel_signals_running_process(self, popen):
        """Cancel pendant un wait() bloqué : escalate_process_stop appelé."""
        release = threading.Event()
        started = threading.Event()
        stop_calls = []

        def blocking_popen(cmd, **kwargs):
            proc = MagicMock()
            proc.stdout = iter([])
            proc.poll.return_value = None
            proc.returncode = -15

            def wait():
                started.set()
                release.wait(timeout=3)
                return -15

            proc.wait.side_effect = wait
            return proc

        popen.side_effect = blocking_popen

        def fake_stop(job, proc):
            stop_calls.append(proc)
            release.set()

        self.manager._stop_worker = fake_stop
        job = self.manager.start_download(
            "https://youtu.be/c", "/tmp", dict(CONFIG)
        )
        self.assertTrue(started.wait(timeout=2))
        self.manager.cancel(job)
        self._wait_done(job, timeout=4)
        self.assertTrue(job.cancel_requested)
        self.assertEqual(len(stop_calls), 1)

    @patch("kagestream.youtube.manager.subprocess.Popen")
    def test_cancel_all_one_batch_alert(self, popen):
        release = threading.Event()
        waiting = {"n": 0}
        waiting_lock = threading.Lock()

        def blocking_popen(cmd, **kwargs):
            proc = MagicMock()
            proc.stdout = iter([])
            proc.poll.return_value = None
            proc.returncode = -15

            def wait():
                with waiting_lock:
                    waiting["n"] += 1
                release.wait(timeout=3)
                return -15

            proc.wait.side_effect = wait
            return proc

        popen.side_effect = blocking_popen
        self.manager._stop_worker = lambda job, proc: release.set()

        j1 = self.manager.start_download("https://youtu.be/1", "/tmp", dict(CONFIG))
        j2 = self.manager.start_download("https://youtu.be/2", "/tmp", dict(CONFIG))
        deadline = time.time() + 2
        while waiting["n"] < 2 and time.time() < deadline:
            time.sleep(0.02)
        self.assertEqual(waiting["n"], 2)
        self.alerts.clear()
        self.manager.cancel_all()
        _drain_glib()
        self._wait_done(j1)
        self._wait_done(j2)
        _drain_glib()
        cancel_alerts = [a for a in self.alerts if "arrêt" in a[0].lower()]
        self.assertEqual(len(cancel_alerts), 1)


if __name__ == "__main__":
    unittest.main()
