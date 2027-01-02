use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::Serialize;

use crate::headers::{
    HttpHeader, effective_headers, effective_headers_with_auto, ffmpeg_http_options,
    streamlink_http_args,
};
use crate::process::run_command_separate;

#[derive(Debug, Clone, Default)]
pub struct Tools {
    pub streamlink: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
    pub ffprobe: Option<PathBuf>,
    pub streamlink_version: String,
    pub ytdlp: Option<PathBuf>,
    pub ytdlp_version: String,
    pub aria2c: Option<PathBuf>,
    pub javascript_runtime_name: Option<String>,
    pub javascript_runtime_path: Option<PathBuf>,
}

impl Tools {
    pub fn discover() -> Self {
        let streamlink = find_tool("streamlink", "KAGESTREAM_STREAMLINK");
        let streamlink_version = streamlink
            .as_ref()
            .and_then(|path| version_of(path, &["--version"]))
            .unwrap_or_default();
        let ytdlp = find_tool("yt-dlp", "KAGESTREAM_YTDLP");
        let ytdlp_version = ytdlp
            .as_ref()
            .and_then(|path| version_of(path, &["--version"]))
            .unwrap_or_default();
        let (javascript_runtime_name, javascript_runtime_path) = find_javascript_runtime();
        Self {
            streamlink,
            ffmpeg: find_tool("ffmpeg", "KAGESTREAM_FFMPEG"),
            ffprobe: find_tool("ffprobe", "KAGESTREAM_FFPROBE"),
            streamlink_version,
            ytdlp,
            ytdlp_version,
            aria2c: find_tool("aria2c", "KAGESTREAM_ARIA2C"),
            javascript_runtime_name,
            javascript_runtime_path,
        }
    }

    pub fn ffmpeg_path(&self) -> Option<&Path> {
        self.ffmpeg.as_deref()
    }
}

pub(crate) fn find_tool(name: &str, env_override: &str) -> Option<PathBuf> {
    if let Some(path) = env::var_os(env_override) {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }

    let executable_names: Vec<String> = if cfg!(windows) {
        vec![format!("{name}.exe"), format!("{name}.cmd")]
    } else {
        vec![name.to_string()]
    };

    let mut directories: Vec<PathBuf> = Vec::new();
    if let Some(user_bin) = user_bin_dir() {
        directories.push(user_bin);
    }
    if let Ok(executable) = env::current_exe()
        && let Some(directory) = executable.parent()
    {
        directories.push(directory.join("bin"));
    }
    directories.extend(
        env::var_os("PATH")
            .map(|path| env::split_paths(&path).collect::<Vec<_>>())
            .unwrap_or_default(),
    );
    if cfg!(target_os = "macos") {
        directories.push(PathBuf::from("/opt/homebrew/bin"));
        directories.push(PathBuf::from("/usr/local/bin"));
    }

    for directory in directories {
        for executable in &executable_names {
            let candidate = directory.join(executable);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

pub(crate) fn find_program(name: &str) -> Option<PathBuf> {
    find_tool(name, "")
}

fn find_javascript_runtime() -> (Option<String>, Option<PathBuf>) {
    let candidates = [
        ("deno", ["deno", "deno"]),
        ("node", ["node", "nodejs"]),
        ("quickjs", ["qjs", "quickjs"]),
        ("bun", ["bun", "bun"]),
    ];
    for (runtime_name, binaries) in candidates {
        for binary in binaries {
            let env_override = format!(
                "KAGESTREAM_{}",
                binary.to_ascii_uppercase().replace('-', "_")
            );
            if let Some(path) = find_tool(binary, &env_override) {
                return (Some(runtime_name.to_string()), Some(path));
            }
        }
    }
    (None, None)
}

fn user_data_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        let base = env::var_os("LOCALAPPDATA")
            .or_else(|| env::var_os("APPDATA"))
            .map(PathBuf::from)
            .or_else(|| {
                env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("AppData/Local"))
            })?;
        Some(base.join("KageStream"))
    } else if cfg!(target_os = "macos") {
        let home = env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join("Library/Application Support")
                .join("KageStream"),
        )
    } else {
        let base = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))?;
        Some(base.join("KageStream"))
    }
}

