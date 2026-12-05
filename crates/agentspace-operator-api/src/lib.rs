//! The pinned boundary of the operator's crates (docs/operator.md; D42).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! The architect committed this crate before v0.06-T01 from the pin on cards #0111 to #0114, so
//! that the T01 stories implement and call it at the same time. A change to it is the
//! architect's. It holds no logic but the one conversion the pin gives.

#![forbid(unsafe_code)]

use std::path::PathBuf;

mod platform;
pub use platform::{
    Bootstrap, HostPlatform, LocalswimTarget, PatchMessages, ScriptDelivery, SyncPlan,
};

/// What the program reads from its environment once, as it starts, so that a library reads none
/// but the test seam's (operator.md, The test seam).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    /// `USERPROFILE` (docs/state.md, The home folder).
    pub home: PathBuf,
    /// `LOCALAPPDATA`, or `None` when it is unset or empty (operator.md, Environment variables).
    pub local_app_data: Option<PathBuf>,
    /// `SystemRoot`, from which every `%SystemRoot%` path is built (operator.md, Programs it
    /// starts, A-24).
    pub system_root: PathBuf,
    /// Whether `AGENTSPACE_NESTED` was set and not empty as the program started.
    pub nested: bool,
}

/// A person's command, or the ProxyCommand's caller mode (operator.md, What a caller sees).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Person,
    Caller,
}

/// The caller's three progress lines, in the order they print (operator.md, What a caller sees).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallerLine {
    /// `Starting the host...`
    Starting,
    /// `Waiting for the host to be ready...`
    Waiting,
    /// `The host is ready.`
    Ready,
}

/// How a command speaks. Everything it prints goes to stderr (operator.md, Streams).
pub trait Say {
    /// The mode the command runs in.
    fn mode(&self) -> Mode;
    /// A person's progress line; in caller mode, `caller`'s line instead, at most once per run,
    /// and nothing for `None`. `-Quiet` suppresses both.
    fn progress(&self, person: &str, caller: Option<CallerLine>);
    /// A warning, which starts `agentspace: `; in caller mode, rewritten as What a caller sees
    /// gives it (`the instance` to `the host`). `-Quiet` suppresses it.
    fn warning(&self, person: &str);
    /// Backend detail, printed only in caller mode with `AGENTSPACE_DIAGNOSTIC` set.
    fn detail(&self, text: &str);
}

/// Which of the caller's failure lines replaces a person's (operator.md, What a caller sees).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallerFailure {
    /// The person's message, unchanged: #0034's sign-in message, a usage error, an `-Alias`
    /// refusal.
    Same,
    /// `agentspace: The host is not available, and could not be started.`
    NotAvailable,
    /// `agentspace: The host was not ready within 15 minutes; try again later.`
    NotReady,
    /// `agentspace: Could not reach the host. Set AGENTSPACE_DIAGNOSTIC=1 and connect again to
    /// see why.`
    CouldNotReach,
}

/// A failed command: the one line it prints, and the caller's line in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// The person's whole message, starting `agentspace: `.
    pub message: String,
    /// The caller's line that replaces it in caller mode.
    pub caller: CallerFailure,
}

/// What the operator does with an AWS CLI call's output (operator.md, Calls by command).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    /// `--output json`, parsed and returned.
    Json,
    /// Streamed as the CLI writes it, its error text still scanned for the sign-in test
    /// (`cloudformation deploy`).
    PassThrough,
    /// Not read, and its exit code not checked (`ec2 wait instance-stopped`).
    Ignore,
    /// `--output json`, the exit code checked like any call's and failing under AWS failures
    /// exactly as the others do, the answer never parsed: `ec2 start-instances`,
    /// `ec2 stop-instances` and `ec2 modify-volume` (operator.md, The AWS side, What is read from
    /// each answer: "not read beyond their exit code").
    Checked,
}

/// The one AWS region every call names, as a literal, for `concat!` in a help text or a message
/// built at compile time (D107, D111). **It MUST be the only place the region is written in product
/// code**: [`REGION`] is made from it, and every crate that calls AWS or names the region reads one
/// or the other from here. The region is not configurable.
#[macro_export]
macro_rules! region {
    () => {
        "us-east-2"
    };
}

/// The region every AWS call passes as `--region`, and every message and help line names: the
/// one literal [`region!`] expands to.
pub const REGION: &str = region!();

/// One AWS CLI call. The runner adds `--region <REGION>` and `--output json`, in gap FB-07's
/// order. The call's shape decides `--output json`, not its [`Output`]: every call passes it but
/// `cloudformation deploy` and `ec2 wait instance-stopped` (operator.md, AWS failures).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Call<'a> {
    pub service: &'a str,
    pub operation: &'a str,
    /// The operation's own arguments, in the order Calls by command gives them.
    pub args: &'a [&'a str],
    pub output: Output,
}

/// Why an AWS CLI call failed (operator.md, AWS failures).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AwsError {
    /// The sign-in has expired or is missing (#0034).
    SignIn,
    /// Any other failure: the CLI's own error text, trimmed.
    Failed(String),
    /// The program could not be run: the whole `agentspace: ` message.
    CannotRun(String),
}

