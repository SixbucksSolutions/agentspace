//! The operator's key and certificate for a host (docs/state.md, "A host's folder" and "The
//! operator's key and certificate"; docs/decisions.md, D47 and D55).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The files are in `<home>\.agentspace\hosts\<project>\`**: `id_ed25519`, `id_ed25519.pub` and
//!   `id_ed25519-cert.pub`. `home` is the caller's, `USERPROFILE`, as for a lease. **From v0.12 the
//!   folder is `hosts\<host name>\`** (D91; docs/state.md, "A host's folder"), and
//!   [`ensure_operator_key_for`] and [`sign_operator_certificate_for`] take the host's name and,
//!   for the certificate, its principal, the login user the platform seam gives (pin P12 of
//!   v0.12-T03). The project-only pair keeps its signature and its bytes, and means `linux/arm64`,
//!   whose host name is its project: principal `ubuntu`, key ID `operator-<project>`.
//! - **A host name MUST be one of D91's**, a project as the host registry names it, or that project,
//!   `.` and `linux-amd64` or `windows-amd64`; `linux-arm64` names no host. Anything else is refused
//!   in agentspace's own words, and nothing is read or written.
//! - **This module takes no lock.** The caller holds the host registry lock around
//!   [`ensure_operator_key`], so two commands never make two keys (state.md, "The operator's key
//!   and certificate"). [`sign_operator_certificate`] needs no lock: each call signs a copy under
//!   its own name and moves it over the certificate in one rename.
//! - **An existing key MUST NOT be replaced.** A key that does not load with an empty passphrase, or
//!   is not ed25519, is a failure, and a person removes it.
//! - **The key is made, signed and its rules set by the lease code** (`new_key`,
//!   `sign_certificate_commented`, `load_ca`, and `platform::create_private_file`), never by a copy
//!   of it.
//! - **A message MUST be in agentspace's own words:** no path outside the home, no user name, and no
//!   other program's or library's error text. A file is named in its home-relative form,
//!   `~/.agentspace/hosts/<project>/id_ed25519`.
//! - **Nothing here writes to stdout or stderr, and nothing panics on bad input.**

use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::lease::{
    CERT_FILE, CredFailure, KEY_FILE, PUB_FILE, agentspace_dir, ca_failure, fail, file_gone,
    load_ca, new_hex, with_line_ending,
};
use crate::platform;
use crate::step::{
    CERT_MOVED, CERT_SIGNED, CERT_WRITTEN, END_IN_RANGE, Failed, KEY_FILE_MADE, KEY_READ_BACK,
    KEY_RULES, KEY_WRITTEN, NotMade, PAIR_MADE, PUBLIC_READ, PUBLIC_WRITTEN,
};
use crate::{
    LeaseKey, check_unencrypted, has_passphrase, new_key, parse_private, sign_certificate_commented,
};

/// The one principal of the operator's certificate.
const PRINCIPAL: &str = "ubuntu";
/// How long the operator's certificate is valid, in seconds: one hour, exactly.
const TTL_SECONDS: u32 = 3600;

const BAD_PROJECT: &str =
    "The host's project cannot be used to name its folder. Nothing was changed.";
const BAD_HOST_NAME: &str =
    "The host's name cannot be used to name its folder. Nothing was changed.";
const BAD_PRINCIPAL: &str =
    "The host's login user cannot be used in a certificate. Nothing was changed.";
const KEY_NOT_MADE: &str =
    "The operator's key for the host could not be made. Nothing was changed; try again.";
