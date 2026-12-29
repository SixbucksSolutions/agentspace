//! The push's Windows calls, and the only module of this crate with `unsafe` (operator.md, The Bot
//! credential; What the laptop sends, steps 4 and 5).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - [`unprotect`] is `CryptUnprotectData`, with the arguments The Bot credential's table gives.
//! - [`wait_for_exit`] waits on the ssh's process handle until a deadline.
//! - [`terminate_tree`] stops the ssh and every process descended from it through the Windows
//!   API, the ssh last, and no other process: it starts neither `taskkill` nor anything else
//!   (operator.md, Programs it starts, the `icacls.exe`, `taskkill.exe` row). It says whether all
//!   of them ended (#0672).
//! - [`StderrPipe`] is the ssh's stderr pipe as the caller-mode relay reads it: `PeekNamedPipe`
//!   says how much it holds, so the relay never blocks on it (operator.md, What the laptop sends,
//!   step 2).

#![warn(unused_results)]

use std::collections::HashMap;
use std::io::Read;
use std::os::windows::io::AsRawHandle;
use std::process::{Child, ChildStderr};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SystemProcessInformation,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_INVALID_PARAMETER, FILETIME, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
    LocalFree, STATUS_INFO_LENGTH_MISMATCH, STATUS_SUCCESS, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Pipes::PeekNamedPipe;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
};
use windows_sys::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION;
use zeroize::{Zeroize, Zeroizing};

/// Decrypts a DPAPI blob for the Windows user the program runs as: `CryptUnprotectData` on `blob`
/// with no description wanted, no entropy, no reserved argument, no prompt structure and
/// `CRYPTPROTECT_UI_FORBIDDEN`, so it never shows a prompt. `None` when the call fails: a blob
/// written by another user or on another computer, a corrupted one, or a profile whose DPAPI keys
/// are not available.
///
/// The plaintext is copied into a buffer that zeroes itself when dropped, and the buffer the
/// system allocated is zeroed and then freed with `LocalFree` before this returns.
pub fn unprotect(blob: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    let len = u32::try_from(blob.len()).ok()?;
    let input = CRYPT_INTEGER_BLOB {
        cbData: len,
        pbData: blob.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // SAFETY: `input` points at `blob`, which outlives the call and is only read. `output` is a
    // valid blob for the call to fill; the optional arguments are the NULLs the spec gives.
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            null_mut(),
            null(),
            null(),
            null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if output.pbData.is_null() {
        return None;
    }
    let plain = if ok != 0 {
        // SAFETY: on success `pbData` points at `cbData` bytes that the system allocated for us.
        let bytes =
            unsafe { std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize) };
        let copy = Zeroizing::new(bytes.to_vec());
        bytes.zeroize();
        Some(copy)
    } else {
        None
    };
    // SAFETY: the buffer was allocated by the call above, which the spec says is freed with
    // `LocalFree`, and nothing refers to it any more. A buffer that is not freed is zeroed already.
    let _ = unsafe { LocalFree(output.pbData.cast()) };
    plain
}

/// The ssh's stderr pipe, for the caller-mode relay.
pub struct StderrPipe(ChildStderr);

/// The relay's reader of the ssh's stderr. Always `Some` here.
pub fn stderr_pipe(pipe: ChildStderr) -> Option<StderrPipe> {
    Some(StderrPipe(pipe))
}

impl crate::relay::Source for StderrPipe {
    /// What `PeekNamedPipe` says the pipe holds. A pipe whose every writer has closed it and that
    /// holds nothing makes the call fail (`ERROR_BROKEN_PIPE`), which is its end; any other failure
    /// is taken as the end too.
    fn available(&mut self) -> Option<usize> {
        let handle = self.0.as_raw_handle() as HANDLE;
        let mut total: u32 = 0;
        // SAFETY: `handle` is the pipe's read end, which `self.0` keeps open. No buffer is passed,
        // so nothing is copied; `total` is a local the call fills.
        let ok =
            unsafe { PeekNamedPipe(handle, null_mut(), 0, null_mut(), &mut total, null_mut()) };
        (ok != 0).then_some(total as usize)
    }

    /// A read of no more than the pipe holds, which returns at once.
    fn read(&mut self, buf: &mut [u8]) -> usize {
        self.0.read(buf).unwrap_or(0)
    }
}

