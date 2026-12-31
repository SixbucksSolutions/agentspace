//! Test child of the loopback listener. It records only that it started, never its arguments.
//! The tests put a copy in their own temporary folder. Nothing here interprets a command.

#![forbid(unsafe_code)]

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

/// A lock held for the process's lifetime lets the test check the whole tree without a PID.
/// The limit also ends the stand-in if the test program itself disappears.
fn hold(dir: &Path, descendant: bool) -> io::Result<()> {
    let file = File::create(dir.join(if descendant { "leaf" } else { "root" }))?;
    file.lock()?;
    if descendant {
        io::stdout().write_all(b"Ready")?;
        io::stdout().flush()?;
    } else {
        // This process and its child are part of the same tree. The listener owns the tree.
        let mut child = Command::new(std::env::current_exe()?)
            .arg("leaf")
            .stdin(Stdio::null())
            .spawn()?;
        let _ = child.wait()?;
        return Ok(());
    }
    let end = Instant::now() + Duration::from_secs(60);
    while dir.exists() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

fn main() -> io::Result<ExitCode> {
    let exe = std::env::current_exe()?;
    let dir = exe.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "-T") {
        // As for a direct ssh, the proxy must recheck the lease before starting a host.
        for key in ["AGENTSPACE_NESTED", "AGENTSPACE_NO_PROOF"] {
            if std::env::var_os(key).is_some() {
                return Err(io::Error::other("Unexpected proxy flag"));
            }
        }
    }
    if args.last().is_some_and(|arg| arg == "self-stop") {
        File::create(dir.join("released"))?;
        let until = Instant::now() + Duration::from_secs(15);
        while !dir.join("continue").exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        // Output larger than both the child pipe and the bounded queue.
        io::stdout().write_all(&vec![0; 1_000_000])?;
        File::create(dir.join("last-step"))?;
        return Ok(ExitCode::SUCCESS);
    }
    #[cfg(windows)]
    if args == ["detached"] {
        // Only work requested AFTER the caller has exited proves survival.
        let end = Instant::now() + Duration::from_secs(30);
        while dir.exists() && Instant::now() < end {
            if dir.join("continue").exists() {
                File::create(dir.join("done"))?;
                return Ok(ExitCode::SUCCESS);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        return Ok(ExitCode::FAILURE);
    }
    #[cfg(windows)]
    if matches!(
        args.last().map(String::as_str),
        Some("detach" | "detach-wait")
    ) {
        use agentspace_detach::{Detach, WmiDetach};
        let lock = File::create(dir.join("running"))?;
        lock.lock()?;
        WmiDetach
            .start(&exe, &["detached"], dir, &[])
            .map_err(|_| io::Error::other("Detached start failed"))?;
        io::stdout().write_all(b"+")?;
        io::stdout().flush()?;
        if args.last().is_some_and(|arg| arg == "detach-wait") {
            let until = Instant::now() + Duration::from_secs(15);
            while !dir.join("end-parent").exists() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        return Ok(ExitCode::SUCCESS);
    }
    if args == ["leaf"] {
        hold(dir, true)?;
        return Ok(ExitCode::SUCCESS);
    }
    OpenOptions::new()
        .append(true)
        .open(dir.join("starts"))?
        .write_all(b"+")?;
    if args.last().is_some_and(|word| word == "hold-tree") {
        hold(dir, false)?;
    } else if args.last().is_some_and(|word| word == "stream") {
        io::stdout().write_all(b"Ready")?;
        io::stdout().flush()?;
        io::stderr().write_all(&[0, 255, 10])?;
        io::copy(&mut io::stdin().lock(), &mut io::stdout().lock())?;
    } else {
        serde_json::to_writer(io::stdout().lock(), &args)?;
    }
    Ok(ExitCode::from(37))
}
