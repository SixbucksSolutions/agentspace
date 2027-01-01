#Requires -Version 7
# A conformance check under D34: it drives the keeper only as a separate process, through what docs/keeper.md and docs/state.md document, with stand-ins for the operator, the lease CLI and ssh (programs outside agentspace). See docs/conformance.md.
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# THE PROOF-OF-LIFE CHECK (v1.05-T01, docs/keeper.md, "The idle backstop": "A host's proof of life", "A running host's read", "When it runs",
# "A check", "What a check changes", "Its programs", "Its log", "Its arguments" and "Its conformance cases", cases A1 to A23, and "The keeper's
# end"; A1 to A14 written by E1.05-T01-S03, card #0432; D153 F10, F11, F13; D156 T10, T11; A15 to A17 by E1.08-T01-S03, card #0470; D171 G2,
# G5; D172 K3, K8; A18 to A22 by E1.13-T01-S04, card #0514; D191 I4, I5; A7a to A7i and A23 by E1.15-T02-S02, card #0554; D206 W3, D130 pin
# I9). It replaces the cases I1 to I39 of the idle backstop that read Terry's input,
# which D153 F13 retired. A keeper's check reads <state>\leases.json and groups its live leases by host. A host whose newest recorded proof
# (each live lease's touched_at, or its created_at where it has none) is under an hour old is kept with no program started. For the others it
# runs one `status -All`: a stopped host is judged by its records, a running host of any of the three platforms is read by `status -Host
# <project> -Quiet`, with `-Platform <os/arch>` before `-Quiet` off linux/arm64, and one ssh read (the newest transcript time of any origin
# and the proof file's time), and anything else is left with one line. A `status -All` that
# exits 1 is judged host by host like one that exits 0, but for one that reports the AWS sign-in expired or names no host (D191 I4, I5). A host whose newest
# proof is an hour old or more has every live lease released, a resident one included, then one `alive acted` line. Each result is one line of
# <state>\idle.log. It checks behavior that a keeper before #0432 does not have, so it is expected to FAIL against such a keeper.
#
# Each case runs against the program that AGENTSPACE_KEEPER_CMD names (or its default, through the harness) with the keeper's own arguments
# unchanged: <program> -SshExe <stub> -Watch -IntervalSeconds 1 -MaxPasses <n> -IdleIntervalSeconds 2. Each runs with a throwaway USERPROFILE
# and state folder, and no host registry, so no holder is started and the keeper's passes do nothing. A15, A16, A17d and A17e alone write one,
# with swimcoach's host in it, and name an -SshExe that does not exist, so each pass logs one `failed` line for its holder and starts nothing:
# their cases count passes by those lines. The three seams,
# AGENTSPACE_IDLE_OPERATOR_CMD, AGENTSPACE_IDLE_LEASE_CMD and AGENTSPACE_IDLE_SSH_CMD, name the stand-ins idle-operator-stub.cmd,
# idle-lease-stub.cmd and idle-ssh-stub.cmd, copied into the case's home. Each prints to the stream the real program prints to (the operator's
# report to stderr, the lease CLI's document to stdout, ssh's remote output to stdout), records the time and the raw argument text of each call
# to a file of its own beside it (op-calls.txt, lease-calls.txt, ssh-calls.txt) and to order.txt, which the three share, and exits with the
# code the case scripted in a file beside it. The lease stand-in records a `lease get`, which the keeper asks for each pending lease from
# v1.20-T01-S03 (#0680; test-unmet-keeper-waiting.ps1), to get-calls.txt alone, so no record a case of this file reads holds one.
# The ssh stand-in finds its answer by the host alias, the ninth argument since D156 T11 added the
# fourth `-o` pair. The case reads each call's arguments from the raw text with the argument rules of the C runtime, so a check asserts the
# program and every argument, never the quoting (keeper.md, "Its programs"). Each also records to no-start.txt whether AGENTSPACE_NO_START is 1,
# is unset or is something else, never its value. As the real operator, the operator stand-in refuses a status -Host value that holds a
# period with exit 2, so a keeper that gives it a host's name in place of the project cannot read that host. A stand-in hangs at a call only when the case put a .hang file beside it for that call
# (status-all, status-host-<project>, release-<id> or ssh-<alias>), until the case writes go.txt or for at least 150 seconds, past every
# bound of keeper.md; while it or a program it started runs, held.txt beside it is held open. keeper-common.ps1 also names tripwires for aws, ssh and scp; every
# case asserts that each was started 0 times. A seam stand-in's own times are the system's local times of day; a log time is UTC.
#
# The host's proof is what the ssh stand-in prints: at most one transcript time line, `"timestamp":"<time>"`, then at most one
# `alive <seconds>` line, then `read-ok` (keeper.md, "A running host's read"). A recorded proof is the case's own leases.json, a lease's
# created_at or touched_at relative to the real clock (docs/state.md, What a recorded touch adds). No real transcript, host registry or
# program is read.
#
# Cases (one result line per check, each named `keeper.md#the-idle-backstop (A<n>): <text> (plant <id>-<name>)`, or `(no plant: <why>)`):
#   A1  (T1) Host p running; a ready and a released lease recorded 2026-11-17 and a pending one recorded an hour before them; a transcript
#       time 2 hours ago and a proof file 90 minutes old: the pending lease released first, before status -All, with its own line `alive acted
#       project=p platform=linux/arm64 last=2026-11-17T07:00:00Z released=1 of=1` (v1.20-T01-S03, #0680), then the ready lease, with `alive acted
#       project=p platform=linux/arm64 last=<the proof file's time> released=1 of=1`; no down; no line holds a lease ID, alias or path.
#   A2  (T2) As A1, but a transcript time 10 minutes ago: the pending lease's line alone, and the ready lease is never released.
#   A3  (T3) As A1, but the proof file 10 minutes old and the transcript time 3 hours ago: the same as A2.
#   A4  (T4) A lease touched 10 minutes ago: no line and no stand-in started; the control, a touch 2 hours old, is released.
#   A5  (T5) A resident and a plain lease on host p, stale: both released, released=2 of=2.
#   A6  (T6) Hosts alpha and beta running, a lease each, stale; ssh to alpha exits 255: `idle failed step=host host=alpha reason=ssh exited
#       255.`, then beta released with its line; alpha's lease is not released.
#   A7  (T7; D206 W3, which changed what D130 pinned here) Project p's host off linux/arm64, p.<os>-<arch>, running, its lease stale.
#       A7a: windows/amd64, a transcript time 2 hours ago and a proof file 90 minutes old: status -All, status -Host p -Platform
#       windows/amd64 -Quiet, ssh with its ten arguments (the alias agentspace-host.p.windows-amd64 and the Windows read), the release, then
#       `alive acted project=p platform=windows/amd64 last=<the proof file's time> released=1 of=1`; ssh is given AGENTSPACE_NO_START=1. A7b:
#       the proof file 10 minutes old, the transcript time 3 hours ago: no line, no release. A7c: the transcript time 10 minutes ago, the proof
#       file 3 hours old: no line, no release. A7d: ssh exits 1, beside a stale linux/arm64 host q that is stopped: `idle failed step=host
#       host=p.windows-amd64 reason=ssh exited 1.`, then q's lease released; p's is not. A7e: linux/amd64, as A7a, with the Linux read of
#       linux/arm64. A7f: linux/amd64, as A7b. A7g: linux/amd64, ssh exits 3: `idle failed step=host host=p.linux-amd64 reason=ssh exited
#       3.`, no release. A7h: a windows/amd64 lease, and the report's part p.windows-amd64 has the Platform line linux/amd64: `idle failed
#       step=host host=p.windows-amd64 reason=The status report gives another platform for the host.`, and only status -All runs. A7i:
#       windows/amd64, ssh exits 3 with nothing on stdout, as the Windows read does for a transcript, or its folder, that cannot be read:
#       `idle failed step=host host=p.windows-amd64 reason=A transcript on the host, or its folder, could not be read.`, no release.
#   A8  (T8) A8a: host p stopped, its records stale: its lease released with no status -Host and no ssh, `last=` the record's time. A8b: host
#       p stopping: `reason=The host is neither running nor stopped.`, no release. A8c: host p not in the report: `reason=The host is not in
#       the status report.`, no release.
#   A9  (T9; D191 I4) status -All exits 1 with a report that names no host: every line `idle failed step=status reason=status -All exited 1.`;
#       nothing released, no status -Host, no ssh.
#   A10 (T10) Two stale leases on alpha, one on beta. A10a: the first release exits 1: `idle failed step=release host=alpha reason=lease
#       release exited 1.`, alpha's second lease not tried, no acted line for alpha, beta released with its line. A10b: the first release exits
#       3: it counts, released=2 of=2 for alpha.
#   A11 (T11) A lease created 50 minutes ago, no touch, host p running with no host proof: no line and no stand-in started; the control, a
#       lease created 2 hours ago, is released.
#   A12 (T15) -IdleSeconds, -IdleWarnSeconds and -ResidentSeconds are unknown arguments: exit 2, the error and the two usage lines, nothing logged.
#   A13 (T17) Host p running, kept by a fresh transcript time: status -Host p -Quiet before ssh, and ssh receives exactly its ten arguments,
#       -o BatchMode=yes -o ClearAllForwardings=yes -o ConnectTimeout=30 -o SetEnv=AGENTSPACE_NO_PROOF=1, the alias agentspace-host.p and the
#       remote command.
#   A14 (the architect's addition to #0432's touch, D156 T10) Two leases of host p, both stale by their records, and a stale host read; the
#       build's real lease CLI, the program AGENTSPACE_CMD names as the lease-cli lane names it, runs `lease touch` on the first lease alone in
#       the case's home: that record gains touched_at and the other is unchanged, member by member; then the keeper's check, with the
#       stand-ins, releases neither lease and writes no alive acted line; the control, both records stale again, releases both. From v1.08
#       (E1.08-T01-S02, #0469; D171 G4, D172 K7) the touch of a ready Linux lease makes one ssh connection, so that one process start alone is
#       given its own quiet ssh stand-in through AGENTSPACE_SSH_CMD (put back right after), and the check counts its starts as one check, one
#       start; the keeper's own runs keep keeper-common.ps1's ssh tripwire, which A14 still asserts was started 0 times.
#   A15 (D171 G5) status -All hangs: at least 3 more passes run while it does. A check never holds a pass.
#   A16 (D171 G5) status -All hangs over at least 7 passes a second apart, so 3 intervals of 2 seconds: it is the only program started. Once it
#       has ended, the next check's status -All comes, no sooner than 2 seconds later.
#   A17 (D172 K8) The keeper's end by -MaxPasses with a program under way. status -All (A17a), status -Host (A17b) and ssh (A17c) hang: the
#       keeper exits 0 well inside the program's bound, nothing the stand-in started is left, no line is written and no later program was
#       started. A17d: two stale leases of one host, the first release hangs: the keeper waits for it, then exits 0; the second release is
#       never started and no line is written. A17e: one stale lease, its release hangs: the keeper waits, then writes the host's alive acted
#       line and exits 0.
#   A18 (D191 I4) status -All exits 1: hosts alpha and beta, a stale lease each; alpha failed, so its part is its Host line and the failure's
#       text with no State line, and beta is reported stopped, whole: `idle failed step=host host=alpha reason=The status report gives no state
#       for the host.`, then beta's lease released with its alive acted line; alpha's lease is never released.
#   A19 (D191 I5) status -All exits 1: a stopped silent host reported whole, then the sign-in message as the last line: every line
#       `idle failed step=status reason=status -All exited 1: the AWS sign-in has expired.`; nothing released; only status -All runs.
#   A20 (D191 I4) status -All exits 2 with a whole report of a stopped silent host: every line `idle failed step=status reason=status -All
#       exited 2.`; nothing released.
#   A21 (D191 I4) status -All exits 0, a host with `Instance  none recorded` and no State line: `idle failed step=host host=p reason=The
#       status report gives no state for the host.`; nothing released.
#   A22 (D191 I4) status -All exits 1: hosts alpha and beta, a stale lease each; the report names beta alone, stopped: `idle failed step=host
#       host=alpha reason=The host is not in the status report.`, then beta's lease released with its alive acted line; alpha's is not.
#   A23 (D130 pin I9) Host p running, ssh exits 0 with a transcript time 2 hours ago and no read-ok line: `idle failed step=host host=p
#       reason=The read gave no read-ok line.`; no release.
#
# Controls: a case that shows that nothing happened (A4, A11) is followed by a control, a second keeper over the same fixture changed so that
# an act is due, which shows the keeper was checking. A control is named (no plant: control) and proves nothing about a plant.
#
# Timing: every wait is on what a case checks for, with a deadline, never a fixed sleep. A keeper's end cuts its check short (D172 K8), so a
# case MUST NOT count on a check that starts a program to end within a number of passes: A2, A3, A7b, A7c, A7f to A7i, A8b, A8c, A9, A13, A19 to A21 and A23 wait until a third
# status -All is recorded, which shows two whole checks, since a check starts only after the one before it ended, take what they read, and
# stop the keeper; the last group of calls MAY be part of a check. A4, A11 and A14 let their first keeper end by -MaxPasses, at least two
# checks: their checks start no program, so each ends in milliseconds. A17 needs its keeper to end while a call hangs, so it judges only a
# keeper whose check reached that call, and tries once more, with 35 passes in place of 15, when the keeper ended before it (Start-HeldKeeper).
# A17d and A17e then give a keeper that MUST NOT end yet 5 seconds to end: a window no wait can replace, which can miss a fault under load and
# never invents one. The stand-ins never change leases.json, so a keeper's later
# checks release the same leases again; a case that waits for an act reads what it holds at once when the first line it waits for is seen.
#
# Gaps: the parts of keeper.md's rows that no line of this file asserts, each with its reason.
#   - "The keeper's end" and "When it runs": a release that fails during the end, a check that panics, and a thread that cannot be started are
#     the crate's own tests (ThreadIdleChecks, idle_tests.rs, mod beside).
#   - "Its programs": the four bounds, the kill of a program's whole tree at its bound, the throttling of each program (D171 G6), a .cmd run through cmd.exe, the working folder, the
#     empty standard input, the hidden window and the panic's catch are the keeper crate's own tests (through its IdleRunner seam). No
#     stand-in here is let run to a bound: A17's hang, and the keeper's end comes first. The stand-ins are .cmd files, so every call here goes through cmd.exe.
#   - "A check": the hour's exact edge (a proof exactly 60 minutes old releases, one a second younger keeps), a ready lease past its
#     expires_at, an unreadable leases.json, and each unreadable read but ssh's exit and a missing read-ok (A23) (status -Host's failure, a
#     read past its bound, a line that is not a time, a bad alive line) are the crate's own tests: the edge needs a clock the case does not
#     hold.
#   - "A running host's read": what the Windows read does on a host, its exit 3 included. The stand-in runs no script: A7a asserts the
#     text that is sent, A7i what the keeper makes of exit 3, and the run of it is live.
#   - "A check": a running host of a platform that is none of the three, and a linux/arm64 or linux/amd64 host whose Platform line is wrong
#     or missing, are the crate's own tests.
#   - "Its log": the five tries of a locked log, and the bytes (no BOM, one LF); the line forms are asserted.
#
# THE PLANT TABLE. Each plant is one edit to crates/agentspace-keeper/src/idle.rs (ka21's is two, the second in watch.rs), made in a copy of the
# tree (a `git archive` of the head), never in a worktree. Each plant's old text MUST be found once in the file. ka25 to ka36 are patch files
# in conformance\keeper\plants\patches\ (conformance\keeper\holder-refused-plants.md). A result line carries the ids of the plants it MUST fail on;
# a result no plant of the table can fail says (no plant: <why>). docs/conformance.md, "The edits of ka1 to ka24, exactly", gives each edit.
#
#   id                         The edit, and the results that carry it
#   ka1-stale-kept             check: `if !self.release(host, proof, now) { return; }` becomes `let _ = proof;`. A1, A5, A6 (beta), A7a, A7d
#                              (q), A7e, A8a, A10, A18 and A22 (beta).
#   ka2-transcript-ignored     check: `[Some(recorded), read.time, read.alive]` drops `read.time` for `None`. A2, A7c and A13.
#   ka3-alive-ignored          check: the same array drops `read.alive` for `None`. A1, A7a and A7e (the line's last=), A3, A7b and A7f.
#   ka4-touch-ignored          recorded_proof: `r.touched_at.as_deref().unwrap_or(&r.created_at)` becomes `r.created_at.as_str()`. A4.
#   ka5-records-not-first      check: `.filter(|h| !h.recorded_ms.is_some_and(|r| fresh(now, r)))` becomes `.filter(|_| true)`. A4 and A11
#                              (no stand-in started).
#   ka6-resident-skipped       live_hosts: a resident record is not live. A5.
#   ka7-unreadable-released    check: an unreadable read reads as no host proof. A6 (alpha's lease), A7d (p's lease), A7g, A7i and A23.
#   ka8-no-setenv              SSH_OPTIONS: the `-o SetEnv=AGENTSPACE_NO_PROOF=1` pair is removed. A7a, A7e and A13. The stand-in ssh finds
#                              the alias by its place, so under this plant it answers no read, and each case that needs one
#                              fails too: A1 to A3, A7a to A7c, A7e and A7f. Those results do not name it.
#   ka9-release-goes-on        release: a failed release `continue`s to the host's next lease. A10a.
#   ka10-exit3-fails           release: `r.exit == 0 || r.exit == 3` becomes `r.exit == 0`. A10b.
#   ka11-stopped-left          check: `Reported::Stopped => HostRead::default(),` becomes `Reported::Stopped => continue,`. A7d (q), A8a, A18
#                              and A22 (beta).
#   ka12-unreadable-ends-check check: an unreadable host `return`s from the check. A6 (beta) and A7d (q).
#   ka13-hour-inclusive        fresh: `< PROOF_HOUR_MS` becomes `<= PROOF_HOUR_MS`. No case here: the hour's edge is the crate's own test.
#   ka15-act-on-status-fail    check: a report is judged whatever status -All's exit code is. A20.
#   ka16-remote-percent        remote_command: stat's format is `'alive %Y'` again. No result line: the crate's own tests show it on every
#                              target; here every Linux read through the batch stand-in then cannot start.
#   ka17-no-reread             release: the host's first read stands in for the second. No case here: a stand-in cannot write leases.json
#                              while a check runs, so the crate's own test shows it.
#   ka18-no-start-missing      read_host: the ssh read is not given AGENTSPACE_NO_START. A7a and A13.
#   ka19-no-start-everywhere   run: every program is given AGENTSPACE_NO_START=1. A1 (the lease CLI) and A13 (the operator).
#   ka20-check-on-the-loop     start: the check has ended before it returns. A15 (and A17, whose keepers then end late, with no result naming it).
#   ka21-second-check          start, and watch.rs's idle_due_at: a check under way does not stop another. A16.
#   ka22-end-leaves-a-read     is_ending: a program's waits do not see the keeper's end. A17a, A17b and A17c.
#   ka23-end-cuts-a-release    release: the keeper's end cuts a release short. A17d and A17e.
#   ka24-end-starts-more       run: a program is started though the keeper is ending. A17d.
#   ka25-exit1-fails-whole     check: an exit of 1 fails the check whole, as before D191; the sign-in test before it stands. A18 and A22.
#   ka26-no-state-released     a host with no State line reads as stopped. A18 and A21.
#   ka27-sign-in-unread        check: the sign-in message is not looked for. A19.
#   ka28-no-host-judged        check: an exit of 1 whose report names no host is judged host by host. A9.
#   ka29-codex-unread          remote_command: reads ~/.claude/projects and the proof file alone, as before D197 (#0524). A7e and A13.
#   ka30-windows-left          platform_refused: windows/amd64 is a platform the keeper cannot read. A7a to A7c, A7d's lines, A7h's lines
#                              and A7i.
#   ka31-linux-amd64-left      platform_refused: the same for linux/amd64. A7e, A7f and A7g.
#   ka32-host-name-passed      read_host: status -Host is given the host's name, not the project, so the operator stand-in refuses it and
#                              the host is left. A7a to A7c, A7d's lines, A7e to A7g and A7i.
#   ka33-linux-remote-to-windows  remote_for: a windows/amd64 host is sent the Linux remote. A7a's ten arguments.
#   ka34-platform-line-unread  platform_refused: the report's Platform line is not compared. A7h.
#   ka35-no-read-ok-taken      parse_remote: an answer with no read-ok line reads as whole. A23.
#   ka36-unreadable-unnamed    read_host: a Windows host's exit 3 is not told apart, so its reason is `ssh exited 3.`. A7i's lines.
#
# A14 carries a plant of the lease CLI, not of idle.rs: kt1-touch-writes-nothing, one edit to crates/agentspace-cli/src/commands/touch.rs
# (docs/conformance.md, "The edits of kt1 to kt7, exactly"), under which the touch exits 0 and writes nothing, so the keeper releases both.
#
# What it touches: the same as test-keeper.ps1 (conformance/keeper/keeper-common.ps1): a throwaway folder per case under $env:TEMP, the
# harness's child environment for it on every process, and only processes this run started, each stopped by a checked PID. The real
# %USERPROFILE%\.agentspace, ~/.ssh, ssh.exe, the keeper task, the real Claude transcripts and the box are never read, written, listed or
# hashed, and no AWS call is made. Every write and delete goes through Assert-ConformancePath at the call. A check reports a mismatch by name
# or count, never by the value of a variable it captured.
#
# Output: PASS <check name>, FAIL <check name>: <reason>, SKIPPED <check name>: <reason>, then one summary line; exit 0 when every check
# passed, 1 when any failed, 2 when none failed but any was skipped.
# Run:  pwsh -NoProfile -File conformance\keeper\test-unmet-keeper-idle.ps1 [-Case <wildcard>]
param([string]$Case = '*')
$ErrorActionPreference = 'Stop'

