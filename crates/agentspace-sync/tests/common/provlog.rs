//! A provisioning run's log, read by a test (E0.07-T03-S03; operator.md, provision, Its log).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. A line is
//! `<time> <step> <outcome>[ type=<type>][ placed=<n>][ lease=<id>][ name=<step>][ seconds=<n>][ reason=<reason>]`,
//! `type` on step 4's `deploy` line alone, from v0.09 (pin P24), `refused` and `left` outcomes on `place`
//! lines alone (pin P37), `seconds`, a whole number, on every `done` line and, from the host, on a `setup part`
//! line, which alone has a `name`, and on no other, from v1.19 (D244 B3, B10). The log holds the run's own lines alone: the programs' output goes to
//! the run's streams, not the log (architect, 2026-11-21, for v0.07-T03).
#![allow(dead_code)]

use std::fs;

use super::Rig;
use super::times::parse_utc;

/// What step 6's line says after `<time> ` when its patch wait ended on `failed`, exactly.
pub const PATCH_FAILED_LINE: &str = "sync done; the patch run failed, see the host's journal";

/// What the log says of a new host in us-east-2 when the region has no `agentspace-shared`, which is how
/// the stand-ins answer (#0646).
pub const UNSHARED: &str = "This host's stack makes its own role and security group, about 2 minutes longer: us-east-2 has no stack agentspace-shared; 'agentspace-operator shared -Region us-east-2' makes one.";

/// The steps of a set-up on the host, in their order. The nth takes n seconds in a scripted run.
pub const SETUP_STEPS: [&str; 5] = ["install", "patch", "bootstrap", "swap", "rules"];

/// The last line of a Linux host's set-up whose patch run failed, after `<time> `, exactly.
pub const SETUP_PATCH_FAILED_LINE: &str =
    "setup done; the patch run failed, see the host's journal";

/// The names of a good set-up's own lines, but the localswim part's, whose place is not certain.
pub fn setup_names() -> Vec<String> {
    let mut names = vec!["setup begun".to_string()];
    names.extend(SETUP_STEPS.map(|_| "setup part".to_string()));
    names.push("setup done".to_string());
    names
}

/// The names of a full run's own lines on a Linux host whose set-up was good, `after` being those after it.
pub fn run_names(after: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = ["run begun", "deploy done", "start done"]
        .map(String::from)
        .into();
    names.extend(setup_names());
    names.extend(after.iter().map(|n| n.to_string()));
    names
}

/// One of a run's own lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    pub time: i64,
    pub step: String,
    pub outcome: String,
    /// The field between the outcome and the reason: `placed=<n>` or `lease=<id>`, for step 9.
    pub field: Option<String>,
    /// How long the step took, which a `done` line MUST have and no other line MAY.
    pub seconds: Option<u64>,
    pub reason: Option<String>,
    /// The line without its time and its `seconds`, which no test can know ahead.
    pub text: String,
    /// Whether the line is step 6's `sync done; the patch run failed, see the host's journal`
    /// (operator.md, provision, Its log; pin P27), or a set-up's `setup done` with the same words.
    pub patch_failed: bool,
}

impl LogLine {
    /// The step and outcome, `run begun` or `sync failed`.
    pub fn name(&self) -> String {
        format!("{} {}", self.step, self.outcome)
    }

    /// The `type=<type>` field of a `deploy` line, the type without its name.
    pub fn type_field(&self) -> Option<&str> {
        self.field.as_deref().and_then(|f| f.strip_prefix("type="))
    }
}

