use std::env;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak, mpsc};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{now_seconds, safe_filename};
use crate::process::{
    SIGTERM, escalate_process_group, kill_process_group, run_command_separate, spawn_process,
};
use crate::tools::{Tools, is_youtube_url};
use crate::youtube::{extract_final_path, is_bot_check_error, parse_download_progress};

const FINAL_MARKER: &str = "KAGESTREAM_FINAL:";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MusicTrack {
    #[serde(default = "default_index")]
    pub index: u32,
    #[serde(default)]
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub id: String,
}

fn default_index() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MusicAlbum {
    pub provider: String,
    pub source_url: String,
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub year: String,
    #[serde(default)]
    pub genre: String,
    #[serde(default)]
    pub artwork_url: String,
    pub tracks: Vec<MusicTrack>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MusicJobState {
    Pending,
    Downloading,
    Finished,
    Cancelled,
    Error,
}

impl MusicJobState {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MusicTrackState {
    Pending,
    Downloading,
    Finished,
    Cancelled,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct MusicTrackJob {
    pub track: MusicTrack,
    pub selected: bool,
    pub state: MusicTrackState,
    pub progress_percent: f64,
    pub final_path: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MusicJob {
    pub id: String,
    pub album: MusicAlbum,
    pub destination_root: String,
    pub format_id: String,
    pub quality: String,
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    pub cookies_browser: Option<String>,
    pub tracks: Vec<MusicTrackJob>,
    pub state: MusicJobState,
    pub error: String,
    pub created_at: f64,
    #[serde(skip)]
    pub cancel_requested: bool,
    #[serde(skip)]
    pub process_pid: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnalyzeMusicRequest {
    pub url: String,
    #[serde(default)]
    pub cookies_browser: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StartMusicRequest {
    pub album: MusicAlbum,
    #[serde(default)]
    pub destination_root: String,
    #[serde(default = "default_format")]
    pub format_id: String,
    #[serde(default = "default_quality")]
    pub quality: String,
    #[serde(default = "default_true")]
    pub embed_metadata: bool,
    #[serde(default = "default_true")]
    pub embed_thumbnail: bool,
    #[serde(default)]
    pub cookies_browser: Option<String>,
    #[serde(default)]
    pub selected_indexes: Option<Vec<u32>>,
}

fn default_format() -> String {
    "original".into()
}

fn default_quality() -> String {
    "0".into()
}

fn default_true() -> bool {
    true
}

pub struct MusicManager {
    jobs: Mutex<Vec<MusicJob>>,
    tools: Mutex<Tools>,
    log_sink: Arc<dyn Fn(String) + Send + Sync>,
    queue: mpsc::Sender<String>,
    next_job: AtomicU64,
}

impl MusicManager {
    pub fn new(tools: Tools, log_sink: Arc<dyn Fn(String) + Send + Sync>) -> Arc<Self> {
        let (queue, receiver) = mpsc::channel::<String>();
        let manager = Arc::new(Self {
            jobs: Mutex::new(Vec::new()),
            tools: Mutex::new(tools),
            log_sink,
            queue,
            next_job: AtomicU64::new(1),
        });
        let weak = Arc::downgrade(&manager);
        thread::Builder::new()
            .name("kagestream-music".into())
            .spawn(move || music_worker(weak, receiver))
            .expect("fil des téléchargements musicaux");
        manager
    }

    pub fn set_tools(&self, tools: Tools) {
        *self.tools.lock().unwrap() = tools;
    }

    pub fn tools(&self) -> Tools {
        self.tools.lock().unwrap().clone()
    }

    pub fn jobs(&self) -> Vec<MusicJob> {
        self.jobs.lock().unwrap().clone()
    }

    fn find_job(&self, job_id: &str) -> Option<MusicJob> {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .find(|job| job.id == job_id)
            .cloned()
    }

    fn update_job(&self, job_id: &str, update: impl FnOnce(&mut MusicJob)) {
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

    fn update_track(&self, job_id: &str, index: u32, update: impl FnOnce(&mut MusicTrackJob)) {
        self.update_job(job_id, |job| {
            if let Some(track) = job
                .tracks
                .iter_mut()
                .find(|track| track.track.index == index)
            {
                update(track);
            }
        });
    }

    fn log(&self, text: impl Into<String>) {
        (self.log_sink)(text.into());
    }

    fn log_job(&self, job_id: &str, text: impl AsRef<str>) {
        let label = self
            .find_job(job_id)
            .map(|job| job.album.title)
            .filter(|title| !title.is_empty())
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
        format!("mus-{millis}-{counter}")
    }

    pub fn analyze(&self, url: &str, cookies_browser: Option<&str>) -> Result<MusicAlbum, String> {
        let url = url.trim();
        if url.is_empty() {
            return Err("Lien manquant.".into());
        }
        let (provider, _label) = provider_for_url(url)
            .ok_or("Lien non reconnu : YouTube Music, SoundCloud ou Bandcamp attendu.")?;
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
            let stdout = String::from_utf8_lossy(&output.stdout);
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
                let message = if stderr.is_empty() {
                    format!("yt-dlp a échoué avec le code {}.", output.exit_code)
                } else {
                    stderr
                };
                return Err(message);
            }
            let value: Value = serde_json::from_str(&stdout)
                .map_err(|_| "yt-dlp n’a pas renvoyé d’analyse exploitable.".to_string())?;
            return album_from_json(provider, url, &value);
        }
        Err("Analyse impossible.".into())
    }

    pub fn start_download(
        self: &Arc<Self>,
        mut request: StartMusicRequest,
    ) -> Result<MusicJob, String> {
        if self.tools.lock().unwrap().ytdlp.is_none() {
            return Err("yt-dlp est introuvable.".into());
        }
        if request.album.tracks.is_empty() {
            return Err("Aucune piste à télécharger.".into());
        }
        if request.destination_root.trim().is_empty() {
            request.destination_root = env::current_dir()
                .map_err(|error| format!("Dossier courant inaccessible : {error}"))?
                .display()
                .to_string();
        }
        if !Path::new(&request.destination_root).is_dir() {
            return Err(format!(
                "Dossier de destination introuvable : {}",
                request.destination_root
            ));
        }
        if request.format_id.is_empty() {
            request.format_id = default_format();
        }
        if request.quality.is_empty() {
            request.quality = default_quality();
        }
        let selected = request.selected_indexes.as_deref();
        let tracks: Vec<MusicTrackJob> = request
            .album
            .tracks
            .iter()
            .map(|track| MusicTrackJob {
                track: track.clone(),
                selected: selected.is_none_or(|indexes| indexes.contains(&track.index)),
                state: MusicTrackState::Pending,
                progress_percent: 0.0,
                final_path: String::new(),
                error: String::new(),
            })
            .collect();
        if !tracks.iter().any(|track| track.selected) {
            return Err("Aucune piste sélectionnée.".into());
        }
        let job = MusicJob {
            id: self.next_job_id(),
            album: request.album,
            destination_root: request.destination_root,
            format_id: request.format_id,
            quality: request.quality,
            embed_metadata: request.embed_metadata,
            embed_thumbnail: request.embed_thumbnail,
            cookies_browser: request.cookies_browser,
            tracks,
            state: MusicJobState::Pending,
            error: String::new(),
            created_at: now_seconds(),
            cancel_requested: false,
            process_pid: None,
        };
        let job_id = job.id.clone();
        self.jobs.lock().unwrap().push(job.clone());
        let _ = self.queue.send(job_id);
        Ok(job)
    }

    fn process_job(self: &Arc<Self>, job_id: &str) {
        let Some(job) = self.find_job(job_id) else {
            return;
        };
        self.update_job(job_id, |job| job.state = MusicJobState::Downloading);
        let Some(ytdlp) = self.tools().ytdlp else {
            self.fail_job(job_id, "yt-dlp est introuvable.");
            return;
        };
        for track_job in job.tracks {
            if !track_job.selected {
                continue;
            }
            if self.is_cancelled(job_id) {
                break;
            }
            self.update_track(job_id, track_job.track.index, |track| {
                track.state = MusicTrackState::Downloading;
            });
            self.download_track(job_id, &track_job, &ytdlp);
        }
        let cancelled = self.is_cancelled(job_id);
        let failed_titles: Vec<String> = self
            .find_job(job_id)
            .map(|job| {
                job.tracks
                    .iter()
                    .filter(|track| track.selected && track.state == MusicTrackState::Error)
                    .map(|track| {
                        if track.track.title.trim().is_empty() {
                            format!("piste {}", track.track.index)
                        } else {
                            track.track.title.clone()
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        self.update_job(job_id, |job| {
            if cancelled {
                job.state = MusicJobState::Cancelled;
            } else if !failed_titles.is_empty() {
                job.state = MusicJobState::Error;
                job.error = format!(
                    "{} piste(s) en échec : {}",
                    failed_titles.len(),
                    failed_titles.join(", ")
                );
            } else {
                job.state = MusicJobState::Finished;
            }
            job.process_pid = None;
        });
    }

    fn download_track(self: &Arc<Self>, job_id: &str, track_job: &MusicTrackJob, ytdlp: &Path) {
        let Some(job) = self.find_job(job_id) else {
            return;
        };
        let tools = self.tools();
        let artist = if job.album.artist.trim().is_empty() {
            "Artiste inconnu"
        } else {
            job.album.artist.trim()
        };
        let album_title = if job.album.title.trim().is_empty() {
            "Album"
        } else {
            job.album.title.trim()
        };
        let destination_dir = match safe_join_under(
            &job.destination_root,
            &[artist.to_string(), album_title.to_string()],
        ) {
            Ok(path) => path,
            Err(error) => {
                self.update_track(job_id, track_job.track.index, |track| {
                    track.state = MusicTrackState::Error;
                    track.error = error.clone();
                });
                self.log_job(job_id, format!("[Musique] Erreur de destination : {error}"));
                return;
            }
        };
        if let Err(error) = fs::create_dir_all(&destination_dir) {
            self.update_track(job_id, track_job.track.index, |track| {
                track.state = MusicTrackState::Error;
                track.error = error.to_string();
            });
            self.log_job(
                job_id,
                format!("[Musique] Création du dossier impossible : {error}"),
            );
            return;
        }
        if track_job.track.url.trim().is_empty() {
            let error = "URL de piste manquante.".to_string();
            self.update_track(job_id, track_job.track.index, |track| {
                track.state = MusicTrackState::Error;
                track.error = error.clone();
            });
            self.log_job(job_id, format!("[Musique] Erreur : {error}"));
            return;
        }
        let stem = track_file_stem(&track_job.track);
        let output = destination_dir.join(format!("{stem}.%(ext)s"));
        let mut command = build_track_command(
            &job,
            track_job,
            ytdlp,
            &output.display().to_string(),
            &tools,
            job.cookies_browser.as_deref(),
        );
        self.log_job(job_id, "[Musique] Commande yt-dlp :");
        self.log_job(job_id, format!("[Musique] {}", command.join(" ")));

        let mut captured = Vec::new();
        let mut returncode =
            match self.run_track(job_id, track_job.track.index, &command, &mut captured) {
                Ok(code) => code,
                Err(error) => {
                    self.update_track(job_id, track_job.track.index, |track| {
                        track.state = MusicTrackState::Error;
                        track.error = error.clone();
                    });
                    self.log_job(job_id, format!("[Musique] Erreur : {error}"));
                    return;
                }
            };
        if returncode != 0 && !self.is_cancelled(job_id) {
            self.log_job(
                job_id,
                format!(
                    "[Musique] Échec de « {} » — nouvelle tentative.",
                    track_job.track.title
                ),
            );
            captured.clear();
            returncode =
                match self.run_track(job_id, track_job.track.index, &command, &mut captured) {
                    Ok(code) => code,
                    Err(error) => {
                        self.update_track(job_id, track_job.track.index, |track| {
                            track.state = MusicTrackState::Error;
                            track.error = error.clone();
                        });
                        self.log_job(job_id, format!("[Musique] Erreur : {error}"));
                        return;
                    }
                };
        }
        let cookies_used = job.cookies_browser.is_some() && is_youtube_url(&track_job.track.url);
        if returncode != 0
            && !self.is_cancelled(job_id)
            && !cookies_used
            && is_bot_check_error(&captured.join("\n"))
        {
            if let Some(browser) = cookie_retry_candidates(None, 1).into_iter().next() {
                self.log_job(
                    job_id,
                    format!(
                        "[Musique] Blocage anti-robot YouTube — relance avec les cookies de {browser}."
                    ),
                );
                self.update_job(job_id, |job| job.cookies_browser = Some(browser.clone()));
                command = build_track_command(
                    &job,
                    track_job,
                    ytdlp,
                    &output.display().to_string(),
                    &tools,
                    Some(&browser),
                );
                captured.clear();
                self.log_job(job_id, format!("[Musique] {}", command.join(" ")));
                returncode =
                    match self.run_track(job_id, track_job.track.index, &command, &mut captured) {
                        Ok(code) => code,
                        Err(error) => {
                            self.update_track(job_id, track_job.track.index, |track| {
                                track.state = MusicTrackState::Error;
                                track.error = error.clone();
                            });
                            self.log_job(job_id, format!("[Musique] Erreur : {error}"));
                            return;
                        }
                    };
            } else {
                self.log_job(
                    job_id,
                    "[Musique] Blocage anti-robot YouTube — aucun navigateur compatible détecté.",
                );
            }
        }
        if self.is_cancelled(job_id) {
            self.update_track(job_id, track_job.track.index, |track| {
                track.state = MusicTrackState::Cancelled;
            });
        } else if returncode == 0 {
            let final_path = self
                .find_job(job_id)
                .and_then(|job| {
                    job.tracks
                        .iter()
                        .find(|track| track.track.index == track_job.track.index)
                        .map(|track| track.final_path.clone())
                })
                .unwrap_or_default();
            let written = (!final_path.is_empty() && Path::new(&final_path).is_file())
                || track_file_written(&destination_dir, &stem);
            if written {
                self.update_track(job_id, track_job.track.index, |track| {
                    track.state = MusicTrackState::Finished;
                    track.progress_percent = 100.0;
                    if track.final_path.is_empty()
                        && let Some(path) = find_track_file(&destination_dir, &stem)
                    {
                        track.final_path = path;
                    }
                });
            } else {
                let error = "yt-dlp s’est terminé sans écrire le fichier de la piste.".to_string();
                self.update_track(job_id, track_job.track.index, |track| {
                    track.state = MusicTrackState::Error;
                    track.error = error.clone();
                });
                self.log_job(job_id, format!("[Musique] Erreur : {error}"));
            }
        } else {
            self.update_track(job_id, track_job.track.index, |track| {
                track.state = MusicTrackState::Error;
                track.error = format!("yt-dlp s’est arrêté avec le code {returncode}.");
            });
            self.log_job(
                job_id,
                format!("[Musique] yt-dlp s’est arrêté avec le code {returncode}."),
            );
        }
    }

    fn run_track(
        self: &Arc<Self>,
        job_id: &str,
        track_index: u32,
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
            self.log_job(job_id, format!("[Musique] {line}"));
            if let Some(path) = extract_final_path(&line) {
                self.update_track(job_id, track_index, |track| track.final_path = path);
            }
            if let Some((percent, _rest)) = parse_download_progress(&line)
                && let Ok(value) = percent.trim_end_matches('%').parse::<f64>()
            {
                self.update_track(job_id, track_index, |track| {
                    track.progress_percent = value;
                });
            }
        }
        let code = spawned
            .child
            .wait()
            .map(|status| status.code().unwrap_or(1))
            .map_err(|error| error.to_string())?;
        self.update_job(job_id, |job| job.process_pid = None);
        Ok(code)
    }

    fn fail_job(&self, job_id: &str, message: impl Into<String>) {
        let message = message.into();
        self.log_job(job_id, format!("[Musique] {message}"));
        self.update_job(job_id, |job| {
            job.state = MusicJobState::Error;
            job.error = message;
            job.process_pid = None;
        });
    }

    fn is_cancelled(&self, job_id: &str) -> bool {
        self.find_job(job_id)
            .map(|job| job.cancel_requested)
            .unwrap_or(true)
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
        self.log_job(job_id, "Arrêt du téléchargement musical demandé.");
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

fn music_worker(manager: Weak<MusicManager>, receiver: mpsc::Receiver<String>) {
    while let Ok(job_id) = receiver.recv() {
        let Some(manager) = manager.upgrade() else {
            break;
        };
        manager.process_job(&job_id);
    }
}

pub fn provider_for_url(url: &str) -> Option<(&'static str, &'static str)> {
    let host = host_from_url(url)?;
    if host == "music.youtube.com" {
        return Some(("youtube_music", "YouTube Music"));
    }
    if host == "snd.sc" || host == "soundcloud.com" || host.ends_with(".soundcloud.com") {
        return Some(("soundcloud", "SoundCloud"));
    }
    if host == "bandcamp.com" || host.ends_with(".bandcamp.com") {
        return Some(("bandcamp", "Bandcamp"));
    }
    None
}

fn host_from_url(url: &str) -> Option<String> {
    let (_, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority
        .rsplit_once('@')
        .map(|(_, host)| host)
        .unwrap_or(authority);
    Some(host.split(':').next().unwrap_or(host).to_ascii_lowercase())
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
        "--yes-playlist".into(),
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

pub fn build_track_command(
    job: &MusicJob,
    track_job: &MusicTrackJob,
    ytdlp: &Path,
    output_template: &str,
    tools: &Tools,
    cookies_browser: Option<&str>,
) -> Vec<String> {
    let mut command = vec![
        ytdlp.display().to_string(),
        "--ignore-config".into(),
        "--newline".into(),
        "--progress".into(),
        "--no-playlist".into(),
        "--continue".into(),
        "--output".into(),
        output_template.into(),
        "--print".into(),
        format!("after_move:{FINAL_MARKER}%(filepath)s"),
    ];
    if let Some(browser) = cookies_browser
        && is_youtube_url(&track_job.track.url)
    {
        command.extend(["--cookies-from-browser".into(), browser.into()]);
    }
    if job.format_id != "original" {
        command.extend([
            "-x".into(),
            "--audio-format".into(),
            job.format_id.clone(),
            "--audio-quality".into(),
            job.quality.clone(),
        ]);
    }
    if job.embed_metadata {
        command.push("--embed-metadata".into());
    }
    if job.embed_thumbnail {
        command.push("--embed-thumbnail".into());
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
    command.extend(["--".into(), track_job.track.url.clone()]);
    command
}

pub fn album_from_json(
    provider: &str,
    source_url: &str,
    data: &Value,
) -> Result<MusicAlbum, String> {
    let is_playlist = data.get("_type").and_then(Value::as_str) == Some("playlist")
        || data.get("entries").is_some_and(Value::is_array);
    if is_playlist {
        let entries: Vec<&Value> = data
            .get("entries")
            .and_then(Value::as_array)
            .map(|entries| entries.iter().filter(|entry| !entry.is_null()).collect())
            .unwrap_or_default();
        if entries.is_empty() {
            return Err("Aucune piste trouvée dans cette playlist.".into());
        }
        let mut artist = first_string(data, &["uploader", "channel", "artist"]);
        if artist.is_empty() {
            artist = first_string(
                entries[0],
                &["artist", "album_artist", "uploader", "channel"],
            );
        }
        let mut tracks = Vec::new();
        let mut used_indexes = std::collections::HashSet::new();
        for (position, entry) in entries.iter().enumerate() {
            let mut index = entry
                .get("playlist_index")
                .and_then(Value::as_u64)
                .map(|value| value as u32)
                .filter(|value| *value > 0)
                .unwrap_or((position + 1) as u32);
            if !used_indexes.insert(index) {
                index = (position + 1) as u32;
                while !used_indexes.insert(index) {
                    index += 1;
                }
            }
            let id = value_to_string(entry.get("id"));
            tracks.push(MusicTrack {
                index,
                title: string_or(entry, "title", &format!("Piste {}", position + 1)),
                url: track_url(entry, provider, &id),
                artist: first_string(entry, &["artist", "uploader"]).if_empty_or(&artist),
                duration: entry.get("duration").and_then(Value::as_f64),
                id,
            });
        }
        Ok(MusicAlbum {
            provider: provider.into(),
            source_url: source_url.into(),
            title: string_or(data, "title", "Album"),
            artist,
            year: first_year(data.get("release_year")),
            genre: first_string(data, &["genre"]),
            artwork_url: first_string(data, &["thumbnail"]),
            tracks,
        })
    } else {
        let title = first_string(data, &["track", "title"]);
        let title = if title.is_empty() {
            "Piste".to_string()
        } else {
            title
        };
        let artist = first_string(data, &["artist", "uploader", "channel"]);
        let album_title = first_string(data, &["album"]);
        let album_title = if album_title.is_empty() {
            title.clone()
        } else {
            album_title
        };
        let year = first_year(data.get("release_year").or_else(|| data.get("upload_date")));
        Ok(MusicAlbum {
            provider: provider.into(),
            source_url: source_url.into(),
            title: album_title,
            artist,
            year,
            genre: first_string(data, &["genre"]),
            artwork_url: first_string(data, &["thumbnail"]),
            tracks: vec![MusicTrack {
                index: data
                    .get("track_number")
                    .and_then(Value::as_u64)
                    .unwrap_or(1) as u32,
                title,
                url: first_string(data, &["webpage_url"]).if_empty_or(source_url),
                artist: first_string(data, &["artist", "uploader", "channel"])
                    .if_empty_or(&first_string(data, &["artist", "uploader", "channel"])),
                duration: data.get("duration").and_then(Value::as_f64),
                id: value_to_string(data.get("id")),
            }],
        })
    }
}

trait EmptyOr {
    fn if_empty_or(self, fallback: &str) -> String;
}

impl EmptyOr for String {
    fn if_empty_or(self, fallback: &str) -> String {
        if self.is_empty() {
            fallback.to_string()
        } else {
            self
        }
    }
}

fn string_or(value: &Value, key: &str, fallback: &str) -> String {
    let text = value_to_string(value.get(key));
    if text.is_empty() {
        fallback.to_string()
    } else {
        text
    }
}

fn track_url(entry: &Value, provider: &str, id: &str) -> String {
    let url = first_string(entry, &["webpage_url", "original_url", "url"]);
    if url.starts_with("http://") || url.starts_with("https://") {
        return url;
    }
    if !id.is_empty() && (provider == "youtube_music" || provider == "youtube") {
        return format!("https://music.youtube.com/watch?v={id}");
    }
    url
}

fn track_file_stem(track: &MusicTrack) -> String {
    let base = if track.id.trim().is_empty() {
        format!("{:02} - {}", track.index, track.title)
    } else {
        format!("{:02} - {} [{}]", track.index, track.title, track.id.trim())
    };
    safe_path_component(&base, "Piste")
}

fn find_track_file(directory: &Path, stem: &str) -> Option<String> {
    let entries = fs::read_dir(directory).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(stem) && entry.path().is_file() {
            return Some(entry.path().display().to_string());
        }
    }
    None
}

fn track_file_written(directory: &Path, stem: &str) -> bool {
    find_track_file(directory, stem).is_some()
}

fn first_string(value: &Value, keys: &[&str]) -> String {
    for key in keys {
        let text = value_to_string(value.get(*key));
        if !text.is_empty() {
            return text;
        }
    }
    String::new()
}

fn value_to_string(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.trim().to_string(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

fn first_year(value: Option<&Value>) -> String {
    let text = value_to_string(value);
    text.chars().take(4).collect()
}

fn sanitize_path_component_value(name: &str, fallback: &str) -> String {
    let cleaned = safe_filename(name, fallback);
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        fallback.to_string()
    } else {
        cleaned
    }
}

fn safe_path_component(name: &str, fallback: &str) -> String {
    sanitize_path_component_value(name, fallback)
}

fn safe_join_under(root: &str, components: &[String]) -> Result<PathBuf, String> {
    let root_path = Path::new(root)
        .canonicalize()
        .map_err(|error| format!("Dossier de destination inaccessible : {error}"))?;
    let mut path = root_path.clone();
    for component in components {
        path.push(sanitize_path_component_value(component, "Inconnu"));
    }
    if !path.starts_with(&root_path) {
        return Err("Chemin de destination invalide.".into());
    }
    Ok(path)
}

fn cookie_retry_candidates(preferred: Option<&str>, limit: usize) -> Vec<String> {
    crate::youtube::available_browser_names()
        .into_iter()
        .filter(|browser| Some(browser.as_str()) != preferred)
        .take(limit)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn providers_are_detected_by_host() {
        assert_eq!(
            provider_for_url("https://music.youtube.com/watch?v=abc").map(|item| item.0),
            Some("youtube_music")
        );
        assert_eq!(
            provider_for_url("https://soundcloud.com/artist/track").map(|item| item.0),
            Some("soundcloud")
        );
        assert_eq!(
            provider_for_url("https://artist.bandcamp.com/album/test").map(|item| item.0),
            Some("bandcamp")
        );
        assert_eq!(provider_for_url("https://example.test/audio"), None);
    }

    #[test]
    fn playlist_json_becomes_an_album_with_tracks() {
        let data: Value = serde_json::from_str(
            r#"{
                "_type": "playlist",
                "title": "Album test",
                "uploader": "Artiste",
                "release_year": 2024,
                "entries": [
                    {"playlist_index": 1, "title": "Piste A", "webpage_url": "https://soundcloud.com/a", "duration": 120},
                    {"playlist_index": 2, "title": "Piste B", "webpage_url": "https://soundcloud.com/b"}
                ]
            }"#,
        )
        .unwrap();
        let album = album_from_json("soundcloud", "https://soundcloud.com/album", &data).unwrap();
        assert_eq!(album.title, "Album test");
        assert_eq!(album.artist, "Artiste");
        assert_eq!(album.tracks.len(), 2);
        assert_eq!(album.tracks[1].index, 2);
        assert_eq!(album.tracks[1].title, "Piste B");
    }

    #[test]
    fn youtube_music_entries_keep_unique_indexes_and_watch_urls() {
        let data: Value = serde_json::from_str(
            r#"{
                "_type": "playlist",
                "title": "Album",
                "entries": [
                    {"playlist_index": 1, "id": "aaa", "title": "Intro", "url": "aaa"},
                    {"playlist_index": 1, "id": "bbb", "title": "Suite", "webpage_url": "https://www.youtube.com/watch?v=bbb"}
                ]
            }"#,
        )
        .unwrap();
        let album = album_from_json(
            "youtube_music",
            "https://music.youtube.com/playlist?list=x",
            &data,
        )
        .unwrap();
        assert_eq!(album.tracks[0].url, "https://music.youtube.com/watch?v=aaa");
        assert_eq!(album.tracks[0].index, 1);
        assert_eq!(album.tracks[1].index, 2);
        assert_ne!(album.tracks[0].index, album.tracks[1].index);
    }

    #[test]
    fn single_track_json_becomes_one_track() {
        let data: Value = serde_json::from_str(
            r#"{
                "title": "Morceau",
                "artist": "Artiste",
                "webpage_url": "https://soundcloud.com/artiste/morceau",
                "duration": 180,
                "id": 42
            }"#,
        )
        .unwrap();
        let album = album_from_json(
            "soundcloud",
            "https://soundcloud.com/artiste/morceau",
            &data,
        )
        .unwrap();
        assert_eq!(album.tracks.len(), 1);
        assert_eq!(album.tracks[0].title, "Morceau");
        assert_eq!(album.tracks[0].id, "42");
    }

    #[test]
    fn track_command_contains_conversion_and_embedding_options() {
        let job = MusicJob {
            id: "test".into(),
            album: MusicAlbum {
                provider: "youtube_music".into(),
                source_url: "https://music.youtube.com/playlist?list=x".into(),
                title: "Album".into(),
                artist: "Artiste".into(),
                year: String::new(),
                genre: String::new(),
                artwork_url: String::new(),
                tracks: vec![],
            },
            destination_root: "/tmp".into(),
            format_id: "mp3".into(),
            quality: "192K".into(),
            embed_metadata: true,
            embed_thumbnail: true,
            cookies_browser: None,
            tracks: vec![],
            state: MusicJobState::Pending,
            error: String::new(),
            created_at: 0.0,
            cancel_requested: false,
            process_pid: None,
        };
        let track = MusicTrackJob {
            track: MusicTrack {
                index: 1,
                title: "Titre".into(),
                url: "https://music.youtube.com/watch?v=abc".into(),
                artist: "Artiste".into(),
                duration: None,
                id: "abc".into(),
            },
            selected: true,
            state: MusicTrackState::Pending,
            progress_percent: 0.0,
            final_path: String::new(),
            error: String::new(),
        };
        let tools = Tools {
            ytdlp: Some(PathBuf::from("yt-dlp")),
            ffmpeg: Some(PathBuf::from("/usr/bin/ffmpeg")),
            ..Tools::default()
        };
        let command = build_track_command(
            &job,
            &track,
            Path::new("yt-dlp"),
            "/tmp/01 - Titre.%(ext)s",
            &tools,
            Some("firefox"),
        );
        let joined = command.join(" ");
        assert!(joined.contains("-x --audio-format mp3 --audio-quality 192K"));
        assert!(joined.contains("--embed-metadata"));
        assert!(joined.contains("--cookies-from-browser firefox"));
        assert!(joined.contains("-- https://music.youtube.com/watch?v=abc"));
        assert!(!joined.contains("--no-overwrites"));
    }
}
