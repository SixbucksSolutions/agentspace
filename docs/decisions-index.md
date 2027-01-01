# The decisions, by what you are about to change

RFC 2119 keywords; the capitals are load-bearing.

**Read this page whole before you change something in agentspace, then read each decision that it names for your change** in
[decisions.md](decisions.md), which has them all in the order they were made. An entry tells what a decision is about and whether it
holds. It is not the decision: the exact words, the numbers and the reasons are there alone. The page ends for a reader at
"Addresses", which only the links use.

- **Look in every part that your change touches.** A new size, for one, is in the part on sizes, and in those on answers,
  platforms, zones, tests and the guide's contract too. A decision that settles things in several parts has an entry in each,
  with the names of the rulings meant, such as `G4 to G4f`. A story's number in that place, such as `E2.01`, stands for what
  that story found, which the decision's text gives under that number.
- **A ruling that no entry names** was, as far as this page's readers saw, about its release's own work, which is over.
- **What a decision's state means:**

  | State | What it means |
  |---|---|
  | **Holds** | It binds as written |
  | **Changed by** | It binds, but for what the decisions named there changed. Read those too |
  | **Replaced by** | It binds nothing any more. Read what is named there in its place |
  | **Done** | It was about one release, one move or one act that is over, and binds nothing |

- **A new decision MUST get its entry here in the same commit,** and each older one that it changes or replaces MUST be marked. An
  entry is one line, and SHOULD stay under 260 characters, so that this page can still be read whole. `cargo xtask decisions`, which
  `uv run check.py` runs, checks the numbers, the form and the addresses, which stand at the end of the page. It cannot see whether an entry
  is right, and it does not compare a state here with the one that the decision's own header gives: many headers are older than what
  changed them, and this page counts.

## What a project asks for, and what it is answered

- [D1] **Changed by [D187], [D206], [D259], [D261].** No request or answer names a backend, type, region or host, but for sign-in and no-capacity messages. **Before you** add a field, flag or message a caller sees.
- [D2] **Changed by [D75].** The unit is a lease: compute for a bounded time, answered with a way to SSH in and an expiry. **Before you** change what a lease hands a caller.
- [D5] **Changed by [D65], [D93].** An unmet request is `unsatisfiable` with a reason, never given another platform, profile or size. **Before you** add a fallback or a default.
- [D6] E1.03 **Changed by [D75], [D217].** Reasons are decided before anything is issued, listed platform, profile, size. **Before you** add an `unsatisfiable` reason.
- [D8] **Changed by [D261].** The lease CLI runs on the Windows laptop, prints JSON and has no server; `get` and `list` derive `expired`, never stored. **Before you** change a command's answer.
- [D20] **Holds.** Emit one canonical form and accept reasonable spellings, never guessing meaning; lease IDs are lowercase UUIDv4. **Before you** change what a command takes or prints.
- [D24] **Changed by [D85], [D138], [D153].** TTL defaults to 8 h, 1 min to 24 h, refused not clamped; [D153] also releases an unused lease. **Before you** change `--ttl`, `renew` or expiry.
- [D48] **Changed by [D153], [D183], [D187], [D188], [D206], [D252].** A lease waiting on its host is `pending`, also after a failed run, but `no_capacity` when no zone or GPU fits; its TTL starts at `ready`. **Before you** change `pending` or `ready`.
- [D54] **Changed by [D91], [D191].** An unlisted project with no host gets no host; by [D191] `create` fails `unknown_project`, exit 3. **Before you** change what an unknown project is answered.
- [D66] **Changed by [D206].** A held host too small for a lease answers `no_capacity`, naming project and size, never the backend. **Before you** change that answer or its message.
- [D74] **Changed by [D84], [D85].** The plan file: turns, stories, subagents with model, effort and `after`; a bad plan is `invalid_value`. **Before you** change the plan document or why it is refused.
- [D75] **Changed by [D81], [D193], [D217].** `create --plan`: never with `--size`; prints `sized_for`; a plan no size holds is `plan_too_large`. **Before you** change what a plan lease prints or refuses.
- [D76] **Changed by [D81], [D87], [D206].** Output schemas stay strict, `schemas/v0/` is kept, and the sizing figures are outside the contract. **Before you** add an output member, a reason or an error field.
- [D81] **Holds.** A `plan_too_large` lease has size `xl` and that one reason; a plan's `model` is 1 to 64 printable characters. **Before you** change the plan's refusals or name patterns.
- [D83] **Holds.** An epic's plan is exactly one fenced `agentspace-plan` block in its description; anything else is refused. **Before you** change how `--epic` finds or refuses a plan.
- [D84] **Holds.** `--turn <name>` sizes a lease for that turn alone, else the busiest; with no plan it is a `usage` error. **Before you** change `--turn`.
- [D85] **Holds.** A turn's `budget_minutes`, 1 to 960; a plan lease's TTL is that and half again, else 8 h; `--ttl` wins. **Before you** change a lease's TTL or the plan's members.
- [D86] **Holds.** `create --board <uuid> --epic <ticket>`: GET only, its refusals table, and the source kept in the lease record. **Before you** change the board read or its errors.
- [D87] **Changed by [D138], [D188], [D191], [D249].** A command line without new flags prints and fails as before; old schemas are kept, `v1` under `schemas/v1/`. **Before you** add a flag or a value of the error's `field`.
- [D89] **Holds.** The board base is `http://127.0.0.1:<port>` only, API `/api/2026-11-10`, `--board` a UUIDv4, TLS off. **Before you** change the board client's URL or what a 404 means.
- [D92] **Holds.** A plan names no platform: `--platform`, or the default, applies to a plan lease as to any. **Before you** put a platform into a plan or an epic's block.
- [D93] **Holds.** Supporting a new platform, profile or size is not a new contract version. **Before you** decide whether a change needs a new contract version.
- [D138] R1 **Changed by [D139], [D206].** `lease create --resident`: size `xs` by default, or `m`, TTL 24 h by default, not with `--plan`. **Before you** change what `--resident` takes.
- [D138] R2, R3 **Holds.** Record and documents carry `"resident": true` or no member; contract v3, `schemas/v2/` kept. **Before you** change `resident` in the lease document.
- [D153] F2 **Changed by [D156], [D188], [D195], [D197], [D215], [D217], [D252].** `--wait` polls until no longer `pending`, 30 minutes at most. **Before you** change when `--wait` ends.
- [D153] F7 **Changed by [D156].** Contract v3 holds; `pending` on a first lease, `--wait`, release's stop and `lease touch` are additions. **Before you** change what `ready` or `pending` promises.
- [D156] T5, T12 **Changed by [D195], [D197], [D215], [D217].** `--wait` twice or with a value is `usage`, `field` `wait`; its clock never ends it before its bound, but a cause of the later ones can. **Before you** change `--wait`'s parsing or clock.
- [D156] T10 **Holds.** `touched_at` is in the lease state file alone, never in the lease document: an output field that nobody asked for would be a new contract version. **Before you** add a member to a lease's answer.
- [D158] U8 **Changed by [D171], [D206].** `lease touch` records proof on the laptop; the guide says what reaches the host and what does not. **Before you** change what `lease touch` or `renew` promises.
- [D171] G4 **Changed by [D206], [D252].** `lease touch` and `renew` of a ready lease make one ssh that stamps the host's proof file. **Before you** change touch or renew.
- [D172] K6 **Changed by [D206], [D252].** A touch's one ssh is time-bounded, and its failure is one warning that leaves the exit code. **Before you** change touch.
- [D187] F1 to F5 **Changed by [D188].** With AWS signed out a lease command fails fast and loud, leaves no lease and names `aws login --remote`. **Before you** change create or --wait.
- [D188] L2 to L4 **Holds.** `create`, `renew`, `touch` and `--wait` check the AWS sign-in; the error is `sign_in_expired`, exit 1, v3. **Before you** add a lease command or code.
- [D191] U1 to U4 **Holds.** `lease create` for an unlisted project with no host is `unknown_project`, exit 3, checked first; v3. **Before you** change how create takes a project.
- [D193] X3 **Holds.** A plan never picks `2xl`; `plan_too_large` keeps size `xl` and MUST NOT call it the largest size. **Before you** change that answer or message.
- [D195] R4 **Changed by [D197].** A command AWS refuses is said at once: a `pending` lease warns on stderr, and `--wait` ends with exit 0. **Before you** change a wait.
- [D197] W3 to W5 **Changed by [D215], [D217], [D252].** `get` and `create --wait` warn once on stderr why a lease is stuck; only an incurable cause ends a wait. **Before you** change a wait.
- [D206] G1, G2 **Holds.** `create --gpu l4|l40s`, never with `--plan`, `--board`, `--epic` or `--resident`; member `gpu` only when asked, v3. **Before you** change `--gpu`.
- [D210] Y9 **Changed by [D248], [D259].** `lease create --label <ticket|keyword>` is kept as `label`; the newest live ready one names the host, or with none the newest pending. **Before you** change `--label`.
- [D215] R1, R2 **Holds.** A stack AWS refused is cause `stack-refused` in the lease's line, and a `--wait` ends at once, `pending`, exit 0. **Before you** change a refusal's line.
- [D217] M2, M3, K1, R1 to R3 **Changed by [D219], [D227], [D230], [D261].** `--memory` and `--disk`; past the most memory is `unsupported_memory`; a disk lease starts `pending`. **Before you** change create.
- [D218] G3 **Changed by [D219], [D230].** Pins members `memory_gib` and `disks` and reasons `unsupported_memory` and `unsupported_disk`. **Before you** rename a member or reason.
- [D225] V1 **Changed by [D259].** A lease says its project, hostname and os/arch. **Before you** add a lease field for hosts.
- [D230] X3, X4, X10 **Changed by [D234].** `--disk` takes no `iops=` or `mbps=`; the output schema may still carry them for old leases; v3. **Before you** change a disk schema.
- [D234] P3, U3 **Holds.** A `--disk` with a speed, told by its key alone, is `invalid_value` on `disk`, in pinned words. **Before you** change `--disk` parsing.
- [D239] R4 **Holds.** A state file writer's error gives the system's error number, never its translated words. **Before you** change what a failed state write says.
- [D248] V6 **Changed by [D259].** `create --for <project>` and `--label 0660-win-11` say whom a throwaway host is for and what it is. **Before you** change `--for` or `--label`.
- [D249] W3, W5, W6, W9 **Changed by [D253].** From #0665: no size means the smallest; `create` says its reading on stderr and wants `-y`/`-f` if size or platform was left out. **Before you** change create.
- [D249] W7, W8 **Holds.** How a left-out size is read may change, after the guide's contract and keepers; a named one never does. **Before you** change a default.
- [D252] A1, A2, A5, A14 **Holds.** From v1.20 a pending lease lives an hour after a touch, is tried again for you and says so; a touch waits 4 min on Windows. **Before you** change a wait.
- [D253] T2, T3 **Holds.** From v1.20 `--wait` is no touch; new causes are `no-network`, `stack-stuck` and `start-failed` with AWS's code, and a line says agentspace tries again. **Before you** add a cause.
- [D257] F2, F3, F5 **Changed by [D264].** From v1.22 `--fast-scratch`, member `fast_scratch`, no figure, goes with every other flag; its size is not promised. **Before you** add a word for a kind of machine.
- [D264] O1 to O4 **Holds.** From v1.25's install the option is `--ephemeral-local-nvme`; the member `fast_scratch` and the folder stay. **Before you** write the option's name, in a line or a program.
- [D265] H6, H16, H25 to H27 **Holds.** From v1.25 `release --retain-data-dir <name>`; `create`, `renew` and `touch` say when disks end; `lease list` shows live ones, `--all` every one. **Before you** change these words.
- [D259] H2, H3, H11, H15 **Changed by [D261].** From v1.23 `create` MUST have `--host`, a name that says why, no yes stands in for it; eight hosts a project (`most_hosts`); v3. **Before you** change what names a host.
- [D261] G4, G5, G7, G18 **Holds.** From v1.24 a host asks for its own project alone; `lease resize`; past one of five limits is `over_limit`; v3. **Before you** add a command or a limit.

## Sizes, memory and plans

- [D27] **Changed by [D73], [D127], [D131], [D217].** A host is sized by agents at once from measured load, never by model or effort. **Before you** change how a plan is sized.
- [D65] **Changed by [D94], [D131], [D193], [D206], [D217], [D249].** Sizes are floors of vCPUs and memory, never a type; the default is `m` until [D249]'s smallest-size rule is installed. **Before you** add or change a size.
- [D69] **Changed by [D73], [D131], [D221].** No host is sized by hand for a turn: the size is asked through the lease. **Before you** resize a host for a run.
- [D71] **Changed by [D94], [D131], [D193], [D206], [D217].** The driver's `SIZES`, `instance_type_for`, `meets` and `resize_target`. **Before you** change the size map's code.
- [D74] **Changed by [D84].** A story's peak is counted from `after`; a turn is the sum of peaks plus 1 for its dev lead. **Before you** change how a plan's agents are counted.
- [D75] **Changed by [D84], [D131], [D206], [D217].** A plan gets the smallest size that holds its turn; the driver then judges it as a `--size` lease. **Before you** change how a plan picks a size.
- [D81] **Changed by [D131], [D217].** `agentspace-plan` alone holds the sizing figures, `size_for` and `most_agents` (32). **Before you** change a plan's sizing figures.
- [D127] **Changed by [D131], [D217], [D221].** CPU is sized from the p95, memory from the peak with headroom; no fixed size a project replaces the plan. **Before you** size a host or refit the footprint.
- [D127] **Changed by [D206].** A host is the latest generation of C, M or R, never T class; this text is under the heading of [D128]. **Before you** add an instance type to a size.
- [D131] F1 **Changed by [D206], [D217], [D221].** 0.25+0.25n vCPUs, 4+n GiB; `s` up to 2 agents, 3 or more at least `m`, `l` 28, `xl` 32. **Before you** change what size a plan gets.
- [D131] **Changed by [D139], [D193], [D206], [D217], [D249].** Each size keeps a floor; `xs` is 2 vCPUs, 4 GiB, Linux only, never picked by a plan. **Before you** change a size's floor, type or `xs`.
- [D139] E2 **Changed by [D217], [D221].** The architect's resident lease is `m`; a resident lease takes `xs` or `m`; a resizing turn goes to Terry. **Before you** lease a host for a work session.
- [D177] M12 **Holds.** F1 is refit only on new data: a measured turn under 1.10 headroom, or any swap used, is carded for a refit. **Before you** change the plan fit F1.
- [D193] X1 to X4, X7 **Changed by [D206], [D217].** `2xl` is 32 vCPUs, asked by name, never by a plan or a resident lease; X7 lists the texts that name the sizes. **Before you** change the sizes.
- [D197] M4 **Holds.** Codex's load MUST NOT enter the plan fit F1 before turns with Codex are measured. **Before you** refit F1.
- [D206] G4 to G4f, E1 **Changed by [D217], [D249].** Windows: `xl`, `2xl`, `4xl`, 64 GiB floor, classes `c`, `m`, `r`, C: of 100 GiB. **Before you** change a size.
- [D217] M1 to M5 **Changed by [D249].** Linux has 2 GiB a vCPU; `--memory` moves to C, M or R, never more vCPUs; a 3-4 agent plan gets 16 GiB. **Before you** change memory or types.
- [D228] N3, N6, N7, N9 **Changed by [D257].** A lease MAY ask for a type with local NVMe without asking Terry; #0640 timed a real build first. **Before you** add NVMe types.
- [D249] W1, W2, W4 **Holds.** From #0665: smallest Windows host is `l`, 8 vCPUs and 32 GiB (64 only if use had measured over 80%), `xl` with a GPU. **Before you** change a minimum.
- [D253] T17 **Holds.** W4 was measured: 73% of 32 GiB at the most, and four builds ended whole on a real `l` at 47%. **Before you** change a Windows minimum.
- [D252] A3 **Holds.** No other machine type is taken by itself when AWS has none free; from v1.20 the line says another size or GPU may have room. **Before you** add a type fallback.
- [D253] T9 **Holds.** From v1.20 a resident lease on `windows/amd64` with no size stays `xl`, the one exception to [D249] W3. **Before you** change a default size.
- [D257] F1, F3 **Holds.** The types with NVMe are one table of families, for each platform whose real build gained 10%; on `amd64` they are Intel, with half the cores. **Before you** add an NVMe type.

## Platforms, profiles and GPU types

