# The stable alias plants

RFC 2119 keywords; the capitals are load-bearing.

These are the plants of the stable alias cases, pl01 to pl15, named in the header comment of
`conformance/lease-cli/test-stable-alias-lease-commands.ps1` and, for pl02, pl13 and pl14, of
`conformance/operator/test-stable-alias-place.ps1`. Each case of those files names the plant it
fails on, or says `(no plant: <why>)` (E1.0-T02-S04, #0285; [conformance.md](../../../docs/conformance.md)).

- **A plant is a test asset. It MUST NOT be applied to a build that ships**, nor to a worktree: it
  is applied to a `git archive` extracted outside every worktree, and built with a
  `CARGO_TARGET_DIR` of its own.
- **`patches\plNN.patch` are the fifteen plants made against f1f3858**, each one edit to one file
  under `crates/`, as a diff relative to the tree's root. They apply to a later commit only while
  the edited lines are unchanged there.
- **p17 is made by the same script, and a patch of it MUST NOT be kept here**: its one definition
  is its exact edit in the script, checked against 455e161, since two forms of one plant can drift
  (the `<Out>\patches\p17.patch` a run writes is that run's output alone). It is the lease-cli's
  R7.1 plant of E1.3-T03-S01 (#0375; D141 A9), tagged
  `p17-size-all-platforms`; its cases and its row are in
  [conformance.md](../../../docs/conformance.md)'s plan-size plant table.
- **`make-plants.ps1` rebuilds them** against any commit:
  `pwsh -NoProfile -File conformance\lease-cli\plants\make-plants.ps1 -Out <folder> [-Ref <commit>] [-Plants pl03,pl06]`.
  It runs `git -C <repo> archive`, so it MUST be run from a git checkout, never from a `git archive` extract.
  It extracts the commit's tree into `<folder>\planted-plNN`, makes the plant's exact edit there,
  stops if the text is not found exactly once or the file does not change, and writes the patch to
  `<folder>\patches`. A run that stops on a plant means the code moved, and the plant MUST be
  rewritten for it before its cases' tags are believed.
- **A plant's verdict MUST be read with `scripts\plant-verdict.ps1`** from its run's masked output:
  every case tagged with it fails, and none passes ([architect.md](../../../docs/architect.md)).
- **Why they are kept:** the plants of E1.0-T00-S02 (#0284) were made in a target folder and lost,
  and E1.0-T02-S04 rebuilt them from their one-line descriptions; the rebuild reproduced #0285's
  counts.

| Plant | File | The fault |
|---|---|---|
| pl01 | `agentspace-cli/src/commands/create.rs` | `create` never keeps the stable alias |
| pl02 | `agentspace-driver-ec2/src/pending.rs` | `place_pending` keeps it from no leases |
| pl03 | `agentspace-cli/src/commands/renew.rs` | `renew` never keeps it |
| pl04 | `agentspace-cli/src/commands/release.rs` | `release` keeps it from the leases before the release |
| pl05 | `agentspace-alias/src/stable.rs` | A stable alias to remove is left in place |
| pl06 | `agentspace-alias/src/stable.rs` | Every platform gets the `linux/arm64` name |
| pl07 | `agentspace-alias/src/stable.rs` | `linux/arm64` gets a platform-suffixed name |
| pl08 | `agentspace-alias/src/stable.rs` | The choice prefers the newest `created_at` to the latest `expires_at` |
| pl09 | `agentspace-alias/src/stable.rs` | The ID tie-break is reversed |
| pl10 | `agentspace-alias/src/stable.rs` | Expired leases are chosen |
| pl11 | `agentspace-cli/src/commands/support.rs` | The command exits 1 after the stable alias warning |
| pl12 | `agentspace-cli/src/commands/support.rs` | The stable alias warning is not printed |
| pl13 | `agentspace-alias/src/stable.rs` | The owner mark writes the platform with `-` for `/` |
| pl14 | `agentspace-alias/src/stable.rs` | The copied tail's ProxyCommand names the stable alias |
| pl15 | `agentspace-alias/src/stable.rs` | A file where the ssh folder or `agentspace.d` belongs is not refused |
| p17 | `agentspace-driver-ec2/src/reasons.rs` | On a platform that is not supported, a size is `unsupported_size` unless every supported platform takes it, so `xs`, which `windows/amd64` lacks, gains `unsupported_size` there |
