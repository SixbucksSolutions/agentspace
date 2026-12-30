//! The session of the role [`STACKS_PROFILE`] that each call which makes, changes or deletes a stack
//! runs in (docs/operator.md, The stacks profile; D215 S1, S2; D216 P2, P3).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The session MUST NOT be written to disk, printed, logged or put in an error.** Its three values
//!   live in [`Session`] alone, which gives them to one [`Command`] and is gone. What `sts assume-role`
//!   writes to stdout holds them, so nothing here MAY quote that stdout, whether the call succeeded or
//!   not, and no error of the JSON parser MAY be passed on.
//! - **A role that cannot be taken fails the call.** There MUST NOT be a fallback to the plain sign-in.
//! - **`sts assume-role` runs as the plain sign-in, so its failure alone goes through the sign-in test**:
//!   words on its stderr that say the sign-in is lost are [`AwsError::SignIn`]. `configure get` asks AWS
//!   nothing, so its failure MUST NOT be, whatever its words.
//! - **No session is kept:** each call takes its own.

use std::process::{Child, Command, Output as Answer, Stdio};

use agentspace_operator_api::{AwsError, Call, ROLE_NOT_TAKEN, STACKS_PROFILE};
use serde_json::Value;

use crate::{
    Lookup, Program, command, exit_code, has_profile, is_sign_in_failure, json_text, start,
};

/// The variables of the session, in the order of [`Session`]'s members.
const SET: [&str; 3] = [
    "AWS_ACCESS_KEY_ID",
    "AWS_SECRET_ACCESS_KEY",
    "AWS_SESSION_TOKEN",
];

/// What the AWS CLI v2 would mix into the session if it were inherited: it reads `AWS_SECURITY_TOKEN`
/// before `AWS_SESSION_TOKEN`, `AWS_CREDENTIAL_EXPIRATION` as the session's end, and, by its source,
/// `AWS_ACCOUNT_ID` as its account.
const REMOVED: &[&str] = &[
    "AWS_SECURITY_TOKEN",
    "AWS_CREDENTIAL_EXPIRATION",
    "AWS_ACCOUNT_ID",
];

/// Whether `call` runs in a session of the role: `cloudformation deploy`, `cloudformation delete-stack` and
/// `cloudformation continue-update-rollback`, and no other (D215 S2, D252 A7). Reading a stack and waiting for
/// one MUST NOT.
fn takes_session(call: &Call) -> bool {
    call.service == "cloudformation"
        && matches!(
            call.operation,
            "deploy" | "delete-stack" | "continue-update-rollback"
        )
}

/// The three values of one session, for one process.
///
/// **It MUST NOT derive `Debug`, `Clone` or `Serialize`, or give a value to anything but
/// [`Session::give_to`]'s command.** The `Debug` below is by hand so that a derived one does not compile.
pub(crate) struct Session([String; 3]);

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Session(<redacted>)")
    }
}

impl Session {
    /// A new session for `call`, asked with `program`, or `None` for a call that takes none and when
    /// the AWS CLI's settings file does not hold [`STACKS_PROFILE`] now.
    ///
    /// A role that cannot be taken is [`AwsError::Failed`], its text starting [`ROLE_NOT_TAKEN`], but for
    /// a sign-in that `sts assume-role` found lost, which is [`AwsError::SignIn`].
    pub(crate) fn for_call(
        call: &Call,
        program: &Program,
        lookup: &Lookup,
    ) -> Result<Option<Session>, AwsError> {
        if !takes_session(call) || !has_profile(STACKS_PROFILE, lookup) {
            return Ok(None);
        }
        let role = role_arn(program)?;
        assume(program, call.region, &role).map(Some)
    }

    /// Gives the session to `cmd`, in place of whatever `cmd` would have inherited.
    ///
    /// **From here on `cmd` MUST NOT be formatted or logged**: its own `Debug` prints what it sets.
    pub(crate) fn give_to(self, cmd: &mut Command) {
        for name in REMOVED {
            cmd.env_remove(name);
        }
        cmd.envs(SET.into_iter().zip(self.0));
    }
}

