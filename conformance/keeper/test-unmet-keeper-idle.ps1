#Requires -Version 7
# A conformance check under D34: it drives the keeper only as a separate process, through what docs/keeper.md and docs/state.md document, with stand-ins for the operator, the lease CLI and ssh (programs outside agentspace). See docs/conformance.md.
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# THE IDLE BACKSTOP (v1.0-T03, docs/keeper.md, "The idle backstop": "Terry's input", "A running host's input", "The threshold",
# "When it runs", "A check", "What a check changes", "Its programs", "Its log", "Its arguments" and "Its conformance cases", cases I1 to
# I26 as the architect's ruling R2 scopes them, written by E1.0-T03-S01, card #0297; D130; I27 to I29 from the architect's rulings R4, R5 and
# R6 of v1.0-T03, and I30 from its ruling R8; I31 and the default of I3 and I21 from E1.1-T02-S01, card #0341, D137; I32 from D138's ruling L1, E1.2-T01-S01, card #0346; I33 to I39 from D138's
# rulings R4, R5 and R6, E1.2-T03-S04, card #0353, the resident lease the backstop leaves). A keeper reads Terry's input from the
# laptop's transcripts and from each running host, and when he has typed nothing for -IdleSeconds (28800 by default since D137, 7200 before), and no running
# turn's cap holds the deadline off, it warns, and no sooner than -IdleWarnSeconds later releases every live lease and runs
# `down -All -Quiet`. Each result is one line of <state>\idle.log. It checks behavior that a keeper before #0297 does not have, so it is
# expected to FAIL against such a keeper.
#
# Each case runs against the program that AGENTSPACE_KEEPER_CMD names (or its default, through the harness) with the keeper's own
# arguments unchanged: <program> -SshExe <stub> -Watch -IntervalSeconds 1 -MaxPasses <n> -IdleIntervalSeconds 2 -IdleWarnSeconds 2
# (-IdleWarnSeconds 30 in I3, I28 and I29) and -IdleSeconds 7200, which every case but I3, I21 and I31 passes so that its times (input 3
# hours ago, a turn's cap of 3.5 hours) stay built on 2 hours whatever the default is (D137 moved the default to 28800). I3, I21 and I31
# pass no -IdleSeconds, so each runs the default. Each runs with a throwaway USERPROFILE and state folder, and no host registry, so no holder is started and
# the keeper's passes do nothing. The three seams, AGENTSPACE_IDLE_OPERATOR_CMD, AGENTSPACE_IDLE_LEASE_CMD and AGENTSPACE_IDLE_SSH_CMD,
# name the stand-ins idle-operator-stub.cmd, idle-lease-stub.cmd and idle-ssh-stub.cmd, copied into the case's home. Each prints to the
# stream the real program prints to (the operator's report and stop lines to stderr, the lease CLI's document to stdout, ssh's remote
# output to stdout), records the time and the raw argument text of each call to a file of its own beside it (op-calls.txt, lease-calls.txt,
# ssh-calls.txt) and to order.txt, which the three share, and exits with the code the case scripted in a file beside it. The case reads
# each call's arguments from the raw text with the argument rules of the C runtime, so a check asserts the program and every argument, never
# the quoting (keeper.md, "Its programs"). keeper-common.ps1 also names tripwires for aws, ssh and scp; every case asserts that each was
# started 0 times, and the run prints the totals at its end. A seam stand-in's own times are the system's local times of day; a log time is
# UTC, and the case converts it, with the zone read from the system.
#
# The transcripts are the case's own, under <home>\.claude\projects\<x>\<y>.jsonl, with the mark `"origin":{"kind":"human"}` and times
# relative to the real clock, and each file's last write time set by the case inside the window (keeper.md, "Terry's input"). Turns are
# the case's own copy, <state>\milestones\agentspace.json. No real transcript, host registry or program is read.
#
# Cases (one result line per check, each named `keeper.md#the-idle-backstop (I<n>): <text> (plant <id>-<name>)`, or `(no plant: <why>)`):
#   I1  Input 30 minutes ago, a ready lease: no line, and no stand-in started (the gate).
#   I2  Input 3 hours ago; a ready, a pending and a released lease; no host running: a warning, then at least W later the ready and
#       the pending lease released in the file's order, then down -All -Quiet once, after the last release; then the acted line.
#   I3  Input inside the warning window of the default threshold, 8 hours (W is 30 seconds here): one warning with last= and acts=; no
#       release, no down.
#   I5  Input past T at the first check: a warning first, and the first release no sooner than W after it.
#   I6  Newer lines that are not Terry's, and an older one with the mark, older than T: the backstop acts on the older one.
#   I7  Laptop input old; host p running; ssh answers a recent time: no line; status -Host p -Quiet before ssh; ssh's exact arguments.
#   I8  As I7, but ssh exits 255: idle failed step=host host=p; nothing released or stopped.
#   I10 status -All exits 1: idle failed step=status; nothing released or stopped.
#   I11 A transcript in the window held open sharing nothing: idle failed step=laptop; no stand-in started.
#   I12 No <home>\.claude\projects folder: idle failed step=laptop reason=The folder does not exist.; no stand-in started.
#   I13 Due to act; the first release exits 1: idle failed step=release; no further release, no down.
#   I14 Due to act; a release exits 3: it counts as released, and down runs.
#   I15 No live lease, input old: no line, no stand-in started.
#   I16 A running turn (started 1 hour ago, cap 3.5 hours), input 3 hours ago: no warning and no act.
#   I17 A turn started 4 hours ago, cap 3.5 hours (its cap is spent), input 3 hours ago: a warning, then an act.
#   I18 A release milestone (vX.Y, cap 40 hours, started 1 hour ago), input old: the backstop acts.
#   I19 Two running turns: the later end decides.
#   I20 A milestones copy that is not JSON: idle failed step=turns; nothing released or stopped.
#   I21 No milestones folder, input 8.5 hours ago, no -IdleSeconds: the 8 hours of the default apply, and the backstop acts.
#   I22 An unterminated last line holding a newer mark: ignored, and the backstop acts on the older input.
#   I23 A one-pass run, input old, a lease: no line, no stand-in started.
#   I24 -IdleSeconds 5 without -Watch, and -Watch -IdleSeconds 0: the two usage errors, exit 2, nothing logged (I24a and I24b).
#   I25 Every idle.log line of I2, I3 and I8 matches its pinned form and holds no lease ID, alias or path.
#   I26 status -All says host p.windows-amd64 is running: idle failed step=host host=p.windows-amd64; no ssh to it; nothing released.
#   I27 idle.log held open sharing nothing by the case's own handle, input old, a live lease: no release and no down across several
#       checks (R4: a dropped warning line is no warning, and a keeper that can never write idle.log never acts).
#   I28 A running turn extends the deadline, a warning is written, then the turn's milestone is removed from <state>\milestones\agentspace.json
#       so the deadline moves earlier: no release before the warning's acts=, and the act at or after it (R5; W is 30 seconds here).
#   I29 A warning, every lease then released by hand, a check with no live lease, then a new live lease with the input still old: a second
#       warning before any act, and no release at the first warning's acts= (R6: a check that finds no live lease forgets the warning).
#   I30 A junction under <home>\.claude\projects, made by the case with New-Item -ItemType Junction and pointing at another folder inside the
#       case's home, input old, a live lease: idle failed step=laptop reason=A link was found.; no release, no down, no stand-in started
#       (R8: a link is never followed and never skipped). The case removes the junction itself.
#   I31 No -IdleSeconds, input 7.5 hours ago (past the old 2 hours, inside the 8 of D137), a ready lease: no line, and no stand-in
#       started; the control, -IdleSeconds 7200 over the same fixture, warns.
#   I32 <home>\.claude itself a junction, made by the case with New-Item -ItemType Junction and pointing at another folder inside the case's
#       home that holds projects\proj-x with input old, a live lease: idle failed step=laptop reason=A link was found.; no release, no
#       down, no stand-in started (L1 of D138, #0319: a linked .claude is never read through). The case removes the junction itself.
#   I33 A resident and a plain lease, on two running hosts (swimcoach holds the resident one, itin the plain one), input 3 hours ago, no
#       -ResidentSeconds: warning resident=1; the plain lease released and the resident one kept; one `down -Host itin -Platform linux/arm64
#       -Quiet`, no `down -All`, the resident lease's host left running; every release before the down; acted ... resident=1; no ID or alias
#       in any line (R4, R6; the resident cap's default holds a 3-hour input).
#   I34 Three running hosts in status -All's order, zeta, swimcoach, alpha; a resident and a plain lease on swimcoach, a plain lease on zeta, none on
#       alpha: the two plain leases released in the file's order; `down -Host` for zeta, then alpha, in that order, and none for swimcoach (R4: the
#       registry's order; a host that holds a plain lease or none is stopped, a host that also holds a resident lease is not).
#   I35 No live resident lease: a released resident record, a ready resident record that expired an hour ago, and a live plain lease: that lease
#       released, then `down -All -Quiet` once and no `down -Host`; both lines say resident=0 (R4).
#   I36 A resident lease on swimcoach's linux/amd64 host (not running) and a plain one on its linux/arm64 host (running): the plain lease released;
#       `down -Host swimcoach -Platform linux/arm64 -Quiet` once, since a host is held by its project and platform; no `down -All` (R4: platform passing).
#   I37 -ResidentSeconds 9000, input 3 hours ago (past it, and past -IdleSeconds): a resident and a plain lease: warning resident=0; at least W
#       later both released in the file's order; `down -All -Quiet` once after the last release; acted released=2 resident=0 (R5, R6).
#   I38 -ResidentSeconds 7199 under -IdleSeconds 7200: the usage error, exit 2, nothing logged (I38a); -ResidentSeconds 7200: accepted, a keeper
#       that runs its passes and exits 0 (I38b) (R5: at least -IdleSeconds).
#   I39 Two resident leases, on two running hosts, a plain one, and a third running host with no lease: every warning and acted line says resident=2,
#       and none holds a lease ID, an alias or a path (R6).
# Carded for later (R2): I4, one warning across several checks of one deadline, and I9, a host whose read gives no read-ok line.
# Not covered (R5): the check at which the resident cap passes after the plain lease was released and the resident one kept (a second warning
# and a second act within one run), and the window of the transcripts for a cap past T; the keeper crate's own tests hold them.
#
# Controls: a case that shows that nothing happened (I1, I15, I16, I23, I27) is followed by a control, a second keeper over the same fixture
# changed so that a warning is due (for I27, with idle.log released by the case's handle), which shows the keeper was checking. A control
# is named (no plant: control) and proves nothing about a plant; it only stops a case that shows nothing from passing when no check ever ran.
#
# Timing: every wait is on what a case checks for, with a deadline, never a fixed sleep. A case that shows that nothing happened lets its
# keeper end by -MaxPasses, at least three checks (a check is due every 2 seconds). Log times are whole seconds, so a difference of two of
# them is at least the true gap less one second at most; every lower bound below is therefore asserted against the line's truncated
# second, which makes it a bound the keeper keeps (the keeper's own clock is only ever later). The one wait that is not on something the
# case checks for is I29's: a check that finds no live lease writes no line and starts no program, so nothing shows that one ran, and the
# case waits 10 seconds, five check intervals, with the keeper still running, before it adds the new lease.
#
# Gaps: the parts of keeper.md's rows that no line of this file asserts, each with its reason.
#   - "Its programs": the five bounds, the kill of a program's whole tree at its bound, a .cmd run through cmd.exe, the working folder, the
#     empty standard input, the hidden window and the panic's catch are the keeper crate's own tests (keeper.md, "Its programs": through its
#     IdleRunner seam). No stand-in here waits past a bound. The stand-ins are .cmd files, so every call here goes through cmd.exe.
#   - "A running host's input", steps 1 to 3 of an unreadable host: only the exit 255 of ssh (I8), a Windows host (I26) and the `step=host`
#     line are asserted. status -Host's own failure, an ssh past its bound, a missing read-ok (I9, carded) and a line that is not a time are
#     the crate's own tests.
#   - "The threshold", the effective threshold's longer window (a running turn's cap past T), and "The milestones copies" other than a copy
#     that is not JSON (I20): a missing cap, a start with no Z, a folder that cannot be listed and a copy that cannot be read are the crate's
#     own tests.
#   - "A check", a lease made after step 1, an act forgetting its warning (I29 shows the forgetting after a check with no live lease, never
#     after an act), a warning that lapses when the deadline moves later (R5), and "What a check changes": no host's state, no exit code.
#     The exit code of each keeper that ends by itself is asserted 0; nothing else of a pass is.
#   - "Terry's input", the mark's bytes inside a JSON string: I6 holds one line with the escaped copy, which only the mark rule can tell
#     from a real one. Byte order marks and case of the file extension are the crate's own tests. Of the links, a junction to a folder is
#     I30, and a junction at <home>\.claude itself is I32; a symbolic link, to a folder or a file, is the crate's own tests.
#   - "Its log": the five tries of a locked log, and the dropped line of an acted or a failed line; the line forms are asserted, the bytes
#     (no BOM, one LF) are not. I27 shows only what a dropped warning line causes, no act.
#   - Every reason of keeper.md's table that a case does not bring about: leases, an unfound seam program, a missing SystemRoot,
#     a program that cannot be started, and a panic.
#   - "A check", step 10, a `down -Host` of the plain act that fails, and the downs that still follow it (D138 R5, ruled for #0353):
#     idle-operator-stub.cmd answers every down with the one exit in down.exit, so no case can fail one host's down alone
#     without new stand-in machinery, and the warning that is forgotten after it once every plain release has succeeded (D138 R4,
#     ruled for #0353). They are the keeper crate's own tests.
#
# THE PLANT TABLE. Each plant is one edit to the keeper's source, made in a copy of the tree (a `git archive` of the head, under
# target\<role>\planted-*), never in a worktree. Each plant's edit text MUST be found once in the file it names, and its verdict is read
# with scripts\plant-verdict.ps1 -Plant <id>. A result line carries the ids of the plants it MUST fail on, in the form that script reads,
# and a result no plant of the table can fail says (no plant: <why>); a plant never reaches a line that does not carry its id, though it
# may fail one as collateral. The rule is the line of crates/agentspace-keeper/src/idle.rs that the plant breaks, unless the table names
# another file; the cases are the results that carry the id. Each tag is under 32 characters. ki05 and ki10 belong to I4 and I9, which
# are carded for later.
#
#   id                    The edit (old text, then new)
#   ki01-no-gate          check, step 5: `now < lower.saturating_sub(w_ms).saturating_sub(i_ms)` becomes `false`. The gate ends a check
#                         before any program when no warning can fall due before the next. Results: I1 and I16 (no stand-in started)
#                         and I19 (no stand-in before the later end less W and I).
#   ki02-skip-pending     live_ids: `"pending" => true,` becomes `"pending" => false,`. A pending lease is live. Results: I2 (the
#                         releases, the acted line).
#   ki03-down-first       act: the block `let reason = match self.setup.program(&self.setup.operator) { ... };` moves above
#                         `let mut released = 0;`. Releases come before down -All. Results: I2 (down once, after the last release).
#   ki04-no-warning       check, step 9: `let written = self.log_at(at, &warning_text(last, acts));` becomes `let written = true;`. The
#                         warning is written. Results: I2 (the first line, the second), I3 (the one line, its form), I5, I6, I17,
#                         I18, I22 (each: the warning, the acted line after it), I28 (the first line) and I29 (the three lines in order).
#   ki06-act-unwarned     check, step 9: after `state.warning = Some(Warning { ... });` the statement `let _ = self.act(&live, last);` is
#                         added. The act comes no sooner than W after the warning. Results: I2 and I5 (the first release at least W
#                         after the warning line's second) and I3 (no release, no down).
#   ki07-any-entry        latest_in: `if find(&line, MARK, 0).is_some()` and its `&&` are removed, so that `if let Some(t) =
#                         latest_timestamp(&line)` alone decides. Only the mark counts. Results: I6 (the warning's last=, the acted line).
#   ki08-hosts-ignored    read_hosts: `.filter(|h| h.running)` becomes `.filter(|_| false)`. A running host is read. Results: I7 (all four).
#   ki09-act-on-ssh-fail  read_hosts: `Ok(r) if r.exit == 0 => match parse_remote(&r.stdout) {` becomes `Ok(r) => match
#                         parse_remote(&r.stdout) {`. ssh's exit is read. Results: I8 (the failed lines; no release, no down).
#   ki11-act-on-status-fail check, step 6: `Ok(r) if r.exit == 0 => parse_status_all(&r.stderr),` becomes `Ok(r) =>
#                         parse_status_all(&r.stderr),`. status -All's exit is read. Results: I10 (both).
#   ki12-skip-locked-file read_laptop: `let file = open_shared(&entry.path()).map_err(unreadable)?;` becomes `let Ok(file) =
#                         open_shared(&entry.path()) else { continue };`. A transcript that cannot be read fails the check. Results:
#                         I11 (both).
#   ki13-missing-is-idle  read_laptop: `return Err("The folder does not exist.".to_string());` becomes `return Ok(None);`. A missing
#                         folder fails the check. Results: I12 (both).
#   ki14-down-after-fail  act: in the arm that writes `format!("lease release exited {}.", r.exit)`, `return false;` becomes `break;`.
#                         A failed release ends the act with no down. Results: I13 (no acted line, no down).
#   ki15-exit3-fails      act: `Ok(r) if r.exit == 0 || r.exit == 3 => released += 1,` becomes `Ok(r) if r.exit == 0 => released += 1,`.
#                         Exit 3, a lease gone, counts as released. Results: I14 (all three).
#   ki16-act-no-leases    check, step 3: `if live.is_empty() {` becomes `if false {`. With no live lease the check ends. Results: I15
#                         (no line, no stand-in).
#   ki17-ignore-turns     check, step 2: `Ok(t) => t,` becomes `Ok(_) => Vec::<Turn>::new(),`. A running turn holds the deadline off. Results:
#                         I16 (both) and I19 (all three).
#   ki18-cap-never-spent  check, step 3: `.filter(|t| t.start_ms <= now && now < t.end_ms)` becomes `.filter(|t| t.start_ms <= now)`. A
#                         turn counts only before its end. Counted after its end it lengthens the transcripts' window, and the file
#                         that window newly reaches holds a recent input (I17's second file). Results: I17 (both).
#   ki19-release-is-turn  turns_of: `if !is_turn_name(name) {` becomes `if false {`. A release milestone is not a turn. Results: I18
#                         (both).
#   ki20-first-turn-wins  check, step 3: `let turn_end = running.iter().map(|t| t.end_ms).max();` becomes `...min();`. The later turn end
#                         decides. Results: I19 (all three).
#   ki21-turns-fallback   check, step 2: the arm `Err(reason) => { self.failed(Step::Turns, None, &reason); return; }` becomes
#                         `Err(_) => Vec::new(),`. A copy that is not valid fails the check. Results: I20 (both). I21 never reaches it:
#                         its missing folder is read_turns's `Ok(Vec::new())`.
#   ki22-partial-line     latest_in: `if n == 0 || line.last() != Some(&b'\n') {` becomes `if n == 0 {`. A last line with no line feed is a
#                         write in flight. Results: I22 (both).
#   ki23-one-pass-checks  crates/agentspace-keeper/src/front.rs, not idle.rs (a one-pass run never reaches that module): before
#                         `let ctx = PassContext {` a statement is added that builds an `IdleSetup` as the -Watch branch does, and calls
#                         `crate::idle::check(...)` once, with the defaults and an `IdleState::default()`. A one-pass run never
#                         checks. Results: I23 (no line, no stand-in).
#   ki24-idle-not-watch   crates/agentspace-keeper/src/args.rs: `for name in &NAMES[Name::IntervalSeconds.index()..] {` becomes
#                         `for name in &NAMES[Name::IntervalSeconds.index()..Name::IdleSeconds.index()] {`. The idle numbers are checked
#                         like the others. Results: I24a (the exit, the three lines) and I24b (the exit, the three lines, nothing logged).
#   ki25-id-in-acted      act: `let _ = self.log(&acted_text(last, released, live.len(), 0));` becomes `let _ = self.log(&format!("{} id={}",
#                         acted_text(last, released, live.len(), 0), live[0]));`. No line carries a lease ID. Results: I25 (both).
#   ki26-windows-host-read read_hosts: `if host.platform.is_some() {` becomes `if false {`. A running host off linux/arm64 is
#                         unreadable. Results: I26 (the failed lines; no ssh, no status -Host).
#   ki27-act-on-dropped-warn  check, step 9: `if written {` becomes `if written || true {`. A warning whose line was dropped is no warning, so a
#                         keeper that cannot write idle.log never acts (R4 of v1.0-T03). Results: I27 (no release, no down).
#   ki28-act-before-acts  check, step 10: `if now < deadline.max(warned.acts_ms) {` becomes `if now < deadline {`. The act waits for the
#                         warning's acts=, a deadline that moved earlier included (R5 of v1.0-T03). Results: I28 (the first release, the
#                         down and the acted line, each at or after acts=).
#   ki29-warn-outlives-leases  check, step 3: in the block `if live.is_empty() {`, the statement `state.warning = None;` is removed, so the
#                         block is `return;` alone. A check that finds no live lease forgets the warning (R6 of v1.0-T03). Results: I29
#                         (the three lines in order; no release before the second warning's acts=; none at the first's).
#   ki30-acts-without-w   check, step 9: `let acts = up_to_second(deadline.max(at.saturating_add(w_ms)));` becomes `let acts =
#                         up_to_second(deadline.max(at));`. A warning's acts= is at least W after its line (R8 of v1.0-T03). Results: I3
#                         (the line's form, its acts= at least W after it).
#   ki32-default-two-hours  crates/agentspace-keeper/src/args.rs, not idle.rs: in `impl Default for WatchOptions`, `idle_seconds: 28800,`
#                         becomes `idle_seconds: 7200,`. The default threshold is 8 hours (D137). The file's other `idle_seconds: 28800,`,
#                         a test's, is left. Results: I3 (the line's form) and I31 (both). I21 holds the default's upper side, which
#                         the plant does not move.
#   ki31-link-skipped     read_laptop: `return Err(LINK_FOUND.to_string());` becomes `continue;`. A link under <home>\.claude\projects fails
#                         the check (R8 of v1.0-T03). Results: I30 (the failed lines; no release, no down; no stand-in started).
#   ki33-claude-followed  read_laptop: `if is_link(&claude).map_err(listed)? {` becomes `if false {`. A <home>\.claude that is itself a link
#                         fails the check (L1 of D138). Results: I32 (the failed lines; no release, no down; no stand-in started).
#
# The plants of the resident cases (E1.2-T03-S04, #0353; D138 R4 to R6), pinned against the crate at 43432a4 and re-pinned against the plain act of
# D138 R5, ruled for #0353 (a failed `down -Host` does not stop the others), which changed ki48. Each one is the fault, in the rule it
# breaks; where an edit spans lines, the lines are joined with ` / ` below, each with the file's own indentation, and docs/conformance.md ("The edits
# of ki34 to ki50, exactly") gives every edit line by line. Each old text is found once in the file it names. All are in idle.rs but ki42 to ki44.
#   ki34-resident-released  act_plain: `let plain: Vec<&Live> = live.iter().filter(|l| !l.resident).collect();` becomes `let plain: Vec<&Live> =
#                         live.iter().collect();`. The act releases no resident lease while the cap holds. Results: I33 (the release; the acted
#                         line), I34, I36 and I39.
#   ki35-down-all-with-resident  act_plain: before `let _ = self.log(&acted_text(` / `last,` / `released,` / `plain.len(),` the statement `if
#                         !self.down(&["down", "-All", "-Quiet"], "down -All") { return false; }` is added. `down -All` is not run while a
#                         resident lease is live. Results: I33, I34, I36 and I39 (the downs).
#   ki36-resident-host-stopped  act_plain: `.filter(|h| h.running && !kept.contains(&h.name.as_str()))` becomes `.filter(|h| h.running)` (`kept` is then
#                         unused, a warning only). A host that holds a live resident lease is stopped. Results: I33, I34 and I39.
#   ki37-hosts-sorted     act_plain: `for host in hosts` / `.iter()` / `.filter(|h| h.running && !kept.contains(&h.name.as_str()))` / `{` becomes
#                         a `let mut ordered: Vec<&ReportedHost>` of the same filter, `.collect()`ed, `ordered.sort_by(|a, b| a.name.cmp(&b.name));`
#                         and `for host in ordered {`. The hosts are stopped by name, not in status -All's order. Results: I34 (zeta, then alpha).
#   ki38-resident-any-state  live_leases: `.filter(|r| match r.state.as_str() {` becomes `.filter(|r| r.resident || match r.state.as_str() {`. A
#                         resident record counts as live in any state and past its expiry. Results: I35 (`down -All`; `resident=0`).
#   ki39-down-no-platform act_plain: in the `down -Host` arguments `"-Platform",` / `platform.as_str(),` / `"-Quiet",` becomes `"-Quiet",` (`platform`
#                         is then unused, a warning only). `down -Host` does not name the host's platform. Results: I33, I34, I36 and I39.
#   ki40-host-by-project  live_leases: `host: agentspace_hosts::HostKey::new(r.project.as_str(), r.platform.as_str())` / `.host_name(),` becomes `host:
#                         r.project.clone(),`. A host is held by its project alone. Results: I36.
#   ki41-no-resident-cap  check, step 8: `if plains > 0 && now < cap.saturating_sub(w_ms) {` becomes `if plains > 0 {`. The cap never turns the act
#                         plain into the whole. Results: I37 (the warning; both releases; `down -All`; the acted line).
#   ki42-resident-cap-low-default  args.rs, `impl Default for WatchOptions`: `resident_seconds: 86400,` becomes `resident_seconds: 7200,` (found once with
#                         its lines `idle_warn_seconds: 900,` before it and `}` / `}` / `}` after it; a test's `resident_seconds: 86400,` is left).
#                         Results: I33 (the resident lease is released).
#   ki43-resident-below-idle-ok  args.rs, check 4: `if options.resident_seconds < options.idle_seconds {` / `return Err("-ResidentSeconds is less than
#                         -IdleSeconds.".to_string());` / `}` is removed. Results: I38a (the exit; the three lines; nothing logged).
#   ki44-resident-equal-refused  args.rs: `if options.resident_seconds < options.idle_seconds {` becomes `if options.resident_seconds <=
#                         options.idle_seconds {`. Equal values are refused. Results: I38b (the exit).
#   ki45-resident-count-zero  check, step 8: `Act::Plain => residents,` becomes `Act::Plain => 0,`; and act_plain, the acted line: `live.len() -
#                         plain.len(),` becomes `0,`. Both lines of a plain act count 0. Results: I33, I34, I36 and I39.
#   ki46-id-in-resident-line  act_plain: the statement `let _ = self.log(&acted_text(` ... `));` becomes `let text = acted_text(last, released,
#                         plain.len(), 0, live.len() - plain.len());`, `let id = live.iter().find(|l| l.resident).map_or("", |l| l.id.as_str());`
#                         and `let _ = self.log(&format!("{text} id={id}"));`. The acted line carries a resident lease's ID. Results: I33 and I39.
#   ki47-resident-n-past-cap  check, step 8: `Act::Whole => 0,` becomes `Act::Whole => residents,`; and act_whole: `let _ =
#                         self.log(&acted_text(last, released, all.len(), 0, 0));` becomes the same with a `let kept = live.iter().filter(|l|
#                         l.resident).count();` before it and `kept` for the last 0. Past the cap the lines count the resident leases. Results: I37.
#   ki48-down-hosts-first act_plain: `let Some(released) = self.release(&plain) else {` / `return false;` / `};` moves below the `for host in
#                         hosts` loop of `down -Host`, to just above `if let Some(why) = first_failure {`. Releases come after the downs.
#                         Results: I33 (every release before the first down).
#   ki49-cap-acts-unwarned  check, step 9: after `state.warning = Some(Warning {` ... `act,` / `});` the statement `if residents > 0 && act ==
#                         Act::Whole { let _ = self.act_whole(&live, last); }` is added. Past the cap the act is made in the warning's check.
#                         Results: I37 (the first release at least W after the warning).
#   ki50-resident-counts-all  check, step 8: `Act::Plain => residents,` / `Act::Whole => 0,` becomes `Act::Plain => live.len(),` / `Act::Whole =>
#                         live.len(),`; and act_plain, the acted line: `live.len() - plain.len(),` becomes `live.len(),`. The lines count every live
#                         lease. Results: I2 (the warning), I33, I34, I36 and I39.
#
# What it touches: the same as test-keeper.ps1 (conformance/keeper/keeper-common.ps1): a throwaway folder per case under $env:TEMP, the
# harness's child environment for it on every process, and only processes this run started, each stopped by a checked PID. The real
# %USERPROFILE%\.agentspace, ~/.ssh, ssh.exe, the keeper task, the real Claude transcripts and the box are never read, written, listed or
# hashed, and no AWS call is made. Every write and delete goes through Assert-ConformancePath at the call. The case holding a transcript open
# is found and released by its own handle. A check reports a mismatch by name or count, never by the value of a variable it captured.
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
# The resident count at the end of an idle warning line and of an idle acted line (D138 R6): ` resident=<n>`, after acts= and after down=. This is the
# one place the cases assume the text and the position, and a keeper whose line differs is met by changing this one pattern.
$residentRx = ' resident=(\d+)'
# An `idle failed` line carries no count: R6 names the warning and the acted line alone.

