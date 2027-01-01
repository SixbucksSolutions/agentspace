//! The command line (lease-api.md, Command lines): tokens, flag values, help, usage errors and which
//! one is reported.

use std::ffi::{OsStr, OsString};

use crate::help;
use crate::osx::{from_units, units};
use crate::quote::quote_os;
use crate::{ErrorCode, LeaseError, ParsedCommand, Sub};

/// What a command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    /// Help text to print on stdout, exit 0, and the subcommand when help was asked for at the
    /// subcommand's level, which a failed write of it names (lease-api.md, Output).
    Help(&'static str, Option<Sub>),
    /// A line with no usage error.
    Command(ParsedCommand),
    /// The usage error to report.
    Error(LeaseError),
}

/// Where the reading has got to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Top,
    Lease,
    Project,
    Copy,
    Guide(Page),
    Sub(Sub),
}

// Installed pages are compiled in. Neither local nor forwarded requests supply file paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Summary,
    Windows,
    Codex,
}

impl Page {
    fn text(self) -> &'static str {
        match self {
            Self::Summary => include_str!("../../../docs/using-agentspace.md"),
            Self::Windows => include_str!("../../../docs/on-a-windows-host.md"),
            Self::Codex => include_str!("../../../docs/codex-on-a-host.md"),
        }
    }
}

const GUIDE_USAGE: &str = "Usage: agentspace guide [windows|codex]";

const MINUS: u32 = b'-' as u32;
const EQUALS: u32 = b'=' as u32;

/// An argument, kept as the units the operating system gave.
struct Arg<'a> {
    os: &'a OsString,
    units: Vec<u32>,
}

impl<'a> Arg<'a> {
    fn new(os: &'a OsString) -> Arg<'a> {
        Arg {
            os,
            units: units(os),
        }
    }

    fn starts_with_dash(&self) -> bool {
        self.units.first() == Some(&MINUS)
    }

    fn starts_with_double_dash(&self) -> bool {
        self.units.starts_with(&[MINUS, MINUS])
    }

    fn eq_ignore_case(&self, text: &str) -> bool {
        self.units.len() == text.len()
            && self.units.iter().zip(text.bytes()).all(|(&u, b)| {
                u8::try_from(u).is_ok_and(|u| u.is_ascii() && u.eq_ignore_ascii_case(&b))
            })
    }

    /// `-h` or `--help`, in any case, and nothing else.
    fn is_help(&self) -> bool {
        self.eq_ignore_case("-h") || self.eq_ignore_case("--help")
    }
}

/// The flags each subcommand has, by lowercase name.
fn flags_of(sub: Sub) -> &'static [&'static str] {
    match sub {
        Sub::Create => &[
            "project", "host", "platform", "profile", "plan", "board", "epic", "turn", "size", GPU,
            CLASS, MEMORY, DISK, NVME, OLD_NVME, FOR, LABEL, "ttl", SWITCH, WAIT, YES, FORCE,
            QUIET,
        ],
        Sub::Get => &[WAIT],
        Sub::Release => &[YES, RETAIN, SILENT_HOUR],
        Sub::Resize => &["size", MEMORY, GPU, NVME, OLD_NVME, WAIT, YES],
        Sub::Renew => &["ttl"],
        Sub::List => &["project", "state", "all"],
        Sub::Touch => &[],
        Sub::ProjectCreate => &["platform", "repository"],
        Sub::ProjectLimits => &[
            "most-hosts",
            "largest-size",
            "gpus",
            "most-disk-gib",
            "most-copies",
            "confirm",
        ],
        Sub::ProjectDisks => &["end-with-lease", "confirm"],
        Sub::ProjectShow => &[],

        Sub::CopyMake => &["project", "host"],
        Sub::CopyList => &["project"],
        Sub::CopyDelete => &["project", YES],
    }
}

/// `create`'s switch `--resident`, a flag that takes no value (lease-api.md, Command lines; D138
/// R1, D139 E2; architect, 2026-12-05, for v1.2-T04, pin P1). It is kept among the flags with an
/// empty value.
pub const SWITCH: &str = "resident";

/// `create`'s flag `--gpu`, from v1.15 (lease-api.md, Command lines; D206 G1): an ordinary flag with a
/// value.
const GPU: &str = "gpu";

/// `create`'s flag `--class`, from v1.15 (lease-api.md, Command lines; D206 G4c): an ordinary flag with
/// a value.
const CLASS: &str = "class";

/// `create`'s flag `--memory`, from v1.16 (lease-api.md, Command lines; D217 M2, M5): an ordinary flag
/// with a value, which goes with every other flag of `create` but `--class`.
const MEMORY: &str = "memory";

/// `create`'s flag `--disk`, from v1.16 (lease-api.md, Command lines; D217 K1): a flag with a value, given
/// up to [`MOST_DISKS`] times, which goes with every other flag of `create`, so it is in none of
/// [`PAIRS`].
const DISK: &str = "disk";

/// Names chosen by the project and the alternative used only by the keeper (D266 P3).
pub(crate) const RETAIN: &str = "retain-data-dir";
pub(crate) const SILENT_HOUR: &str = "silent-hour";

/// Both switches ask for the same disk. Its reserved name is independent of the CLI (D264).
const NVME: &str = "ephemeral-local-nvme";
const OLD_NVME: &str = "fast-scratch";

/// The old spelling also raises a warning for this release (D265 H27).
pub(crate) fn requests_nvme(cmd: &ParsedCommand) -> bool {
    let has = |name: &str| cmd.flags.iter().any(|(n, _)| n == name);
    let old = has(OLD_NVME);
    if old && !has(QUIET) {
        crate::run::warn(
            "--fast-scratch is now called --ephemeral-local-nvme. The old word works for this release alone."
                .to_owned(),
        );
    }
    old || has(NVME)
}

/// The most disks one lease asks for (D217 K1, D219 N3).
const MOST_DISKS: usize = 4;

/// `create`'s flag `--for`, from v1.20 (lease-api.md, Command lines; D248): an ordinary flag with a value,
/// which goes with every other flag of `create`, so it is in none of [`PAIRS`].
const FOR: &str = "for";

/// `create`'s flag `--label`, from v1.15 (lease-api.md, Command lines; D210 Y9): an ordinary flag with a
/// value, which goes with every other flag of `create`, so it is in none of [`PAIRS`].
const LABEL: &str = "label";

/// The switch `--wait` of `create` and `get`, from v1.05 (lease-api.md, Command lines; D153 F2,
/// D156 T5): a flag that takes no value, kept among the flags with an empty value, as `--resident`
/// is.
pub const WAIT: &str = "wait";

/// `create`'s switches `--yes` and `--force`, from v1.20 (lease-api.md, Command lines; D249 W5, W8): each
/// takes the request as `create` reads it. Both MAY be on one line, and they go with every other flag.
pub const YES: &str = "yes";
pub const FORCE: &str = "force";

/// `create`'s switch `--quiet`, from v1.20 (lease-api.md, Command lines; D249 W9): it leaves out the line that
/// says how the request was read, and is no yes.
pub const QUIET: &str = "quiet";

/// The short form of each of `create`'s switches that has one, which is the same switch as its long form.
const SHORT: [(&str, &str); 3] = [("-y", YES), ("-f", FORCE), ("-q", QUIET)];

/// Whether a flag of a subcommand is a switch, which takes no value.
fn is_switch(name: &str) -> bool {
    [
        SWITCH,
        WAIT,
        YES,
        FORCE,
        QUIET,
        NVME,
        OLD_NVME,
        "all",
        SILENT_HOUR,
    ]
    .contains(&name)
}

/// The `field` of an error about the flag `name`: the name itself, and none for `--yes`, `--force` and
/// `--quiet`, which contract v3's error schema has no value for (lease-api.md, Exit codes and errors).
fn field_of(name: &str) -> Option<&str> {
    Some(name).filter(|name| ![YES, FORCE, QUIET].contains(name))
}

/// A flag of the subcommand, as it stands in one argument.
struct FlagArg {
    name: &'static str,
    /// The units after the first `=`, when the argument has one.
    equals_value: Option<Vec<u32>>,
}

/// Reads an argument as a flag of the subcommand: `--` and the flag's name in ASCII letters and hyphens, in any
/// case, then optionally `=` and a value, or for `create` one of [`SHORT`]'s, in any case, alone. Anything
/// else is not a flag of it.
fn as_flag(arg: &Arg<'_>, sub: Sub) -> Option<FlagArg> {
    let short = SHORT.iter().find(|(short, _)| arg.eq_ignore_case(short));
    if let Some((_, name)) = short.filter(|_| sub == Sub::Create) {
        return Some(FlagArg {
            name,
            equals_value: None,
        });
    }
    if !arg.starts_with_double_dash() {
        return None;
    }
    let rest = &arg.units[2..];
    let eq = rest.iter().position(|&u| u == EQUALS);
    let lower: String = rest[..eq.unwrap_or(rest.len())]
        .iter()
        .map(|&u| char::from_u32(u).filter(|c| c.is_ascii_alphabetic() || *c == '-'))
        .map(|letter| letter.map(|c| c.to_ascii_lowercase()))
        .collect::<Option<_>>()?;
    let name = flags_of(sub).iter().find(|&&f| f == lower)?;
    Some(FlagArg {
        name,
        equals_value: eq.map(|i| rest[i + 1..].to_vec()),
    })
}

pub(crate) fn usage(message: String, field: Option<&str>) -> LeaseError {
    LeaseError {
        code: ErrorCode::Usage,
        message,
        field: field.map(str::to_owned),
        lease_id: None,
        state: None,
    }
}

fn unknown_option(arg: &Arg<'_>, level: Level) -> LeaseError {
    let value = quote_os(arg.os);
    usage(
        match level {
            Level::Top => {
                format!("Unknown option {value}. Run 'agentspace --help' for its options.")
            }
            Level::Lease => {
                format!("Unknown option {value}. Run 'agentspace lease --help' for its options.")
            }
            Level::Copy => {
                format!("Unknown option {value}. Run 'agentspace copy --help' for its options.")
            }
            Level::Project => {
                format!("Unknown option {value}. Run 'agentspace project --help' for its options.")
            }
            Level::Guide(_) => GUIDE_USAGE.to_owned(),
            Level::Sub(sub) => format!(
                "Unknown option {value} for {line}. Run '{line} --help'.",
                line = sub.line()
            ),
        },
        None,
    )
}

fn unexpected_argument(arg: &Arg<'_>, sub: Sub) -> LeaseError {
    usage(
        format!(
            "Unexpected argument {} for {line}. Run '{line} --help'.",
            quote_os(arg.os),
            line = sub.line()
        ),
        None,
    )
}

/// Pairs of flags that cannot be given together, each named in its message's order: the
/// board-side flag, or `--plan`, first (lease-api.md, Command lines, "Which of create's pairs and
/// partners is reported", rules 1 and 7; D75, D86), `--resident` first of its own six (D138
/// R1, D139 E2; architect, 2026-12-05, for v1.2-T04, pins P2 and P3), then `--class` first of its own
/// (D206 G4c; `--memory` among them, D217 M5), and otherwise `--gpu` first of its own (D206 G1).
/// The two names of the NVMe switch conflict on both `create` and `resize` (D265 H27).
const PAIRS: [(&str, &str); 21] = [
    (RETAIN, SILENT_HOUR),
    (NVME, OLD_NVME),
    ("plan", "size"),
    ("board", "plan"),
    ("board", "size"),
    ("epic", "plan"),
    ("epic", "size"),
    (SWITCH, "plan"),
    (SWITCH, "board"),
    (SWITCH, "epic"),
    (SWITCH, "size"),
    (SWITCH, GPU),
    (SWITCH, CLASS),
    (GPU, "plan"),
    (GPU, "board"),
    (GPU, "epic"),
    (CLASS, GPU),
    (CLASS, "plan"),
    (CLASS, "board"),
    (CLASS, "epic"),
    (CLASS, MEMORY),
];

