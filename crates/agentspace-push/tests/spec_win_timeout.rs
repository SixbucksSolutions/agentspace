//! The push's 20-second limit, on Windows: a hung ssh, its whole tree, and nothing else
//! (docs/operator.md, What the laptop sends, steps 3 to 5).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! The stand-in hangs for 90 seconds, so only the push's limit can end it. The processes it starts
//! record their PIDs beside it, and a sibling that the test starts itself, and hands to nobody,
//! shows that only the ssh's tree is ended. A rig ends whatever the stand-in left when it drops.
//! The tests give ssh five seconds and the open pipe two. Where a test reads what the stand-in wrote
//! down, ssh gets long enough for a stand-in to start on a host that runs ten test programs at once. The constructor's real limits are
//! checked separately in `system.rs`.
#![cfg(windows)]

mod win_support;

use std::time::Duration;

use win_support::*;

/// For a stand-in whose start matters to no check.
const SHORT: Duration = Duration::from_secs(5);
/// For one that has to have read its stdin and started a child of its own. Five seconds were too few on
/// a busy Windows host (#0751): it was ended before it had written anything down.
const STARTED: Duration = Duration::from_secs(20);

fn timed_push(rig: &Rig, say: &FakeSay, limit: Duration, stdout_wait: Duration) -> Duration {
    rig.push_configured(say, DEFAULT_ALIAS, false, PUSH_HOST, |ssh| {
        ssh.with_limits(limit, stdout_wait)
    })
}

/// Six seconds are allowed for ending the tree under load, still less than the extra
/// ten seconds a push would take if it waited for stdout after a kill.
fn stopped_at(took: Duration, limit: Duration) -> bool {
    let early = limit.saturating_sub(Duration::from_millis(50));
    (early..=limit + Duration::from_secs(6)).contains(&took)
}

#[test]
fn a_hung_ssh_is_stopped_at_20_seconds_with_its_whole_tree_and_only_that_tree() {
    let mut rig = Rig::new();
    let sibling = rig.spawn_sibling();
    assert!(process_alive(sibling), "The sibling did not start");
    rig.scenario("hangtree");

    let say = FakeSay::person();
    let took = timed_push(&rig, &say, STARTED, Duration::from_secs(10));

    // The warning, and nothing recorded.
    assert_warnings(&say, &[TOOK_TOO_LONG], "A hung ssh");
    assert_eq!(say.progress_lines(), vec![SENDING.to_string()]);
    assert!(rig.stamp_bytes().is_none(), "A stamp was written");

    // The clock: stopped at the limit, and not after the 10 seconds that apply only to an ssh that
    // exited (step 5: never after a kill).
    assert!(
        stopped_at(took, STARTED),
        "The push took {:.1} seconds: the hung ssh was not stopped at the limit",
        took.as_secs_f64()
    );

    // The content was written and stdin closed inside the clock, so the stand-in read it all.
    assert!(
        without_bom(&rig.stdin(1)) == rig.content().as_bytes(),
        "The hung stand-in did not receive the content"
    );

    // The whole tree is gone: the stand-in's script host, and the child it started itself.
    let tree: Vec<Proc> = rig
        .procs_tagged("ssh")
        .into_iter()
        .chain(rig.procs_tagged("child"))
        .collect();
    assert_eq!(tree.len(), 2, "The stand-in did not record its tree");
    assert!(
        wait_all_gone(&tree, Duration::from_secs(3)),
        "A process of the ssh's tree is still running"
    );

    // Only that tree: the test's own sibling survives.
    assert!(
        process_alive(sibling),
        "A process that is no part of the ssh's tree was ended"
    );

    // Nothing was recorded, so the next push is due and goes through.
    rig.scenario("ok");
    let again = rig.up();
    assert_warnings(&again, &[], "The push after a hang");
    assert!(rig.stamp_matches(DEFAULT_ZONE));
}

#[test]
fn an_ssh_that_never_reads_its_stdin_is_cut_off_by_the_same_limit() {
    // The base is exactly `http://127.0.0.1:PORT`, so the content is a few bytes and no longer
    // fills a pipe's buffer. The stand-in's `noread` scenario neither reads its stdin nor exits,
    // so the push's own 20-second limit is what ends it, whether the write completed or not.
    let rig = Rig::new();
    rig.scenario("noread");

    let say = FakeSay::person();
    let took = timed_push(&rig, &say, STARTED, Duration::from_secs(10));

    assert_warnings(&say, &[TOOK_TOO_LONG], "An ssh that never reads its stdin");
    assert!(
        stopped_at(took, STARTED),
        "The push took {:.1} seconds: a blocked write was not cut off at the limit",
        took.as_secs_f64()
    );
    assert!(rig.stamp_bytes().is_none(), "A stamp was written");
    let tree = rig.procs_tagged("ssh");
    assert_eq!(tree.len(), 1);
    assert!(
        wait_all_gone(&tree, Duration::from_secs(3)),
        "The ssh is still running"
    );
}

#[test]
fn a_hung_ssh_with_no_child_is_stopped_too_and_a_sibling_survives() {
    let mut rig = Rig::new();
    let sibling = rig.spawn_sibling();
    rig.scenario("hang");
    let say = FakeSay::person();
    let took = timed_push(&rig, &say, SHORT, Duration::from_secs(10));
    assert_warnings(&say, &[TOOK_TOO_LONG], "A hung ssh");
    assert!(stopped_at(took, SHORT));
    assert!(wait_all_gone(
        &rig.procs_tagged("ssh"),
        Duration::from_secs(3)
    ));
    assert!(
        process_alive(sibling),
        "A process outside the tree was ended"
    );
}

#[test]
fn an_ssh_that_exits_but_leaves_a_child_holding_stdout_is_not_waited_for_until_the_child_ends() {
    let rig = Rig::new();
    rig.scenario("holdstdout");
    let say = FakeSay::person();
    let took = timed_push(&rig, &say, STARTED, Duration::from_secs(2));
    let holder = rig.procs_tagged("holder");
    // Watched for a while: a process that ends closes the pipe before it counts as ended, so a push that
    // waited for its end could still find it alive at first (seen with a build that waits without a bound).
    let still_held = !wait_all_gone(&holder, Duration::from_secs(3));

    // The ssh exited 0 on its own and printed nothing: no confirmation, not the time-out warning.
    assert_warnings(
        &say,
        &[NOT_CONFIRMED],
        "An ssh that exited and left stdout open",
    );
    // The child holds the stdout for 90 seconds from its start, and the push's two limits come to 22
    // from the ssh's, so a push that keeps them returns while the child still runs, however long the
    // stand-in took to start.
    assert_eq!(holder.len(), 1, "The stand-in did not record its child");
    assert!(
        still_held,
        "The push waited for the child that holds stdout to its end: the wait is bounded"
    );
    // The second wait is two seconds, after an ssh that exits by itself as soon as it has started.
    let secs = took.as_secs_f64();
    assert!(
        (1.95..=24.0).contains(&secs),
        "The push took {secs:.1} seconds with an open stdout"
    );
    assert!(rig.stamp_bytes().is_none(), "A stamp was written");
}

fn without_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(bytes)
}
