//! Only the guard writes the disk words, always under guard.lock. The
//! keeper writes other words. Each writer appends whole lines in one write.

use std::collections::BTreeMap;
use std::io;

use agentspace_hosts::HostKey;
use agentspace_state::{format_time, parse_time};

use crate::Input;
use crate::log::{append, reason};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Word {
    Ending,
    Disks,
}

impl Word {
    fn text(self) -> &'static str {
        match self {
            Self::Ending => "ending",
            Self::Disks => "disks",
        }
    }
}

type Open = BTreeMap<(String, Word), i64>;

/// Read just the identity and end of each open disk notice. No reason
/// from the log is copied into a new line.
fn parse(line: &str) -> Option<((String, Word), i64, bool)> {
    let mut fields = line.splitn(7, ' ');
    parse_time(fields.next()?)?;
    let word = match fields.next()? {
        "ending" => Word::Ending,
        "disks" => Word::Disks,
        _ => return None,
    };
    let begun = match fields.next()? {
        "begun" => true,
        "over" => false,
        _ => return None,
    };
    let end = parse_time(fields.next()?.strip_prefix("end=")?)?;
    let project = fields.next()?.strip_prefix("project=")?;
    let host = fields.next()?.strip_prefix("host=")?;
    let why = fields.next()?.strip_prefix("reason=")?;
    (HostKey::parse_host_name(host)?.project == project && !why.is_empty())
        .then(|| ((host.to_string(), word), end, begun))
}

pub(super) struct Notices<'a> {
    input: Input<'a>,
    open: Open,
    torn: bool,
}

impl<'a> Notices<'a> {
    pub(super) fn read(input: Input<'a>) -> io::Result<Self> {
        let bytes = match std::fs::read(input.state_dir.join("attention.log")) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        let mut open = Open::new();
        for line in bytes.split_inclusive(|b| *b == b'\n') {
            if let Some((key, end, begun)) = line
                .strip_suffix(b"\n")
                .and_then(|s| std::str::from_utf8(s).ok())
                .and_then(parse)
            {
                if begun {
                    open.insert(key, end);
                } else if open.get(&key) == Some(&end) {
                    open.remove(&key);
                }
            }
        }
        Ok(Self {
            input,
            open,
            torn: !bytes.is_empty() && !bytes.ends_with(b"\n"),
        })
    }

    /// A pending request can hide a deadline for one pass. Only a
    /// known change or the passage of that deadline closes the notice.
    pub(super) fn uncertain(&mut self, host: &HostKey) {
        let key = (host.host_name(), Word::Ending);
        if self.open.get(&key).is_some_and(|end| *end > self.input.now) {
            self.open.remove(&key);
        }
    }

    /// Claim a matching notice. A changed end closes the old one before
    /// the new one opens, even if both are within the two-hour window.
    pub(super) fn already(&mut self, host: &HostKey, word: Word, end: i64) -> io::Result<bool> {
        let Some(old) = self.open.remove(&(host.host_name(), word)) else {
            return Ok(false);
        };
        if old == end {
            return Ok(true);
        }
        self.write(host, word, old, "over", "The end moved.")?;
        Ok(false)
    }

    pub(super) fn begin(
        &mut self,
        host: &HostKey,
        word: Word,
        end: i64,
        why: &str,
    ) -> io::Result<()> {
        self.write(host, word, end, "begun", why)
    }

    /// Everything still open has passed, moved or left the registry.
    pub(super) fn finish(mut self) -> io::Result<()> {
        for ((name, word), end) in std::mem::take(&mut self.open) {
            if let Some(host) = HostKey::parse_host_name(&name) {
                self.write(&host, word, end, "over", "The end passed or changed.")?;
            }
        }
        Ok(())
    }

    fn write(
        &mut self,
        host: &HostKey,
        word: Word,
        end: i64,
        event: &str,
        why: &str,
    ) -> io::Result<()> {
        let line = format!(
            "{}{} {} {event} end={} project={} host={} reason={}\n",
            if self.torn { "\n" } else { "" },
            format_time(self.input.now),
            word.text(),
            format_time(end),
            host.project,
            host.host_name(),
            reason(why)
        );
        append(
            &self.input.ctx.home,
            &self.input.state_dir.join("attention.log"),
            line.as_bytes(),
        )?;
        self.torn = false;
        Ok(())
    }
}
