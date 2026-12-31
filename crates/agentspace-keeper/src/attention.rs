//! `attention.log`: what needs a look, one line when a thing begins and one when it is over
//! (docs/keeper.md, The attention log; D252 A19).
//!
//! RFC 2119 keywords in this file's comments, and the capitals are load-bearing.
//!
//! **This module keeps what has been said; `idle` and `waiting` decide what is to be said**, each for
//! its own words, on its own thread. The log is the only record of it, so a new keeper reads there what
//! the one before it said, and neither says a thing twice.
//!
//! **A line MUST be counted as said only once it is written whole.** One that could not be written is
//! tried again when its thing is next looked at, for as long as it still holds.
//!
//! **What a line MUST NOT hold:** a path, an alias or an ID of AWS's.

use crate::idle::{append, stamped};
use crate::log::reason_text;
use agentspace_keeper_api::Clock;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

/// The log, in the keeper's state folder.
pub(crate) const ATTENTION_LOG: &str = "attention.log";
/// How long a thing holds before it is said.
pub const ATTENTION_AFTER: Duration = Duration::from_secs(900);

/// What a line is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Word {
    /// A lease has been `pending` for [`ATTENTION_AFTER`].
    Waiting,
    /// A host with a live lease could not be read for as long.
    Unreadable,
    /// A host with a `ready` lease has run for as long with no board connection.
    NoBoard,
}

impl Word {
    fn text(self) -> &'static str {
        match self {
            Word::Waiting => "waiting",
            Word::Unreadable => "unreadable",
            Word::NoBoard => "no-board",
        }
    }

    fn of(text: &str) -> Option<Word> {
        [Word::Waiting, Word::Unreadable, Word::NoBoard]
            .into_iter()
            .find(|w| w.text() == text)
    }
}

/// One thing that is said to begin, and later to be over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Thing {
    pub word: Word,
    pub lease: String,
    pub project: String,
    /// The host's name (keeper.md, A host's key and name).
    pub host: String,
}

impl Thing {
    /// What the thing is known by among those of its word: a waiting lease by its ID, and the other
    /// two by their host, whichever of its leases the line names.
    pub(crate) fn key(&self) -> &str {
        match self.word {
            Word::Waiting => &self.lease,
            Word::Unreadable | Word::NoBoard => &self.host,
        }
    }

    /// The line, without its time: `<word> begun|over lease=<id> project=<project> host=<host name>
    /// reason=<reason>`.
    fn text(&self, event: &str, reason: &str) -> String {
        format!(
            "{} {event} lease={} project={} host={} reason={}",
            self.word.text(),
            self.lease,
            self.project,
            self.host,
            reason_text(reason)
        )
    }
}

const BEGUN: &str = "begun";
const OVER: &str = "over";

/// The thing a line of the log names, and whether the line says that it began. `None` for a line that is
/// not of the form.
fn parse(line: &str) -> Option<(Thing, bool)> {
    let (time, rest) = line.split_once(' ')?;
    let _ = agentspace_state::parse_time(time)?;
    let (word, rest) = rest.split_once(' ')?;
    let (event, rest) = rest.split_once(' ')?;
    let begun = match event {
        BEGUN => true,
        OVER => false,
        _ => return None,
    };
    let (lease, rest) = rest.strip_prefix("lease=")?.split_once(' ')?;
    let (project, rest) = rest.strip_prefix("project=")?.split_once(' ')?;
    let (host, rest) = rest.strip_prefix("host=")?.split_once(' ')?;
    let reason = rest.strip_prefix("reason=")?;
    if [lease, project, host, reason].contains(&"") {
        return None;
    }
    let thing = Thing {
        word: Word::of(word)?,
        lease: lease.to_string(),
        project: project.to_string(),
        host: host.to_string(),
    };
    Some((thing, begun))
}

/// Whether the log's last line has no LF, as a power cut in the middle of a write can leave it. A log
/// that cannot be looked at counts as one: an empty line harms nothing, and two lines in one are lost.
fn is_torn(path: &Path) -> bool {
    let last = || -> io::Result<Option<u8>> {
        let mut file = File::open(path)?;
        if file.seek(SeekFrom::End(0))? == 0 {
            return Ok(None);
        }
        let _ = file.seek(SeekFrom::End(-1))?;
        let mut byte = [0];
        file.read_exact(&mut byte)?;
        Ok(Some(byte[0]))
    };
    match last() {
        Ok(byte) => byte.is_some_and(|b| b != b'\n'),
        Err(e) => e.kind() != io::ErrorKind::NotFound,
    }
}

