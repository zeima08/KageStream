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


def download_size_bytes(target_file: str = "", final_file: str = "") -> int:
    """Taille téléchargée (octets) pour un job yt-dlp.

    Préfère le fichier final/cible s'il existe. Sinon somme tous les fichiers
    du dossier dont le nom commence par le stem de la cible — nécessaire
    pendant un merge ``bestvideo+bestaudio`` où yt-dlp écrit
    ``Title [id].f137.mp4.part`` + ``Title [id].f251.webm.part`` et non
    ``Title [id].mkv.part``.
    """
    for path in (final_file, target_file):
        if path and os.path.isfile(path):
            try:
                return os.path.getsize(path)
            except OSError:
                continue

    anchor = target_file or final_file
    if not anchor:
        return 0
    folder = os.path.dirname(anchor) or "."
    stem, _ext = os.path.splitext(os.path.basename(anchor))
    if not stem:
        return 0
    total = 0
    try:
        for entry in os.scandir(folder):
            if not entry.is_file():
                continue
            if entry.name.startswith(stem + "."):
                try:
                    total += entry.stat().st_size
                except OSError:
                    continue
    except OSError:
        return 0
    return total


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
