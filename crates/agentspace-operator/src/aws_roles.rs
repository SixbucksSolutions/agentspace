//! `aws-roles` (docs/operator.md, aws-roles; D215 S1, S3, U1 to U4): makes agentspace's two AWS roles
//! and the two profiles through which its programs take them, checks them, or removes them.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **Nothing is changed before a person types yes at a console** ([`Console`]), or without
//!   `-Confirm agentspace-stacks`, which says that Terry gave his word for it ([`GivenInWords`]). The
//!   built program has the one console, [`SystemConsole`]; no public function and no environment
//!   variable MAY stand in for it, and [`NoConsole`] is what a caller's own stdin gets.
//! - **Everything is read before anything is said or changed**, and the changes are made from that
//!   reading alone. An answer that is not whole is a failure, never a guess.
//! - **The profiles are written after both roles are done**, since the programs use a profile from
//!   then on, and are taken out before a role is deleted.
//! - **No error text of AWS's is printed as it came** ([`Mask`]): it names the user, the account and
//!   ARNs. No value of the settings file is printed but a `source_profile` in a change that is
//!   listed.

mod policies;
mod settings;

use std::ffi::OsString;
use std::io::{BufRead, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};

use agentspace_operator_api::{
    Aws, AwsError, Call, CallerFailure, DEFAULT_REGION, Failure, Output, Say,
};
use serde_json::Value;

use crate::{Report, Request};
use policies::{ROLES, User};
use settings::Profile;

/// What it asks once the changes are listed, with no line end.
const QUESTION: &str = "Type yes to make them, or anything else to stop: ";
const NO_CONSOLE: &str = "agentspace: aws-roles needs a yes typed at a console, and there is none here, or -Confirm agentspace-stacks. Nothing was changed. aws-roles -Check needs neither.";
const NO_YES: &str = "agentspace: No yes was given. Nothing was changed.";
const NOT_A_USER: &str = "agentspace: aws-roles needs the sign-in of an IAM user, and this one is not one. Nothing was changed.";
const NO_SETTINGS_PATH: &str = "agentspace: AWS_CONFIG_FILE does not name a file by its full path, so the AWS settings file was not found. Nothing was changed.";
const MAKE_AGAIN: &str = "aws-roles again to make";
const REMOVE_AGAIN: &str = "aws-roles -Remove again to remove";
/// Why a write of the settings is given up when the file is not what the changes were made from.
const CHANGED_MEANWHILE: &str = "the file changed while this ran";
/// The longest answer read at the question; no longer one is a yes.
const ANSWER_LIMIT: u64 = 4096;
/// How many seconds a session of either role lasts.
const HOUR: &str = "3600";

/// Where a person is asked.
pub(crate) trait Console {
    /// Whether there is one.
    fn is_there(&self) -> bool;
    /// Writes `question`, with no line end, and reads one line. `None` is an end of input, or a line
    /// that cannot be read.
    fn ask(&mut self, question: &str) -> Option<String>;
}

/// The program's own console: stdin and stderr, which MUST both be terminals, since the changes and
/// the question go to the one and the yes comes from the other.
pub(crate) struct SystemConsole;

impl Console for SystemConsole {
    fn is_there(&self) -> bool {
        std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
    }

    fn ask(&mut self, question: &str) -> Option<String> {
        let mut screen = std::io::stderr();
        screen.write_all(question.as_bytes()).ok()?;
        screen.flush().ok()?;
        let mut answer = String::new();
        let read = std::io::stdin()
            .lock()
            .take(ANSWER_LIMIT)
            .read_line(&mut answer);
        if !answer.ends_with('\n') {
            // Nobody pressed Enter, so the next message starts its own line here.
            let _ = screen.write_all(b"\n");
        }
        match read {
            Ok(1..) => Some(answer),
            _ => None,
        }
    }
}

/// No console: what a caller that gives its own stdin has.
pub(crate) struct NoConsole;

impl Console for NoConsole {
    fn is_there(&self) -> bool {
        false
    }

    fn ask(&mut self, _question: &str) -> Option<String> {
        None
    }
}

/// The yes that `-Confirm agentspace-stacks` gives (D215 U2): nothing is asked, and nothing is printed for
/// it. **A session MUST NOT give it without Terry's explicit word for these roles.**
struct GivenInWords;

impl Console for GivenInWords {
    fn is_there(&self) -> bool {
        true
    }

    fn ask(&mut self, _question: &str) -> Option<String> {
        Some("yes".to_string())
    }
}

