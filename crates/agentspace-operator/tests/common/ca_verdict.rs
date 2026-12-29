//! The one judgment of what the real `ca` did when a test made its throwaway CA with it (D141 A10,
//! #0321), and what the case then does: go on, skip, or fail.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **Why a skip.** `ca` refuses to create a CA from an elevated process (D17; docs/operator.md,
//! ca), so a test process that is elevated makes no CA, and every case that signs for a host has
//! nothing to sign with. Such a case MUST print [`SKIP_LINE`] to stderr and return at once. Rust's
//! test harness has no skip state, so that line is the skip: the laptop runner counts the
//! `skipped:` lines beside the passes. Any other failure of `ca` MUST still fail the case, with
//! `ca`'s stderr masked.
//!
//! **No Windows dependency.** The judgment reads an exit code and text alone, so it is shown on
//! planted outputs by `tests/ca_verdict.rs`, on Linux as on Windows, and no elevated run is asked
//! of anyone.
#![allow(
    dead_code,
    reason = "Most programs ask it one thing about one run of `ca`, and only its own test asks it all"
)]

/// `ca`'s refusal from an elevated process, exactly as the operator prints it. agentspace-ca's
/// `create` returns it as the failure's whole message when the process is elevated, or when its
/// elevation cannot be read (crates/agentspace-ca/src/lib.rs, step 4); the operator's `ca` is that
/// function (crates/agentspace-operator/src/reach.rs), and its `run` prints a failure's message as
/// one line of stderr, its last, and returns 1, its exit code (crates/agentspace-operator/src/lib.rs,
/// `Err(failure) => { say.failure(&failure); 1 }`; src/say.rs, `write_line`).
pub const ELEVATED_REFUSAL: &str = "agentspace: ca MUST NOT create the CA from an elevated shell; run it without \"Run as administrator\".";

/// The one line a case prints, to stderr, when it skips because `ca` refused an elevated process.
pub const SKIP_LINE: &str = "skipped: the test process is elevated, so ca refuses to create a CA";

/// What one run of `ca` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaVerdict {
    /// Exit 0: the CA is made.
    Made,
    /// Exit 1 with the elevated refusal as stderr's last line: the case skips.
    Elevated,
    /// Anything else, with the reason: the case fails.
    Failed(String),
}

/// Judges one run of `ca` from its exit code (`None` when it had none) and its stderr. Pure, so
/// that planted outputs show it.
///
/// - **Exit 0 is [`CaVerdict::Made`], whatever stderr holds.** The operator exits 0 only when `ca`
///   returned no failure (src/lib.rs, `Ok(outcome) => outcome.exit_code()`), and `ca` prints its
///   progress to stderr on success ("Creating the agentspace SSH CA in <folder>..."), so stderr is
///   never empty then and MUST NOT be judged.
/// - **Exit 1 whose last line of stderr is exactly [`ELEVATED_REFUSAL`] is
///   [`CaVerdict::Elevated`].** The refusal is a failure's message, which the operator prints whole
///   as its last line before it exits 1. The line MUST be the whole line, never a part of one, so
///   a message that merely quotes it is another failure.
/// - **Every other outcome is [`CaVerdict::Failed`]**: exit 1 with any other last line, any other
///   code (the operator gives 0 or 1 alone, src/main.rs), or no code.
pub fn judge_ca(code: Option<i32>, stderr: &str) -> CaVerdict {
    match code {
        Some(0) => CaVerdict::Made,
        Some(1) if stderr.lines().last() == Some(ELEVATED_REFUSAL) => CaVerdict::Elevated,
        Some(1) => CaVerdict::Failed(
            "ca exited 1, and the last line of its stderr is not the elevated refusal".to_string(),
        ),
        Some(other) => CaVerdict::Failed(format!(
            "ca exited {other}, a code the operator never gives"
        )),
        None => CaVerdict::Failed("ca ended with no exit code".to_string()),
    }
}

/// What a case does with one run of `ca`: `true` when the CA is made and the case goes on;
/// `false` once [`SKIP_LINE`] is printed to stderr, and the case MUST then return at once; and a
/// panic for any other outcome, which shows `ca`'s stderr only as `mask` gives it.
///
/// The line goes through `eprintln!`, as every skip of the operator's tests does, so the test
/// harness shows it for a passing case only when it is run with `--nocapture` or `--show-output`.
pub fn settle(code: Option<i32>, stderr: &str, mask: impl FnOnce(&str) -> String) -> bool {
    settle_with(code, stderr, mask, || eprintln!("{SKIP_LINE}"))
}

/// [`settle`], with `skip` called in place of printing [`SKIP_LINE`]: for the judgment's own cases,
/// which MUST NOT print the skip line, since every such line counts as a skipped case.
pub fn settle_with(
    code: Option<i32>,
    stderr: &str,
    mask: impl FnOnce(&str) -> String,
    skip: impl FnOnce(),
) -> bool {
    match judge_ca(code, stderr) {
        CaVerdict::Made => true,
        CaVerdict::Elevated => {
            skip();
            false
        }
        CaVerdict::Failed(reason) => panic!(
            "ca MUST make the throwaway CA for a signed host: {reason}\nstderr (masked): {}",
            mask(stderr)
        ),
    }
}

/// Hides, in text that is shown, the values of the test process's own `USERPROFILE`, `USERNAME`,
/// `USERDOMAIN` and `COMPUTERNAME`, which a run given the real Windows names can print (a path
/// under the profile, an account name). Each value is replaced by its variable's name in angle
/// brackets, the longest value first; an unset or empty one is left alone. The values themselves
/// are never printed.
pub fn mask_process_names(text: &str) -> String {
    let values: Vec<(String, &str)> = [
        ("USERPROFILE", "<USERPROFILE>"),
        ("USERNAME", "<USERNAME>"),
        ("USERDOMAIN", "<USERDOMAIN>"),
        ("COMPUTERNAME", "<COMPUTERNAME>"),
    ]
    .into_iter()
    .filter_map(|(name, label)| Some((std::env::var(name).ok()?, label)))
    .collect();
    mask_values(text, &values)
}

/// Replaces each value in `text` by its label, the longest value first, so a value that holds
/// another (a profile path holds the user name) is hidden whole. An empty value is left alone.
/// Pure, so that planted values show it.
pub fn mask_values(text: &str, values: &[(String, &str)]) -> String {
    let mut values: Vec<&(String, &str)> = values.iter().filter(|(v, _)| !v.is_empty()).collect();
    values.sort_by_key(|(value, _)| std::cmp::Reverse(value.len()));
    values
        .iter()
        .fold(text.to_string(), |text, (value, label)| {
            text.replace(value.as_str(), label)
        })
}
