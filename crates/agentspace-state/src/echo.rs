//! A console's echo, off while a secret is typed into it (docs/operator.md, github-token, step 3).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **A secret MUST NOT be read while the console shows it**, so nothing is read when the system
//!   does not take the echo away.
//! - **The console's mode is put back on every path of the program**, a panic's included, and a caller
//!   is told when the system did not do it. Ctrl+C ends the program before it can.
//!
//! What it does to the console goes through [`StdinConsole`], so that a test can stand in for one that
//! refuses.

/// `ENABLE_ECHO_INPUT`: the console shows what is typed.
const ECHO_INPUT: u32 = 0x4;

/// The console that stdin may be.
pub trait StdinConsole {
    /// Its input mode, or `None` when stdin is a pipe, a file or anything else that is no console.
    fn mode(&self) -> Option<u32>;
    /// Sets its input mode, and gives whether the system did it.
    fn set_mode(&self, mode: u32) -> bool;
}

/// The process's own stdin. Off Windows it is never taken for a console.
pub struct SystemConsole;

#[cfg(windows)]
impl StdinConsole for SystemConsole {
    fn mode(&self) -> Option<u32> {
        crate::github_windows::stdin_console_mode()
    }
    fn set_mode(&self, mode: u32) -> bool {
        crate::github_windows::set_stdin_console_mode(mode)
    }
}

#[cfg(not(windows))]
impl StdinConsole for SystemConsole {
    fn mode(&self) -> Option<u32> {
        None
    }
    fn set_mode(&self, _: u32) -> bool {
        false
    }
}

/// The system did not take the echo away, so nothing was read.
#[derive(Debug, PartialEq)]
pub struct EchoStays;

/// What was read with the echo off.
#[derive(Debug, PartialEq)]
pub struct Unseen<T> {
    /// What `read` gave.
    pub read: T,
    /// Whether the console's mode is as it was. If not, it goes on hiding what is typed.
    pub put_back: bool,
}

/// Puts the console's mode back when it drops, unless that was done.
struct PutBack<'a> {
    console: &'a dyn StdinConsole,
    mode: u32,
    done: bool,
}

impl PutBack<'_> {
    fn now(&mut self) -> bool {
        self.done = true;
        self.console.set_mode(self.mode)
    }
}

impl Drop for PutBack<'_> {
    fn drop(&mut self) {
        if !self.done {
            // After a panic, or a refusal that is told already: nobody is left to tell.
            let _ = self.now();
        }
    }
}

/// Runs `read` with the console's echo off, and puts the console's mode back. When stdin is no
/// console, `read` runs as it is. When the echo cannot be taken away, `read` MUST NOT run.
pub fn with_stdin_echo_off<T>(
    console: &dyn StdinConsole,
    read: impl FnOnce() -> T,
) -> Result<Unseen<T>, EchoStays> {
    let Some(mode) = console.mode() else {
        return Ok(Unseen {
            read: read(),
            put_back: true,
        });
    };
    // Before the change, since Windows can change a mode and still say that it failed.
    let mut restore = PutBack {
        console,
        mode,
        done: false,
    };
    // Asked again too, so that a console that says yes and goes on showing it is told from one that did it.
    if !console.set_mode(mode & !ECHO_INPUT) || console.mode().is_none_or(|m| m & ECHO_INPUT != 0) {
        return Err(EchoStays);
    }
    let read = read();
    Ok(Unseen {
        read,
        put_back: restore.now(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::panic::{AssertUnwindSafe, catch_unwind};

    #[cfg(windows)]
    #[test]
    fn the_echo_bit_is_windows_own() {
        assert_eq!(
            ECHO_INPUT,
            windows_sys::Win32::System::Console::ENABLE_ECHO_INPUT
        );
    }

    /// A console whose mode is 7, with the echo on, that refuses to set the modes in `refused`.
    struct Console {
        mode: Cell<Option<u32>>,
        refused: &'static [u32],
        asked: RefCell<Vec<u32>>,
    }

    fn console(refused: &'static [u32]) -> Console {
        Console {
            mode: Cell::new(Some(7)),
            refused,
            asked: RefCell::default(),
        }
    }

    impl StdinConsole for Console {
        fn mode(&self) -> Option<u32> {
            self.mode.get()
        }
        fn set_mode(&self, mode: u32) -> bool {
            self.asked.borrow_mut().push(mode);
            let done = !self.refused.contains(&mode);
            if done {
                self.mode.set(Some(mode));
            }
            done
        }
    }

    #[test]
    fn the_echo_alone_is_off_while_it_is_read_and_the_mode_is_put_back() {
        let console = console(&[]);
        let read = with_stdin_echo_off(&console, || console.mode());
        assert_eq!(
            read,
            Ok(Unseen {
                read: Some(3),
                put_back: true
            })
        );
        assert_eq!(console.mode(), Some(7));
        assert_eq!(*console.asked.borrow(), [3, 7]);
    }

    #[test]
    fn nothing_is_read_when_the_echo_stays() {
        let console = console(&[3]);
        let read = with_stdin_echo_off(&console, || panic!("It was read"));
        assert_eq!(read, Err::<Unseen<()>, _>(EchoStays));
        assert_eq!(console.mode(), Some(7));
    }

    /// One that says yes to every mode, and stays as it is.
    struct Deaf;

    impl StdinConsole for Deaf {
        fn mode(&self) -> Option<u32> {
            Some(7)
        }
        fn set_mode(&self, _: u32) -> bool {
            true
        }
    }

    #[test]
    fn a_console_that_says_yes_and_goes_on_showing_it_is_not_believed() {
        let read = with_stdin_echo_off(&Deaf, || panic!("It was read"));
        assert_eq!(read, Err::<Unseen<()>, _>(EchoStays));
    }

    #[test]
    fn a_mode_that_is_not_put_back_is_told_and_what_was_read_is_kept() {
        let console = console(&[7]);
        assert_eq!(
            with_stdin_echo_off(&console, || "typed"),
            Ok(Unseen {
                read: "typed",
                put_back: false
            })
        );
        assert_eq!(*console.asked.borrow(), [3, 7], "It was tried once");
    }

    #[test]
    fn a_panic_puts_the_mode_back() {
        let console = console(&[]);
        let read = catch_unwind(AssertUnwindSafe(|| {
            with_stdin_echo_off(&console, || {
                assert_eq!(console.mode(), Some(3));
                panic!("planted")
            })
        }));
        assert!(read.is_err());
        assert_eq!(console.mode(), Some(7));
    }

    #[test]
    fn no_console_is_read_as_it_is_and_never_set() {
        let console = console(&[]);
        console.mode.set(None);
        assert_eq!(
            with_stdin_echo_off(&console, || 5),
            Ok(Unseen {
                read: 5,
                put_back: true
            })
        );
        assert!(console.asked.borrow().is_empty());
    }
}
