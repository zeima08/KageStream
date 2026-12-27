use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::model::safe_filename;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PlaylistEntry {
    pub title: String,
    pub group: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlaylistFile {
    pub path: String,
    pub name: String,
    pub entries: Vec<PlaylistEntry>,
    pub error: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlaylistScan {
    pub directory: String,
    pub files: Vec<PlaylistFile>,
}

pub fn playlist_directory() -> PathBuf {
    if let Some(directory) = env::var_os("KAGESTREAM_PLAYLIST_DIR") {
        return PathBuf::from(directory);
    }
    if let Some(appimage) = env::var_os("APPIMAGE")
        && let Some(parent) = PathBuf::from(appimage).parent()
    {
        return parent.to_path_buf();
    }
    if let Ok(executable) = env::current_exe()
        && let Some(parent) = executable.parent()
    {
        return parent.to_path_buf();
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn scan_playlists() -> Result<PlaylistScan, String> {
    let directory = playlist_directory();
    let files = list_playlist_files(&directory)?;
    Ok(PlaylistScan {
        directory: directory.display().to_string(),
        files,
    })
}

fn list_playlist_files(directory: &Path) -> Result<Vec<PlaylistFile>, String> {
    if !directory.exists() {
        return Ok(Vec::new());
    }
    let entries = fs::read_dir(directory)
        .map_err(|error| format!("Impossible d’analyser le dossier des listes : {error}"))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && is_playlist_path(path))
        .collect();
    paths.sort();
    let mut files = Vec::new();
    for path in paths {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        match parse_playlist_file(&path) {
            Ok(entries) => files.push(PlaylistFile {
                path: path.display().to_string(),
                name,
                entries,
                error: String::new(),
            }),
            Err(error) => files.push(PlaylistFile {
                path: path.display().to_string(),
                name,
                entries: Vec::new(),
                error,
            }),
        }
    }
    Ok(files)
}

fn is_playlist_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "m3u" | "m3u8" | "xspf"
            )
        })
}

pub fn parse_playlist_file(path: &Path) -> Result<Vec<PlaylistEntry>, String> {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("m3u") | Some("m3u8") => parse_m3u_file(path),
        Some("xspf") => parse_xspf_file(path),
        _ => Ok(Vec::new()),
    }
}

pub fn parse_m3u_file(path: &Path) -> Result<Vec<PlaylistEntry>, String> {
    let content = fs::read(path).map_err(|error| format!("Lecture impossible : {error}"))?;
    let content = String::from_utf8_lossy(&content);
    let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
    let mut entries = Vec::new();
    let mut current_title = String::new();
    let mut current_group = String::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.to_ascii_uppercase().starts_with("#EXTINF:") {
            let metadata = line.trim_start_matches(|character: char| character != ':');
            let metadata = metadata.trim_start_matches(':');
            let (attributes, label) = metadata.split_once(',').unwrap_or((metadata, ""));
            current_title = label.trim().to_string();
            if let Some(group) = attribute_value(attributes, "group-title") {
                current_group = group;
            }
            if current_title.is_empty()
                && let Some(name) = attribute_value(attributes, "tvg-name")
            {
                current_title = name;
            }
            continue;
        }
        if line.to_ascii_uppercase().starts_with("#EXTGRP:") {
            current_group = line
                .split_once(':')
                .map(|(_, group)| group.trim().to_string())
                .unwrap_or_default();
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let location = resolve_playlist_location(line, path);
        if !location.is_empty() {
            entries.push(PlaylistEntry {
                title: if current_title.is_empty() {
                    playlist_title_from_location(&location)
                } else {
                    current_title.clone()
                },
                group: current_group.clone(),
                url: location,
            });
        }
        current_title.clear();
        current_group.clear();
    }
    Ok(deduplicate(entries))
}

fn attribute_value(metadata: &str, name: &str) -> Option<String> {
    let lower = metadata.to_ascii_lowercase();
    let needle = name.to_ascii_lowercase();
    let mut search_from = 0;
    while let Some(relative) = lower[search_from..].find(&needle) {
        let start = search_from + relative;
        let before = lower[..start].chars().next_back();
        if before.is_some_and(|character| character.is_ascii_alphanumeric() || character == '-') {
            search_from = start + needle.len();
            continue;
        }
        let mut rest = &metadata[start + needle.len()..];
        rest = rest.trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            search_from = start + needle.len();
            continue;
        };
        let rest = rest.trim_start();
        let quote = rest.chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        let value = &rest[quote.len_utf8()..];
        let end = value.find(quote)?;
        return Some(value[..end].trim().to_string());
    }
    None
}

