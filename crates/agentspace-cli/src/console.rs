//! Whether the program is at a console: its stdin and its stderr are both one (lease-api.md, Output and
//! `agentspace project create`; D191 P6, D249 W6). Only this module and `disk` use `unsafe`.

#![warn(unused_results)]

/// Whether stdin and stderr are both a console: `GetConsoleMode` answers for each handle. An msys
/// pipe, which `IsTerminal` takes for a terminal, is none, since its echo cannot be turned off.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "Rust's own `IsTerminal` takes an msys pipe for a console, so Windows is asked"
)]
pub fn is_present() -> bool {
    use std::os::windows::io::{AsRawHandle, RawHandle};
    use windows_sys::Win32::System::Console::GetConsoleMode;
    let is_console = |handle: RawHandle| {
        let mut mode = 0;
        // SAFETY: the call reads the handle's mode into a valid local, and fails for a handle that
        // is no console, a missing one included.
        unsafe { GetConsoleMode(handle, &mut mode) != 0 }
    };
    is_console(std::io::stdin().as_raw_handle()) && is_console(std::io::stderr().as_raw_handle())
}

/// Whether stdin and stderr are both a terminal.
#[cfg(not(windows))]
pub fn is_present() -> bool {
    use std::io::IsTerminal;
    std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}
