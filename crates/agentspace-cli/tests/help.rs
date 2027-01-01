//! The help blocks, byte for byte, and where help is asked for (lease-api.md, Commands and
//! Command lines, "Which error is reported", rule 1).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. The blocks are read from
//! docs/lease-api.md at test time (D38), so a change to the doc and to the program MUST go together.

mod common;

use common::*;

#[test]
fn the_doc_holds_all_help_blocks_and_they_are_read_whole() {
    let blocks = help_blocks();
    let names: Vec<&str> = blocks.keys().map(String::as_str).collect();
    let mut want: Vec<&str> = LEVELS.iter().map(|(name, _)| *name).collect();
    want.sort_unstable();
    assert_eq!(names, want, "The levels found in docs/lease-api.md");
    for (name, block) in &blocks {
        assert!(
            block.ends_with('\n'),
            "{name}: every line ends in a line feed"
        );
        for (i, line) in block.lines().enumerate() {
            assert!(
                line.chars().count() <= 80,
                "{name}: line {} exceeds 80 columns",
                i + 1
            );
            assert!(
                !line.to_ascii_lowercase().contains("from v1."),
                "{name}: stale release note"
            );
        }
        assert!(block.contains("Example"), "{name}: missing example");
        assert!(!block.contains('\r'), "{name}: no carriage return");
        assert!(
            !block.contains("\n\n\n"),
            "{name}: the block ends where its fence does"
        );
        assert!(
            block.lines().count() >= 4,
            "{name}: the block is not truncated"
        );
    }
    // The pattern MUST be able to find something (Terry's rule on audits): spot-check known lines.
    assert!(blocks["agentspace"].starts_with("Usage: agentspace <command> [<subcommand>]"));
    assert!(
        blocks["agentspace lease create"].contains("\n  -h, --help            Print this help")
    );
    assert!(
        blocks["agentspace lease list"]
            .ends_with("unsatisfiable.\n  -h, --help        Print this help and exit\n")
    );
}

fn check_help(line: &[&str], level: &str) -> Option<String> {
    let line = args(line);
    let run = run_bin(&line);
    let mut p = help_problems(&run, level);
    let code = in_process(&line);
    if code != 0 {
        p.push(format!("In process: exit {code}, not 0"));
    }
    if p.is_empty() {
        None
    } else {
        Some(format!("{}: {}", show(&line), p.join("; ")))
    }
}

fn assert_all(failures: Vec<Option<String>>) {
    let failures: Vec<String> = failures.into_iter().flatten().collect();
    assert!(failures.is_empty(), "\n{}\n", failures.join("\n"));
}

#[test]
fn every_level_prints_its_block_for_dash_h_and_dash_dash_help() {
    let mut failures = Vec::new();
    for (level, words) in LEVELS {
        for flag in ["--help", "-h", "-H", "--HELP", "--Help"] {
            let mut line: Vec<&str> = words.to_vec();
            line.push(flag);
            failures.push(check_help(&line, level));
        }
    }
    assert_all(failures);
}

#[test]
fn help_is_found_whatever_case_the_command_and_subcommand_are_in() {
    assert_all(vec![
        check_help(&["Lease", "-h"], "agentspace lease"),
        check_help(&["LEASE", "--help"], "agentspace lease"),
        check_help(&["lease", "CREATE", "--help"], "agentspace lease create"),
        check_help(&["LEASE", "CREATE", "-H"], "agentspace lease create"),
        check_help(&["Lease", "Get", "-h"], "agentspace lease get"),
        check_help(&["lease", "reNew", "--help"], "agentspace lease renew"),
        check_help(&["lease", "RELEASE", "--help"], "agentspace lease release"),
        check_help(&["lease", "Touch", "-h"], "agentspace lease touch"),
        check_help(&["lease", "List", "--help"], "agentspace lease list"),
        check_help(&["LeAsE", "Resize", "-H"], "agentspace lease resize"),
        check_help(&["SSH", "--HELP"], "agentspace ssh"),
        check_help(&["PROJECT", "-H"], "agentspace project"),
        check_help(&["Project", "Create", "-h"], "agentspace project create"),
    ]);
}

