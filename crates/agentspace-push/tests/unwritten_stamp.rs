//! A push that the host confirms and whose stamp cannot be written says so twice (#0683; D252 A12): the
//! "Could not send" warning as before, and then which step of the stamp's write failed, with the
//! system's own number. The files are real ones in a throwaway home, and the system itself refuses the
//! stamp; DPAPI and the ssh are stand-ins. Every value is made up.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.

use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use agentspace_operator_api::{CallerLine, Context, Mode, Say};
use agentspace_push::{
    COULD_NOT_SEND, FileRead, Files, Outcome, Seams, SshResult, SshRun, StdFiles, SystemFiles,
    Unprotect, Zeroizing, push_with_host, stamp_path_for,
};
use agentspace_state::{Unwritten, WriteFailure};
use sha2::{Digest, Sha256};

const INSTANCE: &str = "i-0123456789abcdef0";
const HOST: &str = "alpha";
const ZONE: &str = "Etc/UTC";
/// A made-up Bot token of the pinned shape: 43 characters of base64url.
const TOKEN: &str = "dummy-_Zk3Qp9xL2mVb7RtYw5NcHs8DfGa1JeUo0iX4";

/// The number of the refusal that a direct call met, as a message names it.
fn number_of<T>(direct: io::Result<T>) -> String {
    let code = match direct {
        Ok(_) => panic!("The system did not refuse the direct call"),
        Err(e) => e.raw_os_error().expect("The system gives a number"),
    };
    numbered(code)
}

fn numbered(code: i32) -> String {
    if cfg!(windows) {
        format!("Windows error {code}")
    } else {
        format!("error {code}")
    }
}

#[derive(Default)]
struct Warnings(RefCell<Vec<String>>);

impl Say for Warnings {
    fn mode(&self) -> Mode {
        Mode::Person
    }
    fn progress(&self, _: &str, _: Option<CallerLine>) {}
    fn warning(&self, person: &str) {
        self.0.borrow_mut().push(person.to_string());
    }
    fn detail(&self, _: &str) {}
}

/// DPAPI's stand-in: every blob is the made-up token.
struct Decrypts;

impl Unprotect for Decrypts {
    fn unprotect(&self, _: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
        Some(Zeroizing::new(
            TOKEN.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        ))
    }
}

/// An ssh whose host confirms what it was sent: the content's hash, and the zone.
struct Confirms;

impl SshRun for Confirms {
    fn run(&self, _: &[&str], stdin: &[u8]) -> SshResult {
        let hash: String = Sha256::digest(stdin)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        SshResult::Exited {
            code: 0,
            stdout: format!("{hash}  -\nzone {ZONE}\n").into_bytes(),
        }
    }
}

/// The real reads, and a stamp that is refused with what a case gives.
struct Refuses(Unwritten);

impl Files for Refuses {
    fn read(&self, path: &Path) -> FileRead {
        StdFiles.read(path)
    }
    fn write_stamp(&self, _: &Path, _: &[u8]) -> Result<(), Unwritten> {
        Err(self.0)
    }
}

/// A throwaway home with localswim's receipt and credential.
struct Home {
    folder: tempfile::TempDir,
}

impl Home {
    fn new() -> Home {
        let folder = tempfile::tempdir().unwrap();
        let lad = folder.path().join("lad");
        let credentials = folder.path().join("credentials");
        fs::create_dir_all(lad.join("localswim-v2")).unwrap();
        fs::create_dir_all(&credentials).unwrap();
        fs::create_dir_all(folder.path().join("home")).unwrap();
        let receipt = serde_json::json!({
            "base": "http://127.0.0.1:8811",
            "credential_directory": credentials.to_str().unwrap(),
        });
        fs::write(
            lad.join("localswim-v2").join("service.json"),
            receipt.to_string(),
        )
        .unwrap();
        // A DPAPI blob's head (version, provider, master key, user scope) and a made-up payload.
        let blob = format!(
            "01000000d08c9ddf0115d1118c7a00c04fc297eb01000000{}00000000{}",
            "11".repeat(16),
            "12ab"
        );
        let bot = serde_json::json!({
            "format": "localswim-credential",
            "format_version": 1,
            "role": "bot",
            "token_dpapi_hex": blob,
        });
        fs::write(credentials.join("bot.json"), bot.to_string()).unwrap();
        Home { folder }
    }

    fn context(&self) -> Context {
        Context {
            home: self.folder.path().join("home"),
            local_app_data: Some(self.folder.path().join("lad")),
            system_root: self.folder.path().join("root"),
            nested: false,
        }
    }

    fn stamp(&self) -> PathBuf {
        stamp_path_for(&self.context(), HOST)
    }

    /// One push with `files`: how it ended, and its warnings.
    fn push(&self, files: &dyn Files) -> (Outcome, Vec<String>) {
        let say = Warnings::default();
        let seams = Seams {
            files,
            unprotect: &Decrypts,
            ssh: &Confirms,
            zone: &|| Some(ZONE.to_string()),
        };
        let outcome = push_with_host(
            &self.context(),
            &say,
            INSTANCE,
            "agentspace",
            false,
            &seams,
            HOST,
        );
        (outcome, say.0.into_inner())
    }