# -Case is a wildcard on a case's ID, and it also selects the lettered parts of a case: -Case I24 selects I24a and I24b, and -Case I1
# selects I1 alone, never I10 to I19.
function Test-Selected([string]$Id) { $Id -like $Case -or $Id -like "$Case[a-z]" }

# A message without the real profile's path or this run's folder: an error's text is masked like output.
function Format-Masked([string]$Text) {
  $t = $Text.Replace($script:temp, '<run>')
  ConvertTo-ConformanceMasked $t
}

# One result, named for the spec section and the case it enforces: keeper.md#the-idle-backstop (I<n>): <text> (plant <id>-<name>), or
# (plants <id>-<name>, <id>-<name>), or (no plant: <why>) for a check that no plant of the table can fail.
function Add-IdleCheck([bool]$Ok, [string]$Text, [string[]]$Plants = @(), [string]$NoPlant = '', [string]$Why = '') {
  $tag = if ($Plants.Count -eq 1) { "(plant $($Plants[0]))" } elseif ($Plants.Count -gt 1) { "(plants $($Plants -join ', '))" } else { "(no plant: $NoPlant)" }
  $name = "$($script:spec) ($($script:caseId)): $Text $tag"
  if ($Ok) { Write-ConformanceResult -Name $name -Status PASS; return }
  if (-not $Why) { $Why = 'The check did not hold.' }
  Write-ConformanceResult -Name $name -Status FAIL -Reason (Format-Masked $Why)
}

# ---- Times ----

function Format-IdleTime([DateTime]$T) { $T.ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", $ci) }
function Format-IdleStamp([DateTime]$T) { $T.ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'", $ci) }
function ConvertFrom-IdleTime([string]$Text) {
  [DateTime]::ParseExact($Text, "yyyy-MM-dd'T'HH:mm:ss'Z'", $ci, [Globalization.DateTimeStyles]::AdjustToUniversal -bor [Globalization.DateTimeStyles]::AssumeUniversal)
}
# The current second, whole.
function Get-WholeNow { $n = [DateTime]::UtcNow; [DateTime]::new($n.Ticks - ($n.Ticks % 10000000), [DateTimeKind]::Utc) }
# A UTC time as the local time of day in seconds, the zone read from the system when called: the stand-ins record %TIME%.
function Get-LocalSeconds([DateTime]$Utc) { $Utc.ToLocalTime().TimeOfDay.TotalSeconds }
function Get-GapSeconds([double]$Later, [double]$Earlier) {
  $d = $Later - $Earlier
  if ($d -lt -43200) { $d += 86400 } elseif ($d -gt 43200) { $d -= 86400 }
  $d
}

# ---- The stand-ins ----

# Copies the three stand-ins into the case's home, names them through the three seams, and writes the answer the cases share: a status -All
# report with one host that is stopped. Each seam MUST name a file that exists.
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
  Set-StandFile 'status-all.txt' (Get-HostReport 'p' -Stopped)
}

function Set-StandFile([string]$Name, [string]$Text) {
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:stand.Dir $Name)), $Text, [Text.UTF8Encoding]::new($false))
}

