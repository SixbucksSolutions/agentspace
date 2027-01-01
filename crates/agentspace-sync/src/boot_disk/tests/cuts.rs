//! Interrupted calls lose either the request or the reply. All later
//! calls fail until the next pass, so a retry cannot hide a cut.
use super::*;

impl World {
    fn whole_copy(&self) {
        let source = self
            .volumes
            .borrow()
            .iter()
            .any(|v| v["Generation"] == self.generation);
        let save = self
            .snapshots
            .borrow()
            .iter()
            .any(|s| s["Generation"] == self.generation && s["State"] == "completed");
        assert!(source || save, "Lost the last complete copy");
    }

    fn older_save(&mut self) {
        self.save();
        self.relaunch();
        self.changes.set(0);
        self.calls.get_mut().clear();
    }
}

#[test]
fn after_every_cut_of_the_put_a_lease_gets_the_current_disk() {
    let mut control = World::linux();
    control.older_save();
    control.away();
    for action in [
        "create-snapshot",
        "delete-snapshot",
        "create-tags",
        "detach-volume",
        "delete-volume",
    ] {
        assert!(control.count(action) > 0, "No control for {action}");
    }
    for n in 1..=control.changes.get() {
        for after in [false, true] {
            let mut w = World::linux();
            w.older_save();
            w.interrupt.set(Some((n, after)));
            for _ in 0..10 {
                w.put(true);
                w.whole_copy();
                if w.changes.get() >= n {
                    break;
                }
                w.complete();
            }
            assert_eq!(w.changes.get(), n);
            w.interrupt.set(None);
            w.back().unwrap();
            w.ready();
        }
    }
}

#[test]
fn a_retry_of_every_cut_return_uses_any_volume_already_made() {
    for from_source in [false, true] {
        let control = World::linux();
        if from_source {
            control.detach();
        } else {
            control.away();
        }
        let before = control.changes.get();
        control.back().unwrap();
        let actions = control.changes.get() - before;
        assert!(actions >= 2);
        for n in 1..=actions {
            for after in [false, true] {
                let w = World::linux();
                if from_source {
                    w.detach();
                } else {
                    w.away();
                }
                w.interrupt.set(Some((before + n, after)));
                assert!(w.back().is_err());
                assert_eq!(w.changes.get(), before + n);
                w.whole_copy();
                w.interrupt.set(None);
                w.back().unwrap();
                w.ready();
                assert_eq!(w.volumes.borrow().len(), 1);
                assert_eq!(w.snapshots.borrow().len(), 1);
            }
        }
    }
}

#[test]
fn a_repair_or_growth_after_saving_never_loses_the_later_contents() {
    for repair in [false, true] {
        let mut w = World::linux();
        w.save();
        if repair {
            w.repair();
        } else {
            w.grow();
        }
        for _ in 0..4 {
            w.put(true);
            w.whole_copy();
        }
        w.back().unwrap();
        w.ready();
    }
}
