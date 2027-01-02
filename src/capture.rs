use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::headers::parse_headers;
use crate::model::{
    CaptureJob, CaptureState, ScheduleSlot, StartCaptureRequest, normalize_video_bitrate,
    now_seconds, safe_filename,
};
use crate::process::{
    SIGKILL, SIGTERM, SpawnedProcess, escalate_process_group, kill_process_group, spawn_pipeline,
    spawn_process,
};
use crate::tools::{
    Tools, detect_capture_source, ffmpeg_direct_record_command, ffmpeg_encode_stdin_command,
    streamlink_record_command, video_encode_args,
};

enum CaptureLaunch {
    Single(Vec<String>),
    Pipeline {
        producer: Vec<String>,
        consumer: Vec<String>,
    },
}

const HEALTH_TIMEOUT_BASE: u64 = 120;
const HEALTH_TIMEOUT_PER_GB: u64 = 60;
const REMUX_TIMEOUT_BASE: u64 = 180;
const REMUX_TIMEOUT_PER_GB: u64 = 60;
const TRANSCODE_TIMEOUT_BASE: u64 = 5400;
const TRANSCODE_TIMEOUT_PER_GB: u64 = 1800;
const CUT_TIMEOUT_BASE: u64 = 120;
const CUT_TIMEOUT_PER_GB: u64 = 60;
const MAX_LOG_LINES: usize = 5000;
const RECONNECT_WINDOW: Duration = Duration::from_secs(120);
const RECONNECT_RETRY: Duration = Duration::from_secs(15);
const RECONNECT_GRACE: Duration = Duration::from_secs(5);

const BAD_STREAM_PATTERNS: &[&str] = &[
    "error while",
    "failed to open",
    "failed to read",
    "http error 4",
    "http error 5",
    "403 forbidden",
    "404 not found",
    "connection reset",
    "connection aborted",
    "connection refused",
    "timed out",
    "timeout error",
    "read error",
    "invalid data",
    "corrupt",
];

const SERIOUS_FFMPEG_PATTERNS: &[&str] = &[
    "invalid timestamp",
    "corrupt",
    "packet corrupt",
    "error while decoding",
    "missing picture",
    "invalid data",
    "decode_slice_header error",
    "no frame!",
];

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub seq: u64,
    pub text: String,
}

#[derive(Default)]
struct LogStore {
    entries: Vec<LogEntry>,
    next_seq: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FinalizeKind {
    Finalize,
    Verify,
    Remux,
}

#[derive(Debug, Clone)]
struct FinalizeTask {
    job_id: String,
    ts_file: String,
    format: String,
    profile: String,
    kind: FinalizeKind,
}

pub struct CaptureManager {
    jobs: Mutex<Vec<CaptureJob>>,
    logs: Mutex<LogStore>,
    tools: Mutex<Tools>,
    reserved: Mutex<HashSet<String>>,
    finalize_tx: mpsc::Sender<FinalizeTask>,
    next_job: AtomicU64,
}

impl CaptureManager {
    pub fn new(tools: Tools) -> Arc<Self> {
        let (finalize_tx, finalize_rx) = mpsc::channel::<FinalizeTask>();
        let manager = Arc::new(Self {
            jobs: Mutex::new(Vec::new()),
            logs: Mutex::new(LogStore::default()),
            tools: Mutex::new(tools),
            reserved: Mutex::new(HashSet::new()),
            finalize_tx,
            next_job: AtomicU64::new(1),
        });
        let weak = Arc::downgrade(&manager);
        thread::Builder::new()
            .name("kagestream-finalize".into())
            .spawn(move || finalize_worker(weak, finalize_rx))
            .expect("fil de finalisation");
        manager
    }

    pub fn set_tools(&self, tools: Tools) {
        *self.tools.lock().unwrap() = tools;
    }

    pub fn tools(&self) -> Tools {
        self.tools.lock().unwrap().clone()
    }

    pub fn log(&self, text: impl Into<String>) {
        let text = text.into();
        let mut logs = self.logs.lock().unwrap();
        let seq = logs.next_seq;
        logs.next_seq += 1;
        logs.entries.push(LogEntry { seq, text });
        if logs.entries.len() > MAX_LOG_LINES {
            let excess = logs.entries.len() - MAX_LOG_LINES;
            logs.entries.drain(0..excess);
        }
    }

    fn log_job(&self, job_id: &str, text: impl AsRef<str>) {
        let label = self
            .jobs
            .lock()
            .unwrap()
            .iter()
            .find(|job| job.id == job_id)
            .map(|job| job.label.clone())
            .unwrap_or_else(|| job_id.to_string());
        let text = text.as_ref();
        if text.is_empty() {
            self.log("");
        } else {
            self.log(format!("[{label}] {text}"));
        }
    }

    pub fn logs_since(&self, since: Option<u64>) -> (Vec<LogEntry>, u64) {
        let logs = self.logs.lock().unwrap();
        let entries = logs
            .entries
            .iter()
            .filter(|entry| since.is_none_or(|seq| entry.seq >= seq))
            .cloned()
            .collect();
        (entries, logs.next_seq)
    }

    pub fn jobs(&self) -> Vec<CaptureJob> {
        self.jobs.lock().unwrap().clone()
    }

    fn find_job(&self, job_id: &str) -> Option<CaptureJob> {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .find(|job| job.id == job_id)
            .cloned()
    }

