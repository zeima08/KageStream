use std::env;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::tools::{find_program, find_tool, user_bin_dir};

const YTDLP_RELEASE_BASE: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";
const DENO_RELEASE_BASE: &str = "https://github.com/denoland/deno/releases/latest/download";
const USER_AGENT: &str = "KageStream Dependency Installer";
const FFMPEG_MACOS_ARM64_VERSION: &str = "9.1";
const FFMPEG_MACOS_ARM64_BASE: &str =
    "https://ffmpeg.martin-riedl.de/download/macos/arm64/1795207104_9.1";
const FFMPEG_MACOS_ARM64_ARCHIVES: [(&str, &str, &str); 2] = [
    (
        "ffmpeg",
        "ffmpeg.zip",
        "1f66e9a690a7f1c9e60b012379f8869c11818d1797f45b21dbb2f2564ba61ae1",
    ),
    (
        "ffprobe",
        "ffprobe.zip",
        "6ef2df5f575042923a28537ab37adf936f28bf3e7b85de23a1447ed447ec1dbd",
    ),
];

static INSTALL_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize)]
pub struct DependencyInstall {
    pub path: String,
    pub version: String,
}

pub fn install_ytdlp(log: &dyn Fn(String)) -> Result<DependencyInstall, String> {
    let _guard = INSTALL_LOCK
        .try_lock()
        .map_err(|_| "Une installation de dépendance est déjà en cours.".to_string())?;
    let (asset, installed_name) = ytdlp_asset()?;
    let directory = user_bin_dir().ok_or("Dossier d’outils utilisateur introuvable.")?;
    fs::create_dir_all(&directory)
        .map_err(|error| format!("Création du dossier d’outils impossible : {error}"))?;
    let target = directory.join(installed_name);
    let temporary = directory.join(format!("{installed_name}.download"));

    let result = (|| {
        log("[Dépendances] Récupération de la somme SHA-256 officielle de yt-dlp…".into());
        let checksums = curl_text(&format!("{YTDLP_RELEASE_BASE}/SHA2-256SUMS"))?;
        let expected = parse_asset_checksum(&checksums, asset)?;
        log(format!("[Dépendances] Téléchargement de yt-dlp ({asset})…"));
        curl_download(&format!("{YTDLP_RELEASE_BASE}/{asset}"), &temporary)?;
        let actual = sha256_file(&temporary)?;
        if !actual.eq_ignore_ascii_case(&expected) {
            return Err(
                "La somme SHA-256 du fichier yt-dlp téléchargé ne correspond pas à la somme officielle."
                    .into(),
            );
        }
        set_executable(&temporary)?;
        let version = validate_binary(&temporary, "yt-dlp", &["--version"])?;
        replace_file(&temporary, &target)?;
        Ok(DependencyInstall {
            path: target.display().to_string(),
            version,
        })
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    if let Ok(install) = &result {
        log(format!(
            "[Dépendances] yt-dlp installé : {} ({})",
            install.path, install.version
        ));
    }
    result
}

pub fn install_deno(log: &dyn Fn(String)) -> Result<DependencyInstall, String> {
    let _guard = INSTALL_LOCK
        .try_lock()
        .map_err(|_| "Une installation de dépendance est déjà en cours.".to_string())?;
    let (asset, installed_name) = deno_asset()?;
    let directory = user_bin_dir().ok_or("Dossier d’outils utilisateur introuvable.")?;
    fs::create_dir_all(&directory)
        .map_err(|error| format!("Création du dossier d’outils impossible : {error}"))?;
    let target = directory.join(installed_name);
    let temporary = directory.join(format!("{installed_name}.download"));
    let archive = directory.join(".deno.download.zip");

    let result = (|| {
        log("[Dépendances] Récupération de la somme SHA-256 officielle de Deno…".into());
        let checksum_text = curl_text(&format!("{DENO_RELEASE_BASE}/{asset}.sha256sum"))?;
        let expected = parse_single_checksum(&checksum_text)?;
        log(format!("[Dépendances] Téléchargement de Deno ({asset})…"));
        curl_download(&format!("{DENO_RELEASE_BASE}/{asset}"), &archive)?;
        let actual = sha256_file(&archive)?;
        if !actual.eq_ignore_ascii_case(&expected) {
            return Err(
                "La somme SHA-256 de l’archive Deno téléchargée ne correspond pas à la somme officielle."
                    .into(),
            );
        }
        extract_zip_member(&archive, installed_name, &temporary)?;
        set_executable(&temporary)?;
        let version = validate_binary(&temporary, "Deno", &["--version"])?;
        replace_file(&temporary, &target)?;
        Ok(DependencyInstall {
            path: target.display().to_string(),
            version,
        })
    })();

    let _ = fs::remove_file(&archive);
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    if let Ok(install) = &result {
        log(format!(
            "[Dépendances] Deno installé : {} ({})",
            install.path, install.version
        ));
    }
    result
}

pub fn install_ffmpeg(log: &dyn Fn(String)) -> Result<DependencyInstall, String> {
    let _guard = INSTALL_LOCK
        .try_lock()
        .map_err(|_| "Une installation de dépendance est déjà en cours.".to_string())?;
    let directory = user_bin_dir().ok_or("Dossier d’outils utilisateur introuvable.")?;
    fs::create_dir_all(&directory)
        .map_err(|error| format!("Création du dossier d’outils impossible : {error}"))?;
    if cfg!(target_os = "macos") {
        install_ffmpeg_macos(&directory, log)
    } else {
        install_ffmpeg_btbn(&directory, log)
    }
}

fn install_ffmpeg_btbn(
    directory: &Path,
    log: &dyn Fn(String),
) -> Result<DependencyInstall, String> {
    let (platform, extension, suffix) = ffmpeg_build_platform()?;
    log("[Dépendances] Recherche du dernier build FFmpeg recommandé…".into());
    let release = github_latest_release("BtbN/FFmpeg-Builds")?;
    let asset = select_ffmpeg_asset(&release, platform, extension)?;
    let archive = directory.join(format!(".ffmpeg.download{extension}"));
    let staging = directory.join(".ffmpeg-extract");
    let ffmpeg_target = directory.join(format!("ffmpeg{suffix}"));
    let ffprobe_target = directory.join(format!("ffprobe{suffix}"));
    let ffmpeg_temp = directory.join(format!(".ffmpeg.bin.download{suffix}"));
    let ffprobe_temp = directory.join(format!(".ffprobe.bin.download{suffix}"));

    let result = (|| {
        log(format!(
            "[Dépendances] Téléchargement de FFmpeg {} ({})…",
            asset.version, asset.name
        ));
        curl_download(&asset.url, &archive)?;
        let actual = sha256_file(&archive)?;
        if !actual.eq_ignore_ascii_case(&asset.digest) {
            return Err(
                "La somme SHA-256 de l’archive FFmpeg ne correspond pas à la somme publiée.".into(),
            );
        }
        if extension == ".zip" {
            extract_zip_binaries(
                &archive,
                &[
                    (&format!("ffmpeg{suffix}"), &ffmpeg_temp),
                    (&format!("ffprobe{suffix}"), &ffprobe_temp),
                ],
            )?;
        } else {
            extract_tar_binaries(
                &archive,
                &staging,
                &[
                    (&format!("ffmpeg{suffix}"), &ffmpeg_temp),
                    (&format!("ffprobe{suffix}"), &ffprobe_temp),
                ],
            )?;
        }
        set_executable(&ffmpeg_temp)?;
        set_executable(&ffprobe_temp)?;
        let version = validate_binary(&ffmpeg_temp, "FFmpeg", &["-version"])?;
        validate_binary(&ffprobe_temp, "FFprobe", &["-version"])?;
        replace_file(&ffmpeg_temp, &ffmpeg_target)?;
        replace_file(&ffprobe_temp, &ffprobe_target)?;
        Ok(DependencyInstall {
            path: ffmpeg_target.display().to_string(),
            version,
        })
    })();

    let _ = fs::remove_file(&archive);
    let _ = fs::remove_dir_all(&staging);
    if result.is_err() {
        let _ = fs::remove_file(&ffmpeg_temp);
        let _ = fs::remove_file(&ffprobe_temp);
    }
    if let Ok(install) = &result {
        log(format!(
            "[Dépendances] FFmpeg installé : {} ({})",
            install.path, install.version
        ));
    }
    result
}

fn install_ffmpeg_macos(
    directory: &Path,
    log: &dyn Fn(String),
) -> Result<DependencyInstall, String> {
    if env::consts::ARCH != "aarch64" {
        return Err(
            "L’installation directe de FFmpeg sous macOS est réservée aux Mac Apple Silicon (arm64)."
                .into(),
        );
    }
    let result = (|| {
        log(format!(
            "[Dépendances] Téléchargement de FFmpeg + FFprobe {FFMPEG_MACOS_ARM64_VERSION}…"
        ));
        for (name, asset, expected) in FFMPEG_MACOS_ARM64_ARCHIVES {
            let archive = directory.join(format!(".{name}.download.zip"));
            let temporary = directory.join(format!(".{name}.download"));
            let target = directory.join(name);
            let step = (|| {
                curl_download(&format!("{FFMPEG_MACOS_ARM64_BASE}/{asset}"), &archive)?;
                let actual = sha256_file(&archive)?;
                if !actual.eq_ignore_ascii_case(expected) {
                    return Err(format!(
                        "La somme SHA-256 de {asset} ne correspond pas à la somme publiée."
                    ));
                }
                extract_zip_member(&archive, name, &temporary)?;
                set_executable(&temporary)?;
                validate_binary(&temporary, name, &["-version"])?;
                replace_file(&temporary, &target)?;
                Ok(())
            })();
            let _ = fs::remove_file(&archive);
            if step.is_err() {
                let _ = fs::remove_file(&temporary);
            }
            step?;
        }
        let ffmpeg = directory.join("ffmpeg");
        let version = validate_binary(&ffmpeg, "FFmpeg", &["-version"])?;
        Ok(DependencyInstall {
            path: ffmpeg.display().to_string(),
            version,
        })
    })();
    if let Ok(install) = &result {
        log(format!(
            "[Dépendances] FFmpeg installé : {} ({})",
            install.path, install.version
        ));
    }
    result
}

pub fn install_streamlink(log: &dyn Fn(String)) -> Result<DependencyInstall, String> {
    let _guard = INSTALL_LOCK
        .try_lock()
        .map_err(|_| "Une installation de dépendance est déjà en cours.".to_string())?;
    let directory = user_bin_dir().ok_or("Dossier d’outils utilisateur introuvable.")?;
    fs::create_dir_all(&directory)
        .map_err(|error| format!("Création du dossier d’outils impossible : {error}"))?;
    if cfg!(target_os = "windows") {
        install_streamlink_windows(&directory, log)
    } else if cfg!(target_os = "macos") {
        install_streamlink_macos(log)
    } else if cfg!(target_os = "linux") {
        install_streamlink_linux(&directory, log)
    } else {
        Err(
            "L’installation directe de Streamlink n’est pas prise en charge sur cette plateforme."
                .into(),
        )
    }
}

fn install_streamlink_macos(log: &dyn Fn(String)) -> Result<DependencyInstall, String> {
    let brew = find_program("brew").ok_or(
        "Homebrew est introuvable. Installer Streamlink avec « brew install streamlink », puis relancer KageStream.",
    )?;
    log("[Dépendances] Installation de Streamlink via Homebrew…".into());
    run_install_command(
        &brew,
        &["install".to_string(), "streamlink".to_string()],
        log,
    )?;
    let path = find_tool("streamlink", "KAGESTREAM_STREAMLINK")
        .ok_or("Streamlink reste introuvable après l’installation.")?;
    let version = validate_binary(&path, "Streamlink", &["--version"])?;
    let install = DependencyInstall {
        path: path.display().to_string(),
        version,
    };
    log(format!(
        "[Dépendances] Streamlink installé : {} ({})",
        install.path, install.version
    ));
    Ok(install)
}

fn install_streamlink_linux(
    directory: &Path,
    log: &dyn Fn(String),
) -> Result<DependencyInstall, String> {
    let suffix = match env::consts::ARCH {
        "x86_64" => "_x86_64.AppImage",
        "aarch64" => "_aarch64.AppImage",
        other => {
            return Err(format!(
                "Architecture Streamlink non prise en charge : {other}."
            ));
        }
    };
    log("[Dépendances] Recherche de la dernière AppImage officielle Streamlink…".into());
    let release = github_latest_release("streamlink/streamlink-appimage")?;
    let asset = select_release_asset(
        &release,
        |name| name.starts_with("streamlink-") && name.ends_with(suffix),
        "AppImage Streamlink",
    )?;
    let temporary = directory.join("streamlink.AppImage.download");
    let appimage = directory.join("streamlink.AppImage");
    let launcher = directory.join("streamlink");
    let launcher_temp = directory.join("streamlink.download");
    let result = (|| {
        log(format!(
            "[Dépendances] Téléchargement de Streamlink ({})…",
            asset.name
        ));
        curl_download(&asset.url, &temporary)?;
        let actual = sha256_file(&temporary)?;
        if !actual.eq_ignore_ascii_case(&asset.digest) {
            return Err(
                "La somme SHA-256 de l’AppImage Streamlink ne correspond pas à la somme publiée."
                    .into(),
            );
        }
        set_executable(&temporary)?;
        let version = validate_appimage(&temporary)?;
        replace_file(&temporary, &appimage)?;
        let script = "#!/bin/sh\nSELF_DIR=$(CDPATH= cd -- \"$(dirname -- \"$0\")\" && pwd)\nRUNTIME_DIR=\"$SELF_DIR/.streamlink-runtime\"\nmkdir -p \"$RUNTIME_DIR\"\nTMPDIR=\"$RUNTIME_DIR\" APPIMAGE_EXTRACT_AND_RUN=1 exec \"$SELF_DIR/streamlink.AppImage\" \"$@\"\n";
        fs::write(&launcher_temp, script)
            .map_err(|error| format!("Écriture du lanceur Streamlink impossible : {error}"))?;
        set_executable(&launcher_temp)?;
        replace_file(&launcher_temp, &launcher)?;
        Ok(DependencyInstall {
            path: launcher.display().to_string(),
            version,
        })
    })();
    let _ = fs::remove_file(&temporary);
    let _ = fs::remove_file(&launcher_temp);
    if let Ok(install) = &result {
        log(format!(
            "[Dépendances] Streamlink installé : {} ({})",
            install.path, install.version
        ));
    }
    result
}

fn install_streamlink_windows(
    directory: &Path,
    log: &dyn Fn(String),
) -> Result<DependencyInstall, String> {
    let architecture = match env::consts::ARCH {
        "x86_64" => "x86_64",
        "aarch64" => "arm64",
        other => {
            return Err(format!(
                "Architecture Streamlink non prise en charge : {other}."
            ));
        }
    };
    log("[Dépendances] Recherche du build portable Streamlink…".into());
    let release = github_latest_release("streamlink/windows-builds")?;
    let suffix = format!("-{architecture}.zip");
    let asset = select_release_asset(
        &release,
        |name| name.starts_with("streamlink-") && name.ends_with(&suffix),
        "build portable Streamlink",
    )?;
    let archive = directory.join(".streamlink.download.zip");
    let staging = directory.join(".streamlink.download");
    let result = (|| {
        log(format!(
            "[Dépendances] Téléchargement de Streamlink portable ({})…",
            asset.name
        ));
        curl_download(&asset.url, &archive)?;
        let actual = sha256_file(&archive)?;
        if !actual.eq_ignore_ascii_case(&asset.digest) {
            return Err(
                "La somme SHA-256 de l’archive Streamlink ne correspond pas à la somme publiée."
                    .into(),
            );
        }
        let _ = fs::remove_dir_all(&staging);
        fs::create_dir_all(&staging)
            .map_err(|error| format!("Dossier d’extraction impossible : {error}"))?;
        extract_zip_safely(&archive, &staging)?;
        let executable = find_file_named(&staging, "streamlink.exe")
            .ok_or("streamlink.exe est absent de l’archive téléchargée.")?;
        let version = validate_binary(&executable, "Streamlink", &["--version"])?;
        let portable_root = executable
            .parent()
            .ok_or("Dossier du build portable Streamlink introuvable.")?;
        copy_dir_contents(portable_root, directory)?;
        Ok(DependencyInstall {
            path: directory.join("streamlink.exe").display().to_string(),
            version,
        })
    })();
    let _ = fs::remove_file(&archive);
    let _ = fs::remove_dir_all(&staging);
    if let Ok(install) = &result {
        log(format!(
            "[Dépendances] Streamlink installé : {} ({})",
            install.path, install.version
        ));
    }
    result
}

pub fn install_aria2(log: &dyn Fn(String)) -> Result<DependencyInstall, String> {
    let _guard = INSTALL_LOCK
        .try_lock()
        .map_err(|_| "Une installation de dépendance est déjà en cours.".to_string())?;
    if cfg!(target_os = "windows") {
        let directory = user_bin_dir().ok_or("Dossier d’outils utilisateur introuvable.")?;
        fs::create_dir_all(&directory)
            .map_err(|error| format!("Création du dossier d’outils impossible : {error}"))?;
        install_aria2_windows(&directory, log)
    } else if cfg!(target_os = "macos") {
        install_aria2_homebrew(log)
    } else if cfg!(target_os = "linux") {
        install_aria2_linux(log)
    } else {
        Err("L’installation d’aria2 n’est pas prise en charge sur cette plateforme.".into())
    }
}

fn install_aria2_homebrew(log: &dyn Fn(String)) -> Result<DependencyInstall, String> {
    let brew = find_program("brew").ok_or(
        "Homebrew est introuvable. Installer aria2 avec « brew install aria2 », puis relancer KageStream.",
    )?;
    log("[Dépendances] Installation d’aria2 via Homebrew…".into());
    run_install_command(&brew, &["install".to_string(), "aria2".to_string()], log)?;
    installed_aria2(log)
}

struct Aria2PackageManager {
    label: &'static str,
    program: PathBuf,
    args: Vec<String>,
    apt_environment: bool,
    manual_command: &'static str,
}

fn install_aria2_linux(log: &dyn Fn(String)) -> Result<DependencyInstall, String> {
    let manager = aria2_package_manager().ok_or(
        "Aucun gestionnaire de paquets compatible trouvé. Installer aria2 manuellement puis relancer KageStream.",
    )?;
    let mut args: Vec<String> = Vec::new();
    let program;

    if is_root() {
        program = if manager.apt_environment {
            let env = find_program("env")
                .ok_or("La commande « env » est introuvable pour installer aria2.")?;
            args.push("DEBIAN_FRONTEND=noninteractive".into());
            args.push(manager.program.display().to_string());
            env
        } else {
            manager.program.clone()
        };
    } else {
        let pkexec = find_program("pkexec").ok_or_else(|| {
            format!(
                "L’installation automatique d’aria2 nécessite pkexec. Installer aria2 manuellement avec : {}",
                manager.manual_command
            )
        })?;
        log(
            "[Dépendances] Une demande d’autorisation système peut apparaître pour installer aria2."
                .into(),
        );
        program = pkexec;
        if manager.apt_environment {
            args.push("env".into());
            args.push("DEBIAN_FRONTEND=noninteractive".into());
        }
        args.push(manager.program.display().to_string());
    }

    args.extend(manager.args.iter().cloned());
    log(format!(
        "[Dépendances] Installation d’aria2 avec {}…",
        manager.label
    ));
    run_install_command(&program, &args, log)?;
    installed_aria2(log)
}

fn aria2_package_manager() -> Option<Aria2PackageManager> {
    const CANDIDATES: [(&str, &str, &[&str], bool, &str); 5] = [
        (
            "pacman",
            "pacman",
            &["-S", "--needed", "--noconfirm", "aria2"],
            false,
            "sudo pacman -S --needed aria2",
        ),
        (
            "apt-get",
            "apt-get",
            &["install", "-y", "aria2"],
            true,
            "sudo apt-get install -y aria2",
        ),
        (
            "dnf",
            "dnf",
            &["install", "-y", "aria2"],
            false,
            "sudo dnf install -y aria2",
        ),
        (
            "zypper",
            "zypper",
            &["--non-interactive", "install", "aria2"],
            false,
            "sudo zypper install aria2",
        ),
        ("apk", "apk", &["add", "aria2"], false, "sudo apk add aria2"),
    ];
    for (label, binary, args, apt_environment, manual_command) in CANDIDATES {
        let Some(program) = find_program(binary) else {
            continue;
        };
        let args = args.iter().map(|value| (*value).to_string()).collect();
        return Some(Aria2PackageManager {
            label,
            program,
            args,
            apt_environment,
            manual_command,
        });
    }
    None
}

fn is_root() -> bool {
    #[cfg(unix)]
    unsafe {
        libc::geteuid() == 0
    }
    #[cfg(not(unix))]
    {
        false
    }
}

fn run_install_command(
    program: &Path,
    args: &[String],
    log: &dyn Fn(String),
) -> Result<(), String> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Lancement de l’installation impossible : {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = stderr
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .map(str::trim)
        .unwrap_or("le gestionnaire de paquets a échoué");
    log(format!(
        "[Dépendances] Échec de l’installation : {}",
        detail.chars().take(300).collect::<String>()
    ));
    Err(format!("Installation d’aria2 impossible : {detail}"))
}

fn installed_aria2(log: &dyn Fn(String)) -> Result<DependencyInstall, String> {
    let path = find_tool("aria2c", "KAGESTREAM_ARIA2C")
        .ok_or("aria2c reste introuvable après l’installation.")?;
    let version = validate_binary(&path, "aria2c", &["--version"])?;
    let install = DependencyInstall {
        path: path.display().to_string(),
        version,
    };
    log(format!(
        "[Dépendances] aria2 installé : {} ({})",
        install.path, install.version
    ));
    Ok(install)
}

struct SimpleReleaseAsset {
    name: String,
    url: String,
    digest: Option<String>,
}

fn select_aria2_windows_asset(
    release: &Value,
    architecture: &str,
) -> Result<SimpleReleaseAsset, String> {
    let assets = release
        .get("assets")
        .and_then(Value::as_array)
        .ok_or("La release GitHub d’aria2 ne contient aucune archive.")?;
    let marker = format!("-win-{architecture}-build");
    for value in assets {
        let Some(name) = value.get("name").and_then(Value::as_str) else {
            continue;
        };
        if !name.starts_with("aria2-") || !name.contains(&marker) || !name.ends_with(".zip") {
            continue;
        }
        let Some(url) = value.get("browser_download_url").and_then(Value::as_str) else {
            continue;
        };
        let digest = value
            .get("digest")
            .and_then(Value::as_str)
            .map(|digest| digest.trim().trim_start_matches("sha256:"))
            .filter(|digest| is_sha256(digest))
            .map(str::to_ascii_lowercase)
            .or_else(|| known_aria2_windows_digest(name).map(str::to_string));
        return Ok(SimpleReleaseAsset {
            name: name.to_string(),
            url: url.to_string(),
            digest,
        });
    }
    Err("Build Windows officiel d’aria2 introuvable.".into())
}

// L’API GitHub d’aria2 ne publie pas de digest pour ses archives Windows ;
// on épingle l’archive 64 bits officielle connue, puis on retombe sur la
// validation du binaire pour les futures versions.
fn known_aria2_windows_digest(name: &str) -> Option<&'static str> {
    match name {
        "aria2-1.37.0-win-64bit-build1.zip" => {
            Some("67d015301eef0b612191212d564c5bb0a14b5b9c4796b76454276a4d28d9b288")
        }
        _ => None,
    }
}

fn install_aria2_windows(
    directory: &Path,
    log: &dyn Fn(String),
) -> Result<DependencyInstall, String> {
    let architecture = if env::consts::ARCH == "x86" {
        "32bit"
    } else {
        "64bit"
    };
    log("[Dépendances] Recherche du dernier build Windows officiel d’aria2…".into());
    let release = github_latest_release("aria2/aria2")?;
    let asset = select_aria2_windows_asset(&release, architecture)?;
    let archive = directory.join(".aria2.download.zip");
    let staging = directory.join(".aria2.download");
    let result = (|| {
        log(format!(
            "[Dépendances] Téléchargement d’aria2 ({})…",
            asset.name
        ));
        curl_download(&asset.url, &archive)?;
        if let Some(expected) = &asset.digest {
            let actual = sha256_file(&archive)?;
            if !actual.eq_ignore_ascii_case(expected) {
                return Err(
                    "La somme SHA-256 de l’archive aria2 ne correspond pas à la somme publiée."
                        .into(),
                );
            }
        } else {
            log(
                "[Dépendances] Aucune somme SHA-256 publiée pour aria2 ; le binaire sera validé après extraction."
                    .into(),
            );
        }
        let _ = fs::remove_dir_all(&staging);
        fs::create_dir_all(&staging)
            .map_err(|error| format!("Dossier d’extraction impossible : {error}"))?;
        extract_zip_safely(&archive, &staging)?;
        let executable = find_file_named(&staging, "aria2c.exe")
            .ok_or("aria2c.exe est absent de l’archive téléchargée.")?;
        let version = validate_binary(&executable, "aria2c", &["--version"])?;
        let portable_root = executable
            .parent()
            .ok_or("Dossier du build portable aria2 introuvable.")?;
        copy_dir_contents(portable_root, directory)?;
        let installed = directory.join("aria2c.exe");
        set_executable(&installed)?;
        let install = DependencyInstall {
            path: installed.display().to_string(),
            version,
        };
        log(format!(
            "[Dépendances] aria2 installé : {} ({})",
            install.path, install.version
        ));
        Ok(install)
    })();
    let _ = fs::remove_file(&archive);
    let _ = fs::remove_dir_all(&staging);
    result
}

struct ReleaseAsset {
    name: String,
    url: String,
    digest: String,
}

fn select_release_asset(
    release: &Value,
    predicate: impl Fn(&str) -> bool,
    label: &str,
) -> Result<ReleaseAsset, String> {
    let assets = release
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("La release GitHub ne contient aucune archive {label}."))?;
    for value in assets {
        let Some(name) = value.get("name").and_then(Value::as_str) else {
            continue;
        };
        if !predicate(name) {
            continue;
        }
        let Some(digest) = value.get("digest").and_then(Value::as_str) else {
            continue;
        };
        let digest = digest.trim().trim_start_matches("sha256:");
        if !is_sha256(digest) {
            continue;
        }
        let Some(url) = value.get("browser_download_url").and_then(Value::as_str) else {
            continue;
        };
        return Ok(ReleaseAsset {
            name: name.to_string(),
            url: url.to_string(),
            digest: digest.to_ascii_lowercase(),
        });
    }
    Err(format!("{label} introuvable pour cette architecture."))
}

