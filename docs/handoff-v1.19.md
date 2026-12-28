# The architect's handoff for v1.19: run it

RFC 2119 keywords; the capitals are load-bearing. Written 2026-12-28 at 4:41pm, for an architect who remembers nothing of the day. It stands alone. Times are Eastern. The layout is done and approved, and this host is ready.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **v1.19 (#0639) is laid out and approved, and nothing of it is built.** Terry approved the whole plan in the keeper's session by 4:39pm ("architect executiom plan for 1.19 is approved", "including lease resoze"). Its ten points are in
   `/data/d/briefs/v1.19/paste.txt`: point 1 is done, and points 2 to 9 are given ahead, so the keeper does each on your word alone. **Do not ask him for any of them again.**
3. **Read, in this order:** D244 and D245 at the end of [decisions.md](decisions.md), whole; `/data/d/briefs/v1.19/notes.md`, your log, which you go on with; and `/data/d/briefs/v1.19-t01-common.md`, which every dev lead reads. Read a card
   (#0646 to #0653) when its pull request comes, not before.
4. **This host is ready since 4:38pm:** a `2xl`, 32 vCPUs and 123 GiB, with `/data/0639-build-output` empty and mounted, and `main` clean. **Its lease is a plain one that ends about 4:33pm on 2026-12-29:** the keeper MUST renew it before then
   if the run is still going.

## Start the run

On Terry's own turn, since the app starts a session only then. His prompt to you is that turn, and his go:
1. **Start six dev leads** with `start_session`, as `/data/d/briefs/v1.19/sessions.md` says, with the prompts of `prompts.json` beside it. The app starts five. The sixth, dev lead 3, goes up as a card: ask him for that one click at once.
   **Nothing MAY wait on him after it.**
2. **Once they run,** add the milestones to `scripts/milestones.json`, commit and push, and tell the keeper: `v1.19`, `cap_hours` 7.5, tickets 646 to 653, and `v1.19-T01`, `cap_hours` 4, tickets 646 to 651, each with `start` in UTC, as in
   `git show fe080c3a:scripts/milestones.json`.
3. **Move #0639 and #0646 to #0651 to In Progress:** `localswim card move c74ddc68-9c3a-4434-8435-563c596d3229 <ticket> 29e4255d-16c5-4d43-886a-a698a2b010c5`. Ready For Review is `9fbed82c-b62b-4650-a229-847de2b2de08`.
4. **Arm two watches,** each under a Monitor of 30 minutes, and re-arm them: `python3 -I /data/d/briefs/board-watch.py` and `python3 -I /data/d/briefs/v1.19/turn-watch.py 1`. They are the watchdog too.
5. **Ask the keeper,** in one message: its relay with the spool `/data/d/briefs/v1.19/spool` (docs/windows-tests.md); the first new hosts, one new Windows host for #0649's table and what #0646 needs for its first real stack; and the Windows
   test hosts, `v0639-win-11` to `-34`, once the first dev lead says that it is 30 minutes from its first use.

## What decides early

- **#0646's first half hour:** whether AWS makes a stack with a shared role in under 30 seconds. It is the largest single gain, and it has not been tried.
- **#0649's first table:** what the Windows minutes are made of. Nobody knows, and D244's 4 minutes is a guess until then.
- **#0651's part one,** 45 minutes in: until it is there every new host is made by the keeper's hands, one request at a time.
- **At each merge, look for what holds the turn up,** by measuring: load, disk, the relay's queue, the keeper's (D221 Z7).

## The turn

- **Your own checks:** `review.sh` (Linux checks of a head), `wincheck.sh` (its Windows check) and `merge.sh` (checks the merged tree, merges, moves the card), in `/data/d/briefs/v1.19/`. Each says its use at the top.
- **T02 starts by itself** once every pull request of T01 is merged: `v1.19-T02` goes into milestones.json, and dev leads 2 and 5 get #0652 and #0653 by a message in the sessions they have.
- **Rehearse the final check** while T02's stories are still open.
- **The epic's done-when is D245 L4.** Then the install, on the word that the paste gives.

## Who you talk to

- **Terry** wants few lines, the answer first, one question a message, and what he pastes in a code block of its own. Say what was not tested. A question of his is a question and no order.
- **"Agentspace Inception keeper (laptop)"** does all that needs the laptop or AWS, and turns Remote Control on for each laptop session it starts, so that you can reach it. `SendMessage` reaches it by the name that `ListAgents` prints, or at `bridge:session_012pYSNqus7q5r24gWP5689M`.
- **Another project's laptop session cannot be reached from here:** send through the keeper.
- **The Claude plan:** the week was 97% used on 2026-12-28 at 4:38pm, and starts anew at 10:00am on 2026-12-29. The month's credits were at 64%. Tell him when they pass 85%.

## Left from v1.18

- **MileageDollarTracker's lease line** still gives `iops=` and `mbps=`, which the installed program refuses. It changes it on Terry's word to it, and he has the paste.
- All else is done: the last pull request (#393) merged as 3af0c7b7 at 3:41pm, every test host retired by 3:42pm, dev lead 1 archived, its folder and every branch gone, the build disk removed, and the lease made anew.
