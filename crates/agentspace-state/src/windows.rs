//! The Windows half: the lease state lock, the read and the atomic replace as state.md asks for
//! them (The lease state lock, Replacing a file). This is the one module of the crate that calls
//! Windows, and so the one that holds `unsafe`.

#![expect(
    unsafe_code,
    reason = "A rename that replaces a file in use, and a file's attributes, are Windows' own calls"
)]
#![warn(unused_results)]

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
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_RENAME_INFO, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FileRenameInfoEx, FindClose, FindFirstFileW, MOVEFILE_REPLACE_EXISTING,
    MOVEFILE_WRITE_THROUGH, MoveFileExW, SetFileInformationByHandle, WIN32_FIND_DATAW,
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
/// - **Access denied** comes from three causes. A target whose deletion is pending (deleted while
///   another process still has it open) refuses the rename until that process lets go, and one that
///   Windows Defender holds until Defender does (`open_target`): both are `Held`. A read-only target
///   refuses it for good, which is `Other`. `target_attributes` tells
///   them apart: access denied is `Held` only when the target exists, is a regular file (not a
///   folder or a link) and is not read-only. It is called for access denied alone. A target whose
///   entry is not found is `Other` here; `rename_and_classify` tries the rename once more before it
///   asks, so this answer stands only for a second access denied.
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

/// The verbatim prefix, `\\?\`, as UTF-16 units.
const VERBATIM: [u16; 4] = [b'\\' as u16, b'\\' as u16, b'?' as u16, b'\\' as u16];

/// The length in UTF-16 units (`MAX_PATH`) from which an absolute path is given the verbatim
/// prefix, since `FindFirstFileW` and the POSIX rename refuse a name that long or longer without
/// it, `MAX_PATH` counting the terminating NUL (Windows error 206).
const LONG_PATH: usize = 260;

/// `wide`, a path's UTF-16 units, in the form a call that has the classic length limit takes
/// (D141 A6):
/// - A path that starts `\\?\` MUST be kept as given, and is never prefixed again.
/// - An absolute path of 260 UTF-16 units or more without that prefix MUST get it: `\\?\` before a
///   drive path (`C:\...`), or `\\?\UNC\` in place of the leading `\\` of a share
///   (`\\server\share\...`).
/// - Any other form, a shorter path, a relative path or a device path (`\\.\...`) among them, MUST
///   be kept as given.
///
/// Each of its three callers, `find_first_name`, `posix_rename` and `fallback_name`, makes its name
/// absolute with `std::path::absolute` before it calls this (D144 C8; D147 E8, #0404), so a
/// relative path never reaches it from them, and a long one is prefixed by its absolute form.
fn long_form(wide: &[u16]) -> Vec<u16> {
    let is = |i: usize, c: u8| wide.get(i) == Some(&u16::from(c));
    let mut name = Vec::with_capacity(wide.len() + 8);
    let mut rest = wide;
    if !wide.starts_with(&VERBATIM) && wide.len() >= LONG_PATH {
        let drive = wide
            .first()
            .is_some_and(|&u| u8::try_from(u).is_ok_and(|b| b.is_ascii_alphabetic()))
            && is(1, b':')
            && is(2, b'\\');
        let share = is(0, b'\\')
            && is(1, b'\\')
            && wide.get(2).is_some()
            && !is(2, b'\\')
            && !is(2, b'?')
            && !(is(2, b'.') && is(3, b'\\'));
        if drive {
            name.extend_from_slice(&VERBATIM);
        } else if share {
            // `\\?\UNC` and then the path from its second backslash: `\\?\UNC\server\share\...`.
            name.extend_from_slice(&VERBATIM);
            name.extend("UNC".encode_utf16());
            rest = &wide[1..];
        }
    }
    name.extend_from_slice(rest);
    name
}

/// The NUL-terminated name `FindFirstFileW` is given for `path` (state.md, Replacing a file;
/// D141 A6; D147 E8, #0404): `path` made absolute (`std::path::absolute`), as `posix_rename` and
/// `fallback_name` make their own names, and then in `long_form`, so a verbatim path is passed as
/// given and a long one gets the prefix, whether it was given relative or absolute. The entry read
/// is so of the very name the rename renames to. `None` when `path` cannot be made absolute, or
/// when its absolute form holds a NUL, which would end the name early, or a `*` or `?` after any
/// verbatim prefix, which would match other entries. The wildcard check is made on the absolute
/// form, the name the call is given, so a wildcard that a `..` resolves away is not refused.
fn find_first_name(path: &Path) -> Option<Vec<u16>> {
    let full = std::path::absolute(path).ok()?;
    let wide: Vec<u16> = full.as_os_str().encode_wide().collect();
    let after_prefix = wide.strip_prefix(&VERBATIM[..]).unwrap_or(&wide);
    if wide.contains(&0)
        || after_prefix
            .iter()
            .any(|&u| u == u16::from(b'*') || u == u16::from(b'?'))
    {
        return None;
    }
    let mut name = long_form(&wide);
    name.push(0);
    Some(name)
}