if (-not $IsWindows) {
  Write-Output 'SKIPPED keeper.md#the-idle-backstop: The keeper specified is a Windows keeper; this host is not Windows.'
  Write-Output '0 passed, 0 failed, 1 skipped'
  exit 2
}

. (Join-Path $PSScriptRoot 'keeper-common.ps1')
# No registry: a missing hosts.json reads as no records (D128), so the keeper holds nothing and starts no holder.

# Resolved before the first case, which strips AGENTSPACE_* from the environment.
$keeperCmd = Resolve-KeeperProgram
# The build's real lease CLI, for A14 alone: the program AGENTSPACE_CMD names, or its default, as the lease-cli lane names its program
# under test (docs/conformance.md, "Naming the program under test"). It is resolved here too, before the first case strips AGENTSPACE_*.
$cliProgram = Get-ConformanceProgram -Variable 'AGENTSPACE_CMD'
if (-not [string]::IsNullOrWhiteSpace($cliProgram)) { $cliProgram = [IO.Path]::GetFullPath($cliProgram) }
if (-not $keeperCmd -or -not (Test-Path -LiteralPath $keeperCmd -PathType Leaf)) {
  Write-ConformanceResult -Name 'keeper.md#command-line: The program that AGENTSPACE_KEEPER_CMD names exists' -Status FAIL -Reason $(if ($keeperCmd) { 'The variable names a path that is not a file.' } else { 'Neither the variable nor its default names a program.' })
  Exit-ConformanceRun
}

# The run's folder is made inside this try, with everything after it down to the closing finally, so that the
# finally removes it whatever throws (D144 C10, #0391). The lines between are not indented, to keep the diff small.
try {
Initialize-KeeperRun

$script:caseId = ''
$script:spec = 'keeper.md#the-idle-backstop'
$script:caseHome = $null
$script:stand = $null
$timeRx = '\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ'

# -Case is a wildcard on a case's ID, and it also selects the lettered parts of a case: -Case A8 selects A8a to A8c, and -Case A1 selects A1
# alone, never A10 to A13.
function Test-Selected([string]$Id) { $Id -like $Case -or $Id -like "$Case[a-z]" }

# A message without the real profile's path or this run's folder: an error's text is masked like output.
function Format-Masked([string]$Message) {
  $t = $Message.Replace($script:temp, '<run>')
  ConvertTo-ConformanceMasked $t
}

# One result, named for the spec section and the case it enforces: keeper.md#the-idle-backstop (A<n>): <text> (plant <id>-<name>), or
# (plants <id>-<name>, <id>-<name>), or (no plant: <why>) for a check that no plant of the table can fail.
function Add-IdleCheck([bool]$Ok, [string]$CheckText, [string[]]$Plants = @(), [string]$NoPlant = '', [string]$Why = '') {
  $tag = if ($Plants.Count -eq 1) { "(plant $($Plants[0]))" } elseif ($Plants.Count -gt 1) { "(plants $($Plants -join ', '))" } else { "(no plant: $NoPlant)" }
  $name = "$($script:spec) ($($script:caseId)): $CheckText $tag"
  if ($Ok) { Write-ConformanceResult -Name $name -Status PASS; return }
  if (-not $Why) { $Why = 'The check did not hold.' }
  Write-ConformanceResult -Name $name -Status FAIL -Reason (Format-Masked $Why)
}

# ---- Times ----

function Format-IdleTime([DateTime]$T) { $T.ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", $ci) }
function Format-IdleStamp([DateTime]$T) { $T.ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'", $ci) }
# The current second, whole.
function Get-WholeNow { $n = [DateTime]::UtcNow; [DateTime]::new($n.Ticks - ($n.Ticks % 10000000), [DateTimeKind]::Utc) }
# A UTC time in whole seconds from the Unix epoch, as `stat -c %Y` prints a file's time.
function Get-EpochSeconds([DateTime]$T) { [DateTimeOffset]::new($T.ToUniversalTime()).ToUnixTimeSeconds() }

# ---- The stand-ins ----

# Copies the three stand-ins into the case's home, names them through the three seams, and writes the answer the cases share: a status -All
# report with host p running. Each seam MUST name a file that exists.
$script:standinFiles = @('idle-operator-stub.cmd', 'idle-lease-stub.cmd', 'idle-ssh-stub.cmd')
function New-IdleStandIns {
  $dir = Join-Path $script:caseHome.UserProfile 'idle-standins'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $runHome -Path $dir) | Out-Null
  foreach ($n in $script:standinFiles) {
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot $n) -Destination (Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $dir $n))
  }
  $s = [pscustomobject]@{ Dir = $dir; Operator = (Join-Path $dir 'idle-operator-stub.cmd'); Lease = (Join-Path $dir 'idle-lease-stub.cmd'); Ssh = (Join-Path $dir 'idle-ssh-stub.cmd') }
  foreach ($f in $s.Operator, $s.Lease, $s.Ssh) { if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { throw 'A stand-in was not copied into the home.' } }
  Set-CaseEnvironment @{ AGENTSPACE_IDLE_OPERATOR_CMD = $s.Operator; AGENTSPACE_IDLE_LEASE_CMD = $s.Lease; AGENTSPACE_IDLE_SSH_CMD = $s.Ssh }
  $script:stand = $s
  Set-StandFile 'status-all.txt' (Get-HostReport 'p')
}

function Set-StandFile([string]$Name, [string]$Content) {
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:stand.Dir $Name)), $Content, [Text.UTF8Encoding]::new($false))
}

# What status -All prints to stderr for one host (operator.md, status -All): the Host line, the five lines and the Leases line. A host off
# linux/arm64 is named <project>.<os>-<arch> and has a Platform line after its Host line.
function Get-HostReport([string]$Project, [string]$State = 'running', [string]$Platform = '') {
  $name = if ($Platform) { "$Project.$($Platform -replace '/', '-')" } else { $Project }
  $lines = @("Host      $name (agentspace-host-$Project), ready")
  if ($Platform) { $lines += "Platform  $Platform" }
  $lines += @('Instance  standin', "State     $State", 'Type      standin', 'Disk      standin', 'SSM       -', 'Leases    1 live')
  ($lines -join "`n") + "`n"
}

# What the ssh stand-in prints for host <name>: a transcript time line when -Time is given, a proof file's line when -Alive is given, then
# read-ok. The time line carries milliseconds, as a transcript's does. A Windows host's lines end in CR LF, as its read writes them.
function Set-HostRead([string]$HostName, $Time = $null, $Alive = $null) {
  $answer = ''
  if ($null -ne $Time) { $answer += '"timestamp":"' + (Format-IdleStamp $Time) + '"' + "`n" }
  if ($null -ne $Alive) { $answer += "alive $(Get-EpochSeconds $Alive)`n" }
  $answer += "read-ok`n"
  if ($HostName.EndsWith('.windows-amd64', [StringComparison]::Ordinal)) { $answer = $answer.Replace("`n", "`r`n") }
  Set-StandFile "ssh-agentspace-host.$HostName.out" $answer
}

function Set-ReleaseExit([string]$Letter, [int]$Code) { Set-StandFile "release-$(Get-TestId $Letter).exit" "$Code`n" }

# ---- Fixtures ----

# A lease record: ready (live until 8 hours after now), pending or released. -CreatedAt and -TouchedAt are its recorded proof (docs/state.md,
# What a recorded touch adds), touched_at right after created_at; -CreatedAt defaults to keeper-common.ps1's fixed 2026-11-17, long stale,
# read as $script:created. A parameter or local of this file MUST NOT share a name with a script variable of this file or of the files it
# dot-sources, case aside: PowerShell's names are case-blind, so a parameter -Created hid keeper-common.ps1's $created.
# -Resident adds exactly `"resident": true` after `size`, and a resident lease is size xs with a 24-hour ttl.
function New-IdleRecord([string]$Letter, [string]$Project = 'p', [string]$Platform = 'linux/arm64', [ValidateSet('ready', 'pending', 'released')][string]$State = 'ready', $CreatedAt = $null, $TouchedAt = $null, [switch]$Resident) {
  $r = [ordered]@{
    id = Get-TestId $Letter; project = $Project; state = $State; platform = $Platform; profile = 'agent-linux'
    size = $(if ($Resident) { 'xs' } else { 'm' })
  }
  if ($Resident) { $r['resident'] = $true }
  $r['ttl_seconds'] = $(if ($Resident) { 86400 } else { 28800 })
  $r['created_at'] = $(if ($null -ne $CreatedAt) { Format-IdleTime $CreatedAt } else { $script:created })
  if ($null -ne $TouchedAt) { $r['touched_at'] = Format-IdleTime $TouchedAt }
  if ($State -ne 'pending') { $r['expires_at'] = Format-IdleTime ([DateTime]::UtcNow.AddHours(8)) }
  if ($State -eq 'released') { $r['released_at'] = '2026-11-17T09:00:00Z' }
  if ($State -eq 'ready') { $r['ssh'] = [ordered]@{ host_alias = "agentspace-$Project-0000000$Letter"; user = 'ubuntu' } }
  $r
}