/// A file where a folder of the host's path belongs; `{}` is that file, home-relative.
const FOLDER_IS_FILE: &str = "The operator's key for the host could not be made, because {} is a file where a folder belongs. A person has to move that file. Nothing was changed.";
const KEY_NOT_MADE_LEFT: &str = "The operator's key for the host could not be made, and some of the files it made could not be deleted.";
const KEY_UNPROTECTED: &str = "The operator's private key could not be kept from other users, so it was not kept. Nothing was changed.";
const KEY_UNPROTECTED_LEFT: &str = "The operator's private key could not be kept from other users, and some of the files it made could not be deleted.";
const LEFTOVER_STUCK: &str = "A file left by an earlier attempt to make the operator's key could not be deleted, so no key was made. Nothing was changed.";
/// The certificate in place, if there is one, is never changed by a failed signing, so this is true
/// whether or not files are listed beside it as `leftovers`.
const SIGN_FAILED: &str = "The operator's certificate for the host could not be signed. The certificate already in place was not changed; try again.";

/// The failure of a key that was not made, before any of its files was.
fn key_not_made(why: Failed) -> CredFailure {
    fail(&why.within(KEY_NOT_MADE))
}

/// A project as the host registry names it, `^[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?$`, which is also
/// one plain path component.
fn valid_project(project: &str) -> bool {
    let bytes = project.as_bytes();
    let plain = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    !bytes.is_empty()
        && bytes.len() <= 32
        && bytes.iter().all(|b| plain(b) || *b == b'-')
        && bytes.first().is_some_and(plain)
        && bytes.last().is_some_and(plain)
}

/// A canonical name on a supported platform (D259 H5 and H7).
fn valid_host_name(host_name: &str) -> bool {
    agentspace_values::HostKey::parse_supported(host_name).is_some()
}

/// A login user as a certificate's one principal: 1 to 32 characters, a lowercase letter or `_`
/// first, then lowercase letters, digits, `_` and `-` (`ubuntu`, `agent`).
fn valid_principal(principal: &str) -> bool {
    let bytes = principal.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 32
        && bytes
            .first()
            .is_some_and(|b| b.is_ascii_lowercase() || *b == b'_')
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_' || *b == b'-')
}

/// The host's folder; `project` is its host name, which is checked first by every caller.
fn host_dir(home: &Path, project: &str) -> PathBuf {
    agentspace_dir(home).join("hosts").join(project)
}

/// A file of the host's folder in its home-relative form.
fn relative(project: &str, name: &str) -> String {
    format!("~/.agentspace/hosts/{project}/{name}")
}

/// The first of `~/.agentspace`, `~/.agentspace/hosts` and `~/.agentspace/hosts/<project>`, in its
/// home-relative form, that exists and is not a folder.
fn file_in_the_way(home: &Path, project: &str) -> Option<String> {
    let base = agentspace_dir(home);
    [
        (base.clone(), "~/.agentspace".to_string()),
        (base.join("hosts"), "~/.agentspace/hosts".to_string()),
        (
            base.join("hosts").join(project),
            format!("~/.agentspace/hosts/{project}"),
        ),
    ]
    .into_iter()
    .find(|(path, _)| fs::metadata(path).is_ok_and(|m| !m.is_dir()))
    .map(|(_, name)| name)
}

/// What is at a path, without following a link: whether it exists, and whether it is a plain file.
enum Found {
    Missing,
    File,
    Other,
}

fn found(path: &Path) -> Result<Found, Failed> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Ok(Found::File),
        Ok(_) => Ok(Found::Other),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Found::Missing),
        Err(e) => Err(Failed::with("the host's folder could not be read", &e)),
    }
}