fn validate_appimage(path: &Path) -> Result<String, String> {
    let temp_dir = path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!(".appimage-validation-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir)
        .map_err(|error| format!("Dossier temporaire AppImage impossible : {error}"))?;
    let mut command = Command::new(path);
    command
        .arg("--version")
        .env("APPIMAGE_EXTRACT_AND_RUN", "1")
        .env("TMPDIR", &temp_dir)
        .stdin(Stdio::null());
    let result = (|| {
        let output = command
            .output()
            .map_err(|error| format!("L’AppImage Streamlink ne démarre pas : {error}"))?;
        if !output.status.success() {
            return Err("L’AppImage Streamlink téléchargée ne démarre pas correctement.".into());
        }
        Ok(first_output_line(
            &output.stdout,
            &output.stderr,
            "Streamlink",
        ))
    })();
    let _ = fs::remove_dir_all(&temp_dir);
    result
}

struct FfmpegAsset {
    name: String,
    url: String,
    digest: String,
    version: String,
}

fn ffmpeg_build_platform() -> Result<(&'static str, &'static str, &'static str), String> {
    let os = env::consts::OS;
    let arch = env::consts::ARCH;
    match (os, arch) {
        ("windows", "x86_64") => Ok(("win64", ".zip", ".exe")),
        ("windows", "aarch64") => Ok(("winarm64", ".zip", ".exe")),
        ("linux", "x86_64") => Ok(("linux64", ".tar.xz", "")),
        ("linux", "aarch64") => Ok(("linuxarm64", ".tar.xz", "")),
        ("macos", _) => Err(
            "La plateforme FFmpeg macOS est traitée par les archives dédiées Apple Silicon.".into(),
        ),
        (other, arch) => Err(format!(
            "Installation directe de FFmpeg non prise en charge pour {other} / {arch}."
        )),
    }
}

fn github_latest_release(repo: &str) -> Result<Value, String> {
    let text = curl_text(&format!(
        "https://api.github.com/repos/{repo}/releases/latest"
    ))?;
    serde_json::from_str(&text).map_err(|error| format!("Réponse GitHub invalide : {error}"))
}

fn select_ffmpeg_asset(
    release: &Value,
    platform: &str,
    extension: &str,
) -> Result<FfmpegAsset, String> {
    let assets = release
        .get("assets")
        .and_then(Value::as_array)
        .ok_or("La release GitHub de FFmpeg ne contient aucune archive.")?;
    let mut candidates: Vec<FfmpegAsset> = Vec::new();
    for value in assets {
        let Some(name) = value.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Some(rest) = name.strip_prefix("ffmpeg-n") else {
            continue;
        };
        let Some((version, after_version)) = rest.split_once("-latest-") else {
            continue;
        };
        let expected_tail = format!("{platform}-gpl-{version}{extension}");
        if after_version != expected_tail {
            continue;
        }
        let Some(digest) = value.get("digest").and_then(Value::as_str) else {
            continue;
        };
        let digest = digest.trim().trim_start_matches("sha256:");
        if !is_sha256(digest) {
            continue;
        }
        let Some(url) = value.get("browser_download_url").and_then(Value::as_str) else {
            continue;
        };
        candidates.push(FfmpegAsset {
            name: name.to_string(),
            url: url.to_string(),
            digest: digest.to_ascii_lowercase(),
            version: version.to_string(),
        });
    }
    candidates
        .into_iter()
        .max_by(|left, right| version_key(&left.version).cmp(&version_key(&right.version)))
        .ok_or_else(|| "Build FFmpeg vérifiable introuvable pour cette architecture.".into())
}

fn version_key(version: &str) -> Vec<u32> {
    version
        .split('.')
        .map(|part| part.parse::<u32>().unwrap_or(0))
        .collect()
}

fn ytdlp_asset() -> Result<(&'static str, &'static str), String> {
    let os = env::consts::OS;
    let arch = env::consts::ARCH;
    match os {
        "windows" => {
            if arch == "aarch64" {
                Ok(("yt-dlp_arm64.exe", "yt-dlp.exe"))
            } else {
                Ok(("yt-dlp.exe", "yt-dlp.exe"))
            }
        }
        "macos" => Ok(("yt-dlp_macos", "yt-dlp")),
        "linux" => match arch {
            "x86_64" => Ok(("yt-dlp_linux", "yt-dlp")),
            "aarch64" => Ok(("yt-dlp_linux_aarch64", "yt-dlp")),
            "arm" => Ok(("yt-dlp_linux_armv7l", "yt-dlp")),
            other => Err(format!(
                "Aucun binaire yt-dlp autonome prévu pour Linux / {other}."
            )),
        },
        other => Err(format!(
            "Aucun binaire yt-dlp autonome prévu pour {other} / {arch}."
        )),
    }
}

fn deno_asset() -> Result<(String, &'static str), String> {
    let os = env::consts::OS;
    let arch = match env::consts::ARCH {
        "x86_64" => "x86_64",
        "aarch64" => "aarch64",
        other => return Err(format!("Architecture Deno non prise en charge : {other}.")),
    };
    let platform = match os {
        "linux" => "unknown-linux-gnu",
        "macos" => "apple-darwin",
        "windows" => "pc-windows-msvc",
        other => return Err(format!("Plateforme Deno non prise en charge : {other}.")),
    };
    let installed_name = if os == "windows" { "deno.exe" } else { "deno" };
    Ok((format!("deno-{arch}-{platform}.zip"), installed_name))
}

fn parse_asset_checksum(checksums: &str, asset: &str) -> Result<String, String> {
    for line in checksums.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 2 {
            continue;
        }
        let name = parts[parts.len() - 1].trim_start_matches('*');
        if name == asset && is_sha256(parts[0]) {
            return Ok(parts[0].to_ascii_lowercase());
        }
    }
    Err(format!(
        "Somme SHA-256 officielle introuvable pour {asset}."
    ))
}

