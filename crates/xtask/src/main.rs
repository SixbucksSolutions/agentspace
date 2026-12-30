//! `cargo xtask dist`: the build output folder (docs/operator.md, "The install folder").
//! `cargo xtask anchors`: the tracked Markdown's fragment links (D141 A7).
//! `cargo xtask decisions`: the index of the decisions against the decisions (#0687).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing.

#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "A person or a script starts it in the repository and reads what it says there"
)]

use std::fmt::Display;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use xtask::{PROGRAMS, Request, anchors, decisions, parse_args, write_dist};

fn main() -> ExitCode {
    match parse_args(std::env::args().skip(1)) {
        Ok(Request::Help) => {
            print!("{}", xtask::USAGE);
            ExitCode::SUCCESS
        }
        Ok(Request::Dist { release }) => dist(release),
        Ok(Request::Anchors) => check_anchors(),
        Ok(Request::Decisions) => check_decisions(),
        Err(message) => {
            eprintln!("xtask: {message}");
            eprint!("{}", xtask::USAGE);
            ExitCode::from(2)
        }
    }
}

/// The workspace's root: two folders above this crate's own.
fn workspace_root() -> Option<PathBuf> {
    let manifest = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    manifest.parent()?.parent().map(Path::to_path_buf)
}

fn dist(release: bool) -> ExitCode {
    let Some(root) = workspace_root() else {
        eprintln!("xtask: The workspace's folder was not found.");
        return ExitCode::FAILURE;
    };
    let target_dir = root.join("target");
    let profile = xtask::choose_profile(release);
    for program in PROGRAMS {
        let mut build = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
        build
            .current_dir(&root)
            .arg("build")
            .args(["--package", program.package, "--bin", program.binary])
            .arg("--target-dir")
            .arg(&target_dir);
        if release {
            build.arg("--release");
        }
        match build.status() {
            Ok(status) if status.success() => {}
            _ => {
                eprintln!("xtask: The build of {} failed.", program.package);
                return ExitCode::FAILURE;
            }
        }
    }

    let built = target_dir.join(profile);
    let dist = target_dir.join("dist");
    match write_dist(&dist, &built) {
        Ok(()) => {
            println!("Wrote target\\dist\\ with the six programs, agentspace and the forwarder.");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("xtask: {error}");
            ExitCode::FAILURE
        }
    }
}

/// A git command's standard output, run in `folder`, or `None` when it fails.
fn git(folder: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}

/// The root of the repository that holds the current folder, found with `git rev-parse
/// --show-toplevel`, so a check reads the checkout it is run in, a worktree included.
fn repository() -> Option<PathBuf> {
    let top = git(Path::new("."), &["rev-parse", "--show-toplevel"])?;
    let top = String::from_utf8(top).ok()?;
    Some(PathBuf::from(top.trim_end_matches(['\n', '\r'])))
}

/// Every tracked `.md` file is listed by `git ls-files`, read, and checked. A name printed MUST be
/// relative to the repository's root, never absolute.
fn check_anchors() -> ExitCode {
    let unlisted = || {
        eprintln!(
            "xtask: The tracked .md files could not be listed: git found no repository here."
        );
        ExitCode::from(2)
    };
    let Some(root) = repository() else {
        return unlisted();
    };
    let Some(listed) = git(&root, &["ls-files", "-z", "--", "*.md"]) else {
        return unlisted();
    };
    let mut names = Vec::new();
    for name in listed.split(|&b| b == 0).filter(|n| !n.is_empty()) {
        match String::from_utf8(name.to_vec()) {
            Ok(name) => names.push(name),
            Err(_) => {
                eprintln!(
                    "xtask: A tracked .md file's name is not UTF-8, so it could not be read."
                );
                return ExitCode::from(2);
            }
        }
    }
    let files = match anchors::read_documents(&root, &names) {
        Ok(files) => files,
        Err(error) => {
            eprintln!("xtask: {error}");
            return ExitCode::from(2);
        }
    };
    let broken = anchors::check(&files);
    let noun = if broken.len() == 1 { "link" } else { "links" };
    verdict(
        &broken,
        &format!("Anchors: 0 broken links in {} files.", files.len()),
        &format!(
            "Anchors: {} broken {noun} in {} files.",
            broken.len(),
            files.len()
        ),
    )
}

/// Reads the two documents of the checkout it is run in and checks the one against the other.
fn check_decisions() -> ExitCode {
    let Some(root) = repository() else {
        eprintln!("xtask: The decisions could not be read: git found no repository here.");
        return ExitCode::from(2);
    };
    let names = [decisions::DECISIONS, decisions::INDEX].map(String::from);
    let files = match anchors::read_documents(&root, &names) {
        Ok(files) => files,
        Err(error) => {
            eprintln!("xtask: {error}");
            return ExitCode::from(2);
        }
    };
    let Some(checked) = decisions::check(&files[decisions::DECISIONS], &files[decisions::INDEX])
    else {
        eprintln!(
            "xtask: No decision was found in {}, so nothing was checked.",
            decisions::DECISIONS
        );
        return ExitCode::from(2);
    };
    let noun = if checked.problems.len() == 1 {
        "problem"
    } else {
        "problems"
    };
    verdict(
        &checked.problems,
        &format!(
            "Decisions: {} in {}, 0 problems.",
            checked.decisions,
            decisions::INDEX
        ),
        &format!(
            "Decisions: {} {noun} with {} decisions.",
            checked.problems.len(),
            checked.decisions
        ),
    )
}

/// Reports a check and gives its exit code. With no finding, `clean` goes to stdout and the exit
/// is 0. Otherwise each finding goes to stdout, one line each, `count` to stderr, and it is 1.
fn verdict(found: &[impl Display], clean: &str, count: &str) -> ExitCode {
    if found.is_empty() {
        return match write_report(&mut io::stdout().lock(), [clean]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => report_lost(&error, ExitCode::SUCCESS),
        };
    }
    let written = write_report(&mut io::stdout().lock(), found);
    eprintln!("{count}");
    match written {
        Ok(()) => ExitCode::from(1),
        Err(error) => report_lost(&error, ExitCode::from(1)),
    }
}

/// Writes each line of the report to `out` with `writeln!`, then flushes it, so a failure of
/// either reaches the caller. The writing ends at the first error. `println!` is not used, since
/// it panics on a closed stdout (D144 C6).
fn write_report<W: Write>(
    out: &mut W,
    lines: impl IntoIterator<Item = impl Display>,
) -> io::Result<()> {
    for line in lines {
        writeln!(out, "{line}")?;
    }
    out.flush()
}

/// The exit after a failed write or flush of the report. A closed stdout (`BrokenPipe`) ends the
/// writing, and the exit stays the verdict, `verdict`. Any other error is a report lost with no
/// verdict reached anyone, so the exit is 2 (D144 C6).
fn report_lost(error: &io::Error, verdict: ExitCode) -> ExitCode {
    if error.kind() == ErrorKind::BrokenPipe {
        return verdict;
    }
    eprintln!("xtask: The report could not be written: {error}");
    ExitCode::from(2)
}