/// The sizes a resident lease takes, normalized (D139 E2, amending D138 R1; pin P3).
const RESIDENT_SIZES: [&str; 2] = ["xs", "m"];

/// Whether a `--size` value, as given, normalizes to a size a resident lease takes. A value that is
/// not a size at all, or not Unicode, does not (pin P3: "an unknown size included").
fn resident_takes(size: &OsString) -> bool {
    size.to_str()
        .and_then(|s| agentspace_values::size(s).ok())
        .is_some_and(|s| RESIDENT_SIZES.contains(&s.as_str()))
}

/// A pair of flags that cannot be given together, as a flag just read ends it: its two names, in
/// its message's order, and for `--resident` with `--size` the size as given, which its message
/// quotes.
struct Pair {
    names: (&'static str, &'static str),
    size: Option<OsString>,
}

/// The pair that a flag just read, with `value`, ends, when it ends one: of the pairs whose other
/// flag already stands on the line, the one whose earlier flag stands first (rule 3). `earlier`
/// holds the flags read so far, in line order. `--resident` with `--size` is a pair only when the
/// size is not one a resident lease takes (pin P3).
fn pair_ended_by(name: &str, value: &OsString, earlier: &[(String, OsString)]) -> Option<Pair> {
    PAIRS
        .iter()
        .filter_map(|&(a, b)| {
            let other = if name == a {
                b
            } else if name == b {
                a
            } else {
                return None;
            };
            let at = earlier.iter().position(|(n, _)| n == other)?;
            let size = match (a, b) {
                (SWITCH, "size") => {
                    let size = if name == "size" {
                        value
                    } else {
                        &earlier[at].1
                    };
                    if resident_takes(size) {
                        return None;
                    }
                    Some(size.clone())
                }
                _ => None,
            };
            Some((
                at,
                Pair {
                    names: (a, b),
                    size,
                },
            ))
        })
        .min_by_key(|(at, _)| *at)
        .map(|(_, pair)| pair)
}

/// A pair's usage error, with the `field` it carries before the whole line is read: `plan` for
/// `--plan` with `--size`, `resident` for each pair of `--resident`'s (pins P2 and P3), `class` for each
/// other pair of `--class`'s (D206 G4c), `gpu` for each other pair of `--gpu`'s (D206 G1), and otherwise
/// the pair's board-side flag or the new NVMe switch. A pair whose first name is `--epic` names
/// `board` instead once `--board` is found anywhere on the line (rule 5), which [`parse`] settles
/// at the end. `--gpu` or `--class` with
/// `--epic` names `gpu` or `class` whatever else is on the line.
fn pair_error(pair: &Pair) -> LeaseError {
    let (a, b) = pair.names;
    let message = match (a, b) {
        (RETAIN, SILENT_HOUR) => {
            format!(
                "Options --{a} and --{b} cannot be given together. Only a project can choose which disks to keep."
            )
        }
        (NVME, OLD_NVME) => {
            format!("Options --{a} and --{b} cannot be given together. Give --{a} alone.")
        }
        (SWITCH, "size") => format!(
            "Option --resident takes size xs or m, not {}. Run 'agentspace lease create --help'.",
            quote_os(&pair.size.clone().unwrap_or_default())
        ),
        (SWITCH, GPU) => "Options --resident and --gpu cannot be given together; a resident lease \
                          has no GPU. Run 'agentspace lease create --help'."
            .to_owned(),
        (SWITCH, CLASS) => {
            "Options --resident and --class cannot be given together; a resident lease has no \
             class. Run 'agentspace lease create --help'."
                .to_owned()
        }
        (SWITCH, _) => format!(
            "Options --resident and --{b} cannot be given together; a resident lease has no plan. \
             Run 'agentspace lease create --help'."
        ),
        (GPU, "plan") => "Options --gpu and --plan cannot be given together; a plan asks for no \
                          GPU. Run 'agentspace lease create --help'."
            .to_owned(),
        (GPU, _) => format!(
            "Options --gpu and --{b} cannot be given together; the epic's plan asks for no GPU. \
             Run 'agentspace lease create --help'."
        ),
        (CLASS, GPU) => "Options --class and --gpu cannot be given together; a GPU lease has no \
                         class. Run 'agentspace lease create --help'."
            .to_owned(),
        (CLASS, "plan") => "Options --class and --plan cannot be given together; a plan asks for \
                            no class. Run 'agentspace lease create --help'."
            .to_owned(),
        (CLASS, MEMORY) => "Options --class and --memory cannot be given together; each asks for \
                            the lease's memory. Run 'agentspace lease create --help'."
            .to_owned(),
        (CLASS, _) => format!(
            "Options --class and --{b} cannot be given together; the epic's plan asks for no \
             class. Run 'agentspace lease create --help'."
        ),
        ("plan", _) => "Options --plan and --size cannot be given together; the plan picks the \
                        size. Run 'agentspace lease create --help'."
            .to_owned(),
        (_, "plan") => format!(
            "Options --{a} and --plan cannot be given together; the epic carries the plan. Run \
             'agentspace lease create --help'."
        ),
        _ => format!(
            "Options --{a} and --size cannot be given together; the epic's plan picks the size. \
             Run 'agentspace lease create --help'."
        ),
    };
    usage(message, Some(a))
}

/// `create`'s missing partners, in rule 6's order, once the line has no other usage error:
/// `--board` without `--epic`, `--epic` without `--board`, and `--turn` without `--plan` or
/// `--epic` (lease-api.md, Command lines; Messages).
fn missing_partner(flags: &[(String, OsString)]) -> Option<LeaseError> {
    let has = |name: &str| flags.iter().any(|(n, _)| n == name);
    if has("board") && !has("epic") {
        return Some(usage(
            "Option --board needs --epic, the epic's ticket number. Run 'agentspace lease create \
             --help'."
                .to_owned(),
            Some("epic"),
        ));
    }
    if has("epic") && !has("board") {
        return Some(usage(
            "Option --epic needs --board, the board's ID. Run 'agentspace lease create --help'."
                .to_owned(),
            Some("board"),
        ));
    }
    if has("turn") && !has("plan") && !has("epic") {
        return Some(usage(
            "Option --turn needs a plan, from --plan or --epic. Run 'agentspace lease create \
             --help'."
                .to_owned(),
            Some("turn"),
        ));
    }
    None
}

fn lease_sub_from(arg: &Arg<'_>) -> Option<Sub> {
    [
        Sub::Create,
        Sub::Get,
        Sub::Renew,
        Sub::Release,
        Sub::Resize,
        Sub::List,
        Sub::Touch,
    ]
    .into_iter()
    .find(|s| arg.eq_ignore_case(s.name()))
}

/// Whether a subcommand takes one positional argument: a lease ID or a project name.
fn takes_id(sub: Sub) -> bool {
    matches!(
        sub,
        Sub::Get
            | Sub::Renew
            | Sub::Release
            | Sub::Resize
            | Sub::Touch
            | Sub::ProjectCreate
            | Sub::ProjectLimits
            | Sub::ProjectDisks
            | Sub::ProjectShow
            | Sub::CopyMake
            | Sub::CopyDelete
    )
}

/// How many times a flag MAY be given: `list --state`, and from v1.13 `project create --platform`, any
/// number of times, as can `release --retain-data-dir` (D266 P3). From v1.16 `create --disk` up to [`MOST_DISKS`]; and every other once.
fn most_times(sub: Sub, name: &str) -> usize {
    match (sub, name) {
        (Sub::List, "state") | (Sub::ProjectCreate, "platform") | (Sub::Release, RETAIN) => {
            usize::MAX
        }
        (Sub::Create, DISK) => MOST_DISKS,
        _ => 1,
    }
}

