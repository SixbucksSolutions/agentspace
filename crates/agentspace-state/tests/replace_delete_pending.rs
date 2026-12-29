//! `write_atomically` onto a target that is delete-pending, and onto a read-only one (#0289,
//! docs/state.md, Replacing a file).
//!
//! A POSIX rename onto a file that another handle has marked for deletion (`FileDispositionInfo`
//! with `DeleteFile` set, the handle still open) is refused with Windows error 5, the same code a
//! read-only target gets. The first is a transient that ends when the other handle closes, so the
//! write waits it out; the second is a real fault, so the write fails at once.
//!
//! Windows only. Only throwaway folders under the temp folder are touched.
#![cfg(windows)]
#![expect(
    unsafe_code,
    reason = "A deletion that waits for a handle to close is made by a call of Windows alone"
)]

use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use agentspace_state::write_atomically;
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_DISPOSITION_INFO, FILE_GENERIC_READ, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FileDispositionInfo, SetFileInformationByHandle,
};

fn sandbox() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("agentspace-replace-delete-pending-")
        .tempdir()
        .expect("A throwaway folder")
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn target(t: &tempfile::TempDir) -> PathBuf {
    t.path().join("board-holder.json")
}

/// Opens `path` with DELETE access, sharing read, write and delete, and marks it for deletion. The
/// file is delete-pending until the returned handle, and every other, is closed.
fn mark_for_deletion(path: &Path) -> File {
    let file = OpenOptions::new()
        .access_mode(DELETE | FILE_GENERIC_READ)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .open(path)
        .expect("A handle with DELETE access opens");
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: the handle is open for the whole call, and `info` is a FILE_DISPOSITION_INFO of the
    // size the call is given.
    let done = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            std::ptr::from_ref(&info).cast(),
            std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    };
    assert_ne!(
        done, 0,
        "The disposition is set, so the file is delete-pending"
    );
    file
}

/// Clears the read-only attribute when dropped, so that the folder can be removed after a failed
/// assertion as well.
struct ReadOnly(PathBuf);

impl Drop for ReadOnly {
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "On Windows it lets nobody more in, and without it the folder would stay"
    )]
    fn drop(&mut self) {
        if let Ok(meta) = fs::metadata(&self.0) {
            let mut perms = meta.permissions();
            perms.set_readonly(false);
            let _ = fs::set_permissions(&self.0, perms);
        }
    }
}

#[test]
fn a_write_waits_out_a_target_another_handle_is_deleting() {
    let t = sandbox();
    let p = target(&t);
    fs::write(&p, b"old").unwrap();
    let deleting = mark_for_deletion(&p);

    // The other handle closes 300 ms after the barrier says the write is about to start, and with
    // it the old file is gone, so the rename has no target and succeeds.
    let barrier = Arc::new(Barrier::new(2));
    let closer = {
        let barrier = Arc::clone(&barrier);
        std::thread::spawn(move || {
            barrier.wait();
            std::thread::sleep(Duration::from_millis(300));
            drop(deleting);
        })
    };
    barrier.wait();
    let began = Instant::now();
    let result = write_atomically(&p, b"new");
    let took = began.elapsed();
    closer.join().unwrap();

    let outcome = format!(
        "{:?}; content {:?}; folder {:?}; waited for the handle: {}",
        result.as_ref().map_err(ToString::to_string),
        fs::read(&p).map_err(|e| e.kind()),
        names_in(t.path()),
        took >= Duration::from_millis(250),
    );
    assert_eq!(
        outcome,
        "Ok(()); content Ok([110, 101, 119]); folder [\"board-holder.json\"]; \
         waited for the handle: true"
    );
}

#[test]
fn a_write_onto_a_read_only_target_fails_at_once() {
    let t = sandbox();
    let p = target(&t);
    fs::write(&p, b"old").unwrap();
    let _clear = ReadOnly(p.clone());
    let mut perms = fs::metadata(&p).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&p, perms).unwrap();

    let began = Instant::now();
    let result = write_atomically(&p, b"new");
    let took = began.elapsed();

    let outcome = match &result {
        Ok(()) => "the write succeeded".to_string(),
        // Less than the 5 seconds a write waits for a file in use. Opening the file first can take a
        // second or more of them while a virus scanner reads it (#0636).
        Err(e) if took >= Duration::from_secs(4) => {
            format!("the write failed only after 4 s: {e}")
        }
        Err(e) if !e.to_string().starts_with("the file could not be replaced") => {
            format!("the write failed with another text: {e}")
        }
        Err(_) => "failed at once, could not be replaced".to_string(),
    };
    assert_eq!(outcome, "failed at once, could not be replaced");
}