    fn update_job(&self, job_id: &str, update: impl FnOnce(&mut CaptureJob)) {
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

    fn next_job_id(&self) -> String {
        let counter = self.next_job.fetch_add(1, Ordering::Relaxed);
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or(0);
        format!("cap-{millis}-{counter}")
    }

    pub fn start_capture(
        self: &Arc<Self>,
        mut request: StartCaptureRequest,
    ) -> Result<CaptureJob, String> {
        request.url = request.url.trim().to_string();
        if request.url.is_empty() {
            return Err("Lien manquant.".into());
        }
        let headers = parse_headers(&request.headers_text)?;
        if request.folder.trim().is_empty() {
            request.folder = std::env::current_dir()
                .map_err(|error| format!("Dossier courant inaccessible : {error}"))?
                .display()
                .to_string();
        }
        if !Path::new(&request.folder).exists() {
            return Err(format!(
                "Dossier de sortie introuvable : {}",
                request.folder
            ));
        }
        request.filename = safe_filename(&request.filename, "stream");
        request.video_bitrate_kbps = normalize_video_bitrate(request.video_bitrate_kbps);

        let job = CaptureJob::new(self.next_job_id(), &request, headers);
        let job_id = job.id.clone();
        self.jobs.lock().unwrap().push(job.clone());

        if request.schedule_start.is_some() {
            let manager = Arc::clone(self);
            thread::spawn(move || manager.schedule_worker(job_id, request));
        } else {
            self.prepare_and_start(&job_id);
        }
        Ok(job)
    }

    pub fn start_scheduled_captures(
        self: &Arc<Self>,
        mut request: StartCaptureRequest,
    ) -> Result<Vec<CaptureJob>, String> {
        let slots = request.schedule_slots.clone();
        if slots.is_empty() {
            return self.start_capture(request).map(|job| vec![job]);
        }
        validate_schedule_slots(&slots)?;
        request.schedule_slots.clear();
        let base_filename = request.filename.trim().to_string();
        let mut jobs = Vec::new();
        for (index, slot) in slots.iter().enumerate() {
            let mut slot_request = request.clone();
            slot_request.schedule_start = Some(slot.start);
            slot_request.schedule_end = slot.end;
            slot_request.filename = scheduled_filename(&base_filename, index + 1, slots.len());
            jobs.push(self.start_capture(slot_request)?);
        }
        Ok(jobs)
    }

    fn schedule_worker(self: Arc<Self>, job_id: String, request: StartCaptureRequest) {
        let start_at = request.schedule_start.unwrap_or_else(now_seconds);
        loop {
            let cancelled = self
                .find_job(&job_id)
                .map(|job| job.schedule_cancelled)
                .unwrap_or(true);
            if cancelled {
                return;
            }
            let remaining = start_at - now_seconds();
            if remaining <= 0.0 {
                break;
            }
            thread::sleep(Duration::from_millis(250).min(Duration::from_secs_f64(remaining)));
        }
        if self
            .find_job(&job_id)
            .map(|job| job.schedule_cancelled)
            .unwrap_or(true)
        {
            return;
        }

        self.log_job(
            &job_id,
            "[INFO] Heure de début atteinte — lancement de l’enregistrement programmé.",
        );
        if let Some(end_at) = request.schedule_end {
            let manager = Arc::clone(&self);
            let end_job = job_id.clone();
            thread::spawn(move || manager.watch_schedule_end(end_job, end_at));
        }
        self.prepare_and_start(&job_id);
    }

    fn watch_schedule_end(self: Arc<Self>, job_id: String, end_at: f64) {
        while now_seconds() < end_at {
            match self.find_job(&job_id) {
                Some(job)
                    if !job.cancel_requested
                        && matches!(
                            job.state,
                            CaptureState::Pending
                                | CaptureState::Recording
                                | CaptureState::Reconnecting
                        ) => {}
                _ => return,
            }
            thread::sleep(Duration::from_millis(500));
        }
        let should_stop = self.find_job(&job_id).is_some_and(|job| {
            matches!(
                job.state,
                CaptureState::Recording | CaptureState::Reconnecting
            )
        });
        if should_stop {
            self.log_job(
                &job_id,
                "[INFO] Heure de fin atteinte — arrêt automatique programmé.",
            );
            self.stop(&job_id);
        }
    }

    fn reserve_ts_path(&self, folder: &str, filename: &str) -> String {
        let stem = safe_filename(filename, "capture");
        let mut reserved = self.reserved.lock().unwrap();
        let mut counter = 1u32;
        loop {
            let name = if counter == 1 {
                format!("{stem}.ts")
            } else {
                format!("{stem}-{counter}.ts")
            };
            let candidate = Path::new(folder).join(name).display().to_string();
            if !reserved.contains(&candidate) && !Path::new(&candidate).exists() {
                reserved.insert(candidate.clone());
                return candidate;
            }
            counter += 1;
        }
    }

    fn prepare_and_start(self: &Arc<Self>, job_id: &str) {
        let Some(job) = self.find_job(job_id) else {
            return;
        };
        let ts_file = self.reserve_ts_path(&job.folder, &job.filename);
        self.update_job(job_id, |job| {
            job.current_ts_file = ts_file.clone();
            job.current_segment = ts_file.clone();
            job.final_file = ts_file;
            job.state = CaptureState::Recording;
        });
        let manager = Arc::clone(self);
        let worker_job = job_id.to_string();
        thread::spawn(move || manager.record_worker(worker_job));
    }

    fn record_worker(self: Arc<Self>, job_id: String) {
        let Some(job) = self.find_job(&job_id) else {
            return;
        };
        let ts_file = job.current_ts_file.clone();
        let tools = self.tools();

        self.log_job(&job_id, "");
        let detection = detect_capture_source(
            &tools,
            &job.url,
            &job.quality,
            &job.twitch_preference,
            &job.headers,
        );
        let Some(backend) = detection.backend else {
            self.log_job(
                &job_id,
                format!("Aucune source exploitable : {}", detection.details),
            );
            self.fail_job(
                &job_id,
                format!(
                    "Source non reconnue (Streamlink et FFmpeg n’ont pas trouvé de flux lisible). {}",
                    detection.details
                ),
            );
            return;
        };
        let headers = detection.headers;
        self.update_job(&job_id, |job| {
            job.runtime_headers = headers.clone();
            job.auto_headers = detection.auto_headers;
        });
        self.log_job(
            &job_id,
            format!("Source détectée : {backend} — {}", detection.details),
        );
        if detection.auto_headers {
            self.log_job(
                &job_id,
                "En-têtes HTTP automatiques appliqués (navigateur, Referer et Origin).",
            );
        }
        let launch = match self.capture_launch(&tools, backend, &job, &headers, Path::new(&ts_file))
        {
            Ok(launch) => launch,
            Err(message) => {
                self.fail_job(&job_id, message);
                return;
            }
        };

        self.update_job(&job_id, |job| {
            job.active_backend = backend.to_string();
            job.recording_start = Some(now_seconds());
            job.state = CaptureState::Recording;
        });
        self.log_job(
            &job_id,
            format!("Débit vidéo cible : {} kb/s", job.video_bitrate_kbps),
        );
        self.log_capture_launch(&job_id, backend, &launch);

        let mut returncode = match self.spawn_launch_and_read(&job_id, &launch) {
            Ok(code) => code,
            Err(error) => {
                self.fail_job(&job_id, format!("Impossible de lancer {backend} : {error}"));
                return;
            }
        };

        let mut segments = vec![ts_file.clone()];
        while returncode != 0 && !self.is_cancelled(&job_id) {
            match self.attempt_reconnect(&job_id, &ts_file, backend, segments.len()) {
                Some((spawned, segment)) => {
                    segments.push(segment);
                    returncode = self.read_spawned(&job_id, spawned);
                }
                None => break,
            }
        }

        let merged = merge_segments(&job_id, &self, &segments);
        self.update_job(&job_id, |job| job.current_ts_file = merged.clone());
        let has_data = Path::new(&merged)
            .metadata()
            .map(|metadata| metadata.len() > 0)
            .unwrap_or(false);
        if self.is_cancelled(&job_id) {
            self.log_job(&job_id, "Enregistrement arrêté par l’utilisateur.");
            if has_data {
                self.log_job(&job_id, format!("Fichier conservé : {merged}"));
                self.enqueue_finalize(&job_id, &merged, &job.output_format, &job.profile);
            } else {
                self.log_job(&job_id, "Aucune donnée vidéo n’a été enregistrée.");
                self.update_job(&job_id, |job| job.state = CaptureState::Cancelled);
            }
        } else if returncode == 0 {
            self.log_job(&job_id, "Enregistrement terminé.");
            if has_data {
                self.enqueue_finalize(&job_id, &merged, &job.output_format, &job.profile);
            } else {
                self.fail_job(&job_id, "Fichier vide");
            }
        } else if has_data {
            self.log_job(
                &job_id,
                format!("{backend} s’est arrêté avec le code {returncode}, mais la partie déjà enregistrée est conservée."),
            );
            self.enqueue_finalize(&job_id, &merged, &job.output_format, &job.profile);
        } else {
            self.fail_job(&job_id, format!("{backend} a quitté avec une erreur"));
        }
    }

    fn is_cancelled(&self, job_id: &str) -> bool {
        self.find_job(job_id)
            .map(|job| job.cancel_requested)
            .unwrap_or(true)
    }

    fn fail_job(&self, job_id: &str, message: impl Into<String>) {
        let message = message.into();
        self.log_job(job_id, format!("Erreur : {message}"));
        self.update_job(job_id, |job| {
            job.error = message;
            job.state = CaptureState::Error;
        });
    }

    fn capture_launch(
        &self,
        tools: &Tools,
        backend: &str,
        job: &CaptureJob,
        headers: &[crate::headers::HttpHeader],
        output: &Path,
    ) -> Result<CaptureLaunch, String> {
        if tools.ffmpeg.is_none() {
            return Err("FFmpeg est nécessaire pour encoder la capture au débit choisi.".into());
        }
        if backend == "Streamlink" {
            let producer = streamlink_record_command(
                tools,
                &job.url,
                &job.quality,
                &job.twitch_preference,
                headers,
                &job.audio_languages,
            )
            .ok_or_else(|| "Streamlink introuvable".to_string())?;
            let audio_indexes = if job.audio_languages.is_empty() {
                job.audio_indexes.as_slice()
            } else {
                &[]
            };
            let consumer =
                ffmpeg_encode_stdin_command(tools, job.video_bitrate_kbps, output, audio_indexes)
                    .ok_or_else(|| "FFmpeg introuvable".to_string())?;
            Ok(CaptureLaunch::Pipeline { producer, consumer })
        } else {
            let command = ffmpeg_direct_record_command(
                tools,
                &job.url,
                headers,
                output,
                job.video_bitrate_kbps,
                &job.audio_indexes,
            )
            .ok_or_else(|| "FFmpeg introuvable".to_string())?;
            Ok(CaptureLaunch::Single(command))
        }
    }

    fn log_capture_launch(&self, job_id: &str, backend: &str, launch: &CaptureLaunch) {
        match launch {
            CaptureLaunch::Single(command) => {
                self.log_job(job_id, format!("Commande {backend} :"));
                self.log_job(job_id, redact_command(command));
            }
            CaptureLaunch::Pipeline { producer, consumer } => {
                self.log_job(job_id, format!("Commande {backend} :"));
                self.log_job(job_id, redact_command(producer));
                self.log_job(job_id, "Commande FFmpeg :");
                self.log_job(job_id, redact_command(consumer));
            }
        }
    }

    fn spawn_launch(&self, launch: &CaptureLaunch) -> std::io::Result<SpawnedProcess> {
        match launch {
            CaptureLaunch::Single(command) => spawn_process(command),
            CaptureLaunch::Pipeline { producer, consumer } => spawn_pipeline(producer, consumer),
        }
    }

    fn remember_pids(&self, job_id: &str, spawned: &SpawnedProcess) {
        self.update_job(job_id, |job| {
            job.process_pid = Some(spawned.leader_pid());
            job.process_pid_aux = spawned.aux_pid();
        });
    }

    fn clear_pids(&self, job_id: &str) {
        self.update_job(job_id, |job| {
            job.process_pid = None;
            job.process_pid_aux = None;
        });
    }

    fn spawn_launch_and_read(
        self: &Arc<Self>,
        job_id: &str,
        launch: &CaptureLaunch,
    ) -> Result<i32, String> {
        let spawned = self
            .spawn_launch(launch)
            .map_err(|error| error.to_string())?;
        self.remember_pids(job_id, &spawned);
        Ok(self.read_spawned(job_id, spawned))
    }

    fn read_spawned(self: &Arc<Self>, job_id: &str, mut spawned: SpawnedProcess) -> i32 {
        let pid = spawned.leader_pid();
        let output = spawned.output;

        for line in BufReader::new(output).lines().map_while(Result::ok) {
            let line = line.trim_end().to_string();
            self.log_job(job_id, &line);
            if BAD_STREAM_PATTERNS
                .iter()
                .any(|pattern| line.to_ascii_lowercase().contains(pattern))
            {
                let count = self
                    .find_job(job_id)
                    .map(|job| job.warning_count + 1)
                    .unwrap_or(1);
                self.update_job(job_id, |job| {
                    job.warning_count = count;
                    job.stream_health = if count >= 5 {
                        "instable".into()
                    } else {
                        "à surveiller".into()
                    };
                    job.last_health_report = format!("{count} signal(aux) suspect(s)");
                });
                self.log_job(job_id, format!("⚠️ Signal suspect #{count} : {line}"));
            }
        }
        let code = spawned
            .child
            .wait()
            .map(|status| status.code().unwrap_or(1))
            .unwrap_or(1);
        if let Some(producer) = spawned.producer.as_mut() {
            let _ = producer.wait();
        }
        self.clear_pids(job_id);
        let _ = pid;
        code
    }

    fn attempt_reconnect(
        self: &Arc<Self>,
        job_id: &str,
        ts_file: &str,
        previous_backend: &str,
        segment_number: usize,
    ) -> Option<(SpawnedProcess, String)> {
        self.log_job(
            job_id,
            format!(
                "[INFO] Flux {previous_backend} interrompu — tentative de reconnexion pendant {}s.",
                RECONNECT_WINDOW.as_secs()
            ),
        );
        self.update_job(job_id, |job| job.state = CaptureState::Reconnecting);
        let deadline = Instant::now() + RECONNECT_WINDOW;
        while Instant::now() < deadline && !self.is_cancelled(job_id) {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .unwrap_or_default()
                .as_secs();
            self.log_job(
                job_id,
                format!("[INFO] Nouvelle tentative de reconnexion ({remaining}s avant abandon)"),
            );
            let job = self.find_job(job_id)?;
            let segment = reconnect_segment(ts_file, segment_number as u32);
            let tools = self.tools();
            let headers = if job.runtime_headers.is_empty() {
                &job.headers
            } else {
                &job.runtime_headers
            };
            let Ok(launch) =
                self.capture_launch(&tools, previous_backend, &job, headers, Path::new(&segment))
            else {
                self.sleep_until_cancel(job_id, RECONNECT_RETRY);
                continue;
            };

            let Ok(mut spawned) = self.spawn_launch(&launch) else {
                self.sleep_until_cancel(job_id, RECONNECT_RETRY);
                continue;
            };
            self.remember_pids(job_id, &spawned);
            self.sleep_until_cancel(job_id, RECONNECT_GRACE);
            let has_data = Path::new(&segment)
                .metadata()
                .map(|metadata| metadata.len() > 0)
                .unwrap_or(false);
            let running = !spawned.try_wait_finished();
            if has_data && running && !self.is_cancelled(job_id) {
                self.update_job(job_id, |job| {
                    job.current_ts_file = segment.clone();
                    job.current_segment = segment.clone();
                    job.state = CaptureState::Recording;
                    job.warning_count = 0;
                    job.stream_health = "Non analysé".into();
                    job.last_health_report.clear();
                });
                self.log_job(
                    job_id,
                    "[INFO] Source retrouvée — reprise de l’enregistrement.",
                );
                return Some((spawned, segment));
            }

            spawned.kill_all(SIGKILL);
            let _ = spawned.wait_all();
            self.clear_pids(job_id);
            let _ = fs::remove_file(&segment);
            self.sleep_until_cancel(job_id, RECONNECT_RETRY);
        }

        if !self.is_cancelled(job_id) {
            self.log_job(
                job_id,
                format!(
                    "[INFO] Reconnexion impossible après {}s — arrêt de l’enregistrement.",
                    RECONNECT_WINDOW.as_secs()
                ),
            );
        }
        None
    }

    fn sleep_until_cancel(&self, job_id: &str, duration: Duration) {
        let end = Instant::now() + duration;
        while Instant::now() < end && !self.is_cancelled(job_id) {
            thread::sleep(Duration::from_millis(100));
        }
    }

    pub fn stop(self: &Arc<Self>, job_id: &str) {
        let Some(job) = self.find_job(job_id) else {
            return;
        };
        if job.cancel_requested {
            return;
        }
        self.update_job(job_id, |job| job.cancel_requested = true);
        if job.state == CaptureState::Pending {
            self.update_job(job_id, |job| {
                job.schedule_cancelled = true;
                job.state = CaptureState::Cancelled;
            });
            self.log_job(job_id, "[INFO] Programmation annulée avant le démarrage.");
            return;
        }
        let manager = Arc::clone(self);
        let id = job_id.to_string();
        thread::spawn(move || manager.stop_worker(&id));
    }

    fn stop_worker(self: Arc<Self>, job_id: &str) {
        let (pid, aux) = self
            .find_job(job_id)
            .map(|job| (job.process_pid, job.process_pid_aux))
            .unwrap_or((None, None));
        if let Some(pid) = pid {
            escalate_process_group(pid);
        }
        if let Some(aux) = aux {
            escalate_process_group(aux);
        }
        let ts_file = self
            .find_job(job_id)
            .map(|job| job.current_ts_file)
            .unwrap_or_default();
        if !ts_file.is_empty() && Path::new(&ts_file).exists() {
            self.log_job(job_id, "Vérification de la fermeture du fichier TS...");
            if crate::tools::wait_file_stable(
                Path::new(&ts_file),
                Duration::from_secs(2),
                Duration::from_secs(20),
            ) {
                self.log_job(job_id, "[INFO] Fichier TS fermé correctement.");
            } else {
                self.log_job(
                    job_id,
                    "[INFO] Un processus garde encore le fichier TS ouvert après l’arrêt — il peut rester incomplet.",
                );
            }
        }
    }

    pub fn cut_job(
        self: &Arc<Self>,
        job_id: &str,
        start_seconds: f64,
        end_seconds: f64,
    ) -> Result<(), String> {
        if !start_seconds.is_finite() || !end_seconds.is_finite() || start_seconds < 0.0 {
            return Err("Bornes de découpe invalides.".into());
        }
        if end_seconds <= start_seconds {
            return Err("Le début doit être avant la fin.".into());
        }
        let Some(job) = self.find_job(job_id) else {
            return Err("Capture introuvable.".into());
        };
        if job.state != CaptureState::Finished {
            return Err("La capture n’est pas encore terminée.".into());
        }
        let source = job.final_file;
        if source.is_empty() || !Path::new(&source).is_file() {
            return Err("Fichier source introuvable.".into());
        }
        let tools = self.tools();
        if tools.ffmpeg.is_none() {
            return Err("FFmpeg est nécessaire pour découper la vidéo.".into());
        }
        if let Some(total) =
            crate::timecode::probe_duration(tools.ffprobe.as_deref(), Path::new(&source))
            && end_seconds > total + 1.0
        {
            return Err("La fin dépasse la durée totale de la vidéo.".into());
        }
        let manager = Arc::clone(self);
        let worker_job = job_id.to_string();
        thread::spawn(move || manager.cut_worker(&worker_job, start_seconds, end_seconds));
        Ok(())
    }

    fn cut_worker(self: Arc<Self>, job_id: &str, start_seconds: f64, end_seconds: f64) {
        let Some(job) = self.find_job(job_id) else {
            return;
        };
        let tools = self.tools();
        let Some(ffmpeg) = tools.ffmpeg.as_ref() else {
            self.log_job(
                job_id,
                "[Découpe] Impossible : FFmpeg ou fichier source introuvable.",
            );
            return;
        };
        let source = job.final_file;
        if source.is_empty() || !Path::new(&source).is_file() {
            self.log_job(
                job_id,
                "[Découpe] Impossible : FFmpeg ou fichier source introuvable.",
            );
            return;
        }
        let output = cut_output_path(&source);
        let command = vec![
            ffmpeg.display().to_string(),
            "-y".into(),
            "-ss".into(),
            crate::timecode::format_timecode(start_seconds),
            "-to".into(),
            crate::timecode::format_timecode(end_seconds),
            "-i".into(),
            source.clone(),
            "-c".into(),
            "copy".into(),
            output.clone(),
        ];
        self.log_job(
            job_id,
            format!("[Découpe] Commande FFmpeg : {}", command.join(" ")),
        );
        let timeout = finalize_timeout(&source, CUT_TIMEOUT_BASE, CUT_TIMEOUT_PER_GB);
        match self.run_process(job_id, &command, Duration::from_secs(timeout), "Découpe") {
            Ok(result)
                if !result.timed_out
                    && result.exit_code == 0
                    && Path::new(&output)
                        .metadata()
                        .map(|metadata| metadata.len() > 0)
                        .unwrap_or(false) =>
            {
                self.update_job(job_id, |job| job.cut_file = output.clone());
                self.log_job(job_id, format!("[Découpe] Fichier coupé : {output}"));
            }
            Ok(result) if result.timed_out => {
                self.log_job(
                    job_id,
                    format!("[Découpe] Délai de {timeout} s dépassé — découpe interrompue."),
                );
            }
            Ok(_) => self.log_job(job_id, "[Découpe] Échec de la découpe."),
            Err(error) => self.log_job(job_id, format!("[Découpe] Erreur : {error}")),
        }
    }

    pub fn remove_job(&self, job_id: &str) -> bool {
        let mut jobs = self.jobs.lock().unwrap();
        let Some(job) = jobs.iter().find(|job| job.id == job_id) else {
            return false;
        };
        if job.state.is_active() || job.state == CaptureState::Pending {
            return false;
        }
        jobs.retain(|job| job.id != job_id);
        true
    }

    pub fn clear_finished(&self) {
        self.jobs.lock().unwrap().retain(|job| !job.state.is_done());
    }

    pub fn shutdown(&self) {
        let jobs = self.jobs.lock().unwrap().clone();
        for job in jobs {
            self.update_job(&job.id, |job| {
                job.cancel_requested = true;
                job.schedule_cancelled = true;
            });
            if let Some(pid) = job.process_pid {
                kill_process_group(pid, SIGTERM);
            }
            if let Some(pid) = job.process_pid_aux {
                kill_process_group(pid, SIGTERM);
            }
        }
    }

    fn enqueue_finalize(&self, job_id: &str, ts_file: &str, format: &str, profile: &str) {
        self.update_job(job_id, |job| job.state = CaptureState::WaitingFinalize);
        let _ = self.finalize_tx.send(FinalizeTask {
            job_id: job_id.to_string(),
            ts_file: ts_file.to_string(),
            format: format.to_string(),
            profile: profile.to_string(),
            kind: FinalizeKind::Finalize,
        });
    }

    pub fn resolve_decision(&self, job_id: &str, choice: &str) {
        let Some(job) = self.find_job(job_id) else {
            return;
        };
        let ts_file = job.pending_ts_file.clone();
        if ts_file.is_empty() {
            return;
        }
        match choice {
            "verify" => {
                self.update_job(job_id, |job| job.state = CaptureState::WaitingFinalize);
                let _ = self.finalize_tx.send(FinalizeTask {
                    job_id: job_id.to_string(),
                    ts_file,
                    format: job.pending_fmt.clone(),
                    profile: job.profile.clone(),
                    kind: FinalizeKind::Verify,
                });
            }
            "remux_directly" | "continue_remux" => {
                self.update_job(job_id, |job| job.state = CaptureState::WaitingFinalize);
                let _ = self.finalize_tx.send(FinalizeTask {
                    job_id: job_id.to_string(),
                    ts_file,
                    format: job.pending_fmt.clone(),
                    profile: job.profile.clone(),
                    kind: FinalizeKind::Remux,
                });
            }
            "try_mkv" => {
                self.update_job(job_id, |job| {
                    job.state = CaptureState::WaitingFinalize;
                    job.pending_fmt = "mkv".into();
                });
                let _ = self.finalize_tx.send(FinalizeTask {
                    job_id: job_id.to_string(),
                    ts_file,
                    format: "mkv".into(),
                    profile: "copy".into(),
                    kind: FinalizeKind::Remux,
                });
            }
            "keep_ts" => {
                self.update_job(job_id, |job| {
                    job.final_file = job.pending_ts_file.clone();
                    job.state = CaptureState::Finished;
                });
                self.log_job(job_id, "Fichier TS conservé sans remux.");
            }
            _ => {}
        }
    }

    fn do_finalize(self: &Arc<Self>, task: &FinalizeTask) {
        match task.kind {
            FinalizeKind::Verify => self.do_verify(task),
            FinalizeKind::Remux => self.do_remux(task),
            FinalizeKind::Finalize => {
                if task.profile != "copy" {
                    self.update_job(&task.job_id, |job| job.state = CaptureState::Converting);
                    self.check_health(&task.job_id, &task.ts_file);
                    self.do_transcode(task);
                } else if task.format == "ts" {
                    self.check_health(&task.job_id, &task.ts_file);
                    self.update_job(&task.job_id, |job| {
                        job.final_file = task.ts_file.clone();
                        job.state = CaptureState::Finished;
                    });
                    self.log_job(&task.job_id, format!("Fichier final : {}", task.ts_file));
                } else {
                    self.update_job(&task.job_id, |job| {
                        job.pending_ts_file = task.ts_file.clone();
                        job.pending_fmt = task.format.clone();
                        job.state = CaptureState::DecisionRemux;
                    });
                }
            }
        }
    }

    fn do_verify(self: &Arc<Self>, task: &FinalizeTask) {
        self.update_job(&task.job_id, |job| job.state = CaptureState::Verifying);
        let healthy = self.check_health(&task.job_id, &task.ts_file);
        let report = format!(
            "État général : {}\n\nDétails complets dans le journal technique.",
            if healthy { "OK" } else { "problème détecté" }
        );
        self.update_job(&task.job_id, |job| {
            job.last_health_report = report;
            job.pending_ts_file = task.ts_file.clone();
            job.pending_fmt = task.format.clone();
            job.state = CaptureState::DecisionPostVerify;
        });
    }

    fn check_health(self: &Arc<Self>, job_id: &str, file_path: &str) -> bool {
        let tools = self.tools();
        let Some(ffmpeg) = tools.ffmpeg.as_ref() else {
            let message = "Analyse impossible : FFmpeg ou fichier introuvable.";
            self.log_job(job_id, message);
            self.update_job(job_id, |job| job.last_health_report = message.into());
            return false;
        };
        if !Path::new(file_path).exists() {
            let message = "Analyse impossible : FFmpeg ou fichier introuvable.";
            self.log_job(job_id, message);
            self.update_job(job_id, |job| job.last_health_report = message.into());
            return false;
        }

        self.log_job(job_id, "");
        self.log_job(job_id, "===== Analyse santé du fichier =====");
        self.log_job(job_id, format!("Fichier analysé : {file_path}"));
        let command = vec![
            ffmpeg.display().to_string(),
            "-v".into(),
            "warning".into(),
            "-i".into(),
            file_path.into(),
            "-f".into(),
            "null".into(),
            "-".into(),
        ];
        self.log_job(job_id, format!("Commande analyse : {}", command.join(" ")));

        let timeout = finalize_timeout(file_path, HEALTH_TIMEOUT_BASE, HEALTH_TIMEOUT_PER_GB);
        match self.run_process(
            job_id,
            &command,
            Duration::from_secs(timeout),
            "Analyse du TS",
        ) {
            Ok(result) => {
                let mut serious = 0usize;
                let mut corrupt = 0usize;
                let mut dts = 0usize;
                let mut timestamps = 0usize;
                for line in &result.lines {
                    let lower = line.to_ascii_lowercase();
                    if SERIOUS_FFMPEG_PATTERNS
                        .iter()
                        .any(|pattern| lower.contains(pattern))
                    {
                        serious += 1;
                    }
                    if lower.contains("corrupt") {
                        corrupt += 1;
                    }
                    if lower.contains("dts") {
                        dts += 1;
                    }
                    if lower.contains("timestamp") || lower.contains("pts") {
                        timestamps += 1;
                    }
                }
                if result.timed_out {
                    serious += 1;
                }
                if result.exit_code != 0 && !result.timed_out {
                    serious += 1;
                }
                let report = if serious > 0 {
                    format!(
                        "Problème probable : {serious} alerte(s) sérieuse(s), {} avertissement(s) total.",
                        result.lines.len()
                    )
                } else if !result.lines.is_empty() {
                    format!("À surveiller : {} avertissement(s).", result.lines.len())
                } else {
                    "OK : aucun problème évident détecté par FFmpeg.".into()
                };
                self.log_job(job_id, &report);
                self.update_job(job_id, |job| {
                    job.last_health_report = format!(
                        "{report}\nPaquets corrompus : {corrupt} — erreurs DTS : {dts} — timestamps invalides : {timestamps}"
                    );
                    job.stream_health = if serious > 0 {
                        "problème détecté".into()
                    } else if !result.lines.is_empty() {
                        "à surveiller".into()
                    } else {
                        "OK".into()
                    };
                });
                serious == 0
            }
            Err(error) => {
                let report = format!("Analyse impossible : {error}");
                self.log_job(job_id, &report);
                self.update_job(job_id, |job| {
                    job.last_health_report = report;
                    job.stream_health = "analyse impossible".into();
                });
                false
            }
        }
    }

    fn do_remux(self: &Arc<Self>, task: &FinalizeTask) {
        self.update_job(&task.job_id, |job| job.state = CaptureState::Remuxing);
        let tools = self.tools();
        let Some(ffmpeg) = tools.ffmpeg.as_ref() else {
            self.fail_job(&task.job_id, "Remux impossible : FFmpeg introuvable");
            return;
        };
        if !Path::new(&task.ts_file).exists() {
            self.fail_job(&task.job_id, "Remux impossible : fichier TS introuvable");
            return;
        }
        let output = replace_extension(&task.ts_file, &task.format);
        let attempts: [(&[&str], &str); 3] = [
            (
                &[
                    "-map",
                    "0:v?",
                    "-map",
                    "0:a?",
                    "-map",
                    "0:s?",
                    "-c",
                    "copy",
                    "-bsf:a",
                    "aac_adtstoasc",
                ],
                "vidéo + audio + sous-titres",
            ),
            (
                &[
                    "-map",
                    "0:v:0?",
                    "-map",
                    "0:a?",
                    "-c",
                    "copy",
                    "-bsf:a",
                    "aac_adtstoasc",
                ],
                "vidéo + audio, sous-titres exclus",
            ),
            (
                &["-map", "0:v:0?", "-map", "0:a:0?", "-c", "copy"],
                "vidéo + première piste audio, sans filtre",
            ),
        ];
        self.log_job(&task.job_id, "");
        self.log_job(&task.job_id, "[INFO] Remux lancé");

        let mut expired = false;
        for (index, (extra, label)) in attempts.iter().enumerate() {
            let mut command = vec![
                ffmpeg.display().to_string(),
                "-y".into(),
                "-i".into(),
                task.ts_file.clone(),
            ];
            command.extend(extra.iter().map(|value| value.to_string()));
            command.push(output.clone());
            self.log_job(
                &task.job_id,
                if index == 0 {
                    format!("Commande FFmpeg : {}", command.join(" "))
                } else {
                    format!("Nouvelle tentative ({label}) : {}", command.join(" "))
                },
            );
            let timeout = finalize_timeout(&task.ts_file, REMUX_TIMEOUT_BASE, REMUX_TIMEOUT_PER_GB);
            let result = self.run_process(
                &task.job_id,
                &command,
                Duration::from_secs(timeout),
                "Remux",
            );
            let success = result.as_ref().is_ok_and(|result| {
                !result.timed_out
                    && result.exit_code == 0
                    && Path::new(&output)
                        .metadata()
                        .map(|metadata| metadata.len() > 0)
                        .unwrap_or(false)
            });
            if success {
                self.update_job(&task.job_id, |job| {
                    job.final_file = output.clone();
                    job.state = CaptureState::Finished;
                });
                self.log_job(&task.job_id, format!("Remux terminé : {output}"));
                return;
            }
            expired = result.is_ok_and(|result| result.timed_out);
            if expired {
                break;
            }
            if index + 1 < attempts.len() {
                self.log_job(
                    &task.job_id,
                    "Remux impossible avec ce mapping (flux incompatibles avec le conteneur). Nouvelle tentative avec un mapping réduit...",
                );
            }
        }
        if task.format == "mp4" {
            self.log_job(&task.job_id, "MP4 impossible. Proposition de remux en MKV.");
            self.update_job(&task.job_id, |job| {
                job.pending_ts_file = task.ts_file.clone();
                job.pending_fmt = "mkv".into();
                job.state = CaptureState::DecisionMkv;
            });
        } else {
            let message = if expired {
                "Délai de remux dépassé — FFmpeg a été arrêté de force.".to_string()
            } else {
                "FFmpeg n’a pas réussi à remuxer ce fichier, même avec un mapping réduit."
                    .to_string()
            };
            self.log_job(&task.job_id, format!("{message} Le TS est conservé."));
            self.update_job(&task.job_id, |job| {
                job.error = message;
                job.final_file = task.ts_file.clone();
                job.state = CaptureState::Error;
            });
        }
    }

    fn do_transcode(self: &Arc<Self>, task: &FinalizeTask) {
        let tools = self.tools();
        let Some(ffmpeg) = tools.ffmpeg.as_ref() else {
            self.fail_job(&task.job_id, "Conversion impossible : FFmpeg introuvable");
            return;
        };
        if !Path::new(&task.ts_file).exists() {
            self.fail_job(
                &task.job_id,
                "Conversion impossible : fichier TS introuvable",
            );
            return;
        }
        let bitrate = self
            .find_job(&task.job_id)
            .map(|job| job.video_bitrate_kbps)
            .unwrap_or_else(crate::model::default_video_bitrate_kbps);
        let (label, encoders, extra): (&str, &[&str], Vec<String>) = match task.profile.as_str() {
            "h264_aac" => {
                let mut extra = video_encode_args(bitrate, "medium");
                extra.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "192k".into()]);
                ("H.264 + AAC", &["libx264", "aac"], extra)
            }
            "av1_opus" => {
                let bitrate = normalize_video_bitrate(bitrate);
                (
                    "AV1 + Opus",
                    &["libsvtav1", "libopus"],
                    vec![
                        "-c:v".into(),
                        "libsvtav1".into(),
                        "-preset".into(),
                        "10".into(),
                        "-b:v".into(),
                        format!("{bitrate}k"),
                        "-pix_fmt".into(),
                        "yuv420p".into(),
                        "-c:a".into(),
                        "libopus".into(),
                        "-b:a".into(),
                        "160k".into(),
                    ],
                )
            }
            other => {
                self.fail_job(
                    &task.job_id,
                    format!("Profil de conversion inconnu : {other}"),
                );
                return;
            }
        };
        let missing: Vec<&str> = encoders
            .iter()
            .copied()
            .filter(|encoder| !self.encoder_available(encoder))
            .collect();
        if !missing.is_empty() {
            self.fail_job(
                &task.job_id,
                format!(
                    "Ce build de FFmpeg ne contient pas les encodeurs nécessaires : {}. Le fichier TS original est conservé.",
                    missing.join(", ")
                ),
            );
            return;
        }

