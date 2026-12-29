//! A hold on a file like the one Windows Defender puts on a file written a moment ago (#0636;
//! docs/state.md, Replacing a file), made with real handles so that it happens every time.
//!
//! - **While it stands, a rename over the file is refused with Windows error 5**, the file being an
//!   ordinary one that opens for reading: a view of the file as a program image does that.
//! - **It ends when the file is opened for reading, and a refused rename does not end it:** a level 1
//!   oplock on the file tells the holder of the open, which waits until the holder has let go.
//!
//! **It is a model of what was measured, not Defender's own hold,** which no handle of a test makes. The
//! two differ: an open made while Defender's hold stood did not end it, and here it does. What the two
//! share is that a write which opens the file first goes through, and one that does not is refused.
//!
//! Windows only. Nothing here ends a process. Only the throwaway file is held, and only `spare.txt`, which
//! is made here beside it, is deleted.
#![expect(
    unsafe_code,
    reason = "The hold on the file is an oplock and a view of it, which only Windows' own calls make"
)]

use std::ffi::c_void;
use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const FSCTL_REQUEST_OPLOCK_LEVEL_1: u32 = 0x0009_0000;
const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
const PAGE_READONLY: u32 = 0x02;
const SEC_IMAGE_NO_EXECUTE: u32 = 0x1100_0000;
const FILE_MAP_READ: u32 = 0x04;
const ERROR_IO_PENDING: i32 = 997;
const WAIT_OBJECT_0: u32 = 0;
const SHARE_EVERYTHING: u32 = 7;

/// `OVERLAPPED`, as `DeviceIoControl` takes it.
#[repr(C)]
struct Overlapped {
    internal: usize,
    internal_high: usize,
    offset: u64,
    event: *mut c_void,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn CreateEventW(
        attributes: *const c_void,
        manual: i32,
        set: i32,
        name: *const u16,
    ) -> *mut c_void;
    fn CreateFileMappingW(
        file: *mut c_void,
        attributes: *const c_void,
        protect: u32,
        size_high: u32,
        size_low: u32,
        name: *const u16,
    ) -> *mut c_void;
    fn DeviceIoControl(
        handle: *mut c_void,
        code: u32,
        input: *const c_void,
        input_size: u32,
        output: *mut c_void,
        output_size: u32,
        returned: *mut u32,
        overlapped: *mut Overlapped,
    ) -> i32;
    fn MapViewOfFile(
        mapping: *mut c_void,
        access: u32,
        offset_high: u32,
        offset_low: u32,
        size: usize,
    ) -> *mut c_void;
    fn UnmapViewOfFile(view: *const c_void) -> i32;
    fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
}

/// What the holder keeps. The raw pointers are used by one thread at a time: made here, then moved
/// whole to the thread that lets go.
struct Held {
    file: File,
    view: *mut c_void,
    event: *mut c_void,
    /// The system writes here while the request is pending, so it stays where it is.
    _overlapped: Box<Overlapped>,
}

// SAFETY: the pointers name a mapped view and an event of this process, which any thread may use,
// and one thread owns them at a time.
unsafe impl Send for Held {}

impl Held {
    /// Whether the oplock is broken within `wait`: somebody has opened the file.
    fn is_asked_for(&self, wait: Duration) -> bool {
        // SAFETY: the event is open until `let_go`.
        unsafe { WaitForSingleObject(self.event, wait.as_millis() as u32) == WAIT_OBJECT_0 }
    }

    /// Ends the hold: the view first, then the file, whose close answers the oplock's break and so
    /// lets the open that broke it go on.
    fn let_go(self) {
        // SAFETY: the view was mapped by `try_hold` and is unmapped once. The event is closed after
        // the file, whose close ends the request that names it.
        unsafe { UnmapViewOfFile(self.view) };
        drop(self.file);
        // SAFETY: as above.
        unsafe {
            WaitForSingleObject(self.event, 10_000);
            CloseHandle(self.event);
        }
    }
}

/// One try at the hold. `None` when the oplock is not granted, since something else, such as the
/// scanner itself, has the file open.
fn try_hold(path: &Path) -> Option<Held> {
    let file = OpenOptions::new()
        .read(true)
        .share_mode(SHARE_EVERYTHING)
        .custom_flags(FILE_FLAG_OVERLAPPED)
        .open(path)
        .expect("The file opens for reading");
    // SAFETY: the file's handle is open for each call, every pointer is null or outlives its call,
    // and `overlapped` is boxed and kept until the request has ended.
    unsafe {
        let mapping = CreateFileMappingW(
            file.as_raw_handle(),
            std::ptr::null(),
            PAGE_READONLY | SEC_IMAGE_NO_EXECUTE,
            0,
            0,
            std::ptr::null(),
        );
        assert!(!mapping.is_null(), "The file maps as a program image");
        let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
        CloseHandle(mapping);
        assert!(!view.is_null(), "The image has a view");
        let event = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
        assert!(!event.is_null(), "An event is made");
        let mut overlapped = Box::new(Overlapped {
            internal: 0,
            internal_high: 0,
            offset: 0,
            event,
        });
        let answered = DeviceIoControl(
            file.as_raw_handle(),
            FSCTL_REQUEST_OPLOCK_LEVEL_1,
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            &raw mut *overlapped,
        );
        let code = std::io::Error::last_os_error().raw_os_error();
        if answered == 0 && code == Some(ERROR_IO_PENDING) {
            return Some(Held {
                file,
                view,
                event,
                _overlapped: overlapped,
            });
        }
        UnmapViewOfFile(view);
        CloseHandle(event);
        None
    }
}

/// Puts a program at `path` and holds it. The hold ends `stays` after the file is first opened, and
/// that open waits as long; or it ends after 60 seconds. Before it returns, a plain rename over the
/// file is shown to be refused with Windows error 5, and the hold to be still there.
///
/// The thread's answer is whether it was an open that ended the hold.
pub fn hold_until_opened(path: &Path, stays: Duration) -> JoinHandle<bool> {
    let spare = path.with_file_name("spare.txt");
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        // A program image, since only one maps as an image. A copy each time: a hold that the
        // scanner opened too early is started again on a new file.
        fs::copy(std::env::current_exe().unwrap(), path).expect("A program is at the path");
        if let Some(held) = try_hold(path) {
            fs::write(&spare, b"spare").unwrap();
            let refused = fs::rename(&spare, path).map_err(|e| e.raw_os_error());
            if refused == Err(Some(5)) && !held.is_asked_for(Duration::ZERO) {
                fs::remove_file(&spare).unwrap();
                return std::thread::spawn(move || {
                    let asked = held.is_asked_for(Duration::from_secs(60));
                    std::thread::sleep(stays);
                    held.let_go();
                    asked
                });
            }
            held.let_go();
        }
        assert!(
            Instant::now() < end,
            "No hold of the file could be made in 60 seconds"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}
