use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use crate::capture::CaptureManager;
use crate::deps::{install_aria2, install_deno, install_ffmpeg, install_streamlink, install_ytdlp};
use crate::headers::parse_headers;
use crate::model::{CaptureState, StartCaptureRequest};
use crate::music::{AnalyzeMusicRequest, MusicManager, MusicTrackState, StartMusicRequest};
use crate::playlists::scan_playlists;
use crate::timecode::{parse_timecode, probe_duration};
use crate::tools::{Tools, detect_capture_source, probe_audio_tracks};
use crate::youtube::{
    AnalyzeYoutubeRequest, StartDownloadRequest, YoutubeManager,
    download_size_bytes as youtube_download_size,
};

const INDEX: &str = r#"<!doctype html><meta charset="utf-8"><title>KageStream</title>
<p>Interface Qt : ouvrez <code>/qml/Main.qml</code> avec le runtime QML.</p>"#;

pub struct Server {
    pub port: u16,
    stopped: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
}

impl Server {
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    pub fn shutdown_requested(&self) -> bool {
        self.shutdown.load(Ordering::Relaxed)
    }
}

pub fn start_server(
    manager: Arc<CaptureManager>,
    youtube: Option<Arc<YoutubeManager>>,
    music: Option<Arc<MusicManager>>,
) -> std::io::Result<Server> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let base_url = format!("http://127.0.0.1:{port}");
    listener.set_nonblocking(true)?;
    let stopped = Arc::new(AtomicBool::new(false));
    let shutdown = Arc::new(AtomicBool::new(false));
    let thread_stopped = Arc::clone(&stopped);
    let thread_shutdown = Arc::clone(&shutdown);
    thread::Builder::new()
        .name("kagestream-http".into())
        .spawn(move || {
            while !thread_stopped.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _address)) => {
                        let manager = Arc::clone(&manager);
                        let youtube = youtube.clone();
                        let music = music.clone();
                        let shutdown = Arc::clone(&thread_shutdown);
                        let base_url = base_url.clone();
                        thread::spawn(move || {
                            let _ = handle_connection(
                                stream,
                                &manager,
                                youtube.as_ref(),
                                music.as_ref(),
                                &shutdown,
                                &base_url,
                            );
                        });
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(25));
                    }
                    Err(_) => break,
                }
            }
        })?;
    Ok(Server {
        port,
        stopped,
        shutdown,
    })
}

struct Request {
    method: String,
    path: String,
    query: HashMap<String, String>,
    body: Vec<u8>,
}

struct Response {
    status: u16,
    content_type: &'static str,
    body: Vec<u8>,
}

impl Response {
    fn json(status: u16, value: Value) -> Self {
        Self {
            status,
            content_type: "application/json; charset=utf-8",
            body: serde_json::to_vec(&value).unwrap_or_else(|_| b"{}".to_vec()),
        }
    }

    fn text(status: u16, content_type: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            content_type,
            body: body.into(),
        }
    }

    fn error(status: u16, message: impl Into<String>) -> Self {
        Self::json(status, json!({ "error": message.into() }))
    }
}

fn handle_connection(
    mut stream: TcpStream,
    manager: &Arc<CaptureManager>,
    youtube: Option<&Arc<YoutubeManager>>,
    music: Option<&Arc<MusicManager>>,
    shutdown: &Arc<AtomicBool>,
    base_url: &str,
) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let Some(request) = read_request(&mut stream)? else {
        return Ok(());
    };
    let response = route(&request, manager, youtube, music, shutdown, base_url);
    let status_text = match response.status {
        200 => "OK",
        201 => "Created",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        500 => "Internal Server Error",
        _ => "Error",
    };
    let header = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        response.status,
        status_text,
        response.content_type,
        response.body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(&response.body)?;
    stream.flush()
}

