//! The ten help blocks, byte for byte, and where help is asked for (lease-api.md, Commands and
//! Command lines, "Which error is reported", rule 1).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. The blocks are read from
//! docs/lease-api.md at test time (D38), so a change to the doc and to the program MUST go together.

mod common;

use common::*;

#[test]
fn the_doc_holds_ten_help_blocks_and_they_are_read_whole() {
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
        "Ends this computer's ssh connections to the lease, then deletes the lease's local key,\n",
        "certificate and host alias. A pending lease has no connections to end.\n",
        "Connections made from other computers are not ended.\n",
        "Releasing a released or unsatisfiable lease again keeps its record and exits 0.\n",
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

/// The parts of `create`'s help that changed in v0.12 (D93; pin P24), in v1.0 (D131: `xs`) and in
/// v1.15 (D206 G1, G4c and G4f: `--gpu` and `--class`; D210 Y9: `--label`) and in v1.16 (D217, D218 G9:
/// `--memory` and `--disk`) and in v1.17 (D230 X3: a disk has a size alone) and in v1.20 (D248: `--for`,
/// and a word behind a label's ticket; D249: the smallest sizes, and the switches that say yes and that leave
/// the line out), written out from the text pins, not read from the doc, so that a doc and a program that drifted together would still be caught. Each
/// is its lines, joined with a line feed.
const CREATE_HELP_PARTS: [&[&str]; 8] = [
    &[
        "Usage: agentspace lease create --project <name> --host <name>",
        "                               [--platform <os/arch>] [--profile <name>]",
        "                               [--size <size> | --plan <file> | --board <id> --epic <ticket>]",
        "                               [--gpu <model> | --class <class>] [--turn <name>]",
        "                               [--memory <GiB>] [--disk <name>:<GiB>]... [--fast-scratch]",
        "                               [--for <project>] [--label <text>]",
        "                               [--ttl <duration>] [--resident] [--wait]",
        "                               [--yes | --force] [--quiet]",
        "",
        "Requests a lease for one agent of a project, and prints it as JSON.",
        "Says on stderr how it parsed the request, before it does anything else.",
        "With no --platform, or no --size and no plan, it then asks whether to go on. Where nobody",
        "can answer it makes no lease and says so: name what you need, or give --yes.",
    ],
    &[
        "  --platform <os/arch>  Default linux/arm64. Also accepts aarch64 for arm64,",
        "                        and x86_64 for amd64.",
    ],
    &[
        "  --profile <name>      Default agent-linux, or agent-windows on windows/amd64.",
        "                        Accepts name or name@version.",
    ],
    &[
        // The smallest size is what a lease that names none gets (D249 W3).
        "  --size <size>         Default the smallest: xs, or l on windows/amd64, xl with --gpu",
        // The largest size on every platform is 4xl (D206 G4d).
        "                        and 2xl with --class c. One of xs, s, m, l, xl, 2xl or 4xl: at",
        // A Linux size's own memory is a C type's (D217 M1).
        "                        least 2, 2, 4, 8, 16, 32 or 64 vCPUs and 4, 4, 8, 16, 32, 64 or",
        // The Windows sizes' own minimums (D206 G4f; D249 W1), and what asks for more memory (D217 M2).
        "                        128 GiB. windows/amd64 takes l, xl, 2xl and 4xl alone, with at",
        "                        least 32, 64, 64 or 128 GiB. A size is a minimum; --memory asks",
        "                        for more memory.",
        "  --gpu <model>         A GPU for the lease: l4 or l40s. Needs --platform windows/amd64",
        "                        and size xl, 2xl or 4xl. Not with --plan, --board, --epic or",
        "                        --resident.",
        "  --class <class>       The memory the lease asks for, at the least: c, 64 GiB at 2xl or",
        "                        128 at 4xl; m, 32, 64, 128 or 256 at l, xl, 2xl or 4xl; r, 64,",
        "                        128, 256 or 512. With none, the size's own minimum. Needs",
        "                        --platform windows/amd64, and c needs size 2xl or 4xl. Not with",
        "                        --gpu, --plan, --board, --epic or --resident.",
        // The most a size can have, and a plan's own (D217 M3, M4).
        "  --memory <GiB>        The memory the lease asks for, at the least: 1 to 65536, as in 64.",
        "                        With none, the size's own minimum. The most a size can have is",
        "                        16 GiB at xs and s, then 32, 64, 128, 256 and 512, or half of",
        "                        it with an l4. A plan asks for its own, and the larger counts.",
        "                        Not with --class.",
        // When the lease is ready, and that a disk outlives it (D217 K3, K4).
        "  --disk <name>:<GiB>   A disk for the lease, as in agentspace-git-repo:128. Repeat it",
        "                        for up to 4 disks. The name is two words or more, with",
        "                        hyphens, that say what is on it or which ticket it is for. On",
        "                        Windows it is a letter, D to G, as in D:128. From 32 to 512 GiB,",
        "                        or to 16384 on Windows. A disk has a size alone. The lease is",
        "                        ready only once each disk is on its host, at /data/<name> on",
        "                        Linux. A disk stays when the lease ends, for the next one that",
        "                        names it.",
        "  --fast-scratch        A fast scratch disk at /data/fast-scratch on Linux or S: on",
        "                        Windows. It is empty at every start of the host. Keep only",
        "                        files you can make again there. Its size depends on the host.",
        // The `--plan` row of the architect's ruling R7 (D131's floor of `m` for 3 or more agents).
        "  --plan <file>         Size the lease for a plan: a JSON file of turns, stories and",
        "                        subagents. Picks the smallest size that holds its busiest turn,",
        "                        and at least m from 3 agents, or l on windows/amd64. Not with",
        "                        --size.",
    ],
    &[
        "                        Needs --plan or --epic.",
        "  --for <project>       The project the lease's host is for, which its host's name in the",
        "                        console shows in place of --project. For a throwaway host, whose",
        "                        own project is a name made up for it. It is not looked up.",
        "  --label <text>        What the lease is for, which its host's name in the console shows:",
        "                        a ticket, as in 0553, kept as #0553, alone or with a word behind",
        "                        it, as in 0553-tests, or a keyword of up to 40 letters, digits,",
        "                        '.', '_' and '-' that starts with a letter, as in security_test.",
        "                        Unquoted, a shell reads #0553 as a comment.",
        "  --ttl <duration>      Default 8h, or with a plan, its turn's budget and half again.",
    ],
    &[
        "  --resident            A long-lived lease, such as an architect's between turns.",
        "                        Size xs by default, or m. On windows/amd64 it is xl: give no",
        "                        --size. TTL 24h by default.",
    ],
    &[
        "  -y, --yes             Take the request as it is parsed, and ask nothing. What is taken",
        "                        for a size or a platform left out MAY change with any version.",
        "  -f, --force           The same as --yes.",
        "  -q, --quiet           Leave out the line that says how the request was parsed. It is no",
        "                        yes: a line with no --platform or no --size needs one beside it.",
        "  -h, --help            Print this help and exit",
    ],
    &[
        "In v3 only these can be met: linux/arm64 and linux/amd64 with agent-linux, at",
        "the sizes xs, s, m, l, xl, 2xl and 4xl, and windows/amd64 with agent-windows, at",
        "l, xl, 2xl and 4xl, since every Windows host has at least 32 GiB of memory.",
        "A GPU, l4 or l40s, is met on windows/amd64 alone, at xl, 2xl and 4xl.",
        "A class, c, m or r, is met on windows/amd64 alone: c at 2xl and 4xl, and m and",
        "r at l, xl, 2xl and 4xl.",
        "Any other well-formed value gives an unsatisfiable lease, never a substitute.",
        "So does a plan whose busiest turn, or the turn --turn names, no size holds.",
    ],
];

#[test]
fn create_help_holds_the_v0_12_v1_0_v1_13_v1_15_and_v1_16_parts_byte_for_byte() {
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
    assert!(text.ends_with("no size holds.\n"));
}
