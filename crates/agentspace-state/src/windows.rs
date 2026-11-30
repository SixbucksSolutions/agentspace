//! The Windows half: the lease state lock, the read and the atomic replace as state.md asks for
//! them (The lease state lock, Replacing a file). This is the one module of the crate that calls
//! Windows, and so the one that holds `unsafe`.

#![allow(unsafe_code)]

use crate::sys::{OpenFailure, ReplaceFailure};
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_BAD_PATHNAME, ERROR_INVALID_PARAMETER, ERROR_LOCK_VIOLATION,
    ERROR_NOT_SUPPORTED, ERROR_SHARING_VIOLATION, GENERIC_WRITE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_RENAME_INFO, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FileRenameInfoEx,
    FindClose, FindFirstFileW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    SetFileInformationByHandle, WIN32_FIND_DATAW,
};
use windows_sys::Win32::System::WindowsProgramming::{
    FILE_RENAME_FLAG_POSIX_SEMANTICS, FILE_RENAME_FLAG_REPLACE_IF_EXISTS,
};

fn is_held(e: &io::Error) -> bool {
    matches!(
        e.raw_os_error().map(|c| c as u32),
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION)
    )
}

/// Opens `leases.lock` for reading and writing with share mode 0, creating it when missing. The
/// share mode is what makes the lock, and what makes the prototype's lock exclude this one. Only a
/// sharing or lock violation says the file is held by another process.
pub fn open_lock(path: &Path) -> Result<File, OpenFailure> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(path)
        .map_err(|e| {
            if is_held(&e) {
                OpenFailure::Held
            } else {
                OpenFailure::Other
            }
        })
}

/// Opens a file for reading sharing read, write and delete, so that a reader never blocks the
/// rename of the file it reads.
pub fn open_read(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .open(path)
}

/// Makes a new temporary file, failing if it exists, opened for writing with DELETE access, so that
/// its own handle can rename it (`replace`), and sharing read, write and delete.
pub fn create_temp_file(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .access_mode(GENERIC_WRITE | DELETE)
        .open(path)
}

/// What a Windows error code from the POSIX rename says (state.md, Replacing a file).
/// - **A sharing or lock violation** is another process holding the target, or its folder, without
///   sharing delete: `Held`, and the caller tries again.
/// - **Access denied** comes from two causes. A target whose deletion is pending (deleted while
///   another process still has it open) refuses the rename until that process lets go, which is
///   `Held`. A read-only target refuses it for good, which is `Other`. `target_attributes` tells
///   them apart: access denied is `Held` only when the target exists, is a regular file (not a
///   folder or a link) and is not read-only. It is called for access denied alone.
/// - **Anything else** is `Other`, and fails at once.
///
/// Every failure carries `code`.
fn classify_posix(code: u32, target_attributes: impl FnOnce() -> Option<u32>) -> ReplaceFailure {
    match code {
        ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION => ReplaceFailure::Held(code),
        ERROR_ACCESS_DENIED if target_attributes().is_some_and(is_writable_regular_file) => {
            ReplaceFailure::Held(code)
        }
        _ => ReplaceFailure::Other(code),
    }
}

/// Whether a file's attributes are those of a regular file that is not read-only: none of
/// read-only, folder or link (reparse point).
fn is_writable_regular_file(attributes: u32) -> bool {
    attributes & (FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)
        == 0
}

/// The attributes of the file at `path`, read from its folder's entry for it (`FindFirstFileW`),
/// so the file itself is never opened: a file whose deletion is pending cannot be opened, and its
/// entry stays in its folder until the last handle on it closes. `None` when there is no entry or
/// it cannot be read.
fn target_attributes(path: &Path) -> Option<u32> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    // A NUL inside would end the name early, and a wildcard would match other entries.
    if wide
        .iter()
        .any(|&u| u == 0 || u == u16::from(b'*') || u == u16::from(b'?'))
    {
        return None;
    }
    wide.push(0);
    // SAFETY: `wide` is NUL-terminated UTF-16 that outlives the call, and `data` is a plain struct
    // the call fills. The search handle is closed before returning, whatever the result.
    unsafe {
        let mut data: WIN32_FIND_DATAW = std::mem::zeroed();
        let find = FindFirstFileW(wide.as_ptr(), &raw mut data);
        if find == INVALID_HANDLE_VALUE {
            return None;
        }
        FindClose(find);
        Some(data.dwFileAttributes)
    }
}

