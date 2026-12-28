//! The shared wait for a lock that was let go ([`common::free_within`]), which other crates' tests rest
//! on too: a take that never comes MUST be said, and one that comes late MUST be found.

mod common;

use common::{FREE_WITHIN, free_within};
use std::time::{Duration, Instant};

#[test]
fn a_take_that_never_comes_is_a_no_once_the_time_is_over() {
    let started = Instant::now();
    let limit = Duration::from_millis(100);
    let mut tries = 0;
    let is_free = free_within(limit, || {
        tries += 1;
        false
    });
    assert!(!is_free);
    assert!(started.elapsed() >= limit && tries > 1, "{tries} tries");
}

#[test]
fn a_take_that_comes_at_the_third_try_is_a_yes_at_once() {
    let mut tries = 0;
    let is_free = free_within(FREE_WITHIN, || {
        tries += 1;
        tries == 3
    });
    assert!(is_free);
    assert_eq!(tries, 3);
}

/// One try is always made, though no time is given.
#[test]
fn no_time_at_all_is_one_try() {
    assert!(free_within(Duration::ZERO, || true));
    assert!(!free_within(Duration::ZERO, || false));
}