#[test]
fn help_in_a_flags_value_position_is_a_request_for_help() {
    assert_all(vec![
        check_help(
            &["lease", "create", "--ttl", "--help"],
            "agentspace lease create",
        ),
        check_help(
            &["lease", "create", "--ttl", "-H"],
            "agentspace lease create",
        ),
        check_help(
            &["lease", "create", "--ttl", "-h"],
            "agentspace lease create",
        ),
        check_help(
            &[
                "lease",
                "create",
                "--host",
                "architect",
                "--project",
                "--HELP",
            ],
            "agentspace lease create",
        ),
        check_help(
            &["lease", "renew", ID, "--ttl", "-H"],
            "agentspace lease renew",
        ),
        check_help(
            &["lease", "renew", "--ttl", "--help", ID],
            "agentspace lease renew",
        ),
        check_help(
            &["lease", "list", "--state", "ready", "--state", "--HELP"],
            "agentspace lease list",
        ),
        check_help(
            &["lease", "list", "--project", "-h"],
            "agentspace lease list",
        ),
        check_help(
            &["project", "create", "demo", "--platform", "-h"],
            "agentspace project create",
        ),
    ]);
}

#[test]
fn help_wins_over_every_other_error_and_nothing_else_is_done() {
    assert_all(vec![
        // A bad value after it is never checked.
        check_help(
            &["lease", "create", "--help", "--ttl", "99d"],
            "agentspace lease create",
        ),
        // An unknown option, and a flag with no value, before it.
        check_help(
            &["lease", "create", "--bogus", "--project", "-h"],
            "agentspace lease create",
        ),
        // A flag given twice before it.
        check_help(
            &[
                "lease",
                "create",
                "--host",
                "architect",
                "--project",
                "x",
                "--project",
                "y",
                "--help",
            ],
            "agentspace lease create",
        ),
        // An unexpected second ID before it.
        check_help(&["lease", "get", ID, ID, "--help"], "agentspace lease get"),
        check_help(
            &["lease", "get", ID, "--ttl", "8h", "-h"],
            "agentspace lease get",
        ),
        check_help(&["lease", "get", "--ttl", "--help"], "agentspace lease get"),
        check_help(
            &["lease", "release", ID, "extra", "--help"],
            "agentspace lease release",
        ),
        // A missing project or ID.
        check_help(&["lease", "create", "-h"], "agentspace lease create"),
        check_help(&["lease", "get", "--HELP"], "agentspace lease get"),
        // Unknown options at the lease and top levels.
        check_help(&["Lease", "--bogus", "--Help"], "agentspace lease"),
        check_help(&["--bogus", "--help"], "agentspace"),
        check_help(&["--bogus", "-h"], "agentspace"),
        check_help(&["-", "--help"], "agentspace"),
        check_help(&["--", "--help"], "agentspace"),
        check_help(&["--help=yes", "--help"], "agentspace"),
        check_help(&["--help", "--help=yes"], "agentspace"),
    ]);
}

#[test]
fn help_prints_the_level_reached_so_far() {
    assert_all(vec![
        check_help(&["--help", "lease"], "agentspace"),
        check_help(&["-h", "lease", "create"], "agentspace"),
        check_help(&["lease", "--help", "create"], "agentspace lease"),
        check_help(&["project", "--help", "create"], "agentspace project"),
        check_help(
            &["lease", "-H", "create", "--ttl", "99d"],
            "agentspace lease",
        ),
        check_help(
            &["lease", "create", "--help", "extra"],
            "agentspace lease create",
        ),
    ]);
}

#[test]
fn help_before_an_unknown_command_or_subcommand_prints_help() {
    assert_all(vec![
        check_help(&["--help", "frob"], "agentspace"),
        check_help(&["-h", "frob"], "agentspace"),
        check_help(&["lease", "--help", "frob"], "agentspace lease"),
        check_help(&["lease", "-h", "frob", "--bogus"], "agentspace lease"),
        check_help(&["--bogus", "--help", "frob"], "agentspace"),
    ]);
}

#[test]
fn help_after_an_unknown_command_or_subcommand_is_never_read() {
    check_usage_cases(vec![
        case(&["frob", "--help"], None, &msg_unknown_command("frob")),
        case(&["frob", "-h"], None, &msg_unknown_command("frob")),
        case(
            &["--bogus", "frob", "--help"],
            None,
            &msg_unknown_command("frob"),
        ),
        case(
            &["lease", "frob", "--help"],
            None,
            &msg_unknown_subcommand("frob"),
        ),
        case(
            &["lease", "frob", "-H"],
            None,
            &msg_unknown_subcommand("frob"),
        ),
        case(
            &["lease", "--bogus", "frob", "--help"],
            None,
            &msg_unknown_subcommand("frob"),
        ),
    ]);
}

