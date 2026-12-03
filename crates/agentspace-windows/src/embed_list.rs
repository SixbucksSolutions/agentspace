//! Which files of a folder a build script embeds (D138, B1): exactly the ones a list in the crate
//! names.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! `build.rs` includes this file with `#[path]`, and the crate's tests compile it as a module, so
//! one piece of code is both what the build runs and what the unit tests below check. It reads
//! folders and nothing else: it prints nothing, reads no file's contents and writes nothing.
//!
//! - **A listed file that is not in the folder is an error**, and the build MUST fail on it.
//! - **Any other file under the folder is a stray.** It MUST NOT be embedded, and the build gives
//!   one `cargo:warning` naming it. A stray is typically a cache a tool left, such as a
//!   `__pycache__` (#0343).
//! - **A line `!<path>` names a tracked file the crate deliberately does not carry.** It is not
//!   embedded and is not a stray, so the build does not warn about it. It MUST be in the folder,
//!   and a file that is both listed and excluded is an error. Nothing else is left out of the
//!   strays: no folder, no pattern, no name in code. A file planted beside an excluded one, such
//!   as a cache, is a stray and is warned about like any other.
//! - **Every path is relative to the folder, with `/` between its parts**, so a message never
//!   carries an absolute path, which holds the user's profile name.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// What a folder holds, set against a list.
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    /// The listed files, sorted by path: the embedded set.
    pub embedded: Vec<String>,
    /// The files under the folder that are not listed, sorted by path.
    pub strays: Vec<String>,
}

/// A list file's text, read: the files to embed and the files named as left out.
#[derive(Debug, PartialEq, Eq)]
pub struct Listing {
    /// The paths to embed, in the list's order.
    pub embedded: Vec<String>,
    /// The paths named `!<path>`: tracked files the crate does not carry, in the list's order.
    pub excluded: Vec<String>,
}

/// The paths of a list file's text: one per line, a path starting `!` being an excluded one, with
/// blank lines and lines starting `#` left out. A path with a backslash, a leading `/`, an empty
/// part or a `..` part, a path named twice, a path both listed and excluded, and a list with no
/// file to embed are errors.
pub fn parse_list(text: &str) -> Result<Listing, String> {
    let mut embedded: Vec<String> = Vec::new();
    let mut excluded: Vec<String> = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (path, into) = match line.strip_prefix('!') {
            Some(path) => (path, &mut excluded),
            None => (line, &mut embedded),
        };
        let bad =
            path.contains('\\') || path.split('/').any(|part| part.is_empty() || part == "..");
        if bad {
            return Err(format!(
                "Line {} of the list is not a relative path",
                number + 1
            ));
        }
        into.push(path.to_string());
    }
    let mut seen = BTreeSet::new();
    for path in embedded.iter().chain(excluded.iter()) {
        if !seen.insert(path.as_str()) {
            return Err(format!("{path} is named twice"));
        }
    }
    if embedded.is_empty() {
        return Err("The list names no file".to_string());
    }
    Ok(Listing { embedded, excluded })
}

/// The embedded set and the strays of `root`, for what `listing` names.
pub fn plan(root: &Path, listing: &Listing) -> Result<Plan, String> {
    for path in &listing.embedded {
        if !root.join(path).is_file() {
            return Err(format!("The listed file {path} is not in the folder"));
        }
    }
    for path in &listing.excluded {
        if !root.join(path).is_file() {
            return Err(format!("The excluded file {path} is not in the folder"));
        }
    }
    let mut found = BTreeSet::new();
    walk(root, "", &mut found)?;
    let named: BTreeSet<&str> = listing
        .embedded
        .iter()
        .chain(listing.excluded.iter())
        .map(String::as_str)
        .collect();
    let strays = found
        .into_iter()
        .filter(|path| !named.contains(path.as_str()))
        .collect();
    let mut embedded = listing.embedded.clone();
    embedded.sort();
    Ok(Plan { embedded, strays })
}