/// The attributes of the file at `path`, read from its folder's entry for it (`FindFirstFileW`),
/// so the file itself is never opened: a file whose deletion is pending cannot be opened, and its
/// entry stays in its folder until the last handle on it closes. The name is `find_first_name`'s,
/// made absolute and then in `long_form`, so a verbatim or a long path is read too, a relative one
/// whose absolute form is long among them (D147 E8, #0404). `None` when there is no entry or it
/// cannot be read.
fn target_attributes(path: &Path) -> Option<u32> {
    let wide = find_first_name(path)?;
    // SAFETY: `wide` is NUL-terminated UTF-16 that outlives the call, and `data` is a plain struct
    // the call fills. The search handle is closed before returning, whatever the result.
    unsafe {
        let mut data: WIN32_FIND_DATAW = std::mem::zeroed();
        let find = FindFirstFileW(wide.as_ptr(), &raw mut data);
        if find == INVALID_HANDLE_VALUE {
            return None;
        }
        // The attributes are read already, and a search that did not close goes with the process.
        let _ = FindClose(find);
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
/// (`SetFileInformationByHandle` with `FileRenameInfoEx`). The name is `to` made absolute, in
/// `long_form`, so a long path is renamed to as well. `Err` is the Windows error code.
fn posix_rename(temp: &File, to: &Path) -> Result<(), u32> {
    let full = std::path::absolute(to).map_err(|_| ERROR_BAD_PATHNAME)?;
    let wide: Vec<u16> = full.as_os_str().encode_wide().collect();
    if wide.contains(&0) {
        return Err(ERROR_BAD_PATHNAME);
    }
    let name = long_form(&wide);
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
    #[expect(
        clippy::cast_ptr_alignment,
        reason = "`buf` is made of u64, and `FileName` is at an even place in the struct"
    )]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "`total`, which is larger, was just shown to fit a u32"
    )]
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

/// The NUL-terminated name `MoveFileExW` is given for `path` (state.md, Replacing a file; D144 C8,
/// #0380): `path` made absolute (`std::path::absolute`), as `posix_rename` and `find_first_name`
/// make their own names (D147 E8, #0404), and then in `long_form`, so a long path is given the
/// verbatim prefix whether it was given absolute or relative. `None` when `path` cannot be made
/// absolute or holds a NUL.
fn fallback_name(path: &Path) -> Option<Vec<u16>> {
    let full = std::path::absolute(path).ok()?;
    let wide: Vec<u16> = full.as_os_str().encode_wide().collect();
    if wide.contains(&0) {
        return None;
    }
    let mut name = long_form(&wide);
    name.push(0);
    Some(name)
}

