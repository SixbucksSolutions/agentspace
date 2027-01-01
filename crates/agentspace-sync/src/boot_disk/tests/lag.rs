//! Each describe endpoint has its own backlog of pre-write and transitional
//! answers. The assertions and writes always use the actual resources.

use super::*;

#[derive(Default)]
struct View {
    old: Vec<Value>,
    reads: usize,
    transition: Option<Vec<Value>>,
}

impl View {
    fn delay(&mut self, old: &[Value], reads: usize, transition: Option<Vec<Value>>) {
        self.old = old.to_vec();
        self.reads = reads;
        self.transition = transition;
    }

    fn read(&mut self) -> Option<Vec<Value>> {
        if self.reads > 0 {
            self.reads -= 1;
            return Some(self.old.clone());
        }
        self.transition.take()
    }
}

#[derive(Default)]
pub(super) struct Lag {
    pub(super) delays: Option<(usize, usize)>,
    pub(super) skew: i64,
    instance: View,
    by_id: View,
    by_snapshot: View,
    saves: View,
}

impl Lag {
    pub(super) fn settle(&mut self) {
        self.instance = View::default();
        self.by_id = View::default();
        self.by_snapshot = View::default();
        self.saves = View::default();
    }

    pub(super) fn read(&mut self, call: &Call) -> Option<Vec<Value>> {
        match call.operation {
            "describe-instances" => self.instance.read(),
            "describe-snapshots" => self.saves.read(),
            "describe-volumes" if call.args.iter().any(|a| a.starts_with("Name=snapshot-id")) => {
                self.by_snapshot.read()
            }
            "describe-volumes" => self.by_id.read(),
            _ => None,
        }
    }

    pub(super) fn before(&self, w: &World, op: &str) -> Vec<Value> {
        if self.delays.is_none() {
            Vec::new()
        } else if op.ends_with("-snapshot") {
            w.snapshots.borrow().clone()
        } else {
            w.volumes.borrow().clone()
        }
    }

    pub(super) fn publish(&mut self, w: &World, op: &str, old: &[Value]) {
        let Some((a, b)) = self.delays else { return };
        if op.ends_with("-snapshot") {
            self.saves
                .delay(old, if op == "create-snapshot" { a } else { b }, None);
            return;
        }
        let transition = match op {
            "attach-volume" | "detach-volume" => {
                let attaching = op == "attach-volume";
                let mut rows = if attaching {
                    w.volumes.borrow().clone()
                } else {
                    old.to_vec()
                };
                let root = rows.iter_mut().find(|v| at_root(v, w.device)).unwrap();
                root["Attachments"][0]["State"] = if attaching {
                    json!("attaching")
                } else {
                    json!("detaching")
                };
                Some(rows)
            }
            "create-volume" => {
                let mut rows = w.volumes.borrow().clone();
                rows.last_mut().unwrap()["State"] = json!("creating");
                Some(rows)
            }
            "delete-volume" => {
                let mut rows = old.to_vec();
                rows.first_mut().unwrap()["State"] = json!("deleting");
                Some(rows)
            }
            _ => None,
        };
        if matches!(
            op,
            "attach-volume" | "detach-volume" | "modify-instance-attribute"
        ) {
            self.instance.delay(old, a, transition.clone());
        }
        self.by_id.delay(old, b, transition.clone());
        self.by_snapshot.delay(old, a, transition);
    }
}

impl World {
    pub(in crate::boot_disk) fn lag(&self, instance_first: bool) {
        let mut lag = self.lag.borrow_mut();
        lag.delays = Some(if instance_first { (1, 4) } else { (4, 1) });
        lag.skew = if instance_first { -1 } else { 1 };
    }
}

#[test]
fn both_attachment_orders_return_and_set_the_attribute_once() {
    for first in [true, false] {
        let w = World::linux();
        w.away();
        w.lag(first);
        assert_eq!(w.back().unwrap(), Back::Restored { gib: 12 });
        w.ready();
        assert_eq!(w.count("modify-instance-attribute"), 1);
        assert_eq!(w.count("attach-volume"), 1);
        assert_eq!(w.count("create-volume"), 1);
    }
}

#[test]
fn a_return_after_sixty_inconclusive_reads_finishes_the_setting() {
    let w = World::linux();
    w.detach();
    w.lag.borrow_mut().delays = Some((1, 60));
    let error = w.back().unwrap_err();
    assert!(error.message.contains("did not finish attaching"));
    assert_eq!(w.count("attach-volume"), 1);
    assert_eq!(w.count("modify-instance-attribute"), 0);
    assert!(w.root().unwrap()["Attachments"][0]["DeleteOnTermination"] == false);
    w.lag(false);
    assert_eq!(w.back().unwrap(), Back::WasThere);
    assert_eq!(w.count("attach-volume"), 1);
    assert_eq!(w.count("modify-instance-attribute"), 1);
    w.ready();
}

