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
//! - **Echo is turned off only on a console stdin, and restored on every path**, a panic's
//!   included ([`with_stdin_echo_off`]).
//! - **A plaintext buffer the system allocated is zeroed and freed before a function returns**, and
//!   the copy handed back zeroes itself when dropped.

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::FromRawHandle;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{GENERIC_WRITE, INVALID_HANDLE_VALUE, LocalFree};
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
    CONSOLE_MODE, ENABLE_ECHO_INPUT, GetConsoleMode, GetStdHandle, STD_INPUT_HANDLE, SetConsoleMode,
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
                LocalFree(self.0);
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
/// link. It only reads.
pub fn owner_only(path: &Path) -> bool {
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
/// is the user's (never `CRYPTPROTECT_LOCAL_MACHINE`). `None` when the call fails.
pub fn protect(plain: &[u8], entropy: &[u8]) -> Option<Vec<u8>> {
    let input = blob_of(plain)?;
    let extra = blob_of(entropy)?;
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
    if output.pbData.is_null() {
        return None;
    }
    let blob = if ok != 0 {
        // SAFETY: on success `pbData` points at `cbData` bytes the system allocated.
        Some(unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec())
    } else {
        None
    };
    // SAFETY: allocated by the call above, freed with `LocalFree` as documented, once.
    unsafe { LocalFree(output.pbData.cast()) };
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
    unsafe { LocalFree(output.pbData.cast()) };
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

/// The console's input mode as it was, put back when this drops.
struct EchoRestore {
    handle: windows_sys::Win32::Foundation::HANDLE,
    mode: CONSOLE_MODE,
}

impl Drop for EchoRestore {
    fn drop(&mut self) {
        // SAFETY: `handle` is the process's stdin console handle, read when the mode was saved;
        // a failure to restore is ignored, as nothing else can be done.
        unsafe {
            SetConsoleMode(self.handle, self.mode);
        }
    }
}

/// Runs `f` with echo off on the process's stdin when it is a console, and puts the console's
/// mode back afterwards on every path, a panic's included; when stdin is not a console (a pipe or
/// a file), `f` runs as it is.
pub fn with_stdin_echo_off<T>(f: impl FnOnce() -> T) -> T {
    // SAFETY: GetStdHandle takes a constant and returns a handle or INVALID_HANDLE_VALUE/NULL.
    let handle = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
    let mut mode: CONSOLE_MODE = 0;
    // SAFETY: `mode` is a valid local; the call fails for a handle that is not a console.
    let console = !handle.is_null()
        && handle != INVALID_HANDLE_VALUE
        && unsafe { GetConsoleMode(handle, &mut mode) } != 0;
    if !console {
        return f();
    }
    let _restore = EchoRestore { handle, mode };
    // SAFETY: `handle` is a console input handle, as GetConsoleMode just showed.
    unsafe {
        SetConsoleMode(handle, mode & !ENABLE_ECHO_INPUT);
    }
    f()
}
