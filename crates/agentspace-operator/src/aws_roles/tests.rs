//! `aws-roles` against a stand-in AWS that holds roles and policies as AWS does, a stand-in console
//! and a throwaway home (docs/operator.md, aws-roles; D215 S1, S3, U1 to U4).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Every account and name is made up.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};

use agentspace_operator_api::SIGN_IN_MESSAGE;
use serde_json::json;

use super::*;
use crate::testing::{FakeSay, TempHome};
use crate::{Parsed, parse};

const ACCOUNT: &str = "000000000000";
const USER: &str = "arn:aws:iam::000000000000:user/someone";
const RUN: &str = "agentspace-run-command";
const STACKS: &str = "agentspace-stacks";
const NOW: i64 = 1_798_390_861;
const COPY: &str = "config.agentspace-20261227T170101Z";

/// AWS's own way to say no, with everything the mask is for in it.
const REFUSED: &str = "\nAn error occurred (AccessDenied) when calling an operation: User: arn:aws:iam::000000000000:user/someone is not\r\nauthorized: someone in 000000000000, role arn:aws:iam::111122223333:role/x.\n";
/// The same, masked, once the user's name is known.
const MASKED: &str = "An error occurred (AccessDenied) when calling an operation: User: <arn> is not  authorized: <user> in <account>, role <arn>";

// ----------------------------------------------------------------------------------- The stand-ins

#[derive(Debug, Clone, PartialEq)]
struct HeldRole {
    path: String,
    seconds: i64,
    trust: Value,
    inline: BTreeMap<String, Value>,
    attached: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
struct Made {
    operation: String,
    args: Vec<String>,
    output: Output,
    region: String,
    service: String,
    /// How many of the two profiles the settings file held when the call came.
    profiles: usize,
}

struct Cloud {
    arn: RefCell<String>,
    roles: RefCell<BTreeMap<String, HeldRole>>,
    calls: RefCell<Vec<Made>>,
    /// The call, counted from 0 over the cloud's life, that is refused, and how.
    refuse: RefCell<Option<(usize, AwsError)>>,
    /// An answer in place of the cloud's own, by operation.
    instead: RefCell<HashMap<String, Value>>,
    settings: PathBuf,
}

impl Cloud {
    fn changes(&self) -> Vec<Made> {
        self.calls
            .borrow()
            .iter()
            .filter(|c| c.output == Output::Checked)
            .cloned()
            .collect()
    }
}

fn no_such(what: &str) -> AwsError {
    AwsError::Failed(format!(
        "An error occurred (NoSuchEntity) when calling the operation: The {what} cannot be found."
    ))
}

impl Aws for Cloud {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        let at = self.calls.borrow().len();
        let held = std::fs::read(&self.settings).unwrap_or_default();
        self.calls.borrow_mut().push(Made {
            operation: call.operation.to_string(),
            args: call.args.iter().map(|a| a.to_string()).collect(),
            output: call.output,
            region: call.region.to_string(),
            service: call.service.to_string(),
            profiles: ROLES
                .iter()
                .filter(|r| settings::read_profile(&held, r).is_ok_and(|p| p.is_some()))
                .count(),
        });
        if let Some((n, error)) = &*self.refuse.borrow()
            && *n == at
        {
            return Err(error.clone());
        }
        if let Some(answer) = self.instead.borrow().get(call.operation) {
            return Ok(answer.clone());
        }
        // Every option takes a value, and each stands once.
        let mut given: HashMap<&str, &str> = HashMap::new();
        for pair in call.args.chunks(2) {
            let [name, value] = pair else {
                panic!("{} was given an option with no value", call.operation)
            };
            assert!(given.insert(name, value).is_none(), "{name}");
        }
        let mut take = |name: &str| {
            given
                .remove(name)
                .unwrap_or_else(|| panic!("{} was not given {name}", call.operation))
                .to_string()
        };
        if call.operation == "get-caller-identity" {
            let arn = self.arn.borrow().clone();
            let account = arn.split(':').nth(4).unwrap().to_string();
            return Ok(json!({"UserId": "AIDAEXAMPLE", "Account": account, "Arn": arn}));
        }
        let role = take("--role-name");
        let mut roles = self.roles.borrow_mut();
        if call.operation == "create-role" {
            assert!(!roles.contains_key(&role), "{role} is there");
            roles.insert(
                role,
                HeldRole {
                    path: "/".to_string(),
                    seconds: take("--max-session-duration").parse().unwrap(),
                    trust: serde_json::from_str(&take("--assume-role-policy-document")).unwrap(),
                    inline: BTreeMap::new(),
                    attached: Vec::new(),
                },
            );
            assert!(given.is_empty(), "{given:?}");
            return Ok(Value::Null);
        }
        let Some(held) = roles.get_mut(&role) else {
            return Err(no_such("role"));
        };
        let answer = match call.operation {
            "get-role" => json!({"Role": {
                "Path": held.path, "RoleName": role, "Arn": "arn:aws:iam::0:role/x",
                "MaxSessionDuration": held.seconds, "AssumeRolePolicyDocument": held.trust,
            }}),
            "list-role-policies" => {
                json!({"PolicyNames": held.inline.keys().collect::<Vec<_>>()})
            }
            "get-role-policy" => match held.inline.get(&take("--policy-name")) {
                Some(policy) => json!({"RoleName": role, "PolicyDocument": policy}),
                None => return Err(no_such("policy")),
            },
            "list-attached-role-policies" => {
                let policies: Vec<Value> = held
                    .attached
                    .iter()
                    .map(|(name, arn)| json!({"PolicyName": name, "PolicyArn": arn}))
                    .collect();
                json!({"AttachedPolicies": policies})
            }
            "update-assume-role-policy" => {
                held.trust = serde_json::from_str(&take("--policy-document")).unwrap();
                Value::Null
            }
            "update-role" => {
                held.seconds = take("--max-session-duration").parse().unwrap();
                Value::Null
            }
            "put-role-policy" => {
                let policy = serde_json::from_str(&take("--policy-document")).unwrap();
                held.inline.insert(take("--policy-name"), policy);
                Value::Null
            }
            "delete-role-policy" => match held.inline.remove(&take("--policy-name")) {
                Some(_) => Value::Null,
                None => return Err(no_such("policy")),
            },
            "detach-role-policy" => {
                let arn = take("--policy-arn");
                let before = held.attached.len();
                held.attached.retain(|(_, held)| *held != arn);
                assert_eq!(held.attached.len() + 1, before, "{arn}");
                Value::Null
            }
            "delete-role" => {
                if !held.inline.is_empty() || !held.attached.is_empty() {
                    return Err(AwsError::Failed(
                        "An error occurred (DeleteConflict): it has policies.".to_string(),
                    ));
                }
                roles.remove(&role);
                Value::Null
            }
            other => panic!("Nothing asks for {other}"),
        };
        assert!(given.is_empty(), "{} got {given:?}", call.operation);
        Ok(answer)
    }
}

/// A console at which `answer` is typed, or none.
struct Typist<'a> {
    there: bool,
    answer: Option<String>,
    say: &'a FakeSay,
    /// Done while the question stands.
    meanwhile: Option<Box<dyn FnMut() + 'a>>,
}

impl Console for Typist<'_> {
    fn is_there(&self) -> bool {
        self.there
    }
    fn ask(&mut self, question: &str) -> Option<String> {
        self.say.lines.borrow_mut().push(question.to_string());
        if let Some(act) = &mut self.meanwhile {
            act();
        }
        self.answer.clone()
    }
}

