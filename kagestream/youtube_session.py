"""Session YouTube (cookies navigateur) — modèle pur, sans GTK."""

from __future__ import annotations

import logging
import threading
from collections.abc import Callable
from typing import Optional


Listener = Callable[[Optional[str]], None]

_log = logging.getLogger(__name__)


class YouTubeSession:
    """Navigateur dont les cookies alimentent yt-dlp pour YouTube.

    Remplace l'ancien couple ``youtube_cookies_browser`` /
    ``force_youtube_browser`` porté par la fenêtre : la valeur vit ici, et
    les écouteurs sont prévenus à chaque changement.

    Threading
    ---------
    ``set_browser`` peut être appelé depuis un thread d'arrière-plan (relance
    anti-robot, analyse, téléchargement). Les écouteurs sont invoqués **sur
    ce même thread** : ils ne doivent jamais toucher un widget GTK
    directement. Côté interface, planifier la mise à jour via
    ``GLib.idle_add``.

    La liste des écouteurs est protégée par un verrou ; la notification
    itère une copie, pour qu'un écouteur puisse s'ajouter ou se retirer
    pendant la notification sans corrompre l'itération.

    Exceptions des écouteurs
    ------------------------
    Chaque écouteur est isolé : une exception est journalisée et les
    suivants continuent. Choix assumé — un bug d'affichage (combo GTK,
    etc.) ne doit pas faire échouer le thread de téléchargement ou de
    relance anti-robot qui a muté la session.
    """

    def __init__(self):
        self._lock = threading.Lock()
        self._browser: Optional[str] = None
        self._listeners: list[Listener] = []

    @property
    def cookies_browser(self) -> Optional[str]:
        """Nom du navigateur (firefox, chrome, …) ou ``None`` si désactivé."""
        with self._lock:
            return self._browser

    def set_browser(self, browser: Optional[str]) -> None:
        """Active les cookies de ``browser``, ou les désactive si ``None`` /
        ``\"none\"`` / chaîne vide. Notifie les écouteurs seulement si la
        valeur change."""
        normalized = self._normalize(browser)
        with self._lock:
            if normalized == self._browser:
                return
            self._browser = normalized
            listeners = list(self._listeners)
        for listener in listeners:
            try:
                listener(normalized)
            except Exception:
                # stderr via logging pour l'instant ; le journal UI injecté
                # remplacera ça (ROADMAP — extraction du journal technique).
                _log.exception(
                    "Écouteur YouTubeSession en échec (browser=%r) — "
                    "les autres écouteurs et le thread appelant continuent",
                    normalized,
                )

    def add_listener(self, callback: Listener) -> None:
        with self._lock:
            self._listeners.append(callback)

    def remove_listener(self, callback: Listener) -> None:
        with self._lock:
            try:
                self._listeners.remove(callback)
            except ValueError:
                pass

    @staticmethod
    def _normalize(browser: Optional[str]) -> Optional[str]:
        if not browser or browser == "none":
            return None
        return browser