/// Checks that an existing `id_ed25519` loads with an empty passphrase and is ed25519, and names the
/// file in the message when it does not.
fn check_existing(project: &str, key_path: &Path) -> Result<(), CredFailure> {
    let name = relative(project, KEY_FILE);
    let bytes = fs::read(key_path).map_err(|_| {
        fail(&format!(
            "The operator's key {name} could not be read, so it was not replaced. A person removes it."
        ))
    })?;
    match parse_private(&bytes) {
        Ok(key) if has_passphrase(&key) => Err(fail(&format!(
            "The operator's key {name} does not load with an empty passphrase, so it was not replaced. A person removes it."
        ))),
        Ok(key) if key.algorithm() != ssh_key::Algorithm::Ed25519 => Err(fail(&format!(
            "The operator's key {name} is not an ed25519 key, so it was not replaced. A person removes it."
        ))),
        Ok(_) => Ok(()),
        Err(ssh_key::Error::AlgorithmUnknown | ssh_key::Error::AlgorithmUnsupported { .. }) => {
            Err(fail(&format!(
                "The operator's key {name} is not an ed25519 key, so it was not replaced. A person removes it."
            )))
        }
        Err(_) => Err(fail(&format!(
            "The operator's key {name} does not load with an empty passphrase, so it was not replaced. A person removes it."
        ))),
    }
}

/// Makes the operator's ed25519 key for the host `project`, in
/// `<home>\.agentspace\hosts\<project>\`, if `id_ed25519` is missing, and says whether it made it.
///
/// 1. Creates the host's folder, and the folders above it, when they are missing.
/// 2. Looks for `id_ed25519`. When it is there it is checked, never replaced: one that does not
///    load with an empty passphrase, or is not ed25519, is a failure that names the file. Returns
///    `Ok(false)` otherwise.
/// 3. Deletes a leftover `id_ed25519.pub` or `id_ed25519-cert.pub`, which have no key.
/// 4. Makes `id_ed25519` with a lease private key's access rules in place before its bytes are
///    written, the comment `agentspace host <project>`, then checks the rules and that it loads
///    with an empty passphrase, and writes `id_ed25519.pub`. On any failure after that file exists,
///    every file this call made is deleted.
///
/// **It takes no lock; the caller MUST hold the host registry lock.**
///
/// It is the `linux/arm64` host's: [`ensure_operator_key_for`] with the project as the host's
/// name, but that a project which is not one is refused with this function's own message.
pub fn ensure_operator_key(home: &Path, project: &str) -> Result<bool, CredFailure> {
    if !valid_project(project) {
        return Err(fail(BAD_PROJECT));
    }
    ensure_key_in(home, project)
}

/// [`ensure_operator_key`] for the host `host_name` (D91; pin P12 of v0.12-T03): its folder is
/// `<home>\.agentspace\hosts\<host name>\`, and its key's comment `agentspace host <host name>`.
/// A host name that is not one of D91's is refused, reading and writing nothing. A `linux/arm64`
/// host's name is its project, which gives [`ensure_operator_key`]'s files exactly.
///
/// **It takes no lock; the caller MUST hold the host registry lock.**
pub fn ensure_operator_key_for(home: &Path, host_name: &str) -> Result<bool, CredFailure> {
    if !valid_host_name(host_name) {
        return Err(fail(BAD_HOST_NAME));
    }
    ensure_key_in(home, host_name)
}

/// The steps of [`ensure_operator_key`] for a host name already checked.
fn ensure_key_in(home: &Path, project: &str) -> Result<bool, CredFailure> {
    let dir = host_dir(home, project);
    fs::create_dir_all(&dir).map_err(|e| {
        // A file where `.agentspace`, `hosts` or the host's folder belongs is a person's to move;
        // nothing else is known to be wrong, so that is a plain failure to try again.
        match file_in_the_way(home, project) {
            Some(name) => fail(&FOLDER_IS_FILE.replace("{}", &name)),
            None => key_not_made(Failed::with("the host's folder could not be made", &e)),
        }
    })?;

    let key_path = dir.join(KEY_FILE);
    match found(&key_path).map_err(key_not_made)? {
        Found::File => return check_existing(project, &key_path).map(|()| false),
        // Something that is not a plain file where the key belongs is never replaced.
        Found::Other => {
            let why = Failed::at("what is where the private key belongs is not a file");
            return check_existing(project, &key_path).and(Err(key_not_made(why)));
        }
        Found::Missing => {}
    }

    // A leftover public key or certificate has no key, and is replaced.
    let mut stuck = Vec::new();
    for name in [PUB_FILE, CERT_FILE] {
        if !file_gone(&dir.join(name)) {
            stuck.push(relative(project, name));
        }
    }
    if !stuck.is_empty() {
        return Err(CredFailure {
            message: LEFTOVER_STUCK.to_string(),
            leftovers: stuck,
        });
    }

    let key = new_key(&format!("agentspace host {project}"))
        .map_err(|_| key_not_made(Failed::at(PAIR_MADE)))?;
    install_key(project, &dir, &key, &REAL_RULES).map(|()| true)
}