/// The roles AWS holds, and each file in the settings' folder with its bytes.
type State = (BTreeMap<String, HeldRole>, Vec<(String, Vec<u8>)>);

struct Bench {
    home: TempHome,
    cloud: Cloud,
    env: RefCell<HashMap<String, String>>,
    quiet: Cell<bool>,
}

/// What a run printed, its failure's line last, and whether it succeeded.
struct Ran {
    ok: bool,
    lines: Vec<String>,
}

impl Ran {
    #[track_caller]
    fn done(self) -> Vec<String> {
        assert!(self.ok, "{:?}", self.lines.last());
        self.lines
    }
    #[track_caller]
    fn failed(&self) -> &str {
        assert!(!self.ok, "{:?}", self.lines);
        self.lines.last().unwrap()
    }
    fn asked(&self) -> bool {
        self.lines.iter().any(|l| l == QUESTION)
    }
    /// The first line of each change listed.
    fn listed(&self) -> Vec<String> {
        self.lines
            .iter()
            .skip_while(|l| *l != "These changes will be made:")
            .skip(1)
            .take_while(|l| *l != QUESTION)
            .map(|l| l.lines().next().unwrap().to_string())
            .collect()
    }
}

impl Bench {
    fn new(name: &str) -> Bench {
        let home = TempHome::new(name);
        let settings = home.path().join("home").join(".aws").join("config");
        Bench {
            home,
            cloud: Cloud {
                arn: RefCell::new(USER.to_string()),
                roles: RefCell::default(),
                calls: RefCell::default(),
                refuse: RefCell::default(),
                instead: RefCell::default(),
                settings,
            },
            env: RefCell::default(),
            quiet: Cell::new(false),
        }
    }

    /// One with both roles and both profiles as agentspace makes them, its calls forgotten.
    fn whole(name: &str) -> Bench {
        let bench = Bench::new(name);
        bench.write("[default]\nregion = us-east-1\n");
        bench.make("yes").done();
        bench.remove_copies();
        bench.cloud.calls.borrow_mut().clear();
        bench
    }

    fn settings(&self) -> &Path {
        &self.cloud.settings
    }
    fn write(&self, text: &str) {
        std::fs::create_dir_all(self.settings().parent().unwrap()).unwrap();
        std::fs::write(self.settings(), text).unwrap();
    }
    fn text(&self) -> String {
        std::fs::read_to_string(self.settings()).unwrap()
    }
    /// The names in the settings' folder, in order.
    fn folder(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.settings().parent().unwrap()) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
    fn remove_copies(&self) {
        for name in self.folder() {
            if name != "config" {
                std::fs::remove_file(self.settings().with_file_name(name)).unwrap();
            }
        }
    }
    fn set(&self, name: &str, value: &str) {
        self.env
            .borrow_mut()
            .insert(name.to_string(), value.to_string());
    }
    fn refuse(&self, at: usize, error: AwsError) {
        *self.cloud.refuse.borrow_mut() = Some((at, error));
    }

    fn go(
        &self,
        flags: &[&str],
        there: bool,
        answer: Option<&str>,
        meanwhile: Option<Box<dyn FnMut() + '_>>,
    ) -> Ran {
        let mut args = vec!["aws-roles".to_string()];
        args.extend(flags.iter().map(|f| f.to_string()));
        let Parsed::Run(request) = parse(&args) else {
            panic!("{args:?} is no command line")
        };
        let say = FakeSay::new(self.quiet.get());
        let mut console = Typist {
            there,
            answer: answer.map(str::to_string),
            say: &say,
            meanwhile,
        };
        let ran = run(
            &request,
            &World {
                home: &self.home.path().join("home"),
                lookup: &|name| self.env.borrow().get(name).map(OsString::from),
                aws: &self.cloud,
                say: &say,
                report: &say,
                now: &|| NOW,
            },
            &mut console,
        );
        let mut lines = say.lines();
        let ok = ran.is_ok();
        if let Err(failure) = ran {
            assert_eq!(failure.caller, CallerFailure::Same);
            assert_eq!(failure.message.lines().count(), 1, "{}", failure.message);
            lines.push(failure.message);
        }
        Ran { ok, lines }
    }

    fn make(&self, answer: &str) -> Ran {
        self.go(&[], true, Some(answer), None)
    }
    fn check(&self) -> Ran {
        // A check needs no console, and one that asked would hear no.
        self.go(&["-Check"], false, None, None)
    }
    fn remove(&self, answer: &str) -> Ran {
        self.go(&["-Remove"], true, Some(answer), None)
    }

    #[track_caller]
    fn is_whole(&self) {
        let lines = self.check().done();
        assert_eq!(
            lines,
            [
                "The role agentspace-run-command is as agentspace makes it.",
                "The role agentspace-stacks is as agentspace makes it.",
                "The profile agentspace-run-command is as agentspace makes it.",
                "The profile agentspace-stacks is as agentspace makes it.",
            ]
        );
    }

    /// Everything a run could change.
    fn state(&self) -> State {
        let files = self
            .folder()
            .into_iter()
            .map(|name| {
                let bytes = std::fs::read(self.settings().with_file_name(&name)).unwrap();
                (name, bytes)
            })
            .collect();
        (self.cloud.roles.borrow().clone(), files)
    }
}

fn someone() -> User {
    User {
        account: ACCOUNT.to_string(),
        name: "someone".to_string(),
    }
}

fn right(role: &str) -> HeldRole {
    let documents = policies::documents(role, &someone()).unwrap();
    HeldRole {
        path: "/".to_string(),
        seconds: 3600,
        trust: documents.trust,
        inline: BTreeMap::from([(role.to_string(), documents.policy)]),
        attached: Vec::new(),
    }
}

const PROFILES: &str = "[profile agentspace-run-command]\nrole_arn = arn:aws:iam::000000000000:role/agentspace-run-command\nsource_profile = default\n\n[profile agentspace-stacks]\nrole_arn = arn:aws:iam::000000000000:role/agentspace-stacks\nsource_profile = default\n";

// ----------------------------------------------------------------------------------------- Making