        let mut output = replace_extension(&task.ts_file, &task.format);
        if output == task.ts_file {
            output = replace_extension(&task.ts_file, &format!("converti.{}", task.format));
        }
        let mut command = vec![
            ffmpeg.display().to_string(),
            "-y".into(),
            "-hide_banner".into(),
            "-i".into(),
            task.ts_file.clone(),
            "-map".into(),
            "0:v:0".into(),
            "-map".into(),
            "0:a?".into(),
            "-map_metadata".into(),
            "0".into(),
        ];
        command.extend(extra);
        if task.format == "mp4" {
            command.extend(["-movflags".into(), "+faststart".into()]);
        }
        command.push(output.clone());
        self.log_job(&task.job_id, "");
        self.log_job(
            &task.job_id,
            format!("Conversion {label} après capture : {}", command.join(" ")),
        );
        let timeout = finalize_timeout(
            &task.ts_file,
            TRANSCODE_TIMEOUT_BASE,
            TRANSCODE_TIMEOUT_PER_GB,
        );
        match self.run_process(
            &task.job_id,
            &command,
            Duration::from_secs(timeout),
            &format!("Conversion {label}"),
        ) {
            Ok(result)
                if !result.timed_out && result.exit_code == 0 && Path::new(&output).is_file() =>
            {
                self.update_job(&task.job_id, |job| {
                    job.final_file = output.clone();
                    job.state = CaptureState::Finished;
                });
                self.log_job(&task.job_id, format!("Conversion terminée : {output}"));
            }
            Ok(result) => {
                let message = if result.timed_out {
                    format!("Conversion interrompue : délai de {timeout} s dépassé.")
                } else {
                    "La conversion a échoué ou a été arrêtée.".to_string()
                };
                self.log_job(
                    &task.job_id,
                    format!("{message} Le TS est conservé : {}", task.ts_file),
                );
                self.update_job(&task.job_id, |job| {
                    job.final_file = task.ts_file.clone();
                    job.error = message;
                    job.state = CaptureState::Error;
                });
            }
            Err(error) => self.fail_job(&task.job_id, format!("Erreur de conversion : {error}")),
        }
    }