/// What the command works on.
pub(crate) struct World<'a> {
    /// `USERPROFILE`.
    pub(crate) home: &'a Path,
    /// The program's environment as it started, for `AWS_CONFIG_FILE` and `AWS_PROFILE`.
    pub(crate) lookup: &'a dyn Fn(&str) -> Option<OsString>,
    pub(crate) aws: &'a dyn Aws,
    pub(crate) say: &'a dyn Say,
    /// What prints whatever `-Quiet` says.
    pub(crate) report: &'a dyn Report,
    /// UTC Unix seconds, for the name of the settings' copy.
    pub(crate) now: &'a dyn Fn() -> i64,
}

fn failure(message: String) -> Failure {
    Failure {
        message,
        caller: CallerFailure::Same,
    }
}

/// Runs `aws-roles` for `request`: making, `-Check` or `-Remove`.
pub(crate) fn run(
    request: &Request,
    world: &World,
    console: &mut dyn Console,
) -> Result<(), Failure> {
    // The command line has checked what `-Confirm` names, and that it is not beside `-Check`.
    let mut given = GivenInWords;
    let console: &mut dyn Console = if request.confirm.is_some() {
        &mut given
    } else {
        console
    };
    if !request.check && !console.is_there() {
        return Err(failure(NO_CONSOLE.to_string()));
    }
    let file = SettingsFile::read(world)?;
    let mut mask = Mask::default();
    let user = caller(world.aws, &mask)?;
    mask.names = user.names();
    if request.remove {
        return remove(world, &file, &user, &mask, console);
    }
    let wanted = wanted(&user)?;
    let roles = read_roles(world.aws, &mask, |role| {
        wanted.iter().find(|w| w.role == role)
    })?;
    warn_of_history(world, &file);
    if request.check {
        return check(world, &file, &user, &roles);
    }
    make(world, &file, &user, &wanted, &roles, &mask, console)
}

// ------------------------------------------------------------------------------------------ Words

/// Hides, in an error text of AWS's, whose sign-in it is (D215 U4).
#[derive(Default)]
struct Mask {
    /// The user's name, with its path and without; empty until it is known.
    names: Vec<String>,
}

impl Mask {
    /// `text` on one line, with each ARN as `<arn>`, each account as `<account>` and the user's name
    /// as `<user>`, and no full stop at its end.
    fn reason(&self, text: &str) -> String {
        // Each find is held as a control character, which the text no longer has, so that nothing
        // put in is looked at again.
        const ARN: char = '\u{1}';
        const ACCOUNT: char = '\u{2}';
        const USER: char = '\u{3}';
        let line: String = text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();

        let mut masked = String::with_capacity(line.len());
        let mut rest = line.as_str();
        while let Some(at) = rest.find("arn:") {
            masked.push_str(&rest[..at]);
            masked.push(ARN);
            let token = &rest[at..];
            let end = token
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '(' | ')'))
                .unwrap_or(token.len());
            // A sign that ends the clause is the sentence's, and stays.
            let kept = token[..end].trim_end_matches(['.', ',', ':', ';']).len();
            rest = &token[kept..];
        }
        masked.push_str(rest);

        let mut digits = String::new();
        let mut out = String::with_capacity(masked.len());
        for c in masked.chars().map(Some).chain([None]) {
            if let Some(digit) = c.filter(char::is_ascii_digit) {
                digits.push(digit);
                continue;
            }
            if digits.len() >= 12 {
                out.push(ACCOUNT);
            } else {
                out.push_str(&digits);
            }
            digits.clear();
            out.extend(c);
        }

        for name in &self.names {
            out = replace_words(&out, name, USER);
        }
        out.trim()
            .trim_end_matches(|c: char| c == '.' || c.is_whitespace())
            .replace(ARN, "<arn>")
            .replace(ACCOUNT, "<account>")
            .replace(USER, "<user>")
    }
}

/// `text` with each `word` that stands alone in it, in any case, as `mark`: no letter, digit or `_`
/// is right beside it.
fn replace_words(text: &str, word: &str, mark: char) -> String {
    if word.is_empty() {
        return text.to_string();
    }
    let joins = |c: char| c.is_alphanumeric() || c == '_';
    // ASCII case alone is folded, so every place in the one is the same place in the other.
    let (folded, word) = (text.to_ascii_lowercase(), word.to_ascii_lowercase());
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, _) in folded.match_indices(&word) {
        let end = at + word.len();
        let alone = !text[..at].chars().next_back().is_some_and(joins)
            && !text[end..].chars().next().is_some_and(joins);
        if alone {
            out.push_str(&text[from..at]);
            out.push(mark);
            from = end;
        }
    }
    out.push_str(&text[from..]);
    out
}