#[test]
fn an_equals_form_makes_help_a_value_and_not_a_request_for_help() {
    // The line has no usage error, so it reaches the command, which checks the value `--help` or
    // `-h` as a TTL or a project name and refuses it: `invalid_value`, never help (exit 0).
    for flag in ["--ttl=--help", "--ttl=-h", "--ttl=-H", "--TTL=--HELP"] {
        let line = args(&[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "x",
            flag,
        ]);
        let run = run_bin(&line);
        let p = failure_problems(&run, "invalid_value", Some("ttl"), None);
        assert!(p.is_empty(), "{}: {}", show(&line), p.join("; "));
        assert_eq!(in_process(&line), 2, "{} in process", show(&line));
    }
    let line = args(&["lease", "list", "--project=--help"]);
    let run = run_bin(&line);
    let p = failure_problems(&run, "invalid_value", Some("project"), None);
    assert!(p.is_empty(), "{}: {}", show(&line), p.join("; "));
    assert_eq!(in_process(&line), 2, "{} in process", show(&line));
}

#[test]
fn help_is_not_a_request_when_it_only_looks_like_one() {
    // Anything else that starts with `-` is an unknown option, `--help=yes` and `-help` among them.
    check_usage_cases(vec![
        case(&["--help=yes"], None, &msg_unknown_option_top("--help=yes")),
        case(&["-help"], None, &msg_unknown_option_top("-help")),
        case(&["-hh"], None, &msg_unknown_option_top("-hh")),
        case(&["-h=1"], None, &msg_unknown_option_top("-h=1")),
        case(&["--h"], None, &msg_unknown_option_top("--h")),
        case(
            &["lease", "--help=yes"],
            None,
            &msg_unknown_option_lease("--help=yes"),
        ),
        case(
            &[
                "lease",
                "create",
                "--host",
                "architect",
                "--project",
                "x",
                "--help=yes",
            ],
            None,
            &msg_unknown_option_sub("--help=yes", "create"),
        ),
    ]);
}

#[test]
fn lease_release_help_says_it_ends_connections_and_is_the_docs_block_byte_for_byte() {
    // docs/lease-api.md, "agentspace lease release": from v0.08 the release ends this computer's ssh
    // connections to the lease (D59, #0064). The lines are spot-checked first, so that the block
    // read from the doc is known to be the release's and not another level's, and the old line that
    // said open connections were not closed is known to be gone.
    let blocks = help_blocks();
    let block = &blocks["agentspace lease release"];
    for line in [
        "A pending lease has no connections to end. Release ends laptop SSH clients\nusing this lease's alias.",
        "Connections from other computers can continue until the stop.",
        "Release removes the local key, certificate and alias.",
        "Repeating release on a\nreleased or unsatisfiable lease preserves its record.",
    ] {
        assert!(block.contains(line), "The doc's block lacks a line");
    }
    assert!(
        !block.contains("Connections already open are not closed."),
        "The doc's block still says open connections are not closed"
    );
    for flag in ["-h", "--help"] {
        let run = run_str(&["lease", "release", flag]);
        let problems = help_problems(&run, "agentspace lease release");
        assert!(problems.is_empty(), "lease release {flag}: {problems:?}");
        assert_eq!(run.stdout, block.as_bytes());
    }
}

#[test]
fn help_prints_lf_line_endings_only() {
    for (level, words) in LEVELS {
        let mut line: Vec<&str> = words.to_vec();
        line.push("--help");
        let run = run_str(&line);
        assert!(!run.stdout.contains(&b'\r'), "{level}: no carriage return");
        assert!(run.stdout.ends_with(b"\n"), "{level}: ends in a line feed");
        assert!(
            !run.stdout.starts_with(&[0xEF, 0xBB, 0xBF]),
            "{level}: no byte order mark"
        );
        assert!(std::str::from_utf8(&run.stdout).is_ok(), "{level}: UTF-8");
    }
}

