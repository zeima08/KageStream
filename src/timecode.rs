use std::path::Path;
use std::process::{Command, Stdio};

/// Analyse une durée saisie par l'utilisateur : `SS`, `MM:SS` ou
/// `HH:MM:SS`, secondes flottantes acceptées.
pub fn parse_timecode(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut values = Vec::with_capacity(3);
    for part in parts {
        values.push(part.parse::<f64>().ok()?);
    }
    while values.len() < 3 {
        values.insert(0, 0.0);
    }
    if values
        .iter()
        .any(|value| !value.is_finite() || *value < 0.0)
    {
        return None;
    }
    Some(values[0] * 3600.0 + values[1] * 60.0 + values[2])
}

/// Formate des secondes en `HH:MM:SS.mmm`, accepté par `ffmpeg -ss/-to`.
pub fn format_timecode(seconds: f64) -> String {
    let seconds = seconds.max(0.0);
    let hours = (seconds / 3600.0).floor() as u64;
    let minutes = ((seconds % 3600.0) / 60.0).floor() as u64;
    let secs = seconds % 60.0;
    format!("{hours:02}:{minutes:02}:{secs:06.3}")
}

/// Renvoie la durée totale d'un média via FFprobe, ou `None`.
pub fn probe_duration(ffprobe: Option<&Path>, file: &Path) -> Option<f64> {
    let ffprobe = ffprobe?;
    let output = Command::new(ffprobe)
        .args(["-v", "quiet", "-print_format", "json", "-show_format"])
        .arg(file)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    json.pointer("/format/duration")
        .and_then(|value| value.as_str())
        .and_then(|value| value.parse::<f64>().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_supported_timecode_forms() {
        assert_eq!(parse_timecode("42"), Some(42.0));
        assert_eq!(parse_timecode("02:03"), Some(123.0));
        assert_eq!(parse_timecode("01:02:03.5"), Some(3723.5));
        assert_eq!(parse_timecode(""), None);
        assert_eq!(parse_timecode("1:2:3:4"), None);
        assert_eq!(parse_timecode("-1"), None);
        assert_eq!(parse_timecode("abc"), None);
    }

    #[test]
    fn formats_ffmpeg_compatible_timecodes() {
        assert_eq!(format_timecode(0.0), "00:00:00.000");
        assert_eq!(format_timecode(3723.5), "01:02:03.500");
    }
}
