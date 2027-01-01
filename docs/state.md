# agentspace laptop state, reference v0

RFC 2119 keywords; the capitals are load-bearing.

**The reference for every file and folder agentspace keeps on the caller's machine: where each one
is, its format, its access rules, who writes it, who reads it, and when it is removed.** It is
written so that the files can be read and written without reading any of agentspace's code (D20,
D34), and so that a lease made by the prototype can be renewed and released by the rewrite, and
the reverse (#0054). The reasoning behind each rule is in [decisions.md](decisions.md), cited as
`D<n>`.

**What it does not hold (D34).** Each of these facts has its own reference, and this page cites it
rather than restating it:
- **The lease CLI's commands, fields, states, errors and exit codes, and what a caller is promised
  about a lease's credential:** [lease-api.md](lease-api.md), in particular
  [The credential](lease-api.md#the-credential) and
  [Concurrency and atomicity](lease-api.md#concurrency-and-atomicity).
- **The operator's commands, their messages, the ProxyCommand and the token push:**
  [operator.md](operator.md).
- **The boundary between the lease CLI and a backend:** [driver.md](driver.md).
- **What the keeper does with its files, its log lines and its locks:** keeper.md, at
  [Log lines](keeper.md#log-lines), [Locks](keeper.md#locks) and
  [Starting a holder](keeper.md#starting-a-holder).
- **When the driver starts a provisioning run, what the run does, and which host an operator
  command acts on:** [driver.md](driver.md) and [operator.md](operator.md) (D48, D49). This page
  owns the files they read and write.
- **What the guard does with its files, and each line it logs:** [operator.md](operator.md#guard)
  (D56, D57). When the keeper starts it, and what the keeper does with its lock, is keeper.md's, at
  [Starting the guard](keeper.md#starting-the-guard) and
  [guard.lock: tried, never held](keeper.md#guardlock-tried-never-held). This page owns the files, and the definition of a live lease, a
  lease's end and the horizon.

**A host per project (v0.07, D43 to D55).** Each project's leases are placed on its own host. The
box, v0.07's one instance, was swimcoach's host and keeps every file and every byte v0.06 gave it
(D43) while a registry written before v1.0-T04 holds its record; from v1.0-T04 swimcoach's host is
an ordinary one, `agentspace-host-swimcoach` (D128); every other host adds the files of [The host registry](#the-host-registry),
[The project list](#the-project-list), [A host's folder](#a-hosts-folder),
[Agentspace's host keys](#agentspaces-host-keys),
[A lease alias for a host](#a-lease-alias-for-a-host) and
[Another host's holder](#another-hosts-holder). Every name here is D55's. The rulings this page
cites as "architect, 2026-11-20, for v0.07-T01" are the facts D43 to D55 left open, as the
architect ruled on them for v0.07's first turn.

**The guard (v0.08, D56 to D63).** A program of the operator stops each host that no live lease
explains. [The guard's files](#the-guards-files) include its log, lock and boot disk timers. The words it
uses for a project's leases are defined once, in
[Live leases and the lease horizon](#live-leases-and-the-lease-horizon). Every name there is D63's.
**The architect ruled on the dev lead's pins P1 to P4, P10 to P12 and P16 for v0.08-T01 on
2026-11-21, and those facts are cited as "architect, 2026-11-21, for v0.08-T01".** The choices
this page's drafter made in those two sections, and in the changes made for the guard to the
sections around them, where D56 to D63 left the point open, were ruled the same day by pin P18,
and are cited the same way with it. **The release log ([The release log](#the-release-log)),
which D59 and D63 call for and the dev lead's pin P16 settles, is cited the same way.**

**Size classes (v0.09, D64 to D71).** A lease names a size, a minimum of vCPUs and memory (D65),
and the EC2 driver maps it to one instance type ([driver.md, Sizes and instance
types](driver.md#sizes-and-instance-types)).
This page owns one new fact for it: the host registry's record member `instance_type`, the
instance type EC2 last reported for that machine ([The instance type](#the-instance-type)),
and with it the rule that `stack-parameters.json`'s `InstanceType` is no longer read
([Files in the checkout](#files-in-the-checkout)). Every name is D71's. **A record's `size` is any size name in its
normalized form, so `4xl`, from v1.15 (D206 G4d), changes nothing in the file's
form, and an older program reads a record that holds it** ([operator.md, A lease of size `4xl`, and an older
build](operator.md#a-lease-of-size-4xl-and-an-older-build)). **Where D64 to D71 left a
point open, the architect ruled it on the dev lead's pins for v0.09's specs, and each ruling is
cited "architect, 2026-11-23, for v0.09-T01, pin Pn" where it stands.** E0.09-T01-S02 (#0198)
marked the choices it made that no decision or pin settled "architect's to confirm"; the
architect ruled every one of them, and each is now cited by its pin, so no fact on this page
carries that mark.

**Plan-sized leases and a run's success (v0.10, D73 to D81).** A lease created with a plan (D74,
D75) keeps two more members in its record, `sized_for` and the plan itself
([What a plan lease adds](#what-a-plan-lease-adds)). The host registry's record gains
`last_success_at`, which tells a run that succeeded from one that did not, so that the next run is
due at once after a success (D77; [The last success](#the-last-success)). Every name is D81's.
**Where D73 to D81 left a point open, the architect ruled it on the dev lead's pins for v0.10's
specs, and each ruling is cited "architect, 2026-11-24, for v0.10-T01, pin Pn" where it stands.**

**Board plans and the ProxyCommand's refusal (v0.11, D83 to D89).** A lease created with
`--board` and `--epic` keeps three more members in its record: `sized_for` and the plan, as a
`--plan` lease does, and `plan_source`, which says where the plan was read from
([What a plan lease adds](#what-a-plan-lease-adds)). The ProxyCommand finds a lease alias's record
in any state, and refuses a lease that is not `ready` (#0229;
[Which host a connection reaches](#which-host-a-connection-reaches)). **Where D83 to D89 left a
point open, the architect ruled it on the dev lead's pins for v0.11's specs, and each ruling is
cited "architect, 2026-11-25, for v0.11-T01, pin Pn" where it stands.**

**Several hosts on one platform (v1.23, D259).** A lease names exactly one host. See
[A host's platform and names](#a-hosts-platform-and-names) for the names assigned to old records.
A program before v1.23 refuses a lease or a host record with `host`. The programs MUST be installed
together and an older build MUST NOT be installed while either file contains that member.

**A host per project and platform (v0.12 through v1.22, D91 to D101).** A project could hold one host for each
platform agentspace supports, `linux/arm64`, `linux/amd64` and `windows/amd64` (D91, D98), and a
host is keyed by its project and its platform. The host registry's record gains `platform`, the
project list's entry gains `platforms`, the keeper's holder record gains `platform`, and every
name of a host of a platform other than `linux/arm64` carries its platform, as
[A host's platform and names](#a-hosts-platform-and-names) says. **Every `linux/arm64` name, path,
byte and rule stays as v0.11 left it** (D91). The driver writes a lease's user `ubuntu` on both
Linux platforms and `agent` on `windows/amd64` (D95), under the lease state file's pattern as it
was. Every name is D91's and D101's. **Where D91 to D101 left a point open, the architect ruled it
on the dev lead's pins for v0.12's specs, and each ruling is cited "architect, 2026-11-26, for
v0.12-T01, pin Pn" where it stands.**

**A stable alias per host (D118, #0281, D259 H6).** The lease CLI and a provisioning run keep
one more file in `agentspace.d` for each host with a `ready` lease. The file is a copy of one
of that host's lease alias files and keeps its name as leases come and go
([A project's stable alias](#a-projects-stable-alias)). No lease record, output or schema changes
for it (D118). Every reader of `agentspace.d` tells it apart by its owner mark (the architect's
rulings P1 and P2 for v1.0-T00b). **Where D118 and those rulings left a point open, the architect
ruled it on the spec writer's pins (P11 and P12 for v1.0-T00b), and each ruling is cited
"architect, 2026-11-29, for v1.0-T00b, pin S-x (P11)" where it stands**, so no fact of that
section carries the mark "architect's to confirm".

**A resident lease (v1.2, D138 R2, #0352).** A lease created with `create --resident` keeps one
more member in its record, `"resident": true`, which its lease document prints too, and a lease
made without it has none ([What a resident lease adds](#what-a-resident-lease-adds)). **Where
D138 and D139 E2 left a point open, the architect ruled it on the dev lead's pins for v1.2-T04,
and each ruling is cited "architect, 2026-12-05, for v1.2-T04, pin Pn" where it stands.**

**A recorded touch (v1.05, D153 F11, D156 T10, #0432).** A record MAY keep one more member,
`touched_at`, the time its lease last proved life from the laptop, which no output prints
([What a recorded touch adds](#what-a-recorded-touch-adds)).

**A GPU lease (v1.15, D206 G2, #0544).** A lease created with `create --gpu` keeps one more member in its
record, `gpu`, which its lease document prints too ([What a GPU lease adds](#what-a-gpu-lease-adds)).

**A class lease (v1.15, D206 G4c, #0574).** A lease created with `create --class` keeps one more member in the
same way, `class` ([What a class lease adds](#what-a-class-lease-adds)).

**A lease with a label (v1.15, D210 Y9, #0586).** A lease created with `create --label`, of any kind, keeps one more
member in the same way, `label` ([What a label adds](#what-a-label-adds)). **From v1.20 (D248, #0664) one created with
`create --for` keeps `for`** ([What `for` adds](#what-for-adds)).

**A lease with fast scratch (v1.22, D257, #0710).** Only a lease created with `--ephemeral-local-nvme` keeps
[`fast_scratch`](#what-fast-scratch-adds), including one that could not be placed.

**A lease with memory or disks (v1.16, D217, D219, #0606).** A lease created with `create --memory`, `create --disk` or,
from #0608, a plan keeps one or two more members in the same way, `memory_gib` and `disks`
([What a lease's memory and disks add](#what-a-leases-memory-and-disks-add)).

**A project list that agentspace writes (v1.13, D191 P1 to P7, #0510).** `agentspace project create`
adds an entry to the project list, which until then a person alone wrote. Its form does not change
([The project list](#the-project-list)).

**The name a session connects to (v1.23, D259 H4 to H6).** A session SHOULD use
`<project>-<hostname>.<project>.project.agentspace`. The platform's original host also
keeps its numbered name from v1.13 when known. The file name keeps working on every host
([A project's stable alias](#a-projects-stable-alias)). Where D194 left a point open, the architect
ruled it on 2026-12-24, and each ruling is cited "D194 Y1" to "D194 Y4" where it stands.

**Defects carried in.** #0041's second and third points (a record without its driver; the order
of renew's and release's writes) are carried into this page as requirements on behavior (D28,
D34), where they touch the files; the rest of #0041, and #0029, are
[lease-api.md](lease-api.md#hardening-carried-in)'s.
[Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)
lists every requirement here that the prototype misses.

**Status (E0.06-T06-S01, 2026-11-20): the prototype was removed from the repository.** Every note
on this page that names the prototype, and every sentence that compares a rule with its behavior,
is history: it says where a requirement came from, or what the rewrite replaced. None tells a
reader to run the prototype, and none binds a program that is built now. What binds is the rule
each note stands beside. The two programs that shared a home folder and a state folder through
v0.05 and v0.06's cutover (the checklist in
[Between the prototype and the rewrite](#between-the-prototype-and-the-rewrite)) are now one, and
every program MUST still take the state lock as [Concurrency](#concurrency) says.

**What v0.05's Rust build shows (E0.05-T04-S01, 2026-11-19, [the run record](runs/e0.05-t04-s01.md)):**
the conformance file for each of these points passes against it. The last column of
[the table below](#requirements-the-prototype-does-not-meet-yet) says it row by row.
- **#0041, second point (a record without its driver):**
  `conformance/lease-cli/test-unmet-record-no-driver.ps1`.
- **#0041, third point (the order of renew's and release's writes):**
  `conformance/lease-cli/test-unmet-renew-keeps-certificate.ps1`,
  `test-unmet-release-partial.ps1` and `test-unmet-release-released.ps1`.
- **#0029, third point (`create` and `renew` never create the CA):**
  `conformance/lease-cli/test-unmet-no-ca.ps1`.
- **The home folder that both programs share:** `conformance/lease-cli/test-interop.ps1`, each way
  round, with the prototype as the peer. **Retired by E0.06-T06-S01 (2026-11-20)** with the
  prototype, which was its peer: the file was removed, and its last run, 36 passed each way, is
  [the run record](runs/e0.06-t04-s01.md).

## Contents

- [Conventions](#conventions): [the home folder](#the-home-folder),
  [what moves which files](#what-moves-which-files), [access rules](#access-rules),
  [replacing a file](#replacing-a-file)
- [Every file at a glance](#every-file-at-a-glance)
- [The lease state file](#the-lease-state-file), with
  [what a plan lease adds](#what-a-plan-lease-adds),
  [what a resident lease adds](#what-a-resident-lease-adds),
  [what a recorded touch adds](#what-a-recorded-touch-adds),
  [what a GPU lease adds](#what-a-gpu-lease-adds),
  [what a class lease adds](#what-a-class-lease-adds),
  [what a label adds](#what-a-label-adds),
  [what `for` adds](#what-for-adds),
  [what a lease's memory and disks add](#what-a-leases-memory-and-disks-add), and
  [live leases and the lease horizon](#live-leases-and-the-lease-horizon)
- [The host registry](#the-host-registry), with
  [a host's platform and names](#a-hosts-platform-and-names), [the instance type](#the-instance-type)
  and [the last success](#the-last-success)
- [The project list](#the-project-list)
- [The regions file](#the-regions-file)
- [A lease's credential](#a-leases-credential), with
  [a lease alias for a host](#a-lease-alias-for-a-host) and
  [agentspace's host keys](#agentspaces-host-keys)
- [A host's folder](#a-hosts-folder), with [a host's operator alias](#a-hosts-operator-alias) and
  [a project's stable alias](#a-projects-stable-alias)
- [The CA](#the-ca)
- [The push stamp](#the-push-stamp)
- [A project's GitHub token](#a-projects-github-token)
- [The Tailscale client](#the-tailscale-client)
- [The keeper's files](#the-keepers-files), with [another host's holder](#another-hosts-holder)
  and [the milestones copies](#the-milestones-copies)
- [The guard's files](#the-guards-files): [the guard's log](#the-guards-log) and
  [the guard's lock](#the-guards-lock)
- [The start log](#the-start-log)
- [Files agentspace reads and never writes](#files-agentspace-reads-and-never-writes)
- [Files in the checkout](#files-in-the-checkout)
- [Project tooling](#project-tooling)
- [Concurrency](#concurrency)
- [Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)
- [Open questions](#open-questions)

## Conventions

### The home folder

- **Contract v0's caller runs on Windows (D8)**, and every path on this page is a Windows path
  unless it says otherwise. A caller on Linux or macOS is later, and not blocking: it comes with the
  hosted control plane (#0011). A lease's host MAY be Windows or Linux (D4). **From v0.12 a host's
  names, its folder and the user a lease logs in as depend on its platform**, as
  [A host's platform and names](#a-hosts-platform-and-names) says (D91, D95); nothing else on this
  page depends on the host's platform except where it says "today's box".
- **The home folder is the value of the `USERPROFILE` environment variable when the program
  starts**, and `~` on this page means it. **agentspace MUST read it from that variable**, and
  MUST NOT ask the operating system for the profile's location some other way, so that a check
  can run every command against a throwaway home by setting `USERPROFILE` for the process under
  test ([What moves which files](#what-moves-which-files)).
- **`%USERPROFILE%\.agentspace` is agentspace's own folder (D21).** Everything agentspace keeps on
  the laptop MUST live under it, never under `%LOCALAPPDATA%` or `%APPDATA%`: the Claude desktop
  app redirects writes there into its package cache, where no process outside the app sees them
  (D21). The exceptions are the files in `~\.ssh` that the OpenSSH client reads, and the files in
  the checkout that are not state ([Files in the checkout](#files-in-the-checkout)). The host
  registry, the project list, each host's folder and agentspace's own `known_hosts` are state, so
  D21 puts them here too (D45, D47, D54, D55). They replace the instance-ID cache, which was here
  until v0.07 ([Files in the checkout](#files-in-the-checkout)). **The guard's log and lock are
  state too**, so they live here as well (D56; [The guard's files](#the-guards-files)), and so is
  the start log (D171 G3; [The start log](#the-start-log)).
- **`<state folder>`** is the folder that `AGENTSPACE_STATE_DIR` names when it is set and not
  empty, and `%USERPROFILE%\.agentspace` otherwise.
- **`<ssh folder>`** is the folder that `AGENTSPACE_SSH_DIR` names when it is set and not empty,
  and `%USERPROFILE%\.ssh` otherwise.
- **`USERPROFILE` unset or empty:** every command that needs a path under the home folder MUST
  fail with `internal` ([lease-api.md](lease-api.md#exit-codes-and-errors)), change no lease, and
  write nothing under any home folder. The prototype fails then too, with its runtime's own
  message, which is not behavior to copy.
- **A relative value** of `USERPROFILE`, `AGENTSPACE_STATE_DIR` or `AGENTSPACE_SSH_DIR` is resolved
  against the process's working folder. **An implementation MUST make it a full path before it
  writes it into a file** (the alias file, or a holder's launch request), because the program that
  later reads that file runs in another working folder. The prototype writes such a path as given
  ([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).
  The same holds for a host's operator alias ([A host's operator alias](#a-hosts-operator-alias)),
  and for the folder variables a provisioning run is started with, `USERPROFILE` among them, which
  are made full before the start ([The provisioning run's start](#the-provisioning-runs-start)).
- **A value that names an existing file, not a folder,** makes every command that needs that
  folder fail with `internal`, writing nothing in it.
- **Every folder on this page is created when it is first needed**, by whichever writer needs it,
  with the access rules it inherits, unless its own section says otherwise. A missing folder is
  never an error for a reader: it means the files in it do not exist. That includes
  `%USERPROFILE%\.agentspace\hosts\` and each host's folder in it
  ([A host's folder](#a-hosts-folder)).

### What moves which files

**Each environment variable moves only the files this table names.** Each is read when a program
starts; unset or empty means the default. What each means to the lease CLI is
[lease-api.md](lease-api.md#environment)'s.

| Variable | Moves | Does not move |
|---|---|---|
| `USERPROFILE` | Everything on this page under `%USERPROFILE%`: `.agentspace` and all in it, and `.ssh`; and `.aws`, which the AWS CLI reads, and from #0297 until #0432 `.claude\projects`, which the keeper's idle backstop read ([Files agentspace reads and never writes](#files-agentspace-reads-and-never-writes)) | The checkout; `%LOCALAPPDATA%`; and where a program finds agentspace's other programs, which is its own folder ([operator.md](operator.md#how-each-program-finds-the-others)) |
| `AGENTSPACE_STATE_DIR` | The lease state file and its lock, the release log ([The release log](#the-release-log); architect, 2026-11-21, for v0.08-T01), and every keeper file but the task's launcher program, the task launcher's error log included, as the task's logon environment sets it ([The keeper's logs](#the-keepers-logs)), and another host's holder record and holder log among them ([Another host's holder](#another-hosts-holder)); from #0297 `idle.log` and the `milestones\` folder with every copy in it ([The milestones copies](#the-milestones-copies)); from #0605 `sign-in-read.json` ([The record of the sign-in's read](#the-record-of-the-sign-ins-read)); from #0680 `attention.log`, and from v1.26 `boot-attention.json` and `boot-cursor` | The lease folders, the CA, every host's push stamp, the host registry and its lock, the guard's log and lock (D63), `start.log` ([The start log](#the-start-log)), the project list, every host's folder, agentspace's `known_hosts`, the retired instance-ID cache, the stack parameters file, the operator's folder, the install folder with the task's launcher in it, the prototype's `BoardHolderLauncher.exe`, and the project tooling, which stay under `%USERPROFILE%\.agentspace` |
| `AGENTSPACE_SSH_DIR` | `config`, its backups, `agentspace.d` and the alias files, for `create` and `release`, and `config`, its backups and `agentspace.d` for the operator; a host's operator alias and its temporary file, for the operator's commands that write it ([A host's operator alias](#a-hosts-operator-alias)); and from v1.0-T00 a project's stable alias and its temporary file, for `create`, `renew`, `release` and a provisioning run's `place_pending` ([A project's stable alias](#a-projects-stable-alias); D118) | The user's `known_hosts`, agentspace's `known_hosts`, and the user's own key; ssh itself reads neither variable |
| `LOCALAPPDATA` | The localswim receipt, which the operator reads ([Files agentspace reads and never writes](#files-agentspace-reads-and-never-writes)) | Anything agentspace writes |

- **A check that isolates the lease CLI completely MUST set `USERPROFILE` to a throwaway folder**,
  and make a CA there with the operator's `ca` first ([operator.md](operator.md#ca)). Setting
  `AGENTSPACE_STATE_DIR` alone leaves the lease folders, and the CA they are signed with, in the
  real profile. This settles [lease-api.md Q9](lease-api.md#open-questions).
- **A check that moves `USERPROFILE` and runs the operator's `up`, or any other operator command
  that calls AWS (`deploy`, `sync`, `bootstrap`, `provision` among them), or connects through a
  lease's alias or a host's operator alias, loses the AWS sign-in**, because the AWS CLI that the
  operator and the ProxyCommand run finds `%USERPROFILE%\.aws` through the same variable. Such a
  check MUST NOT expect a connection to reach any host.
- **A provisioning run that the driver starts is given the starting program's `USERPROFILE`, and
  each of its `AGENTSPACE_STATE_DIR`, `AGENTSPACE_SSH_DIR` and `AGENTSPACE_PROXY_COMMAND` if and only
  if the starting program has it set and not empty**; a value of one of those three that the logon
  environment holds and the starting program does not is removed (architect, 2026-11-20, for
  v0.07-T01). So the run uses the
  files of the command that started it
  ([The provisioning run's start](#the-provisioning-runs-start)).
- **The guard's log and lock move with `USERPROFILE` and not with `AGENTSPACE_STATE_DIR`** (D56;
  D63 pins both beside `hosts.json`), as the host registry and its lock do, so a conformance home
  that sets `USERPROFILE` gets its own guard log and lock. **The lease state file the guard reads
  is the one in the `<state folder>` the guard runs with**, so a guard that the keeper starts is
  given the keeper's `AGENTSPACE_STATE_DIR` along with the rest of its environment (the dev lead's
  pin P4; architect, 2026-11-21, for v0.08-T01;
  [keeper.md, The guard's environment](keeper.md#the-guards-environment) and
  [operator.md](operator.md#guard) say how). **That environment is built from the user's logon environment as `agentspace-detach`
  builds it**, so the AWS CLI's own variables reach the guard (the same ruling).
  A lease recorded under another `AGENTSPACE_STATE_DIR` is not seen by that guard
  ([Live leases and the lease horizon](#live-leases-and-the-lease-horizon)).
- **`start.log` moves with `USERPROFILE` and not with `AGENTSPACE_STATE_DIR`** (D172 K12), as the
  guard's log does, so a conformance home that sets `USERPROFILE` gets its own `start.log`, and a
  program run with a state folder of its own writes its line to the same file as any other
  ([The start log](#the-start-log)).
- **The OpenSSH client does not read `USERPROFILE` or `AGENTSPACE_SSH_DIR`.** An alias written into
  a moved `<ssh folder>` is usable only by an ssh pointed at the alias file itself with `-F`, or
  at a config of its own whose `Include` names that `agentspace.d` by its full path, since a
  relative `Include` resolves against the user's own `~/.ssh` ([The `Include` line](#the-include-line)).
  **Agentspace's `known_hosts` is named in an alias by its full path**
  ([Agentspace's host keys](#agentspaces-host-keys)), so it is found wherever the alias is read.
- Note on where this came from: in the prototype, every lease and operator script reads
  `$env:USERPROFILE`, and the CA check it starts inherits the variable. The operator's `deploy` and
  `sync` find the user's public key and `CLAUDE.md` through the shell's home variable instead, and
  the keeper task's launcher through the operating system's profile folder ([Q2](#open-questions)).

### Access rules

**Three kinds of access rule are used on this page**, named here once:

- **Inherited:** the file or folder keeps the access rules its parent folder passes down, and
  agentspace sets none of its own. Under a default Windows profile that is the user, `SYSTEM` and
  `Administrators`, each with full control (D17).
- **OpenSSH-safe:** what the Windows OpenSSH client accepts for a file it reads: owned by the user,
  `SYSTEM` or `Administrators`, and readable or writable by no other principal. A private key that
  another principal can read is refused by ssh as unprotected, and so is a configuration file that
  another principal can write.
- **Owner-only:** all four of these hold. The CA uses it ([The CA](#the-ca)), and from v1.10 a
  project's GitHub token ([A project's GitHub token](#a-projects-github-token); D181 G4), and from v1.15
  the Tailscale client's file ([The Tailscale client](#the-tailscale-client); D208 S11).
  1. **Owner:** the file's or folder's owner is the security identifier (SID) of the user the
     process runs as: the user SID of the process's token, never a group such as
     `Administrators`.
  2. **Protected:** its access control list (DACL) is protected from inheritance (on Windows,
     `SE_DACL_PROTECTED`), so no entry is inherited from the parent folder.
  3. **Exactly one rule:** the DACL holds exactly one access control entry (ACE), explicit or
     inherited, and it is an allow entry for that same SID. A second entry of any kind, allow or
     deny, for any principal, the user included, breaks it.
  4. **Full control:** that entry's rights include every right of full control (`FullControl`,
     `0x1F01FF` for a file or folder). Rights beyond it do not break the rule.
  - **A folder's one entry is inheritable by the files and folders in it** (object inherit and
    container inherit, `(OI)(CI)` in `icacls` terms), so a file made in it starts with that one
    entry. **A file's one entry is explicit**, not inherited, since the file is protected. The
    check of owner-only does not look at an entry's inheritance flags; making an owner-only
    folder MUST set them.
  - Note on where this came from: the prototype reads the owner and every entry by SID, and
    compares them with the process token's user SID.

**A file or folder agentspace writes MUST NOT grant access to any principal its parent folder
does not already grant, with two exceptions:** `config`, which keeps the rules the user gave it
([The `Include` line](#the-include-line)), and a public key or a certificate, which is not secret
and MAY be readable by everyone, as Windows' `ssh-keygen` makes it
([The lease folder](#the-lease-folder), [The CA](#its-access-rules)).

**A caller that is not Windows is later, and not blocking (D8).** When one comes, owner-only
SHOULD mean owned by the user with mode `0700` for a folder and `0600` for a file, and
OpenSSH-safe what that system's OpenSSH accepts. The prototype runs on Windows alone, so nothing
has been observed there.

### Replacing a file

**Where this page says a file is replaced atomically, the writer MUST:**
1. Write the whole new content to a temporary file in the same folder, under the name the file's
   section gives. The name MUST be one the file's readers never mistake for the file.
2. Move the temporary file over the file, replacing it in one rename. **On Windows the rename
   MUST use POSIX semantics where the file system has them**: `SetFileInformationByHandle` with
   `FileRenameInfoEx` and `FILE_RENAME_FLAG_REPLACE_IF_EXISTS | FILE_RENAME_FLAG_POSIX_SEMANTICS`,
   after `FlushFileBuffers` on the temporary file, which is what Rust's `std::fs::rename` does on
   current Windows. Only where the file system refuses those semantics MAY it fall back to
   `MoveFileEx` with `MOVEFILE_REPLACE_EXISTING`. (Corrected by the architect, 2026-11-19, from
   E0.05-T02-S01: classic `MoveFileEx` cannot replace a file that any process holds open, even one
   that shares delete, so the rule below that such a reader "never blocks the rename" held only
   for a POSIX rename. Checked on Windows 11 build 26300.) **On Windows the writer MUST open the
   file for reading and close it, once, before the first try of the rename**
   ([Opening the file first](#opening-the-file-first)).
3. Delete the temporary file if anything failed before the move.

**Two files are replaced differently, each for its own reason:**
- **An alias file's temporary file is in `<ssh folder>`, not in `agentspace.d` beside it**, and is
  moved into `agentspace.d`. The `Include` line reads every file in `agentspace.d`, so a temporary
  file there would be read by ssh as configuration ([The alias file](#the-alias-file)). A host's
  operator alias is written the same way ([A host's operator alias](#a-hosts-operator-alias)), and
  so, from v1.0-T00, is a project's stable alias ([A project's stable alias](#a-projects-stable-alias)).
- **`config` is replaced in a way that keeps its own access rules** (`ReplaceFile` on Windows),
  not by a plain rename, which would give it the temporary file's rules. Windows OpenSSH checks
  those rules ([The `Include` line](#the-include-line)). Its owner becomes the user running
  `create`, which OpenSSH accepts (corrected by the architect, 2026-11-19, from E0.05-T02-S03:
  `ReplaceFile` keeps the access list, not the owner).

**A reader of the lease state file, or of the host registry, MUST open it sharing read, write and
delete access**, so that it never blocks a POSIX rename (step 2), and so sees the old file or the
new one, never part of either.
A classic `MoveFileEx` writer, the prototype's among them, is still blocked by any open handle, and
its retry below covers that. **A reader
of any other file replaced this way SHOULD share the same**; the keeper's readers of its own JSON
files share read only, and the writer's retry below covers them
([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).
**A writer whose rename fails because another process holds the file without sharing delete MAY
retry, and MUST stop retrying within 10 seconds for the lease state file, the host registry and the
project list, and 5 seconds for the keeper's JSON files**, then fail. A
retry of the lease state file runs under [the lease state lock](#the-lease-state-lock), so its
time is part of the time the command holds the lock, and of the 30 seconds another changing
command waits for it; it adds no wait of its own to that limit. A retry of the host registry, or of the
project list, runs under [the host registry lock](#the-host-registry-lock) the same way. The prototype
retries every 20 milliseconds for 10 seconds (the lease state file)
or every 50 milliseconds for 5 seconds (the keeper's JSON files).

**Which failures of a Windows rename mean the file is in use** (architect, 2026-11-30, ruling R6
for E1.0-T02-S02, #0289). A writer that retries MUST treat these as the file in use, and only
these, and retries them within the bounds above:
- **From the POSIX rename:** a sharing violation (Windows error 32) or a lock violation (33), which
  is another process holding the file, or its folder, without sharing delete; and **access denied
  (5) when the file exists, is a regular file (not a folder or a link) and is not read-only.** Two
  things that end by themselves give the last. One is a file whose deletion is pending: it was
  deleted while another process still had it open, it stays in its folder until that process lets
  go, and the rename is refused until then. The other is a file that Windows Defender holds
  ([Opening the file first](#opening-the-file-first)). An access-control refusal reads the same, so
  it is taken for one of them too: it is waited on for the writer's bounds, and then fails with `the
  file stayed in use: Windows error 5`.
  The writer MUST tell it from a read-only file by the file's attributes, read without opening the
  file (from its folder's entry, `FindFirstFileW`), since a file whose deletion is pending cannot
  be opened. **`FindFirstFileW`'s name and the POSIX rename's own name MUST each be made absolute
  first, by one rule** (D144 C8; D147 E8, #0404), with Rust's `std::path::absolute`, which on
  Windows keeps a verbatim path (`\\?\...`) as given and, for any other path, is
  `GetFullPathNameW`: that resolves `.` and `..` and turns `/` into `\`. So the entry read is of
  the very name the rename renames to, and a file given by a relative path whose absolute form is
  long is read too; given as it stood, such a name found no entry, and a file whose deletion is
  pending was taken for a real fault (Windows error 5). A name that cannot be made absolute MUST
  be read as no entry. The absolute name MUST then keep a verbatim prefix as given; a drive path
  (`C:\...`) or a share path (`\\server\share\...`) of 260 UTF-16 units or more without the prefix
  MUST be given it (`\\?\UNC\` in place of a share's leading `\\`), so that a verbatim name and a
  long one are both read; any other form, a device path (`\\.\...`) among them, MUST be given as
  it stands (D141 A6). The rename refuses a long name without the prefix (Windows error 206).
  **For the read, a NUL anywhere, or a `*` or `?` after any verbatim prefix, MUST be refused**, as
  no entry; the check is made on the absolute name, the one `FindFirstFileW` is given, so a
  wildcard that a `..` resolves away is not refused, and one the absolute step keeps is. **Access
  denied on a read-only file, a folder or a link is a real fault**, and waiting does not change it.
  **Access denied when the file's entry is not found MUST be followed by one more POSIX rename at
  once, with no wait** (D144 C8, #0382): a deletion that finished between the rename and the read
  of the entry explains it, and the second rename then succeeds. That rename's result MUST be read
  by this list as the first one's is, the entry read again for access denied alone, and it MUST
  NOT fall back to `MoveFileEx`, since the first rename's access denied says the file system took
  POSIX semantics. **A second access denied that again finds no entry is a real fault (Windows
  error 5), at once**, and the rename MUST NOT be tried a third time.
- **From the `MoveFileEx` fallback:** access denied, a sharing violation or a lock violation, since
  classic rename semantics report a held file as any of the three. Its two names MUST each be made
  absolute first, as the POSIX rename's own name and `FindFirstFileW`'s are, with
  `std::path::absolute` (so `.` and `..` are resolved and `/` becomes `\` there too), and then
  MUST take the same long form by the same rule (D141 A6; D144 C8, #0380; D147 E8, #0404): a
  drive path or a share path of 260 UTF-16 units or more without the verbatim prefix MUST be given
  it (`\\?\UNC\` in place of a share's leading `\\`), and any other form, a device path (`\\.\...`)
  among them, MUST be given as it stands, so a long drive or share path is moved as well, whether
  it was given relative or absolute. Given as it stands, a long name failed the fallback with
  Windows error 3 on Windows 11 build 26300. A name that cannot be made absolute, or that holds a
  NUL, MUST be refused as a real fault (Windows error 161).

**Every other failure of the rename MUST fail at once. Every writer's error MUST say which step
failed, and MUST end with the system's own error number where the system gave one** (architect,
2026-12-28, for E1.18-T01-S08, #0636, which replaces the rule that the lease state file's writer and
the host registry's gave no number), so that a failure seen in a log or a message says which it was:

| What failed | The host registry, the project list, the keeper's files and every other caller of `write_atomically` | The lease state file |
|---|---|---|
| The temporary file could not be made | `the temporary file could not be made: Windows error <n>` | `the new state file could not be made: Windows error <n>` |
| The new content could not be written to it | `the temporary file could not be written: Windows error <n>` | `the new state file could not be written: Windows error <n>` |
| It could not be flushed to the disk | `the temporary file could not be flushed to the disk: Windows error <n>` | `the new state file could not be flushed to the disk: Windows error <n>` |
| The rename, retried until the wait ran out, `<n>` being the last try's number | `the file stayed in use: Windows error <n>` | `the state file stayed in use: Windows error <n>` |
| The rename, failed at once | `the file could not be replaced: Windows error <n>` | `the state file could not be replaced: Windows error <n>` |
| A folder is at the file's path | `a folder is where the file belongs`, and the host registry and the project list `something that is not a file is where the file belongs` | `a folder is where the state file belongs` |

- **On a system other than Windows**, `error <n>` stands in place of `Windows error <n>`, such as
  `the file could not be replaced: error 13`, and the rename is one attempt.
- **The number stands alone.** The text MUST NOT carry the system's own words, which follow the
  system's language, nor a meaning in English, a path, which would carry the user's profile, or a
  name.
- **A failure to which the system gave no number ends at the words.**
- **A message carries these words after its own** (D252 A12, #0683), `<why>` in it:

  | What was not written | The message |
  |---|---|
  | The host registry, by a command of the operator | `agentspace: Cannot write <path>: <why>.` |
  | The host registry, for a lease | `agentspace's host records could not be written: <why>` |
  | [The regions file](#the-regions-file) | `The regions file could not be written: <why>.` |
  | [A project's GitHub token](#a-projects-github-token) | `The GitHub token file could not be written: <why>.` |
  | [The Tailscale client](#the-tailscale-client) | `The Tailscale client's file could not be written: <why>.` |
  | A host's push stamp | `agentspace: The push's stamp could not be written: <why>.`, after the push's own warning |

  - **Three more steps are theirs**, each with the system's number after it: `the folder could not be made`, of
    all of them, and `it could not be encrypted` and `the file could not be deleted`, of the token and the client.
  - **A lock of the host registry that could not be opened has a reason and no number:** `the lock file could not
    be opened`.
- **A lease's key and certificate, and the operator's for a host, name their step in the same way**, before their
  message's first full stop: `The lease's certificate could not be renewed: the certificate could not be written:
  Windows error 5. Nothing was changed; try again.`
- **Not every message shows it yet.** As built, these still give no number, among others: the lease state file's
  folder and lock, a host's operator alias and a stable alias, what a `retire` removes, the launcher's result, and a lease whose run could
  not be started, which has no reason at all.

These texts are lowercase because each follows its caller's own words, as in
`The launch request could not be written: the file could not be replaced: Windows error 5`. The lease
state file's are its `<why>` ([lease-api.md, Messages](lease-api.md#messages)). **One replace,
`agentspace-state`'s, serves every writer, so this list, the access-denied rule included, applies to
each**, the lease store's writer of the lease state file among them, which keeps its own bounds,
every 20 milliseconds for up to 10 seconds (the architect, 2026-11-30, ruling R9 of v1.0-T02).

#### A file that is being replaced

**On Windows a file is not there for a moment while it is replaced** (E1.20-T01-S11, #0691, 2026-12-30). The rename of step 2 is
one step to its writer, and not to a reader: an open, or a question whether the file is there, that falls into it is
answered "not found". On Windows Server 2025 that was about 160 of 1.9 million opens beside a program that replaced
the file without a pause, in 6 of 14 runs with 16 to 48 readers, for 22 to 99 ms, and never with 4 readers. No open
gave another error, and none read a part of a file. In every one of 156 such answers the writer's temporary file was in the folder.
Old and new readers were then run side by side on eight hosts, 48 to a file and six files at once: 363 of 16.0 million
looks the old way were answered "not found", for up to 113 ms, and none of 16.0 million by the rules below.

**So a program MUST NOT take "not found" for a missing file while a writer's new temporary file is beside it:**
- **The temporary file is one named `<file>.<32 hex digits>.tmp`** in the file's folder. One that was last written a
  minute ago or longer counts as none, since a writer that was killed leaves it for good. One whose time cannot be
  read, or lies ahead of the clock, counts as new, and so does a folder that is there and cannot be listed.
- **With one there, the reader MUST look again**, every 5 ms for at most 2 seconds a look. If the file is still not
  there, it **could not be read**, and MUST NOT be taken for a missing or an empty one. Each reader says it in its own
  words for a file that cannot be opened; the keeper's holder record alone says `the file is being replaced`. A program that asks
  whether a file is there and then reads it MAY wait twice.
- **With none there, the reader looks once more**, since the rename may have ended between its two looks, and the file
  is then missing, said at once. A reader waits for nothing when no writer is at work.
- **It holds for every read of a state file that `agentspace-state` replaces, and for every question whether one is
  there**, and not for the AWS CLI's settings file: `leases.json`, `hosts.json`, `projects.json`, `regions.json`, the GitHub token, the Tailscale client, and
  the keeper's and the operator's small records. In the code it is `agentspace_state::open_state`, `read_state` and `is_there`,
  and a new reader MUST go through one of them.
- **A reader that holds the file's lock cannot meet it**, and MAY rely on that. The same functions serve it.

#### Opening the file first

**On Windows, once the temporary file is flushed and before the first try of the rename, the writer
MUST open the file it is about to replace for reading, and close it** (architect, 2026-12-28, for
E1.18-T01-S08, #0636). It applies to every writer that replaces a file through `agentspace-state`,
and to no write that is one attempt (below).
- **It is the file to be replaced that is opened, not the temporary file.** In every refusal
  measured, `System` had the file to be replaced open, and nobody but the writer had the temporary
  file open.
- **The open MUST share read, write and delete, MUST NOT follow a link, and reads nothing.** What it
  finds is passed over without a word: a file that is missing, held, a folder or not readable is the
  rename's to report. A link at the path is itself what the rename replaces, and what it leads to is
  not touched, as it was before the open (shown with a junction to a folder, on the same Windows; a
  link to a file was not tried).
- **Its time is part of the writer's bound**, 10 or 5 seconds. An open cannot be cut short, so it
  MUST be made on a thread of its own, and the writer MUST NOT wait for it past the bound. If it has
  not come back by then, the rename is tried once, and a refusal that means the file is in use fails
  at once with `the file stayed in use`. The late thread closes its handle when its open returns and
  touches nothing else. A thread that cannot be started is passed over.
- **It is made once, not before each retry.** An open made while a hold stood did not end the hold.

**What was measured**, on Windows Server 2025 build 26100 with Windows Defender's real-time scan on,
2026-12-28. A file written a moment ago is now and then refused to the rename with Windows error 5
(NT status `0xC0000022`), though it is a regular file that opens for reading:

| Way, side by side under one load | Replaces | Refused at least once | Longest |
|---|---|---|---|
| With no open first, two hosts | 84,350 | 38 | 23.0 s, and one of 21.4 s |
| The file opened first, on the writer's own thread, the same two hosts | 165,450 | 0 | None |
| With no open first, four hosts | 310,090 | 25 | 1.6 s |
| As it is built, the same four hosts | 272,210 | 0 | None |

- **Defender is what holds it:** at the same time, in a folder that it was told to leave alone, 0 of
  18,405 replaces were refused, and in one that it scans, 70 of 21,855.
- **The open took the time in its place,** 1.6 seconds at the longest.
- **A rename by a new handle over the held file is refused too**, and so are the classic rename and
  `MoveFileEx`. `ReplaceFile` goes through, and MUST NOT be used for these files: a program that
  looked all the while found no file in 11,522 of 41,307 looks, and a missing file is read as no
  records.
- **The thread alone does not do it, and it is not shown that opening this file is the only cure.** Two
  more rounds of 4 minutes were run on the same four hosts, every way of a round side by side. The
  second had far fewer refusals, so its numbers are thin:

  | Way | Round | Replaces | Refused at least once |
  |---|---|---|---|
  | No open | 1 | 167,665 | 36 |
  | The file opened | 1 | 145,180 | 0 |
  | The temporary file opened in its place | 1 | 120,060 | 0 |
  | The file opened for its attributes alone | 1 | 145,495 | 1 |
  | No open | 2 | 127,110 | 5 |
  | The thread, and no open | 2 | 127,245 | 4 |
  | A sleep of 1 millisecond in its place | 2 | 115,530 | 2 |
  | A sleep of 20 milliseconds in its place | 2 | 89,965 | 0 |
  | The file opened | 2 | 114,765 | 0 |

  So opening the temporary file did as well, and a sleep of 20 milliseconds may. The writer opens the
  file to be replaced, since that is the one seen held, and MUST NOT rest on a sleep, which a slower
  machine can outlast (architect, 2026-12-28). **Over all four rounds, 104 of 689,215 replaces were
  refused with no open first, and 0 of 697,605 with this file opened first.**
- **Not known:** why the open keeps the refusal away, and how often Windows 11 refuses, which was
  not measured.

**An alias file's move and its removal, and the deletion of a lease's folder, wait for a file that is open** (from
v1.20, #0681; until then each was one attempt). It is so for a lease's alias file, a host's operator alias and a project's
stable alias.
- **Why:** each ssh that starts on the laptop reads every file that `Include agentspace.d/*` names, and Windows' OpenSSH
  opens them without sharing delete. So a release that met the start of any ssh, of any project, failed.
- **A delete or a move that fails for that MUST be tried again every 20 milliseconds. One command MUST wait for 10 seconds
  at the most, over all of its files,** and from then on each is tried once. It runs under [the lease state
  lock](#the-lease-state-lock), which another changing command waits 30 seconds for, so a wait for each file could add up
  past that.
- **Before each try after the first the writer MUST look again whether the file is its own,** by its owner mark. One that is
  not is left as it is, and the command fails as for any such file.
- **What counts as open:** a sharing violation (Windows error 32) or a lock violation (33); for a move also access denied
  (5) when the file there is a regular file that is not read-only; and for a lease's emptied folder also "not empty" (145),
  since a deleted file stays until whoever has it open lets go.
- **A failure that stays says the system's number,** `Windows error 32`, for a lease's alias file and its folder. A host's
  operator alias and a stable alias give none yet.
- **`retire` waits the same way** for each file of the host that it removes.

**Every other write on this page is one attempt, with no retry:** `config`'s replace, its backup
and a new `config`, the key pair (a
lease's or a host's operator key), signing, the certificate's move, and every other deletion. A failure there fails the command at once, as its section says. The prototype reads
`config` and an existing alias file whole, sharing read only, and so does not block ssh, which only
reads them.

**A process killed between steps 1 and 3 leaves its temporary file behind.** No reader ever takes
one for the file it stands in for, and nothing in the prototype removes it later
([Q4](#open-questions)). From v1.20 it counts for its first minute: a file that is not there beside it could not be
read until then, and is missing after it ([A file that is being replaced](#a-file-that-is-being-replaced)).

**A replace never creates a folder** (architect, 2026-11-19, for E0.06-T01-S07). The writer
creates the folder first where its section says it does (the state folder, `%USERPROFILE%\.agentspace`
for the push stamp and the host registry, a host's folder for that host's push stamp); a replace
into a folder that is missing fails, and leaves nothing behind.
`agentspace-state`'s `write_atomically` is that replace, for every file the rewrite writes this way,
and `write_atomically_within` is the same replace with the caller's wait, which the host registry
and the project list use with their 10 seconds.

## Every file at a glance

**Every file and folder agentspace writes or reads under the home folder.** Each has its own
section, which this table only summarizes. "Never" under Removed means agentspace never deletes it.

| Path | What it is | Written by | Read by | Removed |
|---|---|---|---|---|
| `%USERPROFILE%\.agentspace\` | The agentspace folder (D21) | The first writer | Everything below | Never |
| `<state folder>\leases.json` | [The lease state file](#the-lease-state-file) | `create`, `renew`, `release`; a provisioning run, through `place_pending`, which from v0.09 also writes a `pending` lease `unsatisfiable` (pin P1) | Every lease command; the keeper; the ProxyCommand; a provisioning run; the guard and `status -All`, read-only and without the lock (architect, 2026-11-21, for v0.08-T01, pin P18), and the guard again under it before a stop, a data disk end or a boot disk step; from v0.09 the EC2 driver's place, read-only under its caller's lock, and a provisioning run's deploy step, read-only under the lock, which it takes itself (architect, 2026-11-23, for v0.09-T01, pin P26); from v0.12-T06 `agentspace-operator retire`, read-only under the lock, which it takes itself (D104; [operator.md, retire](operator.md#retire), step 4); from v1.15 the naming of a host in the EC2 console, read-only and without the lock, by the lease CLI and by the operator (#0586; [What a label adds](#what-a-label-adds)) | Never |
| `<state folder>\leases.lock` | [The lease state lock](#the-lease-state-lock) | Every lease command that changes leases; a provisioning run, through `place_pending` and, from v0.09, at its deploy step (pin P26), and, from v1.15, in its GPU setup (#0550); from v0.12-T06 `retire`, for its read (D104) | None; it is held, not read | Never |
| `<state folder>\leases.json.<hex>.tmp` | The state file's temporary file | The same | None | At once |
| `<state folder>\release.log` | [The release log](#the-release-log) (D59, D63; pin P16; architect, 2026-11-21, for v0.08-T01) | The EC2 driver's `release`, from v1.08 `agentspace-operator down -Unleased` (D175 K14, #0478), and from v1.20 `agentspace-operator provision` once its run has ended (D252 A9, #0681), plus data disk ends and boot disk steps through the driver's writer | People | Never |
| `%USERPROFILE%\.agentspace\hosts.json` | [The host registry](#the-host-registry) (D45) | The driver, in `create` and in `get` through `check_pending`; `provision`, which from v0.10 also records `last_success_at` at the end of a run that succeeded (D77; architect, 2026-11-24, for v0.10-T01, pin P23); an operator command that caches a host's instance ID; every `deploy` that names or implies a host, `provision`'s deploy step included, which records `instance_type` (D67, D71); the ProxyCommand, only a missing `instance_id`; from v0.12-T06 `retire`, which removes a record's `instance_type` and then the record (D104) | The driver; the operator's commands; the ProxyCommand, without its lock but for that write; the keeper, read-only and without its lock; the guard, read-only and without its lock (architect, 2026-11-21, for v0.08-T01, pin P18). Never `list`, `renew` or `release` | Never; a record, by `retire` alone |
| `%USERPROFILE%\.agentspace\hosts.lock` | [The host registry lock](#the-host-registry-lock) | Every writer of `hosts.json`; From v1.13 `agentspace project create` and from v1.24 `project limits` and from v1.25 `project disks`, for `projects.json` | None; it is held, not read | Never |
| `%USERPROFILE%\.agentspace\hosts.json.<hex>.tmp` | The host registry's temporary file | The same | None | At once |
| `%USERPROFILE%\.agentspace\projects.json` | [The project list](#the-project-list) (D54) | From v1.13 `agentspace project create`, which adds an entry and changes none (D191 P2); From v1.24 `project limits` on Terry's word and from v1.25 `project disks` with confirmation | The driver and project commands for limits, and `provision` for a new host (D91); from v1.10 `github-token`, for the project's `repository`; from v1.13 `agentspace project create` | Never |
| `%USERPROFILE%\.agentspace\projects.json.<hex>.tmp` | Its temporary file, from v1.13 | `agentspace project create`, `project limits` and `project disks` | None | At once |
| `limit-requests.json` in the state folder | [The project list](#the-project-list) | The driver, `project limits` and the keeper | The same three | Never |
| `%USERPROFILE%\.agentspace\regions.json` | [The regions file](#the-regions-file) (D183 R3, D184 L4), from v1.11 | `agentspace-operator region -Set`, which writes `current` alone, and `network`, which adds its region's network; `scripts/set-v111-us-east-2-zones.ps1`, once, for `us-east-2`'s network made before v1.11 | `region`; `network`; from E1.11-T01-S03 a stack deploy that creates a host, for the current region and its network | Never |
| `%USERPROFILE%\.agentspace\regions.json.<hex>.tmp` | Its temporary file | Its writers | None | At once |
| `%USERPROFILE%\.agentspace\regions.json.before-v1.11` | The regions file as it was before v1.11's install, a copy kept for a person ([The regions file](#the-regions-file); D184 L4) | `scripts/set-v111-us-east-2-zones.ps1`, once, before its own write, only when `regions.json` exists; the script refuses to run again while this copy exists | A person, to put the earlier file back; never agentspace | Never |
| `%USERPROFILE%\.agentspace\github\` | [A project's GitHub token](#a-projects-github-token)'s folder, owner-only (D181 G4) | `agentspace-operator github-token`, which makes it owner-only when it is missing | The same, and the token's reader | Never |
| `%USERPROFILE%\.agentspace\github\<project>.json` | [A project's GitHub token](#a-projects-github-token), encrypted with DPAPI for the user, owner-only (D181 G4, D182 L4) | `agentspace-operator github-token` | `agentspace-state`'s `github_token`, through which the token push reads it (D181 G5) | `github-token -Remove` |
| `%USERPROFILE%\.agentspace\github\<project>.json.<hex>.tmp` | Its temporary file, owner-only from its create call | `github-token` | None | At once |
| `%USERPROFILE%\.agentspace\tailscale-client.json` | [The Tailscale client](#the-tailscale-client), its secret encrypted with DPAPI for the user, owner-only, from v1.15 (D208 S11) | `agentspace-operator tailscale-client` | `agentspace-state`'s `tailscale_client`, through which a full provisioning run on a Windows host with a GPU reads it | `tailscale-client -Remove` |
| `%USERPROFILE%\.agentspace\tailscale-client.json.<hex>.tmp` | Its temporary file, owner-only from its create call, from v1.15 | `tailscale-client` | None | At once |
| `%USERPROFILE%\.agentspace\guard.log` | [The guard's log](#the-guards-log) (D56, D63) | `agentspace-operator guard`, which appends to it, and nobody else | People | Never |
| `%USERPROFILE%\.agentspace\guard.lock` | [The guard's lock](#the-guards-lock) (D56, D63) | `agentspace-operator guard`, for the run's life; the keeper, which only tries it | None; it is held, not read | Never |
| `%USERPROFILE%\.agentspace\start.log` | [The start log](#the-start-log) (D171 G3, D172 K12; from E1.08-T02-S01, #0473) | Every program that asks for `ec2 start-instances`, which appends to it: the ProxyCommand (`agentspace-ssh-proxy`), and `agentspace-operator` in `up`, `sync`, `deploy` (in its `sync` step), `bootstrap` and `provision` | People | Never |
| `%USERPROFILE%\.agentspace\hosts\` | The folder of host folders | The first writer of a host's folder | Everything in it | Never |
| `%USERPROFILE%\.agentspace\hosts\<project>\` for a `linux/arm64` host, `hosts\<project>.<os>-<arch>\` for a host of another platform (D91), so `hosts\<host name>\` | [A host's folder](#a-hosts-folder) | The first writer of a file in it; the driver, if it is missing, before it starts a provisioning run, which is not started if the folder cannot be made ([The provisioning run's start](#the-provisioning-runs-start)); from v0.12-T06 `retire`, when it takes the lock | The operator; ssh | `retire`, once it holds nothing (D104) |
| `...\hosts\<host name>\id_ed25519`, `id_ed25519.pub` | [The operator's key](#the-operators-key-and-certificate) for that host | The first operator command that signs a certificate for the host | `ssh`, through the operator alias; the operator, to sign | `retire` |
| `...\hosts\<host name>\id_ed25519-cert.pub` | [The operator's certificate](#the-operators-key-and-certificate) for that host, key ID `operator-<host name>`, one hour | Every operator command that names a host, `status -Host` included, and every one that connects through the host's operator alias, but `retire` | `ssh` | Replaced by the next command's; `retire` |
| `...\hosts\<host name>\sign-<hex>.pub`, `sign-<hex>-cert.pub` | Signing's temporary files | The same | None | At once; one a killed command left, by `retire` |
| `...\hosts\<host name>\provision.log` | [The provisioning run's log](#the-provisioning-runs-log) | `provision`, which opens it for append as its first step, creating it if it is missing, and writes every line there, its own lines alone (architect, 2026-11-21, for v0.07-T03); never the driver | People | `retire` |
| `...\hosts\<host name>\provision.lock` | [The provisioning run's lock](#the-provisioning-runs-lock) | `provision`, for the run's life; from v0.09 a person's `deploy`, for its life (architect, 2026-11-23, for v0.09-T01, pin P34); from v0.12-T06 `retire`, for its life (D104), which from v1.20 waits for it up to 60 seconds (D252 A11, #0682); `disk` but for its list, and from v1.20 `grow`, for their lives (D252 A8); the driver, which only tries it; from v1.2 `up` and the ProxyCommand's `up`, which only try it (D138, O1) | None; it is held, not read | `retire`, once it has released it (pin P17) |
| `...\hosts\<host name>\localswim-pushed.json` | [A host's push stamp](#a-hosts-push-stamp), for every host (D128) | `up -Host`, `sync -Host`, `sync -All`, `provision` | `up -Host` | `retire` |
| `...\hosts\<host name>\localswim-pushed.json.<hex>.tmp` | Its temporary file | The same | None | At once; one a killed command left, by `retire` |
| `...\hosts\<host name>\install-warnings` | A copy of a host's install warnings that a build before v1.19 made (D138 S1) and could leave. From v1.19 the host's set-up says its warnings itself (#0652) | Nothing | Nothing | `retire` |
| `...\hosts\<host name>\run-refused` | [The provisioning run's refused note](#the-provisioning-runs-refused-note), from v1.13 (D195 R4) | A provisioning run that ends on a patch check AWS refused, as it ends; from v1.14 one that fails for any cause (#0529, D197 W1), a refused command of the GPU setup among those with the cause `refused` from v1.15 (#0550) | The driver, for `get` and `create --wait`, and from v1.20 each time it decides whether a run is due (D252 A1) | From v1.14 a run that ends with no failure, as its last act (D197 W2), where until then the next run removed it as it began; `retire` |
| `%USERPROFILE%\.agentspace\leases\` | The folder of lease folders | The first `create` that issues a credential | `renew`, `release` | Never |
| `%USERPROFILE%\.agentspace\leases\<id>\` | [The lease folder](#the-lease-folder) | `create` | `renew`, `release`, ssh | `release` |
| `...\leases\<id>\id_ed25519`, `id_ed25519.pub` | [The key](#the-key) | `create` | `ssh`; `renew` | `release` |
| `...\leases\<id>\id_ed25519-cert.pub` | [The certificate](#the-certificate) | `create`, `renew` | `ssh` | `release` |
| `...\leases\<id>\renew-<hex>.pub`, `renew-<hex>-cert.pub` | [Renewal](#renewal)'s temporary files | `renew` | None | At once |
| `...\leases\<id>\renew-<hex>-previous-cert.pub` | [Renewal](#renewal)'s copy of the previous certificate, kept until the record is written; the prototype makes none | `renew` | `renew`, to put it back | At once |
| `<ssh folder>\config` | [The `Include` line](#the-include-line), in the user's own file | `create`, once; the operator, before a host's operator alias | `ssh` | Never |
| `<ssh folder>\config.agentspace-backup-<time>` | The config as it was before the line was added | `create`, once; the operator, before a host's operator alias | A person | Never |
| `<ssh folder>\config.agentspace-tmp-<hex>` | The config's temporary file | `create`; the operator, before a host's operator alias | None | At once, except when a replace failed with the config gone |
| `<ssh folder>\agentspace.d\` | The folder of alias files | `create`; the operator, before a host's operator alias | `ssh`, through the `Include` line | Never |
| `<ssh folder>\agentspace.d\<alias>` | [The alias file](#the-alias-file), [in a host's form](#a-lease-alias-for-a-host) | `create`; a provisioning run, through `place_pending` | `ssh`; `release`; from v1.0-T00 the writers of a project's stable alias, which copy it | `release` |
| `<ssh folder>\<alias>.agentspace-tmp-<hex>` | The alias file's temporary file | The same | None | At once |
| `<ssh folder>\agentspace.d\agentspace-host.<host name>` | [A host's operator alias](#a-hosts-operator-alias) (D47, D55, D91): `agentspace-host.<project>` for a `linux/arm64` host, `agentspace-host.<project>.<os>-<arch>` for another | Every operator command that names a host, `status -Host` included, and every one that connects to the host through it, but `retire` | `ssh`; the operator, to compare its bytes; `retire`, to read its owner mark | `retire` (D104) |
| `<ssh folder>\agentspace-host.<host name>.agentspace-tmp-<hex>` | The operator alias's temporary file | The same | None | At once; one a killed command left, by `retire` |
| `<ssh folder>\agentspace.d\agentspace-project.<host name>` | [A project's stable alias](#a-projects-stable-alias) (D118, D259 H6), a copy of the alias file of the host's `ready` lease that expires last. Its `Host` line includes the connection name, any numbered name and the file name | `create`, `renew` and `release`; a provisioning run, through `place_pending` | `ssh`; its writers, to read its owner mark | Its writers, once no `ready` lease of this host remains |
| `<ssh folder>\agentspace-project.<host name>.agentspace-tmp-<hex>` | The stable alias's temporary file | The same | None | At once |
| `%USERPROFILE%\.ssh\known_hosts` | The user's own host keys, which no agentspace program reads or writes from v1.0-T05 ([The host key](#the-host-key); D128) | `ssh`, never agentspace | `ssh` | Never |
| `%USERPROFILE%\.agentspace\known_hosts` | [Agentspace's host keys](#agentspaces-host-keys), every host's (D47) | `ssh`, which appends; `retire`, which writes `#` over the first byte of each line of the host it retires (D104; from v1.20, D252 A11, #0682) | `ssh`; `ssh-keygen -F`, run by `retire` | Never; a retired host's lines stay as comments |
| `%USERPROFILE%\.agentspace\known_hosts.old` | The file as it was before an `ssh-keygen -R` changed it | `ssh-keygen -R`, run by a person, or by `retire` until v1.20 | None | `retire`, at the end of its step |
| `%USERPROFILE%\.agentspace\ca\` | [The CA](#the-ca)'s folder | `ca`, once | `ca`, `sync`, `create`, `renew`, a provisioning run's `place_pending`, and every operator command that signs its own certificate | Never |
| `...\ca\agentspace_ca`, `agentspace_ca.pub` | The CA's key pair | `ca`, once | The same; `deploy -Host`, for `agentspace_ca.pub` | Never |
| `%USERPROFILE%\.agentspace\localswim-pushed.json` | [The push stamp](#the-push-stamp) of v0.06's box, which no program writes or reads from v1.0-T05 (D128) | Nothing, from v1.0-T05 | Nothing, from v1.0-T05 | Never by agentspace; a person MAY delete it |
| `%USERPROFILE%\.agentspace\instance-id.json` | The instance-ID cache, retired by v0.07 into the host registry's `instance_id` (D45; [Files in the checkout](#files-in-the-checkout)) | Nothing, from v0.07 | Nothing, from v0.07 | Never by agentspace; a person MAY delete it |
| `%USERPROFILE%\.agentspace\instance-id.json.<hex>.tmp` | The retired cache's temporary file, which a killed v0.06 command MAY have left | Nothing, from v0.07 | None | Never by agentspace |
| `%USERPROFILE%\.agentspace\stack-parameters.json` | [The stack parameters file](#files-in-the-checkout) (D40), which the prototype keeps in the checkout as `infra\local.parameters` | A person | `deploy -Host` and `provision`, only when they create a host's stack, and then only `SubnetId` and `VpcId`; its `InstanceType` no program reads from v0.09 (D67, D71) | Never |
| `%USERPROFILE%\.agentspace\operator\` | [The operator's folder](#files-in-the-checkout), which holds one folder per running operator command | The first operator command that sends a file | Nothing; each command reads only its own folder in it | Never |
| `%USERPROFILE%\.agentspace\operator\<hex>\` and what is in it | One operator command's folder: the template, the box's files, the localswim CLI and the bootstrap script, written out for the programs it starts | The one operator command that made it: `deploy`, `sync`, `bootstrap` or `provision` | The AWS CLI, `scp`, as that command starts them | By that command, as it ends; one older than 24 hours, left by a killed command, by the next operator command that finds it |
| `<state folder>\board-holder.json` | v0.06's holder record of the box, which no program writes or reads from v1.0-T05; a keeper ignores one left behind (D128) | Nothing, from v1.0-T05 | Nothing, from v1.0-T05 | Never by agentspace; a person MAY delete it |
| `<state folder>\board-holder.<host name>.json` | [Another host's holder](#another-hosts-holder) record | The keeper | The keeper | The keeper |
| `<state folder>\board-holder.<host name>.json.<hex>.tmp` | Its temporary file | The keeper | None | At once |
| `<state folder>\board-holder.log` | [The keeper's log](#the-keepers-logs), for every host | The keeper | People | Never |
| `<state folder>\board-holder-ssh.log`, `.log.1` | v0.06's box holder's output, which no program writes, reads or rotates from v1.0-T05; a keeper ignores one left behind (D128) | Nothing, from v1.0-T05 | People | Never by agentspace; a person MAY delete it |
| `<state folder>\board-holder-ssh.<host name>.log`, `.log.1` | [Another host's holder](#another-hosts-holder)'s output | The holder | People, and a keeper once a holder it started is gone, or ended as it was started ([keeper.md, The holder's log](keeper.md#the-holders-log); D191 F7) | Replaced by rotation |
| `<state folder>\board-holder.lock`, `board-holder-keeper.lock` | [The keeper's lock files](#the-keepers-lock-files) | The keeper | The keeper | Never |
| `<state folder>\board-holder-launch.<hex>.json`, `.claim`, `.result.json` | [A holder's launch files](#a-holders-launch-files) | The keeper and its launcher | The same | The keeper, in the same pass; a late launcher's result file never |
| `<state folder>\board-holder-launch.<hex>.json.<hex>.tmp`, `board-holder-launch.<hex>.result.json.<hex>.tmp` | The launch request's and result's temporary files | The keeper and its launcher | None | At once |
| `<state folder>\board-holder-launcher-errors.log` | [The task launcher's error log](#the-keepers-logs) | The task's launcher | People | Never |
| `<state folder>\sign-in-read.json` | [The record of the sign-in's read](#the-record-of-the-sign-ins-read), from #0605 (D215 E1) | A keeper's read of the sign-in's end, which replaces it | A keeper | Never by agentspace |
| `<state folder>\sign-in-read.json.<hex>.tmp` | Its temporary file | The keeper | None | At once |
| `<state folder>\idle.log` | [The idle backstop's log](#the-keepers-logs), from #0297 (D130) | A keeper's idle backstop check, from #0605 its read of the sign-in's end, and from #0680 its looks at the waiting leases, which append to it, and nobody else | People, and the keeper session's follower ([docs/handoff-v1.0-keeper.md](handoff-v1.0-keeper.md)) | Never |
| `<state folder>\boot-attention.json`, `<state folder>\boot-cursor` | [The boot disk timers and resume position](#the-boot-disk-observation) | The guard | The next guard pass | Replaced by the guard |
| `<state folder>\attention.log` | [The log of what needs a look](#the-keepers-logs), from #0680 (D252 A19) | The keeper's waiting and idle checks, limit notices and the guard's disk notices | A keeper, once for each of the two; people, and the keeper session's follower ([docs/handoff-v1.0-keeper.md](handoff-v1.0-keeper.md)) | Never |
| `<state folder>\milestones\` | [The milestones copies](#the-milestones-copies)' folder, from #0297 (D130) | The first writer of a copy, which creates it | A keeper's idle backstop check listed it until #0432; nothing of agentspace's from it (D156 T10) | Never |
| `<state folder>\milestones\<project>.json` | [A milestones copy](#the-milestones-copies): a verbatim copy of one project's `milestones.json` | agentspace's `scripts\report-milestones.ps1` for `agentspace.json`, at every pass; another project's keeper for its own | A keeper's idle backstop check, read-only, until #0432; nothing of agentspace's from it (D156 T10) | Never by agentspace |
| `<state folder>\milestones\<project>.json.<hex>.tmp` | A copy's temporary file | Its writer | None | At once |
| `%USERPROFILE%\.agentspace\bin\` and the programs in it | The install folder ([operator.md, Programs and install layout](operator.md#the-install-folder)), with [the keeper task's launcher](#the-keeper-tasks-launcher) | An install | Whatever runs a program; Task Scheduler, for the task | Never by agentspace, but for the `.old-` files an install renames aside and removes later ([operator.md](operator.md#the-install-folder)) |
| `%USERPROFILE%\.agentspace\BoardHolderLauncher.exe` | The prototype's task launcher, which the rewrite does not use ([The keeper task's launcher](#the-keeper-tasks-launcher)) | The prototype's keeper install | Task Scheduler, for the prototype's task | The prototype's `-Uninstall`; the rewrite's installer, a real install or `-Uninstall` |
| `%USERPROFILE%\.ssh\id_ed25519.pub`, `~\.claude\CLAUDE.md`, `~\.aws\`, localswim's receipt and `bot.json` | [Files agentspace reads and never writes](#files-agentspace-reads-and-never-writes) | The user, the AWS CLI, or localswim | The operator; ssh; the AWS CLI | Never |
| `%USERPROFILE%\.agentspace\watchdog\`, `<state folder>\swimcoach-last.json`, `<state folder>\requests.log`, `%USERPROFILE%\.agentspace\tmp-test-lease-alias-<time>\` | [Project tooling](#project-tooling), not the product | The project's scripts | The same | See there |

`<hex>` is 32 lowercase hex digits, new for each file (a GUID without hyphens); `<id>` is a lease
ID, always in its normalized lowercase form ([lease-api.md](lease-api.md#lease-id)); `<alias>` is
the lease's `ssh.host_alias` ([lease-api.md](lease-api.md#fields)); `<project>` is a project in its
normalized form, `^[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?$` ([lease-api.md](lease-api.md#project)),
the `project` of a record in [the host registry](#the-host-registry). **A file named for a host
names it by that project, never by its stack:** `agentspace-host.<project>`, with a dot, is the
operator alias's name and the host's key's name in `known_hosts`, and `agentspace-host-<project>`,
with a hyphen, is only ever the stack's name (D44, D47, D55). **From v0.12 a file named for a host
names it by its host name** (D91; architect, 2026-11-26, for v0.12-T01, pin P12): `<host name>` is
`<project>` for a `linux/arm64` host, so every `linux/arm64` name is as it was, byte for byte, and
`<project>.<os>-<arch>` for a host of another platform, where `<os>-<arch>` is the platform written
as [A host's platform and names](#a-hosts-platform-and-names) gives it, such as
`agentspace.windows-amd64`. `agentspace-<os>-<arch>-host-<project>` is only ever the stack's name
of a host of another platform.

## The lease state file

**`<state folder>\leases.json` holds every lease created on this machine, as one JSON document
(D8, D21).** It is internal: no caller reads it, and it is not part of the lease contract
([lease-api.md](lease-api.md#schemas)). Its schema is
[`schemas/state/leases.state.schema.json`](../schemas/state/leases.state.schema.json), draft
2020-12 and strict (D20), and where this section and the schema disagree, both are wrong and MUST
be fixed together.

**The document** is `{"version":0,"leases":[<record>, ...]}`:
- **`version`** is the integer `0`. A reader MUST refuse any other value as an invalid file.
- **`leases`** is an array of records, one per lease, in the order they were created. Two records
  MUST NOT share an `id`.
- **From v1.16 one record MUST NOT name one disk twice**, and a file in which one does is not valid in the same way
  ([What a lease's memory and disks add](#what-a-leases-memory-and-disks-add)).
- **A file that validates against the schema but holds two records with one `id` is not valid**,
  though the schema cannot refuse it. IDs are compared as the normalized lowercase strings they
  are stored as. A reader MUST treat such a file as one that does not validate (below): every lease
  command fails with `internal`, "could not be read", and changes nothing. The prototype reads
  such a file for `get` and `list`, and refuses it only when a changing command writes, after the
  driver has already acted; that is not behavior to copy
  ([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).

**A record** holds the lease document's fields ([lease-api.md](lease-api.md#fields)), with these
differences:
- **From v1.23, `host` is the hostname, directly after `project`** (D259 H2, H5). A new lease
  MUST name it even for the original host of a platform. A writer MUST preserve its absence on
  an older lease through every change of state. A reader MUST apply
  [the original names](#a-hosts-platform-and-names) only when the member is absent. A malformed
  value, including `null`, makes the whole file invalid.
- **`state` is the state as stored: `pending`, `ready`, `released` or `unsatisfiable`.** `expired`
  is never stored. A reader derives it: a record stored `ready` is `expired` when the reading
  command's now is at or after its `expires_at` ([lease-api.md](lease-api.md#states)). A stored
  `ready` record keeps `ssh`, and its lease document drops it once expired.
- **`driver`** is one more member: the name of the driver that placed the lease, a non-empty
  string with no control character. It MUST NOT reach any output (D1). In v0 there is one driver,
  and its name is `ec2`; what a driver is, and its name, are
  [driver.md](driver.md#the-drivers-name)'s.
- **`sized_for`**, from v0.10, is the lease document's member of that name
  ([lease-api.md](lease-api.md#fields)), on the record of every lease created with a plan, in every
  state, and on no other (D75; architect, 2026-11-24, for v0.10-T01, pin P10). Its form is in
  [What a plan lease adds](#what-a-plan-lease-adds).
- **`plan`**, from v0.10, is one more member, as `driver` is: the plan document the lease was
  created with, whole, on the same records as `sized_for`. It MUST NOT reach any output
  (architect, 2026-11-24, for v0.10-T01, pin P25; [What a plan lease adds](#what-a-plan-lease-adds)).
- **`plan_source`**, from v0.11, is one more member, as `plan` is: the board, ticket and revision
  a board lease's plan was read from, on the record of a lease created with `--board` and `--epic`,
  in every state, and on no other. It MUST NOT reach any output (D87; architect, 2026-11-25, for
  v0.11-T01, pin P7; [What a plan lease adds](#what-a-plan-lease-adds)).
- **`resident`**, from v1.2, is the lease document's member of that name
  ([lease-api.md](lease-api.md#fields)), `true`, on the record of every lease created with
  `create --resident`, in every state, and on no other (D138 R2; architect, 2026-12-05, for v1.2-T04, pin P6). Its rules are
  in [What a resident lease adds](#what-a-resident-lease-adds).
- **`touched_at`**, from v1.05, is one more member, as `driver` is: the lease's recorded proof of
  life, a time, which MUST NOT reach any output (D153 F11, D156 T10). Its rules are in
  [What a recorded touch adds](#what-a-recorded-touch-adds).
- **`gpu`**, from v1.15, is the lease document's member of that name
  ([lease-api.md](lease-api.md#fields)), `l4` or `l40s`, on the record of every lease created with
  `create --gpu`, in every state, and on no other (D206 G2). Its rules are in
  [What a GPU lease adds](#what-a-gpu-lease-adds).
- **`class`**, from v1.15, is the lease document's member of that name
  ([lease-api.md](lease-api.md#fields)), `c`, `m` or `r`, on the record of every lease created with
  `create --class`, in every state, and on no other (D206 G4c). Its rules are in
  [What a class lease adds](#what-a-class-lease-adds).
- **`disks_end`, `retain`, `silent` and `continues`** record [when a hold ends](#when-a-hold-ends)
  from v1.25. They MUST NOT reach any output.
- **`fast_scratch`** is [what fast scratch adds](#what-fast-scratch-adds), from v1.22.
- **`memory_gib`** and **`disks`**, from v1.16, are the lease document's members of those names
  ([lease-api.md](lease-api.md#fields)), on the record of every lease created with `create --memory` or `create --disk`,
  in every state, and `memory_gib` on that of a lease created with a plan too, but one that is `plan_too_large`, and on no
  other (D217, D219). Their rules are in
  [What a lease's memory and disks add](#what-a-leases-memory-and-disks-add).
- **`label`**, from v1.15, is the lease document's member of that name
  ([lease-api.md](lease-api.md#fields)), a [label](lease-api.md#label) in its normalized form, on the record of every
  lease created with `create --label`, in every state, and on no other (D210 Y9). Its rules are in
  [What a label adds](#what-a-label-adds).
- **`for`**, from v1.20, is the lease document's member of that name, a [project](lease-api.md#project) name in its
  normalized form, on the record of every lease created with `create --for`, in every state, and on no other (D248). Its
  rules are in [What `for` adds](#what-for-adds).
- **`ssh.user` in a record MUST match the state schema's pattern**, a lowercase letter or `_`, then
  up to 31 lowercase letters, digits, `_` or `-`. That is narrower than lease-api.md's `ssh.user`
  ([lease-api.md](lease-api.md#fields)), and the record's pattern is the one that binds, because
  every record is checked against the schema before it is written. The two stay as they are
  ([driver.md Q16](driver.md#open-questions), closed): the output's wider pattern is what a caller
  MUST accept, so that a later host needs no new contract version, and the record's narrower one is
  what a v0 driver's user MUST match. `ubuntu` matches both.
  - **From v0.12 the driver writes `ubuntu` for a lease on either Linux platform, `linux/arm64` or
    `linux/amd64`, and `agent` for a lease on `windows/amd64`**, the Windows host's one local user
    (D95; architect, 2026-11-26, for v0.12-T01, pin P19). `agent` matches both patterns, so the
    state schema's pattern does not change, and a program built before v0.12 reads a record of
    either. The schema does not check that a record's user goes with its platform; the driver
    writes it so.
- **Every other member a record shares with the lease document has the output schema's pattern**
  ([`lease.output.schema.json`](../schemas/lease.output.schema.json)): a reason's message does not
  start with a space, and `reasons` holds each code at most once.
- **Every time is a string in the contract's form, `YYYY-MM-DDTHH:MM:SSZ`**
  ([lease-api.md](lease-api.md#times)), and a reader MUST keep it as that string, not reparse and
  rewrite it.
- **A time that matches the pattern but names no real instant**, such as `2026-02-30T00:00:00Z` or
  an hour of 24, **makes the file not valid**, as one that fails its schema does (architect,
  2026-11-19, gap FA-10). Every lease command then fails with `internal`, "could not be read", and
  changes nothing. A leap second, `:60`, is not a real instant in UTC as agentspace counts it, and
  is refused the same way.

**What each stored state carries** (the schema checks each):

| Stored state | Required | Forbidden |
|---|---|---|
| `pending` | The common fields | `expires_at`, `released_at`, `ssh`, `reasons` |
| `ready` | The common fields, `expires_at`, `ssh` | `released_at`, `reasons` |
| `released` | The common fields, `released_at` | `ssh`, `reasons` |
| `unsatisfiable` | The common fields, `reasons` | `expires_at`, `released_at`, `ssh` |

The common fields are `id`, `project`, `state`, `platform`, `profile`, `size`, `ttl_seconds` and
`created_at`. A `released` record keeps `expires_at` when the lease was ever `ready`, and has none
when it was released from `pending`. **`sized_for` and `plan` are neither required nor forbidden
by a state**: a plan lease's record carries both in every state, and every other record carries
neither. **Nor is `plan_source`, from v0.11**: a board lease's record carries it in every state,
beside `sized_for` and `plan` ([What a plan lease adds](#what-a-plan-lease-adds); architect,
2026-11-25, for v0.11-T01, pin P7). **Nor is `resident`, from v1.2**: a resident lease's record
carries it in every state ([What a resident lease adds](#what-a-resident-lease-adds); architect, 2026-12-05, for v1.2-T04,
pin P7). **Nor is `touched_at`, from v1.05**: any record MAY carry it, in every state
([What a recorded touch adds](#what-a-recorded-touch-adds)). **Nor is `gpu`, from v1.15**: a GPU lease's
record carries it in every state ([What a GPU lease adds](#what-a-gpu-lease-adds)), **nor is `class`**, a class
lease's ([What a class lease adds](#what-a-class-lease-adds)), **nor is `label`**, on a record of any kind
([What a label adds](#what-a-label-adds)), **nor is `for`, from v1.20** ([What `for` adds](#what-for-adds)), **nor is `fast_scratch`, from v1.22**, **nor are `memory_gib` and `disks`, from v1.16**, on a record of any kind
([What a lease's memory and disks add](#what-a-leases-memory-and-disks-add)). **An `unsatisfiable` record whose
`reasons` hold `plan_too_large` has rules of its own**
([What a plan lease adds](#what-a-plan-lease-adds)).

**The driver is kept for as long as the lease is (#0041, point 2).** `renew` and `release` hand it
back to the driver that placed the lease ([lease-api.md](lease-api.md#agentspace-lease-renew),
[driver.md](driver.md#the-drivers-name)). These rules are the architect's ruling on #0041's second
point (2026-11-18):
- **Writing: `driver` MUST be written on every record that is ever `ready`.** `create` MUST write
  it on every record it appends, whatever its state, so a record carries it from the moment it is
  written; the prototype does. A record that moves from `pending` to `ready` MUST keep it.
- **Reading: in contract v0, a stored `ready` or `released` record with no `driver` MUST be read as
  placed by the v0 default driver**, the one `create` places with, named `ec2` in v0. `renew` and
  `release` MUST hand such a record to that driver, rather than fail. The schema allows a record
  without `driver` so that such a record stays valid. The prototype fails a renew or release of a
  stored `ready` record without it, with `internal`
  ([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).
- **`renew` and `release` MUST NOT add `driver` to a record that lacks it**, and MUST NOT change or
  remove it on a record that has it. So a record without it stays one, and a reader of it applies
  the rule above every time.
- **A `renew` or `release` of a record whose `driver` names no driver the reader knows MUST fail
  with `internal`, change nothing, and its message MUST NOT name the stored driver** (D1;
  [lease-api.md](lease-api.md#exit-codes-and-errors)). The prototype's message names it.
- **A `pending` or `unsatisfiable` record without `driver`** needs none: `release` of a `pending`
  record without one asks no driver, and nothing asks one about an `unsatisfiable` record
  ([driver.md](driver.md#release-a-lease)).

**How each command changes it:**
- **`create`** appends one record. It writes `id`, `project`, from v1.23 `host`, then `state`, `platform`, `profile`,
  `size`, then, from v0.10, `sized_for` for a lease created with a plan, then, from v1.2,
  `resident` for a lease created with `--resident`, or from v1.15 `gpu` for one created with `--gpu` or `class` for one created with `--class`, then, from v1.16, `memory_gib` for a lease created with `--memory` or with a plan that a size holds, and `disks` for one created with `--disk`, then `fast_scratch` for one created with `--ephemeral-local-nvme`, then, from v1.20, `for` for a lease created with `--for`, then, from v1.15, `label` for a lease created with `--label`, then
  `ttl_seconds` and
  `created_at`, then `expires_at` and `ssh` for a `ready` lease or `reasons` for an `unsatisfiable`
  one, then `driver`, then, from v0.10, `plan` for a lease created with a plan
  ([What a plan lease adds](#what-a-plan-lease-adds)). **An `unsatisfiable` lease's record is all
  `create` writes**: it carries `driver`, no file is made for it, and no CA check is run. **From
  v0.10 a `plan_too_large` lease's record is written the same way**, and `create` asks no driver
  to place it (architect, 2026-11-24, for v0.10-T01, pin P26 as amended). **From
  v0.07 a `pending` lease's record is all `create` writes too** (D48): the common fields and
  `driver`, and no file. **`create` checks the CA before it answers `pending`**, by the five checks
  of [Its checks](#its-checks), as before it issues, and a CA that fails them fails `create` as for
  a `ready` lease, writing no record (architect, 2026-11-20, for v0.07-T01). It is answered for a project whose host is not `ready`, and an
  `unsatisfiable` lease with the one reason `no_capacity` for a project that is on [the project
  list](#the-project-list) but has no host on the lease's platform and is not approved for it (D54,
  D91); which answer `create` gives is
  [driver.md](driver.md#where-it-places-a-lease)'s. **From v0.12 "its host" is the host of the
  lease's project on the lease's platform** (D91; architect, 2026-11-26, for v0.12-T01, pin P23).
  **From v1.13 a `create` for a project that has no host there and is not on the list writes
  nothing**: it fails with `unknown_project`, and no lease is recorded, where until then it was a
  `no_capacity` lease too ([lease-api.md, The project check](lease-api.md#the-project-check); D191 U1).
- **A provisioning run, through the EC2 driver's `place_pending`, changes a `pending` record to
  `ready`** (D48; architect, 2026-11-20, for v0.07-T01). **It takes [the lease state
  lock](#the-lease-state-lock) once for each lease it places, and re-reads the file each time**
  (architect, 2026-11-20, for v0.07-T01): under the lock it re-reads the file, issues that lease's credential and
  alias as [Creation, in order](#creation-in-order) says, and then, in one write, sets `state` to
  `ready` and adds `expires_at` and `ssh`, before it releases the lock and takes it again for the
  next lease. So no hold spans several placements. It keeps every other member as it was: `id`,
  `project`, `platform`, `profile`, `size`, `ttl_seconds`, `created_at` and `driver`, and, from
  v0.10, `sized_for` and `plan` (architect, 2026-11-24, for v0.10-T01, pin P17), from v0.11
  `plan_source` (architect, 2026-11-25, for v0.11-T01, pin P7), from v1.2 `resident`
  (architect, 2026-12-05, for v1.2-T04, pin P7), from v1.05 `touched_at` (D156 T10), and from v1.15
  `gpu` (D206 G2), `class` (D206 G4c) and `label` (D210 Y9), from v1.16 `memory_gib` and `disks` (D217), from v1.22 `fast_scratch` (D257) and from v1.20 `for` (D248).
  **A record
  that is not `pending` when the run re-reads the file for it under the lock is skipped, and never
  changed by the run**, so a lease released meanwhile is never placed. Which leases it places, and in what steps, is
  [driver.md](driver.md#place_pending)'s.
- **From v0.09 the same `place_pending` also changes a `pending` record to `unsatisfiable`**
  (D68's change note; architect, 2026-11-23, for v0.09-T01, pin P1 and the cross-spec ruling for
  this page): a `pending` lease the host the run leaves does not meet, when a live `ready` lease
  holds the host, is answered `unsatisfiable` with the one reason `no_capacity`. Under the lease
  state lock, taken and re-read for that lease as for a placement, it sets `state` to
  `unsatisfiable` and adds `reasons`, in one write, and keeps every other member as it was, `driver`
  included, from v0.10 `sized_for` and `plan` (pin P17), from v0.11 `plan_source` (architect,
  2026-11-25, for v0.11-T01, pin P7), from v1.2 `resident` (architect, 2026-12-05, for v1.2-T04, pin P7), and
  from v1.15 `gpu` (D206 G2), `class` (D206 G4c) and `label` (D210 Y9), from v1.16 `memory_gib` and `disks` (D217), from v1.22 `fast_scratch` (D257) and from v1.20 `for` (D248); it adds no
  `expires_at` and no `ssh`. A record that is not `pending` at that re-read is
  skipped, as above. Which leases it answers so, and the reason's message, are
  [driver.md](driver.md#place_pending)'s; the files it removes for such a lease are its own
  leftovers, as driver.md says (pin P21).
- **`created_at` and the certificate's issue time are separate readings of the clock**, each
  truncated to the whole second, and either MAY come first
  ([lease-api.md](lease-api.md#fields)). The prototype reads `created_at` after signing.
- **`renew`** sets `expires_at` to the new certificate's valid-before time and `ttl_seconds` to the
  TTL used, and from v1.05 `touched_at` to the time it runs (D156 T10), and changes nothing else,
  `sized_for` and `plan` included (pin P17), from v0.11 `plan_source` (architect, 2026-11-25, for
  v0.11-T01, pin P7), from v1.2 `resident` (architect, 2026-12-05, for v1.2-T04, pin P7), and from v1.15
  `gpu` (D206 G2), `class` (D206 G4c) and `label` (D210 Y9), from v1.16 `memory_gib` and `disks` (D217), from v1.22 `fast_scratch` (D257) and from v1.20 `for` (D248).
  Without `--ttl` the TTL used is the record's own `ttl_seconds`, a resident lease's included.
- **`lease touch`**, from v1.05, sets `touched_at` to the time it runs, on a `ready` record that
  has not expired or a `pending` one, and changes nothing else (D153 F11, D156 T10). On any other
  record it writes nothing ([lease-api.md](lease-api.md#agentspace-lease-touch)).
- **`release` of a stored `ready` or `pending` record** sets `state` to `released`, adds
  `released_at`, and removes `ssh`, keeping `expires_at`. From v1.25 a release also records
  [the disk terms](#when-a-hold-ends). Except for an explicit release after silence before expiry,
  **`release` of a `released` record** changes nothing in it, keeping its first `released_at`, though it removes the files a failed
  release left, which the prototype does not
  ([Release, and what it leaves](#release-and-what-it-leaves)). **`release` of an
  `unsatisfiable` record** changes nothing. **Every `release` keeps `sized_for` and `plan` as they
  were** (pin P17), **from v0.11 `plan_source`** (architect, 2026-11-25, for v0.11-T01, pin
  P7), **from v1.2 `resident`** (architect, 2026-12-05, for v1.2-T04, pin P7), **from v1.05
`touched_at`** (D156 T10), **from v1.15 `gpu`** (D206 G2), **`class`** (D206 G4c) **and `label`** (D210 Y9), **from v1.16
`memory_gib` and `disks`** (D217), **from v1.22 `fast_scratch`** (D257) **and from v1.20 `for`** (D248).
- **`get` and `list` MUST NOT write it, and the keeper, the ProxyCommand and the guard MUST NOT
  write it either** (the guard's: D56). `get`'s `check_pending` MAY start a provisioning run, which writes it later in a
  process of its own ([driver.md](driver.md#check_pending)); `get` itself never does (card #0143,
  D48).
- **This page requires no single reading of the clock per command.** The prototype reads it
  separately for the expiry check, for `released_at` and for the state it prints, each truncated
  to the second; how `expired` is decided is [lease-api.md](lease-api.md#states)'s.

**Its bytes:**
- **Written as UTF-8 without a byte order mark, as compact JSON with no whitespace outside
  strings, followed by one line feed (LF).** The prototype writes members in the order above;
  a reader MUST NOT depend on member order.
- **Read tolerantly (D20):** a reader MUST accept a leading UTF-8 byte order mark and any amount of
  JSON whitespace. Bytes that are not valid UTF-8 make the file invalid.
- **An object that names one member twice**, such as a record with two `id` members, **makes the
  file not valid**, whichever value a JSON parser would keep (architect, 2026-11-19, for
  E0.05-T01-S03): it could mean two things, and tolerance covers form, never meaning (D20). A
  number written with a fraction of zero, such as `3600.0` for an integer member, is form only:
  it is accepted, and written back as `3600`.
- **Replaced atomically** ([Replacing a file](#replacing-a-file)), through a temporary file named
  `leases.json.<hex>.tmp` in the same folder, written through to the disk and flushed before the
  rename. A command that changes it MUST hold [the lease state lock](#the-lease-state-lock) from
  before it reads the file until after the rename.
- **Checked against the schema, and for IDs that repeat, on every read and before every write.** A
  file that does not validate makes every lease command fail with `internal` and change nothing,
  and a change that would not validate is not written
  ([lease-api.md](lease-api.md#exit-codes-and-errors)).

**Something at `leases.json` that is not a file, such as a folder, or a file that cannot be
opened, is not a missing file** (architect, 2026-11-19, gap FB-21). Every lease command, `get` and
`list` included, fails with `internal`, "could not be read" with its own `<why>`
([lease-api.md](lease-api.md#messages)), and changes nothing. A changing command finds that before
it asks any driver anything.

**A missing file means no leases**, to every reader but the guard and `status -All` (below), and never while the file is
being replaced ([A file that is being replaced](#a-file-that-is-being-replaced)). The
first command that changes leases creates the state folder, if needed, and the file. No command deletes the file, and no command forgets a lease in v0
([lease-api.md](lease-api.md#states)). **Access rules:** inherited.

**Who reads it:** every lease command; a provisioning run, under the lock; and the keeper and the
ProxyCommand, which read it without taking the lock and never write it
([keeper.md#locks](keeper.md#locks); [operator.md, The ProxyCommand](operator.md#the-proxycommand)).
**From v0.09 the EC2 driver's place reads it too, read-only, under its caller's lock**: `create`
holds the lease state lock while it calls the driver, and place reads the project's live `ready`
and `pending` leases from the file as that caller read it, and never writes it (D66; architect,
2026-11-23, for v0.09-T01, the cross-spec ruling for this page;
[driver.md, On a `ready` host](driver.md#on-a-ready-host)); from v0.12 those of the project on the
lease's platform alone (D91). **A provisioning run's deploy step reads
it once, read-only, under [the lease state lock](#the-lease-state-lock), which it takes itself**,
to find the type its project's leases need, and releases the lock before any call to AWS
([The instance type](#the-instance-type); architect, 2026-11-23, for v0.09-T01, pin P26, which
replaces pin P13's read without the lock). Unlike the guard, it takes a missing file for no
leases; like the guard, it MUST NOT take a file that is not valid, or that cannot be read, for no
leases, and fails its step instead.
**From v0.08 the guard and `status -All` read it too, read-only and without the lock** (the
[guard](operator.md#guard) reads it again under the lock before a stop, a data disk end or a boot disk step), as the
keeper does, to find which leases are live ([Live leases and the lease
horizon](#live-leases-and-the-lease-horizon); architect, 2026-11-21, for v0.08-T01, pin P18).
**The guard and `status -All` MUST NOT take a file that is not valid, or that cannot be read, for
no live lease**, and neither takes a missing one for no leases
([Live leases and the lease horizon](#live-leases-and-the-lease-horizon)).
The ProxyCommand reads it to find the lease its argument is the alias of, and so whether to
refuse the connection and which host that lease is on
([Which host a connection reaches](#which-host-a-connection-reaches)), and, from v1.08 and for
either kind of alias, again before it starts a stopped host, which it does only for a live lease of
that host ([operator.md, A host starts only for a live
lease](operator.md#a-host-starts-only-for-a-live-lease); D171 G1). **From v0.11 a record is
the argument's when the alias built from its stored `project` and `id`,
`agentspace-<project>-<first 8 characters of id>`, is the argument, in any state, or when it is
stored `ready` and its `ssh.host_alias` is the argument**, both compared exactly; until v0.11 only
the second (architect, 2026-11-25, for v0.11-T01, pins P21 and P22; [operator.md, From the
ProxyCommand](operator.md#from-the-proxycommand)). **A reader that finds the file missing, or not
valid, reads no lease from it**; what the ProxyCommand then does is operator.md's.

### What a plan lease adds

**From v0.10 the record of a lease created with `--plan` keeps what the lease was sized for, and
the plan it was sized from** (D74, D75; D81's pinned `Record`; architect, 2026-11-24, for
v0.10-T01, pins P10, P17, P25 and P29, and pin P26 as amended). A lease created without a plan has
neither member, and its record is what v0.09 wrote for it, byte for byte.

**`sized_for`** has the lease document's form ([lease-api.md](lease-api.md#fields)), and the state
schema checks it as the output schema does (pin P10). It is an object with these members, and no
others:

| Member | Required | Value |
|---|---|---|
| `plan` | No | The plan's `name`, in the form of a name in a plan: 1 to 64 printable ASCII characters with no space at either end, `^[!-~]([ -~]{0,62}[!-~])?$(?!\n)` (pin P2). Omitted when the plan's `name` is absent or `null` (pin P21), and never `null` itself |
| `turn` | Yes | The `name` of the plan's busiest turn, in the same form, the first such turn on a tie (D74) |
| `agents` | Yes | That turn's agents at once, its dev lead counted (D74): an integer from 2 to 1025 |

**`plan`** is the plan document, whole, a JSON object, as `create` parsed it from the `--plan` file
(pins P17 and P25):
- **It is stored compactly, as `serde_json` re-serializes the parsed document with
  `preserve_order`, the workspace's feature**: in the file's member order, with the file's
  whitespace and any byte order mark gone, and its strings re-escaped. **So the stored bytes MAY
  differ from the file's**, and a reader MUST NOT depend on their matching. Every string a plan's schema
  allows is printable ASCII, which the re-escaping never lengthens, so the stored plan is never
  longer than the file it was read from.
- **A `null` the plan held for its `name`, or for a subagent's `after`, is kept as parsed**, and
  means absent there, as it does in the plan (pin P21).
- **Its form is the plan document's**, `schemas/plan.input.schema.json`, whose `$defs` the state
  schema copies, as every schema copies the parts it shares (D76). **What no schema can check**, a
  cycle in `after`, an `after` that names no subagent of its story, a name given twice and the
  file's size ([lease-api.md](lease-api.md)), **was checked by `create` before it wrote the
  record, and is not checked again when the file is read**: a record whose plan breaks one of
  them, which only a person's edit can make, leaves the file valid.
- **It is kept in the record only, and MUST NOT reach any output** (pin P25): no lease command
  prints it, and no program prints or logs it, or a `model` or `effort` in it (D74). In code it is
  D81's `Record.plan`, which `record_value` writes into the stored record and `base_members`, which
  feeds the lease document, never holds; `sized_for` is in both (pin P25).
- **No sizing reads it** (D27, D73, D74): it is kept for D27's later use of each subagent's model
  and effort.

**The two come together, with `driver`** (architect, 2026-11-24, for v0.10-T01, pin P26 as
amended). **`driver` is optional on a record in general** (#0041, point 2;
[The lease state file](#the-lease-state-file)), **and required on every record that holds
`sized_for` or `plan`**, and so on every `plan_too_large` record. A record holds `sized_for` if and
only if it holds `plan`, and one that holds them holds `driver` too, since every record `create`
writes carries it and only `create` of v0.10 or later writes these two. The schema refuses
`sized_for` without `plan`, `plan` without `sized_for`, and either without `driver`.

**A `plan_too_large` record** (D75, as D81 changed it; pin P10; architect, 2026-11-24, for
v0.10-T01, pin P26 as amended):
- **Its `state` is `unsatisfiable`, and its `reasons` hold `plan_too_large` alone**, never beside
  another reason and never twice. The reason's message is [lease-api.md](lease-api.md#fields)'s.
- **Its `size` is `xl`**, the largest size a plan takes (D193), and it keeps `sized_for` and `plan`, as every plan
  lease's record does.
- **It carries `driver`, which is optional on a record in general and required on every record
  that holds `sized_for` or `plan`, and so on this one** (architect, 2026-11-24, for v0.10-T01, pin
  P26 as amended): `create` resolves the
  driver, failing first, as it does for any lease, when there is none, records its name, and never
  calls its place. No driver is asked about such a lease afterwards, since none is asked about an
  `unsatisfiable` one ([driver.md](driver.md#release-a-lease)).
- **The schema refuses `plan_too_large` beside another reason, twice, in a record that is not
  `unsatisfiable`, with a `size` other than `xl`, or without `sized_for`.**

**Only `create` writes them, once, in the record it appends** (pin P17). `renew`, `release`, and a
provisioning run's `place_pending`, placing a lease or answering it `unsatisfiable`, keep both
exactly as they read them ([The lease state file](#the-lease-state-file)). **No writer adds them to
a record, changes them or removes them, and a record is never rewritten to drop them.**

**`plan_source`, from v0.11, is one more optional member of a record that holds a `plan`** (D86,
D87, D89; architect, 2026-11-25, for v0.11-T01, pin P7). It says which board card the plan was read
from, and is on a lease created with `create --board --epic` and on no other:
- **It is an object with three members, all required, and no others:** `board`, the board's ID, a
  lowercase UUID, `^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$(?!\n)`; `ticket`,
  the epic card's ticket number; and `revision`, the card's revision at the read. **`ticket` and
  `revision` are integers from 1 to 9007199254740991**, and `null` is never accepted for the member
  or for any of its three.
- **It is present only on a record that holds a `plan`**, so a record that holds it holds `sized_for`
  and `driver` too. A lease created with `--plan <file>`, and a lease created without a plan, has
  none. **That `plan_source` is on a board lease alone is `create`'s rule, not the schema's**
  (architect, 2026-11-25, for v0.11-T01, pin P15). The schema refuses `plan_source` without `plan`,
  and cannot refuse a `plan_source` beside a plan that came from a file, since the record does not
  say where a plan came from: `create` alone decides.
- **Only `create` writes it, once, in the record it appends**, as it writes `plan` (architect,
  2026-11-24, for v0.10-T01, pin P17).
  `renew`, `release` and a provisioning run keep it exactly as they read it, and no writer adds it
  to a record, changes it or removes it.
- **It MUST be written after `plan`, before any disk terms**, as v0.10 placed `sized_for` right after
  `size`, the order of [lease-api.md, Fields](lease-api.md#fields), and `plan` after `driver`, the
  last member then (the dev lead, 2026-11-25, for v0.11-T01; the sample
  [`leases.state.plan-source.json`](../schemas/state/samples/leases.state.plan-source.json) orders
  it so). This fixes a record's bytes. A record without it is written as v0.10 wrote it, since an
  absent member adds no bytes. A reader MUST NOT depend on member order.
- **It reaches no output** (D87): no lease command, log or error prints it, as for `plan`. **It
  never holds the token, the base URL or anything else of the board's receipt**; the board's ID, a
  ticket and a revision are all it keeps. **No program reads it for any decision**, and no sizing
  does.

**The file grows with every plan lease** (pin P29). Each lease created with a plan adds up to one
plan to the lease state file, at most 262144 bytes, the plan file's largest size (pin P1), and no
command forgets a lease ([The lease state file](#the-lease-state-file)), so the file keeps that
growth for as long as it exists. **The growth is accepted in v0.10**: every lease command reads the
whole file and checks it against its schema, and every changing command writes it whole, as
before.

**Its form, and programs built before v0.10** (D77's last bullet; architect, 2026-11-24, for
v0.10-T01, pin P27):
- **Both members are optional, and `null` is never accepted for either**, nor for `sized_for`'s
  `plan`.
- **The file's `version` stays `0`** (pins P17 and P25). A program built before v0.10 refuses a
  lease state file that holds `sized_for`, `plan` or the reason `plan_too_large` as not valid, by
  its schema, rather than reading it without them, and so never writes such a file back without
  them: each of its lease commands fails with `internal`, "could not be read", and changes nothing,
  as for any file that is not valid ([The lease state file](#the-lease-state-file)); its keeper
  logs that it cannot read the file and keeps every holder as it is; and its guard stops no host
  ([Live leases and the lease horizon](#live-leases-and-the-lease-horizon)).
- **So v0.10's programs MUST be installed together**, as the host registry's
  [`last_success_at`](#the-last-success) requires too. The install is the README's
  ([README](../README.md#install-it)). **A return to v0.09's programs after a plan lease was
  created needs `sized_for` and `plan` removed by hand from every record that holds them, and
  every record whose `reasons` hold `plan_too_large` changed or removed by hand** (pin P27): v0.09's
  schema knows no such reason, and no command forgets a lease.
- **`plan_source`, from v0.11, is the same case, one version later** (architect, 2026-11-25, for
  v0.11-T01, pin P15; the record's schema allows
  no member it does not list, so it refuses a record that holds `plan_source` as it refuses one
  that holds `sized_for`, with `version` still `0`). A program built before v0.11 refuses a lease
  state file that holds one, and each of its lease commands fails with `internal`, "could not be
  read", as above. **So v0.11's programs MUST be installed together, and a return to v0.10's
  programs after a lease was created with `--board` needs `plan_source` removed by hand from every
  record that holds it.** The `plan` beside it stays, since v0.10's schema knows it.

### What a resident lease adds

**From v1.2 the record of a lease created with `create --resident` says so** (D138 R1 to R3, as
D139 E2 amended R1; architect, 2026-12-05, for v1.2-T04, pins P6 and P7). A lease created without it has no such member,
and its record is what v1.0 wrote for it, byte for byte.

**`resident`** is the lease document's member of that name ([lease-api.md](lease-api.md#fields)):
- **It is `true`, the JSON literal, and nothing else.** A record that is not resident has no
  `resident` member: `false`, `null` and any other value make the file not valid, as any value
  outside the schema does ([The lease state file](#the-lease-state-file)). **A reader MUST read a
  missing member as not resident**, so every record written before v1.2 stays valid and means
  what it meant.
- **It stands right after `size`**, where a plan lease's `sized_for` stands, since no record holds
  both, and before `ttl_seconds`. This fixes a record's bytes; a reader MUST NOT depend on member
  order (architect, 2026-12-05, for v1.2-T04, pin P6).
- **A resident record holds no `sized_for`, `plan` or `plan_source`, and its `size` is `xs` or
  `m`, or from v1.15 `xl` when its `platform` is `windows/amd64`** (D139 E2, D206 G4b): `create --resident`
  takes no plan and no other size, and its default on that platform is `xl`
  ([lease-api.md, Size](lease-api.md#size)). The schema refuses each. **A program built before that
  refuses a file that holds a resident `xl` record**, as one built before v1.2 refuses `resident`, below. It carries
  `driver`, as every record `create` writes does.
- **Only `create` writes it, once, in the record it appends** (architect, 2026-12-05, for v1.2-T04, pin P7). `renew`,
  `release`, and a provisioning run's `place_pending`, placing a lease or answering it
  `unsatisfiable`, keep it exactly as they read it. **No writer adds it to a record or removes
  it**, and a record is never rewritten to drop it.
- **It reaches every lease document of its lease**, `create`'s, `get`'s, `renew`'s, `release`'s
  and each of `list`'s, as stored, in every state, `expired` included (D138 R3). It is how a
  reader tells a resident lease from another. The keeper's idle backstop read it from
  `agentspace lease list`'s document from #0353 (D138 R4); from #0432 it reads this file's
  records and treats a resident lease as any other (D153 F10; D156 T10).

**Its form, and programs built before v1.2** (D138 R2 and R3, as the architect ruled R3 for #0352,
2026-12-05, which keeps R2's design and replaces pin P8): **the file's `version` stays `0`.** A
program built before v1.2 refuses a lease state file that holds `resident` as not valid, by its
schema, which allows no member it does not list, as one built before v0.10 refuses `sized_for`
([What a plan lease adds](#what-a-plan-lease-adds)): each of its lease commands fails with
`internal`, "could not be read", and changes nothing; its keeper logs that it cannot read the file;
its guard stops no host; and its `agentspace-ssh-proxy` refuses the file, so no lease's connection
can be made through it.
- **At the install, every program that links `agentspace-state` MUST be installed in one step**
  (D138 R3, ruled for #0352): `cargo tree -i agentspace-state` lists them, the lease CLI, the
  operator, `agentspace-ssh-proxy` and the keeper among them. None of them is installed while
  another is still a build from before v1.2, since the first resident lease would break each one
  left behind.
- **A rollback to a build from before v1.2 first removes every `resident` member from the state
  file by hand** (D138 R3, ruled for #0352), from every record that holds one, before any program of
  that build is installed. No command forgets a lease or removes the member, and the record of a
  resident lease without it is the record of a plain lease of the same size, which such a build
  reads.
- **The member is not part of the lease contract's versioning**, which this file is not part of
  either ([lease-api.md, Schemas](lease-api.md#schemas)); the lease document's `resident` is
  contract v3's ([lease-api.md, Changes from v2](lease-api.md#changes-from-v2)).

### What a recorded touch adds

**From v1.05 a record MAY carry the time its lease last proved life from the laptop** (D153 F11,
D156 T10). RFC 2119 keywords; the capitals are load-bearing. A record without it is what v1.2 wrote,
byte for byte.

**`touched_at`** is one more member, as `driver` is:
- **It is a time in the record's form, `YYYY-MM-DDTHH:MM:SSZ`**, the state schema's `time`, as
  `created_at` is. `null`, a number, another form and a time that names no real instant each make
  the file not valid ([The lease state file](#the-lease-state-file)).
- **It stands right after `created_at`**, before `expires_at`. This fixes a record's bytes; a reader
  MUST NOT depend on member order.
- **A reader MUST read a missing member as the record's `created_at`**, so a record written before
  v1.05 has its creation as its proof. A writer that finds none MUST NOT add one but by the rules
  below, and writes such a record back without it, byte for byte.
- **It is in this file alone.** It MUST NOT reach the lease document, the list document, an error
  document or any other output: a new output field would be contract v4
  ([lease-api.md, Versioning](lease-api.md#versioning)). The state schema holds it; no output
  schema does.
- **Any record MAY carry it**, in every state, a resident lease's and a plan lease's included. No
  state requires or forbids it.

**Who writes it** (D156 T10):
- **`create` MUST write it as its `created_at`**, the same string, in the record it appends, so a
  new lease has an hour to be used (D153 F11).
- **`renew` and `lease touch` MUST write the time they run**, read as `created_at` is, truncated to
  the whole second, and change nothing else for it.
- **`release` and a provisioning run's `place_pending` MUST keep it exactly as they read it**, as
  they keep `resident`, and MUST NOT add it to a record that lacks it.

**Who reads it:** the keeper's proof-of-life check, which takes the newest `touched_at` (or
`created_at` where it is absent) of a host's live leases as that host's recorded proof
([keeper.md, A host's proof of life](keeper.md#a-hosts-proof-of-life)). From #0680 (D252 A2) it first
judges each `pending` lease by that lease's own alone ([keeper.md, A check](keeper.md#a-check), step 2).
Nothing else reads it.

**What a touch or a renew also does from v1.08, and what it does not** (D171 G4, D172 K6; E1.08-T01-S02,
#0469): the time above is recorded on the caller's machine, and a `lease touch` or a `lease renew`
of a `ready` lease then also makes one ssh connection to the lease's host, on a Linux host from
v1.08 and on a `windows/amd64` host from v1.15 (D206 W4a), once the record is written and the lease
state lock is free ([lease-api.md, `touch`](lease-api.md#agentspace-lease-touch)). The host's proof
file is stamped on that connection, by `/etc/ssh/sshrc` on a Linux host and by the host's own stamp
program, which the connection runs, on a Windows one, so the proof is on the host too, where the host's own proof
stop reads it. **The connection writes nothing to this file:** `touched_at` is the same string
whether the host was reached or not, and a host that could not be reached is one warning line on
stderr and no change to a record. **A `pending` lease starts no connection**, so for it a touch is
still a time in this file alone, as v1.05 made it.

**Its form, and programs built before v1.05:** **the file's `version` stays `0`.** A program built
before v1.05 refuses a lease state file that holds `touched_at` as not valid, by its schema, as one
built before v1.2 refuses `resident` ([What a resident lease adds](#what-a-resident-lease-adds)).
- **At the install, every program that links `agentspace-state` MUST be installed in one step**,
  as for `resident`: `cargo tree -i agentspace-state` lists them.
- **A rollback to a build from before v1.05 first removes every `touched_at` member from the state
  file by hand**, before any program of that build is installed. A record without it is the record
  such a build wrote.

### What a GPU lease adds

**From v1.15 the record of a lease created with `create --gpu` says which GPU it asked for** (D206 G1,
G2; #0544). RFC 2119 keywords; the capitals are load-bearing. A record without it is what v1.14 wrote,
byte for byte.

**`gpu`** is the lease document's member of that name ([lease-api.md](lease-api.md#fields)):
- **It is `l4` or `l40s`, and nothing else.** `null` and any other value make the file not valid
  ([The lease state file](#the-lease-state-file)). **A reader MUST read a missing member as no GPU
  asked.**
- **It stands right after `size`**, and before `ttl_seconds`. This fixes a record's bytes; a reader MUST
  NOT depend on member order.
- **A record that holds it holds no `sized_for`, `plan`, `plan_source` or `resident`**, since `--gpu` goes
  with neither a plan nor `--resident`. The schema refuses each. It ties `gpu` to no platform or size:
  an `unsatisfiable` record keeps what was asked.
- **Only `create` writes it, once, in the record it appends.** `renew`, `touch`, `release` and a
  provisioning run's `place_pending` MUST keep it exactly as they read it, and MUST NOT add it to a
  record that lacks it.

**Its form, and programs built before v1.15** (D206 G2, G2a): **the file's `version` stays `0`.** A program
built before v1.15 refuses a lease state file that holds `gpu` as not valid, by its schema, as one built
before v1.2 refuses `resident` ([What a resident lease adds](#what-a-resident-lease-adds) says what each
program then does).
- **At the install, every program that links `agentspace-state` MUST be installed in one step**, as for
  `resident`, **and the keeper program MUST be running on the new build before the first GPU lease is
  made**: one still running on an older build reads this file with its own schema
  ([operator.md, A lease state file that holds a GPU lease](operator.md#a-lease-state-file-that-holds-a-gpu-lease)).
- **A build older than v1.15 MUST NOT be installed again while any record holds `gpu`**, a `released` one
  included, since no command forgets a lease. The same section says how that is undone.

### What a class lease adds

**From v1.15 the record of a lease created with `create --class` says which class it asked for** (D206 G4c;
#0574). RFC 2119 keywords; the capitals are load-bearing. A record without it is what a build before #0574
wrote, byte for byte.

**`class`** is the lease document's member of that name ([lease-api.md](lease-api.md#fields)):
- **It is `c`, `m` or, from #0594 (D206 G4f), `r`, and nothing else.** `null` and any other value make the file not valid
  ([The lease state file](#the-lease-state-file)). **A reader MUST read a missing member as no class asked**,
  which is judged by the size's own minimum (D206 G4f), and MUST NOT write `m` in its place.
- **It stands right after `size`**, and before `ttl_seconds`. This fixes a record's bytes; a reader MUST
  NOT depend on member order.
- **A record that holds it holds no `gpu`, `sized_for`, `plan`, `plan_source` or `resident`**, since `--class`
  goes with none of them, **nor, from v1.16, `memory_gib`** (D217 M5). The schema refuses each. It ties `class` to no platform or size: an
  `unsatisfiable` record keeps what was asked.
- **Only `create` writes it, once, in the record it appends**, and every other command keeps it as it does
  `gpu`.

**A program built before #0574 refuses a lease state file that holds `class` as not valid, by its schema**, one
of v1.15 among them, and the file's `version` stays `0`. So the install rules of `gpu` above hold for `class`
too: **the keeper program MUST be running on a build that knows `class` before the first class lease is made,
and a build that does not know it MUST NOT be installed again while any record holds one**
([operator.md, A lease state file that holds a GPU lease](operator.md#a-lease-state-file-that-holds-a-gpu-lease)).
**A build made from #0574 on and before #0594 refuses a `class` of `r` in the same way**, and the same rules hold for it.

### What a label adds

**From v1.15 the record of a lease created with `create --label` says what the lease's host is for** (D210 Y9;
#0586). RFC 2119 keywords; the capitals are load-bearing. A record without it is what a build before #0586
wrote, byte for byte.

**`label`** is the lease document's member of that name ([lease-api.md](lease-api.md#fields)):
- **It is a [label](lease-api.md#label) in its normalized form, and nothing else**: `#` and 4 to 6 digits, the first not
  `0` when there are 5 or 6, from v1.20 alone or with `-` and a word behind it (D248), or a keyword of 1 to 40 letters,
  digits, `.`, `_` and `-` that starts with a letter, which is a word's rule too. `null` and any other value make the file not valid ([The lease state file](#the-lease-state-file)). **A reader MUST read a
  missing member as no label given.**
- **It stands right before `ttl_seconds`**, after `size` and after `sized_for`, `resident`, `gpu` or `class`, from
  v1.16 `memory_gib` and `disks`, from v1.22 `fast_scratch` and from v1.20 `for`, when the record has one. This fixes a record's bytes; a reader MUST NOT depend on member order.
- **A record of any kind MAY hold it**, beside every other member.
- **Only `create` writes it, once, in the record it appends**, and every other command keeps it as it does
  `gpu`. A run that places the lease or answers it `unsatisfiable` keeps it too, and none adds it.

**One thing reads it: the naming of a host in the EC2 console** ([operator.md, The host's name in the EC2
console](operator.md#the-hosts-name-in-the-ec2-console)), by the lease CLI after a `create` that is `ready` and by the
operator after a deploy and in a provisioning run. **It reads this file without the lease state lock, and MUST NOT take
that lock or wait for it.** A file that is missing holds no label. One that cannot be read or is not valid MAY hold one, so
the host's `Name` is then left as it is.

**A program built before #0586 refuses a lease state file that holds `label` as not valid, by its schema**, one
of v1.15 among them, and the file's `version` stays `0`. So the install rules of `gpu` above hold for `label`
too: **the keeper program MUST be running on a build that knows `label` before the first lease with one is made,
and a build that does not know it MUST NOT be installed again while any record holds one**
([operator.md, A lease state file that holds a GPU lease](operator.md#a-lease-state-file-that-holds-a-gpu-lease)).

### What `for` adds

**From v1.20 the record of a lease created with `create --for` says which project the lease's host is for** (D248; #0664),
when that is not the lease's own. RFC 2119 keywords; the capitals are load-bearing. A record without it, and without a word
behind its label's ticket, is what a build before #0664 wrote, byte for byte.

**`for`** is the lease document's member of that name ([lease-api.md](lease-api.md#fields)):
- **It is a [project](lease-api.md#project) name in its normalized form, and nothing else**, and it need not be in the
  project list. `null` and any other value make the file not valid. **A reader MUST read a missing member as none given**,
  and the host is then its own project's.
- **It stands right before `label`**, or without one right before `ttl_seconds`.
- **A record of any kind MAY hold it, only `create` writes it, and one thing reads it**, each as for
  [`label`](#what-a-label-adds). Each of the two is read on its own. **Nothing else MAY take it for the lease's project**,
  which is `project`.

**A program built before #0664 refuses a lease state file that holds `for`, or a `label` with a word behind a ticket, as not
valid, by its schema**, and the file's `version` stays `0`. So the install rules of `gpu` above hold for both: **the keeper
program MUST be running on a build that knows them before the first such lease is made, and a build that does not know them
MUST NOT be installed again while any record holds one**
([operator.md, A lease state file that holds a GPU lease](operator.md#a-lease-state-file-that-holds-a-gpu-lease)).

### What a lease's memory and disks add

**From v1.16 the record of a lease created with `create --memory`, `create --disk` or a plan says what it asked for** (D217,
D219; #0606, #0608). RFC 2119 keywords; the capitals are load-bearing. A record without either is what a build before #0606
wrote, byte for byte.

**`memory_gib`** is the lease document's member of that name ([lease-api.md](lease-api.md#fields)):
- **It is a whole number of GiB from 1 to 65536, and nothing else.** `null` and any other value make the file not
  valid ([The lease state file](#the-lease-state-file)). **A reader MUST read a missing member as no memory asked.**
- **A record that holds it holds no `class`** (D217 M5). The schema refuses the two together.
- **From #0608 a plan lease's record always holds it**, but for one that is `plan_too_large` and was given no `--memory`: what
  the plan asks for, or `--memory`'s when that is larger (D217 M4). A run sizes the host from the record alone, so it
  MUST be there. A plan lease recorded before then has none, and is read as asking for its size's own.

**`disks`** is the lease document's member of that name:
- **It is a list of 1 to 4 disks, in the order they were given.** `null` and an empty list make the file not valid.
  **A reader MUST read a missing member as no disk asked.**
- **A disk is `name` and `gib`, in that order, and no other member**, save that a record of a lease made before v1.17
  that was given a speed also holds `iops` (3000 to 80000), `mbps` (125 to 2000) or both, after `gib`, in that order
  (D230 X3, X4). Neither is ever `null`. A reader MUST take such a record as valid and MUST keep both as read.
  **No program writes either into a new record, and no program acts on them.**
- **The record's platform says what a name is** (D219 N1). Where its OS part is `windows`, a name is a letter, `D` to
  `G`, and `gib` is 32 to 16384. On every other platform a name is a slug and `gib` is 32 to 512.
- **The schema holds a slug's form alone:** 3 to 40 lowercase letters, digits and single hyphens, no hyphen first or
  last, of two words or more. **It does not hold the words that say nothing** (D219 N2), which the create request's
  schema and `create` refuse: a word added to that list later would else make every project's lease file unreadable
  for one stored name. So a reader MUST accept a stored `data-disk`.
- **One record MUST NOT name one disk twice.** A file in which one does is not valid, though the schema can refuse it
  only for a Windows letter: every lease command then fails with `internal`, "could not be read", and changes nothing.
  A change that would write such a record MUST be refused.

**Both members:**
- **They stand after `size`** and after `sized_for`, `resident`, `gpu` or `class` when the record has one,
  `memory_gib` and then `disks`, before `fast_scratch`, `for`, `label` and `ttl_seconds`. This fixes a record's bytes; a reader MUST NOT
  depend on member order.
- **A record of any kind and in any state MAY hold them**, a plan lease's and a resident lease's among them, save
  `memory_gib` beside `class`. A `plan_too_large` record keeps what was asked.
- **They say what was asked, not that it could be met.** An `unsatisfiable` lease keeps them too, and one that asks for more disks than its
  host can have is `pending` first ([driver.md, Unsatisfiable requests](driver.md#unsatisfiable-requests)).
- **Only `create` writes them, once, in the record it appends.** Every other command and a provisioning run MUST keep
  them exactly as read, and MUST NOT add either to a record that lacks it.

**A program built before #0606 refuses a lease state file that holds `memory_gib` or `disks` as not valid, by its
schema**, and the file's `version` stays `0`. So the install rules of `gpu` above hold for both (D206 G2): **the keeper
program MUST be running on a build that knows them before the first lease with either is made, an `unsatisfiable` one
included, since it is recorded too, and a build that does not know them MUST NOT be installed again while any record
holds one** ([operator.md, A lease state file that holds a GPU
lease](operator.md#a-lease-state-file-that-holds-a-gpu-lease)).

### What fast scratch adds

**A lease for local NVMe (`--ephemeral-local-nvme` from v1.25) MUST keep `"fast_scratch":true` in every state** (D257 F2,
D258 P4, #0710). The writer puts it after `disks` and before `for`, in the record and in every lease document.
Without the flag it MUST omit the member, even on a host that has local NVMe. A reader MUST reject any other
value, including `false` or `null`. A record without the member keeps its meaning and its bytes.

The file stays at version `0` and the lease contract at v3. A program built before #0710 rejects a file that
holds the new member. **The keeper MUST run the new build before the first such request, and an older build
MUST NOT be installed while any such record remains**, including a released or unsatisfiable one (D206 G2).
The run's extra entry for `fast-scratch` at 0 GiB is internal to [placement](driver.md#place_pending).
It MUST NOT go in the record's `disks` or count against the four data disks. An older data disk of that name
keeps its meaning on read.

### When a hold ends

RFC 2119 keywords apply. From v1.25 the lease file records a host's disk terms (D265 H1 to H4,
D266 P1, P2, P5 and P6). They apply only to data disks. A writer MUST append these optional
members in this order, after every other member. A lease document, a list and any other output
MUST NOT include them. A reader MUST preserve their absence, so an older record keeps its bytes.

| Member | Meaning |
|---|---|
| `disks_end` | The literal `true` when the project had the new terms as the lease was made. Absence means the old terms. A later project change leaves this lease alone. |
| `retain` | An explicit release's nonempty list of distinct disk names in the order given. Each MUST have the form of a disk name on this platform, a capital letter D to G on Windows. Absence keeps no name from this release. |
| `silent` | The literal `true` on a release for an hour without proof of life. A record with it MUST NOT hold `retain`. |
| `continues` | The ID of the lease this one replaced. A resize MUST release the predecessor and append its replacement in the same write. |

Only a `released` record MAY carry `retain` or `silent`. A writer MUST omit a false flag and
an empty list. A reader MUST reject either if present, and MUST reject `null` for any of the four.
Once either state file has a new member, no build before v1.25 MAY be installed (D265 H21).

**One host means one project, platform and hostname**, including the default name when absent.
Under the lease lock a caller MUST read the whole valid file and take one reading of the clock.
The pure function `ends` uses these records and this time. It leaves the guard's lease end,
the live count and the keeper's proof of life unchanged.

- **A hold starts with a lease that became ready.** Its start is the lease's `created_at`.
  A lease created at or before the latest end in the hold joins it when it becomes ready.
  A later lease starts a new hold. A release without `expires_at` was never ready.
- **The end is the latest disk end in the hold.** A ready lease ends at `expires_at`.
  Renewal moves that time. A touch leaves it alone. An ordinary release ends its part at
  the earlier of `released_at` and `expires_at`. Release after expiry and repeated release
  MUST NOT move the end or add names. A release for silence leaves the disk end at expiry.
  Before expiry an explicit release MAY replace it, recording its own time and kept names.
- **A resize continues its predecessor's hold**, even before the replacement is ready.
  From the first ready lease onward, any link on the old terms protects the whole hold.
  If the project releases a pending replacement, its release time and names count.
  If that replacement becomes unsatisfiable or falls silent with no expiry, the hold stays
  open. Only a ready lease created strictly after the replacement's `created_at` for a refusal
  or its `released_at` for silence closes it. A lease created in that same second could already
  have ended. A chain that never had a ready lease starts no hold.
- **A live lease vetoes deletion.** Only the first step of a provisioning run MAY use
  `ends_before_run`. It leaves out an ordinary pending lease created strictly after the
  last hold ended. A resize, a pending lease created at or before that end and a live ready
  lease still veto deletion. The run MUST protect disks made for the arriving lease (D266 P5).

| Answer | What it means |
|---|---|
| `Never` | No hold, an open hold without a known end, old terms in the latest hold or a record that cannot be understood. |
| `Live` | A live lease protects the host's disks. |
| `At(end)` | The end is known and still ahead. |
| `Due { end, keep }` | The end has arrived. The set contains every name kept by a timely release in this hold. |

A due hold stays due across repeated reads. A caller MUST check what has already been done and
apply D265 H5's other checks before deleting anything. An unreadable time MUST NOT count as past.

## Live leases and the lease horizon

**The words below, about a project's leases, are defined once here as functions of the lease
state file's records at a reading's time** (D56, D57, D63; the dev lead's pin P1 and its rulings P10 and P11; architect, 2026-11-21, for
v0.08-T01). The guard ([operator.md, guard](operator.md#guard)) and `agentspace-operator status -All`
([operator.md, status](operator.md#status)) use them, and cite this section without restating it.
**They are functions of `agentspace-state`**, one home for both programs (D63), and their
signatures are pinned on E0.08-T02-S01's card. This section says what they return, never how a
program calls them.

- **A reading's time** is one instant, which a program takes once for a run and uses for every
  lease in it, so no lease is live at one step of a run and not live at the next (architect,
  2026-11-21, for v0.08-T01, pin P18). Times are compared as instants, to the second, from the strings the file stores
  ([The lease state file](#the-lease-state-file)).
- **A host's leases** are the records that match its project, platform and hostname exactly
  (D259 H1, H5). A reader MUST apply the defaults in
  [A host's platform and names](#a-hosts-platform-and-names) before comparing. A lease that
  matches no record in [the registry](#the-host-registry) explains no host. Wherever this
  section names a project's leases, last lease end or horizon, the calculation MUST include
  only the leases of the host in question, even when a sibling shares its platform.
- **A live lease** is one whose state at the reading's time is `pending` or `ready`, the state
  decided as [lease-api.md, States](lease-api.md#states) decides it, with expiry applied by that
  time: a record stored `ready` is `expired`, and so not live, when the reading's time is at or
  after its `expires_at` ([The lease state file](#the-lease-state-file)). `released`, `expired` and
  `unsatisfiable` are not live.
- **A lease's end** is the instant the lease stopped being live, and a live lease has none
  (architect, 2026-11-21, for v0.08-T01, on pin P11):
  - **For a `released` lease, the earlier of its `released_at` and its `expires_at`.** A lease
    released after it expired stopped being live when it expired (D56: "whether by release or by
    expiry"), so its end is its `expires_at`, and not a `released_at` that came later. A `released`
    record keeps its `expires_at` when the lease was ever `ready` ([The lease state
    file](#the-lease-state-file)).
  - **For a `released` lease that was never `ready`, its `released_at`**, since such a record has
    no `expires_at`: it was a `pending` lease, live until it was released.
  - **`expires_at`** for a lease that expired, a stored `ready` record at or past its `expires_at`.
  - **None** for an `unsatisfiable` lease, which never became `ready`.
- **The project's last lease end** is the latest end among its leases that are not live, or
  none when no lease of the project has an end.
- **The project's horizon** is the latest `expires_at` among its live leases that have one; with
  live leases but none that has one, which is to say only `pending` leases, the reading's time;
  with no live lease, its last lease end; with none of these, the host's launch time, which the
  caller takes from `ec2 describe-instances` (D57, as D63 changed it) and passes in, since no
  file on the laptop holds it.
  - **A `pending` lease has no `expires_at`, and a project whose only live leases are `pending`
    has the reading's time as its horizon** (architect, 2026-11-21, for v0.08-T01, on pin P10).
    A host waiting on a placement is then not powered off by its own check while the laptop's
    guard runs, and it stops a grace after the last guard run when the laptop goes away
    (decisions.md, "Words used here"). A `ready` lease that is live has an `expires_at` after the
    reading's time, so a project with a live `ready` lease has that later time as its horizon
    whether or not it also has a `pending` lease.
  - **A project's horizon can move later at each reading while a `pending` lease waits**, since
    the reading's time is the horizon then. No file records it ([The guard's
    files](#the-guards-files)).
- **A note on the guard's send** (D57, architect, 2026-11-21, for v0.08-T01, on pin P12): the
  horizon above is
  not what the guard sends a running host. **The guard sends each running host the later of its
  project's horizon and the host's `LaunchTime`**, so a host started with no lease is not sent a
  time before its own launch, and the host's bound and the guard's grace agree. The send is
  operator.md's ([operator.md, guard](operator.md#guard)); this section's horizon stays as
  defined above.

| A record, at the reading's time | Its state | Live | Its end |
|---|---|---|---|
| Stored `pending` | `pending` | Yes | None |
| Stored `ready`, the time before `expires_at` | `ready` | Yes | None |
| Stored `ready`, the time at or after `expires_at` | `expired` | No | `expires_at` |
| Stored `released`, with an `expires_at` | `released` | No | The earlier of `released_at` and `expires_at` |
| Stored `released`, with no `expires_at` (never `ready`) | `released` | No | `released_at` |
| Stored `unsatisfiable` | `unsatisfiable` | No | None |

**What they read, and what they never do:**
- **They read only the records, the reading's time and, for the horizon, the launch time.** They
  write nothing and read no other file, so the guard and `status -All` agree on every lease at the
  same reading, which is why D63 gave them one home.
- **For a file that is not valid, or that cannot be read, the functions are not called at all: a
  program MUST NOT take that for "no live lease"**, since the guard would then stop a host that a
  live lease explains.
- **A missing lease state file is not "no leases" for the guard or `status -All` either**
  (architect, 2026-11-21, for v0.08-T01, pin P18; D36). A laptop that lost its `leases.json` MUST
  NOT cost a working agent its host. So the functions are not called for a missing file either,
  and:
  - **The guard stops nothing, sends no horizon, logs one failed line and exits 1.** At its second read, right
    before a stop, it stops no host, and each host that is due fails its part ([operator.md, guard](operator.md#guard), step 6).
  - **`status -All` prints its host lines without `Leases` and `Guard`, and says why once.**

  What the guard logs and `status -All` prints are operator.md's words
  ([operator.md, guard](operator.md#guard), [operator.md, status](operator.md#status)). Every other
  reader still takes a missing file for no leases ([The lease state file](#the-lease-state-file)).
- **The records are those of the `<state folder>` the program runs with.** A lease recorded under
  another `AGENTSPACE_STATE_DIR` is not seen, and its host looks unexplained to a guard run with
  the first one ([What moves which files](#what-moves-which-files)). **Pin P4 prevents it** for a
  guard that the keeper starts (architect, 2026-11-21, for v0.08-T01, ruled with P10 and P11).
- **A released lease's own `expires_at` adds nothing to the horizon**: only a live lease's does.

**An example,** every time invented, for one project whose host record exists:

| Records of the project | At 09:45 | At 10:05 | At 11:30 |
|---|---|---|---|
| A: `ready`, `expires_at` 10:00 | Live | Expired, its end 10:00 | Expired, its end 10:00 |
| B: `released`, `released_at` 09:30, `expires_at` 11:00 | Its end 09:30 | Its end 09:30 | Its end 09:30 |
| C: stored `ready`, `expires_at` 08:00 | Expired, its end 08:00 | The same | The same |
| D: `unsatisfiable` | No end | No end | No end |
| E: `released`, `released_at` 09:35, `expires_at` 09:20 | Its end 09:20 | Its end 09:20 | Its end 09:20 |
| **Live leases** | A | None | None |
| **Last lease end** | 09:30 | 10:00 | 10:00 |
| **Horizon** | 10:00, A's `expires_at` | 10:00, the last lease end | 10:00, the last lease end |

At 09:45, A is the project's only live lease, so its host is explained and its horizon is A's
`expires_at`; B's later `expires_at` of 11:00 does not count, since B is released. B ended at its
`released_at`, 09:30, the earlier of the two. E was released at 09:35, after it expired at 09:20,
so its end is 09:20, and not 09:35. At 10:05 and after, no lease is live, so the host is
unexplained and the horizon is the last lease end, 10:00. **A project with no lease at all has no
last lease end**, and its horizon is its host's launch time.

**A second example,** for one project with two records:

| Records of the project | At 09:50 | At 10:10 |
|---|---|---|
| F: stored `pending`, no `expires_at` | Live, no end | Live, no end |
| G: `released`, `released_at` 09:10, never `ready`, so no `expires_at` | Its end 09:10 | Its end 09:10 |
| **Live leases** | F | F |
| **Last lease end** | 09:10 | 09:10 |
| **Horizon** | 09:50, the reading's time | 10:10, the reading's time |

F is the only live lease and has no `expires_at`, so the horizon is the reading's time at each
reading. G, a lease released while it was `pending`, ended at its `released_at`. Once F is placed
and is `ready`, its `expires_at` is the horizon.

## The host registry

**`%USERPROFILE%\.agentspace\hosts.json` says which host serves which project (D45, D55), and from
v0.12 on which platform (D91).** It holds one record per host: its project, from v0.12 its platform
when that is not `linux/arm64`, its stack's name, its state, its instance ID once known, the start
time of its last provisioning run, from v0.09 the instance type its stack was last deployed with
(D67), from v0.10 the time its last provisioning run that succeeded ended (D77), and from v1.11
its region when that is not `us-east-2` (D183 R1). **A host is
keyed by its project, platform and hostname** (D259 H1, H5, extending D91,
[A host's platform and names](#a-hosts-platform-and-names)).
It is laptop state, never output (D1): no lease command prints
anything from it, nor names it in a message. Its schema is
[`schemas/state/hosts.state.schema.json`](../schemas/state/hosts.state.schema.json), draft 2020-12
and strict (D20), carried inside every program that reads it, and where this section and the
schema disagree, both are wrong and MUST be fixed together.

**The document** is `{"version":0,"hosts":[<record>, ...]}`:
- **`version`** is the integer `0`. A reader MUST refuse any other value as an invalid file.
- **`hosts`** is an array of records, in the order they were added. **From v0.12 this holds for a
  host of every platform** (architect, 2026-11-26, for v0.12-T01, pin P46): a writer that adds a record appends it at the
  end of the array, and no writer reorders the records. So the file's order is the order the hosts
  were created in, and a file v0.11 wrote keeps its order. A command that acts on every host, and
  every listing of hosts, follows the file's order; no rule sorts them by project or platform.

**A record** is an object with these members, and no others:

| Member | Required | Value |
|---|---|---|
| `project` | Yes | The project the host serves, in the lease contract's normalized form ([lease-api.md](lease-api.md#project)): `^[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?$(?!\n)` |
| `host` | No | The hostname (D259 H3, H5). A writer MUST omit it for [the original host of a platform](#a-hosts-platform-and-names) and write it for every other host. A reader MUST treat an explicit original name as equal to its absence. |
| `platform` | No | From v0.12: the platform the host serves, the normalized platform, `<os>/<arch>` (D91, D101; architect, 2026-11-26, for v0.12-T01, pin P1): `^[a-z0-9]+/[a-z0-9]+$(?!\n)`, with no variant, since a platform with a variant is unsupported and makes no host (pin P21), and not one whose architecture is `aarch64`, which normalizes to `arm64`. **Absent means `linux/arm64`**, which is what every record written before v0.12 is, and a writer omits it for `linux/arm64` (pin P16; [A host's platform and names](#a-hosts-platform-and-names)) |
| `region` | No | From v1.11: the AWS region the host was made in, which it keeps for life (D183 R1): `^[a-z]{2}(-[a-z]+)+-[0-9]+$(?!\n)`, a region's name such as `eu-west-3`. **Absent means `us-east-2`**, which is what every record written before v1.11 is. A writer MUST omit it for `us-east-2` and write it for every other region, after `platform`, so every record of a host in `us-east-2` is written byte for byte as before; a reader MUST take an explicit `us-east-2` as equal to absent, and such a record is written back without it. **Every AWS call about the host MUST name this region** (D183 R2; [operator.md, The AWS side](operator.md#the-aws-side)). A program before v1.11 refuses a record holding it, so v1.11's programs MUST be installed together |
| `stack` | Yes | The CloudFormation stack for the whole key, given by [A host's platform and names](#a-hosts-platform-and-names) (D259 H7) |
| `state` | Yes | `creating`, `ready` or `failed` ([Its states](#its-states)) |
| `instance_id` | No | The host's EC2 instance ID, cached from its stack's `InstanceId` output: `^i-([0-9a-f]{8}\|[0-9a-f]{17})$(?!\n)`. Absent until a writer has read it ([The instance ID](#the-instance-id)) |
| `instance_type` | No | The machine's `InstanceType` from `ec2 describe-instances` (D261 G11): `^[a-z0-9][a-z0-9-]*\.[a-z0-9][a-z0-9-]*$(?!\n)`, at most 64 characters, the form operator.md gives `-InstanceType`'s value ([operator.md, Command line](operator.md#command-line); architect, 2026-11-23, for v0.09-T01, pin P14). Absent until a `deploy` of v0.09 or later has recorded it, and while a provisioning run's deploy step, or a `deploy` that changes it, is under way ([The instance type](#the-instance-type)) |
| `last_attempt_at` | No | The start time of the host's last provisioning run, UTC, in the contract's form `YYYY-MM-DDTHH:MM:SSZ` ([lease-api.md](lease-api.md#times)). Absent while no run has been started |
| `last_success_at` | No | From v0.10: the time the host's last provisioning run that succeeded ended, UTC, in the same form as `last_attempt_at` (D77). Written only by that run, at its end, and removed by every write that sets `last_attempt_at` (architect, 2026-11-24, for v0.10-T01, pins P22 to P24). Absent while no run has succeeded since the last start ([The last success](#the-last-success)) |
| `full_run_at` | No | From v1.06: the end of the host's last full provisioning run that succeeded by D77 and whose set-up logged `setup done`, UTC, in `last_attempt_at`'s form, the same string that run wrote as `last_success_at` (D162 Q2). From v1.16 also the end of one that failed by a lease's disk alone, which writes no `last_success_at` (#0609). Every writer writes and removes it with `fingerprint`, in one write; a reader that finds one without the other makes no quick start from it. A quick start keeps it except for the missing scratch command described below, so a later `last_success_at` may follow it, and from v1.19 a run that only changes the host's size puts back the same string (D244 B4). From v1.15 the EC2 driver's place reads whether it is there, for a lease that asks for a GPU alone (D206 N3; [driver.md, On a `ready` host](driver.md#on-a-ready-host), row 7) |
| `fingerprint` | No | From v1.06: what that full run sent the host, an object of exactly these five strings, in this order (D162 Q2, Q3): `system`, the SHA-256 of the platform's host files sorted by name, `^[0-9a-f]{64}$(?!\n)`; `ca`, the CA's fingerprint as `sync`'s CA check gives it, `^SHA256:[A-Za-z0-9+/]{43}$(?!\n)`; `claude_md`, the SHA-256 of the laptop's `CLAUDE.md`, or `absent` when it has none, `^([0-9a-f]{64}\|absent)$(?!\n)`; `localswim`, the localswim checkout's commit, one space and `go version`'s output, or `absent` when `sync` skips the localswim CLI, `^(absent\|[0-9a-f]{40} go[^\r\n]+)$(?!\n)`; `operator`, the SHA-256 of the running operator's own executable, `^[0-9a-f]{64}$(?!\n)`. A run on a host whose record was `ready` makes a quick start, or from v1.19 changes the host's size and nothing else, only while all five equal what a full run would send now ([operator.md, provision](operator.md#provision)) |

`(?!\n)` after `$` means the value MUST NOT end in a line feed, which a bare `$` would allow; each
pattern in the schema ends that way, as the contract's output schemas' do. The `\|` in the table
is a `|` in the pattern.

- **An optional member is absent or holds a value of its form. `null` is never accepted** for one:
  a record with `"instance_id":null` is not valid, and a writer that has no value for a member
  leaves it out.
- **A `ready` record need not carry `instance_id` or `instance_type`.** A record written before
  v0.09 has no `instance_type`, and is valid (D67).
- **`last_attempt_at`, `last_success_at` and `full_run_at` are each kept as the string they are stored as**, as
  the lease state file's times are. **A time that matches the pattern but names no real instant**, such as
  `2026-02-30T00:00:00Z`, **makes the file not valid**, as it makes the lease state file not valid
  ([The lease state file](#the-lease-state-file)); so does a leap second, `:60`.

**What makes a file not valid, beyond its schema.** A file that validates against the schema is
still not valid when any of these holds, though the schema cannot refuse it:
1. **Two records of a project share a hostname**, even on different platforms (D259 H1).
   A reader MUST compare the stored names exactly after applying the defaults below.
2. **A record's `stack` differs from its key's stack name** (D259 H7, extending D91).
   A reader MUST check the whole name, including the suffix for a second host.
3. **Two records name one stack.** This also covers a project already named with two
   consecutive hyphens whose stack would coincide with another project's second host.

**Its bytes:** the lease state file's, in every point ([The lease state file](#the-lease-state-file)).
- **Written as UTF-8 without a byte order mark, as compact JSON with no whitespace outside strings,
  followed by one LF.** A writer writes each record's members in the order of the table above; a
  reader MUST NOT depend on member order.
- **Read tolerantly (D20):** a reader MUST accept a leading UTF-8 byte order mark and any amount of
  JSON whitespace. Bytes that are not valid UTF-8 make the file not valid.
- **An object that names one member twice makes the file not valid**, whichever value a parser
  would keep. A `version` written as `0.0` is form only, accepted, and written back as `0`.
- **Checked against the schema, and against the three rules above, on every read and before every
  write.** A change that would not be valid is not written.

**A missing file reads as a registry with no records**, `{"version":0,"hosts":[]}` (D128, which ends D45's seed). Reading never creates the file. A writer that finds no file starts from that empty document, makes its change, and writes the whole document. So a laptop with no `hosts.json` reads no hosts: a lease of a project the list approves for its platform answers `pending` and makes its host, a lease of a listed project on any other platform answers `no_capacity`, a `create` for a project that is not listed fails with `unknown_project` (from v1.13; `no_capacity` until then, D191 U1), every operator command given `-Host` answers that the project has no host, `-All` acts on none, the guard stops nothing and makes no AWS call, and the keeper holds no board.

**Only a missing file reads as no records. A file that is not valid is an error, never a missing
file** (architect, 2026-11-20, for v0.07-T01). It holds state that a rebuild would lose, such as a
host that is `creating`, so a reader MUST NOT read it as a missing file:
- **`create`** fails with `internal` and changes nothing, as for a lease state file that is not
  valid; its message is [driver.md](driver.md#where-it-places-a-lease)'s. That `internal` is
  `create`'s alone.
- **`get` of a `pending` lease never fails over the host registry**, nor over the project list: it
  prints the lease as it would otherwise, and starts no provisioning run
  ([driver.md](driver.md#check_pending); architect, 2026-11-20, for v0.07-T01). `get` of a lease
  in any other state does not read the file.
- **The operator's commands and the ProxyCommand** fail with a message that names the file
  ([operator.md](operator.md#which-host-a-command-acts-on)).
- **The keeper** logs that it cannot read the file and keeps every holder as it is, as for its
  other inputs ([keeper.md](keeper.md)).
- **`list`, `renew` and `release` never read it**, so none of them fails because it is missing,
  cannot be read or is not valid.
- **Nothing in agentspace repairs, rewrites or removes a file that is not valid.** A person
  decides.

**Something at `hosts.json` that is not a file, such as a folder, or a file that cannot be opened,
is not a missing file.** Every reader treats it as a file that is not valid, above.

**Replaced atomically** ([Replacing a file](#replacing-a-file)), through
`hosts.json.<hex>.tmp` in `%USERPROFILE%\.agentspace`, written through to the disk and flushed
before the rename. A writer MUST hold [the host registry lock](#the-host-registry-lock) from before
it reads the file until after the rename, and MUST change only the record or records its change is
about, leaving every other record's members and values as it read them. The writer creates
`%USERPROFILE%\.agentspace` first if it is missing.

**Who writes it**, each under its lock and each only as [Its states](#its-states) and
[The instance ID](#the-instance-id) say:
- **The driver**, in `create` and in `get`'s `check_pending`: it adds a listed project's record,
  from v1.23 the record of the lease's project, platform and hostname when the project list
  approves that platform for it (D91; [The project list](#the-project-list)), and
  records the start of a run, removing `last_success_at` in the same write (architect, 2026-11-24,
  for v0.10-T01, pin P24; [driver.md](driver.md#where-it-places-a-lease)). `get` writes nothing
  else, and never the lease state file.
- **`provision`**: the run's start, which removes `last_success_at` in the same write (pin P24),
  its outcome, the instance ID, and from v0.10 `last_success_at`, at the end of a run that
  succeeded ([The last success](#the-last-success); pins P22 and P23;
  [operator.md](operator.md#provision)); it refuses a project with no record that is not on [the project list](#the-project-list), and writes nothing ([operator.md](operator.md#provision)).
  **It acts on one host, by its whole key** (D259), and refuses a host with no
  record whose platform the project list does not approve for its project, before any AWS call,
  writing nothing, with a message naming the project and the platform that operator.md writes
  (architect, 2026-11-26, for v0.12-T01, pin P44).
- **Every other operator command that needs a host's instance ID**: that record's `instance_id`
  alone, but for `deploy`, which writes `instance_type` too (the next item). **The guard is the
  exception: it never writes the registry**, though it is an operator
  command (D56 has it read the registry and EC2's state; architect, 2026-11-21, for v0.08-T01,
  pin P18; [The guard's files](#the-guards-files)). **No other operator command adds a record** (architect, 2026-11-20, for v0.07-T01): one given `-Host`
  for a project with no record fails, writing nothing, with operator.md's message
  ([Which host a command acts on](operator.md#which-host-a-command-acts-on)). From v0.12 the host a
  command acts on is its `-Host` project on its `-Platform`, `linux/arm64` when the flag is absent
  (D91, D101; architect, 2026-11-26, for v0.12-T01, pin P9), and one given a project and platform
  with no record fails the same way, its message naming the host by its host name
  ([A host's platform and names](#a-hosts-platform-and-names); pin P44).
- **Every `deploy` that names or implies a host, `provision`'s deploy step included**: that
  record's `instance_type`, which a provisioning run's deploy step removes before it decides its
  type, a person's `deploy` that passes `InstanceType` removes before `cloudformation deploy` runs,
  and every `deploy` writes after `cloudformation deploy` succeeds, as [The instance
  type](#the-instance-type) says (D67, D71; architect, 2026-11-23, for v0.09-T01, pins P11 and
  P26), beside the `instance_id` it already writes. It is the only writer that changes
  `instance_type`.
- **From v1.06, the full run's two members** (D162 Q2): a provisioning run removes `full_run_at`
  and `fingerprint` in its step 4.2's write, with `instance_type`, whether a type is then passed or
  none, and writes both at its end, in the write that records `last_success_at`, only when it
  succeeded by D77 and its set-up logged `setup done`, with the fingerprint it computed at its
  start and `full_run_at` the same string as that `last_success_at`. **From v1.16 a full run whose only unplaced leases
  wait for a disk writes both too**, in a write of their own with no `last_success_at` (#0609; [operator.md,
  provision](operator.md#provision), step 9). A `deploy` a person runs
  removes both in its first record write when it passes a type, or when the record it has already
  read holds either of them (D162 R1); with no type and neither member, it takes no lock and writes
  nothing before `cloudformation deploy` (pin P30). `retire` removes the record. **From v1.19 a run that only changes the
  host's size removes both in its step 4.2's write, as every run does, and puts them back exactly as it had read them once its
  deploy has succeeded** (#0648, D244 B4), in one write under the host registry lock, and only into a record that is then
  `ready`, holds neither member, and holds the instance ID and the type expected ([operator.md, A changed
  size](operator.md#a-changed-size)). A run killed between the two leaves neither. **A quick start, `sync`, the driver and the ProxyCommand MUST NOT add, change or remove
  either.**
- **The ProxyCommand**: a missing `instance_id` alone, into its host's existing record, as
  [The instance ID](#the-instance-id) says. It never writes another member and never adds a
  record.
- **From v0.12-T06, `agentspace-operator retire`** (D104; [operator.md, retire](operator.md#retire)):
  under this lock, within the lease state lock, it removes the host's record's `instance_type`
  once no live lease on that host exists, so that no lease is placed `ready` on a
  host whose stack it deletes ([The instance type](#the-instance-type); its step 5; architect,
  2026-11-28, for v0.12-T06, pin P16); then, once the stack is gone and the host's laptop files
  are removed, it removes
  the whole record, under this lock alone, changing no other record (its step 10). **It is the one
  program that removes a record** (D128).

**Only `deploy`, `provision`, the EC2 driver's observed placement and `retire` MAY change
`instance_type`** (D261 G11 and G12). A record the driver or `provision` adds has none. **A program that cannot keep the member, because it
does not know it, MUST NOT write the file** (pin P12): a program built before v0.09 refuses a file
that holds `instance_type` as not valid, by its schema, and so never drops it, and a program built
against this page MUST read it and write it back unchanged ([The instance type](#the-instance-type)).

**Every writer keeps a record's `last_success_at` exactly as it read it, but for two kinds of
write** (D77; architect, 2026-11-24, for v0.10-T01, pins P23 and P24): the run's write of it at its
end, and every write that sets `last_attempt_at`, the driver's start of a run and the run's record
of its own start, which removes it ([The last success](#the-last-success)). `deploy`, every other
write of `provision`, its deploy step's and its record of `ready` or `failed` among them, an
operator command that caches an instance ID, and the ProxyCommand never add, change or remove it. A record the driver or
`provision` adds has none. **A program that cannot keep the member, because it does not know it,
MUST NOT write the file** (D77's last bullet; architect, 2026-11-24, for v0.10-T01, pin P27): a
program built before v0.10 refuses a file that holds `last_success_at` as not valid, by its schema,
and so never drops it, and a program built against this page MUST read it and write it back
unchanged.

**From v1.22 a quick run that cannot find the scratch command or gets its usage exit 2 MUST clear
`full_run_at` and `fingerprint` together**, unless the preceding run note already names `fast-scratch` (#0713).
This clears no `instance_type`. A full run records its fingerprint as for any disk failure, even if the command
is still missing.

**Every writer keeps `full_run_at` and `fingerprint` exactly as it read them, but for these**: a
quick run as just described, a full run's step 4.2, its write at its end, a person's `deploy`, and from v1.19 a run that only changes the
host's size, each as the item above says (D162 Q2, D244 B4). A run's record of its own start, the driver's, a quick start's records of `ready` and of
its success, an operator command that caches an instance ID, and the ProxyCommand keep both. **A
program that cannot keep them, because it does not know them, MUST NOT write the file**: a program
built before v1.06 refuses a file that holds either as not valid, by its schema, and so never drops
them. So at v1.06's install the keeper program MUST be restarted on the new build (D162, Q2's
install).

**Every writer keeps a record's `platform` exactly as it read it, and only the writer that adds a
record writes it** (D91; architect, 2026-11-26, for v0.12-T01, pin P16): the driver or
`provision`, adding the record of a host of a platform other than `linux/arm64`, and never for a
`linux/arm64` host. No writer adds, changes or removes it in a record that exists, since it is half
of the record's key ([A host's platform and names](#a-hosts-platform-and-names)), so a record a
person wrote with `"platform":"linux/arm64"` keeps it. A program built before v0.12 refuses a file
that holds it as not valid, by its schema, and so never drops it.

**Who reads it:** the driver, in `create` and in `get` of a `pending` lease, its place reading
`instance_type` from v0.09 ([The instance type](#the-instance-type)) and, from v1.15, for a lease
that asks for a GPU alone, whether `full_run_at` is there (D206 N3; [driver.md, On a `ready`
host](driver.md#on-a-ready-host), row 7), and its decision whether a run is due
reading `last_attempt_at` and, from v0.10, `last_success_at`
([The last success](#the-last-success)); from v1.15 the lease CLI, in a `create` whose lease is `ready`, for the
instance and the region it names the host by ([The instance ID](#the-instance-id)); every operator
command that acts on a host, to find it, and `status -All`, `down -All` and `sync -All` for
every record; the guard, for every record, read-only and without its lock (architect, 2026-11-21,
for v0.08-T01, pin P18); and the
ProxyCommand and the keeper, without its lock
([Which host a connection reaches](#which-host-a-connection-reaches)), but for the ProxyCommand's
write of a missing `instance_id`, which it makes under the lock. **`list`, `renew` and
`release` never read it.** No program prints it, or any record's members, to a lease command's
output (D1).

- **`AGENTSPACE_STATE_DIR` does not move it**, nor its lock: every state folder on the machine
  shares one host registry, because hosts are shared ([What moves which files](#what-moves-which-files)).
- **Access rules:** inherited.
- **No command deletes the file, and nothing in agentspace removes a record from it** in v0.07: a
  host is kept (D25). **From v0.12-T06, `agentspace-operator retire` removes one host's record**
  when it retires the host (D104); nothing else in
  agentspace does, and nothing deletes the file.

### A host's platform and names

**From v1.23 a host has one hostname in its project and one platform for life** (D259 H1).
The host key holds all three values. A reader MUST NOT fall back to another host of the
project when any of them differs. A stored hostname MUST be 3 to 30 lower-case ASCII letters,
digits or single hyphens, with no hyphen at either end (H3). The check that the words describe
the host belongs to the request.

**The original host on each platform keeps its names** (H5). On a lease or host record
with no `host`, a reader MUST use `architect` for `linux/arm64`, `architect-amd64` for
`linux/amd64` and `gpu-desktop` for `windows/amd64`. No lookup or rewrite is needed.

**For every other hostname** (H7), the following rules replace the original forms below.

- The host name in folders, logs, operator aliases, host keys and holder files MUST be
  `<project>.<os>-<arch>.<hostname>`, including `linux-arm64`. A reader MUST accept only a
  spelling that gives back exactly the same name when written from the key.
- The stack name MUST append `--<hostname>` to the original stack name for that project and
  platform. For example, `demo.linux-arm64.build` uses `agentspace-host-demo--build`.
- The Tailscale name MUST be `<project>-<hostname>`. The stable alias file MUST be
  `agentspace-project.<host name>`. An operator command written by another program MUST use
  `-Host <project>.<hostname> -Platform <os>/<arch>` (D260 P2).

**The platform is written in two forms** (D91, D101; architect, 2026-11-26, for v0.12-T01, pin P1):
- **In a record, a document or a flag, as the normalized platform**, `<os>/<arch>`, trimmed and
  lowercase, as [lease-api.md, Platform](lease-api.md#platform) normalizes `--platform`:
  `linux/arm64`, `linux/amd64`, `windows/amd64`. The operator's `-Platform` takes every form
  `--platform` takes and normalizes it the same way (pins P9 and P38). A reader MUST NOT normalize a
  stored platform: one that is not in the normalized form fails the schema, or matches no lease.
- **In a name, as `<os>-<arch>`**: the normalized platform with its one `/` written `-`, such as
  `linux-amd64` and `windows-amd64`. **For the original hosts only, `linux/arm64` never appears in a name**: a `linux/arm64`
  host keeps every name it had before v0.12 (D91). A name whose platform part is `linux-arm64`, or
  is not one `<os>-<arch>` of the form above, names no host.
- **v0.12 supports exactly `linux/arm64`, `linux/amd64` and `windows/amd64`** (D98; pin P1), and a
  platform is supported only when its normalized value equals one of the three, exactly: a platform
  with a variant, such as `linux/amd64/v3`, is unsupported (architect, 2026-11-26, for v0.12-T01,
  pin P21). A lease on any other platform is `unsatisfiable` with `unsupported_platform` (D5)
  before any host is looked for, so no host of another platform is ever made, and such a request
  has no host name (pin P21).

**A record's `platform`** ([the member table](#the-host-registry)):
- **Absent means `linux/arm64`** (D101's pinned member), which is what every record written before
  v0.12 is, the box's included.
- **A writer MUST write it for a host of any other platform, and MUST NOT write it for a
  `linux/arm64` host** (architect, 2026-11-26, for v0.12-T01, pin P16), so every `linux/arm64`
  record keeps the bytes it had before v0.12, and Terry's file and a v0.11 program are untouched by
  `linux/arm64` work. A record that holds `"platform":"linux/arm64"`, which only a person's edit
  can make, is valid, and a reader takes it as equal to a record without the member (pin P16): it
  is the same host's, so beside a record of that project and hostname without the member it makes the file not
  valid by rule 1.
- **It follows `project` and any `host`, before `region` and `stack`**, in the order of the member table, which
  fixes a record's bytes. A reader MUST NOT depend on member order.
- **A record of a platform that agentspace does not support**, which only a person's edit can make,
  is valid when its form and its stack are, and no lease reaches it, since a lease on that platform
  never reaches a host (above).
- **For example**, a file in which agentspace has a `linux/arm64` host and a `windows/amd64` host,
  added after it, is (pin P16):

  ```
  {"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"},{"project":"agentspace","stack":"agentspace-host-agentspace","state":"ready"},{"project":"agentspace","platform":"windows/amd64","stack":"agentspace-windows-amd64-host-agentspace","state":"creating"}]}
  ```

  The `linux/arm64` record holds no `platform`, and its bytes are as v0.11 wrote them.

**For the original hosts, `<host name>`** is `<project>` for a `linux/arm64` host and
`<project>.<os>-<arch>` for a host of any other platform, such as `agentspace.windows-amd64` (D91;
architect, 2026-11-26, for v0.12-T01, pin P12). A project holds no `.`, so the first `.` in a host
name always starts the platform, and no `linux/arm64` host's name equals another platform's.
**Every per-host name but the stack's is built from it**, and every `linux/arm64` name stays byte
for byte as it was, `operator-<project>` and the holder files included (pin P12); the stack keeps
D91's own form, since CloudFormation allows no `.` in a stack's name. **The original hosts keep the following names.**

| Name | `linux/arm64` (unchanged) | Any other platform |
|---|---|---|
| The stack (D44, D91) | `agentspace-host-<project>`, swimcoach's included (D128) | `agentspace-<os>-<arch>-host-<project>` |
| [A host's folder](#a-hosts-folder) (D48, D55, D91) | `%USERPROFILE%\.agentspace\hosts\<project>\` | `%USERPROFILE%\.agentspace\hosts\<project>.<os>-<arch>\` |
| [A host's operator alias](#a-hosts-operator-alias), its file in `agentspace.d` and its `Host` name (D47, D91) | `agentspace-host.<project>`, for every host (D128) | `agentspace-host.<project>.<os>-<arch>` |
| The operator alias's owner mark | `# agentspace host <project>; <comment>` | `# agentspace host <project>.<os>-<arch>; <comment>` |
| The host's key's name in [agentspace's `known_hosts`](#agentspaces-host-keys) (D47, D91) | `agentspace-host.<project>` | `agentspace-host.<project>.<os>-<arch>` |
| A lease alias's `HostKeyAlias` and the key name its `UserKnownHostsFile` is read for ([The alias file](#the-alias-file)) | `agentspace-host.<project>` (D128) | `agentspace-host.<project>.<os>-<arch>` (architect, 2026-11-26, for v0.12-T01, pin P7) |
| A lease's alias, `ssh.host_alias` | `agentspace-<project>-<first 8 hex digits of its ID>` | The same, on every platform (pin P7) |
| [A project's stable alias](#a-projects-stable-alias), its file in `agentspace.d`, and the old name on its `Host` line (D118), from v1.0-T00 | `agentspace-project.<project>`; swimcoach's is `agentspace-project.swimcoach` | `agentspace-project.<project>.<os>-<arch>` |
| The first name on the stable alias's `Host` line (D259 H4) | `<project>-architect.<project>.project.agentspace` | The same form with `architect-amd64` or `gpu-desktop` |
| A saved connection to an original host (D194, D259 H6) | `host-<nnn>.<project>.project.agentspace` when the platform has a number | The same, with the platform's own number |
| The stable alias's owner mark (P1) | `# agentspace project alias <project> linux/arm64; <comment>` | `# agentspace project alias <project> <os>/<arch>; <comment>` |
| [The holder record](#the-holder-record), and so its temporary file's name | `board-holder.<project>.json` (D128) | `board-holder.<project>.<os>-<arch>.json` ([Another host's holder](#another-hosts-holder); pin P12) |
| The holder's log and its rotation | `board-holder-ssh.<project>.log` and `.log.1` (D128) | `board-holder-ssh.<project>.<os>-<arch>.log` and `.log.1` (pin P12) |
| [The push stamp](#the-push-stamp) | `hosts\<project>\localswim-pushed.json` (D128) | `hosts\<project>.<os>-<arch>\localswim-pushed.json` |
| The operator's certificate's key ID ([The operator's key and certificate](#the-operators-key-and-certificate)) | `operator-<project>` | `operator-<project>.<os>-<arch>` (pin P12) |
| The user a lease and the operator log in as | `ubuntu` | `ubuntu` on `linux/amd64`, `agent` on `windows/amd64` (D95), the operator's from the host's platform, never stored (architect, 2026-11-26, for v0.12-T01, pin P17) |
| A guard log line's host field ([The guard's log](#the-guards-log)) | `host=<project>` | `host=<project>.<os>-<arch>` (pin P12) |
| A start log line's host field ([The start log](#the-start-log)) | `host=<project>` | `host=<project>.<os>-<arch>` |

- **Every log field and message that names a host names it by its host name** (pin P12): besides
  the guard's `host=`, which this page owns, the keeper's `host=` ([keeper.md](keeper.md)), the
  provisioning run's lock message and `status -All`'s host column ([operator.md](operator.md)),
  each owned by the doc named. A `linux/arm64` host's field is its project, as before.

- **The original stacks and operator aliases are at most 62 characters** (D91). A stack with
  `--` and a 30-character hostname is at most 94 characters on a supported platform. The
  Tailscale name for a second host is at most 63, including the hyphen.

**In code a host is `agentspace_hosts::HostKey { project, platform, host }`** (D259, D260 P1).
Its methods give the stack, operator alias, host-key and folder names. The two-argument
constructor selects the original host of the given project and platform.

**Its form, and programs built before v0.12** (D91):
- **The member is optional, and `null` is never accepted for it**, as for every optional member
  ([The host registry](#the-host-registry)).
- **The file's `version` stays `0`.** A program built before v0.12 refuses a file that holds
  `platform` as not valid, by its schema, rather than reading it without the member, and so never
  writes such a file back without it. It then behaves as for any file that is not valid
  ([The host registry](#the-host-registry)): its `create` fails with `internal`, its `get` of a
  `pending` lease starts no run, its operator commands and ProxyCommand fail, its keeper keeps
  every holder as it is, and its guard stops no host.
- **So v0.12's programs MUST be installed together**, as v0.09's and v0.10's were (D67, D77), and
  as the project list's [`platforms`](#the-project-list) requires too. The install is the
  README's ([README](../README.md#install-it)). **A return to v0.11's programs after a host of
  another platform was recorded needs every record that holds `platform` removed by hand**, and
  `platforms` removed from every project list entry that holds it; a host whose record was removed
  is then known to no program, and its stack is a person's to keep or delete.

### Its states

**A record's `state` says whether the host can take leases**, and is written only as this table
says. When a run is started, and the 5-minute rule between runs, which from v0.10 does not apply
after a run that succeeded (D77; [The last success](#the-last-success)) and from v1.20 is 1 minute after one that AWS
had no host free for (D252 A1), are
[driver.md](driver.md#check_pending)'s and [operator.md](operator.md#provision)'s; this table is
what each writer records.

| From | To | Written by, and when |
|---|---|---|
| No record | `creating`, without `last_attempt_at` unless a run is started | The driver, in `create` or in `get`'s `check_pending`, for a project with no record that is on [the project list](#the-project-list) (architect, 2026-11-20, for v0.07-T01); from v0.12, for a project with no record on the lease's platform that the project list approves for that platform, the record carrying `platform` when it is not `linux/arm64` (D91). When it starts a run in the same call, the record is written with `last_attempt_at` in that same write (the next row). `provision`, run by hand for such a project, adds the same record with `last_attempt_at` |
| `creating` or `failed` | `creating`, with `last_attempt_at` set to now and `last_success_at` removed (pin P24) | The driver, in the same locked write in which it decides to start a run; `provision`, at its start, once it holds [the run's lock](#the-provisioning-runs-lock) (architect, 2026-11-20, for v0.07-T01) |
| `creating` | `ready`, with `instance_id` | `provision`, when every step has succeeded. `instance_type` is as the machine check recorded it ([The instance type](#the-instance-type)) |
| `creating` | `failed` | `provision`, when a step has failed. `last_attempt_at` stays the run's start, and an `instance_id` the run learned is kept |
| `ready` | `ready`, with `last_attempt_at` set to now and `last_success_at` removed (pin P24) | The driver, when it starts a run for a host that is `ready` (`check_pending`, for a pending lease of that project; architect, 2026-11-20, for v0.07-T01), and `provision` at its start on such a host. **The run never changes a `ready` record's `state`**: it keeps `ready` on success, writing the `instance_id` if it learned one, and on a failed step logs the failure and leaves `ready` (architect, 2026-11-20, for v0.07-T01; D48) |

- **No writer changes a record to a state the table does not name.** In particular nothing in
  agentspace moves a record out of `ready`, and nothing removes a record but
  `agentspace-operator retire`, which removes a record in any state and writes no
  state (D104, D128; [operator.md, retire](operator.md#retire)). **`creating` and
  `failed` apply only to a host that was never `ready`**, and a run on a `ready` host, and the
  driver that starts it, write only `last_attempt_at` at its start, removing `last_success_at` in
  the same write (architect, 2026-11-20, for v0.07-T01; D48; architect, 2026-11-24, for v0.10-T01,
  pin P24). A host that is not `ready` has its own ready leases refused,
  with no tunnel, on every platform (architect, 2026-11-26, for v0.12-T01, pin P13; D128;
  [Which host a connection reaches](#which-host-a-connection-reaches)).
- **`instance_type` is not a state, and no row of the table writes it.** The machine check
  writes it whatever the record's state, and every write the
  table names keeps it as it was ([The instance type](#the-instance-type)). A run on a `ready`
  host, a resize included (D68, D71), keeps the record `ready` and writes only
  `last_attempt_at` at its start, as above, and from v0.10 `last_success_at` at its end when it
  succeeded.
- **`last_success_at` is not a state either, and no row of the table writes it** (D77; architect,
  2026-11-24, for v0.10-T01, pins P22 to P24). The run writes it at its end, after the row that
  records its outcome, and only when it succeeded; the rows that set `last_attempt_at` remove it;
  and every other write the table names keeps it as it was ([The last success](#the-last-success)).
- **`creating` means a run is under way, or one died with the record still `creating`.**
  Whether a run is under way is told by [the run's lock](#the-provisioning-runs-lock), never by
  the record: a run killed before it recorded its outcome leaves `creating`, and a later `create`
  or `get` starts the next run once `last_attempt_at` is 5 minutes old (D48), since a run killed
  before its end writes no `last_success_at` (D77).
- **`failed` is never a reason to answer `unsatisfiable`** (D48): a lease of that project stays
  `pending`, and the next run MAY succeed.
- **Every record a writer adds MUST use the stack for its whole key** (D259 H7, rule 2).

### The instance ID

**A record's `instance_id` is a cache of its stack's `InstanceId` output** (D45), and replaces the
instance-ID cache, `instance-id.json`, which v0.07 retires
([Files in the checkout](#files-in-the-checkout)). Nothing migrates: a record without one has it
read from its stack again, as a missing cache was.
- **An operator command that needs a host's instance ID and finds its record without one reads the
  stack's `InstanceId` output and writes it into that record**, under the lock, changing nothing
  else. `deploy` writes it from the output after every deploy, replacing the one the record held,
  and so does `provision`'s deploy step ([operator.md](operator.md#deploy)).
- **The ProxyCommand MAY write a missing `instance_id` into its host's existing record, and
  nothing else** (architect, 2026-11-20, for v0.07-T01), as the retired cache was written: when the
  record it reaches holds no `instance_id`, it reads the stack's output, then takes
  [the host registry lock](#the-host-registry-lock), reads the file again, and writes the ID only
  into that record, and only if it still holds none. It never writes another member, never
  replaces an `instance_id`, and never adds a record; it never holds the lock across the call to
  AWS. A write that fails, or a file that has become not valid, does not fail the connection,
  which uses the ID it read (architect, 2026-11-20, for v0.07-T01).
- **The lease CLI needs `instance_id` for one thing alone, from v1.15** (#0585): a `create` whose lease is `ready`
  reads it, with the record's `region`, to name the host in the EC2 console, without the lock and after the lease
  state lock is let go ([operator.md, The host's name in the EC2
  console](operator.md#the-hosts-name-in-the-ec2-console)). A record without one costs a warning and no more: no
  lease is placed, refused or changed by it (D21). The operator reads both for the same call.
- **For everything else the lease CLI never reads, checks for or needs it** (D21): `create` and `get` read
  a record's `project`, `stack`, `state` and `last_attempt_at`, from v0.09 its `instance_type`,
  from v0.10 its `last_success_at`, and from v0.12 its `platform` (D91), and nothing else
  ([driver.md](driver.md#where-it-places-a-lease); [The instance type](#the-instance-type);
  [The last success](#the-last-success)).
- **An `instance_id` that does not match its pattern makes the file not valid**, as above. Unlike
  the retired cache's, it is never read as missing, because the file holds more than the cache did.

### The instance type

**The machine supplies `instance_type`** (D261 G11 and G12, replacing D67's source).
The stack's parameter and the running machine can differ after a change in the EC2 console.
The registry MUST store only the type EC2 gave for the identified machine.
[The table above](#the-host-registry) gives its form.

- **A provisioning run** MUST make [the machine check](operator.md#the-machine-check)
  even on a quick start. A correction removes the type under the lease and registry locks
  and restores it only after EC2 confirms the result.
- **The EC2 driver** MUST check a held machine before immediate placement, outside the locks.
  Under both locks it checks the identity before refreshing a type already present
  ([driver.md](driver.md#on-a-ready-host)). It MUST NOT fill a gap left by a deploy or retirement.
- **`retire`** MUST remove the type before any AWS call under the same lease lock it used
  to check holders ([operator.md](operator.md#retire), step 5). Until the type returns,
  another lease can only wait for a run.
- **In these steps, each write under [the host registry lock](#the-host-registry-lock)**, which the
  writer takes, re-reading the file under it, and releases after the rename, changing that record's
  `instance_type` and no other member but what operator.md's step writes in the same write:
  1. **A run's deploy step removes the record's `instance_type` before it decides its type**,
     whether it will then pass a type or none, holding [the lease state
     lock](#the-lease-state-lock) as well, as the next list says (pin P26). **A person's `deploy`
     that passes `InstanceType` removes it first, before `cloudformation deploy` runs** (pin P11),
     whatever the record held, the type it passes included. A host with no record, which every
     host is when there is no file, fails before it (D128). **A person's `deploy` that passes no
     `InstanceType` writes nothing here**, and keeps the type until its own read-back (pin P30).
  2. **Once `cloudformation deploy` has succeeded, `deploy` removes the record's `instance_id`, and
     `instance_type` with it in the same write**, as it already removes `instance_id`
     ([The instance ID](#the-instance-id)), so that only a read-back that fails or is malformed
     leaves a person's `deploy` that passed no `InstanceType` with no type (architect, 2026-11-23,
     for v0.09-T01, pin P30). For any other `deploy` the type is already gone, and this removes
     nothing more.
  3. **It reads the `InstanceType` parameter with `describe-stacks`**, holding no lock of this
     page's but the host's [`provision.lock`](#the-provisioning-runs-lock), which a run's deploy
     step holds through its run and a person's `deploy` holds for its life (pins P11 and P34). One call reads both
     `InstanceId` and `InstanceType` (architect, 2026-11-23, for v0.09-T01, pin P23).
  4. **A person's deploy MUST read EC2 and write the ID and observed type together.**
     A failed machine read leaves the ID alone. A run's deploy writes the ID alone and the
     start step records the type. The stack's parameter is checked on both paths.
- **A run's deploy step that fails, or is killed, anywhere after its step 1 leaves the record with
  no `instance_type`, by design** (architect, 2026-11-23, for v0.09-T01, pin P30), whether it was
  to pass a type or none. A failed run leaves none, and its next run records the type.
- **A person's `deploy` that passed `InstanceType` and fails or is killed anywhere after step 1
  leaves the record with no `instance_type`** (pin P11). A `cloudformation deploy` whose client is
  killed goes on running on AWS's side, so a type kept from before could be one the host no longer
  has, larger than it, and place would answer `ready` on a host smaller than the lease asked for,
  which D5 forbids. A missing type costs one run, never a stale type (D67's change note).
- **A person's `deploy` that passed no `InstanceType` and fails, or is killed, before its step 2
  keeps the record's `instance_type` as it was** (pin P30): it asked for no change of type, and an
  existing stack keeps its `InstanceType`'s previous value, so the deploy changed nothing the
  record says. **Only a read-back that fails or is malformed removes it**: once its step 2 has run,
  a failed `describe-stacks`, or an answer whose value is missing or not of the member's form,
  leaves no type (pins P11 and P30).
- **A record left with no type meets no size** (below): the next lease of that project answers
  `pending`, whatever other leases hold the host, and its run records the type (D66's change note;
  [driver.md, On a `ready` host](driver.md#on-a-ready-host), row 2). A failed deploy step of a
  provisioning run is logged in the host's [`provision.log`](#the-provisioning-runs-log), and the
  project's leases stay `pending` for the next run (D68). What `deploy` prints and logs is
  operator.md's.

**Which type a deploy passes is operator.md's** ([operator.md, deploy](operator.md#deploy),
[operator.md, provision](operator.md#provision)); this page says only which files it reads to find
it:
- **`deploy -InstanceType <type>` passes that type, for every host** (D67, D71).
  A `deploy` without it passes the stack's previous value, or the template's default for a host's
  stack it creates, and from v0.12 a type that meets the platform's default size for a new host of another
  platform, `m8a.xlarge` on `linux/amd64` and from v1.15 `m8a.4xlarge` on `windows/amd64` (D206 G4b), where
  `linux/arm64`'s stays `m9g.xlarge` (architect, 2026-11-26, for v0.12-T01, pin P41; operator.md owns it). Neither reads `stack-parameters.json`'s `InstanceType`
  ([Files in the checkout](#files-in-the-checkout)).
- **A provisioning run's command line is unchanged, `provision -Host <project>`, and from v0.12
  `provision -Host <project> -Platform <os/arch>` for a host of a platform other than
  `linux/arm64` alone, so a `linux/arm64` run's command line stays byte for byte as it was (D91,
  D101; architect, 2026-11-26, for v0.12-T01, pin P30; operator.md owns the command line), and the
  run finds
  its own type at its deploy step, in five steps, holding its
  [`provision.lock`](#the-provisioning-runs-lock) throughout** (D71, which changes D68; D68's
  change notes; architect, 2026-11-23, for v0.09-T01, pin P26, which replaces pin P13's read of
  the lease state file without a lock). It takes the other two locks only in [the order of the
  locks](#the-order-of-the-locks), the lease state lock, then the host registry lock
  ([driver.md, A resizing run](driver.md#a-resizing-run); [driver.md, Lock
  order](driver.md#lock-order)):
  1. **It takes [the lease state lock](#the-lease-state-lock) of the `<state folder>` it runs
     with** ([The provisioning run's start](#the-provisioning-runs-start)), **then [the host
     registry lock](#the-host-registry-lock)**, waiting for each as a lease command that changes
     leases does.
  2. **It removes the record's `instance_type` and writes the registry, then releases the host
     registry lock**, whether it will pass a type or none. From here until step 5 writes the type,
     place finds the record with no type and answers a new lease `pending` (pin P2).
  3. **It reads the lease state file, under the lease state lock still held**, read-only, and
     decides its type by one reading's time, as [Live leases and the lease
     horizon](#live-leases-and-the-lease-horizon) decides whether a lease is live and `ready`:
     - **When a live `ready` lease of the project holds the host, it passes no `InstanceType`**
       (D68's change note; architect, 2026-11-23, for v0.09-T01, pin P2(a)), so the stack's change
       set holds no resize and the host is not stopped. Its deploy still records the type it reads
       back, and `place_pending` then places or refuses the project's `pending` leases by that type
       (pin P1; [driver.md, place_pending](driver.md#place_pending)).
     - **Otherwise it passes the type the EC2 driver's `resize_target` gives for its project from
       that file's records, or none when it gives none** (D71's pin; [driver.md, Sizes and instance
       types](driver.md#sizes-and-instance-types)). `resize_target` counts only the project's
       `pending` records whose `driver` is the EC2 driver's name and whose size is in `SIZES`, the
       leases a run would place (pins P18 and P20), and from v1.15 gives on `windows/amd64` the smallest
       type that meets every one of them, of a GPU's when one of them asks for a GPU (D206 G5, G4c,
       G4f).
  4. **It releases the lease state lock, and only then calls AWS**, holding no lock of this page's
     but its own during the calls.
  5. **Once the stack's deploy has succeeded, it writes the type `describe-stacks` reads back**,
     under the host registry lock alone, as every `deploy` does (above; pins P11 and P23).

  **From v1.23 only a lease on the host of this run can hold it or size it** (D259 H1,
  [Live leases and the lease horizon](#live-leases-and-the-lease-horizon)). The driver MUST
  name the host as [the key requires](#a-hosts-platform-and-names) in both `get` and `create`, and
  the platform `check_pending` passes is the one stored in the lease record, never re-read from a
  flag (architect, 2026-11-26, for v0.12-T01, pin P32). **A resize runs
  provision's steps entire** (D71), each safe to
  repeat (D48), and **a run never takes a `ready` host out of `ready`** (D48, D68).
- **Why the order closes the race** (pin P26). `create` holds the lease state lock for its whole
  place ([driver.md, Ordering and concurrency](driver.md#ordering-and-concurrency)), so a `create`
  is either wholly before the run's step 1 or wholly after it. **Wholly before**, its `ready` lease
  is in the file step 3 reads, and the run does not resize the host under it. **Wholly after**, it
  finds the record with no type and answers `pending` by pin P2, until step 5 writes the type the
  host then has. **The argument holds for the leases in the run's own state folder**, the one
  `AGENTSPACE_STATE_DIR` names for it, whose lock it takes: a lease in another state folder is
  not seen by the run, and neither holds the host nor holds a place in the run's folder
  `pending`, as [driver.md, On a `ready` host](driver.md#on-a-ready-host) says (architect,
  2026-11-23, for v0.09-T01, pin P26). A lease created after the run's read is not in the run's
  type, and is placed or answered by the driver: while the project has a `pending` lease a run
  would place, place answers every new lease of the project `pending` (D66's change note; pins
  P2(b) and P20), and the run's
  `place_pending` places it if the host the run leaves meets it, answers it `unsatisfiable` with
  `no_capacity` when a live `ready` lease holds the host, and otherwise leaves it `pending` for the
  next run (pin P1).
- **A missing lease state file is no leases** (pin P26), as for every reader but the guard and
  `status -All` ([The lease state file](#the-lease-state-file)): no lease holds the host,
  `resize_target` gives none, and the deploy step passes no type. **A file that is not valid, or
  that cannot be read, MUST NOT be taken for no leases** (pin P26): the run's deploy step fails
  before it calls AWS, as a failed deploy step does, **with the type already removed by its step
  2**, which costs one run, and the leases stay `pending` ([operator.md,
  provision](operator.md#provision) gives the log line). Taking it for no leases could resize a host
  a `ready` lease holds; failing first spends no deploy.

**Who reads it, and what it means:**
- **The EC2 driver's place reads it from the record**, with the rest of the record, under the host
  registry lock as `create` already reads it, and makes no AWS call (D48, D66, D67). Whether a host
  meets a size is the driver's `meets`, by the map in
  [driver.md, Sizes and instance types](driver.md#sizes-and-instance-types). This page owns the
  member, never the map from size to type (D67).
- **A record with no `instance_type` meets no size** (D67, D71). No record written before v0.09
  has one, and each is valid. **A `ready` record with
  no `instance_type` answers `pending` and starts a run, whatever other leases hold the host, never
  `no_capacity`** (D66's change note; architect, 2026-11-23, for v0.09-T01, pin P2): so each
  project's first lease after v0.09's install answers `pending`, and its run records the type
  (D67, D70), resizing only when no live `ready` lease holds the host (pin P2(a), above). No
  file of the user's is edited for it. What place answers is driver.md's
  ([driver.md, On a `ready` host](driver.md#on-a-ready-host)).
- **A type that matches the member's form but that the map does not hold**, such as one a person
  set by hand, is valid in the file, and meets no size (D71's `meets`).
- **It never says whether the host runs** (D45). A record holds the type of a stopped host as it
  holds a running one's, and nothing in the registry records whether a host runs.
- **No lease command prints it** (D1), and nothing in a lease names an instance type.

**Its form, and programs built before v0.09:**
- **The member is optional, and `null` is never accepted for it**, as for every optional member
  ([The host registry](#the-host-registry)).
- **In code it is D71's pinned field, `agentspace_hosts::Host.instance_type: Option<String>`**,
  which E0.09-T02-S01 adds to `agentspace-hosts`: `None` when the member is absent, and the
  string as stored when it is present. A program that reads and writes the registry through that
  crate keeps the member by keeping the field (D71's pins).
- **It is written after `instance_id` and before `last_attempt_at`**, the order of the member
  table, which fixes a record's bytes (architect, 2026-11-23, for v0.09-T01, pin P4). A record
  without it is written as it was before v0.09, since an absent member adds no bytes. A reader
  MUST NOT depend on member order.
- **The file's `version` stays `0`** (architect, 2026-11-23, for v0.09-T01, pin P15). An optional
  member gives an older reader nothing to misread: a program built before v0.09 refuses a file
  that holds `instance_type` as not valid, by its schema, rather than reading it without the
  member, and so never writes such a file back without it.
- **So v0.09's programs MUST be installed together**, since a program of v0.08 left beside them
  fails on every registry that a `deploy` of v0.09, or a provisioning run of v0.09, has written
  the member into. The install is operator.md's
  ([operator.md, The install folder](operator.md#the-install-folder)). **A return to v0.08's
  programs after v0.09 has written the member needs it removed by hand** from every record that
  holds it (D67's change note; architect, 2026-11-23, for v0.09-T01, pin P15;
  [README](../README.md#install-it)).

### The last success

**A project in this section means one host by its whole key**, with its own
`provision.lock` and only its own leases (D259 H1,
[Live leases and the lease horizon](#live-leases-and-the-lease-horizon)).

**A record's `last_success_at` says that the host's last provisioning run succeeded, and when it
ended** (D77; architect, 2026-11-24, for v0.10-T01, pins P22 to P24). The driver reads it to decide
whether a run is due at once after the last one
([driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run)). This page owns
the member; when a run is started is driver.md's, and the run's steps and log lines are
[operator.md, provision](operator.md#provision)'s. Its form is in
[the table above](#the-host-registry).

**When a run has succeeded** (pin P22): **only when its placing step, step 9 of
[operator.md, provision](operator.md#provision), returned without error, and placed every `pending`
lease of the project it found or answered it `unsatisfiable`**, so that no lease failed to be placed
and none was left for a later run. A run that failed at any step before step 9 never reaches it. A
run whose placing failed as a whole, failed for one lease, or left one `pending` still exits 0, as
operator.md says, and has not succeeded: counting it a success would have every `get` of the lease
it stranded start a run at once, the loop D48's spacing exists to prevent (D77's change note). **A
run that has not succeeded writes nothing here, and the 5 minutes of D48 hold** before the next
start, but for a run that AWS had no host free for, which from v1.20 is followed after 1 minute (D252 A1). A
`pending` record that placing does not see, such as one whose size the driver does not
know, does not count against the run, a residual pin P22 accepts.

**Who writes it, and when** (architect, 2026-11-24, for v0.10-T01, pin P23):
1. **Only the run that succeeded, once, at its end**: after its step 9 returns and before its step
   10 and its `run done` line, still holding its own
   [`provision.lock`](#the-provisioning-runs-lock).
2. **Under [the host registry lock](#the-host-registry-lock) alone**, holding no lease state lock,
   which its placing released after each lease: it takes the lock, re-reads the file, sets that
   record's `last_success_at` and no other member of any record, writes the file, and releases the
   lock.
3. **Its value is the run's clock when it writes**, UTC, in the contract's form, as `last_attempt_at`
   is: the time the run ended (D77).
4. **A write that fails changes nothing else**: the run logs `success failed reason=<why>` in its
   [log](#the-provisioning-runs-log), as operator.md gives the line, and ends as it would have
   otherwise (pin P23). A file that has become not valid, or a record no longer there, is such a
   failure. The record then has no `last_success_at`, so the next start waits the 5 minutes, as
   after a run that failed.

**Who removes it** (architect, 2026-11-24, for v0.10-T01, pin P24): **every write that sets
`last_attempt_at` removes `last_success_at` in the same write**: the driver's, when it starts a run
([driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run), step 4), and the
run's own record of its start ([operator.md, provision](operator.md#provision), step 3). Without
it, a start in the same second as the end of the run before it would read as a run that had
succeeded before it took its lock, since both times can fall in one second (D77's change note).
Every other writer keeps it exactly as it read it ([The host registry](#the-host-registry)).

**What it tells a reader** (D77; pin P24):
- **The run that started at `last_attempt_at` succeeded when `last_success_at` is present and at or
  after `last_attempt_at`**, the two compared as instants, to the second, from the strings stored,
  so equal seconds read as a success. Absent, or before `last_attempt_at`, which only a person's
  edit or a clock set back during the run can make, it says no run has succeeded since the last
  start.
- **A run is due when no program holds the project's `provision.lock`, and `last_attempt_at` is
  absent or at least 5 minutes old, or the run that started at `last_attempt_at` succeeded** (D77). **From v1.20
  1 minute is enough when that run left the note `no-capacity`** ([The provisioning run's refused
  note](#the-provisioning-runs-refused-note); D252 A1).
  The driver applies the rule ([driver.md, Starting a provisioning
  run](driver.md#starting-a-provisioning-run), step 2); a record with no `last_attempt_at` is due
  by that alone, whatever `last_success_at` holds.
- **Until the run exits, its `provision.lock` is held**, so a lease created after the run's placing
  last read the lease state file, and before the run exits, starts no run and waits for a later
  `create` or `get`, a residual the architect accepted (architect, 2026-11-24, for v0.10-T01, pin
  P31; [driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run)).

**Its form, and programs built before v0.10** (D77's last bullet; architect, 2026-11-24, for
v0.10-T01, pin P27):
- **The member is optional, and `null` is never accepted for it**, as for every optional member
  ([The host registry](#the-host-registry)).
- **In code it is D81's pinned field, `agentspace_hosts::Host.last_success_at: Option<String>`**,
  written by D81's `set_last_success_at`, under the host registry lock as `set_instance_type` is.
  A program that reads and writes the registry through that crate keeps the member by keeping the
  field.
- **It is written after `last_attempt_at`**, the last member, in the order of the member table,
  which fixes a record's bytes. A record without it is written as it was before v0.10. A reader
  MUST NOT depend on member order.
- **The file's `version` stays `0`.** A program built before v0.10 refuses a file that holds
  `last_success_at` as not valid, by its schema, rather than reading it without the member, and so
  never writes such a file back without it. It then behaves as for any file that is not valid
  ([The host registry](#the-host-registry)): its `create` fails with `internal`, its `get` of a
  `pending` lease starts no run, its operator commands and ProxyCommand fail, its keeper keeps
  every holder as it is, and its guard stops no host.
- **So v0.10's programs MUST be installed together, with no provisioning run running**, as the
  lease state file's [`sized_for` and `plan`](#what-a-plan-lease-adds) require too (pin P27). The
  install is the README's ([README](../README.md#install-it)). **A return to v0.09's programs after
  a run of v0.10 has written the member needs it removed by hand** from every record that holds it
  (D77's last bullet; pin P27).

### Which host a connection reaches

**The host a lease is on, and so the host a connection through its alias reaches, is found from
the files on this page** (D49, D55; architect, 2026-11-20, for v0.07-T01, the dev lead's pin P7):
- **The ProxyCommand MUST match the lease's whole host key** (D259 H1, H5), including
  [the defaults for older records](#a-hosts-platform-and-names).
- **An operator alias, `agentspace-host.<host name>`, reaches the host named by that key**,
  whatever its record's state.

- **A lease alias names the lease whose alias it is**, from v0.11 (D49, as changed for v0.11-T01;
  architect, 2026-11-25, for v0.11-T01, pins P21 and P22; #0229): the record whose stored `project`
  and `id` build it, `agentspace-<project>-<first 8 characters of id>`, in any state, or a record
  stored `ready` whose `ssh.host_alias` it is, both compared exactly. **The lease's state is judged
  at one reading of the clock**: a record stored `ready` is `expired` when that reading is at or
  after its `expires_at`. Then:
  - **A `ready` lease reaches only a `ready` record matching its whole key** (D259 H1).
    The ProxyCommand MUST refuse any other match with exit 1 and no tunnel, even when a
    second host of the project is ready on the same platform.
  - **A lease that is `released`, `expired`, `unsatisfiable` or `pending` reaches no host**: the
    ProxyCommand refuses the connection before it reads the host registry.
  - **An alias that is no record's, or a missing lease state file, reaches no host**, and is
    refused before the host registry is read (D128).
  - **A lease state file that exists and cannot be read, or is not valid, refuses every
    argument** but a host's operator alias, whatever its form (D128).

  Until v0.11 a lease alias was matched only by a `ready` record's `ssh.host_alias`, and until
  v1.0-T04 every other case reached v0.06's box. The exact rules are
  [operator.md, From the ProxyCommand](operator.md#from-the-proxycommand)'s.
- **A ProxyCommand given no alias is refused**, and reaches no host (D128).
- **So a connection never reaches the wrong machine**: a lease reaches its own project's host on
  its own platform or none, and its lease alias checks the key under
  `agentspace-host.<project>`, or from v0.12 `agentspace-host.<project>.<os>-<arch>`, in
  agentspace's `known_hosts`
  ([A lease alias for a host](#a-lease-alias-for-a-host)).
- **The ProxyCommand and the keeper read the lease state file and the host registry without their
  locks.** Neither writes the lease state file, the keeper never writes the host registry, and the
  ProxyCommand writes it only to cache a missing `instance_id`, under its lock
  ([The instance ID](#the-instance-id)).

## The project list

**`%USERPROFILE%\.agentspace\projects.json` lists the projects that may have a host made (D54,
D55), and from v0.12 the platforms each MAY have a host made on (D91).** A host costs money while
it exists, so a mistyped project MUST NOT make one: no `lease` command ever adds a project, and from
v1.13 `agentspace project create` alone does (D191 P2). From v1.24 the five limits apply to every project request.
Platform approval governs making a host. A matching record in [the host registry](#the-host-registry)
lets a lease use that host without a new platform approval. A sibling's record gives no such approval
(D54; architect, 2026-11-26, for v0.12-T01, pin P3). Its schema is
[`schemas/state/projects.state.schema.json`](../schemas/state/projects.state.schema.json), draft
2020-12 and strict (D20), carried inside every program that reads it, and where this section and
the schema disagree, both are wrong and MUST be fixed together.

**The document** is `{"version":0,"projects":[<entry>, ...]}`:
- **`version`** is the integer `0`. A reader MUST refuse any other value as an invalid file.
- **`projects`** is an array of entries, each an object with these members, and no others; until
  v0.12 an entry held exactly the first two, and until v1.10 at most the first three:

| Member | Required | Value |
|---|---|---|
| `name` | Yes | The project, in the lease contract's normalized form: `^[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?$(?!\n)` |
| `approved` | Yes | The date the project was added, `YYYY-MM-DD`, in UTC when `agentspace project create` added it; until v1.13, the date Terry approved it: `^[0-9]{4}-(0[1-9]\|1[0-2])-(0[1-9]\|[12][0-9]\|3[01])$(?!\n)` |
| `platforms` | No | From v0.12: the whole list of platforms the project MAY have a host made on, each with the date it was added; until v1.13, the date Terry approved it (D91, D101; architect, 2026-11-26, for v0.12-T01, pin P4). An array of at least one approval, each an object with exactly two members, both required: `platform`, a normalized platform by the lease's normalized platform pattern, the lease state file's and lease.output.schema.json's, by its form and not from a list (pin P4): `^[a-z0-9]+/[a-z0-9]+(/[a-z0-9]+)?$(?!\n)`, and not one whose architecture is `aarch64` or that is `arm64/v8`; and `approved`, the date that platform was added for the project, in the form of the entry's `approved`. Written after `approved` |
| `repository` | No | From v1.10 (D181 G3): the project's one GitHub repository, `<owner>/<name>`, for which its [GitHub token](#a-projects-github-token) is made: the owner `^[A-Za-z0-9]([A-Za-z0-9-]{0,37}[A-Za-z0-9])?$`, a `/`, then the name, 1 to 100 of ASCII letters, digits, `.`, `_` and `-`, and neither `.` nor `..`; the schema's pattern is `^[A-Za-z0-9]([A-Za-z0-9-]{0,37}[A-Za-z0-9])?/(?!\.\.?$)[A-Za-z0-9._-]{1,100}$(?!\n)`. Absent, the project has no repository, and `github-token` stores no token for it ([operator.md, github-token](operator.md#github-token)). Stored as written: a reader MUST NOT change its case. Written after `platforms` when the entry has it, else after `approved` |
| `most_hosts` | No | From v1.23, the limit on the project's hosts across all platforms, an integer from 1 to 500. Absent means 8 (D259 H11). |
| `largest_size` | No | One of `xs`, `s`, `m`, `l`, `xl`, `2xl` or `4xl`. Absent means `2xl`. |
| `gpus` | No | An array of distinct values from `l4` and `l40s`. An empty array allows neither. Absent means `["l4"]`. |
| `most_disk_gib` | No | Total data disk GiB across hosts, an integer from 0 to 4294967295. Absent means 1024. |
| `disks_end` | No | From v1.25, the literal `true` for a new project or after confirmation for an older one (D265 H19). When absent, new leases keep the old terms. A change MUST NOT alter any existing lease. |
| `most_copies` | No | Copies kept across all regions, an integer from 0 to 4294967295. Absent means 10. |

- **From v1.24 (D261 G7) only Terry sets the limits.** The keeper MUST use
  [`agentspace project limits`](lease-api.md#agentspace-project-limits) with
  `--confirm <project>` on his word. A new project omits all five. A read supplies
  each missing value without rewriting the list. A lease on an existing host whose
  project has no entry uses the same defaults. An invalid list MUST fail placement.
- **The driver MUST count every record of the project under the lock that adds a host.**
  At the limit a new host gets `over_limit`. An existing one still takes leases within
  the other limits. A retry MUST NOT add a record over the limit. A plan counts at its
  selected size with its requested memory. A disk counts once per platform, host and
  name, at the largest of its observed size and its live reservations. A grow counts
  only the extra GiB. A project MAY have at most 64 live leases even with higher limits.
- **The driver and keeper MUST hold `hosts.lock` when reading or writing
  `limit-requests.json` in the state folder.** This atomically replaced object maps each
  project to its effective `limits`, the next question number (`next`), the questions
  already asked under those limits (`seen`), and the undelivered `pending` array of
  `number` and `question` pairs. A changed setting invalidates the old limits without
  dropping pending questions. A question names the member, amount requested and limit.
  For hosts, disk GiB and copies only a larger number MAY raise another question for
  the same limit until a setting changes. The driver keeps the largest request for
  each of those three in `seen`. GPU models and size names are separate questions.
  The keeper MUST append each new question once to `attention.log` before acknowledging
  delivery. The number lets a restart recognize a line already written. The watcher
  shows the last hour of questions on startup and new ones as they arrive.
- **A new project name MUST NOT contain two adjacent hyphens** (D259 H7). A reader still
  accepts an older entry by the stored form above.

- **A project is listed when an entry's `name` equals the lease's normalized project, exactly.** A
  reader MUST NOT normalize a stored name: one that is not in the normalized form fails the schema.
- **Which platforms an entry approves, from v0.12** (D91, D101; architect, 2026-11-26, for
  v0.12-T01, pin P4):
  - **An entry without `platforms` approves `linux/arm64` alone**, on the entry's `approved` date,
    which is what every entry written before v0.12 is.
  - **An entry with `platforms` approves exactly the platforms it lists**: `linux/arm64` is
    approved only if it is listed, whatever the entry's `approved` says. **So an entry that gains
    `platforms` and keeps `linux/arm64` MUST list it**, dated by the day it was added, which
    for a project listed before v0.12 is the entry's `approved`.
  - **A platform is approved when an approval's `platform` equals the lease's normalized platform,
    exactly**, and a reader MUST NOT normalize a stored platform, as for a name.
  - **The entry's `approved` stays required beside `platforms`**, and records when the
    project was added; with `platforms` present it approves no platform by itself.
  - **Approving a platform agentspace does not support has no effect**, a platform with a variant
    such as `linux/amd64/v3` included (pin P21): no lease on it reaches a host or makes one
    ([A host's platform and names](#a-hosts-platform-and-names)), and the entry is valid.
- **A platform's place in its entry is the number of its original host's saved connection name**
  (D194 N1; [A project's stable alias](#a-projects-stable-alias), Its number): the first platform of
  `platforms` is 001, the second 002, and an entry without `platforms` has `linux/arm64` at 001.
  **So a listed platform's place MUST NOT change**: a new platform MUST be added at the end of
  `platforms`, and a listed one MUST NOT be removed or moved. An entry that gains `platforms` MUST
  list `linux/arm64` first, which had 001 without it. No reader checks this: a file that breaks it is
  valid, and a saved connection by the numbered name then reaches another platform's host, or none.
- **A date that matches the pattern but names no real day**, such as `2026-02-30`, `2026-04-31`
  or `2026-02-29`, **makes the file not valid**, as a time that names no real instant makes the
  lease state file not valid, an approval's `approved` as well as the entry's. Days are counted in
  the proleptic Gregorian calendar.
- **Two approvals with one `platform` in an entry make the file not valid** (pin P4), compared as
  the strings they are stored as, whatever their dates, as two entries with one `name` do (below).
  The schema refuses two equal approvals, by `uniqueItems`, and two that name one of the three
  platforms v0.12 supports, by `maxContains`; it cannot refuse two that name any other platform
  with different dates, since JSON Schema cannot compare two items' members, so this rule covers
  them, and a reader treats such a file as one that fails its schema.
- **`platforms` with no approval, `[]`, makes the file not valid**, by the schema (pin P4).
- **Nothing in agentspace compares `approved` with the clock.** It records when the entry or
  the platform was added; a date in the future is valid.
- **Two entries with one `name` make the file not valid**, though the schema cannot refuse it, as
  two host records with one project do.
- **An object that names one member twice makes the file not valid.**
- **`repository` names the repository a project's GitHub token is for, from v1.10** (D181 G3). It is
  read by `github-token`, which refuses to store a token for a project whose entry lacks it, and from
  v1.13 by `agentspace project create`, which takes a new project's owner from the listed repositories
  (D191 P4). Nothing compares it with GitHub: a repository that does not exist is found when a person
  makes the token. `null` is never accepted for it.

**Who writes it, from v1.13: `agentspace project create`, which adds one entry, and agentspace's
keeper, who makes any other change on Terry's word** (D191 P1, P2, P5, replacing the yes from Terry
that D54 and D91 had each entry and platform take). Adding a project takes no yes. From v1.24 `agentspace project limits` also writes it, holding the same
lock from the read through validation and atomic replacement, changing only named
limits of one existing entry. From v1.25 [`agentspace project disks`](lease-api.md#agentspace-project-disks)
MUST hold the lease lock and then the host registry lock through the read, validation and atomic
replacement. Only a confirmed change MAY set `disks_end` to true or remove it on one listed project.
It MUST NOT rewrite existing leases. A repeat leaves the file unchanged.

**`agentspace project create`**
([lease-api.md](lease-api.md#agentspace-project-create)):
- **MUST hold [the host registry lock](#the-host-registry-lock)** from before it reads the file until
  after the rename, for a project that is listed already too, and MUST let it go before the project's
  GitHub token is asked for.
- **MUST add its entry last, and MUST NOT change any other**: each keeps its members, their order and
  their values. The entry holds `name`, `approved`, `platforms` unless it is `linux/arm64` alone, and
  `repository`, each date the UTC day it runs. From v1.25 it MUST append `"disks_end":true` to the new entry.
- **MUST check the whole new content by this section's rules before it writes**, and writes it as
  compact JSON followed by one LF, UTF-8 with no byte order mark, replaced atomically through
  `projects.json.<hex>.tmp` in the same folder ([Replacing a file](#replacing-a-file)).
- **Makes the file, with its one entry, when there is none**, and MUST NOT replace one that it cannot
  read or that is not valid: that is an error, and the file stays as it was.

**Until v1.13 a person wrote it, or the architect with Terry's yes, and never agentspace** (D54), each
entry's and platform's `approved` the date of that yes (D91; Q21). For v0.07 it held `agentspace` alone
(D54), and from v1.10 the keeper wrote an entry's `repository` on Terry's word (D181 G3). swimcoach
needed no entry while its host was the box; from v1.0-T04 its host is an ordinary one, made from its
entry like any project's, which Terry's `scripts\retire-v10-box-record.ps1` adds,
`{"name":"swimcoach","approved":"2026-11-30"}`, `linux/arm64` alone (D128).
- **At v0.12's install the architect adds `platforms` to `agentspace`'s entry**, listing
  `linux/arm64` on the entry's `approved`, and `linux/amd64` and `windows/amd64` on 2026-11-26, the
  day of Terry's yes (Q21, which writes it into the list at the install, when the programs that
  read `platforms` are in place). No other project gets a new platform (Q21).
- **A person MAY write it, so a reader MUST accept a UTF-8 byte order mark, and whitespace and line
  endings that JSON allows**, as for the stack parameters file. Bytes that are not valid UTF-8
  make the file not valid. For example:

  ```
  {"version":0,"projects":[{"name":"agentspace","approved":"2026-11-20"}]}
  ```

  and from v0.12, with `platforms`, written on one line:

  ```
  {"version":0,"projects":[{"name":"agentspace","approved":"2026-11-20","platforms":[{"platform":"linux/arm64","approved":"2026-11-20"},{"platform":"linux/amd64","approved":"2026-11-26"},{"platform":"windows/amd64","approved":"2026-11-26"}]}]}
  ```

  Whoever writes it writes compact JSON followed by one LF, a new entry's members in the order of the
  member table, and each approval's `platform` before its `approved`.

**Who reads it, and when:** the driver for limits in every placement from v1.24,
`project limits` and `project show` for the effective figures, `project disks` and
`project show` for the terms on new leases, and the driver in
`get`'s `check_pending` and `provision` for platform approval when making a host
([driver.md](driver.md#where-it-places-a-lease); [operator.md](operator.md#provision)), and from
v0.12 for a project with no record on the lease's platform, or the run's (D91). A reader
reads it while it holds [the host registry lock](#the-host-registry-lock), so its answer and the
record it adds agree. **From v1.10 `github-token` reads it too**, without that lock, for the
project's `repository`, before it reads a token from stdin; it writes no record
([operator.md, github-token](operator.md#github-token); D181 G4). **From v1.13 `agentspace project
create` reads it**, under the lock, as above, **and so does the project check that `create` of a lease
makes first, without the lock**: it only decides whether the project is known, and the driver reads the
file again under the lock when it places the lease ([driver.md, check_project](driver.md#check_project);
D191 U1). **From v1.13 a writer of an original host's stable alias reads it too**, `create`, `renew` and
`release` of a lease and a provisioning run's `place_pending`, once for each write it tries, for the
platform's place in the project's entry, **and MUST NOT take the host registry lock for it**: the writer
already holds the lease state lock. A list it cannot read fails no command
([A project's stable alias](#a-projects-stable-alias), Its number; D194 Y3). A reader SHOULD open it
sharing read, write and delete.

**A lease on a platform its project's entry does not approve, with no host on that platform, is
`unsatisfiable` with `no_capacity`**, and its message names the platform (D91; architect,
2026-11-26, for v0.12-T01, pin P3). **From v1.13 a `create` for a project with no entry, and no host on
the lease's platform, fails with the error `unknown_project`, whatever platform it names, and records no
lease** (D191 U1); until then it was `unsatisfiable` with `no_capacity` too, with a message of its own.
The first message is [lease-api.md, Fields](lease-api.md#fields)'s, the error's is
[lease-api.md, Messages](lease-api.md#messages)'s, which answer a `create` gets is
[driver.md](driver.md#where-it-places-a-lease)'s, and this page restates none of them. **An existing host needs no fresh platform approval.** The project's
limits still apply (D261 G7).

**Its form, and programs built before v0.12** (D91): **the file's `version` stays `0`**, and
`platforms` is optional, with `null` never accepted for it or in it. A program built before v0.12
refuses a file whose entry holds `platforms` as not valid, by its schema, and so its `create` fails
with `internal` for a project with no host, and its `provision` for one with no record fails,
as for any file that is not valid (below). **So v0.12's programs MUST be installed together**, as
the host registry's [`platform`](#a-hosts-platform-and-names) requires too, and Q21 has the
architect write `platforms` at the install itself. **The same holds for `repository`, from v1.10**
(D181 G3): a program built before v1.10 refuses an entry holding it, so the keeper MUST NOT write a
`repository` before v1.10's programs are installed.

**A missing file lists nothing** (D54), so a laptop without one makes no host until a project is added.
**Something at its path that is not a file, a file that cannot be opened, or a file that is not valid,
lists nothing either, but is an error** (architect, 2026-11-20, for v0.07-T01): `create` fails with `internal` and
changes nothing, rather than answer a terminal `unsatisfiable` for a project that MAY be listed; from
v1.13 `agentspace project create` fails with `internal` and leaves the file as it was;
`provision` fails with a message that names the file ([operator.md](operator.md#provision)).
**`get` of a `pending` lease never fails over it** (architect, 2026-11-20, for v0.07-T01): it
starts no run and answers as it would otherwise.

- **`AGENTSPACE_STATE_DIR` does not move it.** **Access rules:** inherited; agentspace sets none.
- **Never removed by agentspace.**

## The regions file

**`%USERPROFILE%\.agentspace\regions.json` names the current region, the one a new host is made
in, and agentspace's network in each region that has one** (D183 R1, R3 to R5; D184 L4; from
E1.11-T01-S02, #0494). **A host keeps the region it was made in for life** (D183 R1): its record
in [the host registry](#the-host-registry) says which, and this file never moves a host. The
current region is a laptop setting, which `agentspace-operator region -Set` changes; a region's
network is made and recorded by `agentspace-operator network -Region <region>`
([operator.md, region](operator.md#region), [network](operator.md#network)). Its schema is
[`schemas/state/regions.state.schema.json`](../schemas/state/regions.state.schema.json), draft
2020-12 and strict (D20), carried inside every program that reads it, and where this section and
the schema disagree, both are wrong and MUST be fixed together.

**The document** is an object with exactly these three members, in this order:
- **`version`**, the integer `0`. A reader MUST refuse any other value as an invalid file.
- **`current`**, the current region: an AWS region's name, `^[a-z]{2}(-[a-z]+)+-[0-9]{1,2}$(?!\n)`,
  such as `us-east-2`. It need not have a network; from E1.11-T01-S03 a stack deploy that creates a
  host in a region with none fails ([operator.md, The stack](operator.md#the-stack)), and that
  story's text there governs it.
- **`networks`**, an array of networks, at most one a region, each an object with exactly these
  three members, in this order:
  - **`region`**, the network's region, of `current`'s form;
  - **`vpc`**, its VPC's ID, `^vpc-[0-9a-f]{8,17}$(?!\n)`;
  - **`subnets`**, an array of at least one subnet, at most one a zone, each an object with exactly
    two members, in this order: **`zone`**, an availability zone's name, which MUST be the network's
    `region` followed by exactly one lowercase letter, such as `us-east-2a`; and **`subnet`**, that
    zone's public subnet's ID, `^subnet-[0-9a-f]{8,17}$(?!\n)`. A public subnet maps a public IPv4
    address at launch, and its route table sends `0.0.0.0/0` to an internet gateway.

**The reader is stricter than the schema**, and a file that breaks any of these rules is not
valid: a member named twice in one object, at any depth; a zone that is not its network's region
followed by one letter; two networks of one region; and two subnets of one zone. A UTF-8 byte order
mark before the document is accepted, and nothing else but whitespace around it.

**It is written in one form, byte for byte**, so two writers of one content write the same bytes:
serde_json's pretty form, two spaces an indent, the members in the orders above, the networks
sorted by `region` and each network's subnets by `zone`, then one LF; UTF-8 with no byte order
mark. **Every write replaces the whole file** through a temporary file in the same folder,
`regions.json.<hex>.tmp`, then a move over the file, as [Replacing a file](#replacing-a-file) says.
`<home>\.agentspace` is made when it is missing, with inherited rules; the file's own folder is
never made by a replace. A writer MUST NOT write a document that is not valid, and fails instead.

**A missing file is the default, and is not written by a read**:
`{"version":0,"current":"us-east-2","networks":[]}`, so a laptop that never ran `region` or
`network` makes new hosts in `us-east-2`, as before v1.11 (D107). **Something at its path that is
not a file, a file that cannot be read, or a file that is not valid is an error**, never the
default: each reader fails with its own message ([operator.md, region](operator.md#region)), and
no writer replaces such a file.

**Who writes it** (D183 R4, R5; D184 L4):
- **`agentspace-operator region -Set <region>`**, which reads the file, sets `current` and writes
  it, every network kept.
- **`agentspace-operator network -Region <region>`**, which reads the file again after its deploy,
  adds its region's network and writes it, `current` kept.
- **Each of the two commands reads the file right before its write and changes only its own
  member** (the architect's ruling, 2026-12-18): `region -Set` its `current`, `network` its own
  region's entry in `networks`, every other member kept as the file holds it at that moment.
- **`scripts/set-v111-us-east-2-zones.ps1`**, once, at v1.11's install, which records the
  `us-east-2` network that was made by hand before v1.11 from the VPC and subnets the stack
  parameters file names, in the writer's exact bytes, and copies a file that exists to
  `regions.json.before-v1.11` first.

**Who reads it:** `region`; `network`; and from E1.11-T01-S03 a stack deploy that creates a host,
for the current region and its network (D183 R1, R2); and from v1.19 `shared`, for its region's VPC
([operator.md, shared](operator.md#shared)). **Its IDs MUST NOT be printed** by any of
them (D183 R3), nor committed: a test uses made-up IDs in AWS's shapes.

- **`AGENTSPACE_STATE_DIR` does not move it.** **Access rules:** inherited; agentspace sets none.
- **Never removed by agentspace.**

## A lease's credential

**A ready lease's credential is three files in its lease folder, and its alias is one file in the
`<ssh folder>`'s `agentspace.d`, reached through one `Include` line in that folder's `config`
(D7, D9, D10).** What a caller is promised about them is
[lease-api.md](lease-api.md#the-credential)'s; this section says what the files are, byte for byte
where it matters, and how each step makes and removes them. Everything here is done by the v0
driver ([driver.md](driver.md)), inside the lease command that calls it, or, from v0.07, inside a
provisioning run that places a `pending` lease through the driver's `place_pending` (D48).

### The lease folder

**`%USERPROFILE%\.agentspace\leases\<id>\`**, one per lease that has a credential, where `<id>` is
the normalized lease ID (D21). It holds:

| File | What it is |
|---|---|
| `id_ed25519` | The private key |
| `id_ed25519.pub` | Its public key |
| `id_ed25519-cert.pub` | The certificate, which ssh finds beside the key by this name |

- **The writer MUST NOT put anything else in it**, except [renewal](#renewal)'s temporary files
  while a `renew` runs. `release` deletes the folder with whatever is in it, a temporary file left
  by a killed `renew` included.
- **`AGENTSPACE_STATE_DIR` does not move it** ([What moves which files](#what-moves-which-files)).
- **Access rules:** the folder's are inherited from `%USERPROFILE%\.agentspace`. The three files'
  are whatever the key tool gives them, unless a writer sets the private key's itself (below); the
  prototype sets none.
- **The private key MUST be OpenSSH-safe ([Access rules](#access-rules)), and MUST NOT be readable
  by any principal but the user, `SYSTEM` and `Administrators`** (lease-api.md: no other ordinary
  user of the machine can read it). How a writer meets that is its choice: it MAY rely on the rules
  its key tool gives the file, or set them itself.
- **A writer that sets the private key's rules itself MUST set exactly these, before it signs:**
  1. **Owner:** the user's SID, the user SID of the process's token.
  2. **Protected:** the DACL is protected from inheritance (`SE_DACL_PROTECTED`), so nothing is
     inherited from the lease folder.
  3. **Three allow entries, and no other entry:** `SYSTEM` (`S-1-5-18`) with full control,
     `Administrators` (`S-1-5-32-544`) with full control, and the user with at least read and write
     (modify, as Windows' `ssh-keygen` gives it, or full control).
  These are the rules `ssh-keygen` was seen to give the file (below), with the owner stated.
- **A writer SHOULD check the private key's rules before it signs**, whichever way it set them. If
  it cannot set them, or its check finds a principal other than those three that can read the key,
  `create` MUST fail with `internal` and leave nothing, as for any failed credential step
  ([Creation, in order](#creation-in-order)).
- **The public key and the certificate are not secret, and MAY be readable by everyone.**
- **What the prototype leaves, seen on 2026-11-18 with Windows' own `ssh-keygen`
  (OpenSSH_for_Windows 9.5p2, Windows 11 build 26300):** the prototype sets and checks no rules of
  its own, and `ssh-keygen` gives each file it writes a protected list of its own, whatever the
  folder passes down:

  | File | Its rules, none inherited |
  |---|---|
  | `id_ed25519` | `SYSTEM` and `Administrators` full control; the user modify |
  | `id_ed25519.pub`, `id_ed25519-cert.pub` | The same, and `Everyone` read |

  So the private key meets the requirement on that build, and Windows OpenSSH accepts it. Whether
  every Windows build does the same is [Q6](#open-questions).

### The key

- **An ed25519 key pair in OpenSSH's own formats**, as `ssh-keygen -t ed25519` writes them: the
  private key in the `-----BEGIN OPENSSH PRIVATE KEY-----` format, and the public key as one line,
  `ssh-ed25519 <base64> <comment>`. Any tool that writes these formats MAY make it. Windows'
  `ssh-keygen` ends the public key's line in CR LF and the private key's lines in LF; **a reader
  MUST accept either line ending in both.**
- **The private key MUST have no passphrase:** it MUST be stored unencrypted, which in OpenSSH's
  private key format means its cipher name and its KDF name are both `none`, so that any OpenSSH
  client loads it without asking for one ([lease-api.md](lease-api.md#the-credential)). **The
  writer MUST check that the key loads with an empty passphrase before it signs**, and fail the
  `create` if it does not.
- **Its comment SHOULD be `agentspace lease <id>`**, and MUST hold no line break. Nothing reads the
  comment.
- **A new key MUST NOT overwrite an existing one.** `create` MUST fail, changing nothing, when the
  lease folder already holds `id_ed25519` or `id_ed25519-cert.pub`; lease IDs are random UUIDs, so
  that happens only after a failure left files behind, which [creation](#creation-in-order) does
  not allow. A lease folder that exists without either file is used as it is. If making or signing
  the key then fails, the prototype keeps that folder with whatever the failed step left in it,
  and if a later step fails, it deletes the folder ([driver.md](driver.md#place-a-lease)).
- **`renew` MUST NOT replace the key.** It changes only the certificate.

### The certificate

**An OpenSSH user certificate for the lease's public key, signed by [the CA](#the-ca)**, written
as one line, `ssh-ed25519-cert-v01@openssh.com <base64> <comment>`, which Windows' `ssh-keygen`
ends in CR LF; a reader MUST accept CR LF or LF. Any tool that writes this format MAY make it; its
content MUST be exactly this:

| Field | Value |
|---|---|
| Certificate type | User (`SSH_CERT_TYPE_USER`, 1), never host |
| Public key | The lease's ed25519 public key, as in `id_ed25519.pub` |
| Serial | 0 in v0; not part of the contract ([lease-api.md](lease-api.md#the-credential)) |
| Key ID | The lease's normalized ID, so the host's log names the lease (D7) |
| Valid principals | Exactly one: the lease's `ssh.user`, `ubuntu` on today's box and on every Linux host, and from v0.12 `agent` on a `windows/amd64` host (D95) |
| Valid after | MUST NOT be later than the issue time, and SHOULD be 5 minutes before it (D24, #0029; [lease-api.md](lease-api.md#the-credential)). The back-dating never moves the valid-before time |
| Valid before | The issue time plus the TTL, exactly: the lease's `expires_at` |
| Critical options | None |
| Extensions | Exactly two: `permit-port-forwarding` and `permit-pty`, each with empty data. No `permit-agent-forwarding`, `permit-X11-forwarding` or `permit-user-rc` |
| Signature key | The CA's ed25519 public key; the signature is `ssh-ed25519`, made with the CA's private key |

- **The issue time is the signing step's reading of the clock in UTC, truncated to the whole
  second**, and the TTL is a whole number of seconds, so the valid-before time is a whole second
  and is recorded unchanged as `expires_at`. The writer MUST know that time exactly, so it MUST set
  the window as absolute UTC times, never as a time relative to the signer's own clock.
- **Its comment** is any text with no line break, and nothing reads it. It SHOULD be the public
  key's comment, `agentspace lease <id>`, which is what `ssh-keygen` writes.
- **The prototype's valid-after time is the issue time itself**, which meets the MUST and not the
  SHOULD ([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).
- Note on where this came from: the prototype signs with Windows OpenSSH's `ssh-keygen -s <CA key>
  -I <id> -n ubuntu -V <after>:<before> -O clear -O permit-pty -O permit-port-forwarding
  <public key>`, where `<after>` and `<before>` are `YYYYMMDDHHMMSSZ`. `-O clear` drops the default
  extensions before the two are added. `ssh-keygen -L` prints the window in the machine's local
  time with no zone, so a check that reads it that way MUST convert before comparing it with a UTC
  time.
- **`ssh-keygen` writes a certificate beside the public key it signs**, as `<name>-cert.pub` for
  `<name>.pub`. That is why the prototype's [renewal](#renewal) signs a copy under a temporary
  name.

### The alias file

**`<ssh folder>\agentspace.d\<alias>`, where `<alias>` is the lease's `ssh.host_alias`,
`agentspace-<project>-<first 8 hex digits of the id>`** ([lease-api.md](lease-api.md#fields)). One
file per lease, holding one `Host` block. The alias MUST match `^[A-Za-z0-9._-]+\z`, case-sensitively,
and MUST NOT start with `-`, because the ProxyCommand puts it on a command line
([operator.md](operator.md#the-proxycommand)); every alias `create` generates does.
**Three rules check an alias, and they stay three** (architect, 2026-11-19, for v0.06, gap FB-23):
this one; the operator's `-Alias` check, which is the same pattern
([operator.md, Command line](operator.md#command-line)); and the holder record's, which is stricter,
a letter or digit first and at most 128 characters ([The holder record](#the-holder-record)). Each
guards its own input. Every alias `create` generates passes all three, so they differ only for an
alias a person writes by hand, which reaches the operator alone, never the keeper's record.

**`agentspace.d` holds a second kind of file from v0.07: a host's operator alias,
`agentspace-host.<project>`**, and from v0.12 `agentspace-host.<project>.<os>-<arch>` for a host of
another platform ([A host's operator alias](#a-hosts-operator-alias); D47, D55, D91). Its
name passes the alias pattern above and the operator's `-Alias` check, and holds a dot, which no
lease alias does: a lease alias is `agentspace-`, a project of letters, digits and `-`, `-` and
eight hex digits. So no lease alias ever equals an operator alias's name, and the two kinds are
told apart by their owner marks as well (below).

**`agentspace.d` also holds `agentspace-project.<host name>`**
([A project's stable alias](#a-projects-stable-alias), D118, D259 H6). Its prefix and owner mark
distinguish it from lease and operator aliases. The connection name and any numbered name
appear only on its `Host` line.
**Every reader of `agentspace.d` MUST tell the three kinds apart by their owner marks, and MUST leave a
stable alias alone unless it is that reader's to write** (P2): today every program of agentspace's opens one name there and lists nothing, so each
meets a stable alias only at its own name, which it alone writes.

**Its bytes, exactly:** UTF-8 without a byte order mark, each line ending in one LF, the last
included, and every line after the second indented by two spaces. These are v0.06's bytes with
the host's key named in two lines, as [A lease alias for a host](#a-lease-alias-for-a-host) says
(D47, D53, D55, D128); v0.06's box's one line, `HostKeyAlias agentspace`, is written for no lease
from v1.0-T05:

```
# agentspace lease <id>; <comment>
Host <alias>
  User <user>
  IdentityFile "<key path>"
  CertificateFile "<certificate path>"
  IdentitiesOnly yes
  HostKeyAlias agentspace-host.<host name>
  UserKnownHostsFile "<known_hosts path>"
  StrictHostKeyChecking yes
  ProxyCommand <proxy command>
  ServerAliveInterval 30
  ServerAliveCountMax 4
  RemoteForward 127.0.0.1:8811 127.0.0.1:8811
  RemoteForward 127.0.0.1:53147 127.0.0.1:53147
```

| Placeholder | Value |
|---|---|
| `<id>` | The normalized lease ID |
| `<comment>` | Any text without a line break. It SHOULD say that agentspace wrote the file and that it MUST NOT be edited |
| `<user>` | The lease's `ssh.user`; `ubuntu` on today's box and on every Linux host, and from v0.12 `agent` on a `windows/amd64` host (D95) |
| `<key path>` | The private key's full path, with every `\` written as `/` and every `%` as `%%`, and nothing else changed: the drive letter and its `:` stay, as in `C:/Users/<user name>/.agentspace/leases/<id>/id_ed25519`. The path is the home folder as [The home folder](#the-home-folder) gives it, made full if it is relative, joined as text with `.agentspace\leases\<id>\id_ed25519`. **"Joined as text"** means: a relative home folder is first made full against the working folder; then any `\` or `/` at its end is dropped, unless it is all that follows the drive (`C:\` stays `C:\`); then the rest is appended after one `\`, which is not added when the home folder already ends in one, so a home of `C:\` gives `C:/.agentspace/...` (architect, 2026-11-19, for E0.05-T01-S05). A `/` inside the home folder's value is kept as given, and becomes `/` like every `\` (architect, 2026-11-19, gap FA-05). A writer MUST NOT otherwise change it: it MUST NOT expand a short (8.3) name, resolve a link, change case or add a `\\?\` prefix |
| `<certificate path>` | The certificate's full path, written the same way |
| `<proxy command>` | The ProxyCommand, with every `%` written as `%%` and nothing else changed: its `\` stay as they are |

- **Both paths are always in double quotes**, so a path with a space needs nothing more. A Windows
  path cannot hold a `"`, so none is ever escaped.
- **The ProxyCommand is the driver's** ([driver.md](driver.md#reachability)), and what it runs is
  [operator.md](operator.md#the-proxycommand)'s. This page owns how it is written into the file,
  and the default line.
- **By default it is the full path of agentspace's ProxyCommand program, in double quotes, then one
  space and the alias** (D8):

  ```
  "<program>" <alias>
  ```

  **When the program is a `.cmd` or `.bat` file**, which Windows runs only through its command
  interpreter, that interpreter comes first (D8):

  ```
  <system folder>\cmd.exe /d /c "<program>" <alias>
  ```

  | Placeholder | Value |
  |---|---|
  | `<program>` | The full path of agentspace's ProxyCommand program, with backslashes. **The lease CLI finds the program in the folder its own executable runs from** (D8), so a CLI that is one compiled program needs no checkout. The program is `agentspace-ssh-proxy.exe` there, or, when that file is not there, `agentspace-ssh-proxy.cmd` ([operator.md, How each program finds the others](operator.md#how-each-program-finds-the-others)). Its extension is compared without regard to case |
  | `<system folder>` | Windows' `System32` folder as a full path: `%SystemRoot%\System32`, with the value of `SystemRoot` written out, which is `C:\Windows\System32` on every machine seen. A `\` or `/` at the end of `SystemRoot`'s value is dropped first, so `C:\Windows\` gives `C:\Windows\System32` (architect, 2026-11-19, for E0.05-T01-S05). The text `%SystemRoot%` itself MUST NOT be written: ssh reads `%` as its own token, and Windows expands no variable in a ProxyCommand. **When `SystemRoot` is unset or empty and the interpreter form is needed, `create` MUST fail with `internal`**, as when the program is not found, saying in agentspace's own words that the lease's way to reach its host cannot be found because Windows' system folder is not known, and MUST NOT guess a folder (architect, 2026-11-19, gaps FA-06 and FB-20). The program's own form needs no `SystemRoot` |
  | `<alias>` | The lease's alias, written literally |

- **If the program is not in that folder, `create` MUST fail with `internal`**, as for any alias
  step that fails ([Creation, in order](#creation-in-order)), and say in agentspace's own words that
  the lease's way to reach its host cannot be found ([lease-api.md](lease-api.md#messages)).
- **A provisioning run's `place_pending` finds `<program>` of the default line as the lease CLI
  does, beside the running program's own executable** (D8; architect, 2026-11-20, for v0.07-T01),
  by the same rule and in the same form as the `<program>` row above says, and nowhere else. The run is
  `agentspace-operator.exe`, which D37 puts beside the lease CLI and the ProxyCommand program in
  every install and in `target\dist`. **If the program is not there, `place_pending` fails for
  that lease as `create` does above, and the lease stays `pending`**
  ([Creation, in order](#creation-in-order)). `AGENTSPACE_PROXY_COMMAND`, when the lease CLI that
  started the run had it set, still replaces the whole line, as the next bullet says
  ([The provisioning run's start](#the-provisioning-runs-start)). **A stand-in named by
  `AGENTSPACE_PROVISION_CMD` never calls `place_pending`.**
- **`AGENTSPACE_PROXY_COMMAND`, when set and not empty, replaces the whole line**, and the program
  is then not looked for ([lease-api.md](lease-api.md#environment)).
- **`create` MUST NOT read, check for or need a host's instance ID**, with or without the
  override: it reads a host registry record's `project`, `stack` and `state` alone, and the
  ProxyCommand reads `instance_id` when a connection is made (D21, D45;
  [The instance ID](#the-instance-id); [driver.md](driver.md#how-it-is-reached)). Until v0.07 this
  rule named the instance-ID cache, which v0.07 retires.
- **What a check can see of the default line, and so all that conformance asserts of it:** it has
  one of the two forms above; `<program>` is the full path of a file that exists; the interpreter
  form is used when, and only when, that file's extension is `.cmd` or `.bat`; and the line ends
  with one space and the alias.
- Note on where this came from: the prototype writes
  `C:\Windows\System32\cmd.exe /d /c "<checkout>\scripts\ssh-proxy.cmd" <alias>`, where
  `<checkout>` is the checkout whose `scripts\lease-cli.ps1` runs the `create`. Its `ssh-proxy.cmd`
  sits beside that script, which is the CLI's code, so it meets the rule above. It writes the
  Windows folder as the fixed text `C:\Windows`, which is `%SystemRoot%` on every machine seen.
- **This page's rule for writing the line also settles [driver.md Q6](driver.md#open-questions)**,
  how an override is escaped: like any ProxyCommand, by the `<proxy command>` row above and the
  line-break rule below.
- Note on where this came from: the prototype's `<comment>` is `written by
  scripts/lease-alias.ps1. Do not edit.`
- **The first line is the owner mark.** It MUST be written exactly as shown: `# agentspace lease `,
  the normalized ID, `;`, one space, then the comment. A reader recognizes an alias file by a first
  line, up to the first LF, that starts with `# agentspace lease `, followed by an ID and a `;`.
  Release and overwrite are decided by it. The prototype matches `# agentspace lease (\S+);` at the
  start of the line, and compares both the prefix and the ID without regard to case; a reader MUST
  accept at least the exact form.
- **A host's operator alias carries another owner mark, `# agentspace host <project>; <comment>`**,
  from v0.12 `# agentspace host <host name>; <comment>`
  ([A host's operator alias](#a-hosts-operator-alias)), **and it is never a lease's owner mark**:
  `# agentspace host ` does not start with `# agentspace lease `, so a lease's `create`, overwrite
  or `release` that meets an operator alias treats it as a file with no owner mark, and changes
  nothing (below). The match MUST stay so, whatever case rule a reader uses.
- **A project's stable alias carries a third owner mark, `# agentspace project alias <owner>
  <platform>; <comment>`** ([A project's stable alias](#a-projects-stable-alias); P1), **and it is
  neither a lease's nor a host's**: it starts with neither `# agentspace lease ` nor
  `# agentspace host `, and neither starts with it, so a lease's `create`, overwrite or `release`,
  and an operator command, that met one would treat it as a file with no owner mark, and change
  nothing. The match MUST stay so, whatever case rule a reader uses.
- **A path or ProxyCommand that holds a CR or LF MUST be refused**, writing nothing, because a line
  break would add directives to the block. **So MUST any other value the file holds** (the ID, the
  comment, the alias and the user), since each sits on one line (architect, 2026-11-19, for
  E0.05-T01-S05). ssh expands `%` tokens in these values, which is why a
  literal `%` is doubled.
- **The ProxyCommand MUST name the alias literally, never as ssh's `%n`** (card #0057; operator.md,
  [The ProxyCommand](operator.md#the-proxycommand)).
- **`User`, `HostKeyAlias`, `ProxyCommand` and the two `RemoteForward` lines are today's driver's
  values** (D9, D12): the board's forwards are [lease-api.md Q7](lease-api.md#open-questions), and
  another driver MAY write others ([driver.md](driver.md#reachability)). The rest of the format is
  fixed.
- **Access rules:** inherited from `<ssh folder>`, and MUST be OpenSSH-safe, since ssh reads it as
  a configuration file.
- **Written through a temporary file, `<ssh folder>\<alias>.agentspace-tmp-<hex>`, moved into
  `agentspace.d`**, and tried again while the old file is open ([Replacing a file](#replacing-a-file)). The temporary file MUST
  NOT be put in `agentspace.d`, because the `Include` glob reads every file there.
- **The writer MUST NOT put any file but alias files in `agentspace.d`.** A person's own file there
  is read by ssh like an alias file, and agentspace never deletes or replaces it. The operator's
  host aliases ([A host's operator alias](#a-hosts-operator-alias)) and, from v1.0-T00, the
  projects' stable aliases ([A project's stable alias](#a-projects-stable-alias)) are the two other
  kinds of file agentspace puts there.

**When the alias file already exists**, the writer reads its first line:
- **It names this lease, and its bytes equal the new ones:** nothing is written.
- **It names this lease, with other bytes:** it is replaced.
- **It names another lease, or it has no owner mark:** the writer MUST fail and change nothing.
  A host's operator alias's mark is no lease owner mark, so it is this case, and so is a
  stable alias's.
  Two kept leases never share an alias ([lease-api.md](lease-api.md#fields)), so this means a
  foreign file, a lease recorded in another state folder, or one a killed `create` left with no
  record ([Creation, in order](#creation-in-order)). **`create` then fails with `internal`, and
  MUST NOT draw another ID:** the file may be a person's, and an ID is drawn again only for the
  alias of a record ([lease-api.md](lease-api.md#fields)). This settles the second half of
  [Q9](#open-questions); the prototype does the same.
- **A provisioning run's `place_pending` first removes an alias file whose owner mark names the
  `pending` lease it is about to place** (architect, 2026-11-20, for v0.07-T01), since only a killed placement can
  have left it: a `pending` lease has no alias by contract
  ([Creation, in order](#creation-in-order)). The cases above then meet only a file that names
  another lease, or has no owner mark, and the placement fails on it, leaving the lease `pending`.
- **Something at that path that is not a file**, such as a folder, makes the write fail, and
  `create` fails with `internal`. **A symbolic link or other reparse point there is never
  followed, replaced or removed**: `create`, and `release`'s step 1, treat it as a foreign file
  (architect, 2026-11-19, from E0.05-T02-S03).

### A lease alias for a host

**A lease placed on a host has an alias file in the form above, with the host's key named in two
lines** (D47, D55, D128): `HostKeyAlias agentspace-host.<host name>`, and
one more line straight after it, `UserKnownHostsFile "<known_hosts path>"`. `<host name>` is the
host's name ([A host's platform and names](#a-hosts-platform-and-names); architect, 2026-11-26,
for v0.12-T01, pin P12), so the line is `HostKeyAlias agentspace-host.<project>` for a lease on a
`linux/arm64` host, byte for byte as before v0.12, and
`HostKeyAlias agentspace-host.<project>.<os>-<arch>` for a lease on a host of another platform,
whose key `UserKnownHostsFile` is then read for under that name (D91; architect, 2026-11-26, for
v0.12-T01, pin P7). The lease's alias, and so the alias file's name and its `Host` line, stays
`agentspace-<project>-<first 8 hex digits of the id>` on every platform (pin P7). Its bytes, exactly,
under the same rules as above (UTF-8 without a byte order mark, each line ending in one LF,
every line after the second indented by two spaces):

```
# agentspace lease <id>; <comment>
Host <alias>
  User <user>
  IdentityFile "<key path>"
  CertificateFile "<certificate path>"
  IdentitiesOnly yes
  HostKeyAlias agentspace-host.<host name>
  UserKnownHostsFile "<known_hosts path>"
  StrictHostKeyChecking yes
  ProxyCommand <proxy command>
  ServerAliveInterval 30
  ServerAliveCountMax 4
  RemoteForward 127.0.0.1:8811 127.0.0.1:8811
  RemoteForward 127.0.0.1:53147 127.0.0.1:53147
```

| Placeholder | Value |
|---|---|
| `<host name>` | The host name of the host the lease is placed on ([A host's platform and names](#a-hosts-platform-and-names); pin P12): the lease's `project`, which is the `project` of the host registry record the lease is placed on, and from v0.12, for a host of a platform other than `linux/arm64`, that project, `.` and the lease's platform written `<os>-<arch>`, which is that record's platform |
| `<user>` | The lease's `ssh.user`, as the driver wrote it: `ubuntu` on a Linux host, `agent` on a `windows/amd64` host (D95; architect, 2026-11-26, for v0.12-T01, pins P17 and P19) |
| `<known_hosts path>` | The full path of [agentspace's `known_hosts`](#agentspaces-host-keys), written as `<key path>` is: the home folder joined as text with `.agentspace\known_hosts`, then every `\` written as `/` and every `%` as `%%`, as in `C:/Users/<user name>/.agentspace/known_hosts` |
| Every other | As in [The alias file](#the-alias-file), above |

- **`create` writes this form for every lease**, the host being the `ready` record the lease is
  placed on ([Which host a connection reaches](#which-host-a-connection-reaches); D128). A
  provisioning run's `place_pending` writes this form for the host it made.
- **`StrictHostKeyChecking yes` stays**: a lease alias never accepts a new key. The key is put in
  agentspace's `known_hosts` by the operator's first connection to the host, during its
  provisioning run, before the record is `ready` ([Agentspace's host keys](#agentspaces-host-keys)).
- **The owner mark, the ProxyCommand line and its default, the temporary file, the access rules,
  the rules for an alias file that already exists and the order of writing and removal are
  [The alias file](#the-alias-file)'s**, above, and `release` removes it the same way. The
  ProxyCommand line names the lease's alias, and the ProxyCommand finds the host from the lease
  ([Which host a connection reaches](#which-host-a-connection-reaches); D49).
- **`renew` changes nothing in it**, as for every alias. A lease keeps the form it was placed with.
- **A path that holds a CR or LF is refused, writing nothing**, as for the other paths: the
  `<known_hosts path>` too.

### The `Include` line

**`<ssh folder>\config` reaches the alias files through one line, which agentspace adds once and
never removes:**

```
Include agentspace.d/*
```

**OpenSSH resolves the relative path against the user's own `~/.ssh` folder**, for any user
configuration file, one named with `-F` included; for the user's own `~\.ssh\config` that is the
config's folder (corrected by the architect, 2026-11-19, from E0.05-T01-S05's run on the box,
which found that a relative `Include` in a `-F` config elsewhere did not reach its own
`agentspace.d`). So in a moved `<ssh folder>` the line is written the same, and only ssh pointed
there reads it as that folder's ([What moves which files](#what-moves-which-files)). The line MUST be
above the config's first `Host` or `Match` line, because an `Include` after one belongs to that
block.

**`create` makes sure the line is there, before it writes the alias file.** It reads the config
whole, as bytes, skips a leading UTF-8 byte order mark, splits the rest at each LF, trims spaces,
tabs and CRs from both ends of each line, and looks at the lines in order:
- **A line equal to `Include agentspace.d/*`, before any `Host` or `Match` line, is found.**
  "Equal" here allows any run of spaces or tabs between the two words, ignores ASCII case, and
  allows nothing else on the line: a trailing comment or a second pattern makes it a different
  line. Nothing is written, but `agentspace.d` is created if it is missing.
- **A `Host` or `Match` line** is a line whose first word is `Host` or `Match`, in any ASCII case,
  followed by a space, a tab, `=` or the end of the line. A commented line (`#...`) is neither.
- **If the line is not found above the first block, but appears below it,** `create` MUST fail,
  change nothing in the config, and say that a person has to move the line to the top of the file.
  `agentspace.d`, made first, MAY stay, as for any failed `create` (gap FB-04; architect,
  2026-11-19, from E0.05-T02-S03). The message is
  [lease-api.md](lease-api.md#messages)'s.
- **If it is found nowhere, it is added as the first line**, after the byte order mark if there is
  one. So a line that is not equal, such as `Include agentspace.d/* # aliases`, gets a second,
  exact line above it, and ssh then includes each alias file twice ([Q10](#open-questions)). The
  steps:
  1. **The config is backed up first**, as `<ssh folder>\config.agentspace-backup-<time>`, where
     `<time>` is the UTC time as `YYYYMMDDTHHMMSSZ`. The copy MUST NOT overwrite an existing file,
     and its SHA-256 MUST equal that of the bytes read above. If either fails, `create` fails,
     leaving that backup, if it was made, and `agentspace.d`, which is created before the backup,
     and changes nothing else. A second insertion in the same second finds the first one's backup,
     and so fails; that happens only when a person removed the line in between.
  2. **The new config is the original's bytes with the line inserted**: the BOM if any, then
     `Include agentspace.d/*`, then a line ending, then every original byte unchanged. The line
     ending is CR LF when the original contains a CR LF anywhere, and LF otherwise. **Every other
     byte of the user's file MUST stay as it was**: a config with no final line ending keeps none,
     and an empty config (0 bytes, or only a BOM) becomes the line and one LF, after its BOM if it
     had one.
  3. **It replaces the config atomically**, through `<ssh folder>\config.agentspace-tmp-<hex>`, in
     one attempt. **The replace MUST keep the config's own access rules**, because Windows
     OpenSSH checks them, and a user's config MAY have rules other than its folder's;
     `ReplaceFile` on Windows does this. It does not keep the owner, which becomes the user
     running `create`; that is OpenSSH-safe, and no check needs an elevated process to show it
     (architect, 2026-11-19, from E0.05-T02-S03). If the replace fails part way and the config is gone, the
     temporary file is the only new copy, and MUST be kept.
- **If there is no config at all,** it is created holding exactly the line and one LF, with
  inherited access rules, and `<ssh folder>` and `agentspace.d` are created as needed. No backup is
  made.
- **A config that is a symbolic link, another reparse point, or read-only** (this settles
  [Q12](#open-questions)):
  - **When the line is found,** the config is only read, through the link if it is one, and nothing
    is written to it, as for any config.
  - **When the line has to be added, `create` MUST fail with `internal` before it backs the config
    up**, and MUST NOT write through the link, replace the link with a file, or change the file's
    attributes. `agentspace.d` MAY have been created by then, and stays. The message's `<why>`
    ([lease-api.md](lease-api.md#messages)) says that the configuration is a link or read-only, so
    that a person has to add the line to the top of the file.
  - Note on where this came from: the prototype reads through a link, and its replace's outcome on
    each of the three is unobserved. On a read-only file, `ReplaceFile` most likely fails after the
    backup was made, which leaves that backup; a run settles whether the prototype meets the rule.
- **Access rules of the backup and the temporary file:** inherited from `<ssh folder>`; agentspace
  sets none.

**The operator makes sure of the line too, before it writes a host's operator alias**, by exactly
these steps and with the same backup, temporary file, failures and refusals (architect,
2026-11-20, for v0.07-T01, the dev lead's pin P11): a config where the line is below the first
block, or that is a link or read-only and lacks the line, fails the operator's command, which changes nothing in the
config and says that a person has to add or move the line. What the operator prints then is
[operator.md](operator.md)'s. Every rule in this section that names `create` binds the operator
the same way, but for the lease-api.md messages.

**Nothing else in the config is agentspace's.** An `agentspace` entry the user wrote is the
user's, which no agentspace program uses from v1.0-T05
([operator.md](operator.md#the-agentspace-ssh-entry); D128), and agentspace never writes it.

**The backups are never deleted by agentspace.** There is one per insertion, which is once per
config unless a person removes the line.

### The host key

**From v1.0-T05 no lease alias checks a key in the user's own `known_hosts`**: every host's key is
in [agentspace's own `known_hosts`](#agentspaces-host-keys) (D47, D128), under the host's own
name. agentspace never writes the user's `%USERPROFILE%\.ssh\known_hosts`, and a line left there
for v0.06's box is the user's. Whether `create` SHOULD check for a host's key is
[Q3](#open-questions).

### Agentspace's host keys

**`%USERPROFILE%\.agentspace\known_hosts` holds the key of every host, each under
its own name, `agentspace-host.<project>`, from v0.12 `agentspace-host.<host name>`, and only ssh adds
to it** (D47, D55, D91; architect, 2026-11-26, for v0.12-T01, pin P12):
`agentspace-host.<project>` for a `linux/arm64` host, as before, and
`agentspace-host.<project>.<os>-<arch>` for a host of another platform, such as
`agentspace-host.agentspace.windows-amd64` (D95), so two hosts of one project never share a key's
name ([A host's platform and names](#a-hosts-platform-and-names)).
- **Written by `ssh`, never by agentspace, but for `retire`, which makes a retired host's lines
  comments** (D104; below). The first connection through a host's operator alias,
  which accepts a new key (`StrictHostKeyChecking accept-new`), makes ssh add the host's key under
  `agentspace-host.<host name>`, creating the file if it is missing
  ([A host's operator alias](#a-hosts-operator-alias)). A provisioning run connects that way before
  it records the host `ready`, so the key is there before any lease alias needs it.
- **From v1.20 a provisioning run looks whether ssh did add the key**, after the set-up's last connection and
  before it records the host `ready` (D252 A11, #0682; [operator.md, provision](operator.md#provision)). On Windows
  an ssh cannot open the file to add a key while another program reads or writes it. It then says
  `Failed to add the host to the list of known hosts`, and connects all the same. Sixteen first connections within 50
  milliseconds left 327 of 960 keys out that way, with no `retire` beside them (2026-12-30, Windows Server 2025,
  OpenSSH 9.5p2).
- **Read by `ssh`**, through the `UserKnownHostsFile` line of the host's operator alias and of every
  lease alias for that host, which name it by its full path
  ([A lease alias for a host](#a-lease-alias-for-a-host)).
  Those aliases check strictly, so a lease alias whose host's key is not there is refused by ssh.
- **agentspace MUST NOT read, write, move or remove it, with one exception, for
  `agentspace-operator retire` alone** (D104; architect, 2026-11-28, for v0.12-T06, pin P6), which
  the next rule bounds. Its format is OpenSSH's. Nothing in agentspace causes ssh to write the
  user's `%USERPROFILE%\.ssh\known_hosts`: every alias agentspace writes names this file.
- **From v0.12-T06, `retire` takes out the lines of the host it retires, and nothing else** (D104;
  architect, 2026-11-28, for v0.12-T06, pins P6 and P18; [operator.md, retire](operator.md#retire),
  step 9). **From v1.20 it makes each a comment in place** (D252 A11, #0682), and MUST NOT rewrite or
  replace the file, nor run `ssh-keygen -R`, which does both:
  - **It checks that the file exists first**, since `ssh-keygen -F` on a missing file exits 255: a
    missing `known_hosts` is left missing, and no program is started for it.
  - **It finds the lines through the real `%SystemRoot%\System32\OpenSSH\ssh-keygen.exe` alone**,
    started by that full path through no seam: `ssh-keygen -F agentspace-host.<host name> -f <its
    full path>` exits 0 when the file holds a line for the host, hashed or plain, says each one's
    number and prints it, and exits 1 when it holds none. **The file MUST NOT be held open meanwhile**, since
    Windows' OpenSSH cannot read it beside a program that can write to it.
  - **It then opens the file for reading and writing, sharing read and write and not delete, and reads each
    line again.** It marks them only when each is what `-F` printed, and otherwise starts again with `-F`.
  - **It writes `#` over the first byte of each**, which OpenSSH reads as a comment. No other byte of
    the file changes, a line's end included, which replaces pin P23's leave for `-R` to rewrite it.
    A line that is a comment already is left, and so is one a person marked `@cert-authority` or
    `@revoked`.
  - **Then it removes `known_hosts.old` when it is there**, whoever left it.
  - **It costs about 110 bytes for each retired host**, which stay as a comment and which nothing
    removes. `retire` never touches another host's line, and never creates the file.
- **Several writers can meet here, and no line is lost** (D104; from v1.20, D252 A11, #0682): ssh,
  adding a new host's key as its first connection through an operator alias accepts it, and any
  number of `retire`s of other hosts. ssh only appends, so no line's place in the file ever moves, and
  a `retire` writes one byte inside a line that was already there, one that no other program writes.
  **On Windows they can keep each other from opening the file for some milliseconds**: a `retire` tries
  again, and a provisioning run looks for the key and connects once more when it is missing. An ssh through a
  lease's alias that meets such a moment refuses the host that once, and works when it is run again.
  So the file has no lock and needs none
  ([What two commands at once can see](#what-two-commands-at-once-can-see)). **An `ssh-keygen -R` that a
  person runs is not safe beside them**: it replaces the file, and loses a line that ssh adds between
  its read and its rename. That host's next connection through its operator alias accepts the key
  again, and until then its lease aliases are refused.
- **A host whose key changes**, such as one whose instance was replaced, **is refused by every
  alias, the operator's included**, since `accept-new` accepts only a name with no key. A person
  removes the old line, with `ssh-keygen -R agentspace-host.<host name> -f <its full path>`, and the
  next operator connection accepts the new key.
- **`USERPROFILE` moves it; `AGENTSPACE_STATE_DIR` and `AGENTSPACE_SSH_DIR` do not**
  ([What moves which files](#what-moves-which-files)).
- **Access rules:** what ssh gives a file it creates in `%USERPROFILE%\.agentspace`, inherited;
  agentspace sets none.
- **Never removed by agentspace**: `retire` makes lines of it comments, and never removes the file.

### Creation, in order

**For a lease that is to be `ready`, the v0 driver does these, in this order, inside `create` and
under [the lease state lock](#the-lease-state-lock):**
1. **Checks the CA** by the five checks of [Its checks](#its-checks), and no others, and fails if it
   is not usable. `create` MUST NOT create a CA ([lease-api.md](lease-api.md#the-credential)).
2. **Refuses an existing key** ([The key](#the-key)), and creates the lease folder.
3. **Makes the key pair**, and checks that it loads with an empty passphrase.
4. **Signs the certificate** ([The certificate](#the-certificate)).
5. **Makes sure of the `Include` line** ([The `Include` line](#the-include-line)).
6. **Writes the alias file** ([The alias file](#the-alias-file)).

Then `create` writes the record ([The lease state file](#the-lease-state-file)), and then, from
v1.0-T00, still under the lock, its project's stable alias for the lease's host
([A project's stable alias](#a-projects-stable-alias); D118), whose failure fails no `create`.

**For a lease that is `unsatisfiable`, `create` writes only the record**, with its reasons and
`driver`. It runs no CA check and makes no file, so a laptop with no CA still gets an
`unsatisfiable` answer.

**For a lease that is `pending`, `create` writes only the record too** (D48), with `driver`: no
lease folder, no key, no certificate and no alias. **It first checks the CA by the five checks of
[Its checks](#its-checks)**, as step 1 does for a `ready` lease, and a CA that fails them fails
`create` as for a `ready` lease, with the same message and no record (architect, 2026-11-20, for
v0.07-T01). What
it writes to the host registry, if anything, is in [the host registry's states](#its-states).

**A provisioning run places a `pending` lease by the same six steps**, through the EC2 driver's
`place_pending`, and then writes the record `ready`
([The lease state file](#the-lease-state-file); [driver.md](driver.md#place_pending)). **It takes
the lease state lock once for each lease** (architect, 2026-11-20, for v0.07-T01): under it, it re-reads the
state file, skips the lease if its record is no longer `pending`, and otherwise places it and
writes its record before it releases the lock, and from v1.0-T00 writes its project's stable alias
for the platform in the same hold, once the record is written
([A project's stable alias](#a-projects-stable-alias); D118). The six steps and every rule below bind it as they
bind `create`, with one exception: **before step 2, it removes an alias file at the lease's alias whose owner mark names that ID,
then that ID's lease folder, with everything in it** (architect, 2026-11-20, for v0.07-T01), since only a
killed placement can have left them: a `pending` lease has none by contract. Step 2's refusal of
an existing key then finds none. An alias file there that names another lease, or has no owner
mark, is not removed, and step 6 fails on it ([The alias file](#the-alias-file)). A removal that
fails is a failed step. **A failure at any step leaves the record `pending`**, never
`unsatisfiable` (D48), and removes every file and folder that placement made, as for a failed
`create`.

**What `create` says when a step fails is lease-api.md's** ([Messages](lease-api.md#messages)),
under the rules for an `internal` message there, which forbid a path, the user's name and another
program's output ([lease-api.md](lease-api.md#exit-codes-and-errors)). A CA with either file
missing gives the "No CA" message. Any other failed check of the CA gives a message in
agentspace's own words that says the CA is not usable and that the operator's `ca` says why,
never the check's own output. The same holds for `renew`.

- **An alias file MUST NOT exist without its lease's key and certificate**, so it is written last
  and, at release, removed first.
- **A failure at any step MUST remove every file and folder this `create` made, and MUST leave no
  record** (#0029; [lease-api.md](lease-api.md#concurrency-and-atomicity), which also says what
  `create` does when a removal fails). The lease folder is deleted only if this `create` made it,
  and the alias file only if its owner mark names this lease.
- **An `Include` line, a config backup, `agentspace.d` and `%USERPROFILE%\.agentspace\leases\`
  that the failed `create` made stay, and `create` MUST NOT remove them** (the folder of lease
  folders is shared by every lease, as `agentspace.d` is; architect, 2026-11-19, from
  E0.05-T02-S02) (this settles [driver.md Q18](driver.md#open-questions)). The line
  is meant to stay, and removing it would be a second edit of the user's config that could fail
  too; the backup is a person's record of the config before the line; and the folder holds nothing
  of the lease. None of them is a lease, a key, a certificate or an alias, so lease-api.md's rule
  for a failed `create` holds. Its message SHOULD then say that no lease was recorded, never that
  nothing was changed ([lease-api.md](lease-api.md#messages)). The prototype leaves them too.
- **A `create` killed after it wrote the alias file and before it wrote the record leaves a lease
  folder and an alias file that no record names.** No command can release them, since `release`
  needs a record, and a later `create` fails only if its new ID's alias happens to be that one,
  because `create` draws again for the aliases of records, never of files
  ([The alias file](#the-alias-file); [Q9](#open-questions)).
- **Elevation:** `create` and `renew` do not refuse to run elevated, unlike the operator's `ca`
  ([The CA](#its-access-rules)). The files an elevated `create` makes MAY then be owned by
  `Administrators`, which OpenSSH-safe allows; this is unobserved.

### Renewal

**`renew` replaces the certificate and nothing else of the lease's.** The key, the alias file and
the `Include` line MUST NOT be touched. **From v1.0-T00 it then rewrites its project's stable alias
for the lease's host** (step 9 below; [A project's stable alias](#a-projects-stable-alias);
D118), which is not the lease's alias file, since a later `expires_at` can move the stable alias
to this lease.

**What a failed `renew` MUST leave (#0041, point 3):** the lease's `expires_at`, `ttl_seconds` and
certificate exactly as they were ([lease-api.md](lease-api.md#concurrency-and-atomicity)). So the
previous certificate MUST be kept, byte for byte, until the record with the new `expires_at` is
written, and put back if that write fails. `id_ed25519-cert.pub` MUST NOT ever be part written.

**The order that meets it, which the rewrite SHOULD follow**, all under the lease state lock:
1. **Check the CA**, and fail, changing nothing, if it is not usable.
2. **Require `id_ed25519` and `id_ed25519.pub`** in the lease folder, and fail, changing nothing,
   when either is missing. A missing certificate is not an error.
3. **Sign a new certificate under a temporary name:** copy `id_ed25519.pub` to `renew-<hex>.pub` in
   the lease folder, and sign the copy, which gives `renew-<hex>-cert.pub` beside it, valid from
   this command's issue time ([The certificate](#the-certificate)).
4. **Keep the previous certificate**, if there is one, as `renew-<hex>-previous-cert.pub` in the
   lease folder, by copy or hard link.
5. **Move `renew-<hex>-cert.pub` over `id_ed25519-cert.pub`** in one rename, so ssh finds the old
   certificate or the new one, never part of either.
6. **Write the record** with the new `expires_at` and `ttl_seconds`
   ([The lease state file](#the-lease-state-file)).
7. **If step 5 or 6 failed, move `renew-<hex>-previous-cert.pub` back over
   `id_ed25519-cert.pub`**, or, when there was no previous certificate, delete the new one.
8. **Delete every `renew-<hex>` file**, whether or not anything failed.
9. **From v1.0-T00, once step 6 succeeded, write the project's stable alias for the lease's
   host**, still under the lock ([A project's stable alias](#a-projects-stable-alias)). A
   failed write fails no `renew`, and a `renew` that failed at an earlier step makes none.

- **A `renew` killed between steps 5 and 6 leaves the new certificate under the old record**, and
  nothing puts the old one back: a killed process cannot. The next `renew` or `release` settles
  the lease ([Q11](#open-questions)).
- **The temporary files are `renew-<hex>.pub`, `renew-<hex>-cert.pub` and
  `renew-<hex>-previous-cert.pub`**, with one `<hex>` per `renew`. A killed `renew` can leave any
  of them, and `release` removes them with the folder.
- Note on where this came from: the prototype does steps 1, 2, 3, 5 and 8, and its CLI then writes
  the record. It keeps no copy of the previous certificate, so a failed write of the record leaves
  the new certificate in place
  ([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).

### Release, and what it leaves

**`release` of a lease whose stored state is `ready` or `released`, or `pending` with a `driver`,
removes its files** (D10; architect, 2026-11-20, for v0.07-T01):
1. **The alias file, `<ssh folder>\agentspace.d\<alias>`**, if it exists and is a file. A missing
   alias file is not an error.
2. **The lease folder, `%USERPROFILE%\.agentspace\leases\<id>\`**, with everything in it, if it
   exists. A missing folder is not an error. **A file where the home folder, `.agentspace` or
   `leases` has to be is**: it is never read as a missing lease folder, and `release` fails with
   lease-api.md's "Credential or alias not deleted" message, its `<why>` "the folder for leases is
   a file, not a folder" (architect, 2026-11-19, from E0.05-T02-S02).

**What a failed `release` MUST leave (#0041, point 3):** never a record that is `ready` while its
alias, key or certificate is gone ([lease-api.md](lease-api.md#concurrency-and-atomicity)). It
leaves the lease as it was, or `released` with some of its files left, and a retried `release`
of the `released` record MUST then remove whatever is left. Within the files, the alias file MUST
go before the lease folder, so that an alias never points at a key that is gone.

**The order that meets it, which the rewrite SHOULD follow**, all under the lease state lock:
1. **Check the alias file's owner mark**, if the file exists. If it names another lease, or it has
   none, `release` MUST fail with `internal` and change nothing, the record and the lease folder
   included. **Something at the alias's path that is not a file, such as a folder, is treated as a
   file with no owner mark**: `release` fails the same way and deletes nothing (architect,
   2026-11-19, gap FA-07). **So does a file where `<ssh folder>` or its `agentspace.d` has to be**:
   it is never read as a missing alias file, and `release` fails with `internal` and deletes
   nothing, its message saying which folder is a file (architect, 2026-11-19, from
   E0.05-T02-S03).
2. **The writer MUST record the release** unless it is already recorded. An explicit release before
   expiry MAY replace a silent release ([When a hold ends](#when-a-hold-ends)).
   **Then, from v1.0-T00, for a lease stored `ready` or `released` before the release, write the
   project's stable alias for the lease's host**, before step 3 ends any connection or deletes
   the alias file ([A project's stable alias](#a-projects-stable-alias); D118), so that it moves to
   another `ready` lease, or goes, while this lease's files are still there. A failed write fails
   no `release`.
3. **A host releasing or resizing its own lease skips the walks** (#0738). It still removes the alias
   file and logs why no connections were ended, as [the driver specifies](driver.md#the-order-of-a-release).
   **Otherwise the driver MUST end the lease's connections on the laptop and delete the alias file between the first two
   walks** (D59, as D63 and pin P23.3 changed it, and as changed for v0.10-T03): the driver ends
   the ssh clients that use the lease's alias, the keeper's holder among them, through
   `agentspace-connections`; deletes the alias file; ends them again; from v0.10 ends them again
   for as long as the walk before ended a client, within driver.md's bounds; and logs one line for
   all its walks in [the release log](#the-release-log). The second walk runs whether or not the
   alias file's deletion succeeded. What it ends, how, the order, the bounds and the line's text
   are
   [driver.md, Ending a lease's connections](driver.md#ending-a-leases-connections)'s (corrected
   by the architect, 2026-11-22, for v0.08-T03: this step read one walk before the alias's
   deletion, from before P23.3).
4. **Delete the lease folder**, as above, only when the alias file's deletion in step 3 succeeded.

- **A failed deletion, of the alias file in step 3 or of the lease folder in step 4, fails
  `release` with `internal`**, after step 3's last walk and its log line, with lease-api.md's "Credential or alias
  not deleted" message ([Messages](lease-api.md#messages)), and the record stays `released`. A file
  that another process holds open without sharing delete for the whole of the wait is such a failure ([Replacing a
  file](#replacing-a-file)). `release` run again
  finishes the job.
- **A foreign file at the alias's place** fails every `release` of the lease, in either state,
  until a person moves or deletes that file, which is not agentspace's; `release` then succeeds
  ([driver.md Q13](driver.md#open-questions)).
- Note on where this came from: the prototype deletes the alias file, then the lease folder, and
  then writes the record, so a failure to delete the folder leaves a `ready` record with no alias.
  Its `release` of a `released` record touches no files
  ([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).

- **`release` MUST NOT need a CA, and MUST NOT make a CA check.**
- **`release` MUST NOT change `<ssh folder>\config`.** The `Include` line stays, on purpose: it is
  how the next lease's alias is found.
- **`release` of a `pending` record that carries a `driver` hands it to that driver's release, as
  for a `ready` one** (architect, 2026-11-20, for v0.07-T01; [driver.md](driver.md#release-a-lease)):
  under the lease state lock it checks the alias file's owner mark, writes `released`, ends the
  lease's connections, finds none, and logs its line ([The release log](#the-release-log)), then
  removes the alias file at the lease's alias only if its owner mark names this lease, then the lease's
  folder with everything in it. A missing file or folder is not a failure. Only a killed placement
  can have left them, since a `pending` lease has none by contract. It reads neither the host
  registry nor the project list. **With no home folder, the cleanup is skipped and the release still
  succeeds**, since a `pending` lease needs no file. A later `release` of the `released` record,
  with the home set, removes what is left, as for any `released` record. A `pending` record with no
  `driver` asks none and touches no file. A provisioning run that reads the lease state file
  afterwards finds the record `released`, and never places it
  ([The lease state file](#the-lease-state-file)).
- **A killed placement's leftovers for a record still `pending` are also removed first by that
  lease's next placement** (architect, 2026-11-20, for v0.07-T01;
  [Creation, in order](#creation-in-order)).

**What release leaves:**
- **The certificate stays valid until it expires**, on every host that trusts the CA, for anyone
  who copied it and its key. It is not revoked (D10; card #0010 replaces this).
- **No process holding the lease's alias that step 3's walks can end**, since step 3 of the order
  above ended them ([driver.md, Release a lease](driver.md#release-a-lease); D59, as changed for
  v0.10-T03). A process started after its last walk is outside that claim: the Claude desktop app
  can start the ProxyCommand again from its own copy of the alias's line after the alias file is
  gone (#0229). A connection the walks could not end is logged
  ([driver.md, Ending a lease's connections](driver.md#ending-a-leases-connections)).
- **The record**, `released`, in the lease state file.
- **The `Include` line, `agentspace.d` (empty if no other lease is ready) and any config backup.**
  From v1.0-T00 `agentspace.d` also holds the stable alias of each host with a
  `ready` lease, which no longer names this lease, and the operator aliases
  ([A project's stable alias](#a-projects-stable-alias)).
- **`%USERPROFILE%\.agentspace\leases\`**, empty or not. Release removes only the lease's own
  folder.
- **The keeper's holder, if it was holding the board's forwards through this lease's alias, is
  one of the clients that step 3 ended.** That is the holder of the lease's host
  ([Another host's holder](#another-hosts-holder)). The keeper finds it gone, waits its release grace, and
  then starts a holder through another of the host's ready leases, if there is one
  ([keeper.md, Release grace](keeper.md#release-grace)).
- **The lease's host, its record in the host registry, and every file in its folder.** Releasing a
  lease never changes a host (D25).

### The release log

**`<state folder>\release.log` records what a release did to the lease's connections** (D59, as D63
changed it; the dev lead's pin P16; architect, 2026-11-21, for v0.08-T01), **and from v1.08 how each
`agentspace-operator down -Unleased` ended** (D175 K14, #0478; below). A release's line is written by the
EC2 driver's `release` at step 3 of [the order above](#release-and-what-it-leaves), after all its
walks, so after the alias file's deletion and before the lease folder's, and its line texts
are [driver.md, Where the count is logged](driver.md#where-the-count-is-logged)'s. This section
owns the file as a file.
- **A line's form is [the guard's log's](#the-guards-log) (v0.08-T01's pin P2)**, with the lease in place of
  the host: a UTC time in the form `YYYY-MM-DDTHH:MM:SSZ`, one space, `lease=<id>`, one space, then
  driver.md's text:

  ```
  <time> lease=<id> <text>
  ```

  `<id>` is the lease's normalized ID ([The lease state file](#the-lease-state-file)).
- **From v1.08 the text ends with ` last-look=<n>`** when a walk of the release read the process list
  (D172 K11, #0472): after driver.md's final period, the Windows file time, in decimal, at which the
  last such walk looked for the lease's clients. What it means and when it is absent are driver.md's.
  **No program of agentspace reads it.** The conformance cases check its form, and it says to a person
  which clients a release cannot have seen.
- **From v1.20 the text can have ` left=<n>` right before that**: how many processes the release left running
  below the lease's connections, when there is one (D252 A15, #0684;
  [driver.md, Where the count is logged](driver.md#where-the-count-is-logged)).
- **Its bytes:** UTF-8 without a byte order mark, each line ending in one LF. **Opened for append,
  sharing read, write and delete**, as the guard's log is, and each line written whole, in one
  write at the end of the file. **A reader SHOULD share the same.**
- **It is created when the driver writes its first line**, a release's or, from v1.08, a
  `down -Unleased`'s, if it is missing, in the `<state folder>`. `release` has already made that
  folder by writing the record, and `down -Unleased` never makes it. **It follows
  `AGENTSPACE_STATE_DIR`**, as `leases.json` does ([What moves which
  files](#what-moves-which-files)), so a check that sets the variable gets a log of its own.
- **From v1.05 a release that asks the last release's stop appends a second line after the first**
  (D158 U6): `<time> lease=<id> stop asked project=<project> platform=<os/arch>[ host=<host name>]`, in the form
  above, written when the stop's start was begun, after the release step and its line, and not at
  all when no stop is asked, so a release writes one line or two. The writer MUST add
  ` host=<host name>` after the platform only for nondefault hosts (D259 H7, H10). Readers
  MUST accept both forms. A line without the field identifies the original host of the
  project and platform. The line contains no alias, path, stop arguments or `last-look`
  ([driver.md, The last release's stop](driver.md#the-last-releases-stop)).
- **From v1.08 every run of `agentspace-operator down -Unleased` that gets past its checks of the
  command line adds exactly one line as it ends**, whether a release or a person started it (D175 K14,
  E1.08-T02-S04, #0478; [operator.md, down](operator.md#down)). It names the host, since the command
  knows no lease:

  ```
  <time> host=<host name> <text>
  ```

  `<host name>` is [the host's name](#a-hosts-platform-and-names), and `<text>` is one of three:

  | Text | When |
  |---|---|
  | `stop accepted` | EC2 took the stop request. It does not say that the host is stopped, since the command does not wait for that |
  | `stop not made reason=<why>` | A live lease, or a held `provision.lock`. `<why>` is the command's own line on stderr after `stopped nothing: `, without its final period |
  | `stop failed reason=<message>` | Every other end. `<message>` is the failure's message on one line, without its `agentspace: ` prefix, each control character written `?`, its final period kept |

- **From v1.20 `agentspace-operator provision` adds the same line, in the same three forms, once its run has ended** (D252
  A9, #0681; [operator.md, provision](operator.md#provision)), whether the run succeeded or failed: it makes the same stop,
  so that a host whose last lease was released during the run is not left running. For a host with no record it writes none.
- **From v1.26 a boot disk step can append** `<time> host=<host name> boot-disk <action> gib=<n>`
  with `saving`, `detached`, `away`, `back` or `cleaned`. The count is the provisioned GiB, even when
  [status](operator.md#a-boot-disk-that-is-away) shows fewer GiB in the snapshot. A disk already
  present produces no `back` line. A host's disk lines say nothing about a stop request.
- **From v1.20 a release that could not delete the lease's files adds a line that says why** (#0681), after its walks'
  line: `<time> lease=<id> release failed reason=<message>`, `<message>` being the failure's own with the alias written
  `<alias>`. A release that failed and left no file of the lease's to name, such as one refused
  for another lease's alias file, adds none.
- Plain `down`, `down -All` and a usage error of `-Unleased` write no line. **A run started with no
  `USERPROFILE` or no `SystemRoot` writes none either**: it fails before it knows its state folder.
  **A `stop asked` with no `host=` stop result for that host near it means the stop did not finish.** The
  `host=` line usually comes after `stop asked` and can come just before it; when, and the rest of how
  to read the two, is [driver.md's](driver.md#the-last-releases-stop).
- **Written by the EC2 driver's `release`, by `down -Unleased` and, from v1.20, by `provision`**, through one writer in the EC2
  driver's crate. **Read by people**; no program of agentspace reads it.
- **A log that cannot be written is ignored**: `release` goes on to step 4 and does not fail for
  it, and `down -Unleased` and `provision` end as they would have, with the same exit code and output, since the log
  reports on a command and the command MUST NOT depend on it. **They MUST NOT make a
  missing state folder for their line**, and where the folder is missing they write none.
- **It never holds the alias**, nor a key, a certificate, a whole command line or any
  other secret ([The lease folder](#the-lease-folder)): a release's lines name the lease by its ID
  alone, and the alias, which is the lease's address, stays out. **A `stop failed` line can hold a
  local path**, such as the lease state file's, which names the Windows user, **and the AWS CLI's own
  text of a refusal, with the IDs it names**, as the guard's log and `provision.log` can. So a copy of
  the log MUST be masked before it leaves the machine.
- **Never rotated or removed by agentspace.** A person MAY delete or move it between releases.
- **It is not under the lease state lock's protection as a file.** `release` writes it while it
  holds that lock, so two releases of one state folder never write it at once; `down -Unleased` and `provision`
  write it without that lock, so their lines can arrive at the same moment as a release's or another
  stop's. **Each line is one append write at the end of the file**, so two writers' lines are each
  whole, in the order they arrive. A person's tool that holds it open without sharing makes the write
  fail, which is ignored.

### Between the prototype and the rewrite

**Status (E0.06-T06-S01, 2026-11-20): the condition of this section has passed.** The prototype was
removed from the repository, and the cutover to the Rust programs (E0.06-T05-S01, [the run
record](runs/e0.06-t05-s01.md)) left one program for each role, so no two programs share a
home folder now. The checklist below is kept as the record of what #0054 required, and the last
paragraph's lock rule still binds every program that changes the lease state file.

**The two MUST be able to share one home folder and one state folder (#0054).** These are the
facts each relies on in the other's files; everything above is binding, and this is the
checklist.

**For the prototype to renew and release a lease the rewrite made:**
- **The record** is valid against the schema, with `driver` `ec2`, the lease's `project`, and the
  normalized `id`.
- **The lease folder** is `%USERPROFILE%\.agentspace\leases\<id>\`, and holds `id_ed25519` and
  `id_ed25519.pub`, the private key with no passphrase.
- **The alias file** is `<ssh folder>\agentspace.d\agentspace-<project>-<first 8 hex of id>`, and
  its first line starts `# agentspace lease <id>;`.
- **Both run with the same `USERPROFILE`, and with the same `AGENTSPACE_STATE_DIR` and
  `AGENTSPACE_SSH_DIR`, if either is set.**

**For the rewrite to renew and release a lease the prototype made**, the same holds the other way:
the prototype writes every record with `driver` `ec2`, and writes the files exactly as this section
describes.

**What differs between them, and is expected:**
- **A `released` record whose files remain is cleaned up only by the rewrite;** the prototype's
  `release` of a `released` record leaves them.
- **A stored `ready` record with no `driver`** is renewed and released by the rewrite, and fails
  with `internal` under the prototype.
- **A `renew-<hex>-previous-cert.pub` left by a killed rewrite `renew`** is removed by either
  one's `release`, with the folder.

**Both MUST take the same lock** ([The lease state lock](#the-lease-state-lock)), so that neither
changes the file under the other.

## A host's folder

**`%USERPROFILE%\.agentspace\hosts\<project>\` holds what the operator keeps for one host (D47,
D48, D50, D55)**, where `<project>` is the host's record's `project`. **From v0.12 it is
`hosts\<host name>\`** (D91; architect, 2026-11-26, for v0.12-T01, pin P12): `hosts\<project>\`
for a `linux/arm64` host, as before, and
`hosts\<project>.<os>-<arch>\` for a host of another platform, such as
`hosts\agentspace.linux-amd64\`, with the record's platform written as
[A host's platform and names](#a-hosts-platform-and-names) gives it. Each host of a project has its
own folder, and every rule of this section binds each. It holds:

| File | What it is | Section |
|---|---|---|
| `id_ed25519`, `id_ed25519.pub` | The operator's key for this host | [The operator's key and certificate](#the-operators-key-and-certificate) |
| `id_ed25519-cert.pub` | The operator's certificate, key ID `operator-<host name>`, valid one hour | The same |
| `provision.log` | The provisioning run's log, which the run opens for append as its first step, creating it if it is missing | [The provisioning run's log](#the-provisioning-runs-log) |
| `provision.lock` | The provisioning run's lock: held while a run is running, from v0.09 while a person's `deploy` of the host is (pin P34), and while a `disk` that changes one or, from v1.20, a `grow` is (D252 A8) | [The provisioning run's lock](#the-provisioning-runs-lock) |
| `boot-disk.json` | The first stopped observation and the last boot disk action (D268 J5) | [The boot disk observation](#the-boot-disk-observation) |
| `localswim-pushed.json` | The host's push stamp, for every host (D128) | [A host's push stamp](#a-hosts-push-stamp) |
| `install-warnings` | A copy of the host's install warnings that a build before v1.19 made, and that a killed run or a failed removal of its left (D138 S1). Nothing writes or reads one from v1.19 (#0652); `retire` removes it like the folder's other files | None |
| `desktop-<hex>.dcv` (from v1.15) | The connection file `agentspace-operator desktop` gives Amazon DCV's viewer: the address and port of the host's desktop, and no user or password. One for each running `desktop`, `<hex>` one or more hexadecimal digits, removed as the command ends. A command ended by Ctrl+C can leave one, and a later `desktop` for the host removes it once it is older than a day. It holds the host's address on Tailscale, so it MUST NOT be committed or printed. DCV's viewer has opened a host's desktop from a file of this form (2026-12-25), and not yet from one this command wrote | [operator.md, desktop](operator.md#desktop) |
| `run-refused` | The note a provisioning run leaves when it fails: from v1.13 when AWS refused a command that sets the host up (D195 R4), and from v1.14 for every cause (#0529, D197 W1) | [The provisioning run's refused note](#the-provisioning-runs-refused-note) |

- **The folder is created by the first writer of a file in it**, `%USERPROFILE%\.agentspace\hosts\`
  with it, as [The home folder](#the-home-folder) says. **The driver also creates the folder, if it
  is missing, before it starts a provisioning run** (architect, 2026-11-20, for v0.07-T01), and a
  failure to create it is a start that fails: no run is started, and the lease stays `pending`
  ([The provisioning run's start](#the-provisioning-runs-start)). **The driver never creates or
  opens `provision.log`**: the run does, as its first step
  ([The provisioning run's log](#the-provisioning-runs-log)). A missing folder means its files do not
  exist. **The folder is never removed by agentspace**, nor is any file in it but the temporary
  files their sections name, the `run-refused` note
  (D195 R4) and `desktop`'s connection files, **but by
  `agentspace-operator retire`** (D104). A provisioning run is
  started with no files of its own
  ([The provisioning run's start](#the-provisioning-runs-start)). **A record need not have a
  folder**: a record whose first run failed to start, or whose folder a person removed, has none
  (architect, 2026-11-28, for v0.12-T06, pin P14).
- **From v0.12-T06, `retire` removes a retired host's folder** ([operator.md,
  retire](operator.md#retire), steps 9 and 11): holding the host's `provision.lock`, it removes
  every file the table above names and every temporary file their sections name (`sign-<hex>.pub`,
  `sign-<hex>-cert.pub`, `localswim-pushed.json.<hex>.tmp`, and from v1.15 `desktop-<hex>.dcv`), but
  the lock; then it releases the
  lock, removes the lock file, and then removes the folder, **only when it is empty** (architect,
  2026-11-28, for v0.12-T06, pin P17). **Any other file is a person's, and `retire` leaves it**,
  and the folder with it, with a `Left` line, not a failure (pin P20).
  `hosts\` itself is never removed. From v1.0-T04 `retire` refuses no host by its name (D128).
- **`AGENTSPACE_STATE_DIR` does not move it**, nor any file in it ([What moves which
  files](#what-moves-which-files)): a provisioning run started from one state folder and a command
  run from another share the host's lock and log.
- **Access rules:** the folder's are inherited from `%USERPROFILE%\.agentspace`, and so are its
  files', but for the private key's ([The operator's key and certificate](#the-operators-key-and-certificate)).
- **The writer MUST NOT put any other file in it.** A person's file there is left alone.
- **Something at `hosts\` or `hosts\<host name>\` that is not a folder** fails every command that
  needs a file in it, writing nothing there, as [The home folder](#the-home-folder) says of any
  folder.
- **A file in a host's folder needs no platform member**, since the folder's name carries the
  platform (D91; architect, 2026-11-26, for v0.12-T01, pins P5 and P14): the push stamp, the key,
  the certificate, the log and the lock keep their v0.11 forms on every platform.

### The boot disk observation

From v1.26, `boot-disk.json` is one UTF-8 JSON object in the host's folder.
The operator writes it under `provision.lock` by [atomic replacement](#replacing-a-file).
A dry run and a status read MUST NOT write it. The guard and the manual command
use the same record. A retire removes it with the host's other files.

| Member | Meaning |
|---|---|
| `machine` | The instance ID, private to the laptop |
| `launch` | The exact EC2 `LaunchTime` string from the stopped observation, or null |
| `stopped` | The first observation of this machine stopped with that launch, or null |
| `at` | The time of this pass |
| `state` | One of `observed`, `saving`, `detached`, `away`, `waiting`, `held`, `active`, `returning` and `back` |

Both `stopped` and `at` are UTC strings in `YYYY-MM-DDTHH:MM:SSZ` form when present.
The last three states have null `launch` and `stopped`. A return clears the observation
before its first AWS call, even if the attempt fails. A missing or unreadable record,
a changed machine or launch, or a clock that went backwards starts a new day at
the next stopped observation. A manual put-away MAY skip the day alone.

A stopped machine can have a `ready` record and no attached boot volume. Only
[the matching snapshot](operator.md#a-boot-disk-that-is-away) accounts for that absence.
The file MUST NOT identify a volume to attach or delete. Each pass reads the root
mapping, the volumes and the host's own snapshots from AWS as needed. A cut can
leave the recorded action behind the actual one. The next pass uses AWS's answer
even then (D268 J7 to J10).

The guard tracks [boot disk notices](keeper.md#the-attention-log) separately in
`boot-attention.json` in the lease state folder. Under `guard.lock` it maps each full
host name to the UTC time when a step first waited or was held. It clears the entry
when that condition ends. A change of reason alone leaves the timer running.
A missing file or malformed JSON starts the timers anew. A read error other than a missing file fails the pass.
The guard also writes `boot-cursor` in the same folder if it reaches the 180-second
limit for starting another step. This decimal registry index tells the next pass where
to resume before wrapping around. A missing or unreadable index means zero.
The guard replaces both files atomically. Neither authorizes a disk change.

### The operator's key and certificate

**The operator reaches a host as `ubuntu` with a key of its own and a certificate it signs for
itself with the CA, never with the user's own key** (D47, D55). **From v0.12 it reaches a
`windows/amd64` host as `agent`**, the host's one local user, which a lease logs in as too, and a
host of either Linux platform as `ubuntu` (D95). **The user, and so the certificate's principal,
comes from the host's platform, and is stored in no file** (architect, 2026-11-26, for v0.12-T01,
pin P17): not in the host registry, and not as a value of its own beside the operator alias.

- **The key is an ed25519 key pair in OpenSSH's formats, without a passphrase**, exactly as a
  lease's key is ([The key](#the-key)), with the same line-ending tolerance for a reader. **Its
  comment SHOULD be `agentspace host <project>`**, from v0.12 `agentspace host <host name>`, and MUST
  hold no line break. Nothing reads it. Each host has its own key, in its own folder.
- **It is made once, by the first operator command that signs a certificate for the host and finds
  `id_ed25519` missing, and kept** (architect, 2026-11-20, for v0.07-T01). The command makes it
  while it holds [the host registry lock](#the-host-registry-lock), after looking again for
  `id_ed25519` once it holds the lock, so two commands never make two keys; a leftover
  `id_ed25519.pub` or `id_ed25519-cert.pub` without `id_ed25519` is replaced. **An existing key is
  never replaced**: an `id_ed25519` that does not load with an empty passphrase, or is not ed25519,
  fails the command with a message that names the file, and a person removes it
  ([operator.md](operator.md)). The writer MUST check that a new key loads with an empty passphrase
  before it signs.
- **The private key's access rules are a lease private key's** (architect, 2026-11-20, for
  v0.07-T01, the dev lead's pin P11): OpenSSH-safe, readable by no principal but the user,
  `SYSTEM` and `Administrators`, and, when the writer sets them itself, exactly the three entries of
  [The lease folder](#the-lease-folder). The public key and the certificate are not secret.
- **The certificate is an OpenSSH user certificate for that key, signed by [the CA](#the-ca)**, in
  the format and with the content of a lease's [certificate](#the-certificate), but for these
  fields:

  | Field | Value |
  |---|---|
  | Key ID | `operator-<host name>` (D47, D55), so `operator-<project>` for a `linux/arm64` host, byte for byte as before, and `operator-<project>.<os>-<arch>` for a host of another platform (architect, 2026-11-26, for v0.12-T01, pin P12) |
  | Valid principals | Exactly one: `ubuntu`, and from v0.12 `agent` for a `windows/amd64` host, from the host's platform (D95; pin P17) |
  | Valid before | The issue time plus one hour, 3600 seconds, exactly |
  | Valid after | MUST NOT be later than the issue time, and SHOULD be 5 minutes before it, as a lease's |
  | Extensions | A lease certificate's two, `permit-port-forwarding` and `permit-pty` (architect, 2026-11-20, for v0.07-T01) |

  **Its comment** is any text with no line break, and SHOULD be the public key's comment.
- **The certificate is renewed by every operator command that names a host**
  (`-Host <project>`, and from v0.12 `-Host <project> -Platform <os/arch>` for a host of another
  platform), but `retire`, `status -Host` included, whether or not it connects (architect, 2026-11-20,
  for v0.07-T01), **and by every operator command that connects through the host's operator alias**, such
  as `sync -All` (architect, 2026-11-20, for v0.07-T01). Each
  signs a fresh one-hour certificate first, after checking the CA by [Its checks](#its-checks), and
  fails, connecting to nothing, if the CA is not usable. A command that runs longer than an hour
  signs again before it connects again; a connection already open stays open, since the
  certificate is checked only when a connection is made.
- **A person signing in over `ssh agentspace-host.<project>`** (D52), from v0.12
  `ssh agentspace-host.<host name>`, first runs an operator command
  for that host, and runs one again once an hour has passed: operator.md and D52's procedure in the
  README say which, `agentspace-operator status -Host <project>` (architect, 2026-11-20, for
  v0.07-T01), with `-Platform <os/arch>` for a host of another platform. **That command, as every
  operator command that names a host,
  writes the host's operator alias and signs a fresh certificate** (architect, 2026-11-20, for
  v0.07-T01), so it
  always leaves a working `ssh agentspace-host.<host name>`. The person's ssh then uses the
  operator's key and certificate through the operator alias
  ([A host's operator alias](#a-hosts-operator-alias)).
- **A new certificate replaces the old one in one rename** (architect, 2026-11-20, for v0.07-T01): the command
  copies `id_ed25519.pub` to `sign-<hex>.pub` in the host's folder, signs the copy, which gives
  `sign-<hex>-cert.pub` beside it, moves that over `id_ed25519-cert.pub`, and deletes every
  `sign-<hex>` file whether or not anything failed. So ssh reads the old certificate or the new
  one, never part of either, and two commands for one host at once each leave a whole certificate.
  A command killed between the steps leaves its `sign-<hex>` files, which nothing reads
  ([Q4](#open-questions)).
- **Neither the key nor the certificate is ever a lease's**, and no lease command reads, writes or
  removes them.
- **Both are removed by `agentspace-operator retire`**, with the host's folder, and never by any
  other program (D104; [operator.md, retire](operator.md#retire), step 9). `retire` signs no
  certificate and makes no key, though it names a host.

### A host's operator alias

**`<ssh folder>\agentspace.d\agentspace-host.<project>` is the operator's way to reach a host**
(D47, D55), and from v0.12 `agentspace-host.<host name>`: `agentspace-host.<project>` for a
`linux/arm64` host, as before, and `agentspace-host.<project>.<os>-<arch>` for a host of another
platform (D91; architect, 2026-11-26, for v0.12-T01, pin P12;
[A host's platform and names](#a-hosts-platform-and-names)). It is one file per
host, written with the same rules as a lease's alias file, but for what
this section says (architect, 2026-11-20, for v0.07-T01, the dev lead's pin P11). **It is written
by every operator command that names a host, but `retire`, `status -Host`
included, whether or not it connects** (architect, 2026-11-20, for v0.07-T01), **and by every operator command that connects to a
host through it**. A person's own `ssh agentspace-host.<host name>` uses it too, as D52's sign-ins
do, and is let in only while the certificate the last operator command signed is valid, an hour at
most; a person gets a fresh one by running `agentspace-operator status -Host <project>` first, with
`-Platform <os/arch>` for a host of another platform, as
[The operator's key and certificate](#the-operators-key-and-certificate) says.

**Its bytes, exactly:** UTF-8 without a byte order mark, each line ending in one LF, the last
included, and every line after the second indented by two spaces. For a `linux/arm64` host,
`<host name>` is `<project>` and `<user>` is `ubuntu`, so its bytes are v0.11's:

```
# agentspace host <host name>; <comment>
Host agentspace-host.<host name>
  User <user>
  IdentityFile "<key path>"
  CertificateFile "<certificate path>"
  IdentitiesOnly yes
  HostKeyAlias agentspace-host.<host name>
  UserKnownHostsFile "<known_hosts path>"
  StrictHostKeyChecking accept-new
  ProxyCommand <proxy command>
  ServerAliveInterval 30
  ServerAliveCountMax 4
```

| Placeholder | Value |
|---|---|
| `<host name>` | The host's name ([A host's platform and names](#a-hosts-platform-and-names); pin P12): the host's record's `project`, and from v0.12, for a record of a platform other than `linux/arm64`, that project, `.` and the record's platform written `<os>-<arch>` (D91) |
| `<user>` | `ubuntu` for a host of either Linux platform, and from v0.12 `agent` for a `windows/amd64` host, from the host's platform and never stored (D95; pin P17) |
| `<comment>` | Any text without a line break. It SHOULD say that agentspace wrote the file and that it MUST NOT be edited |
| `<key path>` | The full path of the host's `id_ed25519`, the home folder joined as text with `.agentspace\hosts\<host name>\id_ed25519`, written as a lease alias's `<key path>` is ([The alias file](#the-alias-file)) |
| `<certificate path>` | The full path of the host's `id_ed25519-cert.pub`, written the same way |
| `<known_hosts path>` | The full path of [agentspace's `known_hosts`](#agentspaces-host-keys), written the same way |
| `<proxy command>` | The default ProxyCommand line of [The alias file](#the-alias-file), `"<program>" agentspace-host.<host name>`, with `%` written as `%%`. `<program>` is the full path of `agentspace-ssh-proxy.exe` as the operator finds it as [operator.md, How each program finds the others](operator.md#how-each-program-finds-the-others) says. `AGENTSPACE_PROXY_COMMAND`, the lease CLI's variable, does not change it (architect, 2026-11-20, for v0.07-T01) |

- **It differs from a lease alias only in these:** the owner mark; the `Host` name; `User ubuntu`,
  which from v0.12 is the host's user, as a lease alias's `User` is;
  the operator's key and certificate; `StrictHostKeyChecking accept-new`, so the first connection
  adds the host's key ([Agentspace's host keys](#agentspaces-host-keys)); and no `RemoteForward`
  line, since the operator holds no board (D47).
- **The owner mark is the first line, `# agentspace host `, the project, `;`, one space, then the
  comment**, written exactly so, and from v0.12 `<host name>` in place of the project. A reader
  recognizes an operator alias by a first line, up to the
  first LF, that starts with `# agentspace host `, followed by a project and a `;`, and from v0.12
  by a `<host name>` and a `;`. **It names this host when that `<host name>` is this host's, exactly**, so
  `# agentspace host agentspace;` names agentspace's `linux/arm64` host alone, and no other
  platform's. Neither mark
  ever matches the other ([The alias file](#the-alias-file)), so no lease's `create`, overwrite or
  `release` ever changes or removes an operator alias, and the operator never changes or removes a
  lease's alias. **Nor does either match a stable alias's mark**, from v1.0-T00, so the operator
  never changes or removes a stable alias, and no writer of a stable alias changes or removes an
  operator alias ([A project's stable alias](#a-projects-stable-alias)).
- **A value that holds a CR or LF MUST be refused, writing nothing**, as for a lease alias.
- **Written by a command that names the host whether or not it connects, and always before the
  command's first connection to the host, through a temporary file,
  `<ssh folder>\agentspace-host.<host name>.agentspace-tmp-<hex>`, moved into `agentspace.d`** once
  no program has the old file open ([Replacing a file](#replacing-a-file)), after the command has made sure of
  [the `Include` line](#the-include-line). Access rules: inherited from `<ssh folder>`, and MUST be
  OpenSSH-safe.
- **When the file already exists**, the operator reads its first line:
  - **It names this host, and its bytes equal the new ones:** nothing is written.
  - **It names this host, with other bytes:** it is replaced.
  - **It names another host, carries a lease's owner mark or, from v1.0-T00, a stable alias's,
    or has no owner mark:** the command MUST fail and change nothing; the file may be a person's.
  - **Something at that path that is not a file**, or a symbolic link or other reparse point,
    fails the command, and is never followed, replaced or removed.
- **`AGENTSPACE_SSH_DIR` moves it**, as it moves lease aliases; how the operator points its own ssh
  at it then is operator.md's.
- **Never removed by agentspace**: a host is kept (D25), **but by `agentspace-operator retire`**,
  which removes the alias of the host it retires, and every temporary file of it a killed write
  left, **only when its first line is that host's owner mark** (D104; [operator.md,
  retire](operator.md#retire), step 9). A file there with another first line, and anything there
  that is not a file, a link included, is never followed or removed, as for a write. `retire`
  never writes the alias, and never touches the `Include` line.
- **`retire` never writes or removes a project's stable alias**, nor its temporary file
  ([A project's stable alias](#a-projects-stable-alias); architect, 2026-11-29, for v1.0-T00b,
  pin S-RETIRE (P11)): the temporary files it removes are `agentspace-host.<host name>.agentspace-tmp-<hex>`
  alone, and a stable alias's starts `agentspace-project.`.

### A project's stable alias

**From v1.23 the choice, write and removal are per host** (D259 H5 to H7). For a host other
than the original on its platform, the file and its owner mark MUST use the full
[host name](#a-hosts-platform-and-names) in place of the project, without a further platform
suffix on the file. The mark keeps its separate platform field. Such a host MUST NOT take a
number. The original hosts keep the file names, marks and numbers below.

**A session SHOULD connect to `<project>-<hostname>.<project>.project.agentspace`**
(D259 H4). A connection uses the chosen lease's key, certificate, user, host key, forwards and
ProxyCommand. It needs no separate credential, lease record or holder record. The ProxyCommand
still names that lease's own alias (D118, #0281, P1 to P4).

**Its names.** The writer MUST put all names on one `Host` line in this order (D259 H6).
1. **The connection name**, for example `swimcoach-architect.swimcoach.project.agentspace`.
2. **The numbered name `host-<nnn>.<project>.project.agentspace`** for the original host
   when its number is known (D194, #0519). The writer MUST omit it in every other case.
3. **The file name `agentspace-project.<host name>`**, called `<stable name>` below.
   The original `linux/arm64` host keeps `agentspace-project.<project>`. Other original hosts
   keep `agentspace-project.<project>.<os>-<arch>`. A host called `build` on `linux/arm64`
   has `agentspace-project.<project>.linux-arm64.build`.

One replacement changes every name together, without a gap (D194 N3). It leaves open
sessions and every other host's files alone. A lease alias has no dot and an operator alias
starts with `agentspace-host.`, so neither can take the stable file's name (D118).

**Its number, `<nnn>`** (D194 N1): **the platform's place, from 1, in the project's entry of
[the project list](#the-project-list)**, written in decimal with at least three digits, padded with
zeros, so 1 is `001`, 12 is `012` and 1000 is `1000`.
- **It is the platform's place in the entry's `platforms`, in their stored order.** An entry without
  `platforms` is `linux/arm64` alone, at 001. An entry that leaves out `linux/arm64` gives 001 to its
  first platform. Every listed platform counts, one agentspace does not support included.
- **So a second platform gets 002**, whichever it is, and a host retired and made again keeps its
  number.
- **An original host has no number if the list, project entry or platform is missing** (D194 Y2).
  A writer MUST NOT invent a number. The EC2 console name no longer depends on the list
  ([operator.md, The host's name in the EC2 console](operator.md#the-hosts-name-in-the-ec2-console)).
- **With an unreadable or invalid list, the writer MUST keep the number from its own file**
  (D194 Y3, D259 H6). An unusable home folder counts as unreadable. The owner mark MUST match.
  The `Host` line MUST match the exact numbered form below, either with the connection name
  or without it as written from v1.13, including padding, spaces and LF. Otherwise the writer
  MUST omit the numbered name. An unreadable list alone causes no warning or command failure.
- **An original host's writer reads the list once for each write it tries, and MUST NOT take
  [the host registry lock](#the-host-registry-lock) for it** (D194 Y3). It already holds the lease state
  lock.
- **A change to the list reaches the `Host` line at the original host's next `create`, `renew` or `release`**, or the next lease a provisioning run places there, not before.

**The lease it points at** (D118; P4):
- **Of the records of the writer's lease state file whose project, platform and hostname are the
  stable alias's, compared exactly as the normalized strings they are stored as, and whose state at the
  writer's reading's time is `ready`**, it is the one with the latest `expires_at`; of those with
  the same `expires_at`, the one with the newest `created_at`; and of those with the same
  `created_at` too, the one whose lease ID is the greatest, its normalized form compared byte by
  byte (architect, 2026-11-29, for v1.0-T00b, pin S-TIE (P11)). Times are compared as instants, from the
  strings the file stores ([The lease state file](#the-lease-state-file)).
- **A record's state at the reading's time is decided as
  [lease-api.md, States](lease-api.md#states) decides it**: a record stored `ready` whose
  `expires_at` is at or before the reading's time is `expired`, and is not chosen (architect,
  2026-11-29, for v1.0-T00b, pin S-EXPIRED (P11)). The reading's time is the writer's own clock, read once for
  the write while it holds the lease state lock, as [Live leases and the lease
  horizon](#live-leases-and-the-lease-horizon) defines a reading's time.
- **Only a lease of the EC2 driver is chosen**: a record whose `driver` is `ec2`, or a stored
  `ready` record with no `driver`, which the v0 default driver renews and releases
  ([The lease state file](#the-lease-state-file)). The alias files this page defines are that
  driver's (architect, 2026-11-29, for v1.0-T00b, pin S-DRIVER (P11)).
- **The choice is made from the lease state file as the writer has just written it**, under the
  lock it holds, so the stable alias names a lease that was `ready` when it was written (P4).
- **With no such lease, the stable alias is removed** (D118), so ssh says the host is unknown
  rather than reaching a stopped host.

**Its bytes, exactly:** the bytes of the chosen lease's alias file,
`<ssh folder>\agentspace.d\<alias>`, where `<alias>` is that record's `ssh.host_alias`, as the file
holds them when the writer reads it, with its first two lines replaced and every other byte kept.
For a lease on any host ([A lease alias for a host](#a-lease-alias-for-a-host)) that gives:

```
# agentspace project alias <owner> <platform>; <comment>
Host <project>-<hostname>.<project>.project.agentspace host-<nnn>.<project>.project.agentspace <stable name>
  User <user>
  IdentityFile "<key path>"
  CertificateFile "<certificate path>"
  IdentitiesOnly yes
  HostKeyAlias agentspace-host.<host name>
  UserKnownHostsFile "<known_hosts path>"
  StrictHostKeyChecking yes
  ProxyCommand <proxy command>
  ServerAliveInterval 30
  ServerAliveCountMax 4
  RemoteForward 127.0.0.1:8811 127.0.0.1:8811
  RemoteForward 127.0.0.1:53147 127.0.0.1:53147
```

| Placeholder | Value |
|---|---|
| `<owner>` | The project for an original host, the full host name for any other host |
| `<project>` | The project, normalized, as the chosen lease's record stores it |
| `<hostname>` | The hostname of that lease, including the default for a record that omits it |
| `<platform>` | The platform as the record stores it, `<os>/<arch>`, with its `/`, as in `linux/arm64`; written for every platform, `linux/arm64` included (architect, 2026-11-29, for v1.0-T00b, pin S-MARK (P11)) |
| `<comment>` | Exactly `written by agentspace; it follows the project's ready lease that expires last, and MUST NOT be edited` (architect, 2026-11-29, for v1.0-T00b, pin S-MARK (P11)) |
| `<nnn>` | The platform's number, above. With none, the writer MUST omit the numbered name and its following space |
| `<stable name>` | The stable alias's file's name, above, which is its old name |
| Every other | The chosen lease's alias file's own bytes, unchanged: its `User`, both paths, its `HostKeyAlias`, its `UserKnownHostsFile` where it has one, and its ProxyCommand line, which names the lease's alias |

- **The first line is replaced by the owner mark, and the second, which MUST be exactly `Host `,
  the lease's alias and one LF, by the stable alias's `Host` line** (D259 H6).
  The writer MUST use one space between words and one LF at the end. Nothing else is changed: every other line, its line
  endings and its indentation stay byte for byte as the lease's alias file has them.
- **The copy is refused, and the write fails, when the lease's alias file is missing, is not a
  file (a folder, or a symbolic link or other reparse point, which is never followed), cannot be
  read, has a first line that is not that lease's owner mark by
  [The alias file](#the-alias-file)'s reader, or has a second line that is not `Host <alias>` and
  one LF.** The stable alias is then left as it was. A lease alias written into another
  `<ssh folder>` than the writer's is missing from the writer's, and is this case.
- **A value that holds a CR or LF cannot arise**: the project and the platform match their
  patterns, the comment is fixed, and every other byte is the lease's alias file's, which its
  writer checked ([The alias file](#the-alias-file)).

**The owner mark** (P1): **the first line, `# agentspace project alias `, the owner, one space,
the platform, `;`, one space, then the comment**, written exactly so.
- **A reader recognizes a stable alias by a first line, up to the first LF, that starts with
  `# agentspace project alias `, followed by the owner, one space, a platform and a `;`.** It names
  this stable alias when that owner and that platform are this one's, exactly. agentspace's
  readers compare the prefix without regard to ASCII case, as they compare a lease's and a host's
  ([The alias file](#the-alias-file)), and MUST accept at least the exact form.
- **An original host keeps its owner mark through the upgrade.** The next successful write
  adds the connection name to the same file, preserving the saved names (D259 H6).
- **It is neither a lease's owner mark nor a host's, and neither of those is it** (P1, P2):
  `# agentspace project alias ` starts with neither `# agentspace lease ` nor
  `# agentspace host `, and neither of those starts with it, whatever case rule a reader uses. So
  a lease's `create`, overwrite and `release`, and every operator command, treat a stable alias as
  a file with no owner mark of theirs, and the stable alias's writer treats theirs as a file with
  none of its own.

**Its writers** (D118): **the lease CLI's `create`, `renew` and `release`, and a provisioning run's
`place_pending`, each for the host of the lease it changed, and only for a lease of
the EC2 driver**, as above. The write is agentspace's own, not a driver operation: no driver is
asked, and [driver.md](driver.md)'s boundary does not change (architect, 2026-11-29, for
v1.0-T00b, pin S-WHO (P11)). Each writes at this point, under [the lease state lock](#the-lease-state-lock) it already
holds:
1. **`create`, once it has written the record of a lease it placed `ready`**, and before it
   releases the lock ([Creation, in order](#creation-in-order)). A `create` that answers `pending`
   or `unsatisfiable`, or that fails, writes nothing.
2. **A provisioning run's `place_pending`, once it has written a lease's record `ready`**, in the
   same hold of the lock ([driver.md, place_pending](driver.md#place_pending), step 2.6). A lease
   it fails to place, or answers `unsatisfiable`, makes no write.
3. **`renew`, once it has written the renewed record**, and before it releases the lock
   ([Renewal](#renewal)). A `renew` that fails writes nothing.
4. **`release`, of a lease stored `ready` or `released` before it, once the record is `released`
   and before the driver ends the lease's connections and deletes its alias file**
   ([Release, and what it leaves](#release-and-what-it-leaves), step 2): after its write of the
   record, or, for a record already `released`, after the owner check of step 1 (architect,
   2026-11-29, for v1.0-T00b, pin S-RELEASE (P11)). So the stable alias never names a lease whose alias file is
   gone, as a lease's own alias never names a key that is gone, and a session that release's walks
   end reconnects to the lease the stable alias names next. A release of a `pending` or
   `unsatisfiable` lease, which was not `ready`, writes nothing, and so does a release that fails
   before that point.

**No other program writes or removes it**: not `get` or `list`, not the keeper, the guard or the
ProxyCommand, and no operator command, `retire` included (architect, 2026-11-29, for v1.0-T00b,
pin S-RETIRE (P11)). A provisioning run that `get` starts writes it through `place_pending` alone.

**A write, for one host, in order:**
1. **Choose the lease**, as above.
2. **Check the two folders first, then look at the stable alias's path, without following a
   link** (the architect's ruling P12 for v1.0-T00b):
   - **A file where `<ssh folder>` has to be, or where `agentspace.d` has to be, fails the write
     first**, before any choice is acted on, before the stable alias's path is looked at and before
     any copy is made, whether or not a lease was chosen, as it fails a lease alias's
     ([Release, and what it leaves](#release-and-what-it-leaves), step 1). Each MUST be reported
     with its own `<why>`: `the OpenSSH client folder is a file, not a folder` for `<ssh folder>`,
     checked before `agentspace.d`, and `the folder for host aliases is a file, not a folder` for
     `agentspace.d`. Nothing is changed.
   - **Nothing there, or a path under a folder that is missing**, is nothing there.
   - **Something that is not a file**, such as a folder, **or a symbolic link or other reparse
     point**, fails the write: it is never followed, replaced or removed.
   - **A file whose first line is not this stable alias's owner mark**, whether it names another
     project or platform, carries a lease's or a host's owner mark, or has no owner mark, fails the
     write, and nothing is changed: the file may be a person's.
   - **A file whose first line is this stable alias's owner mark** is this stable alias.
3. **With no lease chosen**, a stable alias that is there is removed, waiting for it while it is open ([Replacing a
   file](#replacing-a-file)), and with
   nothing there nothing is done and nothing is reported.
4. **With a lease chosen, the new bytes are made from its alias file and the platform's number**, as
   above. When the stable
   alias holds those bytes already, nothing is written. Otherwise it is written through a temporary
   file, `<ssh folder>\<stable name>.agentspace-tmp-<hex>`, moved into `agentspace.d` once
   no program has the old file open ([Replacing a file](#replacing-a-file)). The temporary file MUST NOT be put in
   `agentspace.d`, because the `Include` glob reads every file there.
- **The write never reads or changes `<ssh folder>\config`**, and never makes the `Include` line:
  a `ready` lease's own alias file, which it copies, was written after that line was made sure of.
- **Access rules:** inherited from `<ssh folder>`, and MUST be OpenSSH-safe, as an alias file's.

**A failed write fails no lease command** (D118): the command's record, its document, its exit
code and every other file it changes are as they would be without it, and a failed write changes
nothing of the stable alias, which stays as it was. **It is reported, and the next write repairs
it**, whichever of the four writes for this host.
- **The lease CLI reports it on stderr as one line**, one of the two warnings a command that
  succeeds MAY write there (the other, from v1.08, is a `touch`'s or a `renew`'s that could not
  reach the host; [lease-api.md, Output](lease-api.md#output)), exactly (architect, 2026-11-29, for
  v1.0-T00b, pin S-WARN (P11), updated for D259 H6):

  ```
  agentspace lease <sub>: warning: The stable host alias <stable name> could not be updated: <why>. The next create, renew or release of this host's leases updates it.
  ```

  Where `<sub>` is `create`, `renew` or `release` and
  `<why>` is one of these, in agentspace's own words:

  | When | `<why>` |
  |---|---|
  | The chosen lease's alias file is missing, is not a file, cannot be read, or does not have the two lines the copy needs | `the host alias file of the lease it would point at could not be copied` |
  | A file at its place whose first line is not its owner mark | `a file at its place is not agentspace's, so a person has to move it` |
  | Something at its place that is not a file, a link included | `something at its place is not a file, so a person has to move it` |
  | A file where `<ssh folder>` has to be | `the OpenSSH client folder is a file, not a folder` |
  | A file where `agentspace.d` has to be | `the folder for host aliases is a file, not a folder` |
  | Its temporary file or its move failed | `it could not be written` |
  | Its removal failed | `it could not be removed` |

  The warning gives the file name even when the host has a numbered name, since that is the
  file a person has to move (D194 Y4, D259 H6). The line MUST NOT name a lease's alias or ID, a path, the user's name or another program's output, by the rules for an
  `internal` message ([lease-api.md, Exit codes and errors](lease-api.md#exit-codes-and-errors)).
- **A provisioning run's `place_pending` names a failed write in its result**, beside the lease it
  placed, which stays placed, and the run logs it; a run started detached has no stderr anyone
  reads. The log line is [operator.md, provision](operator.md#provision)'s to give (architect,
  2026-11-29, for v1.0-T00b, pin S-RUNLOG (P11)).
- **A process killed between the temporary file and the move leaves the temporary file behind**,
  as for any alias file ([Q4](#open-questions)).

**What it means for a person's connection:**
- **A session through the stable alias is one of its lease's connections**: its ProxyCommand,
  `agentspace-ssh-proxy.exe <alias>`, is a client of the lease's alias, so a `release` of that
  lease ends the session with the rest ([driver.md, Which processes are the alias's
  clients](driver.md#which-processes-are-the-aliass-clients)). The `ssh.exe` whose destination is
  any name of the stable alias is not a client by its destination, and ends when its ProxyCommand does.
- **Nothing writes it when a lease expires.** Until the next write, a stable alias whose lease
  has expired still names it, and the ProxyCommand refuses that lease, as it refuses every lease
  that is not `ready` ([operator.md, A lease that is not ready
  (#0229)](operator.md#a-lease-that-is-not-ready-0229)). The lease it points at expires last of
  its host's ready leases at the time of the write. A sibling's leases expire independently.
- **Commands with different `AGENTSPACE_STATE_DIR` values and one `<ssh folder>`** each choose from
  their own lease state file and are not locked against each other, so the last write wins
  ([What two commands at once can see](#what-two-commands-at-once-can-see)).
- **`AGENTSPACE_SSH_DIR` moves it**, as it moves the lease aliases it copies, for every one of its
  writers, `renew` included ([What moves which files](#what-moves-which-files)). `renew` reads the
  variable for the stable alias alone, and still gives its driver neither it nor
  `AGENTSPACE_PROXY_COMMAND` ([lease-api.md, Environment](lease-api.md#environment); architect,
  2026-11-29, for v1.0-T00b, pin S-RENEW-SSH (P11)).

### The provisioning run's log

**`%USERPROFILE%\.agentspace\hosts\<project>\provision.log`, from v0.12 `hosts\<host name>\provision.log`,
is the log of every provisioning run for that host** (D48, as D55 moves it; architect, 2026-11-20,
for v0.07-T01, the dev lead's pin P4; D91).
D48's `<state folder>\hosts\<project>.log` is not used.
- **Appended to and never rewritten in place**, one line per step, each a UTC time in the form
  `YYYY-MM-DDTHH:MM:SSZ` as keeper.md's log lines carry it ([keeper.md](keeper.md#log-lines)),
  then the step's text. The run writes its own lines as UTF-8 without a byte order mark, each
  ending in one LF. What each line says is [operator.md](operator.md#provision)'s. **From v1.20 a `deploy` step can have lines
  while AWS works**: `deploy continue`, `deploy continued`, `deploy stuck` and `deploy unended`, of a stack whose rollback had failed, and `deploy
  start-again`, `deploy start-refused`, `deploy start-failed` and `deploy not-started`, of a machine that AWS could not start (D252 A6, A7).
- **The run opens `provision.log` for append itself, as its first step, creating it if it is
  missing, and writes every line there** (architect, 2026-11-20, for v0.07-T01). **A run that
  cannot open its log exits 1 and writes nothing else**, but, from v1.14, for its [`run-refused`
  note](#the-provisioning-runs-refused-note) (#0529, D197 W1). The driver never opens the log or passes
  the run a handle to it: a process created through WMI's `Win32_Process.Create` cannot be handed
  one, and the starting program gives the run no stdout and no stderr
  ([The provisioning run's start](#the-provisioning-runs-start)). **The log holds the run's own
  lines alone**, a failed step's line carrying the failure message in full, the program's own
  error text included; the programs' other output goes to the run's own streams, not the log
  (architect, 2026-11-21, for v0.07-T03, replacing the T01 ruling that copied it;
  [operator.md, provision](operator.md#provision)).
- **Opened for append, sharing read, write and delete**, as a holder's log is
  ([The keeper's logs](#the-keepers-logs)), so a reader, a second writer or a run by hand never
  blocks a run. A reader SHOULD share the same.
- **Written by `provision` alone**, whether the driver started it or a person ran it; **never by
  the driver**, which neither creates nor opens it
  (architect, 2026-11-20, for v0.07-T01). **Read by people.**
  No program of agentspace reads it, and a person's process tool under `scripts/` MAY. **Never rotated or removed** by agentspace, **but removed by
  `agentspace-operator retire`** with the host's folder, while it holds the host's lock (D104).
- **It MUST NOT hold a secret**, nor the CA's comment, nor a whole `aws` or `ssh` command line
  ([The CA](#its-files); operator.md, Secrecy).

### The provisioning run's refused note

**`%USERPROFILE%\.agentspace\hosts\<host name>\run-refused` says why the host's last failed provisioning
run failed, from v1.14 for every cause** (#0529, D197 W1, W2), so that a lease command can tell its caller why
the lease stays `pending` ([driver.md, check_setup](driver.md#check_setup)). From v1.13 until then it was left
only when AWS refused a command that sets the host up (#0509, D195 R4), and it keeps the name it had.
- **It is one line and one LF, `<time> <sentence>`**, `<time>` the UTC time it was written,
  `YYYY-MM-DDTHH:MM:SSZ`. **The sentence MUST be `AWS refused a command that sets this host up.` for the cause
  `refused`, and `This host's setup failed: <word>.` for every other**, `<word>` one of the fixed words below,
  but for `no-network`, `start-failed`, `disk-full`, `disks` and `no-capacity`, whose sentences say more. `no-capacity`'s (from v1.15; #0558, D206 W7) is
  `This host's setup failed: no-capacity <type>[ <zone>[,<zone>]...].`, the type AWS had no host free of and the
  zones it had none in, in the order they were tried, with none when none is known. **The type MUST be lowercase letters, digits
  and `-` about one `.`, and a zone lowercase letters, digits and `-`**; any other text makes the note one
  that cannot be read. **A program from before v1.15 takes this note as one it cannot read**, and says nothing of it.
  **One from before v1.16 takes a `stack-refused` note so**, too, and a `disks` one, and **one from before v1.20 a
  `stack-stuck`, a `no-network` and a `start-failed` one.**
  **From v1.25 the sentence for `disk-full` is `This host's setup failed: disk-full <free>.`** (D265 H24).
  The free MiB for the login user MUST be an unsigned 64-bit integer in decimal without leading zeros
  except for `0` itself. Earlier builds cannot read this note.
  **`no-network`, from v1.20 (#0679, D252 A4), names the region**: `This host's setup failed: no-network <region>.`, the
  region in lowercase letters, digits and `-`. **`start-failed`, from v1.20 too (D252 A6), holds AWS's code**:
  `This host's setup failed: start-failed <code>.`, such as `Client.InternalError`, words of letters and digits with one
  `.` between them, 64 characters at most. Any other text makes either note one that cannot be read.
  **`disks`, from v1.16 (#0609, D217 K6), has a sentence of its own**: `This host's disks failed: `, then `<disk> <word>`
  for each disk that failed, once, with `, ` between two, then a period. `<disk>` is its name, or its letter `D` to `G`,
  and `<word>` is `disk-changing` when AWS had not finished its last change of it, `disk-limit` when it had had the four changes AWS allows in 24 hours, and
  `disk` for anything else. A name MUST be of [a disk name's form](lease-api.md#disk); any other text makes the note one
  that cannot be read.
  **It MUST NOT hold AWS's words, but for that code, or an ID**: those are in the run's
  [`provision.log`](#the-provisioning-runs-log).
- **`refused`'s sentence MUST stay byte for byte as v1.13 wrote it** (D197 W5). A program of v1.13 reads that
  note alone, and takes one of any other cause as a note it cannot read.

| Word | The run failed at |
|---|---|
| `refused` | A patch check AWS refused, or, from v1.15, a command of the GPU's setup, at its send or in its result, which wins over the step it ended |
| `not-listed`, `not-approved` | [operator.md, provision](operator.md#provision), step 1: the project has no host on the platform, and is not in the project list, or is there with no approval of the platform |
| `unreadable` | Step 1: the host registry or the project list cannot be read |
| `log` | Step 2: the run's log cannot be opened, or its lock cannot be for a reason other than another holder |
| `record` | Step 3, or step 8, a quick start's included: the host registry cannot be changed |
| `deploy` | Step 4, finding the host's type included, but for what the next four words say. It was this word too, until v1.16 for a deploy that AWS refused, and until v1.20 for the three words of v1.20 |
| `stack-refused` | From v1.16: step 4, since AWS refused the host's stack for want of a right or of a valid token, or the role agentspace makes stacks with could not be taken ([operator.md, A refused stack](operator.md#a-refused-stack); #0542, D215 R1), which wins over `no-capacity`. It carries nothing |
| `stack-stuck` | From v1.20: step 4, since the host's stack is stuck in AWS and the run could not free it (D252 A7). It carries nothing |
| `no-network` | From v1.20: step 4, before any call that changes anything, since the run was to make a new host and the current region has no network ([operator.md, Where a new host goes](operator.md#where-a-new-host-goes); D252 A4). It carries that region |
| `start-failed` | From v1.20: step 4, since AWS took the start of the host's machine while its stack waited for it, and the machine stopped again, or since AWS refused the one more start that the run asked for (D252 A6). It carries AWS's code. A shortage of machines is `no-capacity` |
| `no-capacity` | From v1.15: step 4 or step 5, a quick start's included, since AWS has no host of the type free ([operator.md, No capacity](operator.md#no-capacity)), which wins over the step it ended |
| `start` | Step 5 |
| `boot-disk` | From v1.26, the run could not [bring back the boot disk](operator.md#a-boot-disk-that-is-away) or safely create a stack. It carries no details (D268 J11, J12) |
| `disk-full` | From v1.25, the Linux set-up found no room for the login user on the boot disk (D265 H24) |
| `sync` | Step 6 |
| `bootstrap` | Step 7 |
| `gpu` | From v1.15: step 7's [GPU setup](operator.md#the-gpu-setup), an expired sign-in during it included (D206 N3), and the check of the desktop's viewer after [Tailscale was touched](operator.md#joining-tailscale-by-a-key) (D208 S11). Nothing else of joining Tailscale fails a run |
| `place` | Step 9: the call failed as a whole, or for one lease or more. The run itself still exits 0 |
| `disks` | From v1.16: step 9, where a disk that a lease asked for could not be made or raised, and no lease failed for another reason, which is `place` ([operator.md, A lease's disks](operator.md#a-leases-disks)). The run itself still exits 0 |

- **Written by a provisioning run alone, as it fails, and from v1.20 while it still waits for a stack whose machine AWS could
  not start** ([operator.md](operator.md#a-machine-that-aws-could-not-start); D252 A6), a note that the run takes away again when that
  stack ends well after all. It is written over the note that is there, whether the run leaves the
  host `failed` or `ready`, and under the `provision.lock` it holds, but for a lock that cannot be opened. It is
  written straight to its path, with no temporary file.
- **A run that finds the lock held MUST NOT write one**: the note is then the running run's. A `success failed` and a `quick failed` leave none, since they end no run, but for the `quick failed` of a start
  AWS has no host free for, which does
  ([operator.md, provision](operator.md#provision)), and neither does a platform or a project name no host can
  have, from which no path is made.
- **A run that fails before its log is open, at step 1 or on the log itself, MUST write one only where the
  host's folder is there already, and MUST NOT make that folder.** It first tries the `provision.lock` once,
  without waiting, MUST write nothing while another run holds it, and holds it while it writes.
- **It stays until a run ends with no failure, which removes it, or until one fails anew, which writes over
  it** (from v1.14, D197 W2; until then the next run removed it right after it recorded its start). The run
  removes it as its last act before its log's `run done`, a quick start's included. A lease `place_pending`
  answered `unsatisfiable`, or left for the next run, is no failure. `retire` removes it with the host's folder.
- **As a run begins, it MUST remove a note that is not older than its own start**, the second it recorded as
  `last_attempt_at`, and no other: one of that very second, or one from after it when the clock has stepped
  back. No reader could tell such a note from the run's own.
- **A note that cannot be written or removed changes nothing of the run** but a `note failed` line in its
  log, where the log is open.
- **It MUST count only when it is as new as the host's record's `last_attempt_at`, or newer.** An older one
  is of an earlier run, and one whose time, or the record's, is missing or cannot be read says nothing. A
  text that is not the whole line, or whose word is not in the table, is one that cannot be read, so a reader
  that meets a half-written note reads it again later.
- **A known limit: a run that is killed, and a run whose process never starts, leave no cause of their own**,
  but for one killed while it waits for a stack whose machine did not start. The note, if there is one, is of the run before, and is older than the record's `last_attempt_at` once a run
  has recorded its start.

### The provisioning run's lock

**`%USERPROFILE%\.agentspace\hosts\<project>\provision.lock`, from v0.12
`hosts\<host name>\provision.lock` (D91), is held for the whole life of a provisioning run, and from
v0.09 for the whole life of a person's `deploy` of the host, so a held
lock means a run or such a `deploy` is running** (D55; architect, 2026-11-23, for v0.09-T01, pin
P34) ([A host's folder](#a-hosts-folder)). Each
host of a project has its own, so a run on one platform's host never holds another's (D91).
- **Holding it means having the file open with no sharing**, for reading and writing, creating it
  if it is missing, as [the lease state lock](#the-lease-state-lock) is held; the taker creates the
  host's folder first if it is missing. **The file is never deleted, but by `retire` below, its
  content is empty and meaningless, and the handle MUST NOT be inheritable**, so no program the
  run starts holds it.
  The operating system releases it however the run ends, so a killed run leaves the lock free.
- **It is taken without waiting, but by `retire` from v1.20** (architect, 2026-11-20, for v0.07-T01,
  the dev lead's pin P2; D252 A11, #0682): one try, which either has it or finds it held.
  - **From v1.20 a try that can neither make the folder nor open the file is made again for a fifth of a second**, every 10
    milliseconds, before it counts as a failure (#0682): another `retire` of the host that ends removes both, and for that
    moment Windows answers with access denied.
  - **`provision` takes it right after its first step, opening
    [its log](#the-provisioning-runs-log), and before it writes anything else, and holds it until
    it has recorded its outcome, called `place_pending` and, from v0.10, recorded its success when
    it succeeded** ([The last success](#the-last-success); architect, 2026-11-24, for v0.10-T01,
    pin P23). A `provision` that finds it held
    writes one line to its log saying that a run is already running, writes no record and nothing
    else, and exits 1 ([operator.md](operator.md#provision); architect, 2026-11-20, for v0.07-T01).
    **From v1.14 a `provision` that fails before it has its log tries it once too**, only where the host's
    folder is there, holds it while it writes [its note](#the-provisioning-runs-refused-note), and writes
    none when it finds it held (#0529, D197 W1). **So an empty `provision.lock` MAY be made in a host's folder
    that is already there by a run that opened no log**; where the folder is not there, neither is made.
  - **From v0.09 every `deploy` that is not a provisioning run's own deploy step takes it**,
    with `-InstanceType` or without, after its command line's checks and its
    host's lookup and before any call to AWS or any file write, **and holds it for its whole life,
    its `sync` step included** (architect, 2026-11-23, for v0.09-T01, pin P34). A `deploy` that
    finds it held makes no call to AWS, writes no file and no line to
    [`provision.log`](#the-provisioning-runs-log), and exits 1 with its own message; one that
    cannot open it for another reason fails before any call to AWS
    ([operator.md, deploy](operator.md#deploy)). **A provisioning run's deploy step takes nothing
    more**: it runs under the lock its run already holds.
  - **From v0.12-T06 `agentspace-operator retire` takes it as a person's `deploy` does**, creating
    the folder and the file when they are missing, after its command line's checks and its host's
    lookup and before any call to AWS or any file write, and holds it for its whole life (D104;
    architect, 2026-11-28, for v0.12-T06, pins P3 and P14; [operator.md,
    retire](operator.md#retire), step 3). **From v1.20 a `retire` that finds it held tries again once a
    second for up to 60 seconds** (D252 A11, #0682), holding nothing else, and then reads the host's
    record again. One that finds it held to the end makes no call to AWS, writes no file and exits 1
    with its own message. **At its end it releases the lock, then
    removes the file** (pin P17), and then the host's folder when it is empty. **A removal refused
    because another program has the file open by then**, a run or a `deploy` of a new host of the
    same name that took the lock once it was released, **leaves the file**, with a `Left` line, and
    is not a failure: that program holds the lock as if `retire` had never removed anything. So the
    file is taken and opened exactly as before v0.12-T06, and no program that takes it is changed
    for `retire` (pin P17). For a host with no record, `retire` takes it only when the folder
    exists, never creating the folder, as the guard tries it (pin P14).
  - **The driver tries it, and releases it at once if it got it**, only to learn whether a run is
    running ([driver.md](driver.md#check_pending)).
  - **From v1.2 `up` and the ProxyCommand's `up` try it too, as the guard does, without creating
    it or its folder, and let it go at once** (D138, O1; #0342): a connection that finds it held
    starts no stopped host, so it never restarts the host a provisioning run or a resize has just
    stopped ([operator.md, up](operator.md#up), step 1a). **The shared start-and-wait step never
    tries it**, since a run's own start runs there under the lock the run holds.
  - **A failure to open it other than its being held**, such as access denied, or a folder at its
    path, is not a free lock: the taker treats it as a failure of its own and starts or runs
    nothing.
- **Which operator commands refuse to run while it is held is operator.md's**
  ([operator.md, deploy](operator.md#deploy) for `deploy`'s refusal; [operator.md,
  provision](operator.md#provision), step 2, for a run's): from v0.09 `deploy` refuses, as above,
  `provision` fails its step 2, and the guard leaves the host unstopped ([operator.md,
  guard](operator.md#guard)), whether a run or a person's `deploy` holds it (pin P34); from
  v0.12-T06 `retire` refuses too, from v1.20 only once it has waited 60 seconds, and while `retire` holds it, `deploy` and `provision` are
  refused and the guard leaves the host, as for a run (D104). A missing file is a lock nobody holds.
- **What a held lock is reported as** (architect, 2026-11-23, for v0.09-T01, pin P36): a held lock
  means a provisioning run or a person's `deploy` is running, and `deploy`'s refusal names both.
  **Two older texts name a run alone, and stay byte for byte as v0.07 and v0.08 pinned them**:
  `provision`'s held-lock message,
  `agentspace: A provisioning run for '<project>' is already running.`, from v0.12 with
  `'<host name>'` in place of `'<project>'`, so a `linux/arm64` host's message stays byte for byte
  (architect, 2026-11-26, for v0.12-T01, pin P12; operator.md owns the text), with its log line, and
  the guard's `provisioning=running` field ([operator.md, guard](operator.md#guard)). Either can
  report a lock a person's `deploy` holds.

### The provisioning run's start

**The driver starts a provisioning run detached, and the start uses no file of its own** (D48,
D55's `agentspace-detach`; architect, 2026-11-20, for v0.07-T01, the dev lead's pin P12). It is
started with WMI's `Win32_Process.Create`, which returns the run's process ID, and nothing on this
page records that ID: [the run's lock](#the-provisioning-runs-lock) is the run's proof of life.
There are no launch files, no claim and no result file for a run, so a start that is killed or
fails leaves nothing behind in the host's folder but the folder itself, which the driver makes
before the start (below).
- **The program it starts** is named by `AGENTSPACE_PROVISION_CMD`, when that is set and not empty
  in the lease CLI, as the program's full path; a relative value is made full against the lease
  CLI's working folder before the start, as [The home folder](#the-home-folder) makes a relative
  folder full. Otherwise it is `agentspace-operator.exe` in the folder the lease CLI's own
  executable runs from. **It is never `AGENTSPACE_OPERATOR_CMD`.** What the variable means to the
  lease CLI is [lease-api.md](lease-api.md#environment)'s, and the run's command line,
  `provision -Host <project>`, from v0.12 with `-Platform <os/arch>` for a host of a platform other
  than `linux/arm64` alone, so a `linux/arm64` run's command line stays byte for byte (D91, D101;
  architect, 2026-11-26, for v0.12-T01, pin P30), is [operator.md](operator.md#provision)'s.
- **The run's environment is the user's logon environment, with these four exactly as this list
  says** (architect, 2026-11-20, for v0.07-T01):
  - **`USERPROFILE`**, as the starting program has it, made full against the starting program's
    working folder ([The home folder](#the-home-folder)).
  - **`AGENTSPACE_STATE_DIR` and `AGENTSPACE_SSH_DIR`**, each in the run's environment if and only
    if the starting program has it set and not empty, each made full
    ([The home folder](#the-home-folder)).
  - **`AGENTSPACE_PROXY_COMMAND`**, in the run's environment if and only if the starting program
    has it set and not empty, passed exactly as the starting program has it. It is a command line,
    not a folder, and is never made full.
  - **A value of one of those three that the logon environment holds and the starting program does
    not is removed**, so the run never takes a folder or a ProxyCommand line that the command which
    started it did not use.
- **So a run uses the files of the command that started it** (architect, 2026-11-20, for
  v0.07-T01): its `place_pending` places the pending leases of that command's lease state file,
  writes their aliases into that command's `<ssh folder>`, and writes that command's
  `AGENTSPACE_PROXY_COMMAND` as their ProxyCommand line when it had one, and otherwise the default
  line, which names the ProxyCommand program found beside the run's own executable
  ([The alias file](#the-alias-file)). Pending leases recorded under another `AGENTSPACE_STATE_DIR` wait for a
  `create` or `get` from there to start the next run.
- **The starting program gives the run none of its own standard handles**: the run's stdout and
  stderr are its hidden console's, which nothing reads (architect, 2026-11-20, for v0.07-T01;
  corrected for v0.07-T02, [driver.md, Starting a provisioning
  run](driver.md#starting-a-provisioning-run)), since a process created through WMI's
  `Win32_Process.Create` cannot be handed a file handle. **The run writes its own log**, opening
  the host's [`provision.log`](#the-provisioning-runs-log) for append as its first step, and
  writes its own lines alone there; the programs it starts write to its own streams (architect,
  2026-11-21, for v0.07-T03).
- **Before the start, the driver, in the starting program, creates `hosts\<host name>\` if it is
  missing**, the folder of the host the run is for (architect, 2026-11-20, for v0.07-T01), and
  never creates or opens the log. **A failure
  to make the folder is a start that fails**: no run is started, and the lease stays `pending`;
  what the driver does then is [driver.md](driver.md#check_pending)'s.
- **Its working folder is the home folder** (architect, 2026-11-20, for v0.07-T01). The state and ssh folders
  it is given are full, so its working folder changes none of the files it uses.

### A host's push stamp

**`%USERPROFILE%\.agentspace\hosts\<project>\localswim-pushed.json`, from v0.12
`hosts\<host name>\localswim-pushed.json`, records the last token push that host confirmed, for every
host** (D50, D55, D91, D128). v0.06's box's, `%USERPROFILE%\.agentspace\localswim-pushed.json`, is
no program's from v1.0-T05 ([The push stamp](#the-push-stamp)). **The stamp is kept per host, and so per
platform from v0.12** (D50 under D91; architect, 2026-11-26, for v0.12-T01, pin P14, which
amends pin P5): each host of a project has its own, in its own folder, whose name carries the
platform, so the stamp is unchanged, holds no platform member, and keeps
[The push stamp](#the-push-stamp)'s form on every platform.
- **Its form, schema, bytes, temporary file name (`localswim-pushed.json.<hex>.tmp`, in the host's
  folder), atomic replace, access rules and reading rules are [the push stamp](#the-push-stamp)'s**,
  in every point, and so is what it is the hash of, which covers the host's own instance ID
  ([operator.md](operator.md#the-stamp)).
- **Written by** `up -Host <project>`, `sync -Host <project>`, `sync -All` and `provision`, only
  after that host confirms the push, creating the host's folder if needed, each from v0.12 for the
  host its `-Platform` names, `linux/arm64`'s without it (D91, D101). **Read by** `up -Host
  <project>`, to decide whether a push to that host is due. A command acting on a host reads and
  writes that host's stamp alone, never another host's (D128).
- **Nothing locks it** ([Concurrency](#what-nothing-locks)).
- **Never removed by agentspace, but by `agentspace-operator retire`** with the host's folder
  (D104). A person MAY delete it to force that host's next push.

## The CA

**The SSH certificate authority of agentspace is one ed25519 key pair on the laptop, owner-only
and without a passphrase (D7, D17, D21).** The operator's `ca` creates it once and checks it on every
later run; what `ca` does and says is [operator.md](operator.md#ca)'s. This section owns its files,
their access rules, and what a usable CA is. Signing leaves the laptop with card #0011 (D17's Q1).

### Its files

| Path | What it is |
|---|---|
| `%USERPROFILE%\.agentspace\ca\` | The CA's folder |
| `%USERPROFILE%\.agentspace\ca\agentspace_ca` | The private key, in OpenSSH's private key format, with no passphrase |
| `%USERPROFILE%\.agentspace\ca\agentspace_ca.pub` | The public key, one line: `ssh-ed25519 <base64> <comment>` |

- **The key pair is ed25519.** A public key whose first word is not `ssh-ed25519` is not a usable
  CA.
- **Its comment is `agentspace-ca <computer name> <date>`**, where `<computer name>` is the
  `COMPUTERNAME` environment variable and `<date>` the local date of creation as `YYYY-MM-DD`.
  Nothing reads the comment.
- **The comment names the caller's machine, and from D181 it stays there.** The operator's `sync`
  sends each host the derived key alone, `<type> <base64>` and one line feed, with no comment
  ([operator.md](operator.md#sync), step 4), so a host holds no computer name. A host made before
  that change holds the whole line, comment included, until its next `sync`. An implementation
  MUST NOT spread the comment: it MUST NOT write the comment, or the public key line that carries
  it, to a log, to output, to a lease's files or to the repo. A doc or a check MUST show it as
  `<computer name>`, never a real one. A rewrite MAY drop the computer name from a CA it creates,
  since nothing reads the comment.
- **The stack parameter `CaPublicKey` carries the public key without its comment** (D44;
  architect, 2026-11-20, for v0.07-T01, the dev lead's pin P8): its first two fields only,
  `<type> <base64>`, split as [Its checks](#its-checks), check 4, splits them, joined by one space,
  with no comment and no line ending. `deploy -Host`, or `provision`'s deploy step, derives it from
  `agentspace_ca.pub` when it creates a host's stack; a stack that exists keeps its previous value
  ([Files in the checkout](#files-in-the-checkout)). A stack parameter is kept and shown by
  CloudFormation, so the comment MUST NOT reach it. `sync` later replaces the host's copy with the
  same line, `<type> <base64>` and one line feed, written to the command's own folder and copied
  from there, as it does on every host (D44; D181 H1).
- **Neither `AGENTSPACE_STATE_DIR` nor any other agentspace variable moves it**; `USERPROFILE`
  does ([What moves which files](#what-moves-which-files)).
- **The folder MUST NOT be inside a folder that OneDrive syncs** (the `OneDrive`,
  `OneDriveConsumer` and `OneDriveCommercial` environment variables), **nor inside any git
  working tree**, compared as paths without regard to case (D17, D37; the prototype refuses only
  its own checkout, [operator.md](operator.md#what-the-prototype-took-from-its-checkout)). The operator's `ca`, which creates the CA,
  enforces this ([operator.md](operator.md#ca)); it is not one of the checks that make a CA usable
  ([Its checks](#its-checks)), so the lease CLI does not make it.
- **Both files MUST NOT be committed**, and the private key MUST NOT be copied anywhere else (D7,
  D17). The public key reaches hosts only through the operator's `sync`
  ([operator.md](operator.md#sync)), never through the repo.
- **The private key SHOULD NOT be loaded into ssh-agent** (D17).

### Its access rules

- **The folder and the private key MUST each be owner-only** ([Access rules](#access-rules)): owned
  by the user's SID, protected, and with exactly one access rule, which allows the user full
  control. A rule the user has that falls short of full control, any other rule, allow or deny,
  and any inherited rule each break it.
- **The public key's rules are not set or checked by agentspace**, and it is not secret. Windows'
  `ssh-keygen` gives it a protected list of its own, whatever the folder passes down: on
  2026-11-18 (OpenSSH_for_Windows 9.5p2, Windows 11 build 26300) that was `SYSTEM` and
  `Administrators` with full control, the user with modify, and `Everyone` with read, seen on a
  throwaway CA made in an owner-only folder as `ca` makes it. So the real CA's public key is most
  likely readable by everyone ([Q6](#open-questions)).
- **They MUST be set before the private key exists:** the folder is locked, and checked, before the
  key pair is made in it, and the private key is locked once it exists, replacing the rules
  `ssh-keygen` gives it (on that same run: `SYSTEM` and `Administrators` full control, the user
  modify). On Windows the prototype does it with `icacls <folder> /inheritance:r /grant:r
  *<user SID>:(OI)(CI)F`, then `icacls <key> /reset`, then `icacls <key> /inheritance:d`, which
  leaves the key one explicit rule, the user's full control, as the same run showed.
- **A CA MUST NOT be created from an elevated process**, since its owner would be
  `Administrators` (D17).

### Its checks

**A CA is usable when all of these hold**, checked in this order, the first failure ending the
check:
1. **Both files exist.** A file where the home folder, `.agentspace` or the CA's folder has to be
   is not a missing CA but one that is not usable, so it gets lease-api.md's "CA not usable"
   message, not "No CA" (architect, 2026-11-19, from E0.05-T02-S02).
2. **The folder, then the private key, are owner-only.**
3. **The private key loads with an empty passphrase**: it is unencrypted, as
   [the key](#the-key) defines it. The prototype runs `ssh-keygen -y` with an empty passphrase.
4. **The public key's first two words, split at whitespace after trimming, equal the first two of
   the public key derived from the private key, exactly, and the first is `ssh-ed25519`.** The
   prototype compares both words without regard to case, which is looser than this and not
   behavior to copy
   ([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).
   **What "split at whitespace after trimming" means, as `ssh-keygen` reads a public key**
   (architect, 2026-11-19, for E0.06-T04-S03; #0136): the line is trimmed of ASCII whitespace
   (U+0009 to U+000D and U+0020) at both ends, and its words are split at any run of spaces and
   tabs (U+0020, U+0009), so a tab, or several spaces, between the two words keeps the CA usable. A
   line break (U+000A to U+000D) between the words ends the line, so the key has one word on it
   and fails check 4 and check 5 alike, and a non-ASCII space such as U+00A0 is no whitespace here
   and is refused. (The first form of this ruling named U+0009 to U+000D as split characters and
   cited lease-api.md's Input tolerance for them; both were wrong, found in that story's review.)
5. **The public key's fingerprint can be read**: the file parses as an OpenSSH public key. The
   prototype runs `ssh-keygen -l -f`.

- **The order of checks 3 to 5 is not observable once both files exist**, since every failure
  among them gives the same "not usable" message ([lease-api.md](lease-api.md#messages)). A build
  MAY check that the public key parses before it compares the words, and MAY treat a public key
  of fewer than two words, or a private key that is not ed25519, as any of those checks' failures
  (architect, 2026-11-19, for E0.05-T01-S04).
- **Who checks it:** `ca` after every run, `sync` before it sends the public key to a host, `create`
  and `renew` before they sign, `create` before it answers `pending` (architect, 2026-11-20, for v0.07-T01), a
  provisioning run's `place_pending` before it signs a lease's
  certificate, `deploy -Host` before it derives `CaPublicKey`, and every operator command before it
  signs its own certificate for a host (D17, D47; [operator.md](operator.md#ca);
  [The operator's key and certificate](#the-operators-key-and-certificate)). `release` never
  checks it.
- **`create` and `renew` make these five checks and no others.** The folder's place, outside
  OneDrive and any git working tree ([Its files](#its-files)), is `ca`'s to check. The prototype's `create` and `renew`, which run `ca`, also refuse
  a CA in such a folder. That is a difference the spec drops, with the running of `ca` itself
  (#0029, point 3).
- **`create` and `renew` MUST only check, and MUST NOT create a missing CA** (#0029, point 3;
  [lease-api.md](lease-api.md#the-credential)). The prototype checks by running the operator's
  `ca` and reading only its exit code, 0 meaning usable; on a laptop with no CA, that run creates
  one, which no host trusts until `sync`
  ([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).
- **`ca` and `sync` also refuse a public key file of more than one line** (D181 H1; [operator.md,
  ca](operator.md#ca), step 5), since a host trusts every key in the file it is sent; `create`
  and `renew` do not make that check, and it is not a sixth of these.
- **A check MUST NOT change the CA.** Nothing in agentspace repairs, loosens, overwrites or
  replaces a CA; a person decides (D17).

### Who reads it

| File | Read by | For |
|---|---|---|
| `agentspace_ca` | `ssh-keygen -s`, run by `create`, `renew` and a provisioning run's `place_pending` | Signing a lease's certificate |
| `agentspace_ca` | `ssh-keygen -s`, run by every operator command that signs its own certificate for a host | Signing the operator's own certificate for that host ([The operator's key and certificate](#the-operators-key-and-certificate)) |
| `agentspace_ca` | `ca`, `sync`, `create`, `renew`, `place_pending`, `deploy -Host`, and every operator command that signs | The checks above |
| `agentspace_ca.pub` | The same | The checks above |
| `agentspace_ca.pub` | `sync` | Sent to each host as its trusted CA, the box included ([operator.md](operator.md#what-sync-installs); D50) |
| `agentspace_ca.pub` | `deploy -Host` | Its first two fields, as the stack parameter `CaPublicKey` ([Its files](#its-files)) |

**Its lifetime:** created once, never removed by agentspace. If the private key is lost or exposed,
a person replaces the CA as D17 says: deletes both files, runs `ca`, runs `sync` for every host,
which `sync -All` does (D50), and re-issues every live lease's certificate.

## The push stamp

**From v1.0-T05 no program writes or reads `%USERPROFILE%\.agentspace\localswim-pushed.json`**
(D128): every host's stamp is [its own](#a-hosts-push-stamp), in this section's form, and a laptop's
old file is left alone; a person MAY delete it. Until then it recorded the last token push v0.06's
box confirmed (D9, D32). What it is the hash of, when a push is due, and when it is written are
operator.md's ([The stamp](operator.md#the-stamp)); this section owns how it is stored. **From
v0.07 the stamp is kept per host (D50):** every host's is in its own folder
([A host's push stamp](#a-hosts-push-stamp)), under every rule of this section.

- **It is JSON (D40, architect, 2026-11-19, for v0.06):** `{"version":0,"stamp":"<64 hex>"}`,
  where the stamp's digits are uppercase. Its schema is
  [`schemas/state/localswim-pushed.state.schema.json`](../schemas/state/localswim-pushed.state.schema.json),
  carried inside the operator. It is written as UTF-8 with no byte order mark, as compact JSON with
  no line ending. A reader MUST accept a byte order mark and whitespace that JSON allows.
- **A file that cannot be parsed, or does not match the schema, is a stamp that "cannot be read"**
  under operator.md's rule, so the next push is due ([operator.md](operator.md#the-stamp)).
- **The prototype's stamp is `localswim-pushed.sha256`, the 64 hex digits alone**, with no line
  ending. The rewrite MUST NOT read, write or remove that file. So the first `up` after the
  change-over finds no stamp and pushes once, which changes nothing on the host. A person MAY
  delete the old file once the prototype is gone. **The prototype is gone** (removed from the
  repository by E0.06-T06-S01, 2026-11-20), so a person MAY delete it now.
- **Written by:** until v1.0-T05, `up` and `sync` acting on the box, only after the box confirmed
  the push; nothing from v1.0-T05 (D128). **Read by:** until v1.0-T05, `up` acting on the box, to
  decide whether a push was due; nothing from v1.0-T05.
- **It MUST be replaced atomically** ([Replacing a file](#replacing-a-file)), through
  `localswim-pushed.json.<hex>.tmp`. The prototype overwrites its own file in place, so a reader
  can see it empty or part written; the prototype itself warns and pushes nothing then
  ([operator.md](operator.md#the-stamp)).
- **`AGENTSPACE_STATE_DIR` does not move it.**
- **Access rules:** inherited. It covers the token, so it SHOULD be readable by the user alone; the
  prototype's inherits `SYSTEM` and `Administrators` as well
  ([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).
  Whether it SHOULD stay an unsalted hash is [operator.md Q27](operator.md#open-questions).
- **No file agentspace keeps on the laptop holds the token** ([operator.md](operator.md#secrecy));
  the stamp is a hash that covers it.
- **Never removed by agentspace.** A person, or a check, MAY delete it or set it aside to force the
  next push ([operator.md](operator.md#the-stamp)). Nothing locks it
  ([Concurrency](#concurrency)).

## A project's GitHub token

**`%USERPROFILE%\.agentspace\github\<project>.json` holds one project's GitHub token, encrypted for
the Windows user alone, and when it was stored** (D181 G2, G4, G7; D182 L4; from E1.10-T01-S04,
#0490). The token is one fine-grained personal access token per project, made by Terry in GitHub's
web page for the project's one repository, its entry's [`repository`](#the-project-list) (D181 G2,
G3). Its schema is
[`schemas/state/github-token.state.schema.json`](../schemas/state/github-token.state.schema.json),
which no program carries: the reader checks the file in code, and is stricter than the schema
(below). Where this section and the schema disagree, both are wrong and MUST be fixed together.

- **Its place:** `<home>\.agentspace\github\<project>.json`, `<home>` being `USERPROFILE` and
  `<project>` the project in the lease contract's normalized form,
  `^[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?$`. **`AGENTSPACE_STATE_DIR` MUST NOT move it.** A project
  name that is not in that form names no file: no path is built from it, and the writer, the reader
  and the removal each refuse it as not valid.
- **Its form:** one line, then one LF, its members in this order, written as UTF-8 with no byte
  order mark:

  ```
  {"version":0,"project":"<project>","stored_at":"<time>","token_dpapi_hex":"<hex>"}
  ```

  `version` is the integer `0`; `project` the file's own project; `stored_at` the UTC time the token
  was stored, in the contract's time form, `YYYY-MM-DDTHH:MM:SSZ`, from which its age is counted
  (D181 G7); and `token_dpapi_hex` the DPAPI blob of the token's UTF-8 bytes, as lowercase hex
  digits.
- **The token MUST NOT be on the disk in plain text, here or anywhere else.** The blob is made by
  `CryptProtectData` with no description, the entropy the UTF-8 bytes of `agentspace github token `
  followed by the project (so `agentspace github token agentspace` for agentspace's), no prompt
  structure and `CRYPTPROTECT_UI_FORBIDDEN` alone: it is the Windows user's alone, and MUST NOT be
  made with `CRYPTPROTECT_LOCAL_MACHINE`, which any user of the computer could decrypt. It is
  decrypted by `CryptUnprotectData` with the same entropy and flag, which succeeds only as the same
  user on the same computer.
- **Its access rules: owner-only** ([Access rules](#access-rules); D17), the `github` folder and the
  file each. **The folder is made owner-only in its create call**, with the security descriptor
  `O:<user>D:P(A;OICI;FA;;;<user>)`, `<user>` being the user SID of the process's token. **The file
  is written through a temporary file in the same folder, `<project>.json.<hex>.tmp`, made
  owner-only in its create call** (`O:<user>D:P(A;;FA;;;<user>)`, never replacing a file that
  exists), then moved over the file as [Replacing a file](#replacing-a-file) says, so neither the
  folder nor the file ever exists with rules it inherited. **A `github` folder that exists and is
  not owner-only MUST be refused, never repaired**, as the CA's folder is. `<home>\.agentspace` is
  made when it is missing, with inherited rules, as every first writer of a file in it does.
- **Who writes it:** `agentspace-operator github-token -Project <project>` alone, through
  `agentspace-state`'s `store_github_token`, and only for a project whose entry in the project list
  names its `repository` ([operator.md, github-token](operator.md#github-token)). **Who removes
  it:** `github-token -Project <project> -Remove`, through `remove_github_token`, on every system.
  Nothing else removes it: `retire` leaves it, since it is the project's, not a host's.
- **Who reads it:** `agentspace-state`'s `github_token(home, project)`, its one reader (D182 L4),
  through which the token push carries the token to the project's hosts (D181 G5;
  [operator.md, The token push](operator.md#the-token-push)). It returns the token and its stored
  time. **Neither its `Debug` nor anything else of agentspace's prints the token**, and the token's
  text is held in memory that zeroes itself when dropped. A program that reads it MUST NOT print,
  log or write the token, or pass it as an argument (D181 G4, G5).
- **The reader's answers, in this order**, each a failure but the first two rows and the last:

  | What it finds | Its answer |
  |---|---|
  | A project not in the normalized form | Not valid; no path is built |
  | No file, or no `github` folder, or a file where the folder belongs | No token, on every system |
  | A file, on a system that is not Windows | Unsupported: a token is kept only on Windows (D8) |
  | The folder or the file not owner-only, or either one a link | Not owner-only; a link is never followed |
  | A file that cannot be read | Unreadable |
  | Bytes not in the form below | Not valid |
  | A blob shorter than 44 bytes, or whose `dwFlags`, the 32-bit little-endian value at byte 40 (after `dwVersion`, `guidProvider`, `dwMasterKeyVersion` and `guidMasterKey`), holds `CRYPTPROTECT_LOCAL_MACHINE` (`0x4`) | Not decrypted, before any call to decrypt it |
  | A blob `CryptUnprotectData` refuses: another user's, another computer's, made with other entropy, or corrupted | Not decrypted |
  | A plaintext that is not the UTF-8 of a fine-grained token, below | Not valid |
  | Anything else | The token, and its `stored_at` |

- **The form a reader accepts, exactly:** UTF-8, after an optional UTF-8 byte order mark; one JSON
  object, with only whitespace around it; exactly the four members, each once, so a name given
  twice, or one that differs from another only in ASCII case, is refused; `version` the integer `0`,
  so `0.0`, `-0` and `"0"` are refused; `project` equal to the file's own project; `stored_at` in
  the contract's time form, naming a real instant; and `token_dpapi_hex` an even number of hex
  digits, at least two, in either case.
- **A fine-grained token's shape** (D181 G4): `github_pat_`, then one or more ASCII letters, digits
  and underscores, 255 characters at most in all, with nothing trimmed. A token of any other shape,
  a classic `ghp_` token among them, MUST NOT be stored.
- **The writer's failures, in this order:** a project not in the normalized form, then a token not
  of the shape, are not valid, before anything is read or written; on a system that is not Windows
  it is unsupported, and nothing is written; a `github` folder that exists and is not owner-only is
  not owner-only; and a failure to encrypt, to make a folder, or to write or replace the file is
  unwritable, with no temporary file left behind. The token is never in a message.
- **On a system that is not Windows: NOT THE CONTRACT'S** (D8). A token is never stored there, a
  file found there is never read, and the removal works, so a test of the portable half runs on any
  system.
- **Nothing locks it** ([Concurrency](#concurrency)): two stores at once each replace the file
  whole, and the last one's token stands.

## The Tailscale client

**`%USERPROFILE%\.agentspace\tailscale-client.json` holds the secret of one Tailscale OAuth client, encrypted for the Windows user
alone, and when it was stored** (D208 S11; from E1.15-T02-S08, #0562). A full provisioning run makes the key by which a new Windows
host with a GPU joins Terry's Tailscale network with it ([operator.md, Joining Tailscale by a
key](operator.md#joining-tailscale-by-a-key)). **It is kept as [a project's GitHub token](#a-projects-github-token) is, by the same
rules, but where this section says otherwise.** Its schema is
[`schemas/state/tailscale-client.state.schema.json`](../schemas/state/tailscale-client.state.schema.json), which no program carries.
Where this section and the schema disagree, both are wrong and MUST be fixed together.

- **There is one for the laptop, for every project**, so its file names none. **`AGENTSPACE_STATE_DIR` MUST NOT move it.**
- **Its form:** one line, then one LF, its members in this order, written as UTF-8 with no byte order mark:

  ```
  {"version":0,"stored_at":"<time>","secret_dpapi_hex":"<hex>"}
  ```

  `version` is the integer `0`, `stored_at` the UTC time it was stored, in the contract's time form, and `secret_dpapi_hex` the DPAPI blob of
  the secret's UTF-8 bytes, as lowercase hex digits.
- **The secret MUST NOT be on the disk in plain text, here or anywhere else.** The blob is made and read as the GitHub token's is, with the
  UTF-8 bytes of `agentspace tailscale client` as its entropy, so neither file's blob decrypts as the other's.
- **A client's secret's form:** `tskey-client-`, then 1 to 64 ASCII letters and digits, a hyphen, and 1 to 128 ASCII letters, digits and
  hyphens, with nothing trimmed. What stands between `tskey-client-` and the next hyphen is the client's ID. A secret of any other form,
  a key (`tskey-auth-`) among them, MUST NOT be stored.
- **Its access rules: owner-only** ([Access rules](#access-rules)), the file alone, since it stands in the agentspace folder itself, whose own
  rules are inherited. It is written through a temporary file beside it, `tailscale-client.json.<hex>.tmp`, made owner-only in its create
  call and then moved over the file, so it never exists with rules it inherited.
- **Who writes it:** `agentspace-operator tailscale-client` alone, through `agentspace-state`'s `store_tailscale_client`, whatever was
  there before. **Who removes it:** `tailscale-client -Remove`, through `remove_tailscale_client`, on every system. `retire` leaves it.
- **Who reads it:** `agentspace-state`'s `tailscale_client(home)`, its one reader, through which a full provisioning run gets it. **Neither
  its `Debug` nor anything else of agentspace's prints the secret**, which is held in memory that zeroes itself when dropped. It MUST NOT be
  an argument, an environment variable or a log line, and MUST NOT reach a host.
- **The reader's answers, in this order**, each a failure but the first and the last:

  | What it finds | Its answer |
  |---|---|
  | No file | No client, on every system |
  | A file, on a system that is not Windows | Unsupported: a client is kept only on Windows (D8). A provisioning run takes it as no client |
  | The file not owner-only, or a link | Not owner-only; a link is never followed |
  | A file that cannot be read | Unreadable |
  | Bytes not in the form above: exactly the three members, each once, read as strictly as the GitHub token's | Not valid |
  | A blob that the GitHub token's reader would not decrypt either, or one that `CryptUnprotectData` refuses | Not decrypted |
  | A plaintext that is not of a client's secret's form | Not valid |
  | Anything else | The secret, its client's ID, and its `stored_at` |

- **The writer's failures, in this order:** a secret not of the form is not valid, before anything is read or written; on a system that is not
  Windows it is unsupported, and nothing is written; and a failure to encrypt, to make a folder, or to write or replace the file is
  unwritable, with no temporary file left behind.
- **Nothing locks it**: two stores at once each replace the file whole, and the last one stands.

## The keeper's files

**The keeper holds the board's forwards through one ready lease per host (D30, D50).** What it does
with each
file, when, and why, is keeper.md's: its log lines and its rotation are
[keeper.md#log-lines](keeper.md#log-lines), its locks [keeper.md#locks](keeper.md#locks), and the
launch handshake [keeper.md#starting-a-holder](keeper.md#starting-a-holder). This section owns each
file as a file: its path, format, bytes, access rules, share modes, writer, reader and lifetime.

**Every keeper file but the task's launcher is in `<state folder>`**, the same folder as the lease
state file, so `AGENTSPACE_STATE_DIR` moves them with it. From #0297 that includes `idle.log`
([The keeper's logs](#the-keepers-logs)) and the `milestones\` folder the keeper reads
([The milestones copies](#the-milestones-copies)), and from #0605 `sign-in-read.json`
([The record of the sign-in's read](#the-record-of-the-sign-ins-read)), and from #0680 `attention.log`
([The keeper's logs](#the-keepers-logs)). The keeper creates the folder if it is
missing. **Access rules, for every keeper file:** inherited; the keeper sets none.

**Every JSON file the keeper or its launcher writes:**
- **Its bytes:** UTF-8 without a byte order mark, compact JSON with no whitespace outside strings,
  followed by one LF.
- **Replaced atomically** through `<its name>.<hex>.tmp` in the same folder
  ([Replacing a file](#replacing-a-file)): `board-holder.json.<hex>.tmp`,
  `board-holder.<host name>.json.<hex>.tmp`, `board-holder-launch.<hex>.json.<hex>.tmp`,
  `board-holder-launch.<hex>.result.json.<hex>.tmp` and, from #0605,
  `sign-in-read.json.<hex>.tmp`, where the two `<hex>` of a launch file's name are separate values. A rename that fails because the file is in use is
  tried again every 50 milliseconds for up to 5 seconds, then fails with `the file stayed in use:
  Windows error <n>`; "in use" includes a file whose deletion is pending, and any other failure
  fails at once with `the file could not be replaced: Windows error <n>`
  ([Replacing a file](#replacing-a-file)). The wait is the write's own, inside one write: a
  caller that writes a file once still writes it once.
- **Read whole.** A reader SHOULD share read, write and delete; the prototype's keeper and launcher
  share read only, which the writer's retry covers
  ([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).
- **Every path in one is full**, never relative ([The home folder](#the-home-folder)), because the
  program that reads it runs with another working folder and another environment.

### The holder record

**A holder record names the holder the keeper started on a host, and is absent when there is
none.** Every host's holder has a record of its own in this form, `board-holder.<host name>.json`
([Another host's holder](#another-hosts-holder)). Until v1.0-T05 the box's was
`<state folder>\board-holder.json`; from v1.0-T05 no program writes or reads that file, and a keeper
ignores one left behind, leaving it as it is (D128). Its schema is
[`schemas/state/board-holder.state.schema.json`](../schemas/state/board-holder.state.schema.json),
strict, as a writer MUST write it.

```
{"pid":<int>,"process_started_at":"<time>","lease_id":"<id>","alias":"<alias>"}
```

| Member | Value |
|---|---|
| `pid` | The holder's process ID, 1 to 2147483647 |
| `process_started_at` | The holder's creation time in UTC, truncated to the millisecond, as `YYYY-MM-DDTHH:MM:SS.fffZ` |
| `lease_id` | The ID of the lease it holds through, normalized |
| `alias` | That lease's `ssh.host_alias`, which the holder was started with, in the form [lease-api.md](lease-api.md#fields) gives it |
| `port` | Optional integer from 1 to 65535 after `alias`. A watching keeper MUST record its listener's port. An older holder or a single pass omits it (D262 P3) |
| `platform` | Optional, from v0.12: the platform of the host the holder is on, the normalized platform in the host registry's form, `^[a-z0-9]+/[a-z0-9]+$(?!\n)` and not one whose architecture is `aarch64` ([A host's platform and names](#a-hosts-platform-and-names)). **Absent means `linux/arm64`**. Written after `port` when present, otherwise after `alias` |
| `host` | Optional hostname, such as `build`, written last. Absence means the platform's original hostname (D259 H5) |

- **A writer MUST omit `platform` for `linux/arm64` and `host` for the original host of
  each platform**, and MUST include each otherwise.
- **A reader MUST check both members against the filename** after applying the defaults
  ([keeper.md, A host's key and name](keeper.md#a-hosts-key-and-name)). Explicit defaults
  and omitted defaults agree. A `null`, a malformed value or a mismatch invalidates the
  record. A file copied from one hostname to another cannot authorize stopping the holder.

- **Written by:** a keeper pass that started a holder. **Read by:** every keeper pass. **Removed
  by:** a keeper pass, when the holder it names is stopped, gone or not to be trusted, or when the
  record is not valid; never when it could not be read. When, is keeper.md's.
- **A reader MUST tell three answers apart** (D134, R1; keeper.md, Trusting the record, item 1):
  - **Missing**: the file is not found.
  - **Not valid**: the file was read whole, and it cannot be parsed, or a member is missing or not
    of its type or form, its alias is not of the form below, its PID is out of range, or its
    platform or hostname differs from its file's (above). **A keeper pass MUST remove such a record** in that host's
    turn, and the turn goes on as with no holder (R2). It names no process, so none is opened or
    stopped. A removal that fails MUST NOT be tried again in the pass, and MUST change neither
    the turn's line nor the pass's outcome or exit; the next pass tries again, and the removal has
    no log line of its own (R4).
  - **Not readable**: the file could not be read, by an I/O error other than not found, such as a
    sharing violation. **A keeper pass MUST NOT remove such a record**, since it may be a valid
    record held open for a moment: the turn holds, starting no holder and logging no `lost`, and
    the next pass reads it again (R3; D138, K2; keeper.md, A record that could not be read).

  Like the prototype, a reader MAY accept a `lease_id` that is any 8-4-4-4-12 hex UUID in any
  case. Its `alias` MUST match `^[A-Za-z0-9][A-Za-z0-9._-]{0,127}\z`, and a record whose alias
  does not is not valid (architect, 2026-11-19, for v0.06, gap FB-23). A reader MUST
  NOT require the line ending a writer puts after the document, and accepts whitespace JSON
  allows (architect, 2026-11-19, for E0.06-T01-S07). It also accepts a UTF-8 byte order mark and a
  member the schema does not name, which it ignores; it keeps `lease_id` as stored, and the keeper
  compares it with a lease's ID without regard to ASCII case. In the keeper lock's PID line,
  "blanks" are ASCII whitespace: space, tab, CR, LF and form feed.
- **The PID and the start time together are the holder's identity**; the record never names a
  process by its PID alone.

**A port belongs to one host even after a crash** (D262 P3). Before starting ssh the keeper
MUST reserve a port from 32768 through 49151 by creating `<state folder>\line-ports\<port>`
exclusively and flushing the full host name in UTF-8 followed by LF. Only an exact match MAY be
reused. A short or unreadable claim stays reserved. A keeper MUST NOT delete or reassign a claim,
even when the holder record is gone. A holder can survive a crash before its record was written.
[Requests from a host](keeper.md#requests-from-a-host) gives the restart rules.

### Another host's holder

**The keeper has one holder per host** (D50, D259 H10). Each has its own record and ssh log.

| File | What it is | In the form of |
|---|---|---|
| `<state folder>\board-holder.<host name>.json` | The record of the holder the keeper started on that host, absent when there is none | [The holder record](#the-holder-record), with its schema, `board-holder.state.schema.json` |
| `<state folder>\board-holder.<host name>.json.<hex>.tmp` | Its temporary file | The keeper's JSON files' |
| `<state folder>\board-holder-ssh.<host name>.log` | That holder's output | `board-holder-ssh.log` ([The keeper's logs](#the-keepers-logs)) |
| `<state folder>\board-holder-ssh.<host name>.log.1` | Its rotation | `board-holder-ssh.log.1` |

- **The [host name](#a-hosts-platform-and-names) identifies one host**. Original hosts keep
  `<project>` on `linux/arm64` and `<project>.<os>-<arch>` elsewhere. For all others it is
  `<project>.<os>-<arch>.<hostname>`, including on `linux/arm64`. The former
  `board-holder.json` and `board-holder-ssh.log` identify no host and remain unused (D128).
- **Which files a keeper pass lists, and how it reads a name, are keeper.md's**
  ([keeper.md, The hosts of a pass](keeper.md#the-hosts-of-a-pass)).
- **Every rule of the form each file is in binds it**: its bytes, schema, reading rules,
  atomic replace and retry, share modes, access rules, writer, reader and lifetime. The record's
  `lease_id` and `alias` name a lease on that host.
- **A launch request for a holder on that host names that host's log** in its `log` member
  ([A holder's launch files](#a-holders-launch-files)), so the launch files need no project in
  their names.
- **One of each of these serves every host:** `board-holder.log`, the launch files, the two lock
  files and the task launcher's error log. One pass at a time serves every host.
- **`AGENTSPACE_STATE_DIR` moves them**, as it moves every keeper file.
- **A record left for a host the keeper no longer holds through** is removed by the keeper as
  [keeper.md](keeper.md) says; nothing else removes one.

### A holder's launch files

**Each start of a holder uses three files, named by one new `<hex>`**
([keeper.md#starting-a-holder](keeper.md#starting-a-holder) for when each is written and read):

| File | Written by | Read by | Format |
|---|---|---|---|
| `board-holder-launch.<hex>.json` | The pass | The launcher | The launch request, below |
| `board-holder-launch.<hex>.claim` | The launcher that claims the request, or the pass that withdraws it | Nothing in agentspace (a conformance check does) | A claim, below |
| `board-holder-launch.<hex>.result.json` | The launcher | The pass | The launch result, below |

**The launch request**, schema
[`schemas/state/board-holder-launch.state.schema.json`](../schemas/state/board-holder-launch.state.schema.json):

| Member | Value |
|---|---|
| `application` | The full path of the program the holder runs: the ssh program, or `cmd.exe` for a batch stand-in |
| `command_line` | The holder's whole command line |
| `log` | The full path of the holder's log, which its output is appended to: `board-holder-ssh.<project>.log` for a host (`board-holder-ssh.log` for v0.06's box, until v1.0-T05), and from v0.12 `board-holder-ssh.<host name>.log` ([Another host's holder](#another-hosts-holder)) |
| `directory` | The holder's working folder, as a full path: the home folder |
| `not_after` | The launcher's deadline, UTC, as `YYYY-MM-DDTHH:MM:SS.fffffffZ` (seven fraction digits) |
| `result` | The full path of the result file |

**The starter, which writes the request, writes every path in it with backslashes**, turning each
`/` of the `-SshExe` it was given into `\`, and builds the holder's command line from that same
path, so the request, the record and the matcher agree (architect, 2026-11-19, for E0.06-T02-S04).
The checks of [keeper.md, Before the start](keeper.md#before-the-start) are the pass's, and the
starter does not repeat them.

The request carries full paths so that the launcher, which MUST run with the user's logon
environment and not the pass's
([keeper.md, "Streams and environment"](keeper.md#streams-and-environment)), never reads
`AGENTSPACE_STATE_DIR`.

**The claim** is created with create-new semantics (`CREATE_NEW`), which fails when the file
exists; what holding it means is
[keeper.md#starting-a-holder](keeper.md#starting-a-holder)'s. It is opened for writing, sharing
read. Nothing in agentspace reads its content, but the content is part of the contract, and a
conformance check reads it: UTF-8 without a byte order mark, one
line ending in LF, `launcher <pid>` from a launcher or `abandoned` from the pass.

**The launch result**, schema
[`schemas/state/board-holder-launch-result.state.schema.json`](../schemas/state/board-holder-launch-result.state.schema.json),
is one of two shapes:
- **Started:** `{"pid":<int>,"process_started_at":"<YYYY-MM-DDTHH:MM:SS.fffZ>","command_line":<text or null>}`,
  read from the process the launcher created. `command_line` is the command line read back from
  that process, and is `null` when it could not be read.
- **Not started:** `{"error":"<text>"}`, where `<text>` is not empty.

**Their lifetime.** The pass that wrote the request removes all three before it ends, whatever
happened, in the order [keeper.md#starting-a-holder](keeper.md#starting-a-holder) gives. A
launcher that claims a request it can no longer read removes its own claim. **A request that
does not match its schema, such as one with a relative path or a deadline with other than seven
fraction digits, is one the launcher cannot read** (architect, 2026-11-19, for E0.06-T01-S07). Two cases leave
files that nothing removes later ([Q4](#open-questions)):
- **A keeper killed mid-pass** can leave any of the three, and a temporary file.
- **A late launcher**, one that claimed the request and answers after the pass has stopped waiting
  for it, writes its result file after the pass removed the others. That file stays, and the holder
  it names, if it started one, runs with no record
  ([keeper.md#starting-a-holder](keeper.md#starting-a-holder)).

### The record of the sign-in's read

**`<state folder>\sign-in-read.json` holds the time of the keeper's last read of when the AWS
sign-in ends** (#0605; D215 E1), so that a keeper started again within the day does not read again
([keeper.md, The sign-in's end](keeper.md#the-sign-ins-end)). It is one object and one LF:

```
{"version":0,"read_at":"2026-12-27T15:00:00Z"}
```

Its schema is
[`schemas/state/sign-in-read.state.schema.json`](../schemas/state/sign-in-read.state.schema.json),
which no program carries (#0613). Where this section and the schema disagree, both are wrong and
MUST be fixed together. The keeper's reader is stricter than the schema, as the schema's description
says, and it takes the last of a member named twice.

- **`version`** is the number 0, and **`read_at`** the UTC second at the end of the read, in the form
  `YYYY-MM-DDTHH:MM:SSZ`. **It MUST NOT hold anything else**: no end of a sign-in, account, region,
  profile or ID.
- **It is written at the end of every read, a failed one included**, replaced atomically as every
  JSON file of the keeper is. A read that the keeper's end cuts short writes none.
- **A file that is missing, cannot be read, is not an object of those two members alone, or holds a
  `version` that is not 0 or a `read_at` that is not of that form, is no known read**, and so is one
  whose time lies after now.
  The keeper then reads again. A file that cannot be written changes nothing else.

### The keeper's logs

**Each is a text log, appended to and never rewritten in place; the form of every line, and the
rotation of `board-holder-ssh.log`, are [keeper.md#log-lines](keeper.md#log-lines)'s.** Of these
agentspace reads `attention.log` alone, below. From #0514 a keeper reads a host's own `board-holder-ssh.<host name>.log`,
once a holder it started there is gone ([keeper.md, The holder's log](keeper.md#the-holders-log); D191 F7).

| File | Written by | Its bytes | Lifetime |
|---|---|---|---|
| `asked.log` | The keeper's [request listeners](keeper.md#requests-from-a-host) | UTF-8 without a BOM, one line per valid request, ending in LF | Never rotated or removed |
| `board-holder.log` | Every keeper pass and the `-Watch` loop | UTF-8 without a BOM, one line per entry, each ending in LF | Never rotated or removed |
| `board-holder-ssh.log` | The holder, through the handle the launcher gives it (stdout and stderr together) | The holder's raw output, in the console's code page | Renamed to `.log.1` by the keeper's rotation ([keeper.md#log-lines](keeper.md#log-lines)) |
| `board-holder-ssh.log.1` | The rotation | As above | Replaced by the next rotation |
| `board-holder-launcher-errors.log` | The task's launcher, only when it refuses its arguments or cannot start the keeper | UTF-8 without a BOM, one line per entry, each ending in CR LF | Never removed |
| `idle.log`, from #0297 | A keeper's idle backstop check, from #0605 its read of the sign-in's end, and from #0680 its looks at the waiting leases, never a pass or a one-pass run ([keeper.md, Its log](keeper.md#its-log), [The sign-in's end](keeper.md#the-sign-ins-end), [Waiting leases](keeper.md#waiting-leases); D130, pin P3) | UTF-8 without a BOM, one line per entry, each ending in LF, as [the guard's log](#the-guards-log) | Never rotated or removed by agentspace |
| `attention.log`, from #0680 | The keeper's waiting and idle checks, limit notices and the guard's disk notices ([keeper.md, The attention log](keeper.md#the-attention-log); D252 A19) | As `idle.log` | Never rotated or removed by agentspace |

**`idle.log` is the guard's log's twin in bytes and sharing** (D130, pin P3), and differs from it
only in where it is and who writes it:
- **It is in `<state folder>`**, beside `board-holder.log`, so `AGENTSPACE_STATE_DIR` moves it, as
  every keeper file; on the laptop under the installed task that is `%USERPROFILE%\.agentspace`,
  beside `guard.log`.
- **It is opened for append, sharing read, write and delete, for each line, and each line is
  written whole in one write at the end of the file**, never found and then written as two steps.
  An open that fails is tried up to 5 times, 50 milliseconds apart, and then the line is dropped.
  **A reader SHOULD share the same.**
- **It is created with its first line**, after the state folder, which the keeper has already
  created; a keeper that writes no line creates nothing, and a missing file is a log with no
  lines. It is never created anywhere under the home folder but in the state folder. **A person's
  follower MAY create it empty** when it is missing, so that it can follow a file that exists
  (handoff-v1.0-keeper.md); appending to an empty file is the same as creating it.
- **Read by people, and by the keeper session's follower**, which relays its warnings and failures
  to Terry ([docs/handoff-v1.0-keeper.md](handoff-v1.0-keeper.md)). No program of agentspace reads
  it back, the keeper included, and no conformance case before #0297 reads it.
- **It MUST NOT hold a lease ID, an alias, a path or a secret**: UTC times, counts, host names and
  the reasons keeper.md pins only ([keeper.md, Its log](keeper.md#its-log)), and, in the sign-in
  read's lines, the date and time of the sign-in's end in the laptop's zone
  ([keeper.md, The sign-in's end](keeper.md#the-sign-ins-end)).

**`attention.log` is `idle.log`'s twin in its place, bytes and sharing** (#0680, D252 A19), and in when it
is created, a follower that creates it empty included. It differs in three ways:
- **A keeper reads it back, since it is the only record of what has been said**: whole, sharing read,
  write and delete, until one read succeeds, once in a keeper's life for the looks and once for the check.
  What has begun there and is not over is what a new keeper goes on from
  ([keeper.md, The attention log](keeper.md#the-attention-log)). **A person who removes it or a line of it makes a keeper
  started later say again what still holds.** The keeper that runs goes by what it wrote itself.
- **A line that follows one with no LF**, as a power loss can leave it, begins with a LF of its own, in the
  same write.
- **It holds lease IDs, project names and host names.** It MUST NOT hold an alias, a path, an ID of AWS's
  or a secret.

**Share modes:**
- **`board-holder.log` is opened for append, sharing read and write**, so two writers and any
  reader never block one another.
- **The holder's log handle is opened for append only, sharing read, write and delete**, so a
  rotation can rename the file while an old holder still writes to it.
- **A reader of any keeper log SHOULD share read, write and delete**, so it never blocks a writer
  or a rotation.

**`board-holder-launcher-errors.log` is in `<state folder>` as the task's logon environment sees
it:** `AGENTSPACE_STATE_DIR` there if set, else `.agentspace` in the user's profile folder, which
the prototype finds through the operating system's profile folder, not `USERPROFILE`
([Q2](#open-questions)).

### The keeper's lock files

**Two files whose open handles are the keeper's locks.** What each lock means, who takes it, for how
long, and what a second taker does, is [keeper.md#locks](keeper.md#locks)'s.

| File | Opened as | Content |
|---|---|---|
| `board-holder.lock` | For reading and writing, created if missing, sharing nothing | Empty, and meaningless |
| `board-holder-keeper.lock` | For reading and writing, created if missing, sharing read only | The keeper's PID, as decimal ASCII digits with nothing else; for a second keeper's log line only |

- **The lock is the open handle, never the file's existence or content.** Each file is created if
  missing, never deleted, and a leftover file locks nothing. The operating system releases the
  handle when the process ends, however it ends.
- **The handles MUST NOT be inheritable**, so no child process holds a lock.
- **A reader of `board-holder-keeper.lock`'s PID opens it for reading, sharing read and write.**

### The milestones copies

**`<state folder>\milestones\` holds one copy of each project's milestone file, which the keeper's
idle backstop read to learn which turns were running until #0432** (D129; D130, pin P4; R2). **From
#0432 no keeper reads it** (D153 F13; D156 T10, S6; [keeper.md, Terry's input](keeper.md#terrys-input)):
the reporter still writes it, and the read rules below are the record of the keeper before #0432.
This section owns the folder and its files.
- **Each copy is `<project>.json`**, a verbatim copy, byte for byte, of that project's
  `milestones.json` as its writer read it: agentspace's is `agentspace.json`, of
  `scripts\milestones.json` ([Files in the checkout](#files-in-the-checkout)).
- **Written by**: agentspace's `scripts\report-milestones.ps1`, at every pass of the reporter, for
  `agentspace.json` (R2: automatic, never left to a session); another project's keeper for its
  own, such as ItineraryWatch's, whose copy is its keeper's to write (R2). Until a project writes
  its copy, its turns do not count. **A copy is replaced atomically**
  ([Replacing a file](#replacing-a-file)), through `<project>.json.<hex>.tmp` in the same folder,
  and its writer creates the folder first when it is missing. A writer whose rename fails because
  the file is in use MAY retry, and MUST stop within 5 seconds, as for the keeper's JSON files.
  The reporter is a PowerShell script, whose .NET rename is the `MoveFileEx` fallback; its retry
  covers a keeper's read that holds the file open.
- **Read by**: a keeper's idle backstop check until #0432, and nothing else of agentspace's; from
  #0432, nothing of agentspace's. **The keeper never writes, creates or removes the folder or any
  file in it.**
- **Access rules: inherited.** **Removed by**: nothing in agentspace. A person MAY remove a copy;
  its project's turns then stop counting.

**The keeper's read rules, until #0432** (D130, pin P4):
- **A missing folder is no running turn, and not an error**: the threshold applies, 8 hours by default (D137; it was 2). An empty folder is the
  same.
- **The keeper lists the folder itself, not the folders under it, and reads every file whose name
  ends `.json`, compared without regard to case**, each opened sharing read, write and delete and
  read whole. A folder under it, and a file with any other name, a writer's `.tmp` file among
  them, is never read.
- **A copy is valid** when all of these hold, and only then:
  1. Its bytes are UTF-8 JSON, with or without one leading byte order mark (R4 of v1.0-T03:
     a verbatim copy keeps whatever its source has), and the
     document is an object.
  2. Its `milestones` member is an array, and each element of it is an object with a string
     `name`.
  3. Each element whose `name` matches `^v\d+\.\d+-T\d+$`, compared with case, which is a turn,
     has a `start` that is a string `YYYY-MM-DDTHH:MM:SS`, optionally a `.` and one to nine
     digits, then `Z`, naming a real time (RFC 3339 in UTC), and a `cap_hours` that is a JSON
     number greater than 0. A JSON number is always finite.
  Every other member, of the document or of an element, is never read: the keeper reads `name`,
  and for a turn `start` and `cap_hours`, alone. **An element that is not a turn**, a release
  milestone such as `v1.0` among them, **is never checked beyond its `name`**, and never counts.
- **A folder that cannot be listed** (a file at its path included), **and a copy that cannot be
  opened or read, or is not valid, fail the keeper's check** at its step 2, which then acts on
  nothing ([keeper.md, A check](keeper.md#a-check)). One bad copy fails the check whatever the
  other copies hold, since a turn in it might hold the deadline off.

### The keeper task's launcher

**`%USERPROFILE%\.agentspace\bin\agentspace-keeper-task.exe` is the no-window program the logon
task runs to start the keeper** (D30, D37; the task is [keeper.md#the-installed-task](keeper.md#the-installed-task)'s,
and the install folder and its programs are
[operator.md, Programs and install layout](operator.md#programs-and-install-layout)'s).
- **Written by:** an install, with the other programs, never by the keeper's installer and never
  into a checkout. An install MUST NOT overwrite it while the task runs it; operator.md's
  [install folder](operator.md#the-install-folder) says how a running program's file is replaced.
  **Read by:** Task Scheduler, which runs it. **Removed by:** nothing in agentspace. The keeper's
  `-Uninstall` leaves it, since it belongs to the install.
- **`AGENTSPACE_STATE_DIR` does not move it.** Access rules: inherited.
- Note on where this came from: the prototype's launcher is
  `%USERPROFILE%\.agentspace\BoardHolderLauncher.exe`, which its keeper install compiles there and
  its `-Uninstall` deletes. The rewrite's installer removes that file
  ([keeper.md, The installer](keeper.md#the-installer)).

## The guard's files

**The guard keeps `guard.log` and `guard.lock` beside the host registry**
(D56, D63). The guard is `agentspace-operator guard`
([operator.md, guard](operator.md#guard)): it stops each running host that no live lease explains,
and sends each running host its horizon. What it does, when, and why is operator.md's, and when
the keeper starts it is [keeper.md, Starting the guard](keeper.md#starting-the-guard)'s. This
section owns each file as a file: its path, format, bytes, share modes, writer, reader and
lifetime. **The facts the architect ruled on (pins P2 and P3, and the drafter's choices, pin P18)
are cited "architect, 2026-11-21, for v0.08-T01".**

- **Both are in `%USERPROFILE%\.agentspace`**, beside `hosts.json` and `hosts.lock`. **The guard
  creates the folder first if it is missing**, as every writer there does
  ([The home folder](#the-home-folder)).
- **`USERPROFILE` moves them, and `AGENTSPACE_STATE_DIR` does not** (D63 pins both beside
  `hosts.json`), as with `hosts.json` and its lock, since every state folder on the machine shares one set of hosts
  and so one guard ([What moves which files](#what-moves-which-files)).
- **Access rules for both: inherited.** The guard sets none.
- **The guard writes `boot-attention.json` and `boot-cursor` in the lease state folder.**
  These record [wait times and where to resume](#the-boot-disk-observation).
  The observation `boot-disk.json` stays in each host's folder.
- **No other file on the laptop records what the guard sent or when** (D57, as D63 changed it): the
  guard sends every running host its horizon at every run, so nothing has to remember what was
  sent last, and **no laptop file records the horizon sent to a host**, nor the time a host will
  stop, which each run works out again ([Live leases and the lease
  horizon](#live-leases-and-the-lease-horizon)).
- **The guard reads `hosts.json` and the lease state file, and never writes either**
  (D56; architect, 2026-11-21, for v0.08-T01, pin P18). Its first read takes neither lock
  ([Concurrency](#concurrency)). It reads the leases again under their lock before a stop
  (E1.20-T01-S11), a data disk end or a boot disk step (D268 J8). **A host it stops stays `ready` in the registry**, which records
  whether a host is made and never whether it runs (D45, D56).

### The guard's log

**`%USERPROFILE%\.agentspace\guard.log` records what the guard did to a host that needed
saying: a host it stopped, found unexplained, or failed to stop or to send its horizon** (D56,
D63). Which events write a line, and the exact text of each line, are operator.md's
([operator.md, guard](operator.md#guard)); this section gives the form that every line shares.
- **A line's form is provision.log's and the keeper's** (the dev lead's pin P2; architect, 2026-11-21,
  for v0.08-T01; [The provisioning run's log](#the-provisioning-runs-log),
  [keeper.md](keeper.md#log-lines)): a UTC time in the form `YYYY-MM-DDTHH:MM:SSZ` ([lease-api.md,
  Times](lease-api.md#times)), one space, `host=<host name>`, one space, then the event's text:

  ```
  <time> host=<host name> <text>
  ```

  - **`<host name>` is the [canonical host name](#a-hosts-platform-and-names)**.
    The original hosts keep their names. Every other host has
    `host=<project>.<os>-<arch>.<hostname>` (D259 H7).
  - **A line that is not about one host carries no `host=` field and no space for it**: it is
    `<time> <text>`. A failed AWS call, an expired AWS sign-in and the guard's own failure are such
    lines.
  - **`<time>` is the time the guard writes the line**, read from the clock for that line, not the
    run's start (architect, 2026-11-21, for v0.08-T01, pin P18).
- **Its bytes:** UTF-8 without a byte order mark, each line ending in one LF. **A line's text MUST
  NOT contain a carriage return or a line feed**; how a message's control characters are written
  is operator.md's ([operator.md, guard](operator.md#guard)).
- **Opened for append, sharing read, write and delete**, as the provisioning run's log is
  ([The provisioning run's log](#the-provisioning-runs-log)), so a reader never blocks the guard and a person's
  tool never blocks a rename or a delete. **A reader SHOULD share the same.** Each line is
  written whole, in one write at the end of the file, never found and then written as two steps.
- **It is created when the guard writes its first line**, if it is missing, after the folder
  (architect, 2026-11-21, for v0.08-T01, pin P18). A run with nothing to log creates nothing, and a missing file is a log
  with no lines.
- **Written by the guard alone**, whoever started it, the keeper or a person. **Read by people.**
  No program of agentspace reads it, not even `status -All`, which works out what it prints again
  from the registry, the lease state file and EC2 (D60).
- **Never rotated or removed by agentspace.** The rotation of
  [keeper.md, Rotation](keeper.md#the-holders-log) is `board-holder-ssh.log`'s alone and does not
  apply to this file: it grows only by one line for each event, and a person MAY delete or move
  it between runs.
- **It MUST NOT hold a secret**, nor a whole `aws` or `ssh` command line, nor the CA's comment
  ([The CA](#its-files); operator.md, Secrecy), as `provision.log` does not
  ([The provisioning run's log](#the-provisioning-runs-log)).
- **The guard's exit codes, and what a guard that cannot write a line does,** are operator.md's.

### The guard's lock

**`%USERPROFILE%\.agentspace\guard.lock` is held for the whole life of a guard run, so a held lock
means a guard is running** (D56, D63). It is held as
[the provisioning run's lock](#the-provisioning-runs-lock) is (the dev lead's pin P3; architect,
2026-11-21, for v0.08-T01):
- **Holding it means having the file open with no sharing**, for reading and writing, creating it
  if it is missing, after creating `%USERPROFILE%\.agentspace` if that is missing. **The file is
  never deleted, its content is empty and meaningless, and the handle MUST NOT be inheritable**,
  so no program the guard starts holds it. The operating system releases it however the run
  ends, so a killed guard leaves the lock free.
- **It is always taken without waiting**: one try, which either has it or finds it held.
  - **The guard takes it as its first step, before it reads any file or opens its log, and holds
    it until it exits.** It takes no other lock of this page to wait for.
  - **A guard that finds it held exits 0 at once and logs nothing** (D63): no line in
    [the log](#the-guards-log) and no other file written. It was started while another run was
    running, which is no error.
  - **The keeper tells whether a guard is running by trying it, and releases it at once if it
    got it**, as the driver tries a provisioning run's lock
    ([The provisioning run's lock](#the-provisioning-runs-lock)). **A try creates neither the file
    nor `%USERPROFILE%\.agentspace`, and a missing one is free**: no guard holds a lock that does
    not exist, and the guard creates the file when it takes it. When the keeper tries it, and what
    it logs, is keeper.md's
    ([guard.lock: tried, never held](keeper.md#guardlock-tried-never-held)).
  - **A failure to open it other than its being held**, such as access denied, or a folder at its
    path, is not a free lock: the guard treats it as a failure of its own and runs nothing, and
    stops no host, and the keeper starts no guard in that pass and logs that, as the dev lead's
    pin P3 puts it (architect, 2026-11-21, for v0.08-T01).
- **The keeper's try is a hint, not a promise** (architect, 2026-11-21, for v0.08-T01, pin P18):
  between the keeper's
  release and a started guard's own take, another guard, such as one a person runs by hand,
  can take the lock, and the started guard then finds it held and exits 0. **So two guards never
  run at once, and a second is harmless.**
- **`AGENTSPACE_STATE_DIR` does not move it** (D63 pins it beside `hosts.json`), so one guard runs at a time
  on the machine, whichever state folder started it.
- **Where it sits among the locks** is [The order of the locks](#the-order-of-the-locks): it is
  taken first and held throughout, and nothing waits for it.

## The start log

**`%USERPROFILE%\.agentspace\start.log` holds one line for every `ec2 start-instances` that a
program of agentspace asks for** (D171 G3, D172 K12; from E1.08-T02-S01, #0473). It exists to name
the program that started a host: before it, no log did, and a host found started with no lease
could not be traced to the program that started it. The guard starts nothing, and writes nothing
here. RFC 2119 keywords, and the capitals are load-bearing, as in the rest of this page.

- **Its line's form is the guard's log's**, a UTC time in the form `YYYY-MM-DDTHH:MM:SSZ`
  ([lease-api.md, Times](lease-api.md#times)), one space, `host=<host name>`, then the event's
  fields, each after one space:

  ```
  <time> host=<host name> start asked program=<program> alias=<alias> nested=<nested> above=<names>
  ```

  - **`<time>` is read from the clock for that line**, when the line is written, as the guard's is.
  - **`<host name>` is the same as in [the guard log](#the-guards-log)** (D259 H7).
  - **`start asked` is two words, fixed.** A line says that a start was asked for, never that it
    succeeded: **it is written right before the call**, so a program killed during the call, and a
    call that fails, still leave their line. The line MUST NOT be read as proof that the host
    started.
  - **`program=` is the program that made the call**: `agentspace-operator` or
    `agentspace-ssh-proxy`. The ProxyCommand always says `agentspace-ssh-proxy`, though the start
    itself runs in the operator's crates.
  - **`alias=` is the kind of the alias the connection came through**, never the alias: `host` for
    an `agentspace-host.` alias, `lease` for any other alias the ProxyCommand was given (a lease's
    own alias, and a project's stable alias, which the ProxyCommand is given as its lease's), and `-`
    for the operator, always: the alias `up -Alias` names is the token push's, not the start's.
  - **`nested=` is `yes` when `AGENTSPACE_NESTED` was set and not empty** as the program started,
    and `no` otherwise ([operator.md, Environment variables](operator.md#environment-variables)).
  - **`above=` is the last field, so a name MAY hold a space.** It names the processes above the
    program, from the program's own parent upward, each by its image file name alone (`pwsh.exe`),
    joined by `<` with no space, at most 12. **A `?` alone as the last name** is a parent that is
    running and could not be shown to be the parent, and **`-`** is no parent read at all; both are
    below. **No path, command line, lease ID or alias is written.** A control character or a `<` in a
    name is written as `?` in its place.
- **How far up the names go.** A parent is taken only when its creation time was read and is
  strictly before its child's, since Windows reuses a process ID, and a parent ID that now names a
  newer process is not the parent. The first process that is not taken ends the list, and so does
  process ID 0.
  - **A parent that is running, and whose creation time this user may not read, is written as `?`,
    the last name**: `above=?` when it is the first, and `above=pwsh.exe<?` after one. Its image name
    MUST NOT be written, since it was not shown to be the parent. **`?` most often means a run that
    WMI or Task Scheduler started**, whose parent is a service's process.
  - **A parent that has exited, or whose process ID a younger process has now, is not written**: the
    list ends at the name before it, and is `-` when there is none. The field is `-` as well when the
    running processes, or the program's own creation time, cannot be read.
  - **Off Windows no names are read, and the field is `-`.**
- **Its bytes:** UTF-8 without a byte order mark, each line ending in one LF, no line holding a
  carriage return.
- **Opened for append for each line, sharing read, write and delete**, as the guard's log is, so a
  reader never blocks a program and a person's tool never blocks a rename or a delete. **A reader
  SHOULD share the same.** Each line is written whole, in one write at the end of the file.
- **It is created when the first line is written**, if it is missing, after the folder
  ([The home folder](#the-home-folder)). **A line that cannot be written is tried up to 5 times,
  50 ms apart, and then dropped, in silence**: no message, no change to the exit code, and the
  start goes on, about 200 ms later. A folder at the file's path is such a case.
- **`USERPROFILE` moves it, and `AGENTSPACE_STATE_DIR` does not** (D172 K12), as with the guard's
  log ([What moves which files](#what-moves-which-files)).
- **Written by** the ProxyCommand when it starts a stopped host, and by `agentspace-operator` in
  `up`, `sync`, `bootstrap` and a provisioning run, whether a person's or the driver's: step 5's
  start, a quick start's start ([operator.md, The quick start](operator.md#the-quick-start)), and
  the start of `sync` and `bootstrap`. **`deploy -Host` ends in a `sync`, so a `deploy` of a stopped
  host leaves a line when that `sync` starts it.** **A quick start that fails after its start leaves its line, and
  the full run after it leaves another if it finds the host stopped.**
- **Read by people**: no program of agentspace reads it, not the keeper, the guard or `status -All`.
- **Never rotated or removed by agentspace**, and a person MAY delete or move it between starts. It
  grows by one line for each start.
- **It MUST NOT hold a secret**, a whole `aws` or `ssh` command line, or the CA's comment, as the
  guard's log does not.
- **When a line is written, and when none is.** One line is written right before each `ec2
  start-instances`, after the start gate has allowed the start ([operator.md, A host starts only
  for a live lease](operator.md#a-host-starts-only-for-a-live-lease)). **A `stopping` host gets its
  one line after the wait for `stopped`**, since the call comes after it. **No line is written
  for** a running or pending host, which is not started; for a start the gate refuses (no live
  lease, `AGENTSPACE_NO_START` set, lease records that cannot be read), whether before or after the
  wait for `stopped`; for an `up` that a held `provision.lock` refuses; or for **a start that
  CloudFormation makes**, a new stack's or a resize's, which is no `ec2 start-instances` call of
  agentspace's: `provision.log` holds it ([The provisioning run's
  log](#the-provisioning-runs-log)).
- **What it does not show.** It records the starts asked for from the release that adds it on, and
  MUST NOT be read to say what started any host before it, since a host started earlier left no
  line. A line names the processes above a program as they were when it was written, and not what
  they did.
- **Where it sits among the locks:** it has none ([What nothing locks](#what-nothing-locks)).

## Files agentspace reads and never writes

**These belong to the user, to ssh, to the AWS CLI, to localswim or, from #0297, to Claude
Code.** The project list was among them until v1.13, when agentspace began to write it
([The project list](#the-project-list)). agentspace reads them, or
starts a program that reads them, and MUST NOT write,
move or delete them. Their formats are their owners', and this page names only what agentspace
relies on. This settles [operator.md Q8](operator.md#open-questions): docs/state.md lists them,
and owns none of their formats.

| Path | Owner | Read by | What agentspace relies on |
|---|---|---|---|
| `%USERPROFILE%\.ssh\config`, outside the `Include` line | The user | `ssh` | Nothing: the user's own entries, which no agentspace program uses from v1.0-T05 ([operator.md](operator.md#the-agentspace-ssh-entry); D128) |
| `%USERPROFILE%\.agentspace\known_hosts` | `ssh`; `retire`, for its marks | `ssh` | Every host's key under `agentspace-host.<project>`, from v0.12 `agentspace-host.<host name>` ([Agentspace's host keys](#agentspaces-host-keys)) |
| `%USERPROFILE%\.ssh\id_ed25519` | The user | `ssh`, given it by a person ([operator.md, ca](operator.md#ca)) | Logging in to a host as the user, not as a lease, to recover it after the CA is replaced |
| `%USERPROFILE%\.ssh\id_ed25519.pub` | The user | The operator's `deploy` | One line, the user's public key, trimmed ([operator.md](operator.md#deploy)) |
| `%USERPROFILE%\.claude\CLAUDE.md` | The user | The operator's `sync`, and `provision` through it | Copied to each host as it is ([operator.md](operator.md#sync); D50) |
| `%USERPROFILE%\.claude\projects\`, every `*.jsonl` under it | Claude Code, which writes its sessions' transcripts there | The keeper's idle backstop, from #0297 (D130) until #0432, which reads it no more (D153 F13; D156 T10) | Until #0432, each file's last write time, and its complete lines: a line holding the bytes `"origin":{"kind":"human"}` is Terry's input, timed by the latest `"timestamp"` in it ([keeper.md, Terry's input](keeper.md#terrys-input)). The keeper opens a file sharing read, write and delete, reads only those written within its window, and never writes, creates or removes anything here. The format is Claude Code's internal one, not a published one (pin P1's risk) |
| `%USERPROFILE%\.aws\` | The user, through the AWS CLI | The AWS CLI that the operator and the ProxyCommand run | The AWS sign-in. From v1.13 agentspace's programs read in it themselves whether `config` holds the header of the `agentspace-run-command` profile, right before each `ssm send-command` ([operator.md, The Run Command profile](operator.md#the-run-command-profile); D195 R3), and from v1.16 the operator whether it holds the `agentspace-stacks` profile's, right before each `cloudformation deploy` and `cloudformation delete-stack` and, from v1.20, `cloudformation continue-update-rollback` ([operator.md, The stacks profile](operator.md#the-stacks-profile); D215 S2). They write nothing in it, and nothing they read there is printed, logged or stored. The AWS CLI finds it through `USERPROFILE`, so moving that variable loses the sign-in ([What moves which files](#what-moves-which-files)) |
| `%LOCALAPPDATA%\localswim-v2\service.json`, the receipt | localswim: its launcher, `scripts/Start-Localswim.ps1`, which a logon task runs at sign-in, writes the receipt after a cold start (#0194; localswim PR #14) (localswim's `docs/windows-operations.md`, "The receipt") | The operator's token push, in `up` and `sync` | Its `base` and `credential_directory` members. The format is localswim's, and what the push checks in it is [operator.md, The receipt](operator.md#the-receipt)'s |
| `bot.json` in the folder the receipt's `credential_directory` names | localswim: `New-LocalswimCredentialFolder`, in its `scripts/LocalswimCredential.ps1`, makes it beside the Human credential, `human.json`, at each cold start (localswim's `docs/windows-operations.md`, "The credential files") | The token push, after the receipt | The Bot token in its `token_dpapi_hex` member. The format is localswim's, and what the push checks in it is [operator.md, The Bot credential](operator.md#the-bot-credential)'s |

**The two localswim files are the only ones agentspace reads under `%LOCALAPPDATA%`**, and they are
localswim's own state, not agentspace's, so D21 does not move them. `LOCALAPPDATA` alone moves them
([What moves which files](#what-moves-which-files)). Their formats, as far as agentspace relies on
them, are operator.md's ([What the laptop reads](operator.md#what-the-laptop-reads)), because
localswim's own documentation does not state them in full. **Inside the Claude app, a read at that
path can be served from the app's package cache rather than the real file (D21)**, so what a
process inside the app finds there proves nothing about the real files.

## Files in the checkout

**Status (E0.06-T06-S01, 2026-11-20): the prototype was removed from the repository, so the
prototype's column and its notes below are history.** The rewrite's rules bind, as they did before.

**The rewrite keeps nothing in a checkout: no program of agentspace reads or writes one at run
time** (D37; [operator.md, What the prototype took from its checkout](operator.md#what-the-prototype-took-from-its-checkout)).
The prototype's operator keeps three files in the checkout it runs from, and the prototype's
programs read the stack's template, the box's files and the state schemas from there too. This
section gives each file's place in the rewrite, all under `%USERPROFILE%\.agentspace`, and its
format. None is committed.
- **Only the instance-ID cache was state, and D21 requires it under `%USERPROFILE%\.agentspace`**
  (architect, 2026-11-18, which settles [Q1](#open-questions)); the prototype keeps it in the
  checkout, and [Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)
  lists that. **v0.07 retires the cache into the host registry's `instance_id`** (D45; below).
- **D21 lets build output stay in a checkout, and the rewrite still keeps none there**, since a
  compiled operator has no checkout to find. The operator's folder holds what it writes out for
  the programs it starts.

| Path | The prototype's | Format | Written by | Read by | Removed |
|---|---|---|---|---|---|
| `%USERPROFILE%\.agentspace\instance-id.json` | `<checkout>\.instance-id`, the ID alone in ASCII | Retired by v0.07 (D45); v0.06's JSON, below | Nothing, from v0.07 | Nothing, from v0.07; a host's instance ID is its record's `instance_id` ([The instance ID](#the-instance-id)) | Never by agentspace; a person MAY delete it |
| `%USERPROFILE%\.agentspace\stack-parameters.json` | `<checkout>\infra\local.parameters`, `KEY=VALUE` lines | JSON; see below | A person | `deploy -Host` and `provision` when they create a host's stack, for `SubnetId` and `VpcId` alone; its `InstanceType` no program reads from v0.09 (D67, D71) | Never |
| `%USERPROFILE%\.agentspace\operator\<hex>\agentspace.yaml` | None: `deploy` names `<checkout>\infra\agentspace.yaml` | The stack's template, the bytes the operator carries, built from the repository's `infra\agentspace.yaml` | `deploy`, or `provision`'s deploy step, just before the call that reads it | The AWS CLI's `cloudformation deploy` | With its command's folder |
| `%USERPROFILE%\.agentspace\operator\<hex>\system\` | None: `sync` copies `<checkout>\box\system\` | The box's system files, as the operator carries them, built from the repository's `box\system` | `sync`, or `provision`'s sync step, just before the copy | `scp`, which copies the folder to the host | With its command's folder |
| `%USERPROFILE%\.agentspace\operator\<hex>\localswim-linux-arm64`, and from v0.12 `localswim-<os>-<arch>` for a host of another platform, with `.exe` for `windows/amd64` | `<checkout>\.build\localswim-linux-arm64` | The localswim CLI built for today's box, and so for every host until v0.12, since each is from the one template; from v0.12 built for each host's own platform, its `GOOS` and `GOARCH` (D94), and named with that platform written `<os>-<arch>` ([A host's platform and names](#a-hosts-platform-and-names)), built once per platform among the hosts a command acts on (architect, 2026-11-26, for v0.12-T01, pin P40) | `sync`'s build, or `provision`'s | `scp` | With its command's folder |
| `%USERPROFILE%\.agentspace\operator\<hex>\bootstrap.sh` | None: a person ran `<checkout>\box\bootstrap.sh` on the box by hand | The bootstrap, the bytes the operator carries, built from the repository's `box\bootstrap.sh` (D46) | `bootstrap` and `provision`, just before the copy, when the operator sends the script as a file (operator.md's choice; architect, 2026-11-20, for v0.07-T01) | `scp` | With its command's folder |

- **What a command sends a `windows/amd64` host from its folder**, the Windows host agent of
  `box\windows\` and its bootstrap (D96), is named in operator.md's Windows hosts, which
  E0.12-T02-S04 writes, and this table gains those rows with it; every rule below binds them.
- **The operator's folder, `%USERPROFILE%\.agentspace\operator`, holds one folder per operator
  command that sends a file, `operator\<hex>\`** (architect, 2026-11-20, for v0.07-T01), where
  `<hex>` is new for each command. A command creates the operator's folder if it is missing,
  creates its own folder in it, writes there only what it sends, and removes its own folder, with
  everything in it, as it ends, whether or not it succeeded. **So a detached provisioning run and a
  person's command never share a folder**, and no command empties or replaces a file another
  command is sending.
- **A folder in `operator\` older than 24 hours, left by a killed command, is removed by the next
  operator command that finds it** (architect, 2026-11-20, for v0.07-T01). Its age is counted
  from its creation time, and only a folder whose name is 32 lowercase hex digits is removed this
  way; any other file or folder there is left alone (architect, 2026-11-20, for v0.07-T01).
- **`AGENTSPACE_STATE_DIR` does not move the operator's folder or the stack parameters file**
  ([What moves which files](#what-moves-which-files)). Access rules: inherited.
- **Nothing reads the files in a command's folder but the programs that command starts**, at the
  step that wrote them. Each command writes its own files fresh, so the box and the stack are
  changed only through the repository and a new build.

- **The instance-ID cache, `%USERPROFILE%\.agentspace\instance-id.json`, is retired by v0.07
  (D45).** A host's instance ID is cached in its host registry record's `instance_id` instead
  ([The instance ID](#the-instance-id)).
  - **From v0.07 no program of agentspace reads, writes, checks for or removes the file**, nor its
    temporary files, and nothing migrates from it: a record with no instance ID has it read from
    its stack again, as a missing cache had.
  - **A laptop's old copy is left alone**, whatever it holds: it is never read as the box's
    instance ID, never rebuilt and never deleted by agentspace. A person MAY delete it.
  - **What the file was, as history (D40, architect, 2026-11-19, for v0.06):**
    `{"version":0,"instance_id":"<id>"}`, UTF-8 with no byte order mark, compact JSON with no line
    ending, replaced atomically through `instance-id.json.<hex>.tmp`, with its schema in
    [`schemas/state/instance-id.state.schema.json`](../schemas/state/instance-id.state.schema.json).
    Its name was this page's choice ([Q14](#open-questions)). The rewrite never read the
    prototype's caches, `<checkout>\.instance-id` or a plain `instance-id` under
    `%USERPROFILE%\.agentspace`, and v0.07's programs read none of the three.
- **The stack parameters file, `stack-parameters.json`, holds the account's stack parameters, so it
  MUST NOT be committed** (D40, architect, 2026-11-19, for v0.06; the prototype's is
  `<checkout>\infra\local.parameters`).
  - **Its form is `{"version":0,"parameters":{"<Name>":"<value>", ...}}`**, with its schema in
    [`schemas/state/stack-parameters.state.schema.json`](../schemas/state/stack-parameters.state.schema.json),
    carried inside the operator. Each member of `parameters` is passed to CloudFormation as it is,
    and every value is a string, a `Number` parameter's included, as CloudFormation takes it. The
    repository's `infra\stack-parameters.example.json`, which is committed, shows the form.
  - **A person writes it, so a reader MUST accept a UTF-8 byte order mark, and whitespace and line
    endings that JSON allows.** agentspace never writes it.
  - **A file that cannot be parsed, or does not match the schema, fails `deploy` before it calls
    AWS**, with the message operator.md gives ([deploy](operator.md#deploy)). Nothing is skipped
    silently, unlike the prototype's lines, where any line not of the form `<Name>=<value>` is
    skipped.
  - **A file that names `ImageId` is not valid**, as one that names `SshPublicKey`, `HostName`,
    `CaPublicKey`, `HostOs` or, from v1.19, `SharedInstanceProfile` or `SharedSecurityGroup` is not, though its schema does not forbid it: `deploy` sets
    `ImageId` itself when it creates a stack, from the platform's public parameter, and it MUST
    NOT be set from anywhere else: an `ImageId` reaching a live stack replaces the instance and
    destroys its disk. The check is operator.md's, step 2 of
    [deploy](operator.md#deploy), with its exact message (dev lead, 2026-11-28, for v1.0-T00,
    pin L4).
  - **The rewrite MUST NOT read `infra\local.parameters`.** Moving its values into
    `stack-parameters.json` is a one-time step of v0.06's cutover, and no agentspace program
    converts it.
  - **One file serves every host, and from v0.09 no host is sized by it** (architect, 2026-11-20,
    for v0.07-T01; D55, D67, D71, D128). Whose values the file supplies, and when:
    - **When `deploy -Host <project>`, or `provision`'s deploy step, creates a host's stack**, the
      file supplies `SubnetId` and `VpcId` alone. Every other parameter in it, `InstanceType`
      among them, is not used for that stack; the others are the template's defaults, or the
      values operator.md gives (`SshPublicKey`, `HostName`, `CaPublicKey`, `ImageId`). From v0.12 this holds
      for a host of every platform, and the image a host is deployed with, `linux/arm64`'s from v1.0-T00 too (pin L2), is
      its platform's (D94), operator.md's to pass on a new stack only, never a value from this
      file; a stack's image is set when the stack is created and never changed by a later
      `deploy` (architect, 2026-11-26, for v0.12-T01, pin P43).
    - **For a host's stack that exists**, `deploy -Host <project>` and `provision`'s deploy step
      pass every parameter's previous value, and read nothing from the file.
    - **A host's size changes only through its stack** (D39, D40, D67): through
      `deploy -Host <project> -InstanceType <type>`, for every host, and through a
      provisioning run's deploy step, which passes the type its project's `pending` leases need ([The instance type](#the-instance-type)). The command lines are
      [operator.md](operator.md#deploy)'s; this page says only whose values the file supplies.
  - **The file's `InstanceType` is not passed and not read** (D67, D71; pin P6). No program of
    agentspace passes it, or uses its value, for any host, so a host's next plain `deploy` cannot
    put back a size a lease set. A file that holds it is left as it is, the member included:
    agentspace never writes the file, and the member is ignored. The file is still checked against
    its schema as a whole before `deploy` calls AWS (above), and the schema's constraints do not
    change, so the member still MUST be of its form; only the schema's description says it is
    ignored (architect, 2026-11-23, for v0.09-T01, pin P16). README and
    [operator.md](operator.md#deploy) say it is ignored (D67).

## Project tooling

**These files are written under `%USERPROFILE%\.agentspace` by the project's own scripts, not by
agentspace, but for `swimcoach-last.json`, `requests.log` and `version-watch.log`, which are written in
the keeper's state folder**
([keeper.md](keeper.md), "State folder": `AGENTSPACE_STATE_DIR` when it is set and not empty, else
`%USERPROFILE%\.agentspace`). They are not part of the product, and the rewrite MUST NOT make them.

| Path | Written and read by | Format | Removed |
|---|---|---|---|
| `%USERPROFILE%\.agentspace\watchdog\<lead>.last-status` | The architect's watchdog (D22) | A UTC time, ISO 8601 with seven fraction digits and `Z`, no line ending; the file's modification time is the timer | Never |
| `<state folder>\swimcoach-last.json`: `%USERPROFILE%\.agentspace\swimcoach-last.json` unless `AGENTSPACE_STATE_DIR` is set and not empty (from #0326: D134, P8 as the architect changed it for #0326) | The milestone reporter (AGENTS.md) | One JSON object per milestone name, with `active`, `polled`, `at`, `lanes` and, from #0326, `start`: the milestone's `start` as `milestones.json`'s exact text, which `active` counts from. A pass that reads another `start` MUST set `active` to 0 and record the new one; an entry with no `start` keeps its `active` and records the one read (D134, pins P5 to P7) | Never |
| `<state folder>\version-watch.log` | The keeper's daily [version watch](handoff-v1.0-keeper.md#when-a-new-powershell-is-ready) (D255 H11, #0701) | UTF-8 text, one line per announced tool name and target version, `PowerShell D254` for the policy warning, and `Checked <UTC timestamp>` in ISO 8601 for each completed check. The watch uses the last check to resume its daily wait | Never |
| `<state folder>\requests.log`: `%USERPROFILE%\.agentspace\requests.log` unless `AGENTSPACE_STATE_DIR` is set and not empty | The request watch, `scripts\watch-requests.ps1` (D197 K5; #0527), which alone writes it; the keeper reads it | JSON lines, UTF-8. A record for each message read from the queue, `{"v":1,"received":<UTC time>,"key":<key>,"form":"request" or "other","body":<the message, whole>}`, and a mark once its line was printed, `{"v":1,"printed":<key>}`. `<key>` is `<id>:<SHA-256 of the body>` for a request and `other:<SQS MessageId>` for anything else. A line that cannot be read is skipped | Never |
| `%USERPROFILE%\.agentspace\tmp-test-lease-alias-<time>\` | The prototype's alias test, which was removed by E0.06-T06-S01 (2026-11-20) | A throwaway folder | By the test, at its end. A folder a killed run left is removed by hand |

**The prototype's own checks also created real lease folders under
`%USERPROFILE%\.agentspace\leases`, signed with the real CA, and deleted exactly those (history:
the checks were removed by E0.06-T06-S01, 2026-11-20).** Every
other check works under `%TEMP%`, through `AGENTSPACE_STATE_DIR` and `AGENTSPACE_SSH_DIR`. A
conformance check MUST instead set `USERPROFILE` ([What moves which files](#what-moves-which-files)),
and MUST NOT touch the real profile (D34).

## Concurrency

### The lease state lock

**`<state folder>\leases.lock` serializes every change to the lease state file, and with it every
change to a lease's credential and alias, and from v1.0-T00 every write of a project's stable alias
by commands that share the state folder** ([A project's stable alias](#a-projects-stable-alias);
D118, P4). `create`, `renew` and `release` take it before they read the state file, and hold it
until the file is written, so the driver's work on the lease folder, the `Include` line and the
alias file all happens under it, and each holds it on until its write of the stable alias is done.
That write takes no lock of its own and waits for none, so the order of the locks does not change
([The order of the locks](#the-order-of-the-locks)). Each first creates
`<state folder>` if it is missing, then opens the lock in it. **A provisioning run's
`place_pending` takes it the same way, once for each lease it places**, waits for it as a lease
command does, and holds it from before it re-reads the state file for that lease until after it
has written that lease's record, so no hold spans several placements (architect, 2026-11-20, for v0.07-T01;
[driver.md](driver.md#place_pending)). **From v0.09 a provisioning run's deploy step takes it
too, once**, waiting for it as a lease command does, and holds it from before it removes the
record's `instance_type` until it has read the state file and decided its type, then releases it
before any call to AWS; it never writes the state file under it ([The instance
type](#the-instance-type); architect, 2026-11-23, for v0.09-T01, pin P26;
[driver.md, A resizing run](driver.md#a-resizing-run)). Every rule below applies to it as to a
lease command: the 30 seconds, the failure that is not "held" failing at once, and the way the
lock is held. **Its failures are the deploy step's**: a lock not taken within its 30 seconds, or
one that cannot be opened, fails the step before any call to AWS and before any write, with the
messages [operator.md, provision](operator.md#provision) gives in its step 4.1, and the leases
stay `pending`.

- **Holding the lock means having `leases.lock` open with no sharing**: on Windows, share mode 0
  (`FileShare.None`), for reading and writing, creating the file if it is missing. **Every
  implementation on the same machine MUST lock this way**, so that the prototype and the rewrite
  exclude each other (#0054). A byte-range lock, or a lock file whose existence is the lock, would
  not exclude the other.
- **The file is never deleted, and its content is empty and meaningless.** The operating system
  releases the lock when the handle closes, however the process ends, so a crashed command never
  leaves the lock held.
- **A command that cannot open it because another process holds it MUST keep trying until 30
  seconds have passed, and MUST NOT wait longer** (architect ruling, 2026-11-18). The prototype
  tries again about every 50 milliseconds, and a rewrite MAY pick its own interval. What a command
  does when the time runs out is [lease-api.md's](lease-api.md#concurrency-and-atomicity) to say.
- **Only a failure because the file is held is tried again** (on Windows, a sharing or lock
  violation). **Any other failure to open it, such as access denied, or a folder at its path, MUST
  fail the command at once with `internal`**, in agentspace's own words that the lease records
  could not be locked, and change nothing; it is never reported as busy. The prototype also fails
  at once on access denied and on a folder at the path, with its runtime's own text, which is not
  behavior to copy (#0041, point 1).
- **`create` holds it through the whole of issuing**, the CA check and signing included, which
  makes a concurrent `renew` or `release` wait ([lease-api.md Q11](lease-api.md#open-questions)).
- **From v0.12-T06 `agentspace-operator retire` takes it too, once** (D104; architect,
  2026-11-28, for v0.12-T06, pins P3 and P16), waiting for it as a lease command does, and holds
  it from before it reads the state file
  until it has decided that no live lease of its host's project on its platform exists and, under
  [the host registry lock](#the-host-registry-lock) taken within it, removed the host's record's
  `instance_type`; it releases it before any call to AWS, and never writes the state file under it
  ([operator.md, retire](operator.md#retire), steps 4 and 5). Its failures are `provision`'s deploy
  step's messages for this lock, and change no file. A state file that is missing, cannot be read
  or is not valid refuses `retire` as it refuses the guard, never read as no leases (pin P19).
  **`retire` MUST check that the state file exists before it takes this lock, without the lock**,
  and refuse a missing file then, so that the refusal leaves no `leases.lock` and no state folder
  behind; **it MUST read the file again under the lock**, and refuse there too a file that has
  vanished since (architect, 2026-11-28, for v0.12-T06, pin P24).
- **`get` and `list` MUST NOT take it, and the keeper, the ProxyCommand and
  `status -All` MUST NOT take it either** (`status -All` from v0.08; architect,
  2026-11-21, for v0.08-T01, pin P18).
- **From v1.20 the guard takes it right before it stops a host** (E1.20-T01-S11; [operator.md, guard](operator.md#guard),
  step 6), and at no other time: for one read of the lease state file and the host registry, let go before any call to
  AWS. It waits for it as every program does, and a run that does not get it stops nothing.

### The project copy lock

From v1.24 (D261 G9, #0733), `copy make` and `copy delete` MUST hold `copies-<project>.lock` in the state folder
from the count or lookup through the snapshot request. The name MUST use the normalized project. A make checks the source
again after the cache flush and waits for the copy to be listed, even while pending. The copy lock uses the host registry lock's file sharing and 30-second wait.
Only the local limit check takes `hosts.lock`. No AWS call or cache flush MAY hold it. A list takes neither lock.
The lock file stays in place. The operating system releases the lock when the handle closes.

### The host registry lock

**`%USERPROFILE%\.agentspace\hosts.lock` serializes every change to [the host
registry](#the-host-registry)** (D45, D55), **and from v1.13 every change that `agentspace project
create` makes to [the project list](#the-project-list)** (D191 P2), and follows every rule of
[the lease state lock](#the-lease-state-lock) (architect, 2026-11-20, for v0.07-T01, the dev
lead's pin P10):
- **Holding it means having `hosts.lock` open with no sharing**, for reading and writing,
  creating it if it is missing, after creating `%USERPROFILE%\.agentspace` if that is missing.
  The file is never deleted, its content is empty and meaningless, and the handle MUST NOT be
  inheritable.
- **A taker that cannot open it because another process holds it keeps trying for up to 30
  seconds, and MUST NOT wait longer.** Any other failure to open it fails the taker at once, and is
  never reported as busy.
- **`get`'s `check_pending` tries it without waiting**, once, and starts nothing when it is held,
  so `get` never waits for it (architect, 2026-11-20, for v0.07-T01); the rest of what it does is
  [driver.md](driver.md#check_pending)'s.
- **Every writer of `hosts.json` holds it from before it reads the file until after the rename**,
  and holds it for no longer than its decision and its write take: never while a provisioning run
  runs, and never across a call to AWS. While it holds it, it waits for no other lock. A reader
  of the project list for a project with no host reads it under this lock too, and from v1.13
  `agentspace project create` holds it from before it reads that list until after its rename
  ([The project list](#the-project-list)); and a command that makes a host's operator key makes it
  under this lock ([The operator's key and certificate](#the-operators-key-and-certificate)).
- **The keeper, the guard and `status -All` MUST NOT take it, and the ProxyCommand takes it only
  to write a missing `instance_id`** ([The instance ID](#the-instance-id); the guard and
  `status -All` from v0.08, architect, 2026-11-21, for v0.08-T01, pin P18). Each reads
  `hosts.json` without it, seeing the file as it was before or after a change
  ([Replacing a file](#replacing-a-file)).
- **From v1.13 the project check MUST NOT take it** ([driver.md, check_project](driver.md#check_project);
  architect, 2026-12-23, for v1.13-T01, pin N1): the first thing a `create` of a lease asks reads
  `hosts.json`, and the project list, without it, and the same `create` reads them again under it when it
  places the lease.
- **`list`, `renew` and `release` never take it.**
- **Every state folder shares it**: it is not moved by `AGENTSPACE_STATE_DIR`.

### The order of the locks

**Three of agentspace's locks can be held together, and are waited for only in this order:
[the provisioning run's lock](#the-provisioning-runs-lock), then [the lease state
lock](#the-lease-state-lock), then [the host registry lock](#the-host-registry-lock)**
(architect, 2026-11-20, for v0.07-T01, the dev lead's pin P10). A program that holds a later one
MUST NOT wait for an earlier one, so no two programs wait for each other.
- **A try without waiting is outside the order**, and cannot deadlock: the driver, holding the
  lease state lock and the host registry lock in `create`, MAY try a host's provisioning run's lock
  and releases it at once, only to decide whether a run is due, and from v0.09 tries no lock to
  decide a lease on a `ready` host (architect, 2026-11-23, for v0.09-T01, pin P26;
  [driver.md, Lock order](driver.md#lock-order)); and `get`'s `check_pending` tries the host
  registry lock without waiting.
- **A provisioning run ends in this order:** holding its own lock throughout, it takes the host
  registry lock alone to record `ready` and the instance ID, and releases it; then `place_pending`
  takes the host registry lock alone for one read of the project's record, and releases it before
  it takes any other lock ([driver.md, place_pending](driver.md#place_pending); architect,
  2026-11-24, for v0.10-T01, pin P23), then takes the lease state lock once for each lease it
  places or answers, releasing it after each; then, from v0.10, a run that succeeded takes the host
  registry lock alone to record `last_success_at`, and releases it
  ([The last success](#the-last-success); pin P23); then the run releases its own lock. It never
  holds the host registry lock while it waits for the lease state lock.
- **A person's `deploy` holds the provisioning run's lock first, then the host registry lock only
  for its record writes** (D71; [The instance type](#the-instance-type); architect, 2026-11-23,
  for v0.09-T01, pins P11 and P34). It takes its host's `provision.lock` without waiting, before
  any call to AWS, and holds it for its whole life, its `sync` step included, as a run holds its
  own ([The provisioning run's lock](#the-provisioning-runs-lock)). Within it, it records
  `instance_type` and the instance ID under the host registry lock alone, taking it for each
  removal and again for the write, and holds it across no call to AWS; its `sync` step takes the
  host registry lock the same way, for its own writes. It never takes the lease state lock. So
  it takes its locks in the order, and never waits for `provision.lock`, which it only tries.
  **From v1.06 it takes the host registry lock before `cloudformation deploy` only when it passes
  a type, or when the record it has already read holds `full_run_at` or `fingerprint`** (D162 R1;
  pin P30), for one write that removes them; with no type and neither member, its first wait on
  the host registry lock is its read-back's, after `cloudformation deploy`, as before v1.06.
- **From v0.09 a provisioning run's deploy step takes the lease state lock, then the host registry
  lock, in this order**, holding its own lock throughout (architect, 2026-11-23, for v0.09-T01, pin
  P26, which replaces pin P13's read of the lease state file without the lock; [driver.md, Lock
  order](driver.md#lock-order); [driver.md, A resizing run](driver.md#a-resizing-run)). Under both
  it removes the record's `instance_type` and writes the registry; it releases the host registry
  lock; it reads the lease state file under the lease state lock still held and decides its type;
  and it releases the lease state lock before any call to AWS. Its write of the type after the
  deploy is under the host registry lock alone, as its write of the instance ID is, and it holds
  no lock of this page's but its own during the calls to AWS. **So a run, from v0.09, takes its
  locks in this order:** its own for its life; the host registry lock alone to record its start;
  at its deploy step, the lease state lock, then the host registry lock within it, released before
  the read, then the lease state lock alone for the read; none during the deploy and its read-back;
  the host registry lock alone to record the type and the instance ID, and again to record `ready`;
  from v1.15, on a host with a GPU one of whose parts does not work, the lease state lock alone, for one read of
  the leases before each install and before the restart, and once for each lease the setup then refuses or places
  (#0550, D206 N3; [operator.md, The GPU setup](operator.md#the-gpu-setup)), each hold released before the next call to
  AWS; then `place_pending`'s, as above; and from v0.10 the host registry lock alone once more, to record
  its success when it succeeded (pin P23). Besides its own, it holds at most two of these locks at a time,
  and both only at its deploy step's start, taken in the order, so the order is kept.
- **From v1.06 a provisioning run on a record that was `ready` at its step 3 and holds a
  fingerprint takes the lease state lock alone for its quick start's choice** (D162 Q4;
  [operator.md, provision](operator.md#provision)): holding its own lock, after step 3 and before
  step 4, it takes the lease state lock, reads the registry, which takes no lock, and the lease
  state file under it, and releases it before any call to AWS. It MUST NOT wait for the host
  registry lock while it holds it. A quick start then takes the host registry lock alone to record
  `ready`, then `place_pending`'s locks, then the host registry lock alone to record its success,
  as a run ends; a run that goes on in full takes its step 4's locks after that release, as above.
  **From v1.19 a run that only changes the host's size** (D244 B4) takes its step 4's locks as above, then, after its
  deploy's record of the type, the host registry lock alone once more, to put the full run's two members back, and then a
  quick start's.
  A record that was not `ready`, or holds no fingerprint, is read for no choice, and no lock is
  taken for one.
- **From v0.12-T06 `retire` takes all three, in the order** (D104; [operator.md,
  retire](operator.md#retire)): the host's `provision.lock` first, held for its whole life, and from
  v1.20 waited for, up to 60 seconds, while it holds no other lock, so the order holds (D252 A11,
  #0682); then the lease state lock, waited for, and within it the host registry lock, waited
  for, for one write that removes the record's `instance_type`, both released before any call to
  AWS; and once the stack is gone, the host registry lock alone, for the write that removes the
  record. It holds no lock of this page's but `provision.lock` during its calls to AWS and its
  `ssh-keygen`. For a host with no record it takes `provision.lock` alone, when the host's folder
  exists.
- **From v1.05 `down -Unleased` takes two of the three, in the order** (D158 U4; [operator.md,
  down](operator.md#down)): the host's `provision.lock` first, tried for up to a second from v1.20 (without waiting until then), held until AWS has
  answered, so a lock held by a run or a deploy makes it stop nothing; then the lease state lock,
  waited for, for one read of the lease state file, released before any call to AWS. It takes the
  host registry lock never, and holds no lock of this page's but `provision.lock` during its call
  to AWS. Its line in [the release log](#the-release-log) is written after both are released.
  **From v1.20, when it read a live lease, it MUST let `provision.lock` go before the lease state lock** (D252 A9): the
  release of that lease is recorded after the read, under the lease state lock, and the stop it then asks MUST find
  `provision.lock` free. When it read none, the lease state lock goes first, as above.
  **From v1.20 `provision` takes the same two in the same way once its run has ended** and has let `provision.lock` go: it
  takes that lock anew, so a run or a deploy that took it in between makes it stop nothing.
  **The last release's stop is asked under no lock of its own**: the driver's release
  reads the lease state file and the host registry for its hint with the lease state lock the CLI
  already holds and no other, and only starts the program ([driver.md, The last release's
  stop](driver.md#the-last-releases-stop)).
- **From v1.20 `disk -Remove -DiscardWork` takes the same two, in the order** (D253 T1, #0682; [operator.md,
  `-Remove` on a Linux host](operator.md#-remove-on-a-linux-host)): the host's `provision.lock` first, as every change of
  a disk does, held to its end; then, only for a host that does not answer, the lease state lock, waited for, for one read
  of the lease state file, released before it asks AWS to stop the machine.
- **The keeper's two locks are outside this order**: the keeper takes none of these three, and no
  holder of these three takes the keeper's.
- **[The guard's lock](#the-guards-lock) is the first lock a guard takes, and nothing waits for
  it** (architect, 2026-11-21, for v0.08-T01, pin P18). Both of its takers only try it, the guard to hold it and the
  keeper to learn whether it is held, so it is outside the order of waits, as a try is, and cannot
  deadlock. **A guard holds it from its first step until it exits, and throughout that time:**
  - **It tries each host's provisioning run's lock without waiting, and releases it at once if it
    got it**, as the driver does, to learn whether a run is running on that host
    ([operator.md, guard](operator.md#guard)). It never waits for it.
  - **It reads `hosts.json` and the lease state file without their locks**, as the keeper does, and never writes
    either file. It never takes the host registry lock.
  - **From v1.20 it waits for one lock of this page, the lease state lock** (E1.20-T01-S11), right before a stop, and
    holds no other of them while it waits or while it has it: a host's provisioning run's lock is tried once more only
    after it is let go. No holder of a lock of this page waits for the guard's, so nothing can deadlock.
    The keeper tries the guard's lock and releases it at once, and takes none of the three above,
    so the keeper's rule above stands.

### What two commands at once can see

**Each row below that names a project, its host or its leases means one host and the
leases that match its whole key** (D259 H1). Two hosts of one
project have separate records, folders, `provision.lock`s and runs, so a run or a command on one
never waits for the other's lock.

| One is running | Another sees |
|---|---|
| `create`, `renew` or `release` | `get`, `list` and the keeper see the state file as it was before or as it is after, never part of it, and never wait ([Replacing a file](#replacing-a-file)). A second `create`, `renew` or `release` waits for the lock |
| `create`, between writing the alias file and writing the record | `ssh` can already use the alias, while `get` does not yet show the lease. If `create` then fails, the alias and the lease folder are removed again ([Creation, in order](#creation-in-order)) |
| `renew` | `ssh` reads the old certificate or the new one, never a part of either, since the new one arrives by one rename |
| `release` | `ssh` finds the alias file gone before the key, never the reverse. A session already open through the alias is ended by `release`'s step 3 ([Release, and what it leaves](#release-and-what-it-leaves)). `get` sees the lease `released` before its files are gone, in the order this page asks of the rewrite, and after, in the prototype's ([Release, and what it leaves](#release-and-what-it-leaves)) |
| Commands with different `AGENTSPACE_STATE_DIR` values | Two separate state files with separate locks, but one set of lease folders and, with one `<ssh folder>`, one `agentspace.d`. They do not exclude each other. IDs are random, so their folders never collide, but their aliases can; the second `create` then fails on the first's alias file ([The alias file](#the-alias-file)) |
| Two `create`s, or a `create` and a `get`, for one project with no `ready` host | A second `create` waits for the host registry lock; a `get` tries it without waiting, and starts nothing when it is held. Either, once it has the lock, finds the record the first added or changed, and starts no second run: the first run holds its lock, or `last_attempt_at` is less than 5 minutes old and, from v0.10, the record has no `last_success_at`, which the first's write removed ([Its states](#its-states); architect, 2026-11-24, for v0.10-T01, pin P24). Both leases are `pending`, and one run places both |
| A provisioning run's end, and a `create` or `get` of the same project (v0.10) | The run records `last_success_at` under the host registry lock while it still holds its `provision.lock` (pin P23). A `create` or `get` before the run exits, whether it reads the record before that write or after it, finds `provision.lock` held and starts no run, so a lease created after the run's placing last read the lease state file waits for a later `create` or `get` (architect, 2026-11-24, for v0.10-T01, pin P31; [driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run)). Once the run has exited, the next start is due at once, whatever the time since `last_attempt_at` (D77; [The last success](#the-last-success)) |
| A provisioning run's `place_pending`, and a `create`, `renew` or `release` | Each waits for the lease state lock, which `place_pending` takes once for each lease it places, re-reading the state file each time, so no hold of it spans several placements. A lease released before `place_pending` re-reads the state file for it is skipped and never placed; one released after it was placed is released as any `ready` lease is |
| A provisioning run, and `get` or `list` | `get` and `list` see a placed lease `pending` before the run's write and `ready` after it, never part of either |
| Two writers of one host's stable alias (v1.0-T00), such as a `create` and a `release`, or a `renew` and a provisioning run's `place_pending` | With one state folder they wait for each other at the lease state lock, and each chooses the lease from the file as it has just written it, so the last write wins and the stable alias names a lease that was `ready` when it was written (P4; [A project's stable alias](#a-projects-stable-alias)). With two state folders and one `<ssh folder>` nothing orders them, and the last write wins, by its own state folder's leases. `ssh` reads the stable alias as it was before a write or as it is after, never part of either, since each write is one rename and a removal one deletion |
| A provisioning run, and the ProxyCommand or the keeper | They read `hosts.json` and the lease state file without their locks, so they see each as it was before one of the run's writes or as it is after it, never part of either. A record the run makes `ready` comes before any lease it places, so neither finds a `ready` lease on a host that is not yet `ready` |
| A provisioning run, and an operator command on the same host by hand | Their writes to `hosts.json` wait for each other at its lock. Whether the command runs at all while the run's lock is held is operator.md's ([The provisioning run's lock](#the-provisioning-runs-lock)): from v0.09 `deploy` is refused, as the next row says (pin P34), and so are `retire`, a `disk` that changes one and, from v1.20, `grow` (D252 A8). Every other command runs |
| A person's `deploy` and a provisioning run for one host (v0.09) | Whichever takes the host's [`provision.lock`](#the-provisioning-runs-lock) first runs, and the second is refused at once, with no wait (architect, 2026-11-23, for v0.09-T01, pin P34). **A `deploy` that finds it held** exits 1 with its message before any call to AWS, changing no file ([operator.md, deploy](operator.md#deploy)). **A run that finds it held**, by hand or started by a driver whose try came before the `deploy` took it, fails its step 2 with its one `run failed` line, as for a run already running ([operator.md, provision](operator.md#provision)); and while a `deploy` holds it, the driver's try finds it held and starts no run ([driver.md, Lock order](driver.md#lock-order)). So a person's read-back never writes a type back after a run's deploy step removed it, and no `create` is placed `ready` on the old size just before the run's resize. The guard leaves the host while either holds it ([operator.md, guard](operator.md#guard)) |
| A provisioning run's deploy step, and a `create` for the same project (v0.09) | They wait for each other at the lease state lock, which the run takes, with the host registry lock within it, to remove the record's `instance_type` and read the lease state file, and releases before any call to AWS (pin P26). So a `create` is wholly before that hold or wholly after it. **Before**, its `ready` lease is in the file the run reads, and the run passes no type, so the host is not resized under it (pin P2(a)). **After**, it finds the record with no type and answers `pending` (pin P2), until the run writes the type it reads back. A lease that `create` records after the run's read is not in the run's type: while the project has a `pending` lease a run would place, place answers it `pending` (D66's change note; pins P2(b) and P20), and the run's `place_pending` places it if the host the run leaves meets it, answers it `unsatisfiable` with `no_capacity` when a live `ready` lease holds the host, and otherwise leaves it `pending` for the next run (D68's change note; pin P1; [The instance type](#the-instance-type); [driver.md, A resizing run](driver.md#a-resizing-run)) |
| A person's `deploy`, and a `create` that places a lease of the same host (v0.09) | `create` reads the record under the host registry lock, so it sees `instance_type` as it was before one of `deploy`'s writes or as it is after it. From a removal to the write it sees none, which meets no size, and answers `pending` as place does for such a record (pin P2); a `deploy` that passes `InstanceType` removes it before `cloudformation deploy` runs (pin P11), so no `create` reads a type the deploy is changing ([The instance type](#the-instance-type); [driver.md, On a `ready` host](driver.md#on-a-ready-host)) |
| Commands with different `AGENTSPACE_STATE_DIR` values, from v0.07 | One host registry, one lock on it, one project list and one folder per host, but separate lease state files. A run places only the pending leases of the state file of the command that started it ([The provisioning run's start](#the-provisioning-runs-start)) |
| A guard run, and a second guard run | The second finds [the guard's lock](#the-guards-lock) held, exits 0 at once and logs nothing, whether a keeper or a person started either. One guard runs at a time on the machine |
| A guard run, and `create`, `renew`, `release` or a provisioning run's `place_pending` | The guard reads the lease state file without its lock, so it sees it as it was before a change or as it is after, never part of either ([Replacing a file](#replacing-a-file)). **From v1.20 it reads it again under the lock right before a stop** (E1.20-T01-S11), so a change waits for that one read, the guard waits for a change, and a lease recorded by then keeps its host. A lease created or released an instant after the guard last read the file is seen by the next run, about 5 minutes later, while a keeper runs ([keeper.md, When the keeper starts it](keeper.md#when-the-keeper-starts-it)) |
| A guard run, and a provisioning run on a host | The guard tries the host's [provisioning run's lock](#the-provisioning-runs-lock) and releases it at once, and what it does when the lock is held is operator.md's ([operator.md, guard](operator.md#guard)). It never waits for the run, and the run never waits for the guard |
| A guard run, and the keeper | The keeper tries the guard's lock and releases it at once. A guard a person starts during that try finds it held and exits 0, and the next run does the work (the keeper's try is a hint, [The guard's lock](#the-guards-lock)). Neither waits for the other |
| Two `agentspace project create`s, or one and a `create` of a lease (v1.13) | Each takes [the host registry lock](#the-host-registry-lock) before it reads the project list to act on it, so the second sees the first's entry: two of one project add it once, and two of two projects add both. A lease's `create` first checks, without the lock, that the project is known, and reads the list as it was before or after the change: beside a `project create` of its own project it MAY fail with `unknown_project`, and works when it is run again. A person's change by hand takes no lock, so it MUST NOT be made while a `project create` runs |
| `agentspace-operator retire`, and a `create` or `get` of a lease of the same host (v0.12-T06) | They wait for each other at the lease state lock, which `retire` holds while it reads the leases and removes the record's `instance_type` (D104; architect, 2026-11-28, for v0.12-T06, pin P16). **A `create` wholly before** has its lease in the file `retire` reads, which is live, so `retire` is refused and changes nothing. **A `create` wholly after** finds the record with no type and answers `pending` ([driver.md, On a `ready` host](driver.md#on-a-ready-host), row 2), never `ready` on a host whose stack is being deleted; its run, which the driver tries to start, finds `provision.lock` held and is not started. Once `retire` has removed the record and released the lock, that lease's next `create` or `get` finds no record and, for a project the project list approves on the platform, adds one and starts the run that makes a new host |
| `retire`, and a provisioning run, a person's `deploy` or a second `retire` of the same host (v0.12-T06) | Whichever takes the host's [`provision.lock`](#the-provisioning-runs-lock) first runs. A run or a `deploy` that comes second is refused at once, with no wait and before any call to AWS (D104). **From v1.20 a `retire` that comes second waits for the lock up to 60 seconds** (D252 A11, #0682), and is refused before any call to AWS when it is still held then. Once it has the lock it reads the host's record again: with none left, as after another `retire` of the host, it has nothing to retire and exits 0; with a new host's record and its live lease, it is refused. The guard leaves the host while `retire` holds it, as for a run ([operator.md, guard](operator.md#guard)) |
| `release` of a project's last live lease, and a `create` of the same project on the same platform (v1.05) | The `create` waits for the lease state lock, which `release` holds while it releases and reads the leases. **A `create` wholly before** has its lease in the file the release reads, so the release is not the last and asks no stop. **A `create` wholly after** finds the lease state file with no live lease, and the stop the release started reads the file under the lease state lock too: a `create` before its read wins, and the stop stops nothing. A `create` after the read, while the stop holds the host's `provision.lock`, is answered `pending` on the host being stopped and never `ready`, and its run is not started while the lock is held; a later `get` or `create` that finds the lock free starts the run that starts the host (D158 U5, D156 T4) |
| `agentspace-operator down -Unleased`, and a provisioning run or a person's `deploy` of the same host (v1.05) | Whichever takes the host's [`provision.lock`](#the-provisioning-runs-lock) first runs. `down -Unleased` tries it for up to a second from v1.20 (without waiting until then), and finding it held it stops nothing, exits 0 and says so on stderr whatever `-Quiet` says (D158 U4). From v1.20 a run that has ended then makes that stop itself, when no live lease is left (D252 A9) |
| `retire`, and another operator command that names the same host, such as `status -Host` or `up -Host` (v0.12-T06) | Such a command does not take `provision.lock`, so it runs. **Before `retire` removes the record**, it can write the host's alias, key and certificate again after `retire` removed them; `retire` then removes the record, and the files are left with no record, which a second `retire` removes ([operator.md, retire](operator.md#retire), its host with no record). **After**, it finds no record and fails with the no-host message, writing nothing. A command that connects to the host while its stack is deleted fails as for an instance that is gone |
| `retire`, and an ssh that adds another host's key to agentspace's known-hosts file (v0.12-T06), or a `retire` of another host | **No line is lost, from v1.20** (D252 A11, #0682). The ssh appends its line, and each `retire` writes one byte inside a line of its own host that was already there, so none writes where another does. On Windows an ssh that cannot open the file at that moment adds nothing, and the provisioning run that started it connects once more ([Agentspace's host keys](#agentspaces-host-keys)). Until v1.20 `retire` ran `ssh-keygen -R`, which replaces the file: a line the ssh added meanwhile was lost, and two `retire`s at once failed each other ([Agentspace's host keys](#agentspaces-host-keys)) |
| A person editing `<ssh folder>\config` | The `Include` line is inserted only when it is missing. A save made after `create` read the config and before its backup fails the backup's hash check, and `create` changes nothing; a save made after the backup and before the replace is lost, though the backup holds the earlier content ([Q5](#open-questions)) |

### What nothing locks

- **[The release log](#the-release-log)** (from v1.08): `release` writes it under the lease state lock,
  and `down -Unleased` and, from v1.20, `provision` under none. Each line is one append write.
- **Every host's push stamp.** Two `up`s at once on one host can both push and
  both write its stamp, last writer winning; each writes the same value
  ([operator.md Q20](operator.md#open-questions)). Commands on different hosts write different
  stamps.
- **A host's operator certificate and operator alias.** Two commands on one host at once can each
  sign and move a certificate, and each write the same alias bytes; each move is one rename, so ssh
  reads a whole file either way. The key itself is made under the host registry lock
  ([The operator's key and certificate](#the-operators-key-and-certificate)). From v0.12-T06,
  `retire`'s removal of them is not locked against such a write either
  ([What two commands at once can see](#what-two-commands-at-once-can-see)).
- **Agentspace's known-hosts file** (from v0.12-T06): ssh appends to it, `retire` writes over the
  first byte of its own host's lines in place, and neither takes a lock or needs one
  ([Agentspace's host keys](#agentspaces-host-keys)).
- **The provisioning run's log**, which every writer appends to, sharing.
- **The guard's log**, which the guard alone appends to, sharing read, write and delete. The
  guard's lock keeps a second writer out, so the log is locked by nothing of its own
  ([The guard's log](#the-guards-log)).
- **The start log**, which every program that asks for a start appends to, sharing read, write and
  delete, so two programs that start two hosts at once each add a whole line and neither waits
  ([The start log](#the-start-log)).
- **The operator's folder.** From v0.07 two operator commands can run at once, such as a
  provisioning run beside a person's `sync`, and need no lock there: each writes only its own
  `operator\<hex>\` ([Files in the checkout](#files-in-the-checkout); [Q15](#open-questions)).
- **The CA.** Two `ca`s that both find no CA can both try to create it; the second `ssh-keygen`
  fails on the first's key, and `ca` then fails. Nothing else writes the CA.
- **The keeper's files outside its two locks.** The keeper's locks, and how the keeper and its
  launcher agree through the launch files, are [keeper.md#locks](keeper.md#locks) and
  [keeper.md#starting-a-holder](keeper.md#starting-a-holder). The keeper reads the lease state file
  without the lease state lock, so it acts on the leases as they were before or after a change.

## Requirements the prototype does not meet yet

**Behavior this page requires that the prototype does not show, so a conformance check run against
the prototype is expected to fail here.** **The rewrite MUST NOT copy the prototype's behavior in
this table.**

**The last column is what v0.05's Rust build shows (E0.05-T04-S01, 2026-11-19, [the run record](runs/e0.05-t04-s01.md)).**
The rows stay, because they describe the prototype, which ran through `bin\` until v0.06 (#0055)
retired it (D37, D38; architect, 2026-11-19). **Status (E0.06-T06-S01, 2026-11-20): the prototype
was removed from the repository, so the table is history.** It records what the rewrite was built to
do differently, and each row's requirement still binds the programs that are built now. A row is marked yes only where the conformance file it names checks that
row's MUST, and "Not shown" says that no file does. "Not a lease CLI row" is a row of the operator or the
keeper, which the Rust build does not have yet.

| Requirement | The prototype | Card or question | Met by v0.05's Rust build |
|---|---|---|---|
| A stored `ready` record with no `driver` is renewed and released, by the v0 default driver | Fails with `internal` | #0041, point 2 ([The lease state file](#the-lease-state-file)) | Yes: `conformance/lease-cli/test-unmet-record-no-driver.ps1` |
| A record whose `driver` names no known driver fails with `internal`, and the message does not name the driver | The message names the stored driver | #0041, point 2; D1 | Yes: `conformance/lease-cli/test-unmet-unknown-driver.ps1` (E0.06-T04-S03): `renew` and `release` fail with `internal`, change nothing, and neither the message nor any output names the stored driver. 8 of 8 results pass against the Rust build of v0.06-T04; 2 FAIL against the prototype, whose message names the driver |
| `create` and `renew` check the CA and never create it | Run the operator's `ca`, which creates a CA when there is none | #0029, point 3 ([The CA](#its-checks)) | Yes: `conformance/lease-cli/test-unmet-no-ca.ps1` |
| The CA check compares the public key's two words exactly | Compares them without regard to case | [The CA](#its-checks) | Yes, in part: `conformance/lease-cli/test-ca-public-key-words.ps1` (E0.06-T04-S03): a first word in upper or mixed case, a second word with its letters' case swapped, a first word that is not `ssh-ed25519`, a line break (LF, CR, VT, FF or CRLF) between the two words and a no-break space (U+00A0) before the first word each fail `create` and `renew` with `internal` and change nothing, and the same words with another comment, surrounding whitespace, or a tab or two spaces between the two words (each also for `renew`; #0136) are accepted. 37 of 37 results pass against the Rust build once `check_ca_keys` reads the key as `ssh-keygen` does, in one reading for checks 4 and 5 (architect, 2026-11-19, as corrected in [The CA](#its-checks), check 4: trimmed of ASCII whitespace, split at spaces and tabs only). **The prototype passes it too:** it also fails each of those through the later parse check, so the file cannot tell its looser comparison from the exact one |
| A failed `renew` leaves the previous certificate in place | Leaves the new certificate when the record cannot be written | #0041, point 3 ([Renewal](#renewal)) | Yes: `conformance/lease-cli/test-unmet-renew-keeps-certificate.ps1` |
| A failed `release` never leaves a `ready` record with its alias, key or certificate gone | Deletes the alias, then the folder, then writes the record, so a failure to delete the folder leaves a `ready` record with no alias | #0041, point 3 ([Release, and what it leaves](#release-and-what-it-leaves)) | Yes: `conformance/lease-cli/test-unmet-release-partial.ps1` |
| `release` of a `released` record removes the files a failed release left | Returns the record unchanged and touches no file | #0041, point 3 | Yes: `conformance/lease-cli/test-unmet-release-released.ps1` |
| The certificate's valid-after time is 5 minutes before its issue time (SHOULD) | It is the issue time | #0029, point 1 ([The certificate](#the-certificate)) | Not shown: no conformance file checks it (#0110) |
| Every part of agentspace finds the home folder through `USERPROFILE` | The task launcher uses the operating system's profile folder; `deploy` and `sync` use the shell's home variable | [Q2](#open-questions) | Yes, in part: `conformance/lease-cli/test-home-userprofile.ps1` (E0.06-T04-S03) shows the lease CLI's files under `USERPROFILE` with the state and ssh folder variables unset and empty, and the harness's CA, made by the operator's `ca` under it, is in every check that places a ready lease. **Not seen from outside, and why:** the operator's `deploy` and `sync` and the keeper task's launcher, because showing them needs the real `go`, `ssh-keygen` and Task Scheduler (operator.md Q30); and a run with `USERPROFILE` unset, which the harness refuses to give a program |
| Every path written into a file is a full path | Writes a relative `USERPROFILE`, `AGENTSPACE_STATE_DIR` or `AGENTSPACE_SSH_DIR` into the alias file and a launch request as given | [The home folder](#the-home-folder) | Yes, in part: `conformance/lease-cli/test-relative-folders.ps1` (E0.06-T04-S03): a relative `AGENTSPACE_STATE_DIR` and `AGENTSPACE_SSH_DIR` are resolved against the working folder, the alias file's paths are full, and the full paths find the lease from another working folder. 5 of 5 results pass against the Rust build, and against the prototype. The holder's launch request is checked by `conformance/keeper/test-unmet-launch-request-full-paths.ps1` (E0.06-T04-S03), which starts a keeper with a relative `AGENTSPACE_STATE_DIR` and requires the request's `log`, `directory` and `result` to be full paths. **Not shown, and why:** a relative `USERPROFILE`, which the harness refuses to give a program. The lease CLI's own files do not see the prototype's writing of a relative path as given, nor the Rust build's making it full |
| Readers of the keeper's JSON files share read, write and delete (SHOULD) | They share read only; the writer's 5-second retry covers it | [The keeper's files](#the-keepers-files) | Not a lease CLI row |
| The instance-ID cache is `%USERPROFILE%\.agentspace\instance-id.json`, in JSON (D40) | `.instance-id` in the checkout, the ID alone | D21; [Q1](#open-questions) ([Files in the checkout](#files-in-the-checkout)) | Yes, in part: `conformance/operator/test-unmet-proxy-steps.ps1` and `test-unmet-push.ps1` seed the cache at that place and require the cached instance to be the one used (11 of 11 and 20 of 20 results pass against the Rust build of v0.06-T04), and `conformance/lease-cli/test-lease-ignores-instance-cache.ps1` (E0.06-T04-S03) shows the lease CLI never needs it: a cache that cannot be read (a folder where the file is, a file that is not JSON) changes no command's outcome, and neither does a valid one. Not shown: whether the CLI opens it, and the operator writing the cache there when it is missing |
| The stack parameters file, `stack-parameters.json` in JSON (D40), and the operator's folder are under `%USERPROFILE%\.agentspace` | Reads `KEY=VALUE` lines from `infra\local.parameters` in the checkout, and builds the localswim CLI into the checkout's `.build` | [Files in the checkout](#files-in-the-checkout) | Not a lease CLI row |
| `create` never reads or needs the instance-ID cache, with or without `AGENTSPACE_PROXY_COMMAND` | Without the override, refuses to write the alias, and so fails `create`, when its checkout holds no `.instance-id` | D21 ([The alias file](#the-alias-file); [driver.md](driver.md#how-it-is-reached)) | Yes, in part: `conformance/lease-cli/test-unmet-default-transport-no-cache.ps1` shows that a ready `create` succeeds with `AGENTSPACE_PROXY_COMMAND` unset and no cache in the home. That `create` never reads a cache is shown by `conformance/lease-cli/test-lease-ignores-instance-cache.ps1` (E0.06-T04-S03): with a folder, a file that is not JSON and a valid cache at its place, `create`, `get`, `renew` and `release` succeed. 15 of 15 results pass against the Rust build; against the prototype in a checkout with no `.instance-id`, its 3 default-transport results are one SKIPPED, as in the line above |
| A state file in which two records share an `id` is read as not valid by every lease command | `get` and `list` read it; a changing command refuses it only when it writes, after the driver has acted | [The lease state file](#the-lease-state-file) | Yes: `conformance/lease-cli/test-unmet-state-duplicate-id.ps1` (E0.06-T04-S03): `get`, `list`, `renew`, `release` and `create` each fail with `internal`, "could not be read", and change nothing, for a repeated record and for a record with an `id` member twice. 25 of 25 results pass against the Rust build; 15 FAIL against the prototype, whose `get` and `list` read the file |
| The push stamp is `localswim-pushed.json`, in JSON (D40), and is replaced atomically | Writes `localswim-pushed.sha256`, the hex alone, and overwrites it in place | [The push stamp](#the-push-stamp) | Not a lease CLI row |
| The push stamp is readable by the user alone (SHOULD) | It inherits `SYSTEM` and `Administrators` as well | [The push stamp](#the-push-stamp); [operator.md Q27](operator.md#open-questions) | Not a lease CLI row |

## Open questions

**Status (E0.06-T06-S01, 2026-11-20): the prototype was removed from the repository.** A question
below that asks what the prototype does is moot, since nothing can run it to find out, and its
answer was never a requirement of the rewrite.

**What reading the code and the docs could not settle.** After the clean-room review
(E0.04-T04-S01, #0080), every question here is either closed or marked "Later, not blocking", and
none blocks building a drop-in of contract v0.

| | Question | Settled by |
|---|---|---|
| **Q1** | **Closed by D21 (architect, 2026-11-18).** The instance-ID cache is laptop state, so it lives under `%USERPROFILE%\.agentspace`, and the prototype's copy in the checkout is a requirement it does not meet ([Files in the checkout](#files-in-the-checkout)). A rewrite needs no migration, since the cache is rebuilt from the stack's output. The localswim CLI's build output is not state, and MAY stay in the checkout ([operator.md Q7](operator.md#open-questions)). From v0.07 the cache is retired into the host registry's `instance_id` (D45), which lives there too ([The host registry](#the-host-registry)). | Closed |
| **Q2** | **Later, not blocking:** **Does every part of agentspace find the home folder through `USERPROFILE`?** The lease CLI and the operator's state paths do. The operator's `deploy` and `sync` use the shell's home variable, and the task launcher uses the profile folder the operating system reports; whether those follow a changed `USERPROFILE` is unverified, so a check that moves `USERPROFILE` can still reach the real `id_ed25519.pub`, `CLAUDE.md` or launcher error log. | [The home folder](#the-home-folder) states the rule to build, that agentspace MUST read the home folder from `USERPROFILE`, so only what the prototype's operator and launcher do is open. Later: a run on the laptop |
| **Q3** | **Later, not blocking:** **SHOULD `create` check that `known_hosts` holds the box's key under `agentspace`?** Without it every login through the alias is refused, and the lease is still `ready`. Until v1.0-T05 a person's first connection through the box's own entry made it; from v1.0-T05 every lease alias checks agentspace's own `known_hosts` instead (D128), so the question is closed. | [Creation, in order](#creation-in-order) has no such check and [The host key](#the-host-key) says agentspace never writes the key, so a drop-in builds today's behavior, and a check would be an addition. Later: the architect; [driver.md](driver.md#open-questions) (its Q7) |
| **Q4** | **Later, not blocking:** **SHOULD agentspace remove the files a killed process left behind?** Those are the temporary files of [Replacing a file](#replacing-a-file) (`leases.json.<hex>.tmp`, `<alias>.agentspace-tmp-<hex>`, `config.agentspace-tmp-<hex>`, the keeper's `<name>.<hex>.tmp`), renewal's `renew-<hex>` files, a keeper pass's launch files, and a late launcher's result file. From v0.07 they include `hosts.json.<hex>.tmp`, `agentspace-host.<project>.agentspace-tmp-<hex>` (from v0.12 `agentspace-host.<host name>.agentspace-tmp-<hex>`), and a host's push stamp's and signing's temporary files (`sign-<hex>`) ([A host's folder](#a-hosts-folder)), and from v1.0-T00 a stable alias's, `<stable name>.agentspace-tmp-<hex>` ([A project's stable alias](#a-projects-stable-alias)). A provisioning run's start leaves no file, and an operator command's own folder, `operator\<hex>\`, is removed by a later command once it is 24 hours old ([Files in the checkout](#files-in-the-checkout)). Nothing reads them again, but they accumulate, and a lease folder's leftovers go only when the lease is released. A cleanup MUST NOT remove a file a running process still uses. | Nothing reads the leftovers again, so a cleanup of them is an addition that no other behavior waits on. Later: the architect; [keeper.md](keeper.md#open-questions) for the launch files |
| **Q5** | **Later, not blocking:** **SHOULD inserting the `Include` line re-check the config just before it replaces it?** A person's save between the backup and the replace is lost today. The window is short and the insertion happens once per config. | [The `Include` line](#the-include-line) states today's steps, and the window they leave is short and comes once per config. Later: the architect |
| **Q6** | **Later, not blocking:** **Which access rules does `ssh-keygen` give the files it writes, on every Windows build?** On 2026-11-18 (OpenSSH_for_Windows 9.5p2, Windows 11 build 26300), a run on throwaway files saw a protected list on each: a private key with `SYSTEM` and `Administrators` full control and the user modify, and a public key or certificate with the same and `Everyone` read, whatever the folder passed down. That covers a lease's `id_ed25519`, `id_ed25519.pub` and `id_ed25519-cert.pub`, and the CA's `agentspace_ca.pub`, which agentspace never re-locks. Whether another build or OpenSSH version differs is open. **What a rewrite that sets the lease key's rules itself MUST set is settled** (E0.04-T04-S01, 2026-11-18) in [The lease folder](#the-lease-folder), which closes [lease-api.md Q12](lease-api.md#open-questions). | What a build that sets the lease key's rules itself MUST set is stated in [The lease folder](#the-lease-folder), so what each build's `ssh-keygen` does is an observation, not a rule to build. Later: a run on each supported build |
| **Q7** | **Later, not blocking:** **What does the prototype's alias test leave if it is killed?** It works in `%USERPROFILE%\.agentspace\tmp-test-lease-alias-<time>` and removes it at its end; a killed run leaves the folder. It is tooling, but it is the only test that writes into the real `.agentspace` outside `leases`. | The test is project tooling, not the product ([Project tooling](#project-tooling)), so a drop-in has nothing to build for it. Later: the conformance suite (E0.04-T02-S04) |
| **Q8** | **Later, not blocking:** **SHOULD `swimcoach-last.json` and the watchdog's files have schemas or move out of `.agentspace`?** They are project tooling, not the product, so D20's schema rule was not applied to them. | These files are project tooling, not the product ([Project tooling](#project-tooling)), so a drop-in has nothing to build for them. Later: the architect |
| **Q9** | **Later, not blocking:** **What clears a lease that a killed `create` placed but never recorded?** The lease folder and alias file stay, and the certificate works until it expires. The prototype writes the record last, so the window is the time between the alias write and the state file's rename. Recording a `pending` record first would close it, at the cost of a second write under the lock. **The second half, whether a later `create` draws a new ID when its alias file already exists, is settled (E0.04-T04-S01, 2026-11-18): it does not** ([The alias file](#the-alias-file)). It fails with `internal`, as the prototype does, since the file may be a person's; the chance is about one in 2^32 for each such leftover, per `create` of that project, and a killed `create` is not a failed one, so lease-api.md's rule for a failed `create` is kept. | Its first half only: a killed `create` is not a failed one ([lease-api.md](lease-api.md#concurrency-and-atomicity)), so no rule a drop-in has to meet clears what it left, and its certificate stops working when it expires; the second half is settled. Later: the architect; [driver.md](driver.md#open-questions) |
| **Q10** | **Later, not blocking:** **SHOULD the `Include` line be recognized only on line 1, as D9 says it is written, or anywhere above the first block, as the prototype accepts it?** This page follows the prototype: any position above the first `Host` or `Match` line, in any ASCII case. Two more points: the prototype also counts other characters as whitespace when it trims a line, between the two words, and after `Host` or `Match` (vertical tab, form feed, and the bytes `0x85` and `0xA0`), which ssh does not; and a line with anything after the pattern, such as a comment, is not recognized, so a second line is inserted and ssh includes each alias file twice, which no run has shown to be harmless. | [The `Include` line](#the-include-line) states the rule to build, the prototype's, so narrowing it to line 1 would be a later choice. Later: the architect; a run on the laptop |
| **Q11** | **Later, not blocking:** **What SHOULD a `renew` killed between moving the new certificate into place and writing the record leave?** The certificate then outlives or falls short of the recorded `expires_at` until the next `renew` or `release`. Writing the record first moves the window rather than closing it. lease-api.md's atomicity covers a failed command, and says nothing of a killed one. | lease-api.md's atomicity covers a failed command and not a killed one, and the next `renew` or `release` puts the certificate and the record back in step, so a drop-in can be built without the answer. Later: the architect |
| **Q12** | **Closed (E0.04-T04-S01, 2026-11-18): when the line has to be added to a `config` that is a symbolic link, another reparse point, or read-only, `create` fails with `internal` before it backs the config up, and writes nothing through the link** ([The `Include` line](#the-include-line)). Whether the prototype meets that is unobserved; a run on the laptop shows it. | Closed |
| **Q13** | **Closed (E0.04-T03-S02, 2026-11-18): the keeper suite checks the keeper's JSON files against their schemas.** The case "The files a keeper run writes match the state schemas" (`conformance/keeper/test-keeper.ps1`) is described in [docs/conformance.md](conformance.md#the-keeper-suite), which owns what it checks. The prototype's schemas check (`scripts/test-schemas.ps1`, moved to `conformance/schemas/test-schemas.ps1`) still scans only the top level of `schemas/`, and no longer needs to look in `schemas/state/`. | Closed |
| **Q14** | **Closed by D45 (v0.07): overcome by events.** It asked whether `instance-id` was the right name for the cache under `%USERPROFILE%\.agentspace`, and whether `AGENTSPACE_STATE_DIR` SHOULD move it. v0.07 retires the cache into the host registry's `instance_id`, and the registry, `hosts.json` (D45, D55), stays out of `AGENTSPACE_STATE_DIR`'s reach for the same reason the cache did: the ProxyCommand reads it without any agentspace variable, and every state folder shares the hosts ([The host registry](#the-host-registry)). | Closed |
| **Q15** | **Closed (architect, 2026-11-20, for v0.07-T01): each operator command writes what it sends into a folder of its own, `%USERPROFILE%\.agentspace\operator\<hex>\`, and removes it as it ends; a folder there older than 24 hours, left by a killed command, is removed by the next command that finds it** ([Files in the checkout](#files-in-the-checkout)). It asked: **What keeps two operator commands on two hosts from writing the operator's folder at once?** Until v0.07 one person ran one operator command at a time on one box. From v0.07 a provisioning run, started detached by the driver, can run its `sync` and `bootstrap` steps while a person runs `sync` on the box, or while a second run makes another host, and with one shared folder each would empty and rewrite `operator\system\`, rebuild `localswim-linux-arm64` and replace the template there. Each wrote the same bytes, but one's emptying could land while the other's `scp` was reading. | Closed |
