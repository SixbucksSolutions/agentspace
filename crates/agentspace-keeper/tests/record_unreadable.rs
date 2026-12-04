//! A holder record that cannot be read holds its host's turn (D138, ruling K2, card #0340;
//! docs/keeper.md, Trusting the record, item 1, and The order of a pass).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. The record is a real file,
//! held open by the test with read access, sharing delete only, so that the keeper's read of it
//! meets a sharing violation (Windows error 32), as a writer or a scanner holding it for a moment
//! makes it do. Such a turn MUST start nothing, MUST NOT log `lost`, and the next pass reads the
//! record again. From the third pass in a row that cannot read it, each pass logs one line,
//! `failed lease=- alias=- pid=- host=<host name> reason=The holder record could not be read in
//! <n> passes in a row: Windows error 32.`, and still starts nothing. A keeper counts the passes in
//! memory, per host; a one-pass run counts its one pass as the first.
#![cfg(windows)]

mod hosts_world;

use hosts_world::*;
use std::cell::RefCell;
use std::fs::File;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::rc::Rc;

/// Read access, sharing delete only: any other reader meets a sharing violation.
const FILE_SHARE_DELETE: u32 = 4;

fn hold_open(path: &Path) -> File {
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_DELETE)
        .open(path)
        .expect("The record can be held open")
}

/// A handle the test holds on the record, taken and let go by hooks between passes.
type Held = Rc<RefCell<Option<File>>>;

/// Holds swimcoach's record open from the `from`-th pass (as its lock is taken) and lets it go at
/// the `to`-th, if given.
fn hold_between(w: &World, held: &Held, from: usize, to: Option<usize>) {
    let h = held.clone();
    w.on("lock:pass", from, move |w| {
        *h.borrow_mut() = Some(hold_open(&w.record_path(SWIM)));
    });
    if let Some(to) = to {
        let h = held.clone();
        w.on("lock:pass", to, move |_| {
            h.borrow_mut().take();
        });
    }
}

fn unread(t: i64, n: u32) -> String {
    failed_turn(
        t,
        SWIM,
        &format!("The holder record could not be read in {n} passes in a row: Windows error 32."),
    )
}

/// A one-pass run over a record it cannot read, with a lease of the host ready: no start, no
/// line, exit 0, and the record is still there, whole.
// Plant: k2-start-allowed
#[test]
fn a_one_pass_run_that_cannot_read_the_record_starts_nothing_and_logs_nothing() {
    let w = World::new();
    w.registry(&[]);
    let s = Lease::new(SWIM, 1, FAR);
    w.set_leases(std::slice::from_ref(&s));
    w.plan_always(&s, World::hold(200, None));
    let rec = w.adopt(SWIM, 100, &s, None);
    let before = w.record_bytes(SWIM);
    let held = hold_open(&w.record_path(SWIM));
    let ran = w.pass();
    drop(held);
    assert_eq!(ran.exit, 0);
    assert_lines(&w, &ran, vec![]);
    assert!(w.starts().is_empty(), "A start was made");
    assert!(w.stops().is_empty(), "A stop was made");
    assert_eq!(w.record_bytes(SWIM), before, "The record was changed");
    assert!(w.is_alive(rec.pid));
}

/// A one-pass run over a record it cannot read, with no lease ready: today's `idle` line, as
/// conformance V8 of test-unmet-invalid-holder-record.ps1 reads it.
#[test]
fn a_one_pass_run_that_cannot_read_the_record_with_no_lease_logs_idle() {
    let w = World::new();
    w.registry(&[]);
    let s = Lease::new(SWIM, 1, FAR);
    w.adopt(SWIM, 100, &s, None);
    let held = hold_open(&w.record_path(SWIM));
    let ran = w.pass();
    drop(held);
    assert_eq!(ran.exit, 0);
    assert_lines(&w, &ran, vec![idle(0, SWIM)]);
    assert!(w.record_bytes(SWIM).is_some(), "The record was removed");
}

/// A keeper whose every pass cannot read the record, a lease ready: no line on the first two
/// passes, one `failed` line on each from the third, and never a start.
// Plant: k2-start-allowed, k2-no-failed-line
#[test]
fn a_keeper_logs_failed_from_the_third_pass_in_a_row_and_starts_nothing() {
    let w = World::new();
    w.registry(&[]);
    let s = Lease::new(SWIM, 1, FAR);
    w.set_leases(std::slice::from_ref(&s));
    w.plan_always(&s, World::hold(200, None));
    std::fs::write(w.record_path(SWIM), World::record_text(100, &s)).unwrap();
    let held: Held = Rc::default();
    hold_between(&w, &held, 1, None);
    let ran = w.watch(&["-MaxPasses", "4"]);
    held.borrow_mut().take();
    assert_eq!(ran.exit, 0);
    assert_lines(&w, &ran, vec![unread(60, 3), unread(90, 4)]);
    assert!(w.starts().is_empty(), "A start was made");
    assert_eq!(w.sleeps_secs(), vec![30, 30, 30]);
    assert!(w.record_bytes(SWIM).is_some(), "The record was removed");
}