/// `text` with each control character as `?`, so that a name from AWS or a path stays on its line.
fn shown(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

// ------------------------------------------------------------------------------- Reading from AWS

/// A failed call, as `AWS could not be read` gives it.
fn unreadable(error: AwsError, mask: &Mask) -> Failure {
    match error {
        // The operator's own messages, which quote nothing of AWS's.
        AwsError::SignIn | AwsError::CannotRun(_) => own(error),
        AwsError::Failed(text) => unread(&mask.reason(&text)),
    }
}

/// The operator's own message for `error`, the same to every caller.
fn own(error: AwsError) -> Failure {
    failure(Failure::from(error).message)
}

fn unread(reason: &str) -> Failure {
    failure(format!(
        "agentspace: AWS could not be read: {reason}. Nothing was changed."
    ))
}

/// One reading call, with the plain sign-in.
fn read(
    aws: &dyn Aws,
    service: &'static str,
    operation: &'static str,
    args: &[&str],
) -> Result<Value, AwsError> {
    aws.call(&Call {
        region: DEFAULT_REGION,
        service,
        operation,
        args,
        output: Output::Json,
    })
}

/// An answer without the member it must hold, or with one of another form.
fn unexpected(operation: &str, member: &str) -> Failure {
    unread(&format!("Unexpected answer from {operation}: no {member}"))
}

/// The IAM user whose sign-in this is, or the refusal of any other caller.
fn caller(aws: &dyn Aws, mask: &Mask) -> Result<User, Failure> {
    let answer =
        read(aws, "sts", "get-caller-identity", &[]).map_err(|error| unreadable(error, mask))?;
    let member = |name: &str| {
        answer[name]
            .as_str()
            .ok_or_else(|| unexpected("sts get-caller-identity", name))
    };
    let (account, arn) = (member("Account")?, member("Arn")?);
    let user = User {
        account: account.to_string(),
        name: arn
            .split_once(":user/")
            .map(|(_, name)| name.to_string())
            .unwrap_or_default(),
    };
    let account_is_one = account.len() == 12 && account.bytes().all(|b| b.is_ascii_digit());
    let name_is_one = !user.name.is_empty()
        && !user.name.ends_with('/')
        && user.name.bytes().all(|b| b.is_ascii_graphic());
    if account_is_one && name_is_one && user.arn() == arn {
        Ok(user)
    } else {
        Err(failure(NOT_A_USER.to_string()))
    }
}

impl User {
    /// The names an error text may give the user by.
    fn names(&self) -> Vec<String> {
        let last = self.name.rsplit('/').next().unwrap_or_default();
        vec![self.name.clone(), last.to_string()]
    }
}

/// What a role is to be.
struct Wanted {
    role: &'static str,
    documents: policies::Documents,
}

fn wanted(user: &User) -> Result<Vec<Wanted>, Failure> {
    ROLES
        .into_iter()
        .map(|role| {
            let documents = policies::documents(role, user).map_err(|why| {
                failure(format!(
                    "agentspace: A document of the role {role} in this program cannot be used: {why}. Nothing was changed."
                ))
            })?;
            Ok(Wanted { role, documents })
        })
        .collect()
}

/// A role as AWS holds it.
struct Role {
    role: &'static str,
    /// `None` when it is not there.
    there: Option<There>,
}

struct There {
    at_the_path: bool,
    trust_is_right: bool,
    lasts_an_hour: bool,
    /// Whether the policy of the role's own name is the built-in one; `None` when it is not there.
    policy_is_right: Option<bool>,
    /// Every inline policy's name, the role's own included.
    inline: Vec<String>,
    attached: Vec<Attached>,
}

struct Attached {
    name: String,
    arn: String,
}

impl There {
    /// The inline policies that are not the role's own.
    fn others<'a>(&'a self, role: &'a str) -> impl Iterator<Item = &'a String> {
        self.inline.iter().filter(move |name| *name != role)
    }
}

/// Both roles, the first of [`ROLES`] first. `wanted` gives what a role is to be, or `None` when it is
/// to be deleted: what it holds is then not compared.
fn read_roles<'w>(
    aws: &dyn Aws,
    mask: &Mask,
    wanted: impl Fn(&str) -> Option<&'w Wanted>,
) -> Result<Vec<Role>, Failure> {
    ROLES
        .into_iter()
        .map(|role| {
            Ok(Role {
                role,
                there: read_role(aws, mask, role, wanted(role))?,
            })
        })
        .collect()
}