/// Every file under `dir`, as its path relative to the root with `/`.
fn walk(dir: &Path, prefix: &str, found: &mut BTreeSet<String>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|_| "A folder to embed cannot be read".to_string())?;
    for entry in entries {
        let entry = entry.map_err(|_| "A folder's entry cannot be read".to_string())?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "A name under the folder is not Unicode".to_string())?;
        let kind = entry
            .file_type()
            .map_err(|_| format!("The type of {name} cannot be read"))?;
        let relative = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        if kind.is_dir() {
            walk(&entry.path(), &relative, found)?;
        } else {
            found.insert(relative);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    /// A throwaway folder under the temp folder, removed when it drops.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Folder {
            let path = std::env::temp_dir().join(format!(
                "as-embed-list-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::SeqCst)
            ));
            fs::create_dir_all(&path).unwrap();
            Folder(path)
        }

        fn file(&self, relative: &str) {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"x").unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn list(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|p| p.to_string()).collect()
    }

    fn listing(embedded: &[&str], excluded: &[&str]) -> Listing {
        Listing {
            embedded: list(embedded),
            excluded: list(excluded),
        }
    }

    #[test]
    fn a_planted_cache_is_not_embedded_and_is_named_as_a_stray() {
        let folder = Folder::new();
        folder.file("install.sh");
        folder.file("sub/tool");
        folder.file("__pycache__/x.pyc");
        folder.file("sub/__pycache__/y.pyc");
        let got = plan(&folder.0, &listing(&["sub/tool", "install.sh"], &[])).unwrap();
        assert_eq!(got.embedded, list(&["install.sh", "sub/tool"]));
        assert_eq!(
            got.strays,
            list(&["__pycache__/x.pyc", "sub/__pycache__/y.pyc"])
        );
    }

    #[test]
    fn a_folder_that_holds_only_the_listed_files_has_no_stray() {
        let folder = Folder::new();
        folder.file("a");
        folder.file("b/c");
        let got = plan(&folder.0, &listing(&["a", "b/c"], &[])).unwrap();
        assert_eq!(got.embedded, list(&["a", "b/c"]));
        assert!(got.strays.is_empty());
    }

    #[test]
    fn a_listed_file_that_is_missing_is_an_error_naming_it() {
        let folder = Folder::new();
        folder.file("a");
        let err = plan(&folder.0, &listing(&["a", "gone.sh"], &[])).unwrap_err();
        assert!(err.contains("gone.sh"), "{err}");
        // A listed folder is not a listed file.
        folder.file("d/inner");
        assert!(plan(&folder.0, &listing(&["d"], &[])).is_err());
    }

    #[test]
    fn an_excluded_file_is_no_stray_and_a_file_planted_beside_it_is() {
        let folder = Folder::new();
        folder.file("a");
        folder.file("tests/t1");
        folder.file("tests/x.pyc");
        folder.file("deep/tests/t2");
        let got = plan(&folder.0, &listing(&["a"], &["tests/t1"])).unwrap();
        assert_eq!(got.embedded, list(&["a"]));
        // Only the file the list names is left out: not its folder, and not a folder of that name
        // below.
        assert_eq!(got.strays, list(&["deep/tests/t2", "tests/x.pyc"]));
    }

    #[test]
    fn a_planted_cache_in_the_excluded_files_folder_is_warned_about_and_not_embedded() {
        // The windows crate's case: box/windows/tests is tracked and left out by name, file by
        // file, so a cache planted in it is a stray like one anywhere else.
        let folder = Folder::new();
        folder.file("install.ps1");
        folder.file("tests/test-a.ps1");
        folder.file("tests/x.pyc");
        let read = parse_list("install.ps1\n!tests/test-a.ps1\n").unwrap();
        let got = plan(&folder.0, &read).unwrap();
        assert_eq!(got.embedded, list(&["install.ps1"]));
        assert_eq!(got.strays, list(&["tests/x.pyc"]));
    }

    #[test]
    fn an_excluded_file_that_is_missing_is_an_error_naming_it() {
        let folder = Folder::new();
        folder.file("a");
        let err = plan(&folder.0, &listing(&["a"], &["tests/gone"])).unwrap_err();
        assert!(err.contains("tests/gone"), "{err}");
    }

    #[test]
    fn a_list_is_read_one_path_a_line_and_a_bang_excludes() {
        let text = "# A comment\n\nb/c\r\na\n!t/x\n";
        let got = parse_list(text).unwrap();
        assert_eq!(got.embedded, list(&["b/c", "a"]));
        assert_eq!(got.excluded, list(&["t/x"]));
        for bad in [
            "/a",
            "a\\b",
            "a//b",
            "../a",
            "a/..",
            "a\na",
            "!/a",
            "a\n!",
            "a\n!x/..",
            "b\n!b",
            "b\n!x\n!x",
        ] {
            assert!(parse_list(bad).is_err(), "{bad:?} MUST be refused");
        }
        assert!(parse_list("# Only a comment\n").is_err());
        assert!(parse_list("!only/excluded\n").is_err());
        assert!(parse_list("").is_err());
    }
}
