//! The one module of this crate that calls Windows, and so the only one with `unsafe` code.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **Every program this crate starts MUST be started while a
//! [`NoErrorBoxes`](crate::win::NoErrorBoxes) lives on the starting thread** (#0191; the
//! architect's ruling for E0.10-T02-S04, option B). `CreateProcessW`, handed a file named `.exe`
//! that holds no PE image, takes it for an MS-DOS or 16-bit program, which 64-bit Windows cannot
//! run. On a thread whose error mode lacks `SEM_FAILCRITICALERRORS`, Windows then puts a modal
//! "Unsupported 16-Bit Application" dialog on the desktop and the start waits for a person to press
//! OK. With the bit set, the start fails at once with error 216
//! (`ERROR_EXE_MACHINE_TYPE_MISMATCH`), which the caller answers as a program that cannot be run.
//!
//! **Every program this crate starts MUST have Windows' execution-speed power throttling turned off
//! right after its start, before the caller waits for it** (D161 P1;
//! [`unthrottle`](crate::win::unthrottle)). A process tree that no foreground app owns, such as the
//! detached provisioning run that WMI's `Win32_Process.Create` makes, runs throttled: `aws
//! --version` took 1.71 to 2.02 s there against 0.38 to 0.43 s by hand, and 0.36 to 0.51 s with
//! throttling turned off on the child. The state is not inherited, so each process is set on its
//! own. A failure to set it MUST be ignored silently.

#![warn(unused_results)]

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Diagnostics::Debug::{
    GetThreadErrorMode, SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX, SetThreadErrorMode,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetProcessInformation, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
    ProcessPowerThrottling, SetProcessInformation,
};

/// The size of the throttling state, as the calls take it.
#[expect(
    clippy::cast_possible_truncation,
    reason = "Windows defines the struct: three numbers of 4 bytes"
)]
const STATE_SIZE: u32 = std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32;

/// Turns execution-speed throttling off for the process `process` names: the bit is taken under
/// the process's own control (`ControlMask`) and set clear (`StateMask` 0), so Windows never runs
/// it throttled for want of a foreground owner. A call that fails changes nothing and says
/// nothing: the process runs as it would have.
pub(crate) fn unthrottle(process: HANDLE) {
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: 0,
    };
    // SAFETY: `state` is the struct the class names, its size is given, and it outlives the call;
    // `process` is a handle its caller holds open, or this process's pseudo handle. The result is
    // ignored on purpose (D161 P1).
    let _ = unsafe {
        SetProcessInformation(
            process,
            ProcessPowerThrottling,
            (&raw const state).cast(),
            STATE_SIZE,
        )
    };
}

/// [`unthrottle`] for this process.
pub(crate) fn unthrottle_current() {
    // SAFETY: `GetCurrentProcess` takes nothing and returns a pseudo handle that needs no close.
    unthrottle(unsafe { GetCurrentProcess() });
}

/// The execution-speed throttling state of the process `process` names, as its `ControlMask` and
/// `StateMask`, or `None` when it cannot be read.
pub(crate) fn throttling(process: HANDLE) -> Option<(u32, u32)> {
    let mut state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: 0,
        StateMask: 0,
    };
    // SAFETY: `state` is the struct the class names, its size is given, and it outlives the call;
    // `process` is a handle its caller holds open.
    let ok = unsafe {
        GetProcessInformation(
            process,
            ProcessPowerThrottling,
            (&raw mut state).cast(),
            STATE_SIZE,
        )
    };
    (ok != 0).then_some((state.ControlMask, state.StateMask))
}

/// [`throttling`] of this process.
pub(crate) fn throttling_current() -> Option<(u32, u32)> {
    // SAFETY: `GetCurrentProcess` takes nothing and returns a pseudo handle that needs no close.
    throttling(unsafe { GetCurrentProcess() })
}

/// The bits a start runs under: no critical-error message box, and no message box when a file
/// cannot be found or opened.
pub(crate) const QUIET: u32 = SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX;

/// Windows' error message boxes, off for the calling thread while this lives: its error mode
/// gains [`QUIET`]'s bits, and is put back as it was when this drops, however the start ended. A
/// mode that cannot be set leaves the thread as it was, and the start goes ahead.
pub(crate) struct NoErrorBoxes {
    old: Option<u32>,
}

impl NoErrorBoxes {
    pub(crate) fn new() -> NoErrorBoxes {
        let mut old = 0u32;
        // SAFETY: reads and sets this thread's own error mode; the out-parameter is a local.
        let ok = unsafe { SetThreadErrorMode(GetThreadErrorMode() | QUIET, &mut old) };
        NoErrorBoxes {
            old: (ok != 0).then_some(old),
        }
    }
}

impl Drop for NoErrorBoxes {
    fn drop(&mut self) {
        if let Some(old) = self.old {
            // SAFETY: sets this thread's own error mode back; no old mode is asked for. The mode
            // is the one that Windows gave, so it takes it back.
            let _ = unsafe { SetThreadErrorMode(old, std::ptr::null_mut()) };
        }
    }
}

/// This thread's error mode.
#[cfg(test)]
pub(crate) fn thread_error_mode() -> u32 {
    // SAFETY: reads this thread's own error mode.
    unsafe { GetThreadErrorMode() }
}

/// Sets this thread's error mode to `mode`.
#[cfg(test)]
pub(crate) fn set_thread_error_mode(mode: u32) {
    // SAFETY: sets this thread's own error mode; no old mode is asked for. A mode that is not set
    // fails the test that reads it.
    let _ = unsafe { SetThreadErrorMode(mode, std::ptr::null_mut()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_reads_unthrottled_once_it_is_set() {
        unthrottle_current();
        let (control, state) = throttling_current().expect("The state reads");
        assert_ne!(control & PROCESS_POWER_THROTTLING_EXECUTION_SPEED, 0);
        assert_eq!(state & PROCESS_POWER_THROTTLING_EXECUTION_SPEED, 0);
    }

    #[test]
    fn the_quiet_bits_hold_while_it_lives_and_the_old_mode_comes_back_after() {
        // Run on a fresh thread, so no other test's mode is touched.
        std::thread::spawn(|| {
            set_thread_error_mode(0);
            {
                let _quiet = NoErrorBoxes::new();
                assert_eq!(thread_error_mode() & QUIET, QUIET);
            }
            assert_eq!(thread_error_mode(), 0);
            set_thread_error_mode(SEM_FAILCRITICALERRORS);
            {
                let _quiet = NoErrorBoxes::new();
                assert_eq!(thread_error_mode() & QUIET, QUIET);
            }
            assert_eq!(thread_error_mode(), SEM_FAILCRITICALERRORS);
        })
        .join()
        .unwrap();
    }
}
