//! Which step of a key's or a certificate's making failed, and the system's own error number where the
//! system gave one (docs/decisions.md, D252 A12).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. **The text MUST be agentspace's words and that
//! number alone**: never the system's words, a path or a name. agentspace-state says a number in the
//! same form, and depends on this crate, so the form is here too.

use std::fmt;
use std::io;

pub(crate) const KEY_FILE_MADE: &str = "the private key's file could not be made";
pub(crate) const KEY_RULES: &str = "the private key's access rules could not be verified";
pub(crate) const KEY_WRITTEN: &str = "the private key could not be written";
pub(crate) const KEY_READ_BACK: &str = "the private key could not be read back";
pub(crate) const PUBLIC_READ: &str = "the public key could not be read";
pub(crate) const PUBLIC_WRITTEN: &str = "the public key could not be written";
pub(crate) const CERT_SIGNED: &str = "the certificate could not be signed";
pub(crate) const CERT_WRITTEN: &str = "the certificate could not be written";
pub(crate) const CERT_MOVED: &str = "the certificate could not be moved into place";
pub(crate) const PAIR_MADE: &str = "the key pair could not be made";
pub(crate) const END_IN_RANGE: &str = "the certificate's end is out of range";

/// A step that failed, and the system's error number where the system gave one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Failed {
    step: &'static str,
    code: Option<u32>,
}

impl Failed {
    /// `step`, which failed with no number of the system's.
    pub(crate) fn at(step: &'static str) -> Failed {
        Failed { step, code: None }
    }

    /// `step`, which failed with the system's error `e`.
    pub(crate) fn with(step: &'static str, e: &io::Error) -> Failed {
        Failed {
            step,
            code: e.raw_os_error().map(i32::cast_unsigned),
        }
    }

    /// `message` with this put before its first full stop: `<why>: Windows error 5. <the rest>`.
    pub(crate) fn within(self, message: &str) -> String {
        match message.split_once('.') {
            Some((first, rest)) => format!("{first}: {self}.{rest}"),
            None => format!("{message}: {self}"),
        }
    }
}

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.step)?;
        match self.code {
            Some(code) if cfg!(windows) => write!(f, ": Windows error {code}"),
            Some(code) => write!(f, ": error {code}"),
            None => Ok(()),
        }
    }
}

/// Why a key was not made: the step, and whether it is one that keeps the private key from other users,
/// which has a message of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NotMade {
    pub(crate) unprotected: bool,
    pub(crate) why: Failed,
}

impl NotMade {
    /// A failure of a step that keeps the private key from other users.
    pub(crate) fn unprotected(why: Failed) -> NotMade {
        NotMade {
            unprotected: true,
            why,
        }
    }
}

impl From<Failed> for NotMade {
    fn from(why: Failed) -> NotMade {
        NotMade {
            unprotected: false,
            why,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_goes_before_the_first_full_stop_with_its_number() {
        let e = io::Error::from_raw_os_error(5);
        assert_eq!(
            Failed::with(CERT_WRITTEN, &e)
                .within("It was not done. Nothing was changed; try again."),
            if cfg!(windows) {
                "It was not done: the certificate could not be written: Windows error 5. Nothing was changed; try again."
            } else {
                "It was not done: the certificate could not be written: error 5. Nothing was changed; try again."
            }
        );
        // No number, and none of the text of an error that has none.
        for why in [
            Failed::at(CERT_SIGNED),
            Failed::with(CERT_SIGNED, &io::Error::other("made up")),
        ] {
            assert_eq!(
                why.within("It was not done."),
                "It was not done: the certificate could not be signed."
            );
        }
    }
}
