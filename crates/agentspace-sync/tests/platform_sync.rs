//! `sync` for a host on a platform, and two hosts of one project on two platforms (docs/operator.md,
//! sync; The platform seam, the sync row; A host's platform and its names; How the operator reaches
//! a host; Every host at once: `-All`; docs/state.md, A host's platform and names,
//! A host's folder, A host's operator alias; D91, D94; E0.12-T03-S03, #0256, pins P12, P17, P40 of
//! v0.12-T01).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Each test runs the crate's hidden
//! `sync_keyed_using` (or `sync_all_using`) in a child of the test binary, under a throwaway home
//! with a throwaway CA, with stand-ins for the AWS CLI, ssh, scp and go.
//!
//! - **Two hosts of one project on two platforms each get their own stack, alias, folder, record
//!   and host-key name**, as operator.md's table gives them, and share none.
//! - **The localswim CLI is built for each host's own `GOOS` and `GOARCH`**, into
//!   `localswim-<os>-<arch>` (`.exe` on Windows), once per platform among the hosts `sync -All`
//!   syncs.
//! - **`sync -All` covers every `ready` host of every platform**, naming each by its host name.
//! - **A Windows host is given each connection's bytes by an scp**, and a Linux host by the ssh alone.
#![cfg(windows)]

mod common;
mod hostcalls;
mod platformcalls;

use std::fs;

use common::expect::*;
use common::hosts::*;
use common::*;
use platformcalls::*;

// ---------------------------------------------------------------- Names

/// A path as an alias file holds it: the home's trailing separators dropped, every `\` written `/`
/// and every `%` as `%%` (state.md, The alias file).
fn path_text(path: &str) -> String {
    path.trim_end_matches(['\\', '/'])
        .replace('\\', "/")
        .replace('%', "%%")
}

fn host_file_text(rig: &Rig, host: &str, file: &str) -> String {
    path_text(&format!(
        "{}\\.agentspace\\hosts\\{host}\\{file}",
        rig.home.display()
    ))
}

/// Checks the alias file, the key folder and the certificate the operator made for `platform`'s
/// host: every name is that platform's, from operator.md's table.
fn check_access_of(rig: &Rig, platform: &str) {
    let host = host_name(platform);
    let a = alias(platform);

    // The alias file: `agentspace.d\agentspace-host.<host name>`, state.md's bytes.
    let bytes = fs::read(rig.alias_file(&host)).unwrap_or_else(|_| {
        panic!(
            "The operator's alias file of {platform}'s host MUST be written, named by its host name"
        )
    });
    rig.check(
        !bytes.starts_with(b"\xEF\xBB\xBF") && !bytes.contains(&b'\r') && bytes.ends_with(b"\n"),
        "The alias MUST be UTF-8 with no byte order mark, each line ending in one LF",
    );
    let text = String::from_utf8(bytes).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    rig.check(
        lines[0].starts_with(&format!("# agentspace host {host}; ")),
        &format!("The first line MUST be the owner mark `# agentspace host {host}; <comment>`; it is `{}`", lines[0]),
    );
    let proxy_line = lines[9];
    rig.check(
        proxy_line
            .strip_prefix("  ProxyCommand \"")
            .is_some_and(|r| r.ends_with(&format!("\" {a}"))),
        "The ProxyCommand line MUST name the program in double quotes, then the host's alias",
    );
    let known_hosts = path_text(&format!("{}\\.agentspace\\known_hosts", rig.home.display()));
    let want = vec![
        format!("Host {a}"),
        format!("  User {}", user(platform)),
        format!(
            "  IdentityFile \"{}\"",
            host_file_text(rig, &host, "id_ed25519")
        ),
        format!(
            "  CertificateFile \"{}\"",
            host_file_text(rig, &host, "id_ed25519-cert.pub")
        ),
        "  IdentitiesOnly yes".to_string(),
        format!("  HostKeyAlias {a}"),
        format!("  UserKnownHostsFile \"{known_hosts}\""),
        "  StrictHostKeyChecking accept-new".to_string(),
        proxy_line.to_string(),
        "  ServerAliveInterval 30".to_string(),
        "  ServerAliveCountMax 4".to_string(),
    ];
    let got: Vec<String> = lines[1..].iter().map(|l| l.to_string()).collect();
    rig.same_list(
        &format!("The alias file of {platform}'s host, after its owner mark"),
        &got,
        &want,
    );

    // The folder: the key pair and the certificate, in the host's own folder.
    let mut names: Vec<String> = fs::read_dir(rig.host_folder(&host))
        .unwrap_or_else(|_| panic!("The host's folder hosts\\{host} MUST exist"))
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("id_ed25519"))
        .collect();
    names.sort();
    rig.same_list(
        &format!("The key and certificate in hosts\\{host}"),
        &names,
        &svec(&["id_ed25519", "id_ed25519-cert.pub", "id_ed25519.pub"]),
    );

    // The certificate: key ID `operator-<host name>`, the host's login user alone.
    let info = rig.cert_info(&host);
    rig.same("The key ID", &info.key_id, &format!("operator-{host}"));
    rig.same_list(
        "The principals",
        &info.principals,
        &[user(platform).to_string()],
    );
    rig.check(
        info.cert_type.contains("user certificate"),
        "A user certificate",
    );
}

