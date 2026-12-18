# Handoff: agentspace's architect, after v1.10, for v1.11

RFC 2119 keywords; the capitals are load-bearing.

**Written by `Agentspace Inception Architect (EC2)` on 2026-12-18, on Terry's word** ("Looks like it's time to
move v1.11 into in progress and then write a handoff to 1.11 and give me a post clear prompt", 9:07am Eastern).
It is the first thing the architect who lays out v1.11 (#0336) reads, and it stands alone.
[handoff-v1.10.md](handoff-v1.10.md) is now history, and this file carries what of it is still in use.
[handoff-v1.0-architect.md](handoff-v1.0-architect.md) is the day-one handoff for this seat and still holds
where this file does not replace it.

## Start here

1. **Read [AGENTS.md](../AGENTS.md) whole, then this file.** Then, in [decisions.md](decisions.md): D4 (profiles),
   D25 (one long-lived host a project), D107 and D111 (the move to us-east-2, the last region change), D131 (sizes),
   D166 (what a turn is), and D181 and D182 (v1.10, whose live check is still open, below).
2. **Read the epic, #0336, whole:** `localswim card get c74ddc68-9c3a-4434-8435-563c596d3229 336`. It holds five
   folded cards: #0280, #0315, #0317, #0014 and #0492. Never print a token.
3. **Read [architect.md](architect.md)**: "Breaking an epic into stories", "Running a turn" (rules 20 and 21 are
   new from v1.10), "Reviewing a pull request", "Closing a turn" and "Closing a release"; then "What went wrong" in
   [runs/v1.10-t01.md](runs/v1.10-t01.md).
4. **Check your seat:** `git pull`; `gh auth status` exits 0; and your git identity is the one `main`'s agent
   commits carry. Compare the two, and MUST NOT print the email.
5. **Arm the board watcher** under the Monitor tool, for 30 minutes, and again each time it expires:
   `cd /home/ubuntu/agentspace && python3 -I ~/briefs/board-watch.py 2>&1`. The script is on this host, outside
   the repository.
6. **v1.11 MUST NOT be laid out until Terry says so.** Its epic is in In Progress on his word, which is not the
   word to lay it out. Nothing of it is designed, numbered or created. The order is then:
   1. Check each card's premise against the code and, where it can be done harmlessly, on this host. A check that
      needs AWS (what images and zones exist) is the keeper's, asked through it.
   2. **Bring Terry the design one question at a time**, a card each, with a recommendation: the epic asks for his
      approval of each. A story MUST NOT be made for a card before he has approved its design.
   3. Record the design as a numbered decision and the layout as another, write `docs/plans/v1.11.json`, and
      create the stories with their board links in Ready For Work.
7. **No turn starts on the word to lay out.** Starting each turn takes a word of its own.

## Where things stand

- **v1.10 (#0335) is in Completed** (Terry, on the board, 9:53pm Eastern, 2026-12-17: "Reviewed & approved") with
  its five stories, #0487 to #0491, which ran as one turn, T01 (D182). **None of it is installed.** The keeper's
  live check on a throwaway `linux/amd64` host (D182 L5) comes first, on Terry's word, once he has made a GitHub
  token for `SixbucksSolutions/agentspace`; then the install and agentspace's host's sync (L6). **No install of
  v1.11 MAY come before L5 passes**, since an install of v1.11 carries v1.10's code with it, `box/system`
  included, which every Linux host takes at its next full run.
- **v1.11 (#0336) is in In Progress** on Terry's word (9:07am Eastern, 2026-12-18), moved by the architect.
  **No `v1.11` milestone is in `scripts/milestones.json`:** a release milestone counts its stories, never its
  epic, and v1.11 has none and no cap yet, so the architect who lays it out adds it with them, then tells the
  keeper. That is the architect's call of 2026-12-18 and goes to Terry if he wants it otherwise.
- **Releases are worked in version order** (Terry, 2026-12-15), so which comes next is not a question for him.
  v1.12 (#0337) follows v1.11, and v1.13 (#0338) follows that.
- **Backlog holds no loose card.** v1.10's one found card, #0492, is folded into v1.11.
- **The next free numbers, 2026-12-18:** decision D183, question Q32, card #0493. Check each before using it.
- **The host:** agentspace's `linux/arm64` host, `m` (4 vCPUs, 15 GiB), its 48 GB disk 28% used. Ask the
  keeper which lease holds it and when that lease ends; **an hour with no proof of life releases every lease on
  it and stops the host** (D153 F10).

## The scope ahead: v1.11

**Hosts anywhere: a region switch as a config change, hosts spread over zones, a smaller image, baked profiles,
and one Windows test.** The epic's "Done when" asks for **a design decision Terry approves for each card**, then
its stories merged and installed, **with a region switch shown live**.

**Each claim below was read at f80c14d on 2026-12-18.** Nothing was asked of AWS.

| Card | What | What the code shows |
|---|---|---|
| #0280 | Switching regions is a config change, 15 to 30 minutes | The region is a compile-time literal, below; it stands |
| #0315 | Hosts spread over the region's zones, best effort, never rehomed | Every new host takes one subnet, so one zone; it stands |
| #0317 | A smaller Ubuntu-like image | Linux hosts take Canonical's full Ubuntu 26.04 server image; it stands |
| #0014 | Versioned profiles as baked images; hosts replaced, not patched | Hosts patch in place at every boot and full run (D25); nothing is built |
| #0492 | A Windows test of the atomic write fails now and then | Seen once in three runs; Windows only, so a laptop story |

**#0280, the region:**
- **One literal, by design:** `agentspace_operator_api::region!()` is `"us-east-2"`, and its comment says it MUST be
  the only place the region is written in product code and that "The region is not configurable". `REGION` is
  made from it; six source files in five crates read one or the other (the operator, its API, `agentspace-run`,
  `agentspace-ssh-proxy` and `agentspace-sync`). The crates' tests hold 66 more literals, and the
  operator's conformance files and the specs more again (D107 counted 187 lines across the repository).
- **What a region also holds:** `stack-parameters.json` on the laptop gives one `SubnetId` and one `VpcId`, which
  exist in one region. Each host is a CloudFormation stack and an EBS disk in that region. The Linux images come
  from Canonical's public Systems Manager parameters, whose names are the same in every region, and Windows's
  from `/aws/service/ami-windows-latest/...`, so the image needs no change.
- **What made the last switch take hours** (D107, D111): the code change and its tests, then every host rebuilt
  from nothing, since `retire` deletes the stack and its disk, with no snapshot. A project's checkout and its
  sign-ins on the old disk went with it.
- **The design MUST settle:** where the region is set (a laptop file read at run time, as the subnet is); what
  happens to a host in the old region (kept and reachable, retired, or moved by snapshot); whether one project
  MAY hold hosts in two regions at once; what the 15 to 30 minutes counts; and **the live check the epic asks
  for**, which makes a host in a second region and so needs a subnet there and Terry's word.

**#0315, zones:** the template takes one `SubnetId`, and `deploy` creates every new stack with the one in
`stack-parameters.json`, so every host is in that subnet's zone. A spread needs a subnet a zone, and a rule for
choosing one at create: the zone with fewest agentspace hosts, say. **Not every instance type is offered in every
zone**, `m9g` and `c9g` included, which the keeper can read (`ec2 describe-instance-type-offerings`); a size that
is not offered in the chosen zone MUST fall back, not fail. A host is never moved once made (the card).

**#0317, the image:** `agentspace-platforms` names
`/aws/service/canonical/ubuntu/server/26.04/stable/current/<arch>/hvm/ebs-gp3/ami-id`. Whether Canonical publishes a
`server-minimal` parameter for 26.04 in us-east-2, for both arches, is a check for the keeper. `box/system` and the
bootstrap assume Ubuntu's packages (`ec2-instance-connect`, which v1.10's sync purges, `snapd`, `apt`), so Debian
is a larger change. **A host's image MUST NOT change on a live stack** (it replaces the instance and its disk;
the template says so), so a new image reaches new hosts only, and a live check needs a throwaway host.

**#0014, baked images:** under D25 a host is long-lived and patches itself. A host replaced rather than patched
loses its disk, which today holds the project's checkout, its sessions' transcripts, and any hand sign-in. v1.10
took one of those off the disk: the GitHub token is pushed from the laptop at every sync (D181 G5), and Claude
Code and Codex need no sign-in on a host for agents (D181 G1). **It is the largest card and the least urgent**;
the design MAY recommend moving it to a later release, which Terry decides.

**#0492, the Windows flake:** runs of the one test alone on the laptop, ten in a row at least, decide whether the
test or the code is at fault (the card's "Done means"). It needs Windows and nothing else, so it is a laptop
story under a Windows runner or a laptop dev lead, and can run beside the EC2 stories.

**What the layout MUST allow for:**
- **The region and the zone change programs the laptop runs** (the operator, the lease CLI, the ProxyCommand), so
  each such story gets a Windows check at its final head (D139 E1). The operator's conformance lane took 1 hour
  36 minutes on the laptop in v1.10-T01; run it once, at the stacked head, and each story that changes the
  operator's help runs the four files that copy it at its own head (architect.md, rule 21).
- **Live checks on real hosts are the keeper's**, on Terry's word: a host in a second region, a host in another
  zone, a host on a new image. Each costs a host for a while, and each is retired after.
- **v1.10's live check (L5) comes before any of them**, as above.

## What you own, and what the keeper owns (D126)

| You (Architect, EC2) | The keeper (laptop) |
|---|---|
| The design: decisions, layouts, pins, rulings | AWS and `agentspace-operator` |
| Reviews, merges, branch deletes, then card moves and messages | The lease CLI: every lease made, renewed and released |
| Moving cards (only you; only Terry moves to Completed) | Installs into the laptop's `bin`, and their live checks |
| `scripts/milestones.json` (as text; commit, push, tell the keeper) | The swimcoach reporter and `swimcoach stop` |
| docs/, AGENTS.md, run records, handoffs | Starting laptop sessions: every Windows runner |
| Starting and archiving every EC2 session, dev leads included | Archiving laptop sessions; Terry's sign-ins |

- **The keeper acts only on Terry's own typed words** for a lease release, a laptop session's start or archive,
  the keeper program's restart, or a host stopped by hand. Give Terry the exact line to type, one step at a
  time, the moment you know it is needed.
- **The app refuses `start_session` on a turn that another session's message began.** Start dev leads on the
  turn Terry's own message begins.

## Running it: what v1.10 taught

- **Five dev leads at once, one a story, finished in 4 hours of a 6-hour cap**; the Windows checks were most of
  the wait.
- **Read every time from a clock in the step that writes it.** The architect's ruling messages carried estimated
  times twice in T01, the second time stamped "read from the clock" without reading it. Run
  `TZ=America/New_York date '+%-I:%M%P'` in the same Bash call as the message's other work. A time Terry said
  something comes from his message's own timestamp in the transcript: grep for his words and take the first
  match whose `type` is `user`, never a later line of your own that quotes them.
- **A dev lead whose turn never ends reads no message.** When a ruling is not acknowledged, stop its turn with
  `stop_session` (rule 20), then have it confirm each subagent has stopped: `stop_session` stops only the turn.
- **Deferring the operator lane to the stacked head missed a help change for 2 hours** (rule 21).
- **Heavy runs MUST NOT go under `nohup`**: it ignores SIGHUP, and a test of the touch program's HUP handling
  failed under it and passed without it.
- **A plant's guard is never loosened on a real host.** A loosened plant ran this host's real `sudo -n true` as
  root once; it changed nothing.
- **The runner reads only masked output.** It printed a raw output file once, which put the laptop's 8.3 short
  user name in its own transcript; nothing was posted.
- **The runner and the architect's messages cross**: say which message a ruling answers, and put the whole
  list in the runner's first message.
- **The brief and the watchdog:** start from `~/briefs/v1.10-t01-common.md` and `~/briefs/wd-v1.10-t01.sh` on this
  host; `~/briefs/pr-watch-v110-t01.sh` watches a turn's pull requests and their comments.

## The review's checks, on every head

Run them on the head merged with `main`, in an extraction under `/home/ubuntu/review/`, never under `/tmp`,
and through `scripts/heavy-gate.sh` where heavy. architect.md, "Reviewing a pull request", is the rule; this is
the list:
- `cargo fmt --all --check`; the touched crates' tests; clippy, natively and for `x86_64-pc-windows-msvc`;
  rustdoc's link check for both; and `box/tests` for a change under `box/`.
- After `git init` and `git add -A` in the extraction: `cargo xtask anchors`, `scripts/check-plants-apply.ps1`,
  `scripts/check-alias-names.ps1` and the box-wording check.
- `scripts/scan-identifiers.ps1 -Head <ref> -Pr <n>`, its output read, since it exits 0 with hits.

## Open rows

- **v1.10's live check and install (D182 L5, L6)**, above, and then G8's logout of each Linux host's hand `gh`
  sign-in, on Terry's word, host by host. The lines Terry types to the keeper:
  1. Once he has made the token and stored it with `agentspace-operator github-token -Project agentspace`: "Yes,
     make a throwaway linux/amd64 agentspace host for v1.10's live check, run it from main without installing,
     and retire the host after."
  2. Once that passes: "Yes, install v1.10 and sync agentspace's host."
- **The first `sync` of v1.10 to agentspace's own host purges EC2 Instance Connect and restarts sshd** (the run
  record, #0488). The way back in is Run Command's `agentspace-sshd-restore`, which L5 shows first.
- **The Windows runner of v1.10-T01** is idle; its session is the keeper's to archive on Terry's word, and its
  logs under `as-runs\v110t01-winrun` on the laptop MAY now be deleted.
- **`/home/ubuntu/runs`** holds finished turns' output, v1.10's included, which MAY be deleted on Terry's word. It
  holds copies of real sampler records, so nothing of it MAY be posted or committed.
- **Carried from v1.09, unchanged:** `status -All` timed out twice in the keeper's check on 2026-12-12, and none
  has been reported since #0470's install; telling the other projects' keepers about the hour without proof of
  life is not known done; what is left of `t04s01-*` on the laptop MAY be deleted; and a plan's agent count can be
  low (v1.09-T02 counted 3 and saw 9).

## Rules you will meet first

- **ItineraryWatch is a clean room:** nothing in `SixbucksSolutions/ItineraryWatch-legacy` MAY be read.
- **This repository is public:** no account, instance, subnet, VPC or lease ID, no alias, token or profile path
  is committed or printed. A region's subnet and VPC IDs are account-specific, so they stay in the laptop's
  `stack-parameters.json`.
- **Other projects' sessions MAY be messaged** and MUST NOT otherwise be acted on.
- **The laptop's C: keeps 200 GB free** before any run there.
- **Every rule in a doc uses RFC 2119 wording, and every line starts with a capital.** Humor stays in
  conversation.
