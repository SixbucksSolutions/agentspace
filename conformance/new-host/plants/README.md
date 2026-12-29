# The plants of E1.0-T05-S02

RFC 2119 keywords; the capitals are load-bearing.

These are the plants of #0303 (E1.0-T05-S02; D132, "a new host provisions at the default: a 20 GiB
root, and swap only after the bootstrap"): `ds01` to `ds11`. Each case of the story that a plant MUST
fail names it, as `(plant <id>-<name>)` or `(plants <id>-<name>, <id>-<name>)`: in the `///` doc comment
above a Rust case's `fn`, and in a comment of a Python case's body. A case with no tag proves no plant.
The plant table, rule by rule, with the cases that hold each plant, is in
[conformance.md](../../../docs/conformance.md), "E1.0-T05-S02's plants".

- **A tag MUST be shorter than 32 characters**, as [the operator's
  plants](../../operator/plants/README.md) say, since `scripts\plant-verdict.ps1` reads masked output only.
  **It MUST open its own parentheses here**: `tag-results.ps1` takes only that form out of the sources.
- **A plant is a test asset. It MUST NOT be applied to a build that ships**, nor to a worktree: it is
  applied to a `git archive` of the head extracted outside every worktree, and built with a
  `CARGO_TARGET_DIR` of its own.
- **`patches\<id>.patch` are the plants, each one fault in one file**, as a diff relative to the tree's
  root. A plant is one edit, except `ds05`, `ds06` and `ds09`, each of which moves one block and so is two
  edits to its one file. They apply to the head the story was committed at, and to a later commit only
  while the edited lines are unchanged there.
- **`make-plants.ps1` rebuilds them** against any commit:
  `pwsh -NoProfile -File conformance\new-host\plants\make-plants.ps1 -Out <folder> [-Ref <commit>] [-Plants ds01,ds04]`.
  It stops if an edit's text is not found exactly once or the edit does not change the file; a run that
  stops on a plant means the code moved, and the plant MUST be rewritten for it before its cases' tags
  are believed.
- **Whether every plant still applies is checked by
  `pwsh -NoProfile -File scripts/check-plants-apply.ps1 [-Root <tree>]`, and the check MUST be run on
  the head before a plant is believed or called stale.** It gives the same answer in a checkout and in
  an extraction: it runs `git apply --check` of each patch against LF copies of the files the patch
  names, in a temporary folder outside every repository, so it makes every CRLF in a target file LF and
  loosens nothing else (it never uses `--ignore-whitespace`). It prints `APPLIES <patch>` for each patch
  that applies and `STALE <patch>: <git's first error line>` for each that does not. **It covers the
  plants a script makes too** (#0523; D197 F2): it runs each maker with `-Check` and prints
  `FOUND <maker> <id>` or `STALE <maker> <id>: <why>` for each definition. Its closing line is
  `Plants: <n> patches checked, <a> apply, <s> stale; <m> made by <k> scripts checked, <f> apply, <t> stale.`
  It exits 0 when no plant of either kind is stale, 1 when one or more is, and 2 when it could not run (a
  missing Root, no patch or no maker found, a maker it cannot check, no git, or its temporary folder
  inside a repository).
- **One maker says it alone:** `pwsh -NoProfile -File <maker> -Check` makes nothing, runs neither git
  nor tar, and reads the tree the script stands in. It prints `FOUND <id> <file>` or
  `STALE <id> <file>: <why>` for every definition and then `Checked: <n> plants, <f> found, <s> stale.`,
  and exits 0, 1 when one is stale, or 2 when it could not check. A plant is stale when an edit's text
  is found no times or more than once, an edit changes nothing, its file is missing, or the maker's
  default list and its definitions do not name the same plants.
- **How a plant is run:** extract the head with `git archive`, apply the patch with `git apply`, and run
  the cases its row names: the sync crate's tests (`cargo test -p agentspace-sync`) for `ds01` to `ds03`, and
  `python3 -I -m unittest discover -v -s box/tests -p test_agentspace_install.py`, in a
  Linux environment, for `ds04` to `ds11`. **The cases' result lines carry no tag**, so
  `tag-results.ps1` puts each case's tag, read from the planted tree's own sources, on its result line:
  `pwsh -NoProfile -File conformance\new-host\plants\tag-results.ps1 -Output <masked file> -Source <planted tree> -Out <file>`,
  and the verdict is `scripts\plant-verdict.ps1 -Output <that file> -Plant <id>`: at least one tagged case
  fails and none passes.

| Plant | File | The fault |
|---|---|---|
| ds01-default-8 | `infra/agentspace.yaml` | `RootVolumeGiB`'s default is 8 again |
| ds02-min-12 | `infra/agentspace.yaml` | `RootVolumeGiB`'s minimum is 12, its default from E1.15-T02-S10 (20 until then) |
| ds03-update-default | `crates/agentspace-sync/src/deploy.rs` | An update passes `RootVolumeGiB=20`. From v1.15 it also fails each result of `conformance/operator/test-gpu-host-type.ps1` and `test-gpu-host-zone.ps1` whose run reaches an update's `cloudformation deploy`: 22, none of them tagged with it ([conformance.md](../../../docs/conformance.md#v115-t01-s02s-cases-and-plants)) |
| ds04-wait-removed | `box/system/install.sh` | The swap step's wait for the marker is removed |
| ds05-wait-always | `box/system/install.sh` | The wait comes before the "already there" check |
| ds06-wait-after-rm | `box/system/install.sh` | The wait comes after the unlisted file's `rm`, just before `df` |
| ds07-wait-stdout | `box/system/install.sh` | The wait's warning goes to stdout |
| ds08-marker-e | `box/system/install.sh` | The marker is tested with `-e`, so a folder of its name counts |
| ds09-marker-early | `box/bootstrap.sh` | The marker is written before Rust's install |
| ds10-marker-path | `box/bootstrap.sh` | The marker is written at another path |
| ds11-marker-nosudo | `box/bootstrap.sh` | The marker is written without `sudo` |

## The plants of E1.10-T01-S02 (#0488)

These are the plants of #0488 (E1.10-T01-S02; D181 H3, H4, H5, H7, the architect's rulings on the
story's premise check, and the review's three fixes): `ss01` to `ss19`, each one edit to one file of
`box/system`, those of the change of the files written anew for #0672, where one program makes it. Their
cases are the `Sshd` classes of `box/tests/test_agentspace_install.py` and the
classes of `box/tests/test_agentspace_sshd_restore.py`, each tagged in a comment of its body as above. They run on
Linux alone, so they have no Windows verdict and `tag-results.ps1` does not read them.