pub fn user_bin_dir() -> Option<PathBuf> {
    if let Some(directory) = env::var_os("KAGESTREAM_TOOL_DIR") {
        return Some(PathBuf::from(directory));
    }
    user_data_dir().map(|directory| directory.join("bin"))
}

fn version_of(path: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new(path)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .output()
        .ok()?;
    let line = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or_default()
        .trim()
        .to_string();
    if line.is_empty() { None } else { Some(line) }
}

pub fn is_twitch_url(url: &str) -> bool {
    let Some(rest) = url.split_once("://").map(|(_, rest)| rest) else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let host = authority
        .rsplit_once('@')
        .map(|(_, host)| host)
        .unwrap_or(authority);
    let host = host.split(':').next().unwrap_or(host).to_ascii_lowercase();
    host == "twitch.tv" || host.ends_with(".twitch.tv")
}

pub fn is_youtube_url(url: &str) -> bool {
    let Some(rest) = url.split_once("://").map(|(_, rest)| rest) else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let host = authority
        .rsplit_once('@')
        .map(|(_, host)| host)
        .unwrap_or(authority);
    let host = host.split(':').next().unwrap_or(host).to_ascii_lowercase();
    ["youtube.com", "youtu.be", "youtube-nocookie.com"]
        .iter()
        .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
}

fn version_tuple(version: &str) -> (u32, u32) {
    let mut parts = version
        .trim_start_matches(|character: char| !character.is_ascii_digit())
        .split('.')
        .map(|part| {
            part.chars()
                .take_while(|character| character.is_ascii_digit())
                .collect::<String>()
                .parse::<u32>()
                .unwrap_or(0)
        });
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0))
}

/// Options de codec Twitch (Streamlink 8+). Les autres plateformes gardent le
/// codec d'origine.
pub fn streamlink_codec_args(url: &str, preference: &str, streamlink_version: &str) -> Vec<String> {
    if !is_twitch_url(url)
        || (!streamlink_version.is_empty() && version_tuple(streamlink_version) < (8, 0))
    {
        return Vec::new();
    }
    let codecs = match preference {
        "av1" => "h264,av1",
        "all" => "h264,h265,av1",
        _ => "h264",
    };
    vec!["--twitch-supported-codecs".into(), codecs.into()]
}

pub fn streamlink_can_handle_url(streamlink: Option<&Path>, url: &str) -> bool {
    let Some(streamlink) = streamlink else {
        return false;
    };
    let output = Command::new(streamlink)
        .args(["--can-handle-url", url])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    matches!(output, Ok(status) if status.success())
}

#[derive(Debug, Clone)]
pub struct SourceDetection {
    pub backend: Option<&'static str>,
    pub details: String,
    pub headers: Vec<HttpHeader>,
    pub auto_headers: bool,
}

/// Teste réellement les moteurs disponibles, d'abord avec les en-têtes
/// demandés, puis avec un profil navigateur si la source les refuse.
pub fn detect_capture_source(
    tools: &Tools,
    url: &str,
    quality: &str,
    preference: &str,
    custom_headers: &[HttpHeader],
) -> SourceDetection {
    let base_headers = effective_headers(url, custom_headers);
    let auto_headers = effective_headers_with_auto(url, custom_headers);
    let mut profiles = vec![(false, base_headers)];
    if auto_headers != profiles[0].1 {
        profiles.push((true, auto_headers));
    }

    let streamlink_supported = streamlink_can_handle_url(tools.streamlink.as_deref(), url);
    let mut attempts = Vec::new();

    if streamlink_supported {
        for (auto, headers) in &profiles {
            match probe_streamlink_source(tools, url, quality, preference, headers) {
                Ok(details) => {
                    return SourceDetection {
                        backend: Some("Streamlink"),
                        details,
                        headers: headers.clone(),
                        auto_headers: *auto,
                    };
                }
                Err(error) => attempts.push(attempt_message("Streamlink", *auto, &error)),
            }
        }
    }

    for (auto, headers) in &profiles {
        if tools.ffmpeg.is_none() {
            break;
        }
        let (valid, details) = probe_direct_source(
            tools.ffmpeg.as_deref(),
            tools.ffprobe.as_deref(),
            url,
            headers,
        );
        if valid {
            return SourceDetection {
                backend: Some("FFmpeg direct"),
                details,
                headers: headers.clone(),
                auto_headers: *auto,
            };
        }
        attempts.push(attempt_message("FFmpeg direct", *auto, &details));
    }

    if attempts.is_empty() {
        attempts.push("aucun moteur de capture disponible (Streamlink / FFmpeg)".into());
    }
    SourceDetection {
        backend: None,
        details: attempts.join(" | "),
        headers: profiles.remove(0).1,
        auto_headers: false,
    }
}

