//! Looking at a process (docs/keeper.md, Trusting the record): its creation time and its command
//! line, read through a handle with only the rights to read its limited information and to wait
//! on it.

use super::{Owned, filetime_ms};
use crate::time::format_ms;
use agentspace_keeper_api::{ProcessInfo, Query};
use windows_sys::Wdk::System::Threading::{
    NtQueryInformationProcess, ProcessCommandLineInformation,
};
use windows_sys::Win32::Foundation::{
    ERROR_INVALID_PARAMETER, FILETIME, GetLastError, HANDLE, UNICODE_STRING, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    WaitForSingleObject,
};

/// A process's creation time, UTC, truncated to the millisecond: `YYYY-MM-DDTHH:MM:SS.fffZ`.
pub(crate) fn creation_time(process: HANDLE) -> Option<String> {
    let mut times = [FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    }; 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: the handle is open with at least limited query rights; the four out-parameters are
    // ours.
    let ok = unsafe { GetProcessTimes(process, created, exited, kernel, user) };
    if ok == 0 {
        return None;
    }
    Some(format_ms(filetime_ms(times[0])))
}

/// A process's command line, read back from it, or `None` when it cannot be read.
pub(crate) fn command_line(process: HANDLE) -> Option<String> {
    // The answer is a UNICODE_STRING followed by its text. A u64 buffer keeps it aligned.
    let mut size: u32 = 0;
    // SAFETY: a call with no buffer only gives the size the answer needs.
    unsafe {
        NtQueryInformationProcess(
            process,
            ProcessCommandLineInformation,
            std::ptr::null_mut(),
            0,
            &mut size,
        )
    };
    let size = size.max(std::mem::size_of::<UNICODE_STRING>() as u32);
    let mut buffer = vec![0u64; (size as usize).div_ceil(8) + 1];
    let length = (buffer.len() * 8) as u32;
    let mut written: u32 = 0;
    // SAFETY: the buffer is ours, aligned for a UNICODE_STRING, and its length is given.
    let status = unsafe {
        NtQueryInformationProcess(
            process,
            ProcessCommandLineInformation,
            buffer.as_mut_ptr().cast(),
            length,
            &mut written,
        )
    };
    if status < 0 {
        return None;
    }
    // SAFETY: on success the buffer starts with a UNICODE_STRING whose text lies inside the
    // buffer, as the call wrote it.
    unsafe {
        let s = &*(buffer.as_ptr().cast::<UNICODE_STRING>());
        if s.Buffer.is_null() || s.Length == 0 {
            return Some(String::new());
        }
        let start = s.Buffer as usize;
        let base = buffer.as_ptr() as usize;
        let units = usize::from(s.Length) / 2;
        if start < base || start + units * 2 > base + buffer.len() * 8 {
            return None;
        }
        let text = std::slice::from_raw_parts(s.Buffer, units);
        Some(String::from_utf16_lossy(text))
    }
}

/// The reads step 7 makes of one open process (keeper.md, The handshake, step 7), each on the
/// same handle, so that a test can stand in for them.
pub(crate) trait Reads {
    /// Whether the process has exited: a wait of 0 on it. A wait that fails reads as running.
    fn exited(&self) -> bool;
    /// Its creation time, or the Windows error of a read that failed.
    fn creation_time(&self) -> Result<String, u32>;
    /// Its command line, or `None` when it cannot be read.
    fn command_line(&self) -> Option<String>;
}

/// Step 7's look at an open process, by its three reads. **K1 (D138, #0269):** when the exit
/// state says running and a later read of the creation time or the command line fails, the exit
/// state is read once more, on the same handle: exited, the process is `Gone`, which the handshake
/// reports as a holder that exited at once; still running, the answer is today's, `CannotOpen`
/// for the creation time and a command line of `None`.
pub(crate) fn look<R: Reads>(reads: &R) -> Query {
    if reads.exited() {
        return Query::Gone;
    }
    let process_started_at = match reads.creation_time() {
        Ok(t) => t,
        Err(_) if reads.exited() => return Query::Gone,
        Err(error) => return Query::CannotOpen(error),
    };
    let command_line = match reads.command_line() {
        Some(line) => Some(line),
        None if reads.exited() => return Query::Gone,
        None => None,
    };
    Query::Running(ProcessInfo {
        process_started_at,
        command_line,
    })
}

/// The three reads, on a real handle.
struct OnHandle(HANDLE);

impl Reads for OnHandle {
    fn exited(&self) -> bool {
        // SAFETY: the handle is open with the right to wait on it; a wait of 0 never blocks.
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
    }

    fn creation_time(&self) -> Result<String, u32> {
        // SAFETY: reads this thread's last error, right after the call that failed.
        creation_time(self.0).ok_or_else(|| unsafe { GetLastError() })
    }

    fn command_line(&self) -> Option<String> {
        command_line(self.0)
    }
}