- **How one is run:** extract the head with `git archive`, apply the patch with `git apply`, and run
  `python3 -I -m unittest discover -v -s box/tests -p test_agentspace_install.py -k Sshd` and
  `python3 -I -m unittest discover -v -s box/tests -p test_agentspace_sshd_restore.py` in the extraction,
  as the ubuntu user and never as root (every class skips as root). **Every tagged case MUST fail for the
  plant's own reason**, on an assertion, never by an error or a skip, and the unplanted head MUST pass
  them all.
- **A plant MUST NOT be run against a host's real files**: the cases reach the step only through the
  seam, `AGENTSPACE_INSTALL_ONLY=sshd` with `AGENTSPACE_SSHD_ROOT`, and the restore program only with
  `AGENTSPACE_SSHD_ROOT`, with stand-ins for `sshd`, `systemctl`, `dpkg-query` and `apt-get`.

| Plant | File | The fault |
|---|---|---|
| ss01-no-restore-on-bad-check | `box/system/install.sh` | A failed `sshd -T -C` check does not run `agentspace-sshd-restore` |
| ss02-no-allowusers-in-51 | `box/system/51-agentspace-logins.conf` | `AllowUsers ubuntu` is removed |
| ss03-purge-skipped | `box/system/install.sh` | The purge of `ec2-instance-connect` is not run |
| ss04-purge-when-absent | `box/system/install.sh` | A package that is not installed is purged too |
| ss05-execstart-takes-o | `box/system/install.sh` | The `ExecStart` check takes any options between `-D` and `$SSHD_OPTS` |
| ss06-plain-sshd-T | `box/system/install.sh` | The effective settings are read with plain `sshd -T`, so a `Match` block is missed |
| ss07-restore-no-putback | `box/system/agentspace-sshd-restore` | A kept file is not put back |
| ss08-restore-reload-bad-t | `box/system/agentspace-sshd-restore` | A kept set that fails `sshd -t` is reloaded anyway |
| ss09-restore-no-reload | `box/system/agentspace-sshd-restore` | `ssh.service` is not reloaded |
| ss10-kept-on-no-change | `box/system/agentspace-sshd-restore` | The kept set is rewritten by a run that changed none of the three files |
| ss11-kept-before-sshd-t | `box/system/agentspace-sshd-restore` | The kept set is written before `sshd -t` |
| ss12-no-txn-rollback | `box/system/agentspace-sshd-restore` | A failed `sshd -t` does not put the files back |
| ss13-no-listener-check | `box/system/install.sh` | The running listener's command line is not checked |
| ss14-execstart-fail-restores | `box/system/install.sh` | A failed `ExecStart` check runs the restore |
| ss15-kept-not-replaced | `box/system/agentspace-sshd-restore` | The old kept folder is not renamed aside, so the new set is moved into it |
| ss16-no-allowusers-check | `box/system/install.sh` | The `allowusers` check is removed |
| ss17-restore-on-no-change | `box/system/install.sh` | A failed `sshd -T -C` check puts the kept set back on a run that changed no sshd file (`kept earlier`) |
| ss18-tc-exit-silent | `box/system/install.sh` | An `sshd -T -C` that exits non-zero ends the step silently under `set -e`, with no message and no restore |
| ss19-kept-old-left | `box/system/agentspace-sshd-restore` | The old kept set, renamed aside to `sshd-previous.old`, is not removed |

## The plants of E1.13-T01-S01 (#0511)

