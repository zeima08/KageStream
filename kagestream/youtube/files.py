"""Helpers fichiers pour les téléchargements yt-dlp — sans GTK."""

from __future__ import annotations

import os
from typing import Iterable, Optional


MEDIA_EXTENSIONS = {".mkv", ".mp4", ".webm", ".mov", ".ts", ".m4v"}


def find_recent_media_file(
    folder: str,
    started_at: float,
    exclude_paths: Optional[Iterable[str]] = None,
    name_substring: Optional[str] = None,
) -> str:
    """Fichier média du dossier modifié depuis ``started_at`` (marge 3 s).

    ``exclude_paths`` évite qu'un job parallèle « vole » le fichier d'un autre.
    ``name_substring`` restreint aux noms contenant ce jeton (sortie unique).
    """
    excluded = {os.path.normpath(p) for p in (exclude_paths or ()) if p}
    candidates = []
    try:
        for entry in os.scandir(folder):
            if not entry.is_file():
                continue
            extension = os.path.splitext(entry.name)[1].lower()
            if extension not in MEDIA_EXTENSIONS:
                continue
            if name_substring and name_substring not in entry.name:
                continue
            path = os.path.normpath(entry.path)
            if path in excluded:
                continue
            stat = entry.stat()
            if stat.st_mtime >= started_at - 3:
                candidates.append((stat.st_mtime, entry.path))
    except OSError:
        return ""
    return max(candidates)[1] if candidates else ""


def find_recent_partial_file(
    folder: str,
    started_at: float,
    exclude_paths: Optional[Iterable[str]] = None,
    name_substring: Optional[str] = None,
) -> str:
    """Fichier ``.part`` récent dans ``folder``."""
    excluded = {os.path.normpath(p) for p in (exclude_paths or ()) if p}
    candidates = []
    try:
        for entry in os.scandir(folder):
            if not entry.is_file() or not entry.name.endswith(".part"):
                continue
            if name_substring and name_substring not in entry.name:
                continue
            path = os.path.normpath(entry.path)
            if path in excluded:
                continue
            stat = entry.stat()
            if stat.st_mtime >= started_at - 3:
                candidates.append((stat.st_mtime, entry.path))
    except OSError:
        return ""
    return max(candidates)[1] if candidates else ""
