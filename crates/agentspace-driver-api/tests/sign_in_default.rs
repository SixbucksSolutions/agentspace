//! The boundary's default sign-in check (docs/driver.md, check_sign_in; E1.12-T01-S01, #0502).

use agentspace_driver_api::{
    Context, Driver, Failure, LeaseRef, PlaceRequest, Placed, Renewal, SignIn,
};

/// A driver that has no check of its own answers `Unknown`: it cannot say that the sign-in works (the
/// architect's pin P1).
#[test]
fn a_driver_with_no_check_of_its_own_answers_unknown() {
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
    assert_eq!(Plain.check_sign_in(None, &|_| None), SignIn::Unknown);
}