/// Waits until the process has exited or `deadline` passes. `true` when it has exited.
///
/// It waits on the process's handle, so it returns the moment the process ends. If the wait itself
/// fails it polls instead.
pub fn wait_for_exit(child: &mut Child, deadline: Instant) -> bool {
    let handle = child.as_raw_handle() as HANDLE;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let millis =
            u32::try_from(remaining.as_millis()).map_or(u32::MAX - 1, |m| m.min(u32::MAX - 1));
        // SAFETY: `handle` is the child's own process handle, which `child` keeps open.
        let state = unsafe { WaitForSingleObject(handle, millis) };
        if state == WAIT_OBJECT_0 {
            return true;
        }
        if state == WAIT_TIMEOUT {
            if Instant::now() >= deadline {
                return false;
            }
            continue;
        }
        // The wait failed: poll.
        loop {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// A process this module has opened, closed when dropped. Holding the handle keeps the process's
/// ID from being given to another process while the tree is being stopped.
struct Held {
    created: u64,
    handle: HANDLE,
}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by `OpenProcess` and is closed once, here. One that cannot be
        // closed goes with this process.
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

/// A `FILETIME` as one number of 100-nanosecond ticks.
fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

/// When the process was created, or `None` when it cannot be read.
fn created_at(handle: HANDLE) -> Option<u64> {
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: `handle` is an open process handle and the four times are valid for the call to fill.
    let ok = unsafe { GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) };
    (ok != 0).then(|| ticks(created))
}

/// Whether the process, which may not be ended, may be a child of the one that has its parent's ID now
/// and was created at `created`. It is none when it is older, or has ended meanwhile.
///
/// Windows gives an ID again once its process has gone, and leaves it in the children of the old one. A
/// child of that kind can be a system process that this user may not even ask for its start (#0672).
fn may_be_child(pid: u32, created: u64) -> bool {
    // SAFETY: a plain call that returns a handle, or NULL.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if !handle.is_null() {
        let held = Held { created: 0, handle };
        if let Some(at) = created_at(held.handle) {
            return at >= created;
        }
    }
    match listed_starts() {
        Some(starts) => starts.get(&pid).is_some_and(|&at| at >= created),
        None => true,
    }
}

/// When each process was created, by its ID, as Windows' own list says it, which needs no right to the
/// processes. A process with no thread has ended, and is left out.
///
/// The start stands where Windows' header says no more than `Reserved1`. So the list counts only when
/// it gives this process the start that `GetProcessTimes` gives. `None` otherwise, or with no list.
fn listed_starts() -> Option<HashMap<u32, u64>> {
    // Of 8 bytes each, since the entries hold pointers.
    let mut list = vec![0u64; 1 << 16];
    loop {
        let size = u32::try_from(size_of_val(list.as_slice())).ok()?;
        let mut needed = 0;
        // SAFETY: the buffer is ours, and its size is given.
        let status = unsafe {
            NtQuerySystemInformation(
                SystemProcessInformation,
                list.as_mut_ptr().cast(),
                size,
                &mut needed,
            )
        };
        if status == STATUS_SUCCESS {
            break;
        }
        if status != STATUS_INFO_LENGTH_MISMATCH || list.len() >= 1 << 23 {
            return None;
        }
        list.resize(list.len() * 2, 0);
    }
    let room = size_of_val(list.as_slice()).checked_sub(size_of::<SYSTEM_PROCESS_INFORMATION>())?;
    let mut starts = HashMap::new();
    let mut at = 0;
    while at <= room {
        // SAFETY: an entry begins at `at`, and there is room for a whole one.
        let entry = unsafe {
            list.as_ptr()
                .byte_add(at)
                .cast::<SYSTEM_PROCESS_INFORMATION>()
                .read_unaligned()
        };
        if entry.NumberOfThreads > 0 {
            let pid = u32::try_from(entry.UniqueProcessId.addr()).ok()?;
            let start = entry.Reserved1.get(24..32)?.try_into().ok()?;
            // No ID is there twice.
            let _ = starts.insert(pid, u64::from_ne_bytes(start));
        }
        if entry.NextEntryOffset == 0 {
            break;
        }
        at += usize::try_from(entry.NextEntryOffset).ok()?;
    }
    // SAFETY: a plain call. The handle that it gives needs no closing.
    let own = created_at(unsafe { GetCurrentProcess() })?;
    (starts.get(&std::process::id()) == Some(&own)).then_some(starts)
}

