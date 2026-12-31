# The architect's handoff: v1.24 (#0643), a project helps itself

RFC 2119 keywords; the capitals are load-bearing. Written anew on 2026-12-31, for an architect who remembers nothing. It stands alone. Times are Eastern.

**v1.24 was laid out on 2026-12-31, after this was written:** its design is D261 and its layout D262 in [decisions.md](decisions.md). They settle what is open below, and where they differ from this page they are right.

## Where it stands on the morning of 2026-12-31

- **v1.23 (#0615) is installed and in Completed,** its nine stories with it. No dev lead runs, no host of ours but this one, and `milestones.json` holds none.
- **v1.24 is not laid out, and nothing of it is written or built.** #0615 is in Completed, so laying it out is your first work, and needs no further word (D241).
- **Your host is small between two turns,** 4 CPUs and 16 GiB, on a resident lease made at 1:57am that ends at 1:57am on 2027-01-01. An hour with no sign of life ends it sooner. It has no `/data/fast-scratch`. Build nothing there but what `uv run check.py` does, 3 to 5 minutes, and ask for the turn's own size in the key.
- **Dev leads run at Opus/high again from this day on** (AGENTS.md, "Models by role"). Terry had all of v1.21 to v1.23 run on Astra/high in Codex, fast. Whether v1.24's do is his to say: ask him with the key.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`, branch `main`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **Read all of #0643 first:** `localswim card get c74ddc68-9c3a-4434-8435-563c596d3229 643`, its folded card #0719 and its three comments among it (`localswim comment list` with the same two arguments). Its goal is Terry's: "an agent on a project's host gets what its project may have by itself, with nobody in between".
3. **Read [decisions-index.md](decisions-index.md) whole,** then the decisions that it names. For this release: D114, D153, D155, D197, D204, D215, D229, D240 to D243, D252, D259 and D260.
4. **Lay it out by D214.** The order of the work: the design as D261 and the layout as D262 in [decisions.md](decisions.md), each with its entry in the index and a mark on every decision that they change; `docs/plans/v1.24.json`; a card for each story, a child of #0643, made in Ready For Work, with `blocks` where one waits; the plan at the top of #0643; AGENTS.md's bullet; `uv run check.py`; the push. The models are [plans/v1.23.json](plans/v1.23.json), D259, D260 and #0723.
5. **Then tell Terry in a few lines,** with one paste for the key in a block of its own. Start nothing that builds, and no machine, before he has sent it (D220).

## The scope ahead: v1.24

Four parts. The first three hardly touch each other, so think of them as three designs, and the fourth comes last, since it says what they made:

| Part | In short | What it stands on |
|---|---|---|
| **A, its own hosts** | From a host, an agent makes, sizes, renews and releases its own project's hosts, adds a disk and sees what its project has. The answer comes in seconds | A way to the laptop, a proof of which project asks, limits by project |
| **B, copies of its own data** | One command makes a copy, one more uses it. The project runs it, each time | D243's line: agentspace MUST NOT make one by itself, nor remind anybody |
| **C, #0719** | A lease is `ready` on a machine of half its size when somebody changed it in the AWS console | One read of the machine's real type, on two paths |
| **D, the rules of engagement** | The guide cut to a summary, the rest in each command's `--help`, and named in Terry's global file, so that every agent finds it | One global file that every sync carries to both agents |

**A fifth wish is on the card's comment of 2026-12-30, and whether it belongs here is yours to say:** Terry wants a new host's sign-ins with no hand of his, once for each host. What the makers' pages say is below.

## What the code and the logs say (read on 2026-12-31 at 8a2f60fc)

**How a project asks today, which shapes part A:**
- **No real project has ever used `agentspace-ask`.** `requests.log` holds 6 requests from 2026-12-25 to 2026-12-30, every one a test of ours (the keeper, this morning). A project's own keeper session on the laptop runs `agentspace lease create` itself, and a host's agent asks that session by a message. What reaches agentspace's keeper are grows and retires, often through Terry.
- **So the wait to take away is the project's keeper session and the laptop's CLI,** and not only our keeper. Nobody has measured it: the card's "20 times in four hours" is our own architect's.
- **An agent on a host is there only while a lease is.** The first lease of a project that has none comes from the laptop, whatever this release builds.
- **D155 forbids what this release allows,** and the guide has the same rule in several places. The contract at the guide's top comes first (AGENTS.md).

**Two ways to the laptop that exist, each a candidate:**
- **The board connection.** The keeper program holds one ssh connection to each host with a `ready` lease, on Linux and Windows. Every lease's alias file has two lines, `RemoteForward 127.0.0.1:8811` and `:53147` (`crates/agentspace-alias/src/lib.rs`, 216), so a host's own `127.0.0.1` reaches the laptop's board at once, with no AWS call. A third port could reach a program of ours. **All hosts are forwarded to the same port of the laptop today, so it cannot tell which host asks.** Another port for each host on the laptop's side would say it. A change of those lines changes every lease's file, and the holder's command that the keeper recognizes.
- **The request queue** ([operator.md, "Requests to the keeper"](operator.md#requests-to-the-keeper)): SNS to SQS, FIFO by project, read by `scripts/watch-requests.ps1` for a person's session. **The project's name in a request is the sender's own word, and not proof** (D197 K7). There is no way back but ssh to a Codex thread.
- **Neither works while the laptop sleeps.** That is #0338's, which takes over what this release begins. The card's own hope, "gets nothing while the laptop sleeps", is so not met by either.

**How a host could prove its project:**
- **All hosts of a region share one instance role since v1.19** (`infra/agentspace-shared.yaml`), so a right given to the role is given to every project's hosts. **An S3 or queue right MUST NOT go there unless something else parts the projects.**
- **A message put straight into SQS names its machine.** AWS's page on `ReceiveMessage` says of `SenderId`: "For an IAM role, returns the IAM role ID, for example `ABCDE1F2GH3I4JK5LMNOP:i-a123b456`", and IAM's page gives a machine's `aws:userid` as `role-id:ec2-instance-id`. The registry knows each instance. Through SNS that is lost. **Read in the docs, and not tried.**
- Whether `ec2:SourceInstanceArn` works in a queue's or a bucket's policy was not found on the pages read.

**What part A can build on:**
- **The lease CLI is a library already:** `agentspace_cli::run::execute_in(args, world)` takes its clock, folders, drivers, console and program from outside. A program on the laptop could run a request with `--project` fixed by who asks.
- **The keeper program has a thread for waiting leases** (`crates/agentspace-keeper/src/waiting.rs`) and is up while Terry is signed in. Its program can be another one's home.
- **`most_hosts` in `projects.json` is the first limit there is** (D259 H11), beside the approved platforms. Sizes, lengths, GPUs and disks have none. Terry sets them, and what is past one goes to him as one question.
- **`create`'s first line says whether a host is new,** and a mistyped name is a new host. An agent that helps itself will mistype.

**Part B:**
- **Nothing of ours makes a snapshot or uses S3,** and `agentspace-stacks` has no right to. Disks are made by the plain sign-in (`crates/agentspace-sync/src/disks.rs`, 988).
- **AWS's page on EBS snapshots** says that a snapshot is incremental and "contains all of the information that is needed to restore your data (from the moment when the snapshot was taken)". What one of a disk in use holds was not on that page: read it before you promise anything.
- **Terry's word on what is to be kept** (2026-12-31): "if you have built artifacts you want to keep, those will need to go in a project-specific S3 bucket or EBS volume that gets marked to keep". So a bucket for each project is a candidate he has named himself. Neither the bucket nor the mark exists yet; the mark is #0614's.
- **#0614, the release after this one, deletes disks at a lease's end.** That is why this part comes before it (D243 S3).

**Part C, #0719:**
- **A full run records the type that the stack's own parameter says** (`refresh_instance`, `crates/agentspace-sync/src/deploy.rs`, 1123), and never looks at the machine.
- **The quick start makes no deploy and does not look either** (`start_quickly`, `crates/agentspace-sync/src/provision.rs`, 2335). It is the path that hides the fault longest.

**Part D, on Terry's word** (2026-12-31: "we will need to overhaul "using agentspace" docs and push to global AGENTS so every agent from here on knows where to find the rules of engagement"):
- **No agent is told that the guide exists.** Neither his global `CLAUDE.md` nor a host's `~/.codex/AGENTS.md` names `docs/using-agentspace.md`.
- **One place reaches both agents:** his global `CLAUDE.md` on the laptop. A sync puts it on each host for Claude Code, and whole into Codex's file. The keeper edits it, and each running host needs a sync after it.
- **The guide goes on a diet, on his word** (the same morning): "23,600 words for "here's a summary of how to use agentspace, for more infoo, run the commands with `--help` seems sufficient to me at first blush". So it becomes a summary that an agent reads whole: the contract (759 words today, and first, D243 S6), the few rules that lose work or data when they are broken, and one worked example. The rest is each command's `--help`.
- **The help texts have to carry it first.** `lease create --help` has 1,084 words, and `agentspace-ask --help` and `agentspace-touch --help` have 4 and 5. The guide's largest parts are "What a lease can ask for" (5,029 words), "Windows and GPU hosts" (4,316) and "Claude Code and Codex" (2,140), and much of the last two fits no command: a page of its own, or out. List what goes where, so that no rule is lost without being meant.
- **AGENTS.md, decisions and other docs link into the guide's headings,** and `uv run check.py` checks those links.
- **It is done when a new session of each agent, in a project that has never used agentspace, finds the rules by itself and takes a lease rightly.** Try it.

**The sign-ins, from the makers' own pages:**
- **`claude setup-token` gives a token for one year,** used by the variable `CLAUDE_CODE_OAUTH_TOKEN`, for a Pro plan or above. "It can't establish Remote Control sessions or fetch claude.ai connectors." Not said: how it is revoked, whether several can stand at once, and what the desktop app's sessions make of it ([Claude Code, Authentication](https://code.claude.com/docs/en/authentication)).
- **`codex login --with-access-token` reads a token that, by a summary of OpenAI's page, an administrator of an Enterprise workspace allows.** That was not read word for word. Read [OpenAI's page](https://learn.chatgpt.com/docs/auth) and the one on personal access tokens that it names. If it holds, Terry's own plan has no such token, and Codex keeps his hand once for each host.
- **One token that opens his account on every host is a larger thing to lose than a GitHub token for one repository,** so he decides with those answers.

## What the design has to settle

1. **What answers, and by which way,** with the time to an answer measured and not guessed. A try of each candidate by a throwaway host belongs into the first turn, or before it.
2. **How a host proves its project, and what a stolen key could do then.** "No host can touch another project's" MUST be shown by a try.
3. **The limits:** which there are, their defaults, how Terry changes one, and how the one question reaches him (by a line in the keeper's session or a card in Needs Terry, D252 A19).
4. **What an agent on a host may not do,** above all to its own host: a resize or a release there ends the session that asked.
5. **What becomes of the project's keeper session,** and of D155.
6. **Which of the copies are worth it,** where they live, who can read them, what they cost and that the project sees it, and what becomes of them when the project ends.
7. **Whether the sign-ins are in,** or go to a later release.

**Its scope is large. When it does not fit two turns, cut it, and say to Terry in one line what went where:** what is in a release is yours (D241).

## What v1.23 left behind

- **From the first lease with a host in it, no build before v1.23 MAY be installed** (D259 H15).
- **`agentspace-tests` is the project of our Windows test hosts,** with no GitHub token and `most_hosts` 100. It MUST NOT be given a token (D260 R1).
- **A project's name on Tailscale is not unique by its form** (D260 R8): `create` refuses the second. Devices of last night's GPU test hosts, and `opsfloor-windows-amd64`, may still be listed in Tailscale's console. Nobody has looked.
- **The saved connections in the desktop app** still use `host-001...`. They go on working. Terry moves each when he likes, and the numbered names go for a project on his word alone (D259 H6). As the keeper read them at 8:58pm on 2026-12-30:

  | The saved connection | The name to move it to |
  |---|---|
  | `host-001` of agentspace, citiesspire, itinerarywatch, swimcoach, opsfloor and xpired | `<project>-architect.<project>.project.agentspace` |
  | `host-003` of xpired, its Windows host | `xpired-gpu-desktop.xpired.project.agentspace` |
  | `agentspace-project.mobileflow` and `agentspace-project.mileagedollartracker` | `mobileflow-architect.mobileflow.project.agentspace`, `mileagedollartracker-architect.mileagedollartracker.project.agentspace` |
  | `agentspace-host.personal-assistant`, the operator's own alias | `personal-assistant-architect.personal-assistant.project.agentspace` |

  Two saved environments of swimcoach and ItineraryWatch name a connection that is no longer there, and MAY go.

## What v1.23 taught, for this layout

- **The two turns were merged in 83 minutes,** against 5.5 hours by the layout. What set the pace were the Windows checks, 13 minutes each on 6 hosts, and real hosts, never the code.
- **One shared thing first, then six stories at once, held:** two conflicts in all, one of them in a test. The pins of D260 P1 to P4 and one file with every exact text did that. For this release the shared thing is the form of a request and its answer.
- **Ask for Microsoft's license of the Build Tools in the key,** when Windows test hosts are in it. The last paste forgot it, and the first 16 hosts were not made until Terry had said so.
- **Check a stack of all the stories before they are merged** when one of them touches the others ([architect.md, "What v1.23 added to a review"](architect.md#what-v123-added-to-a-review-2026-12-30)).
- **A reviewer that runs its own probes finds what a reader does not.** Its brief MUST say where a mistake would hurt most. Here that is one project reaching another's hosts, disks or copies.
- **A stand-in repeats its writer's guess.** The live check's script misread two answers that its own made-up ones had wrong too. Have such a test read what the built programs write.
- **The leads' and the architect's scripts** are in `/data/d/briefs/v1.23/`: `common.md` and `codex.md` (the briefs), `make_prompts.py`, `run-lead.sh`, the mail and its two watches, `review.sh`, `win.sh`, `when-clean.sh`, `merge.sh`, `merge-by-tree.sh`, `make_cards.py` with `cards.py`, and `pins.md`, the model for a file of exact texts. They name the folder `/data/d/briefs/v0615`, hosts `v0615-` and `/data/fast-scratch`: change the first two. The evidence of last night is in `/data/d/briefs/v0615/evidence/`.

- **A stop of the host empties `/data/fast-scratch`, and leaves dead links behind.** `move-target.sh main` makes the heavy folders in `target` links to that disk. After a stop `uv run check.py` then fails with "failed to create directory ... File exists". This checkout's were removed on the morning of 2026-12-31. After the next such stop, delete the links in `target` that lead nowhere, or run `move-target.sh main` again on a host that has the disk.

## What only Terry can say

The key that starts a turn, an install, a retire, and what costs money or a license. For this release also the limits by project, and any token of his on a host. Everything else is yours (D213, D240, D241). He wants a few lines at a time, the answer first, and one paste in a block of its own.
