//! The one stand-in program of `two_connections.rs` and `sync_and_bootstrap.rs`, for `ssh`, `scp` and `go`
//! (`stand_in.rs.txt`).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **A test that starts the stand-in MUST be in a binary of its own, never in the library's** (D162 R2,
//!   #0402): until its exec a started child holds a duplicate of every descriptor open in its process, a
//!   lock that another test holds included.
//! - **The program is linked, never copied**, so that no write descriptor to it is ever this process's
//!   (#0378).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

#[path = "../common/link.rs"]
mod link;

/// The folder the cases are in, and the program they link to: built once from its source, beside the test
/// program, so that both are on one disk.
fn built() -> &'static (PathBuf, PathBuf) {
    static BUILT: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
    BUILT.get_or_init(|| {
        const SOURCE: &str = include_str!("stand_in.rs.txt");
        let folder = std::env::current_exe()
            .unwrap()
            .with_file_name("two-connections-stand-in");
        std::fs::create_dir_all(&folder).unwrap();
        let mut hasher = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(SOURCE, &mut hasher);
        let end = std::env::consts::EXE_SUFFIX;
        let hash = std::hash::Hasher::finish(&hasher);
        let program = folder.join(format!("built-{hash:016x}{end}"));
        if program.exists() {
            return (folder, program);
        }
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
        link::put_in_place(&own, &program);
        (folder, program)
    })
}

/// A new folder for one case, beside the built stand-in.
pub(crate) fn case_folder() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("case-")
        .tempdir_in(&built().0)
        .unwrap()
}

/// Links the stand-in at `path`, whose folder MUST be there.
pub(crate) fn place(path: &Path) {
    assert!(
        link::link(&built().1, path).expect("The stand-in is linked"),
        "Something is in the case's folder already"
    );
}