/// What a Windows error code from `MoveFileExW` says. Its classic rename semantics report a target
/// that another process holds without sharing delete as access denied as well as a sharing or lock
/// violation, so all three are tried again. Every failure carries `code`.
fn classify_move_file_ex(code: u32) -> ReplaceFailure {
    match code {
        ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION => {
            ReplaceFailure::Held(code)
        }
        _ => ReplaceFailure::Other(code),
    }
}

/// A replace's error code as the text that names it: `Windows error <n>`, the number alone, so the
/// text never carries a path or the system's localized words (state.md, Replacing a file).
pub fn describe_code(code: u32) -> String {
    format!("Windows error {code}")
}

/// Renames the file `temp` is open on to `to`, replacing `to`, with POSIX semantics
/// (`SetFileInformationByHandle` with `FileRenameInfoEx`). `Err` is the Windows error code.
fn posix_rename(temp: &File, to: &Path) -> Result<(), u32> {
    let full = std::path::absolute(to).map_err(|_| ERROR_BAD_PATHNAME)?;
    let name: Vec<u16> = full.as_os_str().encode_wide().collect();
    if name.contains(&0) {
        return Err(ERROR_BAD_PATHNAME);
    }
    let name_bytes = name.len() * 2;
    let offset = std::mem::offset_of!(FILE_RENAME_INFO, FileName);
    // The buffer is sized as Microsoft documents: the struct, whose FileName already holds one
    // UTF-16 unit (the room for a NUL), plus FileNameLength. It is made of u64 so that it is aligned
    // for the struct, which holds a pointer-sized handle.
    let total = std::mem::size_of::<FILE_RENAME_INFO>() + name_bytes;
    let Ok(total_u32) = u32::try_from(total) else {
        return Err(ERROR_BAD_PATHNAME);
    };
    let mut buf = vec![0u64; total.div_ceil(8)];
    let base = buf.as_mut_ptr().cast::<u8>();
    // SAFETY: `buf` is zeroed, 8-byte aligned and at least `total` bytes, which holds the fixed part
    // of FILE_RENAME_INFO at `offset` bytes and then the name's UTF-16 units (the struct's own
    // FileName unit covers the NUL). `temp`'s
    // handle is open for the whole call. The name's length in bytes excludes the NUL, as the call
    // asks.
    let done = unsafe {
        let info = base.cast::<FILE_RENAME_INFO>();
        (*info).Anonymous.Flags =
            FILE_RENAME_FLAG_REPLACE_IF_EXISTS | FILE_RENAME_FLAG_POSIX_SEMANTICS;
        (*info).RootDirectory = std::ptr::null_mut();
        (*info).FileNameLength = name_bytes as u32;
        std::ptr::copy_nonoverlapping(name.as_ptr(), base.add(offset).cast::<u16>(), name.len());
        SetFileInformationByHandle(
            temp.as_raw_handle(),
            FileRenameInfoEx,
            base.cast::<c_void>(),
            total_u32,
        )
    };
    if done != 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error()
            .raw_os_error()
            .map_or(0, |c| c as u32))
    }
}

