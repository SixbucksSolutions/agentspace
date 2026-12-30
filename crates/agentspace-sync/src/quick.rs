//! The quick start's choice (D162 Q4, Q5; docs/operator.md, provision): whether a provisioning run
//! on a `ready` host only starts it and waits, deploys another size first (D244 B4), or runs in full,
//! and why not.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **A run MUST make a quick start only when every one of these holds**: the record was `ready`
//!   at the run's step 3; its `instance_type` is in the EC2 driver's map for its platform, and the
//!   type the deploy step would decide is none or that type; a fingerprint and a `full_run_at` are
//!   recorded; all five of the fingerprint's parts equal the ones computed at the run's start; and
//!   now minus `full_run_at` is at least 0 and under 604800 whole seconds. A `full_run_at` after
//!   now reads as none recorded.
//! - **A run MUST make a resize only when every one of those holds but that the type decided is
//!   another one, and the GPU of the two types is the same**, none included (D244 B4). A size that
//!   differs is by itself no reason for a full run. A GPU that comes, goes or changes its model is one.
//! - **The choice is a pure function of what the run read** ([`choose`]), so each bound is checked
//!   without a clock or a file.
//! - **A record that was not `ready` gets no `quick` line.** One that was `ready` and holds no
//!   fingerprint gets one only when the fingerprint cannot be made (D162 R3): `quick skipped` with
//!   the uncommitted change's reason or the could-not-be-made one ([`unmade`]), so a checkout that
//!   keeps every run full always says why. One whose fingerprint is made gets none, so its log is
//!   as a run's before v1.06. Any other full run logs `quick skipped` with the first reason, in
//!   [`choose`]'s order.

use agentspace_hosts::{Fingerprint, Host};

use crate::fingerprint::NoFingerprint;

/// Seven days, in whole seconds: a full run this old or older makes no quick start (D162 Q4; D156
/// T12's strict bound).
pub(crate) const WEEK_SECONDS: i64 = 604_800;

/// The reasons a ready host with a fingerprint gets a full run, in the order they are tried
/// (D162 Q5), each the whole of its `reason`, but the one of a fingerprint that could not be made,
/// which comes after the first two and carries its failure. The first is of a host whose recorded type
/// is none, or one the map does not hold, and the second of a type decided with another GPU (D244 B4).
pub(crate) const NOT_AT_SIZE: &str = "The host is not at the size asked for.";
pub(crate) const OTHER_GPU: &str = "The host's GPU is not the one asked for.";
pub(crate) const UNCOMMITTED: &str = "The localswim checkout has uncommitted changes.";
pub(crate) const TOO_OLD: &str = "The last full run is 7 days old or more.";
pub(crate) const SYSTEM_DIFFERS: &str = "The system files differ.";
pub(crate) const CA_DIFFERS: &str = "The CA differs.";
pub(crate) const CLAUDE_MD_DIFFERS: &str = "CLAUDE.md differs.";
pub(crate) const LOCALSWIM_DIFFERS: &str = "The localswim CLI differs.";
pub(crate) const OPERATOR_DIFFERS: &str = "The operator differs.";

/// The third reason: the fingerprint could not be made, with the failure's message without its
/// `agentspace: ` prefix and its final period.
pub(crate) fn cannot_be_made(message: &str) -> String {
    let message = message.strip_prefix("agentspace: ").unwrap_or(message);
    let message = message.strip_suffix('.').unwrap_or(message);
    format!("The fingerprint could not be made: {message}.")
}

/// Why the fingerprint could not be made, as a `quick skipped` line's reason (D162 Q5, R3): the
/// uncommitted change's own reason, or the could-not-be-made one with the failure's message; and
/// `None` when it was made.
pub(crate) fn unmade(now_print: &Result<Fingerprint, NoFingerprint>) -> Option<String> {
    match now_print {
        Ok(_) => None,
        Err(NoFingerprint::Failed(message)) => Some(cannot_be_made(message)),
        Err(NoFingerprint::Uncommitted) => Some(UNCOMMITTED.to_string()),
    }
}

