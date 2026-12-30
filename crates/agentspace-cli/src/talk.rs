//! What `create` says and asks before it makes a lease: the line that gives how it read the request, and
//! its question (lease-api.md, Output; D249 W5, W6).
//!
//! RFC 2119 keywords; the capitals are load-bearing. A run writes through its world's [`Talk`], as it goes,
//! since the line MUST be out before anything waits. Only `main_with` gives [`Console`], which is the
//! process's own streams, and **a test MUST give a stand-in**, so that none reads a real terminal.

use std::io::{BufRead, Write};

/// Where a run says a line while it is under way, and asks.
pub trait Talk {
    /// Writes `text` as it is and flushes it. An error is a text that MAY not have been seen.
    fn say(&self, text: &str) -> std::io::Result<()>;
    /// Whether somebody can be asked: stdin and stderr are both a console.
    fn at_console(&self) -> bool;
    /// Reads one line, waiting for it. `None` at the end of the input and for a read that failed.
    fn answer(&self) -> Option<String>;
}

/// The process's own stderr and stdin.
pub(crate) struct Console;

impl Talk for Console {
    fn say(&self, text: &str) -> std::io::Result<()> {
        let mut stderr = std::io::stderr().lock();
        stderr.write_all(text.as_bytes())?;
        stderr.flush()
    }

    fn at_console(&self) -> bool {
        crate::console::is_present()
    }

    fn answer(&self) -> Option<String> {
        one_line(&mut std::io::stdin().lock())
    }
}

/// The next line of `input`, or `None` at its end and for one that cannot be read, text that is not UTF-8
/// included.
fn one_line(input: &mut dyn BufRead) -> Option<String> {
    let mut line = String::new();
    match input.read_line(&mut line) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(line),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One line is read and no more, an empty line is one, and the end of the input is none (D249 W6). No real
    /// stdin is read.
    #[test]
    fn one_line_is_read_and_the_end_of_the_input_is_none() {
        let mut input = "yes\r\n\nno".as_bytes();
        assert_eq!(one_line(&mut input).as_deref(), Some("yes\r\n"));
        assert_eq!(one_line(&mut input).as_deref(), Some("\n"));
        assert_eq!(one_line(&mut input).as_deref(), Some("no"));
        assert_eq!(one_line(&mut input), None);
        assert_eq!(one_line(&mut &b"\xff\n"[..]), None);
    }
}
