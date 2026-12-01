# Handoff: agentspace's Architect (EC2), from v1.0's layout

RFC 2119 keywords; the capitals are load-bearing.

**You are agentspace's architect, running on agentspace's own `linux/arm64` host** (D126), in a
checkout of this repository at `~/agentspace`. Your session is named `Architect (EC2)`, under
`Agentspace keeper (laptop)` in Terry's sidebar. Terry, 2026-11-30: "Yes, mirror ItineraryWatch."
This file stands alone: it says what you own, where v1.0 stands, and what to do first. It was
written by the laptop session that was the architect until then, which is now the keeper.

## The morning of 2026-12-01: where it stands, and what comes first

**Written by `Agentspace Inception Architect (EC2)` on the evening of 2026-11-30**, before Terry's
"Once T04 is merged, shut down EC2 and stop all background tasks. We'll pick up in the morning".
It is the first thing the next architect reads; the sections after it are the day-one handoff and
still hold. The keeper is `Agentspace Inception keeper (laptop)`, session
`local_271e2d3e-c324-4194-8869-10b1cb7e90a5`; message it by that id.

**Where v1.0 stands:**
- **T01 is closed** (docs/runs/v1.0-t01.md): #0291, #0292, #0302 merged, live checks done, swap on
  at boot shown after the backstop's restart.
