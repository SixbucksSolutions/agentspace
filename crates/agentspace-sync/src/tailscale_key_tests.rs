//! The tests of the two requests to Tailscale (`tailscale_key.rs`; D208 S11, #0562): each to the byte,
//! what is read of an answer, and what is said of each failure.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **No test reaches Tailscale.** `curl` is a stand-in throughout (`tailscale_tests::StandIn`).
//! - **A test MUST NOT print a secret**, though each here is made up.

use std::ffi::OsString;
use std::path::Path;
use std::time::{Duration, Instant};

use agentspace_operator_api::Context;

use crate::tailscale_key::{Key, ask, curl};
use crate::tailscale_tests::{KEY, MARKER, Said, StandIn, TOKEN, client, key_answer, token_answer};

const NAME: &str = "gpu-windows-amd64";
const LIMIT: Duration = Duration::from_secs(20);

/// Asks for a key of a stand-in that answers `says` in turn.
fn asked(says: &[Said]) -> (Result<Key, String>, StandIn) {
    let curl = StandIn::new("curl", says);
    let made = ask(&curl.program(), &client(), NAME, LIMIT);
    if let Err(what) = &made {
        assert!(
            !what.contains(MARKER) && !what.contains("tskey"),
            "A secret is in the failure"
        );
    }
    (made, curl)
}

/// What went wrong, of a stand-in that answers `says` in turn.
fn failed(says: &[Said]) -> String {
    asked(says).0.expect_err("No key is made")
}

/// The two requests, to the byte. What is asked of a key is here whole, so that a key that is used
/// twice, that waits for a person, that has another tag or that lives longer fails this.
#[test]
fn the_two_requests_are_exactly_these() {
    let (made, curl) = asked(&[token_answer(), key_answer()]);
    assert!(made.expect("A key").text() == KEY, "Another key was read");
    assert_eq!(curl.runs(), 2);
    for n in [1, 2] {
        assert_eq!(curl.args(n), ["-q", "--config", "-"]);
    }
    assert!(
        curl.stdin(1)
            == r#"url = "https://api.tailscale.com/api/v2/oauth/token"
proto = "=https"
connect-timeout = 10
max-time = 30
max-filesize = 65536
silent
header = "Content-Type: application/x-www-form-urlencoded"
data = "client_id=kT02S08TESTMARKERid&client_secret=tskey-client-kT02S08TESTMARKERid-T02S08TESTMARKERclient"
write-out = "\n%{http_code}"
"#,
        "The first request is another"
    );
    assert!(
        curl.stdin(2)
            == r#"url = "https://api.tailscale.com/api/v2/tailnet/-/keys"
proto = "=https"
connect-timeout = 10
max-time = 30
max-filesize = 65536
silent
header = "Content-Type: application/json"
header = "Authorization: Bearer tskey-api-T02S08TESTMARKERtoken"
data = "{\"keyType\":\"auth\",\"description\":\"gpu-windows-amd64\",\"expirySeconds\":600,\"capabilities\":{\"devices\":{\"create\":{\"reusable\":false,\"ephemeral\":false,\"preauthorized\":true,\"tags\":[\"tag:agentspace-gpu\"]}}}}"
write-out = "\n%{http_code}"
"#,
        "The second request is another"
    );
}

#[test]
fn an_answer_is_read_whatever_stands_beside_the_member() {
    let answer = format!(
        "{{\"id\":\"k\",\"a\":{{\"key\":1}},\"key\":\"{KEY}\",\"b\":[\"\\u00e9\\n\",null]}}\r\n\n200"
    );
    assert!(asked(&[token_answer(), Said::ok(&answer)]).0.is_ok());
}

#[test]
fn an_answer_that_is_not_in_form_is_told_in_agentspaces_words_alone() {
    let token = "its answer could not be read when asked for an access token.";
    let key = "its answer could not be read when asked for a key.";
    let long = "a".repeat(1025);
    for (n, answer) in [
        String::new(),
        "200".to_string(),
        "\n200".to_string(),
        "not json\n200".to_string(),
        "[]\n200".to_string(),
        "{}\n200".to_string(),
        format!("{{\"access_token\":\"{TOKEN}\"}}"),
        format!("{{\"access_token\":\"{TOKEN}\"}}\n20"),
        format!("{{\"access_token\":\"{TOKEN}\"}}\n200\n"),
        format!("{{\"access_token\":\"{TOKEN}\"}}{{}}\n200"),
        format!("{{\"access_token\":\"{TOKEN}\",\"access_token\":\"{TOKEN}\"}}\n200"),
        format!("{{\"Access_Token\":\"{TOKEN}\"}}\n200"),
        "{\"access_token\":7}\n200".to_string(),
        "{\"access_token\":\"\"}\n200".to_string(),
        // What could change the next request: a quote, a line end, a space.
        format!("{{\"access_token\":\"{TOKEN}\\\"\"}}\n200"),
        format!("{{\"access_token\":\"{TOKEN}\\nurl = x\"}}\n200"),
        format!("{{\"access_token\":\"{TOKEN} x\"}}\n200"),
        format!("{{\"access_token\":\"{long}\"}}\n200"),
    ]
    .iter()
    .enumerate()
    {
        let (made, curl) = asked(&[Said::ok(answer), key_answer()]);
        assert_eq!(made.err().as_deref(), Some(token), "Answer {n}");
        assert_eq!(curl.runs(), 1, "Answer {n}: no key is asked for");
    }
    let long = format!("tskey-auth-{}", "a".repeat(201));
    for (n, text) in [
        "",
        "tskey-auth-",
        TOKEN,
        "tskey-client-a-b",
        &long,
        "tskey-auth-a b",
        "tskey-auth-a\\nb",
        "tskey-auth-a;b",
    ]
    .into_iter()
    .enumerate()
    {
        let answer = Said::ok(&format!("{{\"key\":\"{text}\"}}\n200"));
        assert_eq!(failed(&[token_answer(), answer]), key, "Key {n}");
    }
}