/// Looks at a process once, with no wait but K1's second read of its exit state.
pub(crate) fn query(pid: u32) -> Query {
    // SAFETY: OpenProcess takes no pointers; a null handle is checked.
    let handle = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        )
    };
    if handle.is_null() {
        // SAFETY: reads this thread's last error.
        let error = unsafe { GetLastError() };
        return if error == ERROR_INVALID_PARAMETER {
            Query::Gone
        } else {
            Query::CannotOpen(error)
        };
    }
    let handle = Owned(handle);
    look(&OnHandle(handle.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    const AT: &str = "2026-12-03T10:00:00.123Z";
    const LINE: &str =
        r#""C:\Tools\OpenSSH\ssh.exe" -N -o ExitOnForwardFailure=yes agentspace-demo-0a1b2c3d"#;

    /// Step 7's reads, scripted: each read of the exit state takes the next answer, and the last
    /// one stands once they run out. It counts the exit-state reads.
    struct Scripted {
        exits: RefCell<Vec<bool>>,
        exit_reads: Cell<u32>,
        time: Result<String, u32>,
        line: Option<String>,
    }

    impl Scripted {
        fn new(exits: &[bool], time: Result<&str, u32>, line: Option<&str>) -> Scripted {
            Scripted {
                exits: RefCell::new(exits.iter().rev().copied().collect()),
                exit_reads: Cell::new(0),
                time: time.map(str::to_string),
                line: line.map(str::to_string),
            }
        }
    }

    impl Reads for Scripted {
        fn exited(&self) -> bool {
            self.exit_reads.set(self.exit_reads.get() + 1);
            let mut exits = self.exits.borrow_mut();
            if exits.len() > 1 {
                exits.pop().unwrap()
            } else {
                exits[0]
            }
        }
        fn creation_time(&self) -> Result<String, u32> {
            self.time.clone()
        }
        fn command_line(&self) -> Option<String> {
            self.line.clone()
        }
    }

    fn running(line: Option<&str>) -> Query {
        Query::Running(ProcessInfo {
            process_started_at: AT.to_string(),
            command_line: line.map(str::to_string),
        })
    }

    /// K1 (D138, #0269): running at the first read, its command line then unread, and exited at
    /// the second read: `Gone`, which the handshake reports as exited at once.
    // Plant: k1-no-second-read
    #[test]
    fn k1_a_process_that_exits_before_its_command_line_is_read_is_gone() {
        let reads = Scripted::new(&[false, true], Ok(AT), None);
        assert_eq!((look(&reads), reads.exit_reads.get()), (Query::Gone, 2));
    }

    /// K1: the same when the creation time is the read that fails.
    // Plant: k1-no-second-read
    #[test]
    fn k1_a_process_that_exits_before_its_creation_time_is_read_is_gone() {
        let reads = Scripted::new(&[false, true], Err(6), Some(LINE));
        assert_eq!((look(&reads), reads.exit_reads.get()), (Query::Gone, 2));
    }

    /// K1: still running at the second read, the answers are today's: a command line of `None`,
    /// which is `runs unrecorded`, and `CannotOpen` for the creation time, which is `may be running
    /// unrecorded`.
    // Plant: k1-gone-always
    #[test]
    fn k1_a_process_still_running_at_the_second_read_keeps_todays_answer() {
        let unread_line = Scripted::new(&[false, false], Ok(AT), None);
        assert_eq!(
            (look(&unread_line), unread_line.exit_reads.get()),
            (running(None), 2)
        );
        let unread_time = Scripted::new(&[false, false], Err(5), Some(LINE));
        assert_eq!(
            (look(&unread_time), unread_time.exit_reads.get()),
            (Query::CannotOpen(5), 2)
        );
    }

    /// Exited at the first read is `Gone` with one read; every read whole is `Running` with one
    /// read of the exit state, and no second.
    #[test]
    fn a_process_read_whole_is_read_once_and_one_exited_at_once_is_gone() {
        let gone = Scripted::new(&[true], Ok(AT), Some(LINE));
        assert_eq!((look(&gone), gone.exit_reads.get()), (Query::Gone, 1));
        let whole = Scripted::new(&[false, true], Ok(AT), Some(LINE));
        assert_eq!(
            (look(&whole), whole.exit_reads.get()),
            (running(Some(LINE)), 1)
        );
    }

    #[test]
    fn this_process_is_running_with_its_own_command_line_and_a_millisecond_time() {
        let Query::Running(info) = query(std::process::id()) else {
            panic!("This process was not found running.");
        };
        assert_eq!(info.process_started_at.len(), 24);
        assert!(info.process_started_at.ends_with('Z'));
        let line = info.command_line.unwrap();
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_stem().unwrap().to_string_lossy().into_owned();
        assert!(
            line.contains(&name),
            "The command line does not name the test."
        );
    }

    #[test]
    fn a_process_that_ended_is_gone() {
        let home = crate::testing::Scratch::new("gone");
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .current_dir(home.path())
            .env("USERPROFILE", home.path())
            .env("HOME", home.path())
            .env("LOCALAPPDATA", home.path())
            .env("APPDATA", home.path())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        child.wait().unwrap();
        drop(child);
        assert_eq!(query(pid), Query::Gone);
    }
}