/// The `calls` of `program` whose arguments name `alias`.
fn naming<'a>(log: &'a Log, program: &str, alias: &str) -> Vec<&'a Rec> {
    log.calls(program)
        .into_iter()
        .filter(|c| {
            c.args
                .iter()
                .any(|a| a == alias || a.starts_with(&format!("{alias}:")))
        })
        .collect()
}

/// The instance each `ec2 describe-instances` named, in order, without repeats.
fn instances_described(log: &Log) -> Vec<String> {
    log.calls("aws")
        .iter()
        .filter(|c| c.args.get(1).map(String::as_str) == Some("describe-instances"))
        .filter_map(|c| c.args.last().cloned())
        .fold(Vec::new(), |mut v, id| {
            if !v.contains(&id) {
                v.push(id);
            }
            v
        })
}

#[test]
fn two_hosts_of_one_project_on_two_platforms_each_get_their_own_names() {
    let rig = plat_rig(
        false,
        &[
            PRec::new(ARM64, "ready").id(ID2),
            PRec::new(AMD64, "ready").id(ID3),
        ],
    );
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_sync_keyed(&say, &key(AMD64)), "sync linux/amd64");
        rig.succeeded(rig.do_sync_keyed(&say, &key(ARM64)), "sync linux/arm64");
        let log = rig.log();
        let (a64, a86) = (alias(ARM64), alias(AMD64));
        rig.same(
            "linux/arm64's alias is what it was before v0.12",
            &a64,
            "agentspace-host.demo",
        );
        rig.same(
            "linux/amd64's alias carries its platform",
            &a86,
            "agentspace-host.demo.linux-amd64",
        );

        // Every ssh and scp names one alias, and each alias is reached by its own host's calls.
        let (ssh64, ssh86) = (naming(&log, "ssh", &a64), naming(&log, "ssh", &a86));
        let (scp64, scp86) = (naming(&log, "scp", &a64), naming(&log, "scp", &a86));
        rig.check(
            !ssh64.is_empty()
                && !ssh86.is_empty()
                && ssh64.len() + ssh86.len() == log.calls("ssh").len()
                && scp64.len() + scp86.len() == log.calls("scp").len(),
            "Every ssh and scp MUST name exactly one of the two hosts' aliases",
        );

        // Each host's own instance, from its own record, and no stack is read for either.
        rig.same_list(
            "The instances started, each its own record's, linux/amd64's first",
            &instances_described(&log),
            &svec(&[ID3, ID2]),
        );
        rig.check(
            log.calls("aws")
                .iter()
                .all(|c| c.args.get(1).map(String::as_str) != Some("describe-stacks")),
            "A record that holds an instance ID MUST NOT make sync read any stack",
        );

        // The names and files of each host.
        check_access_of(rig, AMD64);
        check_access_of(rig, ARM64);
        let hosts = rig.home_path(".agentspace/hosts");
        let mut folders: Vec<String> = fs::read_dir(hosts)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        folders.sort();
        rig.same_list(
            "Each host's folder, named by its host name",
            &folders,
            &svec(&["demo", "demo.linux-amd64"]),
        );
        let public =
            |host: &str| fs::read_to_string(rig.host_folder(host).join("id_ed25519.pub")).unwrap();
        rig.check(
            public("demo").split_whitespace().nth(1)
                != public("demo.linux-amd64").split_whitespace().nth(1),
            "No two hosts share a key",
        );
        let mut aliases: Vec<String> = fs::read_dir(rig.ssh_dir().join("agentspace.d"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        aliases.sort();
        rig.same_list(
            "Each host's alias file, named by its host-key name",
            &aliases,
            &svec(&["agentspace-host.demo", "agentspace-host.demo.linux-amd64"]),
        );

        // The records: each its own, linux/arm64's with no platform, and the registry unchanged.
        let text = rig.registry_text();
        rig.check(
            text.contains(&PRec::new(ARM64, "ready").id(ID2).json())
                && text.contains(&PRec::new(AMD64, "ready").id(ID3).json()),
            "Each host's record MUST be as it was: sync of a record that holds its ID writes none",
        );
        rig.check(
            !text.contains(&format!(
                "\"project\":\"{PROJECT}\",\"stack\":\"agentspace-host-demo\",\"platform\""
            )),
            "A linux/arm64 record MUST hold no platform",
        );
        rig.check(
            rig.record_on(AMD64).stack == "agentspace-linux-amd64-host-demo",
            "linux/amd64's stack is agentspace-linux-amd64-host-demo",
        );
    });
}