fn parse_single_checksum(text: &str) -> Result<String, String> {
    let checksum = text
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if is_sha256(&checksum) {
        Ok(checksum)
    } else {
        Err("Somme SHA-256 officielle absente ou invalide.".into())
    }
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn curl_text(url: &str) -> Result<String, String> {
    let output = Command::new("curl")
        .args([
            "-fsSL",
            "--retry",
            "3",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "-A",
            USER_AGENT,
            url,
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| {
            format!("curl est nécessaire pour télécharger les dépendances : {error}")
        })?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "Téléchargement impossible ({url}) : {}",
            message.trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

fn curl_download(url: &str, destination: &Path) -> Result<(), String> {
    let output = Command::new("curl")
        .args([
            "-fsSL",
            "--retry",
            "3",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "-A",
            USER_AGENT,
            "-o",
        ])
        .arg(destination)
        .arg(url)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| {
            format!("curl est nécessaire pour télécharger les dépendances : {error}")
        })?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Téléchargement impossible ({url}) : {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|error| format!("Lecture impossible : {error}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("Lecture impossible : {error}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn validate_binary(path: &Path, label: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(path)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Le binaire {label} téléchargé ne démarre pas : {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "Le binaire {label} téléchargé ne démarre pas correctement."
        ));
    }
    Ok(first_output_line(
        &output.stdout,
        &output.stderr,
        "version inconnue",
    ))
}

fn first_output_line(stdout: &[u8], stderr: &[u8], fallback: &str) -> String {
    let stdout = String::from_utf8_lossy(stdout);
    let stderr = String::from_utf8_lossy(stderr);
    let version = stdout
        .lines()
        .chain(stderr.lines())
        .next()
        .unwrap_or_default()
        .trim()
        .to_string();
    if version.is_empty() {
        fallback.to_string()
    } else {
        version
    }
}

fn extract_zip_member(archive: &Path, name: &str, destination: &Path) -> Result<(), String> {
    let file = File::open(archive).map_err(|error| format!("Archive illisible : {error}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|error| format!("Archive ZIP invalide : {error}"))?;
    let target_name = name;
    let index = (0..archive.len())
        .find(|index| {
            archive
                .by_index(*index)
                .ok()
                .and_then(|entry| {
                    Path::new(entry.name())
                        .file_name()
                        .map(|file_name| file_name.to_string_lossy() == target_name)
                })
                .unwrap_or(false)
        })
        .ok_or_else(|| format!("Le binaire {name} est absent de l’archive officielle."))?;
    let mut entry = archive
        .by_index(index)
        .map_err(|error| format!("Archive ZIP illisible : {error}"))?;
    let mut output =
        File::create(destination).map_err(|error| format!("Écriture impossible : {error}"))?;
    io::copy(&mut entry, &mut output)
        .map_err(|error| format!("Extraction impossible : {error}"))?;
    Ok(())
}

fn extract_zip_binaries(archive: &Path, targets: &[(&str, &Path)]) -> Result<(), String> {
    let file = File::open(archive).map_err(|error| format!("Archive illisible : {error}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|error| format!("Archive ZIP invalide : {error}"))?;
    let mut found = vec![false; targets.len()];
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("Archive ZIP illisible : {error}"))?;
        if entry.is_dir() {
            continue;
        }
        let normalized = entry.name().replace('\\', "/");
        if !normalized.contains("/bin/") {
            continue;
        }
        let base = Path::new(&normalized)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        for (position, (name, destination)) in targets.iter().enumerate() {
            if found[position] || base != *name {
                continue;
            }
            let mut output = File::create(destination)
                .map_err(|error| format!("Écriture impossible : {error}"))?;
            io::copy(&mut entry, &mut output)
                .map_err(|error| format!("Extraction impossible : {error}"))?;
            found[position] = true;
        }
    }
    if found.iter().all(|value| *value) {
        Ok(())
    } else {
        Err("FFmpeg ou FFprobe est absent de l’archive téléchargée.".into())
    }
}

fn extract_tar_binaries(
    archive: &Path,
    staging: &Path,
    targets: &[(&str, &Path)],
) -> Result<(), String> {
    let _ = fs::remove_dir_all(staging);
    fs::create_dir_all(staging)
        .map_err(|error| format!("Dossier d’extraction impossible : {error}"))?;
    let output = Command::new("tar")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(staging)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("tar est nécessaire pour extraire FFmpeg : {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "Extraction de l’archive FFmpeg impossible : {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let mut missing = Vec::new();
    for (name, destination) in targets {
        let Some(source) = find_named_binary(staging, name) else {
            missing.push(*name);
            continue;
        };
        fs::copy(&source, destination)
            .map_err(|error| format!("Copie du binaire FFmpeg impossible : {error}"))?;
    }
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "Binaire(s) absent(s) de l’archive FFmpeg : {}.",
            missing.join(", ")
        ))
    }
}

fn find_named_binary(root: &Path, name: &str) -> Option<PathBuf> {
    let mut directories = vec![root.to_path_buf()];
    while let Some(directory) = directories.pop() {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                directories.push(path);
                continue;
            }
            if path.file_name().and_then(|value| value.to_str()) != Some(name) {
                continue;
            }
            if path
                .parent()
                .and_then(|parent| parent.file_name())
                .and_then(|value| value.to_str())
                == Some("bin")
            {
                return Some(path);
            }
        }
    }
    None
}

fn find_file_named(root: &Path, name: &str) -> Option<PathBuf> {
    let mut directories = vec![root.to_path_buf()];
    while let Some(directory) = directories.pop() {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                directories.push(path);
            } else if path.file_name().and_then(|value| value.to_str()) == Some(name) {
                return Some(path);
            }
        }
    }
    None
}