fn read_request(stream: &mut TcpStream) -> std::io::Result<Option<Request>> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            return Ok(None);
        }
        buffer.extend_from_slice(&chunk[..read]);
        if buffer.len() > 1024 * 1024 {
            return Ok(None);
        }
        if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break position + 4;
        }
    };
    let header_text = String::from_utf8_lossy(&buffer[..header_end]);
    let mut lines = header_text.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let target = parts.next().unwrap_or("/").to_string();

    let mut content_length = 0usize;
    for line in lines {
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            content_length = value.trim().parse().unwrap_or(0);
        }
    }
    let mut body = buffer[header_end..].to_vec();
    while body.len() < content_length {
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(content_length);

    let (path, query) = split_target(&target);
    Ok(Some(Request {
        method,
        path,
        query,
        body,
    }))
}

fn split_target(target: &str) -> (String, HashMap<String, String>) {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut values = HashMap::new();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        values.insert(key.to_string(), value.to_string());
    }
    (path.to_string(), values)
}

fn route(
    request: &Request,
    manager: &Arc<CaptureManager>,
    youtube: Option<&Arc<YoutubeManager>>,
    music: Option<&Arc<MusicManager>>,
    shutdown: &Arc<AtomicBool>,
    base_url: &str,
) -> Response {
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => Response::text(200, "text/html; charset=utf-8", INDEX),
        ("GET", "/qml/Main.qml") => Response::text(
            200,
            "text/plain; charset=utf-8",
            include_str!("../qml/Main.qml"),
        ),
        ("GET", "/qml/config.js") => Response::text(
            200,
            "text/javascript; charset=utf-8",
            format!("var BASE_URL = '{base_url}';\n"),
        ),
        ("GET", path) if path.starts_with("/assets/") => {
            let name = path.trim_start_matches("/assets/");
            match asset_content(name) {
                Some((content_type, bytes)) => Response::text(200, content_type, bytes.to_vec()),
                None => Response::error(404, "Ressource introuvable."),
            }
        }
        ("GET", "/api/state") => Response::json(200, state_json(manager, youtube, music)),
        ("GET", path) if path.starts_with("/api/captures/") && path.ends_with("/duration") => {
            capture_duration(path, manager)
        }
        ("GET", "/api/logs") => {
            let since = request
                .query
                .get("since")
                .and_then(|value| value.parse::<u64>().ok());
            let (entries, next) = manager.logs_since(since);
            Response::json(200, json!({ "entries": entries, "next": next }))
        }
        ("GET", "/api/playlists") => match scan_playlists() {
            Ok(scan) => Response::json(
                200,
                serde_json::to_value(scan).unwrap_or_else(|_| json!({ "files": [] })),
            ),
            Err(error) => Response::error(500, error),
        },
        ("POST", "/api/captures") => start_capture(request, manager),
        ("POST", "/api/test") => test_source(request, manager),
        ("POST", "/api/youtube/downloads") => start_youtube_download(request, youtube),
        ("POST", "/api/youtube/analyze") => analyze_youtube(request, youtube),
        ("POST", "/api/music/analyze") => analyze_music(request, music),
        ("POST", "/api/music/download") => start_music_download(request, music),
        ("POST", "/api/deps/install/ytdlp") => install_dependency("ytdlp", manager, youtube, music),
        ("POST", "/api/deps/install/deno") => install_dependency("deno", manager, youtube, music),
        ("POST", "/api/deps/install/ffmpeg") => {
            install_dependency("ffmpeg", manager, youtube, music)
        }
        ("POST", "/api/deps/install/streamlink") => {
            install_dependency("streamlink", manager, youtube, music)
        }
        ("POST", "/api/deps/install/aria2") => install_dependency("aria2", manager, youtube, music),
        ("POST", "/api/music/downloads/clear-finished") => {
            if let Some(music) = music {
                music.clear_finished();
            }
            Response::json(200, json!({ "ok": true }))
        }
        ("POST", "/api/youtube/downloads/cancel-all") => {
            if let Some(youtube) = youtube {
                youtube.cancel_all();
            }
            Response::json(200, json!({ "ok": true }))
        }
        ("POST", "/api/youtube/downloads/clear-finished") => {
            if let Some(youtube) = youtube {
                youtube.clear_finished();
            }
            Response::json(200, json!({ "ok": true }))
        }
        ("POST", "/api/captures/clear-finished") => {
            manager.clear_finished();
            Response::json(200, json!({ "ok": true }))
        }
        ("POST", "/api/tools/refresh") => {
            refresh_tools(manager, youtube, music);
            Response::json(200, json!({ "ok": true }))
        }
        ("POST", "/api/shutdown") => {
            shutdown.store(true, Ordering::Relaxed);
            manager.shutdown();
            if let Some(youtube) = youtube {
                youtube.shutdown();
            }
            if let Some(music) = music {
                music.shutdown();
            }
            Response::json(200, json!({ "ok": true }))
        }
        ("POST", path) if path.starts_with("/api/youtube/downloads/") => {
            handle_youtube_action(path, youtube)
        }
        ("POST", path) if path.starts_with("/api/music/downloads/") => {
            handle_music_action(path, music)
        }
        ("POST", path) if path.starts_with("/api/captures/") => {
            handle_capture_action(path, request, manager)
        }
        _ => Response::error(404, "Route inconnue."),
    }
}

