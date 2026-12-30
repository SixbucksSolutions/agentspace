//! `cargo xtask decisions` run whole, on a planted git repository in a throwaway folder (#0687).
//! Every child process gets a throwaway home, and git reads no system or global configuration.

use std::path::Path;
use std::process::Output;

mod common;

use common::{Scratch, git, isolated, text};

const DECISIONS: &str = "# Decisions\n\n### D1. The unit is a lease\n";

const INDEX: &str = "# The index\n\n## Leases\n\n\
- [D1] **Holds.** The unit. **Before you** change it.\n\n\
[D1]: decisions.md#d1-the-unit-is-a-lease\n";

/// A repository holding the two documents. The index is not tracked, since it is read either way.
fn planted(scratch: &Scratch, decisions: &str, index: &str) {
    git(scratch, &["init", "--quiet"]);
    scratch.write("docs/decisions.md", decisions);
    scratch.write("docs/decisions-index.md", index);
}

fn decisions(scratch: &Scratch, folder: &Path) -> Output {
    isolated(env!("CARGO_BIN_EXE_xtask"), scratch, folder)
        .arg("decisions")
        .output()
        .expect("xtask runs")
}

#[test]
fn a_sound_index_exits_0_with_its_count() {
    let scratch = Scratch::new("decisions-sound");
    planted(&scratch, DECISIONS, INDEX);
    // Run from a subfolder: the two files are found from the repository's root.
    let out = decisions(&scratch, &scratch.repo().join("docs"));
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "Decisions: 1 in docs/decisions-index.md, 0 problems.\n"
    );
}

#[test]
fn a_problem_exits_1_naming_its_line() {
    let scratch = Scratch::new("decisions-broken");
    planted(&scratch, DECISIONS, &INDEX.replace("**Holds.**", "Holds."));
    let out = decisions(&scratch, &scratch.repo());
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "docs/decisions-index.md:5: This entry is not in the form \
         `- [Dn] **Holds.** What it is about. **Before you** change it.`\n"
    );
    assert_eq!(
        text(&out.stderr),
        "Decisions: 1 problem with 1 decisions.\n"
    );
}

#[test]
fn what_cannot_be_checked_exits_2() {
    let scratch = Scratch::new("decisions-cannot");
    let outside = decisions(&scratch, &scratch.home());
    assert_eq!(outside.status.code(), Some(2));
    assert!(
        text(&outside.stderr).starts_with("xtask: The decisions could not be read"),
        "{}",
        text(&outside.stderr)
    );

    git(&scratch, &["init", "--quiet"]);
    scratch.write("docs/decisions.md", DECISIONS);
    let missing = decisions(&scratch, &scratch.repo());
    assert_eq!(missing.status.code(), Some(2));
    assert_eq!(
        text(&missing.stderr),
        "xtask: docs/decisions-index.md could not be read.\n"
    );

    scratch.write("docs/decisions-index.md", INDEX);
    scratch.write("docs/decisions.md", "# Decisions\n");
    let none = decisions(&scratch, &scratch.repo());
    assert_eq!(none.status.code(), Some(2), "{}", text(&none.stdout));
    assert_eq!(
        text(&none.stderr),
        "xtask: No decision was found in docs/decisions.md, so nothing was checked.\n"
    );
    assert!(none.stdout.is_empty());
}

#[test]
fn the_command_line_takes_decisions_alone() {
    let args = |a: &[&str]| xtask::parse_args(a.iter().map(|s| s.to_string()));
    assert_eq!(args(&["decisions"]), Ok(xtask::Request::Decisions));
    assert_eq!(args(&["decisions", "-h"]), Ok(xtask::Request::Help));
    assert!(args(&["decisions", "docs"]).is_err());
    assert!(xtask::USAGE.contains("cargo xtask decisions"));
}
