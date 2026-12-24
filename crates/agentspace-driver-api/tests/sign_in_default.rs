//! The boundary's default checks: of the sign-in (docs/driver.md, check_sign_in; E1.12-T01-S01, #0502)
//! of the project (check_project; E1.13-T01-S07, #0515) and of a refused setup (check_setup;
//! E1.13-T01-S05, #0509).

use agentspace_driver_api::{
    Context, Driver, Failure, LeaseRef, PlaceRequest, Placed, ProjectCheck, Renewal, SetupCheck,
    SignIn,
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
        Plain.check_project(None, "demo", "linux/arm64"),
        ProjectCheck::Unsure
    );
}

/// Nor whether a host's setup was refused (D195 R4).
#[test]
fn a_driver_with_no_setup_check_of_its_own_answers_unsure() {
    assert_eq!(
        Plain.check_setup(None, "demo", "linux/arm64"),
        SetupCheck::Unsure
    );
}