fn read_role(
    aws: &dyn Aws,
    mask: &Mask,
    role: &str,
    wanted: Option<&Wanted>,
) -> Result<Option<There>, Failure> {
    let named = ["--role-name", role];
    let answer = match read(aws, "iam", "get-role", &named) {
        Err(AwsError::Failed(text)) if text.contains("NoSuchEntity") => return Ok(None),
        answer => answer.map_err(|error| unreadable(error, mask))?,
    };
    let held = &answer["Role"];
    let lacks = |member: &str| unexpected("iam get-role", &format!("Role.{member}"));
    let path = held["Path"].as_str().ok_or_else(|| lacks("Path"))?;
    let seconds = held["MaxSessionDuration"]
        .as_i64()
        .ok_or_else(|| lacks("MaxSessionDuration"))?;
    let trust = &held["AssumeRolePolicyDocument"];
    if !trust.is_object() {
        return Err(lacks("AssumeRolePolicyDocument"));
    }

    let mut inline = Vec::new();
    for name in listed(aws, mask, "list-role-policies", role, "PolicyNames")? {
        match name.as_str() {
            Some(name) => inline.push(name.to_string()),
            None => return Err(unexpected("iam list-role-policies", "PolicyNames[]")),
        }
    }
    let mut policy_is_right = None;
    if let Some(wanted) = wanted
        && inline.iter().any(|name| name == role)
    {
        let args = ["--role-name", role, "--policy-name", role];
        let answer =
            read(aws, "iam", "get-role-policy", &args).map_err(|error| unreadable(error, mask))?;
        let policy @ Value::Object(_) = &answer["PolicyDocument"] else {
            return Err(unexpected("iam get-role-policy", "PolicyDocument"));
        };
        policy_is_right = Some(*policy == wanted.documents.policy);
    }
    let operation = "list-attached-role-policies";
    let mut attached = Vec::new();
    for policy in listed(aws, mask, operation, role, "AttachedPolicies")? {
        let member = |name: &str| {
            policy[name].as_str().map(str::to_string).ok_or_else(|| {
                unexpected(
                    "iam list-attached-role-policies",
                    &format!("AttachedPolicies[].{name}"),
                )
            })
        };
        attached.push(Attached {
            name: member("PolicyName")?,
            arn: member("PolicyArn")?,
        });
    }
    Ok(Some(There {
        at_the_path: path == "/",
        trust_is_right: wanted.is_some_and(|w| *trust == w.documents.trust),
        lasts_an_hour: seconds == 3600,
        policy_is_right,
        inline,
        attached,
    }))
}

/// The whole list `member` of an answer about `role`.
fn listed(
    aws: &dyn Aws,
    mask: &Mask,
    operation: &'static str,
    role: &str,
    member: &str,
) -> Result<Vec<Value>, Failure> {
    let answer = read(aws, "iam", operation, &["--role-name", role])
        .map_err(|error| unreadable(error, mask))?;
    if answer["IsTruncated"].as_bool() == Some(true) {
        return Err(unread(&format!("iam {operation} gave a part of its list")));
    }
    match &answer[member] {
        Value::Array(items) => Ok(items.clone()),
        _ => Err(unexpected(&format!("iam {operation}"), member)),
    }
}

/// The refusal of a role of this name that agentspace did not make, before it is changed or deleted.
fn at_our_path(roles: &[Role]) -> Result<(), Failure> {
    match roles
        .iter()
        .find(|r| r.there.as_ref().is_some_and(|there| !there.at_the_path))
    {
        Some(Role { role, .. }) => Err(failure(format!(
            "agentspace: The role {role} is not at the path / in AWS, so it is not one agentspace made. Nothing was changed."
        ))),
        None => Ok(()),
    }
}

/// The refusal of `-Remove` for a profile whose role is another account's: its role would not be found in
/// this one, and be told as gone.
fn in_this_account(file: &SettingsFile, user: &User) -> Result<(), Failure> {
    for (role, profile) in ROLES.into_iter().zip(&file.profiles) {
        let arn = profile.as_ref().and_then(|p| p.role_arn.as_deref());
        let account = arn
            .and_then(|arn| std::str::from_utf8(arn).ok())
            .and_then(|arn| arn.strip_prefix("arn:aws:iam::"))
            .and_then(|rest| rest.split_once(':'))
            .map(|(account, _)| account);
        if account.is_some_and(|account| account != user.account) {
            return Err(failure(format!(
                "agentspace: The profile {role} is for a role of another AWS account than the one signed in to. Nothing was changed. Sign in to that account, or run aws-roles first, which corrects the profile."
            )));
        }
    }
    Ok(())
}

// ------------------------------------------------------------------------------ The settings file

/// The AWS CLI's settings file as it was read.
struct SettingsFile {
    path: PathBuf,
    /// `None` when there is no file.
    bytes: Option<Vec<u8>>,
    /// Each role's profile, in the order of [`ROLES`], `None` for one that is not there.
    profiles: Vec<Option<Profile>>,
}

