//! The GitHub token's Windows calls (docs/state.md, A project's GitHub token; D181 G4): DPAPI's
//! encryption and decryption for the user, and the owner-only create of the github folder and of
//! the token file's temporary file. With `windows.rs`, the only module of the crate that holds
//! `unsafe`.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The owner-only check is D17's one check**, `agentspace_credential::owner_only`, never a copy
//!   (agentspace-ca's access.rs: the checks MUST agree). A link is refused before it is checked, so
//!   none is followed.
//! - **Rules are set only in a create call**, by the security descriptor given to it, so a folder
//!   or a file never exists with rules it inherited; nothing here changes an existing one's rules.
//! - **The console's mode is only read and set here.** When it is set, and what a failure means, is
//!   [`crate::echo`]'s.
//! - **A plaintext buffer the system allocated is zeroed and freed before a function returns**, and
//!   the copy handed back zeroes itself when dropped.

#![expect(
    unsafe_code,
    reason = "DPAPI, a create that sets the rules and a console's mode are Windows' own calls"
)]
#![warn(unused_results)]

use std::ffi::c_void;
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::FromRawHandle;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows_sys::Win32::Storage::FileSystem::{
    CREATE_NEW, CreateDirectoryW, CreateFileW, DELETE, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE,
};
use windows_sys::Win32::System::Console::{
    CONSOLE_MODE, GetConsoleMode, GetStdHandle, STD_INPUT_HANDLE, SetConsoleMode,
};
use zeroize::{Zeroize, Zeroizing};

/// `FILE_ATTRIBUTE_REPARSE_POINT`: a symbolic link, a junction or another reparse point.
const ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

/// A block that Windows allocated with `LocalAlloc`, freed when this drops.
struct LocalMem(*mut c_void);

impl Drop for LocalMem {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the pointer came from an API documented to return LocalAlloc memory, and it
            // is freed once, here.
            unsafe {
                // A descriptor that could not be freed is a few bytes until the program ends.
                let _ = LocalFree(self.0);
            }
        }
    }
}

fn wide_path(path: &Path) -> Vec<u16> {
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn wide_str(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Whether a folder or a file is owner-only by D17's rules (state.md, Access rules), and not a
/// link. It only reads. A file that was being replaced as it was asked about is asked about once more,
/// when it is there again.
pub fn owner_only(path: &Path) -> bool {
    owner_only_now(path) || (crate::is_there(path).is_ok_and(|there| there) && owner_only_now(path))
}

fn owner_only_now(path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_attributes() & ATTRIBUTE_REPARSE_POINT == 0 => {
            agentspace_credential::owner_only(path)
        }
        _ => false,
    }
}

/// `data` as a blob the calls read. `None` past 4 GiB.
fn blob_of(data: &[u8]) -> Option<CRYPT_INTEGER_BLOB> {
    Some(CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(data.len()).ok()?,
        pbData: data.as_ptr().cast_mut(),
    })
}

/// Encrypts `plain` for the Windows user the program runs as: `CryptProtectData` with no
/// description, `entropy`, no prompt structure and `CRYPTPROTECT_UI_FORBIDDEN` alone, so the blob
/// is the user's (never `CRYPTPROTECT_LOCAL_MACHINE`). A call that fails gives the system's error.
pub fn protect(plain: &[u8], entropy: &[u8]) -> io::Result<Vec<u8>> {
    let too_long = || io::Error::other("more than 4 GiB");
    let input = blob_of(plain).ok_or_else(too_long)?;
    let extra = blob_of(entropy).ok_or_else(too_long)?;
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // SAFETY: `input` and `extra` point at slices that outlive the call and are only read;
    // `output` is a valid blob for the call to fill; the other arguments are NULLs.
    let ok = unsafe {
        CryptProtectData(
            &input,
            null(),
            &extra,
            null(),
            null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    // Read before any other call, which could change it.
    let failure = io::Error::last_os_error();
    if output.pbData.is_null() {
        return Err(if ok == 0 {
            failure
        } else {
            io::Error::other("no bytes were given back")
        });
    }
    let blob = if ok != 0 {
        // SAFETY: on success `pbData` points at `cbData` bytes the system allocated.
        Ok(unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec())
    } else {
        Err(failure)
    };
    // SAFETY: allocated by the call above, freed with `LocalFree` as documented, once.
    // A failure is left: the block holds only the encrypted bytes.
    let _ = unsafe { LocalFree(output.pbData.cast()) };
    blob
}

/// Decrypts a DPAPI blob for the Windows user the program runs as: `CryptUnprotectData` with no
/// description wanted, `entropy`, no prompt structure and `CRYPTPROTECT_UI_FORBIDDEN`. `None` when
/// the call fails: another user's or another computer's blob, other entropy, or a corrupted one.
pub fn unprotect(blob: &[u8], entropy: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    let input = blob_of(blob)?;
    let extra = blob_of(entropy)?;
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // SAFETY: as in `protect`.
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            null_mut(),
            &extra,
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
        // SAFETY: on success `pbData` points at `cbData` bytes the system allocated for us.
        let bytes =
            unsafe { std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize) };
        let copy = Zeroizing::new(bytes.to_vec());
        bytes.zeroize();
        Some(copy)
    } else {
        None
    };
    // SAFETY: allocated by the call above, freed with `LocalFree` as documented, once.
    // A failure is left: the block is zeroed already.
    let _ = unsafe { LocalFree(output.pbData.cast()) };
    plain
}

