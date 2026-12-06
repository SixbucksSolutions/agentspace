//! The one judgment of `ca`'s output for the signed rig (D141 A10, #0321), shown on planted
//! outputs: the exact elevated refusal is a skip, another failure is a failure, and exit 0 is a
//! made CA. The judgment has no Windows dependency, so these cases run on every platform, and no
//! elevated run is needed to show it.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.

#[path = "common/ca_verdict.rs"]
mod ca_verdict;

use ca_verdict::{CaVerdict, ELEVATED_REFUSAL, SKIP_LINE, judge_ca, settle_with};

/// A real failure of `ca`'s step 1 (crates/agentspace-ca/src/lib.rs), on a made-up path.
const KEYGEN_MISSING: &str = "agentspace: C:\\Windows\\System32\\OpenSSH\\ssh-keygen.exe is missing; install the Windows OpenSSH client.";

fn failed(verdict: &CaVerdict) -> bool {
    matches!(verdict, CaVerdict::Failed(_))
}

#[test]
fn the_exact_elevated_refusal_at_exit_1_is_a_skip() {
    assert_eq!(
        judge_ca(Some(1), &format!("{ELEVATED_REFUSAL}\n")),
        CaVerdict::Elevated
    );
}

#[test]
fn the_refusal_ended_by_crlf_is_still_the_whole_line() {
    assert_eq!(
        judge_ca(Some(1), &format!("{ELEVATED_REFUSAL}\r\n")),
        CaVerdict::Elevated
    );
}

#[test]
fn another_failure_at_exit_1_is_a_failure() {
    assert!(failed(&judge_ca(Some(1), &format!("{KEYGEN_MISSING}\n"))));
}

#[test]
fn the_refusal_merely_quoted_inside_a_longer_line_is_a_failure() {
    let quoted =
        format!("agentspace: Could not run ca: \"{ELEVATED_REFUSAL}\" was not expected.\n");
    assert!(failed(&judge_ca(Some(1), &quoted)));
}

#[test]
fn the_refusal_followed_by_another_failure_line_is_a_failure() {
    let text = format!("{ELEVATED_REFUSAL}\n{KEYGEN_MISSING}\n");
    assert!(failed(&judge_ca(Some(1), &text)));
}

#[test]
fn a_line_that_only_mentions_an_elevated_shell_is_a_failure() {
    assert!(failed(&judge_ca(
        Some(1),
        "agentspace: something about an elevated shell went wrong.\n"
    )));
}

#[test]
fn the_refusal_at_a_code_the_operator_never_gives_or_none_is_a_failure() {
    let text = format!("{ELEVATED_REFUSAL}\n");
    assert!(failed(&judge_ca(Some(2), &text)));
    assert!(failed(&judge_ca(Some(-1), &text)));
    assert!(failed(&judge_ca(None, &text)));
}

#[test]
fn exit_0_is_made_whatever_stderr_holds() {
    assert_eq!(
        judge_ca(
            Some(0),
            "Creating the agentspace SSH CA in <home>\\.agentspace\\ca...\n"
        ),
        CaVerdict::Made
    );
    assert_eq!(judge_ca(Some(0), ""), CaVerdict::Made);
}

// The cases below call `settle_with`, never `settle`: a planted refusal MUST NOT print the real
// skip line, which the laptop runner counts as a skipped case.

#[test]
fn settle_goes_on_when_made_and_skips_when_elevated() {
    let skipped = std::cell::Cell::new(0);
    let skip = || skipped.set(skipped.get() + 1);
    assert!(settle_with(
        Some(0),
        "",
        |_| unreachable!("nothing is shown"),
        skip
    ));
    assert_eq!(skipped.get(), 0, "a made CA is no skip");
    assert!(!settle_with(
        Some(1),
        &format!("{ELEVATED_REFUSAL}\n"),
        |_| unreachable!("nothing is shown"),
        skip
    ));
    assert_eq!(skipped.get(), 1, "the refusal is one skip");
}

#[test]
fn settle_fails_another_failure_and_shows_only_the_masked_stderr() {
    let planted = "agentspace: Could not create PLANTED-SECRET-PATH\\ca: Access is denied.\n";
    let caught = std::panic::catch_unwind(|| {
        settle_with(
            Some(1),
            planted,
            |text| text.replace("PLANTED-SECRET-PATH", "<masked>"),
            || panic!("another failure is no skip"),
        )
    });
    let payload = caught.expect_err("another failure of ca MUST fail the case");
    let message = payload
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_default();
    assert!(
        message.contains("<masked>\\ca: Access is denied."),
        "the masked stderr is shown"
    );
    assert!(
        !message.contains("PLANTED-SECRET-PATH"),
        "the unmasked stderr is never shown"
    );
}

#[test]
fn the_mask_hides_planted_names_longest_first() {
    let values = vec![
        ("C:\\Users\\planted-user".to_string(), "<USERPROFILE>"),
        ("planted-user".to_string(), "<USERNAME>"),
        (String::new(), "<USERDOMAIN>"),
    ];
    let text = "agentspace: icacls could not lock C:\\Users\\planted-user\\x to HOST\\planted-user: denied";
    assert_eq!(
        ca_verdict::mask_values(text, &values),
        "agentspace: icacls could not lock <USERPROFILE>\\x to HOST\\<USERNAME>: denied"
    );
}

#[test]
fn the_skip_line_is_the_one_the_runner_counts() {
    assert!(SKIP_LINE.starts_with("skipped: "));
    assert_eq!(
        SKIP_LINE,
        "skipped: the test process is elevated, so ca refuses to create a CA"
    );
}