pub fn parse_xspf_file(path: &Path) -> Result<Vec<PlaylistEntry>, String> {
    let content =
        fs::read_to_string(path).map_err(|error| format!("Lecture impossible : {error}"))?;
    let document = roxmltree::Document::parse(&content)
        .map_err(|error| format!("XSPF illisible : {error}"))?;
    let mut entries = Vec::new();
    for track in document
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "track")
    {
        let location = child_text(track, "location")
            .map(|location| resolve_playlist_location(&location, path))
            .unwrap_or_default();
        if location.is_empty() {
            continue;
        }
        let title = child_text(track, "title")
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| playlist_title_from_location(&location));
        let group = child_text(track, "album")
            .or_else(|| child_text(track, "creator"))
            .unwrap_or_default();
        entries.push(PlaylistEntry {
            title,
            group,
            url: location,
        });
    }
    Ok(deduplicate(entries))
}

fn child_text(node: roxmltree::Node<'_, '_>, name: &str) -> Option<String> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == name)
        .and_then(|child| child.text())
        .map(|text| text.trim().to_string())
}

pub fn resolve_playlist_location(location: &str, playlist_path: &Path) -> String {
    let location = location.trim();
    if location.is_empty() {
        return String::new();
    }
    if looks_like_windows_path(location) || Path::new(location).is_absolute() {
        return location.to_string();
    }
    if has_uri_scheme(location) {
        return location.to_string();
    }
    let parent = playlist_path.parent().unwrap_or_else(|| Path::new("."));
    let joined = parent.join(location);
    std::path::absolute(&joined)
        .unwrap_or(joined)
        .display()
        .to_string()
}

fn looks_like_windows_path(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'/' || bytes[2] == b'\\')
}

fn has_uri_scheme(value: &str) -> bool {
    let mut characters = value.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic() {
        return false;
    }
    for character in characters {
        if character == ':' {
            return true;
        }
        if !(character.is_ascii_alphanumeric() || matches!(character, '+' | '-' | '.')) {
            return false;
        }
    }
    false
}

pub fn playlist_title_from_location(location: &str) -> String {
    let location = location.trim();
    let without_query = location.split(['?', '#']).next().unwrap_or(location);
    let path = if let Some((_, rest)) = without_query.split_once("://") {
        rest.split_once('/').map(|(_, path)| path).unwrap_or("")
    } else {
        without_query
    };
    let path = path.trim_end_matches('/');
    let name = path.rsplit('/').next().unwrap_or("");
    let name = percent_decode(name);
    if !name.is_empty() {
        let sanitized = safe_filename(&name, "");
        if !sanitized.is_empty() {
            return sanitized;
        }
    }
    if let Some((_, rest)) = location.split_once("://") {
        let host = rest.split('/').next().unwrap_or(rest);
        if !host.is_empty() {
            return host.to_string();
        }
    }
    location.to_string()
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = hex_value(bytes[index + 1]);
            let low = hex_value(bytes[index + 2]);
            if let (Some(high), Some(low)) = (high, low) {
                output.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        output.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&output).to_string()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn deduplicate(entries: Vec<PlaylistEntry>) -> Vec<PlaylistEntry> {
    let mut unique = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for entry in entries {
        if entry.url.is_empty() || !seen.insert(entry.url.clone()) {
            continue;
        }
        unique.push(entry);
    }
    unique
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_playlist(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "ks-playlist-{}-{}",
            std::process::id(),
            name.replace('.', "-")
        ));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory.join(name)
    }

    #[test]
    fn parses_an_m3u_with_groups_and_relative_urls() {
        let path = temp_playlist("liste.m3u");
        fs::write(
            &path,
            "\u{feff}#EXTM3U\n#EXTINF:-1 group-title=\"Info\",Chaîne Une\nstreams/one.m3u8\n#EXTINF:-1 tvg-name=\"Deux\",\nhttp://example.test/two\n#EXTGRP:Sport\n#EXTINF:-1,Trois\nstreams/one.m3u8\n",
        )
        .unwrap();
        let entries = parse_m3u_file(&path).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].title, "Chaîne Une");
        assert_eq!(entries[0].group, "Info");
        assert!(entries[0].url.ends_with("streams/one.m3u8"));
        assert_eq!(entries[1].title, "Deux");
        assert_eq!(entries[1].url, "http://example.test/two");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn parses_an_xspf_with_namespaces_and_relative_locations() {
        let path = temp_playlist("liste.xspf");
        fs::write(
            &path,
            r#"<?xml version="1.0"?>
<playlist version="1" xmlns="http://xspf.org/ns/0/">
  <trackList>
    <track><location>media/one.mp4</location><title>Un</title><album>Groupe</album></track>
    <track><location>https://example.test/deux.mp3</location></track>
  </trackList>
</playlist>"#,
        )
        .unwrap();
        let entries = parse_xspf_file(&path).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].title, "Un");
        assert_eq!(entries[0].group, "Groupe");
        assert!(entries[0].url.ends_with("media/one.mp4"));
        assert_eq!(entries[1].url, "https://example.test/deux.mp3");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn derives_a_title_from_a_url() {
        assert_eq!(
            playlist_title_from_location("https://example.test/live/ma%20chaine.m3u8?token=x"),
            "ma chaine.m3u8"
        );
        assert_eq!(
            playlist_title_from_location("https://exemple.test/"),
            "exemple.test"
        );
    }
}