#[test]
fn a_windows_hosts_alias_key_and_certificate_are_its_own_and_name_agent() {
    // The operator writes them between sync's steps 1 and 2, before any program starts, so they
    // are there whatever the Windows rows of the seam do after (E0.12-T03-S06).
    let rig = plat_rig(
        false,
        &[
            PRec::new(AMD64, "ready").id(ID3),
            PRec::new(WINDOWS, "ready").id(ID4),
        ],
    );
    rig.run(|rig| {
        let say = rig.say();
        let _ = rig.do_sync_keyed(&say, &key(WINDOWS));
        check_access_of(rig, WINDOWS);
        let log = rig.log();
        rig.check(
            log.all_calls().iter().all(|c| {
                !c.args
                    .iter()
                    .any(|a| a.contains("agentspace-host.demo.linux-amd64"))
            }),
            "A Windows host's run MUST NOT touch linux/amd64's alias",
        );
        rig.check(
            !rig.alias_file(&host_name(AMD64)).exists(),
            "No alias is written for a host the command did not name",
        );
    });
}

#[test]
fn a_platform_with_no_record_is_refused_naming_the_host_and_the_platform_before_any_program() {
    let rig = plat_rig(false, &[PRec::new(ARM64, "ready").id(ID2)]);
    rig.run(|rig| {
        let say = rig.say();
        for platform in [AMD64, WINDOWS] {
            let f = rig.failure(
                rig.do_sync_keyed(&say, &key(platform)),
                "sync -Host -Platform",
            );
            rig.same(
                "The failure message",
                &f.message,
                &format!(
                    "agentspace: Project '{PROJECT}.{}' has no host; provision -Host {PROJECT} -Platform {platform} makes one.",
                    name_part(platform).unwrap()
                ),
            );
        }
        rig.check(
            rig.log().all_calls().is_empty() && !rig.has_alias_files(),
            "No program MUST start and no alias be written for a platform with no record",
        );
    });
}