/// Every process's ID and its parent's ID, as one snapshot of the system gives them.
fn snapshot() -> Option<Vec<(u32, u32)>> {
    // SAFETY: a plain call that returns a snapshot handle, or `INVALID_HANDLE_VALUE`.
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE || snap.is_null() {
        return None;
    }
    let mut entry = PROCESSENTRY32W {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "Windows defines the struct, and it is less than 600 bytes"
        )]
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = Vec::new();
    // SAFETY: `snap` is a valid snapshot and `entry` is a valid entry with its size set.
    let mut more = unsafe { Process32FirstW(snap, &mut entry) };
    while more != 0 {
        found.push((entry.th32ProcessID, entry.th32ParentProcessID));
        // SAFETY: as above.
        more = unsafe { Process32NextW(snap, &mut entry) };
    }
    // SAFETY: `snap` was opened above and is closed once, here. The processes are read by then.
    let _ = unsafe { CloseHandle(snap) };
    Some(found)
}

/// The ssh and the processes found to descend from it so far.
struct Tree {
    /// The creation time of each process in the tree, the ssh included, by process ID.
    known: HashMap<u32, u64>,
    /// The processes below the ssh, opened for termination, in the order they were found: a
    /// parent always comes before its children.
    held: Vec<Held>,
    /// Those that Windows refused to end, by their handles, which `held` and the ssh keep open.
    refused: Vec<HANDLE>,
    /// Whether the last sweep could not see every process, or could not open one of the tree.
    unseen: bool,
}

impl Tree {
    /// Finds the processes that are descendants of one already in the tree and not yet in it, adds
    /// them, and returns their positions in `held`, parents first.
    ///
    /// A process is a descendant when its parent's ID is that of a process in the tree and it was
    /// created no earlier than that parent. The second condition keeps a process that merely
    /// carries a parent ID that was later given to another process, as a former child of a
    /// long-gone process would, from being taken for a descendant: no process is stopped but the
    /// ssh's own.
    fn sweep(&mut self) -> Vec<usize> {
        self.unseen = false;
        let Some(processes) = snapshot() else {
            self.unseen = true;
            return Vec::new();
        };
        let mut found = Vec::new();
        loop {
            let mut grew = false;
            for &(pid, parent) in &processes {
                if self.known.contains_key(&pid) {
                    continue;
                }
                let Some(&parent_created) = self.known.get(&parent) else {
                    continue;
                };
                // SAFETY: a plain call that returns a handle, or NULL.
                let handle = unsafe {
                    OpenProcess(
                        PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                        0,
                        pid,
                    )
                };
                if handle.is_null() {
                    // A process that has ended since the snapshot is an ID that names none.
                    // SAFETY: reads this thread's last error.
                    let there = unsafe { GetLastError() } != ERROR_INVALID_PARAMETER;
                    self.unseen |= there && may_be_child(pid, parent_created);
                    continue;
                }
                let held = Held {
                    created: created_at(handle).unwrap_or(0),
                    handle,
                };
                if held.created == 0 || held.created < parent_created {
                    self.unseen |= held.created == 0;
                    continue;
                }
                // It was not known before, as the first lines of this loop ask.
                let _ = self.known.insert(pid, held.created);
                self.held.push(held);
                found.push(self.held.len() - 1);
                grew = true;
            }
            if !grew {
                return found;
            }
        }
    }

    /// Terminates the processes at `positions`, the last found first, so a child goes before its
    /// parent and a parent cannot start another.
    fn terminate(&mut self, positions: &[usize]) {
        for &i in positions.iter().rev() {
            self.terminate_one(self.held[i].handle);
        }
    }

    fn terminate_one(&mut self, handle: HANDLE) {
        // SAFETY: `handle` is an open process handle with the right to terminate it.
        if unsafe { TerminateProcess(handle, 1) } == 0 {
            self.refused.push(handle);
        }
    }

    /// Whether everything that was found has ended or is ending. Windows refuses to end a process
    /// that has ended or is ending already too, so each that it refused is waited for, all of them
    /// together for no longer than [`ENDING`].
    fn ended(&self) -> bool {
        let deadline = Instant::now() + ENDING;
        !self.unseen
            && self.refused.iter().all(|&handle| {
                let left = deadline.saturating_duration_since(Instant::now());
                let millis = u32::try_from(left.as_millis()).unwrap_or(0);
                // SAFETY: the handle is open, and has the right to be waited for.
                unsafe { WaitForSingleObject(handle, millis) == WAIT_OBJECT_0 }
            })
    }
}

/// How long the processes that Windows refused to end are waited for. A tree often has one that is
/// ending already, which takes a moment, and longer on a busy machine.
const ENDING: Duration = Duration::from_secs(3);

