# The plants of the refused holder cases and of the failed status report cases

RFC 2119 keywords; the capitals are load-bearing.

These are the plants of E1.13-T01-S04's cases (#0514; D191 I4, I5, F7): five of a keeper that says, or
fails to say, that a host refused a holder the board's ports
([keeper.md, The holder's log](../../docs/keeper.md#the-holders-log)), and four of a keeper's
proof-of-life check that judges a `status -All` wrongly
([keeper.md, The idle backstop](../../docs/keeper.md#the-idle-backstop)). E1.14-T01-S03 (#0524;
D197 L1, L2) adds a tenth, of a check whose ssh read does not read Codex's work
([keeper.md, A running host's read](../../docs/keeper.md#a-running-hosts-read)). E1.15-T02-S02 (#0554;
D206 W3) adds seven, `ka30` to `ka36`, of a check that does not read every platform's host, takes an
answer cut short, or does not say that a transcript cannot be read. The first five are of
`conformance/keeper/test-unmet-holder-refused.ps1`, and the other twelve of `conformance/keeper/test-unmet-keeper-idle.ps1`. Each check that a plant MUST fail names it, in the
form `(plant <tag>)` or `(plants <tag>, <tag>)`.

- **A plant is a test asset. It MUST NOT be applied to a build that ships**, nor to a worktree: the
  runner applies it to a copy of the tree (a `git archive` extract outside every worktree), builds
  the keeper with a `CARGO_TARGET_DIR` of its own, and runs the case against that build.
- **Each plant is one patch in `conformance/keeper/plants/patches/`**, applied with `git apply` at the root of
  the extraction. The runner MUST stop with an error when it does not apply or changes no file.
- **A conformance plant's verdict MUST be read with `scripts\plant-verdict.ps1`** from the run's
  masked output: every check tagged with it fails, and none passes.

| Tag | Patch | The edit | Run | Fails |
|---|---|---|---|---|
| `kf1-refusal-unsaid` | `kf1-refusal-unsaid.patch` | The reason is never written | `test-unmet-holder-refused.ps1 -Case 'R1'`, which runs R1 and R1b | The check that the `grace` line of R1, and the `backoff` line of R1b, end in the reason |
| `kf2-any-end-refused` | `kf2-any-end-refused.patch` | Any text in the holder log since the holder's start counts, the refusal's words or not | `test-unmet-holder-refused.ps1 -Case 'R[25]'` | The check of R2, and of R5, that the line ends at `host=swimcoach` |
| `kf3-adopted-read` | `kf3-adopted-read.patch` | An adopted holder's log is read from its first byte | `test-unmet-holder-refused.ps1 -Case 'R3'` | The check of R3 that the line ends at `host=swimcoach` |
| `kf4-rotation-forgotten` | `kf4-rotation-forgotten.patch` | A rotation since the holder's start is not noticed: the rotated file, `.log.1`, is read from the length noted at the start | `test-unmet-holder-refused.ps1 -Case 'R4'` | The check of R4 that the line ends at `host=swimcoach` |
| `kf5-from-the-beginning` | `kf5-from-the-beginning.patch` | The holder log is read from its first byte, not from the length it had before the start | `test-unmet-holder-refused.ps1 -Case 'R5'` | The check of R5 that the line ends at `host=swimcoach` |
| `ka25-exit1-fails-whole` | `ka25-exit1-fails-whole.patch` | A `status -All` that exits 1 fails the check whole, with the line `status -All exited 1.`, as before D191. The sign-in test before it stands | `test-unmet-keeper-idle.ps1 -Case 'A18'`, then `-Case 'A22'` | The two checks of A18 and the two of A22 |
| `ka26-no-state-released` | `ka26-no-state-released.patch` | A host whose part of the report has no `State` line reads as stopped | `test-unmet-keeper-idle.ps1 -Case 'A18'`, then `-Case 'A21'` | The two checks of A18 and the two of A21 |
| `ka27-sign-in-unread` | `ka27-sign-in-unread.patch` | The operator's sign-in message is not looked for | `test-unmet-keeper-idle.ps1 -Case 'A19'` | The two checks of A19 |
| `ka28-no-host-judged` | `ka28-no-host-judged.patch` | A `status -All` that exits 1 and names no host is judged host by host | `test-unmet-keeper-idle.ps1 -Case 'A9'` | The check of A9's lines |
| `ka29-codex-unread` | `ka29-codex-unread.patch` | The ssh read's remote command reads Claude Code's transcripts and the proof file alone, as before #0524 | `test-unmet-keeper-idle.ps1 -Case 'A13'`, then `-Case 'A7e'` | The check of A13's ten arguments, and of A7e's |
| `ka30-windows-left` | `ka30-windows-left.patch` | `platform_refused` does not take `windows/amd64` as a platform the keeper reads, so a running Windows host is left | `test-unmet-keeper-idle.ps1 -Case 'A7'` | The four checks of A7a, the two of A7b and the two of A7c, A7d's check of the lines, A7h's check of the lines and the two of A7i |
| `ka31-linux-amd64-left` | `ka31-linux-amd64-left.patch` | The same for `linux/amd64` | `test-unmet-keeper-idle.ps1 -Case 'A7'` | The three checks of A7e, the two of A7f and the two of A7g |
| `ka32-host-name-passed` | `ka32-host-name-passed.patch` | `status -Host` is given the host's name, not the project. The stand-in operator refuses it with exit 2, as the real one does, so the host is left | `test-unmet-keeper-idle.ps1 -Case 'A7'` | The four checks of A7a, the two of A7b and of A7c, A7d's check of the lines, the three of A7e, the two of A7f, of A7g and of A7i |
| `ka33-linux-remote-to-windows` | `ka33-linux-remote-to-windows.patch` | A `windows/amd64` host is sent the Linux remote | `test-unmet-keeper-idle.ps1 -Case 'A7a'` | The check of A7a's ten arguments |
| `ka34-platform-line-unread` | `ka34-platform-line-unread.patch` | The report's `Platform` line is not compared with the lease's platform | `test-unmet-keeper-idle.ps1 -Case 'A7h'` | The two checks of A7h |
| `ka35-no-read-ok-taken` | `ka35-no-read-ok-taken.patch` | An answer with no `read-ok` line reads as whole | `test-unmet-keeper-idle.ps1 -Case 'A23'` | The two checks of A23 |
| `ka36-unreadable-unnamed` | `ka36-unreadable-unnamed.patch` | A `windows/amd64` host's ssh exit 3 is not told apart, so the reason is `ssh exited 3.` | `test-unmet-keeper-idle.ps1 -Case 'A7i'` | A7i's check of the lines |

## What the cases do not show

- **No case runs the real ssh.** The stand-in of the refused holder cases prints the words that
  OpenSSH prints under `ExitOnForwardFailure=yes`. That real ssh prints them is one run of
  [scripts/live/real-ssh-refusal.ps1](../../scripts/live/real-ssh-refusal.ps1).
- **No case shows a start that fails**, which adds nothing: no stand-in makes a start fail after the
  holder's log has been written.
- **No case shows a holder log that cannot be read**, or one shorter at the end than at the start.
- **ka15 covers A20** (`ka15-act-on-status-fail`): its edit is pinned in
  [docs/conformance.md](../../docs/conformance.md), "The edits of ka1 to ka24, exactly", and
  `ka15-act-on-status-fail.patch` is that edit. Run: `test-unmet-keeper-idle.ps1 -Case 'A20'`, whose
  two checks fail.
