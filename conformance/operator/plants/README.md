# The plants of E1.0-T04-S01

RFC 2119 keywords; the capitals are load-bearing.

These are the plants of #0306 (E1.0-T04-S01; D128, "the box ends") that #0308 (E1.0-T05-S01) kept: R1,
R1b, R3, R6 and R7 for the rules that make swimcoach an ordinary project, and S1 to S9 for
`scripts\retire-v10-box-record.ps1`. The eleven #0308 retired are named, with why, in
[Retired by #0308](#retired-by-0308). Each case of the
story's conformance files and its script's test names the plant it MUST fail on in its name, as
`(plant <id>-<name>)`, which `scripts\plant-verdict.ps1` reads; a case with no tag proves no plant. The
plant table, rule by rule, with the cases that hold each plant, is in
[conformance.md](../../../docs/conformance.md), "v1.0-T04-S01's cases and plants".

- **A tag MUST be shorter than 32 characters**: the live mask turns a longer run of token characters
  holding a digit and both letter cases into `<token>` (`scripts\live\mask.ps1`, rule 17), and
  `scripts\plant-verdict.ps1` reads masked output only. **A case no plant reaches says
  `(no plant: <why>)`**, never a tag it cannot fail on.
- **A tag MUST open its own parentheses**, `(plant <id>-<name>)`: `scripts\plant-verdict.ps1` reads only that
  form, so a tag inside other words, such as `(step 1; plant ...)`, is never counted.
- **A plant is a test asset. It MUST NOT be applied to a build that ships**, nor to a worktree: it is
  applied to a `git archive` of the head extracted outside every worktree, and built with a
  `CARGO_TARGET_DIR` of its own.
- **`patches\<id>.patch` are the plants, each one fault in one file made by one edit**, as a diff
  relative to the tree's root. They apply to the head the story was committed at, and to a later commit
  only while the edited lines are unchanged there. **A plant whose patch no longer applies MUST be
  rewritten for the code or retired**, never left in `patches\`: #0308 retired eleven.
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
- **`make-plants.ps1` rebuilds them** against any commit:
  `pwsh -NoProfile -File conformance\operator\plants\make-plants.ps1 -Out <folder> [-Ref <commit>] [-Plants R1,S2]`.
  It reads each plant's file from the commit (`git show`), makes the plant's exact edits in a copy under
  `<folder>\planted-<id>`, stops if an edit's text is not found exactly once or the edit does not change
  the file, and writes the patch to `<folder>\patches`. A run that stops on a plant means the code
  moved, and the plant MUST be rewritten for it before its cases' tags are believed.
- **How a plant is run:** extract the head with `git archive`, apply the patch with `git apply`, build
  and run the cases its table row names, and read the verdict from the run's masked output with
  `scripts\plant-verdict.ps1 -Output <masked file> -Plant <id>`: every tagged case fails and none
  passes. A plant of the script (S1 to S9) is run by
  `scripts\test-retire-v10-box-record.ps1 -Script <the planted script>`.
- **In an extraction, a patch on a `.ps1` file (S1 to S9 and S2b) MUST be applied with
  `git apply --ignore-whitespace`**: the extraction holds the file with CRLF line endings, and the
  patch, like the repository, LF ones, so a plain `git apply` refuses it at its first context line
  though the plant is not stale (#0449). `--ignore-whitespace` is looser than the check, which discounts
  only the CRLF, so a plant MUST be called stale only on the check's word. A patch on any other file is
  applied as it is.
- **A plant of Rust code is held by the crates' tests the table names as well**, which have no tag: the
  runner reads a failing `cargo test` name from the same masked output.

| Plant | File | The fault |
|---|---|---|
| R1 | `agentspace-operator/src/cli.rs` | A missing `-Host` falls back to swimcoach |
| R1b | `agentspace-operator/src/cli.rs` | The check for `-Host` comes before the other command-line checks |
| R3 | `agentspace-hosts/src/registry.rs` | A missing registry reads as a record of swimcoach's ready host (#0306's form named the box's stack; #0308's names `agentspace-host-swimcoach`) |
| R6 | `agentspace-operator/src/cli.rs` | `retire` refuses swimcoach's host again (#0308 rewrote the message the plant prints, which named the box) |
| R7 | `infra/agentspace.yaml` | The template's `HostName` has a default again (#0308's default is `agentspace-host-swimcoach`; #0306's named the box) |
| S1 to S9, S2b | `scripts/retire-v10-box-record.ps1` | See [conformance.md](../../../docs/conformance.md): the second-run check, the splice of the registry (S2) and of the list (S2b), the add, the add when present, the ssh folder, the restore, a missing list, a printed project name, the provision lock |

## Retired by #0308

E1.0-T05-S01 (#0308, D128) removed the code that read a legacy record of the box, so each plant below
no longer applies to the head (`git apply --check` refuses its patch at the line named), and its patch
was deleted. The cases that were tagged with it were deleted with the box's behavior, or now run for
swimcoach's ordinary host with the tag removed.

- R2, retired by #0308: `agentspace-hosts/src/model.rs`'s registry rule 3 is gone, the line it rewrote.
- R2b, retired by #0308: the same file's read of a legacy record is gone.
- R2c, retired by #0308: the same file's check of a legacy record's project and platform is gone.
- R4, retired by #0308: the comment above `agentspace-hosts/src/key.rs`'s `stack_name`, in the patch's
  context, no longer names a legacy stack, and the fault, the box's stack for swimcoach, has no place
  under D128's rule that a record's stack is D91's name for its key.
- R5, retired by #0308: `agentspace-operator/src/commands.rs`'s box alias branch is gone.
- R8, retired by #0308: `agentspace-sync/src/deploy.rs`'s branch that added `HostName` to a create of
  the box's stack is gone; every create passes `HostName` in its argument list.
- R9a, retired by #0308: `agentspace-ssh-proxy/src/host.rs`'s no-argument route to the box (`the_box`) is gone; no argument is always refused.
- R9b, retired by #0308: the same file's fall back to the box for an alias no lease has is gone (`the_box`, which its second edit calls, is removed).
- R9c, retired by #0308: the same file's fall back to the box for a lease whose host is not ready is gone.
- R10, retired by #0308: `agentspace-keeper/src/hosts.rs`'s box key is gone.
- R11, retired by #0308: `agentspace-driver-ec2/src/host.rs`'s box alias lines are gone.
