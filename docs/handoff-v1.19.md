# The architect's handoff for v1.19: run it

RFC 2119 keywords; the capitals are load-bearing. Written 2026-12-28 in the afternoon, after the layout, for an architect who remembers nothing of the days before. It stands alone. Times are Eastern. It replaces the handoff of
3:15pm that day, which was for planning.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **v1.19 (#0639) is laid out and nothing of it is built.** The design is D244 and the layout D245 in [decisions.md](decisions.md): read both whole, then the eight cards, #0646 to #0653.
3. **Everything for the start lies in `/data/d/briefs/`, outside the repository:** `v1.19-t01-common.md`, which every dev lead reads; `v1.19/prompts.json`, their six prompts; `v1.19/paste.txt`, Terry's paste to the keeper; `v1.19/notes.md`, the
   log, which you go on with; and `v1.19/keeper-reads.txt`, the times D244 was worked out from.
4. **Terry's key has two parts,** since the first ends your program: his paste to the keeper, by which this host becomes a `2xl`, and then his word to you in this session.

## When he gives his word

In this order, on that same turn of his, since the app starts a session only then:
1. Check `mountpoint /data/0639-build-output`, 32 processors, and that `main` is clean and pulled.
2. Start the six dev leads with `start_session` ("user_asked", "fresh", `use_worktree: false`, Opus/high, permission mode auto), from `prompts.json`, titled `Agentspace Inception v1.19 T01 dev lead <n> (EC2)`. The app starts five;
   the sixth, dev lead 3, goes up as a card, and you ask him for that one click at once. **Nothing MAY wait on him after it.**
3. Once they run: `scripts/milestones.json` gets `v1.19` (7.5 hours) and `v1.19-T01` (4 hours), in the form of git's history of that file; tell the keeper; move #0646 to #0651 and #0639 to In Progress.
4. Arm `python3 -I /data/d/briefs/board-watch.py` and `python3 -I /data/d/briefs/v1.19/turn-watch.py 1`, each under a Monitor, and re-arm them at 30 minutes.
5. Ask the keeper for the 24 Windows test hosts about 30 minutes before the first lead needs them, and for its relay (`docs/windows-tests.md`).

## What decides early

- **#0646's first half hour:** whether AWS makes a stack with a shared role in under 30 seconds. It is the largest single gain, and it has not been tried.
- **#0649's first table:** what the Windows minutes are made of. Nobody knows, and D244's 4 minutes is a guess until then.
- **#0651's part one,** 45 minutes in: until it is there every new host is made by the keeper's hands.

## The turn

- **Your own checks:** `review.sh` (Linux checks of a head), `wincheck.sh` (its Windows check) and `merge.sh` (checks the merged tree, merges, moves the card), in `/data/d/briefs/v1.19/`. Each says its use at the top.
- **T02 starts by itself** once every pull request of T01 is merged: `v1.19-T02` goes into milestones.json, and dev leads 2 and 5 get #0652 and #0653 by a message in the sessions they have.
- **Rehearse the final check** while T02's stories are still open.
- **The epic's done-when is D245 L4.** Then the install, on the word that the paste gives.

## Who you talk to

- **Terry** wants few lines, the answer first, one question a message, and what he pastes in a code block of its own. Say what was not tested. A question of his is a question and no order.
- **"Agentspace Inception keeper (laptop)"** does all that needs the laptop or AWS. `SendMessage` reaches it by the name that `ListAgents` prints, or at `bridge:session_012pYSNqus7q5r24gWP5689M`.
- **Another project's laptop session cannot be reached from here:** send through the keeper.
- **The Claude plan:** the week was 97% used on 2026-12-28 at 3:50pm, and starts anew at 10:00am on 2026-12-29. The month's credits were at 64%. Tell him when they pass 85%.

## Left from v1.18

- **MileageDollarTracker's lease line** still gives `iops=` and `mbps=`, which the installed program refuses. It changes it on Terry's word to it, and he has the paste.
- All else is done: the last pull request (#393) merged as 3af0c7b7 at 3:41pm, every test host retired by 3:42pm, dev lead 1 archived, its folder and every branch gone, the build disk removed, and this host an `m` with 16 GiB from
  3:49pm.
