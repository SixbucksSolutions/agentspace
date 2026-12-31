# The architect's handoff: v1.24 (#0643), a project helps itself

RFC 2119 keywords; the capitals are load-bearing. Written on the evening of 2026-12-30, for an architect who remembers nothing. It stands alone. Times are Eastern.

## Where it stands

- **v1.23 (#0615) is built, shown live and installed since 8:55pm on 2026-12-30,** its nine stories and its epic in Ready For Review. Terry reviews them "over coffee" on 2026-12-31. Only he moves them to Completed.
- **v1.24 is not laid out, and nothing of it is written.** You lay it out by yourself once #0615 is in Completed (D241), and start nothing that builds before Terry turns the key (D220).
- **No machine of ours runs.** Terry's word for that night was "release all hosts/leases when safe": agentspace's own lease was released last, so its host was stopped, and its fast scratch disk is empty. What a record rests on is on `/data/d`.
- **You need a lease to work at all.** The keeper makes it, and its line names the host now: `agentspace lease create --project agentspace --host architect --platform linux/arm64 --resident --size m --memory 16 --wait`.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`, branch `main`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **Read all of #0643 first,** its one folded card (#0719) and its comment on sign-ins among it.
3. **Read [decisions-index.md](decisions-index.md) whole,** then the decisions that it names. For this release: D155, D197, D204, D210, D225, D229, D241 to D243, D252, D259 and D260.
4. **What "laid out" means is D214,** and the order of the work is: the design as D261 and the layout as D262 in [decisions.md](decisions.md), each with its entry in the index; `docs/plans/v1.24.json`; a card for each story, a child of #0643, made in Ready For Work; the plan at the top of #0643; AGENTS.md's bullet; `uv run check.py`; the push. [plans/v1.23.json](plans/v1.23.json), D259, D260 and #0723 are the models. Then tell Terry in a few lines, with one paste for the key.
5. **Dev leads run at Opus/high again** (AGENTS.md, "Models by role"). Terry had all of v1.21's, v1.22's and v1.23's run on Astra/high in Codex, fast. Whether v1.24's do is his to say: ask him with the key.

## The scope ahead: v1.24

The card has it. In short: an agent on a project's host makes, sizes, renews and releases its own project's hosts by itself, within limits that Terry sets, and copies its own data by one command. Today each such wish goes through one keeper session on the laptop.

- **What v1.23 gives it:** a host is known by its project and its name everywhere, and `most_hosts` in the project list is the first limit there is. `create`'s answer says whether a name is new.
- **The first thing to settle is what answers,** and how a host proves which project it is. `agentspace-ask` sends requests to a queue today, with the project read off the host's own stack, and a person's session reads them.
- **A sign-in for each new host** is asked for by Terry and was left out of v1.23 by its scope (D259 H14). The questions are on #0615's comment of 2026-12-28.
- **#0719** is small and stands alone: a lease can be `ready` on a machine of half its size when somebody changed it in the AWS console.

## What v1.23 left behind

- **The saved connections in the desktop app** still use `host-001...`. They go on working. Terry moves each when he likes, and the numbered names go for a project on his word alone (D259 H6). As the keeper read them at 8:58pm on 2026-12-30:

  | The saved connection | The name to move it to |
  |---|---|
  | `host-001` of agentspace, citiesspire, itinerarywatch, swimcoach, opsfloor and xpired | `<project>-architect.<project>.project.agentspace` |
  | `host-003` of xpired, its Windows host | `xpired-gpu-desktop.xpired.project.agentspace` |
  | `agentspace-project.mobileflow` and `agentspace-project.mileagedollartracker` | `mobileflow-architect.mobileflow.project.agentspace`, `mileagedollartracker-architect.mileagedollartracker.project.agentspace` |
  | `agentspace-host.personal-assistant`, the operator's own alias | `personal-assistant-architect.personal-assistant.project.agentspace` |

  Two saved environments of swimcoach and ItineraryWatch name a connection that is no longer there, and MAY go.
- **From the first lease with a host in it, no build before v1.23 MAY be installed** (D259 H15).
- **`agentspace-tests` is the project of our Windows test hosts,** with no GitHub token and `most_hosts` 100. MUST NOT be given one (D260 R1).
- **A project's name on Tailscale is not unique by its form** (D260 R8): `create` refuses the second.

## What v1.23 taught, for the next layout

- **The two turns were merged in 83 minutes,** against 5.5 hours by the layout. What set the pace were the Windows checks, 13 minutes each on 6 hosts, and real hosts, never the code.
- **One identity first, then six stories at once, held:** two conflicts in all, one of them in a test. The pins of D260 P1 to P4, and a file with each exact text, did that.
- **Check a stack of all the stories before they are merged** when one of them touches the others. A head whose tree is the same needs no second check.
- **A reviewer that runs its own probes finds what a reader does not.** Every story's did. Its brief said where a mistake would hurt most.
- **Give each lead its answers in one message,** and wait for nothing in the foreground: two leads waited 6 minutes for the architect once.
- **The scripts of the turn** are in `/data/d/briefs/v1.23/`, with `win.sh` and `merge-by-tree.sh` new. They name the folder `/data/d/briefs/v0615`, hosts `v0615-` and the disk `/data/fast-scratch`. The leads' evidence is in `/data/d/briefs/v0615/evidence/`, and `pins.md` is the model for a file of exact texts.

## What only Terry can say

The key that starts a turn, an install, a retire, and what costs money or a license. Everything else is yours (D213, D240, D241). He wants a few lines at a time, the answer first, and one paste in a block of its own.