/// The two platform steps that keep the private key from other users, as a seam so that a unit test
/// can make each fail. [`REAL_RULES`] is the only value the public functions pass.
struct KeyRules {
    /// Makes the private key's file, with its access rules in place before it can be written.
    create: fn(&Path) -> io::Result<fs::File>,
    /// Whether the private key's file has exactly a lease private key's access rules.
    verify: fn(&Path) -> bool,
}

const REAL_RULES: KeyRules = KeyRules {
    create: platform::create_private_file,
    verify: platform::verify_private_key,
};

/// Writes `key` into `dir` and checks it, and on any failure deletes every file this call made.
/// `ensure_operator_key` calls it once the key is known to be missing.
fn install_key(
    project: &str,
    dir: &Path,
    key: &LeaseKey,
    rules: &KeyRules,
) -> Result<(), CredFailure> {
    let mut made: Vec<&str> = Vec::new();
    match write_key(dir, key, rules, &mut made) {
        Ok(()) => Ok(()),
        Err(cause) => {
            // Newest first, as a failed lease issue removes what it made.
            let mut leftovers = Vec::new();
            for name in made.iter().rev() {
                if !file_gone(&dir.join(name)) {
                    leftovers.push(relative(project, name));
                }
            }
            let message = match (cause.unprotected, leftovers.is_empty()) {
                (true, true) => KEY_UNPROTECTED,
                (true, false) => KEY_UNPROTECTED_LEFT,
                (false, true) => KEY_NOT_MADE,
                (false, false) => KEY_NOT_MADE_LEFT,
            };
            Err(CredFailure {
                message: cause.why.within(message),
                leftovers,
            })
        }
    }
}

/// The steps of [`ensure_operator_key`] once the key is known to be missing. `made` is the files
/// this call has made, so that a failure removes exactly those.
fn write_key(
    dir: &Path,
    key: &LeaseKey,
    rules: &KeyRules,
    made: &mut Vec<&'static str>,
) -> Result<(), NotMade> {
    // The private key's file is made with its rules in place, and no byte is written before that.
    let key_path = dir.join(KEY_FILE);
    let mut file = (rules.create)(&key_path)
        .map_err(|e| NotMade::unprotected(Failed::with(KEY_FILE_MADE, &e)))?;
    made.push(KEY_FILE);
    file.write_all(key.private_openssh.as_bytes())
        .and_then(|()| file.flush())
        .map_err(|e| Failed::with(KEY_WRITTEN, &e))?;
    drop(file);

    // Checked before the key is kept: its rules, and that it loads with an empty passphrase.
    if !(rules.verify)(&key_path) {
        return Err(NotMade::unprotected(Failed::at(KEY_RULES)));
    }
    let on_disk = fs::read(&key_path).map_err(|e| Failed::with(KEY_READ_BACK, &e))?;
    check_unencrypted(&on_disk).map_err(|_| Failed::at(KEY_READ_BACK))?;

    let mut public = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(PUB_FILE))
        .map_err(|e| Failed::with(PUBLIC_WRITTEN, &e))?;
    made.push(PUB_FILE);
    public
        .write_all(&with_line_ending(&key.public_line))
        .and_then(|()| public.flush())
        .map_err(|e| Failed::with(PUBLIC_WRITTEN, &e))?;
    Ok(())
}

