//! A file that another program has open for the moment (docs/state.md, "Replacing a file"; #0681).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **Every ssh that starts on the laptop reads every file that `Include agentspace.d/*` names**, and
//! Windows' OpenSSH shares them for reading and writing and not for deleting. So an alias file, or a key
//! that an ended ssh still holds, cannot be deleted or replaced at that moment, whichever project the ssh
//! is for. A delete or a replace that fails for it MUST be tried again ([`while_held`]).
//!
//! **One command waits 10 seconds for such files at the most, over all of them.** It holds the lease state
//! lock meanwhile, which another command waits 30 seconds for, so a wait for each file could add up past
//! that. The time is counted for each thread, since a command deletes and moves its files on one. **It
//! never begins again, so a program that lives on MUST NOT call these**: the keeper runs the lease CLI and
//! the operator as programs of their own.

use std::cell::Cell;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

/// The time between two tries.
const RETRY_EVERY: Duration = Duration::from_millis(20);
/// How long a thread waits, over all of the files that it finds held.
const AT_MOST: Duration = Duration::from_secs(10);

thread_local! {
    /// How long this thread has waited so far.
    static WAITED: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}

/// Calls `act` until it succeeds, fails for a cause that `passes` does not name, or this thread has waited
/// for 10 seconds in all. After that each call is tried once.
pub fn while_held<T>(
    passes: impl Fn(&io::Error) -> bool,
    act: impl FnMut() -> io::Result<T>,
) -> io::Result<T> {
    WAITED.with(|waited| try_again(waited, AT_MOST, passes, act))
}

/// How long this thread has waited for files that were held, for a caller that measures its own time.
pub fn waited() -> Duration {
    WAITED.get()
}

fn try_again<T>(
    waited: &Cell<Duration>,
    at_most: Duration,
    passes: impl Fn(&io::Error) -> bool,
    mut act: impl FnMut() -> io::Result<T>,
) -> io::Result<T> {
    let (began, before) = (Instant::now(), waited.get());
    loop {
        match act() {
            Err(e) if passes(&e) => {
                let left = at_most.saturating_sub(before + began.elapsed());
                if left.is_zero() {
                    return Err(e);
                }
                std::thread::sleep(RETRY_EVERY.min(left));
                waited.set(before + began.elapsed());
            }
            done => return done,
        }
    }
}

/// [`while_held`] for a file that is its caller's: `mine` is asked again before each try after the first,
/// since a person or another program can write to a file that is open. `None` when it is the caller's no more.
pub(crate) fn while_mine<T>(
    passes: impl Fn(&io::Error) -> bool,
    mine: impl Fn() -> bool,
    mut act: impl FnMut() -> io::Result<T>,
) -> io::Result<Option<T>> {
    let mut first = true;
    while_held(passes, || {
        if !std::mem::take(&mut first) && !mine() {
            return Ok(None);
        }
        act().map(Some)
    })
}

/// Whether a delete failed only because another program has the file open: a sharing violation (Windows
/// error 32) or a lock violation (33). On any other system no delete fails for that.
pub fn is_held(e: &io::Error) -> bool {
    cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33))
}

/// Whether a rename onto `dest` failed for that: [`is_held`], or access denied (5) when `dest` is a file
/// that can be written to, which Windows says of one that is open too.
pub(crate) fn is_replace_held(e: &io::Error, dest: &Path) -> bool {
    is_held(e)
        || (cfg!(windows)
            && e.raw_os_error() == Some(5)
            && std::fs::symlink_metadata(dest)
                .is_ok_and(|m| m.file_type().is_file() && !m.permissions().readonly()))
}

/// `why`, and the system's error number where there is one: `<why>: Windows error 32`. Never the system's
/// words or a path.
pub fn numbered(why: &str, e: &io::Error) -> String {
    match e.raw_os_error().map(i32::cast_unsigned) {
        Some(code) if cfg!(windows) => format!("{why}: Windows error {code}"),
        Some(code) => format!("{why}: error {code}"),
        None => why.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held() -> io::Error {
        io::Error::from_raw_os_error(32)
    }

    const LONG: Duration = Duration::from_secs(60);

    #[test]
    fn a_cause_that_passes_is_tried_again_and_any_other_ends_it_at_once() {
        let mut tries = 0;
        let waited = Cell::new(Duration::ZERO);
        let done = try_again(
            &waited,
            LONG,
            |_| true,
            || {
                tries += 1;
                if tries < 4 { Err(held()) } else { Ok(tries) }
            },
        );
        assert_eq!(done.unwrap(), 4);
        assert!(waited.get() >= RETRY_EVERY * 3);

        let mut tries = 0;
        let waited = Cell::new(Duration::ZERO);
        let ended: io::Result<()> = try_again(
            &waited,
            LONG,
            |_| false,
            || {
                tries += 1;
                Err(held())
            },
        );
        assert_eq!((ended.unwrap_err().raw_os_error(), tries), (Some(32), 1));
        assert_eq!(waited.get(), Duration::ZERO);
    }

    #[test]
    fn all_that_a_thread_waits_for_shares_one_time() {
        let at_most = Duration::from_millis(100);
        let waited = Cell::new(Duration::ZERO);
        let mut tries = 0;
        let mut refused = || -> io::Result<()> {
            tries += 1;
            Err(held())
        };
        assert!(try_again(&waited, at_most, |_| true, &mut refused).is_err());
        assert!(waited.get() >= at_most);
        // The time is used up, so the next is tried once.
        assert!(try_again(&waited, at_most, |_| true, &mut refused).is_err());
        let first = tries;
        assert!(
            try_again(&waited, at_most, |_| true, &mut || {
                tries += 1;
                Err::<(), _>(held())
            })
            .is_err()
        );
        assert_eq!(tries, first + 1);
    }

    #[test]
    fn a_file_that_is_its_callers_no_more_is_left() {
        let (mut acts, asked) = (0, Cell::new(0));
        let left: io::Result<Option<()>> = while_mine(
            |_| true,
            || {
                asked.set(asked.get() + 1);
                asked.get() < 3
            },
            || {
                acts += 1;
                Err(held())
            },
        );
        assert_eq!(left.unwrap(), None);
        // The first act asks nothing: its caller has just looked.
        assert_eq!((acts, asked.get()), (3, 3));
    }

    #[test]
    fn the_number_is_said_and_never_the_systems_words() {
        let system = if cfg!(windows) {
            "Windows error"
        } else {
            "error"
        };
        assert_eq!(
            numbered("it stayed", &held()),
            format!("it stayed: {system} 32")
        );
        assert_eq!(
            numbered("it stayed", &io::Error::other("made up")),
            "it stayed"
        );
    }

    #[test]
    fn only_windows_refuses_a_file_that_is_open() {
        for (code, is) in [(32, true), (33, true), (5, false), (2, false)] {
            let e = io::Error::from_raw_os_error(code);
            assert_eq!(is_held(&e), is && cfg!(windows), "{code}");
        }
        let gone = Path::new("no such file here");
        assert!(!is_replace_held(&io::Error::from_raw_os_error(5), gone));
    }
}
