//! What `sync` MUST have started, with which arguments, and what it says (operator.md, sync and The set-up over two
//! connections). Shared by the tests of `sync` and of `deploy`.
#![expect(
    dead_code,
    reason = "Each test program has it through `common`, and checks a `sync` by some of these alone"
)]

use super::*;

pub const SKIP_LINE: &str =
    r"Skipping the localswim CLI: Go or C:\Projects\localswim is missing on the laptop.";

/// Whether the localswim CLI is built in a rig: its `go` finder finds the stand-in, and its own
/// localswim folder is there.
pub fn built(rig: &Rig) -> bool {
    rig.go && rig.has_checkout()
}

/// The line a `sync` begins its connections with.
pub const SYNCING: &str = "Syncing the host...";

/// `sync`'s progress lines from its first connection on, in their order: every line but the start and wait's,
/// the push's and the one that says that the CLI is installed, whose place is not certain.
pub fn sync_lines(say: &RecSay) -> Vec<String> {
    let mut lines = say.progress_lines();
    lines.retain(|l| {
        ["Syncing the host", "Building ", "Skipping the localswim"]
            .iter()
            .any(|head| l.starts_with(head))
    });
    lines
}

/// [`sync_lines`] of a `sync` that went well on a host of `platform`, by the stand-in's own steps.
pub fn expected_sync_lines(platform: &str, built: bool) -> Vec<String> {
    let mut lines = vec![SYNCING.to_string()];
    lines.push(if built {
        format!("Building the localswim CLI for {platform}...")
    } else {
        SKIP_LINE.to_string()
    });
    lines.extend(SETUP_STEPS.map(|step| format!("Syncing the host: {step}...")));
    lines
}

/// What the last argument of a call says: a Windows host's remote command as its own text, and any other as it is.
pub fn remote_text(call: &Rec) -> String {
    let last = call.args.last().cloned().unwrap_or_default();
    let Some((_, text)) = last.split_once("-EncodedCommand ") else {
        return last;
    };
    let value = |b: u8| {
        const OF: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        OF.iter().position(|o| *o == b).expect("A base64 digit") as u32
    };
    let (mut out, mut held, mut bits) = (String::new(), 0u32, 0);
    for b in text.bytes() {
        held = (held << 6) | value(b);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            let byte = (held >> bits) as u8;
            if byte != 0 {
                out.push(char::from(byte));
            }
        }
    }
    out
}

/// The calls of `program` that are for the archive's connection, and those for the localswim CLI's.
pub fn connections<'a>(log: &'a Log, program: &str) -> [Vec<&'a Rec>; 2] {
    [SETUP, SETUP_CLI].map(|what| {
        let calls = log.calls(program).into_iter();
        calls.filter(|c| remote_text(c).contains(what)).collect()
    })
}

/// Checks the connections of one finished `sync` over `alias`: one for the archive and, when `built`, one for the
/// localswim CLI, each an ssh, with an scp before it on a Windows host, and no other. The push MUST be off. Their
/// bytes and their commands are `sync_and_bootstrap.rs`'s to check.
pub fn check_sync(rig: &Rig, log: &Log, alias: &str, built: bool) {
    let copies = alias.ends_with(".windows-amd64");
    let [archive, cli] = connections(log, "ssh");
    let [sent, sent_cli] = connections(log, "scp");
    let want = [1, usize::from(built)];
    let scp = if copies { want } else { [0, 0] };
    rig.check(
        [archive.len(), cli.len()] == want
            && [sent.len(), sent_cli.len()] == scp
            && log.calls("ssh").len() == want[0] + want[1]
            && log.calls("scp").len() == scp[0] + scp[1],
        &format!(
            "sync MUST start {want:?} ssh and {scp:?} scp here, and started {} and {}",
            log.calls("ssh").len(),
            log.calls("scp").len()
        ),
    );
    let options = svec(&["-o", "ClearAllForwardings=yes", "-o", "ConnectTimeout=120"]);
    for call in archive.iter().chain(&cli) {
        rig.check(
            call.args.len() == 6 && call.args[..4] == options && call.args[4] == alias,
            &format!("Each ssh MUST have forwards cleared, 2 minutes to connect, {alias}, and its command as one argument, the last"),
        );
    }
    for call in sent.iter().chain(&sent_cli) {
        rig.check(
            call.args.len() == 7
                && call.args[..4] == options
                && call.args[4] == "-q"
                && call.args[6].starts_with(&format!("{alias}:.agentspace-")),
            &format!("Each scp MUST have the same options and -q, and copy one file to the home of {alias}'s login user"),
        );
    }
    rig.check(
        rig.command_folders().is_empty(),
        "The command's folder MUST be removed as the command ends",
    );
}

/// The command's own folder's `<hex>` in a path, when the path is `...\operator\<hex>\...`.
pub fn command_folder_of(path: &str) -> Option<String> {
    let p = path.replace('/', "\\");
    let at = p.to_ascii_lowercase().find("\\operator\\")? + "\\operator\\".len();
    let hex = p.get(at..at + 32)?;
    let after = p.get(at + 32..at + 33);
    (hex.bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && after == Some("\\"))
    .then(|| hex.to_string())
}

/// The path with the command's own folder's `<hex>` taken out. A path in no such folder fails the test, `what`
/// saying whose it is.
pub fn resolve(rig: &Rig, path: &str, what: &str) -> String {
    let hex = command_folder_of(path);
    rig.check(
        hex.is_some(),
        &format!("{what}: the path MUST be in the command's own folder `operator\\<hex>\\`, and it is `{path}`"),
    );
    path.replace('/', "\\")
        .replace(&format!("\\{}", hex.unwrap_or_default()), "")
}

/// Every program a run started saw `AGENTSPACE_NESTED=1` and no `_POSIX_FD_STATE` variable
/// (agentspace-run's public function; the architect's ruling of 2026-11-19).
pub fn check_environment(rig: &Rig, log: &Log) {
    let calls = log.all_calls();
    rig.check(!calls.is_empty(), "The run started no program");
    let bad_nested = calls.iter().filter(|c| c.nested != "1").count();
    let bad_fd = calls.iter().filter(|c| c.fd != 0).count();
    rig.check(
        bad_nested == 0,
        &format!(
            "{bad_nested} of {} programs did not see AGENTSPACE_NESTED=1",
            calls.len()
        ),
    );
    rig.check(
        bad_fd == 0,
        &format!(
            "{bad_fd} of {} programs still saw a _POSIX_FD_STATE variable",
            calls.len()
        ),
    );
}

/// The CA's fingerprint, as the CA check gives it.
pub fn fingerprint(rig: &Rig) -> String {
    match agentspace_ca::check_for_sync(&rig.ctx(), &ca_env()) {
        Ok(fp) => fp,
        Err(f) => panic!("The CA check failed: {}", rig.mask(&f.message)),
    }
}
