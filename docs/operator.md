# The agentspace operator, reference v0

RFC 2119 keywords; the capitals are load-bearing.

**The reference for the operator: the laptop-side commands that manage agentspace's hosts
(`deploy`, `up`, `sync`, `bootstrap`, `provision`, `ca`, `down`, `status`, `grow`, `guard`,
`retire`, `github-token`), the
SSH ProxyCommand, and the localswim token push.** It is written so that the operator can be rebuilt
without reading any of its code (D20, D34). It names every command, parameter, message, stream and
exit code, which host each command and each connection reaches, the protocol of the token push,
a host as the laptop sees it, and the AWS calls each command makes. The reasoning behind each rule
is in [decisions.md](decisions.md), cited as `D<n>`.

**From v0.08 a host runs only while its project holds a live lease** (D56 to D58): the guard,
`agentspace-operator guard`, which the keeper starts every 5 minutes, stops every host that no live
lease explains ([guard](#guard)); each host bounds itself by the lease horizon the guard sends it
while the laptop is away ([The idle check and the lease
horizon](#the-idle-check-and-the-lease-horizon)); and each host's alarm is the 24-hour backstop
([The stack](#the-stack)). **From v1.08 no connection starts a stopped host without a live lease
either** ([A host starts only for a live lease](#a-host-starts-only-for-a-live-lease)).
**A rule cited "architect, 2026-11-21, for v0.08-T01" is one of the
dev lead's pins for v0.08's specs, P1 to P26, as the architect ruled it; one cited "architect,
2026-11-21, for v0.08-T01, S01 batch" is a choice this page's writers made that the architect
confirmed as written, or as P21 changed it for `sync`'s patch wait (P22)**. This page's writers
marked a choice that no decision or pin settled as open for the architect, binding as written
until the architect ruled on it. v0.08's were all ruled, the last of them as P24, P25 and P27, and
v0.09's, v0.12-T01's, v0.12-T02's and v0.12-T06's too (below), so **no fact on this page carries
that mark**. **A rule cited "architect, 2026-11-28, for v0.12-T06, pin Pn" is one of v0.12-T06's
dev lead's pins for `retire`, as the architect ruled it** (D104; [retire](#retire)).
**A rule cited "architect, 2026-11-26, for v0.12-T02, pin Pn" is one of v0.12-T02's dev lead's
pins, as the architect ruled it**, among them every choice the Windows spec's writer made in
E0.12-T02-S04 (#0253), each labelled N1 to N23 where it stands: N1 and N2 are pin P15, N7 is pin
P16 with pin P12's line ending, and every other is pin P16 ([Windows hosts](#windows-hosts)). **A
rule cited "architect, 2026-11-26, for v0.12-T02, spike ruling n" is the architect's ruling n on
the spike reader's findings**, made the same day.

**From v0.09 a host's size is asked for through a lease** (D65 to D68, D71): the operator takes an
instance type and knows no size (D67). `deploy -InstanceType <type>` sizes every host, and `stack-parameters.json`'s `InstanceType` is no longer passed or used
([deploy](#deploy)); every `deploy` records the stack's type in the host's record
([The host registry, as the operator uses it](#the-host-registry-as-the-operator-uses-it)); and a
provisioning run finds the type its project's `pending` leases need at its deploy step
([provision](#provision)). **A rule cited "architect, 2026-11-23, for v0.09-T01, pin Pn" is one of
the dev lead's pins for v0.09's specs, as the architect ruled it**, among them every choice this
page's writer made in E0.09-T01-S02 (#0198) where D64 to D71 and the card left one open: each was
first marked as open for the architect, and each now cites the pin that ruled it.

**From v0.12 a host is keyed by its project and its platform** (D91): a project MAY hold one host
on each of `linux/arm64`, `linux/amd64` and `windows/amd64`, each with names of its own, and every
command that takes `-Host` takes `-Platform <os/arch>` beside it, acting on the `linux/arm64` host
without it, so every command line written before v0.12 keeps its meaning
([A host's platform and its names](#a-hosts-platform-and-its-names)). **What differs between
platforms goes through one seam** ([The platform seam](#the-platform-seam); D94, D96, D101). This
page writes the shared steps and the two Linux platforms' (E0.12-T01-S04); what a command does on
`windows/amd64` is the Windows spec's, E0.12-T02-S04, written after the spike (D100), in
[Windows hosts](#windows-hosts) and the seam's Windows column. **A rule
cited "architect, 2026-11-26, for v0.12-T01, pin Pn" is one of the dev lead's pins for v0.12's
specs, as the architect ruled it**, among them the choices this page's writer made in
E0.12-T01-S04 (#0248) where D91 to D101 left one open. **The architect ruled every one of those
choices on 2026-11-26, pins P53 to P60**, and each is cited where it stands.

**What it does not own:**
- **The lease CLI** (`agentspace lease ...`) is [lease-api.md](lease-api.md)'s. It reaches one
  thing this page owns, the ProxyCommand, which every lease alias runs
  ([The ProxyCommand](#the-proxycommand)). It checks the CA itself, by
  [state.md's checks](state.md#its-checks), and never runs `ca` ([ca](#ca)).
- **Every file the operator reads or writes on the laptop is [docs/state.md](state.md)'s**: its
  location, format and access rules. This page names each file, says when it is read or written,
  and cites that doc for the rest ([Laptop files](#laptop-files)). **The one exception is
  localswim's receipt and Bot credential**, which agentspace reads and never writes: their formats
  are localswim's, which this page cites, and what the push checks in them is this page's
  ([The receipt](#the-receipt), [The Bot credential](#the-bot-credential)).
- **A host's own code stays shell (D28).** This page states the contract between the laptop and
  a host: what is sent, what is installed, what is asked and what is answered. It does not
  specify how a host's scripts do it.

**The operator is EC2-specific in v0.** Unlike the lease CLI, it names the backend: it manages
one EC2 instance per host, each through a CloudFormation stack of its own (D8, D9, D44). Every
project gets a host of its own at its first lease (D48), swimcoach's included from v1.0-T04
(D128). **From v1.0-T05 every host is its own project's** (D128): no program reads a record, a
stack, an alias or a file of the original host, the single instance agentspace ran on until D128
removed it, called "the box" then, and swimcoach's host is a host like any other. **Every command
but `ca` and `guard` names its host with `-Host`, or every host with `-All`** (D128). D1 binds
what a lease's client sees, and the operator's commands are not such a client. The ProxyCommand is
the one part of this page that a lease's client sees, so D1 binds it, and everything it runs
([What a caller sees](#what-a-caller-sees-d1-card-0087)).

## Contents

- [Conventions](#conventions)
  - [Where it runs](#where-it-runs)
  - [Command line](#command-line)
  - [Streams](#streams)
  - [Exit codes](#exit-codes)
  - [Messages](#messages)
  - [Programs it starts](#programs-it-starts) (card #0027)
  - [AWS failures](#aws-failures) (card #0034)
  - [Environment variables](#environment-variables)
  - [The test seam](#the-test-seam) (card #0085)
  - [Laptop files](#laptop-files)
  - [The `agentspace` SSH entry](#the-agentspace-ssh-entry)
  - [Every ssh runs the ProxyCommand](#every-ssh-runs-the-proxycommand)
- [Programs and install layout](#programs-and-install-layout): [the programs](#the-programs),
  [the install folder](#the-install-folder),
  [how each program finds the others](#how-each-program-finds-the-others),
  [what the prototype took from its checkout](#what-the-prototype-took-from-its-checkout),
  [the operator's folder, one per command](#the-operators-folder-one-per-command),
  [argument style](#argument-style),
  [ProxyCommand lines already on the laptop](#proxycommand-lines-already-on-the-laptop),
  [until v0.06 retires the prototype's entry points](#until-v006-retires-the-prototypes-entry-points)
- [Which host a command acts on](#which-host-a-command-acts-on):
  [from the command line](#from-the-command-line),
  [from the ProxyCommand](#from-the-proxycommand),
  [the host registry, as the operator uses it](#the-host-registry-as-the-operator-uses-it),
  [how the operator reaches a host](#how-the-operator-reaches-a-host),
  [every host at once: `-All`](#every-host-at-once--all),
  [a host's platform and its names](#a-hosts-platform-and-its-names),
  [the platform seam](#the-platform-seam),
  [which checks show it](#which-checks-show-it)
- [Commands](#commands): [the top level](#the-top-level), [`deploy`](#deploy), [`up`](#up),
  [`sync`](#sync), [`bootstrap`](#bootstrap), [`provision`](#provision), [`ca`](#ca),
  [`down`](#down), [`status`](#status), [`grow`](#grow), [`guard`](#guard), [`retire`](#retire),
  [`github-token`](#github-token), [`region`](#region), [`network`](#network)
- [Starting a host and waiting for it](#starting-a-host-and-waiting-for-it)
- [The ProxyCommand](#the-proxycommand)
- [The token push](#the-token-push)
- [A Linux host as the laptop sees it](#a-linux-host-as-the-laptop-sees-it)
- [Windows hosts](#windows-hosts)
- [The AWS side](#the-aws-side)
- [Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)
- [Open questions](#open-questions)

## Conventions

### Where it runs

- **The operator runs on the laptop, which is Windows today.** Every path on this page that
  starts with `%USERPROFILE%`, `%LOCALAPPDATA%` or `%SystemRoot%` is a Windows path, and
  `<checkout>` is the folder of the agentspace repository that holds the operator. Where the
  rewrite keeps what a checkout holds today is
  [Programs and install layout](#programs-and-install-layout)'s.
- **A host's platform is a parameter of the contract (D4).** From v0.07 there is one host per
  project (D25, D43), one for each project that has had a lease, swimcoach's included (D128).
  **From v0.12 there is one host per project and platform** (D91): a
  project's leases on `linux/amd64` or `windows/amd64` land on a host of that platform, made by
  its first lease there. Every host before v0.12 is an EC2 instance from the one template, running
  Ubuntu on `linux/arm64`, logged in to as `ubuntu`, with systemd, bash and passwordless `sudo`
  (D44, D46), and a `linux/amd64` host is the same on `amd64` (D94). Wherever this page names one
  of those, this page says it of "a Linux host": it is a property of today's Linux hosts, which
  every Linux host shares, and not of the contract. A Windows host answers the same questions in
  its own way, which the Windows spec writes ([The platform seam](#the-platform-seam); D95, D96,
  D97).
- **"A host" means any host, and every host is its own project's** (D128). swimcoach's host,
  `agentspace-host-swimcoach`, is a host like any other. A rule this page states of a host binds
  every host. Where a rule says "the host" of something every host does (start and wait, the push,
  `sync`'s steps), the command acts on the host [Which host a command acts
  on](#which-host-a-command-acts-on) gives, and the rule binds that host the same way. What this
  page says elsewhere of the original host is history: its stack, its `agentspace` alias, its push
  stamp and its deploy bind no program from v1.0-T05.
- **The prototype was `scripts/agentspace.ps1`, run by Windows PowerShell 5.1, and
  `scripts/ssh-proxy.cmd`.** They are named here only where a note says where a requirement came
  from. The rewrite replaced both in v0.06 (#0055, D28) with `agentspace-operator.exe` and
  `agentspace-ssh-proxy.exe`, installed as [Programs and install layout](#programs-and-install-layout)
  says. Every path this page gives under `<checkout>` is the prototype's, and that section gives
  the rewrite's place for each.
  - **Status (E0.06-T06-S01, 2026-11-20): the prototype was removed from the repository**, `bin\`
    and every PowerShell and cmd file the operator, the ProxyCommand and the keeper had included.
    **Every note on this page that names the prototype, and every `<checkout>` path under it, is
    history:** it says where a requirement came from, or what the rewrite replaced. None of them
    tells a reader to run the prototype, and none binds a program that is built now. What binds is
    the rule each note stands beside.

### Command line

```
operator <command> [-Host <project> | -All] [-Platform <os/arch>] [-GiB <n>] [-Alias <alias>] [-InstanceType <type>] [-Confirm <host name>] [-Unleased] [-Quiet]
operator github-token -Project <project> [-Remove] [-Quiet]
operator region [-Set <region>] [-Quiet]
operator network -Region <region> [-Quiet]
operator -h | --help
operator <command> -h | --help
```

**`operator` stands for the operator's program, `agentspace-operator.exe`**, which a person runs
as `agentspace-operator` and the help texts below name so
([Programs and install layout](#programs-and-install-layout)). Note on where this came from: the
prototype's entry point is `powershell -NoProfile -File <checkout>\scripts\agentspace.ps1`, to
which its ProxyCommand adds `-ExecutionPolicy Bypass`.

- **`<command>` is the first positional argument** and MUST be one of `deploy`, `up`, `sync`,
  `bootstrap`, `provision`, `ca`, `down`, `status`, `grow`, `guard`, from v0.12-T06 `retire`
  (D104), from v1.10 `github-token` (D181 G4) and from v1.11 `region` and `network` (D183 R4),
  whole: it is matched without regard to case, and never as an abbreviation (`st` is
  unknown).
- **Parameter names are matched without regard to case**, and a value follows its name as the next
  argument (`-GiB 4`). **The argument after `-GiB`, `-Alias`, `-Host`, `-InstanceType`,
  `-Platform`, `-Confirm`, from v1.10 `-Project` or, from v1.11, `-Set` or `-Region` is its value,
  whatever it looks like**, so
  `-Alias -Fx` gives `-Alias` the value `-Fx`, and `-GiB -1` gives `-GiB` the value -1.
  `-All`, `-Quiet`, `-Unleased` and `-Remove` are switches, and take no value.
  The one exception is help, below. The rewrite MAY accept other spellings the prototype's shell
  accepts (a unique prefix such as `-Q`, `-GiB:4`, `-Command status`, or a common parameter such as
  `-Verbose`, accepted and ignored), and a caller MUST NOT depend on them. **`-Confirm` is
  `retire`'s own parameter, and MUST NOT be read as a common parameter accepted and ignored**,
  though PowerShell names one so.
- **`-Confirm`'s value is any argument**, compared byte for byte with the host's name by `retire`'s
  check ([retire](#retire)); it has no form of its own to check, so an empty value is refused only
  as a value that is not the host's name.
- **`-GiB`'s value MUST be a decimal integer:** an optional `+` or `-`, then one or more ASCII
  digits, from -2147483648 to 2147483647. Anything else is a usage error. The rewrite MAY accept
  other forms the prototype's shell converts (`0x10` as 16, `1e1` as 10, `2.5` as 2, an empty value
  as 0), and a caller MUST NOT depend on them. **For `grow`, the value MUST also be 1 or more**
  (D61, #0164): `grow` given a `-GiB` of 0 or less, `-1` and every other negative included, is a
  usage error, found by [`grow`'s check](#command-line) below, after the host checks, and no AWS
  call is made (D61 as corrected; P7, architect, 2026-11-21, for v0.08-T01). **Every other command
  checks the form alone** and ignores the value, so `status -GiB 0` is not an error
  (architect, 2026-11-21, for v0.08-T01, S01 batch) ([grow](#grow); [Q22](#open-questions), closed).
- **`-Host`'s value MUST be a project name in the form the lease CLI accepts**
  ([lease-api.md, Project](lease-api.md#project)): 1 to 32 letters, digits and `-`, starting and
  ending with a letter or digit, in any case, with surrounding whitespace. It is normalized as the
  lease CLI normalizes a project (lowercase, whitespace trimmed) before it is used, so
  `-Host Agentspace` names the project `agentspace`, and every message and file name carries the
  normalized form. Anything else is a usage error. That the operator accepts the lease CLI's
  forms, rather than the normalized form alone, is confirmed by the architect, 2026-11-20, for v0.07-T01. A host's stack,
  `agentspace-host-<project>`, is therefore at most 48 characters (D44; P13, architect,
  2026-11-20, for v0.07-T01), and from v0.12 the longest, `agentspace-windows-amd64-host-<project>`,
  at most 62 of CloudFormation's 128 (D91).
- **`-Project`'s value, from v1.10, MUST be a project name in `-Host`'s form, and is normalized as
  `-Host`'s is** (D181 G4): `github-token`'s project, so `-Project Agentspace` names `agentspace`.
  Anything else is a usage error, worded as `-Host`'s with its own name.
- **`-Set`'s and `-Region`'s values, from v1.11, MUST each be an AWS region's name** (D183 R4):
  they match `^[a-z]{2}(-[a-z]+)+-[0-9]{1,2}$`, case-sensitively, with no whitespace, such as
  `us-east-1` or `ap-southeast-2`, the form [state.md, The regions file](state.md#the-regions-file)
  gives a region. **Neither is normalized**: `US-EAST-1` and ` us-east-1` are usage errors, not
  `us-east-1`, since a region names an AWS endpoint and the regions file records it as given. Anything
  else is a usage error, with the message in the table below. Whether AWS has such a region is not
  checked here: `region -Set` records any name of the form, and `network`'s first AWS call fails
  for one AWS does not have ([network](#network)).
- **The token guard comes first, from v1.10, before help and before any other reading of the line**
  (D181 G4): **an argument that holds `github_pat_` anywhere, or holds `ghp_`, `gho_`, `ghu_`,
  `ghs_` or `ghr_` at its start or right after a character that is not an ASCII letter, a digit or
  `_` (so `-Project=ghp_...` and `-ghp_...` too), compared exactly, is refused**, whatever the
  command, and with no command, with
  exactly `agentspace: A GitHub token MUST NOT be given on the command line. github-token reads it
  from stdin.` (one line) on stderr, nothing on stdout, and exit 1. **The message MUST NOT echo the
  argument**, and nothing else of the line is read, so `-h` beside a token gets this refusal, not
  help. A token belongs on `github-token`'s stdin alone ([github-token](#github-token)).
- **`-Platform`'s value MUST name a platform agentspace supports** (D91, D98; architect,
  2026-11-26, for v0.12-T01, pin P9). **It takes every form the lease CLI's `--platform` takes, and
  is normalized the same way, through the same parser** ([lease-api.md,
  Platform](lease-api.md#platform); architect, 2026-11-26, for v0.12-T01, pin P38): `os/arch` or
  `os/arch/variant`, in any case, with surrounding whitespace; the architecture `aarch64` written
  `arm64`, `x86_64` and `x86-64` written `amd64`, and the variant `v8` of `arm64` dropped. So
  `-Platform " Linux/AMD64 "` and `-Platform linux/x86_64` name `linux/amd64`, `-Platform
  linux/aarch64` names `linux/arm64`, the operator and the lease CLI never disagree on what a
  platform is, and every message and file name carries the normalized form (architect, 2026-11-26,
  for v0.12-T01, pin P1). **The normalized value MUST be exactly one of `linux/arm64`,
  `linux/amd64` and `windows/amd64`** (architect, 2026-11-26, for v0.12-T01, pin P21), so a
  variant such as `linux/amd64/v3` is not supported. **Any other value is a usage error, before any
  AWS call or file write**: one the parser accepts and normalizes to another platform, such as
  `windows/arm64`, and one it refuses as not an `os/arch` pair, such as `linux`, `linux-amd64` or
  an empty value. Each prints its row of the table below: a value the parser accepts prints the
  lease CLI's `unsupported_platform` message, byte for byte, with `agentspace: ` before it
  (architect, 2026-11-26, for v0.12-T01, pins P2 and P9), and a value it refuses prints the lease
  CLI's `invalid_value` message for `platform` ([lease-api.md,
  Platform](lease-api.md#platform)), byte for byte, with `agentspace: ` before it (architect,
  2026-11-26, for v0.12-T01, pin P54). **Without `-Platform` a command acts on a
  `linux/arm64` host**, so with `-Host`, `-Platform linux/arm64` is the same as no `-Platform` in
  every respect (D91). `windows/amd64` is accepted here, and what each command does on it is the Windows spec's,
  E0.12-T02-S04 ([The platform seam](#the-platform-seam); architect, 2026-11-26, for v0.12-T01,
  pin P9).
- **`-InstanceType`'s value MUST be an EC2 instance type's form:** it matches
  `^[a-z0-9][a-z0-9-]*\.[a-z0-9][a-z0-9-]*\z`, case-sensitively, such as `m9g.2xlarge` or
  `m9g.metal-24xl`. Anything else is a usage error. Whether EC2 offers the type is not checked:
  `cloudformation deploy` refuses one it does not ([deploy](#deploy)). The form is confirmed by the architect, 2026-11-20, for v0.07-T01.
  **v0.09 kept this form check, and added no other** (D67: the operator takes an instance type
  and knows no size). **From v1.2 a second check follows the form's, the family check below,
  made once the command is known** (D138, O2; #0314). The value is never checked against the EC2 driver's map of sizes to types
  ([driver.md, Sizes and instance types](driver.md#sizes-and-instance-types)) for a type's
  being in it, so a person MAY give any type of the
  form whose family the check below accepts, such as `m9g.metal`, and a type the map does not
  hold meets no size once it is recorded (D71's `meets`). **From v0.12 the form accepts every type
  in the map, `m8a.*` included, and is otherwise unchanged** (architect, 2026-11-26, for v0.12-T01,
  pin P28); `meets` reads only the host's platform's column, so a type from another platform's
  column meets no size either. **The host registry's schema gives `instance_type` this form's
  pattern, at most 64 characters** (architect, 2026-11-23, for v0.09-T01, pin P14;
  [state.md, The host registry](state.md#the-host-registry)), so every type the stack reports back
  for a value this check accepted is of the member's form, up to its length. A value longer than
  64 characters passes this check, and is no instance type EC2 offers, so `cloudformation deploy`
  refuses it; should a stack ever report such a type, `deploy`'s step 5 fails as for a value not of
  the member's form.
- **From v1.2 `-InstanceType`'s value MUST also be of a latest-generation C, M or R family of the
  command's platform** (D138, O2; #0314; Terry, 2026-11-30: "T class MUST NOT be used",
  AGENTS.md, "Sizing a host before it runs agents"). **The family is the part of the value before
  its dot.** **`-Platform` decides which families are accepted**, defaulting as everywhere to
  `linux/arm64`: **`c9g`, `m9g` and `r9g` on `linux/arm64`, and `c8a`, `m8a` and `r8a` on
  `linux/amd64` and `windows/amd64`**, the C, M and R classes of the generation the driver's map of
  sizes to types uses for that platform ([driver.md, Sizes and
  instance types](driver.md#sizes-and-instance-types)). So `m9g.large` is refused with
  `-Platform linux/amd64`, `m8a.large` is refused on `linux/arm64`, given or by default, and
  `m8a.large` is accepted with `-Platform linux/amd64`. **Each platform's set MUST be derived from
  its column of that map**, never restated: the families of the column's types, each with its
  class's letter replaced by `c`, `m` and `r`, so a new generation in a column is accepted here with
  no other change. **The check is made after the check that `-InstanceType` applies to `deploy`
  alone (host check 5, below) and before any AWS call, on a value of the form alone**, wherever
  `-Platform` stands on the line: a flag given to the wrong command is reported as that, whatever
  its value, so `status -InstanceType t3.micro` says `-InstanceType applies to deploy alone.`, and
  it applies only where `-InstanceType` is accepted, `deploy`. A value of the form whose family is
  not in its platform's set, T class (`t3.micro`, `t4g.small`) and an older generation
  (`m8g.large`, `m7i.metal-24xl`) among them, is a usage error with the message in the table
  below, which names the platform and its own families, **before any AWS call** and before any
  file is read or written.
- **Help is checked first.** An argument `-h` or `--help`, matched without regard to case, asks for
  help wherever it stands, even where a value is expected. Such a command line gets help, whatever
  else it holds: the help of its command when the line names a known command, and the top level's
  otherwise. So `sync -Alias x --help` prints `sync`'s help and exits 0.
  **Which argument is the command, for help** (architect, 2026-11-19, for v0.06, gap FB-11): the
  line is read from left to right, the argument after `-GiB`, `-Alias`, `-Host`, `-InstanceType`,
  `-Platform`, `-Confirm`, `-Project`, `-Set` or `-Region` is that parameter's value unless it is
  `-h` or `--help`, and the command is the first argument
  that is none of a parameter, a parameter's value and help. A value never names a command, so
  `-Alias up -h` prints the top level's help, and `-Alias -h up` prints `up`'s. **An argument that
  starts with `-` and is not a parameter's value counts as a parameter, known or not** (architect,
  2026-11-19, for E0.06-T01-S01), the same reading as the unknown-parameter row below, so
  `-Foo up -h` prints `up`'s help: help is asked for, so the unknown parameter is never reported.
- **Every help block on this page is exactly what the rewrite prints, byte for byte**, to stdout,
  with a line feed after every line and no carriage return, the last line's included, and a change
  to either MUST change both (architect, 2026-11-19, for v0.06, gap FA-13; as
  [lease-api.md, Commands](lease-api.md#commands) rules for the lease CLI).
- **Every other problem with the command line is a usage error**, which prints one of the messages
  below to stderr, writes nothing to stdout, starts no program and exits 1
  ([Exit codes](#exit-codes)). **The operator MUST NOT prompt for anything**, a missing command
  included, because it runs where nobody can answer (inside a ProxyCommand, and under the lease
  CLI). **The one exception is `github-token`, from v1.10**, a person's command, which
  asks for its token on stdin ([github-token](#github-token); D181 G4). From v1.13 `agentspace project
  create` starts it too, at a console alone, for the person who typed it (D191 P6).

  | Problem | Message |
  |---|---|
  | An argument that looks like a GitHub token, by the token guard above, before everything else | `agentspace: A GitHub token MUST NOT be given on the command line. github-token reads it from stdin.` |
  | No command | `agentspace: No command given. The commands are deploy, up, sync, bootstrap, provision, ca, down, status, grow, guard, retire, github-token, region and network.` |
  | An unknown command `<arg>` | `agentspace: Unknown command '<arg>'. The commands are deploy, up, sync, bootstrap, provision, ca, down, status, grow, guard, retire, github-token, region and network.` |
  | A second positional argument `<arg>` | `agentspace: Unexpected argument '<arg>'.` |
  | An unknown parameter `<arg>` (an argument that starts with `-` and is not a parameter's value) | `agentspace: Unknown parameter '<arg>'.` |
  | A parameter given twice, `-Quiet` and `-All` included | `agentspace: <name> is given more than once.` |
  | `-GiB`, `-Alias`, `-Host`, `-InstanceType`, `-Platform`, `-Confirm`, `-Project`, `-Set` or `-Region` as the last argument, with no value | `agentspace: <name> needs a value.` |
  | A `-GiB` value that is not a decimal integer in range | `agentspace: -GiB MUST be a whole number, not '<arg>'.` |
  | `grow` given a `-GiB` value of 0 or less, by `grow`'s check below | `agentspace: -GiB MUST be 1 or more for grow, not '<arg>'.` |
  | A `-Host` value that is not a project name in the form above | `agentspace: -Host MUST be a project name of 1 to 32 letters, digits and '-' that starts and ends with a letter or digit, not '<arg>'.` |
  | A `-Project` value that is not a project name in `-Host`'s form, from v1.10 | `agentspace: -Project MUST be a project name of 1 to 32 letters, digits and '-' that starts and ends with a letter or digit, not '<arg>'.` |
  | A `-Set` or `-Region` value that is not an AWS region's name in the form above, from v1.11 | `agentspace: <name> MUST be an AWS region's name such as us-east-1: two lowercase letters, one or more lowercase words and one or two digits, joined by hyphens, not '<arg>'.` |
  | A `-Platform` value that the lease CLI's parser accepts and that is not a supported platform (architect, 2026-11-26, for v0.12-T01, pins P2 and P9) | `agentspace: Platform '<platform>' is not supported; agentspace supports linux/arm64, linux/amd64 and windows/amd64.` |
  | A `-Platform` value that the lease CLI's parser refuses as not an `os/arch` pair (architect, 2026-11-26, for v0.12-T01, pin P54) | `agentspace: Platform '<arg>' is not an os/arch pair. Give one as in 'linux/arm64'.` |
  | An `-InstanceType` value that is not of the form above | `agentspace: -InstanceType MUST be an EC2 instance type such as m9g.xlarge, not '<arg>'.` |
  | `deploy` given an `-InstanceType` value of the form above whose family is not one of its platform's: `c9g`, `m9g` and `r9g` on `linux/arm64`; `c8a`, `m8a` and `r8a` on `linux/amd64` and `windows/amd64` (from v1.2; D138, O2) | `agentspace: -InstanceType MUST be of a latest-generation C, M or R family for <platform> (<families>; never T class), not '<arg>'.` Here `<platform>` is the platform as normalized, `linux/arm64` when none was given, and `<families>` its three families joined as `c9g, m9g or r9g` or `c8a, m8a or r8a`. |

  `<name>` is the parameter as this page spells it (`-GiB`, `-Alias`, `-Host`, `-InstanceType`,
  `-Platform`, `-Confirm`, `-All`, `-Quiet`, `-Unleased`, `-Project`, `-Remove`, `-Set`, `-Region`),
  whatever case was given. `<platform>` is the value as the lease
  CLI's parser normalizes it, for a value that parser accepts; such a value holds only ASCII
  letters, digits and `/`. A value it refuses is reported as `<arg>`, the argument as given, as in
  every other row, so `-Platform " Linux "` reports `' Linux '` and an empty value `''` (architect,
  2026-11-26, for v0.12-T01, pin P54). **`-Platform` with no value is
  worded as `-Host`'s is**, by the same row, and its value's two rows stand right after `-Host`'s
  (architect, 2026-11-26, for v0.12-T01, pin P39); both are found
  in the left-to-right reading, as every row of this table is. **The two command-list messages, the `-Host` message
  and the `-InstanceType` message are confirmed by the architect, 2026-11-20, for v0.07-T01**; the
  command-list messages' `guard`, added for v0.08, and the `-GiB` message for `grow`, which keeps
  its "MUST", are confirmed by the architect, 2026-11-21, for v0.08-T01, S01 batch; the
  command-list messages' `retire`, last, is E0.12-T06-S01's, added in the order the commands were
  added, its `github-token` is E1.10-T01-S04's, and its `region` and `network`, last, are
  E1.11-T01-S02's. `<arg>` is the argument as given, with each control character in it
  written as `?`, so that the message stays one line: so `grow -GiB -0` reports `'-0'` and
  `grow -GiB +0` reports `'+0'`.
- **The checks run in this order, and the first failure ends the command:** from v1.10 the token
  guard above; then help; then the
  arguments read from left to right, the first usage error found among them reported (a missing
  command is found only once the whole line is read); then, from v1.10, `github-token`'s checks
  below; then, from v1.11, the checks of `region` and `network` below; then the two `-Alias` checks
  below, in their
  order; then the host checks below, in their order, with v0.12's three among them and
  v0.12-T06's two; then `grow`'s `-GiB` check below; then `retire`'s check
  ([retire](#retire), its command line); then, from v1.0-T04, the last check below, of a command
  given no host (D128). So
  `status -GiB abc -Alias bad!` reports the `-GiB` message, `status -Host bad! -GiB abc` reports
  the `-Host` message, `ca -Alias x -Host y` reports `agentspace: -Alias applies to up alone.`, and
  `grow -All -GiB 0` reports `agentspace: -All applies to status, down and sync alone.` **At each argument a
  repeated name is found before a missing value** (architect, 2026-11-19, for E0.06-T01-S01, as
  keeper.md's check 1 reads its own), so `status -GiB 1 -GiB` reports `agentspace: -GiB is given
  more than once.`
- **Then the home and the system folder, for every command** (architect, 2026-11-19, for
  E0.06-T01-S01): when `USERPROFILE` is unset or empty the command fails with exactly
  `agentspace: USERPROFILE is not set, so there is no home folder.`, and when `SystemRoot` is,
  with `agentspace: SystemRoot is not set, so Windows' programs cannot be found.`, checked in that
  order, before anything else runs and exit 1. Help and usage errors need neither. In caller mode
  either is the "Could not reach the host" line ([What a caller sees](#what-a-caller-sees-d1-card-0087)).
- **The alias check and the host checks are part of the command line**, and run before anything
  but help and the usage errors, as below. **Then, after the home and the system folder, the host
  is looked up**: every command but `ca` finds its host's record, the one `-Host` names, or every
  record for `-All` and for `guard` ([guard](#guard)), before it starts any program or makes any
  AWS call
  ([From the command line](#from-the-command-line)).
- Note on where this came from: the prototype's shell binds the command line before the script
  runs, and reports each of these problems as its own error record, with exit 1, and, in the one
  pair tried, the first from the left. The record is not agentspace's message, so this is a
  requirement the prototype does not meet ([Requirements the prototype does not meet
  yet](#requirements-the-prototype-does-not-meet-yet)). With its stdin closed or not a console, it
  does not prompt for a missing command; at an interactive console it was not run.

| Parameter | Type | Default | Applies to | Notes |
|---|---|---|---|---|
| `-GiB <n>` | Integer | `2` | `grow` | The GiB to add to the root volume, 1 or more (D61). Every command checks its form ([Command line](#command-line)), so `status -GiB abc` is a usage error; `grow` then refuses a value of 0 or less before any AWS call, and every other command, `guard` included, ignores the value ([grow](#grow)). |
| `-Alias <alias>` | SSH host alias | The host's own alias: `agentspace-host.<project>` for a `linux/arm64` host, swimcoach's included, `agentspace-host.<project>.<os>-<arch>` for a host of another platform (D91) | `up` | The SSH host alias the token push connects with (D9, card #0057). Any other command given `-Alias` fails. |
| `-Host <project>` | Project name | None: every command that takes it needs it, or `-All` where `-All` applies (D128) | `deploy`, `up`, `sync`, `bootstrap`, `provision`, `down`, `status`, `grow`, `retire` (D104, D128) | The project whose host the command acts on (D49, D55). `-Host swimcoach` names swimcoach's record, an ordinary host's (D128). `ca` and `guard` given `-Host` fail. [Which host a command acts on](#which-host-a-command-acts-on). |
| `-Platform <os/arch>` | Platform | `linux/arm64` | `deploy`, `up`, `sync`, `bootstrap`, `provision`, `down`, `status`, `grow`, `retire` (D91, D101, D104) | The platform of the project's host the command acts on: `linux/arm64`, `linux/amd64` or `windows/amd64`, normalized, in every form the lease CLI's `--platform` takes ([Command line](#command-line); architect, 2026-11-26, for v0.12-T01, pins P1, P9 and P38). With `-Host`, `-Platform linux/arm64` is the same as no `-Platform` in every respect. **It needs `-Host`**: `-Platform` without `-Host` fails, so swimcoach's host on another platform is named `-Host swimcoach -Platform <platform>`. `ca` and `guard` given `-Platform` fail, and so does `-Platform` with `-All`, which acts on every platform's hosts (architect, 2026-11-26, for v0.12-T01, pin P39). [A host's platform and its names](#a-hosts-platform-and-its-names). |
| `-InstanceType <type>` | EC2 instance type | None: the stack's previous value, or the template's default for a stack `deploy` creates | `deploy`, for every host | The instance type the host's stack is deployed with (P13, architect, 2026-11-20, for v0.07-T01; D67, D71). **It is the one way any host changes size** (D67): `stack-parameters.json`'s `InstanceType` is not passed and not used ([deploy](#deploy), step 2; architect, 2026-11-23, for v0.09-T01, pin P6). A provisioning run gives its deploy step one from its project's `pending` leases when no live `ready` lease holds the host ([provision](#provision), step 4), and its command line takes none. Any other command given `-InstanceType` fails. |
| `-Confirm <host name>` (from v0.12-T06) | A host's name | None | `retire`, which requires it (D104; architect, 2026-11-28, for v0.12-T06, pin P1) | The host's name, typed out: `<project>` on `linux/arm64`, `<project>.<os>-<arch>` on any other platform, compared byte for byte with the name `-Host` and `-Platform` give ([retire](#retire)). Any other command given `-Confirm` fails (host check 6). |
| `-All` | Switch | Off | `status`, `down`, `sync` | Every host in the host registry, one at a time ([Every host at once](#every-host-at-once--all)). Any other command given `-All` fails, and so does `-All` with `-Host`. |
| `-Unleased` (from v1.05) | Switch | Off | `down`, with `-Host` | Stop the host only when no live lease of the project on its platform exists and no provisioning run or deploy is making it (D153 F3, D158 U4; [down](#down)). Any other command given `-Unleased` fails, and so does `-Unleased` with `-All` or without `-Host`. The lease CLI's last release asks for it. |
| `-Project <project>` (from v1.10) | Project name | None | `github-token`, which requires it (D181 G4) | The project whose GitHub token `github-token` stores or removes, normalized as `-Host`'s value is ([github-token](#github-token)). Any other command given `-Project` fails. |
| `-Remove` (from v1.10) | Switch | Off | `github-token` | Deletes the project's stored GitHub token in place of storing one; the project list and stdin are not read ([github-token](#github-token)). Any other command given `-Remove` fails. |
| `-Set <region>` (from v1.11) | AWS region's name | None: `region` then only lists | `region` | The region to make current, the one a new host's stack is made in (D183 R1, R4; [region](#region)). Any other command given `-Set` fails. |
| `-Region <region>` (from v1.11) | AWS region's name | None | `network`, which requires it (D183 R4) | The region to make agentspace's network in ([network](#network)). Any other command given `-Region` fails. |
| `-Quiet` | Switch | Off | Every command | Suppresses every message that is not a failure and not `status`'s report, warnings included ([Messages](#messages)); for `github-token`, every line it prints to stdout ([github-token](#github-token)); for `region`, every line but its listing ([region](#region)). |
| `-h`, `--help` | Switch | | Every level | Prints the help of the level it is at to stdout and exits 0, doing nothing else. The prototype has no help of its own ([Q2](#open-questions)); the texts below are what the rewrite MUST print, naming the operator `agentspace-operator` ([Programs and install layout](#the-programs)). |

**`github-token`'s checks come right after the command is found, from v1.10** (D181 G4), before
the `-Alias` checks, so a line refused before v1.10 keeps its message: a line holding
`github-token`, `-Project` or `-Remove` was an unknown command or parameter before.
1. **Any command but `github-token` given `-Project`** fails with
   `agentspace: -Project does not apply to <command>.`, and **given `-Remove`** with
   `agentspace: -Remove does not apply to <command>.`, checked in that order.
2. **`github-token` given any other parameter** fails with
   `agentspace: <name> does not apply to github-token.`, the first given of `-Host`, `-Platform`,
   `-All`, `-GiB`, `-Alias`, `-InstanceType`, `-Confirm` and `-Unleased`, in that order,
   whatever order the line gives them in. `-Quiet` is not among them: every command takes it.
3. **`github-token` without `-Project`** fails with
   `agentspace: github-token needs -Project <project>.`, with `<project>` written as those nine
   characters. A line that passes runs `github-token`, after the home and the system folder; no
   other check below applies to it.

**The checks of `region` and `network` come right after `github-token`'s, from v1.11** (D183 R4),
before the `-Alias` checks, so a line refused before v1.11 keeps its message: a line holding
`region`, `network`, `-Set` or `-Region` was an unknown command or parameter before.
1. **Any command but `region` given `-Set`** fails with
   `agentspace: -Set does not apply to <command>.`, and **any command but `network` given
   `-Region`** with `agentspace: -Region does not apply to <command>.`, checked in that order.
2. **`region` or `network` given any other parameter** fails with
   `agentspace: <name> does not apply to <command>.`, the first given of `-Host`, `-Platform`,
   `-All`, `-GiB`, `-Alias`, `-InstanceType`, `-Confirm` and `-Unleased`, in that order, whatever
   order the line gives them in. `-Project` and `-Remove` are refused by `github-token`'s check 1,
   with the same words, and `-Quiet` is not among them: every command takes it.
3. **`network` without `-Region`** fails with `agentspace: network needs -Region <region>.`, with
   `<region>` written as those eight characters. A line that passes runs its command, after the
   home and the system folder; no other check below applies to it, and neither command looks up a
   host.

**`-Alias` is checked before anything but help and the usage errors runs**, for every command:
1. **Given with any command but `up`**, the operator fails with `agentspace: -Alias applies to up
   alone.`
2. **An alias MUST match `^[A-Za-z0-9._-]+\z`, case-sensitively, and MUST NOT start with `-`**,
   because it lands on ssh's command line, where a leading `-` would be read as an option. `\z`,
   unlike `$`, never matches before a trailing newline, and an empty alias fails. Any other value fails with
   `agentspace: -Alias MUST be an SSH host alias of letters, digits, '.', '_' and '-' that does not
   start with '-'.` Without `-Alias`, `up` pushes over the host's own alias, `agentspace-host.<project>`
   or `agentspace-host.<project>.<os>-<arch>`, which every normalized project and supported
   platform make a valid alias. Nothing is started before this check, not even an AWS call.

**The host checks run next, in this order** (D49, D55; each message is confirmed by the architect, 2026-11-20, for v0.07-T01):
1. **`-Host` given with `ca` or `guard`** fails with `agentspace: -Host does not apply to <command>.`,
   `<command>` being `ca` or `guard` as this page spells it, so `ca`'s message is unchanged byte for
   byte (the `guard` form is the architect's, 2026-11-21, for v0.08-T01, S01 batch). `guard -Host x -All` therefore reports the
   `-Host` message, check 1 coming before check 3.
   - **Check 1a, from v0.12: `-Platform` given with `ca` or `guard`** fails with
     `agentspace: -Platform does not apply to <command>.`, in the form of check 1's message (architect,
     2026-11-26, for v0.12-T01, pin P55).
2. **`-All` given with any command but `status`, `down` and `sync`** fails with
   `agentspace: -All applies to status, down and sync alone.`
3. **`-Host` and `-All` together** fail with `agentspace: -Host and -All cannot be given together.`
   - **Check 3a, from v0.12: `-Platform` and `-All` together** fail with
     `agentspace: -Platform and -All cannot be given together.`, in the form of check 3's message
     (architect, 2026-11-26, for v0.12-T01, pin P55): `-All` acts on every host
     of every platform ([Every host at once](#every-host-at-once--all)).
   - **Check 3b, from v1.05: `-Unleased`** is `down`'s alone, never with `-All`, and needs `-Host`
     (D158 U4). Given with any other command it fails with `agentspace: -Unleased applies to down
     alone.`; with `-All`, `agentspace: -Unleased and -All cannot be given together.`; and without
     `-Host`, `agentspace: down -Unleased needs -Host <project>.`, with `<project>` written as those
     nine characters, in the form of check 4's message. They are checked in that order, after check
     3a and before check 4, so no line refused before v1.05 changes its message: a line holding
     `-Unleased` was an unknown parameter before.
4. **`provision` without `-Host`** fails with `agentspace: provision needs -Host <project>.`, with
   `<project>` written as those nine characters. **From v0.12-T06, `retire` without `-Host` fails
   the same way**, with `agentspace: retire needs -Host <project>.` (D104; architect, 2026-11-28,
   for v0.12-T06, pins P1 and P21), so `provision`'s message is unchanged byte for byte.
   - **Check 4a, from v0.12: `-Platform` without `-Host`** fails with
     `agentspace: -Platform needs -Host <project>.`, with `<project>` written as those nine
     characters, in the form of check 4's message (architect, 2026-11-26, for
     v0.12-T01, pin P55). `-Platform` names the platform of a project's
     host, so it never stands alone: swimcoach's host on another platform is
     `-Host swimcoach -Platform <platform>`.
5. **`-InstanceType` given with any command but `deploy`** fails with
   `agentspace: -InstanceType applies to deploy alone.`, whatever its value (a value of the
   form). **From v1.2 a check 5a follows it for `deploy`: the family check** ([`-InstanceType`'s
   bullet above](#command-line); D138, O2). It refuses a value whose family is not its platform's,
   after check 5 and before any AWS call, so no line refused before v1.2 changes its message but
   a `deploy` line whose type is outside its platform's families.
6. **From v0.12-T06: `-Confirm` given with any command but `retire`** fails with
   `agentspace: -Confirm applies to retire alone.`, in the form of check 5's message (D104;
   architect, 2026-11-28, for v0.12-T06, pins P1 and P21).
7. **From v0.12-T06: `retire` without `-Confirm`** fails with
   `agentspace: retire needs -Confirm <host name>.`, with `<host name>` written as those eleven
   characters, in the form of check 4's message (architect, 2026-11-28, for v0.12-T06, pins P1
   and P21).

**v0.12-T06 adds checks 6 and 7 after check 5, and the `retire` form of check 4** (D104), and
renumbers none, so every line a check refused before is refused by the same check with the same
message: a line holding `retire` was an unknown command before, and one holding `-Confirm` an
unknown parameter. So `retire -Platform linux/amd64 -Confirm x` reports check 4's `retire`
message, `retire -Host x -InstanceType m8a.large` check 5's, and `status -Confirm x` check 6's.

**v0.12 adds checks 1a, 3a and 4a, each right after the `-Host` check it mirrors** (D91; architect,
2026-11-26, for v0.12-T01, pin P39), and renumbers none, so every line a check refused before
v0.12 is refused by the same check with the same message: a line holding `-Platform` was an
unknown parameter before v0.12. So `guard -Host x -Platform linux/amd64` reports check 1's message,
`status -All -Platform linux/amd64 -InstanceType m8a.large` check 3a's, `provision -Platform
linux/amd64` check 4's, and `status -Platform linux/amd64 -InstanceType m8a.large` check 4a's.

**v0.09 deleted v0.07's sixth host check and its message** (D67, D71: `deploy -InstanceType
<type>` is allowed for every host; architect, 2026-11-23, for v0.09-T01, pin
P5). It refused `deploy -InstanceType` without `-Host`, or with `-Host swimcoach`. Such a line now
passes the host checks; one without `-Host` is refused by the last check, below
(D128), and one with `-Host` goes on to the home and the system folder like any `deploy`. **Five
host checks remain**: checks 1 to 5, their messages and their order are unchanged, check 5
included, so every line another check refused before v0.09 is refused by the same check with the
same message. v0.12-T06's checks 6 and 7, above, come after them.

**Then `grow`'s `-GiB` check** (D61, #0164): **`grow` given a `-GiB` whose value is 0 or less**
fails with `agentspace: -GiB MUST be 1 or more for grow, not '<arg>'.`, a usage error, exit 1, as
every operator usage error is (D61 as corrected; P7, architect, 2026-11-21, for v0.08-T01). The
default, 2, passes. It is checked after the host checks and before the home and the system folder,
as every usage error is, so it needs neither, and before the host registry is read, so
`grow -Host nobody -GiB 0` reports it rather than the project's missing host (architect,
2026-11-21, for v0.08-T01, S01 batch). **It starts no program and makes no AWS call**: no `ec2 describe-instances`, no
`ec2 describe-volumes`, no `ec2 modify-volume`, and for `-Host` no key, certificate or alias is
written. No other command checks the value.

**Then, from v0.12-T06, `retire`'s check**: the confirmation, by the command line alone, with exit
1, before the home and the system folder, as `grow`'s check is ([retire](#retire), its command
line; D104).

**Then, from v1.0-T04, the last check: a command that needs a host and was given none** (D128).
Every command but `ca` and `guard`, given neither `-Host` nor `-All`, fails with exit 1:

| Command | Message |
|---|---|
| `deploy` | `agentspace: deploy needs -Host <project>.` |
| `up` | `agentspace: up needs -Host <project>.` |
| `sync` | `agentspace: sync needs -Host <project> or -All.` |
| `bootstrap` | `agentspace: bootstrap needs -Host <project>.` |
| `down` | `agentspace: down needs -Host <project> or -All.` |
| `status` | `agentspace: status needs -Host <project> or -All.` |
| `grow` | `agentspace: grow needs -Host <project>.` |

`<project>` is written as those nine characters, in the form of check 4's message, which
`provision` and `retire` meet first. **It is the last check of the command line, and renumbers
none**, so every line refused before v1.0-T04 keeps its message: `status -InstanceType m9g.xlarge`
check 5's, `grow -GiB 0` `grow`'s, `up -Platform linux/amd64` check 4a's, and an `-Alias` refusal
its own.

Nothing is started before these checks either, and none reads a file.

### Streams

- **The operator's own messages go to stderr, every one**, progress, warnings, failures and
  `status`'s report alike, so that `up` is safe inside a ProxyCommand, whose stdout is the SSH
  connection ([The ProxyCommand](#the-proxycommand) says why).
- **`up` MUST write nothing to stdout, and MUST NOT let anything it starts write there.** The
  ProxyCommand also sends `up`'s stdout to stderr, as a second guard.
- **`up` MUST NOT read its stdin, and MUST NOT let anything it starts read it**, because inside a
  ProxyCommand its stdin is the SSH client's. Every program the operator starts that needs input
  gets its own pipe, and every other program gets an empty or closed stdin. The prototype lets the
  AWS CLI inherit `up`'s stdin ([Requirements the prototype does not meet
  yet](#requirements-the-prototype-does-not-meet-yet)).
- **Output of programs the operator runs is passed through as they write it**, for `deploy`,
  `sync`, `bootstrap`, `provision`, `grow` and, from v1.11, `network`: the AWS CLI's
  `cloudformation deploy` output,
  `go build`'s, the host's `install.sh` lines, the bootstrap's output and `grow`'s `df` table
  reach the operator's stdout or stderr as those programs wrote them. A caller MUST NOT parse
  that output; it is for a person.
- **A pass-through call MUST return once the program it runs exits**, with everything that
  program wrote already passed through, as the bullet above says (architect, 2026-11-20, for
  E0.06-T05-S02, #0139). The operator's `deploy` once waited forever after the AWS CLI's
  `cloudformation deploy` had exited, having passed none of its lines through.
- **`github-token` is the one exception to both rules above, from v1.10** (D181 G4): it prints its
  link and its result to stdout, and reads one line, the token, from its stdin
  ([github-token](#github-token)). Its failures go to stderr, as every command's do. From v1.13
  `agentspace project create` starts it, at a console alone and with its stdout sent to stderr (D191 P6),
  and no other agentspace program does, so it never runs inside a ProxyCommand, under the keeper or under
  `agentspace lease`.
- **Help goes to stdout**, with exit 0. **Help that cannot be written**, to a full or closed
  stdout, fails with `agentspace: Could not write the help to stdout.` on stderr and exit 1
  (architect, 2026-11-19, for E0.06-T01-S01).

### Exit codes

| Exit | When |
|---|---|
| 0 | The command did what was asked. |
| 1 | Any failure, usage errors included. The last message on stderr says what failed. |

**The operator's commands MUST NOT exit with any other code.** The ProxyCommand has its own
rule: [The ProxyCommand](#the-proxycommand). Unlike
[the lease CLI](lease-api.md#exit-codes-and-errors), the operator gives usage errors exit 1, as the
prototype does for every usage error, the `-Alias` refusals included ([Q1](#open-questions),
closed).

**A failure MUST end the command at once**, with nothing after it run, and MUST print one message
that starts `agentspace: `. **The two exceptions are `-All` and `guard`** ([Every host at
once](#every-host-at-once--all); [guard](#guard)): a failure on one host ends that host's part, and
the command goes on to the next host and exits 1 at its end, unless the failure is #0034's sign-in
message, which ends it at once (architect, 2026-11-20, for v0.07-T01; for `guard`, architect,
2026-11-21, for v0.08-T01, S01 batch). `grow`'s refusal of a `-GiB` of 0 or less is a usage error like any other, exit 1 (P7,
architect, 2026-11-21, for v0.08-T01). **A failure MUST NOT print a runtime's error record,
stack or exception text in place of that message.** Where a message carries the system's error
text, it is the system's own words alone: a runtime's addition, such as Rust's trailing
` (os error <n>)`, is dropped (architect, 2026-11-19, for E0.06-T03-S01). The prototype does in
some cases
([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).

### Messages

- **Each message is one line**, except the few that this page shows on several lines, ending in a
  line feed. A message starts with a capital, or with `agentspace: `, or with a path or an
  identifier.
- **A failure starts `agentspace: `**, followed by the text this page gives.
- **A warning starts `agentspace: ` too**, and does not change the exit code. Only the token push,
  `provision`'s last step, which places the project's pending leases ([provision](#provision)),
  and `sync`'s patch wait, for a patch run that failed ([The patch wait](#the-patch-wait); P21),
  warn.
- **A progress message has no prefix.** So has each line `github-token` prints to stdout, from
  v1.10 ([github-token](#github-token)), and `-Quiet` withholds every one of them, its link
  included, as it withholds a progress message.
- **`-Quiet` suppresses progress messages and warnings.** Failures, `status`'s report, from v1.11
  `region`'s listing ([region](#region)), and the `Host` line that `-All` prints before each host
  always print. `guard`'s progress lines are
  suppressed, and its log is not ([guard](#guard)). Output passed through from other
  programs is not affected by `-Quiet`. **Nor is the detail `AGENTSPACE_DIAGNOSTIC` asks for**
  (architect, 2026-11-19, for E0.06-T01-S01): it prints only in caller mode, which has no
  `-Quiet`, and a caller who sets the variable asked for it.
- **Placeholders in this page's message texts:** `<id>` is the instance ID, `<vol>` a volume ID,
  `<fp>` a key fingerprint (`SHA256:...`), and `<user>` the Windows user name, as the value of
  `USERNAME`, with no domain. `<project>` is a normalized project name, and `<stack>` a host's
  stack name, `agentspace-host-<project>` or, from v0.12,
  `agentspace-<os>-<arch>-host-<project>` ([A host's platform and its
  names](#a-hosts-platform-and-its-names)). `<platform>` is a normalized platform, such as
  `linux/amd64`, and `<host name>` a host's name: `<project>` on `linux/arm64`, and
  `<project>.<os>-<arch>` on every other platform ([A host's platform and its
  names](#a-hosts-platform-and-its-names)). Other placeholders are named where they appear.
- **From v0.12, a message about a host that is not on `linux/arm64` names it by its host name**
  (architect, 2026-11-26, for v0.12-T01, pins P12 and P44): wherever a message this page gives
  names a host by its project, as `'<project>'`, a host on another platform is named
  `'<host name>'`, so `agentspace: A provisioning run for 'example.linux-amd64' is already
  running.`; and wherever a message suggests a command line holding `-Host <project>`, whose value
  stays the project, ` -Platform <platform>` follows it for such a host. **Every message about a
  `linux/arm64` host is unchanged, byte for byte**, since its host name is its project. A provisioning run's log line carries the message it logs, so its `reason` follows.
  **The rule does not rewrite `provision`'s two project-list refusals** ([provision](#provision),
  step 1): each is about the project's entry, not a host, and names the project as `'<project>'` on
  every platform. So the no-entry message is v0.07's, byte for byte, on every platform (architect,
  2026-11-26, for v0.12-T01, pin P58), as the EC2 driver's no-entry message stays
  its own (pin P3), and the message for an entry that does not approve the platform names the
  project and the platform (architect, 2026-11-26, for v0.12-T01, pin P58).
- **From v1.11 a creation with no zone fails with
  `agentspace: No zone of region '<region>' offers instance type '<type>'; no stack was made.`**
  ([Where a new host goes](#where-a-new-host-goes); D183 Z2), `<region>` the current region and
  `<type>` the size asked, exactly; and a malformed answer of either zone read fails with
  `agentspace: Unexpected answer from ec2 <operation>: no <member>.`, as every malformed answer
  does. **The lease's own message for it is the EC2 driver's** ([driver.md, Unsatisfiable
  requests](driver.md#unsatisfiable-requests)), which names no backend (D1) and no region or zone
  by name.
- **From v1.11 a creation whose current region has no network listed fails with
  `agentspace: Region '<region>' has no network; run 'agentspace-operator network -Region <region>' first.`**,
  `<region>` the current region, exactly, for every current region but us-east-2 ([Where a new
  host goes](#where-a-new-host-goes); D183 R7); **and a `regions.json` that a creation cannot
  read fails with `agentspace: Cannot read <path>.`, one that is not valid with
  `agentspace: <path> is not valid.`**, `<path>` the file's full path. Neither names a VPC or a
  subnet.
- **Messages carry the instance ID and volume IDs.** A check that captures the operator's stderr
  captures them, and MUST withhold them from anything committed or reported. The repository is
  public.

### Programs it starts

**Card #0027 (ssh and scp by full path) is carried in here as a requirement.**
- **Every `ssh` and `scp` the operator starts MUST be Windows OpenSSH's, by full path:**
  `%SystemRoot%\System32\OpenSSH\ssh.exe` and `scp.exe`. It MUST NOT be found through `PATH`.
  Started from Git Bash, `PATH` finds MSYS's ssh, which runs the ProxyCommand through `/bin/sh`
  and mangles its Windows path (`exec: C:WindowsSystem32cmd.exe: not found`).
- **So `deploy`, `up`, `sync`, `bootstrap`, `provision`, `status`, `grow` and `retire` MUST work
  when the operator is started from Git Bash**, with or without `-Host` or `-All`.
  That is #0027's done-when, and this requirement closes it once the rewrite meets it.
- **Source:** in the prototype only the token push's ssh and the CA key's scp are by full path;
  every other ssh and scp is by bare name.

**Every program the operator and the ProxyCommand start, and their own process, MUST run with
Windows' execution-speed power throttling turned off** (D161 P1).
- **Each `main` MUST turn it off for its own process first thing**, beside the error mode it sets
  (#0225).
- **Each start MUST turn it off for its child right after the spawn, before anything waits for
  it**: `agentspace-run`'s own starts and `start_guarded` do, and every other start (the push's
  ssh, the tunnel, `go build`) calls `agentspace_run::unthrottle_child` itself.
- **A failure to turn it off MUST be ignored silently**: the program runs as it would have, and no
  output changes. It applies to every run, not only a detached one.
- **Why:** a process tree that no foreground app owns, such as the detached provisioning run
  ([driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run)), runs
  throttled: `aws --version` took 1.71 to 2.02 s there against 0.38 to 0.43 s by hand, and 0.36 to
  0.51 s with throttling turned off on the child. The state is not inherited, so each process is
  set on its own.

**The other programs, and how each is found:**

| Program | Found as | Used by |
|---|---|---|
| Windows OpenSSH `ssh.exe`, `scp.exe` | `%SystemRoot%\System32\OpenSSH\`, by full path (#0027) | `sync`, `bootstrap`, `provision`, `grow`, the token push |
| `ssh-keygen.exe` | `%SystemRoot%\System32\OpenSSH\ssh-keygen.exe` | `ca`; `sync`'s CA check; and `deploy`'s CA check and the operator's key and certificate ([How the operator reaches a host](#how-the-operator-reaches-a-host)). Like the CA's own steps, the key and the certificate MAY be made without starting it, by any tool that writes state.md's formats. **The product starts it for none of these**: it looks for the file, and makes and reads them itself. From v0.12-T06, `retire`'s `-F` and `-R` of a host's lines in agentspace's known-hosts file, always by this full path and through no seam, and never replaced by another tool ([retire](#retire), step 9; architect, 2026-11-28, for v0.12-T06, pins P6 and P18) |
| AWS CLI v2 | `C:\Program Files\Amazon\AWSCLIV2\aws.exe`; when that file is missing, `aws` on `PATH`. The tunnel alone has no fallback ([The ProxyCommand](#the-proxycommand), step 6) | Every command but `ca`, and `retire` only for a host that has a record ([retire](#retire)); the ProxyCommand's tunnel |
| Session Manager plugin | Found by the AWS CLI on `PATH`; the ProxyCommand puts `C:\Program Files\Amazon\SessionManagerPlugin\bin` first | The ProxyCommand's tunnel |
| `icacls.exe`, `taskkill.exe` | `%SystemRoot%\System32\`, by full path | `ca`; the token push's time limit. **The rewrite MAY reach either outcome through the Windows API instead, and starts neither then** (architect, 2026-11-19, for v0.06, gap FB-15): `ca`'s steps and the push's step 4 define the outcome, and this row only says how each is found when it is started |
| `go` | On `PATH` | `sync`, to build the localswim CLI |
| The operator, `agentspace-operator.exe` | In the ProxyCommand's own folder ([How each program finds the others](#how-each-program-finds-the-others)); a ProxyCommand that runs `up` in its own process starts none. The prototype's ProxyCommand runs `powershell.exe` (Windows PowerShell 5.1), found on `PATH`, with its `agentspace.ps1` | The ProxyCommand, to run `up` |
| The operator, `agentspace-operator.exe`, as a provisioning run | In the lease CLI's own folder, or the program `AGENTSPACE_PROVISION_CMD` names ([How each program finds the others](#how-each-program-finds-the-others)), by the EC2 driver, which starts `provision -Host <project>` detached for a `linux/arm64` host, byte for byte as before v0.12, and from v0.12 `provision -Host <project> -Platform <platform>`, the normalized platform, for a host of another platform (architect, 2026-11-26, for v0.12-T01, pin P30) ([driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run); D48, D55, D91) | The driver; the operator itself starts no run of `provision` |
| The operator, `agentspace-operator.exe`, as a guard run | In the keeper's own folder, or the program `AGENTSPACE_GUARD_CMD` names, started by the keeper as `guard`, detached ([keeper.md, Starting the guard](keeper.md#starting-the-guard); D56, D63) | The keeper; the operator itself starts no guard |

**How the paths are written (A-24):** a path that starts `%SystemRoot%` MUST be built from the value
of `SystemRoot` as the operator finds it, never from the fixed text `C:\Windows`, which is that
value on every machine seen; the prototype builds them so. The two Amazon paths are the fixed text
the table gives, as in the prototype; the rewrite MAY build them from `ProgramFiles` instead, whose
value is `C:\Program Files` on every machine seen. A ProxyCommand line, which no shell expands, is
written as [state.md, The alias file](state.md#the-alias-file) says.

**When a default program cannot be run** (architect, 2026-11-19, for E0.06-T01-S02), the command
fails, exit 1, with exactly:
- `agentspace: <path> is missing; install the Windows OpenSSH client.` for a missing `ssh.exe` or
  `scp.exe`, the words of `ca`'s step 1;
- `agentspace: The AWS CLI is not installed: <path> is missing and no aws is on PATH.` for an AWS
  CLI found neither way (the tunnel's has no fallback, and says `<path> is missing.` alone);
- `agentspace: Could not run <path>.` for a program that exists but cannot be started.

`<path>` is the full path the default names. In caller mode each is the "Could not reach the host"
line. The `PATH` search finds only a file the system can run, so an `aws` there that is not
executable is passed over, and the answer is "not installed". **A remote command that breaks gap FA-15's rule is a defect of the operator's own, never
sent**, and fails with `agentspace: The remote command cannot be sent: <reason>.`, without the
command, and caller mode's "Could not reach the host".

**A test MAY name the AWS CLI, `ssh` and `scp` that the operator runs in place of the ones above**,
through three environment variables, and nothing else MAY ([The test seam](#the-test-seam)). The
table is what runs when none is set, and the full-path rule above binds that default alone.

**The operator's and the ProxyCommand's `main` MUST each set the process's error mode to
`SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX` before they start or open anything** (#0225, D81),
beside `agentspace-run`'s own guard (#0217), which sets the same two bits on the starting thread
around its one `CreateProcess` and puts them back: a process at error mode 0 (one started hidden,
say) that starts a file that is not a program would otherwise wait at a modal "Unsupported 16-Bit
Application" dialog for a person, and a program's children inherit the process's mode.

**What MUST NOT appear among any program's arguments is in [Secrecy](#secrecy).**

### AWS failures

**Card #0034 (an expired aws login gets agentspace's own message) is carried in here as a
requirement.**
- **When an AWS CLI call fails because the sign-in has expired or is missing, the operator MUST
  fail with exactly:**

  ```
  agentspace: AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry.
  ```

  A failure is a sign-in failure when the CLI's error text matches `expired`, `aws login` or
  `Unable to locate credentials`, without regard to case. That is the prototype's test; whether
  it catches every form of the CLI's expired-login error is [Q26](#open-questions).
- **Any other failure of a call whose output the operator reads MUST fail with `agentspace: `
  followed by the CLI's own error text**, trimmed, and never with a runtime's error record or stack
  in its place. **The error text is the CLI's stderr; when that is empty, its stdout; and when
  both are, `The AWS CLI failed with exit code <n>.`** (architect, 2026-11-19, for
  E0.06-T01-S02). **A call whose JSON answer does not parse fails with
  `agentspace: Unexpected answer from <service> <operation>: not JSON.`**, the form of FB-08's
  message.
- **Inside the ProxyCommand the sign-in message MUST print exactly as above**, so that
  `ssh <lease alias>`, `ssh agentspace-project.<project>` and the Claude desktop app show it, not a raw error, before
  ssh's own `Connection closed by UNKNOWN port 65535`. **Every other AWS failure there prints the
  caller's message in place of the CLI's text**, which only `AGENTSPACE_DIAGNOSTIC` lets through
  ([What a caller sees](#what-a-caller-sees-d1-card-0087)). The rule above, `agentspace: ` and the
  CLI's own text, binds a person's commands alone.
- **It MUST hold for every AWS call whose failure fails the command**, `cloudformation deploy`
  included. The calls whose failure is retried or ignored are listed in
  [Calls by command](#calls-by-command).
- **`cloudformation deploy`'s output is passed through as it is written.** The operator MUST also
  scan its error text for the sign-in test, and otherwise ends with `deploy`'s own message
  ([deploy](#deploy), step 4). The prototype does not scan it. The tunnel runs only in the
  ProxyCommand, and its errors are [What a caller sees](#what-a-caller-sees-d1-card-0087)'s.
- **Source:** in the prototype, the AWS CLI's stderr is merged into its output while every error
  is terminating, so under Windows PowerShell 5.1 the CLI's first stderr line throws before the
  exit code is checked, and the message above never prints (#0034). The same
  mechanism may reach two more calls ([Q5](#open-questions)).

**Every AWS CLI call the operator makes passes `--region <the host's region>`, and every call but
`cloudformation deploy`, `ec2 wait instance-stopped` and the tunnel also passes `--output json`**,
whether or not its output is then read ([Calls by command](#calls-by-command)). **From v1.11 a
host keeps the region it was made in for life, its record's `region`, and every AWS call about a
host MUST name that region** (D183 R1, R2; [state.md, The host
registry](state.md#the-host-registry)): a record with no `region`, which is every host made before
v1.11, is in `us-east-2` (D107, D111), the operator's `DEFAULT_REGION`. **A stack `deploy` creates
is created in the current region** ([Where a new host goes](#where-a-new-host-goes); D183 R7), which
is `us-east-2` unless `region -Set` chose another. The calls are listed per command in
[The AWS side](#the-aws-side).
**The order of the arguments MUST be:** the service, the operation, `--region <the host's region>`,
then `--output json` where it is passed, then the operation's own arguments in the order
[Calls by command](#calls-by-command) gives them (architect, 2026-11-19, for v0.06, gap FB-07). The
tunnel's line in [The ProxyCommand](#the-proxycommand), step 6, is that order. So a stand-in finds
the service and the operation as its first two arguments. **For `ec2 wait instance-stopped` the
operation is `wait`**, and `instance-stopped` is the first of its own arguments, so the line is
`ec2 wait --region <the host's region> instance-stopped --instance-ids <id>`, with no
`--output json` (architect, 2026-11-19, for E0.06-T03-S03, run against the real AWS CLI and
accepted).

**`network`'s calls, from v1.11, name the region its `-Region` gives** (D183 R2, R5): each passes
`--region <region>` in the place above, never `us-east-2` unless that is the region given, so
`ec2 describe-availability-zones --region us-east-1 --output json --filters ...` for
`network -Region us-east-1` ([network](#network)).

### Environment variables

| Variable | Read or set | Meaning |
|---|---|---|
| `AGENTSPACE_NESTED` | Read at start; set to `1` for everything the operator starts | When it is set to a non-empty value as the operator starts, `up` does not push the token. Every ssh the operator starts runs the ProxyCommand and so `up` again ([below](#every-ssh-runs-the-proxycommand)), and this keeps that nested `up` from pushing a second time. **From v1.08 the ProxyCommand's start gate allows a start when it is set and `AGENTSPACE_NO_START` is not, and reads no lease** ([A host starts only for a live lease](#a-host-starts-only-for-a-live-lease)). |
| `AGENTSPACE_NO_START` | Read by the ProxyCommand; set to `1` for the ssh of its token push | When it is set to a non-empty value as the ProxyCommand starts, nothing that ProxyCommand does starts a stopped host or waits for a `stopping` one, whatever `AGENTSPACE_NESTED` and the leases say, and it prints `agentspace: The host is not running, and this connection may not start it; no connection was opened.` and exits 1 instead ([A host starts only for a live lease](#a-host-starts-only-for-a-live-lease); D171 G2; D172 K3). A host that is `running` is still reached. It is read as `AGENTSPACE_NESTED` is, so unset and empty are the same. The ProxyCommand sets it to `1` for its token push's ssh ([What the laptop sends](#what-the-laptop-sends), step 2), and the keeper for its proof read's ssh (D171 G2; D172 K3); `up`, `sync`, `bootstrap` and `provision` never read it and never set it. |
| `AGENTSPACE_READY_INSTANCE` | Read by a nested `up`; set for, or removed from, everything the operator and the ProxyCommand start | The ID of the instance that the operator's own start and wait has found ready in this command, so that the nested `up` of each connection it makes does not wait for that instance again ([Starting a host and waiting for it](#starting-a-host-and-waiting-for-it), step 2; D171 G7; D172 K13; E1.08-T02-S02). **A nested `up`, the ProxyCommand's and the operator's, MUST read it only when `AGENTSPACE_NESTED` is set**, and an empty value is an unset one. **The operator MUST set it only for the programs it starts after that wait, and MUST remove it from the environment of every program it starts while it has found no instance ready**, an inherited value included. The ProxyCommand MUST NOT set it: it removes it from everything it starts. **Its value is an instance ID, so it MUST NOT be printed or logged.** |
| `*_POSIX_FD_STATE` | Removed at start | Windows OpenSSH gives each process it starts, the ProxyCommand included, a variable named `<GUID>_POSIX_FD_STATE`. Inherited by an ssh that the operator starts, it makes that ssh never read its stdin, so the token push never sent its input and hung (card #0026). **The operator MUST remove every variable whose name ends `_POSIX_FD_STATE`, whatever the GUID, before it starts any program.** The rewrite MAY meet this, and `AGENTSPACE_NESTED`'s row, on each program's own environment rather than its own: the environment every program it starts sees is what this row binds (architect, 2026-11-19, for E0.06-T01-S01 and S02: Rust edition 2024 makes changing a process's own environment `unsafe`). `agentspace-run` gives every crate that starts a program one function that applies both rules to it (D42). |
| `GOOS`, `GOARCH`, `CGO_ENABLED` | Set for `go build` only | The host's platform's `<os>` and `<arch>`, and `0`, while `sync` builds the localswim CLI, and removed afterwards: `linux` and `arm64` for a `linux/arm64` host, as before v0.12, and `linux` and `amd64` for a `linux/amd64` host (D94; [The platform seam](#the-platform-seam)). |
| `USERPROFILE`, `LOCALAPPDATA`, `SystemRoot` | Read | Where the laptop files and Windows programs are. `LOCALAPPDATA` is the only way the operator finds localswim's receipt ([Secrecy](#secrecy)); unset or empty, there is no receipt, so the push is skipped and no command fails ([The receipt](#the-receipt)). |
| `OneDrive`, `OneDriveConsumer`, `OneDriveCommercial` | Read by `ca` | Folders the CA MUST NOT be inside (D17). |
| `USERNAME`, `COMPUTERNAME` | Read by `ca` and `sync` | The user named in the CA's messages, and the computer named in a new CA's key comment (docs/state.md). |
| `AGENTSPACE_AWS_CMD`, `AGENTSPACE_SSH_CMD`, `AGENTSPACE_SCP_CMD`, `AGENTSPACE_TIMEZONE` | Read, each time the operator needs what it names | Name the programs the operator starts in place of the AWS CLI, `ssh` and `scp`, and the zone the token push sends in place of the laptop's. For tests only ([The test seam](#the-test-seam)). |
| `AGENTSPACE_DIAGNOSTIC` | Read by the ProxyCommand | When it is set to a non-empty value, the ProxyCommand MAY print backend detail to stderr that it otherwise withholds ([What a caller sees](#what-a-caller-sees-d1-card-0087)), and its token push drops nothing of its ssh's stderr, `The host is ready.` included ([What the laptop sends](#what-the-laptop-sends), step 2; #0167, P14, architect, 2026-11-21, for v0.08-T01). |
| `AGENTSPACE_STATE_DIR` | Read by the ProxyCommand, `provision`, `status -All`, `guard` and, from v0.12-T06, `retire`, which reads the lease state file under its lock for a live lease of its host ([retire](#retire), step 4), and from v1.05 `down -Unleased`, which reads it there in the same way and from v1.08 writes its line in `release.log` there ([down](#down)) | Moves the state folder, where the lease state file is, as it does for the lease CLI ([state.md, What moves which files](state.md#what-moves-which-files)). The ProxyCommand reads the lease state file from there to find a lease alias's lease, refusing one that is not `ready` from v0.11, and its host ([From the ProxyCommand](#from-the-proxycommand)), `provision` reads its project's leases there for its deploy step's instance type ([provision](#provision), step 4) and places the project's pending leases there ([provision](#provision), step 9), `status -All` counts each host's live leases from it ([status](#status)), and `guard` reads it to decide which hosts a live lease explains ([guard](#guard)). It moves nothing else the operator reads: the host registry, the project list, each host's folder, `guard.log` and `guard.lock` stay under `%USERPROFILE%\.agentspace`, as state.md says. |
| `AGENTSPACE_SSH_DIR` | Read by `provision`, by every command that writes a host's operator alias, and by `retire`, which removes it ([retire](#retire), step 9) | Moves the ssh folder, where a placed lease's alias file and the `Include` line are written, as it does for the lease CLI ([state.md, What moves which files](state.md#what-moves-which-files)). `provision`'s step 9 uses it as `create` does. The operator's own alias for a host is written in the ssh folder it names too ([How the operator reaches a host](#how-the-operator-reaches-a-host)). |
| `AGENTSPACE_PROXY_COMMAND` | Read by `provision` | The lease CLI's ProxyCommand override ([lease-api.md, Environment](lease-api.md#environment)): `provision`'s step 9 writes it into each placed lease's alias file as `create` would. |
| `PATH` | Read; the ProxyCommand prepends two folders | Finding `go`, the AWS CLI's fallback, and the Session Manager plugin. |

**The token MUST NOT be in any environment variable the operator sets ([Secrecy](#secrecy)).**

**A provisioning run that the EC2 driver starts does not get the lease CLI's environment** (P12,
architect, 2026-11-20, for v0.07-T01; [driver.md, Starting a provisioning
run](driver.md#starting-a-provisioning-run)). `agentspace-detach` starts it with WMI's
`Win32_Process.Create`, so it gets the logon environment, which Windows gives every process it
starts that way, with these four set exactly as this list says, and nothing else of the lease
CLI's (P12 and P15, architect, 2026-11-20, for v0.07-T01; [state.md, The provisioning run's
start](state.md#the-provisioning-runs-start)):
- **`USERPROFILE`**, the lease CLI's value, made full against the lease CLI's working folder;
- **`AGENTSPACE_STATE_DIR` and `AGENTSPACE_SSH_DIR`**, each in the run's environment if and only if
  the lease CLI had it set and not empty, made full against the lease CLI's working folder as
  [state.md, What moves which files](state.md#what-moves-which-files) makes a relative folder full;
- **`AGENTSPACE_PROXY_COMMAND`**, in the run's environment if and only if the lease CLI had it set
  and not empty, exactly as it was, since it is a command line and not a folder.

**A value of one of those three that the logon environment holds and the lease CLI did not have is
removed** (P15, architect, 2026-11-20, for v0.07-T01), so a run never takes a folder or a
ProxyCommand line that the command which started it did not use.

So **the test seam's variables (`AGENTSPACE_AWS_CMD`, `AGENTSPACE_SSH_CMD`, `AGENTSPACE_SCP_CMD`,
`AGENTSPACE_TIMEZONE`) never reach a detached provisioning run**, nor does `AGENTSPACE_DIAGNOSTIC`,
and a check reaches a run only by running `provision` itself ([The test seam](#the-test-seam),
step 8). `AGENTSPACE_NESTED` is unset in a detached run, so its `sync` step pushes as every `sync`
does.

**A guard the keeper starts is the one detached run that carries seam variables** (P4, architect,
2026-11-21, for v0.08-T01): it gets the environment a provisioning run gets, built from the user's
logon environment as `agentspace-detach` builds it, and with it every `AGENTSPACE_*_CMD` variable
the keeper itself was given, so a check's throwaway home and stand-ins reach it. `AGENTSPACE_TIMEZONE`
and `AGENTSPACE_DIAGNOSTIC` do not reach it. The list is
[keeper.md, The guard's environment](keeper.md#the-guards-environment)'s; what the guard reads of
it is [guard](#guard)'s.
**`provision` builds the EC2 driver's `Context` for its step 9 from these variables as the lease
CLI builds its own**: the state folder, the ssh folder and the ProxyCommand line, from
`AGENTSPACE_STATE_DIR`, `AGENTSPACE_SSH_DIR` and `AGENTSPACE_PROXY_COMMAND` when set, and from
`USERPROFILE` otherwise (D55, which adds `state_dir` to the `Context`). A run started by a person
reads the same variables from the person's environment.

### The test seam

**Card #0085 is carried in here, and closes [Q11](#open-questions) and [Q12](#open-questions).**
**Four environment variables let a test stand in for the programs the operator starts and for the
laptop's time zone**, so that a check can run `up`, `sync` and the ProxyCommand against a host that
is a script (D34). Without them the operator starts the AWS CLI and `ssh` by fixed paths that
exist on the laptop ([Programs it starts](#programs-it-starts)), and the push can be reached only
by a real host.

| Variable | When set and not empty, it names | Which the operator runs, or uses, in its place |
|---|---|---|
| `AGENTSPACE_AWS_CMD` | A program | The AWS CLI: every AWS call of every command, and the ProxyCommand's tunnel ([Calls by command](#calls-by-command)) |
| `AGENTSPACE_SSH_CMD` | A program | `ssh`: every ssh the operator starts, the token push's included |
| `AGENTSPACE_SCP_CMD` | A program | `scp`: every scp the operator starts, `sync`'s copies |
| `AGENTSPACE_TIMEZONE` | An IANA zone name, such as `America/New_York` | The laptop's zone, in the token push ([The time zone](#the-time-zone)) |

**What each one does:**
- **A program variable's value is one path, taken whole.** Spaces in it are part of the path: the
  operator MUST NOT split it into a program and arguments, and MUST NOT look the name up on `PATH`.
  A relative path is resolved against the operator's working folder. On Windows the path MAY be an
  executable or a `.cmd` file.
- **The operator starts that program exactly as it would the real one:** the same arguments, in
  the same order, the same standard input, output and error wiring, the same environment, and the
  same limits (the push's 20 seconds, for one). It reads the program's exit code and streams as it
  would the real one's, so the operator cannot tell a stand-in from the real program except by
  what it does. Everything else on this page, including every message and exit code, is
  unchanged.
- **The variable is read from the process's environment each time the operator is about to start
  the program**, and not before. A variable that no command reaches is never read: `ca`, help, a
  usage error and the `-Alias` refusals start no such program ([Command line](#command-line)). A
  child of the operator, the ProxyCommand among them, reads it from its own environment, which is
  the operator's.
- **Unset, empty, or only whitespace means the default**, the program of
  [Programs it starts](#programs-it-starts), as if the seam did not exist.
- **A value that names nothing runnable MUST NOT fall back to the default.** A file that does not
  exist, a folder, or a file the system cannot start, fails the command with `agentspace:
  <variable> names <value>, which cannot be run.` and exit 1, as the program is first needed. The
  one exception is the token push, which never fails a command: a push whose `ssh` cannot be
  started warns as [any other failure](#what-the-laptop-checks) does. A mistyped variable
  therefore never reaches the real AWS or a real host.
- **`AGENTSPACE_TIMEZONE`'s value is read as the push works out its zone**, and replaces the
  laptop's zone as [The time zone](#the-time-zone) says: the legacy names are mapped, and the
  check of step 3 applies. **A value that fails that check gives the empty zone**, so a test
  reaches the push's no-zone path with a value such as `not a zone`. The value is not secret, and
  nothing else reads the variable.

**The seam MUST NOT weaken secrecy ([Secrecy](#secrecy)).**
- **A stand-in gets the token only as the real `ssh` would: on the push's stdin, and nowhere
  else.** The operator MUST NOT add a flag, an argument, an environment variable, a file or a log
  that a stand-in could read the token, or the content, from, and MUST NOT make the seam's
  variables carry any part of either. A program started through the seam gets no more than the
  real one.
- **No other source MAY set the variables.** The operator reads them from the environment alone,
  never from a file. A person in normal use MUST NOT set them, as with the lease CLI's own test
  variables ([lease-api.md](lease-api.md#environment)). The lease CLI reads two of them for its own
  calls: `AGENTSPACE_SSH_CMD` from v1.08, and `AGENTSPACE_AWS_CMD` from v1.12.
- **A check that stands in for `ssh` is bound by [Secrecy](#secrecy)'s last rule**, about the
  receipt and the credential that `LOCALAPPDATA` points at.

**How a test uses it, from outside:**
1. **It builds a throwaway home** and runs the operator with `USERPROFILE` (and the state and ssh
   folders, [docs/state.md](state.md#what-moves-which-files)) set to it, `LOCALAPPDATA` set to a
   throwaway folder holding a fake localswim receipt and a fake credential written for the same
   Windows user ([The receipt](#the-receipt); [The Bot credential](#the-bot-credential) says how a
   dummy credential is written), and no real AWS sign-in reachable.
2. **It writes the host registry**, `hosts.json`, into the throwaway home, with a record and a
   made-up instance ID for each host the test needs
   ([The host registry, as the operator uses it](#the-host-registry-as-the-operator-uses-it);
   its form is [state.md's](state.md#the-host-registry)). Before v0.07 this step wrote the
   instance-ID cache, which `hosts.json` replaced (D45).
3. **It writes a stand-in `aws`** that answers the calls `up` makes
   ([Calls by command](#calls-by-command)), as the real CLI would in JSON: an instance that is
   `running`, launched more than 20 minutes ago, so that `up` does not wait
   ([Starting a host](#starting-a-host-and-waiting-for-it)). It exits 0 for each.
4. **It writes a stand-in `ssh`** that records its arguments and its stdin to a file in the
   throwaway home, prints the hash line a host would ([What the host does](#what-the-host-does)),
   and exits 0.
5. **It sets the three variables to those programs and `AGENTSPACE_TIMEZONE` to a zone**, runs
   `operator up`, and checks what it can see: the recorded arguments
   (`-o ClearAllForwardings=yes -o BatchMode=yes <alias> <remote command>`, the last one
   argument), the recorded stdin (the two lines, and no more), the stamp file in the throwaway
   home, the messages on stderr, the exit code, and that stdout is empty.
6. **It runs `sync` or the ProxyCommand the same way**, adding a stand-in `scp`, or one whose
   tunnel exits at once. `sync`'s stand-ins see the calls of [sync's table](#sync), in its order,
   and `grow`'s the one ssh of [grow](#grow); a stand-in that exits non-zero for one of them
   reaches that step's failure message.
7. **It runs a command with `-Host <project>` or `-All` the same way**, with the registry of step 2
   holding the hosts it names: the stand-ins see that host's stack name and instance ID, and the
   ssh and scp calls name that host's alias. The throwaway home also holds a throwaway CA ([state.md, The CA](state.md#the-ca)), which the operator signs its
   certificate with ([How the operator reaches a host](#how-the-operator-reaches-a-host)). **From
   v0.12 a case adds `-Platform <platform>` the same way**, with a record of that project and
   platform in the registry, and the stand-ins see that host's names
   ([A host's platform and its names](#a-hosts-platform-and-its-names)).
8. **It reaches a provisioning run by running `provision -Host <project>` itself**, with the seam
   set, never through a detached start, so the run's exit code and streams are the test's to read
   ([provision](#provision)). **A run the driver starts detached never reaches the seam**: its
   environment is the logon environment with the four variables set and removed as
   [Environment variables](#environment-variables) says (P12 and P15, architect, 2026-11-20, for
   v0.07-T01), so the seam's variables set for the lease CLI are not passed to it. **So a check of
   the lease CLI that can reach `pending` MUST set `AGENTSPACE_PROVISION_CMD` to a stand-in**
   ([How each program finds the others](#how-each-program-finds-the-others)), or the driver would
   start the installed operator against the real AWS. **A stand-in named by
   `AGENTSPACE_PROVISION_CMD` never calls `place_pending`** (P15, architect, 2026-11-20, for
   v0.07-T01), so such a check's leases stay `pending`.
9. **It reaches the guard by running `guard` itself**, with the seam set and the case's lease state
   file in the throwaway home's state folder ([guard](#guard), its seams). **A check of the keeper
   MUST set `AGENTSPACE_GUARD_CMD` to a stand-in** ([keeper.md, Starting the
   guard](keeper.md#starting-the-guard)), or the keeper would start the operator beside it against
   whatever the seam variables it was given name. Neither has a clock seam, so a case sets its
   lease and launch times relative to the real clock.

**Not covered:** `go`, `ssh-keygen`, `icacls` and `taskkill` have no variable
([Q30](#open-questions)).
- **So a test of `sync` or `deploy` inside the program's own crate MUST NOT reach the real `go` or
  `C:\Projects\localswim`** (architect, 2026-11-19, for E0.06-T03-S02): a build from Terry's
  checkout would read it. The crate gives its tests a hidden entry with the `go` finder, the
  localswim folder, the clock, the CA check and the push passed in, and no seam variable is
  added. `sync` finds `go` on `PATH` through a lookup over the process's environment, as the AWS
  CLI's fallback is found, and reads nothing else of the environment. A host registry that
  `deploy` cannot write, when it removes the record's instance ID or writes it again, fails with
  `agentspace: Cannot write <path>.`; a record with no instance ID at the removal is not an error.
  (Before v0.07 this rule named the instance-ID cache, which `hosts.json` replaced, D45.)
- **`ssh-keygen` has no variable, and `retire` alone starts it**, so a test of `retire` runs the real
  `ssh-keygen.exe`, whose `-F` and `-R` run against the throwaway home's `known_hosts` alone
  ([retire](#retire), step 9); v0.12-T06 adds no seam variable. **The operator's key and certificate
  are made inside the program**, against the throwaway CA in the throwaway home, which signs nothing
  with the real CA and reaches no host; `ca` only looks for `ssh-keygen.exe` (its step 1).

### Laptop files

**Every file here is [docs/state.md](state.md)'s**: its exact location, format and access rules.
This table says only which command reads or writes it. **The one exception is localswim's receipt
and Bot credential:** their formats are localswim's, which this page cites, and what the push
checks in them is this page's ([The receipt](#the-receipt),
[The Bot credential](#the-bot-credential)); state.md owns none of them. **The `<checkout>` rows
are the prototype's places, which the prototype's removal (E0.06-T06-S01, 2026-11-20) left as
history;** where the rewrite keeps each is
[Programs and install layout](#programs-and-install-layout) (D37).

**`<host folder>` below is a host's folder name** (D91): `<project>` for a `linux/arm64` host, as
before v0.12, and `<project>.<os>-<arch>` for a host of another platform; **`<host alias>` is a
host's operator alias and host-key name**, `agentspace-host.<project>` or
`agentspace-host.<project>.<os>-<arch>` ([A host's platform and its
names](#a-hosts-platform-and-its-names)).

| File (as today's prototype has it) | Read by | Written by | What it is |
|---|---|---|---|
| `<checkout>\.instance-id`, then `%USERPROFILE%\.agentspace\instance-id.json` (D21, D40), until v0.07 | Nothing, from v0.07 | Nothing, from v0.07 | The instance-ID cache, retired by D45: the host registry's records hold each host's instance ID. No v0.07 program reads, writes or removes the file, and nothing migrates from it; a person MAY delete it |
| `%USERPROFILE%\.agentspace\hosts.json`, and its lock `hosts.lock` beside it | Every command but `ca`, `guard` without its lock; the ProxyCommand | `deploy`, `provision`, which alone of the operator's commands write a record's `instance_type` (D67, D71); any command that finds a record's instance ID missing, and the ProxyCommand's `up`, which writes that member alone (P13, architect, 2026-11-20, for v0.07-T01); from v0.12-T06 `retire`, which removes a record's `instance_type` and then the record (D104; [retire](#retire), steps 5 and 10); the EC2 driver ([driver.md](driver.md)) | The host registry: one record per host, with its project, from v0.12 its platform, stack, state, instance ID, instance type and last attempt (D45, D67, D91; [state.md, The host registry](state.md#the-host-registry); [below](#the-host-registry-as-the-operator-uses-it)) |
| `%USERPROFILE%\.agentspace\projects.json` | `provision` (and the EC2 driver); from v1.10 `github-token`, for the project's `repository` | Never; from v1.13 `agentspace project create` adds a project ([lease-api.md](lease-api.md#agentspace-project-create), D191 P1), and agentspace's keeper changes an entry on Terry's word (D54, D181 G3) | The project list: the projects that MAY have a host made, from v0.12 on which platforms (D91), and from v1.10 each project's GitHub repository ([state.md, The project list](state.md#the-project-list)) |
| `%USERPROFILE%\.agentspace\github\<project>.json`, its folder and its temporary file | `agentspace-state`'s `github_token`, through which the token push reads it (D181 G5, D182 L4) | `github-token`, which makes the folder owner-only when it is missing; removed by `github-token -Remove` alone | A project's GitHub token, encrypted with DPAPI for the Windows user alone, owner-only, and the time it was stored (D181 G4; [state.md, A project's GitHub token](state.md#a-projects-github-token)) |
| `%USERPROFILE%\.agentspace\regions.json`, and its temporary file | From v1.11 `region` and `network`; from v1.11 a stack deploy that creates a host, for the current region and its network (D183 R1, R2) | From v1.11 `region -Set`, which writes `current` alone, and `network`, which adds its region's network; `scripts/set-v111-us-east-2-zones.ps1`, once, for `us-east-2`'s network made before v1.11 (D184 L4) | The regions file: the current region, the one a new host is made in, and each region's network, its VPC and one subnet per zone, never printed (D183 R1, R3; [state.md, The regions file](state.md#the-regions-file)) |
| `%USERPROFILE%\.agentspace\localswim-pushed.sha256` and `localswim-pushed.json` | Nothing, from v1.0-T05 | Nothing, from v1.0-T05 | v0.06's root push stamp, no host's: no program reads or writes either, and one left behind stays as it is (D128; [The stamp](#the-stamp)) |
| `%USERPROFILE%\.agentspace\hosts\<host folder>\localswim-pushed.json` | `up` | `up`, `sync`; removed by `retire` | A host's push stamp, every host's (D50, D128; [state.md, A host's folder](state.md#a-hosts-folder)) |
| `%USERPROFILE%\.agentspace\hosts\<host folder>\id_ed25519`, its `.pub`, and `id_ed25519-cert.pub` | The ssh client, through the host's operator alias | Every command given `-Host`, or `-All`, but `retire` ([How the operator reaches a host](#how-the-operator-reaches-a-host)); removed by `retire` ([retire](#retire), step 9) | The operator's own key for that host, and its one-hour certificate (D47; [state.md, A host's folder](state.md#a-hosts-folder)). Whether the key's folder holds the public half as `id_ed25519.pub` is state.md's |
| `%USERPROFILE%\.agentspace\hosts\<host folder>\provision.log`, `provision.lock` | People and checks; `provision`; from v0.09 `deploy`, which holds the lock for its life as a run does, creating the lock and its folder when missing (architect, 2026-11-23, for v0.09-T01, pin P34); from v0.12-T06 `retire`, which holds the lock for its life in the same way ([retire](#retire), step 3); the driver and `guard`, which try the lock, `guard` without creating it or its folder; from v1.2 `up` and the ProxyCommand's `up`, which try it as `guard` does, without creating it or its folder, before they start a stopped host, and hold nothing ([up](#up), step 1a; D138, O1; #0342) | `provision` alone, which opens the log itself and writes every line of it, its own lines alone (architect, 2026-11-21, for v0.07-T03); the driver makes the host's folder before a start, and never opens the log (P14, architect, 2026-11-20, for v0.07-T01); `retire` removes the log, then releases the lock and removes its file, then the folder when it is empty ([retire](#retire), steps 9 and 11; architect, 2026-11-28, for v0.12-T06, pin P17) | The provisioning run's log and its lock, held for the run's life ([provision](#provision); [state.md, A host's folder](state.md#a-hosts-folder)) |
| `%USERPROFILE%\.agentspace\guard.log` | People | `guard` alone, a line at a time; created at its first line | The guard's log: one line per host per stop, unexplained host or failure, and one per failure of the run itself ([guard](#guard); [state.md, The guard's log](state.md#the-guards-log)) |
| `<state folder>\release.log` | People | From v1.08 `down -Unleased` alone of the operator's commands, one line as it ends, through the EC2 driver's writer; created at its first line, but never its folder ([down](#down)). The lease CLI's `release` writes its own lines there | The release log: how each release ended its connections and, from v1.08, how each stop that `down -Unleased` was asked for ended ([state.md, The release log](state.md#the-release-log)) |
| `%USERPROFILE%\.agentspace\guard.lock` | The keeper, which tries it before it starts a guard (P3, architect, 2026-11-21, for v0.08-T01) | `guard`, which holds it for its run's life; created if missing, never deleted | The guard's lock ([guard](#guard); [state.md, The guard's lock](state.md#the-guards-lock)) |
| `%USERPROFILE%\.agentspace\start.log` | People | The ProxyCommand, and `up`, `sync`, `deploy` (in its `sync` step), `bootstrap` and `provision`, one line right before each `ec2 start-instances` they ask for, created at the first line; never read by a program (D171 G3, D172 K12; E1.08-T02-S01) | The start log: the time, the host's name, the program, the kind of alias, whether the call was nested, and the image names of the processes above the program. A line that cannot be written is dropped, and the start goes on ([state.md, The start log](state.md#the-start-log)) |
| `<ssh folder>\agentspace.d\<host alias>` | The ssh client | Every command given `-Host`, or `-All`, but `retire`, which removes it ([retire](#retire), step 9) | The host's operator alias ([state.md, A host's operator alias](state.md#a-hosts-operator-alias)) |
| `%USERPROFILE%\.agentspace\known_hosts`, and `known_hosts.old` beside it | The ssh client, through a host alias; `retire`'s `ssh-keygen -F` | The ssh client, never the operator (D47), but for the lines of a host `retire` removes, through `ssh-keygen -R`, which leaves `known_hosts.old` and which `retire` then removes (D104; architect, 2026-11-28, for v0.12-T06, pins P6 and P18) | The host keys of every host, each under its `<host alias>` ([state.md, Agentspace's host keys](state.md#agentspaces-host-keys)) |
| `%USERPROFILE%\.agentspace\ca\agentspace_ca` | `ca`, `sync`; `deploy` and every command that signs the operator's certificate | `ca`, once | The CA's private key (D17), one for every host (D50) |
| `%USERPROFILE%\.agentspace\ca\agentspace_ca.pub` | `ca`, `sync`; `deploy`, when it creates a host's stack | `ca`, once | The CA's public key, which `sync` sends to every host, and `deploy -Host` passes as `CaPublicKey` to every stack it creates |
| `%USERPROFILE%\.ssh\id_ed25519.pub` | `deploy` | Never | The user's own public key, passed as `SshPublicKey` to a host's stack when it is created ([deploy](#deploy), step 1) |
| `%USERPROFILE%\.ssh\config` | The ssh client, for the user's own entries and, through the `Include` line, agentspace's aliases | Never, but for agentspace's `Include` line, which every command that writes a host's operator alias, and `provision`'s `place_pending`, add when it is missing, as `create` does ([state.md, The `Include` line](state.md#the-include-line)) | [The `agentspace` SSH entry](#the-agentspace-ssh-entry) |
| `<state folder>\leases.json`, and its lock `leases.lock` beside it | The ProxyCommand, without the lock, to find a lease alias's lease, refusing one that is not `ready` from v0.11, and its host ([From the ProxyCommand](#from-the-proxycommand)); `status -All` and `guard`, without the lock, for each project's live leases ([status](#status); [guard](#guard)); from v0.12-T06 `retire`, under the lock, which it releases before any call to AWS, for a live lease of its host's project on its platform ([retire](#retire), step 4); from v1.05 `down -Unleased`, under the lock, which it releases before any call to AWS, for the same ([down](#down)); `provision`'s deploy step, under the lock, which it takes and releases before any call to AWS, for the instance type its project's leases need ([provision](#provision), step 4; architect, 2026-11-23, for v0.09-T01, pin P26); `provision`'s `place_pending`, under the lock | `provision`'s `place_pending`, which writes a placed lease's record `ready`, and from v0.09 a `pending` lease the host does not meet `unsatisfiable` when a live `ready` lease holds the host (pin P1), one lease per hold of the lock ([provision](#provision), step 9) | The lease state file ([state.md, The lease state file](state.md#the-lease-state-file)), which the lease CLI owns |
| `%USERPROFILE%\.agentspace\leases\<id>\` and the key and certificate in it | The ssh client, through a lease alias | `provision`'s `place_pending`, for each lease it places, after removing a killed placement's leftovers | A placed lease's folder ([state.md, The lease folder](state.md#the-lease-folder)) |
| `<ssh folder>\agentspace.d\<alias>`, a lease's alias file | The ssh client | `provision`'s `place_pending`, for each lease it places; never the operator's own commands | A placed lease's alias ([state.md, The alias file](state.md#the-alias-file); [state.md, A lease alias for a host](state.md#a-lease-alias-for-a-host)) |
| `%USERPROFILE%\.claude\CLAUDE.md` | `sync` | Never | The user's global instructions for Claude Code, copied to each host |
| `<checkout>\infra\local.parameters` today; `%USERPROFILE%\.agentspace\stack-parameters.json` as D37 and D40 require | `deploy` | Never | The account-specific stack parameters, which are not committed. Only `SubnetId` and `VpcId` go to a new host's stack, and none to an existing host's. Its `InstanceType`, if it names one, is passed to no stack and used for nothing from v0.09, and is left in the file (D67, D71; [deploy](#deploy), step 2) |
| `%USERPROFILE%\.agentspace\operator\<hex>\` | `deploy`, `sync`, `provision`, from v1.11 `network`, and the programs they start on what is there | Each of those commands, its own folder, removed as it ends; a folder there older than 24 hours is removed by the next such command | The files a command sends: the template, `box\system` and the localswim build, and from v1.11 `network`'s template, `agentspace-network.yaml` ([What the prototype took from its checkout](#what-the-prototype-took-from-its-checkout); P13, architect, 2026-11-20, for v0.07-T01) |
| `<checkout>\infra\agentspace.yaml` | `deploy` | Never | The stack's template ([The stack](#the-stack)) |
| `infra\agentspace-network.yaml`, from v1.11, carried inside the operator | `network` | Never | The network stack's template: one VPC, an internet gateway and up to six public subnets, one per zone ([network](#network); D183 R5) |
| `<checkout>\box\system\` | `sync` | Never | A Linux host's system files, sent whole |
| `<checkout>\.build\localswim-linux-arm64` | `sync` | `sync` | The localswim CLI built for a `linux/arm64` host |
| `C:\Projects\localswim` | `sync` | Never | The localswim checkout the CLI is built from |
| `%LOCALAPPDATA%\localswim-v2\service.json` | `up` and `sync`, each time they consider a push | Never | The localswim service's receipt: the service's base URL and its credential folder. Its format is localswim's, and what the push checks in it is [The receipt](#the-receipt)'s |
| `bot.json` in the folder the receipt names | `up` and `sync`, after the receipt | Never | The localswim Bot credential, which holds the Bot token protected with DPAPI. Its format is localswim's, and what the push checks in it is [The Bot credential](#the-bot-credential)'s |

**The token is never in any of the operator's own files** ([Secrecy](#secrecy)), and from v1.10 a
project's GitHub token is in none but its encrypted file ([github-token](#github-token)).

**The instance-ID cache was retired by D45.** Until v0.07 the instance ID was cached alone in
`%USERPROFILE%\.agentspace\instance-id.json` (D21, D40, which settled [Q7](#open-questions)). From
v0.07 each host's instance ID is a member of its record in the host registry, read from and written
to it as [The host registry, as the operator uses it](#the-host-registry-as-the-operator-uses-it)
says, which also gives every message that the cache's rules gave. The cache's rules of v0.06 that
still bind, now of a record's instance ID: it is only a cache of the stack's `InstanceId` output,
read from the stack again when it is missing; a stack with no `InstanceId` output fails the command
and writes no instance ID ([Q24](#open-questions)); and an instance ID that cannot be written fails
with `agentspace: Cannot write <path>.`

### The `agentspace` SSH entry

**From v1.0-T05 no program uses the user's `agentspace` entry** (D128): every host is reached over
its own operator alias, swimcoach's over `agentspace-host.swimcoach`, and a person reaches a
project's host over its stable alias, `agentspace-project.swimcoach` for swimcoach (D118). An
`agentspace` entry the user wrote, and its `known_hosts` line, stay the user's: agentspace never
reads, writes or removes either, and the user MAY remove both (D128). Every host is reached through
an alias agentspace writes itself, `agentspace-host.<project>`, or from v0.12
`agentspace-host.<project>.<os>-<arch>` for a host not on `linux/arm64` (D91)
([How the operator reaches a host](#how-the-operator-reaches-a-host)), so a new host needs no
change to the user's configuration and never uses the user's own key (D47). What the operator
needs from a host and its alias, beyond that section's bytes, is this:

- **The login user MUST be able to run `sudo` without a password or a terminal**, because `sync`
  and `grow` run commands as root over a non-interactive ssh, and the push's zone step MUST NOT
  prompt. That is a property of a Linux host.
- **The alias sets keepalives** (`ServerAliveInterval 30`, `ServerAliveCountMax 4` today, as a
  lease's alias file does; [state.md, A host's operator alias](state.md#a-hosts-operator-alias)).

A lease alias is the lease CLI's ([state.md, The alias file](state.md#the-alias-file);
[lease-api.md](lease-api.md#the-credential)), and runs the same ProxyCommand with the alias after
it. A lease alias checks its host's key under
the host's host-key name, `agentspace-host.<project>`, or `agentspace-host.<project>.<os>-<arch>`
for a host not on `linux/arm64`, in agentspace's own known-hosts file, while the lease alias's
own name stays `agentspace-<project>-<first 8 hex digits of its ID>` on every platform
(architect, 2026-11-26, for v0.12-T01, pin P7; [state.md, A lease alias for a host](state.md#a-lease-alias-for-a-host)).

### Every ssh runs the ProxyCommand

**Every ssh and scp the operator starts goes through a host alias, and so runs the ProxyCommand,
which runs `up` again.** That alias is the host's own:
`agentspace-host.<project>`, or `agentspace-host.<project>.<os>-<arch>` off `linux/arm64` (D91),
whose ProxyCommand line names that alias, so the
nested `up` acts on the same host ([From the ProxyCommand](#from-the-proxycommand)). That nested
`up` is a full `up` but for the push: it reads the instance state, starts the host if needed and
waits. **From v1.08 it does not wait again for the instance its command has already found ready**
(`AGENTSPACE_READY_INSTANCE`, [Environment variables](#environment-variables); D171 G7; D172 K13):
while that instance is `running`, it makes the one `ec2 describe-instances` that reads the state,
or two while a run holds the host's `provision.lock` ([up](#up), step 1a), and no Session Manager
call before the tunnel. It goes in full, as before, for a connection made before the command's own
wait, and for the read-back of an install's warnings ([Starting a host and waiting for
it](#starting-a-host-and-waiting-for-it), step 2). **It starts the host with no lease read**, since `AGENTSPACE_NESTED` is set for it, and the
connection belongs to a command a person or a provisioning run asked for ([A host starts only for a
live lease](#a-host-starts-only-for-a-live-lease)). **It runs inside a ProxyCommand, so it prints the
caller's lines, not a person's** ([What a caller sees](#what-a-caller-sees-d1-card-0087)): its last
is `The host is ready.`, never `Ready: <id>`. So a `sync` prints one `The host is ready.` line per
ssh or scp it starts, to stderr, and each one costs a Session Manager session. **The token push of
a ProxyCommand connection is the exception** (#0167): its ssh's stderr reaches the connection
through a filter that drops its nested ProxyCommand's `The host is ready.`, so a connection prints
that line once, its own, whether or not it pushes, unless `AGENTSPACE_DIAGNOSTIC` is set
([What the laptop sends](#what-the-laptop-sends), step 2; P14, architect, 2026-11-21, for
v0.08-T01).

- **Every ssh and scp the operator starts MUST pass `-o ClearAllForwardings=yes`**, so it never
  takes the board's forwarded ports from a person's interactive session (D12). Those ports are the
  board's, and only one session can hold each.
- **The nested `up` MUST NOT push the token** (`AGENTSPACE_NESTED`,
  [Environment variables](#environment-variables)).

## Programs and install layout

**The rewrite is seven files on the laptop, installed together in one folder: six programs and a
wrapper for POSIX shells.** Each program finds the others, and everything the prototype took from
its checkout, without a checkout of the repository. This section owns their file names, the
install folder, how each program finds the others and those files, the argument style, and how
the prototype's entry points behaved until v0.06 (#0055) retired them (a record now: see [the
status of that part](#until-v006-retires-the-prototypes-entry-points)). Its rules are D37's, which
settles [Q10](#open-questions) here, and keeper.md's [Q3, Q8 and Q10](keeper.md#open-questions).

### The programs

| File | Role | Its spec | Kind | Conformance variable |
|---|---|---|---|---|
| `agentspace.exe` | The lease CLI, run as `agentspace` | [lease-api.md](lease-api.md) | Console program | `AGENTSPACE_CMD` |
| `agentspace` | The lease CLI's wrapper for Git Bash and other POSIX shells: it runs `agentspace.exe` from its own folder with its arguments unchanged and MSYS path conversion off, as [lease-api.md, The program](lease-api.md#the-program) allows | lease-api.md | POSIX `sh` script, no extension, with LF line ends and `#!/bin/sh` as its first line, which is what makes Git Bash run a file with no extension | None |
| `agentspace-operator.exe` | The operator: `deploy`, `up`, `sync`, `bootstrap`, `provision`, `ca`, `down`, `status`, `grow`, `guard`, `retire`, `github-token` and, from v1.11, `region` and `network` | [Command line](#command-line) | Console program | `AGENTSPACE_OPERATOR_CMD` |
| `agentspace-ssh-proxy.exe` | The ProxyCommand | [The ProxyCommand](#the-proxycommand) | Console program | `AGENTSPACE_SSH_PROXY_CMD` |
| `agentspace-keeper.exe` | The keeper | [keeper.md, Command line](keeper.md#command-line) | Console program | `AGENTSPACE_KEEPER_CMD` |
| `agentspace-keeper-task.exe` | The keeper task's launcher, which the logon task runs | [keeper.md, The task's launcher](keeper.md#the-tasks-launcher) | Windows program, with no console | None |
| `agentspace-keeper-install.exe` | The keeper task's installer | [keeper.md, The installer](keeper.md#the-installer) | Console program | None |

- **These names are fixed.** One program finds another by its file name, and a person runs one by
  its command name, which is the file name without `.exe`: `agentspace`, `agentspace-operator`,
  `agentspace-keeper`, `agentspace-keeper-install`.
- **Help, usage lines and a program's own messages print its command name**, whatever path or
  wrapper started it: the operator's help says `Usage: agentspace-operator ...`
  ([Commands](#commands)), and the keeper's and the installer's usage errors start
  `agentspace-keeper: ` and `agentspace-keeper-install: `. **The ProxyCommand is the exception:** it
  is never typed, only named by path in a ProxyCommand line, so its one message that names itself
  prints its file name, `agentspace-ssh-proxy.exe` ([The ProxyCommand](#the-proxycommand), step 1).
  The prototype's programs print their own names (`agentspace.ps1`, `ssh-proxy.cmd`,
  `board-holder.ps1`, `install-board-holder.ps1`), so **a check MUST NOT depend on which name is
  printed**, only on the rest of the text.
- **Only the lease CLI and the operator have help** ([lease-api.md](lease-api.md); [The top
  level](#the-top-level)). The keeper and the keeper's installer have none: `-h`, `--help` and
  `-?` are unknown arguments to them, and so usage errors with exit 2
  ([keeper.md, Usage errors](keeper.md#usage-errors); [keeper.md, The installer](keeper.md#the-installer)).
  The task's launcher passes every argument on to the keeper, so it exits with the keeper's
  usage error, 2. The ProxyCommand takes its one argument as the alias, so `-h` is an alias, which
  `up`'s check refuses because it starts with `-`, and the ProxyCommand exits 1
  ([The ProxyCommand](#the-proxycommand), steps 3 and 4).
- **A build MAY make several of these one binary**, which selects its role by its own file name, so
  long as each file runs its role with the command line its spec gives. `agentspace-keeper-task.exe`
  cannot share a binary with a console program, since a program's kind is fixed when it is built.
- **For a conformance run against an install or a build's output folder**, each conformance
  variable names the program in that folder by full path. Each role is its own file, so the four
  command lines never collide in one program, and no wrapper per role is needed
  ([conformance.md, Naming the program under test](conformance.md#naming-the-program-under-test)).
- **The programs are native Windows programs, written in Rust (D28).** The `agentspace` wrapper is
  a few lines of `sh`, for the same reason a host's files stay shell: it configures the shell that
  runs it.

### The install folder

- **An install puts every file it ships in one folder, `%USERPROFILE%\.agentspace\bin`.** Wherever a
  path into it is stored (a lease's alias file, the keeper's task), `USERPROFILE`'s value is written
  out. This page and keeper.md write the folder `<install>`.
- **The install folder MUST NOT be under `%LOCALAPPDATA%` or `%APPDATA%` (D21).** An install made
  by an agent inside the Claude app would land there in the app's package cache, where an ssh
  started outside the app, and Task Scheduler, would never find the programs. It also MUST NOT need
  administrator rights, so an install is never run elevated, as `ca` never is (D17, [ca](#ca)).
- **`AGENTSPACE_STATE_DIR` does not move it**, and no program finds it through a variable: each
  finds the others by its own folder ([below](#how-each-program-finds-the-others)). Only the keeper's
  installer compares its own folder with `<install>` ([keeper.md](keeper.md#the-installer)).
- **An install is a copy, and no agentspace program makes it** (D37). A person, or an agent at the
  person's request, copies the files of one release from one build's output folder (the folder a
  build of the repository writes these files to, under these names) into `<install>`, creating
  `<install>` if it is missing. The keeper's installer only registers the task.
- **An install is whole:** it copies every file its release ships, all from that one build, so
  that the programs in `<install>` were built from one version of the repository. v0.05's are
  `agentspace.exe`, the `agentspace` wrapper and the forwarder `agentspace-ssh-proxy.cmd`, and
  v0.06's are the seven files, with the forwarder kept as
  [Until v0.06 retires the prototype's entry points](#until-v006-retires-the-prototypes-entry-points)
  says. An install whose copy fails part way SHOULD be run again before any program in the folder
  is used, since its programs then come from two builds.
- **An install MUST NOT stop a running program to replace its file.** Windows refuses to overwrite
  or delete the file of a running program but lets it be renamed, and the ProxyCommand runs for as
  long as any connection through it is open, the keeper's holder's included. So an install SHOULD
  rename such a file aside in the install folder, as `<file>.old-<32 lowercase hex digits>`, copy
  the new one in, and remove each `.old-` file it can on a later install. A running program keeps
  its old code until it is started again; for the keeper, that is
  [keeper.md, Stopping and starting the keeper](keeper.md#stopping-and-starting-the-keeper).
- **An install SHOULD NOT replace `agentspace-keeper.exe` while a keeper runs, and SHOULD stop the
  keeper first.** A keeper whose holder's launcher is its own program starts that launcher by its
  own file's path ([below](#how-each-program-finds-the-others)), which after a rename aside holds
  the new build, so a start would pair a keeper and a launcher of two builds.
- **The install folder SHOULD be on the user's `PATH`**, so that `agentspace` runs `agentspace.exe`
  from cmd and PowerShell, and the `agentspace` wrapper from Git Bash, which looks for the file with
  no extension before `agentspace.exe` (seen with Git Bash on the laptop, 2026-11-18). Changing the
  user's `PATH` is persistent configuration on Terry's laptop, and MUST be done only with his yes,
  as the keeper's task is (D30).
- **An install writes no state, registers no task and changes no SSH entry.** The task is the
  installer's ([keeper.md, The installed task](keeper.md#the-installed-task)), and the user's own
  SSH entries are the user's ([The `agentspace` SSH entry](#the-agentspace-ssh-entry)).
- **A build's output folder holds the same files under the same names**, so the programs run from
  it as from an install, and a check MAY name them there. A lease that a CLI in a build's folder
  creates names that folder in its alias file ([state.md, The alias file](state.md#the-alias-file)),
  which a cleanup can remove, so real leases SHOULD be created by the installed CLI. So does a
  lease that a CLI run from a git worktree creates. Once that folder is gone, every connection
  through the lease's alias fails, since ssh cannot start its ProxyCommand, until the lease is
  released: nothing rewrites an alias file, `renew` included.

### How each program finds the others

**Every program finds another agentspace program in the folder its own executable runs from, by
the file name in [the table](#the-programs), and never through `PATH`, the working folder, an
environment variable or a checkout.** This is D8's rule for the ProxyCommand, applied to every
program (D37). **The exceptions are the program the EC2 driver starts for a provisioning run, the program the
keeper starts for a guard run, which `AGENTSPACE_GUARD_CMD` names when it is set** (D63;
[keeper.md, Starting the guard](keeper.md#starting-the-guard)), **and, from #0297, the programs
the keeper starts for the idle backstop's check, which `AGENTSPACE_IDLE_OPERATOR_CMD`,
`AGENTSPACE_IDLE_LEASE_CMD` and `AGENTSPACE_IDLE_SSH_CMD` name when each is set and not empty**
(D130, pin P7; [keeper.md, Its programs](keeper.md#its-programs)). Those three are the keeper's
own variables, like `AGENTSPACE_GUARD_CMD`: read by no other program as a program to start, a
relative value made full against the keeper's working folder, and never
`AGENTSPACE_OPERATOR_CMD`, which names the operator under test. The backstop's ssh is not a
sibling: without its seam it is the keeper's `-SshExe`, as a holder's is. For the first
(P12, architect, 2026-11-20, for v0.07-T01; D55): when `AGENTSPACE_PROVISION_CMD` is set and not
empty, the lease CLI starts the program it names in place of `agentspace-operator.exe` beside it, a
relative value made full against the lease CLI's working folder before the detached start. It is
the lease CLI's own documented variable ([lease-api.md, Environment](lease-api.md#environment)),
like `AGENTSPACE_PROXY_COMMAND`, and not a conformance naming variable, so
`AGENTSPACE_OPERATOR_CMD`, which names the operator under test, never names the run's program.

| Program | Finds | For |
|---|---|---|
| `agentspace.exe` | `agentspace-ssh-proxy.exe`; when that file is not there, `agentspace-ssh-proxy.cmd`, v0.05's forwarder ([below](#until-v006-retires-the-prototypes-entry-points)) | The default ProxyCommand line ([state.md, The alias file](state.md#the-alias-file)) |
| `agentspace` (the wrapper) | `agentspace.exe` | Running the lease CLI |
| `agentspace.exe`, as the EC2 driver | `agentspace-operator.exe`, or the program `AGENTSPACE_PROVISION_CMD` names (the exception above) | Starting a provisioning run, `provision -Host <project>`, with `-Platform <platform>` after it for a host not on `linux/arm64` (architect, 2026-11-26, for v0.12-T01, pin P30), detached (D48; [driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run); the driver's `Context` carries the program, D55) |
| `agentspace-operator.exe` | `agentspace-ssh-proxy.exe` | The ProxyCommand line of a host's operator alias ([How the operator reaches a host](#how-the-operator-reaches-a-host)). Only the `.exe` is looked for: v0.06's forwarder exists for lines already written, and no new line names it |
| `agentspace-operator.exe`, in `provision`'s `place_pending` | `agentspace-ssh-proxy.exe`; when that file is not there, `agentspace-ssh-proxy.cmd`, exactly as `agentspace.exe` finds it, beside the running program's own executable | The default ProxyCommand line of each lease alias `place_pending` writes ([provision](#provision), step 9; P15, architect, 2026-11-20, for v0.07-T01; [state.md, The alias file](state.md#the-alias-file), D8). **When neither is there, placement fails for that lease, which stays `pending`.** `AGENTSPACE_PROXY_COMMAND`, when the run has it, replaces the whole line, and nothing is looked for |
| `agentspace-ssh-proxy.exe` | `agentspace-operator.exe`, when it runs `up` as a separate program. It MAY instead run `up` in its own process, with the same result | [The ProxyCommand](#the-proxycommand), step 3 |
| `agentspace-keeper.exe` | Its own file, when the holder's launcher is the keeper's own program again | [keeper.md, Starting a holder](keeper.md#starting-a-holder) |
| `agentspace-keeper.exe` | `agentspace-operator.exe`, or the program `AGENTSPACE_GUARD_CMD` names, the keeper's own variable (D63) | Starting a guard run, `guard`, detached ([keeper.md, Starting the guard](keeper.md#starting-the-guard)) |
| `agentspace-keeper.exe`, in the idle backstop's check | `agentspace-operator.exe`, or the program `AGENTSPACE_IDLE_OPERATOR_CMD` names, the keeper's own variable (D130, pin P7) | Running `status -All`, `status -Host <project> -Quiet` and `down -All -Quiet`, each synchronously, bounded and read by the keeper ([keeper.md, Its programs](keeper.md#its-programs)) |
| `agentspace-keeper.exe`, in the idle backstop's check | `agentspace.exe`, or the program `AGENTSPACE_IDLE_LEASE_CMD` names, the keeper's own variable (D130, pin P7) | Running `lease release <id>` for each live lease, synchronously and bounded ([keeper.md, Its programs](keeper.md#its-programs)) |
| `agentspace-keeper.exe`, in the idle backstop's check | No sibling: the keeper's `-SshExe`, or the program `AGENTSPACE_IDLE_SSH_CMD` names, the keeper's own variable (D130, pin P7) | Reading a running `linux/arm64` host's proof of life through its operator alias, `agentspace-host.<project>`, synchronously and bounded ([keeper.md, A running host's read](keeper.md#a-running-hosts-read)) |
| `agentspace-keeper-task.exe` | `agentspace-keeper.exe` | Running the keeper ([keeper.md](keeper.md#the-tasks-launcher)) |
| `agentspace-keeper-install.exe` | `agentspace-keeper.exe` and `agentspace-keeper-task.exe` | Checking both exist, and naming the launcher in the task by full path ([keeper.md](keeper.md#the-installer)) |

- **A program's own executable is the file the operating system started, as a full path.** A
  program MUST NOT take it from its first argument, which the process that started it chooses.
- **A program that does not find a sibling it needs fails the step that needs it**, with its own
  form of failure message, saying in agentspace's words which program is missing. The lease CLI's
  case is [state.md, The alias file](state.md#the-alias-file)'s.

### What the prototype took from its checkout

**Status (E0.06-T06-S01, 2026-11-20): the prototype was removed from the repository, so the
prototype's column below is history, kept for what each row says the rewrite replaced.** The
rewrite's column binds, as it did before.

**Wherever this page names a path under `<checkout>`, it is the prototype's, and the rewrite uses
the place this table gives** (D37; [Laptop files](#laptop-files), [deploy](#deploy), [sync](#sync),
[ca](#ca), [The AWS side](#the-aws-side)). The files' formats are [docs/state.md](state.md)'s, at
[Files in the checkout](state.md#files-in-the-checkout).

| The prototype's | Used by | The rewrite's |
|---|---|---|
| `<checkout>\infra\agentspace.yaml`, the stack's template | `deploy` | Carried inside the operator program, built from the repository's `infra\agentspace.yaml`. `deploy` writes it to `%USERPROFILE%\.agentspace\operator\<hex>\agentspace.yaml`, in its own folder ([below](#the-operators-folder-one-per-command)), just before the call that reads it, and names that file to the AWS CLI |
| None: new in v1.11, `infra\agentspace-network.yaml`, the network stack's template | `network` | Carried inside the operator program, built from the repository's `infra\agentspace-network.yaml`, and written to `%USERPROFILE%\.agentspace\operator\<hex>\agentspace-network.yaml` as `deploy`'s template is ([network](#network), step 4) |
| `<checkout>\box\system\`, a Linux host's system files | `sync` | Carried inside the operator program, built from the repository's `box\system`. `sync` writes them to `%USERPROFILE%\.agentspace\operator\<hex>\system\`, in its own folder ([below](#the-operators-folder-one-per-command)), just before the copy, and copies that folder |
| `<checkout>\schemas\state\leases.state.schema.json` and the keeper's state schemas | The lease CLI and the keeper, to check the state files they read and write | Carried inside each program that checks a file against them |
| `<checkout>\infra\local.parameters`, `KEY=VALUE` lines | `deploy` | `%USERPROFILE%\.agentspace\stack-parameters.json`, JSON written by a person (D40) |
| `<checkout>\.build\localswim-linux-arm64` | `sync` | `%USERPROFILE%\.agentspace\operator\<hex>\localswim-<os>-<arch>`, in its own folder ([below](#the-operators-folder-one-per-command)), one build per platform present among the hosts the command syncs, so `localswim-linux-arm64` for a `linux/arm64` host as before v0.12 (architect, 2026-11-26, for v0.12-T01, pin P40) |
| `<checkout>\.instance-id` | Every command but `ca`; the ProxyCommand | `%USERPROFILE%\.agentspace\instance-id.json` (D21, D40) in v0.06; from v0.07, a member of each host's record in `%USERPROFILE%\.agentspace\hosts.json` (D45) |
| A person's run of the checkout's `box\bootstrap.sh` over `ssh agentspace-project.<project>` | No operator command | Carried inside the operator program, built from the repository's `box\bootstrap.sh`, and sent to the host on an ssh's stdin by `bootstrap` (D46); it is never written to a file on the laptop |
| `%USERPROFILE%\.agentspace\localswim-pushed.sha256`, not in the checkout | `up`, `sync` | `%USERPROFILE%\.agentspace\hosts\<host folder>\localswim-pushed.json`, one per host (D40, D50, D128) |
| `<checkout>`, the folder the CA MUST NOT be inside | `ca`, step 2 | Any git working tree: `ca` fails when the CA's folder, or any folder above it, holds an entry named `.git`, a folder or the file a git worktree has (D37). `<folder>` in that step's message is the working tree's folder. So a home folder that is itself a git working tree, as a repository of the user's own settings files makes it, refuses every CA under it |
| `<checkout>\scripts\ssh-proxy.cmd`, beside the CLI's code | The lease CLI's default ProxyCommand line | `agentspace-ssh-proxy.exe`, beside `agentspace.exe` (D8) |
| `<checkout>`, the task's working folder | The keeper's task | `%USERPROFILE%` ([keeper.md, The task's fields](keeper.md#the-tasks-fields)) |
| `<checkout>`, the main checkout the installer runs from | The keeper's installer | The install folder ([keeper.md, The installer](keeper.md#the-installer)) |

- **The templates, `box\system` and `box\bootstrap.sh` the operator carries MUST be the
  repository's own files, embedded as they are at build time, and MUST NOT be re-authored from
  this page** (D37's addendum, FA-11, D46). They are maintained YAML and shell, not the prototype
  (D28). What the operator builds and sends to a host at run time, every remote command line
  included, is the rewrite's own, written from the steps on this page (D34).
- **Each of `agentspace-platforms` and `agentspace-windows` embeds exactly the files a list in its
  crate names** (D138, B1): `crates/agentspace-platforms/box_system.files` for `box\system` and
  `crates/agentspace-windows/box_windows.files` for `box\windows`. A file under the folder that
  the list does not name MUST NOT be embedded, and the build gives one `cargo:warning` naming it,
  so a cache a tool left, such as a `__pycache__`, never ships through `sync` (#0343). A listed file
  that is missing MUST fail the build. A file added to either folder MUST be added to its list in
  the same change. A list line starting `!` names a tracked file that is deliberately not embedded
  and is not warned about: `box_windows.files` names each tracked file of `box\windows\tests` so,
  since `sync` does not carry the tests. Nothing else is left out of the warning, no folder, no
  pattern and no name in code, so a file planted in `tests` that the list does not name is
  warned about and not embedded. A `!` file that is missing fails the build as a listed one does.
  **`agentspace-sync`'s tests compare against the embedded set, the list's files** (D138, B1): a
  stray file under `box` fails none of them, and the build warns about it.
- **A file the operator writes under `%USERPROFILE%\.agentspace\operator` that cannot be written
  fails the command** before anything reads it, with exactly `agentspace: Cannot write <path>.`,
  where `<path>` is the file's or folder's full path (architect, 2026-11-19, for v0.06, gap FA-16):
  the first one whose creation or write failed, so an `operator` folder that cannot be made is
  named itself, never a file or folder below it (architect, the same day, for E0.06-T03-S02), and
  nor is a command's own folder below it
  ([The operator's folder, one per command](#the-operators-folder-one-per-command)).
- **The localswim checkout that `sync` builds from, `C:\Projects\localswim`, is localswim's, not
  agentspace's**, and this section does not move it ([sync](#sync), step 7).

**Why the template and a host's files are carried inside the operator** (D37), rather than
installed beside it as files:
- **They are the far half of the operator's contract with a host:** the patch marker `up` waits
  for, the token's file and the wrapper that reads it, and the CA the host trusts
  ([A Linux host as the laptop sees it](#a-linux-host-as-the-laptop-sees-it)). Carried inside the operator,
  they are always its own build's, so an operator can never install a host that answers it in
  another version's terms.
- **An install of whole programs cannot be half-copied**, and leaves nothing in the install folder
  that a person might edit by hand. A host then changes only through the repository's
  `box\system`, a new build and `sync` ([What sync installs](#what-sync-installs)), for an install
  as for a checkout.
- **The AWS CLI and scp read files, not a program's memory**, so each is written out at use, and
  under `%USERPROFILE%\.agentspace`, never under AppData (D21).

The stack parameters file is not carried: it is the account's, written by a person, and never
committed.

### The operator's folder, one per command

**Each operator command writes what it sends into a folder of its own,
`%USERPROFILE%\.agentspace\operator\<hex>\`, and removes that folder as it ends** (P13, architect,
2026-11-20, for v0.07-T01, closing [Q32](#open-questions)). From v0.07 a provisioning run works in
the background (D48) while a person MAY run `sync`, or a `deploy` of another host, and a folder
per command means neither ever sends the other's files, or a folder the other is emptying. **From
v0.09 a `deploy` of the run's own host is refused while the run works**, since it takes that
host's `provision.lock` ([deploy](#deploy); architect, 2026-11-23, for v0.09-T01, pins P34 and
P36).
- **What goes there:** the template `deploy` names to the AWS CLI (`agentspace.yaml`), the
  `box\system` that `sync` copies (`system\`), and the localswim CLI that `sync` builds
  (`localswim-<os>-<arch>`, one build per platform present among the hosts the command syncs,
  `localswim-linux-arm64` for a `linux/arm64` host; architect, 2026-11-26, for v0.12-T01, pin
  P40). From v1.11 `network` writes its template there too (`agentspace-network.yaml`;
  [network](#network)). The bootstrap is sent on an ssh's stdin and never written to a file
  ([bootstrap](#bootstrap)). Nothing else the operator writes is in it.
- **`<hex>` is 32 lowercase hexadecimal digits, drawn at random as the command makes the folder**,
  which it creates new, never reusing a folder that exists. A name that exists is drawn again.
- **One folder per command line**: a command's steps share it, so `deploy`'s `sync` step and
  `provision`'s `deploy` and `sync` steps write into their command's folder. A command that sends
  no file (`up`, `bootstrap`, `ca`, `down`, `status`, `grow`, and from v1.11 `region`) makes none,
  and nor does the ProxyCommand.
- **It is made just before its first file is written**, and removed, with everything in it, as the
  command ends, whether it succeeded or failed. A folder that cannot be removed then is left, and
  changes neither the command's messages nor its exit code; the sweep below removes it later.
  **`network` removes its folder once its deploy has ended**, the one step that reads it, and before
  its next call ([network](#network), step 4).
- **The sweep:** a command that makes its folder first removes every folder in
  `%USERPROFILE%\.agentspace\operator\` whose name is 32 lowercase hexadecimal digits and whose
  creation time is more than 24 hours before now, left by a command that was killed. A folder it
  cannot remove is left, and changes nothing the command does. The longest command, a provisioning
  run, takes about ten minutes (D46), so the sweep never reaches a folder a running command still
  uses. Anything else there, such as what a v0.06
  operator wrote (`agentspace.yaml`, `system\`, `localswim-linux-arm64`), is left; a person MAY
  delete it. Which commands sweep, the creation time as the measure, and leaving v0.06's files are
  confirmed by the architect, 2026-11-20, for v0.07-T01.
- **Its location and access rules are state.md's** ([state.md, Files in the
  checkout](state.md#files-in-the-checkout)).

### Argument style

**The rewrite keeps every command line exactly as the specs give it (D37, B-04).**
- **The lease CLI keeps its `--name` flags** ([lease-api.md, Command lines](lease-api.md#command-lines)).
- **The operator, the keeper, the keeper's installer and the task's launcher keep their single-dash
  names** (`-GiB`, `-Alias`, `-Host`, `-InstanceType`, `-All`, `-Quiet`; `-Watch`, `-SshExe` and
  the rest; `-DryRun`, `-Uninstall`), matched as each page says: exactly, without regard to case,
  with a value as the next argument. The operator keeps `-h` and `--help`. The ProxyCommand keeps
  its one positional alias.
- **A single-dash name is a syntax, not PowerShell.** A native program parses it by the rules on
  its page. Spellings that PowerShell's binder also accepts, such as a unique prefix (`-Q`) or a
  value after a colon (`-GiB:4`), MAY be accepted, and a caller MUST NOT depend on them
  ([Command line](#command-line); [keeper.md, Command line](keeper.md#command-line)).
- **Why:** the conformance suite passes these command lines as written, through the four
  variables, and the keeper's task passes `-Watch`. Each page already defines its command line
  exactly, so keeping it costs a native program nothing, and changing it would change every caller
  and every check.

### ProxyCommand lines already on the laptop

**Status (E0.06-T06-S01, 2026-11-20): the checkout's `scripts\ssh-proxy.cmd` was removed with the
prototype, so the rules below that name it are history.** The v0.06 cutover (E0.06-T05-S01, [the
run record](runs/e0.06-t05-s01.md)) ran with no lease ready, as D41 plans, and pointed Terry's
`agentspace` entry at `agentspace-ssh-proxy.exe`, so no line the prototype wrote is in use. **The
rule in the next paragraph still binds** the install's programs: `agentspace-ssh-proxy.exe` and
the forwarder `agentspace-ssh-proxy.cmd` MUST keep working while a `ready` lease's alias file
names them.

**A ProxyCommand line names a program by its full path until the line is rewritten, so a program
that a line names MUST keep working, or forward to one that does, for as long as that line can
still make a connection (D37, B-30).** Three kinds of line exist:

| Line | Written by | Names | Rewritten |
|---|---|---|---|
| A lease's alias file, written by the prototype's lease CLI | `create` | The checkout's `scripts\ssh-proxy.cmd` | Never: `renew` does not rewrite it, and `release` removes it |
| A lease's alias file, written by the rewrite's lease CLI | `create` | The ProxyCommand program beside that CLI | Never, likewise |
| A host's operator alias, `agentspace-host.<project>` (v0.07), or `agentspace-host.<project>.<os>-<arch>` for a host not on `linux/arm64` (v0.12, D91) | The operator, before each command that reaches that host | `agentspace-ssh-proxy.exe` beside that operator | By every such command whose bytes differ, so a newer install's operator rewrites it at its next use |

**v0.07 changes no line's format** (D49): a line still names the program, then the alias or
nothing, and the ProxyCommand finds the host from that alias
([From the ProxyCommand](#from-the-proxycommand)). So every alias file already on the laptop
keeps working, and no line is rewritten for v0.07. **Nor does v0.12** (D91): a
lease alias keeps its form on every platform (architect, 2026-11-26, for v0.12-T01, pin P7), and an operator alias of a host not on
`linux/arm64` is a line of the same form naming its own alias, so no line already on the laptop is
rewritten for v0.12.

- **The checkout's `scripts\ssh-proxy.cmd` MUST NOT be removed, and MUST keep working, while the
  user's entry or a `ready` lease's alias file names it.** When v0.06 retires the prototype, it
  SHOULD become a forwarder that runs `<install>\agentspace-ssh-proxy.exe` by full path, with its
  arguments, standard input, output and error, and exit code unchanged; it MAY then be removed once
  nothing names it. An alias file of a lease that is no longer `ready` does not hold it back: its
  certificate is no longer valid, so no connection is made through it.
- **The same rule holds for v0.05's forwarder in the install folder**
  ([below](#until-v006-retires-the-prototypes-entry-points)).
- **A forwarder MUST read nothing more of itself once its target has started**: its whole work is
  one line, which either hands control to a batch file target or runs a program target and ends
  the forwarder within that same line. cmd reads a batch file by name, a line at a time, from the
  offset where it stopped, so a forwarder rewritten while a connection runs through it would
  otherwise go on in the new file's text when its target ends.
- **The checkout's `scripts\ssh-proxy.cmd` SHOULD be made a forwarder only while no connection
  runs through it**, the keeper's holder's included, for the same reason: it reads itself again
  after its tunnel ends.

### Until v0.06 retires the prototype's entry points

**Status (E0.06-T06-S01, 2026-11-20): v0.06 retired the prototype, and the condition in this
heading has passed.** The cutover on the laptop was E0.06-T05-S01 ([the run record](runs/e0.06-t05-s01.md)),
which installed the seven files and the forwarder and repointed Terry's entry and the keeper's
task. **E0.06-T06-S01 removed the prototype's files from the repository**: `bin\agentspace.cmd`
and `bin\agentspace`, `scripts\agentspace.ps1`, `scripts\ssh-proxy.cmd`,
`scripts\board-holder.ps1`, `scripts\install-board-holder.ps1` and the rest of the prototype
(D41 step 8, D42). The heading and the bullets below describe the change-over and are history,
and the ending of v0.05's forwarder, which reached into a checkout, was met the same way. **What
still binds the programs is the rule in the bullet that begins "v0.06's install adds the other
programs": v0.06's forwarder is one fixed line, `@"%~dp0agentspace-ssh-proxy.exe" %*`, ended in CR
LF, which `cargo xtask dist` writes into the output folder like any other file, and an install
keeps it while a `ready` lease's alias file names it.** The lease CLI still looks for
`agentspace-ssh-proxy.exe` first and `agentspace-ssh-proxy.cmd` second
([How each program finds the others](#how-each-program-finds-the-others)), and the keeper's
installer still removes the prototype's `BoardHolderLauncher.exe` from an install
([keeper.md, The installer](keeper.md#the-installer)).

**The rewrite arrives in two releases (D28): the lease CLI in v0.05 (#0054), and the operator, the
ProxyCommand and the keeper in v0.06 (#0055).** Until v0.06 removes them (D37):
- **The checkout's entry points keep running the prototype, unchanged:** `bin\agentspace.cmd` and
  `bin\agentspace` run the prototype's lease CLI, and `scripts\agentspace.ps1`,
  `scripts\ssh-proxy.cmd`, `scripts\board-holder.ps1` and `scripts\install-board-holder.ps1` are
  the prototype's operator, ProxyCommand, keeper and installer. **The `bin\` shims MUST NOT be
  pointed at an install:** the conformance suite runs the prototype through `bin\agentspace.cmd` by
  default ([conformance.md](conformance.md#naming-the-program-under-test)). Which `agentspace` a
  person gets is `PATH`'s choice, so once the install folder is on `PATH`, the checkout's `bin\`
  SHOULD be taken off it.
- **v0.05's install holds `agentspace.exe`, the `agentspace` wrapper, and a forwarder,
  `agentspace-ssh-proxy.cmd`**, which runs the checkout's `scripts\ssh-proxy.cmd` by full path with
  its arguments, standard input, output and error, and exit code unchanged, since the ProxyCommand
  is still the prototype's. **An install's forwarder MUST name the main checkout, the one whose
  `.instance-id` the prototype's ProxyCommand reads, and never a git worktree**, which is deleted
  after its branch merges. It is the checkout whose `scripts\ssh-proxy.cmd` the user's `agentspace`
  entry names ([ProxyCommand lines already on the laptop](#proxycommand-lines-already-on-the-laptop)),
  or, where that entry names none, the one the person installing gives. The install writes that
  `scripts\ssh-proxy.cmd`'s full path into the forwarder, and MUST NOT write a forwarder whose
  target does not exist. **Nor one whose target's path holds a character outside ASCII, a `"`, a
  line break, or the `\\?\` prefix** (architect, 2026-11-19, from E0.05-T02-S06): cmd reads a
  batch file in the console's code page, the OEM page for a task with no console, so it cannot
  follow such a path, and it cannot run a `\\?\` one. The forwarder is the one line
  `@"<target>" %*`, each `%` in the path written `%%`, ended in CR LF.
  v0.05's build output folder holds a forwarder of the same name, to the checkout it was built
  from, so a check of the default line can run from it. The lease CLI's default line is then the interpreter form of
  [state.md, The alias file](state.md#the-alias-file), naming the forwarder. **This forwarder is the
  only place an install reaches into a checkout, and it ends with v0.06.**
- **v0.06's install adds the other programs.** The lease CLI then finds
  `agentspace-ssh-proxy.exe` first. The install replaces `agentspace-ssh-proxy.cmd` with one that
  runs the `.exe` beside it instead, and keeps it while a `ready` lease's alias file names it
  ([above](#proxycommand-lines-already-on-the-laptop)). **v0.06's forwarder is one fixed line,
  `@"%~dp0agentspace-ssh-proxy.exe" %*`, ended in CR LF**, which finds the `.exe` in its own
  folder when it runs, so it names no path and a build writes it like any other file
  (architect, 2026-11-19, for v0.06, gap FB-16). From v0.06 on, an install is a copy again: no
  file it ships has a path written into it.
- **The keeper's task is registered again by the rewrite's installer**, after the prototype's
  keeper is stopped as [keeper.md, Stopping and starting the keeper](keeper.md#stopping-and-starting-the-keeper)
  says. The new task replaces the old one of the same name, and the installer removes the
  prototype's launcher ([keeper.md, The installer](keeper.md#the-installer)).
- **The rewrite and the prototype share one home folder and one state folder**, so a lease that
  one made is the other's to renew and release ([state.md, Between the prototype and the
  rewrite](state.md#between-the-prototype-and-the-rewrite)).

## Which host a command acts on

**This section owns which host each command line and each connection acts on, how the operator
keeps the host registry, how it reaches a host, and what `-All` does** (D45,
D47, D49, D50, D55). The files' forms and access rules are [docs/state.md](state.md)'s, cited by
section; this section says when the operator reads and writes each. A rule cited
"architect, 2026-11-20, for v0.07-T01" settles a fact D43 to D55 left open, as the architect ruled
on it for v0.07's specs. **From v0.12 a host is its project's on one platform** (D91): wherever
this section names a host's project, its record, stack, alias, key or folder, the host's platform
is part of that key, and every name is the platform's ([A host's platform and its
names](#a-hosts-platform-and-its-names)).

### From the command line

- **No command acts on a host it was not given** (D128): every command but `ca` and `guard`
  without `-Host`, and without `-All` where `-All` applies, is refused by the command line's last
  check ([Command line](#command-line)), with `agentspace: <command> needs -Host <project>.`, or
  `agentspace: <command> needs -Host <project> or -All.` for `sync`, `down` and `status`.
- **`-Host <project>` acts on the record whose `project` is `<project>`**, compared exactly, both
  normalized (P1, architect, 2026-11-20, for v0.07-T01), **and whose platform is the command's**
  (D91): `-Platform`'s normalized value, or `linux/arm64` without it, compared exactly with the
  record's `platform`, a record without `platform` being `linux/arm64`'s
  ([state.md, The host registry](state.md#the-host-registry)). `-Host swimcoach` finds
  swimcoach's `linux/arm64` record, `agentspace-host-swimcoach`, acted on as any host is (D128).
- **`-Platform <platform>` needs `-Host`** (architect, 2026-11-26, for v0.12-T01, pin P39):
  without it the line is refused by check 4a ([Command line](#command-line)), before the registry
  is read. `-Host swimcoach -Platform linux/amd64` names swimcoach's `linux/amd64` host, whose stack is
  `agentspace-linux-amd64-host-swimcoach`.
- **A record is acted on whatever its `state`**, `creating`, `ready` or `failed`. The state governs
  where a lease is placed and which host a lease's connection reaches (D48, [From the
  ProxyCommand](#from-the-proxycommand)), not what a person's command can do; `provision` works on a
  `creating` host through these same steps.
- **A project with no record fails every command but `provision` and, from v0.12-T06, `retire`**,
  for which it is a host with nothing to retire, exit 0 (D104; [retire](#retire), its host with no
  record), after the home and system
  folder checks and before any program starts or any AWS call is made, with
  `agentspace: Project '<project>' has no host; provision -Host <project> makes one.`
  (architect, 2026-11-20, for v0.07-T01). **From v0.12 that is a project with no record on the
  command's platform**, refused with the same message, which for a platform other than
  `linux/arm64` names the host by its host name and adds ` -Platform <platform>` to its command,
  as [Messages](#messages) says (architect, 2026-11-26, for v0.12-T01, pins P12 and P44):
  `agentspace: Project '<host name>' has no host; provision -Host <project> -Platform <platform> makes one.`,
  such as `agentspace: Project 'example.linux-amd64' has no host; provision -Host example -Platform linux/amd64 makes one.`
  A project's host on one platform never stands in for its host on another. **Only `provision`
  adds a record** ([provision](#provision)), and only
  for a project and platform the project list approves (D54, D91), so a mistyped `-Host` or
  `-Platform` never makes a host. `deploy -Host`
  creates the stack of a host that has a record and no stack yet (D49), and never a record.
- **The registry is looked up once per command**, as it starts; `-All` reads every record then
  ([Every host at once](#every-host-at-once--all)).
- **`guard` acts on every record in the registry, every run, and takes no `-Host` or `-All`**
  (D63; [guard](#guard)). It prints no `Host` line, and a project with no record is never named to
  it.

**What a command takes from its host:**

| What | A host's (D128: swimcoach's ordinary record included) |
|---|---|
| Its record | The one whose `project` is the project |
| Its stack | The record's `stack`: `agentspace-host-<project>` for every record agentspace adds (D44) |
| The SSH alias its ssh, scp and push use | `agentspace-host.<project>`, the operator's own alias ([How the operator reaches a host](#how-the-operator-reaches-a-host)) |
| How the operator logs in | The operator's key for that host and a one-hour certificate it signs (D47) |
| Where its host key is checked | `%USERPROFILE%\.agentspace\known_hosts`, under `agentspace-host.<project>` (D47) |
| Its push stamp | `%USERPROFILE%\.agentspace\hosts\<project>\localswim-pushed.json` (D50, D55): `agentspace-push` keeps no stamp but a host's, and v0.06's `%USERPROFILE%\.agentspace\localswim-pushed.json` is no host's (D128) |
| The parameters `deploy` passes | Creating the stack: `SubnetId` and `VpcId` from `stack-parameters.json`, `SshPublicKey`, `HostName=<stack>` and `CaPublicKey=<the CA's public key>`, then `ImageId=<image>` (pin L2), every other parameter at the template's default, but `InstanceType` when `-InstanceType` is given. Updating it: every parameter's previous value, but `InstanceType` when `-InstanceType` is given (P13, architect, 2026-11-20, for v0.07-T01; [deploy](#deploy)) |
| What `deploy` records | The stack's `InstanceType` parameter, read back after the deploy, as the record's `instance_type` (D67, D71) |
| The `journalctl` hint in start-and-wait's deadline message | `ssh agentspace-host.<project>` |

**For a host that is not on `linux/arm64`, the table holds with that platform's names**
(D91): its record is the one whose `project` and `platform` are the command's; its stack
`agentspace-<os>-<arch>-host-<project>`; its alias, its host-key name and the `journalctl` hint's
`agentspace-host.<project>.<os>-<arch>`; its push stamp, key and certificate in
`%USERPROFILE%\.agentspace\hosts\<project>.<os>-<arch>\`; and the parameters `deploy` passes,
which add its platform's image, and on a platform other than `linux/arm64` its instance type, when it creates the stack
([deploy](#deploy); [The platform seam](#the-platform-seam)).

### From the ProxyCommand

**The ProxyCommand finds its host from its one argument** (D49; D55's last row; P7, architect,
2026-11-20, for v0.07-T01), in this order:

1. **No argument: refused** (D128), with exit 1, no tunnel, and
   one line on stderr, the last it prints: `agentspace: No host or lease alias was given; no
   connection was opened.`
2. **An argument that starts `agentspace-host.`: a host alias.** The rest of it is the project, and
   the host is that project's record, whatever its `state`, so the operator's own connections reach
   a host that is still `creating`. A rest that is not a normalized project name (lowercase, the
   form of [lease-api.md, Project](lease-api.md#project)), or a project with no record, fails as a
   failed `up` does in caller mode: `agentspace: Could not reach the host. Set
   AGENTSPACE_DIAGNOSTIC=1 and connect again to see why.`, exit 1, no tunnel. **From v0.12 the rest
   MAY end in a platform** (D91): a project holds no `.`, so when the rest holds one, the part
   before its last `.` is the project and the part after it the platform's name part, which MUST be
   `linux-amd64` or `windows-amd64`, the name parts of the supported platforms other than
   `linux/arm64`, so the rest is a host name (architect, 2026-11-26, for v0.12-T01, pins P1 and
   P12). The host is then the record of that project on
   that platform, and a rest with no `.` is the project's `linux/arm64` record, as before v0.12. A
   name part that is neither of the two, `linux-arm64` and an upper-case one included, or a project
   with no record on that platform, fails the same way. **From v1.08 a host alias reaches a
   running host whatever the leases say, and starts a stopped one only for a live lease** of its
   project and platform: no lease is read for a host that is `running` or `pending`, and for a
   `stopped` or `stopping` one the start gate decides as [A host starts only for a live
   lease](#a-host-starts-only-for-a-live-lease) says (D171 G1; E1.08-T01-S01). A person starts a
   host with no lease with `agentspace-operator up -Host <project>`.
3. **Any other argument: a lease alias.** The ProxyCommand reads the lease state file,
   `<state folder>\leases.json` ([state.md, The lease state file](state.md#the-lease-state-file)),
   whole, as the keeper does, and never writes it (D49). **From v0.11 the read MUST be retried on a
   sharing violation alone, at most 3 attempts within 1 second in all** (architect, 2026-11-25, for
   v0.11-T01, pin P23), as the bullet on a file that cannot be read gives below; every other failure
   of the read gets no retry. From v0.07 to v0.10 the read was made once and never retried. **It
   MUST NOT take the lease state lock** ([state.md, The lease state
   lock](state.md#the-lease-state-lock)), and it opens the file sharing read, write and delete
   access, so it never blocks a writer's rename and sees the file as it was before a change or as
   it is after it, never part of either ([state.md, Replacing a file](state.md#replacing-a-file)).
   **From v0.11 it finds the alias's lease in any state, and refuses one that is not `ready`**
   (#0229; D49, as changed for v0.11-T01; architect, 2026-11-25, for v0.11-T01, pins P21 and P22;
   [A lease that is not ready (#0229)](#a-lease-that-is-not-ready-0229)):
   - **A record is the alias's when the argument equals the alias built from the record**:
     `agentspace-`, its `project`, `-`, then the first 8 characters of its `id`, which are the
     first 8 hex digits of the lease ID. That is the form
     [lease-api.md, Fields](lease-api.md#fields) gives `ssh.host_alias`, built from the stored
     `project` and `id`, both normalized lowercase, as the EC2 driver's release builds the alias to
     find its file ([driver.md, Ending a lease's connections](driver.md#ending-a-leases-connections)).
     **A stored `ready` record whose `ssh.host_alias` equals the argument is the alias's too**, as
     before v0.11. Both comparisons are exact and case-sensitive. Every record keeps `project` and
     `id` in every state, so a `released`, `pending` or `unsatisfiable` lease, which carries no
     `ssh` (state.md), is found as a `ready` one is.
   - **The lease CLI never writes two records that are the alias's.** Two kept leases MUST NOT
     share a host alias, in any state, and `create` draws a new ID until no kept lease uses its
     alias ([lease-api.md, Fields](lease-api.md#fields)); no command forgets a lease
     ([state.md, The lease state file](state.md#the-lease-state-file)), so a released lease's
     alias is never given to a later one. **A file that holds two or more anyway**, which only a
     person's edit or a program that broke that rule can make, is decided by them all (architect,
     2026-11-25, for v0.11-T01, pin P22): when any of them is `ready`, the first such in the file's
     order is the alias's lease; when none is, the alias is refused, and the message names the state
     of the last of them in the file's order. **`ready` here means `ready` at the clock's one reading
     below, not as stored** (the dev lead, 2026-11-25, for v0.11-T01, under pin P22): a record
     stored `ready` whose `expires_at` that reading has reached is `expired`, so it is not chosen,
     and it is named `expired` when it is the last.
   - **The lease's state is decided at one reading of the clock**, taken once for the read however
     many attempts it took: a record stored `pending`, `released` or `unsatisfiable` is in that
     state, and one stored `ready` is `expired` when the reading's time is at or after its `expires_at`, compared as
     instants to the second, and `ready` otherwise ([state.md, The lease state
     file](state.md#the-lease-state-file); [lease-api.md, States](lease-api.md#states)).

   Then, **the lease's host being the record of the lease's `project` on the lease's `platform`**
   (D91; architect, 2026-11-26, for v0.12-T01, pin P8), the record's normalized `platform`, compared exactly with
   the host record's, a host record without `platform` being `linux/arm64`'s:
   - **The alias's lease is `ready`, and its host record is `ready`: that host.**
   - **The alias's lease is `ready`, and its project has no record on its platform, or one that is
     not `ready`: the connection is refused on every platform** (D128), as #0229's refusal is
     ([A lease that is not ready (#0229)](#a-lease-that-is-not-ready-0229)): exit 1, nothing on
     stdout, no tunnel, and one line on stderr, the last it prints, before it starts any program,
     makes any AWS call, starts or waits for a host, pushes the token or writes any file
     (architect, 2026-11-26, for v0.12-T01, pin P13). The line follows that section's rules for
     the refusal's line, and SHOULD be `agentspace: The lease for <alias> has no ready host on its
     platform; no connection was opened.` (architect, 2026-11-26, for v0.12-T01, pin P56).
     `AGENTSPACE_DIAGNOSTIC` adds no line to it. Place answers such a lease
     `ready` only on a `ready` host, and no run takes a host out of `ready` (D48), so only a
     person's edit of the registry makes this case.
   - **The alias's lease is `released`, `expired`, `unsatisfiable` or `pending`: the connection is
     refused**, before the host registry is read, with exit 1, the refusal's one line on stderr and
     no tunnel ([A lease that is not ready (#0229)](#a-lease-that-is-not-ready-0229)).
   - **No record is the alias's, or there is no lease state file: the connection is refused**
     (D128), before the host registry is read, with exit 1, no tunnel, and one line on stderr, the
     last it prints: `agentspace: No lease has the alias <alias>; no connection was opened. Run
     'agentspace lease list' to see your leases.`
   - **The lease state file exists and cannot be read, or is not valid** by state.md's checks
     (architect, 2026-11-25, for v0.11-T01, pin P21): no record can be found, so the ProxyCommand
     refuses the argument, whatever its form (D128).
     - **An argument of lease alias form is refused**, with exit 1 and no tunnel, before the host
       registry is read, and the refusal's one line on stderr says that the lease records could not
       be read ([A lease that is not ready (#0229)](#a-lease-that-is-not-ready-0229)). **Lease alias
       form is `agentspace-<project>-<8 lowercase hex>`**: the whole argument matches
       `^agentspace-[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?-[0-9a-f]{8}$`, compared case-sensitively.
       `<project>` is a project in the normalized form [lease-api.md, Project](lease-api.md#project)
       gives, and **`<8 lowercase hex>` is exactly 8 characters, each one of `0` to `9` or `a` to
       `f`**, as the first 8 hex digits of a lease ID stand in `ssh.host_alias`. So
       `agentspace-swimcoach-3a9c5e21` is of lease alias form, and `agentspace`,
       `agentspace-swimcoach-3A9C5E21`, `agentspace-swimcoach-3a9c5e2` and
       `agentspace-swimcoach-3a9c5e21x` are not.
     - **Any other argument is refused the same way, with the same line** (D128).
     - **With `AGENTSPACE_DIAGNOSTIC` set, the ProxyCommand prints a line naming the file and the
       problem**, as before v0.11, for either kind of argument; for a refused one it comes before
       the refusal's line, which stays the last.
     - **A read refused on a sharing violation, because another process holds the file without
       sharing the access this read asks, MUST be retried, at most 3 attempts within 1 second in
       all** (architect, 2026-11-25, for v0.11-T01, pin P23). The read MUST pause 400 milliseconds
       before each retry, so its attempts start about 0, 400 and 800 milliseconds after the first
       (architect, 2026-11-25, for v0.11-T01, pin P27), and it MUST NOT start an attempt more than
       1 second after the first began. An attempt that reads the file ends the retries, and the
       file is decided as one read on the first attempt is. **When the last attempt is refused on a
       sharing violation, the file cannot be read**, and the argument is refused on it.
     - **With `AGENTSPACE_DIAGNOSTIC` set, the ProxyCommand MUST print one line to stderr for each
       retry, and the line MUST be exactly `agentspace: The lease records were held by another
       program; trying again.`** (architect, 2026-11-25, for v0.11-T01, pin P27). Each is printed
       before that retry's 400 millisecond pause, so a read refused on all 3 attempts prints 2 of
       them. A read that is not refused on a sharing violation prints none. They come before the
       line naming the file and the problem, which a read that is finally refused prints (above),
       and that line comes before the refusal's line, which stays the last.
     - **Every other failure of the read gets no retry**: a missing file, a folder at the path, a
       file that is not valid, and a read that fails for any other reason are decided on the
       attempt that met them, a missing file refusing the argument as no lease's alias (above) and
       each of the others refusing it as lease records that could not be read (D128). An attempt after a sharing violation that meets
       one of these ends the retries the same way.
     - **Why a file that cannot be read refuses**: with the file broken no lease command works
       ([state.md, The lease state file](state.md#the-lease-state-file)), so the refusal costs a
       `ready` lease nothing it still had (D49, as changed for v0.11-T01; D128).
   - **From v0.11 the lease's expiry is checked here**, as above. Before v0.11 it was not, and an
     expired lease's connection was refused only by the host's sshd, after the host had been
     started. sshd still refuses a certificate that has expired, so a lease that expires between
     this read and its login is refused there, as before.
4. **A host registry that cannot be read or is not valid fails the connection** (P9, architect,
   2026-11-20, for v0.07-T01), with the caller's "Could not reach the host" line, and the detail
   naming the file only with `AGENTSPACE_DIAGNOSTIC`
   ([What a caller sees](#what-a-caller-sees-d1-card-0087)).

**What the ProxyCommand then does with that host:** its `up` steps (step 3) act on it, with
`-Alias` the argument it was given; they read and write that
host's instance ID in its record, start it only as its start gate allows ([A host starts only for a
live lease](#a-host-starts-only-for-a-live-lease)), and push, unless nested, with that host's push
stamp (D50). Step 5 reads that host's instance ID, and step 6 tunnels to it. **So the host a
connection reaches and the host its push goes to are one answer.** An argument of `agentspace`
matches no lease, since no lease alias is `agentspace`, and so is refused as no lease's alias
(D128).

**Why the lease's record, rather than the alias's text.** A lease alias is
`agentspace-<project>-<8 hex digits>`, and a project can hold `-`, so the text alone could name two
projects; the record names one, and from v0.12 its platform too, which the alias does not carry
(architect, 2026-11-26, for v0.12-T01, pin P7). No lease alias holds a `.`, so none can start
`agentspace-host.` (D47). **The record is found by the alias built from it, from v0.11**, because
a lease that is not `ready` carries no `ssh.host_alias` to compare, and it is exactly such a lease
that the ProxyCommand has to recognize in order to refuse it (#0229). **The alias's text alone is
used only to refuse**, when no record can be read (architect, 2026-11-25, for v0.11-T01, pin P21),
and never to pick a host.

### The host registry, as the operator uses it

**`%USERPROFILE%\.agentspace\hosts.json` holds one record per host** (D45): its project, from
v0.12 its platform (D91), its
stack's name, its state, its cached instance ID, its instance type (D67, from v0.09) and its last
attempt's time. **A record is keyed by its project and its platform**: its `platform` is the
normalized platform, and a record without it is `linux/arm64`'s, which every record written before
v0.12 is ([state.md, The host registry](state.md#the-host-registry), which owns the member).
**The operator, as every writer, omits `platform` for a `linux/arm64` record and writes it for
every other**, and reads an explicit `"linux/arm64"` as the same as an absent one (architect,
2026-11-26, for v0.12-T01, pin P16), so arm64 work leaves Terry's file as a v0.11 program wrote
it. **A writer appends a new record at the end of the file and never reorders it** (architect,
2026-11-26, for v0.12-T01, pin P46), so the file's order is the order the records were made in. A
program before v0.12 refuses a record holding `platform`, so v0.12's programs MUST be installed
together (D91). Its form, its schema,
its lock `hosts.lock` and how it is replaced are [state.md, The host
registry](state.md#the-host-registry)'s.

- **A read takes no lock**: the file is replaced atomically, so a reader sees it whole. **Every
  change is made under `hosts.lock`**, held from before the read the change starts from until after
  the file is replaced, by the lease state lock's rules (P10, architect, 2026-11-20, for v0.07-T01).
  The operator never holds `hosts.lock` while it waits for another lock, and never across an AWS
  call or an ssh.
- **A missing file reads as a registry with no records** (D128, which ends D45's seed;
  [state.md, The host registry](state.md#the-host-registry)): every command given `-Host` answers
  that the project has no host, `-All` acts on none, prints no line and exits 0, and the guard
  stops nothing and makes no AWS call. Reading never creates the file.
- **A file that exists and cannot be opened, or is not valid** (its bytes, its JSON, its schema, two
  records for one project, from v0.12 two records for one project and platform, one with no
  `platform` and one with `"linux/arm64"` among them (D91; architect, 2026-11-26, for v0.12-T01,
  pin P16), or a record whose `stack` is not D91's name for its own project and platform, by
  state.md's checks (rule 2; D128); P9 and P13, architect, 2026-11-20, for
  v0.07-T01), **fails the command** at once, before any program starts or any AWS call is made,
  with `agentspace: The host registry <path> cannot be read: <reason>.`, where `<reason>` is one
  sentence fragment naming the first problem found, or the system's own error text, and holds no
  line break (the message is confirmed by the architect, 2026-11-20, for v0.07-T01). **It is never read as missing and never
  repaired**, because it holds state a rebuild would lose. In caller mode the line is "Could not
  reach the host".
- **A valid registry holds no record of the original host** (D128, which ends P13's rule that it MUST hold
  one): the schema allows no stack but D91's names, so a registry that still held the original host's
  record is not valid, and fails every command as above.
- **`hosts.lock` not taken within its 30 seconds** fails with
  `agentspace: The host registry's lock <path> is held by another program; try again.`
  (architect, 2026-11-20, for v0.07-T01). **A file that cannot be written** fails with
  `agentspace: Cannot write <path>.` In caller mode both are "Could not reach the host".
- **A command reads its host's instance ID from its record**, but `retire`, which never needs it
  ([retire](#retire)). When the record has none, it reads the
  host's stack's `InstanceId` output (`cloudformation describe-stacks --stack-name <stack>`,
  [Calls by command](#calls-by-command)), then writes that ID into the same record under
  `hosts.lock`, changing nothing else in it, and goes on. A stack with no `InstanceId` output fails
  with `agentspace: Stack '<stack>' has no InstanceId output.`, and writes nothing. A stack that
  does not exist fails with the AWS CLI's own text ([AWS failures](#aws-failures)).
- **The ProxyCommand's `up` writes only that: a missing `instance_id`, into its host's existing
  record**, under `hosts.lock`, as it once wrote the cache (P13, architect, 2026-11-20, for
  v0.07-T01). It never writes another member of a record, never changes a record that already
  holds an instance ID, and never adds a record. A missing file holds no record, so the
  ProxyCommand never creates `hosts.json` (D128, which ends the seed's record that it once wrote:
  architect, 2026-11-20, for v0.07-T01; architect, 2026-11-23, for v0.09-T01, pin P31;
  [state.md, The host registry](state.md#the-host-registry)). **A write of the
  ProxyCommand's that fails, or a registry that has become not valid by then, does not fail the
  connection**, which uses the ID it read (architect, 2026-11-20, for v0.07-T01; [state.md, The
  instance ID](state.md#the-instance-id)). **Apart from the registry, the ProxyCommand's `up`
  appends one line to `start.log` right before each `ec2 start-instances` it asks for**, and a
  line that cannot be written never fails the connection ([state.md, The start
  log](state.md#the-start-log)).
- **What the operator writes in the registry, and nothing more:** a record's `instance_id`, as above
  and as `deploy` removes and writes it again ([deploy](#deploy), step 5); a record's
  `instance_type`, which `deploy` alone writes, `provision`'s deploy step included, and removes
  ([deploy](#deploy), steps 4 and 5; [provision](#provision), step 4.2; D67, D71); and, in `provision`
  alone, a new record and a record's `state`, `last_attempt_at` and `instance_id`, never taking a
  `ready` record out of `ready` ([provision](#provision); D48); and, from v0.10, in `provision` alone,
  a record's `last_success_at`, which its step 3 removes and the end of its step 9 writes
  ([provision](#provision); D77); and, from v0.12-T06, in `retire` alone, the removal of a record's
  `instance_type` and then of the whole record ([retire](#retire), steps 5 and 10; D104). **No other command adds a record, removes one or changes a `state`.** The EC2 driver's
  writes are [driver.md](driver.md)'s.
- **A record's `instance_type` is the host's instance type as its stack last reported it after a
  deploy** (D67): the stack's `InstanceType` parameter, read with `cloudformation describe-stacks`
  once `cloudformation deploy` has succeeded, and written under `hosts.lock`
  ([deploy](#deploy), step 5). Its form and schema are [state.md, The host
  registry](state.md#the-host-registry)'s, and who writes it when is [state.md, The instance
  type](state.md#the-instance-type)'s, which this page's `deploy` follows (architect, 2026-11-23,
  for v0.09-T01, pins P11, P26 and P30): a provisioning run's deploy step removes it before it
  decides its type, a person's `deploy` that passes `InstanceType` removes it before
  `cloudformation deploy` runs, and every `deploy` writes the type it reads back after success; a
  run's deploy step that fails or is killed after that removal, a person's `deploy` that passed
  `InstanceType` and fails or is killed, and any `deploy` whose read fails or is malformed, leave
  the record with no type, and a person's `deploy` that passed none and fails before its read
  leaves the type as it was. **The
  operator writes it from no other source**: never from `-InstanceType`'s value, never from
  `ec2 describe-instances` (which `status` reads for its report), and never from
  `stack-parameters.json`. **`retire` is the one other writer, and only removes it**, so that no
  lease is placed `ready` on a host whose stack it deletes ([retire](#retire), step 5; architect,
  2026-11-28, for v0.12-T06, pin P16). The EC2 driver's place reads it, with no AWS call (D66,
  D67); no operator command reads it to decide anything. **A record without it is valid**, and
  meets no
  size (D67): both hosts' records predate v0.09, and each gains it at its project's first `deploy`
  after the install, which a provisioning run makes. **The ProxyCommand and every other command
  that writes a missing `instance_id` leave `instance_type` exactly as they find it**, as they
  leave every other member, and a program that does not know the member MUST NOT write the file
  (architect, 2026-11-23, for v0.09-T01, pin P12).
- **It is laptop state, never a lease's output** (D45, D1). The operator's own messages MAY name a
  host's project, stack and instance ID, under [Messages](#messages)' rule.
- **The project list, `%USERPROFILE%\.agentspace\projects.json`, is read by `provision`, and from v1.10
  by `github-token`, alone** of the operator's commands, and written by none of them; from v1.13 `agentspace project create` writes it
  (D54, D191 P2; [state.md, The project list](state.md#the-project-list)). **`provision` reads it only for a
  project with no record** (P14, architect, 2026-11-20, for v0.07-T01), from v0.12 no record on
  the run's platform (D91), so a project list that is
  not valid never fails a run on any host that has a record; swimcoach with no record is read for
  as any project is (D128). A
  missing file lists nothing. A file that cannot be opened or is not valid, read for a project with
  no record, fails `provision` with
  `agentspace: The project list <path> cannot be read: <reason>.` (architect, 2026-11-20, for v0.07-T01).
- **From v0.12 an entry says which platforms it approves** (D91; architect, 2026-11-26, for
  v0.12-T01, pin P4;
  [state.md, The project list](state.md#the-project-list), which owns the form): when the entry
  holds `platforms`, a platform is approved only if that list names it, `linux/arm64` included;
  when it holds none, `linux/arm64` alone is approved, on the entry's `approved`, which is what
  every entry before v0.12 holds. Naming a platform agentspace does not support approves nothing.
  `provision` refuses a project with no record on its platform unless its entry approves that
  platform ([provision](#provision), step 1).

### How the operator reaches a host

**Every host is reached through its own alias, `agentspace-host.<project>`, with a key and a
certificate of the operator's own** (D47; P11, architect, 2026-11-20, for v0.07-T01). **From v0.12,
for a host not on `linux/arm64`, every name below is that platform's** (D91; [A host's platform and
its names](#a-hosts-platform-and-its-names)): its alias, file and host-key name are
`agentspace-host.<project>.<os>-<arch>`, and its key and certificate are in
`hosts\<project>.<os>-<arch>\`, so two hosts of one project never share a key, a certificate, an
alias or a host key. **Every
operator command given `-Host` writes that host's alias and signs a
fresh one-hour certificate for it** (P13 and P15, architect, 2026-11-20, for v0.07-T01), whether
or not it reaches the host over SSH, so that any such command leaves a person an hour to sign in.
**`retire` is the one exception** (D104): it signs nothing, makes no key and writes no alias, and
removes the host's key, certificate, alias and host key instead ([retire](#retire), step 9).
Every other such command does these, in this order, once per command, except that a full `provision`
does them for its `sync`, its `bootstrap` and its second `sync` ([provision](#provision), steps 6 and 7):
- **Before its first ssh or scp to the host**, for a command that reaches it: `sync`, `bootstrap`,
  `grow` (before its online step, or after its step 2 when the host is not running), a person's
  `up` (before its push), and `deploy` and `provision` through their `sync` step.
- **After its own work**, for `status` and `down`, which reach no host over SSH: after the five
  lines are printed, or the stop is requested, so a CA that fails its check never keeps a person
  from seeing or stopping a host. A failure there fails the command, exit 1, and the stop already
  requested stands (architect, 2026-11-20, for v0.07-T01).
- **For `sync -All`, for each host it syncs, as its part with
  `-Host`** ([Every host at once](#every-host-at-once--all); architect, 2026-11-20, for v0.07-T01), since it
  connects to each. **`status -All` and `down -All` MUST NOT sign, and MUST NOT write any alias**:
  they name no host, and the stop and the check of a turn's close (D51) MUST NOT fail on the CA's
  trouble.

The steps:

1. **Checks the CA**, as [sync](#sync)'s step 1 does: `ca`'s steps 1, 2, 3 and 5, each with `ca`'s
   own message. `sync`'s own step 1 is that check, and is not repeated.
2. **Makes the operator's key for the host, `%USERPROFILE%\.agentspace\hosts\<project>\id_ed25519`,
   when it is missing**: an ed25519 key with no passphrase, creating the host's folder if needed,
   in the formats and under the access rules a lease's key has ([state.md, The
   key](state.md#the-key); [state.md, A host's folder](state.md#a-hosts-folder)). It makes the key
   while it holds `hosts.lock`, after looking for `id_ed25519` again once it holds it, so two
   commands never make two keys ([state.md, The operator's key and
   certificate](state.md#the-operators-key-and-certificate)). An existing key is never replaced. A
   failure fails the command with
   `agentspace: Could not make the operator's key <path>: <tool output>`.
3. **Signs a fresh certificate for that key with the CA**, written as
   `hosts\<project>\id_ed25519-cert.pub` and replacing the last one: a user certificate, principal
   `ubuntu`, key ID `operator-<project>`, valid for one hour (D47, D55). **From v0.12 the principal
   is the host's login user, which comes from the host's platform and is never stored** in the
   registry or the alias: `ubuntu` on both Linux platforms (D94), and `agent` on `windows/amd64`
   (D95; architect, 2026-11-26, for v0.12-T01, pin P17). **The key ID is `operator-<host name>`**
   (architect, 2026-11-26, for v0.12-T01, pin P12), so it stays `operator-<project>` on
   `linux/arm64`, byte for byte, and is `operator-<project>.<os>-<arch>` on every other platform.
   Its fields, its window's
   back-dating and its bytes are [state.md, A host's folder](state.md#a-hosts-folder)'s. A failure
   fails the command with
   `agentspace: Could not sign the operator's certificate for '<project>': <tool output>`.
4. **Writes the host's operator alias**, `<ssh folder>\agentspace.d\agentspace-host.<project>`, when
   it is missing or its bytes differ from the ones it would write, and the `Include` line when it is
   missing, by the rules `create` follows for a lease's alias file and its `Include` line (P11;
   [state.md, The `Include` line](state.md#the-include-line)). The file's bytes are [state.md, A
   host's operator alias](state.md#a-hosts-operator-alias)'s: a lease alias's lines, but with the
   owner mark `# agentspace host <project>; <comment>`, `StrictHostKeyChecking accept-new`,
   `HostKeyAlias agentspace-host.<project>` and `UserKnownHostsFile` naming agentspace's known-hosts
   file, the operator's key and certificate, and no `RemoteForward` lines, since the operator holds
   no board. Its ProxyCommand line names `agentspace-ssh-proxy.exe` in the operator's own folder,
   then the alias ([How each program finds the others](#how-each-program-finds-the-others)).
   - **A program that is not there** fails with
     `agentspace: <path> is missing; the operator's alias for a host needs it beside the operator.`
   - **A file at the alias's path whose first line is not this host's owner mark** is not
     agentspace's alias for the host, and is left as it is: the command fails with
     `agentspace: <path> is not agentspace's alias for '<project>'; it was left as it is.` So is
     anything there that is not a file, a link included, as for a lease's alias file.
   - **A file that cannot be written** fails with `agentspace: Cannot write <path>.`
   - **An `Include` line that cannot be added** fails by the kind of the failure
     (agentspace-alias's `AliasFailureKind`), with
     `<config>` the ssh folder's `config` file's full path: a `Config` failure, a configuration a
     person has to fix, with `agentspace: <config> cannot take agentspace's Include line: <why>.`,
     `<why>` being agentspace-alias's reason, and an `Io` failure with
     `agentspace: Cannot write <config>.` (architect, 2026-11-21, for v0.07-T03, on #0152's review).

Each of these messages is confirmed by the architect, 2026-11-20, for v0.07-T01.

- **The host's key is checked under its own name, in agentspace's own known-hosts file** (D47).
  The alias accepts a new key on first use and checks it afterwards; ssh writes it to
  `%USERPROFILE%\.agentspace\known_hosts` under `agentspace-host.<project>`
  ([state.md, Agentspace's host keys](state.md#agentspaces-host-keys)). **The operator never writes
  that file, but for `retire`'s removal of a retired host's lines through `ssh-keygen -R`**
  ([retire](#retire), step 9; D104), **and never writes the user's `known_hosts`.** Accepting
  the first key is sound because the transport is a Session Manager session, opened with the
  user's AWS sign-in, to the instance ID the registry holds (D47).
- **A host whose instance was replaced has a new host key, which the alias refuses**, since
  `accept-new` accepts only a name with no key, and so does every lease alias for that host. A
  person removes the old key, after making sure the instance was replaced, with
  `ssh-keygen -R agentspace-host.<project> -f %USERPROFILE%\.agentspace\known_hosts`, the path
  written out and the host's own host-key name in place of `agentspace-host.<project>` for a host
  not on `linux/arm64`, and the operator's next connection accepts the new one
  ([state.md, Agentspace's host keys](state.md#agentspaces-host-keys)).
- **Two commands for one host at once**, such as a detached run and a person's
  `status -Host <project>`, each write the key, the certificate and the alias safely, by
  [state.md, A host's folder](state.md#a-hosts-folder)'s rules: the key is made under `hosts.lock`
  and only when still missing, so there is never a second key; a new certificate replaces the old
  in one rename, so ssh reads one whole certificate, either command's, each valid for an hour; and
  the alias and the `Include` line are each written through a temporary file moved into place, the
  alias only when its bytes differ, so both commands write the same bytes and ssh reads a whole
  file.
- **No lease's release or overwrite ever matches the operator's alias**, by its owner mark (D55).
  The operator never removes it but in `retire`, which ends the host's life ([retire](#retire),
  step 9): it stays for the host's life, and each command that reaches the
  host writes it again only when its bytes differ, so a newer install's operator moves it to its
  own ProxyCommand at its next use.
- **The ProxyCommand never signs and never writes the alias.** It only finds the host
  ([From the ProxyCommand](#from-the-proxycommand)). A connection through the alias with a
  certificate more than an hour old is refused by the host's sshd.
- **A person's own `ssh agentspace-host.<project>`**, as D52's sign-ins use it, works for the hour
  after any command that signed. **So a person runs `agentspace-operator status -Host <project>`
  before signing in over `ssh agentspace-host.<project>`, and again after an hour** (P13,
  architect, 2026-11-20, for v0.07-T01), **under a live lease of the project, created before
  either** (D56): without one, the guard stops the host mid sign-in ([Work on a host by
  hand](#what-the-guard-can-race)). `status` never starts a host and changes nothing on it, and its
  report shows whether the host is running. The sign-in procedure (D52), [README, Signing in on a
  new host](../README.md#signing-in-on-a-new-host), and the line `provision` ends with
  ([provision](#provision), step 10), `If the project has no GitHub token stored
  (agentspace-operator github-token), sign gh in on this host once, by hand, under a lease: see
  "Signing in on a new host" in the agentspace README.`, say the same (P20, architect, 2026-11-21,
  for v0.08-T01; worded for gh alone by D181 G1).
- **The operator's key is a private key**: it MUST NOT be printed, logged or put in any message, and
  no program gets more of it than its path.

### Every host at once: `-All`

**`status -All`, `down -All` and `sync -All` act on every host in the host registry** (D49, D50,
D51, D55). Except where D49, D50 and D55 say it, everything in this section is confirmed by the architect, 2026-11-20, for v0.07-T01.

- **The hosts are every record in the registry, in the file's order**, which is the order the
  records were made in, and **from v0.12 they are every platform's** (D91). No sorting rule exists:
  a writer appends a new record at the end of the file and never reorders it (architect,
  2026-11-26, for v0.12-T01, pin P46), so a project's hosts on two platforms come where each was
  made, and no `-All` command's order changes for a file v0.11 wrote. **A missing registry, or one
  with no records, is no hosts** (D128): the command prints no line, makes no AWS call and exits 0.
- **Before each host, the command prints `Host      <project> (<stack>), <state>`** to stderr,
  where `<state>` is the record's `state`, whatever `-Quiet` says, so every line after it until the
  next is that host's. The label is padded with spaces to 10 characters, as `status`'s are. **From
  v0.12 `<project>` there is the host's name** (architect, 2026-11-26, for v0.12-T01, pins P12 and
  P44), `<project>.<os>-<arch>` off `linux/arm64`, so the line of every `linux/arm64` host is
  unchanged byte for byte; `status -All` also prints the platform on a line of its own
  ([status](#status)).
- **Each host's part is that command's own steps with that host**, with the same calls, messages,
  streams and exit rules as the command run with `-Host <project>`, but that **`status -All` and
  `down -All` MUST NOT sign a certificate or write an alias for any host**, where `status -Host` and
  `down -Host` do ([How the operator reaches a host](#how-the-operator-reaches-a-host)).
- **`status -All` also reads the lease state file, once, before its first host's part**, and adds
  two lines to each host's report: its count of live leases, and for a running host that no live
  lease explains, the time the guard stops it ([status](#status); D60). **When that file is
  missing, cannot be read or is not valid, every host's report goes without the two lines, and the
  command says why once after the last host's part**: a missing file is not "no leases"
  (architect, 2026-11-21, for v0.08-T01, pin P18). **The lease state file never changes the exit
  code**: it is what the host lines alone make it (architect, 2026-11-21, for v0.08-T01, pin P25).
  `down -All` and `sync -All` never read the lease state file.
- **A host's instance ID is its record's**, or, for a `ready` record without one, read from its
  stack as every command reads it. **A `creating` or `failed` record without one is skipped:**
  `status` prints `Instance  none recorded` after its `Host` line, and `down` prints the progress
  line `Skipping: no instance is recorded for this host.`
- **`sync -All` syncs only the hosts whose record is `ready`**, and prints the progress line
  `Skipping: the host is <state>; its next provisioning run syncs it.` for each other. A `creating`
  or `failed` host's next run syncs it ([provision](#provision)). **A replaced CA does not reach a
  host this way**: [ca](#ca) says why, and how a person recovers each such
  host.
- **`sync -All` starts every `ready` host that is stopped, as `sync` does, and stops none.** From
  v0.08 a host it started and no live lease explains is stopped by the guard ([guard](#guard)), so
  a turn's close leaves its hosts to the guard. Until v0.08 is installed (#0186), a turn's close
  that synced every host stops them afterwards with `down -All` (D51), as the README's [A host's
  life](../README.md#a-hosts-life) says.
- **`sync -All` writes `system\` and builds the localswim CLI once**, in its one folder ([The
  operator's folder, one per command](#the-operators-folder-one-per-command)), in the part of the
  first host it syncs, and every later host's part copies the same files. Step 7's skip or build
  message prints in that first part alone. A build that fails fails that host's part, and every
  later host's part fails at the same step with the same message, without building again.
  **From v0.12 the CLI is built once per platform present among the hosts it syncs** (D94;
  architect, 2026-11-26, for v0.12-T01, pin P40): in the part of the first host of each platform,
  as `localswim-<os>-<arch>` beside the others, `localswim-windows-amd64.exe` for `windows/amd64`,
  whose sync is the Windows spec's, and every later host of that platform copies that build.
  **Each build prints its own `Building the localswim CLI for <os>/<arch>...` line**, in
  the part of the first host of its platform, before that build. The skip message prints once, in
  the first host's part, since a missing `go` or checkout skips every platform; and a build that
  fails fails that host's part and every later part of its platform alone, at the same step with
  the same message, without building again.
- **A failure on one host ends that host's part, and the command goes on to the next.** At the end,
  when any host failed, it prints `agentspace: <n> of <m> hosts failed.`, where `<m>` is the number
  of records and `<n>` of those that failed, and exits 1. **The exception is #0034's sign-in
  message, which ends the command at once**, since every later host's AWS call would fail the same
  way.
- **`down -All` stops a host whose provisioning run is still working on it**, and that run then
  fails at its next step. A turn's close (D51) comes after its hosts' runs are done.

### A host's platform and its names

**From v0.12 a host is keyed by its project and its platform** (D91): every lease of a project on
one platform lands on that platform's host, leases of different projects never share a host
(D25), and a project MAY hold up to three hosts, one on each supported platform, each made by its
first lease there and kept as D25 keeps one. **Every reason D25 gives for a kept host holds per
platform** (D91): an instance's architecture cannot change with its type, and a Windows host keeps
other sign-ins and another checkout than a Linux one.

- **The platforms are exactly `linux/arm64`, `linux/amd64` and `windows/amd64`** (D91, D98;
  architect, 2026-11-26, for v0.12-T01, pins P1 and P21), each matched exactly on the normalized
  platform. `windows/arm64` stays unsupported (D98), and an unsupported platform makes no host and
  has no host name.
- **A platform has two written forms** (architect, 2026-11-26, for v0.12-T01, pin P1). **Records,
  flags and messages hold the normalized platform**, `<os>/<arch>`, as lease-api.md normalizes
  `--platform`. **A name holds its name part**, the normalized platform with its one `/` written
  `-`: `linux-amd64`, `windows-amd64`. **`linux/arm64` never appears in a name.**
- **A host's name is `<project>` on `linux/arm64`, and `<project>.<os>-<arch>` on every other
  platform** (architect, 2026-11-26, for v0.12-T01, pin P12), such as `example.linux-amd64`.
  **Every per-host name but the stack's is built from it**: the host folder `hosts\<host name>\`,
  the operator alias and host-key name `agentspace-host.<host name>`, the operator certificate's
  key ID `operator-<host name>`, `guard.log`'s `host=` field, `-All`'s `Host` line, and the name a
  message gives the host ([Messages](#messages)). **Every `linux/arm64` name is unchanged, byte for
  byte**, `operator-<project>` included. The stack keeps D91's own form, since CloudFormation
  allows no `.` in a stack's name.
- **Every `linux/arm64` host keeps every name it had before v0.12** (D91), so no file of Terry's, no
  stack and no alias changes at the install: `agentspace-host-agentspace` stays agentspace's. **A host of any other platform carries its name
  part in each of its names:**

  | Name | `linux/arm64` (unchanged) | Any other platform |
  |---|---|---|
  | Stack (D44) | `agentspace-host-<project>`, swimcoach's included (D128) | `agentspace-<os>-<arch>-host-<project>` |
  | Operator alias and host-key name (D47) | `agentspace-host.<project>`, swimcoach's included (D128) | `agentspace-host.<project>.<os>-<arch>` |
  | Host folder (D48, D55), under `%USERPROFILE%\.agentspace\hosts\` | `<project>\` | `<project>.<os>-<arch>\` |
  | The operator certificate's key ID (D47) | `operator-<project>` | `operator-<project>.<os>-<arch>` |
  | The stack's tag, and its alarm's and instance's names | `project=<stack>`; `<stack>-idle-backstop`, as before v0.12 | The same, with this column's stack name |

  Their forms are [state.md, The host registry](state.md#the-host-registry)'s and [state.md, A
  host's folder](state.md#a-hosts-folder)'s, and this page uses them. **No two hosts' names can be
  equal** (D91): the platform goes before `-host-` in a stack's name, where no `linux/arm64` stack
  name has anything, and a project holds no `.`, so an alias's or folder's last `.` always starts
  the platform. **The longest stack name, `agentspace-windows-amd64-host-` and a project of 32
  characters, is 62 of CloudFormation's 128** (D91).
- **swimcoach's host on any platform is a host like any other** (D91, D128), with that
  platform's names, `agentspace-linux-amd64-host-swimcoach` among them. A command names one off
  `linux/arm64` `-Host swimcoach -Platform <platform>`, since `-Platform` needs
  `-Host` (architect, 2026-11-26, for v0.12-T01, pin P39).
- **A lease's alias does not change with its platform** (architect, 2026-11-26, for v0.12-T01, pin
  P7): it stays
  `agentspace-<project>-<first 8 hex digits of its ID>`, and its alias file's `HostKeyAlias` is the
  host-key name of its lease's host, from the table above ([state.md, A lease alias for a host](state.md#a-lease-alias-for-a-host)).
- **Everything the laptop keeps per host is kept per project and platform**: the record, the
  stack, the operator alias, the operator's key and certificate, the host key in agentspace's
  known-hosts file, the push stamp, and `provision.log` and `provision.lock` (D91). **One CA serves
  every host on every platform** (D50), and `guard.lock`, `guard.log` and the operator's folders
  stay one each.
- **The registry's order is the file's order, which is creation order** (architect, 2026-11-26,
  for v0.12-T01, pin P46). No sorting rule exists: a writer appends a new record at the end of
  `hosts.json` and never reorders the file, and `-All`'s parts, `status -All`'s report and the
  guard's steps and calls follow the file's order, as before v0.12.
- **What reads a host by its project reads it by its project and platform** (D91): a command's
  host ([From the command line](#from-the-command-line)), the ProxyCommand's
  ([From the ProxyCommand](#from-the-proxycommand); architect, 2026-11-26, for v0.12-T01, pin
  P8), `provision`'s record and its project
  list check ([provision](#provision)), `status -All`'s live leases ([status](#status)), and the
  guard's decision and horizon ([guard](#guard)). **A lease is its project's on its own
  platform**, its record's normalized `platform`: a project's live leases on one platform explain
  that platform's host alone, so a running `linux/amd64` host whose project holds only
  `linux/arm64` leases is unexplained (D91).

### The platform seam

**Each platform supplies its own steps through one seam, and every other step on this page is the
same on every platform** (D94, D96, D101). A command looks up its host's record, reads the host's
platform from it, and takes from the seam the rows below, and nothing else that differs. **The
architect pins the seam as code before T03**, as a trait in `agentspace-operator-api`, from this
table as T01 and T02 leave it (D101).

**`windows/amd64`'s column is the Windows spec's, E0.12-T02-S04**, written from the spike's record
(D100; [runs/e0.12-t01-s05.md](runs/e0.12-t01-s05.md)), and what each row's Windows step does on
the host is [Windows hosts](#windows-hosts)'. **The two Linux columns share every row but the
image, a new stack's instance type and `GOARCH`** (D94; architect, 2026-11-26, for v0.12-T01, pin
P41). **Each row is stated as its input, its output and its failure**, so the architect can pin it
as a method of the trait (architect, 2026-11-26, for v0.12-T02, pin P8): its input is the host's record and the
command's own inputs that the row names; its output is the value or the programs the row names;
and a row whose failure the cell does not name fails as the same step fails on Linux, with the same
message. The third row and the rows below the eighth are rows the Windows column needed and T01's
table did not have: each was a step this page stated once for "a Linux host", and each carries the label of the
Windows spec's choice it rests on (N3 to N23; architect, 2026-11-26, for v0.12-T02, pin P16).

| What the platform supplies | `linux/arm64` | `linux/amd64` | `windows/amd64` |
|---|---|---|---|
| **Its image parameter**: the `ImageId` a stack that `deploy` creates is given | The Ubuntu 26.04 LTS **`server-minimal`** `arm64` image that Canonical's public Systems Manager parameter `/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/arm64/hvm/ebs-gp3/ami-id` names (D183 M1), read exactly as `linux/amd64`'s is: one `ssm get-parameter --name <parameter>` (JSON), once, as the stack is created, and passed as `ImageId=<image>`; never passed again, so an update keeps its previous value and a live host keeps its image; the same two failure messages, and the image ID in no printed line. The full image's parameter (D111) is kept beside it in `agentspace-platforms`, as `LINUX_ARM64_FULL_IMAGE`, so a return to the full image is one line (D183 M2). **A build that names the minimal image MUST NOT be installed on the laptop before the keeper's live gate on a throwaway `linux/arm64` host has passed** (D183 M4; D184 L5, L6): until then the installed programs keep making new hosts from the full image. **A gate that fails MUST return this setting to `LINUX_ARM64_FULL_IMAGE` before any install** (D183 M2, M4). It replaces the template's default image, which named an image of one region only and is removed ([The stack](#the-stack); D111; D183 M1 to M4; dev lead, 2026-11-28, for v1.0-T00, pins L2 and L5) | The Ubuntu 26.04 LTS **`server-minimal`** `amd64` image that Canonical's public Systems Manager parameter `/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/amd64/hvm/ebs-gp3/ami-id` names (D183 M1), read with `ssm get-parameter` once, as the stack is created, and passed as `ImageId=<image>`; never passed again, so an update keeps its previous value and a live host keeps its image (architect, 2026-11-26, for v0.12-T01, pin P43). The full image's parameter (D91's reading, D94) is kept beside it in `agentspace-platforms`, as `LINUX_AMD64_FULL_IMAGE`, so a return to the full image is one line (D183 M2). **A build that names the minimal image MUST NOT be installed on the laptop before the keeper's live gate on a throwaway `linux/arm64` host has passed**, which stands for `linux/amd64` too (D183 M4; D184 L5, L6). **A gate that fails MUST return this setting to `LINUX_AMD64_FULL_IMAGE` before any install** (D183 M2, M4) | The Windows Server 2025 Datacenter English Full Base image (D97) that Amazon's public Systems Manager parameter `/aws/service/ami-windows-latest/Windows_Server-2025-English-Full-Base` names, read and passed exactly as `linux/amd64`'s is: input, the parameter's name; output, `ImageId=<image>`; failure, `deploy`'s step 3 messages for a failed or malformed read, before any call that changes anything (pin P43) |
| **A new stack's instance type, when `deploy` is given no `-InstanceType`** (architect, 2026-11-26, for v0.12-T01, pin P41) | None: the template's default, `m9g.xlarge`, `m`'s type in the `linux/arm64` map, applies, as before v0.12 | `m8a.xlarge`, `m`'s type in the EC2 driver's `linux/amd64` map (D94; [driver.md, Sizes and instance types](driver.md#sizes-and-instance-types)), passed as `InstanceType=m8a.xlarge` | `m8a.xlarge`, `m`'s type in the EC2 driver's `windows/amd64` map (D94, D101), passed as `InstanceType=m8a.xlarge`, last, as on `linux/amd64` |
| **A new stack's other creation parameters**, after `ImageId=<image>` and before `InstanceType` (N3) | None | None | `RootVolumeGiB=30`, the Windows image's own minimum (D97), then `HostOs=windows`, which picks the template's Windows first boot ([The template's Windows first boot](#the-templates-windows-first-boot)); each one argument. No failure of its own: a template that lacks `HostOs` fails `cloudformation deploy`, as any parameter it does not know does |
| **Its first-boot user data** | The template's, unchanged: it updates and upgrades packages, installs `git`, `tmux`, `jq`, `ripgrep` and `unzip`, adds `SshPublicKey` for `ubuntu`, and installs `CaPublicKey` with its sshd drop-in when it is not empty ([The stack](#the-stack)) | The same, since it names no architecture (D94) | The template's Windows branch, which `HostOs=windows` picks, run once by EC2Launch under Windows PowerShell 5.1 as SYSTEM ([The template's Windows first boot](#the-templates-windows-first-boot)). The operator passes nothing else for it |
| **Its bootstrap** | `box/bootstrap.sh`, carried in the operator, sent on one ssh's stdin and run by bash as `ubuntu` ([bootstrap](#bootstrap)) | The same (D94) | `box/windows/bootstrap.ps1`, carried in the operator: copied with one `scp` into the login user's home as `.agentspace-bootstrap.ps1`, then run under Windows PowerShell 5.1 with `-File` by one ssh, which removes the copy and exits with the script's status, never sent on stdin (finding 5 of the spike). A failed copy or a non-zero exit fails with `bootstrap`'s own message ([bootstrap on a Windows host](#bootstrap-on-a-windows-host)) |
| **Its sync** | `box/system` and the CA's public key staged at `.agentspace-system` in the login user's home (D181 H8) and installed by its `install.sh` as root, the patch wait, `CLAUDE.md` copied to `~/.claude/CLAUDE.md`, the localswim CLI built with `GOOS=linux` and `GOARCH=arm64` into `localswim-linux-arm64` and installed at `/usr/local/lib/localswim/localswim`, then the push ([sync](#sync)); the install warnings file a provisioning run's `resync` copies back, `/var/lib/agentspace/install-warnings` (D138 S1; [provision](#provision), step 7) | The same, but the localswim CLI is built with `GOARCH=amd64` into `localswim-linux-amd64` (D94) | `box/windows` and the CA's public key staged at `.agentspace-system` in the login user's home and installed by its `install.ps1`, the patch wait, `CLAUDE.md` copied to `.claude/CLAUDE.md` in that home, the localswim CLI built with `GOOS=windows` and `GOARCH=amd64` into `localswim-windows-amd64.exe` and installed at `C:\ProgramData\agentspace\localswim\localswim.exe`, then the push: the same nine rows, each with the same message and failure as Linux's ([sync on a Windows host](#sync-on-a-windows-host)); no install warnings file, so a `resync` copies nothing back (D138 S1) |
| **Its Session Manager document**, for `up`'s patch check, `sync`'s patch wait and the guard's horizon (architect, 2026-11-26, for v0.12-T01, pin P42) | `AWS-RunShellScript`, which runs as root ([Calls by command](#calls-by-command)) | The same | `AWS-RunPowerShellScript`, which runs its commands under Windows PowerShell 5.1 as SYSTEM (D96). **Every Run Command a Windows host gets MUST be sent as a JSON value of `--parameters`, `{"commands":["<command>"]}`, never the shorthand `commands=`**, the patch check and the horizon command included, so its quotes, brackets and commas reach the host whole (architect, 2026-11-26, for v0.12-T02, pins P17 and P18) |
| **Its login user**: the operator alias's `User` and the operator certificate's principal, from the host's platform and never stored in the registry or the alias (D95; architect, 2026-11-26, for v0.12-T01, pin P17) | `ubuntu` | `ubuntu` | `agent` (D95) |
| **Its remote command form**: how every remote command of `sync`, `bootstrap`, `grow` and the push reaches the host's login shell (N4) | The operator's own POSIX shell text, run by `bash` ([What the laptop sends](#what-the-laptop-sends)) | The same | `powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand <b64>`, the one form, whatever shell `DefaultShell` names at that moment ([The remote command on Windows](#the-remote-command-on-windows)). A command that would pass 8,191 characters is never sent: its script goes by `scp` and runs with `-File` |
| **Its patch check's question**, the command `up`'s wait and `sync`'s patch wait send (N6) | The question of [What up waits for](#what-up-waits-for), answered from `/run/agentspace/patched` and `agentspace-patch.service` | The same | A command that runs `C:\ProgramData\agentspace\agentspace-patch-check.ps1` under PowerShell 7, named by its full path, `C:\Program Files\PowerShell\7\pwsh.exe`, never `pwsh` by name (architect, 2026-11-26, for v0.12-T02, pin P18), and prints its one word, answered from the patch task and its markers ([The patch run and its restart rule](#the-patch-run-and-its-restart-rule)). It is sent to Run Command as a JSON value of `--parameters`, `{"commands":["<command>"]}`, as the horizon command is (pin P17), since the full path's quotes are read by the shorthand syntax. The answers and how they are read are unchanged |
| **Its patch messages**: the phase message of a `pending` answer, and the command named in the deadline's and a failed run's messages (N19) | `Patching Ubuntu (dist-upgrade, reboot if the kernel changed)...`; `journalctl -u agentspace-patch` | The same | `Patching Windows (Windows Update, restart if an update needs one)...`; `cat C:/ProgramData/agentspace/patch.log`, which both Git Bash and Windows PowerShell read |
| **Its horizon command**, the guard's send (N7) | Writes `/run/agentspace/lease-horizon` ([guard](#guard), step 7) | The same | Writes `C:\ProgramData\agentspace\lease-horizon` as the digits and an LF, or the digits alone, never with a CR, with `[IO.File]::WriteAllText` and the exact bytes (architect, 2026-11-26, for v0.12-T02, pin P12; [The horizon on a Windows host](#the-horizon-on-a-windows-host)). It is sent to Run Command as a JSON value of `--parameters`, `{"commands":["<command>"]}`, never the shorthand `commands=`, so its brackets, commas and quotes reach the host whole (architect, 2026-11-26, for v0.12-T02, pin P17). Its failure is the guard's failed send, as on Linux |
| **Its online grow**, `grow`'s remote step (N4) | Grows the root partition and filesystem ([grow](#grow), step 3) | The same | Extends the `C:` partition, and its NTFS filesystem with it, to the largest size it supports ([grow on a Windows host](#grow-on-a-windows-host)) |
| **Its push's zone and remote half** (N17, N23) | An IANA name, converted from the laptop's zone ([The time zone](#the-time-zone)); the half of [What the host does](#what-the-host-does) in a POSIX shell | The same | The laptop's Windows zone ID itself, checked by its own pattern and never converted (D96); the same half under Windows PowerShell 5.1, the zone set with `Set-TimeZone` ([The token push to a Windows host](#the-token-push-to-a-windows-host)) |

- **What the seam leaves shared, on every platform:** the command line and its checks; the host
  registry, its lock and its order; a host's names, by [A host's platform and its
  names](#a-hosts-platform-and-its-names)' rule; the one template and every parameter but the image,
  a new stack's type and `windows/amd64`'s two other creation parameters; the CA; the operator's
  key, certificate and alias file, whose `User` and principal are the seam's login user row; the
  ProxyCommand's lookup and its tunnel, `AWS-StartSSHSession`, which is the same document on every
  platform, so the seam has no row for it; the laptop's side of the token push and its stamp, but
  for the zone's form, which is the push's row; the guard's decision; and every AWS call's form.
- **Every step this page states for "a Linux host"**, the patch check's question, `grow`'s remote
  step, the push's remote step and the horizon's remote command among them, is both Linux columns'
  step, and [Windows hosts](#windows-hosts) states `windows/amd64`'s, each through its row above.
- **The image ID is set when the stack is created and never changed by a later `deploy`**
  (architect, 2026-11-26, for v0.12-T01, pin P43): an update passes no `ImageId`, so the stack
  keeps its previous value, since a kept host patches itself (D46). **The resolved ID MUST NOT be
  printed unmasked or written to the repository**: no message of the operator's holds it, a check
  or a run record that captures `cloudformation deploy`'s output or the stand-in's arguments masks
  it as it masks an instance ID ([Messages](#messages)), and it is never committed. **From
  v1.0-T00 this holds on every platform, `linux/arm64` included** (D111; dev lead,
  2026-11-28, for v1.0-T00, pin L2): a stack `deploy` creates is given its platform's image, and a
  stack it updates is given none, so an update changes no stack's image.
- **Why the image is read once**: the template's `ImageId` MUST NOT
  change on a live stack, since a change replaces the instance and destroys its disk
  ([The stack](#the-stack)). A dynamic reference to the public parameter in the template, or a
  parameter typed to read it, would be resolved again at each update of the stack, and would
  replace a host's instance the first time Canonical published a newer image. So the
  operator reads the parameter's value once, when it creates the stack, and every later `deploy`
  keeps that `ImageId` by its previous value, as every parameter is kept on an update. A host
  is then pinned to the image it was made from, and patches itself at every boot (D46).
- **Why the template has no default image** (D111; dev lead, 2026-11-28, for v1.0-T00, pin L5): an
  image ID exists in one region only, so a default named an image of the old region that no stack in
  us-east-2 could start from. With no default, every stack `deploy` creates is given its platform's
  image, and a creation without `ImageId` is refused by CloudFormation, never served by an image of
  another region.
- **Why a new `linux/amd64` stack is given a type** (architect, 2026-11-26, for v0.12-T01, pin
  P41): the template's
  default, `m9g.xlarge`, is a Graviton type, which cannot start an `amd64` image, so a stack
  created on `linux/amd64` with no type would fail. `m8a.xlarge` is the default size's type in
  that platform's map, as `m9g.xlarge` is in `linux/arm64`'s (D65, D94), so a host made with no
  type meets the default size. The operator still maps no size to a type (D67): this is the one
  type per platform the template's default stands for on `linux/arm64`.
- **The template's `HostName` has no default** (D128, which ends D44's `HostName` default and its
  rule that one stack's change set stays empty; pin P6): every stack `deploy` creates is given
  `HostName=<stack>`, and an update passes no `ImageId` and no new parameter.
- **D120 changes the role once, and every stack's change set with it** (D121, Q6; E1.0-T00-S03,
  #0287): the first `deploy` of each stack after the install that carries the role's
  `cloudwatch-agent-metrics` statement ([The stack](#the-stack)) changes the `Role` resource's
  `Policies` alone, modified in place with no replacement, and nothing else; **every later `deploy`
  of that stack MUST be empty again**.

### Which checks show it

**Every behavior v0.07 adds to this page is shown either by a conformance case, against stand-ins,
in E0.07-T04-S02, or by a live check in E0.07-T05-S01** (D53, D55), as the coverage reading for
v0.07-T01 found. A stand-in cannot show a real key exchange, sshd's trust of the CA, a real
instance or a real Session Manager session; and `go` and `ssh-keygen` have no seam
([Q30](#open-questions)).

**From v1.0-T05 every row of this section's tables that names the original host, its record, its stack, its
`agentspace` alias, its push stamp or its deploy is history** (D128): it records what a story of
its release showed, E1.0-T05-S01 removed the original host's code and its cases, and no such row binds a
program or names a check that still runs.

| Behavior | Shown by |
|---|---|
| The command line: `-Host`'s and `-All`'s forms, every new usage error and host check in its order, and every help text byte for byte | Conformance case, E0.07-T04-S02 |
| Every command line without `-Host` acting on the original host exactly as before, each existing case passing with `hosts.json` seeded where the instance-ID cache was. **From v1.0-T04 every such line is refused by the last check, each with its message, nothing started and no file read** (D128) | Conformance case, E0.07-T04-S02; from v1.0-T04, E1.0-T04-S01's |
| `-Host` picking its host's stack, instance ID and alias for `up`, `down`, `status` and `grow`, and its start and wait (one path or two) | Conformance case, E0.07-T04-S02 |
| `sync -Host` and `bootstrap -Host` naming the host's alias, `agentspace-host.<project>`, in every ssh and scp they start | Conformance case, E0.07-T04-S02 |
| `-Host swimcoach` finding swimcoach's record (D128): an ordinary record acted on as any host, `agentspace-host-swimcoach` and `agentspace-host.swimcoach` among its names. Until v1.0-T04 `-Host swimcoach` was the same as no `-Host` | Conformance case, E0.07-T04-S02; from v1.0-T04, E1.0-T04-S01's |
| `up -Host <project> -Alias <alias>`: the host's instance ID and push stamp, and the push's ssh naming `<alias>`; a signing failure warned with its cause, and exit 0 | Conformance case, E0.07-T04-S02 |
| A leftover `instance-id.json` ignored: a command reads its host's instance ID from the registry or the stack, never from the file, and leaves the file as it was | Conformance case, E0.07-T04-S02 |
| `hosts.lock` held by the check past its 30 seconds: a command that would write the registry fails with the lock's message and writes nothing | Conformance case, E0.07-T04-S02 |
| A project list that is not valid: `provision` for a project with no record fails with the list's message; `provision -Host swimcoach` and a run for a project with a record go on | Conformance case, E0.07-T04-S02 |
| A project with no record refused by every command but `provision`; `provision` refusing an unlisted project and writing nothing | Conformance case, E0.07-T04-S02 |
| The host registry: missing read as the original host, and from v1.0-T04 as no records (D128); the first write holding the original host's record, and from v1.0-T04 only the record it adds; an invalid file failing with its name; a missing instance ID read from the stack and written; `deploy`'s removal and write | Conformance case, E0.07-T04-S02 |
| `deploy -Host`'s `cloudformation deploy` arguments: the existence check first; for a new stack, the stack's name, its tag, `SubnetId` and `VpcId` alone of `stack-parameters.json`, `SshPublicKey`, `HostName`, and `CaPublicKey` with no comment; for an existing stack, no parameter at all; the original host's passing every member of the file and neither `HostName` nor `CaPublicKey`, and from v1.0-T00 `ImageId` after them when it creates the stack (pin L3), and from v1.0-T04 `HostName=<the original host's stack>` before `ImageId` when it creates it (D128) | Conformance case, E0.07-T04-S02 |
| The existence check's `StackStatus`, through the stand-in `aws` (P17 and P19, architect, 2026-11-20, for v0.07-T01): `REVIEW_IN_PROGRESS` takes the create path, with the creation parameters; `ROLLBACK_COMPLETE` fails with the delete message, before any `cloudformation deploy`, and `provision` then records `failed` for a host that was never `ready` and leaves a `ready` host `ready`, the message in its log; a `*_IN_PROGRESS` status fails with the try-later message the same way; from v1.0-T00 the original host's `deploy` makes the same check (pin L3) | Conformance case, E0.07-T04-S02 |
| `stack-parameters.json` naming `HostName` or `CaPublicKey`, and from v1.0-T00 `ImageId` (pin L4), refused for the original host and for a new host; one lacking `SubnetId` or `VpcId` refused for a new host's stack before any call that changes anything, and not for an existing one | Conformance case, E0.07-T04-S02 |
| `-InstanceType`: its form, its two host checks in their order (another command; `deploy` without `-Host` or with `-Host swimcoach`), and `deploy -Host <project> -InstanceType <type>` passing `InstanceType=<type>` alone to an existing stack, and with the creation parameters to a new one | Conformance case, E0.07-T04-S02 |
| The operator's folder per command: `deploy`, `sync` and `provision` each writing into a new `operator\<hex>\` folder that their stand-in `scp` and `aws` see named, never one another's, and removing it as they end, after a failure too; a folder that cannot be written failing with its name | Conformance case, E0.07-T04-S02 |
| The 24-hour sweep: a `<hex>` folder created more than 24 hours ago removed by the next command that makes its own, a younger one and a folder of another name left | Conformance case, E0.07-T04-S02, with the folders' creation times set by the test |
| The ProxyCommand writing a missing `instance_id` into its host's record and nothing else, and leaving a record that holds one unchanged | Conformance case, E0.07-T04-S02 |
| Every command given `-Host` for a host that is not the original host, `status` and `down` included, signing a fresh certificate; `status -Host` and `down -Host` signing after their own work | Conformance case, E0.07-T04-S02 |
| `deploy -Host` creating a stack, and the host coming up from it | Live check, E0.07-T05-S01 |
| The original host's stack's change set being empty (D44) | Live, by the template's story, E0.07-T01-S05 |
| `-All` on `status`, `down` and `sync`: the order, the `Host` lines, the skips, going on past a failed host, the closing count, and the sign-in failure ending it; `status -All` and `down -All` signing nothing and writing no alias, with no CA in the throwaway home; `sync -All` writing `system\` and building once | Conformance case, E0.07-T04-S02, for the calls; `sync -All`'s copies to real hosts by the live check, E0.07-T05-S01 |
| `bootstrap`: its ssh's arguments, the script's bytes on its stdin, and its failure message | Conformance case, E0.07-T04-S02 |
| `bootstrap` installing the toolchain, and a second run changing nothing that matters | Live check, E0.07-T05-S01 |
| `provision`: its steps in order, every record it writes (`creating`, `ready`, `failed`, `last_attempt_at`, a kept `instance_id`), its log lines, a failed step's line carrying the program's error text, `place_pending` called after `ready` with its `place done` and `place failed` lines and its failure warning, and the sign-in line for a host that was not `ready` and never for the original host or a `ready` host | Conformance case, E0.07-T04-S02, with a seeded lease state file |
| `provision`'s first steps in order: the `-Host` checks, then an unlisted project with no record refused with no log, no host's folder and no record; then the log opened; then the lock. A held `provision.lock` gives one `run failed` line in the log, exit 1 and no record written; a folder at the log's path gives exit 1, no record and no lock taken | Conformance case, E0.07-T04-S02 |
| `place_pending` as [driver.md, place_pending](driver.md#place_pending) gives it, by its effects: a killed placement's leftover files removed first, a lease released meanwhile never placed, a lease that fails left `pending` with its failure logged and the others placed, and every lease left `pending` when the ProxyCommand program is missing beside the operator (P14 and P16, architect, 2026-11-20, for v0.07-T01; architect, 2026-11-21, for v0.07-T04) | Conformance case, E0.07-T04-S02, with a seeded lease state file, and the operator run against the original host from a folder without `agentspace-ssh-proxy.exe` for the last |
| `place_pending` takes the lease state lock once per lease, which no program a case starts can see (architect, 2026-11-21, for v0.07-T04) | Crate test, `agentspace-driver-ec2` (`tests\pending_place_pending.rs`) |
| The ready-host rule: `provision` on a `ready` record writing only `last_attempt_at` at its start, keeping `ready` on success with a learned `instance_id` written, and keeping `ready` with the failure logged when a step fails | Conformance case, E0.07-T04-S02 |
| `provision`'s step 3 and step 8 failing on the registry (`hosts.lock` held past its 30 seconds, a write that fails): `run failed` or `record failed` logged, the record left as the section says, exit 1 | Conformance case, E0.07-T04-S02 |
| `provision` making a real host; a detached run outliving the lease command that started it, with its own lines written by the run into `provision.log`, each failed step's line holding the program's own error text | Live check, E0.07-T05-S01 |
| A detached run's environment: the four variables passed, `USERPROFILE` and the relative folders made full, `AGENTSPACE_PROXY_COMMAND` exactly as set, each of the three absent when the lease CLI lacked it, and no seam variable; `AGENTSPACE_PROVISION_CMD` naming the program started | Conformance case of the lease CLI, E0.07-T04-S01, with a stand-in run program that records the names of the variables it got and the values of the four named ones alone, since a test never records the values of a whole environment (AGENTS.md) ([driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run)) |
| The operator's alias file: its bytes, the `Include` line, a foreign file refused, and a lease's release or overwrite leaving it | Conformance case, E0.07-T04-S02 |
| The operator's alias refused when `agentspace-ssh-proxy.exe` is not beside the operator: the command fails with its message, and starts no ssh | Conformance case, E0.07-T04-S02, with the operator run from a folder without it |
| The operator's certificate's fields, read with `ssh-keygen -L` against a throwaway CA | Conformance case, E0.07-T04-S02 |
| A new host accepting the operator's certificate, and its key accepted on first use into agentspace's known-hosts file | Live check, E0.07-T05-S01; a case shows only that the operator never writes the file |
| The ProxyCommand's host: no argument, a host alias, a lease alias of a `ready` host, of a host that is not `ready`, an unknown alias, an invalid lease state file, and an invalid registry | Conformance case, E0.07-T04-S02 |
| The push stamp per host, the original host's staying where it was | Conformance case, E0.07-T04-S02 |
| A lease alias reaching the new host; a swimcoach lease connecting to the original host as before | Live check, E0.07-T05-S01 (D53) |
| `sync` on a new host: the copies, the install and the CA it trusts | Live check, E0.07-T05-S01 |
| The laptop's AWS sign-in needing no new permission (D44) | Live check, E0.07-T05-S01, by its run with today's sign-in |
| Every command with `-Host` started from Git Bash (#0027) | Live check, E0.07-T05-S01 (D55 carries #0027 there) |

**Every behavior v0.08 adds to this page, or changes on it, is shown by a conformance case against
stand-ins in E0.08-T04-S01 (the keeper's start of the guard in E0.08-T04-S03), by a test of a crate
or of `box/tests`, or by a live check of D62's in E0.08-T05-S01, E0.08-T06-S01 (the original host) or
E0.08-T06-S02 (agentspace's host)** (D62, D63). No stand-in can show a host stop, a real Run
Command or a real session, and the suite has no fake clock, so the grace's timing is a live check.
**Where a stand-in cannot show a behavior, such as a time format at a chosen hour or a shell
command's answer under a stand-in `systemctl`, a crate's test or the builder's own test of the
text is accepted in place of a case**, and the row names it.
A case that runs the operator against stand-ins seeds the lease state file in its throwaway home's
state folder, with times set relative to the real clock, and never reads Terry's real files.

| Behavior | Shown by |
|---|---|
| The command line: `guard` accepted, with `-Quiet` alone; `guard -Host` refused by check 1 with its message, `ca`'s unchanged byte for byte; `guard -All`, `-Alias` and `-InstanceType` refused with their messages; `guard -GiB 5` checked for form and ignored; the two command-list messages naming `guard`; the top level's, `guard`'s, `status`'s, `grow`'s and `sync`'s help byte for byte (`conformance/operator/test-unmet-usage-help.ps1`'s copies updated) | Conformance case, E0.08-T04-S01 |
| `grow -GiB 0`, `-0`, `+0`, `-1` and `-2147483648`: exactly the refusal message on stderr, nothing on stdout, exit 1, no AWS call at all (no `ec2 modify-volume` counted), no ssh, nothing written in the home; with `-Host agentspace`, no key, certificate or alias written either. **`conformance/operator/test-unmet-commands.ps1`'s `-GiB 0` case, which the AWS stand-in's model of EC2's refusal served, and its `-GiB -1` case, which asks EC2 for the size less 1, were rewritten to the refusal by E0.08-T03-S02 (#125), and stay beside these new cases** (D61; P7, architect, 2026-11-21, for v0.08-T01; #0182; the overlap kept by the architect, 2026-11-22, for v0.08-T04). **The refusal with `USERPROFILE` unset is the operator crate's test** (`grows_gib_refusal_is_a_usage_error_that_needs_neither`), since the harness never runs a program with it unset | Conformance case, E0.08-T04-S01 |
| `grow -GiB 1` asking EC2 for the size plus 1; the refusal's place in the order (`grow -Alias x -GiB 0`, `grow -All -GiB 0`, `grow -InstanceType m9g.xlarge -GiB 0` each giving its own message, `grow -Host nobody -GiB 0` and `grow -GiB 0` with `USERPROFILE` unset giving the refusal, `grow -GiB 0 -h` grow's help); `status -GiB 0`, `down -GiB -5` and `sync -GiB 0` not refused | Conformance case, E0.08-T04-S01 |
| `status -All`'s `Leases` line for every host: `pending` and unexpired `ready` leases counted; an expired `ready`, a `released` and an `unsatisfiable` lease not counted; another project's leases not counted, the project compared exactly; the original host counting swimcoach's; a `creating` host with no instance ID showing its count after `Instance  none recorded` | Conformance case, E0.08-T04-S01 |
| `status -All`'s `Guard` line, its padding and its time in the laptop's zone, read by the case from the same system: from the launch time, from a released lease's `released_at` and from an expired lease's `expires_at`, each when it is the later; an `unsatisfiable` lease adding no end; a past-due host showing the report's minute (the case accepts that minute or the next); no `Guard` line for a host a live lease explains, for a `stopped`, `stopping` or `pending` host, or for `Instance  none recorded` | Conformance case, E0.08-T04-S01, with launch and lease times relative to the run's time so the stop time falls inside the grace |
| `status -All` over a missing lease state file, one that is not valid, one holding two records with one `id`, a folder at its path, and one that cannot be opened: each with every host's five lines and no `Leases` or `Guard` line, the lease state file's message once, on the stream the host lines go to, after the last host and before any closing count (`the file does not exist` for the missing one, architect, 2026-11-21, for v0.08-T01, pin P24), the exit code the one the host lines alone give, 0 when every host's part passed and 1 when one failed, and the same AWS calls (P18, architect, 2026-11-21, for v0.08-T01; architect, 2026-11-21, for v0.08-T01, pin P25); `AGENTSPACE_STATE_DIR` moving it; a running unexplained host with no `LaunchTime` failing its part alone; the same AWS calls as before v0.08; the file's bytes unchanged; a run finishing while the case holds the lease state lock; the lines, the lease state file's message among them, printed whatever `-Quiet` says; #0034's message ending it with the lease state file's line unprinted | Conformance case, E0.08-T04-S01 |
| `status` and `status -Host` printing the five lines alone, with a lease state file that is not valid in the home; `status -All`'s `Leases` and `Guard` lines shown by `conformance/operator/test-unmet-status-leases.ps1`; `test-unmet-host-commands-all.ps1`'s `status -All` reports, in homes with no lease state file, gaining that file's one line instead, as E0.08-T03-S02 (#125) left them (row corrected by the architect, 2026-11-22, for v0.08-T04) | Conformance case, E0.08-T04-S01 |
| `provision`'s step 10 line, `If the project has no GitHub token stored (agentspace-operator github-token), sign gh in on this host once, by hand, under a lease: see "Signing in on a new host" in the agentspace README.`, byte for byte, as the run's last line for a host that was not `ready`, and never for the original host or a `ready` host (P20, architect, 2026-11-21, for v0.08-T01) | Crate test of `agentspace-sync`, E0.08-T03-S05 (#0181), which builds the line and changes the crate's tests that assert v0.07's; conformance case: `conformance/operator/test-unmet-host-provision.ps1`'s expected line, changed by E0.08-T03-S05 itself (#123) so main's suite stayed green at its merge (architect, 2026-11-22, for v0.08-T03), not by E0.08-T04-S01 as first planned |
| The 12-hour form at every hour: `12:05am` after midnight, `11:59am`, `12:00pm`, `1:07pm`, the minute rounded up, and a date on each side of a daylight saving change | Crate test, E0.08-T03-S02, over the formatting function with fixed times and zones, since a case cannot choose the hour of its run |
| `guard.lock` held by the case: exit 0, nothing on stdout or stderr, no line in `guard.log`, no call the stand-in records; `guard.lock` that cannot be taken (a folder at its path): exit 1, its message, its `failed step=lock` line, no AWS call | Conformance case, E0.08-T04-S01 |
| The host registry missing (the original host alone; from v1.0-T04 no hosts, no AWS call and exit 0, D128) or not valid (`failed step=hosts`); `AGENTSPACE_STATE_DIR` moving the lease state file and not `hosts.json`, `guard.lock` or `guard.log` | Conformance case, E0.08-T04-S01 |
| The lease state file missing, not valid, and holding two records with one `id`, each with a running host the leases would leave unexplained and past its stop time: the lease state file's message on stderr (`the file does not exist` for the missing one), exactly one `failed step=leases` line in `guard.log` with no `host=` field, no AWS call the stand-in records (so no `ec2 stop-instances` and no `ssm send-command`), and exit 1 (D36; P18, architect, 2026-11-21, for v0.08-T01) | Conformance case, E0.08-T04-S01 |
| A `ready` record with no instance ID read from its stack, `hosts.json`'s bytes unchanged after the run; a `creating` or `failed` record with none skipped with no call; a stack read that fails giving that host's `failed step=instance` line while the others are guarded | Conformance case, E0.08-T04-S01 |
| One `ec2 describe-instances` per run, its filter naming every ID in the registry's order; none when no host has an ID; its failure, and an answer that is not JSON, giving `failed step=describe`, no stop, no send, exit 1; a host missing from the answer giving its `failed step=instance` line while the others are guarded; a running host with no `LaunchTime`, explained by a live lease or not, giving its `failed step=instance` line at its place in the registry's order, no stop and no send | Conformance case, E0.08-T04-S01 |
| The decision, against seeded leases and launch times: a `ready` lease explains its host (no line, no stop); so does a `pending` one; a released lease's end, an expired lease's `expires_at` and a lease released after it expired (its `expires_at`) as the last lease end (P11); an `unsatisfiable` lease ignored; a project with no lease counted from `LaunchTime`; the later of `LaunchTime` and the last lease end as `since=`; before the stop time an `unexplained ... stops=` line and no stop; at or after it one `ec2 stop-instances` and a `stopped since=` line; a host not `running` getting no line, no stop and no send; the original host decided like any host | Conformance case, E0.08-T04-S01 |
| A due host whose `provision.lock` the case holds: not stopped, its `unexplained ... provisioning=running` line, its horizon still sent; a missing `hosts\<project>\` folder or lock file read as free, and not created; a folder at the lock's path giving `failed step=lock` and no stop | Conformance case, E0.08-T04-S01 |
| The horizon: one `ssm send-command` per running host the run did not stop, every run, with the comment `agentspace guard: lease horizon`, the document `AWS-RunShellScript`, and the expected Unix seconds as one word of the command: the latest live `expires_at`; the run's time for a project whose only live leases are `pending` (P10); else the last lease end; else `LaunchTime`; never earlier than `LaunchTime` (P12); no comma, bracket or equals sign in the command; no `ssm get-command-invocation`; a send that fails giving `failed step=horizon` and exit 1, and the next run sending again; a sent horizon logging nothing | Conformance case, E0.08-T04-S01 |
| A stop that fails: `failed step=stop`, the run going on, the host sent its horizon, exit 1, and `agentspace: <n> of <m> hosts failed.` last; #0034's sign-in text from the stand-in at each call in turn (stack read, `describe-instances`, a stop, a send): its message, one `failed step=<step>` line with no `host=`, no later call, exit 1, a stop already requested left standing | Conformance case, E0.08-T04-S01 |
| `guard.log`'s bytes: UTF-8 without a byte order mark, LF endings, each line's exact form and field order, `host=` on host lines alone, `<time>`, `since=` and `stops=` in UTC whole seconds, `reason=` last with control characters as `?`; nothing for an explained host or a sent horizon; `guard.log` that cannot be written (a folder at its path): the run's stops and sends made as without it, the "Cannot write the guard's log" message once, exit 1 | Conformance case, E0.08-T04-S01 |
| `guard`'s stdout always empty; its progress lines and closing line on stderr without `-Quiet`, `<h:mm><am\|pm>` in the laptop's zone; none of them with `-Quiet`, the failures and the count line still printed, the log the same either way | Conformance case, E0.08-T04-S01 |
| What the guard never does: no ssh or scp started (a stand-in `ssh` set and never called), no `operator\` folder, no key, certificate or alias written with no CA in the throwaway home, no `hosts.lock` or `leases.lock` created, `leases.json` unchanged | Conformance case, E0.08-T04-S01 |
| The keeper starting `guard` at its first pass and at most once every 300 seconds, never while `guard.lock` is held, with the environment P4 gives, `AGENTSPACE_GUARD_CMD` naming the program | Conformance case of the keeper, E0.08-T04-S03, with a stand-in guard program that records the names of the variables it got and the values of the named ones alone (AGENTS.md) ([keeper.md, Starting the guard](keeper.md#starting-the-guard)) |
| `sync`'s patch wait in its place: after row 4 and before row 5, its calls in order (`ssm describe-instance-information`, then `ssm send-command` with the comment `agentspace sync: patch check`, then `ssm get-command-invocation`), with no `ec2 describe-instances` of its own, and no wait when row 4 fails; its messages, `Checking that <id> has finished this boot's patch run...` and `Patched: <id>`; `pending` then `patched` printing the patching message once | Conformance case, E0.08-T04-S01, through the stand-in `aws`, `ssh` and `scp`, ordered by their logs' times |
| `patched` after a reboot: the wait through it (`Online`, `pending`, not `Online`, a failed `ssm send-command`, `Online`, `pending`, `patched`), each phase message printed again when it changes, `Patched: <id>` once, rows 5 to 9 run and exit 0; only `patched` and `failed` ending it (`unknown`, an empty answer, an unexpected answer, an invocation ended in `Failed`, its output `failed` included, and 20 polls without an end each keeping it waiting); a host launched more than 20 minutes ago still asked; #0034's sign-in failure at `ssm send-command` failing `sync` at once and ending `sync -All`; a failed `ssm describe-instance-information` failing `sync`; `-Quiet` and `sync -All` | Conformance case, E0.08-T04-S01, with a stand-in `aws` whose answers change from call to call |
| A `failed` answer (P21): after `pending`, and as the first answer, the wait ending at that answer with no further `ssm` call, the warning `agentspace: The patch run on <id> failed; sync goes on without it. Check: ssh <alias> journalctl -u agentspace-patch` exactly, once, on stderr, `<alias>` being the host's operator alias (D128); no `Patched` line; rows 5 to 9 run; `sync` exiting 0 when nothing else failed, and 1 when a later row fails, with that row's message last; the warning withheld by `-Quiet`, the exit code the same; `sync -All` not counting the host as failed; `provision`'s step 6 logging `sync done; the patch run failed, see the host's journal` exactly, the host recorded `ready`, and the run exiting 0; `up` on a host launched less than 20 minutes ago ending its wait at `failed` with `Ready: <id>` and no other message | Conformance case, E0.08-T04-S01, with a stand-in `aws` whose answers change from call to call |
| The patch check's command answering `failed` for a unit in systemd's `failed` state without a start job queued, `pending` for one with a start job queued, `pending` for an enabled unit otherwise, and `unknown` for one not enabled | A test of the command's text by its builder, E0.08-T03-S05 (#0181), run under bash with a stand-in `systemctl` first on `PATH` |
| A `failed` unit with a start job queued answering `pending` on a real host (architect, 2026-11-21, for v0.08-T01, pin P24): `systemctl kill agentspace-patch.service` while its run is under way on agentspace's host, `failed` answered by the patch check, then `sync`, its install starting the run again, and its patch wait not ending on the stale failure | Live check, E0.08-T05-S01, on agentspace's host |
| A run that never finishes: `pending` answered until the wait's 30-minute deadline, then its exact message, with the host's alias for a host that is not the original host, exit 1, and no row 5; `provision`'s and `deploy`'s step 6 making the wait's calls, and a provisioning run whose wait runs out logging `sync failed reason=<id> did not finish its patch run within 30 minutes; ...` | Conformance case, E0.08-T04-S01, the deadline run only when asked for, as `test-unmet-start-paths.ps1`'s `deadline` is: it waits the real 30 minutes (about 32), since no seam shortens it |
| #0163: the install starting `agentspace-patch.service` with no marker, `Patch run: started for this boot, as /run/agentspace/patched is missing`, and `sync` waiting for it and going on with no 15-minute wait; `provision -Host agentspace`'s patch step the same; a `sync` while the run is under way issuing the same `systemctl start --no-block`, printing `Patch run: already running this boot; not started again`, and the start merging into the run's job, no second run in the unit's journal | Live check, E0.08-T05-S01, on agentspace's host with this boot's `/run/agentspace/patched` removed by hand first (D61's change); no new host is made in v0.08 |
| The install starting nothing when the marker exists, with `Patch run: finished this boot; not started again`; a patch reboot during the wait, if the run asks for one, which T05 cannot force (its record says whether it did) | Live check, E0.08-T05-S01, by `sync` on both hosts |
| #0166: `/etc/environment`'s `PATH` lines as [What sync installs](#what-sync-installs) gives them, its other lines kept, the `Installed:` line's `(added)` then `(already there)` at a second `sync`, and `ssh <alias> 'command -v rustc cargo codex claude gh'` finding all five | Live check, E0.08-T05-S01, on both hosts after their `sync` (D62); the edit's edges by S05's own test of `install.sh`, where it has one |
| The idle check with no usable horizon (missing, empty, a folder, non-digits, a CR, 16 digits): D11's rule alone, CPU work keeping the host up; past `<h>` plus 60 times `<g>` with no session, no patch run and CPU busy, the exact `Past lease horizon <h:mm><am\|pm> plus <g> min with no session; powering off` line and one `systemctl poweroff`; one second before it, D11's rule; a session past the horizon keeping the host up with its `Active:` line; a patch run past the horizon, with no session and CPU busy, holding the host up with `Active: Patching` (P9); `HORIZON_GRACE_MINUTES` read from the settings file, 15 when it is not set, and an invalid one warned and replaced by 15; `date` unable to format giving `@<h>`; D11's rule, its lines and its limits are retired by D153 F14 and D156 T8, and the proof stop's cases replace them (E1.05-T01-S02) | `box/tests` case, E0.08-T01-S05's test of the idle check, with the three seams and stand-ins on `PATH`; run against T03's build by E0.08-T04 |
| The check on a host with no seam set: the laptop away, a CPU-busy process left on agentspace's host, the keeper stopped, and the host powering itself off past its horizon plus the grace, its journal holding the line | Live check, E0.08-T05-S01 (D62, "The laptop away") |
| `/run/agentspace/lease-horizon` on a real host after a guard run: one line of digits and an LF, root-owned, 0644; the command's comment in Session Manager's history; the real AWS CLI accepting the filter form of `ec2 describe-instances` and the command's `--parameters` | Live check, E0.08-T05-S01, read over ssh on agentspace's host |
| The alarm: `Period` 3600, `EvaluationPeriods` 24 and the description; the original host's stack's change set holding only the alarm's modification | The template's story, E0.08-T01-S04, read live before its merge; deployed, and the alarm read back, by E0.08-T05-S01 (D62, "The alarm") |
| The laptop's AWS sign-in needing no new permission for the guard | Live check, E0.08-T05-S01, by its run with today's sign-in |
| #0167: no push at a start with a current stamp, through `up` and through the ProxyCommand; one `The host is ready.` from a ProxyCommand connection whose push is due; two with `AGENTSPACE_DIAGNOSTIC` set; a push that fails still showing its ssh's error lines; a person's `up` whose push is due still printing the nested line | Conformance case, E0.08-T04-S01 (P14, architect, 2026-11-21, for v0.08-T01), with a stand-in `ssh` that runs the ProxyCommand program nested before it answers as the host; the push's stderr choice by unit tests of `agentspace-push` and `agentspace-ssh-proxy`, E0.08-T02-S04 (#0176) |
| A host `stopped` within D56's bound after its project's last live lease is released, measured from `released_at`; the same after a lease with a short TTL expires, measured from its `expires_at`; a quiet held lease, with no session but the holder's and no CPU work, keeping its host past the grace; a new lease's first connection starting the stopped host, the time to a prompt recorded (D62); `status -All`'s `Leases    <n> live` matching the leases held before and after each | Live check, E0.08-T06-S01 (the original host) and E0.08-T06-S02 (agentspace's host) |
| A host started with `up -Host agentspace` and no lease: reported by `guard.log`'s `unexplained` line and by `status -All`'s `Guard` line at the same time, then `stopped` within the bound | Live check, E0.08-T06-S02 (agentspace's host only; D62, "Unexplained"); instance and volume IDs masked in the record |
| A send to a host whose Session Manager agent is not yet online failing, and the next run's send reaching it | Live check, E0.08-T05-S01 or E0.08-T06, by `guard.log` over a host's start; not required by D62, recorded where it is seen |
| The real AWS CLI's text for an expired sign-in caught by the sign-in test | Not shown: [Q26](#open-questions) stays open |

**Every behavior v0.09 adds to this page, or changes on it, is shown by a conformance case against
stand-ins in E0.09-T04-S02, by a test of a crate, or by a live check of D70's in E0.09-T05-S01, on
agentspace's host** (D70, D71). **No stand-in can show a host's type change** (D70): a stand-in
`aws` shows the arguments the operator passes and the answers it reads, and only a live check shows
CloudFormation changing the instance's type and the host coming back at it. Every case runs in a
throwaway home with a seeded host registry and, for `provision`, a seeded lease state file whose
times are set relative to the real clock, and never reads Terry's real files (AGENTS.md).
conformance.md's coverage table is read for every "None" these rows change (D70). **Two of
v0.07's rows above are superseded in part**: the `-InstanceType` row in its second host check,
since from v0.09 `deploy -InstanceType` without `-Host` or with `-Host swimcoach` is accepted; and
the `deploy -Host` arguments row in "the original host's passing every member of the file", since the original host's
`deploy` no longer passes the file's `InstanceType`. The rows below show both. **From v1.0-T04
the rows below are superseded in part too** (D128): a line without `-Host` is refused by the
command line's last check, and a missing `hosts.json` holds no record, so no `deploy` writes the
seed's record of the original host. E1.0-T04-S01's cases show each.

| Behavior | Shown by |
|---|---|
| The command line: `deploy -InstanceType m9g.2xlarge` without `-Host`, with `-Host swimcoach` and `-Host SwimCoach`, and with `-Host <project>`, each passing the host checks and going on to the home and the system folder (shown with `SystemRoot` unset, or by the AWS stand-in being reached); v0.07's check-6 message printed by no line; check 5 unchanged (`up`, `status`, `grow`, `guard` and `provision -Host x` given `-InstanceType` each refused with its message, in its place in the order); `-InstanceType`'s form check unchanged; the top level's, `deploy`'s and `provision`'s help byte for byte (`conformance/operator/test-unmet-usage-help.ps1`'s copies updated); `test-unmet-host-commands-line.ps1`'s check-6 cases removed by #0202, the acceptance shown by `test-unmet-host-deploy-size.ps1` (architect, 2026-11-24, on #0206's review) | Conformance case, E0.09-T04-S02; the parse in process by the operator crate's tests, E0.09-T02-S03 (#0202); `agentspace-sync`'s own copy of v0.07's check-6 refusal removed, with the cases that require it, by E0.09-T03-S02, in `crates/agentspace-sync/src/lib.rs`, `crates/agentspace-sync/src/tests.rs` (`instance_type_for_the_box_is_refused_before_anything_runs`) and `crates/agentspace-sync/tests/host_deploy_sized.rs` |
| The original host's `deploy` arguments: `SshPublicKey` and every member of `stack-parameters.json` but `InstanceType`, with a file that names `InstanceType` and one that does not; no `HostName` and no `CaPublicKey`; with `-InstanceType m9g.2xlarge`, `InstanceType=m9g.2xlarge` last (pin P32); the same with `-Host swimcoach`; the file left byte for byte as it was | Conformance case, E0.09-T04-S02, through the stand-in `aws`'s log of its arguments |
| `deploy -Host <project>`'s arguments with and without `-InstanceType`, creating and updating, as v0.07's rows give them | Conformance case, E0.09-T04-S02 (v0.07's cases, kept passing) |
| The record of the type: after a successful `cloudformation deploy`, the stand-in's `describe-stacks` answer's `InstanceType` written as the record's `instance_type`, with its `instance_id`, in one write, every other member and every other record unchanged; for the original host and for another host; with and without `-InstanceType`; a type the stand-in changes between two deploys recorded anew; `hosts.json` valid by [state.md, The host registry](state.md#the-host-registry) after each | Conformance case, E0.09-T04-S02 |
| A failure after a successful `cloudformation deploy`, with and without `-InstanceType`: `describe-stacks` failing (its text, exit 1, no `instance_id`, no `instance_type`, no `sync` step); #0034's sign-in text there; an answer with no `InstanceType` element, a non-string value, a value not of the registry's form, and two `InstanceType` elements, each giving `agentspace: Stack '<stack>' has no InstanceType parameter.`, exit 1, the `instance_id` written alone, no `instance_type` and no `sync`; an answer with no `InstanceId` output writing neither; `hosts.lock` held by the case past its 30 seconds at step 5's removal giving the lock's message, exit 1, no `describe-stacks` after it, and the record keeping its `instance_id`, and its `instance_type` without `-InstanceType`; the lock held at step 5's write of the ID and type, after a removal the case lets through, giving the lock's message, exit 1, and the record with neither | Conformance case, E0.09-T04-S02 |
| A person's deploy's step 4: with `-InstanceType`, a record's `instance_type` removed before `cloudformation deploy` (the stand-in `aws` copying `hosts.json` when it is called for the deploy), whether it held another type or the same type, and a record holding none left without one; no write there without `-InstanceType`, and the record's type kept through a `cloudformation deploy` that fails (pin P30); with `-InstanceType`, a `cloudformation deploy` that fails leaving the record without `instance_type`; `hosts.lock` held at step 4 giving the lock's message, exit 1, and no `cloudformation deploy` called | Conformance case, E0.09-T04-S02 |
| A person's deploy's step 4 with no `hosts.json` (architect, 2026-11-23, for v0.09-T01, pins P2c, P11 and P31): `deploy -InstanceType m9g.2xlarge`, without `-Host` and with `-Host swimcoach`, writing a `hosts.json` that holds the seed document's record of the original host alone, with no `instance_type`, before the stand-in `aws`'s `cloudformation deploy` is called (the stand-in copying `hosts.json` when it is called for the deploy); then, after a successful deploy, the record holding the type the stand-in's `describe-stacks` answers; plain `deploy` with no `hosts.json` writing no `hosts.json` before `cloudformation deploy` | Conformance case, E0.09-T04-S02 |
| A person's `deploy` refused while its host's `provision.lock` is held (architect, 2026-11-23, for v0.09-T01, pin P34): with the lock held by the case, `deploy`, `deploy -Host swimcoach` and `deploy -Host <project>`, each with and without `-InstanceType m9g.2xlarge`, exiting 1 with exactly `agentspace: A provisioning run or deploy for '<project>' is already running; the deploy did not run.` on stderr (`swimcoach` for the original host; pin P36), nothing on stdout, no call the stand-in `aws` records (no existence check, no `cloudformation deploy`, no `describe-stacks`), no ssh or scp started, and no file changed in the throwaway home (`hosts.json` byte for byte, its `instance_type` kept, no `operator\` folder, `provision.log` unchanged or absent); the order: a usage error, a host check and a project with no record each reported before the lock, and a missing `id_ed25519.pub` reported after it, so the refusal comes first; a folder at the lock's path giving `agentspace: Cannot take <path>: <error>.`, exit 1 and no AWS call; with the lock free, the lock held from before the stand-in `aws`'s first call to the end of the `sync` step (the stand-in `aws` and `ssh` each trying it and finding it held), and free once `deploy` has exited | Conformance case, E0.09-T04-S02 |
| `provision`'s lease state lock held (architect, 2026-11-23, for v0.09-T01, pin P35): with `leases.lock` held by the case past its 30 seconds, the run's one `deploy` line `<time> deploy failed reason=The lease state lock <path> is held by another program; try again.`, with no `type` field and the reason without the `agentspace: ` prefix, `agentspace: The lease state lock <path> is held by another program; try again.` as the run's last stderr line, exit 1, no call the stand-in `aws` records, the record's `instance_type` kept, a `ready` host left `ready` and a `creating` host recorded `failed`, and the leases `pending` | Conformance case, E0.09-T04-S02 |
| `provision`'s lease state lock that cannot be taken for another reason (pin P35): a folder at `leases.lock`'s path giving `<time> deploy failed reason=Cannot take <path>: <error>.` in the log, `agentspace: Cannot take <path>: <error>.` as the run's last stderr line, `<path>` the lock's full path, exit 1, no call the stand-in `aws` records, the record's `instance_type` kept, and the leases `pending` | Conformance case, E0.09-T04-S02 |
| `provision`'s type, against a seeded lease state file: `pending` leases of sizes `s` and `l` giving `InstanceType=m9g.2xlarge`; one of `m` alone `m9g.xlarge`; one of `xxl` alone no type; a `pending` `l` whose `driver` is not the EC2 driver's name, or that has none, ignored; another project's `pending` `l` ignored; a live `ready` lease of the project beside a `pending` `l` giving no type, the deploy still recording the type it reads back; an expired `ready` record beside it not counting, so the type is given; `released` and `unsatisfiable` records ignored; no lease state file giving no type and a run that goes on; `AGENTSPACE_STATE_DIR` moving the file read, and the lock taken; `-Host swimcoach` finding swimcoach's leases. The locks (pin P26): the record's `instance_type` removed before the stand-in `aws` is first called, whether or not a type is then passed, and `leases.lock` and `hosts.lock` both free when it is called (the stand-in trying each); the lease state lock's failures in their own rows, beside the `deploy` refusal's; a `cloudformation deploy` that fails, with a type and without one, leaving the record without `instance_type` | Conformance case, E0.09-T04-S02; `resize_target` itself by `agentspace-driver-ec2`'s tests (driver.md's rows); the run's use of it by `agentspace-sync`'s tests, E0.09-T03-S02 |
| `provision`'s lease state file not valid (bad JSON, two records with one `id`, a folder at its path): `deploy failed reason=The lease state file <path> cannot be read: <reason>.` in the log, no AWS call the stand-in records, a `ready` host left `ready`, a `creating` host recorded `failed`, the record left without `instance_type` (pin P26), the leases `pending`, exit 1 | Conformance case, E0.09-T04-S02 |
| `provision`'s log lines: `deploy done type=<type>` and `deploy failed type=<type> reason=<message>` when a type was found, with the field in its place; `deploy done` with no `type` when none was; a resize on a `ready` host running every step (`deploy`, `start`, `sync`, `bootstrap`, `record`, `place`), its record `ready` throughout, and on a failed `cloudformation deploy` the record still `ready`, without `instance_type`, the leases `pending` and exit 1 | Conformance case, E0.09-T04-S02 |
| `place_pending` placing only the leases the host meets, and its answer for the rest | driver.md's rows for v0.09 (E0.09-T04-S01 and the driver crate's tests); this page's run only logs what the call returns |
| Step 9's lines (architect, 2026-11-23, for v0.09-T01, pin P37), against a seeded lease state file, with the stand-in `aws`'s `describe-stacks` answering a type smaller than some `pending` lease's size: `place done placed=<n>` first, then, in the order the call tried the leases, `place failed lease=<id> reason=<message>` for a lease whose placement failed (byte for byte as v0.07's), `place refused lease=<id>` for a `pending` lease the host does not meet beside a live `ready` lease of the project, now `unsatisfiable` with `no_capacity`, and `place left lease=<id>` for one the host does not meet with no live `ready` lease, still `pending`; neither of the last two with a `reason` field; a `pending` lease whose `size` is not in `SIZES` named by no line; a call that fails as a whole giving its one `place failed reason=<message>` as before | Conformance case, E0.09-T04-S02, by the log, with `place_pending`'s answers themselves by driver.md's rows |
| A plain `deploy` of the original host not changing its type when `stack-parameters.json` names another | Conformance case alone, E0.09-T04-S02, by the arguments: the original host is not resized live, and no plain `deploy` of it is run for v0.09 (D70) |
| **Bigger:** with agentspace's host stopped and no live lease, `create --size l` answering `pending`; the run's `deploy done type=m9g.2xlarge` in `provision.log`; the stack's `InstanceType` and the host's record's `instance_type` both `m9g.2xlarge`, read with `status -Host agentspace` and from the record; `nproc` printing 8; the real AWS CLI's `describe-stacks` answer giving `Parameters` in the form read | Live check, E0.09-T05-S01 (D70), with instance and volume IDs masked in its record |
| **Smaller:** once every lease is released, a default-size `create` answering `pending`, and the host coming back at `m9g.xlarge`, four vCPUs, recorded so | Live check, E0.09-T05-S01 (D70) |
| **Refused** and **unsupported:** no run started, and the host's record, its `instance_type` included, and its stack's type unchanged | Live check, E0.09-T05-S01 (D70), with `provision.log` showing no new line |
| **The first lease after the install:** agentspace's host's record gaining `instance_type` by its run; the original host's record gaining `m9g.xlarge` by its first lease's run with no change to the original host, shown by the record and `status -Host swimcoach` | Live check, E0.09-T05-S01 (D67, D70) |
| **The guard:** no stop of the host in `guard.log` or `status -All` during a resize, the run holding `provision.lock` | Live check, E0.09-T05-S01 (D68, D70) |
| The laptop's AWS sign-in needing no new permission for a resize | Live check, E0.09-T05-S01, by its run with today's sign-in |
| No lease placed `ready` on a host while a run that resizes it is due or under way ([Q36](#open-questions)): a new lease of a project with a `pending` lease a run would place answered `pending` | driver.md's rows for v0.09 (E0.09-T04-S01 and the driver crate's tests), since place is the driver's (D66's change note; pins P2(b) and P20) |
| No lease placed `ready` at the record's old type after the only `pending` lease was released while a run was at its deploy step: a `create` wholly before the step's hold of the lease state lock read by the run as a live `ready` lease, so no type is passed; one wholly after it answered `pending` by the record's missing type (pin P26; Q36, closed) | The ordering by driver.md's rows for v0.09 (E0.09-T04-S01 and the driver crate's tests); this page's part, the removal before the read under both locks, by the lock row above (E0.09-T04-S02) |

**Every behavior v0.10 adds to this page is shown by a conformance case against stand-ins in
E0.10-T04-S02** (card #0222; D77, with the pins P22 to P24 of v0.10-T01, architect, 2026-11-24),
by the same harness as v0.09's rows: a throwaway home, a seeded host registry and a seeded lease
state file.

| Behavior | Shown by |
|---|---|
| `provision`'s step 3 removing `last_success_at`: a record seeded with one, `ready` or not, has none after the run's start, in the same write that sets `last_attempt_at`, and every other member as it was; a new record is added with `last_attempt_at` and no `last_success_at` | Conformance case, E0.10-T04-S02 |
| `provision` writing `last_success_at` (pins P22 and P23): with the stand-ins succeeding and every `pending` lease placed or answered, the record ends with `last_success_at` at or after its `last_attempt_at`, written after `place done` and before `run done`, and no other member changed by that write | Conformance case, E0.10-T04-S02 |
| No `last_success_at` when the run did not succeed (pin P22): a run whose placing failed as a whole (`place failed reason=...`), one with a lease that failed (`place failed lease=<id>`), and one with a lease left (`place left lease=<id>`) each end with the record holding none, and exit 0 | Conformance case, E0.10-T04-S02 |
| No `last_success_at` for a run that failed at step 4, 5, 6 or 7, or at step 8's write | Conformance case, E0.10-T04-S02 |
| A failed write of `last_success_at` (pin P23), with the registry unwritable at that point: `success failed reason=<why>` in the log between step 9's lines and `run done`, no change to the record, and the exit code of a run that did not fail | Conformance case, E0.10-T04-S02, failing the write as the v0.07 row for `provision`'s step 3 and step 8 fails theirs (`hosts.lock` held past its 30 seconds, or a write that fails) |
| The lock the write takes (pin P23): `hosts.lock` alone, with `provision.lock` held and the lease state lock free | Conformance case, E0.10-T04-S02, as the v0.09 lock row shows the deploy step's |

**Every behavior v0.11 adds to this page is #0229's refusal**, [A lease that is not ready
(#0229)](#a-lease-that-is-not-ready-0229), shown by `conformance/operator/test-unmet-proxy-not-ready.ps1`,
new in v0.11-T02 (D89), by the same harness as v0.07's ProxyCommand rows: a throwaway home, a
seeded host registry, a seeded lease state file and the stand-in `aws`. v0.07's ProxyCommand row
above, for the host each alias reaches, MUST keep passing, but for its cases that v0.11 changes,
which #0237 changes with the ProxyCommand: a lease alias whose lease has expired is refused, no
longer reaching its host, and a lease alias with a lease state file that cannot be read or is not
valid is refused, no longer reaching the original host (architect, 2026-11-25, for v0.11-T01, pin P21).

| Behavior | Shown by |
|---|---|
| Each state refused: the ProxyCommand given the alias of a record stored `released` (one with `expires_at`, one released from `pending` without it), stored `ready` with an `expires_at` before the case's time (`expired`), stored `unsatisfiable` (with `no_capacity`, and with `plan_too_large`), and stored `pending`, each of a project whose host record is `ready`: exit 1; one line on stderr naming the state and that no connection was opened; nothing on stdout; no call the stand-in `aws` records, no `ssm start-session` among them; no ssh started; no file in the throwaway home changed, `hosts.json`'s `instance_id` and the push stamp included; and stderr holding no lease ID beyond its alias's 8 hex digits, and none of the backend text [What a caller sees](#what-a-caller-sees-d1-card-0087) lists | Conformance case, E0.11-T02 |
| The record found by the alias built from it: a `released` record, which has no `ssh`, refused for `agentspace-<project>-<first 8 hex digits of its id>`; a `ready` record whose `ssh.host_alias` is the argument found as before | Conformance case, E0.11-T02 |
| A `ready` lease's alias still connecting: a stored `ready` record with an `expires_at` after the case's time, its host record `ready`, starting the stand-in tunnel for that host's instance and exiting with its code, as v0.07's row shows | Conformance case, E0.11-T02 |
| A release followed by a ProxyCommand started for its alias: a `ready` lease released by the build's `agentspace lease release`, then the ProxyCommand given its alias, refused as `released`, with no call the stand-in `aws` records | Conformance case, E0.11-T02 |
| What stays: an alias that is no record's alias, of lease alias form or not, and a missing lease state file, each reaching the original host as before v0.11 and refusing nothing; `AGENTSPACE_DIAGNOSTIC` set adding no line to a refusal of a lease whose record was read; a person's `up -Alias <alias>` for a released lease's alias not refused | Conformance case, E0.11-T02 |
| A lease state file that cannot be read (a folder at its path, and a file the case holds open without sharing it from before the ProxyCommand starts until the ProxyCommand exits, so past the read's 1-second bound, pin P23), with the host registry `ready` for the alias's project: an argument of lease alias form refused, exit 1, one line on stderr saying the lease records could not be read and naming no file, nothing on stdout, no call the stand-in `aws` records, no file in the home changed; an argument not of that form (`agentspace`, a lease alias in upper case, one with 7 hex digits) reaching the original host as before v0.11; with `AGENTSPACE_DIAGNOSTIC` set, the line naming the file and the problem before either (architect, 2026-11-25, for v0.11-T01, pin P21), and the retry lines before that one, counted: the folder giving zero lines of `agentspace: The lease records were held by another program; trying again.` and a refusal, the hold past the bound giving two and a refusal (pin P27); no case replaces or releases a file on a timer; each ProxyCommand run ending within 10 seconds of its start, or the case fails and ends it, and the case's hold ending with the run | Conformance case, E0.11-T02 |
| A hold that ends inside the read's bound (pin P23): a lease state file holding the alias's `ready` lease, its host record `ready`, which the case holds open without sharing it from before the ProxyCommand starts, run with `AGENTSPACE_DIAGNOSTIC` set, and releases inside the read's bound, on the first retry line reaching its stderr and never on a timer: one or two retry lines (pin P27) and the connection made, starting the stand-in tunnel for that host's instance and exiting with its code, as the `ready` row above shows; the ProxyCommand ending within 10 seconds of its start, or the case fails and ends it; a planted build that never retries shows zero retry lines on a hold and MUST be refused under the same case | Conformance case, E0.11-T02 |
| A failure that is not a sharing violation refused with no retry (pin P23): a folder at the lease state file's path, held by nothing and never replaced, run with `AGENTSPACE_DIAGNOSTIC` set: zero retry lines (pin P27) and an argument of lease alias form refused as the row above, never connecting; the ProxyCommand ending within 10 seconds of its start, or the case fails and ends it; a planted build that retries every failure as it retries a sharing violation shows retry lines on the folder and MUST be refused under the same case | Conformance case, E0.11-T02 |
| A lease state file that is not valid (not JSON, `version` 1, two records with one `id`, a record that does not fit its schema), each refusing an argument of lease alias form and sending an argument not of that form to the original host, as the row above (pin P21) | Conformance case, E0.11-T02 |
| Two records that are one alias's, which only an edit makes: a `released` record and a later `ready` one connecting through the `ready` one; a stored `ready` record past its `expires_at` skipped, and named `expired` when it is the last match (the dev lead's call, 2026-11-25, for v0.11-T01, under pin P22); two that are not `ready` refused with the later one's state | Conformance case, E0.11-T02 |

**Every behavior v0.12 adds to this page for its shared and Linux parts is shown by a conformance
case against stand-ins in E0.12-T04-S02, the operator's cases (D101), by a test of a crate in the
T03 story that builds it, or by `linux/amd64`'s live check in E0.12-T05-S01** (D100), as below.
conformance.md's coverage table is read for every "None" these rows change (D100). Every case runs
in a throwaway home with a seeded host registry, and, where it needs one, a seeded project list and
lease state file whose times are set relative to the real clock, and never reads Terry's real
files (AGENTS.md). **Every case of v0.07 to v0.11 MUST keep passing unchanged but where a row below
changes what it sees**: a line without `-Platform` acts on the `linux/arm64` host exactly as
before. `windows/amd64`'s rows are the Windows spec's (E0.12-T02-S04), in [Windows
hosts](#windows-hosts)' own table of checks. A pin a row cites is the
architect's ruling, 2026-11-26, for v0.12-T01. conformance.md's planned cases for these rows are
W1 to W19, which v0.12's rows of [conformance.md, Coverage of the operator and the
keeper](conformance.md#coverage-of-the-operator-and-the-keeper) name.

| Behavior | Shown by |
|---|---|
| The command line: `-Platform` accepted by `deploy`, `up`, `sync`, `bootstrap`, `provision`, `down`, `status` and `grow`, each with `-Host`; its value normalized through the lease CLI's parser (` Linux/AMD64 `, `linux/x86_64` and `LINUX/X86-64` naming `linux/amd64`, `linux/aarch64` and `linux/aarch64/v8` naming `linux/arm64`); no `-Platform` and `-Platform linux/arm64` acting alike; `windows/arm64`, `linux/386`, `linux/amd64/v3`, `linux`, `linux-amd64` and an empty value each refused with its row of the table, the first three with the unsupported platform's message and the last three with the malformed value's, and that value as the table gives it, nothing on stdout, exit 1, no AWS call and no file written; `-Platform` with no value, given twice, and its value taken whatever it looks like (`-Platform -h` printing help); check 1a for `ca` and `guard`, check 3a with `-All` and check 4a without `-Host`, each right after the `-Host` check it mirrors; the help of the top level, `deploy`, `up`, `sync`, `bootstrap`, `provision`, `down`, `status` and `grow` byte for byte (`conformance/operator/test-unmet-usage-help.ps1`'s copies updated), `guard`'s with its project's leases on its platform (pin P60), and `ca`'s unchanged | Conformance case, E0.12-T04-S02; the parse in process by the operator crate's tests, E0.12-T03-S02 |
| A host's names: `-Host example -Platform linux/amd64` naming the stack `agentspace-linux-amd64-host-example` to the stand-in `aws`, the alias `agentspace-host.example.linux-amd64` to the stand-in `ssh` and `scp`, and the folder `hosts\example.linux-amd64\` for its key, certificate, push stamp, `provision.log` and `provision.lock`; the alias file's bytes and its `HostKeyAlias` as state.md gives them; the project's `linux/arm64` host's files left untouched beside them | Conformance case, E0.12-T04-S02 |
| Two hosts of one project in the registry: each command with `-Host <project>` reaching the `linux/arm64` record alone, and with `-Platform linux/amd64` the other alone; a project with a `linux/arm64` record and none on `linux/amd64` refused for `-Platform linux/amd64` with the platform's no-record message, and a project with neither refused with v0.07's message unchanged for no `-Platform`; `-Host swimcoach -Platform linux/amd64` reaching swimcoach's `linux/amd64` record and never the original host's stack; two records for one project and platform making the registry not valid; a new record appended at the end of the file, the others' order and bytes unchanged | Conformance case, E0.12-T04-S02 |
| A message about a host off `linux/arm64` naming it by its host name, with ` -Platform <platform>` in a command it suggests (pins P12 and P44), and every message about a `linux/arm64` host unchanged byte for byte | Conformance case, E0.12-T04-S02, by the messages the other rows reach |
| `deploy -Host <project> -Platform linux/amd64` creating a stack: `ssm get-parameter` for the public parameter before `cloudformation deploy`; `ImageId=<image>` with the stand-in's value, and `InstanceType=m8a.xlarge` last without `-InstanceType`, or `-InstanceType`'s value last with it, after the creation parameters; updating it: no `ssm get-parameter` and no `ImageId`; a failed or malformed `ssm get-parameter` failing before `cloudformation deploy` with its message; the image ID in no line the operator prints (pins P41 and P43); the original host's `deploy` and a `linux/arm64` host's creating a stack, which v1.0-T00 changes, are the next row's | Conformance case, E0.12-T04-S02, through the stand-in `aws`'s log of its arguments |
| `deploy` of the original host and of a `linux/arm64` host in us-east-2 (dev lead, 2026-11-28, for v1.0-T00, pins L1 to L4; D107, D111): every call, the tunnel's and `ec2 wait`'s included, passing `--region us-east-2` and no other region; **the original host's `deploy` making `cloudformation describe-stacks --stack-name <the original host's stack>` first**, after `provision.lock` and before step 1, and failing for `ROLLBACK_COMPLETE` with the message ending `provision -Host swimcoach' again.`, for an `_IN_PROGRESS` status and for any other status with their messages, and for an answer with no `StackStatus`; **creating the original host's stack**: `ssm get-parameter --name /aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/arm64/hvm/ebs-gp3/ami-id` once, then `cloudformation deploy` with `SshPublicKey=<key>`, the file's members in the file's order, `ImageId=<image>`, and `InstanceType=<type>` last only with `-InstanceType`, and no `HostName`, no `CaPublicKey` and no CA check, where from v1.0-T04 `HostName=<the original host's stack>` comes before `ImageId=<image>` (D128; E1.0-T04-S01's case); **updating the original host's stack**: no `ssm get-parameter`, no `ImageId`, `SshPublicKey` and the file's members, `InstanceType` last only with `-InstanceType`; **creating a `linux/arm64` host's stack**: the same read, `ImageId=<image>` right after `CaPublicKey=<CA key>`, and no `InstanceType` without `-InstanceType`; a stack parameters file naming `ImageId` refused with its message for the original host and for a host, before any AWS call that changes anything; the image ID in no line the operator prints | Conformance case, E1.0-T00-S01, through the stand-in `aws`'s log of its arguments |
| The original host's stack's change set empty against the template v0.12 ships | Live, by the template's story, E0.12-T03-S03, read before its merge (D44, D94, D101) |
| `sync` on a `linux/amd64` host: `Building the localswim CLI for linux/amd64...`, `go build` run with `GOOS=linux`, `GOARCH=amd64` and `CGO_ENABLED=0` into `localswim-linux-amd64`, which row 7's `scp` names; a `linux/arm64` host's build unchanged; `sync -All` over hosts of both platforms building once per platform, each build's `Building` line before the first host of its platform (pin P40) | Crate test of `agentspace-sync`, E0.12-T03-S03, with the `go` finder and the localswim folder passed in, since `go` has no seam ([The test seam](#the-test-seam)), the step's `scp` arguments included; conformance cases W10 and W12, E0.12-T04-S02, with a `go` stand-in on the check's own `PATH` ([conformance.md, Coverage of the operator and the keeper](conformance.md#coverage-of-the-operator-and-the-keeper)); the build on a real host by the live check, E0.12-T05-S01, through `localswim` answering on the host |
| `status -All`: the hosts in the file's order, a file seeded with a project's `linux/amd64` record before its `linux/arm64` one listing them so (pin P46); a `Host` line naming a host off `linux/arm64` by its host name (pin P12); a `Platform` line after the `Host` line of each host off `linux/arm64`, and none for a `linux/arm64` host, the original host included, whose part stays byte for byte as v0.11's (pin P57); `status -Host <project> -Platform linux/amd64` printing the `Platform` line first, and `status -Host <project>` and `-Platform linux/arm64` none; `Leases` counting the project's live leases on the host's platform alone; a running `linux/amd64` host whose project holds only `linux/arm64` leases shown `unexplained` with its stop time | Conformance case, E0.12-T04-S02 |
| The guard over two hosts of one project: a running `linux/amd64` host explained only by a live lease of its project on `linux/amd64`; stopped when due with only `linux/arm64` leases; its `provision.lock` tried in `hosts\<project>.linux-amd64\`; its horizon the project's on that platform, sent with `AWS-RunShellScript`; its `guard.log` lines with `host=<project>.linux-amd64` (pin P12), every `linux/arm64` line unchanged; `ec2 describe-instances`' filter in the file's order (pin P46) | Conformance case, E0.12-T04-S02 |
| The ProxyCommand: `agentspace-host.<project>.linux-amd64` reaching that record; `.linux-arm64`, `.windows-arm64`, `.LINUX-AMD64` and a project with no record on the platform each failing with the caller's line and no tunnel; a `ready` `linux/amd64` lease's alias reaching its `ready` host on that platform and never the project's `linux/arm64` host; one whose host is not `ready` refused, exit 1, one line on stderr, no tunnel and no call the stand-in `aws` records (pin P13); a `ready` `linux/arm64` lease falling to the original host as before | Conformance case, E0.12-T04-S02, with a seeded lease state file |
| `provision -Host <project> -Platform linux/amd64`: refused with the platform's project-list message for an entry with no `platforms`, and for one whose `platforms` omits it, writing nothing; made for one that lists it, its record appended with `platform` and its stack's name; a project with no entry refused with v0.07's project-list message unchanged, on either platform (pins P3 and P44); each refusal before any AWS call; its type found from the project's `pending` leases on that platform alone; its log and lock in `hosts\<project>.linux-amd64\` | Conformance case, E0.12-T04-S02, with a seeded project list and lease state file; `resize_target` and `place_pending` per platform by driver.md's rows |
| The EC2 driver starting `provision -Host <project> -Platform linux/amd64` for a `linux/amd64` lease, and `provision -Host <project>` alone, byte for byte as before, for a `linux/arm64` one (pin P30) | Conformance case of the lease CLI, E0.12-T04-S01, with a stand-in run program that records its arguments |
| **`linux/amd64`'s live check:** `create --platform linux/amd64 --project agentspace` answering `pending`; its run making `agentspace-linux-amd64-host-agentspace` from the image the public parameter named; the lease `ready`; over its alias, `uname -m` printing `x86_64`, glibc 2.43 or newer, and each `agent-linux` tool answering; `status -All` printing the host's `Platform` line; `--size s` and the default size each meeting the host as D66 says; the release letting the guard stop it within D56's bound; the arm64 host not started | Live check, E0.12-T05-S01 (D100), with instance, volume and image IDs masked in its record |
| The laptop's AWS sign-in reading the public parameter with no change to it | Live check, E0.12-T05-S01, by its run with today's sign-in |

**What E1.0-T00-S03 adds on Linux, the CloudWatch agent, is shown by `box/tests`, the template's
tests and the architect's live check** (D120, D121; #0287). No case makes an AWS call or reaches a
host (P5); every program the agent's step starts is a stand-in on `PATH` that records each call
([conformance.md, The idle check's test](conformance.md#the-idle-checks-test)). The Windows rows
are in [Which checks show it, on Windows](#which-checks-show-it-on-windows).

| Behavior | Shown by |
|---|---|
| `install.sh`'s constants the table of [Which CloudWatch agent a host gets](#which-cloudwatch-agent-a-host-gets): the version, the Debian version and both .deb hashes, each matched by its shape first | `box/tests/test_agentspace_install.py`, E1.0-T00-S03 |
| `box/system/cloudwatch-agent.json` byte for byte this page's block | `box/tests/test_agentspace_install.py`, E1.0-T00-S03 |
| The agent's step on a host with none: every call exactly, in order (`dpkg-query`, `systemctl`, `dpkg --print-architecture`, the exact `curl` of the version-pinned URL, `sha256sum` of the file downloaded, the exact `apt-get` with `DEBIAN_FRONTEND=noninteractive`, the exact ctl, the checks after it); the record written; `(installed)`; an `amd64` host fetching and checking the amd64 package | `box/tests/test_agentspace_install.py`, E1.0-T00-S03 |
| A hash that differs: no `apt-get` and no ctl started, the download and its folder removed, the warning with D103's refusal text on stderr, no `Installed:` line, exit 0 | `box/tests/test_agentspace_install.py`, E1.0-T00-S03 |
| Left alone when pinned, applied and running: no download, no install, no ctl, nothing written, `(already there)`; an older and a newer version each replaced, `(replaced <old version>)`; a record that differs, or a unit stopped or disabled, re-applied with no download, `(config applied)` | `box/tests/test_agentspace_install.py`, E1.0-T00-S03 |
| Each failure (no pinned package for the architecture, the download's folder, the download, `apt-get`, the ctl stopped at its limit, the ctl, the record's write, each check after it): its reason exactly, its warning alone on stderr, no `Installed:` line, exit 0; a failed or stopped ctl leaving the record unwritten | `box/tests/test_agentspace_install.py`, E1.0-T00-S03 |
| The bounds (D121, as amended): the download's `--max-time 600` and the lock wait's `DPkg::Lock::Timeout=300`, each in its exact call; the ctl's call exactly `timeout -k 10 120 amazon-cloudwatch-agent-ctl ...`, plants that remove the limit (`L-CTLWAIT`), change it (`L-CTLSECS`) or drop its `-k 10` (`L-NOKILL`) each failing it; `timeout`'s exits 124 and 137 reported as the limit's reason; no `timeout` around `apt-get` or `dpkg` | `box/tests/test_agentspace_install.py`, E1.0-T00-S03 |
| The package's install taking as long as it takes, never stopped: its time on a real host | The architect's live check (D121), which measures it |
| `AGENTSPACE_INSTALL_ONLY=cloudwatch` running the step alone, with no CA check and no other step; any other value refused with its message | `box/tests/test_agentspace_install.py`, E1.0-T00-S03 |
| A host running only the agent, 3 CPU-seconds a check, read idle against the shipped `box/system/idle.conf`: powered off at 490 minutes (`Idle for 490 min (limit 480); powering off`, D137's 480), and `Idle for 30 min of 480 (CPU 3 s since last check)` at 30; and, in `ShippedLimit` and `DefaultLimit`, the shipped file and a missing or silent one each powering off at 480 minutes and not at 479 (E1.1-T02-S01, D137) | `box/tests/test_agentspace_idle.py`, E1.0-T00-S03 (D121) |
| The role's `cloudwatch-agent-metrics` statement in the template byte for byte, once, with `ManagedPolicyArns` still `AmazonSSMManagedInstanceCore` alone; from E1.1-T01-S01 (#0283), with no `ManagedPolicyArns` and `systems-manager-agent` after it (the next table) | `crates/agentspace-sync/tests/template.rs`, E1.0-T00-S03; E1.1-T01-S01 |
| The operator carrying the repository's template byte for byte, so it deploys the statement | `crates/agentspace-sync/src/embedded.rs`'s existing test; conformance.md's coverage row (D121, Q5) |
| **The live check** (D120, D121): `deploy` of ItineraryWatch's host and of the original host's stack, each change set read first and modifying the role's `Policies` alone, with no replacement and without starting the original host's instance; `sync` printing the agent's `Installed:` line; memory in the console's Monitoring tab within 5 minutes, and what the console shows for each Linux metric; `df -h /` before and after; the time the package's install took, which no limit bounds (D121); the agent's CPU over a 5-minute check, from `systemctl show amazon-cloudwatch-agent.service -p CPUUsageNSec` read twice 5 minutes apart, under 4 seconds, or the story stops (D121) | The architect, after the install, on ItineraryWatch's running Linux host |

**What E1.1-T01-S01 adds, the narrowed role and IMDSv2 required, is shown by the template's
tests and the install's live check** (D134, pins P1 to P4; #0283). No case makes an AWS call. The
role and the metadata options are [The stack](#the-stack)'s.

| Behavior | Shown by |
|---|---|
| The role with no `ManagedPolicyArns`, and its `Policies` exactly `cloudwatch-agent-metrics`, byte for byte D120's, then `systems-manager-agent`, byte for byte [The stack](#the-stack)'s block: eleven named actions in three statements, each on `"*"`; plants for a managed policy put back, a wildcard action, `ssm:GetParameter` added, an action dropped and a `Resource` narrowed each failing it | `crates/agentspace-sync/tests/template.rs`, E1.1-T01-S01 |
| The instance's `MetadataOptions` exactly `HttpEndpoint: enabled`, `HttpTokens: required` and `HttpPutResponseHopLimit: 1`, after `InstanceInitiatedShutdownBehavior` and before `BlockDeviceMappings`; plants for `HttpTokens: optional`, a hop limit of 2, `HttpEndpoint: disabled`, the block removed, a fourth member and the block moved each failing it | `crates/agentspace-sync/tests/template.rs`, E1.1-T01-S01 |
| The operator carrying the repository's template byte for byte, so it deploys both | `crates/agentspace-sync/src/embedded.rs`'s existing test, unchanged: the template is embedded with `include_bytes!` |
| An update passing the template alone, its `--parameter-overrides` absent or `InstanceType` alone, never `RootVolumeGiB` (P4; D132) | The sync crate's existing `deploy` tests, unchanged |
| **The install's live check** (D134, U1, U3, U5): before any lease is made, a change set read for every host stack that exists, running or stopped, each exactly a Modify of `Role` and of `Instance` with Replacement `False`, or that stack stops; each instance's `MetadataOptions` read before and after as comparisons, never through the mask; the role read back, no attached managed policy and exactly the two inline policies; the policy simulated, the twelve actions allowed and five Parameter Store and State Manager reads `implicitDeny`; on each running host `PingStatus` `Online`, a `sync`, an ssh and memory in `CWAgent`; on agentspace's own host, `ssm get-parameter` through the role, for a name that does not exist, answered `AccessDeniedException` (`ParameterNotFound` would mean the role still reads Parameter Store), with only the error code printed. ItineraryWatch's host is updated between its turns, agreed with its keeper (U1) | The architect and the keeper, at the install |
| Windows's EC2Launch v2 and agents under IMDSv2 | Live, when a Windows host next starts (D134) |

**What E1.0-T01-S03 adds on Linux, the swap file, is shown by `box/tests` and a live check on
agentspace's host** (D127, part 3; #0302). No case reaches a host or turns real swap on: every
swap program the step starts is a stand-in first on `PATH` that records each call and refuses any
path outside the case's folder, and the step works under `AGENTSPACE_SWAP_ROOT`
([conformance.md, The idle check's test](conformance.md#the-idle-checks-test)).

| Behavior | Shown by |
|---|---|
| `install.sh`'s `swap_bytes` the 2 GiB of [What sync installs](#what-sync-installs), inside D127's 2 to 4 GiB; `box/system/swapfile.swap` and `box/system/60-agentspace-swap.conf` each byte for byte this page's block | `box/tests/test_agentspace_install.py`, E1.0-T01-S03 |
| The step on a host with none: every call exactly, in order (the readings, `df`, `timeout -k 10 60 fallocate`, `timeout -k 10 60 mkswap`, `swapon` unwrapped, `daemon-reload`, `enable`, `sysctl -w`, the checks after it); the file listed at 2147483648 bytes, mode 0600; `(made)` alone on stdout, `mkswap`'s output withheld | `box/tests/test_agentspace_install.py`, E1.0-T01-S03 |
| Left alone when as pinned: only the readings, no `df`, nothing written, `(already there)`, and a second run changing nothing; a mode other than 0600 put right in place, and a unit or sysctl not as pinned put right, `(settings applied)`; a listed file of another size turned off, removed and made again, `(replaced)`; an unlisted file owned by root removed before `df`, `(made)`; an unlisted file owned by another user, a folder and a symlink each left as they are, with their warning; another swap area never turned off or counted | `box/tests/test_agentspace_install.py`, E1.0-T01-S03 |
| The small-root-disk rule: the base `used + avail`; exactly 80% made and one byte past refused, with its percent; a listed file being replaced counted as freed | `box/tests/test_agentspace_install.py`, E1.0-T01-S03 |
| Each failure (an unreadable `/proc/swaps`, `df`, `df`'s line, `swapoff`, `rm`, `fallocate`, `fallocate` stopped at its limit, `chmod`, `mkswap`, `swapon`, the unit's and the sysctl file's writes, `daemon-reload`, `enable`, `sysctl -w`, each check after it): its reason exactly, its warning alone on stderr, no `Installed:` line, exit 0; a failed `fallocate`, `mkswap` or `swapon` leaving no file, and a failed `swapon` installing no unit | `box/tests/test_agentspace_install.py`, E1.0-T01-S03 |
| The step after `cloudwatch_step` and before the patch run, through `swap_step() { install_swap \|\| true; }`; every swap program named bare; `AGENTSPACE_INSTALL_ONLY=swap` running the step alone, and the refusal text naming `swap`; `AGENTSPACE_SWAP_ROOT` named in the header and set by no shipped file | `box/tests/test_agentspace_install.py`, E1.0-T01-S03 |
| `agentspace-idle-check` reading none of `/proc/swaps`, `/proc/meminfo`, `swapon`, `Swap`, `swappiness` or `free`, each matched as a whole word, the match proven on a planted line and a planted near miss first | `box/tests/test_agentspace_idle.py`, E1.0-T01-S03 |
| **The live check** (D127; R3, Q7 and A3): this boot's patch marker read right before the `sync` is asked for, and no `sync` asked for without it; `df` before and after; `sync` printing `(made)`; `/proc/swaps` listing `/swapfile` as a `file` of 2097148 KiB; `stat` reading `2147483648 600`; `systemctl is-enabled swapfile.swap` printing `enabled`; `vm.swappiness` 10; a second `sync` printing `(already there)` with the files' times unchanged | The live check of E1.0-T01-S03, on agentspace's running host after the keeper rebuilds and installs the operator |
| **"On at every boot"**: `/swapfile` listed again after the host's next start, with no `sync` between | The architect, at agentspace's host's next start; T01 has no resize at its close, so the story's live check leaves this line to the architect (R3, Q7) |

**What E1.0-T05-S02 adds, a new host's 20 GiB root and swap only after the bootstrap, is shown by
the sync crate's tests and `box/tests`** (D132; #0303). No case reaches AWS or a host. **Each case
that a plant of the story's table MUST fail carries its tag**, `(plant <id>-<name>)`, in its doc
comment (Rust) or in a comment of its body (Python), and a plant's verdict is
`scripts\plant-verdict.ps1`'s over the run's results with the tags put on their lines
([conformance.md, E1.0-T05-S02's plants](conformance.md#e10-t05-s02s-plants)).

| Behavior | Shown by |
|---|---|
| `RootVolumeGiB` defaults to 20, its `MinValue` stays 8, and the baseline's `Default: 8` is the one line of it the template removed | `crates/agentspace-sync/tests/template.rs` (`root_volume_defaults_to_20`, `root_volume_keeps_its_minimum_of_8`, the baseline check), `crates/agentspace-sync/src/embedded.rs`'s carried template, E1.0-T05-S02 |
| An update passes no `RootVolumeGiB`, on every platform, with or without `-InstanceType` | The update cases of `crates/agentspace-sync/tests/host_deploy.rs`, `tests/platform_deploy.rs` and `src/tests.rs`, each tagged `ds03-update-default` |
| The swap step with no marker: only the readings, no `df`; its warning alone on stderr with the bootstrap's reason, exit 0; nothing written; an unlisted root-owned file left whole; a listed file of another size neither turned off nor replaced; a folder at the marker's path not the marker; `(already there)` and `(settings applied)` as with the marker; the next run, with the marker, making the file | `box/tests/test_agentspace_install.py`, `SwapBeforeBootstrap`, E1.0-T05-S02 |
| `box/bootstrap.sh`'s last command is the marker's, exactly as pinned, and `install.sh`'s `swap_marker_name` is its path, each check proven first on a planted text it refuses | `box/tests/test_agentspace_install.py`, `BootstrapMarker`, E1.0-T05-S02 |
| `box/bootstrap.sh` run by bash under stand-ins, nothing real reachable: on a new host its five `apt-get` calls through `sudo` exactly, in order, each `apt-get -o DPkg::Lock::Timeout=300` (two `update -qq`, `install -y -qq build-essential`, `install -y -qq gh`, `clean`), none wrapped in `timeout` and no `timeout` started, exit 0; with `build-essential`, the real gh and GitHub's apt source file already there, the `clean` alone, with the option (D121; D183 M3) | `box/tests/test_agentspace_bootstrap.py`, E1.11-T01-S04 |
| `box/bootstrap.sh`'s gh step and version lines, run by bash on a copy whose real gh and apt source paths are in a throwaway tree, under stand-ins: the shipped script naming `/usr/bin/gh` and GitHub's source file, each on a line of its own; the gh step's `sudo` calls, whole and in order, with the token wrapper alone, with a real gh and no source file, and with the source file and a real gh that is missing or not executable, and none of them with both; gh's version line the real program's, never the wrapper's; each of the ten tools failing or not there ending the run with exit 1, its message, the lines of the tools before it alone and no marker; a version of several lines, or longer than a pipe holds, cut to its first; a tool's own stderr passed through and kept off its version line; the ten lines exactly on a sound host; and the script fed on stdin to `bash -s` (D191 B1, B2) | `box/tests/test_agentspace_bootstrap.py`, E1.13-T01-S01 |
| `provision`'s `resync`: a second install after the bootstrap and before step 8, while a new host's record is still `creating`, printing none of the first sync's lines; `resync done` in the step order of every run; a failed `resync` logged with its reason, no warning, the host recorded `ready` and the run's exit 0; each warning the resync's `sync` gives logged as `resync warning reason=<message>` before `resync done` or `resync failed`, in the order given, masked as every reason is, a control character written `?`, and printed nowhere (D138 S1; #0325) | `crates/agentspace-sync/tests/provision.rs` (`a_run_resyncs_after_its_bootstrap_and_before_its_record`, `a_failed_resync_is_logged_and_the_host_is_still_recorded_ready`, the step-order cases), `crates/agentspace-sync/tests/patch_wait_hosts.rs` (`a_resyncs_warning_reaches_the_log_before_resync_done_and_is_not_printed`), `crates/agentspace-sync/src/provision.rs`'s unit tests (`a_resyncs_warnings_are_logged_before_resync_done_in_order`, `a_resyncs_warning_is_logged_before_resync_failed`, `a_resync_warning_with_control_characters_is_masked_as_every_reason_is`, `a_resyncs_warnings_are_not_printed`), and every test of a run's own lines |
| The resync's read-back of the install's warnings (D138 S1, ruled a third time for #0350): after an install that exited 0, one `scp -o ClearAllForwardings=yes -q <alias>:/var/lib/agentspace/install-warnings <the host's folder>\install-warnings` and nothing else, each `install.sh: warning: ` line of the copy logged as `resync warning reason=<the rest>` in file order before `resync done`, any other line (one holding the prefix further along, another `install.sh:` prefix, the prefix with no space after it) not logged, a CRLF line, non-UTF-8 bytes and an unterminated last line read, a control character written `?`; the copy split as pinned; a stale local copy removed before the scp and never read, and the copy gone after; an scp that exits 1, cannot start, or leaves no copy logging exactly the one unread line, the resync still `done`; a failed install, a call with no hook, and `windows/amd64`'s rows copying nothing back; and in whole runs, the two warnings of the copied file logged in order between `bootstrap done` and `resync done`, the one copy back right after the resync's install and none after step 6's, its local copy removed, nothing of it printed and both installs' stderr inherited, a failed copy's one unread line with the run's exit 0, a failed install making no copy, `linux/amd64` copying back once and `windows/amd64` never, and the read-back's line before the resync's patch wait's warning | `crates/agentspace-sync/src/provision.rs`'s unit tests (`the_copied_warnings_are_logged_in_file_order_and_other_lines_are_not`, `the_read_back_is_one_scp_with_exactly_its_arguments_after_the_install`, `a_failed_copy_logs_the_one_unread_line_and_the_resync_is_done`, `an_scp_that_cannot_start_logs_the_one_unread_line`, `a_copy_that_cannot_be_read_logs_the_one_unread_line`, `a_stale_local_copy_is_removed_before_the_copy_and_never_read`, `a_failed_install_copies_nothing_back`, `windows_amd64s_resync_copies_nothing_back`, `an_install_without_the_resyncs_hook_copies_nothing_back`, `the_copied_file_is_split_into_lines_as_pinned`, `non_utf8_bytes_crlf_and_an_unterminated_last_warning_are_read`, `an_install_warning_with_control_characters_is_masked_as_every_reason_is`); `crates/agentspace-sync/tests/provision.rs` (`the_resyncs_install_warnings_are_read_back_and_logged_in_order_before_resync_done`, `only_the_resyncs_install_is_followed_by_one_scp_back_and_its_copy_is_removed`, `a_failed_read_back_logs_the_one_unread_line_and_the_run_goes_on`, `a_failed_resync_is_logged_and_the_host_is_still_recorded_ready`), `tests/platform_provision.rs` (`a_windows_runs_resync_copies_nothing_back`, `a_linux_amd64_runs_resync_copies_its_warnings_back_once`) and `tests/patch_wait_hosts.rs` (`the_read_backs_warning_comes_before_the_resyncs_patch_wait_warning`), the last three files Windows; each tagged with the plants that fail it (conformance.md, [E1.2-T03-S01's cases and plants](conformance.md#e12-t03-s01s-cases-and-plants)) |
| `install.sh`'s warnings file (D138 S1, ruled a third time for #0350): emptied as the run's first action, a pre-filled file empty after a run with no warning, made mode 0644 with its folder; each warning appended byte for byte as printed, two in order, the CloudWatch agent's and the swap step's alike; a file that cannot be written changing neither the exit status nor stderr; every one-step run and the full path's CA check emptying it too; `AGENTSPACE_INSTALL_WARNINGS` set by no shipped file | `box/tests/test_agentspace_install.py`, `InstallWarnings`, `InstallWarningsCloudWatch`, `WithNoSeam` and `CloudWatchScript`'s seam scan, E1.2-T03-S01 |

**What v1.2-T01-S03 adds, `up`'s try of `provision.lock` and `-InstanceType`'s family check, is shown
by crate tests** (D138, O1 and O2; #0342, #0314), beside the conformance cases that
[conformance.md](conformance.md) lists. No test makes an AWS call: each runs against a stand-in
`aws`, in a throwaway home.

| Behavior | Shown by |
|---|---|
| `operator up` with the lock held and the host `stopped` or `stopping`: one `describe-instances` and nothing else, the message exactly, the same for a caller, nothing printed, no push, and the lock free once the test lets go; a `running` host unchanged (the lock's read and the step's two reads, `Ready`, the push); a `terminated` host failing in the step as before; a free lock starting as before, holding nothing, making neither the lock's file nor the host's folder; a folder at the lock's path starting nothing and calling nothing | `crates/agentspace-operator/src/commands/tests.rs` (`up_starts_no_stopped_host_while_its_provision_lock_is_held`, `up_of_a_running_host_is_unchanged_by_a_held_provision_lock`, the cases after them) |
| The ProxyCommand's own `up`, the same cases through its stand-in `aws.cmd` | `crates/agentspace-ssh-proxy/src/lib.rs` (`up_starts_no_stopped_host_while_its_provision_lock_is_held`, `up_of_a_running_host_is_unchanged_by_a_held_provision_lock`, `up_starts_a_stopped_host_when_its_provision_lock_is_free`, `up_starts_nothing_when_its_provision_lock_cannot_be_tried`) |
| The shared start-and-wait step starting a stopped host with the lock held, as a provisioning run's own start does | `crates/agentspace-operator/src/commands/tests.rs` (`the_shared_start_step_starts_a_stopped_host_with_the_provision_lock_held`) |
| `-InstanceType`: `t3.micro`, `t4g.small`, `m8g.large`, `m7i.metal-24xl` and the rest of a form's values outside its platform's three families refused with the family message naming the platform, before the host lookup, wherever the value and `-Platform` stand; `m9g.large` refused with `-Platform linux/amd64` and `windows/amd64`, `m8a.large` refused on `linux/arm64`, given or by default, and accepted with `-Platform linux/amd64`; the check made after check 5, so `up`, `status` and `grow` given a refused value say it applies to `deploy` alone; each platform's families being its column's own, derived | `crates/agentspace-operator/src/cli.rs` (`an_instance_type_of_another_family_is_refused_with_the_rule`), `crates/agentspace-operator/tests/host_usage.rs` (`an_instance_type_of_another_family_is_refused_before_the_host_lookup`, `a_flag_given_to_the_wrong_command_is_reported_as_that_whatever_its_value`), `crates/agentspace-driver-ec2/src/sizes.rs` (`the_latest_families_are_the_maps_c_m_and_r_families_and_never_t_class`) |
| The same, through the built program and the stand-in `aws`: each refusal one line, the platform and its families named and the other architecture's not, no AWS call, nothing written, and before the lock; `up`, `status` and `grow` reporting check 5 for refused values; each platform's accepted types reaching the AWS stand-in or the missing host's message | `conformance/operator/test-instance-type-class.ps1`; `test-unmet-host-commands-line.ps1` unchanged and passing |
| The cases that gave `-InstanceType` a value outside its platform's families, changed to `m9g.metal-24xl`, a latest-family type no size maps to, with their purpose kept | `conformance/operator/test-unmet-host-deploy-size.ps1` and `test-unmet-host-deploy.ps1`; the operator crate's `tests/host_usage.rs`, `tests/sync_crate_dispatch.rs` |

**What v1.06-T02-S01 adds, the quick start (#0443), is shown by crate tests, and on Windows by the
crate's Windows tests and one conformance case** (D162; #0444). **No test hashes an installed
program or starts one**: each gives the operator's own hash through a seam, and every program a
test starts is a stand-in or a throwaway one, in a throwaway home. The crate tests run on
`linux/arm64`; the Windows files and the case run on the laptop, in the Windows runner's check of
the story's pull request (D139 E1 and E4).

| Behavior | Shown by |
|---|---|
| The choice as a pure function, in the order its conditions are tried: every condition held is a quick start, a last full run 604799 seconds old allowing it and one 604800 or 604801 seconds old not, a `full_run_at` after now or none reads as none recorded, a host not at the size asked for (no type, a type the platform's map does not hold, another platform's type, and a decided type that differs), each of the five parts that differs named and the first in order when two do, the reasons in their order, the failure's message given without its `agentspace: ` prefix and its final period, and no `quick` line for a record that was not `ready`, one with no record, or one with no fingerprint whose fingerprint was made | `crates/agentspace-sync/src/quick.rs`'s unit tests (`every_condition_held_is_a_quick_start`, `the_bound_is_strict_at_604800_seconds`, `a_full_run_after_now_reads_as_none`, `a_host_not_at_the_size_asked_for_is_run_in_full`, `each_part_that_differs_is_named_in_order`, `the_reasons_come_in_their_order`, `the_failure_is_given_without_its_prefix_and_final_period`, `no_quick_line_for_a_record_not_ready_or_with_no_fingerprint`) |
| A fingerprint that cannot be made, on a `ready` record with none recorded, named with the uncommitted change's reason or the could-not-be-made one, whatever its size and its full run's time (D162 R3) | `crates/agentspace-sync/src/quick.rs`'s `a_fingerprint_that_cannot_be_made_is_named_with_none_recorded`; `crates/agentspace-sync/src/tests.rs`'s `a_ready_record_with_none_recorded_says_why_its_fingerprint_cannot_be_made` and `a_ready_record_with_none_recorded_whose_fingerprint_is_made_gets_no_line` |
| A quick start through the run: the host started and waited for, with no ssh and no push, `quick begun`, `start done`, `record done`, step 9's lines and `run done` and no `deploy`, `sync`, `bootstrap` or `resync` line, and `full_run_at` and the fingerprint kept as read | `crates/agentspace-sync/src/tests.rs`, in `host_deploy_and_provision::quick_start` (`a_ready_host_whose_fingerprint_matches_is_started_and_nothing_more`) |
| A full run, with its `quick skipped` line and the reason exactly, for each part that differs, a last full run 7 days old or more or after now, a host not at the size asked for, a record not `ready` or with no fingerprint (no `quick` line), and a fingerprint that cannot be made | `crates/agentspace-sync/src/tests.rs`, in `host_deploy_and_provision::quick_start` (`each_part_that_differs_makes_a_full_run_that_says_which`, `a_full_run_7_days_old_or_after_now_makes_a_full_run`, `a_host_not_at_the_size_asked_for_makes_a_full_run`, `a_record_not_ready_or_with_no_fingerprint_gets_no_quick_line`, `a_fingerprint_that_cannot_be_made_makes_a_full_run_that_says_why`) |
| A quick start that fails: `quick failed reason=<message>`, and the same run going on as a full run from step 4 under the same lock (D162 Q6) | `crates/agentspace-sync/src/tests.rs`, in `host_deploy_and_provision::quick_start` (`a_quick_start_that_fails_goes_on_as_a_full_run_under_the_same_lock`) |
| The choice's read waiting on the lease state lock, as step 4.1 does | `crates/agentspace-sync/src/tests.rs`, in `host_deploy_and_provision::quick_start` (`the_choices_read_waits_on_the_lease_state_lock`) |
| Step 4.2 removing both members with the type before the leases are read, a deploy that fails after it leaving neither, and a person's `deploy` removing both with a type passed or none (D162 Q2) | `crates/agentspace-sync/src/tests.rs`, in `host_deploy_and_provision::quick_start` (`step_4_2_removes_both_before_the_leases_are_read`, `a_failed_deploy_after_step_4_2_leaves_neither_member`, `every_persons_deploy_removes_both_whether_a_type_is_passed_or_none`) |
| `deploy` with no type and neither member taking no `hosts.lock` before `cloudformation deploy`, and with no type and either member removing it before the deploy, the type kept (D162 R1) | `crates/agentspace-sync/src/tests.rs`, in `host_deploy_and_provision::quick_start` (`a_deploy_with_no_type_and_no_full_run_takes_no_lock_before_its_deploy`, `a_deploy_with_no_type_removes_a_full_runs_members_before_its_deploy`) |
| A full run's two members: kept as read by a run's start, its failure and step 8, written with `last_success_at` in one write only when the run succeeded and its resync logged `resync done`, and never written when the resync failed, when no fingerprint could be made or when the run did not succeed (D162 Q2) | `crates/agentspace-sync/src/provision.rs`'s unit tests (`a_runs_start_its_failure_and_step_8_keep_the_full_run_as_read`, `a_full_run_that_succeeded_and_resynced_records_its_fingerprint_with_its_success`, `a_failed_resync_leaves_a_full_run_that_succeeded_with_neither_member`, `a_full_run_records_no_fingerprint_without_a_resync_done_a_fingerprint_or_a_success`) |
| The registry's setters: the sample read with both members and written back byte for byte, every other setter keeping both, a full run's three members in one write and nothing else, a part not of its form or a bad time writing nothing, and the removal taking both members, and the type only when asked | `crates/agentspace-hosts/tests/full_run.rs` (`the_sample_is_read_with_both_members_and_written_back_byte_for_byte`, `every_other_setter_keeps_both_members_as_read`, `a_full_run_sets_its_three_members_in_one_write_and_nothing_else`, `a_full_run_with_a_part_not_of_its_form_or_a_bad_time_writes_nothing`, `the_removal_takes_both_members_and_the_type_only_when_asked`, `a_removal_with_nothing_to_remove_writes_nothing_and_a_host_with_no_record_fails`) |
| The fingerprint's parts: the `system` hash framed by each file's name and length and independent of the order given, `claude_md` absent, hashed or unreadable, a file hash read in pieces, and every program started through the guarded start with its stderr never shown | `crates/agentspace-sync/src/fingerprint.rs`'s unit tests (`the_system_hash_is_of_each_file_framed_by_its_name_and_length`, `the_system_hash_does_not_depend_on_the_order_given_and_sees_one_byte`, `claude_md_is_absent_hashed_or_unreadable`, `a_file_hash_is_its_sha256_read_in_pieces`, `every_program_is_started_through_the_guarded_start`) |
| The `localswim` part: `absent` exactly when `sync`'s step 7 skips and nothing run, the commit and `go version` read in the checkout with `git status --porcelain -z`, a read that fails or is not of its form making no fingerprint, an untracked path Go never builds not counting as a change and every other entry counting (D171 G8, D172 K10), and the first failure in the parts' order | `crates/agentspace-sync/src/tests.rs`, in `host_deploy_and_provision::quick_start` (`the_localswim_part_is_absent_exactly_when_sync_skips_it_and_runs_nothing`, `the_localswim_part_is_the_commit_and_go_s_version_read_in_the_checkout`, `a_localswim_read_that_fails_or_is_not_of_its_form_makes_no_fingerprint`, `an_untracked_path_go_never_builds_does_not_count_as_a_change`, `every_other_status_entry_counts_as_a_change`, `the_fingerprint_gives_the_first_failure_in_its_parts_order`) |
| The operator's program reader giving a program's output only when it exits 0, run in a binary of its own so that no child it starts holds another test's lock (D162 R2) | `crates/agentspace-sync/tests/fingerprint_read_output.rs` (`a_program_s_output_is_given_only_when_it_exits_0`) |
| Over a real `git` in a throwaway repository, in a binary of its own for the same reason: an untracked `.gitignore` that hides a new `.go` file from the list counting as a change, and an untracked `.worktrees/` not (D171 G8) | `crates/agentspace-sync/tests/fingerprint_git_own_files.rs` (`an_untracked_gitignore_that_hides_a_new_go_file_counts`) |
| On Windows: a run whose resync failed recording its success with neither member, and a run that succeeded recording `full_run_at` the same string as `last_success_at` and a fingerprint of its parts' forms, the rig's CA, no localswim CLI and the test seams' operator, after `last_success_at` | `crates/agentspace-sync/tests/provision.rs` (`a_failed_resync_is_logged_and_the_host_is_still_recorded_ready`); `crates/agentspace-sync/tests/provision_success.rs` (`a_new_hosts_run_that_placed_everything_records_its_success`, `a_ready_hosts_run_that_placed_everything_records_its_success_and_drops_the_old_one`) |
| The same record in the writer's bytes, through the built operator and its stand-ins: `full_run_at`, then the five parts in their order and each of its form, `localswim` `absent` since the run's `PATH` finds no `go`, added after `last_success_at` and nothing else changed | `conformance/operator/test-unmet-host-provision-success.ps1` (its gated run, "success: a gated run", and its plain-success runs) |

**What E1.08-T01-S01 adds, the ProxyCommand's start gate (#0468), is shown by conformance cases
against stand-ins and by crate tests** (D171 G1, G2 and G9; D172 K1 to K5), as
[conformance.md, v1.08-T01-S01's cases and plants](conformance.md#v108-t01-s01s-cases-and-plants)
lists them. No test makes an AWS call: each runs against a stand-in `aws`, in a throwaway home.

| Behavior | Shown by |
|---|---|
| A stopped host reached by its host alias with no live lease: with no lease state file, and with only a released and an expired lease, not started, exit 1, nothing on stdout, exactly `agentspace: No lease is live for this host; it was not started, and no connection was opened. Create a new lease.`, no `ec2 start-instances`, no `ec2 wait`, no Session Manager call and no tunnel | Conformance case, `conformance/operator/test-proxy-start-needs-lease.ps1` |
| The same host `stopping`, with no live lease, and with `AGENTSPACE_NO_START` set beside a live one: refused before the wait, so no `ec2 wait` is run | The same file |
| A lease live when the connection begins and released while `ec2 wait instance-stopped` runs, the stand-in `aws` replacing the lease state file during the wait: nothing started, the refusal's line the last on stderr, through a host alias and through the lease's own alias | The same file |
| A `pending` lease of the host counts, and a live `ready` one starts a stopped host through the host alias and through its own alias; a running host is reached with no lease, with a lease state file that is not valid, and with `AGENTSPACE_NO_START` set | The same file |
| A live lease of the project on another platform alone, and of another project alone, start nothing | The same file |
| A lease state file that is not valid: nothing started, the line of the lease records that could not be read, the host alias in it, exact, and still the last line with `AGENTSPACE_DIAGNOSTIC` set | The same file |
| `AGENTSPACE_NO_START` set and not empty starting nothing for a live lease, alone and with `AGENTSPACE_NESTED` set beside it, the exact line `agentspace: The host is not running, and this connection may not start it; no connection was opened.`; set and empty it is not set; `AGENTSPACE_NESTED` set with no lease state file starting the host | The same file |
| The ssh of the ProxyCommand's token push carrying `AGENTSPACE_NO_START=1`, the stand-in `ssh` recording whether the variable is `1` and no other value, and a person's `up` push carrying none | The same file, through `host-commands-common.ps1`'s stand-in `ssh` |
| A connection with a current stamp that starts a stopped host with a live lease pushes nothing, as before the gate | `conformance/operator/test-unmet-push-nested.ps1`, case 3, given its live lease |
| The start-and-wait step asking its gate with the instance ID right before each `ec2 start-instances` and before the wait for a `stopping` host, an error ending it with nothing started and no line printed for the start refused, `running` and `pending` asking nothing, the step reading no lease; `up`, `sync`, `bootstrap` and `provision` giving a gate that always allows | Crate tests of `agentspace-box`, `agentspace-operator` and `agentspace-sync` |
| The ProxyCommand's gate: its four questions in order, the lease state file read again at each, the clock read after the read, `is_live`, the host's project and platform, the unreadable-file line, and the push's `AGENTSPACE_NO_START` | Crate tests of `agentspace-ssh-proxy` and `agentspace-push` |
| `choose` giving the record its one look in the host registry found (D171 G9) | A crate test of `agentspace-ssh-proxy` for the record; that there is no second look is shown by reading, since a second look gave the same record |
| A release that ends between the gate's read and `ec2 start-instances` leaving a started host for the length of one AWS call (D172 K5) | Not shown: no stand-in can end a release inside one call. The guard stops such a host ([guard](#guard)) |

**What E1.08-T02-S02 adds, `AGENTSPACE_READY_INSTANCE` (#0474), is shown by conformance cases against
stand-ins and by crate tests** (D171 G7; D172 K13), as [conformance.md, v1.08-T02-S02's cases and
plants](conformance.md#v108-t02-s02s-cases-and-plants) lists them. No test makes an AWS call. Every
host in them was launched less than 20 minutes ago, so that a connection that is told nothing waits.

| Behavior | Shown by |
|---|---|
| A full provisioning run, its stand-ins logging only `none`, `match` or `other` for the variable: nothing given to the stack's calls nor to any start and wait, the host's instance given to every ssh and scp of `sync`, `bootstrap` and the resync after its own wait, and nothing given to the read-back of the install's warnings nor to a patch wait | Conformance case, `conformance/operator/test-ready-instance.ps1` |
| The same run started with the variable set to another instance, which no program is given | The same file |
| The ProxyCommand with `AGENTSPACE_NESTED` set: for the running instance it names, one `ec2 describe-instances` and the tunnel, and two with `provision.lock` held; for another instance, for a stopped one, with no variable, and with `AGENTSPACE_NESTED` unset, the whole start and wait | The same file |
| The operator's `up`, nested and not nested, the same; and a person's `up` giving the instance to its token push's ssh | The same file |
| The start-and-wait step told of a ready instance: one read and the `Ready` line while it is `running`, and call for call, question for question and line for line the step told nothing for another ID and for `pending`, `stopped`, `stopping` and `terminated` | Crate tests of `agentspace-box`, `agentspace-ssh-proxy` and `agentspace-operator` |
| The variable given to a started program, replaced, forgotten, removed when inherited, and never given by another thread | Crate tests of `agentspace-run` |
| `sync`, `bootstrap`, `provision`'s step 5 and a quick start noting their instance, a failed wait leaving none, `sync -All`'s next host never given the last one's, and a stop forgetting it | Crate tests of `agentspace-sync` and `agentspace-operator`. `sync -All` over two hosts whole is a Windows test (`sync_all_gives_each_host_its_own_instance_and_none_when_its_wait_fails`), since no host's access can be prepared off Windows |
| The seconds a real run saves, and a real install's patch run rebooting the host between the install and the patch wait | Not shown by a check: no stand-in is a real host. A provisioning run after the install shows the first in `provision.log` |

## Commands

### The top level

```
operator <command> [-Host <project> | -All] [-Platform <os/arch>] [-GiB <n>] [-Alias <alias>] [-InstanceType <type>] [-Confirm <host name>] [-Unleased] [-Quiet]
operator github-token -Project <project> [-Remove] [-Quiet]
operator region [-Set <region>] [-Quiet]
operator network -Region <region> [-Quiet]
operator -h | --help
```

**Help** (v1.11's change to it, `region`, `network`, `-Set` and `-Region`, E1.11-T01-S02's text under D183 R4; v1.10's change to it, `github-token`, `-Project` and `-Remove`, E1.10-T01-S04's text under D181 G4; v0.12-T06's change to it, `retire` and `-Confirm`, E0.12-T06-S01's text, under the architect's rulings, 2026-11-28, for v0.12-T06, pins P1 and P11; architect, 2026-11-21, for v0.08-T01, as every help text v0.08 changes or adds is; v0.07's were for v0.07-T01; v0.09's change to it, and to `deploy`'s and `provision`'s, are architect, 2026-11-23, for v0.09-T01, pin P25; v0.12's change to it, and to the help of `deploy`, `up`, `sync`, `bootstrap`, `provision`, `down`, `status` and `grow`, written in E0.12-T01-S04 for the behaviour the architect ruled, 2026-11-26, for v0.12-T01, pins P9, P39 and P41 (the help's wording settled by the dev lead's review under a delegation, architect, 2026-11-26, for v0.12-T01, pin P53)):

```
Usage: agentspace-operator <command> [-Host <project> | -All] [-Platform <os/arch>] [-GiB <n>] [-Alias <alias>] [-InstanceType <type>] [-Confirm <host name>] [-Unleased] [-Project <project>] [-Remove] [-Set <region>] [-Region <region>] [-Quiet] [--help]

Manages agentspace's hosts from the laptop: each host's stack, its power, its
system files and toolchain, the SSH CA they trust, the localswim Bot token
and each project's GitHub token they use, and the region and network new
hosts are made in. A project has a host on each platform it uses. Every
command but ca, guard, github-token, region and network names its host with
-Host, or every host with -All.

Commands:
  deploy     Create or update a host's stack, then run sync
  up         Start a host if needed, wait until it has patched, push the
             Bot token
  sync       Check the CA, install a host's system files, CLAUDE.md and the
             localswim CLI, and push the Bot token
  bootstrap  Install the agent toolchain on a host; safe to run again
  provision  Make a project's host: deploy, start, sync and bootstrap it
  ca         Create the agentspace SSH CA once; later, check it and print it
  down       Stop a host
  status     Show a host's state, type, disk and Session Manager reachability
  grow       Grow a host's disk by -GiB (default 2), and its filesystem with it
  guard      Stop every running host no live lease explains, after a
             15-minute grace, and send each running host its lease horizon
  retire     Destroy a host for good: its stack, its disk, its record and
             its laptop files
  github-token
             Store a project's GitHub token on this laptop, encrypted, read
             from stdin; or remove it
  region     Show the current region and the regions with a network, or
             set the current region
  network    Make agentspace's network in a region that has none

Parameters:
  -Host <project>  The project whose host to act on; every command but ca
                   and guard needs it, or -All where -All applies
  -Platform <os/arch>
                   With -Host: that host's platform, linux/arm64 (default),
                   linux/amd64 or windows/amd64; ca, guard and -All take none
  -All             For status, down and sync: every host, one at a time
  -GiB <n>         For grow: the GiB to add (default 2)
  -Alias <alias>   For up: the SSH host alias the token push uses
                   (default: the host's own)
  -InstanceType <type>
                   For deploy: the instance type to give the host
  -Confirm <host name>
                   For retire: the host's name, typed out
  -Unleased        For down: stop the host only if no live lease of the
                   project on its platform exists and no run is making it
  -Project <project>
                   For github-token: the project whose GitHub token to store
                   or remove
  -Remove          For github-token: remove the project's token
  -Set <region>    For region: the region new hosts are made in
  -Region <region> For network: the region to make the network in
  -Quiet           Print no progress or warnings; failures and status
                   still print
  -h, --help       Print this help, or a command's, and exit

The operator's own messages go to stderr; deploy, sync, bootstrap, provision,
grow and network pass other programs' output through. up writes nothing to
stdout, so it is safe in an SSH ProxyCommand. github-token prints its link
and its result to stdout. A GitHub token on the command line is refused, by
every command.

Exit codes:
  0  Success
  1  Failure or usage error; the message on stderr says which
```

### deploy

```
operator deploy -Host <project> [-Platform <os/arch>] [-InstanceType <type>] [-Quiet]
```

**Creates or updates its host's CloudFormation stack, refreshes the host's instance ID and records
its instance type in its record, then runs `sync`.** It needs `-Host` (D128). It deploys
the stack the project's record names, and `cloudformation deploy` creates that stack when there is
none, which is how a new host's stack is made (D44, D49): a record with no stack yet is one
`provision` added, since no other command adds a record ([From the command
line](#from-the-command-line)). **No host is sized by `stack-parameters.json`** (P13, architect,
2026-11-20, for v0.07-T01; D55; D67): a new host's stack takes only `SubnetId` and
`VpcId` from it, an existing stack keeps
its `InstanceType`'s previous value, and **every host changes size only through
`-InstanceType`** (D67, D71). A provisioning run gives its deploy step an `-InstanceType` of its
own ([provision](#provision), step 4).

**From v0.12 `deploy` takes `-Platform`** (D91, D94): it deploys the stack of the project's host on
that platform, named as [A host's platform and its names](#a-hosts-platform-and-its-names) gives,
from the same template (D44). **A stack it creates is given its platform's image, and, on a
platform other than `linux/arm64` without `-InstanceType`, its instance type**, from [the platform
seam](#the-platform-seam) (step 3, below; architect, 2026-11-26, for v0.12-T01, pins P41 and
P43). **From v1.0-T00 that holds for `linux/arm64` too**, whose stacks were given the
template's default image until then: the template has no default image, since an image ID exists
in one region only (D111; dev lead, 2026-11-28, for v1.0-T00, pins L2 and L5). **A stack it updates
is given no image and no platform type**, so a host keeps the image it was made from, and its type
unless `-InstanceType` is given, whatever its platform.

**Every `deploy` that is not a provisioning run's own deploy step takes its host's
`provision.lock` without waiting, as [provision](#provision)'s step 2 takes it, and holds it for
its whole life** (architect, 2026-11-23, for v0.09-T01, pin P34): for every host, with
`-InstanceType` or without. The lock is
`%USERPROFILE%\.agentspace\hosts\<project>\provision.lock`, `<project>` being its host's record's
`project`, and from v0.12 `hosts\<project>.<os>-<arch>\provision.lock` for a host not on
`linux/arm64` (D91), the lock `provision -Host <project>` takes ([state.md, A host's
folder](state.md#a-hosts-folder)). It is
taken as [state.md, The provisioning run's lock](state.md#the-provisioning-runs-lock) says: one
try, creating the host's folder and the file when they are missing. `AGENTSPACE_STATE_DIR` does
not move it.
- **Where it is taken:** after the command line's checks (help, the usage errors, the `-Alias`
  checks and the host checks, [Command line](#command-line)), the home and system folder checks,
  and the host's lookup ([From the command line](#from-the-command-line): a host registry that is
  not valid, and a project with no record, are refused first), none of which makes an AWS call or
  writes a file; **and before anything below**: the existence check's `describe-stacks`, steps 1
  to 3's reads, step 4's write, the operator's folder, and every other
  AWS call and file write. So while a run holds the lock, a `deploy` that would fail at step 1 on a
  missing public key is refused for the lock first (pin P34).
- **A lock that another program holds refuses the `deploy` at once**, exit 1, with
  `agentspace: A provisioning run or deploy for '<project>' is already running; the deploy did not run.`,
  exactly, `<project>` being the host's record's `project` (architect, 2026-11-23, for v0.09-T01,
  pins P34 and P36): the message [provision](#provision) prints for a held lock in its step 2,
  adapted to `deploy`. **It makes no AWS call, takes no other lock, does not go on to `sync`, and
  changes no file**: the host's folder and the lock file already exist, since a held lock is an
  open file, and it writes no line to `provision.log`, which is the run's alone ([state.md, The
  provisioning run's log](state.md#the-provisioning-runs-log)). The lock does not say which program
  holds it, so the message names both that hold it for long: a provisioning run, or another
  person's `deploy`. It can also be the moment's try of the driver or the guard, after which the
  `deploy` MAY be run again. **`provision`'s own held-lock message, and the guard's
  `provisioning=running`, are unchanged** and name a run alone, though a person's `deploy` can
  hold the lock they report (pin P36).
- **A lock that cannot be taken for any other reason**, such as access denied or a folder at its
  path, is not a free lock ([state.md, The provisioning run's
  lock](state.md#the-provisioning-runs-lock)): `deploy` fails with
  `agentspace: Cannot take <path>: <error>.`, `<path>` being the lock's full path and `<error>` as
  [provision](#provision)'s step 2 writes it, exit 1, before any AWS call, writing no file but the
  host's folder when the try made it (pin P34).
- **It is held for `deploy`'s whole life, its `sync` step included**, since `sync` is part of
  `deploy` (step 6), and released as `deploy` exits; the operating system releases it however
  `deploy` ends, a kill included. **`sync` takes no `provision.lock` of its own**: the only lock its
  steps wait for is `hosts.lock`, for a missing instance ID's write and an operator key's making
  ([How the operator reaches a host](#how-the-operator-reaches-a-host)), which comes after
  `provision.lock` in [state.md, The order of the locks](state.md#the-order-of-the-locks), as
  `deploy`'s own writes of steps 4 and 5 do, so the order is kept (pin P34).
- **While it is held, no provisioning run of the host runs**: the EC2 driver's try finds it held
  and starts none ([driver.md, Lock order](driver.md#lock-order)), and a run started meanwhile,
  by hand or by a driver whose try came first, fails its step 2 as for a run already running. So
  a person's read-back never lands during a run's call to AWS, writing a type back after the
  run's step 4.2 removed it, and a `create` is never placed `ready` on the old size just before a
  run's resize (pin P34's reason). **The guard leaves the
  host while the lock is held** ([guard](#guard), step 6; D56), so a person's resize is never
  stopped mid-change.
- **A provisioning run's deploy step takes nothing more**: it runs under the `provision.lock` its
  run took at its step 2, and never tries it again ([provision](#provision), step 4.4; pin P34).

**`deploy` first learns whether its host's stack exists, and in what state, for every host**,
with `cloudformation describe-stacks --stack-name <stack>` ([Calls by
command](#calls-by-command)), reading `Stacks[0].StackStatus` (P17 and P19, architect, 2026-11-20,
for v0.07-T01). The call comes after `provision.lock` and the host's lookup and before step 1:
- **No stack**, a failure whose error text holds `does not exist`, without regard to case, **or
  `REVIEW_IN_PROGRESS`**, a stack that holds a change set and no resources: `deploy` **creates**
  it, with the creation parameters below.
- **`CREATE_COMPLETE`, `UPDATE_COMPLETE`, `UPDATE_ROLLBACK_COMPLETE`, `IMPORT_COMPLETE` or
  `IMPORT_ROLLBACK_COMPLETE`**, the states an update can start from: `deploy` **updates** it.
- **Any status that ends `_IN_PROGRESS`**, but `REVIEW_IN_PROGRESS`, a stack in the middle of an
  operation: `deploy` fails with
  `agentspace: Stack '<stack>' is <status>; try again once that operation has finished.`
- **`ROLLBACK_COMPLETE`**, which a stack whose first creation failed is left in, which no update
  can start from, and which holds no instance: `deploy` fails with
  `agentspace: Stack '<stack>' is ROLLBACK_COMPLETE, which no update can start from. Look at its events, delete it with 'aws cloudformation delete-stack --region <region> --stack-name <stack>', then run 'agentspace-operator provision -Host <project>' again.`,
  with ` -Platform <platform>` after `-Host <project>` for a host not on `linux/arm64`
  ([Messages](#messages); architect, 2026-11-26, for v0.12-T01, pins P12 and P44), `<region>`
  being the host's region (D183 R2).
- **Any other status**, such as `UPDATE_ROLLBACK_FAILED` or `DELETE_FAILED`, which no update can
  start from and which can still hold the host's instance and its disk: `deploy` fails with
  `agentspace: Stack '<stack>' is <status>, which no update can start from. Look at its events; it can still hold the host's instance and disk, so do not delete it unless nothing on the host is to be kept.`
  It names no delete command, since deleting such a stack destroys the host's disk (the dev lead's
  reading of P17, which names the delete for a stack whose creation failed; architect, 2026-11-20, for v0.07-T01).
- **No operator command deletes a stack but `retire`** ([The stack](#the-stack); D104), which is a
  person's command, run after looking at the host and its stack: `deploy` never deletes one.

Each of those three failures comes before any call that changes anything, and its message is the
step's failure message: in `provision` it is printed and written to the run's log, and `provision`
records `failed` for a host that was never `ready` and leaves a `ready` host `ready`, as every
failure of its deploy step does ([provision](#provision)). `deploy` run by itself writes no
`state`, as no command but `provision` does ([The host registry, as the operator uses
it](#the-host-registry-as-the-operator-uses-it)). Any other failure of the call fails `deploy`
under [AWS failures](#aws-failures), #0034's sign-in message first, and an answer with no string
`Stacks[0].StackStatus` fails with
`agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].StackStatus.`
The list of states, the two messages, and
`deploy` by itself writing no `state`, are confirmed by the architect, 2026-11-20, for v0.07-T01.
Below, "a stack it creates" and "a host's stack it updates" are the two paths the check gives, for
every host, swimcoach's included (D128).

**From v1.11 `network` makes this existence check of its own stack, `agentspace-network`, in the
region its `-Region` gives, with these paths but for the last** ([network](#network), step 3; the
architect's ruling, 2026-12-18): the same `does not exist` reading, the same create on no stack or
`REVIEW_IN_PROGRESS`, the same five statuses it updates, and the same `_IN_PROGRESS` and
`ROLLBACK_COMPLETE` messages, the latter naming that region and `agentspace-operator network -Region
<region>` in place of `provision`. **Any other status fails with a message of its own**, which names
the status, says `network` changes nothing and brings it to Terry, and MUST NOT name `delete-stack`.
Deploy's message for that path warns against a delete because the stack can still hold a host's
disk; the network stack holds no disk, but by then hosts in its region can use its subnets, so it
names no way to remove it at all.

1. **Reads the user's public key** from `%USERPROFILE%\.ssh\id_ed25519.pub`, trimmed, for a stack
   it creates, and not for a host's stack it updates: it is the template's `SshPublicKey`,
   installed for the login user at a new host's first boot (P13, architect, 2026-11-20, for
   v0.07-T01). A missing,
   unreadable or empty file MUST fail with an `agentspace: ` message naming it:
   `agentspace: <path> does not exist.`, `agentspace: Cannot read <path>.` or
   `agentspace: <path> is empty.` (architect, 2026-11-19, for E0.06-T03-S02). A file of whitespace
   alone is empty, since the key is read trimmed. The prototype fails
   with a runtime error for a missing or empty file, and passes an empty key on for a
   whitespace-only one.
2. **Reads the stack parameters file, `%USERPROFILE%\.agentspace\stack-parameters.json`**, for a
   stack it creates, and not for a host's stack it updates (D37,
   D40; [What the prototype took from its checkout](#programs-and-install-layout); the prototype
   reads `KEY=VALUE` lines from `<checkout>\infra\local.parameters`). A missing file fails with
   `agentspace: Missing <path>; copy infra\stack-parameters.example.json and fill it in.`, where
   `<path>` is the file's full path. A file that cannot be opened, cannot be parsed as JSON, or does
   not match its schema fails with `agentspace: <path> is not a valid stack parameters file:
   <reason>.`, where `<reason>` is one sentence fragment that names the first problem found and
   holds no line break (architect, 2026-11-19, for v0.06). Its format is docs/state.md's. **A file that names
   `SshPublicKey`, or names any member twice, is not valid** (architect, 2026-11-19, for
   E0.06-T03-S02): `deploy` sets `SshPublicKey` itself from step 1, and a file that could override
   it would put another key on a host with no word said. The `<reason>` names the member. **So is
   a file that names `HostName` or `CaPublicKey`** (architect, 2026-11-20, for v0.07-T01), **or,
   from v0.12, `HostOs`** ([The template's Windows first boot](#the-templates-windows-first-boot);
   N2; architect, 2026-11-26, for v0.12-T02, pin P15). That is this page's
   own check, made by `deploy` after the file matches its schema, which does not forbid them
   ([state.md, Files in the checkout](state.md#files-in-the-checkout)): `deploy` sets `HostName`
   and `CaPublicKey` itself whenever it creates a stack (D128), and on a stack at an update either
   would change its names or its first boot ([The stack](#the-stack)).
   **A file that names `ImageId` is not valid either**, whatever the stack and whatever its
   value (dev lead, 2026-11-28, for v1.0-T00, pin L4; it replaces this step's earlier sentence that
   `ImageId` MUST NOT be set there on a live stack): `deploy` fails with exactly
   `agentspace: <path> is not a valid stack parameters file: it names the parameter ImageId, which deploy sets itself when it creates a stack.`
   `deploy` sets `ImageId` itself when it creates a stack, and an `ImageId` reaching a live stack
   would replace the instance and destroy its disk ([The stack](#the-stack)). The check is made as `HostName`'s,
   `CaPublicKey`'s and `HostOs`'s are, after the file matches its schema.
   - **The file sizes no host** (D67, D71; architect, 2026-11-23, for v0.09-T01, pin P6). **Its
     `InstanceType` is not passed to any stack and not read for any use**: `InstanceType` is passed
     only from `-InstanceType` (step 4), so no plain `deploy` can put back a size a lease set
     (D67). **A file that names `InstanceType` is still valid**, its value
     whatever the file's schema allows ([state.md, Files in the checkout](state.md#files-in-the-checkout)),
     and the operator never removes the member, rewrites the file or warns about it: the file is a
     person's, and README says the member is ignored. **For a stack it creates, only `SubnetId` and
     `VpcId` are taken from it**, and every other member is ignored, as before. A file that does
     not name both fails a stack it creates with
     `agentspace: <path> MUST name SubnetId and VpcId for a new host's stack.` before any AWS call
     that changes anything (the message is confirmed by the architect, 2026-11-20, for v0.07-T01).
   - **From v1.11 the file gives a new host's subnet and VPC only while no network is listed for
     the current region** (D183 Z3): this step, its reads and its failures are then as above, at
     the same point, and no zone is read. **With a network listed, a stack it creates takes the
     chosen zone's subnet and the network's VPC, and this step reads no file**: the zone choice
     takes its place, at the same point, before step 3 ([Where a new host
     goes](#where-a-new-host-goes)).
3. **For a host's stack it creates, checks the CA and reads its public key**: the CA check is
   [sync](#sync)'s step 1, with its messages, so a host is never deployed to trust a half-made or
   loosened CA; then it reads `%USERPROFILE%\.agentspace\ca\agentspace_ca.pub` and keeps its first
   two fields, the key type and the base64 key, joined by one space, with no comment and no line
   ending (P8, architect, 2026-11-20, for v0.07-T01; D44). That is `<CA key>` below. **The comment
   is dropped because it holds the computer's name** ([state.md, The CA](state.md#the-ca)), and a
   stack parameter is kept and shown by CloudFormation. A host's stack it updates passes no
   `CaPublicKey`, so this step is skipped for it; `deploy`'s `sync` step checks the CA for every
   host.

   **Then, for every stack it creates, on every platform, reads the image**
   ([The platform seam](#the-platform-seam); D94; architect, 2026-11-26, for v0.12-T01, pin P43;
   for `linux/arm64`, D111: dev lead, 2026-11-28, for v1.0-T00, pin L2):
   `linux/arm64`'s,
   `/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/arm64/hvm/ebs-gp3/ami-id`,
   `linux/amd64`'s, `/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/amd64/hvm/ebs-gp3/ami-id`,
   and `windows/amd64`'s, `/aws/service/ami-windows-latest/Windows_Server-2025-English-Full-Base`.
   It makes one `ssm get-parameter --name <parameter>` call ([Calls by
   command](#calls-by-command)) and reads `Parameter.Value`, which MUST be a string of the form
   `^ami-[0-9a-f]{8}([0-9a-f]{9})?\z`; that is `<image>` below. **A call that fails fails `deploy`**
   under [AWS failures](#aws-failures), #0034's sign-in message first, and **an answer with no such
   value** fails it with `agentspace: Unexpected answer from ssm get-parameter: no Parameter.Value.`
   (architect, 2026-11-26, for v0.12-T01, pin P59), each before step 4 and before any call that changes anything. **Neither message, nor any other
   line the operator prints, holds the image ID** (architect, 2026-11-26, for v0.12-T01, pin P43). **A stack it updates makes no such
   call, on any platform**, and passes no `ImageId`.
4. **With `-InstanceType <type>`, first removes `instance_type` from the host's record**, under
   `hosts.lock`, changing nothing else in it, before `cloudformation deploy` runs and before any AWS
   call that changes anything, whatever the record held, `<type>` itself included (D67's change
   note; architect, 2026-11-23, for v0.09-T01, pin P11; [state.md, The instance
   type](state.md#the-instance-type)). A record that already holds none is left as it is. **A
   missing `hosts.json` holds no record**, so `deploy` has already failed at the host's lookup with
   the project's no-host message, and step 4 is never reached (D128, which ends the seed's record
   with `m9g.xlarge` that architect, 2026-11-23, for v0.09-T01, pins P2c, P11 and P31, had step 4
   write; [The host registry, as the operator uses
   it](#the-host-registry-as-the-operator-uses-it)). From the removal until step 5 writes the type the
   stack reports, the record claims no size for a host whose size can change, so the EC2
   driver's place answers no lease `ready` on the old size while the stack changes it (D66, D67:
   a record without `instance_type` meets no size). **Without
   `-InstanceType` the type is not removed**, and the record keeps its type until step 5's
   read-back, since the stack's type then cannot change: **a person's `deploy` that passes no
   `InstanceType` and fails before step 5, `cloudformation deploy` included, keeps the type; only a
   read-back that fails or is malformed removes it** (architect, 2026-11-23, for v0.09-T01, pin
   P30). A provisioning run's deploy step is not a person's `deploy`: it has already removed the
   type before it calls this step, whether it passes one or none, so a failed run leaves none, by
   design ([provision](#provision), step 4.2; pins P26 and P30). A lock not taken within its 30 seconds,
   or a write that fails, fails `deploy` with the host registry's messages
   ([The host registry, as the operator uses it](#the-host-registry-as-the-operator-uses-it)),
   before `cloudformation deploy` runs. **The removal is not undone when `cloudformation deploy`
   then fails, or when `deploy` is killed** (architect, 2026-11-23, for v0.09-T01, pin P11): a
   `cloudformation deploy` whose client is killed
   goes on running on AWS's side, and one that fails is rolled back to the type the stack had
   (D68), so the record holds no type until the next `deploy` records one. A lease of the project
   then answers `pending`, never `ready` on a size nobody has read back, and its run records the
   type ([provision](#provision)). That costs one run, never a stale type.

   **From v1.06 the same first write also removes the record's `full_run_at` and `fingerprint`,
   and only when one of these holds** (D162 Q2 and R1; pin P30): `-InstanceType` is passed, or the
   record `deploy` has already read, at the host's lookup, holds either member. **A `deploy` with
   neither takes no `hosts.lock` before `cloudformation deploy` and writes nothing there**, as
   before v1.06, so it waits on no `hosts.lock` there. **That read holds**: the record `deploy`
   read cannot gain a member before its write, since `deploy` and a provisioning run both hold
   `provision.lock`, and only a run's end adds the members ([The quick
   start](#the-quick-start); [state.md, The order of the locks](state.md#the-order-of-the-locks)).

   **From v1.11, for a stack it creates, the same first write also sets the record's `region` to
   the current region** when the record does not already name it, and is then made whatever else
   it removes ([Where a new host goes](#where-a-new-host-goes); D183 R1, R7). The progress line
   below, `cloudformation deploy` and step 5's read then name the current region.

   **Then prints `Deploying stack '<stack>' in <region>...`, for every stack, `<region>` being the
   host's region for a stack it updates and the current region for one it creates (D183 R2, R7).
   Then runs
   `cloudformation deploy`** ([The AWS side](#calls-by-command)), with its output passed through,
   and with these parameters (P13, architect, 2026-11-20, for v0.07-T01):
   - **A host's stack it creates**: `SshPublicKey`, `SubnetId` and `VpcId`, `HostName=<stack>` and
     `CaPublicKey=<CA key>` (D44; P5 and P8, architect, 2026-11-20, for v0.07-T01), so the stack's
     alarm and tags take the host's name and its first boot trusts the CA before the operator first
     connects. Every other parameter takes the template's default: `InstanceType` `m9g.xlarge` and
     `RootVolumeGiB` 20 (D46, as D132 changed it). With `-InstanceType <type>`,
     `InstanceType=<type>` is passed too (architect, 2026-11-20, for v0.07-T01). **`ImageId=<image>`
     follows `CaPublicKey=<CA key>` on every platform**, `linux/arm64`'s included (dev lead,
     2026-11-28, for v1.0-T00, pin L2). **From v0.12, on a platform other than `linux/arm64`,
     `InstanceType` is always passed, last**: `-InstanceType`'s value when it is given, and the
     platform's type from [the platform seam](#the-platform-seam) otherwise, `m8a.xlarge` on
     `linux/amd64` (architect, 2026-11-26, for v0.12-T01, pins P41 and P43); on `linux/arm64`, a new
     stack's `InstanceType` is passed only with `-InstanceType`, as before. Such a stack's `RootVolumeGiB` is the
     template's default as on `linux/arm64`; **on `windows/amd64`, `RootVolumeGiB=30` and
     `HostOs=windows` follow `ImageId=<image>`, in that order, before `InstanceType`** (D97; the
     seam's Windows column; N3; architect, 2026-11-26, for v0.12-T02, pin P16).
   - **A host's stack it updates:** every parameter keeps its previous value, as
     `UsePreviousValue=true` gives it, which `cloudformation deploy` applies to every parameter it
     is not passed: so no parameter is passed at all, and `deploy` reads neither the public key,
     the file nor the CA. **An update MUST NOT pass `RootVolumeGiB`, ever** (D132, the architect's
     pin P2 for v1.0-T05): every grown host's stack still says the 8 it was made with while its
     volume is larger, and a value passed on an update would replace the instance, whose
     `BlockDeviceMappings` take it, and destroy its disk; so the template's default of 20 changes no
     existing stack. **With `-InstanceType <type>`, `InstanceType=<type>` alone is passed**,
     which is the one way such a host changes size (D39, D51, D67). CloudFormation stops and starts
     the instance to change its type, and keeps its disk ([The stack](#the-stack)). A provisioning
     run on a host whose stack exists, a `ready` host's included, takes this path, with the
     `-InstanceType` its project's `pending` leases give it or none ([provision](#provision), step
     4), so without one its deploy step changes nothing but what a newer template changes (P3).
     **So a run that a `get` starts on a `ready` host after an operator upgrade applies a changed
     template to that host unattended**, with whatever that change makes CloudFormation do to its
     instance, a stop and start included; and a run given a type changes the host's type
     unattended, which is what a lease asked for (D66, D68).

   A non-zero exit fails with `agentspace: Stack deploy failed; see the stack events in
   the console.` An expired sign-in MUST fail with #0034's message instead
   ([AWS failures](#aws-failures)).
5. **Removes the instance ID from the host's record, reads the instance ID from the stack's
   `InstanceId` output, and writes it into the record again** ([The host registry, as the operator
   uses it](#the-host-registry-as-the-operator-uses-it)), each write under `hosts.lock`, and prints
   `Instance: <id>`. The ID is removed first so that it comes from the stack as the deploy left
   it, never from an older record. If the read fails, `deploy` fails with no instance ID in the
   record, and the next command that needs the ID reads it from the stack.
   **It records the host's instance type from the same answer** (D67, D71; architect, 2026-11-23,
   for v0.09-T01, pin P11): **the removal of the instance ID removes `instance_type` too, in the
   same write**, so that a read-back that fails or is malformed leaves no type, which is the only
   way a person's `deploy` that passed no `InstanceType` loses it (architect, 2026-11-23, for
   v0.09-T01, pin P30); it changes nothing for a `deploy` whose step 4, or whose provisioning run's
   step 4.2, already removed it. `deploy` holds no lock but `provision.lock` during the call to
   AWS (pin P34). The
   `cloudformation describe-stacks` call that reads `InstanceId` also gives the stack's
   parameters, and `deploy` reads the `ParameterValue` of the element of `Stacks[0].Parameters`
   whose `ParameterKey` is `InstanceType` ([Calls by command](#calls-by-command)), and writes it as
   the record's `instance_type` in the same write as the instance ID, under `hosts.lock`. **So
   every `deploy` that succeeds leaves the record holding the type the stack holds**, whether or
   not `-InstanceType` was given, and a provisioning run's deploy step does the
   same. One call reads both, and the record takes one write, so `deploy` makes no call, and needs
   no permission, that it did not before v0.09 (architect, 2026-11-23, for v0.09-T01, pin P23).
   - **`InstanceId` is checked first**, as before: a stack with no `InstanceId` output fails with
     its message and writes nothing, so the record holds neither an instance ID nor a type.
   - **An answer with no such element, with two such elements, or whose `ParameterValue` is
     missing, not a string, or not of the form the host registry's schema gives `instance_type`**
     ([state.md, The host registry](state.md#the-host-registry)), fails `deploy`, exit 1, with
     `agentspace: Stack '<stack>' has no InstanceType parameter.` (architect, 2026-11-23, for
     v0.09-T01, pin P22, in the form of the `InstanceId` message). The instance ID it read is
     still written, alone; the record is left with no `instance_type`; and `deploy` does not go on
     to `sync`. **It prints no `Instance: <id>` line**, which a deploy prints only on success
     (architect, 2026-11-23, for v0.09-T03, pin P45; D36).
   - **A failed `describe-stacks`, or a lock not taken or a write that fails when the ID and type
     are written after the removal, after `cloudformation deploy` succeeded, fails `deploy`,
     exit 1** (D36: the operator never reports a false success), with the AWS CLI's text under
     [AWS failures](#aws-failures), #0034's sign-in message first, or the host registry's message.
     The stack keeps what the deploy did; the record has no instance ID, as above, and no
     `instance_type` (pins P11 and P30: a failed read leaves no type, never a stale one). The next
     `deploy`, or the next provisioning run, records both. `deploy` does not go on to `sync`.
   - **The removal's own lock not taken within its 30 seconds, or the removal's write failing,
     fails `deploy`, exit 1, with the host registry's message, before `describe-stacks`**, and
     removed nothing, since a write that fails leaves the file as it was: **the record keeps its
     `instance_id`, and keeps its `instance_type` unless step 4, or the provisioning run's step
     4.2, had already removed it** (architect, 2026-11-23, for v0.09-T01, pins P11 and P30). That
     kept type is the one the record held before this `deploy`, which, without `-InstanceType`,
     asked for no change of type. The next `deploy`, or the next provisioning run, records both.
     `deploy` does not go on to `sync`.

   Nothing else in the record changes: `deploy` never sets a `state`.
6. **Runs `sync`**, as if `operator sync` had been run with `deploy`'s own `-Host` and `-Quiet`:
   **`deploy -Quiet` quiets its `sync` step too** (D36; [Q4](#open-questions), closed), as the
   `-Quiet` row of [Command line](#command-line) says of every command. **`deploy` MUST exit 1
   when `sync` fails.** The prototype runs `sync` as a nested script without `-Quiet`, so
   `sync`'s messages print, and its failure most likely does not reach `deploy`'s exit code
   ([Q3](#open-questions)); both are
   [requirements it does not meet yet](#requirements-the-prototype-does-not-meet-yet).

**Stdout:** the AWS CLI's deploy output, then `sync`'s. **Stderr:** the messages above, then
`sync`'s. **Exit codes:** 0 and 1.

**`deploy` passes `ImageId` only when it creates a stack**, on every platform:
the image that platform's public parameter names, read once at that creation and never changed by
a later `deploy`, which passes none (step 3; architect, 2026-11-26, for v0.12-T01, pin P43; dev
lead, 2026-11-28, for v1.0-T00, pin L2). The template has no default image ([The
stack](#the-stack); pin L5). **`-InstanceType` is `deploy`'s alone**, for every host
([Command line](#command-line), host check 5; D67, D71; architect, 2026-11-23, for v0.09-T01, pin
P5).

**Help:**

```
Usage: agentspace-operator deploy -Host <project> [-Platform <os/arch>] [-InstanceType <type>] [-Quiet]

Creates or updates a host's CloudFormation stack in the host's region from its
template, records the host's instance type in ~/.agentspace/hosts.json, then
runs sync. It deploys the stack of -Host's project's host: when there is
none, it creates it in the current region (region shows it; us-east-2 unless
region -Set chose another), in the zone with the fewest agentspace hosts that
offers the platform's whole size ladder, with that region's network's subnet
and VPC, or, with no network listed for us-east-2, the SubnetId and VpcId in
~/.agentspace/stack-parameters.json, whose InstanceType is ignored, your
~/.ssh/id_ed25519.pub and the SSH CA's public key; when there is one, it
keeps every parameter but -InstanceType's as it was.

  -Host <project>       The project whose host to deploy; required.
  -Platform <os/arch>   With -Host: the host's platform (default:
                        linux/arm64). A new linux/amd64 host gets the
                        current Ubuntu 26.04 amd64 image, and keeps it.
  -InstanceType <type>  The instance type to give the host, such as
                        m9g.2xlarge. Without it, a host keeps its
                        type, and a new host gets m9g.xlarge, or m8a.xlarge
                        on linux/amd64.

Never change the template's ImageId on a live stack: it replaces the instance
and its disk.

Exit codes: 0 success, 1 failure.
```

#### Where a new host goes

**From v1.11 a stack `deploy` creates goes in the current region's least-used zone that offers
its platform's whole size ladder** (D183 R7, Z1 to Z5; #0315). RFC 2119 keywords; the capitals are
load-bearing. Before v1.11 every host took the one subnet of `stack-parameters.json`, so every host
was in one zone, and that zone's outage stopped them all.

- **Only a creation chooses a zone** (Z4). **A host's stack `deploy` updates MUST be given no
  `SubnetId` and no `VpcId`**, so a host is never moved: an update passes no parameter but
  `InstanceType`, and only with `-InstanceType` (step 4), and makes neither read below. A subnet
  that changes in the laptop's files changes no live host.
- **With no network listed for the current region, nothing changes** (Z3): a stack it creates
  takes `SubnetId` and `VpcId` from `stack-parameters.json`, read and checked as step 2 says, and
  `deploy` makes neither read below. A network is listed for a region in the laptop's
  `%USERPROFILE%\.agentspace\regions.json` (D183 R3); with no such file, the current region is
  us-east-2 and no network is listed.
- **A creation is made in the current region, and every call it makes after the existence check
  names that region** (D183 R7; the architect's rulings, 2026-12-18):
  - **The current region is `regions.json`'s `current`**, read from the same home as
    `stack-parameters.json`, once, right after the existence check finds a stack to create and
    before step 1. **A stack it updates reads no `regions.json`**, and names the record's region
    in every call. The existence check itself names the record's region, us-east-2 for a record
    with none, so a stack is looked for where its host was made, and the `ROLLBACK_COMPLETE`
    message's `--region` names that region too. A `REVIEW_IN_PROGRESS` stack found there, which
    holds no resources, reads as a stack to create, and when the current region differs from the
    record's, the creation goes to the current region and that stack stays behind, empty, until a
    person deletes it by hand.
  - **A file that cannot be read fails `deploy` with `agentspace: Cannot read <path>.`, and one
    that is not valid with `agentspace: <path> is not valid.`**, `<path>` its full path
    ([Messages](#messages)).
  - **A current region other than us-east-2 with no network listed MUST be refused**, exit 1,
    with exactly `agentspace: Region '<region>' has no network; run 'agentspace-operator network -Region <region>' first.`
    us-east-2 with no network listed takes `stack-parameters.json`'s pair instead (Z3). In a
    provisioning run the refusal ends the run `deploy failed`, and the host's leases stay `pending`:
    each later run fails the same way, after the existence check's one read and no other AWS call,
    so a pending lease waits until `network -Region <region>` is run or the current region is set
    back.
  - **Each of these failures comes before step 1, the CA check, the image read, any call that
    changes anything and any write of the record.**
  - **The zone reads, the image's `ssm get-parameter`, `cloudformation deploy` and step 5's
    `cloudformation describe-stacks` name the current region as `--region`**, and step 4's
    progress line is `Deploying stack '<stack>' in <region>...`, `<region>` the current region.
  - **The record names the current region before `cloudformation deploy`** (D183 R1): step 4's
    first record write, under `hosts.lock`, sets its `region` member when the record does not
    already name it, removing the member for us-east-2, with the removals step 4 gives, in the
    same write. So a creation that fails leaves the region in the record, and the next `deploy`'s
    existence check looks for the stack there. A us-east-2 creation's record that names none is
    not written for it, and reads as it did before v1.11.
- **With a network listed for the current region, the choice is made at step 2's place**, after
  step 1's public key and before step 3's CA check and image read, and before any call that changes
  anything, in this order:
  1. **The size asked:** the type the stack is to be made at, `-InstanceType`'s (a provisioning
     run's step 4 type included), else the platform's new stack type from [the platform
     seam](#the-platform-seam), else the template's `InstanceType` default, `m9g.xlarge`.
  2. **The offerings, one call:** `ec2 describe-instance-type-offerings --location-type
     availability-zone --filters Name=instance-type,Values=<types>` (JSON), `<types>` the
     platform's ladder joined by commas, then the size asked when it is not one of them. **The
     ladder** is the EC2 driver's `instance_type_on(<platform>, <size>)` for each size of `SIZES`,
     smallest first, a size with no type on the platform left out ([driver.md, Sizes and instance
     types](driver.md#sizes-and-instance-types)): five types on `linux/arm64` and `linux/amd64`,
     and four on `windows/amd64`, which has no `xs` (D131). A type a zone lacks is absent from the
     answer, which is no failure.
  3. **The candidates** (Z2): **a zone with no subnet in the network MUST NOT be one.** Of the rest, the
     zones that offer every type of the ladder and the size asked; with none, the zones that offer
     the size asked; with none of those, **no zone** (below). So a later resize never meets a type
     its zone lacks, while a zone that offers the whole ladder is there.
  4. **The count, one call, made only when there is a candidate** (Z1): `ec2 describe-instances
     --filters Name=tag:project,Values=agentspace-host-*,agentspace-*-host-*
     Name=instance-state-name,Values=pending,running,shutting-down,stopping,stopped` (JSON), the
     region's agentspace instances that are not terminated: the template tags every instance
     `project=<stack>`, and the two filter values are the two forms of `<stack>` ([A host's
     platform and its names](#a-hosts-platform-and-its-names)). Each instance counts once for its
     `Placement.AvailabilityZone`.
  5. **The zone:** the candidate that holds the fewest counted instances; **a tie goes to the
     first in the byte order of the zone's name**. A stack it creates is given that zone's subnet
     as `SubnetId` and the network's VPC as `VpcId`, in the places step 4 gives them.
- **Each answer is read strictly**, as [What is read from each answer](#calls-by-command) says: an
  offerings answer fails with exactly one of these, by what it lacks:
  - **No `InstanceTypeOfferings` array:**
    `agentspace: Unexpected answer from ec2 describe-instance-type-offerings: no InstanceTypeOfferings.`
  - **An element with no string `InstanceType`:**
    `agentspace: Unexpected answer from ec2 describe-instance-type-offerings: no InstanceTypeOfferings[].InstanceType.`
  - **An element with no string `Location`:**
    `agentspace: Unexpected answer from ec2 describe-instance-type-offerings: no InstanceTypeOfferings[].Location.`

  And a count answer with exactly one of these:
  - **No `Reservations` array:**
    `agentspace: Unexpected answer from ec2 describe-instances: no Reservations.`
  - **A reservation with no `Instances` array:**
    `agentspace: Unexpected answer from ec2 describe-instances: no Reservations[].Instances.`
  - **An instance with no string `Placement.AvailabilityZone`:**
    `agentspace: Unexpected answer from ec2 describe-instances: no Reservations[].Instances[].Placement.AvailabilityZone.`

  **No such message holds any part of the answer.** A failed call fails `deploy` under [AWS
  failures](#aws-failures), #0034's sign-in message first. Each comes before any call that changes
  anything.
- **No zone: no stack is made** (Z2). `deploy` makes no count, no image read and no `cloudformation
  deploy`, and changes no file.
  - **A person's `deploy` fails**, exit 1, with exactly
    `agentspace: No zone of region '<region>' offers instance type '<type>'; no stack was made.`,
    `<region>` the current region and `<type>` the size asked.
  - **A provisioning run first answers its leases** ([provision](#provision), step 4.4): each
    `pending` lease of the host's project on its platform, placed by the EC2 driver, whose size's
    type no zone with a subnet in the network offers, is answered `unsatisfiable` with one reason,
    `no_capacity`, by the driver ([driver.md, Unsatisfiable
    requests](driver.md#unsatisfiable-requests)), one `place refused lease=<id>` line each; then
    the step fails with the message above, logged `deploy failed`, as every failure of the step.
- **No message and no line the operator prints holds a subnet or VPC ID**: they reach
  `cloudformation deploy`'s arguments alone.
- **A capacity failure at creation fails as before v1.11** (Z5): the chosen zone is not tried again
  elsewhere, and a stack whose creation failed is left `ROLLBACK_COMPLETE`, to be deleted before the
  next try, as the existence check's message says.

### up

```
operator up -Host <project> [-Platform <os/arch>] [-Alias <alias>] [-Quiet]
```

**Makes its host ready for a connection: starts it if it is stopped, waits until its boot-time
patch run has finished, and pushes the localswim Bot token and the laptop's time zone if they are
due.** It needs `-Host` (D128). The ProxyCommand runs it before every connection, on
the host it found ([From the ProxyCommand](#from-the-proxycommand)).

1. **Reads the host's instance ID** from its record, or from its stack's output when the record has
   none, writing it into the record then
   ([The host registry, as the operator uses it](#the-host-registry-as-the-operator-uses-it)).

   **Step 1a, from v1.2 (D138, O1; #0342): tries the host's `provision.lock`, without waiting,
   before step 2 starts a stopped host.** The ProxyCommand runs `up` before every connection, so
   a connection made while a provisioning run or a resize has just stopped the host would
   otherwise start it again under the run. **The ProxyCommand's own `up` and `operator up` MUST
   each make this try; neither leaves it to the shared start-and-wait step**, which a provisioning
   run's own start also runs, under the lock that run holds, and which MUST NOT try the lock
   ([Starting a host and waiting for it](#starting-a-host-and-waiting-for-it)).
   - **The lock is the host's own, as [deploy](#deploy) names it**,
     `%USERPROFILE%\.agentspace\hosts\<project>\provision.lock`, and from v0.12
     `hosts\<project>.<os>-<arch>\provision.lock` for a host not on `linux/arm64` (D91). **The try
     is the guard's** ([guard](#guard), step 6; [state.md, The provisioning run's
     lock](state.md#the-provisioning-runs-lock)): one try, never waiting, and it creates neither
     the file nor the host's folder, a missing one being a lock nobody holds.
   - **Free: `up` goes on to step 2 as before and holds nothing**, since the try lets the lock
     go at once.
   - **Held: if the host is `stopped` or `stopping`, `up` starts nothing.** It reads the host's
     state with one `ec2 describe-instances` ([Calls by command](#calls-by-command)), by the
     instance ID step 1 read, and for those two states it makes no `ec2 start-instances` call and no
     `ec2 wait`, prints exactly
     `agentspace: A provisioning run or resize for '<project>' is under way; the host was not started.`
     on stderr, `<project>` being the host's record's `project`, and exits 1. **Every other state
     goes on to step 2 unchanged**, so a `running` or `pending` host is waited for and connected to
     as before whoever holds the lock, and a host in a state step 2 fails on fails there with that
     failure. A failure of the state read is `up`'s failure, under [AWS
     failures](#aws-failures).
   - **A lock that cannot be tried for any other reason**, such as access denied or a folder at its
     path, is not a free lock ([state.md, The provisioning run's
     lock](state.md#the-provisioning-runs-lock)): `up` fails with
     `agentspace: Cannot take <path>: <error>.`, `<path>` being the lock's full path and `<error>`
     as [guard](#guard)'s step 6 writes it, starting nothing, as `deploy` does.
   - **Run by the ProxyCommand, both failures are `up`'s failures in caller mode**
     ([What a caller sees](#what-a-caller-sees-d1-card-0087)): the held-lock message is printed
     exactly, as it names no backend, and the other is the "Could not reach the host" line. The
     ProxyCommand starts no tunnel and exits 1.
2. **Starts the host and waits for it**, as [Starting a host and waiting for
   it](#starting-a-host-and-waiting-for-it) says, ending with `Ready: <id>`. **A person's `up` MUST
   start a stopped host whatever the leases say**, since it is how a person starts a host with no
   lease (D171 G1; E1.08-T01-S01); **the ProxyCommand's `up` asks its start gate first**
   ([A host starts only for a live lease](#a-host-starts-only-for-a-live-lease)).
3. **Pushes the token over `<alias>`**, as [The token push](#the-token-push) says, with the host's
   push stamp, unless it is a nested `up` ([Every ssh runs the
   ProxyCommand](#every-ssh-runs-the-proxycommand)). `<alias>` is `-Alias`, whose default is the
   host's own alias: `agentspace-host.<project>`, and from v0.12
   `agentspace-host.<project>.<os>-<arch>` for a host not on `linux/arm64` (D91).
   **`-Alias` and `-Host` MAY be given together**: `-Host` picks the host, its instance ID and its
   push stamp, and `-Alias` only the alias the push connects with, as the ProxyCommand runs it
   (architect, 2026-11-20, for v0.07-T01). **A person's `up` of a host, not nested, first
   makes the operator's key, certificate and alias for it** ([How the operator reaches a
   host](#how-the-operator-reaches-a-host)), whether or not the push is due, as every command given
   `-Host` does (P13 and P15, architect, 2026-11-20, for v0.07-T01). **A failure there is a push
   failure, which names its cause and fails nothing**: `up` skips the push, warns
   `agentspace: Could not send the localswim token, because <cause>; the board will not work on the host this session.`,
   where `<cause>` is the failing step's message without its `agentspace: ` prefix and its last
   period, such as the CA check's, and exits 0 (architect, 2026-11-20, for v0.07-T01). Run by the ProxyCommand,
   `up` never does this.

**Stdout:** nothing, ever. **Stderr:** the messages of steps 1a, 2 and 3, and the stderr of the push's
ssh, which carries its nested ProxyCommand's lines, `The host is ready.` among them
([Every ssh runs the ProxyCommand](#every-ssh-runs-the-proxycommand)). Run by the ProxyCommand,
`up` prints the caller's lines in place of a person's
([What a caller sees](#what-a-caller-sees-d1-card-0087)), and **passes its push's ssh's stderr on
with every line that is exactly `The host is ready.` dropped, unless `AGENTSPACE_DIAGNOSTIC` is
set** ([What the laptop sends](#what-the-laptop-sends), step 2; #0167, P14, architect, 2026-11-21,
for v0.08-T01). **A start does not make the push due by itself** ([The stamp](#the-stamp)).
**Exit codes:** 0 once the host is ready,
whatever the push did ([What the laptop checks](#what-the-laptop-checks)); 1 on any failure before
that.

**Help:**

```
Usage: agentspace-operator up -Host <project> [-Platform <os/arch>] [-Alias <alias>] [-Quiet]

Starts a host if it is stopped, waits until its boot-time patch run has
finished, and sends the localswim Bot token and the laptop's time zone if
either has changed since the last confirmed send.

  -Host <project>  The project whose host to start; required.
  -Platform <os/arch>
                   With -Host: that host's platform (default: linux/arm64).
  -Alias <alias>   The SSH host alias the token push connects with
                   (default: the host's own, agentspace-host.<project>,
                   with .<os>-<arch> after it off linux/arm64). Letters,
                   digits, '.', '_' and '-', not starting with '-'.

Writes nothing to stdout, so it is safe inside an SSH ProxyCommand.
A failed token push warns and still exits 0.

Exit codes: 0 the host is ready, 1 failure.
```

### sync

```
operator sync (-Host <project> | -All) [-Platform <os/arch>] [-Quiet]
```

**Installs the host's system files and the CA's public key, copies the user's `CLAUDE.md`, builds
and installs the localswim CLI, and pushes the token.** It needs `-Host` or `-All` (D128). Every
connection goes through the host's own alias, `agentspace-host.<project>`, which the operator
writes, with its key and certificate, between steps 1 and 2 ([How the
operator reaches a host](#how-the-operator-reaches-a-host)). Forwards are cleared on every
connection. **Below, `agentspace` in a call stands for the host's alias.** `sync -All` runs these
steps for every host whose record is `ready` ([Every host at once](#every-host-at-once--all)).
**From v1.06 a person's `sync` neither records nor removes a host's fingerprint** (D162 Q8; [The
quick start](#the-quick-start)), so a host brought in step by hand still gets a full run at its
next provisioning run when its recorded fingerprint differs from what the run computes.
**After the CA is replaced, `sync` reaches no host**: a host trusts the old CA until a person
recovers it, as [ca](#ca) says (D17, D50, D128). **From v0.12 `sync -Host
<project> -Platform <platform>` syncs the project's host on that platform** (D91), through that host's alias, and its
steps are the platform's sync from [the platform seam](#the-platform-seam): on both Linux platforms
the steps below, with the localswim CLI built for the host's own `GOOS` and `GOARCH` (step 7;
D94).

1. **Checks the CA**, exactly as `ca` checks an existing one ([ca](#ca), the checks), and fails
   with that check's message before the host is touched. **That is `ca`'s steps 1, 2, 3 and 5, in
   that order, each with `ca`'s own message, the check that the public key file holds one line
   among them, and never step 4** (architect, 2026-11-19, for
   v0.06, gaps FA-14 and FB-12): so a CA in a synced folder or a git working tree, or a half-made
   one, fails `sync` as it fails `ca`, and a laptop with neither file fails at step 5's first
   check, `agentspace: <key> does not exist; run ca.`, since `sync` never creates a CA. A missing `ssh-keygen.exe` fails first,
   with `ca`'s step 1 message; the prototype does not check for it, and fails with another
   error. A missing, half-made, mismatched or loosened CA never becomes a host's trusted CA
   (D17).
2. **Starts the host and waits for it** ([Starting a host](#starting-a-host-and-waiting-for-it)).
3. **Prints `Copying box/system to the instance...`**, removes the host's staging folder
   (`.agentspace-system` in the login user's home on a Linux host, D181 H8), and copies
   `<checkout>\box\system` there, whole and
   recursively, so that the staging folder holds exactly `box\system`'s files. **A failed removal
   MUST fail with `agentspace: Removing the old staging folder on the instance failed.`**, before
   the copy (D36; [Q25](#open-questions), closed): a staging folder left behind would take the copy one
   level down, and the install would then run the old files. A failed copy fails with
   `agentspace: Copy to the instance failed.`
4. **Prints `Copying the agentspace SSH CA's public key (<fp>) to the instance...`** and copies
   the CA's public key into the staging folder as `agentspace_ca.pub`. **What it copies is the
   derived key, never the laptop's file as it is** (D181 H1): the CA's public key line, the key
   type and the base64, joined by one space, with no comment and no carriage return, and one LF,
   written once for the command to `agentspace_ca.pub` in the command's own folder ([The
   operator's folder, one per command](#the-operators-folder-one-per-command)) and copied from
   there. Step 1 has shown that the laptop file's first two words equal, exactly, those of the
   public key derived from the CA's private key, so sending exactly those two words and one LF is
   sending the derived key. A failure to write the file fails as the folder's other writes do. A
   failure to copy fails with `agentspace: Copying the CA's public key to the instance failed.`
5. **Runs the staged install as root on the host, and removes the staging folder only if the
   install succeeds**, with its output passed through. A non-zero exit fails with `agentspace:
   Install on the instance failed.`, and leaves the staging folder on the host, which the next
   `sync`'s step 3 removes. What the install does is in [What sync installs](#what-sync-installs).
   **Then, before step 6, it waits until the host's patch run has finished this boot**, as
   [The patch wait](#the-patch-wait) below says (D61's change, #0163), and fails at that wait's
   deadline. So step 6 and every step after it, each ssh and scp with its nested ProxyCommand,
   finds the host patched. **A patch run that has failed ends the wait at once with a warning,
   and `sync` goes on with its exit status unchanged** (P21, architect, 2026-11-21, for
   v0.08-T01).
6. **If `%USERPROFILE%\.claude\CLAUDE.md` exists**, prints `Copying ~/.claude/CLAUDE.md to the
   instance...`, makes sure the login user's `~/.claude` exists on the host, and copies the file to
   `~/.claude/CLAUDE.md` there, replacing the host's copy. **The folder step's exit code is not
   checked** (B-34): the copy that follows is the check, and fails when the folder is not there.
   What the folder step writes to stderr passes through. A failed copy fails with `agentspace:
   Copying CLAUDE.md to the instance failed.` A folder step that fails on a host that already has
   the folder is therefore not reported, and the copy succeeds. The laptop's copy is the source: the host's copy MUST NOT be edited,
   because the next `sync` replaces it.
7. **Builds and installs the localswim CLI**, when the laptop can:
   - **When `go` is not on `PATH`, or `C:\Projects\localswim` is missing**, it prints `Skipping
     the localswim CLI: Go or C:\Projects\localswim is missing on the laptop.` and goes on to
     step 8. This is not a failure.
   - **Otherwise it prints `Building the localswim CLI for <platform>...`**, `<platform>` being the
     host's normalized platform, so `Building the localswim CLI for linux/arm64...` for a
     `linux/arm64` host, as before v0.12, and builds
     `./cmd/localswim` from `C:\Projects\localswim` for that platform with cgo off, trimmed paths,
     into `<checkout>\.build\localswim-linux-arm64` (the rewrite's place is
     `%USERPROFILE%\.agentspace\operator\<hex>\localswim-<os>-<arch>`, in the command's own folder,
     [The operator's folder, one per command](#the-operators-folder-one-per-command), so
     `localswim-linux-arm64` or `localswim-linux-amd64`). **The build
     is exactly `go build -trimpath -o <out> ./cmd/localswim`**, run in `C:\Projects\localswim` with
     `GOOS=<os>`, `GOARCH=<arch>` and `CGO_ENABLED=0`, the host's platform's `<os>` and `<arch>`
     ([Environment variables](#environment-variables)),
     where `<out>` is the output file's full path, and with no other flag (architect, 2026-11-19,
     for v0.06, gap FB-14). A failed build fails with `agentspace:
     Building the localswim CLI failed.` **From v0.12 the CLI is built for each host's own `GOOS`
     and `GOARCH`** (D94), where before it every host got `linux/arm64`'s; a `linux/arm64` host's
     build is unchanged.
   - **Prints `Copying the localswim CLI to the instance...`**, copies the binary to the host's
     staging path (`.agentspace-localswim` in the login user's home on a Linux host, D181 H8),
     and fails with `agentspace: Copying the localswim CLI
     failed.` if that fails.
   - **Installs it as root, mode 0755, at `/usr/local/lib/localswim/localswim`**, and removes the
     staged copy. A failure fails with `agentspace: Installing the localswim CLI failed.`
8. **Pushes the token over the host's alias, forced**: the stamp is not compared, so the push always
   runs, and on success writes the host's own stamp ([The token push](#the-token-push); D50).

**Stdout:** the install's `Installed:` lines and its `Patch run:` line, and whatever else the
remote steps print on their stdout. **Stderr:** the messages above; the patch wait's messages and
its warning for a failed patch run ([The patch wait](#the-patch-wait)); `go build`'s output; the remote steps' stderr, the install's
`install.sh:` lines among them; one `The host is ready.` per ssh or scp, from its nested
ProxyCommand; and the push's, its nested ProxyCommand's `The host is ready.` included. **Exit
codes:** 0 and 1, whatever the push did ([What the laptop checks](#what-the-laptop-checks)).

**The CloudWatch agent's warning passes through `sync`'s stderr and MUST NOT change its exit
code** (P4; D120, D121): a failure of the install's agent step is the one line
`install.sh: warning: the CloudWatch agent was not set up: <reason>; memory is not reported, the host is usable, and the next sync tries again`
(`install.ps1: warning: ...` on a Windows host), and the install still exits 0, so row 4
succeeds, `sync` goes on to the patch wait and its other rows, and a provisioning run's `sync`
reaches `ready` as before ([What sync installs](#what-sync-installs); [What the install
does](#what-the-install-does)). `-Quiet` does not withhold it: it is the remote install's own
stderr, which `sync` passes through as it is written. The next `sync` tries the step again.

**`sync` has no time limit of its own over the install, so the agent's step bounds what it can
stop safely, and no more, and its worst case is stated here** (D121, as amended for P4's bound).
Row 4, on both Linux platforms and on Windows, is one ssh that the operator starts and waits for
until it exits, with no time limit (`ssh_to` in
`crates/agentspace-sync/src/lib.rs` calls the operator's `Remote::ssh`, whose runner, `run_remote`
in `crates/agentspace-run/src/lib.rs`, starts the program and waits for its exit with nothing that
ends it; the Windows row's remote command, `crates/agentspace-windows/src/scripts.rs`, runs
`install.ps1` and waits for it too), as [bootstrap](#bootstrap) has none. The host alias's
keepalives (`ServerAliveInterval 30`, `ServerAliveCountMax 4`; [The `agentspace` SSH
entry](#the-agentspace-ssh-entry)) end the ssh only when the host stops answering for about 120
seconds, never while a slow step runs. **So the step's own bounds are the only bounds over row 4.**

- **These parts are bounded, each where stopping it is safe, the Windows download in part, and
  on Windows the wait for the service:**
  - **The download.** Linux bounds the whole download at 600 seconds: curl's `--max-time 600`,
    which holds its `--connect-timeout 20`. **Windows bounds the connect at 600 seconds and any
    stall at 60, not the whole body** (D121, as amended): the step builds one hashtable,
    `@{ UseBasicParsing = $true; Uri = $msiUrl; OutFile = $msiPath; TimeoutSec = 600 }`, adds
    `OperationTimeoutSeconds = 60` to it only when `$PSVersionTable.PSVersion.Major -ge 7`, and
    calls `Invoke-WebRequest @download`. On a host the step runs under PowerShell 7, where
    `-TimeoutSec` is an alias of `-ConnectionTimeoutSeconds`, which bounds the connect, and
    `-OperationTimeoutSeconds` ends a download that receives nothing for 60 seconds. **A slow but
    steady Windows download still finishes, and that is accepted**; no wall-clock limit is built
    around it. Under Windows PowerShell 5.1, which has no `-OperationTimeoutSeconds` and where
    `-TimeoutSec` is the request's own timeout, the key is never added, so 5.1 parses and runs the
    step (the tests' run cases run it there). The dev lead's check at 4:44am, 2026-11-30, read
    `Invoke-WebRequest`'s parameter metadata under the laptop's PowerShell 7.6.10 (names and
    aliases only): "`TimeoutSec -> parameter ConnectionTimeoutSeconds; aliases: TimeoutSec; type
    Int32`" and "`OperationTimeoutSeconds -> parameter OperationTimeoutSeconds; aliases: ; type
    Int32`". So `-TimeoutSec` is `-ConnectionTimeoutSeconds`'s alias and `-OperationTimeoutSeconds`
    exists; what each bounds at run time is the ruled reading above, which metadata does not show.
    A download stopped at its limit is a failed download: nothing is installed, and the file is
    removed.
  - **The wait for dpkg's lock, 300 seconds, on Linux alone**: `apt-get`'s
    `-o DPkg::Lock::Timeout=300`, while the boot's patch run or cloud-init holds the lock. A wait
    that runs out is `apt-get`'s failure, with nothing installed.
  - **The ctl's `fetch-config`, 130 seconds on Linux and 120 plus the stop on Windows.** Linux:
    `timeout -k 10 120 amazon-cloudwatch-agent-ctl ...`, which sends TERM at 120 seconds and kills a
    ctl that ignores it 10 seconds later (D121, as amended); `timeout` then exits 124 or 137.
    Windows: the ctl is waited for 120 seconds (`$cloudWatchCtlLimitSeconds`, passed to
    `Invoke-AgentspaceProgramLimited`), and past that its process tree is stopped with
    `taskkill /T /F`, `taskkill.exe` named by its full path in the System32 folder; the step then
    waits up to 10 seconds more for the ctl to end. A ctl stopped at its limit is the warning's
    `amazon-cloudwatch-agent-ctl did not finish applying cloudwatch-agent.json within 120 seconds and was stopped`.
    **Stopping it is safe because the record is not written**, so the next `sync` applies the config
    again. **The ctl's stdout and stderr are drained to nothing on both OSes** (D121, as amended at
    the review): Linux sends them to `/dev/null`, and Windows redirects both and reads them as the
    ctl writes them, with no handler, so a full pipe never stops it.
  - **The wait for the service to read `Running`, 30 seconds, on Windows alone** (D121, as amended
    at the review): after the ctl, and after the `Set-Service` repair when one is needed,
    `$service.WaitForStatus('Running', [TimeSpan]::FromSeconds($ServiceWaitSeconds))`, with
    `$cloudWatchServiceWaitSeconds` `30`, since the ctl's `-s` can leave the service still
    starting. A wait that runs out stops nothing and is no failure of its own: the step's check
    then reads the service's state and gives its "after the install" reason. Linux reads
    `systemctl is-active` once, right after the ctl.
- **The package's install is not bounded, and MUST NOT be stopped** (D121): no `timeout` around
  `apt-get` or `dpkg`, and no stop of `msiexec`. A killed dpkg leaves the host's package database
  half-configured, which breaks the boot's patch run and every later `apt`. Killing the `msiexec`
  client does not stop the Windows Installer service's install, so a limit there would be a false
  bound. On Linux the install starts only once dpkg's lock is had, within the 300 seconds above;
  past that, `apt-get` unpacking about 250 MB and the package's `preinst` stopping an agent of
  another version first run until they end. On Windows `msiexec /i` runs until it ends, the MSI's
  major upgrade removing another version first, and when another install holds Windows Installer,
  `msiexec` acts as Windows Installer decides.
- **The install's time is what the architect's live check measures** (D120, D121), on
  ItineraryWatch's Linux host; no Windows host has run it yet.

**The step's worst case, on a host that answers:**

| Part | Linux | Windows |
|---|---|---|
| The download | 600 seconds, the whole download: `curl --max-time 600` | The connect, 600 seconds (`-TimeoutSec 600`), and any stall, 60 seconds under PowerShell 7 (`-OperationTimeoutSeconds 60`); not the whole body, so a slow but steady download runs until it ends |
| The wait for dpkg's lock | 300 seconds: `apt-get -o DPkg::Lock::Timeout=300` | No such wait of agentspace's |
| The package's install | Not bounded, never stopped: `apt-get`'s unpacking and the package's scripts | Not bounded, never stopped: `msiexec /i` |
| The ctl's `fetch-config` | 130 seconds: `timeout -k 10 120` | 120 seconds, then the ctl's process tree stopped by `taskkill /T /F` (and up to 10 seconds for it to end) |
| The wait for the service to read `Running` | No such wait: the unit is read once, after the ctl | 30 seconds: `WaitForStatus('Running', ...)` |
| In all | **1,030 seconds bounded (600 + 300 + 130), plus the package's install**, as the live check measures it | **About 760 seconds bounded (the connect's 600, the ctl's 120, about 10 for its stop, and the service's 30), plus a download's steady transfer and the package's install**, neither of the last two bounded; no Windows host has run it (D120, D121) |

**A step that takes long delays `sync` and nothing else**: the host stays reachable, its
lease or provisioning run waits on `sync`, and nothing of the agent's is needed for a lease (P4).
`sync`'s own rows have no bound over row 4 beyond the step's, so a package install that never ends
holds `sync` until a person ends it.

**The swap step's warning passes through `sync`'s stderr and MUST NOT change its exit code either**
(P4; D127): a failure of the install's swap step is the one line
`install.sh: warning: the swap file is not as pinned: <reason>; the host is usable, and the next sync tries again`,
and the install still exits 0, so row 4 succeeds and `sync` goes on as for the agent's warning
([What sync installs](#what-sync-installs)). `-Quiet` does not withhold it. The install also
appends it to `/var/lib/agentspace/install-warnings` on the host, from which a provisioning run's
resync copies it back and logs it as `resync warning` (step 7). A host whose root filesystem has no room prints it
at every `sync` until the host is grown. **A new host's first `sync`, in its provisioning run before
the toolchain bootstrap, prints it with the bootstrap's reason** (D132): `the toolchain bootstrap
has not finished on this host (no /var/lib/agentspace/bootstrapped), so nothing was made`, and makes
no swap file; the run's `resync`, after its bootstrap ([provision](#provision), step 7), makes it.
So does any `sync` of a host whose bootstrap never finished, until `bootstrap` succeeds there.

**The swap step's worst case on a host that answers is 210 seconds bounded**: `fallocate`, `mkswap`
and, when it replaces a file of another size, `swapoff`, each under `timeout -k 10 60` (60 seconds,
then 10 more before the kill). `swapon`, `df`, `stat`, `rm`, `chmod`, `install`, `systemctl` and
`sysctl` are not bounded, and each takes under a second on ext4. A host already as pinned starts
only `systemctl is-enabled` and `sysctl -n`, and changes nothing. With the agent's step, row 4's
bounded time is 1,240 seconds (1,030 + 210), plus the agent package's install.

**Its ssh and scp calls, in order** (B-23, A-30). Each is one process, started as
[Programs it starts](#programs-it-starts) says (or through [the test seam](#the-test-seam)), with
exactly these arguments in this order, its stdout and stderr the operator's, and each through the
host's alias, `<alias>`, so each runs its own nested ProxyCommand. None of rows 1 to 8 sets `BatchMode`; row 9, the push,
does ([What the laptop sends](#what-the-laptop-sends)). The local paths
are full Windows paths, with `%USERPROFILE%` and `<checkout>` written as their values; `<alias>` is the host's alias; `<staging>` is the host's staging folder,
as `scp` names it after `<alias>:`: `.agentspace-system`, relative to the login user's home, on a
Linux host (D181 H8). **A Linux host's staging MUST NOT be under `/tmp`**, where any other login
user of the host could put files first, and **a Linux host's remote commands MUST name each
staging path as `~/<path>`**, which the login user's shell expands before `sudo` runs
(`~/.agentspace-system`, `~/.agentspace-localswim`). In the rewrite, rows 2 and 7 name the
command's own folder in place of the
`<checkout>` paths: `%USERPROFILE%\.agentspace\operator\<hex>\system` and
`%USERPROFILE%\.agentspace\operator\<hex>\localswim-<os>-<arch>`, the host's platform's build
([The operator's folder, one per command](#the-operators-folder-one-per-command)). The table is
both Linux platforms' ([The platform seam](#the-platform-seam)).

| # | When | Program and arguments | The remote step MUST, on the host |
|---|---|---|---|
| 1 | Always | `ssh -o ClearAllForwardings=yes <alias> <remote command>` | Remove `<staging>` and everything in it. A folder that is not there is not an error. Exit 0 only when it is gone |
| 2 | Always | `scp -o ClearAllForwardings=yes -q -r <checkout>\box\system <alias>:<staging>` | Nothing: a copy |
| 3 | Always | `scp -o ClearAllForwardings=yes -q %USERPROFILE%\.agentspace\operator\<hex>\agentspace_ca.pub <alias>:<staging>/agentspace_ca.pub` | Nothing: a copy |
| 4 | Always | `ssh -o ClearAllForwardings=yes <alias> <remote command>` | As root, never prompting: run the staged install, which MUST NOT need an execute bit, since a copy from Windows carries none (on a Linux host, the staged `install.sh` run by bash); then, only if it exited 0, remove `<staging>`. Exit with the install's status, or the removal's. The install finds its files beside itself, whatever the remote working folder |
| 5 | `CLAUDE.md` exists | `ssh -o ClearAllForwardings=yes <alias> <remote command>` | As the login user, make sure the login user's `~/.claude` folder exists, creating its parents. A folder already there is not an error, and its mode is left as it is. A new folder gets the login user's default mode (its umask); no mode is required |
| 6 | `CLAUDE.md` exists | `scp -o ClearAllForwardings=yes -q %USERPROFILE%\.claude\CLAUDE.md <alias>:.claude/CLAUDE.md` | Nothing: a copy, relative to the login user's home |
| 7 | The CLI was built | `scp -o ClearAllForwardings=yes -q <checkout>\.build\localswim-linux-arm64 <alias>:.agentspace-localswim` | Nothing: a copy to a Linux host's staging path, a file in the login user's home (D181 H8) |
| 8 | The CLI was built | `ssh -o ClearAllForwardings=yes <alias> <remote command>` | As root, never prompting: install the staged binary at `/usr/local/lib/localswim/localswim`, owned by root, mode 0755, creating its folders, each owned by root and readable and searchable by every user (0755); then, only if that succeeded, remove the staged copy. Exit non-zero if either failed |
| 9 | Always | The push's ssh ([What the laptop sends](#what-the-laptop-sends)) | [What the host does](#what-the-host-does) |

- **`<remote command>` is one argument, the last**, quoted as [What the laptop
  sends](#what-the-laptop-sends) says for Windows. Its text is the operator's own, and this page
  gives only what it MUST do (D34). Every path in this table on the host's side is a Linux host's.
- **Each of rows 1 to 8 but 5 is checked by its process's exit code**, as steps 3 to 7 above
  say; row 5's failure is reported by row 6's copy, as step 6 above says, and row 9 is
  checked as [What the laptop checks](#what-the-laptop-checks) says, never failing `sync`. An ssh that fails to connect exits
  255, which fails its row the same way.
- **So a `sync` starts at least five ssh and scp processes** (1, 2, 3, 4 and 9) and at most nine,
  ten for a provisioning run's resync (below), and makes as many Session Manager sessions.
- **The patch wait runs between rows 4 and 5, and only when row 4 exited 0.** It starts no ssh or
  scp and opens no Session Manager session: its calls are the AWS CLI's, through Run Command
  ([The patch wait](#the-patch-wait); [Calls by command](#calls-by-command)).
- **A provisioning run's `resync` alone adds one `scp` right after row 4, before the patch wait,
  only when row 4 exited 0** (D138 S1, ruled a third time for #0350): `scp -o
  ClearAllForwardings=yes -q <alias>:/var/lib/agentspace/install-warnings <the host's
  folder>\install-warnings`, which copies the install's warnings back ([provision](#provision),
  step 7). Its failure fails no row. Every other `sync`, step 6's in a provisioning run included,
  makes no such copy, and its rows are the table's. A `windows/amd64` host's resync makes none
  either.

**After the localswim service on the laptop is updated, `sync` MUST be run again for every host**
(`sync -All`), so that each host's localswim CLI is built from the same source as the service it
talks to. **After the CA is replaced, every host MUST be recovered by hand**, as [ca](#ca)'s
replacement steps say (D17, D50, D128).

#### The patch wait

**`sync` waits, right after its install (row 4), until the host's patch check answers `patched`,
before row 5, and stops waiting at once with a warning when it answers `failed`** (D61's change,
#0163; P21). The install starts this boot's patch run when the host has not finished one ([What
sync installs](#what-sync-installs)), so a new host's first `sync` patches it, and every nested
connection after row 4 finds it patched, or finds its patch run failed and reported. **It is the
same question `up` asks, through Session Manager's Run Command and never over SSH** ([What up waits
for](#what-up-waits-for)), so it goes on through a patch run's reboot, which ends every SSH
connection but not the wait. `provision` gets it through its step 6, which is `sync`, and `deploy`
through its step 6, which is `sync` too. `bootstrap` has none. With `-All`, each host waits in its
own part. Its place under `sync` and its comment are confirmed (architect, 2026-11-21, for
v0.08-T01, S01 batch); its messages and the outcomes that end it are confirmed as P21 changed them
(P21 and the S01 batch, architect, 2026-11-21, for v0.08-T01); its bound is the architect's (P13,
below).

**What it MUST do, in order:**
1. **Prints `Checking that <id> has finished this boot's patch run...`**
2. **Checks, at once and then every 5 seconds, for at most 30 minutes from the start of the wait**
   (P13, architect, 2026-11-21, for v0.08-T01):
   - **Is Session Manager's agent `Online`?** If not, the message is `Waiting for Session
     Manager...`.
   - **If it is, asks the host whether its patch run has finished**: the question and its four
     answers are [What up waits for](#what-up-waits-for)'s, sent with the comment
     `agentspace sync: patch check`, so Run Command's history tells `sync`'s questions from `up`'s,
     and its invocation polled as `up`'s is, once a second, at most 20 times.
   - **`patched` ends the wait, and a `failed` unit ends it at once with a warning** (P21 and the
     S01 batch, architect, 2026-11-21, for v0.08-T01). `patched` goes on to step 3. `failed` goes
     on to step 4, at its first answer, without another check. Every other outcome is a check that
     was not ready and gives the message `Patching Ubuntu (dist-upgrade, reboot if the kernel
     changed)...`: `pending`, `unknown`, an empty or unexpected answer, an invocation that ended in
     a status other than `Success`, and 20 polls without an end. **So the wait has none of the four
     exceptions of [Starting a host](#starting-a-host-and-waiting-for-it)'s rule**: it asks a
     host whatever its launch time, and counts neither `unknown`, nor a failed check, nor `failed`
     as finished. A `failed` answer ends it, and is never read as `patched`. So a host that
     `sync` has finished with has had this boot's patch run, finished or failed and reported.
   - **A `ssm send-command` that fails** is a check that was not ready, with the message `Waiting
     for Session Manager...`, since a host rebooting for its patch run refuses commands while
     Session Manager can still read it `Online`. **The one exception is #0034's sign-in failure**,
     which fails `sync` at once with #0034's message ([AWS failures](#aws-failures)), and ends
     `-All` too ([Exit codes](#exit-codes)).
   - **A failed `ssm describe-instance-information` fails `sync`**, under
     [AWS failures](#aws-failures), as it fails `up`.
   - **A message is printed only when it differs from the last one this wait printed**, so a wait
     through a reboot prints `Waiting for Session Manager...` again after `Patching Ubuntu
     (dist-upgrade, reboot if the kernel changed)...`.
   - **At the deadline** it fails with `agentspace: <id> did not finish its patch run within 30
     minutes; check: ssh <alias> journalctl -u agentspace-patch`, where `<alias>` is the host's
     operator alias, `agentspace-host.<project>`, or `agentspace-host.<project>.<os>-<arch>` off
     `linux/arm64`, on every host (D128). Rows 5 to 9 are not run, and the staging folder, which row 4
     removed, stays removed. **That is the outcome of a run that never finishes**, and it is a
     failure, as before P21: a `failed` answer never reaches it.
3. **On `patched`, prints `Patched: <id>`**, and goes on to `sync`'s step 6.
4. **On `failed`, prints one warning and goes on to `sync`'s step 6** (P21 and the S01 batch, architect,
   2026-11-21, for v0.08-T01):

   ```
   agentspace: The patch run on <id> failed; sync goes on without it. Check: ssh <alias> journalctl -u agentspace-patch
   ```

   As in the deadline's message, the command is a Linux host's, and `<alias>` in it is the host's
   alias, `agentspace-host.<project>`, or `agentspace-host.<project>.<os>-<arch>` off
   `linux/arm64`. **It prints no `Patched`
   line, and `sync`'s exit status is unchanged**: rows 5 to 9 run as after `patched`, and `sync`
   exits 0 when nothing else failed. It is a warning under [Messages](#messages), so `-Quiet`
   suppresses it. With `-All` the host's part is not a failed one, and is not counted in the
   closing count.

**The wait's timing is [Calls by command](#calls-by-command)'s for `up`'s wait**: the 5 seconds
are a pause after each check, the deadline is tested after each check that was not ready, and the
last pause is cut short to end on it.

**Why 30 minutes** (P13, architect, 2026-11-21, for v0.08-T01): the patch unit's own limit is 20
minutes (`TimeoutStartSec=20min`), and a run that asks for a reboot is followed, after the reboot,
by the next boot's run of the same unit, which writes the marker. `up`'s 15 minutes is shorter than
the unit's limit, so a slow first run would fail a `sync` that a later check would have passed. A
run that reaches the unit's limit is killed and leaves the unit `failed`, which ends the wait at
once (step 4), so the 30 minutes bound only a run that never finishes: a host that does not come
back from its patch reboot, a Session Manager agent that never comes online, or a run that reboots
twice.

**When the patch run fails** (P21, architect, 2026-11-21, for v0.08-T01), the wait ends at the
first `failed` answer, with step 4's warning, and `sync` goes on to row 5. **The wait MUST NOT go on
to its deadline against a unit that has already failed, and a patch run's failure MUST NOT fail
`sync`**: a patch run fails when apt does, a broken or unreachable apt mirror among the causes, and
a broken apt mirror MUST NOT block every `sync`, and through it every provisioning run and every
`deploy`. **The failed run gets a retry**: the install starts this boot's patch run again at every
`sync` while the marker is missing, a failed run's case included ([What sync
installs](#what-sync-installs)), so the next `sync` runs it again, as does the host's next boot.
**#0163's outcome still holds**: a host has had its patch run, finished or failed and reported,
before its first lease is placed. In a provisioning run, step 6 is `sync` exiting 0, so the run
logs `sync done; the patch run failed, see the host's journal` and goes on ([provision](#provision),
step 6); the warning goes to the run's stderr, which for a detached run goes nowhere, and the
failure's own record is the host's journal.

**When the 30 minutes run out**, `sync` fails at that row with the deadline's own message, and
nothing after row 4 runs. **In a provisioning run that is step 6's failure**: the run logs
`sync failed reason=<id> did not finish its patch run within 30 minutes; check: ...`, records
`failed` for a host that was never `ready`, and leaves a `ready` host `ready` (D48;
[provision](#provision)), with the project's leases `pending`. **D48's retry covers it**: a later
`create` or `get` for the project starts another run, at most once every 5 minutes, which finds
the host patched. **A patch run that reboots twice can outlast 30 minutes, and that path is the
designed answer, not a defect** (P13).

**Its messages are a person's**: `sync` never runs in caller mode
([What a caller sees](#what-a-caller-sees-d1-card-0087)). `-Quiet` suppresses steps 1 and 3, the
phase messages and step 4's warning; the deadline's failure always prints ([Messages](#messages)).

**What it costs a host already patched this boot**, most hosts on most days: one
`ssm describe-instance-information`, one `ssm send-command` and its polls, about 2 to 3 seconds,
and the two lines of steps 1 and 3.

**Help** (architect, 2026-11-21, for v0.08-T01):

```
Usage: agentspace-operator sync (-Host <project> | -All) [-Platform <os/arch>] [-Quiet]

Checks the agentspace SSH CA, then installs box/system and the CA's public
key on a host, waits until the host has finished this boot's patch run,
copies ~/.claude/CLAUDE.md there, builds the localswim CLI for the host's
platform from C:\Projects\localswim and installs it, and sends the localswim
Bot token and the laptop's time zone. Starts the host first if it is
stopped. It needs -Host or -All; -Platform picks the host's platform
(default: linux/arm64); -All syncs every ready host, one at a time.

Fails before touching a host if the CA is missing, half-made, mismatched or
readable by anyone else.

Exit codes: 0 success, 1 failure.
```

### bootstrap

```
operator bootstrap -Host <project> [-Platform <os/arch>] [-Quiet]
```

**Runs the toolchain bootstrap on its host, as the login user** (D46, D49). It needs `-Host`
(D128). The bootstrap is the repository's `box/bootstrap.sh`, carried inside the operator
as `box/system` is
([What the prototype took from its checkout](#what-the-prototype-took-from-its-checkout)), and
what it installs is [A Linux host's files](#a-linux-hosts-files)'s. **It is safe to run again**, on a new
host or an old one: a second run installs nothing that is already there (D46). **From v0.12 `bootstrap -Host <project> -Platform
<platform>` bootstraps the project's host on that platform** (D91) with that platform's bootstrap from [the
platform seam](#the-platform-seam): on both Linux platforms the steps below, the same
`box/bootstrap.sh`, which names no architecture (D94).

1. **Starts the host and waits for it** ([Starting a host](#starting-a-host-and-waiting-for-it)).
2. **Makes the operator's key, certificate and alias for the host**
   ([How the operator reaches a host](#how-the-operator-reaches-a-host)), the CA check first.
3. **Prints `Running the toolchain bootstrap on the instance...`** and starts one ssh, as
   [Programs it starts](#programs-it-starts) says (or through [the test seam](#the-test-seam)):

   ```
   ssh -o ClearAllForwardings=yes <alias> <remote command>
   ```

   where `<alias>` is the host's alias, and `<remote command>` is one
   argument, the last, quoted as [What the laptop sends](#what-the-laptop-sends) says for Windows,
   under the same rule for its characters. **The ssh gets a pipe for its stdin, to which the
   operator writes the bootstrap's bytes, exactly as they are carried, and then closes it**; its
   stdout and stderr are the operator's, so the bootstrap's output passes through. **On the host,
   the remote step MUST**, as the login user and never prompting, run the script it reads from its
   stdin with bash, to its end, and exit with the script's status. The script uses `sudo` where it
   needs root, which the login user has with no password ([The `agentspace` SSH
   entry](#the-agentspace-ssh-entry)). Like every remote command, its text is the operator's own
   (D34).
4. **A non-zero exit of the ssh, 255 for an ssh that could not connect included, fails** with
   `agentspace: The toolchain bootstrap failed on the instance.` (architect, 2026-11-20, for v0.07-T01). What the
   script installed before it failed stays, and a second run picks up from there.
5. **Prints `Bootstrapped: <id>`** (architect, 2026-11-20, for v0.07-T01).

**Each of the ten tools whose version the script prints at its end MUST run, or the bootstrap fails
there** (D191 B2; E1.13-T01-S01, #0511): Node, Claude Code, Codex, uv, gh, gcc, rustc, cargo, rustfmt
and clippy, printed in that order. For the first that does not, the script writes this line to stderr
and exits 1, so step 4's failure follows:

```
bootstrap.sh: <tool> did not run: "<command>" exited <n>. The bootstrap stops here, and writes no marker.
```

`<tool>` is the label of the tool's version line, `Node`, `Claude`, `Codex`, `uv`, `gh`, `gcc`,
`rustc`, `cargo`, `rustfmt` or `clippy`; `<command>` is what was run, such as `cargo clippy --version`;
and `<n>` is its exit status. **The failed run writes no marker**, and a marker that an earlier run
wrote stays. **gh MUST be run at `/usr/bin/gh`**, never through agentspace's wrapper, which answers to
`gh` on `PATH` ([A Linux host's files](#a-linux-hosts-files)). **A version MUST be read whole and then
cut to its first line**, since a pipe to `head` under `pipefail` can fail a sound tool.

**The bootstrap's last act writes its marker, `/var/lib/agentspace/bootstrapped`** (D132, the
architect's pin P3 for v1.0-T05): `box/bootstrap.sh`'s last command is exactly
`sudo install -D -m 0644 /dev/null /var/lib/agentspace/bootstrapped`, an empty file, mode 0644,
owned by root. **The script runs under `set -euo pipefail`, so a bootstrap that failed leaves no
marker**, and the next one that succeeds writes it. `install.sh`'s swap step makes no swap file on
a Linux host without it ([What sync installs](#what-sync-installs)). Nothing else reads it, and
nothing removes it.

**There is no time limit of the operator's own**: the bootstrap takes about ten minutes on a new
host (D46), and its ssh is waited for until it exits. **The ssh's stdin is a pipe the operator
writes and closes**, never the operator's own stdin, so `bootstrap` reads nothing from a person.

**Stdout:** the bootstrap's stdout. **Stderr:** the messages above, the bootstrap's stderr, and
the nested ProxyCommand's lines, `The host is ready.` among them
([Every ssh runs the ProxyCommand](#every-ssh-runs-the-proxycommand)). **Exit codes:** 0 and 1.

**Help:**

```
Usage: agentspace-operator bootstrap -Host <project> [-Platform <os/arch>] [-Quiet]

Runs the agent toolchain's bootstrap on a host as its login user: gh, Node
through fnm, Claude Code, Codex, uv, build-essential, and Rust through
rustup. Starts the host first if it is stopped. Safe to run again. It needs
-Host; -Platform picks the host's platform (default: linux/arm64).

Exit codes: 0 success, 1 failure.
```

### provision

```
operator provision -Host <project> [-Platform <os/arch>] [-Quiet]
```

**Makes a project's host, or makes it again: deploys its stack, starts it and waits, runs `sync`
and `bootstrap`, then `sync` again (`resync`, D132), records it `ready`, and places the project's
pending leases** (D46, D48, D55). The
EC2 driver starts it detached when a lease needs a host, as `agentspace-operator provision -Host
<project>` with no other argument, and from v0.12 with `-Platform <platform>` after it for a host
not on `linux/arm64` (architect, 2026-11-26, for v0.12-T01, pin P30), and with the environment [Environment
variables](#environment-variables) gives a detached run ([driver.md, Starting a provisioning
run](driver.md#starting-a-provisioning-run); P12, architect, 2026-11-20, for v0.07-T01); **a person
MAY run it too** (D55), and a run by hand is recorded and logged the same way (P2, architect,
2026-11-20, for v0.07-T01). `-Host` is required ([Command line](#command-line), the host checks).
**`provision -Host swimcoach` provisions swimcoach's host, `agentspace-host-swimcoach`, as any
project's**, and a project list without swimcoach's entry refuses it (D54, D128). **A run
on a host whose record is `ready` never changes its `state`** (P3, architect, 2026-11-20, for v0.07-T01; D48): the
ProxyCommand refuses its project's ready leases on a host that is not `ready` ([From the
ProxyCommand](#from-the-proxycommand)), so marking a `ready` host anything else would cut every lease of the project for the
run's length, and for good if a step failed. `creating` and `failed` apply only to a host that was
never `ready`. The files the run sends are written in one folder of its own for the whole run
([The operator's folder, one per command](#the-operators-folder-one-per-command)).

**From v0.12 a run makes the project's host on one platform** (D91): `provision -Host <project>
-Platform <platform>`, or the `linux/arm64` host without `-Platform`, as before v0.12. The EC2
driver starts a run for a lease's host on the lease's platform, with `-Platform <platform>` after
`-Host <project>` for a platform other than `linux/arm64`, and with no `-Platform` for
`linux/arm64`, so a `linux/arm64` run's command line is unchanged byte for byte (architect,
2026-11-26, for v0.12-T01, pin P30; [driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run)). **Every step
below acts on that host alone**: its record, its folder's log and lock, its stack, its leases on
that platform, and the steps its platform's seam supplies ([The platform
seam](#the-platform-seam)). Runs for two hosts of one project are two runs, each under its own
host's lock, and MAY run at once.

**From v1.06 a run on a host whose record was `ready` MAY make a quick start in place of the steps
below from step 4 on** (D160 L2, D162; [The quick start](#the-quick-start)): it starts the host,
waits for it, records it `ready` and places the project's pending leases, and skips the deploy,
`sync`, `bootstrap` and `resync`. **Every other run is the full run these steps describe**, and
the run alone chooses; `provision`'s command line, and what starts it, are unchanged (D162 Q1).

**From v0.09 a run also sizes its host: a resize is a provisioning run** (D68, as D71 changed it).
**`provision`'s command line is unchanged**: the driver starts `provision -Host <project>` as
before, and a person runs it the same way. The run finds its instance type itself, at its deploy
step, from the project's leases in the lease state file (step 4), and passes it to that step as
`-InstanceType` only when no live `ready` lease holds the host (D68's change note; architect,
2026-11-23, for v0.09-T01, pin P2(a)). **A resize runs every step below, entire**, as a full run on a
`ready` host does (D48, D71): deploy, start, `sync`, `bootstrap`, `resync` (D132), record
and place, each safe to repeat. **A resize is never a quick start**, since a decided type that
differs gives the size reason ([The quick start](#the-quick-start)). **A run never takes a `ready` host out of `ready`, a resize included** (D48, D68):
a host is resized with its record `ready`, its project's `pending` leases waiting on the run, and
a failed deploy leaves the host the type it had, its record with no type, whether the run was to
pass a type or none (step 4.2; architect, 2026-11-23, for v0.09-T01, pins P26 and P30), the
failure logged in `provision.log` and the leases `pending` for the next run. The steps, in order:

1. **Finds the project's record**, reading the host registry without its lock, after the command
   line's `-Host` checks. **The project list is read only when there is no record** (P14,
   architect, 2026-11-20, for v0.07-T01), so a project list that is not valid never fails a run on
   a host that has a record. **A project with no record that is not in the
   project list is refused** with
   `agentspace: Project '<project>' has no host and is not in <path>, so no host is made for it.`,
   where `<path>` is the project list's full path, exit 1, writing nothing, its log and its host's
   folder included (D54; P2 and P19, architect, 2026-11-20, for v0.07-T01; the message is
   confirmed by the architect, 2026-11-20, for v0.07-T01). A project with a record is provisioned whatever the list holds (D54).
   A project list that cannot be read, for a project with no record, fails as [The host registry,
   as the operator uses it](#the-host-registry-as-the-operator-uses-it) says, writing nothing.
   **From v0.12 the record is the project's on the run's platform, and the list is read when the
   project has none there** (D91): **a host that already exists on the platform is provisioned
   whatever the list says**, as D54 provisions a project with a host. With no record on the
   platform, the run goes on only when the project's entry approves the platform ([The host
   registry, as the operator uses it](#the-host-registry-as-the-operator-uses-it); architect,
   2026-11-26, for v0.12-T01, pin P4), and is otherwise refused **before any AWS call**, exit 1,
   writing nothing, its log and its host's folder included (architect, 2026-11-26, for v0.12-T01,
   pins P3 and P44):
   - **A project with no entry, on any platform:** the message above, with `'<project>'` the
     project, never the host name, so it is unchanged byte for byte on every platform and
     [Messages](#messages)' host-name rule does not rewrite it (architect, 2026-11-26, for
     v0.12-T01, pin P58), as the EC2 driver's no-entry message is unchanged
     (architect, 2026-11-26, for v0.12-T01, pin P3).
   - **A project whose entry does not approve the platform**, an entry whose `platforms` omits it,
     `linux/arm64` included, or an entry with no `platforms` and a platform other than
     `linux/arm64`, with a message naming the project, never the host name, and the platform, which
     [Messages](#messages)' host-name rule does not rewrite:
     `agentspace: Project '<project>' has no host on <platform>, and <path> does not approve that platform for it, so no host is made for it.`
     (architect, 2026-11-26, for v0.12-T01, pin P58)
2. **Opens its log, then takes the run's lock** (P14, P18 and P19, architect, 2026-11-20, for
   v0.07-T01):
   - **It opens `%USERPROFILE%\.agentspace\hosts\<project>\provision.log` for append itself**,
     the host's folder being `hosts\<project>.<os>-<arch>\` from v0.12 for a host not on
     `linux/arm64`, as for its lock below (D91),
     creating the host's folder and the file if they are missing, and keeps it open until the run
     ends (its log, below). **A run that cannot open its log exits 1 and writes nothing
     else**: no record, no lock, no file. It prints
     `agentspace: Cannot open the provisioning log <path>: <error>.` to its stderr, which for a
     detached run goes nowhere (the message is confirmed by the architect, 2026-11-20, for v0.07-T01).
   - **Then it takes the run's lock, `%USERPROFILE%\.agentspace\hosts\<project>\provision.lock`,
     without waiting**, and holds it until the run ends (D55; P10, architect, 2026-11-20, for
     v0.07-T01). **A lock another run holds fails the run**: it writes one line to its log,
     `<time> run failed reason=A provisioning run for '<project>' is already running.`, prints that
     message as `agentspace: A provisioning run for '<project>' is already running.`, exits 1, and
     writes no record and nothing else (P18, architect, 2026-11-20, for v0.07-T01). A lock that
     cannot be taken for any other reason fails the same way, with
     `agentspace: Cannot take <path>: <error>.` as the message and the line's reason. Both
     messages are confirmed by the architect, 2026-11-20, for v0.07-T01. **From v0.09 a person's
     `deploy` of the host holds the lock for its life too** ([deploy](#deploy); architect,
     2026-11-23, for v0.09-T01, pin P34), and a run that finds it held then fails the same way,
     with the same line and message, since the lock does not say who holds it. The lock file's rules are [state.md, The provisioning
     run's lock](state.md#the-provisioning-runs-lock)'s.
3. **Records the run's start, under `hosts.lock`**, re-reading the registry, and sets
   `last_attempt_at` to now, the run's start, in UTC in state.md's timestamp form (P2, architect,
   2026-11-20, for v0.07-T01). **The same write removes the record's `last_success_at`** when it
   holds one (D77; architect, 2026-11-24, for v0.10-T01, pin P24), so a run that has begun never
   reads as one that succeeded, and a success is only ever of the run that wrote it:
   - **No record:** it adds
     `{"project":"<project>","stack":"agentspace-host-<project>","state":"creating"}` (D44, D55),
     with `last_attempt_at` and no `last_success_at`. **From v0.12 that is a `linux/arm64` host's
     record, written with no `platform`, as before v0.12, and a host of another platform's record
     holds `platform`, its normalized platform, and its own stack's name**,
     `agentspace-<os>-<arch>-host-<project>` (D91; architect, 2026-11-26, for v0.12-T01, pin P16;
     [state.md, The host registry](state.md#the-host-registry) owns the member). **It is appended
     at the end of the file**, every other record left where it was (architect, 2026-11-26, for
     v0.12-T01, pin P46).
   - **A record that is `creating` or `failed`:** it sets `state` to `creating` too.
   - **A record that is `ready`: `last_attempt_at` is the only member it writes**, and the only
     one it removes is `last_success_at`, and `state`
     stays `ready`, so the project's ready leases keep reaching the host while the run works on it
     (P3, architect, 2026-11-20, for v0.07-T01).

   Then it logs `run begun` and prints `Provisioning the host of '<project>'...`.
4. **Finds its instance type, then deploys the host's stack, in five steps** (D68, as D71 and its
   change notes changed it; architect, 2026-11-23, for v0.09-T01, pin P26, which replaces pin
   P13's read of the lease state file without a lock). **The run holds `provision.lock`
   throughout, and takes the other two locks only in the order of the locks**: `provision.lock`,
   then the lease state lock, then `hosts.lock` ([state.md, The order of the
   locks](state.md#the-order-of-the-locks); [driver.md, Lock order](driver.md#lock-order)). What
   the EC2 driver's functions decide here, and what place sees of it, are
   [driver.md, A resizing run](driver.md#a-resizing-run)'s; this step owns its failures and its
   log lines.
   1. **Takes the lease state lock, then `hosts.lock`**, waiting for each as a lease command that
      changes leases does, up to 30 seconds ([state.md, The lease state
      lock](state.md#the-lease-state-lock); [state.md, The host registry
      lock](state.md#the-host-registry-lock)). The lease state lock is `<state folder>\leases.lock`
      in the state folder `AGENTSPACE_STATE_DIR` names, else `%USERPROFILE%\.agentspace`
      ([Environment variables](#environment-variables)), the folder whose leases step 9 places. **A
      lease state lock not taken within its 30 seconds** fails the step with
      `agentspace: The lease state lock <path> is held by another program; try again.`, in the form
      of the host registry lock's message ([The host registry, as the operator uses
      it](#the-host-registry-as-the-operator-uses-it)), and **one that cannot be opened for any
      other reason** with `agentspace: Cannot take <path>: <error>.`, the form of the run's own
      lock's message (step 2), `<path>` being the lock's full path (both messages: architect,
      2026-11-23, for v0.09-T01, pin P35); `hosts.lock` fails with the host registry's messages.
      Each fails the step before any call to AWS and before any write, so the
      record keeps its type and the leases stay `pending`.
   2. **Removes the record's `instance_type` and writes the registry, then releases `hosts.lock`**,
      whether it will pass a type or none (pin P26): it re-reads the registry under the lock, and
      changes nothing else in it, **but from v1.06 the same write removes the record's
      `full_run_at` and `fingerprint` with the type** (D162 Q2), so a full run that fails or is
      killed after this step leaves neither, and the next run is a full run too ([The quick
      start](#the-quick-start)). A record that holds none is left as it is. A registry that cannot
      be read or written fails the step with the host registry's messages, before any call to AWS;
      a write that fails leaves the file as it was, and the stack, which nothing has changed, still
      has that type. **From here until step 4.5 writes the type, the EC2 driver's place finds the
      record with no type, and answers a new lease `pending`** ([driver.md, On a `ready`
      host](driver.md#on-a-ready-host), row 2; pin P2).
   3. **Reads the lease state file**, `<state folder>\leases.json` beside that lock, whole and
      read-only, **under the lease state lock still held**, and writes nothing to it. It takes one
      reading's time, decides each lease's state by it, as [state.md, Live leases and the lease
      horizon](state.md#live-leases-and-the-lease-horizon) decides it, and **finds the type**:
      - **From v0.12 only the project's leases on the run's platform count, here and below**: a
        record whose normalized `platform` is the host's (D91: "a resize counts the project's
        leases on that platform alone"). Which records the EC2 driver's `resize_target` reads is
        [driver.md, Sizes and instance types](driver.md#sizes-and-instance-types)'s, and its map
        gives the platform's type (D94).
      - **When the project holds a live lease whose state at the reading's time is `ready`**, an
        unexpired stored `ready` record of the project, **no type is found**, so the host keeps
        its size while a `ready` lease holds it (D66: "a host is resized only while no ready lease
        holds it"; D68's change note; architect, 2026-11-23, for v0.09-T01, pin P2(a)). Its deploy
        then passes no `InstanceType`, so the stack's change set holds no resize and the host is
        not stopped, and step 4.5 still records the type it reads back.
      - **Otherwise the type is what the EC2 driver's `resize_target(<every record of the file>,
        <project>)` gives** ([driver.md, Sizes and instance
        types](driver.md#sizes-and-instance-types); D71's pin): the instance type of the largest
        size among the project's `pending` records whose `driver` is the EC2 driver's name and
        whose size is in `SIZES`, the leases a run would place, or none (pins P18 and P20). **The
        run never maps a size to a type itself** (D67: the map is the driver's alone). A `pending`
        lease the host the run leaves does not meet is the driver's to answer, in step 9 (pin P1;
        [driver.md, place_pending](driver.md#place_pending)).
      - **A missing file holds no leases** (pin P26, as P13 had it), so no lease holds the host, no
        type is found, and the run goes on with none. Unlike the guard, which MUST NOT read a
        missing file as "no leases" ([guard](#guard), step 3), the run decides only whether to
        change a size, and a missing file asks for no change.
      - **A file that cannot be read, or is not valid by state.md's checks, two records with one
        `id` among them, fails the step** before any call to AWS (pin P26), with
        `agentspace: The lease state file <path> cannot be read: <reason>.`, `<path>` and
        `<reason>` as the guard writes them ([guard](#guard), step 3), as every failure of the
        deploy step fails ("When step 4, 5, 6 or 7 fails", below), logged as `deploy failed`. **The
        record is left with no type**, which step 4.2 removed, and the leases stay `pending`: a run
        that cannot read the leases does not guess at a size, and the next run tries again and
        records the type (D36). That costs one run.
   4. **Releases the lease state lock, and only then calls AWS**: [deploy](#deploy)'s existence
      check and its steps 1 to 5, with `-Host <project>`, and with `-InstanceType <type>` when step
      4.3 found a type and without it when it found none, and never its step 6, since step 6 here
      is `sync` (D46). It holds no lock but `provision.lock` during the calls to AWS. **It runs
      under the `provision.lock` the run took at its step 2, and takes nothing more**: unlike a
      person's `deploy`, the step never tries that lock, which its own run holds (architect,
      2026-11-23, for v0.09-T01, pin P34; [deploy](#deploy)).
      Without a type, a stack that exists keeps its `InstanceType`'s previous value, and a stack
      the step creates takes the template's default, but for its platform's image, which it is
      always given (P13 of v0.07-T01, D67; dev lead, 2026-11-28, for v1.0-T00, pin L2).
      With a type, deploy's step 4 finds the type already removed by step 4.2, and removes it again
      only if another writer recorded one since. Its step 5 writes the instance ID into the record,
      as before.
      **From v1.11, when the stack is to be created and no zone of the current region offers the
      size asked** ([Where a new host goes](#where-a-new-host-goes); D183 Z2), no stack is made, and
      the step first calls the EC2 driver's `refuse_unoffered_keyed` for the host, which takes the
      lease state lock again, once per lease, and answers `unsatisfiable`, with one reason,
      `no_capacity`, each `pending` lease of the project on the run's platform, placed by the
      driver, whose size's type no zone with a subnet in the network offers ([driver.md,
      Unsatisfiable requests](driver.md#unsatisfiable-requests)). A lease whose type is offered
      stays `pending`. Each lease it answered is logged `place refused lease=<id>`, each it could
      not answer `place failed lease=<id> reason=<message>`, and a call that fails as a whole
      `place failed reason=<message>`; then the step fails, logged `deploy failed` with
      `agentspace: No zone of region '<region>' offers instance type '<type>'; no stack was made.`,
      as every failure of the step (Its log, below).
   5. **Once the stack's deploy has succeeded, deploy's step 5 writes the type `describe-stacks`
      reads back** as the record's `instance_type`, under `hosts.lock` alone, with the instance
      ID, holding no lock but `provision.lock` during the AWS call (D67, D71; architect, 2026-11-23, for v0.09-T01, pins
      P11 and P23). It does so on every run, whether it passed a type or none, so each host's first
      run after v0.09's install records its type, and after a successful deploy step the record
      holds the stack's type.

   **Why the order closes the race** (pin P26). A `create` holds the lease state lock for its whole
   place, so it is either wholly before step 4.1 or wholly after it. **Wholly before**, its
   `ready` lease is in the file step 4.3 reads, and the run passes no type, so the host is not
   resized under it. **Wholly after**, it finds the record with no type and answers `pending` by
   pin P2, until step 4.5 writes the type the host then has ([driver.md, A resizing
   run](driver.md#a-resizing-run)). **A deploy step that fails, or a run killed, anywhere after
   step 4.2 leaves the record with no type, by design** (architect, 2026-11-23, for v0.09-T01,
   pin P30), whether it was to pass a type or none; the next run records it.

5. **Starts the host and waits for it** ([Starting a host](#starting-a-host-and-waiting-for-it)),
   as `up` does, with no push. **A start it asks for gets one line in `start.log`, right before
   the call**, as a quick start's does; a start that CloudFormation makes, with a new stack or a
   resize, is no `ec2 start-instances` and gets none ([state.md, The start
   log](state.md#the-start-log)).
6. **Runs `sync`**: every step of [sync](#sync), with `-Host <project>`, its patch wait and its
   forced push included. So a new host's first run has its patch run before its first lease is
   placed, with no 15-minute wait of `up`'s (D61's change, #0163); a wait that runs out fails the
   step as [The patch wait](#the-patch-wait) says. **A wait that ended on `failed` is recorded in
   the step's line**, `sync done; the patch run failed, see the host's journal` in place of
   `sync done` (architect, 2026-11-21, for v0.08-T01, pin P27), since a detached run's
   warning reaches no one ([Its log](#provision), below).
7. **Runs `bootstrap`**: every step of [bootstrap](#bootstrap), with `-Host <project>`. **Then it
   runs `resync`: `sync` once more, every step of [sync](#sync) with `-Host <project>`, as `sync
   -Quiet` runs it** (D132; the architect's ruling Q1 for v1.0-T05), so none of its progress lines
   or warnings is printed, whatever the run's own `-Quiet` says, while its programs' output passes
   through to the run's streams as step 6's does. **Each warning its `sync` gives MUST reach the log
   instead** (D138 S1; #0325): as a line of its own, `resync warning reason=<message>`, the message
   masked as every reason is, written as the warning is given, so it comes before `resync done` (or
   `resync failed`) and in the order given, and a warning is not lost when the resync then fails.
   **The swap step's warning is `install.sh`'s own stderr line, not one of `sync`'s** (D138 S1,
   "Ruled again for #0350"), so the install's warnings are read back from the host (D138 S1,
   "Ruled a third time for #0350", which replaced the line-by-line reading of the install's
   stderr and its drain): **the operator MUST NOT read a child's stderr through a pipe**, and the
   resync's install, like every other ssh, runs with its streams inherited, its stderr passing
   through to the run's unchanged. `install.sh` also appends each of its `install.sh: warning: `
   lines to `/var/lib/agentspace/install-warnings` on the host, which it empties as it begins
   ([What sync installs](#what-sync-installs)). **After the resync's staged install (its `sync`'s
   row 4 ssh) has exited 0, and only then**, the operator removes its local copy,
   `install-warnings` in the host's own folder beside `provision.log` (a copy that is not there is
   no error), and copies the file back with one plain `scp -o ClearAllForwardings=yes -q
   <alias>:/var/lib/agentspace/install-warnings <the local copy's full path>`, its streams
   inherited. Each line of the copy, split at each line feed, a carriage return before one
   dropped and a last line with no line feed kept, that starts `install.sh: warning: ` (and no
   other line, one that only holds it further along included) is logged as `resync warning
   reason=<the rest of the line after that prefix>`, masked as every reason is, in file order; a
   byte that is not UTF-8 is written as U+FFFD. The copy is then removed, a failure ignored. These
   lines come before the patch wait's, and before any later warning the resync's `sync` gives.
   **A copy that fails MUST log exactly one line,** `resync warning reason=The install's warnings
   could not be read back from the host.`, and nothing else: an `scp` that cannot be started or
   does not exit 0, or a copy that cannot be read. Nothing is printed, the resync goes on and ends
   `resync done` if nothing else fails, and the run's exit code is unchanged. **A failed install
   copies nothing back**: the resync fails as before, `resync failed`. **A platform whose install
   keeps no warnings file copies nothing back**: `windows/amd64` (the sync row's install warnings
   path, [The platform seam](#the-platform-seam)). Step 6's `sync`, and every `sync`, `sync -All`
   and `deploy` outside a provisioning run's resync, copy nothing back, and their row 4 is as it
   was. **It is what makes a new host's swap file**: step 6's `sync` ran before the bootstrap's marker existed, so its
   swap step made nothing ([What sync installs](#what-sync-installs)). It logs `resync done`, or
   `resync failed` with the failure's message as its reason. **A failed `resync` ends nothing**: the
   host is usable, the run goes on to step 8 and records it `ready`, it prints no warning of its
   own, and the run's exit code is what it would have been without it; the next `sync` makes the
   swap file. A full run on a `ready` host, a resize included, runs it too, as it runs every step; a quick start skips it ([The quick start](#the-quick-start)).
8. **Records the host `ready`, under `hosts.lock` alone**: `instance_id` the ID step 4 read,
   `last_attempt_at` left as step 3 wrote it, and `state` `ready` for a host that was not `ready`;
   a record that was `ready` keeps `ready`, and only its `instance_id` is updated, when the run
   learned one that differs (P3, architect, 2026-11-20, for v0.07-T01). **It never writes
   `instance_type`**, which step 4's deploy recorded, and leaves it as it finds it (D67). **It
   never writes `last_success_at` either**, which step 9's end alone writes. Then it releases
   `hosts.lock` (D48; P10, architect, 2026-11-20, for v0.07-T01). It logs `record done` and prints
   `Recorded the host of '<project>' as ready.`
9. **Places the project's pending leases**, by calling the EC2 driver's `place_pending` for the
   project, from v0.12 for the project and the run's platform, so only the project's `pending`
   leases on that platform are placed on this host (D91; [driver.md,
   place_pending](driver.md#place_pending)), which places every `pending` lease of the project as `create` places one, one at a
   time: it takes the lease state lock once per lease and re-reads the lease state file each time,
   so no hold spans several placements, and it removes a killed placement's leftover files before
   it places a lease (D48; P3 and P14, architect, 2026-11-20, for v0.07-T01; [driver.md,
   place_pending](driver.md#place_pending)). **From v0.09 it places only the leases the host now
   meets, by the type step 4 recorded, and answers the others** (D68's change note; architect,
   2026-11-23, for v0.09-T01, pin P1): a `pending` lease the host does not meet becomes
   `unsatisfiable` with `no_capacity` when a live `ready` lease holds the host, and stays `pending`
   for the next run when none does. Which lease it places and what it answers the rest are
   driver.md's, and the run logs what the call returns, as below.
   The operator links the driver's crate, and starts no
   program for this. **The driver's `Context` for the call is built from the run's environment as
   the lease CLI builds its own**: the state folder, the ssh folder and the ProxyCommand line
   ([Environment variables](#environment-variables); P12, architect, 2026-11-20, for v0.07-T01).
   **The default ProxyCommand line names the program found beside the run's own executable**,
   `agentspace-operator.exe`'s folder, as the lease CLI finds it
   ([How each program finds the others](#how-each-program-finds-the-others); P15, architect,
   2026-11-20, for v0.07-T01). When it is not there, each lease's placement fails and the lease
   stays `pending`, so every lease of the run stays `pending`; the call itself succeeds, as for
   any lease it leaves `pending`. **The run then fails before step 9**:
   step 6's operator alias needs the same program (architect, 2026-11-21, for v0.07-T04).
   `AGENTSPACE_PROXY_COMMAND`, when the run has it, replaces the whole line. It logs `place done`.
   **A lease the call could not place while the call succeeds is logged and not warned**: one
   `place failed lease=<id>` line each (below), and the run goes on (architect, 2026-11-21, for
   v0.07-T04). **So, from v0.09, is a lease the call answered or left for the host it does not
   meet**: one `place refused lease=<id>` line for each it answered `unsatisfiable` with
   `no_capacity`, and one `place left lease=<id>` line for each it left `pending` for the next run
   (below; architect, 2026-11-23, for v0.09-T01, pin P37). **A failure of the call as a whole
   leaves the host `ready` and the leases `pending`**: it logs `place failed` with the reason, warns
   `agentspace: The pending leases of '<project>' could not be placed: <reason>; the next run places
   them.`, where `<reason>` is the failure message without its `agentspace: ` prefix and its last
   period (architect, 2026-11-21, for v0.07-T04), and the run goes on to step 10 and exits 0 (P3;
   the warning and the exit code are confirmed by the architect, 2026-11-20, for v0.07-T01). The
   next run P2's rule allows places them.

   **Then, when the run succeeded, it records the success** (D77; architect, 2026-11-24, for
   v0.10-T01, pins P22, P23 and P24), after step 9's call has returned and before step 10 and the
   `run done` line, still holding `provision.lock`:
   - **A run has succeeded only when the call returned without error and no lease was failed or
     left** (pin P22): the log has no `place failed` line, whether for the call or for a lease, and
     no `place left lease=<id>` line. A lease the call placed or answered `unsatisfiable`, `place
     refused` included, is not a failure. **When it did not succeed, the run writes nothing** and
     goes on as it did before v0.10, so the 5 minutes hold for the next start
     ([driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run), step 2): a
     run whose placing failed for one lease still exits 0, and counting it a success would make
     every `get` of that stranded lease start a run at once. **A residual, accepted** (pin P22): a
     `pending` lease whose size is not in `SIZES`, which the call neither places nor answers
     (above), is invisible to it, and still waits 5 minutes for each start.
   - **The write takes `hosts.lock` alone**, as step 8's does (pin P23): it takes the lock, re-reads
     the registry, sets this member only, and writes. It holds no lease state lock then, since
     `place_pending` dropped each of its holds, so the lock order is kept ([driver.md, Lock
     order](driver.md#lock-order)).
   - **It sets `last_success_at` to the time the run ended**, now, in UTC in state.md's timestamp
     form. The next start reads the run as succeeded when that is at or after the `last_attempt_at`
     step 3 wrote, the two compared as instants (pin P24).
   - **From v1.06 a full run's success also records its fingerprint** (D162 Q2): in the same write,
     it sets `full_run_at` to the same string as `last_success_at` and `fingerprint` to the one the
     run computed at its start, but **only when step 7's `resync` logged `resync done`**. A full run
     whose resync failed, or whose fingerprint could not be made, records `last_success_at` alone,
     with neither member, so the next run is a full run. A quick start's success records
     `last_success_at` alone, and keeps both members as it read them ([The quick
     start](#the-quick-start)). A run that did not succeed by this list writes neither.
   - **A write that fails** (the lock not taken, the registry not readable, a write that fails)
     **is logged and changes nothing else**: one line, `<time> success failed reason=<why>`, with
     the registry's message as the reason, no warning, no change to the record and no change to the
     run's exit, which is as it would have been, so the next start waits 5 minutes. A write that
     succeeds adds no line of its own.
10. **Prints where the sign-in procedure is** (D52), as the run's last line, **only for a host
    that was not `ready` when the run began**, since a host that was
    already `ready` has had its sign-ins (the condition is confirmed by the architect, 2026-11-20, for v0.07-T01):
    `If the project has no GitHub token stored (agentspace-operator github-token), sign gh in on this host once, by hand, under a lease: see "Signing in on a new host" in the agentspace README.`
    **The line is exactly that, byte for byte** (architect, 2026-11-21, for v0.08-T01, pin P20). It
    replaces v0.07's line, which sent a person to `agentspace-operator status -Host <project>`
    first for a one-hour certificate: from v0.08 a host runs only while its project holds a live
    lease (D56), so the sign-ins are made under a lease, as the README's procedure says. The procedure is written in the README (D52); the heading named here is
    confirmed by the architect, 2026-11-20, for v0.07-T01. E0.08-T03-S05 (#0181) builds the new
    line in `agentspace-sync`. It logs `run done`, releases `provision.lock`, and exits 0.
    **For a `windows/amd64` host the line names the README's Windows procedure, and is exactly**
    `Sign gh in on this host once, by hand, under a lease: see "Signing in on a new Windows host" in the agentspace README.`
    (architect, 2026-11-26, for v0.12-T02, pin P14, worded for v0.12-T03). Both Linux platforms keep
    the line above, byte for byte. **From v1.10 both lines name gh alone** (D181 G1, worded by the
    architect for #0491): Claude Code and Codex need no sign-in on a host, a Linux host needs gh's
    only when its project has no GitHub token stored on the laptop, and a Windows host keeps its hand
    sign-in of gh (D181 G9).

**A host is `ready` for leases before the sign-ins** (D52): `ready` means a connection is expected
to succeed (lease-api.md, States), not that an agent can work there yet.

**When step 4, 5, 6 or 7 fails**, step 7's `resync` excepted (it ends nothing, D132), the run:
- **Logs `<step> failed` with the step's failure message as its reason** (the step names are below).
- **Records the failure under `hosts.lock`, for a host that was never `ready`**: `state` `failed`,
  `last_attempt_at` left as step 3 wrote it, and `instance_id` kept when the run learned one (P2).
  **A record that was `ready` when the run began is not written at all**: the failure is logged,
  and the record stays `ready`, with the `last_attempt_at` step 3 wrote (P3, architect, 2026-11-20,
  for v0.07-T01). A registry that cannot be written then is logged, and changes nothing else.
  **Neither write touches `instance_type`, and nothing undoes what the deploy step wrote of it**
  (architect, 2026-11-23, for v0.09-T01, pins P11, P12, P26 and P30): after a deploy step that
  failed after its step 4.2, the record holds no type, whether the run was to pass a type or none;
  after one that failed in step 4.1, or on step 4.2's own write, the type it held before, which the
  stack still has, since no call to AWS was made; after a later step fails, the type the deploy
  recorded (D67, D68).
- **Prints the step's own failure message as its last line**, releases `provision.lock` and exits 1.
- **Leaves the project's leases `pending`, never `unsatisfiable`** (D48): a later `create` or `get`
  for the project starts another run, at most once every 5 minutes (P2; driver.md).
- An expired AWS sign-in is such a failure, with #0034's message, logged like any other.

**When step 3 or step 8 cannot change the registry** (its lock not taken, or a write that fails),
the run logs `run failed` or `record failed` with the registry's message, prints that message,
records nothing more, releases `provision.lock` and exits 1. A run that stopped at step 8 leaves
the record as step 3 and step 4 left it: `creating` with the instance ID step 4 wrote, or `ready`
for a host that was `ready`, so the next run P2 allows starts again from step 1.

**A run that is killed**, at any step, ends with no line of its own. **Its lock goes with its
process**, since the operating system releases it however the run ends ([state.md, The
provisioning run's lock](state.md#the-provisioning-runs-lock)). **Its record stays as it last
wrote it**: `creating` for a host that was never `ready`, and `ready` for one that was, with the
`last_attempt_at` of its start, so the next run P2's rule allows comes at least 5 minutes after
it. **That run starts at step 1, and every step is safe to run again**: the deploy step finds the
stack in whatever state the killed run left it (the existence check, [deploy](#deploy)), `sync`
and `bootstrap` repeat safely, and `place_pending` removes a killed placement's leftover files
before it places a lease. The killed run's folder under `operator\` is removed by the 24-hour
sweep ([The operator's folder, one per command](#the-operators-folder-one-per-command)).

**Its log, `%USERPROFILE%\.agentspace\hosts\<project>\provision.log`** (P4, architect, 2026-11-20,
for v0.07-T01: D55's path wins over D48's `<state folder>\hosts\<project>.log`), and from v0.12
`hosts\<project>.<os>-<arch>\provision.log` for a host not on `linux/arm64` (D91). **The run opens
it for append itself, at step 2, and writes every line of it**, a run by hand as a detached one
(P14, architect, 2026-11-20, for v0.07-T01). The run appends
one line per step, each line landing whole at the end of the file even when two processes write at
once, and drops a line it cannot write after 5 tries 50 ms apart, as the keeper does with its own
([keeper.md, Log lines](keeper.md#log-lines)). A dropped line changes nothing the run does. The
file's bytes and access rules are [state.md, A host's folder](state.md#a-hosts-folder)'s; it is
never rotated. **A line is** (architect, 2026-11-20, for v0.07-T01):

```
<time> <step> <outcome>[ type=<type>][ placed=<n>][ lease=<id>][ reason=<reason>]
```

- **`<time>`** is the time the line is written, in UTC, as `YYYY-MM-DDTHH:MM:SSZ`, the form of the
  keeper's lines.
- **`<step>`** is one of `run`, `deploy`, `start`, `sync`, `bootstrap`, `record` and `place`, and,
  from v0.10, `success` (architect, 2026-11-24, for v0.10-T01, pin P23), and, from v1.06, `quick`
  (D162 Q5; below), and, from v1.0-T05,
  `resync`, whose line comes after `bootstrap done` and before step 8's: `resync done`, or
  `resync failed reason=<message>`, after which the run goes on (D132; step 7), either of them
  preceded by one `resync warning reason=<message>` line for each `install.sh: warning: ` line of
  the install warnings file the resync copies back from the host, in file order, or by the one
  line that says it could not be read back, then one for each warning the resync's `sync` gave, in
  the order given (D138 S1, ruled a third time for #0350; step 7). **`success` has one
  line, `success failed`**, `<time> success failed reason=<why>`, `<why>` the failure message of the
  write of `last_success_at`, written after step 9's lines and before `run done` (step 9, above). A
  write that succeeds has no line, so no log line says that a run recorded its success.
- **`<outcome>`** is `begun` (for `run` and, from v1.06, `quick`), `done`, `failed`, or, from v0.09,
  `refused` or `left` (for `place` alone; architect, 2026-11-23, for v0.09-T01, pin P37), or, from
  v1.06, `skipped` (for `quick` alone; D162 Q5), or, from v1.2,
  `warning` (for `resync` alone; D138 S1), which is no step's closing line and takes the same
  `reason=` as `failed` does, with no other field. Its reason is the rest of an `install.sh:
  warning: ` line of the install warnings file the resync copied back, `The install's warnings
  could not be read back from the host.` when the copy failed, or a warning `sync` gave. A
  run's lines are `run begun`, then `done` or `failed` for each step it reached, in order, step 9's
  lines for each lease after its `place done` (below), then `success failed` when it could not write
  its success, then `run done` when it succeeded.
  A run whose step 2 found the lock held, or could not take it, writes one line, `run failed`,
  with no `run begun` before it. **The one line with more after `done`** is step 6's when its
  patch wait ended on `failed`: `<time> sync done; the patch run failed, see the host's journal`,
  exactly, with no other field (architect, 2026-11-21, for v0.08-T01, pin P27).
- **`reason`** is written for `failed`, and from v1.06 for the `quick` step's `skipped` as well
  (D162 Q5), is the last field and runs to the end of the line: the
  failure message without its `agentspace: ` prefix, with each control character in it written as
  `?`. It MUST NOT hold the token or any text of the Bot credential ([Secrecy](#secrecy)), which no
  failure message holds.
- **Step 9, `place`, logs what `place_pending` did** (architect, 2026-11-21, for v0.07-T03): when
  the call succeeds, `place done placed=<n>`, `<n>` the number of leases it placed, then one line
  for each lease it did not place, in the order it tried them, `<id>` the lease's normalized ID:
  - **`place failed lease=<id> reason=<message>`** for each lease whose placement failed, or, from
    v0.09, whose `unsatisfiable` answer failed on a removal or a write, so that it stays `pending`
    ([driver.md, place_pending](driver.md#place_pending), steps 2.7 and 3.4); byte for byte as
    v0.07 had it.
  - **`place refused lease=<id>`**, from v0.09, for each lease `place_pending` answered
    `unsatisfiable` with `no_capacity` (pin P1), the host not meeting it while a live `ready` lease
    of the project holds the host.
  - **`place left lease=<id>`**, from v0.09, for each lease the host does not meet that it left
    `pending` for the next run, with no live `ready` lease holding the host.
  - **From v1.11, step 4 also writes `place refused lease=<id>` and `place failed lease=<id>
    reason=<message>` lines, with no `place done` before them**, when its creating deploy found no
    zone (step 4.4; [Where a new host goes](#where-a-new-host-goes)): one for each lease the EC2
    driver answered `unsatisfiable` there, or could not, in the order it judged them, then the
    step's `deploy failed` line. A call that fails as a whole writes `place failed
    reason=<message>` in their place. Step 9 is not reached.
  - **`place alias failed reason=<why>`**, from v1.0-T00, last and at most once, when the call's
    last write of the project's stable alias failed, `<why>` that failure's
    ([state.md, A project's stable alias](state.md#a-projects-stable-alias); D118; architect,
    2026-11-29, for v1.0-T00b, pin S-RUNLOG (P11)); every lease stays placed, so it MUST NOT count
    as a failure of the run (architect, 2026-11-24, for v0.10-T01, pin P22).

  `refused` and `left` lines carry no `reason` field, which stays `failed`'s alone, and the
  message of a refused lease's reason is in its lease record, not the log (architect, 2026-11-23,
  for v0.09-T01, pin P37). A `pending` lease whose `size` is not in `SIZES`, which `place_pending`
  neither places nor answers (pin P20), has no line. When the call fails as a whole, one
  `place failed reason=<message>`, with the warning above. `placed` and `lease` appear on `place`
  lines alone, `lease` on every `failed` line for a lease and on every `refused` and `left` line.
- **The `quick` step, from v1.06, logs the quick start's choice and its end** (D162 Q5, R3; [The
  quick start](#the-quick-start)), its lines coming after `run begun` and before the run's first
  `deploy` line:
  - **`quick begun`**, when the run makes a quick start. Its lines then are `quick begun`, `start
    done`, `record done`, step 9's lines and `run done`, with no `deploy`, `sync`, `bootstrap`
    or `resync` line. **A `success failed` line comes after step 9's lines**, as in a full
    run.
  - **`quick skipped reason=<reason>`**, when the run makes a full run and the choice has a
    reason to give. It comes after `run begun` and before the full run's first line, `deploy done`
    or `deploy failed`. `<reason>` is one of the nine below, each written exactly.
  - **`quick failed reason=<message>`**, when a quick start's start and wait failed, the message
    being the failure's, without its `agentspace: ` prefix. It comes after `quick begun` and
    before the full run's first line, which follows from step 4: `deploy done` or `deploy failed`.
    The start's own `start done` is not written for a quick start that failed.
  - **The nine `skipped` reasons**, in the order the choice tries them, the first that holds being
    the one logged:

    | Reason, exactly | When |
    |---|---|
    | `The host is not at the size asked for.` | The record holds a fingerprint, and its `instance_type` is absent, is not a type the EC2 driver's map holds for the host's platform, or is not the type step 4.3 would decide, when it decides one |
    | `The localswim checkout has uncommitted changes.` | The run's fingerprint could not be made because `git status --porcelain -z` of the localswim checkout listed an entry that counts ([The quick start](#the-quick-start)) |
    | `The fingerprint could not be made: <message>.` | The run's fingerprint could not be made for another reason. `<message>` is the failure's message without its `agentspace: ` prefix and its final period, one of those [The quick start](#the-quick-start) lists |
    | `The last full run is 7 days old or more.` | The record's `full_run_at` is 604800 whole seconds old or more, is after now, is absent, or cannot be read as a time |
    | `The system files differ.` | `system` differs from the recorded one |
    | `The CA differs.` | `ca` differs |
    | `CLAUDE.md differs.` | `claude_md` differs |
    | `The localswim CLI differs.` | `localswim` differs |
    | `The operator differs.` | `operator` differs |

    When more than one of the last five differ, the first in this order is logged.
  - **A `ready` record that holds no fingerprint** gets a `quick skipped` line only when the run's
    fingerprint could not be made (D162 R3), with the second or third reason above, whatever its
    `instance_type` and `full_run_at` hold, so a checkout that keeps every run full always says why.
    **It gets none when the fingerprint was made**, so the log of a host's first run after v1.06's
    install reads as a run's did before it. **A registry that cannot be read when the run first
    looks for a fingerprint counts as holding none**, so a fingerprint that was not made still logs
    its `quick skipped` line then.
  - **A record that was not `ready` gets no `quick` line**, whether or not its fingerprint could be
    made, and the run takes no lock for a choice it does not make. **Nor does a run on a record that
    holds a fingerprint, whose choice could not take the lease state lock, read the lease state file
    or read the registry again under that lock**: it goes on in full, and its step 4 reads the same
    files and fails as it does when they cannot be read.
- **`type`** is written on step 4's line alone, `deploy done` or `deploy failed`, when step 4.3
  found a type, and is that type, the value the run passed as `-InstanceType` (D68: a failed
  deploy is logged with what it was asked for, and leaves the host the type it had). A run that
  found none writes no `type`, so a run with no `pending` lease of a supported size logs
  `deploy done` as before v0.09. A step 4 that failed taking its locks, or reading the lease
  state file, found no type, and writes none. So `<time> deploy done type=m9g.2xlarge` is a
  resize's line, and
  `<time> deploy failed type=m9g.2xlarge reason=Stack deploy failed; see the stack events in the console.`
  a failed one's. The field is architect, 2026-11-23, for v0.09-T01, pin P24; state.md's [The
  provisioning run's log](state.md#the-provisioning-runs-log) gives the file's bytes, and this
  line's fields are this page's.
- **Every line of the log is written by the run itself, and is one of its own lines**
  ([state.md, The provisioning run's log](state.md#the-provisioning-runs-log)). No other program
  writes to the log. **A step that fails logs its whole failure message as the line's `reason`**,
  and for a program the step ran that message carries the program's own error text, as every
  operator failure does ([AWS failures](#aws-failures)), so the log holds what a person needs to
  see why a run failed. **The programs' other output is not copied into the log**: the operator
  hands each program's stdout and stderr to its own, so it goes to the run's streams (architect,
  2026-11-21, for v0.07-T03, replacing P14's "the output of the programs between its own lines",
  which the pinned `Aws` and `Remote` cannot carry; copying it is [Q35](#open-questions)). That
  output passes through to the run's stdout and stderr, and
  its progress messages go to its stderr, as for any command: a run by hand writes them where the
  person's shell sends them. **A run the driver starts detached has none of the CLI's standard
  handles**: its stdin, stdout and stderr are its hidden console's, which nothing reads or writes
  ([driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run); P14, architect,
  2026-11-20, for v0.07-T01, corrected for v0.07-T02), so its log is the only record of it. **A run
  MUST work whatever its streams are, null or a hidden console included, MUST NOT read its stdin**,
  and nothing it writes to its stdout or stderr can fail it.

**Stdout:** the output its steps pass through. **Stderr:** the messages above and those of its
steps. **Its log:** its own lines alone, as above. **Exit codes:** 0 when the host
is recorded `ready`, whatever step 9 did; 1 otherwise.
`-Quiet` quiets every step.

**Help:**

```
Usage: agentspace-operator provision -Host <project> [-Platform <os/arch>] [-Quiet]

Makes a project's host, or makes it again: deploys its stack, starts it and
waits, runs sync and bootstrap, records it ready in ~/.agentspace/hosts.json,
and places the project's pending leases. Its deploy gives the host the
instance type the largest of those leases needs, unless a ready lease holds
the host. -Platform picks the host's platform (default: linux/arm64). A
project's host on a platform is made only if ~/.agentspace/projects.json
approves that platform for it. One run per host at a time; each run logs to
provision.log in the host's folder under ~/.agentspace/hosts.

Lease commands start a run on their own when a lease needs a host; you can
also run it yourself.

Exit codes: 0 the host is ready, 1 failure.
```

#### The quick start

**From v1.06 a provisioning run on a host that was `ready` MAY only start the host, wait for it,
record it and place its leases, when nothing it would send the host has changed since its last full
run** (D160 L2; D162; Q30, closed by Terry on 2026-12-13). It is the run's own choice: the driver
starts a run as it did, `provision`'s command line is unchanged, and nothing outside the run
decides between the two (D162 Q1; [driver.md, Starting a provisioning
run](driver.md#starting-a-provisioning-run)). The choice is made after step 3 and before step 4,
on a fingerprint the run computes once, after the lock of step 2 and the record of its start.

**The fingerprint is five strings, the ones a full run would send the host now** (D162 Q2, Q3).
A full run records the ones it computed at its start, as `fingerprint` on the host's record,
beside `full_run_at`, the time that run ended ([state.md, The host
registry](state.md#the-host-registry) owns both members, their forms and their writers). A part is
made as follows, and a run MUST NOT build the localswim CLI to make one:

| Part | What it covers | How it is made |
|---|---|---|
| `system` | The host files `sync` copies and installs ([sync](#sync), step 3) | The SHA-256 of the platform's host files, which the operator carries (`box/system` on a Linux platform, `box/windows/` on Windows), sorted by name, each written as its name's UTF-8 bytes, one NUL byte, its length as 8 bytes little-endian, then its bytes. The order the files are listed in does not change it |
| `ca` | The CA's public key, which `sync` installs as the host's trusted CA | The fingerprint `sync`'s CA check gives, `SHA256:` and 43 characters ([sync](#sync), step 1). A CA that fails that check makes no fingerprint, with that check's message |
| `claude_md` | The laptop's `CLAUDE.md`, which `sync` copies ([sync](#sync), step 6) | The SHA-256 of `%USERPROFILE%\.claude\CLAUDE.md`, or `absent` when `sync`'s own test finds no such file. A file that is there and cannot be read makes no fingerprint |
| `localswim` | The localswim CLI `sync` builds and installs ([sync](#sync), step 7) | See below. It is never the built program's hash, since a build in each quick start would cost much of the time the quick start exists to save (D162 Q3) |
| `operator` | The operator itself, which sends all of the above | The SHA-256 of the running operator's own executable, read when the run computes the fingerprint. A program that cannot be read makes no fingerprint |

- **`localswim` is `absent` exactly when `sync`'s step 7 skips**: `go` not on `PATH`, or
  `C:\Projects\localswim` missing, checked first, and then nothing more runs. **Otherwise it is the
  checkout's commit, `git rev-parse HEAD`, 40 lowercase hex digits, one space, and the output of
  `go version` without its line end.** Each `git` runs with `-C <the checkout>` and
  `GIT_CEILING_DIRECTORIES` set to the checkout's parent, so a checkout inside another repository
  never reads that one's commit, and `go version` runs in the checkout. **The operator starts each
  as it starts its other programs, and never shows their error output**, since a `git` that fails
  can name the checkout's path there.
- **A part that cannot be read makes no fingerprint**, and the run is a full run. These are such
  reads: `git` missing while `go` and the checkout are there, since `sync` still installs the CLI
  (D162 Q3); a program that does not start or does not exit 0; output that is not of its form; and
  every other part's failure in the table. **A checkout with an uncommitted change that counts
  makes none either**, with a reason of its own, so a localswim checkout with such a change makes
  every run a full run until no such change is left (D162 R3). **What counts is read from
  `git status --porcelain -z`**, so a name with a space or a quote is read whole. **It passes over
  an untracked entry, `??`, one of whose path's components starts with `.` or `_` or is exactly
  `testdata`** (case-sensitive, the whole component), because Go passes over files and folders so
  named when it builds, so such a path does not change the CLI `sync` builds, but for the limits
  below (D171 G8, D172 K10). **An untracked `.gitignore`, `.gitattributes` or `.gitmodules`, in
  any folder, counts all the same**: git reads these three, and they can hide another change from
  its list, as a `.gitignore` can hide a new file that Go builds. **Every other entry counts**: an
  untracked path with no such component, any tracked change under such a name (` M .github/x`,
  `A  _x.go`, `M  x/testdata/y`), and a rename, whichever of its two paths is under such a name.
  Output whose last byte is not NUL is not of its form and counts. **The rule has three limits.**
  (1) Go does take in a file that a `//go:embed` pattern matches, whatever its folder, and a
  pattern that names a folder takes in a `testdata` below it. At D172 (2026-12-15) localswim's one
  such line, in `web/assets.go`, named seven files under `generated/`, none of them passed over; a
  later pattern that matches an untracked file so named makes the rule miss it. (2) A package
  under a folder so named is built when a tracked file imports it by its path, or `go.mod`
  replaces a module with it; a localswim that does so makes the rule miss its untracked files. (3)
  Git lists a folder that is wholly untracked as one entry, so one that holds nothing but such
  names still counts, which costs a full run and never a wrong quick start. The parts are read in
  the table's order, and the first that could not be read gives the failure. **The checkout's
  changes are read after its commit and before Go's version**, so with an uncommitted change Go's
  version is never read, and an uncommitted change is the reason only when no other part failed to
  be read and the commit was read.
- **The failure messages** a part gives, each as the log's `quick skipped` line carries it (below),
  are: `No git is on PATH, so the localswim checkout's commit cannot be read.`, `Reading the
  localswim checkout's commit failed.`, `The localswim checkout's commit is not 40 lowercase hex
  digits.`, `Reading the localswim checkout's changes failed.`, `Reading Go's version failed.`,
  `Go's version is not of its form.`, `The CA's fingerprint is not of its form.`, `The operator's own
  hash is not of its form.`, `The fingerprint's <part> is not of its form.`, `Cannot read <path>: <error>.` for `CLAUDE.md`, `The operator's own
  program cannot be read: <error>.`, the platform's own message when its files cannot be read, and
  the CA check's message.

**A run makes a quick start only when every one of these holds** (D162 Q4):
1. **The record was `ready` at the run's start**, as step 3 read it. A record that was `creating`
   or `failed`, and a host with no record, is always a full run. Ready is D153 F1's: running, with
   its boot-time patch run finished, so the quick start makes no ssh connection of its own.
2. **The host is at the size asked for**, read under the lease state lock, taken as step 4.1 takes
   it ([state.md, The order of the locks](state.md#the-order-of-the-locks)): the record's
   `instance_type` is a type the EC2 driver's map holds for the host's platform, and the type step
   4.3 would decide is none or that type. The read writes nothing, takes no other lock, and is
   released before any call to AWS.
3. **Both members are recorded, and the fingerprint could be made.**
4. **The last full run is under 7 days old**: now minus `full_run_at` is at least 0 and under 604800
   whole seconds, so **exactly 604800 seconds old is a full run** (D156 T12's strict bound). **A
   `full_run_at` after now reads as none recorded**, and so does a record that holds a fingerprint
   and no `full_run_at`.
5. **All five parts equal** the recorded ones, each compared exactly.

**What a quick start does, in order, holding `provision.lock` as a run does:**
1. **Logs `quick begun`.**
2. **Starts the host and waits for it**, as `sync`'s start step does, with no push ([Starting a
   host](#starting-a-host-and-waiting-for-it)), and logs `start done`. The first lease connection's
   `up` pushes the token when its stamp is due, so a quick start loses nothing by not pushing (D162
   Q7).
3. **Records the host `ready`** as step 8 does, and logs `record done` and prints `Recorded the host
   of '<project>' as ready.`
4. **Places the project's pending leases** and records the run's success as step 9 does, with the
   same log lines, and then logs `run done`. It prints no sign-in line, which step 10 prints for a
   host that was not `ready` alone.

**It skips** step 4's deploy (its stack and its type are untouched), `sync`, `bootstrap` and
`resync`, so it sends the host nothing. **It keeps both members exactly as it read them**: its
success sets `last_success_at` alone, and `full_run_at` stays the time of the last full run, so the
7 days count from that run and never from a quick start (D162 Q4).

**Every other run is the full run above, and it says why** (D162 Q5, R3; [Its log](#provision),
below): any condition that does not hold makes it. **A full run writes `full_run_at` and
`fingerprint` only when it succeeded by D77 and its resync logged `resync done`** (step 9's
success, above), so a run whose resync failed is followed by another full run. **Step 4.2 removes
both members with the type**, so a full run that fails or is killed anywhere after it leaves
neither. **Nothing writes either but a full run's step 4.2 and its success, a person's `deploy`
under the rule of [deploy](#deploy), and `retire`, which removes the record**: not the driver, a
quick start, `sync` or the ProxyCommand ([state.md, The host registry](state.md#the-host-registry)).

**A quick start that fails logs `quick failed` with the failure's message as its reason, and the
same run goes on as a full run from step 4, under the same lock** (D162 Q6): a start that fails or
does not finish its wait is such a failure. The full run places the leases, and only that run does.
The failure is not printed. A record that cannot be made `ready` after a successful start is not
such a failure: it ends the run as step 8 does, with `record failed` and exit 1.

**A person's `sync` neither records nor removes the fingerprint** (D162 Q8), so a host brought in
step by hand still gets a full run at its next provisioning run when its recorded fingerprint
differs from what the run computes.

**The checks that show the quick start** are the rows of [Which checks show
it](#which-checks-show-it), "What v1.06-T02-S01 adds".

### ca

```
operator ca [-Quiet]
```

**Creates the agentspace SSH CA the first time, and on every later run checks it and changes
nothing (D7, D17, D21).** The CA's files, their location and their access rules are docs/state.md's;
this section gives what `ca` does and says. `ca` makes no AWS call and touches no host.

**The lease CLI does not run `ca`.** Its `create` and `renew` check the CA themselves, by the
checks of [state.md](state.md#its-checks), and MUST NOT create one
([state.md](state.md#its-checks)). `ca` on an existing, sound CA MUST still exit 0 and change
nothing.
- Note on where this came from: the prototype's lease CLI runs `ca` as its CA check, and reads
  only its exit code (`scripts/lease-credential.ps1`), so on a laptop with no CA its `create`
  makes one. state.md lists that as a requirement the prototype does not meet.

**In order, it:**
1. **Fails if `ssh-keygen.exe` is missing:** `agentspace: <path> is missing; install the Windows
   OpenSSH client.`
2. **Fails if the CA's folder is inside a OneDrive folder or inside any git working tree** (D37;
   the prototype checks only its own `<checkout>`), compared as paths without regard to case. A
   git working tree is the one [What the prototype took from its checkout](#what-the-prototype-took-from-its-checkout)
   defines. The OneDrive folders are the values of `OneDrive`,
   `OneDriveConsumer` and `OneDriveCommercial`, each one that is set and not empty
   ([Environment variables](#environment-variables)): `agentspace: <ca folder> is inside <folder>; the CA key MUST NOT
   live in a synced folder or in the repo.`
3. **Fails on a half-made CA, and never repairs one:**
   - Private key without public key: `agentspace: <key> exists but <pub> does not. ca does not
     repair a half-made CA: restore the public key, or write it again from the private key with
     ssh-keygen -y, then run ca again.`
   - Public key without private key: `agentspace: <pub> exists but <key> does not: the CA's
     private key is lost, and nothing more can be signed with it. ca does not replace it on its
     own. To make a new CA, delete <pub> and run ca again, then run sync for every host and
     re-issue every lease's certificate.`
4. **When neither file exists, creates the CA:**
   - **Fails when run elevated** (a member of Administrators with an elevated token), because
     Administrators would own what it creates: `agentspace: ca MUST NOT create the CA from an
     elevated shell; run it without "Run as administrator".`
   - **Prints `Creating the agentspace SSH CA in <ca folder>...`**, creates the folder, and locks
     it to the current user alone before any key exists in it. A failure to lock fails with
     `agentspace: icacls could not lock <ca folder> to <user>: <tool output>`, and a folder still
     open to others fails with `agentspace: <ca folder> MUST be <user>'s alone before the CA is
     made in it, but it <problems>. Remove the other rules, or delete the directory, and run ca
     again.`
   - **Makes an ed25519 key pair with no passphrase.** A failure fails with `agentspace:
     ssh-keygen could not create the CA: <tool output>`.
   - **Locks the private key to the current user alone.** A failure fails with `agentspace: icacls
     could not lock the new <key> to <user>: <tool output>. Delete <key> and <pub>, and run ca
     again.`, and a key still open to others with `agentspace: The new <key> MUST be <user>'s
     alone, but it <problems>. Treat it as exposed: delete <key> and <pub>, and run ca again.`
5. **Checks the CA**, by the checks that [docs/state.md, The CA](state.md#its-checks) owns (the
   same checks `sync` makes), in its order, the first failure ending `ca`. Each failure's message
   is `ca`'s own, and the check it belongs to is the number in front of it:
   1. **Both files exist:** `agentspace: <key> does not exist; run ca.` or `agentspace: <pub> does
      not exist; run ca.`
   2. **The folder, then the private key, are owner-only:**

      ```
      agentspace: <path> MUST be <user>'s alone, but it <problems>. ca does not change access rules on an existing CA. If anyone else may have read the key, replace the CA (D17). Otherwise lock it by hand: icacls "<ca folder>" /inheritance:r /grant:r "<user>:(OI)(CI)F", then icacls "<key>" /reset, then icacls "<key>" /inheritance:d, then remove any other rule icacls still lists, and run ca again.
      ```
   3. **The private key loads with an empty passphrase:** `agentspace: ssh-keygen could not read
      <key> without a passphrase; the lease CLI signs unattended (D17).`
   4. **The public key is the private key's own, and `ssh-ed25519`:** `agentspace: <pub> is not
      the ed25519 public key of <key>. ca does not repair a mismatched pair.`
   5. **The public key's fingerprint can be read:** `agentspace: ssh-keygen could not read <pub>:
      <tool output>`

   **Then `ca`'s and `sync`'s own check, after check 5** (D181 H1; it is not one of state.md's, and
   `create` and `renew` do not make it): **the public key file holds one line.** The file,
   trimmed of ASCII whitespace at both ends, MUST hold no line break (U+000A to U+000D), so `key`,
   `key` and one LF, `key` and CR LF, and `key` and two LFs pass, and a second line of any kind,
   a blank line between two keys included, fails, since a host trusts every key in the file it is
   sent. Checks 4 and 5 read the first line alone, as state.md gives them. It fails with:

   ```
   agentspace: <pub> holds more than one line, and a host trusts every key in it. Write it again from the CA's private key with ssh-keygen -y, then run ca again.
   ```
6. **Prints the result**, four lines, the first of which says whether it created the CA:

   ```
   Created the agentspace SSH CA.
   Private key  <key>
   Public key   <pub>
   Fingerprint  <fp>
   ```

   or, for an existing CA, `The agentspace SSH CA already exists; nothing changed.` in place of the
   first line. `-Quiet` suppresses all four.

**`<problems>`** joins, with `; `, each of these that applies, in this order: `is owned by
<owner>`, `inherits access rules from its parent`, then for each access rule `gives <user>
<rights>, not full control` (the user's own rule, short of full control), `has a rule allowing
<who>` or `has a rule denying <who>`, and last `has <n> access rules instead of one`.

**The forms of the placeholders in `ca`'s messages** (A-23, B-31):
- **`<user>`** is the value of `USERNAME`, with no domain ([Messages](#messages)).
- **`<owner>` and `<who>`** are an account as Windows names it, `<domain>\<name>` (such as
  `BUILTIN\Administrators` or `NT AUTHORITY\SYSTEM`), when Windows can translate its security
  identifier, and the identifier itself in `S-1-...` form when it cannot.
- **`<rights>`** names the rights the user's own rule grants, in words a person can read. Its exact
  text is not part of the contract, and a check MUST NOT compare it. The prototype writes .NET's
  `FileSystemRights` names, joined with `, ` (such as `ReadAndExecute, Synchronize`).
- **`<n>`** is a decimal count.
- **These carry identifying text:** `<user>` and every path under `%USERPROFILE%` carry the Windows
  user name, and `<owner>` or `<who>` for a local account carries the computer's name as its
  `<domain>`. A check that captures `ca`'s or `sync`'s stderr MUST withhold them from anything
  committed or reported, as it does the instance ID ([Messages](#messages)).
- **`<tool output>`** is the named program's own output, stdout and stderr together, trimmed. The
  rewrite MAY make a step's change without starting the program the message names (setting the
  access rules itself rather than through `icacls`, say); the message then keeps its text, the
  program's name included as the name of the step, and `<tool output>` is the system's own error
  text.

**Rulings for the rewrite's `ca`** (architect, 2026-11-19, for E0.06-T02-S01):
- **`agentspace-ca` reads no environment variable.** `USERNAME`, `COMPUTERNAME`, `OneDrive`,
  `OneDriveConsumer` and `OneDriveCommercial` reach it in an input struct of its own, which the
  operator's program fills from its environment as it starts, beside the pinned `Context`.
- **Locking the CA's folder** replaces its whole access list with one protected rule giving the
  user full control; "Remove the other rules" then fires only for a folder someone else owns, or a
  lock that did not take.
- **Step 1's "missing" `ssh-keygen.exe`** is anything at that path that is not a file, a folder
  included.
- **`<user>` with `USERNAME` unset** is the token user's account name, and failing that the words
  `the current user`.
- **What cannot be read fails closed:** access rules that cannot be read are the problem
  `could not be checked: <error>` with that check's message; an elevation that cannot be read is
  refused with the elevated message; a CA folder that cannot be created fails with
  `agentspace: Could not create <ca folder>: <error>`.
- **Check 5's `<tool output>`**, since no tool runs, is `It is not an OpenSSH public key.`; a null
  access list's `<problems>` is `has a rule allowing Everyone; has 0 access rules instead of one`.

**`ca` MUST NOT overwrite, repair or loosen a CA, and MUST NOT change the access rules of an
existing one.** A person decides what to do; if the private key may have been exposed, the CA is
replaced: delete both files, run `ca`, recover every host as below, and re-issue every live
lease's certificate (D17, D50). **One CA serves every host** (D50), and
`ca` takes no `-Host`.

**After a replacement, no operator command reaches a host** (architect, 2026-11-20, for
v0.07-T01, P19; D17, D128): the operator's certificate for it is signed by the new CA, which that
host's sshd does not trust, since it still holds the old CA's public key. So `sync` cannot bring
the new key to it, and every lease alias for it is refused too. **A host whose stack does not
exist yet** is created trusting the new CA ([deploy](#deploy), step 3), and needs nothing. **Every
other host is recovered by hand, one at a time:**
1. **The user's own `id_ed25519` is `SshPublicKey` on every host**, installed for the login user at
   its first boot ([The stack](#the-stack)), so a person connects with it through the host's
   operator alias, and so through the host's ProxyCommand, with the key given on ssh's command
   line, such as
   `ssh -i "%USERPROFILE%\.ssh\id_ed25519" agentspace-host.<project>` from cmd, with the path
   written out. The operator alias exists for every host the operator has reached.
2. **Over that connection, the person does `sync`'s CA step by hand**: puts the new CA's public key
   in place of the old one, as root, at the path the host's sshd trusts
   (`/etc/ssh/agentspace_ca.pub` on a Linux host), and reloads sshd, as [What sync
   installs](#what-sync-installs) does. **What the person writes is the type and the base64 that
   `ssh-keygen -y -f %USERPROFILE%\.agentspace\ca\agentspace_ca` prints, without its comment,
   and one LF**, never the laptop's `agentspace_ca.pub` as it is (D181 H1): a host trusts every
   key in the file, so it MUST hold the CA's alone.
3. **Then runs `agentspace-operator sync -Host <project>`**, which now reaches the host, and
   installs the rest as every `sync` does.

How the new key could reach every host with no ssh is [Q34](#open-questions).

**Stdout:** nothing. **Stderr:** the messages above. **Exit codes:** 0 and 1.

**Help:**

```
Usage: agentspace-operator ca [-Quiet]

Creates the agentspace SSH CA (ed25519, no passphrase) in
%USERPROFILE%\.agentspace\ca the first time, locked to the current user.
Later runs change nothing: they check the key pair and its access rules, and
print its paths and fingerprint.

A half-made, mismatched or loosened CA fails with what is wrong. ca never
repairs or overwrites a CA. Run it without "Run as administrator".

Exit codes: 0 the CA exists and is sound, 1 failure.
```

### down

```
operator down (-Host <project> [-Unleased] | -All) [-Platform <os/arch>] [-Quiet]
```

**Asks EC2 to stop its host's instance, and prints `Stopping <id>.`** once the request is
accepted. It needs `-Host` or `-All` (D128), and from v0.12 `-Platform` picks the project's host
on that platform (D91), whose stop is the same call on every platform. It does not wait for the stop, and it asks whatever
state the instance is in; stopping a stopped instance succeeds. Open sessions on the host end with
it. **`down -All` does this for every host** whose record holds an instance ID, or is `ready`
([Every host at once](#every-host-at-once--all)). Until v0.08 is installed (#0186), it is one of
the two tools of a turn's close (D49, D51): a turn's close stops every host it used with
`down -Host` or `down -All`, and confirms with `status -All` that each is `stopped`. **From v0.08
the guard stops every host that no
live lease explains, on its own** ([guard](#guard); D56), and `down` stays a person's way to stop a
host at once, whatever its leases. **`down -Host`
then writes its alias and signs a fresh one-hour certificate for it** (P13 and P15, architect,
2026-11-20, for v0.07-T01), after the stop is requested, as [How the operator reaches a
host](#how-the-operator-reaches-a-host) says; a failure there fails `down`, and the stop already
requested stands. **`down -All` MUST NOT sign or write an alias for any host**, so a turn's close
(D51) never fails on the CA ([Every host at once](#every-host-at-once--all)).

**`down -Host <project> -Unleased` stops the host only when nothing wants it** (from v1.05; D153 F3,
D158 U4 and U5; E1.05-T02-S01). It is what the lease CLI's last release asks for
([driver.md, The last release's stop](driver.md#the-last-releases-stop)), and a person MAY run it.
RFC 2119 keywords, and the capitals are load-bearing. **It takes its locks as `retire` does, in
[the order of the locks](state.md#the-order-of-the-locks)**:
1. **It tries the host's `provision.lock` once and never waits for it, and holds it until AWS has
   answered.** A lock held by a provisioning run or a deploy stops nothing: exit 0 with one line,
   `agentspace: down -Unleased stopped nothing: a provisioning run or deploy for '<host name>' is
   running.` A lease made after the release is then placed by that run, never stopped under it.
2. **It checks, with no lock, that the lease state file exists.** A missing one stops nothing and
   fails the command, exit 1, with the message `status` and the guard give for an unreadable lease
   state file, `agentspace: The lease state file <path> cannot be read: the file does not exist.`
   It makes no state folder and no `leases.lock`: it MUST NOT act on a guess.
3. **It waits for the lease state lock, up to its 30 seconds, reads the lease state file whole, and
   releases the lock before any call to AWS.** A file that is not valid, or of a version it does
   not know, stops nothing and fails the command, exit 1, with the same message and its reason. A
   live lease of the project on the host's platform, `pending`, or `ready` and unexpired, stops
   nothing: exit 0 with one line, `agentspace: down -Unleased stopped nothing: project '<project>'
   has a live lease on <platform>.` **A lease made before this read wins.**
4. **It stops the host as plain `down` does**, one request to EC2, with the `provision.lock` still
   held. **A lease made after the read, while the lock is held, MUST NOT be answered `ready` on the
   host being stopped**: it stays `pending`, and a later `get` or `create` that finds the lock free
   starts the run that starts the host (D156 T4).
5. **It writes no alias and signs no certificate**, as `down -All` does not, and prints `Stopping
   <id>.` as `down` does, unless `-Quiet` says otherwise.

**A stop not made prints its one line whatever `-Quiet` says**, since `-Quiet` MUST NOT hide why a
host still runs, and exits 0. `-Unleased` with `-All`, without `-Host`, or on any other command is a usage
error, exit 1 as every check of the command line ([Command line](#command-line), check 3b).

**From v1.08 every `down -Unleased` past those checks adds one line to `release.log` as it ends**
(D175 K14, E1.08-T02-S04, #0478), in the state folder it reads `leases.json` from, `<UTC time>
host=<host name> <text>` ([state.md, The release log](state.md#the-release-log)):

| How it ended | The text | Exit code |
|---|---|---|
| EC2 took the stop request, which does not say the host is stopped | `stop accepted` | 0 |
| A live lease, or a held `provision.lock` | `stop not made reason=<why>`, the words of its line on stderr after `stopped nothing: `, without the final period | 0 |
| Every other end: a host with no record, a host registry, a lease state file or a lock that cannot be read or taken, an expired AWS sign-in, a refusal by AWS | `stop failed reason=<message>`, the message on stderr on one line, without its `agentspace: ` prefix, each control character written `?` | 1 |

- **The line MUST NOT change the command.** Its exit code, stdout and stderr are what they were before
  v1.08, and a line that cannot be written is ignored. A missing state folder is not made for it, and
  then no line is written.
- **Plain `down`, `down -All` and a usage error of `-Unleased` write no line**, and neither does a run
  with no `USERPROFILE` or no `SystemRoot`, which fails before it knows the state folder.

**Stdout:** nothing. **Stderr:** that line, and with `-All` each host's `Host` line. **Exit
codes:** 0 and 1.

**Help:**

```
Usage: agentspace-operator down (-Host <project> [-Unleased] | -All) [-Platform <os/arch>] [-Quiet]

Stops a host, or with -All every host. Does not wait for it to stop. Open
sessions on it end. A connection starts it again only while a lease of its
project on its platform is live; up starts it without one. It needs -Host or
-All; -Platform picks the host's platform (default: linux/arm64).

With -Unleased, which needs -Host and never -All, it stops the host only when
no live lease of the project on that platform exists and no provisioning run
holds the host; otherwise it stops nothing, exits 0 and says why on stderr,
-Quiet or not. It writes no alias and signs no certificate. A lease's last
release asks for this stop.

Exit codes: 0 the stop was requested, or none was needed; 1 failure.
```

### status

```
operator status (-Host <project> | -All) [-Platform <os/arch>] [-Quiet]
```

**Prints five lines about its host's instance, to stderr, whatever `-Quiet` says.** It needs
`-Host` or `-All` (D128), and the report is:

```
Instance  <id>
State     <state>
Type      <type>
Disk      <size> GiB gp3 (<vol>)
SSM       <ssm>
```

- **`<state>`** is EC2's instance state name (`pending`, `running`, `stopping`, `stopped`,
  `shutting-down` or `terminated`).
- **`<type>`** is the instance type. **`<size>`** is the root volume's size in GiB, and **`<vol>`**
  its volume ID. The root volume is the one attached at the instance's root device name.
- **`gp3` is printed as a constant** in the prototype, not read from the volume
  ([Q16](#open-questions)).
- **`<ssm>`** is `online` when the instance is running and Session Manager reports its agent
  `Online`, `not yet` when it is running and not online, and `-` in every other state.

**An instance that is going away, its root volume already detached, is reported, not failed**
(#0278; dev lead's pin T02-S03-P1 of v1.0-T02). While an instance is `shutting-down` or
`terminated`, EC2 can answer with no root volume: no `BlockDeviceMappings` element whose
`DeviceName` is the `RootDeviceName`, or one with no `Ebs.VolumeId`, an empty or missing
`BlockDeviceMappings` included. **For such an answer `status` MUST print the same five lines, with
`Disk      -` in place of the size and volume, and MUST NOT fail:**

```
Instance  <id>
State     terminated
Type      <type>
Disk      -
SSM       -
```

- **`Disk` is the label padded to 10 characters, then `-`**, with no size and no volume ID.
  `Instance`, `State` and `Type` print as they do for any instance, and `SSM` is `-`, as for every
  state that is not `running`.
- **No `ec2 describe-volumes` call is made for it**, since there is no volume to ask about.
- **This holds for `status -Host <project>` and `status -All` alike.** Under `-All` the
  host's `Leases` line, and a `Guard` line where one applies, follow as for any host, and the host
  MUST NOT count as failed, so `status -All` exits 0 when every other host reads ([status
  -All](#status--all)).
- **In every other state (`pending`, `running`, `stopping`, `stopped`) a missing root volume MUST
  stay a failure**, with the message it had before #0278,
  `agentspace: Unexpected answer from ec2 describe-instances: no Reservations[0].Instances[0].BlockDeviceMappings[].Ebs.VolumeId.`
  ([Calls by command](#calls-by-command)), since an instance that is not going away always has its
  root volume. So does a missing `RootDeviceName`, in any state.
- **`grow` is not changed by it**: it needs the root volume in every state, and a missing one fails
  it with the same message ([grow](#grow)).

**`status` never starts a host.** **Stdout:** nothing. **Exit codes:** 0 and 1. **The five
lines print only once every call they need has succeeded** (architect, 2026-11-19, for
E0.06-T04-S02): a failed call prints its failure line alone, never a partial report before it.

**`status -Host <project>` prints the same five lines for that host**, and then writes its alias and signs a fresh one-hour certificate for it (P13 and P15,
architect, 2026-11-20, for v0.07-T01; [How the operator reaches a
host](#how-the-operator-reaches-a-host)). **So `status -Host <project>` is what a person runs
before signing in over `ssh agentspace-host.<project>`, and again after an hour, under a live
lease of the project that they created first** (D56), as [README, Signing in on a new
host](../README.md#signing-in-on-a-new-host) gives the steps: `status` neither needs nor makes a
lease, and without one the guard stops the host mid sign-in ([Work on a host by
hand](#what-the-guard-can-race)). A failure of that signing fails `status` after its report.

**`status -Host` prints the five lines alone, and MUST NOT read the lease state file**
(architect, 2026-11-21, for v0.08-T01, S01 batch: D60 gives the lease lines to `-All`, and without
`-All` the report stays exactly as before v0.07; a bare `status`, which did the same, is refused
from v1.0-T04, D128). **So does `status -Host <project> -Platform <platform>`**, for the
project's host on that platform (D91), and **for a host off `linux/arm64` it prints one line more,
`Platform  <platform>`, first, before the five**, as `status -All` below prints it (architect,
2026-11-26, for v0.12-T01, pin P57). With `-Platform linux/arm64`, as without `-Platform`, it
prints no `Platform` line, so a `linux/arm64` host's report is byte for byte as v0.11's.

#### status -All

**`status -All` reports every host in the host registry** (D49, D60), each as `-Host` would, after
the `Host` line that `-All` prints before each host
([Every host at once](#every-host-at-once--all)), **but MUST NOT sign or write an alias for any
host**, so its check never fails on the CA. A host whose record is `creating` or `failed` and
holds no instance ID gets one line, `Instance  none recorded`, after its `Host` line, and no AWS
call.

**From v0.12 `status -All` prints the platform of each host off `linux/arm64`** (D60; D91:
"`status -All` prints each host's platform"; architect, 2026-11-26, for v0.12-T01, pin P57):
right after the `Host` line of such a host, before anything else of its part, `Instance  none
recorded` and a failure line included, it prints

```
Platform  <platform>
```

where `<platform>` is the record's normalized platform. The label is `Platform` and two spaces, 10
characters as the others are. It is part of the report: it prints whatever `-Quiet` says, and
needs no AWS call and no lease state file. **A `linux/arm64` host gets no
`Platform` line**, a record without a platform included, so every `linux/arm64` host's part is byte
for byte as v0.11's (pin P57); its platform is the one its `Host` line, naming it by its project,
implies. **The `Host` line names a host off `linux/arm64` by its host name** ([Every host at
once](#every-host-at-once--all)), and **the hosts come in the file's order**, which is the order
they were made in (architect, 2026-11-26, for v0.12-T01, pin P46).

**After each host's report, `status -All` prints its leases, and for a running host that no live
lease explains, the guard's stop** (D60, D63), in this order, after the host's existing lines and
before the next host's `Host` line:

```
Leases    <n> live
Guard     unexplained; stops at <h:mm><am|pm>
```

Each label is padded with spaces to 10 characters, as the other lines' are: `Leases` and four
spaces, `Guard` and five. So, for swimcoach's host under a live lease (D128), agentspace's `linux/arm64` host
running with no live lease on that platform, a host still being made under a pending lease, and
agentspace's `linux/amd64` host, made after them, stopped, in the file's order (architect,
2026-11-20, for v0.07-T01, for the lines before v0.08's; v0.12's `Platform` line, D91 and
architect, 2026-11-26, for v0.12-T01, pin P57; v0.12's host name, pin P12; the file's order, pin
P46):

```
Host      swimcoach (agentspace-host-swimcoach), ready
Instance  <id>
State     running
Type      <type>
Disk      <size> GiB gp3 (<vol>)
SSM       online
Leases    1 live
Host      agentspace (agentspace-host-agentspace), ready
Instance  <id>
State     running
Type      <type>
Disk      <size> GiB gp3 (<vol>)
SSM       online
Leases    0 live
Guard     unexplained; stops at <h:mm><am|pm>
Host      example (agentspace-host-example), creating
Instance  none recorded
Leases    1 live
Host      agentspace.linux-amd64 (agentspace-linux-amd64-host-agentspace), ready
Platform  linux/amd64
Instance  <id>
State     stopped
Type      <type>
Disk      <size> GiB gp3 (<vol>)
SSM       -
Leases    0 live
```

- **The lease state file is read once, before the first host's part**, from
  `<state folder>\leases.json` ([state.md, The lease state file](state.md#the-lease-state-file);
  `AGENTSPACE_STATE_DIR` moves it, [Environment variables](#environment-variables)), **without
  taking the lease state lock, as the keeper and the ProxyCommand read it, and is never written.**
  One time, the report's time, is taken as it is read, and every host's count and stop time use it
  (architect, 2026-11-21, for v0.08-T01, S01 batch).
- **A project's leases, a live lease and the project's last lease end are
  [state.md, Live leases and the lease horizon](state.md#live-leases-and-the-lease-horizon)'s**
  (D63; P1, P10 and P11, architect, 2026-11-21, for v0.08-T01), applied at the report's time. A
  host's project is its record's `project`. **From v0.12 a
  host's leases are its project's leases on its platform alone** (D91): a lease record counts for
  the host whose project is its `project` and whose platform is its normalized `platform`, and
  `<n>` and the stop time below are that host's.
- **`Leases    <n> live`** prints for every host whose part did not fail, when the lease state file
  was read (below): after its five lines, or after `Instance  none recorded` (architect,
  2026-11-21, for v0.08-T01, S01 batch). `<n>` is the count of the project's live
  leases, in decimal with no leading zero, `0` included. **It is a count, never a lease's ID, alias
  or any other of its members** (D60), so the report is safe to show in a live run's record once
  its instance and volume IDs are masked ([Messages](#messages)).
- **`Guard     unexplained; stops at <h:mm><am|pm>`** prints after the `Leases` line when, and only
  when, the host is running and `<n>` is `0`. **A host is running when its `State.Name`, in the
  `ec2 describe-instances` answer its report read, is `running`**, the state the guard stops
  ([guard](#guard)); a `pending`, `stopping`, `stopped` or other state gets no `Guard` line, nor
  does a host with `Instance  none recorded` (architect, 2026-11-21, for v0.08-T01, S01 batch). The words `unexplained` and
  `stops at` are D60's and the guard's ([guard](#guard)).
- **The stop time is the guard's own** (D56): the later of the instance's `LaunchTime`, from the
  same `ec2 describe-instances` answer, and the project's last lease end, plus the grace, 15
  minutes. A project with no last lease end takes the launch time alone. **What prints is the later
  of that time and the report's time** (architect, 2026-11-21, for v0.08-T01, S01 batch), since the guard stops a host whose
  time has passed at its next run, and a time already past, perhaps by days with the laptop asleep,
  would read as a time still to come. So the printed time is never more than the grace after the
  report's time, and needs no date.
- **`<h:mm><am|pm>` is that time in the laptop's local time, read from the system when the line is
  printed**, never assumed or stored: the zone Windows is set to at that moment, with that date's
  daylight saving rule applied (AGENTS.md, Writing). `<h>` is the hour on a 12-hour clock, `1` to
  `12` with no leading zero, `12` for the hours after midnight and after noon; `<mm>` is the
  minute, two digits; then `am` for a time before noon and `pm` from noon on, lowercase, with no
  space before it. So `12:34pm`, `5:19am`. **A time with seconds is rounded up to the next whole
  minute** (architect, 2026-11-21, for v0.08-T01, S01 batch), so the line never names a minute before the guard can stop
  the host. **`AGENTSPACE_TIMEZONE` does not change it**: that variable is the token push's alone
  ([The test seam](#the-test-seam); architect, 2026-11-21, for v0.08-T01, S01 batch). The guard's own progress lines use the
  same form ([guard](#guard)).
- **When the system gives no local time for that instant**, the time is printed in UTC with ` UTC`
  after it, as `<h:mm><am|pm> UTC`, so it is never read as the laptop's own (architect,
  2026-11-22, for v0.08-T03, on #0177). The guard's lines and `status -All`'s `Guard` line do the
  same, through one formatter.
- **A held `provision.lock` is not shown.** The guard MUST NOT stop a host while its provisioning
  run holds that lock ([guard](#guard)), and `status -All` MUST NOT try or take it, since a try
  could make a run that starts at that moment fail. A host being made under a lease has a `pending`
  lease, which is live, so it gets no `Guard` line; one being made with no lease, by a person's
  `provision`, can show a stop time that its run's lock postpones (architect, 2026-11-21, for v0.08-T01, S01 batch).
- **`LaunchTime` is read only for a host that gets a `Guard` line.** For such a host, a missing
  `LaunchTime`, or one not of its form ([Calls by command](#calls-by-command)), fails that host's
  part before its five lines, with
  `agentspace: Unexpected answer from ec2 describe-instances: no Reservations[0].Instances[0].LaunchTime.`,
  and the report goes on with the next host, as for any failed host (architect, 2026-11-21, for v0.08-T01, S01 batch). Any
  other host never reads it, and is not failed by it.
- **`status -All` makes no AWS call that it did not make before v0.08**: the launch time comes
  from the `ec2 describe-instances` answer each host's report already reads.

**When the lease state file is missing, cannot be read, or is not valid** by state.md's checks (no
file at its path, something at its path that is not a file, a file that cannot be opened, its
bytes, its JSON, its schema, two records with one `id`, or a time that names no real instant),
**`status -All` still reports every host, without the `Leases` and `Guard` lines, and says why
once** (architect, 2026-11-21, for v0.08-T01, pin P18). **A missing lease state file is not "no
leases" here either**, as it is not for the guard ([guard](#guard), step 3): `status -All` MUST
NOT print `Leases    0 live` or a `Guard` line for a file it did not read. After the last host's
part, and before the closing count when a host failed, it prints, once,
`agentspace: The lease state file <path> cannot be read: <reason>.`, where `<path>` is the file's
full path and `<reason>` is one sentence fragment naming the first problem found, or the system's
own error text, with no line break, in the form of the host registry's message
([The host registry, as the operator uses it](#the-host-registry-as-the-operator-uses-it)), and
`the file does not exist` for a missing file, as the guard's (architect, 2026-11-21, for
v0.08-T01, pin P24). **That line is part of `status`'s report**: it prints on stderr, where the
host lines go, and `-Quiet` does not withhold it (architect, 2026-11-21, for v0.08-T01, pin
P27). **The lease state file never changes the exit code** (architect, 2026-11-21, for
v0.08-T01, pin P25): a missing, unreadable or invalid file only leaves out the `Leases` and
`Guard` lines and adds that one line, and `status -All` exits 0 or 1 as the host lines alone make
it, by [Every host at once](#every-host-at-once--all)'s rule. The hosts' states it reports are
complete and true, so exit 0 is no false success (D36). That line is not a host's failure, and is
not counted in `agentspace: <n> of <m> hosts failed.` **It never prints a count it could not read,
and never guesses one**, and it still shows each host's `State`, which is what a turn's close
reads. #0034's sign-in message still ends the command at once, and this line is not printed after
it. The message's words are the guard's for the same file ([guard](#guard); architect,
2026-11-21, for v0.08-T01, S01 batch).

Each host's five lines print only once that host's calls have succeeded; a host whose call failed
prints its failure line after its `Host` line, and no `Leases` or `Guard` line, and the report goes
on with the next host. **D51's check reads it:** until v0.08 is installed (#0186), a turn's close
is done when every host it used shows `State     stopped`; from then on the guard stops them
([guard](#guard)).

**Help** (architect, 2026-11-21, for v0.08-T01):

```
Usage: agentspace-operator status (-Host <project> | -All) [-Platform <os/arch>] [-Quiet]

Shows a host's instance ID, state, type, root disk size and volume, and
whether Session Manager can reach it; with -All, each host's, after lines
naming it and, off linux/arm64, its platform, then its count of live leases
and, for a running host that no live lease explains, the time the guard
will stop it.
Never starts a host. Prints to stderr. It needs -Host or -All; -Platform
picks the host's platform (default: linux/arm64).

With -Host, it then signs a fresh one-hour certificate, so
'ssh agentspace-host.<project>' signs in for the next hour
(agentspace-host.<project>.<os>-<arch> off linux/arm64): run it before you
sign in there, and again after an hour. Sign in under a live lease of the
project on that platform, created first, or the guard stops the host.

Exit codes: 0 success, 1 failure.
```

### grow

```
operator grow -Host <project> [-Platform <os/arch>] [-GiB <n>] [-Quiet]
```

**Grows its host's root volume by `<n>` GiB (default 2), and the root filesystem with it.** It needs
`-Host` (D128), and from v0.12 `-Platform` picks the project's host on that platform
(D91); step 3's remote step below is both Linux platforms' ([The platform
seam](#the-platform-seam)). A new host's root volume starts at the template's 20 GiB, and grows
under AGENTS.md's rule, each host on its own (D46, D132; AGENTS.md, "Growing the box's disk").
Step 3's ssh goes through the host's alias, after the operator
makes its key, certificate and alias for it ([How the operator reaches a
host](#how-the-operator-reaches-a-host)); a failure there fails `grow` with its own message, and the
volume's change in step 2 stands. **When the host is not running, `grow -Host` still writes its
alias and signs a fresh certificate**, after step 2, since every command given `-Host` does (P13
and P15, architect, 2026-11-20, for v0.07-T01).

**`<n>` MUST be 1 or more** (D61, #0164). `grow` given a `-GiB` of 0 or less, `-1` included, fails
before any of the steps below, with `agentspace: -GiB MUST be 1 or more for grow, not '<arg>'.`, a
usage error with exit 1, as every operator usage error is (D61 as corrected; P7, architect,
2026-11-21, for v0.08-T01), found by [`grow`'s check](#command-line) after the host checks. **It
makes no AWS call, starts no program and writes nothing**, the host's key, certificate and alias
included. A value that is not a decimal integer in range is the `-GiB` form's usage error, as for
every command ([Command line](#command-line)).

1. **Reads the root volume's size**, and prints `Growing <vol> from <size> to <new> GiB (EBS allows
   one change per volume every 6 hours)...`, where `<new>` is `<size>` plus `<n>`.
2. **Asks EC2 to change the volume to `<new>` GiB.** A refusal fails with the AWS CLI's error
   ([AWS failures](#aws-failures)), which is what happens for a second change within 6 hours.
3. **When the instance is running**, as step 1 read it, prints `Growing the filesystem online...`,
   waits 10 seconds, and starts one ssh (B-23, A-30):

   ```
   ssh -o ClearAllForwardings=yes <alias> <remote command>
   ```

   with `agentspace` the host's alias, as in [sync's calls](#sync), and
   `<remote command>` one argument, the last, as for [sync's calls](#sync), its stdout and
   stderr the operator's. **On the host, the remote step MUST**, as root and never prompting:
   1. Grow the root disk's partition to the end of the disk. A failure here, which is also what
      a partition with nothing to grow gives, does not stop the next step.
   2. Grow the root filesystem to fill its partition.
   3. Only if step 2 succeeded, print the root filesystem's size and use, in units a person reads.
   4. Exit non-zero if step 2 or step 3 failed, and 0 otherwise.

   On a Linux host the root disk is the first NVMe device, and the root filesystem is ext4 on its
   first partition. **A Linux host has the tools for each step** (architect, 2026-11-19, for v0.06,
   gap FB-13): `growpart` from Ubuntu's `cloud-guest-utils` for step 1, `resize2fs` for step 2 and
   `df` for step 3, each in the Ubuntu cloud image the stack pins, run through `sudo` with no
   password. A remote command for a Linux host MAY use them, and MUST NOT install anything. **A non-zero exit of the ssh, 255 for an ssh that could not connect included,
   MUST fail `grow` with `agentspace: Growing the filesystem online failed; the volume is already
   <new> GiB, and the filesystem grows on its own at next boot.`** (D36; [Q23](#open-questions),
   closed). The volume's change in step 2 stands. The prototype does not check the ssh's exit
   code, so it exits 0 even when the filesystem did not grow
   ([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).
4. **Otherwise** prints `The filesystem grows on its own at next boot.` and does not start the
   host. Both messages rely on the host growing its root filesystem at every boot
   ([A Linux host's files](#a-linux-hosts-files)).

**A volume never shrinks**, and EBS allows one change per volume every 6 hours.

**Stdout:** the remote step's stdout. **Stderr:** its stderr, the messages above, and the nested
ProxyCommand's lines, `The host is ready.` among them
([Every ssh runs the ProxyCommand](#every-ssh-runs-the-proxycommand)). **Exit codes:** 0 and 1.

**Help** (architect, 2026-11-21, for v0.08-T01):

```
Usage: agentspace-operator grow -Host <project> [-Platform <os/arch>] [-GiB <n>] [-Quiet]

Grows a host's root volume by -GiB, a whole number of 1 or more (default 2),
and, if the host is running, its filesystem online; a stopped host grows its
filesystem at next boot. EBS volumes never shrink, and allow one change
every 6 hours. It needs -Host; -Platform picks the host's platform (default:
linux/arm64).

Exit codes: 0 success, 1 failure.
```

### guard

```
operator guard [-Quiet]
```

**Stops every running host that no live lease explains, once the grace has passed, and sends every
running host its lease horizon** (D56, D57, D63). **The grace is 15 minutes, a constant and not a
parameter** (D56, D63). The words *a project's leases*, *live lease*, *a project's last lease end*
and *a project's horizon* are
[state.md, Live leases and the lease horizon](state.md#live-leases-and-the-lease-horizon)'s (P1,
P10 and P11, architect, 2026-11-21, for v0.08-T01), and this section uses them as that section
defines them, at the run's time. **The keeper starts the guard**, detached, at its first pass and
then at most once every 300 seconds, as `agentspace-operator guard` with no other argument
([keeper.md, Starting the guard](keeper.md#starting-the-guard); D56, D63); **a person MAY run it
too**, and a run by hand is logged and decided the same way.

**It acts on every host in the host registry, every run, and takes no `-Host` or `-All`** (D63). It
is not `-All`: it prints no `Host` line, and it decides every host from one read of the files and
one `ec2 describe-instances` call, from v1.11 one a region (D183 R2), rather than running a command
once per host. **Every host is
guarded alike** (D56; Terry, 2026-11-21, closing Q9).

**From v0.12 the guard decides each host by its project and its platform** (D91, D57; [A host's
platform and its names](#a-hosts-platform-and-its-names)):
- **A host is explained by a live lease of its project on its platform**, a lease record whose
  `project` is the host's record's and whose normalized `platform` is the host's. Wherever the
  steps below say *the project's* leases, live lease, last lease end or horizon, they mean the
  project's on the host's platform. **So a running Windows host whose project holds only Linux
  leases is unexplained** (D91), and so is a running `linux/amd64` host whose project holds only
  `linux/arm64` leases.
- **Each host is sent its own horizon**, its project's on its platform (D57, D91), as
  [state.md, Live leases and the lease horizon](state.md#live-leases-and-the-lease-horizon)
  defines it (architect, 2026-11-26, for v0.12-T01, pin P29), through its platform's Session
  Manager document ([The platform seam](#the-platform-seam); architect, 2026-11-26, for
  v0.12-T01, pin P42): `AWS-RunShellScript` on
  both Linux platforms, as before v0.12 (D96), and `AWS-RunPowerShellScript` on `windows/amd64`,
  whose command is [The horizon on a Windows host](#the-horizon-on-a-windows-host)'s.
- **A host's provisioning lock is its own folder's**, `hosts\<project>.<os>-<arch>\provision.lock`
  for a host not on `linux/arm64` (D91).
- **The hosts are visited, and the filter names their IDs, in the registry's order, which is the
  file's order**, as before v0.12 (architect, 2026-11-26, for v0.12-T01, pin P46).
- **Its messages name a host off `linux/arm64` by its host name**, as [Messages](#messages) says,
  and its log names it as [Its log](#its-log) says (architect, 2026-11-26, for v0.12-T01, pins
  P12 and P44).

**What it MUST NOT do:**
- **Write the host registry or the lease state file, or take `hosts.lock` or the lease state
  lock** (D56). It reads both files without their locks, as the keeper and the ProxyCommand do,
  and so never waits on the driver, a provisioning run or a lease command, and never makes them
  wait. **A missing instance ID it reads from the host's stack is not written back**
  (architect, 2026-11-21, for v0.08-T01, S01 batch). **A host it stops stays `ready` in the registry** (D45, D56).
- **Sign a certificate, make a key or write an alias for any host**, as `down -All` signs none
  ([Every host at once](#every-host-at-once--all)), so the guard never fails on the CA's trouble.
- **Start an ssh or an scp, or make a folder under `operator\`.** Every program it starts is the
  AWS CLI.
- **Read its stdin, or depend on its streams.** A guard the keeper starts has a hidden console's
  streams, which nothing reads, as a detached provisioning run does
  ([provision](#provision), its log); its log is the only record of it. Nothing it writes to its
  stdout or stderr can fail it.
- **Stop a host whose provisioning run holds its `provision.lock`** (D56). Step 6 leaves such a
  host, logs it `unexplained` with `provisioning=running`, and sends it its horizon. **This covers
  a resize**, which is a provisioning run (D68), and the stop and start CloudFormation makes to
  change a host's type is the stack's, never the guard's. **It covers a person's `deploy` too**,
  which from v0.09 holds the host's `provision.lock` for its life ([deploy](#deploy); architect,
  2026-11-23, for v0.09-T01, pin P34), so a person's resize is never stopped mid-change: the guard
  cannot tell which program holds the lock, and leaves the host with the same line and message as
  for a run.
- **Stop a host whose `provision.lock` it could not try** for any reason but its being held, such
  as access denied or a folder at the lock's path: that is not a free lock (P3's rule for the
  keeper, applied here; architect, 2026-11-21, for v0.08-T01, S01 batch). Step 6 fails the host's
  part, and sends it its horizon.

**What it MUST do, in order**, after the command line's checks and the home and system folder
checks ([Command line](#command-line)):

1. **Takes `guard.lock`, without waiting** (P3, architect, 2026-11-21, for v0.08-T01). The lock is
   `%USERPROFILE%\.agentspace\guard.lock`, beside `hosts.json`; `AGENTSPACE_STATE_DIR` does not
   move it. It is held as `provision.lock` is held: open for reading and writing with no sharing,
   created if it is missing, with `%USERPROFILE%\.agentspace` made first if that is missing, never
   deleted, empty, its handle not inheritable, and held until the run exits. Its rules are
   [state.md, The guard's lock](state.md#the-guards-lock)'s.
   - **A lock another program holds ends the run at once with exit 0**, before anything else:
     nothing is read, no AWS call is made, nothing is logged (D63, P3) and nothing is printed
     (architect, 2026-11-21, for v0.08-T01, S01 batch). The guard that holds it does this run's work.
   - **A lock that cannot be taken for any other reason**, a folder at its path or access denied
     among them, fails the run: it prints `agentspace: Cannot take <path>: <error>.`, logs it
     ([Its log](#its-log)), reads nothing, makes no AWS call and exits 1. `<path>` is the lock's
     full path and `<error>` the host registry library's whole text for that lock's error, with
     control characters made spaces and its last period dropped, as [provision](#provision)'s step
     2 prints its own lock's, such as
     `The guard's lock could not be taken: the lock file could not be opened` (architect, 2026-11-21, for v0.08-T01,
     S01 batch; its `<error>` corrected by the architect, 2026-11-22, for v0.08-T03: neither lock's
     error carries the system's own text).
2. **Reads the host registry**, `%USERPROFILE%\.agentspace\hosts.json`, whole, without its lock
   ([The host registry, as the operator uses it](#the-host-registry-as-the-operator-uses-it)). A
   missing file holds no record (D128), so the run stops nothing and makes no AWS call. **A file that cannot be read or is not valid fails the
   run** with that section's message, `agentspace: The host registry <path> cannot be read:
   <reason>.`, logged, and the run stops nothing, sends nothing and exits 1.
3. **Reads the lease state file**, `<state folder>\leases.json`, whole, without its lock
   ([state.md, The lease state file](state.md#the-lease-state-file)), from the state folder
   `AGENTSPACE_STATE_DIR` names, else `%USERPROFILE%\.agentspace`
   ([Environment variables](#environment-variables)). **A file that is missing, cannot be read or
   is not valid, by state.md's checks, two records with one `id` among them, fails the run** with
   `agentspace: The lease state file <path> cannot be read: <reason>.`: the run MUST stop nothing
   and MUST send no horizon; it makes no AWS call, logs one `failed step=leases` line with no
   `host=` field ([Its log](#its-log)), and exits 1
   (D36; architect, 2026-11-21, for v0.08-T01, pin P18). **A missing lease state file is not "no
   leases" for the guard**, though the lease CLI reads it so: a laptop that lost or corrupted
   `leases.json` MUST NOT cost a working agent its host, and a run that cannot see the leases MUST
   NOT treat a host as unexplained. `<path>` is the file's full path. `<reason>` is as for the host
   registry's message: one sentence fragment naming the first problem found, or the system's own
   error text, with no line break (architect, 2026-11-21, for v0.08-T01, S01 batch); for a
   missing file it is `the file does not exist` (architect, 2026-11-21, for v0.08-T01, pin P24).
   - **Then it reads the run's time, once**, the UTC clock to the whole second, and uses it as the
     reading's time for every lease of the run (P1) and for every comparison with the grace
     (architect, 2026-11-21, for v0.08-T01, S01 batch). Each log line carries the time it is written, as `provision.log`'s
     do.
4. **Finds each host's instance ID**, in the registry's order:
   - **A record that holds one:** that ID.
   - **A `ready` record that holds none:** the ID read from its stack's `InstanceId` output, as the
     ProxyCommand reads it (`cloudformation describe-stacks --stack-name <stack>`,
     [Calls by command](#calls-by-command)), with that call's failure messages
     ([The host registry, as the operator uses it](#the-host-registry-as-the-operator-uses-it)).
     **It is not written into the record** (architect, 2026-11-21, for v0.08-T01, S01 batch). A failure fails that host's
     part ([A host's part that fails](#a-hosts-part-that-fails)), and the run goes on to the next
     host, but for #0034's sign-in message, which ends the run.
   - **A `creating` or `failed` record that holds none is skipped**, with no call and no line, as
     `-All` skips one ([Every host at once](#every-host-at-once--all)): no instance of it is known
     (architect, 2026-11-21, for v0.08-T01, S01 batch).
5. **Asks EC2 for every host's instance in one call**, `ec2 describe-instances` with a filter
   naming every ID step 4 found, in the registry's order ([Calls by command](#calls-by-command)).
   It is not made when step 4 found no ID. **From v1.11 it is one call a region** (D183 R2): the
   regions in the order each first appears in the registry, each call in its region and naming
   the IDs of that region's hosts alone, in the registry's order, and none for a region none of
   whose hosts has an ID; each host is decided against its own region's answer, and every stop
   and send of steps 6 and 7 is made in the host's region. A failure of any one call fails the run
   as below. **A failure of the call, #0034's sign-in message
   included, fails the run** (D56; P8, architect, 2026-11-21, for v0.08-T01): logged, and the run
   stops nothing, sends nothing and exits 1. An answer that is not JSON fails it the same way, with
   `agentspace: Unexpected answer from ec2 describe-instances: not JSON.`
   - **The call names the IDs in a filter, never in `--instance-ids`** (architect, 2026-11-21, for v0.08-T01, S01 batch),
     because EC2 refuses the whole of an `--instance-ids` call that names one instance it does not
     know. With the filter, an unknown instance is only missing from the answer, and every other
     host is still guarded.
   - **Each host's instance is the element of the answer's `Reservations[].Instances[]`** whose
     `InstanceId` equals its ID ([Calls by command](#calls-by-command), what is read). **A host
     whose instance is not in the answer fails its part** with `Instance <id> was not found.`
     (architect, 2026-11-21, for v0.08-T01, S01 batch). An element with no string `InstanceId` is ignored.
6. **Decides each host, in the registry's order**, by its instance's `State.Name`:
   - **Anything but `running`** (`pending`, `stopping`, `stopped`, `shutting-down`,
     `terminated`): nothing. No line, no stop and no horizon (architect, 2026-11-21, for v0.08-T01, S01 batch). A `pending`
     host is decided at the next run that finds it `running`.
   - **`running`, with its instance's `LaunchTime` missing, or not of its form:** the host's part
     fails with
     `Unexpected answer from ec2 describe-instances: no Reservations[].Instances[].LaunchTime.`
     ([Calls by command](#calls-by-command)), logged with `step=instance`, and the host is neither
     decided, stopped nor sent a horizon. **Every running host needs its `LaunchTime`, explained or
     not**, since step 7 sends the later of the project's horizon and the host's `LaunchTime` (P12,
     architect, 2026-11-21, for v0.08-T01), and an unexplained host's since needs it too.
   - **`running`, and the project holds a live lease: explained.** Nothing is logged, and the host
     is not stopped, whatever it is doing (D56). A `pending` lease is live, so a host being made,
     or waiting on a placement, is explained.
   - **`running`, and the project holds no live lease: unexplained.** Its *since* is the later of
     its instance's `LaunchTime` and the project's last lease end, or `LaunchTime` alone when the
     project has no last lease end (D56). Its *stop time* is its since plus 15 minutes.
     - **Before the stop time**, the run's time earlier than it: it logs the host `unexplained`
       with the stop time, prints `The host of '<project>' (<id>) has no live lease; it stops at
       <h:mm><am|pm>.`, and does not stop it (D56).
     - **At or after the stop time: the host is due.** The guard tries the host's provisioning
       lock, `%USERPROFILE%\.agentspace\hosts\<project>\provision.lock`, or from v0.12
       `hosts\<project>.<os>-<arch>\provision.lock` for a host not on `linux/arm64`, as the driver tries it
       ([state.md, The provisioning run's lock](state.md#the-provisioning-runs-lock)): one try
       with no sharing, released at once if it got it. **It never creates the host's folder or the
       lock file to try it: a missing folder or file is a lock nobody holds** (architect,
       2026-11-21, for v0.08-T01, S01 batch).
       - **Held: the host is left** (D56). The guard logs it `unexplained` with the stop time and
         `provisioning=running`, prints `The host of '<project>' (<id>) has no live lease, but a
         provisioning run is working on it; it is not stopped.`, and does not stop it.
       - **Not tried**, for any reason but its being held, such as access denied or a folder at its
         path: not a free lock ([What it MUST NOT do](#guard), above). The host fails its part with
         `Cannot try <path>: <error>.`, and is not stopped. `<error>` is as for `guard.lock`'s
         message in step 1.
       - **Free: the host is stopped**, as `down -Host` stops it but with no certificate or alias
         (D56, D63): one `ec2 stop-instances` for its instance, which asks EC2 to stop it and does
         not wait. Once the request is accepted, it logs the host `stopped`, and prints
         `Stopping the host of '<project>' (<id>): no live lease explains it.` A stop that fails
         fails the host's part with `Could not stop <id>: <error>`, where `<error>` is the AWS
         CLI's error text as [AWS failures](#aws-failures) gives it; #0034's sign-in message ends
         the run instead.
   - `<h:mm><am|pm>` is the stop time in the laptop's zone when it is printed, in the form of
     `status -All`'s `Guard` line ([status](#status)), seconds rounded up to the next whole minute.
     The log's times are UTC ([Its log](#its-log)).
7. **Sends every running host its horizon** (D57, as D63 changed it), in the registry's order: each
   host step 6 read as `running`, but a host the run stopped and a host whose `LaunchTime` failed
   its part. **Every run sends it to every such host, whether or not it changed**, so no file on
   the laptop remembers what was sent, and a host that rebooted gets it back within 5 minutes.
   - **What is sent is the later of the project's horizon and the host's `LaunchTime`** (P12,
     architect, 2026-11-21, for v0.08-T01; D57 as changed). The project's horizon is
     [state.md](state.md#live-leases-and-the-lease-horizon)'s, at the run's time, with the host's
     `LaunchTime` from step 5 as the launch time it takes. So a host started with no live lease is
     never sent a last lease end from before its launch, and its own bound and the guard's agree:
     for an unexplained host, the horizon sent plus the grace is the guard's stop time. A host left
     in step 6 because its provisioning run holds the lock is sent its horizon too.
   - **It is sent with one `ssm send-command` per host**, the document `AWS-RunShellScript`, which
     runs as root, from v0.12 the host's platform's Session Manager document, which is
     `AWS-RunShellScript` on both Linux platforms ([The platform seam](#the-platform-seam); D96),
     and the comment `agentspace guard: lease horizon` (D63), as `up`'s patch check
     is sent ([What up waits for](#what-up-waits-for)). **The remote command MUST**, as root and
     never prompting:
     1. Make `/run/agentspace` if it is missing, owned by root, mode 0755.
     2. Write the horizon as Unix seconds, a decimal integer with no sign and no leading zero, then
        one line feed and nothing else, to a temporary file in `/run/agentspace`, owned by root,
        mode 0644.
     3. Rename it over `/run/agentspace/lease-horizon`, so a reader finds the old file or the new
        one whole, never a part (D63).
     4. Exit 0 only when all three succeeded.

     **The command sent MUST hold the horizon's decimal digits as one word of its own**, so a check
     can find the value in it (architect, 2026-11-21, for v0.08-T01, S01 batch), and **MUST hold no comma, bracket or equals
     sign**, which the AWS CLI's shorthand syntax for `--parameters` would split on, or MUST be
     passed in a form that is not split, as the patch check's. Its text is the operator's own
     (D34). On a Linux host `/run` is cleared at every boot, so a host that has just started holds
     no horizon until the next run (D57), and its idle check keeps the proof stop alone until then
     ([The idle check and the lease horizon](#the-idle-check-and-the-lease-horizon)).
   - **The send is the call alone:** it succeeds when `ssm send-command` exits 0, and the guard
     never polls the command's invocation (architect, 2026-11-21, for v0.08-T01, S01 batch). Whether the host ran it is
     shown by the next run's send, 5 minutes later, and by the host's own file. **A send that fails
     fails the host's part** with `Could not send the lease horizon to <id>: <error>`, `<error>`
     as for a stop, and is tried again at the next run (D57's change). A host whose Session Manager
     agent is not online yet, such as one started within the last minute, fails this way, and the
     next run sends it.
   - **A host whose record names a platform agentspace has no seam for**, such as `windows/arm64`
     (D98), is decided in step 6 as any host is, and stopped when no live lease explains it, so it
     never runs unbounded; its send fails its part with the failed-send line above, naming the host
     by its host name, since no document or command exists for it (architect, 2026-11-26, for
     v0.12-T03, pin P10). Such a record SHOULD NOT exist: no program writes one.
   - **A horizon sent is not logged** (D63), and prints nothing.
8. **Ends.** Unless `-Quiet` is given, it prints one closing line,
   `Hosts: <m>; running <r>, stopped <s>, unexplained <u>.`, where `<m>` is the registry's records,
   `<r>` the hosts step 6 read as `running`, `<s>` the hosts this run stopped, and `<u>` the hosts
   it logged `unexplained` (architect, 2026-11-21, for v0.08-T01, S01 batch). **When any host's part failed**, it then
   prints `agentspace: <n> of <m> hosts failed.`, `-All`'s line, where `<n>` is the number of hosts
   whose part failed, and exits 1. Otherwise it exits 0. It releases `guard.lock` as it exits.

#### A host's part that fails

**A host's part that fails** prints its message to stderr as `agentspace: Host '<project>':
<message>`, where `<message>` is the failure's text as the steps above give it, logs one `failed`
line for the host ([Its log](#its-log)), and the run goes on to the next host and to step 7
(architect, 2026-11-21, for v0.08-T01, S01 batch). It stops nothing more for that host this run, and sends it no horizon,
but in step 6's two cases that say otherwise: a provisioning lock not tried, and a stop that
failed, after which the host is still running and is sent its horizon. **#0034's sign-in message
is the exception, as for `-All`**: whichever call meets it, the run prints it, logs it, makes no
further call, and exits 1. A stop already requested stands, and a horizon already sent stays on its
host.

#### What the guard can race

**Which state folder it reads.** **The guard sees the leases of one state folder**: the one
`AGENTSPACE_STATE_DIR` names in its own environment, else `%USERPROFILE%\.agentspace`. A lease
recorded under another state folder explains no host, so a person who keeps real leases under
another state folder MUST NOT expect them to keep a host from the guard. The keeper passes the
guard its own state folder (P4, architect, 2026-11-21, for v0.08-T01), so the guard and the
keeper's holders read the same leases.

**A lease made during a run** (architect, 2026-11-21, for v0.08-T01, S01 batch): a lease created, or a released host's next
lease's first connection, between the guard's read of the lease state file and its stop of that
project's host, is not seen by that run. The host is stopped, and the lease's next connection
starts it again (D56: start-on-connect is unchanged), as for any stopped host.

**A provision started by hand while the guard stops its host is safe** (architect, 2026-11-21, for
v0.08-T01, ruled with P10 and P11). A run that takes `provision.lock` after the guard's try finds
the host `stopping` or `stopped` at its step 5, and its start-and-wait step waits for a `stopping`
host to stop and then starts it ([Starting a host and waiting for
it](#starting-a-host-and-waiting-for-it), step 1; [provision](#provision), step 5); every later
step reaches the started host. A run already past its step 5 holds the lock, so the guard leaves
its host (step 6).

**The guard's own try of `provision.lock`** (step 6) holds the lock for a moment. A provisioning
run that starts in that moment finds it held, logs
`run failed reason=A provisioning run for '<project>' is already running.` and exits 1
([provision](#provision), step 2), and the guard, which found the lock free, stops the host. The
project's next `lease create` or `lease get` starts another run (D48), whose start-and-wait step
starts the host again ([provision](#provision), step 5). **A person's `deploy` that starts in that
moment is refused the same way**, with its own message, before any AWS call ([deploy](#deploy);
architect, 2026-11-23, for v0.09-T01, pin P34), and MAY be run again; its `sync` step starts the
host.

**Work on a host by hand MUST be done under a live lease of its project** (D56): a person's
`up -Host`, `sync`, `bootstrap`, `grow` or `deploy`, and any direct ssh, the sign-in of [README,
Signing in on a new host](../README.md#signing-in-on-a-new-host) included. With no live lease, the
guard stops that host a grace after the later of its launch and its project's last lease end,
whatever is running there. **Only `provision.lock` holds the guard off** (step 6), and only a
provisioning run and, from v0.09, a person's `deploy` hold it, each for its own life ([deploy](#deploy);
architect, 2026-11-23, for v0.09-T01, pin P34); no other command holds it. A `deploy` is
therefore not stopped while it runs, but once it ends, the guard's next run that finds its host
due and unexplained stops it. **So a person's `sync` MUST be run under a lease**, since its patch wait can run
for up to 30 minutes ([The patch wait](#the-patch-wait)), past that stop: a host stopped
mid-wait leaves the wait waiting for Session Manager until its deadline, and `sync` fails.

#### Its log

**`%USERPROFILE%\.agentspace\guard.log`** (D56, D63; P2, architect, 2026-11-21, for v0.08-T01).
`AGENTSPACE_STATE_DIR` does not move it. **One line per host per event**: a host the run stopped,
a host it found unexplained, a host whose part failed, a failed horizon send among them; and one
line, with no `host=` field, for a failure of the run itself. **Nothing for a host that is
explained, a host that is not `running`, or a horizon sent** (D56, D63). The file's bytes, share
mode and access rules are [state.md, The guard's log](state.md#the-guards-log)'s: UTF-8 without a
byte order mark, each line ending in one LF, opened for append sharing read, write and delete,
created at its first line, and never rotated or removed by agentspace (P2).
- **Each line is written by opening the file for append, writing the whole line and closing it**,
  and lands whole at the end of the file even when two processes write at once, as
  [keeper.md, Log lines](keeper.md#log-lines) requires of the keeper's. An open or write that fails
  is tried up to 5 times, 50 ms apart, and a line that still cannot be written is dropped
  (architect, 2026-11-21, for v0.08-T01, S01 batch). **A dropped line changes nothing the run decided or did, and the run
  then exits 1**, printing `agentspace: Cannot write the guard's log <path>: <error>.` once, at the
  first line it drops: a run that cannot report what it found has not succeeded (D36).
- **The lines are exactly these** (P2's form; their text is the architect's, 2026-11-21, for
  v0.08-T01, S01 batch):

  ```
  <time> host=<project> stopped since=<since>
  <time> host=<project> unexplained since=<since> stops=<stop>
  <time> host=<project> unexplained since=<since> stops=<stop> provisioning=running
  <time> host=<project> failed step=<step> reason=<reason>
  <time> failed step=<step> reason=<reason>
  ```

  - **`<time>`** is the time the line is written, in UTC, as `YYYY-MM-DDTHH:MM:SSZ`, truncated to
    the whole second (P2). **`<since>`** and **`<stop>`** are the host's since and stop time
    (step 6), in the same form. A `LaunchTime` with fractions of a second is truncated to the whole
    second before it is compared or written.
  - **`host=<project>`** is the record's `project`, and comes right after
    `<time>` (P2). A line not about one host carries none (P2). **From v0.12 the field is
    `host=<host name>`**, which for a host not on `linux/arm64` is `<project>.<os>-<arch>`, such as
    `host=example.linux-amd64`, so two hosts of one project never share a line's name, and every
    `linux/arm64` host's line is unchanged byte for byte (D91; architect, 2026-11-26, for
    v0.12-T01, pin P12). The
    file's bytes stay [state.md, The guard's log](state.md#the-guards-log)'s.
  - **`<step>`** on a host's line is one of `instance` (step 4's stack read, or step 5's answer
    for that host: not found, or a member missing, a running instance's `LaunchTime` among
    them), `lock` (the provisioning lock not tried),
    `stop` and `horizon`. On the run's line it is one of `lock` (`guard.lock` not taken), `hosts`,
    `leases`, `describe`, and, for #0034's sign-in message, the step of the call that met it:
    `instance`, `describe`, `stop` or `horizon`.
  - **`reason`** is the last field and runs to the end of the line: the failure's message without
    its `agentspace: ` prefix, and without the `Host '<project>': ` that stderr puts before a
    host's, with each control character in it written as `?`, as `provision.log`'s reason is
    ([provision](#provision), its log). It MUST NOT hold the token or any text of the Bot
    credential, which no failure message holds ([Secrecy](#secrecy)).
  - **A run's lines come in the order of its steps**: a host's `instance` failure in step 4, then
    each host's step 6 line in the registry's order, then each `horizon` failure in step 7's.
    **Step 5's failures for one host**, an instance not in the answer, are written at that host's
    place in step 6's order, as is a member missing from its instance.
- **What a line says about a host is the same decision `status -All` reports** (D60): a host
  logged `unexplained` with `stops=<stop>` is one `status -All` would show as
  `Guard     unexplained; stops at <h:mm><am|pm>` at the same time, with `<stop>` in the laptop's
  zone.

#### Its streams, exit codes and help

**`-Quiet`** (architect, 2026-11-21, for v0.08-T01, S01 batch) suppresses the guard's progress lines: the three of step 6
and the closing line of step 8. As for every command ([Messages](#messages)), its failures always
print, and so does `-All`'s count line. **The log is the same with `-Quiet` or without it**, and so
is everything the run decides and does. The keeper starts the guard without `-Quiet` (D63); its
streams reach nobody.

**An expired AWS sign-in** (#0034): whichever call meets it, step 4's, step 5's, a stop or a send,
the run prints `agentspace: AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry.`,
logs `<time> failed step=<step> reason=AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry.`
with no `host=` field, makes no further call, and exits 1 (D56: "logs that and stops nothing"; P8,
architect, 2026-11-21, for v0.08-T01). Met at step 4 or 5, which is where an expired sign-in is met
in practice, it stops nothing and sends nothing. Met later, a stop already requested stands. The
keeper starts the next guard 5 minutes later, which meets it again until a person signs in, so the
log gains one such line per run while the sign-in has expired, and nothing reaches Terry's phone
(D60; architect, 2026-11-21, for v0.08-T01, S01 batch).

**Stdout:** nothing, ever. **Stderr:** the progress lines above, unless `-Quiet`; every failure's
message; and nothing of the AWS CLI's but its error text inside a failure's message. No program's
output is passed through: the guard reads every answer it gets. **Exit codes** (D36; P8,
architect, 2026-11-21, for v0.08-T01, for a failed AWS call; P18, architect, 2026-11-21, for
v0.08-T01, for the lease state file; the rest architect, 2026-11-21, for v0.08-T01, S01 batch):

| Exit | When |
|---|---|
| 0 | **The run did all it decided to do:** every due host whose lock was free was asked to stop, every running host was sent its horizon, every line was logged, and nothing failed. A run that finds every host explained, or no host running, exits 0. **So does a run that finds `guard.lock` held** (D63, P3), which reads, decides and logs nothing because the guard holding the lock does this run's work. A run that finds no lease state file never exits 0 (P18). |
| 1 | **Anything failed:** a usage error; `guard.lock` not taken for a reason other than its being held; the host registry not read; the lease state file missing, not read or not valid, a duplicate `id` included (P18), with nothing stopped and no horizon sent; the `describe-instances` call; any host's part (its instance ID, its instance, its provisioning lock, its stop or its horizon's send); a log line dropped; #0034's sign-in message. A host's part that failed never turns another host's stop back, and a run that exits 1 has still done every stop and every send it could. |

**Its environment** (P4, architect, 2026-11-21, for v0.08-T01). The guard reads, of the variables
[Environment variables](#environment-variables) lists:
- **`USERPROFILE` and `SystemRoot`**, checked as every command checks them: the home holds
  `hosts.json`, `guard.lock`, `guard.log` and each host's `provision.lock`.
- **`AGENTSPACE_STATE_DIR`**, for the lease state file alone, as the ProxyCommand reads it.
- **`AGENTSPACE_AWS_CMD`**, the test seam's AWS CLI ([The test seam](#the-test-seam)), and
  **`PATH`**, for the AWS CLI's fallback.
- **`*_POSIX_FD_STATE`** is removed, and **`AGENTSPACE_NESTED`** set, for the AWS CLI it starts, as
  for every program the operator starts.

**It reads no other.** `AGENTSPACE_SSH_CMD`, `AGENTSPACE_SCP_CMD` and `AGENTSPACE_TIMEZONE` name
programs and a zone it never uses; `AGENTSPACE_SSH_DIR`, `AGENTSPACE_PROXY_COMMAND` and
`AGENTSPACE_DIAGNOSTIC` change nothing it does. **Its progress lines' `<h:mm><am|pm>` uses the
laptop's zone as the system gives it**, never `AGENTSPACE_TIMEZONE`, which is the push's alone
(architect, 2026-11-21, for v0.08-T01, S01 batch). **A guard the keeper starts gets the environment the lease CLI gives a
provisioning run, with every `AGENTSPACE_*_CMD` the keeper itself was given** (P4;
[keeper.md, The guard's environment](keeper.md#the-guards-environment)), so a conformance home
reaches it, and a keeper started with `AGENTSPACE_AWS_CMD` set starts guards against that
stand-in ([Environment variables](#environment-variables)).

**Its seams for conformance** (D34): the throwaway home of [The test seam](#the-test-seam), with
`hosts.json` written by the case; the lease state file written into the case's state folder, with
times set relative to the real clock, since the guard has no clock seam (architect, 2026-11-21, for v0.08-T01, S01 batch);
`guard.lock` and each `provision.lock` held by the case where it needs them held; and a stand-in
AWS CLI through `AGENTSPACE_AWS_CMD`, which answers `cloudformation describe-stacks`,
`ec2 describe-instances` with each instance's `InstanceId`, `State.Name` and `LaunchTime`,
`ec2 stop-instances` and `ssm send-command`, records each call's arguments, and exits non-zero, or
prints #0034's sign-in text, where a case needs a failure.

**Help** (architect, 2026-11-21, for v0.08-T01; v0.12's change to it, its project's leases on its platform, architect, 2026-11-26, for v0.12-T01, pin P60):

```
Usage: agentspace-operator guard [-Quiet]

Stops every running host that no live lease explains, once 15 minutes have
passed since the later of its start and its project's last lease end, and
sends every running host its lease horizon, the end of its project's leases
on its platform. Leaves a host whose provisioning run is working on it. Acts
on every host in ~/.agentspace/hosts.json, and takes no -Host or -All. Logs
each stop, each unexplained host and each failure to ~/.agentspace/guard.log.

The keeper runs it every 5 minutes; you can also run it yourself. A guard
that finds another one running exits at once.

Exit codes: 0 success, or another guard is running; 1 failure.
```

### retire

```
operator retire -Host <project> [-Platform <os/arch>] -Confirm <host name> [-Quiet]
```

**Removes one host for good** (D104): its CloudFormation stack, by CloudFormation's delete, waited
on to the end, which removes the host's instance and its root volume; then the host's laptop files,
its operator alias, its lines in agentspace's known-hosts file and its folder `hosts\<host name>\`;
and its record in the host registry. **The host's root volume, and everything on it, is gone for
good, and nothing brings it back** (architect, 2026-11-28, for v0.12-T06, pin P9): the template
gives no resource a `DeletionPolicy` and the instance no termination protection, and marks the
root volume `DeleteOnTermination` (`infra/agentspace.yaml`), so the stack's delete deletes the
volume with the instance and keeps no snapshot. It is how a host is replaced: the project stays on
the project list, so its next lease on that platform makes a new host, by a provisioning run, as
its first lease there did (D48, D54). **It is a person's command, or the architect's with Terry's
yes for that host** (D104), since it destroys the host's disk: **no agentspace program starts it
and no seam names it**, and the guard, the keeper, the EC2 driver and the lease CLI never run it
(architect, 2026-11-28, for v0.12-T06, pin P11).

**A rule cited "architect, 2026-11-28, for v0.12-T06, pin Pn" is one of v0.12-T06's dev lead's
pins for `retire`, P1 to P22, as the architect ruled it.** Every choice E0.12-T06-S01's writer made
that the dev lead raised as a pin cites the pin that ruled it, and the writer's other choices are
this section's plain text.

#### Its command line

- **`-Host <project>` is required, and names a project's host as for every command**
  ([From the command line](#from-the-command-line)). `retire` without it is refused by host check
  4, `agentspace: retire needs -Host <project>.` (architect, 2026-11-28, for v0.12-T06, pin
  P1). **`-Platform <os/arch>` is optional, and picks the project's
  host on that platform**, `linux/arm64` without it, exactly as for every other command
  ([Command line](#command-line); pin P1).
- **`-Confirm <host name>` is required**, and is `retire`'s alone (pin P1): `retire` without it is
  refused by host check 7, and any other command given it by host check 6
  ([Command line](#command-line)). **The argument after `-Confirm` is its value, whatever it looks
  like**, as for `-Alias`, so `-Confirm -x` gives it the value `-x`.
- **The host's name that `-Confirm` MUST equal** is [Messages](#messages)' `<host name>`, built from
  the normalized `-Host` and `-Platform`: `<project>` on `linux/arm64`, and `<project>.<os>-<arch>`
  on every other platform ([A host's platform and its names](#a-hosts-platform-and-its-names)), so
  `agentspace` or `agentspace.windows-amd64` (pin P2). **It is compared byte for byte with the
  value as given, with no trim and no case fold**, so `-Host Agentspace -Confirm Agentspace` is
  refused, though `-Host`'s value is normalized to `agentspace`.
- **The other parameters keep the refusals every command gives them** ([Command
  line](#command-line); pin P12): `-All` is refused by host check 2, `-Alias` by the first `-Alias`
  check, since any command but `up` given it fails, and `-InstanceType` by host check 5, since any
  command but `deploy` given it fails, each with its existing message. **Only `-GiB` is checked for
  its form alone**, its value ignored, as for every command but `grow`. **`-Quiet` hides every line
  that is not a failure**, the `Left` lines and the last line included (pin P20).

**Its one check of its own comes after the other checks of the command line, before the last
check and before the home and the system folder**, as `grow`'s `-GiB` check does, so it needs no
file and starts no program ([Command line](#command-line)), and is exit 1 (D104: before any AWS
call; pin P3). **From v1.0-T04 `retire` refuses no host by its name** (D128): `retire -Host
swimcoach -Confirm swimcoach` passes the command line and is decided by the registry, a project
with no record having nothing to retire.
1. **The confirmation.** A `-Confirm` value that is not the host's name fails with
   `agentspace: -Confirm '<arg>' is not the host's name, '<host name>'; nothing was retired.`, where
   `<arg>` is the value as given, with each control character in it written as `?`, as every usage
   error writes it (pins P2 and P21).

#### Its steps

**Every refusal D104 names comes before any call to AWS, and changes no file** (D104; pin P3): the
confirmation, a held `provision.lock` and a live lease. **The one exception is step 3's**:
a refusal at step 4 MAY leave the host's folder and its `provision.lock`, which step 3 makes when
they are missing, as a `deploy` refused after it took its lock does (architect, 2026-11-28, for
v0.12-T06, pin P25). The first change is step 5's
removal of the record's `instance_type`, made only once all three have passed (pin P16). `<stack>`
is the host's record's `stack`, and `<host alias>` its operator alias and host-key name,
`agentspace-host.<host name>` ([A host's platform and its names](#a-hosts-platform-and-its-names)).

1. **The command line's checks, its own one among them**, then the home and the system folder, as
   for every command ([Command line](#command-line)).
2. **Finds the host's record**, reading the host registry without its lock, as every command's
   lookup does ([The host registry, as the operator uses
   it](#the-host-registry-as-the-operator-uses-it): a read takes no lock; pin P13); every write
   below re-reads the registry under `hosts.lock`. A registry that cannot be read or is not valid
   fails with that section's message. **A project with no record on the platform is not a failure
   for `retire`**: it takes the path of [A host with no record](#a-host-with-no-record), below.
3. **Takes the host's `provision.lock`, without waiting, as [deploy](#deploy) takes it, and holds
   it for its whole life** (pins P3 and P14): one try, **creating the host's folder and the file
   when they are missing**, as `deploy` does ([state.md, The provisioning run's
   lock](state.md#the-provisioning-runs-lock)). **A record need not have a folder**: one whose
   first run failed to start has none ([state.md, A host's folder](state.md#a-hosts-folder)), and
   the lock is taken the same way then (pin P14).
   - **A lock another program holds refuses `retire`**, exit 1, with
     `agentspace: A provisioning run or deploy for '<host name>' is already running; the retire did not run.`
     (pin P21), in the form of `deploy`'s, and makes no AWS call and changes no file.
   - **A lock that cannot be taken for any other reason** fails with
     `agentspace: Cannot take <path>: <error>.`, `<path>` and `<error>` as [provision](#provision)'s
     step 2 writes them.
   - **While `retire` holds it, no provisioning run of the host runs, no person's `deploy` of it
     runs, and the guard leaves the host unstopped** ([guard](#guard), step 6), as while a run
     holds it.
4. **Reads the project's leases on the platform, under the lease state lock** (pin P3): it takes
   `<state folder>\leases.lock`, in the state folder `AGENTSPACE_STATE_DIR` names, else
   `%USERPROFILE%\.agentspace`, waiting for it up to 30 seconds as [provision](#provision)'s step
   4.1 does, with that step's two messages for a lock not taken; then reads
   `<state folder>\leases.json` whole and read-only, takes one reading's time, and decides each
   lease by [state.md, Live leases and the lease
   horizon](state.md#live-leases-and-the-lease-horizon), D56's definition, as the guard and
   `status -All` read it: **the project's leases on the platform** are the records whose `project`
   is the host's record's and whose `platform` is the host's.
   - **A live lease** (`pending`, or `ready` and unexpired at the reading's time) **refuses
     `retire`**, exit 1, with
     `agentspace: Project '<project>' has a live lease on <platform>, so its host '<host name>' is not retired.`
     (pins P3 and P21), which names the project as `'<project>'` on every platform and the host by
     its host name. It releases the lease state lock and changes no file, but for step 3's folder and
     lock when that step made them (pin P25).
   - **A lease state file that is missing, cannot be read or is not valid refuses `retire`** with
     the guard's message, `agentspace: The lease state file <path> cannot be read: <reason>.`, and
     `the file does not exist` for a missing file ([guard](#guard), step 3; pin P19): **a missing
     file is not "no leases" here**, as it is not for the guard, since a laptop that lost its
     `leases.json` MUST NOT cost a working agent its host's disk. **`retire` MUST check that the
     file exists before it takes the lease state lock, without the lock**, and refuse a missing
     file then, so that the refusal leaves no `leases.lock` and no state folder behind; **it MUST
     read the file again under the lock**, and refuse there too a file that has vanished since
     (architect, 2026-11-28, for v0.12-T06, pin P24).
   - **Only the leases of that one state folder count**, as for the guard ([What the guard can
     race](#what-the-guard-can-race)): a person who keeps leases under another state folder runs
     `retire` with it set.
5. **With no live lease, removes the record's `instance_type`, in the same hold of the lease state
   lock** (pin P16): it takes `hosts.lock` within the lease state lock, in the order of the locks
   ([state.md, The order of the locks](state.md#the-order-of-the-locks)), re-reads the registry,
   removes the member from the host's record, changing nothing else, and writes the file; then it
   releases `hosts.lock`, then the lease state lock, and only then calls AWS. A record that holds
   none is left as it is, and a lock or a write that fails fails `retire` with the host registry's
   messages, before any AWS call. **Why**: the EC2 driver's place answers a lease of a `ready` host
   whose type meets its size exactly `ready` at once, whether or not `provision.lock` is held
   ([driver.md, On a `ready` host](driver.md#on-a-ready-host), row 3; D66), so a `create` made
   while the stack is deleted would get a `ready` lease on a host that is going away. **A record
   with no type answers row 2**, so such a `create` answers `pending`, and its run, which finds
   `provision.lock` held, does not start; once the record is gone, that lease's next `create` or
   `get` makes a new host ([state.md, What two commands at once can
   see](state.md#what-two-commands-at-once-can-see)). A `create` is wholly before this step's hold
   of the lease state lock or wholly after it: before, its lease is live, and step 4 refuses.
6. **Reads the stack's state**, with `cloudformation describe-stacks --stack-name <stack>`
   ([Calls by command](#calls-by-command)), reading `Stacks[0].StackStatus` alone (pins P3 and
   P15):
   - **No stack**, a failure whose error text holds `does not exist`, without regard to case, as
     [deploy](#deploy)'s existence check reads it, **or `DELETE_COMPLETE`**: the stack is gone. It
     prints `Stack '<stack>' does not exist; removing the host's record and laptop files.` and goes
     to step 9 (D104: "a record whose stack is gone is removed with its files"; pins P15 and P21).
   - **`DELETE_IN_PROGRESS`**: the stack is already being deleted. It prints
     `Stack '<stack>' is already being deleted; waiting for it...`, makes no delete call, and goes to
     step 8 (pin P21).
   - **Any other status that ends `_IN_PROGRESS`**, but `REVIEW_IN_PROGRESS`: a stack in the middle
     of an operation, which a delete would cut short. `retire` fails with `deploy`'s message for it,
     `agentspace: Stack '<stack>' is <status>; try again once that operation has finished.`, exit 1,
     and removes nothing more (pin P15).
   - **Every other status is deleted, in step 7** (pin P15): `REVIEW_IN_PROGRESS`, which `deploy`
     reads as no stack, since it holds a change set and no resources; every `_COMPLETE` but
     `DELETE_COMPLETE`; and every `_FAILED`, `DELETE_FAILED` included. `DELETE_FAILED` is a delete
     that CloudFormation tries again when asked again, which is how a rerun goes on.
   - **Any other failure of the call** fails `retire` under [AWS failures](#aws-failures), #0034's
     sign-in message first, and **an answer with no string `Stacks[0].StackStatus`** fails it with
     `agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].StackStatus.`,
     each removing nothing more (pin P7).
7. **Asks CloudFormation to delete the stack**, with
   `cloudformation delete-stack --stack-name <stack>` ([Calls by command](#calls-by-command)),
   having printed
   `Deleting stack '<stack>' in <region>, and with it the host's instance and its disk...`,
   `<region>` being the host's region, where the delete is made (D183 R2)
   (pin P21). A failure fails `retire` under [AWS failures](#aws-failures), #0034's sign-in message
   first, and removes nothing more (pin P7). **The stack's delete removes every resource the stack
   holds**, the instance and its root volume, which the stack deletes with the instance, the role,
   the instance profile, the security group and the alarm ([The stack](#the-stack)), and touches no
   other stack (D44). **A running instance is not refused**: the delete terminates it (pin P9).
8. **Waits for the delete to end, by the operator's own poll** (pin P4), never by
   `aws cloudformation wait stack-delete-complete`, whose fixed time limit and one exit code cannot
   tell `DELETE_FAILED` from a timeout. It reads `cloudformation describe-stacks --stack-name
   <stack>`, as step 6 does, with a 10-second pause after each check, and the wait's timing is that
   of [the other waits](#calls-by-command): the 30-minute deadline, counted from the wait's start,
   is tested after each check that did not end the wait, and the last pause is cut short to end on
   it. It prints nothing more while it waits. Each check ends the wait or not by what it reads:
   - **No stack, or `DELETE_COMPLETE`**: the stack is gone. It prints `Stack '<stack>' is deleted.`
     and goes on to step 9 (pin P21).
   - **`DELETE_IN_PROGRESS`**: the next check, after the pause, unless the deadline has passed.
   - **`DELETE_FAILED`** fails `retire`, exit 1, with
     `agentspace: Stack '<stack>' is DELETE_FAILED; the host's record and laptop files are kept. Read its events, fix the cause, then run 'agentspace-operator retire -Host <project> -Confirm <host name>' again.`
     (pins P7 and P21).
   - **Any other status** fails it with
     `agentspace: Stack '<stack>' is <status>, not being deleted; the host's record and laptop files are kept. Look at its events.`
     (pin P21).
   - **The deadline passed with the stack still `DELETE_IN_PROGRESS`** fails it with
     `agentspace: Stack '<stack>' is still DELETE_IN_PROGRESS after 30 minutes; the host's record and laptop files are kept. Run 'agentspace-operator retire -Host <project> -Confirm <host name>' again to go on waiting.`
     (pins P4, P7 and P21).
   - **A failed call, or an answer with no string `Stacks[0].StackStatus`**, fails it as in step 6,
     the record and the files kept (pins P4 and P7).

   **In the command line the `DELETE_FAILED` and deadline messages suggest, ` -Platform <platform>`
   follows `-Host <project>` for a host not on `linux/arm64`, and only then**, as
   [Messages](#messages) says (pin P21): so a `windows/amd64` host's message reads
   `'agentspace-operator retire -Host <project> -Platform windows/amd64 -Confirm <project>.windows-amd64'`,
   and a `linux/arm64` host's holds no `-Platform`. `-Confirm <host name>` names the host's name,
   so the line is the one to run.
9. **Removes the host's laptop files**, in this order, **each one that is already absent counted as
   removed** (pins P5 and P20), so a rerun after any failure goes on where the last stopped:
   1. **The operator alias, `<ssh folder>\agentspace.d\<host alias>`**, in the ssh folder
      `AGENTSPACE_SSH_DIR` names, else `%USERPROFILE%\.ssh`, **when its first line is this host's
      owner mark** ([state.md, A host's operator alias](state.md#a-hosts-operator-alias)), and
      every `<ssh folder>\<host alias>.agentspace-tmp-<hex>` a killed write left. **A file there
      whose first line is not this host's owner mark, and anything there that is not a file, a
      link included, is left as it is, never followed**: it is not agentspace's alias for the host,
      and `retire` prints `Left <path>: it is not agentspace's alias for '<host name>'.` and goes on
      (pins P20 and P21). The `Include` line is never touched, since every other alias needs it.
   2. **The host's lines in agentspace's known-hosts file**, `%USERPROFILE%\.agentspace\known_hosts`
      (D104; pins P6 and P18; [state.md, Agentspace's host
      keys](state.md#agentspaces-host-keys)). **It checks that the file exists first**, since
      `ssh-keygen -F` on a missing file exits 255: **a missing file holds nothing to remove**, and
      no program is started for it. Otherwise it starts the real
      `%SystemRoot%\System32\OpenSSH\ssh-keygen.exe`, by its full path and through no seam
      ([Programs it starts](#programs-it-starts); [The test seam](#the-test-seam), "Not covered"),
      twice at most (pin P18): `ssh-keygen -F <host alias> -f <known_hosts path>`, which finds the
      host's lines, hashed or plain, and exits 0 when it finds one and 1 when it finds none; then,
      only when it found one, `ssh-keygen -R <host alias> -f <known_hosts path>`, which removes
      every such line and keeps the file as it was before the change as `known_hosts.old` beside
      it. **Then, whether or not this run started `-R`, it removes `known_hosts.old` when it is
      there** (pin P6), so a rerun after a run killed between the two finishes it. Each program's
      output is read and never passed through. An `-F` that exits with any other code, or an `-R`
      that exits non-zero, fails `retire` with
      `agentspace: Could not remove the host key of '<host alias>' from <path>: <tool output>`
      (pin P21), in the form of the operator key's message
      ([How the operator reaches a host](#how-the-operator-reaches-a-host)).
   3. **The files of the host's folder, `%USERPROFILE%\.agentspace\hosts\<host name>\`, but its
      `provision.lock`**: exactly the files [state.md, A host's folder](state.md#a-hosts-folder)
      names, `id_ed25519`, `id_ed25519.pub`, `id_ed25519-cert.pub`, `provision.log`,
      `localswim-pushed.json`, `install-warnings` (a copy a provisioning run's resync left, D138
      S1, ruled a third time for #0350), and the temporary files state.md names beside them
      (`sign-<hex>.pub`, `sign-<hex>-cert.pub`, `localswim-pushed.json.<hex>.tmp`). **Any other
      file there is a person's, and is left** (pin P20).

   **A file that cannot be removed** fails `retire`, exit 1, with `agentspace: Cannot remove <path>.`,
   `<path>` its full path, the record kept (pins P7 and P21).
10. **Removes the host's record from the host registry**, under `hosts.lock` alone, while
    `provision.lock` is still held, so no run starts for the host in between (pins P5 and P13): it
    re-reads the registry under the lock, removes the record whose `project` and platform are the
    host's, changing no other record, and writes the file ([state.md, The host
    registry](state.md#the-host-registry)). **A record already gone is not an error**, and nothing
    is written then. A lock not taken within its 30 seconds, or a write that fails, fails `retire`
    with the host registry's messages, the files already gone (pin P7).
11. **Releases `provision.lock`, then removes the lock file, then the host's folder when it is
    empty** (pin P17). **A lock file that another program has open by then is left**: a
    provisioning run or a `deploy` of a new host of the same name that took the lock once it was
    released. `retire` prints
    `Left <path>: a provisioning run or deploy for '<host name>' holds it.`, leaves the folder with
    it, printing no line for the folder, and goes on; it is not a failure. A lock file that cannot
    be removed for any other reason fails `retire` with `agentspace: Cannot remove <path>.`, exit 1,
    the record already gone, and a rerun removes it as [A host with no
    record](#a-host-with-no-record) says. **A folder that is not empty is left**, with the files
    in it, and `retire` prints
    `Left <path>: it holds files that are not agentspace's.` (pins P20 and P21), the folder's path
    as `<path>`: a person's file, or the files of a new host's run that started once the lock was
    free. Neither is a failure. No program of agentspace's that takes the lock is changed for this
    (pin P17).
12. **Prints `Retired '<host name>': its stack '<stack>', its record and its laptop files are gone.`**
    and exits 0 (pin P21).

#### A host with no record

**A project with no record on the platform has nothing to retire** (D104), and `retire` makes no
AWS call for it and writes nothing to the host registry (architect, 2026-11-28, for v0.12-T06, pin
P8). **The host's laptop files can outlive its record**, as when a command that names the host,
such as a person's `status -Host`, wrote its alias, key or certificate again while `retire` ran,
or when a run was killed after step 10; so the files of step 9 are removed here too:
- **When the host's folder exists, `retire` first takes its `provision.lock` as step 3 does**, but
  never creating the folder, as the guard never creates it ([guard](#guard), step 6), and a held
  lock refuses it with step 3's message: a new host of the same name can be being made. With no
  folder there is no lock to take (pins P8 and P14).
- **Then step 9's three removals, then step 11's**, with their messages and failures.
- **Then it prints one line and exits 0** (pin P21):
  `Host '<host name>' has no record; there is nothing to retire.` when it removed no file, or
  `Host '<host name>' had no record; removed the laptop files it left.` when it removed any.

The command line's checks, the confirmation's among them, come first, as for any `retire`. A
missing host registry holds no record, so `retire` of any host finds none (D128).

#### What a failure part way leaves, and a rerun

**`retire` is idempotent** (D104): every step either finds its work done or does it, so **a rerun
after any failure MUST finish the work** (architect, 2026-11-28, for v0.12-T06, pin P5), and a
rerun after a success has nothing to retire.

| Failure | What it leaves | A rerun |
|---|---|---|
| Any refusal of the command line, steps 2 to 4, or a lock or write failing at step 5 | Nothing changed, the host and its files as they were, but for the host's folder and `provision.lock` when step 3 made them and step 4 refused (pin P25) | Runs whole, once the cause is gone |
| Step 6 or 7 failing, a sign-in that has expired included, or step 6's `_IN_PROGRESS` refusal | The stack as it was; the record without its `instance_type` (step 5), every file kept. A lease made meanwhile answers `pending`, and its run records the type again: that costs one run (pin P16) | Reads the stack again and deletes it |
| Step 8's `DELETE_FAILED`, its other status, its deadline, or a failed check | The stack `DELETE_FAILED` or still being deleted; the record without its type, every file kept | Step 6 finds `DELETE_FAILED` and asks the delete again, which CloudFormation tries again; or finds `DELETE_IN_PROGRESS` and waits; or finds it gone and goes to step 9 |
| Step 9 failing at a file | The stack gone; the files before that one removed; the record kept | Step 6 finds no stack, and step 9 removes the rest |
| Step 10 failing | The stack and the files gone; the record kept | Step 6 finds no stack; step 9 finds every file absent; step 10 removes the record |
| Step 11 failing, or killed after step 10 | The stack, the files and the record gone; perhaps the folder with its lock file | [A host with no record](#a-host-with-no-record) removes the lock file and the folder |

**A lease made after a failure is a live lease**, so a rerun with a lease of the project on the
platform `pending` or `ready` is refused at step 4, as any `retire` is: the lease is released first,
by its holder (D104).

#### What it never touches

- **The project list**: the project stays approved on the platform, so its next lease there makes a
  new host (architect, 2026-11-28, for v0.12-T06, pin P9; D54). agentspace never writes the file.
- **The lease state file, every lease folder and every lease's alias** (pin P9): `retire` reads the
  lease state file and writes nothing to it, and a lease of the project that is not live, released,
  expired or `unsatisfiable`, keeps its record. The lease state lock it holds in steps 4 and 5 is
  released before any call to AWS.
- **Every other host**, its record, stack, alias, key, certificate, folder and lines in
  `known_hosts`, the project's hosts on other platforms among them; and the user's own
  `%USERPROFILE%\.ssh\known_hosts` and `config`, with any entry the user wrote there.
- **`guard.log`, `guard.lock`, the CA, `stack-parameters.json`, the operator's folders and the
  keeper's files** (pin P9). The keeper keeps no holder for a host with no `ready` lease (D50), so
  no holder of the host is running.
- **It never signs a certificate, makes a key or writes an alias**, though it names a host:
  every other command given `-Host` does ([How the operator reaches a
  host](#how-the-operator-reaches-a-host)), and `retire` removes them. **It never reads the host's
  instance ID**, makes no `ec2` or `ssm` call, and starts no `ssh` or `scp`.

#### Its streams, exit codes and help

**Stdout:** nothing, ever: no program's output is passed through, and `ssh-keygen`'s and the AWS
CLI's are read. **Stderr:** the progress lines, the `Left` lines and the last line above, unless
`-Quiet`, and every failure's message (architect, 2026-11-28, for v0.12-T06, pins P10 and P20).
**Exit codes:** 0 when the host was retired or had nothing to retire, `Left` lines or not; 1 for
everything else, usage errors and refusals included, as for every command ([Exit
codes](#exit-codes); pin P10).

**Its environment**: `USERPROFILE` and `SystemRoot`, as every command reads them;
`AGENTSPACE_STATE_DIR`, for the lease state file and its lock alone; `AGENTSPACE_SSH_DIR`, for the
operator alias; and `AGENTSPACE_AWS_CMD`, the test seam's AWS CLI ([The test seam](#the-test-seam)).
`ssh-keygen` has no seam variable, so a check runs the real one against its throwaway home
([The test seam](#the-test-seam), "Not covered"; pin P18); `retire` adds no `AGENTSPACE_*`
variable.

**Which checks show it** (D104's T06 and T07): a conformance file,
`conformance/operator/test-unmet-host-retire.ps1`, against the stand-in `aws` and the real
`ssh-keygen` in a throwaway home, for the command line, the refusals and their order, the calls in
order and the files and record removed, a hashed and a plain `known_hosts` line among them
([conformance.md, v0.12-T06's cases for `retire`](conformance.md#v012-t06s-cases-for-retire));
the operator crate's own tests for what no stand-in can time or race, the wait's 30-minute deadline
and a lease `create` placed mid-retire answering `pending`, never `ready` (pin P16), among them;
and E0.12-T07-S01's live run, which retires T05-S02's `windows/amd64` test host, for a real stack's
delete.

**Help** (E0.12-T06-S01's text, under the architect's rulings, 2026-11-28, for v0.12-T06, pins P1,
P9 and P11):

```
Usage: agentspace-operator retire -Host <project> [-Platform <os/arch>] -Confirm <host name> [-Quiet]

Destroys a host for good: deletes its CloudFormation stack in the host's
region, which deletes the host's instance and its root volume, waits for the
delete to end, then removes the host's record from ~/.agentspace/hosts.json,
its folder in ~/.agentspace/hosts, its SSH alias and its host key. The root
volume, and everything on it, is gone for good. The project's next lease on
that platform makes a new host.

  -Host <project>       The project whose host to retire.
  -Platform <os/arch>   The host's platform (default: linux/arm64).
  -Confirm <host name>  The host's name, typed out: <project> on linux/arm64,
                        <project>.<os>-<arch> on any other platform.

Refuses, before any AWS call, a host with a live lease of its project on
its platform, and a host that a provisioning run or a deploy is working
on. A host with no record has nothing to retire. Run it again to
finish a retire that stopped part way.

Exit codes: 0 retired, or nothing to retire; 1 failure.
```

### github-token

```
operator github-token -Project <project> [-Remove] [-Quiet]
```

**Stores a project's GitHub token on the laptop, encrypted for the Windows user alone, or removes
it** (D181 G3, G4; D182 L4; from E1.10-T01-S04, #0490). The token is one fine-grained personal
access token per project, which Terry makes in GitHub's web page for the project's one repository,
with Contents, Pull requests, Issues and Workflows read and write, Commit statuses read and Metadata
read, expiring after 366 days (D181 G2). Where and how it is kept is state.md's ([A project's GitHub
token](state.md#a-projects-github-token)); the token push carries it to the project's hosts (D181
G5; [The token push](#the-token-push)). **It is a person's command**: from v1.13 `agentspace project
create` starts it at a console alone, for the person who typed it ([lease-api.md, `project
create`](lease-api.md#agentspace-project-create); D191 P6), and no other agentspace program does. It is
the one command that reads its stdin. It reaches no host, makes no AWS call, starts
no program and reads no host's record.

**Help:**

```
Usage: agentspace-operator github-token -Project <project> [-Remove] [-Quiet]

Stores the GitHub token of a project's hosts on this laptop, in
%USERPROFILE%\.agentspace\github\<project>.json, encrypted with DPAPI for this
Windows user alone. The project's entry in projects.json MUST name its
repository first, as "repository": "<owner>/<name>". It prints a link that
fills in GitHub's form for a fine-grained token for that repository, then
reads the token from stdin, one line, never from the command line. The token
push carries it to the project's hosts.

  -Project <project>  The project whose token to store or remove.
  -Remove             Delete the project's stored token instead; nothing is
                      read from stdin and projects.json is not read.
  -Quiet              Print nothing to stdout, the link included; failures
                      still print.

Refuses a token that does not start with github_pat_, and a token given on
the command line, by every command. The token is never printed.

Exit codes: 0 stored or removed, or nothing to remove; 1 failure.
```

**Its command line** ([Command line](#command-line)): `github-token` takes `-Project`, `-Remove`
and `-Quiet`, which every command takes, and no other parameter; `-Project` is required. **`-Quiet`
withholds every line it prints to stdout**: the four lines of step 2 below, and the `Stored ...`,
`Removed ...` and `No GitHub token is stored ...` lines. Every failure still prints, and stdin is read
the same way with it as without it. Before any of it, **the token guard
refuses a line that holds a GitHub token**, whatever the command.

**With `-Remove`:**
1. **It deletes `%USERPROFILE%\.agentspace\github\<project>.json`**, for any project in the
   normalized form, listed or not. It MUST NOT read the project list, and MUST NOT read stdin.
2. **It prints to stdout `Removed the GitHub token of <project>.`** when it deleted the file, or
   `No GitHub token is stored for <project>.` when there was none, and exits 0. A file that cannot
   be deleted fails with `agentspace: The GitHub token of <project> was not removed: <reason>`,
   exit 1, `<reason>` being one of the reader's sentences in the table below. The removal works on
   every system.

**Without `-Remove`, it stores a token, in this order**, and the first failure ends it with exit 1:
1. **It reads the project list** ([state.md, The project list](state.md#the-project-list)). A list
   that cannot be read fails with `provision`'s message for it,
   `agentspace: The project list <path> cannot be read: <reason>.`
   ([provision](#provision), step 1). A project with no entry fails with
   `agentspace: Project <project> is not in the project list.`, and an entry with no `repository`
   with `agentspace: Project <project> has no repository in the project list. Add "repository":
   "<owner>/<name>" to its entry first.` (one line). **Nothing is read from stdin before these
   pass.**
2. **It prints to stdout exactly these four lines**, `<owner>/<name>` being the entry's
   `repository` and `<owner>` the part before its `/`:

   ```
   Make a fine-grained GitHub token for <owner>/<name> at:
   https://github.com/settings/personal-access-tokens/new?name=<project>&description=agentspace+hosts+of+<project>&target_name=<owner>&expires_in=366&contents=write&pull_requests=write&issues=write&workflows=write&statuses=read&metadata=read
   Under "Repository access", choose "Only select repositories" and pick <owner>/<name>: the link cannot pick it.
   Then paste the token here and press Enter, or pipe it to this command.
   ```

   The link fills in GitHub's form for D181 G2's token: its name, its description, the owner, 366
   days and the six permissions. GitHub's form takes no repository from a link, so the third line
   says to pick it.
3. **It reads one line from stdin**: up to the first LF, with that LF dropped and a CR right before
   it dropped too, and nothing else trimmed; at most 4096 bytes are read, so a longer line is no
   token. **When stdin is a Windows console, its echo is off while the line is read**, and the
   console's mode is put back afterwards on every path, so the token is never shown. A pipe or a
   file is read as it is. The line read MUST be held in memory that zeroes itself when dropped. A
   read that fails fails with `agentspace: No token could be read from stdin. Nothing was stored.`
4. **An empty line, or no input at all, fails with**
   `agentspace: No token was given on stdin. Nothing was stored.`
5. **A line that is not a fine-grained token's shape fails with** `agentspace: That is not a
   fine-grained GitHub token, which starts with github_pat_ and holds only letters, digits and
   underscores. Nothing was stored.` (one line): `github_pat_`, then one or more ASCII letters,
   digits and underscores, 255 characters at most in all ([state.md, A project's GitHub
   token](state.md#a-projects-github-token)). **The message MUST NOT quote what was read.** A
   classic `ghp_` token is refused here, since it reaches every repository its owner can.
6. **It stores the token**, with the time now as `stored_at`. On success it prints to stdout
   `Stored the GitHub token of <project>, encrypted for this Windows user, on <YYYY-MM-DD>.`, the
   date being `stored_at`'s, UTC, and exits 0. **On a system that is not Windows** it fails with
   `agentspace: GitHub tokens are kept only on Windows. Nothing was stored.`, and writes nothing.
   Any other failure of the store fails with
   `agentspace: The GitHub token of <project> was not stored: <reason>`, `<reason>` being one of
   these sentences, in agentspace's own words, naming no path and no token:

   | Failure | `<reason>` |
   |---|---|
   | The file could not be read | `The GitHub token file could not be read.` |
   | A name, a token or a file not in agentspace's form | `The project name, the token or the GitHub token file is not in agentspace's form.` |
   | The `github` folder or the file not owner-only | `The GitHub token's folder or file is not owner-only, so it was not used.` |
   | A blob that does not decrypt for this user | `The GitHub token could not be decrypted for this Windows user.` |
   | The folder or the file could not be written | `The GitHub token file could not be written.` |
   | Not Windows | `GitHub tokens are kept only on Windows.` |

**A stdout it cannot write to** fails with exit 1 and one line on stderr that says what was done:
`agentspace: Could not write to stdout. Nothing was stored.` when it is the link of step 2, before
stdin is read; `agentspace: Could not write to stdout. The GitHub token of <project> was stored.`
when it is step 6's line, the token being stored; and with `-Remove`,
`agentspace: Could not write to stdout. ` followed by the line it could not print, `Removed the
GitHub token of <project>.` or `No GitHub token is stored for <project>.` Under `-Quiet` nothing is
written to stdout, so none of these can happen.

**Secrecy** (D181 G4), each a MUST:
- **The token MUST NOT be given on the command line**: the token guard refuses it, by every
  command ([Command line](#command-line)), so it never reaches a shell's history or a process
  list.
- **The token MUST NOT be printed, logged, passed as an argument to any program, or written
  anywhere but the encrypted file.** No message quotes stdin's line, and the success line names
  the project and the date alone.
- **A test MUST use a made-up token** (`github_pat_` followed by a test marker), and MUST NOT
  print a token's value or an environment it captured.

**What only Windows shows:** DPAPI's round trip, the owner-only folder and file, and the console's
echo. Off Windows a store fails as unsupported, after every check before it, so the command line,
the project list's checks, stdin's reading and the shape check run on any system.

### region

```
operator region [-Set <region>] [-Quiet]
```

**Shows the current region and every region with a network, or makes another region current**
(D183 R1, R3, R4; from E1.11-T01-S02, #0494). The current region is the one a new host's stack is
made in; a host keeps the region it was made in for life, and the region it is in is its record's
(D183 R1, R2). Both live in the regions file ([state.md, The regions file](state.md#the-regions-file)).
**It makes no AWS call, starts no program, reaches no host and reads no host's record.**

**Help:**

```
Usage: agentspace-operator region [-Set <region>] [-Quiet]

Shows the current region, the one a new host's stack is made in, and each
region that has a network in %USERPROFILE%\.agentspace\regions.json, by its
zones' names. With -Set, makes another region the current one. A host keeps
the region it was made in: a project's host moves to the current region only
when it is retired and made again. No VPC or subnet ID is ever printed.

  -Set <region>  The region to make current, such as us-east-1. A region
                 with no network needs network -Region <region> first.
  -Quiet         Print nothing after -Set; the listing and failures still
                 print.

Makes no AWS call and changes no host.

Exit codes: 0 success; 1 failure.
```

**Its command line** ([Command line](#command-line)): `region` takes `-Set` and `-Quiet`, which
every command takes, and no other parameter. `-Set`'s value MUST be a region's name in the form the
Command line gives, and is used as given.

**Without `-Set`, it lists**, and the lines are its report, so **they print on stderr whatever
`-Quiet` says**, as `status`'s report does ([Messages](#messages)):
1. **It reads the regions file.** A missing file is the default, `us-east-2` and no network
   ([state.md, The regions file](state.md#the-regions-file)), and nothing is written. A file that
   cannot be read or is not valid fails with `agentspace: <reason>`, exit 1, `<reason>` being one
   of the reader's sentences in the table below.
2. **It prints `Current region: <region>`**, then **`Network <region>: <zones>`** for each region
   with a network, in the order of the regions' names, `<zones>` being that network's zones' names
   in order, joined by `, `; or, when no region has one, **`No region has a network listed.`** It
   exits 0.

**With `-Set <region>`, it makes `<region>` current:**
1. **It reads the regions file**, as above, then **writes it with `current` set to `<region>`**,
   every network kept as it was. A region with no network is accepted: `network -Region <region>`
   makes one, and until then, from E1.11-T01-S03, a stack deploy that creates a host there fails
   ([The stack](#the-stack)). **The current region MAY be set at any time, and moves no host.**
2. **It prints `The current region is now <region>.`**, then, when the file lists no network for
   it, **`<region> has no network listed; network -Region <region> makes one.`**, both progress
   lines that `-Quiet` withholds, and exits 0. A file that cannot be read, is not valid or cannot be
   written fails with `agentspace: The current region was not set to <region>: <reason>`, exit 1,
   and the file is left as it was.

| Failure | `<reason>` |
|---|---|
| The file could not be read | `The regions file could not be read.` |
| A file not in agentspace's form, or a record that would not be | `The regions file is not in agentspace's form.` |
| The `.agentspace` folder or the file could not be written | `The regions file could not be written.` |

**No line it prints MUST hold a VPC or subnet ID** (D183 R3): a network is named by its region and
its zones alone.

### network

```
operator network -Region <region> [-Quiet]
```

**Makes agentspace's own network in a region that has none, and records it** (D183 R3, R5; from
E1.11-T01-S02, #0494): one CloudFormation stack, `agentspace-network`, in that region, holding one
VPC, an internet gateway, one route table with a default route to it, and one public subnet in each
of the region's available zones, each subnet mapping a public IP on launch. Its template is
`infra/agentspace-network.yaml`, carried inside the operator as `deploy`'s host template is
([What the prototype took from its checkout](#what-the-prototype-took-from-its-checkout)). It does
not change the current region; `region -Set` does. **It reaches no host and reads no host's record.**

**Help:**

```
Usage: agentspace-operator network -Region <region> [-Quiet]

Makes agentspace's network in a region that has none: deploys the
CloudFormation stack agentspace-network in <region>, with one VPC, an
internet gateway and one public subnet in each of the region's available
zones, then records the VPC and each zone's subnet in
%USERPROFILE%\.agentspace\regions.json. It does not change the current
region; region -Set does.

  -Region <region>  The region to make the network in, such as us-east-1.
  -Quiet            Print no progress; the deploy's own output and failures
                    still print.

Refuses, before any AWS call, a region that already has a network in
regions.json, and before the deploy a region with no available zone or with
more than six. No VPC or subnet ID is ever printed.

Exit codes: 0 success; 1 failure.
```

**Its command line** ([Command line](#command-line)): `network` takes `-Region`, which it requires,
and `-Quiet`, which every command takes, and no other parameter. `-Region`'s value MUST be a
region's name in the form the Command line gives, and is used as given. **Every AWS call it makes
names that region**, never the default region nor the current one (D183 R2).

**Its steps, in order**, and the first failure ends it with exit 1:
1. **It reads the regions file** ([state.md, The regions file](state.md#the-regions-file)). A file
   that cannot be read or is not valid fails with
   `agentspace: No network was made in <region>: <reason>`, `<reason>` being one of the reader's
   sentences in [region](#region)'s table. **A region the file already lists a network for fails,
   before any AWS call**, with
   `agentspace: <region> already has a network in regions.json, so no network was made.`
2. **It reads the region's available zones** with `ec2 describe-availability-zones --filters
   Name=state,Values=available Name=zone-type,Values=availability-zone`, for every
   `AvailabilityZones[].ZoneName`, in the order of their names. An answer with no
   `AvailabilityZones`, a zone with no `ZoneName`, a `ZoneName` that is not a zone of `<region>`
   (the region's name and one lowercase letter) or one given twice fails with
   `agentspace: Unexpected answer from ec2 describe-availability-zones: <what>.`, `<what>` being
   `no AvailabilityZones`, `no AvailabilityZones[].ZoneName`, `a ZoneName that is not a zone of
   <region>` or `a ZoneName given twice`. **A region with no available zone fails**, on a create
   and an update alike, with
   `agentspace: <region> has no available zone, so no network was made.` More than six is step 3's
   to refuse, since a create and an update refuse it differently.
3. **It checks whether the stack exists**, with [deploy](#deploy)'s existence check's paths but
   for the last (the architect's ruling, 2026-12-18), with `cloudformation describe-stacks
   --stack-name agentspace-network`, read for `Stacks[0].StackStatus`, and on an update for
   `Stacks[0].Parameters`, before anything is written or deployed, and **places the zones in the
   template's six zone slots, `Zone1` to `Zone6`, which are stable for the stack's life** (the
   architect's ruling, 2026-12-18): once a zone is in a slot, no later run of `network` MUST move it
   to another, since a zone that moved would replace its subnet, which hosts use.
   - **No stack**, a failure whose error text holds `does not exist`, without regard to case, **or
     `REVIEW_IN_PROGRESS`**: the deploy creates it. **A create fills the slots in the order of the
     zones' names**, `Zone1` first, and every slot above the last zone is empty. A region with more
     than six available zones fails with
     `agentspace: <region> has <n> available zones, more than the 6 agentspace's network holds, so no network was made.`
   - **`CREATE_COMPLETE`, `UPDATE_COMPLETE`, `UPDATE_ROLLBACK_COMPLETE`, `IMPORT_COMPLETE` or
     `IMPORT_ROLLBACK_COMPLETE`**, made by a person or by an earlier run that was not recorded: the
     deploy updates it. **An update reads the slots the stack holds now** from `Stacks[0].Parameters`,
     each element `{ParameterKey, ParameterValue}`, the values of the keys `Zone1` to `Zone6`, an
     absent or empty value, or a slot no element names, being an empty slot. **Each zone already in
     a slot keeps that slot**; each zone step 2 found that no slot holds takes the lowest empty slot,
     in the order of the zones' names; and **a zone in a slot that the region no longer offers keeps
     its slot**, since `network` never removes a subnet. So a zone AWS adds later goes in a slot of
     its own, after every zone already there, whatever its name. **A new zone that finds no empty
     slot fails**, before the deploy, with nothing written and no folder made, with
     `agentspace: The network stack in <region> has no empty zone slot for <zone>, a zone <region> now offers; network changes nothing. Bring it to Terry.`,
     `<zone>` being the first such zone in the order of their names (a zone's name is not an ID).
     More than six available zones fails on an update this way only, since six slots cannot hold
     seven zones. **A `Parameters` answer not of that shape fails as an unexpected answer**: no
     `Stacks[0].Parameters` array fails with
     `agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].Parameters.`,
     and an element that is not an object, that has no string `ParameterKey` or whose
     `ParameterValue` is there and not a string, a slot named twice, a slot's value that is not a
     zone of `<region>`, and a zone in two slots each count once, and any count above 0 fails with
     `agentspace: Unexpected answer from cloudformation describe-stacks: <k> of the <n> parameters of agentspace-network are not of their form.`,
     `<n>` being the elements of `Parameters`, quoting no value. The value of a key other than the
     six, such as `VpcCidr`, is not read past its shape.
   - **Any other status that ends `_IN_PROGRESS`** fails with deploy's message,
     `agentspace: Stack 'agentspace-network' is <status>; try again once that operation has finished.`
   - **`ROLLBACK_COMPLETE`** fails with deploy's message for this stack, its region and this
     command:
     `agentspace: Stack 'agentspace-network' is ROLLBACK_COMPLETE, which no update can start from. Look at its events, delete it with 'aws cloudformation delete-stack --region <region> --stack-name agentspace-network', then run 'agentspace-operator network -Region <region>' again.`
   - **Every other status**, such as `UPDATE_ROLLBACK_FAILED`, `DELETE_FAILED` or `DELETE_COMPLETE`,
     fails with
     `agentspace: The network stack in <region> is <status>; network changes nothing. Bring it to Terry.`
     **It MUST NOT name `delete-stack`**: by then hosts in that region can use the network's
     subnets, and deleting the stack would take their network from under them.

   Each control character of `<status>` is written `?`, so a message stays one line. An answer with
   no string `Stacks[0].StackStatus` fails with
   `agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].StackStatus.`,
   and #0034's sign-in failure, or any other failure of the call, fails as [AWS
   failures](#aws-failures) says. A failure here deploys nothing, makes no command folder and
   writes nothing. Then it prints the progress line
   `Making agentspace's network in <region>, in <n> zones: <zones>.`, `<n>` and `<zones>` being the
   zones the slots hold, a zone the region no longer offers included, in the order of their names.
4. **It deploys the stack.** It writes the carried template to
   `%USERPROFILE%\.agentspace\operator\<hex>\agentspace-network.yaml`, in its own command folder
   ([The operator's folder, one per command](#the-operators-folder-one-per-command)), and runs
   `cloudformation deploy --stack-name agentspace-network --template-file <that file>
   --no-fail-on-empty-changeset --tags project=agentspace-network --parameter-overrides
   Zone1=<zone or empty> ... Zone6=<zone or empty>`, **all six slots on every deploy**, in slot
   order, one argument each: `ZoneK=<zone>` for a slot step 3 put a zone in, and `ZoneK=`, empty,
   for one it left empty. The template makes no subnet for an empty slot. Every slot is named
   because `cloudformation deploy` keeps a parameter it is not given at its previous value; with
   step 3's slots, a slot's value on an update is the one it had, or a new zone in a slot that was
   empty, so **no zone moves and no subnet is replaced**. **Its output is passed through**,
   as `deploy`'s is ([Streams](#streams)), whatever `-Quiet` says. A folder or file that cannot be
   written fails with `agentspace: Cannot write <path>.`; #0034's sign-in failure fails with its
   message ([AWS failures](#aws-failures)); any other failure of the deploy fails with
   `agentspace: The agentspace-network stack's deploy in <region> failed; see the stack events in
   the console.` The command's folder is removed once the deploy has ended, whatever its outcome.
   A stack step 3 found is updated in place, and a deploy that changes nothing succeeds.
5. **It reads the stack's outputs** with `cloudformation describe-stacks --stack-name
   agentspace-network`: `VpcId`, a VPC ID's shape, and for each slot `N` that holds a zone, `ZoneN`,
   that zone's name, and `SubnetN`, a subnet ID's shape ([state.md, The regions file](state.md#the-regions-file)).
   So the record names every zone the slots hold, a zone the region no longer offers included.
   **Any of these `1 + 2n` outputs, `n` being the slots that hold a zone, missing or not of its
   form fails** with
   `agentspace: Unexpected answer from cloudformation describe-stacks: <k> of the <1 + 2n> outputs
   of agentspace-network are missing or not of their form.`, counting them and quoting none, and
   nothing is recorded.
6. **It records the network.** It reads the regions file again right before its write and changes
   only its own region's entry in `networks` (the architect's ruling, 2026-12-18): it adds the
   network, its VPC and each zone's subnet, and keeps `current` and every other network as the file
   holds them at that moment, so a `region -Set` or another region's `network` made while it ran is
   not undone. A region listed by then fails with
   `agentspace: The network stack in <region> was deployed, but nothing was recorded: regions.json lists a network for <region> now.`,
   naming no ID and writing nothing, and a file that cannot be read,
   is not valid or cannot be written fails with
   `agentspace: The network of <region> was made but not recorded: <reason>`. On success it prints
   the progress line `Recorded the network of <region>: <n> zones, <zones>.`, the zones recorded
   in the order of their names, and exits 0.

**No line it prints MUST hold a VPC or subnet ID** (D183 R3): its lines name the region and its
zones alone, and its failures count what is wrong. The deploy's passed-through output is the AWS
CLI's own, and names the stack alone. **A person runs it once per region**, before the first host is
made there; `us-east-2`'s network, made by hand before v1.11, is recorded by
`scripts/set-v111-us-east-2-zones.ps1` instead (D184 L4; [state.md, The regions file](state.md#the-regions-file)).

<a id="starting-the-box-and-waiting-for-it"></a>

## Starting a host and waiting for it

**`up` and `sync` share one start-and-wait step**, and every nested `up` runs it too, as do
`bootstrap` and `provision`. **It acts on the command's host**, with that host's instance ID, and
its rules and limits bind every host alike (D49), on every platform; the patch check it asks is
sent with the host's platform's Session Manager document ([The platform seam](#the-platform-seam)),
`AWS-RunShellScript` on both Linux platforms, and its question is both Linux platforms';
`windows/amd64`'s document, question and messages are the seam's Windows column, and its rules and
limits are these ([Windows hosts](#windows-hosts)). Place never runs it: a lease is never placed
while a host is made, and the provisioning run does the waiting (D48).

**The shared step MUST NOT try the host's `provision.lock`** (D138, O1; #0342). A provisioning run
starts its host through it, under the lock that run holds, so a try there would find the run's own
lock held and the run could never start its host. **The two `up`s try the lock themselves, before
they run it** ([up](#up), step 1a); `sync`, `bootstrap` and a provisioning run's own start run it
as before, with no try.

**The shared step asks its caller before it starts a host, and MUST NOT read a lease itself**
(D171 G1; D172 K1; E1.08-T01-S01, #0468). Its caller gives it a gate, which the step asks with the
instance ID and which answers allowed or a failure. **The step asks it twice**: right before each
`ec2 start-instances`, and, for a host that is `stopping`, once more before the wait for
`stopped`, so that a refusal does not wait first. A gate that answers a failure ends the step with
that failure: nothing is started, and the step prints no line for the start it was refused (a
`stopping` host that was allowed to wait has already printed its waiting line). **A `running` or
`pending` host is never asked about**, so it is reached as it always was.
- **Who gives which gate.** `up`, `sync`, `bootstrap` and `provision` MUST each give a gate that
  always allows: a person asked for the start, or a provisioning run holds the host's lock and
  has started it on purpose. **The ProxyCommand gives the gate that [A host starts only for a live
  lease](#a-host-starts-only-for-a-live-lease) describes**, for every kind of alias. A
  ProxyCommand that an ssh of the operator's own started is allowed by `AGENTSPACE_NESTED`, and no
  lease is read for it.
- **A person starts a host that no lease holds with `agentspace-operator up -Host <project>`**,
  which never asks a lease.

1. **Reads the instance's state.**
   - **`running` or `pending`:** nothing to start.
   - **`stopped`:** asks the gate, then prints `Starting <id>...` and asks EC2 to start it.
   - **`stopping`:** asks the gate, then prints `Waiting for <id> to finish stopping...`, waits with
     the AWS CLI's `ec2 wait instance-stopped` (its own default limit, about 10 minutes), asks the
     gate again, then prints `Starting <id>...` and asks EC2 to start it. **The wait's exit code is
     not checked** (B-34): the start request that follows is the check. A wait that gave up leaves
     an instance EC2 will not start, so the start request fails, under [AWS
     failures](#aws-failures), with its own error text or #0034's message. What the wait itself
     writes to stderr passes through in a person's `up`, and is withheld in the ProxyCommand ([What
     a caller sees](#what-a-caller-sees-d1-card-0087)).
     **How the rewrite does it** (architect, 2026-11-19, for E0.06-T03-S01): `agentspace-run`'s
     runner withholds an `Output::Ignore` call's stderr by default, and takes an opt-in, when it
     is built, that sends that stderr to the operator's own stderr; the operator's program opts in
     for a person's command, and the ProxyCommand does not. Its stdout is never passed, so `up`
     still writes nothing to stdout. The pinned `Output` is unchanged.
   - **Any other state** fails with `agentspace: Instance <id> is <state>.`
2. **Decides whether to wait.** It waits unless the state read in step 1 was `running` and the
   instance's launch time, read again now, is 20 minutes ago or more. **The second
   `ec2 describe-instances`, for the launch time, MUST run only when step 1 read `running`**; a host
   that step 1 found in any other state waits without it (architect, 2026-11-19, for v0.06, gap
   FB-09). EC2 resets the launch time at
   every start, and the patch unit's own time limit is 20 minutes, so such a host has finished its
   boot-time patch run, or failed it, long ago.
   **A nested `up` MUST NOT wait again for the instance its command has found ready** (D171 G7;
   D172 K13; E1.08-T02-S02, #0474). When `AGENTSPACE_NESTED` is set, the state read in step 1 was
   `running`, and the instance's ID is exactly the one `AGENTSPACE_READY_INSTANCE` holds, the step
   MUST make no launch-time read and no wait, and goes to step 4. **For any other instance, and for
   any other state, the variable MUST change nothing**: the gate's questions, the launch-time read,
   the wait and every line are those of a command that was told nothing.
   - **Who gives it.** `up`, `sync`, `bootstrap` and `provision` MUST each note the instance once
     their own start and wait has succeeded, a quick start's included, and give it to every program
     they start from then on.
   - **When it is forgotten.** The command MUST forget it before its next start and wait, so that a
     step that fails leaves none; as each host's part of `sync -All` begins; before it asks EC2 to
     stop a host; and as soon as the ssh of `sync`'s staged install has returned, before its exit
     code is looked at, since the install starts this boot's patch run when its marker is missing,
     and that run may reboot the host. A failed install MUST leave it forgotten too: starting the
     patch run is the install's last step, so an ssh cut off after it reads as a failure.
   - **When it is given again.** `sync` MUST note it again once [the patch wait](#the-patch-wait) has
     ended, `patched` or `failed`. So the read-back of the install's warnings, which comes between
     the two, waits as it always did.
3. **Waits**, for at most 15 minutes from the start of the wait, checking every 5 seconds:
   - **Is Session Manager's agent `Online`?** If not, the message is `Waiting for Session
     Manager...`.
   - **If it is, asks the host whether its patch run has finished**
     ([What up waits for](#what-up-waits-for)). An answer other than `pending` ends the wait,
     `failed` included, with no message of its own ([What up waits for](#what-up-waits-for) says
     why). A `pending` answer gives the message `Patching Ubuntu (dist-upgrade, reboot if the
     kernel changed)...`, which is a Linux host's wording.
   - **A message is printed only when it differs from the last one printed**, so a long wait shows
     each phase once.
   - **At the deadline** it fails with `agentspace: <id> was not ready within 15 minutes; check:
     ssh <alias> journalctl -u agentspace-patch`, `<alias>` being the host's operator alias (D128).
     It is `agentspace-host.<project>`
     (architect, 2026-11-20, for v0.07-T01), or `agentspace-host.<project>.<os>-<arch>` off
     `linux/arm64` (D91).
4. **Prints `Ready: <id>`.**

**Run by the ProxyCommand, these steps print the caller's lines in place of every message above**
([What a caller sees](#what-a-caller-sees-d1-card-0087)), and its gate's refusal ends them before
step 1's start, with the refusal's own line.

**`up` MUST NOT print `Ready` before the host's patch run has finished**, because the host MUST be
fully patched at every start before it is used ([What up waits for](#what-up-waits-for)), within
five exceptions: a host running for 20 minutes is not asked, a nested `up` does not ask the instance
that the command it belongs to has already waited for (step 2), an answer of `unknown` counts as
finished, so does an empty or unexpected answer from a failed check
([What up waits for](#what-up-waits-for); [Q6](#open-questions)), and so does `failed`, a patch
run that ended this boot without the marker (P21; architect, 2026-11-21, for v0.08-T01, pin
P24). This is the one
statement of them. **`sync`'s patch wait has none of them** ([The patch wait](#the-patch-wait)), so a host that
`sync` has finished with has had this boot's patch run, finished or failed and reported, whatever
its launch time (D61's change, #0163).

## The ProxyCommand

**The ProxyCommand is what makes `ssh <lease alias>`, `ssh agentspace-project.<project>` and
`ssh agentspace-host.<project>` start a host and reach it with no inbound port.** ssh runs it in
place of a TCP connection, and talks SSH over its stdin and stdout. D9 makes this path the EC2
driver's. **Which host it reaches is decided by its argument**, as [From the
ProxyCommand](#from-the-proxycommand) says (D49, D128): no argument is refused, a host alias
reaches its host, and a lease alias its lease's `ready` host, or none. **Whether it starts that
host is decided by the leases** (D171 G1; E1.08-T01-S01): a stopped host is started only for a live
lease, whichever alias the connection came through, as [A host starts only for a live
lease](#a-host-starts-only-for-a-live-lease) says, and a running host is reached as it always was.

**This page owns the ProxyCommand's host lookup, and from v0.12 it is by the lease record's
project and platform** (D91; architect, 2026-11-26, for v0.12-T01, pin P8): a lease alias
reaches the host whose record's `project` is the lease record's `project` and whose platform is
the lease record's normalized `platform`, when that host is `ready`; and a `ready` lease whose
host is not `ready` is refused on every platform, with exit 1 and no tunnel, as #0229's refusal is
(architect, 2026-11-26, for v0.12-T01, pin P13; D128). A host alias is `agentspace-host.<host name>`, so it names its project and, off
`linux/arm64`, its platform, `agentspace-host.<project>.<os>-<arch>` (architect, 2026-11-26, for
v0.12-T01, pin P12). [From the
ProxyCommand](#from-the-proxycommand), step 2 for a host alias and step 3 for a lease alias, gives
the whole rule, and [driver.md, How it is reached](driver.md#how-it-is-reached) cites it here.

**How ssh runs it.** The `ProxyCommand` line of an alias that reaches a host is the line
[state.md, The alias file](state.md#the-alias-file) gives: the ProxyCommand program's full path,
through `cmd.exe` when the program is a `.cmd` or `.bat` file, then the alias. Which program that
is, and where it lives, is [Programs and install layout](#programs-and-install-layout)'s. A
lease alias, or a host's operator alias, passes its own name, written out literally, never as
ssh's `%n` token. The Claude desktop app runs the same line through its own proxy program.

**Its arguments are the ones the program receives.** A ProxyCommand program that is a `.cmd` or
`.bat` file receives them as `cmd.exe` splits a batch file's parameters: outside double quotes,
`;`, `,`, `=`, a space and a tab each separate two arguments, so `a;b` arrives as two. A native
program receives them as the C runtime splits its command line, so `a;b` arrives as one (B-28).
Either way an alias that holds such a character fails before any tunnel, with exit 1 and nothing
on stdout: as a second argument in step 1, or at the alias check in step 3. Every alias the lease
CLI writes holds none ([state.md, The alias file](state.md#the-alias-file)).

**What it does, in order:**
1. **Refuses a second argument** before anything starts: it prints `agentspace: <program>
   takes at most one argument, the SSH host alias.` to stderr and exits 1, where `<program>` is the
   ProxyCommand program's file name, `agentspace-ssh-proxy.exe`
   ([The programs](#the-programs); the prototype prints `ssh-proxy.cmd`). An empty first argument
   (`""`) is an argument, and reaches step 3.
2. **Puts the Session Manager plugin's folder and the AWS CLI's folder first on `PATH`**, in that
   order: `C:\Program Files\Amazon\SessionManagerPlugin\bin;C:\Program Files\Amazon\AWSCLIV2;`
   then `PATH` as it was (architect, 2026-11-19, for v0.06, gap FB-10). A check MAY still accept
   either order, since no program it runs can tell them apart.
3. **Runs `up`'s steps in caller mode** ([What a caller sees](#what-a-caller-sees-d1-card-0087)),
   with `-Alias <alias>` when it was given an alias, and with anything they write to stdout sent to
   stderr. They check the alias exactly ([Command line](#command-line)), so a bad one fails there
   before any ssh or tunnel, with the `-Alias` message, and before the lease state file or the
   host registry is read. **Then they find the host from the alias** ([From the
   ProxyCommand](#from-the-proxycommand)), and act on that host: its instance ID, its start and
   wait, and its push stamp (D49, D50). **From v0.11 a lease alias whose lease is not `ready` is
   refused there, and so is an argument of lease alias form while the lease state file cannot be
   read or is not valid**, before the host registry is read and before anything is started
   ([A lease that is not ready (#0229)](#a-lease-that-is-not-ready-0229); architect, 2026-11-25,
   for v0.11-T01, pin P21). **From v1.08 their start-and-wait step asks the ProxyCommand's gate**
   before each `ec2 start-instances` and before the wait for a `stopping` host, and a refusal fails
   them with its own line, so no instance is started for a connection with no live lease behind it
   ([A host starts only for a live lease](#a-host-starts-only-for-a-live-lease); E1.08-T01-S01).
4. **If they failed, exits 1**, starting no tunnel.
5. **Takes that host's instance ID from its record in the host registry**
   ([The host registry, as the operator uses it](#the-host-registry-as-the-operator-uses-it)),
   which step 3 has just made sure holds one; **when the record holds none because step 3's write
   of it failed, it uses the ID step 3 read from the stack** ([state.md, The
   instance ID](state.md#the-instance-id): a failed write never fails the connection; architect,
   2026-11-21, for v0.07-T03, on #0153's review). A registry that cannot be read here, or a host
   with no ID from either, fails with the caller's failure message, exit 1, and starts no tunnel.
6. **Runs the tunnel**, with the ProxyCommand's own stdin and stdout, `<region>` being the host's
   region, its record's (D183 R2):

   ```
   "C:\Program Files\Amazon\AWSCLIV2\aws.exe" ssm start-session --region <region> --target <id> --document-name AWS-StartSSHSession --parameters portNumber=22
   ```

   and exits with the tunnel's exit code. When `AGENTSPACE_AWS_CMD` is set, the program it names is
   run in place of `aws.exe` ([The test seam](#the-test-seam)). **The tunnel's AWS CLI is that
   fixed path alone: unlike every other AWS call, it does not fall back to `aws` on `PATH`**
   (B-33), as in the prototype. When the file is missing, the ProxyCommand fails with the caller's
   failure message and exit 1; the prototype prints its shell's own error, which names the path,
   and exits with that shell's code. The tunnel's stderr is the caller's only as
   [What a caller sees](#what-a-caller-sees-d1-card-0087) allows.

**Exit codes:** 1 for a second argument, a failure of step 3 or 5, step 3's refusal of a lease that
is not `ready` or of a lease-form argument while the lease records cannot be read, step 3's
refusal to start a host, from v1.08 ([A host starts only for a live lease](#a-host-starts-only-for-a-live-lease)),
or a tunnel that cannot be started; otherwise the tunnel's. ssh ends the
ProxyCommand when the connection closes, so a caller of ssh rarely sees it: ssh exits 255 with
`Connection closed by UNKNOWN port 65535` when the ProxyCommand fails before the tunnel.

**Why every message goes to stderr.** The ProxyCommand's stdout is the SSH connection: ssh reads
every byte of it as the server's side of the protocol. A single byte of a message there corrupts
the connection, so **nothing but the tunnel MUST write to the ProxyCommand's stdout**. stderr goes
to ssh's stderr, which a person at a terminal sees. The Claude desktop app's Test connection does
not show it, so a push from the app MUST be confirmed on the host or by the stamp, never from the
app's output.

**What it MUST NOT do:**
- **Name the backend to the caller** (D1; [What a caller sees](#what-a-caller-sees-d1-card-0087)).
- **Read its stdin before the tunnel starts.** Those bytes are the SSH client's, for the server.
- **Leave the console broken.** When the ProxyCommand's stderr is a Windows console, the
  console's output mode MUST, when the ProxyCommand's own work ends and before the tunnel starts,
  have processed output (`ENABLE_PROCESSED_OUTPUT`) and wrap at end of line
  (`ENABLE_WRAP_AT_EOL_OUTPUT`) on, and `DISABLE_NEWLINE_AUTO_RETURN` off. ssh saves that mode
  and builds the session's raw mode on it, so otherwise the whole session prints line breaks as
  glyphs and ignores `clear` and `reset`. Source: Windows PowerShell 5.1, started with stdin a
  pipe and stderr the console, turns those bits off as it starts, and the prototype turns them
  back on as it starts, before each message and as it ends. Whether the rewrite's runtime needs
  the repair is [Q17](#open-questions).
- **Start the tunnel for an instance other than the one its host's record holds**, the host step 3
  found and made ready.
- **Start the tunnel, or start or wait for a host, for a lease alias whose lease is not `ready`, or
  for an argument of lease alias form while the lease state file cannot be read or is not valid**
  (from v0.11; [A lease that is not ready (#0229)](#a-lease-that-is-not-ready-0229); architect,
  2026-11-25, for v0.11-T01, pin P21).
- **Start a host, or wait for a `stopping` host to stop, when [its start
  gate](#a-host-starts-only-for-a-live-lease) refuses** (from v1.08; D171 G1, G2): no live lease
  of the host's project and platform, a lease state file that cannot be read or is not valid, or
  `AGENTSPACE_NO_START` set and not empty. A refusal starts no tunnel.
- **Write the lease state file, or take its lock** (D49). It reads the file as the keeper does.

**The threat model.** The alias argument comes from a ProxyCommand line the lease CLI wrote
([lease-api.md](lease-api.md#fields): `ssh.host_alias`;
[state.md, The alias file](state.md#the-alias-file)), or the operator wrote for a host
([How the operator reaches a host](#how-the-operator-reaches-a-host)), and the user's own entry
passes none. Whoever can write a ProxyCommand line already runs commands, since the whole line is
run as a command (and parsed by `cmd.exe` when it starts with it) before the proxy sees its
argument, so the proxy does not defend against a hostile line. **`up`'s exact check
([Command line](#command-line)) MUST be the gate before any ssh**, and before any file is read
for the alias. **The lease state file and the host registry are new inputs from v0.07**, and both
are the user's own laptop state, which only agentspace writes: whoever can change them can already
change an alias file. The most a changed file can do is send a connection to another of the user's
own hosts, and every lease alias checks its host's key strictly, so ssh then refuses it (P7), or,
from v0.11, refuse a connection by recording its lease as not `ready`, or by making the lease state
file unreadable or not valid; **and from v1.08 it can keep a stopped host from being started, by
removing the lease that would allow it, or have one started, by adding a lease**, which the
user's own `agentspace-operator up -Host` can do with no lease at all. A
project read from either file reaches a path (`hosts\<project>\`) only after it matches the
normalized project form, which the files' schemas also require, and from v0.12 a platform reaches
one (`hosts\<project>.<os>-<arch>\`) only after it is one of the supported platforms, whose name
parts hold no `.`, `\` or `/` ([A host's platform and its names](#a-hosts-platform-and-its-names)).

### A lease that is not ready (#0229)

**From v0.11 the ProxyCommand MUST refuse a lease alias whose lease's record exists and is not
`ready`**: a lease that is `released`, `expired`, `unsatisfiable` or `pending`, decided from the
lease state file as [From the ProxyCommand](#from-the-proxycommand), step 3, says (#0229; D59, as
changed for v0.10-T03; D49, as changed for v0.11-T01; D89; architect, 2026-11-25, for v0.11-T01,
pins P21 and P22). **It MUST also refuse an argument of lease alias form while the lease state
file exists and cannot be read, or is not valid** (pin P21), since it cannot then tell whether that
alias's lease is `ready`. #0229 is carried in here as a requirement. **From v0.12 it MUST also
refuse a `ready` lease on a platform other than `linux/arm64` whose project has no `ready` host
record on that platform** ([From the ProxyCommand](#from-the-proxycommand), step 3; architect,
2026-11-26, for v0.12-T01, pin P13), by this section's rules, with the three exceptions marked
below.

**Why.** A release is meant to end a lease's access from the laptop (D59, #0064), and deleting the
alias file does not stop every client from coming back. The Claude desktop app's ssh runs its own
`claude-ssh-proxy.exe`, which keeps the alias's ProxyCommand line in its own `proxy-command.txt`,
so it can start `agentspace-ssh-proxy.exe <alias>` after a release has deleted the alias file
([driver.md, Release a lease](driver.md#release-a-lease)). Before v0.11 such an alias matched no
record, since a released record carries no `ssh`, and fell to the original host; for a lease on the
original host, the session then logged in again on a certificate that stays valid until it expires
(D10), up to the lease's TTL. **D59's "once the alias is gone no client can connect through it
again" was withdrawn for that reason**, and this refusal is what closes the gap from the laptop's side.

**What the ProxyCommand does when it refuses:**
- **It exits 1, with nothing on stdout and no tunnel**, and prints the refusal's one line to
  stderr, the last line it prints.
- **It refuses before it reads the host registry, starts any program, makes any AWS call, starts
  or waits for a host, pushes the token, or writes any file.** So no instance ID is cached, no
  push stamp changes, and no host is started for a lease that cannot use it. **The exception is
  v0.12's refusal of a `ready` lease off `linux/arm64` with no `ready` host on its platform**
  (pin P13): it reads the host registry, since the registry is what shows that no `ready` host
  exists there, and refuses before everything else this bullet lists.
- **`AGENTSPACE_DIAGNOSTIC` adds no line to the refusal of a lease whose record was read**: that
  refusal reached no backend, so there is no backend detail to add. **To the refusal of a lease-form
  argument while the lease state file cannot be read or is not valid, it adds the line naming the
  file and the problem** that v0.07's rule prints, before the refusal's line, which stays the last
  ([From the ProxyCommand](#from-the-proxycommand), step 3).

**The refusal's line.** It MUST be one line on stderr that starts `agentspace: ` and says that no
connection was opened. For a lease whose record was read, it names the lease's state by its name
in [lease-api.md, States](lease-api.md#states); for a lease-form argument while the lease state file
cannot be read or is not valid, it says that the lease records could not be read (pin P21). **The
exception is v0.12's refusal of a `ready` lease off `linux/arm64`** (pin P13): its lease is
`ready`, so its line names no state, and says instead that the lease's platform has no ready host.
**It
MUST NOT hold the lease ID beyond the 8 hex digits the alias already carries, a file's path, or a
host's name, an instance, volume or host ID, a region, a machine type, or any other
backend text** ([What a caller sees](#what-a-caller-sees-d1-card-0087)). `<alias>` is the
ProxyCommand's argument, as given. The lease states are the lease contract's words, never a cloud
instance's state, so `pending` here is not backend text. **Its wording SHOULD be:**

| The alias's lease | The line |
|---|---|
| `released` | `agentspace: The lease for <alias> has been released; no connection was opened. Create a new lease.` |
| `expired` | `agentspace: The lease for <alias> has expired; no connection was opened. Create a new lease.` |
| `unsatisfiable` | `agentspace: The lease for <alias> is unsatisfiable; no connection was opened. Create a new lease.` |
| `pending` | `agentspace: The lease for <alias> is pending, not yet ready; no connection was opened. Connect once 'agentspace lease get' answers ready.` |
| None read: the lease state file cannot be read, or is not valid, and `<alias>` is of lease alias form (pin P21) | `agentspace: The lease records could not be read; no connection was opened for <alias>. Run 'agentspace lease list' to see the error.` |
| `ready`, on a platform other than `linux/arm64`, and its project has no record on that platform, or one that is not `ready` (from v0.12; pin P13) | `agentspace: The lease for <alias> has no ready host on its platform; no connection was opened.` (architect, 2026-11-26, for v0.12-T01, pin P56) |
| `ready`, and its host's record names a platform agentspace does not support, which only a person's edit of `hosts.json` can make (from v0.12; architect, 2026-11-26, for v0.12-T03, pin P10). Its caller sees the could-not-reach line, and this line goes to the diagnostic alone | `agentspace: The host registry's record for <project> names a platform agentspace does not support.`, `<project>` the bare project, since such a platform builds no host name (architect, 2026-11-26, for v0.12-T03, from #193) |

**What it does not change:**
- **An alias that is no record's alias, a missing lease state file, and a lease state file that
  cannot be read or is not valid, are refused by [From the ProxyCommand](#from-the-proxycommand),
  step 3's own rules** (D128), not by this section's table.
- **A person's `up -Alias <alias>` is unchanged.** It never reads the lease state file
  ([From the command line](#from-the-command-line)), so the refusal is the ProxyCommand's alone.
- **A lease alias whose lease is `ready` is still refused later, at the start, once the lease has
  ended** (from v1.08): the ProxyCommand's start gate reads the lease state file again right before
  it starts the host and, for a host that is `stopping`, before it waits, and its own refusals
  have their own lines ([A host starts only for a live lease](#a-host-starts-only-for-a-live-lease)).
- **A `ready` lease's alias connects exactly as it did before v0.11**, to the same host. **The
  exception is v0.12's refusal** (pin P13): a `ready` lease on a platform other than `linux/arm64`
  whose project has no `ready` record on that platform is refused. Before
  v0.12 no lease was `ready` on another platform, so no lease that connected before v0.12 is refused
  by it.

**How it meets the lease CLI's writers** (each writes the lease state file under the lease state
lock and replaces it in one rename, and the ProxyCommand reads it whole, without the lock, retrying
only a read refused on a sharing violation, within pin P23's 3 attempts and 1 second, as
[From the ProxyCommand](#from-the-proxycommand), step 3, says):
- **`release`** writes the record `released` before its release step ends the alias's clients and
  deletes the alias file ([driver.md, The order of a release](driver.md#the-order-of-a-release)).
  So a ProxyCommand that reads the file after that write is refused, and one that read it before
  is already a client of the alias, with the alias on its command line, which the release's walks
  end. **So a release followed by a ProxyCommand started for its alias opens no tunnel.**
- **A provisioning run's `place_pending`** writes a placed lease's alias file before the one write
  that makes its record `ready` ([state.md, The lease state file](state.md#the-lease-state-file)).
  A ProxyCommand started through the alias between the two is refused as `pending`. A caller
  waits for `ready` before it connects ([lease-api.md, States](lease-api.md#states)).
- **`create`** writes a `ready` lease's alias file before its record. A ProxyCommand started
  through the alias between the two finds no record that is the alias's, and is refused as no
  lease's alias (D128).
- **`renew`** changes a `ready` record's `expires_at` only. A ProxyCommand reads the old record or
  the new one, never part of either, and an expired lease cannot be renewed
  ([lease-api.md, States](lease-api.md#states)).

**Shown by** `conformance/operator/test-unmet-proxy-not-ready.ps1` (D89), as
[Which checks show it](#which-checks-show-it) gives it: each state refused, a lease-form argument
refused while the lease state file cannot be read or is not valid, a `ready` lease's alias still
connecting, and a release followed by a ProxyCommand started for its alias opening no tunnel.

### A host starts only for a live lease

**From v1.08 the ProxyCommand MUST start a stopped host only for a live lease**, through whichever
alias the connection came (D171 G1; D172 K1 to K5; E1.08-T01-S01, #0468). A lease means a running
host (D153), and a host whose last lease was released stays stopped. Before v1.08 a host alias,
`agentspace-host.<host name>`, started its host whatever the leases said, and a connection already
past its lease check, which found its host `stopping` because the last release had just stopped it,
waited for it to stop and started it again (#0439, #0467). A host that is `running` or `pending` is
reached as it always was, whatever the leases say, and the gate reads no lease for it.

**The start-and-wait step asks the gate twice** ([Starting a host and waiting for
it](#starting-a-host-and-waiting-for-it)): right before each `ec2 start-instances`, and for a
`stopping` host once more before the wait for `stopped`, so that a refusal does not wait first. A
release that ends while the wait runs is therefore found by the second question. **Each question is
answered afresh, in this order, for every kind of alias:**
1. **`AGENTSPACE_NO_START` set and not empty: refused**, whatever else is set. It is read as
   `AGENTSPACE_NESTED` is: unset and empty are the same, and any other value is set.
2. **`AGENTSPACE_NESTED` set and not empty: allowed**, and no lease is read. A nested connection
   belongs to an operator command or a provisioning run that asked for the host.
3. **The lease state file is read again**, whole, without its lock, with the retries that [From the
   ProxyCommand](#from-the-proxycommand), step 3, gives (3 attempts within 1 second, on a sharing
   violation alone). **The read MUST NOT be taken from the connection's earlier read**, since a
   release can have ended in between. **A file that exists and cannot be read, or is not valid, is
   refused**, with the line of lease records that could not be read, the host alias in it.
4. **A record whose `project` and `platform` are the host's, and which is live: allowed.** None, or
   no file: refused.

**What is live** is [state.md's live lease](state.md#live-leases-and-the-lease-horizon): a record
stored `pending`, or stored `ready` while the reading's time is before its `expires_at`, to the
second, the reading's time taken once, after the file was read (D172 K2). `pending` counts, since a
`pending` lease is a lease the host is being made for, and a `released`, `expired` or `unsatisfiable`
one does not. The function is the one the last release's stop and the guard decide by, so a start
and a stop never disagree. **A lease of the same project
on another platform does not count, and neither does one of another project** (D91): the records are
compared with the host's by exact string, as [state.md](state.md#live-leases-and-the-lease-horizon)
compares a host's leases.

**The refusals' lines.** Each is one line on stderr, the last the ProxyCommand prints, with exit 1,
nothing on stdout and no tunnel, and each is **the same for a caller and for a person**: it is
not turned into [the "Could not reach the host" line](#what-a-caller-sees-d1-card-0087), since it
names no backend:

| The refusal | The line |
|---|---|
| No live lease of the host's project and platform, or no lease state file | `agentspace: No lease is live for this host; it was not started, and no connection was opened. Create a new lease.` |
| `AGENTSPACE_NO_START` set and not empty | `agentspace: The host is not running, and this connection may not start it; no connection was opened.` |
| The lease state file exists and cannot be read, or is not valid | `agentspace: The lease records could not be read; no connection was opened for <alias>. Run 'agentspace lease list' to see the error.`, `<alias>` the argument as given, a host alias included |

- **`AGENTSPACE_DIAGNOSTIC` adds no line to the first two**, which reached no backend. **To the third
  it adds the line naming the file and the problem**, before the refusal's line, which stays the last
  ([From the ProxyCommand](#from-the-proxycommand), step 3).
- **A refusal starts no tunnel, writes no file and takes no lock.** For a `stopping` host refused
  before the wait it makes no `ec2 wait` call either, and it makes no Session Manager call.
- **Which host a connection reached is not changed**: a host alias still names its host's own record
  ([From the ProxyCommand](#from-the-proxycommand), step 2), and a lease alias its lease's.

**The keeper's read and the token push never start a host** (D171 G2; D172 K3). The keeper's proof
check reads a running host over ssh through its host alias ([keeper.md, A host's proof of
life](keeper.md#a-hosts-proof-of-life)), and the keeper sets `AGENTSPACE_NO_START=1` for that ssh
(D171 G2; D172 K3; a change of the keeper's own story, E1.08-T01-S03, not of this one), so that a
host the last release has just stopped is not started by a read. **The ProxyCommand's own token push
sets it to `1` for its ssh as well** ([What the laptop sends](#what-the-laptop-sends), step 2): that
push is nested, so a release during it would otherwise start the host again, as the gate lets a
nested connection through. A person's `up` and `sync` pushes set nothing, since a person asked for
the host. A host that is `running` is still reached with the variable set, which is what the proof
read needs.

**What is left** (D172 K5): a release that ends between the gate's read and `ec2 start-instances`
can still leave a started host, for the length of that one AWS call. The guard stops it
([guard](#guard)). A nested connection of an operator command or a provisioning run is let through,
so one that finds its host stopped by a release that ended while the command ran starts it again,
and the guard stops that host too. **A person starts a host that no lease holds with
`agentspace-operator up -Host <project>`**, whose gate always allows; a connection that is not nested
never does.

**Shown by** `conformance/operator/test-proxy-start-needs-lease.ps1`, as [Which checks show
it](#which-checks-show-it) gives it: a stopped host with no live lease, with the leases of another
platform or project, and with only released and expired leases, refused with no start and no wait;
a lease released during the wait; a `pending` lease; a lease state file that is not valid;
`AGENTSPACE_NO_START` alone and beside `AGENTSPACE_NESTED`; the push's ssh carrying
`AGENTSPACE_NO_START=1`; and the controls that a running host and a live `ready` lease are reached
as before.

### What a caller sees (D1, card #0087)

**Card #0087 (D1 at connect time) is carried in here as a requirement.** What the ProxyCommand
writes to stderr reaches the caller's ssh client, and so the caller, whose lease MUST NOT reveal its
backend ([D1](decisions.md#d1-clients-never-know-the-backend)). The operator's own commands are not
such a client (the intro of this page); this section binds
the ProxyCommand alone, and everything it runs, its `up` steps, their token push and the tunnel
included. That includes the nested ProxyCommand of every ssh and scp the operator starts
([Every ssh runs the ProxyCommand](#every-ssh-runs-the-proxycommand)), so a person's `sync` shows
the caller's lines for each one.

**Caller mode.** The ProxyCommand runs `up`'s steps ([up](#up)) in caller mode: the same steps,
the same exit codes and the same rules, with every message replaced as the two tables below say.
- **How the ProxyCommand puts its `up` into caller mode is the rewrite's own, and not part of the
  contract.** It MAY run `up`'s steps in its own process, or start `up` with a private parameter or
  environment variable. Whatever it uses MUST NOT appear in any help text, and MUST NOT change what
  a person's `operator up`, started by a person, prints.
- **A check reaches caller mode only through the ProxyCommand**, as
  `conformance/operator/test-unmet-proxy-connect-time.ps1` does.
- Note on where this came from: the prototype has no caller mode. Its ProxyCommand runs the same
  `up` a person does, which prints a person's lines, `Ready: <id>` included, nested or not.

**The caller's progress lines**, each printed to stderr at most once per run of the ProxyCommand,
in this order, and only when the person's line it replaces would have printed; the push's ssh's
stderr, the row after the push's `Sending` line, is passed on line by line as its row says:

| A person's `up` prints | The ProxyCommand prints instead |
|---|---|
| `Starting <id>...`, or `Waiting for <id> to finish stopping...` then `Starting <id>...` | `Starting the host...` |
| `Waiting for Session Manager...` or `Patching Ubuntu (dist-upgrade, reboot if the kernel changed)...`, at the first of them | `Waiting for the host to be ready...` |
| `Ready: <id>` | `The host is ready.` |
| The push's `Sending the localswim Bot token to the instance...` | Nothing |
| The push's ssh's stderr: its nested ProxyCommand's lines, `The host is ready.` among them, and ssh's own messages | Every line as it arrives, but a line that is exactly `The host is ready.`, which is dropped; with `AGENTSPACE_DIAGNOSTIC` set, every line ([What the laptop sends](#what-the-laptop-sends), step 2; #0167, P14, architect, 2026-11-21, for v0.08-T01) |
| A push warning ([What the laptop checks](#what-the-laptop-checks), [What the laptop reads](#what-the-laptop-reads)) | The same warning, with `the instance` written `the host` and `The instance` written `The host`. A warning names no backend otherwise |

**The caller's failure messages.** Each is one line on stderr, the last the ProxyCommand prints
unless `AGENTSPACE_DIAGNOSTIC` adds detail after it, and the ProxyCommand then exits 1, starting no
tunnel:

| A person's `up` fails with | The ProxyCommand prints instead |
|---|---|
| #0034's sign-in message ([AWS failures](#aws-failures)) | The same message, exactly: the one exception (A-14; [Q29](#open-questions)) |
| A usage error or an `-Alias` refusal ([Command line](#command-line)) | The same message: none names the backend |
| `agentspace: A provisioning run or resize for '<project>' is under way; the host was not started.` ([up](#up), step 1a; from v1.2) | The same message, exactly: it names no backend |
| `agentspace: Instance <id> is <state>.` | `agentspace: The host is not available, and could not be started.` |
| `agentspace: <id> was not ready within 15 minutes; check: ...` | `agentspace: The host was not ready within 15 minutes; try again later.` |
| Nothing: a person's `up` starts the host whatever the leases say (from v1.08) | When the start gate refuses for want of a live lease: `agentspace: No lease is live for this host; it was not started, and no connection was opened. Create a new lease.`, exactly: it names no backend ([A host starts only for a live lease](#a-host-starts-only-for-a-live-lease)) |
| Nothing, as above | When it refuses because `AGENTSPACE_NO_START` is set: `agentspace: The host is not running, and this connection may not start it; no connection was opened.`, exactly |
| Any other failure: an AWS call's error text, a host registry that cannot be read or written, a host alias whose project has no record, a stack with no `InstanceId` output, a missing AWS CLI, and any failure this page gives no text for | `agentspace: Could not reach the host. Set AGENTSPACE_DIAGNOSTIC=1 and connect again to see why.` |

**The refusal of a lease that is not `ready`, and of a lease-form argument while the lease records
cannot be read, has no counterpart in a person's `up`**, which never
reads the lease state file. It prints its own line, which names no backend, as
[A lease that is not ready (#0229)](#a-lease-that-is-not-ready-0229) gives it, and is not the
"Could not reach the host" line. **From v1.08 the refusals of the start gate are the same**: each
prints its own line, which names no backend and is the same for a caller and a person, as [A host
starts only for a live lease](#a-host-starts-only-for-a-live-lease) gives them, and none is the
"Could not reach the host" line. The refusal for records that cannot be read is #0229's line, with the
host alias in it.

**The tunnel.** Its stdout is the connection. **Its stderr MUST be withheld from the caller unless
`AGENTSPACE_DIAGNOSTIC` is set**, since what the AWS CLI and Session Manager's plugin write there
is backend text. **A tunnel that exits non-zero** gets `agentspace: The connection to the host
failed. Set AGENTSPACE_DIAGNOSTIC=1 and connect again to see why.` on stderr, and the
ProxyCommand then exits with the tunnel's code. A tunnel that cannot be started at all gets the
"Could not reach the host" message, and exit 1.

- **Backend text is** an instance, volume or host ID; a region name; a machine type; a cloud
  instance's state name (`pending`, `running`, `stopping`, `stopped`, `shutting-down` or
  `terminated`) given as that state; the words EC2, AWS, SSM, Session Manager and CloudFormation;
  a host's stack's name, `agentspace-host-<project>`; the host's operating system or
  patch tool; and any text of the AWS CLI, of
  Session Manager's plugin or of a runtime's error record.
- **On success the ProxyCommand MUST NOT print backend text.** It prints the caller's progress
  lines above, the push's warnings in their caller form, and nothing else but what
  `AGENTSPACE_DIAGNOSTIC` allows, below, **with one exception: the push's ssh's stderr lines other
  than `The host is ready.` pass to its stderr**, such as ssh's own `Warning: Permanently added
  ...` line, as [What the laptop sends](#what-the-laptop-sends) says (P14, architect, 2026-11-21,
  for v0.08-T01). It prints nothing to stdout but the tunnel ([above](#the-proxycommand)).
- **On failure the ProxyCommand MUST print agentspace's own message and no backend text:** the
  caller's failure messages above, each one line that starts `agentspace: `
  ([Exit codes](#exit-codes)), and exits as [above](#the-proxycommand). **The one exception is
  #0034's sign-in message**, exactly as [AWS failures](#aws-failures) gives it, which names AWS. It
  stays in contract v0 (A-14), because v0's caller runs on the laptop (D8), where the person who
  can act on it, the laptop's owner, already knows the backend; whether a later caller sees it is
  [Q29](#open-questions).
- **The backend's detail MAY be printed only when the caller asks for it:** when the
  environment variable `AGENTSPACE_DIAGNOSTIC` is set to a non-empty value, read as the
  ProxyCommand starts, the ProxyCommand MAY print backend text to stderr, such as the failed
  call's error text after agentspace's own message, a person's progress lines, or the tunnel's
  stderr. Unset or empty, it MUST NOT. The variable
  changes nothing else: not the exit code, not stdout, not what a person's own `up` prints. It
  carries the same secrecy rule as everything else ([Secrecy](#secrecy)): detail MUST NOT include
  the token or any text of the credential file.
- **Source:** the prototype's `up` prints the instance ID, EC2 states and Session Manager and
  patch messages into the ProxyCommand's stderr, and on a failure the AWS CLI's text, inside a
  runtime's error record under Windows PowerShell 5.1, where #0034's sign-in message never prints;
  its tunnel's stderr reaches the caller as written
  ([Requirements the prototype does not meet
  yet](#requirements-the-prototype-does-not-meet-yet)).

## The token push

**The push puts the laptop's localswim service URL and its current Bot token on a host, where the
host's `localswim` wrapper reads them, and sets the host's time zone to the laptop's** (D9, D12,
D32). localswim makes a new token at every cold start, so the push runs on every connection and
sends only when something has changed. **From v1.10 it also puts the project's GitHub token on a
Linux host, when the laptop holds one** (D181 G5), where the host's `gh` and `git` wrappers use it
([A Linux host's files](#a-linux-hosts-files)); a Windows host is never sent it (D181 G9).

### When it runs

- **`up` pushes over its `-Alias`** (default the host's own alias,
  `agentspace-host.<project>`, or `agentspace-host.<project>.<os>-<arch>` for a host
  not on `linux/arm64`), after it prints `Ready: <id>` (`The
  host is ready.` in caller mode, [What a caller sees](#what-a-caller-sees-d1-card-0087)), unless
  it is a nested `up` ([Every ssh runs the ProxyCommand](#every-ssh-runs-the-proxycommand)). It
  sends only when the push is due ([The stamp](#the-stamp)).
- **`sync` pushes over its host's alias, forced**, as its last step:
  always, whatever the stamp says. `AGENTSPACE_NESTED` does not stop it.
- **Each push goes to one host, and reads and writes that host's own stamp** (D50): the host its
  `up` or `sync` acts on, which in the ProxyCommand is the host its alias reaches ([From the
  ProxyCommand](#from-the-proxycommand)). So a connection to one host never pushes because of
  another's stamp, and each host is pushed once per change. **The time zone goes with it to each
  host** (D50, D32).
- **`up` over a lease alias pushes with the lease's own key and certificate**, which that alias's
  entry in the SSH client configuration supplies. The push passes no identity option of its own
  (D9, card #0057).
- **Two `up`s at the same time may both push.** Each writes the same token, so nothing breaks, but
  each push is a login. Nothing serializes them ([Q20](#open-questions)).

### What the laptop reads

**Every time it considers a push, due or not, the laptop reads these, in this order**, because the
stamp covers the token and so cannot be computed without it:

1. **localswim's service receipt**, and from it the service's base URL and the folder of its
   credentials ([The receipt](#the-receipt)).
2. **The Bot credential, `bot.json` in that folder, and from it the Bot token**
   ([The Bot credential](#the-bot-credential)).
3. **For a `linux/*` host alone, the project's GitHub token**, once the first two were read and
   accepted ([The project's GitHub token](#the-projects-github-token)).
4. **The laptop's time zone**, as an IANA name ([The time zone](#the-time-zone)).

**Both files are localswim's, and agentspace never writes, moves or deletes them**
([docs/state.md](state.md#files-agentspace-reads-and-never-writes), which owns that rule).

**Their formats are localswim's, and this page MUST NOT restate them, but as the checks the push
makes in its own code, which follow.** localswim specifies both
in its repository (`localswim/localswim`, the sibling checkout `C:\Projects\localswim`), as of
commit `8d9d583` on its `main` (localswim PR #13, merged 2026-11-20):
- **`docs/windows-operations.md`, section "The service receipt and credential files"**, with its
  subsections "The receipt", "The credential folder" and "The credential files". It states those
  formats as an interface that a program running as the same Windows user MAY rely on, and names
  agentspace's operator as one of its readers.
- **`docs/schemas/service-receipt.schema.json`**, the receipt's JSON Schema (2020-12).
- **`docs/schemas/launch-credential.schema.json`**, the credential's JSON Schema (2020-12), for
  `human.json` and `bot.json` alike.

**What this page states is agentspace's own behavior:** which members the push uses, every check it
makes beyond localswim's schemas, and what each failure does. **The push MUST NOT validate either
file through localswim's schemas.** Their anchored patterns end in a `(?![\s\S])` lookahead, which
Rust's `regex` crate does not support, so every rule the push relies on is checked in its own code,
as the two sections below state it. A rule here that localswim's section does not require, such as
the receipt's acceptance of UTF-16, is agentspace's own. The token's own secrecy rules are
[Secrecy](#secrecy)'s, and apply from the moment the token is decrypted.

**Both files MUST be read afresh each time a push is considered, and the operator MUST NOT keep
anything read from them for a later push.** localswim makes new tokens in a new credential folder
at every cold start (`docs/windows-operations.md`, "The credential folder"), so a folder or a token
remembered from an earlier read can be stale.

#### The receipt

- **It is the file `%LOCALAPPDATA%\localswim-v2\service.json`**, where `%LOCALAPPDATA%` is the
  value of the `LOCALAPPDATA` environment variable when the operator starts. localswim names this
  location (`docs/windows-operations.md`, "The receipt"), and its format is localswim's there and
  in `docs/schemas/service-receipt.schema.json` ([What the laptop reads](#what-the-laptop-reads)).
  The rules below are what the push itself checks, in its own code.
  - **The operator MUST NOT look for the receipt anywhere else.** In particular it never reads
    `runtime\service.json` in the localswim checkout, where the receipt lived until 2026-11-15, and
    which other readers of the receipt still try. So `LOCALAPPDATA` alone decides which receipt,
    and so which token, the push reads ([Secrecy](#secrecy)).
  - **`LOCALAPPDATA` unset, empty or only whitespace means there is no receipt**, and the push is
    skipped as when the receipt is missing. It MUST NOT fail any command.
  - **A relative value is resolved against the operator's working folder.**
  - **The path, and every path below, is taken literally:** no character in it is a wildcard or a
    pattern.
- **When nothing exists at that path, neither a file nor a folder, the push is skipped without a
  message**: localswim is not set up on this laptop ([Q19](#open-questions)). **Anything else that
  cannot be read as a file**, such as a folder at that path, a file the user may not read, or one
  another process holds without sharing read access, gives the "Could not read" warning below.
- **The push MUST NOT retry a read that failed**, though localswim's "The receipt" says a reader
  SHOULD retry a sharing violation after a short pause. This is agentspace's own rule: a push that
  could not read writes no stamp, so the next command that pushes tries again, and a retry would
  only lengthen the connection that is waiting on the push.
- **Its encoding is chosen by a byte order mark:** the bytes `EF BB BF` mean UTF-8, `FF FE`
  UTF-16LE and `FE FF` UTF-16BE, and the mark is not part of the text. **A file with no mark is
  read as UTF-8.** Bytes that are not valid in the encoding are refused, rather than replaced, since
  a replaced byte would change the URL or the path (D20).
- **Its text MUST be one JSON value (RFC 8259) that is an object.** Whitespace is accepted wherever
  JSON allows it (D20). An empty file, text that is not JSON, and any other JSON value, such as an
  array or a string, are refused. Text that is not JSON includes a trailing comma, a comment, a
  single-quoted string and an unquoted member name: D20's tolerance covers JSON's own forms, not
  other syntaxes.
- **agentspace uses two of its members, matched by name in any ASCII case** (D20), as the prototype
  matches them:

  | Member | JSON type | What it is | What the push does with it |
  |---|---|---|---|
  | `base` | String, in the form below | The service's base URL, such as `http://127.0.0.1:8811` | Sends its value, after JSON unescaping, as `LOCALSWIM_URL`, with nothing added or removed |
  | `credential_directory` | String, not empty | The folder that holds the service's launch credentials, `human.json` and `bot.json` | Reads `bot.json` in it ([The Bot credential](#the-bot-credential)) |

  - **Every other member is ignored**, whatever it holds, as localswim's section requires of a
    reader. The receipt carries others (`executable` and `data_directory`, and any localswim adds
    later), and agentspace relies on none of them.
  - **`base`, after JSON unescaping, MUST be exactly `http://127.0.0.1:PORT`**, where `PORT` is
    a port in decimal, 1 to 65535, with no leading zero, and nothing follows it, not even a
    trailing slash. That is the form localswim's section pins (`docs/windows-operations.md`, "The
    receipt"), and the push checks it in its own code, after the receipt's other checks, never
    through localswim's schema ([What the laptop reads](#what-the-laptop-reads); the architect's
    ruling for v0.07-T02, 2026-11-20). **A `base` in any other form is refused** with the "Could
    not read" warning below, and its value is never printed: `localhost`, `https`, a port of 0 or
    above 65535, a leading zero, a trailing slash, a path, a space and a `$` among them. This
    closes the URL's half of [Q9](#open-questions).
  - **The push does not check `credential_directory` against the schema's pattern**: it does not
    require an absolute path.
  - **Two names that differ only in ASCII case are the same member**, so `base` and `BASE` in one
    receipt are one member given twice.
- **Refused, with the "Could not read" warning:** `credential_directory` missing, not a string, or
  empty; `base` present but not a string (`null` included), or a string not in the form above,
  the empty string included; or either member given more than once, in any case, which could mean
  two different things (D20). A `base` that is missing is refused below, with the token's own
  checks.

#### The Bot credential

- **It is the file `bot.json` in the folder that `credential_directory` names**: that path, then a
  `\` unless it already ends in `\` or `/`, then `bot.json`. A `/` in the path is a separator, as
  `\` is. A relative path is resolved against the operator's working folder. The file's name is
  localswim's (`docs/windows-operations.md`, "The credential files"). agentspace relies only on the
  receipt's member and that name, never on the folder's own name or location, which localswim
  says are not part of its interface ("The credential folder"). **The push reads no other file in
  the folder**, `human.json` included.
- **A `bot.json` that is missing, is a folder, or cannot be read is refused.** **The push MUST NOT
  fall back to any other file or format**: the credential in localswim's earlier XML format, which
  localswim stopped writing with its PR #13, is never read.
- **Its format is localswim's** (`docs/windows-operations.md`, "The credential files", and
  `docs/schemas/launch-credential.schema.json`, at `8d9d583`; [What the laptop
  reads](#what-the-laptop-reads)): one JSON object with the members `format`, `format_version`,
  `role` and `token_dpapi_hex`. **The push uses one of them, `token_dpapi_hex`**, and checks the
  other three only to know that the file is the format it reads.
- **The push checks these rules in its own code, and refuses the file when any of them fails.**
  They are localswim's rules for a reader, among them the ones its schema cannot check, with every
  SHOULD there made a MUST here:
  1. **The bytes are UTF-8.** A UTF-8 byte order mark (`EF BB BF`) MUST be accepted, and is not
     part of the text, although localswim writes none. Bytes that are not valid UTF-8 are refused,
     rather than replaced, and so is a file in UTF-16, whatever its mark.
  2. **The text is one JSON value (RFC 8259) that is an object.** Whitespace is accepted wherever
     JSON allows it, and member order carries no meaning. An empty file, text that is not JSON, and
     any other JSON value, such as an array or a string, are refused.
  3. **It has exactly the four members above, each once, and no others.** Member names are compared
     exactly. A missing member is refused, and so is any other member. **A name given twice is
     refused**, and the push's reader MUST detect it itself, since a JSON parser that keeps the
     last value, as `serde_json` does, hides it; localswim's section asks this of a reader only
     when its parser reports duplicates. **A name that differs from another's only in ASCII case
     is refused**, such as `format` beside `Format`.
  4. **`format` is the JSON string `localswim-credential`**, compared exactly.
  5. **`format_version` is the JSON integer `1`**, written with no fraction or exponent. `1.0`,
     which localswim's schema accepts, `1e0`, the string `"1"`, `2` and every other value are
     refused, so a format localswim changes, which raises the version, is never read as this one.
  6. **`role` is the JSON string `bot`**, matching the file's name. `human` and every other value
     are refused.
  7. **`token_dpapi_hex` is a JSON string of an even number of hex digits, at least two**
     (`0-9`, `a-f`, `A-F`), with nothing around them. Each pair of digits, in order, is one byte,
     the first digit its high four bits. Text that is empty, of odd length, or holds whitespace or
     any other character is refused. **The push reads this member more tolerantly than localswim
     writes it, by the architect's ruling for v0.07-T02 (2026-11-20).** localswim's section and
     `docs/schemas/launch-credential.schema.json` are the writer's contract: lowercase hex, and a
     blob whose DPAPI header and flags field the schema's pattern pins. The push MUST accept hex
     digits in either case, and MUST NOT check the header or the flags in the hex: decrypting the
     blob, below, is the real check.
- **Those bytes are a DPAPI blob**, which localswim's section says is made in user scope with no
  optional entropy, and which begins `01 00 00 00` and then the DPAPI provider's GUID
  `D0 8C 9D DF 01 15 D1 11 8C 7A 00 C0 4F C2 97 EB`. The push does not check them; the call below
  refuses a blob whose first four bytes differ, and does not check the GUID. localswim's schema also pins the GUID and a flags field of 0 in its pattern, which the push
  does not apply ([What the laptop reads](#what-the-laptop-reads)): a blob made with entropy fails
  the call below, and a blob the call decrypts is accepted whatever its flags. **The reader
  decrypts it with the Win32 call `CryptUnprotectData` (`crypt32.dll`)**, run in the operator's own
  process, as the Windows user the operator runs as:

  | Argument | Value |
  |---|---|
  | `pDataIn` | The blob's bytes |
  | `ppszDataDescr` | `NULL`: the description is not wanted |
  | `pOptionalEntropy` | `NULL`: no entropy was used |
  | `pvReserved`, `pPromptStruct` | `NULL` |
  | `dwFlags` | `CRYPTPROTECT_UI_FORBIDDEN` (`0x1`), so it never shows a prompt |
  | `pDataOut` | Receives the plaintext, which the reader frees with `LocalFree` |

  The blob is protected in user scope, without `CRYPTPROTECT_LOCAL_MACHINE`, so only the same
  Windows user on the same computer can decrypt it. .NET's
  `ProtectedData.Unprotect(blob, null, DataProtectionScope.CurrentUser)` is the same call. **A
  call that fails is refused**: a blob written by another user or on another computer, a
  corrupted one, or a profile whose DPAPI keys are not available.
- **The plaintext is the token's text in UTF-16LE**, with no byte order mark and no terminating
  NUL, as localswim's section requires. A byte count that is odd is refused. Text that is not
  valid UTF-16 (an unpaired surrogate) is refused, since it has no UTF-8 form to send (D20). The
  token is that text, and the content carries it in UTF-8 (below).
- **The token MUST be exactly 43 characters, each from `A-Z`, `a-z`, `0-9`, `-` and `_`**, which
  the push checks after the plaintext's own rules above (the architect's ruling for v0.07-T02,
  2026-11-20). localswim's section makes each token 32 random bytes in unpadded base64url, which
  is 43 such characters, and requires a reader to check the decrypted plaintext itself
  (`docs/windows-operations.md`, "The credential files"). **A token of any other length, or with
  any other character, is refused** with the "Could not read" warning below, and its value is
  never printed: a byte order mark, a terminator, padding (`=`), `+`, `/`, whitespace and every
  character outside ASCII among them. This closes the token's half of [Q9](#open-questions),
  since no such token holds a character a Linux host's wrapper reads as shell syntax ([A Linux host's files](#a-linux-hosts-files)).
- **A test writes a credential for itself the same way in reverse** ([The test seam](#the-test-seam)):
  `CryptProtectData` on the dummy token's UTF-16LE bytes, with no entropy and
  `CRYPTPROTECT_UI_FORBIDDEN`, as the user that runs the operator; the blob in lowercase hex as
  `token_dpapi_hex`, beside the other three members as rules 4 to 6 give them, in a `bot.json` in
  UTF-8. PowerShell's `ConvertFrom-SecureString` of a `SecureString` holding the dummy token, given
  no key, writes the same hex. A test that checks only a refusal MAY instead use localswim's
  example value, a DPAPI header followed by bytes of value zero, which `CryptUnprotectData`
  refuses. Its token is a dummy, as [Secrecy](#secrecy) requires of a check that stands in for
  `ssh`, and a dummy that the push is meant to read MUST be made up in the token's form above, 43
  base64url characters, or the push refuses it.

Note on where this came from: until E0.07-T02-S05 (#0162, D55) the push read localswim's earlier
credential file, a PowerShell XML serialization, and this section specified that file to the byte,
from what the prototype's cmdlets accepted and refused on throwaway files. localswim's PR #13
(`8d9d583`) replaced it with `bot.json` and specified the format itself, so this section now cites
localswim and states only agentspace's own checks. `token_dpapi_hex` holds the same hex the earlier
file held, so the DPAPI call and the plaintext's encoding rules are unchanged; the same story added
the token's own check, 43 base64url characters. The receipt's rules still match
what the prototype's cmdlets did, except where
[Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)
lists a difference.

**The push MUST warn `agentspace: Could not read the localswim Bot token; the board will not work
on the box this session.`, and send nothing, when any of these holds:**
- The receipt exists and cannot be read, or is refused by [The receipt](#the-receipt)'s rules.
- `bot.json` cannot be read, or is refused by [The Bot credential](#the-bot-credential)'s rules, a
  failed decryption included.
- The base URL or the token is missing or empty.
- The base URL or the token holds a CR, an LF or a NUL. Any of them would break the content's
  two-line framing, or make the host install a value other than the one sent.

The warning MUST NOT include the failure's own text, which could carry part of the credential, nor
any value read from the receipt or the credential.
Because the token is read before the push is known to be due, a laptop whose credential cannot be
read gets this warning at every `up`, even when nothing would have been sent. The token's form is
[The Bot credential](#the-bot-credential)'s check above, and the URL's is [The
receipt](#the-receipt)'s, `http://127.0.0.1:PORT`, which already excludes an empty URL and a CR,
an LF or a NUL in it; the two checks above still bind the content as it is built. The prototype
checks neither empty values nor CR, LF and NUL, nor the URL's form ([Requirements the prototype
does not meet yet](#requirements-the-prototype-does-not-meet-yet)).

**The content** is exactly these two lines, UTF-8, each ending in a line feed (LF):

```
LOCALSWIM_URL=<base URL>
LOCALSWIM_TOKEN=<token>
```

**For a `linux/*` host whose project has a GitHub token that can be sent, it is three lines**, the
third `GITHUB_TOKEN=<GitHub token>` and an LF (D181 G5):

```
LOCALSWIM_URL=<base URL>
LOCALSWIM_TOKEN=<token>
GITHUB_TOKEN=<GitHub token>
```

**A `windows/*` host MUST NEVER be sent the third line**, and its project's GitHub token MUST NOT
even be read for it (D181 G9): its half reads two lines and hashes them
([The token push to a Windows host](#the-token-push-to-a-windows-host)). Every other host, a
project with no GitHub token, and one whose token cannot be read or sent, gets the two lines.

#### The project's GitHub token

**A project's GitHub token is the one `agentspace-operator github-token -Project <project>` stored
on the laptop, encrypted for Terry's Windows user, with the time it was stored** (D181 G4). Its file
and its reader are [docs/state.md](state.md)'s and `agentspace-state`'s; the push reads it only
through that reader, never the file itself.
- **It is read at most once per push, for a `linux/*` host alone**, for the project the host's name
  names (`<project>` of `<project>.linux-amd64` too), after the receipt and the Bot credential were
  read and accepted, and before the zone. A push that stops earlier, a nested `up` that does not
  push, a host name or an alias that is refused, and a `windows/*` host never read it.
- **No token stored:** the two lines, and no warning.
- **A token that can be sent** is the third line. It cannot be sent when it is empty or holds a CR,
  an LF or a NUL, any of which would break the content's framing.
- **A token that cannot be read, or cannot be sent, MUST warn once and push the two lines**, which
  remove the host's copy ([What the host does](#what-the-host-does)), so a token that stops being
  readable leaves the host at the next push:
  `agentspace: Could not read <project>'s GitHub token (<why>); gh and git on the host will not use
  it this session.` `<why>` is the reader's own sentence, which names no path and no token, with
  one trailing `.` removed, or for a token that cannot be sent, `it is empty or holds a CR, an LF or
  a NUL`. The push MUST NOT tell one failure of the reader from another: each is its sentence.
- **Its age is told** (D181 G7): a token sent when it is 351 days old or more warns once,
  `agentspace: <project>'s GitHub token runs out on <day>; store a new one with agentspace-operator
  github-token -Project <project>.`, or, on or after `<day>`,
  `agentspace: <project>'s GitHub token ran out on <day>; store a new one with agentspace-operator
  github-token -Project <project>.` `<day>` is the time it was stored and 366 days, as a UTC date,
  `YYYY-MM-DD`. **It is a person's warning alone**: `up`, `up -Host` and `sync` print it, and the
  ProxyCommand's caller mode never does (architect, 2026-12-17, for #0491). A token that cannot be
  sent gets no age warning. A new token stored stops it.
- **These warnings print before the push is known to be due**, as "Could not read" does: on every
  push that reads the token, due or not, so before the `Sending` line of a push that is due, and
  alone in one that is not. `-Quiet` suppresses them with the rest. None of them changes the push's
  outcome.
- **A failed push whose content held the token MUST say so** (architect, 2026-12-17, for #0491,
  fix pass 4). When the content is three lines and the push then fails before the host confirmed
  its hash, the push MUST print, right after that failure's own warning and as a warning too:
  `agentspace: <project>'s GitHub token may not have reached the host either; gh and git there use
  whatever copy it had before, if any.` It follows `The instance did not confirm the localswim token`, `Sending the
  localswim token took over 20 seconds`, and `Could not send the localswim token` for a remote half
  that cannot be built or an ssh that cannot be started ([What the laptop
  checks](#what-the-laptop-checks)).
  - **It MUST NOT be printed for two lines**: no token stored, one that cannot be read or sent, and
    every `windows/*` host. **Nor before the content is built**: a host name or an alias that is
    refused, or a receipt or Bot credential that cannot be read. **Nor once the host confirmed the
    content's hash**, which covers `github.env`: a zone the host did not take, or a stamp that
    cannot be written.
  - **It prints wherever the warning it follows prints**: in a person's `up`, `up -Host` and `sync`,
    and in the ProxyCommand's caller mode. `-Quiet` suppresses it with that warning, since both go
    through the same warning call.
  - **A failed push leaves the Bot token and `github.env` on the host as they were**, unless the
    host's half got past its first rename ([What the host does](#what-the-host-does)): a failure
    between its two renames or at its hash, a push that timed out after that, or an answer the
    laptop does not confirm though the host's half finished. Either file can then be the new one.
    The laptop records nothing in every case, so the next connection pushes again, and gh and git
    on the host use whichever `github.env` is there meanwhile.

### The time zone

**The push carries the laptop's time zone as an IANA name, so that `date` on the host gives the
laptop's local time and offset (D32).** It is worked out each time `up` or `sync` considers a push.
**When `AGENTSPACE_TIMEZONE` is set and not empty, its value takes the place of step 1's result**,
and the laptop's own zone is not read ([The test seam](#the-test-seam)); steps 2 and 3 apply to it
as to any converted name.

1. **The Windows ID of the zone the laptop is set to at that moment is converted to an IANA name**
   with CLDR's mapping for territory `001`, the zone's default, for example `Pacific Standard
   Time` to `America/Los_Angeles`. On Windows that is what .NET's
   `TimeZoneInfo.TryConvertWindowsIdToIanaId` and ICU's `ucal_getTimeZoneIDForWindowsID` with no
   region both give, and the rewrite MAY use either. The prototype uses .NET's where its runtime
   has it, and otherwise the unversioned export of the `icu.dll` that Windows ships. A conversion
   that fails gives no zone.
   **The rewrite embeds the mapping as data** (architect, 2026-11-19, for E0.06-T01-S05): the
   `territory="001"` rows of CLDR's `windowsZones.xml`, from the newest CLDR release published at
   least two weeks before the build's story, as a table generated into `agentspace-zone` with that
   release's number beside it. It calls neither .NET nor ICU, so the mapping is the same on every
   laptop and testable on Linux. A Windows ID is matched case-sensitively, whole and untrimmed,
   as ICU matches it. This page holds no copy of the table; CLDR is its source, and a
   new release is taken by regenerating it in a story of its own.
2. **Seven legacy names are mapped to their current ones**, because CLDR gives them and a Linux
   host's `tzdata`, without `tzdata-legacy`, refuses them. Every other name is kept as it is:

   | Legacy name | Current name |
   |---|---|
   | `Asia/Calcutta` | `Asia/Kolkata` |
   | `Asia/Katmandu` | `Asia/Kathmandu` |
   | `Asia/Rangoon` | `Asia/Yangon` |
   | `Europe/Kiev` | `Europe/Kyiv` |
   | `America/Buenos_Aires` | `America/Argentina/Buenos_Aires` |
   | `America/Godthab` | `America/Nuuk` |
   | `America/Indianapolis` | `America/Indiana/Indianapolis` |

   The names are matched case-sensitively.
3. **The zone MUST then match `^[A-Za-z0-9_+][A-Za-z0-9_+-]*(/[A-Za-z0-9_+-]+)*\z`,
   case-sensitively**, where `[A-Za-z]` means the ASCII letters alone. A zone that does not, or no
   zone at all, becomes the empty zone: it is not sent, and the stamp carries it empty. The check
   comes before the zone is put into anything, and only a zone that passes is ever put on the
   host's command line. A leading `-` would be read by the host's zone tool as an option, and `\z`
   never matches before a trailing newline.

**The zone travels on the host's command line, and the token never does.** A checked zone holds no
quote and no character a shell treats as syntax.

### The stamp

**The stamp records the last push the host confirmed.** It is the SHA-256 of the UTF-8 bytes of:

```
<instance ID> LF <zone> LF <content>
```

where `<instance ID>` is the ID as EC2 gives it, with no whitespace around it, `<zone>` is the
checked zone or empty, and `<content>` is the content above, its two lines or three with their
LFs. So it changes when the instance, the zone, the URL, the token or the project's GitHub token
changes, and a stamp written by an operator that built its input differently never matches, so the
first connection after such a change pushes once. A new GitHub token makes the push due and the
same one does not, and a token that stops being readable makes it due too, since the two lines'
stamp differs from the three's.

- **There is one stamp per host** (D50), each over that host's own instance ID, so one stamp for
  every host would differ at each connection to another host and push every time. The hash's input
  is unchanged.
- **The stamp is that hash written as uppercase hex.** How it is stored, and where, is
  docs/state.md's: every host's is
  `%USERPROFILE%\.agentspace\hosts\<project>\localswim-pushed.json`, a JSON document (D40), from v0.12
  `hosts\<project>.<os>-<arch>\localswim-pushed.json` for a host not on `linux/arm64` (D91)
  ([state.md, A host's folder](state.md#a-hosts-folder)). v0.06's root stamp,
  `%USERPROFILE%\.agentspace\localswim-pushed.json`, is no host's, and no program reads or writes it
  (D128). The prototype's is `localswim-pushed.sha256`, the hex alone with no line end, which the rewrite never
  reads, so the first `up` after the change-over pushes once. A stored stamp that matches its
  schema is compared with the computed one exactly.
- **A push is due when it is forced (`sync`), when there is no stamp, when the stored stamp is
  empty, cannot be read, cannot be parsed or does not match its schema, or when it differs from
  the one just computed.** The prototype instead
  warns "Could not send" and pushes nothing when the stamp file is empty or unreadable
  ([Requirements the prototype does not meet
  yet](#requirements-the-prototype-does-not-meet-yet)).
- **A start of the host MUST NOT make the push due by itself** (#0167; P14, architect, 2026-11-21,
  for v0.08-T01). The stamp covers the instance ID, the zone and the content, and a stop and a
  start change none of them: the host's record keeps its instance ID, and the credential file and
  the system zone are on the host's disk ([What the host does](#what-the-host-does)). So a
  connection that starts a stopped host pushes only when the stamp says so, as every other
  connection does, and the build's decision is this rule unchanged. **The first connection after
  localswim's cold start finds the push due whatever the host's state**, because the token is new,
  and that connection is often the one that starts a host. That is the reading, an inference made
  without reading any real stamp, of the pushes seen at host starts in v0.07-T06: localswim's
  service came back at 8:15pm (Pacific) on 2026-11-21, and the two connections that pushed were the
  first to each host after it ([the run record](runs/e0.07-t06-s01.md)).
- **When the push is not due, nothing is sent, and nothing is printed** but a warning from
  [What the laptop reads](#what-the-laptop-reads).
- **The stamp is written only after the host confirms the token and, when a zone was sent, the
  zone** ([What the laptop checks](#what-the-laptop-checks)), creating its folder if needed. Any
  other outcome leaves the stored stamp as it was, so the next connection tries again.
- **The stamp is not `bot.env`'s hash**, and a check MUST NOT compare it with `sha256sum` of the
  host's file. A test proves a push by setting the stamp aside and seeing it come back equal, and by
  `bot.env`'s modification time.

### What the laptop sends

When the push is due, the laptop:

1. **Prints `Sending the localswim Bot token to the instance...`** (nothing, in the ProxyCommand's
   caller mode: [What a caller sees](#what-a-caller-sees-d1-card-0087)), and, when the zone is empty,
   the warning `agentspace: Could not work out the laptop's time zone; times on the box stay in its
   own zone.`
2. **Starts one ssh**, Windows OpenSSH by full path (#0027), with these arguments:

   ```
   -o ClearAllForwardings=yes -o BatchMode=yes <alias> <remote command>
   ```

   - `<alias>` is `up`'s `-Alias`, or for `sync` its host's alias:
     `agentspace-host.<project>`, or `agentspace-host.<project>.<os>-<arch>` for
     a host not on `linux/arm64` (D91).
   - `BatchMode=yes` makes an ssh that would need a prompt fail at once rather than wait for an
     answer: a passphrase, a password, or a host key's confirmation. It does not refuse a host key
     that the alias accepts without a prompt, such as a host's first key, which its operator alias
     accepts on first use ([How the operator reaches a host](#how-the-operator-reaches-a-host)).
   - **`<remote command>` MUST reach ssh as one argument, its last**: a command that makes the
     login user's shell on the host carry out the host's half of the protocol
     ([What the host does](#what-the-host-does)). The operator writes its own command; this page
     specifies what it MUST do, never its text (D34). It names the zone when one is sent, and
     MUST NOT carry the Bot token or the GitHub token.
   - **On Windows, where a program receives one command-line string, the operator MUST quote the
     command so that the C runtime's argument rules give it back to ssh as one argument.** A
     command that holds no double quote and does not end in a backslash MAY simply be wrapped in
     one pair of double quotes; any other MUST be quoted to those rules in full.
   - **The remote command MUST hold no `%`, no double quote and no control character, and MUST NOT
     end in a backslash** (architect, 2026-11-19, for v0.06, gap FA-15). Then one pair of double
     quotes gives it back whole both to a program and to a `.cmd` stand-in
     ([The test seam](#the-test-seam)), whose `cmd.exe` expands `%` even inside quotes and reads a
     double quote as the end of the quoted part. Every other printable ASCII character survives,
     `&`, `|`, `<`, `>`, `^` and `!` among them, since `cmd.exe` reads them as text inside
     quotes and the operator's stand-ins never turn on delayed expansion. The patch question
     ([What up waits for](#what-up-waits-for)) is under the same rule, as well as that section's
     own.
   - **The ssh gets a pipe for its stdin and one for its stdout. Its stderr depends on what runs
     the push** (#0167; P14, architect, 2026-11-21, for v0.08-T01; built by E0.08-T02-S04, #0176):
     - **In a person's `up`, `up -Host` and `sync`, it is the operator's stderr**, inherited, so it
       carries its nested ProxyCommand's lines, `The host is ready.` among them
       ([Every ssh runs the ProxyCommand](#every-ssh-runs-the-proxycommand)).
     - **In the ProxyCommand's caller mode, it is a pipe, and each line read from it is written to
       the ProxyCommand's stderr as it arrives, except a line that is exactly
       `The host is ready.`, which is dropped.** The line is compared without its line ending, an
       LF or a CR LF, and passed on with the line ending it came with (architect, 2026-11-21, for v0.08-T01, S01 batch). A last
       line with no line ending is passed on as it is, with none added, and every byte passes
       unchanged, whatever its encoding: the lines are compared as bytes and never decoded. So
       a connection prints `The host is ready.` once, its own, whether or not it pushes, and a push
       that fails still shows its ssh's error lines. **With `AGENTSPACE_DIAGNOSTIC` set, nothing is
       dropped.** Not the null device, which would swallow a failed push's ssh errors.
     - **The pipe is read while the push runs, and no longer**: once the ssh has exited and its
       stdout has ended, or been given up on after its 10 seconds (step 5), what the pipe already
       holds is read and passed on first, by the rules above, without waiting for more, and only
       what arrives after that is dropped; once the tree is stopped at the 20-second limit
       (step 4), the push stops reading it at once, and a line still unread then is dropped
       (architect, 2026-11-21, for v0.08-T01, S01 batch). So the pipe never lengthens a push, a
       failed push's last error lines are not lost to a race with its exit, and a full pipe never
       stops the ssh.
     - **The choice MUST NOT change anything else in the push**: its 20-second limit, its
       10-second wait for stdout, the stop of the ssh's tree, and every warning are as this section
       says.

     Its environment is the operator's, as [Environment variables](#environment-variables) sets
     it. **In the ProxyCommand's caller mode it also holds `AGENTSPACE_NO_START=1`** (from v1.08;
     D171 G2; D172 K3): the ssh runs the ProxyCommand nested, which the start gate lets through
     without a lease, so a release that ended during the push could start the host again. With the
     variable set the nested ProxyCommand refuses to start a host, and still reaches a running one.
     **A person's `up` and `sync` set no such variable**: a person asked for the host
     ([A host starts only for a live lease](#a-host-starts-only-for-a-live-lease)).
   - An ssh that cannot be started at all warns as [any other failure](#what-the-laptop-checks)
     does.
3. **Starts a 20-second clock as the ssh starts, writes the content to the ssh's stdin, and closes
   it.** The write is inside the 20 seconds, so a write that blocks is cut off by the same limit.
   The content SHOULD be sent with no byte order mark; the prototype's runtime may put a UTF-8 BOM
   ahead of it, which is why the host strips one ([Q18](#open-questions)). A write that fails
   because ssh has already exited is not an error here; the missing confirmation reports it.
4. **Waits for the ssh to exit until the 20 seconds are up.** At the limit it stops, forcibly and
   without asking them to exit, that ssh and every process descended from it (its ProxyCommand,
   the nested `up`, the tunnel), and no other process. The tree is the ssh and every process
   whose chain of parent processes leads to it, found from the ssh's process ID; each is
   terminated at once, and the ssh itself is terminated last if it is still running. Note on
   where this came from: the prototype uses Windows' `taskkill` with its tree and force options on
   the ssh's process ID, then kills the ssh. It then prints the warning `agentspace: Sending the localswim
   token took over 20 seconds and was stopped; the board will not work on the box this session.`,
   and ends the push at once, reading nothing more and recording nothing. A push takes 5 to 8
   seconds, and a client such as the desktop app gives up on a slow banner, so the limit stays
   short.
5. **Once the ssh has exited on its own, reads its exit code and its stdout**, waiting at most 10
   more seconds for the stdout to end, and taking it as empty if it does not. The stdout ends only
   when every process holding its pipe has closed it, and a process the ssh started can outlive
   the ssh, so the wait is bounded. The 10 seconds apply only here, never after a kill.

<a id="what-the-box-does"></a>

### What the host does

**The host's half of the protocol, as any host MUST carry it out.** On a Linux host it is a POSIX
shell command run by the login user's shell; on another platform it is that platform's
equivalent.

**A Linux host takes two or three lines; a Windows host, which is never sent a third (D181 G9),
takes two**, and reads, writes and hashes no GitHub token. Each step below says which.

1. **Read at most three lines from stdin on a Linux host, two on a Windows host, and stop reading
   after 30 seconds.** It MUST NOT wait for the end of its input beyond those lines. Whatever was
   read when the limit hit, if anything, goes on to the next steps and is refused at step 4 unless
   it is complete. The host's 30 seconds are longer than the laptop's 20, so in a push the laptop's
   limit comes first; the host's bounds a read whose laptop end has gone without closing the
   connection.
2. **Normalize them, in this order:** remove every CR, then remove a UTF-8 BOM (the bytes
   `EF BB BF`) at the start of the first line only, then drop every line left empty. The lines are
   counted as step 1 reads them, before empty lines are dropped, so an empty line among them takes
   the place of a line that is never read:
   - **On a Windows host**, an empty line among the first two leaves fewer than two lines, and the
     content is refused at step 4.
   - **On a Linux host**, two empty lines among the first three leave fewer than two, and the
     content is refused at step 4. One empty line among them leaves the other two: a two-line
     content with one empty line ahead of or between its lines is accepted, and a three-line
     content with one empty line ahead of its third line loses that line, which is never read. The
     host then installs the two lines, removes `github.env` (step 5) and prints their hash, which
     the laptop does not confirm for three lines, so it records nothing and pushes again at the
     next connection. Such a push fails safe: it leaves no GitHub token on the host.

   The laptop MUST send nothing ahead of the lines but, at most, a BOM.
3. **Write the result to a new temporary file, with a name no other run uses, in the credential
   file's folder**, each line ending in LF, creating the folder if it does not exist. The temporary
   file and the credential file MUST be readable by the login user alone from the moment they
   exist, and so MUST a folder the host creates (today: file mode 0600, and a new folder 0700). A
   folder that already exists is used as it is, its mode unchanged.
4. **Accept it only if it has exactly two lines, or on a Linux host two or three**: among the first
   two, one starting `LOCALSWIM_URL=` and one starting `LOCALSWIM_TOKEN=`, each followed by at
   least one character, and a third line, when there is one, starting `GITHUB_TOKEN=` and followed
   by at least one character. A Linux host checks the count and that each prefix is present among
   the first two lines, not their order, and refuses any other third line and a last line with no
   LF after it, which is not known to be whole, whether it is the second line or the third. The
   content the laptop sends ends every line in LF, the last included ([What the laptop
   reads](#what-the-laptop-reads), "The content"), so this refusal never meets it.
5. **Rename a temporary file holding the first two lines over the credential file**, in one atomic
   step. The credential file is `~/.config/localswim/bot.env` on a Linux host, and holds the two
   `LOCALSWIM_` lines alone. **On a Linux host, the GitHub token is put in place, or removed,
   first** (D181 G5):
   - **With a third line**, it is written to a new temporary file in `~/.config/agentspace` (made
     0700 when it does not exist, a folder that exists used as it is), readable by the login user
     alone from the moment it exists, and renamed over `~/.config/agentspace/github.env` in one
     atomic step.
   - **With two lines**, `~/.config/agentspace/github.env` is removed, so a token the laptop no
     longer sends leaves the host at the next push. A file that is not there is no failure; one
     that cannot be removed is.
6. **Print the SHA-256 of the installed credential file's bytes, followed on a Linux host by
   `github.env`'s when step 5 wrote one**, on a line of its own: 64 lowercase hex digits, then
   whitespace (today `sha256sum`'s `<hash>  -`). So it is the hash of the content as the laptop
   sent it, two lines or three.
7. **If a zone was given, and only after step 6:** set the system time zone to it, with the
   privilege that takes but never prompting for a password, with no input, printing nothing of its
   own, and giving up after 5 seconds (a setter still running 1 second later is killed). A Linux
   host does it with systemd's `timedatectl`, through `sudo` with no password. Then print one more
   line, `zone <zone>` if it succeeded or `zone-failed` if not, and exit 0 whatever the zone did.
   The zone MUST be the system zone, never an exported `TZ` (D32). A Linux host does not check the
   zone itself; the laptop's check is the only one ([The time zone](#the-time-zone)), and a host
   MAY check it again.
8. **Without a zone,** exit 0 once the hash is printed. Whatever ends the run, no temporary file
   from steps 3 and 5 MUST be left behind: each rename consumes its own, and every other exit
   removes them.

**On any failure before step 6**, the host MUST remove every temporary file and exit non-zero (1
today), with no hash line. A failure before the credential file's rename leaves the old credential
file as it was. On a Linux host `github.env` is put in place or removed first, so a failure between
that and the credential file's rename leaves `github.env` new, or gone, beside the old credential
file; the laptop, with no hash line, records nothing and pushes again. If step 6 itself fails, the
new files stay in place, no hash line is printed, and the host exits non-zero. Neither file is ever
left empty or partial, whatever happens to the connection. **The host MUST NOT write the content,
or any part of it, to stdout or stderr.**

**What the host answers, then:**

| Outcome | Stdout | Exit |
|---|---|---|
| Token installed, no zone sent | `<hash>  -` | 0 |
| Token installed, zone set | `<hash>  -`, then `zone <zone>` | 0 |
| Token installed, zone refused | `<hash>  -`, then `zone-failed` | 0 |
| Content refused, or any failure before step 6; the old credential file stays | No hash line | Non-zero (1 today) |
| Token installed, but step 6 failed | No hash line | Non-zero (1 today) |
| The ssh itself failed: no login, an alias that needs a prompt, no tunnel | Nothing | 255, ssh's own |

"Token installed" means the credential file and, on a Linux host, `github.env` as the content
says: written from a third line, or removed for two lines. The hash covers both files' bytes when a
third line was sent.

**Other lines MAY come before or among these**, such as a banner that the login user's shell or
its startup files print. The laptop skips every line it is not looking for
([What the laptop checks](#what-the-laptop-checks)).

### What the laptop checks

**The ssh's stdout is split into lines at each LF**; a CR just before an LF belongs to the line's
end.

1. **The token is confirmed when the ssh exited 0, and the first hash line of its stdout carries
   the expected hash.** A hash line is one whose first 64 characters are hex digits (`0-9`, `a-f`
   or `A-F`) and whose 65th is a space, a tab, a CR or the LF that ends it. The hash is compared
   with the expected one without regard to case. The expected hash is the SHA-256, as hex, of the
   content as the host writes it: CRs removed, a leading BOM removed, empty lines dropped, and every
   remaining line ending in LF, in `bot.env` and, for a third line, `github.env` after it. Content
   the laptop has accepted holds none of those, so that is the SHA-256 of the content's own bytes,
   two lines or three.
   **Otherwise, for any non-zero exit (255 included) or no matching hash line**, it warns
   `agentspace: The instance did not confirm the localswim token; the board will not work on the
   box this session.`, records nothing, and checks no zone.
2. **The zone is confirmed**, when one was sent, when a line of stdout is exactly `zone <zone>`,
   compared case-sensitively, with its line end (LF or CRLF) removed. Otherwise (`zone-failed`, or
   no zone line) it warns `agentspace: The instance did not take the time zone <zone>; times on the
   box stay in its own zone.` and records nothing, so every later connection pushes again, a login
   each time, until the host takes a zone. The token stays installed.
3. **Both confirmed:** it writes the stamp ([The stamp](#the-stamp)).

**Any other failure in the push**, such as an ssh that cannot be started or a stamp that cannot be
written, warns `agentspace: Could not send the localswim token; the board will not work on the box
this session.` and records nothing. **A push never fails the command**: every outcome here is a
warning, and `up` and `sync` go on as if the push had succeeded. `-Quiet` suppresses these
warnings with the rest ([Messages](#messages); [Q21](#open-questions)).

**When the content held the project's GitHub token** (three lines, a `linux/*` host alone), a
push that fails before the host confirmed its hash, by step 1's `did not confirm` warning, the
20-second limit's warning ([What the laptop sends](#what-the-laptop-sends), step 4), or `Could not
send` for an ssh that cannot be started or a remote half that cannot be built, MUST print one more
warning right after its own: `agentspace: <project>'s GitHub token may not have reached the host
either; gh and git there use whatever copy it had before, if any.` A zone the host did not take and a stamp that cannot
be written come after a confirmed hash, which covers `github.env`, so they MUST NOT print it. Such a
failed push leaves the Bot token and `github.env` on the host as they were, but for the cases
[The project's GitHub token](#the-projects-github-token) names.

**Rulings for the rewrite's push** (architect, 2026-11-19, for E0.06-T01-S04):
- **The zone comes from `agentspace-zone`**, already mapped and checked (steps 1 to 3 of
  [The time zone](#the-time-zone)); the push checks step 3 again only as a guard before the zone
  goes on a command line, and holds no copy of the legacy table.
- **`AGENTSPACE_NESTED` stops `up`'s push alone**; `sync`'s forced push runs whatever it says.
- **A stamp file that is not UTF-8**, such as one in UTF-16, cannot be parsed, so a push is due.
- **An alias that breaks `-Alias`'s rule**, which the command line refuses before any push, gets
  the bad-alias warning below if one ever reaches the push, and no `Sending` line. (This bullet
  first said "the warning above", the generic one, and overlooked the specific warning v0.04 had
  already given; corrected by the architect the same afternoon, found in E0.06-T01-S04's review.)
  The push checks the alias, and `AGENTSPACE_NESTED` unless forced, before it reads anything.
- **The host's last stdout line counts as a line even with no LF after it**, so a hash line that
  ends the output is still read. A line cut short by the 10-second bound is not 64 hex digits, so
  it is no hash line.
- **The Bot credential's reader:** these rulings covered the earlier XML credential file, and lapsed
  with it when E0.07-T02-S05 (#0162) moved the push to `bot.json`, whose rules are
  [The Bot credential](#the-bot-credential)'s.

**A push handed a bad alias by any path but the command line** warns `agentspace: The SSH host
alias for the localswim token is not valid; the board will not work on the box this session.` and
skips; from the command line it cannot happen.

### Secrecy

**Every rule here binds the project's GitHub token as it binds the Bot token** (D181 G5): "the
token" below is either.

- **The token MUST travel only on the push's stdin.** It MUST NOT appear in any process's
  arguments, on the laptop or the host; in any environment variable the operator sets or any
  program it starts inherits; in any message, warning or log; or in any file on the laptop that the
  push writes. On the host, only a wrapper puts it in the environment, of the one CLI run it
  starts: `localswim`'s for the Bot token, and `gh`'s, as `GH_TOKEN`, for the GitHub token. The
  `git` wrapper passes it in no argument and no environment variable; git asks the `gh` wrapper
  for it as its credential helper ([A Linux host's files](#a-linux-hosts-files)).
- **On the host it lives only in its file**, the Bot token in the credential file and the GitHub
  token in `~/.config/agentspace/github.env`, and briefly in their temporary files, all readable by
  the login user alone. A Windows host is never sent the GitHub token.
- **On the laptop the operator keeps only the stamp**, a hash that covers both tokens
  ([Q27](#open-questions)). It MUST NOT keep either token in a file, a cache or a temporary file,
  and SHOULD drop it from memory once the push ends. The GitHub token's own file, encrypted, is
  `agentspace-operator github-token`'s, which the push only reads (D181 G4).
- **A warning or failure in the push MUST NOT quote the error that caused it**, because that text
  could carry part of the receipt or the credential. Each warning is a fixed text, but for the
  GitHub token's "Could not read" warning, which quotes the reader's own sentence: that sentence
  names no path and no token ([The project's GitHub token](#the-projects-github-token)).
- **A check that stubs ssh MUST point `LOCALAPPDATA` at a fake receipt and credential**, so that a
  stub never receives the real token on its stdin. The operator finds the receipt only through
  `LOCALAPPDATA` ([What the laptop reads](#what-the-laptop-reads); [The test seam](#the-test-seam)).
  **It MUST also point `USERPROFILE` at a throwaway home**, where the project's GitHub token is
  read, so that a stub is sent a made-up GitHub token or none, never the real one.

<a id="the-box-as-the-laptop-sees-it"></a>

## A Linux host as the laptop sees it

**This section is the contract between the laptop and a Linux host, and from v0.07 every host
holds it the same way**: each is made from the one template, gets the same `box\system` through
`sync` and the same toolchain through `bootstrap` (D44, D46), so "the host" in this section reads as
"each host". Every path and tool in it is a property of a Linux host (Ubuntu, systemd, bash), and
the host's scripts that carry it out stay shell (D28). **From v0.12 it is the contract of every
Linux host, `linux/arm64` and `linux/amd64` alike**: `box/system` and `bootstrap.sh` name no
architecture, and only the localswim CLI's build differs (D94; [The platform
seam](#the-platform-seam)). A Windows host's is [Windows hosts](#windows-hosts)' (D96). **The host is changed through
`<checkout>\box\system` and `sync`, never by editing the host:** every file `sync` puts there
([A Linux host's files](#a-linux-hosts-files)) is replaced by the next `sync`, so a change made on the host
itself is lost. sshd keeps the first value it reads for a keyword, so a new sshd drop-in MUST NOT
set a keyword that another drop-in already sets.

### What sync installs

`sync` sends `<checkout>\box\system` whole, with the CA's public key line beside it as
`agentspace_ca.pub` (the derived key alone, `<type> <base64>` and one LF; [sync](#sync), step 4),
and runs its `install.sh` as root from that folder. The install:

- **Empties its warnings file first, before any step and before the CA check**:
  `/var/lib/agentspace/install-warnings`, made empty, mode 0644, owned by root, its folder made
  when missing (D138 S1, "Ruled a third time for #0350"). **Each `install.sh: warning: ` line it
  prints on stderr, the CloudWatch agent's, the swap step's and the Instance Connect purge's, MUST
  also be appended to that file**, byte for byte as printed, with one line feed, in the order printed, so the file holds
  this run's warnings alone. **A failure to empty the file or to append to it MUST NOT print
  anything or change the install's exit status**: the warning still reaches stderr. A provisioning
  run's `resync` copies the file back and logs its warnings ([provision](#provision), step 7); no
  other caller reads it. `AGENTSPACE_INSTALL_WARNINGS` names another path in its place, for
  `box/tests` alone (D63), and the one-step runs that `AGENTSPACE_INSTALL_ONLY` makes empty it too.
- **Fails at once if `agentspace_ca.pub` is missing or empty**, printing `install.sh:
  agentspace_ca.pub is missing; run agentspace-operator sync, which sends it` to stderr and
  exiting 1. The prototype's host files name `scripts\agentspace.ps1` there. **The repository's
  `box\system\install.sh` is changed to this text in the pull request that removes
  `scripts\agentspace.ps1`** (architect, 2026-11-19, for v0.06, gap FA-12): under D37's addendum
  the host's files change only through the repository, so the clean room's builders do not edit it.
  **That pull request is E0.06-T06-S01's, not the cutover's** (D42, 2026-11-19; E0.06-T06-S01,
  2026-11-20), and it makes this change.
  **It also fails at once, with the same exit, unless the file is exactly one `ssh-ed25519` key on
  one line** (D181 H2), since sshd trusts every key in the file: its bytes MUST be one line and one
  LF, with no CR and nothing after the LF; the line MUST be `ssh-ed25519`, one space and the key's
  base64 (`[A-Za-z0-9+/]+` and up to two `=`), with no comment; and `ssh-keygen -l -f
  agentspace_ca.pub` MUST exit 0 and print one line. Any other file prints `install.sh:
  agentspace_ca.pub is not one ssh-ed25519 key on one line; run agentspace-operator sync, which
  sends the CA's key alone` to stderr and exits 1, before any file is installed, and the message
  never shows the file's content. The check reads the file with bash and `ssh-keygen -l` alone and
  writes nothing. **Its seam is `AGENTSPACE_INSTALL_ONLY=ca`** (for `box/tests` alone, D63): it
  runs the check alone, in the script's own folder, prints nothing when the file is sound, exits
  with the check's status, and writes nothing outside that folder but the warnings file, which it
  empties as every one-step run does.
- **Installs the host's files** (the table below), reloads systemd, enables and starts the idle
  timer, and enables the patch service. It prints `Installed: idle check (timer <active state>),
  patch at boot (<enabled state>)`.
- **Then puts the proof of life in place** (E1.05-T01-S02; D153 F11, F12; D156 T9, T11): the
  program `agentspace-touch`, `/var/lib/agentspace/alive`, the boot unit and `/etc/ssh/sshrc`, as
  [The proof of life](#the-proof-of-life) gives them, printing `Installed: proof of life,
  agentspace-touch and the proof file (mode 0666), stamped at boot (enabled) and by every SSH
  connection (<state>)`. **Its failure MUST NOT fail the install** (P4): one `install.sh: warning:
  proof of life is not as pinned: ...` line on stderr and in the warnings file, the exit status
  unchanged.
- **Then installs the gh and git wrappers** (D181 G6; #0491): `/usr/local/bin/gh` and
  `/usr/local/bin/git`, each root-owned, mode 0755, which use the project's GitHub token when the
  host has one ([A Linux host's files](#a-linux-hosts-files) says what each does). **Each is
  written only when the file there differs from the staged one or its mode is not 755**, to
  `<path>.agentspace-new` beside it, then renamed over the old, so no reader ever runs half a
  wrapper. It prints `Installed: gh and git use the project's GitHub token when the host has one
  (installed)`, or `(already there)` in place of `(installed)` when it wrote neither. **Its failure
  MUST NOT fail the install** (P4): the step stops at its first failure, leaves no
  `.agentspace-new` file, and prints one `install.sh: warning: the gh and git wrappers are not as
  pinned: ...` line on stderr and in the warnings file, the exit status unchanged.
- **Then installs the check on the board's ports** (D191 F1; #0512): the program
  `/usr/local/sbin/agentspace-forwards`, mode 0755, and the service that runs it,
  `/etc/systemd/system/agentspace-forwards.service`, mode 0644, enabled and active
  ([The board's ports](#the-boards-ports) says what it does). It prints one line, `Installed:
  agentspace-forwards ends a dead session that holds the board's ports (<state>)`.
  - **In this order**: the unit, written only when it is not byte for byte the staged one, then
    `systemctl daemon-reload`; `systemctl enable --quiet` when the service is not enabled; the
    program, written only when it differs from the staged one or its mode is not 755, to
    `<path>.agentspace-new` beside it, then renamed over the old; `systemctl restart` when either
    file was written, and otherwise `systemctl start` only when the service is not active; and last
    a check that `systemctl is-enabled` prints `enabled` and `systemctl is-active` prints `active`.
    The enable comes before the program, so a run whose `daemon-reload` or `enable` failed has
    left a changed program unwritten, and the next `sync` writes it and restarts the service.
  - **What the next `sync` does not mend** (D191): the files alone say what is left to do. It runs
    `daemon-reload` only when it writes the unit, and restarts the service only when it writes a
    file. So after a run whose `daemon-reload`, `enable` or `restart` failed, or that was killed
    before its restart, a service still running can keep its old program or its old unit until the
    host boots or that file changes again. A service that is not running is started. The first
    run's warning says that it failed, unless it was killed.
  - **`<state>`** is `installed` when it wrote a file, `started` when it wrote none and the service
    was not active, and `already there` otherwise, when it restarts nothing.
  - **Its failure MUST NOT fail the install** (P4): the step stops at its first failure, leaves no
    `.agentspace-new` file, prints no `Installed:` line, and prints one line on stderr and in the
    warnings file, the exit status unchanged: `install.sh: warning: the check that frees a dead
    session's board ports is not as pinned: <reason>; the host is usable, and the next sync tries
    again`. `<reason>` is one of:

    | `<reason>` | When |
    |---|---|
    | `/etc/systemd/system/agentspace-forwards.service could not be written (install exited <n>)` | The unit could not be written |
    | `systemctl daemon-reload exited <n>` | systemd did not read the units again |
    | `/usr/local/sbin/agentspace-forwards could not be written (install exited <n>)` | The new program could not be written beside the old |
    | `/usr/local/sbin/agentspace-forwards could not be replaced (mv exited <n>)` | The rename failed, a folder at the path included |
    | `systemctl enable agentspace-forwards.service exited <n>` | The service could not be enabled |
    | `systemctl restart agentspace-forwards.service exited <n>` | The restart after a write failed |
    | `systemctl start agentspace-forwards.service exited <n>` | The start of a service that was not active failed |
    | `after the step, agentspace-forwards.service is '<enabled> <active>' where 'enabled active' was expected` | The last check read anything else |

  - **Its seam is for `box/tests` alone (D63)**: `AGENTSPACE_INSTALL_ONLY=forwards` runs the step
    alone, its line or its warning included, and exits 0 whatever the step did, and
    `AGENTSPACE_FORWARDS_ROOT` is a folder put before the step's two paths. The messages name the
    real paths. No unit, script or file that `sync` installs or runs sets either.
- **Puts the login user's tool folders on every session's `PATH`** (D61's change, #0166; P5,
  architect, 2026-11-21, for v0.08-T01), in `/etc/environment`, which PAM reads at the start of
  every ssh session, a non-login, non-interactive one included, and reads without expanding
  variables, so every folder is written out. The three folders, in this order, are
  `/home/ubuntu/.cargo/bin` (rustup's proxies, for `rustc` and `cargo`), `/home/ubuntu/.local/bin`
  (`claude`) and `/home/ubuntu/.local/share/fnm/aliases/default/bin` (fnm's default alias, for
  `codex` and Node's other global tools); `gh` is in `/usr/bin`. Nothing is linked, so each follows
  its tool's updates, and a tool installed later by the sign-ins (D52) is found without another
  `sync`.
  - **Every `PATH` line keeps its value, and each of the three folders absent from it is appended,
    in that order.** A `PATH` line is one that starts `PATH=` after any leading whitespace and an
    optional `export ` (as `pam_env` allows); its `export `, its quotes around the value and a CR ending are kept as they were.
    The value is what comes before the line's first `#` and the blanks ahead of it, as `pam_env`
    reads it, and the folders are appended to that value, inside its quotes; the blanks and the
    comment after it are kept after it. Every other line is left as it was, byte for byte and in
    its order. **A `PATH` line whose value is neither plain (no quote character in it) nor quoted
    whole (one matching pair of single or double quotes around it, and no other quote character)**
    fails the install before `/etc/environment` is written, leaving the file as it was and
    running none of the steps after this one, with
    `install.sh: line <n> of /etc/environment sets PATH to a value that is neither plain nor quoted whole; the file is left as it was, so fix that line by hand and run agentspace-operator sync again`
    on stderr and exit 1, `<n>` the line's number from 1. **Only a file with no `PATH` line gets
    one**, added at its end, after a line feed when the file's last line had none, with Ubuntu's
    default folders and then the three:

    ```
    PATH="/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/usr/games:/usr/local/games:/snap/bin:/home/ubuntu/.cargo/bin:/home/ubuntu/.local/bin:/home/ubuntu/.local/share/fnm/aliases/default/bin"
    ```

    A missing file is created holding that line alone. Rewriting from Ubuntu's default would drop
    a folder someone added by hand, so it is never done (P5).
  - **The file is replaced by a rename**, root-owned, mode 0644, so a reader never sees half of
    it, and **a file the install would not change is not touched**: a second run finds nothing to
    add. Then it reads the file back and checks, as the sshd settings are checked below, that it
    has at least one `PATH` line, that every `PATH` line holds every folder in the value `pam_env`
    reads, and that none is neither plain nor quoted whole, and exits 1 if not with
    `install.sh: /etc/environment has no PATH line holding /home/ubuntu/.cargo/bin /home/ubuntu/.local/bin /home/ubuntu/.local/share/fnm/aliases/default/bin after the install wrote it`
    on stderr.
  - **It takes effect for sessions that start after it**: a session already open keeps the `PATH`
    it started with.
  - It prints `Installed: /etc/environment's PATH holds the ubuntu user's tool folders (added)`,
    or `(already there)` in place of `(added)` when it changed nothing.
- **Installs the sshd restore program first**, `install -D -m 0755
  <staging>/agentspace-sshd-restore /usr/local/sbin/agentspace-sshd-restore`, before any sshd file
  changes, so the way back in is on the host before the change that may need it (D181 H7; [When
  sshd refuses every login](#when-sshd-refuses-every-login)). The step's failures from here to its
  last check are fatal, as before: the install exits 1, apart from the Instance Connect purge's,
  which is a warning (below).
- **Installs the CA's public key and both sshd drop-ins as one transaction.** It saves what was
  there (`cp -p`, a file that is missing remembered as missing), installs the three files, mode
  0644, and runs sshd's config test, `sshd -t`. If the test fails, it puts back every file it
  changed (a missing one removed), does not reload sshd, leaves the kept set below as it was, prints
  `install.sh: sshd -t rejected the new SSH config; put the old files back and did not reload
  ssh.service`, and exits 1. The CA key file is replaced, never appended to, so a new CA drops the
  old one (D7, D17).
- **Keeps the files it replaced, once `sshd -t` has passed** (D181 H7). **Only a run that changed
  at least one of the three files** (a saved file that differs byte for byte from the one
  installed, or one that was missing) **writes the kept set**, `/var/lib/agentspace/sshd-previous/`,
  mode 0700: the saved files, byte for byte with their modes, and a file `absent` naming, one a
  line, each of the three that was missing (`agentspace_ca.pub`, `50-agentspace-ca.conf`,
  `51-agentspace-logins.conf`); `absent` exists even when empty. It is written whole beside it as
  `sshd-previous.new`; then the old folder is renamed aside to `sshd-previous.old`, the new one is
  renamed into place, and `sshd-previous.old` is removed, so it never holds a mix of two runs, and a
  crash between the two renames leaves no half-written set. A `sshd-previous.old` left by such a
  crash MUST be removed before the rename, and is never a kept set, since the restore reads
  `sshd-previous` alone. **A run that changed none of the three MUST leave the kept set as it is**, so a
  second `sync` of a bad set never overwrites the good set the first one kept. Then it reloads sshd,
  which applies to new connections only.
- **Checks that sshd's effective settings are the drop-ins' values**, every check through
  `sshd -T -C user=ubuntu,host=localhost,addr=127.0.0.1`, the settings for a login as `ubuntu`
  from `127.0.0.1`, so that a `Match` block is seen too, never a plain `sshd -T` (D181 H5). It exits
  1 with `install.sh: sshd reports '<settings>'; another setting overrides <drop-in>` if not:
  `permitrootlogin no` and `trustedusercakeys /etc/ssh/agentspace_ca.pub`; and
  `clientalivecountmax 5`, `clientaliveinterval 15`, `logingracetime 30` and
  `persourcepenaltyexemptlist 127.0.0.1`. An `sshd -T -C` that exits non-zero MUST fail the same
  way, with `install.sh: sshd -T -C exited <n>; sshd's effective settings could not be read`, `<n>`
  its exit status, never a silent exit. A failure here, and of the two checks below, comes after the
  reload, which has already applied the new files, so it puts back the kept set before its exit 1
  when this run wrote it (below).
- **Checks that sshd accepts `AGENTSPACE_NO_PROOF` from a client** (D156 T11): `sshd -T -C` MUST
  list `acceptenv agentspace_no_proof`, since `AcceptEnv` accumulates across the drop-ins and
  another setting cannot remove it, and the install exits 1 with `install.sh: sshd does not list
  AcceptEnv AGENTSPACE_NO_PROOF; another setting overrides 51-agentspace-logins.conf` if not.
- **Checks that only `ubuntu` may log in** (D181 H3): `sshd -T -C` lists one `allowusers` line for
  each user allowed, since `AllowUsers` adds up across the files sshd reads and a `Match` block
  replaces it, and its `allowusers` lines MUST be exactly one, `allowusers ubuntu`. Otherwise the
  install exits 1 with
  `install.sh: sshd reports '<the allowusers lines>'; another setting overrides 51-agentspace-logins.conf`,
  the lines sorted and each followed by one space, as for the checks above, and empty when there is
  none.
- **A failed check of these four, or a failed `sshd -T -C`, MUST put back the kept set before its
  exit 1 when this run wrote the kept set** (`kept now`; D181 H7; the architect's ruling 3,
  2026-12-17), since `sshd -t` passed and the reload has applied files that a check says are wrong,
  such as an `AllowUsers` that refuses every login. **A run that changed none of the three files
  (`kept earlier`) MUST NOT put anything back**: its files are not the change, and a check broken
  by something else, such as another drop-in or a `Match` block, would otherwise put back an older
  set and could undo a CA rotation (D17), refusing every certificate. After the check's message,
  when this run wrote the kept set, it runs the restore
  program it installed, `/usr/local/sbin/agentspace-sshd-restore` ([When sshd refuses every
  login](#when-sshd-refuses-every-login)), whose own code puts the kept files back, runs `sshd -t` and
  then `systemctl reload-or-restart ssh.service`, and whose lines go to stderr, its `Restored:` line
  included. It then prints one line of its own on stderr and exits 1:
  - `install.sh: put back the sshd files kept in /var/lib/agentspace/sshd-previous and reloaded ssh.service`,
    when the restore exited 0;
  - `install.sh: agentspace-sshd-restore exited <n>; its own line above says which sshd files are in place`, when it
    exited `<n>`, not 0;
  - `install.sh: this run changed no sshd file, so nothing was put back`, when a kept set is there
    and this run left it as it was; no restore runs;
  - `install.sh: no sshd files are kept, so nothing was put back`, when there is no kept set; no
    restore runs.

  The purge and the running sshd's check do not run after such a failure.
- **Prints six closing lines**, `<state>` being `kept now` when this run wrote the kept set,
  `kept earlier` when one was there and this run left it, and `none kept yet` when there is none:

  ```
  Installed: SSH trusts the agentspace CA (<fp>), root login closed
  Installed: 127.0.0.1 exempt from sshd penalties, login grace time 30 seconds
  Installed: a session whose client has gone is dropped about 90 seconds after it goes quiet (probe every 15 seconds, 5 unanswered)
  Installed: sshd accepts AGENTSPACE_NO_PROOF from a client, which keeps a session from stamping the proof of life
  Installed: only ubuntu may log in over SSH (AllowUsers ubuntu)
  Installed: agentspace-sshd-restore, with the sshd files from before the last change kept in /var/lib/agentspace/sshd-previous (<state>)
  ```

- **Removes EC2 Instance Connect, once the sshd checks have passed** (D181 H4), since it is a second
  way in that agentspace does not use. It reads
  `dpkg-query -W -f '${Status}\n' ec2-instance-connect`, its stderr silenced and its failure read as
  empty. **Empty, or a status ending in `not-installed`**: it prints
  `Installed: EC2 Instance Connect is not on this host (already gone)` and runs nothing else.
  **Otherwise** it runs exactly
  `DEBIAN_FRONTEND=noninteractive apt-get purge -y -q -o DPkg::Lock::Timeout=300 ec2-instance-connect`,
  its stdin from `/dev/null`, its stdout and stderr silenced, and with no time limit around it, as
  for the CloudWatch agent's `apt-get`. The package's own removal script restarts `ssh.service`,
  since the `ExecStart` drop-in it ships goes with it. Exit 0 prints
  `Installed: EC2 Instance Connect removed (purged)`. **A purge that fails MUST NOT fail the
  install**: it prints one warning on stderr, and appends it to the warnings file,
  `install.sh: warning: EC2 Instance Connect was not removed: apt-get exited <n> purging ec2-instance-connect; it is a second way in until the next sync tries again`,
  and the exit status is unchanged.
- **Checks the sshd that runs, not only its files** (D181 H5), after the purge, since an option on
  sshd's command line is one `sshd -T` cannot see:
  - `systemctl show -p ExecStart --value ssh.service` MUST hold exactly one `{ ... }` entry, whose
    `argv[]=` field (the text after `argv[]=` up to the next ` ; `) MUST be exactly
    `/usr/sbin/sshd -D $SSHD_OPTS`. Otherwise the install exits 1 with
    `install.sh: ssh.service starts sshd as '<argv>', not '/usr/sbin/sshd -D $SSHD_OPTS'; an option there is one sshd -T cannot see`,
    `<argv>` that field, or the whole value when it holds no entry or more than one.
  - The running listener: `systemctl show -p MainPID --value ssh.service`, then
    `/proc/<pid>/cmdline`, its NULs read as spaces and its trailing blanks dropped. It MUST start
    `sshd: `, and the text between that and ` [listener]` MUST be exactly `/usr/sbin/sshd -D`.
    Otherwise the install exits 1 with
    `install.sh: the running sshd was started as '<text>', not '/usr/sbin/sshd -D'; an option there is one sshd -T cannot see`,
    `<text>` that text, or the whole command line when it is not of that form, and empty when there
    is none.
  - **When this run's purge failed**, EC2 Instance Connect's own form also passes both checks: the
    `argv[]=` field
    `/usr/sbin/sshd -D -o AuthorizedKeysCommand /usr/share/ec2-instance-connect/eic_run_authorized_keys %u %f -o AuthorizedKeysCommandUser ec2-instance-connect $SSHD_OPTS`,
    and the listener's text the same with ` $SSHD_OPTS` gone, so a purge that failed stays a warning.
  - **A failure of either check MUST NOT put back the kept set**: the files are not at fault.
  - It then prints
    `Installed: ssh.service starts sshd with -D alone, and so does the running sshd`, or, when EC2
    Instance Connect's own form passed either check because this run's purge failed,
    `Installed: ssh.service starts sshd with EC2 Instance Connect's options until its purge succeeds at a later sync`
    in its place.
- **Names every program it starts bare**, found on root's `PATH`: `sshd`, `systemctl`,
  `dpkg-query`, `apt-get` and `ssh-keygen`, and the coreutils and diffutils it uses on files,
  `install`, `cp`, `cmp`, `rm`, `mv` and `mkdir`, so `box/tests` can put a stand-in for any of them
  first on `PATH`.
- **Its seam is for `box/tests` alone (D63)**: `AGENTSPACE_INSTALL_ONLY=sshd` runs this step
  alone, from the restore program's install to the running sshd's check, its lines and its warning
  included, and exits with its status, after emptying the warnings file as every run does; nothing
  before or after it runs, the CA check included. It reads the three staged files and
  `agentspace-sshd-restore` from the folder `install.sh` is in. `AGENTSPACE_SSHD_ROOT` names a
  folder the step puts before each of its paths: the three sshd files, the kept set, the restore
  program and `/proc/<pid>/cmdline`. The checks and the messages name the real paths. Unset or
  empty, the paths are the host's own. No unit, script or file that `sync` installs or runs sets
  either, and `install.sh`'s header comment names both.

- **Then sets up the Amazon CloudWatch agent, the pinned version with its config** (D120, D121;
  [Which CloudWatch agent a host gets](#which-cloudwatch-agent-a-host-gets)), after the SSH
  steps' closing lines and before the swap step, so an install that exits 1 at an SSH step never reaches it, and
  before this boot's patch run is started, so the patch run the install starts never holds dpkg's
  lock against it. **Its failure MUST NOT fail the install** (P4; below). The step:
  - **Reads three things, in this order:**
    1. `dpkg-query -W -f '${Status}\t${Version}\n' amazon-cloudwatch-agent`. **The pinned package
       is installed only when it prints exactly `install ok installed`, a tab and
       `1.300075.0b2061-1`**; a query that fails, a package removed with its config files left
       (`deinstall ok config-files`) and another version are each not the pinned package.
    2. Whether the record, `/etc/agentspace/cloudwatch-agent.json`, is byte for byte the staged
       `cloudwatch-agent.json` (`cmp -s`): the config applied.
    3. `systemctl is-enabled --quiet` and `systemctl is-active --quiet` on
       `amazon-cloudwatch-agent.service`, both exiting 0: the agent enabled and running.
  - **Leaves the agent alone when all three hold**: it then starts no `dpkg --print-architecture`,
    `mktemp`, `curl`, `sha256sum`, `apt-get`, `timeout` or ctl, writes nothing, and its line ends
    `(already there)`. The
    ctl's own `status` is not read: its `version` is the installed file, which dpkg-query already
    gives.
  - **Replaces another version, or installs where there is none**: it reads the architecture with
    `dpkg --print-architecture`, downloads that architecture's package into a folder `mktemp -d`
    makes, checks its SHA-256 with `sha256sum` against the pin before anything is installed, and
    then runs exactly
    `DEBIAN_FRONTEND=noninteractive apt-get install -y -q --allow-downgrades -o DPkg::Lock::Timeout=300 <folder>/amazon-cloudwatch-agent.deb`.
    `--allow-downgrades`, since another version includes a newer one. **`apt-get`, never
    `dpkg -i`**, since the boot's patch run and cloud-init can hold dpkg's lock while `sync`
    installs, and `apt-get` waits up to 300 seconds for it where `dpkg` fails at once.
  - **Applies the config when it installed the package, or when reading 2 or 3 did not hold**, with
    exactly
    `timeout -k 10 120 amazon-cloudwatch-agent-ctl -a fetch-config -m ec2 -c file:<staging>/cloudwatch-agent.json -s`,
    `<staging>` the folder `install.sh` runs from. `-s` stops the agent, enables
    `amazon-cloudwatch-agent.service` and restarts it, so the agent survives a stop and start of
    the host. **The ctl MUST be limited by `timeout -k 10 120`** (D121, as amended): TERM at 120
    seconds, and SIGKILL 10 seconds later for a ctl that ignores it, so the apply takes 130 seconds
    at most. `timeout`'s exit 124, its own for a command it stopped at the limit, and 137, a
    command killed by SIGKILL, are reported as the limit's reason below, and any other non-zero
    exit as the ctl's. **The record MUST be written only after
    the ctl exits 0** (`install -D -m 0644`, root-owned), so a failed or stopped apply is tried
    again by the next `sync`.
  - **MUST NOT put a time limit on the package's install**: no `timeout` around `apt-get` or
    `dpkg`, since a killed dpkg leaves the package database half-configured, which breaks the boot's
    patch run and every later `apt` (D121). The install is bounded only by `apt-get`'s 300-second
    wait for dpkg's lock; [sync](#sync) gives the step's worst case.
  - **Then checks** that dpkg-query prints the pinned line again, and that the unit is enabled and
    active.
  - **Prints one line on stdout**:
    `Installed: CloudWatch agent 1.300075.0b2061 sends memory and disk to CWAgent every 60 seconds (<state>)`,
    `<state>` one of `installed` (none was there), `replaced <old version>` (dpkg's version of the
    package it found), `config applied` (the package was the pinned one) and `already there`.
  - **Names every program it starts bare**, found on root's `PATH`, as it names `systemctl` and
    `sshd`: `dpkg`, `dpkg-query`, `curl`, `sha256sum`, `apt-get`, `timeout`,
    `amazon-cloudwatch-agent-ctl` (the package's link in `/usr/bin`) and `systemctl`, and the
    coreutils and diffutils it uses on files, `mktemp`, `cmp` and `install`. That is what lets
    `box/tests` put a stand-in for any of them first on `PATH` ([conformance.md, The idle check's
    test](conformance.md#the-idle-checks-test), where `install.sh`'s test is given).
  - **Catches and reports every failure of its own, and none fails the install** (P4; D121): no
    pinned package for the host's architecture, a download folder that cannot be made, a download
    that fails, a hash that differs, an `apt-get` that fails, a ctl stopped at its limit, a ctl that
    fails, a record that cannot be written, and each of the two checks after it. It stops at its
    first failure and prints one line on stderr, and no `Installed:` line:

    ```
    install.sh: warning: the CloudWatch agent was not set up: <reason>; memory is not reported, the host is usable, and the next sync tries again
    ```

    `<reason>` is one of these, in the order the step can reach them, each value in it the step's
    own (`<url>` the version-pinned URL, `<n>` the program's exit status, `<version>`
    `1.300075.0b2061`):
    - `no pinned package for architecture <arch>`, `<arch>` what `dpkg --print-architecture`
      printed, empty when it failed
    - `<url> could not be downloaded (mktemp exited <n>)`, when the download's folder cannot be made
    - `<url> could not be downloaded (curl exited <n>)`
    - `amazon-cloudwatch-agent.deb from <url> has SHA-256 <actual>, not the pinned <pinned>; it was removed and nothing was installed`
    - `apt-get exited <n> installing amazon-cloudwatch-agent <version>`
    - `amazon-cloudwatch-agent-ctl did not finish applying cloudwatch-agent.json within 120 seconds and was stopped`,
      when `timeout -k 10 120` exits 124 or 137
    - `amazon-cloudwatch-agent-ctl exited <n> applying cloudwatch-agent.json`
    - `/etc/agentspace/cloudwatch-agent.json could not be written (install exited <n>)`, the record
      named by its real path whatever file the seam names
    - `after the install, amazon-cloudwatch-agent is '<status> <version>' where 'install ok installed 1.300075.0b2061-1' was expected`,
      `<status>` and `<version>` what dpkg-query printed, its tab made a space, and
      `after the install, amazon-cloudwatch-agent is 'not installed' where 'install ok installed 1.300075.0b2061-1' was expected`
      when it printed nothing
    - `after the install, amazon-cloudwatch-agent.service is '<enabled> <active>' where 'enabled active' was expected`,
      `<enabled>` and `<active>` what `systemctl is-enabled` and `systemctl is-active` printed

    **The install's exit status MUST NOT be changed by the step**: it goes on to the patch run, and
    exits 0 when every other step succeeded. **A hash that differs installs nothing**, since the
    hash is checked before `apt-get` starts. **The downloaded file and its folder MUST be removed
    on every path**, by the install's clean-up as it exits. The step MUST NOT run under `set -e`'s
    abort: **the install calls it through one function,
    `cloudwatch_step() { install_cloudwatch || true; }`, on the host's path after the SSH steps
    and under the seam `AGENTSPACE_INSTALL_ONLY=cloudwatch` alike**, and the step tests each
    command's status itself, since a function in an `||` list runs with `set -e` off. **What the
    programs it starts print is not specified**: the step's own lines are its `Installed:` line or
    its warning.
  - **Its worst case on a host that answers is 1,030 seconds bounded (the whole download's 600, the
    lock wait's 300 and the ctl's 130), plus the package's install, which is not bounded and MUST NOT be
    stopped** ([sync](#sync) gives each part, why the install is left unbounded, and that `sync`
    has no time limit of its own over it).

- **Then makes a 2 GiB swap file at `/swapfile`, on now and at every boot, with
  `vm.swappiness` 10** (D127, part 3; E1.0-T01-S03, #0302), after the CloudWatch agent's step,
  whatever its outcome, and before this boot's patch run is started, so the patch run's upgrades
  and any reboot never overlap its making. **Its failure MUST NOT fail the install** (P4; below).
  **It makes or replaces the file only once the host's toolchain bootstrap has finished** (D132;
  E1.0-T05-S02, #0303): a new host's first `sync` comes before its bootstrap, whose Rust install
  would fill a small root with the swap file on it, so that `sync` makes nothing and `provision`'s
  `resync`, after the bootstrap, makes it ([provision](#provision), step 7).
  - **The size is one constant, `swap_bytes=2147483648`**, assigned once in `install.sh` and never
    changed by the script. **It MUST NOT be derived from the host's memory**: D127, part 1, resizes
    a host at turn boundaries, and a size from memory would remake the file at every `sync` after a
    resize. 2 GiB is the least of D127's range: swap on gp3 EBS is slow, so it is a backstop for a
    short peak, not a place to run, and more of it prolongs thrashing before the OOM killer. **It
    MUST NOT be made smaller to fit a disk**: a host with no room gets none (below). The file is
    `/swapfile`, on the root filesystem, a regular file owned by root, mode 0600.
  - **Reads four things, every time, in this order:**
    1. `/proc/swaps`, which **lists the file** when it has a line whose first field is `/swapfile`
       and whose second is `file`. A `/swapfile (deleted)` line does not list it, and another swap
       area MUST be left as it is: never turned off, and never counted toward the pin.
    2. Whether `/swapfile` is a regular file and not a symlink (`-f` and not `-L`), and if so
       `stat -c '%s %a' -- /swapfile`, its size and mode; for one that is not listed, also
       `stat -c '%u' -- /swapfile`, its owner.
    3. Whether `/etc/systemd/system/swapfile.swap` is byte for byte the staged `swapfile.swap`
       (`cmp -s`), and whether `systemctl is-enabled --quiet swapfile.swap` exits 0.
    4. Whether `/etc/sysctl.d/60-agentspace-swap.conf` is byte for byte the staged
       `60-agentspace-swap.conf` (`cmp -s`), and whether `sysctl -n vm.swappiness` prints `10`.
  - **Leaves everything alone when the file is listed, reads `2147483648 600`, the unit is as
    shipped and enabled, and the sysctl file is as shipped with swappiness 10**: it then starts no
    `df`, `swapoff`, `rm`, `fallocate`, `chmod`, `mkswap`, `swapon`, `install`,
    `systemctl daemon-reload`, `systemctl enable` or `sysctl -w`, writes nothing, and its line
    ends `(already there)`. So a host already as pinned starts only `systemctl is-enabled` and
    `sysctl -n` (and `stat` and `cmp`, which read).
  - **Makes and replaces nothing before the bootstrap has finished** (D132, the architect's pin P3
    for v1.0-T05). Its first act on the way to making or replacing the file, before the unlisted
    file's `rm`, `df`, `swapoff`, `fallocate` and every write, is `[ -f
    /var/lib/agentspace/bootstrapped ]`, the marker `box/bootstrap.sh` writes as its last act
    ([bootstrap](#bootstrap)). **When it is not a regular file, the step stops there** with its
    warning, the reason `the toolchain bootstrap has not finished on this host (no
    /var/lib/agentspace/bootstrapped), so nothing was made`, and the install still exits 0. The
    four readings, the two refusals below (a path that is not a regular file, and another user's
    file), the `already there` path and the `settings applied` rows come before that test and need
    no marker, so a host whose bootstrap never finished keeps a listed file as it is and has its
    settings put right.
  - **Otherwise acts on what it read at the path:**

    | At `/swapfile` | What the step does | `<state>` |
    |---|---|---|
    | Any making or replacing, with no `/var/lib/agentspace/bootstrapped` | Nothing: the warning, and the path left as it is (D132) | The warning |
    | Listed, 2147483648 bytes, mode not 0600 | `chmod 0600 /swapfile` in place, then the unit and the sysctl as needed | `settings applied` |
    | Listed, 2147483648 bytes, mode 0600, the unit or the sysctl not as pinned | The unit or the sysctl put right | `settings applied` |
    | Listed, another size | The disk rule, the listed file's bytes counted as freed; `timeout -k 10 60 swapoff /swapfile`; `rm -f -- /swapfile`; then made | `replaced` |
    | A regular file owned by root (uid 0), not listed | `rm -f -- /swapfile` before `df` is read: a file that is not on is not swap; then made | `made` |
    | A regular file owned by another user, not listed | Nothing: the warning, and the file left as it is (R3, A2) | The warning |
    | Nothing | Made | `made` |
    | Not a regular file: a folder, a symlink (whatever it points to), or anything else | Nothing: the warning, and the path left as it is | The warning |

  - **The small-root-disk rule** (AGENTS.md, "Growing the box's disk"): the file is made only when
    the root filesystem stays at or under 80% used with it, the line at which a host is grown.
    - It reads `df -B1 --output=used,avail /`, whose last line MUST be two decimal integers, the
      used and the available bytes; any other line is a failure. The base is
      `total = used + avail`, the base of `df`'s `Use%` and of CloudWatch's `disk_used_percent`,
      not `df`'s size, which counts the blocks reserved for root.
    - `credit` is the listed file's size when it is the one being replaced, and 0 otherwise.
    - **The file is made only when `swap_bytes <= credit`, or when
      `(used - credit + swap_bytes) * 100 <= 80 * total`**, in bash's integer arithmetic: exactly
      80% is made, and one byte past it is not.
    - **When it would cross the line, nothing is made**, no smaller file either, and the step
      prints its warning; a listed file of another size stays on. Nothing is remembered: every
      `sync` at which the file is not as pinned reads `df` again, so the first `sync` after a
      `grow` makes it. **The "already there" path MUST NOT read `df`.**
    - **Once made, the file counts as used disk**, in `df`'s `Use%`, in CloudWatch's
      `disk_used_percent`, and against the 80% grow line and the 60% floor.
  - **Makes the file with exactly these calls, in this order**, each one's output sent to
    `/dev/null`:
    1. `timeout -k 10 60 fallocate -l 2147483648 /swapfile`
    2. `chmod 0600 /swapfile`
    3. `timeout -k 10 60 mkswap /swapfile`
    4. `swapon /swapfile`, not wrapped in `timeout`

    **`fallocate`, `mkswap` and `swapoff` MUST be limited by `timeout -k 10 60`**: TERM at 60
    seconds, and SIGKILL 10 seconds later for one that ignores it. `timeout`'s exits 124 and 137
    are reported as the limit's reason below. **When `fallocate`, `chmod`, `mkswap` or `swapon`
    fails, the step runs `rm -f -- /swapfile`**, unreported, so nothing half-made is left; `swapon`
    is last, so nothing half-made is ever on, and a run killed part way leaves at most a file that
    is not listed, which the next `sync` removes.
  - **Writes and enables the unit only after `swapon` succeeds**, then the sysctl file:
    - `install -m 0644 <staging>/swapfile.swap /etc/systemd/system/swapfile.swap`, only when
      reading 3's `cmp -s` failed, followed by `systemctl daemon-reload`; then
      `systemctl enable --quiet swapfile.swap`, only when reading 3's `systemctl is-enabled --quiet`
      failed. A swap unit, not an `/etc/fstab` line: the unit's name is
      `systemd-escape -p --suffix=swap /swapfile`, and `What=` is always `/swapfile`.
    - `install -m 0644 <staging>/60-agentspace-swap.conf /etc/sysctl.d/60-agentspace-swap.conf`,
      only when reading 4's `cmp -s` failed; then `sysctl -q -w vm.swappiness=10`, only when
      reading 4's `sysctl -n vm.swappiness` did not print `10`. A second run writes and sets
      nothing.
  - **`box/system/swapfile.swap` holds exactly these bytes**, LF line endings, ending in one LF:

    ```
    # Installed by agentspace-operator sync (box/system/install.sh, D127); every sync puts it back.
    [Unit]
    Description=agentspace swap file (D127)

    [Swap]
    What=/swapfile

    [Install]
    WantedBy=swap.target
    ```

  - **`box/system/60-agentspace-swap.conf` holds exactly these bytes**, LF line endings, ending in
    one LF:

    ```
    # Installed by agentspace-operator sync (box/system/install.sh, D127); every sync puts it back.
    vm.swappiness = 10
    ```

  - **Then checks** that `/proc/swaps` lists the file, that `stat -c '%s %a'` reads
    `2147483648 600`, that `systemctl is-enabled swapfile.swap` prints `enabled`, and that
    `sysctl -n vm.swappiness` prints `10`.
  - **Prints one line on stdout**:
    `Installed: a 2 GiB swap file at /swapfile, on at every boot, swappiness 10 (<state>)`,
    `<state>` one of `made`, `replaced`, `settings applied` and `already there`, as the table and
    the readings above give it.
  - **Names every program it starts bare**, found on root's `PATH`: `df`, `fallocate`, `mkswap`,
    `swapon`, `swapoff`, `timeout`, `systemctl` and `sysctl`, and the coreutils and diffutils it
    uses on files, `stat`, `chmod`, `rm`, `cmp` and `install`, so `box/tests` can put a stand-in
    for any of them first on `PATH`.
  - **Catches and reports every failure of its own, and none fails the install** (P4). It stops at
    its first failure and prints one line on stderr, and no `Installed:` line:

    ```
    install.sh: warning: the swap file is not as pinned: <reason>; the host is usable, and the next sync tries again
    ```

    `<reason>` is one of these, in the order the step can reach them, each path named as on a host
    whatever folder the seam names, `<n>` the program's exit status. For `fallocate`, `mkswap`
    and `swapoff`, `<program> did not finish within 60 seconds and was stopped` takes the place of
    `<program> exited <n>` when `timeout` exits 124 or 137:
    - `/proc/swaps could not be read`
    - `stat exited <n> reading /swapfile`
    - `/swapfile is not a regular file, so it was left as it is`
    - `/swapfile is owned by user <uid>, not root, and is not on as swap, so it was left as it is`,
      `<uid>` the owner's number as `stat -c '%u'` printed it (R3, A2)
    - `the toolchain bootstrap has not finished on this host (no /var/lib/agentspace/bootstrapped), so nothing was made`,
      for a making or replacing on a host with no marker (D132)
    - `rm exited <n> removing /swapfile`, removing a file that is not listed, before `df`
    - `the root filesystem's use could not be read (df exited <n>)`
    - `df printed '<line>' where the root filesystem's used and available bytes were expected`,
      `<line>` `df`'s last line; a line whose used and available bytes add to 0 is one
    - `the root filesystem would be <p>% used with the swap file, past the 80% grow line, so nothing was made; grow the root volume and sync again`,
      `<p>` the ceiling of `(used - credit + swap_bytes) * 100 / total`
    - `swapoff exited <n> turning off /swapfile to replace it; it is left on`, or
      `swapoff did not finish within 60 seconds and was stopped turning off /swapfile to replace it; it is left on`
    - `rm exited <n> removing /swapfile`, removing the listed file once it is off
    - `fallocate exited <n> making /swapfile`, or
      `fallocate did not finish within 60 seconds and was stopped making /swapfile`
    - `chmod exited <n> on /swapfile`, for the new file or, in place, for a listed one
    - `mkswap exited <n> on /swapfile`, or
      `mkswap did not finish within 60 seconds and was stopped on /swapfile`
    - `swapon exited <n> on /swapfile`
    - `/etc/systemd/system/swapfile.swap could not be written (install exited <n>); swap is on until the next boot`
    - `systemctl daemon-reload exited <n>`
    - `systemctl enable swapfile.swap exited <n>; swap is on until the next boot`
    - `/etc/sysctl.d/60-agentspace-swap.conf could not be written (install exited <n>)`
    - `sysctl exited <n> setting vm.swappiness to 10`
    - `/proc/swaps could not be read`, at the check after it
    - `after the step, /swapfile is '<size> <mode> <listed|not listed>' where '2147483648 600 listed' was expected`,
      `<size> <mode>` what `stat -c '%s %a'` printed, or `missing` when `/swapfile` is not a
      regular file or `stat` fails
    - `after the step, swapfile.swap is '<state>' where 'enabled' was expected`, `<state>` what
      `systemctl is-enabled swapfile.swap` printed
    - `after the step, vm.swappiness is '<v>' where '10' was expected`, `<v>` what
      `sysctl -n vm.swappiness` printed

    **What each failure leaves**: one before the making changes nothing (but a file that is not
    listed, removed before `df`); a failed `swapoff` leaves the old file on; a failed `fallocate`,
    `chmod`, `mkswap` or `swapon` leaves no file; and from the unit's write on, swap is on and good,
    and the next `sync`'s `settings applied` finishes the rest. **The install's exit status MUST
    NOT be changed by the step**, as for the CloudWatch agent's: **the install calls it through one
    function, `swap_step() { install_swap || true; }`, on the host's path after `cloudwatch_step`
    and under the seam `AGENTSPACE_INSTALL_ONLY=swap` alike**, and the step tests each command's
    status itself. **What the programs it starts print is not specified**: the step's own lines are
    its `Installed:` line or its warning.
  - **Its seam is for `box/tests` alone (D63)**: `AGENTSPACE_INSTALL_ONLY=swap` runs the step
    alone, its line or its warning included, and exits 0 whatever the step did, with no CA check
    and no other step; and `AGENTSPACE_SWAP_ROOT`, a folder the step puts before each of its five
    paths, `/swapfile`, `/proc/swaps`, `/etc/systemd/system/swapfile.swap`,
    `/etc/sysctl.d/60-agentspace-swap.conf` and, from E1.0-T05-S02, the bootstrap's marker
    `/var/lib/agentspace/bootstrapped` (D132). `df`'s argument stays `/`, the unit's `What=` stays
    `/swapfile`, and the messages name the real paths. Unset or empty, the paths are the host's
    own. No unit, script or file that `sync` installs or runs sets either, and `install.sh`'s
    header comment names both.
  - **Its worst case on a host that answers is 210 seconds bounded**: `fallocate`, `mkswap` and,
    when it replaces a file of another size, `swapoff`, each under `timeout -k 10 60` (60 seconds,
    then 10 more before the kill; 3 × 70). `swapon`, `df`, `stat`, `rm`, `chmod`, `install`,
    `systemctl` and `sysctl` are not bounded, and each takes under a second on ext4. A host
    already as pinned starts only `systemctl is-enabled` and `sysctl -n`, and changes nothing.
  - **`agentspace-idle-check` and the guard read nothing about memory or swap**, so a host with
    swap on reads idle as before (D78; D127): the idle check counts busy CPU from `/proc/stat`,
    sessions from `ss` and `pgrep`, and the patch run from `systemctl is-active`, and the guard
    reads nothing on the host.

- **Last, starts this boot's patch run when it has not finished** (D61's change, #0163), after
  every other change and check has succeeded, the CloudWatch agent's step and the swap step
  whatever their outcomes, so an install that exits 1 starts no patch run, and the patch run's
  upgrades and any reboot never overlap the SSH steps, the agent's install or the swap file's
  making above. It prints one line:
  - **`/run/agentspace/patched` exists:** it starts nothing, and prints
    `Patch run: finished this boot; not started again`.
  - **Otherwise** it starts `agentspace-patch.service` with `systemctl start --no-block`, which
    queues the start and returns at once, so the install never waits on the patch run and a patch
    reboot never cuts it short. It prints
    `Patch run: already running this boot; not started again` when the unit was already
    activating as the install found it, since that start merges into the run under way and no
    second run begins, and otherwise
    `Patch run: started for this boot, as /run/agentspace/patched is missing`. A run that ended
    this boot without the marker, a failed one, is started again.
  - **A start that systemd refuses** exits 1 with
    `install.sh: systemd refused to start agentspace-patch.service; this boot's patch run has not started`
    on stderr.

  `sync` then waits for the marker ([The patch wait](#the-patch-wait)). **The install issues the
  same `systemctl start --no-block` whatever state it found the unit in, an `activating` one
  included**, and only its line differs: it reads the unit's state with `systemctl is-active`
  before the start, and relies on systemd to merge a start on an activating unit into the job
  under way. That merge is not probed on a host here; E0.08-T05-S01's live check is the probe
  (D61's change).

**The `Installed:` lines and the `Patch run:` line go to the host's stdout, and so to `sync`'s
stdout; the `install.sh:` lines go to stderr.** Exit 0 means everything above took effect, the
patch run's start queued when it was due, and `sync` fails on any other exit, **with these
exceptions: the CloudWatch agent's step, the swap step and the Instance Connect purge, whose
failures are their `install.sh: warning:` lines and leave the exit 0** (P4; D121; D127; D181 H4),
and the proof of life's step, the gh and git wrappers' step and the step for the check on the
board's ports, whose warnings do the same. **Those warnings are the only
`install.sh:` lines that do not mean exit 1.** The install's lines are as E0.08-T01-S05 builds
`box/system/install.sh`, the agent's step as E1.0-T00-S03 (#0287) adds it, the swap step as
E1.0-T01-S03 (#0302) adds it, the sshd step's restore program, kept set, `AllowUsers` check,
purge and running sshd's check as E1.10-T01-S02 (#0488) adds them, and the step for the check on
the board's ports as E1.13-T01-S02 (#0512) adds it.

<a id="the-boxs-files"></a>

### A Linux host's files

| Path on a Linux host | Put there by | What it is for |
|---|---|---|
| `/usr/local/sbin/agentspace-patch`, `/etc/systemd/system/agentspace-patch.service` (enabled) | `sync` | Patches the host at every boot, within the unit's own 20-minute limit (`TimeoutStartSec=20min`), and leaves the marker `up` and `sync` wait for. `sync`'s install also starts it when this boot has no marker (#0163) |
| `/run/agentspace/patched` | The patch run | Exists once this boot's patch run has finished. Removed as each run starts, and gone at every boot. `up` waits for it, and `sync` waits for it after its install |
| `/run/agentspace/last-active` | The idle check | This boot's start, the first check's time (D153 F11; D156 T8); gone at every boot, so each boot starts a fresh proof window. The `busy` file, the CPU counter of earlier releases, is no longer written |
| `/var/lib/agentspace/alive` (mode 0666, empty, made by the install and the boot unit's `agentspace-touch`) | `sync`, then every `agentspace-touch` and SSH connection | The proof file (D153 F12): only its modification time counts ([The proof of life](#the-proof-of-life)) |
| `/run/agentspace/lease-horizon` | The guard, through Run Command ([guard](#guard)) | The host's lease horizon: one line, the horizon as Unix seconds and an LF, root-owned, mode 0644 (D63). Read by the idle check alone ([The idle check and the lease horizon](#the-idle-check-and-the-lease-horizon)); gone at every boot, so a host just started has none until the next guard run (D57) |
| `/var/lib/agentspace/last-patch-reboot` | The patch run | Keeps the patch run from rebooting more than once per 15 minutes |
| `/var/lib/agentspace/bootstrapped` (root's, mode 0644, empty) | `bootstrap`, as its last act | The marker that the toolchain bootstrap finished (D132); `sync`'s swap step makes no swap file without it ([bootstrap](#bootstrap); [What sync installs](#what-sync-installs)). Kept across boots, and never removed |
| `/usr/local/bin/agentspace-tools` | `sync` | Moves the login user's toolchain forward; the patch run starts it |
| `/usr/local/sbin/agentspace-idle-check`, `/etc/systemd/system/agentspace-idle.service`, `agentspace-idle.timer` (enabled, started) | `sync` | Powers the host off when idle (D11), or once its lease horizon and the grace have passed with no session and no patch run (D57) ([The idle check and the lease horizon](#the-idle-check-and-the-lease-horizon)) |
| `/etc/agentspace/idle.conf` | `sync` | The horizon's grace, `HORIZON_GRACE_MINUTES=15` (D56, D63), alone (D156 T8: the proof stop's 60 minutes has no setting, and `IDLE_MINUTES` and `BUSY_CPU_SECONDS` are not read) |
| `/usr/local/bin/agentspace-touch`, `/etc/systemd/system/agentspace-alive.service` (enabled), `/etc/ssh/sshrc` | `sync` | The proof of life's stamp, its boot stamp and its per-connection stamp (D153 F11, F12; D156 T9, T11); a foreign `/etc/ssh/sshrc` is left as it is ([The proof of life](#the-proof-of-life)) |
| `/usr/local/sbin/agentspace-forwards` (root's, mode 0755), `/etc/systemd/system/agentspace-forwards.service` (enabled, started) | `sync` | Ends a dead ssh session that still holds the board's forwarded ports, `127.0.0.1:8811` and `127.0.0.1:53147` (D191 F1 to F6; [The board's ports](#the-boards-ports)) |
| `/usr/local/bin/localswim` | `sync` | The wrapper agents run as `localswim`; it reads the credential file |
| `/usr/local/lib/localswim/localswim` | `sync`, built on the laptop | The real localswim CLI |
| `/usr/local/bin/gh` (root's, mode 0755) | `sync` | The gh wrapper (D181 G6): when neither `GH_TOKEN` nor `GITHUB_TOKEN` is set, an empty value included, and `~/.config/agentspace/github.env` is a readable file, it sets `GH_TOKEN` from that file's first `GITHUB_TOKEN=` line, when the value is not empty, for the one run of `/usr/bin/gh` it starts, its arguments unchanged |
| `/usr/local/bin/git` (root's, mode 0755) | `sync` | The git wrapper (D181 G6): when `~/.config/agentspace/github.env` is a readable file, it starts `/usr/bin/git` with two `-c` options ahead of its arguments, which empty the credential helpers for `https://github.com` and name `/usr/local/bin/gh auth git-credential`, so git over HTTPS to `github.com` uses the project's token whatever the login user's own git configuration holds; otherwise it only starts `/usr/bin/git` |
| `/usr/local/bin/agentspace-sample`, `/usr/local/bin/agentspace-footprint` | `sync` | Measure a turn (D33) |
| `/etc/ssh/agentspace_ca.pub` | `sync` | The CA sshd trusts for user certificates |
| `/etc/ssh/sshd_config.d/50-agentspace-ca.conf` | `sync` | Trusts the CA, and closes root login (D7) |
| `/etc/ssh/sshd_config.d/51-agentspace-logins.conf` | `sync` | Exempts 127.0.0.1 from login penalties, a 30-second login grace time, a dead client dropped after about 90 seconds (D7, D12), but not while requests keep reaching the ports it forwards, which `agentspace-forwards` covers for the board's ([The board's ports](#the-boards-ports)), `AcceptEnv AGENTSPACE_NO_PROOF` (D156 T11), and `AllowUsers ubuntu`, so only `ubuntu` logs in (D181 H3) |
| `/usr/local/sbin/agentspace-sshd-restore` (mode 0755) | `sync`, before any sshd file changes | Puts the kept sshd files back, checks them with `sshd -t` and reloads `ssh.service`; run as root through Run Command when sshd refuses every login (D181 H7; [When sshd refuses every login](#when-sshd-refuses-every-login)) |
| `/var/lib/agentspace/sshd-previous/` (root's, mode 0700) | `sync`, only when it changed one of the three sshd files and `sshd -t` passed | The kept set: the CA key and drop-ins as they were before the last install that changed them, and `absent`, naming each that was missing; read by `agentspace-sshd-restore` alone, and never written by it ([What sync installs](#what-sync-installs)) |
| `/etc/environment`, its `PATH` lines | `sync` | Puts the login user's tool folders on every ssh session's `PATH` (#0166); the file's other lines are left as they are ([What sync installs](#what-sync-installs)) |
| `/opt/aws/amazon-cloudwatch-agent/` (the agent, its ctl, `bin/CWAGENT_VERSION` and its config under `etc/`), `/usr/bin/amazon-cloudwatch-agent-ctl` (a link to the ctl) | `sync`, through `apt-get`, from the pinned .deb | The Amazon CloudWatch agent, about 250 MB installed (D120, D121; [Which CloudWatch agent a host gets](#which-cloudwatch-agent-a-host-gets)). Its config under `etc/` is the ctl's translation of the record's file, and MUST NOT be edited on the host |
| `/etc/systemd/system/amazon-cloudwatch-agent.service` (enabled, started) | The package; enabled and started by the ctl's `fetch-config -s` at `sync` | Runs the agent, which sends memory, swap and the root filesystem's use to `CWAgent` every 60 seconds |
| `/etc/agentspace/cloudwatch-agent.json` | `sync`, only after the ctl applied it | The record: a copy of `box/system/cloudwatch-agent.json` as last applied, so the next `sync` leaves an applied config alone ([What sync installs](#what-sync-installs)) |
| The system user and group `cwagent` | The package, as it installs | The agent's own account, made by its `preinst` |
| `/swapfile` (root's, mode 0600, 2 GiB, on) | `sync`, once the bootstrap's marker is there and when the root filesystem stays at or under 80% used with it | The swap file (D127): 2 GiB of swap behind the host's memory, used only under memory pressure. It counts as used disk ([What sync installs](#what-sync-installs)) |
| `/etc/systemd/system/swapfile.swap` (enabled) | `sync`, only after `swapon` succeeded | Turns `/swapfile` on at every boot; a copy of `box/system/swapfile.swap` (D127) |
| `/etc/sysctl.d/60-agentspace-swap.conf` | `sync` | `vm.swappiness = 10` at every boot; a copy of `box/system/60-agentspace-swap.conf`, which `sync` also applies with `sysctl -w` when the running value is not 10 (D127) |
| `~/.config/localswim/bot.env` (login user's, mode 0600, folder 0700 when created) | The token push | The board's URL and Bot token, for the wrapper |
| `~/.config/agentspace/github.env` (login user's, mode 0600, folder 0700 when created) | The token push, when the laptop holds the project's GitHub token; removed by a push that sends none | One line, `GITHUB_TOKEN=<token>`, for the `gh` and `git` wrappers (D181 G5, G6) |
| `~/.claude/CLAUDE.md` (login user's) | `sync` | A copy of the laptop's; MUST NOT be edited on the host |
| The system time zone | The token push | The laptop's zone (D32) |
| `~/.agentspace-system/`, `~/.agentspace-localswim` (login user's) | `sync`, briefly | Staging, in the login user's home (D181 H8); removed once installed |
| A folder `mktemp -d` makes, holding `amazon-cloudwatch-agent.deb` | `sync`'s install, briefly | The agent's download, 70 to 78 MB; removed when the install exits, however the step ended |

**The credential file is read by the wrapper as shell assignments**: it exports each line for one
run of the CLI and never prints them. A value that holds a character a POSIX shell reads as syntax
(a space, a quote, `$`, a backquote or a backslash, for some) is installed as sent and then read
differently by the wrapper. **The token cannot hold one**: the push refuses any token that is not
exactly 43 characters of `A-Z`, `a-z`, `0-9`, `-` and `_` ([The Bot
credential](#the-bot-credential)), none of which a POSIX shell reads as syntax. **Nor can the
URL**: the push refuses any URL that is not exactly `http://127.0.0.1:PORT`, with `PORT` a decimal
port from 1 to 65535 ([The receipt](#the-receipt)), none of whose characters a POSIX shell reads
as syntax. Both checks close [Q9](#open-questions). The wrapper refuses with a message to stderr and exit 1 when the CLI is
not installed, when the credential file is missing, or when the board's address does not answer,
which happens whenever no connection holds the board's forwards (D12).

**The `gh` and `git` wrappers work only for a command that finds them first on `PATH`.** They are
in `/usr/local/bin`, ahead of `/usr/bin`, where the bootstrap's apt puts the real ones, on Ubuntu's
`PATH`. But **a `gh` or `git` earlier on `PATH`, such as one in `~/.local/bin`, which Ubuntu's
`~/.profile` puts first for a login shell, bypasses them**, and so does a command that names
`/usr/bin/gh` or `/usr/bin/git` itself. Such a command uses the login user's own sign-in, or none. **A wrapper prints
nothing of its own and passes the real program's exit code through**, and with no `github.env` it
only starts the real program, so a host with no project token works as before.

**Installed by `bootstrap`, not by `sync`: the toolchain** ([bootstrap](#bootstrap); D46). The
bootstrap is the repository's `box/bootstrap.sh`, run as the login user, and **MUST install**, each
only when it is missing, gh by the rule below, so that a second run is safe:
- gh, Node through fnm, Claude Code, Codex and uv, as it did before v0.07;
- **Ubuntu's `build-essential`** (gcc, for linking), and **rustup with the stable toolchain,
  `rustfmt` and `clippy`** (D38, D46).

**The bootstrap MUST install gh unless `/usr/bin/gh` is executable and GitHub's apt source file,
`/etc/apt/sources.list.d/github-cli.list`, is there** (D191 B1; E1.13-T01-S01, #0511), whatever `gh`
is on `PATH`: agentspace's wrapper in `/usr/local/bin` answers to `gh` first, so a test of `PATH`
skipped the real program on a new host, and gh is patched by apt alone, which needs that source.

**Each of the bootstrap's `apt-get` calls MUST wait up to 300 seconds for dpkg's lock**
(`-o DPkg::Lock::Timeout=300`, right after `apt-get`), as `install.sh`'s do, **and MUST NOT be
wrapped in `timeout`**: on a new host, cloud-init's first-boot packages or the boot's patch run can
still hold the lock, above all on the minimal image, and a killed dpkg leaves the package database
half-configured (D121; D183 M3; architect, 2026-12-18, for E1.11-T01-S04).

Rust is installed and not promised: the `agent-linux` profile's promise does not change
([lease-api.md, Profiles](lease-api.md#profiles); D46). The patch run's tools step
reports, and continues, when the toolchain is missing. **What the script runs to install each is
its own** (D28); the template story of v0.07 (E0.07-T01-S05) adds Rust and gcc to it.

**A new host's first boot also trusts the CA** (D44): the stack's `CaPublicKey` is installed with
its sshd drop-in by the first-boot user data, so the operator's certificate is accepted at its first
connection. `sync` then installs the CA's public key as for every host ([What sync
installs](#what-sync-installs)), replacing the first boot's copy with the derived line (D181 H1), the same bytes, which
sshd reads the same (P8).

**At every boot, the host grows its root partition and root filesystem to fill the root volume**,
before any login. That is what lets `grow` leave a stopped host, or a failed online step, to the
next boot ([grow](#grow)), and a host MUST do the same. On a Linux host it is the Ubuntu cloud
image's own boot-time setup (cloud-init's partition and filesystem growth, which run at every
boot); agentspace installs nothing for it, and the stack's first-boot user data does not
configure it.

**Disk and memory: `sync` makes a 2 GiB swap file at `/swapfile` on every Linux host whose root
filesystem would stay at or under 80% used with it** (D127; AGENTS.md, "Growing the box's disk").
It counts as used disk from then on, adds 2 GiB of swap behind the host's memory, used at
swappiness 10 only under memory pressure, and is turned on at every boot by `swapfile.swap`.
**From D132 it is made only once the host's toolchain bootstrap has finished**: a new host's root
starts at 20 GiB, its provisioning run's first `sync` prints the step's warning with the
bootstrap's reason and makes nothing, and the run's `resync` after the bootstrap makes the file.
A host made at 8 GiB before D132 usually had no room until it was grown, and each `sync` until
then prints the step's warning ([What sync installs](#what-sync-installs)).

### When sshd refuses every login

**A Linux host whose sshd refuses every login is reached through Run Command, which needs no sshd,
and `agentspace-sshd-restore` puts back the sshd files from before the last install that changed
them** (D181 H7). RFC 2119 keywords; the capitals are load-bearing.

**What locks every login out:** a set of sshd files that `sshd -t` accepts and that still refuses
everyone, so the install's transaction ([What sync installs](#what-sync-installs)) cannot catch it.
- **A wrong `AllowUsers`** in `51-agentspace-logins.conf`, or a drop-in that adds to it or
  replaces it in a `Match` block: every login is refused, Terry's own key included (H3, H6).
- **A bad CA file**, `agentspace_ca.pub` holding a key that is not the CA's: every certificate is
  refused, and so every lease's and the operator's login.
- **Any other drop-in that passed `sshd -t`** and refuses logins. For the settings the install's
  checks after the reload read (the CA, the keepalives, `AcceptEnv` and `AllowUsers`), a failed
  check runs this program itself before its exit 1, when that `sync` changed the files and so wrote
  the kept set ([What sync installs](#what-sync-installs)), so `sync` fails with the kept files back
  in place. A setting no check reads, or a failed check on a `sync` that changed no sshd file or
  found no kept set, leaves the files applied, and the next connection is refused.

**Run Command runs as root, needs no sshd, and reaches the host through its SSM agent.** The
document is `AWS-RunShellScript`, as for `up`'s patch check and the guard's horizon ([Calls by
command](#calls-by-command)). **The keeper runs it on the laptop, on Terry's word, for a host he
names**; a person MAY run it the same way. The keeper MUST NOT run it on its own reading of a
failed login, and MUST NOT run it for any other host.

1. **Reads the host's instance ID** with `agentspace-operator status -Host <project>`, adding
   `-Platform <os/arch>` for a host off `linux/arm64`, whose first report line is
   `Instance  <id>` on stderr ([status](#status)). Its `State` MUST read `running` and its `SSM`
   `online`: Run Command reaches no other host. A stopped host is started first with
   `agentspace-operator up -Host <project>` ([up](#up)), whose start and patch wait go through
   Run Command and need no sshd; its token push over SSH then fails, which fails nothing, and
   `status` is read again. A real instance ID MUST NOT be written in a card, a doc or a commit.
2. **Sends the restore**, exactly as below, `<instance-id>` the ID step 1 read and `<region>` the
   host's region, its record's `region`, `us-east-2` when it has none (D183 R1, R2). It prints
   the command's ID:

   ```
   aws ssm send-command --region <region> --instance-ids <instance-id> --document-name AWS-RunShellScript --comment "agentspace: sshd restore" --parameters commands=/usr/local/sbin/agentspace-sshd-restore --query Command.CommandId --output text
   ```

   **The shorthand `commands=` is safe here**, since the command holds no comma, bracket, quote or
   equals sign for the shorthand syntax to read. The rule that every Run Command MUST be sent as a
   JSON value of `--parameters` ([The platform seam](#the-platform-seam)) is a Windows host's, and
   this program runs on a Linux host alone.
3. **Reads the result**, `<command-id>` the ID step 2 printed, in step 2's `<region>`, until its
   status is neither `Pending`, `InProgress` nor `Delayed`. An invocation is often not readable
   for a moment after the send, so an `InvocationDoesNotExist` answer is read again a few
   seconds later:

   ```
   aws ssm get-command-invocation --region <region> --command-id <command-id> --instance-id <instance-id> --query "[Status,StandardOutputContent,StandardErrorContent]"
   ```

   An expired AWS sign-in fails either call; it is renewed with `aws login --remote`, its link
   opened in a fresh Incognito window with every other Incognito window closed first ([README,
   Rules](../README.md#rules)), and the step is run again.
4. **Checks with one ssh**: once the restore succeeded, a person, or the keeper, makes one
   connection to the host, `ssh <host alias> true` under a live lease of the project, `<host
   alias>` being `agentspace-host.<project>`, or `agentspace-host.<project>.<os>-<arch>` for a host
   off `linux/arm64` ([A host's platform and its names](#a-hosts-platform-and-its-names)). It MUST
   succeed before the host is treated as reachable again.

**What it prints:**
- **`Success`, its output
  `Restored: the sshd files from before the last install that changed them; ssh.service reloaded`**:
  the kept files are in place, `sshd -t` accepted them, and `systemctl reload-or-restart
  ssh.service` applied them (a start, for an sshd that a failed restart left stopped).
- **`Failed`, each with one line on its error output and exit 1:**
  - `agentspace-sshd-restore: no sshd files are kept in /var/lib/agentspace/sshd-previous; nothing was changed`:
    no install has changed the sshd files since the restore program was installed, so there is
    nothing to put back. It goes to Terry.
  - `agentspace-sshd-restore: sshd -t rejected the kept sshd files; put back the files that were there and did not reload ssh.service`:
    the kept set itself fails sshd's test; nothing changed. It goes to Terry.
  - `agentspace-sshd-restore: the kept sshd files could not be put in place; put back the files that were there and did not reload ssh.service`:
    a copy or a removal failed, and the files that were there are back; nothing was reloaded. It
    goes to Terry.
  - `agentspace-sshd-restore: systemctl exited <n> reloading ssh.service; the kept files are in place`:
    the kept files are on disk and accepted, but `ssh.service` did not take them. The restore MAY
    be sent once more; a second failure goes to Terry.
  - `agentspace-sshd-restore: run it as root, through Run Command or sudo`: it was not run as
    root, which Run Command always is, so it was not run through Run Command.
- **`Failed` with none of these lines**, such as a missing program on a host last synced before
  E1.10-T01-S02, or a status of `TimedOut` or `Cancelled`, goes to Terry.

**The restore goes back one change, and the next `sync` installs the repository's files again.**
The kept set is what the last install that changed the sshd files replaced, and the restore leaves
it as it is, so a second run does the same again. **So the bad set MUST be fixed in the repository,
and merged, before the next `sync` of that host**, or that `sync` installs it and locks every login
out again. That `sync` keeps the restored set as the new kept set, since it changes the files, so
the restore still works after it.

### Which CloudWatch agent a host gets

**Every host runs the Amazon CloudWatch agent, so the EC2 console's Monitoring tab shows its
memory** (D120, #0286; D121, for v1.0-T00c): EC2's own metrics come from the hypervisor, which does
not see memory, and the agent publishes it from inside the host to CloudWatch's `CWAgent`
namespace. **A host gets the agent from one version, pinned with the SHA-256 of each package it
fetches, never "the newest"**, as [Which PowerShell 7 a host gets](#which-powershell-7-a-host-gets)
pins what an install fetches (D103). A Linux host's install puts it in place at every `sync`
([What sync installs](#what-sync-installs)), and a Windows host's install at its step 10 ([What the
install does](#what-the-install-does)). RFC 2119 keywords; the capitals are load-bearing.

**The pinned version is `1.300075.0b2061`** (D121, Q1), the one Amazon's own `CWAGENT_VERSION` file
named on 2026-11-30. dpkg records the .deb as version `1.300075.0b2061-1`, the Debian revision `-1`
after it. **The packages and their SHA-256s:**

| Package | Version-pinned URL | Bytes | SHA-256 |
|---|---|---|---|
| Ubuntu arm64 .deb | `https://amazoncloudwatch-agent.s3.amazonaws.com/ubuntu/arm64/1.300075.0b2061/amazon-cloudwatch-agent.deb` | 70509136 | `05ab93819738c616baf7680693e56de0107225edb5371586b1b4d4d7042054db` |
| Ubuntu amd64 .deb | `https://amazoncloudwatch-agent.s3.amazonaws.com/ubuntu/amd64/1.300075.0b2061/amazon-cloudwatch-agent.deb` | 78128540 | `7b22430a255ebdeae68398f83b1e36d10194c5dc8824526c0d4f26ce3b6ea696` |
| Windows amd64 MSI | `https://amazoncloudwatch-agent.s3.amazonaws.com/windows/amd64/1.300075.0b2061/amazon-cloudwatch-agent.msi` | 81264640 | `139a79214b89449a80bc1f1574b04cd9f44436c33266e649720c7e928c494e24` |

Each hash was read from a download of its URL whose `<package>.sig` verified with Amazon's
published key of fingerprint `9376 16F3 450B 7D80 6CBD 9725 D581 6730 3B78 9C72`; no package is
in the repository (D121).

- **The pin is constants at the top of each install script, each assigned once and never changed
  by the script.** `box/system/install.sh` holds five shell variables: `cloudwatch_version`
  (`1.300075.0b2061`), `cloudwatch_deb_version` (`1.300075.0b2061-1`), `cloudwatch_base`
  (`https://amazoncloudwatch-agent.s3.amazonaws.com`), `cloudwatch_sha256_arm64` and
  `cloudwatch_sha256_amd64`. `box/windows/install.ps1` holds three PowerShell variables:
  `$CloudWatchAgentVersion`, `$CloudWatchAgentMsiSha256` and `$CloudWatchAgentBase`, the same
  version and base. **`bootstrap.ps1` and `bootstrap.sh` MUST NOT install the agent**: only `sync`'s
  install does. **Each OS's tests hold its script's constants to the table above**, the version and
  each hash matched by its shape first (`^1\.[0-9]+\.[0-9]+b[0-9]+$`, `^[0-9a-f]{64}$`), so the two
  scripts agree through this page and neither test reads the other OS's script.
- **The URL is built from the constants, with no API call**:
  `<base>/ubuntu/<arch>/<version>/amazon-cloudwatch-agent.deb` on Linux, `<arch>` the host's
  `dpkg --print-architecture` (`arm64` or `amd64`), and
  `<base>/windows/amd64/<version>/amazon-cloudwatch-agent.msi` on Windows. **A host MUST fetch from
  this global bucket's version-pinned path, never a `latest` path and never a region's bucket**
  (D121, Q2): `latest` moves at Amazon's next release, which would fail the hash on every host.
  Amazon's download page gives only the `latest` paths; the version-pinned path is in the same
  bucket and serves the same bytes.
- **Linux fetches with curl**, exactly
  `curl -fsSL --proto =https --tlsv1.2 --connect-timeout 20 --max-time 600 -o <file> <url>`, into a
  folder `mktemp -d` makes, removed however the step ends. **Windows fetches with exactly
  `Invoke-WebRequest @download`**, `$download` being
  `@{ UseBasicParsing = $true; Uri = $msiUrl; OutFile = $msiPath; TimeoutSec = 600 }` with
  `OperationTimeoutSeconds = 60` added only when `$PSVersionTable.PSVersion.Major -ge 7`, into
  `[IO.Path]::GetTempPath()`, with TLS 1.2 added, as `Install-AgentspacePowerShell7` does, and
  removes the file in a `finally`. **Linux's whole download MUST be limited to 600 seconds; Windows's
  connect MUST be limited to 600 seconds and, under PowerShell 7, any stall to 60, not the whole
  body, so a slow but steady Windows download finishes** (D121, as amended). A download stopped at
  its limit is a failed download, its warning's reason the download's own ([sync](#sync) gives the
  step's worst case and what each parameter bounds).
- **The SHA-256 MUST be checked before `apt-get` or `msiexec` is started**, compared with the pin
  (ignoring case on Windows). One that differs installs nothing, the file is removed, and the reason
  is `amazon-cloudwatch-agent.deb from <url> has SHA-256 <actual>, not the pinned <pinned>; it was removed and nothing was installed`
  (`amazon-cloudwatch-agent.msi` on Windows), in the warning of [What sync
  installs](#what-sync-installs).
- **The agent's version on a host is the installed `CWAGENT_VERSION` file's first line, never the
  MSI's product version**: the MSI's `ProductVersion` is `1.4.37931`, not the agent's. On Linux the
  installed package's version is read from dpkg ([What sync installs](#what-sync-installs)).

**One config file per OS, applied with the agent's own control tool, `amazon-cloudwatch-agent-ctl`**
(D120): namespace `CWAgent`, `append_dimensions` `InstanceId` alone, every 60 seconds, and nothing
else: no `logs`, no `procstat`, no `cpu`, no `aggregation_dimensions` (D121, Q4), no `region` (the
agent reads it from instance metadata) and no `run_as_user` (the package's default). **Each file
MUST be these bytes exactly, LF line endings, UTF-8 with no BOM, ending in one LF**, and each OS's
tests compare its file with its block here.

**`box/system/cloudwatch-agent.json` holds exactly these bytes**, applied from `sync`'s staging
folder and recorded at `/etc/agentspace/cloudwatch-agent.json`:

```json
{
  "agent": {
    "metrics_collection_interval": 60
  },
  "metrics": {
    "namespace": "CWAgent",
    "append_dimensions": {
      "InstanceId": "${aws:InstanceId}"
    },
    "metrics_collected": {
      "mem": {
        "measurement": ["mem_used_percent"]
      },
      "swap": {
        "measurement": ["swap_used_percent"]
      },
      "disk": {
        "resources": ["/"],
        "measurement": ["used_percent"],
        "drop_device": true
      }
    }
  }
}
```

**`box/windows/cloudwatch-agent.json` holds exactly these bytes**, applied from `sync`'s staging
folder and recorded at `C:\ProgramData\agentspace\cloudwatch-agent.json`:

```json
{
  "agent": {
    "metrics_collection_interval": 60
  },
  "metrics": {
    "namespace": "CWAgent",
    "append_dimensions": {
      "InstanceId": "${aws:InstanceId}"
    },
    "metrics_collected": {
      "Memory": {
        "measurement": ["% Committed Bytes In Use"]
      },
      "LogicalDisk": {
        "resources": ["C:"],
        "measurement": ["% Free Space"]
      }
    }
  }
}
```

- **The metrics and their dimensions, as the agent sends them:**
  - Linux `mem_used_percent` and `swap_used_percent`: `InstanceId` alone, which is what the
    console's per-instance memory view needs (D120, D121).
  - Linux `disk_used_percent`: `InstanceId`, `path` (`/`) and `fstype` (`ext4` on Ubuntu's image),
    the agent's own dimensions riding along; `drop_device` removes `device`, which Nitro renames
    across boots.
  - Windows `Memory % Committed Bytes In Use`: `InstanceId` and `objectname`. Windows
    `LogicalDisk % Free Space`: `InstanceId`, `objectname` and `instance` (`C:`).
- **Swap on a host with none**: from E1.0-T01-S03 (#0302; D127) `sync` makes a 2 GiB swap file on
  every Linux host whose root filesystem has room for it ([What sync installs](#what-sync-installs)),
  and `swap_used_percent` reports its use. A host without one has no swap: Ubuntu's EC2 image has
  none, and a host whose root has no room yet gets none until it is grown. For it the agent reports
  `swap_used_percent` 0 for a zero total. This is reasoned from the agent's library, not run; the
  architect's live check confirms it, and if no value comes, the metric is dropped from the file
  rather than worked around.
- **Both files are valid against the agent's own schema** (`amazon-cloudwatch-agent-schema.json`
  from the arm64 .deb), checked on the laptop for D121. The agent's own `config-translator` and
  `-schematest` run only on a host, so the live check is their first run.
- **The Windows ctl's behavior rests on Amazon's documentation, and no Windows host has run it
  yet** (D121, Q3): that `fetch-config -s` enables and starts the `AmazonCloudWatchAgent` service,
  and that the ctl runs under Windows PowerShell 5.1. Its text is inside the MSI's cabinet, which
  MUST NOT be extracted on the laptop (no `msiexec /a`, no Windows Installer run). The first
  Windows host made after the install is its first run (D120). The Linux ctl's behavior here is
  read from the .deb's own `amazon-cloudwatch-agent-ctl`.

**Moving the pin, to a newer version or back to an older one, is a change to the install scripts,
made by a person or an agent in a pull request the architect reviews, and never by a host**, as
[Which PowerShell 7 a host gets](#which-powershell-7-a-host-gets)'s pin moves:
- **An agentspace program MUST NOT change the pin by itself**, on a host or on the laptop.
- **The version, the Debian version, both .deb hashes, the MSI hash and this section's table MUST
  move together, in one commit.**
- **Each hash MUST come from a download of its version-pinned URL whose `.sig` verifies with
  Amazon's key of fingerprint `9376 16F3 450B 7D80 6CBD 9725 D581 6730 3B78 9C72`.** A hash taken
  from a download alone, unsigned, MUST NOT be pinned: Amazon publishes no SHA-256 file, and the
  signature is its integrity record.
- **`box/tests` and `box/windows/tests` MUST both be run with the change**, and pass, before its
  pull request is merged.
- **A moved pin is not shown working until a host's `sync` installs it and its memory reaches the
  console**, on the installed build that carries it.

### What up waits for

**`up` asks the host one question through Session Manager's Run Command, never over SSH**, because
SSH is what it is getting ready:

- **The question** is sent with the comment `agentspace up: patch check`. The host MUST answer
  with exactly one word on stdout:
  - **`patched`** when this boot's patch run has finished.
  - **`failed`** when this boot's last patch run ended without finishing (P21), and no run is
    under way and no start job queued (architect, 2026-11-21, for v0.08-T01, pin P24).
  - **`pending`** when a patch run is due or under way this boot.
  - **`unknown`** when no patch run is set up, such as before the first `sync`.

  On a Linux host the marker of a finished run is `/run/agentspace/patched`, the patch run is the
  unit `agentspace-patch.service`, enabled when set up, and the question is sent as the document
  `AWS-RunShellScript`, which runs as root. **The command answers `patched` when the marker
  exists; otherwise `failed` when the unit is in systemd's `failed` state (its `ActiveState` is
  `failed`, which `systemctl is-failed agentspace-patch.service` tests) without a start job
  queued; otherwise `pending` when the unit is enabled, and `unknown` when it is not.** One remote
  command reads the marker, the unit's state, whether a start job is queued and whether the unit
  is enabled, in that order, and prints the one word. The unit is `failed` when its script exited
  non-zero, an `apt-get` that failed among the causes, or when systemd killed it at its 20-minute
  limit (`TimeoutStartSec=20min`). **A run that asks for a reboot runs `systemctl reboot`, which
  queues the reboot and returns at once, and then exits 0**, so the unit is normally not `failed`
  across a patch reboot. **If the shutdown stops the unit before that `exit 0`**, the unit can end
  `failed`, since systemd counts no signal as a clean end of a `oneshot` unit, and a check that
  runs in the moments before the host goes down then answers `failed`. That state does not outlive
  the boot: every boot starts with the unit in no failed state, and a later boot's check reads the
  marker that boot's run writes. **A `failed` unit with a start job queued answers `pending`**, so
  a check that runs between the install's `systemctl start --no-block` and the run's start, while
  the unit still shows the earlier run's failure, never reads that failure as this run's
  (architect, 2026-11-21, for v0.08-T01, pin P24).
  The command sent MUST hold no comma, bracket or equals sign, which the AWS CLI's shorthand syntax
  for `--parameters` would split on, or MUST be passed in a form that is not split.
- **How the answer is read.** `up` polls the command's invocation once a second, for up to 20
  seconds. While its status is `Pending`, `InProgress` or `Delayed`, or the invocation cannot be
  read yet, it polls again. Any other status ends the poll, and the answer is the invocation's
  stdout, trimmed. **20 polls without an end count as `pending`.**
- **What counts as ready:** every answer but `pending`
  ([Starting a host](#starting-a-host-and-waiting-for-it) lists what that lets through).
  **`up` reads `failed` as ready, as it reads `unknown`: its wait ends, it prints `Ready: <id>`, and
  it adds no message of its own** (P21; architect, 2026-11-21, for v0.08-T01, pin P24). Before
  v0.08 a failed run
  answered `pending`, and `up` waited out its 15 minutes and failed. **The reason is what asks the
  same question once `sync`'s patch wait has gone on past a failed run**, as P21 requires, of a host
  launched less than 20 minutes ago, a new host in its provisioning run among them: `sync`'s
  read-back, whose connection waits again, the start and wait of `bootstrap` and of the resync that
  follow it, and any other command's connection. Waiting there would fail the run on the patch run's
  failure after all, which P21 forbids. `up` starts no patch run, so a wait against a failed unit
  could only run out; the next `sync` starts the run again. **From v1.08 the nested connections of
  `sync`'s rows 5 to 9 no longer ask**: they are given the instance `sync` has found ready
  ([Starting a host](#starting-a-host-and-waiting-for-it), step 2; D172 K13).
  **`sync`'s patch wait reads `failed` its own way**: it ends the wait with a warning, and is never
  read as `patched` ([The patch wait](#the-patch-wait)).
- **What the host does at boot, as far as `up` can see:** the patch unit runs once, after the
  network is up, with a 20-minute limit. It removes the marker, upgrades every package
  (`dist-upgrade`, phased updates included) and snaps, reboots at most once per 15 minutes if a
  package asks for it, moves the toolchain forward, and then writes the marker. A failed run
  writes no marker and leaves the unit `failed`, which ends `up`'s wait, as above. The unit's own
  limit, 20 minutes, is longer than `up`'s wait, so a slow run that is still working ends in `up`'s
  failure at its 15-minute deadline.
  **A run that reboots writes no marker before the reboot**; the next boot's run of the unit
  writes it.
- **`sync`'s install also starts the unit, when this boot has no marker** (D61's change, #0163;
  [What sync installs](#what-sync-installs)). That is how a host's first boot, in which the unit
  was installed too late to run, gets its patch run, and how a run that failed this boot is run
  again. `sync` then asks the same question until it is answered `patched`, or `failed`, which
  ends its wait with a warning ([The patch wait](#the-patch-wait); P21).

### Idle stop, as the laptop sees it

**From v0.08 a host is stopped three ways, and the first is the laptop's** (D56, D57, D58). The
instance's shutdown behavior is stop, so in each case a later connection starts it again while a
lease of the project on its platform is live, and not otherwise ([A host starts only for a live
lease](#a-host-starts-only-for-a-live-lease)). **All three apply to every host** (D56; Terry, 2026-11-21, closing Q9): `sync` installs
the idle check on each, the guard reads every host in `hosts.json`, and each host's stack carries
its own alarm (D44).

- **The guard stops a host its project's live leases do not explain**, a grace (15 minutes) after
  the later of its launch time and its project's last lease end ([guard](#guard); D56). It runs on
  the laptop, started by the keeper, so it needs the laptop on.
- **The host's own idle check powers it off** 60 minutes after the host's newest proof of life
  (D153 F10 to F15; D156 T8): the newest of a stamp of the proof file `/var/lib/agentspace/alive`,
  a line of any Claude Code transcript on the host and this boot's start ([The proof of
  life](#the-proof-of-life)). **An SSH or Session Manager session and CPU work no longer hold it
  off**, and the 480 minutes of D137 (60 until then) and D11's CPU reading are gone with them; a
  patch run under way still holds it. **Once its lease horizon and the grace have passed, it also
  powers off at the first check with no SSH or Session Manager session and no patch run, whatever
  its proof says** (D57; P9, architect, 2026-11-21, for v0.08-T01; [The idle check and the lease
  horizon](#the-idle-check-and-the-lease-horizon)). That is what bounds a host's cost while the
  laptop is off or asleep.
- **The stack's alarm stops it after 24 hours averaging under 1% CPU**, whatever sessions are open
  ([The stack](#the-stack); D58). It is the backstop for a host whose idle check has died, idle,
  with the laptop away.

**The CloudWatch agent MUST NOT keep a host awake** (D120): it is not a proof of life, so it never
holds off either stop, and its CPU is no longer read at all (D156 T8), so a host running nothing
but the agent reads as having no proof, and is stopped 60 minutes after its last one ([Which checks
show it](#which-checks-show-it)). The alarm's 1% of the instance's CPU over 24 hours is far above
it.

### The proof of life

**RFC 2119 keywords in this section; the capitals are load-bearing.** **A lease means a running
host** (D153), and **a host stops 60 minutes after its newest proof of life** (F10 to F15; D156
T2, T8, T9, T11). The proof is the newest of three things, which the idle check reads each run
(F11):

1. **The proof file's modification time** (F12): `/var/lib/agentspace/alive` on Linux and
   `C:\ProgramData\agentspace\alive` on Windows, a file whose content is never read or written. It
   is stamped at every boot, by every SSH connection (Linux) and by every `agentspace-touch`.
2. **The newest transcript line of any Claude Code session on the host**, subagents included, of
   any origin: the latest `"timestamp":"<t>"` in any `*.jsonl` under the host user's
   `.claude/projects` folder (`/home/ubuntu/.claude/projects`; on Windows the login user
   `agent`'s profile folder, read from the profile list), in a file modified in the last 65
   minutes. A time more than 5 minutes after now is not proof, and one up to 5 minutes after now
   counts as now. **A symlink under the folder MUST NOT be followed** on Linux, since the check
   runs as root and the folder is the user's, so a transcript reached only through one is no
   proof. **A missing folder is no transcript proof; a folder that exists and cannot be
   read, or a file that cannot, is proof now**, with `Proof unreadable: <what>` written on every
   check that counts it: to stderr, which `agentspace-idle.service` sends to the unit's journal (the
   Linux check's log; the unit sets no `StandardError`), and on Windows also to `idle.log`, since
   stderr does not reach it. A folder that stays unreadable MUST NOT hold a host up unseen until the
   horizon stop or CloudWatch's 24 hours (architect, D156 T-rulings, 7:51am Eastern, 2026-12-11). A
   host MUST NOT stop on a guess (D122). Under the Windows check's test seam no log is written.
3. **This boot's start**: the time of this boot's first check, kept in `last-active`, so a host
   just started is never stopped for want of proof (F11).

**`agentspace-touch` is the host's stamp** (F11, F12), `/usr/local/bin/agentspace-touch` on Linux
and `C:\ProgramData\agentspace\bin\agentspace-touch.ps1`, with a Git Bash shim `agentspace-touch`
beside it, on Windows. Its two forms:

- **`agentspace-touch`** sets the proof file's modification time to now and exits 0. A file that is
  missing or cannot be written gets one line on stderr and exit 1; as root on Linux it makes the
  file first, mode 0666. It prints nothing on stdout.
- **`agentspace-touch -- <command> [args...]`** stamps once, runs the command with its own stdin,
  stdout and stderr, stamps again every 300 seconds until the command exits, and exits with the
  command's exit code (127 for a command that cannot be found, 126 for one that cannot be run, and
  128 plus the signal's number for one a signal ended). A failed stamp warns once on stderr and
  never changes the exit code or stops the command. SIGTERM, SIGINT and SIGHUP are forwarded to
  the command, and nothing is left running when it exits. **A command given SIGINT ignored by its
  parent, as a background job of a non-interactive shell has it, keeps it ignored.**
- **Any other shape is a usage line on stderr and exit 2.** It prints nothing of its own on stdout
  in either form.
- **`scripts/heavy-gate.sh` runs each command under it** when it is on `PATH` (D156 T2); when it
  is not, the run goes on, and the first line of the run's `.err` is `Heavy-gate: agentspace-touch
  is not on PATH; this run ran without proof stamps.` A gate run MUST NOT fail for want of it.

**On a Linux host the install puts all of it in place** ([What sync installs](#what-sync-installs)):
the program (mode 0755), `/var/lib/agentspace/alive` (mode 0666, made empty only when missing, the
mode put right when it differs, its time never changed by the install), the unit
`/etc/systemd/system/agentspace-alive.service` (a oneshot running `agentspace-touch` at
`multi-user.target`, enabled), and `/etc/ssh/sshrc`.

- **`/etc/ssh/sshrc` stamps the proof file on every SSH connection** (D156 T9). It runs for every
  session, interactive or not, before the user's shell or command, and its stdout goes to the
  session's own stream, ahead of the command's output, where a byte would corrupt scp and sftp, so
  it MUST print nothing and MUST NOT fail the session; it exits 0 whatever the stamp did.
- **A session that carries `AGENTSPACE_NO_PROOF=1` is not stamped** (D156 T11), so the keeper's
  own proof read (E1.05-T01-S03) is not itself proof. The variable reaches sshd's session only
  because `51-agentspace-logins.conf` holds `AcceptEnv AGENTSPACE_NO_PROOF`; **`AcceptEnv`
  accumulates across the drop-ins**, so the install checks that `sshd -T` lists
  `acceptenv agentspace_no_proof` and exits 1 with `install.sh: sshd does not list AcceptEnv
  AGENTSPACE_NO_PROOF; another setting overrides 51-agentspace-logins.conf` when it does not. Only
  the value `1` withholds the stamp.
- **No agentspace path uses X11 forwarding**: the certificates the lease signs carry no
  `permit-X11-forwarding` ([lease-api.md](lease-api.md), the certificate's extensions;
  [state.md](state.md)), so `/etc/ssh/sshrc` runs in place of `xauth` and never needs to pass it
  data. sshd runs the system rc whatever `permit-user-rc` says.
- **A file already at `/etc/ssh/sshrc` that is not agentspace's is left as it is.** The file the
  install ships holds the line `# agentspace-sshrc-marker`; a file with it is agentspace's, put
  again when it differs, and any other file, a symlink and a folder included, is foreign. A foreign
  one gets `install.sh: warning: proof of life is not as pinned: /etc/ssh/sshrc is not agentspace's,
  so it was left as it was ...` on stderr and in the warnings file, the `Installed:` line says
  `but not by SSH connections (another sshrc is there)`, the boot stamp and `agentspace-touch`
  still work, and the install's exit status is unchanged. The next `sync` tries again.
- **A failure of the proof-of-life step is one warning and nothing else** (P4): the install's exit
  status is unchanged, and the host is usable.

**The step prints one line** (state: `installed`, `already there` or `replaced` for sshrc, and
`enabled` for the unit):

```
Installed: proof of life, agentspace-touch and the proof file (mode 0666), stamped at boot (enabled) and by every SSH connection (<state>)
```

**On a Windows host** the install puts `agentspace-touch.ps1` and its shim in
`C:\ProgramData\agentspace\bin` (on the machine `PATH`), makes `C:\ProgramData\agentspace\alive` when
it is missing and gives `BUILTIN\Users` write access to it, and prints `Installed: proof of life,
agentspace-touch and the proof file (users may write it), stamped at boot by the boot task`. The
boot task stamps the file at every boot ([The boot task](#the-boot-task)). **Windows has no sshrc in
v1.05-T01**: its SSH connections are not stamped by the install.

**Its seams, for `box/tests` and `box/windows/tests` alone** (D63): `AGENTSPACE_ALIVE_FILE` replaces
the proof file's path and `AGENTSPACE_TOUCH_SECONDS` the 300 seconds between stamps (a value that
is not 1 to 6 digits, or is 0, is 300), both read by `agentspace-touch`; `AGENTSPACE_ALIVE_FILE` and
`AGENTSPACE_IDLE_PROJECTS` (the projects folder) are read by the Linux idle check; and on Linux
`install.sh` reads `AGENTSPACE_ALIVE_ROOT`, a folder put before the step's four paths, with
`AGENTSPACE_INSTALL_ONLY=alive` running the step alone. **No unit, script or file that `sync`
installs sets any of them.**

### The board's ports

**RFC 2119 keywords in this section; the capitals are load-bearing.** The laptop's board connection
forwards `127.0.0.1:8811` (the board) and `127.0.0.1:53147` (its watcher's queue) to a Linux host.
**`/usr/local/sbin/agentspace-forwards` ends that connection's `sshd-session` on the host when its
client is gone**, so both ports are free for the next connection (D191 F1 to F6; #0506). It runs as
root under `agentspace-forwards.service`, which starts it at every boot and again 5 seconds after
it ends.

**Why sshd's own limit is not enough.** sshd drops a dead client about 90 seconds after it goes quiet
(`ClientAliveInterval 15`, `ClientAliveCountMax 5`), but it counts only a whole interval with nothing
to do on any of the session's sockets. Requests to the board through the dead forward are such work:
one every 3 seconds held a dead session for 6 minutes on 2026-12-22.

**What it reads.** Every 5 seconds, one run of `ss -HOtinap` over the sshd port, 22, and the two
board ports. For each board port:

- **Its holder** is the one process that listens on exactly `127.0.0.1:<port>`, which MUST be named
  `sshd-session`. A port nothing listens on is held by nothing, and prints nothing.
- **Its connection** is that process's one established connection at port 22.
- **Its silence** is that connection's `lastrcv`, the time since the host last received anything
  from the client. `ss` leaves `lastrcv` out when it is 0, so its absence beside `bytes_received`
  MUST read as just received (F2).

A session that holds both ports is judged once.

**What it does with the silence:**

| Silence | What it does |
|---|---|
| Under 30 seconds | Nothing, and forgets any probe it made |
| From 30 seconds | Probes at each look: opens one connection to the session's first held port, sends nothing and closes it. A live client answers, and the silence ends |
| From 90 seconds, once its first probe is 55 seconds old and nothing has come since | Ends the session |

- **A session MUST NOT be ended unless its first probe is at least 55 seconds old and nothing has come
  from its client since** (F3). A live session that only streams output receives nothing for minutes,
  so its silence alone proves nothing. It answers each probe, so it gets one empty connection to the
  board about every 30 seconds, and only a client that stops for about 55 seconds can be ended.
- **A session first seen at 90 seconds of silence or more**, as when the service starts, is probed
  first, so a dead one is ended about 55 seconds after the first look.
- **The end** (F4): it opens a pidfd for the process, runs `ss` once more, and sends SIGTERM through
  the pidfd only when that second read shows the same process, still named `sshd-session`, still
  listening on a board port over the same one connection, still silent for 90 seconds or more. Otherwise it
  sends nothing and prints nothing. A session still there at a later look is judged the same way
  again, and signalled again.
- **It looks sooner than 5 seconds when an end falls due sooner**, so a dead session ends as it
  reaches 90 seconds.

**Its journal**, read with `journalctl -u agentspace-forwards`. An end prints one line, with the
ports the session held:

```
Ended sshd-session <pid>: it held 127.0.0.1:8811 and 127.0.0.1:53147, and nothing had come from its client for <n> seconds.
```

**It MUST NOT act on a guess** (F5). A port it leaves prints one of these lines, and the same line for
that port again only after a look at the port has given something else:

| Line | When |
|---|---|
| `Left 127.0.0.1:<port>: it is held by <name>, not by one sshd-session.` | Another program listens there, or more than one process does. In `<name>`, a character other than a letter, a digit, `.`, `_` or `-` is shown as `?` |
| `Left 127.0.0.1:<port>: who holds it could not be read.` | `ss` named no process for the listener |
| `Left 127.0.0.1:<port>: its sshd-session has <n> connections at the sshd port, not one.` | It has none, or more than one |
| `Left 127.0.0.1:<port>: how long its client has been silent could not be read.` | `ss` gave no `bytes_received`, or a `lastrcv` that is not digits |
| `Left 127.0.0.1:<port>: sshd-session <pid> still holds it after SIGTERM, which is sent again.` | A second signal went to the same session; printed once for the session, naming its first held port |

**A look that cannot be read whole acts on nothing**, and prints one line, once until a look works or
the reason changes. The next look comes as usual:

| Line | When |
|---|---|
| `Left every port: ss exited <n>.` | `ss` failed |
| `Left every port: ss did not finish within 10 seconds.` | `ss` was ended at its limit |
| `Left every port: ss could not be started.` | `ss` is missing or cannot be run |
| `Left every port: ss printed a line that could not be read.` | A line is not in the form it knows |
| `Left every port: the look failed (<ExceptionType>).` | Anything else went wrong |

**What it MUST NOT do** (F6): write a file, make an ssh connection, stamp the proof of life, change a
setting, or signal any process but that one `sshd-session`, its own `ss` excepted, which it kills
at the 10-second limit. It leaves a session that holds neither board port to sshd's own limit.

**It takes no arguments**: any argument exits 2 with one line on stderr. **Its seams, for `box/tests`
and a trial on a private sshd alone** (D63), are read at its start:

| Variable | Replaces | Form |
|---|---|---|
| `AGENTSPACE_FORWARDS_SSHD_PORT` | 22 | One port, 1 to 65535 |
| `AGENTSPACE_FORWARDS_PORTS` | `8811 53147` | 1 to 4 distinct ports, one space between |
| `AGENTSPACE_FORWARDS_LOOK_SECONDS` | The 5 seconds between looks | Digits with an optional decimal part, over 0 and at most 5 |

- **When any is set, both port variables MUST be set**, so that no test reaches a host's real ports.
  Any other mix, or a value not of its form, exits 2 with one line on stderr before any `ss` runs.
  Unset or empty, each is its real value. The 30, 55 and 90 seconds have no seam.
- **No unit, script or file that `sync` installs sets any of them.**

### The idle check and the lease horizon

**The idle check is `/usr/local/sbin/agentspace-idle-check`, run as root by
`agentspace-idle.service`, which `agentspace-idle.timer` starts 5 minutes after boot and then 5
minutes after each run started** (`OnBootSec=5min`, `OnUnitActiveSec=5min`), each start within
`AccuracySec=30s` of its time, so the 5 minutes between checks are approximate. Each run decides once, prints one line to its journal, and either does
nothing more or powers the host off with `systemctl poweroff`. **From E1.05-T01-S02 D11's rule is
replaced by the proof stop** (D153 F14; D156 T8): 60 minutes after the host's newest proof of life,
with no setting ([The proof of life](#the-proof-of-life)); **the lease horizon's rule is unchanged**
(D57). What this section gives is the check as `box/system/agentspace-idle-check` is built; a
detail that no decision or pin fixes was confirmed as written by the architect, 2026-11-21, for
v0.08-T01, S01 batch, and is cited so.

**The horizon file is `/run/agentspace/lease-horizon`** (D63). The guard writes it to every running
host at every run, with one `ssm send-command` whose comment is `agentspace guard: lease horizon`
([guard](#guard)), and the host keeps what the last send wrote. **It holds one line: the horizon,
as a decimal count of Unix seconds, and one LF**, root-owned, mode 0644. The horizon is what the
guard sends: the later of the project's horizon and the host's launch time ([guard](#guard), step
7; [state.md, Live leases and the lease horizon](state.md#live-leases-and-the-lease-horizon)).
`/run` is cleared at every boot, so a host just started has no horizon until the next guard run.

**A horizon the check can use is the file's first line, when it is 1 to 15 decimal digits and
nothing else** (as built). **Anything else counts as no horizon file, and is ignored without a
word**: a missing file, one it cannot read, a folder at the path, an empty first line, a sign, a
space, a CR, or 16 digits or more. Lines after the first are not read.

**The one setting is read from `/etc/agentspace/idle.conf`**, as shell assignments, when it is
readable. It has a default in the check itself, used when the file is missing or does not set it
(architect, 2026-11-21, for v0.08-T01, S01 batch):

| Setting | In `idle.conf` | Default in the check | Means |
|---|---|---|---|
| `HORIZON_GRACE_MINUTES` | `15` | `15` | Minutes past the horizon before the horizon's power-off; D56's grace, a constant that `sync` installs, never a parameter of any command (D63) |

**`IDLE_MINUTES` and `BUSY_CPU_SECONDS` are gone** (D156 T8): the proof stop's window is a fixed 60
minutes and the CPU is not read. **A host synced before E1.05-T01-S02 may still hold both in its
`idle.conf`, and neither is read**: `sync` wrote `IDLE_MINUTES=480` into the file until E1.05-T02-S01
(D158 U7), and no longer does, since the file `sync` installs, `box/system/idle.conf`, holds
`HORIZON_GRACE_MINUTES` alone (D156 T8); the check ignores whatever it finds, and a host not
synced since keeps the line it has until its next `sync` replaces the file. **A `HORIZON_GRACE_MINUTES` that is not all decimal digits MUST be taken
as missing** (D138, B2; #0344): an empty one, a signed one such as `-5` or `+60`, a decimal such as
`1.5`, one with a space or text in it, so it is 15, as follows. The Windows check does the same
([The idle check on a Windows host](#the-idle-check-on-a-windows-host)).

**A `HORIZON_GRACE_MINUTES` that is not 1 to 6 decimal digits** is replaced by 15, and the check
prints `Invalid HORIZON_GRACE_MINUTES in <conf>; using 15` to stderr, where `<conf>` is the
settings file's path. It is read, and the line printed, only when there is a horizon the check can
use and no session or patch run holds the host (as built).

**Each run, in this order** (as built):
1. **Takes this boot's start**: the first line of `last-active` in the state folder, when it is 1
   to 15 decimal digits, else now, written there. `/run` is cleared at every boot, so every boot
   starts a fresh window. A time after now is taken as now.
2. **Looks for a session**: an SSH session open (an established TCP connection on port 22), or a
   Session Manager session open: a running `ssm-session-worker` that holds an established
   connection to the host's sshd, or runs a shell of its own, which is a person's Session Manager
   shell (D78; architect, 2026-11-26, for v0.12-T02, pin P6). **A worker that does neither is not a session**:
   its sshd end is gone, as sshd drops a dead client within about 90 seconds (D59), so the horizon's
   power-off comes at most one check after the last sshd login ends, whatever ended its client
   (#0195).
3. **A patch run under way holds both stops off** (`systemctl is-active --quiet
   agentspace-patch.service`): it prints `Active: Patching` and exits.
4. **The horizon stop** (D57): with no session, when there is a horizon the check can use and the
   time now, in Unix seconds, is at or after `<h>` plus 60 times `<g>`, where `<h>` is the horizon
   and `<g>` the grace (at or after is the architect's, 2026-11-21, for v0.08-T01, S01 batch), it
   prints

   ```
   Past lease horizon <h:mm><am|pm> plus <g> min with no session; powering off
   ```

   and powers the host off (P6, architect, 2026-11-21, for v0.08-T01). `<h:mm><am|pm>` is the
   horizon in the host's own zone, as `date -d @<h> +%-I:%M%P` gives it (D32: the host's zone is
   the laptop's), and `@<h>`, the horizon's seconds, when `date` cannot format it. **Its proof
   does not stop it** (D57). **A session holds this stop off, as a patch run does** (P9, architect,
   2026-11-21, for v0.08-T01; D156 T8): a power-off in the middle of an upgrade can leave dpkg
   half configured, and the patch unit's own 20-minute limit (`TimeoutStartSec=20min`) bounds
   that hold. **A session no longer holds the proof stop.**
5. **The proof stop** (D153 F14; D156 T8): the proof is the newest of this boot's start, the proof
   file's modification time and the newest transcript line ([The proof of life](#the-proof-of-life);
   a proof file or a line more than 5 minutes ahead of the clock is no proof, and one up to 5
   minutes ahead counts as now). At 60 minutes or more since the proof it prints

   ```
   No proof of life for <n> min (limit 60); powering off
   ```

   and powers the host off; below that, `Proof of life <n> min ago (limit 60)`. A transcript
   folder that cannot be read counts as proof now, with `Proof unreadable: <what>` on stderr
   and, on Windows, in `idle.log`, at every check that counts it.

**So a host left with work running on it, with the laptop away, stops no later than its horizon,
the grace and one 5-minute check after its last session and patch run end** (D57); a host with no
proof of life stops 60 minutes after the last. **The check writes nothing to the horizon file or
the proof file**, and changes nothing on the host but its own state file, `last-active`, and the
power-off.

**Its seams, for `box/tests` alone** (D63). Four environment variables replace four paths, so a
test can run the check on any machine against files of its own:

| Variable | Replaces | Default |
|---|---|---|
| `AGENTSPACE_IDLE_STATE` | The state folder, which holds `last-active` and `lease-horizon` | `/run/agentspace` |
| `AGENTSPACE_IDLE_CONF` | The settings file | `/etc/agentspace/idle.conf` |
| `AGENTSPACE_ALIVE_FILE` | The proof file | `/var/lib/agentspace/alive` |
| `AGENTSPACE_IDLE_PROJECTS` | The Claude projects folder the transcripts are read under | `/home/ubuntu/.claude/projects` |

- **No unit, script or file that `sync` installs sets any of them**, and a host MUST run the check
  with all four unset. Unset or empty, each is its default (architect, 2026-11-21, for v0.08-T01, S01 batch).
  `AGENTSPACE_PROC_STAT` and the CPU reading it served are gone (D156 T8).
- **The programs the check starts, `ss`, `pgrep`, `systemctl`, `find`, `grep` and `date` among
  them, are found on `PATH`**, so a test puts stand-ins first on it, `systemctl poweroff` among
  them; no seam variable names them (architect, 2026-11-21, for v0.08-T01, S01 batch).

## Windows hosts

**This section is the contract between the laptop and a `windows/amd64` host**, as [A Linux host as the laptop sees it](#a-linux-host-as-the-laptop-sees-it) is a Linux host's (D95 to D97). It is written so
that a builder can build the Windows host agent, `box/windows/`, and the operator's Windows seam
from this page alone: what the first boot does, what `sync`, `bootstrap`, `grow`, the push and the
guard send, what each file of `box/windows/` does on the host, and what each test stands in for.
Every rule here uses RFC 2119 keywords as the rest of the page does. **Its facts are the spike's**
([runs/e0.12-t01-s05.md](runs/e0.12-t01-s05.md), "the spike's record" below), and its heading is
pinned so other pages link to it (architect, 2026-11-26, for v0.12-T02, pin P11).

**How it fits the rest of this page.** Every command, message, exit code, lock, record and AWS call
this page states binds a Windows host as it binds a Linux one, but where a step names a Linux
host's paths or tools: there the seam's Windows column ([The platform seam](#the-platform-seam))
takes the step's place, and this section says what that step does. **The help blocks under
[Commands](#commands) are unchanged** (architect, 2026-11-26, for v0.12-T02, pin P7), so `bootstrap`'s help still
names the Linux toolchain, and this section is where its Windows meaning is written.

**How its choices are ruled.** Each choice this section makes that no decision settled is labelled
N1 to N23 and cites the pin that ruled it (architect, 2026-11-26, for v0.12-T02): N1 and N2 pin
P15, N7 pin P16 with pin P12's line ending, and every other pin P16. **Nine facts are unmeasured
and are T05-S02's to measure** ([What T05-S02
measures](#what-t05-s02-measures)), among them the desktop app's session with Git Bash, a patch
run's time on an image that is not current, whether an open SSH session survives a restart of sshd,
and how Windows PowerShell 5.1 as the login shell passes on the push's stdin.

### What a Windows host is

- **Windows Server 2025 Datacenter, Desktop Experience**, from Amazon's Full Base image (D97), on
  an `m8a` instance type (D94), with a 30 GiB root volume at its start (D97). Every instance type
  of the `m8a` ladder has a whole core per vCPU (D94). The spike's host was build 26100 and ran
  Windows PowerShell 5.1, cmd.exe and Microsoft's OpenSSH 9.5p2 for Windows, with the OpenSSH
  Server capability already on the image, stopped and set to start by hand.
- **One local user, `agent`, made by the first boot, in the Administrators group** (D95). It has a
  long random password, which is written nowhere and never read, since Windows refuses a network
  logon to a local account with an empty one; nothing logs in by password. **`agent` MUST stay in
  Administrators**: Windows Server 2025's default `sshd_config` holds
  `AllowGroups administrators "openssh users"`, so a user in neither group cannot log in at all
  (D95 as changed for v0.12-T01; the spike's finding 2). Nothing of agentspace's removes it, and a
  host where it is removed can be reached again only through Session Manager's own shell.
- **A key-based logon as `agent` is elevated**: the spike's session held the Administrators group
  enabled, the High mandatory level and all 24 of its privileges, and wrote under
  `C:\Windows\Temp` and `HKLM` (the spike's record, Question 3). So no step on the host needs a
  prompt or a `sudo`: each runs as `agent` with its full token.
- **Such a logon cannot use the Credential Manager or DPAPI**, which both refused in the spike,
  and files under `agent`'s profile persist across logins (Question 4). So sign-ins are kept as
  files in the profile, readable by `agent` and Administrators alone (Q23); the sign-in procedure
  is the README's (D52, [README, Signing in on a new
  host](../README.md#signing-in-on-a-new-host)).
- **The board reaches the host through the keeper's holder, as on Linux** (D12, D30): Microsoft's
  OpenSSH Server binds a `RemoteForward` on the host's `127.0.0.1`, owned by `sshd`, and a request
  there reached the laptop's stand-in (Question 5). So the board's URL on a Windows host is the
  laptop's `http://127.0.0.1:PORT`, unchanged.

**The Session Manager tunnel reaches sshd from `::1`, not `127.0.0.1`** (the spike's Question 8):
every accepted login's source was `::1`, and the tunnel's worker held an established pair
`[::1]:22` to `[::1]:<port>`. **Wherever a loopback address matters on a Windows host, it is
`::1` as well as `127.0.0.1`:**
- **D7's E3.01 exemption** names `127.0.0.1` alone, as `51-agentspace-logins.conf` writes it on
  Linux (`PerSourcePenaltyExemptList 127.0.0.1`). **The host's OpenSSH 9.5p2 has no
  `PerSourcePenalties`** (the spike's Question 8; architect, 2026-11-26, for v0.12-T02, spike
  ruling 2), so a Windows host's lines carry no exemption today. **A Windows host's sshd
  that knows `PerSourcePenalties` MUST exempt both `127.0.0.1` and `::1`**, or the first refused
  login through the tunnel would penalize every login, a person's included; the install adds the
  line when its sshd knows the keyword ([sshd's settings on a Windows
  host](#sshds-settings-on-a-windows-host)).
- **sshd MUST keep listening on both address families**: the agentspace lines set no
  `ListenAddress` and no `AddressFamily`. Whether the worker would fall back to IPv4 with sshd held
  to `127.0.0.1` was not tested, and the host has no inbound rule for either (D44).
- **A rule keyed on a login's source**, a `Match Address` block or an `AllowUsers agent@<address>`
  form among them, MUST name `::1` with `127.0.0.1`. The agentspace lines hold none.
- **The idle check's SSH test counts an established connection on the host's port 22 in either
  family**, and its Session Manager test a worker that is the peer of an established connection
  to sshd at `[::1]:22`, or at `127.0.0.1:22` (architect, 2026-11-26, for v0.12-T02, spike ruling
  6; [The idle check on a Windows host](#the-idle-check-on-a-windows-host)).

**The login shell is Git Bash** (D97 as changed for v0.12-T01): it is the one shell on the desktop
app's list for a Windows remote that does not limit a session's fork to its first message, and the
profile installs it for Claude Code anyway. **It is written as sshd's `DefaultShell`**, the
registry value `DefaultShell` under `HKLM:\SOFTWARE\OpenSSH`, a string (N12; architect,
2026-11-26, for v0.12-T02, pin P16):
- **`C:\Program Files\Git\bin\bash.exe` when that file exists**, Git for Windows' own launcher,
  which puts Git's tools on the session's `PATH`; **otherwise Windows PowerShell 5.1,
  `C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe`**, which every image has. **The first
  boot MUST write Windows PowerShell 5.1**, since Git is not installed yet; **the bootstrap MUST
  write Git Bash once it has installed Git for Windows**; and **every `sync`'s install MUST keep
  it** by the same rule, so the value follows Git (architect, 2026-11-26, for v0.12-T02, pin P15).
  **No `DefaultShellCommandOption` is written**: sshd's own default for each of the two shells is
  used.
- **Every operator step before the bootstrap ends MUST work under Windows PowerShell 5.1 as the
  login shell, through the encoded form** ([The remote command on
  Windows](#the-remote-command-on-windows)), **and each MUST NOT assume Git Bash or PowerShell 7**
  (architect, 2026-11-26, for v0.12-T02, pin P15, which replaces spike ruling 3's cmd.exe): the
  first connection, a provisioning run's `sync`, which comes before its `bootstrap` (D46), its
  install's first step, the push's remote half, and `bootstrap`'s own copy and run of
  `bootstrap.ps1`. Each is written below to run under Windows PowerShell 5.1, and the one step
  that names PowerShell 7 before the first `sync`, the patch check, has its empty answer read as
  [The patch run and its restart rule](#the-patch-run-and-its-restart-rule) says.
- **The fallback is Windows PowerShell 5.1 alone**: if E0.12-T05-S02's desktop-app session fails
  with Git Bash, the rule becomes Windows PowerShell 5.1's whatever is installed, and the change
  goes back to D97 first (D97). **PowerShell 7 MUST NOT be the login shell**: the app's list has
  cmd.exe, Windows PowerShell 5.1 and Git Bash, and not it (the spike's finding 3). PowerShell 7 is
  on `agent`'s `PATH` whichever shell it is (D97).
- **Every remote command the operator sends is read alike by Git Bash, Windows PowerShell 5.1 and
  cmd.exe** ([The remote command on Windows](#the-remote-command-on-windows)), so neither the
  switch nor the fallback changes anything the operator sends.
- The desktop app needs Claude Desktop v2.31226.0 or later for a Windows remote, by its
  documentation (the spike's finding 4); that is README's to say to a person.

**cmd.exe limits a command line to 8,191 characters**, and the spike's first Windows Update script,
sent as an encoded command of 9,492 characters, failed on it with "The command line is too long."
and ran nothing (finding 5). **So no remote command on a Windows host is longer than 8,191
characters, whatever the login shell is, and a longer script MUST be copied with `scp` and run
with `-File`**, as `bootstrap` and `sync` do.

### The template's Windows first boot

**The first-boot user data lives in the template, `infra/agentspace.yaml`, as a third branch of
the instance's `UserData`** (N2; architect, 2026-11-26, for v0.12-T02, pin P15). Reasons: D44
keeps one template; a stack parameter's value is limited to 4,096 bytes, and the spike's user data
was 4,514; and the user data MUST exist before the operator can first connect, since it is what
makes the host trust the CA. The template's story, E0.12-T03-S03 (#0256), builds it;
`agentspace-windows` (#0259) selects it by `HostOs` and embeds nothing; and **`box/windows/` holds
no first-boot file** (#0260), pin P9's `first-boot.ps1` being withdrawn by pin P15.
- **A new parameter, `HostOs`**, a string with the allowed values `linux` and `windows` and the
  default `linux`, picks the branch: `windows` picks the Windows branch, and `linux` keeps the two
  branches the template has, byte for byte, under `HasCaPublicKey` as today. **`HostOs` MUST
  default to `linux` and `RootVolumeGiB` to 20, a new Linux host's root** (pin P15; D132, which
  made the 8 of pin P15 20; `RootVolumeGiB`'s minimum stays 8, and an update passes neither, so
  every existing Linux stack keeps its own values).
  **Every Linux `deploy` passes no `HostOs`**, so a Linux stack keeps its first boot. A
  `deploy` passes `HostOs=windows` only when it creates a `windows/amd64` stack, and never on an
  update, so a stack keeps its value as it keeps every parameter.
- **`stack-parameters.json` naming `HostOs` is not valid**, as one naming `HostName` or
  `CaPublicKey` is not ([deploy](#deploy), step 2), since `deploy` sets it itself (N2). The message is that step's, the member named.
- **The branch is a PowerShell user data script** (`<powershell>` ... `</powershell>`), which
  EC2Launch runs once, at the first boot, under Windows PowerShell 5.1 as SYSTEM. It writes each
  step's line, with the time in UTC, to `C:\ProgramData\agentspace\first-boot.log`, so a person can
  read why a host never answered, through Session Manager's own shell. **Nothing in it runs again
  after the first boot**: every setting that matters later is set again by the install at each
  `sync`, so a change to the branch reaches new hosts alone, and an existing Windows stack's update
  with a changed branch makes CloudFormation stop and start its instance, as a changed Linux branch
  would.

**The branch MUST, in this order** (N2):
1. **Turn off Windows Update's own installs and restarts**, as [The patch run and its restart
   rule](#the-patch-run-and-its-restart-rule) says (D96 as changed for v0.12-T01; N10), so no
   restart that Windows schedules by itself can come before the bootstrap sets the same.
2. **Make `agent`**: a local user with a random password of at least 32 characters from a
   cryptographic random source, held in memory alone and never written or printed, set never to
   expire, and a member of Administrators (D95). **The password MUST hold at least one uppercase
   letter, one lowercase letter, one digit and one symbol**, so it meets Windows' default rule on
   a password's complexity whatever the random draw gave, and is still written nowhere and never
   read (architect, 2026-11-26, for v0.12-T02, pin P18). A user `agent` that already exists is left as it
   is but made a member.
3. **Make OpenSSH Server ready, by one of two paths** (architect, 2026-11-26, for v0.12-T02,
   spike ruling 1). **When the `OpenSSH.Server` capability is installed**, as on the spike's image,
   where `sshd` was present, stopped and set to start by hand: set the `sshd` service to start
   automatically, start it once, which makes its host keys and its default
   `C:\ProgramData\ssh\sshd_config`, and stop it. The spike's enable took 9 seconds. **When the
   capability is absent**: add it first, then enable and start it, and stop it, as the other path
   does. **The absent path is untested** until an image without the capability appears.
4. **Write the CA's public key** to `C:\ProgramData\ssh\agentspace_ca.pub`: `CaPublicKey` and one
   LF, with the access rules the folder gives its files. **A Windows stack's `CaPublicKey` is never
   empty**, since `deploy` passes it at every creation; the branch given an empty one logs it and
   stops before step 5, starting no sshd.
5. **Write `SshPublicKey`** to `C:\ProgramData\ssh\administrators_authorized_keys`: the key and
   one LF, with inheritance off and exactly two rules, full control for SYSTEM and for
   Administrators, since Microsoft's OpenSSH ignores that file under any other rules (N22;
   architect, 2026-11-26, for v0.12-T02, pin P16). Because
   `agent` is an administrator, that file, and not `agent`'s profile, is where sshd looks for its
   keys. It is the user's own key, kept as on Linux for D17's recovery of a host after the CA is
   replaced ([ca](#ca)).
6. **Put the agentspace lines at the top of `sshd_config`**, byte for byte as
   `box/windows/sshd_config.agentspace` holds them, by the install's edit ([sshd's settings on a
   Windows host](#sshds-settings-on-a-windows-host)), and run `sshd.exe -t`. **The template's copy
   of the lines MUST be byte for byte the file's**, a check compares them, so the first `sync`
   finds them already there and restarts no sshd. A failed test logs it and stops before step 8.
7. **Write `DefaultShell`**: Windows PowerShell 5.1's path, since Git is not installed yet
   ([What a Windows host is](#what-a-windows-host-is); pin P15).
8. **Start `sshd`**, and log the step's end.

**It installs nothing else**: PowerShell 7, Git and the tools are the install's and the
bootstrap's, so the first boot needs no download. **The branch's content was shown on a real
host by the spike's user data, and is next shown live in E0.12-T05-S02** (pin P15): that user
data made `agent`, made OpenSSH Server ready by the installed path, wrote the CA's trust and
started sshd, and from launch to the first certificate login took about 97 seconds, sshd
listening 55 seconds after launch and Session Manager online within 74 (the spike's record,
Question 1). The record shows no step 1, 5 or 7 of the list above in it.

### The remote command on Windows

**Every remote command the operator sends to a Windows host, over ssh or through Run Command's
`commands` parameter, is one line of this form** (N4; architect, 2026-11-26, for v0.12-T02, pin
P16), but the patch check's command and the guard's horizon command, which [The patch run and its
restart rule](#the-patch-run-and-its-restart-rule) and [The horizon on a Windows
host](#the-horizon-on-a-windows-host) give:

```
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand <b64>
```

- **`<b64>` is the base64 of the script's UTF-16LE bytes, with no `=`**: the script is given one or
  two spaces at its end when needed, so its byte count is a multiple of 3, and base64 then needs no
  padding. So the line holds letters, digits, spaces, `-`, `+` and `/` alone, and meets every rule
  a remote command is under: no `%`, no double quote, no control character and no trailing
  backslash ([What the laptop sends](#what-the-laptop-sends)). **The script's text is the
  operator's own** (D34); this section gives what it MUST do.
- **The whole line MUST be at most 8,191 characters**, cmd.exe's limit, so it runs whatever shell
  `DefaultShell` names; a script that would make it longer is copied with `scp` and run with
  `-File` instead. **Git Bash, Windows PowerShell 5.1 and cmd.exe each read the line the same way**,
  as one program and its arguments, since none of its characters is special to any of them.
- **`powershell` is Windows PowerShell 5.1**, found on the system `PATH` of every image. A script
  that needs PowerShell 7 starts it itself, by its full path,
  `C:\Program Files\PowerShell\7\pwsh.exe`.
- **The remote command runs in the login user's profile folder**, where sshd starts every session,
  so a path relative to the home, such as `.agentspace-system`, names the same folder to `scp` and
  to the script. The scripts use full paths, built from `$HOME`.
- **Its exit code is the script's**, and its stdout and stderr are the script's, passed through.
  **Its stdin is the ssh's**, which the push relies on: the script reads its two lines from it
  ([The token push to a Windows host](#the-token-push-to-a-windows-host)). With Git Bash as the login
  shell, `bash -c` runs the line as its one command, and the program gets the session's stdin; with
  Windows PowerShell 5.1 as the login shell, that it is passed on to a program the shell starts is
  unmeasured ([What T05-S02 measures](#what-t05-s02-measures)).

### sync on a Windows host

**`sync -Host <project> -Platform windows/amd64` runs [sync](#sync)'s steps 1 to 8, with the same
messages, exit codes and failures, through the host's alias,
`agentspace-host.<project>.windows-amd64`**, and with these differences (D96; N5; architect,
2026-11-26, for v0.12-T02, pin P16):
- **The staging folder, `<staging>`, is `.agentspace-system` in the login user's home**, which is
  `C:\Users\agent\.agentspace-system` on the spike's host. A folder in the home, and not in a
  system folder, since `scp` reaches the home by a relative path on every login shell.
- **What step 3 copies is `box/windows`**, carried in the operator as `box/system` is (D37, D96),
  written into the command's own folder as `%USERPROFILE%\.agentspace\operator\<hex>\windows`
  ([The operator's folder, one per command](#the-operators-folder-one-per-command)). `sync -All`
  writes both `system\` and `windows\` there when its hosts need both. **`box/windows/tests\` is
  never carried, written or copied**: the operator holds `box/windows`' files but its `tests\`
  folder, which runs only on the laptop ([The host agent's files](#the-host-agents-files)), so the
  staging folder never holds a `tests` entry (architect, 2026-11-27, for v0.12-T04, pin P15).
- **Step 7 builds the CLI with `GOOS=windows` and `GOARCH=amd64`** into
  `localswim-windows-amd64.exe`, and prints `Building the localswim CLI for windows/amd64...`
  (D96), once per `sync -All` for every Windows host, as [Every host at once](#every-host-at-once--all)
  says.
- **The patch wait between rows 4 and 5 is [The patch wait](#the-patch-wait)'s**, with the
  document `AWS-RunPowerShellScript`, the Windows question and the Windows messages of [the
  seam](#the-platform-seam). The deadline's message and a failed run's warning name
  `cat C:/ProgramData/agentspace/patch.log` in place of `journalctl -u agentspace-patch`:

  ```
  agentspace: <id> did not finish its patch run within 30 minutes; check: ssh agentspace-host.<project>.windows-amd64 cat C:/ProgramData/agentspace/patch.log
  agentspace: The patch run on <id> failed; sync goes on without it. Check: ssh agentspace-host.<project>.windows-amd64 cat C:/ProgramData/agentspace/patch.log
  ```

**Its ssh and scp calls, in order**, each started as [sync](#sync)'s are, through the host's
alias, written `<alias>` below; `<remote command>` is the form of [The remote command on
Windows](#the-remote-command-on-windows), and `<home>` is the login user's profile folder on the
host:

| # | When | Program and arguments | The remote step MUST, on the host |
|---|---|---|---|
| 1 | Always | `ssh -o ClearAllForwardings=yes <alias> <remote command>` | Remove `<home>\.agentspace-system` and everything in it. A folder that is not there is not an error. Exit 0 only when it is gone |
| 2 | Always | `scp -o ClearAllForwardings=yes -q -r %USERPROFILE%\.agentspace\operator\<hex>\windows <alias>:.agentspace-system` | Nothing: a copy |
| 3 | Always | `scp -o ClearAllForwardings=yes -q %USERPROFILE%\.agentspace\operator\<hex>\agentspace_ca.pub <alias>:.agentspace-system/agentspace_ca.pub` | Nothing: a copy |
| 4 | Always | `ssh -o ClearAllForwardings=yes <alias> <remote command>` | Run `<home>\.agentspace-system\install.ps1` under Windows PowerShell 5.1 with `-File`, never prompting ([What the install does](#what-the-install-does)); then, only if it exited 0, remove `<home>\.agentspace-system`. Exit with the install's status, or the removal's |
| 5 | `CLAUDE.md` exists | `ssh -o ClearAllForwardings=yes <alias> <remote command>` | Make sure `<home>\.claude` exists. A folder already there is not an error, and its access rules are left as they are; a new one takes its parent's |
| 6 | `CLAUDE.md` exists | `scp -o ClearAllForwardings=yes -q %USERPROFILE%\.claude\CLAUDE.md <alias>:.claude/CLAUDE.md` | Nothing: a copy, to `<home>\.claude\CLAUDE.md` (D96) |
| 7 | The CLI was built | `scp -o ClearAllForwardings=yes -q %USERPROFILE%\.agentspace\operator\<hex>\localswim-windows-amd64.exe <alias>:.agentspace-localswim.exe` | Nothing: a copy |
| 8 | The CLI was built | `ssh -o ClearAllForwardings=yes <alias> <remote command>` | Install `<home>\.agentspace-localswim.exe` as `C:\ProgramData\agentspace\localswim\localswim.exe`, creating the folder; **a copy that is running is moved aside first**, to `localswim.exe.old` in the same folder, since Windows refuses to replace a running program but lets it be renamed, and `localswim.exe.old` is removed when it can be, its failure ignored. Then, only if the install succeeded, remove the staged copy. Exit non-zero if either failed |
| 9 | Always | The push's ssh ([The token push to a Windows host](#the-token-push-to-a-windows-host)) | That section's remote half |

**So a Windows `sync` starts as many ssh and scp processes as a Linux one**, five to nine, and the
rules under [sync](#sync)'s table on exit codes, row 5's unchecked folder step and the patch wait's
place bind each row here as they bind Linux's.

### What the install does

**`install.ps1` is `sync`'s installer, the counterpart of `install.sh`**, run by row 4 as `agent`,
elevated. **It starts under Windows PowerShell 5.1, puts PowerShell 7 in place when it is missing,
and runs the rest of itself under PowerShell 7** (N1; architect, 2026-11-26, for v0.12-T02, pin
P15). Reason: a
provisioning run makes a host with `sync` before `bootstrap` (D46's order, [provision](#provision)),
so a new host's first `sync` finds no PowerShell 7, while D96 runs everything after the first boot
and the bootstrap under it; so the install, which always runs, puts it there, and the bootstrap
still installs it on a host that lacks it. The install, in this order:

1. **Under Windows PowerShell 5.1, when `C:\Program Files\PowerShell\7\pwsh.exe` is missing**:
   installs PowerShell 7 from the one release the host agent's files pin, its x64 MSI with its
   SHA-256 checked before it runs ([Which PowerShell 7 a host gets](#which-powershell-7-a-host-gets);
   D103), quietly, for every user and onto the system `PATH`, prints
   `Installed: PowerShell 7 (<version>)`, `<version>` the pinned one, then runs itself again under
   PowerShell 7 with the same arguments, and exits with that run's status. **The re-run MUST start PowerShell 7 by its full
   path, `C:\Program Files\PowerShell\7\pwsh.exe`, never `pwsh` by name** (architect, 2026-11-26,
   for v0.12-T02, pin P18): sshd, a service started before the install, keeps its old `PATH` for
   the session that runs it. **Already under PowerShell 7, or with it present**,
   it goes on under PowerShell 7, and the PowerShell 7 in place is kept, whatever its version. A
   download, a hash or an install that fails exits 1 with
   `install.ps1: PowerShell 7 could not be installed: <error>` on stderr, `<error>` as [Which
   PowerShell 7 a host gets](#which-powershell-7-a-host-gets) gives it, and installs nothing.
2. **Fails at once if `agentspace_ca.pub` is missing or empty** beside itself, with
   `install.ps1: agentspace_ca.pub is missing; run agentspace-operator sync, which sends it` on
   stderr and exit 1, as `install.sh` does. **It also fails at once unless the file is exactly one
   `ssh-ed25519` key on one line** (D181 H2), by the same rules as `install.sh`'s (one line and
   one LF, no CR, `ssh-ed25519` and the base64 and nothing else, and `ssh-keygen -l -f` exiting 0
   with one line, run as `C:\Windows\System32\OpenSSH\ssh-keygen.exe`, never `ssh-keygen` by name),
   with `install.ps1: agentspace_ca.pub is not one ssh-ed25519 key on one line; run
   agentspace-operator sync, which sends the CA's key alone` on stderr and exit 1. Step 9 makes
   the same check on the file before it writes anything, so it holds under the sshd-config seam
   too, where the same `ssh-keygen.exe` reads only the seam's file.
3. **Makes `C:\ProgramData\agentspace\` with its own access rules**: inheritance off, full control
   for SYSTEM and Administrators, and read and execute for Users, so no account but an
   administrator can change a script that SYSTEM runs. A folder that exists gets the same rules
   again. It holds `bin\`, `localswim\` and every file of [The host agent's files](#the-host-agents-files).
4. **Installs the host agent's files** from beside itself into that folder, replacing each, and
   writes `idle.conf` only when the file there differs. Each replaced file is written whole to a
   temporary name in its folder and renamed over the old one. **It then makes
   `C:\ProgramData\agentspace\alive` when it is missing, with an access rule that lets `BUILTIN\Users`
   (S-1-5-32-545) write it** (D153 F12; D156 T9), so an agent that is not an Administrator can stamp
   it, and prints `Installed: proof of life, agentspace-touch and the proof file (users may write it),
   stamped at boot by the boot task` ([The proof of life](#the-proof-of-life)).
5. **Turns off Windows Update's own installs and restarts again** ([The patch run and its restart
   rule](#the-patch-run-and-its-restart-rule)), so a host whose policy was changed by hand gets it
   back at its next `sync`.
6. **Puts the tool folders on the machine `PATH`** (N15, #0166's twin): `C:\ProgramData\agentspace\bin`,
   then `agent`'s `.local\bin` and `AppData\Roaming\npm` under the profile folder that Windows'
   profile list records for `agent`, each appended when it is not already an entry, compared
   without regard to case and to a trailing `\`; every other entry is kept as it was, in its order.
   It prints `Installed: the machine PATH holds agentspace's and agent's tool folders (added)`, or
   `(already there)` when it changed nothing. It takes effect for sessions that start after it.
7. **Applies `DefaultShell`'s rule** ([What a Windows host is](#what-a-windows-host-is)), and prints
   `Installed: the login shell is <path>`.
8. **Registers the scheduled tasks** of [The host agent's tasks](#the-host-agents-tasks), replacing
   each one that exists, and prints
   `Installed: idle check (task <state>), patch at boot (task <state>)`, each `<state>` as Task
   Scheduler reports it.
9. **Installs the CA's public key and the agentspace lines of `sshd_config` as one transaction**
   ([sshd's settings on a Windows host](#sshds-settings-on-a-windows-host)), and checks sshd's
   effective settings, with that section's lines.
10. **Sets up the Amazon CloudWatch agent, the pinned version with its config** (D120, D121;
    [Which CloudWatch agent a host gets](#which-cloudwatch-agent-a-host-gets)), the twin of
    `install.sh`'s step ([What sync installs](#what-sync-installs)). **Its failure MUST NOT fail
    the install** (P4). It runs under PowerShell 7, and its code MUST be Windows PowerShell 5.1
    syntax, since the whole file is parsed by 5.1. **Its work is one function,
    `Install-AgentspaceCloudWatchAgent`, which takes every path, program and name as a parameter
    and reads the state itself, through `Get-AgentspaceCloudWatchState`** (D121, option A; [The
    tests' seams](#the-tests-seams)). **The script MUST call it once, with exactly these 12
    arguments, in this order**, the last two the ctl's limit and the service's wait:

    ```
    Install-AgentspaceCloudWatchAgent $CloudWatchAgentVersion $CloudWatchAgentMsiSha256 $CloudWatchAgentBase (Join-Path $PSScriptRoot 'cloudwatch-agent.json') $cloudWatchRecord $cloudWatchMsiexec $powershell51Path $cloudWatchCtl $cloudWatchVersionFile $cloudWatchService $cloudWatchCtlLimitSeconds $cloudWatchServiceWaitSeconds
    ```

    Each is one top-level constant of `install.ps1`, assigned once: `$cloudWatchRecord`
    `C:\ProgramData\agentspace\cloudwatch-agent.json`, `$cloudWatchMsiexec`
    `C:\Windows\System32\msiexec.exe`, `$powershell51Path`
    `C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe`, `$cloudWatchCtl`
    `C:\Program Files\Amazon\AmazonCloudWatchAgent\amazon-cloudwatch-agent-ctl.ps1`,
    `$cloudWatchVersionFile` `C:\Program Files\Amazon\AmazonCloudWatchAgent\CWAGENT_VERSION`,
    `$cloudWatchService` `AmazonCloudWatchAgent`, `$cloudWatchCtlLimitSeconds` `120` and
    `$cloudWatchServiceWaitSeconds` `30`. **The
    function MUST NOT name a URL, program, path or service of its own**: the script's one call is
    the only place the real ones reach it. The step:
    - **Refuses at once when the staged `cloudwatch-agent.json` is missing beside `install.ps1`**,
      before it reads anything else.
    - **Reads three things, through `Get-AgentspaceCloudWatchState`**, which takes the version
      file's path and the service's name: `CWAGENT_VERSION`'s first line, trimmed, equal to the
      pinned version (never the MSI's product version, which is not the agent's); the record,
      byte for byte the staged `cloudwatch-agent.json`; and `Get-Service` of the service,
      `Running` with `StartType` `Automatic`. A version file or a service that is not there reads
      as none and `missing`.
    - **Leaves the agent alone when all three hold**: no download, no `msiexec`, no ctl, nothing
      written, and its line ends `(already there)`.
    - **Replaces another version, or installs where there is none**: downloads the MSI into
      `[IO.Path]::GetTempPath()` with exactly `Invoke-WebRequest @download`, splatting
      `$download = @{ UseBasicParsing = $true; Uri = $msiUrl; OutFile = $msiPath; TimeoutSec = 600 }`,
      to which `if ($PSVersionTable.PSVersion.Major -ge 7) { $download['OperationTimeoutSeconds'] = 60 }`
      adds the stall limit (D121, as amended). On a host the step runs under PowerShell 7, so the
      connect is bounded at 600 seconds and any stall at 60, not the whole body: a slow but steady
      download finishes. Windows PowerShell 5.1 has no `-OperationTimeoutSeconds`, and binding it
      there would fail at run time, so it is added only under 7, by splatting, which 5.1 parses.
      Then the step checks its SHA-256 against the pin before `msiexec` sees it, then runs
      `C:\Windows\System32\msiexec.exe /i <file> /qn /norestart` through
      `Invoke-AgentspaceProgram`, exit 0 or 3010 meaning success. The MSI's major upgrade removes
      any installed version, older or newer, first. The file is removed in a `finally`, whatever
      happens. **`msiexec` MUST be waited for with no limit and MUST NOT be stopped** (D121):
      killing the `msiexec` client does not stop the Windows Installer service's install, so a
      limit there would be a false bound.
    - **Applies the config when it installed the package, or when the record or the service did
      not hold**, with
      `C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "C:\Program Files\Amazon\AmazonCloudWatchAgent\amazon-cloudwatch-agent-ctl.ps1" -a fetch-config -m ec2 -s -c file:<staging>\cloudwatch-agent.json`,
      `<staging>` the folder `install.ps1` runs from (Amazon's form; D121, Q3). **The ctl MUST be
      limited to `$cloudWatchCtlLimitSeconds`, 120 seconds** (D121, as amended): it is run by
      `Invoke-AgentspaceProgramLimited`, which waits that long for it and, past that, stops its
      process tree with `& $taskkill /T /F /PID $process.Id`, `$taskkill` exactly
      `Join-Path ([Environment]::GetFolderPath('System')) 'taskkill.exe'`, never `taskkill` by
      name, then waits up to 10 seconds more for it to end. Stopping it is safe: the record is not
      written, so the next `sync` applies again. **The ctl's stdout and stderr MUST be drained to
      nothing** (D121, as amended at the review), as Linux sends them to `/dev/null`:
      `Invoke-AgentspaceProgramLimited` sets `RedirectStandardOutput` and `RedirectStandardError`
      and calls `BeginOutputReadLine()` and `BeginErrorReadLine()` with no handler, in Windows
      PowerShell 5.1's syntax, so the ctl's output reaches neither of `install.ps1`'s streams and a
      full pipe never stops it. Its success puts nothing on `sync`'s stdout, and its failure puts the
      step's one warning line alone on stderr.
    - **Then, when the service's start type is not `Automatic`, runs `Set-Service -Name <service>
      -StartupType Automatic`**, since the MSI's start type is the only one Amazon's package sets
      and the agent MUST survive a stop and start of the host.
    - **Then waits for the service to read `Running`, at most `$cloudWatchServiceWaitSeconds`, 30
      seconds** (D121, as amended at the review), with
      `$service.WaitForStatus('Running', [TimeSpan]::FromSeconds($ServiceWaitSeconds))` on the
      object `Get-Service` returns, in a `try` whose `catch` does nothing, since the ctl's `-s` can
      leave it still starting. A wait that runs out is no failure of its own: past it the check
      below gives its "after the install" reason, naming the service's state.
    - **Then checks** that `CWAGENT_VERSION` is the pinned version and that the service is
      `Running` and `Automatic`. **The record MUST be written only after that check passes**, so a
      failure anywhere before it is tried again by the next `sync` (stricter than the twin on
      Linux, whose record is written before its check; D121, accepted).
    - **Prints the same line as Linux's** on stdout:
      `Installed: CloudWatch agent 1.300075.0b2061 sends memory and disk to CWAgent every 60 seconds (<state>)`.
    - **Catches every failure of its own, and none fails the install**: it stops at its first
      failure and prints one line on stderr, and no `Installed:` line:
      `install.ps1: warning: the CloudWatch agent was not set up: <reason>; memory is not reported, the host is usable, and the next sync tries again`.
      `<reason>` is one of these, in the order the step can reach them (`<url>` the version-pinned
      URL, `<n>` the program's exit code, `<version>` `1.300075.0b2061`):
      - `cloudwatch-agent.json is missing beside install.ps1; run agentspace-operator sync, which sends it`
      - `<url> could not be downloaded (<the download's own error>)`, a connect stopped at its 600
        seconds and a stall stopped at its 60 included
      - `amazon-cloudwatch-agent.msi from <url> has SHA-256 <actual>, not the pinned <pinned>; it was removed and nothing was installed`,
        `<actual>` in lower case
      - `msiexec exited <n> installing amazon-cloudwatch-agent <version>`, for any exit but 0 and
        3010
      - `amazon-cloudwatch-agent-ctl did not finish applying cloudwatch-agent.json within 120 seconds and was stopped`
      - `amazon-cloudwatch-agent-ctl exited <n> applying cloudwatch-agent.json`
      - `the service AmazonCloudWatchAgent could not be set to start automatically (<error>)`,
        `<error>` `Set-Service`'s own message
      - `after the install, no CWAGENT_VERSION where 1.300075.0b2061 was expected`, or
        `after the install, CWAGENT_VERSION <found> where 1.300075.0b2061 was expected`
      - `after the install, the service AmazonCloudWatchAgent is <status> with start type <start type> where Running and Automatic was expected`,
        `missing` for each when there is no such service
      - PowerShell's own message, for an error the step does not word itself, such as the
        record's copy failing

      The install goes on to step 11, and its exit status is unchanged by the step.
    - **Rests on Amazon's documentation for the ctl, and no Windows host has run it yet** (D121,
      Q3; [Which CloudWatch agent a host gets](#which-cloudwatch-agent-a-host-gets)). Its worst
      case, about 760 seconds bounded (the connect's 600, the ctl's 120, about 10 for the ctl's
      stop and the service's 30), plus a download's steady transfer and the package's install,
      neither of the last two bounded, is in [sync](#sync).
11. **Last, starts this boot's patch run when it has not finished** (#0163's twin), after every
    other step has succeeded, the CloudWatch agent's step whatever its outcome, with
    `Start-ScheduledTask` on the patch task, which returns at once.
    It prints one line, as `install.sh` does:
    - `Patch run: finished this boot; not started again`, when `C:\ProgramData\agentspace\patched`
      exists and was written this boot;
    - `Patch run: already running this boot; not started again`, when the task is running or
      queued, which a second start does not change;
    - Otherwise `Patch run: started for this boot, as C:\ProgramData\agentspace\patched is missing`,
      a run that failed this boot included. A start Task Scheduler refuses exits 1 with
      `install.ps1: Task Scheduler refused to start agentspace-patch; this boot's patch run has not started`.

**The `Installed:` and `Patch run:` lines go to stdout, and every `install.ps1:` line to stderr.**
Exit 0 means every step took effect, but step 10, whose failure is its `install.ps1: warning:` line
and leaves the exit 0 (P4). **It never asks for input and never restarts the host.** Its
seams for the tests are [The tests' seams](#the-tests-seams)'.

### The host agent's files

**`box/windows/` holds these files, one per duty of D96's table, and no first-boot file** (D96,
D101; architect, 2026-11-26, for v0.12-T02, pin P9 as pin P15 changes it, and pin P16 for N6, N13
and N14). The architect makes each a placeholder before T03, and
E0.12-T03-S07 builds them. Every `.ps1` file but `bootstrap.ps1` and `localswim.ps1` runs under
PowerShell 7 alone; those two, and the first step of `install.ps1`, run under Windows PowerShell
5.1 as well.

| File in `box/windows/` | Installed on the host as | Run | What it is for |
|---|---|---|---|
| `bootstrap.ps1` | Not installed: `bootstrap` copies it, runs it and removes it | By `bootstrap`, as `agent`, under Windows PowerShell 5.1 | The toolchain, by winget or each tool's own installer ([The tools](#the-tools)), and `DefaultShell` once Git is in place. Safe to run again |
| `install.ps1` | Not installed: run from the staging folder | By `sync`'s row 4, as `agent` | [What the install does](#what-the-install-does) |
| `agentspace-boot.ps1` | `C:\ProgramData\agentspace\agentspace-boot.ps1` | At every boot, by its task, as SYSTEM | Removes this boot's state files left by the last boot, grows `C:` to fill its volume, starts the patch task, then stamps the proof of life ([The boot task](#the-boot-task)) |
| `agentspace-patch.ps1` | `C:\ProgramData\agentspace\agentspace-patch.ps1` | By its task, as SYSTEM, at each boot and when the install starts it | Windows Update through the Windows Update Agent's API, the restart rule, then the tools ([The patch run and its restart rule](#the-patch-run-and-its-restart-rule)) |
| `agentspace-patch-check.ps1` | `C:\ProgramData\agentspace\agentspace-patch-check.ps1` | By Run Command, as SYSTEM, for `up`'s and `sync`'s patch check | Prints one word: `patched`, `failed`, `pending` or `unknown` (N6) |
| `agentspace-idle-check.ps1` | `C:\ProgramData\agentspace\agentspace-idle-check.ps1` | Every 5 minutes, by its task, as SYSTEM | The proof stop, D57's horizon stop and D78's sessions ([The idle check on a Windows host](#the-idle-check-on-a-windows-host)) |
| `agentspace-tools.ps1` | `C:\ProgramData\agentspace\agentspace-tools.ps1` | By the patch run, as SYSTEM | Moves the tools forward, best effort ([The tools](#the-tools)) |
| `localswim.ps1` | `C:\ProgramData\agentspace\bin\localswim.ps1` | By an agent, as `agent`, from PowerShell | The board's wrapper (D96) ([The board's wrapper](#the-boards-wrapper)) |
| `localswim` | `C:\ProgramData\agentspace\bin\localswim` | By an agent, as `agent`, from Git Bash | A bash script that runs `localswim.ps1` (N13) |
| `agentspace-touch.ps1` | `C:\ProgramData\agentspace\bin\agentspace-touch.ps1` | By an agent, as `agent`, from PowerShell, or by a script | Stamps the proof of life, alone or around a command ([The proof of life](#the-proof-of-life)); runs under Windows PowerShell 5.1 and PowerShell 7 alike |
| `agentspace-touch` | `C:\ProgramData\agentspace\bin\agentspace-touch` | By an agent, as `agent`, from Git Bash | A bash script that runs `agentspace-touch.ps1`, as `localswim` runs its wrapper; LF line endings alone |
| `sshd_config.agentspace` | Its lines, at the top of `C:\ProgramData\ssh\sshd_config` | Read by the install and copied by the template | The agentspace lines of sshd's settings (D7, D96) |
| `idle.conf` | `C:\ProgramData\agentspace\idle.conf` | Read by the idle check | The horizon's grace, as Linux's, alone: `HORIZON_GRACE_MINUTES=15` (N14; D156 T8 removed `IDLE_MINUTES` and `BUSY_CPU_SECONDS`) |
| `cloudwatch-agent.json` | Applied from the staging folder by the agent's ctl, then copied to `C:\ProgramData\agentspace\cloudwatch-agent.json` as the record | By the install's step 10 | The CloudWatch agent's config: `Memory % Committed Bytes In Use` and `C:`'s `LogicalDisk % Free Space` to `CWAgent` every 60 seconds (D120; [Which CloudWatch agent a host gets](#which-cloudwatch-agent-a-host-gets)), its bytes that section's block |
| `tests\test-agentspace-idle-check.ps1`, `tests\test-agentspace-install.ps1`, `tests\test-agentspace-patch.ps1`, `tests\test-agentspace-boot.ps1`, `tests\test-agentspace-patch-check.ps1` (the last two architect, 2026-11-26, for v0.12-T02, pin P17), `tests\test-agentspace-touch.ps1` (E1.05-T01-S02) | Not installed | On the laptop, under PowerShell 7, in a conformance-harness home (D96) | [The tests' seams](#the-tests-seams) |

**Three files are added to the dev lead's draft list, each with its reason** (N6, N13, N14):
`agentspace-patch-check.ps1`, since an answer needs a branch, which a file on the host holds and
its test runs through its seam (architect, 2026-11-26, for v0.12-T02, pin P17); `localswim`, since an agent's Bash tool on Windows runs Git Bash, which cannot run a
`.ps1` file by its name; and `idle.conf`, which Linux has in `box/system`. **`localswim` and
`agentspace-touch` MUST hold LF line endings alone**, which bash needs; every other file's line endings are free, since the
install writes `sshd_config`'s lines with its own.

**The host's other files**, which no `box/windows` file is:

| Path on the host | Put there by | What it is for |
|---|---|---|
| `C:\ProgramData\agentspace\lease-horizon` | The guard, through Run Command | The lease horizon ([The horizon on a Windows host](#the-horizon-on-a-windows-host)) |
| `C:\ProgramData\agentspace\patched`, `patch-failed` | The patch run | This boot's run finished, or failed |
| `C:\ProgramData\agentspace\last-active` | The idle check | This boot's start, the first check's time (D156 T8); the `busy` file of earlier releases is no longer written, and the boot task still removes one left |
| `C:\ProgramData\agentspace\alive` (empty; `BUILTIN\Users` may write it) | The install, then the boot task and every `agentspace-touch` | The proof file (D153 F12) ([The proof of life](#the-proof-of-life)) |
| `C:\ProgramData\agentspace\last-patch-reboot` | The patch run | Keeps the patch run from restarting more than once per 15 minutes; kept across boots |
| `C:\ProgramData\agentspace\first-boot.log`, `boot.log`, `patch.log`, `idle.log` | The first boot, the boot task, the patch run, the idle check | Each one's lines, with the time in UTC (N18) |
| `C:\ProgramData\agentspace\localswim\localswim.exe` | `sync`, built on the laptop | The real localswim CLI for `windows/amd64` |
| `C:\ProgramData\ssh\agentspace_ca.pub` | The first boot, then `sync` | The CA sshd trusts for user certificates |
| `C:\ProgramData\ssh\administrators_authorized_keys` | The first boot | The user's own key, for the CA's recovery |
| `<home>\.config\localswim\bot.env` | The token push | The board's URL and Bot token, readable by `agent` and Administrators alone (D96) |
| `<home>\.claude\CLAUDE.md` | `sync` | A copy of the laptop's; MUST NOT be edited on the host (D96) |
| The system time zone | The token push | The laptop's Windows zone (D96) |
| `C:\Program Files\Amazon\AmazonCloudWatchAgent\` (the agent, its ctl `amazon-cloudwatch-agent-ctl.ps1` and `CWAGENT_VERSION`) | `sync`'s install, step 10, through `msiexec` | The Amazon CloudWatch agent (D120, D121) |
| `C:\ProgramData\Amazon\AmazonCloudWatchAgent\` | The MSI, then the ctl | The agent's own config, the ctl's translation of the record's file; MUST NOT be edited on the host |
| The service `AmazonCloudWatchAgent` (LocalSystem, automatic, running) | The MSI; started by the ctl's `fetch-config -s`, and set to automatic by step 10 when it is not | Runs the agent |
| `C:\ProgramData\agentspace\cloudwatch-agent.json` | `sync`'s install, step 10, only after the check after the install passed: the version pinned and the service running and automatic | The record: `box/windows/cloudwatch-agent.json` as last applied, so the next `sync` leaves an applied config alone |
| `amazon-cloudwatch-agent.msi` in the temporary folder | `sync`'s install, step 10, briefly | The agent's download, about 81 MB; removed whatever happens next |

- **The state files are this boot's alone**, as Linux keeps them in `/run`: the boot task removes
  `lease-horizon`, `patched`, `patch-failed`, `last-active` and `busy` at every boot. **Every reader
  also treats one of them last written before this boot's start as missing** (N7; architect,
  2026-11-26, for v0.12-T02, pin P16), so a boot task
  that did not run cannot leave the last boot's horizon or marker standing. This boot's start is
  the operating system's last boot time, `Win32_OperatingSystem`'s `LastBootUpTime`.
- **A log is appended to, a line at a time, and when it passes 1 MiB it is renamed over
  `<name>.1` before the next line**, so each log keeps at most about 2 MiB (N18).

### The host agent's tasks

**The install registers three scheduled tasks in Task Scheduler's folder `\agentspace\`**, each run
as SYSTEM with the highest privileges, each starting
`C:\Program Files\PowerShell\7\pwsh.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File <script>`,
and each set to start a second instance of nothing while one runs (N21; architect, 2026-11-26,
for v0.12-T02, pin P16). **Each task MUST name PowerShell 7 by that full path, never `pwsh` by
name** (architect, 2026-11-26, for v0.12-T02, pin P18), since a service started before the install
keeps its old `PATH`:

| Task | Trigger | Its script | Time limit |
|---|---|---|---|
| `agentspace-boot` | At startup | `agentspace-boot.ps1` | 10 minutes |
| `agentspace-patch` | None of its own: the boot task and the install start it | `agentspace-patch.ps1` | 20 minutes, the patch unit's limit on Linux, which [Starting a host](#starting-a-host-and-waiting-for-it)'s 20-minute rule leans on |
| `agentspace-idle` | At startup, 5 minutes after it, then every 5 minutes for as long as the host runs | `agentspace-idle-check.ps1` | 4 minutes |

**A task that reaches its limit is stopped by Task Scheduler**, and its last result is then not 0.
A start of a task that is already running does nothing, which is how the install's start merges
into a run under way.

### The boot task

**At every boot `agentspace-boot.ps1`, as SYSTEM**:
1. **Removes the state files** listed above, each one missing being no error, and logs the
   removal.
2. **Grows the `C:` partition, and its filesystem with it, to the largest size it supports**, as
   [grow on a Windows host](#grow-on-a-windows-host)'s remote step does, so a host grows its root
   filesystem at every boot, before any login, as [A Linux host's files](#a-linux-hosts-files) requires of
   every host. A partition with nothing to grow is no error, and a failure is logged and does not
   stop the next step.
3. **Starts the patch task.**
4. **Stamps the proof of life** (D153 F11, F12; D156 T9): makes `C:\ProgramData\agentspace\alive`
   when it is missing, empty, and sets its last write time to now, so a host just started is never
   stopped for want of proof. It logs `Stamped the proof of life`; a failure is logged as `Could not
   stamp the proof of life: <reason>` and does not stop anything. The task exits 0.

**A guard send that lands in the moments before step 1 is removed with the rest**, and the next
guard run, within 5 minutes, sends it again; the host then holds no horizon in between, which keeps
the proof stop alone, as a Linux host does after a boot (D57). **Its seam for the tests is [The tests'
seams](#the-tests-seams)'** (architect, 2026-11-26, for v0.12-T02, pin P17).

### The patch run and its restart rule

**`agentspace-patch.ps1` patches the host through the Windows Update Agent's own API**, the
`Microsoft.Update.Session` COM object, with no module fetched (D96), as the spike's run did: it
searched, found nothing on a current image and ended in 3 seconds (the spike's Question 7). Each
run, as SYSTEM:
1. **Removes `patched` and `patch-failed`**, and logs its start.
2. **Searches Windows Update** with the criteria `IsInstalled=0 and IsHidden=0 and Type='Software'`,
   accepts each update's licence, downloads the updates and installs them, logging the count and
   each result code.
3. **Decides on a restart**, when an installed update asks for one or the system already has one
   pending. **The restart rule** (D96): **a patch run MUST NOT restart the host while a login
   session is open, and one that needs a restart restarts it only before the host's first session
   after its start.** The run restarts the host only when all of these hold (N9; architect,
   2026-11-26, for v0.12-T02, pin P16):
   - **No login has reached sshd since this boot's start**: sshd's `OpenSSH/Operational` event log
     holds no accepted login after it, the spike's `Accepted publickey for agent from ::1 ...`
     events among the kind it reads;
   - **No `ssm-session-worker` process is running**, so no Session Manager session is open; and
   - **`last-patch-reboot` is missing, or names a time 15 minutes or more ago**, so the run never
     restarts more than once per 15 minutes, as Linux's does not. **The 15 minutes since the last
     patch restart is what stops a restart loop** (pin P16): an update that asks for a restart
     again at every start would otherwise restart the host at every boot, before any login could
     reach it.

   Then it writes the time to `last-patch-reboot`, as Unix seconds, logs the restart, runs
   `shutdown.exe /r /t 0`, and exits 0 with no marker; the next boot's run writes it. **Otherwise
   it logs that the restart waits for the next boot**, and goes on: Windows finishes such an update
   at the host's next start, whose own patch run, started by the boot task, comes before `up` lets
   a connection through.
4. **Starts `agentspace-tools.ps1`** and waits for it; its failure is logged and does not fail the
   run.
5. **Writes `patched`**, holding the time as Unix seconds, and exits 0.

**A search, download or install that fails** writes `patch-failed`, logs the error, makes no
restart and exits 1. **A run stopped at the task's 20-minute limit** leaves neither marker, and the
task's last result not 0. What the Windows Update service was installing at that moment goes on or
stops as Windows decides; the next run finds where it stands.

**Windows' own automatic updates fall under the same rule** (D96 as changed for v0.12-T01; the
spike's record, Question 7, saw Windows install two things by itself in a session's first
minutes). **The first boot, the bootstrap and the install each set Windows Update's policy** so
that Windows installs no update and schedules no restart by itself, and the patch run is the one
path that restarts the host (N10; architect, 2026-11-26, for v0.12-T02, pin P16): under
`HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU`, the DWORD values `NoAutoUpdate` 1 and
`NoAutoRebootWithLoggedOnUsers` 1. The Windows Update Agent's API still searches and installs with
them set. Defender's security intelligence update and the Windows App Runtime, which the spike saw
Windows install by itself with no restart, are left alone.
- **`NoAutoUpdate` 1 turns off Windows' own installs as well as its restarts**, and that is
  accepted (pin P16): every start of the host runs the patch task (D96), and a host starts with
  each lease's first connection, so the boot's patch run is the host's one updater. A host that
  ran for days with no start would get no update in that time.
- **The restart rule, and this switch-off of Windows' own restarts, are decisions the spike did
  not test** (architect, 2026-11-26, for v0.12-T02, spike ruling 5): its one patch run found
  nothing to install and needed no restart, and no restart came in its run (the spike's record,
  Question 7), which names no Windows Update policy set. E0.12-T03-S07's test shows the restart rule against stand-ins, and
  a real restart, and the policy at work, are first seen live, in E0.12-T05-S02.

**The patch check** (`agentspace-patch-check.ps1`, N6; architect, 2026-11-26, for v0.12-T02, pin
P16) answers, as SYSTEM, the one word of [What up
waits for](#what-up-waits-for), from the task and the markers, in this order:
- **`patched`** when `patched` exists and was written this boot;
- **`failed`** when the patch task is neither running nor queued, and either `patch-failed` exists
  and was written this boot, or the task's last run started this boot and its last result is not 0;
- **`pending`** when the patch task is registered and enabled;
- **`unknown`** otherwise.

**The command Run Command sends runs the check under PowerShell 7 by its full path, never `pwsh`
by name** (architect, 2026-11-26, for v0.12-T02, pin P18), as
`& 'C:\Program Files\PowerShell\7\pwsh.exe' -NoProfile -NonInteractive -File C:\ProgramData\agentspace\agentspace-patch-check.ps1`
under Run Command's Windows PowerShell 5.1: the Session Manager agent, a service started before a
new host's first install, keeps the `PATH` it started with, so `pwsh` by name would not be found
and every answer of `sync`'s first patch wait would be empty. **It is sent as a JSON value of
`--parameters`, `{"commands":["<command>"]}`, with JSON's escapes, never the shorthand
`commands=`**, since its quotes are read by the shorthand syntax, as the horizon command is sent
(pin P17). **Before the first `sync`, with no PowerShell 7 or no check, it prints nothing**, and that empty answer is read by `up` as ready, as it reads
`unknown` ([Q6](#open-questions)); `sync`'s patch wait never meets it, since its install has just
put both in place. **The empty answer reads as ready because a new host's provisioning run
patches it in its own bootstrap and boot task, and a ready read never skips a patch run** (pin
P16): it only ends `up`'s wait. **Its seam for the tests is [The tests'
seams](#the-tests-seams)'** (pin P17). **How long a patch run takes on an image that is not current is unmeasured**:
the spike's image was current, and E0.12-T05-S02 measures it (the spike's finding on Question 7);
a run longer than the 20-minute limit goes back to the architect with that measurement.

### The idle check on a Windows host

**`agentspace-idle-check.ps1` is the Linux check's rules on Windows** (D57, D78, D96; D153 F14, D156
T8): each run decides once, writes one line to `C:\ProgramData\agentspace\idle.log` with the time in
UTC and to its stdout, and either does nothing more or powers the host off with `shutdown.exe /s /t
0`, which stops the instance, since its shutdown behavior is stop (D96). **Its lines, its one
setting and the order of its rules are [The idle check and the lease
horizon](#the-idle-check-and-the-lease-horizon)'s, byte for byte**, `Active: Patching`, `No proof
of life`, `Proof of life`, `Past lease horizon` and `Invalid HORIZON_GRACE_MINUTES` lines included,
and only what it measures differs. **The `Proof unreadable: <what>` line is the one exception**: its
`Proof unreadable: ` is Linux's, and its `<what>` names no path on Windows (`the Claude projects
folder cannot be read as a folder`, `the transcripts under the Claude projects folder could not be
listed` or `a transcript under the Claude projects folder could not be read`). Each run, in this
order:
1. **Takes this boot's start**: the first line of `last-active`, written this boot, when it is 1 to
   15 decimal digits, else now, written there.
2. **Looks for a session** (D78 on Windows, N8; architect, 2026-11-26, for v0.12-T02, pin P16):
   - **An SSH session**: an established TCP connection whose local port is 22, in IPv4 or IPv6,
     since the tunnel's reaches sshd from `::1`.
   - **A Session Manager session**: a running `ssm-session-worker` process that is the peer of an
     established TCP connection to the host's sshd at `[::1]:22`, owning that connection's client
     end, as the spike's tunnel worker did (the spike's Question 8; architect, 2026-11-26, for
     v0.12-T02, spike ruling 6), or at `127.0.0.1:22`; or one that has
     a child process whose name is not `conhost.exe`, which is a person's Session Manager shell. A
     worker that does neither is not counted: its sshd end is gone, so the horizon's power-off comes
     at most one check after the last sshd login ends (#0195). **`conhost.exe` is passed over**
     because Windows gives a console program started without a console a `conhost.exe` child of
     its own, a port session's worker among them, which would count every such session for as
     long as Session Manager keeps it.
   - **A patch run under way**: the patch task's state is running.
3. **A patch run under way holds both stops off**: it writes `Active: Patching` and stops.
4. **The horizon stop** (D57), as Linux's: with no session, when there is a horizon it can use
   and the time now is at or after the horizon plus 60 times the grace, it writes the `Past lease
   horizon` line and powers the host off, whatever its proof says.
5. **The proof stop**, as Linux's, with 60 minutes fixed: the proof is the newest of this boot's
   start, the last write time of `C:\ProgramData\agentspace\alive` when it is a file, and the newest
   `"timestamp":"<t>"` of any `*.jsonl` under the login user `agent`'s `.claude\projects` folder,
   subagents included, in a file written in the last 65 minutes. **The user's profile folder is
   read from the profile list, as `install.ps1` reads it, never assumed to be `C:\Users\agent`**,
   and a missing user or folder is no transcript proof. The transcript files are opened for
   reading with sharing read, write and delete, since a running session holds them. **A session
   and CPU work no longer hold it** (D156 T8), and the CPU reading, `GetSystemTimes` and the
   `busy` file are gone.

- **A horizon it can use is the file's first line, when it is 1 to 15 decimal digits and nothing
  else**, as Linux's reader rule is: the first line is the bytes before the first LF, or the whole
  file when it holds no LF, so `1764000000` then LF, as the guard's command writes it, and
  `1764000000` alone are each a horizon. **A line ending in a CR is no horizon, ignored without a
  word, so the host keeps the proof stop alone** (architect, 2026-11-26, for v0.12-T02, pin P12): so
  `1764000000` then CR LF is no horizon. **Anything else counts as no horizon file, without a
  word**: a missing file, one it cannot read, a folder at the path, an empty first line, a sign, a
  space, a CR anywhere, 16 digits or more, and **a file last written before this boot's start**
  (N7; pin P16).
- **`idle.conf` is read as text, never run**: each line `NAME=value`, a line starting `#` ignored,
  `HORIZON_GRACE_MINUTES` the one setting and its default as Linux's; a missing file or setting
  takes the default. `IDLE_MINUTES` and `BUSY_CPU_SECONDS` are not read (D156 T8).
- **`<h:mm><am|pm>`** is the horizon in the host's own zone, which the push sets to the laptop's
  (D32, D96), formatted `h:mm` and lowercase `am` or `pm`.
- **The boot's start is recorded once**, since the boot task removes `last-active` at every boot.

### The horizon on a Windows host

**The guard sends a Windows host its horizon with `AWS-RunPowerShellScript`**, the comment
`agentspace guard: lease horizon` and one command, as [guard](#guard)'s step 7 sends it to a Linux
host (D57, D96). **The command MUST, as SYSTEM and never prompting** (N7; architect, 2026-11-26,
for v0.12-T02, pins P16 and P12):
1. Make `C:\ProgramData\agentspace` when it is missing, which the install's rules later cover.
2. Write the horizon as Unix seconds, a decimal integer with no sign and no leading zero, **then
   one LF, or nothing after the digits, and never a CR**, to a temporary file in that folder,
   **with `[IO.File]::WriteAllText` and the exact bytes** (pin P12). PowerShell's `Set-Content`
   and `Out-File` MUST NOT write it, since by default each ends its text with CR LF, which the idle
   check reads as no horizon.
3. Move it over `C:\ProgramData\agentspace\lease-horizon`, replacing it, so a reader finds the old
   file or the new one whole.
4. Exit 0 only when all three succeeded, and stop with a non-zero exit at the first that fails.

**The command MUST hold the horizon's digits as one word of its own**, as Linux's does, so a check
can find the value in it. **The command MUST go to Run Command as a JSON value of `--parameters`,
`{"commands":["<command>"]}`, one argument with JSON's escapes, never the shorthand
`commands=`**, so the brackets, commas and quotes that `[IO.File]::WriteAllText` takes reach the
host whole (architect, 2026-11-26, for v0.12-T02, pin P17); it is the form not split that
[guard](#guard)'s step 7 allows a Linux host's command. Its text is the operator's own (D34), and it is not the encoded form: Run Command already runs it under Windows
PowerShell 5.1, and the digits MUST stay readable in it. **The JSON the guard passes is shown by
`agentspace-guard`'s tests in T03, and the bytes the command writes by `agentspace-windows`' tests
in T03** (pins P12 and P17). **A send to a host whose Session Manager agent
is not online fails and is retried at the next run**, as on Linux.

### The tools

**The bootstrap installs `agent-windows`' tools** (D97), as `agent`, under Windows PowerShell 5.1,
each only when it is missing, so a second run is safe (D46). **By winget where a package exists and
winget answers in the bootstrap's session, and by the tool's own installer otherwise** (D96, D97;
N20; architect, 2026-11-26, for v0.12-T02, pin P16): whether winget works in a key-based SSH session on Windows Server
2025 is unmeasured, so the bootstrap first runs `winget --version`, and takes the second column for
every tool when it fails.

| Tool (D97) | Its winget package | Its own installer |
|---|---|---|
| PowerShell 7 | None: `Microsoft.PowerShell` installs the newest release, so PowerShell 7 takes its own installer whether winget answers or not (D103) | The pinned release's x64 MSI, its SHA-256 checked before it runs ([Which PowerShell 7 a host gets](#which-powershell-7-a-host-gets)) |
| Git for Windows, Git Bash included | `Git.Git` | The newest 64-bit installer from Git for Windows' GitHub releases, run silently |
| Node, the newest LTS | `OpenJS.NodeJS.LTS` | The newest LTS's x64 MSI, from Node's release index |
| `uv` | `astral-sh.uv` | Astral's PowerShell installer |
| Claude Code | None | Anthropic's native installer for Windows, which installs into `agent`'s profile and updates itself |
| `gh` | `GitHub.cli` | The newest x64 MSI from the GitHub CLI's releases |

- **Every tool MUST be found by a new ssh session's login shell, Git Bash, with no setup of its
  own**: each installer puts its folder on the machine `PATH`, and the install adds `agent`'s
  `.local\bin`, where `uv` and Claude Code go, and `AppData\Roaming\npm`, where Node's global tools
  go ([What the install does](#what-the-install-does), step 6).
- **After the tools, the bootstrap applies `DefaultShell`'s rule and Windows Update's policy**, as
  the install does.
- **Not installed:** Codex, which `agent-windows` does not promise (D97), and Rust and its build
  tools, which no Windows decision asks for.
- **`agentspace-tools.ps1` moves the tools forward at each start, best effort** (D96, D97), run by
  the patch run as SYSTEM: Node to the newest LTS, `uv` by `uv self update`, `gh`, and Git for
  Windows, each by `winget upgrade` where winget answers, and by its own installer when the
  installed version is older than the newest otherwise. **It MUST NOT update PowerShell 7**, under
  which it runs, and a PowerShell 7 in place is kept ([Which PowerShell 7 a host
  gets](#which-powershell-7-a-host-gets)). Claude Code updates itself. Each
  failure is logged and the next tool is tried; it writes one `Tools:` line to `patch.log` with each
  tool's version.

### Which PowerShell 7 a host gets

**A Windows host gets PowerShell 7 from one release, pinned in the host agent's own files, never
"the newest release"** (D103; E0.12-T05-S03, #0273). Reason: on 2026-11-10 release 7.7.0 shipped no
x64 MSI, so an install that took the newest release's MSI exited 1, and no new `windows/amd64` host
could become ready (#0271). Both `install.ps1`'s step 1 ([What the install does](#what-the-install-does))
and the bootstrap's PowerShell 7 row ([The tools](#the-tools)) install it this way.
- **The pin is three constants at the top of each of `install.ps1` and `bootstrap.ps1`**:
  `$PowerShell7Version`, the release's version, today `7.6.10`; `$PowerShell7MsiSha256`, the
  SHA-256 that release publishes for its asset `PowerShell-<version>-win-x64.msi`, in lower-case
  hex; and `$PowerShell7ReleaseBase`, `https://github.com/PowerShell/PowerShell/releases/download`.
  **The two files MUST hold the same three values**, and both MUST install with one function,
  `Install-AgentspacePowerShell7`, the same text in both: `bootstrap.ps1` is sent to a host alone,
  so it cannot load the install's copy.
- **The MSI's URL is built from the version, with no API call**:
  `<base>/v<version>/PowerShell-<version>-win-x64.msi`, for `7.6.10`
  `https://github.com/PowerShell/PowerShell/releases/download/v7.6.10/PowerShell-7.6.10-win-x64.msi`.
  It is downloaded into the temporary folder, and removed whatever happens next.
- **Its SHA-256 MUST be checked before `msiexec` sees it**, compared with the pin ignoring case. One
  that differs installs nothing, and the error is
  `PowerShell-<version>-win-x64.msi from release v<version> has SHA-256 <actual>, not the pinned <pinned>; it was removed and nothing was installed`.
- **A download that fails, a release with no such asset among them, MUST install nothing, and its
  error MUST name the version and the URL it tried** (architect, 2026-11-28, for v0.12-T05):
  `PowerShell-<version>-win-x64.msi could not be downloaded from release v<version>, <url>: <the download's own error>`,
  `<url>` the MSI's URL above. Each script then reports it in its own form, as "Each error goes out
  in its script's own form" below says.
- **Then `C:\Windows\System32\msiexec.exe`, by its full path**, runs
  `/i <file> /quiet /norestart ALLUSERS=1 ADD_PATH=1 USE_MU=0 ENABLE_MU=0`. An exit other than 0 or
  3010 is `msiexec exited <code> installing PowerShell-<version>-win-x64.msi from release v<version>`,
  and a `pwsh.exe` still missing after it is
  `C:\Program Files\PowerShell\7\pwsh.exe is still missing after the install of release v<version>`.
- **Each error goes out in its script's own form**: `install.ps1: PowerShell 7 could not be installed: <error>`
  and exit 1 from the install; `bootstrap.ps1: PowerShell 7 could not be installed: <error>` from
  the bootstrap, which goes on to its next tool and exits 1 at its end, as for any tool.
- **A PowerShell 7 already at `C:\Program Files\PowerShell\7\pwsh.exe` is kept, whatever its
  version**: neither script installs over it, and `agentspace-tools.ps1` never updates it. So a moved
  pin reaches each new host, and a host made before the move keeps its version.

**Moving the pin, to a newer release or back to an older one, is a change to the host agent's
files, made by a person or an agent in a pull request the architect reviews, and never by a
host** (architect, 2026-11-28, for v0.12-T05):
- **An agentspace program MUST NOT change the pin by itself**: not the install, the bootstrap,
  the patch run or any other, on a host or on the laptop. Only that pull request moves it.
- **The version MUST be a release whose assets include `PowerShell-<version>-win-x64.msi`**, a
  stable release, not a preview or a release candidate.
- **The hash MUST be the release's own published digest for that asset**, read from the release's
  record (the asset's `digest`, `sha256:<hex>`, in GitHub's release API), and SHOULD also be checked
  against a download of the asset before the change is made. It MUST NOT be a hash computed only from
  a download, which would pin whatever that download held.
- **The version and the digest MUST move together, in both files**, in one commit, the digest
  the one the bullet above takes, and this section's version and example URL move with them. **`box/windows/tests/test-agentspace-files.ps1` MUST be run with
  the change**, and pass, before its pull request is merged: it fails when the two files'
  constants or their functions differ (E0.12-T05-S03).
- **A moved pin is not shown working until a new host's first provisioning run reaches `ready`**
  with it, on the installed build that carries it (D103's rule for D100's `windows/amd64` check).

### The board's wrapper

**`localswim.ps1` is the Windows `localswim`** (D12, D96), installed in `C:\ProgramData\agentspace\bin`,
which is on the machine `PATH`. **It MUST run alike under Windows PowerShell 5.1 and PowerShell 7**,
since it runs in whichever PowerShell an agent calls it from. Each run (N13; architect,
2026-11-26, for v0.12-T02, pin P16):
1. **Refuses when `C:\ProgramData\agentspace\localswim\localswim.exe` is missing**, with
   `localswim: The CLI is not installed; run agentspace-operator sync for this host on the laptop.`
   on stderr and exit 1.
2. **Refuses when the running user's `.config\localswim\bot.env` is missing or cannot be read**,
   with `localswim: No Bot credentials yet; they arrive when the laptop connects to this host.` and
   exit 1.
3. **Reads its `LOCALSWIM_URL=` and `LOCALSWIM_TOKEN=` lines as data**, the value being what follows
   the first `=` with a CR at its end removed, and never runs any part of the file.
4. **Refuses when the board does not answer**: one TCP connection to the URL's address and port,
   given up after 3 seconds, with
   `localswim: The board at <url> is unreachable. It is forwarded from the laptop only while a connection holds it. Stop and report; do not work without a card.`
   and exit 1.
5. **Sets the two values in its own process's environment, for the one run of the CLI**, runs the
   CLI with every argument exactly as given, and exits with its exit code. It never prints either
   value.

**`localswim`, beside it, is a bash script for Git Bash** that sets `MSYS2_ARG_CONV_EXCL` to `*`,
so Git Bash converts no argument that looks like a path, and runs PowerShell 7 by its full path,
`C:\Program Files\PowerShell\7\pwsh.exe`, quoted as bash needs, never `pwsh` by name (architect,
2026-11-26, for v0.12-T02, pin P18), with
`-NoProfile -NonInteractive -File C:/ProgramData/agentspace/bin/localswim.ps1` and its own
arguments, exiting with its status. **The localswim CLI is built on the laptop for
`windows/amd64`** (D94, D96) by `sync`'s step 7.

### The token push to a Windows host

**The laptop's side of the push is [The token push](#the-token-push)'s, unchanged, but for the zone
and the remote half** (D96; N17 and N23; architect, 2026-11-26, for v0.12-T02, pin P16):
- **The zone is the laptop's Windows zone ID itself**, the ID of the zone the laptop is set to at
  that moment, or `AGENTSPACE_TIMEZONE`'s value when it is set and not empty, as for Linux ([The
  time zone](#the-time-zone)). **It is never converted to an IANA name**, and the legacy map does not
  apply, since both ends are Windows (D96). **It MUST match
  `^[A-Za-z][A-Za-z0-9 .+()-]{0,62}[A-Za-z0-9)]\z`, case-sensitively**, where `[A-Za-z]` is the
  ASCII letters alone: the characters Windows' zone IDs use, such as `Mountain Standard Time`,
  `UTC-02` or `Pacific Standard Time (Mexico)`. A zone that does not is the empty zone, which is not
  sent, as on Linux. **The stamp covers the zone as sent**, so a host's stamp holds its Windows ID.
- **The zone travels inside the remote command's encoded script**, never on a line a shell reads,
  so its spaces need no quoting. The token never travels on any command line.
- **The remote half is the operator's own text, in the encoded form, run under Windows PowerShell
  5.1** (N23): it needs nothing the install puts in place, so a host's first `sync` can push before
  its bootstrap. **It MUST do [What the host does](#what-the-host-does)'s steps 1 to 8**, with these
  Windows facts:
  - **The credential file is `<home>\.config\localswim\bot.env`** of `agent`; the spike showed files
    under `.config` persist across logins.
  - **The folder, when the half creates it, and the temporary file and the credential file from
    the moment they exist, MUST be readable by `agent` and Administrators alone** (D96): inheritance
    off, and exactly two rules, full control for `agent` and for `BUILTIN\Administrators`. A folder
    that already exists is used as it is, and each file is given those rules itself.
  - **The rename is one step**, the temporary file replacing the credential file in place.
  - **The hash line is 64 lowercase hex digits, two spaces and `-`**, as Linux's, so the laptop's
    check reads it unchanged; the lines MAY end in CR LF, which the laptop's check allows.
  - **The zone is set with `Set-TimeZone -Id <zone>`** (D96), with the session's own full token and
    no prompt, given up after 5 seconds; then `zone <zone>` or `zone-failed` on a line of its own,
    and exit 0 whatever the zone did.
- **Every other rule of the push binds unchanged**: its 20-second limit, its warnings, what the
  laptop checks, and its secrecy.

### sshd's settings on a Windows host

**`box/windows/sshd_config.agentspace` holds the agentspace lines**, D7's meaning written for
Microsoft's OpenSSH (D95, D96), exactly these (N11; architect, 2026-11-26, for v0.12-T02, pin
P16):

```
# agentspace begin: installed by agentspace-operator sync from box/windows/sshd_config.agentspace; every sync replaces these lines (D7, D95, D96)
TrustedUserCAKeys __PROGRAMDATA__/ssh/agentspace_ca.pub
PubkeyAuthentication yes
PasswordAuthentication no
KbdInteractiveAuthentication no
AllowUsers agent
LoginGraceTime 30
ClientAliveInterval 15
ClientAliveCountMax 5
# agentspace end
```

- **Each line is the counterpart of a Linux one**: the CA's trust (D7); no password login, by
  password or by keyboard-interactive (D95); `AllowUsers agent` in place of `PermitRootLogin no`, so
  no account but `agent` logs in by any means, a certificate naming another principal among them;
  `LoginGraceTime 30`; and the dead client dropped about 90 seconds after it goes quiet, which D59
  relies on (`ClientAliveInterval 15`, `ClientAliveCountMax 5`). `__PROGRAMDATA__` is Microsoft's
  OpenSSH's own word for `C:\ProgramData`, as the spike's log named the CA file.
- **The lines go at the top of `C:\ProgramData\ssh\sshd_config`**, since sshd keeps the first value
  it reads for a keyword, and every line after the file's first `Match` line belongs to that
  block: Windows' default file ends with a `Match Group administrators` block.
- **When the host's sshd knows `PerSourcePenalties`**, which `sshd -T` shows by printing a
  `persourcepenaltyexemptlist` line, the install writes one more line before `# agentspace end`:
  `PerSourcePenaltyExemptList 127.0.0.1,::1` ([What a Windows host is](#what-a-windows-host-is)).
  OpenSSH 9.5p2 does not know it, so the spike's host would get none. Under the tests' seam the
  probe reads the stand-in program's output in place of `sshd -T`'s ([The tests'
  seams](#the-tests-seams); architect, 2026-11-26, for v0.12-T02, pin P17).

**The install's edit** (step 9 of [What the install does](#what-the-install-does); #0193's twin,
tested from this page, D96):
1. **Reads `sshd_config` as bytes**, split into lines at each LF, each line keeping its own ending.
2. **Removes every block of agentspace lines**: a line that, without its CR LF or LF, starts
   `# agentspace begin:`, the next line after it that is exactly `# agentspace end`, and every line
   between them. **A begin line with no end line after it fails the install** before anything is
   written, with
   `install.ps1: line <n> of <file> starts agentspace's lines with no end line after it; the file is left as it was, so fix it by hand and run agentspace-operator sync again`
   on stderr and exit 1, `<n>` the begin line's number from 1. An end line with no begin line
   before it is an ordinary line, and is kept.
3. **Builds the new file**: the agentspace lines, each ending in CR LF, then every remaining line
   byte for byte, in its order.
4. **A new file with the same bytes as the old is not written**, and sshd is not restarted: it
   prints `Installed: sshd_config holds the agentspace lines (already there)`.
5. **Otherwise, as one transaction with the CA's public key**: it saves the old CA file's bytes,
   writes `agentspace_ca.pub` from beside itself over `C:\ProgramData\ssh\agentspace_ca.pub`
   (replacing it, never adding to it, so a new CA drops the old one, D17), writes the new file to a
   temporary file beside `sshd_config` with `sshd_config`'s own access rules, and runs
   `sshd.exe -t -f <temporary file>`. **A test that fails** removes the temporary file, puts the old
   CA file back, leaves `sshd_config` as it was, restarts nothing, and exits 1 with
   `install.ps1: sshd -t rejected the new sshd_config; the old files were kept and sshd was not restarted`.
   **A test that passes** moves the temporary file over `sshd_config`, restarts the `sshd` service,
   and prints `Installed: sshd_config holds the agentspace lines (added)`.
6. **The CA's public key is replaced whatever step 4 found**, since sshd reads it at each login and
   needs no restart for it.
7. **Checks sshd's effective settings with `sshd -T`**, and exits 1 with
   `install.ps1: sshd reports '<settings>'; another setting overrides the agentspace lines of sshd_config`
   when any differs: `trustedusercakeys` naming `agentspace_ca.pub` in `ssh`, `pubkeyauthentication
   yes`, `passwordauthentication no`, `kbdinteractiveauthentication no`, `allowusers agent`,
   `logingracetime 30`, `clientaliveinterval 15`, `clientalivecountmax 5`, and, where the line was
   written, `persourcepenaltyexemptlist 127.0.0.1,::1`.
8. **Prints three closing lines**:

   ```
   Installed: SSH trusts the agentspace CA (<fp>), password login closed, agent the only login
   Installed: login grace time 30 seconds; <penalties>
   Installed: a session whose client has gone is dropped about 90 seconds after it goes quiet (probe every 15 seconds, 5 unanswered)
   ```

   where `<penalties>` is `127.0.0.1 and ::1 exempt from sshd penalties` when the line was written,
   and `this sshd has no PerSourcePenalties` otherwise.

**A restart of sshd comes only when the lines' bytes changed**, which the first boot's copy of the
same lines keeps from happening at a new host's first `sync`. **Whether a session open at the
restart survives it is unmeasured**, the install's own among them; one that does not ends row 4's
ssh with 255, which fails that `sync`, and the next `sync` finds the lines already there
([What T05-S02 measures](#what-t05-s02-measures)).

### bootstrap on a Windows host

**`bootstrap -Host <project> -Platform windows/amd64` runs [bootstrap](#bootstrap)'s steps with its
messages and exit codes, but step 3 is two programs, not one** (finding 5; N5):
1. **Writes `box/windows/bootstrap.ps1`, as it is carried, into the command's own folder**,
   `%USERPROFILE%\.agentspace\operator\<hex>\bootstrap.ps1`, which it makes and removes as `sync`
   does ([The operator's folder, one per command](#the-operators-folder-one-per-command)).
2. **Prints `Running the toolchain bootstrap on the instance...`**, then starts
   `scp -o ClearAllForwardings=yes -q %USERPROFILE%\.agentspace\operator\<hex>\bootstrap.ps1 <alias>:.agentspace-bootstrap.ps1`.
3. **Starts `ssh -o ClearAllForwardings=yes <alias> <remote command>`**, whose stdin is empty and
   closed, and whose remote step MUST run `<home>\.agentspace-bootstrap.ps1` under Windows
   PowerShell 5.1 with `-File`, never prompting, to its end, then remove the copy whatever its
   status, and exit with the script's status.
4. **A failed copy, or a non-zero exit of the ssh**, fails with
   `agentspace: The toolchain bootstrap failed on the instance.`, as on Linux; otherwise it prints
   `Bootstrapped: <id>`.

### grow on a Windows host

**`grow`'s steps and messages are [grow](#grow)'s**; its step 3's remote step, sent in the encoded
form, MUST, as `agent` and never prompting:
1. Extend the `C:` partition to the largest size the disk supports for it, which grows its NTFS
   filesystem with it. A partition already at that size is no error.
2. Only if step 1 succeeded, print the `C:` volume's size and free space in GiB.
3. Exit non-zero if step 1 or step 2 failed, and 0 otherwise.

**A stopped host grows at its next boot**, by the boot task's step 2, so `grow`'s message for a
stopped host holds on Windows too.

### The tests' seams

**The tests of `box/windows/` run on the laptop, under PowerShell 7, in a conformance-harness
home, never on a host** (D96), and each is written from this page, not from the script, as #0192
and #0193 require for Linux. **A test MUST NOT power off, restart, change the time zone of, or
restart sshd on the laptop**, so each script that can do one of these has a seam that replaces
every probe of the system and every such act at once, and **refuses to run with only part of its
seam set** (N16; architect, 2026-11-26, for v0.12-T02, pin P16). **The boot task and the patch
check have a seam each, and neither is left to the live check alone** (architect, 2026-11-26, for
v0.12-T02, pin P17): each takes its state folders from the variables of the groups below, and under
its seam touches nothing outside them. No task, script or file the install puts on a host sets
any of these variables, and a host runs every script with all of them unset. **A `box/windows`
test seam MUST NOT be named `*_CMD`** (architect, 2026-11-26, for v0.12-T02, pin P18): the
keeper's test
`guard::tests::the_known_seams_are_every_agentspace_cmd_name_the_specs_give`
(`crates/agentspace-keeper/src/guard.rs`) reads every `docs/*.md` and requires each
`AGENTSPACE_*_CMD` name in them to be a seam the keeper knows, and the keeper never starts a
`box/windows` seam.

| Script | Variables, set together or not at all | What they replace |
|---|---|---|
| `agentspace-idle-check.ps1` | `AGENTSPACE_IDLE_STATE`, `AGENTSPACE_IDLE_CONF`, `AGENTSPACE_IDLE_FACTS` | The state folder, which holds `last-active` and `lease-horizon`; the settings file; and every probe: a JSON file holding `boot`, this boot's start as Unix seconds, `alive_file`, the proof file's path, and `projects`, the Claude projects folder's path (each a non-empty string, naming a path with nothing at it when the file or folder is not there; D156 T8 removed `cpu_busy_ticks`), `ssh_connections`, the count of established connections on port 22, `workers`, an array with one object per `ssm-session-worker` holding `sshd_connection`, a boolean, and `children`, an array of its children's process names, and `patch_running`, a boolean. **In place of `shutdown.exe` it writes `poweroff` in the state folder**: one line, the time as Unix seconds, and LF |
| `agentspace-patch.ps1` | `AGENTSPACE_PATCH_STATE`, `AGENTSPACE_PATCH_FACTS` | The state folder, which holds the markers, `last-patch-reboot` and `patch.log`; and Windows Update and the session probes: a JSON file holding `boot`, `result` (`ok` or `failed`), `restart_needed`, a boolean, `logins_since_boot`, a count, and `workers`, a count. **It calls no Windows Update API and starts no tools, and in place of `shutdown.exe /r` it writes `restart` in the state folder**, in `poweroff`'s form |
| `install.ps1` | `AGENTSPACE_INSTALL_ONLY` set to `sshd-config`, `AGENTSPACE_SSHD_CONFIG`, `AGENTSPACE_SSHD_TEST_PROGRAM` (architect, 2026-11-26, for v0.12-T02, pin P18) | Steps 1 to 8, 10 and 11, which it skips, running step 9's edit alone; the `sshd_config` file, beside which the CA file is `agentspace_ca.pub`; `sshd.exe -t -f <file>`, by the program named, given the temporary file's full path as its one argument, whose exit 0 means valid; and **`sshd -T` for the `PerSourcePenalties` probe, by the same program given the one argument `-T`, whose stdout stands for `sshd -T`'s**: the probe reads the keyword from it, a `persourcepenaltyexemptlist` line meaning the host's sshd knows it (architect, 2026-11-26, for v0.12-T02, pin P17). **In place of restarting sshd and of step 7's check, it writes `sshd-restarted` beside the file**, in `poweroff`'s form, and it exits with step 9's status and prints its lines. **Step 9's CA check runs for real under it** (D181 H2): the CA file MUST be one `ssh-ed25519` key on one line, and `C:\Windows\System32\OpenSSH\ssh-keygen.exe`, which the seam does not replace, reads only that file |
| `agentspace-boot.ps1` | `AGENTSPACE_IDLE_STATE`, `AGENTSPACE_PATCH_STATE` (pin P17; its markers, its log and its facts as named here, architect, 2026-11-26, for v0.12-T02, pin P18) | The state folders: `lease-horizon`, `last-active` and `busy` are removed from the first, and `patched` and `patch-failed` from the second, where `last-patch-reboot` is kept and `boot.log` is written. **In place of growing `C:` and of starting the patch task, it writes `partition-grown` and `patch-started` in the second folder**, each in `poweroff`'s form, **and in place of the proof file it stamps `alive` in the second folder** (D156 T9), and it exits 0 |
| `agentspace-touch.ps1` | `AGENTSPACE_ALIVE_FILE`, `AGENTSPACE_TOUCH_SECONDS` (E1.05-T01-S02; for `box/windows/tests` alone, D63; each alone or both) | The proof file's path, and the seconds between stamps (300 unless 1 to 6 digits and not 0). Unset or empty, each is its default, and no task, script or file the install puts on a host sets either. The script has no account guard, since it stamps the file only and runs as whoever calls it |
| `agentspace-patch-check.ps1` | `AGENTSPACE_PATCH_STATE`, `AGENTSPACE_PATCH_FACTS` (pin P17; its facts' members and values as named here, pin P18) | The state folder, which holds `patched` and `patch-failed`; and the patch task and this boot's start: a JSON file holding `boot`, this boot's start as Unix seconds, `task_state`, one of `running`, `queued`, `ready`, `disabled` and `missing`, the last for a task not registered, `task_last_run`, the task's last run's start as Unix seconds or `null`, and `task_last_result`, its last result as a number or `null`. A marker counts as written this boot when its last write is at or after `boot`. It prints its one word as on a host |

- **A seam set in part** makes the script write
  `<script>: <variables> are set together or not at all; nothing was done` on stderr, `<script>`
  its file name without `.ps1` and `<variables>` that row's names, change nothing, and exit 1.
- **A facts file that is missing or not valid JSON** makes it write
  `<script>: <file> cannot be read as the test's facts; nothing was done` and exit 1, changing
  nothing.
- **With its seam unset, a script refuses to run as anyone but the account it runs as on a host**
  (architect, 2026-11-26, for v0.12-T03, pin P13): `agentspace-idle-check.ps1`,
  `agentspace-patch.ps1` and `agentspace-boot.ps1` only as SYSTEM (`S-1-5-18`), and `install.ps1`
  only as the machine's own `agent`, the whole account compared, `<machine name>\agent`, ignoring
  case, never any account named `agent` (pin P17). **`agentspace-tools.ps1`, which has no seam,
  refuses unless it runs as SYSTEM, always** (pin P17): the patch run is what starts it. Otherwise each writes
  `<script>: without its test seam it runs only as <account>; nothing was done` and exits 1, having
  done nothing. So a test that forgot its seam cannot patch, restart or power off the laptop, and
  on a host the guard costs nothing.
- **On a host, `shutdown` and `sshd` are named by full path**, `C:\Windows\System32\shutdown.exe`
  and `C:\Windows\System32\OpenSSH\sshd.exe`, as PowerShell 7 is (pin P18 of v0.12-T02), never
  by bare name (pin P13): a SYSTEM task's `PATH` is the machine's, which the install extends with
  `agent`'s own folders. The tests reach neither, through their seams.
- **The clock is the real one**, as for Linux's check: a test sets its horizon and its `boot`
  relative to the time of its run.
- **Its cases**, D96's list: the idle check's rules, D78's worker rules and the horizon's parse,
  #0192's four cases with their Windows twins, the first of them a horizon whose line ends CR LF,
  which is no horizon (pin P12); the `sshd_config` edit, #0193's twin, with the
  `PerSourcePenaltyExemptList` line both ways, the keyword in the probe's output and not (pin P17);
  the restart rule; and the boot task's removals and the patch check's answers (pin P17).
- **PowerShell 7's pinned install has no seam** (E0.12-T05-S03, #0273): `install.ps1`'s seam skips
  step 1, and `bootstrap.ps1` has none. Its test takes `Install-AgentspacePowerShell7` and the two
  helpers it calls from each script's parse tree alone, never the script, and runs them in a fresh
  Windows PowerShell 5.1, where both scripts run it on a host, against a stand-in release reached by
  a `file:` URL in place of the release's base, a stand-in `msiexec` and a stand-in `pwsh.exe`
  path, with `TMP` and `TEMP` in the case's folder: the pinned version's MSI with the hash given
  installs, the script's own pinned hash against a stand-in MSI refuses, and a release with no such
  asset refuses, naming the version and the URL it tried. Taking the function from the parse tree
  is the second exception, beside `test-agentspace-guard.ps1`'s case 6, to the rule that a test
  runs a script only as a subprocess ([conformance.md, `box/windows/`'s
  tests](conformance.md#boxwindowss-tests)).
- **The CloudWatch agent's step has no environment seam either** (D121, option A; E1.0-T00-S03,
  #0287): `install.ps1`'s seam skips step 10, and no new variable is added, so the account guard
  and its seam names are unchanged. Its test takes `Install-AgentspaceCloudWatchAgent` and the
  helpers it calls (`Get-AgentspaceCloudWatchState`, `Invoke-AgentspaceProgram`,
  `Invoke-AgentspaceProgramLimited` and the smaller ones) from the script's parse tree alone, never
  the script, and runs them in a driver under a fresh Windows PowerShell 5.1, by which the whole of
  `install.ps1` is parsed, against a stand-in release reached by a `file:` URL in place of the
  base, a stand-in `msiexec` and a stand-in ctl runner, each a `.cmd` that records its arguments,
  with `TMP` and `TEMP` in the case's folder and the record's path and the version file's in it.
  The function takes every path, program and name as a parameter, its 12 in this order: the
  version, the SHA-256, the base URL, the config file, the record's path, `msiexec`'s path, the
  PowerShell that runs the ctl, the ctl's path, the version file's path, the service's name, the
  ctl's limit in seconds and the service's wait in seconds. **It reads the state itself**, through `Get-AgentspaceCloudWatchState`,
  so the service is reached only through `Get-Service` and `Set-Service`. It returns its one
  `Installed:` line, or throws the one error its warning carries.
  - **The run cases MUST NOT reach the laptop's services** (architect, 2026-11-30): every
    generated driver defines stand-ins for `Get-Service` and `Set-Service` once each, at its top
    level, ahead of its one `try`, answering from and recording to files in the case's folder, and
    a case MUST assert that of every driver, from the driver's parse tree, shown failing on a
    planted driver without one or both or with one after the `try`. **Every run case passes the
    service name `AgentspaceTestCloudWatch`, a name no machine has**, in place of
    `AmazonCloudWatchAgent`, so a driver that ever reached the service controller would find
    nothing and change nothing. The real name is held only by the script's one call.
  - **A case passes its own ctl limit and service wait**, a few seconds, so the case of a ctl that
    outlasts its limit, or of a service that never reads `Running`, runs in seconds; the script's
    own `$cloudWatchCtlLimitSeconds` `120` and `$cloudWatchServiceWaitSeconds` `30` are checked from
    the parse tree. **The `Get-Service` stand-in returns an object whose `WaitForStatus` the case
    controls** (D121, as amended at the review): it records each call, its status and its timeout in
    seconds, in the case's folder, returns at once when the service already reads that status, makes
    it so when the case says the service gets there, and otherwise waits out its timeout and throws;
    with no timeout it waits longer than any case's limit. **The ctl stand-in writes a line on stdout
    either way and one on stderr when it fails**, so a case shows the step's streams hold none of
    the ctl's.
  - **The script's parts no run reaches MUST be checked exactly from the parse tree**: the one call
    and its 12 arguments ([What the install does](#what-the-install-does), step 10), and its place
    after step 9 and before step 11; the wait's one call, exactly
    `$service.WaitForStatus('Running', [TimeSpan]::FromSeconds($ServiceWaitSeconds))`; the download
    (D121, as amended), in both its branches: the one call `Invoke-WebRequest @download`, after
    `$download` is assigned once the hashtable
    `@{ UseBasicParsing = $true; Uri = $msiUrl; OutFile = $msiPath; TimeoutSec = 600 }` (plant
    `W-NOTIMEOUT`, `TimeoutSec` removed), the one key written to it,
    `$download['OperationTimeoutSeconds'] = 60`, before the call (plant `W-NOSTALL`, the key
    removed), and that key written only as the one statement of an `if` beside the hashtable, with
    no `else`, whose condition is exactly `$PSVersionTable.PSVersion.Major -ge 7` (plant
    `W-STALLALWAYS`, the key written with no condition); the ctl's
    one call through `Invoke-AgentspaceProgramLimited`, with `$CtlLimitSeconds` last; `msiexec`'s
    one call through `Invoke-AgentspaceProgram`, whose one wait is `$process.WaitForExit()` with
    no limit and no stop; and `Invoke-AgentspaceProgramLimited`'s two lines
    `$taskkill = Join-Path ([Environment]::GetFolderPath('System')) 'taskkill.exe'` and
    `& $taskkill /T /F /PID $process.Id`, each exactly once (architect, 2026-11-30; plants
    `W-TASKKILL-BARE`, a bare `taskkill`, and `W-TASKKILL-PID`, the PID from anything but
    `$process`).
  - **The hash cases pass the stand-in's own hash to install, and the script's pinned hash to
    refuse.**
  - **Step 10 runs under PowerShell 7 on a host, and the run cases under Windows PowerShell 5.1**,
    a deviation from C-SEAM-WINDOWS's PowerShell 7 that the architect accepted and recorded (D121,
    as amended at the review), since PowerShell 7's `Invoke-WebRequest` refuses a `file:` URI. So
    what PowerShell 7 alone does, its `Invoke-WebRequest`'s `-TimeoutSec` (there an alias of
    `-ConnectionTimeoutSeconds`) and `-OperationTimeoutSeconds` among it, is shown by the text of
    its 7-only branch alone, and run for the first time by the first Windows host (D120). The run
    cases show that the 5.1 branch, with no `OperationTimeoutSeconds` key, downloads.

  **Taking the function from the parse tree is the third exception**, beside
  `test-agentspace-guard.ps1`'s case 6 and PowerShell 7's case, to the rule that a test runs a
  script only as a subprocess ([conformance.md, `box/windows/`'s
  tests](conformance.md#boxwindowss-tests)).

### Which checks show it, on Windows

**Every behavior this section adds is shown by a conformance case against stand-ins in
E0.12-T04-S02, by a crate test in E0.12-T03-S06, by a `box/windows` test in E0.12-T03-S07, or by
`windows/amd64`'s live check in E0.12-T05-S02** (D100, D101), with the same harness and rules as
v0.12's Linux rows ([Which checks show it](#which-checks-show-it)). A stand-in shows what the
operator sends and how it reads the answers; only the live check shows a Windows host doing it.

| Behavior | Shown by |
|---|---|
| `deploy -Host <project> -Platform windows/amd64` creating a stack: `ssm get-parameter` for `/aws/service/ami-windows-latest/Windows_Server-2025-English-Full-Base`, then `ImageId=<image>`, `RootVolumeGiB=30`, `HostOs=windows` and `InstanceType` last, each one argument; updating it: no `ImageId`, `RootVolumeGiB` or `HostOs`; the stack `agentspace-windows-amd64-host-<project>` | Conformance case, E0.12-T04-S02, through the stand-in `aws`'s log |
| `stack-parameters.json` naming `HostOs` refused for the original host and for a new host | Conformance case, E0.12-T04-S02 |
| The template's Windows branch: its agentspace lines byte for byte `box/windows/sshd_config.agentspace`'s; the original host's stack's change set empty with `HostOs` added | A test of the template by E0.12-T03-S03; the change set live, by the same story, before its merge (D44, D94) |
| The operator's certificate for a Windows host: principal `agent`, key ID `operator-<project>.windows-amd64`; the alias file's `User agent` | Conformance case, E0.12-T04-S02, with a throwaway CA |
| `sync`'s nine rows on `windows/amd64`: each program's arguments, the staging paths, the build's `GOOS=windows`, `GOARCH=amd64` and `localswim-windows-amd64.exe`, and every message as Linux's | Conformance case, E0.12-T04-S02, with stand-in `ssh`, `scp` and `go`; the build's arguments by `agentspace-sync`'s crate test |
| Every remote command to a Windows host in the encoded form: decoding to UTF-16LE, no `=`, at most 8,191 characters; the zone inside it and not on the line | Crate test of `agentspace-windows`, E0.12-T03-S06; the arguments by the conformance case |
| The patch check and the horizon sent with `AWS-RunPowerShellScript`, each as a JSON value of `--parameters`, `{"commands":["<command>"]}`, never the shorthand `commands=` (pins P17 and P18); the horizon's digits as one word; the patch check's command naming `C:\Program Files\PowerShell\7\pwsh.exe` (pin P18); the Windows phase message and `cat C:/ProgramData/agentspace/patch.log` in the deadline's and failure's messages | Conformance case, E0.12-T04-S02; the guard's JSON by `agentspace-guard`'s crate test, E0.12-T03 (pin P17) |
| The horizon's command writing the digits then one LF, or the digits alone, never a CR, with `[IO.File]::WriteAllText` (pin P12) | Crate test of `agentspace-windows`, E0.12-T03-S06, which shows the bytes (pin P12); the file on a host, live, E0.12-T05-S02 |
| The boot task removing this boot's state files and keeping `last-patch-reboot`, in place of growing `C:` and starting the patch task writing their markers, and its seam set in part refused (pin P17) | `box/windows` test, E0.12-T03-S07; the real grow and the task's start at a real boot, live, E0.12-T05-S02 |
| The patch check's four answers from the task and this boot's markers, a marker from before the boot not counted, and its seam set in part refused (pin P17) | `box/windows` test, E0.12-T03-S07; the check run by Run Command on a host, live, E0.12-T05-S02 |
| The push to a Windows host: the Windows zone ID sent unconverted, `AGENTSPACE_TIMEZONE` taking its place, a zone outside the pattern sent empty, the stamp over the ID | Conformance case, E0.12-T04-S02 |
| `bootstrap` on a Windows host: its folder, its `scp` then its `ssh`, its failure on either | Conformance case, E0.12-T04-S02 |
| The idle check's rules, D78's worker rules with `conhost.exe` passed over, the horizon's parse and its twins, a file older than the boot ignored, and a seam set in part refused | `box/windows` test, E0.12-T03-S07 |
| The `sshd_config` edit: the lines at the top, a block anywhere replaced, every other line byte for byte, no write and no restart when unchanged, a begin line with no end refused with the file unchanged, a failed test keeping both files, and the `PerSourcePenaltyExemptList` line written when the probe's output holds the keyword and not otherwise (pin P17) | `box/windows` test, E0.12-T03-S07 |
| The restart rule: no restart after a login this boot, with a worker running, or within 15 minutes of the last; a restart otherwise, with no marker; `patch-failed` on a failed result | `box/windows` test, E0.12-T03-S07 |
| PowerShell 7 from the pinned release: the same three constants and the same function in `install.ps1` and `bootstrap.ps1`, each call under the check that keeps a PowerShell 7 in place, no winget and no newest release; the MSI installed with the hash given, refused with a hash that differs or no such asset, each refusal installing nothing (D103) | `box/windows` test, E0.12-T05-S03; a new host's first provisioning run reaching `ready` with it, live, D103's clean rerun |
| The CloudWatch agent's pin: `install.ps1`'s three constants the table of [Which CloudWatch agent a host gets](#which-cloudwatch-agent-a-host-gets), each matched by its shape first; `bootstrap.ps1` holding none; `box/windows/cloudwatch-agent.json` byte for byte that section's block | `box/windows` test, E1.0-T00-S03 |
| The agent's step 10 (D121, option A): the script's one call of `Install-AgentspaceCloudWatchAgent` exactly, its 12 arguments (plant `W-CALLARGS`), between steps 9 and 11 (`W-PLACE`), the function naming no URL, program, path or service of its own (`W-OWNPATH`); a host with none installing (the download from the version-pinned URL, the hash checked before `msiexec`, the exact `msiexec` and ctl calls, the record written, `(installed)`); a hash that differs refusing with no `msiexec` and no ctl, the file removed; left alone when pinned, applied, running and automatic; another version replaced; a record that differs re-applied; a manual start type set to `Automatic`; a stopped service applied again (`W-STOPPED`); `msiexec`'s 3010 an install (`W-3010`) and any other non-zero exit its reason (`W-MSIEXIT`); each failure, the staged config missing and `Set-Service` failing among them, its warning alone on stderr; the two checks after the install (`W-CHECK`); the record written after a success (`W-RECORD-NEVER`) and only after the check passes (`W-RECORD-EARLY`); the new code parsing under Windows PowerShell 5.1 | `box/windows` test, E1.0-T00-S03 |
| The ctl's output drained (D121, as amended at the review): with a ctl stand-in that writes on both streams, a success putting the `Installed:` line alone on stdout, and a failure the step's warning alone on stderr and none of the ctl's lines on stdout | `box/windows` test, E1.0-T00-S03; plant `W-PASSTHROUGH` |
| The wait for `Running` (D121, as amended at the review): `$cloudWatchServiceWaitSeconds` `30` (`W-WAITSECS`); its one call exactly (`W-NOWAIT`, `W-WAITFOREVER`); a service the ctl leaves starting, reading `Running` once waited for, reported installed (`W-NOWAIT`); a service that never reads it waited for once, with the case's limit, and the run ending within it (`W-WAITFOREVER`), then the "after the install" reason (`W-WAITCATCH`) and no record (`W-RECORD-EARLY`) | `box/windows` test, E1.0-T00-S03 |
| The run cases kept off the laptop's services: every generated driver defining the `Get-Service` and `Set-Service` stand-ins ahead of its `try`, shown failing on a planted driver without them; every run passing the service name `AgentspaceTestCloudWatch` | `box/windows` test, E1.0-T00-S03 (architect, 2026-11-30) |
| The bounds (D121, as amended): the download's exact call, `Invoke-WebRequest @download`, its hashtable exactly `-UseBasicParsing`, `-Uri`, `-OutFile` and `-TimeoutSec 600`, and `OperationTimeoutSeconds = 60` added to it once, only under exactly `$PSVersionTable.PSVersion.Major -ge 7`; `$cloudWatchCtlLimitSeconds` `120`, and the ctl's one call through `Invoke-AgentspaceProgramLimited` with it; a ctl that outlasts its limit stopped at it, reported with its reason and leaving the record as it was; `taskkill` by its full path and the PID from `$process`, each line exactly; `msiexec` waited for with no limit and never stopped | `box/windows` test, E1.0-T00-S03; plants `W-NOTIMEOUT`, `W-NOSTALL`, `W-STALLALWAYS`, `W-CTLSECS`, `W-CTLWAIT`, `W-MSILIMIT`, `W-TASKKILL-BARE` and `W-TASKKILL-PID` |
| A host running only the agent, 3 CPU-seconds a check, read idle against the shipped `box/windows/idle.conf`: retired, the CPU is no longer read (D156 T8) and the proof stop's cases of `test-agentspace-idle-check.ps1` replace it | `box/windows/tests/test-agentspace-idle-check.ps1`, E1.0-T00-S03 (D121); E1.05-T01-S02 |
| `delivery.rs`'s spec list naming `cloudwatch-agent.json`, so the operator carries it to a Windows host | Crate test of `agentspace-windows`, E1.0-T00-S03 |
| The agent on a real Windows host: the ctl's `fetch-config -s` starting the service, the metrics in the console | Not shown in E1.0-T00-S03: no Windows host is made for it (D120). The first Windows host made after the install is its first run |
| **`windows/amd64`'s live check**: the lease `pending`, then its run making the host from the image the parameter named, and the lease `ready`; the first boot's log; `sync`'s `Installed:` lines; the bootstrap's tools each found by `command -v` in Git Bash over the lease's alias; `localswim` answering from Git Bash; `DefaultShell` Git Bash's; Terry's sign-ins as `agent` (D52); a desktop-app session working a card on the board; the release letting the guard stop the host within D56's bound | Live check, E0.12-T05-S02 (D100), with instance, volume and image IDs and the host's computer name masked in its record |

### What T05-S02 measures

**These are open on this page until E0.12-T05-S02's record answers them**, each by a command:
- **The desktop app's session with Git Bash** as the login shell, which the spike could not show
  (D97); if it fails, Windows PowerShell 5.1 is the fallback, and the change goes back to D97.
- **How long the patch run takes** on the image the host was made from, and after a stop of some
  days, against the task's 20 minutes and `up`'s 15 (the spike's finding on Question 7).
- **Whether a restart of the `sshd` service ends the sessions open at that moment**.
- **Whether Windows PowerShell 5.1, as the login shell, passes the push's stdin on** to the program
  its remote command starts; with Git Bash it does.
- **Whether winget works in the bootstrap's session**, and so which column of [The tools](#the-tools)
  each tool took.
- **Whether the machine `PATH` and `agent`'s tool folders reach a new ssh session**, by
  `command -v` for each tool and `localswim`.
- **The idle check's lines with a lease held and the host idle**, against 6 CPU-seconds per check.
- **No restart that Windows Update schedules by itself**, by the System event log over the
  session.
- **`sync`'s patch wait on a new host's first boot answers within its wait, not by its 30-minute
  limit** (architect, 2026-11-26, for v0.12-T02, pin P18), the patch check naming PowerShell 7 by
  its full path.

## The AWS side

**Nothing on this page names an account ID, a VPC, a subnet or an instance ID.** Account-specific
values live in the stack parameters file, `%USERPROFILE%\.agentspace\stack-parameters.json`, which is
never committed (D37; docs/state.md).

### The stack

**One CloudFormation stack per host, in the host's region, every one from the one template** (D44;
D183 R1): `us-east-2` for every host made before v1.11 and for every stack `deploy` creates.
- **Every `linux/arm64` host's stack that a writer names is `agentspace-host-<project>`**,
  swimcoach's included (D128), the name its record holds
  (D44, D55). The project is a normalized lease project ([lease-api.md,
  Project](lease-api.md#project)), so the name always starts with a letter, as CloudFormation
  requires, and is at most 48 characters. **From v0.12 a host not on `linux/arm64` has the stack
  `agentspace-<os>-<arch>-host-<project>`**, at most 62 characters (D91; [A host's platform and
  its names](#a-hosts-platform-and-its-names)), from the same template.
- **Each stack holds its own role, instance profile, security group, instance and alarm**, and
  nothing is shared between stacks, so deleting one host's stack touches no other (D44). **Only
  `retire` deletes a stack, one host's at a time** ([retire](#retire); D104, D128).

**Parameters:**

| Parameter | Type | Default | Set by | Notes |
|---|---|---|---|---|
| `InstanceType` | String | `m9g.xlarge` | The template; for every host, `deploy -Host <project> -InstanceType <type>` alone, which a provisioning run gives its deploy step from its project's `pending` leases (D67, D68, D71); from v0.12, for a stack `deploy` creates on a platform other than `linux/arm64` with no `-InstanceType`, that platform's type from [the platform seam](#the-platform-seam), `m8a.xlarge` on `linux/amd64` (architect, 2026-11-26, for v0.12-T01, pin P41). Never the stack parameters file, from v0.09 | Changing it on an update stops and restarts the instance; the disk is kept. A new host starts at the default unless `-InstanceType` is given (D55). Read back after every deploy into the host's record as `instance_type` (D67). The default is `m`'s type in the EC2 driver's map (D65), so a host made with no type meets the default size. |
| `ImageId` | EC2 image ID | None (dev lead, 2026-11-28, for v1.0-T00, pin L5; D111). The template's default, a pinned Ubuntu 26.04 LTS arm64 image of one region, is removed | `deploy`, when it creates a stack, on every platform, `linux/arm64` included: the image that platform's public parameter names, read with `ssm get-parameter` once then ([The platform seam](#the-platform-seam); D94; architect, 2026-11-26, for v0.12-T01, pin P43; dev lead, 2026-11-28, for v1.0-T00, pin L2) | MUST NOT be changed on a live stack: it replaces the instance and destroys its disk. So no `deploy` passes it to a stack that exists, and an update keeps its previous value on every platform, since a kept host patches itself (D46). The resolved ID is never printed unmasked or written to the repository (architect, 2026-11-26, for v0.12-T01, pin P43). **The template MUST NOT give it a default**: an image ID exists in one region only, so every stack `deploy` creates is given its platform's image, and a creation without `ImageId` is refused by CloudFormation, never served by an image of another region (D111; pin L5). **The stack parameters file MUST NOT name it** ([deploy](#deploy), step 2; pin L4). |
| `SubnetId` | Subnet ID | None | The stack parameters file, for a stack `deploy` creates | A subnet that assigns a public IPv4 address at launch, as a default VPC's do. |
| `VpcId` | VPC ID | None | The stack parameters file, for a stack `deploy` creates | The subnet's VPC. |
| `RootVolumeGiB` | Number, at least 8 | `20` | The template; from v0.12, `deploy`, when it creates a `windows/amd64` stack: `30`, the Windows image's minimum (D97; [The platform seam](#the-platform-seam); N3; architect, 2026-11-26, for v0.12-T02, pin P16); its default, `8` until D132, is `20`, a new Linux host's root; an update MUST NOT pass it (D132) | A new host's root. Grown later with `grow`; an update keeps the stack's own value. |
| `HostOs` (from v0.12) | String, `linux` or `windows` | `linux` | `deploy`, when it creates a `windows/amd64` stack: `windows`; never passed otherwise, so a Linux stack keeps its first boot (N2; architect, 2026-11-26, for v0.12-T02, pin P15) | Picks the first-boot user data: `windows` the Windows branch ([The template's Windows first boot](#the-templates-windows-first-boot)), `linux` the two branches below, unchanged. A stack parameters file naming it is not valid ([deploy](#deploy), step 2). |
| `SshPublicKey` | String | None | `deploy`, from `%USERPROFILE%\.ssh\id_ed25519.pub`, when it creates a host's stack (P13) | Installed for the login user at first boot only ([Q13](#open-questions)). |
| `HostName` | String | None (D128) | `deploy`, whenever it creates a stack: the stack's name | The alarm's name and the `Name` and `project` tags. **The template MUST NOT give it a default** (D128): every stack names its host, and an update passes none, so every stack keeps the value it has (D44; P5, architect, 2026-11-20, for v0.07-T01). |
| `CaPublicKey` | String | Empty | `deploy`, when it creates a host's stack: the CA's public key, type and base64 only ([deploy](#deploy), step 3) | When not empty (the condition `HasCaPublicKey`), the first-boot user data writes it to `/etc/ssh/agentspace_ca.pub`, followed by one LF, with its sshd drop-in, so a new host trusts the CA before the operator first connects (D44; P5, P8). A public key, which MAY be seen in the stack's parameters. |

**A host's stack that exists is updated with every parameter's previous value**
(`UsePreviousValue`), but `InstanceType` when `deploy -Host <project> -InstanceType <type>` gives
one (P13, architect, 2026-11-20, for v0.07-T01; [deploy](#deploy), step 4).

**Resources:**
- **An IAM role** for EC2, and an instance profile for it. **From E1.1-T01-S01 (#0283; D134, pins
  P1 and P3) the role holds two inline policies and no managed policy**: `ManagedPolicyArns` is
  gone, and with it the AWS managed policy `AmazonSSMManagedInstanceCore`, which the role held
  until then. Its `Properties` hold, after `AssumeRolePolicyDocument` and before `Tags`, exactly:

  ```yaml
        Policies:
          - PolicyName: cloudwatch-agent-metrics
            PolicyDocument:
              Version: "2012-10-17"
              Statement:
                - Effect: Allow
                  Action: cloudwatch:PutMetricData
                  Resource: "*"
                  Condition:
                    StringEquals:
                      cloudwatch:namespace: CWAgent
          - PolicyName: systems-manager-agent
            PolicyDocument:
              Version: "2012-10-17"
              Statement:
                - Effect: Allow
                  Action: ssm:UpdateInstanceInformation
                  Resource: "*"
                - Effect: Allow
                  Action:
                    - ssmmessages:CreateControlChannel
                    - ssmmessages:CreateDataChannel
                    - ssmmessages:OpenControlChannel
                    - ssmmessages:OpenDataChannel
                  Resource: "*"
                - Effect: Allow
                  Action:
                    - ec2messages:AcknowledgeMessage
                    - ec2messages:DeleteMessage
                    - ec2messages:FailMessage
                    - ec2messages:GetEndpoint
                    - ec2messages:GetMessages
                    - ec2messages:SendReply
                  Resource: "*"
  ```

  - **`cloudwatch-agent-metrics` is the CloudWatch agent's, from E1.0-T00-S03 (#0287; D120,
    D121), and is unchanged byte for byte.** It is write-only, to metrics in the `CWAgent`
    namespace alone, and the role MUST keep it (D120). Amazon's `CloudWatchAgentServerPolicy`,
    which is broader, MUST NOT be attached, and from #0283 any other managed policy MUST NOT
    be attached either (D134, P1).
  - **`systems-manager-agent` is the SSM agent's, and allows eleven named actions and nothing
    else**: no wildcard action, no `ssm:Get*`, no `ssm:Describe*` and no Parameter Store read
    (D134, P1). Its three statements follow `AmazonSSMManagedInstanceCore`'s own three: one action
    of its first, and its second and third whole, so each can be held against AWS's policy line by
    line.
    - **`ssm:UpdateInstanceInformation`** is the agent's heartbeat, which makes the `PingStatus`
      that `up`, `sync` and `status` read. Without it a host never reads `Online`.
    - **The four `ssmmessages` calls** open the session channels behind every ssh, and so `sync`
      and `bootstrap`. From SSM Agent 3.3.40.0 on, Run Command's documents come through them too.
    - **The six `ec2messages` calls are Run Command's documented fallback**, AWS's own minimum for
      Run Command and an older agent's only path. An agent of 3.3.40.0 or later uses `ssmmessages`
      whenever it is allowed, so nothing agentspace runs today is known to need them; they are kept
      as that fallback, and MUST NOT be read as load-bearing for a current agent.
    - **`Resource` is `"*"` in all three statements** (D134, P3), as AWS's own minimal policies
      write it. `ec2messages` and three of the `ssmmessages` calls take no resource; the other
      two, `ssmmessages:OpenDataChannel` and `ssm:UpdateInstanceInformation`, could be narrowed
      only to the account and Region, which restates where the credentials already work.
  - **Why the role allows only this:** a project's agents run on the host, and any process there
    can use the role. Until #0283 the managed policy let them read every Parameter Store parameter
    in the account (D119). Session Manager (the tunnel behind ssh) and Run Command (the patch
    check, `up`'s and `sync`'s waits, the guard's horizon) are all agentspace uses Systems Manager
    for, and every `ssm:` action the managed policy granted beyond `UpdateInstanceInformation`
    serves State Manager, Inventory, Patch Manager, Distributor or Parameter Store, none of which
    agentspace uses. A call outside the twelve actions the two policies allow is denied.
  - **An `AccessDenied` for `ssm:ListInstanceAssociations` in the SSM agent's log is expected, and
    is not a fault.** The agent polls State Manager for associations, agentspace makes none, and
    the refused poll touches neither sessions nor Run Command.
  - **The account ID stays visible to any process on a host with the role, as decided**
    (decisions.md's Q24, closed, and D134; not this page's Q24): Terry accepted it on 2026-12-02.
    The instance identity document in instance metadata names it, with IMDSv2 required as with
    IMDSv1, and only a container on a host, one hop further, loses it. An account ID grants
    nothing alone, and AGENTS.md's rule still keeps it out of the repository. **An agent on a host SHOULD still run its AWS-reaching
    tools with `AWS_EC2_METADATA_DISABLED=true`**, as ItineraryWatch's D45 does, so a tool never
    picks up the role's credentials by default.
  - **The agents need nothing else for their config** ([Which CloudWatch agent a host
    gets](#which-cloudwatch-agent-a-host-gets)): `InstanceId` comes from instance metadata, not
    `ec2:DescribeTags`; a `file:` config needs no `ssm:GetParameter`; and with no `logs` section it
    needs no `logs:` action. `AmazonSSMManagedInstanceCore` never gave the CloudWatch agent any of
    those either.
  - **The role has no `RoleName`, so an update modifies it in place and never replaces it**, and
    `CAPABILITY_IAM`, which `deploy` already passes, covers an inline policy. **The first update of
    each stack after #0283's install changes the role (`ManagedPolicyArns` removed, `Policies`
    grown by one) and the instance (`MetadataOptions` added, below), both in place, and every later
    `deploy` of that stack is empty again.** Its change set MUST be exactly a Modify of `Role` and a
    Modify of `Instance`, each with Replacement `False`; anything else MUST stop that stack's
    update (D134, P3).
  - **No agentspace program calls CloudWatch or Systems Manager from a host**: the agents on each
    host do, with the instance's role. The operator's own calls ([Calls by
    command](#calls-by-command)) are the laptop's, and unchanged.
- **A security group with no inbound rules** and all outbound traffic allowed. Nothing reaches the
  host but Session Manager.
- **The instance**, in the subnet, with the role, the security group, shutdown behavior `stop`,
  and an encrypted `gp3` root volume of `RootVolumeGiB` that is deleted with the instance.
  **From E1.1-T01-S01 (#0283; D134, P2 and P3) it requires IMDSv2**, in its `Properties` after
  `InstanceInitiatedShutdownBehavior` and before `BlockDeviceMappings`, exactly:

  ```yaml
        MetadataOptions:
          HttpEndpoint: enabled
          HttpTokens: required
          HttpPutResponseHopLimit: 1
  ```

  A metadata request without a session token is refused, and a hop limit of 1 keeps the token from
  a container behind the host's own network (nothing in `box/` runs one). `HttpProtocolIpv6` and
  `InstanceMetadataTags` are left unset, so both are `disabled`. The instance's own values take
  precedence over the account's and the image's defaults. The SSM agent, the CloudWatch agent and
  cloud-init run on the host itself, and are expected to read metadata with IMDSv2, which the
  install's live check shows (D134, U3). **Windows's EC2Launch v2 under
  IMDSv2 is not yet shown live**, and is shown when a Windows host next starts (D134). The
  instance's first-boot user data updates and upgrades packages, installs `git`, `tmux`, `jq`,
  `ripgrep` and `unzip`, adds `SshPublicKey` to the login user's authorized keys, and, when `CaPublicKey` is
  not empty, installs it with its sshd drop-in. Nothing in it runs again after the first boot.
- **A CloudWatch alarm**, `<HostName>-idle-backstop`, on the
  instance's average `CPUUtilization`: under 1% for 24 periods of one hour (24 hours), `Period`
  3600 and `EvaluationPeriods` 24, with missing data counted as not breaching, and the action of
  stopping the instance (D58, D63). Its description is
  `Stops ${HostName} after 24 hours averaging under 1% CPU.`, with the stack's `HostName` in place
  of `${HostName}`. **It is the backstop for a host whose idle check has died, idle, with the
  laptop away** ([Idle stop, as the laptop sees it](#idle-stop-as-the-laptop-sees-it)). Until
  v0.08 it was 36 periods of 5 minutes (3 hours), which stopped a host under a quiet held lease
  (#0043, OBE once v0.08 is live). **The change is in place**: each stack's next update modifies
  the alarm and nothing else (D58), and a host's stack takes it at its next `deploy -Host` or
  `provision`, its parameters kept.

**Tags:** the stack is deployed with the tag `project=<stack>`: `project=agentspace-host-<project>`,
or from v0.12
`project=agentspace-<os>-<arch>-host-<project>` for a host not on `linux/arm64` (architect, 2026-11-20, for v0.07-T01: D44 names
the instance's tags, not the stack's). The instance carries `Name` and `project`, both `HostName`'s
value; the role carries `project`; the security group carries `Name`.

**Output:** `InstanceId`, the instance's ID. The operator reads it into its host's record in the
host registry (D45).

**What the laptop's AWS identity needs:** rights to deploy and describe the stack and create its
IAM role (`CAPABILITY_IAM`) and pass it to the instance (`iam:PassRole`), to create and change the
stack's CloudWatch alarm, to describe, start and stop the instance, to describe and modify its
volume, and to use Session Manager (describe instance information, send a command, read its
invocation, start a session). The operator reads no credentials itself: every call uses whatever
the AWS CLI is signed in with. Today that is an administrator signed in with `aws login`, which
gives short-lived credentials, whose expiry is #0034's case ([AWS failures](#aws-failures)).
**A host adds no new permission** (D44): every call a host needs is one v0.06's commands already
made, against its own stack and instance, and this list gains no service. **Nor does the guard**:
it describes and stops instances and sends a Session Manager command, each of which `status`,
`down` and `up` already do ([guard](#guard)). **Nor does a size** (D67): a resize is an update of
the stack's `InstanceType`, which `deploy -Host <project> -InstanceType <type>` already made, and
recording the type reads the `cloudformation describe-stacks` answer `deploy` already gets. **A
platform adds one read** (D94; architect, 2026-11-26, for v0.12-T01, pin P43): creating a stack, on every platform
from v1.0-T00 (D111; pin L2), `deploy` reads one public Systems Manager parameter, Canonical's, or on
`windows/amd64` Amazon's, so the list
above gains reading a public parameter, which today's administrator sign-in already has; it reads
no parameter of the account's own and writes none. Every other call a `linux/amd64` host needs is
one a `linux/arm64` host's commands already make. **`retire` adds one right** (D104): to delete a stack, and
with it the stack's role, instance profile, security group, instance, volume and alarm, which
today's administrator sign-in already has. **The role's inline policy adds one right** (D120):
putting an inline policy on the stack's role (`iam:PutRolePolicy`, and `iam:DeleteRolePolicy` when
a stack is deleted), which today's administrator sign-in already has. The laptop itself makes no
CloudWatch call for the agent. **#0283's role and options add two** (D134): detaching the managed policy
from each stack's role at its first update after the install (`iam:DetachRolePolicy`), and
setting the instance's metadata options (`ec2:ModifyInstanceMetadataOptions`), both of which
today's administrator sign-in already has; its second inline policy is put with the same
`iam:PutRolePolicy`.

### Calls by command

**Every call passes `--region <the host's region>` (D183 R2); the ones marked JSON also pass
`--output json`.** Of
those, the output is read as [What is read from each answer](#calls-by-command) below says, and
the rest are checked by their exit code alone. **Every call is per host:** `<stack>` is the
command's host's stack  and `<id>` the instance ID in that host's record
([Which host a command acts on](#which-host-a-command-acts-on)). **A command line that needs a
host and names none makes no call**, since the command line refuses it (D128). **v0.08 adds**
`sync`'s patch wait, and `grow`'s refusal of a `-GiB` of 0 or less before any call. **v0.09 adds
no call to any command**: every `deploy` already reads
`cloudformation describe-stacks` after `cloudformation deploy`, and reads the instance type from
that answer (architect, 2026-11-23, for v0.09-T01, pin P23), and `provision`'s reading of the
lease state file, under its lock, is a file read. **v0.12 adds one call, to one command**:
`deploy`'s `ssm get-parameter` when it creates a stack on a platform other than `linux/arm64`
(architect, 2026-11-26, for v0.12-T01, pin P43). **v0.12-T06 adds one command, `retire`, and with
it one call no command made before**, `cloudformation delete-stack` (D104). **v1.0-T00 adds no
call of a new kind** (dev lead, 2026-11-28, pin L2): `deploy`'s `ssm get-parameter` is made when
it creates a stack on `linux/arm64` too. **Every call passes `--region us-east-2`** (D107,
D111; pin L1), **until v1.11, from which every call about a host passes its region**, and a
stack's creation the current region (D183 R1, R2, R7). A command line without `-Platform`, or with
`-Platform linux/arm64`, makes exactly the calls it made before v0.12, but for that addition, and a
host's `<stack>` is its platform's name. **The `ssm send-command` document below,
`AWS-RunShellScript`, is the host's platform's Session Manager document** ([The platform
seam](#the-platform-seam); architect,
2026-11-26, for v0.12-T01, pin P42),
`AWS-RunShellScript` on both Linux platforms and `AWS-RunPowerShellScript` on `windows/amd64`,
where the patch check's and the guard's horizon's `--parameters` is a JSON value,
`{"commands":["<command>"]}`, in place of `commands=<command>` ([Windows hosts](#windows-hosts);
architect, 2026-11-26, for v0.12-T02, pins P17 and P18).

**v1.11 adds two commands** (D183 R4, R5): `region`, which makes no call, and `network`, which
names no host and whose every call passes `--region <region>`, the region its `-Region` gives, in
place of `us-east-2` ([network](#network)). It adds one call no command made before,
`ec2 describe-availability-zones`.

| Command | AWS CLI calls, in order |
|---|---|
| Any but `ca` and `retire`, and the ProxyCommand, when the host's record holds no instance ID | `cloudformation describe-stacks --stack-name <stack>` (JSON) |
| `deploy -Host` | `cloudformation describe-stacks --stack-name <stack>` (JSON), the existence check ([deploy](#deploy)), and nothing more when its `StackStatus` fails it; then `cloudformation deploy --stack-name <stack> --template-file %USERPROFILE%\.agentspace\operator\<hex>\agentspace.yaml --capabilities CAPABILITY_IAM --no-fail-on-empty-changeset --tags project=<stack>`, the template in the command's own folder ([The operator's folder, one per command](#the-operators-folder-one-per-command)), and then: creating the stack, `--parameter-overrides SshPublicKey=<key> SubnetId=<subnet> VpcId=<vpc> HostName=<stack> CaPublicKey=<CA key>`, with `InstanceType=<type>` last when `-InstanceType` is given, and, on every platform, `linux/arm64` included (dev lead, 2026-11-28, for v1.0-T00, pin L2), first `ssm get-parameter --name <parameter>` (JSON) for the platform's image, after the existence check and before `cloudformation deploy`, then `ImageId=<image>` after `CaPublicKey=<CA key>` and, from v0.12, on a platform other than `linux/arm64`, `InstanceType=<type>` always last, `-InstanceType`'s or the platform's (architect, 2026-11-26, for v0.12-T01, pins P41 and P43), each `Name=value` one argument, `CaPublicKey=<CA key>` included though the key holds a space; updating it, no `--parameter-overrides` at all, or `--parameter-overrides InstanceType=<type>` when `-InstanceType` is given (output passed through); then `cloudformation describe-stacks --stack-name <stack>` (JSON), read for `InstanceId` and `InstanceType`; then `sync`'s. The order of the overrides is confirmed by the architect, 2026-11-20, for v0.07-T01. A failure before `cloudformation deploy`, deploy's step 4's removal from the record included, makes no later call. **None at all** when the host's `provision.lock` is held or cannot be taken, which `deploy` finds before the existence check (architect, 2026-11-23, for v0.09-T01, pin P34) |
| `deploy -Host`, creating a stack with a network listed for the current region (from v1.11) | Between the existence check and the image's `ssm get-parameter`, at step 2's place: `ec2 describe-instance-type-offerings --location-type availability-zone --filters Name=instance-type,Values=<types>` (JSON), `<types>` the platform's ladder then the size asked when it is not one of them, joined by commas; then, only when a zone is a candidate, `ec2 describe-instances --filters Name=tag:project,Values=agentspace-host-*,agentspace-*-host-* Name=instance-state-name,Values=pending,running,shutting-down,stopping,stopped` (JSON); then the rest of the row above, `SubnetId=<subnet>` and `VpcId=<vpc>` being the chosen zone's subnet and the network's VPC. **With no zone, nothing more** ([Where a new host goes](#where-a-new-host-goes); D183 Z1, Z2). **With no network listed, neither call**, and the row above as it is (Z3); an update makes neither (Z4). **From v1.11 every call of a creation after the existence check, with a network listed or without, names the current region as `--region`, and the existence check the record's** (D183 R7); with another region than us-east-2 current and no network listed, the existence check is the only call |
| `bootstrap` | The start and wait's below, then nothing more from AWS: the bootstrap goes over SSH, whose nested `up` makes its own calls and a tunnel |
| `provision` | `deploy -Host`'s, without its `sync`, with `-InstanceType <type>` when its step 4 found a type and without it otherwise (D68, D71); then the start and wait's; then `sync`'s, its patch wait included, and `bootstrap`'s; then the `resync`'s `sync`, the same calls again. The `resync` alone adds one `scp` right after its install, the read-back of the install's warnings ([provision](#provision), step 7; D138 S1), which makes no AWS call of its own beyond the nested `up` and tunnel every scp makes. Its first and last steps, the registry and `place_pending`, make none (D48), nor does its reading of the lease state file, under the lease state lock it releases before its first call (pin P26); a lease state lock not taken, or a lease state file that cannot be read or is not valid, fails the deploy step before any call |
| `up`, `sync`: [start and wait](#starting-a-host-and-waiting-for-it) | `ec2 describe-instances --instance-ids <id>` (JSON); if stopped, `ec2 start-instances --instance-ids <id>` (JSON); if stopping, `ec2 wait instance-stopped --instance-ids <id>`, then `ec2 start-instances`; `ec2 describe-instances` again, for the launch time, only if it was `running` (FB-09) and is not the instance a nested `up` was told is ready (D172 K13), for which it makes no further call; while waiting, every 5 seconds, `ssm describe-instance-information --filters Key=InstanceIds,Values=<id>` (JSON), and once that is `Online`, `ssm send-command --instance-ids <id> --document-name AWS-RunShellScript --comment "agentspace up: patch check" --parameters commands=<question>` (JSON) and up to 20 of `ssm get-command-invocation --command-id <command id> --instance-id <id>` (JSON) |
| `sync` | The above; then, after its install, [the patch wait](#the-patch-wait)'s: every 5 seconds `ssm describe-instance-information --filters Key=InstanceIds,Values=<id>` (JSON), and while that is `Online`, `ssm send-command --instance-ids <id> --document-name AWS-RunShellScript --comment "agentspace sync: patch check" --parameters commands=<question>` (JSON) and up to 20 of `ssm get-command-invocation --command-id <command id> --instance-id <id>` (JSON), until the answer is `patched`, or `failed`, after which no other check is made (P21). No `ec2 describe-instances` of its own: the wait never reads the launch time. The rest goes over SSH, and each ssh or scp makes its own nested `up`'s calls and a tunnel |
| `down` | `ec2 stop-instances --instance-ids <id>` (JSON) |
| `status` | `ec2 describe-instances --instance-ids <id>` (JSON); `ec2 describe-volumes --volume-ids <vol>` (JSON), but none for an instance that is `shutting-down` or `terminated` with no root volume ([status](#status); #0278); if running, `ssm describe-instance-information --filters Key=InstanceIds,Values=<id>` (JSON) |
| `status -All`, `down -All`, `sync -All` | The single command's calls for each host in turn, in the registry's order, none for a host it skips ([Every host at once](#every-host-at-once--all)). One call never names two instances. `status -All` makes no other call: a host's launch time is read from the `ec2 describe-instances` answer its report already reads ([status](#status)). Its calls are the same when the lease state file is missing, cannot be read or is not valid (P18, architect, 2026-11-21, for v0.08-T01) |
| `grow` | `ec2 describe-instances --instance-ids <id>` (JSON); `ec2 describe-volumes --volume-ids <vol>` (JSON); `ec2 modify-volume --volume-id <vol> --size <new>` (JSON). None when `-GiB` is 0 or less, which is refused first ([grow](#grow)) |
| `guard` | For each `ready` record with no instance ID, in the registry's order, `cloudformation describe-stacks --stack-name <stack>` (JSON); then, when any host has an instance ID, one `ec2 describe-instances --filters Name=instance-id,Values=<id>,<id>,...` (JSON), the IDs in the registry's order joined by commas, `Name=instance-id,Values=...` one argument (architect, 2026-11-21, for v0.08-T01, S01 batch); then, for each due host whose provisioning lock is free, in the registry's order, `ec2 stop-instances --instance-ids <id>` (JSON); then, for each running host the run did not stop, in the registry's order, `ssm send-command --instance-ids <id> --document-name AWS-RunShellScript --comment "agentspace guard: lease horizon" --parameters commands=<command>` (JSON). No `ssm get-command-invocation`. One call never stops or sends to two instances ([guard](#guard)). **No call at all** when `guard.lock` is held or cannot be taken, when the host registry cannot be read or is not valid, or when the lease state file is missing, cannot be read or is not valid (steps 1 to 3; P18, architect, 2026-11-21, for v0.08-T01) |
| `ca` | None |
| `retire` (from v0.12-T06) | `cloudformation describe-stacks --stack-name <stack>` (JSON), read for `Stacks[0].StackStatus`, and nothing more when the stack does not exist, is `DELETE_COMPLETE`, or is in another operation; then, unless it is `DELETE_IN_PROGRESS`, `cloudformation delete-stack --stack-name <stack>` (JSON); then `cloudformation describe-stacks --stack-name <stack>` (JSON), read the same way, after each 10-second pause, until the stack is gone, is `DELETE_FAILED` or any status but `DELETE_IN_PROGRESS`, or 30 minutes have passed ([retire](#retire), steps 6 to 8; architect, 2026-11-28, for v0.12-T06, pins P4 and P15). No `ec2` or `ssm` call, and no read of the instance ID. **None at all** when the command line refuses it, the host has no record, its `provision.lock` is held or cannot be taken, the lease state lock is not taken, the lease state file cannot be read, a live lease of the project on the platform exists, or step 5's write fails |
| `region` (from v1.11) | None |
| `network -Region <region>` (from v1.11) | `ec2 describe-availability-zones --filters Name=state,Values=available Name=zone-type,Values=availability-zone` (JSON), each filter one argument; then `cloudformation describe-stacks --stack-name agentspace-network` (JSON), the existence check ([network](#network), step 3), and nothing more when its `StackStatus` fails it, when a create finds more than six zones, when an update's `Parameters` are not of their form, or when an update finds a new zone with no empty slot; then `cloudformation deploy --stack-name agentspace-network --template-file %USERPROFILE%\.agentspace\operator\<hex>\agentspace-network.yaml --no-fail-on-empty-changeset --tags project=agentspace-network --parameter-overrides Zone1=<zone or empty> ... Zone6=<zone or empty>` (output passed through), all six slots in slot order, one argument each, `ZoneK=<zone>` for a slot that holds a zone and `ZoneK=` for an empty one; the slots are stable for the stack's life: a create fills them in the order of the zones' names, and an update keeps each zone the stack's `Parameters` hold in its slot, a zone no longer offered included, and puts each new zone in the lowest empty slot; then `cloudformation describe-stacks --stack-name agentspace-network` (JSON). Each passes `--region <region>`. **None at all** when the regions file cannot be read, is not valid or already lists a network for `<region>`; nothing after the first when the region has no available zone; nothing after the existence check when it fails; and nothing after the deploy when it fails ([network](#network)) |
| The ProxyCommand | `up`'s, then `ssm start-session --target <id> --document-name AWS-StartSSHSession --parameters portNumber=22`, the tunnel |

**Which failures are tolerated:** a failed `ssm get-command-invocation` is polled again, since the
invocation is often not readable for a moment after `send-command`; `ec2 wait instance-stopped`'s
exit code is not checked, since the start request after it is the check
([Starting a host](#starting-a-host-and-waiting-for-it)); in `sync`'s patch wait alone, a failed
`ssm send-command` is a check that was not ready, unless it is #0034's sign-in failure
([The patch wait](#the-patch-wait)); and `guard`'s failed `cloudformation describe-stacks`,
`ec2 stop-instances` or `ssm send-command` fails that host's part, and the run goes on to the next
host and exits 1 at its end, unless it is #0034's sign-in failure, which ends it at once
([guard](#guard)); and `retire`'s `cloudformation describe-stacks` whose error text holds
`does not exist` is the stack gone, which ends its wait or skips its delete, as `deploy`'s existence
check reads it ([retire](#retire)), and from v1.11 `network`'s existence check reads it the same
way, as no stack ([network](#network), step 3). Every other failed call fails the command, under
[AWS failures](#aws-failures).

**What is read from each answer** (B-32). Members are named by their path in the JSON the AWS CLI
prints; `[0]` is the first element of an array. Every other member is ignored, and the answers of
`ec2 start-instances`, `ec2 stop-instances`, `ec2 modify-volume` and, from v0.12-T06,
`cloudformation delete-stack` are not read beyond their exit code.

| Call | Members read | Used for |
|---|---|---|
| `cloudformation describe-stacks` | `Stacks[0].Outputs`: the element whose `OutputKey` is `InstanceId`, its `OutputValue` | The host's record's instance ID. No such element is the "no `InstanceId` output" failure ([The host registry, as the operator uses it](#the-host-registry-as-the-operator-uses-it)) |
| `cloudformation describe-stacks`, as `deploy`'s read after `cloudformation deploy` succeeded, every host's | As the row above, and also `Stacks[0].Parameters`: the element whose `ParameterKey` is `InstanceType`, its `ParameterValue` (D67, D71) | The host's record's instance ID and its `instance_type` ([deploy](#deploy), step 5). No such element, two such elements, or a `ParameterValue` that is not a string of the host registry's form for `instance_type`, is the "no `InstanceType` parameter" failure, `agentspace: Stack '<stack>' has no InstanceType parameter.`, exit 1, checked after `InstanceId`, leaving the record with no type (architect, 2026-11-23, for v0.09-T01, pin P22). Every other element of `Parameters` is ignored, and a read for the instance ID alone, by a command that is not `deploy`, never reads `Parameters` |
| `cloudformation describe-stacks`, as `deploy`'s existence check | `Stacks[0].StackStatus` alone | Whether `deploy` creates the stack, updates it or fails ([deploy](#deploy); P17, architect, 2026-11-20, for v0.07-T01). A missing or non-string `StackStatus` fails with `agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].StackStatus.` |
| `cloudformation describe-stacks`, as `network`'s existence check (from v1.11) | `Stacks[0].StackStatus`; a failure whose error text holds `does not exist`, without regard to case, is no stack, as for `deploy`'s existence check. On an update, also `Stacks[0].Parameters`: each element's `ParameterKey` and `ParameterValue`, both strings, the value absent or empty being an empty slot, and the values of `Zone1` to `Zone6` read, each a zone of the region given | Whether `network`'s deploy creates the stack, updates it or does not run, by `deploy`'s existence check's paths but for the last: `REVIEW_IN_PROGRESS` creates, `CREATE_COMPLETE`, `UPDATE_COMPLETE`, `UPDATE_ROLLBACK_COMPLETE`, `IMPORT_COMPLETE` and `IMPORT_ROLLBACK_COMPLETE` update, and every other status fails it; and on an update, the slots the stack holds now, which are stable for its life: each zone keeps its slot, and a new zone takes the lowest empty one ([network](#network), step 3). A missing or non-string `StackStatus` fails with the same message as `deploy`'s row. No `Parameters` array fails with `agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].Parameters.`; an element not of that shape, a slot named twice, a slot's value not a zone of the region and a zone in two slots each count once, and any count above 0 fails with a message that gives the count and quotes no value |
| `cloudformation describe-stacks`, as `retire`'s status read and each check of its wait (from v0.12-T06) | `Stacks[0].StackStatus` alone; a failure whose error text holds `does not exist`, without regard to case, is the stack gone, as for `deploy`'s existence check | Whether `retire` deletes the stack, waits, goes on to the laptop files or fails ([retire](#retire), steps 6 and 8). A missing or non-string `StackStatus` fails with the same message as the row above, and never reads the instance ID or `Parameters` |
| `ec2 describe-instances` | `Reservations[0].Instances[0]`: `State.Name`, `LaunchTime` (ISO 8601, compared in UTC), `InstanceType`, `RootDeviceName`, and in `BlockDeviceMappings` the element whose `DeviceName` equals `RootDeviceName`, its `Ebs.VolumeId` | The state, the 20-minute rule, `status`'s type, the root volume's ID, and `status -All`'s stop time |
| `ec2 describe-instances`, as `guard`'s | Every element of `Reservations[].Instances[]`: `InstanceId`; and for the element whose `InstanceId` is a host's ID, `State.Name`, and for every `running` one, explained or not, `LaunchTime` (ISO 8601, compared in UTC) | Which hosts run, each running host's horizon sent (P12), and an unexplained host's since and stop time ([guard](#guard)) |
| `ec2 describe-instances`, as `deploy`'s count of a creation's zone (from v1.11) | Every element of `Reservations[].Instances[]`: `Placement.AvailabilityZone`, a string | How many agentspace instances each candidate zone holds (D183 Z1; [Where a new host goes](#where-a-new-host-goes)). A missing `Reservations`, a reservation with no `Instances`, or an instance with no string zone fails `deploy` |
| `ec2 describe-instance-type-offerings`, as `deploy`'s read of a creation's zone (from v1.11) | Every element of `InstanceTypeOfferings[]`: `InstanceType` and `Location`, strings | Which zone offers which type of the ladder and the size asked (D183 Z2). A missing `InstanceTypeOfferings`, or an element with no string `InstanceType` or `Location`, fails `deploy`; a type a zone lacks is absent, which is no failure |
| `ssm send-command`, as `guard`'s | Nothing: its exit code alone | Whether the horizon was sent |
| `ec2 describe-volumes` | `Volumes[0].Size` (GiB) | `status`'s size, and `grow`'s `<size>` |
| `ssm describe-instance-information` | `InstanceInformationList[0].PingStatus`; online only when it is `Online`, and an empty list is not online | The wait, and `status`'s `<ssm>` |
| `ssm send-command` | `Command.CommandId` | The poll |
| `ssm get-parameter`, as `deploy`'s read of a platform's image (from v0.12) | `Parameter.Value`, a string of the form `^ami-[0-9a-f]{8}([0-9a-f]{9})?\z` | The `ImageId` of a stack `deploy` creates, on every platform (from v1.0-T00, pin L2; [deploy](#deploy), step 3). A missing or non-string value, or one not of that form, fails with `agentspace: Unexpected answer from ssm get-parameter: no Parameter.Value.` (architect, 2026-11-26, for v0.12-T01, pin P59), which holds no part of the answer, the image ID included |
| `ssm get-command-invocation` | `Status`, and once it is not `Pending`, `InProgress` or `Delayed`, `StandardOutputContent`, trimmed | The patch check's answer ([What up waits for](#what-up-waits-for)) |
| `ec2 describe-availability-zones`, as `network`'s (from v1.11) | `AvailabilityZones[].ZoneName`, every element's, each a zone of the region given: its name and one lowercase letter | The zones the network's subnets go in, in the order of their names ([network](#network), step 2). No `AvailabilityZones` array, an element with no string `ZoneName`, a name not of the region and a name given twice each fail with `agentspace: Unexpected answer from ec2 describe-availability-zones: <what>.` |
| `cloudformation describe-stacks`, as `network`'s read of `agentspace-network` (from v1.11) | `Stacks[0].Outputs`: the `OutputValue` of the elements whose `OutputKey` is `VpcId`, and for each slot `N` deployed with a zone, `ZoneN` and `SubnetN` | The network's record: its VPC and each zone's subnet, a zone the region no longer offers included ([network](#network), step 5). Each of the `1 + 2n` outputs that is missing or not of its form (a VPC ID's, the zone passed as `ZoneN`, a subnet ID's) counts once, and any count above 0 fails with a message that gives the count and quotes no value |

(The three `ssm` rows were split off below the rulings by an edit on 2026-11-19 and put back by
the architect the same afternoon, found in E0.06-T01-S03's review.) **A member's path in a message
is the whole path as this table writes it**, such as `InstanceInformationList[0].PingStatus`.

**Which command reads which of `ec2 describe-instances`'s members** (architect, 2026-11-19, for
v0.06, gap FB-08). Each reads only its own, and a member it does not read MUST NOT fail it, whether
missing or of another form:

| Reader | Members it reads |
|---|---|
| The start-and-wait step (`up`, `sync`, `bootstrap`, `provision`, the ProxyCommand's `up`) | `State.Name` in its first call; `LaunchTime` in its second, which runs only for a `running` host (FB-09), and not for the instance a nested `up` was told is ready (D172 K13) |
| `status` | `State.Name`, `InstanceType`, `RootDeviceName`, and the root volume's `Ebs.VolumeId`; and with `-All`, `LaunchTime`, only for a running host whose project holds no live lease, and never when the lease state file is missing, cannot be read or is not valid ([status](#status); P18) |
| `grow` | `State.Name`, `RootDeviceName`, and the root volume's `Ebs.VolumeId` |
| `guard` | `InstanceId` of every element; `State.Name`; `LaunchTime` for every `running` instance, explained or not, and for no other |
| `deploy`'s count of a creation's zone (from v1.11) | `Placement.AvailabilityZone` of every element, and nothing else |

A member a command reads that is missing, or not of the form above, fails the command with
`agentspace: Unexpected answer from ec2 describe-instances: no <member>.`, where `<member>` is its
path as this table writes it, such as `Reservations[0].Instances[0].LaunchTime`. **For `guard`, and
for `status -All`, it fails that host's part alone, never the run**: `guard`'s message is
`Unexpected answer from ec2 describe-instances: no Reservations[].Instances[].<member>.`,
logged with `step=instance` ([guard](#guard), step 6); a running host's missing `LaunchTime` fails
it whether or not a live lease explains the host. When no element
of `BlockDeviceMappings` has the `RootDeviceName`, or it has no `Ebs.VolumeId`, `<member>` is
`Reservations[0].Instances[0].BlockDeviceMappings[].Ebs.VolumeId` (architect, 2026-11-19, for
E0.06-T03-S01). **The one exception is `status`'s read of an instance that is `shutting-down` or
`terminated`**: a missing root volume there is reported as `Disk      -` and fails nothing
([status](#status); #0278, dev lead's pin T02-S03-P1 of v1.0-T02).

**The same form holds for every call's members, with these exceptions** (architect, 2026-11-19,
for E0.06-T01-S03):
- **`cloudformation describe-stacks`, read for the instance ID:** a missing `Stacks[0]` or
  `Outputs`, or an `InstanceId` output whose value is not a string matching the host registry's
  schema for an instance ID (before v0.07, the instance-ID cache's), is the "no `InstanceId`
  output" failure, and no instance ID is written.
- **`cloudformation describe-stacks`, read by `deploy` for the instance type** (D67, D71): a
  missing or non-array `Parameters`, no element whose `ParameterKey` is `InstanceType`, or one
  whose `ParameterValue` is missing, not a string, or not of the host registry's form for
  `instance_type`, is the "no `InstanceType` parameter" failure, and the record is left with no
  `instance_type` ([deploy](#deploy), step 5). An element whose `ParameterKey` is not a string is
  passed over. Two elements whose `ParameterKey` is `InstanceType` are the same failure, since the
  answer could mean two things (architect, 2026-11-23, for v0.09-T01, pin P22).
- **`ssm get-command-invocation`:** an answer with no string `Status` is not readable yet, and is
  polled again; one that has ended with no `StandardOutputContent` is the empty answer, which
  counts as ready ([Q6](#open-questions)).
- **`LaunchTime` with no UTC offset** is a member not of its form. A launch time in the future is
  less than 20 minutes ago, so the host is waited for.
- **The waits' timing:** the 5 seconds are a pause after each check; the 15-minute deadline is
  tested after each check that was not ready, and the last pause is cut short to end on it; the
  invocation is polled at once and then each second, at most 20 times. `sync`'s patch wait keeps
  the same timing with its 30-minute deadline ([The patch wait](#the-patch-wait)), and from
  v0.12-T06 `retire`'s wait for a stack's delete the same form with a 10-second pause and a
  30-minute deadline, counted from the wait's start ([retire](#retire), step 8; architect,
  2026-11-28, for v0.12-T06, pin P4).
- **`sync`'s patch wait reads the same members as `up`'s wait**, and an invocation that has ended
  with no `StandardOutputContent` is the empty answer, which in this wait alone is not ready
  ([The patch wait](#the-patch-wait)). The answer `failed` is the trimmed `StandardOutputContent`
  of an invocation that ended in `Success`, as `patched` is; in an invocation that ended in any
  other status it is a check that was not ready.

## Requirements the prototype does not meet yet

**Status (E0.06-T06-S01, 2026-11-20): the prototype was removed from the repository, so this table
is history.** It records what the rewrite was built to do differently, and no conformance check
runs against the prototype any more. The requirement in each row's first column still binds
the programs that are built now.

**Behavior this page requires that the prototype does not show, so that a conformance check run
against the prototype is expected to fail here.** **The rewrite MUST NOT copy the prototype's
behavior in this table.**

| Requirement | The prototype | Card or question |
|---|---|---|
| Every ssh and scp by full path | Only the push's ssh and the CA key's scp are | #0027 |
| An expired sign-in prints agentspace's message, and other AWS failures the CLI's text | A raw runtime error, under Windows PowerShell 5.1 | #0034 |
| An expired sign-in during `deploy` prints agentspace's message | The CLI's text, then `Stack deploy failed; see the stack events in the console.` | #0034 |
| `deploy` exits 1 when its `sync` step fails | Most likely exits 0 | [Q3](#open-questions) |
| A missing or empty `id_ed25519.pub` fails with an `agentspace: ` message | A runtime error; a whitespace-only file passes an empty key on | [Exit codes](#exit-codes) |
| An empty instance-ID cache counts as missing, and a stack with no `InstanceId` output fails. From v0.07 the cache is retired (D45): a stack with no `InstanceId` output still fails and writes nothing, and a host registry that is not valid fails, never counting as missing ([The host registry, as the operator uses it](#the-host-registry-as-the-operator-uses-it)) | Writes an empty cache, after which every command fails with a runtime error until `deploy` | [Q24](#open-questions) |
| `sync` with `ssh-keygen.exe` missing fails with `ca`'s step 1 message | No check; another error | [sync](#sync) |
| A program that needs no input gets an empty or closed stdin | The AWS CLI inherits `up`'s stdin, the SSH client's stream | [Streams](#streams) |
| An empty or missing URL or token, or one with a CR, LF or NUL, warns "Could not read" and sends nothing | Sends it. The host refuses an empty value, so the laptop warns "did not confirm"; with an LF the host installs the first two lines, a cut token, and the laptop warns "did not confirm"; a CR is removed by the host and the push is confirmed | [What the laptop reads](#what-the-laptop-reads) |
| `LOCALAPPDATA` unset or empty skips the push as a missing receipt does, and fails no command | Every command, `ca` included, most likely fails at start with its runtime's error: building the receipt's path from an unset or empty variable throws, and the script stops on any error | [The receipt](#the-receipt) |
| A receipt that could mean two things, or holds the wrong type, is refused: a JSON value that is not an object, `base` or `credential_directory` given twice under the same name, or a `base` or `credential_directory` that is not a string | Reads a one-element array as its element, takes the last of a member repeated under the same name, sends a number's text as the URL and an array's items joined by spaces, and reads an array of one string as the credential folder | [The receipt](#the-receipt); D20 |
| A receipt whose `base` is not exactly `http://127.0.0.1:PORT`, with `PORT` a decimal port from 1 to 65535 with no leading zero, is refused | Sends any string it reads as the URL | [The receipt](#the-receipt); [Q9](#open-questions), closed |
| A receipt with no byte order mark is read as UTF-8, and every path is taken literally | Reads it in the system's ANSI code page, so non-ASCII text in it differs; takes `*`, `?`, `[` and `]` in the receipt's path and the credential folder as wildcards | [The receipt](#the-receipt), [The Bot credential](#the-bot-credential) |
| A receipt with bytes not valid in its encoding, or with text that is not JSON (a single-quoted string, an unquoted member name), is refused | Replaces each bad byte with U+FFFD and reads on; accepts single-quoted strings and unquoted member names | [The receipt](#the-receipt); D20 |
| A Bot credential that could mean two things is refused: in `bot.json`, a member given twice or two names that differ only in ASCII case; so is plaintext that is not valid UTF-16 | Read the earlier XML credential file, which the push no longer reads: it read every credential object and sent their tokens joined by a space, took the last of a repeated password, and accepted an unpaired surrogate in the token | [The Bot credential](#the-bot-credential); D20 |
| An empty or unreadable stamp makes the push due | Warns "Could not send" and pushes nothing, at every `up` until a `sync` | [The stamp](#the-stamp) |
| The push's 20 seconds cover the write to ssh's stdin | Starts the clock after the write; the content fits in a pipe's buffer, so a blocked write has not been seen | [What the laptop sends](#what-the-laptop-sends) |
| The AWS CLI, `ssh` and `scp` can be named by `AGENTSPACE_AWS_CMD`, `AGENTSPACE_SSH_CMD` and `AGENTSPACE_SCP_CMD`, and the push's zone by `AGENTSPACE_TIMEZONE`; a name that cannot be run fails, and never falls back | Reads none of them. It runs the AWS CLI and `ssh` by fixed paths, and its zone override can be reached only by loading its code | [The test seam](#the-test-seam); Q11 and Q12, closed |
| The ProxyCommand runs `up` in caller mode: the caller's progress lines and failure messages, nothing else on success, the tunnel's stderr withheld; backend detail only with `AGENTSPACE_DIAGNOSTIC`. A nested `up` prints `The host is ready.`, never `Ready: <id>` | Has no caller mode. Prints the instance ID (`Starting <id>...`, `Ready: <id>`, nested or not), EC2 states, Session Manager and patch messages, the push's progress line, and on a failure the AWS CLI's text inside a runtime's error record; passes the tunnel's stderr through | #0087; D1 ([What a caller sees](#what-a-caller-sees-d1-card-0087)) |
| The instance-ID cache is `%USERPROFILE%\.agentspace\instance-id.json`, in JSON (D40); from v0.07, a member of each host's record in `hosts.json` (D45) | `.instance-id` in the checkout, the ID alone | D21; Q7, closed ([Laptop files](#laptop-files)) |
| Every usage error prints this page's `agentspace: ` message, and nothing prompts | Its shell's parameter binding answers each one with its own error record (exit 1, as required), which names the script's full path. With stdin closed it does not prompt for a missing command; at a console it was not run | [Q1](#open-questions), closed ([Command line](#command-line)) |
| `deploy -Quiet` quiets its `sync` step | Runs `sync` without `-Quiet`, so `sync`'s messages print | D36; [Q4](#open-questions), closed ([deploy](#deploy)) |
| `sync` fails when the host's staging folder cannot be removed, before the copy | Does not check the removal. A partly removed folder takes the copy one level down, and the install then runs whatever install script the removal left, so `sync` can succeed having installed the previous `box/system` | D36; [Q25](#open-questions), closed ([sync](#sync)) |
| `grow` fails when the online filesystem step fails | Ignores the step's exit code and exits 0 | D36; [Q23](#open-questions), closed ([grow](#grow)) |
| A tunnel whose AWS CLI is missing fails with the caller's message and exit 1 | Its shell's own error, which names the path, and that shell's exit code | B-33 ([The ProxyCommand](#the-proxycommand), step 6) |
| Help at every level | None of its own | [Q2](#open-questions) |
| `ca` refuses a CA folder inside any git working tree | Refuses one inside its own checkout only | D37 ([What the prototype took from its checkout](#what-the-prototype-took-from-its-checkout)) |
| Nothing the operator, the ProxyCommand or the lease CLI reads at run time is in a checkout | Reads the template, a Linux host's files, `infra\local.parameters`, the schemas and the instance-ID cache from its checkout, and writes its build of the localswim CLI there | D37 ([What the prototype took from its checkout](#what-the-prototype-took-from-its-checkout)) |
| The host's install names `agentspace-operator sync` when the CA's public key is missing | Names `scripts\agentspace.ps1 sync` | [What sync installs](#what-sync-installs) |

## Open questions

**Status (E0.06-T06-S01, 2026-11-20): the prototype was removed from the repository.** A question
below that asks what the prototype does is moot, since nothing can run it to find out, and its
answer was never a requirement of the rewrite.

**What reading the code and the docs could not settle.** After the clean-room review
(E0.04-T04-S01, #0080) and its fixes in v0.04-T05, every question here is either closed or
marked "Later, not blocking" with its reason, and none blocks building a drop-in of contract v0.
v0.09's Q36 is closed (architect, 2026-11-23, for v0.09-T01, pin P26). Several need a run on the laptop, which no writer of this page could make (D34).

| | Question | Settled by |
|---|---|---|
| **Q1** | **Closed (E0.04-T05-S03, 2026-11-18).** Each usage error has its own `agentspace: ` message and exits 1, nothing prompts, and the order of the checks is given, in [Command line](#command-line). Exit 1 rather than the lease CLI's 2, because every usage error the prototype reports exits 1, its shell's binding errors and its `-Alias` refusals alike, and the conformance checks expect 1. The prototype's binding errors are its shell's own records, which [Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet) lists. | Closed |
| **Q2** | **Later, not blocking:** **Does `powershell -File agentspace.ps1 -?` print the script's comment-based help?** If it does, that is the prototype's only help, and the rewrite's texts above replace it. | The help texts the rewrite MUST print are on this page, so the prototype's own help is an observation, not a behavior to build. Later: a run on the laptop |
| **Q3** | **Later, not blocking:** **What exit code does the prototype's `deploy` give when its `sync` step fails?** It runs `sync` as a nested script in the same process. Two readings disagree: that the nested script's `exit 1` ends only the nested script, so `deploy` ends normally and a `-File` run exits 0; or that it ends the whole process with 1. | [deploy](#deploy) requires exit 1 either way, so only what the prototype does is open. Later: a run on the laptop |
| **Q4** | **Closed by D36 (architect, 2026-11-18): `deploy -Quiet` quiets its `sync` step** ([deploy](#deploy), step 6), as the `-Quiet` row of [Command line](#command-line) says of every command. The prototype runs `sync` without `-Quiet`, which [Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet) lists. | Closed, D36 |
| **Q5** | **Later, not blocking:** **Does #0034's mechanism also hit `ssm get-command-invocation` and `ec2 wait`?** The poll discards the CLI's stderr while every error is terminating; under Windows PowerShell 5.1 a stderr line from it (such as an invocation not yet registered) may throw and fail `up` with a raw error instead of polling again. | The behavior to build is stated: a failed poll is polled again, and the wait's exit code is not checked ([Calls by command](#calls-by-command)), so only what the prototype does is open. Later: a run on the laptop |
| **Q6** | **Later, not blocking:** **Is an empty or unexpected answer to the patch check meant to count as ready?** The prototype ends the wait on anything but `pending`, so a check that fails lets `up` print `Ready` before the patch run has finished, against the rule of [Starting a host](#starting-a-host-and-waiting-for-it). | That section states the behavior to build, today's, and names this as one of its exceptions, so a stricter wait would be a later change. Later: the architect |
| **Q7** | **Closed by D21 (architect, 2026-11-18).** The instance-ID cache is laptop state, so it lives under `%USERPROFILE%\.agentspace` ([Laptop files](#laptop-files)); the prototype keeps it in the checkout, which [Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet) lists. The localswim CLI's build output (`.build\`) is not state, and MAY stay in the checkout. D45 (v0.07) retired the cache: each host's instance ID is now a member of its record in `%USERPROFILE%\.agentspace\hosts.json`. | Closed |
| **Q8** | **Closed by [docs/state.md](state.md#files-agentspace-reads-and-never-writes) (E0.04-T02-S01).** state.md lists the files the operator reads and agentspace never writes (localswim's receipt and `bot.json`, the user's `id_ed25519.pub`, `CLAUDE.md`, `~/.ssh/config`'s `agentspace` entry), and `infra\local.parameters` in [Files in the checkout](state.md#files-in-the-checkout); it owns none of their formats. | Closed |
| **Q9** | **Closed, both halves, by E0.07-T02-S05 (#0162; the architect's rulings for v0.07-T02, 2026-11-20).** ~~What characters can a localswim Bot token contain, and what characters can a localswim URL contain, and what form MUST it have?~~ A Linux host's wrapper reads the credential file as shell assignments, so a space, quote or `$` in either value would break or change it ([A Linux host's files](#a-linux-hosts-files)). **The token:** the push refuses a token that is not exactly 43 characters of `A-Z`, `a-z`, `0-9`, `-` and `_`, as localswim's `docs/windows-operations.md`, "The credential files", makes every token ([The Bot credential](#the-bot-credential)). **The URL:** the push refuses a receipt whose `base` is not exactly `http://127.0.0.1:PORT`, with `PORT` a decimal port from 1 to 65535, no leading zero and no trailing slash, the form localswim's "The receipt" pins, checked in the push's own code ([The receipt](#the-receipt)). So no value the push sends holds a character the wrapper's shell reading would change. | Closed, both halves: E0.07-T02-S05 |
| **Q10** | **Closed by D37 (architect, 2026-11-18).** ~~What are the rewrite's entry points called, and does it keep PowerShell-style parameters (`-GiB`, `-Alias`, `-Quiet`)?~~ The operator is `agentspace-operator.exe` and the ProxyCommand `agentspace-ssh-proxy.exe`, installed with the lease CLI and the keeper in `%USERPROFILE%\.agentspace\bin` ([Programs and install layout](#programs-and-install-layout)). Every command line keeps the style this page gives ([Argument style](#argument-style)). The lease alias files on the laptop that name `<checkout>\scripts\ssh-proxy.cmd` keep working by [ProxyCommand lines already on the laptop](#proxycommand-lines-already-on-the-laptop). | Closed |
| **Q11** | **Closed by [The test seam](#the-test-seam).** `AGENTSPACE_AWS_CMD`, `AGENTSPACE_SSH_CMD` and `AGENTSPACE_SCP_CMD` name the programs a check stands in for, and a stand-in gets the token only as the real `ssh` does. | Closed |
| **Q12** | **Closed by [The test seam](#the-test-seam).** `AGENTSPACE_TIMEZONE` gives the push a zone. | Closed |
| **Q13** | **Later, not blocking:** **What does `deploy` do when `id_ed25519.pub` has changed?** The key is in the instance's user data, which runs at first boot only, so the new key is never installed; and CloudFormation may stop and start the instance to change user data. | `deploy` passes the key as [deploy](#deploy) says, and what CloudFormation then does is AWS's behavior, not the operator's. Later: a deploy on the laptop, or AWS's documentation |
| **Q14** | **Answered by the template, from E1.1-T01-S01 (#0283; D134, P2):** ~~Does a host require IMDSv2?~~ Until then the template set no metadata options, so the answer came from the image's and the account's defaults, and was unobserved. **The template now sets them**: `HttpEndpoint: enabled`, `HttpTokens: required` and `HttpPutResponseHopLimit: 1` ([The stack](#the-stack)), and an instance's own options take precedence over both defaults. So every host requires IMDSv2 once its stack takes the template. | No operator command and no host's step on this page reads instance metadata. **It closes in #0283's install record**, once each instance's options are read live, before and after its stack's update, as comparisons rather than through the mask (D134); until then it stays open |
| **Q15** | **Later, not blocking:** **SHOULD the region and the stack name be configurable?** Both are fixed in the prototype, in two places each (the operator and the ProxyCommand). | This page fixes both ([The stack](#the-stack)), which is what a drop-in builds; making them configurable is an addition. From v0.07 the stack's name follows the host (D44), the original host's own stack for the original host and `agentspace-host-<project>` for another, and is still not configurable; the region stays fixed. **From v1.11 the region is a host's own, its record's `region`, and a new host's is `us-east-2`** (D183 R1, R2). Later: the architect |
| **Q16** | **Later, not blocking:** **SHOULD `status` read the volume's type**, rather than print `gp3` as a constant? | [status](#status) states the constant, and the stack makes only `gp3` volumes ([The stack](#the-stack)). Later: the architect |
| **Q17** | **Later, not blocking:** **Does the rewrite's ProxyCommand still need the console-mode repair?** The damage came from Windows PowerShell 5.1 starting under ssh. A ProxyCommand that never starts it might not need the repair, but this page requires the outcome either way. | [The ProxyCommand](#the-proxycommand) requires the console's state, not the repair, so a drop-in meets it either way. Later: a run on the laptop |
| **Q18** | **Later, not blocking:** **What does the prototype's runtime write ahead of the push's content?** The host strips a UTF-8 BOM, and the laptop's expected hash ignores one, but whether one is sent today depends on the console's input encoding. | The push works with or without a BOM ([What the host does](#what-the-host-does)), and the rewrite SHOULD send none, so only the prototype's bytes are open. Later: a run on the laptop, with the host's input logged |
| **Q19** | **Later, not blocking:** **Is a silent skip right when localswim's receipt is missing?** Every other reason the push does not happen warns; this one prints nothing, so a laptop without localswim never learns why the board does not work on the host. | [What the laptop reads](#what-the-laptop-reads) states the behavior to build, the skip, and a warning would be an addition. Later: the architect |
| **Q20** | **Later, not blocking:** **SHOULD concurrent pushes be serialized?** Two `up`s at once both push and both write the stamp, with no lock. | Both pushes write the same token, so nothing breaks, and each costs only a login ([When it runs](#when-it-runs)). From v0.07 each host has its own stamp (D50), so pushes to two hosts never share one. Later: the architect |
| **Q21** | **Later, not blocking:** **SHOULD `-Quiet` stop suppressing the push's warnings?** It suppresses them in the prototype, so a quiet `sync` hides a token that did not land. | The rule stands for contract v0: `-Quiet` suppresses them ([Messages](#messages); [What the laptop checks](#what-the-laptop-checks)), as the prototype does, and a drop-in builds that. The ProxyCommand never passes `-Quiet`, so a connection always shows them. Only whether a later contract changes the rule is open. Later: the architect |
| **Q22** | **Closed by D61 (#0164, architect, 2026-11-21; exit 1 by P7, architect, 2026-11-21, for v0.08-T01).** ~~SHOULD `-GiB` be checked before AWS is asked?~~ Yes, for `grow`: a `-GiB` of 0 or less is a usage error, exit 1, found after the host checks, and no AWS call is made ([grow](#grow)). Every other command still checks the form alone. | Closed, D61 |
| **Q23** | **Closed by D36 (architect, 2026-11-18): `grow` fails, exit 1, when the online filesystem step fails** ([grow](#grow), step 3), with a message saying that the volume's change stands and the filesystem grows at next boot. The prototype exits 0, which [Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet) lists. | Closed, D36 |
| **Q24** | **Later, not blocking:** **What exactly does the prototype print when the stack has no `InstanceId` output?** It writes an empty cache, and this page requires otherwise ([Laptop files](#laptop-files)). | The behavior to build is stated there, so only the prototype's text is open. Later: a run on the laptop |
| **Q25** | **Closed by D36 (architect, 2026-11-18): a failed removal of the host's staging folder fails `sync` before the copy** ([sync](#sync), step 3). Read from the code: the prototype does not check the removal, and a partly removed folder takes the copy one level down, so the install runs whatever install script the removal left, and `sync` can succeed having installed the previous `box/system`. [Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet) lists it. | Closed, D36 |
| **Q26** | **Later, not blocking:** **Does the sign-in test catch every form of the AWS CLI's expired-login error?** The prototype matches `expired`, `aws login` or `Unable to locate credentials`. The exact text of the CLI's error after an `aws login` session expires was not recorded with #0034. | [AWS failures](#aws-failures) states the test to build, and a form it misses still fails the command, with the CLI's own text. Later: a run on the laptop with an expired sign-in |
| **Q27** | **Later, not blocking:** **SHOULD the stamp stay an unsalted hash that covers the token?** It is kept on the laptop, and anyone who can read it can test a guessed token against it. A keyed digest would hide that, but the stamp MUST still change whenever the instance, the zone, the URL or the token does. Its storage is docs/state.md's. | [The stamp](#the-stamp) states the hash to build, and a later change of it costs one push per laptop, since a stamp that does not match only makes the push due. Later: the architect; docs/state.md |
| **Q28** | **Closed by [What the laptop reads](#what-the-laptop-reads) (E0.04-T05-S01, #0088, 2026-11-18).** It specified the receipt and the Bot credential to the byte, where localswim had not: where each is, its encoding, the receipt's two members, the credential's structure down to the token's hex, the `CryptUnprotectData` call, and the UTF-16LE plaintext, with what each failure does. Since localswim's PR #13 (`8d9d583`), localswim specifies both formats itself, with JSON Schemas, and the section cites them and states only agentspace's own checks (E0.07-T02-S05, #0162). | Closed |
| **Q29** | **Later, not blocking:** **Does D1 at connect time cover #0034's sign-in message?** The message names AWS and its login command ([AWS failures](#aws-failures)), and a lease's caller who sees it through the ProxyCommand learns the backend ([What a caller sees](#what-a-caller-sees-d1-card-0087)). Whether it MUST be reworded inside the ProxyCommand, with the AWS text behind `AGENTSPACE_DIAGNOSTIC`, is the architect's call. | Contract v0 keeps it as the one exception (A-14): v0's caller runs on the laptop (D8), whose owner already knows the backend and is the one who can sign in again, so it tells nobody anything new. Later: the architect, with a caller off the laptop (#0011) |
| **Q30** | **Later, not blocking:** **SHOULD the seam also cover `go`, `ssh-keygen`, `icacls` and `taskkill`?** Without it, a check cannot run `sync`'s build step or `ca`'s lockdown against a stand-in; `sync` runs its build when `go` and the localswim checkout are present, and skips it otherwise. From v0.07 the operator's key and certificate for a host also use `ssh-keygen`. | A check can still reach those steps without a stand-in: `sync` skips its build when `go` or the localswim checkout is missing, and `ca` runs against a throwaway home, as the operator's signing does with a throwaway CA ([The test seam](#the-test-seam)). Later: the architect |
| **Q31** | **Closed (architect, 2026-11-20, for v0.07-T01, P13).** ~~How is each host sized, with one stack parameters file?~~ A host is never sized by the original host's parameters: a new host's stack takes only `SubnetId` and `VpcId` from `stack-parameters.json`, with every other parameter at the template's default; an existing host's stack keeps every parameter's previous value; and a host that is not the original host changes size only through `deploy -Host <project> -InstanceType <type>`. ~~Plain `deploy` of the original host keeps the file as its sizing path (D39, D55).~~ **Its rule for the original host was replaced by D67 (architect, 2026-11-23, v0.09; architect, 2026-11-23, for v0.09-T01, pin P6):** the file sizes no host, the original host included; its `InstanceType` is not passed and not used, and is left in the file; and every host, the original host included, changes size only through `deploy -InstanceType <type>`, with or without `-Host`, which a provisioning run gives its deploy step from its project's `pending` leases (D68, D71) ([deploy](#deploy)). | Closed; replaced in part by D67 |
| **Q32** | **Closed (architect, 2026-11-20, for v0.07-T01, P13).** ~~Can two commands share the operator's folder at once?~~ None does: each command writes what it sends into `%USERPROFILE%\.agentspace\operator\<hex>\`, a folder of its own that it removes as it ends, and the next command that makes its own removes any such folder older than 24 hours ([The operator's folder, one per command](#the-operators-folder-one-per-command)). So a person MAY run `sync`, or a `deploy` of another host, while a provisioning run works; **from v0.09 a `deploy` of the run's own host is refused while it works**, since it takes that host's `provision.lock` ([deploy](#deploy); architect, 2026-11-23, for v0.09-T01, pins P34 and P36). | Closed |
| **Q33** | **Closed (architect, 2026-11-20, for v0.07-T01, P17 and P19).** ~~What happens to a host whose first stack creation failed?~~ `deploy -Host`'s existence check reads `Stacks[0].StackStatus`. No stack, or `REVIEW_IN_PROGRESS`, takes the create path; a state an update can start from takes the update path; a `*_IN_PROGRESS` status fails with a message to try again later; and `ROLLBACK_COMPLETE`, or any other state an update cannot start from, fails with a message that names the stack and the `aws cloudformation delete-stack` command that removes it, then says to provision again. `provision` records `failed` for a host that was never `ready`, and a `ready` host stays `ready`. No operator command deletes a stack in v0.07 ([deploy](#deploy)). | Closed |
| **Q34** | **Later, not blocking:** **How does a replaced CA reach a host?** The operator reaches such a host only with a certificate signed by the CA, so once the CA is replaced, `sync` cannot reach a host that still trusts the old one, and a person recovers each by hand with their own key ([ca](#ca); D17). The candidate fix: install the new public key through Session Manager's Run Command as root, as the patch check already reaches a host ([What up waits for](#what-up-waits-for)), so no ssh is needed. A second `IdentityFile` in the operator's alias was ruled out (architect, 2026-11-20, for v0.07-T01, P19). | The recovery by hand is stated in [ca](#ca), and a replacement is rare (D17). Later: the architect |
| **Q35** | **Later, not blocking:** **SHOULD the provisioning log also hold the output of the programs the run starts?** v0.07-T01 ruled it SHOULD, but the pinned `Aws` and `Remote` hand each program's streams to the operator's own, so the run cannot read them, and v0.07-T03 kept the run's own lines alone, each failed step's line carrying the program's error text ([provision](#provision); architect, 2026-11-21). A detached run's streams are a hidden console nobody reads, so a program's progress output is lost there. | Later: the architect, if T05's live run shows a failure the log does not explain; the change is the run setting its own standard handles to the log before it starts a program |
| **Q36** | **Closed (architect, 2026-11-23, for v0.09-T01, pin P26; and pins P2(b) and P20).** ~~Can a lease be placed `ready` on a host while its run is resizing it?~~ No. By pins P2(b) and P20 (D66's change note), the run passes a type only when `resize_target` finds a `pending` lease a run would place ([provision](#provision), step 4.3); while that lease exists, place answers every new lease of the project `pending`; only the run places a `pending` lease, and `provision.lock` keeps a second run out. **The case pin P2(b) left, that `pending` lease released between the run's read of the lease state file and the type's removal, is closed by pin P26**: the run's deploy step takes the lease state lock, then `hosts.lock`, removes the record's `instance_type`, reads the lease state file under the lease state lock still held, and releases it before any call to AWS ([provision](#provision), steps 4.1 to 4.4; [driver.md, A resizing run](driver.md#a-resizing-run); [driver.md, Lock order](driver.md#lock-order)). A `create` holds the lease state lock for its whole place, so it is wholly before that hold, and its `ready` lease stops the resize, or wholly after it, and finds no type and answers `pending` (pin P2). Nothing Q36 named remains open. The candidate fix of place trying the host's `provision.lock` was dropped: place makes no new try ([driver.md, On a `ready` host](driver.md#on-a-ready-host), row 3). | Closed |