/// The role that the profile names, read by the AWS CLI itself. **A failure here is never
/// [`AwsError::SignIn`]**: nothing was asked of AWS.
fn role_arn(program: &Program) -> Result<String, AwsError> {
    let args = ["configure", "get", "role_arn", "--profile", STACKS_PROFILE];
    let answer = ask(program, &args)?;
    let role = String::from_utf8_lossy(&answer.stdout).trim().to_string();
    if !answer.status.success() || role.is_empty() {
        let none = format!("The profile {STACKS_PROFILE} has no role_arn.");
        return Err(not_taken(&words_or(&answer.stderr, none)));
    }
    if !is_role_arn(&role) {
        return Err(not_taken(&format!(
            "The role_arn of the profile {STACKS_PROFILE} is not the ARN of a role."
        )));
    }
    Ok(role)
}

/// A session of `role`, an hour long, asked as the plain sign-in, whose loss is [`AwsError::SignIn`]. **The
/// answer's stdout MUST NOT be used in an error, nor in the sign-in test**, a failed call's included.
fn assume(program: &Program, region: &str, role: &str) -> Result<Session, AwsError> {
    let answer = ask(
        program,
        &[
            "sts",
            "assume-role",
            "--region",
            region,
            "--output",
            "json",
            "--role-arn",
            role,
            "--role-session-name",
            "agentspace",
            "--duration-seconds",
            "3600",
        ],
    )?;
    if !answer.status.success() {
        if is_sign_in_failure(&String::from_utf8_lossy(&answer.stderr)) {
            return Err(AwsError::SignIn);
        }
        let code = exit_code(answer.status);
        let none = format!("The AWS CLI failed with exit code {code}.");
        return Err(not_taken(&words_or(&answer.stderr, none)));
    }
    session_in(&answer.stdout)
        .ok_or_else(|| not_taken("The answer of sts assume-role is not of its form."))
}

/// One call of the AWS CLI whose answer is this module's alone. **The answer MUST NOT be formatted**:
/// its `Debug` prints both streams.
fn ask(program: &Program, args: &[&str]) -> Result<Answer, AwsError> {
    let mut cmd = command(&program.path);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    start(&mut cmd)
        .and_then(Child::wait_with_output)
        .map_err(|_| AwsError::CannotRun(program.cannot_start.clone()))
}

/// The session an answer of `sts assume-role` holds, or `None` for one that is not of its form: each
/// member MUST be a string of printable ASCII with no space, and not empty.
fn session_in(stdout: &[u8]) -> Option<Session> {
    let text = String::from_utf8_lossy(stdout);
    let answer: Value = serde_json::from_str(json_text(&text)).ok()?;
    let member = |name: &str| {
        answer
            .get("Credentials")?
            .get(name)?
            .as_str()
            .filter(|value| is_printable(value))
            .map(str::to_string)
    };
    Some(Session([
        member("AccessKeyId")?,
        member("SecretAccessKey")?,
        member("SessionToken")?,
    ]))
}

/// Whether `text` is a role's ARN, `arn:<partition>:iam::<12 digits>:role/<path and name>`.
fn is_role_arn(text: &str) -> bool {
    let parts: Vec<&str> = text.splitn(6, ':').collect();
    let ["arn", partition, "iam", "", account, resource] = parts[..] else {
        return false;
    };
    is_printable(partition)
        && account.len() == 12
        && account.bytes().all(|b| b.is_ascii_digit())
        && resource
            .strip_prefix("role/")
            .is_some_and(|name| is_printable(name) && !name.ends_with('/'))
}

/// Whether `text` is not empty and holds printable ASCII alone, with no space.
fn is_printable(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_graphic())
}

/// The AWS CLI's error text, trimmed, or `none` when it wrote none.
fn words_or(stderr: &[u8], none: String) -> String {
    let words = String::from_utf8_lossy(stderr).trim().to_string();
    if words.is_empty() { none } else { words }
}

fn not_taken(reason: &str) -> AwsError {
    AwsError::Failed(format!("{ROLE_NOT_TAKEN}{reason}"))
}

/// The line that a role which could not be taken gives on stderr for a call whose output is passed
/// through: a caller of such a call drops the error's text, since the AWS CLI's own words have been
/// seen, and here the AWS CLI said nothing. The text's own line breaks become spaces.
pub(crate) fn failure_line(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    format!("agentspace: {}\n", lines.join(" "))
}

