# The stable alias plants

RFC 2119 keywords; the capitals are load-bearing.

These are the plants of the stable alias cases, pl01 to pl15, named in the header comment of
`conformance/lease-cli/test-stable-alias-lease-commands.ps1` and, for pl02, pl13 and pl14, of
`conformance/operator/test-stable-alias-place.ps1`. Each case of those files names the plant it
fails on, or says `(no plant: <why>)` (E1.0-T02-S04, #0285; [conformance.md](../../../docs/conformance.md)).

- **A plant is a test asset. It MUST NOT be applied to a build that ships**, nor to a worktree: it
  is applied to a `git archive` extracted outside every worktree, and built with a
  `CARGO_TARGET_DIR` of its own.
- **`patches\plNN.patch` are the fifteen plants made against f1f3858** (pl01 to pl04, pl06, pl07 and
  pl14 made again for E1.13-T01-S09, #0519), each one edit to one file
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
- **In an extraction, a patch on a `.ps1` file (x1, sc2, sc8, sc9 and sc10) MUST be applied with
  `git apply --ignore-whitespace`**: the extraction holds the file with CRLF line endings, and the
  patch, like the repository, LF ones, so a plain `git apply` refuses it at its first context line
  though the plant is not stale (#0449). `--ignore-whitespace` is looser than the check, which discounts
  only the CRLF, so a plant MUST be called stale only on the check's word. A patch on any other file is
  applied as it is.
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
| p17 | `agentspace-driver-ec2/src/reasons.rs` | On a platform that is not supported, a size is `unsupported_size` unless every supported platform takes it, `windows/amd64` counted as taking every size but `xs` (#0573), so `xs` gains `unsupported_size` there |

## The v1.05 ready plants

These are the plants of `conformance/lease-cli/test-lease-ready-means-running.ps1`, cases K1 to K8,
and `rr14` of `conformance/operator/test-unmet-host-retire.ps1`'s X8 (E1.05-T01-S01, #0429; D153 F1
and F2, D156 T4 to T7), named in those files' header comments. Each
case of those files names the plant it fails on, or says `(no plant: <why>)`. The rules above apply
to them as written: a plant is a test asset, applied only to a `git archive` extraction outside
every worktree, with a `CARGO_TARGET_DIR` of its own, and its verdict is read with
`scripts\plant-verdict.ps1`.

- **`make-ready-plants.ps1` makes them**, in `make-plants.ps1`'s form:
  `pwsh -NoProfile -File conformance\lease-cli\plants\make-ready-plants.ps1 -Out <folder> [-Ref <commit>] [-Plants rr1,rr6]`.
  Each is one edit to one file under `crates/`, and no patch of them is kept here: their one
  definition is their exact edit in the script.
- **Their exact text is written against the commits that build the behavior**, 633bb26 (the EC2
  driver) and 57df72c (the lease CLI), except that rr6's, rr8's and rr13's were written again
  against 304187f's code (E1.14-T01-S02, #0523; D197 F1), that rr5's and rr6's were written again
  against 56c7b754's (E1.14-T02-S03, #0532), and rr5's once more against E1.20-T01-S02's (#0679), and
  that rr14's is the operator's `retire` as f173fed left it. A later change to a planted line stops the script on that plant, naming it,
  since its text is then found no times; the plant MUST be written again against the new text, and
  MUST NOT be dropped.

| Plant | Crate | The fault | Its cases |
|---|---|---|---|
| rr1 | `agentspace-driver-ec2` | Row 3 of "On a `ready` host" answers `ready` with no other live `ready` lease of the project on the platform: F1 is not applied | K1, K3, K4 |
| rr2 | `agentspace-driver-ec2` | Row 3 answers `pending`, and starts a run, even with another live `ready` lease: F1 is applied always | K2, K6 |
| rr3 | `agentspace-driver-ec2` | An expired `ready` lease counts as holding the host for F1 | K3 |
| rr4 | `agentspace-driver-ec2` | A live `ready` lease of the project on another platform counts as holding the host for F1 | K3 |
| rr5 | `agentspace-driver-ec2` | F1's `pending` starts a run on every read of the lease, D77's 5 minutes ignored | K4 |
| rr6 | `agentspace-cli` | `--wait` is read and ignored: `create` and `get` answer at once | K5, K6 |
| rr7 | `agentspace-cli` | `AGENTSPACE_WAIT_SECONDS` is ignored: the bound is always 1800 seconds | K6 |
| rr8 | `agentspace-cli` | A second `--wait` is accepted | K7 |
| rr9 | `agentspace-cli` | `--wait=<x>` is accepted | K7 |
| rr10 | `agentspace-cli` | `--wait` is accepted, and ignored, by `renew`, `release` and `list` | K7 |
| rr11 | `agentspace-cli` | Each poll of a wait takes the lease state lock | K8 |
| rr12 | `agentspace-cli` | A `create --wait` answered `ready` or `unsatisfiable` waits the bound before it prints | K6 |
| rr13 | `agentspace-cli` | `create --wait` counts its bound from the end of its create, not from the command's start: the start is read after the create | K8 |
| rr14 | `agentspace-operator` | `retire`'s step 5 leaves the record's `instance_type` in place, so a `create` made while the stack is deleted answers row 3a, `ready`, beside a holder; run with the operator lane's `test-unmet-host-retire.ps1` against the planted operator and lease CLI | X8 of `test-unmet-host-retire.ps1`, and X4's check of the registry at the first call |

## The v1.05 stop plants

These are the plants of `conformance/lease-cli/test-release-stop.ps1`, cases J1 to J7, and of
`conformance/operator/test-unmet-host-down-unleased.ps1`, cases J8 to J13 (E1.05-T02-S01, #0430;
D153 F3, D158 U1 to U7), named in those files' header comments. Each case names the plant it fails
on, or says `(no plant: <why>)`. The rules above apply to them as written: a plant is a test asset,
applied only to a `git archive` extraction outside every worktree, with a `CARGO_TARGET_DIR` of
its own, and its verdict is read with `scripts\plant-verdict.ps1`.

- **`make-stop-plants.ps1` makes them**, in `make-plants.ps1`'s form:
  `pwsh -NoProfile -File conformance\lease-cli\plants\make-stop-plants.ps1 -Out <folder> [-Ref <commit>] [-Plants sp1,su3]`.
  Each is one edit to one file under `crates/`, and no patch of them is kept here: their one
  definition is their exact edit in the script.
- **sp12 and sp16 were written again** against 56c7b754's code (E1.14-T02-S03, #0532), after which
  their texts were found no times; they make the same faults.
- **The `sp` plants are in the EC2 driver and the `su` plants in the operator.** Each is also caught
  by a Rust test of its crate, which the build shows on every platform (all 30 were caught on
  linux/arm64); the conformance cases show it on the built programs, which only the Windows runner
  can run.
- **Some results have no one-edit plant of their own**, and say why in their tag, since
  `scripts\plant-verdict.ps1` refuses a plant that any case tagged with it passes: which leases
  count as live is decided by the code `status` and the guard share, so a one-edit plant of it
  fails their cases too, and the crate tests show it; the others are controls, or results that each
  plant near them leaves passing.
- **From E1.08-T02-S04 (#0478) the operator's file also holds J14 to J22**, the line `down -Unleased` adds
  to `release.log`. Their own plants are `ul1` to `ul13` of `conformance/operator/plants/README.md`, "The
  v1.08 stop line plants"; the table below names the `su` plants that fail them too, and each of those
  results is tagged with every plant it fails under. That story wrote `su1`, `su2`, `su6`, `su7` and
  `su14` again for the code it moved, with the same faults.
- **A plant that shows on one platform only is carried by that platform's result alone**: `sp8` by
  J1 on linux/arm64, `sp9` by J1 on linux/amd64, and `su8` by J9 and J15 off linux/arm64.

| Plant | Crate | The fault | Its cases |
|---|---|---|---|
| sp1 | `agentspace-driver-ec2` | The last release never asks the stop | J1, J5, J7; C15 of test-unmet-pending-get-list-release.ps1; L1 of test-unmet-sizes-place.ps1 |
| sp2 | `agentspace-driver-ec2` | The stop is asked with another live lease of the project on the platform left | J2, J7 |
| sp3 | `agentspace-driver-ec2` | The stop is asked when the lease state file cannot be read | None (Rust test only: the CLI reads the lease state file before it asks the driver, so no case reaches an unreadable file here) |
| sp4 | `agentspace-driver-ec2` | A live lease of the project on another platform holds the stop back | J3 |
| sp5 | `agentspace-driver-ec2` | A live lease of another project on the platform holds the stop back | J3 |
| sp6 | `agentspace-driver-ec2` | An expired ready lease holds the stop back | J3 |
| sp7 | `agentspace-driver-ec2` | The stop is asked for a host whose record is creating | J4's creating arm |
| sp8 | `agentspace-driver-ec2` | The stop names -Platform on linux/arm64 too | J1 on linux/arm64 |
| sp9 | `agentspace-driver-ec2` | The stop never names -Platform | J1 on linux/amd64 |
| sp10 | `agentspace-driver-ec2` | The stop leaves out -Quiet | J1 |
| sp11 | `agentspace-driver-ec2` | The stop leaves out -Unleased | J1 |
| sp12 | `agentspace-driver-ec2` | The stop's log line is written when the start was not begun | J6 |
| sp13 | `agentspace-driver-ec2` | The stop's log line is not walk.rs's form | J1 |
| sp14 | `agentspace-driver-ec2` | A release step that failed still asks the stop | J5's arm with a file in the lease's folder held open, whose release step fails after the record is written `released`. Not J5's arm with a foreign alias file, which fails at `check_release`, before the record is written and before the release step this plant edits |
| sp15 | `agentspace-driver-ec2` | The release asks no stop | J1, J5 |
| sp16 | `agentspace-driver-ec2` | A run is started while the host's provision.lock is held | J7's first result |
| sp17 | `agentspace-driver-ec2` | The stop starts the provisioning run's own arguments, not down's | J1 |
| sp18 | `agentspace-driver-ec2` | No stop is asked for a host whose record is failed | J4's failed arm |
| su1 | `agentspace-operator` | -Unleased is read and ignored: down stops as plain down does | J8, J9; every result of J14 to J19, and J20's with a live lease |
| su2 | `agentspace-operator` | A held provision.lock stops the host all the same | J10, J16 |
| su3 | `agentspace-operator` | A live lease of the project on the platform stops nothing no more | J9, J15, and J20's with a live lease |
| su4 | `agentspace-operator` | The lease state lock is held across the call to AWS | J8 |
| su5 | `agentspace-operator` | The provision.lock is let go at once, not held until AWS has answered | J8 |
| su6 | `agentspace-operator` | The stop writes an alias and signs a certificate after it | J8 |
| su7 | `agentspace-operator` | The line of a stop not made is hidden by -Quiet | J9 |
| su8 | `agentspace-operator` | The live lease is judged on linux/arm64, whatever the host's platform | J8, and J15 on windows/amd64 |
| su9 | `agentspace-operator` | A missing lease state file is not checked before the lock, so its lock and folder are made | J11 |
| su10 | `agentspace-operator` | A lease state file that cannot be read is read as no leases | J11, and J18's file that is not JSON |
| su11 | `agentspace-operator` | -Unleased is accepted with -All | J13, J22 |
| su12 | `agentspace-operator` | -Unleased is accepted by every command | J13, J22 |
| su13 | `agentspace-operator` | -Unleased is accepted without -Host | J13, J22 |
| su14 | `agentspace-operator` | -Unleased of a host with no record succeeds and says nothing | J19's host with no record, and J21. Until E1.08-T02-S04 a Rust test alone, `unleased_for_a_host_with_no_record_fails_as_down_does`, showed it |

## The exit-code plant

This is the plant of `conformance/lease-cli/test-exit-codes.ps1` (E1.07-T01-S02, #0455; D165 R4
and R4a), named in that file's header comment. It edits the harness, not a crate: no build is
needed, and the rules above apply to it as written otherwise. A plant is a test asset, applied
only to a `git archive` extraction outside every worktree, never to a worktree, and its verdict is
read with `scripts\plant-verdict.ps1`.

- **`patches\x1.patch` is the plant, made against the commit that added it**, as a diff relative
  to the tree's root. An extraction holds the harness with CRLF line endings and the patch is
  stored with LF ones, so, by the rule above, it is applied from the extraction's root with
  `git apply --ignore-whitespace <repo>\conformance\lease-cli\plants\patches\x1.patch`; a
  `git apply --check` of it in a checkout of that commit passes as it is.
- **Then `pwsh -NoProfile -File conformance\lease-cli\test-exit-codes.ps1`** runs in the
  extraction, and its output, through `ConvertTo-ConformanceMasked`, is written to a file named
  `*.masked.txt` for `scripts\plant-verdict.ps1 -Output <file> -Plant x1`, which MUST exit 0. Under
  the plant the file itself MUST still exit 1: its last line exits 1 when any FAIL was counted,
  whatever the planted `Exit-ConformanceRun` does.

| Plant | File | The fault | Its cases |
|---|---|---|---|
| x1 | `conformance/lease-cli/harness.ps1` | `Exit-ConformanceRun` exits 0, not 1, when any result was FAIL (`x1-fail-exits-0`) | The six fixtures that count a FAIL: `one-fail`, `caught-throw`, `no-result`, `fail-and-skipped`, `cannot-run-no-temp` and `cannot-run-default-temp`. The other five exit as before under it and carry no tag |

## The last-look plants

These are the plants of E1.08-T01-S05 (#0472; D171 G10, D172 K11), the look a release's line ends
with. `ll2` is named in the header comment of
`conformance/lease-cli/test-unmet-release-ends-connections.ps1`, whose case R15 it is for; `ll1`
shows in crate tests alone, since no check through the lease CLI sees which of a walk's lists its
look came from. The rules above apply to them as written: a plant is a test asset, applied only to a
`git archive` extraction outside every worktree, with a `CARGO_TARGET_DIR` of its own, and `ll2`'s
verdict is read with `scripts\plant-verdict.ps1`.

- **`patches\ll1.patch` and `patches\ll2.patch` are the plants, made against the commit before the
  one that added them**, each one fault in one file under `crates/`, as a diff relative to the
  tree's root. No script makes them: the patch is each one's only definition, and one that no longer
  applies is made again against the new text, never dropped.

| Plant | File | The fault | Its cases |
|---|---|---|---|
| ll1 | `agentspace-connections/src/walk.rs` | A walk reports a later round's list time, not its first list's (`ll1-later-round`) | None: Rust only, `walk::tests::a_walk_gives_its_first_list_s_time_when_later_rounds_list_again` and `a_walk_that_could_not_end_a_client_gives_its_look_too`. From v1.20 a walk with no client reads one list, so `a_walk_that_finds_no_client_gives_its_look_too` passes under it |
| ll2 | `agentspace-driver-ec2/src/ops.rs` | The release makes no second walk, so a client that came back stays (`ll2-no-second-walk`) | R15's two results that judge the second client, its end and the count, which is 2 and not 3, and never the one that judges the first client and the supervisor. The Rust test `release_tests::the_alias_file_is_deleted_after_the_first_walk_and_before_the_second` fails on it on every platform |

## The second-client plants

These are the plants of E1.08-T02-S03 (#0477; D175 K15) and of E1.18-T01-S04 (#0632, carrying #0599), for
R15 of `conformance/lease-cli/test-unmet-release-ends-connections.ps1`: a client that comes back while the
release runs. They are named in its results' names. The rules above apply to them as written: a plant is a
test asset, applied only to a `git archive` extraction outside every worktree, with a `CARGO_TARGET_DIR` of
its own, and a verdict is read with `scripts\plant-verdict.ps1`.

- **`patches\sc2.patch` to `sc6.patch` and `sc8.patch` to `sc10.patch` are the eight**, each one edit to one
  file, as a diff relative to the tree's root. No script makes them: the patch is each one's only
  definition. `sc1` and `sc7` are gone, and their numbers MUST NOT be used again: they were for a second
  client that was late or that was ended while Windows made it, and the case has neither any more.
- **`sc2`, `sc8`, `sc9` and `sc10` change the test's own stand-in, not a program.** They are no fault of a
  release, and show that R15 does not pass on a run that had no client coming back. Two of them MUST NOT be
  combined, and they MUST be applied in an extraction with `git apply --ignore-whitespace`, as `x1` is.
- **`sc3` ends every process on the machine named `desktop-standin.exe`**, the image name only this
  test's supervisor has, so a run with it MUST NOT overlap another run of the file.
- **On `linux/arm64` no Rust test fails on `sc3`**, so there R15 is its only check. `sc4` fails 42
  tests of `agentspace-connections`' `walk::tests`, `sc6` 32 of them, and `sc5` 22 of that crate's
  and 8 of `agentspace-driver-ec2`'s `walk::tests`, counted there with E1.20-T01-S07's tests in.

In the table, R15's results are 1, the end of the supervisor's two clients and its own life; 2, the second
client's end; and 4, the count. Result 3, the document, passes on each of them, and 1 passes where the
table does not name it.

| Plant | File | The fault | Expected of R15 |
|---|---|---|---|
| sc2 | The test file, its stand-in | The second client is never started or recorded (`sc2-no-second-client`) | 2 and 4 FAIL, each saying that no second client was recorded |
| sc3 | `agentspace-driver-ec2/src/ops.rs` | The release ends the supervisor, 2 seconds after it writes its line (`sc3-ends-supervisor`) | 1 FAILs for the supervisor alone, and 2 and 4 PASS |
| sc4 | `agentspace-connections/src/walk.rs` | No `ssh.exe` is ever found to be a client (`sc4-spares-ssh`) | 1 FAILs for the two clients still running, and 2 and 4 FAIL, each saying that the held client was not ended. Every other case with an `ssh.exe` client MAY fail too |
| sc5 | `agentspace-connections/src/line.rs` | The line's count is 1 lower than it was, 0 staying 0 (`sc5-count-short`) | 4 FAILs at a count of 2, and 2 PASSes. Every other case that reads a count MAY fail too |
| sc6 | `agentspace-connections/src/walk.rs` | A client created less than 100 milliseconds before the walk's look is ended and not counted (`sc6-new-client-not-counted`) | 4 FAILs at a count of 2, and 2 PASSes. On a machine under load the second client can be older than that at the look, so the plant is run alone |
| sc8 | The test file, its stand-in | The second client's program is not there, so its start fails with Windows error 2 (`sc8-no-program`) | 2 and 4 FAIL, each saying that it could not be started, with the call and the error |
| sc9 | The test file, its stand-in | The second client is started 7 seconds after the first has exited, which is later than the hold's 5 seconds (`sc9-second-delayed`) | 2 and 4 FAIL, each saying that the second client was not there and recorded within them |
| sc10 | The test file, its stand-in | The held client's exit is let go at once (`sc10-no-hold`) | 2 and 4 FAIL, each saying that the hold did nothing |

## The v1.08 reach plants

These are the plants of how `lease touch` and `lease renew` reach the lease's host over ssh
(E1.08-T01-S02, #0469; D171 G4, D172 K6 and K7). The rules of the first section apply to them as
written: a plant is a test asset, applied only to a `git archive` extraction outside every worktree,
with a `CARGO_TARGET_DIR` of its own, and a conformance verdict is read with
`scripts\plant-verdict.ps1`. Each conformance result they are meant for names its plant, or says
`(no plant: <why>)`.

- **`patches\rh1.patch` to `patches\rh17.patch`, less `rh10`, are the sixteen**, each one fault, as a
  diff relative to the tree's root. `rh10` planted a Windows lease that is reached, which is right
  from v1.15 (E1.15-T02-S03, #0555; D206 W4a), so it was removed; `rh13` to `rh15` came with that. `rh16` and `rh17` are E1.20-T01-S07's (#0684; D252 A14). No script makes them: the patch is the one definition of each. `rh3` edits two
  files, since each command frees the lock itself; every other one edits one file.
- **Each is also caught by a Rust test of `agentspace-cli`**, whose comment names it, in
  `src/commands/tests/reach.rs` (the names below) or, where the row says so, in
  `tests/lease_reach.rs`. A plant MAY break other tests too.
- **`rh12` shows on Windows alone.** On any other system `agentspace-push` ends the ssh by itself, as
  the plant does, so its test is built only for Windows, and the Windows check MUST be the one to
  show it.

| Plant | File under `crates/agentspace-cli/src/commands` | The fault | Its Rust tests |
|---|---|---|---|
| rh1 (`rh1-touch-no-ssh`) | `touch.rs` | `touch` never reaches the host | `a_touch_starts_one_ssh_with_exactly_these_arguments` |
| rh2 (`rh2-renew-no-ssh`) | `renew.rs` | `renew` never reaches the host | `a_renew_starts_one_ssh_with_exactly_these_arguments`; `a_renew_with_both_warnings_gives_the_stable_aliass_first` of `tests/lease_reach.rs` |
| rh3 (`rh3-lock-held`) | `touch.rs` and `renew.rs` | The ssh runs before the lease state lock is freed, in both commands | `a_touch_frees_the_lock_before_it_starts_the_ssh`, `a_renew_frees_the_lock_before_it_starts_the_ssh` |
| rh4 (`rh4-nested-left`) | `reach.rs` | `AGENTSPACE_NESTED` reaches the ssh | `the_ssh_does_not_inherit_agentspace_nested` of `tests/lease_reach.rs` |
| rh5 (`rh5-no-proof-left`) | `reach.rs` | `AGENTSPACE_NO_PROOF` reaches the ssh when the command inherited it | `the_ssh_does_not_inherit_agentspace_no_proof` of `tests/lease_reach.rs` |
| rh6 (`rh6-no-warning`) | `reach.rs` | A host that cannot be reached gives no warning | `an_ssh_that_exits_255_is_one_warning_and_fails_nothing`, `an_ssh_that_cannot_be_started_is_one_warning_and_fails_nothing`, `an_ssh_that_hangs_is_ended_at_the_bound`; `a_renew_with_both_warnings_gives_the_stable_aliass_first` of `tests/lease_reach.rs` |
| rh7 (`rh7-failure-fails`) | `reach.rs` | A host that cannot be reached makes the command exit 1 | `an_ssh_that_exits_255_is_one_warning_and_fails_nothing` |
| rh8 (`rh8-no-bound`) | `reach.rs` | The bound is never applied | `an_ssh_that_hangs_is_ended_at_the_bound` |
| rh9 (`rh9-pending-reached`) | `reach.rs` | A pending lease is reached, by an alias made from its project and its ID | `a_touch_of_a_pending_lease_starts_no_ssh` |
| rh11 (`rh11-arguments`) | `reach.rs` | The ssh is not given `ClearAllForwardings=yes` | `a_touch_starts_one_ssh_with_exactly_these_arguments`, `a_renew_starts_one_ssh_with_exactly_these_arguments` |
| rh12 (`rh12-tree-left`) | `reach.rs` | At the bound only the ssh itself is ended, and its children are left | `at_the_bound_the_sshs_whole_process_tree_is_ended`, on Windows |
| rh13 (`rh13-windows-left`) | `reach.rs` | A lease on `windows/amd64` starts no ssh | `a_lease_on_windows_is_reached_by_the_hosts_stamp_program`, `a_windows_stamp_that_fails_is_one_warning_and_fails_nothing`; `a_stored_ready_windows_lease_keeps_its_profile_through_renew_and_release` of `tests/lease_platform_default.rs` |
| rh14 (`rh14-windows-true`) | `reach.rs` | A lease on `windows/amd64` runs `true` | `a_lease_on_windows_is_reached_by_the_hosts_stamp_program` |
| rh15 (`rh15-linux-gets-touch`) | `reach.rs` | A Linux lease runs the Windows command | `a_touch_starts_one_ssh_with_exactly_these_arguments`, `a_renew_starts_one_ssh_with_exactly_these_arguments`, `a_lease_on_linux_amd64_is_reached_too` |
| rh16 (`rh16-windows-has-linux-bound`) | `reach.rs` | A `windows/amd64` host has a Linux host's 90 seconds | `commands::reach::tests::a_windows_host_has_4_minutes_and_a_linux_host_90_seconds` |
| rh17 (`rh17-old-words`) | `reach.rs` | The warning at the bound has its words of before v1.20 | `an_ssh_that_hangs_is_ended_at_the_bound`; `commands::reach::tests::an_ssh_over_the_bound_is_a_host_that_is_still_starting` and `an_ssh_that_could_not_be_stopped_is_said_to_be_left` |

## The left plants

These are the plants of what a release leaves running (E1.20-T01-S07, #0684, carrying #0677; D252 A15), for
`conformance/lease-cli/test-release-left.ps1`. The rules of the first section apply to them as written, and a conformance verdict
is read with `scripts\plant-verdict.ps1`. No script makes them: the patch is the one definition of each.

| Plant | File under `crates/` | The fault | Its case | Its Rust tests |
|---|---|---|---|---|
| rl1 (`rl1-left-unwritten`) | `agentspace-driver-ec2/src/walk.rs` | The number of processes left is counted and never written | `L1`'s line | `walk::tests::what_still_runs_is_counted_between_the_text_and_the_look`, `each_process_that_any_walk_left_is_looked_for_once` |
| rl2 (`rl2-left-passed-over`) | `agentspace-connections/src/walk.rs` | The last look passes over a process that it cannot open to end it | `L1`'s line | `walk::tests::a_descendant_that_cannot_be_opened_to_end_it_is_left_and_so_is_what_is_below_it`, `a_spared_clients_tree_and_the_walking_process_are_never_left` |
| rl3 (`rl3-zero-written`) | `agentspace-driver-ec2/src/walk.rs` | A release that left nothing writes `left=0` | `L2`'s line | `walk::tests::what_still_runs_is_counted_between_the_text_and_the_look`, `the_line_ends_with_the_last_walk_s_look`, `a_last_walk_that_could_not_look_leaves_the_earlier_look` |

## The v1.12 sign-in plants

These are the plants of the sign-in check (E1.12-T01-S01, #0502; D187, D188). The rules of the first
section apply to them as written: a plant is a test asset, applied only to a `git archive` extraction
outside every worktree, with a `CARGO_TARGET_DIR` of its own, and a conformance verdict is read with
`scripts\plant-verdict.ps1`. Each conformance result they are meant for, in
`test-sign-in-expired.ps1` and in the keeper's A14, names its plant, or says `(no plant: <why>)`.

- **`patches\pl18.patch` to `patches\pl21.patch` are the four**, each one fault under `crates/`, as a
  diff relative to the tree's root (pl19 made again for E1.13-T01-S09, #0519). No script makes them: the
  patch is the one definition of each.

| Plant | The fault, which its patch MUST make | What it MUST leave as it was |
|---|---|---|
| pl18 (`pl18-no-check`) | No command asks the driver to check the sign-in, at the start or during a wait | Everything else each command does |
| pl19 (`pl19-check-late`) | `create`, `renew` and `touch` check the sign-in after their records are written, not before the lock, and fail with the same code and message | `get --wait`'s check, and the order of every other failure: a `renew` of an unknown ID answers `not_found`, and of a released lease `invalid_state` |
| pl20 (`pl20-no-wait-check`) | A wait, `create --wait` and `get --wait` alike, never checks again after its start | The check at the start |
| pl21 (`pl21-all-expired`) | Every outcome of the check but success is `expired`: any non-zero exit, a certificate's and `Signature expired` among them, a program that cannot be started, and a call that did not end within its bound | Success, and the bound |

## Host selection in v1.23

Two Rust tests exercise these faults on Linux (#0725, D259 H6).

| Plant | Fault | Test |
|---|---|---|
| mh-route | A later expiry on a sibling redirects the connection | `openssh_routes_every_saved_and_preferred_name_to_its_own_lease` |
| mh-sibling | A command on the original host writes a sibling's stable alias | `named_host_siblings_survive_create_renew_and_release` |

## The v1.13 new name plants

These are the plants of the name a session connects to (E1.13-T01-S09, #0519; D194). The rules of the
first section apply to them as written: a plant is a test asset, applied only to a `git archive`
extraction outside every worktree, with a `CARGO_TARGET_DIR` of its own, and a conformance verdict is read
with `scripts\plant-verdict.ps1`. Each conformance result they are meant for, in
`test-stable-alias-lease-commands.ps1` or `conformance\operator\test-stable-alias-place.ps1`, names its plant.

- **`patches\nn1.patch` to `patches\nn6.patch` are the six**, each one fault and one edit, as a diff
  relative to the tree's root. No script makes them: the patch is the one definition of each.

| Plant | The fault, which its patch MUST make | What it MUST leave as it was |
|---|---|---|
| nn1 (`nn1-no-new-name`) | The `Host` line loses the numbered name, whatever the list says | The old name, the file's name and every other line |
| nn2 (`nn2-number-from-zero`) | Every number is one too low, so the first platform of the list is 000 | The old name |
| nn3 (`nn3-unlisted-is-001`) | A platform with no place in the list gets 001 | The number of a listed platform |
| nn4 (`nn4-unreadable-drops`) | A list that cannot be used drops the number the file carries | Every write with a list that can be used |
| nn5 (`nn5-old-name-dropped`) | The `Host` line loses the file name when numbered | The connection and numbered names |
| nn6 (`nn6-loose-number`) | A list that cannot be used takes the digits after the first `host-` on the `Host` line, whatever else the line holds | A line in the writer's own form |

## The v1.13 project create plants

These are the plants of `agentspace project create` (E1.13-T01-S06, #0510; D191 P1 to P7). The rules of
the first section apply to them as written: a plant is a test asset, applied only to a `git archive`
extraction outside every worktree, with a `CARGO_TARGET_DIR` of its own, and a conformance verdict is read
with `scripts\plant-verdict.ps1`. Each conformance result they are meant for, in
`test-project-create.ps1` or `test-project-create-console.ps1`, names its plant, or says `(no plant: <why>)`.

- **`patches\pc1.patch` to `patches\pc14.patch` are the fourteen**, each one fault and one edit, as a diff
  relative to the tree's root. No script makes them: the patch is the one definition of each. `pc5`,
  `pc9` and `pc11` edit `crates/agentspace-hosts/src/projects.rs`, and every other one edits
  `crates/agentspace-cli/src/commands/project.rs`.
- **Each is also caught by a Rust test of `agentspace-cli`**, in `src/commands/tests/project.rs` (the
  names below) or, where the row says so, elsewhere. A plant MAY break other tests too.
- **`pc7` MUST be run only where the `agentspace-operator.exe` beside the program is a stand-in, or a
  build whose home is a throwaway one**, since the program then starts it.

| Plant | The fault | Its Rust tests |
|---|---|---|
| pc1 (`pc1-ignores-platform`) | `--platform` is checked and then ignored, and the project gets `linux/arm64` | `each_platform_is_written_as_given_once_each_and_linux_arm64_alone_is_left_out` |
| pc2 (`pc2-repeat-rewrites`) | A repeat rewrites the entry, dated today, and says `created` is `true` | `a_repeat_that_agrees_changes_not_a_byte_and_prints_the_entry` |
| pc3 (`pc3-differs-accepted`) | A repeat that differs from its entry is accepted | `a_repeat_that_differs_is_refused_platform_first_and_changes_nothing` |
| pc4 (`pc4-first-owner`) | With two owners the first is taken | `the_default_repository_takes_the_lists_one_owner_as_its_first_entry_spells_it` |
| pc5 (`pc5-invalid-list-empty`) | A list that is not valid is read as empty, and written over | `a_list_that_cannot_be_read_is_internal_and_left_byte_for_byte`; `a_list_that_is_not_valid_or_has_the_project_is_never_written_over` of `agentspace-hosts` |
| pc6 (`pc6-no-lock`) | The host registry's lock is not taken: the command locks a file that nothing else takes | `a_lock_that_is_held_is_waited_for_and_at_the_end_of_the_wait_is_busy` |
| pc7 (`pc7-always-console`) | The command takes itself to be at a console always, and so starts the operator beside it | `with_no_console_it_ends_at_once_and_neither_starts_the_operator_nor_reads_stdin` of `tests/project_create.rs` |
| pc8 (`pc8-token-on-stderr`) | A stored token is written to stderr | `a_token_that_is_stored_is_left_alone_and_shows_nowhere`; on Windows `a_token_in_the_real_store_is_found_and_shows_nowhere` too |
| pc9 (`pc9-drops-members`) | Adding an entry drops the other entries' `platforms` and `repository` | `a_second_project_leaves_every_other_entry_as_it_was_member_for_member`; `a_later_entry_goes_last_and_every_other_keeps_its_members_and_their_order` of `agentspace-hosts` |
| pc10 (`pc10-no-owner-added`) | A project with no owner to take is added, its repository made up as `<name>/<name>` | `the_default_repository_takes_the_lists_one_owner_as_its_first_entry_spells_it` |
| pc11 (`pc11-writes-in-place`) | The old list is emptied before the replace, so a write that fails loses it | `a_list_that_cannot_be_written_is_internal_and_left_as_it_was`, on Linux; `a_write_that_fails_is_an_error_and_the_write_waits_as_the_registrys_does` of `agentspace-hosts` |
| pc12 (`pc12-refused-but-changed`) | A repeat that differs is refused, but its entry is dated today all the same | `a_repeat_that_differs_is_refused_platform_first_and_changes_nothing` |
| pc13 (`pc13-sorts-platforms`) | The platforms are written sorted by name, not in the order given | `each_platform_is_written_as_given_once_each_and_linux_arm64_alone_is_left_out` |
| pc14 (`pc14-operator-stdout`) | What the operator prints goes to stdout, beside the document | `the_installed_operator_reads_our_stdin_and_its_stdout_goes_to_our_stderr`, on Linux |

## The v1.13 unknown project plants

These are the plants of the project check (E1.13-T01-S07, #0515; D191 U1 to U4). The rules of the first
section apply to them as written: a plant is a test asset, applied only to a `git archive` extraction
outside every worktree, with a `CARGO_TARGET_DIR` of its own, and a conformance verdict is read with
`scripts\plant-verdict.ps1`. Each result of `test-unknown-project.ps1` names its plants, or says
`(no plant: <why>)`; which results each plant MUST fail is in
[conformance.md](../../../docs/conformance.md), "v1.13-T01-S07's cases and plants".

- **`patches\up1.patch` to `patches\up9.patch` are the nine**, each one fault under `crates/`, as a diff
  relative to the tree's root. No script makes them: the patch is the one definition of each.

| Plant | The fault, which its patch MUST make | What it MUST leave as it was |
|---|---|---|
| up1 (`up1-no-check`) | The CLI never asks the driver whether it knows the project | Place's own `unknown_project` |
| up2 (`up2-old-answer`) | up1, and place answers `unsatisfiable` with `no_capacity` for a project the list does not name | A listed project's answer |
| up3 (`up3-check-after-sign-in`) | The project check comes after the sign-in check | The check's answers, and its place before the lock |
| up4 (`up4-list-alone`) | The host registry is not read, so an unlisted project with a host is unknown | A list that cannot be read is still unsure |
| up5 (`up5-any-platform`) | A host record on any platform counts as the lease's host | The project list's part |
| up6 (`up6-unsure-is-unknown`) | A registry or a list that cannot be read answers that the project is unknown | Every answer from files that can be read |
| up7 (`up7-approved-not-listed`) | The list's approval of the lease's platform is asked, in place of its entry of that name | The registry's part |
| up8 (`up8-no-field`) | The error carries no `field` | Its code, its message and its exit code |
| up9 (`up9-check-under-lock`) | The check comes after the sign-in check, the lease state lock and the read of the records | The check's answers |

## The v1.13 run-refused note plants

These are the plants of `conformance/lease-cli/test-run-refused-note.ps1` (E1.13-T01-S05, #0509; D195):
`patches\rc27.patch` to `rc35.patch` and `rc40.patch`. The story's other plants are the operator lane's
([its README](../../operator/plants/README.md#the-v113-run-command-plants)). The rules above apply to them as
written, and a plant's results are in [conformance.md](../../../docs/conformance.md), "E1.13-T01-S05's cases and
plants".

- **Each is one fault in one file under `crates/`**, so its patch is applied with a plain `git apply`.
- **The Rust tests named below were run on `linux/arm64`** over a `git archive` extraction, one plant at a time.
  Under each plant of `agentspace-cli`, `the_whole_suite_creates_nothing_in_a_home_that_does_not_exist` fails too,
  since it runs the suite.
- **rc27 to rc34 and rc40 were made again** against 56c7b754's code (E1.14-T02-S03, #0532), with the same faults,
  and their tests run again.

| Plant | File | The fault | Rust tests that fail under it on `linux/arm64` |
|---|---|---|---|
| rc27 | `agentspace-cli/src/commands/show.rs` | A plain `get` writes no line | `a_get_asks_about_the_refusal_before_its_check_and_a_waits_first_read_after_it` |
| rc28 | `agentspace-driver-ec2/src/host.rs` | Any note counts, whatever its time | `a_note_counts_unless_a_later_run_has_started` and 4 more |
| rc29 | `agentspace-driver-ec2/src/host.rs` | A note of the same second as `last_attempt_at` does not count | `a_note_counts_unless_a_later_run_has_started` and 1 more |
| rc30 | `agentspace-driver-ec2/src/host.rs` | A missing time counts | `a_missing_note_is_no_failure_and_a_time_that_cannot_be_read_is_unsure` |
| rc31 | `agentspace-cli/src/commands/show.rs` | The line is written for a lease in any state | `the_refusal_is_told_for_a_pending_lease_of_get_or_a_wait_alone` and 1 more |
| rc32 | `agentspace-cli/src/commands/show.rs` | A plain `get` reads the note after the driver's check | `a_get_asks_about_the_refusal_before_its_check_and_a_waits_first_read_after_it` |
| rc33 | `agentspace-cli/src/commands/show.rs` | A `--wait` reads the note before the driver's check at its first poll | `a_wait_whose_first_check_starts_a_new_run_does_not_end_on_the_old_note` and 2 more |
| rc34 | `agentspace-cli/src/commands/show.rs` | A `--wait` does not end on a note | `a_refused_setup_ends_a_wait_with_the_lease_pending_and_one_line` and 7 more |
| rc35 | `agentspace-cli/src/commands/create.rs` | A plain `create` of a pending lease writes the line | `the_refusal_is_told_for_a_pending_lease_of_get_or_a_wait_alone` and 14 more that expect no line from a `create` |
| rc40 | `agentspace-cli/src/commands/show.rs` | A `--wait` reads the note after the driver's check at its later polls too | `a_run_refused_after_more_than_five_minutes_ends_the_wait` and 3 more |

## The v1.14 pending warning plants

**RFC 2119 keywords again.** These are the plants of `conformance/lease-cli/test-setup-cause.ps1` and
`test-setup-cause-notes.ps1` (E1.14-T02-S03, #0532; D197 W1 to W5): `patches\wl1.patch` to `wl10.patch`. Their tags
and the results each one MUST fail are in [conformance.md](../../../docs/conformance.md), "E1.14-T02-S03's cases and
plants".

- **Each is one fault in one file under `crates/`**, so its patch is applied with a plain `git apply`.
- **The Rust tests named below were run on `linux/arm64`** over a `git archive` extraction, one plant at a time,
  with every test of `agentspace-cli` and, for a plant of the driver, of `agentspace-driver-ec2`. Under each,
  `the_whole_suite_creates_nothing_in_a_home_that_does_not_exist` fails too, since it runs the suite.

| Plant | File | The fault | Rust tests that fail under it on `linux/arm64` |
|---|---|---|---|
| wl1 (`wl1-step-note-ends-wait`) | `agentspace-cli/src/commands/show.rs` | A note of a step ends a wait | `a_lease_that_is_ready_at_the_end_says_nothing` and 6 more |
| wl2 (`wl2-one-bad-read-ends-wait`) | `agentspace-cli/src/commands/show.rs` | One read that finds what only a person can cure ends a wait | `one_bad_read_alone_does_not_end_a_wait` and 5 more |
| wl3 (`wl3-count-not-restarted`) | `agentspace-cli/src/commands/show.rs` | Another answer between two does not start the count again | `two_bad_reads_in_a_row_end_a_wait_and_another_answer_between_starts_the_count_again` |
| wl4 (`wl4-old-note-silent`) | `agentspace-driver-ec2/src/host.rs` | A note older than `last_attempt_at` says nothing | `a_note_counts_unless_a_later_run_has_started` and 4 more |
| wl5 (`wl5-start-error-dropped`) | `agentspace-driver-ec2/src/host.rs` | `check_pending` drops a try that could not be started: a program that cannot be found is nothing to say, and a start that answered an error reads as started | `a_start_that_fails_or_hangs_changes_nothing_more_and_is_bounded` and 4 more |
| wl6 (`wl6-line-written-twice`) | `agentspace-cli/src/commands/show.rs` | The warning line is written twice | `a_refused_setup_ends_a_wait_with_the_lease_pending_and_one_line` and 12 more |
| wl7 (`wl7-listed-note-ends-wait`) | `agentspace-cli/src/commands/show.rs` | A note of `not-listed`, `not-approved` or `unreadable` ends a wait | `every_cause_of_a_failed_try_is_told_once_and_four_of_them_end_a_wait` |
| wl8 (`wl8-found-in-check-silent`) | `agentspace-driver-ec2/src/host.rs` | Not listed, not approved and unreadable answer nothing to say | `check_pending_answers_not_listed_and_not_approved_and_writes_nothing` and 3 more |
| wl9 (`wl9-ready-lease-warned`) | `agentspace-cli/src/commands/show.rs` | A lease that ends a wait `ready` gets the line heard before | `a_lease_that_is_ready_at_the_end_says_nothing` and 1 more |
| wl10 (`wl10-other-line-first`) | `agentspace-cli/src/commands/show.rs` | A start that failed is told before a refusal | `one_line_is_told_when_more_than_one_thing_applies` and 1 more |

## The v1.15 GPU lease plants

**RFC 2119 keywords again.** These are the plants of `conformance/lease-cli/test-gpu.ps1`: `patches\gp1.patch` to
`gp3.patch` of E1.15-T01-S01 (#0544; D206 G1 to G3), and `gp4.patch` to `gp6.patch` of E1.15-T01-S02 (#0545; D206
G5 and N3). Their tags and the results each one MUST fail are in [conformance.md](../../../docs/conformance.md),
"E1.15-T01-S01's cases and plants" and "v1.15-T01-S02's cases and plants". The operator lane's `gp` plants are
others, though some share a number.

- **Each is one fault in one file under `crates/`**, so its patch is applied with a plain `git apply`.
- **`gp6` was made again** for E1.15-T02-S18 (#0594), with the same fault.

| Plant | File | The fault |
|---|---|---|
| gp1 (`gp1-driver-no-gpu`) | `agentspace-cli/src/commands/create.rs` | `create` gives the driver no GPU, so the driver judges a GPU lease as a plain one, while the record keeps `gpu` |
| gp2 (`gp2-renew-drops`) | `agentspace-cli/src/commands/renew.rs` | `renew` drops `gpu` from the record it keeps, and so from its document |
| gp3 (`gp3-gpu-after-ttl`) | `agentspace-cli/src/commands/create.rs` | `gpu` is checked after the TTL, so a bad TTL is reported in place of a bad GPU |
| gp4 (`gp4-no-full-run-wait`) | `agentspace-driver-ec2/src/host.rs` | On a ready host, a GPU lease does not wait while the record has no `full_run_at` |
| gp5 (`gp5-gpu-not-judged`) | `agentspace-driver-ec2/src/sizes.rs` | What a host meets is judged without the GPU the lease asks for |
| gp6 (`gp6-plain-text-for-t1`) | `agentspace-driver-ec2/src/host.rs` | A lease refused for its host's GPU is given the reason of a host too small |

## The v1.15 Windows size plants

**RFC 2119 keywords again.** E1.15-T02-S11 (#0573; D206 G4b) makes `xl` and `2xl` the only sizes of `windows/amd64`.
Its lease CLI plants are `ws1` to `ws11`, each one edit to one file under `crates/`, in `patches`. A tagged result MUST fail under its plant.
`ws1` and `ws2` were made again for E1.15-T02-S18 (#0594), with the same faults.

**What E1.20-T01-S08 (#0685; D249) changed:** `windows/amd64` has a type at `l` since it, so `ws1`'s fault, that it has one,
is what is right. `ws1` has the opposite fault, under a new name. `ws3`, `ws4`, `ws5`, `ws6`, `ws7` and `ws10` were made
again with the same faults, against the code that gives a size now.

| Plant | File | The fault |
|---|---|---|
| ws1 (`ws1-win-column-no-l`) | `agentspace-driver-ec2/src/sizes.rs` | The `windows/amd64` column has no type at `l`, as in v1.19 |
| ws2 (`ws2-gpu-table-keeps-l`) | `agentspace-driver-ec2/src/sizes.rs` | `l4` has `g6.2xlarge` at `l` |
| ws3 (`ws3-win-default-size-m`) | `agentspace-cli/src/commands/create.rs` | A `windows/amd64` line with no size, no GPU and no class `c` asks for `m` |
| ws4 (`ws4-gpu-no-xl-default`) | `agentspace-cli/src/commands/create.rs` | The default size does not look at `--gpu` |
| ws5 (`ws5-plan-keeps-size`) | `agentspace-cli/src/commands/create.rs` | A plan on `windows/amd64` keeps the size the plan picks |
| ws6 (`ws6-plan-xl-everywhere`) | `agentspace-cli/src/commands/create.rs` | A plan is `xl` on every platform |
| ws7 (`ws7-win-message-linux-form`) | `agentspace-driver-ec2/src/reasons.rs` | `windows/amd64` gets the size message of every other platform |
| ws8 (`ws8-help-no-windows`) | `agentspace-cli/src/help.rs` | The `--resident` rows say nothing of `windows/amd64` |
| ws9 (`ws9-held-unmapped-refused`) | `agentspace-driver-ec2/src/host.rs` | A held host of a type the map does not hold is judged, and refuses the lease, in place of leaving it pending |
| ws10 (`ws10-default-size-xl-always`) | `agentspace-cli/src/commands/create.rs` | A line with no size and no class `c` asks for `xl` on every platform |
| ws11 (`ws11-untyped-plain-judged`) | `agentspace-driver-ec2/src/pending.rs` | A run judges a lease with no GPU at a size the platform has no type for |

**`ws11` has no result of a conformance file**, since only an older build or a hand edit leaves such a lease. It MUST
fail three tests of `agentspace-driver-ec2`, and no other:
`pending::tests::a_plain_lease_at_a_size_with_no_type_there_is_neither_placed_nor_answered`,
`pending::tests::a_size_outside_sizes_is_neither_placed_nor_answered` and, from #0594's story,
`pending::tests::a_class_c_lease_is_tried_on_every_2xl_host_and_on_no_smaller_one`.

**`ws3`, `ws6` and `ws10` fail untagged results too:** `ws3` every other `windows/amd64` create with no `--size`, `ws6`
Linux plan results of the plan files, and `ws10` every Linux create with no `--size` of the platform, resident and v3 files.

## The v1.15 class plants

**RFC 2119 keywords again.** E1.15-T02-S12 (#0574; D206 G4c) gives a lease the class `c` or `m`. Its lease CLI plants
are `cs1` to `cs9`, each one edit to one file under `crates/`, in `patches`. A tagged result MUST fail under its
plant. Their results are in [`test-class.ps1`](../test-class.ps1), [`test-help.ps1`](../test-help.ps1) and
[`test-v3-compatible.ps1`](../test-v3-compatible.ps1).

**What E1.15-T02-S18 (#0594; D206 G4f) changed:** `cs5` and `cs9` were made again, with the same faults. `cs1` is the same
edit under a new name, since a `c8a.8xlarge` that meets a plain `2xl` is now right. `cs7` and `cs8` show on class `r` too.

| Plant | File | The fault |
|---|---|---|
| cs1 (`cs1-memory-not-judged`) | `agentspace-driver-ec2/src/sizes.rs` | `meets_lease_on` judges a lease by its vCPUs and the memory it asks for with `--memory` alone, and leaves out the memory of its class. So a `c8a.8xlarge` meets class `m` at `2xl`, and an M host meets class `r` of its own size |
| cs2 (`cs2-default-size-ignores-class`) | `agentspace-cli/src/commands/create.rs` | The default size does not look at the class |
| cs3 (`cs3-class-not-stored`) | `agentspace-cli/src/commands/create.rs` | `record_of` stores no class, so neither the record nor the lease document holds it |
| cs4 (`cs4-class-null`) | `agentspace-state/src/lib.rs` | `base_members` writes `class` as `null` when none was asked |
| cs5 (`cs5-memory-old-text`) | `agentspace-driver-ec2/src/host.rs` | A held host with too little memory gets the reason of a host at a smaller size |
| cs6 (`cs6-gpu-pair-taken`) | `agentspace-cli/src/parse.rs` | `PAIRS` holds a second `(CLASS, "plan")` in place of `(CLASS, GPU)`, so `--class` with `--gpu` is taken, and the command then fails with `internal`, since the state file's schema refuses a record with both |
| cs7 (`cs7-platform-rule-left-out`) | `agentspace-driver-ec2/src/reasons.rs` | A class on a platform but `windows/amd64` gives no `unsupported_platform` reason |
| cs8 (`cs8-class-size-plain-text`) | `agentspace-driver-ec2/src/reasons.rs` | Class `c` or `r` at a size it has no type for gets `windows/amd64`'s plain size message |
| cs9 (`cs9-help-no-class`) | `agentspace-cli/src/help.rs` | `create`'s help has no `--class` rows |

**`cs4` fails untagged results too**, since a `class` of `null` is in every lease document it prints.

## The v1.15 4xl plants

**RFC 2119 keywords again.** E1.15-T02-S13 (#0575; D206 G4d) adds the size `4xl`, 64 vCPUs, on every platform. Its
lease CLI plants are `xs1` to `xs11`, each one edit to one file under `crates/`, in `patches`. A tagged result MUST
fail under its plant.

**What E1.15-T02-S18 (#0594; D206 G4f) changed:** `xs2`, `xs5`, `xs6`, `xs7` and `xs11` were made again. All but `xs2` make the
same faults. `xs2` gave `c8a.16xlarge` 256 GiB so that it met a plain `4xl`, which it now meets by right, so it has the
nearest fault that is still wrong, under a new name.

| Plant | File | The fault |
|---|---|---|
| xs1 (`xs1-plan-picks-4xl`) | `agentspace-plan/src/size.rs` | The last row of the plan's size ladder is `4xl`, 64 vCPUs and 256 GiB, in place of `xl` |
| xs2 (`xs2-c8a-4xl-meets-class-m`) | `agentspace-driver-ec2/src/sizes.rs` | `4xl`'s floor on `windows/amd64` is 256 GiB of memory, which `c8a.16xlarge` is then taken to have, so it meets class `m` at `4xl` |
| xs3 (`xs3-arm64-column-no-4xl`) | `agentspace-driver-ec2/src/sizes.rs` | The `linux/arm64` column has no `4xl` type |
| xs4 (`xs4-amd64-column-no-4xl`) | `agentspace-driver-ec2/src/sizes.rs` | The `linux/amd64` column has no `4xl` type |
| xs5 (`xs5-win-column-no-4xl`) | `agentspace-driver-ec2/src/sizes.rs` | The `windows/amd64` column has no `4xl` type |
| xs6 (`xs6-class-c-no-4xl`) | `agentspace-driver-ec2/src/sizes.rs` | Class `c` has no type at `4xl` |
| xs7 (`xs7-gpu-4xl-type-is-8xl`) | `agentspace-driver-ec2/src/sizes.rs` | `GPU_TYPES` gives `4xl` the types `g6.8xlarge` and `g6e.8xlarge`, with their own memory |
| xs8 (`xs8-size-message-old`) | `agentspace-driver-ec2/src/reasons.rs` | `unsupported_size` names `s, m, l, xl and 2xl` |
| xs9 (`xs9-win-message-old`) | `agentspace-driver-ec2/src/reasons.rs` | `unsupported_size_on` names `windows/amd64`'s sizes as `xl` and `2xl` |
| xs10 (`xs10-gpu-message-old`) | `agentspace-driver-ec2/src/reasons.rs` | `no_gpu_at` names a GPU lease's sizes as `xl` and `2xl` |
| xs11 (`xs11-class-message-old`) | `agentspace-driver-ec2/src/reasons.rs` | `no_class_at` names class `c`'s sizes as `2xl` alone |

## The v1.15 label plants

**RFC 2119 keywords again.** E1.15-T02-S15 (#0586; D210 Y9) lets a lease say what its host is for, with `create --label`.
Its lease CLI plants are `lb1` to `lb9`, each one edit to one file, in `patches`; `lb10` to `lb18`, of the name the label gives
the host, are [the operator's](../../operator/plants/README.md#the-v115-label-plants). A tagged result MUST fail under its
plant. The results are in [`test-label.ps1`](../test-label.ps1), and in the older files that
[conformance.md](../../../docs/conformance.md), "v1.15-T02-S15's cases and plants", names.

- **Every one fails a crate test on `linux/arm64`**, in the crates `agentspace-values`, `agentspace-state`,
  `agentspace-driver-ec2`, `agentspace-sync` and `agentspace-cli`, and compiles for `x86_64-pc-windows-msvc`.
- **Any plant that fails a test of `agentspace-cli` fails
  `the_whole_suite_creates_nothing_in_a_home_that_does_not_exist` too**, which runs that crate's tests again under a moved
  home. The table leaves it out.
- **Each MUST be built in a target folder of its own.** `git archive` gives every file the commit's time, so in a shared
  folder cargo takes an earlier plant's build of a crate as fresh, and its fault shows under the next plant.

| Plant | Tag | File, under `crates/` | The fault | Tests that fail under it on `linux/arm64` |
|---|---|---|---|---|
| lb1 | `lb1-ticket-not-padded` | `agentspace-values/src/lib.rs` | A ticket of under four digits is not padded: `5` is kept as `#5`. The state file's schema refuses it, so `create` fails with `internal` | `a_pending_or_unsatisfiable_lease_has_the_label`, `create_prints_and_records_the_label_and_tells_no_driver` and 1 more |
| lb2 | `lb2-zeros-kept` | The same | Leading zeros past four digits are kept: `000005` is `#000005`, which the schema refuses in the same way | `create_prints_and_records_the_label_and_tells_no_driver` and `a_label_that_is_a_ticket_is_a_hash_and_at_least_four_digits` |
| lb3 | `lb3-keyword-lowercased` | The same | A keyword is kept in lowercase | `a_ready_create_names_its_host_by_the_label`, `create_prints_and_records_the_label_and_tells_no_driver` and 1 more |
| lb4 | `lb4-digits-refused` | The same | A ticket with no `#` is refused | `a_ready_create_names_its_host_by_the_label`, `a_pending_or_unsatisfiable_lease_has_the_label` and 2 more |
| lb5 | `lb5-hash-letters-taken` | The same | `#abc` is taken, as the keyword `abc` | `a_label_beside_any_other_flag_changes_nothing_else`, `another_label_is_invalid_value_with_nothing_asked_or_recorded` and 2 more |
| lb6 | `lb6-not-in-document` | `agentspace-state/src/lib.rs` | `base_members` leaves `label` out, so no lease document and no list holds it | `a_label_beside_any_other_flag_changes_nothing_else`, `a_pending_or_unsatisfiable_lease_has_the_label` and 5 more |
| lb7 | `lb7-not-in-record` | The same | `push_record` leaves `label` out, so the state file does not hold it | `a_held_lease_state_lock_is_not_waited_for`, `a_label_names_a_host_that_has_no_number` and 21 more |
| lb8 | `lb8-renew-drops` | `agentspace-cli/src/commands/renew.rs` | `renew` drops the label from the record and the document | `renew_touch_and_release_keep_the_label` |
| lb9 | `lb9-help-no-label` | `agentspace-cli/src/help.rs` | `create`'s help has no `--label` rows; its usage line keeps the flag | `every_level_prints_its_block_for_dash_h_and_dash_dash_help`, `create_help_holds_the_v0_12_v1_0_v1_13_and_v1_15_parts_byte_for_byte` and 5 more |

## The v1.15 Windows minimum and class r plants

**RFC 2119 keywords again.** E1.15-T02-S18 (#0594; D206 G4f) makes a size a minimum of vCPUs and memory on `windows/amd64`,
and adds class `r`, of R hosts. Its lease CLI plants are `wr1` to `wr8`, each one fault in one file under `crates/`, in
`patches`. The operator's are [its own](../../operator/plants/README.md). A tagged result MUST fail under its plant. The
results are in [`test-class.ps1`](../test-class.ps1), [`test-v3-compatible.ps1`](../test-v3-compatible.ps1) and
[`test-unmet-lease-platform-create.ps1`](../test-unmet-lease-platform-create.ps1).

- **Class `r` beside `--gpu` has no plant of its own.** One pair in `PAIRS` refuses every class beside `--gpu`, and `cs6`
  takes it out.
- **Each MUST be built from a tree whose edited file has a new time**, or in a target folder of its own, as the label
  plants above.

| Plant | Tag | File, under `crates/` | The fault | Tests that fail under it on `linux/arm64` |
|---|---|---|---|---|
| wr1 | `wr1-class-r-no-2xl` | `agentspace-driver-ec2/src/sizes.rs` | Class `r` has no type at `2xl` | `every_class_type_has_its_sizes_vcpus_and_the_memory_its_row_says` and 16 more of `agentspace-driver-ec2`; 11 of `agentspace-sync`; 1 of `agentspace-cli` |
| wr2 | `wr2-class-judged-by-size` | The same | A held host is judged by its size's floor alone, not by the memory of the type the class asks for. On `windows/amd64` it fails the same results as `cs1`, since every type there has its size's floor | `the_named_hosts_meet_the_leases_written_out` and 8 more of `agentspace-driver-ec2`; 4 of `agentspace-sync` |
| wr3 | `wr3-win-floors-linux` | The same | `windows/amd64` has Linux's floors at `2xl` and `4xl`, 128 and 256 GiB, and the M types that meet them. It is two edits, since with the floors alone a `c8a.8xlarge` is the exact type of a plain `2xl` and still answers `ready` | `every_mapped_type_is_the_cheapest_latest_generation_c_m_or_r_type_meeting_its_floors` and 22 more of `agentspace-driver-ec2`; 9 of `agentspace-sync` |
| wr4 | `wr4-g6-8xl-has-64-gib` | The same | A `g6.8xlarge` has 64 GiB of memory, not 128, so a held one refuses class `m` at `2xl` | `every_mapped_type_holds_its_real_vcpus_and_memory` and 5 more of `agentspace-driver-ec2` |
| wr5 | `wr5-class-r-not-a-class` | `agentspace-values/src/lib.rs` | `r` is no class, so `--class r` is `invalid_value` | `a_class_is_c_m_or_r_in_any_case_and_nothing_else` of `agentspace-values`; 4 of `agentspace-cli` |
| wr6 | `wr6-class-r-linux-no-reason` | `agentspace-driver-ec2/src/reasons.rs` | Class `r` on a `linux/` platform gives no `unsupported_platform` reason | `a_class_on_any_other_platform_is_unsupported_platform_with_the_classs_message_alone` and `class_r_at_a_size_under_xl_is_unsupported_size_with_the_classs_message` |
| wr7 | `wr7-class-r-default-2xl` | `agentspace-driver-ec2/src/sizes.rs` | Class `r` with no `--size` asks for `2xl`, as class `c` does | `the_default_size_of_class_c_is_2xl_and_of_class_m_and_r_what_no_class_gives` and 3 more of `agentspace-cli` |
| wr8 | `wr8-memory-reason-no-class` | `agentspace-driver-ec2/src/text.rs` | The reason of less memory does not name the class | `the_no_capacity_message_for_less_memory_is_d206s_byte_for_byte` and 3 more of `agentspace-driver-ec2` |

**Any plant that fails a test of `agentspace-cli` fails `the_whole_suite_creates_nothing_in_a_home_that_does_not_exist` too**,
which the table leaves out.

**What was run, on `linux/arm64`:** each plant's tests of the five crates, and its conformance results with stand-ins that are
not in the repository. The counts by file are in [conformance.md](../../../docs/conformance.md), "v1.15-T02-S18's cases and
plants". No plant has run on Windows.

## The v1.15 Windows type floor plant

**RFC 2119 keywords again.** E1.15-T02-S17 (#0593; D206 E1) holds every type of a Windows host to at least 16 vCPUs, beside the
64 GiB of memory of #0573 (D206 G4b). Its plant is `patches/wd3.patch`, one edit to one file, made again for E1.15-T02-S18 (#0594) with the same fault; its `wd1` and `wd2`, of the size
of `C:`, are [the operator's](../../operator/plants/README.md#the-v115-windows-c-plants). A tagged result MUST fail under it.

**From #0685 (D249 W1) the floor is 8 vCPUs,** which the old fault's `r8a.2xlarge` has, so `wd3` has a type with 4 under a new
name.

| Plant | Tag | File, under `crates/` | The fault | Tests that fail under it on `linux/arm64` |
|---|---|---|---|---|
| wd3 | `wd3-win-size-4-vcpus` | `agentspace-driver-ec2/src/sizes.rs` | `windows/amd64` has `r8a.xlarge` at `m`: 4 vCPUs, with 32 GiB of memory | `every_type_on_windows_amd64_has_at_least_8_vcpus_and_32_gib_and_a_gpus_16_and_64`, which names the 4 vCPUs, and 23 more of `agentspace-driver-ec2`; 9 of `agentspace-sync`; 4 of `agentspace-cli` |

**The memory half of the same test has no plant in this file** since #0685.

## The v1.16 memory and disk plants

**RFC 2119 keywords again.** E1.16-T01-S06 (#0606; D217, D219) gives `agentspace lease create` the flags `--memory` and
`--disk`. From E1.17-T01-S02 (#0625; D230 X2 to X4, D234 P3) a disk is asked for by its size alone. The plants are
`md1` to `md28`, each one edit to one file, in `patches`, with `md5`, `md6`, `md11`, `md14`, `md18` and `md19` retired.
A tagged result MUST fail under its plant. The results are in [`test-memory.ps1`](../test-memory.ps1),
[`test-disk.ps1`](../test-disk.ps1), [`test-v3-compatible.ps1`](../test-v3-compatible.ps1) and
[`test-help.ps1`](../test-help.ps1), and in one result of [`test-board-plan.ps1`](../test-board-plan.ps1), tagged `md10`
to `md13`.

- **The numbers in the table are of #0625's files.** A later story that adds a result moves them, so a result's tag, and
  not its number here, says which plants fail it.
- **A plant is applied to an extraction alone,** never to the files of a branch.
- **#0625 retired five and made three again.** The speed's range and ratio checks (`md5`, `md6`, `md18`, `md19`) and the
  record that dropped a new lease's figures (`md14`) patch code that is gone or that does nothing now. `md17`, `md20`
  and `md23` were made again for the source that moved, `md17` with what now follows a disk's GiB. `md25` to `md28` are
  new.

| Plant | Tag | File, under `crates/` | The fault | Results that fail under it |
|---|---|---|---|---|
| md1 | `md1-letter-as-name` | `agentspace-values/src/lib.rs` | A letter is taken as a disk's name on Linux | 8 of `test-disk.ps1`: `DK87` to `DK92`, `DK148` and `DK164` |
| md2 | `md2-empty-words-taken` | `agentspace-values/src/disks.rs` | The words that say nothing are not looked at | 20 of `test-disk.ps1`: `DK93` to `DK108`, `DK149`, `DK165`, `DK167` and `DK174`. 1 of `test-v3-compatible.ps1` |
| md3 | `md3-windows-letter-h` | The same | Windows takes the letter `H` | 2 of `test-disk.ps1`: `DK123` and `DK124` |
| md4 | `md4-linux-disk-16384` | The same | A Linux disk may be 16384 GiB, so every Linux size refusal names it | 14 of `test-disk.ps1`: `DK62`, `DK85`, `DK132` to `DK142` and `DK171` |
| md5 | `md5-no-iops-per-gib` | The same | Retired by #0625: no disk has an IOPS asked, and its patch was deleted | None |
| md6 | `md6-no-mbps-per-iops` | The same | Retired by #0625: no disk has a MiB/s asked, and its patch was deleted | None |
| md7 | `md7-twice-taken` | `agentspace-cli/src/commands/create.rs` | One name twice is taken. The state crate then refuses the record, so `create` fails with `internal` | 8 of `test-disk.ps1`: `DK151` to `DK156`, `DK172` and `DK173` |
| md8 | `md8-fifth-disk-taken` | `agentspace-cli/src/parse.rs` | A fifth `--disk` is taken, and the state crate refuses the record | 6 of `test-disk.ps1`: `DK6` to `DK11`. 1 of `test-v3-compatible.ps1` |
| md9 | `md9-class-with-memory` | The same | `--class` with `--memory` is taken | 8 of `test-memory.ps1`: `MM16` to `MM23` |
| md10 | `md10-no-unsupported-memory` | `agentspace-driver-ec2/src/reasons.rs` | `unsupported_memory` is left out | 42 of `test-memory.ps1`: `MM67` to `MM70`, `MM99`, `MM129` to `MM158`, `MM160`, `MM162`, `MM164`, `MM165`, `MM167`, `MM169` and `MM170`. 2 of `test-disk.ps1`: `DK203` and `DK213` |
| md11 | `md11-no-unsupported-disk` | The same | Retired by #0609: place answers no `unsupported_disk`, so there is nothing to leave out, and its patch was deleted | None |
| md12 | `md12-doc-no-memory` | `agentspace-state/src/lib.rs` | The lease document leaves `memory_gib` out | 113 of `test-memory.ps1`: `MM59` to `MM72`, `MM74` to `MM82`, `MM84`, `MM85`, `MM87`, `MM88`, `MM90` to `MM100`, `MM106` to `MM173`, `MM177` to `MM182` and `MM184`. 7 of `test-disk.ps1`: `DK201` to `DK203`, `DK205`, `DK207`, `DK209` and `DK213`. 5 of `test-v3-compatible.ps1` |
| md13 | `md13-doc-no-disks` | The same | The lease document leaves `disks` out | 6 of `test-memory.ps1`: `MM177` to `MM182`. 49 of `test-disk.ps1`: `DK175` to `DK223`. 1 of `test-v3-compatible.ps1` |
| md14 | `md14-record-no-figures` | `agentspace-cli/src/commands/create.rs` | Retired by #0625: a new lease's record has no figure to drop, and its patch was deleted | None |
| md15 | `md15-memory-zero` | `agentspace-values/src/lib.rs` | Memory takes 0 | 5 of `test-memory.ps1`: `MM28`, `MM29` and `MM53` to `MM55`. 2 of `test-disk.ps1`: `DK161` and `DK169`. 1 of `test-v3-compatible.ps1` |
| md16 | `md16-resident-memory-dropped` | `agentspace-cli/src/commands/create.rs` | A resident lease's `memory_gib` is dropped | 4 of `test-memory.ps1`: `MM92` to `MM95` |
| md17 | `md17-comma-part-skipped` | `agentspace-values/src/lib.rs` | What follows a disk's GiB after a comma is skipped, and not refused | 14 of `test-disk.ps1`: `DK59` to `DK61`, `DK72` to `DK78`, `DK83`, `DK84`, `DK147` and `DK174` |
| md18 | `md18-iops-range` | `agentspace-values/src/disks.rs` | Retired by #0625: no disk has an IOPS asked, and its patch was deleted | None |
| md19 | `md19-mbps-range` | The same | Retired by #0625: no disk has a MiB/s asked, and its patch was deleted | None |
| md20 | `md20-disk-under-32` | The same | A disk may be under 32 GiB | 14 of `test-disk.ps1`: `DK62`, `DK85`, `DK86`, `DK132`, `DK133`, `DK137` to `DK141`, `DK143`, `DK145`, `DK146` and `DK171` |
| md21 | `md21-memory-no-most` | `agentspace-values/src/lib.rs` | Memory has no largest figure | 2 of `test-memory.ps1`: `MM30` and `MM31` |
| md22 | `md22-label-before-memory` | `agentspace-cli/src/commands/create.rs` | The label is checked before the memory and the disks | 1 of `test-memory.ps1`: `MM54`. 3 of `test-disk.ps1`: `DK162`, `DK170` and `DK172` |
| md23 | `md23-windows-arm64-name` | `agentspace-values/src/lib.rs` | Only `windows/amd64` takes a letter, not every platform whose OS is `windows` | 2 of `test-disk.ps1`: `DK55` and `DK214` |
| md24 | `md24-file-disk-twice` | `agentspace-state/src/lib.rs` | A state file whose record names one disk twice is taken | 1 of `test-disk.ps1`: `DK224` |
| md25 | `md25-speed-ignored` | `agentspace-values/src/lib.rs` | A disk's speed is dropped, and the text is judged without it | 44 of `test-disk.ps1`: `DK19` to `DK57`, `DK150`, `DK166`, `DK168`, `DK170` and `DK174` |
| md26 | `md26-speed-after-name` | The same | A speed is refused only after a good name, so beside any other fault of the name or of the form the form is named | 9 of `test-disk.ps1`: `DK37` to `DK41`, `DK53`, `DK54`, `DK150` and `DK166` |
| md27 | `md27-old-record-loses-figures` | `agentspace-state/src/lib.rs` | A stored disk's `iops` and `mbps` are read as absent | 4 of `test-disk.ps1`: `DK220` to `DK223`. 6 of `test-memory.ps1`: `MM177` to `MM182` |
| md28 | `md28-help-offers-speed` | `agentspace-cli/src/help.rs` | `create`'s help still offers `iops` and `mbps`, as v1.16's does | 11 of `test-help.ps1`: `create`'s help blocks and parts |

**The crate tests that fail under `md17` and `md20` to `md28`**, run on `linux/arm64` with each plant's own crate alone:

| Plant | Crate | Tests |
|---|---|---|
| md17 | `agentspace-values` | `a_text_that_has_not_the_form_is_refused_with_each_systems_own_example` |
| md20 | The same | `a_size_holds_at_each_edge_and_is_refused_one_past_it`, `a_disk_with_several_faults_is_refused_for_the_first_of_them` and `a_size_that_is_no_whole_number_in_range_is_refused_as_that` |
| md21 | The same | `memory_is_a_whole_number_of_gib_from_1_to_65536` |
| md22 | `agentspace-cli` | `a_refused_memory_or_disk_is_invalid_value_with_nothing_asked_or_recorded`, `create_reports_the_first_bad_value_in_the_tables_order` and `the_whole_suite_creates_nothing_in_a_home_that_does_not_exist` |
| md23 | `agentspace-values` | `a_disk_on_any_windows_platform_has_a_letter_kept_in_upper_case_and_up_to_16384_gib`, `a_disk_on_windows_that_is_not_d_to_g_is_refused`, `a_speed_is_refused_as_that_whatever_else_is_wrong` and `a_size_that_is_no_whole_number_in_range_is_refused_as_that` |
| md24 | `agentspace-state` | `a_memory_or_a_disk_out_of_its_rules_is_refused` |
| md25 | `agentspace-values` | `a_speed_is_refused_as_that_whatever_else_is_wrong` and `a_disk_with_several_faults_is_refused_for_the_first_of_them` |
| md26 | The same | The two of `md25` |
| md27 | `agentspace-state` | 7, `memory_and_disks_are_written_before_the_label_on_a_lease_of_any_kind_and_read_back` and `every_lease_state_sample_reads_and_writes_back_to_what_it_read` among them |
| md28 | `agentspace-cli` | 8, `create_help_holds_the_v0_12_v1_0_v1_13_v1_15_and_v1_16_parts_byte_for_byte` and `every_level_prints_its_block_for_dash_h_and_dash_dash_help` among them |

**What was run, on `linux/arm64`,** by #0625: each plant that has a patch over `test-memory.ps1`, `test-disk.ps1` and
`test-v3-compatible.ps1`, and each but `md9`, `md16` and `md21` over `test-help.ps1` too, in a throwaway copy of the lane
that is not in the repository: its stand-ins run by a small stand-in for `cmd.exe`, its path separators changed, and its
build with the Windows access rules stubbed. Each tagged result
that passes there without a plant failed under its own. The results that watch a provisioning run start fail there with
and without a plant, `MM102` to `MM105` of `md12`'s among them, so only Windows can show those. The one result of
`test-board-plan.ps1` needs a Windows credential and has not been run under a plant. No plant has run on Windows.

## The v1.16 memory and plan plants

**RFC 2119 keywords again.** E1.16-T02-S01 (#0608; D217 M1 to M4) serves a lease's memory, gives a Linux size a C type's
memory, and gives a plan's lease the memory its agents need. Its plants are `mm1` to `mm4` here and `mm5` in [the
operator's](../../operator/plants/README.md#the-v116-linux-ladder-plant), each one edit to one file under `crates/`, in
`patches`. A tagged result MUST fail under its plant.

| Plant | Tag | File, under `crates/` | The fault |
|---|---|---|---|
| mm1 | `mm1-memory-not-met` | `agentspace-driver-ec2/src/sizes.rs` | What a host meets leaves out the memory asked, so a host with too little is called `ready`, and a run sizes a host without it |
| mm2 | `mm2-wrong-size-named` | `agentspace-driver-ec2/src/reasons.rs` | `unsupported_memory` names the largest size that has the memory, not the smallest |
| mm3 | `mm3-plan-memory-off` | `agentspace-cli/src/commands/create.rs` | A plan's memory is left off the lease |
| mm4 | `mm4-floor-out` | `agentspace-plan/src/size.rs` | A plan of 3 or 4 agents asks for F1's figure and not 16 GiB |

## The v1.16 lease disk plants of the lease CLI

**RFC 2119 keywords again.** E1.16-T02-S02 (#0609; D217 K6) has the lease CLI tell a pending lease of its disks that
failed. Its two plants of the CLI are `patches/ld5.patch` and `ld6.patch`, one edit to
`agentspace-cli/src/commands/show.rs` each; the other four are [the operator folder's](../../operator/plants/README.md).
A tagged result of [`test-setup-cause-disks.ps1`](../test-setup-cause-disks.ps1) MUST fail under its plant.
[conformance.md](../../../docs/conformance.md), "E1.16-T02-S02's cases and plants", lists the cases.

| Plant | Tag | The fault |
|---|---|---|
| ld5 | `ld5-limit-wait-goes-on` | A wait ends on `disk-changing` alone, not on `disk-limit` |
| ld6 | `ld6-told-of-others-disk` | A lease is told of any disk's fault, its own or not |

The story's code also made `md10`, `rc34`, `wl1` to `wl3`, `wl7`, `wl10` and `ws9` stale; each was made again with the
same fault.

## The v1.18 name plants

**RFC 2119 keywords again.** E1.18-T01-S02 (#0630) looks for a user's name as a word of its own in a check, and hides it
everywhere but inside agentspace in a mask. Its plants are `patches/nw1.patch` to `nw7.patch`. A result of
[`test-name-as-a-word.ps1`](../test-name-as-a-word.ps1) tagged with `nw1` to `nw4` MUST fail under it. `nw5` to `nw7` are
of the crates' tests, which carry no tag: [conformance.md](../../../docs/conformance.md), "E1.18-T01-S02's cases and
plants", names what fails.

| Plant | Tag | File | The fault |
|---|---|---|---|
| nw1 | `nw1-check-looks-anywhere` | `conformance/name-common.ps1` | The check finds a name inside another word |
| nw2 | `nw2-mask-whole-words-alone` | `conformance/name-common.ps1` | The mask leaves a name with a letter or a digit beside it |
| nw3 | `nw3-mask-hides-agentspace` | `conformance/name-common.ps1` | The mask hides the name inside agentspace too |
| nw4 | `nw4-mask-goes-on` | `scripts/live/mask.ps1` and `conformance/mask-common.ps1` | Each mask loads without `name-common.ps1`, or with one that lacks the rule |
| nw5 | None | `crates/agentspace-cli/tests/common/name_in.rs` | The Rust helper finds a name inside another word |
| nw6 | None | The four crates' `tests/common` files | None of the four checks looks for a name |
| nw7 | None | The four crates' `tests/common` files | None of the four checks takes the name from the environment |

`nw1` to `nw4` change `.ps1` files, so in an extraction each MUST be applied with `git apply --ignore-whitespace`, as
`x1` above.

## The v1.20 for and ticket word plants

**RFC 2119 keywords again.** E1.20-T00a-S03 (#0664; D248) adds `create --for`, and lets `--label` take a ticket with a word
behind it. Its lease CLI plants are `fr1` to `fr3`, `fr10` to `fr12`, `fr15` and `lb19` to `lb22`, each one fault under
`crates/`, in `patches`. `fr4` to `fr9`, `fr13` and `fr14`, of the name a lease's `for` gives its host, are
[the operator's](../../operator/plants/README.md#the-v120-for-plants). A tagged result MUST fail under its plant. The
results are in [`test-for.ps1`](../test-for.ps1) and [`test-label.ps1`](../test-label.ps1), with others in
[`test-help.ps1`](../test-help.ps1) and [`test-v3-compatible.ps1`](../test-v3-compatible.ps1).

- **`lb1` to `lb7`, `lb9`, `md16`, `md22` and `md28` were made again, with the same faults,** for this story's code. `lb1` and
  `lb2` change a ticket with a word behind it too.
- **Each MUST be built in a target folder of its own**, as the v1.15 label plants above.

| Plant | Tag | File, under `crates/` | The fault |
|---|---|---|---|
| fr1 | `fr1-not-in-document` | `agentspace-state/src/lib.rs` | No lease document and no list holds `for` |
| fr2 | `fr2-not-in-record` | The same | The state file does not hold `for` |
| fr3 | `fr3-renew-drops` | `agentspace-cli/src/commands/renew.rs` | `renew` drops `for` |
| fr10 | `fr10-for-looked-up` | `agentspace-cli/src/commands/create.rs` | The project check is applied to `for` too, so a name that agentspace does not know is `unknown_project` |
| fr11 | `fr11-any-name-taken` | The same | Any value of `--for` is taken, trimmed and in lowercase, with no name rule |
| fr12 | `fr12-label-read-first` | The same | The label is checked before `for` |
| fr15 | `fr15-help-no-for` | `agentspace-cli/src/help.rs` | `create`'s help has no `--for` rows; its usage line keeps the flag |
| lb19 | `lb19-word-dropped` | `agentspace-values/src/lib.rs` | The word behind a ticket is dropped |
| lb20 | `lb20-word-ticket-not-padded` | The same | A ticket of under four digits before a word is not padded |
| lb21 | `lb21-word-lowercased` | The same | The word behind a ticket is lowercased |
| lb22 | `lb22-word-first-anything` | The same | The word behind a ticket need not start with a letter |

## The v1.20 who tries again plants

**RFC 2119 keywords again.** E1.20-T01-S02 (#0679; D252 A1 to A5) has a pending lease say what stands in the way and who
tries again, ends a wait for a region with no network and for a stack that is stuck, and makes the next try due 1 minute
after one that AWS had no host free for. Its lease CLI plants are `patches/ta1.patch` to `ta9.patch` and `ta11.patch` to `ta14.patch`, one
fault in one file under `crates/` each, so each is applied with a plain `git apply`. `ta10`, of the note a run leaves, is
[the operator's](../../operator/plants/README.md#the-v120-no-network-plant). A tagged result MUST fail under its plant;
[conformance.md](../../../docs/conformance.md), "E1.20-T01-S02's cases and plants", lists them.

- **The Rust tests in the table were read from planted runs on `linux/arm64`**, one plant at a time: every test of
  `agentspace-cli` for a plant of `show.rs`, and of `agentspace-driver-ec2` and `agentspace-cli` for one of `host.rs`. Each
  plant also passed `cargo check -p agentspace-operator -p agentspace-cli --target x86_64-pc-windows-msvc`. Under each plant of
  `show.rs`, `the_whole_suite_creates_nothing_in_a_home_that_does_not_exist` fails too, since it runs the suite.
- **Each MUST be built in a target folder of its own**, as the v1.15 label plants above.

| Plant | Tag | File | The fault | Rust tests that fail under it on `linux/arm64` |
|---|---|---|---|---|
| ta1 | `ta1-stuck-as-found` | `agentspace-cli/src/commands/show.rs` | A last try that found the stack stuck gets the plain line of what a try found | `every_cause_of_a_failed_try_is_told_once_and_four_of_them_end_a_wait` and 3 more |
| ta2 | `ta2-stuck-wait-goes-on` | The same | A `stack-stuck` note does not end a wait | `every_cause_of_a_failed_try_is_told_once_and_four_of_them_end_a_wait` and 3 more |
| ta3 | `ta3-no-network-as-found` | The same | A last try that found no network gets the plain line of what a try found | `a_region_with_no_network_is_named_in_the_command_that_makes_one` and 4 more |
| ta4 | `ta4-no-network-wait-goes-on` | The same | A `no-network` note does not end a wait | `a_region_with_no_network_is_named_in_the_command_that_makes_one` and 4 more |
| ta5 | `ta5-no-room-every-5-minutes` | The same | The line of a type with no host free says every 5 minutes | `a_try_with_no_host_free_names_its_type_and_zones_and_a_wait_goes_on` |
| ta6 | `ta6-later-names-nobody` | The same | The lines of a step, of a disk that failed and of a try that could not be started end as before v1.20 | `every_cause_of_a_failed_try_is_told_once_and_four_of_them_end_a_wait` and 8 more |
| ta7 | `ta7-no-room-waits-5-minutes` | `agentspace-driver-ec2/src/host.rs` | A try after one that found no host free is due at 5 minutes | `spacing_is_one_minute_after_a_run_aws_had_no_host_free_for_and_five_after_any_other` and 2 more |
| ta8 | `ta8-every-failure-one-minute` | The same | A try is due at 1 minute after a note of any word | `spacing_is_one_minute_after_a_run_aws_had_no_host_free_for_and_five_after_any_other` and 2 more |
| ta9 | `ta9-older-note-counts` | The same | A `no-capacity` note older than the last try's start makes the next due at 1 minute | `spacing_is_one_minute_after_a_run_aws_had_no_host_free_for_and_five_after_any_other` |
| ta11 | `ta11-line-names-us-east-2` | `agentspace-cli/src/commands/show.rs` | The line of a region with no network names us-east-2, whatever the note's region | `a_region_with_no_network_is_named_in_the_command_that_makes_one` and 4 more |
| ta12 | `ta12-start-failed-code-lost` | The same | The line of a machine that AWS could not start does not hold AWS's code | `a_machine_aws_could_not_start_is_told_with_awss_code_and_a_wait_goes_on` |
| ta13 | `ta13-ask-again-once-right` | The same | The lines of what a person puts right end as before v1.20 | `every_cause_of_a_failed_try_is_told_once_and_four_of_them_end_a_wait` and 10 more |
| ta14 | `ta14-ask-again-later` | The same | The two lines of a disk that AWS will not change yet end as before v1.20 | `a_disk_of_the_leases_own_is_told_and_a_change_aws_will_not_make_ends_a_wait` and 2 more |

The story's code also made `ld5`, `rc34`, `wl1`, `wl7` and the maker's `rr5` stale; each was made again with the same
fault, and its tests run again on `linux/arm64`.

## The v1.20 held file plant

**RFC 2119 keywords again.** E1.20-T01-S04 (#0681) has the deletes and moves of alias files, and the deletion of a lease's
folder, wait while another program has a file open ([state.md, Replacing a file](../../../docs/state.md#replacing-a-file)).
Its one plant is in `patches`, under `crates/`. No case that starts the program can hold a file for just a moment of its
delete, so crate tests catch it. All but one run on Windows alone, since no other system refuses to delete an open file.

| Plant | File, under `crates/` | The fault | The tests that fail |
|---|---|---|---|
| `hd1-one-try` | `agentspace-alias/src/held.rs` | Each delete and move is tried once | In `agentspace-alias/tests/held_windows.rs` all three, in `agentspace-credential/tests/held_windows.rs` both. And on every system `a_file_that_is_its_callers_no_more_is_left` of `held.rs` |

## The v1.20 smallest size and request reading plants

**RFC 2119 keywords again.** E1.20-T01-S08 (#0685; D249) makes `l` the smallest Windows size, gives a lease that names no size
the smallest one, and has `create` say how it read a request, and ask. Its lease CLI plants are `rd1`, `rd2`, `rd6`, `rd7`
and `rq2` to `rq25`, each one fault under `crates/`, in `patches`. A tagged result MUST fail under its plant. The results are
in [`test-request-reading.ps1`](../test-request-reading.ps1) and
[`test-request-reading-console.ps1`](../test-request-reading-console.ps1), with others in the files of the sizes.

**These were made again for it, with the same faults:** `cs2`, `cs9`, `md28`, `mm3`, `up1`, `up2`, `up3`, `up9`, `wr1`, `wr3`,
`wr7`, `ws3` to `ws7`, `ws10`, `xs2`, `xs5`, `xs9` and `xs11`. `ws1` and `wd3` have a new fault each, since the old one is now
right ([above](#the-v115-windows-size-plants)).

| Plant | Tag | File, under `crates/` | The fault |
|---|---|---|---|
| rd1 | `rd1-linux-default-m` | `agentspace-cli/src/commands/create.rs` | A lease on a Linux platform that names no size gets `m`, as in v1.19 |
| rd2 | `rd2-win-resident-l` | The same | A resident lease on `windows/amd64` gets that platform's smallest size, `l` |
| rd6 | `rd6-win-plan-always-l` | The same | A plan on `windows/amd64` is `l`, however large it is |
| rd7 | `rd7-gpu-host-meets-no-l` | `agentspace-driver-ec2/src/sizes.rs` | A GPU host meets no lease of size `l` |
| rq2 | `rq2-line-after-checks` | `agentspace-cli/src/commands/create.rs` | The line is written after the project check and the sign-in check, not before them |
| rq3 | `rq3-refused-value-has-a-line` | The same | A value that is refused has a line, with `unknown` in it |
| rq4 | `rq4-line-form` | The same | The line writes the memory with no space before `GiB` |
| rq5 | `rq5-cpu-from-floors` | `agentspace-driver-ec2/src/sizes.rs` | The line reads the size's own machine, and no GPU, class or memory of the request |
| rq6 | `rq6-left-out-not-asked` | `agentspace-cli/src/commands/create.rs` | A request that leaves something out makes its lease with no yes |
| rq7 | `rq7-asks-when-named` | The same | A request that names its size and platform needs a yes too |
| rq8 | `rq8-platform-left-out-taken` | The same | A platform that is left out needs no yes |
| rq9 | `rq9-asks-with-no-console` | The same | It asks where there is no console, and so waits |
| rq10 | `rq10-short-lowercase-only` | `agentspace-cli/src/parse.rs` | `-y`, `-f` and `-q` are taken in lowercase alone |
| rq11 | `rq11-force-is-no-yes` | `agentspace-cli/src/commands/create.rs` | `--force` is no yes |
| rq12 | `rq12-quiet-is-a-yes` | The same | `--quiet` is a yes |
| rq13 | `rq13-quiet-ignored` | The same | `--quiet` leaves the line in |
| rq14 | `rq14-short-on-every-command` | `agentspace-cli/src/parse.rs` | `-y`, `-f` and `-q` are taken by every subcommand |
| rq15 | `rq15-repeat-taken` | The same | A switch may be given twice |
| rq16 | `rq16-answer-any-yes` | `agentspace-cli/src/commands/create.rs` | Any answer is a yes |
| rq17 | `rq17-field-always-platform` | The same | The error's `field` is `platform` when the size alone was left out |
| rq18 | `rq18-yes-takes-smallest` | The same | With a yes, a size that the line names is replaced by the smallest |
| rq19 | `rq19-quiet-drops-warnings` | The same | `--quiet` skips the call whose failure is warned of, so the warning is gone |
| rq20 | `rq20-plan-is-no-size` | The same | A plan does not count as a size, so a line with a plan needs a yes |
| rq21 | `rq21-switch-takes-a-value` | `agentspace-cli/src/parse.rs` | `--yes=x` is taken as `--yes` |
| rq22 | `rq22-quiet-asks` | `agentspace-cli/src/commands/create.rs` | `--quiet` asks at a console |
| rq23 | `rq23-help-no-reading` | `agentspace-cli/src/help.rs` | `create`'s help says nothing of the line, and has no rows of the switches |
| rq24 | `rq24-never-asks-at-console` | `agentspace-cli/src/commands/create.rs` | It never asks, at a console either |
| rq25 | `rq25-half-a-console` | `agentspace-cli/src/console.rs` | A console for stdin or for stderr is enough to ask |

- **`rq16`, `rq22`, `rq24` and `rq25` have results in the console file alone,** which runs only on Windows.
- **Any plant of this table that changes the line fails many untagged results too,** since the harness takes the line off
  stderr only in its exact form.
- **Each MUST be built from a tree whose edited file has a new time**, or in a target folder of its own.
