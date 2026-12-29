//! The ProxyCommand's Windows calls, and the only module of this crate with `unsafe`.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! Rust edition 2024 makes `std::env::set_var` unsafe, and the operator never changes its own
//! environment (operator.md, Environment variables). The ProxyCommand's step 2 puts two folders
//! first on `PATH` for everything `up`'s steps start, so it does it through the Windows API,
//! which locks the environment block itself.
//!
//! - [`set_path`] is `SetEnvironmentVariableW` for `PATH`.
//! - [`StdoutGuard`] sends the process's standard output handle to its standard error handle for
//!   as long as it lives, so that nothing `up`'s steps write or let a program write to stdout
//!   reaches the SSH connection (operator.md, The ProxyCommand, step 3).
//! - [`repair_console`] leaves a console on standard error in the output mode ssh needs
//!   (operator.md, The ProxyCommand, What it MUST NOT do: "Leave the console broken").

#![warn(unused_results)]

use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;

use windows_sys::Win32::Foundation::{ERROR_SHARING_VIOLATION, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Console::{
    CONSOLE_MODE, DISABLE_NEWLINE_AUTO_RETURN, ENABLE_PROCESSED_OUTPUT, ENABLE_WRAP_AT_EOL_OUTPUT,
    GetConsoleMode, GetStdHandle, STD_ERROR_HANDLE, STD_HANDLE, STD_OUTPUT_HANDLE, SetConsoleMode,
    SetStdHandle,
};
use windows_sys::Win32::System::Environment::SetEnvironmentVariableW;

/// Sets this process's `PATH`, which every program started afterwards inherits. `false` when the
/// call fails.
///
/// The ProxyCommand MAY set its own `PATH`, once, from its `main`, before any thread starts, in
/// this Windows module (architect, 2026-11-19, for E0.06-T03-S03; operator.md, The ProxyCommand,
/// step 2 with FB-10). The ruling that the operator never changes its own environment binds the
/// operator's libraries, which run inside other programs; no library calls this. It is reached
/// only from step 2 of `proxy`, which only `main`'s call to `run` reaches, after the argument and
/// alias checks and before any program or thread is started.
pub fn set_path(value: &OsStr) -> bool {
    let name: Vec<u16> = "PATH".encode_utf16().chain(Some(0)).collect();
    let value: Vec<u16> = value.encode_wide().chain(Some(0)).collect();
    // SAFETY: both buffers are NUL-terminated UTF-16 that outlive the call.
    unsafe { SetEnvironmentVariableW(name.as_ptr(), value.as_ptr()) != 0 }
}

/// `FILE_SHARE_READ`, `FILE_SHARE_WRITE` and `FILE_SHARE_DELETE`, the share mode of the lease state
/// file's read (state.md, Replacing a file), so that it never blocks a writer's rename.
const SHARE_READ_WRITE_DELETE: u32 = 0x1 | 0x2 | 0x4;

/// Opens the lease state file for reading, sharing read, write and delete (operator.md, From the
/// ProxyCommand, step 3). Safe code: std's own `share_mode`.
pub fn open_shared(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ_WRITE_DELETE)
        .open(path)
}

/// Whether an open was refused on a sharing violation (`ERROR_SHARING_VIOLATION`) and nothing
/// else: another process holds the file without sharing the access the open asks. The only
/// failure the ProxyCommand's read tries again (pin P23). A lock violation is not one.
pub fn is_sharing_violation(error: &io::Error) -> bool {
    error.raw_os_error().and_then(|c| u32::try_from(c).ok()) == Some(ERROR_SHARING_VIOLATION)
}