/// What decides without a program, on every platform. The whole call is in `tests/stacks_role.rs`.
/// Every value is made up, and no assertion prints one.
#[cfg(test)]
mod tests {
    use super::*;
    use agentspace_operator_api::{DEFAULT_REGION, Output};

    const VALUES: [&str; 3] = [
        "made-up-key-id",
        "made-up/secret+key=",
        "made-up//session+token==",
    ];

    /// An answer of `sts assume-role` whose `Credentials` hold `members`, each a name and raw JSON.
    fn answer(members: &[(&str, &str)]) -> String {
        let members: Vec<String> = members
            .iter()
            .map(|(name, value)| format!("\"{name}\": {value}"))
            .collect();
        format!(
            "{{\"Credentials\": {{{}}}, \"AssumedRoleUser\": {{\"Arn\": \"x\"}}}}",
            members.join(", ")
        )
    }

    const NAMES: [&str; 3] = ["AccessKeyId", "SecretAccessKey", "SessionToken"];

    fn quoted() -> [String; 3] {
        VALUES.map(|value| format!("\"{value}\""))
    }

    #[test]
    fn three_calls_alone_take_a_session() {
        let takes = |service, operation| {
            takes_session(&Call {
                region: DEFAULT_REGION,
                service,
                operation,
                args: &[],
                output: Output::Checked,
            })
        };
        assert!(takes("cloudformation", "deploy"));
        assert!(takes("cloudformation", "delete-stack"));
        assert!(takes("cloudformation", "continue-update-rollback"));
        for (service, operation) in [
            ("cloudformation", "describe-stacks"),
            ("cloudformation", "describe-stack-events"),
            ("cloudformation", "wait"),
            ("cloudformation", "rollback-stack"),
            ("ec2", "continue-update-rollback"),
            ("cloudformation", "Deploy"),
            ("ec2", "deploy"),
            ("ec2", "stop-instances"),
            ("ssm", "send-command"),
            ("sts", "assume-role"),
            ("configure", "get"),
        ] {
            assert!(!takes(service, operation), "{service} {operation}");
        }
    }

    #[test]
    fn the_three_members_are_read_each_in_its_place() {
        let [id, secret, token] = quoted();
        let members = [
            ("SessionToken", token.as_str()),
            ("Expiration", "\"2026-01-01T00:00:00+00:00\""),
            ("AccessKeyId", &id),
            ("SecretAccessKey", &secret),
        ];
        let text = answer(&members);
        for text in [text.clone(), format!("\u{feff}{text}\r\n")] {
            let session = session_in(text.as_bytes());
            assert!(
                session.is_some_and(|s| s.0 == VALUES),
                "The members were not read"
            );
        }
    }

    /// (plant rs11-form-unchecked)
    #[test]
    fn an_answer_that_is_not_of_its_form_is_none() {
        let good = quoted();
        for (at, spoiled) in NAMES.iter().enumerate() {
            for (what, bad) in [
                ("missing", None),
                ("empty", Some("\"\"")),
                ("a number", Some("7")),
                ("null", Some("null")),
                ("with a space", Some("\"made up\"")),
                ("with a line break", Some("\"made\\nup\"")),
                ("with a zero byte", Some("\"made\\u0000up\"")),
                ("not ASCII", Some("\"made-\u{fc}p\"")),
            ] {
                let members: Vec<(&str, &str)> = (0..3)
                    .filter_map(|n| match (n == at, bad) {
                        (true, bad) => bad.map(|bad| (NAMES[n], bad)),
                        (false, _) => Some((NAMES[n], good[n].as_str())),
                    })
                    .collect();
                assert!(
                    session_in(answer(&members).as_bytes()).is_none(),
                    "{spoiled} {what}"
                );
            }
        }
        for text in [
            "",
            "{}",
            "[]",
            "null",
            "{\"Credentials\": null}",
            "{\"Credentials\": []}",
            "not JSON",
        ] {
            assert!(session_in(text.as_bytes()).is_none(), "{text:?}");
        }
        // Members beside `Credentials`, and not in it, are no session.
        let beside = format!(
            "{{\"AccessKeyId\": {}, \"SecretAccessKey\": {}, \"SessionToken\": {}}}",
            good[0], good[1], good[2]
        );
        assert!(session_in(beside.as_bytes()).is_none());
    }