/// A keeper that tracks a holder whose record it then cannot read: no `lost` line and no start
/// while it cannot, the `failed` line on the third pass, and the holder kept once the record is
/// let go.
// Plant: k2-lost-logged, k2-start-allowed
#[test]
fn a_keeper_that_tracks_a_holder_logs_no_lost_while_the_record_cannot_be_read() {
    let w = World::new();
    w.registry(&[]);
    let s = Lease::new(SWIM, 1, FAR);
    w.set_leases(std::slice::from_ref(&s));
    w.plan_always(&s, World::hold(200, None));
    let rec = w.adopt(SWIM, 100, &s, None);
    let held: Held = Rc::default();
    hold_between(&w, &held, 2, Some(5));
    let ran = w.watch(&["-MaxPasses", "5"]);
    held.borrow_mut().take();
    assert_eq!(ran.exit, 0);
    assert_lines(
        &w,
        &ran,
        vec![
            kept(0, SWIM, &s, 100),
            // t30 and t60: the record cannot be read; no line.
            unread(90, 3),
            kept(120, SWIM, &s, 100),
        ],
    );
    assert!(w.starts().is_empty(), "A start was made");
    assert!(w.stops().is_empty(), "A stop was made");
    assert!(w.is_alive(rec.pid));
}

/// swimcoach's lines alone, from board-holder.log.
fn swim_lines(w: &World) -> Vec<String> {
    let host = format!(" host={SWIM}");
    log_lines(w)
        .into_iter()
        .filter(|l| l.ends_with(&host) || l.contains(&format!("{host} ")))
        .collect()
}

/// Hooks for the reset cases: swimcoach's record, with no lease of it, held from the first pass,
/// gone for the third (let go and removed), then written again and held from the fourth on.
fn hold_then_gone_for_pass_three(w: &World, held: &Held, lease: &Lease) {
    std::fs::write(w.record_path(SWIM), World::record_text(100, lease)).unwrap();
    let h = held.clone();
    w.on("lock:pass", 1, move |w| {
        *h.borrow_mut() = Some(hold_open(&w.record_path(SWIM)));
    });
    let h = held.clone();
    w.on("lock:pass", 3, move |w| {
        h.borrow_mut().take();
        std::fs::remove_file(w.record_path(SWIM)).unwrap();
    });
    let h = held.clone();
    let text = World::record_text(100, lease);
    w.on("lock:pass", 4, move |w| {
        std::fs::write(w.record_path(SWIM), &text).unwrap();
        *h.borrow_mut() = Some(hold_open(&w.record_path(SWIM)));
    });
}

/// The lines swimcoach's turns log in the reset cases: idle on the two passes that cannot read
/// the record, none on the third, idle again on the fourth and fifth, which count from 1, and the
/// `failed` line on the sixth, the third in a row since the reset.
fn swim_after_reset() -> Vec<String> {
    [
        idle(0, SWIM),
        idle(30, SWIM),
        idle(90, SWIM),
        idle(120, SWIM),
        unread(150, 3),
    ]
    .iter()
    .map(|l| l.trim_end().to_string())
    .collect()
}

/// K2 as amended (D138, 2026-12-03): a pass that takes turns, but none on a host, sets that host's
/// count to 0, so the passes after it count from 1.
// Plant: k2-other-hosts-never-reset
#[test]
fn a_pass_with_turns_but_none_on_the_host_starts_its_count_again() {
    let w = World::new();
    w.registry(&["agentspace"]);
    let s = Lease::new(SWIM, 1, FAR);
    let a = Lease::new("agentspace", 2, FAR);
    w.set_leases(std::slice::from_ref(&a));
    w.plan_always(&a, World::hold(300, None));
    let held: Held = Rc::default();
    hold_then_gone_for_pass_three(&w, &held, &s);
    let ran = w.watch(&["-MaxPasses", "6"]);
    held.borrow_mut().take();
    assert_eq!(ran.exit, 0);
    assert_eq!(swim_lines(&w), swim_after_reset());
    assert!(
        log_lines(&w).iter().any(|l| l.contains("host=agentspace")),
        "agentspace's host took no turn"
    );
}

/// K2 as amended (D138, 2026-12-03): a pass that reaches its hosts and finds none sets every
/// host's count to 0, so the passes after it count from 1.
// Plant: k2-reset-only-with-turns
#[test]
fn a_pass_with_no_hosts_starts_the_count_again() {
    let w = World::new();
    w.registry(&[]);
    let s = Lease::new(SWIM, 1, FAR);
    let held: Held = Rc::default();
    hold_then_gone_for_pass_three(&w, &held, &s);
    let ran = w.watch(&["-MaxPasses", "6"]);
    held.borrow_mut().take();
    assert_eq!(ran.exit, 0);
    assert_eq!(swim_lines(&w), swim_after_reset());
    assert!(w.starts().is_empty(), "A start was made");
}

/// The count is of passes in a row: a pass that reads the record sets it to 0, so two passes
/// that cannot read it after one that could log no `failed` line.
// Plant: k2-count-never-reset
#[test]
fn a_pass_that_reads_the_record_starts_the_count_again() {
    let w = World::new();
    w.registry(&[]);
    let s = Lease::new(SWIM, 1, FAR);
    w.set_leases(std::slice::from_ref(&s));
    w.plan_always(&s, World::hold(200, None));
    w.adopt(SWIM, 100, &s, None);
    let held: Held = Rc::default();
    hold_between(&w, &held, 1, Some(3));
    hold_between(&w, &held, 4, None);
    let ran = w.watch(&["-MaxPasses", "5"]);
    held.borrow_mut().take();
    assert_eq!(ran.exit, 0);
    assert_lines(&w, &ran, vec![kept(60, SWIM, &s, 100)]);
    assert!(w.starts().is_empty(), "A start was made");
}