/// Signs a fresh one-hour certificate for the operator's key for the host `project`, and returns
/// when it ends, `now + 3600`, a Unix time in seconds.
///
/// 1. Checks the CA as a lease does, and fails, writing nothing, if it is not usable.
/// 2. Requires `id_ed25519` and `id_ed25519.pub` in the host's folder; a missing key is a failure
///    that names it. Nothing makes the key here: the caller calls [`ensure_operator_key`] first.
/// 3. Copies `id_ed25519.pub` to `sign-<hex>.pub`, and signs the copy: principal `ubuntu`, key ID
///    `operator-<project>`, valid from `now - 300` to `now + 3600`, the two extensions of a lease's
///    certificate.
/// 4. Moves `sign-<hex>-cert.pub` over `id_ed25519-cert.pub` in one rename, so ssh finds the old
///    certificate or the new one, never part of either.
/// 5. Deletes every `sign-<hex>` file, whether or not anything failed. A file that cannot be
///    deleted after a failure is in `leftovers`; after a success the certificate is in place, so
///    it is left and not reported.
///
/// `now` is Unix seconds. **It takes no lock.**
///
/// It is the `linux/arm64` host's: [`sign_operator_certificate_for`] with the project as the host's
/// name and `ubuntu` as the principal, its checks in its own order (the CA first).
pub fn sign_operator_certificate(home: &Path, project: &str, now: i64) -> Result<i64, CredFailure> {
    let ca_private = load_ca(home).map_err(ca_failure)?;
    if !valid_project(project) {
        return Err(fail(BAD_PROJECT));
    }
    sign_in(home, &ca_private, project, PRINCIPAL, now)
}

/// [`sign_operator_certificate`] for the host `host_name`, with `principal` as the certificate's
/// one principal (D91, D95; pin P12 of v0.12-T03): the caller's login user, from the platform
/// seam's `login_user`, `ubuntu` on both Linux platforms and `agent` on `windows/amd64`. The key ID
/// is `operator-<host name>`, and the certificate's comment `agentspace host <host name>`.
///
/// A host name that is not one of D91's, or a principal that is not a login user's name, is
/// refused before anything is read, and nothing is written. Then it is
/// [`sign_operator_certificate`]'s steps, so a `linux/arm64` host's certificate, signed with
/// `ubuntu`, is that function's in every field.
pub fn sign_operator_certificate_for(
    home: &Path,
    host_name: &str,
    principal: &str,
    now: i64,
) -> Result<i64, CredFailure> {
    if !valid_host_name(host_name) {
        return Err(fail(BAD_HOST_NAME));
    }
    if !valid_principal(principal) {
        return Err(fail(BAD_PRINCIPAL));
    }
    let ca_private = load_ca(home).map_err(ca_failure)?;
    sign_in(home, &ca_private, host_name, principal, now)
}

/// Steps 2 to 5 of [`sign_operator_certificate`], for a host name and a principal already checked.
fn sign_in(
    home: &Path,
    ca_private: &[u8],
    project: &str,
    principal: &str,
    now: i64,
) -> Result<i64, CredFailure> {
    let valid_before = now
        .checked_add(i64::from(TTL_SECONDS))
        .ok_or_else(|| fail(&Failed::at(END_IN_RANGE).within(SIGN_FAILED)))?;
    let dir = host_dir(home, project);

    for name in [KEY_FILE, PUB_FILE] {
        let present = fs::metadata(dir.join(name)).is_ok_and(|m| m.is_file());
        if !present {
            return Err(fail(&missing_key_file(project, name)));
        }
    }

    let hex = new_hex();
    let public_name = format!("sign-{hex}.pub");
    let cert_name = format!("sign-{hex}-cert.pub");
    let steps = sign_steps(
        &dir,
        ca_private,
        (project, principal),
        now,
        (public_name.as_str(), cert_name.as_str()),
    );

    // Every `sign-<hex>` file goes, whatever happened. After a rename the certificate's name is
    // already gone, which `file_gone` counts as gone.
    let mut leftovers = Vec::new();
    for name in [&cert_name, &public_name] {
        if !file_gone(&dir.join(name)) {
            leftovers.push(relative(project, name));
        }
    }
    match steps {
        Ok(()) => Ok(valid_before),
        Err(why) => Err(CredFailure {
            message: why.within(SIGN_FAILED),
            leftovers,
        }),
    }
}