    #[test]
    fn a_role_arn_is_known_by_its_form() {
        for good in [
            "arn:aws:iam::123456789012:role/agentspace-stacks",
            "arn:aws-cn:iam::123456789012:role/agentspace-stacks",
            "arn:aws:iam::000000000000:role/a/path/agentspace-stacks",
        ] {
            assert!(is_role_arn(good), "{good:?}");
        }
        for bad in [
            "",
            "agentspace-stacks",
            "arn:aws:iam::123456789012:user/agentspace-stacks",
            "arn:aws:iam::123456789012:role/",
            "arn:aws:iam::123456789012:role/a/",
            "arn:aws:iam::123456789012:roles/a",
            "arn:aws:iam::123456789012:role",
            "arn:aws:iam::12345678901:role/a",
            "arn:aws:iam::1234567890123:role/a",
            "arn:aws:iam::12345678901x:role/a",
            "arn:aws:iam:us-east-2:123456789012:role/a",
            "arn:aws:sts::123456789012:role/a",
            "arn::iam::123456789012:role/a",
            "ARN:aws:iam::123456789012:role/a",
            "xarn:aws:iam::123456789012:role/a",
            "arn:aws:iam::123456789012:role/a b",
            "arn:aws:iam::123456789012:role/a\nb",
            "arn:aws:iam::123456789012:role/\u{fc}",
            "\"arn:aws:iam::123456789012:role/a\"",
            "--profile",
        ] {
            assert!(!is_role_arn(bad), "{bad:?}");
        }
    }

    /// What the one command says of its environment, whatever was set on it before.
    /// (plants rs6-old-token-kept, rs13-expiry-kept)
    #[test]
    fn the_command_is_given_the_three_and_the_other_three_are_taken_away() {
        let mut cmd = Command::new("x");
        for name in SET.iter().chain(REMOVED) {
            cmd.env(name, "inherited");
        }
        cmd.env("AWS_PROFILE", "kept");
        Session(VALUES.map(str::to_string)).give_to(&mut cmd);
        let given = |name: &str| {
            cmd.get_envs()
                .find(|(n, _)| *n == name)
                .and_then(|(_, value)| value?.to_str())
        };
        let says = |name: &str| cmd.get_envs().any(|(n, _)| n == name);
        for (name, value) in [
            "AWS_ACCESS_KEY_ID",
            "AWS_SECRET_ACCESS_KEY",
            "AWS_SESSION_TOKEN",
        ]
        .into_iter()
        .zip(VALUES)
        {
            assert!(given(name) == Some(value), "{name} is not the session's");
        }
        for name in [
            "AWS_SECURITY_TOKEN",
            "AWS_CREDENTIAL_EXPIRATION",
            "AWS_ACCOUNT_ID",
        ] {
            // Said, and with no value: an inherited one is taken away.
            assert!(says(name) && given(name).is_none(), "{name} is not removed");
        }
        assert!(given("AWS_PROFILE") == Some("kept"));
    }

    #[test]
    fn a_session_s_debug_shows_nothing_of_it() {
        let session = Session(VALUES.map(str::to_string));
        for shown in [format!("{session:?}"), format!("{:#?}", Some(&session))] {
            assert!(
                VALUES.iter().all(|value| !shown.contains(value)),
                "A session's Debug shows a value"
            );
        }
        assert!(format!("{session:?}") == "Session(<redacted>)");
    }

    #[test]
    fn a_failure_is_one_line() {
        for (text, line) in [
            ("A reason.", "agentspace: A reason.\n"),
            (
                "One.\r\n\r\n  Two  more.\nThree.",
                "agentspace: One. Two  more. Three.\n",
            ),
        ] {
            assert_eq!(failure_line(text), line);
        }
    }

    #[test]
    fn the_failure_starts_with_the_role_s_name() {
        assert_eq!(
            ROLE_NOT_TAKEN,
            format!("The role {STACKS_PROFILE} could not be taken: ")
        );
    }
}