fn extract_zip_safely(archive: &Path, destination: &Path) -> Result<(), String> {
    let file = File::open(archive).map_err(|error| format!("Archive illisible : {error}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|error| format!("Archive ZIP invalide : {error}"))?;
    let destination_root = destination
        .canonicalize()
        .map_err(|error| format!("Dossier d’extraction inaccessible : {error}"))?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("Archive ZIP illisible : {error}"))?;
        let name = entry.name().replace('\\', "/");
        let mut target = destination_root.clone();
        for component in Path::new(&name).components() {
            match component {
                std::path::Component::Normal(part) => target.push(part),
                std::path::Component::CurDir => {}
                _ => {
                    return Err(format!("Archive Streamlink suspecte : {name}"));
                }
            }
        }
        if !target.starts_with(&destination_root) {
            return Err(format!("Archive Streamlink suspecte : {name}"));
        }
        if entry.is_dir() {
            fs::create_dir_all(&target)
                .map_err(|error| format!("Extraction impossible : {error}"))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("Extraction impossible : {error}"))?;
        }
        let mut output =
            File::create(&target).map_err(|error| format!("Écriture impossible : {error}"))?;
        io::copy(&mut entry, &mut output)
            .map_err(|error| format!("Extraction impossible : {error}"))?;
    }
    Ok(())
}

