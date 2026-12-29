//! The lease store's `write` onto a `leases.json` whose deletion is pending (#0289,
//! docs/state.md, Replacing a file). Windows only; every file lives under the temp folder.
//!
//! A POSIX rename onto a file that another handle has marked for deletion, the handle still open,
//! is refused with Windows error 5. The store takes that for the file in use and waits it out,
//! every 20 milliseconds for up to 10 seconds, as it does a file held without sharing delete.
#![cfg(windows)]
#![expect(
    unsafe_code,
    reason = "Only a call of Windows marks an open file for deletion and leaves it there"
)]

mod common;
mod disk_support;

use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use agentspace_state::{lock, read, write};
use common::*;
use disk_support::{sandbox, state_of};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_DISPOSITION_INFO, FILE_GENERIC_READ, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FileDispositionInfo, SetFileInformationByHandle,
};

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

fn names_in(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn a_write_waits_out_a_state_file_another_handle_is_deleting() {
    let t = sandbox();
    let path = t.path().join("leases.json");
    std::fs::write(&path, bytes_of(vec![ready(ID_A, "demo")])).unwrap();
    let deleting = mark_for_deletion(&path);
    let g = lock(t.path()).unwrap();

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
    let result = write(t.path(), &state_of(vec![pending(ID_B, "other")]), &g);
    let took = began.elapsed();
    closer.join().unwrap();

    let ids: Vec<String> = read(t.path())
        .map(|f| f.leases.iter().map(|r| r.id.clone()).collect())
        .unwrap_or_default();
    let outcome = format!(
        "write {:?}; leases {:?}; folder {:?}; waited for the handle: {}",
        result.as_ref().map_err(|e| format!("{e:?}")),
        ids,
        names_in(t.path()),
        took >= Duration::from_millis(250),
    );
    assert_eq!(
        outcome,
        format!(
            "write Ok(()); leases [{ID_B:?}]; folder [\"leases.json\", \"leases.lock\"]; \
             waited for the handle: true"
        )
    );
}
