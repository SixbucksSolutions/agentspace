//! The same account survives each simulated interruption. Only a completed
//! stack deletion allows the boot inventories to be touched (D268 J19).

use super::*;

fn volume() -> Value {
    json!({
        "VolumeId":"vol-0123456789abcdef0", "State":"available", "Attachments":[],
        "Encrypted":true, "VolumeType":"gp3",
        "Tags":[
            {"Key":"agentspace-boot", "Value":"demo"},
            {"Key":"agentspace-boot-machine", "Value":INSTANCE}
        ]
    })
}

fn snapshot() -> Value {
    json!({
        "SnapshotId":"snap-0123456789abcdef0", "VolumeId":"vol-0123456789abcdef0",
        "StartTime":"2026-12-31T12:00:00Z", "State":"completed", "Encrypted":true, "VolumeSize":12,
        "Tags":[
            {"Key":"agentspace-boot", "Value":"demo"},
            {"Key":"agentspace-boot-machine", "Value":"i-0123456789abcdef1"},
            {"Key":"agentspace-boot-launch", "Value":"2026-12-31T00:00:00Z"}
        ]
    })
}

struct Account {
    stack: Cell<bool>,
    disks: RefCell<Vec<Value>>,
    saves: RefCell<Vec<Value>>,
    calls: Cell<usize>,
    cut: Cell<Option<(usize, bool)>>,
    ignore_delete: Cell<bool>,
}

impl Account {
    fn new() -> Self {
        Self {
            stack: Cell::new(true),
            disks: RefCell::new(vec![volume()]),
            saves: RefCell::new(vec![snapshot()]),
            calls: Cell::new(0),
            cut: Cell::new(None),
            ignore_delete: Cell::new(false),
        }
    }

    fn answer(&self, call: &Call) -> Result<Value, AwsError> {
        let own = "Name=tag:agentspace-boot,Values=demo";
        match call.operation {
            "describe-stacks" if self.stack.get() => status("CREATE_COMPLETE"),
            "describe-stacks" => gone(),
            "delete-stack" => {
                assert!(self.stack.replace(false));
                deleted()
            }
            "describe-volumes"
                if call
                    .args
                    .contains(&"Name=tag:agentspace-project,Values=demo") =>
            {
                Ok(json!({"Volumes":[]}))
            }
            "describe-snapshots" if call.args.contains(&"Name=tag-key,Values=agentspace-kept") => {
                Ok(json!({"Snapshots":[]}))
            }
            op => {
                assert!(!self.stack.get(), "Boot cleanup preceded stack deletion");
                match op {
                    "describe-volumes" => {
                        assert_eq!(call.args, ["--filters", own]);
                        Ok(json!({"Volumes":*self.disks.borrow()}))
                    }
                    "describe-snapshots" => {
                        assert_eq!(call.args, ["--owner-ids", "self", "--filters", own]);
                        Ok(json!({"Snapshots":*self.saves.borrow()}))
                    }
                    "delete-volume" => {
                        assert!(call.args == ["--volume-id", "vol-0123456789abcdef0"]);
                        assert!(self.disks.borrow_mut().pop().is_some());
                        deleted()
                    }
                    "delete-snapshot" => {
                        assert!(call.args == ["--snapshot-id", "snap-0123456789abcdef0"]);
                        if !self.ignore_delete.get() {
                            assert!(self.saves.borrow_mut().pop().is_some());
                        }
                        deleted()
                    }
                    _ => panic!("Unexpected operation"),
                }
            }
        }
    }
}

impl Aws for Account {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        let index = self.calls.get();
        self.calls.set(index + 1);
        let cut = || Err(AwsError::Failed("The call was interrupted.".into()));
        if self.cut.get() == Some((index, false)) {
            return cut();
        }
        let answer = self.answer(call);
        if self.cut.get() == Some((index, true)) {
            return cut();
        }
        answer
    }
}

