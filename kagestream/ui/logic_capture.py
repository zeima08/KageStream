"""Lancement, suivi et arrêt des captures, programmation horaire."""

import os
import time
from datetime import datetime

import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, GLib

from kagestream.utils.paths import open_folder
from kagestream.media.ytdlp import (
    is_replay_site_url,
)
from kagestream.media.sources import SourceTools
from kagestream.download.manager import DownloadTools
from kagestream.capture.schedule import next_occurrence, parse_time_of_day




class CaptureLogicMixin:
    def capture_tools(self):
        """Contexte d'outils fourni au CaptureManager — aucun widget GTK n'y
        transite, et les chemins sont relus à chaque appel après une
        installation de dépendance."""
        return SourceTools(
            streamlink=self.streamlink,
            ffmpeg=self.ffmpeg,
            ffprobe=self.ffprobe,
            streamlink_version=self.streamlink_version,
            log_callback=self.log_text,
        )

    def download_tools(self):
        return DownloadTools(
            ytdlp=self.ytdlp,
            ffmpeg=self.ffmpeg,
            aria2c=self.aria2c,
            javascript_runtime_name=self.javascript_runtime_name,
            javascript_runtime_path=self.javascript_runtime_path,
            cookies_browser=self.youtube_session.cookies_browser,
            log_callback=self.log_text,
            browser_forcer=self.youtube_session.set_browser,
        )

    def schedule_button_clicked(self, button):
        url = self.url_entry.get_text().strip()
        if not url:
            self.show_message(
                "Lien manquant",
                "Colle un lien Streamlink, IPTV ou FFmpeg avant de programmer l’enregistrement.",
                Gtk.MessageType.WARNING
            )
            return

        start_time = parse_time_of_day(self.schedule_start_entry.get_text())
        end_time = parse_time_of_day(self.schedule_end_entry.get_text())

        if not start_time or not end_time:
            self.show_message(
                "Heures invalides",
                "Utilise le format HH:MM ou HH:MM:SS pour l’heure de début et l’heure de fin.",
                Gtk.MessageType.ERROR
            )
            return

        now = datetime.now()
        start_at = next_occurrence(start_time, now)
        end_at = next_occurrence(end_time, start_at)

        quality = self.quality.get_active_text() or "best"
        twitch_preference = self.twitch_codec_preference.get_active_id() or "h264"
        profile = self.stream_profile.get_active_id() or "copy"
        fmt = self.current_output_format()
        filename = self.safe_filename("stream")
        folder = self.current_folder()

        self.capture_manager.schedule_capture(
            start_at, end_at, url, quality, twitch_preference, profile, fmt, filename, folder
        )

        self.log_text(f"[INFO] Programmation enregistrée — début {start_at}, fin {end_at}")
        self.show_message(
            "Programmation enregistrée",
            f"Début : {start_at.strftime('%Y-%m-%d %H:%M:%S')}\n"
            f"Fin : {end_at.strftime('%Y-%m-%d %H:%M:%S')}\n\n"
            "Suis-la depuis l’onglet « Captures » — d’autres captures ou "
            "programmations peuvent être ajoutées sans attendre celle-ci.",
            Gtk.MessageType.INFO
        )

    def start_recording(self, button):
        context = self.active_context()
        if context not in ("stream", "youtube"):
            return

        if context == "stream":
            url = self.url_entry.get_text().strip()
            if is_replay_site_url(url):
                # Les replays ne s'enregistrent pas comme un flux : basculer
                # vers la page YouTube, qui les télécharge avec yt-dlp.
                self.adopt_url_on_youtube_page(url)
                self.show_message(
                    "Replay détecté",
                    "Ce lien se télécharge avec yt-dlp depuis la page YouTube — "
                    "KageStream y a basculé. Relance le test ou le téléchargement "
                    "depuis cette page.",
                    Gtk.MessageType.INFO
                )
                return
            self.start_new_capture()
            return

        url = self.current_url_entry().get_text().strip()

        if not url:
            self.show_message("Lien manquant", "Colle un lien avant de lancer l’enregistrement.", Gtk.MessageType.WARNING)
            return

        self.check_dependencies(silent=True)

        source_mode = self.current_source_mode()

        if not self.ytdlp:
            self.show_message(
                "yt-dlp introuvable",
                "Ouvre « Outils → Dépendances et mises à jour », puis installe yt-dlp directement. "
                "Aucun paquet Arch n’est nécessaire.",
                Gtk.MessageType.ERROR
            )
            return

        if not self.ffmpeg:
            self.show_message(
                "FFmpeg introuvable",
                "FFmpeg est nécessaire pour réunir la vidéo et l’audio YouTube en haute qualité. "
                "Tu peux l’installer depuis « Outils » sans passer par pacman.",
                Gtk.MessageType.ERROR
            )
            return

        if self.is_youtube_url(url) and not self.javascript_runtime_path:
            self.show_message(
                "Moteur JavaScript introuvable",
                "Deno ou Node est nécessaire pour obtenir toutes les qualités YouTube. "
                "KageStream bloque le téléchargement afin d’éviter une vidéo limitée à 360p. "
                "Utilise l’onglet « Outils » pour installer Deno directement.",
                Gtk.MessageType.ERROR
            )
            return

        folder = self.current_folder()
        config = self.get_youtube_config(source_mode)
        source_label = self.source_site_label(url)

        self.set_status(f"{source_label} — analyse et préparation...")
        self.youtube_download_manager.start_download(
            url, folder, config, source_label=source_label
        )
        # Les contrôles / stats suivent les jobs via le listener du manager.
        self.refresh_youtube_download_ui()

    def start_new_capture(self):
        url = self.url_entry.get_text().strip()
        if not url:
            self.show_message("Lien manquant", "Colle un lien avant de lancer l’enregistrement.", Gtk.MessageType.WARNING)
            return

        self.check_dependencies(silent=True)

        fmt = self.current_output_format()
        profile = self.stream_profile.get_active_id() or "copy"

        if not self.streamlink and not self.ffmpeg:
            self.show_message(
                "Moteur d’enregistrement introuvable",
                "Ouvre l’onglet « Outils » puis installe Streamlink ou FFmpeg directement.",
                Gtk.MessageType.ERROR
            )
            return

        if (fmt != "ts" or profile != "copy") and not self.ffmpeg:
            self.show_message(
                "FFmpeg introuvable",
                "FFmpeg est nécessaire pour le remux ou la conversion. "
                "Tu peux l’installer depuis l’onglet « Outils ».",
                Gtk.MessageType.ERROR
            )
            return

        quality = self.quality.get_active_text() or "best"
        twitch_preference = self.twitch_codec_preference.get_active_id() or "h264"
        filename = self.safe_filename("stream")
        folder = self.current_folder()

        self.capture_manager.start_capture(
            url, quality, twitch_preference, profile, fmt, filename, folder
        )

        self.url_entry.set_text("")
        self.filename.set_text("")
        self.stack.set_visible_child_name("captures")

    def set_health(self, state, message=None):
        self.stream_health = state
        text = f"Santé : {state}"
        if message:
            text += f" — {message}"
        self._show_transfer_status(True)
        GLib.idle_add(self.health_label.set_text, text)

    def _show_transfer_status(self, visible):
        """Affiche ou masque la ligne durée/taille/santé de la page YouTube —
        elle n'a de sens que pendant un téléchargement."""
        for name in ("stats", "health_label"):
            widget = getattr(self, name, None)
            if widget is None:
                continue
            if visible:
                widget.show()
            else:
                widget.hide()

    @staticmethod
    def _youtube_job_size_mb(job):
        """Taille Mo : fichier final, cible before_dl, ou ``.part`` en cours."""
        candidates = []
        if job.final_file:
            candidates.append(job.final_file)
        if job.target_file:
            candidates.append(job.target_file)
            candidates.append(job.target_file + ".part")
        for path in candidates:
            if path and os.path.isfile(path):
                try:
                    return os.path.getsize(path) / 1024 / 1024
                except OSError:
                    continue
        return 0.0

    def refresh_youtube_download_ui(self):
        """Met à jour stats / santé / boutons d'après YoutubeDownloadManager."""
        manager = self.youtube_download_manager
        active = manager.latest_active()
        latest = active or manager.latest_job()

        if active is not None:
            self._show_transfer_status(True)
            elapsed = (
                int(time.time() - active.recording_start)
                if active.recording_start else 0
            )
            h = elapsed // 3600
            m = (elapsed % 3600) // 60
            s = elapsed % 60
            progress = active.progress or "préparation…"
            n_active = len(manager.active_jobs())
            prefix = f"{n_active}× " if n_active > 1 else ""
            size_mb = self._youtube_job_size_mb(active)
            self.stats.set_text(
                f"{prefix}{h:02d}:{m:02d}:{s:02d} · {progress} · {size_mb:.1f} Mo"
            )
            if active.health:
                detail = active.last_health_report or ""
                text = f"Santé : {active.health}"
                if detail and detail != "Enregistrement en cours.":
                    text += f" — {detail}"
                self.health_label.set_text(text)
            self.stream_health = active.health or self.stream_health
            self.last_health_report = (
                active.last_health_report or self.last_health_report
            )
            status_progress = active.progress or "préparation…"
            self.set_status(
                f"{active.source_label} — téléchargement : {status_progress}"
            )
            if hasattr(self, "open_folder_button"):
                self.open_folder_button.set_sensitive(False)
        else:
            self._show_transfer_status(False)
            if hasattr(self, "open_folder_button"):
                self.open_folder_button.set_sensitive(True)
            if latest is not None and latest.health:
                self.stream_health = latest.health
                self.last_health_report = (
                    latest.last_health_report or self.last_health_report
                )
            self.set_status("Prêt.")

        self.refresh_action_buttons()
        return False

    def stop_recording(self, button):
        if not self.youtube_download_manager.has_active():
            return

        n = len(self.youtube_download_manager.active_jobs())
        dialog = Gtk.MessageDialog(
            transient_for=self,
            flags=0,
            message_type=Gtk.MessageType.QUESTION,
            buttons=Gtk.ButtonsType.YES_NO,
            text=(
                "Arrêter les téléchargements ?"
                if n > 1
                else "Arrêter l’enregistrement ?"
            ),
        )
        dialog.format_secondary_text(
            "KageStream demandera à yt-dlp de finaliser proprement "
            "le fichier déjà téléchargé"
            + (" pour chaque job actif." if n > 1 else ".")
        )

        response = dialog.run()
        dialog.destroy()

        if response == Gtk.ResponseType.YES:
            self.log_text("Arrêt demandé par l’utilisateur.")
            self.youtube_download_manager.cancel_all()

    def open_current_folder(self, button):
        job = (
            self.youtube_download_manager.latest_active()
            or self.youtube_download_manager.latest_job()
        )
        target = self.current_folder()
        if job is not None:
            for path in (job.final_file, job.target_file):
                if path and (os.path.isfile(path) or os.path.isdir(path)):
                    target = path
                    break
            else:
                if job.folder:
                    target = job.folder
        open_folder(target)