    /// The push ends as "Could not send", and says exactly that and then why.
    fn assert_refused(&self, files: &dyn Files, why: &str) {
        let (outcome, warnings) = self.push(files);
        assert_eq!(outcome, Outcome::CouldNotSend);
        assert_eq!(
            warnings,
            [
                COULD_NOT_SEND.to_string(),
                format!("agentspace: The push's stamp could not be written: {why}."),
            ]
        );
    }
}

/// Both of the crate's own writers of the stamp.
const WRITERS: [(&str, &dyn Files); 2] = [("StdFiles", &StdFiles), ("SystemFiles", &SystemFiles)];

#[test]
fn the_push_of_these_stand_ins_is_confirmed_and_its_stamp_written() {
    for (name, files) in WRITERS {
        let home = Home::new();
        let (outcome, warnings) = home.push(files);
        assert_eq!(outcome, Outcome::Pushed, "{name}");
        assert_eq!(warnings, Vec::<String>::new(), "{name}");
        assert!(home.stamp().is_file(), "{name}");
    }
}

#[test]
fn a_file_in_the_folders_place_names_the_folder_and_the_number() {
    for (_, files) in WRITERS {
        let home = Home::new();
        let folder = home.stamp().parent().unwrap().to_path_buf();
        fs::create_dir_all(folder.parent().unwrap()).unwrap();
        fs::write(&folder, b"not a folder").unwrap();
        let n = number_of(fs::create_dir_all(&folder));
        home.assert_refused(files, &format!("the folder could not be made: {n}"));
    }
}

#[test]
fn a_folder_in_the_stamps_place_is_said_and_has_no_number() {
    for (_, files) in WRITERS {
        let home = Home::new();
        fs::create_dir_all(home.stamp()).unwrap();
        home.assert_refused(files, "a folder is where the file belongs");
    }
}

/// A folder that takes no new file (mode 0555), writable again when this is dropped.
#[cfg(unix)]
struct ReadOnlyFolder(PathBuf);

#[cfg(unix)]
impl ReadOnlyFolder {
    fn set(path: &Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }
    fn new(path: &Path) -> ReadOnlyFolder {
        ReadOnlyFolder::set(path, 0o555);
        ReadOnlyFolder(path.to_path_buf())
    }
}

#[cfg(unix)]
impl Drop for ReadOnlyFolder {
    fn drop(&mut self) {
        ReadOnlyFolder::set(&self.0, 0o755);
    }
}

#[cfg(unix)]
#[test]
fn a_folder_that_takes_no_new_file_names_the_temporary_file_and_the_number() {
    for (_, files) in WRITERS {
        let home = Home::new();
        let folder = home.stamp().parent().unwrap().to_path_buf();
        fs::create_dir_all(&folder).unwrap();
        let _read_only = ReadOnlyFolder::new(&folder);
        let direct = fs::File::create_new(folder.join("probe"));
        if direct.is_ok() {
            println!("Skipped: the system refuses this user nothing, as root");
            return;
        }
        let n = number_of(direct);
        home.assert_refused(files, &format!("the temporary file could not be made: {n}"));
    }
}

/// A file made read-only, writable again when this is dropped.
#[cfg(windows)]
struct ReadOnlyFile(PathBuf);

#[cfg(windows)]
impl ReadOnlyFile {
    fn set(path: &Path, on: bool) {
        let mut permissions = fs::metadata(path).unwrap().permissions();
        permissions.set_readonly(on);
        fs::set_permissions(path, permissions).unwrap();
    }
    fn new(path: &Path) -> ReadOnlyFile {
        ReadOnlyFile::set(path, true);
        ReadOnlyFile(path.to_path_buf())
    }
}

#[cfg(windows)]
impl Drop for ReadOnlyFile {
    fn drop(&mut self) {
        ReadOnlyFile::set(&self.0, false);
    }
}

#[cfg(windows)]
#[test]
fn a_read_only_stamp_cannot_be_replaced_and_the_number_is_named() {
    for (_, files) in WRITERS {
        let home = Home::new();
        let stamp = home.stamp();
        fs::create_dir_all(stamp.parent().unwrap()).unwrap();
        fs::write(&stamp, b"old").unwrap();
        let _read_only = ReadOnlyFile::new(&stamp);
        let n = number_of(fs::OpenOptions::new().write(true).open(&stamp));
        home.assert_refused(files, &format!("the file could not be replaced: {n}"));
        assert_eq!(fs::read(&stamp).unwrap(), b"old");
    }
}

/// A stand-in's refusal reaches the warning as it was given: each kind of step, with a number and with
/// none.
#[test]
fn a_refusal_from_a_stand_in_is_named_as_it_was_given() {
    let cases = [
        (
            Unwritten::File(WriteFailure::CannotWriteTemporary(Some(28))),
            format!("the temporary file could not be written: {}", numbered(28)),
        ),
        (
            Unwritten::CannotMakeFolder(None),
            "the folder could not be made".to_string(),
        ),
    ];
    for (why, words) in cases {
        let home = Home::new();
        home.assert_refused(&Refuses(why), &words);
        assert!(!home.stamp().exists());
    }
}
