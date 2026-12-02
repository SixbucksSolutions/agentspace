# The plants of the invalid holder record cases

RFC 2119 keywords; the capitals are load-bearing.

These are the two plants of `conformance/keeper/test-unmet-invalid-holder-record.ps1` (E1.1-T01-S02,
#0324; D134's R1 to R4). Each check of that file names the plant it fails on, or says `(no plant: <why>)`.

- **A plant is a test asset. It MUST NOT be applied to a build that ships**, nor to a worktree: the
  runner applies it to a copy of the tree (a `git archive` extract outside every worktree), builds
  the keeper with a `CARGO_TARGET_DIR` of its own, and runs the file against that build.
- **A plant's verdict MUST be read with `scripts\plant-verdict.ps1`** from the run's masked output:
  every check tagged with it fails, and none passes. The tag is in the check's name, in the form
  `(plant <tag>)`.
- **The code names below are the keeper crate's once the read tells three answers apart** (D134, R1).
  A plant is one edit to one file under `crates\agentspace-keeper\src\`, made by the runner against
  the merged code, and it MUST stop with an error when its text is not found exactly once or the
  file does not change.

| Tag | Applied to | The fault | Fails |
|---|---|---|---|
| `pl01-removal-skipped` | `records.rs`, the keeper's removal of a record the read found whole and not valid (R2) | The removal is skipped: the call that removes a record the read answered "not valid" is made to do nothing and return `Ok(())`, so the turn goes on as with no holder and the file stays. No other removal changes: a stopped, gone or untrusted holder's record is still removed | The `The record is removed` check of V1 to V7, and no other check |
| `pl02-unreadable-removed` | `records.rs` or the turn that calls the read, at the arm for the answer "not readable" (R3) | A record that could not be read is removed like one that is not valid: the arm for the not-readable answer calls the same removal as the not-valid arm, then goes on as with no holder | The `The record is not removed and not changed` check of V8, and the two checks of V8's second pass that tag it, the `stopped` line and the stand-in's end (the holder is not stopped, because no record is left to name it) |

- **pl01 fails seven checks, one in each of V1 to V7**, and V8 and every untagged check pass on it.
- **pl02 fails three checks, all in V8**: the first pass's kept record, and the second pass's `stopped`
  line and the stand-in's end, since a record already removed names no holder. The
  keeper's first pass over the held record answers "not readable" only while the file is open with
  no read share, which V8's lock does, so a plant at the arm for a read error is reached by V8 and by
  no other case of this file.
- **A plant that is a different edit than described is not these plants.** The runner MUST apply the
  edit described in the table to the merged code and check, with `scripts\plant-verdict.ps1`, that
  its tagged checks all failed and none passed, before it counts the plant (the plant lessons of
  v1.0-T00b and v1.0-T02).