/// The settings that cannot be changed, before anything was.
fn unchangeable(reason: &str) -> Failure {
    failure(format!(
        "agentspace: The AWS settings file cannot be changed: {reason}. Nothing was changed."
    ))
}

impl SettingsFile {
    fn read(world: &World) -> Result<SettingsFile, Failure> {
        let path = settings_path(world)?;
        let bytes = bytes_of(&path).map_err(|reason| unchangeable(&reason))?;
        let profiles = ROLES
            .into_iter()
            .map(|role| settings::read_profile(bytes.as_deref().unwrap_or_default(), role))
            .collect::<Result<_, _>>()
            .map_err(|reason| unchangeable(&reason))?;
        Ok(SettingsFile {
            path,
            bytes,
            profiles,
        })
    }

    fn shown(&self) -> String {
        shown(&self.path.display().to_string())
    }
}

/// Where the AWS CLI looks for its settings (operator.md, aws-roles, The settings file).
fn settings_path(world: &World) -> Result<PathBuf, Failure> {
    let Some(named) = (world.lookup)("AWS_CONFIG_FILE") else {
        return Ok(world.home.join(".aws").join("config"));
    };
    let text = named.to_string_lossy();
    // The AWS CLI expands these and `agentspace-run` does not, so the two would read two files.
    if text.is_empty() || text.starts_with('~') || text.contains(['%', '$']) {
        return Err(failure(NO_SETTINGS_PATH.to_string()));
    }
    Ok(PathBuf::from(named))
}

/// The file's bytes, `None` for a file that is not there, or why it cannot be read.
fn bytes_of(path: &Path) -> Result<Option<Vec<u8>>, String> {
    if path.is_dir() {
        return Err("a folder stands at its path".to_string());
    }
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("it cannot be read: {}", plain(&e))),
    }
}

/// A file error in the system's own words.
fn plain(e: &std::io::Error) -> String {
    crate::retire::fragment(&e.to_string())
}

/// The file `path` names once every symbolic link is followed, whether or not it is there, so that a
/// replace leaves the link as it was.
fn followed(path: &Path) -> std::io::Result<PathBuf> {
    let mut path = path.to_path_buf();
    for _ in 0..40 {
        if !std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            return Ok(path);
        }
        let target = std::fs::read_link(&path)?;
        path = path.parent().unwrap_or(Path::new("")).join(target);
    }
    Err(std::io::Error::other("its links go round in a circle"))
}

/// Writes `new` over the settings, which MUST still be `expected`, or says why not. With `copy`, the
/// bytes that were there are kept beside the file first, under that name.
fn replace_settings(
    path: &Path,
    expected: Option<&[u8]>,
    new: &[u8],
    copy: Option<&str>,
) -> Result<(), String> {
    if bytes_of(path)?.as_deref() != expected {
        return Err(CHANGED_MEANWHILE.to_string());
    }
    let unwritten = |e: std::io::Error| format!("the settings were not written: {}", plain(&e));
    let target = followed(path).map_err(unwritten)?;
    if let Some(folder) = target.parent().filter(|f| !f.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder).map_err(unwritten)?;
    }
    if let (Some(old), Some(stamp)) = (expected, copy) {
        keep_copy(&target, old, stamp)
            .map_err(|e| format!("a copy of the settings was not made: {}", plain(&e)))?;
    }
    // A replace gives a new file the folder's own rules, so the old file's are put back.
    #[cfg(unix)]
    let rules = std::fs::metadata(&target).ok().map(|m| m.permissions());
    agentspace_state::write_atomically(&target, new).map_err(unwritten)?;
    #[cfg(unix)]
    if let Some(rules) = rules {
        std::fs::set_permissions(&target, rules).map_err(unwritten)?;
    }
    Ok(())
}

/// Makes `<file name>.agentspace-<stamp>` beside `target`, new, with `old` in it, flushed to the disk.
fn keep_copy(target: &Path, old: &[u8], stamp: &str) -> std::io::Result<()> {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".agentspace-{stamp}"));
    let path = target.with_file_name(name);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    // The settings can hold a key, so nobody reads the copy who could not read the file.
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mode = std::fs::metadata(target)?.permissions().mode();
        options.mode(mode & 0o777);
    }
    let mut copy = options.open(&path)?;
    copy.write_all(old)
        .and_then(|()| copy.sync_all())
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&path);
        })
}

/// `yyyymmddThhmmssZ`.
fn stamp(now: i64) -> String {
    agentspace_state::format_time(now).replace(['-', ':'], "")
}

/// `profile`'s `source_profile` when it can stand: one name on one line, and neither of the two.
fn usable_source(profile: Option<&Profile>) -> Option<&[u8]> {
    let source = profile?.source_profile.as_deref()?;
    let is_a_name = !source.iter().any(u8::is_ascii_control);
    (is_a_name && !is_one_of_ours(source)).then_some(source)
}

