use std::env;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{now_seconds, safe_filename};
use crate::process::{
    SIGTERM, escalate_process_group, kill_process_group, run_command_separate, spawn_process,
};
use crate::tools::{Tools, is_youtube_url};

const TARGET_MARKER: &str = "KAGESTREAM_TARGET:";
const FINAL_MARKER: &str = "KAGESTREAM_FINAL:";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YoutubeDownloadState {
    Pending,
    Downloading,
    Finished,
    Cancelled,
    Error,
}

impl YoutubeDownloadState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "En attente",
            Self::Downloading => "Téléchargement",
            Self::Finished => "Terminé",
            Self::Cancelled => "Annulé",
            Self::Error => "Erreur",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, Self::Pending | Self::Downloading)
    }

    pub fn is_done(self) -> bool {
        matches!(self, Self::Finished | Self::Cancelled | Self::Error)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct YoutubeConfig {
    pub source_mode: String,
    pub resolution: String,
    pub container: String,
    pub subtitles: String,
    pub auto_subs: bool,
    pub embed_subs: bool,
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    pub write_infojson: bool,
    pub filename: String,
    pub cookies_browser: Option<String>,
    pub audio_languages: Vec<String>,
}

impl Default for YoutubeConfig {
    fn default() -> Self {
        Self {
            source_mode: "youtube_video".into(),
            resolution: "best".into(),
            container: "mkv".into(),
            subtitles: "none".into(),
            auto_subs: false,
            embed_subs: true,
            embed_metadata: true,
            embed_thumbnail: true,
            write_infojson: true,
            filename: String::new(),
            cookies_browser: None,
            audio_languages: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct StartDownloadRequest {
    pub url: String,
    pub folder: String,
    #[serde(default)]
    pub config: YoutubeConfig,
    #[serde(default)]
    pub source_label: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct YoutubeSubtitleTrack {
    pub code: String,
    pub label: String,
    pub automatic: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct YoutubeAudioTrack {
    pub language: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct YoutubeAnalysis {
    pub title: String,
    pub uploader: String,
    pub live_status: String,
    pub max_height: Option<u64>,
    pub manual_subtitles: usize,
    pub automatic_subtitles: usize,
    pub subtitles: Vec<YoutubeSubtitleTrack>,
    pub audio_tracks: Vec<YoutubeAudioTrack>,
    pub tags_count: usize,
    pub duration: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnalyzeYoutubeRequest {
    pub url: String,
    #[serde(default)]
    pub cookies_browser: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct YoutubeJob {
    pub id: String,
    pub url: String,
    pub folder: String,
    pub config: YoutubeConfig,
    pub source_label: String,
    pub label: String,
    pub state: YoutubeDownloadState,
    pub progress: String,
    pub target_file: String,
    pub final_file: String,
    pub health: String,
    pub last_health_report: String,
    pub error: String,
    pub recording_start: Option<f64>,
    pub cookies_browser: Option<String>,
    #[serde(skip)]
    pub cancel_requested: bool,
    #[serde(skip)]
    pub process_pid: Option<u32>,
}

pub struct YoutubeManager {
    jobs: Mutex<Vec<YoutubeJob>>,
    tools: Mutex<Tools>,
    log_sink: Arc<dyn Fn(String) + Send + Sync>,
    next_job: AtomicU64,
}

impl YoutubeManager {
    pub fn new(tools: Tools, log_sink: Arc<dyn Fn(String) + Send + Sync>) -> Arc<Self> {
        Arc::new(Self {
            jobs: Mutex::new(Vec::new()),
            tools: Mutex::new(tools),
            log_sink,
            next_job: AtomicU64::new(1),
        })
    }

    pub fn set_tools(&self, tools: Tools) {
        *self.tools.lock().unwrap() = tools;
    }

    pub fn tools(&self) -> Tools {
        self.tools.lock().unwrap().clone()
    }

    pub fn jobs(&self) -> Vec<YoutubeJob> {
        self.jobs.lock().unwrap().clone()
    }

    fn find_job(&self, job_id: &str) -> Option<YoutubeJob> {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .find(|job| job.id == job_id)
            .cloned()
    }

    fn update_job(&self, job_id: &str, update: impl FnOnce(&mut YoutubeJob)) {
        if let Some(job) = self
            .jobs
            .lock()
            .unwrap()
            .iter_mut()
            .find(|job| job.id == job_id)
        {
            update(job);
        }
    }

    fn log(&self, text: impl Into<String>) {
        (self.log_sink)(text.into());
    }

    fn log_job(&self, job_id: &str, text: impl AsRef<str>) {
        let label = self
            .find_job(job_id)
            .map(|job| job.label)
            .unwrap_or_else(|| job_id.to_string());
        let text = text.as_ref();
        if text.is_empty() {
            self.log("");
        } else {
            self.log(format!("[{label}] {text}"));
        }
    }

    fn next_job_id(&self) -> String {
        let counter = self.next_job.fetch_add(1, Ordering::Relaxed);
        let millis = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or(0);
        format!("yt-{millis}-{counter}")
    }

    pub fn analyze(
        &self,
        url: &str,
        cookies_browser: Option<&str>,
    ) -> Result<YoutubeAnalysis, String> {
        let url = url.trim();
        if url.is_empty() {
            return Err("Lien manquant.".into());
        }
        let tools = self.tools();
        let ytdlp = tools.ytdlp.as_ref().ok_or("yt-dlp est introuvable.")?;
        let mut browser = cookies_browser.map(str::to_string);
        for attempt in 0..=1 {
            let command = build_analysis_command(url, ytdlp, &tools, browser.as_deref());
            self.log("Commande d’analyse yt-dlp :");
            self.log(command.join(" "));
            let output = run_command_separate(&command, Duration::from_secs(90))
                .map_err(|error| format!("Analyse impossible : {error}"))?;
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            if output.timed_out {
                return Err("L’analyse a dépassé 90 secondes.".into());
            }
            if output.exit_code != 0 {
                if attempt == 0
                    && is_bot_check_error(&stderr)
                    && browser.is_none()
                    && let Some(candidate) = cookie_retry_candidates(None, 1).into_iter().next()
                {
                    self.log(format!(
                        "[Cookies] Blocage anti-robot YouTube — nouvelle tentative avec les cookies de {candidate}."
                    ));
                    browser = Some(candidate);
                    continue;
                }
                return Err(if stderr.is_empty() {
                    format!("yt-dlp a échoué avec le code {}.", output.exit_code)
                } else {
                    stderr
                });
            }
            let stdout = String::from_utf8_lossy(&output.stdout);
            let value: Value = serde_json::from_str(&stdout)
                .map_err(|_| "yt-dlp n’a pas renvoyé d’analyse exploitable.".to_string())?;
            let analysis = analysis_from_json(&value)?;
            self.log(format!("Titre : {}", analysis.title));
            self.log(format!("Chaîne : {}", analysis.uploader));
            self.log(format!("État : {}", analysis.live_status));
            self.log(format!(
                "Résolution maximale détectée : {}",
                analysis
                    .max_height
                    .map(|height| format!("{height}p"))
                    .unwrap_or_else(|| "inconnue".into())
            ));
            self.log(format!(
                "Sous-titres : {} manuel(s), {} automatique(s)",
                analysis.manual_subtitles, analysis.automatic_subtitles
            ));
            self.log(format!("Tags : {}", analysis.tags_count));
            return Ok(analysis);
        }
        Err("Analyse impossible.".into())
    }

    pub fn start_download(
        self: &Arc<Self>,
        mut request: StartDownloadRequest,
    ) -> Result<YoutubeJob, String> {
        request.url = request.url.trim().to_string();
        if request.url.is_empty() {
            return Err("Lien manquant.".into());
        }
        if request.folder.trim().is_empty() {
            request.folder = env::current_dir()
                .map_err(|error| format!("Dossier courant inaccessible : {error}"))?
                .display()
                .to_string();
        }
        if !Path::new(&request.folder).is_dir() {
            return Err(format!(
                "Dossier de sortie introuvable : {}",
                request.folder
            ));
        }
        if self.tools.lock().unwrap().ytdlp.is_none() {
            return Err("yt-dlp introuvable. Installe-le ou renseigne KAGESTREAM_YTDLP.".into());
        }
        if request.config.container != "mkv" && request.config.container != "mp4" {
            return Err("Conteneur invalide : mkv ou mp4 attendu.".into());
        }
        request.config.filename = safe_filename(&request.config.filename, "");

        let label = if request.config.filename.trim().is_empty() {
            host_or_url(&request.url)
        } else {
            request.config.filename.clone()
        };
        let job = YoutubeJob {
            id: self.next_job_id(),
            url: request.url.clone(),
            folder: request.folder.clone(),
            source_label: request
                .source_label
                .filter(|label| !label.trim().is_empty())
                .unwrap_or_else(|| "YouTube".into()),
            label,
            cookies_browser: request.config.cookies_browser.clone(),
            config: request.config,
            state: YoutubeDownloadState::Pending,
            progress: String::new(),
            target_file: String::new(),
            final_file: String::new(),
            health: String::new(),
            last_health_report: String::new(),
            error: String::new(),
            recording_start: None,
            cancel_requested: false,
            process_pid: None,
        };
        let job_id = job.id.clone();
        self.jobs.lock().unwrap().push(job.clone());
        let manager = Arc::clone(self);
        thread::spawn(move || manager.download_worker(job_id));
        Ok(job)
    }

    fn download_worker(self: Arc<Self>, job_id: String) {
        let Some(job) = self.find_job(&job_id) else {
            return;
        };
        let started_at = now_seconds();
        self.update_job(&job_id, |job| {
            job.state = YoutubeDownloadState::Downloading;
            job.recording_start = Some(started_at);
            job.health = "en cours".into();
            job.last_health_report = "Enregistrement en cours.".into();
        });

        let tools = self.tools();
        if self.is_cancelled(&job_id) {
            self.update_job(&job_id, |job| {
                job.state = YoutubeDownloadState::Cancelled;
                job.health = "annulé".into();
                job.last_health_report = "Téléchargement annulé avant le lancement.".into();
                job.process_pid = None;
            });
            return;
        }
        let Some(mut command) = build_ytdlp_command(
            &job.url,
            &job.folder,
            &job.config,
            &tools,
            job.cookies_browser.as_deref(),
        ) else {
            self.fail_job(&job_id, "yt-dlp introuvable");
            return;
        };
        self.log_job(&job_id, "");
        self.log_job(&job_id, "Commande yt-dlp :");
        self.log_job(&job_id, command.join(" "));

        let mut captured = Vec::new();
        let mut returncode = match self.run_ytdlp(&job_id, &command, &mut captured) {
            Ok(code) => code,
            Err(error) => {
                self.fail_job(&job_id, format!("Impossible de lancer yt-dlp : {error}"));
                return;
            }
        };

        if returncode != 0
            && !self.is_cancelled(&job_id)
            && job.cookies_browser.is_none()
            && is_bot_check_error(&captured.join("\n"))
        {
            let candidate = cookie_retry_candidates(job.cookies_browser.as_deref(), 1)
                .into_iter()
                .next();
            if let Some(browser) = candidate {
                self.log_job(
                    &job_id,
                    format!(
                        "[Cookies] Blocage anti-robot YouTube — relance avec les cookies de {browser}."
                    ),
                );
                if let Some(retry) =
                    build_ytdlp_command(&job.url, &job.folder, &job.config, &tools, Some(&browser))
                {
                    self.update_job(&job_id, |job| job.cookies_browser = Some(browser.clone()));
                    command = retry;
                    captured.clear();
                    self.log_job(&job_id, "Commande yt-dlp (avec cookies forcés) :");
                    self.log_job(&job_id, command.join(" "));
                    returncode = match self.run_ytdlp(&job_id, &command, &mut captured) {
                        Ok(code) => code,
                        Err(error) => {
                            self.fail_job(
                                &job_id,
                                format!("Impossible de relancer yt-dlp : {error}"),
                            );
                            return;
                        }
                    };
                }
            } else {
                self.log_job(
                    &job_id,
                    "[Cookies] Blocage anti-robot YouTube — aucun navigateur compatible détecté.",
                );
            }
        }

        let current = self.find_job(&job_id).unwrap_or(job);
        let mut final_file = current.final_file.clone();
        if final_file.is_empty() || !Path::new(&final_file).is_file() {
            let claimed = self.claimed_paths(Some(&job_id));
            if let Some(detected) =
                find_recent_media_file(&current.folder, started_at, &claimed, None)
            {
                final_file = detected;
            }
        }
        let has_final = !final_file.is_empty() && Path::new(&final_file).is_file();
        let cancelled = self.is_cancelled(&job_id);
        let label = current.source_label.clone();

        if cancelled {
            let message = if has_final {
                format!("Live {label} arrêté proprement et conservé.")
            } else {
                "Le téléchargement a été arrêté avant sa finalisation.".to_string()
            };
            self.log_job(
                &job_id,
                if has_final {
                    format!("Live {label} arrêté et conservé : {final_file}")
                } else {
                    message.clone()
                },
            );
            self.update_job(&job_id, |job| {
                job.final_file = if has_final { final_file } else { String::new() };
                job.state = YoutubeDownloadState::Cancelled;
                job.health = if has_final {
                    "partiel conservé"
                } else {
                    "incomplet"
                }
                .into();
                job.last_health_report = message.clone();
                if !has_final {
                    job.error = message;
                }
                job.process_pid = None;
            });
            return;
        }
        if returncode == 0 && has_final {
            self.log_job(
                &job_id,
                format!("Téléchargement {label} terminé : {final_file}"),
            );
            self.update_job(&job_id, |job| {
                job.final_file = final_file;
                job.state = YoutubeDownloadState::Finished;
                job.progress = "100%".into();
                job.health = "OK".into();
                job.last_health_report = format!("Téléchargement {label} terminé.");
                job.process_pid = None;
            });
        } else if returncode == 0 {
            self.log_job(
                &job_id,
                "yt-dlp a terminé, mais le fichier final n’a pas pu être localisé.",
            );
            self.update_job(&job_id, |job| {
                job.state = YoutubeDownloadState::Error;
                job.health = "à vérifier".into();
                job.error = "fichier final non localisé".into();
                job.last_health_report = job.error.clone();
                job.process_pid = None;
            });
        } else {
            self.log_job(
                &job_id,
                format!("yt-dlp s’est arrêté avec le code {returncode}."),
            );
            self.update_job(&job_id, |job| {
                job.state = YoutubeDownloadState::Error;
                job.health = "problème détecté".into();
                job.error = format!("yt-dlp : code {returncode}");
                job.last_health_report = format!("Échec yt-dlp — code {returncode}.");
                job.process_pid = None;
            });
        }
    }

    fn fail_job(&self, job_id: &str, message: impl Into<String>) {
        let message = message.into();
        self.log_job(job_id, format!("Erreur yt-dlp : {message}"));
        self.update_job(job_id, |job| {
            job.state = YoutubeDownloadState::Error;
            job.health = "problème détecté".into();
            job.error = message.clone();
            job.last_health_report = format!("Erreur yt-dlp : {message}");
            job.process_pid = None;
        });
    }

    fn run_ytdlp(
        self: &Arc<Self>,
        job_id: &str,
        command: &[String],
        captured: &mut Vec<String>,
    ) -> Result<i32, String> {
        if self.is_cancelled(job_id) {
            return Ok(130);
        }
        let mut spawned = spawn_process(command).map_err(|error| error.to_string())?;
        let pid = spawned.child.id();
        self.update_job(job_id, |job| job.process_pid = Some(pid));
        if self.is_cancelled(job_id) {
            kill_process_group(pid, SIGTERM);
        }
        for line in BufReader::new(spawned.output).lines().map_while(Result::ok) {
            let line = line.trim_end().to_string();
            if line.is_empty() {
                continue;
            }
            captured.push(line.clone());
            self.log_job(job_id, &line);
            self.inspect_line(job_id, &line);
        }
        let code = spawned
            .child
            .wait()
            .map(|status| status.code().unwrap_or(1))
            .map_err(|error| error.to_string())?;
        self.update_job(job_id, |job| job.process_pid = None);
        Ok(code)
    }

    fn inspect_line(&self, job_id: &str, line: &str) {
        if let Some(target) = extract_target_path(line) {
            self.update_job(job_id, |job| {
                job.target_file = target.clone();
                if job.final_file.is_empty() || !Path::new(&job.final_file).is_file() {
                    job.final_file = target.clone();
                }
            });
            self.log_job(job_id, format!("Cible yt-dlp : {target}"));
            return;
        }
        if let Some(final_path) = extract_final_path(line) {
            self.update_job(job_id, |job| {
                job.final_file = final_path.clone();
                if job.target_file.is_empty() {
                    job.target_file = final_path.clone();
                }
            });
            self.log_job(job_id, format!("Fichier final détecté : {final_path}"));
            return;
        }
        if let Some((percent, rest)) = parse_download_progress(line) {
            self.update_job(job_id, |job| {
                job.progress = format!("{percent} {rest}").trim().to_string();
            });
        }
    }

    fn is_cancelled(&self, job_id: &str) -> bool {
        self.find_job(job_id)
            .map(|job| job.cancel_requested)
            .unwrap_or(true)
    }

    fn claimed_paths(&self, except_job_id: Option<&str>) -> Vec<String> {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .filter(|job| Some(job.id.as_str()) != except_job_id)
            .flat_map(|job| [job.final_file.clone(), job.target_file.clone()])
            .filter(|path| !path.is_empty())
            .collect()
    }

    pub fn cancel(self: &Arc<Self>, job_id: &str) {
        let Some(job) = self.find_job(job_id) else {
            return;
        };
        if !job.state.is_active() || job.cancel_requested {
            return;
        }
        self.update_job(job_id, |job| job.cancel_requested = true);
        if let Some(pid) = job.process_pid {
            let manager = Arc::clone(self);
            let id = job_id.to_string();
            thread::spawn(move || manager.stop_worker(&id, pid));
        }
    }

    fn stop_worker(self: Arc<Self>, job_id: &str, pid: u32) {
        escalate_process_group(pid);
        self.log_job(job_id, "Arrêt de yt-dlp demandé.");
    }

    pub fn cancel_all(self: &Arc<Self>) {
        for job in self.jobs() {
            if job.state.is_active() {
                self.cancel(&job.id);
            }
        }
    }

    pub fn remove_job(&self, job_id: &str) -> bool {
        let mut jobs = self.jobs.lock().unwrap();
        let Some(job) = jobs.iter().find(|job| job.id == job_id) else {
            return false;
        };
        if job.state.is_active() {
            return false;
        }
        jobs.retain(|job| job.id != job_id);
        true
    }

    pub fn clear_finished(&self) {
        self.jobs.lock().unwrap().retain(|job| !job.state.is_done());
    }

    pub fn shutdown(&self) {
        for job in self.jobs() {
            if job.state.is_active() {
                self.update_job(&job.id, |job| job.cancel_requested = true);
                if let Some(pid) = job.process_pid {
                    kill_process_group(pid, SIGTERM);
                }
            }
        }
    }
}

pub fn build_analysis_command(
    url: &str,
    ytdlp: &Path,
    tools: &Tools,
    cookies_browser: Option<&str>,
) -> Vec<String> {
    let mut command = vec![
        ytdlp.display().to_string(),
        "--ignore-config".into(),
        "--dump-single-json".into(),
        "--skip-download".into(),
        "--no-warnings".into(),
        "--no-playlist".into(),
    ];
    if let (Some(name), Some(path)) = (
        tools.javascript_runtime_name.as_deref(),
        tools.javascript_runtime_path.as_ref(),
    ) {
        command.extend(["--js-runtimes".into(), format!("{name}:{}", path.display())]);
    }
    if let Some(browser) = cookies_browser
        && is_youtube_url(url)
    {
        command.extend(["--cookies-from-browser".into(), browser.into()]);
    }
    command.extend(["--".into(), url.into()]);
    command
}

pub fn analysis_from_json(data: &Value) -> Result<YoutubeAnalysis, String> {
    if data.is_null() || !data.is_object() {
        return Err("yt-dlp n’a pas renvoyé d’analyse exploitable.".into());
    }
    let manual_map = data.get("subtitles").and_then(Value::as_object);
    let automatic_map = data.get("automatic_captions").and_then(Value::as_object);
    let manual_subtitles = manual_map.map(|map| map.len()).unwrap_or(0);
    let automatic_subtitles = automatic_map.map(|map| map.len()).unwrap_or(0);
    let mut codes = std::collections::BTreeSet::new();
    if let Some(map) = manual_map {
        for code in map.keys() {
            if code != "live_chat" {
                codes.insert(code.clone());
            }
        }
    }
    if let Some(map) = automatic_map {
        for code in map.keys() {
            if code != "live_chat" {
                codes.insert(code.clone());
            }
        }
    }
    let mut codes: Vec<String> = codes.into_iter().collect();
    codes.sort_by_key(|code| {
        let lower = code.to_ascii_lowercase();
        let rank = if lower == "fr" || lower.starts_with("fr-") {
            0
        } else if lower == "en" || lower.starts_with("en-") {
            1
        } else {
            2
        };
        (rank, lower)
    });
    let subtitles = codes
        .into_iter()
        .map(|code| {
            let manual_tracks = manual_map.and_then(|map| map.get(&code));
            let automatic = manual_tracks.is_none();
            let tracks = manual_tracks.or_else(|| automatic_map.and_then(|map| map.get(&code)));
            let name = tracks
                .and_then(Value::as_array)
                .and_then(|tracks| tracks.first())
                .and_then(|track| track.get("name"))
                .and_then(Value::as_str)
                .filter(|name| !name.trim().is_empty())
                .unwrap_or(&code);
            YoutubeSubtitleTrack {
                code: code.clone(),
                label: format!(
                    "{name} ({code}) — {}",
                    if automatic { "automatique" } else { "manuel" }
                ),
                automatic,
            }
        })
        .collect();

    let max_height = data
        .get("formats")
        .and_then(Value::as_array)
        .and_then(|formats| {
            formats
                .iter()
                .filter_map(|format| format.get("height").and_then(Value::as_u64))
                .max()
        });
    let live_status = data
        .get("live_status")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| {
            if data.get("is_live").and_then(Value::as_bool) == Some(true) {
                "is_live".into()
            } else {
                "not_live".into()
            }
        });
    Ok(YoutubeAnalysis {
        title: data
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Inconnu")
            .to_string(),
        uploader: data
            .get("uploader")
            .and_then(Value::as_str)
            .or_else(|| data.get("channel").and_then(Value::as_str))
            .unwrap_or("Inconnu")
            .to_string(),
        live_status,
        max_height,
        manual_subtitles,
        automatic_subtitles,
        subtitles,
        audio_tracks: audio_tracks_from_formats(data),
        tags_count: data
            .get("tags")
            .and_then(Value::as_array)
            .map(|tags| tags.len())
            .unwrap_or(0),
        duration: data.get("duration").and_then(Value::as_f64),
    })
}

pub fn build_ytdlp_command(
    url: &str,
    folder: &str,
    config: &YoutubeConfig,
    tools: &Tools,
    cookies_browser: Option<&str>,
) -> Option<Vec<String>> {
    let ytdlp = tools.ytdlp.as_ref()?;
    let resolution = config.resolution.as_str();
    let languages = sanitized_audio_languages(&config.audio_languages);
    let container = if languages.len() > 1 {
        "mkv"
    } else {
        config.container.as_str()
    };
    let format_selector = youtube_format_selector(resolution, &languages);
    let is_playlist = config.source_mode == "youtube_playlist";
    let mut command = vec![
        ytdlp.display().to_string(),
        "--ignore-config".into(),
        "--newline".into(),
        "--progress".into(),
        if is_playlist {
            "--yes-playlist".into()
        } else {
            "--no-playlist".into()
        },
        "--no-overwrites".into(),
        "--continue".into(),
        "--concurrent-fragments".into(),
        "4".into(),
        "--trim-filenames".into(),
        "180".into(),
        "--format".into(),
        format_selector,
    ];
    if languages.len() > 1 {
        command.push("--audio-multistreams".into());
    }
    command.extend([
        "--merge-output-format".into(),
        container.into(),
        "--remux-video".into(),
        container.into(),
        "--output".into(),
        youtube_output_template(folder, &config.filename, is_playlist),
        "--print".into(),
        format!("before_dl:{TARGET_MARKER}%(filename)s"),
        "--print".into(),
        format!("after_move:{FINAL_MARKER}%(filepath)s"),
    ]);
    if let Some(browser) = cookies_browser
        && is_youtube_url(url)
    {
        command.extend(["--cookies-from-browser".into(), browser.into()]);
    }
    if let (Some(name), Some(path)) = (
        tools.javascript_runtime_name.as_deref(),
        tools.javascript_runtime_path.as_ref(),
    ) {
        command.extend(["--js-runtimes".into(), format!("{name}:{}", path.display())]);
    }
    if let Some(ffmpeg) = tools.ffmpeg.as_ref()
        && let Some(parent) = ffmpeg.parent()
    {
        command.extend(["--ffmpeg-location".into(), parent.display().to_string()]);
    }
    if let Some(aria2c) = tools.aria2c.as_ref() {
        command.extend([
            "--external-downloader".into(),
            aria2c.display().to_string(),
            "--external-downloader-args".into(),
            "aria2c:-x16 -s16 -k1M".into(),
        ]);
    }
    if config.source_mode == "youtube_live_start" {
        command.push("--live-from-start".into());
    }
    if config.subtitles != "none" {
        command.extend([
            "--write-subs".into(),
            "--sub-format".into(),
            "srt/vtt/best".into(),
        ]);
        if config.subtitles == "all" {
            command.extend(["--sub-langs".into(), "all,-live_chat".into()]);
        } else {
            command.extend(["--sub-langs".into(), config.subtitles.clone()]);
        }
        if config.auto_subs || config.subtitles == "all" {
            command.push("--write-auto-subs".into());
        }
        if config.embed_subs {
            command.push("--embed-subs".into());
        }
    }
    if config.embed_metadata {
        command.extend(["--embed-metadata".into(), "--embed-chapters".into()]);
    }
    if config.embed_thumbnail {
        command.push("--embed-thumbnail".into());
    }
    if config.write_infojson {
        command.push("--write-info-json".into());
        if container == "mkv" {
            command.push("--embed-info-json".into());
        }
    }
    command.extend(["--".into(), url.into()]);
    Some(command)
}

fn sanitized_audio_languages(languages: &[String]) -> Vec<String> {
    let mut cleaned = Vec::new();
    for language in languages {
        let value = language.trim();
        if value.is_empty()
            || !value
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '-')
        {
            continue;
        }
        if !cleaned.iter().any(|existing| existing == value) {
            cleaned.push(value.to_string());
        }
    }
    cleaned
}

fn youtube_format_selector(resolution: &str, languages: &[String]) -> String {
    let video = if resolution == "best" {
        "bestvideo*".to_string()
    } else {
        format!("bestvideo*[height<={resolution}]")
    };
    let fallback = if resolution == "best" {
        "bestvideo*+bestaudio/best".to_string()
    } else {
        format!("bestvideo*[height<={resolution}]+bestaudio/best[height<={resolution}]/best")
    };
    if languages.is_empty() {
        return fallback;
    }
    let audio = languages
        .iter()
        .map(|language| format!("bestaudio[language^={language}]"))
        .collect::<Vec<_>>()
        .join("+");
    format!("{video}+{audio}/{fallback}")
}

fn audio_tracks_from_formats(data: &Value) -> Vec<YoutubeAudioTrack> {
    let mut tracks = Vec::new();
    let Some(formats) = data.get("formats").and_then(Value::as_array) else {
        return tracks;
    };
    for format in formats {
        let acodec = format
            .get("acodec")
            .and_then(Value::as_str)
            .unwrap_or("none");
        let vcodec = format
            .get("vcodec")
            .and_then(Value::as_str)
            .unwrap_or("none");
        if acodec == "none" || vcodec != "none" {
            continue;
        }
        let language = format
            .get("language")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if language.is_empty() {
            continue;
        }
        if tracks
            .iter()
            .any(|track: &YoutubeAudioTrack| track.language == language)
        {
            continue;
        }
        let note = format
            .get("format_note")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let label = if note.is_empty() {
            language.clone()
        } else {
            format!("{note} ({language})")
        };
        tracks.push(YoutubeAudioTrack { language, label });
    }
    tracks.sort_by_key(|track| {
        let lower = track.language.to_ascii_lowercase();
        let rank = if lower == "fr" || lower.starts_with("fr-") {
            0
        } else if lower == "en" || lower.starts_with("en-") {
            1
        } else {
            2
        };
        (rank, lower)
    });
    tracks
}

pub fn youtube_output_template(folder: &str, filename: &str, is_playlist: bool) -> String {
    let template = if is_playlist {
        "%(playlist_index)03d - %(title).120s [%(id)s].%(ext)s".to_string()
    } else if filename.trim().is_empty() {
        "%(title).120s [%(id)s].%(ext)s".to_string()
    } else {
        format!("{}.%(ext)s", filename.replace('%', "%%"))
    };
    Path::new(folder).join(template).display().to_string()
}

pub fn extract_target_path(line: &str) -> Option<String> {
    let (_, value) = line.split_once(TARGET_MARKER)?;
    let path = value.trim();
    if path.is_empty() || path == "NA" {
        None
    } else {
        Some(path.to_string())
    }
}

pub fn extract_final_path(line: &str) -> Option<String> {
    let (_, value) = line.split_once(FINAL_MARKER)?;
    let path = value.trim();
    if path.is_empty() {
        None
    } else {
        Some(path.to_string())
    }
}

pub fn parse_download_progress(line: &str) -> Option<(String, String)> {
    let (_, after) = line.split_once("[download]")?;
    let after = after.trim();
    let mut parts = after.splitn(2, char::is_whitespace);
    let percent = parts.next()?;
    if !percent.ends_with('%') {
        return None;
    }
    let number = percent.trim_end_matches('%');
    if number.parse::<f64>().is_err() {
        return None;
    }
    Some((
        percent.to_string(),
        parts.next().unwrap_or("").trim().to_string(),
    ))
}

pub fn is_bot_check_error(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("sign in to confirm") && lower.contains("bot")
}

pub fn download_size_bytes(target_file: &str, final_file: &str) -> u64 {
    for path in [final_file, target_file] {
        if !path.is_empty()
            && let Ok(metadata) = fs::metadata(path)
            && metadata.is_file()
        {
            return metadata.len();
        }
    }
    let anchor = if !target_file.is_empty() {
        target_file
    } else {
        final_file
    };
    if anchor.is_empty() {
        return 0;
    }
    let path = Path::new(anchor);
    let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
        return 0;
    };
    let Some(folder) = path.parent() else {
        return 0;
    };
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(&format!("{stem}."))
        })
        .filter_map(|entry| entry.metadata().ok().map(|metadata| metadata.len()))
        .sum()
}

fn find_recent_media_file(
    folder: &str,
    started_at: f64,
    excluded: &[String],
    name_substring: Option<&str>,
) -> Option<String> {
    let entries = fs::read_dir(folder).ok()?;
    let mut candidates: Vec<(f64, String)> = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !["mkv", "mp4", "webm", "mov", "ts", "m4v"].contains(&extension.as_str()) {
            continue;
        }
        if let Some(substring) = name_substring
            && !name.contains(substring)
        {
            continue;
        }
        if excluded
            .iter()
            .any(|excluded_path| Path::new(excluded_path) == path)
        {
            continue;
        }
        let modified = entry
            .metadata()
            .ok()
            .and_then(|metadata| metadata.modified().ok())
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs_f64())
            .unwrap_or(0.0);
        if modified >= started_at - 3.0 {
            candidates.push((modified, path.display().to_string()));
        }
    }
    candidates.sort_by(|left, right| left.0.total_cmp(&right.0));
    candidates.pop().map(|(_, path)| path)
}

fn host_or_url(url: &str) -> String {
    url.split_once("://")
        .and_then(|(_, rest)| rest.split(['/', '?', '#']).next())
        .filter(|host| !host.is_empty())
        .unwrap_or(url)
        .to_string()
}

fn detect_available_browsers() -> Vec<String> {
    let family = if cfg!(windows) { "nt" } else { "posix" };
    let home = env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let Some(home) = home else {
        return Vec::new();
    };
    let candidates: [(&str, &str, &str); 7] = [
        (
            "firefox",
            "~/.mozilla/firefox",
            "~/AppData/Roaming/Mozilla/Firefox",
        ),
        (
            "chrome",
            "~/.config/google-chrome",
            "~/AppData/Local/Google/Chrome/User Data",
        ),
        (
            "edge",
            "~/.config/microsoft-edge",
            "~/AppData/Local/Microsoft/Edge/User Data",
        ),
        (
            "chromium",
            "~/.config/chromium",
            "~/AppData/Local/Chromium/User Data",
        ),
        (
            "brave",
            "~/.config/BraveSoftware/Brave-Browser",
            "~/AppData/Local/BraveSoftware/Brave-Browser/User Data",
        ),
        (
            "vivaldi",
            "~/.config/vivaldi",
            "~/AppData/Local/Vivaldi/User Data",
        ),
        (
            "opera",
            "~/.config/opera",
            "~/AppData/Roaming/Opera Software",
        ),
    ];
    candidates
        .into_iter()
        .filter_map(|(browser, posix, nt)| {
            let path = if family == "nt" { nt } else { posix };
            let path = home.join(path.trim_start_matches("~/"));
            path.is_dir().then(|| browser.to_string())
        })
        .collect()
}

fn cookie_retry_candidates(preferred: Option<&str>, limit: usize) -> Vec<String> {
    detect_available_browsers()
        .into_iter()
        .filter(|browser| Some(browser.as_str()) != preferred)
        .take(limit)
        .collect()
}

/// Utilisé par les tests et le serveur pour exposer la détection des
/// navigateurs sans dépendre de Qt.
pub fn available_browser_names() -> Vec<String> {
    detect_available_browsers()
}

pub fn config_from_value(value: Value) -> YoutubeConfig {
    serde_json::from_value(value).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    fn test_tools() -> Tools {
        Tools {
            ytdlp: Some(PathBuf::from("yt-dlp")),
            ffmpeg: Some(PathBuf::from("/usr/bin/ffmpeg")),
            ..Tools::default()
        }
    }

    #[test]
    fn target_and_final_markers_are_parsed() {
        assert_eq!(
            extract_target_path("[before_dl] KAGESTREAM_TARGET:/tmp/video.f137.mp4"),
            Some("/tmp/video.f137.mp4".into())
        );
        assert_eq!(
            extract_final_path("KAGESTREAM_FINAL:/tmp/video.mkv"),
            Some("/tmp/video.mkv".into())
        );
        assert_eq!(extract_target_path("KAGESTREAM_TARGET:NA"), None);
    }

    #[test]
    fn download_progress_is_parsed() {
        assert_eq!(
            parse_download_progress("[download]  42.5% of 10.00MiB at 2.00MiB/s ETA 00:03"),
            Some(("42.5%".into(), "of 10.00MiB at 2.00MiB/s ETA 00:03".into()))
        );
        assert_eq!(
            parse_download_progress("pas une ligne de téléchargement"),
            None
        );
    }

    #[test]
    fn command_uses_requested_format_container_and_live_start() {
        let config = YoutubeConfig {
            resolution: "1080".into(),
            container: "mp4".into(),
            source_mode: "youtube_live_start".into(),
            ..YoutubeConfig::default()
        };
        let command = build_ytdlp_command(
            "https://www.youtube.com/watch?v=test",
            "/tmp/out",
            &config,
            &test_tools(),
            None,
        )
        .unwrap();
        let joined = command.join(" ");
        assert!(
            joined.contains("--format bestvideo*[height<=1080]+bestaudio/best[height<=1080]/best")
        );
        assert!(joined.contains("--merge-output-format mp4"));
        assert!(joined.contains("--live-from-start"));
        assert!(joined.contains("--no-playlist"));
    }

    #[test]
    fn cookies_are_only_added_for_youtube_urls() {
        let config = YoutubeConfig::default();
        let with_cookie = build_ytdlp_command(
            "https://www.youtube.com/watch?v=test",
            "/tmp/out",
            &config,
            &test_tools(),
            Some("firefox"),
        )
        .unwrap()
        .join(" ");
        assert!(with_cookie.contains("--cookies-from-browser firefox"));
        let without_cookie = build_ytdlp_command(
            "https://soundcloud.com/test",
            "/tmp/out",
            &config,
            &test_tools(),
            Some("firefox"),
        )
        .unwrap()
        .join(" ");
        assert!(!without_cookie.contains("--cookies-from-browser"));
    }

    #[test]
    fn bot_check_matches_the_known_message() {
        assert!(is_bot_check_error("Sign in to confirm you're not a bot"));
        assert!(!is_bot_check_error("HTTP Error 429"));
    }

    #[cfg(unix)]
    #[test]
    fn fake_ytdlp_marks_the_job_as_finished() {
        let folder = std::env::temp_dir().join(format!("ks-ytdlp-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let output = folder.join("video.mkv");
        let script = folder.join("fake-ytdlp.sh");
        fs::write(
            &script,
            format!(
                "#!/bin/sh\ntouch '{}'\necho 'KAGESTREAM_TARGET:{}'\necho 'KAGESTREAM_FINAL:{}'\necho '[download] 100.0% of 1MiB'\nexit 0\n",
                output.display(),
                output.display(),
                output.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let tools = Tools {
            ytdlp: Some(script),
            ffmpeg: Some(PathBuf::from("/bin/true")),
            ..Tools::default()
        };
        let manager = YoutubeManager::new(tools, Arc::new(|_| {}));
        let job = manager
            .start_download(StartDownloadRequest {
                url: "https://example.test/video".into(),
                folder: folder.display().to_string(),
                config: YoutubeConfig::default(),
                source_label: Some("Test".into()),
            })
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            let current = manager.find_job(&job.id).unwrap();
            if current.state == YoutubeDownloadState::Finished {
                assert_eq!(current.final_file, output.display().to_string());
                break;
            }
            if current.state == YoutubeDownloadState::Error {
                panic!("le faux yt-dlp a échoué : {}", current.error);
            }
            assert!(std::time::Instant::now() < deadline, "délai dépassé");
            thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = fs::remove_dir_all(&folder);
    }

    #[cfg(unix)]
    #[test]
    fn immediate_cancel_does_not_leave_a_running_job() {
        let folder = std::env::temp_dir().join(format!("ks-ytdlp-cancel-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let script = folder.join("fake-ytdlp.sh");
        fs::write(&script, "#!/bin/sh\nexec sleep 30\n").unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let tools = Tools {
            ytdlp: Some(script),
            ffmpeg: Some(PathBuf::from("/bin/true")),
            ..Tools::default()
        };
        let manager = YoutubeManager::new(tools, Arc::new(|_| {}));
        let job = manager
            .start_download(StartDownloadRequest {
                url: "https://example.test/video".into(),
                folder: folder.display().to_string(),
                config: YoutubeConfig::default(),
                source_label: None,
            })
            .unwrap();
        manager.cancel(&job.id);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            let current = manager.find_job(&job.id).unwrap();
            if current.state == YoutubeDownloadState::Cancelled {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "le job n’a pas été annulé à temps"
            );
            thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn analysis_extracts_resolution_subtitles_and_tags() {
        let data: Value = serde_json::from_str(
            r#"{
                "title": "Vidéo test",
                "uploader": "Chaîne test",
                "live_status": "not_live",
                "duration": 123.0,
                "formats": [{"height": 720}, {"height": 1080}, {"height": 480}],
                "subtitles": {
                    "fr": [{"name": "Français"}],
                    "en": [{"name": "English"}]
                },
                "automatic_captions": {
                    "de": [{"name": "Deutsch"}],
                    "live_chat": []
                },
                "tags": ["un", "deux", "trois"]
            }"#,
        )
        .unwrap();
        let analysis = analysis_from_json(&data).unwrap();
        assert_eq!(analysis.title, "Vidéo test");
        assert_eq!(analysis.uploader, "Chaîne test");
        assert_eq!(analysis.max_height, Some(1080));
        assert_eq!(analysis.manual_subtitles, 2);
        assert_eq!(analysis.automatic_subtitles, 2);
        assert_eq!(analysis.tags_count, 3);
        assert_eq!(analysis.subtitles.len(), 3);
        assert_eq!(analysis.subtitles[0].code, "fr");
        assert_eq!(analysis.subtitles[1].code, "en");
        assert_eq!(analysis.subtitles[2].code, "de");
        assert!(analysis.subtitles[2].automatic);
        assert!(!analysis.subtitles[0].automatic);
        assert!(analysis.audio_tracks.is_empty());
    }

    #[test]
    fn analysis_lists_distinct_audio_languages() {
        let data: Value = serde_json::from_str(
            r#"{
                "title": "Arte",
                "formats": [
                    {"acodec": "mp4a", "vcodec": "none", "language": "de", "format_note": "Deutsch"},
                    {"acodec": "mp4a", "vcodec": "none", "language": "fr", "format_note": "Français"},
                    {"acodec": "mp4a", "vcodec": "none", "language": "fr", "format_note": "Français low"},
                    {"acodec": "none", "vcodec": "avc1", "height": 720}
                ]
            }"#,
        )
        .unwrap();
        let analysis = analysis_from_json(&data).unwrap();
        assert_eq!(analysis.audio_tracks.len(), 2);
        assert_eq!(analysis.audio_tracks[0].language, "fr");
        assert_eq!(analysis.audio_tracks[1].language, "de");
    }

    #[test]
    fn command_selects_one_or_several_audio_languages() {
        let one = YoutubeConfig {
            audio_languages: vec!["fr".into()],
            ..YoutubeConfig::default()
        };
        let one_command = build_ytdlp_command(
            "https://www.youtube.com/watch?v=test",
            "/tmp/out",
            &one,
            &test_tools(),
            None,
        )
        .unwrap()
        .join(" ");
        assert!(one_command.contains("bestaudio[language^=fr]"));
        assert!(!one_command.contains("--audio-multistreams"));

        let several = YoutubeConfig {
            container: "mp4".into(),
            audio_languages: vec!["fr".into(), "de".into()],
            ..YoutubeConfig::default()
        };
        let several_command = build_ytdlp_command(
            "https://www.arte.tv/fr/videos/test",
            "/tmp/out",
            &several,
            &test_tools(),
            None,
        )
        .unwrap()
        .join(" ");
        assert!(several_command.contains("--audio-multistreams"));
        assert!(several_command.contains("bestaudio[language^=fr]+bestaudio[language^=de]"));
        assert!(several_command.contains("--merge-output-format mkv"));
    }
}