/// A security descriptor from SDDL naming the user as owner and sole allowed, with `inherit`
/// (`OICI` for a folder, empty for a file) as its one entry's inheritance flags.
fn owner_only_descriptor(inherit: &str) -> io::Result<LocalMem> {
    let user = agentspace_credential::user_sid()
        .ok_or_else(|| io::Error::other("the user's SID could not be read"))?;
    let sddl = wide_str(&format!("O:{user}D:P(A;{inherit};FA;;;{user})"));
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: `sddl` is NUL-ended, and `descriptor` receives a LocalAlloc'd descriptor.
    let ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        )
    };
    if ok == 0 || descriptor.is_null() {
        return Err(io::Error::last_os_error());
    }
    Ok(LocalMem(descriptor))
}

/// Makes the github folder owner-only from its creation: `CreateDirectoryW` with the descriptor
/// `O:<user>D:P(A;OICI;FA;;;<user>)`. An existing folder fails with `ErrorKind::AlreadyExists`
/// and is not changed.
pub fn create_owner_only_dir(path: &Path) -> io::Result<()> {
    let descriptor = owner_only_descriptor("OICI")?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "SECURITY_ATTRIBUTES is 24 bytes"
    )]
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    let name = wide_path(path);
    // SAFETY: `name` is NUL-ended, and `attributes` and its descriptor outlive the call.
    if unsafe { CreateDirectoryW(name.as_ptr(), &attributes) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Makes a new file owner-only from its creation, for the token file's temporary file:
/// `CreateFileW` with `CREATE_NEW` and the descriptor `O:<user>D:P(A;;FA;;;<user>)`, opened for
/// writing with DELETE access, so its own handle can rename it (agentspace-state's replace), and
/// sharing read, write and delete, as `sys::create_temp_file` does. A name that is taken fails
/// with `ErrorKind::AlreadyExists`.
pub fn create_owner_only_file(path: &Path) -> io::Result<File> {
    let descriptor = owner_only_descriptor("")?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "SECURITY_ATTRIBUTES is 24 bytes"
    )]
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    let name = wide_path(path);
    // SAFETY: `name` is NUL-ended, and `attributes` and its descriptor outlive the call.
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_WRITE | DELETE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            &attributes,
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `handle` is a valid, open file handle that nothing else owns.
    Ok(unsafe { File::from_raw_handle(handle) })
}

/// The process's stdin, whatever it is; null or `INVALID_HANDLE_VALUE` when there is none.
fn stdin_handle() -> HANDLE {
    // SAFETY: GetStdHandle takes a constant and returns a handle or INVALID_HANDLE_VALUE/NULL.
    unsafe { GetStdHandle(STD_INPUT_HANDLE) }
}

/// The input mode of the console that stdin is, or `None` when it is none.
pub fn stdin_console_mode() -> Option<CONSOLE_MODE> {
    let mut mode: CONSOLE_MODE = 0;
    // SAFETY: `mode` is a valid local; the call fails for a handle that is not a console's.
    (unsafe { GetConsoleMode(stdin_handle(), &mut mode) } != 0).then_some(mode)
}