#[test]
fn both_roles_and_both_profiles_are_made_from_nothing_after_a_yes() {
    let bench = Bench::new("aws-roles-make");
    bench.write("[default]\nregion = us-east-1\n");
    let lines = bench.make(" Yes\r\n").done();

    let path = bench.settings().display().to_string();
    let rights = |role: &str| {
        let policy = policies::documents(role, &someone()).unwrap().policy;
        serde_json::to_string_pretty(&policy).unwrap()
    };
    let expected = [
        "These changes will be made:".to_string(),
        format!("1. Make the role {RUN}. {USER} alone may take it, for an hour at a time."),
        format!("2. Give the role {RUN} these rights and no others:\n{}", rights(RUN)),
        format!("3. Make the role {STACKS}. {USER} alone may take it, for an hour at a time."),
        format!("4. Give the role {STACKS} these rights and no others:\n{}", rights(STACKS)),
        format!("5. Add the profile {RUN} to {path}:\n[profile {RUN}]\nrole_arn = arn:aws:iam::{ACCOUNT}:role/{RUN}\nsource_profile = default"),
        format!("6. Add the profile {STACKS} to {path}:\n[profile {STACKS}]\nrole_arn = arn:aws:iam::{ACCOUNT}:role/{STACKS}\nsource_profile = default"),
        QUESTION.to_string(),
        "Done: 1 of 6.".to_string(),
        "Done: 2 of 6.".to_string(),
        "Done: 3 of 6.".to_string(),
        "Done: 4 of 6.".to_string(),
        "Done: 5 of 6.".to_string(),
        "Done: 6 of 6.".to_string(),
        "The two AWS roles and their profiles are made. A new role can take a minute to work everywhere in AWS.".to_string(),
    ];
    assert_eq!(lines, expected);

    // What AWS and the file then hold, compared with what they are to be and not with the calls.
    let (roles, files) = bench.state();
    assert_eq!(
        roles,
        BTreeMap::from([
            (RUN.to_string(), right(RUN)),
            (STACKS.to_string(), right(STACKS))
        ])
    );
    assert_eq!(
        files,
        [
            (
                "config".to_string(),
                format!("[default]\nregion = us-east-1\n\n{PROFILES}").into_bytes()
            ),
            // One copy, of the file as it was before the first of the two changes to it.
            (
                COPY.to_string(),
                b"[default]\nregion = us-east-1\n".to_vec()
            ),
        ]
    );
    // The programs use a profile from the moment it is there, so both roles are done by then.
    let calls = bench.cloud.calls.borrow().clone();
    assert!(calls.iter().all(|c| c.profiles == 0));
    assert!(calls.iter().all(|c| c.region == "us-east-2"));
    let kinds: Vec<(&str, &str)> = calls
        .iter()
        .map(|c| (c.service.as_str(), c.operation.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("sts", "get-caller-identity"),
            ("iam", "get-role"),
            ("iam", "get-role"),
            ("iam", "create-role"),
            ("iam", "put-role-policy"),
            ("iam", "create-role"),
            ("iam", "put-role-policy"),
        ]
    );
    bench.is_whole();
}

#[test]
fn a_document_goes_on_the_command_line_as_compact_json() {
    let bench = Bench::new("aws-roles-compact");
    bench.make("yes").done();
    let documents: Vec<String> = bench
        .cloud
        .changes()
        .iter()
        .flat_map(|c| c.args.clone())
        .filter(|a| a.starts_with('{'))
        .collect();
    assert_eq!(documents.len(), 4);
    for document in documents {
        let value: Value = serde_json::from_str(&document).unwrap();
        assert_eq!(document, serde_json::to_string(&value).unwrap());
    }
}

#[test]
fn a_missing_file_and_its_folder_are_made_and_no_copy_is_kept() {
    let bench = Bench::new("aws-roles-no-file");
    assert!(!bench.settings().parent().unwrap().exists());
    bench.make("yes").done();
    assert_eq!(bench.folder(), ["config"]);
    let ending = if cfg!(windows) { "\r\n" } else { "\n" };
    assert_eq!(bench.text(), PROFILES.replace('\n', ending));
}

#[test]
fn a_second_run_makes_no_changing_call_asks_nothing_and_writes_nothing() {
    let bench = Bench::whole("aws-roles-again");
    let before = bench.state();
    // It needs a console all the same, and hears no from it.
    let ran = bench.make("no");
    assert!(!ran.asked());
    assert_eq!(
        ran.done(),
        ["The two AWS roles and their profiles are as agentspace makes them."]
    );
    assert_eq!(bench.state(), before);
    assert!(bench.cloud.changes().is_empty());
}

/// Each way AWS or the settings can differ, one at a time: what `-Check` says of it, and the one
/// change that mends it.
#[test]
fn each_difference_alone_is_found_by_check_and_mended_by_one_change() {
    type Spoil = fn(&Bench);
    fn with(bench: &Bench, role: &str, act: impl Fn(&mut HeldRole)) {
        act(bench.cloud.roles.borrow_mut().get_mut(role).unwrap());
    }
    fn edit(bench: &Bench, from: &str, to: &str) {
        let text = bench.text();
        assert_eq!(text.matches(from).count(), 1, "{from}");
        bench.write(&text.replace(from, to));
    }
    let cases: Vec<(Spoil, &str, &str)> = vec![
        (
            |b| {
                with(b, RUN, |r| {
                    r.trust["Statement"][0]["Principal"]["AWS"] = json!("*")
                })
            },
            "The role agentspace-run-command differs: another may take it.",
            "1. Let arn:aws:iam::000000000000:user/someone alone take the role agentspace-run-command.",
        ),
        (
            |b| with(b, STACKS, |r| r.seconds = 7200),
            "The role agentspace-stacks differs: a session lasts another time than an hour.",
            "1. Let a session of the role agentspace-stacks last an hour.",
        ),
        (
            |b| with(b, STACKS, |r| r.inline.clear()),
            "The role agentspace-stacks differs: its policy is not there.",
            "1. Give the role agentspace-stacks these rights and no others:",
        ),
        (
            |b| {
                with(b, RUN, |r| {
                    let policy = r.inline.get_mut(RUN).unwrap();
                    policy["Statement"][0]["Action"] = json!("ssm:*");
                })
            },
            "The role agentspace-run-command differs: its policy is another.",
            "1. Give the role agentspace-run-command these rights and no others:",
        ),
        (
            |b| {
                with(b, STACKS, |r| {
                    r.inline.insert("more".to_string(), json!({}));
                })
            },
            "The role agentspace-stacks differs: it has 1 other policy.",
            "1. Take the policy more off the role agentspace-stacks.",
        ),
        (
            |b| {
                with(b, RUN, |r| {
                    let arn = "arn:aws:iam::aws:policy/AdministratorAccess".to_string();
                    r.attached.push(("Administrator\nAccess".to_string(), arn));
                })
            },
            "The role agentspace-run-command differs: it has 1 other policy.",
            "1. Take the policy Administrator?Access off the role agentspace-run-command.",
        ),
        (
            |b| {
                let text = b.text();
                b.write(&text[..text.find("\n[profile agentspace-stacks]").unwrap()]);
            },
            "The profile agentspace-stacks differs: it is not there.",
            "1. Add the profile agentspace-stacks to <path>:",
        ),
        (
            |b| {
                edit(
                    b,
                    "role_arn = arn:aws:iam::000000000000:role/agentspace-stacks\n",
                    "",
                )
            },
            "The profile agentspace-stacks differs: it has no role_arn.",
            "1. Correct the profile agentspace-stacks in <path>:",
        ),
        (
            |b| {
                edit(
                    b,
                    "000000000000:role/agentspace-run-command",
                    "111122223333:role/x",
                )
            },
            "The profile agentspace-run-command differs: its role_arn is another.",
            "1. Correct the profile agentspace-run-command in <path>:",
        ),
        (
            |b| {
                edit(
                    b,
                    "agentspace-stacks\nsource_profile = default",
                    "agentspace-stacks",
                )
            },
            "The profile agentspace-stacks differs: it has no source_profile.",
            "1. Correct the profile agentspace-stacks in <path>:",
        ),
        (
            |b| {
                let to = "agentspace-stacks\nsource_profile = agentspace-run-command";
                edit(b, "agentspace-stacks\nsource_profile = default", to);
            },
            "The profile agentspace-stacks differs: its source_profile is one of agentspace's.",
            "1. Correct the profile agentspace-stacks in <path>:",
        ),
    ];
    let clean = Bench::whole("aws-roles-clean").state();
    let mut clean_lines: Vec<String> = format!("[default]\nregion = us-east-1\n\n{PROFILES}")
        .lines()
        .map(str::to_string)
        .collect();
    clean_lines.sort();
    for (spoil, found, mends) in cases {
        let bench = Bench::whole("aws-roles-spoiled");
        spoil(&bench);
        let before = bench.state();
        assert_ne!(before, clean, "{found}");

        let ran = bench.check();
        assert_eq!(
            ran.failed(),
            "agentspace: aws-roles would change what differs. Nothing was changed."
        );
        let differ: Vec<&String> = ran
            .lines
            .iter()
            .filter(|l| l.contains("differs:"))
            .collect();
        assert_eq!(differ, [found]);
        assert_eq!(ran.lines.len(), 5, "{found}");
        assert_eq!(bench.state(), before, "{found}");
        assert!(bench.cloud.changes().is_empty(), "{found}");

        let ran = bench.make("yes");
        let path = bench.settings().display().to_string();
        assert_eq!(ran.listed(), [mends.replace("<path>", &path)]);
        assert_eq!(
            ran.done().last().unwrap(),
            "The two AWS roles and their profiles are made.",
            "{found}"
        );
        bench.remove_copies();
        assert_eq!(bench.state().0, clean.0, "{found}");
        // A line that was missing goes right after its header, so the lines alone are the same.
        let lines = |text: &str| {
            let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
            lines.sort();
            lines
        };
        assert_eq!(lines(&bench.text()), clean_lines, "{found}");
        bench.is_whole();
    }
}