/// Selected lines from the contract, independent of both the help and its copy.
/// A change to both MUST NOT quietly lose an option or change a limit.
const CREATE_HELP_PARTS: &[&[&str]] = &[
    &[
        "  --platform <os/arch>  Default linux/arm64. Also linux/amd64 or windows/amd64.",
        "                        Also aarch64 or arm64/v8 for arm64 and x86_64 or",
        "                        x86-64 for amd64.",
    ],
    &[
        "  --profile <name>      Default agent-linux on Linux, agent-windows on Windows.",
        "                        Accepts name or name@version, a positive version.",
        "                        Names take 1 to 64 letters, digits or interior hyphens.",
        "                        Only the defaults without a version can be met.",
    ],
    &[
        "  --size <size>         Minimum allocation. A plan can take its place.",
        "  --memory <GiB>        Minimum whole GiB, 1 to 65536, without a unit.",
        "                        Cannot be combined with --class.",
    ],
    &[
        "  Size                  xs     s     m     l    xl    2xl    4xl",
        "  vCPUs                  2     2     4     8    16     32     64",
        "  Linux GiB              4     4     8    16    32     64    128",
        "  Windows GiB            -     -     -    32    64     64    128",
        "  Maximum GiB           16    16    32    64   128    256    512",
    ],
    &[
        "  The default is xs on Linux and l on Windows, xl with a GPU or a Windows",
        "  resident lease, and 2xl with class c. CPU, memory and disk figures are",
    ],
    &[
        "  --plan <file>         JSON turns, stories and subagents, up to 262144 bytes.",
        "                        A host sends its local file. A plan excludes --size,",
        "                        --gpu, --class and --resident.",
    ],
    &[
        "  A plan counts agents at once including the lead. Up to 2 gives s, 3 to 12",
        "  gives m, 13 to 28 gives l and 29 to 32 gives xl, with at least l on Windows.",
        "  More gives plan_too_large. Only --size selects 2xl or 4xl. A plan also",
        "  asks for 4 GiB plus 1 per agent, raised to 16 GiB for 3 or 4 agents.",
        "  The larger of that figure and --memory counts.",
    ],
    &["Usage: agentspace lease create [--project <name>] --host <name> [options]"],
    &[
        "  --gpu <model>         One l4 or l40s. At xl, 2xl and 4xl, l4 has 64, 128",
        "                        and 256 GiB. The l40s has 128, 256 and 512 GiB. A lease",
        "                        needing a GPU MUST name it each time. Excludes",
        "                        --class, plans and --resident.",
    ],
    &["A GPU, l4 or l40s, is met on windows/amd64 alone, at xl, 2xl and 4xl."],
    &[
        "  --class <class>       A memory minimum of 2 (c), 4 (m) or 8 (r) GiB per",
        "                        vCPU. Excludes --memory, --gpu, plans and --resident.",
    ],
    &[
        "A class, c, m or r, is met on windows/amd64 alone: c at 2xl and 4xl, and",
        "m and r at l, xl, 2xl and 4xl. See agentspace guide windows.",
    ],
    &[
        "  --disk <name>:<GiB>   One disk per flag, up to four distinct disks per host.",
        "                        Linux takes 32 to 512 GiB at /data/<name>. Windows",
        "                        takes D to G and 32 to 16384 GiB, as in D:128.",
        "                        There MUST be no space after the colon.",
        "    --disk <name>:from=<id>",
        "    --disk <name>:<GiB>,from=<id>",
        "                        Start a new disk from a completed copy at its own",
        "                        size or larger. Unknown and other projects' copies",
        "                        both give invalid_value for disk, exit 2.",
        "                        See agentspace copy list --help.",
    ],
    &[
        "  --ephemeral-local-nvme Local NVMe for disposable builds and caches. Takes no",
        "                        value. Works on all platforms with plans, resident",
        "                        leases, data disks, memory and Windows GPU hosts.",
    ],
    &[
        "  --label <text>        An agent SHOULD name its ticket or give one keyword.",
        "                        A ticket has 1 to 6 digits and MAY have a suffix,",
        "                        as in 0123-tests. Digits alone SHOULD be used for",
        "                        #0123 since an unquoted hash starts a shell comment.",
        "                        A keyword has 1 to 40 ASCII letters, digits, dots,",
        "                        underscores or hyphens, starting with a letter.",
    ],
    &[
        "  --for <project>       A throwaway host SHOULD name the project it serves.",
        "                        Same syntax as --project. Display only, no lookup.",
    ],
    &[
        "  --resident            A long-lived session, default 24h. Linux takes xs",
        "                        for a session that builds nothing, or m. On Windows",
        "                        the caller MUST omit --size and give --yes for xl.",
        "                        Excludes plans, --gpu and --class. Proof of life",
        "                        still applies.",
    ],
    &[
        "  A request SHOULD name the platform and size or plan. Defaults MAY change.",
        "  A caller that needs a particular machine MUST name what it needs.",
        "  Omitting either requires consent, even for --resident. An unattended",
        "  caller MUST supply both or give --yes. A console can wait forever for",
        "  consent. Without a console or consent the command exits 2.",
    ],
    &[
        "  Stderr reports the parsed request and, when known, whether the host is",
        "  new or existing. A script reading an error as JSON MUST take the last",
        "  stderr line or use --quiet. Early errors can appear alone.",
    ],
    &[
        "  --wait                Poll for up to 30 minutes as lease get does.",
        "  -y, --yes             Accept omitted values without a prompt.",
        "  -f, --force           Same as --yes.",
        "  -q, --quiet           Omit the request summary. Errors and prompts remain.",
        "  -h, --help            Print this help and exit",
    ],
];

