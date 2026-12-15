# Handoff: agentspace's architect, after v1.07, for v1.08

RFC 2119 keywords; the capitals are load-bearing.

**Written by `Agentspace Inception Architect (EC2)` on 2026-12-15, at 3:46pm Eastern, on Terry's
word** ("Create a handoff doc for 1.08 and then a post clear prompt so you can attack it with
cleared memory"). It is the first thing the architect who lays out and runs v1.08 (#0453) reads,
and it stands alone. [handoff-v1.06.md](handoff-v1.06.md) is now history, and this file carries what
of it is still in use. [handoff-v1.0-architect.md](handoff-v1.0-architect.md) is the day-one handoff
for this seat and still holds where this file does not replace it.

## Start here

1. **Read [AGENTS.md](../AGENTS.md) whole, then this file, then D171** in
   [decisions.md](decisions.md), v1.08's design. Read D153 (F1 to F15), D156 (T4, T8 to T11), D158 and
   D161 (P1, P4) where D171 cites them, and D166 for what a turn is.
2. **Read the epic, #0453, whole:** `localswim card get c74ddc68-9c3a-4434-8435-563c596d3229 453`.
   It holds the nine folded cards. Never print a token.
3. **Read [architect.md](architect.md)**: "Breaking an epic into stories", "Running a turn",
   "Reviewing a pull request", "Closing a turn" and "Closing a release"; then "What went wrong" in
   [runs/v1.07-t03.md](runs/v1.07-t03.md).
4. **Check your seat:** `git pull`; `gh auth status` exits 0; and your git identity is the one
   `main`'s agent commits carry. Compare the two, and MUST NOT print the email.
5. **Arm the board watcher** under the Monitor tool, for 30 minutes, and again each time it expires:
   `cd /home/ubuntu/agentspace && python3 -I ~/briefs/board-watch.py 2>&1`. The script is on this
   host, outside the repository.
6. **v1.08 is laid out** (D172, on Terry's word at 4:11pm Eastern, 2026-12-15): #0468 to #0474, in two
   turns. Read D172 and [plans/v1.08.json](plans/v1.08.json) next; where this file and D172 differ,
   D172 is right. Starting a turn takes a word of its own.

## Where things stand

- **v1.07 (#0452) is in Completed** (Terry, 1:09pm Eastern, 2026-12-15), all ten stories with it. It
  left nothing to install, no pull request is open, and `milestones.json` holds none.
- **v1.08 (#0453) is in Ready For Work**, blocked by nothing, designed in D171 and laid out by D172.
  Backlog holds no loose card.
- **Releases are worked in version order** (Terry, the same day), so which comes next is not a
  question for him. v1.09 (#0334) follows.
- **The host:** agentspace's `linux/arm64` host, 4 vCPUs and 15 GiB (`m`), its disk 27% used.

## What v1.08 is, and why

**A host runs only for a live lease, and every start is traced.** Three facts from the design work
save finding them again:
- **The keeper's own proof check restarted agentspace's host on 2026-12-14**, as far as its logs can
  show (#0467; D171 has the timeline). Its ssh read was under way when the last release stopped the
  host. The read's ProxyCommand waited for `stopped`, then started it. It can happen again at any last
  release until G1 and G2 are installed.
- **Until then, a host found running after its last release is this.** The guard stops it about 15
  minutes later, or the keeper runs `agentspace-operator down -Host <project> -Unleased`.
- **What started personal-assistant's host (#0439) is not known**, and no log can say. G1 closes the
  way the code leaves open, and G3 names the next one. A story MUST NOT claim to have found it.

## The stories proposed

**The proposal D172 replaced**, kept for its last column, where the code is. T01 is five stories at once and T02 is one, all built on EC2 (D139 E1),
each with a Windows check at its final head.

| Story | Rulings (D171) | Cards | Where the code is |
|---|---|---|---|
| T01, what starts a host | G1, G2's ProxyCommand side, G3, G9 | #0439, #0467, #0420 | `agentspace-ssh-proxy` (`host.rs`, `choose` and `lease_key`; `lib.rs`, `up_over`); `agentspace-box` (`wait.rs`, `start_and_wait_with`); `agentspace-operator` (`commands.rs`, `provision_gate.rs`) |
| T01, touch reaches the host | G4 | #0438 | `agentspace-cli` (`commands/touch.rs`, and `renew`) |
| T01, the keeper's check | G2's keeper side, G5, G6 | #0436, #0445 | `agentspace-keeper` (`idle.rs`, `watch.rs`, `main.rs`) |
| T01, untracked paths | G8 | #0451 | `agentspace-sync` (`fingerprint.rs`, the `git status --porcelain` read) |
| T01, when the last walk looked | G10 | #0423 | `agentspace-connections` (`line.rs`, `walk.rs`); `agentspace-driver-ec2` (`walk.rs`); `test-unmet-release-ends-connections.ps1` |
| T02, no repeated wait | G7 | #0446 | `agentspace-box` (`wait.rs`) and the programs that start a nested `up` |

**Points each card MUST settle before its story starts** (architect.md, "Breaking an epic into
stories", steps 4 and 8):
- **G1, where the check sits.** The start-and-wait step in `agentspace-box` knows nothing of leases,
  and a provisioning run uses it too. So the check has to be handed in, as a question the step asks
  right before each `start-instances`. A check made only before the step misses #0467.
- **G1, what is live:** the keeper's own reading, `live_hosts` in `idle.rs`: `pending`, or `ready`
  with `expires_at` still ahead. A `pending` lease's provisioning run MUST still start its host.
- **G1, a record that cannot be read** starts nothing. The retry is the one `lease_key` already makes.
- **G1's words:** the refusal MUST name no operator command and no backend, as every caller's line.
- **G2 wins over nested.** With `AGENTSPACE_NO_START` set, nothing starts the host, whatever
  `AGENTSPACE_NESTED` says. The name and its meaning are the pin between two stories. `IdleRunner`
  passes no environment today, so the keeper's side has to add that.
- **G3's file:** its path, form and sharing follow `guard.log`'s, and [state.md](state.md) lists it.
  Image names only: a command line can carry what MUST NOT be printed.
- **G4, a stopped host under a live lease:** the touch's ssh starts it, which is what a lease means
  (D153). The bound on that ssh is the card's to set. `lease-api.md`, `using-agentspace.md` and
  D158 U8's wording change with it.
- **G5, what a keeper does as it ends** while a check runs, and that one keeper never runs two checks.
- **G6 measures before it changes anything.** The measurement needs Windows, so it is the Windows
  runner's, taken before and after.
- **G10, every reader of the release's line** in `conformance\lease-cli` and the crates' tests is found
  first. `test-release-stop.ps1` and `test-unmet-lease-platform-create.ps1` read the file too.
- **Shared docs:** operator.md, state.md and lease-api.md are each touched by more than one story.
  Each card names its sections, and the later merge rebases.

**Sizing:** v1.07's T01, five stories at once with one laptop operator lane of more than 1 hour 29
minutes, took 4 hours 21 minutes. The first story above touches the operator and the ProxyCommand,
so its Windows check will be the long one. A cap of 5 hours for T01 and 3 for T02 fits that.

**Done when** (the epic's): every card's own "Done when" is met, merged and installed, with the
keeper's live checks. The installs change the operator, the ProxyCommand, the lease CLI and the
keeper, so the keeper program's restart needs Terry's typed word. The live checks to name on the cards:
a last release after which the host stays stopped; a `start.log` line for the next start; a
`lease touch` that moves the host's proof file; and a full run timed before and after G7.

## What you own, and what the keeper owns (D126)

| You (Architect, EC2) | The keeper (laptop) |
|---|---|
| The design: decisions, layouts, pins, rulings | AWS and `agentspace-operator` |
| Reviews, merges, branch deletes, then card moves and messages | The lease CLI: every lease made, renewed and released |
| Moving cards (only you; only Terry moves to Completed) | Installs into the laptop's `bin`, and their live checks |
| `scripts/milestones.json` (as text; commit, push, tell the keeper) | The swimcoach reporter and `swimcoach stop` |
| docs/, AGENTS.md, run records, handoffs | Starting laptop sessions: every Windows runner |
| Starting and archiving every EC2 session, dev leads included | Archiving laptop sessions; Terry's sign-ins |

- **The keeper acts only on Terry's own typed words** for a lease release, a laptop session's start or
  archive, the keeper program's restart, or a host stopped by hand. Give Terry the exact line to type,
  one step at a time, the moment you know it is needed.
- **The app refuses `start_session` on a turn that another session's message began.** Start dev leads
  on the turn Terry's own message begins.

## Running it: what v1.07 taught

- **Check each card's premise at `main` before anyone is tasked.** In v1.07 two cards were wrong in part
  (#0449, #0464), and D171's reading overturned what this architect had just told Terry about
  #0439. Line numbers in the folded cards are old.
- **Ask for the Windows runner's word before the first pull request is final.** T02 lost 1 hour 46
  minutes to that wait. A story waiting on Terry goes to Needs Terry at once, with the line he types.
- **A message to a laptop session in mid-turn is held until its turn ends.** What it MUST see at once
  goes on its card. If it waits on you and you on it, tell Terry.
- **A dev lead's model is checked before it builds.** `start_session` gave EC2 dev leads Opus at
  medium effort, so raise each to high. A laptop dev lead starts on the keeper's Sonnet (AGENTS.md,
  "Models by role").
- **A claim that a review was blind or independent is checked** against what the reviewer was given.
- **The Windows runner's list names each run's `heavy-gate.ps1` line.** T03's runner ran its four
  without the gate.
- **A test of a check MUST fail a loosened copy of the check**, and a test that fails at the head is
  run at `main` before it is called pre-existing.
- **Times are read from a clock in the step that writes them.** T03 slipped on it again.
- **The brief:** start from `~/briefs/v1.07-t03-common.md` on this host, which holds the standing rules
  for a dev lead. Change its turn, stories, file ownership and gate run numbers.
- **The watchdog:** copy `~/briefs/wd-v1.07-t03.sh` for the new turn's stamps, touch
  `~/briefs/wd-<release>-<turn>-<lead>.stamp` on each status, and run it under the Monitor tool.
- **Archiving a dev lead:** auto mode can answer that a hook changed the call. Send it once more, alone,
  with exactly the input the refusal quotes. A worktree still locked afterwards is unlocked only once
  the process its lock names is gone.

## The review's checks, on every head

Run them on the head merged with `main`, in an extraction under `/home/ubuntu/review/`, never under
`/tmp`, and through `scripts/heavy-gate.sh` where heavy. architect.md, "Reviewing a pull request", is
the rule; this is the list:
- `cargo fmt --all --check`; the touched crates' tests; clippy, natively and for
  `x86_64-pc-windows-msvc`; and rustdoc's link check for both.
- After `git init` and `git add -A` in the extraction: `cargo xtask anchors`,
  `scripts/check-plants-apply.ps1`, `scripts/check-alias-names.ps1` and the box-wording check.
- `scripts/scan-identifiers.ps1 -Head <ref> -Pr <n>`, its output read, since it exits 0 with hits.
- **A new program start in the operator's or the ProxyCommand's crates turns throttling off** (D161
  P1); their source-shape tests fail one that does not.

## Open rows

- **Two laptop sessions of v1.07-T03** were to be archived on Terry's word: its dev lead and its
  Windows runner. Whether that was done is not known here; ask the keeper.
- **T04's `t04s01-*-gate` folders are no longer on the laptop** (D172, K11). What is left of
  `t04s01-*` there MUST stay until #0423's story has read what it needs
  from them.
- **`status -All` timed out in the keeper's check on 2026-12-12**, twice. G6's measurement is where it
  is looked at.
- **Not known done, carried from v1.05:** telling the keepers of ItineraryWatch, swimcoach, MobileFlow
  and Personal Assistant about the hour without proof of life, with
  [using-agentspace.md](using-agentspace.md). G1 and G4 change what they are told, so one message after
  v1.08's install MAY cover both.
- **`/home/ubuntu/runs`** holds 1.7 GB of finished turns' output, which MAY be deleted.

## Rules you will meet first

- **ItineraryWatch is a clean room:** nothing in `SixbucksSolutions/ItineraryWatch-legacy` MAY be read.
- **This repository is public:** no account, instance or lease ID, no alias, token or profile path is
  committed or printed.
- **Other projects' sessions MAY be messaged** and MUST NOT otherwise be acted on.
- **The laptop's C: keeps 200 GB free** before any run there.
- **Every rule in a doc uses RFC 2119 wording, and every line starts with a capital.** Humor stays in
  conversation.
