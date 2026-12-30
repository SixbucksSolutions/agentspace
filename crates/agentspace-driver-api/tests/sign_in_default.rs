//! The boundary's default checks: of the sign-in (docs/driver.md, check_sign_in; E1.12-T01-S01, #0502)
//! of the project (check_project; E1.13-T01-S07, #0515), of a failed setup (check_setup;
//! E1.13-T01-S05, #0509) and of a pending lease (check_pending; E1.14-T02-S03, #0532).

use agentspace_driver_api::{
    Context, Driver, Failure, LeaseRef, PendingCheck, PlaceRequest, Placed, ProjectCheck, Renewal,
    SetupCheck, SignIn,
};

/// A driver that makes none of the checks.
struct Plain;

impl Driver for Plain {
    fn name(&self) -> &'static str {
        "plain"
    }
    fn place(&self, _: &Context, _: &PlaceRequest) -> Result<Placed, Failure> {
        Ok(Placed::Pending)
    }
    fn renew(&self, _: &Context, _: &LeaseRef, _: u32) -> Result<Box<dyn Renewal>, Failure> {
        unreachable!("Never asked")
    }
    fn check_release(&self, _: &Context, _: &LeaseRef) -> Result<(), Failure> {
        Ok(())
    }
    fn release(&self, _: &Context, _: &LeaseRef) -> Result<(), Failure> {
        Ok(())
    }
}

/// A driver that has no check of its own answers `Unknown`: it cannot say that the sign-in works (the
/// architect's pin P1).
#[test]
fn a_driver_with_no_check_of_its_own_answers_unknown() {
    assert_eq!(Plain.check_sign_in(None, &|_| None), SignIn::Unknown);
}

/// Nor can it say that a project is unknown (architect, 2026-12-23, for v1.13-T01, pin N1).
/// (no plant: no driver of the product keeps the default.)
#[test]
fn a_driver_with_no_project_check_of_its_own_answers_unsure() {
    assert_eq!(
        Plain.check_project(None, "demo", "linux/arm64", None),
        ProjectCheck::Unsure
    );
}

/// Nor why a host's setup failed (D195 R4, D197 W3).
#[test]
fn a_driver_with_no_setup_check_of_its_own_answers_unsure() {
    assert_eq!(
        Plain.check_setup(None, "demo", "linux/arm64", None),
        SetupCheck::Unsure
    );
}

/// One that never answers `pending` has nothing to say of a pending lease (D197 W3, W4).
#[test]
fn a_driver_with_no_pending_check_of_its_own_answers_nothing() {
    let ctx = Context {
        home: "home".into(),
        ssh_dir: "ssh".into(),
        proxy_override: None,
        system_root: None,
        own_exe: "agentspace".into(),
        state_dir: "state".into(),
        operator_program: None,
        state_dir_env: None,
        ssh_dir_env: None,
    };
    let lease = LeaseRef {
        id: "3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f",
        project: "demo",
        platform: "linux/arm64",
        host: None,
    };
    assert_eq!(Plain.check_pending(&ctx, &lease), PendingCheck::Nothing);
}