fn asset_content(name: &str) -> Option<(&'static str, &'static [u8])> {
    match name {
        "kagestream.png" => Some((
            "image/png",
            include_bytes!("../assets/icons/kagestream.png"),
        )),
        "icons/nav-capture.svg" => Some((
            "image/svg+xml",
            include_bytes!("../assets/icons/nav-capture.svg"),
        )),
        "icons/nav-captures.svg" => Some((
            "image/svg+xml",
            include_bytes!("../assets/icons/nav-captures.svg"),
        )),
        "icons/nav-youtube.svg" => Some((
            "image/svg+xml",
            include_bytes!("../assets/icons/nav-youtube.svg"),
        )),
        "icons/nav-music.svg" => Some((
            "image/svg+xml",
            include_bytes!("../assets/icons/nav-music.svg"),
        )),
        "icons/nav-playlists.svg" => Some((
            "image/svg+xml",
            include_bytes!("../assets/icons/nav-playlists.svg"),
        )),
        "icons/nav-logs.svg" => Some((
            "image/svg+xml",
            include_bytes!("../assets/icons/nav-logs.svg"),
        )),
        "icons/nav-tools.svg" => Some((
            "image/svg+xml",
            include_bytes!("../assets/icons/nav-tools.svg"),
        )),
        _ => None,
    }
}

fn start_capture(request: &Request, manager: &Arc<CaptureManager>) -> Response {
    let body: StartCaptureRequest = match serde_json::from_slice(&request.body) {
        Ok(body) => body,
        Err(error) => return Response::error(400, format!("Requête invalide : {error}")),
    };
    match manager.start_scheduled_captures(body) {
        Ok(jobs) => {
            let views: Vec<Value> = jobs.iter().cloned().map(job_view).collect();
            let first = views.first().cloned().unwrap_or(Value::Null);
            Response::json(201, json!({ "job": first, "jobs": views }))
        }
        Err(error) => Response::error(400, error),
    }
}

#[derive(serde::Deserialize)]
struct TestSourceRequest {
    url: String,
    #[serde(default)]
    headers_text: String,
    #[serde(default)]
    quality: String,
    #[serde(default)]
    twitch_preference: String,
}

fn test_source(request: &Request, manager: &Arc<CaptureManager>) -> Response {
    let body: TestSourceRequest = match serde_json::from_slice(&request.body) {
        Ok(body) => body,
        Err(error) => return Response::error(400, format!("Requête invalide : {error}")),
    };
    let url = body.url.trim();
    if url.is_empty() {
        return Response::error(400, "Lien manquant.");
    }
    let headers = match parse_headers(&body.headers_text) {
        Ok(headers) => headers,
        Err(error) => return Response::error(400, error),
    };
    let tools: Tools = manager.tools();
    let quality = if body.quality.trim().is_empty() {
        "best"
    } else {
        body.quality.trim()
    };
    let preference = if body.twitch_preference.trim().is_empty() {
        "h264"
    } else {
        body.twitch_preference.trim()
    };
    let detection = detect_capture_source(&tools, url, quality, preference, &headers);
    let audio_tracks = detection
        .backend
        .map(|backend| {
            probe_audio_tracks(
                &tools,
                url,
                backend,
                quality,
                preference,
                &detection.headers,
            )
        })
        .unwrap_or_default();
    Response::json(
        200,
        json!({
            "supported": detection.backend.is_some(),
            "backend": detection.backend.unwrap_or(""),
            "details": detection.details,
            "auto_headers": detection.auto_headers,
            "audio_tracks": audio_tracks,
        }),
    )
}

