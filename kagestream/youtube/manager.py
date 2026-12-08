"""Gestionnaire de téléchargements YouTube / yt-dlp en parallèle.

Modélisé sur CaptureManager : un job = un thread, pas de file d'attente pour
le téléchargement lui-même. Aucune dépendance à une fenêtre GTK — les
chemins d'outils passent par ``tools_provider``, les cookies par
``YouTubeSession``, le journal et les alertes par callbacks.
"""

from __future__ import annotations

import os
import subprocess
import sys
import threading
import time
import uuid
from typing import Callable, Optional
from urllib.parse import urlparse

from gi.repository import GLib

from kagestream.media.process import escalate_process_stop, escalate_processes_stop
from kagestream.media.ytdlp import (
    cookie_retry_candidates,
    extract_final_path,
    extract_target_path,
    is_bot_check_error,
    parse_download_progress,
    youtube_cookie_args,
)
from kagestream.media.ytdlp_command import build_ytdlp_command
from kagestream.youtube.files import find_recent_media_file, find_recent_partial_file
from kagestream.youtube.job import (
    ACTIVE_STATES,
    YoutubeDownloadJob,
    YoutubeDownloadState,
)
from kagestream.youtube_session import YouTubeSession


AlertCallback = Callable[[str, str, str], None]  # title, message, level


