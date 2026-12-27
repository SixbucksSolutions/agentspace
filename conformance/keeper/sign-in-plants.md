# The plants of the sign-in cases

RFC 2119 keywords; the capitals are load-bearing.

These are the three plants of the sign-in's cases (E1.16-T01-S05, #0605; D215 E1 to E3): a keeper
that gets no zone from the system, one that never reads its record of the last read, and one whose
calls have no share of the read's limit
([keeper.md, The sign-in's end](../../docs/keeper.md#the-sign-ins-end)). The cases are in
`conformance/keeper/test-unmet-keeper-sign-in.ps1`. Each check that a plant MUST fail names it, in
the form `(plant <tag>)`.

- **A plant is a test asset. It MUST NOT be applied to a build that ships**, nor to a worktree: the
  runner applies it to a copy of the tree (a `git archive` extract outside every worktree), builds
  the keeper with a `CARGO_TARGET_DIR` of its own, and runs the case against that build.
- **Each plant is one patch in `conformance/keeper/plants/patches/`**, applied with `git apply` at the
  root of the extraction. The runner MUST stop with an error when it does not apply or changes no
  file.
- **A conformance plant's verdict MUST be read with `scripts\plant-verdict.ps1`** from the run's
  masked output: every check tagged with it fails, and none passes.
- **No plant here MAY keep the keeper from reading `AGENTSPACE_AWS_CMD`**: a keeper that lost it on
  the laptop would start the real AWS CLI.

| Tag | Patch | The edit | Run | Fails |
|---|---|---|---|---|
| `si1-zone-unread` | `si1-zone-unread.patch` | The system is never asked for the zone's offset | `-Case 'S[234]'` | The line of S2, S3 and S4, each then written in UTC |
| `si2-restart-reads-again` | `si2-restart-reads-again.patch` | The record of the last read is never read | `-Case 'S9'` | S9's check that a keeper started again within the day makes no call |
| `si3-call-unbounded` | `si3-call-unbounded.patch` | Each call is bounded at 10 minutes, not by what is left of the read's limit | `-Case 'S10'` | S10's line at the limit, and its check that nothing of the program is left |

**What the crate's tests show and no plant here does**: every other rule of the read has a test in
`crates/agentspace-keeper/src/sign_in_tests.rs` or `watch_tests.rs`, with a fake runner and a fake
clock, and three with the real runner and a `/bin/sh` stand-in on Linux.
