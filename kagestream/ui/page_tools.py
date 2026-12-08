"""Pages Outils : Dépendances (dont la session YouTube), Diagnostic, Logs."""

import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, GLib

from kagestream.ui.widgets import (
    button,
    muted_label,
    page_container,
    section,
)
from kagestream.youtube_session import YouTubeSession


class ToolsPages:
    """Construit et possède les trois pages Outils du Gtk.Stack.

    Dépendances injectées (pas de fouille dans ``self`` de la fenêtre) :
    le stack, les callbacks Diagnostic / Mises à jour, et la
    ``YouTubeSession``. Le journal technique est exposé via ``self.log``.
    """

    def __init__(self, stack, show_update_checker, show_diagnostic, youtube_session: YouTubeSession):
        self.stack = stack
        self.show_update_checker = show_update_checker
        self.show_diagnostic = show_diagnostic
        self.youtube_session = youtube_session

        self.log = None
        self.update_button = None
        self.diagnostic_button = None
        self._browser_combo = None
        self._applying_session_to_combo = False
        self._build()

    def _build(self):
        """Construit les pages une fois (appelé depuis ``__init__`` uniquement)."""
        self._build_dependencies_page()
        self._build_diagnostic_page()
        self._build_journal_page()
        self.youtube_session.add_listener(self._on_session_browser_changed)
        # Aligner le combo sur l'état courant (au cas où la session a déjà
        # été forcée avant la construction de l'UI).
        self._apply_combo()

    def _build_dependencies_page(self):
        outer, content = page_container(
            "Dépendances",
            "Contrôle les versions détectées ou installe directement yt-dlp, Deno, "
            "Streamlink, FFmpeg et FFprobe, sans gestionnaire de paquets.",
        )

        install_card = section("Installation et mises à jour")
        self.update_button = button(
            "Ouvrir les mises à jour", self.show_update_checker, primary=True,
            tooltip="Vérifie les versions disponibles et propose les installations.",
        )
        install_card.pack_start(self.update_button, False, False, 0)
        content.pack_start(install_card, False, False, 0)

        session_card = section("Session YouTube")
        session_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        session_label = Gtk.Label(label="_Navigateur", xalign=0)
        session_label.set_use_underline(True)

        combo = Gtk.ComboBoxText()
        combo.append("none", "Sans cookies (par défaut)")
        for browser, label in (
            ("firefox", "Firefox"), ("chrome", "Chrome"),
            ("chromium", "Chromium"), ("brave", "Brave"),
            ("edge", "Edge"), ("vivaldi", "Vivaldi"), ("opera", "Opera"),
        ):
            combo.append(browser, label)
        combo.set_active_id("none")
        combo.connect("changed", self._on_browser_combo_changed)
        session_label.set_mnemonic_widget(combo)
        self._browser_combo = combo

        session_row.pack_start(session_label, False, False, 0)
        session_row.pack_start(combo, False, False, 0)
        session_card.pack_start(session_row, False, False, 0)
        session_card.pack_start(
            muted_label(
                "Si YouTube demande une vérification, ouvre la vidéo dans ton navigateur, "
                "effectue la vérification puis sélectionne ce navigateur ici. KageStream lit "
                "ses cookies pour les vidéos, lives et YouTube Music. Ce choix reste actif "
                "jusqu’à la fermeture — et les cookies sont aussi tentés automatiquement "
                "quand YouTube bloque un téléchargement."
            ),
            False, False, 0,
        )
        content.pack_start(session_card, False, False, 0)
        self.stack.add_titled(outer, "tools_deps", "Dépendances")

    def _build_diagnostic_page(self):
        outer, content = page_container(
            "Diagnostic",
            "Résumé des outils détectés : Streamlink, FFmpeg, FFprobe, yt-dlp et moteur JavaScript.",
        )
        diag_card = section("État de l’installation")
        self.diagnostic_button = button(
            "Ouvrir le diagnostic", self.show_diagnostic, primary=True,
            tooltip="Affiche les versions et le dernier rapport de santé enregistré.",
        )
        diag_card.pack_start(self.diagnostic_button, False, False, 0)
        content.pack_start(diag_card, False, False, 0)
        self.stack.add_titled(outer, "tools_diag", "Diagnostic")

    def _build_journal_page(self):
        outer, content = page_container(
            "Journal technique",
            "Commandes exécutées et erreurs détaillées. Limité aux 5 000 dernières lignes.",
            scrollable=False,
        )
        self.log = Gtk.TextView()
        self.log.set_editable(False)
        self.log.set_monospace(True)
        self.log.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)

        log_scroll = Gtk.ScrolledWindow()
        log_scroll.set_policy(Gtk.PolicyType.AUTOMATIC, Gtk.PolicyType.AUTOMATIC)
        log_scroll.set_hexpand(True)
        log_scroll.set_vexpand(True)
        log_scroll.add(self.log)
        content.pack_start(log_scroll, True, True, 0)
        self.stack.add_titled(outer, "tools_logs", "Journal")

    def _on_browser_combo_changed(self, combo):
        if self._applying_session_to_combo:
            return
        browser = combo.get_active_id()
        self.youtube_session.set_browser(None if browser == "none" else browser)

    def _on_session_browser_changed(self, _browser):
        """Écouteur de session : peut arriver hors thread GTK → idle_add."""
        GLib.idle_add(self._apply_combo)

    def _apply_combo(self):
        """Applique l'état *actuel* de la session au combo.

        On relit ``cookies_browser`` ici (et non la valeur capturée au moment
        de l'idle_add) : si deux idle_add se réordonnent (chrome puis
        firefox), le combo affiche quand même l'état courant. Le drapeau
        ``_applying_session_to_combo`` empêche ``changed`` de renvoyer une
        valeur périmée via ``set_browser``.
        """
        combo = self._browser_combo
        if combo is None:
            return False
        browser = self.youtube_session.cookies_browser
        self._applying_session_to_combo = True
        try:
            combo.set_active_id(browser or "none")
        finally:
            self._applying_session_to_combo = False
        return False