#[test]
fn a_put_then_immediate_return_waits_out_every_write_in_either_order() {
    for first in [true, false] {
        let mut w = World::linux();
        w.save();
        w.relaunch();
        w.lag(first);
        w.save();
        assert_eq!(w.count("create-snapshot"), 2);
        assert_eq!(w.put(true), Step::Detaching);
        assert_eq!(w.count("delete-snapshot"), 1);
        assert_eq!(w.count("create-tags"), 1);
        assert_eq!(w.count("detach-volume"), 1);
        assert!(matches!(w.put(true), Step::Away { .. }));
        assert_eq!(w.count("delete-volume"), 1);
        assert_eq!(w.back().unwrap(), Back::Restored { gib: 12 });
        w.ready();
        assert!(matches!(w.put(true), Step::Nothing(_)));
    }
}

#[test]
fn a_changed_launch_rescues_the_source_after_both_views_settle() {
    for first in [true, false] {
        let mut w = World::linux();
        w.save();
        w.lag(first);
        w.change_on_detach = Some("2026-01-01T00:00:01Z");
        assert!(matches!(w.put(true), Step::Held(_)));
        assert_eq!(w.count("attach-volume"), 1);
        assert_eq!(w.count("delete-volume"), 0);
        w.ready();
    }
}

#[test]
fn neither_attachment_clock_can_make_a_stale_save_safe() {
    for first in [true, false] {
        let mut w = World::linux();
        w.save();
        w.lag(first);
        let at = if first { NOW } else { NOW - 1 };
        w.volumes.get_mut()[0]["Attachments"][0]["AttachTime"] = json!(format_time(at));
        assert!(matches!(w.put(true), Step::Nothing(_)));
        assert_eq!(w.count("detach-volume"), 0);
    }
}

#[test]
fn a_contradictory_attachment_stops_the_retry_on_the_first_read() {
    for key in ["InstanceId", "Device", "VolumeId"] {
        let mut w = World::linux();
        w.away();
        w.fail = Some("modify-instance-attribute");
        assert!(w.back().is_err());
        w.fail = None;
        let mut wrong = w.root().unwrap();
        wrong["Attachments"][0][key] = json!(match key {
            "InstanceId" => OTHER,
            "Device" => "/dev/sdf",
            _ => SECOND,
        });
        w.lag.borrow_mut().by_id.delay(&[wrong], 1, None);
        let writes = w.changes.get();
        assert!(w.back().is_err());
        assert_eq!(w.changes.get(), writes);
    }
}

#[test]
fn a_retry_with_only_the_volume_showing_the_attachment_never_attaches_twice() {
    let w = World::linux();
    w.detach();
    w.lag(false);
    w.interrupt.set(Some((w.changes.get() + 1, true)));
    assert!(w.back().is_err());
    w.interrupt.set(None);
    // The volume read has caught up while the machine still has no mapping.
    w.lag.borrow_mut().by_id = View::default();
    assert_eq!(w.back().unwrap(), Back::WasThere);
    assert_eq!(w.count("attach-volume"), 1);
    assert_eq!(w.count("modify-instance-attribute"), 1);
    w.ready();
}

#[test]
fn a_retry_finds_the_attachment_on_a_later_inventory_read() {
    let w = World::linux();
    w.detach();
    w.lag(false);
    w.interrupt.set(Some((w.changes.get() + 1, true)));
    assert!(w.back().is_err());
    w.interrupt.set(None);
    w.back().unwrap();
    assert_eq!(w.count("attach-volume"), 1);
    w.ready();
}

#[test]
fn even_a_single_foreign_candidate_prevents_attachment() {
    let w = World::linux();
    w.detach();
    let mut wrong = w.volumes.borrow()[0].clone();
    attach(&mut wrong, w.device, NOW, false);
    wrong["Attachments"][0]["InstanceId"] = json!(OTHER);
    w.lag.borrow_mut().by_id.delay(&[wrong], 1, None);
    assert!(w.back().is_err());
    assert_eq!(w.count("attach-volume"), 0);
}

#[test]
fn cleanup_and_put_wait_for_the_volume_view() {
    let mut w = World::linux();
    w.away();
    w.advance(10);
    w.back().unwrap();
    let mut stale = w.root().unwrap();
    stale["Attachments"][0]["State"] = json!("attaching");
    // The instance first reports an attached root, then briefly loses it.
    w.lag
        .borrow_mut()
        .instance
        .delay(&[w.root().unwrap()], 1, Some(vec![]));
    w.lag.borrow_mut().by_id.delay(&[stale.clone()], 3, None);
    assert!(matches!(w.put(true), Step::Nothing(_)));
    w.relaunch();
    w.lag.borrow_mut().by_id.delay(&[stale], 3, None);
    assert!(crate::boot_disk::cleanup(&w.host(), w.now).unwrap());
    w.ready();
}

#[test]
fn a_stale_mapping_after_a_lost_detach_reply_cannot_prove_a_return() {
    for first in [false, true] {
        let mut w = World::linux();
        w.save();
        w.lag(first);
        w.interrupt.set(Some((w.changes.get() + 2, true)));
        assert!(matches!(w.put(true), Step::Held(_)));
        assert!(w.root().is_none());
        w.interrupt.set(None);
        assert!(w.back().is_err());
        w.advance(5);
        assert_eq!(w.back().unwrap(), Back::Attached);
        w.ready();
    }
}

#[test]
fn the_sixtieth_volume_answer_can_confirm_the_return() {
    let w = World::linux();
    w.detach();
    w.lag.borrow_mut().delays = Some((4, 58));
    w.back().unwrap();
    w.ready();
}
