# agentspace lease API, contract v3

RFC 2119 keywords; the capitals are load-bearing.

**The reference for `agentspace lease`, and from v1.13 `agentspace project create`, written so that it
can be built and used without reading any of agentspace's code (decision D20).** It names every command, flag, output field, state, error and
exit code, and gives the `--help` text at every level word for word. The JSON schemas under
[`schemas/`](../schemas) are part of this contract, except those under `schemas/v0/`,
`schemas/v1/` and `schemas/v2/`, which are contract v0's, v1's and v2's ([Schemas](#schemas)).
Where this page and a schema disagree, both are wrong and MUST be fixed together. The v1.25 [disk terms, NVMe option and lease list](#changes-in-v125-within-v3) keep the same lease document.
What agentspace's v1.24 release changes for limits is in [Project limits](#agentspace-project-limits) and
[Project show](#agentspace-project-show). Its v1.23 changes are in
[Changes in v1.23, within v3](#changes-in-v123-within-v3), what its v1.22 release changed in
[Changes in v1.22, within v3](#changes-in-v122-within-v3), what its v1.20 release changed in
[Changes in v1.20, within v3](#changes-in-v120-within-v3), what its v1.17 release changed in
[Changes in v1.17, within v3](#changes-in-v117-within-v3), what its v1.16 release changed in
[Changes in v1.16, within v3](#changes-in-v116-within-v3), what its v1.15 release changed in
[Changes in v1.15, within v3](#changes-in-v115-within-v3), what its v1.14 release changed in
[Changes in v1.14, within v3](#changes-in-v114-within-v3), what its v1.13 release changed in
[Changes in v1.13, within v3](#changes-in-v113-within-v3), what its v1.12 release changed in
[Changes in v1.12, within v3](#changes-in-v112-within-v3), what its v1.08 release changed in
[Changes in v1.08, within v3](#changes-in-v108-within-v3), what its v1.05 release changed within
contract v3 in [Changes in v1.05, within v3](#changes-in-v105-within-v3), what contract v3, agentspace's v1.2
release, changes from v2 is in [Changes from v2](#changes-from-v2), what the
v1.0 release changed within v2 in [Changes in v1.0, within v2](#changes-in-v10-within-v2), what the
v0.12 release changed within v2 in [Changes in v0.12, within v2](#changes-in-v012-within-v2), what
contract v2 changed from v1 in [Changes from v1](#changes-from-v1), and what v1 changed from v0 in
[Changes from v0](#changes-from-v0).

**What it is for:** a project asks for a lease, which is compute for one agent for a bounded time,
and gets back an SSH host alias, the user to log in as, and an expiry (D2). The reasoning behind
each rule is in [decisions.md](decisions.md), cited as `D<n>`.

**What it never says:** a request, a response, an error or a help text MUST NOT name a backend, a
machine type, a location or a particular machine (D1). A lease looks the same whatever serves it,
and a reason or message that would need such a name MUST be written without it. **Two messages are the
exception:**
- **From v1.12, the `sign_in_expired` message** ([Messages](#messages)), which names AWS and its sign-in
  command, since only a person can sign in and needs the command (D187 F5).
- **From v1.15, the `no_capacity` message for a host whose zone lacks the GPU requested names the zone**
  (D206 G6). From v1.22 that also holds for [fast scratch](#fast-scratch) when the zone lacks the machine
  the lease requested (D257 F4, #0710).

**What it does not hold (D34).** Each of these facts has its own reference, and this page cites it
rather than restating it:
- **The files agentspace writes on the caller's machine**, among them the lease's key, certificate
  and alias from creation to removal, and the `Include` line: [docs/state.md](state.md).
- **The boundary between this CLI and a backend:** [docs/driver.md](driver.md).
- **The operator's commands**, among them setting up agentspace's certificate authority (CA):
  [docs/operator.md](operator.md).
- **The keeper, which holds the board's forwards:** [docs/keeper.md](keeper.md).
- **How a project uses agentspace, step by step:** [docs/using-agentspace.md](using-agentspace.md),
  the guide to taking a lease, connecting, renewing, releasing and proving life, and to what a
  project's sessions MUST NOT do (D153 F9, D155).

**Hardening carried in.** Two hardening cards against the prototype, #0029 and #0041, are carried
into this contract as requirements on behavior (D28, D34). Each requirement names its card where
it is stated, and [Hardening carried in](#hardening-carried-in) maps every point of both cards to
its requirement, or says why it is declined.

**Status (E0.06-T06-S01, 2026-11-20): the prototype was removed from the repository.** Every note
on this page that names the prototype, `scripts/lease-cli.ps1` and `bin/agentspace.cmd` included,
is history: it says where a requirement came from. None tells a reader to run the prototype, and
none binds a program that is built now. What binds is the rule each note stands beside. The
tables of [Hardening carried in](#hardening-carried-in) and the questions under
[Open questions](#open-questions) that compare the rewrite with the prototype stay as the record
of the change.

## Contents

- [Changes in v1.23, within v3](#changes-in-v123-within-v3)
- [Changes in v1.22, within v3](#changes-in-v122-within-v3)
- [Changes in v1.20, within v3](#changes-in-v120-within-v3)
- [Changes in v1.17, within v3](#changes-in-v117-within-v3)
- [Changes in v1.16, within v3](#changes-in-v116-within-v3)
- [Changes in v1.15, within v3](#changes-in-v115-within-v3)
- [Changes in v1.14, within v3](#changes-in-v114-within-v3)
- [Changes in v1.13, within v3](#changes-in-v113-within-v3)
- [Changes in v1.12, within v3](#changes-in-v112-within-v3)
- [Changes in v1.08, within v3](#changes-in-v108-within-v3)
- [Changes in v1.05, within v3](#changes-in-v105-within-v3)
- [Changes from v2](#changes-from-v2)
- [Changes in v1.0, within v2](#changes-in-v10-within-v2)
- [Changes in v0.12, within v2](#changes-in-v012-within-v2)
- [Changes from v1](#changes-from-v1)
- [Changes from v0](#changes-from-v0)
- [Conventions](#conventions): [the program](#the-program), [output](#output),
  [why a lease stays pending](#why-a-lease-stays-pending),
  [times](#times), [input tolerance](#input-tolerance), [command lines](#command-lines),
  [concurrency and atomicity](#concurrency-and-atomicity), [the project check](#the-project-check),
  [the sign-in check](#the-sign-in-check), [the board read](#the-board-read)
- [The lease](#the-lease): [fields](#fields), [states](#states),
  [a host's life follows its leases](#a-hosts-life-follows-its-leases),
  [the credential](#the-credential)
- [Values](#values): [lease ID](#lease-id), [project](#project), [host](#host), [platform](#platform),
  [profile](#profile), [plan](#plan) and [the plan block](#the-plan-block), [board](#board),
  [epic](#epic), [turn](#turn), [size](#size), [GPU](#gpu), [class](#class),
  [memory](#memory), [disk](#disk), [fast scratch](#fast-scratch), [for](#for), [label](#label), [TTL](#ttl),
  [state filter](#state-filter), [repository](#repository)
- [Profiles](#profiles): [agent-linux](#agent-linux), [agent-windows](#agent-windows)
- [Commands](#commands): [`agentspace`](#agentspace), [`agentspace lease`](#agentspace-lease),
  [`create`](#agentspace-lease-create), [`get`](#agentspace-lease-get),
  [`renew`](#agentspace-lease-renew), [`touch`](#agentspace-lease-touch),
  [`release`](#agentspace-lease-release), [`list`](#agentspace-lease-list),
  [`agentspace project`](#agentspace-project), [`project create`](#agentspace-project-create)
- [Exit codes and errors](#exit-codes-and-errors)
- [Environment](#environment)
- [Schemas](#schemas)
- [Versioning](#versioning)
- [Hardening carried in](#hardening-carried-in)
- [Open questions](#open-questions)

## Changes in v1.25, within v3

- **A plain last release or expiry can permanently delete every data disk on that host.**
  Under the [new terms](#when-data-disks-end), `lease release <id> --retain-data-dir <name>`
  keeps one disk. A caller MUST repeat the option for each disk to keep. `--disk` on creation
  does not keep one. [Project show](#agentspace-project-show) reports the terms and inventory.
  The install alone leaves existing projects on the old terms (D265 H19).
- **[Lease list](#agentspace-lease-list) shows live leases by default** (D265 H25).
  A caller looking for past leases MUST use `--all` or name the states with `--state`.
  The project filter applies in every form. The output document keeps its shape.
- **[Fast scratch](#fast-scratch) is requested with `--ephemeral-local-nvme`** on `create` and
  `resize` (D264, D265 H26 and H27). The v1.22 spelling works for v1.25 alone. On success
  it adds one line on stderr naming the new option, unless `create` was given `-q` or `--quiet`.
  A caller MUST NOT give both spellings. The record still holds `fast_scratch` and the disk
  is still at `/data/fast-scratch` or `S:`.

## Changes in v1.23, within v3

**A lease names one host** (D259 H1 to H3, H5, H11 and H15). A project MAY have several hosts
on one platform. Each hostname belongs to one platform for life. These rules replace every earlier
reference to one host per project and platform. Earlier examples of `lease create` without a host
need `--host <name>` from this release. This change stays in v3 by explicit exception to
[Versioning](#versioning). Every caller is known and gets the change together.

- **The caller MUST give both `--project` and `--host`**, even with `--yes` or `--force`. Platform
  and size keep their defaults and confirmation. The CLI MUST NOT infer either from the hostname.
- **With no `--host`**, the CLI MUST return only the error document on stderr, exit 2, `usage`,
  field `host`. For example, the message for two hosts reads
  `No lease was made: name its host with --host, by what the host is for. xpired has architect (linux/arm64) and gpu-desktop (windows/amd64). As in: agentspace lease create --project xpired --host architect --platform linux/arm64 --size m`.
  The middle sentence lists just that project's records by hostname, with commas between entries
  and the word `and` before the last. The example uses the first listed host and its platform, with
  `--size m` on Linux or `--size l` on Windows. With none it reads `xpired has no host yet.`
  A failed read omits that sentence. Both use `architect` on `linux/arm64` in the example.
- **A platform conflict makes no lease.** A registered host or a live lease of this project
  holding the same name on another platform gives `invalid_value`, field `host`, exit 2, naming
  that platform. The registry check follows confirmation. A live lease alone does not make a
  project known. The live check runs under the lease lock after the project and sign-in checks.
  A new Windows host MUST also have a free Tailscale name across projects. A collision gives the
  same code, field and exit, and names the taken name.
- **A new lease MUST carry `host` immediately after `project`** in the request, record and each
  document, including each entry of a list. Old leases keep their original form. A missing member
  there identifies `architect` on Linux arm64, `architect-amd64` on Linux amd64 and `gpu-desktop`
  on Windows amd64. The host's own record omits the member for those names on those platforms.
- **A project gets up to eight hosts by default**, across platforms. Since v1.24, a new
  name beyond the limit gets `unsatisfiable` with `over_limit` (previously `no_capacity`).
  Existing hosts remain usable. [The project list](state.md#the-project-list) holds the override.
  The message reads `Project '<project>' exceeds most_hosts. Asked for <count>, limit <n>. The keeper will ask Terry.`
  In the earlier capacity messages below, `its host` becomes
  `host '<name>'` for a named lease, and `no host there` becomes `no host '<name>' there`.

## Changes in v1.22, within v3

**A project MAY ask for a fast scratch disk** (#0710, D257 F2 to F6). The disk is for files the project can make
again. A stop erases them, including a stop after an hour without proof of life.

| Change | Where |
|---|---|
| The NVMe switch (now `create --ephemeral-local-nvme`) and the request member `fast_scratch` | [Fast scratch](#fast-scratch), [`create`](#agentspace-lease-create) |
| The first line on stderr names the place and says when it is empty. A warning when there is no room can suggest leaving the switch out. | [Output](#output), [Why a lease stays pending](#why-a-lease-stays-pending) |
| The lease and list documents carry `"fast_scratch": true` when asked, and can give the reason `unsupported_fast_scratch`. | [Fields](#fields) |
| The error field `fast-scratch` names the switch. The disk name `fast-scratch` is reserved, in any case. | [Exit codes and errors](#exit-codes-and-errors), [Disk](#disk) |

**No build older than v1.22 MAY be installed while a lease record holds `fast_scratch`** (D257).
A caller that omits the switch and reads no leases made with it gets the same documents as before, except when
it gives the reserved name to `--disk`.

## Changes in v1.20, within v3

**agentspace's v1.20 release lets a lease say which project its host is for, and lets a label be a ticket with a word
behind it** (E1.20-T00a-S03, #0664; D248), so a throwaway host's name in the console says whom it is for and what it is. The
contract's version stays v3, and its schemas keep their `$id`s. **A command line without `--for` and without such a label,
whose output holds no lease made with either, prints what v1.19 printed, to the byte**, but for the help of `create`, the
message of a `--label` that is refused and the warning line of a `pending` lease, below.

| Change | Where | Could fail a v3 schema |
|---|---|---|
| `create --for <project>` says which project the lease's host is for, and goes with every other flag | [`create`](#agentspace-lease-create), [For](#for), [Command lines](#command-lines) | No: an input v3 refused |
| `for`, a new member of the lease document, on every lease made with `--for`, in every state, and on no other | [Fields](#fields) | Yes: the lease and list schemas gain it in place, as `label`. Only a caller that reads a lease made with `--for` can receive it |
| `for`, a new member of the `create` request document, beside any other | [`create`](#agentspace-lease-create), [Schemas](#schemas) | No: an input v3 refused |
| `for`, a new value of the error document's `field`, of `usage` and `invalid_value` alone, with no new case in which `usage` carries `field` | [Exit codes and errors](#exit-codes-and-errors) | Yes: the error schema gains it in place, as `label`. Only a command line with `--for` can receive it |
| `--label` takes a ticket with `-` and a word behind it, as in `0660-win-11`, and the message for any other value says so | [Label](#label), [Messages](#messages) | Yes: `label` has a form more in the lease and list schemas. Only a caller that reads a lease made with such a label can receive it |
| `create`'s help: the usage lines, a `--for` row and the `--label` row | [`create`](#agentspace-lease-create) | No: help is text, not a document |

- **The lease state file gains both too, and a program older than v1.20 refuses a file that holds either**
  ([docs/state.md, What `for` adds](state.md#what-for-adds)). So from the first such lease no older build MAY be installed
  while a record holds one.
- **A host with no `ready` lease is named by its `pending` one's `for` and label** ([`create`](#agentspace-lease-create)).
  Until v1.20 a new host showed its number until its lease was `ready`. No document changes.

**v1.20 also has a `touch` and a `renew` of a `ready` `windows/amd64` lease wait up to 4 minutes for the host**, in place of
90 seconds (E1.20-T01-S07, #0684; D252 A14), since a stopped Windows host takes that long to start. No document, field,
state, error code, reason code or exit code changes. **A caller that gives either command a time limit of its own MUST set
it to 5 minutes or more**, or it ends the command before the host has answered.

| Change | Where | Could fail a v3 schema |
|---|---|---|
| The one ssh connection of a `touch` or a `renew` has 4 minutes on a `windows/amd64` host. On a Linux host it keeps its 90 seconds | [`touch`](#agentspace-lease-touch), [`renew`](#agentspace-lease-renew) | No: no document changes |
| When that time is over, on any platform, the warning line's reason is `the host is still starting. Touch it again in a minute`, where it was `ssh did not end within 90 seconds` | [Output](#output) | No: stderr is text, which a caller MUST NOT parse |
| The help of `renew` and of `touch`: the line about the ssh connection gives both times | [`renew`](#agentspace-lease-renew), [`touch`](#agentspace-lease-touch) | No: help is text, not a document |

**v1.20 also says who tries again while a lease stays `pending`, and has a cause of its own for a region with no
network, for a stack that is stuck and for a machine that AWS could not start** (E1.20-T01-S02, #0679; D252 A1 to A5). This changes no document, schema,
state, error, reason or exit code: a lease that AWS has no host for stays `pending`.

| Change | Where | Could fail a v3 schema |
|---|---|---|
| The one warning line that `get`, `get --wait` and `create --wait` MAY write when they succeed has six forms more: the region for new hosts has no network, the host's stack is stuck in AWS, or AWS could not start the host's machine, at the last try or at an earlier one. Until v1.20 it said that the try failed at one of its steps | [Why a lease stays pending](#why-a-lease-stays-pending) | No: stderr is text, and a success MAY already write a warning line |
| A `--wait` ends at once, before its bound, when it finds that the last try ended for either of the first two, and prints the lease `pending`, exit 0, as for a refused command | [`create`](#agentspace-lease-create), [`get`](#agentspace-lease-get) | No: a document and an exit code v3 already gives |
| The forms that said `a later try can still place it`, `ask again once that is put right` or `ask again later` say that agentspace tries again by itself, and those of the first kind how often | [Why a lease stays pending](#why-a-lease-stays-pending) | No: stderr is text |
| After a try that found no host of the type free, the next is due 1 minute after that one began. After any other try that failed it is 5 minutes, as before | The same | No |

**It also makes the smallest Windows host smaller, gives a lease that names no size the smallest one, and has `create` say
how it read a request, and ask** (E1.20-T01-S08, #0685; D249). **What this part says first, that such a line is answered as in v1.19, does not hold for these: a `create`
that names no size or no platform is answered in another way than in v1.19.** The contract stays v3 on Terry's word
(D249 W8; [Versioning](#versioning)).

| Change | Where | Could fail a v3 schema |
|---|---|---|
| `windows/amd64` takes the size `l` too, with at least 8 vCPUs and 32 GiB, class `m` or `r` there included, but no GPU (D249 W1, W2) | [Size](#size), [Class](#class) | No: a size v3 has |
| The default size is the smallest: `xs`, where it was `m`, and `l` on `windows/amd64`, where it was `xl`. It stays `xl` with `--gpu` and for a resident lease on `windows/amd64`, and `2xl` with `--class c` (D249 W3) | [Size](#size), [`create`](#agentspace-lease-create) | No: a size v3 has. **A caller that names no size gets a smaller host** |
| A plan on `windows/amd64` gets its own size, and `l` at the least, where it got `xl` (D249 W3) | [Plan](#plan) | No: a size v3 has |
| `create` writes one line to stderr first, which says how it read the request (D249 W5) | [Output](#output) | No: it is text, not a document |
| **A `create` that leaves its size or its platform out needs a yes**: it asks at a console, and anywhere else makes no lease and fails with `usage` (D249 W6) | [Output](#output), [Command lines](#command-lines) | No schema, but **it breaks a caller that leaves either out**, which MUST name both, or give `--yes` |
| `-y`, `--yes`, `-f`, `--force`, `-q` and `--quiet`, switches of `create` (D249 W5, W9) | [Command lines](#command-lines) | No: inputs v3 refused |
| The messages of `unsupported_size` on `windows/amd64` and for a class name `l` and 32 GiB | [Fields](#fields) | No: a message is text |
| `create`'s help: the usage lines, its first lines, the `--size`, `--class` and `--plan` rows, the closing paragraph, and a row for each new switch | [`create`](#agentspace-lease-create) | No: help is text, not a document |

## Changes in v1.17, within v3

**agentspace's v1.17 release (#0620) has a disk asked for by its size alone** (E1.17-T01-S02, #0625; D230 X2 to X4, X10;
D234 P3). The contract's version stays v3, and its schemas keep their `$id`s. **A caller that gives `iops=` or `mbps=`
after a disk's GiB is broken by this, and MUST leave them out** (D230 X10): the command fails with `invalid_value` for
`disk`, and no lease is made. **A command line that gives neither prints what v1.16 printed, to the byte, but for the help
of `create`.**

| Change | Where | Could fail a v3 schema |
|---|---|---|
| `create --disk <name>:<GiB>` takes no speed: a part after the GiB whose key is `iops` or `mbps`, in any case and with any value, is refused, with a message of its own | [Disk](#disk), [Messages](#messages) | No schema, but **it breaks a caller that gave either** |
| The two messages for a `--disk` outside its form name `<name>:<GiB>`, or `<letter>:<GiB>`, alone, and the four for a speed's ranges are gone | [Messages](#messages) | No: a message is text |
| A disk of the `create` request document has `name` and `gib` alone, so `iops` and `mbps` are unknown members, `null` too | [`create`](#agentspace-lease-create), [Schemas](#schemas) | Yes: **a request v3 accepted is refused** |
| A disk that is made has 3,000 IOPS and 125 MiB/s, and one that is there keeps the speed it has: a raise gives it more GiB alone (D230 X2, X4) | [Disk](#disk) | No: no document changes |
| `disks[].iops` and `disks[].mbps` are in the lease document only for a lease made before v1.17 that was given them, and no program acts on them | [Fields](#fields) | No: the lease and list schemas keep both |
| `create`'s help: the usage line that names `--disk`, and the `--disk` row | [`create`](#agentspace-lease-create) | No: help is text, not a document |

## Changes in v1.16, within v3

**agentspace's v1.16 release (#0543) lets a lease say how much memory it needs, and which disks, within contract
v3** (E1.16-T01-S06, #0606; D217, D218, D219), and halves the memory a Linux size has from `s` up (E1.16-T02-S01, #0608;
D217 M1). The contract's version stays v3, and its schemas keep their `$id`s. **A
command line with none of `--memory`, `--disk`, `--plan` and `--epic`, whose output holds no lease made with any of them,
prints what v1.15 printed, to the byte**, but for the help of `create`, and for the warning line and the earlier end of a `--wait` that
#0542 adds, as said below.

**From #0608 `--memory` is served, on every platform** ([Memory](#memory)): the lease gets compute with its size's vCPUs and at
least that memory, or is `unsatisfiable` when no such compute exists.

**A Linux size has half the memory it had, from `s` up, and a caller that needs what it had MUST ask for it** (D217 M1, M6;
#0608): 2 GiB for each vCPU, where it was 4. `--memory 8` at `s`, 16 at `m`, 32 at `l`, 64 at `xl`, 128 at `2xl` and 256 at
`4xl` each ask for what the size gave until then. `xs`, and every size on `windows/amd64`, are as they were. **It fails no
v3 schema**, since `size` is the same text, and it breaks no lease that is `ready`. A project's next lease on compute that no
lease holds changes that compute to what is asked.

**A lease made with a plan asks for its memory by itself** (D217 M4), so it gets no less than it did, and it now has
`memory_gib` ([Plan](#plan)).

**`--disk` is served from #0609**: the lease is `ready` only once each of its disks is on the host
([Disk](#disk)).

| Change | Where | Could fail a v3 schema |
|---|---|---|
| `create --memory <GiB>` asks for memory, at the least, on any platform, and goes with every other flag but `--class` (D217 M2, M5) | [`create`](#agentspace-lease-create), [Memory](#memory), [Command lines](#command-lines) | No: an input v3 refused |
| `create --disk <name>:<GiB>[,iops=<n>][,mbps=<n>]`, up to four times, asks for a disk, by a name, or on Windows by a letter, and goes with every other flag (D217 K1, D219 N1) | [`create`](#agentspace-lease-create), [Disk](#disk), [Command lines](#command-lines) | No: an input v3 refused |
| `memory_gib` and `disks`, new members of the lease document, each on every lease made with its flag, in every state, and `memory_gib` on every lease made with a plan that a size holds too, from #0608 | [Fields](#fields) | Yes: the lease and list schemas gain them in place, as `gpu`. Only a caller that reads a lease made with `--memory`, `--disk` or a plan can receive one |
| A size on `linux/arm64` and `linux/amd64` asks for 2 GiB of memory for each vCPU, where from `s` up it asked for 4 (#0608) | [Size](#size) | No: no document names a size's memory |
| `unsupported_memory` and `unsupported_disk`, new reason codes, between `unsupported_size` and `plan_too_large`, so a lease has up to 6 reasons | [Fields](#fields) | Yes: the lease and list schemas gain them in place, by the same rule. Only a caller that reads a lease made with either flag can receive one |
| `memory_gib` and `disks`, new members of the `create` request document, and its schema's refusal of `memory_gib` beside a `class` | [`create`](#agentspace-lease-create), [Schemas](#schemas) | No: an input v3 refused |
| `memory` and `disk`, new values of the error document's `field`, of `usage` and `invalid_value` alone, and two new cases in which `usage` carries `field`, twenty-six in all | [Exit codes and errors](#exit-codes-and-errors) | Yes: the error schema gains them in place, as `gpu`. Only a command line with either flag can receive one |
| `create`'s help: a usage line, a `--memory` row, a `--disk` row and a line of the closing paragraph | [`create`](#agentspace-lease-create) | No: help is text, not a document |

- **The lease state file gains both members too, and a program older than v1.16 refuses a file that holds either**
  ([docs/state.md, What a lease's memory and disks add](state.md#what-a-leases-memory-and-disks-add); D206 G2). So
  from the first lease made with `--memory` or `--disk`, no older build MAY be installed while a record holds one. **From
  #0608 the first lease made with a plan does the same**, with neither flag given, since its record has `memory_gib`.

**v1.16 also says when a lease stays `pending` because AWS refused the host's stack** (E1.16-T01-S02, #0542; D215 R1,
R2). This changes no document, schema, state, error or exit code.

| Change | Where | Could fail a v3 schema |
|---|---|---|
| The one warning line that `get`, `get --wait` and `create --wait` MAY write when they succeed has two forms more: AWS refused the stack of the lease's host, or the role agentspace makes stacks with could not be taken, at the last try or at an earlier one. Until v1.16 it said that the try failed at its `deploy` step | [Why a lease stays pending](#why-a-lease-stays-pending) | No: stderr is text, and a success MAY already write a warning line |
| A `--wait` ends at once, before its bound, when it finds that the last try ended so, and prints the lease `pending`, exit 0, as for a refused command | [`create`](#agentspace-lease-create), [`get`](#agentspace-lease-get) | No: a document and an exit code v3 already gives |
| That line has four forms more for a lease that asked for disks (E1.16-T02-S02, #0609; D217 K6): a disk that could not be made or mounted, one AWS has not finished changing, one that has had AWS's four changes in 24 hours, and an earlier try that failed for a disk. A lease that asked for none is never told of one | [Why a lease stays pending](#why-a-lease-stays-pending) | No: stderr is text |
| A `--wait` ends at once when AWS will not change one of the lease's own disks yet | The same two | No: as above |

## Changes in v1.15, within v3

**agentspace's v1.15 release (#0536) lets a lease ask for a GPU, or for a class, within contract v3**
(E1.15-T01-S01, #0544, and E1.15-T01-S02, #0545; D206 G1 to G6, N3; the class by E1.15-T02-S12, #0574; D206
G4c; class `r`, and a size as a minimum, by E1.15-T02-S18, #0594; D206 G4f). **It also lets a lease say what its host is for, with a label** (E1.15-T02-S15, #0586; D210 Y9).
The contract's version stays v3, and its schemas keep their `$id`s. **A command line with none of
`--gpu`, `--class` and `--label`, whose output holds no lease made with any of them, prints what v1.14 printed, to the
byte**, but for the help of `create`, `renew` and `touch`, for the warning that a
`touch` or a `renew` of a `windows/amd64` lease MAY now write, as said below, and for a `create` on
`windows/amd64`, whose sizes changed (E1.15-T02-S11, #0573; D206 G4b).

| Change | Where | Could fail a v3 schema |
|---|---|---|
| `create --gpu <model>`, with `l4` or `l40s`, asks for a GPU of that model (D206 G1) | [`create`](#agentspace-lease-create), [GPU](#gpu), [Command lines](#command-lines) | No: an input v3 refused |
| `gpu`, a new member of the lease document, on every lease made with `--gpu`, in every state, and on no other (D206 G2) | [Fields](#fields) | Yes: the lease and list schemas gain it in place, by D206 G2's ruling. Only a caller that reads a lease made with `--gpu` can receive it |
| `gpu`, a new member of the `create` request document, and its schema's refusals of it beside a `plan`, `board`, `epic` or a `resident` of `true` | [`create`](#agentspace-lease-create), [Schemas](#schemas) | No: an input v3 refused |
| `gpu`, a new value of the error document's `field`, of `usage` and `invalid_value` alone, and two new cases in which `usage` carries `field` | [Exit codes and errors](#exit-codes-and-errors) | Yes: the error schema gains it in place, by the same ruling. Only a command line with `--gpu` can receive it |
| `--resident` with `--gpu` is a `usage` error with `field` `resident`, as each of `--resident`'s other pairs is | [Command lines](#command-lines) | No: an input v3 refused |
| A lease that asks for a GPU on a platform other than `windows/amd64` is `unsatisfiable` with `unsupported_platform`, and at a size other than `xl`, `2xl` or `4xl` with `unsupported_size`, each with a message of its own that says what to ask for (D206 G3) | [Fields](#fields), [GPU](#gpu) | No: codes v3 has, and a message is text |
| A lease that asks for a GPU is `unsatisfiable` with `no_capacity` when the GPU cannot be had, with three messages of its own, one of which names a zone (D206 G5, G6, N3) | [Fields](#fields) | No: a code v3 has, and a message is text |
| A lease that asks for a GPU is `pending` on compute in use until a full setup of that compute has succeeded (D206 N3) | [A host's life follows its leases](#a-hosts-life-follows-its-leases) | No: a state v3 has |
| `windows/amd64` takes the sizes `xl`, `2xl` and `4xl` alone, with a GPU or without, since every Windows host has at least 64 GiB of memory; `s`, `m` and `l` there are now `unsatisfiable` with `unsupported_size`, as `xs` was, with a message of its own (D206 G4b, #0573) | [Size](#size), [GPU](#gpu), [Fields](#fields) | No: a code v3 has, and a message is text |
| The default size is `xl` on `windows/amd64`, `--resident` included, and with `--gpu`; a plan there gets `xl` at least (D206 G4a, G4b, #0573) | [Size](#size), [Plan](#plan), [`create`](#agentspace-lease-create) | Yes, for a resident lease alone: `xl` is a size a resident lease on `windows/amd64` now has, and the lease and list schemas take it in place. No other lease's |
| `create --class <class>`, with `c`, `m` or `r`, asks for a class: how much memory the lease has at the least, beside its size's vCPUs (D206 G4c, #0574; D206 G4f, #0594) | [`create`](#agentspace-lease-create), [Class](#class), [Command lines](#command-lines) | No: an input v3 refused |
| `class`, a new member of the lease document, on every lease made with `--class`, in every state, and on no other (D206 G4c) | [Fields](#fields) | Yes: the lease and list schemas gain it in place, as `gpu`. Only a caller that reads a lease made with `--class` can receive it |
| `class`, a new member of the `create` request document, and its schema's refusals of it beside a `gpu`, `plan`, `board`, `epic` or a `resident` of `true` | [`create`](#agentspace-lease-create), [Schemas](#schemas) | No: an input v3 refused |
| `class`, a new value of the error document's `field`, of `usage` and `invalid_value` alone, and two new cases in which `usage` carries `field`, twenty-four in all with the GPU's | [Exit codes and errors](#exit-codes-and-errors) | Yes: the error schema gains it in place, as `gpu`. Only a command line with `--class` can receive it |
| A lease that asks for a class on a platform other than `windows/amd64` is `unsatisfiable` with `unsupported_platform`, and one that asks for class `c` at a size other than `2xl` or `4xl`, or for class `r` at one other than `xl`, `2xl` or `4xl`, with `unsupported_size`, each with a message of its own (D206 G4c, G4f) | [Fields](#fields), [Class](#class) | No: codes v3 has, and a message is text |
| A lease that asks for a class, and that compute in use has the vCPUs for and not the memory, is `unsatisfiable` with `no_capacity`, with a message of its own (D206 G4c, G4f) | [Fields](#fields) | No: a code v3 has, and a message is text |
| The default size with `--class c` is `2xl` (D206 G4c) | [Size](#size), [Class](#class) | No: a size v3 has |
| On `windows/amd64` the sizes `2xl` and `4xl` are at least 64 GiB and 128 GiB of memory, with the vCPUs they have on Linux, so a lease that asks for no class is met there by compute with less memory than one of class `m` (D206 G4f, #0594) | [Size](#size), [Class](#class) | No: a size v3 has, and no document says what memory the compute has |
| `4xl`, at least 64 vCPUs and 256 GiB, is a supported size on all three platforms, with a GPU too, and at least 128 GiB on `windows/amd64` (D206 G4f), asked with `--size`; a plan never picks it (D206 G4d, #0575) | [Size](#size), [GPU](#gpu), [Class](#class), [Plan](#plan) | No: supporting a size the contract answered `unsatisfiable`. `size` is a pattern in every schema |
| The messages of `unsupported_size` name `4xl` (D206 G4d) | [Fields](#fields) | No: a message is text, and no caller parses one |
| `create --label <text>`, a ticket or a keyword, says what the lease's host is for (D210 Y9, #0586) | [`create`](#agentspace-lease-create), [Label](#label), [Command lines](#command-lines) | No: an input v3 refused |
| `label`, a new member of the lease document, on every lease made with `--label`, in every state, and on no other (D210 Y9) | [Fields](#fields) | Yes: the lease and list schemas gain it in place, as `gpu`. Only a caller that reads a lease made with `--label` can receive it |
| `label`, a new member of the `create` request document, beside any other | [`create`](#agentspace-lease-create), [Schemas](#schemas) | No: an input v3 refused |
| `label`, a new value of the error document's `field`, of `usage` and `invalid_value` alone, with no new case in which `usage` carries `field` | [Exit codes and errors](#exit-codes-and-errors) | Yes: the error schema gains it in place, as `gpu`. Only a command line with `--label` can receive it |
| `create`'s help: the usage lines, a `--gpu` row, a `--class` row, a `--label` row, the `--size`, `--plan` and `--resident` rows, and the closing paragraph | [`create`](#agentspace-lease-create) | No: help is text, not a document |

- **The lease state file gains the member too, and a program older than v1.15 refuses a file that holds
  it** ([docs/state.md, What a GPU lease adds](state.md#what-a-gpu-lease-adds); D206 G2a). **The same holds
  of `class`**, which a build of v1.15 made before #0574 refuses too
  ([What a class lease adds](state.md#what-a-class-lease-adds)), **and of `label`**, which one made before #0586
  refuses too ([What a label adds](state.md#what-a-label-adds)).

**v1.15 also makes a `touch` and a `renew` of a `ready` `windows/amd64` lease reach its host**
(E1.15-T02-S03, #0555; D206 W4, W4a), as v1.08 did for a Linux host. No document, field, state, error
code, reason code or exit code changes. On such a lease the two commands now take as long as the
connection does, up to 90 seconds, from v1.20 up to 4 minutes, and MAY write the warning line to stderr.

**v1.15 also names a lease's host in the backend's console** (E1.15-T02-S14, #0585; D210 Y4). A `create` whose lease is
`ready` makes one call more, which takes up to 10 seconds, and MAY write one warning line to stderr
([Output](#output)). No document, field, state, error code, reason code or exit code changes.

| Change | Where | Could fail a v3 schema |
|---|---|---|
| `touch` and `renew` of a `ready` `windows/amd64` lease make one ssh connection to the lease's host, which runs the host's own stamp program, and starts the host if it is stopped | [`touch`](#agentspace-lease-touch), [`renew`](#agentspace-lease-renew) | No: no document changes |
| The help of `renew` and of `touch`: the line about the ssh connection no longer names a Linux host alone | [`renew`](#agentspace-lease-renew), [`touch`](#agentspace-lease-touch) | No: help is text, not a document |

## Changes in v1.14, within v3

**agentspace's v1.14 release (#0499) says why a lease stays `pending`, whatever the reason, all within contract
v3** (E1.14-T02-S03, #0532; D197 W3 to W5). The contract's version stays v3. No document, schema, state, error
or exit code changes.

| Change | Where | Could fail a v3 schema |
|---|---|---|
| The one warning line that `get`, `get --wait` and `create --wait` MAY write when they succeed now tells every cause that agentspace knows of, not a refusal alone: a try that failed, one that failed before the present one, one that could not be started, and a project or a record that only a person can put right. The refusal's own line is byte for byte v1.13's | [Output](#output) | No: stderr is text, and a success MAY already write a warning line |
| Such a command writes that line as it ends, for how things stand then, and at most once | [Output](#output) | No, as above |
| A `--wait` also ends before its bound when two polls in a row find the same one of three things: a project that is not on the project list, a project that is not approved for the lease's platform, or host records or a project list that could not be read. It prints the lease `pending`, exit 0, as a refusal's does | [`create`](#agentspace-lease-create), [`get`](#agentspace-lease-get) | No: a document and an exit code v3 already gives |

## Changes in v1.13, within v3

**agentspace's v1.13 release (#0508) adds `agentspace project create`, makes a `create` for a project
agentspace does not know fail at once, and supports a sixth size, `2xl`, all within contract v3.** The contract's version stays v3, and its
schemas keep their `$id`s.
- **`agentspace project create`** (E1.13-T01-S06, #0510; D191 P1 to P7) adds a project to the projects that
  may have a host made, which until v1.13 only a person did, and has the project's GitHub token stored. No
  lease command, lease document, state, error code or exit code changes with it.
- **The error code `unknown_project`, with exit 3** (E1.13-T01-S07, #0515; D191 U1 to U4), is what a
  `create` for a project agentspace does not know fails with. Until v1.13 such a `create` exited 0 with an
  `unsatisfiable` lease, whose reason was `no_capacity`, so a mistyped name looked like a lease that was
  made. The error's document carries `code`, `message` and `field`, which is always `project` (architect,
  2026-12-23, for v1.13-T01, pin U1). No lease document, state or reason code changes with it.
- **The size `2xl`, at least 32 vCPUs and 128 GiB** (E1.13-T01-S08, #0518; D193), is supported on all
  three platforms and asked for by name, with `--size`; no plan picks it. `size` is a pattern in every
  schema, so no schema changes.

| Change | Where | Could fail a v3 schema |
|---|---|---|
| `agentspace project create <name>`, a new command, adds a project to [the project list](state.md#the-project-list) and has its GitHub token stored (D191 P1 to P7) | [`project create`](#agentspace-project-create) | No: an input v3 refused, and a document of its own |
| `project-create.output.schema.json`, the schema of its document | [Schemas](#schemas) | No: a new schema |
| `repository`, a new value of the error document's `field`, of `usage` and `invalid_value` alone, and three new cases in which `usage` carries `field`, twenty in all | [Exit codes and errors](#exit-codes-and-errors) | Yes: v3's `field` was an enum of thirteen until v1.13, and the error schema gains `repository` in place. Only a caller that runs `project create`, written for v1.13, can receive it |
| At a console, and only there, `project create` has the project's token read from the console; every other command still reads no standard input and never prompts | [The program](#the-program), [`project create`](#agentspace-project-create) | No |
| `project create` MAY write one line to stderr when it succeeds, which says that the token is missing and which command stores it | [Output](#output) | No: stderr is text, and a success MAY already write a warning line |
| The help of `agentspace` gains a `project` row and a last line, and `agentspace project` and `project create` have their own help | [`agentspace`](#agentspace), [`agentspace project`](#agentspace-project) | No: help is text, not a document |
| A `create` for a project that is not on the project list, and has no host on the lease's platform, fails with `unknown_project`, exit 3, before the sign-in is checked, and records nothing. It answered an `unsatisfiable` lease with `no_capacity`, exit 0, and that message is gone (D191 U1, U2) | [The project check](#the-project-check), [Exit codes and errors](#exit-codes-and-errors), [Fields](#fields) | Yes: v3's `code` was an enum of seven until v1.13, and the error schema gains `unknown_project` in place, by D191 U4's ruling |
| Such a `create` is refused before its platform, profile, size and plan are judged: it no longer gets an `unsatisfiable` lease with an `unsupported_*` reason or `plan_too_large` (architect, 2026-12-23, for v1.13-T01, pin N3) | [The project check](#the-project-check) | Yes, as above |
| The `unknown_project` message, worded exactly, names the command that creates a project | [Messages](#messages) | No: a message is text |
| The help of `agentspace lease`: exit code 3's line | [`agentspace lease`](#agentspace-lease) | No: help is text, not a document |
| `2xl`, at least 32 vCPUs and 128 GiB, is a supported size on all three platforms, asked with `--size`; a plan never picks it (D193 X1, X3) | [Size](#size), [Plan](#plan) | No: supporting a size the contract answered `unsatisfiable` |
| The messages of `unsupported_size` and of `plan_too_large` name `2xl` and no longer call `xl` the largest size (D193 X3, X7) | [Fields](#fields) | No: a message is text, and no caller parses one |
| `lease create`'s help: the `--size` row, now three lines, and the closing paragraph (D193 X7) | [`create`](#agentspace-lease-create) | No: help is text, not a document |
| `get`, `get --wait` and `create --wait` MAY write one warning line to stderr when they succeed, which says that the lease stays `pending` because AWS refused a command that sets its host up (E1.13-T01-S05, #0509; D195 R4) | [Output](#output) | No: stderr is text, and a success MAY already write a warning line |
| A `--wait` ends at once, before its bound, when it finds that refusal, and prints the lease `pending`, exit 0: the one exception to the rule that a wait never ends before its bound (D195 R4) | [`create`](#agentspace-lease-create), [`get`](#agentspace-lease-get) | No: a document and an exit code v3 already gives |

- **A project with a host on the lease's platform is served as before, listed or not, and a listed project
  whose platform is not approved still gets its `unsatisfiable` lease**, with `no_capacity` and its message
  unchanged (D191 U3).
- **No other command makes the project check.** `get`, `list`, `renew`, `touch` and `release` make none, so a
  lease of a project that has left the list can still be seen, kept and given up.

## Changes in v1.12, within v3

**agentspace's v1.12 release (#0501) makes a lease command fail at once when the caller's AWS sign-in
has expired or is missing, within contract v3** (E1.12-T01-S01, #0502; D187, D188). Until v1.12 such a
`create` recorded a `pending` lease whose compute could never be made, and its `--wait` waited for it.
**One error code, `sign_in_expired`, with exit 1, is added**, and its document carries `code` and
`message` alone (architect, 2026-12-22, for v1.12-T01, pin P7). No lease document, field, state or reason
code changes; the contract's version stays v3, and its schemas keep their `$id`s.

| Change | Where | Could fail a v3 schema |
|---|---|---|
| Every `create`, `renew` and `touch`, and every `--wait`, checks that the caller's sign-in works before it reads or writes the lease records, whatever the lease's state would be (D188 L2). One whose sign-in has expired or is missing fails with `sign_in_expired`, exit 1, and writes nothing | [The sign-in check](#the-sign-in-check), [Exit codes and errors](#exit-codes-and-errors) | Yes: v3's `code` was an enum of six until v1.12, and the error schema gains `sign_in_expired` in place, by D188 L4's ruling |
| A `--wait` checks again after a poll's sleep once 20 seconds have passed since its last check, and ends with the same code when the sign-in expires while it waits: `create --wait` releases the lease it made, and `get --wait` leaves its lease as it is (D187 F4, D188 L3) | [The sign-in check](#the-sign-in-check), [`create`](#agentspace-lease-create), [`get`](#agentspace-lease-get) | Yes, as above |
| A `sign_in_expired` message names AWS and the command that signs in, an exception to D1 (D187 F5) | [Messages](#messages) | No: a message is text |
| `AGENTSPACE_AWS_CMD`, a check's variable that names the program the sign-in check starts; a caller in normal use MUST NOT set it | [Environment](#environment) | No |
| The help of `agentspace lease`: exit code 1's line | [`agentspace lease`](#agentspace-lease) | No: help is text, not a document |

- **`get` without `--wait`, `list`, `release` and every help MUST make no such check** (D188 L2), so a
  lease can always be seen and given up. A command line refused for its usage or its values makes none
  either.
- **Nothing else changes.** With a sign-in that works, or one that could not be checked, every command
  prints what v1.11 printed for the same leases.

## Changes in v1.08, within v3

**agentspace's v1.08 release (#0453) makes a `touch` and a `renew` of a `ready` lease on a Linux host
reach the host, within contract v3** (E1.08-T01-S02, #0469; D171 G4, D172 K6). Each now makes one
bounded ssh connection to the lease's host once its record is written, so that the host's own proof
file is stamped, and a host that is stopped is started. **No document, field, state, error code,
reason code or exit code is added or removed, and no member of a lease document changes its
meaning**; the contract's version stays v3, and its schemas keep their `$id`s. A failed connection
is one warning line on stderr, which a caller MUST NOT read as a failure.

| Change | Where | Could fail a v3 schema |
|---|---|---|
| `touch` of a `ready` lease whose platform starts with `linux/`, and `renew`, once the record is written and the lease state lock is free, make one ssh connection to the lease's `ssh.host_alias`, for up to 90 seconds, which stamps the host's proof file and starts the host if it is stopped (D171 G4, D172 K6) | [`touch`](#agentspace-lease-touch), [`renew`](#agentspace-lease-renew), [Concurrency and atomicity](#concurrency-and-atomicity) | No: no document changes |
| A host that cannot be reached is one warning line on stderr, `agentspace lease <touch or renew>: warning: The lease's host could not be reached: <why>. Its proof of life is recorded on this machine only.`, with the exit code and the document unchanged (D172 K6) | [Output](#output), [`touch`](#agentspace-lease-touch), [`renew`](#agentspace-lease-renew) | No: stderr is text, and a success MAY already write a warning line |
| A `pending` lease, which has no host alias yet, and, until v1.15 ([Changes in v1.15](#changes-in-v115-within-v3)), a `windows/amd64` lease start no connection, so a `touch` of either still records proof on the caller's machine only, which holds off the keeper's release and not the host's own stop (D171 G4, D172 K6) | [`touch`](#agentspace-lease-touch) | No |
| `AGENTSPACE_SSH_CMD`, a check's variable that names the ssh a `touch` or a `renew` starts in place of Windows OpenSSH's; a caller in normal use MUST NOT set it (D172 K7) | [Environment](#environment) | No |
| The help of `renew` gains two lines, and the help of `touch` replaces two lines with four | [`renew`](#agentspace-lease-renew), [`touch`](#agentspace-lease-touch) | No: help is text, not a document |

- **Nothing else changes.** A `create`, `get`, `release` and `list` start no ssh of their own, and a
  `create` still reaches no host.
- **The connection changes what a `touch` is for**: from v1.08 a `touch` or `renew` of a `ready`
  lease on a Linux host is proof of life on the host too, so it holds off the host's own proof stop
  (D153 F14) for an hour, as it holds off the keeper's release
  ([`touch`](#agentspace-lease-touch)).

## Changes in v1.05, within v3

**agentspace's v1.05 release (#0434) changes what `ready` promises, and adds `--wait` and `lease
touch`, within contract v3** (D153 F1, F2, F7 and F11, D156 T1, T4 to T6 and T10). **A lease is
`ready` only when its host takes SSH now**: running, its boot-time patch run finished. So a
project's first live lease on an existing host, which `create` answered `ready` at once before
v1.05 whether or not the host was running, is now answered `pending` while the host is started,
and becomes `ready` when it takes SSH. **A caller that handles `pending`, as v3 already requires
([States](#states)), needs no change.** No state, error code, reason code or exit code is added
or removed, and no member of a lease document is added or changes its meaning; the contract's
version stays v3, and its schemas keep their `$id`s.

| Change | Where | Could fail a v3 schema |
|---|---|---|
| `ready` means the host takes SSH now, not that a connection is expected to succeed after a start of a few minutes (D153 F1) | [States](#states), [A host's life follows its leases](#a-hosts-life-follows-its-leases) | No: no document changes |
| A project's first live lease on an existing host, at exactly the host's size, is answered `pending`, not `ready`, while no other live `ready` lease of the project on its platform holds the host, and becomes `ready` once the host is started (D153 F1, D156 T4) | [States](#states), [A host's life follows its leases](#a-hosts-life-follows-its-leases), [docs/driver.md](driver.md#on-a-ready-host) | No: `pending` is a state v3 has |
| `create --wait` and `get --wait`, a switch that takes no value, poll a `pending` lease as `get` does, outside the lease state lock, until it is no longer `pending` or more than 30 minutes have passed, never ending before them, then print it as it stands (D153 F2, D156 T12) | [`create`](#agentspace-lease-create), [`get`](#agentspace-lease-get), [Command lines](#command-lines) | No: an input v3 refused, and documents v3 printed |
| `wait`, a new value of the error document's `field`, of `usage` alone: `--wait` given a value, or given twice; one new case in which `usage` carries `field`, seventeen in all (D156 T5) | [Command lines](#command-lines), [Exit codes and errors](#exit-codes-and-errors) | Yes: v3's `field` was an enum of twelve until v1.05, and the error schema gains `wait` in place. Only a caller that gives `--wait`, written for v1.05, can receive it |
| `AGENTSPACE_WAIT_SECONDS`, a check's variable that bounds `--wait` in place of 30 minutes; a caller in normal use MUST NOT set it, and a value outside 1 to 1800, or not whole seconds, is read as unset (D156 T6) | [Environment](#environment) | No |
| The help of `create` and `get`: a `--wait` row, the usage line, and `create`'s line that begins `A pending lease` | [`create`](#agentspace-lease-create), [`get`](#agentspace-lease-get) | No: help is text, not a document |
| `agentspace lease touch <id>`, a new subcommand, records proof of life for a live lease's host as the time `touched_at` in the lease's record, which only the lease state file holds and no output carries; `create` writes it as its `created_at`, and `renew` as the renew's time (D153 F11, D156 T10) | [`touch`](#agentspace-lease-touch), [docs/state.md](state.md#what-a-recorded-touch-adds) | No: an input v3 refused, and the lease document v3 printed |
| `invalid_state` from `touch`, for a lease that is `expired`, `released` or `unsatisfiable`, and `not_found` for no such lease (D156 T10) | [`touch`](#agentspace-lease-touch), [Exit codes and errors](#exit-codes-and-errors) | No: codes v3 has |
| The help of `agentspace lease` gains a `touch` row, and `touch` has its own help | [`agentspace lease`](#agentspace-lease), [`touch`](#agentspace-lease-touch) | No: help is text, not a document |
| A `release` that leaves a project with no live lease on its platform, on a host whose record is `ready`, also asks the host's stop, started in the background and never waited for, so a host nobody wants is not left running; the release's document, exit code and output are unchanged (D153 F3, D158 U1 to U3 and U6) | [`release`](#agentspace-lease-release) | No: no document changes |

- **A caller reads [docs/using-agentspace.md](using-agentspace.md)** for how `--wait`, `touch` and a
  release are used from a project; this section says what changed in the contract, and
  that guide how a project works with it.
- **Nothing else changes.** A command line without `--wait`, `touch` excepted, prints what v1.2
  printed for the same leases, but for the help of `agentspace lease`, `create` and `get`; what
  changes is when a lease is answered `ready`.
- **The touch request schema, `lease-touch.input.schema.json`, is new**, and the v3 CLI never reads
  it, as it reads no request schema ([Schemas](#schemas)).
- **The create request schema is unchanged.** `--wait` asks how the command waits, not what the
  lease is, so the request document has no `wait` member, and the schema still refuses one.
- **The error schema keeps v3's `$id`.** D156 T5 adds `wait` to its `field` enum in place, with the
  rule that only `usage` names it, as only `usage` names `resident`.

## Changes from v2

**Contract v3, as agentspace's v1.2 release (#0331) makes it, adds to contract v2, and changes no
document or error a caller sees while it gives no `--resident` and reads no lease made with it**
(D138 R1 to R3, as D139 E2 amended R1; D138 R3 as the architect ruled it for #0352, 2026-12-05). It
adds a resident lease: `create --resident` makes a long-lived lease, such as the architect's own,
that a later idle backstop can tell apart from a turn's (#0330). `create`'s help changes too, which
is text, not a document ([Versioning](#versioning)). The contract's version and agentspace's
release are two numbers, kept apart (D26). Why each change makes a new version, and what v3 keeps
of v2, are in [Versioning](#versioning).

| Change | Where | Could fail a v2 schema |
|---|---|---|
| `create --resident`, a switch that takes no value, makes a resident lease (D138 R1; architect, 2026-12-05, for v1.2-T04, pin P1) | [`create`](#agentspace-lease-create), [Command lines](#command-lines) | No: an input v2 refused |
| A resident lease's size is `xs` by default, and MAY be `m`; any other `--size` is a `usage` error (D139 E2, amending D138 R1; architect, 2026-12-05, for v1.2-T04, pins P3 and P4) | [Size](#size), [Command lines](#command-lines) | No: an input v2 refused, and sizes v2 printed |
| A resident lease's TTL is 24 hours by default, the range's top; `--ttl` applies within the range, and every other default is unchanged (D138 R1, D24; architect, 2026-12-05, for v1.2-T04, pin P5) | [TTL](#ttl) | No: a TTL in v2's range |
| `resident`, a new member of the `create` request document, and the create request schema's refusals of it beside a `plan`, `board`, `epic` or another size (D138 R1, D139 E2) | [`create`](#agentspace-lease-create), [Schemas](#schemas) | No: an input v2 refused |
| `resident`, a new value of the error document's `field`, of `usage` alone: `--resident` given a value, given twice, with `--plan`, `--board` or `--epic`, or with a `--size` other than `xs` or `m`, in either order (architect, 2026-12-05, for v1.2-T04, pins P1 to P3) | [Command lines](#command-lines), [Exit codes and errors](#exit-codes-and-errors) | Yes: v2's `field` is an enum of eleven |
| Three new cases in which `usage` carries `field`, sixteen in all, and `field` `resident` for `--resident` given twice (architect, 2026-12-05, for v1.2-T04, pins P1 to P3) | [Exit codes and errors](#exit-codes-and-errors) | Yes, through the new `field` value; which cases carry `field` is checked by conformance, since no schema can |
| `resident`, a new member of a resident lease's document, always `true`, in every state, printed by `create`, `get`, `renew`, `release` and `list` (D138 R2 and R3; architect, 2026-12-05, for v1.2-T04, pins P6 and P7) | [Fields](#fields) | Yes: v2's lease and list schemas allow no member they do not list |
| `create`'s help: its usage line's third line, a `--resident` row, and the line that begins `In v3 only`, which began `In v2 only` (architect, 2026-12-05, for v1.2-T04, pin P1; D138 R3, ruled for #0352) | [`create`](#agentspace-lease-create) | No: help is text, not a document |
| Every schema's `$id` carries `v3`, and every schema's title says contract v3 (D138 R3, ruled for #0352) | [Schemas](#schemas) | No: no document carries an `$id` |
| v2's schemas and samples are kept unchanged, as v1.0 left them, under `schemas/v2/` and `schemas/v2/samples/` (D138 R3, ruled for #0352) | [Schemas](#schemas) | No |

- **Nothing else changes.** No command, state, exit code, error code or reason code is added or
  removed, and no member of v2's documents changes its meaning for a lease made without
  `--resident`. **A command line without `--resident`, when no lease its output shows is resident,
  prints what v1.0 printed, byte for byte, but for `create`'s help**, and validates against v2's
  schemas as v1.0 left them ([Versioning](#versioning), "What v3 keeps of v2").
- **`resident` is never `false`.** A lease that is not resident has no `resident` member, so every
  record and document written before v1.2 stays valid unchanged, and a reader MUST read a missing
  member as not resident (architect, 2026-12-05, for v1.2-T04, pin P6).
- **Readers MUST NOT depend on member order** ([Output](#output); architect, 2026-12-05, for v1.2-T04, pin P6). `resident`
  stands right after `size`, where a plan lease's `sized_for` stands, since no lease has both.
- **`renew` keeps `resident` as `create` wrote it**, and its TTL's default is still the lease's own
  `ttl_seconds`; `release` keeps it in the released lease; nothing adds or removes it after
  `create` (architect, 2026-12-05, for v1.2-T04, pin P7).
- **The lease state file's schema is not part of this contract**, and gains `resident` too: a
  program built before v1.2 refuses a state file that holds it ([docs/state.md, What a resident
  lease adds](state.md#what-a-resident-lease-adds)).

## Changes in v1.0, within v2

**agentspace's v1.0 release (#0053) keeps contract v2** (D93, D131). It supports a fifth size,
`xs`, on the two Linux platforms, and sizes a plan by a footprint fitted on measured turns. No
schema's validation, version or `$id` changes: a lease's `size` is a pattern, so `xs` is a value
every v2 schema already admits, and the footprint is not part of the contract
([Versioning](#versioning)).

| Change | Where | Could fail a v2 schema as v0.12 left it |
|---|---|---|
| `xs`, at least 2 vCPUs and 4 GiB, is a supported size on `linux/arm64` and `linux/amd64`, for a long-lived lease whose sessions build nothing, such as a resident architect's between turns; on `windows/amd64` it is `unsatisfiable` with `unsupported_size` (D131; architect, 2026-12-01, for v1.0-T03, ruling R3) | [Size](#size) | No: supporting a size the contract answered `unsatisfiable` |
| On a platform agentspace does not support, `unsupported_size` is listed beside `unsupported_platform` only for a size no supported platform supports, so `windows/arm64` with size `xs` lists `unsupported_platform` alone, as it does with `l` (D131, as v0.12-T01's pin P2 does for a profile) | [Size](#size) | No: one reason fewer, of codes v0 had |
| `unsupported_size`'s message names `xs` and the platforms that take it (D131; architect, 2026-12-01, for v1.0-T03, ruling R3) | [Fields](#fields) | No: a message is text, and no caller parses one |
| A plan is sized by agentspace's footprint F1 in place of D73's, with at least `m` for a turn of 3 or more agents at once and never `xs`, and 32 agents at once stays the most a turn can have (D131) | [Plan](#plan) | No: the footprint is not part of the contract, and a plan's `size` is one of the sizes v0.12 gave |
| `create`'s help: the `--size` row, the `--plan` row, and the line that begins `In v2 only` (D131; architect, 2026-12-01, for v1.0-T03, rulings R3 and R7) | [`create`](#agentspace-lease-create) | No: help is text, not a document |

- **Nothing else changes.** No command, flag, state, exit code, error code, reason code, output
  member or `field` value is added or removed, and no schema changes. A command line that gives
  no plan and whose normalized size is not `xs` gets the state and reason codes that v0.12 gave
  it, and only its `unsupported_size` message can differ. A plan MAY get another size than v0.12
  gave it, as a new footprint always could ([Versioning](#versioning)).
- **Every document v1.0 prints validates against v2's schemas as v0.12 left them.** The size
  `xs` also matches the `size` pattern of v1's and v0's lease schemas, which is v2's.

## Changes in v0.12, within v2

**agentspace's v0.12 release (#0051) keeps contract v2** (D93). It supports two more platforms and
a second profile, which the contract answered `unsatisfiable` before, and no schema's validation,
version or `$id` changes: `schemas/` stays v2's, with no copy under `schemas/v2/` until contract
v3 makes one ([Changes from v2](#changes-from-v2)), and the one schema text that changes is the
create request's `profile` description.
Why none of it is a new version is in [Versioning](#versioning). The contract's version and agentspace's release are two numbers, kept
apart (D26).

| Change | Where | Could fail a v2 schema as v0.11 left it |
|---|---|---|
| `linux/amd64` and `windows/amd64` are supported platforms, beside `linux/arm64` (D93, D94, D95) | [Platform](#platform) | No: supporting a platform the contract answered `unsatisfiable` |
| `windows/arm64` stays unsupported while no Windows image for `arm64` exists to make a host from (D98) | [Platform](#platform) | No: unchanged |
| `agent-windows` is a supported profile, on `windows/amd64` alone, with its promise (D93, D97) | [Profile](#profile), [agent-windows](#agent-windows) | No: supporting a profile the contract answered `unsatisfiable` |
| A Windows profile states its C runtime as `ucrt`, with a minimum Windows build, where a Linux profile states its libc (D97) | [Profiles](#profiles) | No: a profile's family is in no output |
| `agent-linux`'s promise is the same on `linux/arm64` and `linux/amd64` (D94) | [agent-linux](#agent-linux) | No |
| A lease that names no profile gets its platform's default profile: `agent-linux` on either Linux platform, `agent-windows` on `windows/amd64` (D93). A `--platform windows/amd64` with no `--profile` was `unsatisfiable` with `agent-linux`, and is now met with `agent-windows` | [Profile](#profile) | No: the default is part of supporting the platform ([Versioning](#versioning)) |
| A platform and profile that do not go together are `unsatisfiable` with `unsupported_profile` (D93) | [Profile](#profile) | No: a reason code v0 had |
| On a platform agentspace does not support, `unsupported_profile` is listed beside `unsupported_platform` only for a profile no supported platform supports, so `windows/arm64` with `agent-windows` lists `unsupported_platform` alone (architect, 2026-11-26, for v0.12-T01, pin P2) | [Profile](#profile) | No: one reason fewer, of codes v0 had |
| A stored lease record is never re-derived: a lease keeps the profile it printed (architect, 2026-11-26, for v0.12-T01, pin P25) | [Profile](#profile) | No: unchanged records |
| The four sizes are supported on every supported platform (D93, D94) | [Size](#size) | No: supporting a size the contract answered `unsatisfiable` |
| `ssh.user` is `agent` on a `windows/amd64` lease, and `ubuntu` on both Linux platforms (D95; architect, 2026-11-26, for v0.12-T01, pins P18 and P19) | [Fields](#fields) | No: the pattern has allowed it since v0 |
| `unsupported_platform`'s and `unsupported_profile`'s messages list what is supported, and say `agentspace supports` where they said `v0 supports` (D93; architect, 2026-11-26, for v0.12-T01, pin P2) | [Fields](#fields) | No: a message is text, and no caller parses one |
| A new `no_capacity` message, for a lease of a project whose entry on the project list does not approve the lease's platform; a project with no entry keeps the old message on every platform (D91; architect, 2026-11-26, for v0.12-T01, pin P3) | [Fields](#fields) | No: a message, for a reason code v0 had |
| A project's compute is per platform: the rules on compute and its size read the project's leases on the lease's platform alone, and "its host" is the project's host on that platform (D91; architect, 2026-11-26, for v0.12-T01, pin P23) | [A host's life follows its leases](#a-hosts-life-follows-its-leases), [Fields](#fields) | No: no output carries it |
| `create`'s help: the `--platform` and `--profile` rows, and the line that begins `In v2 only` (D93; architect, 2026-11-26, for v0.12-T01, pin P24) | [`create`](#agentspace-lease-create) | No: help is text, not a document |
| The create request schema's `profile` description says the platform's default profile, where it said `agent-linux` (architect, 2026-11-26, for v0.12-T01, pin P36) | [Schemas](#schemas) | No: a description validates nothing, and the schema's validation, version and `$id` are unchanged |
| Two new samples, a `ready` `linux/amd64` lease and a `ready` `windows/amd64` lease (D93) | [Schemas](#schemas) | No: each validates against v2's lease schema |
| The samples that showed an unsupported platform use `windows/arm64`, with the new messages, and a new request sample keeps the `x86_64` spelling (architect, 2026-11-26, for v0.12-T01, pin P20) | [Schemas](#schemas) | No: each still validates, or still fails, as before |

- **Nothing else changes.** No command, flag, state, exit code, error code, reason code, output
  member or `field` value is added or removed, and no schema's validation changes. A command line
  whose normalized platform is neither `linux/amd64` nor `windows/amd64`, and whose normalized
  profile is not `agent-windows`, gets the state, profile and
  reason codes that v0.11 gave it, and only its messages can differ: the two reworded ones, and
  the new `no_capacity` one, which only a project-list entry with `platforms` can cause
  ([Versioning](#versioning); architect, 2026-11-26, for v0.12-T01, pin P22).
- **Every document v0.12 prints validates against v2's schemas as v0.11 left them**, and those of
  [Versioning](#versioning)'s command lines against v1's and v0's too (D87, D93).

## Changes from v1

**Contract v2, as agentspace's v0.11 release made it, added to contract v1, and changed no document
or error a caller sees while it gave none of `--board`, `--epic` and `--turn`, and no plan with a
`budget_minutes` member** (D87); what v0.12 changes within v2 is in
[Changes in v0.12, within v2](#changes-in-v012-within-v2). No
lease output changes at all: every lease and list document v2 prints validates against v1's
schemas. `create`'s
help text changes too, which is text, not a document ([Versioning](#versioning)). It comes with
agentspace's v0.11 release (#0052). The contract's version and agentspace's release are two
numbers, kept apart (D26). Why each change makes a new version, and what v2 keeps of v1 and of v0,
are in [Versioning](#versioning).

| Change | Where | Could fail a v1 schema |
|---|---|---|
| `create --board <id> --epic <ticket>`: the lease's plan is read from the epic's `agentspace-plan` block on the caller's localswim board, and the lease is made as a `--plan` lease with that plan would be (D83, D86) | [`create`](#agentspace-lease-create), [Board](#board), [Epic](#epic), [The board read](#the-board-read) | No: an input v1 refused |
| The plan block: one fenced `agentspace-plan` block in an epic's description, holding exactly a plan document (D83) | [The plan block](#the-plan-block) | No: a new input |
| `create --turn <name>`: the lease is for that turn of its plan, sized for it alone (D84) | [`create`](#agentspace-lease-create), [Turn](#turn) | No: an input v1 refused |
| `budget_minutes`, a new optional member of a plan's turn, and the TTL a plan gives from it: the budget and half again at today's factor, unless `--ttl` is given (D85) | [Plan](#plan), [TTL](#ttl) | No: a plan v1 refused |
| `sized_for.turn` names the turn the lease is for, which is `--turn`'s when it is given, and otherwise the busiest, as in v1 (D84) | [Fields](#fields) | No: the same member and pattern, with a meaning that differs only for a lease made with `--turn` |
| `board`, `epic` and `turn`, new members of the `create` request document (D87; architect, 2026-11-25, for v0.11-T01, pin P6) | [`create`](#agentspace-lease-create) | No: an input v1 refused |
| `budget_minutes` in `plan.input.schema.json`, and in its copy in `lease-create.input.schema.json` (D85) | [Plan](#plan), [Schemas](#schemas) | No: an input v1 refused |
| `create`'s help: its usage line, three new rows, the `--ttl` row, and two of its last three lines (D84 to D87) | [`create`](#agentspace-lease-create) | No: help is text, not a document |
| `board`, `epic` and `turn`, new values of the error document's `field`, of `invalid_value` and of `usage` (D87) | [Exit codes and errors](#exit-codes-and-errors) | Yes: v1's `field` is an enum of eight |
| Seven new cases in which `usage` carries `field`, thirteen in all (D87; architect, 2026-11-25, for v0.11-T01, pin P4) | [Command lines](#command-lines), [Exit codes and errors](#exit-codes-and-errors) | Yes, through the new `field` values; which cases carry `field` is checked by conformance, since no schema can (D87) |
| A second message for `plan_too_large`, for a lease made with `--turn` (D84) | [Fields](#fields) | No: a message is text, and no caller parses one |
| `create --board` reads localswim's service receipt under `LOCALAPPDATA` (D86; architect, 2026-11-25, for v0.11-T01, pin P16) | [Environment](#environment), [The board read](#the-board-read) | No: no document carries it |
| A board lease's record keeps where its plan came from, in no output (D86, D87; architect, 2026-11-25, for v0.11-T01, pin P7) | [What is recorded](#what-is-recorded) | No: no output prints it |
| Every schema's `$id` carries `v2`, and every schema's title says contract v2 (D87, D89) | [Schemas](#schemas) | No: no document carries an `$id` |
| v1's schemas and samples are kept unchanged, under `schemas/v1/` and `schemas/v1/samples/` (D87, D89) | [Schemas](#schemas) | No |

- **Nothing else changes.** No command, state, exit code, error code or reason code is added or
  removed, no output member is added, and no member of v1's documents changes its meaning for a
  lease made without `--turn`.
- **agentspace's TTL factor is not part of the contract** (D85), as its per-agent footprint is not
  (D76). Today's figure is given in [TTL](#ttl), for information.

## Changes from v0

**Contract v1 added to contract v0, and changed no document or error a caller sees while it made no
lease with `--plan` and read none** (D76). `create`'s help text changed too, which is text, not a
document ([Versioning](#versioning)). It came with agentspace's v0.10 release (#0050). The
contract's version and agentspace's release are two numbers, kept apart (D26). Why each change made
a new version, and what v1 kept of v0, are in [Versioning](#versioning). The table stands as v1's
record, and v2's changes to the same places are in [Changes from v1](#changes-from-v1).

| Change | Where | Could fail a v0 schema |
|---|---|---|
| `create --plan <file>`: the lease gets the smallest size that holds the plan's busiest turn (D74, D75) | [`create`](#agentspace-lease-create), [Plan](#plan) | No: an input v0 refused |
| The plan document, and its schema, `plan.input.schema.json` (D74, D76) | [Plan](#plan), [Schemas](#schemas) | No: a new input |
| `plan`, a new member of the `create` request document, holding the plan document itself (D76; architect, 2026-11-24, for v0.10-T01, pins P8 and P19) | [`create`](#agentspace-lease-create) | No: an input v0 refused |
| `create`'s help: its usage line, the `--plan` row, and its last two lines (D75, D76) | [`create`](#agentspace-lease-create) | No: help is text, not a document |
| `sized_for`, a new member of every lease made with `--plan`, in every state (D75) | [Fields](#fields) | Yes |
| `plan_too_large`, a new reason code, for a plan that no size holds. It is always the lease's only reason, and the lease's `size` is `xl` (D75, D81) | [Fields](#fields), [`create`](#agentspace-lease-create) | Yes |
| `plan`, a new `field` of `invalid_value` and of `usage`, and a sixth case in which `usage` carries `field`: `--plan` with `--size` (D75, D81; architect, 2026-11-24, for v0.10-T01, pins P6 and P13) | [Exit codes and errors](#exit-codes-and-errors) | Yes |
| Every schema's `$id` carries `v1`, and every schema's title says contract v1 (D76; architect, 2026-11-24, for v0.10-T01, pin P9) | [Schemas](#schemas) | No: no document carries an `$id` |
| v0's schemas and samples are kept unchanged, under `schemas/v0/` and `schemas/v0/samples/` (D76; architect, 2026-11-24, for v0.10-T01, pin P9) | [Schemas](#schemas) | No |

- **No lease lacks `size`.** A `plan_too_large` lease's is `xl`, the largest size a plan takes
  (D81), so `size` is in every lease, as in v0.
- **Nothing else changed in v1.** No command, state, exit code or error code was added or removed,
  and no member of v0's documents changed its meaning for a lease made without `--plan`.
- **agentspace's per-agent footprint is not part of the contract** (D76). Its figure is given in
  [Plan](#plan), for information.

## Conventions

### The program

- **The CLI is one program, run as `agentspace`.** How it is installed and put on the caller's
  `PATH` is outside this contract, and so is its file name. agentspace's own install calls it
  `agentspace.exe`, beside the other programs it needs
  ([operator.md, Programs and install layout](operator.md#programs-and-install-layout)).
  - Note on where this came from: the prototype is `scripts/lease-cli.ps1`, started by
    `bin/agentspace.cmd` from cmd and PowerShell, and by `bin/agentspace` from Git Bash and other
    POSIX shells.
- **Contract v3's caller runs on Windows (D8)**, as v0's, v1's and v2's did, and runs `agentspace` from cmd,
  PowerShell or Git Bash. A caller on Linux or macOS is later, and not blocking: it comes with the
  hosted control plane (#0011).
- **The program MUST receive its arguments exactly as the caller's shell passed them.** An
  argument MUST NOT be split, joined, dropped, or converted as a path before the rules in
  [Command lines](#command-lines) see it. An empty argument is an argument.
  - From Git Bash, an argument that looks like a path (`/x`) MUST arrive unchanged, never turned
    into a Windows path.
  - **These bind the command as the caller runs it**, `agentspace` typed in that shell, not only
    the executable. Git Bash converts such an argument before a native program starts, so a build
    MAY ship a wrapper that Git Bash and other POSIX shells find as `agentspace`, which turns that
    conversion off (for example with `MSYS_NO_PATHCONV=1` and `MSYS2_ARG_CONV_EXCL='*'`) and runs
    the program with its arguments unchanged. The prototype's `bin/agentspace` is such a wrapper,
    and so is the `agentspace` file of agentspace's install.
  - The prototype breaks this in one known case, an argument such as `-:x`, which its runtime
    refuses before the CLI starts, with exit 1 and no error document. That is a defect, not
    behavior to copy (#0083).
- **Every run that fails MUST still end with one error document and an exit code from
  [the table](#exit-codes-and-errors)**, whatever stage it failed at. The prototype's runtime
  version check is such a stage: a runtime too old for it exits 1 with no error document (#0083).
- **No command reads standard input, and no command prompts, but two at a console**: `project create`, from
  v1.13, which has the project's GitHub token read from it ([`project
  create`](#agentspace-project-create); D191 P6), and from v1.20 a `create` that leaves its size or its platform out, which
  asks whether to go on ([Output](#output); D249 W6). Every command MUST run unattended,
  with no terminal, those two among them: with no console neither reads anything, and neither waits. The one file a command reads that the caller names is the plan of
  `create --plan` ([Plan](#plan)), and `--plan -` names a file called `-`, never standard input.
- **`create --board <id> --epic <ticket>` also reads files the caller does not name, and makes the
  CLI's only HTTP requests** (D86): localswim's service receipt and its Bot credential, then
  one or two reads of the caller's own localswim board, all on the caller's machine, as
  [The board read](#the-board-read) says. No other command reads them or makes such a request.

### Output

- **On success (exit 0), a command MUST write exactly one JSON document to stdout**, followed by one
  line feed. `--help` writes text instead. Stderr MUST stay empty except as set out below.
  - **For leases on the new disk terms, `create`, `renew` and `touch` report the disk
    deadline and how to keep disks on stderr** (D265 H16). [Release](#agentspace-lease-release)
    reports what stays and what goes. These notices leave the lease document unchanged.
  - **A [`project show`](#agentspace-project-show) that finds an expired AWS sign-in MUST
    write the sign-in warning once to stderr.** Its JSON still gives the local facts.
  - **A [`copy make`](#agentspace-copy-make) that cannot flush a running host's cache MUST warn on stderr**
    that recent writes may be missing. It MUST also warn if the flush connection might still be running.
  - **From agentspace's v1.20 release (#0685; D249 W5), a `create` MUST write one line to stderr first, which says how
    it read the request**, whether it then succeeds or fails:
    `That request is parsed as CPU: 8, mem: 32 GiB, OS: windows, arch: amd64, GPU: none. Host gpu-desktop of xpired is there already.`
    - **From v1.23 the sentence after the GPU names the host** (D259 H2). For a new name it reads
      `Host 0789-win-test-01 of xpired is new, and is made for this lease.` A failed registry read
      omits the sentence. The refusal of implicit defaults quotes this same line. Quiet omits the line.
    - **The NVMe option adds a sentence on that line**, before any question (D257 F2).
      It reads `Fast scratch at /data/fast-scratch is empty at every start of the host.` or, on a Windows platform,
      `Fast scratch at S: is empty at every start of the host.`
    - **With `--gpu` and no NVMe option**, the line instead adds
      `This GPU machine has its own NVMe disk at no extra cost. Add --ephemeral-local-nvme to use it.`
      The caller MUST opt in before agentspace sets up that disk (D265 H26).
    - **CPU and mem are the vCPUs and the memory of the smallest compute that meets the request.** When none does, they are
      what it asks for at the least, by the Linux figures for a size that its platform does not take. For a size that is
      none of the seven both are `unknown`. GPU is `none` or the model.
    - **It is written once the request's values are checked, and before anything else is done or waited for.** So a command
      line with a `usage` error or a value that is refused has no line, and its error document is alone on stderr.
    - **It MUST be stderr's first line, before any warning and before the error document of a `create` that fails later**,
      which is then stderr's last line, and not its only one.
    - **`-q` or `--quiet` leaves it out, and nothing else does** (D249 W9). The reminder about the old NVMe option is also omitted. Other warnings and errors stay.
    - A caller MUST NOT parse it. The lease's own members say what was asked.
  - **A `create` that names no `--platform`, or no size, needs a yes** (from v1.20, #0685; D249 W6). A plan, from `--plan` or
    `--epic`, is a size named; `--resident`, `--gpu`, `--class` and `--memory` are not.
    - **`-y`, `--yes`, `-f` or `--force` is a yes.** The line is written as above, and nothing is asked. agentspace MAY change
      what it takes for a value left out, so a caller that needs a certain machine MUST name it (D249 W8).
    - **Without one, at a console, where stdin and stderr are both one, `create` asks**: the line ends in ` Continue? Y/n `
      with no line feed, and one line is read from stdin. An empty line, `y` and `yes`, in any case, are a yes. Anything else
      is a no, and so is the end of the input. There is no bound on the wait, since a person is answering.
    - **Without one, where there is no console, or with `--quiet`, nothing is asked, stdin is not read and nothing waits.**
    - **Where there is no yes, no lease is made, and the command fails with `usage`**, whose `field` is `platform` when that
      was left out and otherwise `size`, and whose message has the line ([Messages](#messages)). With no console, and with
      `--quiet`, the error document is alone on stderr. **`--quiet` is not a yes.**
  - **From agentspace's v1.0-T00 (#0281), a `create`, `renew` or `release` that succeeds MAY also
    write one warning line to stderr, and only when it could not update its project's stable alias**
    ([The credential](#the-credential); [docs/state.md, A project's stable
    alias](state.md#a-projects-stable-alias); D118). The line is text for a person, never a
    document, and ends in one line feed. It changes nothing else: the stdout document and the exit
    code are those the command gives without it. A caller MUST NOT parse it, and MUST NOT read it as
    a failure. It is not a new contract version, since no document, field, error or exit code
    changes ([Versioning](#versioning); architect, 2026-11-29, for v1.0-T00b, pin S-WARN (P11)).
    From v1.23 the warning ends with `The next create, renew or release of this host's leases updates it.`
  - **From agentspace's v1.08 release (#0453; D171 G4, D172 K6), a `touch` or `renew` that succeeds
    MAY also write one warning line to stderr, and only when it could not reach the lease's
    host** ([`touch`](#agentspace-lease-touch), [`renew`](#agentspace-lease-renew)). It is
    `agentspace lease <touch or renew>: warning: The lease's host could not be reached: <why>. Its
    proof of life is recorded on this machine only.`, where `<why>` is `ssh could not be started`,
    `ssh exited <n>` (`-1` for an ssh that a signal ended) or, when the ssh had not ended by itself in
    its time, `the host is still starting. Touch it again in a minute` (from v1.20, D252 A14; until then
    `ssh did not end within 90 seconds`), with `. Its ssh could not be stopped, so it may still run`
    after it when Windows refused to end it or one of its own programs (#0672), and it ends in one line feed. It holds no path, alias or ID, and nothing the ssh wrote. The
    stdout document and the exit code are those the command gives without it, and a caller MUST NOT
    parse it or read it as a failure. **A `renew` that also could not update its project's stable
    alias writes two lines, the stable alias's first.** An ssh that ends with 0 gives no line.
  - **From agentspace's v1.13 release (#0508; D191 P6), a `project create` that succeeds MAY also write
    one line to stderr, and only when its document says `github_token` `missing`**: it says why, and
    which command stores the token ([`project create`](#agentspace-project-create)). At a console the
    words of the program that reads the token come before it. A caller MUST NOT parse any of it, or
    read it as a failure.
  - **From agentspace's v1.15 release (#0585; D210 Y4), a `create` whose lease is `ready` MAY also write one
    warning line to stderr, and only when it could not name the lease's host in the console**
    ([`create`](#agentspace-lease-create)). [Messages](#messages) gives its words. It changes neither the stdout
    document nor the exit code, and a caller MUST NOT parse it or read it as a failure. **A `create` that also
    could not update its project's stable alias writes two lines, the stable alias's first.**
  - **From agentspace's v1.13 release (#0508; #0509, D195 R4), a `get`, a `get --wait` or a
    `create --wait` that succeeds MAY also write one warning line to stderr, and only when the lease it
    prints is stored `pending`.** Until v1.14 it told of a refusal alone, and from v1.14 of every cause
    in [Why a lease stays pending](#why-a-lease-stays-pending), which gives its words. It is written at
    most once a command, as the command ends, holds no ID and none of another program's words, and changes
    neither the stdout document nor the exit code. A `create` without `--wait` never writes it. A caller
    MUST NOT parse it, or read it as a failure.
- **On failure (any other exit code), a command MUST write nothing to stdout, and exactly one error
  document to stderr**, followed by one line feed ([Exit codes and errors](#exit-codes-and-errors)).
  The request summary from `create` and disk notices already written before a later failure
  MAY precede the error. **A caller MUST take stderr's last line for the document.** A release
  can report its disk choices before credential cleanup fails.
- **Output JSON MUST be compact:** no whitespace outside strings, UTF-8 with no byte order mark,
  and a line feed (never a carriage return) after the document.
- **A command that cannot write its stdout has failed** (architect, 2026-11-19, for
  E0.05-T01-S01; the reasoning is D36's: 0 MUST mean done). When a write to stdout fails, help
  included, because it is closed, full or broken, the command MUST write one `internal` error
  document to stderr and exit 1; when stderr cannot be written either, it still exits 1.
  - **On Windows, a stdout the program was started without** (no handle, or an invalid one)
    **MUST count as a failed write**, even where a runtime would report its writes as done.
  - **On a system other than Windows, a stdout the caller closed MAY read as one that discards
    its output** (architect, 2026-11-19, from E0.05-T01-S01's review): Rust's runtime, for one,
    opens a closed standard stream on `/dev/null` before the program starts, so the program cannot
    tell the two apart in safe code. Contract v3's caller is Windows (D8), and a full or broken
    stdout still fails there.
  - **A change the command already recorded stays recorded.** A `create`, `renew`, `release` or,
    from v1.05, `touch` whose record was written before its document failed to reach stdout has
    made its change, and is not undone, which is an exception to
    [Concurrency and atomicity](#concurrency-and-atomicity)'s rule for a failed command, as the
    connections a failed `release` ended are. Its message MUST say that the change was made and
    that `get` or `list --all` shows it, as in `agentspace lease create failed: The lease was
    recorded, but its document could not be written. Run 'agentspace lease list --all' to see it.`
    From v1.13 it holds for a `project create` that added its project too, whose message MUST say that
    running the command again shows it: `agentspace project create failed: The project was added, but its
    document could not be written. Run the command again to see it.`
- **Members appear in the order this page lists them**, but a caller MUST NOT depend on the order.
- **A string MAY use any escape that JSON allows**, and MUST escape what JSON requires. A caller
  MUST compare parsed values, never bytes.
- **A field that does not apply MUST be left out, never written as `null`**, an empty string or an
  empty object. Which fields apply in which state is in [Fields](#fields).
- **Every output document MUST validate against its schema** (D20). An implementation's own checks
  MUST validate what it prints, not only what it means to print.

### Why a lease stays pending

**From agentspace's v1.14 release (#0499; #0532, D197 W3 to W5), the one warning line of a `get`, a
`get --wait` or a `create --wait` says why the lease it prints is still `pending`.** It is this line, exactly,
`<get or create>` being the command's own name, and it ends in one line feed:

```
agentspace lease <get or create>: warning: The lease's host is not ready: <why>
```

`<why>` is one of these, exactly. **When more than one applies, the first in this table is written, alone:**

| When | `<why>` | Ends a `--wait` |
|---|---|---|
| The last try at setting up the lease's host ended because AWS refused a command, and no later try has begun | `AWS refused a command that sets it up. agentspace's keeper can say why. The lease stays pending, and agentspace tries again by itself once that is put right.` | At once |
| From v1.16, the last try ended because AWS refused the host's stack, or because the role agentspace makes stacks with could not be taken, and no later try has begun | `AWS refused its stack, or the role agentspace makes stacks with could not be taken. agentspace's keeper can put that right: agentspace-operator aws-roles -Check first, then aws login --remote. The lease stays pending, and agentspace tries again by itself once that is put right.` | At once |
| From v1.20, the last try was to make a new host, and `<region>`, the region agentspace makes new hosts in, has no network of agentspace's, and no later try has begun | `the region for new hosts has no network. agentspace's keeper can put that right: agentspace-operator network -Region <region>. The lease stays pending, and agentspace tries again by itself.` | At once |
| From v1.25, the last try found the boot disk full, and no later try has begun | `its boot disk is full (<free> MiB free for the login user). Free space on the boot disk. Use agentspace lease touch <id> to keep the lease pending. Agentspace tries again every 5 minutes, and agentspace lease get <id> --wait tries too.` | At once |
| From v1.20, the last try found the host's stack stuck in AWS and could not free it, and no later try has begun | `its stack is stuck in AWS, and agentspace could not free it. agentspace's keeper can say why. The lease stays pending, and agentspace tries again by itself.` | At once |
| The command's last read found that the project has no host on the lease's platform and is not on the project list | `its project is not on agentspace's project list. agentspace's keeper can put that right. The lease stays pending, and agentspace tries again by itself once that is put right.` | When two polls in a row find it |
| That read found the project on the list, with no host on the platform and no approval of it | `its project is not approved for the lease's platform. agentspace's keeper can put that right. The lease stays pending, and agentspace tries again by itself once that is put right.` | When two polls in a row find it |
| That read could not read the host registry, or the project list when it needed it | `agentspace's host records or project list could not be read. agentspace's keeper can put that right. The lease stays pending, and agentspace tries again by itself once that is put right.` | When two polls in a row find it |
| The command found a try due and could not start it, and has not started one, or read of one that failed, since | `a try at setting it up could not be started. agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too.` | No |
| From v1.16, the last try found that AWS had not finished its last change of a disk the lease asked for, and no later try has begun | `AWS is still making its last change of disk '<disk>', which can take hours, so it does not have what the lease asks yet. The lease stays pending, and agentspace tries again by itself.` | At once |
| From v1.16, the last try found that a disk the lease asked for has had all the changes AWS allows for now, and no later try has begun | `AWS allows four changes of a disk in 24 hours, and disk '<disk>' has had them, so it does not have what the lease asks yet. The lease stays pending, and agentspace tries again by itself.` | At once |
| From v1.16, the last try could not make a disk the lease asked for, or have the host mount it, and no later try has begun | `the last try at setting it up could not make or mount disk '<disk>'. agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too.` | No |
| From v1.20, the last try found that AWS could not start the host's machine, and no later try has begun | `the last try at setting it up found that AWS could not start its machine, with the reason <code>. agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too.` | No |
| From v1.26, the last try could not return the boot disk, and no later try has begun | `the last try at setting it up could not bring back its boot disk (boot-disk). agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too.` | No |
| The last try failed at one of its steps, and no later try has begun | `the last try at setting it up failed at its <step> step. agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too.` | No |
| From v1.15, the last try found that AWS has no host of its type free, and no later try has begun | `the last try at setting it up found that AWS has no <type> host free in <zones>. agentspace tries again every minute by itself, for as long as the lease lives, and agentspace lease get <id> --wait tries too. Another size or GPU may have room.` | No |
| The last try found one of the three things above, and no later try has begun | `the last try at setting it up <found>. The lease stays pending.` | No |
| An earlier try ended because AWS refused a command, and a new one has begun since | `AWS refused a command in an earlier try at setting it up, and a new try has begun since. The lease stays pending.` | No |
| From v1.16, an earlier try ended because AWS refused the host's stack, or because that role could not be taken, and a new one has begun since | `AWS refused its stack in an earlier try at setting it up, or the role agentspace makes stacks with could not be taken, and a new try has begun since. The lease stays pending.` | No |
| From v1.25, an earlier try found the boot disk full, and a new one has begun since | `an earlier try at setting it up found its boot disk full (<free> MiB free for the login user), and a new try has begun since. The lease stays pending.` | No |
| From v1.20, an earlier try found that region with no network, and a new one has begun since | `an earlier try at setting it up found that the region for new hosts has no network, and a new try has begun since. The lease stays pending.` | No |
| From v1.20, an earlier try found the host's stack stuck in AWS, and a new one has begun since | `an earlier try at setting it up found its stack stuck in AWS, and a new try has begun since. The lease stays pending.` | No |
| From v1.20, an earlier try found that AWS could not start the host's machine, and a new one has begun since | `an earlier try at setting it up found that AWS could not start its machine, with the reason <code>, and a new try has begun since. The lease stays pending.` | No |
| From v1.15, an earlier try found that AWS has no host of its type free, and a new one has begun since | `an earlier try at setting it up found that AWS has no <type> host free in <zones>, and a new try has begun since. The lease stays pending.` | No |
| From v1.16, an earlier try failed for a disk the lease asked for, and a new one has begun since | `an earlier try at setting it up could not give it disk '<disk>', and a new try has begun since. The lease stays pending.` | No |
| From v1.26, an earlier try could not return the boot disk, and a new try has begun since | `an earlier try at setting it up could not bring back its boot disk (boot-disk), and a new try has begun since. The lease stays pending.` | No |
| An earlier try failed at one of its steps, or found one of the three things, and a new one has begun since | `an earlier try at setting it up <failed at its <step> step, or found>, and a new try has begun since. The lease stays pending.` | No |

From v1.22, when the last try found no room and no later try has begun, a lease with `fast_scratch` and no `gpu`
gets one more sentence after `Another size or GPU may have room.` It reads
`The same lease without --ephemeral-local-nvme may have room.` With a GPU the machine is the same either way (D257 F3).

`<found>` is one of three: `found that its project is not on agentspace's project list`, `found that its project
is not approved for the lease's platform` or `could not read agentspace's host records or project list`, each on
one line.

`<type>` is the instance type the try asked for, and `<zones>` each zone it asked in, in that order: `a`, `a and b`
or `a, b and c`, or `the host's zone` when no zone is known. `<id>` is written as it stands here, and is the lease's
ID. A later try asks again in every zone (#0558, D206 W7; [operator.md, No
capacity](operator.md#no-capacity)). `<code>` is AWS's own code for why the machine stopped, such as
`Client.InternalError`, and never its message (D252 A6).

**Who starts a later try, and when** (from v1.20; #0679, D252 A1, A5):
- **A `create` for the project or a `get` of a `pending` lease starts one when one is due**, each poll of a `--wait`
  included. Until v1.20 nothing else did. From v1.20 the keeper program asks `agentspace lease get <id>` for each live
  `pending` lease once a minute, so a lease that nobody asks for is tried too.
- **After a try that found no host of the type free, the next is due 1 minute after that one began. After a try that
  failed for anything else, it is due 5 minutes after that one began** ([driver.md, Starting a provisioning
  run](driver.md#starting-a-provisioning-run)). None starts while a try for the same host goes on. So `every minute` in
  a line means that a try that took longer is followed at the keeper program's next look, or by a `get` before it.
- **It is so whatever the cause**, the ones that only a person can put right among them, so a lease comes up by itself
  once that is done.
- **A `pending` lease lives for an hour after its last [`touch`](#agentspace-lease-touch)**, or after its `create`, as
  a `ready` one does (D252 A2). A `get`, with `--wait` or without, is no touch. So a caller that waits for longer MUST
  touch the lease at least once an hour, or it is released and nobody tries for it any more.
- **Another size or GPU is another machine type**, which AWS can have free. Agentspace never takes one by itself
  (D252 A3): the caller releases the lease and asks for it.

From v1.22 a lease with local NVMe (requested from v1.25 with `--ephemeral-local-nvme`) also asks for the disk named `fast-scratch` on either system (D257 F6).

`<disk>` is the disk's name, or its letter on Windows (#0609; [operator.md, A lease's
disks](operator.md#a-leases-disks)). **A lease is told of the disks it asked for alone, and only of a try that ended after
the lease was made**: a try that failed for another lease's disk, or before this lease was there, is no failure to it. **The
try says which disk failed and not for whom**, so a lease can be told of a disk that it shares, though the disk has what
this lease asks. With several of its own, one is told: the first that has had all its changes, else the
first that AWS is still changing, else the first of the others.

`<step>` is one of eight words (seven until v1.15, which added `gpu`), each a step of the run that sets the host up
([operator.md, provision](operator.md#provision)):

| `<step>` | The try failed |
|---|---|
| `log` | Opening its log, or the lock that keeps two tries for one host apart |
| `record` | Writing down the host's state |
| `deploy` | Making the host, or giving it its size |
| `start` | Starting the host, or waiting for it to be reached |
| `sync` | Putting agentspace's files and settings on the host |
| `bootstrap` | Putting the host's programs and tools on it |
| `gpu` | Making the GPU the lease asked for work, or checking that it does |
| `place` | Giving the lease its credential and alias on a host that is ready |

- **The line tells how things stand as the command ends**, never all that a wait saw on the way. A wait
  remembers the last try's failure, and a try it could not start, until a later read shows otherwise. A read
  that could not tell leaves what the reads before it found.
- **A lease that is not `pending` as the command ends gets no line**, so a wait that met a failure and then saw
  the lease `ready` writes nothing to stderr. **A command that fails writes its error document alone.**
- **One bad read alone ends no wait.** A poll that finds one of the three things of the table's fifth to
  seventh rows ends the wait only when the poll just before it, in the same wait, found the same one. Any
  other answer between the two, a good read among them, starts the count again.
- **A try that failed does not end a wait**, since the next one can place the lease. A refusal does, of a command or
  of the stack, since AWS goes on refusing until a person puts it right, and so, from v1.20, do a region with no
  network and a stack that is stuck. **So does a role that could not be taken, whatever the reason**, though one that passes by
  itself, such as a network fault, is then cured by the next try ([operator.md, A refused
  stack](operator.md#a-refused-stack)).
- **When the line names agentspace's keeper, the caller SHOULD bring it to the keeper**, since most of what
  such a line tells does not end by itself. The caller need not ask for the lease again after that: agentspace tries
  by itself, and the lease comes up once the cause is gone. Until v1.20 such a line said to ask again once it was put
  right, since nobody else tried.
- **What it cannot tell, by design:**
  - **A try that could not be started leaves no note.** Only the command that tried to start it is told; another
    command that watches the same host is not. Such a start can be recorded before it fails, so that other
    command, or a later one, can say of an earlier try that a new one has begun since when none is under way.
  - **A try that another command starts is not told to a wait that could not start its own.** That wait still
    says that a try could not be started, unless it later starts one itself or reads of one that failed.
  - **`create`'s own first start is not told.** A `create --wait` whose first start failed learns of it from
    the next one, due 5 minutes later, and a caller of `create` without `--wait` from a later `get`.

### Times

- **Every time in output MUST be UTC, to the whole second, written `YYYY-MM-DDTHH:MM:SSZ`**, for
  example `2026-11-17T18:04:05Z`. No other form is emitted: no fraction, no offset, no lowercase
  `t` or `z`. The caller's time zone MUST NOT change any time in output.
- **A time is truncated to the whole second, never rounded.**
- **"Now" is the clock of the machine that answers the command.** In v3 that is the caller's
  machine.
- **A lease's certificate is issued at a whole second, its issue time, during the command that
  issues it** (`create` or `renew`), **or by agentspace when it places a lease that `create`
  answered `pending`** (from agentspace's v0.07 release, #0047; [States](#states)). `expires_at`
  MUST equal the issue time plus the TTL exactly, which is also the certificate's valid-before time
  ([The credential](#the-credential)), however the certificate was issued.
- **The conformance suite (E0.04-T02-S04) MUST check these against its own clock, and MUST run at
  least once with the caller's time zone set to one other than UTC (#0029).** A check of the start
  of a certificate's validity against the suite's own clock, and a run in another zone, are the
  only ways to see a UTC and local-time mix-up on a machine that is set to UTC.

### Input tolerance

**agentspace is strict in what it emits and tolerant in what it accepts (D20).** Every value in
[Values](#values) lists the spellings it accepts and the one form it is normalized to. Tolerance
covers form only:
- **A value that could mean two different things MUST be refused**, never guessed at. A bare
  `--ttl 8` is refused because its unit is unknown.
- **A value that is well formed but unsafe MUST be refused**, for example a lease ID with a path
  separator in it.
- **A value is normalized before it is used or stored**, so every output carries the normalized
  form.
- **"Surrounding whitespace" means whitespace before the first and after the last other
  character**, where whitespace is any character with the Unicode `White_Space` property, line
  feeds included. It is trimmed before the value is checked. Those characters are U+0009 to
  U+000D, U+0020, U+0085, U+00A0, U+1680, U+2000 to U+200A, U+2028, U+2029, U+202F, U+205F and
  U+3000, and no others.
- **U+FEFF, the byte order mark, is not whitespace, and is never trimmed.** A value that holds one
  is refused with `invalid_value`, wherever it is, and the input schemas refuse it too
  ([Schemas](#schemas)). **The one exception is a plan's leading UTF-8 byte order mark**, a plan
  file's or, from v2, an `agentspace-plan` block's, which is the plan's bytes and in no value: it
  is accepted and ignored, and U+FEFF anywhere else in the plan is refused ([Plan](#plan),
  [The plan block](#the-plan-block); architect, 2026-11-24, for v0.10-T01, pins P4 and P18).
- **A turn name is never trimmed** ([Turn](#turn)), as a plan's path is not ([Plan](#plan)): it is
  compared exactly, so a value with whitespace at either end is outside its form and refused.
- **Every check MUST match the whole value (#0029).** A check that lets a trailing line feed through
  after trimming, as a regular expression's `$` does in several engines, is a defect. Letters and
  digits in a value are ASCII letters and digits only, and "any case" means ASCII case.
- **An argument that is not valid Unicode**, such as one holding an unpaired UTF-16 surrogate,
  which Windows can pass, is read as written and never converted with a replacement character
  (architect, 2026-11-19, gap FA-09). As a flag's value or a lease ID it is refused with
  `invalid_value` for that field; as a command, subcommand or option it is the `usage` error that
  any other unknown word is. **Where a message quotes it, each unpaired surrogate is written as
  `\u` and four lowercase hex digits**, as a control character is
  ([Exit codes and errors](#exit-codes-and-errors)), so the message stays valid UTF-8.

### Command lines

**Tokens.** A command line is read from left to right, one argument at a time:
- **The first argument that does not start with `-` names the command, and the next such argument
  the subcommand.** Each MUST be ASCII letters only, matched without regard to case:
  `agentspace Lease CREATE` is the same as `agentspace lease create`. Help and output always spell
  them in lowercase.
- **An option before the command or the subcommand is a request for help or an unknown option**,
  and never takes a value. So `agentspace --project x lease create` reads `x` as the command, and
  is a usage error for the unknown command `x`.
- **An argument that starts with `-` is an option.** It is a flag of the subcommand when it is `--`
  followed by the flag's name in ASCII letters and hyphens, in any case, and optionally `=` and a value:
  `--ttl`, `--TTL=8h`. Anything else that starts with `-` is an unknown option, among them `-ttl`,
  `-p`, a bare `-`, a bare `--` (which does not end the options) and `--help=yes`. From v1.20 `create` has three short
  forms, `-y`, `-f` and `-q`, below.
- **`-h` and `--help`, in any case, ask for help.**
- **Any other argument is positional.** The subcommands `get`, `renew`, `release` and, from v1.05,
  `touch` take one, the lease ID, anywhere on the line among their flags, and from v1.13 `project
  create` takes one, the project's name. An empty argument is a
  positional argument.
- **From v1.13 `project` is a second command**, initially with `create` alone. [Project](#agentspace-project) lists the current subcommands. Every rule of this
  section holds for it as for `lease`, with `agentspace project` in place of `agentspace lease` in
  each message.

**A flag's value:**
- **It MAY follow the flag after an equals sign (`--ttl=8h`).** This form always gives a value:
  everything after the first `=` is the value, even when it starts with `-`, is `-h` or is
  `--help`. `--ttl=--help` is the value `--help`, and `--ttl=-h` the value `-h`, not a request for
  help.
- **It MAY be the next argument (`--ttl 8h`),** unless that argument starts with `--`. An argument
  that starts with a single `-` is taken as the value, so `--ttl -5m` gives the value `-5m`. A value
  MAY contain spaces when the shell passes it as one argument (`--ttl "1h 30m"`).
- **A next argument of exactly `-h`, in any case, is not taken as a value: it is a request for
  help**, as is `--help`, which starts with `--` and so is never a value in this position.
  `create --ttl -h` prints `create`'s help.
- **To give a value that starts with `--`, or a value of `-h`, use the `=` form.**
- **For any other value, the two forms MUST give the same result**, a value that contains a line
  feed included. The prototype treats `--project=<a value with a line feed>` as an unknown option
  instead, which is a defect, not behavior to copy (#0083).

**A switch, from v1.2: `create --resident`** (D138 R1; architect, 2026-12-05, for v1.2-T04, pin P1). It is `create`'s first flag
that takes no value, matched as any flag is, `--` and its name in any case:
- **The argument after it is never its value.** It is read as it would be on its own: `--resident
  yes` makes `yes` an unexpected positional argument, and `--resident -5m` makes `-5m` an unknown
  option.
- **`--resident=<x>` is a usage error, "takes no value", with `field` `resident`**, whatever `<x>`
  is, an empty value after the `=` included.
- **Given twice, in any case, it is "given twice"** with `field` `resident`, as any flag is.
- **On any other subcommand it is an unknown option.**

**A switch, from v1.05: `--wait`, on `create` and `get`** (D153 F2, D156 T5). It is read exactly
as `--resident` is, with `wait` in place of `resident`:
- **The argument after it is never its value.** `get --wait <id>` reads `<id>` as the lease ID, and
  `create --wait yes` makes `yes` an unexpected positional argument.
- **`--wait=<x>` is a usage error, "takes no value", with `field` `wait`**, whatever `<x>` is, an
  empty value after the `=` included.
- **Given twice, in any case, it is "given twice"** with `field` `wait`, as any flag is.
- **On `renew`, `release`, `touch` and `list` it is an unknown option**, with no `field`.
- **It pairs with no other flag**: no other flag on the line makes it a usage error, or is made one
  by it.

**The NVMe switch is available on `create` and `resize`** (D257 F2, D264). It follows the same rules as
`create --wait`, with the spelling given, without the dashes, as its `field`. Giving both spellings
is a usage error with `field` `ephemeral-local-nvme`. Other subcommands MUST refuse it as an unknown option.

**The `--all` switch on `lease list`** follows the same rules for values and repeats, with `field` `all`.


**Three switches, from v1.20: `--yes`, `--force` and `--quiet`, on `create` alone** (#0685; D249 W5, W9). Each has a short
form, `-y`, `-f` and `-q`, which is the same switch, in any case. What each does is [Output](#output)'s.
- **`--yes` and `--force` do the same**, and MAY both be given. On a line that names its size and its platform they change
  nothing.
- **The argument after one is never its value**, as for `--resident`. `--yes=<x>` is a usage error, "takes no value", and
  `-y=<x>` is an unknown option.
- **Given twice, in either form, it is "given twice"**, so `-y --yes` is.
- **Neither error carries `field`**, since contract v3's error schema has no value for these three.
- **On any other subcommand each is an unknown option**, and each pairs with no other flag.
- **A short form right behind a flag that takes a value is that value**, as anything else that starts with one `-` is:
  `--ttl -y` gives the value `-y`.

**Usage errors** (`usage`, exit 2):
- **An unknown command or subcommand.** Reading stops there, so nothing after it is checked, a
  `--help` included: `agentspace lease frob --help` is a usage error, because there is no level
  to print.
- **An unknown option**, at any level, including a flag that another subcommand has (`get --ttl
  8h`).
- **A flag with no value:** the flag is last on the line, or the next argument starts with `--`.
  `create --ttl --size m` is this error for `ttl`.
- **A flag with an empty value:** `--ttl=` or `--ttl ""`. A value of only whitespace is not empty
  here: it reaches the value's own check, which refuses it with `invalid_value`.
- **A flag given twice**, because the two values could disagree, whatever case each is spelled in.
  A caller MAY repeat `list --state`, `project create --platform`, `lease create --disk` (up to
  four disks) and `lease release --retain-data-dir` (one per disk). A repeated flag whose later occurrence has
  no value or an empty value is reported as that, "needs a value" or "has an empty value", not as
  given twice.
- **`--plan` with `--size`**, to `create`, in either order, because the plan picks the size (D75).
  It is reported where the later of the two flags stands, and a later one with no value or an
  empty value is reported as that instead. Its `field` is `plan` (architect, 2026-11-24, for
  v0.10-T01, pins P6 and P13).
- **`--board` or `--epic` with `--plan` or `--size`**, to `create`, in either order, because the
  epic carries the plan and the plan picks the size (D86). Each pair is reported where its later
  flag stands, and a later one with no value or an empty value is reported as that instead.
  **Its `field` names the board-side flag, whichever order the pair is in: `board` when `--board`
  is on the line, and otherwise `epic`**, as `--plan` with `--size` always names `plan`. Where the
  pair stands fixes only where the error ranks among the line's usage errors, never which `field`
  it carries (architect, 2026-11-25, for v0.11-T01, pin P4).
- **From v1.2, `--resident` with `--plan`, `--board` or `--epic`**, to `create`, in either order,
  because a resident lease has no plan, **and `--resident` with a `--size` whose value, normalized,
  is neither `xs` nor `m`**, a value that is no size at all included, because a resident lease
  takes those two sizes alone (D138 R1, D139 E2; architect, 2026-12-05, for v1.2-T04, pins P2 and P3). Each pair is reported
  where its later flag stands, and a later one with no value or an empty value is reported as
  that instead. **Its `field` is `resident`, whichever order the pair is in and whatever else is
  on the line.**
- **From v1.2, `--resident` with a value** (`--resident=<x>`), with `field` `resident` (pin P1).
- **From v1.05, `--wait` with a value** (`--wait=<x>`), to `create` or `get`, with `field` `wait`
  (D156 T5).
- **From v1.15, `--gpu` with `--plan`, `--board` or `--epic`**, to `create`, in either order, because no
  plan asks for a GPU, with `field` `gpu` whatever else is on the line; **and `--resident` with `--gpu`**,
  in either order, with `field` `resident`, as every pair of `--resident`'s has (D206 G1). Each pair is
  reported where its later flag stands, and a later one with no value or an empty value is reported as
  that instead. `--gpu` goes with `--size`, `--platform`, `--profile`, `--ttl` and `--wait`.
- **From v1.15, `--class` with `--gpu`, `--plan`, `--board` or `--epic`**, to `create`, in either order, with
  `field` `class` whatever else is on the line; **and `--resident` with `--class`**, in either order, with
  `field` `resident` (D206 G4c). Each is reported as a pair of `--gpu`'s is, and `--class` goes with the same
  flags.
- **`--label`, from v1.15, is in no pair**: it is a flag with a value that goes with every other flag of `create`,
  `--resident`, `--plan`, `--board`, `--epic`, `--gpu` and `--class` among them (D210 Y9). **Nor is `--for`, from
  v1.20**, in the same way (D248).
- **From v1.16, `--class` with `--memory`**, to `create`, in either order, since each asks for the lease's memory, with
  `field` `class` whatever else is on the line (D217 M5). It is reported as each other pair of `--class`'s is.
  `--memory` goes with every other flag of `create`, `--plan`, `--board`, `--epic`, `--resident`, `--gpu`, `--disk`
  and `--label` among them.
- **From v1.16, `--disk` more than four times**, to `create`, with `field` `disk` (D217 K1). The fifth is the error,
  where it stands; a fifth with no value or an empty value is reported as that instead. **`--disk` is in no pair**: it
  goes with every other flag of `create`, `--class` among them. The same disk given twice is no `usage` error but an
  `invalid_value`, since only the values say so ([Disk](#disk)).
- **`--ephemeral-local-nvme` with a value** (`--ephemeral-local-nvme=<x>`) to `create` or `resize`, with `field` `ephemeral-local-nvme`.
- **An unexpected positional argument:** a second ID, or any positional argument to `create` or
  `list`.
- **`agentspace` with no command, and `agentspace lease` or `agentspace project` with no
  subcommand**, so that a script
  never mistakes help text for JSON.
- **A missing lease ID** for `get`, `renew`, `release` or `touch`, a missing `--project` or `--host` for
  `create`, and from v1.13 a missing name for `project create`.
- **From v2, a missing partner, to `create`** (D84, D86; architect, 2026-11-25, for v0.11-T01, pin
  P4): `--board` without `--epic` and `--epic` without `--board`, because one names the board and
  the other the card on it, and `--turn` without `--plan` or `--epic`, because there is no plan to
  pick a turn from. For a missing partner of a pair, its `field` is the flag that is missing, as a
  missing `--project` names `project`: `epic` for `--board` without `--epic`, and `board` for
  `--epic` without `--board`. For `--turn` without a plan, which has two sources, it is `turn`.

**Which error is reported:**
1. **`-h` or `--help` anywhere on the line, before any unknown command or subcommand, prints the
   help of the level reached so far and exits 0**, whatever else is on the line, an earlier usage
   error included. Nothing else on the line is checked or done: `agentspace lease create --help
   --ttl 99d` prints help and creates nothing, and `agentspace --help lease` prints the top level's
   help.
   - **This holds in a flag's value position too:** `create --ttl --help` and `create --ttl -H`
     print `create`'s help. Only the `=` form makes `--help` a value.
2. **Otherwise, an unknown command or subcommand is reported** as soon as it is read, even when an
   unknown option comes before it on the line: `agentspace --project x lease create` reports the
   unknown command `x`, not the unknown option `--project`.
3. **Otherwise, the first of the other usage errors in line order is reported**: an unknown option,
   a flag with no value or an empty value, a flag given twice, a pair of flags that cannot be given
   together, or an unexpected argument. The pairs are `--plan` with `--size`, from v2 `--board`
   or `--epic` with `--plan` or `--size`, and from v1.2 `--resident` with `--plan`, `--board`,
   `--epic` or a `--size` it does not take; each is placed in line order where its later flag
   stands, as the list below says. From v1.2, `--resident` with a value is one of them too, and
   from v1.05, `--wait` with a value. From v1.15 the pairs of `--gpu` and of
   `--class` are among them, and from v1.16 `--class` with `--memory` and a fifth `--disk`.
   From v1.22 that also covers `--ephemeral-local-nvme` with a value.
4. **Otherwise, a missing command, subcommand, lease ID, `--project` or project name is reported, and then, for
   `create` from v2, a missing partner of `--board`, `--epic` or `--turn`**, in the order of the
   list below.
5. **Only when the line has no usage error are the values checked**, in the order of
   [Exit codes and errors](#exit-codes-and-errors).

**From v1.20 a `create` that leaves its size or its platform out, with no yes, is a `usage` error too** ([Output](#output);
D249 W6). It is reported last of all these: once the line has no other usage error and every value has passed its checks,
the board read and `--turn` included, since what it says is how the request was read.

**Which of `create`'s pairs and partners is reported** (architect, 2026-11-25, for v0.11-T01, pin
P4). These are the order that steps 3 and 4 give them:
1. **A pair of flags that cannot be given together is an error at the position of its later
   flag**, and takes its place in step 3's line order there, among the line's other usage errors.
   The pairs are `--plan` with `--size`, `--board` with `--plan`, `--board` with `--size`, `--epic`
   with `--plan`, and `--epic` with `--size`, and from v1.2 `--resident` with `--plan`, `--board`,
   `--epic`, or a `--size` whose normalized value is neither `xs` nor `m` (architect, 2026-12-05, for v1.2-T04, pins P2
   and P3), and from v1.15 `--gpu` with `--plan`, `--board` or `--epic`, and `--resident` with `--gpu`
   (D206 G1), and `--class` with `--gpu`, `--plan`, `--board` or `--epic`, and `--resident` with `--class`
   (D206 G4c), and from v1.16 `--class` with `--memory` (D217 M5).
2. **When the later flag of a pair has no value or an empty value, that is the error reported at
   its position**, not the pair, as for `--plan` with `--size` in v1.
3. **When two pairs end at the same flag, the pair whose earlier flag stands first on the line is
   reported** (architect, 2026-11-25, for v0.11-T01, pin P20). So
   `create --project x --board B --epic 7 --plan p.json` reports `--board` with `--plan`.
4. **With three or more of `--board`, `--epic`, `--plan` and `--size` on a line, the first pair in
   line order is reported**, by rules 1 and 3. So `create --project x --plan p.json --board B
   --size m` reports `--board` with `--plan` at `--board`, before `--plan` with `--size` at
   `--size`.
5. **A pair's `field` is the board-side flag, never the one that stands later:** `board` whenever
   `--board` is on the line, `epic` when only `--epic` is, and `plan` for `--plan` with `--size`.
   So `create --project x --epic 7 --plan p.json --board B` reports `--epic` with `--plan`, at
   `--plan`, with `field` `board`. **A pair of `--resident`'s names `resident`**, whatever else is
   on the line (architect, 2026-12-05, for v1.2-T04, pin P2): `create --project x --epic 7 --resident --board B` reports
   `--resident` with `--epic`, at `--resident`, with `field` `resident`. **From v1.15 a pair of `--gpu`'s
   names `gpu`**, whatever else is on the line, but for the one with `--resident`, which names
   `resident` (D206 G1), **and a pair of `--class`'s names `class`**, the ones with `--gpu` and, from v1.16, `--memory` included, but for
   the one with `--resident`, which names `resident` (D206 G4c).
6. **Only when step 3 finds nothing are the missing partners looked for**, in step 4, in this
   order: a missing command, subcommand, lease ID, `--project` and `--host`; then `--board` without
   `--epic`; then `--epic` without `--board`; then `--turn` without `--plan` or `--epic`. So
   `create --project x --host build --board B --turn T01` reports `--board` without `--epic`, field `epic`, and
   `create --board B` with no `--project` reports the missing `--project`.
7. **A pair's message names its two flags in a fixed order**, `--board` or `--epic` first and then
   `--plan` or `--size`, as `--plan` with `--size` is always named in that order, whichever stands
   first on the line ([Messages](#messages)). **A pair of `--resident`'s names `--resident`
   first** (architect, 2026-12-05, for v1.2-T04, pin P2), **any other pair of `--class`'s names `--class`
   first** (D206 G4c), **and any other pair of `--gpu`'s names `--gpu` first** (D206 G1).

### Concurrency and atomicity

- **Commands MUST be safe to run at the same time from several processes.** Each command's effect
  on a lease MUST be atomic: another command sees the lease either before it or after it, never
  half changed.
- **`get` and `list` MUST NOT wait for a command that changes leases.** They see the leases as they
  were before that command or as they are after it.
- **From v1.05, `create --wait` and `get --wait` MUST NOT take the lease state lock while they
  poll** (D153 F2), and so never hold another command back while they wait. `create --wait` lets
  the lock go once its lease is recorded and placed, before its first poll; each poll then reads
  the leases as `get` does.
- **From v1.08, the ssh of a `touch` or `renew` MUST run with the lease state lock freed** (D171
  G4): after the record is written, and for `renew` after the certificate is committed and the
  project's stable alias kept, so that a connection of up to 90 seconds, or 4 minutes to a Windows
  host, to a host that is stopped holds no other command back ([`touch`](#agentspace-lease-touch)).
- **`create`, `renew`, `release` and `touch` MUST wait for one another for up to 30 seconds, and
  MUST NOT wait longer. One that cannot start within 30 seconds MUST fail with `internal`, change
  nothing, and say to try again** (architect ruling, 2026-11-18). `release` of a lease that needs
  no change MAY wait too.
- **`create` reads and parses the plan of `--plan` before it starts to wait**, as it checks every
  value before then, so a plan that is not well formed, or is large, never lengthens how long
  `create` holds the others back, and is refused with `invalid_value` without waiting for them
  (architect, 2026-11-24, for v0.10-T01, pin P28; [Plan](#plan)).
- **From v2, `create` reads the board of `--board` and `--epic` before it starts to wait too**, its
  requests' 30 seconds each included, so a slow or refused board read never holds the lease
  records, and a refused epic never touches them ([The board read](#the-board-read)).
- **A command that fails MUST leave every lease as it was before the command**, except as the
  bullets below allow.
  - **A failed `create` MUST remove every file and folder it made for the lease** (its key, its
    certificate, its alias file and its folder, a key whose certificate could not be signed
    included), **and MUST leave no lease record (#0029).** A later `create` MUST NOT fail because
    of anything an earlier failed one left.
    - **A removal can fail too** (a file held open, a rule that forbids the delete). When one does,
      `create` MUST name each file or folder it could not remove in its `internal` message, and
      still MUST leave no lease record, so none that is `ready`. It MUST change nothing else: no
      other lease, no file it did not make. A leftover is a file, or a folder that holds no
      leftover file, and is named in its home-relative form, as `~/.agentspace/leases/<id>/id_ed25519` (the
      [`internal` message rule](#exit-codes-and-errors) forbids an absolute path). A folder that
      still holds a leftover file need not be named, since the file's name says where it is.
    - **A leftover that is not under the home folder**, such as an alias file in an
      `AGENTSPACE_SSH_DIR` elsewhere, **is named by what it is and its own name, with no folder**:
      `the host alias file <alias>` (architect, 2026-11-19, gap FA-04).
    - **What it MAY leave in the OpenSSH client configuration** is the line that pulls aliases in,
      a dated backup of the configuration from before that line was added, and the folder of alias
      files. None of them is a lease's, and each stays ([docs/state.md](state.md#creation-in-order)).
    - **From v1.12, a `create --wait` whose sign-in expires during its wait has already made its lease**,
      so it is the exception to this rule: it leaves the lease's record, `released`, or as it was when its
      release fails ([The sign-in check](#the-sign-in-check)).
    - **A `create` that was killed is not a failed one**, and can leave a lease's files with no
      record; what a later `create` does then is [docs/state.md](state.md#the-alias-file)'s.
  - **A failed `renew` MUST leave the lease's `expires_at`, `ttl_seconds` and certificate as they
    were (#0041).** An implementation that puts the new certificate in place before recording it
    MUST put the previous one back before it fails.
  - **A failed `release` MUST NOT leave a lease `ready` or `expired` with its key, certificate or
    alias gone (#0041).** It leaves the lease as it was, or `released` with some of the three left
    behind. A retried `release` MUST then delete whatever is left
    ([`release`](#agentspace-lease-release)).
  - **The connections a failed `release` already ended stay ended.** They cannot be restored, and
    are a change of a failed command that is not undone (architect, 2026-11-21, for v0.08-T01).

### The project check

**From v1.13, a `create` for a project agentspace does not know fails at once, with `unknown_project`,
exit 3, and leaves nothing** (#0515; D191 U1, U2).
- **A project is known when the project list has an entry for it, whatever platforms the entry approves,
  or when the named host exists on the lease's platform**, in any state, listed or not (D191 U3,
  D259 H1). A sibling alone does not make it known.
- **When:** after the command line and its values are checked, the board read included, and after the
  no-home failure of the state folder, and before [the sign-in check](#the-sign-in-check), the lease state
  lock and the lease records ([Exit codes and errors](#exit-codes-and-errors) gives the order). So it holds
  no other command back, and it needs no sign-in.
- **It comes before anything else about the request is judged**, so an unknown project is refused alike
  with a platform, profile or size that agentspace does not support and with a plan that no size holds
  (architect, 2026-12-23, for v1.13-T01, pin N3).
- **What it is:** the driver's check ([docs/driver.md](driver.md#check_project)), a read of files on the
  caller's machine. It MUST NOT write anything, take a lock or call a backend.
- **An unknown project is `unknown_project`, and nothing is written:** no lease, credential, alias, host
  record or folder, and no work is started. `--wait` changes nothing of it. **The caller SHOULD check the
  name first**, and create the project, with `agentspace project create <project>`, only when the name is
  right.
- **What cannot be read MUST NOT make a project unknown**: the command goes on, and is answered as it was
  before v1.13. With an expired sign-in that is `sign_in_expired`. A supported request then fails with
  `internal` when its lease is placed, and one that is answered without those files, for a value agentspace
  does not support or a plan that no size holds, is an `unsatisfiable` lease with its reasons. The driver
  decides again as it places the lease, and a project it finds unknown then is the same error, with nothing
  recorded (pin N2).

### The sign-in check

**From v1.12, every `create`, `renew` and `touch`, and every `--wait`, checks that the caller's AWS
sign-in works, and fails at once when it does not** (#0502; D187, D188). Nothing in agentspace works
without it: compute cannot be made, and a lease that is `ready` cannot be connected to.
- **Which commands:** `create`, `renew` and `touch`, whatever the lease's state is or would be, and
  `get --wait`, though its lease is no longer `pending`. **`get` without `--wait`, `list`, `release` and
  every help MUST NOT check it.**
- **When:** after the command line and its values are checked, the board read included, and after the
  no-home failure of the state folder, and from v1.13, for `create`, after
  [the project check](#the-project-check), and before the lease state lock is taken or the lease records are
  read ([Exit codes and errors](#exit-codes-and-errors) gives the order). So a command that fails it holds
  no other command back and has read no lease: a `renew` of an ID that no lease has is `sign_in_expired`,
  not `not_found`, while the sign-in is expired. A command with no driver makes no check.
- **What it is:** the driver's check of its backend's sign-in
  ([docs/driver.md](driver.md#check_sign_in)), one short call of at most 20 seconds (architect, 2026-12-22, for v1.12-T01,
  pin P2). **What the call answers, on either stream, MUST NOT be printed, logged or stored**, not even
  masked, and MUST NOT reach a message or a document.
- **An expired or missing sign-in is `sign_in_expired`, exit 1, and nothing is written:** no lease,
  credential, alias, host record, renewal or touch, and no work is started.
- **Any other outcome MUST NOT fail the command, print anything or change its output**: a check that could
  not be made, did not end in its 20 seconds, or failed for any other reason. The command goes on as it
  did before v1.12, so a fault that may pass is still retried (D187 F3).
- **During a wait:** after a poll's sleep, and before it reads the lease, `--wait` MUST check again when 20
  seconds or more have passed since its last check ended, by the CLI's whole-second clock, and MUST NOT
  check again sooner (architect, 2026-12-22, for v1.12-T01, pin P5). So about 25 seconds at most pass
  between the end of one check and the start of the next, inside D188 L3's 30.
  - **D188 L3's "at least every 30 seconds" does not cover a check that itself runs to its 20-second
    bound**: about 45 seconds then pass between one check's start and the next one's. Nor does it cover a
    poll whose check of a `pending` lease runs to that check's own 20 seconds
    ([docs/driver.md](driver.md#check_pending)), which delays the next sign-in check by as much.
  - **A check can carry a wait past its bound**: the wait ends only at a read, and a check just before the
    last read adds up to its 20 seconds to the second and the poll that
    [`get`](#agentspace-lease-get) allows.
- **When the sign-in has expired during a wait, the wait ends at once with `sign_in_expired`:**
  - **`create --wait` MUST release the lease it made**, as [`release`](#agentspace-lease-release) does, and
    its message names it. When that release fails, the message says so and gives the command that releases
    it. **A lease that has become `ready` by then is released too, with the same failure**, since nobody
    could reach it (D187 F4; architect, 2026-12-22, for v1.12-T01, pin P6). A lease that has become
    `unsatisfiable` by then has nothing to release, so it is printed as the wait's next read would have
    printed it, with exit 0 (the same pin).
  - **`get --wait` MUST leave its lease as it is.**

### The board read

**`create --board <id> --epic <ticket>` reads the epic's plan from the caller's localswim board,
and only reads (D86).** localswim is the caller's own board, run as the caller's own Windows user on
the caller's machine. This section is what the lease CLI does to reach it; how localswim answers is
localswim's (its `docs/openapi.yaml` and `docs/windows-operations.md`). Which plan the epic holds is
[The plan block](#the-plan-block)'s.

**When it happens:**
- **Only on a `create` with `--board` and `--epic`, and only once the command line has no usage
  error** ([Command lines](#command-lines)) **and every value on it has passed its form and range
  checks, `--size` and `--ttl` included; `--turn` is matched against the plan only after the board
  read** (architect, 2026-11-25, for v0.11-T01, pin P20). The full order is
  [Exit codes and errors](#exit-codes-and-errors)'s. A command line that fails any other check
  never reaches the board.
- **Before `create` waits for any other command and before it reads the lease records**, as a
  `--plan` file is read ([Concurrency and atomicity](#concurrency-and-atomicity)).
- **Once for each `create`.** Nothing read from a board is kept for a later command, except what
  the lease's record keeps ([What is recorded](#what-is-recorded)).

**Finding the board: localswim's service receipt** (D86, D89; localswim's
`docs/windows-operations.md`, "The receipt"):
- **The receipt is `<LOCALAPPDATA>\localswim-v2\service.json`**, where localswim documents it,
  `LOCALAPPDATA` being the caller's system's per-user application data folder
  ([Environment](#environment); architect, 2026-11-25, for v0.11-T01, pin P16). A relative
  `LOCALAPPDATA` is resolved against the working folder of the command. **No variable of
  agentspace's moves the receipt** (architect, 2026-11-25, for v0.11-T01, pin P9).
- **It is read afresh for each `create`, whole, and closed at once**, as localswim asks of a reader.
  A read that fails is refused at once, and is not tried again within the command.
- **Its rules are localswim's:** one JSON object in UTF-8, a leading byte order mark accepted,
  holding `base` and `credential_directory`, each a string and each once, and any other member
  ignored. A receipt that breaks them is refused.
- **The base is the receipt's `base`, and MUST be exactly `http://127.0.0.1:<port>`**, localswim's
  own receipt form, so the token never leaves the caller's machine (D89 as changed for v0.11-T01;
  architect, 2026-11-25, for v0.11-T01, pin P19). "Exactly" means, character by character:
  - **The scheme is `http`, in lowercase, then `://`.** `HTTP://`, `https://` and any other scheme
    are refused.
  - **The host is `127.0.0.1`**, with no user information (no `@`), no trailing dot, and no other
    spelling of the loopback address: `localhost`, `127.1`, `[::1]` and `0x7f.0.0.1` are refused.
  - **Then `:` and the port, 1 to 5 ASCII decimal digits with no leading zero, whose value is
    from 1 to 65535.** A base with no port is refused.
  - **Then nothing:** no `/`, no path, no `?` or query, no `#` or fragment, and no whitespace.
- **The connection is made to 127.0.0.1, at the base's port, directly, never through a proxy**,
  whatever the environment says: `HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY` and `NO_PROXY`, in any
  case, change nothing ([Environment](#environment); architect, 2026-11-25, for v0.11-T01, pin
  P19).

**The credential: localswim's Bot token, read for the one read and dropped** (D86, Q17;
localswim's `docs/windows-operations.md`, "The credential folder" and "The credential files"):
- **The token is in `bot.json`, in the folder the receipt's `credential_directory` names**,
  protected with Windows' data protection for the caller's Windows user, and is decrypted for the
  read, as localswim documents and as its own readers do. The file's rules are localswim's: one
  JSON object of exactly the members `format`, `format_version`, `role` and `token_dpapi_hex`,
  `role` being `bot`, and a token of 43 characters of unpadded base64url once decrypted. A file
  that breaks them, or that cannot be decrypted, is refused.
- **The token MUST NOT be printed, logged, written to agentspace's state or to any file, put in an
  environment variable, put in a URL, or passed as a command argument** (D86; AGENTS.md, "The
  board"). It is sent in the `Authorization` header of the read's requests and nowhere else, and
  is dropped once the read ends, whatever its outcome.
- **No message carries the token, a part of it, or anything derived from it.**
- **agentspace keeps no credential of its own for a board, and adds no file** (D86, Q17).
- **On a system with no Windows data protection, the credential cannot be read**, and the read
  fails as an unreadable credential does (below). Contract v3's caller runs on Windows (D8).

**The requests** (D86, D89 as changed for v0.11-T01; architect, 2026-11-25, for v0.11-T01, pins P2
and P17; localswim's `docs/openapi.yaml`, operation `readBoard`):
- **One GET of localswim's focused ticket view, with the card's prose:**
  `<base>/api/2026-11-10/boards/<board>?view=ticket&ticket=<n>&include_prose=true`, where `<base>`
  is the receipt's base, `/api/2026-11-10` is the API's path as localswim's `docs/openapi.yaml`
  gives it under `servers`, `<board>` is the normalized [board](#board) ID, and `<n>` is the
  normalized [epic](#epic) ticket.
- **Its headers are `Authorization: Bearer <token>`** and those the HTTP client sends with every
  request (`Host`, and MAY be `User-Agent`, `Accept` and `Connection`). **It MUST NOT carry a body,
  a cookie, an `Origin`, an `If-None-Match`, or an `Accept-Encoding` that asks for anything but
  `identity`.**
- **After a 404 that is localswim's `not_found` (below), one more GET, of the board's summary
  view:** `<base>/api/2026-11-10/boards/<board>?view=summary`, with the same headers, to tell an
  unknown ticket from an unknown board, since localswim answers 404 for both alike. Its body is
  read only as far as a 404's is (below). **The card itself is read once** (D86), and a read
  refused this way costs at most two GETs.
- **A 404 counts as not found only when its body is localswim's Problem document**, a JSON object
  whose `code` is `not_found`, given with the media type `application/problem+json` (architect,
  2026-11-25, for v0.11-T01, pin P17). **The media type is the `Content-Type`'s type and subtype,
  compared without regard to case, with any parameters, such as `charset`, ignored** (architect,
  2026-11-25, for v0.11-T01, pin P26), so
  `Application/Problem+JSON; charset=utf-8` is that media type. Any other 404
  is the "did not answer" case below, so a path localswim later retires reads as a failure of
  agentspace's, never as an unknown board or ticket.
- **No other request is made**, to the board or anywhere else. These two are the only
  HTTP requests the lease CLI makes; its one other use of the network is the ssh that a `touch` or a
  `renew` starts ([`touch`](#agentspace-lease-touch)).

**The client only reads** (D86):
- **Every request is a GET**, made through one function that takes no method and has no way to
  send another. No code path of the lease CLI can send POST, PUT, PATCH, DELETE, HEAD, OPTIONS or
  any other method to a board, whatever the token permits. Bot's token can write, so this is what
  keeps agentspace to reads (Q17).
- **Conformance MUST show it** (D86, D88): its stand-in board answers any method but GET with a
  failure that the case reports.

**Bounds** (architect, 2026-11-25, for v0.11-T01, pins P1 and P2):
- **A redirect is never followed.** A 3xx answer is the "did not answer" case below.
- **Each request has 30 seconds, from the start of its connection to the last byte of its answer.**
  A request that runs past them is ended, and is the "did not answer" case below.
- **A 200 answer's body is read to at most 67108864 bytes (64 MiB), counted as received.** A body
  that a `Content-Length` says is larger is refused before it is read, and one that grows past the
  bound as it is read is refused once the next byte arrives: a build MUST NOT read more than
  67108865 bytes of it. **The bound counts the body's bytes the lease CLI takes, not what its HTTP
  client buffers below that**: a transport's read-ahead of at most 128 KiB past the bound, never
  handed to the CLI, is not a read past it (architect, 2026-11-25, for v0.11-T02, S02's report). A description is at most 4194304 characters (localswim's `Card`), and the
  answer's comments come on top of it with no bound, so the bound is on the answer.
- **A 404's body is read under the same bound**, only to find whether it is localswim's
  `not_found`; one larger than the bound is not. **Any other answer's body is not read beyond what
  the HTTP client needs to close the connection.** No body is ever quoted.

**What is read from a 200 answer** (D86; architect, 2026-11-25, for v0.11-T01, pin P1): the body is
one JSON object, localswim's `TicketInspection`, of which the lease CLI reads three members and no
more:

| Member | Type | Use |
|---|---|---|
| `card.revision` | Integer, 1 to 9007199254740991, written as digits alone | The card's revision as read, kept in the lease's record ([What is recorded](#what-is-recorded)) |
| `card.archived` | Boolean | `true` is refused: an archived epic is not one being worked (D86) |
| `prose.description` | String | The description, from which [The plan block](#the-plan-block) takes the plan |

- **Every other member MUST be ignored, whatever it holds**: `prose.comments`, `relationships`,
  `parent`, `children` and `related_card` among them, and the card's title, lane, owner and
  priority. **The lease CLI MUST NOT print or record any of them** (architect, 2026-11-25, for v0.11-T01, pin P1), so a change to them in
  localswim never changes what the lease CLI does.
- **A body that is not one JSON object, or in which any of the three is missing or is not of its
  type, is refused** as an answer that could not be read, an `internal` error (below). Two such
  answers are named here, so that no build reads them otherwise (architect, 2026-11-25, for
  v0.11-T01, pin P26):
  - **`card.revision` MUST be a JSON integer written as digits alone, from 1 to
    9007199254740991, or the answer is refused.** `5.0`, `5e0`, `-5`, `0`, a string such as `"5"`
    and a number above the bound are each refused, though `5.0` and `5e0` are whole numbers.
  - **An answer that cannot be read as JSON of its type is refused whole**, a
    `prose.description` holding an unpaired surrogate, such as `"\ud800"`, included. The answer is
    read as JSON before the description is looked at, so such a description never reaches
    [The plan block](#the-plan-block)'s checks, and is never `invalid_value` for `epic`.

**Each outcome** (D86; architect, 2026-11-25, for v0.11-T01, pins P1, P2, P11 and P13). The first
row that applies is the outcome, and only one is reported:

| What happens | Error | `field` | Message |
|---|---|---|---|
| `LOCALAPPDATA` unset, empty or only whitespace | `internal` | None | `agentspace lease create failed: LOCALAPPDATA is unset or empty, so localswim's service receipt cannot be found. Nothing was recorded.` |
| Nothing at the receipt's path; a folder, a link or anything else there is the next row (architect, 2026-11-25, for v0.11-T03, pin P8) | `internal` | None | `agentspace lease create failed: localswim's service receipt was not found; localswim may not be running. Nothing was recorded.` |
| The receipt cannot be read, breaks localswim's rules, or has its `base` missing or not of the form above (architect, 2026-11-25, for v0.11-T01, pins P19 and P26) | `internal` | None | `agentspace lease create failed: localswim's service receipt could not be read. Nothing was recorded.` |
| `bot.json` missing, unreadable, breaking localswim's rules, or not decrypted to a token | `internal` | None | `agentspace lease create failed: The board's credential could not be read. Nothing was recorded.` |
| No connection, a connection refused, reset or closed before the whole answer arrived, or 30 seconds passed | `internal` | None | `agentspace lease create failed: The board at 127.0.0.1:<port> did not answer. Nothing was recorded.` |
| 200, with a body larger than 64 MiB | `invalid_value` | `epic` | `Epic '<value>' carries no usable plan: the board's answer for this card is larger than 64 MiB.` |
| 200, with a body that is not the shape above | `internal` | None | `agentspace lease create failed: The board's answer could not be read. Nothing was recorded.` |
| 200, with `card.archived` `true` | `invalid_value` | `epic` | `Epic '<value>' is archived. Name an epic that is being worked.` |
| 200, with a description [The plan block](#the-plan-block) refuses | `invalid_value` | `epic` | `Epic '<value>' carries no usable plan: <why>.`, `<why>` as that section gives it |
| 404 that is localswim's `not_found`, then 200 from the summary view | `invalid_value` | `epic` | `No card of ticket '<value>' on board '<board>'. Give the epic's ticket number, as in '52'.` |
| 404 that is localswim's `not_found`, then the same from the summary view | `invalid_value` | `board` | `No board of ID '<value>' that agentspace can read.` |
| 404 that is localswim's `not_found`, then any other outcome of the summary view | As that outcome's row, for the summary view | | |
| 401 or 403 | `internal` | None | `agentspace lease create failed: The board refused agentspace's credential. Nothing was recorded.` |
| Any other status: 1xx, a 2xx other than 200, 3xx, 400, a 404 that is not localswim's `not_found`, 405, 406, any other 4xx, and 5xx | `internal` | None | `agentspace lease create failed: The board at 127.0.0.1:<port> did not answer. Nothing was recorded.` |

- **`<value>` is the `--epic` value as given in an `epic` row, and the `--board` value as given in
  the `board` row**, quoted by [Messages](#messages)' rules. **`<board>` is the normalized board
  ID**, and **`<port>` is the base's port, as the receipt gives it**, the one part of a URL an
  `internal` message carries (D86).
- **Every message here is in agentspace's own words** (#0041): **none carries the token, a URL
  beyond the address and port, a path, the board's answer, an operating system's error text, or
  any of localswim's own text**, a Problem document's `title`, `detail` or `code` included. The
  message for a board that is not found names no credential or role (architect, 2026-11-25, for v0.11-T01, pin P13).
- **A 404 for the board covers every board localswim will not show the caller**: no board of that
  ID, a board Bot is not a member of, and a board that failed localswim's startup admission
  (localswim's `docs/openapi.yaml`, `readBoard`). A closed board's ticket view is read as any
  other's.
- **A credential refused is not tried again within the command.** localswim's credential changes
  when it starts afresh, and the next `create` reads the receipt and the credential again
  (localswim's "The credential folder").
- **Each `invalid_value` here is a value's error, and each `internal` here is reported among the
  values**, before the lease records are read ([Exit codes and errors](#exit-codes-and-errors),
  "When several errors apply", step 2). Every one records no lease, and creates and changes
  nothing.

#### What is recorded

**A lease whose plan came from a board keeps where it came from in its record** (D86; architect,
2026-11-25, for v0.11-T01, pin P7), as [docs/state.md](state.md) places it:
- **`plan_source`: the board, the ticket and the card's revision as read**: the normalized board
  ID, the normalized ticket as an integer, and `card.revision` as the answer gave it.
- **The plan as read**, the plan document the block held, kept as a `--plan` lease's plan is kept
  ([Plan](#plan)).
- **A lease made with `--plan` has no `plan_source`**, and one made without a plan has neither.

**No output prints any of them** (D87). The lease document of a board lease is the document the
same plan given with `--plan` would print, with the same members (D83):
- **`sized_for.plan` is the plan document's own `name`**, as written in the block, and is left out
  when the plan has none. It is never the board's ID, the board's name, the epic's ticket or the
  card's title (D75, D87).
- **The board, the ticket, the revision, the description and the plan are in no output**, an
  error's message included, except that a refusal's message quotes the `--board` and `--epic`
  values the caller gave, and the normalized board ID ([Messages](#messages)).

## The lease

### Fields

**One lease document is printed by `create`, `get`, `renew`, `release` and, from v1.05, `touch`,
and `list` prints an array of them.** Its schema is
[`lease.output.schema.json`](../schemas/lease.output.schema.json).

| Field | Type | Present | Meaning |
|---|---|---|---|
| `id` | String, lowercase UUIDv4 | Always | The lease's ID, chosen by agentspace at `create`. |
| `project` | String, [project name](#project) | Always | The project the lease is for. |
| `host` | String, [hostname](#host) | Every lease made from v1.23 | The name given to `create`, on every platform and in every state. |
| `state` | String, [state](#states) | Always | Where the lease is in its life, as of now. |
| `platform` | String, [platform](#platform) | Always | The platform asked for, normalized. |
| `profile` | String, [profile](#profile) | Always | The software profile asked for, normalized, or, when none was asked for, the platform's default profile ([Profile](#profile)). |
| `size` | String, [size](#size) | Always | The size asked for, normalized, or, for a lease created with a plan, the size picked for the plan ([Plan](#plan)), which is `xl` for a lease whose reason is `plan_too_large` (D75, D81). It stays that size even when larger compute serves the lease (D66). |
| `sized_for` | Object | Every lease created with a plan, from `--plan` or `--epic`, in every state | What the lease was sized for; see below. |
| `sized_for.plan` | String, [name](#plan) | Inside `sized_for`, when the plan's `name` is given and not `null` | The plan's `name`, as written in the plan. |
| `sized_for.turn` | String, [name](#plan) | Inside `sized_for` | The name of the turn the lease is for, as written in the plan: the one `--turn` named, or the plan's busiest turn (D84). |
| `sized_for.agents` | Integer, 2 to 1025 | Inside `sized_for` | That turn's agents at once, its dev lead included. |
| `resident` | Boolean, always `true` | Every lease created with `--resident`, in every state, from v1.2 | The lease is a resident lease ([`create`](#agentspace-lease-create); D138 R2 and R3; architect, 2026-12-05, for v1.2-T04, pin P6). Never `false`: a lease that is not resident has no `resident` member. |
| `gpu` | String, `l4` or `l40s` | Every lease created with `--gpu`, in every state, from v1.15 | The [GPU](#gpu) model asked for, normalized (D206 G1, G2). A lease that asked for none has no `gpu` member. |
| `class` | String, `c`, `m` or `r` | Every lease created with `--class`, in every state, from v1.15 | The [class](#class) asked for, normalized (D206 G4c). A lease that asked for none has no `class` member. |
| `memory_gib` | Integer, 1 to 65536 | Every lease created with `--memory`, in every state, from v1.16, and from #0608 every lease created with a plan but one that is `plan_too_large` | The [memory](#memory) asked for, in GiB (D217 M2): `--memory`'s, the plan's ([Plan](#plan); D217 M4), or the larger when both ask. A lease that asked for none has no `memory_gib` member. |
| `disks` | Array of objects, 1 to 4 | Every lease created with `--disk`, in every state, from v1.16 | The [disks](#disk) asked for, in the order they were given (D217 K1). A lease that asked for none has no `disks` member. |
| `disks[].name` | String | Inside each disk | The disk's name, in lowercase, or on a Windows platform its letter, `D` to `G`, in uppercase (D219 N1). |
| `disks[].gib` | Integer, 32 to 512, or to 16384 on a Windows platform | Inside each disk | The disk's size asked for, in GiB. |
| `disks[].iops` | Integer, 3000 to 80000 | Inside a disk of a lease made before v1.17 that was given `iops=` | The IOPS asked for then. No program acts on it (D230 X3, X4). |
| `disks[].mbps` | Integer, 125 to 2000 | Inside a disk of a lease made before v1.17 that was given `mbps=` | The MiB/s asked for then. No program acts on it (D230 X3, X4). |
| `fast_scratch` | Boolean, always `true` | Every lease created with `--ephemeral-local-nvme`, in every state, from v1.22 | The lease asked for [fast scratch](#fast-scratch). The member MUST be absent otherwise. |
| `for` | String, [for](#for) | Every lease created with `--for`, in every state, from v1.20 | The project the lease's host is for, a project name in lowercase (D248). A lease created without one has no `for` member. |
| `label` | String, [label](#label) | Every lease created with `--label`, in every state, from v1.15 | What the lease's host is for, normalized: a ticket as `#` and 4 to 6 digits, from v1.20 with `-` and a word behind it when it was given one (D248), or a keyword as it was typed (D210 Y9). A lease created without one has no `label` member. |
| `ttl_seconds` | Integer, 60 to 86400 | Always | The TTL of the current certificate, or of the one asked for if none was issued. |
| `created_at` | String, [time](#times) | Always | When `create` recorded the lease: a whole second during the `create` command. |
| `expires_at` | String, [time](#times) | `ready` and `expired`; `released` if it was ever ready | When the current certificate stops being accepted for new connections: its issue time plus `ttl_seconds`. An older certificate MAY outlive it; see "What expiry and release do not do" under [States](#states). |
| `released_at` | String, [time](#times) | `released` only | When `release` released the lease. |
| `ssh` | Object | `ready` only | How to connect; see below. |
| `ssh.host_alias` | String | Inside `ssh` | The name to give `ssh`: `ssh <host_alias>`. |
| `ssh.user` | String, user name | Inside `ssh` | The user the alias logs in as: 1 to 64 letters, digits, `.`, `_` and `-`, not starting with `.` or `-`. |
| `reasons` | Array of objects, 1 to 7 | `unsatisfiable` only | Why the request cannot be met; see below. |
| `reasons[].code` | String | Inside each reason | One of the reason codes below. |
| `reasons[].message` | String | Inside each reason | One sentence for a person, naming the value that cannot be met. |

**`expires_at` is the issue time plus the TTL, not `created_at` plus the TTL.** For a lease that
`create` answered `ready`, the certificate is issued during `create`, so the two differ by no more
than the time `create` took, and either MAY come first. For a lease that `create` answered
`pending`, it is issued when agentspace places the lease, which can be minutes after `created_at`
([States](#states)), so the issue time is later than `created_at` by up to that long; `expires_at`
is still the issue time plus the TTL exactly.

**`ssh.host_alias` is `agentspace-<project>-<first 8 hex digits of id>`**, for example
`agentspace-swimcoach-3f2a9c1e`, on every platform: the platform is not in it (architect,
2026-11-26, for v0.12-T01, pin P7). A caller MUST treat it as an opaque name to pass to `ssh` or
to any client that reads the OpenSSH client configuration, and MUST NOT build it from the ID itself.
**Two kept leases MUST NOT share a host alias:** `create` MUST choose an ID whose alias no kept
lease uses, in any state, and MUST draw a new ID, as many times as it takes, while the one drawn
has an alias that a kept lease uses. A build MAY bound the draws at no fewer than 100, and MUST
then fail with `internal` when none is free; a project would need billions of kept leases for that
to happen. Only kept leases count: an alias file that no record names makes `create` fail, and is
never a reason to draw again ([docs/state.md](state.md#the-alias-file)).

**`ssh.user` is the user the lease logs in as.** A lease on `linux/arm64` or `linux/amd64` logs in
as `ubuntu` (D3), as every lease did in v0 and v1, and from agentspace's v0.12 release (#0051) a
lease on `windows/amd64` logs in as `agent`, the Windows host's one local user (D95; architect,
2026-11-26, for v0.12-T01, pins P18 and P19). The table's rule for `ssh.user` has allowed `agent`
since v0, so this changes no schema (D93), and neither this page's schema nor the lease state
file's pattern changes for it. A caller MUST read it from the lease and MUST NOT assume it,
because the platform decides it and later hosts MAY change it. A caller MUST accept any user that
the table's rule for `ssh.user` allows. In v3 a lease's user also matches the narrower pattern of
the lease state file, which is what binds a driver
([docs/state.md](state.md#the-lease-state-file)).

**`sized_for` says what a lease created with a plan was sized for (D75).** `create` sets it, and
nothing changes it afterwards: `get`, `renew`, `release` and `list` print it as `create` did, in
every state (architect, 2026-11-24, for v0.10-T01, pin P10).
- **`plan` is the plan's `name`, and is left out when the plan's `name` is absent or `null`**,
  never written as `null`. **`turn` is the turn the lease is for** (D84): the one `--turn` names,
  or, without `--turn`, the plan's busiest turn, the first such turn in the plan's order on a tie.
  **`agents` is that turn's agents at once**, the sum of its stories' peaks plus 1 for its dev
  lead ([Plan](#plan); D74). Both names are printed exactly as the plan writes them, and each
  matches the pattern of a [name](#plan). `sized_for` has no other member.
- **The lease's `size` is the size picked for those agents**, the smallest that holds them at
  agentspace's footprint, never below `m` for 3 or more ([Plan](#plan); D131). **When no size
  holds them, the lease is
  `unsatisfiable` with the one reason `plan_too_large`, and its `size` is `xl`**, the largest size a
  plan takes (D81, D193): `sized_for` says which turn needed more, and nothing is issued at any size (D5).
- **A lease created without a plan has no `sized_for`**, since a field that does not apply is
  left out ([Output](#output)), and prints as it did in contract v0 (D76).
- **`sized_for.plan` is there so that a plan read from elsewhere changes no output** (D75), and
  from agentspace's v0.11 release (#0052) a plan read from an epic changes none: **a board lease
  prints the plan's own `name`, never the board's ID or the epic's ticket** (D87;
  [What is recorded](#what-is-recorded)).
- **The plan itself, each subagent's model and effort, each turn's `budget_minutes`, and the
  board, ticket and revision a plan was read from are in no output** (D74, D86, D87).

**`resident` says a lease was created with `create --resident`** (D138 R2 and R3; architect, 2026-12-05, for v1.2-T04,
pins P6 and P7).
- **`create` sets it, and nothing changes it afterwards:** `get`, `renew`, `release` and `list`
  print it as `create` did, in every state, `expired` and `released` included. `renew` and
  `release` keep it, and nothing adds it to a lease or removes it from one.
- **It is always `true`, and a lease that is not resident has no `resident` member**, never one
  that is `false`, so a lease made before v1.2, or without `--resident`, prints as it did in v1.0.
  **A reader MUST read a missing member as not resident.**
- **A resident lease has no `sized_for`**, since it has no plan, and its `size` is `xs` or `m`, or from
  v1.15 `xl` on `windows/amd64` ([Size](#size); D139 E2, D206 G4b). The lease and list schemas refuse a `resident` that is not `true`, and
  a resident lease with `sized_for` or another size.
- **It changes nothing about the lease itself:** its states, credential, host and reasons are a
  lease's like any other, and its driver is asked to place it as for a `--size` lease of its size.
  Until agentspace's v1.05 release (#0434), agentspace's idle backstop read it from `list`'s
  document and kept a resident lease longer (D138 R4 to R8). **From v1.05 nothing decides by it**:
  that backstop is the proof-of-life check, which releases a resident lease like any other once its
  host has had no proof of life for an hour (D153 F10, F13;
  [docs/keeper.md, The idle backstop](keeper.md#the-idle-backstop)).

**`gpu` says a lease was created with `create --gpu`, and which model it asked for** (D206 G1 to G3).
- **`create` sets it, and nothing changes it afterwards:** `get`, `renew`, `touch`, `release` and `list`
  print it as `create` did, in every state, `expired` and `released` included.
- **It says what was asked, as `size` does, not that the request could be met**, so an `unsatisfiable`
  lease carries it too, whatever its platform and size.
- **A lease that asked for no GPU has no `gpu` member**, never one that is `null`, so it prints as it did
  in v1.14. **A reader MUST read a missing member as no GPU asked.** Such a lease MAY still be served by
  compute that has a GPU, as any lease MAY be served by larger compute, and nothing in it says so
  (D206 G5).
- **A GPU lease has no `sized_for` and no `resident`**, since `--gpu` goes with neither a plan nor
  `--resident`. The lease and list schemas refuse either beside it.

**`class` says a lease was created with `create --class`, and which class it asked for** (D206 G4c). Every rule
of `gpu` above is a rule of `class` too, with these of its own:
- **`m` is printed when it was asked**, and never for a lease that asked for no class, though at `xl` both
  ask for the same memory. **A reader MUST read a missing member as no class asked**, which is met by the
  size's own minimum (D206 G4f).
- **A class lease has no `gpu`**, as it has no `sized_for` and no `resident`, and the lease and list schemas
  refuse any of the three beside it.

**`label` says what the lease's host is for, as `create --label` gave it** (D210 Y9), on a lease of any kind: with a
plan, resident, with a GPU, with a class or with none of them.
- **It is what was asked, normalized**, and says nothing of what serves the lease. It changes nothing of how the lease is
  sized, placed or ended.
- **No command changes it, adds it or removes it**: `renew`, `touch` and `release` keep it. **A reader MUST read a
  missing member as no label given.** It is never `null`.
- **Two leases MAY have the same label**, so it MUST NOT be used to find a lease; its `id` is what names one.

**`for` says which project the lease's host is for, as `create --for` gave it** (from v1.20, #0664; D248), on a lease of any
kind. **Each rule of `label` above holds for it.** The lease's own project stays `project`: `for` gives that other project
nothing, and `list --project` does not read it.

**`memory_gib` says a lease was created with `create --memory` or with a plan, and `disks` that it was created with `create
--disk`** (from v1.16, #0606, #0608; D217, D219), each on a lease of any kind: with a plan, resident, with a GPU or with none of
them. **A plan's lease has the memory its plan asks for, `sized_for` beside it saying so**, or `--memory`'s when that is
larger. One that is `plan_too_large` has `--memory`'s alone, or none.
- **`create` sets each, and nothing changes it afterwards:** `get`, `renew`, `touch`, `release` and `list` print it as
  `create` did, in every state, `expired` and `released` included.
- **Each says what was asked, normalized, not that the request could be met**, so an `unsatisfiable` lease carries it
  too, one that is `plan_too_large` included.
- **A lease that asked for none has no such member**, never one that is `null` or an empty list, so it prints as it did
  in v1.15. **A reader MUST read a missing `memory_gib` as no memory asked, and a missing `disks` as no disk asked.**
- **`iops` and `mbps` are in a disk only of a lease made before v1.17 that was given them**, and never `null`. Such a
  lease keeps them in every state, as `create` printed them, and no program acts on them (D230 X3, X4). A disk's members
  stand in the order `name`, `gib`, `iops` and `mbps`.
- **They stand right after `size` and whichever of `sized_for`, `resident`, `gpu` and `class` the lease has, `memory_gib`
  first, and before `for` and `label`.** A reader MUST NOT depend on it.
- **A lease with `memory_gib` has no `class`**, since the two are never given together (D217 M5), and the lease and list
  schemas refuse one beside the other. `disks` MAY stand beside `class`.
- **Two leases MAY have a disk of the same name**, and one lease never does.

**Reason codes:**

| Code | Means |
|---|---|
| `unsupported_platform` | No backend can provide the platform asked for: from v1.15, for a lease that asks for a GPU, every platform but `windows/amd64` is this reason (D206 G3; [GPU](#gpu)), and so it is for one that asks for a class (D206 G4c; [Class](#class)). |
| `unsupported_profile` | No backend can provide the profile asked for, on the platform asked for: from agentspace's v0.12 release, a profile that does not go with the platform is this reason (D93; [Profile](#profile)). |
| `unsupported_size` | No backend can provide the size asked for, on the platform asked for: from agentspace's v1.0 release, `xs` on `windows/amd64` is this reason (D131; [Size](#size)), and from v1.15, `s` and `m` there too (from v1.15 until v1.20, `l` as well; D206 G4b, D249 W1), and for a lease that asks for a GPU every size but `xl`, `2xl` and `4xl` on any platform (D206 G3, G4b; [GPU](#gpu)), and for a lease that asks for class `c` every size but `2xl` and `4xl` on any platform (D206 G4c; [Class](#class)), and for class `r` every size but `l`, `xl`, `2xl` and `4xl` (D206 G4f). |
| `unsupported_memory` | From v1.16: no backend can provide the [memory](#memory) asked for with the vCPUs of the size asked for, or with the GPU (D217 M3). Beside `unsupported_size` it is listed only when no size has the memory. |
| `unsupported_disk` | From v1.16: no backend can provide a [disk](#disk) asked for: the project's host would have more than the four disks it can have (#0609; D219 N3). **The lease is `pending` first**, since only the setup of its host finds how many the host has, so a caller MUST read the lease again to see it. One reason names every disk that is not there yet. |
| `unsupported_fast_scratch` | From v1.22 the platform is supported but has no type that offers [fast scratch](#fast-scratch) (D258 P6). An unsupported platform receives `unsupported_platform` instead. |
| `plan_too_large` | The lease's turn of its plan, from `--plan` or `--epic`, has more agents at once than agentspace sizes: more than 32 agents, agentspace's limit for one turn, or more than `xl`, the largest size a plan takes, holds at agentspace's footprint ([Plan](#plan); D131, D193). It is always the lease's only reason, and the lease's `size` is `xl` (D75, D81, D84). |
| `over_limit` | The request exceeds one of the [project limits](#agentspace-project-limits). This reason stands alone. It names the limit, what was asked and what fits, and says the keeper will ask Terry. The host, lease credentials and disks are unchanged. |
| `no_capacity` | The request is supported, but no capacity can be found for it: in v3, its project is on the project list but has no host on the lease's platform and is not approved for one there (D91; from v1.13 a project that is not on the list is the error `unknown_project` instead, D191 U1), or its project's host on that platform is serving other leases at a smaller size (D66, D68), or, from v1.15, with less memory than the class asked for (D206 G4c, G4f), or, from v1.16, than the memory asked for (D217 M2), or, from v1.11, its project had no host there and no zone of the region a new one can go in offers the size (D183 Z2), or, from v1.15, the GPU asked for cannot be had: that host is in use and lacks the GPU or cannot set it up, no zone of the region offers it, or the host's own zone does not (D206 G5, G6, N3). From v1.22 the host in use can lack fast scratch, or the zone or region can lack a type that offers it. |

**Every reason that applies MUST be listed, each code once,** in the order of the table, so a
request with an unsupported platform and an unsupported size gets two reasons, **with one
exception: `plan_too_large` MUST be the lease's only reason** (D81; architect, 2026-11-24, for
v0.10-T01, pins P15 and P16).
- **It is decided by agentspace's lease CLI from the plan, before any driver is asked to place the
  lease (D75, D81).** Platform and profile are judged by a driver, as it places a lease, and asking
  one with a size the plan does not fit would place the lease. So a lease answered
  `plan_too_large` lists it alone, whatever its platform and profile: a too-large plan with
  `--platform windows/arm64` gives the one reason `plan_too_large`. It is never beside
  `unsupported_size`, which needs a size asked for, nor beside `no_capacity`, which is for a
  supported request.
- **Like every `unsatisfiable` answer, it needs no CA, and nothing is issued:** no compute is made,
  changed or started, and the lease needs no `release` (architect, 2026-11-24, for v0.10-T01,
  pin P26). [`create`](#agentspace-lease-create) says what `create` still checks for it.
- **A plan that a size holds is judged by the driver as a `--size` lease is**, and gets the
  reasons a `--size` lease of the size picked would get when its platform or profile cannot be met
  (architect, 2026-11-24, for v0.10-T01, pin P16). Its size is always one of `s`, `m`, `l` and
  `xl`, never `xs`, `2xl` or `4xl`, and `l` or `xl` on `windows/amd64` ([Plan](#plan); D131, D193, D206 G4d, D249 W3), so `unsupported_size` comes only from a driver that lacks
  that size.

From agentspace's v0.12 release (#0051), what is supported is `linux/arm64` and `linux/amd64`
with `agent-linux`, and `windows/amd64` with `agent-windows`, each profile with no version, and
the sizes `s`, `m`, `l` and `xl` on each of the three platforms ([Platform](#platform),
[Profile](#profile), [Size](#size); D5, D65, D93), and from its v1.0 release (#0053) the size `xs`
on `linux/arm64` and `linux/amd64` alone (D131), and from its v1.13 release the size `2xl` on all
three (D193), and from its v1.15 release the size `4xl` on all three (D206 G4d). **From its v1.15 release
`windows/amd64` took `xl`, `2xl` and `4xl` alone** (D206 G4b), classes `m` and `r` at each of them (D206
G4f), and class `c` at `2xl` and `4xl` alone (D206 G4c). **From its v1.20 release it takes `l` too, with class `m` or `r` or
with none, and never with a GPU** (D249 W1, W2). Until
v0.12, `linux/arm64` and `agent-linux`
alone were, and until agentspace's v0.09 release (#0049), size `m` alone was.
`no_capacity` is in the contract for backends that can run out. Until agentspace's v0.07 release
(#0047) it was never reported. agentspace's driver reports it for a supported request only, in
these cases:
- **From v0.07 until v1.13, for a project that has no host and is not on the list of projects that may
  have one made** (D54). **From v1.13 (#0515) that is no lease at all: `create` fails with
  `unknown_project`** ([The project check](#the-project-check); D191 U1).
- **From v0.12 (#0051), for a lease whose project has an entry on the project list that does not
  approve the lease's platform, and no host on that platform** (D91; architect, 2026-11-26, for
  v0.12-T01, pin P3). **A project with no entry is always the case above, on every platform**, and so,
  from v1.13, always `unknown_project` when it has no host on the lease's platform. A host that already exists
  on the lease's platform needs no new platform approval. The limits still apply (D261 G7). Which platforms an entry approves is
  [docs/driver.md](driver.md#where-it-places-a-lease)'s and [docs/state.md](state.md)'s.
- **From v0.09 (#0049), for a project whose host is serving another of the project's `ready`
  leases, and is smaller than the size asked for** (D66), or, from v1.15, has less memory than the
  [class](#class) asked for (D206 G4c, G4f), or, from v1.16, than the [memory](#memory) asked for (D217 M2). Changing the host's size would stop it
  under those leases, so the request is refused at once, rather than left to wait for them to end.
  The answer changes nothing: no lease of the project, and not the host's size or state. A host
  whose size agentspace has not yet recorded is never refused so: the request is `pending`
  instead, while its size is recorded (architect, 2026-11-23, for v0.09-T01, pin P2).
- **From v0.09, for a `pending` lease that its host, once its size is changed or recorded, does
  not meet**, because a larger lease arrived after the change was chosen, or because another of
  the project's leases held the host at its size, **while another of the project's leases is
  `ready` on that host** (D68; architect, 2026-11-23, for v0.09-T01, pin P1). The lease goes from
  `pending` to `unsatisfiable`, with `no_capacity` as its one reason, by the transition that
  [States](#states) already has.
- **From v1.15 (#0545), for a lease that asks for a GPU, in three cases more** (D206 G5, G6, N3):
  - **The host is serving another of the project's `ready` leases, and has no GPU of the model asked
    for, or has one that agentspace cannot set up while that lease is there**, since the setup can restart
    the host. The first is answered when a smaller host's is, in the two cases above, and the second to a
    `pending` lease.
  - **The project has no host yet, and no zone of agentspace's current region offers the GPU** at the
    size asked of the host, the largest that the waiting leases it is to serve ask for.
  - **The host is in a zone that does not offer the GPU at that size.** A host never changes its zone.

  The last two are answered to `pending` leases, to every one that asks for that model, whatever its own
  size. **A lease that asks for no GPU is never `no_capacity` for want of one**: one that waits beside them
  stays `pending`.
- **From v1.22, for a lease that asks for fast scratch** when another ready lease holds the host on a machine without
  the disk, or the host's zone lacks the machine requested, or no zone in the current region offers it for a new host
  (D257 F4, #0710).
- **From v1.23, only leases of the requested host count in these cases** (D259 H10).
  A `ready` lease on a sibling never makes this lease `no_capacity` for size or memory.

How the driver decides each case is docs/driver.md's: place's in
[Where it places a lease](driver.md#where-it-places-a-lease) and
[On a `ready` host](driver.md#on-a-ready-host), and a run's in
[`place_pending`](driver.md#place_pending).
`no_capacity` is never listed beside an `unsupported_*` reason, since it applies only to a
supported request. No schema, code or field changes for it, so the contract does not.
- **An `unsatisfiable` lease with `no_capacity` stays `unsatisfiable`**, as every `unsatisfiable`
  lease does ([States](#states)): nothing makes it `ready` later. **A later `create` is judged
  afresh**, and MAY be answered `pending` or `ready`, for example once agentspace's operator has
  approved the project for the platform, or once the project's other leases are released, or when the size asked
  for is one the host already meets.

**Each reason's message quotes the normalized value**, and SHOULD read as below. **A client MUST
NOT parse a message: it reads the reason codes** ([Messages](#messages)). The messages of the
reasons v0 had kept v0's wording, `v0 supports` included, until agentspace's v0.12 release, so
that a command line with no `--plan` printed what it printed under v0 (D76). **v0.12 rewords two of
them, `unsupported_platform`'s and `unsupported_profile`'s**, which list what is supported and say
`agentspace supports` where they said `v0 supports` (D93); **every other message below is
unchanged**, `unsupported_size`'s `v0 supports` included (architect, 2026-11-26, for v0.12-T01,
pin P2). agentspace's driver emits the `unsupported_size` message and the `no_capacity` message
for a host serving smaller leases byte for byte as below, which is its own rule, not the
contract's (D71; [docs/driver.md, What it supports](driver.md#what-it-supports); architect,
2026-11-23, for v0.09-T01, pin P8), and **from v0.12 it MUST emit the two reworded messages and the new
`no_capacity` message byte for byte too** (D93; architect, 2026-11-26, for v0.12-T01, pins P2 and
P3). **The order of the reasons is unchanged in v0.12** (architect, 2026-11-26, for v0.12-T01, pin
P26): a lease whose platform, profile and size are all unsupported lists `unsupported_platform`,
`unsupported_profile` and `unsupported_size`, in that order, and its platform and profile messages
quote the same normalized platform.
- `Platform '<platform>' is not supported; agentspace supports linux/arm64, linux/amd64 and windows/amd64.`
  (D93, D98; from v0.12, #0051, in place of v0's `Platform '<platform>' is not supported; v0 supports linux/arm64 only.`),
  where `<platform>` is the normalized platform (architect, 2026-11-26, for v0.12-T01, pin P2).
- `Profile '<profile>' is not supported on platform '<platform>'; agentspace supports agent-linux on linux/arm64 and linux/amd64, and agent-windows on windows/amd64, each with no version only.`
  (D93, D97; from v0.12, #0051, in place of v0's `Profile '<profile>' is not supported; v0 supports agent-linux with no version only.`),
  where `<profile>` is the normalized profile and `<platform>` the normalized platform, whether or
  not that platform is supported (architect, 2026-11-26, for v0.12-T01, pin P2).
- `Size '<size>' is not supported; v0 supports sizes s, m, l, xl, 2xl and 4xl, and xs on linux/arm64 and linux/amd64.`
  (D206 G4d; from v1.15, #0575, in place of v1.13's `Size '<size>' is not supported; v0 supports sizes s, m, l, xl and 2xl, and xs on linux/arm64 and linux/amd64.`
  (D193), which was from v1.13, #0518, in place of v1.0's `Size '<size>' is not supported; v0 supports sizes s, m, l and xl, and xs on linux/arm64 and linux/amd64.`
  (D131), which was from v1.0, #0053, in place of v0.09's `Size '<size>' is not supported; v0 supports sizes s, m, l and xl.`;
  architect, 2026-12-01, for v1.0-T03, ruling R3), the one form of every `unsupported_size`
  reason until v1.15, and from v1.15 that of every platform but `windows/amd64`. `<size>` is the
  normalized size. v0.09's form replaced v0.08's
  `Size '<size>' is not supported; v0 supports size m only.` (D65, D71), and was unchanged in
  v0.12, since D93 rewords only the two above (architect, 2026-11-26, for v0.12-T01, pin P2).
- `Size '<size>' is not supported on windows/amd64, where every host has at least 32 GiB of memory; it takes sizes l, xl, 2xl and 4xl. Ask for one with --size l, or a larger size.`
  (D206 G4b, D249 W1; from v1.20, #0685, in place of v1.15's, which said 64 GiB, `sizes xl, 2xl and 4xl` and `--size xl`),
  the form of every `unsupported_size` reason on `windows/amd64` of a
  lease that asks for no GPU and for neither class `c` nor class `r`, of a size under `l` and of one no
  platform supports alike. agentspace's driver MUST emit it byte for byte.
- **From v1.15, for a lease that asks for a GPU, two messages take the places of the platform's and the
  size's above** (D206 G3). agentspace's driver MUST emit each byte for byte. In both, `<gpu>` is the
  normalized model:
  - `Platform '<platform>' has no GPU '<gpu>'; a GPU lease is for windows/amd64 alone. Ask for one with --platform windows/amd64.`,
    on every platform but `windows/amd64`, one that agentspace does not support at all included.
  - `Size '<size>' has no GPU '<gpu>'; a GPU lease takes sizes xl, 2xl and 4xl. Ask for one with --size xl, or a larger size.`,
    at every size but those three (D206 G4b, G4d).
- **From v1.15, for a lease that asks for a class, three more take those places** (D206 G4c, G4f). agentspace's
  driver MUST emit each byte for byte. In each, `<class>` is the normalized class:
  - `Platform '<platform>' has no class '<class>'; a class is for windows/amd64 alone. Ask for one with --platform windows/amd64, or leave --class out.`,
    for every class, on every platform but `windows/amd64`, one that agentspace does not support at all
    included.
  - `Size '<size>' has no class '<class>' on windows/amd64, where every host has at least 32 GiB of memory; class c takes sizes 2xl and 4xl. Ask for one with --size 2xl, or for --class m.`,
    for class `c` at every size but `2xl` and `4xl`, on any platform.
  - `Size '<size>' has no class '<class>' on windows/amd64, where every host has at least 32 GiB of memory; class r takes sizes l, xl, 2xl and 4xl. Ask for one with --size l, or a larger size.`,
    for class `r` at every size but `l`, `xl`, `2xl` and `4xl`, on any platform (D206 G4f; D249 W1). Class `m`'s size is judged,
    and its message given, as for a lease that asks for no class.
- **From v1.16, for a lease that asks for more memory than its size can have** (D217 M3; #0608), `unsupported_memory` has one of
  these, which agentspace's driver MUST emit byte for byte. `<n>` is the lease's `memory_gib`, `<most>` the most GiB the size
  can have, `<enough>` the smallest size that can have `<n>`, and `<max>` and `<largest>` the most any size can have and that
  size:
  - `Memory of <n> GiB is more than size '<size>' has, which is <most> GiB at most. The smallest size that has it is <enough>: ask for that size, or for less memory.`
  - `Memory of <n> GiB is more than size '<size>' has, which is <most> GiB at most. No size has it: the most is <max> GiB, at size <largest>.`
  - `Memory of <n> GiB is more than any size has: the most is <max> GiB, at size <largest>.`, beside `unsupported_size`.
  - For a lease that asks for a GPU they read `size '<size>' has with GPU '<gpu>'`, `The smallest size with that GPU that has
    it`, `No size with that GPU has it` and `any size has with GPU '<gpu>'` in those places.
- **From v1.16, for a lease that asks for a disk, one more** (D219 N3; #0609). agentspace's driver MUST emit it byte for
  byte, and it is then the lease's one reason:
  - `Disk '<name>' cannot be added: a host can have four disks, and the project's host already has <a>, <b>, <c> and <d>. Ask for one of those by its name.`,
    where `<name>` is the disk that the host does not have yet, and `<a>` to `<d>` are those it has. For several it
    begins `Disks '<name>' and '<name>' cannot be added:`, each name in the order of `disks`, and goes on the same.
- **From v1.22, for a supported platform without fast scratch**, the message for `unsupported_fast_scratch` is
  `Platform '<platform>' has no fast scratch disk. Ask for --ephemeral-local-nvme on <platforms>.`
  Here `<platforms>` lists the platforms that offer it, separated by a comma and a space (D258 P6).
- `Plan's busiest turn '<turn>' has <n> agents at once; the largest size a plan takes, xl, holds <m>.`
  (D75; from v0.10, #0050; from v1.13, #0518, in place of `...; the largest size, xl, holds <m>.`,
  since `2xl` is larger and no plan takes it, D193), where `<turn>` is `sized_for.turn`, written as the plan writes it,
  `<n>` is `sized_for.agents`, and `<m>` is the most agents at once a turn can be sized for: the
  lesser of 32, agentspace's limit for one turn, and what `xl` holds at agentspace's footprint,
  so 32 today ([Plan](#plan); D131). It quotes a name from the plan, not
  a normalized value, since the plan is the value that cannot be met. **agentspace's lease CLI
  MUST emit it byte for byte** (architect, 2026-11-24, for v0.10-T01, pin P5). It is the message
  of every `plan_too_large` lease created without `--turn`, unchanged in v2.
- `Plan's turn '<turn>' has <n> agents at once; the largest size a plan takes, xl, holds <m>.`
  (D84; from v0.11, #0052, reworded from v1.13 as the message above was, D193), the message of every `plan_too_large` lease created with `--turn`,
  even one that names the busiest turn, where `<turn>` is the turn `--turn` named, as the plan
  writes it, and `<n>` and `<m>` are as above. **agentspace's lease CLI MUST emit it byte for
  byte**, as it does the first (architect, 2026-11-25, for v0.11-T01, pin P20).
- **From v0.07 until v1.13, a project with no entry on the list and no host on the lease's platform had a
  message of its own here**, which said that it is not on the project list. From v1.13 no lease has it:
  the error `unknown_project` and [its message](#messages) replace it (D191 U1). A lease recorded before
  v1.13 keeps the message it was recorded with.
- `No capacity can be found for project '<project>' on platform '<platform>': it has no host there and is not approved for that platform on agentspace's project list.`
  (D91; from v0.12, #0051), where `<project>` is the normalized project and `<platform>` the
  normalized platform. It is the message of a lease whose project has an entry on the list that
  does not approve the lease's platform, and no host on that platform, as the v0.12 case above
  says, and of no other lease (architect, 2026-11-26, for v0.12-T01, pin P3).
- `No capacity can be found for project '<project>' at size '<size>': its host is serving other leases at a smaller size. Release them, or ask for a size they fit.`
  (D66, D71; from v0.09, #0049), where `<project>` is the normalized project and `<size>` the
  normalized size asked for. It is the message of both v0.09 cases above, unchanged in v0.12,
  where "its host" is the project's host on the lease's platform (architect, 2026-11-26, for
  v0.12-T01, pin P23). A lease that asks for a GPU gets it too, when the host has that GPU and is only
  too small, unless a full setup has found that the GPU does not work: every lease that waits for a GPU
  there then gets the message for a host without that GPU, whatever its size.
- `No capacity can be found for project '<project>' at size '<size>' with class '<class>': its host is serving other leases with less memory. Release them, or ask for less memory: a smaller size, another class, or no class.`
  (D206 G4c, G4f; from v1.15, #0574, with these words from #0594), in place of the one above for a lease that asks
  for a [class](#class), when the host has at least the vCPUs of the size asked for and less memory than the class
  asks, as one with 32 vCPUs and 64 GiB has for a lease of class `m` at `2xl`. `<class>` is the normalized class. A host
  with fewer vCPUs than the size gives the message above instead, and so does every refusal of a lease that asks
  for no class, no GPU, no memory and no fast scratch. agentspace's driver MUST emit it byte for byte.
- `No capacity can be found for project '<project>' at size '<size>' with <n> GiB of memory: its host is serving other leases with less memory. Release them, or ask for less memory.`
  (D217 M2; from v1.16, #0608), by the same rule, for a lease that asks for [memory](#memory), `<n>` being its `memory_gib`.
- `No capacity for project '<project>' at size '<size>': no zone of agentspace's current region offers it.`
  (D183 Z2; from v1.11), where `<project>` is the normalized project and `<size>` the normalized size. It is
  the message of a `pending` lease that asks for no GPU, whose project had no host on its platform, when no
  zone a new host can go in offers the size. agentspace's driver MUST emit it byte for byte
  ([driver.md](driver.md#unsatisfiable-requests)). **From v1.16, for a lease that asks for more memory than its size's own, it is**
  `No capacity for project '<project>' at size '<size>' with <n> GiB of memory: no zone of agentspace's current region offers it.`
  (D217 M2; #0608).
- **From v1.15, for a lease that asks for a GPU, `no_capacity` has three messages more** (D206 G5, G6, N3),
  one for each of the three cases above, in their order. agentspace's driver MUST emit each byte for byte.
  `<project>`, `<size>` and `<gpu>` are the lease's own normalized values, `<asked>` is the size asked of
  the host, which can be larger than the lease's, and `<zone>` is the host's zone. "The largest" is the
  largest among the waiting leases that ask for no GPU and those of the same GPU model; a waiting lease of the
  other model is not counted:
  - `No capacity can be found for project '<project>' at size '<size>' with GPU '<gpu>': its host is serving other leases without that GPU. Release them first.`
  - `No capacity for project '<project>' at size '<size>' with GPU '<gpu>': no zone of agentspace's current region offers that GPU at size '<asked>', the largest the waiting leases ask.`
  - `No capacity for project '<project>' at size '<size>' with GPU '<gpu>': its host is in zone '<zone>', which does not offer that GPU at size '<asked>', the largest the waiting leases ask.`
- **From v1.22, the three `no_capacity` messages for fast scratch** (#0710) use the lease's project and size and,
  for a host that already exists, its zone.
  - `No capacity for project '<project>' at size '<size>' with fast scratch. Its host is serving other leases without a fast scratch disk. Release them first.`
  - `No capacity for project '<project>' at size '<size>' with fast scratch. Its host is in zone '<zone>', which does not offer the requested machine with fast scratch.`
  - `No capacity for project '<project>' at size '<size>' with fast scratch. No zone of agentspace's current region offers the requested machine with fast scratch.`

**Which backend placed a lease MUST NOT appear in any output** (D1), although agentspace keeps it
to renew and release the lease.

### States

| State | Means | Terminal |
|---|---|---|
| `pending` | Accepted, and not yet ready to connect to. No credential has been issued. | No |
| `ready` | The lease's host takes SSH now, and a connection through `ssh.host_alias` is expected to succeed until `expires_at`. | No |
| `expired` | Was ready, and `expires_at` has passed. New connections are refused. | No; it can still be released |
| `released` | Given back by `release`. Its local credential and alias are gone. | Yes |
| `unsatisfiable` | Can never be met as asked; `reasons` says why. Nothing was issued. | Yes |

**Transitions:**

| From | To | By |
|---|---|---|
| None | `ready`, `pending` or `unsatisfiable` | `create` |
| `pending` | `ready` or `unsatisfiable` | agentspace, when placement finishes |
| `pending` | `released` | `release` |
| `ready` | `ready`, with a new `expires_at` | `renew` |
| `ready` | `expired` | Time: `expires_at` passes |
| `ready` | `released` | `release` |
| `expired` | `released` | `release` |

No other transition exists. In particular, nothing leaves `released` or `unsatisfiable`, and an
expired lease cannot be renewed.

**From agentspace's v1.05 release (#0434), `ready` means the lease's compute takes SSH now**
(D153 F1): it is running, and its boot-time patch run has finished. A lease is placed `ready` only
on compute that another live `ready` lease of the project on its platform holds, or once agentspace
has started the compute and it takes SSH. Before v1.05, `ready` meant only that a connection was
expected to succeed: a project's first lease was answered `ready` at once on stopped compute, and
the first connection waited a few minutes while agentspace started it. **Compute that stops while
a lease is `ready`**, such as after its proof stop, is started again by the next connection, as
before, and that connection MAY take a few minutes; a caller SHOULD allow for that in its SSH
timeouts ([A host's life follows its leases](#a-hosts-life-follows-its-leases)).

**A caller MUST handle `pending`**, by calling `get` until the state changes, or from agentspace's
v1.05 release (#0434) by giving `create` or `get` the switch `--wait`, which does that polling for
it, for 30 minutes and never less, ending at its first poll past them
([`create`](#agentspace-lease-create), [`get`](#agentspace-lease-get); D153 F2, D156 T12). Until
agentspace's
v0.07 release (#0047), `create` answered `ready` or `unsatisfiable` straight away. **From v0.07,
`create` MAY answer `pending`**: a lease for a project whose compute is still being made stays
`pending` until it is, which can take minutes, and is then made `ready` by agentspace, never by a
command of the caller's. **From agentspace's v0.09 release (#0049), so does a lease whose
project's compute is being changed to meet its [size](#size), or is having its size recorded, and
a lease of a project that already has a `pending` lease** (D66, D67, D68;
[A host's life follows its leases](#a-hosts-life-follows-its-leases)). **From v1.05 (#0434), so
does a project's first live lease on compute that exists**, while no other live `ready` lease of
the project on its platform holds that compute: it stays `pending` while agentspace starts the
compute, and becomes `ready` when the compute takes SSH (D153 F1, D156 T4). **From v1.15 (#0545), so
MAY a lease that asks for a GPU on compute that is in use**
([A host's life follows its leases](#a-hosts-life-follows-its-leases); D206 N3). Such a lease MAY instead
become `unsatisfiable`, with `no_capacity`, when the compute, once changed or recorded, does not
meet it and another of the project's leases is `ready` on it, or, from v1.15, when the GPU it asks for
cannot be had ([Fields](#fields)). The caller's
`get`s let that work carry on, among them after a failed attempt (D48;
[docs/driver.md](driver.md#check_pending)).
A lease's TTL starts when it becomes `ready`, so time spent `pending` costs none of it. A caller
that stops waiting SHOULD `release` the lease.

**How `expired` is decided:** a lease that was `ready` is `expired` when the command reading it
runs at or after its `expires_at`, to the second. Nothing has to run at that moment: `get`, `list`,
`renew` and `release` each decide it when they read the lease, so the same lease can be `ready` in
one call and `expired` in the next with nothing in between. An `expired` lease has no `ssh`.

**What expiry and release do, and do not do, to a connection:**
- **Expiry MUST NOT close a connection that is already open.** The expiry is checked only when a
  connection is made, so it stops new connections only. A connection open past `expires_at` stays
  open until it ends or its host's compute stops
  ([A host's life follows its leases](#a-hosts-life-follows-its-leases)).
- **`release` ends the lease's connections on the caller's machine, as
  [`release`](#agentspace-lease-release) says (D59; architect, 2026-11-21, for v0.08-T01).** A
  connection made from another machine is not ended by it.
- **Today every client of a lease is on the caller's machine** (D59), so every connection of a
  lease is one that `release` looks for.
- **Neither `release` nor `renew` revokes a certificate (D10).** `release` deletes the caller's
  copy, and `renew` replaces it. A copy of any certificate that leaked stays valid until its own
  expiry. That is `expires_at` for the current certificate, and for an older one it MAY be later
  than `expires_at`, when a `renew` shortened the lease. That is why the TTL has a maximum (D24).

**Expiry can also end [data disks](#when-data-disks-end).** An open connection or a readable
lease record gives no protection against that loss.

**How long a lease is kept:** a `released`, `expired` or `unsatisfiable` lease MUST stay readable
by `get` and `list --all` for at least 24 hours after it reached that state. After that it MAY be
forgotten, and `get` then answers `not_found`. In v3 no lease is forgotten.

**Where leases are kept:** in v3, on the caller's machine, so `get` and `list` see the leases
created there and no others. The files are [docs/state.md](state.md)'s, and
[`AGENTSPACE_STATE_DIR`](#environment) moves them.

### A host's life follows its leases

**A lease means a running host, and holding one costs it** (D153 F8; E1.05-T02-S02). **From
agentspace's v0.08 release (#0048), a project's compute is stopped a short grace after its last
live lease ends** (D56; architect, 2026-11-21, for v0.08-T01, S03 marks). **From v1.05 (#0434), a
lease is `ready` only when the host takes SSH, the last release stops the host at once, and a
lease with no proof of life for an hour is released**, as the bullets below say (D153 F1, F3, F10
to F15). What a caller sees of it follows, and [docs/using-agentspace.md](using-agentspace.md) is
the guide a project follows:
- **From v1.23 the unit is one named host** (D259 H10). Only leases of the same project,
  hostname and platform count for size, life and stop. No sibling holds the host at a size,
  keeps it running or waits on it.
- **A live lease is one that is `pending` or `ready`** when it is read, with expiry decided as
  [States](#states) says. A lease that is `expired`, `released` or `unsatisfiable` is not live.
  The three words this section uses, live lease, a lease's end and the lease horizon, are defined
  in [docs/state.md](state.md#live-leases-and-the-lease-horizon) (architect, 2026-11-21, for
  v0.08-T01, S03 marks).
- **A lease's end is its release or its expiry**, whichever comes first.
- **From agentspace's v1.05 release (#0434; D153 F1), a lease is placed `ready` only beside
  another live `ready` lease of the project on its platform, or once a run has started its
  compute.** A lease that would be `ready` is `pending` instead while no other live `ready` lease
  of the project on its platform holds the compute; agentspace starts the compute, and the lease
  becomes `ready` once it takes SSH ([States](#states)). A lease placed beside another is placed on
  compute that lease holds, which MAY have stopped meanwhile, as the bullets below say, and which
  the ProxyCommand's `up` starts again at the next connection (D153 F6).
- **The last release stops the host at once** (D153 F3; D158 U1 to U4, U6). A release that gives
  back a project's last live lease on a platform asks the host's stop, started in the background
  and never waited for, when the host's record is `ready`; [`release`](#agentspace-lease-release)
  says what a caller sees of it, which is nothing, and
  [driver.md, The last release's stop](driver.md#the-last-releases-stop) how it is asked. The stop stops the host only when no lease of
  the project on the platform is live and no provisioning run is making the host, so a lease made
  meanwhile wins. A project that never took a lease on a platform has no host to stop. **A lease
  that is no longer needed SHOULD be released at once** (D153 F8), since holding it costs a
  running host.
- **A live lease needs proof of life** (D153 F10, F11, F13). **A host whose newest proof of life is
  an hour old or more has every live lease on it released by agentspace's keeper**, a resident
  lease among them, with no warning, and the last of those releases stops the host as above. The
  proof is the newest of any session's work on the host, the host's proof file, which
  `agentspace-touch` stamps, and the proof recorded in its live leases, which
  [`touch`](#agentspace-lease-touch), `create` and `renew` write
  ([docs/keeper.md, A host's proof of life](keeper.md#a-hosts-proof-of-life)). A long
  command during which no session writes MUST run under `agentspace-touch --` on the host
  ([docs/using-agentspace.md, Proof of life](using-agentspace.md#proof-of-life)). **From v1.20 a `pending` lease is
  judged by its own proof alone** (D252 A2): it is released an hour after its `create` or its last `touch`, whatever its
  host or another lease of it does, so that agentspace never tries for a lease that nobody waits for.
- **The host stops itself 60 minutes after its newest proof of life** (D153 F14), with the laptop
  on or off, whatever its leases' `expires_at` is, when no patch run is under way. That proof is
  only what is on the host: its
  proof file, its transcripts and its boot ([docs/operator.md, The proof of
  life](operator.md#the-proof-of-life)). **`touch` records proof in the lease's record on the
  caller's machine, which the host never reads** (D158 U8). **A `touch` or a `renew` of a `ready`
  lease also makes one ssh connection to the host, which records proof there**: on a Linux host from
  v1.08 (D171 G4), and on a `windows/amd64` host from v1.15 (D206 W4a;
  [`touch`](#agentspace-lease-touch)). So a host whose only proof is a `touch` that reached no host
  (a `pending` lease's, or one whose ssh failed) stops itself while its lease stays live. **The next
  connection through the lease's alias starts it again**, since the ProxyCommand runs `up` before each connection (D153 F6, D156
  T9), and that connection MAY take a few minutes. A caller SHOULD allow for that in its SSH
  timeouts.
- **Two stops stay as backstops** (D153 F14, F15): **the horizon stop**, which powers a host off
  at the first check past its lease horizon and the grace with no session and no patch run, and
  **CloudWatch's alarm**, which stops a host after 24 hours averaging under 1% CPU, for a host
  whose own check has died ([docs/operator.md](operator.md)). Neither is a command of this CLI.
- **A quiet live lease MAY cost compute**, with no connection open, until it is released, ends,
  or runs out of proof of life. A lease that is no longer needed therefore SHOULD be released
  (architect, 2026-11-21, for v0.08-T01, pin P23; D153 F8).
- **The compute of a lease that ends by its expiry, not its release, is stopped by the guard**
  (D153 F5). The grace is 15 minutes, fixed. While agentspace's guard runs on the caller's machine, a
  project's compute is stopped within 25 minutes of the end of its last live lease: the grace, and
  up to 10 minutes for the stop to be noticed and done (D56). It is stopped whatever is running on
  it, and whether or not a connection is open. How compute is bounded when the guard does not run,
  how the stop is done, and what keeps it from stopping compute that is being made, are the
  operator's ([docs/operator.md](operator.md)), never a command of this CLI.
- **Nothing renews a lease on its own (D56).** A lease ends at its `expires_at` unless its holder
  renews it ([`renew`](#agentspace-lease-renew)), and its compute is stopped a grace later, by the guard. The
  holder of a lease it still uses SHOULD renew it before `expires_at`, and SHOULD choose a TTL
  that covers the work it expects (architect, 2026-11-21, for v0.08-T01, pin P23).
- **From agentspace's v0.09 release (#0049), the compute's size follows the leases too (D66).** A
  project's compute is changed to another [size](#size) only while no lease of the project is
  `ready`, so a change of size never stops compute under a `ready` lease. What a supported
  request finds, when the project's compute exists and is not being made, by the first of these
  that applies:
  - **While another lease of the project is `pending`, the request is `pending` too**, whatever
    the compute's size, and is placed when the work that lease waits on finishes (D66; architect,
    2026-11-23, for v0.09-T01, pin P2). So no lease is placed `ready` on compute whose size is
    about to be changed under it.
  - **Compute whose size agentspace has not yet recorded** answers `pending`, whatever other
    leases of the project are `ready` on it, and never `no_capacity` (D67; pin P2). Its size is
    recorded meanwhile, and changed to the size asked for only when no other lease of the project
    is `ready` on it. Each project's first lease after v0.09's install can find this.
  - **Compute at exactly the size asked for, while another live lease of the project is `ready`
    on it**, meets the lease at once, as before v0.09. **With none, from v1.05, the lease is
    `pending`** while agentspace starts the compute, and is placed `ready` once it takes SSH
    (D153 F1, D156 T4). Before v1.05 it was `ready` at once with or without one.
  - **Compute larger than the size asked for** meets the lease at once while another lease of the
    project is `ready` on it. With none, it is changed down to the size asked for, as below, so
    that compute left large by one lease does not cost its rate for every lease after it.
  - **Compute at any other size, with no other lease of the project `ready`**, is changed to the
    size asked for. The lease waits `pending` meanwhile, which can take minutes ([States](#states)).
  - **Compute smaller than the size asked for, while another lease of the project is `ready` on
    it**, answers `unsatisfiable` with `no_capacity` at once ([Fields](#fields)).

  **From v1.15 (#0545) the GPU a lease asks for counts in these with its size** (D206 G5, N3):
  - **For a lease that asks for a GPU, compute without a GPU of that model is smaller than the size
    asked for**, however large it is. With no other lease of the project `ready`, the change gives it
    the GPU, that of the oldest waiting lease that asks for one when they ask for both models.
  - **A lease that asks for a GPU is `pending`, where the rules above would meet it at once**, until a
    full setup of the compute as it now is has succeeded, which shows that its GPU works. agentspace
    starts one, which places the lease, or refuses it with `no_capacity` when the GPU does not work and
    cannot be set up under the other lease ([Fields](#fields)).
  - **For a lease that asks for none, compute with a GPU counts by its vCPUs and its memory alone**, and it is met at
    once as before. With no other lease of the project `ready`, and none waiting that asks for a GPU, the
    compute is changed to compute without one.

  **From v1.15 (#0574, #0594) the memory a lease asks for counts with its vCPUs, by its [class](#class)** (D206 G4c,
  G4f):
  - **Compute meets a lease when it has at least the vCPUs and the memory the lease asks**, a GPU's compute
    included, each with the memory it has. With no class that is the size's own minimum, so on `windows/amd64` compute
    with 32 vCPUs and 64 GiB meets a `2xl` lease with no class or of class `c`, and not one of class `m`, which is
    `no_capacity` while another lease of the project is `ready` on it. Compute with 32 vCPUs and 128 GiB meets all three,
    and class `r` at `xl`, never class `r` at `2xl`.
  - **Compute with more than the lease asks meets it at once while another lease holds it.** With none, it is
    changed to what the lease asked, as for a size.
  - **The change gives the smallest compute that meets every waiting lease**, which MAY be compute that no one of them
    asks for by itself: a `2xl` lease with no class beside an `xl` one of class `r` gives 32 vCPUs and 128 GiB. When a
    lease that asks for a GPU waits, it is the smallest compute of that GPU that meets every waiting lease with no GPU and
    every one with that GPU. Where none does, as for class `r` at `4xl` beside an `l4`, it is that GPU's compute at the
    largest size among them, and the class `r` lease is then refused while another lease holds that compute.

  **From v1.16 (#0608) the [memory](#memory) a lease asks for counts in the same way, on every platform** (D217 M2): an `m` lease
  that asks for 16 GiB is not met by compute with 4 vCPUs and 8 GiB, and is `no_capacity` while another lease of the
  project is `ready` on it. **Compute with too little memory MUST NOT be given to a lease as `ready`.**

  How the change is made is [docs/driver.md, On a `ready` host](driver.md#on-a-ready-host)'s and
  [A resizing run](driver.md#a-resizing-run)'s, and how the guard and the host's own stops meet it are
  those pages' and [docs/operator.md](operator.md)'s, never a command of this CLI.
- **No output, field, state or error changes for this.** It is a promise about when compute runs,
  never a field of a lease, and the lease's documents say nothing of it. The one answer the size
  rules add, `no_capacity` for compute serving smaller leases, is a reason v0 already had, and so is the
  one the GPU adds from v1.15.
- **No stand-in can show a host stop**, so this section has no conformance case. The live checks
  of D62 show it (E0.08-T06), and those of D70 show a change of size (E0.09-T05-S01).

### The credential

**A ready lease's credential is an SSH key pair on the caller's machine and a certificate for it,
signed by agentspace's CA (D7).** What the caller sees of it is below; the files that hold it, and
how they are made and removed, are [docs/state.md](state.md)'s.

**The key:**
- **A new key pair is made for each lease, by `create`, or by agentspace when it places a lease
  that `create` answered `pending`.** The private key MUST NOT appear in any output,
  MUST NOT leave the caller's machine, and MUST NOT be readable by another ordinary user of that
  machine. The access rules that meet this are [docs/state.md](state.md#the-lease-folder)'s.
- **The private key MUST have no passphrase**, so that `ssh <host_alias>` never prompts (#0029).

**The certificate:**
- **Its principal is `ssh.user`, and its key ID is the lease's `id`**, so a host's SSH log names
  the lease behind every connection (D7).
- **Its valid-before time is `expires_at`:** the issue time plus the TTL, exactly ([Times](#times)).
- **Its valid-after time MUST NOT be later than the issue time, and SHOULD be 5 minutes before it
  (D24, #0029),** so that a host whose clock is a little behind the caller's still accepts a new
  certificate. The back-dating does not count toward the TTL, and never moves `expires_at`. The
  prototype does not back-date yet: its valid-after is the issue time, and #0029's point is met in
  v0.05 (#0054).
- **It permits a terminal (PTY) and port forwarding, and nothing else:** no agent forwarding, no
  X11 forwarding and no user rc file (D7). Port forwarding MUST stay permitted, because agentspace's
  board reaches a lease host through it (D12, D30).
- **Its serial is not part of this contract,** and a caller MUST NOT rely on it. v3 issues serial 0
  on every certificate, as v0, v1 and v2 did; whether serials are needed is decided with revocation, card
  #0010 (#0029).

**The certificate authority:**
- **`create` and `renew` MUST NOT create agentspace's CA (#0029).** A CA made by issuing would be
  trusted by no host until the operator installs it there, so the lease would be `ready` and
  refuse every connection.
- **If there is no CA, `create` and `renew` MUST fail with `internal`**, change nothing, and say
  that agentspace's CA has not been set up ([Messages](#messages)). Setting it up is the
  operator's ([docs/operator.md](operator.md)). This holds for a `create` that would answer
  `pending` too: the CA is checked before that answer, as before anything is issued (from
  agentspace's v0.07 release, #0047; architect, 2026-11-20, for v0.07-T01).
- **When agentspace places a lease that `create` answered `pending`, it checks the CA again, and
  MUST NOT create it.** With no CA the lease stays `pending`
  ([docs/driver.md](driver.md#place_pending); architect, 2026-11-20, for v0.07-T01).

**The alias:**
- **`create` makes `ssh.host_alias` usable from the calling user's OpenSSH client configuration**,
  so that `ssh <host_alias>` works with no other options. **For a lease that `create` answered
  `pending`, agentspace makes it usable when it places the lease**, in the OpenSSH client
  configuration that [Environment](#environment) names for a `pending` lease. What it adds to
  that configuration, and how, is [docs/state.md](state.md)'s, and nothing else in it is changed.
- **If the calling user's OpenSSH configuration cannot take the alias as it stands, `create` MUST
  fail with `internal`**, record no lease and leave no key, certificate or alias, and say what a
  person has to fix ([Messages](#messages)). What it MAY leave in that configuration, and when
  `agentspace.d` is made, are [Concurrency and atomicity](#concurrency-and-atomicity)'s and
  [docs/state.md, The `Include` line](state.md#the-include-line)'s (architect, 2026-11-19, gap
  FB-04).
  The prototype's message says only that the alias could not be set up; that is a defect, not
  behavior to copy.
- **A connection through the alias reaches the lease's host as `ssh.user`**, and how it gets there
  is the driver's ([docs/driver.md](driver.md), D9).
- **In v3 the alias also forwards the agentspace board's ports to the lease host** (D12, D30), so
  a second session through any alias on the same host warns that its remote port forwarding
  failed, and still logs in. A caller MUST NOT rely on these forwards.
- **From v1.23 the CLI keeps one stable alias per host** in the same OpenSSH client configuration
  (D259 H4 to H6). It points at one of that host's `ready` leases and goes when none is left.
  Its names, bytes and writers are
  [docs/state.md, A project's stable alias](state.md#a-projects-stable-alias)'s. **It changes no
  output, field, error or exit code**: no document names it, `ssh.host_alias` stays the lease's own
  alias, and a failure to keep it fails no command, which then MAY write one warning line to
  stderr ([Output](#output)). A caller MUST NOT rely on it, and connects through
  `ssh.host_alias`.

**What `renew` and `release` do to it:**
- **`renew` replaces only the certificate.** The key, the alias and the user stay the same, so a
  client that saved the alias keeps working.
- **`release` deletes the key, the certificate and the alias.** It leaves the rest of the OpenSSH
  client configuration alone.
- **From v1.0-T00, `create`, `renew` and `release` also update the stable alias** for
  the lease's host, which is not the lease's alias
  ([docs/state.md, A project's stable alias](state.md#a-projects-stable-alias)).

## Values

**Each value below is accepted in the forms listed and normalized to one form before use.** A
value outside its accepted forms is refused with `invalid_value` (exit 2), and a well-formed value
outside its allowed range with `out_of_range` (exit 2). Each error's message is in
[Messages](#messages).

### Lease ID

- **Accepted:** a UUIDv4 in any case, with surrounding whitespace:
  `xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx`, where each `x` is a hex digit and `y` is one of `8`, `9`,
  `a` or `b`.
- **Normalized to:** lowercase, whitespace trimmed.
- **Refused:** any other UUID version, braces, a `urn:uuid:` prefix, an empty value, and anything
  else. A well-formed ID that names no lease is `not_found` (exit 3), not `invalid_value`.
- **Everything agentspace derives from a lease ID MUST be derived from its normalized form**: the
  host alias, the certificate's key ID, and any file or folder name (#0029). A normalized ID never
  ends in a dot and never holds a path separator, so a name made from it is never changed by the
  file system.
- **IDs are chosen by `create`, at random**, and never reused.

### Project

- **Accepted:** 1 to 32 characters of letters, digits and `-`, starting and ending with a letter or
  digit, in any case, with surrounding whitespace.
- **Normalized to:** lowercase, whitespace trimmed, matching `^[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?$`.
- **No default; `create` requires it.**

- **From v1.23, `project create` MUST refuse two adjacent hyphens** (D259 H7). They separate
  project from hostname in a stack name. Old records remain readable.

### Host

A caller MUST name a host by what it is for (D259 H3). Its name MUST have 3 to 30 ASCII lowercase
letters, digits and single hyphens, with no hyphen first or last. It is read exactly as given.
The CLI MUST refuse a name made solely of numbers and the words `host`, `server`, `machine`,
`box`, `vm`, `instance`, `node`, `computer`, `new`, `temp`, `tmp`, `linux`, `windows`, `win`,
`arm64`, `amd64`, `x64` and `x86`. A leading ticket of four to six digits followed by a hyphen
and at least one letter anywhere after it is the exception. Thus `0789-win` works and
`0789-01` fails. There is no default.

### Platform

**An `os/arch` pair in the OCI form, with an optional variant (D4).** The platform never says which
libc a host has; the [profile](#profiles) does.
- **Accepted:** `os/arch` or `os/arch/variant`, each part one or more letters and digits, in any
  case, with surrounding whitespace. The architecture, and only it, MAY also be `x86_64` or
  `x86-64` (for `amd64`), the one place a `_` or `-` is accepted. The architecture `aarch64` means
  `arm64`.
- **Normalized to:** lowercase, whitespace trimmed, the architecture `aarch64` written `arm64`,
  `x86_64` and `x86-64` written `amd64`, and the variant `v8` of `arm64` dropped, so
  `linux/aarch64/v8` becomes `linux/arm64`. Every other variant is kept: `linux/arm64/v9` and
  `linux/amd64/v3` stay as they are.
- **Default:** `linux/arm64` (D13).
- **Supported, from agentspace's v0.12 release (#0051):** exactly `linux/arm64`, `linux/amd64` and
  `windows/amd64`, as normalized (D93, D94, D95; architect, 2026-11-26, for v0.12-T01, pin P1).
  Until v0.12, `linux/arm64` alone was. Any other well-formed platform is accepted, and the lease
  is `unsatisfiable` with `unsupported_platform` (D5).
- **A platform is supported only when its normalized value equals one of the three exactly**
  (architect, 2026-11-26, for v0.12-T01, pin P21): a platform with a variant, such as
  `linux/amd64/v3`, is not one of the three, and neither is `darwin/arm64`. Each is
  `unsatisfiable` with `unsupported_platform` and its message, and a lease on it never has compute
  made for it.
- **`windows/arm64` stays unsupported** (D98): it is `unsatisfiable` with `unsupported_platform`
  while no Windows image for `arm64` exists to make a host from, and is supported when a driver can
  make one, which is not a new version ([Versioning](#versioning)).
- **Each supported platform has a default profile**, the one a lease that names no profile gets
  ([Profile](#profile); D93).

### Profile

**A named software contract, optionally pinned to a version (D4): `name` or `name@version`.** What
each supported profile promises is in [Profiles](#profiles).
- **Accepted:** a name of 1 to 64 letters, digits and `-`, starting and ending with a letter or
  digit, in any case, optionally followed by `@` and a version number of 1 or more, with surrounding
  whitespace. Leading zeros in the version are accepted; a version of only zeros is refused.
- **Normalized to:** lowercase, whitespace trimmed, leading zeros dropped from the version
  (`Agent-Linux@03` becomes `agent-linux@3`). A profile with no version stays without one, and
  means the profile's current version.
- **Default: the platform's default profile** (D93), from agentspace's v0.12 release (#0051):

  | Platform, normalized | Default profile | Supported profile |
  |---|---|---|
  | `linux/arm64` | `agent-linux` | `agent-linux`, with no version |
  | `linux/amd64` | `agent-linux` | `agent-linux`, with no version |
  | `windows/amd64` | `agent-windows` | `agent-windows`, with no version |
  | Any other | `agent-linux` | None: the lease is `unsatisfiable` with `unsupported_platform` |

  - **A platform agentspace does not support has no default profile of its own**, so a lease on
    one that names no profile prints `agent-linux`, as v2 printed for every platform before v0.12
    (architect, 2026-11-26, for v0.12-T01, pin P2).
  - **The default is chosen by agentspace's lease CLI before any driver is asked, and a record
    keeps the profile its lease printed: a stored record MUST NOT be re-derived** (architect,
    2026-11-26, for v0.12-T01, pin P25). `get`, `renew`, `release` and `list` print a lease's
    record as it was written, so a lease created before v0.12 with `--platform windows/amd64` and
    no `--profile` keeps `agent-linux` and stays `unsatisfiable`.
  - Until v0.12 the default was `agent-linux` for every platform, and a `--platform windows/amd64`
    with no `--profile` was `unsatisfiable` with `agent-linux`; from v0.12 it is met with
    `agent-windows`. A platform's default profile is part of supporting it
    ([Versioning](#versioning)).
  - The default is the platform's whether or not a plan is given, from `--plan` or `--epic`, and
    for a `create` request document whose `profile` is `null` or absent.
- **Supported, from v0.12:** each supported platform's own profile, with no version, as the table
  gives it (D93, D97). Until v0.12, `agent-linux` with no version alone was. Any other well-formed
  profile is accepted, and the lease is `unsatisfiable` with `unsupported_profile` (D5), because no
  host can serve it:
  - **On a supported platform, a profile other than the platform's own, with no version, is
    `unsupported_profile`, whichever profile it is** (D93; architect, 2026-11-26, for v0.12-T01,
    pin P2): `agent-linux` on `windows/amd64`, `agent-windows` on `linux/arm64` or `linux/amd64`, a
    versioned profile such as `agent-linux@1` on any of the three, since v3 has no versioned
    profiles, and any other name.
  - **On a platform agentspace does not support, such as `windows/arm64`, the lease is
    `unsupported_platform`, and `unsupported_profile` is listed beside it only when no supported
    platform supports the profile named** (architect, 2026-11-26, for v0.12-T01, pin P2): that is,
    when it is neither `agent-linux` nor `agent-windows` with no version. So `windows/arm64` with
    no profile, with `agent-linux` or with `agent-windows` lists `unsupported_platform` alone, as
    v2 answered `windows/amd64` with no profile before v0.12, and `windows/arm64` with
    `agent-linux@1` lists both reasons.

### Plan

**A plan is a JSON document, read from a file, that says which agents a project's work starts and
in what order; `create --plan <file>` picks the lease's size from it (D74, D75), and from v2 its
TTL when the lease's turn has a budget (D85).** It is the one value that names a file rather than
holding the value itself. A caller that knows the size it wants gives `--size` instead, and the two
MUST NOT be given together ([`create`](#agentspace-lease-create)). **From v2 the same plan MAY be
read from an epic's description instead**, with `--board` and `--epic`
([The plan block](#the-plan-block)): every rule of this section from the document's shape on
applies to it alike, and the same plan gives the same lease from either source (D83).

**The argument is a path to the file, and is used as given** (architect, 2026-11-24, for
v0.10-T01, pin P14):
- **Accepted:** a path, absolute or relative to the working folder of the command. It is not
  trimmed, since a path with its whitespace trimmed can name another file, and is never normalized,
  stored or printed, except as the message of a refusal quotes it ([Messages](#messages)). A value
  of only whitespace is a path like any other.
- **`-` is a file called `-` in the working folder**, never standard input: no command reads
  standard input ([The program](#the-program)).
- **An empty value is the `usage` error that any flag's empty value is**
  ([Command lines](#command-lines)).
- **An argument that is not valid Unicode, or that holds U+FEFF, is refused with `invalid_value`
  for `plan`**, as such a value of any flag is ([Input tolerance](#input-tolerance)), and no file
  is opened for it.
- **The file MUST be a regular file.** A folder, or a device such as `CON` or `NUL` on Windows, or a
  pipe, is refused as a file that could not be read (architect, 2026-11-24, for v0.10-T01, pin P7),
  and `create` MUST NOT wait on it as it would on a console or another program.

**The document's shape (D74):** a JSON object.
- **`turns`**, required: an array of turns, in the order they run. A plan has 1 to 32 turns.
- **`name`**, optional: the plan's name, such as its epic's. It is printed as `sized_for.plan`
  ([Fields](#fields)), and a plan without one gives a lease whose `sized_for` has no `plan`.
- **A turn** is an object with a `name`, required, and `stories`, required: an array of 1 to 32
  stories. From v2 it MAY have `budget_minutes`, the turn's wall-clock budget in minutes (D85;
  below).
- **A story** is an object with a `name`, required, and `subagents`, required: an array of 1 to 32
  subagents.
- **A subagent** is an object with a `name`, a `model` and an `effort`, all required, and MAY have
  `after`: an array of 0 to 31 names of the same story's subagents that it starts after, no name
  twice. **An empty `after` is valid, and means the same as none** (architect, 2026-11-24, for
  v0.10-T01, pin P20).
- **No other member is allowed, at any level** (architect, 2026-11-24, for v0.10-T01, pin P4). A
  plan has no member for a story's peak: the peak is always counted, never stated (below).

**#0203's staffing plan, as a plan (D74):**

```json
{"name":"v0.09","turns":[{"name":"T03","stories":[{"name":"E0.09-T03-S01","subagents":[
  {"name":"implementer","model":"Opus","effort":"high"},
  {"name":"test author","model":"Sonnet","effort":"high"},
  {"name":"runner","model":"Sonnet","effort":"medium"},
  {"name":"reviewer","model":"Opus","effort":"high","after":["implementer","test author","runner"]}]}]}]}
```

Its one story's peak is 3: the implementer, the test author and the runner start after none of
the others, and the reviewer starts after all three. Its one turn, `T03`, has 4 agents at once,
the story's 3 and 1 for its dev lead. So its busiest turn is `T03`, with 4, and at today's
footprint the lease's size is `m`, since a turn of 3 or more agents at once gets at least `m`
(D131; under D73's footprint it was `s`), its `sized_for` is
`{"plan":"v0.09","turn":"T03","agents":4}`, and from v1.16 its `memory_gib` is 16.

**Names** (architect, 2026-11-24, for v0.10-T01, pin P2): the plan's, each turn's, each story's
and each subagent's `name`, and each entry of `after`.
- **1 to 64 printable ASCII characters, U+0020 to U+007E, with no space at either end:**
  `^[!-~]([ -~]{0,62}[!-~])?$`. A name MAY hold spaces inside it, as `test author` does.
- **Compared exactly**, character by character: never trimmed, and never folded to one case, so
  `T03` and `t03` are two names.
- **Unique among their siblings:** no two turns of the plan, no two stories of one turn, and no two
  subagents of one story have the same name. Two stories of different turns MAY share a name, and
  so MAY two subagents of different stories.
- **An `after` entry MUST name a subagent of its own story**, and the starts it gives MUST NOT form
  a cycle: no subagent starts after itself, directly or through others.

**Model and effort are recorded, not judged** (D27, D74, and D81 as changed for v0.10-T01;
architect, 2026-11-24, for v0.10-T01, pin P3).
- **`model` takes a name's form, above:** 1 to 64 printable ASCII characters with no space at
  either end. A model named with its version has a space, as `Opus 5.5` does, and a time-bound pin
  of one carries `+` and an expiry.
- **`effort` is 1 to 32 characters, ASCII letters, digits, `.`, `_` and `-`, starting with a
  letter or digit:** `^[A-Za-z0-9][A-Za-z0-9._-]{0,31}$`.
- **Each is kept as given, never normalized, and neither is a list of names**, so a new model or
  effort needs no new release. **Neither changes the size**: no sizing reads them (D73).
- **The plan is kept with the lease's record ([docs/state.md](state.md#the-lease-state-file)), for
  D27's later use, and no output prints the plan, a model or an effort**, an error's message
  included.

**A turn's `budget_minutes`** (D85; from v2):
- **An integer from 1 to 960, both inclusive:** the turn's wall-clock budget, as its milestone
  holds it. 960 minutes is 16 hours. It is optional, and `null` means that it is not given.
- **It MUST be written as a JSON integer of digits alone, with no fraction, exponent or sign**
  (architect, 2026-11-25, for v0.11-T01, pin P24): `90` is 90, and `90.0`, `9e1` and `-0` are
  refused, though each is a whole number. JSON Schema's `integer` accepts a whole number in any
  form, so `90.0` and `9e1` pass the plan's schema: this is a check the schema cannot make, and
  the program makes it ([Schemas](#schemas)). A number with a fraction, such as `90.5`, a string such as `"90"`,
  `true`, an array and an object are refused, and so are 0, a negative number and a number above
  960. A number the parser cannot hold, such as `1e400`, is refused as JSON already is (check 4,
  below).
- **It is refused like every other fault of the plan's shape:** by check 6, below, with the `<why>`
  `the document does not match the plan schema`, under `invalid_value` for `plan`, or for `epic`
  when the plan came from an epic ([The plan block](#the-plan-block)). A `budget_minutes` written
  with a fraction, an exponent or a sign is refused there too, though the plan's schema accepts it
  (pin P24).
- **It sets the TTL of a lease for that turn** ([TTL](#ttl)), and nothing else: it never changes
  a turn's agents at once or the size, and no output prints it.
- **Every v1 plan stays valid** (D85): a plan with no `budget_minutes` anywhere is accepted as v1
  accepted it, and gives the lease v1 gave it. A plan that has one, a `null` one included, was
  refused by v1, whose plan schema allows no other member ([Changes from v1](#changes-from-v1)).

**The file** (architect, 2026-11-24, for v0.10-T01, pins P1, P4, P18 and P21):
- **At most 262144 bytes (256 KiB), a byte order mark counted.** Its size is checked before it is
  read whole, and a build MUST NOT read more than 262145 bytes of it, so a file that grows past the
  bound as it is read is refused as larger too.
- **UTF-8.** A UTF-8 byte order mark at its start is accepted and ignored, the one exception to
  [Input tolerance](#input-tolerance)'s rule for U+FEFF. U+FEFF anywhere else in the file is
  refused. A file that is not valid UTF-8 is refused. A file in UTF-16 is refused either way: with
  its byte order mark it is not valid UTF-8 (check 3, below), and without one its bytes can be
  valid UTF-8, a zero byte beside each ASCII character, and it is then not valid JSON (check 4)
  (architect, 2026-11-24, for v0.10-T02, pin P8).
- **One JSON document, whose members' names are unique in each object.** JSON allows an object to
  give a name twice, and parsers then keep one value or the other; a plan MUST NOT, so that what
  agentspace reads is what its writer meant. Two names are the same when they are the same once
  their escapes are read. A string that holds an unpaired surrogate, as `"\ud800"` does, is not
  valid JSON.
- **A build's parser MAY limit how deeply the document nests, and MUST allow at least 64 levels**,
  counting the document as level 1. A plan's deepest value, an `after` entry, is at level 9, so a
  document nested past 9 levels is never a plan. **A document nested 1,000 levels or more MUST be
  refused as not valid JSON (check 4)**, so a deep one never reaches the schema; between 65 and 999
  levels, whether check 4 or the schema's check refuses it is the build's (architect, 2026-11-25,
  for v0.11-T04, pin P5).
- **`null` for an optional member, the plan's `name`, a turn's `budget_minutes` or a subagent's
  `after`, means that it is not given**, as in every input document ([Schemas](#schemas)). `null` for a required member is
  refused.
- **Unlike an argument, nothing in the document is trimmed or normalized.** A value the rules above
  refuse is refused, never corrected.

**The bounds, and why they are these** (architect, 2026-11-24, for v0.10-T01, pin P1): at most 32
turns, 32 stories in a turn, 32 subagents in a story, and 31 names in an `after`, in a file of at
most 262144 bytes. They hold every plan agentspace has laid out, of which v0.06's, twenty-six
stories in six turns, is the largest (D74). A turn within them can have up to 1025 agents at once,
and any turn of more than 32 agents at once, agentspace's limit for one turn, or more than the
largest size a plan takes holds, is answered `plan_too_large` (below; D131).

**A story's peak is counted from its starts, never stated (D74):** the most of its subagents in a
set of which none starts after another, directly or through others. A subagent starts after
another directly when that one is in its `after`, and through others when it starts after one
that starts after that one, at any depth. The peak is the most subagents that can run at once,
however long each takes: the width of the story's `after` graph. A story whose subagents each
start after the one before has a peak of 1, and one with no `after` at all has a peak of its
number of subagents. A peak stated anywhere else, such as on a story's card (D31), is not read.

**A turn's agents at once are the sum of its stories' peaks, plus 1 for its dev lead (D27,
D74).** **The plan's agents at once are its busiest turn's**: the turn with the most, and the
first such turn in the plan's order on a tie. Every plan that is well formed has at least 2.

**A lease is for one turn of its plan (D84).** It is the turn `--turn` names ([Turn](#turn)), or,
without `--turn`, the plan's busiest turn, the first such turn in the plan's order on a tie, as in
v1. The lease is sized for that turn's agents at once, its TTL is that turn's ([TTL](#ttl)), and
`sized_for` names that turn ([Fields](#fields)). Without `--turn`, the turn is the busiest, so the
plan's agents at once and the turn's are the same, as v1 sized every plan. D74's "No flag picks a
turn" was changed for v0.11 by D84.

**The size picked is the smallest of `s`, `m`, `l` and `xl` whose vCPUs and memory are both at
least what agentspace's footprint gives for the agents at once of the turn the lease is for, and
never below `m` for a turn of 3 or more agents at once (D75, D84, D131).** The size goes on as a
`--size` does: the driver judges it as it judges any size, and the lease's platform, profile and
TTL are given and judged as they are without a plan ([`create`](#agentspace-lease-create)).
- **A plan is never sized `xs`, nor below `s`** (D131). `xs` is a size for a lease whose sessions
  build nothing ([Size](#size)), and every plan's turn has a dev lead and at least one subagent.
- **On `windows/amd64` a plan is sized `l` at least** (D249 W3, from v1.20), that platform's smallest [size](#size), and its
  own size when that is larger, so `xl` for 29 to 32 agents at once. From v1.15 until v1.20 every plan there was `xl`
  (D206 G4b). `sized_for` still gives the turn and
  its agents, and a turn that `xl` does not hold is still `plan_too_large`.
- **A plan is never sized `2xl` or `4xl`** (D193, D206 G4d): `xl` already holds more agents than a turn can have,
  so each is asked for by name, with `--size`, and by no plan.
- **The footprint is agentspace's, not this contract's**, and MAY change without a new contract
  version (D76; [Versioning](#versioning)). A new footprint changes which size a plan gets, never
  what a field means. The floor of `m` for 3 or more agents at once, and the limit of 32, are
  agentspace's too.
- **Today's footprint, for information: F1** (D131, in place of D73's half a vCPU and 2 GiB for
  each agent at once). A turn of n agents at once needs 0.25 + 0.25n vCPUs and 4.0 + 1.0n GiB of
  memory: a base of a quarter vCPU and 4 GiB, and a quarter vCPU and 1 GiB for each agent at
  once. **The base counts the resident architect** (settling D116), with the system and one
  build's memory, so a turn's own agents are its n. It was fitted on every measured turn of
  ItineraryWatch with at least 10% over each turn's memory peak
  ([runs/v1.0-host-sizing.md](runs/v1.0-host-sizing.md#the-fit-f1-and-the-resident-size-xs-2026-12-01)).
  By it `s` holds 4 agents at once, `m` 12, `l` 28 and `xl` 60. **With the floor and the limit, a
  turn on a Linux platform gets** (D131, and from v1.16 the memory by D217 M4):

  | Agents at once | Size picked | Memory asked, GiB |
  |---|---|---|
  | 2 | `s` | 6 |
  | 3 and 4 | `m` | 16 |
  | 5 to 12 | `m` | 9 to 16, 4 more than the agents |
  | 13 to 28 | `l` | 17 to 32, 4 more than the agents |
  | 29 to 32 | `xl` | 33 to 36, 4 more than the agents |
  | More than 32 | None: `plan_too_large`, below | None |

- **From v1.16 a plan's lease asks for the footprint's memory by itself** (D217 M4; #0608), rounded up to a whole GiB, since a
  Linux size's own memory became half of what the footprint counts on. **A turn of 3 or 4 agents asks for 16 GiB**, since the
  floor, and not the footprint, gives it `m`, and the footprint's 7 or 8 would leave it half the memory it had. So
  no plan of up to 32 agents gets less memory than it did before v1.16.
  - **The lease carries it as `memory_gib`**, on every platform. On `windows/amd64` the size picked has it already, so it
    changes nothing.
  - **`--memory` beside a plan takes the larger of the two**, so it MAY ask for more, and never lowers what the plan asks.

- **Why `m` for 3 or more agents at once, where `s` holds 4** (D131): four measured build turns of
  3 or 4 agents would each have run about 1 to 4.5 minutes slower on `s`'s 2 vCPUs, and by
  AGENTS.md's standing order cents an hour SHOULD NOT outweigh speed; `m` costs such a turn a few
  cents more.
- **A caller MUST read the size from the lease, and MUST NOT work it out from the plan**, since
  the footprint can change.
- **A turn of more agents at once than agentspace sizes is never given less (D5, D75, D84):**
  more than 32 agents, agentspace's limit for one turn, or more than `xl` holds (D131). Its lease
  is `unsatisfiable` with the one reason `plan_too_large`, its `size` is `xl`,
  the largest size a plan takes (D193), and its `sized_for` says which turn needed more ([Fields](#fields); D81), though
  another turn of the plan would fit. Such a plan is met by splitting that turn into turns that
  fit.

**A plan that is not well formed is refused with `invalid_value` for `plan`** (exit 2, D74), and
its message is `Plan '<value>' is not a valid plan: <why>.` (D81, as changed for v0.10-T01;
architect, 2026-11-24, for v0.10-T01, pins P7 and P12). `<value>` is the `--plan` argument as
given, quoted by [Messages](#messages)' rules, never a path agentspace made from it, and `<why>` is
the one of the table below that the first check the plan fails gives, word for word. **A plan read
from an epic is refused with `invalid_value` for `epic` instead**, with the same `<why>` in the
epic's message ([The plan block](#the-plan-block)).
- **Every refusal of a plan is `invalid_value`**, a bound exceeded included. `out_of_range` stays
  the TTL's alone.
- **A refused plan records no lease**, and creates nothing.

| Check, in order | The plan fails it when | `<why>` |
|---|---|---|
| 1. Size | A regular file at that path holds more than 262144 bytes, by its size found before it is read, or grows past that as it is read | `the file is larger than 262144 bytes` |
| 2. Read | The file's size cannot be found, or it cannot be opened or read, for any reason: no file has that path, a folder, a device or a pipe has it, access is denied, or the argument is not valid Unicode or holds U+FEFF | `the file could not be read` |
| 3. UTF-8 | The file is not valid UTF-8 | `the file is not valid UTF-8` |
| 4. JSON | The file, its leading byte order mark set aside, is not one JSON document: it is empty or only whitespace, has text after the document, holds U+FEFF outside a string, holds a string with an unpaired surrogate, nests deeper than the parser allows, or holds a number the parser cannot hold, such as `1e400` (architect, 2026-11-24, for v0.10-T02, pin P5) | `the file is not valid JSON` |
| 5. Members | An object gives one member's name twice | `an object has two members named '<member>'` |
| 6. Schema | The document is not of the shape above: a value of the wrong type, the document included; a required member missing or `null`; a member that is not in the shape; an empty or too long `turns`, `stories` or `subagents`, or an `after` of more than 31 names; an `after` that names one subagent twice; a name, model or effort not of its form; or a `budget_minutes` that is not an integer from 1 to 960, or one not written as digits alone, such as `90.0`, `9e1` or `-0`, though the schema accepts `90.0` and `9e1` (architect, 2026-11-25, for v0.11-T01, pin P24) | `the document does not match the plan schema` |
| 7. Turns | Two turns have one name | `turn '<turn>' is named twice` |
| 8. Stories | Two stories of one turn have one name | `story '<story>' is named twice in turn '<turn>'` |
| 9. Subagents | Two subagents of one story have one name | `subagent '<name>' is named twice in story '<story>'` |
| 10. After | An `after` entry names no subagent of its story | `subagent '<name>' in story '<story>' starts after '<after>', which is no subagent of that story` |
| 11. Cycle | A story's subagents start after one another in a cycle, a subagent that starts after itself included | `the subagents of story '<story>' start after each other in a cycle` |

**Which fault is reported** (architect, 2026-11-24, for v0.10-T01, pins P7 and P12):
- **Only the first check that fails, in the table's order, is reported**, and only one fault of
  it: the first in document order. For check 5, that is the first member whose name an earlier
  member of the same object has; for checks 7 to 9, the first name that repeats an earlier
  sibling's; for check 10, the first subagent with such an entry, and its first such entry; and
  for check 11, the first story with a cycle.
- **`<turn>`, `<story>`, `<name>` and `<after>` are names from the plan, quoted raw, as the plan
  writes them.** They have passed the schema, so each is printable ASCII. `<turn>` is the turn
  that holds the story, and `<story>` the story that holds the subagent.
- **`<member>` and `<value>` are quoted by [Messages](#messages)' rules:** each control character
  written as `\u` and four lowercase hex digits, and each unpaired surrogate in the argument as
  [Input tolerance](#input-tolerance) says.
- **No `<why>` carries an operating system's error text, or any path other than the argument**
  (D81, as changed for v0.10-T01), and none quotes a model, an effort or any other value of the
  document.

**Which checks the plan schema can make.**
[`plan.input.schema.json`](../schemas/plan.input.schema.json) holds check 6: the shape, every
member required or allowed, the bounds on each array, `after`'s names unique, and the forms of
names, models and efforts. **No JSON Schema can make the others, and `create` MUST:** checks 1 to
5, which are about the file before it is a document (a schema sees a document already parsed, with
a member given twice already lost), and checks 7 to 11, which compare names with one another. A
document the schema accepts is therefore not always a plan, and passing the schema never makes a
plan acceptable, as for every input schema ([Schemas](#schemas)).

**In a request document, `plan` is the plan document itself**, an object, never a file name, and
`null` or absent means no plan. A request whose `plan` and `size` are both present and not `null`
is refused by its schema. The plan in it is validated as `plan.input.schema.json` validates a
plan, through that schema's copy in `lease-create.input.schema.json`'s `$defs`, and checks 7 to 11
apply to it as to a file's. No request member carries a path (architect, 2026-11-24, for
v0.10-T01, pins P8 and P19).

#### The plan block

**An epic carries its plan as one fenced block in its card's description, holding exactly a plan
document (D83).** `create --board <id> --epic <ticket>` reads the description
([The board read](#the-board-read)) and takes the plan from that block. The plan is then the same
value as a `--plan` file's: every rule of [Plan](#plan) from its shape on applies to it, and the
same plan read from an epic and from a file gives the same lease (D83). Where the epic's prose and
its block disagree, the block is the plan (D83).

**Lines.** The description is read as a sequence of lines, and every rule below is decided by
lines alone:
- **A line ends at a line feed (U+000A)**, or at the end of the description for the last line. **A
  carriage return (U+000D) just before that line feed is part of the line end**, not of the line's
  text, so lines MAY end in LF or CRLF, mixed in one description. A carriage return anywhere else,
  a second one before the line feed included, is text.
- **No other character ends a line:** not U+000B, U+000C, U+0085, U+2028 or U+2029.
- **A line's text is compared as it is.** Nothing in it is trimmed or folded to one case: a space
  or a tab, at either end, is text, and so is a U+FEFF.

**The fence lines:**
- **The opening line is a line whose text is exactly ```` ```agentspace-plan ````**: three
  backticks (U+0060), then `agentspace-plan` in lowercase, and nothing else.
- **The closing line is a line whose text is exactly ```` ``` ````**: three backticks, and nothing
  else. ```` ```` ````, and ```` ``` ```` followed by a space, are not closing lines.
- **A near miss is a line that is not the opening line, and whose text starts with three or more
  backticks followed at once by `agentspace-plan`** (D83). So each of these is a near miss:
  ```` ```agentspace-plan ```` followed by a space or a tab, or by a carriage return that is not
  just before the line feed; ```` ````agentspace-plan ````, with a fourth backtick;
  ```` ```agentspace-plan json ````; and ```` ```agentspace-planner ````.
- **Nothing else is a near miss or an opening line**: a line that starts with anything other than
  a backtick, such as a space, a tab, a `>` or a U+FEFF; a line of tildes, such as
  `~~~agentspace-plan`; and a line whose `agentspace-plan` is in another case, such as
  ```` ```Agentspace-Plan ````. Each is text.

**The block** is an opening line, the lines after it, and the first closing line after it. **Its
content is every character from the one after the opening line's line feed to the one before the
closing line's first backtick**, so the line end of its last line is content, and a closing line
straight after the opening line gives empty content.

**Finding the block.** The lines are read in order, from the first, and the first fault stops the
reading:
1. **Outside a block, an opening line starts one.** If a block was already found, the description
   has two, and is refused.
2. **Outside a block, a near miss is refused** (D83): a line its writer most likely meant as an
   opening line is never skipped as text.
3. **Outside a block, any other line is text for people**, and is skipped. That includes every
   other fence, such as ```` ```json ```` or ```` ``` ````: no Markdown is parsed, so a line is
   never read as inside another fence or inside a quote.
4. **Inside a block, the closing line ends it.**
5. **Inside a block, an opening line or a near miss is refused** as the block before it never being
   closed. A plan document is JSON, in which no line can start with a backtick, so such a line is
   never a plan's.
6. **Inside a block, any other line is content.**
7. **At the end of the description, a block still open is refused as never closed, and a
   description in which no block was found is refused as having none.**

**So the line rule alone decides what a description holds** (D83):
- **An opening line inside another fence**, such as an example of a plan block inside a
  ```` ```markdown ```` fence, **is an opening line**, since that fence is not parsed. A
  description that shows a plan block as an example, and also carries its own, has two blocks and
  is refused.
- **A block in a quote**, each line starting `> `, **is text** and carries no plan, since its
  first line starts with `>`.
- **An indented block**, its first line starting with a space or a tab, **is text** too.
- **Prose before and after the block, the epic's execution plan by turn among it (D14), is read by
  no rule here.**

**The content is the plan document's bytes, read as a `--plan` file's bytes are**
([Plan](#plan), "The file"; D83): the content in UTF-8, at most 262144 bytes, a byte order mark at
its start accepted and ignored and U+FEFF anywhere else refused, and one JSON document (checks 1, 3
and 4), then a plan of the shape and names [Plan](#plan) gives (checks 5 to 11). **The first check
the content fails gives the `<why>`, word for word as the table in [Plan](#plan) gives it**, checks
1 and 3 to 11, "the file" in checks 1, 3 and 4 included; check 2, a file that could not be read,
never applies to a block. **Check 3, not valid UTF-8, cannot be reached for a block read from a
board either** (architect, 2026-11-25, for v0.11-T01, pin P26)**:** the board's answer is read as JSON before its description is looked at, so a
description that is not valid text, one holding an unpaired surrogate included, makes the whole
answer one that could not be read, which is `internal` ([The board read](#the-board-read)), and
the content of a description that reads is always valid UTF-8.

**The content is checked only after the whole description has been read with no line fault.**
The reading above runs to the end of the description first, and a line fault it finds, at any
line, is the refusal, whatever the content of a block before it holds. So a description with a
block whose content is not a plan and, after it, a second block is refused as having more than one
block, never with the content's `<why>`.

**Every refusal is `invalid_value` for `epic`** (D86), and records no lease. Its message is
`Epic '<value>' carries no usable plan: <why>.`, where `<value>` is the `--epic` value as given,
quoted by [Messages](#messages)' rules (architect, 2026-11-25, for v0.11-T01, pin P11). The `<why>`
of each fault, word for word, in the order the reading above meets them:

| Fault | `<why>` |
|---|---|
| A second opening line outside a block, once a block was found | `its description has more than one agentspace-plan block` |
| A near miss outside a block | `a line that starts an agentspace-plan block is not exactly the fence line` |
| An opening line or a near miss inside a block, or the end of the description inside one | `its agentspace-plan block is never closed` |
| No opening line in the whole description | `its description has no agentspace-plan block` |
| Content that [Plan](#plan)'s checks refuse | That check's `<why>`, word for word, as [Plan](#plan)'s table gives it |

- **A `<why>` never quotes the description, the block or a line of either**, beyond the names
  [Plan](#plan)'s own `<why>`s quote.
- **A description with no fault and one block gives the plan**, which then sizes the lease
  exactly as a `--plan` file's would ([`create`](#agentspace-lease-create)).
- **The board's other refusals of an epic**, an archived card, no card of that ticket and an
  answer too large to read, are [The board read](#the-board-read)'s.

### Board

**The localswim board an epic is read from, by its ID (D86).** `create --board <id>` gives it,
always with [`--epic`](#epic), and the lease's plan is then read from that epic
([The board read](#the-board-read)). A board's name is never accepted, since two boards MAY share
one and a lookup would be a guess (D86).
- **Accepted:** a UUIDv4 in any case, with surrounding whitespace, as a [lease ID](#lease-id) is:
  `xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx`, where each `x` is a hex digit and `y` is one of `8`, `9`,
  `a` or `b` (D89 as changed for v0.11-T01; architect, 2026-11-25, for v0.11-T01, pin P18).
- **Normalized to:** lowercase, whitespace trimmed. The board is read, and recorded, by its
  normalized ID ([The board read](#the-board-read)).
- **Refused:** any other UUID version, braces, a `urn:uuid:` prefix, a UUID without its `-`
  separators, an empty value, a board's name, and anything else. Every refusal of a board's form
  is `invalid_value` for `board` (exit 2).
- **A well-formed ID that names no board agentspace can read is `invalid_value` for `board`
  too**, found by the board read, not by its form ([The board read](#the-board-read); architect,
  2026-11-25, for v0.11-T01, pin P2). It is not `not_found`, which is for a lease ID alone.
- **No default.** `--board` is given with `--epic` or not at all, and never with `--plan` or
  `--size` ([Command lines](#command-lines)).
- **Its messages** are in [Messages](#messages) and [The board read](#the-board-read).

### Epic

**The epic card whose description carries the plan, by its ticket number on the
[board](#board) (D83, D86).** It is the number `card get` takes, as in `52` for `#0052`.
- **Accepted:** 1 to 16 ASCII decimal digits, leading zeros allowed, with surrounding whitespace,
  whose value is from 1 to 9007199254740991, localswim's ticket range (architect, 2026-11-25, for
  v0.11-T01, pin P5).
- **Normalized to:** the value in decimal with no leading zero, whitespace trimmed: `0052`
  becomes `52`.
- **Refused:** a `#` before the digits, as in `#0052`; a sign, a fraction or an exponent, as in
  `52.0`; a value of only zeros, `0` among them; more than 16 digits, leading zeros included; a
  value above 9007199254740991; an empty value; and anything else. **Every refusal of an epic is
  `invalid_value` for `epic`** (exit 2), a value outside the ticket range included: `out_of_range`
  stays the TTL's alone.
- **A well-formed ticket that names no card on the board, a card that is archived, and a card
  whose description carries no usable plan are `invalid_value` for `epic` too**, found by the board
  read ([The board read](#the-board-read), [The plan block](#the-plan-block); D86).
- **No default.** `--epic` is given with `--board` or not at all, and never with `--plan` or
  `--size` ([Command lines](#command-lines)).
- **Its messages** are in [Messages](#messages), [The board read](#the-board-read) and
  [The plan block](#the-plan-block).

### Turn

**The name of one turn of the lease's plan; `create --turn <name>` sizes the lease for that turn
alone, and gives it that turn's TTL (D84, D85).** Without `--turn`, a plan lease is for the plan's
busiest turn, as in v1 ([Plan](#plan)). `--turn` needs a plan, from `--plan` or from `--epic`
([Command lines](#command-lines)).
- **Accepted:** a turn name exactly as the plan writes it, in a [name](#plan)'s form: 1 to 64
  printable ASCII characters, U+0020 to U+007E, with no space at either end,
  `^[!-~]([ -~]{0,62}[!-~])?$` (architect, 2026-11-25, for v0.11-T01, pin P5).
- **Not trimmed, and never normalized** (architect, 2026-11-25, for v0.11-T01, pin P5). A turn's name is compared exactly, character by
  character, as every name of a plan is (D84; [Plan](#plan)), so a value is used as given. This is
  an exception to [Input tolerance](#input-tolerance)'s trimming, as `--plan`'s path is. A value
  with whitespace at either end is outside the form, and is refused as below; it is never trimmed
  into a turn's name.
- **Compared exactly:** `T01` and `t01` are two names, and `--turn t01` names no turn of a plan
  whose turn is `T01`.
- **An empty value is the `usage` error that any flag's empty value is**
  ([Command lines](#command-lines)). A value of only whitespace is a value, outside the form.
- **Refused with `invalid_value` for `turn`, in two ways** (D84; architect, 2026-11-25, for
  v0.11-T01, pin P5):
  - **A value outside the form**, among them one with whitespace at either end, one longer than 64
    characters, one holding a character outside printable ASCII, one holding U+FEFF, and one that
    is not valid Unicode. It is refused when the values' forms are checked, before any plan is
    matched for it ([Exit codes and errors](#exit-codes-and-errors)).
  - **A well-formed value that names no turn of the plan.** It is refused only after the plan is
    read, from either source, and after every other value is checked. Its message names the
    plan's turns ([Messages](#messages)).
- **The whole plan is still read and checked.** `--turn` picks the turn the lease is for; it does
  not cut the plan before it is checked, so a fault anywhere in the plan, in a turn `--turn` does
  not name included, refuses it as [Plan](#plan) says.
- **Normalized to:** nothing; the name as given, which is the plan's own. It is printed as
  `sized_for.turn` ([Fields](#fields)).

**What `--turn` changes, and what it does not** (D84):
- **The lease is sized as if the plan held that turn and no other:** its agents at once are that
  turn's, the sum of its stories' peaks plus 1 for its dev lead ([Plan](#plan); D74), and the size
  picked is the smallest that holds them. `sized_for.turn` is that turn's name and
  `sized_for.agents` its agents at once, whether or not it is the busiest.
- **A turn that no size holds is `plan_too_large`**, as a busiest turn is, though another turn of
  the plan would fit, with its own message ([Fields](#fields)).
- **The TTL is that turn's**, from its `budget_minutes` ([TTL](#ttl)).
- **`sized_for.plan` is still the plan's `name`**, never a turn's.
- **It applies alike to a plan from `--plan <file>` and to one from `--epic`**, so the same plan
  and the same `--turn` give the same lease from either source (D83, D84).

### Size

- **Accepted:** 1 to 8 letters and digits, in any case, with surrounding whitespace.
- **Normalized to:** lowercase, whitespace trimmed.
- **Default: the smallest size the request can have, from v1.20** (#0685; D249 W3), for a `create` with no plan: `xs`, on
  every platform but `windows/amd64`, and `l` there. **A `create` that leaves the size out needs a yes** ([Output](#output)),
  and agentspace MAY change this default, so a caller that needs a certain machine MUST name its size (D249 W8).
  Until v1.20 it was `m`, and `xl` on `windows/amd64`.
  - **With a plan, from `--plan` or `--epic`, the plan picks the size**, and `--size` MUST NOT be given ([Plan](#plan); D75,
    D86).
  - **For a `create --gpu` it is `xl`, and for a `create --class c` it is `2xl`**, on any platform, the smallest size each
    has ([GPU](#gpu), [Class](#class); D206 G4b, G4c). For class `m` or `r` it is the platform's, as with no class.
  - **A resident lease takes `xs`, its default, or `m`, and no other size**: any other `--size`, a value
    that is no size included, is a `usage` error for `resident` ([Command lines](#command-lines);
    D139 E2, amending D138 R1; architect, 2026-12-05, for v1.2-T04, pins P3 and P4).
  - **On `windows/amd64` a resident lease is `xl`, and SHOULD be asked with no `--size`** (D206 G4b). It is not `l`, since the
    schemas of a lease allow a resident one no other size there ([Schemas](#schemas)):
    `--size xl` beside `--resident` is a `usage` error there as anywhere, and `xs` or `m` is
    `unsatisfiable` with `unsupported_size`, as any lease of that size there is.
- **A size is a minimum of vCPUs and a minimum of memory** (D65, D206 G4f): the compute that serves a lease
  of that size has at least that many vCPUs and at least that much memory. **The vCPUs are the same on every
  platform. From v1.15 (#0594) the memory is the platform's**: on `windows/amd64` `l` and `xl` have twice
  what they have on Linux, and `2xl` and `4xl` asked for half of what they did on Linux until v1.16, when Linux's came down to the same. A size names nothing else, and never a machine type (D1).

  | Size | vCPUs | Memory on `linux/arm64` and `linux/amd64` | Memory on `windows/amd64` |
  |---|---|---|---|
  | `xs` | 2 | 4 GiB | Not supported |
  | `s` | 2 | 4 GiB | Not supported |
  | `m` | 4 | 8 GiB | Not supported |
  | `l` | 8 | 16 GiB | 32 GiB |
  | `xl` | 16 | 32 GiB | 64 GiB |
  | `2xl` | 32 | 64 GiB | 64 GiB |
  | `4xl` | 64 | 128 GiB | 128 GiB |

  **On Linux that is 2 GiB for each vCPU, from v1.16** (D217 M1; #0608). Until then `s` to `4xl` had twice as much there, 8,
  16, 32, 64, 128 and 256 GiB. `xs` and `s` now ask for the same, and both names stay.

  On each platform, each size has at least the vCPUs and the memory of the one before it, so compute of a size
  meets a lease of any size before it that asks for no class and no memory. On Linux every step but `xs` to `s` doubles both.
  On `windows/amd64`, `l` to `xl` and `2xl` to `4xl` double both, and `xl` to `2xl` doubles the vCPUs and keeps the memory. **A lease that needs more memory than its size asks for says how much, with
  [`--memory`](#memory)**, on every platform (D217 M2), or on `windows/amd64` with a [class](#class), `m` or `r` (D206 G4f). A
  plan asks for its memory by itself ([Plan](#plan)).
- **Supported in v3:** `s`, `m`, `l` and `xl`, as from agentspace's v0.09 release (#0049; D65), on
  every supported platform: `linux/arm64`, and from agentspace's v0.12 release (#0051) `linux/amd64`
  and `windows/amd64` too (D93, D94). Before v0.09, `m` alone was. **From agentspace's v1.0
  release (#0053), `xs` on `linux/arm64` and `linux/amd64` alone** (D131; architect, 2026-12-01,
  for v1.0-T03, ruling R3): on `windows/amd64` it is `unsatisfiable` with `unsupported_size`,
  since Windows Server needs about 2 GiB of its own. **From agentspace's v1.15 release (#0573) `windows/amd64` supported `xl`, `2xl` and `4xl` alone, with a GPU or without**
  (D206 G4b), and **from its v1.20 release (#0685) it supports `l` too, without a GPU** (D249 W1, W2): the smallest Windows
  host has 8 vCPUs and 32 GiB, twice what Microsoft recommends for one developer with Visual Studio's build tools, and one
  with a GPU 16 vCPUs and 64 GiB. `xs`, `s` and `m` there are `unsatisfiable` with `unsupported_size`. **From agentspace's v1.13 release (#0518),
  `2xl` on every supported platform** (D193), asked with `--size` alone: no plan picks it
  ([Plan](#plan)). **From agentspace's v1.15 release (#0575), `4xl` on every supported platform** (D206 G4d), asked
  the same way. No lease at `4xl` has been served by a real host yet (2026-12-26), so how fast its compute is is not
  measured; one `linux/arm64` host has run at its type, once, on a person's `deploy`
  ([driver.md](driver.md#sizes-and-instance-types)). Any other
  well-formed size, such as `xxl` or `3xl`, is accepted, and the lease is
  `unsatisfiable` with `unsupported_size`.
- **`xs` is for a long-lived lease whose sessions build nothing**, such as a resident architect's
  between turns (D127, D131). A turn's agents are sized by its plan, which never picks `xs`
  ([Plan](#plan)).
- **A size is judged on its own, whatever the profile asked for, and, but for `xs`, `s` and `m`,
  whatever the platform** (architect, 2026-11-23, for v0.09-T01, pin P9; D93, D131, D193, D206 G4d, D249 W1). `l`, `xl`,
  `2xl` and `4xl` are judged alike on all three supported platforms; the three smaller sizes are
  `unsupported_size` on `windows/amd64` alone of them. A request for a platform agentspace does not support is
  `unsatisfiable` with `unsupported_platform`, and gets `unsupported_size` beside it only when no
  supported platform supports its size, that is when its size is none of the seven, as a request
  with size `m` was answered before v0.09. So `windows/arm64` with size `m` or `xs` lists
  `unsupported_platform` alone, `windows/amd64` with no profile and size `m` or `xs` lists
  `unsupported_size` alone, and `linux/amd64` or `windows/amd64` with no profile and size `xxl`
  lists `unsupported_size` alone.
- **A lease is met by compute at least its size, in both vCPUs and memory** (D66), and from v1.15, when it
  asks for a GPU, with that [GPU](#gpu) (D206 G5). The memory asked is the size's own minimum on the lease's
  platform, or with a [class](#class) the class's, which is never less (D206 G4c, G4f), or from v1.16 what `--memory` or the
  plan asks for, when that is more (D217 M2, M4). A lease placed
  on larger compute is met, not swapped (D5), and its `size` stays the size asked for, so nothing
  in the lease shows the difference (D1). When compute of another size has to be changed to meet a
  lease, and when a lease is refused with `no_capacity` instead, is
  [A host's life follows its leases](#a-hosts-life-follows-its-leases)'s.
- **Which machine meets which size is the driver's alone**, and this contract never names it
  ([docs/driver.md, Sizes and instance types](driver.md#sizes-and-instance-types)).

### GPU

**From v1.15 (#0536), `--gpu` asks for compute with one GPU of a named model** (D206 G1 to G3).
- **Accepted:** `l4` and `l40s`, in any case, with surrounding whitespace. Any other value is refused with
  `invalid_value` for `gpu`, a well-formed name of another model included, so a mistyped model never
  makes a lease.
- **Normalized to:** lowercase, whitespace trimmed.
- **Default:** none. A lease that names no model asks for no GPU.
- **Supported:** both models on `windows/amd64` alone, at the sizes `xl`, `2xl` and `4xl` (D206 G4b, G4d; D249 W2), `xl` being
  the default. The size
  keeps its meaning: a minimum of vCPUs and memory ([Size](#size)). Anything else is well formed, and its
  lease is `unsatisfiable`:
  - **Another platform is `unsupported_platform`.** The default platform is still `linux/arm64`, so a
    `create --gpu l4` with no `--platform` is answered so, and its message says to add
    `--platform windows/amd64`.
  - **Every size under `xl`, and one that is no supported size, is `unsupported_size`**, whatever the platform.
  - **Both are listed when both apply**, in the order of [Fields](#fields). The profile is judged as
    without `--gpu`.
- **A model is never swapped for another** (D5, D206 G5): a lease that asks for `l4` is not met by an
  `l40s`. When a lease is met at once, waits, or is refused with `no_capacity` is
  [A host's life follows its leases](#a-hosts-life-follows-its-leases)'s.
- **A plan asks for no GPU, and a resident lease has none**, so `--gpu` MUST NOT be given with `--plan`,
  `--board`, `--epic` or `--resident` ([Command lines](#command-lines)).
- **Which machine has which GPU is the driver's alone**, as for a size
  ([docs/driver.md, Sizes and instance types](driver.md#sizes-and-instance-types)).

### Class

**From v1.15 (#0574, #0594), `--class` says how much memory a lease asks for, at the least, beside its size's vCPUs**
(D206 G4c, G4f): `c` is 2 GiB for each vCPU, `m` is 4 GiB, and `r` is 8 GiB, for work that needs memory more than
vCPUs.
- **Accepted:** `c`, `m` and `r`, in any case, with surrounding whitespace. Any other value is refused with
  `invalid_value` for `class`.
- **Normalized to:** lowercase, whitespace trimmed.
- **Default:** none, which is met by the [size](#size)'s own minimum. On `windows/amd64` that is the memory of
  class `m` at `l` and `xl`, and of class `c` at `2xl` and `4xl`. **So no class and class `m` differ at `2xl` and `4xl`** (D206
  G4f). Until #0594 no class was met as `m` was.
- **Supported:** on `windows/amd64` alone, classes `m` and `r` at `l`, `xl`, `2xl` and `4xl`, and class `c` at `2xl`, its
  default size, and `4xl` (D206 G4d, G4f; D249 W1):

  | Class | `l` | `xl` | `2xl` | `4xl` |
  |---|---|---|---|---|
  | None | 8 vCPUs, 32 GiB | 16 vCPUs, 64 GiB | 32 vCPUs, 64 GiB | 64 vCPUs, 128 GiB |
  | `c` | Not supported | Not supported | 32 vCPUs, 64 GiB | 64 vCPUs, 128 GiB |
  | `m` | 8 vCPUs, 32 GiB | 16 vCPUs, 64 GiB | 32 vCPUs, 128 GiB | 64 vCPUs, 256 GiB |
  | `r` | 8 vCPUs, 64 GiB | 16 vCPUs, 128 GiB | 32 vCPUs, 256 GiB | 64 vCPUs, 512 GiB |

  At `l` and `xl` class `c` has less than the size asks for there. **No lease
  of class `c` or `r`, and none with no class at `2xl` or `4xl` there, has been served by a real host yet (2026-12-26)**, so how fast one is, and
  whether its memory is enough for a project's work, are not measured. One Windows host has run as a C type, once, on a
  person's `deploy` ([driver.md](driver.md#sizes-and-instance-types)).
- **Anything else is well formed, and its lease is `unsatisfiable`:**
  - **Another platform is `unsupported_platform`**, for every class. The default platform is still
    `linux/arm64`, so a `create --class c` with no `--platform` is answered so.
  - **Class `c` or `r` at another size is `unsupported_size`**, whatever the platform. Class `m`'s size is judged as
    [Size](#size) says.
  - **Both are listed when both apply**, in the order of [Fields](#fields).
- **What meets a class lease is compute with at least its vCPUs and its memory**, so one of any class MAY be
  served by compute with more of either, and nothing in the lease says so. When it is met at once, waits, or is
  refused with `no_capacity` is [A host's life follows its leases](#a-hosts-life-follows-its-leases)'s.
- **A GPU lease, a plan and a resident lease have no class**, so `--class` MUST NOT be given with `--gpu`,
  `--plan`, `--board`, `--epic` or `--resident` ([Command lines](#command-lines)).
- **Which machine a class is, is the driver's alone**, as for a size
  ([docs/driver.md, Sizes and instance types](driver.md#sizes-and-instance-types)).

### Memory

**From v1.16 (#0606), `--memory` says how much memory a lease asks for, in GiB** (D217 M2). It is a minimum, as a
[size](#size) is: a figure at or under the size's own memory is met by the size.
- **It is served from #0608, on every platform** (D217 M2): the lease gets compute with its size's vCPUs and at least that
  memory. **How much a size can have**, in GiB, its own minimum first and its most last:

  | Size | vCPUs | On `linux/arm64` and `linux/amd64` | On `windows/amd64` | With an `l4` | With an `l40s` |
  |---|---|---|---|---|---|
  | `xs` and `s` | 2 | 4, 8 or 16 | Not supported | Not supported | Not supported |
  | `m` | 4 | 8, 16 or 32 | Not supported | Not supported | Not supported |
  | `l` | 8 | 16, 32 or 64 | 32 or 64 | Not supported | Not supported |
  | `xl` | 16 | 32, 64 or 128 | 64 or 128 | 64 | 128 |
  | `2xl` | 32 | 64, 128 or 256 | 64, 128 or 256 | 128 | 256 |
  | `4xl` | 64 | 128, 256 or 512 | 128, 256 or 512 | 256 | 512 |

  A figure between two of them gets the next one up. So `--size m --memory 10` gets 4 vCPUs and 16 GiB.
- **More than the size can have is `unsatisfiable`, with `unsupported_memory`** ([Fields](#fields); D217 M3), whose message says
  the most the size can have, and the smallest size that has enough. **A lease is never given more vCPUs than its size
  has in place of the memory.** A plan that no size holds is `plan_too_large` alone.
- **It MUST NOT lower anything**: a lease has at least its size's own memory whatever it asks, and a plan's lease what its plan
  asks ([Plan](#plan)).
- **A resident lease that is to share its compute with a plan's lease SHOULD ask for that plan's memory from the start**, as
  in `--resident --size m --memory 16`. At `m` alone it holds 8 GiB on Linux, and while it does, a plan of 3 to 12 agents, which
  asks for 9 to 16 GiB, is `no_capacity`. Until v1.16 the two were met by the same compute.
- **No lease that asks for memory has been served by a real host yet (2026-12-27)**, so how fast one is, and how long the change
  of a host takes, are not measured.
- **Accepted:** a whole number of GiB from 1 to 65536, in ASCII digits alone, leading zeros allowed, with surrounding
  whitespace. Any other value is refused with `invalid_value` for `memory`, among them `0`, `64GiB`, `64.0`, `+64` and
  `65537`. **A figure outside the range is `invalid_value` too, never `out_of_range`**, which stays the TTL's.
- **Normalized to:** the number, with no leading zeros. The lease carries it as `memory_gib`, a JSON number.
- **Default:** none, and the lease then has its size's own minimum and no `memory_gib`, or with a plan what the plan asks.
- **`--memory` MUST NOT be given with `--class`** ([Command lines](#command-lines); D217 M5): each asks for the lease's
  memory. It goes with every other flag, on every platform.
- **When it is met at once, waits, or is refused with `no_capacity`** is
  [A host's life follows its leases](#a-hosts-life-follows-its-leases)'s, as for a size.
- **It changes nothing else the lease gets**: not its size, a plan's among them, and not its TTL.

### Disk

**From v1.16 (#0606), `--disk` asks for a disk beside the host's own, by a name and a size** (D217 K1, K2; D219 N1, N2):
`<name>:<GiB>`. It MAY be given up to four times, once for each disk. **From v1.17 a disk has a size alone, with no speed
to ask for** (#0625; D230 X2, X3).
- **The lease is `ready` only once each disk is on its host** (#0609; D217 K3), mounted at `/data/<name>`, or there as
  `<letter>:` on Windows, with at least the size asked. So a lease that asks for a disk is always `pending` first, on a
  host that other leases hold too, and a caller SHOULD give `--wait`. A lease that asks for none waits for no disk, but
  for one that is being made as it comes to a host that no lease holds.
- **A disk that is there is used as it is, with what is on it.** One that is not is made, at 3,000 IOPS and 125 MiB/s,
  AWS's lowest for a `gp3` volume. One that is smaller than asked is raised, its GiB alone, and keeps the speed it has
  (D230 X2). **None is ever shrunk, slowed or formatted anew.**
- **Leaving a disk out of `create` does not remove it.** A [release or expiry](#when-data-disks-end)
  can. Asking for the same name after deletion creates an empty disk unless the caller supplies a copy.
- **Two leases that name one disk share it**, at the larger GiB that they ask for.
- **A host has at most four data disks.** [Fast scratch](#fast-scratch) does not count toward the four. A lease that would add a fifth becomes `unsatisfiable`, with `unsupported_disk`
  ([Fields](#fields)), and nothing is made for it. A plan that no size holds is `plan_too_large` alone.
- **AWS allows four changes of a disk in 24 hours, each once the one before is completed** (D217 K6). A lease that needs a
  change AWS will not make yet stays `pending`, and says so ([Why a lease stays pending](#why-a-lease-stays-pending)).
- **Its form:** the name, one `:` and the GiB, and nothing after it. Surrounding whitespace is allowed around the whole
  value, and none inside it. The GiB is ASCII digits alone, leading zeros allowed: a sign, a point or a unit is refused.
- **The platform decides what the name is** (D219 N1), the part of it before the `/`:

  | Platform | The name | GiB |
  |---|---|---|
  | Every platform but a `windows/...` one | A name that says what is on the disk, or which ticket it is for, as in `agentspace-git-repo` or `9876-scratch-storage` | 32 to 512 |
  | Every `windows/...` platform, one that is not supported included | A letter, `D` to `G`, as in `D` | 32 to 16384 |

- **A name** is 3 to 40 letters, digits and single hyphens, with no hyphen first or last, of at least two words with a
  hyphen between them. **At least one word MUST say something.** These say nothing: `data`, `disk`, `disks`, `drive`,
  `drives`, `ebs`, `extra`, `mount`, `new`, `storage`, `vol`, `volume`, `volumes`, `ssd`, a word of digits alone and a
  single letter. So `data-disk`, `disk-2`, `9876-data` and `a-b` are refused, and `disk-images` and `9876-scratch` are
  taken. A letter is refused on a platform that takes names, and a name on one that takes letters.
- **From v1.22 the name `fast-scratch` is reserved**, in any case, on every platform. A caller MUST use
  `--ephemeral-local-nvme` to request the host's own disk (D257 F2).
- **The smallest disk is 32 GiB**, which is agentspace's own limit (D234 P6).
- **There is no speed to give** (D230 X3; D234 P3). Of what comes after the first `:`, any part after the first, set off
  by `,`, whose key is `iops` or `mbps` in any case, trimmed, asks for a speed, whatever its value: the key is the text
  before the part's first `=`, or the whole part when it has none.
- **Any value outside these is refused with `invalid_value` for `disk`, never `out_of_range`**, before anything is made.
  The message is for the first fault in this order: a speed, whatever else is wrong with the value, the form, the name or
  the letter, and the GiB ([Messages](#messages)). A GiB that is no whole number, an empty one included, is refused where
  its range is checked.
- **Normalized to:** whitespace trimmed, a name in lowercase, a letter in uppercase, and the GiB with no leading zeros.
  The lease carries it in `disks`, as `name` and `gib`.
- **Each disk of a lease MUST have its own name**, compared once normalized: one given twice is refused with
  `invalid_value` for `disk`, once every disk has passed its own checks.
- **Default:** none, and the lease then has no `disks`.
- **`--disk` goes with every other flag of `create`**, and changes nothing else that they give the lease.

#### When data disks end

RFC 2119 keywords apply. From the v1.25 install, [`project show`](#agentspace-project-show)
reports `end_with_lease` for new leases. A project registered from that install starts with `true`.
An existing project starts with `false`. Agentspace's keeper MUST wait until that project's keeper
has updated its release commands and confirmed before switching it on. Each lease keeps the terms
it had at creation (D265 H4, H19), with one safeguard. If a new creation, replacement or
release would predate a creation or release already recorded for that host, agentspace
switches the affected record and all the host's live leases to the old terms. It warns on
stderr that the clock went back and the disks stay until a later lease ends.

**With `false`, disks stay until explicitly removed.** With `true`, the following rules apply to
a host with one ready lease. Neither the boot disk nor a project [copy](#agentspace-copy) ends this way.
From v1.26 the [boot disk](using-agentspace.md#the-contract) can spend time as a snapshot on
either set of terms. The next lease restores it automatically. The holder names only data disks
with `--retain-data-dir`.
[Local NVMe](#fast-scratch) loses its contents at every stop regardless of these terms.

| Event | Result on the new terms |
|---|---|
| Explicit release before expiry | Agentspace MUST keep only the disks named with `--retain-data-dir` and delete all others. A plain release keeps none. |
| Expiry | Agentspace MUST delete all data disks, even if a session is open or waiting for an answer. A late release saves nothing. |
| Release after an hour without proof of life | The disks stay until the original `expires_at`. Before then the project MAY release that lease explicitly with names to keep, or take a new lease on the same host to continue work. |

**Deletion is permanent.** There is no confirmation for disk loss, no check for unpushed work
and no automatic backup. The holder MUST renew before expiry if work will continue past it.
A touch leaves the deadline unchanged. The laptop can delay deletion while asleep or while a
check is inconclusive. The project MUST NOT rely on such a delay. Agentspace MUST NOT delete
when in doubt (D265 H5, H14).

**Overlapping leases share one hold.** A lease that reaches `ready` joins if it was created
at or before the latest end on that host. A resize continues the hold. A lease that never reached
`ready` and continues nothing ends no disk. Once no live lease remains and the latest end has
passed, any old terms in the hold protect every disk. Otherwise the names from **all** timely
explicit releases in the hold survive. A later hold starts with no names saved. The
[hold rules](state.md#when-a-hold-ends) cover ties and pending replacements.

**A kept disk on the new terms returns automatically.** While stopped, agentspace puts it away
as a snapshot. The volume stays until AWS confirms a complete snapshot of that stopped disk.
A new lease during that work uses the existing volume without waiting. Otherwise the disk
comes back block for block at its former name, location and size, or larger if requested.
The full size counts against the project's data limit throughout. A snapshot can incur charges
even for blocks whose files were deleted. It is absent from `copy list` and gives no recovery
after deletion. In the v1.25 trial, the first snapshot of 30 GiB took about 30 minutes with
the host off. The first full read after restoration took about five minutes.

### Fast scratch

**The switch `--ephemeral-local-nvme` on `create` or `resize` asks for a machine with its own fast disk** (D257 F2 to F6).
The switch takes no value. It MAY accompany any other flag of `create`, including `--disk`, `--plan`, `--resident`
and `--gpu`. The machine determines the disk's size. The switch leaves the requested vCPUs and memory unchanged.

- **A lease that asks MUST NOT be `ready` until the host confirms the disk is available** at `/data/fast-scratch` on Linux
  or `S:` on Windows. It starts `pending` when the request can be met, even on a host in use. A caller SHOULD give
  `--wait`. A host with the disk can also serve leases that did not ask for it.
- **A stop erases the disk.** This includes an idle stop and a stop to resize the machine. A restart without a stop
  keeps the files. A project MUST keep its repository elsewhere and SHOULD use the disk only for files it can recreate.
- **The lease keeps `"fast_scratch": true` in every state**, including `unsatisfiable`. Without the switch the member
  is absent. Only data disks requested with `--disk` appear in `disks`.

### For

**From v1.20 (#0664), `--for` says which project a lease's host is for, when that is not the lease's own** (D248), as for a
throwaway host, whose project is a name made up for it. The host's name in the console shows it in the place of the lease's
own project, for a person who looks there ([`create`](#agentspace-lease-create)).
- **Accepted and normalized:** as a [project](#project). Any other value is refused with `invalid_value` for `for`, in
  `--project`'s own words.
- **It is not looked up:** the project list need not hold it, and it is never `unknown_project`.
- **Default:** none. The lease then has no `for`, and its host is its own project's.
- **It is not a secret and MUST NOT hold one**, as a [label](#label).

### Label

**From v1.15 (#0586), `--label` says what a lease's host is for: a ticket or a keyword** (D210 Y9). The host's name in
the console shows it, for a person who looks there ([`create`](#agentspace-lease-create)).
- **Accepted, a ticket:** 1 to 6 digits, with or without one `#` before them, with surrounding whitespace.
- **Accepted, a keyword:** 1 to 40 letters, digits, `.`, `_` and `-`, starting with a letter, with surrounding
  whitespace.
- **Accepted from v1.20, a ticket with a word behind it** (#0664; D248): a ticket, `-` and a word, which follows a
  keyword's rule, with surrounding whitespace.
- **Letters and digits are ASCII's alone.** Any other value is refused with `invalid_value` for `label`, among them
  `#`, `# 5`, `##5`, `#abc`, `5a`, `5-`, `5-1`, `5--a`, `-x`, `a b` and seven digits. No value is guessed at.
- **Normalized to:** whitespace trimmed, then:

  | Given | Kept |
  |---|---|
  | `5`, `#5`, `0005`, `000005` | `#0005` |
  | `0553`, `#0553` | `#0553` |
  | `12345` | `#12345` |
  | `0660-win-11`, `#0660-win-11`, `660-win-11` | `#0660-win-11` |
  | `5-A` | `#0005-A` |
  | `Security_Test` | `Security_Test` |

  A ticket is `#` and its number with at least four digits, any leading zero past four dropped. A keyword, and a
  word behind a ticket, is kept as typed, its case included.
- **Default:** none, and the lease then has no `label`.
- **A ticket is read by its form alone.** No board is asked whether it has that card, and `0` is `#0000`.
- **In a shell, a ticket SHOULD be written as digits alone**, as in `--label 0553`: a POSIX shell and PowerShell read an
  unquoted `#0553` as a comment, so the flag is left with no value.
- **A label is not a secret and MUST NOT hold one**: it is printed, stored, and shown in the backend's console.

### TTL

**How long a lease's credential is valid, from the moment it is issued (D24).** It is a duration,
never a clock time.
- **Default:** for `create`, the TTL its plan gives (below), and 8 hours for a `create` with no
  plan, **and from v1.2 24 hours, the range's top, for `create --resident`** (D138 R1, D24;
  architect, 2026-12-05, for v1.2-T04, pin P5). For `renew`, the lease's current `ttl_seconds`, whatever gave it, a resident
  lease's included (pin P7).
- **Range:** at least 1 minute and at most 24 hours, both inclusive. A TTL outside it MUST be
  refused with `out_of_range`, and MUST NOT be clamped to the nearest limit.
- **Accepted, short form:** one or more parts, each a whole number of decimal digits (leading zeros
  allowed) and a unit, largest unit first, each unit at most once. Whitespace is optional between a
  number and its unit, between parts, and around the whole. Examples: `8h`, `90m`, `1h30m`,
  `1h 30m`, `2 hours`, `45 min`, `1d`, `23h59m60s`.

  | Unit | Spellings, in any case unless noted |
  |---|---|
  | Days | `d`, `day`, `days` |
  | Hours | `h`, `hr`, `hrs`, `hour`, `hours` |
  | Minutes | `m` in lowercase only; `min`, `mins`, `minute`, `minutes` in any case |
  | Seconds | `s`, `sec`, `secs`, `second`, `seconds` |

- **Accepted, ISO 8601 form:** `P[nD][T[nH][nM][nS]]` in any case, with at least one part, with at
  least one part after a `T` if there is a `T`, and no whitespace inside. Examples: `PT8H`, `pt90m`,
  `P1D`, `P1DT2H`. In this form `M` in either case is minutes, because it comes after the `T`.
- **Normalized to:** a whole number of seconds, which output carries as `ttl_seconds`.
- **Refused as `invalid_value`, because each is ambiguous or not a duration:**
  - A bare number, such as `8`, `28800` or `0`, whose unit is unknown.
  - An uppercase `M` in the short form, which could mean months or minutes, with or without
    whitespace before it (`8M`, `8 M`).
  - Weeks, months and years, in either form.
  - A fraction, such as `1.5h`, which would have to be rounded; `1h30m` says it exactly.
  - A sign, a negative number, a unit given twice, units out of order, an empty or all-whitespace
    value, or anything else.
- **Refused as `out_of_range`:** a well-formed TTL below 60 seconds or above 86400 seconds,
  including a zero with a unit, such as `0m` or `PT0S`. The limits are checked after
  normalization, so `1440m` and `P1D` are both allowed and `24h1s` is not. A well-formed TTL too
  large to compute, such as `99999999999999999999h`, is also `out_of_range`, and MUST NOT be
  `internal`. A TTL has no length limit of its own.

**The TTL a plan gives** (D85; from v2). For a `create` with a plan, from `--plan` or from
`--epic`, and no `--ttl`:
- **The turn is the lease's** ([Plan](#plan); D84): the one `--turn` names, or the plan's busiest
  turn, the first such turn in the plan's order on a tie.
- **When that turn has `budget_minutes`, the TTL is the budget times agentspace's TTL factor,
  rounded up to the whole minute.** It is that whole number of minutes, in seconds, and the lease's
  `ttl_seconds` carries it.
- **When that turn has none, the TTL is the default, 8 hours**, as for a `create` with no plan
  (D24), whatever budgets the plan's other turns have.
- **`--ttl` wins over both** (D85): a `create` with a plan and `--ttl` gets the TTL `--ttl` gives,
  checked as any `--ttl` is, and the budget changes nothing.
- **It is a TTL like any other:** the lease's certificate is issued for it, `expires_at` is the
  issue time plus it ([Times](#times)), a `renew` without `--ttl` uses it again, as the lease's
  `ttl_seconds`, without reading the plan or the board again
  ([`renew`](#agentspace-lease-renew); architect, 2026-11-25, for v0.11-T01, pin P20), and a
  lease that is `unsatisfiable`, `plan_too_large` among them, carries it as the TTL asked for
  ([Fields](#fields)).
- **Every TTL a plan gives MUST be within the range above, and a plan lease MUST NOT be refused
  with `out_of_range` for a TTL it was not given** (D85). The budget's bound and the factor are
  chosen together so that it is: at today's factor, 960 minutes gives 1440 minutes, 24 hours, the
  range's top, and 1 minute gives 2. So the TTL a plan gives is never clamped, and no plan has an
  `out_of_range` case.
- **The factor is agentspace's, not this contract's**, as the per-agent footprint is
  ([Plan](#plan); D73, D76, D85), and MAY change without a new contract version
  ([Versioning](#versioning)). A new factor changes which TTL a plan gets, never what a field
  means. **A caller MUST read the TTL from the lease**, `ttl_seconds` and `expires_at`, and MUST
  NOT work it out from the budget.
- **Today's factor, for information: 1.5**, so the TTL is the budget and half again (D85), in
  seconds `ceil(budget_minutes * 3 / 2) * 60` (architect, 2026-11-25, for v0.11-T01, pin P10):

  | `budget_minutes` | TTL | `ttl_seconds` |
  |---|---|---|
  | 1 | 2 minutes | 120 |
  | 45 | 68 minutes, since 67.5 is rounded up | 4080 |
  | 120 | 3 hours | 10800 |
  | 180 | 4 hours 30 minutes | 16200 |
  | 210 | 5 hours 15 minutes | 18900 |
  | 960 | 24 hours, the range's top | 86400 |

  So a `create --plan` of v0.11's own plan, [plans/v0.11.json](plans/v0.11.json), with no
  `--turn`, is for its busiest turn, `T02`, of 11 agents at once and a budget of 210 minutes
  (D89), and gets size `l` and a TTL of 18900 seconds; with `--turn T01`, 9 agents and 180 minutes
  give size `l` and 16200 seconds.

### State filter

**Used by `list --state`.**
- **Accepted:** one of the five [state names](#states), in any case, with surrounding whitespace.
  On the command line, `--state` MAY be repeated and each value MAY be a comma-separated list, as in
  `--state ready,pending`; whitespace around each name is trimmed. In a request document, `state`
  is one state name or a non-empty array of them, never a comma-separated list, and `null` means
  not given, as for every optional member ([Schemas](#schemas)).
- **Refused as `invalid_value`:** any other name, and an empty name, as in `ready,`,
  `ready,,pending` or `--state " "`. The message then quotes the empty name as `''`.
  `--state ""` is different: an empty value, which is a `usage` error
  ([Command lines](#command-lines)).
- **Normalized to:** the set of lowercase state names, with duplicates dropped.

### Repository

**From v1.13, `project create` alone takes it:** a project's one GitHub repository (D181 G3).
- **Accepted:** `<owner>/<name>`, with surrounding whitespace. The owner is 1 to 39 letters, digits
  and `-`, starting and ending with a letter or digit; the name is 1 to 100 letters, digits, `.`, `_`
  and `-`, and neither `.` nor `..`.
- **Normalized to:** whitespace trimmed, and nothing else. Its case is kept as given, and two
  repositories, or two owners, are the same when they differ only in ASCII case, as on GitHub.
- **Default:** the project's name, under the one owner that every repository already on the project
  list has ([`project create`](#agentspace-project-create)).
- **Nothing asks GitHub whether it exists.** A wrong one is found when its token is made.

## Profiles

**A profile is the software a lease's host promises, by name (D4).** The [platform](#platform) says
the operating system and architecture; the profile says everything an agent's tools depend on
beyond that, its libc first.

**Every Linux profile MUST state its libc family, which is one of `glibc`, `musl` or `none`** (D4).
- **`glibc` and `musl` carry a minimum version:** the oldest that every host serving the profile
  MUST have. A host MAY have a newer one.
- **`none` is a host or image with no libc at all,** such as a `scratch` container that runs a
  CGO-disabled Go binary, and carries no version. It promises nothing that needs a libc.
- **The platform alone never says the libc.** An agent that ships a Rust `-gnu` binary, Node's
  `linux-arm64` or `linux-x64` build, or a `manylinux` wheel learns from the profile whether it
  will run.
- **A musl host, such as Alpine, or a `none` host would be a profile of its own**, unsatisfiable
  until a driver supports it (D5). No v3 profile has either.

**Every Windows profile MUST state its C runtime as `ucrt`, Windows' Universal C Runtime, with a
minimum Windows build in place of a libc version** (D97), since Windows has no libc. A host MAY
have a newer build. `glibc`, `musl` and `none` stay the families of every Linux profile, and
`ucrt` is never a Linux profile's.

**A profile's family is in no output**, so stating one changes no schema (D97). **Each profile
promises its line on the platforms the [Profile](#profile) table gives it, and on no other**: a
lease that pairs a profile with another supported platform is `unsatisfiable` with
`unsupported_profile` (D93), and one on a platform agentspace does not support is answered as
[Profile](#profile) says.

### agent-linux

**The Linux profile v3 supports, with no version, on `linux/arm64` and `linux/amd64` alike**
(D93, D94). Every host that serves a lease with profile `agent-linux`, on either platform, MUST
meet this promise, which is the same on both architectures: no line of it depends on the
architecture. Until agentspace's v0.12 release (#0051) it was the one profile v2 supported, on
`linux/arm64` alone.

| Promise | `agent-linux` |
|---|---|
| Libc family | `glibc` |
| Libc minimum version | 2.43 |
| Distro | Ubuntu 26.04 LTS, patched to the latest packages of that release each time the host starts |
| Node | The newest Node.js LTS release, as the default, brought up to date at each start, best effort: a failed update keeps the previous one. `fnm` is installed, and switches to a project's `.node-version` |
| `uv` | The latest release, brought up to date at each start, best effort: a failed update keeps the previous one |
| Claude Code | The native install, which updates itself |
| Codex | The latest release, brought up to date at each start, best effort: a failed update keeps the previous one |
| `gh` | The GitHub CLI, from GitHub's own package repository, patched with the distro |

- **Why 2.43:** Ubuntu 26.04 LTS ships glibc 2.43 and keeps its upstream version fixed for the
  release's whole life, so the start-time patch changes only the Ubuntu revision; a host with an
  older glibc would be a new profile version, never `agent-linux`.
- **The tools are promised on the `PATH` of an interactive login shell of `ssh.user`.** Whether a
  command run without one, as in `ssh <host_alias> node --version`, finds them is an
  [open question](#open-questions).
- **Nothing else is promised.** Anything else a host has, such as another language runtime, MAY
  change or go without a new contract version.
- **A versioned profile, `agent-linux@<n>`, will state its own promise** in this section when one
  exists, and MAY differ from this one in any line.

Note on where this came from: the box's own setup, `box/bootstrap.sh` and the start-time patch in
`box/system/`. On 2026-11-18 the box reported `ldd (Ubuntu GLIBC 2.43-2ubuntu2.7) 2.43`, Ubuntu
26.04.1 LTS on `aarch64`, Node v26.13.1, uv 0.13.9, Claude Code 2.1.326, codex-cli 0.170.0 and gh
2.105.0. Those versions are an observation, not the promise. On `linux/amd64` the same setup runs
(D94), and its live check (D100) shows the promise there.

### agent-windows

**The Windows profile v3 supports, with no version, on `windows/amd64` alone, from agentspace's
v0.12 release (#0051)** (D93, D97). Every host that serves a lease with profile `agent-windows`
MUST meet this promise, word for word as D97 gives it, except that the image a host is made from
is left out, since it names a backend and that is the driver's (D1):

| Promise | `agent-windows` |
|---|---|
| C runtime | `ucrt`, Windows Server 2025's build or newer |
| Operating system | Windows Server 2025 Datacenter, Desktop Experience, patched at each start |
| Git | Git for Windows, Git Bash included, which Claude Code needs on Windows |
| PowerShell | PowerShell 7, beside Windows PowerShell 5.1 |
| Node | The newest LTS, updated at each start, best effort, as `agent-linux`'s |
| `uv` | The latest release, updated at each start, best effort |
| Claude Code | The native install, which updates itself |
| `gh` | The GitHub CLI |

- **Codex is not promised** (D97), where `agent-linux` promises it.
- **This promise names no SSH login shell** (architect, 2026-11-26, for v0.12-T01, pin P27), and
  PowerShell 7 is on `agent`'s `PATH`, whichever shell it is (D97). The
  shell is chosen later, by D100's spike, and recorded in the Windows spec, which
  [docs/operator.md](operator.md) gains in v0.12's second turn, T02 (D97, D101). The contract never
  promised a POSIX shell, and a lease on `windows/amd64` is reached as any lease is,
  `ssh <host_alias>`, as `ssh.user` (D93).
- **A profile's C runtime family is in no output** (architect, 2026-11-26, for v0.12-T01, pin
  P27): `ucrt` is stated here, and never printed.
- **`ssh.user` is `agent`** ([Fields](#fields); D95).
- **Nothing else is promised**, as for `agent-linux`: anything else a host has MAY change or go
  without a new contract version.
- **A versioned profile, `agent-windows@<n>`, will state its own promise** in this section when
  one exists, and MAY differ from this one in any line.

## Commands

**The commands, from the top level down.** Each section's help block is exactly what `--help`
prints at that level, to stdout with exit 0. An implementation MUST print it byte for byte, with a
line feed after every line, and a change to either MUST change both.
D261 G14 replaces the earlier wording of every block. The version notes below record the
wording at each change. The blocks themselves give the current text.

**Each command's errors are listed with it.** Every command can also fail with `usage` for the
reasons in [Command lines](#command-lines), and each lease command with `internal` when its lease records cannot be
read, or, for `create`, `renew`, `release` and `touch`, cannot be written or are busy for 30
seconds ([Messages](#messages)).

### agentspace

```
agentspace [--help]
agentspace <command> ...
```

**The top level.** In v3, `lease` was the only command until v1.13, which adds `project`; any other is
`usage`. A later version MAY add operator commands, which are outside this contract.

| Flag | Meaning |
|---|---|
| `-h`, `--help` | Print the help below and exit 0. |

**Help:**

```
Usage: agentspace <command> [<subcommand>] [<args>] [--help]

Lease a host for a project, work over SSH and give the lease back.
RFC 2119 keywords apply.

Commands
  guide [windows|codex]  Read the installed guide or a page. No checkout needed
  project                Register a project or inspect its limits and usage
  lease                  Take, inspect, extend, resize or release a lease
  copy                   Make, list or delete copies of data disks
  ssh                    Run a command from one project host on another
  -h, --help             Print help at any level and exit

Examples
  agentspace guide
  agentspace guide windows
  agentspace project show demo
  agentspace lease create --help

Answers
  Help and the guide print text. SSH carries the remote streams and exit code.
  Other commands print JSON on stdout on success and an error on stderr on
  failure. Exit 2 means bad usage. Each command's help gives its other exits.

On a host
  The laptop runs requests for this project alone. A host supplies its own
  project when omitted. Another project is refused. The --asked-by prefix
  is reserved for the laptop's relay. Use project show to read limits here.
  Only the laptop can register projects, set limits or read board plans.
  Each host gets up to 60 requests a minute and 16 at once. The request line
  can take 64 KiB including its newline, apart from plan data and SSH input.
  Exit 69 means the request did not run. A host waits up to 10 seconds for
  the first response. A caller SHOULD retry in a minute.
  Exit 75 means the reply was lost and the command may have run. Before
  repeating a change the caller MUST check what happened, for example with
  agentspace lease list --all or agentspace copy list.
```

### agentspace lease

```
agentspace lease [--help]
agentspace lease <subcommand> ...
```

**The lease commands.** The subcommands are `create`, `get`, `renew`, `touch`, `release` and
`list`; `touch` is from v1.05 ([`touch`](#agentspace-lease-touch)).

| Flag | Meaning |
|---|---|
| `-h`, `--help` | Print the help below and exit 0. |

**Help:**

```
Usage: agentspace lease <subcommand> [<args>] [--help]

Manage one agent's time on a named host. RFC 2119 keywords apply.

Subcommands
  create      Request a lease, optionally waiting for the host
  get         Check the state and read any reason for a wait
  list        Find live leases or use --all for the full history
  renew       Give a ready lease a new expiry and certificate
  touch       Record proof of life without changing the expiry
  resize      Replace the only live lease on a host
  release     Give back a lease and remove its local credentials
  -h, --help  Print this help and exit

Examples
  agentspace lease create --help
  agentspace lease list --project demo --state pending,ready
  agentspace lease get <id> --wait

Answers
  0  One JSON document on stdout. Only ready permits a connection.
  1  Internal failure or sign_in_expired
  2  Usage error or invalid value
  3  Unknown lease or project, forbidden request or resize over a limit
  4  Wrong state or cannot_resize
  Errors go to stderr. For lost replies from a host see agentspace --help.

If sign_in_expired appears, the session MUST give Terry the message and MUST NOT
retry until he confirms he has signed in. The message says what happened
to the lease. If it could not be released, the session MUST first release it
with the command given, or a second request could leave two leases.
```

**One part of this help changed in v1.13** (#0515; architect, 2026-12-23, for v1.13-T01, pin N5), within
contract v3: exit code 3's line, which until v1.13 was `  3  No lease has that ID`. **The `lease` help
MUST be printed exactly as above**, and no other help changed for this story.

### agentspace lease create

```
agentspace lease create --project <name> --host <name>
                        [--platform <os/arch>] [--profile <name>]
                        [--size <size> | --plan <file> | --board <id> --epic <ticket>]
                        [--gpu <model> | --class <class>] [--turn <name>]
                        [--memory <GiB>] [--disk <name>:<GiB>]... [--ephemeral-local-nvme]
                        [--for <project>] [--label <text>]
                        [--ttl <duration>] [--resident] [--wait]
                        [--yes | --force] [--quiet]
```

**Requests a lease for one agent of a project, and prints it.** The lease's state is `ready`,
`pending` or `unsatisfiable`, and a caller MUST check it before connecting:
- **`ready`:** `ssh.host_alias` is usable from the caller's OpenSSH configuration, and
  `expires_at` is the issue time plus the TTL ([The credential](#the-credential)).
- **`pending`:** call `get` until it is `ready` or `unsatisfiable`, or give `--wait`. From
  agentspace's v0.07 release (#0047), a `create` MAY answer it for a project whose compute is still
  being made, from v0.09 (#0049) for one whose compute is being changed to the lease's size,
  from v1.05 (#0434) for a project's first live lease on compute that exists, while the compute is
  started, and from v1.15 (#0545) for a lease that asks for a GPU on compute in use, while that is set up
  ([States](#states), [Size](#size); D153 F1, D206 N3).
- **`unsatisfiable`:** `reasons` says which values cannot be met. Nothing was issued, and the lease
  needs no `release`.

**An unsatisfiable lease is a successful `create` (exit 0)**, because the lease was recorded and
`get` returns it. A caller that only checks the exit code will miss it, which is why the state MUST
be checked.

**A platform, profile or size that cannot be met is never swapped for another (D5).** If any one of
them cannot be met, the lease is `unsatisfiable`, whatever the others are. Whether a request can be
met is decided before anything is issued. A lease that larger compute serves is met, not swapped,
and its `size` stays the size asked for ([Size](#size), D66). **A plan whose lease's turn, the one `--turn`
names or else the busiest, no size holds is never given the largest size a plan takes instead:** its lease is
`unsatisfiable` with `plan_too_large`, as below (D75, D84).

| Flag | Type | Default | Notes |
|---|---|---|---|
| `--project <name>` | [Project](#project) | None; required | The project the agent works on. |
| `--host <name>` | [Host](#host) | Required | The hostname in this project. |
| `--platform <os/arch>` | [Platform](#platform) | `linux/arm64` | `linux/arm64`, `linux/amd64` and `windows/amd64` are supported, from v0.12 (#0051; D93). Before v0.12, `linux/arm64` alone was. From v1.20, left out, it needs a yes ([Output](#output); D249 W6). |
| `--profile <name>` | [Profile](#profile) | The platform's default profile: `agent-linux` on `linux/arm64` and `linux/amd64`, `agent-windows` on `windows/amd64`, and `agent-linux` on any other platform | `agent-linux` on `linux/arm64` and `linux/amd64`, and `agent-windows` on `windows/amd64`, each with no version, are supported, from v0.12 (#0051; D93, D97). Before v0.12, `agent-linux` alone was. |
| `--plan <file>` | [Plan](#plan) | None | A file holding a plan; the lease gets the size its turn needs, the turn `--turn` names or else the plan's busiest, as below. Not with `--size`, `--board` or `--epic`. From v0.10 (#0050; D75). |
| `--board <id>` | [Board](#board) | None | The localswim board that holds the epic. With `--epic`, and not with `--plan` or `--size`. From v0.11 (#0052; D86). |
| `--epic <ticket>` | [Epic](#epic) | None | The epic's ticket number on that board; the lease's plan is the epic's ([The plan block](#the-plan-block)). With `--board`, and not with `--plan` or `--size`. From v0.11 (#0052; D83, D86). |
| `--turn <name>` | [Turn](#turn) | The plan's busiest turn | The turn of the plan the lease is for. Only with `--plan` or `--epic`. From v0.11 (#0052; D84). |
| `--size <size>` | [Size](#size) | From v1.20 the smallest, without a plan: `xs`, or `l` on `windows/amd64` (`xl` with `--resident`), `xl` with `--gpu` and `2xl` with `--class c` (#0685; D249 W3). Left out, it needs a yes ([Output](#output)) | `s`, `m`, `l` and `xl` are supported in v3, as from v0.09 (#0049), `2xl` from v1.13 (#0518; D193), `4xl` from v1.15 (#0575; D206 G4d), and `xs` on `linux/arm64` and `linux/amd64`, from v1.0 (#0053; D131). From v1.20 `windows/amd64` supports `l`, `xl`, `2xl` and `4xl` alone (#0685; D249 W1). Not with `--plan`, `--board` or `--epic`; with `--resident`, only `xs` or `m` (architect, 2026-12-05, for v1.2-T04, pins P3 and P4). |
| `--gpu <model>` | [GPU](#gpu) | None | `l4` or `l40s`, met on `windows/amd64` at `xl`, `2xl` and `4xl`. Not with `--plan`, `--board`, `--epic` or `--resident`. From v1.15 (#0544; D206 G1). |
| `--class <class>` | [Class](#class) | None, met by the size's own minimum | `c`, `m` or `r`, met on `windows/amd64`, `c` at `2xl` and `4xl` and `m` and `r` at `l`, `xl`, `2xl` and `4xl`. Not with `--gpu`, `--plan`, `--board`, `--epic` or `--resident`. From v1.15 (#0574; D206 G4c), `r` from #0594 (D206 G4f). |
| `--memory <GiB>` | [Memory](#memory) | None, met by the size's own memory, or with a plan what the plan asks | From 1 to 65536 GiB. Not with `--class`. From v1.16 (#0606, #0608; D217 M2, M5). At most 16 GiB at `xs` and `s`, then 32, 64, 128, 256 and 512, or a GPU's own; more is `unsatisfiable`. |
| `--disk <name>:<GiB>` | [Disk](#disk) | None | A disk for the lease, by a name, or on Windows by a letter, as in `agentspace-git-repo:128` or `D:128`. MAY be given up to four times, once for each disk. With any other flag. From v1.16 (#0606, #0609; D217 K1, D219 N1); a size alone from v1.17 (#0625; D230 X3). |
| `--ephemeral-local-nvme` | A switch with no value | None | Ask for [fast scratch](#fast-scratch) on the host. The disk is empty at every start of the host (D257 F2). |
| `--for <project>` | [For](#for) | None, and the host is the lease's own project's | The project the lease's host is for, as in `agentspace` for a throwaway host of its. With any other flag. From v1.20 (#0664; D248). |
| `--label <text>` | [Label](#label) | None | What the lease's host is for: a ticket, as in `0553`, from v1.20 also with a word behind it, as in `0553-tests` (#0664; D248), or a keyword, as in `security_test`. With any other flag. From v1.15 (#0586; D210 Y9). |
| `--ttl <duration>` | [TTL](#ttl) | `8h`, or with a plan the TTL its turn gives, or `24h` with `--resident` ([TTL](#ttl)) | From 1 minute to 24 hours. |
| `--resident` | A switch; takes no value | Not resident | Makes a resident lease: `"resident": true`, size `xs` or `m`, `xs` by default, or from v1.15 `xl` on `windows/amd64`, where no `--size` is to be given (D206 G4b), and a TTL of 24 hours by default. Not with `--plan`, `--board`, `--epic` or, from v1.15, `--gpu` or `--class`, nor with a `--size` other than `xs` or `m`. From v1.2 (#0331; D138 R1 to R3, D139 E2; architect, 2026-12-05, for v1.2-T04, pins P1 to P5). |
| `--wait` | A switch; takes no value | No wait | While the lease is `pending`, poll it as `get` does, up to 30 minutes, then print it as it stands. From v1.05 (#0434; D153 F2, D156 T5). |
| `-y`, `--yes`, `-f`, `--force` | Switches; take no value | No yes | Take the request as `create` reads it, and ask nothing ([Output](#output)). From v1.20 (#0685; D249 W5, W8). |
| `-q`, `--quiet` | A switch; takes no value | Not quiet | Leave out the line that says how the request was read ([Output](#output)). It is no yes. From v1.20 (#0685; D249 W9). |
| `-h`, `--help` | | | Print the help below and exit 0. |

**The flags stand in this table in the order their values are checked**: project, host, platform,
profile, plan, board, epic, turn, size, from v1.15 GPU and class, from v1.16 memory and each disk in line order, from
v1.20 for, from v1.15 label, and TTL (architect, 2026-11-24, for v0.10-T01,
pin P13; architect, 2026-11-25, for v0.11-T01, pin P20; D206 G1, G4c; D217; D248; D210 Y9). That no disk is given twice is
checked once every disk has passed its own checks, and before `--for`. A plan's file is read and checked in `plan`'s
place, as in v1, and the board is read, and `--turn` is matched against the plan, only once every value of the table
has passed its own checks ([Exit codes and errors](#exit-codes-and-errors)). `--size` is never
given with `--plan`, `--board` or `--epic`, nor `--plan` with either of the other two
([Command lines](#command-lines)). `--resident` has no value to check; whether it goes with the
line's other flags is a `usage` question, settled before any value is checked. `--wait` has no value
to check either, and goes with every other flag, as `--yes`, `--force`, `--quiet` and `--ephemeral-local-nvme` do.

**From v1.15 a `create` whose lease is `ready` also names the lease's host in the EC2 console** (#0585; D210 Y4),
for a person who looks there: [operator.md, The host's name in the EC2
console](operator.md#the-hosts-name-in-the-ec2-console) gives the name and the one call.
- **It is made once the lease is recorded and the lease state lock is let go**, so no other command waits for it, and it
  is ended after 10 seconds. A `create` therefore MAY take up to 10 seconds longer to print its lease.
- **A call that fails fails nothing**: the lease stays `ready`, the document and the exit code are the same, and one
  warning line goes to stderr ([Messages](#messages)). The call is not tried again.
- **No other command makes it**: no `create` that is `pending` or `unsatisfiable`, whose host is named by the run that
  places the lease, and no `renew`, `touch`, `get` or `release`.
- **The name MUST NOT be used to reach a host or to find one.** Two hosts MAY have the same one, and a caller connects
  through `ssh.host_alias`.
- **It ends in the lease's label, when the lease was given one** (#0586; D210 Y9), as in
  `agentspace - project: swimcoach - Linux/arm64 - #0553`, and otherwise in the label of the newest other `ready` lease on
  that host that has one, or in the host's number.
- **It names the project the lease says the host is for, when it says one** (from v1.20, #0664; D248), as in
  `agentspace - project: agentspace - Win/amd64 - #0660-win-11` for the host of a project `v0660-win-11`, and otherwise the
  one that the newest other `ready` lease on that host says, or the host's own project.
- **While no lease on a host is `ready`, a `pending` one's `for` and label name it** (from v1.20, #0664; D248), so a new host
  has its name from the first.

**`--wait` waits for a `pending` answer** (D153 F2; from v1.05, #0434):
- **It is a switch, and takes no value** ([Command lines](#command-lines)). It changes nothing
  `create` does before it prints: the same checks, errors, record and placing, with the same exit
  codes.
- **When the answer is `pending`, `create` then polls the new lease exactly as
  [`get --wait`](#agentspace-lease-get) does**, but for a sign-in that expires, below, and prints the lease as the last poll read it.
  When the answer is `ready` or `unsatisfiable`, or `create` fails, it prints that at once, as it
  would without `--wait`.
- **The bound counts from the command's start**: 30 minutes, or the seconds that
  [`AGENTSPACE_WAIT_SECONDS`](#environment) gives in a check. **The wait MUST NOT end before its
  bound** (D156 T12), but in the two cases below: it ends at the first poll once more than the bound has passed, so it MAY
  end up to a second and a poll after the bound, never before it.
- **From v1.12 the sign-in is checked again during the wait** ([The sign-in check](#the-sign-in-check)).
  When it has expired, `create` releases the lease it made and fails with `sign_in_expired`, where
  `get --wait` leaves its lease as it is. A check takes up to 20 seconds, so a wait MAY end that much
  later still after its bound. From v1.25, if the lease reached `ready`, that automatic release
  leaves data disks until `expires_at`, like an [idle release](#when-data-disks-end).
- **The wait ends before its bound in two cases alone**, exactly as [`get --wait`](#agentspace-lease-get)
  does, with the lease printed `pending`, exit 0, and one warning line
  ([Why a lease stays pending](#why-a-lease-stays-pending)): from v1.13, when it finds that the last try at
  setting up the lease's host ended because AWS refused a command (D195 R4), or from v1.16 the host's stack
  (D215 R2) or, for now, a change of one of the lease's own disks (#0609), or from v1.20 because the region for
  new hosts has no network or the host's stack is stuck (D252 A4, A7), from v1.25 when the boot disk is full (D265 H24), and from v1.14, when two polls in
  a row find the same one of the three things that only a person can put right (D197 W3). **The lease is
  not released**, and a later `get` still carries on placing it.
  **After such a try no new one starts until 5 minutes after it began**, so a `--wait` asked within them ends at
  once on what it left, even when its cause has been put right by then. The caller asks again once they have
  passed.
- **The polls MUST NOT take the lease state lock**: `create` lets the lock go once the lease is
  recorded and placed, before its first poll ([Concurrency and atomicity](#concurrency-and-atomicity)).
- **A lease still `pending` at the bound is printed `pending`, with exit 0**, as any `pending`
  answer is. It is not an error, and the lease goes on being placed; the caller MAY poll it again
  with `get`, or release it.

**`--resident` makes a resident lease** (D138 R1 to R3, D139 E2; architect, 2026-12-05, for v1.2-T04, pins P1 to P7):
a long-lived lease, such as the architect's own between turns. **From v1.05 it is no exception to
proof of life** (D153 F10): it is released like any other live lease of a host that has had no
proof of life for an hour ([A host's life follows its leases](#a-hosts-life-follows-its-leases)).
- **It is a switch, and takes no value** ([Command lines](#command-lines)).
- **Its size is `xs` by default, and MAY be `m`**, given with `--size` in any of a size's accepted
  spellings. **On `windows/amd64` it is `xl`, from v1.15, and `--size` SHOULD NOT be given** (D206 G4b;
  [Size](#size)). **`--resident` with any other `--size`**, a value that is no size included, **or with
  `--plan`, `--board` or `--epic`, is a `usage` error with `field` `resident`**, in either order,
  since a resident lease has no plan ([Command lines](#command-lines)). From v1.15 so is `--resident` with
  `--gpu`, since a resident lease has no GPU (D206 G1), and with `--class` (D206 G4c).
- **Its TTL is 24 hours by default**, the range's top (D24), and `--ttl` applies within the range
  as for any lease ([TTL](#ttl)).
- **`--platform`, `--profile` and `--ttl` apply as they do without it.** It is placed exactly as a
  `create --size` lease of its size would be, with the same states and reasons: the driver is
  never told it is resident.
- **Its document and its record carry `"resident": true`**, in every state, and a lease made
  without it carries no `resident` member ([Fields](#fields);
  [docs/state.md](state.md#what-a-resident-lease-adds)).

**`--gpu <model>` asks for a GPU** (from v1.15, #0544; D206 G1 to G3):
- **[GPU](#gpu) says which models, platforms and sizes are met**, and what each other request is
  answered.
- **Its document and its record carry `gpu`**, in every state ([Fields](#fields);
  [docs/state.md](state.md#what-a-gpu-lease-adds)).
- **`--platform`, `--profile`, `--size`, `--ttl` and `--wait` apply as they do without it**, with the same
  defaults but the size's, which is `xl` (D206 G4b), so a GPU lease MUST name `--platform windows/amd64` to be met.

**`--class <class>` asks for a class** (from v1.15, #0574; D206 G4c), by the same rules: [Class](#class) says what
is met, the document and the record carry `class` ([docs/state.md](state.md#what-a-class-lease-adds)), and a
class lease MUST name `--platform windows/amd64` to be met. The size's default is `2xl` for class `c`, and
for classes `m` and `r` what it is without `--class`, `l` on `windows/amd64`.

**`--memory <GiB>` asks for memory, and `--disk` for a disk** (from v1.16, #0606; D217, D219): [Memory](#memory) and
[Disk](#disk) say which values are taken and how each is kept.
- **Memory is served from #0608**, by the rules a size is ([Memory](#memory)).
- **A lease that asks for a disk is `pending` until the disk is on its host** (#0609; [Disk](#disk)).
- **A plan that no size holds is still `plan_too_large` alone** (D81), and its lease keeps `memory_gib` and `disks`.
- **The document and the record carry `memory_gib` and `disks`** in every state ([Fields](#fields);
  [docs/state.md](state.md#what-a-leases-memory-and-disks-add)).
- **Every other flag applies as it does without them**, with the same defaults.

**`--for <project>` says which project the lease's host is for** (from v1.20, #0664; D248): [For](#for) says which values are
taken. The three rules of `--label` below hold for it, with `for` for `label`
([docs/state.md](state.md#what-for-adds)). A throwaway host's lease SHOULD give both.

**`--label <text>` says what the lease's host is for** (from v1.15, #0586; D210 Y9): [Label](#label) says which values
are taken and how each is kept.
- **It goes with every other flag**, and changes nothing that they give the lease.
- **The document and the record carry `label`** in every state, `pending` and `unsatisfiable` included
  ([Fields](#fields); [docs/state.md](state.md#what-a-label-adds)).
- **The host's name in the console shows it once the lease is `ready`**, above, whether `create` placed the lease or a
  run did later.

**`--plan <file>` sizes the lease for a plan** (D74, D75):
- **The file is read as one UTF-8 JSON document**, a plan as [Plan](#plan) defines it, which also
  gives the path's rules, the file's bounds and its byte order mark. It is read and parsed when
  the values are checked ([Command lines](#command-lines), "Which error is reported", rule 5),
  before `create` waits for any other command
  ([Concurrency and atomicity](#concurrency-and-atomicity); architect, 2026-11-24, for v0.10-T01,
  pin P28), and is never written.
- **Standard input is still never read** ([The program](#the-program)): `--plan -` names a file
  called `-`.
- **`--plan` with `--size` is a `usage` error, with `field` `plan`, in either order**, since the
  plan picks the size (D75; architect, 2026-11-24, for v0.10-T01, pin P6).
  [Command lines](#command-lines) says where it ranks among usage errors.
- **`--platform`, `--profile` and `--ttl` apply as they do without it**, with the same defaults
  (D75), except that from v2 the TTL's default is the one the plan's turn gives ([TTL](#ttl); D85).
- **A file that cannot be read, or that does not hold a plan as [Plan](#plan) defines it, is
  refused with `invalid_value` for `plan`** ([Plan](#plan) gives each message), and no lease is
  recorded.

**`--board <id> --epic <ticket>` sizes the lease for the plan an epic carries** (D83, D86):
- **The two are given together, or neither** ([Command lines](#command-lines)): `--board` is the
  board's ID, and `--epic` the epic card's ticket number on it. Neither is given with `--plan` or
  `--size`, since the epic carries the plan and the plan picks the size.
- **The plan is the one in the epic's `agentspace-plan` block** ([The plan block](#the-plan-block)),
  read from the board as [The board read](#the-board-read) says, which also says what the read
  refuses. A plan read from an epic is checked as a plan file is, and **the same plan gives the
  same lease from either source** (D83): the same size, `sized_for` and TTL.
- **From the plan on, a board lease is made exactly as a `--plan` lease is** (D86, D88): the same
  sizing, the same `plan_too_large`, the same TTL, and the same placing. No driver is given the
  plan, the board or the epic.
- **A board lease prints the plan's own `name` as `sized_for.plan`, never the board's ID or the
  epic's ticket** (D87), and leaves `plan` out of `sized_for` when the plan has no `name`. No
  output prints the board, the ticket or the card's revision ([What is recorded](#what-is-recorded)).

**`--turn <name>` picks the turn the lease is for** (D84; [Turn](#turn)):
- **It needs a plan, from `--plan` or from `--epic`.** Without either it is a `usage` error
  ([Command lines](#command-lines)).
- **The lease is sized for that turn alone**, as if the plan held that turn and no other, and its
  `sized_for.turn` and `sized_for.agents` are that turn's. Without `--turn` the turn is the busiest,
  as in v1.
- **Its TTL is that turn's**, unless `--ttl` is given ([TTL](#ttl)).
- **A `--turn` that names no turn of the plan is refused** with `invalid_value` for `turn`, and no
  lease is recorded.

**The size it picks is the smallest of `s`, `m`, `l` and `xl` that holds the agents at once of
the lease's turn at agentspace's footprint, never below `m` for 3 or more and never `xs`, and on
`windows/amd64` never below `l`** (D75, D84, D131, D249 W3), as [Plan](#plan) says, with today's figure, for information.
- **From there the lease is placed exactly as a `create` with `--size` set to the size picked, and
  the same other flags, would be** (D75): the same states and reasons, `unsupported_size` among
  them for a platform that lacks the size picked, and the same placing on the project's compute
  ([A host's life follows its leases](#a-hosts-life-follows-its-leases)). No driver is given the
  plan ([docs/driver.md](driver.md)). A plan that fits but asks for a platform or profile that
  cannot be met gets `sized_for`, the size picked, and the reasons a `--size` lease would get
  (architect, 2026-11-24, for v0.10-T01, pin P16).
- **From v1.16 it asks for its memory too**, as a `--memory` of the figure [Plan](#plan) gives would, or `--memory`'s own
  when that is larger (D217 M4). So "the same other flags" above includes that `--memory`.
- **The lease's `size` is the size picked, and its `sized_for` says what it was sized for**, in
  every state ([Fields](#fields); D75). A lease made without a plan has no `sized_for`.

**A plan that no size holds is `unsatisfiable`, with `plan_too_large`** (D75, D81, D84): a plan
whose lease's turn has more than 32 agents at once, agentspace's limit for one turn, or more than
`xl` holds at agentspace's footprint (D131). Today `xl` holds 60, so the limit decides.
- **`plan_too_large` is the lease's only reason**, whatever its platform and profile (D81;
  architect, 2026-11-24, for v0.10-T01, pin P16). `create` decides it before any driver is asked
  to place the lease, and that asking is what judges the platform and the profile.
- **Its `size` is `xl`, the largest size a plan takes, and it keeps `sized_for`**, which says why
  (D81, D193). Since
  it is `unsatisfiable`, nothing is issued for it at that size or any other (D5).
- **What `create` still does for it** (architect, 2026-11-24, for v0.10-T01, pin P26): it still
  needs a driver, so with none it fails with `internal` first, as every `create` does
  ([Messages](#messages), "No driver"), and it still records the lease, so a failure to read,
  lock or write the lease records is `internal` as for any `create`. **It makes every check that
  `create` makes before a driver is asked to place a lease, in the same order and with the same
  errors**, among them "`AGENTSPACE_PROXY_COMMAND` not valid text" and "Way to reach the host not
  found" ([Messages](#messages)), so a `plan_too_large` answer still means the install is sound
  (architect, 2026-11-24, for v0.10-T01, pin P32). **It MUST NOT ask any driver to place the
  lease** (pin P26), so it starts no provisioning program ([Environment](#environment)), and does
  nothing a driver's placing does: it needs no CA, and makes no key, credential or alias, and no compute is made,
  changed or started. The lease is kept as every `unsatisfiable` lease is, needs no `release`, and
  its `create` exits 0 ([States](#states)).
- **Why it is refused rather than given `xl`:** a request that cannot be met is never quietly
  given less (D5). A plan whose too-large turn is split into turns that fit is met.

**Request document** (never read by the v3 CLI; see [Schemas](#schemas)):
[`lease-create.input.schema.json`](../schemas/lease-create.input.schema.json), with required `project` and `host`, then the optional members
`platform`, `profile`, `plan`, `board`, `epic`, `turn`, `size`, `ttl`, from
v1.2, `resident`, from v1.15, `gpu`, `class` and `label`, from v1.16, `memory_gib` and `disks`, from v1.20, `for`, and from v1.22, `fast_scratch`.
- **A `platform` that is `null` or absent means `linux/arm64`, and a `profile` that is `null` or
  absent means the platform's default profile** ([Platform](#platform), [Profile](#profile)): from
  agentspace's v0.12 release, `agent-windows` for `windows/amd64` and `agent-linux` for every other
  platform (D93).
- **`plan` is the plan document itself**, as
  [`plan.input.schema.json`](../schemas/plan.input.schema.json) defines it, never a file name: an
  object, or `null` or absent for no plan ([Plan](#plan); architect, 2026-11-24, for v0.10-T01,
  pins P8 and P19).
- **`board` is a string, the board's ID in [Board](#board)'s accepted forms, surrounding
  whitespace allowed, or `null` or absent** (architect, 2026-11-25, for v0.11-T01, pin P6).
- **`epic` is a string, the ticket number in [Epic](#epic)'s accepted forms, or `null` or
  absent, and never a JSON number**, as `ttl` is a string (architect, 2026-11-25, for v0.11-T01, pin P6).
- **`turn` is a string, a turn name in [Turn](#turn)'s exact form, with no surrounding whitespace,
  or `null` or absent** (architect, 2026-11-25, for v0.11-T01, pin P6).
- **`resident`, from v1.2, is `true` for a resident lease, and `false`, `null` or absent for
  another** (architect, 2026-12-05, for v1.2-T04). A request is a document, where a boolean says what a switch's presence
  says on the command line.
- **A `size` that is `null` or absent, with no plan, means the size `create` takes with no `--size`**
  ([Size](#size)): `xs`, or `l` on `windows/amd64`, `xl` there for a resident lease or with a `gpu`, and `2xl` with a `class`
  of `c`.
- **`gpu`, from v1.15, is a string, a model in [GPU](#gpu)'s accepted forms, surrounding whitespace
  allowed, or `null` or absent for no GPU** (D206 G1).
- **`class`, from v1.15, is a string, a class in [Class](#class)'s accepted forms, surrounding whitespace
  allowed, or `null` or absent for none** (D206 G4c).
- **`memory_gib`, from v1.16, is a whole number from 1 to 65536, a JSON number, or `null` or absent for none** (D217 M2).
- **`disks`, from v1.16, is a list of 1 to 4 disks, or `null` or absent for none** (D217 K1, D219 N1). An empty list is
  refused. Each disk is an object with `name` and `gib`, and no other member, so from v1.17 `iops` and `mbps` are refused,
  `null` too (D230 X10). `name` is a name or a letter in [Disk](#disk)'s accepted forms, as the `platform` decides, with
  surrounding whitespace allowed, and `gib` is a JSON number. A name given twice is checked once the request is read, not
  by the schema, which refuses only a Windows letter given twice.
- **From v1.22, `fast_scratch` is a Boolean or `null`.** Only `true` asks for [fast scratch](#fast-scratch).
  A caller MAY omit it or give `false` or `null` to ask for none.
- **`label`, from v1.15, is a string, a ticket or a keyword in [Label](#label)'s accepted forms, surrounding whitespace
  allowed, or `null` or absent for none** (D210 Y9). A JSON number is refused. It goes beside any other member.
- **`for`, from v1.20, is a string, a project name in [Project](#project)'s accepted forms, surrounding whitespace
  allowed, or `null` or absent for none** (D248). It goes beside any other member.
- **The schema refuses each of these, as the command line does**, where "without" and "beside"
  count `null` and absence alike:
  - **A `plan` and a `size` both present and not `null`** (architect, 2026-11-24, for v0.10-T01,
    pin P8).
  - **A `board` without an `epic`, or an `epic` without a `board`** (architect, 2026-11-25, for v0.11-T01, pin P6).
  - **A `board` and `epic` beside a `plan` or a `size`** (architect, 2026-11-25, for v0.11-T01, pin P6).
  - **A `turn` with neither a `plan` nor a `board`** (architect, 2026-11-25, for v0.11-T01, pin P6).
  - **From v1.2, a `resident` of `true` beside a `plan`, a `board` or an `epic`, or beside a `size`
    that is not `xs` or `m`**, in any case and with surrounding whitespace allowed (architect, 2026-12-05, for v1.2-T04).
  - **From v1.15, a `gpu` beside a `plan`, a `board` or an `epic`, or beside a `resident` of `true`** (D206 G1).
  - **From v1.15, a `class` beside a `gpu`, a `plan`, a `board` or an `epic`, or beside a `resident` of `true`**
    (D206 G4c).
  - **From v1.16, a `memory_gib` beside a `class`** (D217 M5).
- **A request's `board` and `epic` name the plan; they never carry it.** A request that holds the
  plan itself gives `plan`, and a request that names an epic gives `board` and `epic`; no request
  member carries a path or a credential.

**Output:** the lease document. **Exit codes:** 0, 1 and 2, and from v1.13, 3.

**Errors:**

| Code | Field | When |
|---|---|---|
| `usage` | `project` | No `--project`, or `--project` with no value, an empty value, or given twice. |
| `usage` | `host` | Missing, empty, repeated or without a value. |
| `usage` | The flag | Any other flag with no value, an empty value, or given twice. |
| `usage` | `plan` | `--plan` with `--size`, in either order (architect, 2026-11-24, for v0.10-T01, pins P6 and P13). |
| `usage` | `board` | `--board` with `--plan` or with `--size`, in either order; `--epic` with `--plan` or with `--size` when `--board` is on the line; and `--epic` without `--board` (architect, 2026-11-25, for v0.11-T01, pin P4). |
| `usage` | `epic` | `--epic` with `--plan` or with `--size`, in either order, when `--board` is not on the line; and `--board` without `--epic` (architect, 2026-11-25, for v0.11-T01, pin P4). |
| `usage` | `turn` | `--turn` without `--plan` or `--epic` (architect, 2026-11-25, for v0.11-T01, pin P4). |
| `usage` | `resident` | From v1.2: `--resident` with a value, given twice, with `--plan`, `--board` or `--epic`, or with a `--size` other than `xs` or `m`, in either order (architect, 2026-12-05, for v1.2-T04, pins P1 to P3), or from v1.15 with `--gpu` or `--class`. |
| `usage` | `gpu` | From v1.15: `--gpu` with `--plan`, `--board` or `--epic`, in either order (D206 G1). |
| `usage` | `class` | From v1.15: `--class` with `--gpu`, `--plan`, `--board` or `--epic`, or from v1.16 with `--memory`, in either order (D206 G4c; D217 M5). |
| `usage` | `disk` | From v1.16: a fifth `--disk` (D217 K1). `--disk` given twice is no error. |
| `usage` | `ephemeral-local-nvme` | Both spellings, a repeat or a value (D265 H27). A repeat or value with the old spelling names `fast-scratch`. |
| `usage` | `platform` or `size` | From v1.20: no `--platform`, or no size, with no yes, where nobody can be asked or the answer was no ([Output](#output); D249 W6). `platform` when both were left out. |
| `usage` | None | An unknown option, any positional argument, or from v1.20 `--yes`, `--force` or `--quiet` with a value or given twice. |
| `invalid_value` | `project`, `host`, `platform`, `profile`, `plan`, `board`, `epic`, `turn`, `size`, `gpu`, `class`, `memory`, `disk`, `for`, `label` or `ttl` | The first bad value, in the order [Exit codes and errors](#exit-codes-and-errors) gives for `create`. For `plan`, a file that cannot be read, or that does not hold a plan as [Plan](#plan) defines it. For `board` and `epic`, a value outside its form, or a board or epic the board read refuses ([Board](#board), [Epic](#epic), [The board read](#the-board-read)). For `turn`, a value outside its form, or one that names no turn of the plan ([Turn](#turn)). For `disk`, a value outside its form or limits, or a disk given twice ([Disk](#disk)). |
| `out_of_range` | `ttl` | A TTL below 1 minute or above 24 hours. |
| `unknown_project` | `project` | From v1.13: the project is not known to agentspace: it is not on the project list and has no host on the lease's platform ([The project check](#the-project-check)). No lease was made. |
| `sign_in_expired` | None | From v1.12: the caller's AWS sign-in has expired or is missing ([The sign-in check](#the-sign-in-check)). No lease was made, or with `--wait`, the lease this command made was released, or could not be, as the message says. |
| `internal` | None | The board could not be read: the receipt or the credential could not be read, or the board did not answer, refused agentspace's credential, or gave an answer that could not be read ([The board read](#the-board-read)). No lease was recorded, and the lease records were not read. |
| `internal` | None | The credential could not be issued, agentspace's CA is not set up, the alias could not be set up, the lease's host could not be looked up or its making could not be started (from v0.07, [docs/driver.md](driver.md#where-it-places-a-lease)), or the lease records could not be read, written or locked. No lease was recorded. What a failed `create` removes, what it MAY keep in the OpenSSH configuration, and what its message MUST name when a removal fails are in [Concurrency and atomicity](#concurrency-and-atomicity). |

A plan whose lease's turn no size holds is not an error: its lease is `unsatisfiable`, and
`create` exits 0.

**Help:**

```
Usage: agentspace lease create [--project <name>] --host <name> [options]

Ask for one agent's lease. A new hostname makes a new host.
RFC 2119 keywords apply.

Examples in Bash
  agentspace lease create --project demo --host architect \
    --platform linux/arm64 --size xl --memory 64 --disk demo-git-repo:32 \
    --disk demo-build-output:128 --label 0123 --ttl 12h --wait
  agentspace lease create --host nightly-build --platform linux/amd64 \
    --plan plan.json --turn T01 --ephemeral-local-nvme --wait
  agentspace lease create --project demo --host windows-build \
    --platform windows/amd64 --size l --disk D:200 --wait
  agentspace lease create --project demo --host gpu-desktop \
    --platform windows/amd64 --size xl --gpu l4 --wait

Before sending
  The caller MUST substitute its own project and check the hostname, for
  example with agentspace project show demo. A typo creates a separate,
  empty host. An accidental lease SHOULD be released at once. The host's
  boot disk still costs money until retirement. A project whose data
  disks end with its leases MUST name each disk to keep at release.

  --project <name>      Required on the laptop. A host knows its own project.
                        1 to 32 ASCII letters, digits or interior hyphens.
                        Names are stored in lowercase.
  --host <name>         Required even with --yes. An existing host MUST be named
                        exactly. A name MUST say what the host is for.
                        3 to 30 lowercase ASCII letters, digits or single
                        interior hyphens. Numbers alone, host-001 and win-01
                        fail. A 4 to 6 digit ticket with words works, as in
                        0789-win-test-01. Each name has one fixed platform
                        per project. Hosts cannot be renamed. For a Windows
                        Tailscale name collision (invalid_value for host),
                        the caller MUST choose a different name.
  --platform <os/arch>  Default linux/arm64. Also linux/amd64 or windows/amd64.
                        Also aarch64 or arm64/v8 for arm64 and x86_64 or
                        x86-64 for amd64.
                        The hostname never selects the platform. Terry MUST
                        approve an added platform and agentspace's keeper
                        MUST add it to the project before use.
  --profile <name>      Default agent-linux on Linux, agent-windows on Windows.
                        Accepts name or name@version, a positive version.
                        Names take 1 to 64 letters, digits or interior hyphens.
                        Only the defaults without a version can be met.

Size and memory
  --size <size>         Minimum allocation. A plan can take its place.
  --memory <GiB>        Minimum whole GiB, 1 to 65536, without a unit.
                        Cannot be combined with --class.

  Size                  xs     s     m     l    xl    2xl    4xl
  vCPUs                  2     2     4     8    16     32     64
  Linux GiB              4     4     8    16    32     64    128
  Windows GiB            -     -     -    32    64     64    128
  Maximum GiB           16    16    32    64   128    256    512

  The default is xs on Linux and l on Windows, xl with a GPU or a Windows
  resident lease, and 2xl with class c. CPU, memory and disk figures are
  minimums. A larger host can serve a smaller lease. For more memory a caller
  MUST give --memory on every lease that needs it. A smaller figure
  leaves the minimum unchanged.
  The first of 2, 4 or 8 GiB per vCPU that fits is used. Linux xl with 40 gets
  64 GiB. Extra memory never buys extra vCPUs. A host free of ready leases
  can restart at a different size. A held host too small gives no_capacity.
  Before changing size the project SHOULD release competing leases.
  A request beyond the size's maximum gives unsupported_memory. Its reason
  names the ceiling and, when possible, a size with enough memory.
  On first use the project SHOULD check nproc, free -g and df -h on Linux.
  On Windows the checks are Get-Volume and, in PowerShell,
    (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB
  The system keeps a little memory for itself.

Windows options
  --gpu <model>         One l4 or l40s. At xl, 2xl and 4xl, l4 has 64, 128
                        and 256 GiB. The l40s has 128, 256 and 512 GiB. A lease
                        needing a GPU MUST name it each time. Excludes
                        --class, plans and --resident.
  --class <class>       A memory minimum of 2 (c), 4 (m) or 8 (r) GiB per
                        vCPU. Excludes --memory, --gpu, plans and --resident.

A GPU, l4 or l40s, is met on windows/amd64 alone, at xl, 2xl and 4xl.
A class, c, m or r, is met on windows/amd64 alone: c at 2xl and 4xl, and
m and r at l, xl, 2xl and 4xl. See agentspace guide windows.

Plans and duration
  --plan <file>         JSON turns, stories and subagents, up to 262144 bytes.
                        A host sends its local file. A plan excludes --size,
                        --gpu, --class and --resident.
  --board <id>          Laptop only. A localswim board UUIDv4 with --epic
                        reads a plan in place of --plan.
  --epic <ticket>       With --board only. Ticket 1 to 9007199254740991,
                        up to 16 digits. The epic description holds one
                        fenced agentspace-plan block.
  --turn <name>         One exact turn of either plan instead of the busiest.
                        1 to 64 printable ASCII characters, no edge spaces.
  --ttl <duration>      From 1m to 24h after ready. A unit is required, as
                        in 90m, 1h30m, '2 hours' or PT8H. Default 8h.
                        If a plan turn has budget_minutes (1 to 960), its
                        default is that plus half again, rounded up to a
                        minute. The duration SHOULD cover the work.
  --resident            A long-lived session, default 24h. Linux takes xs
                        for a session that builds nothing, or m. On Windows
                        the caller MUST omit --size and give --yes for xl.
                        Excludes plans, --gpu and --class. Proof of life
                        still applies.

  A plan counts agents at once including the lead. Up to 2 gives s, 3 to 12
  gives m, 13 to 28 gives l and 29 to 32 gives xl, with at least l on Windows.
  More gives plan_too_large. Only --size selects 2xl or 4xl. A plan also
  asks for 4 GiB plus 1 per agent, raised to 16 GiB for 3 or 4 agents.
  The larger of that figure and --memory counts.

Purpose in the management console
  --label <text>        An agent SHOULD name its ticket or give one keyword.
                        A ticket has 1 to 6 digits and MAY have a suffix,
                        as in 0123-tests. Digits alone SHOULD be used for
                        #0123 since an unquoted hash starts a shell comment.
                        A keyword has 1 to 40 ASCII letters, digits, dots,
                        underscores or hyphens, starting with a letter.
  --for <project>       A throwaway host SHOULD name the project it serves.
                        Same syntax as --project. Display only, no lookup.

  The console shows the project, hostname and any label. Two names can
  look alike. A warning about the display name leaves a ready lease ready.

Consent and answers
  --wait                Poll for up to 30 minutes as lease get does.
  -y, --yes             Accept omitted values without a prompt.
  -f, --force           Same as --yes.
  -q, --quiet           Omit the request summary. Errors and prompts remain.
  -h, --help            Print this help and exit

  A request SHOULD name the platform and size or plan. Defaults MAY change.
  A caller that needs a particular machine MUST name what it needs.
  Omitting either requires consent, even for --resident. An unattended
  caller MUST supply both or give --yes. A console can wait forever for
  consent. Without a console or consent the command exits 2.

  Stderr reports the parsed request and, when known, whether the host is
  new or existing. A script reading an error as JSON MUST take the last
  stderr line or use --quiet. Early errors can appear alone.
  Exit 2 means invalid input, such as a 20 GiB disk. Exit 3 includes
  unknown_project and not_allowed. See agentspace lease --help for exit 1.

  Exit 0 prints the lease as JSON. The caller MUST read state before
  connecting. Only ready allows SSH. A caller SHOULD use --wait.
  Otherwise it MUST poll agentspace lease get <id> while pending.
  For delays, warnings and early returns see agentspace lease get --help.
  For proof of life during a wait see agentspace lease touch --help.
  An unsatisfiable lease gives reasons instead of a substitute. These
  include no_capacity for an unapproved platform or 64 live leases in
  the project, and over_limit for a project limit. Stopped hosts count
  too. See agentspace project show.

Data disks
  --disk <name>:<GiB>   One disk per flag, up to four distinct disks per host.
                        Linux takes 32 to 512 GiB at /data/<name>. Windows
                        takes D to G and 32 to 16384 GiB, as in D:128.
                        There MUST be no space after the colon.
    --disk <name>:from=<id>
    --disk <name>:<GiB>,from=<id>
                        Start a new disk from a completed copy at its own
                        size or larger. Unknown and other projects' copies
                        both give invalid_value for disk, exit 2.
                        See agentspace copy list --help.

  A pending restore reserves its name. The from= option works only once
  per disk. After restoring, a project MUST use --disk <name>:<GiB> for
  that disk on later leases. Saving the restore command as-is would fail.

  Every lease SHOULD name the disks its work needs. A disk request starts
  pending and reaches ready only with the disks mounted. A fifth disk gives
  unsupported_disk. Leases on the same host share a disk by name. Disks
  stay during a hold even when omitted. A typo can make another paid disk.
  On terms that end disks with the last lease, a project MUST name each
  disk to keep with --retain-data-dir at release, before expiry. A project
  SHOULD save both the lease and release lines in its AGENTS.md.

  A Linux name has 3 to 40 letters, digits and single interior hyphens,
  stored in lowercase. It MUST have at least two words. At least one MUST
  be more than a number, one letter or a generic word like data, disk,
  disks, drive, drives, ebs, extra, mount, new, storage, vol, volume,
  volumes or ssd. A project SHOULD shorten its part of the name to fit.
  A vague name like my-stuff SHOULD NOT be used. The name fast-scratch
  is reserved.

  A disk SHOULD start small. Asking for the same name with more GiB grows
  it in place, even while writing. Less never shrinks it or reformats it.
  Only size is selectable. Speed is 3000 IOPS and 125 MiB/s. Each disk
  allows four changes in 24 hours, each after the last finishes. That
  can take hours. The lease stays pending meanwhile. A project finding a
  disk too slow SHOULD give the keeper the time of one build.

  To add or grow a disk during work a caller SHOULD take a second lease
  at the same size and memory with the new disk request. A renew cannot
  do it. The first lease MUST NOT be released until the second is ready.
  Both SHOULD be released when done. Either release can keep a disk.

Linux storage
  A 12 GiB boot disk has about 5 GiB free and reserves 256 MiB for root.
  Sign-ins, toolchains and session records stay in the home directory.
  A new data disk belongs to ubuntu. A repository MUST be in a subfolder
  such as /data/demo-git-repo/demo. It MUST NOT be at the disk root, where
  lost+found prevents a clean Git check at removal. Large builds SHOULD
  have a separate disk.

  After a restart, or if the lease omitted the disk, a session SHOULD
  check mountpoint /data/demo-git-repo before use. SSH can answer first.
  Until mounted the folder refuses writes. A disk still missing a minute
  after boot SHOULD go to agentspace's keeper. At over 80% used in df -h
  the project SHOULD ask for more. Only the keeper grows the boot disk.

  A project MUST move its large writes under /tmp or /var to a data disk.
  /var/tmp uses the boot disk. A tmpfs in findmnt /tmp uses up to half
  the RAM, competes with builds and agents, and loses its files on stop.
  Large logs MUST go on the data disk, never under /var/log. Temporary,
  log and build folders MUST stay outside the checkout so Git can check
  it at removal. One disk can hold them beside the checkout.
  A job SHOULD set TMPDIR and its build tool's output in the same script
  as the work. A later agent command may lose the settings. For Rust in Bash
    mkdir -p /data/demo-build-output/tmp
    export TMPDIR=/data/demo-build-output/tmp
    export CARGO_TARGET_DIR=/data/demo-build-output/target
    cargo build

Fast scratch
  --ephemeral-local-nvme Local NVMe for disposable builds and caches. Takes no
                        value. Works on all platforms with plans, resident
                        leases, data disks, memory and Windows GPU hosts.

  Scratch is ready with the lease. Its size depends on the machine with
  no promised minimum. A plain lease can use a host that already has it.
  A held host without it gives no_capacity. No suitable type on a supported
  platform gives unsupported_fast_scratch. After the last ready lease a
  new request can change the type either way.
  A reboot keeps files. Every stop erases them, including after release
  or an hour without proof. Repositories and irreplaceable work MUST stay
  on storage that survives a stop. SSH can answer before scratch returns.
  Before writing, a program MUST check that mountpoint -q /data/fast-scratch
  succeeds on Linux or that S:\ exists on Windows. A folder alone is no proof.
```

**Two parts of this help changed in v0.09** (#0049; architect, 2026-11-23, for v0.09-T01, pin
P28): the `--size` row, which read `Default m.` alone, and the line that begins `In v0 only`,
which read `In v0 only linux/arm64, agent-linux and size m can be met.` Every other byte of this
help was as before v0.09.

**Four parts of this help changed in v0.10** (#0050; D75, D76): the usage line's second line,
which read `[--size <size>] [--ttl <duration>]`; the `--plan` row, which was new; the line that
began `In v1 only`, which began `In v0 only` and was otherwise as in v0.09; and the last line,
which was new and read `So does a plan whose busiest turn no size holds.` Every other byte of this
help was as in v0.09.

**Six parts of this help changed in v0.11** (#0052; D84 to D87): the usage line's second line,
which read `[--size <size> | --plan <file>] [--ttl <duration>]`, and its third line, which was new;
the `--board`, `--epic` and `--turn` rows, which were new; the `--ttl` row's first line, which read
`Default 8h. From 1m to 24h, never clamped.` and became two lines; the line that began
`In v2 only`, which began `In v1 only` and was otherwise as in v0.10; and the last line, which read
`So does a plan whose busiest turn no size holds.` Every other byte of this help was as in v0.10.
**The `--plan` row is one of those bytes**, so its `Picks the smallest size that holds its busiest
turn.` (until v1.0, which adds the floor) says what happens without `--turn`; with `--turn`, the lease is sized for the turn it
names, as the `--turn` row says ([Plan](#plan), [Turn](#turn)).

**Three parts of this help changed in v0.12** (#0051; D93; architect, 2026-11-26, for v0.12-T01,
pin P24), and it stays contract v2's: the `--platform` row, which read
`Default linux/arm64. Also accepts aarch64 for arm64.` on one line and is now two; the `--profile` row, which read `Default agent-linux. Accepts name or name@version.` on
one line and is now two; and the line that began `In v2 only`, which read
`In v2 only linux/arm64, agent-linux and the sizes s, m, l and xl can be met.` and is now two lines,
naming each supported platform with its profile. Every other byte of this help is as in v0.11.

**Three parts of this help changed in v1.0** (#0053, #0301; D131; architect, 2026-12-01, for
v1.0-T03, rulings R3 and R7), and it stays contract v2's: the `--size` row, which read
`Default m. One of s, m, l or xl: at least 2, 4, 8 or 16 vCPUs,` and
`with 4 GiB of memory for each.`, a figure `xs` does not meet; the `--plan` row, whose second and
third lines read `subagents. Picks the smallest size that holds its busiest turn.` and
`Not with --size.` and are now `subagents. Picks the smallest size that holds its busiest turn,` and
`and at least m from 3 agents. Not with --size.`, since D131's floor gives a plan of 3 or more
agents at least `m` (R7); and the line that began
`In v2 only`, whose second line read
`windows/amd64 with agent-windows, and the sizes s, m, l and xl on each.` and which is now three
lines, naming the platforms that take `xs`. Every other byte of this help is as in v0.12.

**Three parts of this help changed in v1.2** (#0331; D138 R1, D139 E2; architect, 2026-12-05, for v1.2-T04, pin P1), with
contract v3 (D138 R3, ruled for #0352): the usage line's third line, which read
`[--turn <name>] [--ttl <duration>]` and now ends ` [--resident]`; the `--resident` row, of
three lines, which is new and stands after the `--ttl` row; and the line that begins `In v3 only`,
which began `In v2 only` and is otherwise as in v1.0. **The `--size` and `--ttl` rows are
unchanged**, so their `Default m.` and `Default 8h` say what happens without `--resident`; with it,
the `--resident` row gives its own defaults. Every other byte of this help is as in v1.0.

**Three parts of this help changed in v1.05** (#0434; D153 F2, D156 T5), within contract v3: the
usage line's third line, which ended ` [--resident]` and now ends ` [--resident] [--wait]`; the line
that begins `A pending lease`, which read
`A pending lease becomes ready or unsatisfiable; poll it with get.`; and the `--wait` row, of two
lines, which is new and stands after the `--resident` row. Every other byte of this help is as in
v1.2.

**Two parts of this help changed in v1.13** (#0518; D193), within contract v3: the `--size` row, which
read `Default m. One of xs, s, m, l or xl: at least 2, 2, 4, 8 or 16` and
`vCPUs and 4, 8, 16, 32 or 64 GiB. xs is for linux only.` and is now three lines; and the closing
paragraph's second line, which read `windows/amd64 with agent-windows, the sizes s, m, l and xl on each, and xs`.
Every other byte of this help is as in v1.05.

**Ten parts of this help changed in v1.15** (#0544, #0573 to #0575, #0586 and #0594; D206 G1, G4a to G4d, G4f; D210 Y9), within contract v3:
- The usage line's third line, which read `[--turn <name>] [--ttl <duration>] [--resident] [--wait]` and is
  now two lines, which begin with `[--gpu <model> | --class <class>]` and with `[--label <text>]`.
- The `--size` row, which read `Default m. One of xs, s, m, l, xl or 2xl: at least 2, 2, 4, 8, 16`,
  `or 32 vCPUs and 4, 8, 16, 32, 64 or 128 GiB. xs is for linux` and `only.`
- The `--gpu` row, of three lines, which is new and stands after the `--size` row.
- The `--class` row, of five lines, which is new and stands after the `--gpu` row.
- The `--label` row, of four lines, which is new and stands after the `--turn` row.
- The `--plan` row's third line, which read `and at least m from 3 agents. Not with --size.` and is now two.
- The `--resident` row's second line, which read `Size xs by default, or m. TTL 24h by default.` and is now
  two.
- The closing paragraph's first three lines, which read
  `In v3 only these can be met: linux/arm64 and linux/amd64 with agent-linux,`,
  `windows/amd64 with agent-windows, the sizes s, m, l, xl and 2xl on each, and xs` and
  `on linux/arm64 and linux/amd64.`
- The closing paragraph's fourth line, which names the GPU models and is new.
- The closing paragraph's fifth and sixth lines, which name the classes and are new.

Every other byte of this help is as
in v1.13.

**Four parts of this help changed in v1.16** (#0606, #0608, #0609; D217), within contract v3:
- The usage line that begins `[--memory <GiB>]`, which is new and stands before the one that begins `[--label <text>]`.
- The `--size` row's third line gives half the GiB it gave from `s` up, and its last says that `--memory` asks for more
  memory, where it said that a class does (#0608; D217 M1, M2).
- The `--memory` row, of five lines, which is new and stands after the `--class` row.
- The `--disk` row, of ten lines, which is new and stands after the `--memory` row.

Every other byte of this help is as in v1.15.

**Two parts of this help changed in v1.17** (#0625; D230 X3), within contract v3:
- The usage line that begins `[--memory <GiB>]`, whose `--disk` takes a name and a size alone.
- The `--disk` row, of eight lines, which no longer names a speed.

Every other byte of this help is as in v1.16.

**Three parts of this help changed in v1.20** (#0664; D248), within contract v3:
- The usage's last line, which read `[--label <text>] [--ttl <duration>] [--resident] [--wait]` and is now two, which begin
  with `[--for <project>]` and with `[--ttl <duration>]`.
- The `--for` row, of three lines, which is new and stands before the `--label` row.
- The `--label` row, of five lines, which says that a ticket MAY have a word behind it.

Every other byte of this help is as in v1.17 but for what #0685 changes, still within contract v3 (D249):
- The usage line that begins `[--yes | --force]`, which is new and the last.
- The three lines after the first of the text, which say that `create` says how it parsed the request, and asks.
- The `--size` row, now of six lines, the second to the fifth line of the `--class` row, and the `--plan` row's third line, for
  the smallest sizes.
- The `--yes`, `--force` and `--quiet` rows, which are new and stand after the `--wait` row.
- The closing paragraph's third and sixth lines, for the sizes of `windows/amd64`.

From v1.22 (#0710), the usage line that begins `[--memory <GiB>]` includes `[--ephemeral-local-nvme]`, and the new
`--ephemeral-local-nvme` row follows `--disk`.

### agentspace lease get

```
agentspace lease get <id> [--wait]
```

**Prints one lease as it stands now.** It changes no lease. A `ready` lease whose `expires_at` has
passed is printed as `expired`.
- **For a lease that is `pending`, `get` MAY let agentspace carry on placing it** (from agentspace's
  v0.07 release, #0047; D48): it asks the lease's driver to check it
  ([docs/driver.md](driver.md#check_pending)), which can start the work that makes its compute,
  or from v0.09 (#0049) changes its compute's size, and places it. That changes no lease and
  nothing `get` prints: the lease is printed as stored, `get` without `--wait` never waits for
  the work, and what the check finds changes neither the document nor the exit code. From v1.14 it can
  give the one warning line on stderr ([Why a lease stays pending](#why-a-lease-stays-pending)). The
  lease becomes `ready` later, by agentspace, as [States](#states) says.
- **With `--wait`, `get` polls a `pending` lease until it is not, from v1.05 (#0434; D153 F2).**
  Each poll is one read of the lease, and its check when it is still `pending`, exactly as one
  `get` without `--wait` makes; a poll reads the lease again about every 5 seconds, a spacing that
  is the CLI's own and not part of the contract (D156 T6). It stops at the first read of a lease
  that is not `pending`, or at the first read once more than its bound has passed since the
  command started, the bound being 30 minutes, or the seconds that
  [`AGENTSPACE_WAIT_SECONDS`](#environment) gives in a check, and prints the lease as that read
  found it. **The wait MUST NOT end before its bound** (D156 T12), but in the two cases below: the CLI's clock is whole
  seconds, and a read at exactly the bound polls again, so a wait MAY end up to a second and a poll
  after its bound, never before it.
  - **It MUST NOT take the lease state lock**, as `get` never does
    ([Concurrency and atomicity](#concurrency-and-atomicity)), so a wait never holds up another
    command.
  - **A lease still `pending` at the bound is printed `pending`, with exit 0.** It is not an error.
  - **A lease that is not `pending` when first read is printed at once**, with no poll, as without
    `--wait`.
  - **Each read can fail as a `get` without `--wait` can**, with the same error and exit code: a
    lease removed from the records during the wait is `not_found`, and records that cannot be read
    are `internal`.
  - **From v1.12 the sign-in is checked before the first read, and after a sleep once 20 seconds have passed
    since the last check**, and a wait whose sign-in has expired ends at once with `sign_in_expired`
    ([The sign-in check](#the-sign-in-check)). A check takes up to 20 seconds, so a wait MAY end that much
    later still after its bound.
  - **A wait ends before its bound in two cases alone. The first, from v1.13** (#0509, D195 R4), is when the last
    try at setting up the lease's host ended because AWS refused a command, or from v1.16 the host's stack, the
    role agentspace makes stacks with not being taken included (D215 R2), or because AWS will not change one of the
    lease's own disks yet (#0609, D217 K6), or from v1.20 because the region for new hosts has no network or the
    host's stack is stuck in AWS (#0679, D252 A4, A7), or from v1.25 because the boot disk is full (#0744, D265 H24), and no later try has begun. Waiting on
    would not help until a person has put it right. The wait then prints the lease as it stands, `pending`,
    exits 0 and writes one warning line ([Why a lease stays
    pending](#why-a-lease-stays-pending)); the lease is unchanged. **A refusal that comes
    while the wait goes on ends it at its next poll, however long that try took, unless a new try has begun by
    then**, as another command that watches the same host can start one. The wait then goes on, and
    ends on the new try's refusal if that is refused too. **A refusal from before the wait ends it only when
    the wait starts no new try itself**, so a wait asked once the cause was put right waits for its own try.
    What this says of a refusal holds for the two causes of v1.20 too.
    **After such a try no new one starts until 5 minutes after it began**, nor, rarely, while another program holds
    the host registry's lock, so a wait asked then ends at once on that refusal, even when its cause has been
    put right by then. The caller asks again once the 5 minutes have passed.
  - **The second, from v1.14** (#0532, D197 W3), is when two polls in a row, the first of the wait counted, find
    the same one of three things that only a person can put right: the project is not on the project list, or
    is not approved for the lease's platform, or the host records or the project list could not be read. It
    then ends as in the first case. **One such poll alone does not end it**, and any other answer between two
    starts the count again.
  - **Nothing else ends it early**: a try that failed at one of its steps, and one that could not be started, are
    told only as the wait ends, if they still stand.
- **A `get` without `--wait` writes the same line at once**, for what its one read found, from v1.13 for a refusal
  and from v1.14 for every cause ([Why a lease stays pending](#why-a-lease-stays-pending)). It tells of
  the last try's failure as the last try's even when it starts a new try itself. **Once a later try has begun
  before it looks, it says that an earlier try failed and a new one has begun**; until v1.14 it said nothing
  of the one before.

| Argument or flag | Type | Notes |
|---|---|---|
| `<id>` | [Lease ID](#lease-id) | Required. |
| `--wait` | A switch; takes no value | While the lease is `pending`, poll until it is not, up to 30 minutes. From v1.05 (#0434; D153 F2, D156 T5). |
| `-h`, `--help` | | Print the help below and exit 0. |

**Request document** (never read by the v3 CLI; see [Schemas](#schemas)):
[`lease-get.input.schema.json`](../schemas/lease-get.input.schema.json), with the member `id`.

**Output:** the lease document. **Exit codes:** 0, 1, 2 and 3.

**Errors:**

| Code | Field or member | When |
|---|---|---|
| `usage` | `id` | No lease ID. |
| `usage` | `wait` | `--wait` given a value, or given twice (from v1.05). |
| `usage` | None | A second positional argument, or any option other than `--wait` and help. |
| `invalid_value` | `id` | The ID is not a [lease ID](#lease-id). |
| `sign_in_expired` | None | From v1.12: the caller's AWS sign-in has expired or is missing ([The sign-in check](#the-sign-in-check)). Only with `--wait`. The lease is unchanged. |
| `not_found` | `lease_id` | No kept lease has that ID. |
| `internal` | None | The lease records could not be read. |

**Help:**

```
Usage: agentspace lease get <id> [--wait]

Read one lease, including its current state. RFC 2119 keywords apply.

Arguments and options
  <id>        Lease UUIDv4 in either case, as returned by create or list
  --wait      Poll while pending for up to 30 minutes
  -h, --help  Print this help and exit

Examples
  agentspace lease get <id>
  agentspace lease get <id> --wait

Answers
  Exit 0 prints the lease as JSON. The caller MUST keep the id and check
  state. Exit 2 means invalid input, 3 no such lease in scope. For a failed
  sign-in during --wait see agentspace lease --help.

  pending        Accepted. No credential yet and no time used on the TTL.
  ready          Running, boot patching done, requested disks in place and
                 SSH available until expires_at. See agentspace ssh --help.
  expired        Past expires_at. A new lease is needed. Release still works.
  released       Given back. Its credentials and alias are removed locally.
  unsatisfiable  No credential issued and no release needed. The caller
                 SHOULD read reasons and change the request.

How long it takes
  The first live lease waits for startup. A later one can be ready at once
  if a ready lease holds a suitable host, nothing is pending and the new
  lease asks for no data disks. An unchanged host can start in minutes.
  Changing size or memory adds time. A fresh host, GPU change, new setup
  files, incomplete setup or a week since the last full setup means another
  full run. The caller MUST NOT start the host by hand.

While pending
  A plain get, get --wait or create --wait can explain a delay on stderr.
  A plain create does not give this warning. A wait can return
  early for a problem needing help or a disk change. Exit 0 still applies.
  Waiting gives no proof of life. See agentspace lease touch --help.

  No warning           The caller SHOULD wait again or release the lease.
  Setup blocked        For a refused setup command, role or stack, stuck
                       stack, missing network, unreadable records or missing
                       project approval, the caller SHOULD give the warning
                       to agentspace's keeper. After repair, get --wait on
                       the same ID follows recovery. If the same warning
                       returns at once, the caller SHOULD retry in 5 minutes.
  Setup or disk error  A failed start, setup or mount normally retries every
                       5 minutes. For this or 'The lease stays pending' the
                       caller SHOULD wait again and give the keeper any
                       warning that repeats.
  No free machine      Agentspace retries every minute. The caller MAY wait
                       or release and ask for a different size or GPU.
  Disk change blocked  This can last hours. The caller MAY wait with proof
                       of life or release and ask for the disk's current GiB.
```

**Two parts of this help changed in v1.05** (#0434; D153 F2, D156 T5), within contract v3: the
usage line, which read `Usage: agentspace lease get <id>`, and the `--wait` row, of two lines, which
is new and stands before the `-h, --help` row. Every other byte of this help is as in v1.2.

### agentspace lease renew

```
agentspace lease renew <id> [--ttl <duration>]
```

**Issues a `ready` lease a new certificate, valid from now for the TTL, and prints the lease.**
- **`expires_at` becomes the new certificate's issue time plus the TTL**, whether that is later or
  earlier than before.
- **The previous certificate is not revoked (D10), and stays valid until its own expiry.** When
  `renew` shortens a lease, that expiry is later than the new `expires_at`, so a leaked copy of the
  previous certificate outlives it.
- **`ttl_seconds` becomes the TTL used.** Without `--ttl`, the lease's current `ttl_seconds` is
  used again. For a lease created with a plan, that is the TTL its turn gave, or the `--ttl` its
  `create` was given: `renew` never reads the plan, the board or a budget again ([TTL](#ttl);
  architect, 2026-11-25, for v0.11-T01, pin P20).
- **The key, the alias, the user, the ID and `created_at` do not change**, so clients that saved
  the alias need nothing new. **Nor do `gpu`, `class` and `label`, from v1.15** (D206 G2, G4c; D210 Y9), **nor `memory_gib` and `disks`, from v1.16** (D217), **nor `for`, from v1.20** (D248), **nor `fast_scratch`, from v1.22** (D257). **Nor does `resident`, from v1.2:** a resident lease stays one, and
  its TTL's default is its own `ttl_seconds`, as for any lease, never the 24 hours of its
  `create` (architect, 2026-12-05, for v1.2-T04, pin P7).
- **A retry is safe:** each call sets a new expiry from its own time, and from v1.05 records its
  time as the lease's proof of life ([`touch`](#agentspace-lease-touch)), and changes nothing else.
- **A renew then makes one ssh connection to the host, as `touch` does, as proof of life on the
  host too**: of a lease on a Linux host from v1.08 (D171 G4, D172 K6), and of one on a
  `windows/amd64` host from v1.15 (D206 W4a). It starts after the
  new certificate is committed and the project's stable alias kept, and after the lease state lock
  is freed. The connection is the one [`touch`](#agentspace-lease-touch) describes: the same
  arguments, the remote command of the lease's platform, the same environment and the same time for
  that platform, 90 seconds or 4 minutes. **A host that cannot be reached fails nothing**:
  the renew's expiry, certificate, document and exit code are those of one that reached it, and
  one warning line is written to stderr ([Output](#output)). A renew that also could not update the
  stable alias writes that warning first.
- **There is no limit on how many times a lease is renewed.** Each certificate is limited by the
  maximum TTL, and that is what bounds a leaked one (D24).

**Only a `ready` lease can be renewed.** Any other state is `invalid_state` (exit 4) and changes
nothing:
- **`expired`:** an expired lease stays expired. Renew before `expires_at`, or `create` a new
  lease. A lease's compute MAY already be gone once it expires, so no backend could promise to
  bring it back.
- **`released` and `unsatisfiable`:** both are terminal.
- **`pending`:** it has no credential yet. Wait for `ready`.

**A lease that is `ready` MUST be renewable, and one that has ever been `ready` MUST be releasable,
for as long as it is kept (#0041).** Whatever agentspace needs to renew or release it MUST be kept
with the lease from the moment it becomes `ready`; how is [docs/state.md](state.md)'s.

| Argument or flag | Type | Default | Notes |
|---|---|---|---|
| `<id>` | [Lease ID](#lease-id) | None; required | |
| `--ttl <duration>` | [TTL](#ttl) | The lease's `ttl_seconds` | From 1 minute to 24 hours. |
| `-h`, `--help` | | | Print the help below and exit 0. |

**Request document** (never read by the v3 CLI; see [Schemas](#schemas)):
[`lease-renew.input.schema.json`](../schemas/lease-renew.input.schema.json), with members `id` and
`ttl`.

**Output:** the lease document. **Exit codes:** 0, 1, 2, 3 and 4.

**Errors:**

| Code | Field or members | When |
|---|---|---|
| `usage` | `id` | No lease ID. |
| `usage` | `ttl` | `--ttl` with no value, an empty value, or given twice. |
| `usage` | None | A second positional argument, or an unknown option. |
| `invalid_value` | `id`, then `ttl` | The ID is not a [lease ID](#lease-id), or else the TTL is not a [TTL](#ttl). |
| `out_of_range` | `ttl` | A TTL below 1 minute or above 24 hours. |
| `sign_in_expired` | None | From v1.12: the caller's AWS sign-in has expired or is missing ([The sign-in check](#the-sign-in-check)). The lease is unchanged. |
| `not_found` | `lease_id` | No kept lease has that ID. |
| `invalid_state` | `lease_id` and `state` | The lease is not `ready`; `state` is the state it is in. |
| `internal` | None | The certificate could not be issued, agentspace's CA is not set up, or the lease records could not be read, written or locked. The lease is unchanged. |

**Help:**

```
Usage: agentspace lease renew <id> [--ttl <duration>]

Give a ready lease a fresh certificate and expiry. RFC 2119 keywords apply.

Arguments and options
  <id>              Lease UUIDv4 in either case
  --ttl <duration>  From now, 1m to 24h. Default is the current TTL again.
                    A unit is required, as in 90m, 1h30m, '2 hours' or PT8H.
  -h, --help        Print this help and exit

Examples
  agentspace lease renew <id>
  agentspace lease renew <id> --ttl 8h

Nothing renews a lease automatically. A holder needing more time MUST renew
before expires_at. The key, alias and user stay the same. An old certificate
remains valid until its own expiry even if this renewal shortens the lease.
An open session survives expiry but the guard stops a host without a live
lease within 25 minutes. After expiry the caller needs a new lease.

Exit 0 prints the updated lease as JSON. Renewal also records proof of life
as lease touch does. A warning about reaching the host leaves the renewal
in force. Exit 2 means invalid input, 3 no such lease, 4 invalid_state
unless ready. For sign_in_expired see agentspace lease --help.
```

### agentspace lease touch

```
agentspace lease touch <id>
```

**Records proof of life for a live lease's host, and prints the lease** (from v1.05; D153 F11,
D156 T10). Every live lease of a host whose newest proof of life is an hour old or more is released
by agentspace's keeper (D153 F10, F13). Work by any session on the host is proof too, and a `touch`
of one lease is proof for every `ready` lease of its host. From v1.20 a `pending` lease has its own `touch` alone
(D252 A2; [A host's life follows its leases](#a-hosts-life-follows-its-leases);
[keeper.md, A host's proof of life](keeper.md#a-hosts-proof-of-life)).
- **It records the time it runs as the lease's proof of life**, in the lease's record and in no
  output: its `touched_at`, to the whole second as [Times](#times) says, the time read once the
  lease records are locked
  ([docs/state.md, What a recorded touch adds](state.md#what-a-recorded-touch-adds)).
- **It MUST change nothing else in the lease.** It issues no certificate and asks no backend anything but
  whether the sign-in works ([The sign-in check](#the-sign-in-check)), and it
  leaves the lease's state, `expires_at`, `ttl_seconds`, credential and alias, and every other
  lease, as they were. It contacts a host only as the bullets below say, and for a `ready` lease
  alone: on a Linux host from v1.08, and on a `windows/amd64` host from v1.15. `create` and `renew`
  record the same proof, so a lease just made needs no `touch`, and a renewed one is proved on its
  host as a `touch` is.
- **Its document is the lease's, as `get` prints it, and MUST NOT hold `touched_at`**, and no other
  command's output MAY hold it: a new output member would be a new contract version
  ([Versioning](#versioning); D153 F7).
- **It waits for `create`, `renew` and `release`, and they wait for it**, as
  [Concurrency and atomicity](#concurrency-and-atomicity) says: for up to 30 seconds,
  then `internal`, changing nothing. A failed `touch` MUST leave every lease as it was.
- **A retry is safe:** each call records its own time and changes nothing else.
- **A touch of a `ready` lease also reaches the host's own stop**: on a Linux host from v1.08 (D171
  G4, which replaced D158 U8's "the host never reads it" for these leases; D172 K6), and on a
  `windows/amd64` host from v1.15 (D206 W4, W4a). Once the record is written and the lease state
  lock is freed, it makes **one ssh connection to the host**, for up to 90 seconds on Linux and 4 minutes on
  Windows (D252 A14), and the host's
  proof file is stamped on it ([docs/operator.md, The proof of life](operator.md#the-proof-of-life)):
  by `/etc/ssh/sshrc` on a Linux host, and on a `windows/amd64` host, which has no `sshrc`, by the
  host's own stamp program, which the connection runs. So the proof is on the host
  too, where the host's own proof stop (D153 F14) reads it, and the connection **starts the host if
  it is stopped**: the lease's alias starts a host only for a live lease, as for any connection
  (D172 K6).
  - **The connection is one run of Windows OpenSSH's `ssh.exe`**, or of the program a check names in
    `AGENTSPACE_SSH_CMD` ([Environment](#environment)), **with exactly** `-o BatchMode=yes -o
    ClearAllForwardings=yes <the lease's ssh.host_alias> <remote command>`. It reads
    no input and writes no output: its stdin, stdout and stderr are null.
  - **`<remote command>` goes by the lease's platform**, matched whole. On `linux/arm64` and
    `linux/amd64` it is `true`. On `windows/amd64` it is this, as one argument:
    `C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -OutputFormat Text -File C:/ProgramData/agentspace/bin/agentspace-touch.ps1`.
    A connection stamps nothing on a Windows host, so `true` there would be a success that proves
    nothing. That program stamps the proof file and exits 1 when it cannot. Its path has forward
    slashes because the host's ssh shell is Git Bash, which would eat backslashes. A lease on any
    other platform starts no ssh.
  - **It runs with `AGENTSPACE_NESTED`, `AGENTSPACE_NO_PROOF` and every `*_POSIX_FD_STATE`
    removed from its environment**, though the caller had them, since a connection that carried
    `AGENTSPACE_NO_PROOF` would be no proof, as the host's `sshrc` says. An `AGENTSPACE_NO_START` the
    caller had is left, as it is the caller's own choice.
  - **It is ended when its time is over, and its whole process tree with it: at 90 seconds on
    `linux/arm64` and `linux/amd64`, and at 4 minutes on `windows/amd64`** (from v1.20, D252 A14; until
    then at 90 seconds there too). Where Windows refuses that, the command takes up to 4 seconds more, and
    the warning says that the ssh may still run (#0672).
  - **A host that cannot be reached fails nothing.** The touch's record, document and exit code are
    those of one that reached the host, and one warning line is written to stderr
    ([Output](#output)): `agentspace lease touch: warning: The lease's host could not be reached:
    <why>. Its proof of life is recorded on this machine only.`, `<why>` being `ssh could not be
    started`, `ssh exited <n>` or `the host is still starting. Touch it again in a minute`, with what [Output](#output) adds when it
    could not be stopped. A stamp that failed on a
    Windows host is `ssh exited 1`.
  - **A stopped Windows host has 4 minutes because it takes longer to start than a Linux one** (D206 W4a, D252
    A14, #0589). A stopped one with no GPU answered the ssh of a touch in 41 to 81 seconds, 6 times, and one with a GPU in 48 to
    56, 3 times (2026-12-30). The slowest ever seen took 92.6 (2026-12-26). The 4 minutes MUST be at least half as long again
    as the slowest start measured.
  - **A GPU host took about 7 minutes to stop** (3 times, 2026-12-30), where one with no GPU took less than one. A touch that
    comes while it is still stopping waits for the stop first, so it SHOULD be expected to warn. That was read in the code, and not tried.
  - **A host that needs longer still is started all the same**, since the connection has begun its start. So
    the warning says to touch it again in a minute, when it has had longer to come up. **Until one has reached the host, the
    proof of the touch is on the caller's machine alone.**
  - **A caller's own time limit for a `touch` or a `renew` MUST be over these times**, 5 minutes for a Windows lease.
    The command also waits up to 30 seconds for another command, and it checks the AWS sign-in first.
- **A `pending` lease starts no connection, and keeps the gap D158 U8 described** (D171 G4),
  because it has no host alias yet. Its proof is recorded
  in the lease's record on the caller's machine alone, and it holds off the keeper's release of the host's leases (D153 F13), not the
  host's own stop, which reads only proof on the host: its proof file, its transcripts and its boot.
  - **A host whose only proof for an hour is such a `touch`, or one whose connection failed, stops
    itself while its lease stays live.** The next connection through the lease's alias starts it
    again, since the alias's ProxyCommand runs `up` before each connection for a live lease (D156 T9, D172 K6), and that
    connection MAY take a few minutes ([A host's life follows its
    leases](#a-hosts-life-follows-its-leases)).
  - **A long command on the host during which no session writes MUST run under `agentspace-touch --`**,
    which stamps the host's own proof file until the command ends, as one `touch` does only once
    ([docs/using-agentspace.md, Proof of life](using-agentspace.md#proof-of-life)).

**Only a live lease can be touched: a `ready` lease not past its `expires_at`, or a `pending`
lease.** Any other state is `invalid_state` (exit 4) and changes nothing:
- **`expired`:** an expired lease stays expired. Renew before `expires_at`, or `create` a new lease.
- **`released` and `unsatisfiable`:** both are terminal.

| Argument or flag | Type | Default | Notes |
|---|---|---|---|
| `<id>` | [Lease ID](#lease-id) | None; required | |
| `-h`, `--help` | | | Print the help below and exit 0. |

**Request document** (never read by the v3 CLI; see [Schemas](#schemas)):
[`lease-touch.input.schema.json`](../schemas/lease-touch.input.schema.json), with the member `id`.

**Output:** the lease document. **Exit codes:** 0, 1, 2, 3 and 4.

**Errors:**

| Code | Field or members | When |
|---|---|---|
| `usage` | `id` | No lease ID. |
| `usage` | None | A second positional argument, or an unknown option, `--ttl` among them. |
| `invalid_value` | `id` | The ID is not a [lease ID](#lease-id). |
| `sign_in_expired` | None | From v1.12: the caller's AWS sign-in has expired or is missing ([The sign-in check](#the-sign-in-check)). The lease is unchanged. |
| `not_found` | `lease_id` | No kept lease has that ID. |
| `invalid_state` | `lease_id` and `state` | The lease is not live; `state` is the state it is in: `expired`, `released` or `unsatisfiable`. |
| `internal` | None | The lease records could not be read, written or locked. The lease is unchanged. |

**Help:**

```
Usage: agentspace lease touch <id>

Record proof of life and return the lease without extending its expiry.
RFC 2119 keywords apply.

Arguments and options
  <id>        Lease UUIDv4 in either case
  -h, --help  Print this help and exit

Example
  agentspace lease touch <id>

A pending lease has its own clock. The caller MUST touch it at least once
an hour while waiting. Neither get nor --wait counts. Only the laptop
records this touch. Exit 0 alone MUST NOT be taken as permission to connect.

A touch of a ready lease counts for all ready leases on its host. After
recording the touch on the laptop, agentspace connects once over SSH for
up to 90 seconds on Linux or 4 minutes on Windows. This starts a stopped
host and records proof there too. On Windows a program makes the mark.
Renew does the same. A warning means the laptop still recorded the touch.
If the host is still starting the caller SHOULD touch it again in a minute.

Create records proof on the laptop only. Taking another lease does not
reset the idle timer on a running host. A laptop touch alone holds off
release, but a host with no proof of its own for an hour can still stop.
The next connection can take minutes to restart it. A caller SHOULD allow
that long. For quiet work on a host see agentspace-touch --help.

Exit 0 prints the lease as JSON. No certificate is issued. Exit 2 means
invalid input, 3 no such lease, 4 invalid_state unless ready or pending.
A ready lease past expires_at needs replacement. For sign_in_expired see
agentspace lease --help.
```

### agentspace lease release

```
agentspace lease release <id> [--retain-data-dir <name>]... [--yes]
```

**Gives a lease back and prints it.** A caller MUST check [when data disks end](#when-data-disks-end)
first. To keep two Linux disks the caller names each one separately.

```sh
agentspace lease release "$lease_id" --retain-data-dir survey-source --retain-data-dir survey-results
```

On Windows the name is the drive letter, for example `--retain-data-dir D`. The CLI also accepts
`d` or `D:` and records `D`. When a release can record names, a name the host lacks causes
a refusal listing the available disks. If AWS cannot be asked, the release still goes through with a warning. Agentspace MUST NOT
delete any disk until every kept name is accounted for. The old terms accept and check the same names
and keep all disks (D265 H6, H7).

On the new terms stderr reports the result. When disks are due and the inventory is available,
it lists what goes and what stays by name and size. Stdout describes the lease. On the old terms
a release with retention names reports that all disks stay. Without names the old output is unchanged.

**A lease that never reached `ready` holds no disks unless it came from a resize.** Releasing
it succeeds without recording any names. If an earlier idle lease still holds the disks,
stderr names it and its deadline. The caller MUST release **that earlier lease** with the
names to keep before it expires. A pending replacement from a resize accepts names itself.

The keeper alone uses `--silent-hour` for an idle release. A caller on a host MUST NOT use it.
An explicit release before expiry replaces such a release with its own time and names. This is the
only exception to the ordinary repeat rule below.

**Credential cleanup and state changes** depend on the state before the command.

| State before | What `release` does | State after |
|---|---|---|
| `ready` | First ends the lease's connections on the caller's machine; then deletes the alias, ends any connection that came back through it meanwhile, and deletes the key and certificate; drops `ssh`, keeps `expires_at`, and sets `released_at` | `released` |
| `expired` | The same | `released` |
| `pending` | Gives up the request, and sets `released_at`; the lease has no `expires_at`. It ends no connection, since a `pending` lease has no alias to connect through | `released` |
| `released` | Ends any connection of the lease that remains on the caller's machine, then deletes whatever is left of the lease's key, certificate and alias, looking for connections again once the alias is gone as for `ready`, and ordinarily prints the lease unchanged. A timely explicit release after silence replaces `released_at` and records what to keep | `released` |
| `unsatisfiable` | Nothing; prints the lease unchanged | `unsatisfiable` |

**From v1.2, a resident lease's `resident` is kept in every row above**, in the record and the
document `release` prints (architect, 2026-12-05, for v1.2-T04, pin P7), **and so, from v1.15, is a GPU
lease's `gpu`** (D206 G2), **a class lease's `class`** (D206 G4c) **and any lease's `label`** (D210 Y9), **from v1.16 its `memory_gib` and
`disks`** (D217), **from v1.20 its `for`** (D248), **and from v1.22 its `fast_scratch`** (D257).

**The last live lease's release requests a stop for that host alone** (D153 F3, D259 H10).
After the release succeeds, when no `pending` or unexpired `ready` lease remains on that host and its record is
`ready`, the CLI starts the operator's `down -Host <project> -Unleased -Quiet`, with `-Platform
<os/arch>` after the project for a host off `linux/arm64`, in the background and does not wait for
it. **A caller sees nothing of it**: the document, the exit code, the
standard output and the standard error are what they were, a stop that cannot be asked fails
nothing, and a release that failed asks none. The stop itself stops the host only when no lease
was made in the meantime and no provisioning run is making it
([docs/operator.md, down](operator.md#down)). The release writes a second line to the CLI's
`release.log` for the stop it asked, and from v1.08 the stop writes one of its own for how it ended
([docs/driver.md, The last release's stop](driver.md#the-last-releases-stop)).

**`release` ends the lease's connections on the caller's machine, before it removes the lease's
credential (D59; architect, 2026-11-21, for v0.08-T01).** The mechanism is
[docs/driver.md's release](driver.md#release-a-lease), and this page defines only what a caller
sees:
- **A lease's connections are every ssh client on the caller's machine that reaches the lease
  through its host alias**, whichever program started it, as the user that runs `release`, and the
  process that carries its traffic to the host for it. A client of another lease's alias, or of no
  lease's, MUST NOT be ended.
- **They are ended first**, before the alias, the key or the certificate is deleted, so that a
  release reaches every connection the alias had before its credential goes (architect,
  2026-11-21, for v0.08-T01, pin P23). A `release` that fails after ending them has still ended
  them: an ended connection is not restored, which is a change of a failed `release` that
  [Concurrency and atomicity](#concurrency-and-atomicity) does not undo.
- **They are looked for again once the alias is deleted, and any found is ended, and from v0.10
  again for as long as the search before ended one** (D59's change for v0.08-T01; architect,
  2026-11-21, for v0.08-T01, pin P23; D59, as changed for v0.10-T03, #0196). The reason for the
  second search is a window the first search alone would leave: a client that reconnects by
  itself, as the desktop app's can, can come back through the alias between its end and the
  alias's deletion, up to the first search's 10 seconds, while the credential still exists. The
  second search ends any client that came back that way. A further search ends a client that no
  search before it could reach, one below a program that has exited while the client above it
  still held that program. **When `release` returns, it MUST have left no process holding the
  alias that its searches can end**, as [docs/driver.md, Release a lease](driver.md#release-a-lease)
  defines it. Deleting the alias does not stop every client from coming back: the desktop app can
  start the alias's proxy from its own copy of the alias's ProxyCommand after the alias is gone,
  and a process started after the last search is outside what `release` claims (#0229). **From
  agentspace's v0.11 release (#0052), such a process gets no connection:** agentspace's
  ProxyCommand refuses the alias of a lease that is not `ready`, a `released` one among them, and
  refuses every argument of lease alias form while the lease state file exists and cannot be read
  or is not valid, opening no tunnel for either
  ([docs/operator.md, The ProxyCommand](operator.md#the-proxycommand);
  architect, 2026-11-25, for v0.11-T01, pins P21, P22 and P23). That refusal is defined there, and
  changes no document, field or error of this contract. Each search is bounded at 10 seconds of
  its own, a release makes at most six, and none starts after the second once 10 seconds have
  passed since the first
  ([docs/driver.md, The order of a release](driver.md#the-order-of-a-release)).
- **Ending a connection is best effort** (architect, 2026-11-21, for v0.08-T01): a connection that
  cannot be ended MUST NOT make `release` fail, change its document, or change its exit code, and
  `release` goes on to remove the credential. While agentspace's guard runs on the caller's
  machine, a connection missed costs at most the grace of running time, because compute is
  stopped whatever it holds ([A host's life follows its leases](#a-hosts-life-follows-its-leases),
  D59).
- **`release` MUST NOT make a call to the lease's host**, and works when the host is stopped. The
  host's end of each ended connection is dropped by the host on its own, within about 90 seconds
  on today's hosts (D59).
- **The number of connections ended is in no output** (architect, 2026-11-21, for v0.08-T01). It
  is logged, in `release.log` in the lease CLI's state folder, which
  [`AGENTSPACE_STATE_DIR`](#environment) moves ([docs/state.md](state.md#the-release-log)). What
  the log holds, and when it is written, are
  [docs/driver.md's](driver.md#where-the-count-is-logged). A release that cannot write it is not
  failed by it.
- **A repeated `release` ends what remains** (architect, 2026-11-21, for v0.08-T01): each `release`
  of a `ready`, `expired` or `released` lease looks for the lease's connections again, so a
  connection that appeared after an earlier one is ended by the next. A `pending` lease's release
  ends nothing, as the table says.

- **A caller MAY retry an ordinary release with the same arguments.** A repeat cannot add
  names to keep. The CLI parses but ignores new names even before deletion. Only a timely explicit release
  after silence changes a previous release.
  - **An ordinary repeat does not change the record** (architect, 2026-11-19, gap FB-03; reworded in v0.08-T01, since
    a second `release` now ends connections too). The table above binds: a second `release` of a
    `released` lease still deletes what a failed one left, and ends a connection of its alias that
    remains.
  - Note on where this came from: the prototype's `release` of a `released` lease touches no
    files. It never needs to, because it deletes the files before it records `released`; that
    order is #0041's defect, and the rule above is what lets an implementation record first.
- **Release does not revoke any certificate (D10).** A leaked copy of the current certificate works
  until `expires_at`, which a released lease still shows when it had one. A leaked copy of an older
  certificate works until its own expiry, which MAY be later if a `renew` shortened the lease.
  A connection made with a certificate is ended by `release` only when it is one of the lease's
  connections on the caller's machine, as above.
- **Release needs no CA,** and works on a machine whose CA is missing.
- **Ending connections changed none of contract v0's release document, schemas or reason codes**
  (v0.08), and neither v1 nor v2 changes any of them for it. `release` prints the same lease document as
  before, with the same fields, exit codes and errors, whether it ended no connection or many. Its
  effect is on the connections on the caller's machine alone, and was
  [not a new contract version](#versioning).
- **An ID that names no lease is `not_found` (exit 3)**, not a success: there is no lease document
  to print, and success would hide a mistyped ID.
- **A caller MUST NOT take exit 3 as confirmation of release or retention.** A host cannot see
  another project's lease, and `not_allowed` also exits 3. The caller SHOULD check the error code,
  project and lease ID before retrying. A released record stays readable for at least 24 hours.
- **A release that fails part way MUST NOT leave the lease `ready` or `expired` without its
  credential (#0041);** see [Concurrency and atomicity](#concurrency-and-atomicity).

| Argument or flag | Type | Notes |
|---|---|---|
| `<id>` | [Lease ID](#lease-id) | Required. |
| `--retain-data-dir <name>` | [Disk name](#disk) | Once per data disk to keep. No path, size or `from=`. |
| `--yes` | Switch | Required from the host being released if it has no other unexpired ready lease. |
| `--silent-hour` | Switch | Keeper only. MUST NOT be combined with `--retain-data-dir`. |
| `-h`, `--help` | | Print the help below and exit 0. |

**Request document** (never read by the v3 CLI; see [Schemas](#schemas)):
[`lease-release.input.schema.json`](../schemas/lease-release.input.schema.json), with `id` and the optional array `retain`.

**Output:** the lease document. **Exit codes:** 0, 1, 2 and 3.

**Errors:**

| Code | Field or member | When |
|---|---|---|
| `usage` | `id` | No lease ID. |
| `usage` | None | A second positional argument, or an unknown option. |
| `usage` | `retain-data-dir` | Missing or empty value, or combined with `--silent-hour`. |
| `usage` | `yes` | The caller has to confirm stopping its own host. |
| `usage` | `silent-hour` | The switch is repeated or given a value. |
| `invalid_value` | `retain-data-dir` | Invalid name, a duplicate after normalization or a name missing from the host. |
| `not_allowed` | None | A host tries to request an idle release. |
| `invalid_value` | `id` | The ID is not a [lease ID](#lease-id). |
| `not_found` | `lease_id` | No kept lease has that ID. |
| `internal` | None | The credential or alias could not be deleted, or the lease records could not be read, written or locked. |

**Conformance cases for E0.08-T04-S02 (architect, 2026-11-21, for v0.08-T01).** Each behavior
that `release` gained is a case, run in a throwaway home with a throwaway alias of the case's own
lease and a stand-in client of that alias that the case started. A case MUST NOT end, count, list
or read any other client on the machine it runs on. The cases are
[docs/driver.md's](driver.md#conformance-cases-for-v008), by their numbers there:
- **A `ready` lease's release ends its connection** (R1). The stand-in client is gone after the
  release, and the lease is `released` with the document of a release that ended nothing.
- **An `expired` lease's release does the same** (R14).
- **A client of another lease's alias is left running**, and so is one of no lease's (R4).
- **A `pending` lease's release ends no connection of a caller's**, and a stand-in client of
  another lease's alias is left running (R9).
- **A repeated release of a `released` lease ends a client of its alias that remains** (R8).
- **A client that comes back through the alias while the release ends the first is gone after the
  release** (R15; architect, 2026-11-21, for v0.08-T01, pins P23 and P26). The case assumes no
  timing: its stand-in starts exactly one new matching client once its first is ended, and lets the
  release go on only when that client is there. The case asserts that no matching client is left and
  that the logged count is 3, one of them a client that the stand-in holds meanwhile, never which walk
  ended the one that came back. The second walk itself is proved by E0.08-T03-S04 (#0180)'s crate
  test ([docs/driver.md, How it is checked](driver.md#how-it-is-checked)).
- **A connection that cannot be ended does not fail the release** (R7): the document and exit
  code are those of a release that ended nothing, and the credential is deleted. A connection that
  cannot be ended is counted once in the release's log line, though both of its searches find it
  (architect, 2026-11-21, for v0.08-T01, pin P26).
- **A release whose log cannot be written succeeds as usual** (R11).
- **A release with no connection to end changes nothing in the document or the exit code** (R12).
  Every document a case prints validates against
  [`lease.output.schema.json`](../schemas/lease.output.schema.json).
- **The help above is checked byte for byte**, as every help is ([Commands](#commands)).

**Help:**

```
Usage: agentspace lease release <id> [--retain-data-dir <name>]... [--yes]

Give back a lease. The last release can end your session.
RFC 2119 keywords apply.

Arguments and options
  <id>        Lease UUIDv4 in either case
  --retain-data-dir <name>
              Keep this data disk. Repeat for each disk to keep. Windows
              accepts a drive letter with or without a colon, such as D:.
  --yes       A caller on the same host MUST give this when no other ready
              lease there is unexpired. A pending lease is insufficient.
  -h, --help  Print this help and exit

Examples
  agentspace lease release <id>
  agentspace lease release <id> --yes
  agentspace lease release <id> --retain-data-dir demo-git-repo

On terms that end disks with the last lease, each disk that no release
keeps is deleted. Expiry keeps none. After an idle release, the project
can still name disks by releasing again before expiry. A missing disk
name leaves the lease unchanged. If AWS cannot check, release records
the names anyway and warns. On older terms every data disk stays.

A holder SHOULD release an unused lease promptly instead of paying until
expiry or idle release. Sessions SHOULD push or save needed work before
the last release. The stop ends sessions and erases fast scratch. A new
lease restarts the host with its kept disks and sign-ins.

The last release asks for a stop of that host alone and returns without
waiting. The stop proceeds only without a live lease. A new lease prevents
it. Setup also checks at its end, even after failure. The guard stops a
host with no live lease within 25 minutes.

A pending lease has no connections to end. Release ends laptop SSH clients
using this lease's alias. The host drops those sessions about 90 seconds
later. Connections from other computers can continue until the stop.
Certificates stay valid to their own expiry.
Release removes the local key, certificate and alias. A user SHOULD remove
a desktop profile tied to that lease and keep one using the stable name.

Exit 0 prints JSON. An expired lease can be released. Apart from the idle
case, repeating release preserves the recorded choice. A locked file can
delay cleanup by 10 seconds. If deletion still fails, the lease is released
and the caller SHOULD repeat the command to finish cleanup. Exit 2 means
invalid input or missing consent and 3 an unknown lease.
```

### agentspace lease resize

A resize replaces the only live lease on a host. The answer names the new lease ID.

**Help:**

```
Usage: agentspace lease resize <id> --size <size> [--memory <GiB>]
                               [--gpu <model>] [--ephemeral-local-nvme]
                               [--wait] [--yes]

Replace the only live lease on a host. A restart can end every session and
erase fast scratch. RFC 2119 keywords apply.

Arguments and options
  <id>            Lease UUIDv4, ready or pending without disk work outstanding
  --size <size>   Required. Linux takes xs, s, m, l, xl, 2xl or 4xl.
                  Windows takes l and up. See lease create --help for GiB.
  --memory <GiB>  Minimum whole GiB, 1 to 65536, up to the machine's limit
  --gpu <model>   l4 or l40s on Windows at xl, 2xl or 4xl
  --ephemeral-local-nvme
                  Ask for local disposable storage
  --wait          Poll as lease get does for up to 30 minutes
                  On the caller's own host, return after the first poll.
  --yes           Required when resizing the caller's own host
  -h, --help      Print this help and exit

Examples
  agentspace lease resize <id> --size xl --memory 64 --ephemeral-local-nvme
  agentspace lease resize <id> --size 2xl --gpu l4 --wait
  agentspace lease resize <id> --size m --yes

An agent SHOULD ask for another host instead of interrupting its own work.
A session stopped by a resize MUST be reopened by hand. The new lease keeps
the project, host, platform, profile, label, purpose and TTL. Disks stay.
The replacement starts pending with no plan, class or resident flag.
The caller MUST ask again for needed memory, GPU or fast scratch.

Exit 0 prints the replacement lease as JSON with a new id. Only ready permits
a connection. If disconnected, lease list finds the new id. From the laptop
or another host, agentspace lease get <new-id> --wait follows the restart.
A refusal leaves the old lease unchanged. Exit 2 includes missing consent,
3 no such lease or over_limit, 4 cannot_resize, including another live lease
or a pending disk request. A sign-in failure during --wait can leave the
replacement in place. See agentspace lease --help before retrying.
```

### agentspace lease list

```
agentspace lease list [--all] [--project <name>] [--state <state>[,<state>...]]...
```

**Prints the leases that match every filter given, oldest first.** It changes nothing.
- **Order:** by `created_at`, then by `id`, both ascending, comparing the strings character by
  character, so the order never depends on a locale.
- **Without `--all` or `--state`, the command MUST show only live leases**, including with
  `--project`. These are pending leases and ready leases whose expiry has not been reached.
- **With `--all` and no `--state`, the command MUST show every lease kept** for the selected
  projects (see [States](#states)). With or without `--all`, an explicit `--state` selects
  exactly those states, including released, expired and unsatisfiable leases.
- **No match is not an error:** the output is `{"leases":[]}`, exit 0.
- **States are decided as `get` decides them, at one instant for the whole list**, so `--state
  ready` leaves out a lease whose `expires_at` has passed, and `--state expired` includes it.

| Flag | Type | Default | Notes |
|---|---|---|---|
| `--project <name>` | [Project](#project) | Every project | Matches the normalized name exactly. |
| `--all` | A switch with no value | Off | Include past leases. |
| `--state <state>` | [State filter](#state-filter) | Live, or every state with `--all` | MAY be repeated, and MAY be a comma-separated list. |
| `-h`, `--help` | | | Print the help below and exit 0. |

**Request document** (never read by the v3 CLI; see [Schemas](#schemas)):
[`lease-list.input.schema.json`](../schemas/lease-list.input.schema.json), with members `project`,
`state` and `all`. Only `true` sets `all`.

**Output:** a list document, [`lease-list.output.schema.json`](../schemas/lease-list.output.schema.json):

| Field | Type | Present | Meaning |
|---|---|---|---|
| `leases` | Array of lease documents | Always | The matching leases, in the order above. |

**Each lease document is the one `get` prints**, `resident` included on a resident lease from
v1.2, which is how a reader tells a resident lease apart: by that member of `list`'s document
(D138 R3; architect, 2026-12-05, for v1.2-T04, pin P6). `list` has no filter for it. From v1.15 a GPU
lease's document holds `gpu` the same way, with no filter either (D206 G2), a class lease's `class`
(D206 G4c), and a lease with a [label](#label) `label` (D210 Y9), and from v1.16 a lease that asked for
[memory](#memory) `memory_gib` and one that asked for a [disk](#disk) `disks` (D217), and from v1.20 a lease that says
whom its host is [for](#for) `for` (D248).
From v1.22 each lease made with `--ephemeral-local-nvme` has `fast_scratch` (D257).

**Exit codes:** 0, 1, 2 and 3.

**Errors:**

| Code | Field | When |
|---|---|---|
| `usage` | `all` | `--all` given twice or given a value. |
| `usage` | `project` or `state` | `--project` with no value, an empty value, or given twice; `--state` with no value or an empty value. |
| `usage` | None | An unknown option, or any positional argument. |
| `invalid_value` | `project`, then `state` | A project outside its accepted forms, or else a state name that is not one of the five. |
| `not_allowed` | `project` | A caller on a host names another project. |
| `internal` | None | The lease records could not be read. |

**Help:**

```
Usage: agentspace lease list [--all] [--project <name>] [--state <states>]...

List live leases (pending or ready), oldest first. This command changes nothing.

Examples
  agentspace lease list
  agentspace lease list --all --project demo
  agentspace lease list --state expired --state released

Exit 0 prints {"leases":[...]} as JSON. No match gives an empty list.
Exit 2 means invalid input and 3 a request outside the caller's project.

Options
  --project <name>  All projects by default on the laptop, own only on a host.
  --all             Include ended and unsatisfiable leases.
  --state <states>  Show only these states, with or without --all.
                    Repeat the option or separate states with commas.
                    Values are pending, ready, expired, released, unsatisfiable.
  -h, --help        Print this help and exit
```

### agentspace project

```
agentspace project [--help]
agentspace project <subcommand> ...
```

**The project commands, from v1.13** (D191 P1). From v1.24, `limits` and `show` join `create` (D261 G7, G8). From v1.25, `disks` reads or changes disk terms on the laptop (D265 H19).

| Flag | Meaning |
|---|---|
| `-h`, `--help` | Print the help below and exit 0. |

**Help:**

```
Usage: agentspace project <subcommand> [<args>] [--help]

Register projects and see what they can use. A host can show its own project.
The other subcommands run on the laptop alone.

Subcommands
  create      Register a project and arrange its GitHub sign-in
  show        See limits, use, hosts, leases, data disks and copies
  limits      Read or change the five limits
  disks       Read or change disk terms for new leases
  -h, --help  Print this help and exit

Examples
  agentspace project create demo --repository team/demo
  agentspace project show demo
  agentspace project limits demo
  agentspace project disks demo

Exit 0 prints JSON. Errors go to stderr. Exit 1 means internal failure,
2 invalid input or refused values and 3 unknown project or forbidden request.
```

### agentspace project create

```
agentspace project create <name> [--platform <os/arch>]... [--repository <owner>/<name>]
```

**Adds a project to [the project list](state.md#the-project-list), has its GitHub token stored, and
prints the project's entry** (from v1.13; #0510, D191 P1 to P7). Any session on the caller's machine MAY
run it: what can run agentspace there is trusted.
- **It makes no host, asks no backend anything and needs no sign-in** ([The sign-in
  check](#the-sign-in-check)). A project's first lease on a platform makes its host. **No `lease`
  command ever adds a project**, so a mistyped one still makes no host (D191 P2).
- **The name is [Project](#project)'s**, in its normalized form.
- **`--platform` takes [Platform](#platform)'s spellings, and only the three supported platforms**:
  `linux/arm64`, `linux/amd64` and `windows/amd64`. It MAY be repeated, and one given twice counts
  once. A new entry's platforms are written in the order given, each at its first place. That order
  sets the number in the name a session connects to, 001 for the first, and MUST NOT change afterwards
  ([state.md, The project list](state.md#the-project-list); D194 N1). With none, the
  project gets `linux/arm64` (D191 P3).
- **With no `--repository`, the repository is the project's name under the one owner that every
  repository on the list has** (D191 P4), spelled as the first entry that has a repository spells it.
  Entries with no repository do not count. **With no such owner, because no entry has a repository or
  because their owners differ, the command fails with `usage` for `repository` and changes nothing.**
- **It adds one entry, dated today in UTC, and leaves every other entry as it was**
  ([state.md](state.md#the-project-list) says how it is written), under the host registry's lock, which
  it waits for up to 30 seconds, and in one atomic write. A failed `project create` MUST leave the list
  as it was. **The lock MUST be let go before the token's step.**
- **Run again for a project on the list, it succeeds and changes nothing in the entry** (D191 P5), and
  goes on to the token. **What it is given MUST agree with the entry:** `--platform`, when given, MUST
  name exactly the entry's platforms, in any order, and `--repository`, when given, MUST be the entry's.
  Otherwise it is `invalid_value` for that flag, `platform` first, and nothing changes. Changing an entry
  is the work of agentspace's keeper.

**The project's GitHub token** (D181 G2 to G4; D191 P6, P7). GitHub gives a program no way to make one,
so a person makes it, once per project:
- **A token that is stored and can be read is left as it is**, and nothing is asked. `github_token` is
  `stored`.
- **Otherwise, at a console, the installed operator's `github-token` is run**
  ([operator.md](operator.md#github-token)): it prints the link that makes the token, reads the token
  with the console's echo off, and stores it encrypted. What it prints goes to stderr. The command waits
  for it with no bound, since a person is making the token. **A console means that stdin and stderr are
  both one.**
- **With no console, which is what an agent's session usually has, nothing is started, stdin is not read,
  and the command never waits.**
- **`github_token` is `stored` only when the token can be read once that is done**, and otherwise
  `missing`. A missing token fails nothing: the exit code is 0, and a lease of the project works. Only
  `gh` and `git` over https on the project's hosts wait for it. One line on stderr then says so and gives
  the one command that stores it:
  `agentspace project create: The GitHub token of <name> is not stored. A lease works without it; gh and git over https on the project's hosts wait for it. To store it, a person runs this at a console: agentspace-operator github-token -Project <name>`
  A token that is there and cannot be read has `cannot be used` in place of `is not stored`.
- **An entry with no repository, as one a person wrote MAY have, has no token**: nothing is started, and
  the line is
  `agentspace project create: Project <name> has no repository on the project list, so no GitHub token can be stored for it. Agentspace's keeper adds one.`
- **The token MUST NOT be an argument, and MUST NOT be printed, logged or written anywhere but its
  encrypted file.** This command never holds it but to check that it can be read.

| Argument or flag | Type | Default | Notes |
|---|---|---|---|
| `<name>` | [Project](#project) | None; required | |
| `--platform` | [Platform](#platform) | `linux/arm64` | One of the three supported; MAY be repeated. |
| `--repository` | [Repository](#repository) | The name under the list's one owner | Needed when there is no such owner. |
| `-h`, `--help` | | | Print the help below and exit 0. |

**Output:** one document, by
[`project-create.output.schema.json`](../schemas/project-create.output.schema.json). **Exit codes:** 0,
1 and 2.

| Field | Type | Present | Meaning |
|---|---|---|---|
| `name` | String | Always | The project, normalized. |
| `created` | Boolean | Always | `true` when this run added the project, `false` when it was on the list. |
| `platforms` | Array of strings | Always | The platforms the entry approves, normalized, in the entry's order; at least one. |
| `repository` | String | Unless the entry has none | The entry's repository. An entry this command makes always has one. |
| `github_token` | String | Always | `stored` or `missing`. |

```
{"name":"demo","created":true,"platforms":["linux/arm64"],"repository":"example/demo","github_token":"missing"}
```

**Errors, in the order they are looked for:**

| Code | Field | When |
|---|---|---|
| `usage` | None, or the flag | Anything else in [Command lines](#command-lines): a second positional argument, an unknown option, `--project` among them, a flag with no value or an empty one, or `--repository` given twice. |
| `usage` | `project` | No name. |
| `invalid_value` | `project`, then `platform`, then `repository` | A value outside its accepted forms, or a platform that is not one of the three. The first bad `--platform` in line order is named. |
| `internal` | None | No home folder, or the list could not be locked or read. |
| `invalid_value` | `platform`, then `repository` | The project is on the list, and what was given differs from its entry. |
| `usage` | `repository` | The project is not on the list, `--repository` was not given, and the listed repositories have no one owner. The one `usage` error that is found after the command line is read. |
| `internal` | None | The list could not be written. |

**Help:**

```
Usage: agentspace project create <name> [--platform <os/arch>]...
                                        [--repository <owner>/<name>]

Register a project once on the laptop. RFC 2119 keywords apply.
A project session or Terry MAY do this. No cloud sign-in is needed.
Registration makes no host.

Arguments and options
  <name>                       1 to 32 ASCII letters, digits and hyphens.
                               Stored lowercase. Hyphens MUST be single and
                               interior.
  --platform <os/arch>         Default linux/arm64. Also linux/amd64 and
                               windows/amd64. Repeat for multiple platforms.
                               A host running Codex MUST use Linux.
  --repository <owner>/<name>  One GitHub repository. Default is this project
                               under the owner shared by all listed projects.
                               With no common owner this flag is required.
                               Owner has 1 to 39 letters, digits or interior
                               hyphens. Name has 1 to 100 letters, digits,
                               dots, underscores or hyphens, except . or ..
  -h, --help                   Print this help and exit

Examples in Bash
  agentspace project create demo
  agentspace project create demo --repository team/demo \
    --platform linux/arm64 --platform windows/amd64

Exit 0 prints the entry as JSON. Repeating a registration leaves it unchanged.
A different platform set or repository is refused, as is invalid input,
with exit 2. Changes need agentspace's keeper and Terry's approval.
Exit 3 includes a request from a host.

GitHub
  Terry makes the project's token once. The console prints the link and
  reads the token with echo off. Without a console it never waits. For
  "github_token":"missing" the session MUST hand Terry the line on stderr.
  It MUST NOT run that operator command, ask for the token or accept it in
  a message. A token MUST NOT be an argument or appear in output.
  Leases work without it. Only gh and Git over HTTPS wait. For a project
  with no token by choice, gh needs a hand sign-in.

First host
  The project's first lease comes from the laptop and SHOULD ask for its
  disks. For each new hostname the lease makes a host in the current
  region, installs tools and waits for patching. An unregistered project
  gives unknown_project, exit 3. An unapproved platform gives no_capacity
  on an unsatisfiable lease. An example in Bash
    agentspace lease create --project demo --host architect \
      --platform linux/arm64 --size m --disk demo-git-repo:32 --wait

  Once ready, with the token in place, gh repo view team/demo on the host
  MUST work without sign-in. Nothing clones the repository automatically.
  The project SHOULD clone once per host into the folder sessions open.
    gh repo clone team/demo /data/demo-git-repo/demo
  On Windows the checkout can go under D:\, or without a data disk under
  the home folder on either system. Claude Code needs no hand sign-in.
  Terry signs Codex in once per host. See agentspace guide codex.

  New projects have disks that end with the lease. To keep the checkout
  above, the project MUST name its disk when releasing the lease.
    agentspace lease release <id> --retain-data-dir demo-git-repo
  Expiry can erase the disk. The project SHOULD ask for retirement when
  finished with the host. See agentspace guide for the steps.
```

### agentspace project limits

The laptop prints the project's normalized name in `project` and the five effective
values in `limits`, including defaults, as [the project list](state.md#the-project-list)
defines them. Each flag below names the corresponding member with underscores in place of hyphens.

A change MUST name a listed project and give `--confirm` with the same normalized name.
Only the supplied limits change. The command checks each value before writing the list
under the host registry lock. A missing confirmation or one given alone is `usage`,
a mismatch or invalid limit is `invalid_value`, and the error's `field` names the flag.
The read also works for an unlisted project with an existing host, using defaults.
An unknown project gives `unknown_project`, exit 3. No AWS call is made.

**Help:**

```
Usage: agentspace project limits <project> [<limits> --confirm <project>]

Read or change a registered project's limits on the laptop.
RFC 2119 keywords apply. Only the keeper MAY change limits, on Terry's word.

Options and defaults
  --most-hosts <n>       1 to 500 across platforms, including stopped hosts.
                         Default 8.
  --largest-size <size>  xs, s, m, l, xl, 2xl or 4xl. Default 2xl.
  --gpus <list>          none, l4, l40s or l4,l40s. Default l4.
  --most-disk-gib <n>    0 to 4294967295 GiB across data disks. Default 1024.
  --most-copies <n>      0 to 4294967295 copies. Default 10.
  --confirm <project>    Required with any change. The name MUST match.
  -h, --help             Print this help and exit

Examples
  agentspace project limits demo
  agentspace project limits demo --most-hosts 12 --confirm demo

Exit 0 prints all five effective limits as JSON. With no flags the command
only reads them. A change preserves other limits. Exit 2 means invalid
input or missing confirmation, 3 unknown project or request from a host.
```

### agentspace project disks

The laptop reads or changes the [project list](state.md#the-project-list).
The reply gives the normalized `project`, `applies_to` set to `new_leases`, and
`end_with_lease`, true when those leases take the new terms. Each entry in
`leases` gives one live lease's `id`, `host`, `platform`, `state` and original
`end_with_lease`. A change MUST NOT rewrite any lease. The command makes no AWS call.

An unlisted project with a host reads as off. A change MUST name a listed
project and give the same normalized name with `--confirm`. A confirmation alone
or a missing one is `usage` on `confirm`. A mismatch is `invalid_value` on
`confirm`. A value other than `on` or `off`, ignoring case and surrounding
spaces, is `invalid_value` on `end-with-lease`. A request with `--asked-by`
is `not_allowed`, even for a read.

**Help:**

```
Usage: agentspace project disks <project>
       [--end-with-lease on|off --confirm <project>]

Read or change a project's data disk terms on the laptop. RFC 2119 keywords
apply. The keeper MUST wait for the project's confirmation before enabling
these terms. A change affects new leases only. An existing lease keeps its
terms. A hold with even one ready lease on the old terms ends no disks.

Options
  --end-with-lease on    At the end of a hold, delete every data disk that
                         no release kept with --retain-data-dir. An hour
                         of silence leaves disks until the lease expires.
  --end-with-lease off   Leave disks in place when the hold ends.
  --confirm <project>    Required for a change. The project name MUST match.
  -h, --help             Print this help and exit

Examples
  agentspace project disks demo
  agentspace project disks demo --end-with-lease on --confirm demo

Exit 0 prints JSON with the terms for new leases and each live lease's
own terms. Exit 1 means a local failure, 2 invalid input or a missing
confirmation, and 3 an unknown project or a request from a host.
```

### agentspace project show

This read returns one JSON document, with the same `project` and `limits` as
[`project limits`](#agentspace-project-limits). A project with no entry and no host
gets `unknown_project`, exit 3. A session on a host MAY omit its own project's name.

- **`end_with_lease`** is the project's boolean setting for new leases. Existing leases keep
  their [disk terms](#when-data-disks-end). On the laptop `project disks <project>` also shows
  the terms of live leases.
- **`hosts`** gives each hostname as `host`, its `platform`, observed `size`, `gpu`
  (null for none), machine `state` and `last_used`. Last use is `now` under a live ready
  lease, the latest end of a lease that reached ready in UTC, or `never`.
- **`leases`** gives each live lease's `id`, `host`, `platform`, requested `size`,
  `state` and `expires_at` (null while pending).
- **`disks`** gives each data disk's `host`, `platform`, `name`, `gib`, `storage` (`there`, `kept`
  as a snapshot, or `unknown`) and `ends_at` (a UTC timestamp, `stays` or `unknown`).
  Kept disks count at their full size in `used.disk_gib`. An `unknown` value promises no time.
- **`copies`** gives each retained copy's `id`, `disk`, `host`, `platform`, `region`,
  `gib`, creation `time` and whether it is `complete`. A copy can outlive its source host.
- **`used`** gives the count of `hosts`, their `largest_size` (null with no hosts),
  distinct `gpus`, total `disk_gib` and count of `copies`. A failed observation gives
  the string `unknown` for that field or list and any total that depends on it.
  When AWS reports a lost sign-in, the command MUST also write one sign-in warning
  to stderr. The inventory remains on stdout and the exit remains 0.

**Help:**

```
Usage: agentspace project show [<project>]

See how much room a project has before asking for a host, disk or copy.

Arguments and options
  <project>   Registered name. Required on the laptop. A host can show
              only its own project and supplies that name if omitted.
  -h, --help  Print this help and exit

Examples
  agentspace project show demo
  agentspace project show

Exit 0 prints JSON with limits and use, hosts with platform, size, state
and last use, live leases, data disks and copies. The end_with_lease flag
applies to new leases. For each disk, storage is "there" for a volume or
"kept" for a snapshot alone. The current hold gives ends_at in UTC or
"stays" when it ends no such disk. A release or renewal can change this.
Unavailable observations and totals that depend on them read as "unknown".
Warnings go to stderr.
Exit 2 means invalid input and 3 unknown project or forbidden request.
```

### agentspace copy

A failed AWS read during a copy command triggers the lease driver's sign-in check. A confirmed expiry
returns `sign_in_expired` (exit 1) with the operation's outcome. A successful command makes no extra
sign-in check. On Linux a disk with a drive letter needs a name from agentspace's keeper before it
can be copied. A letter there returns `invalid_value` for the field `disk` (exit 2).

**Help:**

```
Usage: agentspace copy <subcommand> [<args>] [--help]

Keep a point-in-time copy of one data disk for reuse by the same project.
Copies outlive the original disk and host and cost money until deleted.

Subcommands
  make        Start a copy in the background
  list        See copies and whether they are complete
  delete      Permanently remove one copy
  -h, --help  Print this help and exit

Examples
  agentspace copy make demo-git-repo --host architect --project demo
  agentspace copy list --project demo
  agentspace copy delete <id> --project demo --yes

Exit 0 prints JSON. Exit 1 includes service or sign-in failure, 2 invalid
input and 3 missing source or copy, forbidden request or copy limit reached.
For sign_in_expired see agentspace lease --help.
```

### agentspace copy make

**Help:**

```
Usage: agentspace copy make <disk> --host <hostname> [--project <name>]

Start a copy of a project's data disk. RFC 2119 keywords apply.

Arguments and options
  <disk>            Linux disk name or Windows letter D to G without a colon.
                    The boot disk and fast scratch cannot be copied.
  --host <hostname> Required source host, 3 to 30 characters.
  --project <name>  Required on the laptop. A host supplies its own project.
  -h, --help        Print this help and exit

Examples
  agentspace copy make demo-git-repo --host architect --project demo
  agentspace copy make D --host windows-build

The project SHOULD pause writers until this command answers. Only writes
that reached disk when the copy began are included. On a running host
agentspace tries to flush the system cache first. A warning means recent
writes could be missing. Work can resume while copying continues.

Exit 0 prints JSON with id, disk, host, platform, region, gib, time and
complete. The caller SHOULD check agentspace copy list before reuse.
Exit 1 includes service failures, 2 invalid input and 3 not_found for a
missing source or over_limit for too many copies. After a lost reply
the caller SHOULD check copy list before trying again.
```

### agentspace copy list

**Help:**

```
Usage: agentspace copy list [--project <name>]

Find copies in all known regions, including those still being made.
RFC 2119 keywords apply.

Options
  --project <name>  Required on the laptop. A host supplies its own project.
  -h, --help        Print this help and exit

Examples on a host in Bash
  agentspace copy list
  agentspace lease create --host review-build --platform linux/arm64 \
    --size m --disk review-repo:from="$copy_id" --wait
  agentspace lease create --host review-build --platform linux/arm64 \
    --size m --disk larger-repo:128,from="$copy_id" --wait

Exit 0 prints {"copies":[...]} as JSON, empty if none. Each entry has id,
disk, host, platform, region, gib, time and complete. Exit 1 includes service
failures, 2 invalid input and 3 a request outside the caller's project.

The caller MUST use a copy whose complete field is true. The examples use
its id in the Bash variable copy_id. The destination MUST be a new disk
on a host of the same project, region and operating system. Either Linux
architecture works for Linux.
A different zone is fine. The optional GiB MUST be at least the source size.
The first read can be slower. One copy can supply many disks.
```

### agentspace copy delete

**Help:**

```
Usage: agentspace copy delete <id> [--project <name>] --yes

Delete one copy permanently. Disks already made from it stay intact.
RFC 2119 keywords apply.

A pending restore can still need this copy, even after --wait returns.
Before deleting, the caller SHOULD wait for every intended restore to
reach ready and check the restored files. Deletion does not wait for them.

Arguments and options
  <id>              Copy id from copy list, snap- and 17 lowercase hex digits
  --project <name>  Required on the laptop. A host supplies its own project.
  --yes             Required confirmation. Without it nothing is deleted.
  -h, --help        Print this help and exit

Examples
  agentspace copy list --project demo
  agentspace copy delete <id> --project demo --yes

Exit 0 prints the id and deleted set to true in JSON. Exit 2 means invalid
usage, including missing confirmation. Exit 3 includes not_found for an
absent copy or one outside the project. After a service failure (exit 1)
the caller SHOULD check copy list before retrying.
```

### agentspace ssh

On a host, this connects to another host of the same project. On the laptop the command
accepts help only. A laptop session uses the alias of its lease with `ssh`.

**Help:**

```
Usage: agentspace ssh <hostname> <command>

Run one command from a host on another ready host of the same project.
The laptop relays SSH. No key leaves it. RFC 2119 keywords apply.

Arguments and options
  <hostname>  Project host name, 3 to 30 characters, as in project show
  <command>   Remote shell command. Words are joined with spaces. A caller
              SHOULD quote the whole command to keep remote shell syntax.
  -h, --help  Print this help and exit

Examples on a host
  agentspace ssh nightly-build 'df -h'
  agentspace ssh windows-build 'hostname'

The command carries stdin, stdout, stderr and the remote exit code without
an interactive terminal. Exit 2 includes missing arguments or use on the
laptop, 3 no ready destination. A local connection error gives 69 before
acceptance or 75 for a lost reply. A remote command can return those codes
too. The caller SHOULD read stderr and check before repeating any change.

Large transfers SHOULD go by Git or a disk copy. PowerShell object pipelines
convert bytes to text. For binary data on Windows a caller SHOULD use Git
Bash or this native command in the pipeline, on one line
  pwsh -NoProfile -File C:\ProgramData\agentspace\bin\agentspace.ps1
    ssh <hostname> <command>

Connecting from the laptop
  A new desktop connection MUST use the stable name
    <project>-<hostname>.<project>.project.agentspace
  It follows the ready lease on that host expiring last and goes away
  without one. A script needing one lease SHOULD use its own ssh.host_alias
  and MUST read it from the lease JSON, never construct it. The ssh.user
  field is ubuntu on Linux and agent on Windows. The laptop command is
    ssh <alias>
  In Git Bash the caller MUST use the full OpenSSH path
    'C:\Windows\System32\OpenSSH\ssh.exe' <alias>

  Only ready leases connect. After a stop, the first connection on a live
  lease starts the host and waits for patching. Timeouts SHOULD allow a
  few minutes. On refusal a caller SHOULD check agentspace lease get <id>
  or ask its project's keeper to do so. A released or expired lease needs
  replacement.
```

## Exit codes and errors

| Exit | Error code | When |
|---|---|---|
| 0 | None | The command did what was asked, or printed help. Stdout holds its document or help. |
| 1 | `internal` | Anything that is not the caller's fault, such as a credential that could not be issued, lease records that could not be read, or a board that did not answer. |
| 1 | `sign_in_expired` | From v1.12: the caller's AWS sign-in has expired or is missing, so the command did nothing, or a `--wait` ended ([The sign-in check](#the-sign-in-check)). |
| 2 | `usage` | An unknown or missing command, subcommand, flag or argument, a flag given twice, a flag with no value or an empty value, `--plan` with `--size`, `--board` or `--epic` with `--plan` or `--size`, `--board` without `--epic` or `--epic` without `--board`, `--turn` without `--plan` or `--epic`, or from v1.2 `--resident` with a value, with `--plan`, `--board` or `--epic`, or with a `--size` other than `xs` or `m`, or from v1.05 `--wait` or the NVMe or `--all` switch with a value, both NVMe spellings together, or from v1.15 `--gpu` with `--plan`, `--board`, `--epic` or `--resident`, or `--class` with any of those or `--gpu`, or from v1.16 `--class` with `--memory`, or more than four `--disk` ([Command lines](#command-lines)), or from v1.13 a `project create` that needs `--repository`. |
| 2 | `invalid_value` | A value outside its [accepted forms](#values), a plan that is not well formed among them ([Plan](#plan)), a board or epic that the board read refuses ([The board read](#the-board-read)), or a turn the plan does not have ([Turn](#turn)), or from v1.13 a `project create` whose platform or repository is not the one its project already has. |
| 2 | `out_of_range` | A well-formed value outside its allowed range; in v3, only the TTL. |
| 3 | `not_found` | No kept lease has the ID given. |
| 3 | `unknown_project` | The project is unknown to [lease create](#the-project-check), `project show`, `project disks` or `project limits`. Updating limits or disk terms requires a listed project. |
| 3 | `not_allowed` | A host requests a laptop-only operation such as `project disks` or an idle release. |
| 3 | `over_limit` | A resize or copy would exceed a project limit. A lease create instead returns an `unsatisfiable` lease, exit 0. |
| 4 | `invalid_state` | The lease's state does not allow the subcommand; in v3, `renew` and, from v1.05, `touch`. |

**An exit code not in the table MUST NOT be used.** Each non-zero exit code MUST come with one of
the error codes beside it, and every failure that fits none of the others is `internal`.

**When several errors apply, the first in this order MUST be reported, and only that one:**
1. **`usage`**, for anything wrong with the command line itself, chosen as
   [Command lines](#command-lines) says.
2. **`invalid_value` or `out_of_range`**, for the first bad value in the order of the command's
   argument and flag table, so `field` names the first bad one. **For `create`, in this order**
   (architect, 2026-11-25, for v0.11-T01, pin P20):
   1. **`project`, `host`, `platform` and `profile`**, each value's form.
   2. **`plan`: the `--plan` file is read and checked**, as in v1, by [Plan](#plan)'s checks 1 to
      11, in `plan`'s place in the table.
   3. **`board`, `epic` and `turn`, each value's form**: [Board](#board)'s, [Epic](#epic)'s and
      [Turn](#turn)'s. No board is read, and no plan is matched, for a value that fails its form.
   4. **`size`, from v1.15 `gpu` and `class`, from v1.16 `memory`, each `disk` in line order and then a disk given twice,
      from v1.20 `for`, from v1.15 `label`, then `ttl`**: each value's form, and the TTL's range, which gives `out_of_range`.
   5. **The board read, for `--board` and `--epic`:** `invalid_value` for `board` or for `epic`, or
      the board read's `internal`, as [The board read](#the-board-read) says. **The board read's
      `internal` is the one `internal` that step 2 reports**, since the board is read before the
      lease records are; it is never reported for a line with a bad value, and never after a
      `not_found` or anything that the lease records give.
   6. **`turn` against the plan**, from either source: `invalid_value` for `turn` when it names no
      turn of the plan.
   7. **From v1.20, a size or a platform left out with no yes**, which is `usage` though it is found here
      ([Output](#output); D249 W6), since the request has to be read first.

   **All of it comes before step 3**, so a bad epic, a board that does not answer and a turn the
   plan lacks make no project check and no sign-in check and never touch the lease records, and `create` reads the board, as it reads a plan
   file, before it waits for any other command
   ([Concurrency and atomicity](#concurrency-and-atomicity)). **A command line with none of
   `--board`, `--epic` and `--turn` is checked in v1's order**, project, platform, profile, plan,
   size, from v1.15 GPU and class, from v1.16 memory and disks, from v1.20 for, from v1.15 label, and TTL, since items 3, 5 and 6 then check nothing (D87).
3. **From v1.13, `unknown_project`**, for a `create` whose project agentspace does not know
   ([The project check](#the-project-check); D191 U2). It comes before everything below but one case, the
   same as step 4's: a state folder that cannot be found is reported first (architect, 2026-12-23, for
   v1.13-T01, pin N4).
4. **From v1.12, `sign_in_expired`**, for a command that makes [the sign-in check](#the-sign-in-check),
   when its sign-in has expired or is missing. It comes before everything below but one case: a
   state folder that cannot be found, for want of a home or of a working folder, is step 5's `internal`
   and is reported first (architect, 2026-12-22, for v1.12-T01, pin P4).
5. **`internal`, when the lease records cannot be read or are busy**, and the no-home `internal`
   ([Messages](#messages)), which belongs here when the state folder is the default one under the
   home (architect, 2026-11-19, gap FB-22). **A command fails with no home only when it needs a
   path under the home folder, and at the first point it needs one:** with `AGENTSPACE_STATE_DIR`
   set, `get` and `list` need none and run, and `create`, `renew`, `release` and `touch` read
   their records first, so a `not_found` or `invalid_state` comes before the no-home failure, and
   a `release` of a `pending` or `unsatisfiable` lease, which needs no file, succeeds
   ([docs/state.md](state.md#the-home-folder)).
6. **`not_found`**, from looking the lease up.
7. **`invalid_state`**, from the lease's state.
8. **Any other `internal`.**

**`project create` looks for its errors in the order of its own table**
([`project create`](#agentspace-project-create)).

So `renew <id of an expired lease> --ttl 48h` is `out_of_range` (exit 2),
`renew <unknown id> --ttl 8` is `invalid_value` for `ttl`, and `get <bad id> --ttl 8h` is `usage`.
`create --project x --epic 7 --board 0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f --ttl 8` is
`invalid_value` for `ttl`, and reads no board (architect, 2026-11-25, for v0.11-T01, pin P20).

**The error document** goes to stderr, compact, on one line. Its schema is
[`error.output.schema.json`](../schemas/error.output.schema.json).

| Field | Type | Present | Meaning |
|---|---|---|---|
| `code` | String | Always | One of the error codes above. |
| `message` | String | Always | One or more sentences for a person: what was wrong, and what to do. Never empty. |
| `field` | String | `invalid_value`, `out_of_range` and `unknown_project`; `usage` in the cases below | The flag or request member at fault, without leading dashes: `id`, `project`, `host`, `platform`, `profile`, `plan`, `board`, `epic`, `turn`, `size`, `ttl`, `state`, `resident`, `wait`, `repository`, `gpu`, `class`, `memory`, `disk`, `fast-scratch`, `ephemeral-local-nvme`, `all`, `yes`, `for`, `label`, `retain-data-dir`, `silent-hour`, `end-with-lease`, `confirm` or a project limit. `plan` is new in v1 ([Changes from v0](#changes-from-v0)), `board`, `epic` and `turn` are new in v2 ([Changes from v1](#changes-from-v1)), `resident` is new in v3 ([Changes from v2](#changes-from-v2)), and `wait` is new in v1.05 within v3 ([Changes in v1.05, within v3](#changes-in-v105-within-v3)), `repository` in v1.13 ([Changes in v1.13, within v3](#changes-in-v113-within-v3)), `gpu`, `class` and `label` in v1.15 ([Changes in v1.15, within v3](#changes-in-v115-within-v3)), `memory` and `disk` in v1.16 ([Changes in v1.16, within v3](#changes-in-v116-within-v3)), `for` in v1.20 ([Changes in v1.20, within v3](#changes-in-v120-within-v3)), and `fast-scratch` in v1.22 ([Changes in v1.22, within v3](#changes-in-v122-within-v3)); `project` is also `project create`'s name; `resident`, `wait` and `fast-scratch` are named by `usage` alone. `out_of_range` names `ttl` alone, and `unknown_project`, from v1.13, `project` alone. |
| `lease_id` | String, lowercase UUIDv4 | `not_found` and `invalid_state` | The normalized ID asked for. |
| `state` | String, [state](#states) | `invalid_state` | The state the lease is in. |

**A `usage` error MUST carry `field` in the cases below and MUST NOT otherwise**
(the first six as in v1; the next seven from v2, architect, 2026-11-25, for v0.11-T01, pin P4; the
next three from v3, architect, 2026-12-05, for v1.2-T04, pins P1 to P3; the next from v1.05, D156
T5; the next three from v1.13, D191 P1 and P4; the next four from v1.15, D206 G1 and G4c; the next two from
v1.16, D217 M5 and K1; the next two from v1.20, D249 W6, the next from v1.22, D257 F2, the next from v1.23, D259 H2, and the rest from v1.25, D265):
1. **A flag with no value**, naming that flag, `board`, `epic` and `turn` among them.
2. **A flag with an empty value**, naming that flag.
3. **A flag given twice**, naming that flag, but for `--yes`, `--force` and `--quiet`, which carry none.
4. **A missing lease ID:** `id`.
5. **A missing `--project`:** `project`.
6. **`--plan` with `--size`**, in either order: `plan` (architect, 2026-11-24, for v0.10-T01,
   pins P6 and P13).
7. **`--board` with `--plan`**, in either order: `board`.
8. **`--board` with `--size`**, in either order: `board`.
9. **`--epic` with `--plan`**, in either order: `board` when `--board` is on the line, and
   otherwise `epic`.
10. **`--epic` with `--size`**, in either order: `board` when `--board` is on the line, and
    otherwise `epic`.
11. **`--board` without `--epic`:** `epic`, the flag that is missing.
12. **`--epic` without `--board`:** `board`, the flag that is missing.
13. **`--turn` without `--plan` or `--epic`:** `turn`.
14. **`--resident` with a value** (`--resident=<x>`): `resident`. `--resident` given twice is case
    3, naming `resident`.
15. **`--resident` with `--plan`, `--board` or `--epic`**, in either order: `resident`, whether or
    not `--board` is on the line.
16. **`--resident` with a `--size` whose normalized value is neither `xs` nor `m`**, in either
    order: `resident`.
17. **`--wait` with a value** (`--wait=<x>`), to `create` or `get`: `wait`. `--wait` given twice is
    case 3, naming `wait`.
18. **A missing name for `project create`:** `project`.
19. **`project create` with no `--repository`, when no entry of the project list has a repository:**
    `repository`.
20. **`project create` with no `--repository`, when the listed repositories have more than one
    owner:** `repository`.
21. **`--gpu` with `--plan`, `--board` or `--epic`**, in either order: `gpu`, whether or not `--board` is
    on the line.
22. **`--resident` with `--gpu`**, in either order: `resident`.
23. **`--class` with `--gpu`, `--plan`, `--board` or `--epic`**, in either order: `class`, whether or not
    `--board` is on the line.
24. **`--resident` with `--class`**, in either order: `resident`.
25. **`--class` with `--memory`**, in either order: `class`.
26. **`--disk` given more than four times:** `disk`.
27. **A `create` with no `--platform` and no yes**, whether or not it names a size: `platform`.
28. **A `create` with a `--platform`, no size and no yes:** `size`.
29. **`--ephemeral-local-nvme` with a value** (`--ephemeral-local-nvme=<x>`), to `create` or `resize`, names `ephemeral-local-nvme`. The old spelling names `fast-scratch`. A repeat is case 3.
30. **A missing `--host`** names `host`.
31. **Both spellings of the NVMe option** name `ephemeral-local-nvme`, in either order.
32. **`list --all` with a value** names `all`. A repeat is case 3.
33. **`release --retain-data-dir` with `--silent-hour`** names `retain-data-dir`.
34. **`project disks` with only one of `--end-with-lease` and `--confirm`** names `confirm`.
35. **Missing confirmation to stop the calling host** names `yes` (D261).
36. **`release --silent-hour` with a value** names `silent-hour`. A repeat is case 3.

The error schema does not check when `usage` requires `field`. Conformance MUST check each case
([Schemas](#schemas)). It does check that only `usage` names `resident`, and from v1.05 that only
`usage` names `wait`, from v1.22 `fast-scratch`, from v1.25 `ephemeral-local-nvme` and `all`, and from v1.15 that only `usage` and `invalid_value` name `gpu`,
`class` or `label`, from v1.16 `memory` or `disk`, and from v1.20 `for` and from v1.23 `host`. **`--label` adds no case** (D210 Y9), **nor does
`--for`** (D248): what each can be refused for as `usage` is cases 1 to 3, and so it is for `--memory`, but for its pair with `--class`.

**A message MUST NOT echo a secret, and MUST NOT name a backend, a location or a machine (D1)**, but
for `sign_in_expired`'s, which MUST name AWS and `aws login --remote`, and nothing more (D187 F5). A
message SHOULD quote the value that was refused, and SHOULD say how to fix it, as in `TTL '8' has
no unit. Give one, as in '8h'.`

**A message MUST NOT contain a control character** (U+0000 to U+001F, or U+007F), MUST NOT be empty,
and MUST NOT start with a space; the schema refuses each. A quoted value that contains a control
character MUST have each written as `\u` and four lowercase hex digits, as in `\u000a`, or MUST be
left out of the message. In the JSON document that backslash is itself escaped, as `\\u000a`.

**An `internal` message MUST say what failed in agentspace's own words (#0041).** It MUST NOT
carry:
- **An absolute path on the caller's machine, or the caller's user name.** A file a person has to
  fix MAY be named in its home-relative form, such as `~/.ssh/config`, but never inside a
  template's `<why>` ([Messages](#messages)).
- **The output or error text of another program**, such as `ssh-keygen` or the operator's CA
  check.
- **A backend, a location or a machine (D1).**

**The original error is not kept in contract v3, as in v0, v1 and v2.** A build MAY drop it, as the
prototype does, and MUST NOT put it in the error document, on stdout, or in any file
[docs/state.md](state.md) lists. A place to keep it for diagnosis, such as a log, is later and not
blocking. A message such as `agentspace lease create failed: The lease's credential could not be
issued. Nothing was recorded; try again.` is the shape meant.

### Messages

**A `sign_in_expired` message MUST be worded exactly as below** (D188 L4; for a release that fails,
architect, 2026-12-22, for v1.12-T01, pin P6).

**An `unknown_project` message MUST be worded exactly as below** (architect, 2026-12-23, for v1.13-T01,
pin U1), with `<project>` the normalized project, both times.

**Messages are for people.** A caller MUST NOT parse a message; the code, `field`, `lease_id` and
`state` are what a program reads. An implementation SHOULD word its messages as below, and MAY word
them differently where this page does not say MUST.

**Which template fits the cases the table does not spell out** (architect, 2026-11-19, gap FA-08):
- **A TTL of only whitespace** is a value, not an empty one ([Command lines](#command-lines)), and
  takes the TTL's "anything else" template.
- **An ISO form whose `M` comes before any `T`**, such as `P8M`, means months. It takes the "uses
  'M'" template when its `M` is uppercase and ends the value or is followed by a character that is
  not a letter, as the template's row says, so `P8M` and `P1M` take it, and `P1MT1H`, whose `M`
  is followed by `T`, takes "not a duration" (corrected by the architect, 2026-11-19, from
  E0.05-T01-S02's review).
- **A read of the state file that fails for a reason other than its content**, such as access
  denied or a folder at its path, takes the "Records unreadable" template with its own `<why>`.

**In each template:**
- **`'<value>'` is the value as given, untrimmed, in single quotes**, with control characters
  escaped as above. For an unknown option, an unknown command or subcommand, or an unexpected
  argument, it is the whole argument as given, so `--help=yes` is quoted as `'--help=yes'`.
- **`<flag>` is the flag's name in lowercase, `<sub>` is the subcommand, and `<id>` is the
  normalized lease ID.**
- **`<why>` is a short reason in agentspace's own words.** It MUST NOT carry a path, a user name or
  another program's output, and names a file by what it is, such as "the OpenSSH client
  configuration". It MAY end with the system's own error number, as in `the state file stayed in
  use: Windows error 32`, and MUST NOT carry the system's words for it
  ([state.md, Replacing a file](state.md#replacing-a-file)).

| Code | When | Message |
|---|---|---|
| `usage` | Unknown option, top level | `Unknown option '<value>'. Run 'agentspace --help' for its options.` |
| `usage` | Unknown option, `lease` level | `Unknown option '<value>'. Run 'agentspace lease --help' for its options.` |
| `usage` | Unknown option, a subcommand | `Unknown option '<value>' for agentspace lease <sub>. Run 'agentspace lease <sub> --help'.` |
| `usage` | Unknown command | `Unknown command '<value>'. Run 'agentspace --help' for the commands.` |
| `usage` | Unknown subcommand | `Unknown subcommand '<value>'. Run 'agentspace lease --help' for the subcommands.` |
| `usage` | No command | `No command given. Run 'agentspace --help' for the commands.` |
| `usage` | No subcommand | `No subcommand given. Run 'agentspace lease --help' for the subcommands.` |
| `usage` | No value | `Option --<flag> needs a value. Run 'agentspace lease <sub> --help'.` |
| `usage` | Empty value | `Option --<flag> has an empty value. Run 'agentspace lease <sub> --help'.` |
| `usage` | Given twice | `Option --<flag> is given twice. Give it once.` |
| `usage` | `--plan` with `--size` (`create`), in either order | `Options --plan and --size cannot be given together; the plan picks the size. Run 'agentspace lease create --help'.` (architect, 2026-11-24, for v0.10-T01, pin P6) |
| `usage` | `--board` with `--plan` (`create`), in either order | `Options --board and --plan cannot be given together; the epic carries the plan. Run 'agentspace lease create --help'.` (architect, 2026-11-25, for v0.11-T01, pin P4) |
| `usage` | `--board` with `--size` (`create`), in either order | `Options --board and --size cannot be given together; the epic's plan picks the size. Run 'agentspace lease create --help'.` (architect, 2026-11-25, for v0.11-T01, pin P4) |
| `usage` | `--epic` with `--plan` (`create`), in either order | `Options --epic and --plan cannot be given together; the epic carries the plan. Run 'agentspace lease create --help'.` (architect, 2026-11-25, for v0.11-T01, pin P4) |
| `usage` | `--epic` with `--size` (`create`), in either order | `Options --epic and --size cannot be given together; the epic's plan picks the size. Run 'agentspace lease create --help'.` (architect, 2026-11-25, for v0.11-T01, pin P4) |
| `usage` | `--resident` with a value (`create`) | `Option --resident takes no value. Run 'agentspace lease create --help'.` (architect, 2026-12-05, for v1.2-T04, pin P1) |
| `usage` | `--wait` with a value (`create` or `get`) | `Option --wait takes no value. Run 'agentspace lease <sub> --help'.` (D156 T5) |
| `usage` | `--ephemeral-local-nvme` with a value (`create`) | `Option --ephemeral-local-nvme takes no value. Run 'agentspace lease create --help'.` |
| `usage` | `--resident` with `--plan`, `--board` or `--epic` (`create`), in either order | `Options --resident and --<flag> cannot be given together; a resident lease has no plan. Run 'agentspace lease create --help'.`, where `<flag>` is `plan`, `board` or `epic` (architect, 2026-12-05, for v1.2-T04, pin P2) |
| `usage` | `--resident` with a `--size` other than `xs` or `m` (`create`), in either order | `Option --resident takes size xs or m, not '<value>'. Run 'agentspace lease create --help'.`, where `'<value>'` is the `--size` value as given (architect, 2026-12-05, for v1.2-T04, pin P3) |
| `usage` | `--gpu` with `--plan` (`create`), in either order | `Options --gpu and --plan cannot be given together; a plan asks for no GPU. Run 'agentspace lease create --help'.` (D206 G1) |
| `usage` | `--gpu` with `--board` or `--epic` (`create`), in either order | `Options --gpu and --<flag> cannot be given together; the epic's plan asks for no GPU. Run 'agentspace lease create --help'.`, where `<flag>` is `board` or `epic` (D206 G1) |
| `usage` | `--resident` with `--gpu` (`create`), in either order | `Options --resident and --gpu cannot be given together; a resident lease has no GPU. Run 'agentspace lease create --help'.` (D206 G1) |
| `usage` | `--class` with `--gpu` (`create`), in either order | `Options --class and --gpu cannot be given together; a GPU lease has no class. Run 'agentspace lease create --help'.` (D206 G4c) |
| `usage` | `--class` with `--plan` (`create`), in either order | `Options --class and --plan cannot be given together; a plan asks for no class. Run 'agentspace lease create --help'.` (D206 G4c) |
| `usage` | `--class` with `--board` or `--epic` (`create`), in either order | `Options --class and --<flag> cannot be given together; the epic's plan asks for no class. Run 'agentspace lease create --help'.`, where `<flag>` is `board` or `epic` (D206 G4c) |
| `usage` | `--resident` with `--class` (`create`), in either order | `Options --resident and --class cannot be given together; a resident lease has no class. Run 'agentspace lease create --help'.` (D206 G4c) |
| `usage` | `--class` with `--memory` (`create`), in either order | `Options --class and --memory cannot be given together; each asks for the lease's memory. Run 'agentspace lease create --help'.` (D217 M5) |
| `usage` | `--disk` more than four times (`create`) | `Option --disk is given more than 4 times. A lease asks for at most 4 disks.` (D217 K1) |
| `usage` | `--yes`, `--force` or `--quiet` with a value (`create`) | `Option --<flag> takes no value. Run 'agentspace lease create --help'.` (D249) |
| `usage` | No `--platform`, or no size, and no yes (`create`), with nobody asked | `No lease was made. <line> It names no --platform and no --size: name what it needs, or add --yes to take it as parsed. Run 'agentspace lease create --help'.`, where `<line>` is how the request was read ([Output](#output)), as in `No lease was made. That request is parsed as CPU: 2, mem: 4 GiB, OS: linux, arch: arm64, GPU: none. It names ...`. When one alone was left out it reads `It names no --platform:` or `It names no --size:`, and for a `--resident` lease on `windows/amd64`, which takes no `--size`, `It names no --size, which a resident lease on windows/amd64 does not take: add --yes to take it as parsed.` (D249 W6) |
| `usage` | The same (`create`), when the answer was no | The same, with `No lease was made, as you answered.` first (D249 W6) |
| `usage` | Unexpected argument | `Unexpected argument '<value>' for agentspace lease <sub>. Run 'agentspace lease <sub> --help'.` |
| `usage` | No lease ID | `No lease ID given. Run 'agentspace lease <sub> --help'.` |
| `usage` | No `--project` | `Option --project is required. Run 'agentspace lease create --help'.` |
| `usage` | `--board` without `--epic` (`create`) | `Option --board needs --epic, the epic's ticket number. Run 'agentspace lease create --help'.` (architect, 2026-11-25, for v0.11-T01, pin P4) |
| `usage` | `--epic` without `--board` (`create`) | `Option --epic needs --board, the board's ID. Run 'agentspace lease create --help'.` (architect, 2026-11-25, for v0.11-T01, pin P4) |
| `usage` | `--turn` without `--plan` or `--epic` (`create`) | `Option --turn needs a plan, from --plan or --epic. Run 'agentspace lease create --help'.` (architect, 2026-11-25, for v0.11-T01, pin P4) |
| `usage` | No project name (`project create`) | `No project name given. Run 'agentspace project create --help'.` |
| `usage` | `project create` with no `--repository`, no listed repository | `Option --repository is needed, as <owner>/<name>: no listed project has a repository to take the owner from. Nothing was changed. Run 'agentspace project create --help'.` |
| `usage` | `project create` with no `--repository`, listed owners that differ | `Option --repository is needed, as <owner>/<name>: the listed projects' repositories have more than one owner. Nothing was changed. Run 'agentspace project create --help'.` |
| `invalid_value` | `id` | `Lease ID '<value>' is not a UUIDv4. Give the id that create printed.` |
| `invalid_value` | `host` | `Host '<value>' needs a name that says what it is for, such as architect or 0789-win-test-01. Use 3 to 30 lowercase letters, digits and single hyphens, with no hyphen first or last.` |
| `invalid_value` | `project` | For `project create` alone, `Project '<value>' has two hyphens together. Use a single hyphen between words.` |
| `invalid_value` | `project` | `Project '<value>' is not a project name. Use 1 to 32 letters, digits and '-', starting and ending with a letter or digit.` |
| `invalid_value` | `platform` | `Platform '<value>' is not an os/arch pair. Give one as in 'linux/arm64'.` |
| `invalid_value` | `platform`, well formed and not supported (`project create`) | `Platform '<value>' is not one agentspace has. Use linux/arm64, linux/amd64 or windows/amd64.` |
| `invalid_value` | `platform`, other than the entry's (`project create`) | `Project '<name>' is already listed, for <platforms>, and --platform differs. Nothing was changed; agentspace's keeper changes an entry.`, where `<platforms>` is the entry's, separated by `, ` |
| `invalid_value` | `repository` (`project create`) | `Repository '<value>' is not a GitHub repository. Give it as <owner>/<name>, as in 'example/demo'.` |
| `invalid_value` | `repository`, other than the entry's (`project create`) | `Project '<name>' is already listed, with repository '<repository>', not '<value>'. Nothing was changed; agentspace's keeper changes an entry.` For an entry with none, `with no repository` takes the place of `with repository '<repository>', not '<value>'` |
| `invalid_value` | `profile` | `Profile '<value>' is not a profile name. Give name or name@version, as in 'agent-linux'; a version is 1 or more.` |
| `invalid_value` | `plan` | `Plan '<value>' is not a valid plan: <why>.`, where `<value>` is the `--plan` argument as given, never made a full path, and `<why>` is one of those [Plan](#plan) lists, word for word (architect, 2026-11-24, for v0.10-T01, pins P7 and P12) |
| `invalid_value` | `board`, not a board ID | `Board '<value>' is not a board ID. Give the board's UUID, as in '0a1b2c3d-...'.` (architect, 2026-11-25, for v0.11-T01, pin P5) |
| `invalid_value` | `epic`, not a ticket number | `Epic '<value>' is not a ticket number. Give the epic's ticket as digits, as in '52'.` (architect, 2026-11-25, for v0.11-T01, pin P5) |
| `invalid_value` | `board` or `epic`, refused by the board read | As [The board read](#the-board-read)'s table gives each, and for a description, `Epic '<value>' carries no usable plan: <why>.`, `<why>` as [The plan block](#the-plan-block) gives it (D83, D86; architect, 2026-11-25, for v0.11-T01, pins P11 and P13) |
| `invalid_value` | `turn`, outside a turn name's form | `Turn '<value>' is not a turn name. Give the plan's turn name, as in 'T01'.` (architect, 2026-11-25, for v0.11-T01, pin P12) |
| `invalid_value` | `turn`, naming no turn of the plan | `Turn '<value>' is not a turn of the plan; its turns are <turns>.`, where `<turns>` is every turn's name, in the plan's order, each in single quotes and quoted raw, as the plan writes it, separated by `, `, as in `'T01', 'T02', 'T03'` (architect, 2026-11-25, for v0.11-T01, pin P5) |
| `invalid_value` | `size` | `Size '<value>' is not a size. Use 1 to 8 letters and digits, as in 'm'.` |
| `invalid_value` | `gpu` | `GPU '<value>' is not a GPU that agentspace offers. Use l4 or l40s.` |
| `invalid_value` | `class` | `Class '<value>' is not a class that agentspace offers. Use c, m or r.` |
| `invalid_value` | `memory` | `Memory '<value>' is not a whole number of GiB that agentspace takes. Give 1 to 65536, as in '64'.` |
| `invalid_value` | `disk`, a speed after the GiB | `Disk '<value>' asks for a speed, and a disk has a size alone. Leave out what comes after the GiB, as in 'agentspace-git-repo:128'.`, or on a Windows platform the same with `as in 'D:128'.` |
| `invalid_value` | `disk`, outside its form, on a platform that takes names | `Disk '<value>' is not a disk. Give <name>:<GiB>, as in 'agentspace-git-repo:128'.`, where `<name>` and `<GiB>` are written so |
| `invalid_value` | `disk`, outside its form, on a Windows platform | `Disk '<value>' is not a disk. Give <letter>:<GiB>, as in 'D:128'.`, where `<letter>` and `<GiB>` are written so |
| `invalid_value` | `disk`, the reserved name on any platform | `Disk '<value>' uses the name reserved for --ephemeral-local-nvme. Give --ephemeral-local-nvme without a size.` |
| `invalid_value` | `disk`, one letter as its name, on a platform that takes names | `Disk '<value>' is named by a letter, which is for Windows alone. Name it for what is on it or for its ticket, as in 'agentspace-git-repo' or '9876-scratch-storage'.` |
| `invalid_value` | `disk`, any other name that is not one | `Disk '<value>' has no useful name. Use at least two words of lowercase letters and digits with single hyphens between them, 3 to 40 characters in all, that say what is on it or which ticket it is for, as in 'agentspace-git-repo' or '9876-scratch-storage'.` |
| `invalid_value` | `disk`, not `D` to `G`, on a Windows platform | `Disk '<value>' is not named by a letter from D to G, which every disk on Windows is, as in 'D:128'.` |
| `invalid_value` | `disk`, its GiB | `Disk '<value>' has no size that agentspace takes. Give a whole number of GiB from 32 to <most>.`, where `<most>` is `512`, or `16384` on a Windows platform |
| `invalid_value` | `disk`, given twice | `Disk '<name>' is given twice. Give each disk once.`, where `<name>` is the disk's normalized name |
| `invalid_value` | `for` | `project`'s message: `Project '<value>' is not a project name. Use 1 to 32 letters, digits and '-', starting and ending with a letter or digit.` |
| `invalid_value` | `label` | `Label '<value>' is not a label. Give a ticket, 1 to 6 digits with or without '#', alone or with a word behind it, as in '0553-tests', or a keyword of 1 to 40 letters, digits, '.', '_' and '-' that starts with a letter.` |
| `invalid_value` | `ttl`, all digits once trimmed | `TTL '<value>' has no unit. Give one, as in '8h'.` |
| `invalid_value` | `ttl`, anywhere in the trimmed value, a digit, optional whitespace, then an uppercase `M` that ends the trimmed value or is followed by a character that is not a letter, so `1M30s` and `P1M` take it and `8Mx` does not (architect, 2026-11-19) | `TTL '<value>' uses 'M', which could mean months or minutes. Write minutes as 'm' or 'min'.` |
| `invalid_value` | `ttl`, anything else | `TTL '<value>' is not a duration. Give one as in '8h', '90m', '1h30m', '2 hours' or 'PT8H'.` |
| `invalid_value` | `state` | `State '<name>' is not a state. Use pending, ready, expired, released or unsatisfiable.`, where `<name>` is the one name refused, trimmed, and so `''` for an empty name |
| `out_of_range` | `ttl` | `TTL '<value>' is outside the allowed range. Give from 1m to 24h; it is never clamped.` |
| `not_found` | Any subcommand | `No lease has ID '<id>'.` The prototype's `renew` and `release` say `No lease has the ID '<id>'.` |
| `invalid_state` | `renew` | `Lease '<id>' is <state>, and only a ready lease can be renewed. <advice>`, where `<advice>` is `Create a new lease.` for `expired`, `Wait for it to be ready.` for `pending`, and `The <state> state is final.` for `released` and `unsatisfiable` |
| `invalid_state` | `touch`, from v1.05 | `Lease '<id>' is <state>, and only a ready or pending lease can be touched. <advice>`, where `<advice>` is `Create a new lease.` for `expired`, and `The <state> state is final.` for `released` and `unsatisfiable` |
| `unknown_project` | `project limits`, `project disks` and `project show` | `Project '<project>' is not listed. Check the name or add the project first.` |
| `unknown_project` | `create`, from v1.13 | `Project '<project>' is not known to agentspace. No lease was made. Check the name, or create the project with 'agentspace project create <project>', then run this command again.` |
| `sign_in_expired` | `create`, and `create --wait` before its lease is made | `agentspace lease create failed: your AWS sign-in has expired or is missing, and nothing in agentspace works without it. No lease was made. Run 'aws login --remote', open its link in a fresh Incognito window, then run this command again.` |
| `sign_in_expired` | `create --wait`, once its lease is made and is released | `agentspace lease create failed: your AWS sign-in has expired or is missing, and nothing in agentspace works without it. Lease <id> was released. Run 'aws login --remote', open its link in a fresh Incognito window, then run this command again.` |
| `sign_in_expired` | `create --wait`, once its lease is made and its release fails | `agentspace lease create failed: your AWS sign-in has expired or is missing, and nothing in agentspace works without it. Lease <id> could not be released; release it with 'agentspace lease release <id>'. Run 'aws login --remote', open its link in a fresh Incognito window, then run this command again.` |
| `sign_in_expired` | `get --wait` | `agentspace lease get failed: your AWS sign-in has expired or is missing, and nothing in agentspace works without it. The lease is unchanged. Run 'aws login --remote', open its link in a fresh Incognito window, then run this command again.` |
| `sign_in_expired` | `renew` | `agentspace lease renew failed: your AWS sign-in has expired or is missing, and nothing in agentspace works without it. The lease was not renewed. Run 'aws login --remote', open its link in a fresh Incognito window, then run this command again.` |
| `sign_in_expired` | `touch` | `agentspace lease touch failed: your AWS sign-in has expired or is missing, and nothing in agentspace works without it. The lease was not touched. Run 'aws login --remote', open its link in a fresh Incognito window, then run this command again.` |
| `internal` | Records unreadable | `The lease records could not be read: <why>. Nothing was changed.`, where `<why>` is `the state file is not valid` for a file that does not validate, and otherwise says what kept it from being read, as in `the state file could not be opened` (gap FA-08) |
| `internal` | Key missing (`renew`) | `agentspace lease renew failed: The lease's key could not be found, so no certificate can be issued. Nothing was changed.` (gap FA-08) |
| `internal` | Records busy | `The lease records are busy: another agentspace lease command held them for 30 seconds. Try again.` |
| `internal` | Records unwritable | `The lease records could not be written: <why>. Nothing was changed.`, where `<why>` is, for example, `two records share an ID`, `the change is not valid` or `the state file could not be replaced: Windows error 5` ([docs/state.md](state.md#replacing-a-file)) |
| `internal` | No CA (`create`, `renew`) | `agentspace lease <sub> failed: agentspace's certificate authority has not been set up, so no certificate can be issued. Nothing was changed; the operator sets it up.` |
| `internal` | Alias cannot be set up (`create`) | `agentspace lease create failed: The host alias could not be added to the OpenSSH client configuration: <why>. No lease was recorded.`, where `<why>` says what a person has to fix, as in `its Include line for agentspace is inside a Host block, and has to move to the top of the file`. It does not say that nothing was changed, since the line that pulls aliases in MAY have been added ([Concurrency and atomicity](#concurrency-and-atomicity)) |
| `internal` | CA not usable (`create`, `renew`) | `agentspace lease <sub> failed: agentspace's certificate authority is not usable. Nothing was changed; the operator's ca command says why.` It never carries the check's own output ([docs/state.md](state.md#creation-in-order)) |
| `internal` | Way to reach the host not found (`create`) | `agentspace lease create failed: The lease's way to reach its host cannot be found: agentspace's ProxyCommand program is not installed beside this program. No lease was recorded.` ([docs/state.md](state.md#the-alias-file)) |
| `internal` | No home folder | `agentspace lease <sub> failed: The home folder is not set (USERPROFILE is unset or empty), so agentspace cannot find its files. Nothing was changed.`, for unset and empty alike (gap FA-08) ([docs/state.md](state.md#the-home-folder)) |
| `internal` | A relative home or state or ssh folder, and the working folder cannot be read | `agentspace lease <sub> failed: The working folder cannot be read, so a relative folder in the environment cannot be made a full path. Nothing was changed.`, only when such a folder is relative and the command needs it ([docs/state.md](state.md#the-home-folder)) (architect, 2026-11-19, for E0.05-T03-S02) |
| `internal` | The project list is busy (`project create`) | `agentspace project create failed: The project list is busy: another agentspace command held it for 30 seconds. Nothing was changed; try again.` |
| `internal` | The project list cannot be locked, read or written (`project create`) | `agentspace project create failed: The project list could not be <locked, read or written>: <why>. Nothing was changed.`, where `<why>` is, for example, `the file could not be opened` or `it is not JSON` |
| `internal` | Records cannot be locked | `The lease records could not be locked: <why>. Nothing was changed.`, for a failure to open the lock that is not another command holding it ([docs/state.md](state.md#the-lease-state-lock)) |
| `internal` | No driver (`create`) | `agentspace lease create failed: No lease driver is available. Nothing was recorded.` |
| `internal` | The board read (`create`) | As [The board read](#the-board-read)'s table gives each, in agentspace's own words (D86, #0041) |
| `internal` | Unknown stored driver (`renew`, `release`) | `agentspace lease <sub> failed: The lease was placed by a driver this agentspace does not have. Nothing was changed.` It never names the driver ([docs/driver.md](driver.md#the-drivers-name)) |
| `internal` | Alias file is not this lease's (`release`) | `agentspace lease release failed: The lease's host alias file belongs to another lease or to no lease, so nothing was deleted. A person has to move that file.` ([docs/state.md](state.md#release-and-what-it-leaves)) |
| `internal` | Credential or alias not deleted (`release`) | `agentspace lease release failed: The lease's local key, certificate or host alias could not be deleted: <why>. Run release again to finish.` |
| `internal` | Records unwritable after a ready place (`create`), its undo leaving nothing | `agentspace lease create failed: The lease records could not be written: <why>. No lease was recorded.`, never "Nothing was changed", since the `Include` line, a backup and `agentspace.d` MAY stay ([docs/state.md](state.md#creation-in-order)) (architect, 2026-11-19, for E0.05-T03-S02) |
| `internal` | Records unwritable after a ready place (`create`), its undo leaving files | `agentspace lease create failed: The lease records could not be written: <why>. No lease was recorded, and these could not be removed: <leftover>, <leftover>.`, each leftover named as [Concurrency and atomicity](#concurrency-and-atomicity) says; when the undo failed and named none, the last sentence is `No lease was recorded, but some of the lease's files could not be removed.` (architect, 2026-11-19, for E0.05-T03-S02) |
| `internal` | Records unwritable (`renew`), and the previous certificate not put back | `agentspace lease renew failed: The lease records could not be written: <why>. Its previous certificate could not be put back; renew the lease again.` (architect, 2026-11-19, for E0.05-T03-S02) |
| `internal` | `AGENTSPACE_PROXY_COMMAND` not valid text (`create`) | `agentspace lease create failed: AGENTSPACE_PROXY_COMMAND is not valid text. Nothing was recorded.`, before any driver is asked. A `SystemRoot` that is not valid text is read as unset ([docs/state.md](state.md#the-alias-file)) (architect, 2026-11-19, for E0.05-T03-S02) |
| `internal` | Anything else | `agentspace lease <sub> failed: <what failed>`, where `<what failed>` meets the rules above. Before a subcommand is read, it is `agentspace lease failed: <what failed>`, and a message that would otherwise be empty is `agentspace lease failed.` **For `project create`, this row, "No home folder" and the working folder's row say `agentspace project create failed:` in place of `agentspace lease <sub> failed:`** |

**From v1.15 a `ready` `create` whose host could not be named in the console writes this line to stderr**, exactly, which
is a warning and not an error document (#0585; D210 Y4), and ends in one line feed:

```
agentspace lease create: warning: The lease is ready, but its host's name in the console could not be set: <why>. The next lease made ready on that host sets it.
```

`<why>` is one of these. The line holds no ID, alias or path, names no backend (D1), and holds nothing the backend said:

| `<why>` | When |
|---|---|
| `the host is not known` | agentspace has no record of the host that the call needs. No call was made |
| `the program that sets it could not be started` | It is missing, or did not start |
| `there was no answer within 10 seconds` | The call was ended at its bound |
| `the sign-in has expired` | The backend's own tool said that the sign-in has expired or is missing |
| `the call that sets it was refused` | The call failed in any other way |

## Environment

**These environment variables change where the CLI reads and writes.** Each is read when a command
starts, and one that is unset or empty means the default.

| Variable | When set and not empty |
|---|---|
| `AGENTSPACE_STATE_DIR` | Every command keeps its lease records in this folder instead of the default ([docs/state.md](state.md)). |
| `AGENTSPACE_SSH_DIR` | `create` makes the lease's alias usable from the OpenSSH client folder named here, instead of the calling user's own, and `release` removes it from there ([docs/state.md](state.md)). From v1.0-T00, `create`, `renew` and `release` keep the project's stable alias there too ([docs/state.md, A project's stable alias](state.md#a-projects-stable-alias)). |
| `AGENTSPACE_PROXY_COMMAND` | `create` gives the alias this command as its way to reach the lease's host, instead of agentspace's own ([docs/driver.md](driver.md)). |
| `AGENTSPACE_PROVISION_CMD` | From agentspace's v0.07 release (#0047): the full path of the program that `create` and `get` start, instead of agentspace's own, when a lease's compute has to be made, from v0.09 (#0049) when its size has to be changed, or when a `pending` lease has to be placed ([docs/driver.md](driver.md#starting-a-provisioning-run)). It changes no output. |
| `AGENTSPACE_SSH_CMD` | From agentspace's v1.08 release (#0453; D172 K7): the full path of the program that `touch` and `renew` start for their one ssh connection to the lease's host, in place of Windows OpenSSH's `ssh.exe` under `%SystemRoot%\System32\OpenSSH`, which is never looked for on the `PATH` ([`touch`](#agentspace-lease-touch)). It changes no output but for the warning line when that program cannot be started or does not end 0. |
| `AGENTSPACE_AWS_CMD` | From agentspace's v1.12 release (#0501; D187): the full path of the program that [the sign-in check](#the-sign-in-check) starts, in place of the AWS CLI, as the operator reads it ([docs/operator.md](operator.md#the-test-seam)). From v1.15 a `create` whose lease is `ready` starts it for the host's name in the console too (#0585). It changes no output but for a `sign_in_expired` error and that call's warning line. |
| `AGENTSPACE_WAIT_SECONDS` | From agentspace's v1.05 release (#0434): the bound of `create --wait` and `get --wait`, in whole seconds from 1 to 1800, in place of 30 minutes, so that a check of the wait need not take 30 minutes (D156 T6). Read only by a command given `--wait`, which ends at its first poll once more than this many seconds have passed, never before them (D156 T12). Unset or empty, it is 1800; set but outside 1 to 1800, or not whole seconds in ASCII digits alone, it is read as unset, 1800 (D156 T6). It changes no output but for when the wait ends. |

- **They exist so that a check, or a worktree, can run the CLI without touching the caller's real
  leases or OpenSSH configuration.** A caller in normal use MUST NOT set them.
- **`AGENTSPACE_SSH_CMD` is a check's variable, as `AGENTSPACE_PROVISION_CMD` is** (D172 K7): a
  caller in normal use MUST NOT set it. **A check whose `touch` or `renew` could reach a `ready`
  lease on a Linux or a `windows/amd64` host MUST set it to a stand-in**, so that it never starts a
  real ssh or reaches a real host. A check that expects no such start SHOULD set it to a stand-in that fails when
  started, as the conformance harness does by default for every lease CLI run
  ([conformance.md](conformance.md)).
- **`AGENTSPACE_AWS_CMD` is a check's variable too**, and a caller in normal use MUST NOT set it. **A check
  that runs a `create`, `renew`, `touch` or `--wait` MUST set it to a stand-in**, so that it never makes a
  real call, as the conformance harness does by default for every lease CLI run
  ([conformance.md](conformance.md)). When it is unset, the check looks for the AWS CLI where the operator
  does, `PATH` included ([docs/operator.md](operator.md#programs-it-starts)), and one that is not found is a
  check that could not be made.
- **`AGENTSPACE_WAIT_SECONDS` is a check's variable, as `AGENTSPACE_PROVISION_CMD` is** (D156 T6): a
  caller in normal use MUST NOT set it, and a caller that wants a shorter wait than 30 minutes
  polls with `get` itself. A value that is set but outside 1 to 1800, or is not whole seconds in
  ASCII digits alone, is read as unset, so the bound is 1800 (D156 T6); it is no error.
- **A check whose `create` or `get` could reach `pending` MUST set `AGENTSPACE_PROVISION_CMD` to a
  stand-in**, so that it never starts the real work ([docs/driver.md](driver.md#conformance-cases-for-v007)).
  From v0.09 (#0049), a `create` for a project whose compute exists can reach `pending` too: while
  another lease of the project is `pending`, when that compute's size is not yet recorded, and when
  it is not the size asked for and no other lease of the project is `ready`
  ([A host's life follows its leases](#a-hosts-life-follows-its-leases); D66, D67).
- **A check that sets `AGENTSPACE_SSH_DIR` MUST keep the same value from `create` to `release`**,
  since `release` removes the alias from the folder named when it runs. `renew` does not touch the
  lease's alias, and gives its driver neither `AGENTSPACE_SSH_DIR` nor `AGENTSPACE_PROXY_COMMAND`.
  **From v1.0-T00 `renew` reads `AGENTSPACE_SSH_DIR` for the project's stable alias alone**, which
  it updates in the folder named there, so a check MUST keep the value the same for `renew` too
  ([docs/state.md, A project's stable alias](state.md#a-projects-stable-alias); architect,
  2026-11-29, for v1.0-T00b, pin S-RENEW-SSH (P11)).
- **A lease that is `pending` gets its alias later, in the OpenSSH client folder and with the
  transport of the `create` or `get` that started the work placing it**
  ([docs/driver.md](driver.md#starting-a-provisioning-run)). So a check MUST keep
  `AGENTSPACE_STATE_DIR`, `AGENTSPACE_SSH_DIR` and `AGENTSPACE_PROXY_COMMAND` the same across a
  `pending` lease's `create`, every `get` of it and its `release`.
- **No variable of agentspace's moves the project list**, `AGENTSPACE_STATE_DIR` included, so a check that
  runs `project create` MUST point `USERPROFILE` at a throwaway home of its own (from v1.13; D191 P2).
- **`LOCALAPPDATA` is the caller's system's, not agentspace's, and from v2 `create --board` finds
  localswim's service receipt under it**, at localswim's documented path,
  `<LOCALAPPDATA>\localswim-v2\service.json` ([The board read](#the-board-read); architect,
  2026-11-25, for v0.11-T01, pin P16). Unset, empty or only whitespace, a `create --board` fails
  with `internal`; no other command reads it. **No `AGENTSPACE_*` variable names the receipt**
  (architect, 2026-11-25, for v0.11-T01, pin P9).
- **A check that runs `create --board` MUST point `LOCALAPPDATA` into a throwaway home of its
  own**, holding a stand-in receipt whose `base` is a stand-in board's and whose
  `credential_directory` holds a stand-in `bot.json`, so that it never reads the caller's real
  receipt, Bot credential or board (D86; architect, 2026-11-25, for v0.11-T01, pin P16). The conformance harness already points
  `LOCALAPPDATA` into its throwaway home ([conformance.md](conformance.md)).
- **No other environment variable changes the contract's behavior, beyond `LOCALAPPDATA` for the
  board read** (architect, 2026-11-25, for v0.11-T01, pin P16). `HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY` and `NO_PROXY`, in any case,
  change nothing: the board read never goes through a proxy ([The board read](#the-board-read)).
  Variables that the caller's own system uses to name a home folder are
  [docs/state.md](state.md)'s.

## Schemas

**Every JSON document in this contract has a schema under [`schemas/`](../schemas), in JSON Schema
draft 2020-12, one file per document (D20).** The names follow `<document>.<direction>.schema.json`:

| Schema | Document | Used by |
|---|---|---|
| `lease.output.schema.json` | One lease | Output of `create`, `get`, `renew`, `release`, `touch` |
| `lease-list.output.schema.json` | A list of leases | Output of `list` |
| `error.output.schema.json` | One error | Stderr of every command that fails |
| `project-create.output.schema.json` | One project, from v1.13 | Output of `project create` |
| `project-limits.output.schema.json` | Effective limits, from v1.24 | Output of `project limits` |
| `project-show.output.schema.json` | Project inventory, from v1.24, with disk terms from v1.25 | Output of `project show` |
| `project-disks.output.schema.json` | Disk terms, from v1.25 | Output of `project disks` |
| `lease-create.input.schema.json` | A `create` request | The flags of `create` |
| `lease-get.input.schema.json` | A `get` request | The argument of `get` |
| `lease-renew.input.schema.json` | A `renew` request | The argument and flag of `renew` |
| `lease-touch.input.schema.json` | A `touch` request, from v1.05 | The argument of `touch` |
| `lease-release.input.schema.json` | A `release` request | The argument of `release` |
| `lease-list.input.schema.json` | A `list` request | The flags of `list` |
| `plan.input.schema.json` | A plan | The file `--plan` names, an epic's plan block, and the `plan` of a `create` request ([Plan](#plan)) |

- **Output schemas are strict:** `additionalProperties` is false everywhere, every field that is
  always present is required, each state and each error code requires and forbids its own fields,
  and IDs and times have patterns. `format` is given as well, but only as an annotation, since
  validators need not enforce it.
  - **A message, in an error or in a reason, MUST NOT be empty or start with a space**, and holds
    no control character.
  - **A lease's `reasons` holds 1 to 7 items, each code at most once.** Their order is in
    [Fields](#fields); a schema cannot check it.
  - **The lease and list schemas MUST refuse a `plan_too_large` reason that is not alone**, and a
    lease that has one without `sized_for` or with a `size` other than `xl` (D81; architect,
    2026-11-24, for v0.10-T01, pin P15). Conformance MUST check the same rule against what the
    CLI prints.
  - **From contract v3 (v1.2), the lease and list schemas allow `resident` as `true` alone** (`const`), and
    refuse a resident lease with `sized_for` or with a `size` other than `xs` or `m` (D138 R2, D139
    E2; architect, 2026-12-05, for v1.2-T04, pin P6), or from v1.15 `xl` on `windows/amd64` (D206 G4b). A lease without the member validates as before.
  - **From v1.15 they allow `gpu` as `l4` or `l40s` alone**, and refuse a lease that holds it beside
    `sized_for` or `resident` (D206 G2). They tie it to no platform or size, since an `unsatisfiable`
    lease keeps the one it asked for. **They allow `class` as `c`, `m` or `r` alone in the same way**, and refuse it
    beside `gpu` too (D206 G4c).
  - **From v1.15 they allow `label` in its normalized form alone** (D210 Y9): `#` and 4 to 6 digits, the first not `0`
    when there are 5 or 6, from v1.20 alone or with `-` and a word behind it (D248), or a keyword. They refuse it beside no
    other member.
  - **From v1.22 the lease and list schemas allow `fast_scratch` only as `true`** (D257 F2).
    The request schema refuses `fast-scratch` as a data disk name. The output and state schemas still accept it
    for a lease created before v1.22.
  - **From v1.20 they allow `for` as a normalized project name alone**, never `null`, and refuse it beside no other member
    (D248).
  - **From v1.16 they allow `memory_gib` as a whole number from 1 to 65536**, and refuse it beside a `class` (D217 M5),
    **and `disks` as 1 to 4 disks**, each with a letter where the lease's platform is a `windows/...` one and a name on
    every other, each within its GiB (D217 K2, D219 N1). Neither member is ever `null`. They tie neither to a size, since
    an `unsatisfiable` lease keeps what it asked for. **From v1.17 a disk there MAY still have `iops` and `mbps`, with
    their ranges, neither ever `null`, since a lease made before v1.17 holds them** (D230 X3).
    - **They check a name's form alone, never what its words say.** `data-disk` validates, though `create` refuses it: a
      word that is taken to say nothing MAY be added later ([Disk](#disk)), and that MUST NOT make a lease document, or a
      lease state file that a build has already written, not valid. The state file's schema does the same.
    - **They do not check a name given twice**, but for a letter. A lease state file that names one disk of a lease twice
      is not valid all the same
      ([docs/state.md](state.md#what-a-leases-memory-and-disks-add)).
  - **The error schema does not check which `usage` errors carry `field`.** It allows `field` on
    any `usage` error and requires it on none, because the cases that MUST carry it
    ([Exit codes and errors](#exit-codes-and-errors)) differ from the others only in what went
    wrong, which the document does not say in any member a schema can test. A conformance check
    MUST test that rule itself, case by case.
- **Every anchored output pattern ends with `$(?!\n)`, not a bare `$`.** In .NET's and Python's
  regular expressions, `$` also matches before a final line feed, so a bare `$` would accept
  `"swimcoach\n"`. `(?!\n)` means the same in ECMA-262, .NET and Python, and costs nothing where
  `$` is already strict.
- **Input schemas are tolerant in form and strict in meaning.** They accept the spellings in
  [Values](#values), allow `null` for an optional member to mean "not given", and refuse unknown
  members, because an unknown member is most likely a misspelled one whose value would otherwise
  be dropped. A range (the TTL limits) cannot be checked by a pattern, so passing the schema does
  not make a TTL acceptable. The contract sets no length limit on a TTL; a hosted API MAY limit a
  request's size.
- **The plan's schema, `plan.input.schema.json`, is strict in form as well as in meaning:** a
  plan's names, models and efforts are matched as written, and nothing in a plan is trimmed or
  case-folded ([Plan](#plan); architect, 2026-11-24, for v0.10-T01, pins P2 and P3). Like every
  input schema, it allows `null` for an optional member to mean "not given" (architect,
  2026-11-24, for v0.10-T01, pin P21). Passing it never makes a plan acceptable: what a schema
  cannot see, such as a cycle in `after`, an `after` naming no subagent of its story, two names
  alike where [Plan](#plan) forbids it, and a member name given twice, is found once the plan is
  parsed, and refused with `invalid_value` for `plan`. A file's leading byte order mark is the file's, and is
  not in the document the schema sees. **A turn's `budget_minutes` is an `integer` from 1 to 960,
  or `null`** (D85), and a turn MAY leave it out, so every plan v1's schema accepted is accepted.
  **JSON Schema's `integer` accepts a whole number in any form, so the schema accepts
  `budget_minutes` written as `90.0` or `9e1`, and the program refuses it**, since it MUST be
  written as digits alone ([Plan](#plan); architect, 2026-11-25, for v0.11-T01, pin P24). The
  schema's own description lists it among the checks it cannot make.
- **The `create` request schema, `lease-create.input.schema.json`, refuses what the command line
  refuses as a `usage` error among `plan`, `board`, `epic`, `turn` and `size`** (architect,
  2026-11-25, for v0.11-T01, pin P6): a `board` without an `epic` or the reverse, a `board` and
  `epic` beside a `plan` or a `size`, a `plan` beside a `size`, and a `turn` with neither a `plan`
  nor a `board`, each counting `null` as not given. `turn` is matched exactly, with no whitespace
  allowed around it, as [Turn](#turn) is never trimmed; `board` and `epic` allow surrounding
  whitespace, as the values they stand for do. **From contract v3 (v1.2) it refuses a `resident` of `true`
  beside a `plan`, `board` or `epic`, or beside a `size` other than `xs` or `m`** (architect, 2026-12-05, for v1.2-T04).
  **From v1.15 it refuses a `gpu` beside a `plan`, `board` or `epic`, or a `resident` of `true`** (D206 G1),
  and a `class` beside any of those or a `gpu` (D206 G4c). **It refuses a `label` beside nothing** (D210 Y9), nor, from
  v1.20, a `for` (D248).
  **From v1.16 it refuses a `memory_gib` beside a `class`** (D217 M5), and `disks` beside nothing. **From v1.17 it
  refuses an `iops` or a `mbps` in a disk** (D230 X10).
- **Input patterns accept whitespace as one character class that lists the `White_Space`
  characters of [Input tolerance](#input-tolerance) and no others**, written out as
  `[\t-\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]`, never as `\s`. `\s`
  means a different set in each engine: ECMA-262's lacks U+0085 and has U+FEFF, and PowerShell's
  `Test-Json` matched only the ASCII ones when it was tried on 2026-11-18. The patterns still
  match the whole value: a `$` that also matches before a final line feed lets nothing through,
  because the class before it already accepts trailing whitespace, a line feed included, which is
  then trimmed. So U+FEFF, which is not trimmed, fails the schema as it fails the CLI.
- **An input schema MAY accept more than [Values](#values) does, and MUST NOT accept less.**
  Passing an input schema never makes a value acceptable: a TTL's range, for one, is checked
  after it is parsed, and [Values](#values) decides.
- **The v3 CLI takes flags and arguments only, and never reads a JSON request.** The JSON it reads
  is a plan, from the file `create --plan` names or from an epic's `agentspace-plan` block, and
  localswim's receipt, credential and answer for that epic ([The board read](#the-board-read)),
  none of which is a request ([Plan](#plan)). An input document defines a request: its members are the flags and arguments of
  the same names, except that a request's `plan` holds the plan itself where `--plan` names a
  file, and no request member carries a path (architect, 2026-11-24, for v0.10-T01, pin P19). It
  is what a request is validated against, and a hosted API (card #0011) MUST accept it as JSON. In
  JSON, insignificant whitespace is allowed anywhere.
- **Each schema is self-contained**, with shared parts copied into its own `$defs`, because
  PowerShell's `Test-Json -SchemaFile` does not resolve a `$ref` to another file. The lease
  definition in the list schema's `$defs` MUST stay identical to the lease schema's. **The plan in
  `lease-create.input.schema.json`'s `$defs` is a copy of `plan.input.schema.json`'s definition of
  a plan, and MUST stay identical to it**, so the two accept exactly the same plans (D76;
  architect, 2026-11-24, for v0.10-T01, pins P8 and P19).
- **Each schema has samples in [`schemas/samples/`](../schemas/samples)**, named
  `<schema name>.<case>.json`, which MUST validate, `plan.input.schema.json` among them. Documents
  that MUST NOT validate are in `schemas/samples/invalid/` under the same naming, at least one per
  output schema. A check MUST validate both with a real draft 2020-12 validator and fail on any
  mismatch.
  - Note on where this came from: the prototype's check is `scripts/test-schemas.ps1`, which uses
    PowerShell's `Test-Json`; on 2026-11-18 the samples were also checked with Python's
    `jsonschema` 4.19.
- **`project create` has no request schema** (v1.13): a request schema is for the hosted API's leases, and
  a project is added on the caller's machine alone.
- **A schema's `$id` names it and is not a download address.** Each top-level schema's `$id`
  carries the contract version, `v3`:
  `https://github.com/SixbucksSolutions/agentspace/schemas/v3/<file name>`, and its title says
  contract v3 (D138 R3, as the architect ruled it for #0352; as v2's did from v0.11, D87, D89).
- **Contract v3, agentspace's v1.2 release, changes four schemas' validation from v2's**, and
  every schema's `$id` and title (D138 R3, ruled for #0352): the lease and list schemas gain
  `resident`, the error schema the `field` value `resident`, which `usage` alone names, and the
  create request schema a `resident` member and its refusals. **New samples show each:** `lease.output.resident-ready.json`,
  `lease.output.resident-released-m.json`, `lease-list.output.resident.json`,
  `lease-create.input.resident.json`, `error.output.usage-resident-with-plan.json` and
  `error.output.usage-resident-with-size.json` MUST validate; under `invalid/`, a lease whose
  `resident` is `false`, a resident lease of size `l`, one with `sized_for`, a list whose lease has
  a `null` `resident`, an `invalid_value` naming `resident`, and a request with `resident` beside a
  plan or a size `l`, MUST NOT. Every sample v1.0 had validates against v3's schemas as before.
- **agentspace's v0.12 release changed no schema's validation, version or `$id`, and `schemas/`
  stayed v2's** (D93), with no copy under `schemas/v2/` until contract v3. The platform and profile patterns are
  open, and `ssh.user`'s has allowed a Windows user name since v0, so every lease v0.12 prints
  validates against the v2 schemas as v0.11 left them. **Two samples show it:**
  `lease.output.ready-linux-amd64.json`, a `ready` `linux/amd64` lease with `agent-linux` and
  `ssh.user` `ubuntu`, and `lease.output.ready-windows-amd64.json`, a `ready` `windows/amd64`
  lease with `agent-windows` and `ssh.user` `agent`, each of which MUST validate against
  `lease.output.schema.json`.
- **One description changes in v0.12** (architect, 2026-11-26, for v0.12-T01, pin P36): the
  create request schema's `profile` says that null or absent means the platform's default
  profile, as [Profile](#profile) gives it, where it said `agent-linux`. It changes no validation,
  version or `$id`, and `schemas/v1/` and `schemas/v0/` keep their own wording.
- **The v2 samples that showed an unsupported platform use `windows/arm64`** (D98; architect,
  2026-11-26, for v0.12-T01, pin P20), and those that quote a reason's message quote the v0.12
  wording ([Fields](#fields)). Nothing under `schemas/v1/` or `schemas/v0/` changes (D76, D87).
  `lease-create.input.unsupported.json` asked for `linux/x86_64`, which is now supported, and asks
  for `windows/arm64` instead; `lease-create.input.amd64-alias.json` keeps a request whose
  architecture is written `x86_64` among the samples.
- **Contract v2's schemas and samples are kept under `schemas/v2/`** (D138 R3, as the architect
  ruled it for #0352): its nine schemas, and their samples under `schemas/v2/samples/`, the invalid
  ones under `schemas/v2/samples/invalid/`, each byte for byte as v1.0 left them, `$id`s and titles
  unchanged. They are not v3's schemas, and MUST NOT change.
  - **They show what v3 keeps of v2** ([Versioning](#versioning)): every document that a command
    line without `--resident` prints, error documents included, when no lease it shows is resident,
    MUST validate against its v2 schema as well as its v3 one, and v3's conformance MUST check it
    (D138 R3, ruled for #0352). From v1.15 the same holds of a command line with none of `--resident`,
    `--gpu`, `--class` and `--label` that shows no GPU lease, no class lease and no lease with a label (D206 G2, G4c;
    D210 Y9), and from v1.16 of one with neither `--memory` nor `--disk` besides that shows no lease made with either
    (D217), **and from #0608 of one with no plan, from `--plan` or `--epic`, that shows no lease made with one**, but one that
    is `plan_too_large` (D217 M4). From v1.20 `--for` counts as `--label` does here (D248).
    From v1.22 `--ephemeral-local-nvme` counts in the same way (D257 F2).
  - **They also show where v3 parts from v2:** v3's conformance MUST show that a resident lease's
    document, alone and in a list, and an error naming `resident` validate against v3's schemas
    and fail v2's, so a validator that accepted everything could not pass the check above.
- **Contract v1's schemas and samples are kept under `schemas/v1/`** (D87, D89): its nine schemas,
  and their samples under `schemas/v1/samples/`, the invalid ones under
  `schemas/v1/samples/invalid/`, each byte for byte as in v1, `$id`s and titles unchanged. They are
  not v2's or v3's schemas, and MUST NOT change.
  - **They show what v2 keeps of v1** ([Versioning](#versioning)): every document that a command
    line with none of `--board`, `--epic` and `--turn`, and with no `budget_minutes` member in its
    plan, prints, error documents included, MUST validate against its v1 schema as well as its v2 one,
    and v2's conformance MUST check it (D87). **From v3 that holds for a command line without
    `--resident` whose output holds no resident lease**, which validates against its v3 schema too
    (D138 R3, ruled for #0352).
  - **They also show where v2 parts from v1:** v2's conformance MUST show that an error naming
    `board`, `epic` or `turn` validates against v2's error schema and fails v1's, so a validator
    that accepted everything could not pass the check above.
- **Contract v0's schemas and samples are kept under `schemas/v0/`** (D76; architect, 2026-11-24,
  for v0.10-T01, pin P9): its eight schemas, and their samples under `schemas/v0/samples/`, the
  invalid ones under `schemas/v0/samples/invalid/`, each byte for byte as in v0, `$id`s and titles
  unchanged. They are not v1's, v2's or v3's schemas, and MUST NOT change.
  - **They show what v2 keeps of v0:** every document that a command line with no `--plan` and none
    of `--board`, `--epic` and `--turn` prints, error documents included, MUST validate against
    its v0 schema as well as its v1 and v2 ones, and v2's conformance MUST check it (D76, D80,
    D87), from v3 when it has no `--resident` either and its output holds no resident lease.
- **A check of `schemas/` reads `schemas/v0/`, `schemas/v1/` and `schemas/v2/` each as its own
  set**, each schema against its own samples, and never mixes two versions' schemas and samples.
- **The lease state file's schema, `schemas/state/leases.state.schema.json`, is not part of this
  contract.** It is [docs/state.md](state.md)'s.

## Versioning

**This is contract v3, which agentspace's v1.2 release (#0331) brings** (D138 R2 and R3, as the
architect ruled R3 for #0352, 2026-12-05). Contract v0 was the MVP's, and stood until v0.10, the
first release that changed an output; contract v1 was v0.10's (D76); contract v2 was v0.11's
(D87), and agentspace's v0.12 and v1.0 releases kept it (D93, D131). The contract's version and
agentspace's release are two numbers, kept apart (D26). Every change v3 makes is listed in
[Changes from v2](#changes-from-v2), every change v2 made in [Changes from v1](#changes-from-v1),
and every change v1 made in [Changes from v0](#changes-from-v0). What v0.12 and v1.0 changed within
v2 is listed in [Changes in v0.12, within v2](#changes-in-v012-within-v2) and
[Changes in v1.0, within v2](#changes-in-v10-within-v2), and what v1.05, v1.08, v1.12, v1.13, v1.14, v1.15, v1.16, v1.17 and v1.20 changed within v3 in
[Changes in v1.05, within v3](#changes-in-v105-within-v3),
[Changes in v1.08, within v3](#changes-in-v108-within-v3),
[Changes in v1.12, within v3](#changes-in-v112-within-v3),
[Changes in v1.13, within v3](#changes-in-v113-within-v3),
[Changes in v1.14, within v3](#changes-in-v114-within-v3),
[Changes in v1.15, within v3](#changes-in-v115-within-v3),
[Changes in v1.16, within v3](#changes-in-v116-within-v3),
[Changes in v1.17, within v3](#changes-in-v117-within-v3) and
[Changes in v1.20, within v3](#changes-in-v120-within-v3).

**What makes a new version:**
- **Any change after which an output could fail to validate against the schema of the version
  before it is a new contract version**, and so is a change to an output's meaning. Because output
  schemas forbid unknown fields, a new output field is a new version.
- **Accepting an input that the version before refused is not a new version.** Refusing one that it
  accepted is.
- **Supporting a platform, profile or size that the contract answered `unsatisfiable` is not a new
  version.** The fields have been in the contract from v0 so that it is not (D5). A lease's
  `state`, `reasons` and `ssh` change as supporting it allows: a request answered `unsatisfiable`
  before MAY be answered `pending` or `ready` after.
- **A platform's default profile is part of supporting the platform** (D93). The profile a lease
  that names none gets is set when its platform becomes supported, so a command line that names a
  newly supported platform and no profile MAY print a profile it did not print before, with no new
  version: from v0.12, `--platform windows/amd64` with no `--profile` prints `agent-windows` where
  v0.11 printed `agent-linux` ([Profile](#profile)). **Once a platform is supported, changing its
  default profile is a new version** (architect, 2026-11-26, for v0.12-T01, pin P37), since it
  changes what a lease the contract already met prints.
- **A platform and profile that do not go together are `unsupported_profile`** (D93), as any
  profile that no host can serve is. Pairing a profile with a newly supported platform is part of
  supporting that platform, and not a new version.
- **Changing a message's wording is not a new version**, since no caller parses one.
- **Changing help text is not a new version either.** Help is for people, and a caller MUST NOT
  parse it. This page and the CLI still change together ([Commands](#commands)).
- **A profile with no version names its current promise ([Profiles](#profiles)), which MAY move to
  a newer distro release without a new contract version.** Its libc family MUST NOT change, and
  its libc minimum version MUST NOT go down.
- **agentspace's per-agent footprint is not part of the contract** (D73, D76). A new figure
  changes which size a plan gets ([Plan](#plan)), never what a field means, and is not a new
  version. So a plan answered `plan_too_large` today MAY get a size later, with no new version.
  The same holds for its base, its floor of `m` for 3 or more agents at once and its limit of 32
  agents for one turn (D131): v1.0's F1 changed which size some plans get, with no new version.
- **agentspace's TTL factor is not part of the contract** (D85), as its footprint is not. A new
  factor changes which TTL a plan gets ([TTL](#ttl)), never what a field means, and is not a new
  version, so long as every TTL a plan gives stays inside the TTL's range.

- **What agentspace takes for a size or a platform left out MAY change without a new contract version** (Terry, 2026-12-29;
  D249 W8), and so did v1.20's change of it. It is what a caller agrees to with `--yes` or `--force`, or at the question
  ([Output](#output)). **What a request names is never read as anything else**, so a caller that needs a certain machine MUST
  name it. No document, schema, `field` value or code changed with it: a `create` that leaves one out and has no yes fails
  with `usage`, naming `platform` or `size`, each of which v3 has.

**What made v3** (D138 R2 and R3, ruled for #0352):
- **`resident`, a new output member**, on every lease made with `create --resident`, in every
  state, printed by `create`, `get`, `renew`, `release` and `list` ([Fields](#fields)). v2's lease
  and list schemas allow no member they do not list, so a resident lease fails them.
- **`resident`, a new value of `field` in error documents**, of `usage` alone
  ([Exit codes and errors](#exit-codes-and-errors)). v2's error schema holds `field` to an enum of
  eleven, so an error naming it fails it.
- **The three new `usage` cases that carry it, and `--resident` given twice** (architect,
  2026-12-05, for v1.2-T04, pins P1 to P3). They are new through their `field`, and which `usage`
  errors carry `field` is a rule no schema can check, so conformance checks each of the sixteen
  ([Schemas](#schemas)).

**What is not a change** (D138 R3, ruled for #0352):
- **`--resident` and the request document's `resident` are inputs that v2 refused**, which alone
  would not make a new version.
- **A resident lease's `size` and `ttl_seconds` are values v2 printed:** `xs` and `m` match v2's
  `size` pattern, and 86400 is the top of v2's range.
- **Staying v2, as the architect's acceptance of v1.2-T04's pin P8 first had it, was not taken**
  (architect, 2026-12-05, correcting it the same morning): the rule above, that a new output member
  and a new `field` value each make a new version, holds with no exception, and v0.11 made v2 for a
  new `field` value alone (D87).

**What v3 keeps of v2** (D138 R3, ruled for #0352). From v1.15, "without `--resident`" below means with
none of `--resident`, `--gpu`, `--class` and `--label`, and the document of a GPU lease, of a class lease and of a lease
with a label differs from v2's as a resident one's does (D206 G2, G4c; D210 Y9). **From v1.16 `--memory` and `--disk` are
among those flags too**, and so is a lease made with either among those leases (D217). **From #0608 so are `--plan` and
`--epic`**, whose lease has `memory_gib`, and no other member that v2 did not give it (D217 M4). **From v1.20 so is `--for`**, whose
lease has `for` (D248). From v1.15 a `create` on `windows/amd64` is answered by that platform's own sizes, from v1.20 `l`, `xl`, `2xl`
and `4xl` (D206 G4b, D249 W1); its document has the same members, meaning the same. **And from v1.20 a `create` that names no size
or no platform is not among the lines below** (D249 W3, W6): it needs a yes, and takes the smallest size, where v2 took `m`:
- **A command line without `--resident`, in any case and in either form, MUST print the JSON
  document v2 printed for it as v1.0 left it, and MUST fail with the errors v2 failed with:** the
  same members, meaning the same, and the same exit code, error code and `field`, its values
  checked in v2's order ([Exit codes and errors](#exit-codes-and-errors)). v3 changes no message
  that such a command prints. Its help is text, not a document, and `create`'s help changed in v3
  ([`create`](#agentspace-lease-create)).
  - **A command line without `--resident` whose output holds a resident lease is the one case that
    differs:** `get`, `renew` and `release` of a resident lease, and a `list` that holds one, print
    it with `resident`. Every other document such a command prints is v2's.
  - **So every document a command line without `--resident` prints, when no lease it shows is
    resident, validates against v2's schema in `schemas/v2/` as well as against v3's**, and
    against v1's and v0's where "What v2 keeps of v1" below says so, and v3's conformance MUST
    show it ([Schemas](#schemas); D138 R3, ruled for #0352).
- **A v2 client that reads leases fails no schema in v3 while it reads no resident lease**: a
  resident lease's document, alone or in a list, fails v2's lease and list schemas. **A client that
  reads resident leases MUST validate against v3's schemas**, as agentspace's keeper does (#0353).
  **A v2 client fails v2's error schema only on an error naming `resident`**, which only a command
  line with `--resident` prints. When v3 was made, every caller was agentspace's own: its
  conformance suite, its keeper, the architect's live checks, and a person at the command line, so
  no caller outside agentspace's repository had to move with v3.
- **Output schemas stay strict** (D76, D87). No rule tells a client to ignore an unknown member, so
  a later new output member is a new version again, as v3's is.
- **v1.05's changes stay within v3 by ruling, though the first rule of "What makes a new version"
  would make each a new version** ([Changes in v1.05, within v3](#changes-in-v105-within-v3)):
  `ready`'s new meaning, that the host takes SSH now, is a change to an output's meaning, and
  `wait`, a new value of the error document's `field`, could fail v3's error schema as it stood
  before v1.05, as v0.11's new `field` values made v2 (D87). **D153 F7 keeps the contract v3** for
  `ready`'s meaning and `--wait`, since a caller that handles `pending`, as v3 already requires,
  needs no change; **D156 T5 adds `wait` to v3's error schema in place**, since only a caller that
  gives `--wait`, written for v1.05, can receive it. They are those rulings' exceptions; the rules
  above stand for every other change.
- **v1.12's new error code stays within v3 by ruling too** (D188 L4; [Changes in v1.12, within
  v3](#changes-in-v112-within-v3)): `sign_in_expired` could fail v3's error schema as it stood before
  v1.12, and it is added in place, as `wait` was. A caller that reads the exit code alone sees 1, as for
  `internal`.
- **v1.13's new error code stays within v3 by ruling too** (D191 U4; [Changes in v1.13, within
  v3](#changes-in-v113-within-v3)): `unknown_project` could fail v3's error schema as it stood before
  v1.13, and it refuses a request that was answered with an `unsatisfiable` lease until then. A caller
  that reads the exit code alone sees 3, where it saw 0 for a lease it could not use.
- **v1.15's `gpu`, `class` and `label` stay within v3 by ruling too** (D206 G2, G4c; D210 Y9; [Changes in v1.15, within
  v3](#changes-in-v115-within-v3)): a new output member and a new `field` value would each make a new
  version by the first rule of "What makes a new version", and each is added in place, since only a
  caller that gives `--gpu`, `--class` or `--label`, or reads a lease made with it, can receive one. **What "What v3 keeps of v2"
  above promises of a command line without `--resident` holds from v1.15 for one that gives none
  of `--resident`, `--gpu`, `--class` and `--label`, whose output holds no lease made with any of them.**
- **v1.16's `memory_gib` and `disks`, its reason codes `unsupported_memory` and `unsupported_disk`, and its `field` values
  `memory` and `disk` stay within v3 by ruling too** (D217, D218 G3; [Changes in v1.16, within
  v3](#changes-in-v116-within-v3)): each is added in place, as v1.15's were, since only a caller that gives `--memory`,
  `--disk` or a plan, or reads a lease made with one of them, can receive one. **The promise above holds from v1.16 for a
  command line that gives none of the three besides.** A Linux size's smaller memory (D217 M1; #0608) stays within v3 by the
  same ruling, as `windows/amd64`'s did in v1.15.
- **v1.17's change to a disk stays within v3 by ruling too** (D230 X10; [Changes in v1.17, within
  v3](#changes-in-v117-within-v3)): `iops` and `mbps` leave the command line and the request, which breaks a caller that
  gave either. Every caller is a project of Terry's, and is told of it (D230 X7, D234 L7). The lease and list documents
  keep both members.
- **v1.20's `for`, and a word behind a label's ticket, stay within v3 as v1.15's `label` does** (D248; [Changes in v1.20,
  within v3](#changes-in-v120-within-v3)): only a caller that gives `--for` or such a label, or reads a lease made with one,
  can receive one. **The promise above holds from v1.20 for a command line that gives no `--for` besides.**
- **v1.22 adds `fast_scratch`, `unsupported_fast_scratch` and the error field `fast-scratch` within v3**
  (D257 F2, D258 P4). A caller that reads such a lease or uses the switch MUST use the updated schemas.
  The request schema reserves the data disk name `fast-scratch` ([Changes in v1.22, within v3](#changes-in-v122-within-v3)).
- **v1.08's changes stay within v3 as well, and need no ruling to**: no document, field, error or
  exit code changes, and the one new output is a warning line on stderr, which a success MAY already
  write ([Changes in v1.08, within v3](#changes-in-v108-within-v3)).
- **v1.14's changes stay within v3 for the same reason**: they are words on that stderr line, and a wait that
  ends sooner with a document and an exit code v3 already gives
  ([Changes in v1.14, within v3](#changes-in-v114-within-v3)).

**v2's history, kept as v2's:** "What made v2", its "What is not a change" and "What v2 keeps of
v1", word for word as they stood in contract v2 at agentspace's v1.0 release.

**What made v2** (D87):
- **`board`, `epic` and `turn`, new values of `field` in error documents**, of `invalid_value` and
  of `usage` ([Exit codes and errors](#exit-codes-and-errors)). v1's error schema holds `field` to
  an enum of eight, so an error naming one of them fails it.
- **The seven `usage` cases that carry one of them** (architect, 2026-11-25, for v0.11-T01, pin
  P4). They are new through their `field`, and which `usage` errors carry `field` is a rule no
  schema can check, so conformance checks each of the thirteen ([Schemas](#schemas)).

**What is not a change** (D87):
- **`--board`, `--epic`, `--turn`, `budget_minutes`, and the request document's `board`, `epic`
  and `turn` are inputs that v1 refused**, which alone would not make a new version.
- **No lease output changes.** `sized_for` keeps its three members, and a board lease prints the
  plan's own `name` as `sized_for.plan`, as D75 foresaw, never the board or the ticket. A lease's
  TTL from a budget is a `ttl_seconds` in v1's range. **So every lease and list document v2 prints
  validates against v1's schemas**, whatever made the lease.
- **`sized_for.turn` names the turn `--turn` named, for a lease made with it** (D84). That lease
  could not be made in v1, and for every lease made without `--turn` the member means what it
  meant in v1.
- **From #0608 a plan's lease has `memory_gib` too** (D217 M4), which v1's and v2's schemas refuse, within v3 by the ruling
  above on v1.16. With that member left out its document is what v1's and v2's schemas take.
- **Reporting every new error under `plan`, to stay v1, was not taken** (D87): a caller acts on
  `field`, and `plan` for a bad `--board` would send it to fix a flag it never gave.

**What v2 keeps of v1** (D87):
- **A command line with none of `--board`, `--epic` and `--turn`, in any case and in either form,
  and whose plan, when `--plan` is given, has no `budget_minutes` member, not even a `null` one,
  MUST print the JSON document v1
  printed for it, and MUST fail with the errors v1 failed with:** the same members, meaning the
  same, and the same exit code, error code and `field`, its values checked in v1's order
  ([Exit codes and errors](#exit-codes-and-errors)). v2 as v0.11 made it changed no message that
  such a command prints. Its help is text, not a document, and `create`'s help changed in v2
  ([`create`](#agentspace-lease-create)).
  - **From agentspace's v0.12 release, within v2** (D93; architect, 2026-11-26, for v0.12-T01,
    pin P22): **a command line whose normalized platform is `linux/amd64` or
    `windows/amd64`, or whose normalized profile is `agent-windows`, which v2 answered unsupported
    before v0.12, MAY print a different document**,
    as supporting a platform or profile allows. **Every other command line MUST print what v2
    printed before v0.12, except in three messages:** `unsupported_platform`'s and
    `unsupported_profile`'s, which are reworded, and the new `no_capacity` message for a project
    whose entry on the project list does not approve the lease's platform ([Fields](#fields)).
    **That `no_capacity` message is the one output besides the two reworded messages that can
    change for a command line naming none of the three**, and only a project-list entry with
    `platforms` can cause it, which v2 before v0.12 could not read. A message is not a document,
    and no caller parses one, so every document such a command prints still validates against
    v1's schemas, and v0's where the rule above says so
    ([Changes in v0.12, within v2](#changes-in-v012-within-v2)).
  - **So every document such a command prints validates against v1's schema in `schemas/v1/` as
    well as against v2's, and one with no `--plan` either against v0's in `schemas/v0/` too**, and
    v2's conformance MUST show both ([Schemas](#schemas); D76, D87).
  - **A plan with a `budget_minutes` member is the one input outside the new flags that v2 answers
    differently:** v1 refused it with `invalid_value` for `plan`, a `null` one included, since v1's
    plan schema allows no other member, and v2 accepts it. That is
    accepting an input the version before refused, which is not a new version.
- **A v1 client that reads leases fails no schema in v2**: every lease document validates against
  v1's lease and list schemas. **A v1 client fails v1's error schema only on an error naming
  `board`, `epic` or `turn`**, which only a command line with one of the new flags prints. **A
  client that gives the new flags MUST validate errors against v2's schema.** When v2 was made,
  every caller was agentspace's own: its conformance suite, the architect's live checks, and a
  person at the command line (D76, D87), so no caller outside agentspace's repository had to move
  with v2.
- **A lease made from an epic has `sized_for`, as a `--plan` lease has**, so a v0 client that reads
  one can fail its v0 schema, as for a `--plan` lease (D76).
- **Output schemas stay strict** (D76, D87). No rule tells a client to ignore an unknown member, so
  a later new output member is a new version again.

**v1's history, kept as v1's:** "What made v1" and "What v1 keeps of v0", word for word as they
stood in contract v1.

**What made v1** (D76, as D81 changed it):
- **`sized_for`, a new output member**, on every lease made with `--plan` ([Fields](#fields)).
- **`plan_too_large`, a new reason code** ([Fields](#fields)).
- **`plan`, a new `field` in error documents**, of `invalid_value` and of `usage`
  ([Exit codes and errors](#exit-codes-and-errors)).

Each could fail a v0 schema. **No lease lacks `size`**, since a `plan_too_large` lease's is `xl`
(D81), so that is not among them. `--plan`, the plan document and the request document's `plan`
are inputs that v0 refused, which alone would not make a new version.

**What v1 keeps of v0** (D76):
- **A command line with no `--plan`, in any case and in either form, whose output holds no lease
  made with `--plan`, MUST print the JSON document v0 printed for it, and MUST fail with the
  errors v0 failed with:** the same members, meaning the same, and the same exit code, error code
  and `field`. v1 changes no message that such a command prints. Its help is text, not a
  document, and `create`'s help changed in v1 ([`create`](#agentspace-lease-create)).
  - **So every document such a command prints validates against v0's schema in `schemas/v0/` as
    well as against v1's**, and v1's conformance MUST show it ([Schemas](#schemas); D76, D80).
- **A v0 client that reads a lease made with `--plan` can fail its v0 schema** (D76): `get`,
  `renew`, `release` and `list` print such a lease with `sized_for`, and one that no size holds with
  `plan_too_large`. **A client that reads such leases MUST validate against v1's schemas.** When v1
  was made, every caller was agentspace's own: its conformance suite, its architect's live checks,
  and a person at the command line. No other project's repository ran `agentspace lease`, so no
  caller outside agentspace's repository had to move with v1 (D76).
- **Output schemas stay strict** (D76). No rule tells a client to ignore an unknown member, so a
  later new output member is a new version again, as v1's are.

**v0's history, kept as v0's:**
- **Supporting the sizes `s`, `l` and `xl` was not a new version** (v0.09, #0049; D64 to D70,
  "What none of them changes"). v0 answered each `unsatisfiable`, as the rule above allows, and
  `no_capacity` was already one of v0's reasons, so its new use and its new message changed no
  document, schema, field, state, exit code, error or reason code. A lease served by larger
  compute than its size prints the size it asked for (D66), and nothing in a lease names a machine
  type (D1).
- **`release` ending the lease's connections on the caller's machine was not a new version**
  (v0.08, D59; architect, 2026-11-21, for v0.08-T01): no document, schema, field, state, exit
  code, error or reason code changed, and a caller never parsed what `release` left running.

## Hardening carried in

**Every point of the lease CLI's hardening and defect cards, and where this contract meets it
(D28).** Each card is OBE once the Rust CLI (v0.05, #0054) meets every requirement below. The
operator's cards, #0027 and #0034, are [docs/operator.md](operator.md)'s.

**The last column of each table is what v0.05's Rust build (#0054) shows, as of E0.05-T04-S01
(2026-11-19, [the run record](runs/e0.05-t04-s01.md)).** A point is marked yes only where the
conformance file it names checks the point's MUST, and "Not shown" says that no file does. The
run record says, point by point, what the suite shows and what it does not. Which cards go OBE is
Terry's call, and nothing here closes one.

**#0029, harden lease credential issuing:**

| Point | Carried in as | Met by v0.05's Rust build |
|---|---|---|
| 1. Clock skew: validity starts at the caller's now | The certificate's valid-after SHOULD be 5 minutes before its issue time, and `expires_at` stays the issue time plus the TTL (D24; [The credential](#the-credential)). | Not shown: no conformance file checks it (#0110) |
| 2. The lease ID check lets a trailing line feed and a trailing dot through | Every check matches the whole value ([Input tolerance](#input-tolerance)), and everything derived from a lease ID comes from its normalized form, which never ends in a dot ([Lease ID](#lease-id)). | Yes: `test-id-whole-value.ps1` and `test-unmet-id-line-feed.ps1` (E0.06-T04-S03): a trailing dot, and a line feed inside the ID, are refused with `invalid_value` for `id`, and a line feed before or after it is trimmed. 26 of 26 and 14 of 14 results pass against the Rust build. |
| 3. The first lease on a fresh laptop creates a CA no host trusts | `create` and `renew` MUST NOT create the CA, and fail with `internal` when there is none ([The credential](#the-credential)). #0041 dropped its own copy of this point under D18, which was MVP only and is replaced by D28. | Yes: `test-unmet-no-ca.ps1`: `create` and `renew` fail with `internal`, change nothing and make no CA. |
| 4. A failed signing leaves the key behind | A failed `create` MUST remove every file it made, and never blocks a later `create`. A removal that fails is named in the error ([Concurrency and atomicity](#concurrency-and-atomicity)). | Yes: `test-unmet-failed-create-cleanup.ps1`: a failed `create` removes what it made, and names a leftover in its home-relative form. `test-lease-driver-outcomes.ps1` also holds a failed alias step, which leaves nothing and does not block a later `create`. |
| 5. PowerShell 7.0 to 7.2 drop an empty argument | Declined as a requirement on a runtime: the rewrite is Rust (D28), and the prototype's real minimum is PowerShell 7.5 anyway (D8). What it protects is required instead: the lease's key has no passphrase ([The credential](#the-credential)), and an empty argument reaches the parser as one ([The program](#the-program)). | Yes: `test-lease-certificate.ps1`: the key loads with an empty passphrase. `test-values.ps1`: `get ''` is `invalid_value`, so an empty argument reaches the parser. |
| 6. Every certificate has serial 0 | Declined for v0: a serial is not part of this contract, and is decided with revocation, card #0010 ([The credential](#the-credential)). | Not applicable: declined for v0, so no file holds it. |
| 7. Test gaps: the start time is not checked against the test's clock, and a UTC and local mix-up is unseen on a UTC machine | The conformance suite MUST check against its own clock, and run once in a zone other than UTC ([Times](#times)). | Yes: `test-create-get.ps1` and `test-lease-certificate.ps1`, run in a zone other than UTC (Pacific Standard Time in the run record), where neither skipped. |

**#0041, wrap credential errors, require driver, order writes:**

| Point | Carried in as | Met by v0.05's Rust build |
|---|---|---|
| 1. Credential errors reach `internal` unwrapped, with laptop paths, the user name and CA-check output | An `internal` message carries no absolute path, user name or other program's output ([Exit codes and errors](#exit-codes-and-errors)). | Yes: `test-unmet-internal-no-path.ps1`: an `internal` message holds no absolute path, home folder, user name or other program's text. |
| 2. A `ready` record without its driver can be neither renewed nor released | A `ready` lease MUST be renewable, and one ever `ready` releasable, for as long as it is kept ([`renew`](#agentspace-lease-renew)). How the record keeps what that needs is [docs/state.md](state.md)'s, so its schema is left to that story (E0.04-T02-S01). | Yes: `test-unmet-record-no-driver.ps1`: `renew` and `release` succeed on it, and neither adds the member. |
| 3. Release deletes files before writing the record, and renew re-signs before writing | A failed `renew` leaves the lease's expiry, TTL and certificate as they were, and a failed `release` never leaves a `ready` or `expired` lease without its credential; a retried `release` deletes whatever a failed one left ([Concurrency and atomicity](#concurrency-and-atomicity)). | Yes: `test-unmet-renew-keeps-certificate.ps1` (a failed `renew` keeps the certificate byte for byte), `test-unmet-release-partial.ps1` (a failed `release` leaves no `ready` lease without its credential, and a retry finishes it) and `test-unmet-release-released.ps1` (a `release` of a `released` lease deletes what is left). |

**#0083, arguments refused or misread before parsing:**

| Point | Carried in as | Met by v0.05's Rust build |
|---|---|---|
| 1. An argument the runtime refuses before the CLI starts (`-:x`), or a runtime version check that fails, exits 1 with no error document | Every run that fails ends with one error document and an exit code from the table ([The program](#the-program)). | Yes: `test-usage-errors.ps1`: every failing run ends with one error document and its exit code, and `test-unmet-runtime-refused-argument.ps1` (E0.06-T04-S03): an argument such as `-:x`, in each position and as a flag's value, ends in one error document with an exit code from the table, 16 of 16 results against the Rust build. The Rust program has no runtime in front of it to refuse one ([conformance.md, The gaps](conformance.md#the-gaps)). |
| 2. A line feed inside a `--flag=value` value makes it an unknown option, while the separate form gives `invalid_value` | The two forms give the same result for any value that is not a help request ([Command lines](#command-lines)). | Yes: `test-unmet-argument-line-feed.ps1`: `--project <value>` and `--project=<value>` both give `invalid_value`. |

## Open questions

**What reading the prototype and its docs could not settle.** After the clean-room review
(E0.04-T04-S01, #0080), every question here is either closed or marked "Later, not blocking", and
none blocks building a drop-in of contract v0. v1's changes ([Changes from v0](#changes-from-v0))
add no question here, so none blocks a drop-in of contract v1 either, and neither do v2's
([Changes from v1](#changes-from-v1)), so none blocks a drop-in of contract v2, and v0.12's
changes within v2 ([Changes in v0.12, within v2](#changes-in-v012-within-v2)) add none either.

1. **Closed by D8 (architect, 2026-11-18): contract v0's caller runs on Windows**, from cmd,
   PowerShell and Git Bash ([The program](#the-program)); the program's file name is outside the
   contract. Later, not blocking: a caller on Linux or macOS, which comes with the hosted control
   plane (#0011).
2. **Later, not blocking:** [The program](#the-program) requires every argument to arrive
   unchanged and leaves the file name outside the contract, so a drop-in meets that rule with its
   own executable, and only whether the prototype's `.cmd` meets it is open.
   **How `bin\agentspace.cmd` passes arguments that cmd treats specially**, such as `%`, `^`, `&`,
   `!` and embedded quotes. [The program](#the-program) requires them unchanged; only a run on
   Windows shows whether the prototype meets that.
3. **Closed (E0.04-T04-S01, 2026-11-18): the Unicode `White_Space` characters, listed in
   [Input tolerance](#input-tolerance), and U+FEFF is not trimmed.** The input schemas now list the
   same set, where their `\s` matched a different one in each engine ([Schemas](#schemas)). The
   prototype trims what .NET's `String.Trim` calls
   whitespace, which reading suggests is the same set; a run would confirm it, and a difference
   there is the prototype's, not the contract's.
4. **Later, not blocking:** a string MAY use any escape that JSON allows, and a caller MUST
   compare parsed values, never bytes ([Output](#output)), so any valid escaping a drop-in chooses
   is correct.
   **How the prototype escapes strings in its JSON output**, for instance whether `'`, `<`, `>`,
   `&` or non-ASCII characters come out as `\u` escapes. This page allows any valid escaping; a
   conformance check that compares bytes would need to know.
5. **Closed by D24: the back-dating of a certificate's valid-after time (#0029)**, which D24 sets
   at 5 minutes, as a SHOULD ([The credential](#the-credential)). Kept here so the numbers of the
   questions below do not change.
6. **Later, not blocking:** [`agent-linux`](#agent-linux) promises the tools only on the `PATH` of
   an interactive login shell, and keeping that promise is the host's, not the CLI's, so a drop-in
   prints the same lease either way.
   **Whether `agent-linux`'s tools are on the `PATH` of a command run without an interactive login
   shell**, as in `ssh <host_alias> node --version`. Today Node and Codex are put on the `PATH` by
   lines at the end of `ubuntu`'s `~/.bashrc`, after Ubuntu's early return for non-interactive
   shells. Only a run through an alias settles what such a command finds.
7. **Later, not blocking:** v3's alias, as v0's, v1's and v2's did, carries the forwards as
   [docs/state.md](state.md#the-alias-file) gives them, and a caller MUST NOT rely on them
   ([The credential](#the-credential)), so moving them to the keeper (#0008) changes nothing a
   caller sees.
   **Whether the board's forwards belong in the lease's alias at all** (D12, D30, card #0008), or
   should move to the keeper's own connection. Today a caller's second session on a host warns
   that its remote port forwarding failed.
8. **Later, not blocking:** a Linux lease logs in as `ubuntu` (D3), and from agentspace's v0.12
   release (#0051) a `windows/amd64` lease as `agent` (D95), both of which the pattern accepts, so
   v0.12 needs no wider pattern. A user it would refuse comes only with a later driver's host.
   **Whether `ssh.user`'s pattern fits every host a later driver serves** (D4). It
   accepts 1 to 64 letters, digits, `.`, `_` and `-`, not starting with `.` or `-`, which covers
   Unix and Windows local user names. A Windows domain user (`DOMAIN\user` or `user@domain`), or a
   name with a space, would not fit, and widening the pattern later would be a new contract
   version ([Versioning](#versioning)).
9. **Closed by [docs/state.md](state.md#what-moves-which-files): where `AGENTSPACE_STATE_DIR`
   reaches.** It moves the lease records only; a check that isolates the lease's key and
   certificate, and the CA, sets `USERPROFILE` to a throwaway folder.
10. **Closed for contract v0 (E0.04-T04-S01, 2026-11-18): an `internal` error's original detail is
    not kept** ([Exit codes and errors](#exit-codes-and-errors)), as in the prototype. Later, not
    blocking: a place to keep it for diagnosis, such as a log.
11. **Later, not blocking:** the 30-second limit is fixed
    ([Concurrency and atomicity](#concurrency-and-atomicity)), so how long the prototype takes is a
    run's observation, not behavior a drop-in copies.
    **How long a `create` holds other changing commands back.** The prototype holds its lock
    through the whole of issuing, which starts a second shell for the CA check and runs
    `ssh-keygen` three times. Only a run shows whether that comes near the 30-second limit after
    which a concurrent `renew` or `release` fails as busy.
12. **Closed by [docs/state.md](state.md#the-lease-folder) (E0.04-T04-S01, 2026-11-18): whether the
    key is readable by no other ordinary user in practice.** The prototype sets no access rules of
    its own on the key; Windows' `ssh-keygen` gives it a protected list of its own, which on
    2026-11-18 met the requirement. state.md gives the rules a build that sets them itself MUST
    set; whether every Windows build's `ssh-keygen` does the same is state.md's Q6.