/// A role that is gone is made whole again, and `-Check` names it alone.
#[test]
fn a_missing_role_is_made_with_its_rights() {
    for role in ROLES {
        let bench = Bench::whole("aws-roles-one-gone");
        let clean = bench.state();
        bench.cloud.roles.borrow_mut().remove(role);
        assert!(
            bench
                .check()
                .lines
                .contains(&format!("The role {role} differs: it is not there."))
        );
        let ran = bench.make("yes");
        assert_eq!(ran.listed().len(), 2);
        ran.done();
        assert_eq!(bench.state(), clean);
    }
}

#[test]
fn check_names_every_difference_in_its_order() {
    let bench = Bench::whole("aws-roles-many");
    {
        let mut roles = bench.cloud.roles.borrow_mut();
        let held = roles.get_mut(RUN).unwrap();
        held.path = "/x/".to_string();
        held.trust = json!({});
        held.seconds = 43200;
        held.inline = BTreeMap::from([("a".to_string(), json!({}))]);
        held.attached = vec![("b".to_string(), "arn:b".to_string())];
        roles.get_mut(STACKS).unwrap().path = "/x/".to_string();
    }
    bench.write("[profile agentspace-run-command]\n");
    assert_eq!(
        bench.check().lines,
        [
            "The role agentspace-run-command differs: it is at another path, another may take it, a session lasts another time than an hour, its policy is not there, it has 2 other policies.",
            "The role agentspace-stacks differs: it is at another path.",
            "The profile agentspace-run-command differs: it has no role_arn, it has no source_profile.",
            "The profile agentspace-stacks differs: it is not there.",
            "agentspace: aws-roles would change what differs. Nothing was changed.",
        ]
    );
}

/// The order AWS gives members in is not a difference.
#[test]
fn documents_are_compared_as_json() {
    let bench = Bench::whole("aws-roles-order");
    {
        let mut roles = bench.cloud.roles.borrow_mut();
        let held = roles.get_mut(RUN).unwrap();
        let turned: serde_json::Map<String, Value> = held
            .trust
            .as_object()
            .unwrap()
            .iter()
            .rev()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        assert_ne!(
            Value::Object(turned.clone()).to_string(),
            held.trust.to_string()
        );
        held.trust = Value::Object(turned);
    }
    bench.is_whole();
}

#[test]
fn a_role_at_another_path_is_never_changed_or_deleted() {
    for role in ROLES {
        let bench = Bench::whole("aws-roles-path");
        {
            let mut roles = bench.cloud.roles.borrow_mut();
            let held = roles.get_mut(role).unwrap();
            held.path = "/theirs/".to_string();
            held.seconds = 7200;
        }
        let before = bench.state();
        for ran in [bench.make("yes"), bench.remove("yes")] {
            assert!(!ran.asked());
            assert_eq!(
                ran.lines,
                [format!(
                    "agentspace: The role {role} is not at the path / in AWS, so it is not one agentspace made. Nothing was changed."
                )]
            );
        }
        assert_eq!(bench.state(), before);
        assert!(bench.cloud.changes().is_empty());
    }
}

#[test]
fn the_profiles_go_by_the_sign_in_one_of_them_has_then_aws_profile_then_default() {
    let run_by = |source: &str| {
        format!("[profile agentspace-run-command]\nrole_arn = old\nsource_profile = {source}\n")
    };
    let cases: [(String, Option<&str>, &str, &str); 10] = [
        (String::new(), None, "default", "default"),
        (String::new(), Some(""), "default", "default"),
        (String::new(), Some("work"), "work", "work"),
        (String::new(), Some(STACKS), "default", "default"),
        (String::new(), Some("a\nb"), "default", "default"),
        // A no-break space, for which the command would refuse its own file from then on.
        (String::new(), Some("a\u{a0}b"), "default", "default"),
        (run_by("mine"), Some("work"), "mine", "mine"),
        (run_by(STACKS), Some("work"), "work", "work"),
        (
            "[profile agentspace-stacks]\nsource_profile = theirs\n".to_string(),
            Some("work"),
            "theirs",
            "theirs",
        ),
        // Each keeps a way of its own that can stand.
        (
            format!(
                "{}\n[profile agentspace-stacks]\nsource_profile = b\n",
                run_by("a")
            ),
            None,
            "a",
            "b",
        ),
    ];
    for (before, variable, run, stacks) in cases {
        let bench = Bench::new("aws-roles-source");
        bench.write(&before);
        if let Some(value) = variable {
            bench.set("AWS_PROFILE", value);
        }
        let ran = bench.make("yes");
        let shown = |source: &str| {
            ran.lines
                .iter()
                .any(|l| l.ends_with(&format!("\nsource_profile = {source}")))
        };
        assert!(shown(run) && shown(stacks), "{before:?}");
        ran.done();
        let after = bench.text();
        for (role, source) in [(RUN, run), (STACKS, stacks)] {
            let read = settings::read_profile(after.as_bytes(), role)
                .unwrap()
                .unwrap();
            assert_eq!(
                read.source_profile.as_deref(),
                Some(source.as_bytes()),
                "{before:?} {variable:?}"
            );
        }
        bench.is_whole();
    }
}

#[test]
fn no_value_of_the_settings_is_printed_but_the_source_profile() {
    let bench = Bench::new("aws-roles-values");
    bench.write("[default]\naws_secret_access_key = SECRET-1\n[profile agentspace-stacks]\nrole_arn = SECRET-2\nregion = SECRET-3\nsource_profile = mine\n");
    for ran in [
        bench.check(),
        bench.make("no"),
        bench.remove("no"),
        bench.make("yes"),
    ] {
        assert!(!ran.lines.concat().contains("SECRET"), "{:?}", ran.lines);
    }
    assert!(bench.text().contains("region = SECRET-3\n"));
}