/// What a run does on its host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Choice {
    /// Start it and wait, record it `ready` and place its leases: no deploy, no ssh.
    Quick,
    /// Deploy the type decided, then do as [`Choice::Quick`] does (D244 B4).
    Resize,
    /// The full run, with the reason a `quick skipped` line gives, or `None` for no `quick` line:
    /// a record not `ready`, or one with no fingerprint recorded whose fingerprint was made.
    Full(Option<String>),
}

/// What the choice reads, each as the run read it.
pub(crate) struct Inputs<'a> {
    /// Whether the record was `ready` at the run's step 3.
    pub(crate) was_ready: bool,
    /// The record, read under the lease state lock, or `None` when there was none.
    pub(crate) record: Option<&'a Host>,
    /// The type the deploy step would decide, read under the same lock: `decide_type_for`.
    pub(crate) decided: Option<&'a str>,
    /// The fingerprint computed at the run's start, or why there is none.
    pub(crate) now_print: &'a Result<Fingerprint, NoFingerprint>,
    /// Now, in whole seconds since the epoch.
    pub(crate) now: i64,
}

/// Whether the EC2 driver's map holds `instance_type` for `platform`, including its NVMe twins, a GPU type and a class's on
/// `windows/amd64` (D206 G4, G4c) and a Linux platform's M and R types (D217 M2) included.
fn is_mapped(platform: &str, instance_type: &str) -> bool {
    agentspace_driver_ec2::is_mapped_on(platform, instance_type)
}

/// Whether a host of either type on `platform` has the same GPU, or none (D244 B4): the one rule for the
/// choice and for what the resize's deploy left.
pub(crate) fn is_same_gpu(platform: &str, one: &str, other: &str) -> bool {
    let gpu = |t: &str| agentspace_driver_ec2::gpu_of_family_on(platform, t);
    gpu(one) == gpu(other)
}