# The lines, of those given, that hold a lease ID, an alias or a path, by shape: none is the rule.
function Get-IdentityLines([string[]]$Lines) {
  @($Lines | Where-Object {
      $l = $_
      ($l -cmatch '[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}') -or ($l -cmatch 'agentspace-[a-z0-9-]*-[0-9a-f]{8}\b') -or ($l -cmatch 'agentspace-host\.') -or
      ($l -cmatch '[A-Za-z]:\\') -or ($l -cmatch '\\\\') -or ($l.Contains($script:temp))
    })
}

# What a case that waits for a line reads, taken at once when the line is seen, before the keeper is stopped: the stand-ins never change
# leases.json, so a later check of the same keeper would release the same leases again, and a case reads only the first.
function Get-ActSnapshot { [pscustomobject]@{ Entries = @(Get-IdleEntries); Lines = @(Read-IdleLog); Calls = @(Read-IdleCalls) } }
# Waits up to 40 seconds until idle.log holds at least $Count lines; true when it does.
function Wait-ForLines([int]$Count, $Process) { Wait-Until { @(Read-IdleLog).Count -ge $Count } 40 $Process }

# ---- The keeper ----

# Starts a keeper with -Watch, 1 second between passes and a check due every 2 seconds.
function Start-IdleKeeper([int]$Passes, [string]$Tag = 'watch') {
  Start-Watch @('-IntervalSeconds', '1', '-MaxPasses', "$Passes", '-IdleIntervalSeconds', '2') $stub -Tag $Tag
}

# Waits up to 60 seconds for what shows two whole checks: the third status -All, since a check starts only after the one before it ended
# (D171 G5). True when it comes.
function Wait-TwoChecks($Process) { Wait-Until { @(Read-IdleCalls | Where-Object { (Format-Call $_) -ceq 'op status -All' }).Count -ge 3 } 60 $Process }

# Makes each pass log one line and hold nothing: swimcoach's host in a registry of the case's home, and a keeper whose -SshExe names no file,
# so each pass with a ready lease there logs one `failed` line for its holder and starts nothing (keeper.md, Before the start). With both
# backoffs at 1 second a pass comes every second.
function Start-CountingKeeper([int]$Passes) {
  $dir = Join-Path $script:caseHome.UserProfile '.agentspace'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $runHome -Path $dir) | Out-Null
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $dir 'hosts.json')), $script:boxRegistryJson + "`n", [Text.UTF8Encoding]::new($false))
  $missing = Join-Path $script:caseHome.UserProfile 'no-ssh.cmd'
  Start-Watch @('-IntervalSeconds', '1', '-MaxPasses', "$Passes", '-IdleIntervalSeconds', '2', '-BackoffBaseSeconds', '1', '-BackoffMaxSeconds', '1') $missing
}
# The passes a counting keeper has logged: one `failed` line that names a lease each.
function Get-PassCount { @((Read-LogLines) | Where-Object { $_ -cmatch '\A\S+ failed lease=[0-9a-f]{8}-' }).Count }

# A stand-in's hang at the call that -Name names, until Set-Go (the stand-ins' own headers).
function Set-Hang([string]$Name) { Set-StandFile "$Name.hang" "hang`n" }
function Set-Go { Set-StandFile 'go.txt' "go`n" }
# Whether the stand-in that hangs, or a program it started, still runs: each holds held.txt open, so an open that shares nothing is refused.
function Test-StandHeld {
  $heldFile = Join-Path $script:stand.Dir 'held.txt'
  if (-not (Test-Path -LiteralPath $heldFile)) { return $false }
  try { $fs = [IO.File]::Open($heldFile, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::None); $fs.Dispose(); $false } catch [IO.FileNotFoundException] { $false } catch { $true }
}

# Starts a keeper that ends by -MaxPasses while a stand-in of its check hangs, and waits for that hang. A keeper's end cuts its check short
# (D172 K8), so on a loaded laptop one can end, rightly, before its check has reached the call that hangs: then nothing is judged, and the
# fixture is made again in a fresh home for a keeper with more passes. Both counts end a keeper inside every bound of keeper.md, which starts
# at the call. A keeper that never reaches the call in either fails the case. -Fixture writes the home; -Start is given the count of passes
# and starts the keeper.
function Start-HeldKeeper([scriptblock]$Fixture, [scriptblock]$Start) {
  foreach ($passCount in 15, 35) {
    if ($passCount -ne 15) {
      Stop-RunProcesses
      $script:caseHome = New-CaseHome
      New-IdleStandIns | Out-Null
    }
    & $Fixture | Out-Null
    $keeper = & $Start $passCount
    $reached = Wait-Until { Test-StandHeld } 60 $keeper
    if ($reached -or -not $keeper.HasExited -or $keeper.ExitCode -ne 0) { break }
  }
  [pscustomobject]@{ Process = $keeper; Held = $reached; Passes = $passCount }
}