fn is_one_of_ours(name: &[u8]) -> bool {
    ROLES.iter().any(|role| role.as_bytes() == name)
}

/// Says where the AWS CLI is told to keep a history of its calls, since the session of a role is then
/// written to a file. It changes nothing and is no difference: the setting is the person's own.
fn warn_of_history(world: &World, file: &SettingsFile) {
    let bytes = file.bytes.as_deref().unwrap_or_default();
    let warn = |place: &str, profile: &str| {
        world.report.report(&format!(
            "Warning: The AWS CLI writes the sessions of agentspace's roles to its history file, since cli_history is enabled in the profile {place}. Turn it off with: aws configure set cli_history disabled{profile}"
        ));
    };
    // The profile the program's own calls sign in by, which a command without `--profile` names too.
    let plain = (world.lookup)("AWS_PROFILE")
        .and_then(|name| name.into_string().ok())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "default".to_string());
    if settings::keeps_history(bytes, &plain) {
        warn("you sign in by", "");
    }
    // The one the roles are taken from, when it is another. Its name is a value of the settings file,
    // so it is not printed.
    let source = source_for(world, file);
    if source != plain.as_bytes()
        && settings::keeps_history(bytes, &String::from_utf8_lossy(&source))
    {
        warn(
            "agentspace's profiles name as their source_profile",
            " --profile <that profile>",
        );
    }
    for role in ROLES {
        if role != plain && settings::keeps_history(bytes, role) {
            warn(role, &format!(" --profile {role}"));
        }
    }
}

/// The profile whose sign-in a new or a corrected profile goes by.
fn source_for(world: &World, file: &SettingsFile) -> Vec<u8> {
    if let Some(kept) = file.profiles.iter().find_map(|p| usable_source(p.as_ref())) {
        return kept.to_vec();
    }
    (world.lookup)("AWS_PROFILE")
        .and_then(|name| name.into_string().ok())
        .filter(|name| {
            // One that a settings file can give, which is read with no blank around it.
            !name.is_empty()
                && name.trim() == name
                && !name.contains(|c: char| c.is_control() || (c.is_whitespace() && c != ' '))
                && !is_one_of_ours(name.as_bytes())
        })
        .unwrap_or_else(|| "default".to_string())
        .into_bytes()
}

// --------------------------------------------------------------------------------------- Changes

/// One changing call of `iam`.
struct Step {
    operation: &'static str,
    args: Vec<String>,
}

fn step(operation: &'static str, args: &[&str]) -> Step {
    Step {
        operation,
        args: args.iter().map(|a| a.to_string()).collect(),
    }
}

enum Act {
    /// These calls, one at a time.
    Iam(Vec<Step>),
    /// The settings file, as these bytes.
    Settings(Vec<u8>),
}

struct Change {
    /// What it says before the yes, without its number.
    text: String,
    act: Act,
}

fn change(text: String, act: Act) -> Change {
    Change { text, act }
}