- **T02 is closed** (docs/runs/v1.0-t02.md): #0293 to #0296 merged as PRs #212 to #215.
- **T04 (#0306, D128, the box ends) was building on the laptop** under
  `Agentspace Inception v1.0 T04 dev lead (laptop)`, session
  `local_d68840d3-41da-4843-9ec4-3e4f2844326f`, on a 5-hour cap (D129). See "T04 at the close"
  below for whether its PR merged before the shutdown.
- **Left:** T03 (#0297 the keeper enforces D122 as D129 changed it; #0301 plans sized from
  measured load, D127 part 2), T05 (#0308, the box's legacy-record code), and the close.
- **The cards waiting on Terry in Ready For Review:** #0291 to #0296, #0302, and T04's when merged.

**What comes first, in order:**
1. **The seat and the keeper**, as "Start here" below says, and the host's resident lease. From
   2026-12-01, D127 part 1 applies: the resident lease starts at `s`, today's grandfathering at
   `m` having ended, and a turn's plan lease sizes the host up around it.
2. **D128's live order, after T04 merges**, each step the keeper's or Terry's, one at a time:
   the keeper builds and installs `main`; Terry runs `scripts\retire-v10-box-record.ps1` (it
   removes the agentbox record from his hosts.json and adds swimcoach to projects.json); swimcoach's
   next lease makes `agentspace-host-swimcoach`, and Terry signs in on it; the keeper deletes the
   `agentbox` stack on Terry's yes, then the box's leftover laptop files (#0306's OQ9). The stack
   MUST NOT be deleted before the script has run (D128).
3. **T03 on the laptop**, once T04 is merged: #0297 and #0301 (D125, D127, D129). Its dev lead is
   started by the keeper, as a card for Terry's click; its milestone and card moves wait until it
   runs (AGENTS.md).
4. **T05 (#0308)** once the stack is deleted; it and T03-S02 both touch the driver and hosts
   crates, so they run one after the other, not together.
5. **The close** (D125): the host's stop after the epic's last lease, then v1.0's handoff.

**Tools and records:** `scripts/watchdog.sh` is the dev lead watchdog on this host. The rulings of
each turn are in its run record. Today's rules added to AGENTS.md: milestones after the dev lead
runs; Blocked, Needs Terry and In Progress; Bot can move a card out of Backlog; the worktree guard
follows a subagent's shell folder; times only from a command; a turn's dev lead may use its whole
budget (D129).

**T04 at the close:** #0306 merged as PR #216 (f2744fb) at 4:26am on 2026-12-01, after Terry let it
run past its cap ("give it until 6am"); it is in Ready For Review. Its record is
docs/runs/v1.0-t04.md. So step 2 above starts with the keeper's install of `main` at f2744fb or
later. #0308 (T05) carries three items found during T04: README's `ssh agentspace` examples,
the "without a host" test names, and the keeper's leftover board-holder.json with no registry.

## Start here

1. **Read AGENTS.md whole, then this file, then D105 to D126 in docs/decisions.md.** AGENTS.md is
   the repo's rules. Where it says "the architect" for a laptop-only act (AWS, the operator, the
   lease CLI, installs, the reporter, the board watcher), that act is now the keeper's (D126), and
   you ask the keeper for it.
2. **Check your seat**: `git config user.name` and `user.email` set to the identity `main`'s commits
   carry, checked with `git log --format='%an %ae %cn %ce' -1` before your first push (AGENTS.md,
   "Git"). `gh auth status` exits 0. `localswim` reaches the board (`localswim board get --view
   lanes c74ddc68-9c3a-4434-8435-563c596d3229`, read as JSON, nothing printed whole).
3. **Find the keeper**: `ListAgents`, then send it one line saying you are up. Its name is
   `Agentspace keeper (laptop)`. If it isn't listed, Terry is the route.
4. **Read the playbook, [docs/architect.md](architect.md)**, its v1.0-T00, T00b and T00c lessons
   above all, and [docs/handoff-v0.12.md](handoff-v0.12.md)'s rules and pitfalls, which still hold.
5. **Then start v1.0-T01** (below) when Terry says so. Ask him through the keeper or directly, one
   question at a time.

## What you own, and what the keeper owns (D126)

| You (Architect, EC2) | The keeper (laptop) |
|---|---|
| The design: decisions, layouts, pins and rulings | AWS and `agentspace-operator`: deploy, sync, grow, retire, status |
| Reviews, `gh pr merge --squash --match-head-commit <sha>`, branch deletes after a merge succeeds | The lease CLI: every lease made, renewed and released, the CA key (D17) |
| Moving cards (only you), on the board through the host's `localswim` | Installs into the laptop's `%USERPROFILE%\.agentspace\bin`, and the live checks that need them |
| T01's dev lead, started on this host | The dev leads of T02 and T03, started on the laptop at your word (D124) |
| `scripts/milestones.json` (edit as text, commit, push) | The swimcoach reporter, which reads the laptop's checkout, so it pulls after your push |
| docs/, AGENTS.md, the run records you write | The board watcher, the samplers' watches, D122's backstop |

- **The keeper does your laptop half at your request, as a peer's request** (Terry's global
  CLAUDE.md): it weighs it under AGENTS.md, and anything only Terry can do goes to him. Ask it in
  one message per thing, saying what done looks like.
- **Anything that matters is written down**, in this repository or on a card, never only in a
  message.

## Where v1.0 stands (2026-11-30)

- **v1.0 (#0053) is In Progress.** Its T00 ran ahead of the layout, as three stories, all merged,
  installed and approved by Terry: the move to us-east-2 (#0279), the stable SSH alias (#0284) and
  memory in the EC2 console (#0287, D120, D121).
- **The real project, ItineraryWatch, has met most of the done-when** (D123): two multi-turn epics
  (v0.2, v0.3) on plan-sized leases, worked on its own board. Its v0.4 runs now. Its turns are
  measured in [docs/runs/v1.0-itinerarywatch-v01-t01.md](runs/v1.0-itinerarywatch-v01-t01.md).
  The host's stop after the last release is the part left: shown at the end of one of Terry's work
  sessions, or by D122's backstop (D125).
- **The layout (D123 to D125)**: three turns, seven stories, the plan in #0053's `agentspace-plan`
  block and [docs/plans/v1.0.json](plans/v1.0.json).

| Turn | Where | Stories | Agents at once | Lease |
|---|---|---|---|---|
| T01 | This host | #0291 E1.0-T01-S01 the sampler, sound (#0109, #0082); #0292 E1.0-T01-S02 `agentspace-agents` joins a worktree's subagents (#0282) | 5 | `--board c74ddc68-9c3a-4434-8435-563c596d3229 --epic 53 --turn T01`, size `m`, made by the keeper |
| T02 | The laptop | #0293 the keeper's helpers (#0190); #0294 the keeper's record write (#0289); #0295 `status -All` mid-terminate (#0278); #0296 plant tags and the fmt gate (#0285, #0288) | 9 | None |
| T03 | The laptop | #0297 the keeper enforces D122 (#0290); then the live close | 3 | None |

- **Each story card carries its gap, its done-when, its staffing and its branch.** Read the card
  before you start its dev lead. Every story is a child of #0053, with `blocks` links between turns
  and `references` links to the cards it carries.
- **Q19 is closed** (D123): sizes stay M class.

## Running T01 on this host

1. **Ask the keeper for T01's plan lease** (`--board ... --epic 53 --turn T01`), and for the
   `v1.0-T01` milestone to report once you've added it to `scripts/milestones.json` and pushed.
2. **Move #0291 and #0292 to In Progress in the same step as the milestone** (AGENTS.md: every
   story of a turn moves when the turn starts).
3. **Start the dev lead on this host**, named `v1.0 T01 dev lead (EC2)` (AGENTS.md, "Naming
   sessions"), in this checkout, with its own worktree per story. Its brief names both cards, the
   branch per story, D31 and D63's staffing rules, the slips list on the cards, and that every
   question for Terry comes to you.
4. **The watchdog**: `scripts/watchdog.ps1` needs PowerShell, which this host lacks; `scripts/watchdog.sh` is its host form. Use the app's
   turn notes from the dev lead's session, and a Monitor whose loop ends itself before 30 minutes,
   to hold AGENTS.md's 10-minute rule.
5. **T01's stories are Python and `box/tests`**: run them on this host with `python3 -m unittest`
   from `git archive` of the head, never from the worktree. `scripts\heavy-gate.ps1` is the
   laptop's.
   - **The archive MUST be the whole tree, not `box/` alone**: `test_agentspace_install.py` reads
     `docs/operator.md`, so a `box/`-only archive gives 3 errors and 1 failure. From a full
     archive of `main` at d1dd94d, `python3 -m unittest discover -s box/tests` ran 323 tests, OK, in
     73 seconds on this host (architect, 2026-11-30, 10:02am Eastern).
6. **Review, merge, move to Ready For Review**, then the live checks each card names. The ones on
   this host are yours; the one on the laptop (#0292's run over ItineraryWatch's kept record) is the
   keeper's, at your request.
7. **Close the turn**: archive the dev lead, remove the milestone, ask the keeper to send
   `swimcoach stop` and release the T01 lease. Then ask the keeper to start T02's dev lead on the
   laptop.

## This host

- **`m9g.xlarge`, 4 vCPUs, 16 GiB; root 8 GiB, 63% used at 9:42am** before your checkout. The
  standing order is AGENTS.md's: grow past 80%, never below the 60% floor without Terry's word.
  Ask the keeper (`agentspace-operator grow -Host agentspace -GiB <n>`, which ADDS `n`).
- **No PowerShell.** The repo's `scripts\*.ps1` (the mask, the watchdog, the heavy gate, the
  reporter, the observer) are the keeper's.
- **Your lease is the keeper's to hold and renew**, long-lived across turns as ItineraryWatch's
  architect's is. D122's backstop releases it after 2 hours without Terry's input, which stops the
  host and you with it: write anything worth keeping as you go.
- **Masking**: nothing you print may carry an account ID, an instance ID, a lease ID, a token or a
  full path to Terry's profile (AGENTS.md, "Terry's real files", the live mask rules).

## Rules you will meet first

- **ItineraryWatch is a clean room** (AGENTS.md): nothing in `SixbucksSolutions/ItineraryWatch-legacy`
  MAY be read.
- **This repository is public**: no account IDs, account-specific parameters or tokens committed.
- **Terry, by hand: one step per message.** AWS sign-in requests name `aws login --remote` in a
  fresh Incognito window, but AWS is the keeper's.
- **Times shown to Terry are `h:mm` plus `am` or `pm` in the laptop's zone**, which this host does
  not know: ask the keeper, or read the zone Terry's messages give. The host's own clock is Eastern
  today (`EST` in its login banner).
- **Every rule in a doc uses RFC 2119 wording; every line starts with a capital.**
- **Humor is for conversation with Terry only.**

## Open cards for Terry

- **#0286** (RAM in the console) is met by #0287, which he approved; it waits in Backlog for him to
  close.
- **The Windows findings** (#0269, #0270, #0272, #0274, #0275), #0280 and #0283 are after 1.0
  (D123).