// ---------------------------------------------------------------- A Linux platform's rows

/// A sync of a host of another platform than `linux/arm64`: its connections over its own alias, and its programs'
/// environment, an scp's on a Windows host among them.
fn makes_its_connections(platform: &'static str) {
    let rig = plat_rig(true, &[PRec::new(platform, "ready").id(ID3)]);
    rig.with_claude_md();
    rig.run(move |rig| {
        let say = rig.say();
        rig.succeeded(rig.do_sync_keyed(&say, &key(platform)), "sync");
        let log = rig.log();
        rig.same_list(
            "sync's messages",
            &sync_lines(&say),
            &expected_sync_lines(platform, true),
        );
        check_sync(rig, &log, &alias(platform), true);
        rig.same_list(
            "The first AWS call: the host's own instance",
            &log.calls("aws")[0].args,
            &describe_instances_args(ID3),
        );
        rig.check(
            say.warnings().is_empty(),
            &format!(
                "sync MUST print no warning here; it warned {:?}",
                say.warnings()
            ),
        );
        check_environment(rig, &log);
    });
}

#[test]
fn a_linux_amd64_sync_makes_the_connections_of_the_box_over_its_alias() {
    makes_its_connections(AMD64);
}

#[test]
fn a_windows_sync_makes_an_scp_and_an_ssh_for_each_connection() {
    makes_its_connections(WINDOWS);
}

/// The copy needs no shell. Even a waiting line from the first connection cannot
/// release the install if the set-up fails before its first begun (D255 H5).
#[test]
fn a_windows_setup_that_never_begins_copies_the_cli_without_running_it() {
    let rig = plat_rig(true, &[PRec::new(WINDOWS, "ready").id(ID3)]);
    rig.with_claude_md();
    let out = setup_line("waiting") + &setup_line("failed powershell-7 3 no shell");
    rig.rule("ssh", 0, SETUP, 1, &out, "");
    rig.run(|rig| {
        let say = rig.say();
        let failure = rig.failure(rig.do_sync_keyed(&say, &key(WINDOWS)), "sync");
        rig.check(
            failure.message.ends_with("step 'powershell-7': no shell."),
            "A failure before begun MUST name the step without a worker log",
        );
        let log = rig.log();
        let [setup, cli] = connections(&log, "ssh");
        let [archive, copy] = connections(&log, "scp");
        rig.check(
            archive.len() == 1 && copy.len() == 1,
            "The archive and the CLI MUST each have gone by scp",
        );
        rig.check(
            setup.len() == 1 && cli.is_empty() && log.calls("ssh").len() == 1,
            "Without begun the CLI install MUST NOT start",
        );
    });
}

/// A sync with a `go` that builds: the build's environment, arguments, file and messages.
fn builds_for(
    platform: &'static str,
    goos: &'static str,
    goarch: &'static str,
    file: &'static str,
) {
    let rig = plat_rig(true, &[PRec::new(platform, "ready").id(ID3)]);
    rig.with_claude_md();
    rig.run(move |rig| {
        let say = rig.say();
        rig.succeeded(
            rig.do_sync_keyed(&say, &key(platform)),
            "sync -Host -Platform",
        );
        let log = rig.log();
        let go = log.calls("go");
        rig.check(go.len() == 1, "The localswim CLI MUST be built once");
        let g = go[0];
        rig.same("GOOS", &g.goos, goos);
        rig.same("GOARCH", &g.goarch, goarch);
        rig.same("CGO_ENABLED", &g.cgo, "0");
        rig.same_path("The build runs in the localswim checkout", &g.cwd, &rig.localswim());
        rig.check(
            g.args.len() == 6
                && g.args[0] == "build"
                && g.args[1] == "-trimpath"
                && g.args[2] == "-ldflags=-s -w"
                && g.args[3] == "-o"
                && g.args[5] == "./cmd/localswim",
            &format!("The build MUST be exactly `go build -trimpath \"-ldflags=-s -w\" -o <out> ./cmd/localswim`; it was {:?}", g.args),
        );
        let out = g.args[4].clone();
        let folder = command_folder_of(&out);
        rig.check(
            folder.is_some()
                && out.replace('/', "\\").ends_with(&format!("\\{file}")),
            &format!("The CLI MUST be built into {file} in the command's own folder: {out}"),
        );
        let progress = say.progress_lines();
        rig.check(
            progress.contains(&format!("Building the localswim CLI for {platform}...")),
            &format!("The message MUST be `Building the localswim CLI for {platform}...`"),
        );
    });
}