fn attempt_message(backend: &str, auto_headers: bool, details: &str) -> String {
    if auto_headers {
        format!("{backend} (en-têtes automatiques) : {details}")
    } else {
        format!("{backend} : {details}")
    }
}

fn probe_streamlink_source(
    tools: &Tools,
    url: &str,
    quality: &str,
    preference: &str,
    headers: &[HttpHeader],
) -> Result<String, String> {
    let program = tools
        .streamlink
        .as_ref()
        .ok_or_else(|| "Streamlink introuvable".to_string())?;
    let mut command = vec![program.display().to_string()];
    command.extend(streamlink_codec_args(
        url,
        preference,
        &tools.streamlink_version,
    ));
    command.extend(streamlink_http_args(url, headers));
    command.push("--stream-url".into());
    command.push(url.into());
    command.push(quality.into());

    let output = run_command_separate(&command, Duration::from_secs(30))
        .map_err(|error| format!("démarrage impossible : {error}"))?;
    if output.timed_out {
        return Err("délai dépassé lors de la résolution du flux".into());
    }
    if output.exit_code == 0 && !output.stdout.is_empty() {
        return Ok("flux résolu par Streamlink".into());
    }
    if streamlink_lists_streams(tools, url, preference, headers) {
        return Ok("flux listé par Streamlink".into());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = stderr
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .map(str::trim)
        .unwrap_or("flux indisponible");
    Err(detail.chars().take(200).collect())
}

fn streamlink_lists_streams(
    tools: &Tools,
    url: &str,
    preference: &str,
    headers: &[HttpHeader],
) -> bool {
    let Some(program) = tools.streamlink.as_ref() else {
        return false;
    };
    let mut command = vec![program.display().to_string()];
    command.extend(streamlink_codec_args(
        url,
        preference,
        &tools.streamlink_version,
    ));
    command.extend(streamlink_http_args(url, headers));
    command.push(url.into());
    let Ok(output) = run_command_separate(&command, Duration::from_secs(30)) else {
        return false;
    };
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output.exit_code == 0 && text.contains("Available streams:")
}

pub fn streamlink_record_command(
    tools: &Tools,
    url: &str,
    quality: &str,
    preference: &str,
    custom_headers: &[HttpHeader],
    audio_languages: &[String],
) -> Option<Vec<String>> {
    let program = tools.streamlink.as_ref()?;
    let mut command = vec![program.display().to_string()];
    command.extend(streamlink_codec_args(
        url,
        preference,
        &tools.streamlink_version,
    ));
    command.extend(crate::headers::streamlink_http_args(url, custom_headers));
    command.push("--hls-audio-select".into());
    command.push(hls_audio_select_value(audio_languages));
    command.push(url.into());
    command.push(quality.into());
    command.push("--stdout".into());
    Some(command)
}

pub fn hls_audio_select_value(audio_languages: &[String]) -> String {
    let languages: Vec<String> = audio_languages
        .iter()
        .map(|language| language.trim().to_string())
        .filter(|language| {
            !language.is_empty()
                && language
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || character == '-')
        })
        .collect();
    if languages.is_empty() {
        "*".into()
    } else {
        languages.join(",")
    }
}

pub fn stream_map_args(audio_indexes: &[u32]) -> Vec<String> {
    if audio_indexes.is_empty() {
        return vec!["-map".into(), "0".into()];
    }
    let mut args = vec!["-map".into(), "0:v:0?".into()];
    for index in audio_indexes {
        args.push("-map".into());
        args.push(format!("0:a:{index}"));
    }
    args.push("-map".into());
    args.push("0:s?".into());
    args
}

