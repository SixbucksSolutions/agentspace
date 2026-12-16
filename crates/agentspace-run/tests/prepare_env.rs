//! `prepare_child_env`: a Command passed through it and spawned directly sees
//! `AGENTSPACE_NESTED=1` and no `*_POSIX_FD_STATE` variable (architect's ruling, 2026-11-19;
//! docs/operator.md, Environment variables), and `AGENTSPACE_READY_INSTANCE` only as the instance
//! noted on its thread (D172 K13).

mod common;

use common::Rig;
use std::process::{Command, Stdio};

#[test]
fn prepare_child_env_removes_posix_fd_state_and_sets_nested() {
    let rig = Rig::new();
    let s = rig.standin("direct").write();
    let mut cmd = Command::new(s.path());
    cmd.env("FOO_POSIX_FD_STATE", "1")
        .env("0B1F7A52_9C3D_4E8A_POSIX_FD_STATE", "2")
        .env("KEEP_ME_FD_STATE_NOT", "kept")
        .env_remove("AGENTSPACE_NESTED")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    common::prepare_child_env(&mut cmd);
    assert!(cmd.status().unwrap().success());
    assert_eq!(s.env_var("AGENTSPACE_NESTED").as_deref(), Some("1"));
    let names = s.fd_state_names();
    assert!(
        names.is_empty(),
        "The program got {} *_POSIX_FD_STATE variable(s), named {names:?}",
        names.len()
    );
    assert_eq!(s.env_var("KEEP_ME_FD_STATE_NOT").as_deref(), Some("kept"));
}

#[test]
fn prepare_child_env_overrides_an_inherited_nested_value() {
    let rig = Rig::new();
    let s = rig.standin("direct").write();
    let mut cmd = Command::new(s.path());
    cmd.env("AGENTSPACE_NESTED", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    common::prepare_child_env(&mut cmd);
    assert!(cmd.status().unwrap().success());
    assert_eq!(s.env_var("AGENTSPACE_NESTED").as_deref(), Some("1"));
}

/// A started program is given the noted instance, and with none noted no value at all, whatever the
/// command held. The assertions say which, never the value.
#[test]
fn prepare_child_env_gives_the_noted_instance_and_removes_any_other() {
    const ID: &str = "i-0123456789abcdef0";
    const STRAY: &str = "i-0fedcba9876543210";
    let given = |noted: Option<&str>| {
        let rig = Rig::new();
        let s = rig.standin("direct").write();
        let mut cmd = Command::new(s.path());
        cmd.env(agentspace_run::READY_INSTANCE_VAR, STRAY)
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        match noted {
            Some(id) => agentspace_run::note_ready_instance(id),
            None => agentspace_run::forget_ready_instance(),
        }
        common::prepare_child_env(&mut cmd);
        agentspace_run::forget_ready_instance();
        assert!(cmd.status().unwrap().success());
        match s.env_var(agentspace_run::READY_INSTANCE_VAR).as_deref() {
            None => "none",
            Some(ID) => "the noted one",
            Some(STRAY) => "the stray one",
            Some(_) => "something else",
        }
    };
    assert_eq!(given(None), "none");
    assert_eq!(given(Some(ID)), "the noted one");
}