# What status -All prints to stderr for one host (operator.md, status -All): the Host line, the five lines and the Leases line. A host off
# linux/arm64 is named <project>.<os>-<arch> and has a Platform line after its Host line.
function Get-HostReport([string]$Project, [switch]$Stopped, [string]$Platform = '') {
  $name = if ($Platform) { "$Project.$($Platform -replace '/', '-')" } else { $Project }
  $lines = @("Host      $name (agentspace-host-$Project), ready")
  if ($Platform) { $lines += "Platform  $Platform" }
  $lines += @('Instance  standin', $(if ($Stopped) { 'State     stopped' } else { 'State     running' }), 'Type      standin', 'Disk      standin', 'SSM       -', 'Leases    0 live')
  ($lines -join "`n") + "`n"
}

function Set-ReleaseExit([string]$Letter, [int]$Code) { Set-StandFile "release-$(Get-TestId $Letter).exit" "$Code`n" }

# ---- Fixtures ----

function New-IdlePending([string]$Letter) {
  [ordered]@{
    id = Get-TestId $Letter; project = 'swimcoach'; state = 'pending'; platform = 'linux/arm64'; profile = 'agent-linux'
    size = 'm'; ttl_seconds = 28800; created_at = $created
  }
}

# A lease record for the resident cases: ready (live until $Expires), or released. -Resident adds exactly `"resident": true` after `size` and nothing
# else (docs/state.md, What a resident lease adds), and a resident lease is size xs with a 24-hour ttl; a plain one carries no such member. The
# alias is the case's own and names the project, so no two records of a case share one.
function New-IdleRecord([string]$Letter, [string]$Expires, [string]$Project = 'swimcoach', [string]$Platform = 'linux/arm64', [switch]$Resident, [switch]$Released) {
  $r = [ordered]@{
    id = Get-TestId $Letter; project = $Project; state = $(if ($Released) { 'released' } else { 'ready' }); platform = $Platform; profile = 'agent-linux'
    size = $(if ($Resident) { 'xs' } else { 'm' })
  }
  if ($Resident) { $r['resident'] = $true }
  $r['ttl_seconds'] = $(if ($Resident) { 86400 } else { 28800 })
  $r['created_at'] = $created
  if ($Expires) { $r['expires_at'] = $Expires }
  if ($Released) { $r['released_at'] = '2026-11-17T09:00:00Z' }
  else { $r['ssh'] = [ordered]@{ host_alias = "agentspace-$Project-0000000$Letter"; user = 'ubuntu' } }
  $r
}

# The call the act makes to stop one host it leaves no resident lease on (R4), as Format-Call writes it. The one place the assumption that the
# platform is passed whole, even for linux/arm64, is written.
function Get-DownHostText([string]$Project, [string]$Platform = 'linux/arm64') { "op down -Host $Project -Platform $Platform -Quiet" }

# status -All's report for the running hosts, in the order given (the registry's order), and ssh's answer for each: an input 3.5 hours ago, older
# than the laptop's, so every deadline stays the laptop's.
function Set-IdleRunningHosts([string[]]$Projects, [DateTime]$Base) {
  Set-StandFile 'status-all.txt' (($Projects | ForEach-Object { Get-HostReport $_ }) -join '')
  foreach ($h in $Projects) { Set-StandFile "ssh-agentspace-host.$h.out" ('"timestamp":"' + (Format-IdleTime $Base.AddHours(-3.5)) + '"' + "`nread-ok`n") }
}

# The lines, of those given, that hold a lease ID, an alias or a path, by shape (as I25 reads them): none is the rule (R6).
function Get-IdentityLines([string[]]$Lines) {
  @($Lines | Where-Object {
      $l = $_
      ($l -cmatch '[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}') -or ($l -cmatch 'agentspace-[a-z0-9-]*-[0-9a-f]{8}\b') -or ($l -cmatch 'agentspace-host\.') -or
      ($l -cmatch '[A-Za-z]:\\') -or ($l -cmatch '\\\\') -or ($l.Contains($script:temp))
    })
}

# What a case that waits for the act reads, taken at once when the act's line is seen, before the keeper is stopped: the stand-ins' state file is
# never changed by a release, so a later cycle of the same keeper would release the same live lease again, and a case reads only the first.
function Get-ActSnapshot { [pscustomobject]@{ Entries = @(Get-IdleEntries); Calls = @(Read-IdleCalls); Rel = @(Get-Releases @(Read-IdleCalls 'lease-calls.txt' 'cli')) } }
# Waits up to 40 seconds for the first idle acted line; true when it came.
function Wait-ForActed { Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'acted' }).Count -ge 1 } 40 $args[0] }
function Get-CallJoin($Calls) { (@($Calls | ForEach-Object { Format-Call $_ })) -join '|' }
# The index in the shared record of the last release and of the first down: -1 when there is none.
function Get-OrderIndexes($Calls) {
  $lastRel = -1; $firstDown = -1
  for ($i = 0; $i -lt $Calls.Count; $i++) {
    if ($Calls[$i].Prog -ceq 'cli') { $lastRel = $i }
    if ($firstDown -lt 0 -and $Calls[$i].Prog -ceq 'op' -and $Calls[$i].Args.Count -ge 1 -and $Calls[$i].Args[0] -ceq 'down') { $firstDown = $i }
  }
  @($lastRel, $firstDown)
}

# A transcript line: human (the mark), peer (another origin), none (no origin) or decoy (an escaped copy of the mark inside a string).
function New-IdleLine([ValidateSet('human', 'peer', 'none', 'decoy')][string]$Kind, [DateTime]$At) {
  $ts = Format-IdleStamp $At
  switch ($Kind) {
    'human' { '{"type":"user","origin":{"kind":"human"},"timestamp":"' + $ts + '","message":{"role":"user","content":"hello"}}' }
    'peer' { '{"type":"user","origin":{"kind":"peer"},"timestamp":"' + $ts + '","message":{"role":"user","content":"hello"}}' }
    'none' { '{"type":"assistant","timestamp":"' + $ts + '","message":{"role":"assistant","content":"hello"}}' }
    'decoy' { '{"type":"assistant","timestamp":"' + $ts + '","message":{"role":"assistant","content":"the mark is \"origin\":{\"kind\":\"human\"}"}}' }
  }
}

# Writes <home>\.claude\projects\<Folder>\<Name>.jsonl, UTF-8 with no byte order mark, a line feed after each line but the last when
# -Unterminated, and sets its last write time (UTC). Returns its path.
function Write-IdleTranscript([string]$Name, [string[]]$Lines, [DateTime]$Written, [string]$Folder = 'proj-x', [switch]$Unterminated) {
  $dir = Join-Path $script:caseHome.UserProfile ".claude\projects\$Folder"
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $runHome -Path $dir) | Out-Null
  $path = Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $dir "$Name.jsonl")
  $text = $Lines -join "`n"
  if (-not $Unterminated) { $text += "`n" }
  [IO.File]::WriteAllBytes($path, [Text.UTF8Encoding]::new($false).GetBytes($text))
  [IO.File]::SetLastWriteTimeUtc($path, $Written.ToUniversalTime())
  $path
}

# One transcript with one human line at $At, last written a minute after it, never later than now: inside the window of every case.
function Write-HumanTranscript([DateTime]$At, [string]$Name = 't1') {
  $written = $At.AddMinutes(1)
  if ($written -gt [DateTime]::UtcNow) { $written = [DateTime]::UtcNow }
  Write-IdleTranscript $Name @(New-IdleLine 'human' $At) $written
}

function New-IdleMilestone([string]$Name, [DateTime]$Start, $Cap) { [ordered]@{ name = $Name; start = (Format-IdleTime $Start); cap_hours = $Cap; tickets = @(297) } }

# Writes a file the keeper may be reading, whole: to a name beside it that the keeper never reads, then moved over it. A move that fails
# (the keeper has the file open at that moment) is tried again, up to 40 times, 50 milliseconds apart.
function Write-IdleFileAtomic([string]$Path, [string]$Text) {
  $dst = Assert-ConformancePath -ConformanceHome $runHome -Path $Path
  $tmp = Assert-ConformancePath -ConformanceHome $runHome -Path "$Path.tmp"
  [IO.File]::WriteAllText($tmp, $Text, [Text.UTF8Encoding]::new($false))
  for ($i = 0; $i -lt 40; $i++) {
    try { [IO.File]::Move($tmp, $dst, $true); return } catch { Start-Sleep -Milliseconds 50 }
  }
  throw 'A file could not be replaced whole.'
}

# <state>\leases.json, from the records, written whole (Write-Leases truncates, and is for a file written before the keeper starts).
function Set-IdleLeases($Records) {
  Write-IdleFileAtomic (Join-Path $script:caseHome.StateDir 'leases.json') (([ordered]@{ version = 0; leases = @($Records) } | ConvertTo-Json -Compress -Depth 10) + "`n")
}

# <state>\milestones\agentspace.json, from the milestones; -Raw writes the text as it is; -Atomic writes it whole over a file the keeper reads.
function Write-IdleTurns($Milestones, [string]$Raw, [switch]$Atomic) {
  $dir = Join-Path $script:caseHome.StateDir 'milestones'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $runHome -Path $dir) | Out-Null
  $text = if ($PSBoundParameters.ContainsKey('Raw')) { $Raw } else { ([ordered]@{ milestones = @($Milestones) } | ConvertTo-Json -Compress -Depth 6) + "`n" }
  if ($Atomic) { Write-IdleFileAtomic (Join-Path $dir 'agentspace.json') $text; return }
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $dir 'agentspace.json')), $text, [Text.UTF8Encoding]::new($false))
}

# ---- The keeper ----

# Starts a keeper with -Watch, 1 second between passes, a check due every 2 seconds, and the warning $Warn seconds ahead.
# $Threshold is the -IdleSeconds passed. Its 7200 is a configured T for the cases that test the backstop's mechanism, whose
# fixtures are built on 2 hours; it is not the keeper's default (D137: 28800). -Threshold 0 is no threshold at all: it passes no
# -IdleSeconds, so the keeper runs on its own default, as I3, I21 and I31 do to pin it. -More is appended to the keeper's arguments (the resident
# cases' -ResidentSeconds).
function Start-IdleKeeper([int]$Passes, [int]$Warn = 2, [string]$Tag = 'watch', [int]$Threshold = 7200, [string[]]$More = @()) {
  $a = @('-IntervalSeconds', '1', '-MaxPasses', "$Passes", '-IdleIntervalSeconds', '2', '-IdleWarnSeconds', "$Warn")
  if ($Threshold -gt 0) { $a += @('-IdleSeconds', "$Threshold") }
  $a += $More
  Start-Watch $a $stub -Tag $Tag
}

# The keeper's exit, 0 when it ended by -MaxPasses.
function Add-IdleExit($Code) {
  Add-IdleCheck ($Code -eq 0) 'The keeper ends after its passes with exit 0' -NoPlant 'no plant of the table changes an exit code' -Why "The exit code was $Code (-999 means it did not end in time)."
}

