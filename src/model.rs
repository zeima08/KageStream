use serde::{Deserialize, Serialize};

use crate::headers::HttpHeader;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureState {
    Pending,
    Recording,
    Reconnecting,
    WaitingFinalize,
    DecisionRemux,
    Verifying,
    DecisionPostVerify,
    Remuxing,
    DecisionMkv,
    Converting,
    Finished,
    Cancelled,
    Error,
}

impl CaptureState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "En attente",
            Self::Recording => "Enregistrement",
            Self::Reconnecting => "Reconnexion",
            Self::WaitingFinalize => "En attente de remux",
            Self::DecisionRemux => "Vérifier ou remuxer ?",
            Self::Verifying => "Vérification du TS",
            Self::DecisionPostVerify => "Continuer le remux ?",
            Self::Remuxing => "Remux",
            Self::DecisionMkv => "Remuxer en MKV ?",
            Self::Converting => "Conversion",
            Self::Finished => "Terminé",
            Self::Cancelled => "Annulé",
            Self::Error => "Erreur",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Recording
                | Self::Reconnecting
                | Self::WaitingFinalize
                | Self::DecisionRemux
                | Self::Verifying
                | Self::DecisionPostVerify
                | Self::Remuxing
                | Self::DecisionMkv
                | Self::Converting
        )
    }

    pub fn is_done(self) -> bool {
        matches!(self, Self::Finished | Self::Cancelled | Self::Error)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartCaptureRequest {
    pub url: String,
    #[serde(default = "default_quality")]
    pub quality: String,
    #[serde(default = "default_twitch_preference")]
    pub twitch_preference: String,
    #[serde(default = "default_profile")]
    pub profile: String,
    #[serde(default = "default_output_format")]
    pub output_format: String,
    #[serde(default)]
    pub filename: String,
    pub folder: String,
    #[serde(default)]
    pub headers_text: String,
    #[serde(default)]
    pub schedule_start: Option<f64>,
    #[serde(default)]
    pub schedule_end: Option<f64>,
    #[serde(default)]
    pub schedule_slots: Vec<ScheduleSlot>,
    #[serde(default = "default_video_bitrate_kbps")]
    pub video_bitrate_kbps: u32,
    #[serde(default)]
    pub audio_indexes: Vec<u32>,
    #[serde(default)]
    pub audio_languages: Vec<String>,
}

pub const DEFAULT_VIDEO_BITRATE_KBPS: u32 = 12_000;
pub const HIGH_VIDEO_BITRATE_KBPS: u32 = 20_000;

pub fn default_video_bitrate_kbps() -> u32 {
    DEFAULT_VIDEO_BITRATE_KBPS
}

pub fn normalize_video_bitrate(kbps: u32) -> u32 {
    if kbps == HIGH_VIDEO_BITRATE_KBPS {
        HIGH_VIDEO_BITRATE_KBPS
    } else {
        DEFAULT_VIDEO_BITRATE_KBPS
    }
}

fn default_quality() -> String {
    "best".into()
}

fn default_twitch_preference() -> String {
    "h264".into()
}

fn default_profile() -> String {
    "copy".into()
}

fn default_output_format() -> String {
    "ts".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleSlot {
    pub start: f64,
    #[serde(default)]
    pub end: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CaptureJob {
    pub id: String,
    pub label: String,
    pub url: String,
    pub quality: String,
    pub twitch_preference: String,
    pub profile: String,
    pub video_bitrate_kbps: u32,
    pub audio_indexes: Vec<u32>,
    pub audio_languages: Vec<String>,
    pub output_format: String,
    pub filename: String,
    pub folder: String,
    pub headers: Vec<HttpHeader>,
    pub headers_text: String,
    pub auto_headers: bool,
    pub state: CaptureState,
    pub current_ts_file: String,
    pub final_file: String,
    pub pending_ts_file: String,
    pub pending_fmt: String,
    pub cut_file: String,
    pub schedule_start: Option<f64>,
    pub schedule_end: Option<f64>,
    pub recording_start: Option<f64>,
    pub active_backend: String,
    pub stream_health: String,
    pub last_health_report: String,
    pub warning_count: u32,
    pub error: String,
    #[serde(skip)]
    pub cancel_requested: bool,
    #[serde(skip)]
    pub schedule_cancelled: bool,
    #[serde(skip)]
    pub process_pid: Option<u32>,
    #[serde(skip)]
    pub process_pid_aux: Option<u32>,
    #[serde(skip)]
    pub current_segment: String,
    #[serde(skip)]
    pub created_at: f64,
    #[serde(skip)]
    pub runtime_headers: Vec<HttpHeader>,
}

impl CaptureJob {
    pub fn new(id: String, request: &StartCaptureRequest, headers: Vec<HttpHeader>) -> Self {
        let label = if request.filename.trim().is_empty() {
            host_or_url(&request.url)
        } else {
            request.filename.trim().to_string()
        };
        Self {
            id,
            label,
            url: request.url.trim().to_string(),
            quality: request.quality.clone(),
            twitch_preference: request.twitch_preference.clone(),
            profile: request.profile.clone(),
            video_bitrate_kbps: normalize_video_bitrate(request.video_bitrate_kbps),
            audio_indexes: request.audio_indexes.clone(),
            audio_languages: request
                .audio_languages
                .iter()
                .map(|language| language.trim().to_string())
                .filter(|language| !language.is_empty())
                .collect(),
            output_format: request.output_format.clone(),
            filename: request.filename.trim().to_string(),
            folder: request.folder.clone(),
            headers,
            headers_text: request.headers_text.clone(),
            auto_headers: false,
            state: CaptureState::Pending,
            current_ts_file: String::new(),
            final_file: String::new(),
            pending_ts_file: String::new(),
            pending_fmt: String::new(),
            cut_file: String::new(),
            schedule_start: request.schedule_start,
            schedule_end: request.schedule_end,
            recording_start: None,
            active_backend: String::new(),
            stream_health: "Non analysé".into(),
            last_health_report: String::new(),
            warning_count: 0,
            error: String::new(),
            cancel_requested: false,
            schedule_cancelled: false,
            process_pid: None,
            process_pid_aux: None,
            current_segment: String::new(),
            created_at: now_seconds(),
            runtime_headers: Vec::new(),
        }
    }
}

fn host_or_url(url: &str) -> String {
    url.split_once("://")
        .and_then(|(_, rest)| rest.split(['/', '?', '#']).next())
        .filter(|host| !host.is_empty())
        .unwrap_or(url)
        .to_string()
}

pub fn now_seconds() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64())
        .unwrap_or(0.0)
}

pub fn safe_filename(value: &str, fallback: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|character| match character {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            character if character.is_control() => '_',
            character => character,
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').trim();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_bitrate_defaults_to_12000_and_accepts_20000() {
        assert_eq!(normalize_video_bitrate(0), 12_000);
        assert_eq!(normalize_video_bitrate(2_080), 12_000);
        assert_eq!(normalize_video_bitrate(12_000), 12_000);
        assert_eq!(normalize_video_bitrate(20_000), 20_000);
        let request: StartCaptureRequest =
            serde_json::from_str(r#"{"url":"https://exemple.test/live","folder":"/tmp"}"#).unwrap();
        assert_eq!(request.video_bitrate_kbps, 12_000);
        assert!(request.schedule_slots.is_empty());
        let slotted: StartCaptureRequest = serde_json::from_str(
            r#"{"url":"https://exemple.test/live","folder":"/tmp","schedule_slots":[{"start":10.0,"end":20.0},{"start":30.0,"end":40.0}]}"#,
        )
        .unwrap();
        assert_eq!(slotted.schedule_slots.len(), 2);
        assert_eq!(slotted.schedule_slots[1].start, 30.0);
    }
}
