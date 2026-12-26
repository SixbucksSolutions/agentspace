//! A key by which one host joins Tailscale, asked of Tailscale's API with the laptop's stored client
//! (docs/operator.md, Joining Tailscale by a key; D208 S11).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The client's secret, the access token and the key MUST NOT be in an argument, an environment
//!   variable, a message or a log.** Each request is one run of `curl`, given `-q --config -` alone: what
//!   it asks is in the config on its stdin. In memory each is held so that it is zeroed when dropped, and
//!   no copy of one is left by a buffer that grew.
//! - **Nothing Tailscale answers is shown**: what went wrong is told in agentspace's own words.
//! - **Every value MUST have its form checked before it goes in a config**, so that no quote and no line
//!   end can change what is asked. The client is of its form already (`agentspace_state`), and the
//!   host's name is made of its project's, which every command line checks.
//! - **The key joins one host once, as `tag:agentspace-gpu` and nothing else, and is worth nothing after
//!   10 minutes.**

use std::ffi::OsString;
use std::fmt;
use std::time::Duration;

use agentspace_operator_api::{Context, Failure};
use agentspace_run::Program;
use agentspace_state::TailscaleClient;
use serde::de::{self, DeserializeSeed, IgnoredAny, MapAccess, Visitor};
use zeroize::Zeroizing;

use crate::limited::{self, Ran};

/// The variable that names the program run in place of Windows' own `curl.exe`. For tests only.
pub(crate) const CURL_VAR: &str = "AGENTSPACE_CURL_CMD";
/// How long one request MAY take, after which its program is ended. `curl` itself gives up sooner.
pub(crate) const REQUEST_LIMIT: Duration = Duration::from_secs(40);
/// `curl`'s whole command line. `-q`, first, keeps a person's own `.curlrc` out of it.
const ARGUMENTS: [&str; 3] = ["-q", "--config", "-"];

const TOKEN_ADDRESS: &str = "https://api.tailscale.com/api/v2/oauth/token";
const KEY_ADDRESS: &str = "https://api.tailscale.com/api/v2/tailnet/-/keys";
/// What every key of a host starts with.
pub(crate) const KEY_PREFIX: &str = "tskey-auth-";

/// What the first request asks for, in a message.
const A_TOKEN: &str = "an access token";
/// What the second asks for.
const A_KEY: &str = "a key";

/// A host's key. No formatting shows it, and it zeroes itself when dropped.
pub(crate) struct Key(Zeroizing<String>);

impl Key {
    /// The key itself. It MUST NOT be printed, logged or passed as an argument.
    pub(crate) fn text(&self) -> &str {
        &self.0
    }

    /// `text` as a key, when it is one in form: `tskey-auth-`, then 1 to 200 ASCII letters, digits and
    /// hyphens.
    pub(crate) fn of(text: &str) -> Option<Key> {
        let rest = text.strip_prefix(KEY_PREFIX)?;
        ((1..=200).contains(&rest.len())
            && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        .then(|| Key(Zeroizing::new(text.to_string())))
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(<redacted>)")
    }
}

/// The program that makes the requests: the one [`CURL_VAR`] names, or Windows' own `curl.exe` by its
/// full path, never one on `PATH`.
pub(crate) fn curl(
    ctx: &Context,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Result<Program, Failure> {
    let named = agentspace_run::seam_program_with(CURL_VAR, env)?;
    Ok(
        named
            .unwrap_or_else(|| Program::default(ctx.system_root.join("System32").join("curl.exe"))),
    )
}

/// Asks for a key for the host whose name on Tailscale is `name`, by two runs of `curl` of at most
/// `limit` each. `Err` is what went wrong, a sentence that names no secret and quotes no answer.
pub(crate) fn ask(
    curl: &Program,
    client: &TailscaleClient,
    name: &str,
    limit: Duration,
) -> Result<Key, String> {
    let body = joined(&[
        "client_id=",
        client.id(),
        "&client_secret=",
        client.secret(),
    ]);
    let token = request(
        curl,
        limit,
        A_TOKEN,
        &Request {
            address: TOKEN_ADDRESS,
            headers: &["Content-Type: application/x-www-form-urlencoded"],
            body: &body,
        },
        "access_token",
        |text| is_token(text).then(|| Zeroizing::new(text.to_string())),
    )?;
    let authorization = joined(&["Authorization: Bearer ", &token]);
    request(
        curl,
        limit,
        A_KEY,
        &Request {
            address: KEY_ADDRESS,
            headers: &["Content-Type: application/json", &authorization],
            body: &key_body(name),
        },
        "key",
        Key::of,
    )
}

/// What the second request asks: a key that joins one host once, with no approval by a person, as
/// `tag:agentspace-gpu` alone, for 10 minutes. The device it makes stays when the host is stopped.
fn key_body(name: &str) -> String {
    format!(
        "{{\"keyType\":\"auth\",\"description\":\"{name}\",\"expirySeconds\":600,\"capabilities\":{{\"devices\":{{\"create\":{{\"reusable\":false,\"ephemeral\":false,\"preauthorized\":true,\"tags\":[\"tag:agentspace-gpu\"]}}}}}}}}"
    )
}

/// Whether `text` has the form of an access token: 1 to 1,024 of the characters a bearer token has.
fn is_token(text: &str) -> bool {
    (1..=1024).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~+/=".contains(&b))
}

/// `parts` in one text, made at its full length at once, so that nothing of it is left behind.
fn joined(parts: &[&str]) -> Zeroizing<String> {
    let length = parts.iter().map(|p| p.len()).sum();
    let mut text = Zeroizing::new(String::with_capacity(length));
    for part in parts {
        text.push_str(part);
    }
    text
}

/// One request, as its config holds it.
struct Request<'a> {
    address: &'a str,
    headers: &'a [&'a str],
    body: &'a str,
}

