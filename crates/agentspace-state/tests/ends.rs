//! D265 H1–H4 and D266 P6. These tests ask about committed lease records only.
//! A failed operation that wrote nothing leaves the preceding answer in force.

mod common;

use agentspace_state::{Ends, Record, ends, ends_before_run, format_time, parse};
use agentspace_values::HostKey;
use common::{EXPIRES_UNIX, bytes_of};
use serde_json::Value;

const HOUR: i64 = 3600;
const SOURCE: &str = "maple-source";
const CACHE: &str = "maple-cache";

fn host() -> HostKey {
    HostKey::linux_arm64("demo")
}

fn id(n: usize) -> String {
    format!("{n:08}-0000-4000-8000-{n:012}")
}

// Times in the examples are hours from one fixed instant, except for second-by-second checks.
fn hour(n: i64) -> i64 {
    EXPIRES_UNIX + n * HOUR
}

fn stamp(n: i64) -> String {
    format_time(hour(n))
}

fn read(value: Value) -> Record {
    parse(&bytes_of(vec![value]))
        .expect("Valid test lease")
        .leases
        .remove(0)
}

fn lease(mut value: Value, start: i64) -> Record {
    value["created_at"] = stamp(start).into();
    value["disks_end"] = true.into();
    read(value)
}

fn pending(n: usize, start: i64) -> Record {
    lease(common::pending(&id(n), "demo"), start)
}

fn refused(n: usize, start: i64) -> Record {
    let mut value = common::unsatisfiable(&id(n), "demo");
    value["platform"] = "linux/arm64".into();
    lease(value, start)
}

fn ready(n: usize, start: i64, expiry: i64) -> Record {
    let mut value = common::ready(&id(n), "demo");
    value["expires_at"] = stamp(expiry).into();
    value["ttl_seconds"] = ((expiry - start) * HOUR).into();
    lease(value, start)
}

fn release(mut lease: Record, when: i64, keep: &[&str]) -> Record {
    lease.state = "released".into();
    lease.released_at = Some(stamp(when));
    lease.ssh = None;
    lease.retain = keep.iter().map(|s| (*s).to_owned()).collect();
    lease
}

fn silent(lease: Record, when: i64) -> Record {
    Record {
        silent: true,
        ..release(lease, when, &[])
    }
}

fn replacement(old: &Record, new: Record) -> Record {
    Record {
        continues: Some(old.id.clone()),
        ..new
    }
}

fn due(when: i64, names: &[&str]) -> Ends {
    Ends::Due {
        end: hour(when),
        keep: names.iter().map(|s| (*s).to_owned()).collect(),
    }
}

// Most rows have the same answer at the start of a run and at every other reading.
#[track_caller]
fn both(records: &[Record], now: i64, expected: Ends) {
    assert_eq!(ends(records, &host(), now), expected);
    assert_eq!(ends_before_run(records, &host(), now), expected);
}

#[test]
fn only_a_ready_lease_starts_a_hold() {
    both(&[], hour(0), Ends::Never);
    let waiting = pending(1, 0);
    // A retry, wait timeout or failed cleanup leaves this same pending record.
    assert_eq!(
        ends(std::slice::from_ref(&waiting), &host(), hour(2)),
        Ends::Live
    );
    for terminal in [
        refused(1, 0),
        release(waiting.clone(), 2, &[]),
        silent(waiting, 2),
    ] {
        both(std::slice::from_ref(&terminal), hour(3), Ends::Never);
        let earlier = release(ready(2, -2, 1), -1, &[SOURCE]);
        both(&[earlier, terminal], hour(3), due(-1, &[SOURCE]));
    }
    // A create that raced to ready before cleanup wrote its release did start a hold.
    both(&[release(ready(1, 0, 3), 2, &[])], hour(2), due(2, &[]));
}