/// The AWS CLI writes each answer of AWS's, a role's session among them, to a file when it is told to.
#[test]
fn a_history_of_the_aws_clis_calls_is_warned_of_and_is_no_difference() {
    let warning = |place: &str, profile: &str| {
        format!(
            "Warning: The AWS CLI writes the sessions of agentspace's roles to its history file, since cli_history is enabled in the profile {place}. Turn it off with: aws configure set cli_history disabled{profile}"
        )
    };
    let plain = warning("you sign in by", "");
    let source = warning(
        "agentspace's profiles name as their source_profile",
        " --profile <that profile>",
    );
    let stacks = warning("agentspace-stacks", " --profile agentspace-stacks");
    let bench = Bench::whole("aws-roles-history");
    let quiet = bench.check().done();
    let whole = bench.text();
    let on = "cli_history = enabled\n";
    let region = "region = us-east-1\n";
    let header = "[profile agentspace-stacks]\n";
    for (text, expected) in [
        (whole.replacen(region, on, 1), vec![&plain]),
        (
            whole.replacen(header, &format!("{header}{on}"), 1),
            vec![&stacks],
        ),
        (
            whole
                .replacen(region, on, 1)
                .replacen(header, &format!("{header}{on}"), 1),
            vec![&plain, &stacks],
        ),
    ] {
        bench.write(&text);
        let before = bench.state();
        for (ran, last) in [
            (bench.check(), &quiet[..]),
            (
                bench.make("no"),
                &[
                    "The two AWS roles and their profiles are as agentspace makes them."
                        .to_string(),
                ][..],
            ),
        ] {
            let lines = ran.done();
            let (warned, rest) = lines.split_at(expected.len());
            assert_eq!(warned.iter().collect::<Vec<_>>(), expected);
            assert_eq!(rest, last);
        }
        assert_eq!(bench.state(), before, "the setting is the person's own");
        assert!(!bench.remove("no").lines.concat().contains("Warning"));
    }

    // The program signs in by AWS_PROFILE, and the roles are taken from another profile.
    bench.write(&whole.replacen(region, on, 1));
    bench.set("AWS_PROFILE", "mine");
    assert_eq!(bench.check().done()[0], source);
    bench.quiet.set(true);
    assert_eq!(
        bench.check().done()[0],
        source,
        "-Quiet withholds no warning here"
    );
}

// --------------------------------------------------------------------------- The yes, the console

#[test]
fn anything_but_yes_changes_nothing() {
    for answer in [
        None,
        Some(""),
        Some("no\n"),
        Some("y\n"),
        Some("yes please\n"),
        Some("yess"),
    ] {
        let bench = Bench::new("aws-roles-no");
        bench.write("[default]\n");
        let before = bench.state();
        let ran = bench.go(&[], true, answer, None);
        assert!(ran.asked());
        assert_eq!(
            ran.failed(),
            "agentspace: No yes was given. Nothing was changed."
        );
        assert_eq!(bench.state(), before, "{answer:?}");

        let bench = Bench::whole("aws-roles-no-remove");
        let before = bench.state();
        let ran = bench.go(&["-Remove"], true, answer, None);
        assert!(ran.asked());
        assert_eq!(
            ran.failed(),
            "agentspace: No yes was given. Nothing was changed."
        );
        assert_eq!(bench.state(), before, "{answer:?}");
        assert!(bench.cloud.changes().is_empty());
    }
}

#[test]
fn with_no_console_nothing_is_read_and_no_call_is_made() {
    for flags in [&[][..], &["-Remove"]] {
        let bench = Bench::new("aws-roles-no-console");
        // A reading of the settings would refuse this folder in other words.
        std::fs::create_dir_all(bench.settings()).unwrap();
        let ran = bench.go(flags, false, Some("yes"), None);
        assert_eq!(
            ran.lines,
            [
                "agentspace: aws-roles needs a yes typed at a console, and there is none here, or -Confirm agentspace-stacks. Nothing was changed. aws-roles -Check needs neither."
            ]
        );
        assert!(bench.cloud.calls.borrow().is_empty());
    }
}

/// Terry's go-ahead given in words, D215 U2: every change is listed first, as before a question.
#[test]
fn confirm_stands_for_the_yes_and_needs_no_console() {
    let asked = Bench::new("aws-roles-asked");
    let bench = Bench::new("aws-roles-confirm");
    for bench in [&asked, &bench] {
        bench.write("[default]\nregion = us-east-1\n");
    }
    let confirm = ["-Confirm", STACKS];
    for flags in [&[][..], &["-Remove"]] {
        let told = asked.go(flags, true, Some("yes"), None).done();
        let path = |b: &Bench| b.settings().display().to_string();
        let wanted: Vec<String> = told
            .iter()
            .filter(|l| *l != QUESTION)
            .map(|l| l.replace(&path(&asked), &path(&bench)))
            .collect();
        // Its console is none, and would hear no.
        let ran = bench.go(&[flags, &confirm].concat(), false, Some("no"), None);
        assert_eq!(ran.done(), wanted);
        assert_eq!(bench.state(), asked.state());
        for bench in [&asked, &bench] {
            bench.remove_copies();
        }
    }
    assert!(bench.cloud.roles.borrow().is_empty());
}

/// The program's own way in without a console: a caller's stdin is none, whatever it holds.
#[test]
fn a_callers_own_stdin_is_no_console() {
    for flags in [vec!["aws-roles"], vec!["aws-roles", "-Remove"]] {
        let home = TempHome::new("aws-roles-stdin");
        let missing = home.path().join("no-such-program");
        let lookup = |name: &str| match name {
            "USERPROFILE" => Some(home.path().join("home").into_os_string()),
            "SystemRoot" => Some(home.path().join("root").into_os_string()),
            "AGENTSPACE_AWS_CMD" => Some(missing.clone().into_os_string()),
            _ => None,
        };
        let args: Vec<String> = flags.iter().map(|f| f.to_string()).collect();
        let (err_path, mut out) = (home.path().join("err"), Vec::new());
        let err = std::fs::File::create(&err_path).unwrap();
        let mut stdin = std::io::Cursor::new(b"yes\nyes\n".to_vec());
        let code = crate::run_with_stdin(&args, &lookup, &mut out, Box::new(err), &mut stdin);
        assert_eq!((code, out.len(), stdin.position()), (1, 0, 0));
        assert_eq!(
            std::fs::read_to_string(&err_path).unwrap(),
            format!("{NO_CONSOLE}\n")
        );
    }
}

#[test]
fn dispatch_never_runs_it() {
    let request = match parse(&["aws-roles".to_string()]) {
        Parsed::Run(request) => request,
        other => panic!("{other:?}"),
    };
    let home = TempHome::new("aws-roles-dispatch");
    let (ctx, say) = (home.ctx(), FakeSay::new(false));
    let aws = crate::testing::FakeAws::new(Vec::new());
    let refused = crate::dispatch(
        &request,
        &crate::Parts {
            ctx: &ctx,
            ca_env: &crate::CaEnv::default(),
            say: &say,
            report: &say,
            aws: &aws,
            remote: &crate::testing::FakeRemote::new(0),
            clock: &crate::testing::FakeClock::new(),
            reach: &crate::testing::FakeReach::default(),
        },
    );
    assert_eq!(
        refused.unwrap_err().message,
        "agentspace: aws-roles reads its yes from stdin, so the program runs it, never dispatch."
    );
    assert!(aws.calls().is_empty() && say.lines().is_empty());
}

#[test]
fn quiet_withholds_progress_alone() {
    let bench = Bench::new("aws-roles-quiet");
    bench.quiet.set(true);
    let lines = bench.make("yes").done();
    assert!(!lines.iter().any(|l| l.starts_with("Done:")));
    // The heading, six changes, the question and the end.
    assert_eq!(lines.len(), 9);
    assert_eq!(bench.check().done().len(), 4);
    let lines = bench.remove("yes").done();
    assert_eq!(lines.len(), 6);
}