/// The fallback: `MoveFileExW`, which classic Windows rename semantics make fail while any process
/// has the target open. Each name is `fallback_name`'s: made absolute first, then given in
/// `long_form`, the one rule `find_first_name` and `posix_rename` follow too (D141 A6; D144 C8,
/// #0380; D147 E8, #0404), so a long path is moved from and to as well, relative or absolute. A
/// name that cannot be made absolute or holds a NUL is refused with `ERROR_BAD_PATHNAME`.
fn move_file_ex(from: &Path, to: &Path) -> Result<(), ReplaceFailure> {
    let (Some(from_w), Some(to_w)) = (fallback_name(from), fallback_name(to)) else {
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
/// (`classify_posix`); and access denied, a sharing or a lock violation from `MoveFileExW`. Access
/// denied on a target whose entry is not found is the POSIX rename tried once more at once
/// (`rename_and_classify`). Every other failure is `Other`, and fails at once. Each carries its
/// Windows error code.
pub fn replace(temp: &File, from: &Path, to: &Path) -> Result<(), ReplaceFailure> {
    rename_and_classify(
        || posix_rename(temp, to),
        || target_attributes(to),
        || move_file_ex(from, to),
    )
}

/// Opens the target of a replace for reading, sharing read, write and delete, and closes it, reading
/// nothing. `atomic::replace_file` calls it once before its first rename (state.md, Replacing a
/// file; #0636).
///
/// - **It opens the target, not the temporary file:** in every refusal measured the target was open
///   by `System`, and the temporary file by no program but the writer.
/// - **It follows no link** (`FILE_FLAG_OPEN_REPARSE_POINT`): a link at the path is itself what the
///   rename would replace.
/// - **What it finds is passed over.** A target that is not there, is held or cannot be read is the
///   rename's to say.
///
/// Measured on Windows Server 2025 build 26100, 2026-12-28, side by side under one load: 38 of 84,350
/// replaces were refused with Windows error 5, two of them for 21 and 23 seconds, and none of 165,450
/// whose target was opened first; with this open as it stands, none of 272,210, and 25 of 310,090
/// without it. Windows Defender is what holds the file: in a folder it was told to leave alone, none
/// of 18,405 was refused. Why the open keeps the refusal away is not known.
fn open_target(to: &Path) {
    drop(opened_target(to));
}

/// The open [`open_target`] makes, with its answer, which only a test looks at.
fn opened_target(to: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(to)
}

/// What a replace does before its first rename here: [`open_target`].
pub const OPEN_FIRST: Option<fn(&Path)> = Some(open_target);

/// The decision `replace` makes, given the POSIX rename (`rename`), the read of the target's entry
/// (`target_attributes`) and the fallback (`fallback`), so that it can be tested with stand-ins
/// for each (D144 C8, #0382; state.md, Replacing a file).
/// - **The rename succeeds:** `Ok`.
/// - **The file system refuses POSIX semantics** (`ERROR_INVALID_PARAMETER` or
///   `ERROR_NOT_SUPPORTED`) on the first rename: the fallback, whose result is returned as it is.
/// - **Access denied, and the target's entry is not found:** the rename is tried once more, at
///   once, with no wait, since a deletion that finished between the rename and the entry read
///   explains it. The second result is classified by `classify_posix`, which reads the entry again
///   for access denied alone; so a second access denied that again finds no entry is `Other`, at
///   once, and there is never a third try. The second rename never reaches the fallback: the first
///   one's access denied says the file system took POSIX semantics, and the fallback is only for a
///   file system that refuses them, so a refusal of them then is `Other` like any other code.
/// - **Anything else from the first rename,** access denied with an entry found among it, is
///   classified by `classify_posix`, which is given the entry already read, so it is read once.
fn rename_and_classify(
    mut rename: impl FnMut() -> Result<(), u32>,
    mut target_attributes: impl FnMut() -> Option<u32>,
    fallback: impl FnOnce() -> Result<(), ReplaceFailure>,
) -> Result<(), ReplaceFailure> {
    match rename() {
        Ok(()) => Ok(()),
        Err(ERROR_INVALID_PARAMETER | ERROR_NOT_SUPPORTED) => fallback(),
        Err(ERROR_ACCESS_DENIED) => match target_attributes() {
            Some(attributes) => Err(classify_posix(ERROR_ACCESS_DENIED, || Some(attributes))),
            None => match rename() {
                Ok(()) => Ok(()),
                Err(code) => Err(classify_posix(code, target_attributes)),
            },
        },
        Err(code) => Err(classify_posix(code, target_attributes)),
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

    /// The open before the rename shares everything: a program that writes the file, or may delete it,
    /// does not keep it from opening, and it keeps no such program out.
    #[test]
    fn the_target_opens_beside_a_program_that_writes_it() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("hosts.json");
        fs::write(&p, b"old").unwrap();
        let writer = OpenOptions::new()
            .access_mode(GENERIC_WRITE | DELETE)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .open(&p)
            .unwrap();
        let opened = opened_target(&p).map_err(|e| e.raw_os_error());
        assert!(opened.is_ok(), "{opened:?}");
        drop(writer);
    }

    /// Makes the file at `path` a reparse point, as a link is one, with a tag no program of Windows
    /// knows. That needs no right a test's user lacks, as a link to a file does.
    fn make_reparse_point(path: &Path) {
        const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn DeviceIoControl(
                handle: *mut c_void,
                code: u32,
                input: *const c_void,
                input_size: u32,
                output: *mut c_void,
                output_size: u32,
                returned: *mut u32,
                overlapped: *mut c_void,
            ) -> i32;
        }
        // REPARSE_GUID_DATA_BUFFER: the tag, the data's length (4), 0, a GUID and the data.
        let mut buffer = [0u32; 7];
        buffer[0] = 0x0000_1636;
        buffer[1] = 4;
        buffer[2] = 0x0636_0636;
        let file = OpenOptions::new().write(true).open(path).unwrap();
        let mut returned = 0u32;
        // SAFETY: the handle is open for the call, `buffer` is the 28 bytes the call is told of, and
        // `returned` outlives it.
        let done = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                FSCTL_SET_REPARSE_POINT,
                buffer.as_ptr().cast(),
                28,
                std::ptr::null_mut(),
                0,
                &raw mut returned,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(done, 0, "{:?}", io::Error::last_os_error());
    }

    /// The open looks at a link itself and never at what it leads to: a reparse point that leads
    /// nowhere opens, and an open that would follow it is refused.
    #[test]
    fn the_open_before_the_rename_follows_no_link() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("hosts.json");
        fs::write(&p, b"").unwrap();
        make_reparse_point(&p);
        let followed = File::open(&p).map(drop).map_err(|e| e.raw_os_error());
        let opened = opened_target(&p).map(drop).map_err(|e| e.raw_os_error());
        // ERROR_CANT_ACCESS_FILE.
        assert_eq!((followed, opened), (Err(Some(1920)), Ok(())));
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

    /// `text` as NUL-terminated UTF-16, the form `find_first_name` returns.
    fn wide_z(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// `head` padded with `a` to `len` UTF-16 units (ASCII alone, so units and bytes agree).
    fn padded(head: &str, len: usize) -> String {
        format!("{head}{}", "a".repeat(len - head.len()))
    }

    fn name_of(text: &str) -> Option<Vec<u16>> {
        find_first_name(Path::new(text))
    }

    #[test]
    fn a_verbatim_path_is_kept_as_given() {
        let short = r"\\?\C:\state\x.json";
        assert_eq!(name_of(short), Some(wide_z(short)));
        let long = padded(r"\\?\C:\state\", 300);
        assert_eq!(name_of(&long), Some(wide_z(&long)), "never prefixed twice");
        let share = padded(r"\\?\UNC\server\share\", 300);
        assert_eq!(
            name_of(&share),
            Some(wide_z(&share)),
            "never prefixed twice"
        );
    }

    #[test]
    fn a_wildcard_after_the_verbatim_prefix_is_refused() {
        assert_eq!(name_of(r"\\?\C:\state\x?.json"), None);
        assert_eq!(name_of(r"\\?\C:\state\*.json"), None);
        assert_eq!(name_of(r"\\?\?:\state\x.json"), None);
    }

    #[test]
    fn a_wildcard_in_a_path_without_the_prefix_is_refused() {
        assert_eq!(name_of(r"C:\state\x?.json"), None);
        assert_eq!(name_of(r"C:\state\*.json"), None);
        assert_eq!(name_of(&padded(r"C:\state\x?", 300)), None);
        assert_eq!(name_of(r"\\.\C:\state\x?.json"), None);
    }

    #[test]
    fn a_long_absolute_drive_path_gets_the_verbatim_prefix() {
        let long = padded(r"C:\state\", LONG_PATH);
        assert_eq!(name_of(&long), Some(wide_z(&format!(r"\\?\{long}"))));
        let longer = padded(r"D:\state\", 400);
        assert_eq!(name_of(&longer), Some(wide_z(&format!(r"\\?\{longer}"))));
    }

    #[test]
    fn a_long_share_path_gets_the_unc_verbatim_prefix() {
        let long = padded(r"\\server\share\", 300);
        let expected = format!(r"\\?\UNC\{}", &long[2..]);
        assert_eq!(name_of(&long), Some(wide_z(&expected)));
        assert!(expected.starts_with(r"\\?\UNC\server\share\"), "{expected}");
    }

    #[test]
    fn a_path_shorter_than_the_limit_is_unchanged() {
        let short = padded(r"C:\state\", LONG_PATH - 1);
        assert_eq!(name_of(&short), Some(wide_z(&short)));
        let share = padded(r"\\server\share\", LONG_PATH - 1);
        assert_eq!(name_of(&share), Some(wide_z(&share)));
    }

    /// A long relative, drive-relative or rooted name is made absolute first, and its absolute
    /// form, 260 UTF-16 units or more, gets the verbatim prefix, as the rename's and the fallback's
    /// names do (D147 E8, #0404). Nothing on disk is touched, and the current folder is only read.
    #[test]
    fn a_long_relative_path_is_made_absolute_and_given_the_prefix() {
        for text in [
            padded(r"state\", 300),
            padded(r"C:state\", 300),
            padded(r"\state\", 300),
        ] {
            let full = absolute_drive_path(Path::new(&text));
            let units: Vec<u16> = full.as_os_str().encode_wide().collect();
            assert!(units.len() >= LONG_PATH, "{}", units.len());
            assert!(!units.starts_with(&VERBATIM));
            let mut expected = VERBATIM.to_vec();
            expected.extend_from_slice(&units);
            assert_eq!(name_of(&text), Some(terminated(&expected)), "{text}");
        }
    }

    /// A short relative name is made absolute, and its absolute form, under 260 UTF-16 units, is
    /// given with no prefix (D147 E8, #0404).
    #[test]
    fn a_short_relative_path_is_made_absolute_with_no_prefix() {
        let full = absolute_drive_path(Path::new("x.json"));
        let units: Vec<u16> = full.as_os_str().encode_wide().collect();
        assert!(units.len() < LONG_PATH, "{}", units.len());
        assert_eq!(name_of("x.json"), Some(terminated(&units)));
    }

    /// The absolute step is `GetFullPathNameW` for a path without the verbatim prefix, so a `/`
    /// becomes `\` and a `..` is resolved before the read, as for the rename's own name; and the
    /// wildcard check is made after it, on the name the read is given, so a `?` that a `..` takes
    /// away is not refused (D147 E8, #0404).
    #[test]
    fn a_slash_and_a_dot_dot_are_resolved_before_the_wildcard_check() {
        assert_eq!(
            name_of("C:/state/sub/../x.json"),
            Some(wide_z(r"C:\state\x.json"))
        );
        assert_eq!(
            name_of(r"C:\state\x?\..\y.json"),
            Some(wide_z(r"C:\state\y.json"))
        );
    }

    #[test]
    fn a_long_device_path_is_unchanged() {
        let device = padded(r"\\.\C:\state\", 300);
        assert_eq!(name_of(&device), Some(wide_z(&device)));
    }

    #[test]
    fn a_nul_anywhere_is_refused() {
        assert_eq!(name_of("C:\\state\\x\0.json"), None);
        assert_eq!(name_of("\\\\?\\C:\\state\\x\0.json"), None);
        assert_eq!(name_of(&format!("{}\0", padded(r"C:\state\", 300))), None);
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
                        #[expect(
                            clippy::permissions_set_readonly_false,
                            reason = "On Windows this clears one mark, so that the folder can be removed"
                        )]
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

    /// A throwaway folder made under the test's current folder, the crate's folder under cargo, and
    /// held by its relative name, so the paths built in it are relative. Removed when dropped, an
    /// assert that fails included. One a killed run leaves is ignored by the repository's
    /// `.gitignore` entry `/crates/agentspace-state/agentspace-state-windows-*/` (#0416).
    struct HereFolder(PathBuf);

    impl HereFolder {
        fn new(tag: &str) -> HereFolder {
            let made = tempfile::Builder::new()
                .prefix(&format!("agentspace-state-windows-{tag}-"))
                .tempdir_in(".")
                .unwrap()
                .keep();
            HereFolder(PathBuf::from(made.file_name().unwrap()))
        }
    }

    impl Drop for HereFolder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The done-when case of D147 E8 (#0404): a target given as a relative path, itself 260 UTF-16
    /// units or more and so its absolute form too, whose deletion is pending. The rename's name is
    /// made absolute and prefixed, and so is the entry read's, so the read finds the entry and the
    /// access denied reads `Held`. Read as it stands, the long relative name found no entry, and
    /// the rename was tried once more and failed as `Other(5)`.
    #[test]
    fn a_rename_over_a_long_relative_target_whose_deletion_is_pending_is_held() {
        let dir = HereFolder::new("relative");
        let mut folder = dir.0.clone();
        while folder.as_os_str().encode_wide().count() + r"\x.json".len() < LONG_PATH + 20 {
            folder.push("a".repeat(40));
        }
        fs::create_dir_all(&folder).unwrap();
        let target = folder.join("x.json");
        assert!(target.is_relative());
        assert!(target.as_os_str().encode_wide().count() >= LONG_PATH);
        let full: Vec<u16> = absolute_drive_path(&target)
            .as_os_str()
            .encode_wide()
            .collect();
        assert!(full.len() >= LONG_PATH, "{}", full.len());
        fs::write(&target, b"old").unwrap();
        let held = hold_sharing_all(&target);
        make_delete_pending(&target);
        let (temp, handle) = temp_beside(&target);
        assert!(temp.is_relative());
        let result = replace(&handle, &temp, &target);
        let read = target_attributes(&target);
        drop(held);
        assert_eq!(result, Err(ReplaceFailure::Held(DENIED)));
        assert!(read.is_some_and(is_writable_regular_file), "{read:?}");
    }

    /// Writes `old` at `target`, makes its deletion pending while a handle holds it, lets another
    /// thread close that handle after a short delay, and replaces `target` meanwhile through the
    /// public `write_atomically`, which has to wait the hold out. Returns the replace's result.
    fn replace_a_pending_target(target: &Path) -> io::Result<()> {
        fs::write(target, b"old").unwrap();
        let held = hold_sharing_all(target);
        make_delete_pending(target);
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            drop(held);
        });
        let result = crate::write_atomically(target, b"new");
        release.join().unwrap();
        result
    }

    /// The absolute form of `dir`, which MUST be a drive path, so a test can build the verbatim
    /// and long forms from it.
    fn absolute_drive_path(dir: &Path) -> PathBuf {
        let full = std::path::absolute(dir).unwrap();
        let text: Vec<u16> = full.as_os_str().encode_wide().take(3).collect();
        assert_eq!(
            text.get(1..3),
            Some(&[u16::from(b':'), u16::from(b'\\')][..])
        );
        full
    }

    #[test]
    fn a_pending_target_at_a_verbatim_path_is_waited_out_and_replaced() {
        let dir = Folder::new("verbatim");
        let mut verbatim = std::ffi::OsString::from(r"\\?\");
        verbatim.push(absolute_drive_path(&dir.0));
        let target = PathBuf::from(verbatim).join("x.json");
        let result = replace_a_pending_target(&target);
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(fs::read(&target).unwrap(), b"new");
    }

    /// `x.json` in a folder made under `dir`, deep enough that its absolute drive path, which has no
    /// verbatim prefix, is 260 UTF-16 units or more.
    fn long_target(dir: &Path) -> PathBuf {
        let mut folder = absolute_drive_path(dir);
        while folder.as_os_str().encode_wide().count() + r"\x.json".len() < LONG_PATH + 20 {
            folder.push("a".repeat(40));
        }
        fs::create_dir_all(&folder).unwrap();
        let target = folder.join("x.json");
        let units: Vec<u16> = target.as_os_str().encode_wide().collect();
        assert!(units.len() >= LONG_PATH, "{}", units.len());
        assert!(!units.starts_with(&VERBATIM));
        target
    }

    #[test]
    fn a_pending_target_at_a_long_path_is_waited_out_and_replaced() {
        let dir = Folder::new("long");
        let target = long_target(&dir.0);
        let result = replace_a_pending_target(&target);
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(fs::read(&target).unwrap(), b"new");
    }

    /// The fallback alone, called directly (which is what forces it), from a source beside a target
    /// at a long absolute drive path: both names take the verbatim prefix, so the move succeeds
    /// where the classic length limit failed it (#0380). Without the prefix it failed with Windows
    /// error 3, not 206, on Windows 11 build 26300 (E1.4-T01-S01, run 602).
    #[test]
    fn the_fallback_moves_a_file_over_a_target_at_a_long_path() {
        let dir = Folder::new("fallback-long");
        let target = long_target(&dir.0);
        fs::write(&target, b"old").unwrap();
        let source = target.with_extension("json.0123.tmp");
        fs::write(&source, b"new").unwrap();
        let result = move_file_ex(&source, &target);
        assert_eq!(result, Ok(()));
        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert!(!source.exists(), "the source is moved, not copied");
    }

    #[test]
    fn the_fallback_refuses_a_nul_in_either_name() {
        let dir = Folder::new("fallback-nul");
        let good = dir.0.join("x.json");
        let bad = dir.0.join("x\0.json");
        assert_eq!(
            move_file_ex(&bad, &good),
            Err(ReplaceFailure::Other(ERROR_BAD_PATHNAME))
        );
        assert_eq!(
            move_file_ex(&good, &bad),
            Err(ReplaceFailure::Other(ERROR_BAD_PATHNAME))
        );
        assert_eq!(fallback_name(&bad), None);
    }

    /// `units` and then the NUL that ends a name.
    fn terminated(units: &[u16]) -> Vec<u16> {
        let mut name = units.to_vec();
        name.push(0);
        name
    }

    /// A relative name long enough on its own is made absolute first, and its absolute form, 260
    /// UTF-16 units or more, gets the verbatim prefix, as the POSIX rename's own name does (D144 C8,
    /// #0380). Given as it stands, the relative name would keep the classic limit, under which a
    /// long name failed the fallback with Windows error 3, not 206, on Windows 11 build 26300
    /// (E1.4-T01-S01, run 602). Nothing on disk is touched, and the current folder is only read.
    #[test]
    fn the_fallback_makes_a_long_relative_name_absolute_and_gives_it_the_prefix() {
        let mut relative = PathBuf::new();
        while relative.as_os_str().encode_wide().count() + r"\x.json".len() < LONG_PATH + 20 {
            relative.push("a".repeat(40));
        }
        let relative = relative.join("x.json");
        assert!(relative.is_relative());
        assert!(relative.as_os_str().encode_wide().count() >= LONG_PATH);
        let full = absolute_drive_path(&relative);
        let units: Vec<u16> = full.as_os_str().encode_wide().collect();
        assert!(units.len() >= LONG_PATH, "{}", units.len());
        assert!(!units.starts_with(&VERBATIM));
        let mut expected = VERBATIM.to_vec();
        expected.extend_from_slice(&units);
        assert_eq!(fallback_name(&relative), Some(terminated(&expected)));
    }

    /// A short relative name is made absolute, and its absolute form, under 260 UTF-16 units, is
    /// given with no prefix.
    #[test]
    fn the_fallback_makes_a_short_relative_name_absolute_with_no_prefix() {
        let relative = Path::new("x.json");
        let full = absolute_drive_path(relative);
        let units: Vec<u16> = full.as_os_str().encode_wide().collect();
        assert!(units.len() < LONG_PATH, "{}", units.len());
        assert_eq!(fallback_name(relative), Some(terminated(&units)));
    }

    /// The fallback codes, as numbers, the first rename can give.
    const INVALID_PARAMETER: u32 = 87;
    const NOT_SUPPORTED: u32 = 50;

    /// What `rename_and_classify` gave, and how many times it called each stand-in.
    #[derive(Debug)]
    struct Decided {
        result: Result<(), ReplaceFailure>,
        renames: usize,
        reads: usize,
        fallbacks: usize,
    }

    /// Runs `rename_and_classify` with stand-ins: the rename answers `renames` in turn, the entry
    /// read `entries` in turn, and each repeats its last answer past its list, so a call too many
    /// shows in its count rather than in a panic. The fallback answers `fallback`.
    fn decide(
        renames: &[Result<(), u32>],
        entries: &[Option<u32>],
        fallback: Result<(), ReplaceFailure>,
    ) -> Decided {
        let rename_calls = std::cell::Cell::new(0usize);
        let read_calls = std::cell::Cell::new(0usize);
        let fallback_calls = std::cell::Cell::new(0usize);
        let answer = |list: &[Result<(), u32>], n: usize| list[n.min(list.len() - 1)];
        let result = rename_and_classify(
            || {
                let n = rename_calls.get();
                rename_calls.set(n + 1);
                answer(renames, n)
            },
            || {
                let n = read_calls.get();
                read_calls.set(n + 1);
                entries.get(n).or(entries.last()).copied().flatten()
            },
            || {
                fallback_calls.set(fallback_calls.get() + 1);
                fallback
            },
        );
        Decided {
            result,
            renames: rename_calls.get(),
            reads: read_calls.get(),
            fallbacks: fallback_calls.get(),
        }
    }

    #[test]
    fn denied_with_no_entry_then_success_is_success_after_two_renames() {
        let d = decide(&[Err(DENIED), Ok(())], &[None], Ok(()));
        assert_eq!(d.result, Ok(()), "{d:?}");
        assert_eq!(d.renames, 2, "{d:?}");
        assert_eq!(d.reads, 1, "{d:?}");
        assert_eq!(d.fallbacks, 0, "{d:?}");
    }

    #[test]
    fn denied_with_no_entry_twice_is_other_after_exactly_two_renames() {
        let d = decide(&[Err(DENIED), Err(DENIED)], &[None, None], Ok(()));
        assert_eq!(d.result, Err(ReplaceFailure::Other(DENIED)), "{d:?}");
        assert_eq!(d.renames, 2, "never a third try: {d:?}");
        assert_eq!(d.reads, 2, "{d:?}");
        assert_eq!(d.fallbacks, 0, "{d:?}");
    }

    #[test]
    fn denied_with_a_writable_entry_is_held_after_one_rename() {
        let d = decide(
            &[Err(DENIED), Ok(())],
            &[Some(FILE_ATTRIBUTE_ARCHIVE)],
            Ok(()),
        );
        assert_eq!(d.result, Err(ReplaceFailure::Held(DENIED)), "{d:?}");
        assert_eq!(d.renames, 1, "no second try: {d:?}");
        assert_eq!(d.reads, 1, "{d:?}");
    }

    #[test]
    fn denied_on_a_read_only_entry_a_folder_or_a_link_is_other_after_one_rename() {
        for entry in [
            FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_ARCHIVE,
            FILE_ATTRIBUTE_DIRECTORY,
            FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_ARCHIVE,
        ] {
            let d = decide(&[Err(DENIED), Ok(())], &[Some(entry)], Ok(()));
            assert_eq!(
                d.result,
                Err(ReplaceFailure::Other(DENIED)),
                "{entry:#x} {d:?}"
            );
            assert_eq!(d.renames, 1, "no second try: {entry:#x} {d:?}");
            assert_eq!(d.reads, 1, "{entry:#x} {d:?}");
        }
    }

    #[test]
    fn denied_with_no_entry_then_a_sharing_or_lock_violation_is_held() {
        for code in [SHARING, LOCK] {
            let d = decide(&[Err(DENIED), Err(code)], &[None], Ok(()));
            assert_eq!(d.result, Err(ReplaceFailure::Held(code)), "{d:?}");
            assert_eq!(d.renames, 2, "{d:?}");
            assert_eq!(
                d.reads, 1,
                "the entry is read for access denied alone: {d:?}"
            );
        }
    }

    #[test]
    fn denied_with_no_entry_then_denied_with_a_writable_entry_is_held() {
        let d = decide(
            &[Err(DENIED), Err(DENIED)],
            &[None, Some(FILE_ATTRIBUTE_ARCHIVE)],
            Ok(()),
        );
        assert_eq!(d.result, Err(ReplaceFailure::Held(DENIED)), "{d:?}");
        assert_eq!(d.renames, 2, "{d:?}");
        assert_eq!(d.reads, 2, "{d:?}");
    }

    #[test]
    fn denied_with_no_entry_then_denied_on_a_read_only_entry_is_other() {
        let d = decide(
            &[Err(DENIED), Err(DENIED)],
            &[None, Some(FILE_ATTRIBUTE_READONLY)],
            Ok(()),
        );
        assert_eq!(d.result, Err(ReplaceFailure::Other(DENIED)), "{d:?}");
        assert_eq!(d.renames, 2, "{d:?}");
    }

    #[test]
    fn denied_with_no_entry_then_any_other_code_is_other_with_its_code() {
        let d = decide(&[Err(DENIED), Err(NOT_FOUND)], &[None], Ok(()));
        assert_eq!(d.result, Err(ReplaceFailure::Other(NOT_FOUND)), "{d:?}");
        assert_eq!(d.renames, 2, "{d:?}");
        assert_eq!(d.reads, 1, "{d:?}");
    }

    #[test]
    fn a_fallback_code_on_the_second_rename_is_other_and_never_the_fallback() {
        for code in [INVALID_PARAMETER, NOT_SUPPORTED] {
            let d = decide(&[Err(DENIED), Err(code)], &[None], Ok(()));
            assert_eq!(d.result, Err(ReplaceFailure::Other(code)), "{d:?}");
            assert_eq!(d.renames, 2, "{d:?}");
            assert_eq!(d.fallbacks, 0, "{d:?}");
        }
    }

    #[test]
    fn a_fallback_code_on_the_first_rename_is_the_fallback_as_it_answers() {
        for code in [INVALID_PARAMETER, NOT_SUPPORTED] {
            for answer in [
                Ok(()),
                Err(ReplaceFailure::Held(SHARING)),
                Err(ReplaceFailure::Other(NOT_FOUND)),
            ] {
                let d = decide(&[Err(code)], &[None], answer);
                assert_eq!(d.result, answer, "{code} {d:?}");
                assert_eq!(d.renames, 1, "{code} {d:?}");
                assert_eq!(d.reads, 0, "{code} {d:?}");
                assert_eq!(d.fallbacks, 1, "{code} {d:?}");
            }
        }
    }

    #[test]
    fn a_first_rename_that_succeeds_is_success_with_nothing_read() {
        let d = decide(&[Ok(())], &[None], Ok(()));
        assert_eq!(d.result, Ok(()), "{d:?}");
        assert_eq!(d.renames, 1, "{d:?}");
        assert_eq!(d.reads, 0, "{d:?}");
        assert_eq!(d.fallbacks, 0, "{d:?}");
    }

    #[test]
    fn a_first_sharing_lock_or_other_code_is_classified_with_no_second_try() {
        for (code, expected) in [
            (SHARING, ReplaceFailure::Held(SHARING)),
            (LOCK, ReplaceFailure::Held(LOCK)),
            (NOT_FOUND, ReplaceFailure::Other(NOT_FOUND)),
        ] {
            let d = decide(&[Err(code), Ok(())], &[None], Ok(()));
            assert_eq!(d.result, Err(expected), "{d:?}");
            assert_eq!(d.renames, 1, "{d:?}");
            assert_eq!(d.reads, 0, "{d:?}");
        }
    }
}
