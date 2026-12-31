//! The installed guide and its two companion pages (D261 G13 and G14).

mod common;

use common::run_str;

const GUIDE: &str = include_str!("../../../docs/using-agentspace.md");

#[test]
fn laptop_and_forwarded_requests_print_the_installed_pages_verbatim() {
    let pages: &[(&[&str], &str)] = &[
        (&["guide"], GUIDE),
        (&["guide", "--help"], GUIDE),
        (&["GUIDE", "-H"], GUIDE),
        (&["guide", "--help", "unknown"], GUIDE),
        (
            &["guide", "WINDOWS", "--help"],
            include_str!("../../../docs/on-a-windows-host.md"),
        ),
        (
            &["guide", "windows"],
            include_str!("../../../docs/on-a-windows-host.md"),
        ),
        (
            &["guide", "codex"],
            include_str!("../../../docs/codex-on-a-host.md"),
        ),
    ];
    for &(words, expected) in pages {
        for prefix in [&[][..], &["--asked-by", "demo"]] {
            let run = run_str(&[prefix, words].concat());
            assert_eq!(run.status, Some(0));
            assert!(run.said.is_empty() && run.stderr.is_empty());
            assert!(run.stdout == expected.as_bytes());
        }
    }
}

#[test]
fn unknown_pages_extra_words_and_a_second_caller_are_usage_errors() {
    for args in [
        &["guide", "linux"][..],
        &["guide", "linux", "--help"],
        &["guide", "--unknown"],
        &["guide", "codex", "windows"],
        &["--asked-by", "demo", "guide", "../README.md"],
        &["--asked-by", "demo", "guide", "--asked-by", "other"],
    ] {
        let run = run_str(args);
        assert_eq!(run.status, Some(2));
        assert!(run.stdout.is_empty());
        let error: serde_json::Value = serde_json::from_slice(&run.stderr).unwrap();
        assert!(error["code"] == "usage");
    }
}

#[test]
fn the_summary_opens_with_the_contract_and_fits_the_reading_limit() {
    assert_eq!(
        GUIDE.lines().find(|line| line.starts_with("## ")),
        Some("## The contract")
    );
    assert!(GUIDE.split_whitespace().count() <= 2500);
}