    fn encoder_available(&self, encoder: &str) -> bool {
        let Some(ffmpeg) = self.tools().ffmpeg else {
            return false;
        };
        let Ok(output) = Command::new(ffmpeg)
            .args(["-hide_banner", "-encoders"])
            .stdin(Stdio::null())
            .output()
        else {
            return false;
        };
        String::from_utf8_lossy(&output.stdout).contains(encoder)
    }

    fn run_process(
        self: &Arc<Self>,
        job_id: &str,
        command: &[String],
        timeout: Duration,
        description: &str,
    ) -> Result<ProcessResult, String> {
        let mut spawned = spawn_process(command).map_err(|error| error.to_string())?;
        let pid = spawned.child.id();
        self.update_job(job_id, |job| job.process_pid = Some(pid));
        let output = spawned.output;
        let manager = Arc::clone(self);
        let reader_job = job_id.to_string();
        let reader = thread::spawn(move || {
            let mut lines = Vec::new();
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                let line = line.trim_end().to_string();
                manager.log_job(&reader_job, &line);
                lines.push(line);
            }
            lines
        });

        let started = Instant::now();
        let mut timed_out = false;
        let status = loop {
            match spawned.child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() >= timeout => {
                    timed_out = true;
                    self.log_job(
                        job_id,
                        format!(
                            "[ERREUR] {description} : {} s écoulées sans fin — arrêt forcé de FFmpeg pour débloquer la file de finalisation.",
                            timeout.as_secs()
                        ),
                    );
                    kill_process_group(pid, SIGKILL);
                    break spawned.child.wait().map_err(|error| error.to_string())?;
                }
                Ok(None) => thread::sleep(Duration::from_millis(100)),
                Err(error) => {
                    kill_process_group(pid, SIGKILL);
                    let _ = spawned.child.wait();
                    return Err(error.to_string());
                }
            }
        };
        let lines = reader.join().unwrap_or_default();
        self.update_job(job_id, |job| job.process_pid = None);
        Ok(ProcessResult {
            exit_code: status.code().unwrap_or(1),
            lines,
            timed_out,
        })
    }
}