#[test]
fn a_linux_arm64_host_builds_the_cli_for_arm64_as_before() {
    builds_for(ARM64, "linux", "arm64", "localswim-linux-arm64");
}

#[test]
fn a_linux_amd64_host_builds_the_cli_for_amd64_into_its_own_file() {
    builds_for(AMD64, "linux", "amd64", "localswim-linux-amd64");
}

#[test]
fn a_windows_host_builds_the_cli_for_windows_amd64_into_an_exe() {
    builds_for(WINDOWS, "windows", "amd64", "localswim-windows-amd64.exe");
}

fn skips_when_go_is_missing(platform: &'static str) {
    let rig = plat_rig(false, &[PRec::new(platform, "ready").id(ID3)]);
    rig.run(move |rig| {
        let say = rig.say();
        rig.succeeded(
            rig.do_sync_keyed(&say, &key(platform)),
            "sync -Host -Platform",
        );
        rig.check(
            say.progress_lines().iter().any(|l| l == SKIP_LINE),
            "The skip message MUST print when go is missing, whatever the platform",
        );
        rig.check(rig.log().calls("go").is_empty(), "No build");
    });
}

#[test]
fn the_skip_message_prints_for_a_linux_arm64_host_when_go_is_missing() {
    skips_when_go_is_missing(ARM64);
}

#[test]
fn the_skip_message_prints_for_a_linux_amd64_host_when_go_is_missing() {
    skips_when_go_is_missing(AMD64);
}

// ---------------------------------------------------------------- sync -All

/// The five records of the Linux platforms: swimcoach's, the project's `linux/arm64` host, its
/// `linux/amd64` host, its Windows host not yet `ready`.
fn all_rig(go: bool, windows: &'static str) -> Rig {
    plat_rig(
        go,
        &[
            PRec::new(ARM64, "ready").id(ID2),
            PRec::new(AMD64, "ready").id(ID3),
            PRec::new(WINDOWS, windows),
        ],
    )
}

fn host_lines_in(stderr: &str) -> Vec<String> {
    stderr
        .lines()
        .filter(|l| l.starts_with("Host      "))
        .map(str::to_string)
        .collect()
}

