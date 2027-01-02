use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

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
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = stderr
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .map(str::trim)
        .unwrap_or("flux indisponible");
    Err(detail.chars().take(200).collect())
}

pub fn streamlink_record_command(
    tools: &Tools,
    url: &str,
    quality: &str,
    preference: &str,
    custom_headers: &[HttpHeader],
) -> Option<Vec<String>> {
    let program = tools.streamlink.as_ref()?;
    let mut command = vec![program.display().to_string()];
    command.extend(streamlink_codec_args(
        url,
        preference,
        &tools.streamlink_version,
    ));
    command.extend(crate::headers::streamlink_http_args(url, custom_headers));
    command.push(url.into());
    command.push(quality.into());
    command.push("--stdout".into());
    Some(command)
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
        "-map".into(),
        "0".into(),
    ];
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
        "-map".into(),
        "0".into(),
    ]);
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
        )
        .unwrap()
        .join(" ");
        assert!(default_command.contains("-b:v 12000k"));
        assert!(default_command.contains("-minrate 12000k"));
        assert!(default_command.contains("-maxrate 12000k"));
        assert!(default_command.contains("nal-hrd=cbr"));

        let high_command = ffmpeg_encode_stdin_command(&tools, 20_000, Path::new("sortie.ts"))
            .unwrap()
            .join(" ");
        assert!(high_command.contains("-b:v 20000k"));
        assert!(high_command.contains("-i pipe:0"));

        let streamlink =
            streamlink_record_command(&tools, "https://exemple.test/live", "best", "h264", &[])
                .unwrap()
                .join(" ");
        assert!(streamlink.contains("--stdout"));
        assert!(!streamlink.contains("sortie.ts"));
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
        )
        .unwrap();
        let joined = command.join(" ");
        assert!(joined.contains("--http-header Accept=*/*"));
        assert!(joined.contains("--http-header Origin=https://exemple.test"));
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