#[test]
fn create_help_holds_its_options_and_limits_byte_for_byte() {
    let run = run_str(&["lease", "create", "--help"]);
    assert_eq!(run.status, Some(0));
    let text = String::from_utf8(run.stdout).expect("Help is UTF-8");
    for part in CREATE_HELP_PARTS {
        let want = format!("{}\n", part.join("\n"));
        assert!(
            text.contains(&want),
            "The help lacks this part, byte for byte: {want:?}"
        );
    }
    // The parts that were replaced are gone.
    for old in [
        "Default linux/arm64. Also accepts aarch64 for arm64.\n",
        "Default agent-linux. Accepts name or name@version.\n",
        "In v2 only linux/arm64, agent-linux and the sizes s, m, l and xl can be met.",
        // v0.12's, replaced in v1.0 (D131).
        "One of s, m, l or xl: at least 2, 4, 8 or 16 vCPUs,",
        "with 4 GiB of memory for each.",
        "windows/amd64 with agent-windows, and the sizes s, m, l and xl on each.\n",
        // v1.0's to v1.12's, replaced in v1.13 (D193).
        "One of xs, s, m, l or xl:",
        "the sizes s, m, l and xl on each",
        // The `--plan` row's second line before R7.
        "                        subagents. Picks the smallest size that holds its busiest turn.\n",
        // v1.0's, replaced in v1.2 by contract v3 (D138 R3, ruled for #0352).
        "In v2 only these can be met:",
        // v1.2's usage line, replaced in v1.15 (D206 G1).
        "                               [--turn <name>] [--ttl <duration>] [--resident] [--wait]\n",
        // v1.15's before a Windows host had at least 64 GiB of memory (D206 G4b).
        "xs is for linux",
        "size m or larger",
        "the sizes s, m, l, xl and 2xl on each",
        "at m, l, xl and 2xl.",
        // v1.15's before `--class` (D206 G4c).
        "[--gpu <model>]",
        "or xl on windows/amd64 or with --gpu",
        // v1.13's to v1.15's before `4xl` (D206 G4d).
        "xl or 2xl",
        "xl and 2xl",
        // v1.15's before `--memory` and `--disk` (D217).
        "[--turn <name>]\n                               [--label <text>]",
        // v1.19's before `--for` (D248).
        "[--label <text>] [--ttl <duration>]",
        "kept as #0553, or a keyword",
        // v1.15's before class `r` and the Windows sizes' own minimums (D206 G4f).
        "or with --class c 64 GiB",
        "How much memory each vCPU has",
        // v1.19's before the smallest sizes (D249 W1, W3).
        "Default m,",
        "at least 64 GiB of memory",
        "takes xl, 2xl and 4xl",
        "or xl on windows/amd64",
        "c or m",
    ] {
        assert!(!text.contains(old), "The help still holds {old:?}");
    }
    assert!(!text.contains("iops=") && !text.contains("mbps="));
}