- [D4] **Changed by [D93], [D97].** `platform` is `os/arch`; a named `profile` states libc family and minimum; no distro field; Windows in scope. **Before you** add a platform or profile.
- [D13] **Changed by [D249].** A request that names no platform gets `linux/arm64`. **Before you** change the default platform.
- [D93] **Holds.** A platform's default profile is `agent-linux` or `agent-windows`; a mismatch is `unsupported_profile`. **Before you** add a platform, profile or default.
- [D94] **Holds.** `linux/amd64` keeps `agent-linux`'s promise: Ubuntu 26.04, glibc 2.43, the same tools. **Before you** change what an `amd64` host offers.
- [D97] **Holds.** `agent-windows`: Server 2025, `ucrt`, Git, PowerShell 7, Node LTS, `uv`, Claude Code, `gh`; no Codex. **Before you** change what a Windows profile promises.
- [D98] **Holds.** `windows/arm64` is `unsatisfiable` with `unsupported_platform` while Amazon offers no image for it. **Before you** answer for `windows/arm64`.
- [D183] M1, M2, M5 **Holds.** Linux hosts are Ubuntu 26.04 `server-minimal`, one image setting a platform; another distribution is a profile. **Before you** change an image.
- [D206] G3, G4 **Changed by [D217], [D249].** GPU is `windows/amd64` alone: `l4` is g6, `l40s` is g6e, in their own table, never a plain family. **Before you** add a GPU or platform.
- [D246] T4 **Changed by [D272].** Windows Server 2028 (#0659) waits in Blocked until EC2 has an image, and gets its place in the order then. **Before you** add a Windows version.
- [D263] G5, G6 **Changed by [D265].** A GPU lease is told of its machine's own NVMe, and does not get it by itself; a project times its own builds. **Before you** change `--gpu` or fast scratch.

## Placing a lease, and making its host ready

- [D6] **Changed by [D25], [D38].** Drivers place leases, not hosts: place, return the SSH endpoint, tear down, behind one boundary. **Before you** change the driver boundary.
- [D25] **Changed by [D91], [D183], [D225], [D259].** Each project has its own kept host and projects never share one. **Before you** place a lease on a host.
- [D48] **Changed by [D66], [D77], [D153], [D162], [D187], [D188], [D252].** `pending` starts a detached provisioning run; a run never takes a `ready` host out of `ready`. **Before you** change runs.
- [D55] **Holds.** The run's program is `AGENTSPACE_PROVISION_CMD`, never `AGENTSPACE_OPERATOR_CMD`, and gets the state and ssh folders. **Before you** change how a run is started.
- [D61] **Changed by [D195], [D244].** A failed patch run never fails a sync or a connection; `up` does not wait on it. **Before you** change what waits for patching.
- [D66] **Changed by [D153], [D206], [D217].** Resize only while no ready lease holds the host; a larger held host meets a lease; `pending` holds none. **Before you** change placing.
- [D67] **Changed by [D91], [D94], [D206], [D261].** `hosts.json` `instance_type`, set from the stack; the EC2 driver alone maps sizes to types. **Before you** change where a size is recorded.
- [D68] **Changed by [D71], [D162], [D206], [D244].** A resize is the provisioning run, under `provision.lock`; lock order is lease state, then `hosts.lock`. **Before you** change resizing.
- [D77] **Changed by [D252].** A run is due when `provision.lock` is free and the last succeeded, or began 5 minutes ago or more. **Before you** change when a provisioning run starts or retries.
- [D91] **Changed by [D183], [D225], [D259].** One host a project and platform, never shared between projects; a resize counts that platform's leases alone. **Before you** change which host a lease lands on.
- [D138] O1 **Holds.** `up` tries `provision.lock` without waiting; held, or not triable, it starts no host. **Before you** start a stopped host or change the run lock.
- [D138] S1 **Changed by [D244].** The install's warnings reach `provision.log`, masked; `install.sh` also appends them to a file. **Before you** change how a host's install warnings are logged.
- [D153] F1 **Changed by [D156], [D187], [D206], [D217].** `ready` means the host takes SSH now; a project's first live lease on a platform is `pending` and starts a run. **Before you** answer a lease `ready` or start a run.
- [D156] T4 **Changed by [D160], [D162], [D244].** That start is the ordinary `provision -Host` run, never `up`; it starts the host, sets it up in full unless a quick start will do, and places. **Before you** change what a first lease starts.
- [D160] Q30 **Changed by [D162], [D171], [D206], [D217], [D244].** A quick start only while the host's fingerprint matches and its full run is under 7 days old. **Before you** add something a full run sends, or skip a step.
- [D162] Q1, Q3, Q4, Q6, R1, R3 **Changed by [D171], [D206], [D217], [D244], [D257], [D261].** A ready host with the same fingerprint, under 7 days, gets a quick start. **Before you** change what a run sends.
- [D171] G7, G8 **Changed by [D172].** A nested `up` skips the wait for the instance just found ready; an untracked path Go never builds keeps a run quick. **Before you** edit the run.
- [D172] K10, K13 **Holds.** Localswim changes are read by `git status --porcelain -z`; `AGENTSPACE_READY_INSTANCE` names the ready instance. **Before you** change either read.
- [D183] R6, R7 **Changed by [D225], [D252], [D259].** A region switch moves no host: a project keeps one host a platform where it was made until it is retired. **Before you** move a host.
- [D193] X6 **Changed by [D216].** A failed deploy reads the stack's events once and logs `deploy aws reason=<AWS's reason>`. **Before you** change what a failed deploy logs.
- [D197] W1, W2 **Changed by [D206], [D215], [D217], [D252], [D253].** A failed setup leaves a note naming the step from a fixed list, never AWS's words or an ID. **Before you** add a cause.
- [D197] W4 **Holds.** A setup run that cannot be started at all is one warning to the command that tried, and the wait goes on. **Before you** change how a run is started.
- [D206] G5, G6 **Changed by [D225], [D259].** One host a project: a GPU lease needs its model, a plain lease is never refused for want of a GPU. **Before you** change what meets a lease.
- [D206] N3 to N3g **Changed by [D208], [D244], [D245].** A GPU lease is ready only if driver, desktop and DCV pass; one restart, none under a live lease. **Before you** edit GPU setup.
- [D206] W7 to W7e **Changed by [D252], [D257].** No capacity is said with type and zone; a creation tries the next zone and deletes only its own empty stack. **Before you** edit retries.
- [D208] S12 **Changed by [D244].** A full run installs and joins Tailscale on a GPU host; its failures warn and never stop `ready`. **Before you** change that step.
- [D210] Y1 to Y5, Y8 **Changed by [D248], [D259].** EC2 `Name` is `agentspace - project: <p> - <os>/<arch> - <purpose>`, by `create-tags`, not the template, its form in one place. **Before you** change a name.
- [D259] H8 **Holds.** From v1.23 the EC2 `Name` ends in the hostname, and a lease's label behind it. **Before you** change a host's name there.
- [D215] R3 **Holds.** A first creation that AWS refused leaves no stack behind, by the rules for no capacity. **Before you** change what a failed creation deletes.
- [D216] P4 **Holds.** With no `_FAILED` event, the stack's `ROLLBACK_IN_PROGRESS` words count for a refusal; the note's word is `stack-refused`. **Before you** read events.
- [D217] K3, R1 to R4 **Changed by [D219], [D227], [D230].** A lease is ready only with its disks; none is shrunk or formatted anew; a failed disk keeps the fingerprint. **Before you** edit a run.
- [D225] V1 **Changed by [D259].** A project MAY hold several hosts of a platform, and that is all of #0615's scope. **Before you** key on one host.
- [D244] B3, B4, B10 **Changed by [D245].** A full run sends one archive and a script, no second sync; a new size is deploy plus quick start; steps timed. **Before you** edit a run.
- [D248] V5 **Holds.** With no live `ready` lease on a host, the newest live `pending` one names it in EC2; one that waits never names a host in use. **Before you** change which lease names a host.
- [D252] A1, A6, A8 **Holds.** From v1.20 the next try is 1 minute after no free host, else 5; a run starts a failed machine once; no disk change mid-deploy. **Before you** change retries.
- [D257] F4, F6, F11, F12 **Holds.** From v1.22 a run asks the host for its fast scratch disk, clears an empty stack whoever left it, and waits out AWS's too many calls. **Before you** edit a run.
- [D268] J10 to J12 **Holds.** From v1.26 a run brings the boot disk back before all else, needs no complete stack for it, and makes no new stack beside a boot snapshot. **Before you** start a machine or reorder a run.
- [D261] G11, G12 **Holds.** From v1.24 each run reads the machine's own type, and changes the machine when it differs and no lease holds it. **Before you** record a type.
- [D259] H1, H5, H10 **Holds.** From v1.23 a host is its project and hostname; a record with none is `architect`, `architect-amd64` or `gpu-desktop` by platform. **Before you** match a lease to a host.

## Stacks, regions, zones and images

- [D40] **Holds.** `stack-parameters.json` is written by a person; one that is not valid fails `deploy` before any AWS call. **Before you** change how `deploy` reads it.
- [D44] **Changed by [D91], [D94], [D128], [D215], [D244].** One stack a host from `infra\agentspace.yaml`; by [D244] role, profile and group are shared. **Before you** change the template.
- [D55] **Changed by [D94], [D183], [D244].** A new host's stack never takes its size from `stack-parameters.json`; updates keep old values. **Before you** change deploy's parameters.
- [D91] **Changed by [D128], [D259].** Stacks are `agentspace-host-<project>`; off `linux/arm64`, `agentspace-<os>-<arch>-host-<project>`. **Before you** name a stack or add a platform.
- [D94] **Changed by [D111], [D183].** One host template; the image is a parameter set for each platform. **Before you** change the template or a platform's image.
- [D96] **Holds.** A Windows first boot is the template's own `UserData` branch, chosen by the parameter `HostOs`. **Before you** change the template's Windows first boot.
- [D111] **Changed by [D183].** A new stack reads its image from the platform's public SSM parameter; the template has no `ImageId` default. **Before you** change where a new host's image comes from.
- [D112] **Changed by [D183].** us-east-2 with no network listed uses `stack-parameters.json`'s VPC and subnet; no ID is committed. **Before you** change how a new host gets its subnet.
- [D134] P4 **Holds.** A stack update made for a role or metadata change passes the template only, never `RootVolumeGiB`. **Before you** change what a stack update passes.
- [D183] R2, R5 **Holds.** Every AWS call about a host names its region; `agentspace-network` has a public subnet a zone, in a kept slot. **Before you** add AWS calls.
- [D183] Z1 to Z4 **Changed by [D193], [D206].** A new host goes to the zone with the fewest hosts that offers every size; an update passes no parameter. **Before you** pick a zone.
- [D183] M3 **Holds.** A change of the template's first boot reaches every live stack; put what an image lacks in the bootstrap or `box/system`. **Before you** edit UserData.
- [D193] X5 **Holds.** A new host's zone MUST offer the `2xl` type too, as for every size; a host that exists keeps its zone. **Before you** add a size.
- [D197] K2, K3 **Changed by [D204].** Stack `agentspace-requests` in us-east-2 holds the topic and queue; a host's role may only publish. **Before you** change that stack.
- [D204] F1 **Holds.** The topic and queue are both `agentspace-requests.fifo`, content-based deduplication off. **Before you** change `agentspace-requests.yaml`.
- [D206] V2 **Holds.** A Windows host's role reads DCV's license bucket; no Linux stack changes for it. **Before you** change what a host's role may do.
- [D215] S1, S2 **Changed by [D252].** `cloudformation deploy` and `delete-stack` run in a new session of role `agentspace-stacks` when its profile is there. **Before you** add a stack call.
- [D240] N4 **Holds.** What is kept between hosts, an image among them, MUST NOT hold a secret or anything of one host or project, checked. **Before you** keep anything.
- [D244] B1, B2 **Changed by [D245].** A new host's role is `agentspace-shared`'s, one with its own keeps it; its stack MUST end within 30 s; user data stays. **Before you** edit a stack.
- [D244] B6, B7 **Holds.** agentspace builds no image of its own and keeps no stopped hosts made ahead for projects; #0626's experiment decides on an image. **Before you** build an image or a pool of hosts.
- [D245] R2, R3, R4, R14 **Holds.** A shared-role host reads its `project` tag from metadata; a trial of the shared stack takes a throwaway name. **Before you** edit it.
- [D252] A7 **Changed by [D253].** From v1.20 a stack in `UPDATE_ROLLBACK_FAILED` gets one `ContinueUpdateRollback` a run, never `ResourcesToSkip`. **Before you** touch a stuck stack.
- [D268] J2, J3 **Holds.** A put-away host keeps its machine and its ID; neither a new machine from a snapshot nor a smaller C: takes its place. **Before you** replace a machine to save storage.
- [D252] A4 **Holds.** From v1.20 a lease in a region with no network has the cause `no-network`: `pending`, its line names the keeper, and a `--wait` ends at once. **Before you** change what an unmade network answers.
- [D257] F11 **Holds.** From v1.22 a run removes a stack in `ROLLBACK_COMPLETE` or `REVIEW_IN_PROGRESS` with nothing in it, by its ID; the zones found full come last. **Before you** delete a stack.
- [D259] H7 **Holds.** From v1.23 a named host's stack is today's for its platform and project with `--<hostname>` behind it; no project has `--`. **Before you** name a stack.

## What is installed on a host

- [D32] **Changed by [D50], [D96].** The token push sets the host's IANA time zone, checked by regex, as part of its stamp. **Before you** change the push or the host's time zone.
- [D46] **Changed by [D191], [D244].** Hosts are set up by `box/system` and `box/bootstrap.sh`, not from an image of our own; bootstrap reruns safely. **Before you** add a tool or a setup step.
- [D50] **Holds.** The time zone and Terry's `CLAUDE.md` go to every host. **Before you** change what a sync copies to a host.
- [D61] **Changed by [D244].** A sync starts this boot's patch run; `/etc/environment`'s `PATH` adds cargo and fnm. **Before you** change patching or `PATH`.
- [D96] **Changed by [D245], [D247], [D255].** `box/windows/`, sent by `sync`: 5.1 for first boot and bootstrap, then 7; patching, tools, laptop's zone, `CLAUDE.md`. **Before you** change anything a Windows host is given.
- [D103] **Changed by [D247], [D255].** PowerShell 7 on a host is a pinned version with its SHA-256 checked first, never the newest release. **Before you** change how a host gets PowerShell 7.
- [D120] **Changed by [D121].** Every host runs the pinned CloudWatch agent: memory, swap and disk each 60 s; it never keeps a host awake. **Before you** change the telemetry a host sends.
- [D121] Q1 to Q4, P4 **Changed by [D244].** Its version and hashes, never `latest`, step time limits; the step never kills the package install, though on Linux the set-up's time limit can. **Before you** move the CloudWatch agent's pin or its install.
- [D127] **Changed by [D132], [D244].** Every Linux host has a 2 to 4 GiB swap file, made by `install.sh`; this text is under [D128]'s heading. **Before you** change swap on a Linux host.
- [D132] P3 **Holds.** No swap file is made or replaced until the bootstrap writes `/var/lib/agentspace/bootstrapped`. **Before you** move the swap step or the bootstrap marker.
- [D138] B1 **Holds.** `agentspace-platforms` and `agentspace-windows` embed only listed files; a missing listed one fails the build. **Before you** add a file that a sync sends.
- [D160] Q30 **Changed by [D162], [D171], [D206], [D217], [D244].** A changed file under `box/` reaches a host there is at its next full run, or by `sync -Host` or `-All`. **Before you** change a file that a host gets.
- [D181] H4, H8 **Changed by [D244].** `install.sh` purges `ec2-instance-connect`; `sync` stages in the login user's home, never a fixed `/tmp` folder. **Before you** edit the install.
- [D181] G6 **Holds.** Linux root wrappers `/usr/local/bin/gh` and `git` use the project's token from `~/.config/agentspace/github.env`. **Before you** wrap gh or git.
- [D183] M3 **Changed by [D252].** Each `apt-get` in `box/bootstrap.sh` waits 300 s for dpkg's lock, which cloud-init can hold at a minimal host's first boot. **Before you** add an apt step to the bootstrap.
- [D191] B1 to B3 **Changed by [D197].** Bootstrap installs real gh unless `/usr/bin/gh` and GitHub's apt source; each tool whose version it prints must run. **Before you** edit `box/bootstrap.sh`.
- [D197] R1 to R4 **Holds.** Codex reads Terry's `CLAUDE.md` under a preface in a marked `~/.codex/AGENTS.md`; an unmarked one is left. **Before you** write Codex rules.
- [D197] S1 to S4 **Holds.** Hosts get bubblewrap and a marked `/etc/codex/config.toml`, set aside if it breaks Codex; `~/.codex/config.toml` is left. **Before you** edit it.
- [D206] N1, N2, N4, N5 **Holds.** GRID driver pinned by version and SHA-256; each GPU part has `-Check` 0/10, `-Install` 0/3010/1. **Before you** edit a GPU host script.
- [D206] W1a, W2, W2a **Holds.** The Windows idle task has a second trigger at registration; Defender's updates are never held back. **Before you** change tasks or updates.
- [D206] W5 to W5c **Changed by [D255].** Scripts over ssh send plain text, progress off; no 5.1 error record reaches stderr; a failed step says why. **Before you** send a script.
- [D207] L9 **Holds.** The GPU driver's file is fetched to each host from AWS, and no copy is kept in the repository. **Before you** ship a driver another way.
- [D209] X16 **Holds.** `install.sh` caps the systemd journal at 200 MiB on every Linux host. **Before you** change what grows on a Linux boot disk.
- [D244] B5 **Changed by [D245].** Windows fetches what it can side by side; Windows Installer packages install one at a time; one restart. **Before you** edit the set-up.
- [D245] R5, R6, R12 **Changed by [D255].** Windows starts Git, uv and Claude Code at once, fixed PATH order, Defender on; patch run waits 10 min for its updater. **Before you** reorder it.
- [D245] R7, R11 **Holds.** GPU tools install early only if the record was not `ready`; `install.ps1` and `bootstrap.ps1` run one named part, and have no form without one. **Before you** split them.
- [D246] T3 **Holds.** A pin with a checksum stays; a new version is tried and moved in within days, never taken by a host by itself. **Before you** pin or unpin a tool.
- [D254] **Holds.** The latest stable PowerShell until 7.8 is out (#0692), and only the latest stable LTS from then on. **Before you** move to a new PowerShell.
- [D255] H1, H2, H7 **Holds.** From v1.21 the first boot and the set-up's first script alone run in Windows PowerShell 5.1; the first boot never holds the pin. **Before you** move PowerShell 7 earlier.
- [D255] H3, H6, H8, H9 **Holds.** From v1.21 all else of ours on a Windows host runs in PowerShell 7, held by a check, with no way back to 5.1. **Before you** write a script that starts 5.1.
- [D255] H11 **Holds.** From v1.21 a new PowerShell is seen within a day, moved by one command and rehearsed by one before its pin is merged. **Before you** move the pin.
- [D256] R3, R5, R6 **Holds.** The laptop's `-Next` has a switch, `-Laptop`; a `sync` that mends PowerShell 7 first stops two of our own tasks. **Before you** change `powershell-7.ps1`.
- [D251] N1 to N4 **Holds.** What a host gets is the latest stable version, at least 3 days old and pinned, and moves only after a trial on a throwaway host of its kind. **Before you** move a host's pin.
- [D247] Y1 to Y3, Y5, R1 to R5 **Holds.** Windows PowerShell 7 comes from its zip, digest checked, into a real `7` folder, swapped at start. **Before you** change pwsh.
- [D247] Y4, Y8 **Changed by [D255].** A host's new pwsh waits for its next start, ending no program; Windows PowerShell 5.1 is left to #0658. **Before you** upgrade a live host.
- [D246] T6 **Changed by [D255].** #0658, laid out by [D255], leaves nothing of ours that needs Windows PowerShell 5.1 where PowerShell 7 can do it. **Before you** write a script that needs 5.1.
- [D252] A16, A17 **Holds.** From v1.20 each `apt-get update` waits up to 10 minutes for the lists' lock; a full boot disk is tried on purpose. **Before you** add an apt step.
- [D253] T8 **Holds.** From v1.20 `agentspace-patch` keeps 256 MiB of the boot disk for root at each boot, and patches nothing with under 1 GiB free. **Before you** edit the patch run.
- [D253] T14 **Holds.** From v1.20 a set-up with under 1 GiB free leaves Node, Codex and Rust alone when they run, since npm can take a tool away. **Before you** edit the bootstrap.
- [D265] H24 **Holds.** From v1.25 a set-up's archive is unpacked where root has room, and a full boot disk is the cause `disk-full`. **Before you** edit the set-up's first step.

## SSH: keys, certificates, names and the host's sshd

- [D1] **Holds.** The ProxyCommand's messages never name the backend; its detail prints only when the caller asks. **Before you** change what a connection prints.
- [D3] **Changed by [D25].** Each lease has its own SSH key and certificate; the project boundary is its host, not a Unix user. **Before you** share a credential or add a user.
- [D7] **Changed by [D24], [D95], [D181].** Certificate: principal is the host user, key ID the lease; PTY and port forwarding only. **Before you** change what a certificate allows.
- [D7] E2.01, E2.04, E3.01 **Changed by [D181].** A host's sshd drop-ins: CA trust, no root, `LoginGraceTime 30`, 127.0.0.1 unpenalised, `sshd -t`, rollback. **Before you** change an sshd file.
- [D8] **Holds.** The default ProxyCommand is the proxy beside the CLI by full path; `AGENTSPACE_PROXY_COMMAND` overrides it. **Before you** change an alias line.
- [D9] **Changed by [D37], [D171].** A lease's ProxyCommand belongs to its driver; EC2's uses Session Manager, starting a host only for a live lease. **Before you** change how a host is reached.
- [D9] E2.01, E2.06 **Changed by [D47], [D118], [D194].** Lease alias: own file, `IdentitiesOnly`, strict host key, no `ClearAllForwardings`. **Before you** write ssh config.
- [D10] **Changed by [D59].** Release deletes the lease's key and alias, not revoking the certificate, valid until expiry; idempotent. **Before you** change release or revocation.
- [D12] 0.02.T1.1 **Holds.** `ClientAliveInterval 15` and `ClientAliveCountMax 5` drop a dead client in about 90 s. **Before you** change keepalives or `install.sh`'s check.
- [D17] **Changed by [D21], [D37], [D181].** CA key in `.agentspace\ca`: owner-only, no passphrase, never committed or overwritten. **Before you** touch the CA or replace it.
- [D24] **Holds.** A certificate is back-dated 5 minutes, ends at issue plus TTL, and is not revoked by `renew` or `release`. **Before you** change a certificate's validity window.
- [D37] **Holds.** A ProxyCommand line's program must keep working while an ssh config or a ready lease's alias names it. **Before you** rename or move the proxy.
- [D38] **Holds.** A lease's key and certificate are made in Rust, not by `ssh-keygen`; access rules are checked before signing. **Before you** change how keys are made.
- [D42] **Holds.** The ProxyCommand runs `up` in its own process; `ca` sets access rules by the Windows API, never `icacls`. **Before you** change the proxy or `ca`.
- [D47] **Changed by [D91], [D95], [D128], [D252], [D253].** `agentspace-host.<project>` alias, 1 h operator certificate, own `known_hosts`. **Before you** change host keys or operator ssh.
- [D49] **Changed by [D91], [D128], [D171].** The ProxyCommand finds the host from the lease record and refuses one not `ready`. **Before you** change which host an alias reaches.
- [D50] **Holds.** Every host trusts the one CA; a replaced CA must be synced to every host (`sync -All`). **Before you** change the CA or how `sync` sends it.
- [D55] **Changed by [D91], [D128].** A lease alias checks its host's key as `agentspace-host.<project>`, in agentspace's `known_hosts`. **Before you** change aliases.
- [D91] **Changed by [D259].** The operator's alias and host-key name is `agentspace-host.<project>`, with `.<os>-<arch>` off `linux/arm64`. **Before you** name a host alias or a `known_hosts` entry.
- [D95] **Changed by [D206].** Windows: user `agent` in Administrators, no password login, certificate key ID the lease or `operator-<host>`. **Before you** change a Windows host's login, sshd or user.
- [D96] **Holds.** Windows `sshd_config` holds the Linux drop-ins' meaning, `ClientAliveInterval` 15, checked by `sshd -t`. **Before you** edit a Windows host's `sshd_config`.
- [D97] **Holds.** A Windows host's login shell is Git Bash, written as sshd's `DefaultShell`; 5.1 is the fallback. **Before you** change the Windows login shell.
- [D118] **Changed by [D194], [D199].** A stable alias copies the latest-expiring `ready` lease's alias file, `Host` line changed; none, no file. **Before you** change the stable alias or when it is written.
- [D144] C1 **Holds.** A start-and-wait deadline message names the host's operator alias, never the lease's alias. **Before you** change the deadline hint of `up`, `sync` or the proxy.
- [D153] F6 **Changed by [D171], [D252].** The ProxyCommand's `up` still starts a host that stopped under a live lease. **Before you** change what a connection starts.
- [D156] T9 **Changed by [D206].** Linux `/etc/ssh/sshrc` stamps the proof file at every connection; Windows stamps at boot. **Before you** change `sshrc` or what a connection stamps.
- [D156] T11 **Changed by [D252].** The keeper's read sends `AGENTSPACE_NO_PROOF=1`, sshd accepts it, and `sshrc` then stamps nothing. **Before you** change sshd's `AcceptEnv` or the keeper's ssh.
- [D181] H1, H2 **Holds.** `sync` sends one key line derived from the CA's private key; an install refuses any other `agentspace_ca.pub`. **Before you** send the CA.
- [D181] H3, H5, H6, H7, H9 **Holds.** Only `ubuntu` logs in; `50-agentspace-ca.conf` stays, being in each stack's user data; the install checks sshd, `agentspace-sshd-restore` undoes; a spare host first. **Before you** edit sshd.
- [D181] R2, R3 **Holds.** No certificate is revoked and there is no `RevokedKeys`; a release and the 24-hour maximum bound a copied key. **Before you** add revocation.
- [D189] H4 **Holds.** Alias files serve a person's and the app's connections too and get no `ConnectTimeout`. **Before you** add an option to an alias file.
- [D194] N1 to N5 **Changed by [D199], [D225], [D259].** Sessions connect to `host-<nnn>.<project>.project.agentspace`, nnn the platform's place in projects.json. **Before you** rename.
- [D199] O2, O3, O7 to O9 **Holds.** An old name is switched off in `agentspace-old-names-off`, included first, never in `config`. **Before you** edit ssh config.
- [D200] **Changed by [D208].** No inbound rule reaches a host, which keeps a public IPv4; rule read-back and host firewall are unbuilt (#0535). **Before you** open a port.
- [D206] P2 **Changed by [D208].** sshd refuses passwords, and no port of a host can be reached from outside, but for the desktop's over Tailscale. **Before you** add a login or a listener on a host.
- [D208] S3, S6 **Holds.** Tailscale carries only the desktop, port 8443; agents' ssh stays on Session Manager; a host reaches no device. **Before you** edit the tailnet.
- [D245] R10 **Holds.** Windows gets its files by one scp and one ssh a connection, since a binary file on ssh's stdin never ended. **Before you** pipe to Windows.
- [D252] A11 **Changed by [D253].** From v1.20 a retire marks its host's lines in `known_hosts` with a `#` in place, and `ssh-keygen -R` is never run. **Before you** write `known_hosts`.
- [D255] H4, H5 **Holds.** From v1.21 each command to a Windows host names PowerShell 7 by its place, never by `PATH`; the localswim install waits for the first line. **Before you** send a command.
- [D253] T4, T5 **Holds.** From v1.20 the ProxyCommand's token push proves no life; a run looks for the host's key in `known_hosts` before it records `ready`, 5 tries. **Before you** edit either.
- [D259] H4, H6, H7 **Holds.** From v1.23 `<project>-<hostname>.<project>.project.agentspace`; `host-<nnn>` still works, unshown, until Terry's word a project. **Before you** name an alias.
- [D262] P4 **Holds.** From v1.24 a host's command for another host starts as `ssh ... -- <alias>`, since ssh reads options behind the name too. **Before you** start ssh with words of a host.

## Keeping a host up, stopping it and giving it back

- [D10] **Changed by [D59].** `release` is idempotent, works on a stopped host and never edits `~/.ssh/config`. **Before you** change what release removes.
- [D56] **Changed by [D91], [D130], [D153], [D171], [D252], [D253].** `guard` stops a host with no live lease after 15 min; by [D153] a last release stops it at once. **Before you** change when a host stops.
- [D253] T16 **Holds.** From v1.20 a state file that is being replaced is never read as empty, and the guard reads again under the lock before a stop. **Before you** read or replace a state file.
- [D57] **Changed by [D78], [D153], [D195], [D197].** The guard sends each running host its lease horizon; past it plus 15 min, with no session, it powers off. **Before you** edit the idle check.
- [D58] **Holds.** Each host's CloudWatch alarm stops it after 24 h under 1% CPU (`Period` 3600, `EvaluationPeriods` 24). **Before you** change the alarm.
- [D59] **Changed by [D99], [D153], [D171].** `release` ends the laptop's ssh and proxy processes on the alias; [D153] adds a last release's stop. **Before you** change what release does.
- [D63] **Changed by [D91], [D156].** Guard names: `guard.log`, `guard.lock`, every 300 s, `AGENTSPACE_GUARD_CMD`, the horizon file and test seams. **Before you** change the guard's files.
- [D78] **Changed by [D156].** A Session Manager session counts for the idle check only with a live sshd connection or a shell of its own. **Before you** change what counts as a session on a host.
- [D91] **Changed by [D259].** The keeper's holder, the guard's explaining lease, its horizon and `status` are each per project and platform. **Before you** change which leases keep a host running.
- [D96] **Changed by [D156], [D206].** Windows idle check: a SYSTEM task every 5 minutes; horizon file cleared at boot; `shutdown /s`. **Before you** change a Windows host's idle check.
- [D99] **Holds.** Release: one connection walk ends a chain of any depth, with further walks bounded at six and 10 seconds. **Before you** change which connections a release ends.
- [D138] B2 **Changed by [D156].** The Linux idle check takes a setting that is not all digits as missing and uses its own default. **Before you** add a setting to a host's idle check.
- [D153] F3, F5 **Changed by [D158], [D175], [D252].** The last release starts a detached `down -Unleased`, unwaited; the guard stops an expired one's host. **Before you** change release or the last lease's stop.
- [D153] F8, F10, F15 **Holds.** A live lease, resident too, with no proof for 60 minutes is released; CloudWatch's 24 h stays. **Before you** change the hour or what a held lease costs.
- [D153] F11 **Changed by [D156], [D171], [D197], [D206], [D252].** Proof is a transcript line, `agentspace-touch`, `lease touch`, `create`, `renew` or a boot. **Before you** add or remove a proof of life.
- [D153] F12 **Holds.** The proof file is `alive` under `/var/lib/agentspace` or `C:\ProgramData\agentspace`; its mtime counts. **Before you** move or protect the proof file.
- [D153] F13 **Changed by [D156], [D171], [D191], [D197], [D206], [D252].** The keeper releases every lease of a host with stale proof, logs `alive`, and never acts on a guess. **Before you** change the keeper's proof-of-life check.
- [D153] F14 **Changed by [D156], [D197], [D206].** A host powers itself off after 60 minutes with no proof and no patch run; the horizon stop stays. **Before you** change a host's own stop.
- [D156] T8 **Holds.** The proof window is a fixed 60 minutes, no setting; a session holds off the horizon stop alone, and CPU work holds off neither. **Before you** add an idle setting or a thing that holds a host.
- [D158] U1 to U3, U6 **Changed by [D253].** A release asks the stop only after success, for a `ready` host record, and logs `stop asked`. **Before you** change when or how a release asks a stop.
- [D171] G1, G2, G9 **Changed by [D172], [D252].** A connection starts a host only for a live lease; the keeper's read never does; `up -Host` is a person's. **Before you** start one.
- [D171] G4 **Changed by [D206], [D252].** `touch` and `renew` reach a ready lease's host so that its own idle check sees them. **Before you** change proof of life.
- [D172] K1 to K5 **Holds.** A start asks a gate that wants a live record; `AGENTSPACE_NO_START` set means nothing that ProxyCommand does starts it. **Before you** start one.
- [D174] **Holds.** A release succeeds whatever its stop does, and never waits for the stop. **Before you** make release report or await the stop.
- [D175] K14 **Holds.** Each `down -Unleased` writes `stop accepted`, `stop not made` or `stop failed` to `release.log`. **Before you** change how the stop ends.
- [D197] L1 to L4 **Holds.** Codex's rollout files and a non-empty thread history `-wal` under `~/.codex` are proof of life. **Before you** change an idle check.
- [D197] L4 **Holds.** A long command during which no session writes MUST run under `agentspace-touch --`. **Before you** run a quiet long job on a host.
- [D206] W1 to W1c **Holds.** Windows' idle check runs soon after any sync, reads each transcript's own write time, and a sync is proof. **Before you** edit idle.
- [D206] W3 to W3c **Holds.** The keeper reads proof on `linux/amd64` and `windows/amd64` too; a host it cannot read is left. **Before you** change the proof check.
- [D206] W4, W4a **Changed by [D252].** `touch` and `renew` of a Windows lease run `agentspace-touch.ps1` there, within a time limit. **Before you** change touch.
- [D224] T6 **Changed by [D227], [D228], [D265].** An hour without proof only stops a host; with #0614, not built, disks go only when expiry is certain. **Before you** delete on a timeout.
- [D252] A2, A9, A10, A13 **Holds.** From v1.20 a run ends with `down -Unleased`; the board connection never starts a host; no-proof connections give none. **Before you** edit stops.
- [D252] A15 **Holds.** From v1.20 what a release may have left running is a count of processes in `release.log` alone. **Before you** add to a release's answer.
- [D253] T6 **Holds.** From v1.20 a release asks the stop for a `failed` record too; a run lets `provision.lock` go before the lease state lock, which it and `down -Unleased` try for up to a second. **Before you** edit the end of a run.
- [D253] T12 **Holds.** From v1.20 a delete or a move of an alias file, a lease's folder or a host's alias waits up to 10 s in all for an ssh that has it open. **Before you** delete a file in `.ssh`.

## Disks

- [D25] **Changed by [D91], [D224], [D268].** A stopped host's disk keeps the project's checkout, sign-ins and caches; [D224]'s deletes at a release are not built. **Before you** delete or recreate a host or its disk.
- [D46] **Changed by [D132], [D209].** A new host's root size is the template's default, and grows host by host with `grow`. **Before you** change the boot disk's size.
- [D132] P2 **Holds.** A stack update never passes `RootVolumeGiB`, since any value would replace the instance. **Before you** change a stack update or a boot disk's size.
- [D206] E1 to E4 **Changed by [D209], [D217], [D227], [D230], [D259].** `disk -Add` makes D-G tagged volumes outside the stack; only one that reads as new is formatted. **Before you** format.
- [D206] E5, E6 **Changed by [D209], [D252], [D257].** `retire` refuses while a host has a data disk, which never moves; a type's local disks get no letter. **Before you** edit retire.
- [D209] X2, X16, X19 **Holds.** A new Linux host boots from 12 GiB, a size that must stay under 80% used by X16's formula; old disks stay. **Before you** resize boot.
- [D209] X3, X7, X9 to X12 **Changed by [D217], [D219], [D230].** Linux disks: 32-512 GiB, bare ext4, found by volume ID, never block boot, mountpoint unwritable. **Before you** mount.
- [D209] X4, X13 to X15 **Changed by [D219], [D252].** Removal refuses git work not pushed unless `-DiscardWork`; nothing of agentspace's needs a data disk. **Before you** remove one.
- [D209] X15 **Holds.** The 60% floor and 64 GiB ceiling of AGENTS.md's disk rule are the boot disk's alone, never a data disk's. **Before you** grow a disk.
- [D217] K2, K4 to K6 **Changed by [D219], [D224], [D227], [D230], [D265].** Disk limits; a disk outlives its lease; any session may ask; 4 volume changes a day. **Before you** edit disks.
- [D219] N1 to N4, N7 **Changed by [D257].** A Linux data disk has a slug name of two words or more at `/data/<name>`; letters are Windows' alone; four a host. **Before you** name one.
- [D223] B9, B10, B13 **Holds.** `scripts/cutover-copy.py` copies a checkout and compares by hash; a renamed disk or moved folder ends its sessions for good; build folders are remade. **Before you** rename a disk.
- [D224] T6 **Changed by [D227], [D228], [D265].** With #0614, not built, a last release deletes unmarked data disks; a host MUST boot without them, never fstab. **Before you** mount one.
- [D224] T4, T5 **Changed by [D265].** Before #0614 is installed each keeper is told to mark its repository's disk at every release; a copy or a snapshot is measured first. **Before you** build #0614.
- [D227] W5, W6 **Holds.** Every EBS disk, boot and data, runs at 3,000 IOPS and 125 MiB/s; a project asks for its size alone. **Before you** set a volume's speed.
- [D228] N2, N4, N5, N8 **Holds.** Size is all a project asks of EBS; local NVMe (#0640) is for what can be remade; growing a disk under a held lease is not built. **Before you** use NVMe.
- [D230] X1, X2, X6 **Holds.** Nothing raises a boot disk; a new data disk is asked at 3,000/125 in the call; an old one keeps its speed. **Before you** make a volume.
- [D234] P6, U4, U5, U7 **Holds.** Data disks are 32 GiB to 512 on Linux or 16,384 on Windows; a grow gives size alone; no boot-disk step. **Before you** set limits.
- [D243] S1, S7 **Holds.** A disk kept between leases keeps the same set of files, bit identical, and agentspace never copies it for backup. **Before you** move data.
- [D252] A8 **Holds.** From v1.20 no disk is changed while its host's stack changes or its machine starts, by a run or an operator command. **Before you** change a volume.
- [D253] T1 **Holds.** From v1.20 `disk -Remove -DiscardWork` stops a Linux host that does not answer, if no live lease holds it and ssh ended 255 twice. **Before you** edit a removal.
- [D253] T15 **Holds.** From v1.20 a retire fails, its record kept, when a `known_hosts` line cannot be marked within 10 s. **Before you** edit a retire.
- [D257] F6 to F10 **Holds.** From v1.22 a host makes `/data/fast-scratch` or `S:` at each start; only a disk of AWS's instance store is formatted, and nothing of ours is put there. **Before you** format one.
- [D259] H9 **Holds.** From v1.23 a named host's volumes carry `agentspace-host`; one without the tag is the older host's of its platform. **Before you** look for a host's disks.
- [D261] G9, G10 **Holds.** From v1.24 a project copies a data disk by a snapshot it asks for, and a new disk takes it by `from=`; never the boot disk, none in S3. **Before you** touch a copy.
- [D265] H1 to H4 **Holds.** From v1.25 a data disk ends at the last end of its host's hold unless a release named it; silence ends none before `expires_at`; each lease carries its terms. **Before you** delete a disk or end a lease.
- [D265] H5 to H7 **Holds.** A disk goes only when lease file, two clocks, machine, names and tags all agree; a wrong name to keep is refused, and nothing else is asked. **Before you** add a way to delete.
- [D268] J1 to J5, J21, J22 **Holds.** From v1.26 a boot disk is a snapshot once its host was off for a day, and is attached again to the same machine, at 300 MiB/s. **Before you** change when or how a boot disk goes.
- [D268] J7 to J9, J13 to J15 **Holds.** From v1.26 a boot disk comes back only from the snapshot of this machine and this launch time; its tags are its own, never `agentspace-project`. **Before you** delete or attach one.
- [D269] V2 to V6, V9, V10 **Holds.** AWS gives one attachment two times and two views that lag: never compare the times, wait until both agree. A `retire` deletes boot disks only on proof that the stack is gone. **Before you** compare two answers of AWS on one disk.
- [D268] J19, J20 **Holds.** From v1.26 a retire deletes a boot disk's snapshots too, and data disks are handled with no boot disk there. **Before you** read a stopped machine's disks.
- [D267] B2 **Holds.** Unused space is not paid for while a host is off; a running host may have plenty. **Before you** choose how or where something is stored.
- [D265] H8 to H13, H22, H23 **Holds.** A kept disk is a snapshot while its host is off, back at its old size at the next lease; one command, `disk -End`, does it all. **Before you** change how a disk is kept.
- [D266] U1, U6, U7, U12 to U16 **Holds.** A hold's rows; a snapshot proved by the launch time; EC2's clock for any end by the clock; a clock that steps back ends no disk. **Before you** end or save a disk.

## Sign-ins, tokens and AWS rights

- [D9] E3.02 **Changed by [D32], [D50], [D181].** The push strips `*_POSIX_FD_STATE`, is time-bound, renames a temp file, records on a hash match. **Before you** change the push.
- [D52] **Changed by [D181], [D197], [D206], [D229].** A new host's checkout and sign-ins are by hand, once, after `ready`; [D181] gives gh a token. **Before you** change new-host sign-ins.
- [D86] **Holds.** `--epic` reads Bot's token (DPAPI) for one request; never stored, logged, printed or passed as an argument. **Before you** read the board's credential.
- [D96] **Holds.** On Windows the pushed board token sits in `agent`'s profile, readable by `agent` and Administrators alone. **Before you** change where a pushed token lands on Windows.
- [D120] **Holds.** A host's role has `cloudwatch:PutMetricData`, only for the namespace `CWAgent`. **Before you** narrow or widen a host role.
- [D134] P1 to P3 **Changed by [D197], [D206], [D245].** The host role's inline policy names Session Manager calls, no wildcard; IMDSv2, hop limit 1. **Before you** change a host's role or metadata options.
- [D134] **Holds.** Any process on a host can read the account ID through its role, as Terry accepted; an agent there SHOULD run AWS tools with `AWS_EC2_METADATA_DISABLED=true`. **Before you** run an AWS tool on a host.
- [D181] G1 to G5, G7 **Changed by [D191], [D197], [D206], [D229].** A repo-only GitHub token a project, DPAPI on the laptop, pushed to its hosts, warned at 351 days. **Before you** push it.
- [D191] K0 to K3, K5 **Changed by [D195], [D215].** `aws login` lasts 90 days by an IAM setting that is Terry's; no AWS key is ever stored. **Before you** touch sign-in.
- [D195] R1 to R5 **Changed by [D197], [D215].** Only `ssm send-command` uses role `agentspace-run-command`, on agentspace's hosts; a refusal blocks no ssh. **Before you** edit.
- [D197] A1, A2 **Changed by [D229], [D259].** Codex is signed in by hand once on each new host; no sign-in is copied or pushed to hosts. **Before you** move a Codex credential.
- [D206] K1 to K3 **Holds.** A Windows host gets the token as `hosts.yml` under `GH_CONFIG_DIR`, no wrapper; a push removes only its own. **Before you** edit the push.
- [D208] S4, S8, S11 **Holds.** A GPU host joins Tailscale by approved link or a one-use key; the client secret never reaches a host or log. **Before you** handle a key.
- [D215] S1 to S4 **Changed by [D252].** Role `agentspace-stacks`: fixed rights, never changes itself; a session stays in one process; a new right is Terry's. **Before you** add.
- [D215] U1 to U4 **Holds.** `aws-roles` makes both roles after a typed yes or `-Confirm`, printing no account ID, ARN or user name but in the asks. **Before you** edit.
- [D215] E1 to E3 **Holds.** The keeper reads the sign-in's end once a day and writes a line a day to `idle.log` from 8 days before. **Before you** change that warning.
- [D215] C1 to C4 **Holds.** `scripts/live/aws-age-check.py` makes every kind of AWS call; a test holds its list to the source. **Before you** add a kind of AWS call.
- [D216] P1 to P3, P5 **Holds.** The `agentspace-stacks` profile's form, how its session is asked, and the pinned text if the role fails. **Before you** take a role.
- [D216] P6, P7 **Holds.** New AWS call kinds go on the check's list; the newest active session is the sign-in, in the profile's region. **Before you** read sessions.
- [D229] H9, H10 **Changed by [D259].** Codex is signed in on every new host; by hand once for each host where it runs ([D259] H14); an agent runs `scripts/sign-in-hosts.py` with `--check` alone. **Before you** script a sign-in.
- [D253] T7 **Holds.** `ContinueUpdateRollback` runs as the role `agentspace-stacks`, since a sign-in some days old was refused. **Before you** add a stack call.
- [D253] T13 **Holds.** From v1.20 a machine whose stack AWS is changing is neither stopped by a run's end nor started before its old type is back. **Before you** stop or start a machine.
- [D261] G3, G16, G19 **Holds.** From v1.24 a host proves its project by its own port on the laptop; no key, and no token of Terry's, goes on a host. **Before you** give a host a credential.

## A host's desktop

- [D95] **Changed by [D206].** `agent`'s long random password is made at first boot, written nowhere; on a GPU host Windows keeps it, to sign the desktop in. **Before you** sign a Windows desktop in or touch `agent`'s password.
- [D206] P1, P3, P4, P5 **Changed by [D245].** A GPU host signs `agent` in at boot; `agentspace-desktop --` runs on that desktop, 1920x1080 until a project sets a size. **Before you** change the desktop.
- [D206] V1 to V4 **Changed by [D208].** DCV on the console session, no password, on loopback and Tailscale; `desktop -Host` starts no host; 60 fps is the aim. **Before you** change the viewer.
- [D208] S1, S3, S5, S9, S10 **Holds.** DCV listens on loopback and Tailscale; `desktop` uses Tailscale or the tunnel, `-Join` joins, no browser. **Before you** edit desktop.
- [D239] R6 **Holds.** A viewer's end is sound only if the host answers once more within 30 seconds; else the connection was lost. **Before you** change `desktop`'s exit.
- [D239] R12 **Holds.** A broken copy of `agentspace-desktop`'s output leaves the command on the desktop running to its own end. **Before you** edit that script.
- [D245] R13 **Holds.** A project sets its GPU desktop's size by a command on its host; a damaged size file fails the full run loudly. **Before you** edit screen size.

## The board on a host, the keeper program and requests to the keeper

- [D12] **Changed by [D30], [D191], [D261].** One connection a host holds the board's reverse forwards; every lease there shares them. **Before you** change the board's forwards.
- [D30] **Changed by [D42], [D50], [D189], [D252].** The keeper holds the board while a lease is ready, never stopping a process it did not start. **Before you** change holders, their grace or the logon task.
- [D35] **Changed by [D189], [D252].** Holder starts use launch, claim and result files; 10 s per create; UTC or monotonic time; user's logon environment. **Before you** change holder starting.
- [D37] **Holds.** The logon task runs `agentspace-keeper-task.exe -Watch`; the installer runs only from the install folder. **Before you** change the task.
- [D42] **Changed by [D134].** The keeper's launcher is `agentspace-keeper.exe` itself; a holder's tree ends by Windows API, never `taskkill`. **Before you** change the keeper.
- [D50] **Changed by [D91], [D181].** One board holder and one push stamp for each host, through its ready lease that expires last. **Before you** change holders or stamps.
- [D94] **Holds.** The localswim CLI sent to a host is built for that host's own `GOOS` and `GOARCH`. **Before you** change how a host gets the board CLI.
- [D96] **Holds.** A Windows host's board wrapper is `localswim.ps1` with a `windows/amd64` CLI, over the holder's forward. **Before you** change the board wrapper on Windows.
- [D130] P0, P3, P6 **Changed by [D153], [D156], [D171].** The keeper's check is `idle.rs`, bounded children, no AWS call of its own, `idle.log` with no lease ID. **Before you** change what the keeper's check runs or logs.
- [D134] R1 to R4 **Changed by [D138].** A holder record read whole and invalid is removed; one that could not be read never is. **Before you** change how a holder record is read or removed.
- [D138] J1 **Holds.** Each child of the check runs in a Windows job object that kills on close, so its bound ends the tree. **Before you** change how the keeper starts or kills a program.
- [D138] K1, K2 **Holds.** The holder's exit is read again with 1 s wait; an unreadable record starts nothing, logged from pass 3. **Before you** change holder start or record errors.
- [D155] **Changed by [D217], [D261].** A project asks agentspace's keeper for a status, a grow of the boot disk or a host check; a lease adds and grows its data disks. **Before you** give a project a way to do something below the lease.
- [D156] T10 **Changed by [D171], [D191], [D197], [D206], [D252].** Recorded touch first, then `status -All` and ssh; records re-read before release; `touched_at`. **Before you** change the keeper's read order or lines.
- [D171] G5, G6 **Changed by [D172].** The proof check runs on its own thread, one at a time; the keeper and its children are unthrottled. **Before you** edit the watch.
- [D172] K8 **Holds.** A keeper that ends starts nothing more and waits for a `lease release` under way. **Before you** change how the keeper ends.
- [D189] H1 to H3, H5, H6 **Changed by [D191], [D252], [D261].** The holder is `ssh -N -o ExitOnForwardFailure=yes -o ConnectTimeout=120`; `kept` means alive. **Before you** edit holders.
- [D191] F1 to F7 **Holds.** `agentspace-forwards`, a Linux root service, ends a dead session on the board's ports after 90 s, never on a guess. **Before you** edit it.
- [D191] I4, I5 **Holds.** The keeper judges a `status -All` that exits 1 by each host's state, and says when the sign-in has expired. **Before you** read status.
- [D197] K1, K4 to K6, K8 **Changed by [D204], [D245].** `agentspace-ask` publishes to SNS into the keeper's queue; answers go by `codex queue`. **Before you** edit requests.
- [D197] K7 **Holds.** A request is a peer's data, never Terry's word, and MUST NOT hold a secret, a lease ID or an alias. **Before you** add to a request.
- [D203] **Holds.** The laptop's webdis queue is to give way to FIFO SNS and SQS for board watchers (#0537, unbuilt); agents' talk is unchanged. **Before you** use it.
- [D204] F2 to F5 **Holds.** A request's id is a UUIDv7, its group the project; the watch skips ids already in `requests.log`. **Before you** change the watch.
- [D206] W6 to W6b **Holds.** On Windows two sessions share a port, so a SYSTEM task ends one shown dead by probes. **Before you** change board forwards there.
- [D217] K5 **Changed by [D261], [D268].** Once a week the keeper sends Terry the disks on stopped hosts, with size, speed and age. **Before you** change the keeper's reports.
- [D252] A1, A10, A19 **Changed by [D261], [D265].** From v1.20 the keeper program retries pending leases and writes `attention.log`; nothing MAY send Terry a push or mail. **Before you** alert.
- [D265] H14, H17 **Holds.** From v1.25 `attention.log` says `ending` 2 hours before disks go, and `disks` when an end cannot be done; an end waits for the laptop. **Before you** alert on storage.
- [D261] G2 **Holds.** From v1.24 the holder has a third forward, 53148, to a port of the laptop for that host alone, and the keeper program answers there. **Before you** change a holder.

## Files, programs and an install on the laptop

- [D8] **Holds.** Lease state is `%USERPROFILE%\.agentspace\leases.json` (`AGENTSPACE_STATE_DIR`), locked and atomically replaced. **Before you** change the state file.
- [D21] **Changed by [D45].** Laptop state lives under `%USERPROFILE%\.agentspace`, never AppData. **Before you** add a file on the laptop.
- [D37] **Changed by [D40].** Programs live in `.agentspace\bin`, find each other there, need no admin; installs never stop one. **Before you** add a program or install.
- [D40] **Changed by [D45].** agentspace's own files SHOULD be JSON with a schema; OpenSSH, Cargo, logs, shell and the template are exempt. **Before you** add a file format.
- [D45] **Changed by [D67], [D77], [D91], [D128], [D162], [D183].** `hosts.json`: the host registry, locked, atomic, printed by no lease command. **Before you** add a host record member.
- [D54] **Changed by [D91], [D181], [D191], [D261].** `projects.json` lists who may have a host made; missing lists nothing. **Before you** change the project list's form.
- [D55] **Changed by [D91], [D128].** A host's folder is `hosts\<project>\`: operator key, `provision.log`, `provision.lock`, push stamp. **Before you** move a host's files.
- [D91] **Changed by [D183], [D259].** `hosts.json` keys a host by project and `platform` (absent: `linux/arm64`); folder `hosts\<project>.<os>-<arch>`. **Before you** change the registry or a host's folder.
- [D101] **Changed by [D194].** `projects.json`'s `platforms` is `{platform, approved}` entries; absent, `linux/arm64` on the entry's date. **Before you** change the project list's form.
- [D128] **Holds.** `hosts.json` needs no record of the old box, and a laptop with no `hosts.json` reads no hosts. **Before you** change the registry's rules.
- [D138] R2, R3 **Changed by [D219].** A new state member means every program linking `agentspace-state` installs in one step. **Before you** add a member to the lease state file.
- [D141] A5 **Holds.** The registry's replace waits 10 s and the keeper's JSON files 5 s, by a writer that takes its wait. **Before you** change how a state file is written.
- [D141] A6 **Changed by [D144], [D147].** A `\\?\` or long target is read, not refused; long names get the prefix; `*` and `?` stay refused. **Before you** change the Windows file replace.
- [D144] C8 **Holds.** The move fallback uses long names; access denied with no entry is retried once, then `Other(5)`. **Before you** change the replace's error handling.
- [D147] E8 **Holds.** `find_first_name` makes its name absolute before the long form, as the rename and fallback do. **Before you** add a Windows call that takes a path.
- [D153] L4 **Holds.** A change under `box/` means every program that embeds it is rebuilt and installed. **Before you** install a change to a host's files.
- [D161] P1, P2 **Changed by [D171].** The operator, the ProxyCommand and each child of `agentspace-run` turn Windows power throttling off. **Before you** start a child.
- [D162] Q2, Q5, Q8 **Changed by [D217], [D244], [D257].** `hosts.json` holds `full_run_at` and a five-string `fingerprint`; only runs, deploy, retire write. **Before you** write it.
- [D171] G3, G10 **Changed by [D172], [D239].** Every `start-instances` is logged in `start.log`; `release.log` says when the last walk looked. **Before you** edit logs.
- [D172] K11, K12 **Changed by [D239].** Forms of `start.log`'s line and of `release.log`'s ` last-look=` field, with their readers. **Before you** change either line.
- [D175] K14 **Holds.** `release.log` has two writers, each line one append; a line that cannot be written is ignored. **Before you** write `release.log`.
- [D182] L4 **Holds.** The GitHub token file has one reader, `github_token` in `agentspace-state`; the token never shows in `Debug`. **Before you** read the token.
- [D183] R1, R3 **Holds.** A record's `region` is omitted for us-east-2; `regions.json` holds the current region and each network. **Before you** edit these files.
- [D184] L4, L6 **Changed by [D183], [D245].** `Host.region` and `regions.json` have one reader each; only a build before v1.11, barred by [D245], cannot read a `region`. **Before you** downgrade.
- [D191] P1 to P5 **Holds.** `agentspace project create` writes `projects.json`; a repeat that differs is refused; default `linux/arm64`. **Before you** add projects.
- [D191] P6, P7 **Holds.** `project create` asks for the GitHub token at a console alone; a token is never an argument, printed or logged. **Before you** pass a token to a program.
- [D206] G2, G2a **Holds.** No build before v1.15 goes back while a record has `gpu`, and the keeper restarts before the first GPU lease. **Before you** add a record member.
- [D217] M2, K1 **Holds.** A lease with `memory_gib` or `disks` bars every build older than v1.16 while a record holds one. **Before you** install an older build.
- [D219] N8 **Holds.** No build before v1.16, nor its `agentspace-disk`, goes on while a Linux host has a named data disk. **Before you** roll a program or script back.
- [D245] R4 **Holds.** No build before v1.19 is installed once a host is on `agentspace-shared`. **Before you** roll the laptop's programs back.
- [D247] Y7 **Holds.** The laptop takes PowerShell from the same zip at the same path, not winget's MSIX. **Before you** change the laptop's PowerShell.
- [D248] V6 **Holds.** Once a lease holds `--for` or a ticket with a word, no build before #0664's MAY be installed. **Before you** install an older build.
- [D259] H15 **Holds.** No build before v1.23 is installed once a record holds `host`. **Before you** roll the programs back.
- [D261] G18 **Holds.** No build before v1.24 is installed once a record holds a limit, a `from` or a holder's port. **Before you** roll the programs back.
- [D268] **Holds.** No build before v1.26 is installed while a boot disk is away: `boot-disk -BringBack` first. **Before you** roll the programs back.
- [D265] H21 **Holds.** No build before v1.25 is installed once a record holds `disks_end`, `retain`, `silent` or `continues`. **Before you** roll the programs back.

## The operator's commands

- [D36] **Holds.** Exit 0 means done: no false success, `-Quiet` covers every step, a failed filesystem grow exits 1. **Before you** change an operator step's failure.
- [D37] **Changed by [D249].** Operator and keeper flags take one dash, in any case; the lease CLI's are `--name`, and from #0665 `-y`, `-f` and `-q` too. **Before you** add a flag.
- [D49] **Changed by [D91], [D128].** `-Host <project>` names the host; `status`, `down` and `sync` take `-All`; `bootstrap` is a command. **Before you** add an operator command.
- [D60] **Changed by [D91], [D191].** `status -All` lists each host's state and live-lease count, never lease IDs, marking `unexplained`. **Before you** change its output.
- [D61] **Holds.** `grow` refuses a `-GiB` of 0 or less as a usage error, exit 1, with no AWS call. **Before you** change `grow`'s checks.
- [D67] **Holds.** A `deploy` not run by provisioning holds `provision.lock` and refuses while a run holds it. **Before you** change `deploy`.
- [D91] **Changed by [D206], [D259].** Commands take `-Platform <os/arch>` beside `-Host <project>`; without it they mean `linux/arm64`, but `desktop` means `windows/amd64`. **Before you** add a command that acts on a host.
- [D104] **Changed by [D128], [D206], [D209], [D252], [D268].** `retire` deletes stack, record and files on `-Confirm <host name>`; refuses a live lease; never run by itself. **Before you** change `retire`.
- [D128] **Holds.** No command defaults to a host: what takes no `-Host` asks for `-Host` or `-All`. **Before you** add a default host to a command.
- [D138] O2 **Changed by [D206].** `-InstanceType` refuses a type outside the platform's latest C, M or R families, before any AWS call. **Before you** change what `deploy -InstanceType` takes.
- [D158] U4, U5 **Changed by [D175], [D252], [D253].** `down -Unleased` takes `-Host`, holds `provision.lock`, and stops nothing under a live lease. **Before you** change `down -Unleased`.
- [D181] G4 **Holds.** `github-token` reads its token from stdin; every operator command refuses an argument holding a token prefix. **Before you** add an argument.
- [D183] R4 **Holds.** `region` shows regions by zone names, `region -Set` picks, `network -Region` makes; it never names a risky delete. **Before you** edit them.
- [D191] I1 to I3 **Holds.** `status -All` makes at most three AWS calls a region and one bad host fails its own part alone. **Before you** add a call to `status`.
- [D206] G7 **Holds.** `deploy -InstanceType` on `windows/amd64` takes the GPU types beside the plain ones. **Before you** change the types it takes.
- [D206] E2, E4 **Changed by [D217], [D219].** `disk` adds, grows and lists, and `-Remove` needs `-Confirm <host>:<disk>` from a person. **Before you** edit `disk`.
- [D208] S12 **Holds.** `agentspace-operator tailscale-client` reads the client's secret from one line of stdin; `-Remove` deletes it. **Before you** edit it.
- [D209] X7, X13, X14 **Changed by [D217], [D219], [D230], [D252], [D253].** `disk` on Linux, `-DiscardWork` for `-Remove` alone, `retire` refusing a disk. **Before you** edit them.
- [D215] U1 to U3 **Holds.** `aws-roles [-Check | -Remove]` changes its own two profiles alone and fails with no console unless `-Confirm`. **Before you** edit it.
- [D219] N5, N6 **Holds.** `disk -Rename <letter or name> -Name <new>` forces nothing, can be repeated, and leaves no link behind. **Before you** edit `-Rename`.
- [D234] P4, P5, P7, U2 **Holds.** `disk -Iops` and `-Mbps` fail in pinned words on any command; `grow`'s message and the list are pinned. **Before you** edit.
- [D245] R4 **Holds.** After any change of `agentspace-shared.yaml` run `agentspace-operator shared -Region <r>` before a new host. **Before you** edit the template.
- [D252] A9, A11 **Holds.** From v1.20 a run by hand ends with `down -Unleased`; `retire` waits 60 s for the lock and ends clean if the stack is gone. **Before you** edit them.
- [D268] J16 to J18 **Holds.** From v1.26 the guard puts boot disks away, `boot-disk` does it by hand, `status` says where one is, and `attention.log` when it cannot be done. **Before you** change these.
- [D269] V7, V8, V11 to V13 **Holds.** Who reads the leases before a put-away, what the guard asks AWS and how long it works, and when `attention.log` speaks. **Before you** change the guard's boot part.
- [D259] H12, H13 **Holds.** From v1.23 `-Host <project>.<hostname>`, `<project>` alone being the older host; `status -All` says when each was last used. **Before you** change `-Host`.

## The sampler and measured load

- [D33] **Changed by [D177], [D197].** A session's process tree, its own apart from tool calls; cumulative CPU, PSS and RSS, ends by itself. **Before you** change `agentspace-sample`.
- [D64] **Changed by [D127], [D131].** A per-agent CPU peak is one build's parallelism and MUST NOT be multiplied by the agents at once. **Before you** size from measurements.
- [D96] **Holds.** A Windows host has no `agentspace-sample`; the sampler is Linux's. **Before you** measure load on a Windows host.
- [D141] A2 **Holds.** `agentspace-sample start` waits 15 s for the start line, then sends SIGTERM and exits 1. **Before you** change the sampler's start.
- [D177] M1 to M3 **Changed by [D197].** A session that ended keeps a line marked `"ended": true` while its processes live; no CPU is lost. **Before you** edit attribution.
- [D177] M4, M5 **Holds.** The host line carries swap, and a session line its `transcript_id` from `~/.claude/sessions`. **Before you** change a record's fields.
- [D177] M6 to M8 **Changed by [D197].** Every reader reads every record version; self figures come from live lines; sessions join named transcripts. **Before you** edit.
- [D180] N1 to N7 **Holds.** `agentspace-sample start` tells apart never started, ended early and running; a failure after the start line is exit 7. **Before you** edit.
- [D197] M1 to M3 **Holds.** Record `agentspace-sample 4` counts Codex; its agents come from rollout files, with no text of them kept. **Before you** edit sampling.

## Code, tests and tools

- [D8] **Holds.** A test points `AGENTSPACE_STATE_DIR` and `AGENTSPACE_SSH_DIR` at throwaway folders, never the real ones. **Before you** write a test.
- [D20] **Holds.** Every interface has an exact spec and every JSON a strict draft 2020-12 schema in `schemas/`; prototype code is not read. **Before you** add an interface.
- [D28] **Changed by [D96].** New product code MUST be Rust; a host's shell stays shell; the architect's process tools are not product. **Before you** add a program or script.
- [D34] **Holds.** One reference doc owns each fact; conformance drives the product only as a process, stubbing outside programs. **Before you** write a spec or a check.
- [D37] **Changed by [D96].** The operator embeds the repository's template and `box/` files; nothing reads a checkout at run time. **Before you** add a file a host needs.
- [D38] **Changed by [D42], [D251].** A Cargo workspace, one crate an area, pinned toolchain, embedded schemas; help tested against the doc. **Before you** add a crate or help.
- [D42] **Holds.** The operator's and keeper's crates meet at `agentspace-operator-api` and `agentspace-keeper-api`. **Before you** change a boundary trait.
- [D71] **Holds.** Conformance uses `xxl` as the size no backend has; `place_pending` returns `PendingPlaced` with `unplaced`. **Before you** add a size or a placing result.
- [D81] **Holds.** Every program's `main` calls `quiet_hard_errors()` first, and starts set the error mode: no modal dialog. **Before you** add a program or a way to start one.
- [D86] **Holds.** Conformance reads a stand-in board and credential under a moved `LOCALAPPDATA`, never Terry's. **Before you** test anything that reads the board.
- [D96] **Changed by [D211], [D238].** `box/windows` tests run under PowerShell 7 in a throwaway home, written from operator.md. **Before you** test a Windows host script.
- [D101] **Holds.** Per-platform steps are the seam trait in `agentspace-operator-api`, rows in `agentspace-platforms`. **Before you** add code that differs by platform.
- [D138] J2, C2 **Holds.** A tree test waits on a marker and the watch log test counts passes, never a time window. **Before you** write a test of the keeper that waits.
- [D139] E3 **Holds.** `cargo test --workspace` builds and passes on `linux/arm64`; Windows-only tests are gated, none deleted. **Before you** add a test that needs Windows.
- [D139] E5 **Changed by [D156], [D197].** `scripts/heavy-gate.sh`: `flock` slots, `.exit` file, own build folder off `/tmp`, debug info off. **Before you** change the host's heavy-run gate.
- [D141] A7 **Changed by [D144], [D250].** `cargo xtask anchors` checks every tracked `.md` link; exit 1 broken, 2 not run; run before a push. **Before you** change a heading, link or the checker.
- [D141] A8, A10, A13 **Holds.** Scan names fall back to .NET; signed rig skips if elevated; homes with `$` or `%` refused. **Before you** change these scripts or test rigs.
- [D141] A9 **Holds.** Plant p17 is defined only in `make-plants.ps1`; no patch of it is kept. **Before you** change that plant.
- [D141] A12 **Changed by [D144].** Keeper tests know a process by PID and start time, read three properties, end only what ties to a root. **Before you** change keeper test cleanup.
- [D144] C1 **Changed by [D147], [D165], [D169].** The box-wording check reads `.rs` too; a test builds the bare ssh to agentspace's old host name in pieces. **Before you** write that name anywhere.
- [D144] C3 **Holds.** A renamed heading of operator.md keeps its old slug as `<a id>`; help blocks match the help byte for byte. **Before you** rename a heading or edit a help block.
- [D144] C6 **Holds.** `xtask anchors` ends quietly on a closed stdout with its verdict; another write error exits 2. **Before you** change how the checker prints.
- [D144] C10 **Changed by [D147].** A keeper test home is removed whatever throws, 5 tries; a failure is a FAIL; never remove by name or age. **Before you** change a conformance home's cleanup.
- [D144] C11 **Holds.** The leftover warning names only the case's recorded descendants; each file prints one count line. **Before you** change the keeper lane's leftover check.
- [D147] E2 **Changed by [D165].** Functions a closing `finally` calls are defined before `try`; cleanup messages say what happened. **Before you** write a conformance file's `finally`.
- [D147] E3 **Holds.** Each home holds an exclusive lock file; the sweep removes only what it can lock; lockless ones stay. **Before you** change how test homes are made or swept.
- [D147] E4 **Changed by [D149].** A script reading a gate's `.start` or `.exit` says when it is missing, never waits for ever. **Before you** read a gate's files or name a helper function.
- [D147] E7 **Holds.** A Windows lane is built with `cargo xtask dist`; host cases FAIL if `agentspace-ssh-proxy.exe` is missing. **Before you** build for a lane or add a program.
- [D149] **Changed by [D165].** `check-alias-names.ps1`: no `.ps1` function is named like a PowerShell alias, Windows' list committed. **Before you** name a PowerShell function.
- [D156] T2, T7 **Holds.** The gate uses `agentspace-touch` if on `PATH`, else says so; each behaviour has a planted test. **Before you** change the gate or add a case.
- [D156] T6 **Holds.** `AGENTSPACE_WAIT_SECONDS`, 1 to 1800, bounds `--wait` for checks only; any other value reads as unset. **Before you** change `--wait`'s test seam.
- [D162] R2 **Holds.** A test of `agentspace-sync` that starts a program is in a test binary of its own, never in the library's, where the child would hold other tests' locks. **Before you** add one.
- [D165] R1, R2 **Changed by [D250].** Every PR passes `cargo fmt --all --check` and rustdoc's broken-intra-doc-links check. **Before you** push Rust.
- [D165] R4, R4a **Holds.** A case file that prints FAIL exits non-zero; a harness that cannot run here says so and exits 1, or 2 off Windows. **Before you** add a case.
- [D165] R5, R6 **Changed by [D169].** Checks flag the bare alias `agentspace` as a host, and `function:` drive names that hit an alias. **Before you** edit a check.
- [D165] R7 to R9 **Holds.** A flaky case passes 20 runs alone and 5 loaded; what `finally` calls is defined before `try`. **Before you** edit a conformance case.
- [D165] R10, R10a **Holds.** Plant patches are stored with LF; a script checks that each applies; extractions need `--ignore-whitespace`. **Before you** add a plant.
- [D169] X3, X3a **Holds.** The forms the box-wording check MUST catch for the bare alias, and the limits its header and test state. **Before you** edit that check.
- [D172] K7 **Holds.** Every test that runs `touch` or `renew` gets a stand-in ssh through `AGENTSPACE_SSH_CMD`. **Before you** test a lease command.
- [D172] K9 **Holds.** A throttling measurement compares the two builds back to back, never with a program started by hand. **Before you** measure a speed fix.
- [D175] K15 **Changed by [D239].** R15 judges the first client's end and the supervisor in every run, and the count of clients. **Before you** change case R15.
- [D177] M9 to M11 **Holds.** Sampler tests wait on CPU used, not time, and write no bytecode; no-dialog cases bound at 120 s. **Before you** time a test.
- [D181] H8 **Holds.** A stand-in for a system program is planted only at paths that do not exist, with the test's guard kept on. **Before you** plant one.
- [D183] R3 to R5 **Changed by [D238].** A new conformance file runs on the real build first; a Linux stand-in writes what the `.cmd` wrapper does. **Before you** fake one.
- [D197] H1 to H4 **Holds.** `heavy-gate.sh` slots follow the host's size, `--alone` takes all, and a run needs 5 GiB free. **Before you** change the gate.
- [D197] F2 **Holds.** `check-plants-apply.ps1` asks each plant-making script whether each plant still finds its text. **Before you** add a plant script.
- [D206] B1 **Holds.** GPU graphics are shown by GravityMark with PresentMon, and load by FurMark; none is installed with a host. **Before you** test a GPU host.
- [D211] R1 to R4 **Changed by [D238].** A file is proved on a test host before it counts; no credential goes there; programs match the head. **Before you** test there.
- [D211] R5, R6, R8, R9 **Changed by [D238], [D239].** No automatic sign-in on test hosts; Build Tools only on hosts Terry named; all throwaway. **Before you** make one.
- [D215] C1 to C4 **Holds.** A live proof of AWS calls has a control, reads the sign-in's age from AWS, and leaves nothing behind. **Before you** edit the check.
- [D234] U6 **Changed by [D239].** Test hosts are on only while there are tests to run. **Before you** leave a test host running.
- [D235] **Changed by [D237], [D239].** Test hosts stop when idle and are terminated once code is in production; their disks live 4 hours at most. **Before you** make hosts.
- [D237] K1 to K4 **Changed by [D239].** A fleet may run to hundreds, sized for the soonest whole run; a far longer file is cut by case. **Before you** size a fleet.
- [D238] T1 to T4 **Holds.** Windows tests run as a plain local user with a password, programs built on the host, 8 files at a time. **Before you** run tests.
- [D238] T5 to T10 **Holds.** A relay reaches test hosts; the architect runs a PR's Windows check; a name found inside a word is a test's fault. **Before you** test.
- [D239] P3, R7, R13 **Holds.** A process is ended by held handle, job object, or number plus start time, never by number alone. **Before you** write a kill.
- [D239] P6, R2 **Holds.** A test host is made within 30 minutes of its need, and runs a pushed commit that it fetches itself. **Before you** make a fleet ahead.
- [D239] R11 **Holds.** The harness sets `POWERSHELL_TELEMETRY_OPTOUT=1` for what it starts, or PowerShells in throwaway homes on the laptop wait for each other ([D238] T8). **Before you** start one in a test.
- [D239] R14, R17 **Holds.** R15 retries a late client on a new lease, three at most, and rests nothing on `last-look`. **Before you** change the release file.
- [D244] B8 **Changed by [D245].** A fast-made host equals an old one by a program's comparison, each difference listed with why. **Before you** change set-up.
- [D245] P5, R15 **Holds.** A new-host try uses the pushed commit's programs in their own state folder, on a name Terry approved. **Before you** try a host.
- [D245] R8 **Holds.** Comparing two hosts, a package or kernel in another version is a fault; only tools fetched at their newest are told as moved. **Before you** edit `compare-hosts.py`.
- [D250] K1 to K7 **Holds.** All languages are linted and type-checked; `uv run check.py` before every push; exemptions say why; use the LSP. **Before you** push.
- [D251] N1 to N5 **Changed by [D255].** Tools and direct deps are the latest stable, pinned, after 3 days; `uv run scripts/versions.py` names laggards. **Before you** pin.
- [D252] A12, A18 **Holds.** From v1.20 an error keeps its number and prints no new path or value; `docs/decisions-index.md` indexes the decisions. **Before you** edit an error.
- [D253] P6, P8 **Holds.** "No room" is shown by a stand-in AWS CLI on a real lease; a try's host is never a project's. **Before you** fake AWS or make a host.
- [D253] T10 **Holds.** `check.workspace` is on for Rust's language server, since with it off a mistake in another crate was lost or never told. **Before you** change its settings.
- [D257] F1 **Holds.** A faster machine is judged by a whole real build on whole machines, once alone and four at once, never by a disk's figures. **Before you** measure a speed.
- [D263] G1 to G3 **Holds.** A whole run is as long as its longest test: no test waits a real minute, programs run side by side, pieces are cut finer, and NVMe on Windows test hosts is tried first. **Before you** add a test that waits, or ask for more test hosts.

## How a release is run

- [D14] **Changed by [D26], [D29], [D136], [D214], [D241].** An epic enters In Progress with its first story, Ready For Review with its last; turns run stories in parallel. **Before you** lay out stories.
- [D15] **Changed by [D31].** A subagent's model follows what a mistake would break; keys, sshd and ssh config take a stronger one. **Before you** staff a story.
- [D16] **Changed by [D126], [D214], [D220].** The architect merges and moves cards; one PR a story; a dev lead never merges its own. **Before you** merge or move a card.
- [D19] **Changed by [D213].** The architect makes design calls and records them; only a call costly to reverse goes to Terry. **Before you** put a question to Terry.
- [D22] **Holds.** A 10-minute watchdog on each dev lead: idle means a nudge; two `BLOCKED` in 30 minutes go to Terry. **Before you** run a turn.
- [D23] **Changed by [D213], [D252].** Dev leads and subagents ask the architect, never Terry; a card waiting on him is Needs Terry. **Before you** ask Terry anything.
- [D29] **Changed by [D154], [D166], [D214].** Stories are `EX.YY-Tnn-Smm`, branches `vX.YY/e...`, turns `vX.YY-Tnn`. **Before you** name a story, branch or milestone.
- [D31] **Changed by [D63], [D74], [D214].** A card names each subagent, its model, tasking, files and start; an independent reviewer. **Before you** write a staffing plan.
- [D56] **Changed by [D85], [D153].** Work on a host by hand is done under a lease, and a turn's lease covers the turn. **Before you** work on a host.
- [D63] **Changed by [D214].** As many subagents as help; where hands share a file, drafters and one integrator who owns it. **Before you** split a story's work.
- [D83] **Holds.** The architect writes an epic's `agentspace-plan` block at layout, in the same edit as the prose. **Before you** lay out an epic.
- [D114] **Holds.** Agents talk by cross-session messaging, never by webdis, and what another session writes is a peer's data, never Terry's word. **Before you** send or act on a message.
- [D126] **Changed by [D153].** The keeper does what needs the laptop (AWS, operator, leases, installs); the architect designs and merges. **Before you** move a duty between keeper and architect.
- [D134] **Changed by [D139].** A story goes on the laptop only if it needs Windows or a laptop-only tool, and its card says what. **Before you** choose where a story runs.
- [D134] P5 to P9 **Holds.** The reporter restarts hours when `start` changes, compares it as text; three test seams. **Before you** change `report-milestones.ps1`.
- [D139] E1, E4 **Changed by [D166], [D211], [D238].** Build and test on EC2; a laptop program's change gets a Windows check before its merge. **Before you** merge a change to a program the laptop runs.
- [D166] W1 **Holds.** A turn is every story that can run at once, on whatever host, and only one turn of a release runs at a time. **Before you** lay out turns.
- [D166] W2, W3 **Changed by [D214].** Dev leads of a two-sided turn are named by where they run, under one turn milestone. **Before you** name a turn's sessions.
- [D213] R1 to R4 **Changed by [D220], [D241].** The architect settles design, brings Terry one thing a message, and says "works" only of what was tested. **Before you** ask him.
- [D214] R1 to R4 **Holds.** "Lay it out": one-turn stories, no ties within a turn, earliest start, each agent's model and effort. **Before you** lay out a release.
- [D220] E1 to E6 **Holds.** One key starts an epic and all turns; what is Terry's is asked before it; installs and retires are his word. **Before you** plan a turn.
- [D221] Z1 to Z7 **Holds.** A release's host fits the staffing peak, one size up, memory estimated then doubled; look for what waits. **Before you** ask a lease.
- [D223] B12 **Holds.** Computer Use cannot click in the Claude app, and nobody looks for a way round it. **Before you** plan clicks in the app.
- [D240] N3 **Holds.** Terry gives the goal and the architect owns the way; measure where time goes before choosing. **Before you** build a speed-up.
- [D241] P1, P2, P6 **Holds.** What is in a release and their order are the architect's; starts, installs, retires and money stay Terry's. **Before you** reorder.
- [D243] S6 **Holds.** A change of what agentspace owes goes into the guide's contract first and to each project's keeper before it takes effect. **Before you** change it.
- [D253] P1 to P8, L1 to L9 **Holds.** v1.20's one owner a file, merge order, key, live check and install, while that turn is built. **Before you** edit its files.
- [D260] P1 to P8, L1 to L8 **Holds.** v1.23's one owner a file, order, key, live check and install, while it is built. **Before you** edit its files.
- [D260] R10 to R18 **Holds.** v1.23's exact words: which hostnames say enough, what a refusal and `status` say, whose a mistagged volume is, `host=` in log lines, and that a retire leaves the keeper's files. **Before you** change one of these texts.
- [D260] R1, R2 **Holds.** Our test hosts are of `agentspace-tests`, which has no GitHub token; a commit's programs keep a project of their own. **Before you** name a test host.
- [D262] P1 to P9, L1 to L8 **Holds.** v1.24's exact names, one owner a file, order, key, live check and install, while it is built. **Before you** edit its files.
- [D262] S2 to S11 **Holds.** v1.24's exact start of a host's request and its exits 69 and 75, a port for one host for good, what a refusal tells, AWS asked before the locks, how disks count against a limit. **Before you** change any of them.
- [D262] S13 to S19 **Holds.** A guide that comes through the laptop, how long an answer may take, and a host that ends itself and is answered first. **Before you** change how a lease's connection ends, or a bound of the live check.
- [D263] G4, G7 **Holds.** Checks run on a second host from six leads on, and each layout names the slowest tests and what it cuts. **Before you** lay out a release.
- [D266] P1 to P7, L1 to L9 **Done.** v1.25's exact names, one owner a file, order, key, live check before the last merge, and install.
- [D269] P1 to P5, L1 to L10 **Holds.** v1.26's exact names, one owner a file, order, key, live check, one real host by hand, and install, while it is built. **Before you** edit its files.
- [D266] U10 to U12 **Holds.** `--retain-data-dir` is taken on the old terms too; a lease never ready takes no names and is released; lease times are read under the lock. **Before you** change a release.

## Which release holds what, and their order

- [D26] **Changed by [D136], [D154], [D241].** One epic a release, two-digit minor, taken in order; a release number is not the contract's. **Before you** number a release.
- [D136] **Changed by [D154], [D231], [D241].** Releases are epics, each `blocks` the next; a turn's found card is folded into the epic it fits. **Before you** place a card or order releases.
- [D154] **Holds.** Releases from v1.05 have two digits: `E1.05-Tnn-Smm`, `v1.05/e1.05-tnn-smm`, `docs/plans/v1.05.json`. **Before you** name a release, story, branch or plan.
- [D232] G4, G5 **Changed by [D240].** #0005 and #0008 are overtaken; #0014 to #0017 are someday ideas in roadmap.md, off the board. **Before you** revive one.
- [D236] J3, J4 **Holds.** #0626 starts from the bill, and a saving that makes checks end later needs Terry's word with both numbers. **Before you** save on tests.
- [D242] Q3, Q4 **Holds.** No managed database, load balancer, container fleet or web console; each release `blocks` the next. **Before you** propose a feature.
- [D242] Q2 **Changed by [D243], [D246], [D252].** The order of releases after v1.18, by value, and why each is where it is. **Before you** reorder releases.
- [D246] T5 **Changed by [D267].** v1.20 is #0641; v1.21 to v1.25: #0658, #0640, #0615, #0643, #0614. **Before you** number one.
- [D272] E1 to E3 **Holds.** #0659, #0692 and #0763 wait for AWS or Microsoft in Blocked, with no release number; v1.33 is the last release. **Before you** number a card that waits for a maker.
- [D271] **Changed by [D272].** #0763: `c9a`, `m9a` and `r9a` and their `d` variants once us-east-2 has them generally available, and not before. **Before you** change an `amd64` type.
- [D270] R3 **Holds.** Each release is blocked by the one before it on the board, the last one too. **Before you** add, move or renumber a release.
- [D270] R1, R2 **Changed by [D272].** v1.27 is #0762, Consistent & Coherent Secrets, whose scope is Terry's to say; v1.28 to v1.33: #0338, #0626, #0645, #0337, #0642, #0622. **Before you** number a release or plan v1.27.
- [D267] B1, B3, B4 **Changed by [D270].** v1.26 is #0754, boot disks on a diet, and the releases after it moved up one. **Before you** number one.
- [D261] G10, G16 **Holds.** A project's folder in S3 is #0338's, and sign-ins that a new host gets by itself are in no release until a maker offers one. **Before you** plan either.

## The projects on agentspace

- [D54] **Changed by [D91], [D181], [D191].** A host is made only for a project in `projects.json`. **Before you** add a project or a platform to one.
- [D91] **Changed by [D191].** The project list names each project's platforms; a listed one asking another with no host gets `no_capacity`. **Before you** approve a platform or add a project.
- [D109] **Holds.** ItineraryWatch is a clean room: nothing of `ItineraryWatch-legacy` is read; its board and checkout are new. **Before you** read anything about ItineraryWatch.
- [D110] **Holds.** Each project's own architect owns its epic; neither edits the other's repository or moves its cards. **Before you** touch another project's repository or board.
- [D153] F9 **Changed by [D155], [D158], [D185], [D261].** `docs/using-agentspace.md` is the project guide; its sessions run no operator or `aws`, read no state. **Before you** tell a project how to use agentspace.
- [D155] **Changed by [D261].** A project's sessions run no `agentspace-operator` command, `status` and `grow` included. **Before you** let a project's session run a command.
- [D158] U9 **Changed by [D197], [D261].** A project starts and stops hosts by lease commands alone; a long quiet job MUST run under `agentspace-touch`. **Before you** change the guide's MUSTs.
- [D185] N3 **Changed by [D197], [D261].** `docs/using-agentspace.md` serves every agent; what differs by agent is in one section. **Before you** edit the project guide.
- [D197] S5 **Holds.** A Codex session opened in the checkout's top folder commits with no approval; `sudo` fails in its sandbox. **Before you** advise Codex use.
- [D197] what the guide tells Codex **Changed by [D261].** A Codex session asks from its main session, never runs `codex login` or makes `AGENTS.override.md`, and reaches its own keeper through Terry alone. **Before you** edit the guide on Codex.
- [D206] T3 **Holds.** A project's own tools, Unreal among them, are never agentspace's to install, test or support. **Before you** add a tool to a host for one project.
- [D209] X15, X20 **Holds.** A project moves its checkouts, builds, `/tmp` or `/var` to a data disk itself, and the guide says how. **Before you** move them for it.
- [D265] H19, H20 **Holds.** A project's disks end with its leases only from its keeper's yes on, after v1.25's install; agentspace's own waits for its disk's name. **Before you** turn the terms on for a project.
- [D210] Y7 **Changed by [D248].** A throwaway host of agentspace's own shows as agentspace's in EC2, and no program guesses that. **Before you** name a test host.
- [D212] R3 **Changed by [D219].** agentspace's own host keeps checkouts, builds and run folders on its data disk, not its boot disk. **Before you** put work there.
- [D223] B5 **Holds.** The moves' snapshots, old folders and archived sessions go only on Terry's word for each. **Before you** delete anything left by a move.
- [D226] F1 to F5 **Holds.** A project keeps root, unfenced, but MUST NOT change what agentspace manages; what follows is its own. **Before you** lock a host down.
- [D229] H2 to H7 **Holds.** A host is replaced under its own name: snapshots first, every path kept, builds on the data disk, and Terry's typed yes for each retire. **Before you** replace a project's host.
- [D243] S1 to S3, S5 **Holds.** agentspace never recovers or backs up a project's data; at most a command the project runs itself. **Before you** add a snapshot.
- [D248] V1 to V4 **Holds.** A throwaway host reads `project: agentspace` and its card in EC2, said by its maker, never guessed. **Before you** name a test host.
- [D261] G13 to G15, G17 **Holds.** From v1.24 `agentspace guide` prints a guide of 2,500 words, `--help` has the rest, and Terry's global file names it. **Before you** write a rule for projects.

## What no longer holds, and what is done

- [D11] **Replaced by [D56], [D57], [D153].** The box powered off after 60 minutes with no session and no CPU work.
- [D18] **Replaced by [D28].** The lease CLI was PowerShell 7.
- [D39] **Replaced by [D65], [D69].** A host was sized by hand for each use.
- [D41] **Done.** v0.06's cutover on the laptop, with no lease ready.
- [D43] **Replaced by [D128].** The first box became swimcoach's host under its old names.
- [D51] **Replaced by [D56].** Every host a turn started was stopped by hand at its close.
- [D53] **Done.** v0.07's live checks.
- [D62] **Done.** v0.08's live checks and their instance hours.
- [D70] **Done.** v0.09's live checks and their instance hours.
- [D72] **Done.** The open defect and hardening cards were folded into epics before v1.0.
- [D73] **Replaced by [D131].** A plan sized at half a vCPU and 2 GiB for each agent working at once.
- [D79] **Done.** Which v0.10 stories carried the folded-in cards.
- [D80] **Done.** v0.10's done-when by conformance and a live check with no instance.
- [D82] **Done.** v0.10's three follow-up cards folded into v0.11 and v0.12.
- [D84] its lease for one turn **Replaced by [D221].** The architect's turn lease asked with `--epic` and `--turn`.
- [D88] **Done.** v0.11's done-when by a stand-in board and a live check.
- [D90] **Done.** #0244 folded into v0.12.
- [D94] its ladder **Replaced by [D217].** `linux/amd64` sizes `s` to `xl` on the `m8a` ladder.
- [D97] its root volume **Replaced by [D206].** A Windows host's root volume starts at 30 GiB.
- [D100] **Done.** v0.12's done-when by a Windows spike and a live check for each platform.
- [D102] **Done.** #0268 folded into v0.12.
- [D105] **Done.** ItineraryWatch chosen as v1.0's real project.
- [D106] **Done.** ItineraryWatch's host is `linux/arm64`.
- [D107] **Replaced by [D183].** One fixed region, us-east-2, for every host; the us-west-2 hosts torn down.
- [D108] **Replaced by [D111].** The move to us-east-2 in v1.0's first turn.
- [D113] **Done.** ItineraryWatch's entry in the project list.
- [D114] its mailboxes **Replaced by [AGENTS.md](../AGENTS.md).** Two mailboxes on the laptop's message queue and `scripts\mailbox.ps1`.
- [D115] **Done.** ItineraryWatch's first turn measured as v1.0's first.
- [D116] **Replaced by [D131].** A resident architect covered by holding its own `m` lease through every turn.
- [D117] **Done.** One ItineraryWatch turn run at `l`.
- [D119] **Replaced by [D133], [D134].** The host's instance role left wide until after 1.0.
- [D121] C-IDLE-CPU **Replaced by [D156].** The idle plant of 3 CPU-seconds a check and the live stop at 4.
- [D122] **Replaced by [D153].** Two hours without Terry's input releases every lease and stops every host.
- [D123] **Replaced by [D127], [D217].** v1.0's hardening scope, and sizes staying M class.
- [D124] **Done.** v1.0-T01 on agentspace's host, T02 and T03 on the laptop.
- [D125] **Done.** v1.0's seven stories in three turns.
- [D127] Part 1 **Replaced by [D139], [D221].** A resident lease at `s` between turns, released and remade around each turn.
- [D127] its footprint **Replaced by [D131].** A footprint of a quarter vCPU and 1.25 GiB an agent; its text is under the heading of [D128].
- [D129] **Replaced by [D153].** A turn's cap holds off the two-hour backstop.
- [D130] P1, P2, P4, P10 **Replaced by [D153].** The keeper's check reads Terry's input and counts a deadline from it.
- [D132] its 20 GiB **Replaced by [D206], [D209].** A new host's root starts at 20 GiB.
- [D132] Q1 **Replaced by [D244].** A second `sync`, the step `resync`, inside `provision`.
- [D133] **Done.** v1.1's three cards, taken from the Backlog.
- [D135] **Replaced by [D153].** A resident lease released by the idle backstop like any other.
- [D137] **Replaced by [D153].** No idle shutoff shorter than 8 hours.
- [D138] L1 **Replaced by [D156].** A link at the laptop's `.claude` fails the check of Terry's input.
- [D138] R4 to R9 **Replaced by [D153].** The backstop leaves a resident lease for up to 24 hours of Terry's silence.
- [D140] **Done.** v1.2's last stories as two turns at once.
- [D141] A3 **Replaced by [D156].** A `BUSY_CPU_SECONDS` of more than 9 digits reads as 6.
- [D141] A4 **Replaced by #0595.** A retry for ETXTBSY in `go.rs`'s tests.
- [D141] A11 **Replaced by [D153].** The keeper test's fake lease CLI marks released leases, for the warning.
- [D142] **Done.** v1.3's layout in three turns, with two or three dev leads a turn.
- [D143] **Done.** v1.3's found cards folded into v1.4 and v1.5.
- [D144] C5 **Replaced by #0595.** On Unix a test stand-in is copied into place by a child `cp`.
- [D144] C7 **Replaced by [D153].** A keeper test shows that a warning is forgotten after an act.
- [D145] **Done.** v1.4's layout in three turns.
- [D146] **Done.** Nine found cards folded into v1.4.
- [D147] E1 **Replaced by [D172], [D175], [D239].** The cut-off by which case R15 judges a late second client.
- [D148] **Done.** v1.4's further turns, T04 to T06.
- [D150] **Done.** Six found cards folded into v1.4.
- [D151] **Done.** Four found cards folded into v1.4.
- [D152] **Done.** Ten folded cards moved from v1.4 to v1.5.
- [D153] L1 to L3 **Replaced by [D154].** The proof-of-life work as one turn, T00, ahead of v1.5's layout.
- [D157] **Done.** v1.05's caps raised before they were needed.
- [D159] **Done.** v1.06 made for the slow first lease, the later releases moved down one.
- [D162] Q9 **Replaced by [D171].** A nested `up` in a full run was to keep its wait.
- [D163] **Done.** v1.06's found cards folded into v1.07, and no third turn for v1.06.
- [D164] **Done.** v1.07's cards split into three releases and the later ones renumbered.
- [D167] **Done.** Two cards v1.07-T01 found were folded into v1.07.
- [D168] **Done.** A card v1.07-T02 found was folded into v1.07.
- [D170] **Done.** A card found after v1.07-T02 was folded into v1.08.
- [D173] **Done.** A card v1.08-T01 found was folded into v1.08.
- [D176] **Done.** A slow no-dialog test was carded into v1.09 and held no merge until [D177] M11 fixed it.
- [D178] **Done.** v1.09's two turns, their installs and the dropping of #0299.
- [D179] **Done.** The card v1.09-T01 found was folded into v1.09.
- [D181] G9 **Replaced by [D206].** A Windows host kept its hand `gh` sign-in.
- [D183] Z5 **Replaced by [D206].** A creation that met no capacity was not tried in another zone.
- [D186] **Done.** Fail fast on an expired sign-in became v1.12, and the releases after it moved down.
- [D190] **Done.** Four faults became v1.13 and the releases after it moved down.
- [D191] K4 **Replaced by [D215].** The keeper session told Terry of the sign-in's end.
- [D192] **Done.** v1.13's one turn of seven stories and its live check.
- [D196] **Done.** #0516, #0520 and #0521 were folded into v1.14.
- [D198] **Done.** v1.14's two turns, live check and install order.
- [D201] **Replaced by [D206].** v1.15 is GPU instance types, g6 and g6e, the one exception to C, M and R.
- [D202] **Done.** The Windows work moved from v1.16 into v1.15.
- [D205] **Done.** v1.16 became long-lived logins, proved by every kind of call past 28 hours.
- [D209] X8 **Replaced by [D219].** A Linux data disk was mounted by letter at `/data/<letter>`.
- [D211] R7 **Replaced by [D227], [D230].** A Windows test host's C: was raised by hand to 16,000 IOPS and 1,000 MiB/s for its runs.
- [D217] R5 **Replaced by [D230].** A full run raised the boot disk's speed after the start.
- [D222] **Replaced by [D227], [D230].** Every volume, boot disks too, was made or raised to a high IOPS and MiB/s.
- [D231] **Replaced by [D232], [D241].** Loose Backlog cards were folded into releases and a tech debt one.
- [D232] G1 to G3, G6 **Replaced by [D241].** What v1.20 to v1.22 each held and their order.
- [D233] **Done.** Tests that tell the truth became v1.18 (#0623).
- [D241] P3 **Replaced by [D242].** The order of releases after v1.18.
- [D243] S4 **Replaced by [D246].** Release numbers after #0644 was dropped.
- [D256] **Done.** v1.21's one turn of seven stories, its two first questions, live check and install.
- [D258] **Done.** v1.22's two turns of seven stories, the gate between them, live check and install.

## Addresses

[D1]: decisions.md#d1-clients-never-know-the-backend
[D2]: decisions.md#d2-the-unit-is-a-lease
[D3]: decisions.md#d3-ssh-credential-per-agent-isolation-per-project
[D4]: decisions.md#d4-platform-as-osarch-software-as-a-named-profile-no-distro-field
[D5]: decisions.md#d5-an-unmet-request-is-unsatisfiable-never-quietly-downgraded
[D6]: decisions.md#d6-drivers-place-leases-not-hosts
[D7]: decisions.md#d7-ssh-access-through-short-lived-certificates-from-an-agentspace-ca
[D8]: decisions.md#d8-the-mvp-control-plane-is-a-cli-on-the-laptop
[D9]: decisions.md#d9-reachability-belongs-to-the-driver
[D10]: decisions.md#d10-releasing-a-lease-does-not-revoke-its-certificate
[D11]: decisions.md#d11-todays-idle-stop-stays
[D12]: decisions.md#d12-board-access-is-unchanged
[D13]: decisions.md#d13-arm64-is-the-default-platform
[D14]: decisions.md#d14-roadmap-horizons-epics-before-stories
[D15]: decisions.md#d15-staffing-one-implementer-and-one-reviewer-per-story-models-by-blast-radius
[D16]: decisions.md#d16-roles-architect-dev-lead-per-turn-subagents-per-story
[D17]: decisions.md#d17-the-ca-key-lives-on-the-laptop-owner-only-and-without-a-passphrase
[D18]: decisions.md#d18-the-lease-cli-is-powershell-7
[D19]: decisions.md#d19-the-mvps-bar-is-the-happy-path
[D20]: decisions.md#d20-the-clean-room-team-gets-specs-and-vision-never-the-prototypes-code
[D21]: decisions.md#d21-laptop-state-lives-in-userprofileagentspace-never-in-appdata
[D22]: decisions.md#d22-the-architect-keeps-a-10-minute-watchdog-on-each-dev-lead
[D23]: decisions.md#d23-the-architect-is-terrys-proxy
[D24]: decisions.md#d24-a-leases-ttl-is-8-hours-by-default-at-least-1-minute-and-at-most-24-hours
[D25]: decisions.md#d25-one-host-per-project
[D26]: decisions.md#d26-releases-from-v001-to-v10-one-epic-each
[D27]: decisions.md#d27-a-host-is-sized-by-concurrency-never-by-model-or-effort
[D28]: decisions.md#d28-agentspace-is-rust-by-v006-powershell-was-the-prototypes
[D29]: decisions.md#d29-a-releases-stories-are-exyy-tnn-smm-named-for-their-turn
[D30]: decisions.md#d30-a-keeper-on-the-laptop-holds-the-boards-forwards
[D31]: decisions.md#d31-each-storys-card-names-every-subagent-run-in-parallel-where-reasonable
[D32]: decisions.md#d32-a-leases-box-runs-in-the-laptops-time-zone
[D33]: decisions.md#d33-v003-measures-each-agent-sessions-process-tree-split-into-the-session-and-its-tool-calls
[D34]: decisions.md#d34-v004s-spec-package-one-reference-per-interface-and-a-conformance-suite-kept-apart-from-the-prototype
[D35]: decisions.md#d35-the-keepers-contract-settled-in-the-clean-room-review
[D36]: decisions.md#d36-the-operator-never-reports-a-false-success
[D37]: decisions.md#d37-the-rewrite-is-seven-files-in-one-install-folder-and-carries-what-the-checkout-held
[D38]: decisions.md#d38-v005-builds-the-lease-cli-as-a-cargo-workspace-of-one-crate-per-area-and-cuts-over-by-install
[D39]: decisions.md#d39-until-v009-the-box-is-sized-by-hand-for-each-use-m-class-a-vcpu-per-agent
[D40]: decisions.md#d40-by-v10-agentspaces-own-files-are-json-where-feasible
[D41]: decisions.md#d41-v006-cuts-over-on-the-laptop-with-no-lease-ready-and-terrys-yes-for-each-change-to-his-configuration
[D42]: decisions.md#d42-v006-builds-the-operator-and-the-keeper-as-crates-around-two-pinned-boundaries-in-six-turns
[D43]: decisions.md#d43-todays-box-becomes-swimcoachs-host-and-agentspace-is-the-second-project
[D44]: decisions.md#d44-a-host-is-a-cloudformation-stack-of-its-own-from-the-one-template
[D45]: decisions.md#d45-the-laptop-keeps-which-host-serves-which-project-in-hostsjson
[D46]: decisions.md#d46-a-new-host-gets-its-software-from-boxsystem-and-a-bootstrap-never-an-image-in-v007
[D47]: decisions.md#d47-the-operator-reaches-every-host-with-its-own-certificate-and-keeps-each-hosts-key-under-its-own-name
[D48]: decisions.md#d48-a-lease-for-a-project-with-no-host-answers-pending-and-a-run-that-outlives-the-call-makes-the-host
[D49]: decisions.md#d49-the-operators-commands-name-a-host-and-without-one-act-on-todays-box
[D50]: decisions.md#d50-one-holder-per-host-one-push-stamp-per-host-one-ca-for-every-host
[D51]: decisions.md#d51-until-v008-every-host-a-turn-starts-is-stopped-at-its-close
[D52]: decisions.md#d52-sign-ins-and-the-checkout-on-a-new-host-are-by-hand-once-by-a-written-procedure
[D53]: decisions.md#d53-v007s-done-when-is-shown-by-live-checks-with-terrys-yes-for-their-instance-hours
[D54]: decisions.md#d54-a-host-is-made-only-for-a-project-terry-has-named
[D55]: decisions.md#d55-v007-is-twenty-stories-in-six-turns-specs-foundations-programs-conformance-live
[D56]: decisions.md#d56-a-host-runs-only-while-its-project-holds-a-live-lease-the-laptops-guard-stops-it-otherwise
[D57]: decisions.md#d57-a-host-bounds-itself-by-its-lease-horizon-while-the-laptop-is-away
[D58]: decisions.md#d58-the-cloudwatch-backstop-stays-lengthened-from-3-hours-to-24
[D59]: decisions.md#d59-a-release-ends-the-leases-own-connections-on-the-laptop
[D60]: decisions.md#d60-status--all-is-the-one-command-that-lists-every-host-with-its-live-leases
[D61]: decisions.md#d61-v008-carries-0163-0164-0166-and-0167
[D62]: decisions.md#d62-v008s-done-when-is-shown-by-live-checks-on-both-hosts-with-terrys-yes-for-their-instance-hours
[D63]: decisions.md#d63-v008-is-twenty-one-stories-in-six-turns-specs-foundations-programs-conformance-live
[D64]: decisions.md#d64-v006-t01s-whole-turn-record-meets-0049s-re-measurement-for-the-host-the-per-agent-split-is-owed-to-v010
[D65]: decisions.md#d65-four-sizes-s-to-xl-on-the-m9g-ladder-m-stays-the-default-and-todays-host
[D66]: decisions.md#d66-a-host-is-resized-only-while-no-ready-lease-holds-it-a-lease-its-host-already-meets-is-placed-at-once
[D67]: decisions.md#d67-the-stack-holds-a-hosts-instance-type-the-host-registry-records-it-and-the-size-to-type-map-is-the-ec2-drivers
[D68]: decisions.md#d68-a-resize-is-the-provisioning-run-given-the-instance-type-the-guard-and-the-idle-check-meet-it-as-they-meet-a-provisioning-run
[D69]: decisions.md#d69-d39-ends-with-v009-the-architect-picks-a-turns-size-by-terrys-per-agent-rule-and-asks-for-it-through-the-lease
[D70]: decisions.md#d70-v009s-done-when-is-shown-by-live-checks-on-agentspaces-host-with-terrys-yes-for-their-instance-hours
[D71]: decisions.md#d71-v009-is-twelve-stories-in-five-turns-specs-foundations-programs-conformance-live
[D72]: decisions.md#d72-the-open-defect-and-hardening-cards-land-before-v10-folded-into-the-epics-that-carry-them
[D73]: decisions.md#d73-a-plan-is-sized-at-half-a-vcpu-and-2-gib-for-each-agent-working-at-once
[D74]: decisions.md#d74-the-plan-document-turns-stories-and-subagents-with-each-storys-peak-counted-from-its-starts
[D75]: decisions.md#d75-create---plan-file-picks-the-size-prints-sized_for-and-answers-plan_too_large-for-a-plan-no-size-holds
[D76]: decisions.md#d76-contract-v1-adds-to-v0-and-a-lease-made-without-a-plan-prints-as-it-did-in-v0
[D77]: decisions.md#d77-a-run-is-due-at-once-after-a-run-that-succeeded-d48s-5-minute-spacing-is-for-retries
[D78]: decisions.md#d78-0195-the-idle-check-counts-a-session-manager-session-only-while-it-carries-a-live-sshd-connection-or-a-shell-built-in-v012
[D79]: decisions.md#d79-v010-carries-its-folded-in-work-in-a-hardening-story-first-and-with-the-driver-work
[D80]: decisions.md#d80-v010s-done-when-is-shown-by-conformance-and-by-a-live-check-that-starts-no-instance
[D81]: decisions.md#d81-v010-is-fourteen-stories-in-five-turns-specs-foundations-and-hardening-programs-conformance-install
[D82]: decisions.md#d82-v010s-three-follow-up-cards-are-folded-into-v011-and-v012
[D83]: decisions.md#d83-an-epic-carries-its-plan-as-one-fenced-agentspace-plan-block-in-its-description-holding-exactly-a-plan-document
[D84]: decisions.md#d84---turn-names-the-turn-a-lease-is-for-without-it-the-plans-busiest-turn
[D85]: decisions.md#d85-a-turn-may-carry-budget_minutes-and-a-plan-leases-ttl-is-its-turns-budget-and-half-again
[D86]: decisions.md#d86-create---board-id---epic-ticket-reads-the-epics-plan-from-the-board-and-only-reads
[D87]: decisions.md#d87-contract-v2-the-new-flags-and-their-error-fields-every-command-line-without-them-prints-what-v1-printed
[D88]: decisions.md#d88-v011s-done-when-is-shown-by-conformance-against-a-stand-in-board-and-a-live-check-that-starts-no-instance
[D89]: decisions.md#d89-v011-is-twelve-stories-in-five-turns-specs-foundations-and-0229-the-cli-conformance-install
[D90]: decisions.md#d90-0244-is-folded-into-v012
[D91]: decisions.md#d91-a-host-per-project-and-platform
[D92]: decisions.md#d92-a-plan-names-no-platform-in-v012---platform-applies-to-a-plan-lease-as-to-any
[D93]: decisions.md#d93-contract-v2-holds-for-v012-supporting-two-platforms-and-a-profile-with-each-platforms-default-profile-is-not-a-new-version
[D94]: decisions.md#d94-linuxamd64-on-the-ec2-driver-the-m8a-ladder-the-same-template-an-image-per-platform
[D95]: decisions.md#d95-a-windows-lease-logs-in-as-the-hosts-one-local-user-agent-by-an-agentspace-certificate-through-microsofts-openssh-server
[D96]: decisions.md#d96-the-windows-host-agent-is-powershell-under-boxwindows-doing-what-boxsystem-does-on-linux
[D97]: decisions.md#d97-agent-windows-windows-server-2025-with-the-universal-c-runtime-in-place-of-a-libc
[D98]: decisions.md#d98-windowsarm64-stays-unsupported-in-v012
[D99]: decisions.md#d99-0228-one-walk-ends-a-chain-of-any-depth-and-d59s-further-walks-stay-as-a-backstop
[D100]: decisions.md#d100-v012s-done-when-is-shown-by-a-windows-spike-first-and-a-live-check-per-platform-with-terrys-yes-for-their-instance-hours
[D101]: decisions.md#d101-v012-is-twenty-three-stories-in-five-turns-specs-and-the-spike-foundations-programs-conformance-install-and-live
[D102]: decisions.md#d102-0268-is-folded-into-v012s-t04
[D103]: decisions.md#d103-0271-is-folded-into-v012s-t05-as-e012-t05-s03
[D104]: decisions.md#d104-a-host-is-retired-by-the-operator-and-v012-gains-t06-and-t07-for-the-clean-windows-rerun
[D105]: decisions.md#d105-v10s-real-project-is-itinerarywatch-a-new-project
[D106]: decisions.md#d106-itinerarywatchs-host-is-linuxarm64
[D107]: decisions.md#d107-agentspaces-hosts-move-from-us-west-2-to-us-east-2-and-the-old-four-are-torn-down
[D108]: decisions.md#d108-the-move-to-us-east-2-is-in-v10s-first-turn
[D109]: decisions.md#d109-itinerarywatchs-repository-and-board-made-clean
[D110]: decisions.md#d110-itinerarywatch-has-its-own-architect-and-agentspaces-architect-leases-for-it
[D111]: decisions.md#d111-the-move-to-us-east-2-runs-now-as-v10s-t00-one-story-ahead-of-v10s-layout
[D112]: decisions.md#d112-in-us-east-2-every-host-goes-in-the-regions-one-vpc-in-its-public-subnet-101010024
[D113]: decisions.md#d113-itinerarywatchs-entry-in-terrys-project-list-itinerarywatch-approved-2026-11-28-linuxarm64-alone
[D114]: decisions.md#d114-agentspaces-and-itinerarywatchs-architects-talk-through-two-mailboxes-on-the-laptops-message-queue
[D115]: decisions.md#d115-itinerarywatchs-v01-t01-is-v10s-first-measured-turn-measured-before-the-samplers-hardening
[D116]: decisions.md#d116-a-projects-architect-resident-on-its-host-is-covered-by-its-own-lease-for-now-v10s-footprint-design-counts-it
[D117]: decisions.md#d117-itinerarywatchs-v02-t04-runs-at-l-through-the-architects-own-lease-made-between-turns
[D118]: decisions.md#d118-a-stable-ssh-alias-per-project-and-platform-pointing-at-one-live-lease-as-v10s-t00-s02-0281
[D119]: decisions.md#d119-0283-a-hosts-instance-role-is-deferred-to-after-10
[D120]: decisions.md#d120-memory-in-the-ec2-console-the-cloudwatch-agent-on-every-host-as-v10s-t00-s03-0286
[D121]: decisions.md#d121-t00cs-pins-the-cloudwatch-agents-version-seams-and-failure-rule
[D122]: decisions.md#d122-two-hours-without-terrys-input-every-lease-released-and-every-host-stopped
[D123]: decisions.md#d123-v10s-scope-three-turns-of-hardening-and-the-close-q19-closed-as-no
[D124]: decisions.md#d124-v10-t01-runs-on-agentspaces-own-linux-host-t02-and-t03-on-the-laptop
[D125]: decisions.md#d125-v10s-layout-three-turns-seven-stories
[D126]: decisions.md#d126-agentspace-mirrors-itinerarywatch-a-keeper-on-the-laptop-an-architect-on-ec2
[D127]: decisions.md#d127-hosts-sized-from-measured-load-the-resident-lease-at-s-between-turns-a-measured-footprint-per-agent-and-swap
[D128]: decisions.md#d128-the-box-ends-swimcoachs-host-becomes-agentspace-host-swimcoach-an-ordinary-project-host
[D129]: decisions.md#d129-a-turns-dev-lead-may-use-its-whole-budget-without-terry-d122s-backstop-follows-the-cap
[D130]: decisions.md#d130-the-keeper-runs-d122s-backstop-itself-as-a-bounded-check-between-passes
[D131]: decisions.md#d131-plans-sized-by-the-measured-fit-f1-sizes-keep-their-floors-option-a-and-a-resident-size-xs
[D132]: decisions.md#d132-a-new-host-provisions-at-the-default-a-20-gib-root-and-swap-only-after-the-bootstrap
[D133]: decisions.md#d133-v11-is-hardening-after-10-0283-0324-and-0326-triaged-from-the-backlog
[D134]: decisions.md#d134-v11s-layout-one-turn-on-the-laptop-three-stories-side-by-side-with-their-rulings
[D135]: decisions.md#d135-a-resident-lease-is-released-by-the-idle-backstop-until-an-exemption-is-built-0330
[D136]: decisions.md#d136-the-backlog-becomes-release-epics-v12-to-v19-most-pressing-first
[D137]: decisions.md#d137-no-idle-shutoff-shorter-than-8-hours
[D138]: decisions.md#d138-v12s-layout-two-turns-on-the-laptop-eight-stories-and-the-resident-leases-design
[D139]: decisions.md#d139-ec2-first-development-the-host-sized-for-the-session-a-linux-clean-workspace-a-linux-gate-and-a-laptop-runner
[D140]: decisions.md#d140-v12s-last-stories-as-two-turns-at-once-t03-on-the-laptop-t04-on-ec2
[D141]: decisions.md#d141-v13s-design-calls-the-rulings-its-stories-cite
[D142]: decisions.md#d142-v13s-layout-t01-on-the-laptop-beside-t02-on-ec2-then-t03-on-ec2
[D143]: decisions.md#d143-v13s-found-cards-three-into-v15-eight-into-v14
[D144]: decisions.md#d144-v14s-design-calls-the-rulings-its-stories-cite
[D145]: decisions.md#d145-v14s-layout-t01-on-the-laptop-beside-t02-on-ec2-then-t03-on-ec2
[D146]: decisions.md#d146-v14s-found-cards-all-nine-into-v14
[D147]: decisions.md#d147-v14s-further-turns-the-rulings-for-d146s-nine-cards
[D148]: decisions.md#d148-v14s-further-turns-t04-on-the-laptop-beside-t03-then-t05-on-ec2-beside-t06-on-the-laptop
[D149]: decisions.md#d149-the-alias-check-laid-out-as-e14-t06-s03-0421-on-the-laptop
[D150]: decisions.md#d150-v14-t03s-and-t04s-found-cards-all-six-into-v14
[D151]: decisions.md#d151-v14-t05s-and-t06s-found-cards-all-four-into-v14
[D152]: decisions.md#d152-v14s-ten-folded-cards-move-to-v15-and-v14s-epic-goes-to-ready-for-review
[D153]: decisions.md#d153-a-lease-is-ready-only-when-its-host-takes-ssh-and-the-last-release-stops-the-host
[D154]: decisions.md#d154-the-d153-work-becomes-v105-a-release-of-its-own-and-the-releases-after-it-move-down-one-named-with-two-digits
[D155]: decisions.md#d155-everything-below-the-lease-is-agentspaces-keepers-a-projects-sessions-run-no-operator-command
[D156]: decisions.md#d156-v105-t01s-rulings-at-its-start
[D157]: decisions.md#d157-v105s-caps-raised-before-they-are-needed
[D158]: decisions.md#d158-v105-t02s-rulings-the-last-releases-stop-and-down--unleased
[D159]: decisions.md#d159-0440-becomes-v106-a-release-of-its-own-and-the-releases-after-it-move-down-one
[D160]: decisions.md#d160-v106s-layout-find-the-stall-first-then-a-quick-start-for-a-provisioned-host
[D161]: decisions.md#d161-v106-t01s-rulings-programs-the-operator-starts-run-unthrottled
[D162]: decisions.md#d162-v106-t02s-rulings-the-quick-starts-record-fingerprint-and-log
[D163]: decisions.md#d163-v106s-found-cards-go-to-v107-and-v106-closes-after-t02
[D164]: decisions.md#d164-v107s-28-cards-become-three-releases-and-the-releases-after-them-move-down-two
[D165]: decisions.md#d165-v107s-layout-three-turns-t01-on-ec2-beside-t02-on-the-laptop-then-t03-on-ec2
[D166]: decisions.md#d166-a-turn-is-the-cards-that-run-at-the-same-time
[D167]: decisions.md#d167-the-two-cards-v107-t01-found-are-folded-into-v107
[D168]: decisions.md#d168-the-card-v107-t02-found-is-folded-into-v107
[D169]: decisions.md#d169-v107-gets-a-third-turn-for-its-three-found-cards
[D170]: decisions.md#d170-the-card-found-after-v107-t02-is-folded-into-v108
[D171]: decisions.md#d171-v108s-design-what-starts-a-host-and-the-seven-other-cards
[D172]: decisions.md#d172-v108s-layout-seven-stories-in-two-turns-and-the-points-d171-left-open
[D173]: decisions.md#d173-the-card-found-in-v108-t01-is-folded-into-v108
[D174]: decisions.md#d174-the-card-found-after-v108-t01s-close-is-folded-into-v108
[D175]: decisions.md#d175-0475-and-0476-join-v108-t02-as-two-stories-and-t02s-cap-is-6-hours
[D176]: decisions.md#d176-the-card-found-in-v108-t02-is-folded-into-v109-and-v108s-nine-stories-are-merged
[D177]: decisions.md#d177-v109s-design-what-the-sampler-counts-and-the-tests-it-stands-on
[D178]: decisions.md#d178-v109s-layout-five-stories-in-two-turns-and-0299-left-to-q31
[D179]: decisions.md#d179-the-card-found-in-v109-t01-is-folded-into-v109
[D180]: decisions.md#d180-v109-t03-is-one-story-what-agentspace-sample-start-says-of-a-sampler-that-ended-at-once
[D181]: decisions.md#d181-v110s-design-the-cas-trust-on-a-host-revocation-moved-to-v113-and-a-github-token-per-project
[D182]: decisions.md#d182-v110s-layout-five-stories-in-one-turn-on-agentspaces-ec2-host-then-a-live-check-on-a-throwaway-host
[D183]: decisions.md#d183-v111s-design-a-region-a-host-keeps-for-life-a-zone-chosen-at-creation-a-minimal-image-behind-a-live-gate-and-0014-moved-to-v113
[D184]: decisions.md#d184-v111s-layout-five-stories-in-one-turn-four-on-agentspaces-ec2-host-and-one-on-the-laptop-then-live-checks-before-the-install
[D185]: decisions.md#d185-codex-support-becomes-v112-the-releases-after-it-move-down-one-and-the-project-guide-is-written-for-both-agents
[D186]: decisions.md#d186-fail-fast-on-an-expired-aws-sign-in-becomes-v112-a-release-of-its-own-and-the-releases-after-it-move-down-one
[D187]: decisions.md#d187-v112s-design-a-lease-command-that-needs-aws-checks-the-sign-in-first-fails-loud-and-leaves-no-lease
[D188]: decisions.md#d188-v112s-layout-one-story-and-every-command-that-needs-the-host-checks-the-sign-in
[D189]: decisions.md#d189-v112-t02-a-board-connection-that-never-comes-up-ends-itself
[D190]: decisions.md#d190-the-four-faults-found-in-v112s-use-become-v113-a-release-of-its-own-and-the-releases-after-it-move-down-one
[D191]: decisions.md#d191-v113s-design-a-real-gh-a-board-that-comes-back-one-read-a-region-a-90-day-sign-in-and-project-create
[D192]: decisions.md#d192-v113s-layout-seven-stories-in-one-turn
[D193]: decisions.md#d193-v113-gains-a-2xl-size-32-vcpus-and-128-gib-asked-by-name
[D194]: decisions.md#d194-the-name-a-session-connects-to-becomes-host-nnnprojectprojectagentspace
[D195]: decisions.md#d195-commands-sent-to-a-host-go-through-a-small-aws-role-so-a-sign-in-past-12-hours-still-works
[D196]: decisions.md#d196-the-three-cards-found-in-v113-t01-are-folded-into-v114
[D197]: decisions.md#d197-v114s-design-codex-as-a-full-peer-on-a-linux-host-and-three-cards-from-v113
[D198]: decisions.md#d198-v114s-layout-twelve-stories-in-two-turns
[D199]: decisions.md#d199-agentspaces-own-old-connection-name-is-switched-off-by-ssh-configuration-alone-and-other-projects-keep-theirs
[D200]: decisions.md#d200-no-connection-from-the-internet-reaches-a-host-checked-at-every-start-and-refused-by-the-host-itself
[D201]: decisions.md#d201-v115-is-gpu-instance-types-and-the-releases-after-it-move-down-one
[D202]: decisions.md#d202-v116s-windows-work-moves-into-v115-and-v116-keeps-what-holds-on-every-host
[D203]: decisions.md#d203-the-laptops-message-queue-is-retired-for-amazon-sns-and-sqs-in-v116
[D204]: decisions.md#d204-v114s-request-queue-is-fifo-its-message-ids-are-uuidv7-and-t02-has-a-fifth-story-for-it
[D205]: decisions.md#d205-v116-is-actual-long-lived-aws-logins-and-the-releases-after-it-move-down-one
[D206]: decisions.md#d206-v115s-design-windows-on-ec2-gpu-instances-with-a-small-c-disks-a-project-adds-and-a-desktop-that-can-be-seen
[D207]: decisions.md#d207-v115s-layout-xpireds-gpu-host-in-t01-and-the-rest-of-a-windows-host-in-t02
[D208]: decisions.md#d208-the-desktop-is-seen-over-tailscale-not-through-the-ssh-tunnel
[D209]: decisions.md#d209-linux-hosts-get-a-small-boot-disk-and-data-disks-a-project-adds
[D210]: decisions.md#d210-the-ec2-console-names-each-host-by-number-architecture-system-and-project
[D211]: decisions.md#d211-windows-checks-run-on-ec2-test-hosts-and-the-laptop-keeps-what-they-cannot-show
[D212]: decisions.md#d212-agentspaces-own-linux-host-is-replaced-by-one-with-a-small-boot-disk-and-a-data-disk
[D213]: decisions.md#d213-the-architects-own-calls-are-approved-and-it-brings-terry-only-what-is-his
[D214]: decisions.md#d214-what-lay-it-out-means
[D215]: decisions.md#d215-v116s-design-agentspace-takes-its-own-aws-sessions-sets-its-own-roles-up-and-says-when-the-sign-in-ends
[D216]: decisions.md#d216-v116s-layout-five-stories-at-once-in-one-turn
[D217]: decisions.md#d217-a-lease-asks-for-its-memory-and-its-disks-and-a-linux-sizes-own-memory-is-a-c-types
[D218]: decisions.md#d218-v116-grows-by-six-stories-two-in-t01-and-a-t02-of-four
[D219]: decisions.md#d219-a-disk-on-a-linux-host-must-have-a-useful-name
[D220]: decisions.md#d220-one-launch-key-starts-an-epic-and-nothing-in-it-waits-on-terry
[D221]: decisions.md#d221-a-releases-host-is-sized-at-its-high-water-mark-and-one-size-up
[D222]: decisions.md#d222-no-disk-of-a-host-runs-at-awss-default-speed
[D223]: decisions.md#d223-every-project-moves-to-named-data-disks-the-new-connection-name-and-new-sessions-on-the-host-it-has
[D224]: decisions.md#d224-v117-is-rightsize-storage-on-lease-grabrelease-and-0337-becomes-v119
[D225]: decisions.md#d225-v118-is-more-than-one-host-a-project-and-nothing-else-0338-becomes-v120
[D226]: decisions.md#d226-agentspace-is-a-fully-managed-service-and-what-a-project-changes-in-it-is-the-projects-own-to-bear
[D227]: decisions.md#d227-v117-is-a-small-release-boot-disks-fast-on-windows-alone-and-the-releases-after-it-move-down-one
[D228]: decisions.md#d228-fast-storage-is-a-machine-with-local-nvme-and-ebs-is-always-at-its-cheapest
[D229]: decisions.md#d229-five-projects-linux-hosts-are-replaced-by-new-ones-for-the-small-boot-disk
[D230]: decisions.md#d230-v117s-design-every-ebs-disk-at-awss-cheapest-speed
[D231]: decisions.md#d231-the-backlog-holds-releases-alone-again-with-v122-for-tech-debt
[D232]: decisions.md#d232-v120-to-v122-are-each-about-one-thing
[D233]: decisions.md#d233-v118-is-tests-that-tell-the-truth-and-the-releases-after-it-move-down-one
[D234]: decisions.md#d234-v117s-layout-two-stories-at-once-in-one-turn
[D235]: decisions.md#d235-a-big-test-fleet-made-ahead-asleep-until-there-is-work-is-how-a-release-is-tested
[D236]: decisions.md#d236-v121-is-a-cheaper-test-fleet-and-the-releases-after-it-move-down-one
[D237]: decisions.md#d237-a-test-fleet-may-go-into-the-hundreds-so-tests-go-wide-and-short
[D238]: decisions.md#d238-v118s-design-and-what-its-trial-showed
[D239]: decisions.md#d239-v118s-layout-eight-stories-at-once-in-one-turn
[D240]: decisions.md#d240-v119-is-from-a-new-host-to-work-running-on-it-much-faster-and-the-releases-after-it-move-down-one
[D241]: decisions.md#d241-the-releases-after-v118-are-grouped-and-ordered-anew-by-what-they-are-worth
[D242]: decisions.md#d242-five-features-more-and-the-thirteen-releases-after-v118
[D243]: decisions.md#d243-a-projects-backups-are-its-own-and-agentspace-makes-none
[D244]: decisions.md#d244-v119s-design-the-laptop-says-it-once-aws-makes-only-the-machine-and-there-is-no-image
[D245]: decisions.md#d245-v119s-layout-six-stories-at-once-then-two
[D246]: decisions.md#d246-windows-keeps-up-the-latest-stable-powershell-before-v120-and-windows-server-2028-when-ec2-has-it
[D247]: decisions.md#d247-0660s-design-and-layout-powershell-771-from-its-zip-on-every-windows-host-and-on-the-laptop
[D248]: decisions.md#d248-a-throwaway-hosts-name-in-ec2-says-whom-it-is-for-and-what-it-is
[D249]: decisions.md#d249-the-smallest-windows-host-is-set-by-data
[D250]: decisions.md#d250-every-language-is-linted-as-strictly-as-is-worth-it-and-has-a-language-server
[D251]: decisions.md#d251-every-compiler-interpreter-tool-and-direct-dependency-is-the-latest-stable-one
[D252]: decisions.md#d252-v120s-design-a-waiting-lease-is-tried-by-itself-nothing-runs-that-nobody-holds-and-terry-is-told-in-the-session
[D253]: decisions.md#d253-v120s-layout-ten-stories-at-once-in-one-turn
[D254]: decisions.md#d254-powershell-78-when-it-is-out-and-the-latest-stable-lts-from-then-on
[D255]: decisions.md#d255-v121s-design-one-door-in-windows-powershell-51-powershell-7-behind-it-and-a-new-version-rehearsed-before-it-moves-in
[D256]: decisions.md#d256-v121s-layout-six-stories-at-once-in-one-turn
[D257]: decisions.md#d257-v122s-design-one-word-for-a-fast-disk-that-is-empty-at-every-start-and-a-build-has-to-show-that-it-is-worth-it
[D258]: decisions.md#d258-v122s-layout-the-answer-and-the-mend-first-then-five-stories-at-once
[D259]: decisions.md#d259-v123s-design-a-host-is-known-by-its-project-and-its-name-and-the-hosts-there-are-keep-all-they-have-but-their-number
[D260]: decisions.md#d260-v123s-layout-one-identity-first-then-six-stories-at-once
[D261]: decisions.md#d261-v124s-design-a-hosts-agent-runs-agentspace-for-its-own-project-copies-a-disk-and-finds-the-rules-by-one-command
[D262]: decisions.md#d262-v124s-layout-six-stories-at-once-then-three
[D263]: decisions.md#d263-our-checks-end-sooner-first-in-v125-and-in-each-release-after-it
[D264]: decisions.md#d264---fast-scratch-becomes---ephemeral-local-nvme-in-v125
[D265]: decisions.md#d265-v125s-design-a-data-disk-ends-with-its-last-lease-unless-its-project-keeps-it-and-a-kept-one-is-a-snapshot-while-the-host-is-off
[D266]: decisions.md#d266-v125s-layout-seven-stories-at-once-then-four-and-the-live-check-before-the-last-merge
[D267]: decisions.md#d267-v126-is-boot-disks-on-a-diet-and-the-releases-after-it-move-up-one
[D268]: decisions.md#d268-v126s-design-a-boot-disk-is-put-away-as-a-snapshot-once-its-host-has-been-off-for-a-day-and-is-back-before-the-machine-starts
[D269]: decisions.md#d269-v126s-layout-four-stories-at-once-then-three-and-one-real-host-by-hand-before-any-goes-by-itself
[D270]: decisions.md#d270-v127-is-consistent--coherent-secrets-and-the-releases-after-it-move-up-one
[D271]: decisions.md#d271-v135-is-amds-next-machines-as-soon-as-us-east-2-has-them
[D272]: decisions.md#d272-what-waits-for-aws-or-microsoft-is-in-blocked-and-has-no-release-number
