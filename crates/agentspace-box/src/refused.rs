//! A command AWS refuses to run on a host (docs/operator.md, AWS failures; D195 R4, R5): the two
//! tests of it, and what `sync`, `up`, the ProxyCommand and the guard say of it.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **From 12 hours after an `aws login`, AWS refuses the commands it runs on a host**, though the
//!   sign-in itself still works: `ssm send-command` succeeds and names a command, whose result is
//!   then `Failed` with the detail `AccessDenied` and no output. A role taken on top of the sign-in,
//!   through the `agentspace-run-command` profile, is not refused that way.
//! - **A refusal is not the lost sign-in.** Every caller tests for that first ([`AwsError::SignIn`]),
//!   and no text here is `SIGN_IN_MESSAGE`, or holds it.

use agentspace_operator_api::{AwsError, RUN_COMMAND_PROFILE};
use serde_json::Value;

/// How a person's message about a patch check refused in its result starts, up to the instance ID.
const REFUSED_CHECK: &str = "agentspace: AWS refused the patch check sent to ";
/// How a person's message about a patch check refused at its send starts, up to the instance ID.
const UNSENT_CHECK: &str = "agentspace: The patch check could not be sent to ";
/// The same two of a command of a host's GPU setup (D206 N3).
const REFUSED_GPU: &str = "agentspace: AWS refused a command of the GPU setup sent to ";
const UNSENT_GPU: &str = "agentspace: A command of the GPU setup could not be sent to ";

/// Whether a `get-command-invocation` answer says that AWS refused to run the command: `Status`
/// `Failed` with `StatusDetails` exactly `AccessDenied`. A command that ran and failed has another
/// detail.
pub fn refused_in_result(invocation: &Value) -> bool {
    let member = |name: &str| invocation.get(name).and_then(Value::as_str);
    member("Status") == Some("Failed") && member("StatusDetails") == Some("AccessDenied")
}

/// Whether a failed `send-command` is AWS refusing it, or its role that could not be taken:
/// `through_profile` is what `Aws::call_routed` said of that very call. The CLI's words are tested
/// whatever the case of their letters. The lost sign-in is never a refusal; but a call that went
/// through the profile and found no credentials is one, since the profile then names no role it can
/// take, and the runner answers it as [`AwsError::Failed`].
pub fn refused_at_send(error: &AwsError, through_profile: bool) -> bool {
    let AwsError::Failed(words) = error else {
        return false;
    };
    let words = words.to_lowercase();
    let holds = |texts: &[&str]| texts.iter().any(|text| words.contains(text));
    holds(&["accessdenied", "assumerole"])
        || (through_profile
            && holds(&[
                RUN_COMMAND_PROFILE,
                "source_profile",
                "source profile",
                "unable to locate credentials",
            ]))
}

/// Why AWS refused a command, and what puts it right, for the end of a person's message. With no
/// profile the profile comes first, as the lasting fix, and a new sign-in second.
pub fn refused_cause(through_profile: bool) -> String {
    if through_profile {
        "Check that its role covers this host (README, Rules), then retry.".to_string()
    } else {
        format!(
            "This machine's AWS settings hold no {RUN_COMMAND_PROFILE} profile, and making it is the lasting fix (README, Rules). Without it, AWS refuses commands from 12 hours after a sign-in, and `aws login --remote` ends that for now."
        )
    }
}

/// ` through the agentspace-run-command profile` when the command was sent through it, else
/// nothing.
pub fn through(through_profile: bool) -> String {
    if through_profile {
        format!(" through the {RUN_COMMAND_PROFILE} profile")
    } else {
        String::new()
    }
}

/// A person's message about the patch check of `id` that was refused in its result.
pub fn refused_check(id: &str, through_profile: bool) -> String {
    format!(
        "{REFUSED_CHECK}{id}{} (AccessDenied). {}",
        through(through_profile),
        refused_cause(through_profile)
    )
}

/// A person's message about the patch check of `id` that was refused at its send, with the CLI's
/// own words.
pub fn unsent_check(id: &str, through_profile: bool, error: &AwsError) -> String {
    format!(
        "{UNSENT_CHECK}{id}{}: {}",
        through(through_profile),
        words_of(error)
    )
}

/// A person's message about a command of `id`'s GPU setup that was refused in its result.
pub fn refused_gpu(id: &str, through_profile: bool) -> String {
    format!(
        "{REFUSED_GPU}{id}{} (AccessDenied). {}",
        through(through_profile),
        refused_cause(through_profile)
    )
}

/// A person's message about a command of `id`'s GPU setup that was refused at its send, with the
/// CLI's own words.
pub fn unsent_gpu(id: &str, through_profile: bool, error: &AwsError) -> String {
    format!(
        "{UNSENT_GPU}{id}{}: {}",
        through(through_profile),
        words_of(error)
    )
}

/// The CLI's own words of a refused send.
fn words_of(error: &AwsError) -> &str {
    match error {
        AwsError::Failed(words) => words,
        AwsError::CannotRun(message) => message,
        AwsError::SignIn => "",
    }
}