// ------------------------------------------------------------------------------- What AWS answers

#[test]
fn only_an_iam_users_own_sign_in_is_taken() {
    for arn in [
        "arn:aws:iam::000000000000:root",
        "arn:aws:sts::000000000000:assumed-role/admin/someone",
        "arn:aws:sts::000000000000:federated-user/someone",
        "arn:aws:iam::000000000000:user/",
        "arn:aws:iam::000000000000:user/x/",
        "arn:aws:iam::00000000000:user/someone",
        "arn:aws:iam::00000000000x:user/someone",
        "arn:aws-cn:iam::000000000000:user/someone",
        "arn:aws:iam::000000000000:role/x:user/someone",
        "arn:aws:iam::000000000000:user/some one",
    ] {
        let bench = Bench::new("aws-roles-not-a-user");
        *bench.cloud.arn.borrow_mut() = arn.to_string();
        for ran in [bench.make("yes"), bench.check(), bench.remove("yes")] {
            assert_eq!(
                ran.lines,
                [
                    "agentspace: aws-roles needs the sign-in of an IAM user, and this one is not one. Nothing was changed."
                ],
                "{arn}"
            );
        }
        assert_eq!(bench.cloud.calls.borrow().len(), 3);
    }
    let bench = Bench::new("aws-roles-two-accounts");
    let answer = json!({"Account": "111122223333", "Arn": USER});
    bench
        .cloud
        .instead
        .borrow_mut()
        .insert("get-caller-identity".to_string(), answer);
    assert_eq!(bench.check().lines, [NOT_A_USER]);
}

#[test]
fn a_users_path_is_part_of_the_one_who_may_take_the_roles() {
    let bench = Bench::new("aws-roles-user-path");
    let arn = "arn:aws:iam::000000000000:user/teams/red/someone";
    *bench.cloud.arn.borrow_mut() = arn.to_string();
    let ran = bench.make("yes");
    assert!(ran.listed()[0].contains(&format!(" {arn} alone may take it")));
    ran.done();
    for role in bench.cloud.roles.borrow().values() {
        assert_eq!(role.trust["Statement"][0]["Principal"]["AWS"], arn);
    }
    bench.is_whole();
}

/// Every call of a run, refused in its turn: before the yes nothing is changed, and after it what was
/// made stays, is counted, and a second run does the rest.
fn refuse_each(name: &str, start: fn(&str) -> Bench, flags: &[&str], end: impl Fn(&Bench)) {
    let again = if flags.contains(&"-Remove") {
        "aws-roles -Remove again to remove"
    } else {
        "aws-roles again to make"
    };
    let clean = start(name);
    clean.go(flags, true, Some("yes"), None).done();
    let all = clean.cloud.calls.borrow().clone();
    let reads = all.iter().filter(|c| c.output == Output::Json).count();
    assert!(all.len() > reads);
    for at in 0..all.len() {
        let bench = start(name);
        let before = bench.state();
        bench.refuse(at, AwsError::Failed(REFUSED.to_string()));
        let ran = bench.go(flags, true, Some("yes"), None);
        assert_eq!(bench.cloud.calls.borrow().len(), at + 1, "Call {at}");
        let line = ran.failed().to_string();
        assert!(
            !line.contains(ACCOUNT) && !line.contains("111122223333") && !line.contains("arn:"),
            "{line}"
        );
        if at < reads {
            assert!(!ran.asked(), "Call {at}");
            assert!(
                line.starts_with(
                    "agentspace: AWS could not be read: An error occurred (AccessDenied)"
                ) && line.ends_with(", role <arn>. Nothing was changed."),
                "{line}"
            );
            assert_eq!(bench.state(), before, "Call {at}");
        } else {
            let done = ran.lines.iter().filter(|l| l.starts_with("Done:")).count();
            let count = ran.listed().len();
            assert!(
                line.starts_with(&format!(
                    "agentspace: Change {} of {count} failed: An error occurred",
                    done + 1
                )) && line.ends_with(&format!(
                    ", role <arn>. {done} were made; run {again} the rest."
                )),
                "{line}"
            );
            // The refused call's own change is not made, and the calls before it are.
            let made = bench.cloud.calls.borrow();
            assert_eq!(made[at].operation, all[at].operation);
        }
        // No profile is there while a role is not whole, neither made nor deleted.
        for call in bench.cloud.changes() {
            assert_eq!(call.profiles, 0, "Call {at}, {}", call.operation);
        }
        bench.cloud.refuse.borrow_mut().take();
        // One second later: the copies of two runs do not meet.
        bench.remove_copies();
        bench.go(flags, true, Some("yes"), None).done();
        end(&bench);
    }
}

#[test]
fn a_refusal_at_any_call_of_making_is_told_and_a_second_run_finishes() {
    refuse_each("aws-roles-refuse-make", Bench::new, &[], Bench::is_whole);
}

/// The same with every change a role that is there can need.
#[test]
fn a_refusal_at_any_call_of_mending_is_told_and_a_second_run_finishes() {
    refuse_each("aws-roles-refuse-mend", spoiled, &[], Bench::is_whole);
}

fn spoiled(name: &str) -> Bench {
    let bench = Bench::new(name);
    let held = HeldRole {
        path: "/".to_string(),
        seconds: 7200,
        trust: json!({}),
        inline: BTreeMap::from([
            ("a".to_string(), json!({})),
            (RUN.to_string(), json!({})),
            (STACKS.to_string(), json!({})),
        ]),
        attached: vec![
            ("b".to_string(), "arn:b".to_string()),
            ("c".to_string(), "arn:c".to_string()),
        ],
    };
    for role in ROLES {
        bench
            .cloud
            .roles
            .borrow_mut()
            .insert(role.to_string(), held.clone());
    }
    bench
}

#[test]
fn a_refusal_at_any_call_of_removing_is_told_and_a_second_run_finishes() {
    fn start(name: &str) -> Bench {
        let bench = spoiled(name);
        bench.write(&format!("[default]\n\n{PROFILES}"));
        bench
    }
    refuse_each("aws-roles-refuse-remove", start, &["-Remove"], |bench| {
        assert!(bench.cloud.roles.borrow().is_empty());
        assert_eq!(bench.text(), "[default]\n");
    });
}

#[test]
fn a_refusal_at_any_call_of_a_check_is_told_with_its_words_masked() {
    let count = {
        let bench = Bench::whole("aws-roles-refuse-check");
        bench.check().done();
        bench.cloud.calls.borrow().len()
    };
    assert_eq!(count, 9);
    for at in 0..count {
        let bench = Bench::whole("aws-roles-refuse-check");
        let before = bench.state();
        bench.refuse(at, AwsError::Failed(REFUSED.to_string()));
        // The user's name is not known before the first answer.
        let masked = if at == 0 {
            MASKED.replace("<user>", "someone")
        } else {
            MASKED.to_string()
        };
        assert_eq!(
            bench.check().lines,
            [format!(
                "agentspace: AWS could not be read: {masked}. Nothing was changed."
            )]
        );
        assert_eq!(bench.state(), before);
        assert!(bench.cloud.changes().is_empty());
    }
}