#[test]
fn ready_on_creation_or_retry_expires_to_the_second_and_only_renew_moves_it() {
    let mut lease = ready(1, 0, 4);
    both(std::slice::from_ref(&lease), hour(4) - 1, Ends::Live);
    both(std::slice::from_ref(&lease), hour(4), due(4, &[]));
    lease.touched_at = Some(stamp(3));
    both(std::slice::from_ref(&lease), hour(4), due(4, &[]));
    lease.expires_at = Some(stamp(7));
    both(std::slice::from_ref(&lease), hour(4), Ends::Live);
    both(&[lease], hour(7), due(7, &[]));
}

#[test]
fn release_caps_the_end_and_only_a_timely_release_can_keep_a_disk() {
    let early = release(ready(1, 0, 5), 2, &[SOURCE]);
    both(std::slice::from_ref(&early), hour(2), due(2, &[SOURCE]));
    // Repeating a release leaves its first timestamp and names intact.
    both(&[early], hour(120), due(2, &[SOURCE]));
    for when in [5, 6] {
        both(&[release(ready(1, 0, 5), when, &[])], hour(6), due(5, &[]));
    }
}

#[test]
fn the_silent_hour_stops_the_host_but_an_explicit_release_can_still_keep_disks() {
    let stopped = silent(ready(1, 0, 8), 1);
    both(std::slice::from_ref(&stopped), hour(1), Ends::At(hour(8)));
    both(
        std::slice::from_ref(&stopped),
        hour(8) - 1,
        Ends::At(hour(8)),
    );
    both(std::slice::from_ref(&stopped), hour(8), due(8, &[]));
    let explicit = Record {
        silent: false,
        ..release(stopped, 7, &[CACHE])
    };
    both(&[explicit], hour(7), due(7, &[CACHE]));
}

#[test]
fn second_live_lease_vetoes_deletion() {
    let mut records = [release(ready(1, 0, 4), 2, &[SOURCE]), ready(2, 1, 5)];
    for _ in 0..2 {
        both(&records, hour(2), Ends::Live);
        both(&records, hour(5) - 1, Ends::Live);
        both(&records, hour(5), due(5, &[SOURCE]));
        records.reverse();
    }
}

#[test]
fn a_silent_lease_can_have_the_latest_end_despite_the_earliest_release() {
    let records = [
        release(ready(1, 3, 7), 6, &[SOURCE]),
        silent(ready(2, 0, 8), 1),
        release(ready(3, 4, 7), 5, &[CACHE, SOURCE]),
    ];
    both(&records, hour(6), Ends::At(hour(8)));
    both(&records, hour(8), due(8, &[CACHE, SOURCE]));
}

#[test]
fn every_expiry_in_the_last_hold_requires_a_second_clock() {
    let needs = |rows: &[Record]| agentspace_state::end_needs_clock(rows, &host(), hour(9));
    let release_at_eight = release(ready(1, 4, 12), 8, &[]);
    let earliest = ready(2, 2, 6);
    for other in [
        earliest.clone(),
        silent(earliest.clone(), 3),
        release(earliest.clone(), 6, &[]),
    ] {
        let rows = [other, release_at_eight.clone()];
        both(&rows, hour(9), due(8, &[]));
        assert!(needs(&rows));
    }
    assert!(!needs(&[
        release(earliest, 5, &[]),
        release_at_eight.clone()
    ]));
    assert!(!needs(&[ready(2, 1, 3), release_at_eight]));
}

#[test]
fn a_tie_joins_but_one_seconds_gap_starts_a_fresh_hold() {
    let first = release(ready(1, 0, 8), 2, &[SOURCE]);
    let bridge = ready(2, 2, 4);
    let last = release(ready(3, 4, 8), 6, &[CACHE]);
    let mut records = [last, first, bridge];
    both(&records, hour(6), due(6, &[SOURCE, CACHE]));
    records[0].created_at = format_time(hour(4) + 1);
    both(&records, hour(6), due(6, &[CACHE]));
}