/// Reads one line as a run's own line, or `None` when it is not one (such as a program's output).
pub fn parse_log_line(line: &str) -> Option<LogLine> {
    let time = parse_utc(line.get(..20)?)?;
    let rest = line.get(20..)?.strip_prefix(' ')?;
    let (head, reason) = match rest.split_once(" reason=") {
        Some((h, r)) => (h, Some(r.to_string())),
        None => (rest, None),
    };
    // A `setup part` line keeps the host's own seconds in its field.
    let own = head.starts_with("setup part ");
    let (rest, seconds) = match head.rsplit_once(" seconds=").filter(|_| !own) {
        Some((h, n)) if n.bytes().all(|b| b.is_ascii_digit()) => (h, Some(n.parse().ok()?)),
        Some(_) => return None,
        None => (head, None),
    };
    let text = match &reason {
        Some(reason) => format!("{rest} reason={reason}"),
        None => rest.to_string(),
    };
    // The one line of a step with more after `done` (operator.md, provision, Its log; pin P27).
    if [PATCH_FAILED_LINE, SETUP_PATCH_FAILED_LINE].contains(&rest)
        && seconds.is_some()
        && reason.is_none()
    {
        return Some(LogLine {
            time,
            step: rest.split_once(' ')?.0.to_string(),
            outcome: "done".to_string(),
            field: None,
            seconds,
            reason: None,
            text,
            patch_failed: true,
        });
    }
    let (step, rest) = rest.split_once(' ')?;
    if ![
        "run",
        "deploy",
        "start",
        // From v1.19 (D244 B3): a Linux host's set-up, in place of `sync`, `bootstrap` and `resync`.
        "setup",
        "sync",
        "bootstrap",
        // From v1.0-T05 (D132): the second sync after the bootstrap.
        "resync",
        "record",
        "place",
    ]
    .contains(&step)
    {
        return None;
    }
    // Step 9's result: `place done placed=<n>`, and `place failed lease=<id>` for each lease it
    // left pending (the dev lead's interim reading of the T03 ruling, pending its wording).
    let (outcome, field) = match rest.split_once(' ') {
        Some((o, f)) => (o, Some(f.to_string())),
        None => (rest, None),
    };
    if seconds.is_some() != (outcome == "done") {
        return None;
    }
    if ![
        "begun", "done", "failed", "refused", "left", "warning", "aws", "unshared", "part", "lost",
    ]
    .contains(&outcome)
    {
        return None;
    }
    // `part` and `lost` are a set-up's alone, each with what it is of.
    if ["part", "lost"].contains(&outcome)
        && (step != "setup" || (outcome == "part") != field.is_some())
    {
        return None;
    }
    // `warning` is `resync`'s, from v1.2 (D138 S1), and `setup`'s: one line for each warning of the
    // install's, before the step's `done` or `failed`.
    if outcome == "warning" && !["resync", "setup"].contains(&step) {
        return None;
    }
    // `aws` is `deploy`'s alone, from v1.13: AWS's reason for a failed stack deploy, just before the
    // step's `failed` line (D193 X6).
    if outcome == "aws" && (step != "deploy" || reason.is_none()) {
        return None;
    }
    // `unshared` is `deploy`'s alone, from v1.19 (#0646).
    if outcome == "unshared" && (step != "deploy" || reason.as_deref() != Some(UNSHARED)) {
        return None;
    }
    // `refused` and `left` are `place`'s alone, from v0.09 (operator.md, provision, Its log; pin
    // P37).
    if ["refused", "left"].contains(&outcome) && step != "place" {
        return None;
    }
    if let Some(f) = &field {
        let lease = |f: &str| {
            f.strip_prefix("lease=")
                .is_some_and(|id| !id.is_empty() && !id.contains(' '))
        };
        let fits = match (step, outcome) {
            ("place", "done") => f
                .strip_prefix("placed=")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())),
            ("place", "failed" | "refused" | "left") => lease(f),
            // From v0.09, step 4's line carries `type=<type>` when step 4.3 found one (pin P24).
            ("setup", "part") => f
                .strip_prefix("name=")
                .and_then(|f| f.split_once(" seconds="))
                .is_some_and(|(name, n)| {
                    !name.is_empty()
                        && !name.contains(' ')
                        && !n.is_empty()
                        && n.bytes().all(|b| b.is_ascii_digit())
                }),
            ("deploy", "done" | "failed") => f
                .strip_prefix("type=")
                .is_some_and(|t| t.contains('.') && !t.contains(' ')),
            _ => false,
        };
        if !fits {
            return None;
        }
    }
    Some(LogLine {
        time,
        step: step.to_string(),
        outcome: outcome.to_string(),
        field,
        seconds,
        reason,
        text,
        patch_failed: false,
    })
}

impl Rig {
    /// The host's `provision.log` as text (output in another encoding reads lossily), or `None`
    /// when there is none.
    pub fn provision_log(&self, project: &str) -> Option<String> {
        fs::read(agentspace_hosts::host_log_path(&self.home, project))
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    /// The run's own lines in the host's log, in order, less each `deploy unshared` in its place, right
    /// before the `deploy` step's next line. provision.rs's test of the whole log holds that line.
    pub fn own_log_lines(&self, project: &str) -> Vec<LogLine> {
        let mut lines: Vec<LogLine> = self
            .provision_log(project)
            .unwrap_or_default()
            .lines()
            .filter_map(parse_log_line)
            .collect();
        let steps: Vec<String> = lines.iter().map(|l| l.step.clone()).collect();
        let mut n = 0;
        lines.retain(|l| {
            n += 1;
            l.outcome != "unshared" || steps.get(n).map(String::as_str) != Some("deploy")
        });
        lines
    }

    /// The names of the run's own lines, such as `run begun`, in order.
    pub fn own_log_names(&self, project: &str) -> Vec<String> {
        self.own_log_lines(project)
            .iter()
            .map(LogLine::name)
            .collect()
    }
}