/// Stops the ssh and every process whose chain of parent processes leads to it, forcibly and
/// without asking any of them to exit, through the Windows API, and no other process. Each is
/// terminated at once, a child before its parent, and the ssh itself last. It reads nothing and
/// records nothing.
///
/// `false` when one of them may still run: Windows refused to end it, or would not say which
/// processes there are.
///
/// The tree is found from the ssh's process ID, afresh, each time round: a process the ssh's tree
/// starts while it is being stopped is found by the next sweep, and the last sweeps run after the
/// ssh has been terminated, with its handle still open so that its ID is still its own.
#[must_use = "`false` is a process that may still run, which has to be told or waited for"]
pub fn terminate_tree(child: &mut Child) -> bool {
    let root = child.as_raw_handle() as HANDLE;
    let mut tree = Tree {
        known: HashMap::new(),
        held: Vec::new(),
        refused: Vec::new(),
        unseen: false,
    };
    let Some(root_created) = created_at(root) else {
        // Not even its times can be read: stop the ssh alone.
        tree.terminate_one(root);
        return false;
    };
    // It is the first, so none was there.
    let _ = tree.known.insert(child.id(), root_created);
    for _ in 0..16 {
        let found = tree.sweep();
        if found.is_empty() {
            break;
        }
        tree.terminate(&found);
    }
    tree.terminate_one(root);
    for _ in 0..4 {
        let found = tree.sweep();
        if found.is_empty() {
            break;
        }
        tree.terminate(&found);
    }
    tree.ended()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use windows_sys::Win32::Security::{
        ACL, ACL_REVISION, DACL_SECURITY_INFORMATION, InitializeAcl, InitializeSecurityDescriptor,
        PSECURITY_DESCRIPTOR, SECURITY_DESCRIPTOR, SetKernelObjectSecurity,
        SetSecurityDescriptorDacl,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, DETACHED_PROCESS, QueryFullProcessImageNameW,
    };

    /// `WRITE_DAC`.
    const WRITE_DAC: u32 = 0x0004_0000;

    /// Set in the process that [`family`] starts.
    const PARENT: &str = "AGENTSPACE_PUSH_TEST_PARENT";

    /// This test program again, running [`a_parent_of_a_ping`] alone: it starts a `ping.exe` and waits for it.
    /// Its standard output is the ping's too, for [`ping_of`].
    fn family() -> Child {
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "platform::tests::a_parent_of_a_ping"])
            .args(["--nocapture"])
            .env(PARENT, "1")
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    /// Does nothing but in [`family`]'s process. The ping has no console: the parent's ends with the
    /// tree, and Windows then ends every process that is attached to it.
    #[test]
    fn a_parent_of_a_ping() {
        if std::env::var_os(PARENT).is_none() {
            return;
        }
        let _ = Command::new(system32("ping.exe"))
            .args(["-n", "60", "127.0.0.1"])
            .creation_flags(DETACHED_PROCESS)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
    }

    /// The ping that `parent` starts, opened with `access` besides what tells it from any other process
    /// with that parent's ID: its program, and a start no earlier than its parent's. It has answered once
    /// by then: Windows ends a program whose parent is ended while it still starts (0xC000010A).
    fn ping_of(parent: &mut Child, access: u32) -> Held {
        let said = BufReader::new(parent.stdout.as_mut().expect("Its output"));
        let answered = said
            .lines()
            .any(|line| line.is_ok_and(|line| line.contains("127.0.0.1") && line.contains('=')));
        assert!(answered, "The ping ended with no answer");
        let born = created_at(parent.as_raw_handle() as HANDLE).expect("The parent's start");
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            for (pid, up) in snapshot().unwrap_or_default() {
                if up != parent.id() {
                    continue;
                }
                let access = access | PROCESS_QUERY_LIMITED_INFORMATION;
                // SAFETY: a plain call that returns a handle, or NULL.
                let handle = unsafe { OpenProcess(access, 0, pid) };
                if handle.is_null() {
                    continue;
                }
                let created = created_at(handle).unwrap_or(0);
                let held = Held { created, handle };
                if held.created >= born && program_of(&held).ends_with("\\ping.exe") {
                    return held;
                }
            }
            assert!(Instant::now() < until, "The ping did not start");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The path of the process's program, in lowercase.
    fn program_of(process: &Held) -> String {
        let mut path = [0u16; 1024];
        let mut length = 1024;
        // SAFETY: the buffer is ours, and its length is given.
        let ok = unsafe {
            QueryFullProcessImageNameW(process.handle, 0, path.as_mut_ptr(), &mut length)
        };
        assert_ne!(ok, 0);
        String::from_utf16_lossy(&path[..length as usize]).to_lowercase()
    }

    fn system32(program: &str) -> std::path::PathBuf {
        let root = std::env::var_os("SystemRoot").expect("SystemRoot");
        std::path::Path::new(&root).join("System32").join(program)
    }

    /// Leaves nobody a right on the process: an access list with no entry.
    fn shut(process: &Held) {
        let mut list = [0u32; 16];
        let mut descriptor = SECURITY_DESCRIPTOR::default();
        let descriptor: PSECURITY_DESCRIPTOR = (&raw mut descriptor).cast();
        let acl = list.as_mut_ptr().cast::<ACL>();
        // SAFETY: the list and the descriptor are ours, large enough, and outlive the calls.
        let done = unsafe {
            InitializeAcl(acl, 64, ACL_REVISION) != 0
                && InitializeSecurityDescriptor(descriptor, 1) != 0
                && SetSecurityDescriptorDacl(descriptor, 1, acl, 0) != 0
                && SetKernelObjectSecurity(process.handle, DACL_SECURITY_INFORMATION, descriptor)
                    != 0
        };
        assert!(done, "{}", std::io::Error::last_os_error());
    }

    fn has_ended(process: &Held, within_ms: u32) -> bool {
        // SAFETY: the handle is ours and open.
        unsafe { WaitForSingleObject(process.handle, within_ms) == WAIT_OBJECT_0 }
    }

    #[test]
    fn a_tree_that_ends_whole_is_said_to_have_ended() {
        let mut parent = family();
        let ping = ping_of(&mut parent, PROCESS_SYNCHRONIZE);
        assert!(terminate_tree(&mut parent));
        assert!(has_ended(&ping, 5000));
    }

    #[test]
    fn a_process_that_windows_refuses_to_end_is_not_said_to_have_ended() {
        let mut parent = family();
        // Opened before nobody may, so that the test can end it.
        let access = PROCESS_SYNCHRONIZE | PROCESS_TERMINATE | WRITE_DAC;
        let ping = ping_of(&mut parent, access);
        shut(&ping);
        let all = terminate_tree(&mut parent);
        let runs = !has_ended(&ping, 0);
        // SAFETY: the handle is ours, with the right to end it.
        let _ = unsafe { TerminateProcess(ping.handle, 1) };
        assert!(runs, "The ping had ended, so nothing was shown");
        assert!(!all);
    }

    /// A process that nobody may open, under a parent's ID: a child when it began after that parent, and
    /// none when Windows has given the ID to a younger process since, as it does on a busy machine.
    #[test]
    fn a_shut_process_that_is_older_than_the_one_with_its_parents_id_is_no_child() {
        let mut parent = family();
        let access = PROCESS_SYNCHRONIZE | PROCESS_TERMINATE | WRITE_DAC;
        let ping = ping_of(&mut parent, access);
        shut(&ping);
        let seen = |born: u64| {
            let mut tree = Tree {
                known: HashMap::from([(parent.id(), born)]),
                held: Vec::new(),
                refused: Vec::new(),
                unseen: false,
            };
            (tree.sweep().len(), tree.unseen)
        };
        let as_it_is = seen(ping.created);
        let given_again = seen(ping.created + 1);
        // SAFETY: the handle is ours, with the right to end it.
        let _ = unsafe { TerminateProcess(ping.handle, 1) };
        let _ = parent.kill();
        let _ = parent.wait();
        assert_eq!(as_it_is, (0, true), "A child that may still run");
        assert_eq!(given_again, (0, false), "Another's child");
    }

    #[test]
    fn windows_list_gives_every_process_its_start() {
        let mut child = family();
        let ping = ping_of(&mut child, PROCESS_SYNCHRONIZE | PROCESS_TERMINATE);
        let born = created_at(child.as_raw_handle() as HANDLE).expect("Its start");
        let starts = listed_starts().expect("Windows' list");
        // SAFETY: the handle is ours, with the right to end it.
        let _ = unsafe { TerminateProcess(ping.handle, 1) };
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(starts.get(&child.id()), Some(&born));
        assert!(starts.values().any(|&at| at == ping.created));
        // Each that this user may ask says the same itself, or has its ID since.
        for (pid, _) in snapshot().expect("A snapshot").iter().filter(|p| p.0 != 0) {
            // SAFETY: a plain call that returns a handle, or NULL.
            let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, *pid) };
            if handle.is_null() {
                continue;
            }
            let held = Held { created: 0, handle };
            if let (Some(real), Some(&listed)) = (created_at(held.handle), starts.get(pid)) {
                assert!(real == listed || real > born, "Process {pid}");
            }
        }
    }

    #[test]
    fn a_process_refused_because_it_has_ended_is_no_problem() {
        let mut child = Command::new(system32("cmd.exe"))
            .args(["/d", "/c", "exit"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        let _ = child.wait().unwrap();
        assert!(terminate_tree(&mut child));
    }
}
