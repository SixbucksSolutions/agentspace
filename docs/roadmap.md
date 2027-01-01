# agentspace roadmap

RFC 2119 keywords; the capitals are load-bearing.

**Where agentspace is going, from the shipped MVP (v0.01) to 1.0, and past it to ideas that may
never happen.** The reasoning behind each choice is in [decisions.md](decisions.md); the work itself
is on the `agentspace` localswim board, cited here as card numbers. **The Backlog MUST match this
page** (Terry, 2026-11-17: "Backlog needs to be accurate at all times"), so a change to either
changes both.

## The vision

**Terry, 2026-11-16: "a whole mini IaaS platform and API that you own"**, where "you" is the agent
working in this repo.

**Projects ask agentspace for compute, and agentspace decides where it runs.** A project requests a
lease and gets back a way to SSH in. It never knows or cares whether that lands on bare metal,
Azure, EC2, a Fargate container or anything else (D1). That freedom is the point: hosting choices
change as Terry's needs and cost tolerance change, and no client changes with them.

**Terry, 2026-11-17: scale horizontally.** A project asks for agent capacity with its platform,
profile, execution plan (stories laid out over turns) and staffing plan (how many subagents per
story, and each one's model and effort). agentspace gives it a host of its own, big enough to run
that plan (D25, D27). That is 1.0.

## v0.01: the MVP, shipped

**Done 2026-11-17: a project on the laptop gets an SSH host alias from `agentspace lease create`,
on one Graviton EC2 box, through a contract that will not change when the backend does.** Epics
#0001 to #0003, 17 stories, all merged; in E3.03 a swimcoach agent worked a card on its board from
a lease. Where it stands is [handoff-mvp.md](handoff-mvp.md), and the contract is
[lease-api.md](lease-api.md).

**Punted from the MVP, and where each went:**

| Punted | Now |
|---|---|
| Project isolation | A host per project, v0.07 (D25) |
| Lease-based idle stop | v0.08 |
| Size limits | Size classes, v0.09, sized from a plan in v0.10 |
| A second host and placement | A host per project, v0.07 |
| A per-lease worktree | After 1.0 (#0005) |
| Revocation | v1.28 (#0338), moved from v1.10 by D181 (#0010), renamed by D185, D186, D190, D201, D205, D267 and D270 |
| A hosted API | After 1.0 (#0011) |

## The road to 1.0

**Many small releases, one epic each, taken in order (D26).** Terry moved them into Ready For Work on
2026-11-17, and v0.04 (#0030) on 2026-11-18. v0.13 (#0081) was created there the same day, when
Terry placed Windows hosts before 1.0, and folded into v0.12 (#0051) on 2026-11-19. Each is broken
into stories only
when Terry says so (D14).

| Release | Epic | What | Done when |
|---|---|---|---|
| **v0.02** | #0045 | **Done 2026-11-18** (nine stories in five turns; [handoff-v0.02.md](handoff-v0.02.md)). **Unattended leases.** The gaps E3.03 found: #0042 (the desktop app clears the board forwards), #0044 (a dead client keeps them), #0028 (the token push rides Terry's own SSH entry). Then the box runs in the laptop's time zone (D32), and the keeper recovers from its own crash and from a dead holder, one keeper at a time (D30) | A desktop-app session on a lease reaches the board with nothing started by hand, and reports times in Terry's zone |
| **v0.03** | #0046 | **Done 2026-11-18** (four stories in three turns; [footprint.md](footprint.md), [the measured run](runs/e0.03-t02-s01.md)). **Measure what an agent uses.** CPU and memory per agent, and everything under it, while real stories run | A per-agent footprint table, measured on agentspace's own v0.04 turn |
| **v0.04** | #0030 | **Done 2026-11-18** (seventeen stories in six turns; [vision.md](vision.md), [lease-api.md](lease-api.md) and `schemas/`, [operator.md](operator.md), [state.md](state.md), [driver.md](driver.md), [keeper.md](keeper.md), [conformance.md](conformance.md) and `conformance/`; both final clean-room readers said yes, [the final pass](runs/e0.04-t06-s01.md)). **Clean-room spec package.** A vision doc and specs for every interface, so the rewrite never reads the prototype's code (D20) | A reviewer who cannot read the code agrees a drop-in could be built from them |
| **v0.05** | #0054 | **Done 2026-11-19** (fifteen stories in five turns; [handoff-v0.05.md](handoff-v0.05.md), the Cargo workspace in `crates/`, [the conformance run](runs/e0.05-t04-s01.md), 786 passed, and [the install through the real box](runs/e0.05-t05-s01.md)). **The lease CLI in Rust** (D28), contract v0 unchanged (D38): the portable core on the box, measured; the Windows file layer; the driver and the commands; the full conformance run; the install, now the `agentspace` on Terry's `PATH` | The Rust CLI meets lease-api.md and replaces the PowerShell one, as the installed `agentspace` (D37, D38) |
| **v0.06** | #0055 | **Done 2026-11-20** (twenty-six stories in six turns; [handoff-v0.06.md](handoff-v0.06.md), [the measured turn](runs/e0.06-t02-s08.md), [the conformance run](runs/e0.06-t04-s01.md), 1,439 passed, [the cutover](runs/e0.06-t05-s01.md), [the deploy fix](runs/e0.06-t05-s02.md) and [the prototype's removal](runs/e0.06-t06-s01.md)). **The operator in Rust; PowerShell retired** (D41, D42): the operator, the ProxyCommand and the keeper as Rust programs, installed on Terry's laptop with his ssh entry and keeper task cut over, and every PowerShell and `cmd` file of the prototype removed | A lease connects through the Rust ProxyCommand, and no PowerShell is left in the product |
| **v0.07** | #0047 | **Done 2026-11-21** (twenty-one stories in six turns; [handoff-v0.07.md](handoff-v0.07.md), [the whole-suite run](runs/e0.07-t04-s04.md), 2,640 passed, [the first new host, live](runs/e0.07-t05-s01.md) and [an agent on it](runs/e0.07-t06-s01.md); defects #0163 and #0164 and hardening #0166 and #0167 carried in Backlog). **A host per project** (D25). One size, one platform | A second project's first lease creates its own host and works a card there |
| **v0.08** | #0048 | **Done 2026-11-23** (twenty-one stories in six turns; [handoff-v0.08.md](handoff-v0.08.md), [the whole-suite run](runs/e0.08-t04-s04.md), 2,640 passed, [the install and host-side checks](runs/e0.08-t05-s01.md), and the lifecycle live on [the box](runs/e0.08-t06-s01.md) and [agentspace's host](runs/e0.08-t06-s02.md); findings #0195 and #0196). **Host lifecycle and cost guard.** A host runs only while its project holds a live lease | The last release stops the host, and no host can run unnoticed |
| **v0.09** | #0049 | **Done 2026-11-24** (thirteen stories in five turns; [handoff-v0.09.md](handoff-v0.09.md), [the whole-suite run](runs/e0.09-t04-s03.md), 3,378 passed, and the install and the sizes live on [agentspace's host and the box](runs/e0.09-t05-s01.md), no finding; #0209 met by #0210). **Size classes.** `s` to `xl`, set by resizing a stopped host | `--size l` gets a bigger host, sized from v0.06-T01's whole compiling turn (D64, D65) |
| **v0.10** | #0050 | **Done 2026-11-25** (fifteen stories in five turns; [handoff-v0.10.md](handoff-v0.10.md), [the whole-suite run](runs/e0.10-t04-s03.md), 4,599 passed, and [the install and the plan check](runs/e0.10-t05-s01.md), no finding and no instance started; #0225 and #0227 met). **Plan-sized leases; contract v1.** Peak concurrency times footprint picks the size (D27, D73): half a vCPU and 2 GiB per agent at once | Two plans of different peak concurrency get different sizes |
| **v0.11** | #0052 | **Done 2026-11-26** (thirteen stories in five turns, #0231 to #0243, every turn on the laptop and no instance started; D83 to D89, and its plan is #0052's own plan block; [handoff-v0.11.md](handoff-v0.11.md), [the whole-suite run](runs/e0.11-t04-s03.md), 6,208 passed, and [the install and the board check](runs/e0.11-t05-s01.md), a board lease equal to its `--plan` twin; #0229, #0230 and #0243 met; contract v2). **Plan from the board.** The plan is read from the project's localswim epic | Naming an epic is enough to get a sized lease |
| **v0.12** | #0051 | **Done 2026-11-28** (twenty-six stories in seven turns, #0245 to #0267, #0273, #0276 and #0277; D91 to D104, and its plan is #0051's own plan block; [handoff-v0.12.md](handoff-v0.12.md), [the whole-suite run](runs/e0.12-t04-s05.md), [linux/amd64's live check](runs/e0.12-t05-s01.md), [windows/amd64's](runs/e0.12-t05-s02.md) and [its clean rerun](runs/e0.12-t07-s01.md), a new Windows host ready with no hand step; `agentspace-operator retire` (D104); #0228, #0192, #0193, #0195's fix, #0244 and #0268 met). **`linux/amd64` and `windows/amd64`**, the second and third platforms, in parallel (D4, D13, D26). One shared turn makes the driver serve more than one platform, with a seam per platform; then a `linux/amd64` track and a Windows track (a Windows host, its lease identity and its host agent) run side by side | `--platform linux/amd64` gives a ready lease, and `--platform windows/amd64` gives a ready lease where an agent works a card |
| **v1.0** | #0053 | **A real project runs an epic on a plan-sized host**. Its T00, run ahead of its layout, moves every host to us-east-2 (D107, D111), with the stable alias and memory in the console. Then (D123 to D125, D127, D128): T01 makes measurement trustworthy and adds swap; T02 hardens the keeper and operator; T03 enforces D122 in the keeper and sizes plans from measured load on latest-generation C, M or R; T04 ends the box, so swimcoach gets `agentspace-host-swimcoach`, and T05 removes the last of the box's code once its stack is deleted, and lets a new host provision at the default (D132). Q19 is closed (D123). The real project is ItineraryWatch, on `linux/arm64` (D105, D106) | A real project other than agentspace works a multi-turn epic through it |

**Why this order:**
- **v0.02 and v0.03 come first** because they are small, mostly on the box, and fix what blocks real
  use today. v0.03's numbers are what v0.09 and v0.10 size from, once v0.09 has measured them
  again on a turn that compiles (D33).
- **The Rust rewrite (v0.04 to v0.06) comes before the hosts**, because every release from v0.07 on
  rewrites the driver, and doing that in PowerShell first would mean writing it twice (D28).
- **A host per project comes before sizes and plans,** because a size means nothing until a project
  has a host of its own to size.
- **Plan from the board comes before `linux/amd64`** (Terry, 2026-11-19, D26), so agentspace is
  feature complete on one platform before it turns to others. Neither needs the other's code, since
  a plan read from an epic names no platform, but they run in serial: on the board #0052 blocks
  #0051, and #0051 blocks #0053 (Terry, 2026-11-19, 4:35pm Pacific, moving v0.11's link from v1.0
  to v0.12), so the releases from v0.10 to v1.0 are one chain (AGENTS.md, The board).
- **Both new platforms are one release, built in parallel** (Terry, 2026-11-19, D26). Windows
  needs the driver to serve more than one platform, not the amd64 host, so that is v0.12's shared
  first turn, and the two platforms' tracks run side by side after it. Terry placed Windows before
  1.0 on 2026-11-18: agentspace is a multi-platform service (D4). It was v0.13 (#0081) until it
  was folded in, and v0.13 is not used.

**Two version numbers, kept apart (D26):** the release (v0.02 and on) and the lease contract
(lease-api.md). Contract v0 stands until v0.10, the first release that changes an output.

**Hardening that rides with a release:**
- #0029 and #0041 (the lease CLI's) are carried into v0.04's specs and met by v0.05.
- #0027, #0034, #0066 and #0068 (the operator's) are carried into v0.04's specs and met by v0.06.
- #0043 (the CloudWatch backstop) is OBE by v0.08: the backstop stays, lengthened from 3 hours to 24 (D58), behind the guard's lease-based stop.
- #0064 (a release leaves the lease's open connections up, found in E0.02-T03-S01) is met by v0.08, shown live with Terry's desktop-app session in E0.08-T06-S02; a proxy that outlived the release by seconds is #0196.
- **The open defects and hardening are folded into the epics that carry them, and their cards
  archived** (Terry, 2026-11-23; D72): #0189, #0191, #0196, #0137's last part and #0195's decision into v0.10 (#0050);
  #0192, #0193, and #0195's build if it is code, into v0.12 (#0051); #0190, #0082 and #0109 into
  v1.0's first turn (#0053), before the real project measures its own turn. #0027 (OBE by v0.06)
  and #0194 (met) are Completed.
- **v0.10's follow-ups are folded the same way** (Terry, 2026-11-25; D82): #0229 (the ProxyCommand
  connects an alias that is not ready) and #0230 (a conformance helper's unmasked log lines) into
  v0.11 (#0052); #0228 (one walk ends a chain of clients) into v0.12 (#0051). #0225 and #0227, met
  in v0.10-T03, are Completed.
- **#0243 (conformance quotes captured output without a full mask, carded in v0.11-T04) is a story
  of v0.11-T05**, E0.11-T05-S02 (Terry, 2026-11-26: "Let's pull risk early"; D89's change during
  v0.11-T05), met by #176 and Completed.
- **#0244 (two places conformance prints captured output unmasked outside a reason: the harness's
  start failure and the keeper's re-print of a child run; found in #0243's review, v0.11-T05) is
  folded into v0.12 (#0051)**, for its conformance turn, and archived (Terry, 2026-11-26: "fold
  0244 into v0.12"; D90).
- #0209 (the lease CLI's isolation guard saw its moved home created once under load, found at
  v0.09-T02's close) is carried into v0.09-T03 as #0210 (D71's change).
- #0110 (conformance hardening found in v0.05-T04: checks at the call, and the cases the suite
  lacks, among them #0029 point 2 and #0083 point 1) rides with v0.06 (#0055), which leans on the
  same harness.

## v1.1: hardening after 1.0

**Terry, 2026-12-02: the architect triaged the Backlog, and v1.1 (#0329) takes its top three**
(D133). The epic is in In Progress on his word, and its stories wait in Ready For Work. **Laid out
as one turn, T01, 3 hours on the laptop, the three side by side** (D134; Terry, 2026-12-02: "Lay out
v1.1"); its plan is #0329's plan block and [plans/v1.1.json](plans/v1.1.json).

| Card | What |
|---|---|
| #0283 | E1.1-T01-S01: a host's instance role narrowed to Session Manager's calls, and IMDSv2 required, so project agents on a host cannot read Parameter Store across the account (D119, deferred to after 1.0, now here) |
| #0324 | E1.1-T01-S02: a holder record that fails keeper.md's item 1 is removed, as keeper.md says, or keeper.md changed to say it is left, by the architect's ruling first |
| #0326 | E1.1-T01-S03: the reporter starts a milestone's active hours at 0 when its start changes, so a restarted turn needs no new name |
| #0341 | E1.1-T02-S01: no idle shutoff shorter than 8 hours, as the repository's defaults: the keeper's `-IdleSeconds` 28800 and both `idle.conf` files at 480 (D137; Terry, 2026-12-02: "Yes, add it") |

**Done when:** all four are merged and installed, each to its own card's "Done when".

**Where it stands:** all four are merged, #0341 last, at 9:17pm Eastern on 2026-12-02 (PR #224), and the
epic is in Ready For Review. All four are installed: #0283, #0324 and #0326 ([runs/v1.1-t01.md](runs/v1.1-t01.md), The install);
#0341 was installed at 9:00am Eastern on 2026-12-03 ([runs/v1.1-t02.md](runs/v1.1-t02.md), The install).

## After v1.1: v1.2 to v1.33

**Terry, 2026-12-02: the Backlog is release epics, not loose cards** (D136). The architect
triaged every card into eight releases, most pressing first. Each folds its cards in whole, and
each `blocks` the next, from v1.1, so they run in serial. None is broken into stories until Terry
says so. Eight cards that v1.0 had already met went to Ready For Review, for his approval. **The
eight epics moved to Ready For Work on 2026-12-03** on Terry's word, once v1.1 was at a clean stop
(D136's change). **v1.2 was laid out on Terry's word the same day** (D138): two turns on the
laptop, eight stories (#0346 to #0353), its plan in [plans/v1.2.json](plans/v1.2.json); #0330's
resident-lease design was approved (Q25). **v1.2 is done:** all 11 stories merged (T01 to T04,
the last #0350 at 12:56am Eastern, 2026-12-06), installed that night with their live checks, and
approved into Completed by Terry at 12:30pm Eastern the same day; its handoff is
[handoff-v1.2.md](handoff-v1.2.md). **v1.3 was laid out on Terry's word on 2026-12-06** (D141,
D142): twelve stories (#0366 to #0377) in three turns, T01 on the laptop beside T02 on EC2, then T03
on EC2, its plan in [plans/v1.3.json](plans/v1.3.json). All three turns ran that day, and every
story merged by 6:34pm Eastern; Terry moved v1.3 to Completed by 6:55pm, its run records
[v1.3-t01.md](runs/v1.3-t01.md), [v1.3-t02.md](runs/v1.3-t02.md) and [v1.3-t03.md](runs/v1.3-t03.md).
The cards its turns found are folded into v1.4 and v1.5 (D143).
**On 2026-12-11 a new release, v1.05 (#0434), went in after v1.4, and the releases after it moved
down one, named with two digits from v1.05** (D154; Terry: "Go double digit, so 1.05 through
1.10"): v1.05 is D153's work, a lease that means a running host, laid out as two turns.
**On 2026-12-13 another new release, v1.06 (#0441), went in after v1.05, and the releases after it
moved down one again** (D159; Terry: "Let's bump v1.06+ up to 1.07+ and create a 1.06 multi-turn
epic for this"): v1.06 is #0440, a lease ready in a minute, laid out as two turns (D160).
**On 2026-12-14 v1.07's 28 folded cards became three releases, and the releases after them moved
down two** (D164; Terry: "Yeah, split into 2+ multi turn epics, pushing existing 1.08+ up as needed
to make room"): v1.07 (#0452) is checks that hold, laid out as two turns (D165, D166), its plan in
[plans/v1.07.json](plans/v1.07.json); v1.08 (#0453) is leases and hosts you can trace, laid
out on 2026-12-15 as two turns (D171, D172), its plan in [plans/v1.08.json](plans/v1.08.json); and v1.09
(#0334) keeps the sampler, laid out on 2026-12-17 as two turns (D177, D178) and a third (D180), its
plan in [plans/v1.09.json](plans/v1.09.json).
**On 2026-12-19 a new release, v1.12 (#0499), Codex support, went in after v1.11, and the releases
after it moved down one** (D185; Terry: "let's create a new 1.12 and call it codex support. existing
1.12+ shift up to 1.13+"): #0337 is v1.13 and #0338 is v1.14. It is not laid out.
**On 2026-12-22 another, v1.12 (#0501), Fail fast, went in ahead of Codex support (D186): #0499 is v1.13,
#0337 is v1.14 and #0338 is v1.15.**
**On 2026-12-23 another, v1.13 (#0508), Fixes from real use, went in ahead of Codex support** (D190; Terry: "yeah
let's turn those into 1.13 and renumber the rest please"): #0499 is v1.14, #0337 is v1.15 and #0338 is v1.16.
It was laid out the same day, in one turn (D191, D192), with Terry's #0509 and #0510 added and #0505 dropped.
**v1.14 was laid out on 2026-12-25** (D197, D198).
**The same day a new release, v1.15 (#0536), GPU instance types, went in after v1.14, and the releases after it moved down one** (D201; Terry:
"push 1.15 and 1.16 up a version. The new 1.15 is 'support GPU instance types'"): #0337 is v1.16 and #0338 is v1.17. It was laid out that evening (below).
**v1.16's Windows work moved into v1.15 the same day** (D202), since Unreal's hosts are Windows.
**#0537, Terry's own card, was folded into v1.16 the same day** (D203): the laptop's message queue gives way to Amazon SNS and SQS.
**That evening a new release, v1.16 (#0543), actual long-lived AWS logins, went in after v1.15, and the releases after it moved down one** (D205; Terry: "Let's
make _actual_ long lived logins be 1.16 and push 1.16+ down"): #0337 is v1.17 and #0338 is v1.18. It was laid out on 2026-12-27 (D215, D216), its plan in [plans/v1.16.json](plans/v1.16.json).
**v1.17 is a new release, Rightsize storage on lease grab/release (#0614)** (Terry, 2026-12-27; D224). **v1.18 is More than one host a project (#0615)** (Terry, the same day; D225). Then #0337 is v1.19 and #0338 is v1.20.
**From the same evening v1.17 is a small release, A boot disk is fast where it matters (#0620)** (D227), and each of those four moved down one: #0614 is v1.18, #0615 v1.19, #0337 v1.20 and #0338 v1.21. None of the five is laid out. **From 2026-12-28** v1.18 is Tests that tell the truth (#0623), and the table below has each release's number of today (D231 to D233, D236, D240 to D243).
**v1.15 was laid out the same evening** (D206, D207), in two turns, its plan in [plans/v1.15.json](plans/v1.15.json).

| Release | Epic | What | Cards |
|---|---|---|---|
| **v1.2** (done) | #0331 | **The keeper and hosts act safely.** The resident lease the idle backstop leaves alone (D135), the backstop's own reads, a holder start misreported, T class refused at `-InstanceType`, a host without swap saying so, and two unmasked prints | #0330, #0316, #0319, #0269, #0314, #0325, #0270; found in v1.1 and folded at its turns' close (D136): #0339, #0340, #0342, #0343, #0344, #0345; found in v1.2-T01 and folded at its close: #0355, #0356 |
| **v1.3** (done) | #0332 | **Conformance and state hygiene.** Processes found by identity alone, a throwaway home that cannot land at a literal path, a plant per rule, an elevated run that skips, one anchors checker, and the replace's waits as state.md says | #0309, #0311, #0312, #0318, #0321, #0323, #0305, #0310; found in v1.2-T01 and folded at its close: #0354; found in v1.2-T04 and folded at its close: #0360, #0361, #0363, #0364, #0365 |
| **v1.4** (done) | #0333 | **The box's last traces removed** after D128: the one-variant `Target`, operator.md's "the box", a bare-alias placeholder and the last wording; **and v1.3's test hygiene** (D143): flakes, a fallback's long form, leftover homes, a closed pipe's panic, warning noise and a leaning test | #0320, #0322, #0327, #0328; found in v1.3 and folded at its close (D143): #0378, #0379, #0380, #0382, #0383, #0386, #0387, #0388 |
| **v1.05** (done) | #0434 | **A lease means a running host** (D153): `ready` only when its host takes SSH, the host stopped at the last release, and a lease released after an hour with no proof of life. Terry approved it into Completed on 2026-12-12; its run records are [v1.05-t01.md](runs/v1.05-t01.md) and [v1.05-t02.md](runs/v1.05-t02.md) | Laid out as #0429 to #0433, in two turns (D154) |
| **v1.06** (done) | #0441 | **A lease ready in a minute** (D159, D160): why ssh, scp and aws calls stall inside a detached provisioning run, and a quick start for a host already provisioned, which starts it and waits for SSH without a full run; the full run's fingerprint is Q30 | #0440; laid out as #0442 to #0444, in two turns (D160) |
| **v1.07** (done) | #0452 | **Checks that hold** (D164, D165): formatting that fails on `main`, rustdoc links, committed plants that no longer apply, a conformance file that prints FAIL and exits 0, two repository checks that miss forms they claim, keeper cases that fail under load, and comments and conformance rows that no longer agree with the code | Moved from #0334 (D164): #0448, #0417, #0427, #0435, #0426, #0428, #0437, #0450, #0422, #0424, #0449, #0419, #0425; laid out as #0454 to #0460, in two turns (D165, D166) |
| **v1.08** (done) | #0453 | **Leases and hosts you can trace** (D164, D171, D172): a host started with no lease by a caller no log names, a lease touch that reaches the host, an unthrottled keeper and a bounded proof check, a full run's repeated waits, a quick start that is not too strict, the ssh proxy's second read, and R15's record of the last walk | Moved from #0334 (D164): #0451, #0446, #0445, #0436, #0438, #0439, #0420, #0423; found after v1.07-T02 and folded at T03's close (D170): #0467; found in v1.08-T01 (D173, D174): #0475, #0476; laid out as #0468 to #0474, #0477 and #0478, in two turns (D172, D175), all nine merged by 2026-12-16 |
| **v1.09** (done) | #0334 | **Measurement to size from** (D131's F1): work that outlives its session, swap on the host line, and the agents join; and the sampler's own box tests that fail under load (D143); its other 21 cards moved to v1.07 and v1.08 (D164) | #0298, #0304, #0300, #0299; found in v1.3 and folded at its close (D143): #0381, #0384, #0385; found in v1.08-T02 (D176): #0479; found in v1.09-T01 (D179): #0485; laid out as #0480 to #0484, in two turns (D178), and #0486, the third (D180), all six merged by 2026-12-17; #0299, a cgroup per session, dropped by Terry (Q31) |
| **v1.10** (done) | #0335 | **Credentials and trust**, after v1.1's role (#0283): a GitHub token per project, pushed to its hosts, and the CA's trust on each host. Laid out by D181 and D182: one turn, T01, of five stories, #0487 to #0491; revocation (#0010) moved to v1.13 | #0009, #0032 |
| **v1.11** (done) | #0336 | **Hosts anywhere**: switching regions as a config change (Terry travels), hosts spread over zones, and a smaller image; laid out by D183 and D184 | #0280, #0315, #0317, #0492 (D176's fold); #0014 moved to v1.13 (D183) |
| **v1.12** (done) | #0501 | **Fail fast** (D186 to D188): a lease command says at once when the laptop's AWS sign-in has expired, and leaves no lease, in place of one that stays pending. Its run record is [v1.12-t01.md](runs/v1.12-t01.md). And a board connection that never comes up ends itself (D189; [v1.12-t02.md](runs/v1.12-t02.md)) | Laid out as #0502 and #0504 (#0503), in two turns (D188, D189), both merged 2026-12-22 |
| **v1.13** (done) | #0508 | **Fixes from real use** (D190 to D192): a real gh on every new Linux host, a board that comes back however often a host asks for it, an idle check that does not give up on a slow listing, an AWS sign-in that lasts 90 days, with commands to a host sent through a small AWS role (D195), and projects created with one command | #0500, #0506, #0507; Terry's #0509 and #0510; #0505, dropped by Terry (D191); laid out as #0511 to #0515, #0509 and #0510, in one turn (D192); Terry's #0518, a `2xl` lease size (D193), and #0519, the name a session connects to (D194), added to it on 2026-12-24 |
| **v1.14** (done) | #0499 | **Codex support** (D185; laid out by D197 and D198 as two turns of twelve stories, #0522 to #0533, and by D204 a thirteenth, #0538): Codex's work as proof of life, its sign-in on a host, agentspace's rules where Codex reads them, its route to agentspace's keeper, its sandbox, and the sampler's count; and [using-agentspace.md](using-agentspace.md) for both agents | #0516, #0520 and #0521, found in v1.13-T01 (D196); its own findings are in its description |
| **v1.15** | #0536 | **Support GPU instance types** (D201): a lease can ask for a Windows host with an NVIDIA GPU, on AWS's g6 and g6e instances, with a signed-in desktop that can be seen, and disks a project adds; **and Windows hosts, finished** (D202): the idle check's first boot, the keeper's read of a Windows host, Windows Update, sync's text, and the project's GitHub token there | Asked for by Terry, 2026-12-25; #0274, #0313, #0275, #0272, moved from #0337 by D202; laid out as #0544 to #0559, in two turns (D206, D207), with #0560 to #0562 added (D208) |
| **v1.16** | #0543 | **Actual long-lived AWS logins** (D205): every AWS call agentspace makes works for as long as the sign-in lasts, shown past 12 hours and past 28, and a refusal caused by an old sign-in says so | #0540, #0541 and #0542, found in v1.14's live check, P0 on Terry's word, with #0604 and #0605; laid out by D215 and D216; and a lease's memory and disks (D217 to D219), #0606 to #0611 |
| **v1.17** | #0620 | **Every disk at AWS's cheapest speed** (D227 W5, W6), boot and data; a Windows boot disk's too if a first set-up there is no slower: a restart is not, on either system. Laid out by D234 as one turn of two stories, #0624 and #0625 | Terry, 2026-12-27; found in #0609 |
| **v1.18** | #0623 | **Tests that tell the truth** (D233): a Windows check runs whole on an EC2 test host, a red test means that something is wrong and a green one that it is right, 13 cards folded in. It comes first since every release after it has large Windows checks. Laid out by D239 as one turn of eight stories, #0629 to #0636 | Terry, 2026-12-28: "yes recommendation approved" |
| **v1.19** | #0639 | **From a new host to work running on it, much faster** (D240): 7 minutes on Linux, 9 on Windows, 16.5 with a GPU and 3.5 for a changed size today; the aims are 2, 4, 8 and under 1. Laid out by D245 as two turns of eight stories, #0646 to #0653, with no image in it (D244) | Terry, 2026-12-28: "Faster from EC2 create to running workloads"; #0587, from v1.29 |
| Before v1.20 | #0660 | **The laptop and every Windows host on the latest stable PowerShell** (D246 T2): a preparation that blocks v1.20 | Terry, 2026-12-29 |
| **v1.20** | #0641 | **A lease gets its host, or says at once why not, and Terry is told** (D241, D242): AWS having no room is said and tried again, nothing is left running, no lease waits for what cannot come, two commands at once do not fail each other, and an error keeps its number. What needs him is a line in the keeper's session or a card in Needs Terry (D252 A19). **Laid out as one turn of ten stories, #0678 to #0687** (D253) | #0565, #0621, #0569, #0603, #0563, #0498, #0589, #0590 and #0628; on 2026-12-28 AWS had no room for three hosts |
| **v1.21** | #0658 | **Nothing of ours needs the old Windows PowerShell, and a new one arrives in days** (D246): 5.1 only where nothing else is there yet, and a way for each new stable version that never breaks a host. **Laid out on 2026-12-30** (D255, D256), one turn of six stories, #0698 to #0703 | Terry, 2026-12-29: "I'd like to be an early adopter" |
| **v1.22** (installed) | #0640 | **Fast disks for a project that asks** (D228, D241): a lease gets a machine with its own NVMe disks by one word, if a real build of ours is shown to be faster on one. **Laid out on 2026-12-30** (D257, D258), two turns of seven stories, #0708 to #0714, the second only if the first says yes | Terry, 2026-12-27; from v1.17 on no lease can ask for a fast disk |
| **v1.23** | #0615 | **More than one host a project** (D225): a lease names its project, its hostname and its OS/arch, and nothing else is in it. **Laid out on 2026-12-30** (D259, D260), two turns of nine stories, #0720 to #0728 | Terry, 2026-12-27 |
| **v1.24** | #0643 | **A project helps itself** (D242): an agent on a host makes, resizes and releases its own project's hosts, within limits Terry sets, with no keeper session in between; and it makes copies of its own data by one command, which agentspace never does for it (D243). **Laid out on 2026-12-31** (D261, D262), two turns, run and installed that night: ten stories, #0729 to #0738. A folder in S3 went to #0338 (v1.27) | One of the five features the architect recommended and Terry took, 2026-12-28 (D242) |
| **v1.25** | #0614 | **Rightsize storage on lease grab/release** (D224, D241): storage costs as little as it can by default, above all while the host is stopped, and a project says what space it needs at every lease. An expired lease's disks go. Before that, our own checks end sooner (D263). The NVMe option becomes `--ephemeral-local-nvme` (D264). **Laid out on 2026-12-31** (D265, D266), run and installed that night: eleven stories, #0740 to #0750 | From Terry's notes, attached to #0614 |
| **v1.26** | #0754 | **Boot disks on a diet** (D267): a host that is off costs what is on its disks, and nothing for unused space, its boot disk too. 196 GiB at nine hosts on 2027-01-01, 100 of it one Windows C:. **Built and installed that day** (D268, D269), two turns, seven stories, #0755 to #0761 | Terry, 2027-01-01, on v1.25's first snapshots; #0752 and #0753 |
| **v1.27** | #0762 | **Consistent & Coherent Secrets** (D270): the name alone, a reminder of Terry's. He says what is in it when it is picked up | Terry, 2027-01-01 |
| **v1.28** | #0338 | **agentspace without the laptop** (D232, D241): the laptop's message queue retired for AWS's own (#0537), a control plane in AWS (#0011), and a released lease's certificate revoked (#0010). Direction only, and it MAY be split | D8, D10, D181 |
| **v1.29** | #0626 | **A fleet by one command, as cheap as it can be** (D236, D242): many hosts at once that end together by themselves, for any project; then Spot instances, work moved off Windows and less storage | One of the five features the architect recommended and Terry took, 2026-12-28 (D242), and "optimize for cost" |
| **v1.30** | #0645 | **One page: what runs, who holds it and why, and what it costs** (D242): a cost for each project, with a limit if Terry sets one | One of the five features the architect recommended and Terry took, 2026-12-28 (D242) |
| **v1.31** | #0337 | **Nobody gets in who shouldn't** (D202, D232, D241): no connection from the internet reaches a host, checked at every start and by a firewall on the host (#0535), and a host that needs no token gets none | Terry, 2026-12-25 |
| **v1.32** | #0642 | **A GPU host's desktop that is private, and says what it does** (D241): one release for all that is shown on a real GPU host with a viewer | #0571, #0570, #0572, #0601, #0602, and two finds of v1.18; #0587 went ahead to v1.19 |
| **v1.33** | #0622 | **Tech debt** (D231 to D233, D241): scripts in Python (#0616), and loose ends | Terry, 2026-12-28: "Tech debt is usually last of my priorities" |

**Waiting in Blocked for a maker, with no release number** (D272). Each gets its place in the order once what it waits for is there:

| Card | What | It waits for |
|---|---|---|
| #0659 | Windows Server 2028 (D246) | An image of it in EC2 |
| #0692 | PowerShell 7.8, and the latest stable LTS from then on (D254) | Microsoft's general release, expected in late 2027 |
| #0763 | `c9a`, `m9a` and `r9a` machines, and their `d` variants for a fast disk of the machine's own (D271) | Their general availability in us-east-2 |

## Someday, maybe

**Fuzzy, uncarded, and allowed to stay that way.** An idea moves to a card when a real need shows
up.

- **Requests that state what an agent needs, not only a profile's name**, such as a libc of
  `glibc`, `musl` or `any` matched against what each profile has (D4).
- **Board-driven leases.** v0.11 reads a plan from the board; this goes further: moving an epic to
  In Progress asks for its lease, and closing it releases the lease.
- **Other people.** Leases for someone who is not Terry, which would make every "Terry's laptop"
  assumption in this repo a bug.

**Off the board since 2026-12-28 (D232),** each whole in the board's archive under its number:

- **Hosts that are replaced and not patched** (#0014's second half): a live host moved to a newer image, which needs a home for its checkout and its sessions' transcripts. The first half, a new host made from an image, is a candidate of v1.19 (#0639).
- **A container for each lease** (#0015), such as Fargate.
- **More backends** (#0016): Azure, bare iron, a Mac mini at home for `darwin/arm64`.
- **A placement policy** (#0017): a caller hints fast or cheap, and Terry's policy says which backend that means.