/// A role that cannot be read is never taken for one that is not there.
#[test]
fn an_answer_that_is_not_whole_is_a_failed_read() {
    let role = json!({"Path": "/", "MaxSessionDuration": 3600, "AssumeRolePolicyDocument": {}});
    let without = |member: &str| {
        let mut role = role.clone();
        role.as_object_mut().unwrap().remove(member);
        json!({ "Role": role })
    };
    let cut = |operation: &str| format!("iam {operation} gave a part of its list");
    let no = |call: &str, member: &str| format!("Unexpected answer from {call}: no {member}");
    let (inline, attached) = ("list-role-policies", "list-attached-role-policies");
    let caller = "get-caller-identity";
    let cases = [
        (
            caller,
            json!({"Account": ACCOUNT}),
            no("sts get-caller-identity", "Arn"),
        ),
        (
            caller,
            Value::Null,
            no("sts get-caller-identity", "Account"),
        ),
        ("get-role", json!({}), no("iam get-role", "Role.Path")),
        ("get-role", without("Path"), no("iam get-role", "Role.Path")),
        (
            "get-role",
            without("MaxSessionDuration"),
            no("iam get-role", "Role.MaxSessionDuration"),
        ),
        (
            "get-role",
            without("AssumeRolePolicyDocument"),
            no("iam get-role", "Role.AssumeRolePolicyDocument"),
        ),
        (
            inline,
            json!({}),
            no("iam list-role-policies", "PolicyNames"),
        ),
        (
            inline,
            json!({"PolicyNames": [1]}),
            no("iam list-role-policies", "PolicyNames[]"),
        ),
        (
            inline,
            json!({"PolicyNames": [], "IsTruncated": true}),
            cut(inline),
        ),
        (
            "get-role-policy",
            json!({}),
            no("iam get-role-policy", "PolicyDocument"),
        ),
        (
            attached,
            json!({}),
            no("iam list-attached-role-policies", "AttachedPolicies"),
        ),
        (
            attached,
            json!({"AttachedPolicies": [{"PolicyName": "a"}]}),
            no(
                "iam list-attached-role-policies",
                "AttachedPolicies[].PolicyArn",
            ),
        ),
        (
            attached,
            json!({"AttachedPolicies": [], "IsTruncated": true}),
            cut(attached),
        ),
    ];
    for (operation, answer, why) in cases {
        let bench = Bench::whole("aws-roles-not-whole");
        bench
            .cloud
            .instead
            .borrow_mut()
            .insert(operation.to_string(), answer);
        let said = format!("agentspace: AWS could not be read: {why}. Nothing was changed.");
        assert_eq!(bench.check().lines, [said.as_str()]);
        assert_eq!(bench.make("yes").lines, [said.as_str()]);
        // Removing asks neither who signed in nor what the policy says.
        if !matches!(operation, "get-caller-identity" | "get-role-policy") {
            assert_eq!(bench.remove("yes").lines, [said]);
        }
        assert!(bench.cloud.changes().is_empty());
    }
}

#[test]
fn a_lost_sign_in_is_the_operators_own_message_at_any_call() {
    for at in 0..7 {
        let bench = Bench::new("aws-roles-sign-in");
        bench.refuse(at, AwsError::SignIn);
        assert_eq!(bench.make("yes").failed(), SIGN_IN_MESSAGE);
        assert_eq!(bench.cloud.calls.borrow().len(), at + 1);
        assert!(bench.folder().is_empty());
    }
}

#[test]
fn an_aws_cli_that_cannot_be_run_says_so_once() {
    let why = "agentspace: AGENTSPACE_AWS_CMD names x, which cannot be run.";
    let bench = Bench::new("aws-roles-no-cli");
    bench.refuse(0, AwsError::CannotRun(why.to_string()));
    assert_eq!(bench.check().lines, [why]);
    let bench = Bench::new("aws-roles-no-cli-late");
    bench.refuse(3, AwsError::CannotRun(why.to_string()));
    assert_eq!(
        bench.make("yes").failed(),
        "agentspace: Change 1 of 6 failed: AGENTSPACE_AWS_CMD names x, which cannot be run. 0 were made; run aws-roles again to make the rest."
    );
}

#[test]
fn a_reason_is_masked_whole_words_at_a_time() {
    let user = User {
        account: ACCOUNT.to_string(),
        name: "teams/Red.X".to_string(),
    };
    let mask = Mask {
        names: user.names(),
    };
    for (text, masked) in [
        (
            "Red.X is not red.x2, xRed.X or Red.X_y.",
            "<user> is not red.x2, xRed.X or Red.X_y",
        ),
        ("'red.x' (teams/red.x): no...  ", "'<user>' (<user>): no"),
        (
            "id 1234567890123, 000000000000x, 12345678901",
            "id <account>, <account>x, 12345678901",
        ),
        (
            "\"arn:aws:iam::1:user/a,b\", arn:x: (arn:y)",
            "\"<arn>\", <arn>: (<arn>)",
        ),
        ("a\u{1}b\r\n\tc\u{7f}", "a b   c"),
        ("", ""),
        ("É Red.X é", "É <user> é"),
    ] {
        assert_eq!(mask.reason(text), masked, "{text:?}");
    }
    // A name that is a word of the marks themselves changes none of them.
    let mask = Mask {
        names: vec!["arn".to_string(), "user".to_string()],
    };
    assert_eq!(
        mask.reason("arn:x user 000000000000"),
        "<arn> <user> <account>"
    );
    assert_eq!(Mask::default().reason("a b"), "a b");
}

// ----------------------------------------------------------------------------------- The settings

#[test]
fn the_settings_are_where_aws_config_file_says_and_a_name_that_is_no_full_path_is_refused() {
    let bench = Bench::new("aws-roles-config-file");
    let named = bench.home.path().join("other").join("settings");
    bench.set("AWS_CONFIG_FILE", named.to_str().unwrap());
    bench.make("yes").done();
    assert!(named.is_file() && !bench.settings().exists());
    for value in ["", "~/.aws/config", "%USERPROFILE%\\x", "/a/$HOME"] {
        bench.set("AWS_CONFIG_FILE", value);
        let calls = bench.cloud.calls.borrow().len();
        for ran in [bench.make("yes"), bench.check(), bench.remove("yes")] {
            assert_eq!(
                ran.lines,
                [
                    "agentspace: AWS_CONFIG_FILE does not name a file by its full path, so the AWS settings file was not found. Nothing was changed."
                ]
            );
        }
        assert_eq!(bench.cloud.calls.borrow().len(), calls);
    }
}

#[test]
fn settings_that_cannot_be_changed_are_refused_before_any_call() {
    let header = "[profile agentspace-stacks]\n";
    for (text, why) in [
        (
            format!("{header}{header}"),
            "it holds the profile agentspace-stacks twice",
        ),
        (
            format!("{header}role_arn = a\nrole_arn = b\n"),
            "its profile agentspace-stacks gives role_arn twice",
        ),
        ("\0".to_string(), "it holds a NUL byte"),
    ] {
        let bench = Bench::new("aws-roles-refused-file");
        bench.write(&text);
        let before = bench.state();
        for ran in [bench.make("yes"), bench.check(), bench.remove("yes")] {
            assert_eq!(
                ran.lines,
                [format!(
                    "agentspace: The AWS settings file cannot be changed: {why}. Nothing was changed."
                )]
            );
        }
        assert_eq!(bench.state(), before);
        assert!(bench.cloud.calls.borrow().is_empty());
    }
    let bench = Bench::new("aws-roles-folder");
    std::fs::create_dir_all(bench.settings()).unwrap();
    assert_eq!(
        bench.check().lines,
        [
            "agentspace: The AWS settings file cannot be changed: a folder stands at its path. Nothing was changed."
        ]
    );
}