/// Reads the command line, which is the arguments after the program's name.
pub fn parse(args: &[OsString], missing_host: impl FnOnce(&OsStr) -> String) -> Parsed {
    let (asked_by, args) = match crate::caller::split(args) {
        Ok(parts) => parts,
        Err(error) => return Parsed::Error(error),
    };
    if let [word, rest @ ..] = args
        && word.eq_ignore_ascii_case("ssh")
    {
        if rest.first().is_some_and(|arg| Arg::new(arg).is_help()) {
            return Parsed::Help(help::SSH, None);
        }
        return Parsed::Error(usage(
            "The ssh command runs on a host. On the laptop use ssh <the lease's alias>.".to_owned(),
            None,
        ));
    }
    let args: Vec<Arg<'_>> = args.iter().map(Arg::new).collect();

    let mut level = Level::Top;
    let mut help_level: Option<Level> = None;
    let mut unknown_word: Option<LeaseError> = None;
    let mut first_error: Option<LeaseError> = None;
    let mut flags: Vec<(String, OsString)> = Vec::new();
    let mut id: Option<OsString> = None;
    // Whether `--board` stands anywhere on `create`'s line, with a value or not, and whether the
    // error kept is a pair whose first name is `--epic`, whose `field` that decides (rule 5).
    let mut board_on_line = false;
    let mut first_is_epic_pair = false;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        i += 1;

        if arg.is_help() {
            // The first request for help fixes the level that is printed.
            help_level.get_or_insert(level);
            continue;
        }

        if arg.starts_with_dash() {
            let flag = match level {
                Level::Sub(sub) => as_flag(arg, sub).map(|f| (sub, f)),
                _ => None,
            };
            let Some((sub, flag)) = flag else {
                first_error.get_or_insert_with(|| unknown_option(arg, level));
                continue;
            };
            if asked_by.is_some() && matches!(flag.name, "board" | "epic" | SILENT_HOUR) {
                return Parsed::Error(crate::caller::denied());
            }
            if flag.name == "board" {
                board_on_line = true;
            }

            let line = sub.line();
            // The flag's value: after an equals sign always, else the next argument unless it
            // starts with `--` or asks for help (which is not consumed, and is read next). A switch
            // takes no value: in the `=` form it is a usage error, and the next argument is never
            // taken as its value, so it is read as a word or an option of its own (pin P1; for
            // `--wait`, D156 T5; for `--yes`, `--force` and `--quiet`, D249).
            let value: Option<Vec<u32>> = if is_switch(flag.name) {
                if flag.equals_value.is_some() {
                    first_error.get_or_insert_with(|| {
                        usage(
                            format!(
                                "Option --{} takes no value. Run '{line} --help'.",
                                flag.name
                            ),
                            field_of(flag.name),
                        )
                    });
                    continue;
                }
                Some(Vec::new())
            } else {
                match flag.equals_value {
                    Some(value) => Some(value),
                    None => match args.get(i) {
                        Some(next) if !next.is_help() && !next.starts_with_double_dash() => {
                            i += 1;
                            Some(next.units.clone())
                        }
                        _ => None,
                    },
                }
            };
            let Some(value) = value else {
                first_error.get_or_insert_with(|| {
                    usage(
                        format!("Option --{} needs a value. Run '{line} --help'.", flag.name),
                        Some(flag.name),
                    )
                });
                continue;
            };
            if value.is_empty() && !is_switch(flag.name) {
                first_error.get_or_insert_with(|| {
                    usage(
                        format!(
                            "Option --{} has an empty value. Run '{line} --help'.",
                            flag.name
                        ),
                        Some(flag.name),
                    )
                });
                continue;
            }
            if asked_by.is_some() && flag.name == "plan" && value != [MINUS] {
                return Parsed::Error(crate::caller::denied());
            }
            let given = flags.iter().filter(|(n, _)| n == flag.name).count();
            if given >= most_times(sub, flag.name) {
                first_error.get_or_insert_with(|| {
                    let message = if flag.name == DISK {
                        format!(
                            "Option --{DISK} is given more than {MOST_DISKS} times. A lease asks for \
                             at most {MOST_DISKS} disks."
                        )
                    } else {
                        format!("Option --{} is given twice. Give it once.", flag.name)
                    };
                    usage(message, field_of(flag.name))
                });
                continue;
            }
            // A pair of flags that cannot be given together, in either order, reported
            // where its later flag stands (lease-api.md, Command lines; D75, D86; pins P4, P6, P13
            // and P20). A later one with no value or an empty value was reported as that above.
            let value = from_units(&value);
            if let Some(pair) = pair_ended_by(flag.name, &value, &flags) {
                if first_error.is_none() {
                    first_error = Some(pair_error(&pair));
                    first_is_epic_pair = pair.names.0 == "epic";
                }
                continue;
            }
            flags.push((flag.name.to_owned(), value));
            continue;
        }

        match level {
            Level::Top => {
                if arg.eq_ignore_case("lease") {
                    level = Level::Lease;
                } else if arg.eq_ignore_case("project") {
                    level = Level::Project;
                } else if arg.eq_ignore_case("copy") {
                    level = Level::Copy;
                } else if arg.eq_ignore_case("guide") {
                    level = Level::Guide(Page::Summary);
                } else {
                    unknown_word = Some(usage(
                        format!(
                            "Unknown command {}. Run 'agentspace --help' for the commands.",
                            quote_os(arg.os)
                        ),
                        None,
                    ));
                    break;
                }
            }
            Level::Lease | Level::Project | Level::Copy => {
                if asked_by.is_some()
                    && level == Level::Project
                    && (arg.eq_ignore_case("create")
                        || arg.eq_ignore_case("limits")
                        || arg.eq_ignore_case("disks"))
                {
                    return Parsed::Error(crate::caller::denied());
                }
                let (command, found) = if level == Level::Project {
                    let sub = [
                        Sub::ProjectCreate,
                        Sub::ProjectLimits,
                        Sub::ProjectDisks,
                        Sub::ProjectShow,
                    ]
                    .into_iter()
                    .find(|s| arg.eq_ignore_case(s.name()));
                    ("project", sub)
                } else if level == Level::Copy {
                    (
                        "copy",
                        [Sub::CopyMake, Sub::CopyList, Sub::CopyDelete]
                            .into_iter()
                            .find(|s| arg.eq_ignore_case(s.name())),
                    )
                } else {
                    ("lease", lease_sub_from(arg))
                };
                match found {
                    Some(sub) => level = Level::Sub(sub),
                    None => {
                        unknown_word = Some(usage(
                            format!(
                                "Unknown subcommand {}. Run 'agentspace {command} --help' for the \
                                 subcommands.",
                                quote_os(arg.os)
                            ),
                            None,
                        ));
                        break;
                    }
                }
            }
            Level::Guide(Page::Summary) => {
                let page = if arg.eq_ignore_case("windows") {
                    Page::Windows
                } else if arg.eq_ignore_case("codex") {
                    Page::Codex
                } else {
                    unknown_word = Some(usage(GUIDE_USAGE.to_owned(), None));
                    break;
                };
                level = Level::Guide(page);
            }
            Level::Guide(_) => {
                first_error.get_or_insert_with(|| usage(GUIDE_USAGE.to_owned(), None));
            }
            Level::Sub(sub) => {
                if takes_id(sub) && id.is_none() {
                    id = Some(arg.os.clone());
                } else {
                    first_error.get_or_insert_with(|| unexpected_argument(arg, sub));
                }
            }
        }
    }

    // 1. Help anywhere before an unknown command or subcommand, whatever else is on the line.
    if let Some(at) = help_level {
        return match at {
            Level::Top => Parsed::Help(help::TOP, None),
            Level::Lease => Parsed::Help(help::LEASE, None),
            Level::Project => Parsed::Help(help::PROJECT, None),
            Level::Copy => Parsed::Help(help::COPY, None),
            Level::Guide(page) => Parsed::Help(page.text(), None),
            Level::Sub(sub) => Parsed::Help(
                match sub {
                    Sub::Create => help::CREATE,
                    Sub::Get => help::GET,
                    Sub::Renew => help::RENEW,
                    Sub::Release => help::RELEASE,
                    Sub::Resize => help::RESIZE,
                    Sub::List => help::LIST,
                    Sub::Touch => help::TOUCH,
                    Sub::ProjectCreate => help::PROJECT_CREATE,
                    Sub::ProjectLimits => help::PROJECT_LIMITS,
                    Sub::ProjectDisks => help::PROJECT_DISKS,
                    Sub::ProjectShow => help::PROJECT_SHOW,

                    Sub::CopyMake => help::COPY_MAKE,
                    Sub::CopyList => help::COPY_LIST,
                    Sub::CopyDelete => help::COPY_DELETE,
                },
                Some(sub),
            ),
        };
    }
    // 2. An unknown command or subcommand, as soon as it was read.
    if let Some(error) = unknown_word {
        return Parsed::Error(error);
    }
    // 3. The first of the other usage errors in line order. A pair whose first name is `--epic` names
    // `board` whenever `--board` is on the line, wherever it stands (rule 5).
    if let Some(mut error) = first_error {
        if first_is_epic_pair && board_on_line {
            error.field = Some("board".to_owned());
        }
        return Parsed::Error(error);
    }
    // 4. A missing command, subcommand, lease ID, `--project`, `--host` or project name.
    match level {
        Level::Guide(page) => Parsed::Help(page.text(), None),
        Level::Top => Parsed::Error(usage(
            "No command given. Run 'agentspace --help' for the commands.".to_owned(),
            None,
        )),
        Level::Lease => Parsed::Error(usage(
            "No subcommand given. Run 'agentspace lease --help' for the subcommands.".to_owned(),
            None,
        )),
        Level::Copy => Parsed::Error(usage(
            "No subcommand given. Run 'agentspace copy --help' for the subcommands.".to_owned(),
            None,
        )),
        Level::Project => Parsed::Error(usage(
            "No subcommand given. Run 'agentspace project --help' for the subcommands.".to_owned(),
            None,
        )),
        Level::Sub(sub) => {
            if let Some(caller) = &asked_by
                && let Err(error) = crate::caller::bind(caller, sub, &mut flags, &mut id)
            {
                return Parsed::Error(error);
            }
            if takes_id(sub) && id.is_none() {
                let (what, field) = match sub {
                    Sub::ProjectCreate
                    | Sub::ProjectLimits
                    | Sub::ProjectDisks
                    | Sub::ProjectShow => ("project name", "project"),
                    Sub::CopyMake => ("disk name", "disk"),
                    Sub::CopyDelete => ("copy ID", "id"),
                    _ => ("lease ID", "id"),
                };
                return Parsed::Error(usage(
                    format!("No {what} given. Run '{} --help'.", sub.line()),
                    Some(field),
                ));
            }
            if sub == Sub::Create {
                let Some((_, project)) = flags.iter().find(|(n, _)| n == "project") else {
                    return Parsed::Error(usage(
                        "Option --project is required. Run 'agentspace lease create --help'."
                            .to_owned(),
                        Some("project"),
                    ));
                };
                if !flags.iter().any(|(n, _)| n == "host") {
                    return Parsed::Error(usage(missing_host(project), Some("host")));
                }
                if let Some(error) = missing_partner(&flags) {
                    return Parsed::Error(error);
                }
            }
            let required: &[&str] = match sub {
                Sub::CopyMake => &["project", "host"],
                Sub::CopyList => &["project"],
                Sub::CopyDelete => &["project", YES],
                Sub::Resize => &["size"],
                _ => &[],
            };
            for &field in required {
                if !flags.iter().any(|(n, _)| n == field) {
                    return Parsed::Error(usage(
                        format!("Option --{field} is required. Run '{} --help'.", sub.line()),
                        Some(field),
                    ));
                }
            }
            Parsed::Command(ParsedCommand {
                sub,
                asked_by,
                flags,
                id,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[OsString]) -> Parsed {
        super::parse(args, |_| "Missing host".to_owned())
    }

    fn run(list: &[&str]) -> Parsed {
        parse(&list.iter().map(OsString::from).collect::<Vec<_>>())
    }

    fn usage_of(list: &[&str]) -> LeaseError {
        match run(list) {
            Parsed::Error(e) => e,
            other => panic!("expected an error for {list:?}, got {other:?}"),
        }
    }

    #[test]
    fn host_is_required_after_project_before_a_missing_partner_and_even_with_yes() {
        for flag in ["--yes", "--force", "--quiet", "--board=abc", "--turn=t"] {
            let error = usage_of(&["lease", "create", "--project", "demo", flag]);
            assert_eq!(message_and_field(&error), ("Missing host", Some("host")));
        }
        let error = usage_of(&["lease", "create", "--yes"]);
        assert_eq!(error.field.as_deref(), Some("project"));
    }

    #[test]
    fn host_is_a_single_create_value_and_help_still_wins() {
        let line = ["lease", "create", "--project", "demo", "--HoSt=architect"];
        let Parsed::Command(cmd) = run(&line) else {
            panic!("Expected a command")
        };
        assert_eq!(cmd.flags[1], ("host".to_owned(), "architect".into()));
        for flag in ["--host", "--host=", "--host=build"] {
            let error = usage_of(&[&line[..], &[flag]].concat());
            assert_eq!(error.field.as_deref(), Some("host"));
            assert_ne!(error.message, "Missing host");
        }
        assert_eq!(usage_of(&["lease", "list", "--host=build"]).field, None);
        assert_eq!(
            run(&["lease", "create", "--host", "-h"]),
            Parsed::Help(help::CREATE, Some(Sub::Create))
        );
    }

    #[test]
    fn help_levels() {
        assert_eq!(run(&["--help"]), Parsed::Help(help::TOP, None));
        assert_eq!(run(&["--help", "lease"]), Parsed::Help(help::TOP, None));
        assert_eq!(run(&["Lease", "-H"]), Parsed::Help(help::LEASE, None));
        assert_eq!(
            run(&["lease", "create", "--ttl", "-h"]),
            Parsed::Help(help::CREATE, Some(Sub::Create))
        );
        assert_eq!(
            run(&["lease", "list", "--bogus", "--HELP"]),
            Parsed::Help(help::LIST, Some(Sub::List))
        );
        assert_eq!(
            run(&["lease", "--help", "frob"]),
            Parsed::Help(help::LEASE, None)
        );
        assert_eq!(
            run(&["lease", "--help", "create"]),
            Parsed::Help(help::LEASE, None)
        );
        assert_eq!(
            run(&["lease", "get", "x", "--help"]),
            Parsed::Help(help::GET, Some(Sub::Get))
        );
    }

    #[test]
    fn the_equals_form_makes_help_a_value() {
        match run(&[
            "lease",
            "create",
            "--ttl=--help",
            "--project=-h",
            "--host=architect",
        ]) {
            Parsed::Command(c) => {
                assert_eq!(c.flags[0], ("ttl".to_owned(), OsString::from("--help")));
                assert_eq!(c.flags[1], ("project".to_owned(), OsString::from("-h")));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_value_may_start_with_one_dash_and_flags_match_in_any_case() {
        match run(&["lease", "renew", "--TTL", "-5m", "ID"]) {
            Parsed::Command(c) => {
                assert_eq!(c.sub, Sub::Renew);
                assert_eq!(c.id, Some(OsString::from("ID")));
                assert_eq!(c.flags, vec![("ttl".to_owned(), OsString::from("-5m"))]);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn state_may_repeat_and_keeps_line_order() {
        match run(&[
            "lease",
            "list",
            "--state",
            "a",
            "--project",
            "p",
            "--state=b,c",
        ]) {
            Parsed::Command(c) => assert_eq!(
                c.flags,
                vec![
                    ("state".to_owned(), OsString::from("a")),
                    ("project".to_owned(), OsString::from("p")),
                    ("state".to_owned(), OsString::from("b,c")),
                ]
            ),
            other => panic!("{other:?}"),
        }
    }

    /// `list --state` and `project create --platform` have no most, unlike `create --disk`.
    #[test]
    fn state_and_platform_repeat_with_no_most() {
        for (words, flag) in [
            (&["lease", "list"][..], "--state"),
            (&["project", "create", "x"][..], "--platform"),
        ] {
            let line = [words, &[flag, "a"].repeat(9)].concat();
            match run(&line) {
                Parsed::Command(c) => assert_eq!(c.flags.len(), 9, "{line:?}"),
                other => panic!("{line:?}: {other:?}"),
            }
        }
    }

    #[test]
    fn unknown_words_stop_reading_and_come_first() {
        assert_eq!(
            usage_of(&["--project", "x", "lease", "create"]).message,
            "Unknown command 'x'. Run 'agentspace --help' for the commands."
        );
        assert_eq!(
            usage_of(&["lease", "--bogus", "frob"]).message,
            "Unknown subcommand 'frob'. Run 'agentspace lease --help' for the subcommands."
        );
        assert!(matches!(run(&["frob", "--help"]), Parsed::Error(_)));
    }

    #[test]
    fn the_five_cases_with_a_field() {
        let cases: [(&[&str], &str); 7] = [
            (&["lease", "create", "--project", "x", "--ttl"], "ttl"),
            (&["lease", "create", "--project", "x", "--ttl", ""], "ttl"),
            (
                &["lease", "create", "--project", "x", "--ttl=1", "--TTL=2"],
                "ttl",
            ),
            (&["lease", "get"], "id"),
            (&["lease", "create"], "project"),
            (&["lease", "list", "--state", "x", "--state"], "state"),
            (&["lease", "list", "--project", "a", "--project"], "project"),
        ];
        for (line, field) in cases {
            assert_eq!(usage_of(line).field.as_deref(), Some(field), "{line:?}");
        }
        let without: [&[&str]; 5] = [
            &["--bogus"],
            &["lease", "get", "a", "b"],
            &["lease", "list", "x"],
            &["lease"],
            &[],
        ];
        for line in without {
            assert_eq!(usage_of(line).field, None, "{line:?}");
        }
    }

    const TOGETHER: &str = "Options --plan and --size cannot be given together; the plan picks \
                            the size. Run 'agentspace lease create --help'.";

    #[test]
    fn plan_with_size_is_a_usage_error_for_plan_in_either_order() {
        for line in [
            &[
                "lease",
                "create",
                "--project",
                "x",
                "--plan",
                "p",
                "--size",
                "m",
            ][..],
            &[
                "lease",
                "create",
                "--SIZE=m",
                "--project",
                "x",
                "--Plan",
                "p",
            ][..],
        ] {
            let e = usage_of(line);
            assert_eq!(e.code, ErrorCode::Usage, "{line:?}");
            assert_eq!(e.field.as_deref(), Some("plan"), "{line:?}");
            assert_eq!(e.message, TOGETHER, "{line:?}");
        }
    }

    #[test]
    fn plan_with_size_is_reported_where_the_later_stands_and_in_line_order() {
        // An earlier error on the line comes first.
        let e = usage_of(&["lease", "create", "--bogus", "--plan", "p", "--size", "m"]);
        assert!(e.message.starts_with("Unknown option '--bogus'"));
        // An error after the later flag comes after it.
        let e = usage_of(&["lease", "create", "--plan", "p", "--size", "m", "--bogus"]);
        assert_eq!(e.message, TOGETHER);
        // A later one with no value, or an empty one, is reported as that.
        let e = usage_of(&["lease", "create", "--size", "m", "--plan"]);
        assert_eq!(
            (e.message.as_str(), e.field.as_deref()),
            (
                "Option --plan needs a value. Run 'agentspace lease create --help'.",
                Some("plan")
            )
        );
        let e = usage_of(&["lease", "create", "--plan", "p", "--size="]);
        assert_eq!(
            (e.message.as_str(), e.field.as_deref()),
            (
                "Option --size has an empty value. Run 'agentspace lease create --help'.",
                Some("size")
            )
        );
        // Help still wins.
        assert_eq!(
            run(&["lease", "create", "--plan", "p", "--size", "m", "-h"]),
            Parsed::Help(help::CREATE, Some(Sub::Create))
        );
    }

    #[test]
    fn plan_alone_is_a_flag_of_create_only() {
        match run(&[
            "lease",
            "create",
            "--project",
            "x",
            "--plan",
            " p ",
            "--host=architect",
        ]) {
            Parsed::Command(c) => assert_eq!(c.flags[1], ("plan".to_owned(), " p ".into())),
            other => panic!("{other:?}"),
        }
        let e = usage_of(&["lease", "list", "--plan", "p"]);
        assert!(
            e.message
                .starts_with("Unknown option '--plan' for agentspace lease list")
        );
        let e = usage_of(&[
            "lease",
            "create",
            "--project",
            "x",
            "--plan",
            "a",
            "--plan=b",
        ]);
        assert_eq!(e.message, "Option --plan is given twice. Give it once.");
    }

    #[test]
    fn a_later_flag_without_a_value_is_not_reported_as_twice() {
        let line = [
            "lease",
            "create",
            "--project",
            "x",
            "--project",
            "--size",
            "m",
        ];
        assert!(usage_of(&line).message.contains("needs a value"));
        let line = ["lease", "create", "--project", "x", "--project="];
        assert!(usage_of(&line).message.contains("empty value"));
    }

    #[test]
    fn tokens_that_are_not_flags_are_unknown_options() {
        for tok in ["-ttl", "-p", "-", "--", "--help=yes", "--ttl:", "--=x"] {
            let e = usage_of(&["lease", "create", "--project", "x", tok]);
            assert!(
                e.message.starts_with(&format!("Unknown option '{tok}'")),
                "{tok}"
            );
        }
    }

    #[test]
    fn an_empty_argument_is_a_word() {
        assert_eq!(
            usage_of(&[""]).message,
            "Unknown command ''. Run 'agentspace --help' for the commands."
        );
        assert_eq!(
            usage_of(&["lease", "get", "x", ""]).message,
            "Unexpected argument '' for agentspace lease get. Run 'agentspace lease get --help'."
        );
    }

    const B: &str = "0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f";
    const BOARD_PLAN: &str = "Options --board and --plan cannot be given together; the epic \
                              carries the plan. Run 'agentspace lease create --help'.";
    const BOARD_SIZE: &str = "Options --board and --size cannot be given together; the epic's \
                              plan picks the size. Run 'agentspace lease create --help'.";
    const EPIC_PLAN: &str = "Options --epic and --plan cannot be given together; the epic \
                             carries the plan. Run 'agentspace lease create --help'.";
    const EPIC_SIZE: &str = "Options --epic and --size cannot be given together; the epic's \
                             plan picks the size. Run 'agentspace lease create --help'.";

    /// `create --project x --host architect` and then `rest`.
    fn create(rest: &[&str]) -> Vec<String> {
        let mut line = vec!["lease".to_owned(), "create".to_owned()];
        line.extend([
            "--project".to_owned(),
            "x".to_owned(),
            "--host=architect".to_owned(),
        ]);
        line.extend(rest.iter().map(|s| (*s).to_owned()));
        line
    }

    fn usage_of_line(line: &[String]) -> LeaseError {
        let refs: Vec<&str> = line.iter().map(String::as_str).collect();
        usage_of(&refs)
    }

    fn message_and_field(e: &LeaseError) -> (&str, Option<&str>) {
        (e.message.as_str(), e.field.as_deref())
    }

    #[test]
    fn each_board_side_pair_in_either_order_names_its_board_side_flag() {
        let cases: [(&[&str], &str, &str); 8] = [
            (&["--board", B, "--plan", "p"], BOARD_PLAN, "board"),
            (&["--plan", "p", "--board", B], BOARD_PLAN, "board"),
            (&["--board", B, "--size", "m"], BOARD_SIZE, "board"),
            (&["--size", "m", "--BOARD", B], BOARD_SIZE, "board"),
            (&["--epic", "7", "--plan", "p"], EPIC_PLAN, "epic"),
            (&["--plan=p", "--epic", "7"], EPIC_PLAN, "epic"),
            (&["--epic", "7", "--size", "m"], EPIC_SIZE, "epic"),
            (&["--size", "m", "--Epic=7"], EPIC_SIZE, "epic"),
        ];
        for (rest, message, field) in cases {
            let e = usage_of_line(&create(rest));
            assert_eq!(e.code, ErrorCode::Usage, "{rest:?}");
            assert_eq!(message_and_field(&e), (message, Some(field)), "{rest:?}");
        }
    }

    #[test]
    fn a_pair_with_epic_names_board_whenever_board_is_on_the_line() {
        // Rule 5's example: reported at --plan, and --board stands later.
        let e = usage_of_line(&create(&["--epic", "7", "--plan", "p.json", "--board", B]));
        assert_eq!(message_and_field(&e), (EPIC_PLAN, Some("board")));
        let e = usage_of_line(&create(&["--epic", "7", "--size", "m", "--board", B]));
        assert_eq!(message_and_field(&e), (EPIC_SIZE, Some("board")));
        // A --board with no value is on the line too.
        let e = usage_of_line(&create(&["--epic", "7", "--size", "m", "--board"]));
        assert_eq!(message_and_field(&e), (EPIC_SIZE, Some("board")));
    }

    #[test]
    fn two_pairs_ending_at_one_flag_report_the_one_whose_earlier_flag_stands_first() {
        // Rule 3's example.
        let e = usage_of_line(&create(&["--board", B, "--epic", "7", "--plan", "p.json"]));
        assert_eq!(message_and_field(&e), (BOARD_PLAN, Some("board")));
        let e = usage_of_line(&create(&["--epic", "7", "--board", B, "--size", "m"]));
        assert_eq!(message_and_field(&e), (EPIC_SIZE, Some("board")));
        // Rule 4's example: the first pair in line order.
        let e = usage_of_line(&create(&["--plan", "p.json", "--board", B, "--size", "m"]));
        assert_eq!(message_and_field(&e), (BOARD_PLAN, Some("board")));
        // --plan with --size still names plan.
        let e = usage_of_line(&create(&["--plan", "p.json", "--size", "m", "--board", B]));
        assert_eq!(message_and_field(&e), (TOGETHER, Some("plan")));
    }

    #[test]
    fn a_pair_ranks_in_line_order_and_a_later_flag_with_no_value_is_that() {
        let e = usage_of_line(&create(&["--bogus", "--board", B, "--plan", "p"]));
        assert!(e.message.starts_with("Unknown option '--bogus'"));
        let e = usage_of_line(&create(&["--board", B, "--plan", "p", "--bogus"]));
        assert_eq!(e.message, BOARD_PLAN);
        let e = usage_of_line(&create(&["--plan", "p", "--board"]));
        assert_eq!(
            message_and_field(&e),
            (
                "Option --board needs a value. Run 'agentspace lease create --help'.",
                Some("board")
            )
        );
        let e = usage_of_line(&create(&["--size", "m", "--epic="]));
        assert_eq!(
            message_and_field(&e),
            (
                "Option --epic has an empty value. Run 'agentspace lease create --help'.",
                Some("epic")
            )
        );
        let e = usage_of_line(&create(&["--turn", "T", "--turn=U"]));
        assert_eq!(
            message_and_field(&e),
            ("Option --turn is given twice. Give it once.", Some("turn"))
        );
        // Help still wins over a pair.
        assert_eq!(
            run(&["lease", "create", "--board", B, "--plan", "p", "--help"]),
            Parsed::Help(help::CREATE, Some(Sub::Create))
        );
    }

    const NO_EPIC: &str = "Option --board needs --epic, the epic's ticket number. Run 'agentspace lease create --help'.";
    const NO_BOARD: &str =
        "Option --epic needs --board, the board's ID. Run 'agentspace lease create --help'.";
    const NO_PLAN: &str =
        "Option --turn needs a plan, from --plan or --epic. Run 'agentspace lease create --help'.";

    #[test]
    fn each_missing_partner_names_the_flag_that_is_missing_in_rule_6s_order() {
        let cases: [(&[&str], &str, &str); 6] = [
            (&["--board", B], NO_EPIC, "epic"),
            (&["--epic", "7"], NO_BOARD, "board"),
            (&["--turn", "T01"], NO_PLAN, "turn"),
            // Rule 6's example: --board without --epic before --turn without a plan.
            (&["--board", B, "--turn", "T01"], NO_EPIC, "epic"),
            (&["--turn", "T01", "--epic", "7"], NO_BOARD, "board"),
            (&["--turn", "T01", "--size", "m"], NO_PLAN, "turn"),
        ];
        for (rest, message, field) in cases {
            let e = usage_of_line(&create(rest));
            assert_eq!(e.code, ErrorCode::Usage, "{rest:?}");
            assert_eq!(message_and_field(&e), (message, Some(field)), "{rest:?}");
        }
        // A missing --project comes first.
        let e = usage_of(&["lease", "create", "--board", B]);
        assert_eq!(e.field.as_deref(), Some("project"));
        // A usage error of step 3 comes before any missing partner.
        let e = usage_of_line(&create(&["--board", B, "--bogus"]));
        assert!(e.message.starts_with("Unknown option '--bogus'"));
    }

    #[test]
    fn board_epic_and_turn_with_their_partners_are_a_command() {
        for rest in [
            &["--board", B, "--epic", "7"][..],
            &["--epic", "7", "--BOARD", B, "--turn", "T01"][..],
            &["--plan", "p", "--turn", "T01"][..],
            &["--turn= T01 ", "--plan", "p"][..],
        ] {
            let line = create(rest);
            let refs: Vec<&str> = line.iter().map(String::as_str).collect();
            match run(&refs) {
                Parsed::Command(c) => assert_eq!(c.sub, Sub::Create, "{rest:?}"),
                other => panic!("{rest:?}: {other:?}"),
            }
        }
        // The turn is kept as given, never trimmed.
        let line = create(&["--plan", "p", "--turn", " T01 "]);
        let refs: Vec<&str> = line.iter().map(String::as_str).collect();
        match run(&refs) {
            Parsed::Command(c) => assert!(c.flags.contains(&("turn".to_owned(), " T01 ".into()))),
            other => panic!("{other:?}"),
        }
        // They are flags of create alone.
        let e = usage_of(&["lease", "list", "--board", B]);
        assert!(
            e.message
                .starts_with("Unknown option '--board' for agentspace lease list")
        );
    }

    // `--resident` (D138 R1, D139 E2; architect, 2026-12-05, for v1.2-T04, pins P1 to P3).

    const TAKES_NO_VALUE: &str =
        "Option --resident takes no value. Run 'agentspace lease create --help'.";
    const RES_PLAN: &str = "Options --resident and --plan cannot be given together; a resident \
                            lease has no plan. Run 'agentspace lease create --help'.";
    const RES_BOARD: &str = "Options --resident and --board cannot be given together; a resident \
                             lease has no plan. Run 'agentspace lease create --help'.";
    const RES_EPIC: &str = "Options --resident and --epic cannot be given together; a resident \
                            lease has no plan. Run 'agentspace lease create --help'.";

    fn res_size(quoted: &str) -> String {
        format!(
            "Option --resident takes size xs or m, not {quoted}. Run 'agentspace lease create \
             --help'."
        )
    }

    fn command_of_line(line: &[String]) -> ParsedCommand {
        let refs: Vec<&str> = line.iter().map(String::as_str).collect();
        match run(&refs) {
            Parsed::Command(c) => c,
            other => panic!("expected a command for {refs:?}, got {other:?}"),
        }
    }

    fn has_resident(c: &ParsedCommand) -> bool {
        c.flags.contains(&("resident".to_owned(), OsString::new()))
    }

    /// `--resident` alone, in any case and anywhere on `create`'s line, is kept as a switch, and the
    /// argument after it is never its value: a word is an unexpected positional, and a value with
    /// one dash an option of its own (pin P1). (plant p1-switch-grammar)
    #[test]
    fn resident_is_a_switch_and_the_argument_after_it_is_never_its_value() {
        for rest in [
            &["--resident"][..],
            &["--RESIDENT"][..],
            &["--resident", "--size", "m"][..],
            &["--size", "xs", "--Resident", "--ttl", "1h"][..],
        ] {
            let c = command_of_line(&create(rest));
            assert!(has_resident(&c), "{rest:?}: {:?}", c.flags);
        }
        let e = usage_of_line(&create(&["--resident", "yes"]));
        assert_eq!(
            message_and_field(&e),
            (
                "Unexpected argument 'yes' for agentspace lease create. Run 'agentspace lease \
                 create --help'.",
                None
            )
        );
        let e = usage_of_line(&create(&["--resident", "-5m"]));
        assert!(e.message.starts_with("Unknown option '-5m'"), "{e:?}");
    }

    /// `--resident=<x>`, an empty value after the `=` included, is a usage error on `resident`:
    /// it takes no value (pin P1). (plant p1-switch-grammar)
    #[test]
    fn resident_with_an_equals_value_is_usage_for_resident() {
        for tok in [
            "--resident=yes",
            "--resident=",
            "--Resident=true",
            "--resident=--help",
        ] {
            let e = usage_of_line(&create(&[tok]));
            assert_eq!(e.code, ErrorCode::Usage, "{tok}");
            assert_eq!(
                message_and_field(&e),
                (TAKES_NO_VALUE, Some("resident")),
                "{tok}"
            );
        }
    }

    /// `--resident` given twice, whatever its case, is "given twice" on `resident` (pin P1).
    /// (plant p1-switch-grammar)
    #[test]
    fn resident_given_twice_is_usage_for_resident() {
        for rest in [
            &["--resident", "--RESIDENT"][..],
            &["--resident", "--size", "m", "--resident"][..],
        ] {
            let e = usage_of_line(&create(rest));
            assert_eq!(
                message_and_field(&e),
                (
                    "Option --resident is given twice. Give it once.",
                    Some("resident")
                ),
                "{rest:?}"
            );
        }
    }

    /// No plant is named for it: `--resident` is `create`'s alone, an unknown
    /// option on every other subcommand, and help still wins over it (pin P1).
    #[test]
    fn resident_is_an_unknown_option_on_every_other_subcommand_and_help_wins() {
        for (line, sub) in [
            (&["lease", "get", "x", "--resident"][..], "get"),
            (&["lease", "renew", "--resident", "x"][..], "renew"),
            (&["lease", "release", "x", "--resident"][..], "release"),
            (&["lease", "list", "--resident"][..], "list"),
        ] {
            let e = usage_of(line);
            assert_eq!(
                message_and_field(&e),
                (
                    format!(
                        "Unknown option '--resident' for agentspace lease {sub}. Run \
                         'agentspace lease {sub} --help'."
                    )
                    .as_str(),
                    None
                ),
                "{line:?}"
            );
        }
        assert_eq!(
            run(&["lease", "create", "--resident", "-h"]),
            Parsed::Help(help::CREATE, Some(Sub::Create))
        );
        assert_eq!(
            run(&["lease", "create", "--resident=x", "--plan", "p", "--help"]),
            Parsed::Help(help::CREATE, Some(Sub::Create))
        );
    }

    /// `--resident` with `--plan`, `--board` or `--epic`, in either order and any case, is a pair:
    /// usage on `resident`, its message naming `--resident` first (pin P2).
    /// (plant p23-resident-pairs)
    #[test]
    fn resident_with_plan_board_or_epic_is_usage_for_resident_in_either_order() {
        let cases: [(&[&str], &str); 8] = [
            (&["--resident", "--plan", "p"], RES_PLAN),
            (&["--plan", "p", "--RESIDENT"], RES_PLAN),
            (&["--resident", "--board", B], RES_BOARD),
            (&["--Board", B, "--resident"], RES_BOARD),
            (&["--resident", "--epic", "7"], RES_EPIC),
            (&["--epic=7", "--resident"], RES_EPIC),
            (&["--resident", "--board", B, "--epic", "7"], RES_BOARD),
            (&["--resident", "--epic", "7", "--board", B], RES_EPIC),
        ];
        for (rest, message) in cases {
            let e = usage_of_line(&create(rest));
            assert_eq!(e.code, ErrorCode::Usage, "{rest:?}");
            assert_eq!(
                message_and_field(&e),
                (message, Some("resident")),
                "{rest:?}"
            );
        }
    }

    /// A pair of `--resident`'s stands where its later flag does, in line order among the line's
    /// usage errors; two pairs ending at `--resident` report the one whose other flag stands first;
    /// and a pair with `--epic` keeps `resident` though `--board` is on the line (pin P2, as rules 1,
    /// 3 and 5 place the other pairs). (plant p23-resident-pairs)
    #[test]
    fn a_pair_of_residents_is_placed_as_the_other_pairs_are() {
        let e = usage_of_line(&create(&["--resident", "--plan", "p", "--bogus"]));
        assert_eq!(message_and_field(&e), (RES_PLAN, Some("resident")));
        let e = usage_of_line(&create(&["--bogus", "--resident", "--plan", "p"]));
        assert!(e.message.starts_with("Unknown option '--bogus'"), "{e:?}");
        let e = usage_of_line(&create(&["--board", B, "--epic", "7", "--resident"]));
        assert_eq!(message_and_field(&e), (RES_BOARD, Some("resident")));
        let e = usage_of_line(&create(&["--epic", "7", "--board", B, "--resident"]));
        assert_eq!(message_and_field(&e), (RES_EPIC, Some("resident")));
        let e = usage_of_line(&create(&["--epic", "7", "--resident", "--board", B]));
        assert_eq!(message_and_field(&e), (RES_EPIC, Some("resident")));
        // A later flag with no value, or an empty one, is reported as that.
        let e = usage_of_line(&create(&["--resident", "--plan"]));
        assert_eq!(
            message_and_field(&e),
            (
                "Option --plan needs a value. Run 'agentspace lease create --help'.",
                Some("plan")
            )
        );
        // `--plan` with `--size` that comes first is still that pair.
        let e = usage_of_line(&create(&["--plan", "p", "--size", "m", "--resident"]));
        assert_eq!(message_and_field(&e), (TOGETHER, Some("plan")));
    }

    // `--gpu` (D206 G1).

    const GPU_PLAN: &str = "Options --gpu and --plan cannot be given together; a plan asks for no \
                            GPU. Run 'agentspace lease create --help'.";
    const GPU_BOARD: &str = "Options --gpu and --board cannot be given together; the epic's plan \
                             asks for no GPU. Run 'agentspace lease create --help'.";
    const GPU_EPIC: &str = "Options --gpu and --epic cannot be given together; the epic's plan \
                            asks for no GPU. Run 'agentspace lease create --help'.";
    const RES_GPU: &str = "Options --resident and --gpu cannot be given together; a resident \
                           lease has no GPU. Run 'agentspace lease create --help'.";

    /// `--gpu` is a flag with a value, in either form and any case, kept as given; it goes with
    /// `--size`, `--platform`, `--profile`, `--ttl` and `--wait`.
    #[test]
    fn gpu_is_a_flag_with_a_value_kept_as_given() {
        for (rest, value) in [
            (&["--gpu", "l4"][..], "l4"),
            (&["--GPU=L40S"][..], "L40S"),
            (&["--Gpu", " l4 "][..], " l4 "),
            // The value is checked later, so any is kept.
            (&["--gpu", "-x"][..], "-x"),
            (&["--gpu=--plan"][..], "--plan"),
            (
                &[
                    "--size",
                    "xl",
                    "--platform",
                    "windows/amd64",
                    "--gpu",
                    "l4",
                    "--profile",
                    "agent-windows",
                    "--ttl",
                    "8h",
                    "--wait",
                ][..],
                "l4",
            ),
        ] {
            let c = command_of_line(&create(rest));
            assert!(
                c.flags.contains(&("gpu".to_owned(), OsString::from(value))),
                "{rest:?}: {:?}",
                c.flags
            );
        }
    }

    /// No value, an empty value and given twice are the ordinary usage errors, on `gpu`.
    #[test]
    fn gpu_with_no_value_an_empty_one_or_given_twice_is_usage_for_gpu() {
        const NEEDS: &str = "Option --gpu needs a value. Run 'agentspace lease create --help'.";
        const EMPTY: &str =
            "Option --gpu has an empty value. Run 'agentspace lease create --help'.";
        const TWICE: &str = "Option --gpu is given twice. Give it once.";
        for (rest, message) in [
            (&["--gpu"][..], NEEDS),
            (&["--gpu", "--size", "m"][..], NEEDS),
            (&["--gpu", ""][..], EMPTY),
            (&["--GPU="][..], EMPTY),
            (&["--gpu", "l4", "--gpu", "l4"][..], TWICE),
            (&["--gpu", "l4", "--GPU=l40s"][..], TWICE),
            // A later one with no value, beside a flag it cannot go with, is reported as that.
            (&["--plan", "p", "--gpu"][..], NEEDS),
        ] {
            let e = usage_of_line(&create(rest));
            assert_eq!(e.code, ErrorCode::Usage, "{rest:?}");
            assert_eq!(message_and_field(&e), (message, Some("gpu")), "{rest:?}");
        }
    }

    /// `--gpu` is `create`'s alone: an unknown option on every other subcommand, with no `field`.
    #[test]
    fn gpu_is_an_unknown_option_on_every_other_subcommand_and_help_wins() {
        for (line, sub) in [
            (&["lease", "get", "x", "--gpu", "l4"][..], "lease get"),
            (&["lease", "renew", "x", "--gpu", "l4"][..], "lease renew"),
            (&["lease", "touch", "x", "--gpu", "l4"][..], "lease touch"),
            (
                &["lease", "release", "x", "--gpu", "l4"][..],
                "lease release",
            ),
            (&["lease", "list", "--gpu", "l4"][..], "lease list"),
            (
                &["project", "create", "x", "--gpu", "l4"][..],
                "project create",
            ),
        ] {
            let e = usage_of(line);
            assert_eq!(
                message_and_field(&e),
                (
                    format!(
                        "Unknown option '--gpu' for agentspace {sub}. Run 'agentspace {sub} \
                         --help'."
                    )
                    .as_str(),
                    None
                ),
                "{line:?}"
            );
        }
        assert_eq!(
            run(&["lease", "create", "--gpu", "-h"]),
            Parsed::Help(help::CREATE, Some(Sub::Create))
        );
        assert_eq!(
            run(&["lease", "create", "--gpu", "l4", "--plan", "p", "--help"]),
            Parsed::Help(help::CREATE, Some(Sub::Create))
        );
    }

    /// `--gpu` with `--plan`, `--board` or `--epic`, in either order and any case, is usage on
    /// `gpu`, its message naming `--gpu` first.
    #[test]
    fn gpu_with_plan_board_or_epic_is_usage_for_gpu_in_either_order() {
        let cases: [(&[&str], &str); 6] = [
            (&["--gpu", "l4", "--plan", "p"], GPU_PLAN),
            (&["--Plan=p", "--GPU", "l4"], GPU_PLAN),
            (&["--gpu", "l4", "--board", B], GPU_BOARD),
            (&["--board", B, "--gpu", "l4"], GPU_BOARD),
            (&["--gpu=l4", "--epic", "7"], GPU_EPIC),
            (&["--epic", "7", "--gpu", "l4"], GPU_EPIC),
        ];
        for (rest, message) in cases {
            let e = usage_of_line(&create(rest));
            assert_eq!(e.code, ErrorCode::Usage, "{rest:?}");
            assert_eq!(message_and_field(&e), (message, Some("gpu")), "{rest:?}");
        }
    }

    /// `--gpu` with `--epic` keeps `gpu` wherever `--board` stands on the line, and with no value too,
    /// unlike the pairs rule 5 is for, which still name `board` beside a `--gpu` that comes later.
    #[test]
    fn gpu_with_epic_names_gpu_though_board_is_on_the_line() {
        for (rest, message) in [
            (&["--gpu", "l4", "--epic", "7", "--board", B][..], GPU_EPIC),
            (&["--epic", "7", "--gpu", "l4", "--board", B][..], GPU_EPIC),
            (&["--epic", "7", "--gpu", "l4", "--board"][..], GPU_EPIC),
            (&["--epic", "7", "--board", B, "--gpu", "l4"][..], GPU_EPIC),
            (&["--board", B, "--epic", "7", "--gpu", "l4"][..], GPU_BOARD),
            (&["--gpu", "l4", "--board", B, "--epic", "7"][..], GPU_BOARD),
        ] {
            let e = usage_of_line(&create(rest));
            assert_eq!(message_and_field(&e), (message, Some("gpu")), "{rest:?}");
        }
        let e = usage_of_line(&create(&[
            "--epic", "7", "--size", "m", "--gpu", "l4", "--board", B,
        ]));
        assert_eq!(message_and_field(&e), (EPIC_SIZE, Some("board")));
    }

    /// `--resident` with `--gpu`, in either order, is usage on `resident`, its message naming
    /// `--resident` first, whatever the GPU's value.
    #[test]
    fn resident_with_gpu_is_usage_for_resident_in_either_order() {
        for rest in [
            &["--resident", "--gpu", "l4"][..],
            &["--GPU=l40s", "--RESIDENT"][..],
            &["--resident", "--size", "m", "--gpu", "a10g"][..],
        ] {
            let e = usage_of_line(&create(rest));
            assert_eq!(e.code, ErrorCode::Usage, "{rest:?}");
            assert_eq!(
                message_and_field(&e),
                (RES_GPU, Some("resident")),
                "{rest:?}"
            );
        }
    }

    /// A pair of `--gpu`'s stands where its later flag does, in line order, and two pairs that end at
    /// one flag report the one whose earlier flag stands first (rules 1 and 3).
    #[test]
    fn a_pair_of_gpus_is_placed_as_the_other_pairs_are() {
        let e = usage_of_line(&create(&["--bogus", "--gpu", "l4", "--plan", "p"]));
        assert!(e.message.starts_with("Unknown option '--bogus'"), "{e:?}");
        let e = usage_of_line(&create(&["--gpu", "l4", "--plan", "p", "--bogus"]));
        assert_eq!(message_and_field(&e), (GPU_PLAN, Some("gpu")));
        let e = usage_of_line(&create(&["--gpu", "l4", "--size", "m", "--plan", "p"]));
        assert_eq!(message_and_field(&e), (GPU_PLAN, Some("gpu")));
        let e = usage_of_line(&create(&["--size", "m", "--gpu", "l4", "--plan", "p"]));
        assert_eq!(message_and_field(&e), (TOGETHER, Some("plan")));
        // A pair comes before a missing --project, as every usage error of the line does.
        let e = usage_of(&["lease", "create", "--gpu", "l4", "--plan", "p"]);
        assert_eq!(message_and_field(&e), (GPU_PLAN, Some("gpu")));
    }

    // `--class` (D206 G4c).

    const CLASS_GPU: &str = "Options --class and --gpu cannot be given together; a GPU lease has \
                             no class. Run 'agentspace lease create --help'.";
    const CLASS_PLAN: &str = "Options --class and --plan cannot be given together; a plan asks \
                              for no class. Run 'agentspace lease create --help'.";
    const CLASS_BOARD: &str = "Options --class and --board cannot be given together; the epic's \
                               plan asks for no class. Run 'agentspace lease create --help'.";
    const CLASS_EPIC: &str = "Options --class and --epic cannot be given together; the epic's \
                              plan asks for no class. Run 'agentspace lease create --help'.";
    const RES_CLASS: &str = "Options --resident and --class cannot be given together; a resident \
                             lease has no class. Run 'agentspace lease create --help'.";

    /// `--class` is a flag with a value, in either form and any case, kept as given; it goes with
    /// `--size`, `--platform`, `--profile`, `--ttl` and `--wait`.
    #[test]
    fn class_is_a_flag_with_a_value_kept_as_given() {
        for (rest, value) in [
            (&["--class", "c"][..], "c"),
            (&["--CLASS=M"][..], "M"),
            (&["--Class", " c "][..], " c "),
            // The value is checked later, so any is kept.
            (&["--class", "-x"][..], "-x"),
            (&["--class=--gpu"][..], "--gpu"),
            (
                &[
                    "--size",
                    "2xl",
                    "--platform",
                    "windows/amd64",
                    "--class",
                    "c",
                    "--profile",
                    "agent-windows",
                    "--ttl",
                    "8h",
                    "--wait",
                ][..],
                "c",
            ),
        ] {
            let c = command_of_line(&create(rest));
            assert!(
                c.flags
                    .contains(&("class".to_owned(), OsString::from(value))),
                "{rest:?}: {:?}",
                c.flags
            );
        }
    }

    /// No value, an empty value and given twice are the ordinary usage errors, on `class`.
    #[test]
    fn class_with_no_value_an_empty_one_or_given_twice_is_usage_for_class() {
        const NEEDS: &str = "Option --class needs a value. Run 'agentspace lease create --help'.";
        const EMPTY: &str =
            "Option --class has an empty value. Run 'agentspace lease create --help'.";
        const TWICE: &str = "Option --class is given twice. Give it once.";
        for (rest, message) in [
            (&["--class"][..], NEEDS),
            (&["--class", "--size", "2xl"][..], NEEDS),
            (&["--class", ""][..], EMPTY),
            (&["--CLASS="][..], EMPTY),
            (&["--class", "c", "--class", "c"][..], TWICE),
            (&["--class", "c", "--CLASS=m"][..], TWICE),
            // A later one with no value, beside a flag it cannot go with, is reported as that.
            (&["--gpu", "l4", "--class"][..], NEEDS),
        ] {
            let e = usage_of_line(&create(rest));
            assert_eq!(e.code, ErrorCode::Usage, "{rest:?}");
            assert_eq!(message_and_field(&e), (message, Some("class")), "{rest:?}");
        }
    }

    /// `--class` is `create`'s alone: an unknown option on every other subcommand, with no `field`.
    #[test]
    fn class_is_an_unknown_option_on_every_other_subcommand_and_help_wins() {
        for (line, sub) in [
            (&["lease", "get", "x", "--class", "c"][..], "lease get"),
            (&["lease", "renew", "x", "--class", "c"][..], "lease renew"),
            (&["lease", "touch", "x", "--class", "c"][..], "lease touch"),
            (
                &["lease", "release", "x", "--class", "c"][..],
                "lease release",
            ),
            (&["lease", "list", "--class", "c"][..], "lease list"),
            (
                &["project", "create", "x", "--class", "c"][..],
                "project create",
            ),
        ] {
            let e = usage_of(line);
            assert_eq!(
                message_and_field(&e),
                (
                    format!(
                        "Unknown option '--class' for agentspace {sub}. Run 'agentspace {sub} \
                         --help'."
                    )
                    .as_str(),
                    None
                ),
                "{line:?}"
            );
        }
        assert_eq!(
            run(&["lease", "create", "--class", "-h"]),
            Parsed::Help(help::CREATE, Some(Sub::Create))
        );
        assert_eq!(
            run(&["lease", "create", "--class", "c", "--gpu", "l4", "--help"]),
            Parsed::Help(help::CREATE, Some(Sub::Create))
        );
    }

    /// `--class` with `--gpu`, `--plan`, `--board` or `--epic`, in either order and any case, is usage
    /// on `class`, its message naming `--class` first.
    #[test]
    fn class_with_gpu_plan_board_or_epic_is_usage_for_class_in_either_order() {
        let cases: [(&[&str], &str); 8] = [
            (&["--class", "c", "--gpu", "l4"], CLASS_GPU),
            (&["--GPU=l40s", "--Class", "m"], CLASS_GPU),
            (&["--class", "c", "--plan", "p"], CLASS_PLAN),
            (&["--Plan=p", "--CLASS", "c"], CLASS_PLAN),
            (&["--class", "c", "--board", B], CLASS_BOARD),
            (&["--board", B, "--class", "c"], CLASS_BOARD),
            (&["--class=c", "--epic", "7"], CLASS_EPIC),
            (&["--epic", "7", "--class", "c"], CLASS_EPIC),
        ];
        for (rest, message) in cases {
            let e = usage_of_line(&create(rest));
            assert_eq!(e.code, ErrorCode::Usage, "{rest:?}");
            assert_eq!(message_and_field(&e), (message, Some("class")), "{rest:?}");
        }
    }

    /// `--class` with `--epic` keeps `class` wherever `--board` stands on the line, as `--gpu`'s pair
    /// keeps `gpu`.
    #[test]
    fn class_with_epic_names_class_though_board_is_on_the_line() {
        for (rest, message) in [
            (
                &["--class", "c", "--epic", "7", "--board", B][..],
                CLASS_EPIC,
            ),
            (
                &["--epic", "7", "--class", "c", "--board", B][..],
                CLASS_EPIC,
            ),
            (&["--epic", "7", "--class", "c", "--board"][..], CLASS_EPIC),
            (
                &["--board", B, "--epic", "7", "--class", "c"][..],
                CLASS_BOARD,
            ),
            (
                &["--class", "c", "--board", B, "--epic", "7"][..],
                CLASS_BOARD,
            ),
        ] {
            let e = usage_of_line(&create(rest));
            assert_eq!(message_and_field(&e), (message, Some("class")), "{rest:?}");
        }
        let e = usage_of_line(&create(&[
            "--epic", "7", "--size", "2xl", "--class", "c", "--board", B,
        ]));
        assert_eq!(message_and_field(&e), (EPIC_SIZE, Some("board")));
    }

    /// `--resident` with `--class`, in either order, is usage on `resident`, its message naming
    /// `--resident` first, whatever the class's value.
    #[test]
    fn resident_with_class_is_usage_for_resident_in_either_order() {
        for rest in [
            &["--resident", "--class", "c"][..],
            &["--CLASS=m", "--RESIDENT"][..],
            &["--resident", "--size", "m", "--class", "r"][..],
        ] {
            let e = usage_of_line(&create(rest));
            assert_eq!(e.code, ErrorCode::Usage, "{rest:?}");
            assert_eq!(
                message_and_field(&e),
                (RES_CLASS, Some("resident")),
                "{rest:?}"
            );
        }
    }

    /// A pair of `--class`'s stands where its later flag does, in line order, and two pairs that end at
    /// one flag report the one whose earlier flag stands first (rules 1 and 3).
    #[test]
    fn a_pair_of_classes_is_placed_as_the_other_pairs_are() {
        let e = usage_of_line(&create(&["--bogus", "--class", "c", "--gpu", "l4"]));
        assert!(e.message.starts_with("Unknown option '--bogus'"), "{e:?}");
        let e = usage_of_line(&create(&["--class", "c", "--gpu", "l4", "--bogus"]));
        assert_eq!(message_and_field(&e), (CLASS_GPU, Some("class")));
        // Three flags of which any two are a pair: the pair whose later flag stands first.
        let e = usage_of_line(&create(&["--gpu", "l4", "--plan", "p", "--class", "c"]));
        assert_eq!(message_and_field(&e), (GPU_PLAN, Some("gpu")));
        let e = usage_of_line(&create(&["--gpu", "l4", "--class", "c", "--plan", "p"]));
        assert_eq!(message_and_field(&e), (CLASS_GPU, Some("class")));
        let e = usage_of_line(&create(&["--resident", "--class", "c", "--gpu", "l4"]));
        assert_eq!(message_and_field(&e), (RES_CLASS, Some("resident")));
        // Two pairs that end at one flag.
        let e = usage_of_line(&create(&["--class", "c", "--size", "2xl", "--plan", "p"]));
        assert_eq!(message_and_field(&e), (CLASS_PLAN, Some("class")));
        let e = usage_of_line(&create(&["--size", "2xl", "--class", "c", "--plan", "p"]));
        assert_eq!(message_and_field(&e), (TOGETHER, Some("plan")));
        // A pair comes before a missing --project, as every usage error of the line does.
        let e = usage_of(&["lease", "create", "--class", "c", "--gpu", "l4"]);
        assert_eq!(message_and_field(&e), (CLASS_GPU, Some("class")));
    }

    // `--label` (D210 Y9).

    /// `--label` is a flag with a value, in either form and any case, kept as given.
    #[test]
    fn label_is_a_flag_with_a_value_kept_as_given() {
        for (rest, value) in [
            (&["--label", "0553"][..], "0553"),
            (&["--LABEL=#0553"][..], "#0553"),
            (&["--Label", " Security_Test "][..], " Security_Test "),
            // The value is checked later, so any is kept.
            (&["--label", "-x"][..], "-x"),
            (&["--label=--gpu"][..], "--gpu"),
            (&["--label=a=b"][..], "a=b"),
        ] {
            let c = command_of_line(&create(rest));
            assert!(
                c.flags
                    .contains(&("label".to_owned(), OsString::from(value))),
                "{rest:?}: {:?}",
                c.flags
            );
        }
    }

    /// `--label` goes with every other flag of `create`, before it or after it.
    #[test]
    fn label_goes_with_every_other_flag_of_create() {
        for others in [
            &["--resident"][..],
            &["--resident", "--size", "m"][..],
            &["--plan", "p", "--turn", "T01"][..],
            &["--board", B, "--epic", "7", "--turn", "T01"][..],
            &["--platform", "windows/amd64", "--size", "xl", "--gpu", "l4"][..],
            &["--class", "c", "--profile", "agent-windows"][..],
            &["--ttl", "8h", "--wait"][..],
        ] {
            let label = &["--label", "0553"][..];
            for rest in [[label, others].concat(), [others, label].concat()] {
                let c = command_of_line(&create(&rest));
                assert_eq!(
                    c.flags.iter().filter(|(name, _)| name == "label").count(),
                    1,
                    "{rest:?}"
                );
            }
        }
    }

    /// No value, an empty value and given twice are the ordinary usage errors, on `label`.
    #[test]
    fn label_with_no_value_an_empty_one_or_given_twice_is_usage_for_label() {
        const NEEDS: &str = "Option --label needs a value. Run 'agentspace lease create --help'.";
        const EMPTY: &str =
            "Option --label has an empty value. Run 'agentspace lease create --help'.";
        const TWICE: &str = "Option --label is given twice. Give it once.";
        for (rest, message) in [
            (&["--label"][..], NEEDS),
            (&["--label", "--size", "m"][..], NEEDS),
            (&["--label", ""][..], EMPTY),
            (&["--LABEL="][..], EMPTY),
            (&["--label", "0553", "--label", "0553"][..], TWICE),
            (&["--label", "0553", "--LABEL=architect"][..], TWICE),
        ] {
            let e = usage_of_line(&create(rest));
            assert_eq!(e.code, ErrorCode::Usage, "{rest:?}");
            assert_eq!(message_and_field(&e), (message, Some("label")), "{rest:?}");
        }
    }

    /// `--label` is `create`'s alone: an unknown option on every other subcommand, with no `field`.
    #[test]
    fn label_is_an_unknown_option_on_every_other_subcommand_and_help_wins() {
        for (line, sub) in [
            (&["lease", "get", "x", "--label", "5"][..], "lease get"),
            (&["lease", "renew", "x", "--label", "5"][..], "lease renew"),
            (&["lease", "touch", "x", "--label", "5"][..], "lease touch"),
            (
                &["lease", "release", "x", "--label", "5"][..],
                "lease release",
            ),
            (&["lease", "list", "--label", "5"][..], "lease list"),
            (
                &["project", "create", "x", "--label", "5"][..],
                "project create",
            ),
        ] {
            let e = usage_of(line);
            assert_eq!(
                message_and_field(&e),
                (
                    format!(
                        "Unknown option '--label' for agentspace {sub}. Run 'agentspace {sub} \
                         --help'."
                    )
                    .as_str(),
                    None
                ),
                "{line:?}"
            );
        }
        assert_eq!(
            run(&["lease", "create", "--label", "-h"]),
            Parsed::Help(help::CREATE, Some(Sub::Create))
        );
    }

    // `--for` (D248).

    /// `--for` is a flag with a value, in either form and any case, kept as given.
    #[test]
    fn for_is_a_flag_with_a_value_kept_as_given() {
        for (rest, value) in [
            (&["--for", "agentspace"][..], "agentspace"),
            (&["--FOR=Agentspace"][..], "Agentspace"),
            (&["--For", " AgentSpace "][..], " AgentSpace "),
            // The value is checked later, so any is kept.
            (&["--for", "-x"][..], "-x"),
            (&["--for=--gpu"][..], "--gpu"),
            (&["--for=a=b"][..], "a=b"),
        ] {
            let c = command_of_line(&create(rest));
            assert!(
                c.flags.contains(&("for".to_owned(), OsString::from(value))),
                "{rest:?}: {:?}",
                c.flags
            );
        }
    }

    /// `--for` goes with every other flag of `create`, before it or after it.
    #[test]
    fn for_goes_with_every_other_flag_of_create() {
        for others in [
            &["--resident"][..],
            &["--resident", "--size", "m"][..],
            &["--plan", "p", "--turn", "T01"][..],
            &["--board", B, "--epic", "7", "--turn", "T01"][..],
            &["--platform", "windows/amd64", "--size", "xl", "--gpu", "l4"][..],
            &["--class", "c", "--profile", "agent-windows"][..],
            &["--ttl", "8h", "--wait"][..],
            &[
                "--memory",
                "64",
                "--disk",
                "git-repo:32",
                "--label",
                "0660-win-11",
            ][..],
        ] {
            let whom = &["--for", "agentspace"][..];
            for rest in [[whom, others].concat(), [others, whom].concat()] {
                let c = command_of_line(&create(&rest));
                assert_eq!(
                    c.flags.iter().filter(|(name, _)| name == "for").count(),
                    1,
                    "{rest:?}"
                );
            }
        }
    }

    /// No value, an empty value and given twice are the ordinary usage errors, on `for`.
    #[test]
    fn for_with_no_value_an_empty_one_or_given_twice_is_usage_for_for() {
        const NEEDS: &str = "Option --for needs a value. Run 'agentspace lease create --help'.";
        const EMPTY: &str =
            "Option --for has an empty value. Run 'agentspace lease create --help'.";
        const TWICE: &str = "Option --for is given twice. Give it once.";
        for (rest, message) in [
            (&["--for"][..], NEEDS),
            (&["--for", "--size", "m"][..], NEEDS),
            (&["--for", ""][..], EMPTY),
            (&["--FOR="][..], EMPTY),
            (&["--for", "agentspace", "--for", "agentspace"][..], TWICE),
            (&["--for", "agentspace", "--FOR=swimcoach"][..], TWICE),
        ] {
            let e = usage_of_line(&create(rest));
            assert_eq!(e.code, ErrorCode::Usage, "{rest:?}");
            assert_eq!(message_and_field(&e), (message, Some("for")), "{rest:?}");
        }
    }

    /// `--for` is `create`'s alone: an unknown option on every other subcommand, with no `field`.
    #[test]
    fn for_is_an_unknown_option_on_every_other_subcommand_and_help_wins() {
        for (line, sub) in [
            (&["lease", "get", "x", "--for", "5"][..], "lease get"),
            (&["lease", "renew", "x", "--for", "5"][..], "lease renew"),
            (&["lease", "touch", "x", "--for", "5"][..], "lease touch"),
            (
                &["lease", "release", "x", "--for", "5"][..],
                "lease release",
            ),
            (&["lease", "list", "--for", "5"][..], "lease list"),
            (
                &["project", "create", "x", "--for", "5"][..],
                "project create",
            ),
        ] {
            let e = usage_of(line);
            assert_eq!(
                message_and_field(&e),
                (
                    format!(
                        "Unknown option '--for' for agentspace {sub}. Run 'agentspace {sub} \
                         --help'."
                    )
                    .as_str(),
                    None
                ),
                "{line:?}"
            );
        }
        assert_eq!(
            run(&["lease", "create", "--for", "-h"]),
            Parsed::Help(help::CREATE, Some(Sub::Create))
        );
    }

    // `--memory` and `--disk` (D217 M2, M5 and K1).

    const CLASS_MEMORY: &str = "Options --class and --memory cannot be given together; each asks for \
                                the lease's memory. Run 'agentspace lease create --help'.";
    const FIVE_DISKS: &str =
        "Option --disk is given more than 4 times. A lease asks for at most 4 disks.";

    /// Each is a flag with a value, in either form and any case, kept as given.
    #[test]
    fn memory_and_disk_are_flags_with_a_value_kept_as_given() {
        for (rest, name, value) in [
            (&["--memory", "64"][..], "memory", "64"),
            (&["--MEMORY= 64 "][..], "memory", " 64 "),
            (&["--memory", "-1"][..], "memory", "-1"),
            (&["--disk", "git-repo:64"][..], "disk", "git-repo:64"),
            (&["--Disk=D:64,iops=3000"][..], "disk", "D:64,iops=3000"),
            (&["--disk=--label"][..], "disk", "--label"),
        ] {
            let c = command_of_line(&create(rest));
            assert!(
                c.flags.contains(&(name.to_owned(), OsString::from(value))),
                "{rest:?}: {:?}",
                c.flags
            );
        }
    }

    /// Both go with every other flag of `create`, before it or after it, but `--memory` with `--class`.
    #[test]
    fn memory_and_disk_go_with_every_other_flag_of_create() {
        let both = &["--memory", "64", "--disk", "git-repo:64"][..];
        for (asked, others) in [
            (both, &["--resident"][..]),
            (both, &["--resident", "--size", "m"][..]),
            (both, &["--plan", "p", "--turn", "T01"][..]),
            (both, &["--board", B, "--epic", "7", "--turn", "T01"][..]),
            (
                both,
                &["--platform", "windows/amd64", "--size", "xl", "--gpu", "l4"][..],
            ),
            (both, &["--label", "0606", "--ttl", "8h", "--wait"][..]),
            (&both[2..], &["--class", "c"][..]),
        ] {
            for rest in [[asked, others].concat(), [others, asked].concat()] {
                let c = command_of_line(&create(&rest));
                let count = |name: &str| c.flags.iter().filter(|(n, _)| n == name).count();
                assert_eq!(count("disk"), 1, "{rest:?}");
                assert_eq!(count("memory"), asked.len() / 2 - 1, "{rest:?}");
                let fast =
                    command_of_line(&create(&[&rest[..], &["--EPHEMERAL-LOCAL-NVME"]].concat()));
                assert_eq!(fast.flags.last().unwrap().0, "ephemeral-local-nvme");
                assert_eq!(&fast.flags[..c.flags.len()], &c.flags[..]);
            }
        }
    }

    /// `--memory` with `--class`, in either order, is usage on `class`, whatever their values, and stands
    /// where its later flag does.
    #[test]
    fn class_with_memory_is_usage_for_class_in_either_order() {
        for rest in [
            &["--class", "c", "--memory", "64"][..],
            &["--MEMORY=64", "--CLASS=m"][..],
            &["--memory", "x", "--size", "2xl", "--class", "x"][..],
            &["--class", "c", "--memory", "64", "--bogus"][..],
            &["--class", "c", "--memory", "64", "--gpu", "l4"][..],
        ] {
            let e = usage_of_line(&create(rest));
            assert_eq!(e.code, ErrorCode::Usage, "{rest:?}");
            assert_eq!(
                message_and_field(&e),
                (CLASS_MEMORY, Some("class")),
                "{rest:?}"
            );
        }
        // Two pairs that end at one flag report the one whose earlier flag stands first.
        let e = usage_of_line(&create(&["--gpu", "l4", "--memory", "64", "--class", "c"]));
        assert_eq!(message_and_field(&e), (CLASS_GPU, Some("class")));
        let e = usage_of_line(&create(&["--memory", "64", "--gpu", "l4", "--class", "c"]));
        assert_eq!(message_and_field(&e), (CLASS_MEMORY, Some("class")));
    }

    /// A `--disk` MAY be given up to four times, kept in line order; a fifth with a value is usage on
    /// `disk`, where it stands, and one with no value or an empty one is that first.
    #[test]
    fn disk_is_given_up_to_four_times_and_a_fifth_is_usage_for_disk() {
        let four = ["--disk=a", "--disk=b", "--DISK=a", "--disk=c"];
        let c = command_of_line(&create(&four));
        let given: Vec<_> = c.flags.iter().filter(|(n, _)| n == "disk").collect();
        assert_eq!(
            given
                .iter()
                .map(|(_, v)| v.to_str().unwrap())
                .collect::<Vec<_>>(),
            ["a", "b", "a", "c"]
        );
        for (fifth, message) in [
            (&["--disk", "e"][..], FIVE_DISKS),
            (&["--disk=e", "--disk=f"][..], FIVE_DISKS),
            (&["--disk=e", "--bogus"][..], FIVE_DISKS),
            (
                &["--disk"][..],
                "Option --disk needs a value. Run 'agentspace lease create --help'.",
            ),
            (
                &["--disk="][..],
                "Option --disk has an empty value. Run 'agentspace lease create --help'.",
            ),
        ] {
            let e = usage_of_line(&create(&[&four[..], fifth].concat()));
            assert_eq!(e.code, ErrorCode::Usage, "{fifth:?}");
            assert_eq!(message_and_field(&e), (message, Some("disk")), "{fifth:?}");
        }
    }

    /// `--memory` given twice, and either with no value or an empty one, are the ordinary usage errors.
    #[test]
    fn memory_and_disk_with_no_value_or_an_empty_one_and_memory_twice_are_usage() {
        for name in ["memory", "disk"] {
            let flag = format!("--{name}");
            let needs =
                format!("Option --{name} needs a value. Run 'agentspace lease create --help'.");
            let empty = format!(
                "Option --{name} has an empty value. Run 'agentspace lease create --help'."
            );
            for (rest, message) in [
                (&[flag.as_str()][..], &needs),
                (&[flag.as_str(), "--wait"][..], &needs),
                (&[flag.as_str(), ""][..], &empty),
            ] {
                let e = usage_of_line(&create(rest));
                assert_eq!(message_and_field(&e), (message.as_str(), Some(name)));
            }
        }
        let e = usage_of_line(&create(&["--memory", "64", "--MEMORY=64"]));
        assert_eq!(
            message_and_field(&e),
            (
                "Option --memory is given twice. Give it once.",
                Some("memory")
            )
        );
    }

    /// Both are `create`'s alone: an unknown option on every other subcommand, with no `field`.
    #[test]
    fn memory_and_disk_are_unknown_options_on_every_other_subcommand() {
        for flag in ["--memory", "--disk"] {
            for (words, sub) in [
                (&["lease", "get", "x"][..], "lease get"),
                (&["lease", "renew", "x"][..], "lease renew"),
                (&["lease", "touch", "x"][..], "lease touch"),
                (&["lease", "release", "x"][..], "lease release"),
                (&["lease", "list"][..], "lease list"),
                (&["project", "create", "x"][..], "project create"),
            ] {
                let e = usage_of(&[words, &[flag, "64"]].concat());
                assert_eq!(
                    message_and_field(&e),
                    (
                        format!(
                            "Unknown option '{flag}' for agentspace {sub}. Run 'agentspace {sub} \
                             --help'."
                        )
                        .as_str(),
                        None
                    )
                );
            }
            assert_eq!(
                run(&["lease", "create", flag, "-h"]),
                Parsed::Help(help::CREATE, Some(Sub::Create))
            );
        }
    }

    /// `--size 2xl` and `--size 4xl` in any case and with spaces around them are kept as given, and
    /// normalize to `2xl` and `4xl` (D193; D206 G4d); neither is a size a resident lease takes, so
    /// `--resident` beside one is refused as beside `xl`.
    #[test]
    fn size_2xl_and_4xl_normalize_and_are_no_resident_size() {
        for (given, size) in [
            ("2xl", "2xl"),
            (" 2XL ", "2xl"),
            ("2Xl", "2xl"),
            ("4xl", "4xl"),
            (" 4XL ", "4xl"),
        ] {
            let c = command_of_line(&create(&["--size", given]));
            assert!(
                c.flags
                    .contains(&("size".to_owned(), OsString::from(given))),
                "{given:?}: {:?}",
                c.flags
            );
            assert_eq!(
                agentspace_values::size(given).ok().as_deref(),
                Some(size),
                "{given:?}"
            );
            assert!(!resident_takes(&OsString::from(given)), "{given:?}");
        }
    }

    /// `--resident` with a `--size` that is not `xs` or `m` once normalized, a value that is no size
    /// at all included, is usage on `resident` in either order, placed as a pair, its message
    /// quoting the size as given (pin P3). (plant p23-resident-pairs)
    #[test]
    fn resident_with_a_size_other_than_xs_or_m_is_usage_for_resident() {
        for (size, quoted) in [
            ("l", "'l'"),
            ("xl", "'xl'"),
            ("2xl", "'2xl'"),
            ("4xl", "'4xl'"),
            (" 2XL ", "' 2XL '"),
            ("s", "'s'"),
            ("S", "'S'"),
            (" L ", "' L '"),
            ("xxl", "'xxl'"),
            ("huge-size", "'huge-size'"),
            ("x s", "'x s'"),
        ] {
            for rest in [
                vec!["--resident", "--size", size],
                vec!["--size", size, "--resident"],
            ] {
                let e = usage_of_line(&create(&rest));
                assert_eq!(e.code, ErrorCode::Usage, "{rest:?}");
                assert_eq!(
                    message_and_field(&e),
                    (res_size(quoted).as_str(), Some("resident")),
                    "{rest:?}"
                );
            }
        }
        let e = usage_of_line(&create(&["--resident", "--size=l", "--bogus"]));
        assert_eq!(
            message_and_field(&e),
            (res_size("'l'").as_str(), Some("resident"))
        );
    }

    /// No plant is named for it: `xs` and `m`, in any case and with whitespace
    /// around them, go with `--resident` in either order, and an empty `--size` is reported as
    /// that (pin P3).
    #[test]
    fn resident_takes_xs_or_m_in_any_spelling_and_an_empty_size_is_that() {
        for size in ["xs", "m", "XS", " M ", "\u{3000}xS"] {
            for rest in [
                vec!["--resident", "--size", size],
                vec!["--size", size, "--resident"],
            ] {
                let c = command_of_line(&create(&rest));
                assert!(has_resident(&c), "{rest:?}");
            }
        }
        let e = usage_of_line(&create(&["--resident", "--size="]));
        assert_eq!(
            message_and_field(&e),
            (
                "Option --size has an empty value. Run 'agentspace lease create --help'.",
                Some("size")
            )
        );
    }

    #[cfg(unix)]
    #[test]
    fn arguments_that_are_not_unicode_are_read_as_written() {
        use std::os::unix::ffi::OsStringExt;
        let bad = OsString::from_vec(vec![0xff, b'x']);
        let line = vec![OsString::from("lease"), OsString::from("get"), bad.clone()];
        match parse(&line) {
            Parsed::Command(c) => assert_eq!(c.id, Some(bad.clone())),
            other => panic!("{other:?}"),
        }
        match parse(&[bad]) {
            Parsed::Error(e) => assert_eq!(
                e.message,
                "Unknown command '\\udcffx'. Run 'agentspace --help' for the commands."
            ),
            other => panic!("{other:?}"),
        }
    }
}