/// Makes `handle` the process's standard handle `which`.
fn set_std(which: STD_HANDLE, handle: HANDLE) -> io::Result<()> {
    // SAFETY: SetStdHandle takes no pointers and only records the handle.
    if unsafe { SetStdHandle(which, handle) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// While it lives, standard output is standard error. Dropping it, or [`StdoutGuard::restore`],
/// gives the process its own standard output back.
pub struct StdoutGuard {
    saved: HANDLE,
    active: bool,
}

impl StdoutGuard {
    /// Redirects standard output to standard error. Does nothing, and guards nothing, when the
    /// process has no standard error to send it to.
    pub fn new() -> StdoutGuard {
        // SAFETY: GetStdHandle and SetStdHandle take no pointers.
        unsafe {
            let saved = GetStdHandle(STD_OUTPUT_HANDLE);
            let err = GetStdHandle(STD_ERROR_HANDLE);
            let usable = !err.is_null() && err != INVALID_HANDLE_VALUE;
            let active = usable && SetStdHandle(STD_OUTPUT_HANDLE, err) != 0;
            StdoutGuard { saved, active }
        }
    }

    /// Puts the process's own standard output back. It MUST be called before the tunnel starts, and
    /// the tunnel MUST NOT start after an error: it would write to standard error, and ssh would wait
    /// in vain.
    pub fn restore(&mut self) -> io::Result<()> {
        if self.active {
            set_std(STD_OUTPUT_HANDLE, self.saved)?;
            self.active = false;
        }
        Ok(())
    }
}

impl Drop for StdoutGuard {
    fn drop(&mut self) {
        // Only a way out with no tunnel comes here with it still redirected, and nothing is then
        // written to standard output.
        let _ = self.restore();
    }
}

/// The output mode ssh needs: processed output and wrap at end of line on, and
/// `DISABLE_NEWLINE_AUTO_RETURN` off, every other bit as it was.
pub fn repaired_mode(mode: CONSOLE_MODE) -> CONSOLE_MODE {
    (mode | ENABLE_PROCESSED_OUTPUT | ENABLE_WRAP_AT_EOL_OUTPUT) & !DISABLE_NEWLINE_AUTO_RETURN
}

/// When standard error is a console, sets its output mode to [`repaired_mode`] of what it is.
/// Does nothing when standard error is not a console, or the mode is already right.
pub fn repair_console() {
    // SAFETY: GetStdHandle takes no pointers; GetConsoleMode writes one CONSOLE_MODE to a local
    // that outlives the call, and fails for a handle that is not a console's. A mode that cannot be
    // set is left as it is: the connection works, and only its lines may look wrong.
    unsafe {
        let err = GetStdHandle(STD_ERROR_HANDLE);
        if err.is_null() || err == INVALID_HANDLE_VALUE {
            return;
        }
        let mut mode: CONSOLE_MODE = 0;
        if GetConsoleMode(err, &mut mode) == 0 {
            return;
        }
        let want = repaired_mode(mode);
        if want != mode {
            let _ = SetConsoleMode(err, want);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::process::{Command, Stdio};

    #[test]
    fn the_console_mode_ssh_needs() {
        // Both bits turned on, the auto-return bit turned off, the others kept.
        assert_eq!(repaired_mode(0), 3);
        assert_eq!(repaired_mode(DISABLE_NEWLINE_AUTO_RETURN), 3);
        assert_eq!(repaired_mode(0x4 | 0x8 | 0x10), 0x4 | 0x10 | 3);
        assert_eq!(repaired_mode(3), 3);
    }

    #[test]
    fn a_standard_handle_that_windows_does_not_set_is_an_error() {
        // 7 is no standard handle, so nothing of this process changes.
        assert!(set_std(7, std::ptr::null_mut()).is_err());
    }

    const MARK_GUARDED: &str = "GUARDED-WRITE";
    const MARK_CHILD: &str = "GUARDED-CHILD";
    const MARK_AFTER: &str = "AFTER-RESTORE";

    /// Run only by [`the_guard_sends_stdout_to_stderr`], in a process of its own, since it changes
    /// the process's standard output handle.
    #[test]
    #[ignore = "run in a child process by the_guard_sends_stdout_to_stderr"]
    fn guard_child() {
        let mut guard = StdoutGuard::new();
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{MARK_GUARDED}");
        let _ = out.flush();
        // A program started while the guard lives inherits the redirected handle.
        let system_root = std::env::var_os("SystemRoot").expect("SystemRoot");
        let cmd = std::path::Path::new(&system_root)
            .join("System32")
            .join("cmd.exe");
        let _ = Command::new(cmd)
            .args(["/d", "/c", "echo", MARK_CHILD])
            .stdin(Stdio::null())
            .status();
        guard.restore().unwrap();
        let _ = writeln!(out, "{MARK_AFTER}");
        let _ = out.flush();
    }

    #[test]
    fn the_guard_sends_stdout_to_stderr() {
        let home =
            std::env::temp_dir().join(format!("agentspace-ssh-proxy-guard-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let exe = std::env::current_exe().unwrap();
        let system_root = std::env::var_os("SystemRoot").expect("SystemRoot");
        let out = Command::new(exe)
            .args([
                "--exact",
                "platform::tests::guard_child",
                "--ignored",
                "--test-threads=1",
            ])
            .env_clear()
            .env("SystemRoot", &system_root)
            .env("USERPROFILE", &home)
            .env("HOME", &home)
            .env("LOCALAPPDATA", &home)
            .env("APPDATA", &home)
            .env("TEMP", &home)
            .env("TMP", &home)
            .current_dir(&home)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&home);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "the child test failed");
        assert!(
            !stdout.contains(MARK_GUARDED) && !stdout.contains(MARK_CHILD),
            "a write to stdout while the guard lives reached stdout"
        );
        assert!(
            stderr.contains(MARK_GUARDED) && stderr.contains(MARK_CHILD),
            "a write to stdout while the guard lives did not reach stderr"
        );
        assert!(
            stdout.contains(MARK_AFTER),
            "stdout is not the process's own after restore"
        );
    }
}
