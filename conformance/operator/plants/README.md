# The plants of E1.0-T04-S01

RFC 2119 keywords; the capitals are load-bearing.

These are the plants of #0306 (E1.0-T04-S01; D128, "the box ends"): R1 to R11 for the rules that make
swimcoach an ordinary project, and S1 to S9 for `scripts\retire-v10-box-record.ps1`. Each case of the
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
- **`patches\<id>.patch` are the plants, each one fault in one file**, as a diff relative to the tree's
  root. A plant is one edit, except R9b, which is two edits to the one file: the fall back to the box
  that it restores lived in two places of `agentspace-ssh-proxy/src/host.rs`, `lease_key`'s refusal of
  an alias no lease has and `choose`'s branch for no lease, and either edit alone leaves the alias
  refused. They apply to the head the story was committed at, and to a later commit only while the
  edited lines are unchanged there.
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
- **A plant of Rust code is held by the crates' tests the table names as well**, which have no tag: the
  runner reads a failing `cargo test` name from the same masked output.

| Plant | File | The fault |
|---|---|---|
| R1 | `agentspace-operator/src/cli.rs` | A missing `-Host` falls back to swimcoach |
| R1b | `agentspace-operator/src/cli.rs` | The check for `-Host` comes before the other command-line checks |
| R2 | `agentspace-hosts/src/model.rs` | Rule 3 holds again: exactly one record whose stack is `agentbox` |
| R2b | `agentspace-hosts/src/model.rs` | A record whose stack is `agentbox` is not read |
| R2c | `agentspace-hosts/src/model.rs` | A record whose stack is `agentbox` is valid for any project and platform |
| R3 | `agentspace-hosts/src/registry.rs` | A missing registry reads as the legacy record of the box |
| R4 | `agentspace-hosts/src/key.rs` | swimcoach's `linux/arm64` host has the stack `agentbox` when a writer adds its record |
| R5 | `agentspace-operator/src/commands.rs` | swimcoach's ordinary host is reached by the alias `agentspace` |
| R6 | `agentspace-operator/src/cli.rs` | `retire` refuses the box again |
| R7 | `infra/agentspace.yaml` | The template's `HostName` has the default `agentbox` again |
| R8 | `agentspace-sync/src/deploy.rs` | A stack the box's deploy creates is passed no `HostName` |
| R9a | `agentspace-ssh-proxy/src/host.rs` | No argument, with no legacy record, reaches a host |
| R9b | `agentspace-ssh-proxy/src/host.rs` | An alias no lease has reaches the box: `lease_key` passes it on as no lease, and `choose` sends no lease to the box |
| R9c | `agentspace-ssh-proxy/src/host.rs` | A lease whose host is not ready reaches the box |
| R10 | `agentspace-keeper/src/hosts.rs` | swimcoach's key is the box in a pass whose registry holds no legacy record |
| R11 | `agentspace-driver-ec2/src/host.rs` | A lease alias for swimcoach's ordinary record has the box's lines |
| S1 to S9, S2b | `scripts/retire-v10-box-record.ps1` | See [conformance.md](../../../docs/conformance.md): the second-run check, the splice of the registry (S2) and of the list (S2b), the add, the add when present, the ssh folder, the restore, a missing list, a printed project name, the provision lock |
