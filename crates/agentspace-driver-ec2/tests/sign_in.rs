//! The EC2 driver's sign-in check, against stand-ins for the AWS CLI in throwaway folders
//! (docs/driver.md, check_sign_in; docs/lease-api.md, The sign-in check; D187, D188; E1.12-T01-S01,
//! #0502).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **No test here can reach AWS:** every check's variables name a stand-in in the test's own folder, or
//! a file that cannot be started, in `AGENTSPACE_AWS_CMD`. The stand-in is the lease CLI's own.

#[path = "../../agentspace-cli/tests/common/aws_stand_in.rs"]
mod aws_stand_in;

use agentspace_driver_api::{Driver, SignIn};
use agentspace_driver_ec2::Ec2Driver;
use agentspace_state::{Regions, regions_path, write_regions};
use aws_stand_in::{ARGUMENTS, AWS_VAR, AwsStandIn, EXPIRED};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

/// The check with `aws` as the AWS CLI's variable, and no other variable set.
fn check_with(driver: &Ec2Driver, home: Option<&Path>, aws: &OsStr) -> SignIn {
    let aws: OsString = aws.to_owned();
    driver.check_sign_in(home, &move |name: &str| {
        (name == AWS_VAR).then(|| aws.clone())
    })
}

/// What the product's driver finds of a call that writes `say` to its stderr and exits with `code`.
fn found(code: i32, say: &str) -> SignIn {
    let dir = tempfile::tempdir().unwrap();
    let aws = AwsStandIn::failing(&dir.path().join("aws"), code, say);
    let answer = check_with(&Ec2Driver::new(), Some(dir.path()), &aws.value());
    assert_eq!(aws.starts(), 1, "One call");
    answer
}

/// The same text with each letter's case swapped.
fn swapped(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_uppercase() {
                c.to_ascii_lowercase()
            } else {
                c.to_ascii_uppercase()
            }
        })
        .collect()
}

// ---- The call ------------------------------------------------------------------------------------

/// The region the call names, with `regions` as the regions file's bytes.
fn args_with_regions(regions: Option<&[u8]>) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    if let Some(bytes) = regions {
        fs::create_dir_all(dir.path().join(".agentspace")).unwrap();
        fs::write(regions_path(dir.path()), bytes).unwrap();
    }
    let aws = AwsStandIn::works(&dir.path().join("aws"));
    let answer = check_with(&Ec2Driver::new(), Some(dir.path()), &aws.value());
    assert_eq!(answer, SignIn::Works);
    aws.args()
}

#[test]
fn the_call_is_get_caller_identity_in_the_default_region_with_no_regions_file() {
    assert_eq!(args_with_regions(None), ARGUMENTS);
}

#[test]
fn the_call_names_the_default_region_for_a_regions_file_that_cannot_be_read() {
    assert_eq!(args_with_regions(Some(b"not json")), ARGUMENTS);
}

#[test]
fn the_call_names_the_regions_files_current_region() {
    let dir = tempfile::tempdir().unwrap();
    let regions = Regions {
        current: "us-east-1".to_owned(),
        ..Regions::default()
    };
    write_regions(dir.path(), &regions).unwrap();
    let aws = AwsStandIn::works(&dir.path().join("aws"));
    let answer = check_with(&Ec2Driver::new(), Some(dir.path()), &aws.value());
    assert_eq!(answer, SignIn::Works);
    let mut want = ARGUMENTS;
    want[3] = "us-east-1";
    assert_eq!(aws.args(), want);
}

#[test]
fn the_call_names_the_default_region_with_no_home() {
    let dir = tempfile::tempdir().unwrap();
    let aws = AwsStandIn::works(&dir.path().join("aws"));
    let answer = check_with(&Ec2Driver::new(), None, &aws.value());
    assert_eq!(answer, SignIn::Works);
    assert_eq!(aws.args(), ARGUMENTS);
}

// ---- What its end means --------------------------------------------------------------------------

/// An exit of 0 works, whatever the call wrote.
#[test]
fn an_exit_of_0_works_whatever_was_written() {
    assert_eq!(found(0, ""), SignIn::Works);
    assert_eq!(found(0, EXPIRED), SignIn::Works);
}

/// The texts of an expired or a missing sign-in, the AWS CLI's own, each in another letter case too.
#[test]
fn an_expired_or_missing_sign_in_is_expired() {
    for text in [
        "Your session has expired. Please reauthenticate using 'aws login'.",
        "Unable to locate credentials. You can configure credentials by running \"aws login\".",
        "Unable to refresh login credentials because of a change in your password. Please \
         reauthenticate with your new password using 'aws login'.",
        "An error occurred (ExpiredToken) when calling the GetCallerIdentity operation: The \
         security token included in the request is expired",
    ] {
        assert_eq!(found(255, text), SignIn::Expired, "{text}");
        assert_eq!(
            found(255, &swapped(text)),
            SignIn::Expired,
            "Swapped: {text}"
        );
    }
}