fn handle_capture_action(path: &str, request: &Request, manager: &Arc<CaptureManager>) -> Response {
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    if parts.len() != 4 {
        return Response::error(404, "Route inconnue.");
    }
    let id = parts[2];
    let action = parts[3];
    match action {
        "stop" => {
            manager.stop(id);
            Response::json(200, json!({ "ok": true }))
        }
        "remove" => {
            if manager.remove_job(id) {
                Response::json(200, json!({ "ok": true }))
            } else {
                Response::error(409, "Cette capture ne peut pas encore être retirée.")
            }
        }
        "decision" => {
            let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
            let Some(choice) = body.get("choice").and_then(Value::as_str) else {
                return Response::error(400, "Choix manquant.");
            };
            manager.resolve_decision(id, choice);
            Response::json(200, json!({ "ok": true }))
        }
        "cut" => {
            #[derive(serde::Deserialize)]
            struct CutRequest {
                start: String,
                end: String,
            }
            let body: CutRequest = match serde_json::from_slice(&request.body) {
                Ok(body) => body,
                Err(error) => {
                    return Response::error(400, format!("Requête invalide : {error}"));
                }
            };
            let Some(start) = parse_timecode(&body.start) else {
                return Response::error(
                    400,
                    "Début invalide. Utilise HH:MM:SS, MM:SS ou un nombre de secondes.",
                );
            };
            let Some(end) = parse_timecode(&body.end) else {
                return Response::error(
                    400,
                    "Fin invalide. Utilise HH:MM:SS, MM:SS ou un nombre de secondes.",
                );
            };
            match manager.cut_job(id, start, end) {
                Ok(()) => Response::json(200, json!({ "ok": true })),
                Err(error) => Response::error(400, error),
            }
        }
        _ => Response::error(404, "Action inconnue."),
    }
}

fn capture_duration(path: &str, manager: &Arc<CaptureManager>) -> Response {
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    if parts.len() != 4 {
        return Response::error(404, "Route inconnue.");
    }
    let id = parts[2];
    let Some(job) = manager.jobs().into_iter().find(|job| job.id == id) else {
        return Response::error(404, "Capture introuvable.");
    };
    let file = if !job.final_file.is_empty() {
        job.final_file
    } else {
        job.current_ts_file
    };
    if file.is_empty() {
        return Response::json(200, json!({ "duration": null }));
    }
    let ffprobe = manager.tools().ffprobe;
    let duration = probe_duration(ffprobe.as_deref(), std::path::Path::new(&file));
    Response::json(200, json!({ "duration": duration }))
}

fn start_youtube_download(request: &Request, youtube: Option<&Arc<YoutubeManager>>) -> Response {
    let Some(youtube) = youtube else {
        return Response::error(404, "Module YouTube indisponible.");
    };
    let body: StartDownloadRequest = match serde_json::from_slice(&request.body) {
        Ok(body) => body,
        Err(error) => return Response::error(400, format!("Requête invalide : {error}")),
    };
    match youtube.start_download(body) {
        Ok(job) => Response::json(201, json!({ "job": youtube_job_view(job) })),
        Err(error) => Response::error(400, error),
    }
}

