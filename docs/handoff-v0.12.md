# Handoff: agentspace after v0.12

RFC 2119 keywords; the capitals are load-bearing.

> **Final, as of 10:08pm Eastern on 2026-11-28.** v0.12 is closed: its 29 pull requests (#177 to
> #205) are merged to `main`, it is installed on Terry's laptop, and Terry approved #0051 and its 26
> stories into Completed at about 10:00pm. Started as the live record of v0.12 at T01's close,
> 2026-11-26, refreshed at each turn's close, and rewritten at the close to stand alone. Where this
> file and AGENTS.md, the board or decisions.md disagree, they win, and the disagreement is a bug to
> fix in this file.

**Written for the architect who starts v1.0 (#0053), after Terry `/clear`s this one.** It assumes
you have read nothing yet. **It is the only handoff you need to read**: what the earlier ones hold
that is still in use is carried here, and each rule is cited at its home rather than restated.

## The short version

- **v0.12 built `linux/amd64` and `windows/amd64` beside the arm64 default, and both are shown live
  on the installed programs.** A project MAY hold one host per platform (D91); a host is keyed by its
  project and platform. `lease create --platform linux/amd64` made an `m8a` host, ready in about 7
  minutes, and `--platform windows/amd64` made a Windows host whose first provisioning run reached
  `ready` with no hand step in 8 minutes 13 seconds (T07, on D103's fix). Terry's sign-ins and his
  Claude desktop app's session over Git Bash, whose agent commented on a card, were shown on T05's
  Windows host with a disclosed workaround. The guard stopped each host 17 to 18 minutes after its
  release ([runs/e0.12-t05-s01.md](runs/e0.12-t05-s01.md),
  [runs/e0.12-t05-s02.md](runs/e0.12-t05-s02.md), [runs/e0.12-t07-s01.md](runs/e0.12-t07-s01.md)).
- **A host can now be removed:** `agentspace-operator retire` deletes a host's stack, record and
  laptop files, refusing the box, a host with a live lease and a `-Confirm` that is not the host's
  name (D104, #204). It destroys a disk, so each use needs Terry's yes for that host.
- **`main` is green, and nothing is red by design**: 109 conformance files and the deadline case,
  6,732 results, none failed or skipped, and the empty program makes all 50 lease CLI files exit 1
  (T04); the workspace's tests 6,898 (T06); the box's 259 and `box\windows`' 308. T06 added
  `retire`'s 260-case file, and the operator lanes passed with it.
- **The live checks found six defects, all carded in Backlog for Terry to place**, none blocking:
  #0269, #0270, #0272, #0274, #0275 and #0278 ([Cards only Terry can move](#cards-only-terry-can-move)).
  The architect suggests v1.0's hardening turn.
- **Nothing is running but the board watcher.** All four hosts are stopped, no lease is live, no
  milestone exists, the reporter is stopped, and every dev lead is archived. **Restart the board
  watcher first** ([Start here](#start-here), step 4).
- **Next is v1.0 (#0053): a real project other than agentspace runs a whole epic on a plan-sized
  host. It MUST NOT be laid out until Terry says so.** It is the first release whose done-when is
  another project's work, not agentspace's code. Its prep, and the calls that are Terry's, are in
  [The scope ahead: v1.0](#the-scope-ahead-v10).

## Start here

**Do these in order before anything else.** Each comes from a gap that cost time in a release.

1. **Read, in this order:** this file; [AGENTS.md](../AGENTS.md), every standing rule;
   [architect.md](architect.md), how a release is run, from Terry's word to Completed;
   [decisions.md](decisions.md), D91 to D104 with their change notes, then D25, D26, D27, D72 and D73
   for v1.0's design; then [roadmap.md](roadmap.md), [footprint.md](footprint.md)'s "Measure a new
   project", and card #0053, which carries #0190, #0082 and #0109 whole and Q19's C-class question.
2. **Check what is running.** A cleared session leaves no background task of its own, but an orphan
   can still hold a reader. Print PIDs only, never a command line whole:
   ```powershell
   Get-CimInstance Win32_Process -Filter "Name='pwsh.exe'" | Where-Object { $_.CommandLine -match 'report-milestones|watch\.ps1|watchdog\.ps1|heavy-gate|observe-once' } | ForEach-Object { $_.ProcessId }
   ```
   Any process found MAY be stopped by its checked PID, with Terry's yes.
3. **Check the board answers:** `(Test-NetConnection 127.0.0.1 -Port 8811).TcpTestSucceeded`. If it
   is `False`, localswim is down, and starting it is Terry's; he MUST be asked.
4. **Restart the board watcher**, under the Monitor tool, with a forward-slash path, a 30-minute
   timeout, re-armed at each expiry:
   `pwsh -NoProfile -File 'C:/Projects/claude-localswim-watcher/watch.ps1' -Board agentspace -Reader agentspace 2>&1`.
   The reporter starts only once `scripts/milestones.json` lists a milestone; today it lists none.
5. **Check AWS by exit code alone, before any turn that needs it**, never printing its error:
   `aws sts get-caller-identity *> $null; $LASTEXITCODE`. A non-zero code means Terry runs
   `aws login --remote` and pastes its link into a fresh Incognito window, every other Incognito
   window closed (AGENTS.md). **It had expired at the start of four live turns in a row** (v0.09-T05
   to v0.12-T05), and v0.12-T05's first run closed at its caps with nothing live because of it. To see
   the hosts, run `scripts\live\mask-proof.ps1`, and only when it exits 0, `status -All` through
   `scripts\live\mask.ps1` ([The architect's tools](#the-architects-tools)). All four hosts SHOULD
   read `stopped`.
6. **Read the laptop's time zone with the clock, every time** (`Get-Date`, `(Get-TimeZone).Id`).
   Terry travels: Pacific on 2026-11-17, Mountain through v0.11 and v0.12's T01 to T04, and Eastern
   from the evening of 2026-11-27. This file gives each time in the zone it was read in, and names
   the zone wherever it changes.
7. **Wait for Terry's word before laying out v1.0** (AGENTS.md, "The board"). Until then, do the
   prep in [The scope ahead: v1.0](#the-scope-ahead-v10), and bring him the calls that are his.

## What changed from the v0.11 handoff, and why

- **This file stands alone again.** v0.12's live record leaned on handoff-v0.11.md for its tools,
  lanes, pitfalls and rules; the parts still in use are carried here, updated, and v0.11's handoff is
  history.
- **New: "What the live checks showed"**, one place for the spike and the three live checks, since
  v0.12 is the first release since v0.09 to start instances and v1.0 starts them on every turn.
- **New: "Working with Terry by hand"** inside the rules: v0.12 walked him through a Windows host's
  sign-ins step by step, and his "One step per turn please no wall of text" is now a standing order.
- **"Rules that are easy to break" gains v0.12's eight** (18 to 25), and "The architect's tools"
  gains `retire`, the observer and `-Platform`.
- **The turn table is in turn order, and every time says its zone where the zone changed.** The live
  record had rows out of order and times in two zones without saying which.
- **Kept from v0.11's:** the short version first, "Start here", lessons grouped by what they are
  about with each lesson's home, the PR review and the turn in commands, the dev lead's brief as a
  template, and "Cards only Terry can move" apart from "What is open".

## Where things stand

**As of v0.12's close, 10:08pm Eastern, 2026-11-28.**

| What | State |
|---|---|
| v0.12 (#0051), `linux/amd64` and `windows/amd64` | Completed: the epic and its 26 stories (the 23 laid out, #0245 to #0267, then #0273, #0276 and #0277; #0268 folded into #0265 by D102), approved by Terry at about 10:00pm Eastern on 2026-11-28. Marked done in [roadmap.md](roadmap.md) |
| v1.0 (#0053), a real project on a plan-sized host | In Ready For Work, not laid out. It MUST NOT be broken into stories until Terry says so |
| `main`'s tests | T04's record: 109 conformance files and the deadline case, 6,732 results, 0 failed, 0 skipped; the empty program 50 of 50; the crates 6,857 passed, 58 ignored, then 6,898 at T06 with `retire`; fmt and clippy clean; the box 259; `box\windows` 308. T06's operator lanes 739 and 1,355, `retire`'s 260 among them. **Nothing is red by design** |
| The install on Terry's laptop | `main`'s build at e08b651 (code equal to `retire`'s merge, 3b9cea9), a release build of 76 s, installed by T07 at 6:54:03pm Eastern on 2026-11-28; the keeper restarted 0.23 s after the copy; the installed operator's help names `retire`. No change to his ssh config, task definition or `PATH` |
| The project list | agentspace's entry holds `platforms`: `linux/arm64`, `linux/amd64` and `windows/amd64`, the two new ones approved 2026-11-26 (Q21). Terry wrote it with `scripts\approve-v012-platforms.ps1` on 2026-11-28; a `projects.json.before-v0.12` copy is beside it |
| The hosts | **Changed after this file was final: all four were torn down at 10:26pm to 10:29pm Eastern, 2026-11-28, for the move to us-east-2 (D107), and `status -All` exits 1 on the box's leftover record until the box is rebuilt.** At v0.12's close: all four `stopped`, 0 live leases (`status -All` at 10:08pm Eastern). The box (`agentbox`, swimcoach's): `m9g.xlarge`, 20 GiB. `agentspace` (arm64): `m9g.xlarge`, 8 GiB. `agentspace.linux-amd64`: `m8a.xlarge`, 8 GiB. `agentspace.windows-amd64`, T07's clean-run host: `m8a.xlarge`, 30 GiB |
| Instance hours in v0.12 | The spike about 1.05 of 1.5; `linux/amd64` 0.408 of 2; `windows/amd64` 2.882 of 5 (T05 1.467, T07 1.415). Q20's caps held |
| Leases | 54 recorded: 41 `released`, 2 `expired`, 11 `unsatisfiable`; none `ready` or `pending` |
| The board | Every v0.12 card in Completed; #0053 in Ready For Work; #0269, #0270, #0272, #0274, #0275 and #0278 in Backlog |
| Swimcoach | No milestone; `scripts/milestones.json` is empty (c4a5b2f), `v0.12` was stopped at its approval, and the reporter is stopped |
| Sessions | Every dev lead archived; `git worktree list` shows `main` alone. `.claude\worktrees\rvmain` is an empty unregistered folder from 2026-11-23, left for a person |
| Terry's laptop, otherwise | Unchanged by v0.12 beyond the install and the project list. Windows Update restarted it at 7:05:42pm Eastern on 2026-11-28, mid T07 |

### v0.12 by turn

**Times through T04 are Mountain; from S04's evening run on 2026-11-27 they are Eastern.**

| Turn | Stories | Started | Closed | PRs | Length used | What it left |
|---|---|---|---|---|---|---|
| T01, the specs and the spike | #0245 to #0249 | 11:51am, 2026-11-26 | 2:40pm, 2026-11-26 | #178, #181, #177, #180 (2:30pm to 2:32pm); #179 (2:38pm) | 2:49 of 3.5 h | lease-api.md for three platforms; state.md and `schemas/state` keyed by host; driver.md and keeper.md; operator.md's shared parts and conformance.md; the spike's record; P1 to P60 ruled; 29 launches |
| T02, the foundations and the Windows spec | #0250 to #0253 | 2:50pm, 2026-11-26 | 5:03pm, 2026-11-26 | #182 (3:28pm), #183 (4:01pm), #184 (4:35pm), #186 (5:02pm); the T03 prep #185 (5:02pm) | 2:13 of 3.5 h | Hosts keyed by project and platform in `agentspace-hosts`, `-state` and `-alias`; #0228's one walk; D78 in the idle check with #0192's and #0193's box tests; operator.md's "Windows hosts"; P1 to P18 ruled; 27 launches |
| T03, the programs, both tracks | #0254 to #0260 | 5:07pm, 2026-11-26 | 9:34pm, 2026-11-26 | The prep #187 at its start; #188 (6:42pm); #192 (7:43pm); #189, #191, #190, #193 (8:26pm); #194 (8:51pm); #195 (9:33pm) | 4:27 of 5.5 h (raised from 4.5 on Terry's word) | The platform seam built: `agentspace-platforms` and `agentspace-windows`; driver and CLI by platform; the operator's `-Platform`; sync, deploy, provision and credentials by host; ProxyCommand, guard, push and zone by host; one holder per host; `box/windows/`'s host agent; P1 to P18 ruled; 34 launches |
| T04, the whole suite and #0268 | #0261 to #0265 | 11:25pm, 2026-11-26 | 3:55am, 2026-11-27 | #196, #197, #198 (2:36am); #199 (3:55am); S04 (#0264) carried by P21 | 4:30 of 4.5 h | The lease CLI's M1 to M15, LP1 and LP2; the operator's W1 to W32 and four help copies; the keeper's H19 to H29; the whole-suite record; #0268's two races fixed; #0269 carded; P1 to P21 ruled; 27 launches |
| T04-S04, carried | #0264 | The morning of 2026-11-27, Mountain | 7:37pm Eastern, 2026-11-27 | #200 | Outside T04's cap | #0244's two masking edits, each approved by Terry by hand; the whole suite rerun to T04's counts; #0270 carded |
| T05, the install and the live checks | #0266, #0267, #0273 | 9:20pm, 2026-11-27; resumed 12:54pm, 2026-11-28 | 12:16am, 2026-11-28, carried at its caps; closed 3:28pm, 2026-11-28 | #201 (1:56pm); #202 (3:13pm); #203 (3:26pm) | 2:56, then 2:34, of 4.5 h each | v0.12 installed; `linux/amd64` passed live; `windows/amd64` not met by the product (#0271, fixed by S03, D103); the observer rebuilt and fixed; the mask's rule 16b; P1 to P13 ruled; #0272, #0274 and #0275 carded |
| T06, retire | #0276 | 3:34pm, 2026-11-28 | 6:13pm, 2026-11-28 | #204 (6:13pm) | 2:39 of 3.5 h | `agentspace-operator retire`, its spec, code, crate tests and 260-case conformance file; P1 to P25 ruled |
| T07, the clean Windows rerun | #0277 | 6:44pm, 2026-11-28 | 8:53pm, 2026-11-28 | #205 (8:53pm) | 2:09 of 2 h, across the laptop's restart | v0.12 reinstalled; two retires; a new Windows host's first run ready with no hand step; #0278 carded; #0274 and #0275 reproduced |

**The release used about 24:17 of its 27 hours** (21.5 laid out in D101 with T03's extension, 27
with D104's T06 and T07), not counting S04's carried run.

## What v0.12 built

| Turn | Story | Card | PR | What |
|---|---|---|---|---|
| T01 | E0.12-T01-S01 | #0245 | #181 | lease-api.md for three platforms, and the `agent-windows` profile |
| T01 | E0.12-T01-S02 | #0246 | #178 | state.md and `schemas/state`: hosts keyed by project and platform, and the project list's `platforms` |
| T01 | E0.12-T01-S03 | #0247 | #177 | driver.md and keeper.md: placing by project and platform |
| T01 | E0.12-T01-S04 | #0248 | #179 | operator.md and conformance.md: `-Platform` and the platform seam |
| T01 | E0.12-T01-S05 | #0249 | #180 | The Windows spike, on one throwaway instance ([runs/e0.12-t01-s05.md](runs/e0.12-t01-s05.md)) |
| T02 | E0.12-T02-S01 | #0250 | #183 | `agentspace-hosts` and `agentspace-state`: hosts keyed by project and platform, with their names |
| T02 | E0.12-T02-S02 | #0251 | #186 | #0228: `agentspace-connections` ends a chain of any depth in one walk |
| T02 | E0.12-T02-S03 | #0252 | #182 | D78's idle check in `box/`, with #0192's and #0193's tests |
| T02 | E0.12-T02-S04 | #0253 | #184 | operator.md's "Windows hosts", README and conformance.md, written from the spike |
| T03 | (architect's prep) | | #185, #187 | `HostPlatform` in `agentspace-operator-api`, the `agentspace-windows` skeleton, `box/windows/`'s placeholders; `agentspace-platforms` with `for_platform` |
| T03 | E0.12-T03-S01 | #0254 | #192 | Three platforms, the `m8a` sizes, each platform's default profile; `LeaseRef` gains its platform |
| T03 | E0.12-T03-S02 | #0255 | #195 | The operator's `-Platform` on every command, and `status -All`'s platform |
| T03 | E0.12-T03-S03 | #0256 | #188, #194 | The template, deploy, sync, bootstrap, provision and credentials by platform |
| T03 | E0.12-T03-S04 | #0257 | #193 | The ProxyCommand, guard, push and zone find a lease's host by its platform |
| T03 | E0.12-T03-S05 | #0258 | #190 | The keeper holds one holder per host |
| T03 | E0.12-T03-S06 | #0259 | #189 | `agentspace-windows`, the `windows/amd64` platform seam |
| T03 | E0.12-T03-S07 | #0260 | #191 | `box/windows`, the Windows host agent in PowerShell, with its tests |
| T04 | E0.12-T04-S01 | #0261 | #197 | The lease CLI's platform cases |
| T04 | E0.12-T04-S02 | #0262 | #198 | The operator's cases W1 to W32, and four help copies brought to the spec |
| T04 | E0.12-T04-S03 | #0263 | #196 | The keeper's cases for a host per project and platform, H19 to H29 |
| T04 | E0.12-T04-S04 | #0264 | #200 | #0244: the harness's start error and the keeper's passed-through lines masked |
| T04 | E0.12-T04-S05 | #0265 | #199 | The whole suite against v0.12's build, and #0268's two races ([runs/e0.12-t04-s05.md](runs/e0.12-t04-s05.md)) |
| T04 | (folded, D102) | #0268 | #199 | Two real races, fixed in test lines alone, each 20 of 20 under load |
| T05 | E0.12-T05-S01 | #0266 | #201 | The install and the `linux/amd64` live check, with the observer's fix ([record](runs/e0.12-t05-s01.md)) |
| T05 | E0.12-T05-S02 | #0267 | #203 | The `windows/amd64` live check's record, not met by the product ([record](runs/e0.12-t05-s02.md)) |
| T05 | E0.12-T05-S03 | #0273 | #202 | PowerShell 7 from 7.6.10, pinned with its SHA-256, in `install.ps1` and `bootstrap.ps1` (D103; fixes #0271) |
| T06 | E0.12-T06-S01 | #0276 | #204 | `agentspace-operator retire` (D104) |
| T07 | E0.12-T07-S01 | #0277 | #205 | The install, two retires, and D103's clean rerun, met ([record](runs/e0.12-t07-s01.md)) |

**The design is D91 to D100, and D101 lays it out.** D91 is a host per project and platform, D94
the `m8a` sizes, D95 to D97 the Windows identity, host agent and login shell, D99 the profile, and
D100 how each track is shown live. D102 to D104 are the changes made during the release: #0268 into
T04, #0271's fix into T05, and `retire` with T06 and T07.

## What the live checks showed

**Each is in its record, whose headline wins; this is what a later turn plans by.**

| Check | Result | What it showed |
|---|---|---|
| The spike, T01-S05 (Mountain, 2026-11-26) | Confirmed D95; changed D96, D97 and D95's operator key ID, now per host (P52) | A certificate login as `agent` through Session Manager with a full admin token; the Credential Manager and DPAPI refused to a key-based logon, so sign-ins are files (Q23); OpenSSH preinstalled, the first login about 97 s after launch. The login shell became Git Bash (D97). About 1.05 instance hours |
| `linux/amd64`, T05-S01 (Eastern, 2026-11-28) | Passed | Ready in about 7 minutes; `x86_64`, glibc 2.43, the six `agent-linux` tools over the alias; D66's smaller lease placed at once on the larger host; the guard's stop 18 min 9 s after the release. 0.408 hours |
| `windows/amd64`, T05-S02 | Not met by the product | The first run failed at `sync`: PowerShell 7.7.0 ships no x64 MSI (#0271). With P11's hand install of 7.6.10: ready, Terry's sign-ins as `agent` passing the icacls check, gh's file fallback, his desktop-app session over Git Bash commenting on #0267, the guard's stop 17.4 min after the release. 1.467 hours. Eight of nine of operator.md's "What T05-S02 measures" answered; the idle check was not (#0274) |
| `windows/amd64`, T07 (D103's clean rerun) | Met by the product | A new host's first provisioning run ready with no hand step in 8 min 13 s; PowerShell 7.6.10 from the pin; every tool answering; the guard's stop 17.5 min after the release. The first attempt was killed by the laptop's restart and rerun on a new host. 1.415 hours |

**What a v1.0 turn on Windows MUST plan for:** Terry's sign-ins on a new Windows host are hand steps
for him (README, Windows sign-in), about 30 minutes with the desktop session, walked one step at a time; the idle check
does not run on a new host's first boot (#0274), so the guard, not the idle stop, ends that boot; and
Windows Update installs updates after the first boot's switch-off (#0275).

## Numbers to plan by

**Measured in v0.12, for v1.0's caps and staffing.** Each comes from a record or a command, cited.

| What | Figure | Source |
|---|---|---|
| A turn's length against its cap | T01 2:49 of 3.5 h; T02 2:13 of 3.5; T03 4:27 of 5.5; T04 4:30 of 4.5; T05 2:56 and 2:34 of 4.5 each; T06 2:39 of 3.5; T07 2:09 of 2. The release about 24:17 of 27 | This file, "v0.12 by turn" |
| Peak subagents laid out per turn | T01 13, T02 11, T03 16, T04 10, T05 3 (D101), then S03's two (D103); T06 2, T07 1 (D104) | D101, D103, D104 |
| Subagent launches per turn | T01 29, T02 27, T03 34, T04 27 | The dev leads' counts |
| The whole conformance suite | 109 files and the deadline case, 6,732 results: the lease CLI 2,145 (50 files), the operator 1,834 (49), the keeper 878 (8), the schemas 1,870 (2), the deadline case 5 | runs/e0.12-t04-s05.md |
| The whole suite in gated lanes | About 65 minutes of wall time: the lease CLI 1,295 s; the keeper and schemas 1,166 s; operator lane A 2,818 s and lane B 1,725 s; the empty program 1,487 s; the deadline case 906 s, run after lane B | runs/e0.12-t04-s05.md, the final lanes |
| The whole workspace's tests | 6,857 passed, 58 ignored, 1,779 s (about 30 minutes) at T04; 6,898 at T06 | runs/e0.12-t04-s05.md; #204 |
| A release build, `cargo xtask dist --release` | 76 s (6:52:04pm to 6:53:20pm, T07) | runs/e0.12-t07-s01.md |
| A new `linux/amd64` host to `ready` | About 7 minutes from `create` | runs/e0.12-t05-s01.md |
| A new `windows/amd64` host to `ready` | 8 min 13 s of provisioning, `deploy` 3 min 11 s and `sync` about 3 min of it | runs/e0.12-t07-s01.md |
| The guard's stop after a release | 17.4 to 18.2 minutes, inside D56's 25 | The three live records |
| A `retire` | 36 s for the Windows host, and 59 s for the second | runs/e0.12-t07-s01.md |
| Terry's sign-ins and his desktop-app session on a Windows host, walked one step at a time | About 30 minutes together: the lease ready at 1:55pm, the release at 2:26:39pm | runs/e0.12-t05-s02.md |
| Heavy runs at once on the laptop | Three, gated by `scripts\heavy-gate.ps1` | architect.md, "A turn that builds" |
| The footprint and the sizes (D73) | Half a vCPU and 2 GiB per agent at once; `s` up to 4 agents, `m` 8, `l` 16, `xl` 32; more is `plan_too_large`. arm64 on `m9g`, amd64 and Windows on `m8a` (D94) | D73; D94; AGENTS.md |
| A resize, for a turn that uses a host (v0.09) | `m` to `l` 176.8 s; `l` to `m` 257.6 s | runs/e0.09-t05-s01.md |

## Terry's orders from v0.12

**Each binds where its row says; this table only finds them.**

| Order | Given | Where it binds |
|---|---|---|
| v0.12's prep: his calls brought to him, not laid out until he says | 2026-11-26 | D91 to D100 |
| "Take all five", on Q19 to Q23: no C class in v0.12, the hours and prices, the two new platforms, Windows licensing, sign-ins as files | 2026-11-26 | Q19 to Q23; D73's note; roadmap's v1.0 row; #0053 |
| "Lay out v0.12", with the turns and peak subagents per turn printed | 2026-11-26 | D101 |
| "Start T01" to "Start T07", each turn on his word, T07 by his click on its card | 2026-11-26 to 28 | This file |
| "Yes extend": T03 to 5.5 h, the release to 21.5 h | 2026-11-26 | D101's change |
| Yes to the spike's temporary alias file in his `agentspace.d` | 2026-11-26 | #0249's comment |
| "Yes, fold into T04", for #0268 | 2026-11-26 | D102 |
| "Approve per write", for S04's two edits, then "can we go back to aurto? i've had to approve like 20 things" | 2026-11-27 | [Rules](#rules-that-are-easy-to-break), 18 |
| "land all work, need to turn computer off" | 2026-11-27 | S04's runs stopped and resumed from the pushed branch |
| The project-list script and `aws login --remote`, run by him | 2026-11-28 | T05's second run |
| "Fold into v0.12", for #0271 | 2026-11-28 | D103; #0273 |
| "One step per turn please no wall of text" | 2026-11-28 | AGENTS.md, "The architect is Terry's proxy" |
| He prefers cmd for the commands he runs by hand | 2026-11-28 | [Rules](#rules-that-are-easy-to-break), 19 |
| "Whatever you recommend is fine", for `retire` and the clean rerun | 2026-11-28 | D104 |
| "Yes, retire and rerun", after the laptop's restart killed T07's first rerun | 2026-11-28 | runs/e0.12-t07-s01.md |
| v0.12 approved into Completed | 2026-11-28 | The board |
| This handoff, "modeled after all the handoffs in /docs, the newest weighted the heaviest" | 2026-11-28 | This file |

## Rules that are easy to break

**Each was broken at least once in v0.08 to v0.12. Each has its home, which wins.**

1. **A time, a SHA, a count or an interval MUST come from a command's output, never ahead of it or
   from memory, and a time's zone is read with it** (AGENTS.md, Writing; architect.md, "Writing in
   the repository"). Broken in v0.12-T03 by a dev lead's launch times.
2. **Nothing of Terry's MAY reach a transcript**: not his user name, profile path in either form,
   computer name, a Windows host's computer name, a lease ID or alias, the commit identity's email
   address, or an AWS identifier (AGENTS.md, masking). Broken in v0.12 by a full path in a dev lead's
   message, the architect's print of `ssh -G`'s `user` line, and a dev lead's print of the email.
3. **Read the source before ruling or citing**, and grep a cited pin before a tasking goes out
   (architect.md, "Running a turn", rule 16). Broken in v0.12-T04: P49 cited for P46's rule.
4. **A merge check runs every suite the merged code feeds**, and a later fix reruns every file that
   loads what its diff changed, found by `grep -l` (architect.md, "A turn that builds").
5. **Every checker is proven to fail on a planted value before its pass is believed**, and a stand-in
   prints to the stream the real program prints to (Terry's global rule; architect.md, Live checks,
   v0.12-T05). Broken in v0.12-T05: the observer's proof passed on a stand-in that printed to stdout.
6. **Every open row of the last handoff is carried into the next**, or says what became of it
   (architect.md, "Closing a release"). This file's [What is open](#what-is-open) accounts for
   v0.12's live record and v0.11's.
7. **The architect is the only agent that moves a card, and a card leaves Backlog only on Terry's
   word** (AGENTS.md, "Roles and pull requests").
8. **PowerShell names are case-insensitive**: `$b` overwrote `$B` at v0.12's layout, and a helper
   whose name matches an alias runs the alias (AGENTS.md, "The board").
9. **A test on a by-design red list is checked by its failing assertion**, never by its name; the
   list is confirmed by a run, since v0.12-T02's was wider than its brief (architect.md).
10. **`stop` goes to swimcoach only on Terry's word for a release; a turn's milestone stops at its
    dev lead's archive** (AGENTS.md, "Status on Terry's phone").
11. **No run is started with `Start-Process`**, hidden, detached or `-NoNewWindow` (architect.md, "A
    turn that builds"; `scripts\heavy-gate.ps1`, `scripts\live\wrap.ps1`).
12. **At most three heavy runs at once on the laptop**, through `scripts\heavy-gate.ps1`.
13. **A card waiting on Terry goes to Needs Terry as soon as only he is left**, with its cap rule
    stated in the same step (AGENTS.md; architect.md, "A turn that builds", v0.12-T04).
14. **A refusal whose text says not to retry is never retried by anyone**; it goes to Terry. A
    refusal that names an allowed form MAY be re-sent once in that form (architect.md, "Running a
    turn", rule 12; v0.12-T04, P12 and P15).
15. **Only `EnterWorktree` pins a subagent; a `cd` does not**, and a subagent cannot move itself
    (AGENTS.md, worktree rules).
16. **A step that MUST happen under one permission mode reads the mode right before it**
    (architect.md, "Running a turn", rule 14).
17. **A run tests a frozen copy.** Code under a running test is never edited, stashed or switched;
    suites on a head that may move run from `git archive <sha>` (architect.md, "A turn that builds").
18. **A session whose writes need Terry's approval starts in auto mode, never default.** Only the
    writes auto mode refuses need him; default asked him about every git and shell command, about 20
    prompts in v0.12-T04-S04 (architect.md, "A turn that builds", v0.12-T04).
19. **Working with Terry by hand: one step per message, and nothing else in it** (AGENTS.md, "The
    architect is Terry's proxy"). Each step names the machine it runs on (his laptop or the host, by
    what its prompt shows) and the shell, and a command for his laptop is written for cmd, which he
    prefers. The next step goes out only on his "done". In v0.12-T05 a wall of steps was too much, and
    an `icacls` meant for the host ran on his laptop.
20. **While a dev lead runs, the architect MUST NOT put anything to Terry as a question that holds its
    own session** (architect.md, "Running a turn", rule 18). Broken in v0.12-T01 for two hours.
21. **A ruling a dev lead has not acknowledged by its next status is flushed with `stop_session`**,
    since its own watchers' turns can starve the queue (architect.md, "Running a turn", rule 20).
    Broken in v0.12-T05 for nearly an hour.
22. **A live turn whose first steps need Terry starts only once he has done them, or says he is at the
    keyboard** (architect.md, Live checks, v0.12-T05). Broken by v0.12-T05's first run.
23. **A laptop restart is timed from the System log, never from the boot time** (architect.md, Live
    checks, v0.12-T06 and T07). The architect's "about 7:10pm" from the boot would have made a reboot
    look like a product failure; the shutdown began at 7:05:42pm.
24. **Every `retire` needs Terry's yes for that host, even under a name retired before** (D104;
    architect.md, v0.12-T06 and T07). `-Confirm` names the host, not the instance.
25. **A question to Terry with a deadline goes out with its cap rule** (T07's P1: "no answer by 8:00pm
    means B"), so a host never idles at cost waiting on him (architect.md, v0.12-T06 and T07).

## Lessons from v0.12, by what they are about

**Each lesson says what to do and where it is now written. Every lesson of the release is here.**

### Terry's details and real files

| What happened | What to do | Where |
|---|---|---|
| T01: an IAM unique ID reached a masked run file; the mask's rule took 16 characters, not 17 | Each mask rule is proven on a planted value of the real length | `scripts\live\mask.ps1` (0e6f760); architect.md |
| T01: a dev lead's message named a file by its full path, carrying Terry's user name | Paths in messages are relative to the checkout | The slip list in every brief |
| T01: the architect printed `ssh -G`'s `user` line while diagnosing | Read `ssh -G` through the mask, or name the one line needed | The slip list |
| T04-S04: the reviewer found two more unmasked prints in the harness | Carded, not fixed in place, as #0244 was | #0270 |
| T05: auto mode refused the write to Terry's real `projects.json` as "don't retry" | A script for Terry to run, tested on a throwaway home, printing counts only, keeping a before-copy | architect.md, Live checks, v0.12-T05; `scripts\approve-v012-platforms.ps1` |
| T05: the mask had no rule for a Windows host's computer name | The live kit's mask is checked against every platform the turn reaches | `scripts\live\mask.ps1`, rule 16b (cdd6bac) |
| T05: a dev lead's message printed the commit identity's email address | Compare identities by a command's equality, never by printing them | The slip list |
| T05 and T07: SSM command IDs split across console-wrapped lines escaped the UUID rule, and `7.6.10.0` read as an IP; neither reached a record | Open; proof cases first | [What is open](#what-is-open) |

### Facts, times and counts

| What happened | What to do | Where |
|---|---|---|
| T01: pins in four waves, two withdrawn after drafters had used them, case letters swapped twice | The first pins read the current schema patterns and orderings before changing either, and give each doc its case letter outright | architect.md, "A turn that writes specs", v0.12-T01 |
| T03: a dev lead wrote launch times without reading the clock | Times from a command only | The slip list |
| T04: a 20-of-20 loop took 6 seconds, which looked too fast | A loop that proves a fix is read, not only counted: its command line, the binary's build time, the test name | architect.md, "A turn that builds", v0.12-T04 |
| T04: a pathspec `*` crossed `/`, so the first diff check listed a file it should not | `:(glob)`, and a check shown to find a change before its "none" is believed | architect.md, v0.12-T04; conformance.md, step 3 |
| T06 and T07: the reboot's time read from the boot, not the shutdown | The System log's logoff and shutdown events | [Rule 23](#rules-that-are-easy-to-break) |
| T07: the record's hours (1.415) and the observer's `hours.json` (1.453) differ | The record states both and how each is computed; plan by the larger | runs/e0.12-t07-s01.md, the hours |

### Rulings and diagnosis

| What happened | What to do | Where |
|---|---|---|
| T01: the architect's blocking question stalled the turn's rulings for two hours | A request to Terry goes out as a message and a Needs Terry card | [Rule 20](#rules-that-are-easy-to-break) |
| T01: a squash merge's GitHub committer read as a wrong identity | Compare with a commit the agents made | architect.md, "Running a turn", rule 19 |
| T02: "additive" could not hold for a new public field: eight struct literals in five crates | A new public field is a change to every crate that builds the struct; the owner is named at layout | architect.md, "A turn that builds", v0.12-T02 |
| T03: seam and API gaps found only by implementers (P9, P11, P12), and two crates no story owned | The prep walks each seam row through every crate that touches it | architect.md, "Breaking an epic into stories" |
| T03: a change-set brief said a parameter was new that the box already had at another value | Read the live stack's parameters before writing a change-set brief | architect.md, "A turn that builds", v0.12-T03 |
| T05: the first Windows run failed on an upstream release with no MSI (#0271) | Pin every tool fetched at install, with its SHA-256 (D103) | D103; `box/windows/install.ps1` |
| T05: a check that failed on a defect went on with a disclosed workaround and found four more | MAY, while Terry is at the keyboard; every later result is labelled, and the card waits for a clean rerun | architect.md, Live checks, v0.12-T05 |
| T07: an outside event killed a first run whose done-when names a first run | Rerun from the start on a new host, on Terry's yes for what it destroys | architect.md, v0.12-T06 and T07 |

### Running a turn and its subagents

| What happened | What to do | Where |
|---|---|---|
| T01: a runner ended on background work; a dead run read as slow for 40 minutes; `Start-Job` died | Finish in one run; a run's liveness is watched, not assumed | architect.md, v0.12-T01 |
| T03: cross-story calls, not files, set the schedule: two phase-B launches, an early merge (P16), an order change (P18) | List every cross-crate call at layout and set the phases from it | architect.md, "A turn that builds", v0.12-T03 |
| T04: a story auto mode refused as "don't retry" became the critical path, waiting on Terry from 11:35pm to the cap | Needs Terry at once, with the cap rule; the turn closes without it at the cap | architect.md, v0.12-T04 |
| T04: a run watcher's script inside a story's worktree held the folder at removal | Watch scripts live outside a story's worktree | architect.md, v0.12-T04 |
| T04: a deadline timer that ended at its deadline ended silent | A timer reaches past the deadline it serves | architect.md, v0.12-T04 |
| T04-S04: a resumed dev lead reused a stopped session's runner, which did not parse | Parse-check a reused script | architect.md, v0.12-T04 |
| T05: a dev lead's own watchers kept starting turns, and the architect's rulings sat queued | [Rule 21](#rules-that-are-easy-to-break) | architect.md, "Running a turn", rule 20 |
| T05: a carried live story lost nothing across the night | Keep its worktree with `target\CARRIED.md`, and push its drafts under `docs/runs/drafts/` | architect.md, Live checks, v0.12-T05 |
| T07: the app refused to start the dev lead on an event's turn | Put it up as a card; Terry's click starts it | AGENTS.md; architect.md, v0.12-T06 and T07 |

### Builds, tests and load

| What happened | What to do | Where |
|---|---|---|
| T02: a doc's `*_CMD` test seam turned the keeper's whole-docs seam scan red | A `box/windows` test seam is never named `*_CMD` (P18) | architect.md, "A turn that writes specs", v0.12-T02 |
| T02: an archive build sharing the worktree's target folder overwrote its artifacts | An archive build gets its own target folder | architect.md, v0.12-T02 |
| T04: the final lanes ran on local merges of the approved heads, and the trees matched `main` after each squash | `git merge-tree --write-tree` and `git commit-tree`; an early lane stands only by a diff check | architect.md, v0.12-T04 |
| T04: the empty-program run was missing from the first runner plan | A runner plan holds every run the spec names, from the start | conformance.md, step 5 |
| T04: `sync` would have carried `box/windows/tests/` to a host | It never does (P15) | operator.md |

### Live checks on real hosts

| What happened | What to do | Where |
|---|---|---|
| T01: Terry's action was asked for late, and an alias was not proven before the ask | Prove every alias and file a step of his needs before asking for it | architect.md, Live checks, v0.12-T01 |
| T03 and T05: the AWS sign-in expired mid-turn and at a turn's start | [Start here](#start-here), step 5, before every live turn | architect.md |
| T05: the observer read only stdout while `status -All` prints on stderr | Fixed (74e0f90), and its proof fails the old reader | `scripts\live\observe-once.ps1` |
| T05: S01 and S02 ran beside each other on two new hosts, and both closed in one run | Two live checks on different hosts MAY run beside each other, one new host starting at a time | runs/e0.12-t05-s02.md |
| T07: a retired host's interval stayed open and merged with the new host of its name | The observer closes an interval at the host's first absent read (53ec9d6) | `scripts\live\observe-once.ps1` |
| T07: `status -All` failed while a host's instance was being terminated | Carded (#0278); read again once the termination ends | #0278 |
| T07: Windows Update restarted Terry's laptop mid-bootstrap | Before a live turn, the architect SHOULD ask Terry whether an update restart is pending, and MAY ask him to pause updates for the turn | This file |

## Pitfalls of the laptop's tooling

**None is agentspace's design; each cost a retry in v0.07 to v0.12.**

| Pitfall | What works |
|---|---|
| The Monitor tool runs bash, which drops a Windows path's backslashes | `'C:/Projects/claude-localswim-watcher/watch.ps1'` |
| `%USERPROFILE%` expands in cmd, which Terry prefers, and not in PowerShell | For cmd: `"%USERPROFILE%\.agentspace\bin\agentspace.exe" ...`; for PowerShell: `& "$env:USERPROFILE\.agentspace\bin\agentspace.exe" ...`; say which |
| `lease list` prints `{"leases": [...]}`, and its documents have no `ssh` field | Read `.leases`; the alias is `agentspace-<project>-<first 8 hex digits of id>` (lease-api.md) |
| A commit's printed time carries the offset it was made with: v0.12's squash merges show `-0800` and `-0500` | Convert with `[DateTimeOffset]::Parse('<time>').ToLocalTime()` before writing it |
| PowerShell's `-like` reads a backtick as an escape | Compare with `-eq` or `.Contains()` |
| `ConvertFrom-Json` turns ISO 8601 strings into local `DateTime`s | `-DateKind String`; never rewrite `milestones.json` from a parse |
| Windows Terminal is the default console host: a process started detached opens a window on Terry's desktop | No `Start-Process` for a run |
| A `foreach (...) { }` statement cannot be piped | Assign it to a variable, then pipe the variable |
| `"$name: ..."` in a double-quoted string parses as a scoped variable | `"${name}: ..."` |
| A `.Replace()` with `\"` inside a PowerShell string breaks the command | Edit files with the Edit tool, not string surgery in the shell |
| The localswim helper's cleanup can leave `$LASTEXITCODE` unset under strict mode | Read the call's own JSON for its result; never retry a create before checking with `card get` |
| `card list` returns 50 cards a page | `card get <board> <n>` by number |
| A Python string in a bash heredoc turns `\r`, `\a` or `\v` in a path into a control character | Raw strings; count control characters after a scripted edit |
| A here-string piped to `git commit -F -` reaches git as an argument | A message file, or a one-line `-m` with `` `n `` |
| `pwsh -File script.ps1 -Files a,b` passes the list as one string | Pass one comma-separated string and split it in the script |
| A relative `-Out` given to `run-conformance-files.ps1` doubles its path | Pass absolute paths |
| A shell command that reads stdin with nothing redirected hangs until its timeout | Give every command its input, or none |
| A review worktree under the scratchpad's long path fails on box/tests' fixtures | Put review worktrees under `.claude\worktrees\` |
| Git in a worktree-isolated session refuses compound commands | One git step per call |
| `git worktree remove --force` deletes the worktree's ignored `target\` | Copy run files out first |
| A worktree folder stays held by the session that was in it, or by a watcher whose script is inside it | Remove the empty folder after that session is archived and its watchers stopped |
| `archive_session` is refused once by a hook that relabels the call | Resend with exactly the input the refusal quotes |
| `start_session` is refused on a turn an event started, not Terry | Propose the session as a card; Terry starts it with one click |
| A message to a dev lead queues behind its own watcher turns | `stop_session` on it, at a moment nothing live is mid-step |
| Bot's card moves out of Backlog or into Completed answer HTTP 403 | Terry moves a card out of Backlog and approves it into Completed |
| `agentspace-operator status` prints on stderr | Capture `2>&1` |
| A Run Command to a Windows host breaks on quoting | Send it as a JSON value of `--parameters`, and name PowerShell 7 by its full path (T02's P17 and P18) |
| `localswim` on `PATH` is stale | `C:\Projects\localswim\localswim.exe`, by full path, as Bot |
| `swimcoach` is not on `PATH` | `C:\Projects\swimcoach\bin\swimcoach.cmd` |

## The architect's tools

| Tool | What it does |
|---|---|
| `scripts/scan-identifiers.ps1 -Head <ref> -Base origin/main [-Pr <n>]` | The identifier scan of a diff, its commits and a PR's body, each pattern proven on a planted value first; prints counts, never values |
| `scripts/run-conformance-files.ps1 -Checkout <worktree> -Out <absolute folder> -Files '<a>,<b>' [-Dist <folder>]` | Runs conformance files against a build's programs; ends `Failed: none` and exit 0, or the failed files and exit 1 |
| `scripts\heavy-gate.ps1 -Out <folder> -Name <nnn-what> -Command '<PowerShell>' [-Slots 1\|2]` | Waits fairly for one of three heavy-run slots, then runs the command through `wrap.ps1`; `-HoldMinutes` holds a slot |
| `scripts/watchdog.ps1 -Lead <name>` and `-Reset` | The 10-minute watchdog on a dev lead; reset it on every message and turn note, restart it with `-Reset` first, and stop it while the dev lead waits on Terry or a merge |
| `scripts/report-milestones.ps1 -Watch` | The swimcoach reporter, whenever a milestone exists |
| `scripts/milestones.json` | The milestones, edited as text only, with the real time |
| `C:\Projects\swimcoach\bin\swimcoach.cmd stop --project agentspace --milestone <name>` | Stops a milestone, after it is out of `milestones.json` |
| `scripts\live\mask-proof.ps1` | Proves the live mask and the scan (308 cases); prints only counts and `True`/`False`. Run it first, every live session |
| `scripts\live\mask.ps1` | Dot-sourced: `ConvertTo-LiveMasked -Text <text>` |
| `scripts\live\wrap.ps1 -Out <folder> -Name <nnn-what> -Command '<PowerShell>'` | One command at error mode 0x8001 or more, logged in `.start`, streams to files, `.exit` last, a masked copy to print |
| `scripts\live\scan.ps1 -File <file>` | Exits 1 if the mask would change any line of a file |
| `scripts\live\observe-once.ps1 -Out <folder>` | One masked `status -All` read, called once a minute from a bounded loop; writes `status.log`, `edges.log` and `hours.json`, which MAY be printed |
| `scripts\live\observe-proof.ps1 -Out <folder> [-Plant]` | The observer's proof against a stand-in on stderr; run it both ways before a live turn |
| `scripts\approve-v012-platforms.ps1` | v0.12's one write to Terry's project list, run by him; the model for any later write to his real state files |
| `conformance/mask-common.ps1` | Conformance's own mask, `ConvertTo-ConformanceMasked`, loaded by the harness |
| `agentspace lease create --board <id> --epic <ticket> [--turn <name>] [--platform <os/arch>]` | A lease sized and timed from an epic's plan block, read as Bot (D86); `--plan <file>` still works |
| `agentspace-operator status -All` | Every host with its platform, state, type, disk and live leases, on stderr |
| `agentspace-operator retire -Host <project> -Platform <os/arch> -Confirm <host name>` | Removes a host's stack, record and laptop files (D104); only with Terry's yes for that host |

**The board,** board `c74ddc68-9c3a-4434-8435-563c596d3229`. Every call loads the Bot credential
for one run: `. C:\Projects\claude-localswim-watcher\lib\env.ps1; Set-LocalswimEnv; try { ... }
finally { Clear-LocalswimEnv }`. The token MUST NOT be printed or passed as an argument.

| Lane | ID |
|---|---|
| Backlog | `6979a096-70c6-441e-8afe-9abcf93064a6` |
| Ready For Work | `bc3e1f28-4a82-4aac-a10e-9c0b391658a6` |
| In Progress | `29e4255d-16c5-4d43-886a-a698a2b010c5` |
| Blocked | `2f586b37-d46d-4438-aaf9-0c898c01e311` |
| Needs Terry | `1a77b481-653c-450b-970c-c86e9e7cd844` |
| Ready For Review | `9fbed82c-b62b-4650-a229-847de2b2de08` |
| Completed | `54c62479-1cc9-4472-a360-fe2fa17bc6c9` |

| localswim call | Use |
|---|---|
| `card get <board> <n>` | A card by bare ticket number (`53`, not `#0053`); JSON with `ticket`, `lane_id`, `revision`, `description`, `updated_at` |
| `card move <board> <n> <lane ID>` | A move; only the architect's. Confirm with `card get`'s `lane_id` |
| `card create --description <text> <board> <lane> <title>` | A new card; confirm with `card get` on the next ticket number before any retry |
| `card description --revision <r> <board> <n> <file>` | Replaces a description from a file; read the revision with `card get` first |
| `comment post <board> <n> text <text>` | A comment on a card |
| `relationship create <board> <source> <kind> <target>` | `blocks`, `references` or `relates_to` |
| `board get --view lanes <board>` | The lanes, with their keys and labels |

**A PR review, in commands** (architect.md, "Reviewing a pull request", gives the why):
1. `git fetch origin`, and check `gh pr view <n> --json headRefOid` against the dev lead's SHA.
2. **What moved on `main`:** `git diff --name-only <merge-base> origin/main`, and a grep of
   `conformance` and `crates` for any runtime read of those files. Nothing read means no rebase and
   no rerun.
3. **Read the diff**: every new file whole, and the changed conditions compared as sets between the
   removed and added lines.
4. **Recount the results from the masked files yourself**: files, passed, failed, skipped and
   nonzero exits per folder, and every `.exit`. A count in a PR body is a claim.
5. `scripts/scan-identifiers.ps1`, and the commits' author and committer against a commit the agents
   made, never `main`'s head.
6. `gh pr merge <n> --squash --match-head-commit <sha>`; only once it reports `MERGED`, delete the
   branch, check `main`'s tree against the merge you expected, move the card, and tell the dev lead.

## A turn, start to close, in commands

architect.md, "Running a turn", gives the why; this is the order.

**Before the start of a live turn:** check AWS by exit code; put every early step of Terry's to him
(sign-ins, a write to his real files as a script) and wait until they are done or he says he is at
the keyboard; run `observe-proof.ps1` both ways; ask whether an update restart is pending.

**At the start, on Terry's "Start Tnn":**
1. `git pull --ff-only origin main`, and check every PR of the turn before is merged.
2. Sweep the turn's cards against `main` (architect.md, step 2): every file, command and list a card
   names, read, not grepped.
3. Add the turn's milestone to `scripts/milestones.json` as text, with its start in UTC from a
   command, `cap_hours` from the layout decision and the turn's tickets; commit, push.
4. Move every story of the turn to In Progress (`29e4255d-16c5-4d43-886a-a698a2b010c5`), and the
   epic with its first.
5. If the turn uses a host, its lease is asked with `--board c74ddc68-9c3a-4434-8435-563c596d3229
   --epic <ticket> --turn <Tnn>` (or `--plan`), and `--platform` when it is not arm64, never sized by
   hand (AGENTS.md, sizing).
6. `start_session` with the brief below and `name` `vXYY-tnn`, in auto mode, then
   `scripts\watchdog.ps1 -Lead <name> -Reset` and `scripts\watchdog.ps1 -Lead <name>` in the
   background. If the app refuses the start, put the dev lead up as a card for Terry's click.

**While it runs:** reset the watchdog on every message and turn note; when it fires, check whether
the dev lead or its subagents are busy (`get_session`, and the runs' `.start` and `.exit` files)
before nudging; answer pins as Terry's proxy, writing each ruling where it binds and asking for a
one-line acknowledgement; flush an unacknowledged ruling with `stop_session`; move a card to Needs
Terry the moment only he is left, with its cap rule; review and merge each PR as above.

**At the close, on the dev lead's DONE:**
1. Stop the watchdog. Archive the dev lead (resend the call's quoted input once if a hook relabels
   it), then remove any empty worktree folder it held.
2. Remove the turn's milestone from `scripts/milestones.json` as text, commit, push, `swimcoach stop`.
3. If the turn used a host: fetch what it left, release the lease, `down -Host <project> -Platform
   <os/arch>`, then `status -All` through the mask until every host reads `stopped`.
4. Refresh the live handoff (the turn's row, its rulings, its lessons, "What is open") and
   architect.md's lessons; commit and push.
5. Report to Terry, with the next turn's start as his call.

**A dev lead's brief, as a template.** `start_session` with `initiation: "user_asked"` on Terry's
"Start Tnn", `context: "fresh"`, `use_worktree: false`, `effort: "high"`, auto mode, a short `name`.
In order:
1. **Its cards and branches**, the base commit, the turn's start time and cap, that the cards are
   already In Progress, and its watcher reader (`agentspace-vX.YY-tnn`).
2. **What to read first:** AGENTS.md, the cards to their end, the decisions, this file's lessons,
   and the last live record when the turn is live.
3. **The rulings already made for the turn**, numbered, each with its reason: the sweep's findings,
   whose files each story owns, the heavy-run gate, and any gate that waits on Terry with its cap
   rule.
4. **The rules**, as architect.md, "Running a turn", step 7 lists them, with: a 9-minute heartbeat
   under Monitor; `EnterWorktree` before every story's launches; finish in one run; acknowledge each
   ruling in one line.
5. **The slips list**, every slip of the release so far, **quoted whole into every tasking**. From
   v0.12 it starts with: no `Start-Process` for a run; a driver ends with `exit 0`; suites run from
   `git archive <sha>`; a later fix reruns its diff's loaders by `grep -l`; count failures
   case-sensitively from masked files only; no scratch under `%TEMP%`; no full path, `ssh -G` line or
   email address in a message; times from a command; a cited pin grepped first; one outcome per test.
6. **What done is**: the PR's head sent and nothing pushed after; after the merge, worktrees and
   branches removed, watchers stopped, and DONE with lessons.

## Rulings made during v0.12

**Each turn's dev lead numbered its own pins, cited as "architect, <date>, for v0.12-Tnn, pin Pn"
where each binds.** The ones that changed a decision are change notes in decisions.md; this table
only finds them. T05's live only here and in its records, so they are listed whole below it.

| Turn | Pins | Where they bind |
|---|---|---|
| T01 | P1 to P60; P6 withdrawn by P19, P10 by P46; P38 refused (the operator's `-Platform` takes every form `--platform` takes) | lease-api.md, state.md, driver.md, keeper.md, operator.md, conformance.md; change notes under D95, D96, D97 and D99 |
| T02 | P1 to P18. P2: a new field on `Host` touched eight struct literals in five crates, S01's. P12: a horizon line ending in a CR is no horizon. P15: the Windows first boot is the template's own branch, by `HostOs`. P17 and P18: Run Commands to Windows as JSON `--parameters`, PowerShell 7 by full path, no `*_CMD` seam in `box/windows` | conformance.md, operator.md; change notes under D96, D99 and D101; Q23's clarification (P13) |
| T03 | P1 to P18, among them P16's early merge and P18's order change | operator.md's text |
| T04 | P1 to P21. P1: one build of `main` serves every run. P10, P19, P20: final lanes on a local merge, an early lane standing by a diff check. P14: `^FAIL` over per-file logs. P15: `sync` never carries `box/windows/tests/`. P12 and P15: a refusal naming an allowed form MAY be re-sent once. P21: S04 carried at the cap | conformance.md, operator.md, runs/e0.12-t04-s05.md |
| T05 | P1 to P13, below | runs/e0.12-t05-s01.md and -s02.md |
| T06 | P1 to P25, `retire`'s messages, order and failures | operator.md, "retire"; conformance.md; driver.md; state.md |
| T07 | P1: no answer from Terry by 8:00pm to options A and B means B; and the ruling on `retire`'s laptop-file checks | runs/e0.12-t07-s01.md |

**T05's pins:**
- **P1:** S01's leases go A at `m`, which makes the host, then B at `--size s` while A is ready. B
  answers `ready` at once on the larger host (D66), with no resizing run, read as a count of
  `provision.log` lines; B is released first, then A; the guard's stop is attributed by its own
  `guard.log` line against a baseline count.
- **P2:** "works a card" means one comment on #0267, with fixed text, written by the agent in Terry's
  desktop-app session through the host's `localswim` from Git Bash, read back as Bot, printing only
  its text and the count.
- **P3:** TTLs of 4 h for the Windows lease and 2 h for each Linux lease, each released by hand.
- **P4:** the project-list write is Terry's; the check after it is the schema validator's exit code,
  the entry count and agentspace's platforms.
- **P5:** the caps for Terry's gates, and a carried run sets new caps from its own start.
- **P6:** one `sync -Host agentspace -Platform windows/amd64` by hand under the lease, before Terry's
  sign-in, to show `install.ps1`'s lines.
- **P7:** one transient SYSTEM task, `agentspace-t05-probe-*`, running `winget --version`, removed in
  a `finally` and its absence checked.
- **P8:** no direct test of Windows PowerShell 5.1 as the login shell; the host's files answer it, or
  it is recorded as inconclusive.
- **P9:** the idle task's AtStartup trigger registered after boot, measured and carded (#0274).
- **P10:** the dev lead's `sync` by hand at 1:34pm accepted as a disclosed diagnosis run, which spent
  P6's one `sync`.
- **P11, option B:** PowerShell 7 installed by hand, nothing else changed, as a disclosed workaround;
  every later result is labelled "with P11's workaround".
- **P12 and P13:** S03's pins, for #0273's fix (D103).
- **Also ruled:** the records name no AWS region, which a step reads at run time; the `guard.log`
  baseline is 202 lines.

## Cards only Terry can move

**Bot cannot move a card out of Backlog, or into Completed (HTTP 403).** Each below is a v0.12
finding, carded by the architect, and waits for Terry to place it. **The architect's suggestion for
each is v1.0's hardening turn (#0053)**, since a real project's turns would meet them.

| Card | What | Its evidence | His call |
|---|---|---|---|
| #0269 | The keeper reports a holder that exits during the handshake's step 7 as "runs unrecorded" | #0268's investigation, T04 | Place it, or OBE |
| #0270 | The isolation guard's four refusal throws and keeper-common.ps1's passed-through result lines print unmasked paths; neither has fired | #0264's review, T04-S04 | Place it |
| #0272 | `sync` prints "Copying box/system" for a Windows host, and a 5.1 login shell's stderr arrives as unreadable CLIXML | runs/e0.12-t05-s02.md, finding 2 | Place it |
| #0274 | The idle check does not run on a new Windows host's first boot (T05's P9) | T05-S02's finding 3; reproduced in T07 | Place it; it matters most for v1.0 on Windows |
| #0275 | Windows Update installed two updates after the first boot's "installs nothing" step | T05-S02's finding 4; reproduced in T07 | Place it |
| #0278 | `status -All` fails while a host's instance is being terminated (no root volume) | runs/e0.12-t07-s01.md | Place it |

**No card waits on Terry in Needs Terry at v0.12's close.**

## What is open

**Rechecked at close, 10:08pm Eastern, 2026-11-28. Every item names who acts.**

| What | Who acts | Where it goes |
|---|---|---|
| v1.0 (#0053) is laid out only on Terry's word | Terry, then the architect | [The scope ahead](#the-scope-ahead-v10) |
| #0190, #0082 and #0109, folded into v1.0's first turn, before the real project measures its own turn; Q19's C-class question with the footprint per project (D73) | v1.0's first turn | #0053 (D72, D73) |
| #0269, #0270, #0272, #0274, #0275 and #0278 | Terry places each; the architect suggests v1.0's hardening | [Cards only Terry can move](#cards-only-terry-can-move) |
| The live mask: SSM command IDs split across console-wrapped lines escape the UUID rule, and a four-part version (`7.6.10.0`) reads as an IP. None reached a record | The architect, with proof cases, before v1.0's first live turn | `scripts\live\mask.ps1`, `mask-proof.ps1` |
| The idle check's lines on a Windows host with a lease held and the host idle, the one part of operator.md's "What T05-S02 measures" not measured | With #0274's fix, on its live check | operator.md, "What T05-S02 measures" |
| A spec for what "time to a prompt" measures when the keeper starts a lease's holder first | The next release that specifies the lifecycle; not yet placed | v0.08's live records |
| Two limits accepted in #169 and #170: `ureq` copies the bearer into a header value not zeroed on drop; a sharing violation on the lease file's second open, after a failure of another kind, is not retried | Carried, not carded: a hardening pass on the board client or the lease file reads them first | #169, #170 |
| The empty `.claude\worktrees\rvmain` from 2026-11-23 | A person, if wanted | Nothing depends on it |

**What became of v0.12's live record's rows:** v0.12's approval and `swimcoach stop`, done;
#0272, #0274, #0275 and #0278, carried above; the mask's two gaps, carried above; the observer's
absent-host fix (53ec9d6) and D103's clean rerun (#205), done in T07; #0270 and #0269, carried above;
S04 (#200), done; "T05 starts on Terry's word", done; #0268, done in T04 (#199); the observer script,
rebuilt before T05 (38820f8) and fixed in T05 (74e0f90), done; operator.md's "What T05-S02 measures",
answered eight of nine in T05-S02, the idle check carried above; T01's and T02's archives, and D7's
`::1` note (#184), done; the rows carried from handoff-v0.11.md, below.

**What became of v0.11's open rows:** v0.12 laid out on Terry's word (D101, done); #0228, #0192,
#0193, #0195's fix and #0244, met in v0.12 (#186, #182, #200) and Completed with it; the observer
script, rebuilt (done); #0190, #0082, #0109 and the footprint per project, the "time to a prompt"
spec, the limits of #169 and #170 and `rvmain`, carried above as they were.

## The scope ahead: v1.0

**v1.0 (#0053): a real project runs an epic on a plan-sized host.** Done when a real project other
than agentspace runs a whole multi-turn epic on a host sized from its plan; its dev lead and
subagents work the epic's cards on that project's board; and the host stops once the epic's leases
are released. It is shown on the board and on the host, not only in CLI output (card #0053). Like
E3.03 for the MVP, it is done when a real project works through it, not when the code works.

**Its stories MUST NOT be laid out until Terry says so.**

**Its shape, set on #0053:** a first turn of hardening, then the real project's epic.
- **The hardening turn** carries #0190 (the keeper's conformance helpers stop reading every process,
  and `Stop-OwnTree` ends a root only by its creation time), #0082 (the sampler counts work a session
  orphans) and #0109 (the sampler never dies silently on a full disk). #0082 and #0109 come first
  because the real project measures its own turn to size its plan (D27; footprint.md, "Measure a new
  project"), and the sampler MUST be sound first.
- **The same turn decides Q19's C-class question** with the real project's own footprint: whether
  sizes move from M class to C class at 1 GiB an agent, about 11% cheaper on Linux. It halves every
  size's memory floor, so it is a contract version, made in one change with the footprint per project
  (D73).
- **The v0.12 findings Terry places there** ride with it, #0274 above all if the real project runs on
  Windows.

**Before its stories are laid out, the architect SHOULD settle, each as a numbered decision:**
- **Which project, on which platform, and whose board.** The done-when needs a project other than
  agentspace with its own localswim board and an epic of more than one turn. Swimcoach already runs
  on the box (`agentbox`, D25); whether it is the real project, or another of Terry's is, is his
  call, brought with the design.
- **Its entry in Terry's project list.** A new project needs an entry, with its platforms (D91,
  Q21), and the write is Terry's: auto mode refuses it. Prepare it as a script on the model of
  `scripts\approve-v012-platforms.ps1`, tested on a throwaway home, printing counts only.
- **Who runs the project's epic.** agentspace's architect leases the host, but the real project's
  dev lead and subagents work its cards under its own AGENTS.md and board rules. Whether that dev
  lead is started by agentspace's architect, by the project's own architect, or by Terry, and where
  its sessions run (on the host over the lease, as v0.12-T05-S02's desktop-app session did), is
  settled first; it decides the brief, the watchdog and who moves the project's cards.
- **The plan's source.** A board lease reads the epic's `agentspace-plan` block (D83) from the
  project's own board, with Bot's token for that board (D86). Whether Bot can read that board, and
  whether the plan names its platform (v0.12 left that to `--platform`), is checked before layout.
- **The footprint per project** (D73): the real project's first measured turn, by footprint.md's
  steps, sets its own agent footprint, which the sizes for its later turns use.
- **How it is shown live**: the host made, leased per turn, sized from the plan, and stopped after
  the epic's last release, with the observer running and the sampler watched for liveness (AGENTS.md,
  "Watching a measurement").

**Calls that are Terry's, to bring him with the design (D19):**
- **The real project**, and his yes to its host and its entry in his project list.
- **Instance hours and their cost** for the whole epic, with a figure per turn from D65's and D94's
  prices, since every turn of a real epic runs on a host.
- **Q19's C-class change**, once the footprint is measured, since it is a contract version.
- **His sign-ins on the project's host**, if it is a new host, walked one step at a time
  ([Rule 19](#rules-that-are-easy-to-break)).
- **Any of the six Backlog findings** he places in v1.0.

**The road after v1.0 is roadmap.md's someday-maybe list**, and Backlog's post-1.0 cards.

## When Terry approved v0.12

**Done, 2026-11-28, by 10:08pm Eastern**, after a board event showed #0051 and its stories approved.
Kept as the record of this close; the procedure is
[architect.md](architect.md#closing-a-release).
1. Every v0.12 card checked in Completed by `card get`: the epic and its 26 stories.
2. `v0.12` removed from `scripts/milestones.json` (c4a5b2f), then `swimcoach stop`, and the reporter
   stopped with no milestone left.
3. v0.12 marked done in roadmap.md's table.
4. This file made final and rewritten to stand alone, and AGENTS.md's pointers updated to it.
5. Every host read `stopped` and no lease live, at 10:08pm Eastern.
6. Waiting for Terry's word before laying out v1.0.
