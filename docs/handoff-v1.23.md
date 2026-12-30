# The architect's handoff: v1.23 (#0615), more than one host a project

RFC 2119 keywords; the capitals are load-bearing. Written on 2026-12-30, for an architect who remembers nothing. It stands alone. Times are Eastern.

## Where it stands on the evening of 2026-12-30

- **v1.22 (#0640) is installed since 4:11pm and in Completed,** its seven stories with it. No dev lead runs, no test host of ours is there, and `milestones.json` holds none.
- **v1.23 is laid out since that evening, by D259 and D260,** as nine stories, #0720 to #0728, in two turns, and nothing of it is built. **The rest of this page was written before that.** What it leaves open is settled there, and where they differ, D259 and D260 are right. The next step is the key (D260 L2). Then come the briefs, made from v1.22's in `/data/d/briefs/v1.22/`; the cards' texts are in `/data/d/briefs/v1.23/`.
- **Your host is small between two turns,** 2 CPUs and 8 GiB, on a lease of size `s` made at 4:22pm that lives 24 hours at most. It is not `--resident`, which takes only `xs` and `m`. Build nothing there but what `uv run check.py` does, 3 to 5 minutes, and ask for the turn's own size in the key.
- **Dev leads run at Opus/high again** (AGENTS.md, "Models by role"). Terry had all of v1.21's and v1.22's run on Astra/high in Codex, fast. **All of v1.23's do too, reviewers among them,** on his word of that evening. Both releases went well so.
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
- **The card's older texts name v1.17 to v1.20 as they were numbered then,** and so are the lines of "Needs first". #0614 comes after it, as v1.25 (D246 T5).
- **What v1.22 left for it:** the zone check and the fast scratch disk belong to a host and not to a project, and read the host's own record already.

## What the code says about a host's identity (read on 2026-12-30, for the design)

- **`HostKey { project, platform }` is the identity,** in `crates/agentspace-hosts/src/key.rs`, with 1,049 uses in 115 files of 10 crates, tests among them: `agentspace-sync` 30 files, `-operator` 23, `-driver-ec2` 17, `-hosts` and `-keeper` 13 each, `-keeper-files` 6, `-alias` and `-cli` 4 each, `-ssh-proxy` 3 and `-guard` 2. Its members are public.
- **Every other name is worked out from it there:** `host_name()`, `stack_name()`, `tailscale_name()`, `operator_alias()`, `host_key_name()` and `folder_name()`. The paths of a host's key, certificate, log, stamp and locks come from it too (`paths.rs`), and many of those have an older twin that takes a project alone and means its `linux/arm64` host.
- **A stack cannot be renamed in CloudFormation, and docs/state.md, rule 2, says that a record's stack is always its key's name.** So a host that is there keeps its stack's name for life while its own name changes. The architect's first idea, not decided: the key gets the hostname as a third member, a record keeps the stack, folder and key names that it was made with, and only a new host's are worked out from its hostname. The rule in state.md changes with it.
- **`host-<nnn>` is made in `agentspace-alias/src/stable.rs`** and used by the driver's `stable.rs`, `console_name.rs`, `walk.rs`, `stop.rs` and `ops.rs`, the CLI's `create.rs` and `support.rs`, `agentspace-credential` and `box/bootstrap.sh`.
- **This was a search and a read of `key.rs`, and no more.** How each crate finds a host in the records is not read yet.

## What v1.22 taught, for the next layout

- **Measure a fear before you design round it.** The Intel machines' half as many cores did not show at all: the disk was the whole wait.
- **Real hosts found what no test had:** what a new disk reads as, and Linux opening it right after the format. Each came within 20 minutes of the first code, since real hosts were there from the turn's first minutes.
- **Ask for the hosts that a check needs with a GPU early.** Each takes 9 minutes to make and 6 to 8 to shut down (#0717), and AWS had none in one zone that afternoon.
- **T02's four stories of programs were in 51 minutes after its start,** and the whole release was merged 2 hours 48 minutes after the key and installed 2 hours 57 after it, where the layout had 8.5 hours. The layout itself took 22 minutes. Terry: "Felt very fast". What set the pace were real hosts, the laptop's builds, 3 to 5 minutes each and one at a time, and the architect's own slips.
- **agentspace's next turn SHOULD ask its own lease with `--fast-scratch`,** for the build disk that each turn adds and removes: builds, extractions and `uv`'s cache are what it is for. It is gone at each stop, so run logs that a record needs MUST be copied to `/data/d` before the turn ends.
- **The scripts of the turn** are in `/data/d/briefs/v1.22/`: `common.md` and `codex.md` (the leads' briefs), `make_prompts.py`, `run-lead.sh`, `tell.sh`, `tell-lead.sh`, `inbox.sh`, `follow-mail.py` and `turn-watch.py` (the two watches), `review.sh`, `post-win.sh`, `when-clean.sh`, `merge.sh`, which takes turns by a lock, and `make_cards.py` with `cards.py`. The leads' run evidence is in `evidence/` there, copied from the build disk before it was removed. The scripts name the disk `0640-build-output`, the folder `/data/d/briefs/v0640` and hosts `v0640-`: change these three.

## What only Terry can say

The key that starts a turn, an install, a retire, and what costs money or a license. Everything else is yours (D213, D240, D241). He wants a few lines at a time, the answer first, and one paste in a block of its own.