# What the calls of one program recorded of AGENTSPACE_NO_START: 1, unset or other, one for each call, in order.
function Read-NoStart([string]$Prog) {
  $noStartFile = Join-Path $script:stand.Dir 'no-start.txt'
  if (-not (Test-Path -LiteralPath $noStartFile)) { return }
  try {
    $fs = [IO.File]::Open($noStartFile, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    try { $content = [IO.StreamReader]::new($fs, [Text.UTF8Encoding]::new($false)).ReadToEnd() } finally { $fs.Dispose() }
  } catch { return }
  foreach ($l in ($content -split "`r?`n")) { if ($l -cmatch "\A$Prog (1|unset|other)\z") { $Matches[1] } }
}
# Whether a program's every recorded call saw -Want, with at least one call.
function Test-NoStart([string[]]$Seen, [string]$Want) { $Seen.Count -ge 1 -and @($Seen | Where-Object { $_ -cne $Want }).Count -eq 0 }

# Seconds from one local time of day to another, across midnight.
function Get-SecondsBetween([double]$From, [double]$To) { (($To - $From) % 86400 + 86400) % 86400 }

# The keeper's exit, 0 when it ended by -MaxPasses.
function Add-IdleExit($Code) {
  Add-IdleCheck ($Code -eq 0) 'The keeper ends after its passes with exit 0' -NoPlant 'no plant of the table changes an exit code' -Why "The exit code was $Code (-999 means it did not end in time)."
}

# No aws, ssh or scp tripwire was started (keeper-common.ps1): the check starts its own three stand-ins and nothing real.
function Add-IdleTripwires {
  $a = Get-KeeperTripwireStarts 'aws'; $s = Get-KeeperTripwireStarts 'ssh'; $scp = Get-KeeperTripwireStarts 'scp'
  Add-IdleCheck ($a -eq 0 -and $s -eq 0 -and $scp -eq 0) 'No aws, ssh or scp stand-in was started' -NoPlant 'the three seams name stand-ins, and no plant changes that' -Why "Starts: aws $a, ssh $s, scp $scp."
}

# One case: a fresh state folder and home with the harness's child environment, the stand-ins, the leases file with no lease, the body,
# and a cleanup of every process the case started.
function Invoke-IdleCase([string]$Id, [scriptblock]$Body) {
  $script:caseId = $Id
  $script:caseHome = New-CaseHome
  try {
    New-IdleStandIns
    Write-Leases @()
    & $Body
  } catch {
    Add-IdleCheck $false 'No unexpected error' -NoPlant 'an error of the check is no outcome of a plant' -Why "An error stopped the case: $($_.Exception.Message)"
  } finally { Stop-RunProcesses }
}

# ---- Reading what a case left ----

# <state>\idle.log, read sharing read, write and delete, as its lines (written to the pipeline, so a caller wraps the call in @());
# none when the file does not exist.
function Read-IdleLog {
  $p = Join-Path $script:caseHome.StateDir 'idle.log'
  if (-not (Test-Path -LiteralPath $p)) { return }
  try {
    $fs = [IO.File]::Open($p, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    try { $content = [IO.StreamReader]::new($fs, [Text.UTF8Encoding]::new($false)).ReadToEnd() } finally { $fs.Dispose() }
  } catch { return }
  $content -split "`r?`n" | Where-Object { $_ -ne '' }
}

# A line of idle.log by keeper.md's two pinned forms (Its log): Kind acted or failed, with its fields; other for any other.
function ConvertFrom-IdleLine([string]$Line) {
  if ($Line -cmatch ('\A(' + $timeRx + ') alive acted project=(\S+) platform=(\S+)(?: host=(?<name>\S+))? last=(' + $timeRx + ') released=(\d+) of=(\d+)\z')) {
    return [pscustomobject]@{ Kind = 'acted'; Time = $Matches[1]; Project = $Matches[2]; Platform = $Matches[3]; HostName = [string]$Matches['name']; Last = $Matches[4]; Released = [int]$Matches[5]; Of = [int]$Matches[6]; Line = $Line }
  }
  if ($Line -cmatch ('\A(' + $timeRx + ') idle failed step=(leases|status|host|release|check)(?: host=(\S+))? reason=(\S.*)\z')) {
    return [pscustomobject]@{ Kind = 'failed'; Time = $Matches[1]; Step = $Matches[2]; HostName = [string]$Matches[3]; Reason = $Matches[4]; Line = $Line }
  }
  [pscustomobject]@{ Kind = 'other'; Line = $Line }
}

function Get-IdleEntries { @(Read-IdleLog | ForEach-Object { ConvertFrom-IdleLine $_ }) }

# The last lines of idle.log, for a reason: times, counts, host names and the reasons only, masked like any output.
function Get-IdleLogReason {
  $l = @(Read-IdleLog)
  if ($l.Count -eq 0) { return 'idle.log holds no line.' }
  'idle.log ends: ' + (($l | Select-Object -Last 4) -join ' | ')
}

# A line's text after its time: what a check compares.
function Get-LineText($Entry) { if ($Entry.Line -cmatch '\A\S+ (.*)\z') { $Matches[1] } else { '' } }

# The arguments in a call's raw text, by the rules of the C runtime that a program started by cmd.exe is given them by: spaces end an
# argument outside quotes; a quote opens or closes; a doubled quote inside quotes is one quote; 2n backslashes before a quote are n and the
# quote is a delimiter, 2n+1 are n and a quote that is text. The keeper's quoting for a batch (keeper.md, Its programs) decodes by them.
function Split-CmdLine([string]$Raw) {
  $out = [System.Collections.Generic.List[string]]::new()
  $sb = [Text.StringBuilder]::new()
  $inQ = $false; $has = $false; $i = 0; $n = $Raw.Length
  while ($i -lt $n) {
    $ch = $Raw[$i]
    if ($ch -eq '\') {
      $j = $i
      while ($j -lt $n -and $Raw[$j] -eq '\') { $j++ }
      $k = $j - $i
      $has = $true
      if ($j -lt $n -and $Raw[$j] -eq '"') {
        [void]$sb.Append(('\' * [int][Math]::Floor($k / 2)))
        if ($k % 2 -eq 1) { [void]$sb.Append('"'); $j++ }
      } else { [void]$sb.Append(('\' * $k)) }
      $i = $j
      continue
    }
    if ($ch -eq '"') {
      if ($inQ -and ($i + 1) -lt $n -and $Raw[$i + 1] -eq '"') { [void]$sb.Append('"'); $has = $true; $i += 2; continue }
      $inQ = -not $inQ; $has = $true; $i++
      continue
    }
    if (($ch -eq ' ' -or $ch -eq "`t") -and -not $inQ) {
      if ($has) { $out.Add($sb.ToString()); [void]$sb.Clear(); $has = $false }
      $i++
      continue
    }
    [void]$sb.Append($ch); $has = $true; $i++
  }
  if ($has) { $out.Add($sb.ToString()) }
  $out.ToArray()
}

# The calls a stand-in recorded: from order.txt (the three, in order) or from one stand-in's own file. Each has Prog (op, cli or ssh; for
# an own file, the file's), At (the local time of day in seconds) and Args (the decoded arguments). A line that is not a record of a call
# is Prog '?': a check then fails on it, never skips it.
function Read-IdleCalls([string]$File = 'order.txt', [string]$Prog = '') {
  $p = Join-Path $script:stand.Dir $File
  if (-not (Test-Path -LiteralPath $p)) { return }
  try {
    $fs = [IO.File]::Open($p, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    try { $content = [IO.StreamReader]::new($fs, [Text.UTF8Encoding]::new($false)).ReadToEnd() } finally { $fs.Dispose() }
  } catch { return }
  foreach ($l in ($content -split "`r?`n" | Where-Object { $_ -ne '' })) {
    if ($l -cmatch '\A(?:(op|cli|ssh)\s+)?\s*(\d{1,2}):(\d\d):(\d\d)[.,](\d\d)\s(.*)\z') {
      $who = if ($Matches[1]) { $Matches[1] } else { $Prog }
      [pscustomobject]@{ Prog = $who; At = ([int]$Matches[2] * 3600 + [int]$Matches[3] * 60 + [int]$Matches[4] + [int]$Matches[5] / 100.0); Args = @(Split-CmdLine $Matches[6]) }
    } else { [pscustomobject]@{ Prog = '?'; At = 0.0; Args = @() } }
  }
}

# A call as one text, for a check of the program and every argument in order: "op status -Host p -Quiet".
function Format-Call($Call) { "$($Call.Prog) " + ($Call.Args -join ' ') }
function Get-CallTexts($Calls) { @($Calls | ForEach-Object { Format-Call $_ }) }
# The calls as one text, joined by |, for a check of several calls in order.
function Get-CallJoin($Calls) { (Get-CallTexts $Calls) -join '|' }
function Get-Releases($Calls) { @($Calls | Where-Object { $_.Prog -ceq 'cli' }) }
function Get-Downs($Calls) { @($Calls | Where-Object { $_.Prog -ceq 'op' -and $_.Args.Count -ge 1 -and $_.Args[0] -ceq 'down' }) }

# No program was started: the shared record holds no call.
function Get-CallCount([string]$File = 'order.txt', [string]$Prog = '') { @(Read-IdleCalls $File $Prog).Count }
function Test-NoCalls { (Get-CallCount) -eq 0 }

# What the remote command of the ssh read is (keeper.md, A running host's read), exactly: a window of 120 minutes,
# Claude Code's transcripts, Codex's rollout files and Codex's thread history (D197 L1, L2; #0524).
$remoteText = @'
{ find -H ~/.claude/projects -name '*.jsonl' -mmin -120 -print0 2>/dev/null | xargs -0 -r grep -a -h -o '"timestamp":"[^"]*Z"'; find -H ~/.codex/sessions ~/.codex/archived_sessions -type f -name '*.jsonl' -mmin -120 -print0 2>/dev/null | xargs -0 -r grep -a -h -o -E '"timestamp":"[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])T([01][0-9]|2[0-3])(:[0-5][0-9]){2}(\.[0-9]{1,9})?Z"'; } | sort | tail -1; { stat -c "alive $(printf '\045')Y" /var/lib/agentspace/alive; find -H ~/.codex -maxdepth 1 -type f -name 'thread_history*.sqlite-wal' -size +0c -exec stat -c "alive $(printf '\045')Y" {} +; } 2>/dev/null | sort -n -k 2 | tail -1; echo read-ok
'@.TrimEnd()

# What the remote command of a windows/amd64 host's read is (keeper.md, A running host's read; D206 W3): this start, then the script below
# as -EncodedCommand takes it, the base64 of its UTF-16LE bytes. The script is pinned here as $remoteText pins the Linux remote. It exits 3,
# with nothing on stdout, when a transcript in its window, or its folder, cannot be read. The keeper gives every platform's ssh the same four
# -o pairs; AGENTSPACE_NO_PROOF does not arrive on a Windows host, and nothing needs it there, since the script writes and stamps nothing.
$windowsPrefix = 'C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -OutputFormat Text -EncodedCommand '
$windowsScript = (@'
$ProgressPreference = 'SilentlyContinue'
$PSStyle.OutputRendering = 'PlainText'
$ErrorActionPreference = 'Stop'
function Test-There($p) { try { $null = [IO.File]::GetAttributes($p); $true } catch [IO.FileNotFoundException], [IO.DirectoryNotFoundException] { $false } }
if (-not [IO.Directory]::Exists($env:USERPROFILE)) { throw 'No profile folder.' }
$d = [IO.Path]::Combine($env:USERPROFILE, '.claude', 'projects')
$t = ''
try {
  if (Test-There $d) {
    if (-not [IO.Directory]::Exists($d)) { throw 'Not a folder.' }
    $after = [DateTime]::UtcNow.AddMinutes(-120)
    foreach ($f in Get-ChildItem -LiteralPath $d -Recurse -File -Force -Filter '*.jsonl') {
      try {
        if ([IO.File]::GetLastWriteTimeUtc($f.FullName) -lt $after) { continue }
        $s = [IO.FileStream]::new($f.FullName, 'Open', 'Read', 'ReadWrite, Delete')
      } catch [IO.FileNotFoundException], [IO.DirectoryNotFoundException] { continue }
      try {
        $r = [IO.StreamReader]::new($s)
        while ($null -ne ($x = $r.ReadLine())) {
          foreach ($m in [regex]::Matches($x, '"timestamp":"[^"]*Z"')) { if ([string]::CompareOrdinal($m.Value, $t) -gt 0) { $t = $m.Value } }
        }
      } finally { $s.Dispose() }
    }
  }
} catch { exit 3 }
if ($t) { [Console]::Out.WriteLine($t) }
$a = 'C:\ProgramData\agentspace\alive'
if (Test-There $a) { [Console]::Out.WriteLine('alive ' + [DateTimeOffset]::new([IO.File]::GetLastWriteTimeUtc($a)).ToUnixTimeSeconds()) }
[Console]::Out.WriteLine('read-ok')
'@) -replace "`r`n", "`n"

# The script that a Windows remote carries, or $null when the argument is not of that form. Its line ends are made LF, and the spaces that
# the encoder adds at its end to make whole groups of base64 are trimmed, with any line end there.
function ConvertFrom-EncodedRemote([string]$Remote) {
  if (-not $Remote.StartsWith($windowsPrefix, [StringComparison]::Ordinal)) { return $null }
  $b64 = $Remote.Substring($windowsPrefix.Length)
  if ($b64 -cnotmatch '\A[A-Za-z0-9+/]+={0,2}\z') { return $null }
  try { $bytes = [Convert]::FromBase64String($b64) } catch { return $null }
  [Text.Encoding]::Unicode.GetString($bytes).Replace("`r`n", "`n").TrimEnd([char[]]" `n")
}

# Whether every recorded ssh call, at least one, has exactly the read's ten arguments for the host alias -Alias: the four -o pairs, the
# alias, and the remote command, a Linux host's text or, with -Windows, a Windows host's script.
function Test-SshRead($SshCalls, [string]$Alias, [switch]$Windows) {
  $nine = @('-o', 'BatchMode=yes', '-o', 'ClearAllForwardings=yes', '-o', 'ConnectTimeout=30', '-o', 'SetEnv=AGENTSPACE_NO_PROOF=1', $Alias)
  $recorded = @($SshCalls)
  if ($recorded.Count -lt 1) { return $false }
  foreach ($call in $recorded) {
    if ($call.Args.Count -ne 10) { return $false }
    for ($i = 0; $i -lt 9; $i++) { if ($call.Args[$i] -cne $nine[$i]) { return $false } }
    $right = if ($Windows) { [string]::Equals((ConvertFrom-EncodedRemote $call.Args[9]), $windowsScript, [StringComparison]::Ordinal) } else { $call.Args[9] -ceq $remoteText }
    if (-not $right) { return $false }
  }
  $true
}

# The usage lines of keeper.md, Usage errors.
$usageLines = @('Usage: agentspace-keeper [-SshExe <full path>] [-Now <YYYY-MM-DDTHH:MM:SSZ>]',
  '       agentspace-keeper -Watch [-SshExe <full path>] [-IntervalSeconds <n>] [-MaxPasses <n>] [-BackoffBaseSeconds <n>] [-BackoffMaxSeconds <n>] [-ReleaseGraceSeconds <n>]')

# The calls, each as one text, but ssh's as `ssh` alone: its arguments are Test-SshRead's and A13's to check.
function Get-CallShapes($Calls) { @($Calls | ForEach-Object { if ($_.Prog -ceq 'ssh') { 'ssh' } else { Format-Call $_ } }) }

# The calls of checks that read one host and keep it: status -All, the host's status -Host, ssh, repeated, and nothing else. At least two
# whole checks; the last group MAY be part of a third, which was under way when the calls were read. -HostCall is the status -Host call, by
# default that of a linux/arm64 host p.
function Test-ReadTriples($Calls, [string]$HostCall = 'op status -Host p -Quiet') {
  $triple = @('op status -All', $HostCall, 'ssh')
  $texts = @(Get-CallShapes $Calls)
  $ok = $texts.Count -ge 6
  for ($i = 0; $ok -and $i -lt $texts.Count; $i++) { if ($texts[$i] -cne $triple[$i % 3]) { $ok = $false } }
  $ok
}

# ---- A14's real lease CLI ----

# <state>\leases.json, parsed, as the case's records stand.
function Read-IdleLeases {
  $path = Join-Path $script:caseHome.StateDir 'leases.json'
  [IO.File]::ReadAllText($path, [Text.UTF8Encoding]::new($false)) | ConvertFrom-Json -AsHashtable -DateKind String
}

# The record of the lease whose ID is the test ID of $Letter, or $null.
function Get-IdleLease($Doc, [string]$Letter) {
  if (-not $Doc) { return $null }
  $id = Get-TestId $Letter
  foreach ($r in @($Doc['leases'])) { if ($r['id'] -ceq $id) { return $r } }
  $null
}

# A canonical text of a parsed JSON value, its keys sorted, so two records compare by content and never by member order or by the
# writer's form: the lease CLI rewrites the whole file in its own.
function ConvertTo-IdleCanonical($Value) {
  if ($null -eq $Value) { return 'null' }
  if ($Value -is [System.Collections.IDictionary]) {
    $keys = @($Value.Keys | ForEach-Object { [string]$_ })
    [array]::Sort($keys, [StringComparer]::Ordinal)
    $parts = foreach ($k in $keys) { (ConvertTo-Json -InputObject $k -Compress) + ':' + (ConvertTo-IdleCanonical $Value[$k]) }
    return '{' + ($parts -join ',') + '}'
  }
  if ($Value -is [System.Collections.IEnumerable] -and $Value -isnot [string]) {
    $items = foreach ($i in $Value) { ConvertTo-IdleCanonical $i }
    return '[' + (@($items) -join ',') + ']'
  }
  ConvertTo-Json -InputObject $Value -Compress
}

# A quiet ssh stand-in for A14's touch alone (E1.08-T01-S02, #0469; D171 G4, D172 K7): from v1.08 a touch of a ready Linux lease makes one ssh
# connection to its host, and keeper-common.ps1 names an ssh tripwire for every case, which Add-IdleTripwires counts. It is a .cmd in the case's
# stand-in folder that appends one line to a14-ssh-quiet-calls.txt beside itself before it exits 0: two characters, y or n for whether
# AGENTSPACE_NESTED was defined and whether AGENTSPACE_NO_PROOF was (never a value), a space, and the raw %* of the call. Returns its path.
function New-IdleQuietSsh {
  $path = Join-Path $script:stand.Dir 'a14-ssh-quiet.cmd'
  $lines = @('@echo off', 'setlocal DisableDelayedExpansion', 'set "AsN=n"', 'set "AsP=n"', 'if defined AGENTSPACE_NESTED set "AsN=y"', 'if defined AGENTSPACE_NO_PROOF set "AsP=y"',
    ">>`"%~dp0a14-ssh-quiet-calls.txt`" echo(%AsN%%AsP% %*", 'exit /b 0')
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $runHome -Path $path), [Text.Encoding]::ASCII.GetBytes((($lines -join "`r`n") + "`r`n")))
  return $path
}

# The number of calls A14's quiet ssh stand-in recorded: 0 when it never ran.
function Get-IdleQuietSshStarts {
  $p = Join-Path $script:stand.Dir 'a14-ssh-quiet-calls.txt'
  if (-not (Test-Path -LiteralPath $p -PathType Leaf)) { return 0 }
  return @(Read-ConformanceLines $p | Where-Object { $_ -ne '' }).Count
}

# Runs the build's real lease CLI, `lease touch <id>`, in the case's home: the process's environment is the case's (New-CaseHome), so
# its records are the case's <state>\leases.json. Its output goes to files in <state>, never to this run's output. Returns its exit code,
# or -999 when it did not end within 60 seconds. $SshStandIn, when given, is AGENTSPACE_SSH_CMD for this one process start alone: it is set
# on this process just before Start-Process and put back as it was right after, so the keeper's own runs keep keeper-common.ps1's ssh tripwire.
# $AwsStandIn is the same for AGENTSPACE_AWS_CMD, which the touch's sign-in check starts (D188): without it the touch would start
# keeper-common.ps1's aws tripwire, which fails with no sign-in text, and the case would count that start.
function Invoke-RealTouch([string]$Id, [string]$SshStandIn = '', [string]$AwsStandIn = '') {
  $out = Join-Path $script:caseHome.StateDir 'touch.out'
  $err = Join-Path $script:caseHome.StateDir 'touch.err'
  $savedSsh = [Environment]::GetEnvironmentVariable('AGENTSPACE_SSH_CMD')
  $savedAws = [Environment]::GetEnvironmentVariable('AGENTSPACE_AWS_CMD')
  try {
    if ($SshStandIn) { Set-ProcessVariable 'AGENTSPACE_SSH_CMD' $SshStandIn }
    if ($AwsStandIn) { Set-ProcessVariable 'AGENTSPACE_AWS_CMD' $AwsStandIn }
    $proc = Start-Process -FilePath $cliProgram -ArgumentList (ConvertTo-ArgString @('lease', 'touch', $Id)) -PassThru -WindowStyle Hidden -RedirectStandardOutput (Assert-ConformancePath -ConformanceHome $runHome -Path $out) -RedirectStandardError (Assert-ConformancePath -ConformanceHome $runHome -Path $err)
    $null = $proc.Handle
  } finally {
    if ($SshStandIn) { Set-ProcessVariable 'AGENTSPACE_SSH_CMD' $savedSsh }
    if ($AwsStandIn) { Set-ProcessVariable 'AGENTSPACE_AWS_CMD' $savedAws }
  }
  Register-OwnRoot $proc
  if (-not $proc.WaitForExit(60000)) { Stop-OwnTree -Roots $proc; return -999 }
  $proc.ExitCode
}

# A1 to A3: host p running, a ready and a released lease recorded 2026-11-17 and a pending one recorded an hour before them, and the host's
# read as each case scripts it. The pending lease, stale by its own record, is released before status -All, with a line of its own (#0680).
$pendingProof = [DateTime]::new(2026, 11, 17, 7, 0, 0, [DateTimeKind]::Utc)
$pendingLine = 'alive acted project=p platform=linux/arm64 last=2026-11-17T07:00:00Z released=1 of=1'
function Write-StaleThree {
  Write-Leases @((New-IdleRecord 'a'), (New-IdleRecord 'b' -State 'released'), (New-IdleRecord 'c' -State 'pending' -CreatedAt $pendingProof))
}
# Whether the calls are those of checks that release the pending lease c, then read host p and keep it: c's release, status -All, the
# host's status -Host and ssh, repeated, at least two whole checks; the last group MAY be part of a third.
function Test-PendingThenReads($Calls) {
  $four = @("cli lease release $(Get-TestId 'c') --silent-hour", 'op status -All', 'op status -Host p -Quiet', 'ssh')
  $texts = @(Get-CallShapes $Calls)
  $ok = $texts.Count -ge 8
  for ($i = 0; $ok -and $i -lt $texts.Count; $i++) { if ($texts[$i] -cne $four[$i % 4]) { $ok = $false } }
  $ok
}
# Whether idle.log holds at least two lines and every one is the pending lease's.
function Test-PendingLinesAlone($Snapshot) { $Snapshot.Entries.Count -ge 2 -and @($Snapshot.Entries | Where-Object { (Get-LineText $_) -cne $pendingLine }).Count -eq 0 }

  # A1 (T1). Every proof older than the hour: a transcript time 2 hours ago, a proof file 90 minutes old, the records of 2026-11-17.
  if (Test-Selected 'A1') { Invoke-IdleCase 'A1' {
    $base = Get-WholeNow
    Write-StaleThree
    Set-HostRead 'p' -Time $base.AddHours(-2) -Alive $base.AddMinutes(-90)
    $p = Start-IdleKeeper 60
    $null = Wait-ForLines 2 $p
    $snap = Get-ActSnapshot
    $noStart = @(Read-NoStart 'cli')
    Stop-Watch $p
    $texts = @($snap.Entries | Select-Object -First 2 | ForEach-Object { Get-LineText $_ })
    $readyLine = "alive acted project=p platform=linux/arm64 last=$(Format-IdleTime $base.AddMinutes(-90)) released=1 of=1"
    Add-IdleCheck (($texts -join '|') -ceq "$pendingLine|$readyLine") 'The first lines are the pending lease''s alive acted line, then the ready lease''s with last=<the proof file''s time> released=1 of=1' -Plants 'ka1-stale-kept', 'ka3-alive-ignored' -Why (Get-IdleLogReason)
    $calls = @($snap.Calls)
    $wantCalls = @("cli lease release $(Get-TestId 'c') --silent-hour", 'op status -All', 'op status -Host p -Quiet', 'ssh', "cli lease release $(Get-TestId 'a') --silent-hour")
    $got = @(Get-CallShapes @($calls | Select-Object -First 5))
    Add-IdleCheck (($got -join '|') -ceq ($wantCalls -join '|')) 'The check releases the pending lease, then runs status -All, status -Host p -Quiet and ssh, then releases the ready lease' -Plants 'ka1-stale-kept' -Why "Calls: $($calls.Count)."
    $readyReleased = @(Get-Releases $calls | Where-Object { (Format-Call $_) -ceq "cli lease release $(Get-TestId 'a') --silent-hour" }).Count
    Add-IdleCheck ($readyReleased -ge 1 -and (Test-NoStart $noStart 'unset')) 'lease release is not given AGENTSPACE_NO_START, for the ready lease or the pending one' -Plants 'ka1-stale-kept', 'ka19-no-start-everywhere' -Why "Releases recorded: $($noStart.Count); with it unset: $(@($noStart | Where-Object { $_ -ceq 'unset' }).Count); of the ready lease: $readyReleased."
    Add-IdleCheck ((Get-Downs $calls).Count -eq 0) 'No host is stopped: the check only releases' -NoPlant 'no plant of the table adds a down' -Why "down calls: $((Get-Downs $calls).Count)."
    $readySaid = @($snap.Entries | Where-Object { (Get-LineText $_) -ceq $readyLine }).Count
    Add-IdleCheck ($readySaid -ge 1 -and @(Get-IdentityLines $snap.Lines).Count -eq 0) 'No line holds a lease ID, an alias or a path' -Plants 'ka1-stale-kept' -Why "Lines: $($snap.Lines.Count); lines holding an ID, an alias or a path: $(@(Get-IdentityLines $snap.Lines).Count)."
    Add-IdleTripwires
  } }

  # A2 (T2). As A1, but a transcript time 10 minutes ago, of any origin: the host is kept. The pending lease goes all the same.
  if (Test-Selected 'A2') { Invoke-IdleCase 'A2' {
    $base = Get-WholeNow
    Write-StaleThree
    Set-HostRead 'p' -Time $base.AddMinutes(-10)
    $p = Start-IdleKeeper 90
    $two = Wait-TwoChecks $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $calls = @($snap.Calls)
    Add-IdleCheck ($two -and (Test-PendingLinesAlone $snap)) 'The only lines are the pending lease''s: the transcript time keeps the host''s ready lease' -Plants 'ka2-transcript-ignored' -Why (Get-IdleLogReason)
    Add-IdleCheck ($two -and (Test-PendingThenReads $calls)) 'Each check releases the pending lease, then runs status -All, status -Host p -Quiet and ssh, and nothing else' -Plants 'ka2-transcript-ignored' -Why "Calls: $($calls.Count); releases: $((Get-Releases $calls).Count)."
    Add-IdleTripwires
  } }

  # A3 (T3). As A1, but the proof file 10 minutes old and the transcript time 3 hours ago: the host is kept.
  if (Test-Selected 'A3') { Invoke-IdleCase 'A3' {
    $base = Get-WholeNow
    Write-StaleThree
    Set-HostRead 'p' -Time $base.AddHours(-3) -Alive $base.AddMinutes(-10)
    $p = Start-IdleKeeper 90
    $two = Wait-TwoChecks $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $calls = @($snap.Calls)
    Add-IdleCheck ($two -and (Test-PendingLinesAlone $snap)) 'The only lines are the pending lease''s: the proof file keeps the host''s ready lease' -Plants 'ka3-alive-ignored' -Why (Get-IdleLogReason)
    Add-IdleCheck ($two -and (Test-PendingThenReads $calls)) 'Each check releases the pending lease, then runs status -All, status -Host p -Quiet and ssh, and nothing else' -Plants 'ka3-alive-ignored' -Why "Calls: $($calls.Count); releases: $((Get-Releases $calls).Count)."
    Add-IdleTripwires
  } }

  # A4 (T4). A lease touched 10 minutes ago: kept by its record, with no program started.
  if (Test-Selected 'A4') { Invoke-IdleCase 'A4' {
    $base = Get-WholeNow
    Write-Leases @(New-IdleRecord 'a' -TouchedAt $base.AddMinutes(-10))
    $p = Start-IdleKeeper 6
    $code = Wait-Watch $p 120
    Add-IdleExit $code
    Add-IdleCheck (@(Read-IdleLog).Count -eq 0) 'No line is written: the recorded touch keeps the host' -Plants 'ka4-touch-ignored' -Why (Get-IdleLogReason)
    Add-IdleCheck (Test-NoCalls) 'No stand-in is started: the records are read first' -Plants 'ka4-touch-ignored', 'ka5-records-not-first' -Why "Calls recorded: $(Get-CallCount)."
    # The control: the same lease touched 2 hours ago is released, so the keeper was checking.
    Write-Leases @(New-IdleRecord 'a' -TouchedAt ([DateTime]::UtcNow.AddHours(-2)))
    Set-HostRead 'p'
    $p2 = Start-IdleKeeper 40 -Tag 'watch2'
    $seen = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'acted' }).Count -ge 1 } 40 $p2
    Stop-Watch $p2
    Add-IdleCheck $seen 'Control: with the touch 2 hours old the same keeper releases the lease, so it was checking' -NoPlant 'control' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # A5 (T5). A resident and a plain lease on host p, stale: a resident lease is a lease like any other (D153 F10).
  if (Test-Selected 'A5') { Invoke-IdleCase 'A5' {
    Write-Leases @((New-IdleRecord 'a' -Resident), (New-IdleRecord 'b'))
    Set-HostRead 'p'
    $p = Start-IdleKeeper 60
    $null = Wait-ForLines 1 $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $first = if ($snap.Entries.Count -ge 1) { $snap.Entries[0] } else { $null }
    Add-IdleCheck ($null -ne $first -and $first.Kind -ceq 'acted' -and $first.Released -eq 2 -and $first.Of -eq 2) 'The line is alive acted ... released=2 of=2: the resident lease is released with the plain one' -Plants 'ka1-stale-kept', 'ka6-resident-skipped' -Why (Get-IdleLogReason)
    $rel = @(Get-Releases $snap.Calls | Select-Object -First 2)
    Add-IdleCheck ((Get-CallJoin $rel) -ceq "cli lease release $(Get-TestId 'a') --silent-hour|cli lease release $(Get-TestId 'b') --silent-hour") 'The resident lease, then the plain one, are released in the file''s order' -Plants 'ka1-stale-kept', 'ka6-resident-skipped' -Why "Releases: $(@(Get-Releases $snap.Calls).Count)."
    Add-IdleTripwires
  } }

  # A6 (T6). Hosts alpha and beta running, a stale lease each; ssh to alpha exits 255.
  if (Test-Selected 'A6') { Invoke-IdleCase 'A6' {
    Write-Leases @((New-IdleRecord 'a' -Project 'alpha'), (New-IdleRecord 'b' -Project 'beta'))
    Set-StandFile 'status-all.txt' ((Get-HostReport 'alpha') + (Get-HostReport 'beta'))
    Set-StandFile 'ssh-agentspace-host.alpha.out' "read-ok`n"
    Set-StandFile 'ssh-agentspace-host.alpha.err' "ssh: Could not resolve the host.`n"
    Set-StandFile 'ssh-agentspace-host.alpha.exit' "255`n"
    Set-HostRead 'beta'
    $p = Start-IdleKeeper 60
    $null = Wait-ForLines 2 $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $texts = @($snap.Entries | Select-Object -First 2 | ForEach-Object { Get-LineText $_ })
    $want = @('idle failed step=host host=alpha reason=ssh exited 255.', "alive acted project=beta platform=linux/arm64 last=$created released=1 of=1")
    Add-IdleCheck (($texts -join '|') -ceq ($want -join '|')) 'The lines are idle failed step=host host=alpha reason=ssh exited 255., then beta''s alive acted line' -Plants 'ka1-stale-kept', 'ka7-unreadable-released', 'ka12-unreadable-ends-check' -Why (Get-IdleLogReason)
    $rel = @(Get-Releases $snap.Calls)
    Add-IdleCheck ($rel.Count -ge 1 -and @($rel | Where-Object { (Format-Call $_) -cne "cli lease release $(Get-TestId 'b') --silent-hour" }).Count -eq 0) 'Only beta''s lease is released; alpha''s is left' -Plants 'ka7-unreadable-released', 'ka12-unreadable-ends-check' -Why "Releases: $($rel.Count)."
    Add-IdleTripwires
  } }

  # A7a to A7i (T7; D206 W3). A running host of every platform is read. Off linux/arm64 project p's host is p.<os>-<arch>, its alias holds
  # that name, and status -Host is given the project and -Platform: the operator refuses the host's name, which holds a period.
  # A7a. A windows/amd64 host with no proof under an hour old is released, after its own read.
  if (Test-Selected 'A7a') { Invoke-IdleCase 'A7a' {
    $base = Get-WholeNow
    Write-Leases @(New-IdleRecord 'a' -Platform 'windows/amd64')
    Set-StandFile 'status-all.txt' (Get-HostReport 'p' -Platform 'windows/amd64')
    Set-HostRead 'p.windows-amd64' -Time $base.AddHours(-2) -Alive $base.AddMinutes(-90)
    $p = Start-IdleKeeper 60
    $null = Wait-ForLines 1 $p
    $snap = Get-ActSnapshot
    $sshCalls = @(Read-IdleCalls 'ssh-calls.txt' 'ssh')
    $noStartSsh = @(Read-NoStart 'ssh')
    Stop-Watch $p
    $first = if ($snap.Entries.Count -ge 1) { $snap.Entries[0] } else { $null }
    $want = "alive acted project=p platform=windows/amd64 last=$(Format-IdleTime $base.AddMinutes(-90)) released=1 of=1"
    Add-IdleCheck ($null -ne $first -and (Get-LineText $first) -ceq $want) 'The first line is alive acted project=p platform=windows/amd64 last=<the proof file''s time> released=1 of=1' -Plants 'ka1-stale-kept', 'ka3-alive-ignored', 'ka30-windows-left', 'ka32-host-name-passed' -Why (Get-IdleLogReason)
    $calls = @($snap.Calls)
    $wantCalls = @('op status -All', 'op status -Host p -Platform windows/amd64 -Quiet', 'ssh', "cli lease release $(Get-TestId 'a') --silent-hour")
    $got = @(Get-CallShapes @($calls | Select-Object -First 4))
    Add-IdleCheck (($got -join '|') -ceq ($wantCalls -join '|')) 'The check runs status -All, status -Host p -Platform windows/amd64 -Quiet and ssh, then releases the lease' -Plants 'ka1-stale-kept', 'ka30-windows-left', 'ka32-host-name-passed' -Why "Calls: $($calls.Count)."
    Add-IdleCheck (Test-SshRead $sshCalls 'agentspace-host.p.windows-amd64' -Windows) 'ssh receives exactly ten arguments: the four -o pairs, the alias agentspace-host.p.windows-amd64 and pwsh with the encoded script of the Windows read' -Plants 'ka8-no-setenv', 'ka30-windows-left', 'ka32-host-name-passed', 'ka33-linux-remote-to-windows' -Why "ssh calls: $($sshCalls.Count); arguments of the first: $(if ($sshCalls.Count -ge 1) { $sshCalls[0].Args.Count } else { 0 })."
    Add-IdleCheck (Test-NoStart $noStartSsh '1') 'ssh is given AGENTSPACE_NO_START=1 in its environment for a Windows host' -Plants 'ka18-no-start-missing', 'ka30-windows-left', 'ka32-host-name-passed' -Why "ssh calls recorded: $($noStartSsh.Count); with it 1: $(@($noStartSsh | Where-Object { $_ -ceq '1' }).Count)."
    Add-IdleTripwires
  } }

  # A7b, A7c, A7f. A host off linux/arm64 with one proof 10 minutes old, the proof file or the transcript time, and the other 3 hours old:
  # it is read and kept. Each time is in minutes before now.
  $a7kept = @(
    @{ Id = 'A7b'; Platform = 'windows/amd64'; Time = -180; Alive = -10; By = 'the proof file'; Line = @('ka3-alive-ignored', 'ka30-windows-left') },
    @{ Id = 'A7c'; Platform = 'windows/amd64'; Time = -10; Alive = -180; By = 'the transcript time'; Line = @('ka2-transcript-ignored', 'ka30-windows-left') },
    @{ Id = 'A7f'; Platform = 'linux/amd64'; Time = -180; Alive = -10; By = 'the proof file'; Line = @('ka3-alive-ignored', 'ka31-linux-amd64-left') })
  foreach ($c in $a7kept) {
    if (-not (Test-Selected $c.Id)) { continue }
    $hostPlatform = $c.Platform; $timeMinutes = $c.Time; $aliveMinutes = $c.Alive; $keptBy = $c.By; $linePlants = $c.Line
    Invoke-IdleCase $c.Id {
      $base = Get-WholeNow
      Write-Leases @(New-IdleRecord 'a' -Platform $hostPlatform)
      Set-StandFile 'status-all.txt' (Get-HostReport 'p' -Platform $hostPlatform)
      Set-HostRead "p.$($hostPlatform -replace '/', '-')" -Time $base.AddMinutes($timeMinutes) -Alive $base.AddMinutes($aliveMinutes)
      $p = Start-IdleKeeper 90
      $two = Wait-TwoChecks $p
      $snap = Get-ActSnapshot
      Stop-Watch $p
      $calls = @($snap.Calls)
      Add-IdleCheck ($two -and $snap.Lines.Count -eq 0) "No line is written: $keptBy keeps the $hostPlatform host" -Plants ($linePlants + 'ka32-host-name-passed') -Why (Get-IdleLogReason)
      Add-IdleCheck ($two -and (Test-ReadTriples $calls -HostCall "op status -Host p -Platform $hostPlatform -Quiet")) "Each check runs status -All, status -Host p -Platform $hostPlatform -Quiet and ssh, and nothing else: no release" -Plants ($linePlants + 'ka32-host-name-passed') -Why "Calls: $($calls.Count); releases: $((Get-Releases $calls).Count)."
      Add-IdleTripwires
    }
  }

  # A7d. A Windows host that cannot be read is left, and the next host is still judged: q, linux/arm64 and stopped, its records stale.
  if (Test-Selected 'A7d') { Invoke-IdleCase 'A7d' {
    Write-Leases @((New-IdleRecord 'a' -Platform 'windows/amd64'), (New-IdleRecord 'b' -Project 'q'))
    Set-StandFile 'status-all.txt' ((Get-HostReport 'p' -Platform 'windows/amd64') + (Get-HostReport 'q' -State 'stopped'))
    Set-HostRead 'p.windows-amd64'
    Set-StandFile 'ssh-agentspace-host.p.windows-amd64.exit' "1`n"
    $p = Start-IdleKeeper 60
    $null = Wait-ForLines 2 $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $texts = @($snap.Entries | Select-Object -First 2 | ForEach-Object { Get-LineText $_ })
    $want = @('idle failed step=host host=p.windows-amd64 reason=ssh exited 1.', "alive acted project=q platform=linux/arm64 last=$created released=1 of=1")
    Add-IdleCheck (($texts -join '|') -ceq ($want -join '|')) 'The lines are idle failed step=host host=p.windows-amd64 reason=ssh exited 1., then q''s alive acted line' -Plants 'ka1-stale-kept', 'ka7-unreadable-released', 'ka11-stopped-left', 'ka12-unreadable-ends-check', 'ka30-windows-left', 'ka32-host-name-passed' -Why (Get-IdleLogReason)
    $rel = @(Get-Releases $snap.Calls)
    Add-IdleCheck ($rel.Count -ge 1 -and @($rel | Where-Object { (Format-Call $_) -cne "cli lease release $(Get-TestId 'b') --silent-hour" }).Count -eq 0) 'Only q''s lease is released; the Windows host''s is left' -Plants 'ka1-stale-kept', 'ka7-unreadable-released', 'ka11-stopped-left', 'ka12-unreadable-ends-check' -Why "Releases: $($rel.Count)."
    Add-IdleTripwires
  } }

  # A7e. A linux/amd64 host with no proof under an hour old is released, after the read that a linux/arm64 host is given.
  if (Test-Selected 'A7e') { Invoke-IdleCase 'A7e' {
    $base = Get-WholeNow
    Write-Leases @(New-IdleRecord 'a' -Platform 'linux/amd64')
    Set-StandFile 'status-all.txt' (Get-HostReport 'p' -Platform 'linux/amd64')
    Set-HostRead 'p.linux-amd64' -Time $base.AddHours(-2) -Alive $base.AddMinutes(-90)
    $p = Start-IdleKeeper 60
    $null = Wait-ForLines 1 $p
    $snap = Get-ActSnapshot
    $sshCalls = @(Read-IdleCalls 'ssh-calls.txt' 'ssh')
    Stop-Watch $p
    $first = if ($snap.Entries.Count -ge 1) { $snap.Entries[0] } else { $null }
    $want = "alive acted project=p platform=linux/amd64 last=$(Format-IdleTime $base.AddMinutes(-90)) released=1 of=1"
    Add-IdleCheck ($null -ne $first -and (Get-LineText $first) -ceq $want) 'The first line is alive acted project=p platform=linux/amd64 last=<the proof file''s time> released=1 of=1' -Plants 'ka1-stale-kept', 'ka3-alive-ignored', 'ka31-linux-amd64-left', 'ka32-host-name-passed' -Why (Get-IdleLogReason)
    $calls = @($snap.Calls)
    $wantCalls = @('op status -All', 'op status -Host p -Platform linux/amd64 -Quiet', 'ssh', "cli lease release $(Get-TestId 'a') --silent-hour")
    $got = @(Get-CallShapes @($calls | Select-Object -First 4))
    Add-IdleCheck (($got -join '|') -ceq ($wantCalls -join '|')) 'The check runs status -All, status -Host p -Platform linux/amd64 -Quiet and ssh, then releases the lease' -Plants 'ka1-stale-kept', 'ka31-linux-amd64-left', 'ka32-host-name-passed' -Why "Calls: $($calls.Count)."
    Add-IdleCheck (Test-SshRead $sshCalls 'agentspace-host.p.linux-amd64') 'ssh receives exactly ten arguments: the four -o pairs, the alias agentspace-host.p.linux-amd64 and the remote command of a linux/arm64 host' -Plants 'ka8-no-setenv', 'ka29-codex-unread', 'ka31-linux-amd64-left', 'ka32-host-name-passed' -Why "ssh calls: $($sshCalls.Count); arguments of the first: $(if ($sshCalls.Count -ge 1) { $sshCalls[0].Args.Count } else { 0 })."
    Add-IdleTripwires
  } }

  # A7g. A linux/amd64 host that cannot be read is left. Its ssh exits 3, which for a Linux host is said as any other exit: the reason of its
  # own is a Windows host's alone (A7i).
  if (Test-Selected 'A7g') { Invoke-IdleCase 'A7g' {
    Write-Leases @(New-IdleRecord 'a' -Platform 'linux/amd64')
    Set-StandFile 'status-all.txt' (Get-HostReport 'p' -Platform 'linux/amd64')
    Set-HostRead 'p.linux-amd64'
    Set-StandFile 'ssh-agentspace-host.p.linux-amd64.exit' "3`n"
    $p = Start-IdleKeeper 90
    $two = Wait-TwoChecks $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $entries = @($snap.Entries)
    $calls = @($snap.Calls)
    $all = $two -and $entries.Count -ge 2 -and @($entries | Where-Object { (Get-LineText $_) -cne 'idle failed step=host host=p.linux-amd64 reason=ssh exited 3.' }).Count -eq 0
    Add-IdleCheck $all 'Every line is idle failed step=host host=p.linux-amd64 reason=ssh exited 3.' -Plants 'ka7-unreadable-released', 'ka31-linux-amd64-left', 'ka32-host-name-passed' -Why (Get-IdleLogReason)
    Add-IdleCheck ($two -and (Test-ReadTriples $calls -HostCall 'op status -Host p -Platform linux/amd64 -Quiet')) 'Each check runs status -All, status -Host p -Platform linux/amd64 -Quiet and ssh, and nothing else: no release' -Plants 'ka7-unreadable-released', 'ka31-linux-amd64-left', 'ka32-host-name-passed' -Why "Calls: $($calls.Count); releases: $((Get-Releases $calls).Count)."
    Add-IdleTripwires
  } }

  # A7h. The report gives the host another platform than its lease's: it is left, with no program started for it. The read is scripted with
  # no host proof, so a keeper that did read the host would release the lease.
  if (Test-Selected 'A7h') { Invoke-IdleCase 'A7h' {
    Write-Leases @(New-IdleRecord 'a' -Platform 'windows/amd64')
    Set-StandFile 'status-all.txt' ((Get-HostReport 'p' -Platform 'windows/amd64').Replace('Platform  windows/amd64', 'Platform  linux/amd64'))
    Set-HostRead 'p.windows-amd64'
    $p = Start-IdleKeeper 90
    $two = Wait-TwoChecks $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $entries = @($snap.Entries)
    $calls = @($snap.Calls)
    $all = $two -and $entries.Count -ge 2 -and @($entries | Where-Object { (Get-LineText $_) -cne 'idle failed step=host host=p.windows-amd64 reason=The status report gives another platform for the host.' }).Count -eq 0
    Add-IdleCheck $all 'Every line is idle failed step=host host=p.windows-amd64 reason=The status report gives another platform for the host.' -Plants 'ka30-windows-left', 'ka34-platform-line-unread' -Why (Get-IdleLogReason)
    Add-IdleCheck ($two -and @($calls | Where-Object { (Format-Call $_) -cne 'op status -All' }).Count -eq 0) 'Only status -All runs: no status -Host, no ssh, no release' -Plants 'ka34-platform-line-unread' -Why "Calls: $($calls.Count); releases: $((Get-Releases $calls).Count)."
    Add-IdleTripwires
  } }

  # A7i. A windows/amd64 host whose read says, by exit 3 with nothing on stdout, that a transcript, or its folder, cannot be read is left, with
  # a reason of its own.
  if (Test-Selected 'A7i') { Invoke-IdleCase 'A7i' {
    Write-Leases @(New-IdleRecord 'a' -Platform 'windows/amd64')
    Set-StandFile 'status-all.txt' (Get-HostReport 'p' -Platform 'windows/amd64')
    Set-StandFile 'ssh-agentspace-host.p.windows-amd64.exit' "3`n"
    $p = Start-IdleKeeper 90
    $two = Wait-TwoChecks $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $entries = @($snap.Entries)
    $calls = @($snap.Calls)
    $all = $two -and $entries.Count -ge 2 -and @($entries | Where-Object { (Get-LineText $_) -cne 'idle failed step=host host=p.windows-amd64 reason=A transcript on the host, or its folder, could not be read.' }).Count -eq 0
    Add-IdleCheck $all 'Every line is idle failed step=host host=p.windows-amd64 reason=A transcript on the host, or its folder, could not be read.' -Plants 'ka7-unreadable-released', 'ka30-windows-left', 'ka32-host-name-passed', 'ka36-unreadable-unnamed' -Why (Get-IdleLogReason)
    Add-IdleCheck ($two -and (Test-ReadTriples $calls -HostCall 'op status -Host p -Platform windows/amd64 -Quiet')) 'Each check runs status -All, status -Host p -Platform windows/amd64 -Quiet and ssh, and nothing else: no release' -Plants 'ka7-unreadable-released', 'ka30-windows-left', 'ka32-host-name-passed' -Why "Calls: $($calls.Count); releases: $((Get-Releases $calls).Count)."
    Add-IdleTripwires
  } }

  # A8 (T8). The host's state in status -All: a stopped host is judged by its records; another state, or no entry, is left with one line.
  if (Test-Selected 'A8a') { Invoke-IdleCase 'A8a' {
    Write-Leases @(New-IdleRecord 'a')
    Set-StandFile 'status-all.txt' (Get-HostReport 'p' -State 'stopped')
    $p = Start-IdleKeeper 60
    $null = Wait-ForLines 1 $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $first = if ($snap.Entries.Count -ge 1) { $snap.Entries[0] } else { $null }
    Add-IdleCheck ($null -ne $first -and (Get-LineText $first) -ceq "alive acted project=p platform=linux/arm64 last=$created released=1 of=1") 'The line is alive acted project=p platform=linux/arm64 last=<the record''s time> released=1 of=1' -Plants 'ka1-stale-kept', 'ka11-stopped-left' -Why (Get-IdleLogReason)
    $got = @($snap.Calls | Select-Object -First 2 | ForEach-Object { Format-Call $_ })
    Add-IdleCheck (($got -join '|') -ceq "op status -All|cli lease release $(Get-TestId 'a') --silent-hour") 'status -All, then the release: no status -Host and no ssh to a stopped host' -Plants 'ka1-stale-kept', 'ka11-stopped-left' -Why "Calls: $($snap.Calls.Count)."
    Add-IdleTripwires
  } }
  $a8 = @(
    @{ Id = 'A8b'; Report = (Get-HostReport 'p' -State 'stopping'); Reason = 'The host is neither running nor stopped.'; Text = 'a stopping host' },
    @{ Id = 'A8c'; Report = (Get-HostReport 'other'); Reason = 'The host is not in the status report.'; Text = 'a host status -All does not name' })
  foreach ($c in $a8) {
    if (-not (Test-Selected $c.Id)) { continue }
    $report = $c.Report; $reason = $c.Reason; $text = $c.Text
    Invoke-IdleCase $c.Id {
      Write-Leases @(New-IdleRecord 'a')
      Set-StandFile 'status-all.txt' $report
      $p = Start-IdleKeeper 90
      $two = Wait-TwoChecks $p
      $snap = Get-ActSnapshot
      Stop-Watch $p
      $entries = @($snap.Entries)
      $calls = @($snap.Calls)
      $all = $two -and $entries.Count -ge 2 -and @($entries | Where-Object { (Get-LineText $_) -cne "idle failed step=host host=p reason=$reason" }).Count -eq 0
      Add-IdleCheck $all "For $text every line is idle failed step=host host=p reason=$reason" -NoPlant 'no plant of the table reads such a host' -Why (Get-IdleLogReason)
      Add-IdleCheck ($two -and @($calls | Where-Object { (Format-Call $_) -cne 'op status -All' }).Count -eq 0) "For $text only status -All runs: nothing is read or released" -NoPlant 'no plant of the table reads such a host' -Why "Calls: $($calls.Count); releases: $((Get-Releases $calls).Count)."
      Add-IdleTripwires
    }
  }

  # A9 (T9; D191 I4). status -All exits 1 with a report that names no host: every stale host is left.
  if (Test-Selected 'A9') { Invoke-IdleCase 'A9' {
    Write-Leases @(New-IdleRecord 'a')
    Set-StandFile 'status-all.txt' "The operator could not read a host.`n"
    Set-StandFile 'status-all.exit' "1`n"
    $p = Start-IdleKeeper 90
    $two = Wait-TwoChecks $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $entries = @($snap.Entries)
    $calls = @($snap.Calls)
    $all = $two -and $entries.Count -ge 2 -and @($entries | Where-Object { (Get-LineText $_) -cne 'idle failed step=status reason=status -All exited 1.' }).Count -eq 0
    Add-IdleCheck $all 'With a report that names no host, every line is idle failed step=status reason=status -All exited 1.' -Plants 'ka28-no-host-judged' -Why (Get-IdleLogReason)
    Add-IdleCheck ($two -and @($calls | Where-Object { (Format-Call $_) -cne 'op status -All' }).Count -eq 0) 'Only status -All runs: nothing is read or released' -NoPlant 'with ka28 the report names no host, so nothing is read either' -Why "Calls: $($calls.Count); releases: $((Get-Releases $calls).Count)."
    Add-IdleTripwires
  } }

  # A10 (T10). Two stale leases on alpha, one on beta, both hosts stopped (so no read is needed); the first release exits 1 (A10a) or 3 (A10b).
  $a10 = @(@{ Id = 'A10a'; Exit = 1 }, @{ Id = 'A10b'; Exit = 3 })
  foreach ($c in $a10) {
    if (-not (Test-Selected $c.Id)) { continue }
    $exitCode = $c.Exit
    Invoke-IdleCase $c.Id {
      Write-Leases @((New-IdleRecord 'a' -Project 'alpha'), (New-IdleRecord 'b' -Project 'alpha'), (New-IdleRecord 'c' -Project 'beta'))
      Set-StandFile 'status-all.txt' ((Get-HostReport 'alpha' -State 'stopped') + (Get-HostReport 'beta' -State 'stopped'))
      Set-ReleaseExit 'a' $exitCode
      $p = Start-IdleKeeper 60
      $null = Wait-ForLines 2 $p
      $snap = Get-ActSnapshot
      Stop-Watch $p
      $texts = @($snap.Entries | Select-Object -First 2 | ForEach-Object { Get-LineText $_ })
      $rel = @(Get-Releases $snap.Calls)
      if ($exitCode -eq 1) {
        $want = @('idle failed step=release host=alpha reason=lease release exited 1.', "alive acted project=beta platform=linux/arm64 last=$created released=1 of=1")
        Add-IdleCheck (($texts -join '|') -ceq ($want -join '|')) 'The lines are idle failed step=release host=alpha reason=lease release exited 1., then beta''s alive acted line, and none for alpha' -Plants 'ka1-stale-kept', 'ka9-release-goes-on' -Why (Get-IdleLogReason)
        Add-IdleCheck ((Get-CallJoin @($rel | Select-Object -First 2)) -ceq "cli lease release $(Get-TestId 'a') --silent-hour|cli lease release $(Get-TestId 'c') --silent-hour") 'Alpha''s second lease is not tried; beta''s is released' -Plants 'ka9-release-goes-on' -Why "Releases: $($rel.Count)."
      } else {
        $want = @("alive acted project=alpha platform=linux/arm64 last=$created released=2 of=2", "alive acted project=beta platform=linux/arm64 last=$created released=1 of=1")
        Add-IdleCheck (($texts -join '|') -ceq ($want -join '|')) 'A release that exits 3 counts as released: alpha''s line says released=2 of=2' -Plants 'ka1-stale-kept', 'ka10-exit3-fails' -Why (Get-IdleLogReason)
      }
      Add-IdleTripwires
    }
  }

  # A11 (T11). A lease created 50 minutes ago, with no touch, on host p running with no host proof: a host just started is kept.
  if (Test-Selected 'A11') { Invoke-IdleCase 'A11' {
    Write-Leases @(New-IdleRecord 'a' -CreatedAt ([DateTime]::UtcNow.AddMinutes(-50)))
    $p = Start-IdleKeeper 6
    $code = Wait-Watch $p 120
    Add-IdleExit $code
    Add-IdleCheck (@(Read-IdleLog).Count -eq 0) 'No line is written: the lease''s creation keeps the host' -NoPlant 'the record keeps the host even when it is read, as ka5 makes it' -Why (Get-IdleLogReason)
    Add-IdleCheck (Test-NoCalls) 'No stand-in is started: the records are read first' -Plants 'ka5-records-not-first' -Why "Calls recorded: $(Get-CallCount)."
    # The control: a lease created 2 hours ago is released, so the keeper was checking.
    Write-Leases @(New-IdleRecord 'a' -CreatedAt ([DateTime]::UtcNow.AddHours(-2)))
    Set-HostRead 'p'
    $p2 = Start-IdleKeeper 40 -Tag 'watch2'
    $seen = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'acted' }).Count -ge 1 } 40 $p2
    Stop-Watch $p2
    Add-IdleCheck $seen 'Control: with the lease created 2 hours ago the same keeper releases it, so it was checking' -NoPlant 'control' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # A12 (T15). The three arguments D156 T10 removed are unknown arguments: three lines on stderr, exit 2, nothing logged.
  $a12 = @(@{ Id = 'A12a'; Name = '-IdleSeconds' }, @{ Id = 'A12b'; Name = '-IdleWarnSeconds' }, @{ Id = 'A12c'; Name = '-ResidentSeconds' })
  foreach ($c in $a12) {
    if (-not (Test-Selected $c.Id)) { continue }
    $argName = $c.Name
    Invoke-IdleCase $c.Id {
      Write-Leases @(New-IdleRecord 'a')
      $p = Start-KeeperProcess @('-SshExe', $stub, '-Watch', '-MaxPasses', '1', $argName, '60') 'usage'
      $ended = $p.WaitForExit(60000)
      if (-not $ended) { Stop-OwnTree -Roots $p }
      Add-IdleCheck ($ended -and $p.ExitCode -eq 2) "-Watch $argName 60 exits 2" -NoPlant 'the arguments are args.rs''s, and every plant of the table is in idle.rs' -Why "Ended: $ended; exit code: $(if ($ended) { $p.ExitCode } else { 'none' })."
      $errPath = Join-Path $script:caseHome.StateDir 'usage.err'
      $errText = if (Test-Path -LiteralPath $errPath) { [IO.File]::ReadAllText($errPath) } else { '' }
      $message = "Unknown argument '$argName'."
      $want = (@("agentspace-keeper: $message") + $usageLines) -join "`n"
      # The program's name is not asserted (keeper.md, Command line): agentspace-keeper and board-holder.ps1 are both taken for it.
      $got = (($errText -replace "`r`n", "`n").TrimEnd("`n") -split "`n" | ForEach-Object { $_ -replace '\A((?:Usage: |       )?)board-holder\.ps1', '${1}agentspace-keeper' }) -join "`n"
      Add-IdleCheck ($got -ceq $want) "-Watch $argName 60 writes agentspace-keeper: $message, then the two usage lines, to stderr" -NoPlant 'the arguments are args.rs''s' -Why "The error text had $(@($got -split "`n").Count) line(s); its first line $(if (@($got -split "`n")[0] -ceq "agentspace-keeper: $message") { 'matched' } else { 'did not match' })."
      $outPath = Join-Path $script:caseHome.StateDir 'usage.out'
      $outLen = if (Test-Path -LiteralPath $outPath) { (Get-Item -LiteralPath $outPath).Length } else { 0 }
      Add-IdleCheck ($outLen -eq 0 -and @(Read-IdleLog).Count -eq 0 -and (Test-NoCalls)) "-Watch $argName 60 logs nothing: nothing on stdout, no idle line and no stand-in started" -NoPlant 'the arguments are args.rs''s' -Why "Idle lines: $(@(Read-IdleLog).Count); stdout bytes: $outLen."
      Add-IdleTripwires
    }
  }

  # A13 (T17). Host p running, kept by a transcript time 10 minutes ago: the read's exact arguments (D156 T11).
  if (Test-Selected 'A13') { Invoke-IdleCase 'A13' {
    $base = Get-WholeNow
    Write-Leases @(New-IdleRecord 'a')
    Set-HostRead 'p' -Time $base.AddMinutes(-10)
    $p = Start-IdleKeeper 90
    $two = Wait-TwoChecks $p
    $calls = @(Read-IdleCalls)
    $sshCalls = @(Read-IdleCalls 'ssh-calls.txt' 'ssh')
    $noStartSsh = @(Read-NoStart 'ssh'); $noStartOp = @(Read-NoStart 'op')
    Stop-Watch $p
    Add-IdleCheck ($two -and (Test-ReadTriples $calls)) 'Each check runs status -All, then status -Host p -Quiet, then ssh, and nothing else' -Plants 'ka2-transcript-ignored' -Why "Calls: $($calls.Count)."
    $want = @('-o', 'BatchMode=yes', '-o', 'ClearAllForwardings=yes', '-o', 'ConnectTimeout=30', '-o', 'SetEnv=AGENTSPACE_NO_PROOF=1', 'agentspace-host.p', $remoteText)
    $same = $sshCalls.Count -ge 1
    foreach ($sshCall in $sshCalls) { if ($sshCall.Args.Count -ne $want.Count) { $same = $false } else { for ($i = 0; $i -lt $want.Count; $i++) { if ($sshCall.Args[$i] -cne $want[$i]) { $same = $false } } } }
    Add-IdleCheck $same 'ssh receives exactly ten arguments: -o BatchMode=yes -o ClearAllForwardings=yes -o ConnectTimeout=30 -o SetEnv=AGENTSPACE_NO_PROOF=1, the alias agentspace-host.p and the remote command' -Plants 'ka8-no-setenv', 'ka29-codex-unread' -Why "ssh calls: $($sshCalls.Count); arguments of the first: $(if ($sshCalls.Count -ge 1) { $sshCalls[0].Args.Count } else { 0 })."
    Add-IdleCheck (Test-NoStart $noStartSsh '1') 'ssh is given AGENTSPACE_NO_START=1 in its environment, so its ProxyCommand starts no host' -Plants 'ka18-no-start-missing' -Why "ssh calls recorded: $($noStartSsh.Count); with it 1: $(@($noStartSsh | Where-Object { $_ -ceq '1' }).Count)."
    Add-IdleCheck (Test-NoStart $noStartOp 'unset') 'status -All and status -Host are not given AGENTSPACE_NO_START' -Plants 'ka19-no-start-everywhere' -Why "Operator calls recorded: $($noStartOp.Count); with it unset: $(@($noStartOp | Where-Object { $_ -ceq 'unset' }).Count)."
    Add-IdleTripwires
  } }
  # A14 (the architect's addition, D156 T10). Two leases of host p, both stale by their records; the build's real lease CLI touches the first
  # alone in the case's home; then the keeper's check, with the stand-ins scripted to release, releases neither and writes no line.
  if (Test-Selected 'A14') { Invoke-IdleCase 'A14' {
    $base = Get-WholeNow
    Write-Leases @((New-IdleRecord 'a'), (New-IdleRecord 'b'))
    Set-HostRead 'p' -Time $base.AddHours(-2) -Alive $base.AddMinutes(-90)
    $haveCli = -not [string]::IsNullOrWhiteSpace($cliProgram) -and (Test-Path -LiteralPath $cliProgram -PathType Leaf)
    Add-IdleCheck $haveCli 'The program that AGENTSPACE_CMD names, the build''s lease CLI, exists' -NoPlant 'the case''s setup' -Why 'Neither AGENTSPACE_CMD nor its default names a file.'
    if (-not $haveCli) { return }
    $before = Read-IdleLeases
    # The touch of a ready Linux lease makes one ssh (D171 G4): this one start is given its own quiet stand-in, and the keeper's own runs keep
    # keeper-common.ps1's ssh tripwire, so Add-IdleTripwires still counts 0.
    $quietSsh = New-IdleQuietSsh
    # From v1.12 the touch checks the sign-in first (D188): this one start is given an AWS stand-in of its own too.
    $signIn = New-ConformanceAwsStandIn -ConformanceHome $runHome -Name 'a14'
    $t0 = Get-WholeNow
    $code = Invoke-RealTouch (Get-TestId 'a') -SshStandIn $quietSsh -AwsStandIn $signIn
    $t1 = (Get-WholeNow).AddSeconds(1)
    $after = Read-IdleLeases
    Add-IdleCheck ($code -eq 0) 'The build''s lease CLI runs lease touch on the first lease in the case''s home, with exit 0' -NoPlant 'kt1 still exits 0' -Why "The exit code was $code (-999 means it did not end in time)."
    $quietStarts = Get-IdleQuietSshStarts
    Add-IdleCheck ($quietStarts -eq 1) 'The touch starts the ssh stand-in it was given exactly once (one start)' -Plants 'rh1-touch-no-ssh' -Why "The stand-in was started $quietStarts time(s)."
    $signInCalls = Get-ConformanceAwsStandInCalls -ConformanceHome $runHome -Name 'a14'
    $asked = ($signInCalls.Count -eq 1) -and ($signInCalls[0] -ceq 'sts get-caller-identity --region us-east-2 --output json')
    Add-IdleCheck $asked 'The touch starts the AWS stand-in it was given exactly once, for the sign-in check''s call' -Plants 'pl18-no-check' -Why "The stand-in was started $($signInCalls.Count) time(s), or not with the sign-in check's call."
    $ra = Get-IdleLease $after 'a'
    $touchTime = $null
    if ($ra -and $ra.ContainsKey('touched_at') -and [string]$ra['touched_at'] -cmatch ('\A' + $timeRx + '\z')) {
      $touchTime = [DateTime]::ParseExact([string]$ra['touched_at'], "yyyy-MM-dd'T'HH:mm:ss'Z'", $ci, [Globalization.DateTimeStyles]::AdjustToUniversal -bor [Globalization.DateTimeStyles]::AssumeUniversal)
    }
    Add-IdleCheck ($null -ne $touchTime -and $touchTime -ge $t0 -and $touchTime -le $t1) 'The first lease''s record gains touched_at, the time of the touch' -Plants 'kt1-touch-writes-nothing' -Why 'The record has no touched_at of the touch''s time.'
    $ra0 = Get-IdleLease $before 'a'
    $copy = if ($ra) { ConvertFrom-Json (ConvertTo-IdleCanonical $ra) -AsHashtable -DateKind String } else { $null }
    if ($copy) { $copy.Remove('touched_at') }
    Add-IdleCheck ($null -ne $copy -and (ConvertTo-IdleCanonical $copy) -ceq (ConvertTo-IdleCanonical $ra0)) 'The first lease''s record changes in touched_at alone' -NoPlant 'no plant of kt1 to kt7 changes another member' -Why 'A member other than touched_at changed.'
    $rb0 = Get-IdleLease $before 'b'; $rb = Get-IdleLease $after 'b'
    Add-IdleCheck ($null -ne $rb -and (ConvertTo-IdleCanonical $rb) -ceq (ConvertTo-IdleCanonical $rb0)) 'The second lease''s record is unchanged, member by member, touched_at absent' -NoPlant 'a touch of one lease writes that lease alone' -Why 'The second record changed.'
    $p = Start-IdleKeeper 6
    $exit = Wait-Watch $p 120
    Add-IdleExit $exit
    $acted = @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'acted' })
    Add-IdleCheck ($acted.Count -eq 0 -and @(Read-IdleLog).Count -eq 0) 'No line is written: the touch of one lease keeps the host and both its leases' -Plants 'kt1-touch-writes-nothing' -Why (Get-IdleLogReason)
    $calls = @(Read-IdleCalls)
    Add-IdleCheck ((Get-Releases $calls).Count -eq 0) 'Neither lease is released' -Plants 'kt1-touch-writes-nothing' -Why "Releases: $((Get-Releases $calls).Count)."
    Add-IdleCheck (Test-NoCalls) 'No stand-in is started: the touch is a fresh record, read first' -Plants 'kt1-touch-writes-nothing' -Why "Calls recorded: $(Get-CallCount)."
    # The control: both records stale again, so the same fixture releases both, and the keeper was checking.
    Write-Leases @((New-IdleRecord 'a'), (New-IdleRecord 'b'))
    $p2 = Start-IdleKeeper 40 -Tag 'watch2'
    $seen = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'acted' }).Count -ge 1 } 40 $p2
    $snap = Get-ActSnapshot
    Stop-Watch $p2
    $first = @($snap.Entries | Where-Object { $_.Kind -ceq 'acted' } | Select-Object -First 1)
    Add-IdleCheck ($seen -and $first.Count -eq 1 -and $first[0].Released -eq 2 -and $first[0].Of -eq 2) 'Control: with both records stale again the same fixture releases both, released=2 of=2, so the keeper was checking' -NoPlant 'control' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # A15 (D171 G5). status -All hangs, and the passes go on: the check runs on a thread of its own.
  if (Test-Selected 'A15') { Invoke-IdleCase 'A15' {
    Write-Leases @(New-IdleRecord 'a' -Project 'swimcoach')
    Set-Hang 'status-all'
    $p = Start-CountingKeeper 120
    $held = Wait-Until { Test-StandHeld } 40 $p
    Add-IdleCheck $held 'The check''s status -All is under way' -NoPlant 'the case''s setup' -Why "Calls recorded: $(Get-CallCount)."
    $before = Get-PassCount
    $more = Wait-Until { (Get-PassCount) -ge ($before + 3) } 40 $p
    $after = Get-PassCount
    $still = Test-StandHeld
    Add-IdleCheck ($held -and $more -and $still) 'At least 3 more passes run while status -All still hangs' -Plants 'ka20-check-on-the-loop' -Why "Passes logged: $before, then $after; status -All still hangs: $still."
    Stop-Watch $p
    Add-IdleTripwires
  } }

  # A16 (D171 G5, D172 K8). status -All hangs over more than 3 idle intervals, counted by passes a second apart: no second check runs beside
  # it. Once it has ended, the next check comes, no sooner than the interval after that end.
  if (Test-Selected 'A16') { Invoke-IdleCase 'A16' {
    Write-Leases @(New-IdleRecord 'a' -Project 'swimcoach')
    Set-StandFile 'status-all.exit' "1`n"
    Set-Hang 'status-all'
    $p = Start-CountingKeeper 120
    $held = Wait-Until { Test-StandHeld } 40 $p
    Add-IdleCheck $held 'The first check''s status -All is under way' -NoPlant 'the case''s setup' -Why "Calls recorded: $(Get-CallCount)."
    $before = Get-PassCount
    $more = Wait-Until { (Get-PassCount) -ge ($before + 7) } 60 $p
    $during = @(Read-IdleCalls)
    $still = Test-StandHeld
    Add-IdleCheck ($held -and $more -and $still -and (Get-CallJoin $during) -ceq 'op status -All') 'One status -All is the only program started while it hangs over 7 passes a second apart, 3 idle intervals' -Plants 'ka21-second-check' -Why "Passes logged: $before, then $(Get-PassCount); calls: $($during.Count); status -All still hangs: $still."
    # The check cannot have ended before this moment, so an interval from it is the least the next check can wait.
    $goAt = [DateTime]::Now.TimeOfDay.TotalSeconds
    Set-Go
    $next = Wait-Until { @(Read-IdleCalls).Count -ge 2 } 40 $p
    $calls = @(Read-IdleCalls)
    Stop-Watch $p
    $gap = if ($calls.Count -ge 2) { Get-SecondsBetween $goAt $calls[1].At } else { -1 }
    # cmd's time of day is cut to the hundredth, hence the margin.
    Add-IdleCheck ($next -and (Format-Call $calls[1]) -ceq 'op status -All' -and $gap -ge 1.98 -and $gap -lt 43200) 'Once it has ended, the next check''s status -All comes, no sooner than 2 seconds later' -Plants 'ka21-second-check' -Why "Calls: $($calls.Count); seconds from the first one's release to the second: $([Math]::Round($gap, 2))."
    Add-IdleTripwires
  } }

  # A17a to A17c (D172 K8). The keeper ends by -MaxPasses, about 15 seconds in (Start-HeldKeeper), with a read of its check under way: the read is ended at once.
  # -Bound is the program's own (keeper.md, Its programs); an end within 15 seconds of it would be the bound's, not the keeper's.
  $read3 = @('op status -All', 'op status -Host p -Quiet', 'ssh')
  $a17 = @(
    @{ Id = 'A17a'; Hang = 'status-all'; Name = 'status -All'; Bound = 120; Calls = 1 },
    @{ Id = 'A17b'; Hang = 'status-host-p'; Name = 'status -Host'; Bound = 60; Calls = 2 },
    @{ Id = 'A17c'; Hang = 'ssh-agentspace-host.p'; Name = 'ssh'; Bound = 90; Calls = 3 })
  foreach ($c in $a17) {
    if (-not (Test-Selected $c.Id)) { continue }
    $hangAt = $c.Hang; $readName = $c.Name; $bound = $c.Bound; $wantCalls = @($read3 | Select-Object -First $c.Calls)
    Invoke-IdleCase $c.Id {
      $run = Start-HeldKeeper -Fixture {
        Write-Leases @(New-IdleRecord 'a')
        Set-HostRead 'p'
        Set-Hang $hangAt
      } -Start { param($Count) Start-IdleKeeper $Count }
      $p = $run.Process; $held = $run.Held
      Add-IdleCheck $held "The check's $readName is under way" -NoPlant 'the case''s setup' -Why "Calls recorded: $(Get-CallCount)."
      $code = Wait-Watch $p 180
      $calls = @(Read-IdleCalls)
      $took = if ($code -ne -999 -and $calls.Count -ge 1) { Get-SecondsBetween $calls[-1].At $p.ExitTime.TimeOfDay.TotalSeconds } else { -1 }
      Add-IdleCheck ($held -and $code -eq 0 -and $took -ge 0 -and $took -lt ($bound - 15)) "The keeper ends with exit 0, well inside the $bound seconds of $readName" -Plants 'ka22-end-leaves-a-read' -Why "The exit code was $code (-999 means it did not end in time), $([Math]::Round($took, 1)) seconds after the call."
      Add-IdleCheck ($held -and (Wait-Until { -not (Test-StandHeld) } 15)) "Nothing of $readName's is left: the stand-in and the program it started have ended" -NoPlant 'the job ends them with the keeper, whatever a plant does' -Why 'The stand-in''s file is still held open 15 seconds after the keeper''s end.'
      Add-IdleCheck ($held -and @(Read-IdleLog).Count -eq 0) "No line is written for a $readName the keeper's end cut short" -Plants 'ka22-end-leaves-a-read' -Why (Get-IdleLogReason)
      $got = @($calls | ForEach-Object { if ($_.Prog -ceq 'ssh') { 'ssh' } else { Format-Call $_ } })
      Add-IdleCheck (($got -join '|') -ceq ($wantCalls -join '|')) "No program is started after the $readName" -NoPlant 'a read that is cut short ends the check, so ka24 starts nothing after one' -Why "Calls: $($calls.Count), where $($wantCalls.Count) are expected."
      Add-IdleTripwires
    }
  }

  # A17d and A17e (D172 K8). The keeper's passes are over while a lease release is under way: the keeper waits for it. With a second lease on
  # the host (A17d) that one is never tried and no line is written; with none (A17e) the host's line is written.
  foreach ($id in 'A17d', 'A17e') {
    if (-not (Test-Selected $id)) { continue }
    $second = $id -ceq 'A17d'
    Invoke-IdleCase $id {
      $records = @(New-IdleRecord 'a' -Project 'swimcoach')
      if ($second) { $records += New-IdleRecord 'b' -Project 'swimcoach' }
      $run = Start-HeldKeeper -Fixture {
        Write-Leases $records
        Set-StandFile 'status-all.txt' (Get-HostReport 'swimcoach' -State 'stopped')
        Set-Hang "release-$(Get-TestId 'a')"
      } -Start { param($Count) Start-CountingKeeper $Count }
      $p = $run.Process; $held = $run.Held
      Add-IdleCheck $held 'The first lease release is under way' -NoPlant 'the case''s setup' -Why "Calls recorded: $(Get-CallCount)."
      $over = Wait-Until { (Get-PassCount) -ge $run.Passes } 90 $p
      # The keeper's last pass is logged, so one that did not wait ends now: 5 seconds in which it MUST NOT.
      $ended = Wait-Until { $p.HasExited } 5
      $still = Test-StandHeld
      Add-IdleCheck ($held -and $over -and -not $ended -and $still) 'Its passes over, the keeper still runs, and so does the release' -Plants 'ka23-end-cuts-a-release' -Why "Passes logged: $(Get-PassCount) of $($run.Passes); the keeper ended: $ended; the release still runs: $still."
      Set-Go
      $code = Wait-Watch $p 60
      Add-IdleCheck ($held -and $code -eq 0) 'Once the release has ended the keeper ends with exit 0' -NoPlant 'no plant of the table changes an exit code' -Why "The exit code was $code (-999 means it did not end in time)."
      $calls = @(Read-IdleCalls)
      $wantCalls = "op status -All|cli lease release $(Get-TestId 'a') --silent-hour"
      if ($second) {
        Add-IdleCheck ((Get-CallJoin $calls) -ceq $wantCalls) 'The second lease''s release is never started' -Plants 'ka24-end-starts-more' -Why "Calls: $($calls.Count); releases: $((Get-Releases $calls).Count)."
        Add-IdleCheck ($held -and @(Read-IdleLog).Count -eq 0) 'No line is written: the host still has a lease, which the next keeper''s check finds' -Plants 'ka24-end-starts-more' -Why (Get-IdleLogReason)
      } else {
        $texts = @(Get-IdleEntries | ForEach-Object { Get-LineText $_ })
        Add-IdleCheck (($texts -join '|') -ceq "alive acted project=swimcoach platform=linux/arm64 last=$created released=1 of=1") 'The release was the host''s last, so its alive acted line is written, and no other' -Plants 'ka23-end-cuts-a-release' -Why (Get-IdleLogReason)
        Add-IdleCheck ((Get-CallJoin $calls) -ceq $wantCalls) 'No program is started after the release' -NoPlant 'the host has no other lease' -Why "Calls: $($calls.Count)."
      }
      Add-IdleTripwires
    }
  }

  # A18 (D191 I4). status -All exits 1 because one host failed. The operator prints a host's lines only once all its calls have succeeded
  # (operator.md, status -All), so the failed host has its Host line and its failure's text, and no State line; the other is reported whole,
  # and the last line counts the failed ones. The failed host is left and the other is judged.
  if (Test-Selected 'A18') { Invoke-IdleCase 'A18' {
    Write-Leases @((New-IdleRecord 'a' -Project 'alpha'), (New-IdleRecord 'b' -Project 'beta'))
    $failed = "Host      alpha (agentspace-host-alpha), ready`nagentspace: An error occurred (UnauthorizedOperation) when calling the DescribeInstances operation: A made-up refusal.`n"
    Set-StandFile 'status-all.txt' ($failed + (Get-HostReport 'beta' -State 'stopped') + "agentspace: 1 of 2 hosts failed.`n")
    Set-StandFile 'status-all.exit' "1`n"
    $p = Start-IdleKeeper 60
    $null = Wait-ForLines 2 $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $texts = @($snap.Entries | Select-Object -First 2 | ForEach-Object { Get-LineText $_ })
    $want = @('idle failed step=host host=alpha reason=The status report gives no state for the host.', "alive acted project=beta platform=linux/arm64 last=$created released=1 of=1")
    Add-IdleCheck (($texts -join '|') -ceq ($want -join '|')) 'The lines are idle failed step=host host=alpha reason=The status report gives no state for the host., then beta''s alive acted line' -Plants 'ka1-stale-kept', 'ka11-stopped-left', 'ka25-exit1-fails-whole', 'ka26-no-state-released' -Why (Get-IdleLogReason)
    $calls = @($snap.Calls)
    $rel = @(Get-Releases $calls)
    $ofBeta = "cli lease release $(Get-TestId 'b') --silent-hour"
    $reads = @($calls | Where-Object { $_.Prog -ceq 'ssh' -or (Format-Call $_) -clike 'op status -Host*' })
    Add-IdleCheck ($rel.Count -ge 1 -and @($rel | Where-Object { (Format-Call $_) -cne $ofBeta }).Count -eq 0 -and $reads.Count -eq 0) 'Beta''s lease is released and alpha''s never, with no status -Host and no ssh' -Plants 'ka1-stale-kept', 'ka11-stopped-left', 'ka25-exit1-fails-whole', 'ka26-no-state-released' -Why "Releases: $($rel.Count); reads: $($reads.Count)."
    Add-IdleTripwires
  } }

  # A19 (D191 I5). status -All exits 1 and its last line is the operator's sign-in message (operator.md, AWS failures), which ends the
  # command at once: a host reported before it is not judged either. The case names the text itself.
  if (Test-Selected 'A19') { Invoke-IdleCase 'A19' {
    Write-Leases @(New-IdleRecord 'a' -Project 'alpha')
    $signInText = "agentspace: AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry."
    Set-StandFile 'status-all.txt' ((Get-HostReport 'alpha' -State 'stopped') + "Host      beta (agentspace-host-beta), ready`n" + $signInText + "`n")
    Set-StandFile 'status-all.exit' "1`n"
    $p = Start-IdleKeeper 90
    $two = Wait-TwoChecks $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $entries = @($snap.Entries)
    $calls = @($snap.Calls)
    $all = $two -and $entries.Count -ge 2 -and @($entries | Where-Object { (Get-LineText $_) -cne 'idle failed step=status reason=status -All exited 1: the AWS sign-in has expired.' }).Count -eq 0
    Add-IdleCheck $all 'Every line is idle failed step=status reason=status -All exited 1: the AWS sign-in has expired.' -Plants 'ka27-sign-in-unread' -Why (Get-IdleLogReason)
    Add-IdleCheck ($two -and @($calls | Where-Object { (Format-Call $_) -cne 'op status -All' }).Count -eq 0) 'Only status -All runs: nothing is read or released, the stopped host reported before the message included' -Plants 'ka27-sign-in-unread' -Why "Calls: $($calls.Count); releases: $((Get-Releases $calls).Count)."
    Add-IdleTripwires
  } }

  # A20 (D191 I4). status -All exits 2 with a whole report of a stopped silent host: an exit code other than 0 or 1 fails the check whole,
  # however good the report looks.
  if (Test-Selected 'A20') { Invoke-IdleCase 'A20' {
    Write-Leases @(New-IdleRecord 'a' -Project 'alpha')
    Set-StandFile 'status-all.txt' (Get-HostReport 'alpha' -State 'stopped')
    Set-StandFile 'status-all.exit' "2`n"
    $p = Start-IdleKeeper 90
    $two = Wait-TwoChecks $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $entries = @($snap.Entries)
    $calls = @($snap.Calls)
    $all = $two -and $entries.Count -ge 2 -and @($entries | Where-Object { (Get-LineText $_) -cne 'idle failed step=status reason=status -All exited 2.' }).Count -eq 0
    Add-IdleCheck $all 'Every line is idle failed step=status reason=status -All exited 2.' -Plants 'ka15-act-on-status-fail' -Why (Get-IdleLogReason)
    Add-IdleCheck ($two -and @($calls | Where-Object { (Format-Call $_) -cne 'op status -All' }).Count -eq 0) 'Only status -All runs: nothing is read or released' -Plants 'ka15-act-on-status-fail' -Why "Calls: $($calls.Count); releases: $((Get-Releases $calls).Count)."
    Add-IdleTripwires
  } }

  # A21 (D191 I4). status -All exits 0 and gives a host no State line, as for one still being created, which has no instance recorded
  # (operator.md, status -All): the host is left with the reason that says so.
  if (Test-Selected 'A21') { Invoke-IdleCase 'A21' {
    Write-Leases @(New-IdleRecord 'a')
    Set-StandFile 'status-all.txt' "Host      p (agentspace-host-p), creating`nInstance  none recorded`nLeases    1 live`n"
    $p = Start-IdleKeeper 90
    $two = Wait-TwoChecks $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $entries = @($snap.Entries)
    $calls = @($snap.Calls)
    $all = $two -and $entries.Count -ge 2 -and @($entries | Where-Object { (Get-LineText $_) -cne 'idle failed step=host host=p reason=The status report gives no state for the host.' }).Count -eq 0
    Add-IdleCheck $all 'Every line is idle failed step=host host=p reason=The status report gives no state for the host.' -Plants 'ka26-no-state-released' -Why (Get-IdleLogReason)
    Add-IdleCheck ($two -and @($calls | Where-Object { (Format-Call $_) -cne 'op status -All' }).Count -eq 0) 'Only status -All runs: nothing is read or released' -Plants 'ka26-no-state-released' -Why "Calls: $($calls.Count); releases: $((Get-Releases $calls).Count)."
    Add-IdleTripwires
  } }

  # A22 (D191 I4). status -All exits 1 and names one of two stale hosts: the named one is judged, and the other is left as at an exit of 0.
  if (Test-Selected 'A22') { Invoke-IdleCase 'A22' {
    Write-Leases @((New-IdleRecord 'a' -Project 'alpha'), (New-IdleRecord 'b' -Project 'beta'))
    Set-StandFile 'status-all.txt' ((Get-HostReport 'beta' -State 'stopped') + "agentspace: 1 of 2 hosts failed.`n")
    Set-StandFile 'status-all.exit' "1`n"
    $p = Start-IdleKeeper 60
    $null = Wait-ForLines 2 $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $texts = @($snap.Entries | Select-Object -First 2 | ForEach-Object { Get-LineText $_ })
    $want = @('idle failed step=host host=alpha reason=The host is not in the status report.', "alive acted project=beta platform=linux/arm64 last=$created released=1 of=1")
    Add-IdleCheck (($texts -join '|') -ceq ($want -join '|')) 'The lines are idle failed step=host host=alpha reason=The host is not in the status report., then beta''s alive acted line' -Plants 'ka1-stale-kept', 'ka11-stopped-left', 'ka25-exit1-fails-whole' -Why (Get-IdleLogReason)
    $calls = @($snap.Calls)
    $rel = @(Get-Releases $calls)
    $ofBeta = "cli lease release $(Get-TestId 'b') --silent-hour"
    $reads = @($calls | Where-Object { $_.Prog -ceq 'ssh' -or (Format-Call $_) -clike 'op status -Host*' })
    Add-IdleCheck ($rel.Count -ge 1 -and @($rel | Where-Object { (Format-Call $_) -cne $ofBeta }).Count -eq 0 -and $reads.Count -eq 0) 'Beta''s lease is released and alpha''s never, with no status -Host and no ssh' -Plants 'ka1-stale-kept', 'ka11-stopped-left', 'ka25-exit1-fails-whole' -Why "Releases: $($rel.Count); reads: $($reads.Count)."
    Add-IdleTripwires
  } }

  # A23 (D130 pin I9). ssh exits 0 and prints a stale time line with no read-ok line, as a read cut short does: the host is left.
  if (Test-Selected 'A23') { Invoke-IdleCase 'A23' {
    $base = Get-WholeNow
    Write-Leases @(New-IdleRecord 'a')
    Set-StandFile 'ssh-agentspace-host.p.out' ('"timestamp":"' + (Format-IdleStamp $base.AddHours(-2)) + '"' + "`n")
    $p = Start-IdleKeeper 90
    $two = Wait-TwoChecks $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $entries = @($snap.Entries)
    $calls = @($snap.Calls)
    $all = $two -and $entries.Count -ge 2 -and @($entries | Where-Object { (Get-LineText $_) -cne 'idle failed step=host host=p reason=The read gave no read-ok line.' }).Count -eq 0
    Add-IdleCheck $all 'Every line is idle failed step=host host=p reason=The read gave no read-ok line.' -Plants 'ka7-unreadable-released', 'ka35-no-read-ok-taken' -Why (Get-IdleLogReason)
    Add-IdleCheck ($two -and (Test-ReadTriples $calls)) 'Each check runs status -All, status -Host p -Quiet and ssh, and nothing else: no release' -Plants 'ka7-unreadable-released', 'ka35-no-read-ok-taken' -Why "Calls: $($calls.Count); releases: $((Get-Releases $calls).Count)."
    Add-IdleTripwires
  } }
} finally {
  try {
    Restore-CaseEnvironment
    Stop-RunProcesses
    $leftBehind = @(Get-RunProcesses).Count
  } finally {
    # The run's folder goes whatever the steps above threw, and a throw from them still fails the file after it.
    Remove-KeeperRunHome
  }
}

$script:caseId = 'run'
if ($leftBehind -eq 0) { Write-ConformanceResult -Name 'keeper.md#checking-the-keeper: The run leaves no process behind (no plant: the cleanup is the harness''s)' -Status PASS }
else { Write-ConformanceResult -Name 'keeper.md#checking-the-keeper: The run leaves no process behind (no plant: the cleanup is the harness''s)' -Status FAIL -Reason "$leftBehind process(es) of this run were still running after the cleanup." }
# The count line of D144 C11 (keeper-common.ps1, Write-CaseLeftoverCount), once, before the summary line.
Write-CaseLeftoverCount
Exit-ConformanceRun
