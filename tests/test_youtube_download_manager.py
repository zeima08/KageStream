"""Tests YoutubeDownloadManager — mocks subprocess, pas de vrai yt-dlp."""

import os
import tempfile
import threading
import time
import unittest
from unittest.mock import MagicMock, patch

import gi
gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk

HAS_DISPLAY = Gdk.Display.get_default() is not None

from kagestream.media.ytdlp_command import YtdlpTools
from kagestream.youtube.files import find_recent_media_file, find_recent_partial_file
from kagestream.youtube.job import YoutubeDownloadState
from kagestream.youtube.manager import YoutubeDownloadManager
from kagestream.youtube_session import YouTubeSession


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


@unittest.skipUnless(HAS_DISPLAY, "aucun serveur d'affichage disponible")
class YoutubeDownloadManagerTests(unittest.TestCase):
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

    def _fake_popen_success(self, cmd, **kwargs):
        proc = MagicMock()
        proc.stdout = iter([
            "[download]  50.0% of 10MiB at 1MiB/s ETA 00:05",
            "KAGESTREAM_FINAL:/tmp/done.mkv",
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
            {
                "source_mode": "youtube_video",
                "resolution": "best",
                "container": "mkv",
                "subtitles": "none",
                "auto_subs": False,
                "embed_subs": False,
                "embed_metadata": True,
                "embed_thumbnail": True,
                "write_infojson": False,
                "filename": "",
            },
            source_label="YouTube",
        )
        deadline = time.time() + 3
        while job.state in (
            YoutubeDownloadState.EN_ATTENTE,
            YoutubeDownloadState.TELECHARGEMENT,
        ) and time.time() < deadline:
            time.sleep(0.05)
        self.assertEqual(job.state, YoutubeDownloadState.TERMINE)
        self.assertEqual(job.final_file, "/tmp/done.mkv")
        self.assertTrue(any("50.0%" in line for line in self.logs))

    @patch("kagestream.youtube.manager.subprocess.Popen")
    def test_parallel_jobs(self, popen):
        barrier = threading.Barrier(2)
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
        config = {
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
        with patch("kagestream.youtube.manager.os.path.isfile", return_value=False):
            j1 = self.manager.start_download("https://youtu.be/a", "/tmp", config)
            j2 = self.manager.start_download("https://youtu.be/b", "/tmp", config)
            deadline = time.time() + 2
            while state["n"] < 2 and time.time() < deadline:
                time.sleep(0.02)
            self.assertEqual(state["n"], 2)
            self.assertTrue(self.manager.has_active())
            self.assertEqual(len(self.manager.active_jobs()), 2)
            # Laisser les wait se débloquer
            deadline = time.time() + 3
            while self.manager.has_active() and time.time() < deadline:
                time.sleep(0.05)
        self.assertIn(j1.state, (
            YoutubeDownloadState.TERMINE,
            YoutubeDownloadState.ERREUR,
        ))
        self.assertIn(j2.state, (
            YoutubeDownloadState.TERMINE,
            YoutubeDownloadState.ERREUR,
        ))

    def test_cancel_marks_requested(self):
        job = self.manager.start_download(
            "https://youtu.be/c",
            "/tmp",
            {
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
            },
        )
        # Annuler avant/pendant : le flag doit être posé.
        with patch.object(self.manager, "_stop_worker"):
            self.manager.cancel(job)
        self.assertTrue(job.cancel_requested)


if __name__ == "__main__":
    unittest.main()
