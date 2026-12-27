use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(unix)]
pub use libc::{SIGINT, SIGKILL, SIGTERM};
#[cfg(not(unix))]
pub const SIGINT: i32 = 2;
#[cfg(not(unix))]
pub const SIGKILL: i32 = 9;
#[cfg(not(unix))]
pub const SIGTERM: i32 = 15;

pub struct SpawnedProcess {
    pub child: Child,
    pub output: os_pipe::PipeReader,
}

pub fn spawn_process(command: &[String]) -> std::io::Result<SpawnedProcess> {
    let Some((program, arguments)) = command.split_first() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "commande vide",
        ));
    };
    let mut process = Command::new(program);
    let (output, writer) = os_pipe::pipe()?;
    let error_writer = writer.try_clone()?;
    process
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::from(writer))
        .stderr(Stdio::from(error_writer));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        process.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        process.creation_flags(CREATE_NEW_PROCESS_GROUP);
    }
    Ok(SpawnedProcess {
        child: process.spawn()?,
        output,
    })
}

pub fn kill_process_group(pid: u32, signal: i32) {
    #[cfg(unix)]
    unsafe {
        libc::kill(-(pid as i32), signal);
    }
    #[cfg(windows)]
    {
        let _ = signal;
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

pub fn escalate_process_group(pid: u32) {
    kill_process_group(pid, SIGINT);
    for (signal, grace) in [
        (SIGTERM, Duration::from_secs(4)),
        (SIGKILL, Duration::from_secs(2)),
    ] {
        thread::sleep(grace);
        kill_process_group(pid, signal);
    }
}

pub struct SeparateOutput {
    pub exit_code: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub timed_out: bool,
}

/// Exécute une commande avec stdout et stderr séparés, sous un délai maximal.
/// Utilisé pour les analyses `yt-dlp --dump-single-json`, dont la sortie JSON
/// ne doit pas être mélangée aux avertissements.
pub fn run_command_separate(
    command: &[String],
    timeout: Duration,
) -> std::io::Result<SeparateOutput> {
    let Some((program, arguments)) = command.split_first() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "commande vide",
        ));
    };
    let mut process = Command::new(program);
    process
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        process.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        process.creation_flags(CREATE_NEW_PROCESS_GROUP);
    }
    let mut child = process.spawn()?;
    let pid = child.id();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stdout_reader = thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(mut stdout) = stdout {
            let _ = stdout.read_to_end(&mut buffer);
        }
        buffer
    });
    let stderr_reader = thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(mut stderr) = stderr {
            let _ = stderr.read_to_end(&mut buffer);
        }
        buffer
    });
    let started = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() >= timeout => {
                timed_out = true;
                kill_process_group(pid, SIGKILL);
                break child.wait()?;
            }
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(error) => {
                kill_process_group(pid, SIGKILL);
                let _ = child.wait();
                return Err(error);
            }
        }
    };
    Ok(SeparateOutput {
        exit_code: status.code().unwrap_or(1),
        stdout: stdout_reader.join().unwrap_or_default(),
        stderr: stderr_reader.join().unwrap_or_default(),
        timed_out,
    })
}