/// The AWS CLI, or the program `AGENTSPACE_AWS_CMD` names (operator.md, The test seam).
pub trait Aws {
    /// The parsed answer for [`Output::Json`], `Value::Null` otherwise.
    fn call(&self, call: &Call) -> Result<serde_json::Value, AwsError>;
}

/// ssh and scp: Windows OpenSSH by full path, or the programs the test seam names
/// (operator.md, Programs it starts).
pub trait Remote {
    /// One ssh with `options`, then the remote command as one argument, the last; its stdout and
    /// stderr the operator's. Returns its exit code.
    fn ssh(&self, options: &[&str], remote_command: Option<&str>) -> Result<i32, Failure>;
    /// [`Remote::ssh`], with its stderr read line by line (D138 S1, "Ruled again for #0350"): each
    /// line is passed to the operator's own stderr unchanged, as it arrives, and then to `on_line`,
    /// without its line ending. A real implementation MUST NOT hold the stream back until the
    /// program ends; see [`pass_lines`]. The provided body starts the program as [`Remote::ssh`]
    /// does and never calls `on_line`, for a stand-in that has no stderr to read.
    fn ssh_watching_stderr(
        &self,
        options: &[&str],
        remote_command: Option<&str>,
        on_line: &mut dyn FnMut(&[u8]),
    ) -> Result<i32, Failure> {
        let _ = on_line;
        self.ssh(options, remote_command)
    }
    /// One scp with `args`; its stdout and stderr the operator's. Returns its exit code.
    fn scp(&self, args: &[&str]) -> Result<i32, Failure>;
}

/// Copies `reader` to `writer` one line at a time (D138 S1): each line, with its line ending, is
/// written and flushed as soon as it is read, then given to `on_line` without its `\n` or `\r\n`.
/// The bytes are never decoded, so a line that is not UTF-8 passes through unchanged, and a last
/// line with no line feed is passed and given too. A read error ends the copy; a write error does
/// not stop it, since a closed stderr MUST NOT make the program's own stream stall.
pub fn pass_lines<R: std::io::Read, W: std::io::Write>(
    reader: R,
    writer: &mut W,
    on_line: &mut dyn FnMut(&[u8]),
) {
    use std::io::BufRead;
    let mut reader = std::io::BufReader::new(reader);
    let mut line = Vec::new();
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let _ = writer.write_all(&line);
        let _ = writer.flush();
        let mut text = line.as_slice();
        if let Some(rest) = text.strip_suffix(b"\n") {
            text = rest.strip_suffix(b"\r").unwrap_or(rest);
        }
        on_line(text);
    }
}

/// #0034's message, exactly (operator.md, AWS failures).
pub const SIGN_IN_MESSAGE: &str = "agentspace: AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry.";

impl From<AwsError> for Failure {
    fn from(e: AwsError) -> Self {
        match e {
            AwsError::SignIn => Failure {
                message: SIGN_IN_MESSAGE.to_string(),
                caller: CallerFailure::Same,
            },
            AwsError::Failed(text) => Failure {
                message: format!("agentspace: {text}"),
                caller: CallerFailure::CouldNotReach,
            },
            AwsError::CannotRun(message) => Failure {
                message,
                caller: CallerFailure::CouldNotReach,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    /// What [`super::pass_lines`] did, in the order it did it.
    #[derive(Debug, PartialEq, Eq)]
    enum Event {
        Write(Vec<u8>),
        Flush,
        Line(Vec<u8>),
    }

    /// A writer that records each write and each flush in the events it shares with `on_line`.
    struct Recorder(Rc<RefCell<Vec<Event>>>);

    impl std::io::Write for Recorder {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.borrow_mut().push(Event::Write(buf.to_vec()));
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            self.0.borrow_mut().push(Event::Flush);
            Ok(())
        }
    }

    /// D138 S1, condition 1: each line is written and flushed before it is given to `on_line`, and
    /// before the next line is read, so nothing is held back until the stream ends: write 1,
    /// flush, line 1, write 2, flush, line 2, and so on, a last line with no line feed included.
    /// (plant passthru-held)
    #[test]
    fn each_line_is_written_and_flushed_before_it_is_given_and_before_the_next() {
        let events = Rc::new(RefCell::new(Vec::new()));
        let mut writer = Recorder(Rc::clone(&events));
        let input: &[u8] = b"one\ntwo\r\nthree";
        super::pass_lines(input, &mut writer, &mut |line| {
            events.borrow_mut().push(Event::Line(line.to_vec()))
        });
        let want = vec![
            Event::Write(b"one\n".to_vec()),
            Event::Flush,
            Event::Line(b"one".to_vec()),
            Event::Write(b"two\r\n".to_vec()),
            Event::Flush,
            Event::Line(b"two".to_vec()),
            Event::Write(b"three".to_vec()),
            Event::Flush,
            Event::Line(b"three".to_vec()),
        ];
        assert_eq!(*events.borrow(), want);
    }
}
