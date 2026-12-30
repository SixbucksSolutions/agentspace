//! The keeper's front and its pass (docs/keeper.md; D42).
//!
//! RFC 2119 keywords in this crate's comments, and the capitals are load-bearing.
//!
//! `agentspace-keeper.exe` holds the board's forwards on each host through one ready lease of
//! that host (keeper.md, What the keeper does; D50). This crate is its portable half: the command
//! line, one pass with a turn per host, and the log lines. What a pass asks of Windows is behind
//! the pinned boundary in `agentspace-keeper-api`, and each host's holder record is behind
//! [`Records`], this crate's own trait (D42, the architect's ruling for E0.06-T01-S06). The host
//! registry is read through `agentspace-hosts`, without its lock (keeper.md, Hosts).
//!
//! # The public API
//!
//! - [`run`]: the whole program, given its arguments, its [`Env`], its [`Deps`] and its two
//!   streams; it returns the exit code. With `-Watch` it is a keeper: the keeper lock, then a
//!   loop of passes with the look, the interval, the backoff and the release grace (keeper.md,
//!   Watching), every duration on `Clock::monotonic` and `Clock::sleep`.
//! - [`parse_args`]: the command line and its usage checks, giving [`Options`] (with
//!   [`WatchOptions`]) or the usage error's message; [`USAGE`] is the two usage lines, and
//!   [`PROGRAM`] the name they and every message use.
//! - [`run_pass`]: one pass, given a [`PassContext`] and the [`Deps`]; it returns a
//!   [`PassReport`], whose [`Action`] a keeper (`-Watch`) tracks by.
//! - [`Records`]: the holder record's file, read, written and removed; [`FileRecords`] is the
//!   real one. A read gives a [`RecordRead`], which tells a missing record, a valid one, one read
//!   whole and not valid, and one that could not be read apart (D134, R1).
//! - [`Deps`]: the pinned traits and [`Records`], as one pass uses them, and the keeper's
//!   [`GuardStarter`].
//! - [`IdleChecks`]: the keeper's seam for the proof-of-life check, which runs beside the loop, one
//!   at a time (D171 G5, D172 K8); [`ThreadIdleChecks`] is the real one, over an [`IdleRunner`] and
//!   the keeper's clock, each `Send + Sync`. A test of the loop gives its own, which stays on the
//!   loop's thread.
//! - [`IdleRunner`]: the seam for that check's programs, the operator, the lease CLI and ssh, each
//!   bounded and killed with its tree at its bound (D130; D153 F13, D156 T10);
//!   [`ProcessIdleRunner`] is the real one, and a test gives its own.
//! - [`SignInChecks`]: the keeper's seam for the read of when the AWS sign-in ends, at most once a
//!   day, beside the loop (D215 E1 to E3); [`ThreadSignInChecks`] is the real one, over an
//!   [`IdleRunner`] and the keeper's clock. A test of the loop gives one that starts nothing.
//! - [`WaitingChecks`]: the keeper's seam for its looks at the leases that wait, which it asks for once
//!   a minute, and at the hosts that run with no board connection (D252 A1, A19); [`ThreadWaitingChecks`]
//!   is the real one, over an [`IdleRunner`] and the keeper's clock. A test of the loop gives one that
//!   starts nothing.
//! - [`GuardStarter`]: the keeper's seam for the guard's start, the try of `guard.lock` and the
//!   detached start (keeper.md, Starting the guard; D56, D63); [`DetachGuard`] is the real one,
//!   over `agentspace-detach`, and a test gives its own, which starts nothing.
//!
//! A library: it writes to no stream but the ones it is given, and reads no environment but
//! through [`Env`].

#![forbid(unsafe_code)]

mod args;
mod attention;
mod front;
mod guard;
mod hosts;
mod idle;
mod log;
mod pass;
mod records;
mod sign_in;
mod waiting;
mod watch;

use agentspace_hosts::HostKey;
use agentspace_keeper_api::{Clock, HolderRecord, Locks, Matcher, Processes, Starter};
use std::path::Path;

pub use args::{Options, PROGRAM, USAGE, WatchOptions, parse_args};
pub use attention::ATTENTION_AFTER;
pub use front::{Env, run};
pub use guard::{DetachGuard, GUARD_CMD, GuardLockTry, GuardStarter, START_BOUND};
pub use idle::{
    IDLE_LEASE_CMD, IDLE_OPERATOR_CMD, IDLE_SSH_CMD, IdleCall, IdleChecks, IdleRun, IdleRunError,
    IdleRunner, IdleSetup, IdleState, PROOF_HOUR_MS, ProcessIdleRunner, RELEASE_BOUND, SSH_BOUND,
    STATUS_ALL_BOUND, STATUS_HOST_BOUND, TRANSCRIPT_WINDOW_MINUTES, ThreadIdleChecks,
};
pub use pass::{Action, PassContext, PassReport, run_pass};
pub use records::FileRecords;
pub use sign_in::{SignInChecks, ThreadSignInChecks};
pub use waiting::{
    BOARD_ASK_EVERY, BOARD_HELD, Board, GET_BOUND, TRY_EVERY, ThreadWaitingChecks, WaitingChecks,
};