#[test]
fn missing_disks_end_protects_the_hold() {
    // Read a pre-install record without the member. The later lease names the same host explicitly.
    let old = read(common::released_from_ready(&id(1), "demo"));
    both(std::slice::from_ref(&old), hour(2), Ends::Never);
    let mut new = ready(2, -1, 2);
    new.host = Some("architect".into());
    let mut records = [new, old];
    both(&records, hour(2), Ends::Never);
    records[0].created_at = stamp(0);
    both(&records, hour(2), due(2, &[]));
}

#[test]
fn each_part_of_the_host_key_matters_even_for_a_live_or_broken_record() {
    let mut held = ready(1, 0, 2);
    held.host = Some("maple-build".into());
    let target = HostKey::named("demo", "linux/arm64", "maple-build");
    let mut other_project = ready(2, 0, 5);
    other_project.host = held.host.clone();
    other_project.project = "elsewhere".into();
    let mut other_platform = pending(3, 0);
    other_platform.host = held.host.clone();
    other_platform.platform = "linux/amd64".into();
    let mut other_name = ready(4, 0, 4);
    other_name.created_at.clear();
    let records = [other_name, other_platform, other_project, held];
    assert_eq!(ends(&records, &target, hour(2)), due(2, &[]));
    assert_eq!(ends_before_run(&records, &target, hour(2)), due(2, &[]));
}

#[test]
fn windows_keeps_the_letters_named_by_any_release() {
    let target = HostKey::new("demo", "windows/amd64");
    let mut records = [
        release(ready(1, 0, 6), 2, &["D", "E"]),
        release(ready(2, 1, 6), 4, &["E", "F"]),
    ];
    for lease in &mut records {
        lease.platform = "windows/amd64".into();
        lease.profile = "agent-windows".into();
        lease.size = "l".into();
    }
    assert_eq!(ends(&records, &target, hour(4)), due(4, &["D", "E", "F"]));
}

#[test]
fn resize_continues_the_hold() {
    let old = release(ready(1, 0, 8), 2, &[]);
    let new = replacement(&old, pending(2, 2));
    let records = [old.clone(), new.clone()];
    // The resize and the replacement survive a wait failure together.
    both(&records, hour(3), Ends::Live);
    // If the replacement never became ready, its own explicit release still counts.
    both(
        &[old.clone(), release(new, 4, &[SOURCE])],
        hour(4),
        due(4, &[SOURCE]),
    );
    let placed = replacement(&old, ready(2, 2, 6));
    let records = [placed, old];
    both(&records, hour(5), Ends::Live);
    both(&records, hour(6), due(6, &[]));
}

#[test]
fn a_replacement_on_old_terms_protects_the_hold_even_without_an_expiry() {
    let old = release(ready(1, 0, 8), 2, &[]);
    let mut new = replacement(&old, release(pending(2, 2), 4, &[]));
    new.disks_end = false;
    both(&[old, new], hour(8), Ends::Never);
}

#[test]
fn a_failed_resize_keeps_the_hold_open_until_the_next_ready_lease() {
    let kept = release(ready(1, 0, 2), 1, &[SOURCE]);
    let old = release(ready(2, 0, 5), 2, &[]);
    for terminal in [refused(3, 2), silent(pending(3, 2), 3)] {
        let mut records = vec![kept.clone(), old.clone(), replacement(&old, terminal)];
        both(&records, hour(30), Ends::Never);
        records.insert(0, release(ready(4, 30, 40), 32, &[CACHE]));
        both(&records, hour(32), due(32, &[SOURCE, CACHE]));
    }
}

#[test]
fn sibling_finished_before_same_second_resize() {
    let first = release(ready(1, 0, 4), 2, &[]);
    let sibling = release(ready(2, 2, 4), 2, &[SOURCE]);
    let failed = replacement(&first, refused(3, 2));
    let mut records = vec![first, sibling, failed];
    both(&records, hour(3), Ends::Never);
    let mut later = ready(4, 2, 5);
    later.created_at = format_time(hour(2) + 1);
    records.push(later);
    both(&records, hour(5), due(5, &[SOURCE]));
}