fn analyze_youtube(request: &Request, youtube: Option<&Arc<YoutubeManager>>) -> Response {
    let Some(youtube) = youtube else {
        return Response::error(404, "Module YouTube indisponible.");
    };
    let body: AnalyzeYoutubeRequest = match serde_json::from_slice(&request.body) {
        Ok(body) => body,
        Err(error) => return Response::error(400, format!("Requête invalide : {error}")),
    };
    match youtube.analyze(&body.url, body.cookies_browser.as_deref()) {
        Ok(analysis) => Response::json(200, json!({ "analysis": analysis })),
        Err(error) => Response::error(400, error),
    }
}

fn handle_youtube_action(path: &str, youtube: Option<&Arc<YoutubeManager>>) -> Response {
    let Some(youtube) = youtube else {
        return Response::error(404, "Module YouTube indisponible.");
    };
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    if parts.len() != 5 {
        return Response::error(404, "Route inconnue.");
    }
    let id = parts[3];
    match parts[4] {
        "cancel" => {
            youtube.cancel(id);
            Response::json(200, json!({ "ok": true }))
        }
        "remove" => {
            if youtube.remove_job(id) {
                Response::json(200, json!({ "ok": true }))
            } else {
                Response::error(409, "Ce téléchargement ne peut pas encore être retiré.")
            }
        }
        _ => Response::error(404, "Action inconnue."),
    }
}

fn analyze_music(request: &Request, music: Option<&Arc<MusicManager>>) -> Response {
    let Some(music) = music else {
        return Response::error(404, "Module musique indisponible.");
    };
    let body: AnalyzeMusicRequest = match serde_json::from_slice(&request.body) {
        Ok(body) => body,
        Err(error) => return Response::error(400, format!("Requête invalide : {error}")),
    };
    match music.analyze(&body.url, body.cookies_browser.as_deref()) {
        Ok(album) => Response::json(200, json!({ "album": album })),
        Err(error) => Response::error(400, error),
    }
}

fn start_music_download(request: &Request, music: Option<&Arc<MusicManager>>) -> Response {
    let Some(music) = music else {
        return Response::error(404, "Module musique indisponible.");
    };
    let body: StartMusicRequest = match serde_json::from_slice(&request.body) {
        Ok(body) => body,
        Err(error) => return Response::error(400, format!("Requête invalide : {error}")),
    };
    match music.start_download(body) {
        Ok(job) => Response::json(201, json!({ "job": music_job_view(job) })),
        Err(error) => Response::error(400, error),
    }
}

fn handle_music_action(path: &str, music: Option<&Arc<MusicManager>>) -> Response {
    let Some(music) = music else {
        return Response::error(404, "Module musique indisponible.");
    };
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    if parts.len() != 5 {
        return Response::error(404, "Route inconnue.");
    }
    let id = parts[3];
    match parts[4] {
        "cancel" => {
            music.cancel(id);
            Response::json(200, json!({ "ok": true }))
        }
        "remove" => {
            if music.remove_job(id) {
                Response::json(200, json!({ "ok": true }))
            } else {
                Response::error(409, "Ce téléchargement ne peut pas encore être retiré.")
            }
        }
        _ => Response::error(404, "Action inconnue."),
    }
}

fn refresh_tools(
    manager: &Arc<CaptureManager>,
    youtube: Option<&Arc<YoutubeManager>>,
    music: Option<&Arc<MusicManager>>,
) {
    let tools = Tools::discover();
    manager.set_tools(tools.clone());
    if let Some(youtube) = youtube {
        youtube.set_tools(tools.clone());
    }
    if let Some(music) = music {
        music.set_tools(tools);
    }
}

fn install_dependency(
    kind: &str,
    manager: &Arc<CaptureManager>,
    youtube: Option<&Arc<YoutubeManager>>,
    music: Option<&Arc<MusicManager>>,
) -> Response {
    let result = {
        let log = |text: String| manager.log(text);
        match kind {
            "ytdlp" => install_ytdlp(&log),
            "deno" => install_deno(&log),
            "ffmpeg" => install_ffmpeg(&log),
            "streamlink" => install_streamlink(&log),
            "aria2" => install_aria2(&log),
            _ => return Response::error(404, "Dépendance inconnue."),
        }
    };
    match result {
        Ok(install) => {
            refresh_tools(manager, youtube, music);
            Response::json(
                200,
                json!({
                    "ok": true,
                    "path": install.path,
                    "version": install.version,
                }),
            )
        }
        Err(error) => Response::error(400, error),
    }
}

