//! Embeds the repository's `box/windows` in the crate at build time (docs/operator.md, sync on a
//! Windows host; D96, D101, D138's B1).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! It writes `box_windows.rs` into `OUT_DIR`: one `(relative path, include_bytes!)` pair per file
//! that `box_windows.files`, the list in this crate, names, sorted by path, with `/` between a
//! path's parts. The tracked files of the top-level `tests` folder are named in the list as
//! excluded (`!tests/<file>`), file by file, so they are not embedded and not warned about, since
//! `sync` MUST NOT carry them (operator.md, The host agent's files: the tests are not installed).
//! This script has no folder, pattern or name of its own that it leaves out. The files are
//! carried byte for byte as they are in the checkout; this script MUST NOT change, filter or read
//! them as anything but bytes.
//!
//! - **Any other file under `box/windows` is not embedded**, and gives one `cargo:warning` naming
//!   it, so a cache a tool left never ships through `sync` (#0343).
//! - **A listed file that is missing fails the build.** A file added to `box/windows` MUST be
//!   added to the list in the same change, since this script no longer finds it by itself.
//! - **The rule is `src/embed_list.rs`'s**, which the crate's tests also run.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "A panic is how a build script stops the build, so a Windows host's file is never left out unsaid"
)]

#[path = "src/embed_list.rs"]
mod embed_list;

use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest =
        PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let windows = manifest.join("..").join("..").join("box").join("windows");
    let list_file = manifest.join("box_windows.files");
    // Cargo scans a folder named here for any change in it, so a new, changed or removed file
    // rebuilds the crate, and a stray warned about once is warned about again at the next build
    // that reruns this script.
    println!("cargo:rerun-if-changed={}", windows.display());
    println!("cargo:rerun-if-changed={}", list_file.display());
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/embed_list.rs");

    let text = fs::read_to_string(&list_file).expect("read box_windows.files");
    let listed = embed_list::parse_list(&text).unwrap_or_else(|why| {
        panic!("box_windows.files: {why}");
    });
    let plan = embed_list::plan(&windows, &listed).unwrap_or_else(|why| {
        panic!("box/windows: {why}");
    });
    for stray in &plan.strays {
        println!(
            "cargo:warning=Not embedded, not listed in box_windows.files: box/windows/{stray}"
        );
    }

    let mut out = String::from(
        "/// `box/windows`'s listed files, as `(path relative to box/windows with '/', bytes)`, \
         sorted by path.\n\
         pub(crate) const BOX_WINDOWS: &[(&str, &[u8])] = &[\n",
    );
    for relative in &plan.embedded {
        let full = windows.join(relative);
        println!("cargo:rerun-if-changed={}", full.display());
        let full = full
            .to_str()
            .expect("a box/windows path that is not Unicode");
        out.push_str(&format!("    ({relative:?}, include_bytes!({full:?})),\n"));
    }
    out.push_str("];\n");

    let dest = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("box_windows.rs");
    fs::write(dest, out).expect("write box_windows.rs");
}