/// What the log says has begun and is not over, for the words it is given.
pub(crate) struct Attention {
    words: &'static [Word],
    /// The open things in the log's order, or `None` until the log has been read.
    open: Option<Vec<Thing>>,
}

impl Attention {
    /// What was said of `words`, with nothing read yet. Each word MUST have one `Attention` in a keeper,
    /// since it reads the log once and then goes by what it wrote itself.
    pub(crate) fn new(words: &'static [Word]) -> Attention {
        Attention { words, open: None }
    }

    /// Reads the log, until one read succeeds, and says whether what it says is known. A missing log is
    /// known and empty.
    pub(crate) fn load(&mut self, state_dir: &Path) -> bool {
        if self.open.is_some() {
            return true;
        }
        let bytes = match std::fs::read(state_dir.join(ATTENTION_LOG)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(_) => return false,
        };
        let mut open: Vec<Thing> = Vec::new();
        for (thing, begun) in String::from_utf8_lossy(&bytes).lines().filter_map(parse) {
            if !self.words.contains(&thing.word) {
                continue;
            }
            let at = position(&open, thing.word, thing.key());
            match (begun, at) {
                (true, None) => open.push(thing),
                (false, Some(i)) => drop(open.remove(i)),
                (true, Some(_)) | (false, None) => {}
            }
        }
        self.open = Some(open);
        true
    }

    /// The things of `word` that have begun and are not over, in the log's order.
    pub(crate) fn open(&self, word: Word) -> Vec<Thing> {
        self.open
            .iter()
            .flatten()
            .filter(|t| t.word == word)
            .cloned()
            .collect()
    }

    /// Says that `thing` began, unless that has been said and it is not over.
    pub(crate) fn begin(
        &mut self,
        state_dir: &Path,
        clock: &dyn Clock,
        thing: &Thing,
        reason: &str,
    ) {
        let words = self.words;
        let Some(open) = self.open.as_mut() else {
            return;
        };
        if words.contains(&thing.word)
            && position(open, thing.word, thing.key()).is_none()
            && write(state_dir, clock, &thing.text(BEGUN, reason))
        {
            open.push(thing.clone());
        }
    }

    /// Says that the thing of `word` known by `key` is over, when it has begun, with the lease, the
    /// project and the host of its `begun`.
    pub(crate) fn over(
        &mut self,
        state_dir: &Path,
        clock: &dyn Clock,
        word: Word,
        key: &str,
        reason: &str,
    ) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        if let Some(i) = position(open, word, key)
            && write(state_dir, clock, &open[i].text(OVER, reason))
        {
            drop(open.remove(i));
        }
    }
}

fn position(open: &[Thing], word: Word, key: &str) -> Option<usize> {
    open.iter().position(|t| t.word == word && t.key() == key)
}

/// Appends one line, after a LF of its own when the line before it has none, all in one write. Says
/// whether it was written.
fn write(state_dir: &Path, clock: &dyn Clock, text: &str) -> bool {
    let line = stamped(clock, text);
    let line = if is_torn(&state_dir.join(ATTENTION_LOG)) {
        format!("\n{line}")
    } else {
        line
    };
    append(state_dir, ATTENTION_LOG, clock, &line)
}

/// The registry lock serializes deliveries and the producer's edits. Look for
/// a completed line before appending in case the previous pass lost its save.
pub(crate) fn limits(home: &Path, dir: &Path, clock: &dyn Clock) -> io::Result<()> {
    let mut log = None;
    agentspace_hosts::deliver_limits(home, dir, |line| {
        if log.is_none() {
            log = Some(match std::fs::read(dir.join(ATTENTION_LOG)) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
                Err(e) => return Err(e),
            });
        }
        let said = log
            .as_deref()
            .unwrap_or_default()
            .split_inclusive(|b| *b == b'\n')
            .filter_map(|bytes| std::str::from_utf8(bytes.strip_suffix(b"\n")?).ok())
            .filter_map(|text| text.trim_end_matches('\r').split_once(' '))
            .any(|(at, text)| text == line && agentspace_state::parse_time(at).is_some());
        if said || write(dir, clock, line) {
            Ok(())
        } else {
            Err(io::Error::other("The limit question could not be written."))
        }
    })
}