#[test]
fn an_answer_longer_than_is_kept_is_not_read() {
    let mut answer = token_answer();
    answer.before = 70_000;
    assert_eq!(
        failed(&[answer]),
        "its answer could not be read when asked for an access token."
    );
}

#[test]
fn a_status_that_is_not_200_is_named_and_its_answer_never_shown() {
    let secret = format!("{{\"message\":\"{KEY}\"}}");
    let revoked = " The stored client may have been revoked: agentspace-operator tailscale-client stores another.";
    let needs = " The stored client needs Write for Auth Keys and the tag tag:agentspace-gpu, which must be in the tailnet's policy.";
    for status in [201, 302, 400, 401, 403, 404, 500] {
        let refusal = Said::ok(&format!("{secret}\n{status}"));
        let (of_token, of_key) = if [400, 401, 403].contains(&status) {
            (revoked, needs)
        } else {
            ("", "")
        };
        assert_eq!(
            failed(std::slice::from_ref(&refusal)),
            format!("it answered HTTP {status} when asked for an access token.{of_token}")
        );
        assert_eq!(
            failed(&[token_answer(), refusal]),
            format!("it answered HTTP {status} when asked for a key.{of_key}")
        );
    }
}

#[test]
fn curls_own_failures_are_named_and_its_answer_is_not_read() {
    for (code, why) in [
        (1, ""),
        (6, " (the server's name was not found)"),
        (7, " (the server could not be reached)"),
        (28, " (no answer in time)"),
        (35, " (no secure connection)"),
        (60, " (the server's certificate was refused)"),
        (63, ""),
    ] {
        let mut broken = token_answer();
        broken.code = code;
        assert_eq!(
            failed(&[broken]),
            format!("curl ended with {code} when asked for an access token{why}.")
        );
    }
}

#[test]
fn an_answer_that_does_not_come_is_not_waited_for() {
    let mut slow = token_answer();
    slow.wait_ms = 60_000;
    let curl = StandIn::new("curl", &[slow]);
    let started = Instant::now();
    let made = ask(&curl.program(), &client(), NAME, Duration::from_millis(400));
    assert_eq!(
        made.err().as_deref(),
        Some("no answer came within 40 seconds when asked for an access token.")
    );
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "It was waited for"
    );
}

/// Its own file by its full path, never one on `PATH`; or the one the test seam names, which MUST run.
#[test]
fn curl_is_windows_own_or_the_seams() {
    let ctx = Context {
        home: "home".into(),
        local_app_data: None,
        system_root: "root".into(),
        nested: false,
    };
    let own = Path::new("root").join("System32").join("curl.exe");
    let found = curl(&ctx, &|_| None).unwrap();
    assert_eq!(found.path, own);
    assert_eq!(
        found.cannot_start,
        format!("agentspace: Could not run {}.", own.display())
    );
    assert_eq!(
        ask(&found, &client(), NAME, LIMIT).err(),
        Some(format!("Could not run {}.", own.display()))
    );
    let named = StandIn::new("curl", &[]);
    let seam =
        |value: OsString| move |name: &str| (name == "AGENTSPACE_CURL_CMD").then(|| value.clone());
    let path = named.program().path;
    assert_eq!(
        curl(&ctx, &seam(path.clone().into_os_string()))
            .unwrap()
            .path,
        path
    );
    assert_eq!(
        curl(&ctx, &seam("no-such-program".into()))
            .unwrap_err()
            .message,
        "agentspace: AGENTSPACE_CURL_CMD names no-such-program, which cannot be run."
    );
}

#[test]
fn a_keys_form_is_checked_and_its_debug_shows_nothing() {
    let longest = format!("tskey-auth-{}", "a".repeat(200));
    for good in [KEY, "tskey-auth-a", &longest] {
        assert!(Key::of(good).is_some());
    }
    assert_eq!(format!("{:?}", Key::of(KEY).unwrap()), "Key(<redacted>)");
}