pub fn video_encode_args(bitrate_kbps: u32, preset: &str) -> Vec<String> {
    let bitrate = crate::model::normalize_video_bitrate(bitrate_kbps);
    vec![
        "-c:v".into(),
        "libx264".into(),
        "-preset".into(),
        preset.into(),
        "-b:v".into(),
        format!("{bitrate}k"),
        "-minrate".into(),
        format!("{bitrate}k"),
        "-maxrate".into(),
        format!("{bitrate}k"),
        "-bufsize".into(),
        format!("{bitrate}k"),
        "-x264-params".into(),
        "nal-hrd=cbr".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
    ]
}

pub fn ffmpeg_encode_stdin_command(
    tools: &Tools,
    bitrate_kbps: u32,
    output: &Path,
    audio_indexes: &[u32],
) -> Option<Vec<String>> {
    let ffmpeg = tools.ffmpeg.as_ref()?;
    let mut command = vec![
        ffmpeg.display().to_string(),
        "-y".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "warning".into(),
        "-i".into(),
        "pipe:0".into(),
    ];
    command.extend(stream_map_args(audio_indexes));
    command.extend(video_encode_args(bitrate_kbps, "veryfast"));
    command.extend([
        "-c:a".into(),
        "copy".into(),
        "-c:s".into(),
        "copy".into(),
        "-f".into(),
        "mpegts".into(),
        output.display().to_string(),
    ]);
    Some(command)
}

/// Vérifie qu'une URL est un média directement lisible par FFmpeg. La sonde
/// reprend exactement les en-têtes effectifs de l'enregistrement.
pub fn probe_direct_source(
    ffmpeg: Option<&Path>,
    ffprobe: Option<&Path>,
    url: &str,
    custom_headers: &[HttpHeader],
) -> (bool, String) {
    if ffmpeg.is_none() {
        return (
            false,
            "FFmpeg est nécessaire pour enregistrer un flux direct".into(),
        );
    }
    let (user_agent, headers) = ffmpeg_http_options(url, custom_headers);

    if let Some(ffprobe) = ffprobe {
        let mut command = Command::new(ffprobe);
        command.args([
            "-v",
            "error",
            "-extension_picky",
            "0",
            "-rw_timeout",
            "15000000",
            "-analyzeduration",
            "5000000",
            "-probesize",
            "5000000",
        ]);
        if let Some(user_agent) = &user_agent {
            command.args(["-user_agent", user_agent]);
        }
        if !headers.is_empty() {
            command.args(["-headers", &headers]);
        }
        command.args(["-show_entries", "format=format_name", "-of", "json", url]);
        if let Ok(output) = command
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .stdout(Stdio::piped())
            .output()
            && output.status.success()
        {
            let body = String::from_utf8_lossy(&output.stdout);
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) {
                let format_name = json
                    .pointer("/format/format_name")
                    .and_then(|value| value.as_str())
                    .unwrap_or("flux direct");
                return (true, format_name.to_string());
            }
        }
    }

    if let Some(ffmpeg) = ffmpeg {
        let mut command = Command::new(ffmpeg);
        command.args(["-v", "error", "-nostdin", "-rw_timeout", "15000000"]);
        if let Some(user_agent) = &user_agent {
            command.args(["-user_agent", user_agent]);
        }
        if !headers.is_empty() {
            command.args(["-headers", &headers]);
        }
        command.args([
            "-i",
            url,
            "-extension_picky",
            "0",
            "-t",
            "0.2",
            "-map",
            "0:v?",
            "-map",
            "0:a?",
            "-c",
            "copy",
            "-f",
            "null",
            "-",
        ]);
        if let Ok(output) = command
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .stdout(Stdio::piped())
            .output()
            && output.status.success()
        {
            return (true, "média direct reconnu par FFmpeg".into());
        }
    }

    (false, "aucun flux audio ou vidéo direct détecté".into())
}

