//! The made-up secrets of `tailscale_step.rs`, and its one stand-in program for `ssh` and `curl`.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **A test that starts the stand-in MUST be in a binary of its own, never in the library's** (D162 R2,
//!   #0402): until its exec a started child holds a duplicate of every descriptor open in its process, a
//!   lock that another test holds included, so that test's next look finds the lock held.
//! - **A test MUST NOT print a secret**, though each here is made up.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use agentspace_run::Program;
use agentspace_state::TailscaleClient;
use zeroize::Zeroizing;

#[path = "../common/link.rs"]
mod link;

/// What every made-up secret holds, and the stand-in's stderr.
pub(crate) const MARKER: &str = "T02S08TESTMARKER";
const CLIENT: &str = "tskey-client-kT02S08TESTMARKERid-T02S08TESTMARKERclient";
pub(crate) const TOKEN: &str = "tskey-api-T02S08TESTMARKERtoken";
pub(crate) const KEY: &str = "tskey-auth-kT02S08TESTMARKERkey-abcdefghijkl";

pub(crate) fn client() -> TailscaleClient {
    TailscaleClient::new(Zeroizing::new(CLIENT.to_string()), 0).expect("The client is in form")
}

// ---- The stand-in ----------------------------------------------------------------------------

/// What the stand-in does in one run.
#[derive(Clone)]
pub(crate) struct Said {
    pub(crate) code: i32,
    pub(crate) wait_ms: u64,
    pub(crate) after_ms: u64,
    /// How many `x`s it says before `stdout`.
    pub(crate) before: usize,
    stdout: String,
}

impl Said {
    pub(crate) fn with(code: i32, stdout: &str) -> Said {
        Said {
            code,
            wait_ms: 0,
            after_ms: 0,
            before: 0,
            stdout: stdout.to_string(),
        }
    }

    pub(crate) fn ok(stdout: &str) -> Said {
        Said::with(0, stdout)
    }
}

pub(crate) fn token_answer() -> Said {
    Said::ok(&format!(
        "{{\"access_token\":\"{TOKEN}\",\"token_type\":\"Bearer\",\"expires_in\":3600}}\n200"
    ))
}

pub(crate) fn key_answer() -> Said {
    Said::ok(&format!("{{\"id\":\"k1\",\"key\":\"{KEY}\"}}\n200"))
}

/// The folder the stand-ins are in, and the one program they are links to: built once from its source,
/// beside the test program, so that both are on one disk.
fn built() -> &'static (PathBuf, PathBuf) {
    static BUILT: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
    BUILT.get_or_init(|| {
        const SOURCE: &str = include_str!("stand_in.rs.txt");
        let folder = std::env::current_exe()
            .unwrap()
            .with_file_name("tailscale-stand-in");
        std::fs::create_dir_all(&folder).unwrap();
        let mut hasher = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(SOURCE, &mut hasher);
        let end = std::env::consts::EXE_SUFFIX;
        let hash = std::hash::Hasher::finish(&hasher);
        let program = folder.join(format!("built-{hash:016x}{end}"));
        if program.exists() {
            return (folder, program);
        }
        // Made by a child under a name of this process's, so that no write descriptor to it is ever this
        // process's (#0378), and one that is there is whole.
        let own = folder.join(format!("making-{}{end}", std::process::id()));
        let source = own.with_extension("rs");
        std::fs::write(&source, SOURCE).unwrap();
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let made = Command::new(rustc)
            .args(["--edition", "2024", "--crate-name", "stand_in"])
            .args(["-C", "debuginfo=0", "-o"])
            .args([&own, &source])
            .stdin(Stdio::null())
            .output()
            .expect("rustc starts, to build the stand-in");
        let _ = std::fs::remove_file(&source);
        assert!(
            made.status.success(),
            "The stand-in was not built: {}",
            String::from_utf8_lossy(&made.stderr)
        );
        // Another run can have made it first, which is as good.
        link::put_in_place(&own, &program);
        (folder, program)
    })
}

/// One stand-in program in a folder of its own, with what it does in each of its runs in turn.
pub(crate) struct StandIn {
    folder: tempfile::TempDir,
    path: PathBuf,
}

impl StandIn {
    pub(crate) fn new(name: &str, says: &[Said]) -> StandIn {
        let (parent, program) = built();
        let folder = tempfile::Builder::new()
            .prefix("case-")
            .tempdir_in(parent)
            .unwrap();
        let path = folder
            .path()
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        assert!(
            link::link(program, &path).expect("The stand-in is linked"),
            "Something is in the case's folder already"
        );
        let stand_in = StandIn { folder, path };
        for (n, said) in says.iter().enumerate() {
            let plan = format!(
                "{} {} {} {}\n{}",
                said.code, said.wait_ms, said.before, said.after_ms, said.stdout
            );
            std::fs::write(stand_in.file(n + 1, "plan"), plan).unwrap();
        }
        stand_in
    }

    pub(crate) fn program(&self) -> Program {
        Program::default(self.path.clone())
    }

    fn file(&self, n: usize, what: &str) -> PathBuf {
        PathBuf::from(format!("{}.{n}.{what}", self.path.display()))
    }

    fn read(&self, n: usize, what: &str) -> String {
        std::fs::read_to_string(self.file(n, what)).unwrap_or_default()
    }

    /// How many times it was started, but for a run that was ended before it had recorded its arguments.
    pub(crate) fn runs(&self) -> usize {
        (1..).take_while(|n| self.file(*n, "args").exists()).count()
    }

    pub(crate) fn args(&self, n: usize) -> Vec<String> {
        self.read(n, "args").lines().map(str::to_string).collect()
    }

    pub(crate) fn stdin(&self, n: usize) -> String {
        self.read(n, "stdin")
    }

    /// Fails when an argument or an environment of any run held a secret, or a file but the plans and
    /// the stdins this made holds one.
    pub(crate) fn check_secrecy(&self) {
        for entry in std::fs::read_dir(self.folder.path()).unwrap() {
            let path = entry.unwrap().path();
            let end = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            assert_ne!(end, "leak", "A secret was in an environment");
            if path == self.path || end == "plan" || end == "stdin" {
                continue;
            }
            assert!(
                !holds(&path),
                "A secret was in an argument, or left in a file"
            );
        }
    }
}

/// Whether a file holds the marker.
fn holds(path: &Path) -> bool {
    String::from_utf8_lossy(&std::fs::read(path).unwrap()).contains(MARKER)
}