#[test]
fn retire_after_a_cut_at_each_call_leaves_no_boot_snapshot_or_volume() {
    for with_source in [true, false] {
        let account = || {
            let a = Account::new();
            if !with_source {
                a.disks.borrow_mut().clear();
            }
            a
        };
        let whole = account();
        let w = World::new("retire-boot-whole", LINUX_ARM64);
        w.retire(&whole, &TestClock::default(), false).0.unwrap();
        assert!(
            whole.saves.borrow().is_empty(),
            "The boot snapshot survived retire"
        );
        assert!(
            whole.disks.borrow().is_empty(),
            "A boot volume survived retire"
        );
        assert!(!whole.stack.get() && w.record().is_none());
        for index in 0..whole.calls.get() {
            for after in [false, true] {
                let w = World::new("retire-boot-cut", LINUX_ARM64);
                w.make_laptop_files();
                let a = account();
                a.cut.set(Some((index, after)));
                assert!(w.retire(&a, &TestClock::default(), false).0.is_err());
                assert!(w.record().is_some() && w.folder().join("boot-disk.json").is_file());
                a.cut.set(None);
                w.retire(&a, &TestClock::default(), false).0.unwrap();
                assert!(a.saves.borrow().is_empty() && a.disks.borrow().is_empty());
                assert!(!a.stack.get() && w.record().is_none() && w.left().is_empty());
            }
        }
    }
}

#[test]
fn doubtful_boot_inventory_keeps_both_the_resources_and_record() {
    for bad in 0..7 {
        let w = World::new("retire-boot-doubt", LINUX_ARM64);
        let a = Account::new();
        match bad {
            0 => a.disks.borrow_mut()[0]["Attachments"] = json!([{"State":"attached"}]),
            1 => a.disks.borrow_mut()[0]["Tags"][0]["Value"] = json!("demo.linux-arm64.build"),
            2 => a.saves.borrow_mut()[0]["Tags"][0]["Value"] = json!("demo.windows-amd64"),
            3 => a.disks.borrow_mut()[0]["Tags"][1]["Key"] = json!("agentspace-project"),
            4 => a.saves.borrow_mut()[0]["Tags"][1]["Key"] = json!("agentspace-kept"),
            5 => a.disks.borrow_mut().push(volume()),
            _ => a.saves.borrow_mut().push(snapshot()),
        }
        let before = (a.disks.borrow().clone(), a.saves.borrow().clone());
        let clock = TestClock::default();
        let why = w.retire(&a, &clock, false).0.unwrap_err();
        if bad == 0 {
            assert!(clock.now() >= Duration::from_secs(60));
            assert!(why.message.contains("still attached"));
        }
        assert!(w.record().is_some() && !a.stack.get());
        assert!(*a.disks.borrow() == before.0 && *a.saves.borrow() == before.1);
    }
}

#[test]
fn a_snapshot_delete_that_never_finishes_keeps_the_record() {
    let w = World::new("retire-boot-late", LINUX_ARM64);
    let a = Account::new();
    a.ignore_delete.set(true);
    let clock = TestClock::default();
    assert!(w.retire(&a, &clock, false).0.is_err());
    assert!(clock.now() >= Duration::from_secs(60));
    assert!(w.record().is_some() && !a.saves.borrow().is_empty());
    a.ignore_delete.set(false);
    w.retire(&a, &clock, false).0.unwrap();
    assert!(w.record().is_none() && a.saves.borrow().is_empty());
}

#[test]
fn a_deleted_root_can_be_listed_long_after_the_stack_is_gone() {
    for state in ["deleting", "deleted"] {
        let w = World::new("retire-boot-deleting", LINUX_ARM64);
        let a = Account::new();
        a.disks.borrow_mut()[0]["State"] = json!(state);
        let clock = TestClock::default();
        w.retire(&a, &clock, false).0.unwrap();
        assert!(a.saves.borrow().is_empty() && w.record().is_none());
        assert_eq!(
            a.disks.borrow().len(),
            1,
            "A deleted volume was deleted twice"
        );
        assert!(clock.now() < Duration::from_secs(60));
    }
}