fn state_json(
    manager: &Arc<CaptureManager>,
    youtube: Option<&Arc<YoutubeManager>>,
    music: Option<&Arc<MusicManager>>,
) -> Value {
    let jobs: Vec<Value> = manager.jobs().into_iter().map(job_view).collect();
    let youtube_jobs: Vec<Value> = youtube
        .map(|youtube| youtube.jobs().into_iter().map(youtube_job_view).collect())
        .unwrap_or_default();
    let music_jobs: Vec<Value> = music
        .map(|music| music.jobs().into_iter().map(music_job_view).collect())
        .unwrap_or_default();
    let tools = manager.tools();
    json!({
        "jobs": jobs,
        "youtube_jobs": youtube_jobs,
        "music_jobs": music_jobs,
        "tools": {
            "streamlink": tools.streamlink.as_ref().map(|path| path.display().to_string()),
            "ffmpeg": tools.ffmpeg.as_ref().map(|path| path.display().to_string()),
            "ffprobe": tools.ffprobe.as_ref().map(|path| path.display().to_string()),
            "streamlink_version": tools.streamlink_version,
            "ytdlp": tools.ytdlp.as_ref().map(|path| path.display().to_string()),
            "ytdlp_version": tools.ytdlp_version,
            "aria2c": tools.aria2c.as_ref().map(|path| path.display().to_string()),
            "javascript_runtime_name": tools.javascript_runtime_name,
            "javascript_runtime_path": tools.javascript_runtime_path.as_ref().map(|path| path.display().to_string()),
            "browsers": crate::youtube::available_browser_names(),
        },
        "now": crate::model::now_seconds(),
    })
}

fn job_view(job: crate::model::CaptureJob) -> Value {
    let mut value = serde_json::to_value(&job).unwrap_or(Value::Null);
    let size_mb = std::fs::metadata(&job.current_ts_file)
        .map(|metadata| metadata.len() as f64 / 1024.0 / 1024.0)
        .unwrap_or(0.0);
    let elapsed = job
        .recording_start
        .map(|start| (crate::model::now_seconds() - start).max(0.0))
        .unwrap_or(0.0);
    if let Some(object) = value.as_object_mut() {
        object.insert("state_label".into(), json!(job.state.label()));
        object.insert(
            "outdated".into(),
            json!(job.state.is_done() || job.state == CaptureState::Pending),
        );
        object.insert("size_mb".into(), json!(size_mb));
        object.insert("elapsed_secs".into(), json!(elapsed));
        object.insert(
            "preview_file".into(),
            json!(
                if job.state.is_active() && !job.current_ts_file.is_empty() {
                    job.current_ts_file.clone()
                } else {
                    String::new()
                }
            ),
        );
    }
    value
}

fn youtube_job_view(job: crate::youtube::YoutubeJob) -> Value {
    let mut value = serde_json::to_value(&job).unwrap_or(Value::Null);
    let size_mb = youtube_download_size(&job.target_file, &job.final_file) as f64 / 1024.0 / 1024.0;
    let elapsed = job
        .recording_start
        .map(|start| (crate::model::now_seconds() - start).max(0.0))
        .unwrap_or(0.0);
    if let Some(object) = value.as_object_mut() {
        object.insert("state_label".into(), json!(job.state.label()));
        object.insert("size_mb".into(), json!(size_mb));
        object.insert("elapsed_secs".into(), json!(elapsed));
    }
    value
}