/// Sets the input mode of the console that stdin is, and gives whether Windows did it.
pub fn set_stdin_console_mode(mode: CONSOLE_MODE) -> bool {
    // SAFETY: the call takes no pointer, and fails for a handle that is not a console's.
    unsafe { SetConsoleMode(stdin_handle(), mode) != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EchoStays, SystemConsole, with_stdin_echo_off};
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use windows_sys::Win32::Foundation::GENERIC_READ;
    use windows_sys::Win32::Storage::FileSystem::OPEN_EXISTING;
    use windows_sys::Win32::System::Console::{ENABLE_ECHO_INPUT, SetStdHandle};

    /// Set for this test program run again, with a console of its own.
    const AGAIN: &str = "AGENTSPACE_TEST_ECHO_CONSOLE";
    /// `CREATE_NO_WINDOW`: a console of its own that nobody sees, so the test needs none and changes
    /// nobody's.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    /// Makes this process's console its stdin, by a handle with `access`.
    fn console_is_stdin(access: u32) {
        let name: Vec<u16> = "CONIN$\0".encode_utf16().collect();
        // SAFETY: `name` ends with a zero and outlives the call, and the other pointers MAY be null.
        // The handle stays open for the rest of the process, which ends with this test.
        let done = unsafe {
            let handle = CreateFileW(
                name.as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                0,
                null_mut(),
            );
            handle != INVALID_HANDLE_VALUE && SetStdHandle(STD_INPUT_HANDLE, handle) != 0
        };
        assert!(
            done,
            "The console did not open: {}",
            io::Error::last_os_error()
        );
    }

    /// Runs `script` in PowerShell 7 with `$in`, the bytes of `given`, and gives the bytes whose hex
    /// digits it prints. Only made-up bytes are given to it.
    fn in_powershell(script: &str, given: &[u8]) -> Vec<u8> {
        let root = std::env::var_os("ProgramFiles").expect("ProgramFiles");
        let hex: String = given.iter().map(|b| format!("{b:02x}")).collect();
        let script = format!(
            "$ErrorActionPreference = 'Stop'; Add-Type -AssemblyName System.Security.Cryptography.ProtectedData; \
             $in = [byte[]]('{hex}' -split '(..)' -ne '' | ForEach-Object {{ [Convert]::ToByte($_, 16) }}); \
             $user = [Security.Cryptography.DataProtectionScope]::CurrentUser; \
             $out = {script}; -join ($out | ForEach-Object {{ $_.ToString('x2') }})"
        );
        let ran = Command::new(Path::new(&root).join(r"PowerShell\7\pwsh.exe"))
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .unwrap();
        assert!(
            ran.status.success(),
            "{}",
            String::from_utf8_lossy(&ran.stderr)
        );
        let said = String::from_utf8(ran.stdout).unwrap();
        let said = said.trim().as_bytes();
        said.chunks(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }

    /// A blob outlives the version that made it (#0673): what this program protects, another program of the
    /// same user opens, and the other way round. PowerShell stands for every version of ours.
    #[test]
    fn a_blob_opens_in_another_program_and_another_programs_opens_here() {
        let (plain, entropy) = (b"made up, and no secret".as_slice(), b"words".as_slice());
        let ours = protect(plain, entropy).expect("It is protected");
        let opened = in_powershell(
            "[Security.Cryptography.ProtectedData]::Unprotect($in, [Text.Encoding]::ASCII.GetBytes('words'), $user)",
            &ours,
        );
        assert_eq!(opened, plain);
        let theirs = in_powershell(
            "[Security.Cryptography.ProtectedData]::Protect($in, [Text.Encoding]::ASCII.GetBytes('words'), $user)",
            plain,
        );
        assert_eq!(
            unprotect(&theirs, entropy).expect("It opens").as_slice(),
            plain
        );
        assert!(unprotect(&theirs, b"other words").is_none());
    }

    #[test]
    fn a_real_console_hides_what_is_typed_and_then_is_as_it_was() {
        if std::env::var_os(AGAIN).is_none() {
            let name =
                "github_windows::tests::a_real_console_hides_what_is_typed_and_then_is_as_it_was";
            let again = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", name, "--nocapture"])
                .env(AGAIN, "1")
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&again.stdout);
            assert!(
                again.status.success() && said.contains("1 passed"),
                "{said}{}",
                String::from_utf8_lossy(&again.stderr)
            );
            return;
        }
        console_is_stdin(GENERIC_READ | GENERIC_WRITE);
        let before = stdin_console_mode().expect("The console has a mode");
        assert_ne!(before & ENABLE_ECHO_INPUT, 0, "A new console shows it");
        let hidden = with_stdin_echo_off(&SystemConsole, stdin_console_mode).unwrap();
        assert_eq!(hidden.read, Some(before & !ENABLE_ECHO_INPUT));
        assert!(hidden.put_back);
        assert_eq!(stdin_console_mode(), Some(before));

        // Windows sets no mode by a handle that only reads, and that is a console's all the same.
        console_is_stdin(GENERIC_READ);
        assert_eq!(stdin_console_mode(), Some(before));
        let shown = with_stdin_echo_off(&SystemConsole, || panic!("It was read"));
        assert_eq!(shown.err(), Some(EchoStays));
    }
}