/// The choice (D162 Q4, Q5; D244 B4).
pub(crate) fn choose(inputs: &Inputs) -> Choice {
    let Some(record) = inputs.record.filter(|_| inputs.was_ready) else {
        return Choice::Full(None);
    };
    // None recorded: a line only when the fingerprint could not be made (D162 R3).
    let Some(recorded) = record.fingerprint.as_ref() else {
        return Choice::Full(unmade(inputs.now_print));
    };
    let full = |reason: &str| Choice::Full(Some(reason.to_string()));
    let platform = record.platform();
    let Some(have) = record
        .instance_type
        .as_deref()
        .filter(|t| is_mapped(platform, t))
    else {
        return full(NOT_AT_SIZE);
    };
    let other = inputs.decided.filter(|d| *d != have);
    if other.is_some_and(|d| !is_same_gpu(platform, have, d)) {
        return full(OTHER_GPU);
    }
    let Ok(now_print) = inputs.now_print else {
        return Choice::Full(unmade(inputs.now_print));
    };
    let age = record
        .full_run_at
        .as_deref()
        .and_then(agentspace_state::parse_time)
        .map(|at| inputs.now.saturating_sub(at));
    if !age.is_some_and(|age| (0..WEEK_SECONDS).contains(&age)) {
        return full(TOO_OLD);
    }
    let differs = [
        (recorded.system != now_print.system, SYSTEM_DIFFERS),
        (recorded.ca != now_print.ca, CA_DIFFERS),
        (recorded.claude_md != now_print.claude_md, CLAUDE_MD_DIFFERS),
        (recorded.localswim != now_print.localswim, LOCALSWIM_DIFFERS),
        (recorded.operator != now_print.operator, OPERATOR_DIFFERS),
    ];
    match differs.iter().find(|(differ, _)| *differ) {
        Some((_, reason)) => full(reason),
        None if other.is_some() => Choice::Resize,
        None => Choice::Quick,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentspace_hosts::{ABSENT, HostKey, HostState};

    const AT: &str = "2026-12-13T18:00:00Z";

    fn print() -> Fingerprint {
        Fingerprint {
            system: "1".repeat(64),
            ca: format!("SHA256:{}", "B".repeat(43)),
            claude_md: ABSENT.to_string(),
            localswim: format!("{} go version go1.23.4 linux/arm64", "a".repeat(40)),
            operator: "2".repeat(64),
        }
    }

    fn record() -> Host {
        let mut h = Host::new(&HostKey::linux_arm64("example"), HostState::Ready);
        h.instance_id = Some("i-1234567890abcdef0".to_string());
        h.instance_type = Some("m9g.xlarge".to_string());
        h.full_run_at = Some(AT.to_string());
        h.fingerprint = Some(print());
        h
    }

    fn at() -> i64 {
        agentspace_state::parse_time(AT).unwrap()
    }

    fn choice(record: &Host, now_print: Result<Fingerprint, NoFingerprint>, now: i64) -> Choice {
        choose(&Inputs {
            was_ready: true,
            record: Some(record),
            decided: None,
            now_print: &now_print,
            now,
        })
    }

    fn skipped(reason: &str) -> Choice {
        Choice::Full(Some(reason.to_string()))
    }

    #[test]
    fn every_condition_held_is_a_quick_start() {
        assert_eq!(choice(&record(), Ok(print()), at() + 3600), Choice::Quick);
        // The same instant as the full run is 0 seconds old.
        assert_eq!(choice(&record(), Ok(print()), at()), Choice::Quick);
    }

    #[test]
    fn a_gpu_host_at_the_type_decided_is_a_quick_start_and_only_on_windows() {
        // D206 G4: a GPU type is one the map holds on windows/amd64, and on no Linux platform.
        let on = |platform: &str, have: &str, decided: Option<&str>| {
            let mut h = Host::new(&HostKey::new("example", platform), HostState::Ready);
            h.instance_type = Some(have.to_string());
            h.full_run_at = Some(AT.to_string());
            h.fingerprint = Some(print());
            choose(&Inputs {
                was_ready: true,
                record: Some(&h),
                decided,
                now_print: &Ok(print()),
                now: at(),
            })
        };
        let win = "windows/amd64";
        for t in [
            "m8a.2xlarge",
            "g6.4xlarge",
            "g6.8xlarge",
            "g6e.4xlarge",
            "g6e.8xlarge",
            "g6.16xlarge",
            "g6e.16xlarge",
            "c8a.8xlarge",
            "c8a.16xlarge",
            "r8a.4xlarge",
            "r8a.8xlarge",
            "r8a.16xlarge",
        ] {
            assert_eq!(on(win, t, Some(t)), Choice::Quick, "{t}");
            assert_eq!(on(win, t, None), Choice::Quick, "{t}");
            // linux/amd64's map holds the types with no GPU too, by the memory a lease asks for (D217 M2).
            let there = if t.starts_with('g') {
                skipped(NOT_AT_SIZE)
            } else {
                Choice::Quick
            };
            assert_eq!(on("linux/amd64", t, None), there, "{t}");
        }
        // Another size of the same GPU, larger or smaller, is a resize (D244 B4), and so is another size
        // or class with none.
        for (have, decided) in [
            ("g6.4xlarge", "g6.8xlarge"),
            ("g6.16xlarge", "g6.4xlarge"),
            ("g6e.4xlarge", "g6e.16xlarge"),
            ("m8a.4xlarge", "m8a.8xlarge"),
            ("c8a.16xlarge", "m8a.4xlarge"),
            ("m8a.4xlarge", "r8a.4xlarge"),
        ] {
            assert_eq!(on(win, have, Some(decided)), Choice::Resize, "{decided}");
        }
        // A GPU that changes its model, goes or comes is a full run.
        for (have, decided) in [
            ("g6.4xlarge", "g6e.4xlarge"),
            ("g6e.8xlarge", "g6.4xlarge"),
            ("g6.4xlarge", "m8a.4xlarge"),
            ("m8a.4xlarge", "g6.4xlarge"),
            ("c8a.8xlarge", "g6e.8xlarge"),
        ] {
            assert_eq!(
                on(win, have, Some(decided)),
                skipped(OTHER_GPU),
                "{have} {decided}"
            );
        }
        // So is a type the map does not hold there, among them those too small for a Windows host (D249 W1),
        // whatever type is decided, one with the same GPU or another included.
        for t in ["g6.12xlarge", "g6.xlarge", "g6e.2xlarge", "m8a.xlarge"] {
            for decided in [None, Some("g6.4xlarge"), Some("m8a.4xlarge")] {
                assert_eq!(on(win, t, decided), skipped(NOT_AT_SIZE), "{t} {decided:?}");
            }
        }
    }

    #[test]
    fn the_bound_is_strict_at_604800_seconds() {
        assert_eq!(
            choice(&record(), Ok(print()), at() + 604_799),
            Choice::Quick
        );
        assert_eq!(
            choice(&record(), Ok(print()), at() + 604_800),
            skipped(TOO_OLD)
        );
        assert_eq!(
            choice(&record(), Ok(print()), at() + 604_801),
            skipped(TOO_OLD)
        );
    }

    #[test]
    fn a_full_run_after_now_reads_as_none() {
        assert_eq!(choice(&record(), Ok(print()), at() - 1), skipped(TOO_OLD));
        let mut none = record();
        none.full_run_at = None;
        assert_eq!(choice(&none, Ok(print()), at()), skipped(TOO_OLD));
    }

    #[test]
    fn no_quick_line_for_a_record_not_ready_or_with_no_fingerprint() {
        let now_print = Ok(print());
        let not_ready = choose(&Inputs {
            was_ready: false,
            record: Some(&record()),
            decided: None,
            now_print: &now_print,
            now: at(),
        });
        assert_eq!(not_ready, Choice::Full(None));
        let mut bare = record();
        bare.fingerprint = None;
        assert_eq!(choice(&bare, Ok(print()), at()), Choice::Full(None));
        // A record not `ready` gets none even when the fingerprint cannot be made.
        let failed = Err(NoFingerprint::Failed("agentspace: No git.".to_string()));
        let not_ready = choose(&Inputs {
            was_ready: false,
            record: Some(&bare),
            decided: None,
            now_print: &failed,
            now: at(),
        });
        assert_eq!(not_ready, Choice::Full(None));
        let none = choose(&Inputs {
            was_ready: true,
            record: None,
            decided: None,
            now_print: &now_print,
            now: at(),
        });
        assert_eq!(none, Choice::Full(None));
    }

    /// D162 R3: a `ready` record with no fingerprint recorded is logged when the fingerprint cannot
    /// be made, with the uncommitted change's reason or the could-not-be-made one, whatever its
    /// size and its full run's time.
    #[test]
    fn a_fingerprint_that_cannot_be_made_is_named_with_none_recorded() {
        let mut bare = record();
        bare.fingerprint = None;
        bare.full_run_at = None;
        bare.instance_type = None;
        assert_eq!(
            choice(&bare, Err(NoFingerprint::Uncommitted), at()),
            skipped(UNCOMMITTED)
        );
        assert_eq!(
            choice(
                &bare,
                Err(NoFingerprint::Failed(
                    "agentspace: The CA cannot be read: denied.".to_string()
                )),
                at()
            ),
            skipped("The fingerprint could not be made: The CA cannot be read: denied.")
        );
        assert_eq!(unmade(&Ok(print())), None);
    }

    /// `record` with a type decided.
    fn decided_for(
        record: &Host,
        decided: &str,
        now_print: Result<Fingerprint, NoFingerprint>,
        now: i64,
    ) -> Choice {
        choose(&Inputs {
            was_ready: true,
            record: Some(record),
            decided: Some(decided),
            now_print: &now_print,
            now,
        })
    }

    /// D244 B4: a size that differs is by itself no reason for a full run, larger, smaller or of another
    /// class.
    #[test]
    fn another_size_alone_is_a_resize() {
        for (have, decided) in [
            ("m9g.xlarge", "m9g.2xlarge"),
            ("m9g.xlarge", "m9g.large"),
            ("c9g.xlarge", "m9g.xlarge"),
            ("m9g.xlarge", "c9g.xlarge"),
            ("c9g.large", "r9g.8xlarge"),
            ("c9g.xlarge", "c9gd.xlarge"),
            ("c9gd.xlarge", "c9g.xlarge"),
        ] {
            let mut h = record();
            h.instance_type = Some(have.to_string());
            let what = format!("{have} {decided}");
            assert_eq!(
                decided_for(&h, decided, Ok(print()), at() + WEEK_SECONDS - 1),
                Choice::Resize,
                "{what}"
            );
            // The same type decided is a quick start.
            assert_eq!(
                decided_for(&h, have, Ok(print()), at()),
                Choice::Quick,
                "{what}"
            );
        }
    }

    /// Every other reason is still a full run's with the size changed too, and names itself.
    #[test]
    fn another_size_hides_no_other_reason() {
        let other = "m9g.2xlarge";
        let parts: [(Change, &str); 5] = [
            (|f| f.system = "3".repeat(64), SYSTEM_DIFFERS),
            (|f| f.ca = format!("SHA256:{}", "C".repeat(43)), CA_DIFFERS),
            (|f| f.claude_md = "4".repeat(64), CLAUDE_MD_DIFFERS),
            (|f| f.localswim = ABSENT.to_string(), LOCALSWIM_DIFFERS),
            (|f| f.operator = "5".repeat(64), OPERATOR_DIFFERS),
        ];
        for (change, reason) in parts {
            let mut now = print();
            change(&mut now);
            assert_eq!(
                decided_for(&record(), other, Ok(now), at()),
                skipped(reason),
                "{reason}"
            );
        }
        for now in [at() + WEEK_SECONDS, at() - 1] {
            assert_eq!(
                decided_for(&record(), other, Ok(print()), now),
                skipped(TOO_OLD)
            );
        }
        let mut never = record();
        never.full_run_at = None;
        assert_eq!(
            decided_for(&never, other, Ok(print()), at()),
            skipped(TOO_OLD)
        );
        assert_eq!(
            decided_for(&record(), other, Err(NoFingerprint::Uncommitted), at()),
            skipped(UNCOMMITTED)
        );
        let failed = NoFingerprint::Failed("agentspace: No git.".to_string());
        assert_eq!(
            decided_for(&record(), other, Err(failed), at()),
            skipped("The fingerprint could not be made: No git.")
        );
        for have in [None, Some("t4g.small"), Some("m8a.xlarge")] {
            let mut h = record();
            h.instance_type = have.map(str::to_string);
            assert_eq!(
                decided_for(&h, other, Ok(print()), at()),
                skipped(NOT_AT_SIZE),
                "{have:?}"
            );
        }
        // Nor does a record that was not `ready`, or that holds no fingerprint, get a resize.
        let mut bare = record();
        bare.fingerprint = None;
        assert_eq!(
            decided_for(&bare, other, Ok(print()), at()),
            Choice::Full(None)
        );
        let not_ready = choose(&Inputs {
            was_ready: false,
            record: Some(&record()),
            decided: Some(other),
            now_print: &Ok(print()),
            now: at(),
        });
        assert_eq!(not_ready, Choice::Full(None));
    }

    /// The new reason's place: after a type that is not known, before a fingerprint that cannot be made,
    /// an old full run and a part that differs.
    #[test]
    fn another_gpu_comes_right_after_the_size() {
        let mut h = Host::new(&HostKey::new("example", "windows/amd64"), HostState::Ready);
        h.instance_type = Some("m8a.4xlarge".to_string());
        h.full_run_at = Some(AT.to_string());
        h.fingerprint = Some(print());
        let mut differs = print();
        differs.system = "3".repeat(64);
        let old = at() + WEEK_SECONDS;
        for (now_print, now) in [
            (Err(NoFingerprint::Uncommitted), at()),
            (Err(NoFingerprint::Uncommitted), old),
            (Ok(differs), old),
            (Ok(print()), at()),
        ] {
            assert_eq!(
                decided_for(&h, "g6.4xlarge", now_print, now),
                skipped("The host's GPU is not the one asked for.")
            );
        }
        h.instance_type = None;
        assert_eq!(
            decided_for(&h, "g6.4xlarge", Ok(print()), at()),
            skipped(NOT_AT_SIZE)
        );
    }

    #[test]
    fn a_host_not_at_the_size_asked_for_is_run_in_full() {
        let mut no_type = record();
        no_type.instance_type = None;
        assert_eq!(choice(&no_type, Ok(print()), at()), skipped(NOT_AT_SIZE));
        let mut unmapped = record();
        unmapped.instance_type = Some("t4g.small".to_string());
        assert_eq!(choice(&unmapped, Ok(print()), at()), skipped(NOT_AT_SIZE));
        // Another platform's type is not in this one's map.
        let mut other = record();
        other.instance_type = Some("m8a.xlarge".to_string());
        assert_eq!(choice(&other, Ok(print()), at()), skipped(NOT_AT_SIZE));
    }

    /// A change to one part of a fingerprint.
    type Change = fn(&mut Fingerprint);

    #[test]
    fn each_part_that_differs_is_named_in_order() {
        let cases: [(Change, &str); 5] = [
            (|f| f.system = "3".repeat(64), SYSTEM_DIFFERS),
            (|f| f.ca = format!("SHA256:{}", "C".repeat(43)), CA_DIFFERS),
            (|f| f.claude_md = "4".repeat(64), CLAUDE_MD_DIFFERS),
            (|f| f.localswim = ABSENT.to_string(), LOCALSWIM_DIFFERS),
            (|f| f.operator = "5".repeat(64), OPERATOR_DIFFERS),
        ];
        for (change, reason) in cases {
            let mut now = print();
            change(&mut now);
            assert_eq!(
                choice(&record(), Ok(now), at()),
                skipped(reason),
                "{reason}"
            );
        }
        // Two that differ: the first in the record's order is named.
        let mut two = print();
        two.operator = "5".repeat(64);
        two.ca = format!("SHA256:{}", "C".repeat(43));
        assert_eq!(choice(&record(), Ok(two), at()), skipped(CA_DIFFERS));
    }

    #[test]
    fn the_reasons_come_in_their_order() {
        let failed = || {
            Err(NoFingerprint::Failed(
                "agentspace: The CA cannot be read: denied.".to_string(),
            ))
        };
        // Size before the fingerprint.
        let mut no_type = record();
        no_type.instance_type = None;
        assert_eq!(choice(&no_type, failed(), at()), skipped(NOT_AT_SIZE));
        // A fingerprint that cannot be made, before an old full run.
        assert_eq!(
            choice(&record(), failed(), at() + 604_800),
            skipped("The fingerprint could not be made: The CA cannot be read: denied.")
        );
        assert_eq!(
            choice(&record(), Err(NoFingerprint::Uncommitted), at() + 604_800),
            skipped(UNCOMMITTED)
        );
        // An old full run before a part that differs.
        let mut now = print();
        now.system = "3".repeat(64);
        assert_eq!(choice(&record(), Ok(now), at() + 604_800), skipped(TOO_OLD));
    }

    #[test]
    fn the_failure_is_given_without_its_prefix_and_final_period() {
        assert_eq!(
            cannot_be_made("agentspace: No git is on PATH."),
            "The fingerprint could not be made: No git is on PATH."
        );
        assert_eq!(
            cannot_be_made("Reading failed"),
            "The fingerprint could not be made: Reading failed."
        );
    }
}
