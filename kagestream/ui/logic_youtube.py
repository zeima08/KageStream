"""Configuration UI YouTube et fournisseur d'outils yt-dlp pour le manager."""

from kagestream.utils.filenames import sanitize_filename
from kagestream.media.ytdlp_command import (
    YtdlpTools,
    build_ytdlp_command,
    youtube_output_template,
)


class YoutubeJobMixin:
    def get_youtube_config(self, source_mode):
        return {
            "source_mode": source_mode,
            "resolution": self.youtube_resolution.get_active_id() or "best",
            "container": self.youtube_container.get_active_id() or "mkv",
            "subtitles": self.youtube_subtitles.get_active_id() or "none",
            "auto_subs": self.youtube_auto_subs.get_active(),
            "embed_subs": self.youtube_embed_subs.get_active(),
            "embed_metadata": self.youtube_embed_metadata.get_active(),
            "embed_thumbnail": self.youtube_embed_thumbnail.get_active(),
            "write_infojson": self.youtube_write_infojson.get_active(),
            "filename": sanitize_filename(self.youtube_filename.get_text().strip()),
        }

    def youtube_output_template(self, folder, filename, is_playlist=False):
        return youtube_output_template(folder, filename, is_playlist)

    def build_ytdlp_command(self, url, folder, config, cookies_browser=None):
        return build_ytdlp_command(url, folder, config, self.ytdlp_tools(), cookies_browser)

    def ytdlp_tools(self):
        """Contexte d'outils fourni au YoutubeDownloadManager."""
        return YtdlpTools(
            ytdlp=self.ytdlp,
            ffmpeg=self.ffmpeg,
            aria2c=self.aria2c,
            javascript_runtime_name=self.javascript_runtime_name,
            javascript_runtime_path=self.javascript_runtime_path,
            cookies_browser=self.youtube_session.cookies_browser,
            auto_only_codes=self.youtube_auto_only_codes,
        )
