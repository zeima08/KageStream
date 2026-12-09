import os
import stat
import subprocess
import tempfile
import unittest
import zipfile
from unittest.mock import patch

import kagestream.deps.installer as installer


def make_zip(path, members):
    with zipfile.ZipFile(path, "w") as archive:
        for name, content in members.items():
            archive.writestr(name, content)


DEFAULT_MEMBERS = {
    "ffmpeg.zip": {"ffmpeg": b"\xcf\xfa\xed\xfeffmpeg"},
    "ffprobe.zip": {"ffprobe": b"\xcf\xfa\xed\xfeffprobe"},
}


class MacosFfmpegInstallTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.bin_dir = self.tmp.name
        self.downloads = []

    def _fake_download(self, members_by_asset):
        def fake_download(url, destination, expected, label, progress, timeout):
            self.downloads.append((url, expected))
            make_zip(destination, members_by_asset[url.rsplit("/", 1)[-1]])
            return expected
        return fake_download

    def _run(self, members_by_asset=DEFAULT_MEMBERS, machine="arm64", returncode=0):
        output = "ffmpeg version 9.1-https://www.martin-riedl.de"
        with patch.object(installer.sys, "platform", "darwin"), \
                patch.object(installer.platform, "machine", return_value=machine), \
                patch.object(installer, "user_bin_dir", return_value=self.bin_dir), \
                patch.object(installer, "download_verified_file",
                             side_effect=self._fake_download(members_by_asset)), \
                patch.object(installer.subprocess, "run",
                             return_value=subprocess.CompletedProcess([], returncode, output, "")):
            return installer.download_ffmpeg_binaries()

    def test_installs_both_binaries_from_pinned_urls(self):
        path, version, checksum = self._run()

        self.assertEqual(path, os.path.join(self.bin_dir, "ffmpeg"))
        for name in ("ffmpeg", "ffprobe"):
            installed = os.path.join(self.bin_dir, name)
            self.assertTrue(os.path.isfile(installed))
            self.assertTrue(os.stat(installed).st_mode & stat.S_IXUSR)
        self.assertIn("9.1", version)

        expected = [
            (f"{installer.FFMPEG_MACOS_ARM64_BASE}/{asset}", digest)
            for asset, digest in installer.FFMPEG_MACOS_ARM64_ARCHIVES.values()
        ]
        self.assertEqual(self.downloads, expected)
        for asset, digest in installer.FFMPEG_MACOS_ARM64_ARCHIVES.values():
            self.assertIn(f"{asset} {digest}", checksum)
        # Ni archive ni fichier temporaire ne reste dans le dossier d'outils.
        self.assertEqual(sorted(os.listdir(self.bin_dir)), ["ffmpeg", "ffprobe"])

    def test_pinned_source_is_https_and_sha256(self):
        self.assertTrue(installer.FFMPEG_MACOS_ARM64_BASE.startswith("https://"))
        self.assertIn(installer.FFMPEG_MACOS_ARM64_VERSION, installer.FFMPEG_MACOS_ARM64_BASE)
        for asset, digest in installer.FFMPEG_MACOS_ARM64_ARCHIVES.values():
            self.assertRegex(digest, r"^[0-9a-f]{64}$")
            self.assertTrue(asset.endswith(".zip"))

    def test_missing_binary_in_archive_fails_and_cleans_up(self):
        with self.assertRaises(RuntimeError):
            self._run({
                "ffmpeg.zip": {"ffmpeg": b"ffmpeg"},
                "ffprobe.zip": {"LISEZMOI.txt": b"rien"},
            })
        self.assertEqual(os.listdir(self.bin_dir), [])

    def test_binary_that_does_not_start_is_not_installed(self):
        with self.assertRaises(RuntimeError):
            self._run(returncode=1)
        self.assertEqual(os.listdir(self.bin_dir), [])

    def test_intel_mac_is_refused_before_download(self):
        with self.assertRaises(RuntimeError):
            self._run(machine="x86_64")
        self.assertEqual(self.downloads, [])

    def test_checksum_mismatch_stops_before_extraction(self):
        def bad_download(url, destination, expected, label, progress, timeout):
            raise RuntimeError("La somme SHA-256 ne correspond pas.")

        with patch.object(installer.sys, "platform", "darwin"), \
                patch.object(installer.platform, "machine", return_value="arm64"), \
                patch.object(installer, "user_bin_dir", return_value=self.bin_dir), \
                patch.object(installer, "download_verified_file", side_effect=bad_download), \
                patch.object(installer.subprocess, "run") as run:
            with self.assertRaises(RuntimeError):
                installer.download_ffmpeg_binaries()
        run.assert_not_called()
        self.assertEqual(os.listdir(self.bin_dir), [])


class MacosStreamlinkTests(unittest.TestCase):
    LAUNCHER = "/Users/u/Library/Application Support/KageStream/bin/streamlink"

    def test_frozen_app_reports_embedded_streamlink(self):
        result = subprocess.CompletedProcess([], 0, "streamlink 8.6.3\n", "")
        with patch.object(installer.sys, "platform", "darwin"), \
                patch.object(installer, "embedded_streamlink_launcher", return_value=self.LAUNCHER), \
                patch.object(installer.subprocess, "run", return_value=result) as run, \
                patch.object(installer, "download_verified_file") as download:
            path, version, checksum = installer.download_streamlink_appimage()

        self.assertEqual(path, self.LAUNCHER)
        self.assertEqual(version, "streamlink 8.6.3 (embarqué)")
        self.assertIn("embarqué", checksum)
        self.assertEqual(run.call_args.args[0], [self.LAUNCHER, "--version"])
        download.assert_not_called()

    def test_source_run_on_macos_explains_how_to_install(self):
        with patch.object(installer.sys, "platform", "darwin"), \
                patch.object(installer, "embedded_streamlink_launcher", return_value=None):
            with self.assertRaisesRegex(RuntimeError, "brew install streamlink"):
                installer.download_streamlink_appimage()

    def test_broken_embedded_streamlink_is_reported(self):
        result = subprocess.CompletedProcess([], 1, "Traceback", "")
        with patch.object(installer.sys, "platform", "darwin"), \
                patch.object(installer, "embedded_streamlink_launcher", return_value=self.LAUNCHER), \
                patch.object(installer.subprocess, "run", return_value=result):
            with self.assertRaises(RuntimeError):
                installer.download_streamlink_appimage()


class StreamlinkButtonLabelTests(unittest.TestCase):
    def test_macos_label_does_not_mention_appimage(self):
        for installed in (True, False):
            label = installer.streamlink_install_button_label(installed, "darwin")
            self.assertNotIn("AppImage", label)
            self.assertIn("Streamlink embarqué", label)

    def test_linux_and_windows_labels_are_unchanged(self):
        for platform_name in ("linux", "win32"):
            self.assertEqual(
                installer.streamlink_install_button_label(True, platform_name),
                "Mettre à jour l’AppImage Streamlink",
            )
            self.assertEqual(
                installer.streamlink_install_button_label(False, platform_name),
                "Installer l’AppImage Streamlink",
            )


if __name__ == "__main__":
    unittest.main()
