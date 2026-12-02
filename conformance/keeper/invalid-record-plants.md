# The plants of the invalid holder record cases

RFC 2119 keywords; the capitals are load-bearing.

These are the three plants of `conformance/keeper/test-unmet-invalid-holder-record.ps1` (E1.1-T01-S02,
#0324; D134's R1 to R4). Each check of that file names the plant it fails on, or says `(no plant: <why>)`.

- **A plant is a test asset. It MUST NOT be applied to a build that ships**, nor to a worktree: the
  runner applies it to a copy of the tree (a `git archive` extract outside every worktree), builds
  the keeper with a `CARGO_TARGET_DIR` of its own, and runs the file against that build.
- **A plant's verdict MUST be read with `scripts\plant-verdict.ps1`** from the run's masked output:
  every check tagged with it fails, and none passes. The tag is in the check's name, in the form
  `(plant <tag>)`.
- **Every plant is one edit to `crates\agentspace-keeper\src\pass.rs`, in `fn turn`, in its `match` on
  `deps.records.read_host(...)`** (D134, R1 to R3). The runner MUST make the edit by replacing the quoted
  text, which MUST occur exactly once in the file, with the replacement, and MUST stop with an error when it
  does not occur exactly once or the file does not change.

| Tag | Text to find (exactly once) | Replacement | Fails |
|---|---|---|---|
| `pl01-removal-skipped` | `RecordRead::NotValid => {` newline, 12 spaces, `let _ = deps.records.remove_host(ctx.state_dir, who.key);` | The same two lines with the second one removed, so the `NotValid` arm only evaluates to `None`: the record is not removed (R2) and the turn goes on as with no holder. The other removal in the file, after a stop, is not touched | The `The record is removed` check of V1 to V7, and the same check of V9's second pass; no other check |
| `pl02-unreadable-removed` | `RecordRead::Unreadable(_) => None,` | `RecordRead::Unreadable(_) => { let _ = deps.records.remove_host(ctx.state_dir, who.key); None }` | The `The record is not removed and not changed` check of V8, and the two checks of V8's second pass that tag it (the `stopped` line and the stand-in's end) |
| `pl03-failed-removal-fails` | `RecordRead::NotValid => {` newline, 12 spaces, `let _ = deps.records.remove_host(ctx.state_dir, who.key);` | The same arm with the second line replaced by `if deps.records.remove_host(ctx.state_dir, who.key).is_err() { return Outcome { action: Action::Failed, exit_code: 1, line: None }; }`: a failed removal ends the turn and the run exits 1 (R4) | The `The pass exits 0` and `The pass goes on as with no holder` checks of V9 (the first pass), and no other check |

- **pl01 fails eight checks**: one in each of V1 to V7 and one in V9. V8 and every untagged check pass on it.
- **pl02 fails three checks, all in V8**: the first pass's kept record, and the second pass's `stopped`
  line and the stand-in's end, since a record already removed names no holder. The keeper's first pass
  over the held record answers "not readable" only while the file is open with no read share, which V8's
  lock does, so a plant at the arm for a read error is reached by V8 and by no other case of this file.
- **pl03 fails two checks, both in V9's first pass.** It changes only the failure of a removal, which only
  V9 makes happen: V1 to V7 remove their file and V8 never reaches the arm.
- **A plant that is a different edit than described is not these plants.** The runner MUST apply the
  edit described in the table to the merged code and check, with `scripts\plant-verdict.ps1`, that
  its tagged checks all failed and none passed, before it counts the plant (the plant lessons of
  v1.0-T00b and v1.0-T02).
