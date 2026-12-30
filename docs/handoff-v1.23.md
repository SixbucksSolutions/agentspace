# The architect's handoff: v1.23 (#0615), more than one host a project

RFC 2119 keywords; the capitals are load-bearing. Written on 2026-12-30, for an architect who remembers nothing. It stands alone. Times are Eastern.

## Where it stands on the evening of 2026-12-30

- **v1.22 (#0640) is installed since 4:11pm and in Ready For Review,** its seven stories with it. No dev lead runs, no test host of ours is there, and `milestones.json` holds none.
- **v1.23 is not laid out, and nothing of it is written.** Laying it out is your first work once Terry has put #0640 in Completed, and needs no further word (D241).
- **Your host is small between two turns,** 2 CPUs and 8 GiB. Build nothing there but what `uv run check.py` does, 3 to 5 minutes, and ask for the turn's own size in the key.
- **Dev leads run at Opus/high again** (AGENTS.md, "Models by role"). Terry had all of v1.21's and v1.22's run on Astra/high in Codex, fast. Whether v1.23's do is his to say: ask him with the key. Both releases went well so.
- **One paste of his is still open, and is his alone to send:** a rule for his global `CLAUDE.md` on the laptop, that an agent which starts `codex exec` passes `--verbosity low` and asks for terse messages.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`, branch `main`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **Read all of #0615 first.** Its scope is Terry's own words and MUST NOT grow: "leanly scoped to multi-host-per-project". A need that turns up goes to a later release (D225 V1).
3. **Read [decisions-index.md](decisions-index.md) whole,** then the decisions that it names. For this release: D25, D91, D194, D199, D210, D219, D225, D241, D244, D248, D252, D253 and D257.
4. **What "laid out" means is D214,** and the order of the work is: the design as D259 and the layout as D260 in [decisions.md](decisions.md), each with its entry in the index; `docs/plans/v1.23.json`; a card for each story, a child of #0615, made in Ready For Work; the plan at the top of #0615; AGENTS.md's bullet; `uv run check.py`; the push. [plans/v1.22.json](plans/v1.22.json), D257, D258 and #0710 are the models. Then tell Terry in a few lines, with one paste for the key.

## The scope ahead: v1.23

The card has it, with the list of what stands in the way and what the design has to settle. In short: a lease says its project, its hostname and its OS and architecture, a new hostname makes a new host, each host stops by itself, its name says why it exists, and `host-001` goes.

- **It reaches almost every file that knows a host,** since a host is its project and platform everywhere today: the lease and host records, the stack's name, the operator's `-Host`, the guard, the keeper's holders, the board's forward, the token's push, the sampler and the EC2 names. So the first thing to settle is one type for a host's identity, and which story brings it before the others can use it. D214 wants stories that do not wait on each other: v1.22 did it by a name that `main` could hold already (D258 P4), which is the first thing to look for here.
- **Hosts that are there MUST get a name without being made again,** their disks and what is on them untouched, and no session is cut off on the day.
- **The lines of "Needs first" on the card are old.** #0614 comes after it, as v1.25 (D246 T5).
- **What v1.22 left for it:** the zone check and the fast scratch disk belong to a host and not to a project, and read the host's own record already.

## What v1.22 taught, for the next layout

- **Measure a fear before you design round it.** The Intel machines' half as many cores did not show at all: the disk was the whole wait.
- **Real hosts found what no test had:** what a new disk reads as, and Linux opening it right after the format. Each came within 20 minutes of the first code, since real hosts were there from the turn's first minutes.
- **Ask for the hosts that a check needs with a GPU early.** Each takes 9 minutes to make and 6 to 8 to shut down (#0717), and AWS had none in one zone that afternoon.
- **The four stories with code were in 51 minutes after the start,** and the whole release 2 hours 48 minutes after it, where the layout had 8.5 hours. What set the pace were real hosts, the laptop's builds, 3 to 5 minutes each and one at a time, and the architect's own slips.
- **agentspace's next turn SHOULD ask its own lease with `--fast-scratch`,** for the build disk that each turn adds and removes: builds, extractions and `uv`'s cache are what it is for. It is gone at each stop, so run logs that a record needs MUST be copied to `/data/d` before the turn ends.
- **The scripts of the turn** are in `/data/d/briefs/v1.22/`: `common.md` and `codex.md` (the leads' briefs), `make_prompts.py`, `run-lead.sh`, `tell.sh`, `tell-lead.sh`, `inbox.sh`, `follow-mail.py` and `turn-watch.py` (the two watches), `review.sh`, `post-win.sh`, `when-clean.sh`, `merge.sh`, which takes turns by a lock, and `make_cards.py` with `cards.py`. The leads' run evidence is in `evidence/` there, copied from the build disk before it was removed. The scripts name the disk `0640-build-output`, the folder `/data/d/briefs/v0640` and hosts `v0640-`: change these three.

## What only Terry can say

The key that starts a turn, an install, a retire, and what costs money or a license. Everything else is yours (D213, D240, D241). He wants a few lines at a time, the answer first, and one paste in a block of its own.
