# The plants of the release-grace and unproven-holder cases

RFC 2119 keywords; the capitals are load-bearing.

These are the four plants of two cases of `conformance/keeper/test-keeper.ps1` (E1.07-T01-S04, #0457;
D165 R7): "Watch: a holder that dies unproven backs off" (#0450) and "Watch: the holder after one the
keeper stopped waits the release grace" (#0437). Each check that a plant MUST fail names it, in the form
`(plant <tag>)` or `(plants <tag>, <tag>)`. The file's other checks carry no tag: `-SelfCheck` shows that
each case can fail.

- **A plant is a test asset. It MUST NOT be applied to a build that ships**, nor to a worktree: the
  runner applies it to a copy of the tree (a `git archive` extract outside every worktree), builds
  the keeper with a `CARGO_TARGET_DIR` of its own, and runs the case against that build, narrowed with
  `-Case '<the case's name>'`.
- **A plant's verdict MUST be read with `scripts\plant-verdict.ps1`** from the run's masked output:
  every check tagged with it fails, and none passes.
- **Every plant is one edit to `crates\agentspace-keeper\src\watch.rs`.** The runner MUST make the edit
  by replacing the quoted text, which MUST occur exactly once in the file, with the replacement, and MUST
  stop with an error when it does not occur exactly once or the file does not change. In the table,
  `\|` stands for `|`, escaped for the table alone.

| Tag | Text to find (exactly once) | Replacement | Run with the case | Fails |
|---|---|---|---|---|
| `ku1-backoff-flat` | `let exponent = failures.saturating_sub(1).min(40);` | `let exponent = failures.saturating_sub(failures).min(40);` | A holder that dies unproven | The backoff does not double: 4, 4. The check "Backoff lines appear after each death, and double" |
| `ku2-holdoff-endless` | `.is_some_and(\|until\| until > now)` | `.is_some_and(\|until\| until > now \|\| !until.is_zero())` | A holder that dies unproven | A hold-off never ends, so no holder is started after the first death. The checks "The holder was started at least three times" and "Backoff lines appear after each death, and double" |
| `kg1-grace-unheld` | `state.host(key).hold_until = Some(from.saturating_add(Duration::from_secs(w.seconds)));` | `state.host(key).hold_until = Some(from);` | The holder after one the keeper stopped | The grace line is logged and not waited. The check "The new holder starts no sooner than the grace after the stop" |
| `kg2-loop-ends-early` | `if options.max_passes.is_some_and(\|max\| passes >= max) {` | `if passes >= 2 \|\| options.max_passes.is_some_and(\|max\| passes >= max) {` | The holder after one the keeper stopped | The keeper ends after 2 passes, whatever `-MaxPasses` says: the likely cause of the failure #0437 saw, reasoned and not confirmed by a failing run. The check "The keeper is still running at the case's last wait" |

- **ku1 and ku2 are run with the unproven case alone**, and kg1 and kg2 with the release-grace case
  alone: each plant changes every hold-off or every run of the loop, so other cases fail on it too.
- **Under kg2 the case's other checks fail as well** (no grace line, no start, gap -1). Those are the
  plant's collateral; what kg2 shows is that the case names the keeper's early end.
