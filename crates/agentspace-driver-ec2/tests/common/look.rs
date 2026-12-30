//! The look a release's line ends with (docs/driver.md, "Where the count is logged"; D172 K11,
//! #0472): one reading of it for the crate's own tests (src/release_tests.rs, src/stop.rs and
//! src/walk.rs) and its integration tests.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.

/// The text of one line of `release.log`, what follows `lease=<id> `, without its look, which is
/// checked first:
/// - **A stop's line**, `stop asked ...`, and the line of a release that could not delete the lease's files,
///   `release failed reason=...`, MUST have none on any platform.
/// - **A release's line, on Windows,** MUST end with ` last-look=<digits>` after its final period,
///   since a walk there reads the process list, and is given back without it.
/// - **A release that left a process running fails here**, with how many: no test that reads its line
///   through this expects one (` left=<digits>`; D252 A15, #0677).
/// - **Off Windows** no walk reads a list, so the line MUST have none, and is given back whole.
pub fn checked_text(text: &str) -> String {
    const FIELD: &str = " last-look=";
    let has_none = ["stop asked ", "release failed reason="];
    if has_none.iter().any(|start| text.starts_with(start)) || !cfg!(windows) {
        assert!(!text.contains("last-look"), "The line has a look");
        assert!(!text.contains(" left="), "The line counts what is left");
        return text.to_string();
    }
    let (line, look) = text
        .split_once(FIELD)
        .expect("The release's line ends with its last look");
    assert!(
        !look.is_empty() && look.bytes().all(|b| b.is_ascii_digit()),
        "The look is not decimal digits, the last thing on the line"
    );
    if let Some((_, left)) = line.rsplit_once(" left=") {
        assert!(
            !left.is_empty() && left.bytes().all(|b| b.is_ascii_digit()),
            "What is left is not decimal digits, the last thing before the look"
        );
        panic!("The release left {left} process(es) running below the lease's connections");
    }
    assert!(line.ends_with('.'), "The look follows the final period");
    line.to_string()
}