struct ProcessResult {
    exit_code: i32,
    lines: Vec<String>,
    timed_out: bool,
}

fn finalize_worker(manager: Weak<CaptureManager>, receiver: mpsc::Receiver<FinalizeTask>) {
    while let Ok(task) = receiver.recv() {
        let Some(manager) = manager.upgrade() else {
            break;
        };
        manager.do_finalize(&task);
    }
}

fn finalize_timeout(file_path: &str, base: u64, per_gb: u64) -> u64 {
    let size_gb = Path::new(file_path)
        .metadata()
        .map(|metadata| metadata.len() as f64 / 1024.0 / 1024.0 / 1024.0)
        .unwrap_or(1.0)
        .max(0.05);
    base + (per_gb as f64 * size_gb) as u64
}

fn replace_extension(path: &str, extension: &str) -> String {
    Path::new(path)
        .with_extension(extension)
        .display()
        .to_string()
}

fn validate_schedule_slots(slots: &[ScheduleSlot]) -> Result<(), String> {
    if slots.is_empty() {
        return Err("Ajoute au moins un créneau.".into());
    }
    for (index, slot) in slots.iter().enumerate() {
        if !slot.start.is_finite() || slot.start <= 0.0 {
            return Err(format!("Créneau {} : heure de début invalide.", index + 1));
        }
        if let Some(end) = slot.end
            && (!end.is_finite() || end <= slot.start)
        {
            return Err(format!(
                "Créneau {} : l’heure de fin doit suivre l’heure de début.",
                index + 1
            ));
        }
    }
    Ok(())
}