#[test]
fn settings_that_changed_since_they_were_read_are_left() {
    for (before, meanwhile) in [(Some("[default]\n"), "[default]\n# More\n"), (None, "")] {
        let bench = Bench::whole("aws-roles-raced");
        match before {
            Some(text) => bench.write(text),
            None => std::fs::remove_file(bench.settings()).unwrap(),
        }
        let act = Box::new(|| bench.write(meanwhile));
        let ran = bench.go(&[], true, Some("yes"), Some(act));
        assert_eq!(
            ran.failed(),
            "agentspace: Change 1 of 2 failed: the file changed while this ran. 0 were made; run aws-roles again to make the rest."
        );
        assert_eq!(bench.text(), meanwhile);
        assert_eq!(bench.folder(), ["config"]);
    }
}

#[test]
fn a_copy_never_goes_over_a_file_that_is_there() {
    let bench = Bench::new("aws-roles-copy");
    bench.write("[default]\n");
    let copy = bench.settings().with_file_name(COPY);
    std::fs::write(&copy, "theirs").unwrap();
    let ran = bench.make("yes");
    assert!(
        ran.failed()
            .starts_with("agentspace: Change 5 of 6 failed: a copy of the settings was not made: ")
            && ran
                .failed()
                .ends_with(". 4 were made; run aws-roles again to make the rest."),
        "{}",
        ran.failed()
    );
    assert!(!ran.failed().contains("os error"), "{}", ran.failed());
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "theirs");
    assert_eq!(bench.text(), "[default]\n");
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_stays_and_the_file_it_names_is_changed() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let bench = Bench::new("aws-roles-link");
    let folder = bench.settings().parent().unwrap().to_path_buf();
    let kept = bench.home.path().join("home").join("kept");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join("mine"), "[default]\n").unwrap();
    std::fs::set_permissions(kept.join("mine"), std::fs::Permissions::from_mode(0o600)).unwrap();
    // Two links, the second relative to its own folder.
    symlink("mine", kept.join("second")).unwrap();
    symlink("../kept/second", bench.settings()).unwrap();
    bench.make("yes").done();
    assert_eq!(bench.folder(), ["config"]);
    for link in [bench.settings().to_path_buf(), kept.join("second")] {
        assert!(std::fs::symlink_metadata(link).unwrap().is_symlink());
    }
    let copy = kept.join(COPY.replace("config", "mine"));
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[default]\n");
    assert_eq!(
        std::fs::read_to_string(kept.join("mine")).unwrap(),
        format!("[default]\n\n{PROFILES}")
    );
    // Neither is open to more people than the file was.
    for file in [copy, kept.join("mine")] {
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{file:?}");
    }

    // A link to a file that is not there yet makes that file.
    let bench = Bench::new("aws-roles-link-to-none");
    std::fs::create_dir_all(bench.settings().parent().unwrap()).unwrap();
    symlink("../later/settings", bench.settings()).unwrap();
    bench.make("yes").done();
    assert_eq!(bench.text(), PROFILES);
    assert!(
        std::fs::symlink_metadata(bench.settings())
            .unwrap()
            .is_symlink()
    );
}

#[cfg(unix)]
#[test]
fn links_that_go_round_are_refused() {
    let bench = Bench::new("aws-roles-circle");
    std::fs::create_dir_all(bench.settings().parent().unwrap()).unwrap();
    std::os::unix::fs::symlink("config", bench.settings()).unwrap();
    assert!(
        bench.check().failed().starts_with(
            "agentspace: The AWS settings file cannot be changed: it cannot be read: "
        )
    );
}

// --------------------------------------------------------------------------------------- Removing

#[test]
fn removing_takes_the_profiles_out_first_and_then_the_roles() {
    let bench = Bench::whole("aws-roles-remove");
    {
        let mut roles = bench.cloud.roles.borrow_mut();
        let held = roles.get_mut(STACKS).unwrap();
        held.inline.insert("more".to_string(), json!({}));
        held.attached.push(("b".to_string(), "arn:b".to_string()));
    }
    let before = bench.text();
    let path = bench.settings().display().to_string();
    assert_eq!(
        bench.remove("yes").done(),
        [
            "These changes will be made:".to_string(),
            format!("1. Take the profiles agentspace-run-command and agentspace-stacks out of {path}."),
            "2. Delete the role agentspace-run-command and its rights.".to_string(),
            "3. Delete the role agentspace-stacks and its rights.".to_string(),
            QUESTION.to_string(),
            "Done: 1 of 3.".to_string(),
            "Done: 2 of 3.".to_string(),
            "Done: 3 of 3.".to_string(),
            "The two profiles and the two AWS roles are gone. agentspace calls AWS as your own sign-in.".to_string(),
        ]
    );
    let (roles, files) = bench.state();
    assert!(roles.is_empty());
    assert_eq!(
        files,
        [
            (
                "config".to_string(),
                b"[default]\nregion = us-east-1\n".to_vec()
            ),
            (COPY.to_string(), before.into_bytes()),
        ]
    );
    let changes = bench.cloud.changes();
    assert!(changes.iter().all(|c| c.profiles == 0));
    assert_eq!(changes.last().unwrap().operation, "delete-role");
    // It asks who signed in, and then who holds what.
    assert_eq!(
        bench.cloud.calls.borrow()[0].operation,
        "get-caller-identity"
    );
    // Again, with nothing there.
    let calls = bench.cloud.changes().len();
    let ran = bench.remove("no");
    assert_eq!(
        ran.done(),
        ["Neither AWS role is there, and neither profile."]
    );
    assert_eq!(bench.cloud.changes().len(), calls);
}

#[test]
fn removing_a_half_takes_what_is_there() {
    let bench = Bench::whole("aws-roles-remove-half");
    bench.cloud.roles.borrow_mut().remove(RUN);
    let text = bench.text();
    bench.write(&text[text.find("[profile agentspace-stacks]").unwrap()..]);
    let ran = bench.remove("yes");
    let path = bench.settings().display().to_string();
    assert_eq!(
        ran.listed(),
        [
            format!("1. Take the profile agentspace-stacks out of {path}."),
            "2. Delete the role agentspace-stacks and its rights.".to_string(),
        ]
    );
    ran.done();
    assert_eq!(bench.text(), "");
    assert!(bench.cloud.roles.borrow().is_empty());
}

/// The roles would not be found in this account, and be told as gone while they stand in the other.
#[test]
fn removing_is_refused_when_a_profile_is_for_another_accounts_role() {
    for role in [RUN, STACKS] {
        let bench = Bench::whole("aws-roles-remove-elsewhere");
        let ours = format!("arn:aws:iam::{ACCOUNT}:role/{role}");
        let text = bench.text();
        assert!(text.contains(&ours));
        bench.write(&text.replace(&ours, &format!("arn:aws:iam::111122223333:role/{role}")));
        let before = bench.state();
        let ran = bench.remove("yes");
        assert_eq!(
            ran.failed(),
            format!(
                "agentspace: The profile {role} is for a role of another AWS account than the one signed in to. Nothing was changed. Sign in to that account, or run aws-roles first, which corrects the profile."
            )
        );
        assert!(!ran.asked());
        assert_eq!(bench.state(), before);
        // One that names no role at all is no reason to keep it.
        bench.write(&text.replace(&ours, "nothing"));
        bench.remove("yes").done();
        assert!(bench.cloud.roles.borrow().is_empty());
    }
}
