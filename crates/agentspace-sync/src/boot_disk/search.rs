//! A reproducible search over real decisions and simulated EC2. A lost
//! reply applies the write and then fails every call until the next pass.
//! Within each operation the two views lag independently. Five simulated
//! seconds between passes drain all delayed replies, even after a cut.

use super::{Back, put, restore, tests::World};

fn check(w: &World, seed: u64, step: usize) {
    let generation = w.generation;
    let source = w
        .volumes
        .borrow()
        .iter()
        .any(|v| v["Generation"] == generation);
    let saved = w
        .snapshots
        .borrow()
        .iter()
        .any(|s| s["State"] == "completed" && s["Generation"] == generation);
    assert!(
        source || saved,
        "Lost the only copy at seed {seed}, step {step}"
    );
    if let Some(root) = w.root() {
        assert!(
            root["Generation"] == generation,
            "Old boot at seed {seed}, step {step}"
        );
    }
}

fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

fn batch(first: u64) {
    let mut w = World::linux();
    let mut attaches = 0;
    let mut restores = 0;
    let mut cuts = 0;
    for seed in first..first + 12_500 {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        w.reset();
        w.lag(seed % 2 == 0);
        for step in 0..12 {
            w.advance(5);
            let bits = next(&mut state);
            let choice = bits % 12;
            let cut = w.changes.get() + 1 + ((bits >> 12) as usize % 3);
            if bits & 0x30 == 0 {
                w.interrupt.set(Some((cut, bits & 0x40 != 0)));
            }
            match choice {
                0..=4 => {
                    put::run(&w.host(), true, false, false);
                    if bits & 0x80 != 0 {
                        w.complete();
                    }
                }
                5 | 6 => match restore::back(&w.host()) {
                    Ok(Back::Restored { .. }) => restores += 1,
                    Ok(Back::Attached) => attaches += 1,
                    _ => (),
                },
                7 => w.relaunch(),
                8 => w.grow(),
                9 => w.repair(),
                10 => w.complete(),
                _ => {
                    let _ = super::cleanup(&w.host(), w.now - 1);
                }
            }
            if w.interrupt.take().is_some() && w.changes.get() >= cut {
                cuts += 1;
            }
            check(&w, seed, step);
        }
        w.advance(5);
        // Every final state produced by these actions permits a lease.
        assert!(restore::back(&w.host()).is_ok(), "No return at seed {seed}");
        check(&w, seed, 12);
        assert!(
            w.root()
                .is_some_and(|d| d["Attachments"][0]["DeleteOnTermination"] == true)
        );
    }
    assert!(attaches > 0 && restores > 0 && cuts > 0);
}

#[test]
fn a_hundred_thousand_sequences_leave_a_whole_copy_and_return_the_latest() {
    std::thread::scope(|group| {
        for i in 0..8 {
            group.spawn(move || batch(1 + 12_500 * i));
        }
    });
}