fn scheduled_filename(base: &str, index: usize, total: usize) -> String {
    let stem = if base.trim().is_empty() {
        "stream".to_string()
    } else {
        base.trim().to_string()
    };
    if total <= 1 {
        stem
    } else {
        format!("{stem} — créneau {index}")
    }
}

fn cut_output_path(source: &str) -> String {
    let source_path = Path::new(source);
    let parent = source_path.parent().unwrap_or_else(|| Path::new("."));
    let stem = source_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("capture");
    let extension = source_path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("ts");
    let mut counter = 1u32;
    loop {
        let name = if counter == 1 {
            format!("{stem}_coupe.{extension}")
        } else {
            format!("{stem}_coupe{counter}.{extension}")
        };
        let candidate = parent.join(name);
        if !candidate.exists() {
            return candidate.display().to_string();
        }
        counter += 1;
    }
}

fn reconnect_segment(ts_file: &str, attempt: u32) -> String {
    let stem = Path::new(ts_file).with_extension("").display().to_string();
    format!("{stem}.reconnect{attempt}.ts")
}

fn redact_command(command: &[String]) -> String {
    let mut redacted = Vec::with_capacity(command.len());
    let mut index = 0;
    while index < command.len() {
        let argument = &command[index];
        if argument == "--http-header" && index + 1 < command.len() {
            redacted.push(argument.clone());
            redacted.push(redact_header_assignment(&command[index + 1]));
            index += 2;
            continue;
        }
        if argument == "-headers" && index + 1 < command.len() {
            redacted.push(argument.clone());
            redacted.push(redact_header_block(&command[index + 1]));
            index += 2;
            continue;
        }
        if argument == "-user_agent" && index + 1 < command.len() {
            redacted.push(argument.clone());
            redacted.push("***".into());
            index += 2;
            continue;
        }
        redacted.push(argument.clone());
        index += 1;
    }
    redacted.join(" ")
}

