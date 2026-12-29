//! Embeds the repository's `box\system` in the seam's Linux sync row at build time (docs/operator.md,
//! The platform seam, the sync row; D37's addendum, D101, D138's B1).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! It writes `box_system.rs` into `OUT_DIR`: one `(relative path, include_bytes!)` pair per file
//! that `box_system.files`, the list in this crate, names, sorted by path, with `/` between a
//! path's parts, as `agentspace-sync`'s build script did for the first sync. The files are carried
//! byte for byte as they are in the repository; this script MUST NOT change, filter or read them
//! as anything but bytes.
//!
//! - **Any other file under `box\system` is not embedded**, and gives one `cargo:warning` naming
//!   it, so a cache a tool left, such as a `__pycache__`, never ships through `sync` (#0343).
//! - **A listed file that is missing fails the build.**
//! - **The rule is `src/embed_list.rs`'s**, which the crate's tests also run.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "A panic is how a build script stops the build, so a Linux host's file is never left out unsaid"
)]

#[path = "src/embed_list.rs"]
mod embed_list;

use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest =
        PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let system = manifest.join("..").join("..").join("box").join("system");
    let list_file = manifest.join("box_system.files");
    // Cargo scans a folder named here for any change in it, so a new, changed or removed file
    // rebuilds the crate, and a stray warned about once is warned about again at the next build
    // that reruns this script.
    println!("cargo:rerun-if-changed={}", system.display());
    println!("cargo:rerun-if-changed={}", list_file.display());
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/embed_list.rs");

    let text = fs::read_to_string(&list_file).expect("read box_system.files");
    let listed = embed_list::parse_list(&text).unwrap_or_else(|why| {
        panic!("box_system.files: {why}");
    });
    let plan = embed_list::plan(&system, &listed).unwrap_or_else(|why| {
        panic!("box/system: {why}");
    });
    for stray in &plan.strays {
        println!("cargo:warning=Not embedded, not listed in box_system.files: box/system/{stray}");
    }

    let mut out = String::from(
        "/// `box\\system`'s listed files, as `(path relative to box\\system with '/', bytes)`.\n\
         pub(crate) const BOX_SYSTEM: &[(&str, &[u8])] = &[\n",
    );
    for relative in &plan.embedded {
        let full = system.join(relative);
        println!("cargo:rerun-if-changed={}", full.display());
        let full = full
            .to_str()
            .expect("a box/system path that is not Unicode");
        out.push_str(&format!("    ({relative:?}, include_bytes!({full:?})),\n"));
    }
    out.push_str("];\n");

    let dest = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("box_system.rs");
    fs::write(dest, out).expect("write box_system.rs");
}