impl Request<'_> {
    /// The config, a line for each setting. Its buffer has room for it all with every byte of a value
    /// escaped, so it never grows.
    fn config(&self) -> Zeroizing<Vec<u8>> {
        let values = self.address.len()
            + self.body.len()
            + self.headers.iter().map(|h| h.len() + 16).sum::<usize>();
        let mut config = Zeroizing::new(Vec::with_capacity(512 + 2 * values));
        setting(&mut config, "url", self.address);
        // `https` alone, and no redirect is followed, since none is asked for.
        setting(&mut config, "proto", "=https");
        config.extend_from_slice(
            b"connect-timeout = 10\nmax-time = 30\nmax-filesize = 65536\nsilent\n",
        );
        for header in self.headers {
            setting(&mut config, "header", header);
        }
        setting(&mut config, "data", self.body);
        config.extend_from_slice(b"write-out = \"\\n%{http_code}\"\n");
        config
    }
}

/// One line of a config, `<name> = "<value>"`, a `"` or a `\` in the value written with a `\` before it.
fn setting(config: &mut Vec<u8>, name: &str, value: &str) {
    config.extend_from_slice(name.as_bytes());
    config.extend_from_slice(b" = \"");
    for byte in value.bytes() {
        if matches!(byte, b'"' | b'\\') {
            config.push(b'\\');
        }
        config.push(byte);
    }
    config.extend_from_slice(b"\"\n");
}

/// Makes one request for `what`, and reads the member `name` of its answer as `read` does.
fn request<T>(
    curl: &Program,
    limit: Duration,
    what: &str,
    request: &Request,
    name: &str,
    read: impl FnOnce(&str) -> Option<T>,
) -> Result<T, String> {
    let ran = limited::run(curl, &ARGUMENTS, Some(request.config()), limit)
        .map_err(|line| crate::provision::log_reason(&line))?;
    let Ran::Ended { code, stdout, cut } = ran else {
        return Err(format!(
            "no answer came within 40 seconds when asked for {what}."
        ));
    };
    if code != Some(0) {
        let code = code.unwrap_or(-1);
        let why = match code {
            6 => " (the server's name was not found)",
            7 => " (the server could not be reached)",
            28 => " (no answer in time)",
            35 => " (no secure connection)",
            60 => " (the server's certificate was refused)",
            _ => "",
        };
        return Err(format!(
            "curl ended with {code} when asked for {what}{why}."
        ));
    }
    let unreadable = || format!("its answer could not be read when asked for {what}.");
    let text = std::str::from_utf8(&stdout).map_err(|_| unreadable())?;
    let (answer, status) = text.rsplit_once('\n').ok_or_else(unreadable)?;
    if status.len() != 3 || !status.bytes().all(|b| b.is_ascii_digit()) {
        return Err(unreadable());
    }
    if status != "200" {
        let advice = match (matches!(status, "400" | "401" | "403"), what == A_TOKEN) {
            (true, true) => {
                " The stored client may have been revoked: agentspace-operator tailscale-client stores another."
            }
            (true, false) => {
                " The stored client needs Write for Auth Keys and the tag tag:agentspace-gpu, which must be in the tailnet's policy."
            }
            (false, _) => "",
        };
        return Err(format!(
            "it answered HTTP {status} when asked for {what}.{advice}"
        ));
    }
    if cut {
        return Err(unreadable());
    }
    member(answer, name).and_then(read).ok_or_else(unreadable)
}

/// The string member `name` of the one JSON object `text` is, borrowed from it, so that no copy is made.
/// `None` for anything else, a string written with an escape and a member given twice included: neither
/// is in a value this reads.
fn member<'t>(text: &'t str, name: &str) -> Option<&'t str> {
    let mut answer = serde_json::Deserializer::from_str(text);
    let found = Member(name).deserialize(&mut answer).ok()?;
    answer.end().ok()?;
    found
}

/// Reads an object for the one string member this names.
struct Member<'n>(&'n str);

impl<'de> DeserializeSeed<'de> for Member<'_> {
    type Value = Option<&'de str>;
    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Member<'_> {
    type Value = Option<&'de str>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut found = None;
        while let Some(is_it) = map.next_key_seed(IsNamed(self.0))? {
            if !is_it {
                map.next_value::<IgnoredAny>()?;
            } else if found.replace(map.next_value::<&'de str>()?).is_some() {
                return Err(de::Error::custom("a member given twice"));
            }
        }
        Ok(found)
    }
}

/// Reads a member's name: whether it is the one this names.
struct IsNamed<'n>(&'n str);

impl<'de> DeserializeSeed<'de> for IsNamed<'_> {
    type Value = bool;
    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<bool, D::Error> {
        d.deserialize_str(self)
    }
}

impl Visitor<'_> for IsNamed<'_> {
    type Value = bool;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a member's name")
    }
    fn visit_str<E: de::Error>(self, name: &str) -> Result<bool, E> {
        Ok(name == self.0)
    }
}