fn redact_header_assignment(value: &str) -> String {
    value
        .split_once('=')
        .map(|(name, _)| format!("{name}=***"))
        .unwrap_or_else(|| "***".into())
}

fn redact_header_block(value: &str) -> String {
    value
        .lines()
        .map(|line| {
            line.split_once(':')
                .map(|(name, _)| format!("{name}: ***"))
                .unwrap_or_else(|| "***".into())
        })
        .collect::<Vec<_>>()
        .join("\r\n")
}

pub fn append_segment(primary: &str, segment: &str) -> std::io::Result<()> {
    let mut output = OpenOptions::new().append(true).open(primary)?;
    let mut input = fs::File::open(segment)?;
    std::io::copy(&mut input, &mut output)?;
    output.flush()?;
    fs::remove_file(segment)?;
    Ok(())
}

fn merge_segments(job_id: &str, manager: &Arc<CaptureManager>, segments: &[String]) -> String {
    let mut existing: Vec<&String> = segments
        .iter()
        .filter(|segment| Path::new(segment).is_file())
        .collect();
    if existing.is_empty() {
        return segments.first().cloned().unwrap_or_default();
    }
    existing.sort_by_key(|segment| {
        segments
            .iter()
            .position(|candidate| candidate == *segment)
            .unwrap_or(usize::MAX)
    });
    let primary = existing[0].clone();
    let extras: Vec<&String> = existing.into_iter().skip(1).collect();
    if !extras.is_empty() {
        manager.log_job(
            job_id,
            format!(
                "[INFO] Fusion de {} segments après reconnexion(s).",
                extras.len() + 1
            ),
        );
        let mut merged_any = false;
        for extra in extras {
            match append_segment(&primary, extra) {
                Ok(()) => merged_any = true,
                Err(error) => manager.log_job(
                    job_id,
                    format!("[INFO] Fusion du segment {extra} impossible : {error}"),
                ),
            }
        }
        if merged_any {
            manager.log_job(
                job_id,
                format!("[INFO] Segments fusionnés dans : {primary}"),
            );
        }
    }
    primary
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_custom_headers_in_command_logs() {
        let command = vec![
            "streamlink".to_string(),
            "--http-header".to_string(),
            "Referer=https://example.test/".to_string(),
            "--http-header".to_string(),
            "Cookie=session=abc".to_string(),
            "https://example.test/live".to_string(),
        ];
        let line = redact_command(&command);
        assert!(line.contains("Referer=***"));
        assert!(line.contains("Cookie=***"));
        assert!(!line.contains("session=abc"));
    }

    #[test]
    fn finalize_timeout_grows_with_file_size() {
        let timeout = finalize_timeout("/nonexistent", 120, 60);
        assert!(timeout >= 120);
    }

    #[test]
    fn cut_output_gets_the_original_extension_and_a_suffix() {
        let output = cut_output_path("/tmp/kagestream-cut-test-video.ts");
        assert!(output.ends_with("kagestream-cut-test-video_coupe.ts"));
    }

    #[test]
    fn several_schedule_slots_keep_distinct_filenames() {
        assert_eq!(scheduled_filename("soir", 1, 1), "soir");
        assert_eq!(scheduled_filename("soir", 2, 3), "soir — créneau 2");
        let slots = vec![
            ScheduleSlot {
                start: 10.0,
                end: Some(20.0),
            },
            ScheduleSlot {
                start: 30.0,
                end: Some(25.0),
            },
        ];
        assert!(validate_schedule_slots(&slots).is_err());
        assert!(
            validate_schedule_slots(&[ScheduleSlot {
                start: 10.0,
                end: Some(20.0),
            }])
            .is_ok()
        );
    }
}