#[test]
fn the_terminated_machines_root_can_linger_for_a_few_seconds() {
    let w = World::new("retire-boot-terminating", LINUX_ARM64);
    let a = Account::new();
    a.disks.borrow_mut()[0]["State"] = json!("in-use");
    a.disks.borrow_mut()[0]["Attachments"] = json!([{"State":"attached"}]);
    let clock = TestClock::hooked(|_| {
        assert!(!a.stack.get());
        assert!(a.saves.borrow().len() == 1 && w.record().is_some());
        let mut disks = a.disks.borrow_mut();
        if disks[0]["Attachments"] == json!([]) {
            disks.clear();
        } else {
            disks[0]["Attachments"] = json!([]);
        }
    });
    w.retire(&a, &clock, false).0.unwrap();
    assert_eq!(clock.slept().len(), 2);
    assert!(w.record().is_none() && a.saves.borrow().is_empty());
}

#[test]
fn sign_in_failure_during_boot_snapshot_query_preserves_cause() {
    struct Expired(Account);
    impl Aws for Expired {
        fn call(&self, call: &Call) -> Result<Value, AwsError> {
            if call.operation == "describe-snapshots"
                && call.args.contains(&"Name=tag:agentspace-boot,Values=demo")
            {
                return Err(AwsError::SignIn);
            }
            self.0.answer(call)
        }
    }
    let w = World::new("retire-expired", LINUX_ARM64);
    let a = Expired(Account::new());
    let f = w.retire(&a, &TestClock::default(), false).0.unwrap_err();
    assert!(!a.0.stack.get() && w.record().is_some() && a.0.saves.borrow().len() == 1);
    assert!(
        f.message == SIGN_IN_MESSAGE,
        "Sign-in failure lost on snapshot inventory"
    );
}

struct Ambiguous(usize, Account);
impl Aws for Ambiguous {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        match call.operation {
            "describe-stacks" => match self.0 {
                0 => Err(AwsError::Failed(
                    "The role used for this operation does not exist".into(),
                )),
                1 => Err(AwsError::Failed(
                    "Stack with id other does not exist".into(),
                )),
                2 => Ok(json!({"Stacks":[{"StackName":"other","StackStatus":"DELETE_COMPLETE"}]})),
                3 => Err(AwsError::Failed("Stack DEMO DOES NOT EXIST".into())),
                4 => Ok(
                    json!({"Stacks":[{"StackName":call.args[1],"StackStatus":"DELETE_COMPLETE"}],"NextToken":"more"}),
                ),
                _ => Ok(
                    json!({"Stacks":[{"StackName":call.args[1],"StackStatus":"DELETE_COMPLETE"},{"StackName":call.args[1],"StackStatus":"CREATE_COMPLETE"}]}),
                ),
            },
            "delete-stack" => panic!("Should never delete stack without verification"),
            _ => self.1.call(call),
        }
    }
}

#[test]
fn unverified_stack_never_costs_sole_copy() {
    for n in 0..6 {
        let w = World::new("retire-boot-review", LINUX_ARM64);
        let fake = Ambiguous(n, Account::new());
        // The outer fake answers all stack calls. The inner fake only supplies the boot resources.
        fake.1.stack.set(false);
        fake.1.disks.borrow_mut().clear();
        fake.1.saves.borrow_mut()[0]["Tags"][1]["Value"] = json!(INSTANCE);
        let result = w.retire(&fake, &TestClock::default(), false).0;
        assert!(
            result.is_err() && w.record().is_some() && fake.1.saves.borrow().len() == 1,
            "Case {n}"
        );
    }
}

#[test]
fn retire_refuses_mixed_owners() {
    for n in 0..4 {
        let w = World::new("retire-boot-review-tags", LINUX_ARM64);
        let a = Account::new();
        match n {
            0 => a.saves.borrow_mut()[0]["Tags"]
                .as_array_mut()
                .unwrap()
                .push(json!({"Key":"agentspace-copy","Value":"other"})),
            1 => a.disks.borrow_mut()[0]["Tags"]
                .as_array_mut()
                .unwrap()
                .push(json!({"Key":"agentspace-boot","Value":"other"})),
            2 => a.saves.borrow_mut()[0]["Tags"][0]["Value"] = json!("other"),
            _ => a.disks.borrow_mut()[0]["Tags"][0]["Value"] = json!("other"),
        }
        let result = w.retire(&a, &TestClock::default(), false).0;
        assert!(
            result.is_err()
                && w.record().is_some()
                && !a.disks.borrow().is_empty()
                && !a.saves.borrow().is_empty()
        );
    }
}