/// The fallback: `MoveFileExW`, which classic Windows rename semantics make fail while any process
/// has the target open.
fn move_file_ex(from: &Path, to: &Path) -> Result<(), ReplaceFailure> {
    let wide = |p: &Path| -> Option<Vec<u16>> {
        let mut w: Vec<u16> = p.as_os_str().encode_wide().collect();
        if w.contains(&0) {
            return None;
        }
        w.push(0);
        Some(w)
    };
    let (Some(from_w), Some(to_w)) = (wide(from), wide(to)) else {
        return Err(ReplaceFailure::Other(ERROR_BAD_PATHNAME));
    };
    // SAFETY: both buffers are NUL-terminated UTF-16 that outlive the call, and have no NUL inside.
    let moved = unsafe {
        MoveFileExW(
            from_w.as_ptr(),
            to_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if moved != 0 {
        return Ok(());
    }
    Err(classify_move_file_ex(
        io::Error::last_os_error()
            .raw_os_error()
            .map_or(0, |c| c as u32),
    ))
}

/// Moves the temporary file `from`, open as `temp`, over `to` in one rename. `temp` MUST already be
/// written and flushed (`FlushFileBuffers`, which `File::sync_all` calls).
///
/// The rename is `SetFileInformationByHandle` with `FileRenameInfoEx` and
/// `FILE_RENAME_FLAG_REPLACE_IF_EXISTS | FILE_RENAME_FLAG_POSIX_SEMANTICS`, which replaces a file
/// that a reader sharing read, write and delete holds open (architect, 2026-11-19; state.md,
/// Replacing a file). Only where the file system refuses POSIX semantics (`ERROR_INVALID_PARAMETER`
/// or `ERROR_NOT_SUPPORTED`) is it `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING` and
/// `MOVEFILE_WRITE_THROUGH`. A failure that says the target is in use and the rename can succeed
/// later is `Held`, and the caller tries again: a sharing or lock violation from the POSIX rename,
/// or access denied from it on a regular file that is not read-only, whose deletion is pending
/// (`classify_posix`); and access denied, a sharing or a lock violation from `MoveFileExW`. Every
/// other failure is `Other`, and fails at once. Each carries its Windows error code.
pub fn replace(temp: &File, from: &Path, to: &Path) -> Result<(), ReplaceFailure> {
    match posix_rename(temp, to) {
        Ok(()) => Ok(()),
        Err(ERROR_INVALID_PARAMETER | ERROR_NOT_SUPPORTED) => move_file_ex(from, to),
        Err(code) => Err(classify_posix(code, || target_attributes(to))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use std::path::PathBuf;
    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_ARCHIVE, FILE_ATTRIBUTE_NORMAL};

    /// The Windows codes the classification is tested on, as numbers, so a test reads as the
    /// code the system gives.
    const DENIED: u32 = 5;
    const SHARING: u32 = 32;
    const LOCK: u32 = 33;
    const NOT_FOUND: u32 = 2;

    fn attributes(value: u32) -> impl FnOnce() -> Option<u32> {
        move || Some(value)
    }

    #[test]
    fn access_denied_on_a_read_only_target_is_other_with_its_code() {
        let failure = classify_posix(
            DENIED,
            attributes(FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_ARCHIVE),
        );
        assert_eq!(failure, ReplaceFailure::Other(DENIED));
    }

    #[test]
    fn access_denied_on_a_regular_writable_target_is_held_with_its_code() {
        let failure = classify_posix(DENIED, attributes(FILE_ATTRIBUTE_ARCHIVE));
        assert_eq!(failure, ReplaceFailure::Held(DENIED));
    }

    #[test]
    fn access_denied_on_a_target_with_no_other_attribute_is_held() {
        let failure = classify_posix(DENIED, attributes(FILE_ATTRIBUTE_NORMAL));
        assert_eq!(failure, ReplaceFailure::Held(DENIED));
    }

    #[test]
    fn access_denied_on_a_folder_is_other() {
        let failure = classify_posix(DENIED, attributes(FILE_ATTRIBUTE_DIRECTORY));
        assert_eq!(failure, ReplaceFailure::Other(DENIED));
    }

    #[test]
    fn access_denied_on_a_link_is_other() {
        let failure = classify_posix(
            DENIED,
            attributes(FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_ARCHIVE),
        );
        assert_eq!(failure, ReplaceFailure::Other(DENIED));
    }

    #[test]
    fn access_denied_on_a_target_that_is_not_there_is_other() {
        let failure = classify_posix(DENIED, || None);
        assert_eq!(failure, ReplaceFailure::Other(DENIED));
    }

    #[test]
    fn a_sharing_violation_is_held_with_its_code() {
        let failure = classify_posix(SHARING, || None);
        assert_eq!(failure, ReplaceFailure::Held(SHARING));
    }

    #[test]
    fn a_lock_violation_is_held_with_its_code() {
        let failure = classify_posix(LOCK, || None);
        assert_eq!(failure, ReplaceFailure::Held(LOCK));
    }

    #[test]
    fn any_other_code_is_other_with_its_code() {
        let failure = classify_posix(NOT_FOUND, attributes(FILE_ATTRIBUTE_ARCHIVE));
        assert_eq!(failure, ReplaceFailure::Other(NOT_FOUND));
    }

    #[test]
    fn the_target_is_read_for_access_denied_alone() {
        let mut reads = 0u32;
        for code in [SHARING, LOCK, NOT_FOUND, ERROR_BAD_PATHNAME] {
            let _ = classify_posix(code, || {
                reads += 1;
                Some(FILE_ATTRIBUTE_ARCHIVE)
            });
        }
        assert_eq!(reads, 0);
    }

    #[test]
    fn move_file_ex_access_denied_is_held_with_its_code() {
        assert_eq!(classify_move_file_ex(DENIED), ReplaceFailure::Held(DENIED));
    }

    #[test]
    fn move_file_ex_any_other_code_is_other_with_its_code() {
        assert_eq!(
            classify_move_file_ex(NOT_FOUND),
            ReplaceFailure::Other(NOT_FOUND)
        );
    }

    #[test]
    fn a_code_is_described_as_its_windows_error_number() {
        assert_eq!(describe_code(DENIED), "Windows error 5");
    }

    /// A throwaway folder under the temp folder, removed when dropped. Its files' read-only
    /// attribute is cleared first, so a read-only file does not keep it.
    struct Folder(PathBuf);

    impl Folder {
        fn new(tag: &str) -> Folder {
            let dir = tempfile::Builder::new()
                .prefix(&format!("agentspace-state-windows-{tag}-"))
                .tempdir()
                .unwrap()
                .keep();
            Folder(dir)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            if let Ok(entries) = fs::read_dir(&self.0) {
                for entry in entries.flatten() {
                    if let Ok(meta) = entry.metadata() {
                        let mut perms = meta.permissions();
                        #[allow(clippy::permissions_set_readonly_false)]
                        perms.set_readonly(false);
                        let _ = fs::set_permissions(entry.path(), perms);
                    }
                }
            }
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A temporary file beside `target`, written and flushed, open the way `write_atomically`
    /// opens its own.
    fn temp_beside(target: &Path) -> (PathBuf, File) {
        let temp = target.with_extension("json.0123.tmp");
        let mut handle = create_temp_file(&temp).unwrap();
        handle.write_all(b"new").unwrap();
        handle.sync_all().unwrap();
        (temp, handle)
    }

    #[test]
    fn the_attributes_of_a_read_only_file_say_read_only() {
        let dir = Folder::new("attr-ro");
        let file = dir.0.join("x.json");
        fs::write(&file, b"old").unwrap();
        let mut perms = fs::metadata(&file).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&file, perms).unwrap();
        let read = target_attributes(&file).unwrap();
        assert_ne!(read & FILE_ATTRIBUTE_READONLY, 0, "{read:#x}");
    }

    #[test]
    fn the_attributes_of_a_missing_file_are_none() {
        let dir = Folder::new("attr-missing");
        assert_eq!(target_attributes(&dir.0.join("x.json")), None);
    }

    /// Opens `path` sharing read, write and delete, so a deletion can be asked for beside it.
    fn hold_sharing_all(path: &Path) -> File {
        OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .open(path)
            .unwrap()
    }

    /// Makes `path`'s deletion pending: a second handle asks for deletion on close and closes, while
    /// `held` keeps the file open, so its entry stays in its folder and it cannot be opened.
    fn make_delete_pending(path: &Path) {
        const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
        let deleter = OpenOptions::new()
            .access_mode(DELETE)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
            .open(path)
            .unwrap();
        drop(deleter);
    }

    #[test]
    fn the_attributes_of_a_file_whose_deletion_is_pending_are_read() {
        let dir = Folder::new("attr-pending");
        let file = dir.0.join("x.json");
        fs::write(&file, b"old").unwrap();
        let held = hold_sharing_all(&file);
        make_delete_pending(&file);
        let read = target_attributes(&file);
        drop(held);
        assert!(read.is_some_and(is_writable_regular_file), "{read:?}");
    }

    #[test]
    fn a_rename_over_a_read_only_file_is_other_access_denied() {
        let dir = Folder::new("ro");
        let file = dir.0.join("x.json");
        fs::write(&file, b"old").unwrap();
        let mut perms = fs::metadata(&file).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&file, perms).unwrap();
        let (temp, handle) = temp_beside(&file);
        let result = replace(&handle, &temp, &file);
        assert_eq!(result, Err(ReplaceFailure::Other(DENIED)));
    }

    #[test]
    fn a_rename_over_a_file_whose_deletion_is_pending_is_held_access_denied() {
        let dir = Folder::new("pending");
        let file = dir.0.join("x.json");
        fs::write(&file, b"old").unwrap();
        let held = hold_sharing_all(&file);
        make_delete_pending(&file);
        let (temp, handle) = temp_beside(&file);
        let result = replace(&handle, &temp, &file);
        drop(held);
        assert_eq!(result, Err(ReplaceFailure::Held(DENIED)));
    }
}