class YoutubeDownloadManager:
    """Lance plusieurs téléchargements yt-dlp en parallèle (un thread / job)."""

    def __init__(
        self,
        tools_provider,
        session: YouTubeSession,
        log_callback,
        alert_callback: Optional[AlertCallback] = None,
    ):
        """``tools_provider`` → ``YtdlpTools`` à jour.
        ``alert_callback(title, message, level)`` avec level in
        ``info`` / ``warning`` / ``error`` — typiquement wrappé vers
        ``GLib.idle_add(show_message, ...)`` côté UI.
        """
        self._tools_provider = tools_provider
        self._session = session
        self._log_callback = log_callback
        self._alert_callback = alert_callback
        self.jobs: list[YoutubeDownloadJob] = []
        self._listeners = []
        self._tick_id = None
        self._lock = threading.Lock()
        # mute les alertes « annulé » individuelles pendant cancel_all
        self._mute_cancel_alerts = False

    # ------------------------------------------------------------------
    # UI notifications
    # ------------------------------------------------------------------
    def add_listener(self, callback):
        self._listeners.append(callback)

    def _notify(self):
        for callback in list(self._listeners):
            GLib.idle_add(callback)

    def _tick(self):
        if self.has_active():
            self._notify()
            return True
        self._tick_id = None
        return False

    def _ensure_tick(self):
        if self._tick_id is None:
            self._tick_id = GLib.timeout_add(1000, self._tick)

    def _log(self, job: YoutubeDownloadJob, text: str):
        if not text:
            self._log_callback("")
        else:
            self._log_callback(f"[{job.label}] {text}")

    def _alert(self, title: str, message: str, level: str = "info"):
        if self._alert_callback:
            GLib.idle_add(self._alert_callback, title, message, level)

    def _tools(self):
        return self._tools_provider()

    # ------------------------------------------------------------------
    # Query
    # ------------------------------------------------------------------
    def has_active(self) -> bool:
        return any(job.state in ACTIVE_STATES for job in self.jobs)

    def active_jobs(self) -> list[YoutubeDownloadJob]:
        return [job for job in self.jobs if job.state in ACTIVE_STATES]

    def latest_active(self) -> Optional[YoutubeDownloadJob]:
        active = self.active_jobs()
        return active[-1] if active else None

    def latest_job(self) -> Optional[YoutubeDownloadJob]:
        return self.jobs[-1] if self.jobs else None

    def _claimed_paths(self, except_job: Optional[YoutubeDownloadJob] = None) -> set[str]:
        claimed = set()
        for job in self.jobs:
            if job is except_job:
                continue
            for path in (job.final_file, job.target_file):
                if path and os.path.isfile(path):
                    claimed.add(os.path.normpath(path))
        return claimed

    # ------------------------------------------------------------------
    # Lifecycle
    # ------------------------------------------------------------------
    def start_download(self, url, folder, config, source_label="YouTube"):
        raw = dict(config or {})
        # Ne pas forcer de nom ks-… : garder le template titre/id de yt-dlp.
        # L'identité du fichier vient de ``--print before_dl:…%(filename)s``.
        label = (raw.get("filename") or "").strip() or self._label_from_url(url)
        job = YoutubeDownloadJob(
            id=str(uuid.uuid4()),
            url=url,
            folder=folder,
            config=raw,
            source_label=source_label,
            label=label,
            final_file="",
        )
        with self._lock:
            self.jobs.append(job)
        self._notify()
        self._ensure_tick()
        threading.Thread(target=self._download_worker, args=(job,), daemon=True).start()
        return job

    def cancel(self, job: YoutubeDownloadJob):
        with self._lock:
            if job.state not in ACTIVE_STATES:
                return
            job.cancel_requested = True
            proc = job.process
        if proc is None:
            # Pas encore de processus : le worker verra cancel_requested sous
            # le même verrou avant/après Popen et n'en lancera pas.
            return
        threading.Thread(
            target=self._stop_worker,
            args=(job, proc),
            daemon=True,
        ).start()

    def cancel_all(self):
        jobs = list(self.active_jobs())
        if not jobs:
            return
        self._mute_cancel_alerts = True
        for job in jobs:
            self.cancel(job)
        n = len(jobs)
        self._alert(
            "Téléchargements arrêtés" if n > 1 else "Téléchargement arrêté",
            (
                f"{n} téléchargements YouTube sont en cours d’arrêt."
                if n > 1
                else "Le téléchargement YouTube est en cours d’arrêt."
            ),
            "info",
        )

    def _stop_worker(self, job: YoutubeDownloadJob, proc):
        try:
            escalate_process_stop(
                proc,
                log_callback=lambda t: self._log(job, t),
            )
        except Exception as e:
            self._log(job, f"Erreur pendant l’arrêt : {e}")

    def shutdown(self):
        procs = []
        with self._lock:
            for job in list(self.jobs):
                job.cancel_requested = True
                if job.process is not None and job.process.poll() is None:
                    procs.append(job.process)
        escalate_processes_stop(procs, log_callback=self._log_callback)

    def remove_job(self, job: YoutubeDownloadJob):
        if job.state in ACTIVE_STATES:
            return False
        with self._lock:
            if job in self.jobs:
                self.jobs.remove(job)
                self._notify()
        return False

    def clear_finished(self):
        done = (
            YoutubeDownloadState.TERMINE,
            YoutubeDownloadState.ANNULE,
            YoutubeDownloadState.ERREUR,
        )
        with self._lock:
            self.jobs = [job for job in self.jobs if job.state not in done]
        self._notify()
        return False

    # ------------------------------------------------------------------
    # Worker
    # ------------------------------------------------------------------
    def _label_from_url(self, url: str) -> str:
        try:
            host = urlparse(url).hostname
        except Exception:
            host = None
        return host or url or "YouTube"

    def _inspect_line(self, job: YoutubeDownloadJob, line: str):
        target_path = extract_target_path(line)
        if target_path:
            job.target_file = target_path
            # Tant que after_move n'a pas parlé, c'est la meilleure piste
            # pour la taille Mo (fichier ou ``.part``).
            if not job.final_file or not os.path.isfile(job.final_file):
                job.final_file = target_path
            self._log(job, f"Cible yt-dlp : {target_path}")
            self._notify()
            return

        final_path = extract_final_path(line)
        if final_path:
            job.final_file = final_path
            job.target_file = job.target_file or final_path
            self._log(job, f"Fichier final détecté : {final_path}")
            self._notify()
            return

        parsed = parse_download_progress(line)
        if parsed:
            percent, rest = parsed
            job.progress = f"{percent} {rest}".strip()
            self._notify()

    def _run_ytdlp(self, job: YoutubeDownloadJob, cmd):
        """Lance yt-dlp. Retourne ``(None, [])`` si annulé avant Popen."""
        creationflags = 0
        if sys.platform == "win32":
            creationflags = getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0)

        with self._lock:
            if job.cancel_requested:
                return None, []
            process = subprocess.Popen(
                cmd,
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
                bufsize=1,
                creationflags=creationflags,
                start_new_session=(sys.platform != "win32"),
            )
            job.process = process

        captured = []
        try:
            for line in process.stdout:
                clean = line.rstrip()
                if not clean:
                    continue
                captured.append(clean)
                self._log(job, clean)
                self._inspect_line(job, clean)

            process.wait()
            return process.returncode, captured
        finally:
            with self._lock:
                if job.process is process:
                    job.process = None

    def _retry_with_forced_cookies(self, job: YoutubeDownloadJob, url, captured):
        if job.cancel_requested:
            return None
        if not is_bot_check_error("\n".join(captured)):
            return None
        candidates = cookie_retry_candidates(limit=1)
        if not candidates:
            self._log(
                job,
                "[Cookies] Blocage anti-robot YouTube — aucun navigateur "
                "compatible (Firefox, Chrome, Edge…) n’a été détecté : "
                "effectue la vérification dans ton navigateur puis "
                "sélectionne-le dans « Outils → Dépendances → Session YouTube ».",
            )
            return None
        browser = candidates[0]
        if not youtube_cookie_args(url, browser):
            return None
        self._log(
            job,
            f"[Cookies] Blocage anti-robot YouTube — relance avec les "
            f"cookies de {browser}.",
        )
        self._session.set_browser(browser)
        return browser

    def _download_worker(self, job: YoutubeDownloadJob):
        started_at = time.time()
        job.recording_start = started_at
        job.state = YoutubeDownloadState.TELECHARGEMENT
        job.health = "en cours"
        job.last_health_report = "Enregistrement en cours."
        self._notify()

        tools = self._tools()
        cookies_used = bool(
            youtube_cookie_args(job.url, self._session.cookies_browser)
        )
        cmd = build_ytdlp_command(job.url, job.folder, job.config, tools)

        self._log(job, "")
        self._log(job, "Commande yt-dlp :")
        self._log(job, " ".join(cmd))

        try:
            returncode, captured = self._run_ytdlp(job, cmd)

            if (
                returncode is not None
                and returncode != 0
                and not job.cancel_requested
                and not cookies_used
            ):
                forced_browser = self._retry_with_forced_cookies(
                    job, job.url, captured
                )
                if forced_browser:
                    cmd = build_ytdlp_command(
                        job.url,
                        job.folder,
                        job.config,
                        tools,
                        cookies_browser=forced_browser,
                    )
                    self._log(job, "Commande yt-dlp (avec cookies forcés) :")
                    self._log(job, " ".join(cmd))
                    returncode, captured = self._run_ytdlp(job, cmd)

            # Dernier recours seulement : le chemin vient normalement de
            # before_dl / after_move (--print).
            if not job.final_file or not os.path.isfile(job.final_file):
                detected = find_recent_media_file(
                    job.folder,
                    started_at,
                    exclude_paths=self._claimed_paths(except_job=job),
                )
                if detected:
                    job.final_file = detected

            has_final = bool(job.final_file and os.path.isfile(job.final_file))
            label = job.source_label

            if job.cancel_requested or returncode is None:
                job.state = YoutubeDownloadState.ANNULE
                if has_final:
                    job.health = "partiel conservé"
                    job.last_health_report = (
                        f"Live {label} arrêté proprement et conservé."
                    )
                    self._log(
                        job,
                        f"Live {label} arrêté et conservé : {job.final_file}",
                    )
                    if not self._mute_cancel_alerts:
                        self._alert(
                            f"Enregistrement {label} arrêté",
                            f"Le fichier a été finalisé et conservé :\n{job.final_file}",
                            "info",
                        )
                else:
                    partial = ""
                    if job.target_file:
                        candidate = job.target_file + ".part"
                        if os.path.isfile(candidate):
                            partial = candidate
                    if not partial:
                        partial = find_recent_partial_file(
                            job.folder,
                            started_at,
                            exclude_paths=self._claimed_paths(except_job=job),
                        )
                    message = "Le téléchargement a été arrêté avant sa finalisation."
                    if partial:
                        message += f"\n\nFichier partiel conservé :\n{partial}"
                    job.health = "incomplet"
                    job.last_health_report = message
                    job.error = message
                    self._log(job, message)
                    if not self._mute_cancel_alerts:
                        self._alert("Téléchargement interrompu", message, "warning")

            elif returncode == 0 and has_final:
                job.state = YoutubeDownloadState.TERMINE
                job.health = "OK"
                job.progress = "100%"
                job.last_health_report = f"Téléchargement {label} terminé."
                self._log(
                    job,
                    f"Téléchargement {label} terminé : {job.final_file}",
                )
                self._alert(
                    "Téléchargement terminé",
                    f"Fichier final :\n{job.final_file}",
                    "info",
                )

            elif returncode == 0:
                job.state = YoutubeDownloadState.ERREUR
                job.health = "à vérifier"
                job.error = "fichier final non localisé"
                job.last_health_report = job.error
                self._log(
                    job,
                    "yt-dlp a terminé, mais le fichier final n’a pas pu être localisé.",
                )

            else:
                job.state = YoutubeDownloadState.ERREUR
                job.health = "problème détecté"
                job.error = f"yt-dlp : code {returncode}"
                job.last_health_report = f"Échec yt-dlp — code {returncode}."
                self._log(job, f"yt-dlp s’est arrêté avec le code {returncode}.")
                self._alert(
                    f"Téléchargement {label} impossible",
                    "yt-dlp a rencontré une erreur. Consulte les logs de KageStream.",
                    "error",
                )

        except Exception as e:
            with self._lock:
                job.process = None
            job.state = YoutubeDownloadState.ERREUR
            job.health = "problème détecté"
            job.error = str(e)
            job.last_health_report = f"Erreur yt-dlp : {e}"
            self._log(job, f"Erreur yt-dlp : {e}")
            self._alert(f"Erreur {job.source_label}", str(e), "error")

        finally:
            with self._lock:
                job.process = None
            if job.state in ACTIVE_STATES:
                job.state = (
                    YoutubeDownloadState.ANNULE
                    if job.cancel_requested
                    else YoutubeDownloadState.ERREUR
                )
            if self._mute_cancel_alerts and not self.has_active():
                self._mute_cancel_alerts = False
            self._notify()
