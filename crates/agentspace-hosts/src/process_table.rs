//! The running processes of this Windows, for the names `start.log` gives (D171 G3, D172 K12): the
//! only module of this crate that MAY use `unsafe`.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! Each `unsafe` block is one Win32 call, given a buffer this module owns or a handle it holds open,
//! and every handle it opens is an `OwnedHandle`, closed when dropped. It asks for a process's times
//! alone, and MUST NOT read a command line, a path or a user. Nothing here fails: a table that cannot
//! be taken is an empty one, which gives no names.

#![warn(unused_results)]

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use windows_sys::Win32::Foundation::{
    ERROR_INVALID_PARAMETER, FALSE, FILETIME, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    GetProcessId, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

use crate::ancestors::{Created, Process, names_above};

/// The names above this process now, from one snapshot of the running processes.
pub(crate) fn names_above_this_process() -> String {
    names_above(std::process::id(), &snapshot(), &created)
}

fn raw(handle: &OwnedHandle) -> HANDLE {
    handle.as_raw_handle() as HANDLE
}

/// Every running process, or none when Windows gives no snapshot.
fn snapshot() -> Vec<Process> {
    // SAFETY: no pointers.
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE || snap.is_null() {
        return Vec::new();
    }
    // SAFETY: `snap` is a handle just opened and owned by nothing else.
    let snap = unsafe { OwnedHandle::from_raw_handle(snap) };
    // SAFETY: PROCESSENTRY32W is plain data, for which all zeroes is valid.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = u32::try_from(std::mem::size_of::<PROCESSENTRY32W>()).unwrap_or(0);
    let mut table = Vec::new();
    // SAFETY: `entry` is a writable PROCESSENTRY32W with its size set, and `snap` is open.
    let mut ok = unsafe { Process32FirstW(raw(&snap), &mut entry) };
    while ok != FALSE {
        table.push(Process {
            id: entry.th32ProcessID,
            parent: entry.th32ParentProcessID,
            name: image_name(&entry.szExeFile),
        });
        // SAFETY: as above.
        ok = unsafe { Process32NextW(raw(&snap), &mut entry) };
    }
    table
}

/// The image's file name in `units`, up to its NUL, or all of them when there is none. A unit that
/// is not valid UTF-16 becomes U+FFFD.
fn image_name(units: &[u16]) -> String {
    let end = units
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

/// When the process `id` was made, in FILETIME ticks. Windows answers ERROR_INVALID_PARAMETER for an
/// ID no process has, so every other refusal is of a process that is running.
fn created(id: u32) -> Created {
    // SAFETY: no pointers.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, id) };
    if handle.is_null() {
        // SAFETY: reads the calling thread's last error, and has no preconditions.
        return match unsafe { GetLastError() } {
            ERROR_INVALID_PARAMETER => Created::Ended,
            _ => Created::NotReadable,
        };
    }
    // SAFETY: `handle` is a handle just opened and owned by nothing else.
    let process = unsafe { OwnedHandle::from_raw_handle(handle) };
    // Windows takes no notice of an ID's two low bits, so the ID of a process that has ended can open
    // another one.
    // SAFETY: `process` is open and has the right to be asked for its ID.
    if unsafe { GetProcessId(raw(&process)) } != id {
        return Created::Ended;
    }
    const ZERO: FILETIME = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut made, mut ended, mut kernel, mut user) = (ZERO, ZERO, ZERO, ZERO);
    // SAFETY: four writable FILETIMEs, and `process` is open with the right to be asked its times.
    let ok =
        unsafe { GetProcessTimes(raw(&process), &mut made, &mut ended, &mut kernel, &mut user) };
    if ok == FALSE {
        return Created::NotReadable;
    }
    Created::At((u64::from(made.dwHighDateTime) << 32) | u64::from(made.dwLowDateTime))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// Set, in the child this test starts of its own program, to any value.
    const CHILD: &str = "AGENTSPACE_HOSTS_TEST_NAMES_CHILD";
    const MARK: &str = "Names above: ";

    /// The program of this test runs itself, and its child's first name above is this program's: a
    /// parent that is running, waiting for it, and made before it. Nothing is said of the names
    /// after it, since whatever started the tests is free to end.
    #[test]
    fn the_first_name_above_a_child_is_its_parents_image_name() {
        if std::env::var_os(CHILD).is_some() {
            println!("{MARK}{}", names_above_this_process());
            return;
        }
        let own = std::env::current_exe().unwrap();
        let output = Command::new(&own)
            .args([
                "--exact",
                "--nocapture",
                "process_table::tests::the_first_name_above_a_child_is_its_parents_image_name",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        // With one test thread, libtest writes `test <name> ... ` before it on the same line.
        let names = text
            .lines()
            .find_map(|line| line.split_once(MARK))
            .expect("The child says its names")
            .1;
        let names: Vec<&str> = names.split('<').collect();
        let own_name = own.file_name().unwrap().to_str().unwrap();
        assert!(
            names[0].eq_ignore_ascii_case(own_name),
            "The first name is not this program's"
        );
        assert!(names.len() <= 12);
        assert!(names.iter().all(|name| !name.contains(['\\', '/'])));
    }

    #[test]
    fn this_process_has_a_row_and_a_time_and_an_id_no_process_has_is_ended() {
        let own = std::process::id();
        assert_eq!(snapshot().iter().filter(|p| p.id == own).count(), 1);
        assert!(matches!(created(own), Created::At(at) if at > 0));
        // Process IDs are multiples of 4, and Windows gives none this high.
        assert_eq!(created(u32::MAX - 3), Created::Ended);
    }

    #[test]
    fn an_image_name_ends_at_its_nul_and_is_read_lossily() {
        assert_eq!(image_name(&[0x61, 0x62, 0, 0x63]), "ab");
        assert_eq!(image_name(&[0x61, 0x62]), "ab");
        assert_eq!(image_name(&[0xD800, 0x61, 0]), "\u{FFFD}a");
        assert_eq!(image_name(&[0]), "");
    }
}
