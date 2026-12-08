import os
import stat
import tempfile
import unittest
from unittest.mock import patch

import kagestream.deps.discovery as discovery


def make_executable(path):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as handle:
        handle.write("#!/bin/sh\n")
    os.chmod(path, 0o755)


class FindToolMacosTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.homebrew = os.path.join(self.tmp.name, "opt", "homebrew", "bin")
        self.usr_local = os.path.join(self.tmp.name, "usr", "local", "bin")
        patches = [
            patch.object(discovery, "user_bin_dir", return_value=os.path.join(self.tmp.name, "user")),
            patch.object(discovery, "app_dir", return_value=os.path.join(self.tmp.name, "app")),
            patch.object(discovery, "MACOS_EXTRA_TOOL_DIRS", (self.homebrew, self.usr_local)),
            patch.object(discovery, "is_frozen", return_value=False),
        ]
        for item in patches:
            item.start()
            self.addCleanup(item.stop)

    def _darwin_without_path(self):
        return (
            patch.object(discovery.sys, "platform", "darwin"),
            patch.object(discovery.shutil, "which", return_value=None),
        )

    def test_finds_homebrew_tool_missing_from_path(self):
        make_executable(os.path.join(self.homebrew, "ffmpeg"))
        platform_patch, which_patch = self._darwin_without_path()
        with platform_patch, which_patch:
            self.assertEqual(
                discovery.find_tool("ffmpeg"), os.path.join(self.homebrew, "ffmpeg")
            )

    def test_homebrew_arm64_before_usr_local(self):
        make_executable(os.path.join(self.homebrew, "ffmpeg"))
        make_executable(os.path.join(self.usr_local, "ffmpeg"))
        platform_patch, which_patch = self._darwin_without_path()
        with platform_patch, which_patch:
            self.assertEqual(
                discovery.find_tool("ffmpeg"), os.path.join(self.homebrew, "ffmpeg")
            )

    def test_falls_back_to_usr_local(self):
        make_executable(os.path.join(self.usr_local, "ffprobe"))
        platform_patch, which_patch = self._darwin_without_path()
        with platform_patch, which_patch:
            self.assertEqual(
                discovery.find_tool("ffprobe"), os.path.join(self.usr_local, "ffprobe")
            )

    def test_path_wins_over_extra_dirs(self):
        make_executable(os.path.join(self.homebrew, "ffmpeg"))
        with patch.object(discovery.sys, "platform", "darwin"), \
                patch.object(discovery.shutil, "which", return_value="/usr/bin/ffmpeg"):
            self.assertEqual(discovery.find_tool("ffmpeg"), "/usr/bin/ffmpeg")

    def test_user_bin_dir_wins_over_extra_dirs(self):
        user_tool = os.path.join(self.tmp.name, "user", "ffmpeg")
        make_executable(user_tool)
        make_executable(os.path.join(self.homebrew, "ffmpeg"))
        platform_patch, which_patch = self._darwin_without_path()
        with platform_patch, which_patch:
            self.assertEqual(discovery.find_tool("ffmpeg"), user_tool)

    def test_non_executable_file_is_ignored(self):
        path = os.path.join(self.homebrew, "ffmpeg")
        make_executable(path)
        os.chmod(path, 0o644)
        platform_patch, which_patch = self._darwin_without_path()
        with platform_patch, which_patch:
            self.assertIsNone(discovery.find_tool("ffmpeg"))

    def test_extra_dirs_are_not_searched_on_linux(self):
        make_executable(os.path.join(self.homebrew, "ffmpeg"))
        with patch.object(discovery.sys, "platform", "linux"), \
                patch.object(discovery.shutil, "which", return_value=None):
            self.assertIsNone(discovery.find_tool("ffmpeg"))


class EmbeddedStreamlinkLauncherTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.bin_dir = os.path.join(self.tmp.name, "bin")
        self.executable = os.path.join(
            self.tmp.name, "Mes Apps", "KageStream.app", "Contents", "MacOS", "KageStream"
        )
        patches = [
            patch.object(discovery, "user_bin_dir", return_value=self.bin_dir),
            patch.object(discovery, "app_dir", return_value=os.path.join(self.tmp.name, "app")),
            patch.object(discovery.sys, "executable", self.executable),
        ]
        for item in patches:
            item.start()
            self.addCleanup(item.stop)

    def _frozen_mac(self):
        return (
            patch.object(discovery.sys, "platform", "darwin"),
            patch.object(discovery, "is_frozen", return_value=True),
        )

    def test_none_outside_frozen_macos(self):
        with patch.object(discovery.sys, "platform", "darwin"), \
                patch.object(discovery, "is_frozen", return_value=False):
            self.assertIsNone(discovery.embedded_streamlink_launcher())
        with patch.object(discovery.sys, "platform", "linux"), \
                patch.object(discovery, "is_frozen", return_value=True):
            self.assertIsNone(discovery.embedded_streamlink_launcher())
        self.assertFalse(os.path.exists(self.bin_dir))

    def test_writes_executable_launcher_pointing_to_app(self):
        platform_patch, frozen_patch = self._frozen_mac()
        with platform_patch, frozen_patch:
            launcher = discovery.embedded_streamlink_launcher()

        self.assertEqual(launcher, os.path.join(self.bin_dir, "streamlink"))
        self.assertTrue(os.stat(launcher).st_mode & stat.S_IXUSR)
        with open(launcher, encoding="utf-8") as handle:
            content = handle.read()
        self.assertTrue(content.startswith("#!/bin/sh\n"))
        # Chemin avec espace : il doit être protégé pour le shell.
        self.assertIn(f"exec '{self.executable}' --run-streamlink \"$@\"", content)
        self.assertFalse(os.path.exists(launcher + ".download"))

    def test_rewrites_launcher_after_app_moved(self):
        os.makedirs(self.bin_dir)
        launcher_path = os.path.join(self.bin_dir, "streamlink")
        with open(launcher_path, "w", encoding="utf-8") as handle:
            handle.write("#!/bin/sh\nexec /ancien/KageStream --run-streamlink \"$@\"\n")

        platform_patch, frozen_patch = self._frozen_mac()
        with platform_patch, frozen_patch:
            discovery.embedded_streamlink_launcher()

        with open(launcher_path, encoding="utf-8") as handle:
            content = handle.read()
        self.assertNotIn("/ancien/", content)
        self.assertIn(self.executable, content)

    def test_find_tool_prefers_embedded_streamlink(self):
        platform_patch, frozen_patch = self._frozen_mac()
        with platform_patch, frozen_patch, \
                patch.object(discovery.shutil, "which", return_value="/opt/homebrew/bin/streamlink"):
            self.assertEqual(
                discovery.find_tool("streamlink"), os.path.join(self.bin_dir, "streamlink")
            )

    def test_unwritable_dir_falls_back_to_normal_search(self):
        platform_patch, frozen_patch = self._frozen_mac()
        with platform_patch, frozen_patch, \
                patch.object(discovery.os, "makedirs", side_effect=PermissionError("lecture seule")), \
                patch.object(discovery.shutil, "which", return_value="/usr/bin/streamlink"):
            self.assertIsNone(discovery.embedded_streamlink_launcher())
            self.assertEqual(discovery.find_tool("streamlink"), "/usr/bin/streamlink")


if __name__ == "__main__":
    unittest.main()
