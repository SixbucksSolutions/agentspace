# Handoff: agentspace's architect, after v1.09, for v1.10

RFC 2119 keywords; the capitals are load-bearing.

**Written by `Agentspace Inception Architect (EC2)` on 2026-12-17, after v1.09-T03's merge, and brought up to
date that day on Terry's word** ("take a lease for 1.10, write its handoff and a post clear prompt"). It is the first
thing the architect who lays out v1.10 (#0335) reads, and it stands alone.
[handoff-v1.09.md](handoff-v1.09.md) is now history, and this file carries what of it is still in use.
[handoff-v1.0-architect.md](handoff-v1.0-architect.md) is the day-one handoff for this seat and still holds
where this file does not replace it.

## Start here

1. **Read [AGENTS.md](../AGENTS.md) whole, then this file.** Then, in [decisions.md](decisions.md), D7, D10,
   D17, D21 and D24 (the CA, the certificates and their lives), D166 (what a turn is), and Q2.
2. **Read the epic, #0335, whole:** `localswim card get c74ddc68-9c3a-4434-8435-563c596d3229 335`. It holds
   three folded cards. Never print a token.
3. **Read [architect.md](architect.md)**: "Breaking an epic into stories", "Running a turn", "Reviewing a
   pull request", "Closing a turn" and "Closing a release"; then "What went wrong" in
   [runs/v1.09-t01.md](runs/v1.09-t01.md), [runs/v1.09-t02.md](runs/v1.09-t02.md) and
   [runs/v1.09-t03.md](runs/v1.09-t03.md).
4. **Check your seat:** `git pull`; `gh auth status` exits 0; and your git identity is the one `main`'s
   agent commits carry. Compare the two, and MUST NOT print the email.
5. **Arm the board watcher** under the Monitor tool, for 30 minutes, and again each time it expires:
   `cd /home/ubuntu/agentspace && python3 -I ~/briefs/board-watch.py 2>&1`. The script is on this host,
   outside the repository.
6. **v1.10 MUST NOT be laid out until Terry says so.** Nothing of it is designed, numbered or created. The
   order is then:
   1. Check each card's premise against the code and, where it can be done harmlessly, on this host.
   2. **Bring Terry the design one question at a time**, a card each, with a recommendation: the epic asks for his
      approval of each. A story MUST NOT be made for a card before he has approved its design.
   3. Record the design as a numbered decision and the layout as another, write `docs/plans/v1.10.json`, and
      create the stories with their board links in Ready For Work.
7. **No turn starts on the word to lay out.** Starting each turn takes a word of its own.

## Where things stand

- **v1.09 (#0334) is in Completed** (Terry, 4:26pm Eastern, 2026-12-17) with its six stories, #0480 to #0484 and
  #0486, which ran in three turns. All of it is installed on the laptop and on agentspace's host.
- **Releases are worked in version order** (Terry, 2026-12-15), so which comes next is not a question for
  him. v1.10 (#0335) is next, and v1.11 (#0336) follows.
- **Backlog holds no loose card**, and v1.09's turns left none.
- **The next free numbers, 2026-12-17:** decision D181, question Q32, card #0487. Check each before using it.
- **The host:** agentspace's `linux/arm64` host, `m` (4 vCPUs, 15 GiB), its 48 GB disk 28% used.
- **v1.10's lease is made** (the keeper, on Terry's word): a resident lease, size `m`, that ends at 4:27pm Eastern,
  2026-12-18. The resident lease before it runs out by itself at 7:48am that day, which changes nothing.
  **An hour with no proof of life releases both and stops the host** (D153 F10), so after a long silence ask the
  keeper for a new one. T01's plan lease is asked for only once there is a plan and Terry says to start.

## The scope ahead: v1.10

**Credentials and trust: three cards from the MVP's days.** The epic's "Done when" asks for **a design decision
that Terry approves for each card** before its stories, so the design goes to him, one question a card, each
with a recommendation.

**Each claim below was read at 13a0954 on 2026-12-17.** What is said of this host was read on it that day, as a
`linux/arm64` host. No `linux/amd64` or Windows host was looked at.

| Card | What | What the code shows |
|---|---|---|
| #0009 | Credentials for each project, with no sign-in on each host | Nothing is built. Q2, where they live, is open and Terry's |
| #0010 | A released lease's certificate is revoked | Nothing is built: no `RevokedKeys` and no KRL in `box/`, the crates, driver.md or operator.md. D10 and D24 bound the exposure at 24 hours |
| #0032 | The CA's trust on a host, hardened: seven points and two moved ones | Most stand, one is met, and one differs by platform, below |

**#0032, point by point:**
- **A second key line in `agentspace_ca.pub` passes: it stands.** `check_pair` in `crates/agentspace-ca/src/keys.rs`
  compares the first two words only, and `sync` then sends the whole file.
- **`install.sh` checks only that the file is not empty: it stands** (`[ ! -s agentspace_ca.pub ]`).
- **The `sshd -T` check reads files only: it stands, and it misses something real.** On this host `sshd -T` prints
  `authorizedkeyscommand none`, while the running sshd was started with `-o AuthorizedKeysCommand ...` for
  EC2 Instance Connect, below. `systemctl cat ssh.service` shows it.
- **The CA is trusted for every account: it stands on Linux**, where no `AllowUsers` or principals file is set. A
  Windows host has `AllowUsers agent`.
- **The staging folder is the fixed `/tmp/agentspace-system`, run with `sudo bash`: it stands** on Linux
  (`crates/agentspace-platforms/src/lib.rs`).
- **EC2 Instance Connect is a second way in: it stands, and it is live.** Its package is installed here, and its
  drop-in, `/usr/lib/systemd/system/ssh.service.d/ec2-instance-connect.conf`, passes sshd its key command.
- **`ubuntu`'s `authorized_keys` holds one key on this host**, which no certificate or lease governs. The card does
  not name it. It is a third way in, and MAY be the way back in that a change here needs, so find out whose it is
  before anything is closed.
- **A refused login's `ssm-session-worker` counts as activity: it is met.** `agentspace-idle-check` counts a
  worker only when it holds a connection to port 22 or has a child.
- **The CA file's CRLF line ending: it stands.** The installed `/etc/ssh/agentspace_ca.pub` has one.
- **`deploy` checks the CA only at its last sync: met for a host's stack it creates**, which operator.md's `deploy`,
  step 3, says is checked first. Read there, not in the code.

**What the design MUST settle:**
- **#0010, how a revocation reaches a host that is stopped.** The last release stops the host (D153 F3), so a list
  sent at release can find no host to take it. A host that starts again MUST NOT accept the old certificate
  before it has the list. Whether `renew` revokes the certificate it replaces, and whether D24's 24-hour maximum
  then changes, go with it.
- **#0009, whose credentials and where.** Claude Code, Codex and `gh` each sign in their own way. A long-lived token
  kept on the laptop or on a host is a new secret to guard, so this is Terry's call.
- **#0032, what would lock Terry out.** `AllowUsers`, a principals file and the removal of Instance Connect each
  change how a host is reached. Each needs a way back in that is shown before it is installed, and a live check on
  a host that can be spared.

**What the layout MUST allow for:**
- **`box/system` is built into the operator**, so a story that changes it changes a program the laptop runs. It
  needs a Windows check at its final head (D139 E1): the tests of `agentspace-platforms` and `agentspace-sync`,
  about 5 minutes. A story in the CA, credential or lease crates needs its own lanes too.
- **A live check on a real host is the keeper's**, on Terry's word, and a mistake here can shut a host to everybody.
- **The Windows host follows the same trust**, from `box/windows`.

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
- **The app refuses `start_session` on a turn that another session's message began.** Start dev leads on
  the turn Terry's own message begins.

## Running it: what v1.08 and v1.09 taught

- **One dev lead a story, all at once.** v1.09's three turns took 1 hour 53, 1 hour 35 and 1 hour 22 minutes of
  caps of 5, 4 and 3 hours.
- **Run a card's claim before laying it out, not only read it.** #0485 had its worse half backwards, and a run of
  a few minutes showed it (D180).
- **Have each dev lead check the premises before it tasks anyone,** and send the exact words of any new message
  for a ruling. It found a fault in two of v1.09's three turns.
- **An independent review with a harness of its own finds what cases miss.** A second build compared over thousands
  of random inputs found the hole in D177 M8, and seven plants that no case caught in T03.
- **`box/tests` is run from a whole `git archive` extraction**, with SIGHUP at its default (T03).
- **A stand-in MUST NOT run under the name `claude`** without AGENTS.md's rule for it (T01).
- **Windows time can be the turn.** Where the operator lane is needed, run it once, at the last head (1 hour 49
  minutes in v1.08), with the heads stacked.
- **The runner's starting prompt says to do nothing before the architect's first list**, and to end its turn
  between runs, since a message to a laptop session waits for its turn to end.
- **A message to a busy session waits too**, so a ruling and a question can cross. Say which message a ruling
  answers.
- **The board is reached through the laptop's connection.** When it drops, every `localswim` call here says
  "unreachable". Ask the keeper whether the board answers there, and wait (T03).
- **Times are read from a clock in the step that writes them**, and a count is passed on only once it is checked.
- **The brief and the watchdog:** start from `~/briefs/v1.09-t03-common.md` and `~/briefs/wd-v1.09-t03.sh` on this
  host.

## The review's checks, on every head

Run them on the head merged with `main`, in an extraction under `/home/ubuntu/review/`, never under
`/tmp`, and through `scripts/heavy-gate.sh` where heavy. architect.md, "Reviewing a pull request", is the
rule; this is the list:
- `cargo fmt --all --check`; the touched crates' tests; clippy, natively and for
  `x86_64-pc-windows-msvc`; rustdoc's link check for both; and `box/tests` for a change under `box/`.
- After `git init` and `git add -A` in the extraction: `cargo xtask anchors`,
  `scripts/check-plants-apply.ps1`, `scripts/check-alias-names.ps1` and the box-wording check.
- `scripts/scan-identifiers.ps1 -Head <ref> -Pr <n>`, its output read, since it exits 0 with hits.

## Open rows

- **Each row of the last handoff:** v1.08's live checks had all passed. The no-dialog test (#0479) is fixed by
  #0482, so D176's rule for a run that fails on it alone is no longer needed.
- **`status -All` timed out in the keeper's check on 2026-12-12**, twice. #0470 took the throttling off that
  check, and none has been reported to the architect since its install.
- **Not known done, carried from v1.05:** telling the keepers of ItineraryWatch, swimcoach, MobileFlow and
  Personal Assistant about the hour without proof of life, with [using-agentspace.md](using-agentspace.md). v1.08
  changed two things they are told, that only a live lease starts a host and that `lease touch` reaches it, so
  one message MAY cover all of it.
- **`/home/ubuntu/runs`** holds finished turns' output, v1.09's included, which MAY be deleted on Terry's word. It
  holds copies of real sampler records, so nothing of it MAY be posted or committed.
- **What is left of `t04s01-*` on the laptop** MAY be deleted (handoff-v1.09.md).
- **A plan's agent count can be low** (v1.09-T02): the plan counted 3 agents, and 9 were seen at once. `m` held it
  by D131's floor for 3 or more agents. F1 was not changed on one turn.

## Rules you will meet first

- **ItineraryWatch is a clean room:** nothing in `SixbucksSolutions/ItineraryWatch-legacy` MAY be read.
- **This repository is public:** no account, instance or lease ID, no alias, token or profile path is
  committed or printed.
- **Other projects' sessions MAY be messaged** and MUST NOT otherwise be acted on.
- **The laptop's C: keeps 200 GB free** before any run there.
- **Every rule in a doc uses RFC 2119 wording, and every line starts with a capital.** Humor stays in
  conversation.