/// The failure for a missing `id_ed25519` or `id_ed25519.pub`. A missing public key has a remedy,
/// because [`ensure_operator_key`] finds the private key and leaves it alone: a person restores the
/// public key, or removes the private key so that the next command makes a new pair.
fn missing_key_file(project: &str, name: &str) -> String {
    let file = relative(project, name);
    if name == PUB_FILE {
        let key = relative(project, KEY_FILE);
        format!(
            "The operator's public key {file} could not be found, so no certificate was signed. A person restores it, or removes {key} so that the next command makes a new key. Nothing was changed."
        )
    } else {
        format!(
            "The operator's key {file} could not be found, so no certificate was signed. Nothing was changed."
        )
    }
}

/// Steps 3 and 4 of [`sign_operator_certificate`]. A failure leaves its temporary files for the
/// caller to delete.
fn sign_steps(
    dir: &Path,
    ca_private: &[u8],
    (project, principal): (&str, &str),
    now: i64,
    (public_name, cert_name): (&str, &str),
) -> Result<(), Failed> {
    let public_bytes = fs::read(dir.join(PUB_FILE)).map_err(|e| Failed::with(PUBLIC_READ, &e))?;
    let mut copy = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(public_name))
        .map_err(|e| Failed::with(PUBLIC_WRITTEN, &e))?;
    copy.write_all(&public_bytes)
        .and_then(|()| copy.flush())
        .map_err(|e| Failed::with(PUBLIC_WRITTEN, &e))?;
    drop(copy);

    let line = sign_certificate_commented(
        ca_private,
        &public_bytes,
        &format!("operator-{project}"),
        principal,
        now,
        TTL_SECONDS,
        &format!("agentspace host {project}"),
    )
    .map_err(|_| Failed::at(CERT_SIGNED))?;
    let mut cert = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(cert_name))
        .map_err(|e| Failed::with(CERT_WRITTEN, &e))?;
    cert.write_all(&with_line_ending(&line))
        .and_then(|()| cert.flush())
        .map_err(|e| Failed::with(CERT_WRITTEN, &e))?;
    drop(cert);

    // One rename, so ssh finds the old certificate or the new one.
    fs::rename(dir.join(cert_name), dir.join(CERT_FILE)).map_err(|e| Failed::with(CERT_MOVED, &e))
}

#[test]
fn named_host_credentials_accept_only_canonical_supported_names() {
    for ok in [
        "swimcoach",
        "a",
        "a-b",
        "a.linux-amd64",
        "a.linux-arm64.worker",
        "a.windows-amd64.worker",
        "agentspace.windows-amd64",
        &format!("{}.windows-amd64", "a".repeat(32)),
    ] {
        assert!(valid_host_name(ok), "{ok}");
    }
    for bad in [
        "",
        "a.linux-arm64",
        "a.windows-amd64.gpu-desktop",
        "a.linux-arm64.build.more",
        "a.windows-arm64",
        "a.linux-amd64.linux-amd64.part",
        "a.linux-amd64\n",
        "a.Linux-amd64",
        "a.linux/amd64",
        "a.example-one",
        "A.linux-amd64",
        "-a.linux-amd64",
        ".linux-amd64",
        "a.",
        "a..linux-amd64",
        "a/b",
        "a\\b",
        "..",
        &format!("{}.linux-amd64", "a".repeat(33)),
    ] {
        assert!(!valid_host_name(bad), "{bad:?}");
    }
}

#[cfg(all(test, windows))]
mod tests;