pub fn ffmpeg_direct_record_command(
    tools: &Tools,
    url: &str,
    custom_headers: &[HttpHeader],
    output: &Path,
    bitrate_kbps: u32,
    audio_indexes: &[u32],
) -> Option<Vec<String>> {
    let ffmpeg = tools.ffmpeg.as_ref()?;
    let mut command = vec![
        ffmpeg.display().to_string(),
        "-y".into(),
        "-nostdin".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "warning".into(),
        "-rw_timeout".into(),
        "15000000".into(),
    ];
    if url.to_ascii_lowercase().starts_with("http://")
        || url.to_ascii_lowercase().starts_with("https://")
    {
        command.extend([
            "-reconnect".into(),
            "1".into(),
            "-reconnect_streamed".into(),
            "1".into(),
            "-reconnect_delay_max".into(),
            "5".into(),
        ]);
        let (user_agent, headers) = ffmpeg_http_options(url, custom_headers);
        if let Some(user_agent) = user_agent {
            command.extend(["-user_agent".into(), user_agent]);
        }
        if !headers.is_empty() {
            command.extend(["-headers".into(), headers]);
        }
    }
    command.extend([
        "-i".into(),
        url.into(),
        "-extension_picky".into(),
        "0".into(),
    ]);
    command.extend(stream_map_args(audio_indexes));
    command.extend(video_encode_args(bitrate_kbps, "veryfast"));
    command.extend([
        "-c:a".into(),
        "copy".into(),
        "-c:s".into(),
        "copy".into(),
        "-f".into(),
        "mpegts".into(),
        output.display().to_string(),
    ]);
    Some(command)
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AudioTrack {
    pub index: u32,
    pub language: String,
    pub label: String,
}

pub fn resolve_streamlink_url(
    tools: &Tools,
    url: &str,
    quality: &str,
    preference: &str,
    headers: &[HttpHeader],
) -> Option<String> {
    let program = tools.streamlink.as_ref()?;
    let mut command = vec![program.display().to_string()];
    command.extend(streamlink_codec_args(
        url,
        preference,
        &tools.streamlink_version,
    ));
    command.extend(streamlink_http_args(url, headers));
    command.push("--stream-url".into());
    command.push(url.into());
    command.push(quality.into());
    let output = run_command_separate(&command, Duration::from_secs(30)).ok()?;
    if output.timed_out || output.exit_code != 0 {
        return None;
    }
    let stream = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if stream.is_empty() {
        None
    } else {
        Some(stream)
    }
}

pub fn probe_audio_tracks(
    tools: &Tools,
    url: &str,
    backend: &str,
    quality: &str,
    preference: &str,
    headers: &[HttpHeader],
) -> Vec<AudioTrack> {
    if let Some(tracks) = probe_arte_audio_tracks(url, headers)
        && tracks.len() > 1
    {
        return unique_audio_languages(tracks);
    }
    let probe_url = if backend == "Streamlink" {
        resolve_streamlink_url(tools, url, quality, preference, headers)
            .unwrap_or_else(|| url.to_string())
    } else {
        url.to_string()
    };
    let mut tracks = probe_ffprobe_audio(tools.ffprobe.as_deref(), &probe_url, headers);
    if probe_url.contains(".m3u8") || url.contains(".m3u8") || backend == "Streamlink" {
        let playlist_tracks = fetch_hls_playlist(&probe_url, headers)
            .map(|text| audio_tracks_from_hls_playlist(&text))
            .unwrap_or_default();
        tracks = merge_audio_tracks(tracks, playlist_tracks);
        if tracks.len() <= 1
            && let Some(master) = parent_hls_master(&probe_url)
            && master != probe_url
            && let Some(text) = fetch_hls_playlist(&master, headers)
        {
            tracks = merge_audio_tracks(tracks, audio_tracks_from_hls_playlist(&text));
        }
    }
    unique_audio_languages(tracks)
}

fn unique_audio_languages(tracks: Vec<AudioTrack>) -> Vec<AudioTrack> {
    let mut unique = Vec::new();
    for track in tracks {
        let language = track.language.to_ascii_lowercase();
        if !language.is_empty()
            && language != "und"
            && unique.iter().any(|existing: &AudioTrack| {
                existing.language.eq_ignore_ascii_case(&track.language)
            })
        {
            continue;
        }
        unique.push(AudioTrack {
            index: unique.len() as u32,
            language: track.language,
            label: track.label,
        });
    }
    unique
}

fn arte_program_id(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    if !lower.contains("arte.tv/") {
        return None;
    }
    let marker = "/videos/";
    let start = lower.find(marker)? + marker.len();
    let id = url[start..]
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .trim();
    if id.is_empty() || id.eq_ignore_ascii_case("live") {
        None
    } else {
        Some(id.to_string())
    }
}

fn probe_arte_audio_tracks(url: &str, headers: &[HttpHeader]) -> Option<Vec<AudioTrack>> {
    let program_id = arte_program_id(url)?;
    let api = format!("https://api.arte.tv/api/player/v2/config/fr/{program_id}");
    let body = fetch_hls_playlist(&api, headers)?;
    let json: serde_json::Value = serde_json::from_str(&body).ok()?;
    let manifest = json
        .pointer("/data/attributes/streams/0/url")
        .and_then(|value| value.as_str())?;
    let playlist = fetch_hls_playlist(manifest, headers)?;
    let tracks = audio_tracks_from_hls_playlist(&playlist);
    if tracks.is_empty() {
        None
    } else {
        Some(tracks)
    }
}

fn merge_audio_tracks(primary: Vec<AudioTrack>, extra: Vec<AudioTrack>) -> Vec<AudioTrack> {
    if extra.len() > primary.len() || primary.is_empty() {
        extra
    } else {
        primary
    }
}

fn parent_hls_master(url: &str) -> Option<String> {
    let (base, _) = url.rsplit_once('/')?;
    Some(format!("{base}/index.m3u8"))
}

fn fetch_hls_playlist(url: &str, headers: &[HttpHeader]) -> Option<String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return std::fs::read_to_string(url).ok();
    }
    let mut command = Command::new("curl");
    command.args(["-fsSL", "--max-time", "15", "-A", "Mozilla/5.0"]);
    for header in headers {
        command.args(["-H", &format!("{}: {}", header.name, header.value)]);
    }
    command.arg(url);
    let output = command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