/// What to check of the profile's role, for the guard, which tries again by itself.
const CHECK_THE_ROLE: &str =
    "Check that its role can be taken and covers this host (README, Rules).";

/// The guard's message about the horizon of `id` that AWS refused in its result, with no
/// `agentspace: ` before it, as the guard's failure lines take theirs. The CLI gave no words for it.
pub fn refused_horizon(id: &str, through_profile: bool) -> String {
    let cause = if through_profile {
        format!("It was sent through the {RUN_COMMAND_PROFILE} profile. {CHECK_THE_ROLE}")
    } else {
        refused_cause(false)
    };
    format!("Could not send the lease horizon to {id}: AWS refused it (AccessDenied). {cause}")
}

/// The guard's message about the horizon of `id` that was refused at its send, with the CLI's own
/// words and then the cause, and no `agentspace: ` before it.
pub fn unsent_horizon(id: &str, through_profile: bool, error: &AwsError) -> String {
    let cause = if through_profile {
        CHECK_THE_ROLE.to_string()
    } else {
        refused_cause(false)
    };
    format!(
        "Could not send the lease horizon to {id}{}: {} {cause}",
        through(through_profile),
        words_of(error)
    )
}

/// Whether a failure's message is [`refused_check`]'s, [`unsent_check`]'s, [`refused_gpu`]'s or
/// [`unsent_gpu`]'s, so that a provisioning run that ends on one can leave its note (D195 R4).
pub fn is_refused_check(message: &str) -> bool {
    [REFUSED_CHECK, UNSENT_CHECK, REFUSED_GPU, UNSENT_GPU]
        .iter()
        .any(|start| message.starts_with(start))
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentspace_operator_api::SIGN_IN_MESSAGE;
    use serde_json::json;

    const ID: &str = "i-0123456789abcdef0";

    #[test]
    fn only_a_failed_result_whose_detail_is_access_denied_is_refused() {
        assert!(refused_in_result(&json!({
            "Status": "Failed", "StatusDetails": "AccessDenied", "ResponseCode": -1,
            "StandardOutputContent": "", "StandardErrorContent": ""
        })));
        for answer in [
            json!({"Status": "Failed"}),
            json!({"Status": "Failed", "StatusDetails": "Failed"}),
            json!({"Status": "Failed", "StatusDetails": "accessdenied"}),
            json!({"Status": "Failed", "StatusDetails": "AccessDenied "}),
            json!({"Status": "Failed", "StatusDetails": ["AccessDenied"]}),
            json!({"Status": "Failed", "StandardErrorContent": "AccessDenied"}),
            json!({"Status": "Success", "StatusDetails": "AccessDenied"}),
            json!({"Status": "InProgress", "StatusDetails": "AccessDenied"}),
            json!({"StatusDetails": "AccessDenied"}),
            json!({}),
            Value::Null,
        ] {
            assert!(!refused_in_result(&answer), "{answer}");
        }
    }

    /// The AWS CLI's own wordings for a role that cannot be taken (botocore's).
    const ROLE_WORDS: [&str; 8] = [
        "The config profile (agentspace-run-command) could not be found",
        "The source_profile \"x\" referenced in the profile \"agentspace-run-command\" does not exist.",
        "The profile \"agentspace-run-command\" contains both source_profile and credential_source.",
        "Partial credentials found in assume-role, missing: source_profile or credential_source",
        "The source profile \"x\" must have credentials.",
        "An error occurred (AccessDenied) when calling the AssumeRole operation: not authorized",
        // A profile with no `role_arn` under its header, in AWS CLI v2's two forms.
        "Unable to locate credentials. You can configure credentials by running \"aws login\".",
        "An error occurred (NoCredentials): Unable to locate credentials. You can configure credentials by running \"aws login\".",
    ];

    fn failed(words: &str) -> AwsError {
        AwsError::Failed(words.to_string())
    }

    #[test]
    fn every_wording_of_a_role_that_cannot_be_taken_is_a_refusal() {
        for words in ROLE_WORDS {
            for words in [
                words.to_string(),
                words.to_uppercase(),
                words.to_lowercase(),
            ] {
                assert!(refused_at_send(&failed(&words), true), "{words}");
            }
        }
        // Without the profile only the words AWS itself refuses with count.
        let plain = ROLE_WORDS.map(|words| refused_at_send(&failed(words), false));
        assert_eq!(
            plain,
            [false, false, false, false, false, true, false, false]
        );
    }

    #[test]
    fn a_send_aws_refuses_counts_with_and_without_the_profile() {
        for through_profile in [false, true] {
            for words in [
                "An error occurred (AccessDeniedException) when calling the SendCommand operation: no",
                "an error occurred (accessdenied)",
                "sts:AssumeRole is not allowed",
            ] {
                assert!(refused_at_send(&failed(words), through_profile), "{words}");
            }
            for error in [
                AwsError::SignIn,
                AwsError::CannotRun("agentspace: AccessDenied".to_string()),
                failed(""),
                failed(
                    "An error occurred (InvalidInstanceId) when calling the SendCommand operation",
                ),
                failed("Access denied"),
                failed("Unexpected answer from ssm send-command: not JSON."),
            ] {
                assert!(!refused_at_send(&error, through_profile), "{error:?}");
            }
        }
    }

    #[test]
    fn the_messages_are_the_designs_and_name_the_profile_before_the_sign_in() {
        let plain = refused_check(ID, false);
        assert!(plain.starts_with(&format!(
            "agentspace: AWS refused the patch check sent to {ID} (AccessDenied). "
        )));
        let profile = plain.find("agentspace-run-command").unwrap();
        let readme = plain.find("(README, Rules)").unwrap();
        let sign_in = plain.find("aws login --remote").unwrap();
        assert!(profile < readme && readme < sign_in);
        assert!(plain.contains("12 hours"));
        assert_eq!(
            refused_check(ID, true),
            format!(
                "agentspace: AWS refused the patch check sent to {ID} through the agentspace-run-command profile (AccessDenied). Check that its role covers this host (README, Rules), then retry."
            )
        );
        assert_eq!(
            unsent_check(ID, false, &failed("Some words.")),
            format!("agentspace: The patch check could not be sent to {ID}: Some words.")
        );
        assert_eq!(
            unsent_check(ID, true, &failed("Some words.")),
            format!(
                "agentspace: The patch check could not be sent to {ID} through the agentspace-run-command profile: Some words."
            )
        );
    }

    #[test]
    fn a_gpu_setup_commands_messages_are_the_patch_checks_with_its_own_start() {
        for through_profile in [false, true] {
            assert_eq!(
                refused_gpu(ID, through_profile),
                refused_check(ID, through_profile).replacen(
                    "the patch check sent to",
                    "a command of the GPU setup sent to",
                    1
                )
            );
            assert_eq!(
                unsent_gpu(ID, through_profile, &failed("Some words.")),
                unsent_check(ID, through_profile, &failed("Some words.")).replacen(
                    "The patch check could not",
                    "A command of the GPU setup could not",
                    1
                )
            );
        }
    }

    #[test]
    fn a_horizon_refused_at_its_send_holds_the_clis_words_and_then_the_cause() {
        assert_eq!(
            unsent_horizon(ID, false, &failed("Some words.")),
            format!(
                "Could not send the lease horizon to {ID}: Some words. {}",
                refused_cause(false)
            )
        );
        assert_eq!(
            unsent_horizon(ID, true, &failed("Some words.")),
            format!(
                "Could not send the lease horizon to {ID} through the agentspace-run-command profile: Some words. Check that its role can be taken and covers this host (README, Rules)."
            )
        );
    }

    /// The first message holds `aws login`, as the lost sign-in's does. No reader of that line,
    /// which compares whole lines, can take one for the other, and neither can one that looks for
    /// the sign-in's words inside a longer line.
    #[test]
    fn no_message_is_or_holds_the_lost_sign_in_line() {
        let bare = SIGN_IN_MESSAGE
            .strip_prefix("agentspace: ")
            .unwrap_or(SIGN_IN_MESSAGE);
        for message in [
            refused_check(ID, false),
            refused_check(ID, true),
            unsent_check(ID, false, &failed(ROLE_WORDS[5])),
            unsent_check(ID, true, &failed(ROLE_WORDS[0])),
            unsent_check(ID, true, &failed(ROLE_WORDS[6])),
            unsent_check(ID, true, &failed(ROLE_WORDS[7])),
            refused_gpu(ID, false),
            refused_gpu(ID, true),
            unsent_gpu(ID, false, &failed(ROLE_WORDS[5])),
            unsent_gpu(ID, true, &failed(ROLE_WORDS[6])),
            unsent_horizon(ID, false, &failed(ROLE_WORDS[5])),
            unsent_horizon(ID, true, &failed(ROLE_WORDS[6])),
            unsent_horizon(ID, true, &failed(ROLE_WORDS[7])),
            refused_cause(false),
            refused_cause(true),
            refused_horizon(ID, false),
            refused_horizon(ID, true),
        ] {
            assert!(!message.contains(bare), "{message}");
            assert!(!message.contains("sign-in has expired"), "{message}");
            assert!(!message.contains('\n'), "{message}");
        }
    }

    #[test]
    fn a_refused_check_is_known_by_its_message_and_nothing_else_is() {
        for through_profile in [false, true] {
            assert!(is_refused_check(&refused_check(ID, through_profile)));
            let unsent = unsent_check(ID, through_profile, &failed("x"));
            assert!(is_refused_check(&unsent));
            assert!(is_refused_check(&refused_gpu(ID, through_profile)));
            let unsent = unsent_gpu(ID, through_profile, &failed("x"));
            assert!(is_refused_check(&unsent));
        }
        for message in [
            SIGN_IN_MESSAGE,
            "agentspace: AccessDenied",
            "agentspace: The GPU setup of i-0123456789abcdef0 failed at its driver: its command got no answer (TimedOut).",
            "agentspace: The patch run on i-0123456789abcdef0 failed; sync goes on without it.",
            "",
        ] {
            assert!(!is_refused_check(message), "{message}");
        }
    }
}