These are the plants of #0511 (E1.13-T01-S01; D191 B1, B2: a new Linux host gets the real gh, and a tool
that does not run fails the bootstrap): `bs04` to `bs20`, each one fault in `box/bootstrap.sh`. Their
cases are in `box/tests/test_agentspace_bootstrap.py`, each tagged in a comment of its body as above.
They run on Linux alone, so they have no Windows verdict and `tag-results.ps1` does not read them.

- **How one is run:** extract the head with `git archive`, apply the patch with `git apply`, and run
  `python3 -I -m unittest discover -v -s box/tests -p test_agentspace_bootstrap.py` in the extraction, as
  the ubuntu user and never as root (the cases that run the script skip as root). **Every tagged case
  MUST fail for the plant's own reason**, on an assertion, never by an error or a skip, and the unplanted
  head MUST pass them all. A case that is not tagged with a plant MAY fail under it too.
- **A plant MUST NOT be run against a host**: the cases run a copy of the script under stand-ins, with its
  two paths moved into a throwaway tree.

| Plant | File | The fault |
|---|---|---|
| bs04-any-gh | `box/bootstrap.sh` | The gh step runs only when no `gh` is on `PATH` again, so the token wrapper skips it |
| bs05-no-source-check | `box/bootstrap.sh` | An executable real gh skips the step with no apt source |
| bs06-no-gh-check | `box/bootstrap.sh` | The apt source file skips the step with no real gh |
| bs07-gh-not-executable | `box/bootstrap.sh` | The real gh is tested with `-e`, so one that cannot run counts |
| bs08-always-install | `box/bootstrap.sh` | The gh step runs on every run |
| bs09-gh-through-wrapper | `box/bootstrap.sh` | gh's version is read from the `gh` on `PATH` |
| bs10-blank-version | `box/bootstrap.sh` | A version is read inside `printf`'s argument, so a failure is lost |
| bs11-head-pipe | `box/bootstrap.sh` | A version is cut by a pipe to `head`, which can fail a sound tool |
| bs12-marker-early | `box/bootstrap.sh` | The marker is written before the versions are read |
| bs13-warn-only | `box/bootstrap.sh` | A tool that does not run is named, and the script goes on |
| bs14-clippy-by-cargo | `box/bootstrap.sh` | Clippy's line runs `cargo --version` |
| bs15-message-stdout | `box/bootstrap.sh` | The failure's message goes to stdout |
| bs16-version-uncut | `box/bootstrap.sh` | A version is printed whole |
| bs17-wrong-real-path | `box/bootstrap.sh` | The real gh is looked for in `/usr/local/bin`, where the wrapper is |
| bs18-stdin-read | `box/bootstrap.sh` | Each version line reads a line of stdin, on which the script itself arrives |
| bs19-stderr-in-version | `box/bootstrap.sh` | A version is read with the tool's stderr, so a warning reads as the version |
| bs20-stderr-hidden | `box/bootstrap.sh` | A tool's stderr is thrown away, so its own reason for failing is lost |

## The plants of E1.15-T02-S10 (#0568)

These are the plants of #0568 (E1.15-T02-S10; D209 X16: the systemd journal takes 200 MiB at most on a
Linux host): `js01` to `js06`, each one edit to one file of `box/system`. Their cases are the `Journal`
classes of `box/tests/test_agentspace_install.py`, each tagged in a comment of its body as above, and
their table by result is in [conformance.md](../../../docs/conformance.md#e115-t02-s10s-cases-and-plants).
They run on Linux alone, so they have no Windows verdict.

- **How one is run:** extract the head with `git archive`, apply the patch with `git apply`, and run
  `python3 -I -m unittest discover -v -s box/tests -p test_agentspace_install.py -k Journal` in the
  extraction, as the ubuntu user and never as root (the classes that run the step skip as root). The
  verdict is read as the `ds` plants' is: `tag-results.ps1` over the run's output, then
  `scripts\plant-verdict.ps1 -Plant <id>`. **Every tagged case MUST fail for the plant's own reason**, on
  an assertion, never by an error or a skip, and the unplanted head MUST pass them all.
- **A plant MUST NOT be run against a host's real files**: the cases reach the step only through the
  seam, `AGENTSPACE_INSTALL_ONLY=journal` with `AGENTSPACE_JOURNAL_ROOT`, with stand-ins for `install`,
  `mv`, `timeout`, `systemctl` and `journalctl`.

| Plant | File | The fault |
|---|---|---|
| js01-limit-2g | `box/system/60-agentspace-journal.conf` | The limit is 2 GiB |
| js02-no-restart | `box/system/install.sh` | `systemd-journald` is not restarted |
| js03-no-vacuum | `box/system/install.sh` | `journalctl` deletes no old entry |
| js04-always-restarts | `box/system/install.sh` | The already-there branch is never taken |
| js05-failure-ends-install | `box/system/install.sh` | `journal_step` has no `\|\| true`, so the step's failure ends `install.sh` |
| js06-half-file | `box/system/install.sh` | The file is written in place, not to `.agentspace-new` and renamed |