# No aws, ssh or scp tripwire was started (keeper-common.ps1): the idle check starts its own three stand-ins and nothing real.
function Add-IdleTripwires {
  $a = Get-KeeperTripwireStarts 'aws'; $s = Get-KeeperTripwireStarts 'ssh'; $c = Get-KeeperTripwireStarts 'scp'
  Add-IdleCheck ($a -eq 0 -and $s -eq 0 -and $c -eq 0) 'No aws, ssh or scp stand-in was started' -NoPlant 'the three seams name stand-ins, and no plant changes that' -Why "Starts: aws $a, ssh $s, scp $c."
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
# none when the file does not exist. Not passed through Register-LogLines, which is board-holder.log's.
function Read-IdleLog {
  $p = Join-Path $script:caseHome.StateDir 'idle.log'
  if (-not (Test-Path -LiteralPath $p)) { return }
  try {
    $fs = [IO.File]::Open($p, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    try { $text = [IO.StreamReader]::new($fs, [Text.UTF8Encoding]::new($false)).ReadToEnd() } finally { $fs.Dispose() }
  } catch { return }
  $text -split "`r?`n" | Where-Object { $_ -ne '' }
}

# A line of idle.log by keeper.md's three pinned forms (Its log): Kind warning, acted or failed, with its fields; other for any other.
function ConvertFrom-IdleLine([string]$Line) {
  if ($Line -cmatch ('\A(' + $timeRx + ') idle warning last=(' + $timeRx + '|none) acts=(' + $timeRx + ')' + $residentRx + '\z')) {
    return [pscustomobject]@{ Kind = 'warning'; Time = $Matches[1]; Last = $Matches[2]; Acts = $Matches[3]; Resident = [int]$Matches[4]; Line = $Line }
  }
  if ($Line -cmatch ('\A(' + $timeRx + ') idle acted last=(' + $timeRx + '|none) released=(\d+) of=(\d+) down=(\d+)' + $residentRx + '\z')) {
    return [pscustomobject]@{ Kind = 'acted'; Time = $Matches[1]; Last = $Matches[2]; Released = [int]$Matches[3]; Of = [int]$Matches[4]; Down = [int]$Matches[5]; Resident = [int]$Matches[6]; Line = $Line }
  }
  if ($Line -cmatch ('\A(' + $timeRx + ') idle failed step=(leases|turns|laptop|status|host|release|down|check)(?: host=(\S+))? reason=(\S.*)\z')) {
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

# The arguments in a call's raw text, by the rules of the C runtime that a program started by cmd.exe is given them by: spaces end an
# argument outside quotes; a quote opens or closes; a doubled quote inside quotes is one quote; 2n backslashes before a quote are n and the
# quote is a delimiter, 2n+1 are n and a quote that is text. The keeper's quoting for a batch (keeper.md, Its programs) decodes by them.
function Split-CmdLine([string]$Raw) {
  $out = [System.Collections.Generic.List[string]]::new()
  $sb = [Text.StringBuilder]::new()
  $inQ = $false; $has = $false; $i = 0; $n = $Raw.Length
  while ($i -lt $n) {
    $c = $Raw[$i]
    if ($c -eq '\') {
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
    if ($c -eq '"') {
      if ($inQ -and ($i + 1) -lt $n -and $Raw[$i + 1] -eq '"') { [void]$sb.Append('"'); $has = $true; $i += 2; continue }
      $inQ = -not $inQ; $has = $true; $i++
      continue
    }
    if (($c -eq ' ' -or $c -eq "`t") -and -not $inQ) {
      if ($has) { $out.Add($sb.ToString()); [void]$sb.Clear(); $has = $false }
      $i++
      continue
    }
    [void]$sb.Append($c); $has = $true; $i++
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
    try { $text = [IO.StreamReader]::new($fs, [Text.UTF8Encoding]::new($false)).ReadToEnd() } finally { $fs.Dispose() }
  } catch { return }
  foreach ($l in ($text -split "`r?`n" | Where-Object { $_ -ne '' })) {
    if ($l -cmatch '\A(?:(op|cli|ssh)\s+)?\s*(\d{1,2}):(\d\d):(\d\d)[.,](\d\d)\s(.*)\z') {
      $who = if ($Matches[1]) { $Matches[1] } else { $Prog }
      [pscustomobject]@{ Prog = $who; At = ([int]$Matches[2] * 3600 + [int]$Matches[3] * 60 + [int]$Matches[4] + [int]$Matches[5] / 100.0); Args = @(Split-CmdLine $Matches[6]) }
    } else { [pscustomobject]@{ Prog = '?'; At = 0.0; Args = @() } }
  }
}

# A call as one text, for a check of the program and every argument in order: "op status -Host p -Quiet".
function Format-Call($C) { "$($C.Prog) " + ($C.Args -join ' ') }
function Get-CallTexts($Calls) { @($Calls | ForEach-Object { Format-Call $_ }) }
function Get-Releases($Calls) { @($Calls | Where-Object { $_.Prog -ceq 'cli' }) }
function Get-Downs($Calls) { @($Calls | Where-Object { $_.Prog -ceq 'op' -and $_.Args.Count -ge 1 -and $_.Args[0] -ceq 'down' }) }

# No program was started: the shared record holds no call.
function Get-CallCount([string]$File = 'order.txt', [string]$Prog = '') { @(Read-IdleCalls $File $Prog).Count }
function Test-NoCalls { (Get-CallCount) -eq 0 }

# ---- Shapes (I25) ----

$script:shapeLines = @{}

# What the remote command of the ssh read is (keeper.md, A running host's input), with <m> the window in minutes.
$remoteTemplate = @'
find ~/.claude/projects -name '*.jsonl' -mmin -<m> -print0 2>/dev/null | xargs -0 -r grep -h -F '"origin":{"kind":"human"}' | grep -o '"timestamp":"[^"]*Z"' | sort | tail -1; echo read-ok
'@.TrimEnd()

# The usage lines of keeper.md, Usage errors.
$usageLines = @('Usage: agentspace-keeper [-SshExe <full path>] [-Now <YYYY-MM-DDTHH:MM:SSZ>]',
  '       agentspace-keeper -Watch [-SshExe <full path>] [-IntervalSeconds <n>] [-MaxPasses <n>] [-BackoffBaseSeconds <n>] [-BackoffMaxSeconds <n>] [-ReleaseGraceSeconds <n>]')

  # I1. Input 30 minutes ago and a ready lease: the deadline is an hour and a half away, so the gate ends every check before any program.
  if (Test-Selected 'I1') { Invoke-IdleCase 'I1' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $t = Write-HumanTranscript $base.AddMinutes(-30)
    $p = Start-IdleKeeper 6
    $code = Wait-Watch $p 120
    Add-IdleExit $code
    $entries = @(Read-IdleLog)
    Add-IdleCheck ($entries.Count -eq 0) 'No line is written to idle.log' -NoPlant 'no plant of the table writes a line for input this recent' -Why (Get-IdleLogReason)
    Add-IdleCheck (Test-NoCalls) 'No stand-in is started: the gate ends the check' -Plants 'ki01-no-gate' -Why "Calls recorded: $(Get-CallCount)."
    # The control: the same fixture with the input 3 hours old warns, so the keeper was checking.
    $null = Write-HumanTranscript ([DateTime]::UtcNow.AddHours(-3))
    $p2 = Start-IdleKeeper 40 -Tag 'watch2'
    $seen = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'warning' }).Count -ge 1 } 40 $p2
    Stop-Watch $p2
    Add-IdleCheck $seen 'Control: with the input 3 hours old the same keeper warns, so it was checking' -NoPlant 'control' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # I2. Input 3 hours ago; a ready, a released and a pending lease, in that order of the file; no host running.
  if (Test-Selected 'I2') { Invoke-IdleCase 'I2' {
    $base = [DateTime]::UtcNow
    $inputAt = $base.AddHours(-3)
    Write-Leases @((New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8))), (New-ReleasedRecord 'b' (Format-IdleTime $base.AddHours(8))), (New-IdlePending 'c'))
    $null = Write-HumanTranscript $inputAt
    $p = Start-IdleKeeper 60
    $done = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'acted' }).Count -ge 1 } 40 $p
    Stop-Watch $p
    $entries = @(Get-IdleEntries)
    $calls = @(Read-IdleCalls)
    $rel = @(Get-Releases @(Read-IdleCalls 'lease-calls.txt' 'cli'))
    $script:shapeLines['I2'] = @(Read-IdleLog)
    $last = Format-IdleTime $inputAt
    $w = if ($entries.Count -ge 1) { $entries[0] } else { $null }
    Add-IdleCheck ($null -ne $w -and $w.Kind -ceq 'warning' -and $w.Last -ceq $last) 'The first line is the idle warning, with last= the input''s time' -Plants 'ki04-no-warning' -Why (Get-IdleLogReason)
    $a = if ($entries.Count -ge 2) { $entries[1] } else { $null }
    Add-IdleCheck ($null -ne $a -and $a.Kind -ceq 'acted' -and $a.Last -ceq $last -and $a.Released -eq 2 -and $a.Of -eq 2 -and $a.Down -eq 0) 'The second line is idle acted ... released=2 of=2 down=0' -Plants 'ki02-skip-pending', 'ki04-no-warning' -Why (Get-IdleLogReason)
    Add-IdleCheck ($null -ne $w -and $w.Kind -ceq 'warning' -and $w.Resident -eq 0 -and $null -ne $a -and $a.Kind -ceq 'acted' -and $a.Resident -eq 0) 'Both lines say resident=0: no lease of the case is resident' -Plants 'ki50-resident-counts-all' -Why (Get-IdleLogReason)
    $want = @("cli lease release $(Get-TestId 'a')", "cli lease release $(Get-TestId 'c')")
    Add-IdleCheck ((($rel | ForEach-Object { Format-Call $_ }) -join '|') -ceq ($want -join '|')) 'Exactly the ready and the pending lease are released, in the file''s order, each with lease release <id>' -Plants 'ki02-skip-pending' -Why "Release calls: $($rel.Count)."
    $downs = @(Get-Downs $calls)
    $lastRel = -1; for ($i = 0; $i -lt $calls.Count; $i++) { if ($calls[$i].Prog -ceq 'cli') { $lastRel = $i } }
    $downAt = -1; for ($i = 0; $i -lt $calls.Count; $i++) { if ($calls[$i].Prog -ceq 'op' -and $calls[$i].Args.Count -ge 1 -and $calls[$i].Args[0] -ceq 'down') { $downAt = $i } }
    Add-IdleCheck ($downs.Count -eq 1 -and (Format-Call $downs[0]) -ceq 'op down -All -Quiet' -and $lastRel -ge 0 -and $downAt -gt $lastRel) 'down -All -Quiet runs once, after the last release' -Plants 'ki03-down-first' -Why "down calls: $($downs.Count); the last release is at $lastRel and the down at $downAt."
    $gap = if ($null -ne $w -and $w.Kind -ceq 'warning' -and $rel.Count -ge 1) { Get-GapSeconds $rel[0].At (Get-LocalSeconds (ConvertFrom-IdleTime $w.Time)) } else { $null }
    Add-IdleCheck ($null -ne $gap -and $gap -ge 2.0) 'The first release is made at least W (2 seconds) after the warning line''s second' -Plants 'ki06-act-unwarned' -Why "The gap was $(if ($null -eq $gap) { 'unknown: no warning line or no release' } else { $gap })."
    Add-IdleCheck ((Get-CallCount 'ssh-calls.txt' 'ssh') -eq 0 -and @($calls | Where-Object { $_.Prog -ceq 'op' -and $_.Args.Count -ge 2 -and $_.Args[1] -ceq '-Host' }).Count -eq 0) 'No host is running, so no status -Host and no ssh are started' -NoPlant 'no plant of the table reads a host the report does not say is running' -Why "ssh calls: $((Get-CallCount 'ssh-calls.txt' 'ssh'))."
    Add-IdleTripwires
  } }

  # I3. Input inside the warning window of the default threshold (28800 seconds, D137): W is 30 seconds, and the deadline 20 seconds ahead,
  # so the warning is due and the act is not. The keeper gets no -IdleSeconds.
  if (Test-Selected 'I3') { Invoke-IdleCase 'I3' {
    $base = Get-WholeNow
    $inputAt = $base.AddSeconds(-28800 + 20)
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $inputAt
    $p = Start-IdleKeeper 8 -Warn 30 -Threshold 0
    $code = Wait-Watch $p 120
    Add-IdleExit $code
    $entries = @(Get-IdleEntries)
    $calls = @(Read-IdleCalls)
    $script:shapeLines['I3'] = @(Read-IdleLog)
    Add-IdleCheck ($entries.Count -eq 1) 'idle.log holds exactly one line' -Plants 'ki04-no-warning' -Why (Get-IdleLogReason)
    $w = if ($entries.Count -ge 1) { $entries[0] } else { $null }
    $okLine = $false
    if ($null -ne $w -and $w.Kind -ceq 'warning' -and $w.Last -ceq (Format-IdleTime $inputAt)) {
      $d = ((ConvertFrom-IdleTime $w.Acts) - (ConvertFrom-IdleTime $w.Time)).TotalSeconds
      $okLine = $d -ge 30 -and $d -le 33
    }
    Add-IdleCheck $okLine 'That line is the idle warning with last= the input''s time and acts= at least W after the line' -Plants 'ki04-no-warning', 'ki30-acts-without-w', 'ki32-default-two-hours' -Why (Get-IdleLogReason)
    Add-IdleCheck ((Get-Releases $calls).Count -eq 0 -and (Get-Downs $calls).Count -eq 0) 'No lease is released and no down -All is run' -Plants 'ki06-act-unwarned' -Why "Calls: $($calls.Count); releases: $((Get-Releases $calls).Count); downs: $((Get-Downs $calls).Count)."
    Add-IdleTripwires
  } }

  # I5. Input past T at the keeper's first check: a warning first, and no release in that check: the first release comes W later.
  if (Test-Selected 'I5') { Invoke-IdleCase 'I5' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $base.AddHours(-3)
    $p = Start-IdleKeeper 60
    $done = Wait-Until { (Get-CallCount 'lease-calls.txt' 'cli') -ge 1 } 40 $p
    Stop-Watch $p
    $entries = @(Get-IdleEntries)
    $rel = @(Get-Releases @(Read-IdleCalls 'lease-calls.txt' 'cli'))
    $w = if ($entries.Count -ge 1) { $entries[0] } else { $null }
    Add-IdleCheck ($null -ne $w -and $w.Kind -ceq 'warning') 'The first line of idle.log is an idle warning' -Plants 'ki04-no-warning' -Why (Get-IdleLogReason)
    $gap = if ($null -ne $w -and $w.Kind -ceq 'warning' -and $rel.Count -ge 1) { Get-GapSeconds $rel[0].At (Get-LocalSeconds (ConvertFrom-IdleTime $w.Time)) } else { $null }
    Add-IdleCheck ($null -ne $gap -and $gap -ge 2.0) 'No release is made in the warning''s check: the first is at least W (2 seconds) after the warning line''s second' -Plants 'ki06-act-unwarned' -Why "The gap was $(if ($null -eq $gap) { 'unknown: no warning line or no release' } else { $gap })."
    Add-IdleTripwires
  } }

  # I6. Newer lines that are not Terry's (a peer's, one with no origin, one holding an escaped copy of the mark) and an older human line,
  # older than T: only the mark counts, so the backstop acts.
  if (Test-Selected 'I6') { Invoke-IdleCase 'I6' {
    $base = [DateTime]::UtcNow
    $human = $base.AddHours(-3)
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-IdleTranscript 't1' @((New-IdleLine 'human' $human), (New-IdleLine 'peer' $base.AddMinutes(-10)), (New-IdleLine 'none' $base.AddMinutes(-5)), (New-IdleLine 'decoy' $base.AddMinutes(-2))) $base.AddMinutes(-1)
    $p = Start-IdleKeeper 60
    $done = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'acted' }).Count -ge 1 } 25 $p
    Stop-Watch $p
    $entries = @(Get-IdleEntries)
    $w = if ($entries.Count -ge 1) { $entries[0] } else { $null }
    Add-IdleCheck ($null -ne $w -and $w.Kind -ceq 'warning' -and $w.Last -ceq (Format-IdleTime $human)) 'The warning''s last= is the human line''s time, never a newer line''s' -Plants 'ki04-no-warning', 'ki07-any-entry' -Why (Get-IdleLogReason)
    $a = if ($entries.Count -ge 2) { $entries[1] } else { $null }
    Add-IdleCheck ($null -ne $a -and $a.Kind -ceq 'acted' -and $a.Released -eq 1 -and $a.Of -eq 1) 'The backstop acts: an idle acted line follows' -Plants 'ki04-no-warning', 'ki07-any-entry' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # I7. The laptop's input is old, host p is running, and its transcripts hold a recent input: the deadline is the host's.
  if (Test-Selected 'I7') { Invoke-IdleCase 'I7' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $base.AddHours(-3)
    Set-StandFile 'status-all.txt' (Get-HostReport 'p')
    Set-StandFile 'ssh-agentspace-host.p.out' ('"timestamp":"' + (Format-IdleTime $base.AddMinutes(-10)) + '"' + "`nread-ok`n")
    $p = Start-IdleKeeper 6
    $code = Wait-Watch $p 120
    Add-IdleExit $code
    $calls = @(Read-IdleCalls)
    $triple = @('op status -All', 'op status -Host p -Quiet', 'ssh')
    $texts = @($calls | ForEach-Object { if ($_.Prog -ceq 'ssh') { 'ssh' } else { Format-Call $_ } })
    $ok = $texts.Count -ge 3 -and $texts.Count % 3 -eq 0
    for ($i = 0; $ok -and $i -lt $texts.Count; $i++) { if ($texts[$i] -cne $triple[$i % 3]) { $ok = $false } }
    Add-IdleCheck (@(Read-IdleLog).Count -eq 0) 'No line is written: the host''s recent input holds the deadline off' -Plants 'ki08-hosts-ignored' -Why (Get-IdleLogReason)
    Add-IdleCheck $ok 'Each check runs status -All, then status -Host p -Quiet, then ssh, and nothing else' -Plants 'ki08-hosts-ignored' -Why "Calls: $($texts -join ' | ')"
    $sshCalls = @(Read-IdleCalls 'ssh-calls.txt' 'ssh')
    $want = @('-o', 'BatchMode=yes', '-o', 'ClearAllForwardings=yes', '-o', 'ConnectTimeout=30', 'agentspace-host.p', $remoteTemplate.Replace('<m>', '180'))
    $same = $sshCalls.Count -ge 1
    foreach ($c in $sshCalls) { if ($c.Args.Count -ne $want.Count) { $same = $false } else { for ($i = 0; $i -lt $want.Count; $i++) { if ($c.Args[$i] -cne $want[$i]) { $same = $false } } } }
    Add-IdleCheck $same 'ssh receives exactly -o BatchMode=yes -o ClearAllForwardings=yes -o ConnectTimeout=30, the alias agentspace-host.p and the remote command for a 180 minute window' -Plants 'ki08-hosts-ignored' -Why "ssh calls: $($sshCalls.Count); arguments of the first: $(if ($sshCalls.Count -ge 1) { $sshCalls[0].Args.Count } else { 0 })."
    Add-IdleCheck ((Get-Releases $calls).Count -eq 0 -and (Get-Downs $calls).Count -eq 0) 'Nothing is released and no host is stopped' -Plants 'ki08-hosts-ignored' -Why "Releases: $((Get-Releases $calls).Count); downs: $((Get-Downs $calls).Count)."
    Add-IdleTripwires
  } }

  # I8. As I7, but ssh exits 255 (its stdout holds only read-ok, so the exit alone makes the host unreadable).
  if (Test-Selected 'I8') { Invoke-IdleCase 'I8' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $base.AddHours(-3)
    Set-StandFile 'status-all.txt' (Get-HostReport 'p')
    Set-StandFile 'ssh-agentspace-host.p.out' "read-ok`n"
    Set-StandFile 'ssh-agentspace-host.p.err' "ssh: Could not resolve the host.`n"
    Set-StandFile 'ssh-agentspace-host.p.exit' "255`n"
    $p = Start-IdleKeeper 6
    $code = Wait-Watch $p 120
    Add-IdleExit $code
    $entries = @(Get-IdleEntries)
    $calls = @(Read-IdleCalls)
    $script:shapeLines['I8'] = @(Read-IdleLog)
    $allFail = $entries.Count -ge 1 -and @($entries | Where-Object { $_.Kind -ceq 'failed' -and $_.Step -ceq 'host' -and $_.HostName -ceq 'p' -and $_.Reason -ceq 'ssh exited 255.' }).Count -eq $entries.Count
    Add-IdleCheck $allFail 'Every line is idle failed step=host host=p reason=ssh exited 255.' -Plants 'ki09-act-on-ssh-fail' -Why (Get-IdleLogReason)
    Add-IdleCheck ((Get-Releases $calls).Count -eq 0 -and (Get-Downs $calls).Count -eq 0) 'Nothing is released and no host is stopped' -Plants 'ki09-act-on-ssh-fail' -Why "Releases: $((Get-Releases $calls).Count); downs: $((Get-Downs $calls).Count)."
    Add-IdleTripwires
  } }

  # I10. status -All exits 1.
  if (Test-Selected 'I10') { Invoke-IdleCase 'I10' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $base.AddHours(-3)
    Set-StandFile 'status-all.txt' "The operator could not read a host.`n"
    Set-StandFile 'status-all.exit' "1`n"
    $p = Start-IdleKeeper 6
    $code = Wait-Watch $p 120
    Add-IdleExit $code
    $entries = @(Get-IdleEntries)
    $calls = @(Read-IdleCalls)
    $allFail = $entries.Count -ge 1 -and @($entries | Where-Object { $_.Kind -ceq 'failed' -and $_.Step -ceq 'status' -and $_.HostName -ceq '' -and $_.Reason -ceq 'status -All exited 1.' }).Count -eq $entries.Count
    Add-IdleCheck $allFail 'Every line is idle failed step=status reason=status -All exited 1.' -Plants 'ki11-act-on-status-fail' -Why (Get-IdleLogReason)
    Add-IdleCheck ((Get-Releases $calls).Count -eq 0 -and (Get-Downs $calls).Count -eq 0 -and (Get-CallCount 'ssh-calls.txt' 'ssh') -eq 0) 'Nothing is released or stopped, and no ssh is started' -Plants 'ki11-act-on-status-fail' -Why "Releases: $((Get-Releases $calls).Count); downs: $((Get-Downs $calls).Count)."
    Add-IdleTripwires
  } }

  # I11. A transcript in the window that the case holds open sharing nothing, found and released by the case's own handle.
  if (Test-Selected 'I11') { Invoke-IdleCase 'I11' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $path = Write-HumanTranscript $base.AddHours(-3)
    $held = [IO.File]::Open($path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::None)
    try {
      $p = Start-IdleKeeper 6
      $code = Wait-Watch $p 120
    } finally { $held.Dispose() }
    Add-IdleExit $code
    $entries = @(Get-IdleEntries)
    $allFail = $entries.Count -ge 1 -and @($entries | Where-Object { $_.Kind -ceq 'failed' -and $_.Step -ceq 'laptop' -and $_.HostName -ceq '' -and $_.Reason.StartsWith('A transcript could not be read:', [StringComparison]::Ordinal) }).Count -eq $entries.Count
    Add-IdleCheck $allFail 'Every line is idle failed step=laptop reason=A transcript could not be read: ...' -Plants 'ki12-skip-locked-file' -Why (Get-IdleLogReason)
    Add-IdleCheck (Test-NoCalls) 'No stand-in is started' -Plants 'ki12-skip-locked-file' -Why "Calls recorded: $(Get-CallCount)."
    Add-IdleTripwires
  } }

  # I12. No <home>\.claude\projects folder, and a live lease.
  if (Test-Selected 'I12') { Invoke-IdleCase 'I12' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $p = Start-IdleKeeper 6
    $code = Wait-Watch $p 120
    Add-IdleExit $code
    $entries = @(Get-IdleEntries)
    $allFail = $entries.Count -ge 1 -and @($entries | Where-Object { $_.Kind -ceq 'failed' -and $_.Step -ceq 'laptop' -and $_.HostName -ceq '' -and $_.Reason -ceq 'The folder does not exist.' }).Count -eq $entries.Count
    Add-IdleCheck $allFail 'Every line is idle failed step=laptop reason=The folder does not exist.' -Plants 'ki13-missing-is-idle' -Why (Get-IdleLogReason)
    Add-IdleCheck (Test-NoCalls) 'No stand-in is started' -Plants 'ki13-missing-is-idle' -Why "Calls recorded: $(Get-CallCount)."
    Add-IdleTripwires
  } }

  # I13. Due to act: two ready leases, and the release of the first exits 1.
  if (Test-Selected 'I13') { Invoke-IdleCase 'I13' {
    $base = [DateTime]::UtcNow
    Write-Leases @((New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8))), (New-ReadyRecord 'b' (Format-IdleTime $base.AddHours(8))))
    $null = Write-HumanTranscript $base.AddHours(-3)
    Set-ReleaseExit 'a' 1
    $p = Start-IdleKeeper 7
    $code = Wait-Watch $p 120
    Add-IdleExit $code
    $entries = @(Get-IdleEntries)
    $calls = @(Read-IdleCalls)
    $rel = @(Get-Releases @(Read-IdleCalls 'lease-calls.txt' 'cli'))
    Add-IdleCheck (@($entries | Where-Object { $_.Kind -ceq 'failed' -and $_.Step -ceq 'release' -and $_.HostName -ceq '' -and $_.Reason -ceq 'lease release exited 1.' }).Count -ge 1) 'An idle failed step=release reason=lease release exited 1. line is written' -NoPlant 'the failed line is written by the plant''s run too' -Why (Get-IdleLogReason)
    Add-IdleCheck (@($entries | Where-Object { $_.Kind -ceq 'acted' }).Count -eq 0) 'No idle acted line is written' -Plants 'ki14-down-after-fail' -Why (Get-IdleLogReason)
    Add-IdleCheck ($rel.Count -ge 1 -and @($rel | Where-Object { (Format-Call $_) -cne "cli lease release $(Get-TestId 'a')" }).Count -eq 0) 'No further release is made: every release is of the first lease' -NoPlant 'the plant ends the act at the same place, with a break' -Why "Releases: $($rel.Count)."
    Add-IdleCheck ((Get-Downs $calls).Count -eq 0) 'down -All is not run' -Plants 'ki14-down-after-fail' -Why "downs: $((Get-Downs $calls).Count)."
    Add-IdleTripwires
  } }

  # I14. Due to act: the first release exits 3 (the lease is gone), the second 0.
  if (Test-Selected 'I14') { Invoke-IdleCase 'I14' {
    $base = [DateTime]::UtcNow
    Write-Leases @((New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8))), (New-ReadyRecord 'b' (Format-IdleTime $base.AddHours(8))))
    $null = Write-HumanTranscript $base.AddHours(-3)
    Set-ReleaseExit 'a' 3
    $p = Start-IdleKeeper 60
    $done = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'acted' }).Count -ge 1 } 25 $p
    Stop-Watch $p
    $entries = @(Get-IdleEntries)
    $calls = @(Read-IdleCalls)
    $rel = @(Get-Releases @(Read-IdleCalls 'lease-calls.txt' 'cli'))
    $want = @("cli lease release $(Get-TestId 'a')", "cli lease release $(Get-TestId 'b')")
    Add-IdleCheck ((($rel | ForEach-Object { Format-Call $_ }) -join '|') -ceq ($want -join '|')) 'Both leases are released, in the file''s order: exit 3 counts as released' -Plants 'ki15-exit3-fails' -Why "Release calls: $($rel.Count)."
    $downs = @(Get-Downs $calls)
    Add-IdleCheck ($downs.Count -eq 1 -and (Format-Call $downs[0]) -ceq 'op down -All -Quiet') 'down -All -Quiet runs once' -Plants 'ki15-exit3-fails' -Why "downs: $($downs.Count)."
    $acted = @($entries | Where-Object { $_.Kind -ceq 'acted' })
    Add-IdleCheck ($acted.Count -ge 1 -and $acted[0].Released -eq 2 -and $acted[0].Of -eq 2 -and $acted[0].Down -eq 0) 'The idle acted line says released=2 of=2 down=0' -Plants 'ki15-exit3-fails' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # I15. No live lease: a released one, and a ready one that expired an hour ago; the input is old.
  if (Test-Selected 'I15') { Invoke-IdleCase 'I15' {
    $base = [DateTime]::UtcNow
    Write-Leases @((New-ReleasedRecord 'a' (Format-IdleTime $base.AddHours(-2))), (New-ReadyRecord 'b' (Format-IdleTime $base.AddHours(-1))))
    $null = Write-HumanTranscript $base.AddHours(-3)
    $p = Start-IdleKeeper 6
    $code = Wait-Watch $p 120
    Add-IdleExit $code
    Add-IdleCheck (@(Read-IdleLog).Count -eq 0) 'No line is written to idle.log' -Plants 'ki16-act-no-leases' -Why (Get-IdleLogReason)
    Add-IdleCheck (Test-NoCalls) 'No stand-in is started' -Plants 'ki16-act-no-leases' -Why "Calls recorded: $(Get-CallCount)."
    # The control: a live lease, and the keeper warns.
    Write-Leases @((New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8))))
    $p2 = Start-IdleKeeper 40 -Tag 'watch2'
    $seen = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'warning' }).Count -ge 1 } 40 $p2
    Stop-Watch $p2
    Add-IdleCheck $seen 'Control: with a live lease the same keeper warns, so it was checking' -NoPlant 'control' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # I16. A turn running now (started 1 hour ago, cap 3.5 hours): the deadline is its end, 2.5 hours away.
  if (Test-Selected 'I16') { Invoke-IdleCase 'I16' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $base.AddHours(-3)
    Write-IdleTurns @((New-IdleMilestone 'v1.0-T03' $base.AddHours(-1) 3.5))
    $p = Start-IdleKeeper 6
    $code = Wait-Watch $p 120
    Add-IdleExit $code
    Add-IdleCheck (@(Read-IdleLog).Count -eq 0) 'No warning and no act: no line is written to idle.log' -Plants 'ki17-ignore-turns' -Why (Get-IdleLogReason)
    Add-IdleCheck (Test-NoCalls) 'No stand-in is started' -Plants 'ki01-no-gate', 'ki17-ignore-turns' -Why "Calls recorded: $(Get-CallCount)."
    # The control: the turn is gone from the copy, and the keeper warns.
    Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:caseHome.StateDir 'milestones\agentspace.json')) -Force
    $p2 = Start-IdleKeeper 40 -Tag 'watch2'
    $seen = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'warning' }).Count -ge 1 } 40 $p2
    Stop-Watch $p2
    Add-IdleCheck $seen 'Control: without the turn the same keeper warns, so it was checking' -NoPlant 'control' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # I17. A turn started 4 hours ago with a cap of 3.5 hours is over: it holds nothing off. A second transcript, last written 3.5 hours ago,
  # holds a human line from 30 minutes ago: it lies outside the window of 3 hours (T and an hour), and is read only if a spent turn
  # lengthens the window.
  if (Test-Selected 'I17') { Invoke-IdleCase 'I17' {
    $base = [DateTime]::UtcNow
    $inputAt = $base.AddHours(-3)
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $inputAt
    $null = Write-IdleTranscript 'late' @(New-IdleLine 'human' $base.AddMinutes(-30)) $base.AddHours(-3.5) 'proj-y'
    Write-IdleTurns @((New-IdleMilestone 'v1.0-T03' $base.AddHours(-4) 3.5))
    $p = Start-IdleKeeper 60
    $done = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'acted' }).Count -ge 1 } 25 $p
    Stop-Watch $p
    $entries = @(Get-IdleEntries)
    $w = if ($entries.Count -ge 1) { $entries[0] } else { $null }
    Add-IdleCheck ($null -ne $w -and $w.Kind -ceq 'warning' -and $w.Last -ceq (Format-IdleTime $inputAt)) 'A warning is written, with last= the 3 hour old input''s time' -Plants 'ki04-no-warning', 'ki18-cap-never-spent' -Why (Get-IdleLogReason)
    $a = if ($entries.Count -ge 2) { $entries[1] } else { $null }
    Add-IdleCheck ($null -ne $a -and $a.Kind -ceq 'acted' -and $a.Released -eq 1 -and $a.Of -eq 1) 'An idle acted line follows: a spent cap holds nothing off' -Plants 'ki04-no-warning', 'ki18-cap-never-spent' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # I18. A release milestone, vX.Y with a cap of 40 hours, started 1 hour ago, is not a turn.
  if (Test-Selected 'I18') { Invoke-IdleCase 'I18' {
    $base = [DateTime]::UtcNow
    $inputAt = $base.AddHours(-3)
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $inputAt
    Write-IdleTurns @((New-IdleMilestone 'v1.0' $base.AddHours(-1) 40))
    $p = Start-IdleKeeper 60
    $done = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'acted' }).Count -ge 1 } 25 $p
    Stop-Watch $p
    $entries = @(Get-IdleEntries)
    $w = if ($entries.Count -ge 1) { $entries[0] } else { $null }
    Add-IdleCheck ($null -ne $w -and $w.Kind -ceq 'warning' -and $w.Last -ceq (Format-IdleTime $inputAt)) 'A warning is written' -Plants 'ki04-no-warning', 'ki19-release-is-turn' -Why (Get-IdleLogReason)
    $a = if ($entries.Count -ge 2) { $entries[1] } else { $null }
    Add-IdleCheck ($null -ne $a -and $a.Kind -ceq 'acted' -and $a.Released -eq 1 -and $a.Of -eq 1) 'An idle acted line follows: a release milestone holds nothing off' -Plants 'ki04-no-warning', 'ki19-release-is-turn' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # I19. Two running turns, the first ending 10 seconds from now and the second 18: the later end decides, so the gate keeps every program
  # away until 4 seconds before it, and the first warning is no earlier than 2 seconds before it.
  if (Test-Selected 'I19') { Invoke-IdleCase 'I19' {
    $b = Get-WholeNow
    $firstEnd = $b.AddSeconds(10)
    $secondEnd = $b.AddSeconds(18)
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $b.AddHours(8)))
    $null = Write-HumanTranscript $b.AddHours(-3)
    Write-IdleTurns @((New-IdleMilestone 'v1.0-T03' $firstEnd.AddHours(-3.5) 3.5), (New-IdleMilestone 'v1.0-T04' $secondEnd.AddHours(-3.5) 3.5))
    $p = Start-IdleKeeper 60
    $done = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'warning' }).Count -ge 1 } 45 $p
    Stop-Watch $p
    $entries = @(Get-IdleEntries)
    $calls = @(Read-IdleCalls)
    $w = @($entries | Where-Object { $_.Kind -ceq 'warning' } | Select-Object -First 1)
    $has = $w.Count -ge 1
    Add-IdleCheck ($has -and (ConvertFrom-IdleTime $w[0].Time) -ge $secondEnd.AddSeconds(-2)) 'The first warning is no earlier than the later turn''s end less W (2 seconds)' -Plants 'ki17-ignore-turns', 'ki20-first-turn-wins' -Why "A warning was written: $has."
    Add-IdleCheck ($has -and (ConvertFrom-IdleTime $w[0].Acts) -ge $secondEnd) 'That warning''s acts= is no earlier than the later turn''s end' -Plants 'ki17-ignore-turns', 'ki20-first-turn-wins' -Why "A warning was written: $has."
    $first = if ($calls.Count -ge 1) { Get-GapSeconds $calls[0].At (Get-LocalSeconds $secondEnd) } else { $null }
    Add-IdleCheck ($null -ne $first -and $first -ge -4.5) 'No stand-in is started before the later turn''s end less W and the interval (4 seconds)' -Plants 'ki01-no-gate', 'ki17-ignore-turns', 'ki20-first-turn-wins' -Why "The first call was $(if ($null -eq $first) { 'never made' } else { "$first seconds from the later end" })."
    Add-IdleTripwires
  } }

  # I20. A milestones copy that is not JSON.
  if (Test-Selected 'I20') { Invoke-IdleCase 'I20' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $base.AddHours(-3)
    Write-IdleTurns $null -Raw "this is not json`n"
    $p = Start-IdleKeeper 6
    $code = Wait-Watch $p 120
    Add-IdleExit $code
    $entries = @(Get-IdleEntries)
    $allFail = $entries.Count -ge 1 -and @($entries | Where-Object { $_.Kind -ceq 'failed' -and $_.Step -ceq 'turns' -and $_.HostName -ceq '' -and $_.Reason -ceq 'The milestones copy agentspace.json is not valid.' }).Count -eq $entries.Count
    Add-IdleCheck $allFail 'Every line is idle failed step=turns reason=The milestones copy agentspace.json is not valid.' -Plants 'ki21-turns-fallback' -Why (Get-IdleLogReason)
    $calls = @(Read-IdleCalls)
    Add-IdleCheck ($calls.Count -eq 0) 'Nothing is released or stopped, and no stand-in is started' -Plants 'ki21-turns-fallback' -Why "Calls recorded: $($calls.Count)."
    Add-IdleTripwires
  } }

  # I21. No <state>\milestones folder, and input 8.5 hours ago, with no -IdleSeconds: the 8 hours of the default apply (D137), so the
  # backstop acts. It has no plant: ki32 does not move it (8.5 hours is past 2 hours too), and ki21 never reaches a missing folder.
  if (Test-Selected 'I21') { Invoke-IdleCase 'I21' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $base.AddHours(-8.5)
    $p = Start-IdleKeeper 60 -Threshold 0
    $done = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'acted' }).Count -ge 1 } 25 $p
    Stop-Watch $p
    $entries = @(Get-IdleEntries)
    Add-IdleCheck (@($entries | Where-Object { $_.Kind -ceq 'acted' -and $_.Released -eq 1 -and $_.Of -eq 1 -and $_.Down -eq 0 }).Count -ge 1) 'An idle acted line is written: input 8.5 hours ago is past the default 8 hours' -NoPlant 'ki32 turns the default back to 7200, which also acts on input 8.5 hours old: this holds the default''s upper side' -Why (Get-IdleLogReason)
    Add-IdleCheck (@($entries | Where-Object { $_.Kind -ceq 'failed' }).Count -eq 0) 'No idle failed line is written: a missing milestones folder is no running turn' -NoPlant 'no plant of the table changes what a missing folder is, and ki21 never reaches it' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # I22. The file's last line has no line feed and holds a newer mark: a write in flight, ignored.
  if (Test-Selected 'I22') { Invoke-IdleCase 'I22' {
    $base = [DateTime]::UtcNow
    $inputAt = $base.AddHours(-3)
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-IdleTranscript 't1' @((New-IdleLine 'human' $inputAt), (New-IdleLine 'human' $base.AddMinutes(-5))) $base.AddMinutes(-5) -Unterminated
    $p = Start-IdleKeeper 60
    $done = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'acted' }).Count -ge 1 } 25 $p
    Stop-Watch $p
    $entries = @(Get-IdleEntries)
    $w = if ($entries.Count -ge 1) { $entries[0] } else { $null }
    Add-IdleCheck ($null -ne $w -and $w.Kind -ceq 'warning' -and $w.Last -ceq (Format-IdleTime $inputAt)) 'The warning''s last= is the complete line''s time, never the unterminated line''s' -Plants 'ki04-no-warning', 'ki22-partial-line' -Why (Get-IdleLogReason)
    $a = if ($entries.Count -ge 2) { $entries[1] } else { $null }
    Add-IdleCheck ($null -ne $a -and $a.Kind -ceq 'acted' -and $a.Released -eq 1 -and $a.Of -eq 1) 'The backstop acts: an idle acted line follows' -Plants 'ki04-no-warning', 'ki22-partial-line' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # I23. A one-pass run, with input old and a lease, never checks. The control runs the same fixture as a keeper with -MaxPasses 1.
  if (Test-Selected 'I23') { Invoke-IdleCase 'I23' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $base.AddHours(-3)
    $code = Invoke-Keeper
    Add-IdleCheck ($code -eq 0) 'The one-pass run exits 0' -NoPlant 'no plant of the table changes an exit code' -Why "The exit code was $code (-999 means it did not end in time)."
    Add-IdleCheck (@(Read-IdleLog).Count -eq 0) 'No line is written to idle.log' -Plants 'ki23-one-pass-checks' -Why (Get-IdleLogReason)
    Add-IdleCheck (Test-NoCalls) 'No stand-in is started' -Plants 'ki23-one-pass-checks' -Why "Calls recorded: $(Get-CallCount)."
    $p2 = Start-IdleKeeper 1 -Tag 'watch2'
    $null = Wait-Watch $p2 120
    Add-IdleCheck (@(Get-IdleEntries | Where-Object { $_.Kind -ceq 'warning' }).Count -ge 1) 'Control: the same fixture run by a keeper with -MaxPasses 1 warns, so a check can be made' -NoPlant 'control' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # I24. The two usage errors of -IdleSeconds: three lines on stderr, exit 2, nothing logged. I24b adds -MaxPasses 1 (check 2 takes the
  # numbers in the table's order, so the message is -IdleSeconds' own), which bounds the run when the error is not given.
  # Each part asserts the exit code 2 and the three stderr lines, both tagged ki24. Only I24b's "logs nothing" is tagged ki24: with the
  # plant, I24a's keeper is a plain one-pass run, which logs nothing either, so that check of I24a carries no plant.
  $i24 = @(
    @{ Id = 'I24a'; Args = @('-SshExe', $stub, '-IdleSeconds', '5'); Message = '-IdleSeconds is for -Watch.'; Text = '-IdleSeconds 5 without -Watch'; QuietPlants = @(); QuietWhy = 'with ki24 a one-pass run logs nothing either' },
    @{ Id = 'I24b'; Args = @('-SshExe', $stub, '-Watch', '-MaxPasses', '1', '-IdleSeconds', '0'); Message = '-IdleSeconds ''0'' is not a whole number from 1 to 86400.'; Text = '-Watch -IdleSeconds 0'; QuietPlants = @('ki24-idle-not-watch'); QuietWhy = '' })
  foreach ($c in $i24) {
    if (-not (Test-Selected $c.Id)) { continue }
    $argv = $c.Args; $message = $c.Message; $text = $c.Text; $quietPlants = $c.QuietPlants; $quietWhy = $c.QuietWhy
    Invoke-IdleCase $c.Id {
      $base = [DateTime]::UtcNow
      Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
      $null = Write-HumanTranscript $base.AddHours(-3)
      $p = Start-KeeperProcess $argv 'usage'
      $ended = $p.WaitForExit(60000)
      if (-not $ended) { Stop-OwnTree -Roots $p }
      Add-IdleCheck ($ended -and $p.ExitCode -eq 2) "$text exits 2" -Plants 'ki24-idle-not-watch' -Why "Ended: $ended; exit code: $(if ($ended) { $p.ExitCode } else { 'none' })."
      $errPath = Join-Path $script:caseHome.StateDir 'usage.err'
      $errText = if (Test-Path -LiteralPath $errPath) { [IO.File]::ReadAllText($errPath) } else { '' }
      $want = (@("agentspace-keeper: $message") + $usageLines) -join "`n"
      # The program's name is not asserted (keeper.md, Command line): agentspace-keeper and board-holder.ps1 are both taken for it.
      $got = (($errText -replace "`r`n", "`n").TrimEnd("`n") -split "`n" | ForEach-Object { $_ -replace '\A((?:Usage: |       )?)board-holder\.ps1', '${1}agentspace-keeper' }) -join "`n"
      Add-IdleCheck ($got -ceq $want) "$text writes agentspace-keeper: $message, then the two usage lines, to stderr" -Plants 'ki24-idle-not-watch' -Why "The error text had $(@($got -split "`n").Count) line(s); its first line $(if (@($got -split "`n")[0] -ceq "agentspace-keeper: $message") { 'matched' } else { 'did not match' })."
      $outPath = Join-Path $script:caseHome.StateDir 'usage.out'
      $outLen = if (Test-Path -LiteralPath $outPath) { (Get-Item -LiteralPath $outPath).Length } else { 0 }
      $logged = Read-LogLines -IncludeGuard
      Add-IdleCheck ($outLen -eq 0 -and $logged.Count -eq 0 -and @(Read-IdleLog).Count -eq 0 -and (Test-NoCalls)) "$text logs nothing: no line in either log, nothing on stdout, and no stand-in started" -Plants $quietPlants -NoPlant $quietWhy -Why "Log lines: $($logged.Count); idle lines: $(@(Read-IdleLog).Count); stdout bytes: $outLen."
      Add-IdleTripwires
    }
  }

  # I25. The lines of I2, I3 and I8, by their shapes: each is one of the three pinned forms, and none holds a lease ID, an alias or a path.
  if (Test-Selected 'I25') {
    $script:caseId = 'I25'
    $have = @('I2', 'I3', 'I8' | Where-Object { $script:shapeLines.ContainsKey($_) })
    if ($have.Count -lt 3) {
      Write-ConformanceResult -Name "$($script:spec) (I25): The idle.log lines of I2, I3 and I8 match their forms and hold no lease ID, alias or path" -Status SKIPPED -Reason 'I2, I3 and I8 were not all run in this selection.'
    } else {
      $all = @($have | ForEach-Object { $script:shapeLines[$_] } | ForEach-Object { $_ })
      $entries = @($all | ForEach-Object { ConvertFrom-IdleLine $_ })
      $kinds = @($entries | ForEach-Object { $_.Kind } | Sort-Object -Unique)
      $formsOk = $all.Count -ge 3 -and @($entries | Where-Object { $_.Kind -ceq 'other' }).Count -eq 0 -and ($kinds -contains 'warning') -and ($kinds -contains 'acted') -and ($kinds -contains 'failed')
      Add-IdleCheck $formsOk 'Every line is an idle warning, an idle acted or an idle failed line of the pinned form, and the three occur' -Plants 'ki25-id-in-acted' -Why "Lines: $($all.Count); kinds: $($kinds -join ', ')."
      # By shape against the IDs the cases planted: a lease ID's shape, a lease alias's, the host alias's, and a Windows or a UNC path.
      $planted = @('a', 'b', 'c' | ForEach-Object { (Get-TestId $_), (Get-TestAlias $_) })
      $bad = @($all | Where-Object {
          $l = $_
          ($l -cmatch '[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}') -or ($l -cmatch 'agentspace-[a-z0-9-]*-[0-9a-f]{8}\b') -or ($l -cmatch 'agentspace-host\.') -or
          ($l -cmatch '[A-Za-z]:\\') -or ($l -cmatch '\\\\') -or ($l.Contains($script:temp)) -or (@($planted | Where-Object { $l.Contains($_) }).Count -gt 0)
        })
      Add-IdleCheck ($all.Count -ge 3 -and $bad.Count -eq 0) 'No line holds a lease ID, an alias or a path' -Plants 'ki25-id-in-acted' -Why "Lines: $($all.Count); lines holding an ID, an alias or a path: $($bad.Count)."
    }
  }

  # I26. status -All says host p.windows-amd64 is running: a host off linux/arm64 reads as unreadable, so the check acts on nothing.
  if (Test-Selected 'I26') { Invoke-IdleCase 'I26' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $base.AddHours(-3)
    Set-StandFile 'status-all.txt' (Get-HostReport 'p' -Platform 'windows/amd64')
    $p = Start-IdleKeeper 6
    $code = Wait-Watch $p 120
    Add-IdleExit $code
    $entries = @(Get-IdleEntries)
    $calls = @(Read-IdleCalls)
    $allFail = $entries.Count -ge 1 -and @($entries | Where-Object { $_.Kind -ceq 'failed' -and $_.Step -ceq 'host' -and $_.HostName -ceq 'p.windows-amd64' -and $_.Reason -ceq 'The host is not linux/arm64.' }).Count -eq $entries.Count
    Add-IdleCheck $allFail 'Every line is idle failed step=host host=p.windows-amd64 reason=The host is not linux/arm64.' -Plants 'ki26-windows-host-read' -Why (Get-IdleLogReason)
    $hostCalls = @($calls | Where-Object { $_.Prog -ceq 'ssh' -or ($_.Prog -ceq 'op' -and $_.Args.Count -ge 2 -and $_.Args[1] -ceq '-Host') })
    Add-IdleCheck ($hostCalls.Count -eq 0 -and (Get-CallCount 'ssh-calls.txt' 'ssh') -eq 0) 'No ssh and no status -Host is started for it' -Plants 'ki26-windows-host-read' -Why "Calls for a host: $($hostCalls.Count)."
    Add-IdleCheck ((Get-Releases $calls).Count -eq 0 -and (Get-Downs $calls).Count -eq 0) 'Nothing is released or stopped' -NoPlant 'the plant reads the host, which then fails its read, so nothing is released either' -Why "Releases: $((Get-Releases $calls).Count); downs: $((Get-Downs $calls).Count)."
    Add-IdleTripwires
  } }

  # I27. idle.log is held open by the case's own handle, sharing nothing, for the whole run; input 3 hours ago and a live lease. A warning
  # whose line cannot be written is no warning (R4 of v1.0-T03), so every check tries it again and none acts: no release and no down. The
  # handle is released by the case itself, never by finding a process. The control runs the same fixture once the file can be written.
  if (Test-Selected 'I27') { Invoke-IdleCase 'I27' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $base.AddHours(-3)
    $logPath = Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:caseHome.StateDir 'idle.log')
    $held = [IO.File]::Open($logPath, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
    try {
      $p = Start-IdleKeeper 12
      $code = Wait-Watch $p 120
    } finally { $held.Dispose() }
    Add-IdleExit $code
    $calls = @(Read-IdleCalls)
    $texts = @(Get-CallTexts $calls)
    Add-IdleCheck ((Get-Releases $calls).Count -eq 0) 'No lease is released while idle.log cannot be written: a dropped warning is no warning' -Plants 'ki27-act-on-dropped-warn' -Why "Releases: $((Get-Releases $calls).Count)."
    Add-IdleCheck ((Get-Downs $calls).Count -eq 0) 'down -All is not run while idle.log cannot be written' -Plants 'ki27-act-on-dropped-warn' -Why "downs: $((Get-Downs $calls).Count)."
    $statusRuns = @($texts | Where-Object { $_ -ceq 'op status -All' }).Count
    Add-IdleCheck ($statusRuns -ge 3) 'At least three checks ran status -All, so the keeper tried its warning again and again' -NoPlant 'the plant acts after the same status -All runs' -Why "status -All runs: $statusRuns."
    Add-IdleCheck (@(Read-IdleLog).Count -eq 0) 'No line reached idle.log: the held file took none' -NoPlant 'the plant''s own lines are dropped as well' -Why (Get-IdleLogReason)
    # The control: the handle is released, and the same keeper warns, so the first run's checks were due to warn.
    $p2 = Start-IdleKeeper 40 -Tag 'watch2'
    $seen = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'warning' }).Count -ge 1 } 40 $p2
    Stop-Watch $p2
    Add-IdleCheck $seen 'Control: once idle.log can be written the same keeper warns, so its warning was due while the file was held' -NoPlant 'control' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # I28. Input 3 hours ago, a live lease, and a running turn that ends 25 seconds after the fixture, so the deadline is the turn's end and the
  # warning (W is 30 seconds) is due at the first check; its acts= is W after the line, later than the turn's end. Once the warning line is
  # written the case replaces the milestones copy with one that holds only a release milestone, as the reporter's next pass does when the
  # architect removes the turn: the deadline moves earlier, to 2 hours after the input, long past. The warning stands, and the act waits for its
  # acts= (R5 of v1.0-T03). The transcript is last written now, so it stays in the window of 3 hours when the turn's longer window ends.
  if (Test-Selected 'I28') { Invoke-IdleCase 'I28' {
    $b = Get-WholeNow
    $inputAt = $b.AddHours(-3)
    $turnEnd = $b.AddSeconds(25)
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $b.AddHours(8)))
    $null = Write-IdleTranscript 't1' @(New-IdleLine 'human' $inputAt) ([DateTime]::UtcNow)
    Write-IdleTurns @((New-IdleMilestone 'v1.0-T03' $turnEnd.AddHours(-3.5) 3.5))
    $p = Start-IdleKeeper 90 -Warn 30
    $warned = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'warning' }).Count -ge 1 } 40 $p
    $removedAt = 0.0
    if ($warned) {
      Write-IdleTurns @((New-IdleMilestone 'v1.0' $b.AddHours(-1) 40)) -Atomic
      $removedAt = Get-LocalSeconds ([DateTime]::UtcNow)
    }
    $done = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'acted' }).Count -ge 1 } 70 $p
    Stop-Watch $p
    $entries = @(Get-IdleEntries)
    $calls = @(Read-IdleCalls)
    $rel = @(Get-Releases @(Read-IdleCalls 'lease-calls.txt' 'cli'))
    $downs = @(Get-Downs $calls)
    $w = if ($entries.Count -ge 1) { $entries[0] } else { $null }
    $isW = $null -ne $w -and $w.Kind -ceq 'warning'
    Add-IdleCheck ($isW -and $w.Last -ceq (Format-IdleTime $inputAt) -and (ConvertFrom-IdleTime $w.Time) -lt $turnEnd) 'The first line is the idle warning, written while the turn runs, with last= the input''s time' -Plants 'ki04-no-warning' -Why (Get-IdleLogReason)
    $acts = if ($isW) { ConvertFrom-IdleTime $w.Acts } else { $null }
    $actsLocal = if ($isW) { Get-LocalSeconds $acts } else { 0.0 }
    $between = @($calls | Where-Object { $_.Prog -ceq 'op' -and ($_.Args -join ' ') -ceq 'status -All' -and (Get-GapSeconds $_.At $removedAt) -ge 0 -and (Get-GapSeconds $_.At $actsLocal) -lt 0 })
    Add-IdleCheck ($isW -and $between.Count -ge 1) 'At least one check ran status -All between the turn''s removal and the warning''s acts=, and made no release' -NoPlant 'the plant acts in the first such check, after the same status -All' -Why "Checks between: $($between.Count); a warning was written: $isW."
    $gap = if ($isW -and $rel.Count -ge 1) { Get-GapSeconds $rel[0].At $actsLocal } else { $null }
    Add-IdleCheck ($null -ne $gap -and $gap -ge 0) 'The first release is made at or after the warning''s acts= time, though the deadline has passed since the turn''s removal' -Plants 'ki28-act-before-acts' -Why "The gap was $(if ($null -eq $gap) { 'unknown: no warning line or no release' } else { $gap })."
    $downGap = if ($isW -and $downs.Count -ge 1) { Get-GapSeconds $downs[0].At $actsLocal } else { $null }
    Add-IdleCheck ($downs.Count -eq 1 -and (Format-Call $downs[0]) -ceq 'op down -All -Quiet' -and $null -ne $downGap -and $downGap -ge 0) 'down -All -Quiet runs once, at or after the warning''s acts= time' -Plants 'ki28-act-before-acts' -Why "downs: $($downs.Count); the gap was $(if ($null -eq $downGap) { 'unknown' } else { $downGap })."
    $acted = @($entries | Where-Object { $_.Kind -ceq 'acted' })
    Add-IdleCheck ($isW -and $acted.Count -ge 1 -and $acted[0].Released -eq 1 -and $acted[0].Of -eq 1 -and $acted[0].Down -eq 0 -and (ConvertFrom-IdleTime $acted[0].Time) -ge $acts) 'The idle acted line is written at or after the warning''s acts= time, with released=1 of=1 down=0' -Plants 'ki28-act-before-acts' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # I29. Input 3 hours ago and a ready lease: a warning (W is 30 seconds). The case then writes every lease as released, as a person's
  # `lease release` would, and leaves it so for 10 seconds, five check intervals: each of those checks finds no live lease, and forgets the
  # warning (R6 of v1.0-T03). Then it adds a new ready lease with the input still old. The keeper writes a second warning, and acts no sooner
  # than that one's acts=; with the first warning kept, it would act at the first one's acts=, which is 10 seconds or more earlier. The
  # case writes its leases file whole (a move over the file), so that no check reads a half-written one.
  if (Test-Selected 'I29') { Invoke-IdleCase 'I29' {
    $b = Get-WholeNow
    $inputAt = $b.AddHours(-3)
    $expires = Format-IdleTime $b.AddHours(8)
    Write-Leases @(New-ReadyRecord 'a' $expires)
    $null = Write-IdleTranscript 't1' @(New-IdleLine 'human' $inputAt) ([DateTime]::UtcNow)
    $p = Start-IdleKeeper 160 -Warn 30
    $warned = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'warning' }).Count -ge 1 } 40 $p
    if ($warned) {
      Set-IdleLeases @((New-ReleasedRecord 'a' $expires))
      $null = Wait-Until { $false } 10 $p
      Set-IdleLeases @((New-ReleasedRecord 'a' $expires), (New-ReadyRecord 'b' $expires))
    }
    $done = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'acted' }).Count -ge 1 } 90 $p
    Stop-Watch $p
    $entries = @(Get-IdleEntries)
    $rel = @(Get-Releases @(Read-IdleCalls 'lease-calls.txt' 'cli'))
    $ws = @($entries | Where-Object { $_.Kind -ceq 'warning' })
    $acts1 = if ($ws.Count -ge 1) { Get-LocalSeconds (ConvertFrom-IdleTime $ws[0].Acts) } else { $null }
    $acts2 = if ($ws.Count -ge 2) { Get-LocalSeconds (ConvertFrom-IdleTime $ws[1].Acts) } else { $null }
    Add-IdleCheck ((@($entries | ForEach-Object { $_.Kind }) -join ',') -ceq 'warning,warning,acted') 'idle.log holds, in order, the idle warning, a second idle warning for the new lease, and the idle acted line' -Plants 'ki04-no-warning', 'ki29-warn-outlives-leases' -Why (Get-IdleLogReason)
    $gap2 = if ($null -ne $acts2 -and $rel.Count -ge 1) { Get-GapSeconds $rel[0].At $acts2 } else { $null }
    Add-IdleCheck ($null -ne $gap2 -and $gap2 -ge 0) 'No lease is released before the second warning''s acts= time' -Plants 'ki29-warn-outlives-leases' -Why "The gap was $(if ($null -eq $gap2) { 'unknown: no second warning or no release' } else { $gap2 })."
    $near = @($rel | Where-Object { $null -ne $acts1 -and (Get-GapSeconds $_.At $acts1) -ge 0 -and (Get-GapSeconds $_.At $acts1) -lt 6 })
    Add-IdleCheck ($null -ne $acts1 -and $rel.Count -ge 1 -and $near.Count -eq 0) 'No lease is released at the first warning''s acts= time: none in the 6 seconds after it' -Plants 'ki29-warn-outlives-leases' -Why "Releases: $($rel.Count); releases in those 6 seconds: $($near.Count)."
    Add-IdleCheck ((($rel | ForEach-Object { Format-Call $_ }) -join '|') -ceq "cli lease release $(Get-TestId 'b')") 'Only the new lease is released, once: the lease released by hand is not live' -NoPlant 'the plant releases the same lease, sooner' -Why "Release calls: $($rel.Count)."
    $acted = @($entries | Where-Object { $_.Kind -ceq 'acted' })
    Add-IdleCheck ($acted.Count -eq 1 -and $acted[0].Released -eq 1 -and $acted[0].Of -eq 1 -and $acted[0].Down -eq 0) 'The idle acted line says released=1 of=1 down=0' -NoPlant 'the plant writes the same line, sooner' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # I30. A junction under <home>\.claude\projects, pointing at another folder inside the case's home (R8 of v1.0-T03); input 3 hours ago and
  # a live lease, so a keeper that skipped the link would warn and then act. A link is never followed and never skipped: every check fails
  # at step laptop with the link's reason, which names no path, and acts on nothing. The case makes the junction with New-Item and removes
  # it itself, the link alone, never its target.
  if (Test-Selected 'I30') { Invoke-IdleCase 'I30' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $base.AddHours(-3)
    $target = Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:caseHome.UserProfile 'link-target')
    New-Item -ItemType Directory -Force -Path $target | Out-Null
    $link = Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:caseHome.UserProfile '.claude\projects\proj-link')
    New-Item -ItemType Junction -Path $link -Target $target | Out-Null
    try {
      if (-not ((Get-Item -LiteralPath $link -Force).LinkType -ceq 'Junction')) { throw 'The junction was not made.' }
      $p = Start-IdleKeeper 8
      $code = Wait-Watch $p 120
    } finally {
      if (Test-Path -LiteralPath $link) { [IO.Directory]::Delete($link, $false) }
    }
    Add-IdleExit $code
    $entries = @(Get-IdleEntries)
    $calls = @(Read-IdleCalls)
    $allFail = $entries.Count -ge 1 -and @($entries | Where-Object { $_.Kind -ceq 'failed' -and $_.Step -ceq 'laptop' -and $_.HostName -ceq '' -and $_.Reason -ceq 'A link was found.' }).Count -eq $entries.Count
    Add-IdleCheck $allFail 'Every line is idle failed step=laptop reason=A link was found.' -Plants 'ki31-link-skipped' -Why (Get-IdleLogReason)
    Add-IdleCheck ((Get-Releases $calls).Count -eq 0 -and (Get-Downs $calls).Count -eq 0) 'Nothing is released and no host is stopped' -Plants 'ki31-link-skipped' -Why "Releases: $((Get-Releases $calls).Count); downs: $((Get-Downs $calls).Count)."
    Add-IdleCheck (Test-NoCalls) 'No stand-in is started' -Plants 'ki31-link-skipped' -Why "Calls recorded: $(Get-CallCount)."
    Add-IdleCheck ((Test-Path -LiteralPath $target -PathType Container) -and -not (Test-Path -LiteralPath $link)) 'The junction is removed and its target folder is left' -NoPlant 'the case''s own cleanup, which no plant changes' -Why 'The junction or its target is not as the case left it.'
    Add-IdleTripwires
  } }

  # I31. The default threshold is 8 hours (D137): no -IdleSeconds, input 7.5 hours ago, which the old 2 hours would have called idle, and a
  # live lease. The deadline is half an hour ahead, so no check writes a line or starts a program. The control runs the same fixture with
  # -IdleSeconds 7200, which warns, so the keeper was checking.
  if (Test-Selected 'I31') { Invoke-IdleCase 'I31' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $base.AddHours(-7.5)
    $p = Start-IdleKeeper 6 -Threshold 0
    $code = Wait-Watch $p 120
    Add-IdleExit $code
    Add-IdleCheck (@(Read-IdleLog).Count -eq 0) 'No line is written to idle.log: 7.5 hours of silence is inside the default 8 hours' -Plants 'ki32-default-two-hours' -Why (Get-IdleLogReason)
    Add-IdleCheck (Test-NoCalls) 'No stand-in is started' -Plants 'ki32-default-two-hours' -Why "Calls recorded: $(Get-CallCount)."
    $p2 = Start-IdleKeeper 40 -Tag 'watch2' -Threshold 7200
    $seen = Wait-Until { @(Get-IdleEntries | Where-Object { $_.Kind -ceq 'warning' }).Count -ge 1 } 40 $p2
    Stop-Watch $p2
    Add-IdleCheck $seen 'Control: with -IdleSeconds 7200 the same fixture warns, so the keeper was checking' -NoPlant 'control' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # I32. <home>\.claude itself a junction (L1 of D138, #0319), pointing at another folder inside the case's home that holds projects\proj-x
  # with input 3 hours ago, and a live lease, so a keeper that read through the link would warn and then act. Every check fails at step
  # laptop with the link's reason, and acts on nothing. The case writes the transcript as every case does, moves the whole .claude folder to
  # the target's name, and makes the junction at .claude with New-Item; it removes the junction itself, the link alone, never its target.
  if (Test-Selected 'I32') { Invoke-IdleCase 'I32' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-ReadyRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $base.AddHours(-3)
    $claude = Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:caseHome.UserProfile '.claude')
    $target = Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:caseHome.UserProfile 'claude-target')
    [IO.Directory]::Move($claude, $target)
    New-Item -ItemType Junction -Path $claude -Target $target | Out-Null
    try {
      if (-not ((Get-Item -LiteralPath $claude -Force).LinkType -ceq 'Junction')) { throw 'The junction was not made.' }
      if (-not (Test-Path -LiteralPath (Join-Path $claude 'projects\proj-x\t1.jsonl') -PathType Leaf)) { throw 'The transcript is not reached through the junction.' }
      $p = Start-IdleKeeper 8
      $code = Wait-Watch $p 120
    } finally {
      if (Test-Path -LiteralPath $claude) { [IO.Directory]::Delete($claude, $false) }
    }
    Add-IdleExit $code
    $entries = @(Get-IdleEntries)
    $calls = @(Read-IdleCalls)
    $allFail = $entries.Count -ge 1 -and @($entries | Where-Object { $_.Kind -ceq 'failed' -and $_.Step -ceq 'laptop' -and $_.HostName -ceq '' -and $_.Reason -ceq 'A link was found.' }).Count -eq $entries.Count
    Add-IdleCheck $allFail 'Every line is idle failed step=laptop reason=A link was found.' -Plants 'ki33-claude-followed' -Why (Get-IdleLogReason)
    Add-IdleCheck ((Get-Releases $calls).Count -eq 0 -and (Get-Downs $calls).Count -eq 0) 'Nothing is released and no host is stopped' -Plants 'ki33-claude-followed' -Why "Releases: $((Get-Releases $calls).Count); downs: $((Get-Downs $calls).Count)."
    Add-IdleCheck (Test-NoCalls) 'No stand-in is started' -Plants 'ki33-claude-followed' -Why "Calls recorded: $(Get-CallCount)."
    Add-IdleCheck ((Test-Path -LiteralPath (Join-Path $target 'projects\proj-x\t1.jsonl') -PathType Leaf) -and -not (Test-Path -LiteralPath $claude)) 'The junction is removed and its target folder is left' -NoPlant 'the case''s own cleanup, which no plant changes' -Why 'The junction or its target is not as the case left it.'
    Add-IdleTripwires
  } }
  # I33. A resident lease on swimcoach, a plain lease on itin, both hosts running, input 3 hours ago, and no -ResidentSeconds, so the default
  # cap (86400 seconds) is far off (R4, R5, R6 of D138): the plain lease is released, the resident one kept, `down -Host itin -Platform linux/arm64
  # -Quiet` stops the host that holds no resident lease, and swimcoach's host is left running. Every line counts the one resident lease kept.
  if (Test-Selected 'I33') { Invoke-IdleCase 'I33' {
    $base = [DateTime]::UtcNow
    $exp = Format-IdleTime $base.AddHours(8)
    Write-Leases @((New-IdleRecord 'a' $exp -Resident), (New-IdleRecord 'b' $exp -Project 'itin'))
    $null = Write-HumanTranscript $base.AddHours(-3)
    Set-IdleRunningHosts @('swimcoach', 'itin') $base
    $p = Start-IdleKeeper 60
    $done = Wait-ForActed $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $entries = $snap.Entries; $calls = $snap.Calls; $rel = $snap.Rel
    $w = if ($entries.Count -ge 1) { $entries[0] } else { $null }
    $a = if ($entries.Count -ge 2) { $entries[1] } else { $null }
    Add-IdleCheck ($null -ne $w -and $w.Kind -ceq 'warning' -and $w.Resident -eq 1) 'The first line is the idle warning, with resident=1' -Plants 'ki45-resident-count-zero', 'ki50-resident-counts-all' -Why (Get-IdleLogReason)
    Add-IdleCheck ($null -ne $a -and $a.Kind -ceq 'acted' -and $a.Released -eq 1 -and $a.Of -eq 1 -and $a.Down -eq 0 -and $a.Resident -eq 1) 'The second line is idle acted ... released=1 of=1 down=0 resident=1' -Plants 'ki34-resident-released', 'ki45-resident-count-zero', 'ki50-resident-counts-all' -Why (Get-IdleLogReason)
    Add-IdleCheck ((Get-CallJoin $rel) -ceq "cli lease release $(Get-TestId 'b')") 'Only the plain lease is released, with lease release <id>: the resident lease is kept' -Plants 'ki34-resident-released', 'ki42-resident-cap-low-default' -Why "Release calls: $($rel.Count)."
    $downs = @(Get-Downs $calls)
    Add-IdleCheck (@($downs | Where-Object { $_.Args -contains '-All' }).Count -eq 0) 'down -All is not run while a resident lease is live' -Plants 'ki35-down-all-with-resident' -Why "down calls: $($downs.Count)."
    Add-IdleCheck ((Get-CallJoin $downs) -ceq (Get-DownHostText 'itin')) 'Exactly one down is run, down -Host itin -Platform linux/arm64 -Quiet: swimcoach''s host, which holds the resident lease, is left running' -Plants 'ki36-resident-host-stopped', 'ki39-down-no-platform' -Why "down calls: $($downs.Count); the first has $(if ($downs.Count -ge 1) { $downs[0].Args.Count } else { 0 }) arguments."
    $ix = Get-OrderIndexes $calls
    Add-IdleCheck ($ix[0] -ge 0 -and $ix[1] -gt $ix[0]) 'Every release is made before the first down' -Plants 'ki48-down-hosts-first' -Why "The last release is at $($ix[0]) and the first down at $($ix[1])."
    $lines = @(Read-IdleLog)
    Add-IdleCheck ($lines.Count -ge 2 -and @(Get-IdentityLines $lines).Count -eq 0) 'No line holds a lease ID, an alias or a path' -Plants 'ki46-id-in-resident-line' -Why "Lines: $($lines.Count); lines holding an ID, an alias or a path: $(@(Get-IdentityLines $lines).Count)."
    Add-IdleTripwires
  } }

  # I34. Three running hosts, in status -All's order: zeta, swimcoach, alpha. A resident and a plain lease on swimcoach, a plain lease on zeta,
  # none on alpha. Input 3 hours ago. The two plain leases are released in the file's order. The hosts that hold no resident lease are stopped, in
  # status -All's order, which is not sorted: zeta, then alpha; swimcoach holds a plain lease too, and is not stopped (R4).
  if (Test-Selected 'I34') { Invoke-IdleCase 'I34' {
    $base = [DateTime]::UtcNow
    $exp = Format-IdleTime $base.AddHours(8)
    Write-Leases @((New-IdleRecord 'a' $exp -Resident), (New-IdleRecord 'b' $exp), (New-IdleRecord 'c' $exp -Project 'zeta'))
    $null = Write-HumanTranscript $base.AddHours(-3)
    Set-IdleRunningHosts @('zeta', 'swimcoach', 'alpha') $base
    $p = Start-IdleKeeper 60
    $done = Wait-ForActed $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $entries = $snap.Entries; $calls = $snap.Calls; $rel = $snap.Rel
    $a = if ($entries.Count -ge 2) { $entries[1] } else { $null }
    Add-IdleCheck ((Get-CallJoin $rel) -ceq "cli lease release $(Get-TestId 'b')|cli lease release $(Get-TestId 'c')") 'The two plain leases are released, in the file''s order, and the resident one is not' -Plants 'ki34-resident-released' -Why "Release calls: $($rel.Count)."
    $downs = @(Get-Downs $calls)
    Add-IdleCheck ((Get-CallJoin $downs) -ceq ((Get-DownHostText 'zeta'), (Get-DownHostText 'alpha') -join '|')) 'The downs are down -Host zeta, then down -Host alpha, each with -Platform linux/arm64 and -Quiet, and no down -All' -Plants 'ki35-down-all-with-resident', 'ki37-hosts-sorted', 'ki39-down-no-platform' -Why "down calls: $($downs.Count)."
    Add-IdleCheck (@($downs | Where-Object { $_.Args -contains 'swimcoach' }).Count -eq 0) 'swimcoach''s host, which holds the resident lease and a plain one, is not stopped' -Plants 'ki36-resident-host-stopped' -Why "down calls naming it: $(@($downs | Where-Object { $_.Args -contains 'swimcoach' }).Count)."
    Add-IdleCheck ($null -ne $a -and $a.Kind -ceq 'acted' -and $a.Released -eq 2 -and $a.Of -eq 2 -and $a.Down -eq 0 -and $a.Resident -eq 1) 'The acted line says released=2 of=2 down=0 resident=1' -Plants 'ki34-resident-released', 'ki45-resident-count-zero', 'ki50-resident-counts-all' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # I35. No live resident lease: a resident record released, a resident record ready but expired an hour ago, and one live plain lease. Neither
  # resident record is live, so the act is as today: the plain lease is released and `down -All -Quiet` runs once (R4); the lines count 0.
  if (Test-Selected 'I35') { Invoke-IdleCase 'I35' {
    $base = [DateTime]::UtcNow
    $exp = Format-IdleTime $base.AddHours(8)
    Write-Leases @((New-IdleRecord 'a' (Format-IdleTime $base.AddHours(-2)) -Resident -Released), (New-IdleRecord 'b' (Format-IdleTime $base.AddHours(-1)) -Resident), (New-IdleRecord 'c' $exp))
    $null = Write-HumanTranscript $base.AddHours(-3)
    Set-IdleRunningHosts @('swimcoach') $base
    $p = Start-IdleKeeper 60
    $done = Wait-ForActed $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $entries = $snap.Entries; $calls = $snap.Calls; $rel = $snap.Rel
    $w = if ($entries.Count -ge 1) { $entries[0] } else { $null }
    $a = if ($entries.Count -ge 2) { $entries[1] } else { $null }
    Add-IdleCheck ((Get-CallJoin $rel) -ceq "cli lease release $(Get-TestId 'c')") 'Only the live plain lease is released' -NoPlant 'no plant of the table changes which leases are live' -Why "Release calls: $($rel.Count)."
    $downs = @(Get-Downs $calls)
    Add-IdleCheck ((Get-CallJoin $downs) -ceq 'op down -All -Quiet') 'With no live resident lease, down -All -Quiet runs once and no down -Host' -Plants 'ki38-resident-any-state' -Why "down calls: $($downs.Count)."
    Add-IdleCheck ($null -ne $w -and $w.Kind -ceq 'warning' -and $w.Resident -eq 0 -and $null -ne $a -and $a.Kind -ceq 'acted' -and $a.Released -eq 1 -and $a.Of -eq 1 -and $a.Down -eq 0 -and $a.Resident -eq 0) 'The warning and the acted line say resident=0' -Plants 'ki38-resident-any-state' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # I36. A resident lease on swimcoach's linux/amd64 host, which is not running, and a plain lease on its linux/arm64 host, which is. A host is
  # held by its project and its platform (D91), so the resident lease holds the other host: the arm64 host is stopped, with its platform named
  # (R4: platform passing), and there is no down -All since a resident lease is live.
  if (Test-Selected 'I36') { Invoke-IdleCase 'I36' {
    $base = [DateTime]::UtcNow
    $exp = Format-IdleTime $base.AddHours(8)
    Write-Leases @((New-IdleRecord 'a' $exp -Platform 'linux/amd64' -Resident), (New-IdleRecord 'b' $exp))
    $null = Write-HumanTranscript $base.AddHours(-3)
    Set-IdleRunningHosts @('swimcoach') $base
    $p = Start-IdleKeeper 60
    $done = Wait-ForActed $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $entries = $snap.Entries; $calls = $snap.Calls; $rel = $snap.Rel
    $a = if ($entries.Count -ge 2) { $entries[1] } else { $null }
    Add-IdleCheck ((Get-CallJoin $rel) -ceq "cli lease release $(Get-TestId 'b')") 'Only the plain lease is released' -Plants 'ki34-resident-released' -Why "Release calls: $($rel.Count)."
    $downs = @(Get-Downs $calls)
    Add-IdleCheck ((Get-CallJoin $downs) -ceq (Get-DownHostText 'swimcoach')) 'Exactly one down is run, down -Host swimcoach -Platform linux/arm64 -Quiet: the resident lease of the amd64 host does not hold the arm64 one' -Plants 'ki35-down-all-with-resident', 'ki39-down-no-platform', 'ki40-host-by-project' -Why "down calls: $($downs.Count)."
    Add-IdleCheck ($null -ne $a -and $a.Kind -ceq 'acted' -and $a.Released -eq 1 -and $a.Of -eq 1 -and $a.Down -eq 0 -and $a.Resident -eq 1) 'The acted line says released=1 of=1 down=0 resident=1' -Plants 'ki45-resident-count-zero', 'ki50-resident-counts-all' -Why (Get-IdleLogReason)
    Add-IdleTripwires
  } }

  # I37. -ResidentSeconds 9000 and input 3 hours ago, past the cap (and past -IdleSeconds 7200): the act treats every lease as plain (R5). A
  # resident and a plain lease on swimcoach's running host. A warning first, with resident=0, then at least W later both leases released in the
  # file's order and `down -All -Quiet` once, after the last release, and the acted line with resident=0 (R6: 0 past the cap).
  if (Test-Selected 'I37') { Invoke-IdleCase 'I37' {
    $base = [DateTime]::UtcNow
    $exp = Format-IdleTime $base.AddHours(8)
    Write-Leases @((New-IdleRecord 'a' $exp -Resident), (New-IdleRecord 'b' $exp))
    $null = Write-HumanTranscript $base.AddHours(-3)
    Set-IdleRunningHosts @('swimcoach') $base
    $p = Start-IdleKeeper 60 -More @('-ResidentSeconds', '9000')
    $done = Wait-ForActed $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $entries = $snap.Entries; $calls = $snap.Calls; $rel = $snap.Rel
    $w = if ($entries.Count -ge 1) { $entries[0] } else { $null }
    $a = if ($entries.Count -ge 2) { $entries[1] } else { $null }
    Add-IdleCheck ($null -ne $w -and $w.Kind -ceq 'warning' -and $w.Resident -eq 0) 'The first line is the idle warning, with resident=0 past the cap' -Plants 'ki41-no-resident-cap', 'ki47-resident-n-past-cap' -Why (Get-IdleLogReason)
    Add-IdleCheck ((Get-CallJoin $rel) -ceq "cli lease release $(Get-TestId 'a')|cli lease release $(Get-TestId 'b')") 'Both leases are released, in the file''s order: past the cap the resident lease is released like a plain one' -Plants 'ki41-no-resident-cap' -Why "Release calls: $($rel.Count)."
    $downs = @(Get-Downs $calls)
    $ix = Get-OrderIndexes $calls
    Add-IdleCheck ((Get-CallJoin $downs) -ceq 'op down -All -Quiet' -and $ix[0] -ge 0 -and $ix[1] -gt $ix[0]) 'down -All -Quiet runs once, after the last release, and no down -Host' -Plants 'ki41-no-resident-cap' -Why "down calls: $($downs.Count); the last release is at $($ix[0]) and the first down at $($ix[1])."
    Add-IdleCheck ($null -ne $a -and $a.Kind -ceq 'acted' -and $a.Released -eq 2 -and $a.Of -eq 2 -and $a.Down -eq 0 -and $a.Resident -eq 0) 'The acted line says released=2 of=2 down=0 resident=0' -Plants 'ki41-no-resident-cap', 'ki47-resident-n-past-cap' -Why (Get-IdleLogReason)
    $gap = if ($null -ne $w -and $w.Kind -ceq 'warning' -and $rel.Count -ge 1) { Get-GapSeconds $rel[0].At (Get-LocalSeconds (ConvertFrom-IdleTime $w.Time)) } else { $null }
    Add-IdleCheck ($null -ne $gap -and $gap -ge 2.0) 'The first release is made at least W (2 seconds) after the warning line''s second: past the cap is warned first' -Plants 'ki49-cap-acts-unwarned' -Why "The gap was $(if ($null -eq $gap) { 'unknown: no warning line or no release' } else { $gap })."
    Add-IdleTripwires
  } }

  # I38. -ResidentSeconds is at least -IdleSeconds (R5). I38a: 7199 under -IdleSeconds 7200 is a usage error like the lane's others: exit 2, the
  # error's three lines asserted exactly as I24's are (the first is `agentspace-keeper: -ResidentSeconds is less than -IdleSeconds.`), the two usage lines, nothing on stdout, no idle line and no stand-in started; the fixture would warn, so a
  # keeper that accepted it would write a line. I38b: 7200, equal, is accepted: the keeper runs its passes and exits 0 (the input is 30 minutes
  # old, so nothing is written).
  if (Test-Selected 'I38a') { Invoke-IdleCase 'I38a' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-IdleRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $base.AddHours(-3)
    $p = Start-KeeperProcess @('-SshExe', $stub, '-Watch', '-MaxPasses', '1', '-IdleSeconds', '7200', '-ResidentSeconds', '7199') 'usage'
    $ended = $p.WaitForExit(60000)
    if (-not $ended) { Stop-OwnTree -Roots $p }
    Add-IdleCheck ($ended -and $p.ExitCode -eq 2) '-ResidentSeconds 7199 under -IdleSeconds 7200 exits 2' -Plants 'ki43-resident-below-idle-ok' -Why "Ended: $ended; exit code: $(if ($ended) { $p.ExitCode } else { 'none' })."
    $errPath = Join-Path $script:caseHome.StateDir 'usage.err'
    $errText = if (Test-Path -LiteralPath $errPath) { [IO.File]::ReadAllText($errPath) } else { '' }
    $message = '-ResidentSeconds is less than -IdleSeconds.'
    $want = (@("agentspace-keeper: $message") + $usageLines) -join "`n"
    # The program's name is not asserted (keeper.md, Command line), as in I24: agentspace-keeper and board-holder.ps1 are both taken for it.
    $got = (($errText -replace "`r`n", "`n").TrimEnd("`n") -split "`n" | ForEach-Object { $_ -replace '\A((?:Usage: |       )?)board-holder\.ps1', '${1}agentspace-keeper' }) -join "`n"
    Add-IdleCheck ($got -ceq $want) "-ResidentSeconds 7199 writes agentspace-keeper: $message, then the two usage lines, to stderr" -Plants 'ki43-resident-below-idle-ok' -Why "The error text had $(@($got -split "`n").Count) line(s); its first line $(if (@($got -split "`n")[0] -ceq "agentspace-keeper: $message") { 'matched' } else { 'did not match' })."
    $outPath = Join-Path $script:caseHome.StateDir 'usage.out'
    $outLen = if (Test-Path -LiteralPath $outPath) { (Get-Item -LiteralPath $outPath).Length } else { 0 }
    Add-IdleCheck ($outLen -eq 0 -and @(Read-IdleLog).Count -eq 0 -and (Test-NoCalls)) '-ResidentSeconds 7199 logs nothing: nothing on stdout, no idle line and no stand-in started' -Plants 'ki43-resident-below-idle-ok' -Why "Idle lines: $(@(Read-IdleLog).Count); stdout bytes: $outLen."
    Add-IdleTripwires
  } }
  if (Test-Selected 'I38b') { Invoke-IdleCase 'I38b' {
    $base = [DateTime]::UtcNow
    Write-Leases @(New-IdleRecord 'a' (Format-IdleTime $base.AddHours(8)))
    $null = Write-HumanTranscript $base.AddMinutes(-30)
    $p = Start-IdleKeeper 6 -More @('-ResidentSeconds', '7200')
    $code = Wait-Watch $p 120
    Add-IdleCheck ($code -eq 0) '-ResidentSeconds 7200, equal to -IdleSeconds 7200, is accepted: the keeper ends after its passes with exit 0' -Plants 'ki44-resident-equal-refused' -Why "The exit code was $code (-999 means it did not end in time)."
    Add-IdleCheck (Test-NoCalls) 'No stand-in is started: the input is 30 minutes old' -NoPlant 'a keeper that refuses the value starts no stand-in either; the exit check above holds the plant' -Why "Calls recorded: $(Get-CallCount)."
    Add-IdleTripwires
  } }

  # I39. Two resident leases (swimcoach's and itin's), one plain lease on itin, three running hosts (a third, alpha, holds no lease), input 3
  # hours ago: every warning and acted line counts the two resident leases the act leaves (R6), and none holds a lease ID, an alias or a path.
  if (Test-Selected 'I39') { Invoke-IdleCase 'I39' {
    $base = [DateTime]::UtcNow
    $exp = Format-IdleTime $base.AddHours(8)
    Write-Leases @((New-IdleRecord 'a' $exp -Resident), (New-IdleRecord 'b' $exp -Project 'itin' -Resident), (New-IdleRecord 'c' $exp -Project 'itin'))
    $null = Write-HumanTranscript $base.AddHours(-3)
    Set-IdleRunningHosts @('swimcoach', 'itin', 'alpha') $base
    $p = Start-IdleKeeper 60
    $done = Wait-ForActed $p
    $snap = Get-ActSnapshot
    Stop-Watch $p
    $entries = $snap.Entries; $calls = $snap.Calls; $rel = $snap.Rel
    $two = @($entries | Where-Object { $_.Kind -ceq 'warning' -or $_.Kind -ceq 'acted' })
    Add-IdleCheck ($two.Count -ge 2 -and @($two | Where-Object { $_.Resident -ne 2 }).Count -eq 0) 'Every idle warning and idle acted line says resident=2' -Plants 'ki45-resident-count-zero', 'ki50-resident-counts-all' -Why (Get-IdleLogReason)
    $a = if ($entries.Count -ge 2) { $entries[1] } else { $null }
    Add-IdleCheck ($null -ne $a -and $a.Kind -ceq 'acted' -and $a.Released -eq 1 -and $a.Of -eq 1 -and $a.Down -eq 0) 'The act releases only the plain lease: released=1 of=1 down=0' -Plants 'ki34-resident-released' -Why (Get-IdleLogReason)
    $downs = @(Get-Downs $calls)
    Add-IdleCheck ((Get-CallJoin $downs) -ceq (Get-DownHostText 'alpha')) 'Only alpha, which holds no lease, is stopped: down -Host alpha -Platform linux/arm64 -Quiet' -Plants 'ki35-down-all-with-resident', 'ki36-resident-host-stopped', 'ki39-down-no-platform' -Why "down calls: $($downs.Count)."
    $lines = @(Read-IdleLog)
    Add-IdleCheck ($lines.Count -ge 2 -and @(Get-IdentityLines $lines).Count -eq 0) 'No line holds a lease ID, an alias or a path' -Plants 'ki46-id-in-resident-line' -Why "Lines: $($lines.Count); lines holding an ID, an alias or a path: $(@(Get-IdentityLines $lines).Count)."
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
