"""Job de téléchargement YouTube (yt-dlp) — données pures, sans GTK."""

from __future__ import annotations

from dataclasses import dataclass, field
from enum import Enum
from typing import Any, Optional


class YoutubeDownloadState(Enum):
    EN_ATTENTE = "En attente"
    TELECHARGEMENT = "Téléchargement"
    TERMINE = "Terminé"
    ANNULE = "Annulé"
    ERREUR = "Erreur"


ACTIVE_STATES = (YoutubeDownloadState.EN_ATTENTE, YoutubeDownloadState.TELECHARGEMENT)


@dataclass
class YoutubeDownloadJob:
    id: str
    url: str
    folder: str
    config: dict = field(default_factory=dict)
    source_label: str = "YouTube"
    label: str = "YouTube"
    state: YoutubeDownloadState = YoutubeDownloadState.EN_ATTENTE
    process: Any = None
    cancel_requested: bool = False
    recording_start: Optional[float] = None
    progress: str = ""
    # Chemin prévu (before_dl %(filename)s) puis fichier final (after_move).
    target_file: str = ""
    final_file: str = ""
    health: str = ""
    last_health_report: str = ""
    error: str = ""