#[test]
fn an_older_ebs_disk_named_fast_scratch_can_be_kept() {
    let old_name = "fast-scratch";
    let kept = release(ready(1, 0, 3), 2, &[old_name]);
    both(&[kept], hour(3), due(2, &[old_name]));
}

#[test]
fn resizing_a_pending_lease_does_not_create_a_hold_by_itself() {
    let first = release(pending(1, 0), 1, &[]);
    let next = replacement(&first, pending(2, 1));
    both(&[first.clone(), next.clone()], hour(2), Ends::Live);
    both(
        &[first.clone(), release(next, 2, &[])],
        hour(3),
        Ends::Never,
    );
    let placed = replacement(&first, ready(2, 1, 4));
    both(&[first, placed], hour(4), due(4, &[]));
}

#[test]
fn before_run_skips_only_later_pending() {
    let ended = release(ready(1, 0, 8), 2, &[SOURCE]);
    let mut arriving = pending(2, 3);
    arriving.created_at = format_time(hour(2) + 1);
    let records = [arriving, ended, pending(3, 4)];
    assert_eq!(ends(&records, &host(), hour(4)), Ends::Live);
    assert_eq!(
        ends_before_run(&records, &host(), hour(4)),
        due(2, &[SOURCE])
    );
}

#[test]
fn before_run_preserves_earlier_pending() {
    for start in [1, 2] {
        let records = [ready(1, 0, 2), pending(2, start), pending(3, 3)];
        both(&records, hour(4), Ends::Live);
    }
    // After a silent release the disk end can be later than the host's stop.
    let records = [silent(ready(1, 0, 6), 1), pending(2, 3)];
    both(&records, hour(6), Ends::Live);
}

#[test]
fn before_run_preserves_resize() {
    // A second resize continues a pending one, after the original ready record's release.
    let old = release(ready(1, 0, 8), 1, &[]);
    let first = replacement(&old, pending(2, 1));
    both(&[old.clone(), first.clone()], hour(2), Ends::Live);
    let middle = release(first, 2, &[]);
    let arriving = replacement(&middle, pending(3, 2));
    both(&[arriving, middle, old], hour(3), Ends::Live);
}

#[test]
fn before_run_preserves_ready() {
    both(
        &[ready(1, 0, 2), ready(2, 3, 8), pending(3, 4)],
        hour(4),
        Ends::Live,
    );
}

#[test]
fn unreadable_time_never_authorizes_deletion() {
    let released = release(ready(1, 0, 4), 2, &[]);
    let invalid = "2026-02-30T01:00:00Z".to_owned();
    for broken in [
        Record {
            expires_at: Some("not a time".into()),
            ..ready(1, 0, 4)
        },
        Record {
            expires_at: Some(invalid.clone()),
            ..released.clone()
        },
        Record {
            released_at: Some(invalid.clone()),
            ..released.clone()
        },
        Record {
            created_at: invalid,
            ..released
        },
    ] {
        both(&[broken], hour(5), Ends::Never);
    }
}

#[test]
fn missing_times_and_backwards_intervals_are_uncertain() {
    for broken in [
        Record {
            expires_at: None,
            ..ready(1, 0, 4)
        },
        Record {
            released_at: None,
            ..release(ready(1, 0, 4), 2, &[])
        },
        Record {
            created_at: stamp(5),
            ..ready(1, 0, 4)
        },
        release(ready(1, 1, 4), 0, &[]),
    ] {
        both(&[broken], hour(8), Ends::Never);
    }
}

#[test]
fn a_lost_or_cross_host_resize_link_is_uncertain() {
    let mut previous = release(ready(1, 0, 3), 1, &[]);
    let next = replacement(&previous, ready(2, 1, 4));
    both(std::slice::from_ref(&next), hour(4), Ends::Never);
    previous.host = Some("other-machine".into());
    both(&[previous, next], hour(4), Ends::Never);
}

