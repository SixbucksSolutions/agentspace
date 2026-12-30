//! The tests' own reader of a provisioning run's log, `common/provlog.rs`, which the tests of whole runs
//! read it with (docs/operator.md, provision, Its log; D244 B10). Those runs are Windows's alone, and this
//! test is every system's, so it takes the reader without the rest of `common`.

#[path = "common/provlog.rs"]
pub mod provlog;
#[path = "common/times.rs"]
mod times;

use provlog::{SETUP_PATCH_FAILED_LINE, parse_log_line};

/// What the reader needs of `common`'s own.
pub struct Rig {
    home: std::path::PathBuf,
}

/// The log's reader itself (D244 B10): a `done` line has its whole seconds last, before a reason, and no
/// other line has any, so a line that breaks either is none of the run's own.
#[test]
fn a_log_line_is_read_only_with_its_seconds_where_they_belong() {
    let read = |rest: &str| parse_log_line(&format!("2026-12-28T10:00:00Z {rest}"));
    for (rest, seconds, text) in [
        ("run done seconds=203", Some(203), "run done"),
        (
            "deploy done type=m9g.2xlarge seconds=39",
            Some(39),
            "deploy done type=m9g.2xlarge",
        ),
        (
            "place done placed=1 seconds=0",
            Some(0),
            "place done placed=1",
        ),
        (
            "setup done; the patch run failed, see the host's journal seconds=5",
            Some(5),
            SETUP_PATCH_FAILED_LINE,
        ),
        (
            "setup failed reason=It took seconds=9",
            None,
            "setup failed reason=It took seconds=9",
        ),
        ("run begun", None, "run begun"),
        // A set-up's part holds the host's own seconds, which stay in its text (D244 B3).
        (
            "setup part name=patch seconds=3",
            None,
            "setup part name=patch seconds=3",
        ),
        ("setup done seconds=44", Some(44), "setup done"),
    ] {
        let line = read(rest).unwrap_or_else(|| panic!("{rest}"));
        assert_eq!((line.seconds, line.text.as_str()), (seconds, text));
    }
    for rest in [
        "run done",
        "deploy done type=m9g.2xlarge",
        "setup done; the patch run failed, see the host's journal",
        // Lines of the way hosts were set up before.
        "sync done seconds=1",
        "resync done seconds=1",
        "run done seconds=",
        "run done seconds=-1",
        "run done seconds=+1",
        "run done seconds=1.5",
        "run done seconds=9s",
        "run done seconds=9 ",
        "deploy done seconds=39 type=m9g.2xlarge",
        "run begun seconds=0",
        "setup failed seconds=3 reason=Why.",
        "place left lease=x seconds=1",
        "setup part name=patch",
        "setup part seconds=3",
        "setup lost seconds=3 reason=Why.",
    ] {
        assert_eq!(read(rest), None, "{rest}");
    }
}

/// The Windows provisioning tests rely on this reader to distinguish a retained stack from
/// a failure before the existence check (D257 F11).
#[test]
fn a_kept_stack_needs_its_name_and_the_reason() {
    let read = |rest: &str| parse_log_line(&format!("2026-12-28T10:00:00Z {rest}"));
    let line = read(
        "deploy kept stack=agentspace-host-demo reason=The stack's identity could not be read.",
    )
    .unwrap();
    assert_eq!(line.name(), "deploy kept");
    assert_eq!(line.field.as_deref(), Some("stack=agentspace-host-demo"));
    assert_eq!(
        line.reason.as_deref(),
        Some("The stack's identity could not be read.")
    );
    for rest in [
        "deploy kept reason=Why.",
        "deploy kept stack= reason=Why.",
        "deploy kept stack=demo extra reason=Why.",
        "deploy kept type=demo reason=Why.",
        "deploy kept stack=demo",
        "deploy kept stack=demo reason=",
        "setup kept stack=demo reason=Why.",
    ] {
        assert_eq!(read(rest), None, "{rest}");
    }
}
