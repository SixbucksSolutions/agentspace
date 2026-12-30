//! A bounded ssh for the host's own disk (D257 F6, R4). The program is the compiled
//! stand-in of tailscale_step.rs. This binary takes no locks (D162 R2).

use std::time::{Duration, Instant};

use agentspace_sync::scratch::{Problem, ask};

#[expect(
    dead_code,
    reason = "Only the Tailscale tests use the made-up credentials"
)]
#[path = "tailscale_step/stand_in.rs"]
mod stand_in;
use stand_in::{Said, StandIn};

#[test]
fn scratch_ssh_uses_one_connection_and_only_exit_zero_is_ready() {
    const HOST: &str = "The scratch disk is in use.";
    let ssh = StandIn::new(
        "scratch-probe",
        &[
            Said::ok("Ready.\n"),
            Said::with(1, &format!("A banner\r\n{HOST}\r\n\r\n")),
            Said::with(2, "Usage.\n"),
            Said::with(255, ""),
            Said::with(37, ""),
            Said::with(255, HOST),
        ],
    );
    let command = agentspace_platforms::scratch_command(
        agentspace_platforms::for_platform("linux/amd64").unwrap(),
    )
    .unwrap();
    let check = || {
        ask(
            &ssh.program(),
            "test-host",
            &command,
            Duration::from_secs(30),
        )
    };
    assert!(check().is_ok());
    assert_eq!(ssh.runs(), 1);
    assert!(
        ssh.args(1)
            == [
                "-T",
                "-o",
                "BatchMode=yes",
                "-o",
                "ClearAllForwardings=yes",
                "-o",
                "ConnectTimeout=120",
                "test-host",
                &command,
            ]
    );
    assert!(ssh.stdin(1).is_empty());
    assert!(matches!(check(), Err(Problem::Failed(line)) if line == HOST));
    assert!(matches!(check(), Err(Problem::Older(line)) if line == "Usage."));
    assert!(
        matches!(check(), Err(Problem::Failed(line)) if line.contains("connection") && line.contains("lost"))
    );
    assert!(matches!(check(), Err(Problem::Failed(line)) if line.ends_with("code 37.")));
    assert!(
        matches!(check(), Err(Problem::Failed(line)) if line.starts_with(HOST) && line.contains("lost"))
    );
    assert_eq!(ssh.runs(), 6);
    ssh.check_secrecy();
}

#[test]
fn scratch_ssh_times_out_even_if_the_host_would_succeed() {
    let mut delayed = Said::ok("Still checking.\n");
    delayed.after_ms = 60_000;
    let ssh = StandIn::new("scratch-timeout", &[delayed]);
    let start = Instant::now();
    let result = ask(&ssh.program(), "test-host", "check", Duration::from_secs(2));
    assert!(
        matches!(result, Err(Problem::Failed(line)) if line.starts_with("Still checking.") && line.contains("within 2 seconds"))
    );
    assert!(start.elapsed() < Duration::from_secs(30));
    assert_eq!(ssh.runs(), 1);
}
