"""Helpers fichiers pour les téléchargements yt-dlp — sans GTK."""

from __future__ import annotations

import os


MEDIA_EXTENSIONS = {".mkv", ".mp4", ".webm", ".mov", ".ts", ".m4v"}


def find_recent_media_file(folder: str, started_at: float) -> str:
    """Fichier média du dossier modifié depuis ``started_at`` (marge 3 s)."""
    candidates = []
    try:
        for entry in os.scandir(folder):
            if not entry.is_file():
                continue
            extension = os.path.splitext(entry.name)[1].lower()
            if extension not in MEDIA_EXTENSIONS:
                continue
            stat = entry.stat()
            if stat.st_mtime >= started_at - 3:
                candidates.append((stat.st_mtime, entry.path))
    except OSError:
        return ""
    return max(candidates)[1] if candidates else ""


def find_recent_partial_file(folder: str, started_at: float) -> str:
    """Fichier ``.part`` récent dans ``folder``."""
    candidates = []
    try:
        for entry in os.scandir(folder):
            if not entry.is_file() or not entry.name.endswith(".part"):
                continue
            stat = entry.stat()
            if stat.st_mtime >= started_at - 3:
                candidates.append((stat.st_mtime, entry.path))
    except OSError:
        return ""
    return max(candidates)[1] if candidates else ""