/// Lists `changes`, asks, and makes them in their order. `again` is what a person runs after a failure,
/// and for what.
fn carry_out(
    world: &World,
    file: &SettingsFile,
    changes: &[Change],
    mask: &Mask,
    again: &str,
    console: &mut dyn Console,
) -> Result<(), Failure> {
    world.report.report("These changes will be made:");
    for (n, change) in changes.iter().enumerate() {
        world.report.report(&format!("{}. {}", n + 1, change.text));
    }
    let yes = console
        .ask(QUESTION)
        .is_some_and(|answer| answer.trim().eq_ignore_ascii_case("yes"));
    if !yes {
        return Err(failure(NO_YES.to_string()));
    }

    let count = changes.len();
    let mut settings = file.bytes.as_deref();
    // One copy a run, of the file as it was before the first change to it.
    let mut copy = Some(stamp((world.now)()));
    for (made, change) in changes.iter().enumerate() {
        let n = made + 1;
        let failed = |reason: &str| {
            failure(format!(
                "agentspace: Change {n} of {count} failed: {reason}. {made} were made; run {again} the rest."
            ))
        };
        match &change.act {
            Act::Iam(steps) => {
                for step in steps {
                    let args: Vec<&str> = step.args.iter().map(String::as_str).collect();
                    let call = Call {
                        region: DEFAULT_REGION,
                        service: "iam",
                        operation: step.operation,
                        args: &args,
                        output: Output::Checked,
                    };
                    world.aws.call(&call).map_err(|error| match error {
                        AwsError::SignIn => own(error),
                        AwsError::Failed(text) => failed(&mask.reason(&text)),
                        AwsError::CannotRun(message) => failed(
                            &mask.reason(message.strip_prefix("agentspace: ").unwrap_or(&message)),
                        ),
                    })?;
                }
            }
            Act::Settings(new) => {
                replace_settings(&file.path, settings, new, copy.take().as_deref())
                    .map_err(|reason| failed(&mask.reason(&reason)))?;
                settings = Some(new);
            }
        }
        world.say.progress(&format!("Done: {n} of {count}."), None);
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------- Making

fn make(
    world: &World,
    file: &SettingsFile,
    user: &User,
    wanted: &[Wanted],
    roles: &[Role],
    mask: &Mask,
    console: &mut dyn Console,
) -> Result<(), Failure> {
    at_our_path(roles)?;
    let mut changes = Vec::new();
    for (wanted, role) in wanted.iter().zip(roles) {
        role_changes(user, wanted, role.there.as_ref(), &mut changes);
    }
    let source = source_for(world, file);
    let mut bytes = file.bytes.clone().unwrap_or_default();
    for (role, profile) in ROLES.into_iter().zip(&file.profiles) {
        if profile_differs(user, role, profile.as_ref()).is_empty() {
            continue;
        }
        let arn = user.role_arn(role);
        // A profile that has its own way to a sign-in keeps it.
        let source = usable_source(profile.as_ref()).unwrap_or(&source);
        bytes = settings::with_profile(&bytes, role, arn.as_bytes(), source)
            .map_err(|reason| unchangeable(&reason))?;
        let does = if profile.is_some() {
            "Correct the profile"
        } else {
            "Add the profile"
        };
        let joins = if profile.is_some() { "in" } else { "to" };
        let text = format!(
            "{does} {role} {joins} {}:\n[profile {role}]\nrole_arn = {arn}\nsource_profile = {}",
            file.shown(),
            shown(&String::from_utf8_lossy(source))
        );
        changes.push(change(text, Act::Settings(bytes.clone())));
    }

    if changes.is_empty() {
        world
            .report
            .report("The two AWS roles and their profiles are as agentspace makes them.");
        return Ok(());
    }
    carry_out(world, file, &changes, mask, MAKE_AGAIN, console)?;
    let mut done = "The two AWS roles and their profiles are made.".to_string();
    if roles.iter().any(|r| r.there.is_none()) {
        done.push_str(" A new role can take a minute to work everywhere in AWS.");
    }
    world.report.report(&done);
    Ok(())
}

/// What makes one role as it is to be.
fn role_changes(user: &User, wanted: &Wanted, there: Option<&There>, changes: &mut Vec<Change>) {
    let role = wanted.role;
    let user = user.arn();
    let trust = wanted.documents.trust.to_string();
    let mut add = |text: String, step: Step| changes.push(change(text, Act::Iam(vec![step])));
    let named = ["--role-name", role];
    match there {
        None => add(
            format!("Make the role {role}. {user} alone may take it, for an hour at a time."),
            step(
                "create-role",
                &[
                    &named[..],
                    &["--max-session-duration", HOUR],
                    &["--assume-role-policy-document", &trust],
                ]
                .concat(),
            ),
        ),
        Some(there) => {
            if !there.trust_is_right {
                add(
                    format!("Let {user} alone take the role {role}."),
                    step(
                        "update-assume-role-policy",
                        &[&named[..], &["--policy-document", &trust]].concat(),
                    ),
                );
            }
            if !there.lasts_an_hour {
                add(
                    format!("Let a session of the role {role} last an hour."),
                    step(
                        "update-role",
                        &[&named[..], &["--max-session-duration", HOUR]].concat(),
                    ),
                );
            }
        }
    }
    if there.is_none_or(|there| there.policy_is_right != Some(true)) {
        let policy = &wanted.documents.policy;
        add(
            // The alternate form is indented JSON.
            format!("Give the role {role} these rights and no others:\n{policy:#}"),
            step(
                "put-role-policy",
                &[
                    &named[..],
                    &["--policy-name", role],
                    &["--policy-document", &policy.to_string()],
                ]
                .concat(),
            ),
        );
    }
    let Some(there) = there else { return };
    let off = |name: &str| format!("Take the policy {} off the role {role}.", shown(name));
    for name in there.others(role) {
        add(off(name), delete_inline(role, name));
    }
    for policy in &there.attached {
        add(off(&policy.name), detach(role, policy));
    }
}

fn delete_inline(role: &str, name: &str) -> Step {
    step(
        "delete-role-policy",
        &["--role-name", role, "--policy-name", name],
    )
}

fn detach(role: &str, policy: &Attached) -> Step {
    step(
        "detach-role-policy",
        &["--role-name", role, "--policy-arn", &policy.arn],
    )
}

// ---------------------------------------------------------------------------------------- -Check

fn check(world: &World, file: &SettingsFile, user: &User, roles: &[Role]) -> Result<(), Failure> {
    let mut differs = false;
    let mut line = |kind: &str, name: &str, what: Vec<String>| {
        differs |= !what.is_empty();
        world.report.report(&if what.is_empty() {
            format!("The {kind} {name} is as agentspace makes it.")
        } else {
            format!("The {kind} {name} differs: {}.", what.join(", "))
        });
    };
    for role in roles {
        line("role", role.role, role_differs(role));
    }
    for (role, profile) in ROLES.into_iter().zip(&file.profiles) {
        line(
            "profile",
            role,
            profile_differs(user, role, profile.as_ref()),
        );
    }
    if differs {
        return Err(failure(
            "agentspace: aws-roles would change what differs. Nothing was changed.".to_string(),
        ));
    }
    Ok(())
}

/// How a role differs from what agentspace makes, in operator.md's words and order.
fn role_differs(role: &Role) -> Vec<String> {
    let Some(there) = &role.there else {
        return vec!["it is not there".to_string()];
    };
    let mut what = Vec::new();
    let mut say = |differs: bool, words: &str| {
        if differs {
            what.push(words.to_string());
        }
    };
    say(!there.at_the_path, "it is at another path");
    say(!there.trust_is_right, "another may take it");
    say(
        !there.lasts_an_hour,
        "a session lasts another time than an hour",
    );
    say(there.policy_is_right.is_none(), "its policy is not there");
    say(
        there.policy_is_right == Some(false),
        "its policy is another",
    );
    match there.others(role.role).count() + there.attached.len() {
        0 => {}
        1 => say(true, "it has 1 other policy"),
        n => say(true, &format!("it has {n} other policies")),
    }
    what
}

/// How a profile differs, in operator.md's words and order. Making corrects what this finds, and
/// nothing else.
fn profile_differs(user: &User, role: &str, profile: Option<&Profile>) -> Vec<String> {
    let Some(profile) = profile else {
        return vec!["it is not there".to_string()];
    };
    let mut what = Vec::new();
    match profile.role_arn.as_deref() {
        None => what.push("it has no role_arn"),
        Some(arn) if arn != user.role_arn(role).as_bytes() => {
            what.push("its role_arn is another");
        }
        Some(_) => {}
    }
    if usable_source(Some(profile)).is_none() {
        what.push(
            if profile
                .source_profile
                .as_deref()
                .is_some_and(is_one_of_ours)
            {
                "its source_profile is one of agentspace's"
            } else {
                // One that goes on over a second line names no profile either.
                "it has no source_profile"
            },
        );
    }
    what.into_iter().map(str::to_string).collect()
}

// --------------------------------------------------------------------------------------- -Remove

fn remove(
    world: &World,
    file: &SettingsFile,
    user: &User,
    mask: &Mask,
    console: &mut dyn Console,
) -> Result<(), Failure> {
    in_this_account(file, user)?;
    let roles = read_roles(world.aws, mask, |_| None)?;
    at_our_path(&roles)?;

    let mut changes = Vec::new();
    let profiles: Vec<&str> = ROLES
        .into_iter()
        .zip(&file.profiles)
        .filter_map(|(role, profile)| profile.as_ref().map(|_| role))
        .collect();
    if !profiles.is_empty() {
        let bytes = file.bytes.as_deref().unwrap_or_default();
        let without =
            settings::without_profiles(bytes, &ROLES).map_err(|reason| unchangeable(&reason))?;
        let noun = if profiles.len() == 1 {
            "profile"
        } else {
            "profiles"
        };
        changes.push(change(
            format!(
                "Take the {noun} {} out of {}.",
                profiles.join(" and "),
                file.shown()
            ),
            Act::Settings(without),
        ));
    }
    for role in &roles {
        let Some(there) = &role.there else { continue };
        let name = role.role;
        let mut steps: Vec<Step> = there
            .inline
            .iter()
            .map(|policy| delete_inline(name, policy))
            .collect();
        steps.extend(there.attached.iter().map(|policy| detach(name, policy)));
        steps.push(step("delete-role", &["--role-name", name]));
        changes.push(change(
            format!("Delete the role {name} and its rights."),
            Act::Iam(steps),
        ));
    }
    if changes.is_empty() {
        world
            .report
            .report("Neither AWS role is there, and neither profile.");
        return Ok(());
    }
    carry_out(world, file, &changes, mask, REMOVE_AGAIN, console)?;
    world.report.report("The two profiles and the two AWS roles are gone. agentspace calls AWS as your own sign-in.");
    Ok(())
}

#[cfg(test)]
mod tests;