pub fn audio_tracks_from_hls_playlist(text: &str) -> Vec<AudioTrack> {
    let mut tracks = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if !line.starts_with("#EXT-X-MEDIA:") || !line.contains("TYPE=AUDIO") {
            continue;
        }
        let language = hls_attribute(line, "LANGUAGE").unwrap_or_default();
        let name = hls_attribute(line, "NAME").unwrap_or_else(|| {
            if language.is_empty() {
                format!("Piste {}", tracks.len() + 1)
            } else {
                language.clone()
            }
        });
        let label = if language.is_empty() {
            name.clone()
        } else {
            format!("{name} ({language})")
        };
        if tracks
            .iter()
            .any(|track: &AudioTrack| track.language == language && track.label == label)
        {
            continue;
        }
        tracks.push(AudioTrack {
            index: tracks.len() as u32,
            language,
            label,
        });
    }
    tracks
}

fn hls_attribute(line: &str, key: &str) -> Option<String> {
    let pattern = format!("{key}=");
    let start = line.find(&pattern)? + pattern.len();
    let rest = &line[start..];
    if let Some(stripped) = rest.strip_prefix('"') {
        let end = stripped.find('"')?;
        Some(stripped[..end].to_string())
    } else {
        Some(rest.split(',').next().unwrap_or(rest).trim().to_string())
    }
}

fn probe_ffprobe_audio(
    ffprobe: Option<&Path>,
    url: &str,
    headers: &[HttpHeader],
) -> Vec<AudioTrack> {
    let Some(ffprobe) = ffprobe else {
        return Vec::new();
    };
    let (user_agent, header_block) = ffmpeg_http_options(url, headers);
    let mut command = Command::new(ffprobe);
    command.args([
        "-v",
        "error",
        "-extension_picky",
        "0",
        "-rw_timeout",
        "15000000",
        "-analyzeduration",
        "5000000",
        "-probesize",
        "5000000",
        "-select_streams",
        "a",
        "-show_entries",
        "stream=index,codec_type:stream_tags=language,title,handler_name",
        "-of",
        "json",
    ]);
    if let Some(user_agent) = &user_agent {
        command.args(["-user_agent", user_agent]);
    }
    if !header_block.is_empty() {
        command.args(["-headers", &header_block]);
    }
    command.arg(url);
    let Ok(output) = command
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&output.stdout) else {
        return Vec::new();
    };
    let mut tracks = Vec::new();
    if let Some(streams) = json.get("streams").and_then(|value| value.as_array()) {
        for stream in streams {
            let language = stream
                .pointer("/tags/language")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let title = stream
                .pointer("/tags/title")
                .and_then(|value| value.as_str())
                .or_else(|| {
                    stream
                        .pointer("/tags/handler_name")
                        .and_then(|value| value.as_str())
                })
                .unwrap_or("")
                .trim()
                .to_string();
            let label = match (title.is_empty(), language.is_empty()) {
                (false, false) => format!("{title} ({language})"),
                (false, true) => title,
                (true, false) => format!("Audio {language}"),
                (true, true) => format!("Piste audio {}", tracks.len() + 1),
            };
            tracks.push(AudioTrack {
                index: tracks.len() as u32,
                language,
                label,
            });
        }
    }
    tracks
}