/// The holder records: `<state folder>\board-holder.<host name>.json` for each host (state.md,
/// Another host's holder), whose host name is its project on `linux/arm64` and
/// `<project>.<os>-<arch>` on any other platform (keeper.md, A host's key and name; pin P12).
/// swimcoach's `linux/arm64` host is named so too (D128), and no method names v0.06's
/// `board-holder.json`, which a keeper ignores.
///
/// The real one is [`FileRecords`], over `agentspace-keeper-files` and `agentspace-state`
/// (E0.06-T03-S04, #0129); a pass is tested against a fake.
///
/// Each method takes the host by its `agentspace_hosts::HostKey`, its project and its platform
/// (D91, D101). Their defaults give that host's real file in the state folder, so a host's record
/// is a file a test can see in its throwaway state folder.
pub trait Records {
    /// A host's record, as one of the four answers of [`RecordRead`] (keeper.md, Trusting the
    /// record, item 1; state.md, The holder record; D134, R1). A file that is missing MUST be
    /// [`RecordRead::Missing`]. A file read whole MUST be [`RecordRead::NotValid`] when it cannot be
    /// parsed, a member is missing or not of its type or form, its alias is not of the reader's
    /// form, its PID is out of range, or its platform, `linux/arm64` when it holds none, is not
    /// `host`'s; otherwise it is [`RecordRead::Valid`]. A file that could not be read, by any I/O
    /// error other than not found, MUST be [`RecordRead::Unreadable`].
    fn read_host(&self, state_dir: &Path, host: &HostKey) -> RecordRead {
        records::read_file(state_dir, host)
    }
    /// Writes a host's record, replacing any other atomically, with `platform` only for a host
    /// that is not `linux/arm64` (keeper.md, A host's key and name; pin P16). The error is the
    /// `<error>` of keeper.md's two texts for a record that cannot be written.
    fn write_host(
        &self,
        state_dir: &Path,
        host: &HostKey,
        record: &HolderRecord,
    ) -> Result<(), String> {
        records::write_file(state_dir, host, record)
    }
    /// Removes a host's record. A record that is already gone MUST be `Ok`.
    fn remove_host(&self, state_dir: &Path, host: &HostKey) -> Result<(), String> {
        records::remove_file(state_dir, host)
    }
}

/// What a read of a host's holder record found (keeper.md, Trusting the record, item 1; state.md,
/// The holder record; D134, R1). A pass acts on each differently: a valid record goes on to items
/// 2 to 4; a record read whole and not valid is removed, and the turn goes on as with no holder
/// (R2); a record that could not be read is never removed, and holds its host's turn: no start and
/// no `lost` (R3; D138, K2); a missing record is no holder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordRead {
    /// There is no record: its file is missing.
    Missing,
    /// The record was read whole and is valid.
    Valid(HolderRecord),
    /// The record was read whole and is not valid (item 1). It names no process.
    NotValid,
    /// The record could not be read, by an I/O error other than not found, such as a sharing
    /// violation: it may be a valid record held open for a moment. The text is the error:
    /// `Windows error <n>.`, the number alone, when the system gave one (D138, K2).
    Unreadable(String),
}

impl RecordRead {
    /// The record, when it was read whole and is valid; `None` for every other answer.
    pub fn valid(self) -> Option<HolderRecord> {
        match self {
            RecordRead::Valid(r) => Some(r),
            _ => None,
        }
    }
}

/// A fake's record kept in memory: a record is valid, and none is missing.
impl From<Option<HolderRecord>> for RecordRead {
    fn from(record: Option<HolderRecord>) -> RecordRead {
        match record {
            Some(r) => RecordRead::Valid(r),
            None => RecordRead::Missing,
        }
    }
}

/// What a pass works through: the pinned keeper boundary and the record; and what a keeper's
/// start of the guard works through.
#[derive(Clone, Copy)]
pub struct Deps<'a> {
    pub processes: &'a dyn Processes,
    pub matcher: &'a dyn Matcher,
    pub starter: &'a dyn Starter,
    pub locks: &'a dyn Locks,
    pub clock: &'a dyn Clock,
    pub records: &'a dyn Records,
    /// The guard's start (keeper.md, Starting the guard). Only a keeper (`-Watch`) uses it; a pass
    /// and a one-pass run never do. A test MUST give a fake that starts no real program, and MUST
    /// still set `AGENTSPACE_GUARD_CMD` to a stand-in in its throwaway home (conformance.md, The
    /// harness; pin P15).
    pub guard: &'a dyn GuardStarter,
    /// The proof-of-life check, which runs beside the loop (D130; D156 T10; D171 G5). Only a keeper
    /// (`-Watch`) uses it, at its check's due points and at its end; a pass and a one-pass run never
    /// do. A test MUST give a fake that starts no real program unless it means to.
    pub idle: &'a dyn IdleChecks,
    /// The read of the sign-in's end, which runs beside the loop (D215 E1 to E3). Only a keeper
    /// (`-Watch`) uses it, before each pass and at its end. A test MUST give a fake that starts no
    /// real program unless it means to.
    pub sign_in: &'a dyn SignInChecks,
    /// The looks at the leases that wait and at the board's connections, which run beside the loop
    /// (D252 A1, A19). Only a keeper (`-Watch`) uses it, before each pass and at its end. A
    /// test MUST give a fake that starts no real program unless it means to.
    pub waiting: &'a dyn WaitingChecks,
}

#[cfg(test)]
mod attention_tests;
#[cfg(test)]
mod idle_tests;
#[cfg(test)]
mod sign_in_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod waiting_tests;
#[cfg(test)]
mod watch_tests;
