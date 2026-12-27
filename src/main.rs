use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use kagestream_rs::capture::CaptureManager;
use kagestream_rs::music::MusicManager;
use kagestream_rs::server::start_server;
use kagestream_rs::tools::Tools;
use kagestream_rs::youtube::YoutubeManager;
use kagestream_rs::{APP_NAME, APP_TITLE};

struct Options {
    server_only: bool,
    qml: Option<PathBuf>,
    self_test: bool,
}

fn parse_args() -> Result<Options, String> {
    let mut options = Options {
        server_only: false,
        qml: env::var_os("KAGESTREAM_QML").map(PathBuf::from),
        self_test: false,
    };
    let mut args = env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--server-only" => options.server_only = true,
            "--self-test" => options.self_test = true,
            "--qml" => {
                options.qml = Some(PathBuf::from(args.next().ok_or("--qml attend un chemin.")?));
            }
            "--help" | "-h" => {
                println!(
                    "{APP_NAME} — {APP_TITLE}\n\n\
                     Usage : kagestream-rs [--qml RUNTIME_QML] [--server-only] [--self-test]\n\n\
                     Variables :\n  KAGESTREAM_QML       runtime QML (qml6, qml)\n  \
                     KAGESTREAM_QT_ROOT   racine Qt (bin/qml, plugins/, qml/)\n  \
                     KAGESTREAM_STREAMLINK, KAGESTREAM_FFMPEG, KAGESTREAM_FFPROBE\n"
                );
                std::process::exit(0);
            }
            other => return Err(format!("Argument inconnu : {other}")),
        }
    }
    Ok(options)
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{APP_NAME} : {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let options = parse_args()?;
    let tools = Tools::discover();
    let manager = CaptureManager::new(tools.clone());
    let log_sink: Arc<dyn Fn(String) + Send + Sync> = {
        let log_target = Arc::clone(&manager);
        Arc::new(move |text| log_target.log(text))
    };
    let youtube = YoutubeManager::new(tools.clone(), Arc::clone(&log_sink));
    let music = MusicManager::new(tools, log_sink);
    let server = start_server(
        Arc::clone(&manager),
        Some(Arc::clone(&youtube)),
        Some(Arc::clone(&music)),
    )
    .map_err(|error| error.to_string())?;
    let qml_url = format!("{}/qml/Main.qml", server.url());
    manager.log(format!("[INFO] Interface Qt : {qml_url}"));

    if options.self_test {
        let result = self_test(&server.url());
        println!("{result}");
        manager.shutdown();
        youtube.shutdown();
        music.shutdown();
        server.stop();
        return if result.starts_with("OK") {
            Ok(())
        } else {
            Err("auto-test en échec".into())
        };
    }

    if options.server_only {
        println!("{qml_url}");
        while !server.shutdown_requested() {
            thread::sleep(Duration::from_millis(200));
        }
        manager.shutdown();
        youtube.shutdown();
        music.shutdown();
        server.stop();
        return Ok(());
    }

    let runtime = options
        .qml
        .or_else(find_qml_runtime)
        .ok_or_else(|| {
            "runtime QML introuvable. Installe Qt 6 (module QtDeclarative), ou indique-le avec --qml ou KAGESTREAM_QML.".to_string()
        })?;
    let mut command = Command::new(&runtime);
    command
        .arg(&qml_url)
        .stdin(Stdio::null())
        .env("QT_QUICK_CONTROLS_STYLE", "Fusion");
    configure_qt_environment(&mut command, &runtime);
    let status = command
        .status()
        .map_err(|error| format!("Impossible de lancer {} : {error}", runtime.display()))?;
    manager.shutdown();
    youtube.shutdown();
    music.shutdown();
    server.stop();
    if status.success() {
        Ok(())
    } else {
        Err(format!("Le runtime QML a quitté avec le statut {status}."))
    }
}

fn self_test(base_url: &str) -> String {
    use std::io::{Read, Write};
    let address = base_url.trim_start_matches("http://");
    let mut stream = match std::net::TcpStream::connect(address) {
        Ok(stream) => stream,
        Err(error) => return format!("ÉCHEC : serveur local inaccessible ({error})"),
    };
    let request =
        format!("GET /api/state HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
    if let Err(error) = stream.write_all(request.as_bytes()) {
        return format!("ÉCHEC : requête locale impossible ({error})");
    }
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut response = String::new();
    if let Err(error) = stream.read_to_string(&mut response) {
        return format!("ÉCHEC : réponse locale illisible ({error})");
    }
    if !response.starts_with("HTTP/1.1 200") || !response.contains("\"tools\"") {
        return "ÉCHEC : l’API d’état n’a pas répondu correctement".into();
    }
    let tools = Tools::discover();
    format!(
        "OK — serveur local, API d’état, FFmpeg={}, FFprobe={}, Streamlink={}",
        tools.ffmpeg.is_some(),
        tools.ffprobe.is_some(),
        tools.streamlink.is_some()
    )
}

fn find_qml_runtime() -> Option<PathBuf> {
    if let Some(root) = env::var_os("KAGESTREAM_QT_ROOT")
        && let Some(path) = qml_in_root(&PathBuf::from(root))
    {
        return Some(path);
    }
    if let Ok(executable) = env::current_exe()
        && let Some(directory) = executable.parent()
    {
        for root in [directory.join("qt"), directory.join("../Resources/qt")] {
            if let Some(path) = qml_in_root(&root) {
                return Some(path);
            }
        }
    }
    let path = env::var_os("PATH")?;
    for directory in env::split_paths(&path) {
        for candidate in qml_runtime_names() {
            let path = directory.join(candidate);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

fn qml_in_root(root: &Path) -> Option<PathBuf> {
    for candidate in qml_runtime_names() {
        let path = root.join("bin").join(candidate);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

fn qml_runtime_names() -> Vec<String> {
    if cfg!(windows) {
        vec!["qml6.exe".into(), "qml.exe".into()]
    } else {
        vec!["qml6".into(), "qml".into()]
    }
}

fn configure_qt_environment(command: &mut Command, runtime: &Path) {
    let Some(root) = runtime.parent().and_then(Path::parent) else {
        return;
    };
    let plugin_path = root.join("plugins");
    if plugin_path.is_dir() {
        command.env("QT_PLUGIN_PATH", &plugin_path);
    }
    let qml_path = root.join("qml");
    if qml_path.is_dir() {
        command.env("QML_IMPORT_PATH", &qml_path);
    }
    let library_variable = if cfg!(target_os = "macos") {
        "DYLD_LIBRARY_PATH"
    } else if cfg!(windows) {
        "PATH"
    } else {
        "LD_LIBRARY_PATH"
    };
    let mut directories = vec![
        root.to_path_buf(),
        root.join("bin"),
        root.join("lib"),
        root.join("runtime-libs"),
    ];
    if let Some(existing) = env::var_os(library_variable) {
        directories.extend(env::split_paths(&existing));
    }
    if let Ok(joined) = env::join_paths(directories) {
        command.env(library_variable, joined);
    }
    if cfg!(target_os = "macos")
        && let Some(library_dir) = root.join("lib").to_str()
    {
        command.env("DYLD_FRAMEWORK_PATH", library_dir);
    }
}