// One independent choice for each of five slots. The reading is at hour 11.
// Ten alternatives per slot give 100,000 distinct files, without a random seed.
fn alternatives(slot: usize) -> [Record; 10] {
    let start = 2 * slot as i64;
    let short = ready(slot, start, start + 2);
    let long = ready(slot, start, 12);
    [
        refused(slot, start),
        release(pending(slot, start), start + 1, &[]),
        pending(slot, start),
        long.clone(),
        silent(long.clone(), start + 1),
        Record {
            disks_end: false,
            ..short.clone()
        },
        short,
        ready(slot, start, start + 1),
        release(long.clone(), start + 1, &[SOURCE]),
        release(long, start + 3, &[CACHE]),
    ]
}

// Color each hour of storage, then read the last uninterrupted run of colored hours.
// All endpoints in this search are whole hours. Touching intervals leave no empty hour.
// This oracle reads neither Record nor the crate's time or lease predicates.
fn expected(digits: [usize; 5]) -> Ends {
    let mut covered = [false; 12];
    for (slot, choice) in digits.into_iter().enumerate() {
        let start = 2 * slot;
        let end = match choice {
            0 | 1 => continue,
            2 | 3 => return Ends::Live,
            4 => 12,
            5 | 6 => start + 2,
            7 | 8 => start + 1,
            9 => start + 3,
            _ => unreachable!(),
        };
        covered[start..end].fill(true);
    }
    let Some(last) = covered.iter().rposition(|&yes| yes) else {
        return Ends::Never;
    };
    let first = covered[..last]
        .iter()
        .rposition(|&yes| !yes)
        .map_or(0, |i| i + 1);
    let mut keep = Vec::new();
    for (slot, choice) in digits.into_iter().enumerate() {
        if 2 * slot >= first {
            match choice {
                5 => return Ends::Never,
                8 => keep.push(SOURCE),
                9 => keep.push(CACHE),
                _ => {}
            }
        }
    }
    if last == 11 {
        Ends::At(hour(12))
    } else {
        due(last as i64 + 1, &keep)
    }
}

#[test]
fn search_one_hundred_thousand_lease_files_for_premature_ends() {
    let choices = [0, 1, 2, 3, 4].map(alternatives);
    let target = host();
    let mut counts = [0; 4];
    for file in 0..100_000 {
        let digits: [usize; 5] = [1, 10, 100, 1000, 10_000].map(|place| file / place % 10);
        let records = [4_usize, 0, 3, 1, 2].map(|slot| choices[slot][digits[slot]].clone());
        let want = expected(digits);
        counts[match want {
            Ends::Never => 0,
            Ends::Live => 1,
            Ends::At(_) => 2,
            Ends::Due { .. } => 3,
        }] += 1;
        assert_eq!(ends(&records, &target, hour(11)), want, "Example {file:05}");
    }
    // In particular, 10^5 - 8^5 include at least one live lease.
    assert_eq!(counts, [11_693, 67_232, 10_275, 10_800]);
}

#[test]
fn display_reports_future_holds_without_changing_the_decision_to_act() {
    use agentspace_state::{DisplayEnd, display_end};
    let now = hour(4);
    let first = release(ready(1, 0, 8), 3, &[SOURCE]);
    let second = ready(2, 2, 7);
    let mut records = vec![first, second];
    assert_eq!(
        display_end(&records, &host(), now),
        DisplayEnd::At {
            end: hour(7),
            keep: std::collections::BTreeSet::from([SOURCE.to_owned()]),
        }
    );
    assert_eq!(ends(&records, &host(), now), Ends::Live);
    records[0].disks_end = false;
    assert_eq!(display_end(&records, &host(), now), DisplayEnd::Stays);
    records[0].disks_end = true;
    records.push(pending(3, 4));
    assert_eq!(display_end(&records, &host(), now), DisplayEnd::Unknown);
    assert_eq!(ends(&records, &host(), now), Ends::Live);
    records[2] = records[1].clone();
    assert_eq!(display_end(&records, &host(), now), DisplayEnd::Unknown);
    assert_eq!(ends(&records, &host(), now), Ends::Never);
}