#[test]
fn sync_all_covers_every_ready_host_of_every_linux_platform_naming_each_by_its_host_name() {
    let rig = all_rig(true, "creating");
    let Some(out) = rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_sync_all(&say), "sync -All");
        let log = rig.log();
        let reached: Vec<String> = log
            .calls("ssh")
            .iter()
            .filter_map(|c| {
                c.args
                    .iter()
                    .find(|a| a.starts_with("agentspace-host."))
                    .cloned()
            })
            .fold(Vec::new(), |mut v, a| {
                if !v.contains(&a) {
                    v.push(a);
                }
                v
            });
        rig.same_list(
            "The hosts reached, in the file's order, each over its own alias",
            &reached,
            &svec(&[
                "agentspace-host.swimcoach",
                "agentspace-host.demo",
                "agentspace-host.demo.linux-amd64",
            ]),
        );
        rig.same_list(
            "The instances started, each its record's",
            &instances_described(&log),
            &svec(&[ID, ID2, ID3]),
        );
        rig.same_list(
            "The skip line of the host that is not ready",
            &say.progress_lines()
                .into_iter()
                .filter(|l| l.starts_with("Skipping: the host is"))
                .collect::<Vec<_>>(),
            &["Skipping: the host is creating; its next provisioning run syncs it.".to_string()],
        );
        rig.check(
            !log.all_calls().iter().any(|c| {
                c.args
                    .iter()
                    .any(|a| a.contains("agentspace-host.demo.windows-amd64"))
            }),
            "A host that is not ready MUST NOT be reached",
        );

        // The CLI is built once per platform among the hosts it syncs, in the part of the first
        // host of each platform, and every later host of that platform copies that build.
        let go = log.calls("go");
        let built: Vec<(String, String)> = go
            .iter()
            .map(|g| (g.goos.clone(), g.goarch.clone()))
            .collect();
        rig.check(
            built
                == [
                    ("linux".to_string(), "arm64".to_string()),
                    ("linux".to_string(), "amd64".to_string()),
                ],
            &format!("The CLI MUST be built once per platform, linux/arm64 for the first part and linux/amd64 for the next: {built:?}"),
        );
        let progress = say.progress_lines();
        let count = |line: &str| progress.iter().filter(|l| *l == line).count();
        rig.check(
            count("Building the localswim CLI for linux/arm64...") == 1
                && count("Building the localswim CLI for linux/amd64...") == 1,
            "Each build's message MUST print once, in the part of the first host of its platform",
        );
        let [archive, cli] = connections(&log, "ssh");
        rig.check(
            archive.len() == 3 && cli.len() == 3 && log.calls("scp").is_empty(),
            "Each part MUST make the archive's connection and the CLI's",
        );
        rig.check(
            rig.command_folders().is_empty(),
            "The command's one folder MUST be removed as it ends",
        );
    }) else {
        return;
    };
    assert_eq!(
        host_lines_in(&out.stderr),
        vec![
            "Host      swimcoach (agentspace-host-swimcoach), ready".to_string(),
            "Host      demo (agentspace-host-demo), ready".to_string(),
            "Host      demo.linux-amd64 (agentspace-linux-amd64-host-demo), ready".to_string(),
            "Host      demo.windows-amd64 (agentspace-windows-amd64-host-demo), creating"
                .to_string(),
        ],
        "A Host line MUST be printed before each record, in the file's order, each host by its host name and its stack"
    );
}

#[test]
fn a_windows_host_that_is_ready_is_synced_by_sync_all_with_its_own_build() {
    // Depends on E0.12-T03-S06's rows. The Windows host is the third `ready` host: the CLI is
    // built a third time, for windows/amd64, as localswim-windows-amd64.exe.
    let rig = all_rig(true, "ready");
    let rig_id = ID4;
    rig.write_home(
        ".agentspace/hosts.json",
        format!(
            "{{\"version\":0,\"hosts\":[{BOX_RECORD},{},{},{}]}}\n",
            PRec::new(ARM64, "ready").id(ID2).json(),
            PRec::new(AMD64, "ready").id(ID3).json(),
            PRec::new(WINDOWS, "ready").id(rig_id).json()
        )
        .as_bytes(),
    );
    let Some(out) = rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_sync_all(&say), "sync -All");
        let log = rig.log();
        let built: Vec<(String, String)> = log
            .calls("go")
            .iter()
            .map(|g| (g.goos.clone(), g.goarch.clone()))
            .collect();
        rig.check(
            built.len() == 3 && built[2] == ("windows".to_string(), "amd64".to_string()),
            &format!("The CLI MUST be built for each platform present: {built:?}"),
        );
        rig.check(
            say.progress_lines()
                .contains(&"Building the localswim CLI for windows/amd64...".to_string()),
            "The Windows build's message MUST print, in the Windows host's part",
        );
    }) else {
        return;
    };
    assert!(host_lines_in(&out.stderr).contains(
        &"Host      demo.windows-amd64 (agentspace-windows-amd64-host-demo), ready".to_string()
    ));
}

// ---------------------------------------------------------------- A Windows host's rows