fn copy_dir_contents(source: &Path, destination: &Path) -> Result<(), String> {
    fs::create_dir_all(destination)
        .map_err(|error| format!("Copie du build Streamlink impossible : {error}"))?;
    let entries = fs::read_dir(source)
        .map_err(|error| format!("Copie du build Streamlink impossible : {error}"))?;
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let target = destination.join(entry.file_name());
        if path.is_dir() {
            copy_dir_contents(&path, &target)?;
        } else {
            fs::copy(&path, &target)
                .map_err(|error| format!("Copie du build Streamlink impossible : {error}"))?;
        }
    }
    Ok(())
}

fn set_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))
            .map_err(|error| format!("Permissions du binaire impossibles : {error}"))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

fn replace_file(source: &Path, destination: &Path) -> Result<(), String> {
    if fs::rename(source, destination).is_ok() {
        return Ok(());
    }
    if destination.exists() {
        fs::remove_file(destination)
            .map_err(|error| format!("Remplacement du binaire impossible : {error}"))?;
    }
    fs::rename(source, destination)
        .map_err(|error| format!("Installation du binaire impossible : {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_official_checksum_list() {
        let text = format!(
            "{}  yt-dlp_linux\n{}  yt-dlp.exe\n",
            "a".repeat(64),
            "b".repeat(64)
        );
        assert_eq!(
            parse_asset_checksum(&text, "yt-dlp_linux").unwrap(),
            "a".repeat(64)
        );
        assert!(parse_asset_checksum(&text, "inconnu").is_err());
    }

    #[test]
    fn parses_a_single_checksum_file() {
        let text = format!("{}  deno-x86_64-unknown-linux-gnu.zip\n", "c".repeat(64));
        assert_eq!(parse_single_checksum(&text).unwrap(), "c".repeat(64));
        assert!(parse_single_checksum("pas une somme").is_err());
    }

    #[test]
    fn selects_a_supported_asset_for_the_current_platform() {
        assert!(ytdlp_asset().is_ok());
        assert!(deno_asset().is_ok());
    }

    #[test]
    fn selects_the_newest_matching_ffmpeg_archive() {
        let digest = format!("sha256:{}", "d".repeat(64));
        let release = serde_json::json!({
            "assets": [
                {
                    "name": "ffmpeg-n7.1-latest-linux64-gpl-7.1.tar.xz",
                    "browser_download_url": "https://example.test/7.1.tar.xz",
                    "digest": digest,
                },
                {
                    "name": "ffmpeg-n8.0-latest-linux64-gpl-8.0.tar.xz",
                    "browser_download_url": "https://example.test/8.0.tar.xz",
                    "digest": digest,
                },
                {
                    "name": "ffmpeg-n9.0-latest-win64-gpl-9.0.zip",
                    "browser_download_url": "https://example.test/9.0.zip",
                    "digest": digest,
                }
            ]
        });
        let asset = select_ffmpeg_asset(&release, "linux64", ".tar.xz").unwrap();
        assert_eq!(asset.version, "8.0");
        assert_eq!(asset.name, "ffmpeg-n8.0-latest-linux64-gpl-8.0.tar.xz");
    }

    #[test]
    fn selects_the_streamlink_asset_matching_the_requested_pattern() {
        let digest = format!("sha256:{}", "e".repeat(64));
        let release = serde_json::json!({
            "assets": [
                {
                    "name": "streamlink-8.6.3-1-cp315-cp315-manylinux_2_28_x86_64.AppImage",
                    "browser_download_url": "https://example.test/x86_64.AppImage",
                    "digest": digest,
                },
                {
                    "name": "streamlink-8.6.3-1-cp315-cp315-manylinux_2_28_aarch64.AppImage",
                    "browser_download_url": "https://example.test/aarch64.AppImage",
                    "digest": digest,
                }
            ]
        });
        let asset = select_release_asset(
            &release,
            |name| name.ends_with("_x86_64.AppImage"),
            "Streamlink",
        )
        .unwrap();
        assert_eq!(
            asset.name,
            "streamlink-8.6.3-1-cp315-cp315-manylinux_2_28_x86_64.AppImage"
        );
    }

    #[test]
    fn selects_the_windows_aria2_archive_and_pins_its_digest() {
        let release = serde_json::json!({
            "assets": [
                {
                    "name": "aria2-1.37.0-win-32bit-build1.zip",
                    "browser_download_url": "https://example.test/aria2-win32.zip"
                },
                {
                    "name": "aria2-1.37.0-win-64bit-build1.zip",
                    "browser_download_url": "https://example.test/aria2-win64.zip"
                },
                {
                    "name": "aria2-1.37.0.tar.xz",
                    "browser_download_url": "https://example.test/aria2.tar.xz"
                }
            ]
        });
        let asset = select_aria2_windows_asset(&release, "64bit").unwrap();
        assert_eq!(asset.name, "aria2-1.37.0-win-64bit-build1.zip");
        assert_eq!(asset.url, "https://example.test/aria2-win64.zip");
        assert_eq!(
            asset.digest.as_deref(),
            Some("67d015301eef0b612191212d564c5bb0a14b5b9c4796b76454276a4d28d9b288")
        );
    }
}
