# The plants of E1.0-T05-S02

RFC 2119 keywords; the capitals are load-bearing.

These are the plants of #0303 (E1.0-T05-S02; D132, "a new host provisions at the default: a 20 GiB
root, and swap only after the bootstrap"): `ds01` to `ds12`. Each case of the story that a plant MUST
fail names it, as `(plant <id>-<name>)` or `(plants <id>-<name>, <id>-<name>)`: in the `///` doc comment
above a Rust case's `fn`, and in a comment of a Python case's body. A case with no tag proves no plant.
The plant table, rule by rule, with the cases that hold each plant, is in
[conformance.md](../../../docs/conformance.md), "E1.0-T05-S02's plants".

- **A tag MUST be shorter than 32 characters**, and MUST open its own parentheses, as
  [the operator's plants](../../operator/plants/README.md) say: `scripts\plant-verdict.ps1` reads masked
  output only, and only that form.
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
  that applies, `STALE <patch>: <git's first error line>` for each that does not, and
  `Plants: <n> checked, <a> apply, <s> stale.`; it exits 0 when every patch under
  `conformance/*/plants/patches` applies, 1 when one or more is stale, and 2 when it could not run (a
  missing Root, no patch found, no git, or its temporary folder inside a repository).
- **How a plant is run:** extract the head with `git archive`, apply the patch with `git apply`, and run
  the cases its row names: the sync crate's tests (`cargo test -p agentspace-sync`) for `ds01` to `ds03`
  and `ds12`, and `python3 -I -m unittest discover -v -s box/tests -p test_agentspace_install.py`, in a
  Linux environment, for `ds04` to `ds11`. **The cases' result lines carry no tag**, so
  `tag-results.ps1` puts each case's tag, read from the planted tree's own sources, on its result line:
  `pwsh -NoProfile -File conformance\new-host\plants\tag-results.ps1 -Output <masked file> -Source <planted tree> -Out <file>`,
  and the verdict is `scripts\plant-verdict.ps1 -Output <that file> -Plant <id>`: at least one tagged case
  fails and none passes.

| Plant | File | The fault |
|---|---|---|
| ds01-default-8 | `infra/agentspace.yaml` | `RootVolumeGiB`'s default is 8 again |
| ds02-min-20 | `infra/agentspace.yaml` | `RootVolumeGiB`'s minimum is 20 |
| ds03-update-default | `crates/agentspace-sync/src/deploy.rs` | An update passes `RootVolumeGiB=20` |
| ds04-wait-removed | `box/system/install.sh` | The swap step's wait for the marker is removed |
| ds05-wait-always | `box/system/install.sh` | The wait comes before the "already there" check |
| ds06-wait-after-rm | `box/system/install.sh` | The wait comes after the unlisted file's `rm`, just before `df` |
| ds07-wait-stdout | `box/system/install.sh` | The wait's warning goes to stdout |
| ds08-marker-e | `box/system/install.sh` | The marker is tested with `-e`, so a folder of its name counts |
| ds09-marker-early | `box/bootstrap.sh` | The marker is written before Rust's install |
| ds10-marker-path | `box/bootstrap.sh` | The marker is written at another path |
| ds11-marker-nosudo | `box/bootstrap.sh` | The marker is written without `sudo` |
| ds12-no-resync | `crates/agentspace-sync/src/provision.rs` | `provision` runs no `resync` |