/// Every other failure is not known to be the sign-in: an expired TLS certificate and a wrong clock,
/// though both say `expired`, among them.
#[test]
fn any_other_failure_is_unknown() {
    for text in [
        "SSL validation failed for https://sts.us-east-2.amazonaws.com/ [SSL: \
         CERTIFICATE_VERIFY_FAILED] certificate verify failed: certificate has expired (_ssl.c:1006)",
        "An error occurred (SignatureDoesNotMatch) when calling the GetCallerIdentity operation: \
         Signature expired: 20261222T000000Z is now earlier than 20261222T001000Z",
        "An error occurred (AccessDenied) when calling the GetCallerIdentity operation: Not \
         authorized",
        "Could not connect to the endpoint URL: \"https://sts.us-east-2.amazonaws.com/\"",
        "",
    ] {
        assert_eq!(found(255, text), SignIn::Unknown, "{text}");
        assert_eq!(
            found(255, &swapped(text)),
            SignIn::Unknown,
            "Swapped: {text}"
        );
    }
}

/// A long error text does not stop the call, which would wait on a full pipe for ever.
#[test]
fn a_long_error_text_does_not_stop_the_call() {
    let long = format!("{EXPIRED}{}", "More words of no use here.\n".repeat(20_000));
    assert_eq!(found(255, &long), SignIn::Expired);
}

// ---- A call that cannot be made ------------------------------------------------------------------

/// A variable that names nothing is an unknown sign-in, and never the default program.
#[test]
fn a_variable_that_names_no_file_is_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let nothing = dir.path().join("no-such-aws");
    let answer = check_with(&Ec2Driver::new(), Some(dir.path()), nothing.as_os_str());
    assert_eq!(answer, SignIn::Unknown);
}

#[test]
fn a_variable_that_names_a_file_that_cannot_be_started_is_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let text = dir.path().join("notes.txt");
    fs::write(&text, b"Not a program\n").unwrap();
    let answer = check_with(&Ec2Driver::new(), Some(dir.path()), text.as_os_str());
    assert_eq!(answer, SignIn::Unknown);
}

/// With no variable, no program at the fixed path and an empty `PATH`, there is no AWS CLI. Windows has
/// the real one at the fixed path, so this is not run there.
#[cfg(unix)]
#[test]
fn no_aws_cli_at_all_is_unknown() {
    assert_eq!(
        Ec2Driver::new().check_sign_in(None, &|_| None),
        SignIn::Unknown
    );
}

// ---- The bound -----------------------------------------------------------------------------------

/// Generous for a loaded machine, and well under the time a stand-in here takes to end by itself.
#[cfg(unix)]
const SOON: Duration = Duration::from_secs(6);
#[cfg(windows)]
const SOON: Duration = Duration::from_secs(10);

/// The bound of a test here: long enough for a stand-in to have started and written, on a loaded
/// machine.
#[cfg(unix)]
const SHORT: Duration = Duration::from_secs(2);
#[cfg(windows)]
const SHORT: Duration = Duration::from_secs(6);

fn bounded() -> Ec2Driver {
    Ec2Driver::new().with_sign_in_bound(SHORT)
}

/// A call that hangs is ended at the bound, and is unknown even with an expired sign-in's text already
/// written: it did not end by itself.
#[test]
fn a_call_that_hangs_is_ended_at_the_bound() {
    let dir = tempfile::tempdir().unwrap();
    let aws = AwsStandIn::hanging(&dir.path().join("aws"), EXPIRED);
    let began = Instant::now();
    let answer = check_with(&bounded(), Some(dir.path()), &aws.value());
    let took = began.elapsed();
    assert_eq!(answer, SignIn::Unknown);
    assert_eq!(aws.starts(), 1);
    assert!(took >= SHORT, "It had its whole bound");
    assert!(took < SOON, "It took {took:?}");
    #[cfg(target_os = "linux")]
    {
        let pid = aws.pid().expect("The stand-in recorded its process");
        assert!(
            !Path::new(&format!("/proc/{pid}")).exists(),
            "The call was ended"
        );
    }
}

/// At the bound the call's own children end with it. The stand-in's child writes `outlived.txt` when it
/// is left to end by itself, about 12 seconds after its start. Only Windows ends a tree.
#[cfg(windows)]
#[test]
fn at_the_bound_the_calls_whole_process_tree_is_ended() {
    let dir = tempfile::tempdir().unwrap();
    let aws = AwsStandIn::hanging(&dir.path().join("aws"), "");
    let answer = check_with(&bounded(), Some(dir.path()), &aws.value());
    assert_eq!(answer, SignIn::Unknown);
    assert!(
        aws.has("child-started.txt"),
        "The stand-in's child had started by the bound"
    );
    assert!(
        !aws.wait_for("outlived.txt", Duration::from_secs(20)),
        "The stand-in's child outlived the bound"
    );
}

/// The bound holds though something the call left behind keeps its stderr open, and what was read by
/// then is judged.
#[test]
fn a_stderr_held_open_after_the_call_does_not_outlast_the_bound() {
    let dir = tempfile::tempdir().unwrap();
    let aws = AwsStandIn::lingering(&dir.path().join("aws"), 255, EXPIRED);
    let began = Instant::now();
    let answer = check_with(&bounded(), Some(dir.path()), &aws.value());
    let took = began.elapsed();
    assert_eq!(answer, SignIn::Expired);
    assert!(took < SOON, "It took {took:?}");
}

/// A call that works is not held by such a process at all.
#[test]
fn a_call_that_works_is_not_held_by_what_it_left_behind() {
    let dir = tempfile::tempdir().unwrap();
    let aws = AwsStandIn::lingering(&dir.path().join("aws"), 0, "");
    let began = Instant::now();
    let answer = check_with(&Ec2Driver::new(), Some(dir.path()), &aws.value());
    let took = began.elapsed();
    assert_eq!(answer, SignIn::Works);
    assert!(took < SOON, "It took {took:?}");
}