fn music_job_view(job: crate::music::MusicJob) -> Value {
    let mut value = serde_json::to_value(&job).unwrap_or(Value::Null);
    let selected_count = job.tracks.iter().filter(|track| track.selected).count();
    let completed_count = job
        .tracks
        .iter()
        .filter(|track| track.selected && track.state == MusicTrackState::Finished)
        .count();
    let current = job
        .tracks
        .iter()
        .find(|track| track.selected && track.state == MusicTrackState::Downloading);
    if let Some(object) = value.as_object_mut() {
        object.insert("state_label".into(), json!(job.state.label()));
        object.insert("total_selected".into(), json!(selected_count));
        object.insert("completed_count".into(), json!(completed_count));
        object.insert(
            "current_track".into(),
            json!(
                current
                    .map(|track| track.track.title.clone())
                    .unwrap_or_default()
            ),
        );
        object.insert(
            "current_progress".into(),
            json!(current.map(|track| track.progress_percent).unwrap_or(0.0)),
        );
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    fn connect(server: &Server) -> TcpStream {
        TcpStream::connect(format!("127.0.0.1:{}", server.port)).unwrap()
    }

    fn request(server: &Server, request: &str) -> String {
        let mut stream = connect(server);
        stream.write_all(request.as_bytes()).unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }

    #[test]
    fn state_endpoint_returns_the_job_list_and_tools() {
        let manager = CaptureManager::new(crate::tools::Tools::default());
        let server = start_server(manager.clone(), None, None).unwrap();
        let response = request(
            &server,
            &format!(
                "GET /api/state HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
                server.port
            ),
        );
        assert!(response.starts_with("HTTP/1.1 200"));
        assert!(response.contains("\"jobs\":[]"));
        assert!(response.contains("\"tools\""));
        manager.shutdown();
        server.stop();
    }

    #[test]
    fn invalid_capture_payload_is_rejected() {
        let manager = CaptureManager::new(crate::tools::Tools::default());
        let server = start_server(manager.clone(), None, None).unwrap();
        let body = "{}";
        let response = request(
            &server,
            &format!(
                "POST /api/captures HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                server.port,
                body.len(),
                body
            ),
        );
        assert!(response.starts_with("HTTP/1.1 400"));
        assert!(response.contains("error"));
        manager.shutdown();
        server.stop();
    }

    #[test]
    fn capture_endpoint_accepts_several_schedule_slots() {
        let manager = CaptureManager::new(crate::tools::Tools::default());
        let server = start_server(manager.clone(), None, None).unwrap();
        let folder = std::env::temp_dir();
        let start = crate::model::now_seconds() + 3_600.0;
        let body = format!(
            "{{\"url\":\"https://exemple.test/live\",\"folder\":\"{}\",\"filename\":\"soir\",\"schedule_slots\":[{{\"start\":{},\"end\":{}}},{{\"start\":{},\"end\":{}}}]}}",
            folder.display(),
            start,
            start + 600.0,
            start + 1_200.0,
            start + 1_800.0
        );
        let response = request(
            &server,
            &format!(
                "POST /api/captures HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                server.port,
                body.len(),
                body
            ),
        );
        assert!(response.starts_with("HTTP/1.1 201"), "{response}");
        assert!(response.contains("créneau 1"));
        assert!(response.contains("créneau 2"));
        manager.shutdown();
        server.stop();
    }

    #[test]
    fn test_endpoint_requires_a_url() {
        let manager = CaptureManager::new(crate::tools::Tools::default());
        let server = start_server(manager.clone(), None, None).unwrap();
        let body = "{\"headers_text\":\"Referer: x\"}";
        let response = request(
            &server,
            &format!(
                "POST /api/test HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                server.port,
                body.len(),
                body
            ),
        );
        assert!(response.starts_with("HTTP/1.1 400"));
        manager.shutdown();
        server.stop();
    }

    #[test]
    fn serves_the_navigation_icons() {
        let manager = CaptureManager::new(crate::tools::Tools::default());
        let server = start_server(manager.clone(), None, None).unwrap();
        let response = request(
            &server,
            &format!(
                "GET /assets/icons/nav-capture.svg HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
                server.port
            ),
        );
        assert!(response.starts_with("HTTP/1.1 200"));
        assert!(response.contains("image/svg+xml"));
        assert!(response.contains("<svg"));
        manager.shutdown();
        server.stop();
    }
}