/// Attend qu'un fichier cesse d'être modifié (utilisé après l'arrêt d'une
/// capture).
pub fn wait_file_stable(path: &Path, stable_for: Duration, timeout: Duration) -> bool {
    let started = std::time::Instant::now();
    let mut last_size = std::fs::metadata(path)
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    let mut unchanged_since = std::time::Instant::now();
    while started.elapsed() < timeout {
        std::thread::sleep(Duration::from_millis(250));
        let size = std::fs::metadata(path)
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        if size != last_size {
            last_size = size;
            unchanged_since = std::time::Instant::now();
        } else if unchanged_since.elapsed() >= stable_for {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headers::HttpHeader;

    #[test]
    fn detects_twitch_hosts() {
        assert!(is_twitch_url("https://www.twitch.tv/zeima"));
        assert!(is_twitch_url("https://twitch.tv/zeima"));
        assert!(!is_twitch_url("https://twitch.tv.example.test/zeima"));
        assert!(!is_twitch_url("pas une url"));
    }

    #[test]
    fn codec_args_are_twitch_only() {
        assert!(streamlink_codec_args("https://example.test/live", "h264", "8.6.3").is_empty());
        assert_eq!(
            streamlink_codec_args("https://www.twitch.tv/zeima", "av1", "8.6.3"),
            vec!["--twitch-supported-codecs", "h264,av1"]
        );
        assert!(streamlink_codec_args("https://www.twitch.tv/zeima", "av1", "7.9.0").is_empty());
    }

    #[test]
    fn direct_recording_forwards_custom_headers_to_ffmpeg() {
        let tools = Tools {
            ffmpeg: Some(PathBuf::from("ffmpeg")),
            ..Tools::default()
        };
        let headers = vec![
            HttpHeader::new("Referer", "https://exemple.test/"),
            HttpHeader::new("User-Agent", "MonClient/1.0"),
        ];
        let command = ffmpeg_direct_record_command(
            &tools,
            "https://exemple.test/live",
            &headers,
            Path::new("sortie.ts"),
            12_000,
            &[],
        )
        .unwrap();
        let joined = command.join(" ");
        assert!(joined.contains("-user_agent MonClient/1.0"));
        assert!(joined.contains("-headers Accept: */*\r\nReferer: https://exemple.test/\r\n"));
        assert!(!joined.contains("curl/8.22.0"));
        assert!(joined.contains("-b:v 12000k"));
        assert!(!joined.contains("-c copy"));
    }

    #[test]
    fn capture_encoding_defaults_to_12000_and_accepts_20000() {
        let tools = Tools {
            ffmpeg: Some(PathBuf::from("ffmpeg")),
            streamlink: Some(PathBuf::from("streamlink")),
            streamlink_version: "8.6.3".into(),
            ..Tools::default()
        };
        let default_command = ffmpeg_direct_record_command(
            &tools,
            "https://exemple.test/live",
            &[],
            Path::new("sortie.ts"),
            2_080,
            &[],
        )
        .unwrap()
        .join(" ");
        assert!(default_command.contains("-b:v 12000k"));
        assert!(default_command.contains("-minrate 12000k"));
        assert!(default_command.contains("-maxrate 12000k"));
        assert!(default_command.contains("nal-hrd=cbr"));

        let high_command = ffmpeg_encode_stdin_command(&tools, 20_000, Path::new("sortie.ts"), &[])
            .unwrap()
            .join(" ");
        assert!(high_command.contains("-b:v 20000k"));
        assert!(high_command.contains("-i pipe:0"));

        let streamlink = streamlink_record_command(
            &tools,
            "https://exemple.test/live",
            "best",
            "h264",
            &[],
            &[],
        )
        .unwrap()
        .join(" ");
        assert!(streamlink.contains("--stdout"));
        assert!(streamlink.contains("--hls-audio-select *"));
        assert!(!streamlink.contains("sortie.ts"));

        let mapped = ffmpeg_direct_record_command(
            &tools,
            "https://exemple.test/live",
            &[],
            Path::new("sortie.ts"),
            12_000,
            &[0, 2],
        )
        .unwrap()
        .join(" ");
        assert!(mapped.contains("-map 0:a:0"));
        assert!(mapped.contains("-map 0:a:2"));
        assert!(!mapped.contains("-map 0 "));
    }

    #[test]
    fn streamlink_recording_forwards_custom_headers() {
        let tools = Tools {
            streamlink: Some(PathBuf::from("streamlink")),
            streamlink_version: "8.6.3".into(),
            ..Tools::default()
        };
        let command = streamlink_record_command(
            &tools,
            "https://exemple.test/live",
            "best",
            "h264",
            &[HttpHeader::new("Origin", "https://exemple.test")],
            &["fr".into(), "de".into()],
        )
        .unwrap();
        let joined = command.join(" ");
        assert!(joined.contains("--http-header Accept=*/*"));
        assert!(joined.contains("--http-header Origin=https://exemple.test"));
        assert!(joined.contains("--hls-audio-select fr,de"));
    }

    #[test]
    fn hls_playlist_lists_distinct_audio_languages() {
        let tracks = audio_tracks_from_hls_playlist(
            "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",LANGUAGE=\"fr\",NAME=\"Français\"\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",LANGUAGE=\"de\",NAME=\"Deutsch\"\n#EXT-X-STREAM-INF:BANDWIDTH=1000,AUDIO=\"aac\"\nvideo.m3u8\n",
        );
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].language, "fr");
        assert_eq!(tracks[1].language, "de");
        assert_eq!(hls_audio_select_value(&["fr".into(), "de".into()]), "fr,de");
        assert_eq!(hls_audio_select_value(&[]), "*");
        assert_eq!(
            arte_program_id(
                "https://www.arte.tv/fr/videos/132739-001-A/des-un-tueur-ordinaire-1-3/"
            ),
            Some("132739-001-A".into())
        );
        assert_eq!(arte_program_id("https://www.arte.tv/fr/direct/"), None);
    }

    #[test]
    #[cfg(unix)]
    fn detection_falls_back_to_automatic_headers_for_a_protected_stream() {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let folder =
            std::env::temp_dir().join(format!("ks-source-detection-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let ffprobe = folder.join("fake-ffprobe.sh");
        fs::write(
            &ffprobe,
            "#!/bin/sh\ncase \"$*\" in\n  *\"Referer: https://example.test/\"*) printf '%s' '{\"format\":{\"format_name\":\"mpegts\"}}'; exit 0 ;;\n  *) exit 1 ;;\nesac\n",
        )
        .unwrap();
        fs::set_permissions(&ffprobe, fs::Permissions::from_mode(0o755)).unwrap();
        let ffmpeg = folder.join("fake-ffmpeg.sh");
        fs::write(&ffmpeg, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(&ffmpeg, fs::Permissions::from_mode(0o755)).unwrap();

        let tools = Tools {
            ffmpeg: Some(ffmpeg),
            ffprobe: Some(ffprobe),
            ..Tools::default()
        };
        let detection = detect_capture_source(
            &tools,
            "https://example.test/live/channel.m3u8",
            "best",
            "h264",
            &[],
        );
        assert_eq!(detection.backend, Some("FFmpeg direct"));
        assert!(detection.auto_headers);
        assert!(detection.headers.iter().any(|header| {
            header.name.eq_ignore_ascii_case("Referer") && header.value == "https://example.test/"
        }));
        assert!(detection.details.contains("mpegts"));
        let _ = fs::remove_dir_all(&folder);
    }
}
