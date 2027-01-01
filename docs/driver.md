# agentspace driver boundary, contract v0

RFC 2119 keywords; the capitals are load-bearing.

**The reference for the boundary between the lease CLI and a driver, written so that a second
driver can be built, and the CLI left unchanged, without reading any of agentspace's code
(decisions D20, D34).** It names every operation the CLI asks of a driver, each one's inputs,
results and failures, what the CLI does with each, what a driver MUST NOT let reach the CLI's
output (D1), and how today's EC2 driver meets all of it. The reasoning behind each rule is in
[decisions.md](decisions.md), cited as `D<n>`.

**What a driver is (D6, D9):** the part of agentspace that places leases on one backend and
supplies the way to reach them. The lease CLI never knows the backend (D1), so everything it needs
from one crosses this boundary, and nothing else does. A driver places a lease, renews its
credential and tears it down. It decides whether a request can be met at all (D5), and it owns how
a connection reaches the host (D9).

**What it does not hold (D34).** Each of these facts has its own reference, and this page cites it
rather than restating it:
- **The lease CLI's commands, fields, states, values, messages and exit codes:**
  [docs/lease-api.md](lease-api.md).
- **Every file agentspace writes on the caller's machine**, among them the lease state file, and
  the lease's key, certificate and alias from creation to removal: [docs/state.md](state.md),
  [the lease state file](state.md#the-lease-state-file) and
  [a lease's credential](state.md#a-leases-credential).
- **The operator**, which sets up the CA, starts and stops each host, and runs the ProxyCommand
  that today's driver hands back: [docs/operator.md](operator.md). From v0.07 (#0047) that
  includes `provision`, the run that makes a project's host, whose steps and records are
  [operator.md, provision](operator.md#provision)'s.
- **The host registry, the project list and a host's folder**, which the EC2 driver reads and
  writes from v0.07: [state.md, The host registry](state.md#the-host-registry),
  [The project list](state.md#the-project-list) and [A host's folder](state.md#a-hosts-folder).
  The alias of a lease on a host is
  [state.md, A lease alias for a host](state.md#a-lease-alias-for-a-host)'s.

**Where this page is the owner:** the operations and their rules; the shape of a failure at the
boundary; the rule for what is `unsatisfiable`; what reachability is, and who supplies it; and the
EC2 driver as it stands, among it where it places a lease by its project's host, when it starts a
provisioning run and what it records then, and `place_pending`, which a finished run calls. From
v0.09 (#0049) that includes the EC2 driver's sizes, its map from a size to an instance type, when a
host meets a size, and the type a run gives its host (D65, D66, D67, D68, as D71 changed it; card
#0197). From v0.12 (#0051) that includes the EC2 driver's three platforms, each one's profile and
size map, and its placing of a lease by its project's host on the lease's platform (D91, D93, D94).

**Hardening carried in.** Card #0041, first point (credential errors reach the caller unwrapped),
is carried in here as a requirement on every failure that crosses the boundary
([Failure](#failure), [Hardening carried in](#hardening-carried-in)). The rest of #0041, and
#0029, are [lease-api.md](lease-api.md#hardening-carried-in)'s.

**A requirement the prototype does not meet is written as a requirement, and the prototype's
behavior follows as a note.** Where a note says "not behavior to copy", the rewrite MUST meet the
requirement and MUST NOT repeat the note.

**Status (E0.06-T06-S01, 2026-11-20): the prototype was removed from the repository.** Every note
on this page that names the prototype, and its `scripts/lease-driver.ps1` and
`scripts/lease-driver-ec2.ps1`, is history: it says where a requirement came from. None tells a
reader to run the prototype, and none binds a program that is built now. What binds is the rule
each note stands beside, and the tables and questions below that compare the rewrite with the
prototype stay as the record of the change.

## Contents

- [Conventions](#conventions): [the boundary](#the-boundary), [failure](#failure),
  [what a driver never exposes](#what-a-driver-never-exposes),
  [ordering and concurrency](#ordering-and-concurrency),
  [the driver's name](#the-drivers-name)
- [The operations](#the-operations): [place a lease](#place-a-lease),
  [renew a lease](#renew-a-lease), [release a lease](#release-a-lease),
  [check a pending lease](#check_pending), [check a failed setup](#check_setup),
  [check the project](#check_project),
  [check the sign-in](#check_sign_in)
- [Unsatisfiable requests](#unsatisfiable-requests)
- [Reachability](#reachability)
- [The EC2 driver](#the-ec2-driver): [what it supports](#what-it-supports),
  [sizes and instance types](#sizes-and-instance-types),
  [where it places a lease](#where-it-places-a-lease),
  [starting a provisioning run](#starting-a-provisioning-run),
  [a resizing run](#a-resizing-run), [`place_pending`](#place_pending),
  [lock order](#lock-order), [ending a lease's connections](#ending-a-leases-connections),
  [conformance cases for v0.07](#conformance-cases-for-v007),
  [conformance cases for v0.08](#conformance-cases-for-v008),
  [conformance cases for v0.09](#conformance-cases-for-v009),
  [conformance cases for v0.10](#conformance-cases-for-v010),
  [conformance cases for v0.12](#conformance-cases-for-v012)
- [Writing another driver](#writing-another-driver)
- [Hardening carried in](#hardening-carried-in)
- [Open questions](#open-questions)

## Conventions

### The boundary

**The boundary is seven operations: place a lease, renew a lease, release a lease, check a
pending lease ([`check_pending`](#check_pending), from v0.07, D48), check the sign-in
([`check_sign_in`](#check_sign_in), from v1.12, D187), check the project
([`check_project`](#check_project), from v1.13, D191), and check whether the last try at setting up a pending
lease's host failed ([`check_setup`](#check_setup), from v1.13, D195, and for every cause from v1.14, D197).** The
CLI asks nothing else of a driver. `list` never calls one, `get` calls only `check_pending` and `check_setup`, and only for a lease
whose stored state is `pending`, and with `--wait` `check_sign_in`, and no command calls one of the first
four, or `check_setup`, for a lease that is `unsatisfiable`. Which
commands ask a driver for a lease in each state is in [Release a lease](#release-a-lease) and
[`check_pending`](#check_pending).
- **A driver that never answers `pending` needs no `check_pending` of its own:** the CLI calls
  `check_pending` only for a lease that a driver placed `pending`, so it never calls one for such a
  driver, and the boundary's default, which does nothing, is all that driver has. So the
  operation asks nothing more of such a driver than the first three did
  ([Writing another driver](#writing-another-driver)).
- In the prototype, no command reaches a driver for a lease that is `pending`, because the
  prototype's driver never answers `pending`. How a `pending` lease becomes `ready` was
  [Q3](#open-questions)'s, closed for the EC2 driver by D48.

**Each operation is a request that carries named inputs, answered by a result or a failure.** This
page describes them by what they carry and do, never by how they are called:
- **A request** holds the inputs the operation's section lists. Every value in it is already
  normalized and checked by the CLI ([lease-api.md](lease-api.md#values)). A driver MAY check it
  again, and MUST NOT normalize it differently.
- **A result** holds the members the operation's section lists. A driver MUST NOT return a member
  that is not listed. The CLI ignores one, and it is never an error.
- **A failure** is the other possible answer ([Failure](#failure)). An operation answers one or
  the other, never both.

**In the prototype the boundary is a call inside one process.** The CLI and the driver are loaded
into the same program, a request is a set of named arguments, a result is an object, and a failure
is a thrown exception. **The transport is the rewrite's choice**: a call in the same process, a
child process, a socket or a hosted API all meet this page, because no decision fixes it
([Q1](#open-questions)). What this page does fix is each operation's inputs, results, failures,
side effects, ordering and idempotence, which a transport MUST carry unchanged.

**Nothing about the boundary is visible from outside the CLI, except through the CLI.** A driver is
checked by driving the CLI and looking at what it prints, the files it leaves, and what a client of
the lease's alias reaches. Which commands those are is [lease-api.md](lease-api.md)'s, and which
files, [state.md](state.md)'s.

**A driver MUST NOT read the CLI's standard input, write to its standard output or standard
error, or prompt.** Every command runs unattended with no terminal, and its streams belong to the
output rules of [lease-api.md](lease-api.md#output). A program that a driver starts MUST NOT write
to those streams either, and its output MUST be captured for the failure's cause, never shown.
- **The prototype captures the output of signing and of the CA check, but not of making the key or
  of checking its passphrase,** whose error text most likely reaches the CLI's standard error. That
  would break "exactly one error document" ([lease-api.md](lease-api.md#exit-codes-and-errors)),
  and is not behavior to copy. Only a run settles it ([Q17](#open-questions)).

**Where the platform enters.** The request carries the platform, the profile and the size the
caller asked for, and the contract holds no assumption about the host's operating system
(D4). Wherever this page names Linux, an `ubuntu` user, `sshd` or `systemd`, it is describing
today's Linux hosts in [The EC2 driver](#the-ec2-driver), and is a property of that driver, never of the
contract. A Windows host is a platform like any other: unsatisfiable until a driver supports it
(D5). From v0.12 (#0051) the EC2 driver supports `windows/amd64`, and a lease on it crosses this
boundary as a Linux lease does, with a login user and an alias, its user `agent` (D93, D95), so the
operations are unchanged ([Q10](#open-questions), closed).

- Note on where this came from: the prototype's boundary is `scripts/lease-driver.ps1`, and its one
  driver is `scripts/lease-driver-ec2.ps1`. The first holds the interface and names no backend; the
  second is the only file meant to name one.

### Failure

**A failure has two parts: a message and a cause.**
- **The message** is a few words for a person, in agentspace's own words. It MUST NOT be empty and
  MUST NOT start with a space.
- **The cause** is whatever the driver wants kept for diagnosis: the underlying error, with its
  paths and another program's output. It MAY be absent.

**The CLI turns every failure into the `internal` error (exit 1)**
([lease-api.md](lease-api.md#exit-codes-and-errors)). A driver MUST NOT produce another code:
`not_found`, `invalid_state`, `usage`, `invalid_value` and `out_of_range` are the CLI's, and are
decided before any driver is asked to do anything. `sign_in_expired` is the CLI's too, from what
[`check_sign_in`](#check_sign_in) answers, which is a result and never a failure, and so, from v1.13, is
`unknown_project`, from what [`check_project`](#check_project) or [place](#place-a-lease) answers.
- **The CLI MUST print every driver failure as `internal`, whatever the failure holds, and MUST
  NOT look inside the cause for an error of its own** (architect, 2026-11-19, gap FA-22). A driver
  MUST NOT produce a lease error, so a conforming driver never puts this rule to the test.
  - Note on where this came from: the prototype prints a lease error that a driver throws
    directly, or wraps inside a failure, with that error's own code, in the failure's place. No
    driver of the prototype's does either, so nothing a caller has seen differs.

**The CLI puts the failure's message in the error document, and nothing else about it.** The error
document's message is `agentspace lease <sub> failed: ` followed by the failure's message
([lease-api.md](lease-api.md#messages), "Anything else"), where `<sub>` is `create`, `renew` or
`release`. The CLI MUST NOT put the cause, or any form of the failure that includes the cause, in
the document. It escapes control characters in the message as lease-api.md says, and nothing more.
Where lease-api.md's message table gives wording for the failure (a missing CA, an alias that
cannot be set up, a credential or alias that cannot be deleted), that wording is what the driver's
message SHOULD be, without the prefix the CLI adds.

**Every failure's message MUST meet the rules for an `internal` message in
[lease-api.md](lease-api.md#exit-codes-and-errors) (card #0041), and MUST NOT name the driver
([The driver's name](#the-drivers-name)).**

**Every step that can fail MUST be wrapped, not only the one that is easiest to word** (#0041,
first point). That covers each step of issuing, renewing and deleting a credential: the CA check,
making the key, checking that it has no passphrase, signing, moving the new certificate into
place, deleting the files, and every step of the alias. The message is made at the step that
failed, and the underlying error is kept as the cause. The prototype wraps only a failed alias
step, and lets the rest through as they are, so a failed signing reaches the caller with a path on
the laptop and `ssh-keygen`'s own text. That is the defect this requirement closes, and it is never
behavior to copy.

**A failure MUST leave the lease's files as the operation's section says.** A failure that cannot
clean up after itself MUST still report the failure that began it, with its own message, never the
cleanup's error in its place. The prototype lets a cleanup's error replace it in two cases
([Q8](#open-questions)).

**A CLI with no driver MUST fail `create` with `internal`, in words that name no driver.** The
prototype's message, `No lease driver is registered.`, meets that.

### What a driver never exposes

**D1 binds everything that can reach the CLI's output:** the lease document, a reason, an error
message, and the host alias. A driver MUST NOT put any of these in a result or a failure's
message:
- **The driver's own name.** The CLI keeps it, and it MUST NOT reach any output
  ([The driver's name](#the-drivers-name)).
- **The backend's name,** its products, its APIs, a region, an account, an instance type, an
  instance, a volume, or a host's name or address. **From v1.15 one message is the exception, and
  the only one** (D206 G6): the EC2 driver's `no_capacity` for a lease whose project's host is in a
  zone that does not offer the GPU asked for names that zone
  ([Unsatisfiable requests](#unsatisfiable-requests)), since the caller cannot tell otherwise why
  the project's host cannot get the GPU. It names no instance type.
- **Which machine serves the lease,** or that it is shared or dedicated (D25).
- **The private key,** or any part of it, and any token.
- **An absolute path on the caller's machine,** or the caller's user name
  ([lease-api.md](lease-api.md#exit-codes-and-errors) says the same of an `internal` message).

**What a driver MAY put in a result is only what lease-api.md says a lease shows**: a host alias,
a login user, an expiry, and reasons ([lease-api.md](lease-api.md#fields)). The host alias names
the lease, never the host behind it.

**What a driver MAY keep to itself, and in the files state.md owns,** is everything else, among
them the transport command that reaches the host ([Reachability](#reachability)). That command
sits in the lease's alias file on the caller's machine. It is not part of any output, and a caller
MUST NOT read it as a contract. `ssh -G <alias>` prints it all the same, which is
[Q15](#open-questions)'s.

### Ordering and concurrency

**The CLI takes the lease state file's lock before it asks a driver anything but
[`check_project`](#check_project) and [`check_sign_in`](#check_sign_in), which it asks, in that order,
before it takes the lock, and holds it until
the operation is over**: until it has recorded the outcome, or, for a release, until the driver's
release step has returned, since a release's record is written between its two steps
([Release a lease](#release-a-lease); [state.md](state.md#the-lease-state-file) owns the file, and
[its lock](state.md#concurrency)). So, for one state folder:
- **At most one operation is in flight at a time.** A driver MUST NOT rely on that, because two
  CLI processes with different state folders ([lease-api.md](lease-api.md#environment)) run their
  operations at once, on the same caller's machine and the same host.
- **An operation's time counts against every other changing command's 30-second wait**
  ([lease-api.md](lease-api.md#concurrency-and-atomicity)). A driver SHOULD finish an operation in
  well under 30 seconds, and MUST NOT wait on anything that needs the lock or a person. Whether
  the prototype does is [Q12](#open-questions).
- **A driver that has to start or create compute to place a lease SHOULD start it and answer
  `pending`, instead of waiting inside the operation** ([Place a lease](#place-a-lease)). The EC2
  driver does so from v0.07 for a project whose host is not `ready`, and from v0.09 for one whose
  `ready` host is to be resized (D66): it starts a provisioning run and never waits for it
  ([Starting a provisioning run](#starting-a-provisioning-run)).
- **`get` does not take the lock** ([lease-api.md](lease-api.md#concurrency-and-atomicity)), so
  [`check_pending`](#check_pending) runs outside it, and MUST NOT take it or write the lease state
  file.
- **A process other than the CLI MAY change a lease too:** a finished provisioning run calls
  [`place_pending`](#place_pending), which takes the lease state lock as a changing command does,
  waits for it as one does, and holds it until it has written ([state.md, The lease state
  lock](state.md#the-lease-state-lock)). It takes the lock once per lease it places, or, from
  v0.09, answers `unsatisfiable` (D68), so no hold spans several leases.
- **From v0.09 a provisioning run also takes the lease state lock at its deploy step**, to read
  the lease state file and find the type it gives its host, and holds it from before it removes
  the host's recorded type until it has decided, never during a call to AWS
  ([A resizing run](#a-resizing-run); architect, 2026-11-23, for v0.09-T01, pin P26). It waits for
  the lock as a changing command does, and writes nothing to the file, so a lease command waits
  behind it only while it removes the type and reads the file. And the EC2 driver's place reads
  the file, read-only, under the hold its caller already has
  ([Where it places a lease](#where-it-places-a-lease)).

**What the CLI does, in order, around each operation:**

| Command | In the lock | The driver is asked | Then the CLI |
|---|---|---|---|
| `create` | Reads the records; picks a new lease ID whose alias no kept lease uses | To place the lease | Records the lease, validates the records, writes them |
| `renew` | Finds the lease; checks that it is `ready`, so an expired lease is refused before any driver is asked ([lease-api.md](lease-api.md#agentspace-lease-renew)) | To renew the lease's certificate | Records the new `expires_at` and `ttl_seconds`, writes |
| `release` | Finds the lease; when it will ask the release step, asks first the driver's check step, release's first step ([Release a lease](#release-a-lease)), and fails with `internal` when it fails, with nothing ended; records `released`, drops `ssh`, sets `released_at` (unless it is already), writes | For release's second step, the release step, when its stored state is `ready` or `released`, or `pending` with a `driver` (pin P16, architect, 2026-11-20, for v0.07-T01; [Release a lease](#release-a-lease)): it checks the owner mark again, ends the alias's clients, then deletes the alias file and the lease folder (D59; [the order](#the-order-of-a-release)) | Nothing more: a failure of the release step fails the release with `internal`, and the record stays `released` |
| `get` | Nothing: `get` takes no lock. It reads the records and finds the lease | To check it, when its stored state is `pending` ([`check_pending`](#check_pending)) | Prints the lease as it read it, whatever the check did, and from v1.14 MAY tell on stderr what the check found; writes no file |

**A failure of the driver ends the command at once, with the records untouched**, but for a
release's, whose record is written `released` first and stays so
([The order of a release](#the-order-of-a-release)). [`check_pending`](#check_pending) and
[`check_setup`](#check_setup) have no failure: what they find is their result. **A failure in
recording a `pending` lease asks no driver anything:** the lease has no credential or alias, and
what the EC2 driver started stays, its host registry record and any run, which makes the host and
finds no lease of this `create` to place; the host is kept (D25). A failure after
a lease was placed `ready`, in recording it, is different: the CLI then asks the driver to release
the lease it just placed, and reports the first failure, naming in it whatever that release could not
remove ([lease-api.md, Concurrency and atomicity](lease-api.md#concurrency-and-atomicity), whose
wording binds; gap FA-02). So **a driver's release MUST work for a lease that has just been placed and has no
record**, given only the driver's name, the lease ID, the project and the ssh folder override.
A release that fails there does not replace the first failure; the files it could not remove stay,
and the first failure's message names them ([Q8](#open-questions), closed).

**A renew whose driver step succeeded, and whose recording then failed, is a failed renew**
([lease-api.md](lease-api.md#concurrency-and-atomicity), #0041). The prototype leaves the new
certificate in place after such a renew, and deletes the credential before it records a release.
The boundary MUST let the CLI meet lease-api.md's rule for renew, which needs either a way to undo
a driver's step, or recording before the step takes effect. Which is the rewrite's design
([Q4](#open-questions)); this page requires the outcome. **For release it is settled from v0.08**
(architect, 2026-11-21, for v0.08-T01): the CLI records `released` between release's check step
and its release step, so a recording failure leaves the lease's files and connections as they were,
and a failed release step leaves a `released` record that a retry finishes
([Release a lease](#release-a-lease)).

### The driver's name

**A driver has a name, which is an opaque string.** The CLI stores it with every lease it places,
hands it back on renew and release, and never compares it with a literal or prints it. It MUST NOT
reach any output ([state.md](state.md#the-lease-state-file) holds the field). So the CLI cannot
tell one driver from another, which is D1.
- **A name MUST be non-empty, MUST NOT contain a control character** (U+0000 to U+001F, or
  U+007F), and MUST stay the same for as long as any lease it placed is kept, so that renew and
  release find their driver.
- **A name SHOULD NOT name its backend (D1).** The CLI writes it into a file on the caller's
  machine, the lease state file, though never into an output. The prototype's name does name its
  backend. Whether D1 reaches such files is [Q15](#open-questions)'s.
- **The CLI MUST record the name with every lease that is ever ready,** and a `ready` or
  `released` record that lacks one is read as the EC2 driver's in contract v0 (#0041, second
  point; the rules for writing and reading the field are
  [state.md](state.md#the-lease-state-file)'s). The prototype's schema leaves the field optional,
  and its CLI fails to renew or release a `ready` record without it, which is not behavior to
  copy.
- **A name the CLI does not know,** at renew or release, is a failure, and the records stay as
  they were. Its message MUST NOT name the driver. The prototype's message does, `No lease driver
  is registered as '<name>'.`, which breaks D1 and is never behavior to copy. The wording is
  otherwise free, as long as it says in agentspace's own words that the lease was placed by a
  driver this agentspace does not have.

**Which driver is asked to place a lease is not fixed beyond one.** The prototype asks the first
driver it registered, and there is one. How a CLI with several drivers chooses, and what a request
no single driver can meet becomes, are [Q2](#open-questions)'s.

**How a driver announces itself to the CLI is the rewrite's choice.** In the prototype each driver
registers its name and its three operations as it loads, and a second registration under the same
name replaces the first. The CLI, not the driver, puts the registered name in a place result: a
driver MUST NOT be able to answer with a different one, and the name stays the one it registered
under.

## The operations

| Operation | Called by | Asked of the driver for | Called only when |
|---|---|---|---|
| [Place a lease](#place-a-lease) | `create` | A lease ID, project, platform, profile, size, TTL and, from v1.15, GPU and class, from v1.16 memory and disks and from v1.22 fast scratch | The CLI has chosen an ID whose alias no kept lease uses |
| [Renew a lease](#renew-a-lease) | `renew` | A lease's new certificate | The lease is `ready` |
| [Release a lease](#release-a-lease) | `release`, and `create` when it fails after a `ready` place | In two steps: a check that the alias's place holds no other lease's file, then the lease's connections on the caller's machine ended and its local credential and alias gone | The lease's stored state is `ready` or `released`, or `pending` with a `driver`, or it has just been placed |
| [Check the project](#check_project) | `create` | Whether agentspace knows the project | Before the sign-in is checked and the lease records are read; from v1.13 |
| [Check the sign-in](#check_sign_in) | `create`, `renew`, `touch`, and `get` with `--wait` | Whether the caller's sign-in to the backend works | Before the lease records are read, and again during a `--wait`; from v1.12 |
| [Check a pending lease](#check_pending) | `get`, and `create` with `--wait` | To carry on with the lease's placement, if it needs to, and from v1.14 what it found and did | The lease's stored state is `pending` |
| [Check a failed setup](#check_setup) | `get`, and `create` with `--wait` | Whether the last try at setting up the lease's host failed, and from v1.14 why | The lease's stored state is `pending`; from v1.13 |

### Place a lease

**Places one lease: decides whether the request can be met, and if it can, issues the lease's
credential, makes the lease reachable, and says how.**

**The request:**

| Input | Value | Notes |
|---|---|---|
| Lease ID | A lowercase UUIDv4, normalized | New. No record of it exists yet, and no kept lease has its host alias ([lease-api.md](lease-api.md#fields)). |
| Project | A normalized [project](lease-api.md#project) name | The lease's project. The host alias is built from it. |
| Host | A [hostname](lease-api.md#host) | From v1.23, required on a new lease. Older leases use their platform's original host. |
| Platform | A normalized [platform](lease-api.md#platform) | Any well-formed one, supported or not. |
| Profile | A normalized [profile](lease-api.md#profile) | Any well-formed one, supported or not. From v0.12, when the caller named none, it is the platform's default profile, which the CLI fills in before it asks: `agent-windows` for `windows/amd64`, and `agent-linux` for every other platform, supported or not (D93; architect, 2026-11-26, for v0.12-T01, pin P2). A driver cannot tell a profile named from one filled in, and judges both alike. A stored record keeps the profile it was placed with, and is never re-derived (architect, 2026-11-26, for v0.12-T01, pin P25). |
| Size | A normalized [size](lease-api.md#size) | Any well-formed one, supported or not. |
| GPU | `l4`, `l40s` or none, a normalized [GPU](lease-api.md#gpu) | From v1.15 (D206 G1, G2; #0544): the model the lease asks for, from the record's `gpu` or `create --gpu`, never re-derived. None says that the lease asks for no GPU, and is a request as it was before v1.15. |
| Class | `c`, `m`, `r` or none, a normalized [class](lease-api.md#class) | From v1.15 (D206 G4c, #0574; `r` by D206 G4f, #0594): the class the lease asks for, from the record's `class` or `create --class`, never re-derived, and never beside a GPU. None is judged by the size's own minimum on the platform, not as `m`. |
| Memory | A whole number of GiB, 1 to 65536, or none, a normalized memory ([lease-api.md](lease-api.md#fields)) | From v1.16 (D217 M2; #0606): `memory_gib`, what the lease asks for, from the record's `memory_gib` or `create --memory`, never re-derived, and never beside a class. None says that the lease asks for its size's own. |
| Disks | A list of 0 to 4 disks, each a name and GiB, in the order given | From v1.16 (D217 K1, D219; #0606): `disks`, from the record's `disks` or `create --disk`, normalized and never re-derived. Each name is a letter where the platform's OS part is `windows`, and a slug on every other. From v1.17 a disk has a size alone (D230 X3; #0625): the `iops` and `mbps` of a record made before then are not in the request. From v1.24 a disk MAY carry `from`, the ID of the project's copy to restore (D261 G9, #0733). |
| Fast scratch | A Boolean | From v1.22 (D257 F2), true exactly when `create` was given `--ephemeral-local-nvme`. A stored lease without `fast_scratch` asks for none. |
| TTL | A whole number of seconds, from 60 to 86400 | The CLI has refused anything else. A driver MUST NOT clamp it. |
| OpenSSH client folder | Optional text | The caller's `AGENTSPACE_SSH_DIR` when it is set and not empty, and otherwise absent. The folder whose configuration the alias is added to. For tests and worktrees ([lease-api.md](lease-api.md#environment)). |
| Transport override | Optional text | The caller's `AGENTSPACE_PROXY_COMMAND` when it is set and not empty, and otherwise absent. Replaces the driver's own way to reach the host ([Reachability](#reachability)). For tests and worktrees. |

**A name conflict is a failed request** (D259 H1, H7). The driver MUST answer
`Placed::InvalidHost` when a name was taken on another platform or the new Windows host's
Tailscale name is taken. The CLI MUST return `invalid_value`, field `host`, exit 2, with the
driver's message and no lease. It checks the registry after confirmation, and live leases
under the lease lock after sign-in. Before recording an unsatisfiable answer it checks the registry
again, since a plan that does not fit and a request for an unsupported size can skip placement's
registry lock. A live lease alone does not make a project known.

**The request carries no plan, and no driver sees one** (D75; architect, 2026-11-24, for v0.10-T01,
pin P26 as amended). A lease made with `--plan` is asked of a driver as one made with `--size` is,
with the size the CLI picked from the plan, so the request, its result and every rule below are as
they were in v0.09. **A lease whose plan no size holds, `plan_too_large`, is answered by `create`
before any driver's place is called**, so place is never called for it; its record still carries
the name of the driver the CLI resolved, since `driver`, optional on a record in general, is
required on every record that holds `sized_for` or `plan`
([state.md, What a plan lease adds](state.md#what-a-plan-lease-adds)).

**The request carries no label** (from v1.15; D210 Y9, #0586), **and no `for`** (from v1.20; D248, #0664): what `create
--label` and `create --for` say of a lease's host changes nothing of how a lease is placed. A record's `label` and `for` are
kept by [`place_pending`](#place_pending) as every other member is, and are read to name the host in the EC2 console alone, which is no driver operation ([operator.md, The host's name in the EC2
console](operator.md#the-hosts-name-in-the-ec2-console)).

**The request carries no state folder.** Where the lease's key and certificate go is
[state.md](state.md#a-leases-credential)'s, and the CLI's own state folder
([lease-api.md](lease-api.md#environment)) is the CLI's alone. From v0.07 the driver's context
also holds it, and the EC2 driver uses it only to hand it to a provisioning run it starts, for
[`place_pending`](#place_pending) (pin P12, architect, 2026-11-20, for v0.07-T01). From v0.08 a
driver's release step also appends one line to `release.log` in it
([Where the count is logged](#where-the-count-is-logged)).

**The result, always one of these states:**

| State | Other members | Meaning |
|---|---|---|
| `ready` | Host alias, user, expires at | The lease's credential and alias are in place, and a connection through the alias is expected to succeed until the expiry. From v1.05, the host takes SSH now (D153 F1) |
| `unsatisfiable` | Reasons, 1 to 6 | The request cannot be met as asked ([Unsatisfiable requests](#unsatisfiable-requests)). Nothing was issued |
| `pending` | None | Accepted, not yet ready. No credential has been issued. The prototype's driver never answers it; the EC2 driver answers it from v0.07 for a project whose host is not `ready`, and from v0.09 for one whose `ready` host is to be resized for it, or has no recorded type the map holds, or that has a `pending` lease already, and from v1.05 for a lease exactly its `ready` host's size while no other live `ready` lease of the project on the platform holds the host (D153 F1, D156 T4; [Where it places a lease](#where-it-places-a-lease)), and from v1.15 for a lease that asks for a GPU on a host with no full run recorded ([On a `ready` host](#on-a-ready-host), row 7), and from v1.16 for a lease that asks for a disk (row 8 there) |

- **From v1.13, place MAY also answer that the project is unknown** (D191 U1; architect, 2026-12-23, for
  v1.13-T01, pin N2), which is no state, since no lease is made: agentspace does not know the project, as
  [`check_project`](#check_project) defines it. It MUST have issued, written and started nothing. The CLI
  asks `check_project` first, so this is the answer only when that check could not decide, or what it read
  changed since.
- **A result's members that do not belong to its state MUST be left out.** A driver MUST NOT
  answer any other state.
- **Host alias:** the lease's alias, as [lease-api.md](lease-api.md#fields) says for
  `ssh.host_alias`. A driver MUST return exactly the alias the lease's files are made for, and
  that is the alias the CLI avoided colliding with. The CLI does not compare the two: it records
  what it is given, after its own check of the record.
- **User:** the user a connection through the alias logs in as. It is the certificate's
  principal ([lease-api.md](lease-api.md#the-credential)), and the alias MUST log in as it. The
  CLI's check of its records is narrower than lease-api.md's rule for `ssh.user`
  ([lease-api.md](lease-api.md#fields)): it is the pattern in
  [`schemas/state/leases.state.schema.json`](../schemas/state/leases.state.schema.json), because
  the record is validated before it is written. **A driver MUST return a user that matches both**,
  or the `create` ends in `internal` ([Q16](#open-questions)).
- **Expires at:** UTC, to the whole second, and MUST equal the certificate's valid-before time,
  which is its issue time plus the TTL exactly ([lease-api.md](lease-api.md#times)). The CLI
  records it, truncated to the second, as the lease's `expires_at`. The certificate's valid-after
  time is back-dated as [lease-api.md](lease-api.md#the-credential) says (D24, #0029): a driver
  SHOULD back-date it, and the back-dating never moves the expiry.
- **Reasons:** each a code and a message, in the order and with the rules of
  [Unsatisfiable requests](#unsatisfiable-requests). The CLI records only those two members.
- **The CLI adds the driver's name to the record** and prints none of it.
- **The result is an alias and a user, never a host or a port.** Where the host is, and how to
  get to it, is in the alias's files and is the driver's ([Reachability](#reachability)); D6's
  "SSH endpoint" is that alias.

**A result that the CLI's own checks of its records refuse is a failed `create`.** The CLI does
not check a `ready` result's members, or a reason's code, itself. Records are validated before
every write ([state.md](state.md#the-lease-state-file)), so a `ready` result with a host alias or
user missing, empty or in the wrong form, a state other than the three above, or an
`unsatisfiable` result with no reason, ends the command with `internal` ("the change is not
valid", [lease-api.md](lease-api.md#messages)), after the CLI has released a `ready` one as below.
A driver MUST NOT depend on that check.
- **A missing expiry fails earlier,** with the prototype's runtime's own parameter error as the
  message, not "the change is not valid". That is not behavior to copy.

**What a `ready` result means for the caller's machine** (the files are
[state.md](state.md#a-leases-credential)'s): the lease has its own new key pair, a certificate for
it signed by agentspace's CA, and an alias that `ssh` finds through the caller's OpenSSH client
configuration. Their exact contents are state.md's and lease-api.md's. The driver MUST NOT make
any other change to that configuration. **From v1.05 (#0434), a `ready` result MUST mean the host
takes SSH now** (D153 F1; [lease-api.md](lease-api.md#states)): running, its boot-time patch run
finished. Before v1.05 it promised only that a connection was expected to succeed, and the first
connection started the host. **A driver keeps that promise without connecting to the host**: the
EC2 driver answers `ready` only on a host that another live `ready` lease of the project on the
platform holds, which is running, and otherwise answers `pending` and starts a run that brings the
host up and places the lease ([On a `ready` host](#on-a-ready-host); D156 T4). Today's driver makes
no connection to the host from place and starts nothing there itself; that is a property of
today's driver, and a driver that creates compute for a lease MAY do either (D6).

**Who writes the alias, and the `Include` line.** The contract requires that, when place answers
`ready`, the alias exists and is usable ([lease-api.md](lease-api.md#the-credential)). It does not
say whether the driver or the CLI performs the writing. In the prototype the driver does, through
steps that the driver calls and that hold nothing specific to one backend but the login user, the
transport and the host-key settings ([Q5](#open-questions)).

**The CA is checked, never created.** A driver MUST check that agentspace's CA is usable before it
issues anything, and MUST NOT create it ([lease-api.md](lease-api.md#the-credential), #0029's
third point). The check MUST NOT change anything on the caller's machine.

**What the CLI does with each result:**

| Result | The CLI |
|---|---|
| `ready` | Records the lease `ready` with its expiry, host alias and user, and the driver's name; prints it; exits 0 |
| `unsatisfiable` | Records the lease `unsatisfiable` with its reasons and the driver's name; prints it; exits 0; asks no more of any driver for it |
| `pending` | Records the lease `pending` with the driver's name, and no `expires_at`, `ssh` or `reasons` ([state.md](state.md#the-lease-state-file)); prints it; exits 0. The lease leaves `pending` by the driver's own work, never by the CLI's: for the EC2 driver, a finished provisioning run calls [`place_pending`](#place_pending), which makes it `ready` or, from v0.09, `unsatisfiable` with `no_capacity` (D68), and `get` asks [`check_pending`](#check_pending) in the meantime ([Q3](#open-questions), closed for the EC2 driver) |
| The project is unknown, from v1.13 | Records nothing, and ends the command with `unknown_project`, exit 3, the same error [`check_project`](#check_project) leads to |
| A failure | Records nothing, and ends the command with `internal`, exit 1 |

**A failed place MUST remove every file and folder it made, and MUST NOT disturb anything that
was there before it ran. When a removal fails, what it MUST do is
[lease-api.md](lease-api.md#concurrency-and-atomicity)'s** (#0029). A driver that fails after issuing
the credential MUST remove it before it fails, and MUST remove only what it made itself. The table
says what today's driver leaves, which is nothing except in the alias row.

| Failure | When | Left behind |
|---|---|---|
| The CA is missing or unusable | The CA check fails: no CA, a half-made one, or a mismatched or loosened one, by the five checks of [state.md](state.md#its-checks) and no others. The CA folder's place is `ca`'s to check, not the driver's. A driver MUST NOT create the CA ([lease-api.md](lease-api.md#the-credential), #0029). From v0.07 the EC2 driver checks it before a `pending` answer too ([Where it places a lease](#where-it-places-a-lease)) | Nothing; for a `pending` answer, nothing in the host registry either |
| The credential could not be issued | Making the key, checking that it has no passphrase, or signing fails | Nothing from the credential: every file this call made is removed, and the lease's folder too if this call made it. A folder that already existed, and held neither key nor certificate, stays (gap FA-01) |
| The lease ID already has a credential | A key or certificate for this ID exists. A driver MUST refuse, and MUST NOT overwrite or remove it | The existing files, untouched |
| The alias could not be set up | The caller's OpenSSH configuration cannot take it, an alias file for this alias belongs to another lease or to no lease, the transport cannot be found, the transport or a path holds a line break, the alias is not a valid name, or a write fails | The credential is removed, and a foreign file at the alias's place is kept. See below for what the alias step itself can leave |
| The project's host cannot be looked up | From v0.07: the host registry cannot be read or does not validate, the project list cannot be read or does not validate, or the host registry's lock cannot be had within 30 seconds. From v0.09 also: for a project whose record is `ready`, the lease state file cannot be read or does not validate when place reads it for the project's live leases ([Where it places a lease](#where-it-places-a-lease)) | Nothing |
| A provisioning run cannot be started | From v0.07: a run is due and the operator program cannot be found ([Starting a provisioning run](#starting-a-provisioning-run)). A start that fails after the program was found is not a failure of place | Nothing: the host registry is not written |
| Anything else | A file cannot be written | Nothing |

**An alias failure found after the `Include` line was added leaves that line, and it is allowed
to.** A foreign or colliding alias file, or a write that fails, comes after the step that makes
sure of the `Include` line, so it leaves that line (or a configuration holding only it, when there
was none), a dated backup of the configuration when the line was added to an existing one, and the
alias folder. They stay, and a driver MUST NOT remove them
([state.md](state.md#creation-in-order), which settles [Q18](#open-questions)): none of them is a
lease's key, certificate or alias, so they are not what a failed place MUST NOT leave. A failure
that comes earlier, such as a missing transport, a line break or an invalid alias name, leaves
none of these.

**The alias failure's message MUST say what a person has to fix** in agentspace's own words, with
no absolute path ([lease-api.md](lease-api.md#messages) has the wording to follow). The
prototype's message says only that the alias could not be set up, and names the lease ID. That is
a defect already named there, and not behavior to copy. The same holds for a failure to find the
transport: the message says that the lease's way to reach its host cannot be found, and what to do
about it, and carries no path. No wording is fixed for it beyond that rule.

**Idempotence:** none, and none is needed. Place is called once for an ID, and a second call for
the same ID MUST fail without changing the first one's files (the third row above).

### Renew a lease

**Gives a `ready` lease a new certificate, valid from now for the TTL, and nothing else.**

**The request:**

| Input | Value | Notes |
|---|---|---|
| Driver name | The name stored at place | Selects the driver ([The driver's name](#the-drivers-name)). |
| Lease ID | A lowercase UUIDv4, normalized | The lease is `ready` and its `expires_at` has not passed. The CLI has checked both. |
| Project | The project stored at place | |
| Platform | The platform stored at place | From v0.12 (D95): a driver whose login user depends on the platform signs the new certificate for the same user as the first, as the EC2 driver does ([What it supports](#what-it-supports)). The CLI passes the record's `platform`, as it passes its `project`, and never re-derives it (architect, 2026-11-26, for v0.12-T01, pin P25). |
| TTL | A whole number of seconds, from 60 to 86400 | The CLI's own: the flag, or else the lease's current `ttl_seconds`. A driver MUST NOT clamp it. |

**The result: expires at,** UTC, to the whole second, equal to the new certificate's valid-before
time (its issue time plus the TTL, [lease-api.md](lease-api.md#times)). The CLI sets the
lease's `expires_at` to it and `ttl_seconds` to the TTL it asked for, and prints the lease.

**What a driver does:**
- **It replaces the certificate and nothing else.** The key, the alias, the user and the lease ID
  MUST NOT change, so a client that saved the alias keeps working
  ([lease-api.md](lease-api.md#the-credential)).
- **The new certificate MUST NOT be visible until it is complete,** and the previous one MUST stay
  in place until then. A renew that fails leaves the previous certificate, and nothing else of the
  renew, behind.
- **It checks the CA first,** as place does, and MUST NOT create it. The prototype's check creates
  a CA when there is none, as place's does ([Place a lease](#place-a-lease)); that is not behavior
  to copy.
- **It does not revoke the previous certificate** (D10). That one stays valid until its own
  expiry.
- **It needs the lease's key.** A lease with no key is a failure, in agentspace's own words.
- **It makes no connection to the host,** and reads neither the OpenSSH client folder nor the
  transport override. The CLI passes neither.

**Failures of renew,** each leaving the lease's certificate, expiry and files as they were:

| Failure | When |
|---|---|
| The CA is missing or unusable | The same check as place's |
| The credential could not be renewed | The lease's key is missing, or signing or moving the certificate in place fails |

**Idempotence:** each call signs a new certificate from its own time, so a call repeated at a later
second gives a later expiry, and nothing else differs. A retry is safe
([lease-api.md](lease-api.md#agentspace-lease-renew)).

### Release a lease

**Ends the lease's connections on the caller's machine, and takes the lease's local key,
certificate and alias away, so that no new connection can be made with them.** A driver MAY tear
down compute it made for the lease (D6). Release MUST still end the connections it can, remove the
local key, certificate and alias, and succeed, when the host cannot be reached. Today's driver
tells the host nothing (D59). **From v1.05 the last release of a project's leases on a platform
also asks that host's stop, and still tells the host nothing itself**: it starts the operator's
`down -Unleased` detached and never waits for it ([The last release's stop](#the-last-releases-stop);
D153 F3, D158 U1 to U3 and U6). The stop is not a third step and no part of the release's answer.

**From v0.08, release is one operation in two steps**, which the CLI asks for in turn, in one hold
of the lease state lock (D59; architect, 2026-11-21, for v0.08-T01, pin P23):
1. **The check step** checks that the file at the alias's place, if there is one, is this lease's.
   It changes nothing.
2. **The release step** ends the lease's connections and removes its credential and alias.

**Between the two, the CLI writes the record `released`**, unless it is already, or there is no
record, as for a lease that a failed `create` has just placed. Neither step is an operation of its
own: a driver supplies both as its release, the CLI never asks for the release step without asking
for the check step first in the same hold, and a check step that fails ends the release there. The
EC2 driver's order is [The order of a release](#the-order-of-a-release).

**The request, the same for both steps:**

| Input | Value | Notes |
|---|---|---|
| Driver name | The name stored at place | |
| Lease ID | A lowercase UUIDv4, normalized | |
| Project | The project stored at place | The alias is found from it and the ID. |
| OpenSSH client folder | Optional text | As for place, from the same variable, and absent when it is unset or empty. A check MUST keep the same value from place to release ([lease-api.md](lease-api.md#environment)). |

**The result of each step: nothing.** Today's driver returns a record with absolute paths and
flags, which the CLI discards. A transport that carried it would carry those paths, so a driver
MUST return nothing.

**What a driver does in the check step:**
- **It reads the file at the alias's place.** If it belongs to another lease, or to no lease, the
  step MUST fail with "The alias is another lease's" (below), and MUST end no connection, delete
  nothing and log nothing
  ([state.md, Release, and what it leaves](state.md#release-and-what-it-leaves), step 1, which
  also says what counts as a file of no lease). An alias file that is absent is a
  success.

**What a driver does in the release step:**
- **It first checks the alias's place again**, as the check step does, and fails the same way,
  ending nothing, deleting nothing and logging nothing, so that the release step is safe on its
  own whatever changed the file since (architect, 2026-11-21, for v0.08-T01, pin P23).
- **From v0.08, it then ends the lease's connections on the caller's machine** (D59;
  [lease-api.md, `agentspace lease release`](lease-api.md#agentspace-lease-release)): every client
  there that reaches the lease through its alias, with what carries that client's traffic. Only
  then does it remove the alias, so that the release reaches every connection the alias had before
  its credential goes (architect, 2026-11-21, for v0.08-T01, pin P23). **Ending them is best
  effort:** a connection that cannot be ended MUST NOT fail the release or change what the CLI
  prints, and the driver goes on to remove the alias. A connection that is ended is not restored,
  whatever the rest of the release does. The EC2 driver's way is
  [Ending a lease's connections](#ending-a-leases-connections).
- **It removes the lease's alias next.** An alias file that is absent is a success, and the driver
  goes on to the rest.
- **From v0.08, it then ends the lease's connections a second time** (D59's change for v0.08-T01;
  architect, 2026-11-21, for v0.08-T01, pin P23): any client that came back while the first
  ending ran is ended. This second ending is best effort as the first is. **It runs whether or not
  the alias file's deletion succeeded.**
- **From v0.10, it then ends them again, for as long as the ending before ended a client** (#0196;
  E0.10-T03-S02; from v0.12 a backstop, D99). A client below a program that has exited, while the client above it still holds
  that program, is no part of the upper client's tree ([Each with its tree](#each-with-its-tree)).
  Until v0.12 it was not counted on its own while the upper client ran either, so an ending that
  ended the upper client left it running, and only a later ending found it with no client above it;
  a chain of two such programs needed a third ending. Before v0.10 no rule ended such a client after the
  second ending, so it could outlive a release that returned at once, with nothing logged for it.
  v0.08's live release left a proxy holding the alias running a second after it returned, and its
  record does not show which process that was; this is one way it could have happened, and the
  other, a process started after the last ending, is below (finding 1 of
  [its run record](runs/e0.08-t06-s02.md), #0196).
  - **From v0.12, one ending ends every client of such a chain, whatever its depth** (D99; #0228):
    each call of `end_alias_clients` takes a client it found that no tree it built holds as a
    client with no client above it, in the same call, and ends it with its own tree
    ([Each with its tree](#each-with-its-tree)). So the ending that ends the upper client ends
    every client below it too, and a release whose clients are all running when its first ending
    reads the process list ends them all in that ending.
  - **The further endings stay, with the same bounds, as a backstop** (D99): they are no longer
    what ends such a chain, and an ending that ends none stops them, so they cost nothing on a
    quiet release. A client can still come back while a release runs, through the desktop app's
    own copy of the alias's ProxyCommand line (D59), in the moments before #0229's refusal applies
    to it, and a further ending ends it.
  - **After each ending from the second on that ended at least one client, the release MUST end
    them again, within the bounds below.** It MUST stop at the first ending that ends none, or that
    cannot look for the clients at all.
  - **A release MUST make at most six endings in all, and MUST start none after the second once 10
    seconds have passed since the first started.** Each ending returns within 10 seconds of its own
    start ([Each with its tree](#each-with-its-tree)), so a release's endings take at most 20
    seconds between them, as its two did before v0.10, against the 30-second
    wait of every other changing command ([Ordering and concurrency](#ordering-and-concurrency)). **From v1.20 a release
    can wait 10 seconds more in all for files that another program has open**
    ([state.md, Replacing a file](state.md#replacing-a-file)), which count as no time of its endings. When all of
    these are at their longest at once, another changing command can answer that the records are busy.
  - **Each further ending is one call of `end_alias_clients`**, as the second is, and best effort
    as every ending is. A release with no client, or whose second ending ends none, makes two
    endings, as before v0.10.
- **It appends one line to `release.log` in the CLI's state folder**, how many connections all of
  its endings ended between them, in the form of
  [Where the count is logged](#where-the-count-is-logged), whichever driver it is (architect,
  2026-11-21, for v0.08-T01, pin P23). **A release of three endings or more MUST count them as that
  section counts two** (E0.10-T03-S02): `<n>` is the clients every ending that read the process
  list ended, summed; `<k>` is the clients that the last ending that read it could not end, each
  once, so that a client an earlier ending could not end, and a later one ended or found gone, is
  not in it; and `<e>` is the Windows error of the first ending that could not read it.
- **It then removes the lease's key, certificate and anything else it made for the lease,**
  including a leftover temporary file of a renew that was cut short.
- **It does not edit the caller's OpenSSH client configuration.** The line that pulls the alias
  folder in stays ([state.md](state.md#a-leases-credential) says what release leaves).
- **It needs no CA** and runs no CA check, so release works on a machine whose CA is missing.
- **It does not revoke any certificate (D10).** Until v0.08 it closed no open connection either;
  from v0.08 it ends those on the caller's machine, as above, and none on the host (D59).

**A release MUST leave no process holding the alias that its endings can end** (#0196;
E0.10-T03-S02). When the release step returns, every client of the alias that was running when its
last ending read the process list has been ended, or is counted in its `release.log` line as one
that could not be ended ([What cannot be ended](#what-cannot-be-ended)), or is in the tree of a
client so counted. A client, here, is a process that
[Which processes are the alias's clients](#which-processes-are-the-aliass-clients) takes as one;
v0.10 does not change those rules. Two cases are outside this, and the release makes no claim about
them:
- **A process started after the last ending read the process list.** Deleting the alias file does
  not stop every client from coming back: the Claude desktop app's `ssh.exe` names its own
  `claude-ssh-proxy.exe` as its ProxyCommand, which runs the alias's ProxyCommand line from the
  app's own `proxy-command.txt` (decisions.md, D12's findings for E3.03, and D9's for
  E0.02-T03-S01). So the app can start the alias's `agentspace-ssh-proxy.exe` after the alias file
  is gone, and a release cannot end a process that does not yet exist. **From v0.11 such a process
  opens no tunnel**: the ProxyCommand refuses a lease alias whose record is not `ready`, a
  `released` one among them, and an argument of lease alias form while the lease state file cannot
  be read or is not valid, with exit 1 before it reads the host registry or starts anything
  ([operator.md, A lease that is not ready (#0229)](operator.md#a-lease-that-is-not-ready-0229);
  architect, 2026-11-25, for v0.11-T01, pins P21 and P22). The CLI records `released` before the
  release step, so every such process started after that write is refused.
- **Endings stopped by the bounds above**, at six or at 10 seconds, while the last still ended a
  client. Only a client that comes back as fast as it is ended can cause it.

**A release that fails part way MUST NOT leave a lease `ready` or `expired` with its alias, key or
certificate partly gone** ([lease-api.md](lease-api.md#concurrency-and-atomicity), #0041). From
v0.08 the two steps meet that (architect, 2026-11-21, for v0.08-T01, pin P23): the CLI records
`released` after the check step and before the release step, so whatever a failed release step
leaves, the record is `released`, and a retry finishes it. The prototype removes the alias, then
the folder, and then the CLI records. A failure to remove the folder, after the alias went, leaves
a `ready` lease with no alias. That is not behavior to copy.

**Idempotence: release MUST be repeatable, and a repeat MUST finish what an earlier one left**,
ending any connection of the lease that remains on the caller's machine as the first did.
A lease with nothing left to remove, or one that never existed, is a success and not a failure
([lease-api.md](lease-api.md#agentspace-lease-release)). This is what lets the CLI try again, call
release after a failed `create`, and, as lease-api.md requires, call it again for a `released`
lease to delete what a failed release left. Where the CLI's `release` answers `not_found` for an
unknown lease, that is the CLI's own answer and no driver has been asked.

**When the CLI asks.** A driver is asked to release a lease that has just been placed, or whose
stored state is `ready` (which includes one that has `expired`, since `expired` is never stored),
or is `released`. It is asked for no lease that is `unsatisfiable`:
- **`ready`:** the prototype asks.
- **`released`:** lease-api.md requires `release` to delete whatever a failed release left, so the
  CLI MUST ask the driver again. The prototype does not: it returns a `released` lease unchanged
  and touches no files. That is #0041's defect
  ([lease-api.md](lease-api.md#agentspace-lease-release)), and it stays unmet until the rewrite.
- **`pending`, with a `driver`:** from v0.07 the CLI asks that driver to release it, as it asks for
  a `ready` one (pin P16, architect, 2026-11-20, for v0.07-T01). A `pending` lease has no
  credential or alias by contract, but a placement killed part way can have left that lease's
  files, and lease-api.md's `released` state says its local credential and alias are gone. So the
  driver's release removes the alias file only when its owner mark names this lease, then the
  lease's folder, and a missing file is not a failure; for a lease that has no files it removes
  nothing. It runs under the lease state lock, so it serializes with
  [`place_pending`](#place_pending), which re-reads each record and skips one that is no longer
  `pending`: a lease released first is never placed. **With no home folder, the cleanup is
  skipped and the release still succeeds**, as lease-api.md's exit-code order requires (pin P16,
  architect, 2026-11-20, for v0.07-T01); a later release of the `released` lease, with the home
  set, removes what is left, as for any `released` lease above. The project's host, and a run
  making it, are kept (D25). Leftovers of a lease that is still `pending` are also removed first by
  its next [`place_pending`](#place_pending) (pin P14.5, architect, 2026-11-20, for v0.07-T01).
- **`pending`, with no `driver`:** the CLI records `released` and asks no driver.
- **`unsatisfiable`:** nothing was issued, so nothing is asked.

**Failures of release,** each leaving the lease as the failed step found it, so that a retry
finishes the job:

| Failure | Step | When |
|---|---|---|
| The alias is another lease's | The check step | The file at the alias's place does not name this lease. Nothing is ended, logged or deleted, and the CLI writes no record |
| The alias is another lease's | The release step | The same, found by its own check. Nothing is ended, logged or deleted, and the record stays `released` |
| The credential or alias could not be deleted | The release step | A file cannot be removed, within 10 seconds when another program has it open (from v1.20; [state.md, Replacing a file](state.md#replacing-a-file)). The connections ended stay ended, every ending after the alias file's deletion runs and its line is logged, and the record stays `released` |

A failure's message SHOULD be the wording lease-api.md's table gives for release, and MUST be in
agentspace's own words and MUST NOT carry an absolute path. The prototype lets the underlying
error through, path and all ([Failure](#failure)).

**A connection that cannot be ended is not a failure of release** (D59; architect, 2026-11-21, for
v0.08-T01). Neither is a failure to look for the connections at all. The release goes on, and what
it could not end is logged, never printed
([Ending a lease's connections](#ending-a-leases-connections)).

### check_pending

**Checks a pending lease: it lets a driver carry on with a placement it answered `pending`, each
time a caller polls the lease with `get` (D48; card #0143).** It changes no lease, and nothing
`get` prints on stdout. It is new in v0.07; the code's boundary has it with a default that does nothing
and answers `nothing` (D55), which is all a driver that never answers `pending` needs.

**The request:**

| Input | Value | Notes |
|---|---|---|
| Driver name | The name stored at place | Selects the driver ([The driver's name](#the-drivers-name)). |
| Lease ID | A lowercase UUIDv4, normalized | The lease's stored state is `pending`. |
| Project | The project stored at place | |
| Platform | The platform stored at place | From v0.12: a driver that keys its compute by platform finds the lease's host by it, as the EC2 driver does (D91). The CLI passes the record's `platform`, as it passes its `project`, and `check_pending` takes that stored platform, never a flag read again (architect, 2026-11-26, for v0.12-T01, pin P32). |
| OpenSSH client folder | Optional text | As for place, from the same variable. Whatever the driver starts to place the lease later uses it ([Starting a provisioning run](#starting-a-provisioning-run)). |
| Transport override | Optional text | As for place, from the same variable, and for the same reason. |

**The result, from v1.14, is one of six, and there is no failure** (`PendingCheck` in the code's boundary; #0532,
D197 W3, W4):

| Result | When | What the CLI does with it |
|---|---|---|
| `nothing` | There was nothing to start: no try is due, one is running already, or the driver could not tell because another process holds what it needs | Says nothing |
| `started` | A try was due, and it was started | Says nothing, and forgets an earlier start that failed |
| `not_started` | A try was due, and it could not be started | Says so, unless a later poll of the same wait shows a start that was made, or a try that failed since |
| `not_listed` | Nothing can be made for the project: it has no host on the platform and is not on the project list | Says so, and ends a `--wait` when two polls in a row answer it |
| `not_approved` | The same, for a project that is on the list and not approved for the platform | As for `not_listed` |
| `unreadable` | The records that decide it could not be read | As for `not_listed` |

**No result changes `get`'s document or its exit code**, and a `get` that would have succeeded without the check
succeeds with it (architect, 2026-11-20, for v0.07-T01). The words are
[lease-api.md, Why a lease stays pending](lease-api.md#why-a-lease-stays-pending)'s. **The result carries no detail**:
no path, no ID and no other program's words. Until v1.14 the result was nothing, and the CLI dropped a
failure.

**What a driver MUST and MUST NOT do in it:**
- **It MUST NOT write the lease state file or take the lease state lock**, and MUST NOT issue a
  credential or write an alias. A lease leaves `pending` only through the driver's own placement,
  under the lock ([`place_pending`](#place_pending) for the EC2 driver), so `get` stays read-only
  for leases ([lease-api.md](lease-api.md#agentspace-lease-get); state.md: `get` MUST NOT write the
  lease state file).
- **It MUST NOT wait for the placement to finish, or for a lock that a command changing leases
  holds** ([lease-api.md](lease-api.md#concurrency-and-atomicity): `get` MUST NOT wait for one).
  **It MUST end within 20 seconds** (pin P12, architect, 2026-11-20, for v0.07-T01), started work
  or not, since a caller polls `get`. The EC2 driver tries `hosts.lock` without waiting, and its
  start of a run is one call that never waits for the run
  ([Starting a provisioning run](#starting-a-provisioning-run)).
- **When the start itself has not returned within the 20 seconds, `get` returns at the bound
  regardless**, prints the lease as it read it and exits 0, and uses nothing the start returns
  later. The start counts as made: the record's `last_attempt_at` was written before it, so the
  5-minute rule holds, and no other `get` starts a second run in that time (architect, 2026-11-20,
  for v0.07-T01).
- **It MUST NOT read the CLI's standard input, write to its standard output or standard error, or
  prompt** ([The boundary](#the-boundary)), and what it starts MUST NOT write to them either.
- **It MAY start work that outlives `get`**, which is how the EC2 driver carries on making a host,
  or placing a lease on a host that is already `ready`
  ([Starting a provisioning run](#starting-a-provisioning-run)). **From v1.05 a `ready` host's
  first live lease is one such lease** (D153 F1, D156 T4): its run starts the host when it is
  stopped, so a `get` of it can start the run that brings the host up, as a `get` on a host being
  made does.
- **Idempotence:** any number of calls is safe. A driver bounds how often a call starts work; the
  EC2 driver starts a run at most once every 5 minutes for a host, unless the last run succeeded, or from
  v1.20 once a minute after one that AWS had no host free for
  (D77, D252 A1; [Starting a provisioning run](#starting-a-provisioning-run), step 2).

**When the CLI asks:** once per `get` of a lease whose stored state is `pending`, after it has read
the records and before it prints. **From v1.05, `get --wait` and `create --wait` ask once per poll**
whose read finds the lease still `pending`, each poll being one such `get`, outside the lease state
lock ([lease-api.md, `get`](lease-api.md#agentspace-lease-get); D153 F2); the 5-minute rule of
step 2 still bounds how often a run starts. A driver that panics counts as `nothing`.
`list` never asks, and neither do `create` without `--wait`, `renew` and `release`. **A `pending` record with no `driver`, or one whose `driver` names a driver the CLI does
not have, is asked of no driver**, and `get` prints it as always (architect, 2026-11-20, for v0.07-T01). Every
record a v0.07 `create` writes carries `driver` ([state.md](state.md#the-lease-state-file)). So
`get` of such a record starts nothing.

### check_setup

**Says whether the last try at setting up a pending lease's host failed, and why** (from v1.13 for a command the
driver's backend refused, #0509, D195 R4; from v1.14 for every cause, #0532, D197 W3), so that the CLI can tell the
caller why the lease stays `pending`. It changes nothing. The code's boundary has it with a default that answers
`unsure`, which is all a driver that keeps no such record needs.

**The request:**

| Input | Value | Notes |
|---|---|---|
| Home folder | A full path, or none when the CLI has none | Where the driver reads what decides it. |
| Project | The project stored at place | |
| Platform | The platform stored at place | |

**The result is one of four, and there is no failure** (`SetupCheck` in the code's boundary):
- **`failed`, with a cause**: the last try failed for it, and no later one has begun. The CLI writes its one warning
  line. **A `--wait` ends on the causes `refused` and, from v1.16, `stack_refused` and a disk of the lease's own that AWS will not change yet, and from v1.20 `stack_stuck` and `no_network`, and from v1.25 `disk_full`, alone** ([lease-api.md, `get`](lease-api.md#agentspace-lease-get)).
- **`retrying`, with a cause**: an earlier try failed for it, and a later one has begun since. The CLI tells it
  as the earlier try's, and it ends no wait.
- **`not_failed`**: no try is known to have failed since one last succeeded.
- **`unsure`**: what decides it is missing or could not be read. The CLI goes on, says nothing of it, and keeps
  what an earlier poll of the same wait found.

**The cause is one of twenty** (`SetupCause` in the code's boundary; eleven until v1.15, thirteen until v1.16, fifteen until v1.20, eighteen until v1.25, nineteen until v1.26). The CLI's words for each are
[lease-api.md, Why a lease stays pending](lease-api.md#why-a-lease-stays-pending)'s:

| Cause | The try |
|---|---|
| `refused` | Ended because the backend refused a command |
| `not_listed`, `not_approved` | Found the project off the project list, or not approved for the platform |
| `unreadable` | Could not read the host registry or the project list |
| `log`, `record`, `deploy`, `start`, `sync`, `bootstrap`, `gpu` (from v1.15), `place` | Failed at that step |
| `stack_refused` (from v1.16; #0542, D215 R1) | Ended because the backend refused what the deploy step asked of it to make or change the host, or because the right to ask it could not be had |
| `stack_stuck` (from v1.20; #0679, D252 A7) | Ended because what the backend keeps of the host is stuck there, and the try could not free it |
| `start_failed` (from v1.20; #0679, D252 A6) | Asked the backend to start the host's machine, which did not come up. It carries the backend's code for why, and no more of its words |
| `boot_disk` (from v1.26, #0759, D268 J10 to J12) | Could not bring back the host's boot disk or rule out an existing boot snapshot before creating a stack. The lease stays `pending`. The next try checks again. This cause carries no extra fields and does not end a wait. |
| `disk_full` (from v1.25, #0744, D265 H24) | Found the boot disk full. It carries the whole MiB free for the login user |
| `no_network` (from v1.20; #0679, D252 A4) | Was to make a new host, and the region the backend makes new hosts in has no network. It carries that region |
| `no_capacity` (from v1.15; #0558, D206 W7) | Found that the backend has no host of the type free. It carries that type and the zones that had none, in the order they were tried, and no zones when none is known |
| `disks` (from v1.16; #0609, D217 K6) | Set the host up, and could not make or raise a disk that a lease asked for. It carries each such disk's name, or its letter, and why: `failed`, `changing` (the backend has not finished its last change of it) or `no_more_changes` (it has had the changes the backend allows in 24 hours), and when the try said so. **The CLI MUST tell a lease of its own disks alone, and only of a try that ended after the lease was made**: for a lease that asked for none of those named, or that was made later, the answer is `not_failed` |

**What a driver MUST and MUST NOT do in it:**
- **It MUST NOT write anything, take any lock, call its backend or start a program.**
- **It MUST NOT answer `failed` of a try that a later one has followed**, since a `--wait` ends on
  `failed` with `refused` or `stack_refused`, and from v1.20 with `stack_stuck` or `no_network`, and from v1.25 with `disk_full`. It answers `retrying`.
- **The answer carries no detail but `no_capacity`'s type and zones, from v1.16 `disks`' names and from v1.20
  `no_network`'s region and `start_failed`'s code, and from v1.25 `disk_full`'s free MiB.** The backend's words, and any ID, stay in the
  driver's own log.

**When the CLI asks:** at each read of a lease whose stored state is `pending`, by `get`, `get --wait` and
`create --wait`, outside the lease state lock. Its place beside [`check_pending`](#check_pending), which MAY
start a new try and so end what this answers, is:
- **A `get` without `--wait` MUST ask it before**: a caller that asks with `get` now and then would otherwise
  start a new try each time and never be told.
- **The first poll of a `--wait` MUST ask it after**: the wait would otherwise end on the try before the one
  it has just started.
- **Every later poll of a `--wait` MUST ask it before**: a try that was refused 5 minutes or more after it
  began would otherwise be missed, since `check_pending` then starts a new one. A refusal that a later poll
  finds there came after the first poll, unless the first poll's answer was `unsure`. A new try that
  another command starts between two polls still keeps that refusal from ending the wait: from v1.14 the
  answer is then `retrying`, which the wait tells if it still stands at its end.

**`check_pending` is asked at every read all the same**, the one that ends a wait included. A `create`
without `--wait` never asks for this. A record with no `driver`, or one the CLI does not have, is asked of
no driver, as for `check_pending`, and a driver that panics is `unsure`.

**The EC2 driver's check** reads the host's [`run-refused`
note](state.md#the-provisioning-runs-refused-note), then the host's record:
- **No note is `not_failed`.** A run removes the host's note only when it ends with no failure.
- **A note as new as the record's `last_attempt_at`, or newer, is `failed`** with the note's cause. A note of the
  same second counts, since a run can fail in the second it was recorded.
- **An older note is `retrying`** with the note's cause: it is of an earlier run. The record's
  `last_attempt_at` is written before a run starts, and an older run's note stays until a run ends
  with no failure, or fails and writes over it (D197 W2). So two waits that watch one host both learn of one
  failure, whichever of them starts the next run.
- **Each of the note's words is the cause of the same name**
  ([state.md](state.md#the-provisioning-runs-refused-note)), and `no-capacity`'s type and zones, from v1.16 `disks`'
  names and words, with the note's time, and from v1.20 `no-network`'s region and `start-failed`'s code, and from v1.25 `disk-full`'s free MiB, are passed on as the note gives them. Until v1.14 a note that did not say `refused`, and an older
  one, were told of to nobody.
- **`unsure`** when there is no home folder, when the project or platform is not one a host can have, when
  the note cannot be read, is not whole or holds a word the driver does not know, or when the registry cannot be read or holds no such record, or
  the record no `last_attempt_at`.

### check_sign_in

**Says whether the caller's sign-in to the driver's backend works, before a command that needs the backend
does anything** (from v1.12; #0502, D187, D188). It changes nothing. The code's boundary has it with a
default that answers `unknown`, since a driver that makes no check cannot say that the sign-in works
(architect, 2026-12-22, for v1.12-T01, pin P1). That is all a driver whose backend needs no sign-in needs.

**The request:**

| Input | Value | Notes |
|---|---|---|
| Home folder | A full path, or none when the CLI has none | Where the driver MAY read its own settings. The EC2 driver reads the current region there. |
| Variable lookup | The CLI's own lookup of an environment variable by its name | A driver MUST NOT read the environment itself ([The boundary](#the-boundary)). The CLI hands over its lookup, so it names no variable of any backend. |

**The result is one of three, and there is no failure:**
- **`works`**: the sign-in works.
- **`expired`**: the backend's own tool said that the sign-in has expired or is missing. The CLI fails the
  command with `sign_in_expired` ([lease-api.md, The sign-in check](lease-api.md#the-sign-in-check)).
- **`unknown`**: the check could not be made, or failed for any other reason. The CLI goes on as it does for
  `works`, and says nothing of it (D187 F3).

**What a driver MUST and MUST NOT do in it:**
- **It MUST end within about 20 seconds** (architect, 2026-12-22, for v1.12-T01, pin P2), whatever its backend does, and MUST answer `unknown` when it had to
  end the check itself.
- **It MUST NOT answer `expired` for a failure it is not sure of**, since that fails the caller's command.
- **What the check read MUST NOT be printed, logged or stored**, nor put in the result, not even masked: it can name an account.
- **It MUST NOT take the lease state lock, or read or write the lease state file.**

**When the CLI asks:** once for each `create`, `renew`, `touch` and `get --wait`, before it takes the lease
state lock or reads the records, and in a `--wait` again after a sleep, once 20 seconds or more have passed since the
last check ended (pin P5). No other command asks. The
stored driver is not known before the records are read, so the CLI asks the driver that it would ask to place
a lease ([The driver's name](#the-drivers-name)).

**The EC2 driver's check** is one AWS CLI call, `aws sts get-caller-identity --region <region> --output json`,
through the program the operator's calls use ([operator.md, Programs it starts](operator.md#programs-it-starts))
or the one `AGENTSPACE_AWS_CMD` names:
- **`<region>` is the current region** of [the regions file](state.md#the-regions-file), and its default when
  the file is missing or cannot be read, or there is no home folder. Any region answers this call for the whole account.
- **Its stdout is null, so the account ID never reaches agentspace.** Its stderr is read into memory alone. Its
  stdin is null.
- **It is `expired` when the call fails and its stderr passes the operator's sign-in test**
  ([operator.md, AWS failures](operator.md#aws-failures)), **unless that text names a certificate or says
  `signature expired`**, in any case (architect, 2026-12-22, for v1.12-T01, pin P3): an expired TLS
  certificate and a wrong clock are not the sign-in. `The security token included in the request is expired`
  is `expired`.
- **At 20 seconds it is ended with its whole process tree**, and the answer is `unknown`: the AWS CLI can start
  slowly on a loaded laptop, and an answer lost to a shorter bound would leave the silent `pending` lease that
  this check is for. A program that is
  missing or cannot be started is `unknown` too.

### check_project

**Says whether agentspace knows a project, before a `create` does anything for it** (from v1.13; #0515,
D191 U1, U2). It changes nothing. The code's boundary has it with a default that answers `unsure`, since a
driver that makes no check cannot say that a project is unknown (architect, 2026-12-23, for v1.13-T01, pin
N1). That is all a driver that keeps no list of projects needs.

**The request:**

| Input | Value | Notes |
|---|---|---|
| Home folder | A full path, or none when the CLI has none | Where the driver reads what decides it. |
| Project | A normalized [project](lease-api.md#project) name | The lease's project. |
| Host | A [hostname](lease-api.md#host) | From v1.23, required on a new lease. Older leases use their platform's original host. |
| Platform | A normalized [platform](lease-api.md#platform) | Any well-formed one, supported or not. |

**The result is one of three, and there is no failure:**
- **`known`**: agentspace knows the project. The CLI goes on.
- **`unknown`**: it does not. The CLI fails the command with `unknown_project`
  ([lease-api.md, The project check](lease-api.md#the-project-check)).
- **`unsure`**: what decides it could not be read. The CLI goes on as it does for `known`, says nothing of
  it, and place decides.

**What a driver MUST and MUST NOT do in it:**
- **It MUST NOT write anything, take any lock, call its backend or start a program**, so that the error
  comes at once and leaves nothing.
- **It MUST NOT answer `unknown` when something it needs could not be read**, since that fails the
  caller's command.
- **It MUST judge the project alone**: a platform, profile or size that the driver does not support is
  place's to answer, once the project is known (pin N3).

**When the CLI asks:** once for each `create`, before [`check_sign_in`](#check_sign_in), and before it takes
the lease state lock or reads the records. No other command asks. It asks the driver that it would ask to
place a lease ([The driver's name](#the-drivers-name)).

**The EC2 driver's check** reads [the host registry](state.md#the-host-registry), then, only when that holds
no record for the exact project, platform and hostname, [the project list](state.md#the-project-list):
- **A record of the named host on the platform is `known`**, in state `ready`, `creating` or `failed`, and the
  project check skips the list. Placement still reads it for limits (D261 G7). A sibling alone
  does not make it `known`.
- **With no such record, an entry on the project list is `known`, whatever platforms it approves.** Whether
  the entry approves the lease's platform is place's to decide
  ([Where it places a lease](#where-it-places-a-lease)).
- **Both files read, and neither naming the project, is `unknown`.** A missing file reads as one that holds
  nothing, as for place.
- **No home folder, or a file it needs that cannot be read or does not validate, is `unsure`.** Place then
  fails a supported request with `internal`, and answers an unsupported one with its reasons, since it
  reads neither file for that one ([Where it places a lease](#where-it-places-a-lease)).
- **It takes no `hosts.lock`**: agentspace replaces each file whole, and place reads both again under its
  lock.

## Unsatisfiable requests

**A request the driver cannot meet MUST end `unsatisfiable`, with a reason for every value it
cannot meet, and never be met by something else (D5).**
- **The driver decides it, in place, before it issues or changes anything.** The CLI checks only a
  value's form, so a well-formed platform, profile or size is always passed on. The result is a
  state and not a failure, and the CLI exits 0 with it
  ([lease-api.md](lease-api.md#agentspace-lease-create)).
- **Every reason that applies MUST be listed, each code once, in the order and with the wording
  rules of [lease-api.md](lease-api.md#fields).** A reason's message quotes the normalized value
  that cannot be met, and names no backend (D1).
- **`no_capacity`** is for a request that is supported, but for which no capacity can be found.
  The prototype's driver never has a reason to answer it. The EC2 driver answers it from v0.12 for a
  project that has no host on the lease's platform and whose entry on the project list does not approve it
  (D91; [Where it places a lease](#where-it-places-a-lease)). From v0.07 until v1.13 it also answered it
  for a project that has no host and no entry (D54), which is now unknown, and no lease
  (D191 U1; [`check_project`](#check_project)). From v0.09 it also answers it for a size
  larger than the recorded type of the project's `ready` host, and from v1.15 for a GPU that host
  does not have (D206 G5) or for a class with more memory than it has (D206 G4c, G4f), while another live `ready` lease of
  the project holds that host, from place at once ([On a `ready` host](#on-a-ready-host), row 5),
  and from [`place_pending`](#place_pending) after a run (D66, D68; architect, 2026-11-23, for
  v0.09-T01, pins P1 and P2). A host with no recorded type is never refused so: it answers
  `pending`. It applies only to a supported request, so it is never listed beside an
  `unsupported_*` reason.
- **From v1.11 the EC2 driver also answers `no_capacity` for a `pending` lease whose size's type
  no zone offers** (D183 Z2; [operator.md, Where a new host goes](operator.md#where-a-new-host-goes)).
  When a provisioning run's deploy step is to create the host's stack and no zone of the current
  region with a subnet in agentspace's network offers the type it asked for, no stack is made, and
  the run calls the driver's `refuse_unoffered_keyed` for its host, with every type such a zone
  offers. **It answers `unsatisfiable`, with exactly one reason, `no_capacity`, each `pending`
  lease of the host's project on its platform, placed by this driver, whose size's type in the
  platform's column ([Sizes and instance types](#sizes-and-instance-types)), or from v1.15 its class's type
  (D206 G4c), or from v1.16 the type its memory asks for (D217 M2), is not offered**, and
  MUST leave every other record as it is: a lease whose type is offered stays `pending`, and a
  size with no type in the column, one under `l` on `windows/amd64`, is never answered so. **From v1.15 it
  MUST leave every lease that asks for a GPU too** (D206 G6): one in the file then was made after
  the run decided on a plain type, and the next run decides for it.
  - **It answers each lease as [`place_pending`](#place_pending)'s step 3.4 answers one**: under a
    hold of its own of the lease state lock, re-reading the lease state file in it, the lease's
    leftover files removed as release removes them, then only its `state` and `reasons` written. A
    removal or a write that fails leaves the lease `pending`, named as a failure, and stops no
    other. The run released the lease state lock before its first call to AWS
    ([operator.md, provision](operator.md#provision), step 4.4), so the driver takes it again
    here. It reads no host record, starts nothing and calls no backend.
  - **The EC2 driver MUST emit its message byte for byte as below** (the architect's wording,
    2026-12-18), with `<project>` the normalized project and `<size>` the normalized size, each
    quoted as every reason quotes. It names the project and the size, no backend (D1), and no
    region or zone by name:

    ```
    No capacity for project '<project>' at size '<size>': no zone of agentspace's current region offers it.
    ```

    **From v1.16, for a lease that asks for more memory than its size's own type has, it MUST be this one**, `<n>` being the GiB
    it asks (D217 M2):

    ```
    No capacity for project '<project>' at size '<size>' with <n> GiB of memory: no zone of agentspace's current region offers it.
    ```

  - **A lease so answered MUST NOT be tried again** (the architect's ruling, 2026-12-18): it is
    `unsatisfiable`, so a later run's deploy step does not size the host for it
    (`resize_target_on`), `place_pending` passes over it, and the lease CLI's `get` asks
    `check_pending` for a lease stored `pending` alone. **A later `create` is judged afresh**, as
    for every `no_capacity` ([lease-api.md, Fields](lease-api.md#fields)).
- **From v1.15 the EC2 driver also answers `no_capacity` for the `pending` leases of a GPU model
  that the project's host cannot have** (D206 G6). When a run's deploy step was to give the host a
  GPU type, and either no zone can take a new host of it
  ([operator.md, Where a new host goes](operator.md#where-a-new-host-goes)) or the zone the host is
  in does not offer it ([operator.md, A host that becomes a GPU host](operator.md#a-host-that-becomes-a-gpu-host)),
  the run calls the driver's `refuse_gpu_unoffered_keyed` for its host, with that type and, in the
  second case, the zone. **It answers `unsatisfiable`, with exactly one reason, `no_capacity`, every
  `pending` lease of the host's project on its platform, placed by this driver, that asks for that
  type's model, whatever its size**, and MUST leave every other record as it is: a lease that asks
  for no GPU, or for the other model, stays `pending`, and the next run decides for it afresh. A
  record that asks for a GPU at a size under `xl`, which only a hand edit makes, or a build from before
  D206 G4b, is left too.
  - **It answers each lease as the item above says `refuse_unoffered_keyed` does**, and a lease so
    answered MUST NOT be tried again, by the same rule.
  - **A known limit: each run refuses one model only.** With an `l4`, an `l40s` and a plain lease
    waiting and neither GPU offered, the plain lease gets its host on the third run. A run
    follows a refusal as it follows any failed run, at a later `get` or `create` and no sooner than
    5 minutes after the start of the run that refused
    ([Starting a provisioning run](#starting-a-provisioning-run), step 2; D77).
  - **The EC2 driver MUST emit these two messages byte for byte**, the first when no zone can take
    a new host, the second when the host's own zone does not offer the type. `<project>`, `<size>`
    and `<gpu>` are the lease's own normalized values, `<zone>` the host's zone, and `<asked>` the
    size of the type the run was to give the host, which can be larger than the lease's. "The largest"
    is the largest among the waiting leases that ask for no GPU and those of the same GPU model; a
    waiting lease of the other model is not counted:

    ```
    No capacity for project '<project>' at size '<size>' with GPU '<gpu>': no zone of agentspace's current region offers that GPU at size '<asked>', the largest the waiting leases ask.
    No capacity for project '<project>' at size '<size>' with GPU '<gpu>': its host is in zone '<zone>', which does not offer that GPU at size '<asked>', the largest the waiting leases ask.
    ```
- **From v1.15 the EC2 driver also answers `no_capacity` for the `pending` leases that ask for a GPU
  on a host whose GPU setup another lease stands in the way of** (D206 N3). A run MUST NOT install a
  part of that setup, or restart the host, while another lease is `ready` there, so when a part does
  not work on such a host the run calls the driver's `refuse_gpu_held_keyed` for it, and then fails.
  **It answers `unsatisfiable`, with exactly one reason, `no_capacity`, every `pending` lease of the
  host's project on its platform, placed by this driver, that asks for a GPU and that some run could
  place, of either model**, and MUST leave every other record as it is, so no lease that asks for no
  GPU waits behind one that cannot be met.
  - **Each lease MUST be refused only while a live `ready` lease of the project on the platform holds
    the host**, by the words of [On a `ready` host](#on-a-ready-host), in the file read in that lease's
    own hold of the lease state lock. Once none does, the leases not yet answered stay `pending` and
    are not in the result, and the next run MAY set the GPU up.
  - **The message is the one [On a `ready` host](#on-a-ready-host) gives a lease whose GPU the host
    does not have, byte for byte**, for the lease's own project, size and GPU, though the host may be
    of the model asked for: its GPU cannot be used until the other leases are released.
  - **It answers each lease as `refuse_unoffered_keyed` does**, and its failures are that function's.
    It reads no host record and calls no backend, and a lease so answered MUST NOT be tried again,
    by the same rule.
- **A driver MUST NOT swap one value for another,** whether it is the platform, the profile or
  the size, however close a match it has.
- **A host larger than the size asked for meets the request, and is not a swap (D66).** D5 forbids
  handing back less than was asked. A lease placed on a larger host keeps, as its `size`, the size
  asked for, and nothing in it shows the difference (D1).
- **An unsatisfiable lease needs nothing from any driver afterwards:** no credential, no alias and
  no host were touched, so `release` of it is the CLI's no-op.
- **A request no driver can meet is `unsatisfiable`** (D5: "no backend can meet"). With one
  driver, its reasons are the lease's. With several, how reasons combine is
  [Q2](#open-questions)'s.

**What a driver supports is its own,** and the CLI never reads it. The EC2 driver supports, from
v0.12, three platforms, each with one profile, and, from v0.09, four sizes, with a fifth, `xs`, on
the two Linux platforms from v1.0 ([What it supports](#what-it-supports); D131), and a sixth,
`2xl`, from v1.13 (D193), and a seventh, `4xl`, from v1.15 (D206 G4d); from v1.20 `windows/amd64` takes
`l`, `xl`, `2xl` and `4xl` alone (D249 W1), class `c` at `2xl` and `4xl` (D206 G4c), and classes `m` and `r` at
all four (D206 G4f). The
contract never says which values a driver supports, so a later driver adds platforms, profiles and
sizes without a new contract version ([lease-api.md](lease-api.md#versioning)). Supporting a size
that v0 answered `unsatisfiable` is not a new contract version either
([decisions.md, v0.09: size classes](decisions.md#v009-size-classes)), and neither is supporting a
platform and a profile, with each platform's default profile (D93).

## Reachability

**How a connection through a lease's alias reaches the lease's host is the driver's (D9).** The
CLI and its caller hold no part of it.

**What the contract requires of every driver:**
- **After a `ready` place, `ssh <host alias>` MUST reach the lease's host and log in as the
  returned user, with the lease's own key and certificate,** using only the caller's OpenSSH client
  configuration ([lease-api.md](lease-api.md#the-credential)). A client that reads that
  configuration and nothing else, such as the Claude desktop app, MUST reach it too.
- **The way to reach the host MUST come from the driver that placed the lease (D9).** Different
  drivers bring different paths: a tunnel through a cloud's management channel, a direct route, a
  bastion. The CLI MUST NOT contain any of them.
- **The way to reach the host MAY start the host.** A first connection after a quiet spell MAY take
  minutes, and a caller allows for it ([lease-api.md](lease-api.md#states)). Place MUST NOT wait
  for a host to start or come up ([Ordering and concurrency](#ordering-and-concurrency)). A
  driver that has to start or create compute SHOULD start it and answer `pending`.
- **The way to reach the host MUST work from a process outside the caller's shell,** which has only
  the OpenSSH client configuration, and MUST NOT depend on the caller's current folder or on
  variables set in an interactive session.
- **The way to reach the host SHOULD be given the alias's own name,** written out literally, so
  that anything the transport does for the connection that is per lease rides the lease's
  credential and not the operator's own (D9).
- **A transport that is a command, which ssh runs in place of a TCP connection, MUST keep the
  SSH connection's stream clean:** nothing but the tunnel writes to its standard output, and its
  messages go to standard error. Today's is [operator.md](operator.md#the-proxycommand)'s.
- **What the transport prints while a lease connects MUST NOT name the backend**
  ([D1](decisions.md#d1-clients-never-know-the-backend), which holds at connect time too; card
  #0087). Its standard error reaches the caller's `ssh`, and so the caller.
  - **On success** it MUST NOT print an instance or host ID, a region, a machine type, a cloud
    state's name or a cloud tool's text. It MAY print a progress line, in agentspace's own words,
    saying that the lease's host is starting or ready.
  - **On failure** it prints agentspace's own message, which MAY name the lease and what the caller
    can do, and never the backend.
  - **The backend's own detail MAY be printed only when the caller asks for it,** through a
    diagnostic setting that [operator.md](operator.md) names, for diagnosis.
  - Note on where this came from: today's transport does not meet this. The operator's `up` prints
    the instance's ID and EC2's states, the Session Manager's and the patch check's messages, the
    AWS sign-in message and the AWS CLI's own error text ([operator.md](operator.md#messages)).
    Card #0087 carries it, met by v0.06 (#0055). It is not behavior to copy.

**The transport override** is the means by which a check, or a worktree, supplies a transport
instead of the driver's own. When the CLI hands a driver a non-empty transport override at place,
the driver MUST use it in the alias in place of its own, and MUST NOT look for or need what its
own transport needs, such as its program. A driver MUST refuse an override that holds a line
break. How the text is written into the alias, among it how a percent sign is escaped, is
[state.md](state.md#the-alias-file)'s ([Q6](#open-questions), closed). The override is not needed
to create a lease without the default transport's cache: place never reads that cache
([How it is reached](#how-it-is-reached)).

**What is not the driver's:** the alias's other settings, which are the same for every driver
today, among them the lease's key and certificate files, the board's forwards (D12, D30) and the
keep-alive settings. They are [state.md](state.md#a-leases-credential)'s, and
[lease-api.md](lease-api.md#the-credential) says what a caller may rely on. Whether the host key
check belongs to the driver is [Q7](#open-questions)'s.

## The EC2 driver

**The EC2 driver places a lease on the host it names** (D259 H1). A project MAY have
several hosts on a platform. A name identifies one host in the project, on one platform for
life. Leases of different projects never share a host. Before v1.23 a project could have
one host per platform (D91), before v0.12 one host (D25, D43), and before v0.07 all
projects shared a single host. It is the only part meant to know the backend, and what
it names stays in the files state.md owns and in the operator's messages, never in the CLI's
output. Today the shared credential and alias steps also hold its user, transport and host-key
settings ([Q5](#open-questions), [Q7](#open-questions)).

**What the marks below mean.** Where D43 to D55 and card #0143 left a fact open, the dev lead of
v0.07-T01 pinned it, or this page's writer chose it, so that the four specs written in that turn
agree (D55):
- **"Architect, 2026-11-20, for v0.07-T01"** marks such a fact as the architect ruled on it. It
  binds as written.
- **"Architect, 2026-11-21, for v0.08-T01"** marks a fact that D56 to D63 leave open, chosen by
  this page's writer in v0.08-T01 so that the specs of that turn agree, which the architect has
  ruled on. It binds as written. The release's order, its walks in every release, its match rules,
  its best-effort bound and the file `release.log` are such facts. **"Architect, 2026-11-21, for
  v0.08-T01, S03 marks"** marks the same, ruled in a later batch: the destination grammar, the tree
  rules and the count of [Ending a lease's connections](#ending-a-leases-connections).
  **"Architect, 2026-11-21, for v0.08-T01, pin P23"** marks the same, ruled on the review of
  v0.08-T01's driver changes: the release's two steps and the release step's own check of the
  owner mark, the reason for the release's order, its second walk with its own 10 seconds and how
  both walks are counted in one line, what a spared ancestor's tree keeps, that removals which are
  not a release end nothing and log nothing, and that every driver logs to the CLI's
  `release.log`. **"Architect, 2026-11-21, for v0.08-T01, pin P26"** marks the same, ruled on the
  review of those specs: a spared or unendable client is counted once in a release, the two forms
  of `release.log`'s line, and a conformance case for the second walk that assumes nothing about
  timing. Each binds as written.
- **"Architect, 2026-11-23, for v0.09-T01, pin Pn"** marks a fact that D64 to D71 and card #0197
  left open, pinned by the dev lead of v0.09-T01 or chosen by this page's writer so that the specs
  of that turn agree, which the architect has ruled on. It binds as written. Pins P1, P2, P3, P11,
  P15, P18, P20, P26 and P34 are also named in change notes in D66, D67 and D68, and D66's note on
  pins P2 and P3 records pin P2c's fact.
- **"Architect's to confirm"** is the convention for a fact chosen by this page's writer on which
  the architect has not yet ruled. Such a fact binds as written once the architect rules on it,
  and the ruling's citation then replaces the mark. **No fact on this page carries the mark**:
  every fact chosen in v0.09-T01 was ruled on, and carries the citation above, and v0.12-T01's
  pinned facts carry the citation below.
- **"Architect, 2026-11-26, for v0.12-T01, pin Pn"** marks a fact that D91 to D101 left open,
  pinned by the dev lead of v0.12-T01 so that the specs of that turn agree, which the architect has
  ruled on. It binds as written.
- **Every fact chosen in v0.08-T01 carries one of the citations above**, so no fact before v0.09
  waits on a ruling.

### What it supports

**From v0.12, three platforms, each with one profile, and the four sizes on each (D5, D65, D91,
D93, D94, D97, D98); from v1.0, a fifth size, `xs`, on the two Linux platforms alone (D131); from
v1.13, a sixth, `2xl`, on all three (D193); from v1.15, a seventh, `4xl`, on all three (D206 G4d).** **From v1.15 a lease MAY also ask for a GPU, `l4` or
`l40s`, on `windows/amd64` alone** (D206 G3, G4), **and the smallest Windows host is set**: from v1.20 it has 8 vCPUs and 32 GiB, and
one with a GPU 16 vCPUs and 64 GiB, so that platform takes `l`, `xl`, `2xl` and `4xl` alone, and `l` never with a GPU (D249 W1,
W2). From v1.15 until then every Windows host had at least 64 GiB (D206 G4b). **From v1.15 a lease MAY ask there for a class
too, `c`, `m` or `r`, `c` at `2xl` and `4xl` alone** (D206 G4c, G4f). One Windows host has run as a C
type, once ([below](#sizes-and-instance-types)), and one `linux/arm64` host at the `4xl` type, once; no Windows host has run as an R type or at `4xl` (2026-12-26).
Until v0.12 the driver supported `linux/arm64` and `agent-linux` alone.

| Platform | Its profile, with no version | Sizes ([Sizes and instance types](#sizes-and-instance-types)) | Its login user |
|---|---|---|---|
| `linux/arm64` | `agent-linux` | `xs`, `s`, `m`, `l`, `xl`, `2xl` and `4xl` | `ubuntu` |
| `linux/amd64` | `agent-linux` | `xs`, `s`, `m`, `l`, `xl`, `2xl` and `4xl` | `ubuntu` |
| `windows/amd64` | `agent-windows` | `l`, `xl`, `2xl` and `4xl` | `agent` |

**Anything else is `unsatisfiable`, with a reason for each value the driver cannot meet, each code
once, in lease-api.md's order: the platform, then the profile, then the size**
([lease-api.md, Fields](lease-api.md#fields); D5; architect, 2026-11-26, for v0.12-T01, pin P26):
- **Matching is exact on the normalized values** (architect, 2026-11-26, for v0.12-T01, pin
  P21). A platform with a variant, such as `linux/amd64/v3`, is not `linux/amd64`, and
  `windows/arm64` stays unsupported (D98): each is `unsupported_platform`. Any profile with a
  version, `agent-linux@1` among them, and any size but the seven, `xxl` and `3xl` among them, are unsupported
  on every platform, and every size under `l` is unsupported on `windows/amd64` (D131, D249 W1). An unsupported request
  makes no host, and so has no host name ([Where it places a lease](#where-it-places-a-lease)).
- **On a supported platform, a profile that is not that platform's own, with no version, is
  `unsupported_profile`, whichever profile it is** (D93; architect, 2026-11-26, for v0.12-T01, pin
  P2): so `agent-linux` on `windows/amd64` and `agent-windows` on `linux/arm64` or `linux/amd64`
  are each `unsupported_profile`, since no host can serve either.
- **On a platform that is not supported, its default profile stays `agent-linux`, and its profile
  is `unsupported_profile` beside `unsupported_platform` only when no supported platform supports
  that profile** (architect, 2026-11-26, for v0.12-T01, pin P2). A lease naming no profile reaches
  the driver with `agent-linux` (the request's Profile, [Place a lease](#place-a-lease)). So
  `windows/arm64` with no profile, with `agent-linux` or with `agent-windows` lists
  `unsupported_platform` alone, as v2 answered `windows/amd64` before v0.12, and `agent-linux@1` on
  `windows/arm64` lists `unsupported_platform` then `unsupported_profile`.
- **The size is judged whatever the profile, by the platform's column of
  [Sizes and instance types](#sizes-and-instance-types)**: an unsupported size adds
  `unsupported_size`, and a supported one adds nothing (D5; architect, 2026-11-23, for v0.09-T01,
  pin P9; D131). Until v0.09 the one supported size was `m` (D5); from v0.09 the four are (D65; the size of
  a lease that names none is [lease-api.md, Size](lease-api.md#size)'s); from v1.0 `xs` is too, on the
  platforms whose column has a type for it (D131), and from v1.13 `2xl` is, on all three (D193). From
  v1.15 `4xl` is too, on all three (D206 G4d), and from v1.20 `windows/amd64` takes `l`, `xl`, `2xl` and `4xl` alone
  (D249 W1).
  - **On a supported platform, a size MUST be `unsupported_size` when its platform's column has no
    type for it**, so a size under `l` on `windows/amd64` is, whatever its profile, and a size outside
    `SIZES` is on every platform (D131, D249 W1; architect, 2026-12-01, for v1.0-T03, ruling R3).
  - **On a platform that is not supported, a size MUST be `unsupported_size` only when no
    supported platform's column has a type for it** (D131), as a profile is judged there (pin P2
    above). So `windows/arm64` with size `l` or `xs` lists `unsupported_platform` alone, and with
    size `xxl` lists `unsupported_platform` then `unsupported_size`.
- **From v1.15, a request that asks for a GPU is judged by two rules of its own**, in place of the
  platform's and the size's above, with the profile's unchanged (D206 G3; #0544):
  - **Any platform but `windows/amd64` MUST be `unsupported_platform`**, both Linux platforms among them.
  - **Any size but `xl`, `2xl` and `4xl`, the sizes the GPU table has a type for ([Sizes and instance
    types](#sizes-and-instance-types)), MUST be `unsupported_size`, whatever the platform** (D206 G4b), so
    `linux/arm64` with size `s` lists `unsupported_platform` then `unsupported_size`.
  - **A request that asks for no GPU, on any platform but `windows/amd64`, MUST get the reasons and the
    messages it got before v1.15**, to the byte. On `windows/amd64` only the size's are new (D206 G4b).
- **From v1.15, a request that asks for a class is judged by two rules of its own too**, the profile's
  unchanged (D206 G4c; #0574):
  - **Any platform but `windows/amd64` MUST be `unsupported_platform`**, for every class.
  - **For class `c` or `r`, any size the class table has no type for ([Sizes and instance
    types](#sizes-and-instance-types)) MUST be `unsupported_size`, whatever the platform**, so `linux/arm64`
    with size `s` lists both. For class `m` the size is judged as for a request that asks for no class.

**From v1.16 a request MAY ask for memory** (D217 M2, M3; #0608). It is `unsupported_memory` when it asks for more than its
size can have, and is served otherwise ([Sizes and instance types](#sizes-and-instance-types)):
- **The most a size can have is its R type's memory**, 16 GiB at `xs` and `s`, then 32, 64, 128, 256 and 512, and with a GPU
  its GPU type's own. On a platform that is not supported it is judged as on one that is, as a size is, and with a GPU the
  GPU table decides whatever the platform.
- **At a size the platform does not take**, `unsupported_memory` stands beside `unsupported_size` only when no size there
  has the memory.
- **It MUST NOT be answered with more vCPUs than the size has.** The message names a size that has the memory instead.

It MUST emit one of these byte for byte, where `<n>` is the GiB asked, `<most>` what the size has at most, `<enough>` the
smallest size that has `<n>`, and `<max>` and `<largest>` the most memory any size has and that size: a larger size has it,
none has, and the platform takes no such size:

```
Memory of <n> GiB is more than size '<size>' has, which is <most> GiB at most. The smallest size that has it is <enough>: ask for that size, or for less memory.
Memory of <n> GiB is more than size '<size>' has, which is <most> GiB at most. No size has it: the most is <max> GiB, at size <largest>.
Memory of <n> GiB is more than any size has: the most is <max> GiB, at size <largest>.
```

With a GPU they are:

```
Memory of <n> GiB is more than size '<size>' has with GPU '<gpu>', which is <most> GiB at most. The smallest size with that GPU that has it is <enough>: ask for that size, or for less memory.
Memory of <n> GiB is more than size '<size>' has with GPU '<gpu>', which is <most> GiB at most. No size with that GPU has it: the most is <max> GiB, at size <largest>.
Memory of <n> GiB is more than any size has with GPU '<gpu>': the most is <max> GiB, at size <largest>.
```

**Every other reason that applies MUST be listed with it**, in the order `unsupported_platform`, `unsupported_profile`,
`unsupported_size`, `unsupported_memory`, `unsupported_fast_scratch`. **A plan that no size holds is still `plan_too_large` alone**, which `create`
answers without asking a driver ([Place a lease](#place-a-lease)). Its record keeps `memory_gib` and `disks`.

**A supported platform left out by the build measurements MUST answer a fast scratch request with
`unsupported_fast_scratch`** (D258 P6). The message lists the platforms that have a twin. An unknown platform
gets the ordinary platform reason. A plan too large for any size keeps its one reason in either case.

**From v1.24, a disk MAY be made from a copy** (D261 G9, #0733). Before placement, the driver MUST read the copies in the
target region for every `from` in the request, alongside the project's disks and outside the locks. A copy MUST belong to the
project, be complete and be of the same operating system. The two Linux platforms MAY use each other's copies. A size left out
becomes the copy's GiB. The CLI MUST refuse a smaller size or an occupied name before recording a lease.

The run MUST check the source again before making a volume. A retry MAY finish a volume created for that same restore only.
The guest MUST NOT format a volume made from a copy, even on a later run. It mounts the existing file system and grows it to
the requested size. On Windows the system assigns new disk and partition identities when it brings a colliding copy online.

**From v1.16 a request MAY ask for disks too** (#0609; D217 K1 to K4, D219). Place never answers `unsupported_disk`: how
many disks the host has is not known without a call to AWS, which place makes none of. **The run that sets the disks up
answers it**, for a lease whose disks, with those the host has and those of the leases before it, come to more than the
four a host can have ([place_pending](#place_pending)), so such a lease is `pending` first. The message is this, byte for
byte, `<name>` being the disk that is not there yet, and `<a>` to `<d>` the host's own, by name, or by letter where one
has a letter:

```
Disk '<name>' cannot be added: a host can have four disks, and the project's host already has <a>, <b>, <c> and <d>. Ask for one of those by its name.
```

With several that are not there, it begins `Disks '<name>' and '<name>' cannot be added:`, each in the order of `disks`.

**The login user is the platform's** (D95; architect, 2026-11-26, for v0.12-T01, pin P19): the
driver writes `ubuntu` on both Linux platforms, as before v0.12, and `agent`, the Windows host's one
local user, on `windows/amd64`. The driver MUST use the lease's platform's user in all three places
that name it: the certificate's principal, the returned user and the alias's login user
([How it places a lease](#how-it-places-a-lease), steps 4 and 6). The lease state file's pattern
for `ssh.user` already admits both, and is unchanged
([state.md, The lease state file](state.md#the-lease-state-file), which owns it).

**The reasons' messages are lease-api.md's** ([lease-api.md, Fields](lease-api.md#fields)), and the
EC2 driver MUST emit these three byte for byte (D65, D71, D93, D131; architect, 2026-11-23, for
v0.09-T01, pin P8, and architect, 2026-12-01, for v1.0-T03, ruling R3, for the size's; architect,
2026-11-26, for v0.12-T01, pin P2, for the platform's and the profile's), as it does D66's
`no_capacity` message ([On a `ready` host](#on-a-ready-host)) and, from v0.12, the `no_capacity`
message of a project
whose entry on the project list does not approve the lease's platform
([Where it places a lease](#where-it-places-a-lease)):

```
Platform '<platform>' is not supported; agentspace supports linux/arm64, linux/amd64 and windows/amd64.
Profile '<profile>' is not supported on platform '<platform>'; agentspace supports agent-linux on linux/arm64 and linux/amd64, and agent-windows on windows/amd64, each with no version only.
Size '<size>' is not supported; v0 supports sizes s, m, l, xl, 2xl and 4xl, and xs on linux/arm64 and linux/amd64.
```

**From v1.15, on `windows/amd64`, for a request that asks for no GPU, it MUST emit this one byte for byte
in place of the size's** (D206 G4b), for a size under `l` and for one outside `SIZES` alike. The memory and the sizes in it
are the map's, below, so from v1.20 they are these (D249 W1):

```
Size '<size>' is not supported on windows/amd64, where every host has at least 32 GiB of memory; it takes sizes l, xl, 2xl and 4xl. Ask for one with --size l, or a larger size.
```

**From v1.15, for a request that asks for a GPU, it MUST emit these two byte for byte in place of the
platform's and the size's** (D206 G3), where `<gpu>` is the model asked for, `l4` or `l40s`:

```
Platform '<platform>' has no GPU '<gpu>'; a GPU lease is for windows/amd64 alone. Ask for one with --platform windows/amd64.
Size '<size>' has no GPU '<gpu>'; a GPU lease takes sizes xl, 2xl and 4xl. Ask for one with --size xl, or a larger size.
```

**From v1.15, for a request that asks for a class, it MUST emit the first of these byte for byte in place of
the platform's, and in place of the size's the second for class `c` and the third for class `r`** (D206 G4c, G4f), where `<class>` is the class
asked for:

```
Platform '<platform>' has no class '<class>'; a class is for windows/amd64 alone. Ask for one with --platform windows/amd64, or leave --class out.
Size '<size>' has no class '<class>' on windows/amd64, where every host has at least 32 GiB of memory; class c takes sizes 2xl and 4xl. Ask for one with --size 2xl, or for --class m.
Size '<size>' has no class '<class>' on windows/amd64, where every host has at least 32 GiB of memory; class r takes sizes l, xl, 2xl and 4xl. Ask for one with --size l, or a larger size.
```

`<platform>`, `<profile>` and `<size>` are the request's normalized values, quoted as lease-api.md
says, so `--size XXL` gives
`Size 'xxl' is not supported; v0 supports sizes s, m, l, xl, 2xl and 4xl, and xs on linux/arm64 and linux/amd64.`,
on every platform but `windows/amd64`: **the size's message has one form for every `unsupported_size`
there** of a request that asks for no GPU (D131; architect, 2026-12-01, for v1.0-T03, ruling R3; D206
G3), and one form of its own on `windows/amd64`. The sizes that a message names MUST be the ones the map
has a type for. The profile's
message names the request's platform whether or not it is supported. **The size's message keeps
v0's opening, `v0 supports`,** as it did in v0.12 (architect, 2026-11-26, for v0.12-T01, pin P2),
and from v1.0 names `xs` and the platforms that take it, from v1.13 `2xl` (D193), and from v1.15 `4xl` (D206 G4d), in place of v1.13's `...; v0 supports sizes s, m, l, xl
and 2xl, and xs on linux/arm64 and linux/amd64.` That had replaced
v1.0's `Size '<size>' is not supported; v0 supports sizes s, m, l and xl, and xs on linux/arm64 and linux/amd64.` in v1.13,
which had replaced v0.09's
`Size '<size>' is not supported; v0 supports sizes s, m, l and xl.` in v1.0, which had replaced
v0.08's `Size '<size>' is not supported; v0 supports size m only.` in v0.09. **The platform's and
the profile's replace v0's**, `Platform
'<platform>' is not supported; v0 supports linux/arm64 only.` and `Profile '<profile>' is not
supported; v0 supports agent-linux with no version only.`: a message is not a new contract version,
and no caller parses one (D93).

**Until v0.07 the driver never answered `no_capacity` or `pending`**; from v0.07 it answers each
for a supported request, by its project's host, from v0.09 by that host's size too, and from v0.12
by its project's host on the lease's platform
([Where it places a lease](#where-it-places-a-lease)).

### Sizes and instance types

**Fast scratch changes only the family** (v1.22, D257 F3 to F6). After the ordinary choice of size,
memory, class and GPU, a run with any counted lease asking for fast scratch MUST take the corresponding
NVMe type with the same suffix, vCPUs and GiB. On `linux/arm64` the twins of `c9g`, `m9g` and `r9g` are
`c9gd`, `m9gd` and `r9gd`. On both `amd64` platforms the twins of `c8a`, `m8a` and `r8a` are `c8id`,
`m8id` and `r8id`. The GPU families `g6` and `g6e` already have local NVMe. The platform's ordinary
size limits still apply. With no such request the next resize MUST take the ordinary type.

A twin meets every lease its ordinary type meets. Only a host with local NVMe can meet a lease that asks
for fast scratch. On a held host without it, the driver MUST answer `no_capacity` when row 5 applies.
A missing GPU takes precedence. Even on a held twin the lease MUST wait for its disk check (row 8).

**The map from a size to an instance type is the EC2 driver's alone** (D67). lease-api.md names a
size by its vCPUs and memory and never by a type ([lease-api.md, Size](lease-api.md#size); D1), and
the operator takes a type and knows no size ([operator.md, deploy](operator.md#deploy)). **The map is
three tables: a column per platform, and from v1.15 the GPU types** (D206 G4) **and the class types** (D206
G4c). The seven
sizes, smallest first, and each one's type on each platform for a lease that asks for no GPU and no class, **a
column per platform from v0.12**
(D65, D94), **`xs` from v1.0** (D131), **`2xl` from v1.13** (D193) **and `4xl` from v1.15** (D206 G4d). **From v1.16 both Linux columns are C types** (D217
M1), and the memory a lease asks for picks among the types with more, below:

| Size | `linux/arm64` | `linux/amd64` | `windows/amd64` |
|---|---|---|---|
| `xs` | `c9g.large` | `c8a.large` | None: `unsupported_size` |
| `s` | `c9g.large` | `c8a.large` | None: `unsupported_size` |
| `m` | `c9g.xlarge` | `c8a.xlarge` | None: `unsupported_size` |
| `l` | `c9g.2xlarge` | `c8a.2xlarge` | `m8a.2xlarge` |
| `xl` | `c9g.4xlarge` | `c8a.4xlarge` | `m8a.4xlarge` |
| `2xl` | `c9g.8xlarge` | `c8a.8xlarge` | `c8a.8xlarge` |
| `4xl` | `c9g.16xlarge` | `c8a.16xlarge` | `c8a.16xlarge` |

**From `s` up, each Linux size had an M type until v1.16**, `m9g` on `linux/arm64` and `m8a` on `linux/amd64` (D65, D94), with
twice the memory. `xs` and `s` are now one machine, and both names stay (D217 M1). An AMD vCPU of these types is a whole
core, as a Graviton vCPU is (D94). **No C type but `c9g.large` and `c8a.large` has served a Linux lease (2026-12-27)**, so how
one does at real work is not measured.

**The types with more memory, from v1.16** (D217 M2), are the M and the R type of each size's vCPUs, with 4 and 8 GiB for
each, on both Linux platforms. `create --memory` picks one, and so does a plan's lease:

| Size | `linux/arm64` | `linux/amd64` | GiB of the C, the M and the R type |
|---|---|---|---|
| `xs` and `s` | `m9g.large`, `r9g.large` | `m8a.large`, `r8a.large` | 4, 8, 16 |
| `m` | `m9g.xlarge`, `r9g.xlarge` | `m8a.xlarge`, `r8a.xlarge` | 8, 16, 32 |
| `l` | `m9g.2xlarge`, `r9g.2xlarge` | `m8a.2xlarge`, `r8a.2xlarge` | 16, 32, 64 |
| `xl` | `m9g.4xlarge`, `r9g.4xlarge` | `m8a.4xlarge`, `r8a.4xlarge` | 32, 64, 128 |
| `2xl` | `m9g.8xlarge`, `r9g.8xlarge` | `m8a.8xlarge`, `r8a.8xlarge` | 64, 128, 256 |
| `4xl` | `m9g.16xlarge`, `r9g.16xlarge` | `m8a.16xlarge`, `r8a.16xlarge` | 128, 256, 512 |

- **A lease that asks for memory MUST get the first of the C, M and R types with its size's vCPUs that has at least
  what it asks, on every platform**, and never one with more vCPUs (D217 M3). A figure at or under the size's own is met by
  the size's own type. On `windows/amd64` they are the class table's, below, and no type there has under 32 GiB.
- **With a GPU the memory is the GPU type's own**: it has what is asked, or the lease is `unsupported_memory`.
- **More than the size's R type has, or its GPU type, is `unsupported_memory`** ([What it supports](#what-it-supports)).
- **Read from EC2 on 2026-12-27, by the keeper:** `describe-instance-types` gives each of the 36 types, `large` to `16xlarge`
  of the six families, the vCPUs and memory these tables give. Zones a, b and c of us-east-2 and a to d of us-east-1 offer
  all 36. **us-east-1f offers the 18 `amd64` ones and no `c9g`, `m9g` or `r9g`**, so no `linux/arm64` host goes there.
- **A Linux host made before v1.16 is of an M type, which the map still holds.** So its live leases are met as before, and
  so is a new one beside them. With no live lease on it, the next run gives it the type that is asked, which for a lease with
  no `--memory` has half the memory (D217 M6).

**A size's floor is a minimum of vCPUs and of memory, and the memory is the platform's** (D206 G4f). On
`windows/amd64` it is 32 GiB at `l` (D249 W1), 64 at `xl` and at `2xl` and 128 at `4xl`; on both Linux platforms it is 2 GiB for each vCPU
from v1.16 (D217 M1), so 64 at `2xl` and 128 at `4xl` too ([lease-api.md, Size](lease-api.md#size)). So the cheapest type
that meets `2xl` or `4xl` on `windows/amd64` is a C type, and a lease there that needs more memory asks for it with
`--memory`, or for a class. Until #0594 those two were
`m8a.8xlarge` and `m8a.16xlarge`, now class `m`'s.

**One host has run at a `4xl` type, once (2026-12-26):** a person's `deploy -InstanceType` took a `linux/arm64`
host from `m9g.xlarge` to `m9g.16xlarge` in 2 minutes 20 seconds, its full sync included, and back. It read 64
vCPUs and 247.3 GiB as the kernel's own total (`MemTotal`), with no failed unit. **What that does not show:** a
lease at `4xl`, `linux/amd64` or `windows/amd64` at 64 vCPUs, a new host made at the type, or real work on it, so how
fast one is is not measured. **No size is
larger**, on Linux either: Windows puts at most 64 logical processors in one group, and some programs use one
group alone (D206 G4d).

**`windows/amd64` has a type for `l`, `xl`, `2xl` and `4xl` alone, from v1.20** (D249 W1): **a type there MUST have
at least 8 vCPUs and 32 GiB of memory, and one with a GPU at least 16 vCPUs and 64 GiB** (D249 W2), in its column, in the
class table and in the GPU table, and a size with no such type MUST have none. **The 32 is written once, in `sizes.rs`,
`WINDOWS_LEAST_GIB`**, and `l`'s types, its floor and every message that names it follow from it. From v1.15 until v1.20
a type there had at least 16 vCPUs and 64 GiB, with a GPU or without (D206 E1, G4b), and until v1.15 the column had a type for
`s`, `m` and `l` too, and none for `xs` (D131).

**The GPU table, from v1.15** (D206 G4), is each model's type for each size on `windows/amd64`. No
other platform has a GPU type:

| Size | `l4` | `l40s` |
|---|---|---|
| `xs`, `s`, `m` and `l` | None: `unsupported_size` | None: `unsupported_size` |
| `xl` | `g6.4xlarge` | `g6e.4xlarge` |
| `2xl` | `g6.8xlarge` | `g6e.8xlarge` |
| `4xl` | `g6.16xlarge` | `g6e.16xlarge` |

`g6e.2xlarge` has 64 GiB too, and is left out: a `g6` or `g6e` vCPU is half a core, so it has 4 cores (D249 W2).

**The GPU table MUST NOT become a column** (D206 G4): a platform's families are read from its column
([operator.md, `-InstanceType`](operator.md#command-line)), so `g6`, `g6e` and the C, M and R names
made from them are families of no plain host, and no lease sets a GPU type unless one that asks for a GPU waits. **A GPU type
recorded for a Linux host is a type the map does not hold.**

**The class table, from v1.15** (D206 G4c, G4f), is each class's type for each size on `windows/amd64`. No other
platform has a class type:

| Size | `c` | `m` | `r` |
|---|---|---|---|
| `xs`, `s` and `m` | None: `unsupported_size` | None: `unsupported_size` | None: `unsupported_size` |
| `l` | None: `unsupported_size` | `m8a.2xlarge` | `r8a.2xlarge` |
| `xl` | None: `unsupported_size` | `m8a.4xlarge` | `r8a.4xlarge` |
| `2xl` | `c8a.8xlarge` | `m8a.8xlarge` | `r8a.8xlarge` |
| `4xl` | `c8a.16xlarge` | `m8a.16xlarge` | `r8a.16xlarge` |

- **Four of the ten are the column's own types too**: class `m`'s at `l` and `xl`, and class `c`'s at `2xl` and `4xl`. So a
  lease of class `c` is met as one with no class is, and one of class `m` at `2xl` or `4xl` is not (D206 G4f).
- **Each type has at least its size's vCPUs and memory**, with 2 GiB for each vCPU in class `c`, 4 in `m` and 8 in `r`,
  so class `c` has none at `l` or `xl`, where a C type has less memory than the size asks. A lease of a class asks for its own
  type's memory.
- **The class table MUST NOT become a column**, for the reasons the GPU table is none. Its types are in
  `types_on`, so a person's `deploy -InstanceType` takes them on `windows/amd64`. **From v1.16 a lease that asks for memory
  there gets one of them too**, by D217 M2.
- **One Windows host has run as a C type, once, for about 12 minutes, and none as an R type (2026-12-26).** A
  person's `deploy -InstanceType` took a host from `m8a.4xlarge` to `c8a.8xlarge` in 3 minutes 50 seconds, its full
  sync included, and back. It read 32 vCPUs and 64 GiB, 62.8 GiB of it for programs, and its sshd, disk and
  devices read as before. **What that does not show:** a lease of class `c`, or of `2xl` with no class, which takes the
  same type; a host made as a C type at its first boot; how fast one is; or whether 64 GiB is enough for 32 vCPUs of
  real work.

**Each mapped type's vCPUs and memory** (D65, D94, D131, D193, D206):

| Type | vCPUs | Memory | Is the type of |
|---|---|---|---|
| `c9g.large` | 2 | 4 GiB | `xs` and `s` on `linux/arm64` |
| `c9g.xlarge` | 4 | 8 GiB | `m` on `linux/arm64` |
| `c9g.2xlarge` | 8 | 16 GiB | `l` on `linux/arm64` |
| `c9g.4xlarge` | 16 | 32 GiB | `xl` on `linux/arm64` |
| `c9g.8xlarge` | 32 | 64 GiB | `2xl` on `linux/arm64` |
| `c9g.16xlarge` | 64 | 128 GiB | `4xl` on `linux/arm64` |
| `m9g.large` to `m9g.16xlarge` | As the C type | Twice the C type's | The same sizes on `linux/arm64`, with more memory asked |
| `r9g.large` to `r9g.16xlarge` | As the C type | Four times the C type's | The same sizes on `linux/arm64`, with more memory asked than the M type has |
| `c8a.large` | 2 | 4 GiB | `xs` and `s` on `linux/amd64` |
| `c8a.xlarge` | 4 | 8 GiB | `m` on `linux/amd64` |
| `c8a.2xlarge` | 8 | 16 GiB | `l` on `linux/amd64` |
| `c8a.4xlarge` | 16 | 32 GiB | `xl` on `linux/amd64` |
| `c8a.8xlarge` | 32 | 64 GiB | `2xl` on `linux/amd64`, and on `windows/amd64` with no class or class `c` |
| `c8a.16xlarge` | 64 | 128 GiB | `4xl` on `linux/amd64`, and on `windows/amd64` with no class or class `c` |
| `m8a.large` and `m8a.xlarge` | 2 and 4 | 8 and 16 GiB | `s` and `m` on `linux/amd64`, with more memory asked |
| `m8a.2xlarge` | 8 | 32 GiB | `l` on `linux/amd64` with more memory asked, and on `windows/amd64` with no class or class `m` |
| `m8a.4xlarge` | 16 | 64 GiB | `xl` on `linux/amd64` with more memory asked, and on `windows/amd64` with no class or class `m` |
| `m8a.8xlarge` | 32 | 128 GiB | `2xl` with more memory asked on `linux/amd64` and `windows/amd64`, and with class `m` there |
| `m8a.16xlarge` | 64 | 256 GiB | `4xl` with more memory asked on `linux/amd64` and `windows/amd64`, and with class `m` there |
| `r8a.large` and `r8a.xlarge` | 2 and 4 | 16 and 32 GiB | `s` and `m` on `linux/amd64`, with more memory asked than the M type has |
| `r8a.2xlarge` | 8 | 64 GiB | `l` with more memory asked on `linux/amd64` and `windows/amd64`, and with class `r` there |
| `r8a.4xlarge` | 16 | 128 GiB | `xl` with more memory asked on `linux/amd64` and `windows/amd64`, and with class `r` there |
| `r8a.8xlarge` | 32 | 256 GiB | `2xl` with more memory asked on `linux/amd64` and `windows/amd64`, and with class `r` there |
| `r8a.16xlarge` | 64 | 512 GiB | `4xl` with more memory asked on `linux/amd64` and `windows/amd64`, and with class `r` there |
| `g6.4xlarge` | 16 | 64 GiB | `xl` with `l4` on `windows/amd64` |
| `g6.8xlarge` | 32 | 128 GiB | `2xl` with `l4` on `windows/amd64` |
| `g6.16xlarge` | 64 | 256 GiB | `4xl` with `l4` on `windows/amd64` |
| `g6e.4xlarge` | 16 | 128 GiB | `xl` with `l40s` on `windows/amd64` |
| `g6e.8xlarge` | 32 | 256 GiB | `2xl` with `l40s` on `windows/amd64` |
| `g6e.16xlarge` | 64 | 512 GiB | `4xl` with `l40s` on `windows/amd64` |

- **Every type in the map MUST meet both floors of its size on its platform** ([lease-api.md,
  Size](lease-api.md#size)): at least its vCPUs and at least its memory. A type's memory in this table is its own, and
  is what a lease is judged by.
- **Every type in a column MUST be the cheapest type that meets both floors among the latest
  generation of C, M and R class for its platform's architecture**, at on-demand prices in the
  stacks' region (D131, option (a); AGENTS.md, "Sizing a host before it runs agents"): on
  `arm64` Graviton's 9th (`c9g`, `m9g`, `r9g`), on `amd64` AMD's 8th (`c8a`, `m8a`, `r8a`), the
  latest in that region by the keeper's read of 2026-12-01. From v1.16 that is C class at every size on both Linux
  platforms, whose floors are a C type's (D217 M1), and on `windows/amd64` it is M class at `l` and `xl` and C class at `2xl` and
  `4xl` (D206 G4f). The prices they are held to are in the table of `sizes.rs`'s tests, which marks each one that was read
  and each one derived from its family's, each step up a family being twice the price. **No `16xlarge` price has been
  read** (D206 G4d). A type with more memory is picked by what it has, never by its price.
- **A GPU type is of neither rule's families**, `g6` and `g6e` being the ones that have the model
  asked for (D206 G4; AGENTS.md, "Sizing a host before it runs agents"). It MUST meet both floors of
  its size as every type does.
- **A type in a column MUST NOT be T class** (AGENTS.md: "T class MUST NOT be used"), and MUST
  NOT be of an older generation or of a family other than those named above for its
  architecture: no Intel type, such as `m8i.large`, and no Graviton type on `amd64`.
- **A measured turn or a new price MAY change a column** without changing any output (D67, D94),
  by a decision that cites the measurement or the read.

**Each step up doubles the vCPUs and the memory, in every column, but for two steps**: `xs` to `s` keeps both
(D217 M1), and on `windows/amd64` `xl` to `2xl` doubles the vCPUs and keeps the 64 GiB
(D206 G4f). So a type later in a column is at least as large as an
earlier one in both. "Meets" below was a comparison of places within a column until v1.15, when
the class types made it one of vCPUs and memory (D206 G4c). **"Smaller" MUST go by vCPUs, never by a place**, since `xs`
and `s` are one type on Linux.
The sizes and their floors are the contract's, the vCPUs the same on every platform and the memory the platform's
([lease-api.md, Size](lease-api.md#size)); a column is the driver's alone, and a platform's column
MAY have no type for a size, which that platform then does not support
([What it supports](#what-it-supports)): `windows/amd64`'s has none under `l` (D249 W1). So it has no
place for them, and `l` is its smallest.

**A host's column is its record's platform**, the `platform` member of its record in the host
registry, and a record without one is `linux/arm64`'s (D91, D101;
[state.md, The host registry](state.md#the-host-registry), which owns the member). **A type is
judged only against its host's own column**: a type that another column holds, such as
`m9g.xlarge` recorded for a `linux/amd64` host, is a type the map does not hold for that host, and
meets no size (from v1.15 a `windows/amd64` host is also judged against the GPU table and the class table), as `m9g.24xlarge` meets none on `linux/arm64` (D67; architect, 2026-11-26, for
v0.12-T01, pin P28: `meets` reads only the host platform's column). Only a hand edit, of
`hosts.json` or by a person's `deploy`, or on `windows/amd64` a build from before D206 G4b, can record one; a run then records the type its host has,
as for a record with no type ([On a `ready` host](#on-a-ready-host), row 2).

**A Windows host made before D206 G4b MAY be of a type the map no longer holds for it**: `m8a.large`,
`m8a.xlarge`, `g6.xlarge`, `g6.2xlarge`, `g6e.xlarge` or `g6e.2xlarge`. It is a host of a type
the map does not hold, by the rules that follow and no other:
- **It meets no lease**, so `create` MUST answer a new lease on it `pending` by row 2, and never
  `no_capacity`, whether or not a live `ready` lease holds the host. **One answer comes later**: a run on a
  held GPU host whose GPU check fails answers the waiting GPU leases `no_capacity`, as on any other (D206 N3).
- **With no live `ready` lease, the run the lease starts resizes the host** to the type of the size
  asked, `m8a.4xlarge` for a plain `xl`.
- **While a live `ready` lease holds it, no run resizes it**, so the new lease waits until that one is
  released or expires. A lease already `ready` there keeps its connection and its record until then.
  While it waits, its `get` and `--wait` start a run whenever one is due, as they do for any `pending` lease.
- **A live Windows lease at a size under `xl` MUST be released before v1.15's build, which made this rule, is
  installed** ([operator.md, Windows hosts smaller than 64 GiB, at the
  install](operator.md#windows-hosts-smaller-than-64-gib-at-the-install)).

**The crate `agentspace-driver-ec2` exposes the map as these items** (D71's pins). A builder of
v0.09-T02's story gave the first four these names and exactly these signatures, and a builder of
v0.12's driver story MUST keep them and add the three judgments that follow; every other part of
agentspace that needs the map MUST call the crate, never restate the table. **D131 amends one
signature, `SIZES`'s, from `[&str; 4]` to `[&str; 5]`**, for `xs`, **D193 amends it to
`[&str; 6]`**, for `2xl`, **and D206 G4d to `[&str; 7]`**, for `4xl`; every other item keeps its signature:

- **`pub const SIZES: [&str; 7]`** is `["xs", "s", "m", "l", "xl", "2xl", "4xl"]`, in that order, smallest
  first, `xs` first (D131), then `2xl` (D193) and `4xl` (D206 G4d) last. A size's place is its index in it. From v0.09 to
  v0.12 it was `[&str; 4]`, `["s", "m", "l", "xl"]`, from v1.0 to v1.12 `[&str; 5]`, and from v1.13 to v1.14 `[&str; 6]`, so from
  v1.0 every size's place but `xs`'s is one more than it was.
  A size in `SIZES` is not supported on a platform whose column has no type for it.
- **`pub fn instance_type_for(size: &str) -> Option<&'static str>`** returns the table's type for a
  size in `SIZES`, and `None` for any other text. **The size is compared exactly, with its case**,
  as the normalized value the CLI hands a driver ([The boundary](#the-boundary)), so
  `instance_type_for("XL")` and `instance_type_for(" m")` are `None` (architect, 2026-11-23, for
  v0.09-T01, pin P17: the driver is only ever given a normalized size, so an exact comparison costs
  nothing and keeps the function's answer the table's).
- **`pub fn meets(instance_type: &str, size: &str) -> bool`** is true when, and only when, the
  instance type is one the map holds, the size is in `SIZES`, and the type has at least the vCPUs and the memory of that
  size. **A type the map does not hold meets no size**, `m9g.24xlarge` and
  the empty text among them, and **a size not in `SIZES` is met by no type.** The type is compared
  exactly, with its case, against the table's types (architect, 2026-11-23, for v0.09-T01, pin
  P17, for the reason above: a type comes only from the host registry, which records it as
  `describe-stacks` reads it back, D67). So `meets("c9g.2xlarge", "m")` is true,
  `meets("c9g.xlarge", "l")` is false, and `meets("m9g.xlarge", "m")` is true. From v1.16 `meets("c9g.large", "s")` is
  true, `xs` and `s` being one machine (D217 M1); it was false from v1.0 (D131).
- **`pub fn resize_target(leases: &[agentspace_state::Record], project: &str) -> Option<&'static str>`**
  returns the type of the largest size among the records whose stored `state` is `pending`, whose
  `project` equals `project`, compared exactly as the normalized strings both are, whose `driver`
  is this driver's name ([The driver's name](#the-drivers-name)), and whose `size` is in `SIZES`;
  and `None` when there is no such record. These are the `pending` leases a run would place, and
  the same selection that holds a project's new leases `pending`
  ([On a `ready` host](#on-a-ready-host)), so a record that only a hand edit makes, with another
  driver, no `driver` or a size outside `SIZES`, never sets a host's type (D66; architect,
  2026-11-23, for v0.09-T01, pins P18 and P20). It reads nothing but its arguments, and looks at no
  other member of a record, `created_at` among them. A record of another state, of another
  project, of another driver or with a size outside `SIZES` is ignored. So with `pending` records
  of the project at `s` and `l`, it gives `c9g.2xlarge`.

**From v0.12 the four mean `linux/arm64`, and each keeps its signature**, as every function of
`agentspace_hosts` that other crates call keeps its own (D101). `instance_type_for(<size>)` is
`instance_type_on("linux/arm64", <size>)`, `meets(<type>, <size>)` is
`meets_on("linux/arm64", <type>, <size>)`, and `resize_target(<leases>, <project>)` is
`resize_target_on(<leases>, <project>, "linux/arm64")`. **So `resize_target` now also passes over
a record whose `platform` is not `linux/arm64`**, which before v0.12 no record could be with this
driver's name, since such a lease was `unsatisfiable`.

**Every judgment of a type takes the host's platform** (architect, 2026-11-26, for v0.12-T01, pin
P33). This page names the three new judgments `instance_type_on`, `meets_on` and
`resize_target_on`, and says what each MUST answer; **their names and signatures in code are
v0.12's driver story's to give** (E0.12-T03-S01), and this page's names stand for whatever that
story gives them:

- **`instance_type_on(<platform>, <size>)`** returns the type in the platform's column for a size
  in `SIZES`, and none for a size outside `SIZES` or a platform the table has no column for. Both
  are compared exactly, with their case, as v0.09-T01's pin P17 (architect, 2026-11-23) compares a size: the driver is only ever given
  normalized values. So `instance_type_on("windows/amd64", "xl")` is `m8a.4xlarge`, and
  `instance_type_on("windows/arm64", "l")` and `instance_type_on("Linux/amd64", "l")` are none.
  **It is none, too, for a size in `SIZES` that the platform's column has no type for** (D131):
  `instance_type_on("windows/amd64", "m")` is none (D249 W1), and `instance_type_on("linux/amd64", "xs")`
  is `c8a.large`.
- **`meets_on(<platform>, <instance type>, <size>)`** judges a lease that asks for no GPU and no class. It is
  true when, and only when, the platform
  has a column, the instance type is one that column holds, or from v1.15 one the GPU table or the class table
  holds for the platform, the size is in `SIZES` and that
  column has a type for it, and the type has at least the vCPUs and at least the memory of the size on that platform (D206 G4f). What
  a type has is its own, a GPU type's included, as the table of types above gives it. **So a GPU host meets a lease that asks for no GPU, up to its vCPUs and memory** (D206 G5):
  `meets_on("windows/amd64", "g6.4xlarge", "xl")` is true, and `meets_on("windows/amd64",
  "g6.4xlarge", "2xl")` is false. **So does a host of a class's type**:
  `meets_on("windows/amd64", "c8a.8xlarge", "2xl")` is true, `c8a.8xlarge` being that size's own type, and with `"4xl"`
  it is false; `meets_on("windows/amd64", "r8a.4xlarge", "xl")` is true, and with `"2xl"` it is false, since that type
  has 16 vCPUs.
  **A type that only another column holds meets no size**, **no type meets a size its
  platform's column has no type for** (D131), and the comparisons are exact, as for `meets`. So
  `meets_on("linux/amd64", "m8a.2xlarge", "m")` is true, `meets_on("linux/amd64", "m9g.2xlarge",
  "m")` is false, `meets_on("windows/amd64", "m8a.4xlarge", "2xl")` is false,
  `meets_on("linux/amd64", "c8a.large", "s")` is true, and
  `meets_on("windows/amd64", "m8a.4xlarge", "m")` is false, since that column has no type for `m`.
- **`resize_target_on(<leases>, <project>, <platform>)`** returns the type, in the platform's
  column, of the largest size among the records that `resize_target` selects whose `platform`
  also equals the platform, compared exactly, and whose size the platform's column has a type for;
  and none when there is no such record, or the platform has no column. A record at a size its
  platform's column has no type for, which only a hand edit makes, or on `windows/amd64` a build from
  before D206 G4b, since such a lease is `unsatisfiable`, never sets a host's type (D131). **It counts the project's leases on that
  platform alone** (D91): a
  `pending` lease of the project on another platform never sets this host's type. It reads nothing
  but its arguments, and looks at no member of a record but `state`, `project`, `platform`, `driver` and `size`. So with `pending` records of the project at
  `l` on `linux/amd64` and at `xl` on `linux/arm64`, `resize_target_on(<leases>, <project>,
  "linux/amd64")` gives `c8a.2xlarge`.
  **From v1.15 it also reads `class`** (D206 G4c)**, `gpu`, and, of a record that has one, `created_at`** (D206 G5),
  and on `windows/amd64` it gives the smallest type that meets what waits (D206 G4f). **From v1.16 it reads `memory_gib`
  too, on every platform, and that rule is every platform's** (D217 M2). So on `linux/arm64` an `m` with 32 GiB gives
  `r9g.xlarge`, and beside a plain `l` it gives `m9g.2xlarge`, which has 8 vCPUs and 32 GiB and which neither asks for by itself:
  - **When none of those records asks for a GPU, the answer is the smallest type with no GPU on the platform, by vCPUs
    and then by memory, that meets every one of them.** So a GPU host that nothing holds becomes a plain one. A plain
    `2xl` alone, or beside a plain or class `m` `xl`, gives `c8a.8xlarge`, and beside a class `m` `2xl` or a class `r` `xl` gives
    `m8a.8xlarge`; class `r` at `2xl` beside a plain `4xl` gives `m8a.16xlarge`; and class `r` alone gives its own type,
    whatever the file's order.
    - **It is an R type only when a class `r` lease waits, or one that asks for more memory than an M type of the host's
      vCPUs has**, since an M type meets every other lease.
    - **It can be a type that no waiting lease asks for by itself**, as `m8a.8xlarge` is for a plain `2xl` beside a class
      `r` `xl`. **When no zone offers that type, no lease is refused**, since each is judged by its own type
      ([Unsatisfiable requests](#unsatisfiable-requests)), **and they stay `pending`** until one is released. This is
      known and not handled. `us-east-2a`, `b` and `c` each offered `m8a.4xlarge`, `c8a.8xlarge` and the three `r8a` types
      on 2026-12-26, by EC2's own answer.
  - **When one does, the answer is a type of the oldest such record's model**, the oldest by
    `created_at`, compared as a time, one that is not a time coming last, and of two alike the first
    in the file's order. **It is the smallest type of that model that meets every record that asks for no GPU and every
    one that asks for that model.** A record of the other model counts for nothing. So with an `xl` that asks for `l4`, a
    plain `2xl` gives `g6.8xlarge`, a class `r` `xl` gives `g6.8xlarge` too, and a class `r` `2xl` gives `g6.16xlarge`.
    - **Where no type of the model meets them all**, as with class `r` at `4xl` beside an `l4`, the answer is the
      model's type at the largest size among them. The class `r` lease is then refused, by the message of
      [On a `ready` host](#on-a-ready-host), while a lease holds that host.
  - **A record that asks for a GPU where the GPU table has no type for it**, on a Linux platform, at
    a size under `xl`, or for another model, sets no type and no model. Only a hand edit makes one, or a
    build from before D206 G4b.

**From v1.15 a judgment of a lease MUST take the GPU and the class it asks for beside its size** (D206 G5,
G4c), **from v1.16 its memory** (D217 M2) **and from v1.22 its request for fast scratch** (D257 F3).
**`Asks` is all five as one value**, `size`, `gpu`, `class`, `memory_gib` and `fast_scratch`, made from a record or a place request, so that no caller can leave
one out:

- **`gpu_type_on(<platform>, <gpu>, <size>)`** is the GPU table's type, or none where it has none,
  and **`gpu_ladder_on(<platform>, <gpu>)`** is the model's types, smallest first.
- **`gpu_of_type(<platform>, <instance type>)`** is the model a host of that type has, `l4` or
  `l40s`, and none for a type that is not in the GPU table for the platform.
- **`CLASSES`** is `["c", "m", "r"]`. **`class_type_on(<platform>, <class>, <size>)`** is the class table's type for
  `c` and `r`, which have none on a platform but `windows/amd64`, and for `m` there; for `m` on a Linux platform it is
  `instance_type_on`'s, since the refusal of a class elsewhere is [What it supports](#what-it-supports)'s; and it is none
  for any other class.
- **`memory_ladder_on(<platform>)`** is the types with no GPU that **no plain size has**, in the order `m` then `r`, smallest
  first in each. On `windows/amd64` they are `m8a.8xlarge`, `m8a.16xlarge`, `r8a.2xlarge`, `r8a.4xlarge`, `r8a.8xlarge` and `r8a.16xlarge`
  (D206 G4f), and from v1.16 on each Linux platform its six M types and then its six R types (D217 M2). It was
  `class_ladder_on` until then, with none on Linux.
- **`lease_type_on(<platform>, <asks>)`** is the type a lease asks for: `gpu_type_on`'s when it asks for a GPU,
  `class_type_on`'s when it asks for a class, else `instance_type_on`'s. **When it asks for more memory than that type
  has**, it is the first of the C, M and R types with the same vCPUs that has it, and none when none has or when it asks for a
  GPU. If fast scratch is requested, the last step takes the NVMe twin of the type selected above.
- **`meets_lease_on(<platform>, <instance type>, <asks>)`** is, for a lease that asks for no GPU, whether the type has at
  least the size's vCPUs and at least the memory asked, and never less than the size's own or the class's, a GPU type
  included, each with its own memory (D206 G4c, G4f; D217 M2). It is false for a lease that has no type:
  - `m9g.xlarge` meets `m` with 16 GiB asked, and not with 17. `c9g.2xlarge`, with 16 GiB, meets it too.
  - `c8a.8xlarge` meets `2xl` with no class and with class `c`, and not with class `m`.
  - `m8a.8xlarge` meets `2xl` with no class, `c` or `m`, and `xl` with class `r`, never `2xl` with class `r`: **an M host
    never meets class `r` of its own size**, and `m8a.4xlarge` does not meet class `r` at `xl`.
  - `r8a.4xlarge` meets `xl` with no class, `m` or `r`, and never a `2xl`, having 16 vCPUs.
  - `g6.8xlarge`, with 128 GiB, meets `2xl` with class `m`, and `g6e.4xlarge`, with 128 GiB, meets `xl` with class `r`.

  **No type without a GPU meets a lease that asks for one. A lease that asks for one is met only by a type of its own
  model at or after its size, with the memory it asks**: no plain type and no type of the other model meets it, however large.
- **`is_mapped_on(<platform>, <instance type>)`** is whether the map holds the type for the platform,
  in its column, in the class or GPU table or among the NVMe twins. A manual Linux deploy also checks the
  zone for other sizes of an NVMe family, which cannot meet a lease.
- **`sizes_on(<platform>)`** is the sizes the platform's column has a type for, smallest first;
  **`gpu_sizes_on(<platform>, <gpu>)`** is the sizes the GPU table has a type of that model for, and
  **`class_sizes_on(<platform>, <class>)`** those the class has one for, the same
  way; and **`types_on(<platform>)`** is every type the map holds for the platform, its column's, then
  `memory_ladder_on`'s, then each GPU model's and finally the non-GPU NVMe twins, each once. From v1.22 there are
  26 on `windows/amd64` and 36 on each Linux platform. Each is empty for a platform with none. **A message or a check that names
  the sizes or the types a platform takes MUST read them from here**, so a size added to the map
  is one row (D206 G4b).
- **From v1.20 `smallest_size_on(<platform>, <gpu>, <class>)`** is the size of a lease that names none, the first of
  `gpu_sizes_on`, `class_sizes_on` or `sizes_on` (D249 W3), and **`plan_size_on(<platform>, <size>)`** a plan's, its own or
  that smallest when it is larger. The lease CLI calls both, and restates neither.
- **From v1.20 `read_as(<platform>, <asks>)`** is the vCPUs and the GiB that `create` says a request is read as (D249 W5;
  [lease-api.md, Output](lease-api.md#output)): those of `lease_type_on`'s type, and with none the size's floors, a Linux
  platform's where the platform does not take the size, and the memory asked when that is more. It is none for text outside
  `SIZES`.

**What a host's type is, to the driver:** the `instance_type` member of the host's record in the
host registry ([state.md, The host registry](state.md#the-host-registry), which owns the member and
its schema; D67). **A record with no `instance_type` meets no size** (D67), and neither does one
whose `instance_type` the map does not hold for the record's platform. From here on, "the
map holds" a host's type means its own platform's column holds it, or from v1.15 the GPU table or the class table
does for that platform, and `meets(<type>, <size>)`
means `meets_lease_on(<the host's platform>, <type>, <all that the lease asks for>)`. The driver reads the member and never writes it: it is
written by every `deploy` that names or implies a host, `provision`'s deploy step included, after
the stack's deploy succeeds (D71; [operator.md, deploy](operator.md#deploy)). Who removes it, and
when:
- **A run's deploy step removes the member before it decides its type, whether it then passes a
  type or none**, under the lease state lock and `hosts.lock` ([A resizing run](#a-resizing-run);
  architect, 2026-11-23, for v0.09-T01, pin P26). So a run whose deploy step fails, or is killed,
  leaves the record with no type, by design (pin P30).
- **A deploy that is not a run's, a person's, removes the member first, under `hosts.lock`, before
  the stack's deploy runs, only when it passes an `InstanceType`** (D67; architect, 2026-11-23, for
  v0.09-T01, pin P11). **One that passes none keeps the member**, and when it fails keeps the type
  it had, since it changed no type on the stack (architect, 2026-11-23, for v0.09-T01, pin P30).
- **Every deploy writes the type `describe-stacks` reads back once the stack's deploy has
  succeeded**, under `hosts.lock`, holding no lock during the AWS calls but the host's
  `provision.lock`, which every deploy holds for its life (pins P11, P23 and P34). **A
  read-back that fails or is malformed removes the member**, whichever deploy made it (pin P30).

So a record is left with no type, which costs one run, and never with a type the host might not
have: a deploy whose client is killed goes on running on AWS's side, so a kept type could be
larger than the host (D67; pin P11). The detail is [state.md, The host
registry](state.md#the-host-registry)'s and [operator.md, deploy](operator.md#deploy)'s and
[operator.md, provision](operator.md#provision)'s. The driver never asks AWS for a host's type
(D48).

### Where it places a lease

**The driver MUST match project, platform and hostname exactly** in
[the registry](state.md#the-host-registry) and in each lease it counts (D259 H1, H5 and H10).
Throughout this page the project's host means that named host, and the project's leases for
placement, size, retry, reachability and stop mean leases on that host alone. This replaces
D91's platform-only test, including in the older cases below.

| Platform | Hostname when absent | Original name in files |
|---|---|---|
| `linux/arm64` (also when absent) | `architect` | `<project>` |
| `linux/amd64` | `architect-amd64` | `<project>.linux-amd64` |
| `windows/amd64` | `gpu-desktop` | `<project>.windows-amd64` |

- **An original host keeps its record and argument forms.** The driver MUST omit `host` in
  that host record, even though a new lease carries it. For every other host the record has
  `host` after `project`. Its name in files and logs is `<project>.<os>-<arch>.<hostname>`.
  Wherever an older command below names `-Host <project>`, the driver MUST use
  `-Host <project>.<hostname> -Platform <os/arch>` for such a host, even on Linux arm64.
- **Under the registry lock**, before adding a record, the driver MUST check the name across
  the project's platforms. On Windows it MUST also check the new host's Tailscale name against
  every Windows host's. The original `gpu-desktop` uses `<project>-windows-amd64`, even when
  first made today. Other names use `<project>-<hostname>`. The driver MUST NOT start a run
  on a collision. With platform approval it MUST count all the project's records in every
  state and on every platform, check [`most_hosts`](state.md#the-project-list) and keep
  that same lock through the write. A retry MUST make these checks too. It starts nothing
  when another host has taken the name or the last place.
- **At the host limit, place answers `unsatisfiable` with `over_limit`** for a new host (D261 G7)
  ([the message](lease-api.md#changes-in-v123-within-v3)). The default limit is eight.
  A concurrent request for an existing name sees the same record. The limit never blocks
  that host's own leases. Only leases on that host can prevent its resize.

**A missing `hosts.json` reads as a registry with no records** (D128, which ends
D45's seed; [state.md, The host registry](state.md#the-host-registry)): every project, swimcoach's
included, has no record, so a lease of a project the list approves for its platform answers
`pending` and makes its host, one of a project it lists for other platforms alone answers `no_capacity`, and a project it does
not list is unknown (D191 U1). Nothing is implied of
a missing file: no record and no type. The project list is
[state.md, The project list](state.md#the-project-list), and a missing `projects.json` lists
nothing (D54).

**From v0.12 the project list approves a project for each platform on its own** (D91; D101's
pinned form, which state.md owns; architect, 2026-11-26, for v0.12-T01, pin P4). **The list approves the lease's
platform for the project** when an entry's `name` equals the project and either the entry has
`platforms` and one of its items' `platform` equals the lease's platform, compared exactly, or the
entry has no `platforms` and the lease's platform is `linux/arm64`. Nothing else approves it: an
entry with `platforms` approves `linux/arm64` only when it lists it, and an entry's `approved`
dates, its own and each item's, are never compared with the clock, as before
([state.md, The project list](state.md#the-project-list)). "On the project list", below and in the
sections that follow, means that the list approves the lease's platform for the project.

| The project's host on the lease's platform | Place answers | Issues | Starts |
|---|---|---|---|
| A record in state `ready` | By the size asked for, the host's `instance_type` and the project's other live `ready` leases on the platform, as [On a `ready` host](#on-a-ready-host) says: `ready`, `pending` or `unsatisfiable`. A `ready` answer carries the host's key lines in the alias (D47): every host's, swimcoach's since v1.0-T04 included (D128), are [state.md, A lease alias for a host](state.md#a-lease-alias-for-a-host)'s, whose host-key name is the host's own from D91's table: `agentspace-host.<project>` on `linux/arm64`, and `agentspace-host.<project>.<os>-<arch>` on any other platform, `agentspace-host.<host name>` in both cases, which `HostKeyAlias` and `UserKnownHostsFile` name, while the lease alias itself is unchanged (architect, 2026-11-26, for v0.12-T01, pins P7 and P12) | For `ready`, the credential and the alias, by [How it places a lease](#how-it-places-a-lease); otherwise nothing | For `pending`, a run when one is due ([Starting a provisioning run](#starting-a-provisioning-run)): a resizing run for a lease the host is to be resized for, and from v1.05 the provisioning run that starts the host for a lease exactly its size that no other live `ready` lease holds (D153 F1, D156 T4), and from v1.15 the full run that a lease asking for a GPU waits for ([On a `ready` host](#on-a-ready-host), row 7), and from v1.16 the run that makes the disks a lease asks for (row 8 there); otherwise nothing |
| A record in state `creating` or `failed` | `pending` | Nothing | A provisioning run, when one is due ([Starting a provisioning run](#starting-a-provisioning-run)) |
| No record, and the project list approves the lease's platform for the project | `pending` | Nothing | It adds the host's record, state `creating`, and starts a provisioning run when one is due |
| No record, and the project's entry on the project list does not approve the lease's platform | `unsatisfiable`, with one reason, `no_capacity` (D91), and the message below | Nothing | Nothing, and writes nothing to the host registry |
| No record, and no entry of the project list names the project | From v1.13, that the project is unknown (D191 U1; architect, 2026-12-23, for v1.13-T01, pin N2), which the CLI turns into `unknown_project` | Nothing | Nothing, and writes nothing to the host registry |

- **A project that has a record on the lease's platform is placed by it, whatever the list says
  of that platform** (D54; architect, 2026-11-26, for v0.12-T01, pin P3). Platform approval governs only
  making a host. The five limits apply independently. A record of the project on another platform neither places the lease nor stands
  for an approval.
- **The `no_capacity` reason's message names the project and no backend (D1), and the EC2 driver
  MUST emit it byte for byte as below** (from v0.12, D91 and architect, 2026-11-26, for v0.12-T01, pin
  P3), with `<project>` the normalized project and `<platform>` the normalized platform. It is the message
  of a lease of a project that has an entry on the project list, when that entry does not approve the
  lease's platform, and of no other lease:

  ```
  No capacity can be found for project '<project>' on platform '<platform>': it has no host there and is not approved for that platform on agentspace's project list.
  ```

  So an entry that names the project and approves another platform only gives it, on
  `linux/arm64` too. For a command line that names no platform, or `linux/arm64`,
  only an entry with `platforms` can give it, and v2 could not read such an entry; on
  `linux/amd64` and `windows/amd64` an entry without `platforms` gives it too (M4) (architect,
  2026-11-26, for v0.12-T01, pin P22). **Until v1.13 a project with no entry had a `no_capacity` message of
  its own, v0.07's**, on every platform; it is unknown now, and that message is gone (D191 U1). The message above is not D66's
  message for a host serving smaller leases ([On a `ready` host](#on-a-ready-host)), which stays as
  it is, its "its host" being the lease's platform's host (architect, 2026-11-26, for v0.12-T01,
  pin P23).
- **The host is looked up only for a supported request.** An unsupported one is `unsatisfiable`
  with its `unsupported_*` reasons alone, and place reads neither file; so place gives that answer on a
  laptop with no CA, no host registry and no project list, as before v0.07. **From v1.13 a `create` gets it
  only for a project that is known**, since the CLI asks [`check_project`](#check_project) first (pin N3)
  and that reads both files; one that cannot be read there changes nothing of the answer.
- **The registry is read under its lock, `hosts.lock`** ([state.md, The host registry](state.md#the-host-registry)),
  taken as state.md says, for as long as the decision and any write of it take, and released before
  any run is started. It follows the lease state lock's rules, a lock held for longer being waited
  for up to 30 seconds, and place takes it while it holds the lease state lock, as the lock order
  allows ([Lock order](#lock-order)). Every answer takes it, a missing `hosts.json` included
  (D128), and the write of a `pending` answer starts from the read that decided it, under the same
  hold (pins P31 and P38). A `ready` record MUST identify the machine before immediate placement
  ([On a `ready` host](#on-a-ready-host), D261 G11).
- **From v1.24 placement MUST read the project list under the registry lock for every
  supported request** (D261 G7, replacing pin P14.3). A missing entry supplies defaults for
  an existing host. An unreadable or invalid list fails placement. The driver MUST check
  [the limits](state.md#the-project-list) before making or changing any host. An excess
  gets one `over_limit` reason and a question for the keeper. The separate ceiling of
  64 live leases gives `no_capacity` and no question.
- **For a disk request the driver MUST read the project's disk requests before observing
  its volumes outside both locks.** Under the lease and registry locks it compares that
  history, including ended requests, with the current one. A change requires another
  observation. Otherwise a sibling could finish a grow and release its lease while the
  volume read still reported its old size.
- **A host registry that cannot be read, or does not validate against its schema, fails the
  place** with `internal`, writing nothing, **and so does a lock on the registry that cannot be
  had within its 30 seconds, and a project list, when it is read, that cannot be read or does not
  validate.** For the host registry this is pin P9 (architect, 2026-11-20, for v0.07-T01): only a
  missing `hosts.json` reads as no records (D128), and one that exists and is not valid, by
  its bytes, its JSON, its schema or a project listed twice, from v0.12 two records with one
  project and one platform, one of them with an explicit `"linux/arm64"` and the other with none
  among them (D91; architect, 2026-11-26, for v0.12-T01, pin P16; state.md owns the rule), is
  never read as missing, and is
  never repaired by agentspace. For the project list it is this page's choice (architect, 2026-11-20,
  for v0.07-T01). Neither file is read as empty: an unreadable list read as empty would answer a
  terminal `unsatisfiable` for a project that MAY have a host made. The message is in
  agentspace's own words, and SHOULD be
  `The lease's host could not be looked up: <why>. Nothing was recorded.`, where `<why>` names
  the file by what it is, as in `agentspace's host records are not valid`.
- **A `pending` answer issues nothing:** no key, no certificate and no alias, as for
  `unsatisfiable`. The credential and the alias are made when the lease is placed `ready`
  ([`place_pending`](#place_pending)).
- **A `pending` answer still checks the CA first, as before it issues** (pin P14.1, architect, 2026-11-20, for v0.07-T01): by step 2 of [How it places a lease](#how-it-places-a-lease), after the host lookup has
  decided on `pending` and before anything is written. A CA that fails a check fails the place with
  `internal`, records no lease, writes nothing to the host registry and starts nothing, so
  lease-api.md's rule that `create` with no CA fails ([lease-api.md](lease-api.md#the-credential))
  holds for a `pending` answer as for a `ready` one. An `unsatisfiable` answer runs no CA check,
  as before v0.07. [`place_pending`](#place_pending) checks the CA again when it places the lease.
- **Place still makes no call to AWS and never waits for a host** (D48; from v1.12 the CLI asks
  [`check_sign_in`](#check_sign_in) before it, outside the lock, and from v1.13
  [`check_project`](#check_project) before that, which makes no call either;
  [Reachability](#reachability)). A provisioning run does both, in a process of its own. From
  v0.09 that holds for a resize too: place never changes a host's type itself, and never learns it
  from AWS (D66, D67).

#### On a `ready` host

**From v1.24, before taking either lock**, the CLI MUST ask the driver to observe the named
host (D261 G11 and G12). For a held host the driver asks EC2 for that instance in its own
region, with a 10-second limit. Under the lease and registry locks a change of ID, region
or recorded type, a new need for a lookup or the loss of the observed holder while the host
is still held MUST trigger one fresh attempt outside both locks. A second change or
an unreadable held machine fails with `internal` and no new lease. A missing instance ID or a
machine known to be stopped, stopping or starting gives `pending`. For the same held host the
driver updates a present type from EC2 before using the table below. A change of GPU
family MUST invalidate the fingerprint and full run time so the new GPU gets its setup. It MUST leave a missing
type alone while a run or retirement can be changing the host.

**A stopped host can have its boot disk in a snapshot** (v1.26, D268). The record can still
say `ready`. The driver MUST leave the return to the [provisioning run](operator.md#a-boot-disk-that-is-away)
under the host's lock. It MUST NOT place a lease on the strength of the record alone.
The run's `boot-disk` note maps to [`boot_disk`](#check_setup).

**From v0.09, place decides a supported request for a project whose record is `ready` by four
things** (D66, D67, and D71's pins), **and from v1.15, for a lease that asks for a GPU alone, by a
fifth**, whether the record holds a `full_run_at` (row 7):
- **The size asked for**, the request's normalized size, which is one of `SIZES` and has a type
  in the host's platform's column (an unsupported size, `l` on `windows/amd64` among them, never
  reaches here; D131), **and from v1.15 the GPU or the class asked for with it, or that none is** (D206 G5, G4c).
- **The host's type**, the record's `instance_type`. **A record with none, or with a type the map
  does not hold, meets no size** (D67; [Sizes and instance types](#sizes-and-instance-types)).
- **Whether another live `ready` lease of the project exists**, read from the lease state file as
  below. "Live" is
  [state.md, Live leases and the lease horizon](state.md#live-leases-and-the-lease-horizon)'s
  word (D56): **a live `ready` lease is a record stored `ready` whose `expires_at` is after the
  reading's time**, so an expired lease is not one. It is of any driver, and a stored `ready`
  record with no `expires_at`, or one that does not parse, which only a hand edit makes past the
  schema, counts as live, as `agentspace_state::is_live` reads it for the guard too (architect,
  2026-11-23, for v0.09-T03, pin P43). A `pending` lease is live, but **a lease that is
  only `pending` does not hold a host's size**, since it has no session there; an expired, a
  `released` and an `unsatisfiable` lease hold nothing (D66). "Of the project" is state.md's: the
  record's `project` equals the request's project, compared exactly, and **from v0.12 its
  `platform` equals the request's platform, compared exactly** (D91: a resize counts the project's
  leases on that platform alone). A live `ready` lease of the project on another platform is on
  another host, and holds nothing here. Every such lease in the file is another one, since the
  lease being placed has no record yet.
- **Whether the project has a `pending` lease that a run would place**, read from the same file:
  a record stored `pending`, of the project on the request's platform, whose `driver` is this
  driver's name and whose `size` is in `SIZES`, with a type for the GPU or the class it asks for when it asks for
  one, the selection `resize_target_on` reads for that
  platform ([Sizes and instance types](#sizes-and-instance-types); D66; architect, 2026-11-23, for
  v0.09-T01, pins P2, P18 and P20; D91). A `pending` record with another driver, no `driver` or a
  size outside `SIZES`, which only a hand edit makes, is not one, so it cannot hold the project's
  leases `pending` for good; nor is a `pending` lease of the project on another platform, which
  its own host's run places.

**Where "exactly" means `instance_type` equals `lease_type_on` of the request's platform and of what it asks, its size, its GPU, its class and, from v1.16, its memory, "larger" means
`meets(<instance_type>, <size>)` and not exactly, and "smaller" means a type the map holds for
which `meets(<instance_type>, <size>)` is false, one without the GPU asked for or with too little memory included, place answers by the first row of this table that
applies, and by nothing else:**

| Row | When | Place answers | Writes to the host registry | Starts |
|---|---|---|---|---|
| 1 | The project has a `pending` lease that a run would place | `pending` | `last_attempt_at`, only when a run is due, and never `state` | A run, when one is due ([Starting a provisioning run](#starting-a-provisioning-run)) |
| 2 | The record has no `instance_type`, or one the map does not hold | `pending`, whatever other leases hold the host | `last_attempt_at`, only when a run is due, and never `state` | A run, when one is due |
| 3a | Exactly, and another live `ready` lease of the project exists, whether or not a run holds the host's `provision.lock`, and neither row 7 nor row 8 applies | `ready`, as before v0.09 | Nothing | Nothing |
| 3b | Exactly, and no other live `ready` lease of the project exists (from v1.05) | `pending` | `last_attempt_at`, only when a run is due, and never `state` | A provisioning run, when one is due |
| 4 | Larger, and another live `ready` lease of the project exists, and neither row 7 nor row 8 applies | `ready`, on the larger host | Nothing | Nothing |
| 5 | Smaller, and another live `ready` lease of the project exists | `unsatisfiable`, with one reason, `no_capacity`, and the message below | Nothing | Nothing |
| 6 | Larger or smaller, and no other live `ready` lease | `pending` | `last_attempt_at`, only when a run is due, and never `state` | A resizing run, when one is due |
| 7 | Exactly or larger, and another live `ready` lease of the project exists, the lease asks for a GPU, and the record holds no `full_run_at` (from v1.15) | `pending` | `last_attempt_at`, only when a run is due, and never `state` | A provisioning run, when one is due |
| 8 | Exactly or larger, and another live `ready` lease of the project exists, and the lease asks for a disk (from v1.16) or fast scratch (from v1.22) | `pending` | `last_attempt_at`, only when a run is due, and never `state` | A provisioning run, when one is due |

**Row 8 takes its lease from rows 3a and 4, as row 7 does** (#0609; D217 K3): only a run can say whether a disk is on the
host, by asking the host, and place asks neither AWS nor the host for anything. The run most often makes a quick start,
and places the lease once each disk is there ([operator.md, A lease's disks](operator.md#a-leases-disks)). A lease that
asks for no disk is placed as it was.

- **Row 1: while the project has any `pending` lease, every new lease of it is `pending`, whatever
  the rest of the table says, and the run places it** (D66; architect, 2026-11-23, for v0.09-T01,
  pin P2). A lease placed `ready` on the host's old size while a resize run is due or running
  would otherwise be cut when that run stops the host: with the host at `m9g.xlarge`, a lease
  asking for `l` goes `pending`, and a lease asking for `m` would be placed `ready` and then lose
  its sessions to the run that resizes the host to `l`. **Row 1 starts a run when one is due**, by
  [Starting a provisioning run](#starting-a-provisioning-run)'s steps 2 to 5, the 5-minute rule on
  `last_attempt_at` among them, as every other `pending` answer of place does (architect,
  2026-11-23, for v0.09-T01, pin P27): a run that is due is one that a `get` of the earlier
  `pending` lease would start, so starting it here only starts it sooner; a run that is not due
  starts nothing, and the run under way, or the next one, places the lease.
  - **From v1.16 a `pending` lease that asks for a disk, and that the host already meets, does not count for row 1 while
    another live `ready` lease holds the host** (#0609). No run resizes a held host, and that lease waits for its disk
    alone, which AWS can refuse for hours: without this every new lease of the project would be `pending` for as long.
    With nothing holding the host it counts as any other.
- **Row 2: a record with no `instance_type`, or with one the map does not hold, answers `pending`
  and starts a run, whatever other leases hold the host, and never `no_capacity`** (D66, D67;
  architect, 2026-11-23, for v0.09-T01, pins P2 and P14: a well-formed type outside the map meets
  no size). The run records the type without resizing when a live `ready` lease holds the host
  ([A resizing run](#a-resizing-run)), and its [`place_pending`](#place_pending) then places the
  lease, or answers it `no_capacity`, by the type it found. So no lease is refused across v0.09's
  install only because its host's type was not yet recorded: each host's first lease after the
  install answers `pending`, and its run records the type (D67). A type the map does not hold
  comes only from a hand edit, of `hosts.json` or by a person's `deploy` with such a type
  ([operator.md, deploy](operator.md#deploy)), or on `windows/amd64` from a build before D206 G4b. When it is larger than the size asked for, the
  refusal text of [`place_pending`](#place_pending), "at a smaller size", is not exact, but its
  bytes stay as D71 pins them. **Row 2 starts a run when one is due**, by the same steps and the
  same 5-minute rule as row 1 (pin P27).
- **Row 3 splits in two from v1.05 (#0434), by whether another live `ready` lease of the project
  exists** (D153 F1, D156 T4), read as rows 4 to 6 read it. **Only row 3 changes:** every other
  row, and every `pending` and `unsatisfiable` answer, is as before v1.05.
  - **Row 3b: with none, the host MAY be stopped** (its idle stop, D11, or the guard's, D56), so a
    `ready` answer would not promise that it takes SSH. **Place answers `pending` and starts a
    provisioning run when one is due**, `provision -Host <project>`, with `-Platform <platform>`
    off `linux/arm64`, by [Starting a provisioning run](#starting-a-provisioning-run)'s steps 2
    to 5, as rows 1, 2 and 6 do: it writes only `last_attempt_at`, removing `last_success_at` in
    the same write (D77), and the record's `state` stays `ready` (D48). The run starts the host
    when it is stopped, waits for it, finds its type already the size asked for and so resizes
    nothing, and places the project's `pending` leases with [`place_pending`](#place_pending)
    (D48, D68). **It is not `agentspace-operator up`** (D156 T4): `up` places nothing and takes no
    `provision.lock`. A run that is not due, because one holds `provision.lock` or one was
    started less than 5 minutes ago, or 1 minute when AWS had no host free for it (from v1.20), and has not
    succeeded, starts nothing and leaves the lease
    `pending`, and that run, or the one a later `get` starts ([`check_pending`](#check_pending)),
    places it. A start that fails fails nothing: the lease stays `pending`, and is retried as a
    run's failure is. Place still reads no `instance_id` and makes no AWS call (D21, D48).
    **From v1.06 the run it starts MAY be a quick start** (D160 L2, D162 Q1): the run alone
    chooses, and place and the driver are unchanged ([operator.md, The quick
    start](operator.md#the-quick-start)).
  - **Row 3a: with one, the host is running**, held by that lease's session, so place answers
    `ready` at once, but for row 7's lease and row 8's. A live `ready` lease is read as the bullets above define
    it: stored `ready` and not expired, of the project on the request's platform, of any driver; a `pending`, an
    expired, a `released` and an `unsatisfiable` lease do not hold the host, nor does a lease of
    another project or on another platform.
- **Row 3a places a lease at exactly the host's type at once, even while a run holds the
  host's `provision.lock`**, and place never tries that lock for it (architect, 2026-11-23, for
  v0.09-T01, pin P26). A run's deploy step removes the record's `instance_type` and reads the
  lease state file while it holds the lease state lock ([A resizing run](#a-resizing-run)), which
  every `create` holds for its whole place, so a `create` is either wholly before that step or
  wholly after it. **Wholly before**, its `ready` lease is in the file the step reads, so the run
  passes no type and the host is not resized under it. **Wholly after**, the record has no type
  until the run's read-back writes the type the host has, so the `create` answers `pending` by
  row 2, or, once the type is written, is placed on a host already at it, by row 3a, or from
  v1.05 by row 3b when no other live `ready` lease holds the host. **From v1.15 a lease that asks
  for a GPU then meets row 7 until the run ends**, since the same step removed `full_run_at` too.
- **A record with no `instance_type` answers row 2, and from v0.12-T06 `agentspace-operator
  retire` relies on it** (D104; [operator.md, retire](operator.md#retire), step 5; architect,
  2026-11-28, for v0.12-T06, pin P16): it removes the record's type under the lease state lock
  before it deletes the host's stack, so a `create` made during the delete answers `pending` by
  row 2, never `ready` by row 3a, and the run it would start finds `provision.lock` held.
- **Row 6 resizes a host, in either direction, only while nothing holds it** (D66), and from v1.15
  so gives it a GPU, or takes it off when no waiting lease asks for one (D206 G5), and changes its memory class, so an
  `m8a.8xlarge` host becomes a `c8a.8xlarge` one for a plain `2xl` (D206 G4f), and from v1.16 an `m9g.xlarge` one becomes a
  `c9g.xlarge` one for a plain `m` (D217 M6): a larger
  host is resized down when no live `ready` lease holds it, so a host left at `xl` by one turn does
  not cost four times `m`'s rate for every lease after it. **A host in its grace after its last
  lease (D56) is resized like a stopped one**, since no live `ready` lease holds it. Whether a run
  is due, and what is written, are [Starting a provisioning run](#starting-a-provisioning-run)'s
  steps 2 to 5, for a `ready` record: it writes only `last_attempt_at`, removing `last_success_at`
  in the same write (D77), and its `state` stays `ready` (D48). A run that is not due leaves the lease `pending`, and a later `get` starts one
  ([`check_pending`](#check_pending)). Rows 1, 2 and, from v1.05, 3b, from v1.15 row 7 and from v1.16 row 8, start
  a run the same way.
- **Row 7, from v1.15: a lease that asks for a GPU MUST NOT be placed at once on a host whose record
  holds no `full_run_at`** (D206 N3), though the host is held and meets it. Only a full run that
  succeeded makes that member, and every full run, and every person's `deploy`, removes it before it
  changes the host's stack. From v1.19 a run that changes the size of a host and not its GPU removes it too, and puts it back once its deploy has
  succeeded (D244 B4) ([state.md, The host registry](state.md#the-host-registry)). So with
  none, nothing shows that the host's GPU setup worked as the host now is. Place answers `pending`,
  and starts a run when one is due, which is a full one, since a quick start needs that member.
  - **A lease the held host does not meet is refused by row 5 all the same**, and **a lease that asks
    for no GPU MUST be placed as before, whatever the record holds**: no row but this one reads
    `full_run_at`. A lease left `pending` by row 7 is one a run would place, so row 1 then holds
    each new lease of the project `pending` until that run ends.
  - **[`place_pending`](#place_pending) MUST NOT take this rule**: a run calls it before its own end
    writes `full_run_at`, so there the rule would leave every host's first such lease unplaced.
  - **The accepted cost** (architect, 2026-12-25, for #0545): a full run whose
    fingerprint could not be made at its start, such as with uncommitted changes in the
    localswim checkout ([operator.md, The quick start](operator.md#the-quick-start)), succeeds
    without writing `full_run_at`, so on such a host each new lease that asks for a GPU gets one more
    full run.
- **Row 5: a smaller host, with another live `ready` lease, is refused at once** (D66). Resizing a
  running host stops it (D39, D40), which ends every session on it, and waiting could last the
  other lease's whole TTL, up to 24 hours (D24).
- **The `no_capacity` message names the project and the size asked for, and what the caller can
  do, and never the backend** (D1, D66). **The EC2 driver MUST emit it byte for byte as below**
  (D71; architect, 2026-11-23, for v0.09-T01, pin P8), with `<project>` the normalized project and
  `<size>` the normalized size:

  ```
  No capacity can be found for project '<project>' at size '<size>': its host is serving other leases at a smaller size. Release them, or ask for a size they fit.
  ```

  **From v1.15, when the lease asks for a GPU and the host has none, or has the other model, the
  message MUST be this one instead**, byte for byte, with `<gpu>` the model asked for (D206 G5). A
  host of the model asked for that is only too small keeps the message above:

  ```
  No capacity can be found for project '<project>' at size '<size>' with GPU '<gpu>': its host is serving other leases without that GPU. Release them first.
  ```

  **From v1.15, when the lease asks for a class and the host has at least the vCPUs of its size and less memory than the
  class asks, the message MUST be this one instead**, byte for byte (D206 G4c, G4f), with `<class>` the class asked for, as
  for a `2xl` lease of class `m` on a held `c8a.8xlarge` host, or an `xl` one of class `r` on a held `m8a.4xlarge`. **A host
  with fewer vCPUs than the size keeps the first message**, and so does every refusal of a lease with no class, no
  GPU and no memory asked, since any host with its vCPUs has its memory:

  ```
  No capacity can be found for project '<project>' at size '<size>' with class '<class>': its host is serving other leases with less memory. Release them, or ask for less memory: a smaller size, another class, or no class.
  ```

  **From v1.16, when the lease asks for memory and the host has at least the vCPUs of its size and less memory than it
  asks, the message MUST be this one instead**, byte for byte (D217 M2), with `<n>` the GiB asked, as for an `m` lease that
  asks for 16 GiB on a held `c9g.xlarge` host. A host with fewer vCPUs keeps the first message here too:

  ```
  No capacity can be found for project '<project>' at size '<size>' with <n> GiB of memory: its host is serving other leases with less memory. Release them, or ask for less memory.
  ```

  It answers at once and changes nothing: no lease folder, no alias, no host registry write and no
  run. **A later `create` is judged afresh**, as for every `no_capacity`
  ([lease-api.md, Fields](lease-api.md#fields)). It is not v0.07's `no_capacity` message for a
  project with no host, which stays as [the bullets above](#where-it-places-a-lease) give it.
- **An `unsatisfiable` answer here runs no CA check**, as every `unsatisfiable` answer does; a
  `pending` answer here checks the CA first, as every `pending` answer does (pin P14.1, architect,
  2026-11-20, for v0.07-T01).
- **The project's leases are read from the lease state file of the driver's context's state
  folder**, the CLI's own ([state.md, The lease state file](state.md#the-lease-state-file)),
  **read-only, under the lease state lock that the CLI, its caller, already holds** (D66: "as the
  guard reads them", with no AWS call, D48). The driver MUST NOT take that lock itself, since its
  caller holds it, and MUST NOT write the file; it MAY read it as the CLI did, in the same hold, so
  it reads what the CLI read. It takes one reading's time for the whole decision, and applies
  expiry by it, as state.md's functions do. **It reads the file for every supported request on a
  `ready` record**, since every row but 2 depends on it, row 3 from v1.05 (D153 F1), and for no
  other request.
  - **A missing lease state file means no leases**, as it does to every reader but the guard and
    `status -All` ([state.md, The lease state file](state.md#the-lease-state-file)).
  - **A lease state file that cannot be read or does not validate fails the place with
    `internal`**, writes nothing and starts nothing, with the host lookup's message,
    `The lease's host could not be looked up: <why>. Nothing was recorded.`, where `<why>` SHOULD be
    `agentspace's lease records could not be read` (architect, 2026-11-23, for v0.09-T01, pin
    P19). The CLI
    validated the file before it asked the driver, so this is a file changed or lost under the
    lock, which only a program other than agentspace's can do.
  - **Leases recorded under another `AGENTSPACE_STATE_DIR` are not seen**, as the guard does not
    see them
    ([state.md, Live leases and the lease horizon](state.md#live-leases-and-the-lease-horizon)):
    a live `ready` lease or a `pending` lease in another state folder neither holds the host nor
    holds this place `pending`. Only a check or a worktree uses another state folder.

### How it places a lease

**Place makes no call to AWS and waits for no host.** For a host that is not `ready` it MAY start a
provisioning run and answers `pending`; for one that is `ready`, it starts nothing before v0.09,
and from v0.09 it MAY start a run in the rows of [On a `ready` host](#on-a-ready-host) that answer
`pending` ([Where it places a lease](#where-it-places-a-lease)). Every step below is on the caller's
machine, and the steps after the first are those of a lease placed `ready`, whether by place or by
[`place_pending`](#place_pending):
1. **Decides** whether the request is supported, and answers `unsatisfiable` with every reason
   when it is not. Nothing has been issued. **From v0.07, it then finds the project's host**, and
   answers `pending` or `unsatisfiable` there, as [Where it places a lease](#where-it-places-a-lease)
   says, unless the host is `ready`. **From v0.09 a `ready` host is decided by
   [On a `ready` host](#on-a-ready-host)**, and only a `ready` answer there goes on to step 2 and
   the steps after it. Before a `pending` answer it runs step 2's CA check, and nothing after it.
2. **Checks the CA by the checks of [state.md, Its checks](state.md#its-checks), and those alone.**
   A CA that fails one fails the place, and place MUST NOT create a missing CA (#0029, point 3).
   It never runs the operator's `ca` ([operator.md](operator.md#ca)).
   - Note on where this came from: the prototype runs the operator's `ca` as a separate program,
     under Windows PowerShell 5.1, and reads only its exit code, so on a laptop with no CA its
     place creates one and goes on to sign. That is a difference the spec drops.
3. **Makes a new key pair for the lease and checks that it has no passphrase,** with any tool
   that writes OpenSSH's formats ([state.md, The key](state.md#the-key); gap FA-03). The key's
   type, place and checks, and the refusal of a lease ID that already has a key, are
   [state.md](state.md#a-leases-credential)'s and
   [lease-api.md](lease-api.md#the-credential)'s.
   - Note on where this came from: the prototype runs `ssh-keygen` from Windows OpenSSH, by full
     path, for this step and the next. v0.05's build makes the key and the certificate in its own
     code (D38).
4. **Signs the key's public half with the CA's private key.** The
   certificate's principal is the lease's platform's login user, `ubuntu` on `linux/arm64` and
   `linux/amd64` and `agent` on `windows/amd64` ([What it supports](#what-it-supports); D95;
   architect, 2026-11-26, for v0.12-T01, pin P19). Its key ID, the lease ID, validity and options are
   [state.md](state.md#a-leases-credential)'s and [lease-api.md](lease-api.md#the-credential)'s.
   The valid-after time SHOULD be back-dated there; the prototype's is the issue time itself,
   which is not behavior to copy.
5. **Writes the lease's alias** into the caller's OpenSSH client configuration, with the
   transport the next section describes, the host's key lines
   ([Where it places a lease](#where-it-places-a-lease), D47) and, as its login user, the same
   user as step 4's principal. The alias's name is the same on every platform,
   `agentspace-<project>-<first 8 hex digits of the lease ID>` (architect, 2026-11-26, for
   v0.12-T01, pin P7). If the configuration cannot take the
   alias, or the default transport's program cannot be found, place fails here, after the key is
   made and signed, and the credential is removed as for any alias failure. **Place MUST NOT check
   for the host's instance ID**, cached or not ([How it is reached](#how-it-is-reached)).
   - Note on where this came from: without an override, the prototype first checks that its
     checkout holds `.instance-id`, and fails place at this step when it does not. That is a
     difference the spec drops (D21), and never behavior to copy.
6. **Answers `ready`,** with the alias, the user of step 4's principal (`ubuntu`, or `agent` on
   `windows/amd64`), and the certificate's valid-before time.

**If step 3 or 4 fails partway, every file this call made is removed, and the lease's folder too,
but only if this call made it,** so that a key with no certificate is never left. **A key made in a
folder that already existed is removed like any other file this call made** (architect,
2026-11-19, gap FA-01): lease-api.md's rule that a failed `create` removes every file it made
binds, and the folder itself stays. Another lease's files are never touched.
- Note on where this came from: the prototype keeps a key it made in a folder that already
  existed. No call from the CLI reaches that case, since a new ID's folder never exists before
  place, and it is not behavior to copy. **If step 5
fails, the credential is removed:** the driver first removes the lease's files as release removes
them, ending nothing and logging nothing ([The order of a release](#the-order-of-a-release), "For
which leases"), and, if that is refused (for example because a foreign file sits at the alias),
removes the lease's own folder directly. It keeps the foreign file. The failure it reports is a
message of its own with the original as the cause.

### Starting a provisioning run

**A provisioning run is `agentspace-operator provision -Host <project>`**, which makes the
project's host by D46's four steps, or runs them again on a host that is already `ready`, each
step being safe to repeat, and ends by placing the project's `pending` leases with
[`place_pending`](#place_pending) (D46, D48). **From v1.23 a run is for one named host** (D259 H12).
For a host outside the original three forms the driver MUST pass
`provision -Host <project>.<hostname> -Platform <platform>`. In the original forms `-Platform <platform>` names the platform, and a run without it is
`linux/arm64`'s, so every command line before v0.12 keeps its meaning. The operator's `-Platform`
takes every form the lease's `--platform` takes, through the same parser, and normalizes it the
same way (architect, 2026-11-26, for v0.12-T01, pins P9 and P38). A run places only the
`pending` leases of its own host. Its steps, its log and its own records are
[operator.md, provision](operator.md#provision)'s. **The driver starts one from place (a `create`)
and from [`check_pending`](#check_pending) (a `get` of a `pending` lease), always for the lease's
own host, its project's on its platform:**
- **From place,** for a project whose record is `creating` or `failed`, or that has no record and
  is on the project list. **From v0.09, also for a project whose record is `ready`, when
  [On a `ready` host](#on-a-ready-host)'s rows 1, 2 or 6 answer `pending`**: the project has a
  `pending` lease a run would place, or the record has no type the map holds, or the host is not
  at exactly the size asked for and no other live `ready` lease of the project holds it (D66, D67).
  **From v1.05, also when its row 3b answers `pending`**: the host is at exactly the size asked
  for and no other live `ready` lease of the project holds it, so the run starts the host and
  places the lease (D153 F1, D156 T4). **From v1.15, also when its row 7 answers `pending`**: the
  lease asks for a GPU, and no full run of the host is recorded. Place for a `ready` record answers
  by that table, and starts nothing in any other row ([Where it places a lease](#where-it-places-a-lease)).
- **From `check_pending`,** for the same projects, and also for a project whose record is `ready`
  (pin P3, architect, 2026-11-20, for v0.07-T01; D48): a lease left `pending` on a `ready` host is
  placed by the next run, never by `get`. Before v1.05 such a lease was one a run's
  `place_pending` could not place, or one [On a `ready` host](#on-a-ready-host)'s rows 1, 2 or 6
  answered; **from v1.05 it is also a project's first live lease on its `ready` host**, answered
  `pending` by row 3b (D153 F1, D156 T4), whose run was not due at place or whose start failed,
  and from v1.15 one answered by row 7, the same way.

A person MAY run `provision -Host <project>`, with `-Platform <platform>` for a host off
`linux/arm64`, by hand as well.

**From v1.06 the driver starts a run the same way, and the run alone chooses its work** (D160 L2,
D162 Q1). A run on a `ready` record MAY make a quick start in place of the full run: it starts the
host, waits for it, records it `ready` and places the project's pending leases, with no deploy and
no set-up, when what a full run would send the host has not changed since
the last full run, the host is at the size asked for, and its last full run is under 7 days old. From v1.19, when all of that holds but the size,
and the host's GPU stays, it makes the deploy at the new size first, and then the quick start (D244 B4). **The driver MUST NOT decide it, and MUST NOT write the record's
`full_run_at` or `fingerprint`** (D162 Q2): the command line, the run's lock, the 5-minute rule and what the
run records are as above, and no CLI or contract change goes with it. When it is chosen is
[operator.md, The quick start](operator.md#the-quick-start)'s.

**When the driver starts a run, and what it records** (pin P2, architect, 2026-11-20, for
v0.07-T01). Steps 1 to 4 are made holding `hosts.lock`, in one hold
([state.md, The host registry](state.md#the-host-registry)), and in this order: the reads that
decide, then the program, then the one write. So a `create` that fails at any step before the
write leaves the registry as it was.
1. **It reads the project's record, and, only when there is none, the project list** (pin P14.3, architect, 2026-11-20,
   for v0.07-T01). From place, no record and not on the list is `unsatisfiable`, or from v1.13 an unknown
   project when no entry names it, as
   [Where it places a lease](#where-it-places-a-lease) says, and nothing below happens; from
   `check_pending` it starts nothing, and is `not_listed` or `not_approved` (below). From place, a `pending` answer's CA check comes
   here, after this read ([Where it places a lease](#where-it-places-a-lease)), and reads only.
   **From place, for a `ready` record, [On a `ready` host](#on-a-ready-host)'s decision comes here
   too**, with its read of the lease state file; steps 2 to 5 follow only for its rows 1, 2 and 6,
   from v1.05 3b and from v1.15 7, and every other row writes nothing and starts nothing.
2. **It decides whether a run is due, by reads alone.** A run is due only when no program holds the
   host's `provision.lock`, and either the record's `last_attempt_at` is absent or at least 5
   minutes before now, or the run that started at `last_attempt_at` succeeded (D77; architect,
   2026-11-24, for v0.10-T01, pins P22 and P24). **That run succeeded when the record's
   `last_success_at` is present and at or after its `last_attempt_at`**, the two compared as
   instants, so equal seconds read as a success. A record that step 4 is about to add has neither.
   **From v1.20 the 5 minutes are 1 when the run that started at `last_attempt_at` found that AWS had no host
   free** (#0679, D252 A1), which its [`run-refused` note](state.md#the-provisioning-runs-refused-note) says:
   one of the word `no-capacity` whose time is `last_attempt_at` or later. A note of any other word, an older one,
   none, and one that cannot be read leave the 5 minutes. 60 and 300 seconds are due, 59 and 299 are not. Place and
   `check_pending` decide by the same code.
   The lock is in the host's folder
   ([state.md, A host's folder](state.md#a-hosts-folder)), `hosts\<host name>\`: `hosts\<project>\`
   on `linux/arm64` and `hosts\<project>.<os>-<arch>\` on any other platform
   ([Where it places a lease](#where-it-places-a-lease); D91; architect, 2026-11-26, for
   v0.12-T01, pins P1 and P12), so each host of a project has a lock of its own; the driver tries
   to take it once,
   without waiting, as state.md says the lock is held, and releases it at once if it took it. A
   host's folder or lock file that does not exist means that no run holds it, and the try creates
   neither (architect, 2026-11-20, for v0.07-T01). The folder is made only at the start (below), and the lock
   only by a run.
3. **When a run is due, it checks that the operator program can be found** (the operator
   program, below), and only then. One that cannot be found fails the place with `internal` (architect, 2026-11-20, for v0.07-T01): it is an install
   that waiting will not mend. Nothing is written, so the host registry is as it was, without even
   the record that step 4 would have added. The message is in agentspace's own words, names no
   path, and SHOULD be, by the reason the program cannot be found (architect, 2026-11-20, for v0.07-T01):
   - **With `AGENTSPACE_PROVISION_CMD` unset or empty, no `agentspace-operator.exe` beside the
     CLI:** `The lease's host cannot be made: agentspace's operator program is not installed beside
     this program. Nothing was recorded.`
   - **`AGENTSPACE_PROVISION_CMD` naming no existing file:** `The lease's host cannot be made: the
     program that AGENTSPACE_PROVISION_CMD names does not exist. Nothing was recorded.`
   - **A `.cmd` or `.bat` program with `SystemRoot` unset or empty:** `The lease's host cannot be
     made: Windows' command interpreter cannot be found, because SystemRoot is not set. Nothing was
     recorded.`

   From `check_pending` the same is `not_started`, and nothing is written either.
4. **It writes the registry once, and only what applies:**
   - **No record, and the project is on the project list:** it adds
     `{"project":"<project>","stack":"agentspace-host-<project>","state":"creating"}` (D44, D55)
     for a `linux/arm64` lease, with no `platform`, as before v0.12, and for a lease on any other
     platform a record holding the same members and `platform`, the normalized platform, with the
     stack name of D91's table, `agentspace-<os>-<arch>-host-<project>`: for `windows/amd64`,
     `"platform":"windows/amd64"` and `"stack":"agentspace-windows-amd64-host-<project>"` (D91,
     D101; architect, 2026-11-26, for v0.12-T01, pins P1 and P5, and pin P16 for writing no
     `platform` on `linux/arm64`'s). The order of a record's members on disk is state.md's
     ([state.md, The host registry](state.md#the-host-registry)). **The new record is appended at
     the end of `hosts.json`, and the write never reorders the file** (architect, 2026-11-26, for
     v0.12-T01, pin P46), so the file's order is the order in which its hosts were made.
     With no `hosts.json`, the file it writes holds the new record alone (D128).
   - **When a run is due:** it sets the record's `last_attempt_at` to now and, only when the record
     is new or in state `creating` or `failed`, its `state` to `creating`, in the same write. **The
     same write removes the record's `last_success_at`** when it holds one (architect, 2026-11-24,
     for v0.10-T01, pin P24), so a start in the same second as the success of the run before it
     does not read as a run that has succeeded, since both times can fall in one second.
   - **When no run is due:** it writes `last_attempt_at` into no record, so an added record has
     none, and a record that existed is not written at all.
5. **It releases `hosts.lock`, and only then, when a run is due, starts it, detached** (below).
   When no run is due it starts none, and the lease is `pending` all the same.

- **A record in state `ready` never has its `state` changed by the driver** (architect, 2026-11-20,
  for v0.07-T01; D48). Starting a run for it writes only its `last_attempt_at`, removing its
  `last_success_at` in the same write (step 4), and a start that fails leaves it `ready`. A host
  that is not `ready` leaves its project's leases on its platform on no host, which the
  ProxyCommand refuses, on every platform (architect, 2026-11-26, for v0.12-T01, pin P13; D128). So a
  `ready` host taken out of `ready` would cut every lease of its project on its platform.
  `creating` and `failed` apply only to a host that was never `ready`.
- **So a run is started for a host at most once in any 5 minutes, unless the last run succeeded**
  (D77, changing D48), by any number of `create`s and `get`s: the 5 minutes cover a failed run, a
  run that died with its record still `creating`, a run whose placing failed or left a lease
  (below), and the moment between the start and the run taking its lock. In each of these
  `last_success_at` is absent or before `last_attempt_at`, so the next start waits as before D77.
  **From v1.20 a run that AWS had no host free for is followed after 1 minute** (D252 A1; step 2), so there the most is
  one in any minute. The keeper program is one more caller from then on: it asks `agentspace lease get <id>` for
  each live `pending` lease once a minute.
  **After a run that succeeded, the next start is due at once**, whatever the time since
  `last_attempt_at`, and sets `last_attempt_at` again and removes `last_success_at` as step 4 says,
  so the start after that waits 5 minutes unless that run succeeds in turn.
- **`last_attempt_at` is the start time of the last run**, UTC, in state.md's timestamp form, and
  "now" is the clock of the caller's machine. A run writes its own when it takes its lock, so a
  run by hand counts too ([operator.md, provision](operator.md#provision)).
- **`last_success_at` is the time a run that succeeded ended**, UTC, in the same form, written by
  the run alone, never by the driver, and only as "After the run", below, says. The
  driver reads it at step 2 and removes it at step 4, and writes it nowhere else
  ([state.md, The host registry](state.md#the-host-registry), which holds the host's record).
- **A run that is not due never makes the `create` fail:** the program is looked for only for a
  run that is due (step 3), so a `create` whose run is not due answers `pending` even when the program
  cannot be found.
- **The locks are taken in [the order below](#lock-order)**: place holds the lease state lock when
  it takes `hosts.lock`, and only tries `provision.lock`.

**The operator program** is the one the driver's context names, which the CLI resolves when it
starts (card #0143; D55 pins it into the code's `Context`; pin P12, architect, 2026-11-20, for
v0.07-T01):
- **`AGENTSPACE_PROVISION_CMD`, when it is set and not empty:** the full path of the program the
  driver starts for a provisioning run, in place of agentspace's own, so that a check can stand one
  in ([lease-api.md](lease-api.md#environment)). It is a program's documented variable, as
  `AGENTSPACE_PROXY_COMMAND` is. A relative path is made full against the CLI's working folder,
  as state.md makes a relative folder full, before the detached start, since the run's own working
  folder is the home folder (pin P12, architect, 2026-11-20, for v0.07-T01).
- **Otherwise, `agentspace-operator.exe` in the folder the CLI's own executable runs from**, as the
  CLI finds the ProxyCommand program ([operator.md, How each program finds the others](operator.md#how-each-program-finds-the-others)).
- **A path that does not name an existing file is a program that cannot be found.**
- **Its command line is the program, then exactly `provision`, `-Host` and the normalized
  project**, and nothing else ([operator.md, provision](operator.md#provision)): `"<program>"
  provision -Host <project>`. **From v0.09 it is unchanged, for a resizing run as for every other**
  (D71, changing D68): the driver passes no `-InstanceType` and no size, and the run finds its type
  itself at its deploy step ([A resizing run](#a-resizing-run)), so a run started by `get` and one
  started by `create` agree. **From v0.12, a run for a host off `linux/arm64` adds exactly
  `-Platform` and the normalized platform after them**, `"<program>" provision -Host <project>
  -Platform <platform>`, and nothing else, the platform being the lease record's, normalized,
  never another of the forms `-Platform` takes. **A run for a `linux/arm64` host is the three
  arguments above, with no `-Platform`, byte for byte as before v0.12** (D91, D101; architect,
  2026-11-26, for v0.12-T01, pins P9 and P38, for `-Platform`'s meaning, and pin P30, for its
  absence on `linux/arm64`). **A `.cmd`
  or `.bat` program**, its extension compared without regard to case, is run through Windows'
  command interpreter as a ProxyCommand line is: `<system folder>\cmd.exe /d /c "<program>"
  provision -Host <project>`, with `-Platform <platform>` after it off `linux/arm64`, with
  `<system folder>` as [state.md, The alias file](state.md#the-alias-file) gives it, and a
  `SystemRoot` that is unset or empty makes the program one that cannot be found.
- **These lines give the arguments, not the command line's bytes** (architect, 2026-11-21, for
  v0.07-T04, on #0155's question). The detached start quotes the program it starts, and quotes an
  argument only when it is empty or holds a space, a tab or a character outside printable ASCII
  (its rule, #0147), so `cmd.exe` is quoted and a `.cmd`'s path without a space is not. **What a
  program MUST receive is exactly the three arguments, or, off `linux/arm64`, exactly the five**,
  and a `.cmd` or `.bat` whose path holds a space MUST still run and receive them. A check asserts
  those, never the line's quoting.

**The detached start (D48, D55; pin P12, architect, 2026-11-20, for v0.07-T01).** A provisioning
run takes about ten minutes, and MUST outlive the `create` or `get` that started it, the agent's
tool call that ran that command, and every process above them. So the driver starts it through
agentspace's detached start, which creates it with WMI's `Win32_Process.Create`, the call by which
the keeper's holder is started (D42; [keeper.md, Starting a holder](keeper.md#starting-a-holder)).
That call returns the run's process ID directly. **A run has no launch files**, no request, claim
or result file and no handshake: `provision.lock`, which the run holds for its life, is its proof
of life. What the start MUST achieve, from outside:
- **The run is outside the Job Object of the CLI and of every process above it**, as keeper.md's
  item 1 says of a holder.
- **It starts in a new process group, with a hidden console window, and its working folder is the
  home folder**, as the CLI has it, so that it never holds a worktree or a checkout open. The
  console is hidden, never absent, because the console programs the run starts (the AWS CLI, ssh)
  would otherwise each open a console window of their own; a new process group keeps a Ctrl+C
  in the CLI's console from reaching it (architect, 2026-11-20, for v0.07-T02, correcting "no
  window" after #0147's review observed it).
- **The run has no foreground owner, so Windows runs it, and every program it starts, under
  execution-speed power throttling unless each turns that off** (D161): `aws --version` took 1.71
  to 2.02 s in such a tree against 0.38 to 0.43 s by hand. The state is not inherited, so the
  operator MUST turn it off for its own process and for each program it starts
  ([operator.md, Programs it starts](operator.md#programs-it-starts)); the driver sets nothing on
  the run.
- **The driver gives the run none of the CLI's standard handles**, and so never the CLI's streams
  ([The boundary](#the-boundary); pin P14.2, architect, 2026-11-20, for v0.07-T01). The run's
  standard input, standard output and standard error are its hidden console's, and the run MUST
  NOT read its standard input, since nothing will ever write to it. A process created through
  `Win32_Process.Create` cannot be handed a file handle, so the driver MUST NOT open the host's
  `provision.log`, and passes no handle to the run.
- **The run opens `provision.log` for append itself, as its first step, and writes every line of
  its log there** ([state.md, A host's folder](state.md#a-hosts-folder); pins P4 and P14.2,
  architect, 2026-11-20, for v0.07-T01). A run that cannot open its log exits 1 and writes nothing
  else ([operator.md, provision](operator.md#provision)).
- **Before the start, after it has released `hosts.lock`, the driver makes the host's folder,
  `hosts\<project>\`, or from v0.12 `hosts\<host name>\`, `hosts\<project>.<os>-<arch>\` for a
  host off `linux/arm64` (D91; architect, 2026-11-26, for v0.12-T01, pin P12; step 2), when it
  is missing** (pin P14.2, architect, 2026-11-20, for v0.07-T01), so
  that the run can open its log there.
  - **A failure to make the folder is a start that fails** (below): the lease is `pending`, and
    nothing else changes.
  - **That folder is the one thing in a host's folder the driver ever makes.** It never makes or
    opens `provision.log`, and never makes `provision.lock`. A missing folder or lock still means
    that no run is running (step 2).
- **It inherits no handle of the CLI's**, and in particular never the lease state lock, which the
  `create` that started it still holds, or `hosts.lock`.
- **Its environment is the user's logon environment, with `USERPROFILE` set to the CLI's, and with
  each of `AGENTSPACE_STATE_DIR`, `AGENTSPACE_SSH_DIR` and `AGENTSPACE_PROXY_COMMAND` present if
  and only if the CLI had it set and not empty** (pins P15.1 and P15.2, architect, 2026-11-20, for
  v0.07-T01). A value of one of the three that the logon environment holds and the CLI did not
  have is removed. `USERPROFILE`, `AGENTSPACE_STATE_DIR` and `AGENTSPACE_SSH_DIR` name folders,
  and each is made full against the CLI's working folder, as state.md makes a relative folder full.
  `AGENTSPACE_PROXY_COMMAND` is a command line, not a folder, and is passed exactly as the CLI had
  it (pin P12, architect, 2026-11-20, for v0.07-T01). Any other variable set only in the CLI's
  environment, not in the logon environment, never reaches the run. They are what [`place_pending`](#place_pending) needs to place
  the leases in the same home, state folder and OpenSSH client folder, and with the same
  transport, as the command that started the run: `provision` builds `place_pending`'s context
  from them as the lease CLI builds its own. No other variable of the CLI's reaches the run, so
  nothing of an agent's session does.
- **At most one run is started per start**, and the start is one call that returns the run's
  process ID or fails. It never waits for the run, so that place stays well under the 30-second
  wait ([Ordering and concurrency](#ordering-and-concurrency)) and `check_pending` within its
  bound.
- **The driver never waits for the run**, and nothing it answers depends on the run's outcome: the
  lease is `pending` whether the start succeeded or not.
- **A start that fails changes nothing more, and fails nothing** (architect, 2026-11-20, for v0.07-T01): the
  record stays as step 4 wrote it, and a note of the run before is older than that start, so the next start is
  due 5 minutes later, and place still
  answers `pending`. A record that step 4 found `ready` stays `ready`, with only its
  `last_attempt_at` changed.

**From `check_pending`, the rule is the same, for the host of the request's project and the
platform stored in the lease's record at place (D91; architect, 2026-11-26, for v0.12-T01, pin
P32), with these differences:**
- **It tries `hosts.lock` once, without waiting, and when another process holds it, starts nothing
  and answers `nothing`** (pin P12, architect, 2026-11-20, for v0.07-T01). The holder is a place or a run
  acting on the registry, and `get` MUST NOT wait on it ([check_pending](#check_pending)); the
  next `get` checks again.
- **A record in state `ready` is treated as `creating` and `failed` are, by steps 2 to 5**, but
  for its `state`, which stays `ready` (pin P3, architect, 2026-11-20, for v0.07-T01): when a run
  is due, it writes only `last_attempt_at`, removing `last_success_at` in the same write, and
  starts the run, which places the lease.
- **No record, and the project is on the project list:** it adds the record, as place does, and
  goes on by the rule. **No record, and not on the list** (a registry changed by hand since the
  `create`): it does nothing, and the lease stays `pending`. `get` never makes a lease
  `unsatisfiable`. From v1.14 it answers `not_listed` there, and `not_approved` for a project on the list that
  is not approved for the platform (#0532, D197 W3).
- **It answers `started` when it started the run, one whose start had not returned within its bound
  included, and `not_started` when a run was due and it could not**: the program is not there, the record or the run's
  folder could not be written, `hosts.lock` or the run's lock could not be tried, or the start failed. A lock
  that another process holds is `nothing`, and so is a run that is not due.
- **It runs no CA check**: [`place_pending`](#place_pending) checks the CA when it places the lease
  (pin P14.1, architect, 2026-11-20, for v0.07-T01).
- **It never writes the lease state file and never calls [`place_pending`](#place_pending)**, and
  a registry or list that cannot be read is `unreadable`. **A pending lease whose
  driver is missing or unknown** starts nothing ([check_pending](#check_pending)).

**After the run.** A run whose steps before placing succeed records the host `ready`, or keeps it
`ready`, and then calls [`place_pending`](#place_pending) for the project (pin P3, architect,
2026-11-20, for v0.07-T01). A failure of that call is the run's to log, and leaves the host
`ready`; the leases it could not place stay `pending`, and the next run P2's rule allows, started
by a `get` of one of them, places them. From v0.09, `place_pending` also answers `unsatisfiable`,
with `no_capacity`, a `pending` lease that the host does not meet while a live `ready` lease of the
project holds it (D68; architect, 2026-11-23, for v0.09-T01, pin P1).
**A failed run leaves the leases `pending`, never `unsatisfiable`** (D48, D5). It records a
host that was never `ready` as `failed`, and on a host that was `ready` it logs the failed step and
leaves it `ready`. Once 5 minutes have passed since its last start, or from v1.20 1 minute when AWS had no host free
for it, the run is started again: for a
host that is not `ready`, by a later `create` or `get` of the project, and for a `ready` one, by a
later `get` of a lease that is still `pending`. A caller that gives up releases the lease, and the
host is kept (D25). **The driver never removes a host or its record**: from v0.12-T06 only a
person's `agentspace-operator retire`, or the architect's with Terry's yes for that host, removes
one (D104, D128; [operator.md, retire](operator.md#retire)).

**A run that placed everything records its success, and the next start is then at once** (D77;
architect, 2026-11-24, for v0.10-T01, pins P22 and P23):
- **A run has succeeded only when `place_pending` returned without error and placed or answered
  every `pending` lease it found**: none failed (`place failed lease=<id>`) and none was left for a
  later run (`place left lease=<id>`) ([operator.md, provision](operator.md#provision), step 9).
  Only then does the
  run write the host's `last_success_at`, the time it ended
  ([operator.md, provision](operator.md#provision), step 9's end), after `place_pending` returns
  and before the run's last step, with `provision.lock` still held, under `hosts.lock` alone. A
  run whose placing failed as a whole, or failed or left a lease, writes none and still exits 0,
  so the 5 minutes hold: counting it as a success would make every `get` of that stranded lease
  start a run at once, the loop D48's spacing exists to prevent.
- **A failed write of `last_success_at` changes nothing else**: the run logs it and exits as it
  would have, so the next start waits 5 minutes, as after a failed run.
- **A residual, accepted** (pin P22): a `pending` record of a size the driver does not know is
  invisible to `place_pending`, which neither places nor answers it, so a run that placed
  everything else still succeeds and that lease still waits 5 minutes for each start.
- **A lease created after `place_pending`'s last re-read of the lease state file, and before the
  run exits, finds `provision.lock` held, and waits for a `get`** (architect, 2026-11-24, for
  v0.10-T01, pin P31), as it did before v0.10. The run that has just succeeded does not place it,
  and no start is due while the run holds its lock; the `get` that comes after the run exits
  starts a run at once, since the success is recorded.

### A resizing run

**From v0.09 a resize is D48's provisioning run, `provision -Host <project>`, and nothing else**
(D68, as D71 changed it), with `-Platform <platform>` from v0.12 for a host off `linux/arm64`
([Starting a provisioning run](#starting-a-provisioning-run), the operator program). There is no
resizing command and no resizing argument: the run that makes a host, or runs its steps again on a
`ready` host, also gives the host its type. Its steps are
[operator.md, provision](operator.md#provision)'s, and this section says only what the EC2
driver's functions decide in it. **Every step below MUST count only leases on the run's named host** (D259 H10).
A live lease on another host of this project holds nothing back.

**At its deploy step, the run finds its type itself, from the lease state file, in five steps**
(D68's change notes, D71; architect, 2026-11-23, for v0.09-T01, pin P26, which replaces pin P13's
read of the file without a lock). The run holds its `provision.lock` throughout, and takes the
other two locks in [the lock order](#lock-order): the lease state lock, then `hosts.lock`
([state.md, The order of the locks](state.md#the-order-of-the-locks)). [operator.md,
provision](operator.md#provision) owns the step, its failures and its log lines; this section
states what the driver's functions decide in it, and what place sees of it:
1. **It takes the lease state lock, then `hosts.lock`**, waiting for each as a changing lease
   command does ([state.md, The lease state lock](state.md#the-lease-state-lock); [state.md, The
   host registry lock](state.md#the-host-registry-lock)). The lease state lock is the one of the
   state folder its environment names, as [`place_pending`](#place_pending)'s is
   ([The detached start](#starting-a-provisioning-run); a run by hand uses its own environment's).
2. **It removes the record's `instance_type` and writes the registry, then releases
   `hosts.lock`**, whether it will pass a type or none. From here until step 5 writes the type, a
   place finds the record with no type and answers `pending`
   ([On a `ready` host](#on-a-ready-host), row 2).
3. **It reads the lease state file, under the lease state lock still held, and decides its
   type**, writing nothing to the file:
   - **When a live `ready` lease of the project on the run's platform exists**, by the reading's
     time and the words of [On a `ready` host](#on-a-ready-host), **it passes no `InstanceType`**,
     whatever `resize_target_on` would give (D68; architect, 2026-11-23, for v0.09-T01, pin P2(a); D91). So the
     stack's change set holds no resize and the host is not stopped, and step 5 records the type
     it reads back. [`place_pending`](#place_pending) then places or refuses each `pending` lease
     by that type (pin P1). Such a lease can hold the host when the record had no type the map
     holds, as across v0.09's install ([On a `ready` host](#on-a-ready-host), row 2), and for a
     run started by hand.
   - **Otherwise it gives the type `resize_target_on(<the records>, <project>, <platform>)`
     returns**, with the run's project and platform, the type in the platform's column of the
     largest size among the project's `pending` leases on that platform that a run would place, or
     from v1.15 on `windows/amd64` the smallest type that meets every one of them, of a GPU's when one of them asks
     for a GPU (D206 G4f)
     ([Sizes and instance types](#sizes-and-instance-types)), **or none when it returns none**.
     For `linux/arm64` that is `resize_target(<the records>, <project>)`, which v0.09's run calls.
     This holds for a run that makes a host as for one that runs again on a `ready` host: a host
     that is `creating` or `failed` is made at the size of the project's largest `pending` lease
     (D66's last row; D68), and has no live `ready` lease, since its record was never `ready`.
   - **A missing lease state file counts as no leases.**
   - **A lease state file that cannot be read or does not validate fails the step before any call
     to AWS, with the type already removed by step 2**, which costs one run: the leases stay
     `pending`, and the run fails as a failed deploy step does. The run MUST NOT change a host's
     type on a reading it could not make, since it could not tell whether a live lease holds the
     host, as the guard MUST NOT take such a file for "no live lease" ([state.md, Live leases and
     the lease horizon](state.md#live-leases-and-the-lease-horizon)).
4. **It releases the lease state lock, and only then calls AWS.** Giving a type means passing it
   to the stack's deploy as its `InstanceType`, and giving none means passing none, so that an
   existing stack keeps its type, as a run before v0.09 always did, and a stack the deploy creates
   takes what [operator.md, deploy](operator.md#deploy) gives a new host's stack. **From v0.12 a
   new host's default type is one that meets its platform's default size**, `m9g.xlarge` on
   `linux/arm64`, `m8a.xlarge` on `linux/amd64` (architect, 2026-11-26, for v0.12-T01, pin
   P41), each `m`'s own type until v1.16 and with twice its memory since (D217 M1), and from v1.15 `m8a.4xlarge` on `windows/amd64`, which had `m8a.xlarge` until then (D206 G4b), so giving none never puts another column's type on a host. A type equal to
   the host's own changes nothing on the stack. The run's command line never carries it. **From
   v1.15 the deploy step of a run that gives a GPU type to a host whose stack exists first asks
   whether the host's zone offers it**, and with a zone that does not, changes nothing, answers that
   model's leases and fails ([Unsatisfiable requests](#unsatisfiable-requests); D206 G6).
   **From v1.22 the same check applies to a non-GPU NVMe target** (D257 F4). If the host's zone lacks
   that type, or no eligible zone offers it for a new host, the driver MUST answer only the waiting non-GPU
   scratch requests with `no_capacity`, naming an existing host's zone. Ordinary requests stay pending.
   A run that checked only ordinary types MUST leave a later scratch request for the next run.
5. **Once the stack's deploy has succeeded, it writes the type `describe-stacks` reads back** as
   the record's `instance_type`, under `hosts.lock`, holding no lock during the AWS calls but
   the run's `provision.lock` (D67, D71; architect, 2026-11-23, for v0.09-T01, pins P11, P23 and
   P34; [state.md, The host
   registry](state.md#the-host-registry)). It does so on every run, whether it passed a type or
   none, so each host's first run after v0.09's install records its type, whether or not it
   changed it (D67).

**Why the order closes the race** (pin P26). A `create` holds the lease state lock for its whole
place ([Ordering and concurrency](#ordering-and-concurrency)), so it is either wholly before step 1
or wholly after it. **Wholly before**, its `ready` lease is in the file step 3 reads, and the run
does not resize the host under it. **Wholly after**, it finds the record with no type and answers
`pending` by row 2 of [On a `ready` host](#on-a-ready-host), until step 5 writes the type the
host then has. A read of the file without the lock, before the type's removal, would leave a gap
between them: a `pending` lease released and a new lease placed `ready` at the record's old type
inside it would be cut by the resize (D68's change notes).

- **From v1.19 a resize of a host whose size alone has changed is the deploy, start and wait, record and `place_pending`,
  and nothing else** (#0648, D244 B4; [operator.md, A changed size](operator.md#a-changed-size)). **A host that gets a GPU, loses it or changes its
  model gets provision's steps entire**, and so does every other host that a quick start would not do for (D160 L2, D162): deploy, start and wait,
  the set-up, the GPU's setup on a host that has one (from v1.15, D206 N3), record, and `place_pending`, as a full
  run on a `ready` host does,
  each step safe to repeat. Until v1.19 every resize was a full run (D71, changing D68's probe); D70's
  checks record the time that took.
- **A run never takes a `ready` host out of `ready`** (D48): a resize keeps the record `ready`
  throughout. **A run's deploy step that fails or is killed after step 2 leaves the record with no
  type, by design** (architect, 2026-11-23, for v0.09-T01, pin P30), whether it passed a type or
  none, and so does a read-back that fails or is malformed (pin P11). This changes D68's "a failed
  deploy leaves the type it had": a killed client's deploy goes on running on AWS's side, so a
  kept type could be larger than the host. The failure is logged in `provision.log`, **with the
  leases `pending`** for the next run (D68), which a `get` of one of them starts under the 5-minute
  rule; a record left with no type answers a new lease by row 2 of
  [On a `ready` host](#on-a-ready-host), and its next run records the type, which costs one run.
  A person's deploy that passes no `InstanceType` and whose stack deploy fails, before any
  read-back, keeps the type, since it is not a run's deploy step and removed nothing; one whose
  read-back fails or is malformed removes it, as every deploy's does
  ([Sizes and instance types](#sizes-and-instance-types); pin P30).
- **The type is read once, at the deploy step.** A `pending` lease that arrives after that read,
  and that the resized host does not meet, is not met by this run: its
  [`place_pending`](#place_pending) answers it `unsatisfiable` when a live `ready` lease then holds
  the host, and otherwise leaves it `pending` for the next run, which resizes the host to it (D68;
  pin P1).
- **The guard and the idle check meet a resize as they meet any provisioning run** (D68), by rules
  that are not this page's. **The guard MUST NOT stop a host while its run holds `provision.lock`**
  ([operator.md, guard](operator.md#guard); D56), which covers every step of a resize. Outside the
  lock, the `pending` lease that started the run explains the host, and the horizon of a host
  whose project's only live leases on its platform are `pending` is the reading's time (architect,
  2026-11-26, for v0.12-T01, pin P29)
  ([state.md, Live leases and the lease horizon](state.md#live-leases-and-the-lease-horizon)), so
  neither the guard nor the horizon power-off stops a host that waits on its resize. **The stop and
  start a resize makes is the stack's, not the guard's**: a boot clears the host's lease horizon,
  the next guard run sends it again, and the idle check keeps D11's idle rule until then (480
  minutes since D137, 60 before)
  ([operator.md, The idle check and the lease
  horizon](operator.md#the-idle-check-and-the-lease-horizon)).
  A host that a run leaves running and that no lease ends up holding is stopped by the guard a
  grace later, as any unexplained host is (D56).

### place_pending

**Places every `pending` lease of one project that its host meets, once the host is `ready`: the
transition lease-api.md names "`pending` to `ready`, by agentspace, when placement finishes"**
(D48; card #0143). **From v0.09 it places only the leases the host meets, and answers
`unsatisfiable`, with `no_capacity`, a lease the host does not meet while a live `ready` lease of
the project holds the host**, lease-api.md's transition from `pending` to `unsatisfiable` by the
same words (D68). It is a
library call of the EC2 driver, made by every provisioning run that succeeds, as its last step,
after it has recorded the host `ready` or kept it `ready` (pin P3, architect, 2026-11-20, for
v0.07-T01; [operator.md, provision](operator.md#provision)), and not a boundary operation: the
lease CLI never calls it, and neither does [`check_pending`](#check_pending).

**The run MUST place only its own host's leases** (D259 H10). A `pending` lease of another
host, even of this same project on this same platform, is left for its own host's run.

**From v1.15 a run that cannot set up the host's GPU while another lease is `ready` there calls
`place_plain_keyed` in its place** (D206 N3), so that such a run still places the plain leases, those
that ask for no GPU. It takes the same steps for those leases alone. It MUST pass over every lease
that asks for a GPU, at step 2 and at step 3: that lease's record is left byte for byte, and the
result does not name it.

**Fast scratch counts as a disk for this check** (D257 F6). The waiting list for each such lease MUST end with
one entry named `fast-scratch`, of 0 GiB and no IOPS or throughput, even with four ordinary disks. This entry
exists only in the handoff to the run. Only the run can confirm that the disk is ready.

**From v1.16 it passes over a lease that asks for a disk until the run says that its disks are there** (#0609; D217 K3).
The run gives the call the IDs of the leases whose disks it has seen on the host, none at first, and step 2 passes over
every other lease that the host meets and that asks for a disk: it is left byte for byte, and the result names it as
waiting, with its disks, in the file's order. The run then makes those disks, holding no lock but its own, and calls
again ([operator.md, A lease's disks](operator.md#a-leases-disks)). `place_plain_keyed` does the same. Step 3 judges such a
lease as any other. **`refuse_disks_keyed` answers one that can never have its disks** `unsatisfiable`, with exactly one
reason, `unsupported_disk`, by step 3.4's own steps.

**Its inputs:** the project, normalized; from v0.12 the platform, normalized, the run's own,
`linux/arm64` when the run had no `-Platform` (architect, 2026-11-26, for v0.12-T01, pin P9); and the home folder, state folder, OpenSSH client folder,
transport override and system folder, which the calling program reads from its own environment as
the lease CLI reads them ([lease-api.md](lease-api.md#environment); [state.md, The home
folder](state.md#the-home-folder)), and so, in a run the driver started, as the command that
started it had them ([The detached start](#starting-a-provisioning-run)). The driver's context
carries the state folder for it, as the code's `state_dir` (pin P12, architect, 2026-11-20, for
v0.07-T01, a code pin committed before T03). The default transport's program is found in the
folder the calling program's own executable runs from, as the CLI finds it
([How it is reached](#how-it-is-reached); [state.md, The alias file](state.md#the-alias-file), D8;
pin P15.4, architect, 2026-11-20, for v0.07-T01). In a run, that is `agentspace-operator.exe`'s
folder, which D37 puts beside the CLI and the ProxyCommand program. **When the program is not
there, `place_pending` fails that lease as `create` would** (step 5 of
[How it places a lease](#how-it-places-a-lease)), and the lease stays `pending`. A transport
override, the CLI's `AGENTSPACE_PROXY_COMMAND` when it had it set, replaces the whole line, and
the program is then not looked for. **A stand-in that `AGENTSPACE_PROVISION_CMD` names never
calls `place_pending`.**

**It places only the leases of the state folder it is given.** A `pending` lease in a state
folder other than the one whose command started the run is placed only by a later run started
from its own folder, by a `create` or `get` that names that folder.

**What it does, in order:**
1. **Reads the project's host record on the platform**, found as place finds it
   ([Where it places a lease](#where-it-places-a-lease)), holding `hosts.lock` for that read alone, and no lease
   state lock, as [the lock order](#lock-order) allows. A registry that cannot be read, or whose
   lock cannot be had within its 30 seconds, fails the call, and every lease stays `pending`.
   **A record that is not `ready`, or none, places nothing**, and the call succeeds. **From v0.09
   it keeps the record's `instance_type`**, or that there is none, for the whole call: the run
   that calls it holds `provision.lock` and has already recorded the type its deploy step set
   ([A resizing run](#a-resizing-run)).
2. **Places the project's `pending` leases that the host meets one at a time, each in a hold of its
   own of the lease state lock** (pin P14.4, architect, 2026-11-20, for v0.07-T01), so that no
   hold spans several placements, and a `create`, `renew` or `release` waits behind one placement
   at most. For each lease in turn:
   1. **Takes the lease state lock**, and waits for it as a changing lease command does, up to 30
      seconds ([state.md, The lease state lock](state.md#the-lease-state-lock)). One it cannot
      take fails the call, and every lease not yet placed stays `pending`.
   2. **Reads the lease state file again**, as every lease command does, so a lease released or
      changed since the last hold is seen as it now stands. One that cannot be read, or does not
      validate, fails the call: it releases the lock, and changes nothing more.
   3. **Picks the first record, in the file's order, whose stored state is `pending`, whose
      `project` is the project, from v0.12 whose `platform` is the platform, compared exactly,
      whose `driver` is this driver's name, that this call has not
      tried yet, and, from v0.09, whose `size` the host meets**, `meets_on(<platform>,
      <instance_type>, <size>)`, and from v1.15 `meets_lease_on` with the GPU and the class the lease asks
      for (D206 G5, G4c), and from v1.16 its memory (D217 M2), with the type step 1 read ([Sizes and instance types](#sizes-and-instance-types)). When
      there is none, it releases the lock and goes on to step 3. A record with no
      `instance_type` in step 1 meets nothing, so step 2 then places nothing.
   4. **Removes that lease's leftover credential files first** (pin P14.5, architect, 2026-11-20, for v0.07-T01): a
      key, certificate or alias file for its ID, removed as release removes them
      ([Release a lease](#release-a-lease)), ending nothing and logging nothing
      ([The order of a release](#the-order-of-a-release), "For which leases"). A `pending` lease
      has none by contract, so any there can only be a placement's that was killed part way. A
      removal that fails, a foreign file at the alias's place among them, is a failure of this
      lease.
   5. **Issues the lease's credential and alias** by steps 2 to 5 of
      [How it places a lease](#how-it-places-a-lease): the CA check, the key, the certificate and
      the alias, with the record's lease ID, project and platform, its `ttl_seconds` as the TTL,
      the platform's login user, and the host's key lines
      ([Where it places a lease](#where-it-places-a-lease)). **A CA that fails its
      check fails this lease** (pin P14.1, architect, 2026-11-20, for v0.07-T01), and MUST NOT be created.
   6. **Writes the lease state file with that record `ready`**: it adds `expires_at`, the
      certificate's valid-before time, and `ssh`, the alias and the platform's login user,
      `ubuntu`, or `agent` on `windows/amd64` (architect, 2026-11-26, for v0.12-T01, pin P19), and changes no other member, `created_at`,
      `ttl_seconds`, `platform` and `driver` included. The file is checked against
      its schema before the write, and replaced atomically, as every write of it is
      ([state.md](state.md#the-lease-state-file)). One write per lease (architect, 2026-11-20, for v0.07-T01), so
      that a failure costs only that lease. **From v1.0-T00, once that write succeeded, it writes
      the project's stable alias for the platform in the same hold**, by
      [state.md, A project's stable alias](state.md#a-projects-stable-alias) (D118), and names a
      failed write in its result; that failure leaves the lease placed. **From v1.13 that write reads
      the project list once**, without the host registry lock, for the number of the name a session
      connects to, and a list it cannot read fails nothing (D194).
   7. **A failure at step 4, 5 or 6 leaves that lease `pending`**, with every file this call made
      for it removed as a failed place removes them ([Place a lease](#place-a-lease)), and is
      named in the call's result for the run's log. When the write fails, the driver removes the
      lease's files as release removes them, ending nothing and logging nothing
      ([The order of a release](#the-order-of-a-release), "For which leases").
   8. **Releases the lease state lock**, and goes on to the next lease.
3. **From v0.09, answers the project's `pending` leases that the host does not meet, one at a time,
   each in a hold of its own of the lease state lock** (D68; architect, 2026-11-23, for v0.09-T01,
   pin P1). `place_pending` answers them itself, at the run's end, after step 2 has placed every
   lease the host meets, so that whether a lease is refused never depends on its place in the
   file. For each lease in turn:
   1. **Takes the lease state lock**, as step 2.1 does. One it cannot take fails the call, and every
      lease not yet answered stays `pending`.
   2. **Reads the lease state file again**, as step 2.2 does, and fails the call the same way.
   3. **Picks the first record, in the file's order, whose stored state is `pending`, whose
      `project` is the project, from v0.12 whose `platform` is the platform, whose `driver` is
      this driver's name, whose `size` is in `SIZES`,
      that the host does not meet, and that this step has not judged yet.** When there is none, it
      releases the lock, and the call is done. A record whose `size` is not in `SIZES`, which only
      a hand edit makes, is neither placed nor answered, and stays `pending` until it is released:
      answering it `no_capacity` would name capacity for a size no backend supports. It is not a
      lease a run would place, so it holds no new lease of the project `pending` and sets no type
      (D66; architect, 2026-11-23, for v0.09-T01, pin P20; [On a `ready` host](#on-a-ready-host),
      row 1). **From v1.15 a record at a size with no type on the platform is treated the same way**: one
      with no GPU at a size the platform's column has no type for, which a build from before D206 G4b
      could leave at `s`, `m` or `l` on `windows/amd64`, and one that asks for a GPU or a class
      at a size with no type for it (D206 G4b, G4c, G5).
   4. **Decides by the file it has just read, at a reading's time taken in this hold:**
      - **When a live `ready` lease of the project on the platform exists**, by the words of
        [On a `ready` host](#on-a-ready-host), **and the record step 1 read holds a type the map
        holds in the platform's column**, the lease is answered: it removes the lease's
        leftover credential files first, as step 2.4 does, ending nothing and logging nothing
        (architect, 2026-11-23, for v0.09-T01, pin P21), and then writes the record
        `unsatisfiable`, with `reasons` holding exactly one reason, code `no_capacity`, with the
        message of [On a `ready` host](#on-a-ready-host) that place would give, byte for byte, for
        the lease's project, its `size` and, from v1.15, its `gpu` and its `class`, and from v1.16 its `memory_gib`. It adds `reasons` and changes `state`, and no other member, `created_at`,
        `platform`, `size`, `ttl_seconds` and `driver` included; the file is checked against its schema and
        replaced atomically, as every write of it is ([state.md, The lease state
        file](state.md#the-lease-state-file)). A removal or a write that fails leaves the lease
        `pending`, and is named in the call's result as step 2.7's failures are.
      - **Otherwise** the lease is left `pending`, written nothing, and named in the call's result
        as left for the next run, which, with no live `ready` lease holding the host, gives it the
        type the `pending` leases ask for ([A resizing run](#a-resizing-run)).
      - **A record with no `instance_type`, or with one the map does not hold, is not known to be
        smaller than any lease, so its unmet leases are left, never answered**, whatever leases
        hold the host (architect, 2026-11-23, for v0.09-T03, pin P40; D66's change: no lease is
        refused only because its host's type was not recorded). It arises when a run's read-back
        failed, and the next run, which records the type, decides them.
      - **A lease step 2 has just placed `ready` holds the host for this step** (pin P41): it is a
        live `ready` lease of the project in the file this step reads, so an unmet lease is
        answered beside it.
   5. **Releases the lease state lock**, and goes on to the next lease.

- **A lease's TTL starts when it becomes `ready`** (D48): its `expires_at` is its certificate's
  valid-before time, so the time it spent `pending` costs its caller none of it.
- **Every other record is left as it was**: a lease released while it was `pending`, another
  project's, the project's on another platform, and another driver's.
- **The call itself answers `unsatisfiable` only at step 3, only with `no_capacity`, and only for a lease its
  host, at a type the map holds, does not meet while a live `ready` lease of the project holds the
  host** (D68; pin P40; architect,
  2026-11-23, for v0.09-T01, pin P1). This is the one exception to v0.07's rule that it never
  answers `unsatisfiable`. It starts nothing, makes no call to AWS, and never writes the host
  registry. **A failed run never calls
  it**, so a failed run still leaves every lease `pending` (D48).
- **Its result, to the run that called it,** names each lease it placed by ID, each it could
  not by ID with the failure's message, and, from v0.09, each it answered `unsatisfiable` by ID
  and each it left `pending` for the next run by ID, for the run's log, whose lines are
  [operator.md, provision](operator.md#provision)'s. A refused lease's reason and its message are
  in the lease's record, and its log line carries no reason field (architect, 2026-11-23, for
  v0.09-T01, pin P37). Each message meets
  [Failure](#failure)'s rules. The call as a whole fails only at step 1, or at the lock or read of
  step 2 or step 3; a lease it placed or answered before such a failure stays as it was written.
- **A lease it places is like one place made `ready`**: renew, release, the keeper and the
  ProxyCommand treat the two alike.
- **A failure of the call is the run's to log, and leaves the host `ready`** (pin P3, architect,
  2026-11-20, for v0.07-T01). A lease it could not place stays `pending` until a later run places
  it, or its caller releases it. That run is started by the next `get` of the lease that P2's rule
  allows ([Starting a provisioning run](#starting-a-provisioning-run), from `check_pending`), or by
  a person with `provision -Host <project>`. So no such lease is stranded.

### Lock order

**Three locks are waited for, always in this order: a host's `provision.lock`, then the lease state
lock, then `hosts.lock`** (pin P10, architect, 2026-11-20, for v0.07-T01). A program that holds a
later lock MUST NOT wait for an earlier one, so no two programs ever wait on each other.
- **A try without waiting is outside the order**, and cannot deadlock: place, holding the lease
  state lock and `hosts.lock`, MAY try a host's `provision.lock` without waiting, and releases it
  at once if it took it ([Starting a provisioning run](#starting-a-provisioning-run), step 2), only
  to decide whether a run is due: from v0.09 its choice of row on a `ready` host tries no lock
  ([On a `ready` host](#on-a-ready-host), row 3; architect, 2026-11-23, for v0.09-T01, pin P26;
  from v1.05 rows 3a and 3b, D153 F1), and a row that starts a run, 3b among them, tries it only
  as step 2 does for any `pending` answer.
  `check_pending`, holding `hosts.lock` alone, MAY try it the same way.
- **From v0.09, place reads the lease state file while it holds the lease state lock and
  `hosts.lock`**, the first held by the CLI, its caller, and takes no lock for that read
  ([On a `ready` host](#on-a-ready-host)). Reading a file is not taking a lock, so the order is
  unchanged: the driver MUST NOT open `leases.lock` itself, which its own process already holds.
- **`hosts.lock` follows the lease state lock's rules** ([state.md, The lease state
  lock](state.md#the-lease-state-lock)): the open handle is the lock, the file is never deleted,
  and a lock held by another process is waited for up to 30 seconds. **The one exception is
  `check_pending`, which tries it once without waiting** (pin P12, architect, 2026-11-20, for
  v0.07-T01).
- **`provision.lock` is taken without waiting by every program**, but for the end of a run and `down -Unleased`, which try it for
  up to a second from v1.20 ([operator.md, down](operator.md#down)), and a run holds it for its life
  ([state.md, A host's folder](state.md#a-hosts-folder)). From v0.09 a person's `deploy` of the host
  holds it for its life too ([operator.md, deploy](operator.md#deploy); architect, 2026-11-23, for
  v0.09-T01, pin P34), so the driver finds it held then as it does during a run, and starts nothing.
- **From v0.12 each host has its own `provision.lock`, in its own folder** (D91;
  [Starting a provisioning run](#starting-a-provisioning-run), step 2), so a project's hosts on two
  platforms have two locks. Place and `check_pending` try only the lease's host's, and a run holds
  only its own host's: no program of this page holds two hosts' `provision.lock` at once or waits
  for one while it holds another. Two runs for two hosts of one project run at once, as runs for
  two projects do, and meet only at the lease state lock and `hosts.lock`, in the order above.
- **A run ends in this order:** under `hosts.lock` alone it records the host `ready`, or keeps it
  `ready`, with the instance ID it learned, and releases that lock; it then calls
  [`place_pending`](#place_pending), which takes `hosts.lock` alone for its read of the host
  record, and then the lease state lock once per lease, in its step 2 and, from v0.09, its step 3;
  it holds `provision.lock` throughout. `place_pending` reads the lease state file again in each
  hold, so a lease released meanwhile is never placed or answered. **From v0.10, once
  `place_pending` has returned, a run that succeeded writes `last_success_at` under `hosts.lock`
  alone** ([After the run](#starting-a-provisioning-run), "A run that placed everything records its
  success"; architect, 2026-11-24, for v0.10-T01, pin P23), still holding `provision.lock` and no
  lease state lock, and then ends.
- **From v0.09, a run's deploy step takes the lease state lock, then `hosts.lock`, in this
  order** ([A resizing run](#a-resizing-run), steps 1 to 4; architect, 2026-11-23, for v0.09-T01,
  pin P26, which replaces pin P13's read without a lock). It removes the host's `instance_type`
  and writes the registry, releases `hosts.lock`, reads the lease state file under the lease state
  lock still held and decides its type, and releases the lease state lock before any call to AWS.
  It holds no lock of this page during the AWS calls, and its write of the type after the deploy
  is under `hosts.lock` alone (D67, D71; pin P11; [operator.md, provision](operator.md#provision);
  [state.md, The order of the locks](state.md#the-order-of-the-locks)), as its write of the
  instance ID is. Holding `provision.lock`, it waits for the two later locks only in the order,
  so the order is kept.
- **So a run, from v0.09, takes its locks in this order:** `provision.lock` for its life;
  `hosts.lock` alone to record its start; at its deploy step, the lease state lock, then
  `hosts.lock` within it to remove the type, released before the read, then the lease state lock
  alone for the read of the lease state file; none during the deploy and the read-back;
  `hosts.lock` alone to record the type, and the instance ID, after the deploy; `hosts.lock` alone
  to record `ready`; then `place_pending`'s `hosts.lock` alone and its lease state lock once per
  lease; and, from v0.10, `hosts.lock` alone to record the success. Besides `provision.lock`, it holds at most two locks of this page at a time, and both
  only at its deploy step's start. How [operator.md, provision](operator.md#provision) groups its
  own writes of the record under `hosts.lock` is that page's, within this order.

### Renew and release

**Renew** checks the CA, signs a copy of the lease's public key under a temporary name inside the
lease's folder, and then moves the new certificate over the old one, so the old certificate stays
until the new one exists. The temporary files are removed whatever happens. It does not touch the
alias.

**Release**, from v0.08, checks in its check step that the alias file, if there is one, belongs to
this lease. Its release step checks that again, ends the alias's clients on the laptop, removes
the alias file, ends any client of the alias again, from v0.10 ends them again while the walk
before ended a client (D59, as changed for v0.10-T03), which from v0.12 is a backstop, since one
walk ends a chain of any depth (D99), logs all its walks' counts in one line, and
then removes the lease's whole folder
([Ending a lease's connections](#ending-a-leases-connections)). If the alias file belongs to
another lease or to none, either step fails, ends nothing, logs nothing and deletes nothing. If it
is absent, release goes on, and still walks for the alias's clients at least twice.
It runs no CA check. **It starts no program of its own, and from v1.05 asks one stop after the release
step that succeeded, when no live lease of the project on the platform is left and the host's
record is `ready`** ([The last release's stop](#the-last-releases-stop)). It does not touch the
OpenSSH client configuration, and it tells the lease's host nothing (D59): the stop is the
operator's `down -Unleased`, started on the laptop.

**Both are the same for a lease on any host** (D48), **and from v0.12 on any platform**: neither
reads the project list (the lease CLI's write of the project's stable alias beside them does, and is not
the driver's: [state.md, A project's stable alias](state.md#a-projects-stable-alias), D194), neither
starts a provisioning run, and a lease that
[`place_pending`](#place_pending) placed is renewed and released as one place made `ready`.
Release needs no platform: the alias is built from the project and the lease ID alone, on every
platform (architect, 2026-11-26, for v0.12-T01, pin P7). Renew signs the new certificate for the
platform's login user, from the platform stored in the lease's record, which its request carries
([Renew a lease](#renew-a-lease); D95; architect, 2026-11-26, for v0.12-T01, pins P19 and P25),
so a Windows lease's renewed certificate names `agent`, as its first did. **Release reads the host
registry once, from v1.05, for the stop's hint alone** ([The last release's stop](#the-last-releases-stop),
D158 U1), and renew reads it never.

### Ending a lease's connections

**From v0.08, the EC2 driver's release ends the alias's clients on the laptop before it deletes the
alias, and again after, once or, from v0.10, more times** (D59 and its changes, among them D59 as
changed for v0.10-T03; D63; card #0064; [The order of a release](#the-order-of-a-release)). Each
time it calls `end_alias_clients(<alias>)` of the crate `agentspace-connections` (D63), which
returns a `Result<usize>` and, from v1.08, when it looked ([The count](#the-count); D172 K11,
#0472) and, from v1.20, what it may have left running (D252 A15, #0684), and it logs what the calls returned in one line. `<alias>`
is the lease's alias, `agentspace-<project>-<first 8 hex digits of the lease ID>`
([lease-api.md, Fields](lease-api.md#fields)), built from the request's project and normalized
lease ID, as release builds it to find the alias file.

**Why it exists** (D59): until v0.08 a released lease's connections stayed open until the host
stopped or its sshd dropped them (#0064), so a lease given back still held sessions on its host.
Every client of a lease is on the laptop today (D8): the Claude desktop app's connections, a
person's `ssh`, and the keeper's holder. Ending them there needs no call to the host, so a release
stays laptop-local and works on a stopped host (D59). **The host's sshd drops the far end of each
ended connection on its own**, within about 90 seconds, by the `ClientAlive` bound every host has
(D59), since the Session Manager tunnel never passes a client's close on.

#### The order of a release

**When a host releases or resizes a lease on itself (#0738), the driver MUST skip every client walk**
in step 3. The caller and the lease MUST match by project, platform and host, including the default
host of an older record. The holder that carries the answer can itself be a client of the alias.
Both owner checks, the deletion order and the rules for starting a stop or a provisioning run still
apply. Step 3 logs `Ended 0 of the lease's connections. The host asked for its own release or resize and needs the connection for the answer.`
There is no `last-look`. A request from the laptop or a different host still makes the usual walks.

**All of it under the lease state lock, in this order** (D59 and its change for v0.08-T01;
architect, 2026-11-21, for v0.08-T01, pin P23):
1. **The CLI asks the driver's check step**, which checks the alias file's owner mark
   ([Release a lease](#release-a-lease);
   [state.md, Release, and what it leaves](state.md#release-and-what-it-leaves), step 1). An
   alias file of another lease or of none fails the release with `internal`, as before v0.08, and
   **the release MUST NOT end, log or delete anything**.
2. **The CLI writes the record `released`**, unless it is already.
3. **The CLI asks the driver's release step.** It checks the owner mark again, as step 1 did, and
   a mark that now fails fails the release with `internal`, with nothing ended, logged or deleted,
   and the record left `released`. Otherwise, in this order:
   1. **The first walk:** it ends the alias's clients, by the rules below, with one call of
      `end_alias_clients`.
   2. **It deletes the alias file**, as before v0.08 ([Release a lease](#release-a-lease);
      [state.md](state.md#release-and-what-it-leaves)). An alias file that is absent is a success.
   3. **The second walk:** it ends the alias's clients again, by the same rules, with a second
      call of `end_alias_clients`. It runs whether or not the alias file's deletion succeeded.
   4. **Further walks, from v0.10:** while the walk before ended at least one client, it MUST walk
      again, one call of `end_alias_clients` each, and stop at the first walk that ends none or
      cannot read the process list, at six walks in all, or once 10 seconds have passed since the
      first walk started (D59, as changed for v0.10-T03;
      [Release a lease](#release-a-lease), #0196). A release whose second walk ends none makes two
      walks, as before v0.10. **From v0.12 they are a backstop** (D99): the walk that ends the top
      of a chain of clients ends the whole chain ([Each with its tree](#each-with-its-tree), #0228).
   5. **It appends one line to `release.log`**, which counts all its walks
      ([Where the count is logged](#where-the-count-is-logged)).
4. **The release step then deletes the lease's folder**, as before v0.08, when the alias file's
   deletion succeeded. The alias file MUST NOT be deleted after the folder, so that an alias never
   points at a key that is gone: a release whose alias file could not be deleted deletes nothing
   more.

- **A failure at step 2 fails the release with `internal`**, as any failed write of the records
  does: no release step is asked, so nothing is ended, logged or deleted.
- **A failed deletion, of the alias file at step 3 or of the folder at step 4, fails the release
  with `internal`, as before, and the clients the walks ended stay ended**
  ([lease-api.md, Concurrency and atomicity](lease-api.md#concurrency-and-atomicity)). A failed
  alias deletion still has its second walk, its further walks and its line. A retried release runs
  step 3 again, and ends any client that has appeared since.
- **Ending the clients never fails the release**, whatever any call of `end_alias_clients`
  returns ([What cannot be ended](#what-cannot-be-ended)); only the checks of the owner mark and
  the deletions can.
- **The release's document is unchanged** (D59; contract v0): the count and every failure of
  any walk are logged, and reach neither its standard output, nor its standard error, nor its
  exit code.

**Why the clients go first, why there is a second walk, and why there can be more** (D59's change
for v0.08-T01; architect, 2026-11-21, for v0.08-T01, pin P23; D59, as changed for v0.10-T03). The
clients are ended before the alias file is deleted so that the release reaches every connection
the alias had before its credential goes: a client is found by the alias in its command line, and
the alias and key are what let it connect. **The first walk alone would leave a window**, from a
client's end to the alias file's deletion, up to the first walk's 10 seconds, in which a client
that reconnects by itself, the desktop app's most likely, can come back through the alias while
the credential still exists. **The second walk narrows it:** it runs once the alias file is gone,
so it ends any client that came back through the alias while the first walk ran. **It does not
close it:** deleting the alias file does not stop every client from coming back, since the
desktop app can start the alias's `agentspace-ssh-proxy.exe` from its own `proxy-command.txt`
after the file is gone, and a client started after the last walk read the process list is outside
what a release claims ([Release a lease](#release-a-lease), #0229). **From v0.11 the ProxyCommand
closes it from the laptop's side**: a ProxyCommand such a client starts after the CLI recorded the
lease `released` is refused, and opens no tunnel
([operator.md, A lease that is not ready (#0229)](operator.md#a-lease-that-is-not-ready-0229);
architect, 2026-11-25, for v0.11-T01, pins P21 and P22). The walks still end every client that was
running, as above. **The further walks** ended, from v0.10, a
client that no walk before could reach: one below a program that has exited while the client above
it still holds that program, which is in no client's tree and, until v0.12, was not counted on its
own while the client above ran ([Each with its tree](#each-with-its-tree), #0196). **From v0.12 the
walk that ends the client above ends it too** (D99, #0228), and the further walks are a backstop
for a client that comes back while the release runs. E0.08-T06-S02's live check,
which looks for the alias's clients after the release, shows the result with the desktop app.

**For which leases.** Step 3 runs in every release the driver is asked for, whatever files remain:
a `ready` lease, an `expired` one, a `released` one released again, a `pending` one that carries a
`driver`, and one that a failed `create` just placed ([Release a lease](#release-a-lease), "When
the CLI asks"). So a release repeated after an earlier one left a client running ends it, as
[lease-api.md's `released` row](lease-api.md#agentspace-lease-release) says.
- **A `pending` lease's release ends nothing** (architect, 2026-11-21, for v0.08-T01). Its alias was
  never handed to a caller: place answered `pending` with no alias, and a placement killed part way
  returned nothing, so no client of that alias exists. Step 3 runs all the same, its first two
  walks find no client, so it makes no further walk, and it logs that it ended none. The driver does not tell a `pending` lease from
  a `ready` one: the request carries no state ([Release a lease](#release-a-lease)).
- **A lease that a failed `create` just placed** ends nothing the same way: its alias was never
  printed.
- **A release the CLI asks no driver for ends nothing and logs nothing**: an `unsatisfiable` lease,
  a `pending` one with no `driver`, and a `pending` one released with no home folder.
- **Three removals of a lease's files are not a release, and remove files only: they end nothing
  and log nothing** (architect, 2026-11-21, for v0.08-T01, pin P23). They are place's removal of
  the credential when its alias step fails ([How it places a lease](#how-it-places-a-lease)), and
  [`place_pending`](#place_pending)'s steps 2.4 and 2.7. Each removes the lease's files as the
  release step removes them, walks for no client, and appends no line to `release.log`. No client
  of those aliases can exist, since none of them was ever handed to a caller. **From v0.09
  `place_pending`'s step 3.4 is a fourth, of the same kind** (architect, 2026-11-23, for
  v0.09-T01, pin P21): its removal of
  a lease's leftover files before it answers the lease `unsatisfiable` ends nothing and logs
  nothing, for the same reason.

#### Which processes are the alias's clients

**A process on the laptop is one of the alias's clients when every one of these holds, and only
then** (D63's pin; the comparison is architect, 2026-11-21, for v0.08-T01, and the grammar
architect, 2026-11-21, for v0.08-T01, S03 marks):
1. **It runs as the user the release runs as** (architect, 2026-11-21, for v0.08-T01): its token's
   user is the release process's own. A process whose user cannot be read is not a client, and is
   not reported. A process of another user is never one.
2. **Its image file name is `ssh.exe` or `agentspace-ssh-proxy.exe`**, compared without regard to
   ASCII case. The image file name is the last part of the full path of the executable the process
   runs, never its first command-line token, and the folder it is in does not matter: Windows'
   OpenSSH, another build of `ssh.exe`, and an install folder of agentspace's all count. A process
   whose image file name cannot be read is not a client, and is not reported.
3. **Its command line names the alias**, read from the process and split into tokens as Windows'
   `CommandLineToArgvW` splits it, by rule 1 of
   [keeper.md, The holder command](keeper.md#the-holder-command). The first token is the program.
   - **An `ssh.exe` is a client when its destination's host is the alias**, by
     [the grammar below](#an-ssh-clients-destination).
   - **An `agentspace-ssh-proxy.exe` is a client when exactly one token follows the program, and
     that token is the alias.** That is the form the alias's ProxyCommand line gives it
     ([state.md, The alias file](state.md#the-alias-file);
     [operator.md, The ProxyCommand](operator.md#the-proxycommand)).
   - **A command line that cannot be read**, because the process cannot be opened to read it or
     has exited, is not a client, and is not reported.

**A client that is the release's own process or one of its ancestors MUST NOT be ended**
(architect, 2026-11-21, for v0.08-T01, pins P23 and P26). It is still a client by the rules above,
and the release counts it once, as a client that could not be ended
([What cannot be ended](#what-cannot-be-ended)): the first walk counts it, and a later walk,
which finds the same process again, does not count it again ([The count](#the-count)). The
release's line therefore says `1 could not be ended` for it
([Where the count is logged](#where-the-count-is-logged)).
- **The ancestors are found by parent process ID**, walked up from the release's own process, each
  opened and checked to have been created no later than the process below it, as the trees below
  are checked. **A process on that walk that cannot be checked**, because it cannot be opened or
  its creation time cannot be read, **is treated as an ancestor**, and the walk stops there.
- **A spared client's tree is left whole: a descendant of it MUST NOT be ended** (architect,
  2026-11-21, for v0.08-T01, pin P23). A spared client is a client that is the release's own
  process or one of its ancestors, and only such a client's tree is spared: an ancestor that is
  not a client, such as the desktop app or the shell, spares nothing, so the desktop app's own ssh
  clients are still ended (architect, 2026-11-22, for v0.08-T02, #0174 Q1). So the release's own
  process, and any process beside it under a spared client, are never ended, nor is a client
  inside that tree, which is not counted on its own ([Each with its tree](#each-with-its-tree)).
- **A client whose tree holds the release's own process or a spared client is spared too**
  (architect, 2026-11-22, for v0.08-T02, #0174 Q2): it is an ancestor that the walk up could not
  reach, and is counted once as a client that could not be ended. **An ancestor's process ID that
  no process holds ends the walk up there**, and that ID is spared nowhere, so a client that later
  reuses it is not taken for an ancestor.

**The alias is compared whole, without regard to ASCII case** (architect, 2026-11-21, for
v0.08-T01). Whole: a longer or shorter text never matches, so `agentspace-foo-1234abcd` matches
neither `agentspace-foo-1234abcd0` nor `agentspace-foo-1234`, and another lease's alias never
matches. Without regard to ASCII case, so that any spelling `ssh` could have resolved to the
alias's `Host` block is ended; no two kept leases' aliases differ in case alone, since the
project is normalized and the ID's hex digits are lowercase
([lease-api.md, Fields](lease-api.md#fields)).

**Nothing else is a client.** In particular:
- **A program of another name is not one by itself**, even when the alias is in its command line:
  `scp.exe`, `sftp.exe`, the Claude desktop app's own `claude-ssh-proxy.exe`, and a `cmd.exe` that
  runs `agentspace-ssh-proxy.cmd`. Each reaches a host only through an `ssh.exe` or ProxyCommand
  that is a client, or is a descendant of one, and is ended in that client's tree.
- **The keeper's holder is a client** (D59's change): it is an `ssh.exe` whose destination is the
  alias, `<SshExe> -N -o ExitOnForwardFailure=yes -o ConnectTimeout=120 <alias>`, or the same
  without `-o ConnectTimeout=120` for a holder under the earlier form
  ([keeper.md, The holder command](keeper.md#the-holder-command)). The release ends it with the
  rest, reads and writes none of the keeper's files, and leaves the keeper to find its holder gone
  at its next pass, with its release grace
  ([keeper.md, Release grace](keeper.md#release-grace)). A holder that the keeper started through
  `cmd.exe` for a `.cmd` `-SshExe`, which only a check does, is not an `ssh.exe`, and is not a
  client.
- **The Claude desktop app's connections are clients**: each is an `ssh.exe` whose destination is
  the alias, with its own ProxyCommand that runs the alias's line, and so the alias's
  `agentspace-ssh-proxy.exe`, as a descendant (D9's findings, E0.02-T03-S01).

#### An ssh client's destination

**The destination is read as OpenSSH's `ssh` reads its arguments, so that an option's value is
never taken for the destination** (architect, 2026-11-21, for v0.08-T01, S03 marks). The tokens
after the program are read in order:
1. **The option letters that take a value are** `B`, `b`, `c`, `D`, `E`, `e`, `F`, `I`, `i`, `J`,
   `L`, `l`, `m`, `O`, `o`, `P`, `p`, `Q`, `R`, `S`, `W` and `w`. **Those that take none are** `1`,
   `2`, `4`, `6`, `A`, `a`, `C`, `f`, `G`, `g`, `K`, `k`, `M`, `N`, `n`, `q`, `s`, `T`, `t`, `V`,
   `v`, `X`, `x`, `Y` and `y`. Letters are compared with their case. **A letter in neither list is
   read as one that takes no value**, so a later `ssh` with a new flag before the destination is
   still read. `P` takes a value only from OpenSSH 9.4 on (`-P tag`); an older `ssh.exe` refuses
   it, so `ssh -P <alias>` read as having no destination is a miss on the safe side.
2. **A token that is `-` followed by at least one character, and is not `--`, is a run of option
   letters**, read from left to right. A letter that takes no value is read and the next is read.
   A letter that takes a value takes the rest of the token as its value when any of it is left
   (`-p22`, `-oPort=22`, `-vp22`), and otherwise the whole next token, whatever it holds, a
   leading `-` and the alias included (`-J <alias>`, `-o <value>`, `-F <file>`). A letter that
   takes a value with no token left after it leaves the line with no destination.
3. **`--` ends the options**: the token after it is the destination.
4. **Otherwise the first token that is neither a run of option letters nor an option's value is
   the destination.** A lone `-` is such a token. **No token after the destination is compared**,
   whatever it holds: `ssh` reads options after the destination too, and then the remote command,
   and neither changes the destination.
5. **The host is taken from the destination:**
   - **When it starts with `ssh://`**, compared with its case: the text after `ssh://` and up to
     the first `/`, or to the end when there is none, is the authority, and what follows it is
     either nothing or a single `/`; anything else leaves the line with no host. In the
     authority, the text up to and including its last `@` is the user, and is dropped. What is
     left is the host and an optional port: when it starts with `[`, the host is the text inside
     the brackets; otherwise it is the text up to the first `:`, or all of it.
   - **Otherwise** the host is the text after the destination's last `@`, or the whole
     destination when it holds none.
6. **A line with no destination, or no host, is not a client.**

**Examples, for the alias `agentspace-foo-1234abcd`, where `<a>` stands for it:**

| Command line | A client |
|---|---|
| `ssh.exe <a>` | Yes |
| `"C:\Windows\System32\OpenSSH\ssh.exe" -T -o ProxyCommand="x y" -o ClearAllForwardings=yes <a>` | Yes |
| `ssh.exe -N -o ExitOnForwardFailure=yes -o ConnectTimeout=120 <a>`, the keeper's holder | Yes |
| `ssh.exe -N -o ExitOnForwardFailure=yes <a>`, the keeper's holder under the earlier form | Yes |
| `ssh.exe ubuntu@<a>`, and `ssh.exe ssh://ubuntu@<a>:22` | Yes |
| `ssh.exe -l ubuntu -p 22 <a> uname -a`, and `ssh.exe -s <a> sftp` | Yes |
| `ssh.exe -vvv -oPort=22 AGENTSPACE-FOO-1234ABCD` | Yes |
| `ssh.exe -- <a>` | Yes |
| `ssh.exe <a> -v`, an option after the destination | Yes |
| `ssh.exe -J <a> other`, `ssh.exe -F <a> other`, and `ssh.exe -i<a> other` | No: the alias is an option's value |
| `ssh.exe other <a>`, and `ssh.exe other -- <a>` | No: the alias is in the remote command |
| `ssh.exe <a>0`, `ssh.exe agentspace-foo-1234`, and another lease's alias | No |
| `ssh.exe ssh://<a>/path` | No: no host |
| `ssh.exe -p` | No: no destination |
| `scp.exe <a>:file .` | No: not an `ssh.exe` |
| `agentspace-ssh-proxy.exe <a>` | Yes |
| `agentspace-ssh-proxy.exe <a> extra`, and `agentspace-ssh-proxy.exe` alone | No |

#### Each with its tree

**Each client is ended with its process tree, and the call MUST NOT end any other process** (D30;
architect, 2026-11-21, for v0.08-T01, S03 marks).

**What carries over from [keeper.md, Stopping a holder](keeper.md#stopping-a-holder)**, a client
taking a holder's place:
- **The descendant walk and its checks**: the descendants are found by parent process ID, each
  opened and checked on its own handle, its parent process ID its parent's and its creation no
  earlier than its parent's. A descendant that cannot be opened, or fails its checks, MUST NOT be
  ended. Until v1.20 it was not reported. From v1.20 one that this user may read and not end is
  counted as left ([The count](#the-count); D252 A15, #0684).
  - **A descendant that has exited is not taken into the tree either, and the walk does not go
    below it**, so nothing below it is in the tree, even while the process above it still holds it
    open. A client below it is then in no client's tree. Until v0.12 it was reached only on its
    own, by a later walk of the release ([Release a lease](#release-a-lease), #0196); from v0.12
    the same call takes it as a top of its own, below.
- **The handles held**: every handle is held until the call ends, so no process ID in a tree is
  reused meanwhile.
- **Leaves first**: each tree is ended leaves first, the client last.
- **Exit code 1**: a process ended is given exit code 1.

**What does not carry over:**
- **"Nothing is ever matched by command line alone."** A client here is found by its command line,
  by the rules above; its descendants are still found only by the walk.
- **The keeper's wait of 2 seconds per process, for up to 5 rounds.** This call's waits are
  bounded as the last bullet below says.

**And for this call:**
- **A client is opened by its process ID, and checked again on that handle** by rules 1 to 3
  above, before anything is ended, so the process checked is the process ended.
- **The tree takes in the ProxyCommand and what it runs**, among them the AWS CLI, the Session
  Manager plugin and the nested ssh of `up`'s steps
  ([operator.md, The ProxyCommand](operator.md#the-proxycommand)), and the desktop app's own proxy.
- **A client inside another client's tree** (an `agentspace-ssh-proxy.exe` that an `ssh.exe`
  client started, most often) **is ended as part of that tree, once, and is not counted on its
  own.** Until v0.12 the clients were counted by the processes that are a client and have no client
  among their ancestors.
- **From v0.12, a client that the call found and that no tree it built holds is a top of its own,
  in the same call** (D99; #0228). A top is a client that no other client's tree holds: one with no
  client among its ancestors, as before, and also one below a program that has exited, whose
  ancestors hold a client that the walk down from it never reaches. Each top's tree is built by the
  same walk and checks, and ended leaves first, the top last, under the call's one deadline, so
  **one call ends every client of a chain of exited programs, whatever its depth**: with a client,
  an exited program, a client, an exited program and a client, each below the one before, the call
  builds three trees and ends all three clients. **The clients are counted by the tops**, each top
  that the call ended counting once, as each client with no client above it counted before v0.12,
  so a chain three deep ended in
  one call counts 3, as the walks of v0.10 counted it across three walks. The release's own process
  and its ancestors stay spared, and so does a client whose tree holds one of them
  ([Which processes are the alias's clients](#which-processes-are-the-aliass-clients)). A client
  whose ancestors, through an exited program or not, hold a spared ancestor is never a top, and is
  not ended.
- **The call MUST NOT end the release's own process, or any of its ancestors**, wherever they sit,
  nor a descendant of a spared ancestor
  ([Which processes are the alias's clients](#which-processes-are-the-aliass-clients)).
- **After the ends, it waits for the processes to exit, and walks each tree again for a child
  made meanwhile, at most 3 rounds in all. Every wait shares one deadline, 10 seconds from the
  call's start, and the call MUST return by it**, but for the last look it takes from v1.20, below. **Each of
  a release's walks is its own call, with its own 10 seconds** (architect, 2026-11-21, for v0.08-T01, pin P23): a later walk's
  deadline counts from its own start, never from the first's. No walk after the second starts
  once 10 seconds have passed since the first started (D59, as changed for v0.10-T03;
  [Release a lease](#release-a-lease)), so a release's walks take at most 20 seconds between them,
  as its two did before v0.10, against the 30-second wait of every other
  changing command ([Ordering and concurrency](#ordering-and-concurrency)). The time that the release waited between them for
  an alias file that was open is left out of those 10 seconds (from v1.20, [Release a lease](#release-a-lease)). A client still running
  at its walk's deadline has not been ended by that walk.
- **From v1.20 the call ends with a last look at the process list, which ends nothing** (D252 A15, #0684).
  - **When a round found no new process and none to end, the list of that round is the last look.**
  - **When the rounds or the deadline ended the call, it MUST take one list more, past the deadline too.**
    It alone can show a child made since the list before. It waits for nothing, so it costs a list and a few reads.
  - **A list that a later round could not read is the last look too.** It MUST NOT be asked for again.
  - **A call with no client to end reads no second list.**

#### The count

**`end_alias_clients`'s result is `Ok(<n>)` when every client it found was ended, or had exited, and
`<n>` is how many it ended** (D63; the rest of this section is architect, 2026-11-21, for
v0.08-T01, S03 marks, but for the facts that carry another mark).
- **From v1.08 the call also gives when it looked** (D172 K11, #0472), beside its result: the
  system's precise time, as a Windows file time in UTC, read right after it took its first process
  list. It finds its clients in that list alone, and its later rounds list the processes only to
  find descendants, so a later list MUST NOT change the time. **A process created after it is in
  no list the call looked for clients in.** The call gives none when it could not read that list,
  and on a platform that is not Windows, where it reads no list.
- **A client is ended** when the call terminated it and it exited within the deadline.
- **A client gone already is not a failure, and is not counted**: one that exits before the call
  opens it, that has exited when it is opened, or whose termination is refused because it is
  exiting and that has then exited. A client that exits during the walk is the same.
- **Descendants are never counted among the clients, ended or not.** Until v1.20 one left running was not
  reported. From v1.20 the call gives those apart, as what it left:
- **From v1.20 the call also gives the processes that it left running below its clients** (D252 A15, #0684,
  carrying #0677), each as its process ID and creation time, with how many rounds it made and how long it took.
  - **A process is left when the last look finds it running, below a client that the call set out to end.**
    Such a client is a top whose tree it built, or a top that it could not open to end it. There are four kinds:
    - One of a tree that has not exited after its end.
    - One that could not be opened with the right to terminate it.
    - One below such a one.
    - One that the round before had not listed yet.
  - **It is found by the checks of the walk down**, on a handle that can only read: its parent process ID is its
    parent's, and it was created no earlier than its parent.
  - **One that cannot even be opened to read it MUST NOT be counted, and nor is what is below it.** The list
    gives its parent's ID, which can be a reused one, so nothing shows that it is a descendant.
  - **One below a program that had exited before the call saw it is not found**, and so not counted.
  - **What the call leaves on purpose MUST NOT be counted**: a spared client's tree, the release's own process and
    its ancestors. `could not be ended` tells of a spared client.
  - **The client itself is never among them**, whether it was ended or not.
  - **When the last look could not be read, it is what the handles of the trees say.**
- **A release's number is what still runs when the release is over** (D252 A15). After its last walk it looks once
  more at each process that any of its walks left, once each, by process ID and creation time together.
  - **One that has ended since is not counted**, and nor is another process that has its ID by now.
  - **One that a later walk found as a client of its own and could not end is in `could not be ended`**, and is
    not counted a second time as left.
  - **One that cannot be opened, for any reason but that no process has its ID, is counted**, since nothing shows
    that it ended.
  - **The number goes into the release's line alone** ([Where the count is logged](#where-the-count-is-logged)),
    and into no answer of a lease, since nobody can act on it from there.
- **`Ok(0)` is the common answer** for a release with no client: a lease that was never connected,
  a `pending` lease, and a repeat release. It is also the second walk's common answer, since the
  first has ended every client it found, and the last walk's in a release of more than two walks,
  unless the bounds stopped it or that walk could not read the list: a release stops walking at
  the first walk that ends none (D59, as changed for v0.10-T03; [Release a lease](#release-a-lease)).
- **A release's count is all its walks' together** (architect, 2026-11-21, for v0.08-T01, pins P23
  and P26, for two walks; D59, as changed for v0.10-T03, for more): the clients ended are every
  call's ended counts summed, and the clients that could not be ended are counted once each in the
  release.
  - **A process counted as could-not-be-ended in one walk is not counted again in a later one.**
    The walks tell it by process ID and creation time together, both equal. A spared ancestor, and
    a client that no walk could end, are found by each walk and counted once.
  - **A client an earlier walk could not end and a later walk ends, or finds gone, is counted as
    ended by the walk that ended it, or not at all when it was gone, and no longer as
    could-not-be-ended**: a release's `<k>` holds only the clients that the last walk that read
    the process list could not end (the dev lead, 2026-11-22, for v0.08-T01, under pin P26, for
    two walks; E0.10-T03-S02 for more).
  - **The release holds those identities, the process ID and creation time of each client a walk
    could not end, in memory until its line is written, and never logs, prints or stores
    them** ([What cannot be ended](#what-cannot-be-ended)).
  - **The release logs the sums in one line**
    ([Where the count is logged](#where-the-count-is-logged)).

#### What cannot be ended

**`end_alias_clients`'s result is an error in two cases, and the release goes on in both**
(architect, 2026-11-21, for v0.08-T01):
- **The process list cannot be read at all.** Nothing is ended, and the error says why, with
  Windows' error number and never its localized text.
- **At least one client could not be ended**: its termination was refused, by access denied among
  others, it was still running at the deadline, or it is the release's own process or ancestor.
  Every other client is still ended. The error carries two counts, the clients ended and the
  clients that could not be, and the process ID and creation time of each client that could not be
  ended, which the release uses to count that process once across its walks
  ([The count](#the-count); architect, 2026-11-21, for v0.08-T01, pin P26).

**Each of those errors, and an `Ok`, is a walk that read the process list or one that could not**
(architect, 2026-11-21, for v0.08-T01, pin P26). An `Ok`, and an error with counts, are walks that
read it. An error with no list read is a walk that could not. **A walk that could not read the
list never makes the release throw away another walk's counts**
([Where the count is logged](#where-the-count-is-logged)).

**A client that cannot be ended, or a list that cannot be read, MUST NOT fail the release, change
its document, or change its exit code** (D59: the release's document is unchanged; lease-api.md's
best effort). The driver goes on with the release in its order: after the first walk it deletes
the alias and walks again, after the second it walks again while the walk before ended a client,
and after its last walk it logs all its walks and deletes the key and the certificate
([The order of a release](#the-order-of-a-release)).
- **Why not fail the release:** a release that failed on a client it could not end would leave
  the lease's credential in place, which is what a release exists to remove, and a person could
  not release the lease until the client went. A client missed costs at most a grace of running
  time, since the guard stops a host whatever sessions it holds (D56, D59).
- **What the call MUST NOT reveal:** neither its result nor its error, nor anything it logs, holds
  a process's command line, image path, user or environment. Only counts, the lease ID, a
  Windows error number and, from v1.08, when the call looked (D172 K11, #0472), which is a time of
  the release's own and no process's, leave it, bar the process IDs and creation times of the
  clients it could not end and, from v1.20, of the processes it left, which go to the release and stop
  there: they are held in memory until its line is written, and MUST NOT be logged, printed or stored. A command line holds a
  ProxyCommand's paths and, for the operator's own calls, AWS parameters (AGENTS.md: a live run MUST mask what it reads).
- **It writes nothing to the CLI's standard output or standard error**, as no driver step does
  ([The boundary](#the-boundary)).

#### Where the count is logged

**In `<state folder>\release.log`, one line per release step, which counts all of its walks**
(D59 leaves the place to lease-api.md, which names this section; the file, its name and its lines
are architect, 2026-11-21, for v0.08-T01; one line for both walks is architect, 2026-11-21, for
v0.08-T01, pin P23, and one line for all of them, from v0.10, D59, as changed for v0.10-T03). `<state folder>` is the lease CLI's state folder, which the driver's context
holds ([lease-api.md, Environment](lease-api.md#environment); [state.md](state.md)), so a check's
throwaway state folder holds its own log. From v1.08 `agentspace-operator down -Unleased` adds its own
`host=` lines to the same file ([The last release's stop](#the-last-releases-stop)), and from v1.20 a release that could not
delete the lease's files adds a second `lease=` line after this one, ` release failed reason=<message>`
([state.md, The release log](state.md#the-release-log)). **Every driver's release step appends its line to this
file, in this form** (architect, 2026-11-21, for v0.08-T01, pin P23), so the log is the CLI's
whichever driver placed the lease. A driver that does not call `end_alias_clients` writes the
text of the row its own outcome matches.
- **Its form is `guard.log`'s and `provision.log`'s:** UTF-8 without a byte order mark, each line
  ending in one LF, created when missing, opened for append sharing read, write and delete, and
  never rotated or removed by agentspace.
- **Each line is a UTC time, `YYYY-MM-DDTHH:MM:SSZ`, one space, `lease=<id>` with the normalized
  lease ID, one space, then one of two forms, the first with one more field after it from v1.08**
  (architect, 2026-11-21, for v0.08-T01, pin P26; the line's earlier rule, that either walk failing made the whole line "could not be looked for",
  is replaced by it, so that no count is thrown away):
  - **When at least one walk read the process list**, the text is `Ended <n> of the lease's
    connections`, then `; <k> could not be ended` when `<k>` is above 0, then `; a look failed:
    Windows error <e>` when a walk could not read the list, and last a `.`. **The `Ended` part is
    always there, `Ended 0` included.**
  - **When no walk could read the process list**, the text is
    `The lease's connections could not be looked for: Windows error <e>.` Only a release of two
    walks can give it, since a release makes no walk after a second or later walk that cannot
    read the list ([Release a lease](#release-a-lease)).

  | What the release's calls of `end_alias_clients` returned | The text |
  |---|---|
  | Every walk read the list, and no client could not be ended | `Ended <n> of the lease's connections.` |
  | Every walk read the list, and `<k>` clients could not be ended | `Ended <n> of the lease's connections; <k> could not be ended.` |
  | At least one walk read the list, at least one could not, and no client could not be ended | `Ended <n> of the lease's connections; a look failed: Windows error <e>.` |
  | At least one walk read the list, at least one could not, and `<k>` clients could not be ended | `Ended <n> of the lease's connections; <k> could not be ended; a look failed: Windows error <e>.` |
  | No walk could read the list | `The lease's connections could not be looked for: Windows error <e>.` |

  - **A walk that read the list** is an `Ok` or an error with counts. **`<n>` is the clients the
    walks ended, summed, and `<k>` the clients that could not be ended, each counted once
    in the release** ([The count](#the-count)): those that the last walk that read the list could
    not end. A walk that could not read the list adds nothing to either. Both are decimal counts,
    `<n>` 0 included.
  - **`<e>` is Windows' error number alone, and the first failing walk's** when more than one
    failed. A walk that failed never throws away another walk's counts: the first walk's ended
    clients stay in `<n>` when the second walk could not read the list, the second's stay when the
    first could not, and every earlier walk's stay when a further walk could not (D59, as changed
    for v0.10-T03).
  - **From v1.08 the line of a release that looked ends with when it last looked** (D172 K11,
    #0472): after the text's final `.`, one space and `last-look=<t>`, the last thing on the line.
    `<t>` is the time that the last walk that read the process list gives ([The
    count](#the-count)), a Windows file time (100-nanosecond ticks in UTC since 1601) in decimal
    digits. A client created after `<t>` was in no list the release looked in, so it is outside
    what the release claims ([Release a lease](#release-a-lease)).
    - **A walk that could not read the list leaves the time of the walk before**, so a release
      whose second walk failed logs its first walk's.
    - **A release whose walks read no list has no such field**: the line that says the connections
      could not be looked for, and every line of a release on a platform that is not Windows or of
      a driver that does not call `end_alias_clients`.
    - **It names no process**: it is the release's own time, and holds no process ID and no
      creation time.
  - **From v1.20 the line says how many processes the release left running below the lease's connections**
    (D252 A15, #0684), when there is one: after the text's final `.`, one space and `left=<n>`, then the
    look, which stays the last thing on the line. `<n>` is a decimal count over 0 ([The count](#the-count)).
    - **A release that left none has no such field**, and its line is what v1.19 wrote, to the byte.
    - **It is a hint for a person**, and no program of agentspace reads it.
  - **For example, with a made-up time and ID,** a release whose two walks ended 2 clients, one
    that ended 1 client and left 2 processes below it running, one
    whose second walk could not read the list, after a first that ended 3 clients and could not
    end 1, and the same one whose two walks both could not read it, with an invented error number:
    `2000-01-01T00:00:00Z lease=00000000-0000-4000-8000-000000000000 Ended 2 of the lease's connections. last-look=125911584001234567`,
    `2000-01-01T00:00:00Z lease=00000000-0000-4000-8000-000000000000 Ended 1 of the lease's connections. left=2 last-look=125911584001234567`,
    `2000-01-01T00:00:00Z lease=00000000-0000-4000-8000-000000000000 Ended 3 of the lease's connections; 1 could not be ended; a look failed: Windows error 5. last-look=125911584001234567` and
    `2000-01-01T00:00:00Z lease=00000000-0000-4000-8000-000000000000 The lease's connections could not be looked for: Windows error 5.`
- **The line is written once, after the last walk returns and before the lease's folder is
  deleted** ([The order of a release](#the-order-of-a-release)), under the lease state lock, so two
  releases of one state folder never write at once.
- **A log that cannot be opened or written is not a failure**: the release goes on, its document
  and exit code are as they would be, and nothing reaches its standard error.
- **Why a file of its own:** `provision.log` is a host's run's, and a release MUST NOT need a host's
  folder or make one; `board-holder.log` is the keeper's, and `guard.log` the guard's, whose lines
  are operator.md's. The lease CLI writes no log before v0.08
  ([lease-api.md, Open questions](lease-api.md#open-questions), Q10, is the causes' log, still
  later). state.md lists the file with the lease CLI's others.
- **It carries the lease ID and never the alias**, as the keeper's log carries lease IDs. A live run
  that prints a line of it masks the ID, as every lease ID is masked (AGENTS.md).

#### How it is checked

- **Through the lease CLI with stand-ins**:
  [Conformance cases for v0.08](#conformance-cases-for-v008), E0.08-T04-S02.
- **Through the crate's own tests** for what no check can set up on the laptop: another user's
  process, a process whose termination is refused, a client that exits during the walk, and a
  process list that cannot be read. They run `end_alias_clients`'s logic over a stand-in process
  list, built with the crate (D63, T02). **A crate test that calls the real walk**, over the
  laptop's own process list, **MUST use an alias built from a lease ID that is a UUIDv4 drawn at
  random for that run, never a fixed ID**, so that no process of Terry's can match it, and MUST
  NOT print, log or format any process's command line it reads.
- **Through the crate's own tests for the walks' line**: the line each pair of the walks'
  results gives, in the forms of [Where the count is logged](#where-the-count-is-logged), among
  them a walk that could not read the list beside one that ended clients, and a process counted
  once whichever walk found it (architect, 2026-11-21, for v0.08-T01, pin P26); and, from v0.10,
  the line of three walks or more, summed and counted as that section says (E0.10-T03-S02).
- **Through the crates' own tests for when a walk looked** (D172 K11, #0472): over the stand-in
  process list, that the time is the first list's whatever the later rounds list, and that a list
  that cannot be read gives none; over stand-in walk results, the line's field; and, over real
  processes, that a walk's time lies between two precise reads around it, and that the kernel's
  creation stamp of a process is never later than a precise read made right after its start, and
  its exit stamp lies between precise reads made right before and right after its end. The last two
  are what let a process's times be compared with a walk's. No conformance case does so any more.
- **Through the crates' own tests for what a walk leaves** (D252 A15, #0684): over the stand-in process list,
  each kind that [The count](#the-count) names, what is left on purpose, and a last look by the rounds' end, by the
  deadline's end and one that cannot be read; over stand-in walk results, the union of the walks, one that has ended since,
  and the line's bytes; and, over real processes, a stand-in that takes the right to end it away from its own user.
  Through the lease CLI, `conformance/lease-cli/test-release-left.ps1` ([conformance.md, E1.20-T01-S07's cases and
  plants](conformance.md#e120-t01-s07s-cases-and-plants)).
- **Through E0.08-T03-S04 (#0180)'s crate test for the second walk itself** (architect, 2026-11-21,
  for v0.08-T01, pin P26): a test-only pause between the first walk and the alias file's deletion,
  which exists only under `cfg(test)`, lets the test start a client in that gap and show that the
  second walk ends it. No check through the lease CLI can show which walk ended a client, so
  R15 does not ([Conformance cases for v0.08](#conformance-cases-for-v008)).
- **Through E0.10-T03-S02's crate tests for the further walks** (D59, as changed for v0.10-T03;
  #0196): the bounds, six walks and 10 seconds, and the stop at a walk that ends none or cannot
  read the list, over stand-in results; and a chain of clients, each below a stand-in program that
  has exited while the client above still holds it, released over stand-in processes, with every
  client ended when the release returns and its line counting each. Two walks leave the last of a
  chain two deep running, which that test shows on the code before E0.10-T03-S02.
- **Through #0228's crate test of a chain three deep, built as E0.12-T02's work on
  `agentspace-connections`** (D99, D101; #0228's done-when):
  over stand-in processes, a client, an exited program, a client, an exited program and a client,
  each below the one before, with each exited program still held by the client above it, **one
  call of `end_alias_clients` ends all three clients and returns `Ok(3)`**. It asserts on that one
  call, and on the code before #0228 the one call ends the top client alone, which the test shows.
  **E0.10-T03-S02's release test of the same chain, in `agentspace-driver-ec2`'s walk tests,
  changes with #0228**: it asserts four walks, one client a walk, and from #0228 the release makes
  two, the first ending all three clients and the second none, and still logs
  `Ended 3 of the lease's connections.` The story that builds #0228 MUST change that assertion to
  two walks. The further walks' bounds stay shown by E0.10-T03-S02's tests over stand-in walk
  results, which no chain reaches.
- **Live, with Terry's desktop app**, D62's "A release ends its connections" (#0064), in
  E0.08-T06-S02 on agentspace's host: a desktop-app session left open on a lease, the lease
  released, then no `ssh.exe` or `agentspace-ssh-proxy.exe` client of that alias left on the laptop,
  by the rules above, reported as a count and never as command lines; `release.log`'s line for the
  lease; and no session of that lease on the host 2 minutes later.

### The last release's stop

**From v1.05 a release that leaves a host with no live lease asks that host's
stop, so a host nobody wants is not left running** (D153 F3, D158 U1 to U3 and U6; E1.05-T02-S01,
#0430). RFC 2119 keywords, and the capitals are load-bearing.

**When it is asked.** The EC2 driver's release asks it as its last act, after the release step of
[The order of a release](#the-order-of-a-release) succeeded, and only when all of these hold:
1. **The release step succeeded** (D158 U3). A release whose check step or release step failed asks
   nothing, since the lease may still be wanted. A retry of a lease already `released` succeeds,
   and MUST ask again when nothing live remains, which `down -Unleased` makes harmless.
2. **No live lease of this exact host is left in the lease state file**, which
   the release reads under the lease state lock the CLI already holds, with no lock of its own. A
   live lease is a `pending` one, or a `ready` one whose `expires_at` has not passed. A lease of
   another project, or of the same project on another platform, a `released` one and an expired
   one hold nothing back. **A lease state file that cannot be read asks nothing**: the driver MUST
   NOT act on a guess.
3. **The host registry holds the host's record, keyed by project, platform and hostname, in state `ready` or,
   from v1.20, `failed`** (D158 U1, D252 A9), read without `hosts.lock`, as the alias's ProxyCommand reads it. **The read is a
   hint, and `down -Unleased` is the guard.** A project with no record asks nothing, having nothing
   to stop. A `creating` record asks nothing: its provisioning run holds `provision.lock`, under
   which `-Unleased` would stop nothing, and from v1.20 that run stops the host itself once it has ended with no
   live lease left ([operator.md, provision](operator.md#provision); D252 A9), as one that fails does. A `failed`
   record is of a host whose first run failed, and its host can run all the same: that run's end found a live lease
   and left the host to its release. Until v1.20 it asked nothing, and the guard ended the host. A registry that cannot be read asks
   nothing.

**What it starts** (D158 U2): the provisioning run's operator, which is `AGENTSPACE_PROVISION_CMD`
when it names one and else `agentspace-operator` beside the CLI ([Starting a provisioning
run](#starting-a-provisioning-run), the operator program), with the run's variables and its bounded start
([Starting a provisioning run](#starting-a-provisioning-run)), detached and never waited for. **The
arguments for original hosts are `down -Host <project>`, then `-Platform <os/arch>` for a host off `linux/arm64`
only, then `-Unleased` and `-Quiet`**: `down -Host agentspace -Unleased -Quiet` for the arm64 host
and `down -Host agentspace -Platform windows/amd64 -Unleased -Quiet` for a Windows one. For another name
the arguments MUST be `down -Host <project>.<hostname> -Platform <os/arch> -Unleased -Quiet`.
That host's `stop asked` line adds ` host=<project>.<os>-<arch>.<hostname>` immediately after
`platform=<os/arch>`. An original host's line stays the same. The start
is bounded to 10 seconds, shorter than a run's, since the release holds the lease state lock that
another command waits 30 seconds for.

**What it never does.**
- **It MUST NOT change the release's answer.** A program that cannot be found asks nothing, a start
  that is not begun asks nothing, and a start that is begun and then fails or is refused fails
  nothing: the release's document, exit code and output are as before v1.05
  ([lease-api.md](lease-api.md#changes-in-v105-within-v3)).
- **It MUST NOT wait for the stop**, so a release returns as before. The stop's own refusals, a
  held `provision.lock` or a lease made in the meantime, are `down -Unleased`'s
  ([operator.md, down](operator.md#down)), never the driver's.
- **It MUST NOT make a provisioning run's start while the host's `provision.lock` is held.** This
  is `place`'s rule for a first lease and is unchanged: a lease made while `-Unleased` holds the
  lock stays `pending`, and a later `get` or `create` that finds the lock free starts the run that
  starts the host (D156 T4, D158 U5).

**What it logs** (D158 U6): **a second line in `release.log` after the release step's, in the
form of [Where the count is logged](#where-the-count-is-logged)**, `<UTC time> lease=<id> stop
asked project=<project> platform=<os/arch>`, written only when the start was begun. It has no
`last-look`, which is the release step's line's alone (D172 K11). No line is
written when no stop is asked, or when the start is not begun: the host's folder cannot be made, or
the start's own thread cannot be started. A start that is begun and then fails, or is refused,
still writes it (the driver crate's stop tests show both).

**What the stop itself logs** (from v1.08; D175 K14, E1.08-T02-S04, #0478): `down -Unleased` adds one
line of its own to the same `release.log` as it ends, `<UTC time> host=<host name> <text>`
([state.md, The release log](state.md#the-release-log)): `stop accepted`, `stop not made reason=<why>` or
`stop failed reason=<message>`. The release started it detached, with no one to read its stderr or its exit
code, and does not wait for it, so this line is the only record of how the stop ended. The driver's crate
holds the one writer of the log, and the operator calls it.
- **How to read the pair:** a `stop asked` line, then a `host=` line for that project's host on that
  platform. **`stop accepted` means EC2 took the request**, not that the host is stopped, which
  `agentspace-operator status` shows.
- **A `stop asked` with no `host=` line for that host near it means the stop did not finish**: its program
  could not be started or was ended, or it had no `USERPROFILE` or `SystemRoot`. It can also mean that the log could not
  be written, which is ignored. The host's status MUST then be read.
- **The `host=` line usually comes after `stop asked`, and not always.** The release holds the lease state
  lock until after it has written `stop asked`, and a stop that reads the lease state file waits for that
  lock, so an accepted stop, a live lease, a refusal by AWS and a lease state file that is not valid
  are logged after it. A held `provision.lock`, or one that cannot be taken, a missing lease
  state file, a host with no record and a host registry that cannot be read end the stop before it
  waits, so its line can land just before `stop asked`.
- **A `host=` line with no `stop asked` near it** is a person's run of the command, or from v1.20 the end of a
  provisioning run (D252 A9). So a release during a run can have two `host=` lines: `stop not made`, for the
  `provision.lock` that the run holds, and then the run's own, which says what came of the host.

**Why a hint and a guard.** The release cannot know the host's whole state: a lease made a moment
after it, or a run that has just begun, would be stopped under. So the release only asks, from a
read that may be a moment old, and `down -Unleased` decides with the locks in hand ([The order of
the locks](state.md#the-order-of-the-locks)).

### What it records

**On the caller's machine only, and only the files [state.md](state.md#a-leases-credential)
describes:** the lease's key pair, its certificate, and its alias file, and the `Include` line in
the OpenSSH client configuration that pulls aliases in (place adds it when it is missing, and
release leaves it; how is state.md's).

**From v0.07, it also writes the host registry, and nothing else of its own** (D45, D48;
[Starting a provisioning run](#starting-a-provisioning-run)): a project's record, added in state
`creating` when the project is on the project list and has none, and, when it starts a run, the
record's `last_attempt_at` set to now, with its `state` set to `creating` unless it is `ready`. Their
form is [state.md, The host registry](state.md#the-host-registry)'s. It never writes the project
list, to which from v1.13 `agentspace project create` adds a project, and in which agentspace's keeper
makes any other change on Terry's word (D54, D191 P2, P5), never a record's `instance_id`, or
`ready` or `failed`, which are the run's ([operator.md, provision](operator.md#provision)), and
never the `state` of a record that is `ready` (D48). **It never writes a record's `instance_type`**,
which every `deploy` that names or implies a host writes, `provision`'s deploy step included (D67,
D71); place and `place_pending` only read it. **Its writes of the host registry keep every record's
`instance_type` exactly as they read it from the file, and a record it adds has none** (architect,
2026-11-23, for v0.09-T01, pin P12; [state.md, The host registry](state.md#the-host-registry)).
From v0.09, place's start of a resizing run for a
`ready` record writes that record's `last_attempt_at` alone, as `check_pending`'s start does.
**From v0.12 a record it adds for a host off `linux/arm64` carries `platform`, and its writes keep
every record's `platform`, or its absence, exactly as they read it** (D91, D101; architect,
2026-11-26, for v0.12-T01, pins P5 and P16), so a record of another of the project's hosts is
never changed by a lease on this one. **A record it adds is appended at the end of the file, and
no write of it reorders the records** (architect, 2026-11-26, for v0.12-T01, pin P46). It adds no new
writer of the registry and no new lock: the writers are those of v0.09, under `hosts.lock` as
before, and every reader of `hosts.json` that state.md lists reads the new member, or its absence,
by the same rule ([state.md, The host registry](state.md#the-host-registry), which owns the
readers and the member). The
lease state file is the CLI's, but for [`place_pending`](#place_pending)'s writes of the leases it
places and, from v0.09, of those it answers `unsatisfiable` (D68).

**From v0.08, its release also appends one line to `<state folder>\release.log`**, how many of the
lease's connections its walks ended ([Where the count is logged](#where-the-count-is-logged);
architect, 2026-11-21, for v0.08-T01, and for the two walks, pin P23; from v0.10, for all of a
release's walks, D59, as changed for v0.10-T03), and from v1.08 when the last of them looked (D172
K11, #0472). It writes no other log.

**The driver keeps no other record.** Everything it needs to renew or release a lease comes from
the lease's ID and project, from v0.12 its platform for renew's login user, the OpenSSH client
folder, and those files. **Nothing is recorded on a
host and nothing in AWS by the driver itself**: a provisioning run that the driver starts makes and
records the host's stack, which is the run's ([operator.md, provision](operator.md#provision)). A
host learns of a lease only when a connection arrives, through the certificate's key ID in its SSH
log (D7).

### How it is reached

**The alias's transport is the operator's ProxyCommand, with the alias as its argument:** the full
path of agentspace's ProxyCommand program, which the CLI finds in the folder its own executable
runs from, then the alias's name, written out literally; a `.cmd` or `.bat` program is run through
Windows' `cmd.exe` (D8). The line, byte for byte, is [state.md](state.md#the-alias-file)'s.
[operator.md](operator.md#the-proxycommand) owns what the program does, including that it runs the
operator's `up` for the alias and then tunnels SSH to the host. Its AWS calls, in order, are the
ProxyCommand row of [operator.md](operator.md#calls-by-command), and the programs it starts are in
[operator.md](operator.md#programs-it-starts). Place itself starts only `ssh-keygen`, and, in the
prototype, Windows PowerShell 5.1 for `ca`, which is not behavior to copy
([How it places a lease](#how-it-places-a-lease)). From v0.07, place and `check_pending` also start
a provisioning run, detached, and never wait for it
([Starting a provisioning run](#starting-a-provisioning-run)).

**Which host a connection reaches is the ProxyCommand's to find, from the lease itself: from v0.12
the host of the lease record's `project` on its `platform`, by the lookup
[operator.md, The ProxyCommand](operator.md#the-proxycommand) owns** (D49, D55, D91; pin P7,
architect, 2026-11-20, for v0.07-T01; architect, 2026-11-26, for v0.12-T01, pin P8). **It has no
fallback host** (D128): a lease with no `ready` host on its platform is refused, with exit 1
and no tunnel, as #0229's refusal is (architect, 2026-11-26, for v0.12-T01, pin P13). **From v0.11 it
refuses, before it reads the host registry, a lease alias whose record is not `ready`, and from
v1.0-T04 an alias no lease record has and any argument while the lease state file cannot be read
or is not valid**
([operator.md, A lease that is not ready (#0229)](operator.md#a-lease-that-is-not-ready-0229);
architect, 2026-11-25, for v0.11-T01, pins P21 and P22; D128). The alias line does not change for that. A lease alias for a host
checks the host's key under that host's own name
([state.md, A lease alias for a host](state.md#a-lease-alias-for-a-host)).

**The default transport reads a host's instance ID when a connection is made, and place never
reads it** (D21). Until v0.07 it was the operator's instance-ID cache,
`%USERPROFILE%\.agentspace\instance-id.json` (D40); from v0.07 it is a member of the host's record
in the host registry, which replaces the cache (D45). What the ProxyCommand does when it is missing
or stale is [operator.md](operator.md#laptop-files)'s. **`create` MUST NOT read it, check for it or
depend on it:** a missing or stale instance ID fails the connection, never the `create`. Place
finds a host record by its `project` and, from v0.12, its platform, and reads its `state` and,
from v0.09, its `instance_type`, and nothing more of it
([Where it places a lease](#where-it-places-a-lease)). So a check, or a worktree, needs no instance
ID to create a lease, with or without the override.
- **If the default transport's program cannot be found, place fails** (step 5 above), with a
  message in agentspace's own words and no absolute path
  ([lease-api.md](lease-api.md#messages)).
- Note on where this came from: the prototype's default line runs
  `<checkout>\scripts\ssh-proxy.cmd`, beside the CLI's own script, and its place checks for the
  checkout's `.instance-id`, its copy of the cache, which a git worktree does not have. That check
  is a difference the spec drops (D21).

**What place cannot know:** whether the lease's host trusts the CA, or is running, or can be
reached. The operator sets up the CA, and `sync` installs its public half on each host (operator.md,
[A Linux host as the laptop sees it](operator.md#the-box-as-the-laptop-sees-it)); a new host also gets it
at its first boot (D44). A lease placed before that is `ready` and refuses every connection. That is
why place MUST NOT create the CA itself. A host record's `ready` means only that a connection is
expected to succeed (D52; [lease-api.md](lease-api.md#states)), not that the host's sign-ins or
checkout are there.

<a id="what-is-true-of-todays-box"></a>

### What is true of today's hosts

**These are properties of this driver and its hosts, never of the contract (D4):**
- **The box has ended** (D128): no program reads its record, its stack or its files, and
  swimcoach's host is an ordinary one, `agentspace-host-swimcoach`. Every project's host is a stack of
  its own, `agentspace-host-<project>`, from the same
  template (D44), made for a project on the project list at its first lease (D48, D54). For v0.07
  the list holds `agentspace` alone. **From v0.12 a project's host on another platform is a stack
  of its own too, `agentspace-<os>-<arch>-host-<project>`, from the same template with the
  platform's image** (D91, D94), made at the project's first lease on that platform when the list
  approves it; every `linux/arm64` host keeps every name it had.
- **Every `linux/arm64` and `linux/amd64` host runs Linux as Ubuntu,** with `sshd` trusting the CA,
  `systemd`, and a login user named `ubuntu` with a home and `sudo`, and gets its software from
  `box/system` and the bootstrap (D46, D94). **A `windows/amd64` host runs Windows Server with
  Microsoft's OpenSSH Server trusting the CA and one local user, `agent`** (D95, D97); what its
  first boot and bootstrap do is [operator.md](operator.md)'s, and this page names no step of it.
- **Every lease logs in as its platform's user**, `ubuntu` on both Linux platforms (D3) and
  `agent` on `windows/amd64` (D95). The driver says so in three places (the certificate's
  principal, the returned user, the alias's login user), and every driver MUST keep all three the
  same. D25 replaced D3's isolation by a user per project with a host per project, which arrives
  in v0.07.
- **Each project's leases land on that project's host from v0.07** (D25, D43), and from v0.12 on
  that project's host for the lease's platform (D91); until v0.07 every project's landed on the
  box. No lease was moved (D43), and none moves at v0.12's install, since every lease before it is
  `linux/arm64`'s.
- **Every host's key is checked under its own name** (D47, D128):
  `agentspace-host.<project>`, or from v0.12 `agentspace-host.<project>.<os>-<arch>` for a host off
  `linux/arm64` (D91, D95; architect, 2026-11-26, for v0.12-T01, pins P7 and P12), in agentspace's own known-hosts file
  ([state.md, Agentspace's host keys](state.md#agentspaces-host-keys)).
- **Each host stops itself when idle,** and the transport starts it (D11, D51). From v0.08 the
  laptop's guard also stops a host once no live lease of its project explains it, from v0.12 a
  live lease of its project on its platform (D56, D91; [operator.md, guard](operator.md#guard)),
  and sends each host the horizon of those leases alone ([state.md, Live leases and the lease
  horizon](state.md#live-leases-and-the-lease-horizon); architect, 2026-11-26, for v0.12-T01, pin
  P29), and a host powers
  itself off past its lease horizon (D56, D57); a release's part in that is to end the lease's
  connections on the laptop ([Ending a lease's connections](#ending-a-leases-connections)).
- **Each host's intended size is its stack's `InstanceType`, one of the types of its platform's column of
  [Sizes and instance types](#sizes-and-instance-types) from v0.09** (D65, D67): one of four until
  v1.0, and on the two Linux platforms one of five from v1.0, `xs`'s C class type among them
  (D131). Before v0.09 both
  hosts were `m9g.xlarge`, sized by hand (D39); from v0.09 a lease's size resizes its project's host
  through a provisioning run, while no live `ready` lease holds it
  ([A resizing run](#a-resizing-run)) (D67). With no `hosts.json`, no record is read, and none is implied (D128;
  [Where it places a lease](#where-it-places-a-lease)). From v0.12 a host off
  `linux/arm64` takes its type from its own platform's column, and a new
  one's default type meets its platform's default size: `m8a.xlarge` on `linux/amd64` (architect,
  2026-11-26, for v0.12-T01, pin P41), and from v1.15 `m8a.4xlarge` on `windows/amd64` (D206 G4b), whose column has C
  types at `2xl` and `4xl` (D206 G4f).

### Conformance cases for v0.07

**Each behavior below can be shown through the lease CLI with stand-ins, and MUST be a conformance
case of E0.07-T04-S01** (card #0143; D53). Each runs in the harness's throwaway home
([conformance.md](conformance.md)), writes `hosts.json`, `projects.json` and a held `provision.lock`
there itself where it needs them, and sets `AGENTSPACE_PROVISION_CMD` to a stand-in that records
its arguments, working folder, standard input, the four variables of its environment that the
detached start sets, and its start time, and makes no host. **A check whose `create` or `get` could
start a run MUST set `AGENTSPACE_PROVISION_CMD` to such a stand-in** (pin P12, architect,
2026-11-20, for v0.07-T01), so that no check ever starts a real provisioning run. In a throwaway
home with no `projects.json`, a supported `create` for any project but `swimcoach` now answers
`unsatisfiable` with `no_capacity`, and from v1.0-T04 one for `swimcoach` too, unless the case's
`hosts.json` holds a record of it (D128), and **from v1.13 every such `create`, supported or not, fails
with `unknown_project`** (D191 U1), so an existing lease CLI case that uses another project changes
with this release; the harness's change for it is E0.07-T04-S01's (pin P12).

| Case | What it shows | Where the rule is |
|---|---|---|
| C1 | A supported `create` for a project with no record and not on the list fails with `unknown_project`, exit 3, whose message quotes the project; no lease is recorded; no lease folder or alias file is made; the host registry is not written; the stand-in is not started (D191 U1; until v1.13 it answered `unsatisfiable` with `no_capacity`) | [`check_project`](#check_project) |
| C2 | An unsupported `create` for such a project fails with `unknown_project` too, and for a listed project with no record it lists its `unsupported_*` reasons and no `no_capacity`; neither writes a host registry (D191 U1, pin N3; until v1.13 the first answered as the second) | [`check_project`](#check_project); [Where it places a lease](#where-it-places-a-lease) |
| C3 | A `create` for `swimcoach` with no `hosts.json` fails with `unknown_project`, since a missing registry holds no record and no entry names `swimcoach` (D128, D191 U1; until v1.13 it answered `unsatisfiable` with `no_capacity`), starts nothing, makes no alias file, and leaves `hosts.json` absent; until v1.0-T04 it answered `ready` with v0.06's alias bytes. With swimcoach's record, `agentspace-host-swimcoach`, `ready` beside another `ready` host, a `swimcoach` lease has the alias of [state.md, A lease alias for a host](state.md#a-lease-alias-for-a-host), `HostKeyAlias agentspace-host.swimcoach` and then `UserKnownHostsFile`, as any project's has, and starts nothing | [Where it places a lease](#where-it-places-a-lease) |
| C4 | A `create` for a project whose record is `ready` answers `ready`, with the alias of [state.md, A lease alias for a host](state.md#a-lease-alias-for-a-host), and starts nothing | [Where it places a lease](#where-it-places-a-lease) |
| C5 | A `create` for a listed project with no record answers `pending`, exit 0, a document that validates, with no `expires_at`, `ssh` or `reasons`; makes no lease folder or alias file; adds the record `creating` with `last_attempt_at` within the command's run; and starts the stand-in once, with exactly `provision -Host <project>` | [Starting a provisioning run](#starting-a-provisioning-run) |
| C6 | The `create` does not wait for the run: a stand-in that runs for a minute is still running after the `create` has exited, and goes on to finish | [Starting a provisioning run](#starting-a-provisioning-run), the detached start |
| C7 | The stand-in's working folder is the home folder, it reads nothing from its standard input, nothing it writes to its standard output or standard error reaches the CLI's (stdout holds exactly one document, stderr nothing), its `USERPROFILE` is the CLI's, made full, `AGENTSPACE_STATE_DIR` and `AGENTSPACE_SSH_DIR` are the CLI's, each made full, given relative, and `AGENTSPACE_PROXY_COMMAND` is the CLI's exactly, not made full, where the CLI had them set and not empty, and each is absent where the CLI had it unset or empty | [Starting a provisioning run](#starting-a-provisioning-run), the detached start |
| C8 | A second `create` or a `get` of the project within 5 minutes of `last_attempt_at` answers `pending` and starts nothing, and leaves `last_attempt_at` as it was | [Starting a provisioning run](#starting-a-provisioning-run), step 2 |
| C9 | A record `failed` or `creating` whose `last_attempt_at` is 5 minutes or more before now: a `create` starts the stand-in once, and sets `state` `creating` and `last_attempt_at` to now | [Starting a provisioning run](#starting-a-provisioning-run), steps 2 and 4 |
| C10 | With the project's `provision.lock` held by the check, a `create` or `get` starts nothing, and leaves the record's `state` and `last_attempt_at` as they were | [Starting a provisioning run](#starting-a-provisioning-run), step 2 |
| C11 | A `get` of a `pending` lease leaves the lease state file byte for byte as it was, whether it starts the stand-in or not, and prints the lease as stored | [check_pending](#check_pending) |
| C12 | A `get` of a `pending` lease whose host's record is `ready`, with `last_attempt_at` absent or 5 minutes or more before now, starts the stand-in once, with exactly `provision -Host <project>`; sets the record's `last_attempt_at` to now; leaves the lease state file byte for byte as it was, with no lease folder or alias file made; and prints the lease `pending`. A second `get` within 5 minutes starts nothing | [Starting a provisioning run](#starting-a-provisioning-run), from `check_pending` |
| C13 | A `get` of a `pending` lease succeeds, exit 0 with the lease, when `hosts.json` is not valid, when `AGENTSPACE_PROVISION_CMD` names no file, and while the check holds `hosts.lock`; in each, it starts nothing and returns within 20 seconds. From v1.14 stderr holds exactly one warning line in the first, that the records could not be read, and in the second, that the try could not be started, and nothing in the third (D197 W3, W4) | [check_pending](#check_pending) |
| C14 | `list` never starts the stand-in, whatever its leases' states | [The boundary](#the-boundary) |
| C15 | `release` of a `pending` lease records it `released` with no `expires_at`, starts nothing and leaves the host registry as it was | [Release a lease](#release-a-lease) |
| C16 | A `create` that would start a run, with `AGENTSPACE_PROVISION_CMD` naming no file, fails with `internal`, records no lease, and leaves the host registry as it was; its message has no path | [Starting a provisioning run](#starting-a-provisioning-run) |
| C17 | A supported `create` with a `hosts.json` that does not validate fails with `internal` and records nothing; so does one for a project with no record in a valid `hosts.json`, with a `projects.json` that does not validate | [Where it places a lease](#where-it-places-a-lease) |
| C18 | A `.cmd` stand-in is started through `cmd.exe /d /c`, and receives the same three arguments | [Starting a provisioning run](#starting-a-provisioning-run), the program |
| C19 | A record in state `ready` never has its `state` changed by the driver: a `get` that starts the stand-in for it, and a `get` whose `AGENTSPACE_PROVISION_CMD` names no file, each leave its `state` `ready` and its `instance_id` as they were, the first changing only `last_attempt_at` and the second nothing. From v1.14 the first writes nothing to stderr, and the second the one line that says the try could not be started (D197 W4) | [Starting a provisioning run](#starting-a-provisioning-run), steps 3 and 4 |
| C20 | A `create` for a project whose record is `ready`, while another lease of the project is `pending`, answers `ready` and starts nothing, whatever the record's `last_attempt_at` | [Starting a provisioning run](#starting-a-provisioning-run), from place |
| C21 | A damaged project list fails a supported `create` with `internal`, including one for a `ready` or `creating` record (D261 G7) | [Where it places a lease](#where-it-places-a-lease) |
| C22 | With `hosts.lock` held by the check: a `create` for a listed project with no record, whose hold is let go after under 30 seconds, succeeds as C5 says once it is let go; one whose hold lasts past 30 seconds fails with `internal`, records no lease, leaves the host registry as it was and starts nothing | [Where it places a lease](#where-it-places-a-lease) |
| C23 | A `create` for a listed project with no record, while the check holds the project's `provision.lock`, answers `pending`, adds the record `creating` with no `last_attempt_at`, and starts nothing | [Starting a provisioning run](#starting-a-provisioning-run), steps 2 and 4 |
| C24 | A `create` for a project whose record is `creating` or `failed`, and that is not on the project list (none, or one that does not list it), answers `pending` and starts the stand-in once: the record wins over the list | [Where it places a lease](#where-it-places-a-lease) |
| C25 | A `get` of a `pending` lease whose project has no record (the check removes it after the `create`): for a listed project, it adds the record `creating` and starts the stand-in once; for one not listed, it writes nothing to the host registry, starts nothing and prints the lease `pending`, exit 0, from v1.14 with the one warning line that says its project is not on the list (D197 W3) | [Starting a provisioning run](#starting-a-provisioning-run), from `check_pending` |
| C26 | A `get` of a `pending` record with no `driver`, or with a `driver` the CLI does not have, written by the check, prints it, exit 0, starts nothing and leaves the host registry as it was | [check_pending](#check_pending) |
| C27 | With no host's folder before the `create`, the driver made `hosts\<project>\` and the stand-in was started; the case never asserts on `provision.log`, since a stand-in writes no log (operator.md's `provision` case does) | [Starting a provisioning run](#starting-a-provisioning-run), the detached start |
| C28 | A variable set only in the CLI's environment, under a name of the check's own that the logon environment does not hold, is absent from the stand-in's environment | [Starting a provisioning run](#starting-a-provisioning-run), the detached start |
| C29 | The run inherits no lock: while a stand-in started by a `create` is still running, a second `create` in the same state folder, and a `release` of the first lease, each succeed within their 30 seconds | [Starting a provisioning run](#starting-a-provisioning-run), the detached start |
| C30 | A relative `AGENTSPACE_PROVISION_CMD`, with the CLI's working folder other than the home folder, is made full against the CLI's working folder: the stand-in it names is started | [Starting a provisioning run](#starting-a-provisioning-run), the operator program |
| C31 | With `AGENTSPACE_PROVISION_CMD` naming no file, a `create` whose run is due fails with `internal` (C16), while the same `create` with no run due, for a record whose `last_attempt_at` is under 5 minutes before now, answers `pending` and leaves the host registry as it was | [Starting a provisioning run](#starting-a-provisioning-run), step 3 |
| C32 | With no CA, a supported `create` for a listed project with no record fails with `internal`, records no lease, leaves the host registry as it was and starts nothing; its message is lease-api.md's for a missing CA | [Where it places a lease](#where-it-places-a-lease) |

**What no stand-in for the lease CLI shows:** [`place_pending`](#place_pending), which only a
provisioning run calls, and a run's own records, among them that a run on a `ready` host keeps it
`ready` whether its steps succeed or fail. Their cases are the operator's, through `provision` and
operator.md's test seam (E0.07-T04-S02), and D53's live check of a first agentspace lease that
becomes `ready`.

### Conformance cases for v0.08

**Each behavior below can be shown through the lease CLI with stand-ins, and MUST be a conformance
case of E0.08-T04-S02** (D59, D62, D63). Every case shows a rule that is architect, 2026-11-21,
for v0.08-T01, R1, R3 and R4 by its S03 marks, and R7's spared ancestor's child, R15's second walk
and every line that counts two walks by pin P23, and R7's count of one and R15's lack of any
timing assumption by pin P26. E0.08-T03-S04 (#0180) builds what they show.
Each runs in the harness's throwaway home ([conformance.md](conformance.md)).
- **The stand-in clients are programs the harness builds**, each of which waits until it is ended,
  whatever its arguments, and starts any child its check asks for. A check copies one into a folder
  of its own in its throwaway home, under the image file name it needs, `ssh.exe` or
  `agentspace-ssh-proxy.exe`, and starts it with the command line the case gives. **A check MUST
  NOT copy, open or start the installed programs as stand-ins**, nor any `ssh.exe` of Windows'
  (AGENTS.md, Terry's real files).
- **A stand-in is told what to do by a file beside its program**, which the check writes before it
  starts it and the stand-in reads once, at its start: which children to start, each with its
  image file name and command line, for R2, the file to write and what to watch, and for R15, the
  child whose exit it holds and the one child to start once its first is ended. Its command
  line is the case's alone, and tells it nothing; the file's form is the harness's.
- **A stand-in's command line MAY name another program than its image**: a check starts it with
  its own image and the case's command line, first token included. So the quoted row of R3, whose
  first token is `C:\Windows\System32\OpenSSH\ssh.exe`, runs the stand-in, never Windows' own
  `ssh.exe`, and shows that the image file name is read from the process and never from the first
  token.
- **Every stand-in a check starts, the check ends at its close**, so a failed case leaves none
  running.
- **A check asserts on the stand-ins it started, by process ID, and on nothing else of the laptop's
  process list.** It MUST NOT list, print or log any other process's command line.
- **A case that starts a stand-in MUST make its leases with `create`, or seed a lease ID that is a
  UUIDv4 drawn at random for that run, and MUST NOT use a fixed ID**, so that no process of
  Terry's can match the case's aliases.
- **`<a>` is the released lease's alias**, and `<b>` the alias of another `ready` lease in the same
  state folder. Where a case uses the examples table, `<a>` stands in for its example alias: in
  capitals for the row that writes it so, and cut short by its last four characters for the row
  whose alias is shorter.

| Case | What it shows | Where the rule is |
|---|---|---|
| R1 | `release` of a `ready` lease with a stand-in `ssh.exe <a>` running, which has a stand-in `agentspace-ssh-proxy.exe <a>` as its child and a grandchild of any name: all three are ended; exit 0; the document is the one v0.07's `release` prints for the lease, and standard error is empty; `release.log` gains exactly one line, `lease=<id>` and `Ended 1 of the lease's connections.` | [Each with its tree](#each-with-its-tree), [The count](#the-count) |
| R2 | The order: a stand-in `ssh.exe <a>` that writes, every 100 milliseconds, whether the alias file exists, has written that it does in its last line before it was ended; the alias file and the lease folder are gone after the `release` | [The order of a release](#the-order-of-a-release) |
| R3 | Every `ssh.exe` command line of the table's "Yes" rows in [An ssh client's destination](#an-ssh-clients-destination), each a stand-in of its own, is ended by one `release`, and the line logs their count | [An ssh client's destination](#an-ssh-clients-destination) |
| R4 | Every `ssh.exe` command line of the table's "No" rows, each a stand-in of its own, is still running after the `release`, and so are `ssh.exe <b>`, `agentspace-ssh-proxy.exe <b>`, and a stand-in under another image file name whose only argument is `<a>` | [Which processes are the alias's clients](#which-processes-are-the-aliass-clients) |
| R5 | A stand-in `agentspace-ssh-proxy.exe <a>` with no `ssh.exe` above it is ended, and counted; `agentspace-ssh-proxy.exe <a> extra` is not | [Which processes are the alias's clients](#which-processes-are-the-aliass-clients) |
| R6 | A stand-in in the keeper's holder form, `ssh.exe -N -o ExitOnForwardFailure=yes -o ConnectTimeout=120 <a>`, is ended, and the keeper's files in the throwaway state folder are byte for byte as they were | [Which processes are the alias's clients](#which-processes-are-the-aliass-clients) |
| R7 | A `release` started as the child of a stand-in `ssh.exe <a>`, which has a second stand-in child of any name beside it, leaves that stand-in and that second child running, succeeds with exit 0 and its usual document, deletes the alias file and the lease folder, and logs `Ended 0 of the lease's connections; 1 could not be ended.`, since the spared stand-in is counted once in a release, though both walks find it (architect, 2026-11-21, for v0.08-T01, pin P26); the check's own process is never ended | [Which processes are the alias's clients](#which-processes-are-the-aliass-clients), the release's own process and its ancestors |
| R8 | `release` of a `released` lease, with a stand-in `ssh.exe <a>` started after the first `release`, ends it, exit 0, prints the lease with its first `released_at`, and logs a line | [The order of a release](#the-order-of-a-release), for which leases |
| R9 | `release` of a `pending` lease that carries a `driver` ends nothing (a stand-in `ssh.exe <b>` keeps running), exit 0, its document as v0.07's, and logs `Ended 0 of the lease's connections.` | [The order of a release](#the-order-of-a-release) |
| R10 | `release` whose alias file belongs to another lease fails with `internal` as before v0.08, a stand-in `ssh.exe <a>` keeps running, and `release.log` gains no line | [The order of a release](#the-order-of-a-release), step 1 |
| R11 | With `release.log` made a folder by the check, `release` still ends the stand-in, succeeds with exit 0 and the same document, and writes nothing to standard error | [Where the count is logged](#where-the-count-is-logged) |
| R12 | `release` with no client running succeeds as v0.07's did and logs `Ended 0 of the lease's connections.`, and an `unsatisfiable` lease's `release` logs no line | [The order of a release](#the-order-of-a-release) |
| R13 | With ten stand-in clients of `<a>`, `release` returns within 15 seconds of its start, and ends all ten | [Each with its tree](#each-with-its-tree) |
| R14 | `release` of an `expired` lease, one made with the shortest TTL, 60 seconds, and released once its `expires_at` has passed, with a stand-in `ssh.exe <a>` running: the stand-in is ended, exit 0, the lease is printed `released` with its `expires_at`, the alias file and the lease folder are gone, and `release.log` gains `Ended 1 of the lease's connections.` | [The order of a release](#the-order-of-a-release), for which leases |
| R15 | The second walk (#0183), with no timing assumed (architect, 2026-11-21, for v0.08-T01, pin P26; made without a race, 2026-12-28, #0599): a stand-in under another image file name, standing for the desktop app, which is itself no match, starts two stand-ins `ssh.exe <a>` as its children, the first and the held one, and once the first is ended starts exactly one new matching client, a second `ssh.exe <a>`, outside the first one's tree, so that nothing respawns after the release. After one `release`: no stand-in `ssh.exe <a>` is running, the parent stand-in still is, exit 0, and `release.log` gains one line that is `Ended 3 of the lease's connections.` The case never asserts which of the later walks ended the second client. **The second client MUST be running before any walk after the first begins.** The parent stand-in sees to it: it is the held client's debugger, and Windows does not let a process finish its exit before its debugger lets that exit go on. The first walk ends both clients and waits for the held one ([Each with its tree](#each-with-its-tree)), which the parent stand-in lets go only once the second client is there and recorded: it has recorded the client's start, and the client has recorded itself. A client that is still starting when a walk ends its console host ends by itself, and a release rightly does not count it ([The count](#the-count)). **It MUST NOT hold it for more than 5 seconds**, half of what a walk waits. When the second client is not there and recorded by then, when its start fails, or when the held client's exit was not held, the case fails with that as its one reason, and does not judge the release by it. The case is made once, and nothing is reported SKIPPED. The hold changes how long the first walk lasts and nothing else of a release. A client that comes back after the release's last look is outside what a release claims ([Release a lease](#release-a-lease)), and the case does not try one. E0.08-T03-S04 (#0180)'s crate test proves the second walk itself, with a test-only pause between the first walk and the alias file's deletion that exists only under `cfg(test)` ([How it is checked](#how-it-is-checked)) | [The order of a release](#the-order-of-a-release), the second walk; [Where the count is logged](#where-the-count-is-logged) |

**What no stand-in shows,** and so the crate's own tests show
([How it is checked](#how-it-is-checked)): another user's process, a termination refused, a client
that exits during the walk, a process list that cannot be read, the line's forms that say a look
failed, and the second walk itself, which only a pause between the walks can separate from the first
(architect, 2026-11-21, for v0.08-T01, pin P26). **The desktop app's own
connections** are shown only live, in E0.08-T06-S02 (D62).

### Conformance cases for v0.09

**Each behavior below can be shown through the lease CLI with stand-ins, and MUST be a conformance
case of E0.09-T04-S01** (card #0205; written by #0197; D70, D71). Each runs in the harness's throwaway home
([conformance.md](conformance.md)), and writes there itself the `hosts.json` it needs, each `ready`
record with the `instance_type` the case names or with none, the `projects.json` it needs, a held
`provision.lock` where it needs one, and any lease record it needs a lease of the project to be
(a `pending`, a `released`, an `unsatisfiable`, or a stored `ready` record whose `expires_at` is
past or to come), into `leases.json`, as C26 writes its records.
- **A check whose `create` or `get` could start a run MUST set `AGENTSPACE_PROVISION_CMD` to v0.07's
  recording stand-in** (pin P12, architect, 2026-11-20, for v0.07-T01). From v0.09 that is every
  `create` of a supported request on a `ready` record that rows 1, 2 or 6 of
  [On a `ready` host](#on-a-ready-host) answer `pending`, `swimcoach`'s included.
- **A live `ready` lease of the project is made with `create`, at the host's exact size, or written
  as a stored `ready` record with an `expires_at` after the case's run**; a written one needs no
  lease folder or alias, since place reads only the record. **A size no backend has is `xxl`**, and
  `XXL` where a case needs upper case (D71).
- **A `pending` lease of the project is written as a stored `pending` record**, with the EC2
  driver's name as its `driver` and a size in `SIZES` unless the case says otherwise.
- **`<project>` is a project of the case's own with a record** (in Z16, one with none until its
  first `create`), other than `swimcoach` unless the
  case names it; `<t:s>`, `<t:m>`, `<t:l>` and `<t:xl>` stand for `c9g.large`, `c9g.xlarge`,
  `c9g.2xlarge` and `c9g.4xlarge` from v1.16 (D217 M1), and for the `m9g` types of those sizes until then ([Sizes and instance types](#sizes-and-instance-types)).
- **"Starts nothing"** means the stand-in is not started; **"the registry as it was"** means
  `hosts.json` byte for byte as the case wrote it.

| Case | What it shows | Where the rule is |
|---|---|---|
| Z1 | For each of `s`, `m`, `l`, `xl`, from v1.13 `2xl` (D193) and from v1.15 `4xl` (D206 G4d), with no other lease of the project: a `create --size <size>` for a record `ready` at that size's type answers `ready`, exit 0, a document that validates, whose `size` is the size asked for and that names no type; it starts nothing and leaves the registry as it was | [On a `ready` host](#on-a-ready-host), row 3 |
| Z2 | For a known project (from v1.13, D191 U1), `create --size xxl`, and `create --size XXL`, answer `unsatisfiable` with exactly one reason, `unsupported_size`, whose message is byte for byte `Size 'xxl' is not supported; v0 supports sizes s, m, l, xl, 2xl and 4xl, and xs on linux/arm64 and linux/amd64.` (from v1.15, D206 G4d; from v1.13 to v1.14, D193, it ended `sizes s, m, l, xl and 2xl, and xs on linux/arm64 and linux/amd64.`; from v1.0 to v1.12, D131, it ended `sizes s, m, l and xl, and xs on linux/arm64 and linux/amd64.`, and before v1.0 `sizes s, m, l and xl.`); neither needs a CA, depends on `hosts.json` (one that does not validate gives the same answer), writes the registry or starts anything. With `--platform windows/arm64` as well, the reasons are `unsupported_platform` then `unsupported_size`, in the contract's order; with `--platform windows/arm64 --size l`, the one reason is `unsupported_platform` (pin P9; from v0.12 the unsupported platform is `windows/arm64`, since `windows/amd64` is supported: architect, 2026-11-26, for v0.12-T01, pin P20) | [What it supports](#what-it-supports) |
| Z3 | With a live `ready` lease of the project, a record `ready` at `<t:l>`: `create --size m` and `create --size s` each answer `ready`, with the alias of the project's host and the document's `size` the size asked for; each starts nothing and leaves the registry as it was. With a record at `<t:m>`, `create` with the default size answers `ready` the same way. From v1.13, a record at the type of `2xl` serves every smaller size the same way (D193), and from v1.15 one at the type of `4xl` (D206 G4d) | [On a `ready` host](#on-a-ready-host), rows 3 and 4 |
| Z4 | With a live `ready` lease of the project, a record `ready` at `<t:m>`: `create --size l`, `create --size xl`, from v1.13 `create --size 2xl` (D193) and from v1.15 `create --size 4xl` (D206 G4d) each answer `unsatisfiable`, exit 0, with exactly one reason, `no_capacity`, whose message is byte for byte D66's with the project and the size asked for; each makes no lease folder and no alias file, starts nothing, leaves the registry as it was, and leaves every other record of `leases.json` as it was | [On a `ready` host](#on-a-ready-host), row 5 and the message |
| Z5 | With no live `ready` lease of the project and a record `ready` at `<t:m>` whose `last_attempt_at` is absent: `create --size l` answers `pending`, exit 0, a document that validates with no `expires_at`, `ssh` or `reasons`, and no lease folder or alias file; the stand-in is started once, with exactly `provision -Host <project>`, three arguments and no `-InstanceType`; the record keeps `state` `ready`, its `instance_type` and its `instance_id`, and gains `last_attempt_at` within the command's run. The same for a record at `<t:xl>` and `create --size m`, the host to be made smaller | [On a `ready` host](#on-a-ready-host), row 6; [Starting a provisioning run](#starting-a-provisioning-run), the program |
| Z6 | None of these holds a host's size: a stored `ready` lease of the project whose `expires_at` is past, a `released` one and an `unsatisfiable` one, and a live `ready` lease of another project. With all of them and a record `ready` at `<t:m>`, `create --size xl` answers `pending` and starts the stand-in, as Z5, never `unsatisfiable` | [On a `ready` host](#on-a-ready-host), the live `ready` leases |
| Z7 | Expiry is decided by the reading's time: a lease made with `--ttl 1m` at the host's exact size holds it, so `create --size xl` answers `unsatisfiable` with `no_capacity`; once its `expires_at` has passed, the same `create` answers `pending` and starts the stand-in | [On a `ready` host](#on-a-ready-host), the live `ready` leases |
| Z8 | A record `ready` with no `instance_type` (D67): with no live `ready` lease of the project, `create` with the default size answers `pending` and starts the stand-in, the record staying `ready` with no `instance_type`; with a live `ready` lease of the project, the same `create`, and a `create --size s`, answer `pending` too, never `unsatisfiable`, and start the stand-in when a run is due. The same answers for a record whose `instance_type` is `m9g.24xlarge` (`m9g.8xlarge` until v1.13, D193, and `m9g.16xlarge` until v1.15, D206 G4d), which the map does not hold and which meets no size (architect, 2026-11-23, for v0.09-T01, pins P2 and P14) | [On a `ready` host](#on-a-ready-host), row 2 (pins P2 and P14) |
| Z9 | Place's side of a run's deploy step (architect, 2026-11-23, for v0.09-T01, pin P26), with the project's `provision.lock` held by the check and no live `ready` lease of the project. With the record `ready` and no `instance_type`, as a run's deploy step leaves it from its step 2 until its read-back: `create` with the default size answers `pending`, starts nothing, since no run is due while the lock is held, and leaves the registry as it was. With the record `ready` at `<t:m>`, as the read-back leaves it: the same `create` answers `ready`, starts nothing and leaves the registry as it was, the held lock changing nothing | [On a `ready` host](#on-a-ready-host), rows 2 and 3; [A resizing run](#a-resizing-run) |
| Z10 | With no live `ready` lease of the project, a record `ready` at `<t:m>` whose `last_attempt_at` is under 5 minutes before now: `create --size l` answers `pending`, starts nothing and leaves the registry as it was; a `get` of that lease after the check sets `last_attempt_at` 5 minutes or more before now starts the stand-in once, with exactly `provision -Host <project>` | [Starting a provisioning run](#starting-a-provisioning-run), steps 2 and 4, and from `check_pending` |
| Z11 | With no CA, a `create` that would answer `pending` on a `ready` record (Z5's) fails with `internal`, records no lease, leaves the registry as it was and starts nothing; one that would answer `unsatisfiable` with `no_capacity` (Z4's) answers it, with no CA | [On a `ready` host](#on-a-ready-host), the CA bullet |
| Z12 | Swimcoach's host: with `hosts.json` holding swimcoach's record `ready` at `<t:m>`, a `create` for `swimcoach` with the default size and no other lease answers `ready` with its host's alias bytes, those of [state.md, A lease alias for a host](state.md#a-lease-alias-for-a-host), and starts nothing; with `--size l` it answers `pending` and starts the stand-in once, with exactly `provision -Host swimcoach` | [On a `ready` host](#on-a-ready-host); [What is true of today's hosts](#what-is-true-of-todays-hosts) |
| Z13 | A live `ready` lease recorded under another `AGENTSPACE_STATE_DIR` does not hold the host: with one in a second state folder, and none in the case's own, a `create --size xl` in the case's own state folder, for a record `ready` at `<t:m>`, answers `pending` | [On a `ready` host](#on-a-ready-host), the state folder |
| Z14 | While the project has a `pending` lease of the EC2 driver at a size in `SIZES`, every new lease of it is `pending` (pin P2): with a record `ready` at `<t:m>`, a stored `pending` lease of the project at `l`, and with and without a live `ready` lease of the project, `create` with the default size and `create --size s` each answer `pending`, never `ready` or `unsatisfiable`, and leave the `pending` record as it was. The stand-in is started once when the record's `last_attempt_at` is absent or 5 minutes or more before now, and not at all when it is under 5 minutes before now (architect, 2026-11-23, for v0.09-T01, pin P27). A stored `pending` record of the project with a size outside `SIZES`, or with another `driver`, does not hold the project's leases: with it alone, `create` with the default size answers `ready` (pin P20) | [On a `ready` host](#on-a-ready-host), row 1 |
| Z15 | With no `hosts.json`, no record is implied (D128, which ends pin P2c's implied `instance_type` `m9g.xlarge` for the box): a `create` for `swimcoach` with no `projects.json` fails with `unknown_project` (D191 U1; until v1.13 it answered `unsatisfiable` with `no_capacity`), with the default size and with `--size l`, starts nothing and leaves `hosts.json` absent. Until v1.0-T04 the default size answered `ready` with v0.06's alias bytes, and `--size l` `pending` with one start of `provision -Host swimcoach` | [Where it places a lease](#where-it-places-a-lease) |
| Z16 | No type is written that a stack did not report (architect, 2026-11-23, for v0.09-T01, pin P31): with no `hosts.json` and a `projects.json` listing `<project>`, a `create` for `<project>` with the default size answers `pending`, starts the stand-in once, with exactly `provision -Host <project>`, as C5, and leaves a `hosts.json` that validates and holds `<project>`'s new `creating` record alone, with no `instance_type` (D128). Until v1.0-T04 the file's first record was the seed's box record, `ready` with no `instance_type`, on which a later `create` for `swimcoach` answered `pending` by row 2 | [Where it places a lease](#where-it-places-a-lease); [Starting a provisioning run](#starting-a-provisioning-run), step 4; [On a `ready` host](#on-a-ready-host), row 2 |

**Cases of earlier releases that change with v0.09** (architect, 2026-11-23, for v0.09-T01, pin
P3). Each seeds a `ready` record with no `instance_type`, which row 2 answers `pending` on T03's
build, or depends on a rule that row 1 changes:
- **C3, its second case, and both cases of C4** write a `hosts.json` whose `ready` records have no
  `instance_type`, and expect `ready` and no run. On T03's build each answers `pending` and starts
  the stand-in, until its records are seeded with `instance_type` `m9g.xlarge`.
- **C20** expects `ready` and no run for a `create` on a `ready` record while another lease of the
  project is `pending`. Row 1 answers it `pending` whatever the record's `instance_type`, so C20
  changes by the rule, not only by its seeding, and its new form is Z14's.
- **C3's first case and C21's `swimcoach` case** have no `hosts.json`, so with pin P2c they are
  unchanged. From v1.0-T04 both change: C3's first case answers `no_capacity`, and from v1.13
  `unknown_project` (D191 U1), and C21's
  `swimcoach` case plants swimcoach's record in its `hosts.json` (D128). Every other case of C1 to C32 either writes no `ready` record, or reaches one only
  through `get`, `list` or `release`, which v0.09 does not change, or expects an answer that comes
  before the record's type is read (`no_capacity` for a project with no record, `internal` for a
  registry that does not validate).
- **Every earlier lease CLI case that seeds a `ready` host through the harness**, beyond C1 to
  C32, expects `ready` for a default `create` and so changes the same way.
- **The seeding lands in T03** (pin P3): E0.09-T03-S01 (#0203) makes
  `conformance/lease-cli/harness.ps1`'s `Add-ConformanceReadyHost` write `instance_type`
  `m9g.xlarge` on every `ready` record it seeds, by default, with an opt-out for the cases of a
  missing type; E0.09-T03-S02 (#0204) gives the same default to any operator helper that seeds a
  `ready` record for a place or provision case. **C3's second case and C4 are seeded by
  `New-PgHostRecord` in `conformance/lease-cli/test-unmet-host-alias-bytes.ps1`, not by
  `Add-ConformanceReadyHost`**, and E0.09-T03-S01 (#0203) owns that helper too, with the same
  default (architect, 2026-11-23, for v0.09-T01, pin P29).

**What no stand-in for the lease CLI shows,** and where each is shown instead:
- **`SIZES`, `instance_type_for`, `meets` and `resize_target`, each over its whole domain**, among
  them a type and a size given in upper case, an empty text, a type the map does not hold, and
  `pending` records of another project, of another state and with a size outside `SIZES`: the crate
  `agentspace-driver-ec2`'s own tests, E0.09-T02-S02.
- **Place's decision over stand-in files, row by row, and `place_pending`'s two passes**: that it
  places only the leases the host meets, answers `unsatisfiable` with `no_capacity` a lease it does
  not meet while a live `ready` lease holds the host, whatever the lease's place in the file, leaves
  such a lease `pending` when none does, and changes no other member of the record: the crate's own
  tests, E0.09-T03-S01. **A run's `place_pending` through `provision` and operator.md's test seam**,
  and **the type a run's deploy step passes**, `resize_target`'s or none when a live `ready` lease
  holds the host, its removal and read-back of the record's `instance_type`, and its failure
  before any AWS call, with the type removed, when the lease state file cannot be read or does
  not validate: the operator's cases, E0.09-T04-S02
  ([operator.md, provision](operator.md#provision)).
  **Pin P26's order as the stack's deploy sees it**, where operator.md's test seam can show it: the
  AWS stand-in, called for the stack's deploy, finds the record with no `instance_type` and the
  lease state lock free, the same cases.
- **Place's `internal` answer when the lease state file cannot be read under its caller's hold**,
  with `<why>` `agentspace's lease records could not be read` (architect, 2026-11-23, for
  v0.09-T01, pin P19), which only a file changed or lost under the lock gives, and **step 3.4 of
  [`place_pending`](#place_pending), its removal of a lease's leftover credential files before it
  answers the lease `unsatisfiable`**, ending nothing and logging nothing (pin P21): the crate's own
  tests, E0.09-T03-S01.
- **Pin P26's order against a `create` that runs at the same time**, wholly before the deploy
  step's first lock or wholly after it, which no stand-in through the lease CLI can time:
  `agentspace-sync`'s own tests of provision's deploy step, E0.09-T03-S02 (#0204), which can hold
  the lease state lock as a `create` does.
- **A host's type changing, and everything that needs a real host**: D70's live checks on
  agentspace's host, E0.09-T05-S01, one for each of these:
  - **Bigger:** with the host stopped and no live lease, `create --size l` answers `pending`,
    becomes `ready`, and `nproc` over its alias prints 8. The lease document names only the size.
  - **Met at once:** with that lease live, `create --size m` answers `ready`, on the same host.
  - **Refused:** with that lease live, `create --size xl` answers `unsatisfiable` with `no_capacity`
    and D66's message, and the host's type and state are unchanged.
  - **Smaller:** once every lease is released, `create` with the default size answers `pending`,
    and the host comes back as `m`, four vCPUs.
  - **Unsupported:** `create --size xxl` answers `unsatisfiable` with `unsupported_size`, makes no
    AWS call and starts no run.
  - **The first lease after the install:** the host's record gains `instance_type` by its run
    (D67).
  - **The guard:** `guard.log` and `status -All` show no stop of the host during a resize, and the
    host is `stopped` within D56's bound after the last release.
- **The box, swimcoach's host until v1.0-T04 (D128), was not resized live** (D70): its first lease
  after v0.09's install recorded its type at `m`, which changed nothing on it, shown by its registry
  record and `status -Host swimcoach`.

### Conformance cases for v0.10

**Each behavior below can be shown through the lease CLI with stand-ins, and MUST be a conformance
case of E0.10-T04-S01** (card #0221; D77, with pins P22, P24 and P31, architect, 2026-11-24, for
v0.10-T01). **They are the cases of the v0.09 section's kind**, with its seeding rules: each runs
in the harness's throwaway home, writes there the `hosts.json` it needs, a `ready` record with
`instance_type` `m9g.xlarge` unless the case says otherwise, and `AGENTSPACE_PROVISION_CMD` set to
v0.07's recording stand-in.
- **The lease CLI's stand-in provision writes nothing to `hosts.json`**, so it never records a
  success. **A case that needs one seeds `last_success_at` itself**, in the record it writes, in
  state.md's timestamp form.
- **`C8`, `C12`, `Z10` and `Z14` stay as written**: their records carry no `last_success_at`, and their
  hosts no `run-refused` note, so they show the 5 minutes unchanged.
- **`<project>` is a project of the case's own** with a `ready` record at `<t:m>` and no live
  `ready` lease, and "starts nothing" and "the registry as it was" mean what the v0.09 section says.

| Case | What it shows | Where the rule is |
|---|---|---|
| Y1 | A success at or after `last_attempt_at` makes the next start at once: with `last_attempt_at` 1 minute before now and `last_success_at` 30 seconds before now, a `get` of a stored `pending` lease of the project starts the stand-in once, with exactly `provision -Host <project>`, sets `last_attempt_at` to now, and leaves the record with no `last_success_at` and every other member as it was; a `create --size l` on the same seed, in a case of its own, starts it once the same way and answers `pending` | [Starting a provisioning run](#starting-a-provisioning-run), steps 2 and 4 |
| Y2 | An older or absent success waits 5 minutes: with `last_attempt_at` 1 minute before now, and `last_success_at` 2 minutes before it (in one case) or absent (in another), a `get` of the `pending` lease and a `create --size l` each start nothing and leave the registry as it was; with `last_attempt_at` 5 minutes or more before now, in either case, each starts the stand-in once | [Starting a provisioning run](#starting-a-provisioning-run), step 2 |
| Y3 | Equal seconds follow pin P24: with `last_success_at` equal to `last_attempt_at`, 1 minute before now, a `get` starts the stand-in once, and removes `last_success_at` in the write that sets `last_attempt_at`; a second `get` straight after it starts nothing and leaves the registry as that write left it | [Starting a provisioning run](#starting-a-provisioning-run), steps 2 and 4 |
| Y4 | A run whose placing failed or left a lease writes no success (pin P22): a record as such a run leaves it, `last_attempt_at` 1 minute before now and no `last_success_at`, beside a stored `pending` lease of the project, answers a `get` and a `create --size l` as Y2's absent case does, and the next start comes once `last_attempt_at` is 5 minutes old | [Starting a provisioning run](#starting-a-provisioning-run), step 2, and "After the run" there |
| Y5 | A held lock still stops a start that a success would make due: with `last_success_at` at or after `last_attempt_at` and the project's `provision.lock` held by the check, a `get` and a `create --size l` start nothing and leave the registry as it was | [Starting a provisioning run](#starting-a-provisioning-run), step 2 |

**What no stand-in for the lease CLI shows,** and where each is shown instead:
- **A run's own writing of `last_success_at`**, after step 9's placing returned without error and no
  lease was failed or left, and under `hosts.lock` alone with `provision.lock` still held; its
  failed write logged as `success failed reason=<why>` and changing nothing else; and a run
  whose placing failed, or failed or left a lease, writing none: the operator's cases through
  `provision` and its test seam, E0.10-T04-S02 (#0222)
  ([operator.md, provision](operator.md#provision), step 9's end).
- **The run's start record removing `last_success_at`** (pin P24): the same cases.
- **A lease created after placing's last re-read and before the run exits, which waits for a
  `get`** (pin P31): not shown, since no stand-in can time it; it is the order of the locks.

### Conformance cases for v0.12

**Each behavior below can be shown through the lease CLI with stand-ins, and MUST be a conformance
case of E0.12-T04-S01**, the lease CLI's cases of v0.12's conformance turn (D91, D93, D94, D99,
D100, D101). Their IDs are `M1` and on, a letter of this page's own, and no other page uses
them (architect, 2026-11-26, for v0.12-T01, pins P11 and P31; conformance.md's v0.12 cases are
its own `W` ones, pin P45). **They are the cases of the v0.09 and v0.10 sections'
kind**, with their seeding rules: each runs in the harness's throwaway home, writes there the
`hosts.json` and `projects.json` it needs, a held `provision.lock` where it needs one, and any
lease record it needs, and sets `AGENTSPACE_PROVISION_CMD` to v0.07's recording stand-in.
- **A record of a host off `linux/arm64` is written with its `platform` and its stack name from
  D91's table**, and a `linux/arm64` record with no `platform`, as every earlier case writes it.
  **A project list entry that approves a platform other than `linux/arm64` is written with
  `platforms`**, in state.md's form ([state.md, The project list](state.md#the-project-list)).
- **A lease record written by a case carries the `platform` its case names**, and a stored `ready`
  record names the user of that platform in its `ssh`.
- **`<project>` is a project of the case's own**, other than `swimcoach`; `<t:m>` is `c9g.xlarge`,
  as in the v0.09 section, and `<u:s>`, `<u:m>`, `<u:l>` and `<u:xl>` stand for `c8a.large`,
  `c8a.xlarge`, `c8a.2xlarge` and `c8a.4xlarge` from v1.16 (D217 M1), and for the `m8a` types of those sizes until then ([Sizes and instance types](#sizes-and-instance-types)).
  **From v1.15 a case on `windows/amd64` MUST use that platform's sizes** (D206 G4b): `xl` and `<u:xl>`
  where the table says a default size or `<u:m>`, though that platform takes `l` too from v1.20 (D249 W1), and `2xl` for a size its host does not meet.
- **"Starts nothing" and "the registry as it was"** mean what the v0.09 section says. **"Five
  arguments"** means that the stand-in received exactly `provision`, `-Host`, `<project>`,
  `-Platform` and the platform, and **"three arguments"** exactly the first three.
- **The `no_capacity` messages, the reasons' messages and, from v1.13, the `unknown_project` message are
  checked byte for byte**, with the values the case gives quoted in them ([What it supports](#what-it-supports);
  [Where it places a lease](#where-it-places-a-lease)).

| Case | What it shows | Where the rule is |
|---|---|---|
| M1 | For each of `linux/amd64` and `windows/amd64`, with no `--profile`, a `create` for a project whose record on that platform is `ready` at `<u:m>`, with no other lease, answers `ready`, exit 0, a document that validates, whose `platform` is the one asked for, whose `profile` is `agent-linux` and `agent-windows` respectively, and whose `ssh.user` is `ubuntu` and `agent` respectively; its alias file logs in as that user and names the host-key name `agentspace-host.<project>.linux-amd64` or `agentspace-host.<project>.windows-amd64`; it starts nothing and leaves the registry as it was | [What it supports](#what-it-supports); [Where it places a lease](#where-it-places-a-lease) |
| M2 | An unsupported platform, for a known project (from v1.13, D191 U1): `create --platform windows/arm64` answers `unsatisfiable` with exactly one reason, `unsupported_platform`, with the v0.12 message for `windows/arm64`, and prints `profile` `agent-linux`; with `--profile agent-linux` and with `--profile agent-windows` the one reason is the same; with `--profile agent-linux@1 --size xxl` the reasons are `unsupported_platform`, `unsupported_profile` (whose message names `windows/arm64`) and `unsupported_size`, in that order; `--platform linux/amd64/v3` is `unsupported_platform`. None needs a CA, depends on `hosts.json` (one that does not validate gives the same answers), writes the registry or starts anything (architect, 2026-11-26, for v0.12-T01, pins P2, P21 and P26; D98) | [What it supports](#what-it-supports) |
| M3 | A profile that is not the platform's own, for a known project (from v1.13, D191 U1): `--platform windows/amd64 --profile agent-linux`, `--platform linux/amd64 --profile agent-windows` and `--profile agent-windows` with the default platform each answer `unsatisfiable` with exactly one reason, `unsupported_profile`, whose message names the request's profile and platform byte for byte; none depends on `hosts.json` or starts anything (D93; architect, 2026-11-26, for v0.12-T01, pin P2) | [What it supports](#what-it-supports) |
| M4 | A platform the list does not approve, with a host on another: for a project whose `linux/arm64` record is `ready` at `<t:m>` and whose entry has no `platforms`, `create --platform linux/amd64` answers `unsatisfiable` with exactly one reason, `no_capacity`, whose message is the v0.12 one for `<project>` and `linux/amd64`; it makes no lease folder or alias file, starts nothing and leaves the registry as it was. The same `create` with no entry for the project fails with `unknown_project`, since a host on another platform does not make it known (D191 U3; until v1.13 it answered `no_capacity` with v0.07's message), and records nothing. A `create` with the default platform for the same project answers `ready` (architect, 2026-11-26, for v0.12-T01, pin P3) | [Where it places a lease](#where-it-places-a-lease) |
| M5 | An entry whose `platforms` omits `linux/arm64`: for a project with no record, whose entry approves `linux/amd64` alone, a `create` with the default platform answers `no_capacity` with the v0.12 message for `linux/arm64`, never `unknown_project`, and writes nothing to the registry. With no entry for the project, the same `create` fails with `unknown_project`, as C1 does, and so does `create --platform windows/amd64` (D191 U1; until v1.13 each answered `no_capacity` with v0.07's message; architect, 2026-11-26, for v0.12-T01, pins P3 and P4) | [Where it places a lease](#where-it-places-a-lease) |
| M6 | A platform the list approves: for a project whose `linux/arm64` record is `ready` and whose entry approves `windows/amd64`, `create --platform windows/amd64` answers `pending`, exit 0, with no `expires_at`, `ssh` or `reasons`; appends at the end of `hosts.json` a record with `platform` `windows/amd64`, stack `agentspace-windows-amd64-host-<project>`, state `creating` and `last_attempt_at` within the command's run, after the `linux/arm64` record, which stays byte for byte as it was, and with every record before it in its order (architect, 2026-11-26, for v0.12-T01, pin P46); makes `hosts\<project>.windows-amd64\` and not `hosts\<project>\`; and starts the stand-in once, with five arguments | [Starting a provisioning run](#starting-a-provisioning-run), steps 2 and 4, the operator program and the detached start |
| M7 | A host's `ready` leases on another platform hold nothing here: for a project with `ready` records on `linux/arm64` at `<t:m>` and on `linux/amd64` at `<u:m>`, and a live `ready` lease on `linux/arm64` only, `create --platform linux/amd64 --size l` answers `pending` and starts the stand-in once, with five arguments, while `create --size l` answers `unsatisfiable` with D66's message. With a stored `pending` lease of the project on `linux/arm64` at `l`, and none on `linux/amd64`, `create --platform linux/amd64` with the default size answers `ready` and starts nothing (D91) | [On a `ready` host](#on-a-ready-host), rows 1, 3, 5 and 6 |
| M8 | The `linux/amd64` column: with a live `ready` lease of the project on `linux/amd64`, and its record there `ready` at `<u:l>`, `create --platform linux/amd64 --size m` answers `ready` and `--size xl` answers `unsatisfiable` with D66's message, each starting nothing; with no live lease and the record at `<u:xl>`, `create --platform linux/amd64` with the default size answers `pending` and starts the stand-in once, with five arguments (D94) | [On a `ready` host](#on-a-ready-host), rows 4, 5 and 6; [Sizes and instance types](#sizes-and-instance-types) |
| M9 | A type from another column: a `linux/amd64` record `ready` at `<t:m>`, `c9g.xlarge`, meets no size: `create --platform linux/amd64` with the default size answers `pending`, never `ready` or `unsatisfiable`, with and without a live `ready` lease of the project on `linux/amd64`, and starts the stand-in when a run is due (architect, 2026-11-26, for v0.12-T01, pin P28) | [Sizes and instance types](#sizes-and-instance-types); [On a `ready` host](#on-a-ready-host), row 2 |
| M10 | Each host has its own lock: with the check holding the `provision.lock` of the project's `linux/arm64` host, a `create --platform linux/amd64` for a project whose `linux/amd64` record is `creating` with no `last_attempt_at` starts the stand-in once, with five arguments; with the check holding `hosts\<project>.linux-amd64\provision.lock` instead, the same `create` starts nothing and leaves the registry as it was | [Starting a provisioning run](#starting-a-provisioning-run), step 2; [Lock order](#lock-order) |
| M11 | `get` of a stored `pending` `windows/amd64` lease whose host's record is `ready` at `<u:m>`, with `last_attempt_at` absent, starts the stand-in once, with five arguments, the fifth `windows/amd64`, the platform stored at place; sets that record's `last_attempt_at` and no other record's; and leaves the lease state file byte for byte as it was (architect, 2026-11-26, for v0.12-T01, pin P32) | [Starting a provisioning run](#starting-a-provisioning-run), from `check_pending` |
| M12 | The registry by project and platform: a `hosts.json` holding two records of one project on one platform, among them one with `"platform":"linux/arm64"` beside one with no `platform`, fails a supported `create` of that project with `internal`, records nothing and starts nothing (architect, 2026-11-26, for v0.12-T01, pin P16); one holding the project's records on `linux/arm64` and on `linux/amd64` is valid, and a `create` on each platform is placed by its own record | [Where it places a lease](#where-it-places-a-lease) |
| M13 | A damaged project list fails placement both on a held Linux arm64 host and on Linux amd64 where the project has no host. Neither attempt makes a lease or changes the registry | [Where it places a lease](#where-it-places-a-lease) |
| M14 | With no `hosts.json` and no `projects.json`, `create --platform linux/amd64` for `swimcoach` fails with `unknown_project`, since no entry names it (D191 U1; until v1.13 it answered `no_capacity` with v0.07's message: architect, 2026-11-26, for v0.12-T01, pin P3), and leaves `hosts.json` absent, while a `create` for `swimcoach` with the default platform and no `hosts.json` fails with `unknown_project` too, since a missing registry reads as no records, and leaves `hosts.json` absent (D128; until v1.0-T04 it answered `ready` with v0.06's alias bytes and left `hosts.json` as it was, as Z15 did) | [Where it places a lease](#where-it-places-a-lease) |
| M15 | A `windows/amd64` lease made `ready` by M1's seeding: `renew` answers with a new `expires_at` and `ssh.user` still `agent`, and from v1.15 starts one ssh, a stand-in, with the arguments that run the host's stamp program (D206 W4a); `release` starts none, succeeds with exit 0 and its usual document, removes the alias file and the lease folder, and appends one `release.log` line, with a `hosts.json` that the check made not valid after the `create`, since neither reads it (D95; architect, 2026-11-26, for v0.12-T01, pins P19 and P25) | [Renew and release](#renew-and-release) |

**Cases of earlier releases that change with v0.12:**
- **Every case that uses `linux/amd64` or `windows/amd64` as an unsupported platform**, among them
  Z2's `--platform windows/amd64` parts, now makes a supported request, which reads the registry
  and can start a run. Each MUST use `windows/arm64` in its place, which stays unsupported (D98),
  and Z2's then reads as before: `windows/arm64` with `xxl` lists `unsupported_platform` then
  `unsupported_size`, and with `l` lists `unsupported_platform` alone.
- **Every case that asserts the platform's or the profile's v0 message** asserts the v0.12 one, and
  one that names `agent-linux` with `windows/amd64` now expects `unsupported_profile`.
- **Every other case of C1 to C32, R1 to R15, Z1 to Z16 and Y1 to Y5 stays as written**: each is
  `linux/arm64`'s, with records that carry no `platform`, so its command lines keep their meaning
  and a run's three arguments stay three. E0.12-T04-S01 finds the lease CLI's cases of the first
  two kinds by their text, across the whole suite, and changes them with its own.

**What no stand-in for the lease CLI shows,** and where each is shown instead:
- **`instance_type_on`, `meets_on` and `resize_target_on` over their whole domain**, among them
  every column, a platform with no column, a type of another column, and `pending` records of the
  project on another platform; and that the first four items equal them on `linux/arm64`: the
  crate `agentspace-driver-ec2`'s own tests, in v0.12's driver story, E0.12-T03-S01.
- **The certificate's principal for each platform**, and **`place_pending` and a run's deploy step
  counting one platform's leases alone**: the crate's own tests, the same story, and the
  operator's cases through `provision` and its test seam ([operator.md, provision](operator.md#provision)).
- **One walk ending a chain of any depth**: #0228's crate test of a chain three deep
  ([How it is checked](#how-it-is-checked)), since no check through the lease CLI can show which
  walk ended a client, as for R15.
- **A real host on each new platform**: D100's live checks, after the install, one for
  `linux/amd64` and one for `windows/amd64`.

### Conformance cases for v1.05

**Each behavior below can be shown through the lease CLI with stand-ins, and MUST be a conformance
case of E1.05-T01-S01** (#0429; D153 F1 and F2, D156 T4 to T7), in
`conformance/lease-cli/test-lease-ready-means-running.ps1`. Their IDs are `K1` and on, a letter
no other section of this page or of conformance.md uses for a case. **They are the cases of the
v0.09, v0.10 and v0.12 sections' kind**, with their seeding rules: each runs in the harness's
throwaway home, writes there the `hosts.json` and the lease records it needs, a held lock where it
needs one, and sets `AGENTSPACE_PROVISION_CMD` to v0.07's recording stand-in. RFC 2119 keywords,
and the capitals are load-bearing.
- **`<project>` is a project of the case's own**, other than `swimcoach`, and `<t:m>` is
  `c9g.xlarge`, as in the v0.09 section. **"Starts nothing", "the registry as it was", "three
  arguments" and "five arguments"** mean what the v0.09 and v0.12 sections say.
- **A case that waits out the bound sets `AGENTSPACE_WAIT_SECONDS` to 6**, and one whose wait MUST
  end before the bound sets it to 60 (D156 T6). The poll interval is the CLI's own, so a case
  asserts no time between a change and the answer beyond its bound. A wait MUST NOT end before its
  bound, and ends at its first read past it (D156 T12), so a case that waits it out asserts at
  least the bound.
- **Each case names the plant it fails on** in the form `scripts\plant-verdict.ps1` reads, or says
  `(no plant: <why>)`. The plants are `rr1` to `rr14`, one edit under `crates/` each, made by
  `conformance/lease-cli/plants/make-ready-plants.ps1`; their table is the plants README's "The
  v1.05 ready plants". `rr13` is K8's, and `rr14` is X8's, below.

| Case | What it shows | Where the rule is |
|---|---|---|
| K1 | On `linux/arm64` and on `linux/amd64`, a `create` with the default size for a project whose record there is `ready` at the m type, with no `last_attempt_at`, a `last_success_at` and no other lease of the project, answers `pending`, exit 0, with no `expires_at`, `ssh` or `reasons`; records one `pending` lease and makes no lease folder or alias file; starts the stand-in once, with three arguments on `linux/arm64` and five on `linux/amd64`; and leaves the record `ready` with its `instance_type`, its `last_attempt_at` set within the command's run and its `last_success_at` removed, and every other byte of `hosts.json` as it was (D153 F1, D156 T4) | [On a `ready` host](#on-a-ready-host), row 3; [Starting a provisioning run](#starting-a-provisioning-run) |
| K2 | With a live `ready` lease of the project on the platform, the same `create` answers `ready` at once, starts nothing and leaves the registry as it was | [On a `ready` host](#on-a-ready-host), row 3 |
| K3 | A lease that does not hold the host leaves a first lease `pending`, the stand-in started once with three arguments and the record changed as in K1: a stored `ready` lease of the project whose `expires_at` is past, a `released` one whose `expires_at` is still to come, an `unsatisfiable` one, a live `ready` one of the project on `linux/amd64`, and a live `ready` one of another project, each alone, in a home of its own | [On a `ready` host](#on-a-ready-host), row 3 |
| K4 | A start whose run places nothing (the stand-in makes no host) leaves the lease `pending`, and a `get` of it within 5 minutes prints it `pending`, starts nothing more and leaves the registry as it was (D77) | [Starting a provisioning run](#starting-a-provisioning-run), step 2 |
| K5 | `get --wait` of a stored `pending` lease on a `ready` host with no run due, which the case rewrites as `ready` under the lease state lock 3 seconds after the `get` starts, prints the lease `ready`, exit 0, after the rewrite and well before the bound, and starts nothing (D153 F2) | lease-api.md, [`get`](lease-api.md#agentspace-lease-get) |
| K6 | Once the bound has passed (D156 T12), `get --wait` of that lease, left `pending`, prints the `pending` document, exit 0, after at least the bound and well under 1800 seconds, and starts nothing; `create --wait` of a first lease as in K1 prints the `pending` document the same way, its polls starting no second run. A `create --wait` answered `ready` (a live `ready` lease holding the host) or `unsatisfiable` (`--size xxl`) returns at once, under 20 seconds with a bound of 60 | lease-api.md, [`create`](lease-api.md#agentspace-lease-create), [`get`](lease-api.md#agentspace-lease-get), [Environment](lease-api.md#environment) |
| K7 | `--wait` given twice (also as `--wait --Wait`), or given a value (`--wait=x`, `--wait=`), is `usage` with `field` `wait`, exit 2, on `create` and on `get` (D156 T5); `--wait` on `renew`, `release` and `list` is an unknown option, `usage` with no `field`, exit 2. Each error on `field` `wait` validates against contract v3's `schemas/error.output.schema.json` and not against v2's `schemas/v2/error.output.schema.json`; no line starts the stand-in | lease-api.md, [Command lines](lease-api.md#command-lines); lease-api.md's "Changes in v1.05, within v3" |
| K8 | A wait never takes the lease state lock: with the case holding `leases.lock` throughout, `get --wait` of a stored `pending` lease still prints the `pending` document once the bound has passed, exit 0, in under 25 seconds. With the case holding it for 8 seconds, `create --wait` of a first lease as in K1 waits for the lock for its own create, its bound counted from the command's start, and prints the `pending` document, exit 0, after at least 8 seconds and in under 12: a bound counted from the end of its create would sleep a poll of 5 seconds first | lease-api.md, [Concurrency and atomicity](lease-api.md#concurrency-and-atomicity); [state.md, The lease state lock](state.md#the-lease-state-lock) |

**Cases of earlier releases that change with v1.05:**
- **Every case whose first lease on a `ready` record expects `ready` at once** (row 3, among them
  row 4's larger host when it makes the lease that holds it) now meets F1, which answers it
  `pending`. **Such a case MUST seed the harness's holder lease** beside its record, and changes
  nothing else: `Add-ConformanceHolderLease` (conformance/lease-cli/harness.ps1) writes one live
  `ready` record of the project on the platform, with a random ID, an `expires_at` 6 hours ahead,
  no files, and the driver `conformance-holder`. **It changes no other answer, by four
  premises:** a live `ready` lease of any driver holds the host (row 3; the EC2 driver's crate test
  `a_live_ready_lease_of_any_driver_holds_the_host` shows it); the stable alias chooses the EC2
  driver's leases only, so it never picks the holder; nothing renews or releases it; and `list`
  and `get` of it neither fail nor warn on its unknown driver, since `get` asks a driver only for
  a `pending` record and `list` asks none. `Add-ConformanceReadyHost` seeds it beside every
  `ready` record it seeds or keeps, unless `-NoHolder`.
- **The earlier rows that F1 changes, and the files that hold them:** Z1 and Z12, whose text says
  a `create` with no other lease of the project answers `ready`, and M1, whose text says the same
  with no other lease; with them C3, C4, Z3, Z4, Z4x, Z7, Z9's `ready` rows, Z13, Z14's other state
  folder, M4's first case, M7's second, M12's second, M13 and M15, and the cases of
  `test-unmet-sizes-place.ps1` (L1, L2), `test-unmet-lease-platform-create.ps1` (LP1) and
  `test-unmet-no-capacity.ps1` whose first lease is expected `ready`
  ([conformance.md, v1.05-T01-S01's cases and plants](conformance.md#v105-t01-s01s-cases-and-plants)
  lists each file). **Their rows' text is kept as it stood, as history:** each such `create` now
  runs beside a holder, so it is row 3a's `ready`, and K1 and K3 above show row 3b's `pending`
  for the same `create` with no holder.
- **A case that counts, lists or sweeps every record leaves the holder out by its ID**
  (`Get-ConformanceHolderIds`), and no more, or removes it (`Remove-ConformanceHolderLeases`) where
  it needs the holder only while it makes its own `ready` leases.
- **A case that expects `pending` by row 2, row 6 or a held lock, or an `unsatisfiable` answer, is
  given no holder**, since a live `ready` lease would turn row 6 into row 4 or 5. A case whose
  later steps need the lease it made to be the only one holding the host (Z7, L1) removes the
  holder once that lease is made.
- **X8 of `conformance/operator/test-unmet-host-retire.ps1` is given one, though it expects
  `pending` by row 2.** `retire`'s step 5 removes the record's `instance_type` so that a `create`
  made while the stack is deleted answers row 2 ([operator.md, retire](operator.md#retire)); with
  no holder, a `retire` that left the type would answer row 3b, `pending` with no run while it
  holds `provision.lock`, and X8 would pass on the fault. The holder is seeded once `retire` waits
  for the delete, past its step 4, its only read of the lease state file, so it changes nothing
  `retire` does, and a kept type then answers row 3a, `ready`. Its plant is `rr14`, `retire`'s
  step 5 leaving the type in place.

### Conformance cases for v1.05's stop

**Each behavior of [The last release's stop](#the-last-releases-stop) can be shown through the lease
CLI with stand-ins, and MUST be a conformance case of E1.05-T02-S01** (#0430; D153 F3, D158 U1 to
U7). The lease CLI's cases are `J1` to `J7` in `conformance/lease-cli/test-release-stop.ps1`, and
the operator's are `J8` to `J13` in `conformance/operator/test-unmet-host-down-unleased.ps1`
([operator.md, down](operator.md#down)). From v1.08 that file also holds `J14` to `J22`, the line the stop
adds to `release.log` (E1.08-T02-S04, #0478; [conformance.md, v1.08-T02-S04's cases and
plants](conformance.md#v108-t02-s04s-cases-and-plants)). `J` is a letter no other section of this page or of
conformance.md uses for a case; D138's "ruling J1" and "J2" are rulings, not cases. RFC 2119 keywords,
and the capitals are load-bearing.
- **Each case runs in the harness's throwaway home** with the stand-in the harness's other lease
  CLI cases use, set as `AGENTSPACE_PROVISION_CMD`, and **names the plant it fails on** in the form
  `scripts\plant-verdict.ps1` reads, or says `(no plant: <why>)`. The plants are `sp1` to `sp17` for
  J1 to J7 and `su1` to `su14` for J8 to J13, made by
  `conformance/lease-cli/plants/make-stop-plants.ps1`; their table is the plants README's "The v1.05
  stop plants".
- **"The one stop"** means the stand-in was started exactly once, with the arguments of the
  section above as the stand-in recorded them, a fifth and a sixth when `-Platform` is named.

| Case | What it shows | Where the rule is |
|---|---|---|
| J1 | The release of a project's last live lease, on a `ready` host record, asks the one stop: `down -Host <project> -Unleased -Quiet` on `linux/arm64`, and `down -Host <project> -Platform linux/amd64 -Unleased -Quiet` on `linux/amd64`, exit 0, the release's document unchanged, a second `release.log` line `stop asked project=<project> platform=<os/arch>` last | [When it is asked](#the-last-releases-stop) |
| J2 | With another live lease of the project on the platform beside it, `ready` or `pending`, the release asks no stop and writes no second line | D158 U1 |
| J3 | A lease that holds nothing back leaves the stop asked: a `released` one, an expired `ready` one, one of another project and one on another platform; a live lease on another platform holds nothing back either | D158 U1 |
| J4 | A host record that is `creating`, `failed` or absent, or a project whose only record is on another platform, asks no stop | D158 U1 |
| J5 | A release that failed asks no stop and logs none, and the retry, once the cause is gone, asks the one stop, in two arms: a foreign file at the alias's place, which fails the driver's `check_release` before the record is written `released`; and a file in the lease's folder held open with no sharing, which fails the release step itself after the record is written `released`, so no live lease is left and only D158 U3 keeps the stop from being asked | D158 U3 |
| J6 | A stop whose start could not be made, a file where the host's folder has to be, changes nothing of the release's answer and writes no second line | D158 U6 |
| J7 | A `create` made while a `down -Unleased` holds the host's `provision.lock` is answered `pending` and starts nothing; the next `get`, with the lock free, starts the run once | D158 U5 |

**Cases of earlier releases that change with the stop** (each case's text is kept as it stood, as
history): a case whose release is a project's last on a `ready` host record meets the stop, and MUST
name a stand-in of its own for it or leave a holder lease beside. The harness's tripwire fails a
case that starts it. They are `test-unmet-sizes-place.ps1`'s L1 (a stand-in of its own for the two
releases, and a case that shows the stop), `test-unmet-pending-get-list-release.ps1`'s C15 (its
`ready` arm now asks the one stop; its other arms start nothing), and, on the Windows runner,
`crates/agentspace-cli/tests/pending_binary.rs`'s release test. **Every other case that releases
on a `ready` record seeds the holder lease** ([Conformance cases for v1.05](#conformance-cases-for-v105)),
which keeps a live lease beside it.

**What no stand-in shows,** and where each is shown instead:
- **A lease made after `down -Unleased` read the lease state file, while it holds `provision.lock`**:
  the operator's AWS call is a stand-in that answers at once, so the operator crate's test of it
  (`ProbeAws`) shows it, and J7 shows the CLI's half.
- **A stop for a host with no registry record** and **an unreadable lease state file at the
  release**: the driver crate's tests show them, since the CLI reads the lease state file first.

**What no stand-in for the lease CLI shows,** and where each is shown instead:
- **The start run placing the first lease once the host takes SSH**: the run is the operator's
  `provision`, which a stand-in does not run; K5 stands in for its write of the lease, and the
  operator's cases of `provision` show the placing.
- **The poll interval of a wait**: it is the CLI's own, not a contract value (D156 T6), and the
  lease CLI's own tests show it.

## Writing another driver

**To be driven by the CLI without change, a driver MUST:**
1. **Supply the three operations,** with the inputs, results and failures above, over whatever
   transport the rewrite chooses ([Q1](#open-questions)), and an opaque, stable name. A driver
   that ever answers `pending` also supplies [`check_pending`](#check_pending); one that never
   does keeps the boundary's default, which does nothing.
2. **Decide support before it does anything,** and answer `unsatisfiable` with every reason that
   applies ([Unsatisfiable requests](#unsatisfiable-requests)).
3. **Check the CA without creating it,** before it issues a credential or renews one.
4. **Leave the lease's key, certificate and alias as [state.md](state.md#a-leases-credential)
   and [lease-api.md](lease-api.md#the-credential) say,** at the end of a `ready` place, and
   remove them at release. A driver MAY share the code that does it with another driver; the
   prototype's driver calls shared steps ([Q5](#open-questions)).
5. **Supply the way to reach the host** and put it in the alias ([Reachability](#reachability)),
   and honor the transport override.
6. **Wrap every failure** ([Failure](#failure)).
7. **Keep every output free of the backend** ([What a driver never exposes](#what-a-driver-never-exposes)).
8. **Make a failed place leave nothing, make renew replace only the certificate, and make release
   repeatable** ([The operations](#the-operations)).
9. **From v0.08, end the lease's connections on the caller's machine at release, best effort, before
   it removes the alias, and again after** ([Release a lease](#release-a-lease); D59 and its
   change for v0.08-T01). The second ending catches a client that came back through the alias
   while the first ran. A driver whose aliases are reached through `ssh` MAY call the same
   `end_alias_clients` the EC2 driver calls, once for each
   ([Ending a lease's connections](#ending-a-leases-connections)). Its release step appends one
   line counting both to `release.log` in the CLI's state folder, in the line form of
   [Where the count is logged](#where-the-count-is-logged) (architect, 2026-11-21, for v0.08-T01,
   pin P23).
10. **From v0.08, supply release in its two steps** ([Release a lease](#release-a-lease); architect,
    2026-11-21, for v0.08-T01, pin P23): a check
    step that checks the file at the alias's place and changes nothing, and a release step that
    checks it again before it ends or deletes anything. A check step that fails MUST leave every
    connection, file and log as it found them.

**A driver MUST NOT need anything from the CLI that this page does not list,** and a CLI that works
with the EC2 driver MUST work with it unchanged.

## Hardening carried in

**Card #0041, first point: credential errors reach `internal` unwrapped, with the laptop's paths,
the user name and the CA check's output.** Carried in as the rule in [Failure](#failure): every
failure at this boundary, from a credential step, an alias step or a deletion, has a message in
agentspace's own words with none of those things, and the original kept as the cause. The CLI
puts only the message in the error document. [lease-api.md](lease-api.md#exit-codes-and-errors)
states what an `internal` message MUST NOT carry, and where the original goes is
[Q9](#open-questions)'s.

**Card #0041's other points** are [lease-api.md](lease-api.md#hardening-carried-in)'s, and meet
this page in two places:
- **Second point (a `ready` record without its driver):** [The driver's name](#the-drivers-name).
  How such a record is read, and that the name is always written, are
  [state.md](state.md#the-lease-state-file)'s.
- **Third point (release and renew order):** [Ordering and concurrency](#ordering-and-concurrency)
  and [Release a lease](#release-a-lease).

**Card #0029's points** are lease-api.md's. At this boundary its fourth point (a failed signing
leaves the key behind) is [Place a lease](#place-a-lease)'s requirement that a failed place leaves
nothing, and its third (the first lease creates a CA no host trusts) is
[Place a lease](#place-a-lease)'s and [Renew a lease](#renew-a-lease)'s rule that a driver MUST
NOT create the CA. The prototype does not meet the third point yet; see
[How it places a lease](#how-it-places-a-lease). Its first point (clock skew) is the back-dating
that [Place a lease](#place-a-lease) asks of a driver.

**What v0.05's Rust build shows (E0.05-T04-S01, 2026-11-19, [the run record](runs/e0.05-t04-s01.md)).**
The EC2 driver is registered in the program. The prototype does not meet the points below, and the rows
stay because they describe it, which runs through `bin\` until v0.06 (#0055) retires it (D37, D38;
architect, 2026-11-19). A point is marked yes only where the conformance file it names checks the
point's MUST.

| Point | The prototype | Met by v0.05's Rust build |
|---|---|---|
| #0041, first point (credential errors unwrapped) | Lets some underlying errors through, with laptop paths | Yes: `conformance/lease-cli/test-unmet-internal-no-path.ps1`, and `test-lease-driver-outcomes.ps1` for the failure of an alias step |
| #0041, second point (a `ready` record without its driver) | Fails `renew` and `release` of it with `internal` | Yes: `conformance/lease-cli/test-unmet-record-no-driver.ps1` |
| #0041, third point (release and renew order) | Deletes before it writes the record, and moves the new certificate before the record | Yes: `conformance/lease-cli/test-unmet-renew-keeps-certificate.ps1`, `test-unmet-release-partial.ps1` and `test-unmet-release-released.ps1` |
| #0029, first point (clock skew) | The valid-after time is the issue time, where a SHOULD asks for 5 minutes before it | Not shown: no conformance file checks it (#0110) |
| #0029, third point (the driver never creates the CA) | Runs the operator's `ca`, which creates a CA when there is none | Yes: `conformance/lease-cli/test-unmet-no-ca.ps1` |
| #0029, fourth point (a failed place leaves nothing) | Names no leftover in its home-relative form | Yes: `conformance/lease-cli/test-unmet-failed-create-cleanup.ps1`, and `test-lease-driver-outcomes.ps1` for a failed alias step, which leaves nothing and does not block a later `create` |
| #0087 (the transport names the backend) | Names it while a lease connects | Not a lease CLI row: the ProxyCommand is the operator's, which the Rust build does not have yet (v0.06, #0055) |

**Card #0087: the transport names the backend while a lease connects.** Carried in as the
requirement in [Reachability](#reachability) that what the transport prints MUST NOT name the
backend (D1). The prototype does not meet it, and v0.06 (#0055) does.

## Open questions

**What reading the prototype and its docs could not settle.** After the clean-room review
(E0.04-T04-S01, #0080), every question here is either closed or marked "Later, not blocking", and
none blocks building a drop-in of contract v0.

1. **Later, not blocking:** nothing about the boundary is visible from outside the CLI
   ([The boundary](#the-boundary)), and the contract is written so that any transport carries it,
   so a drop-in picks its own.
   **Q1: What is the transport between the CLI and a driver in the rewrite?** The prototype calls
   a driver inside one process. No decision fixes the rewrite's, and the contract is written so
   that any transport carries it. Whether drivers are compiled into the CLI, started as programs,
   or reached over a network is a design call for v0.05 (D28), and decides how a conformance
   check can plug in a stub driver, which the prototype has no way to do.
2. **Later, not blocking:** v0 has one driver ([The EC2 driver](#the-ec2-driver)), so there is no
   choice to make among several.
   **Q2: How does the CLI choose a driver, and what does `unsatisfiable` mean with several?** The
   prototype asks the first driver it loaded. D5 says a request no backend can meet is
   `unsatisfiable`, but nothing says whether every driver is asked, in what order, whose reasons
   are shown, or how a driver is chosen for a project that D25 gives a host of its own.
3. **Closed for the EC2 driver by D48 (v0.07, card #0143); later, not blocking, for any other.**
   The EC2 driver answers `pending` for a project whose host is not `ready`, and the lease becomes
   `ready` when the provisioning run that makes the host calls [`place_pending`](#place_pending),
   which places it under the lease state lock; `get` asks [`check_pending`](#check_pending), which
   starts a run again when one is due and never writes a lease. A lease that a run's
   `place_pending` could not place, on a host that is already `ready`, is placed by the next run,
   which a `get` of it starts under the same 5-minute rule (pin P3, architect, 2026-11-20, for
   v0.07-T01; D48), so no gap is left for the EC2 driver. A failed run leaves a `pending` lease of
   this driver `pending`, never `unsatisfiable` (D48, D5); **from v0.09 a run that succeeds answers
   one `unsatisfiable`, with `no_capacity`, when its resized host does not meet it while a live
   `ready` lease of the project holds the host** ([`place_pending`](#place_pending), step 3; D68;
   architect, 2026-11-23, for v0.09-T01, pin P1).
   It is given up by
   `release`, which asks the driver to release it, removing anything a killed placement left, and
   the host is kept (pin P16, architect, 2026-11-20, for v0.07-T01; D25). So a driver that holds
   something per lease while it is `pending` now hears of a release through its release operation.
   **Q3, as asked: How does a `pending` lease become `ready` or `unsatisfiable`, and how is one given up?**
   The states allow it ([lease-api.md](lease-api.md#states): "agentspace, when placement
   finishes"), but the boundary has no operation to ask a driver how a placement stands, to cancel
   one, or to hear that it finished. The prototype's driver never answers `pending`, so none has
   been needed, and its `release` of a `pending` lease asks no driver.
4. **Later, not blocking:** [lease-api.md](lease-api.md#concurrency-and-atomicity) fixes what a
   failed renew or release MUST leave, and any of the ways named below meets it, so the mechanism
   is a drop-in's choice.
   **Q4: How does the boundary let the CLI undo a renew, or record before it takes effect?**
   lease-api.md requires a failed renew to leave the previous certificate (#0041). The
   prototype's driver changes the files first, and the CLI records afterwards, so a recording
   failure leaves them changed. Either a two-step operation (prepare, then commit), an undo, or
   recording first would meet it. **Release's half of Q4 is closed from v0.08** (architect,
   2026-11-21, for v0.08-T01): release is a check step and a release step, with the record written
   `released` between them ([Release a lease](#release-a-lease)), so a release never leaves a
   `ready` lease with part of its credential gone. The prototype's release, which removed the
   alias and could then fail on the folder, leaving a `ready` lease with no alias, is not behavior
   to copy.
5. **Later, not blocking:** a caller sees the same outcome either way, so where the steps live is a
   drop-in's design choice.
   **Q5: Should the credential and the alias be the CLI's steps, with the driver supplying only
   the login user, the transport and the host-key rule?** In the prototype the driver calls the
   routines that issue the credential and write the alias, though nothing in them is specific to
   EC2 except the user `ubuntu`, the transport and the host-key settings. If they are the CLI's, a
   second driver is smaller and the CLI's output rules apply to them once. If they stay the
   driver's, every driver repeats them. D9 fixes only that the transport is the driver's.
6. **Q6: Closed by [state.md, The alias file](state.md#the-alias-file): how a transport override is
   written into the alias.** It is the alias file's own rule: a line break is refused, and each
   percent sign is doubled, because `ssh` expands them.
7. **Later, not blocking:** until v0.07 v0 had one host, whose rule the alias carried (D9), so the
   question arose only with a second host.
   **Q7: Is the alias's host-key check the driver's?** Until v0.07 the alias named the box's known-hosts
   entry and demanded a match, which was true only of the one box (D9). A second host needs its own
   rule, and no decision says who supplies it. **For the EC2 driver, D47 supplies it from v0.07:**
   every host's aliases name its own key in
   agentspace's own known-hosts file ([What is true of today's hosts](#what-is-true-of-todays-hosts)); until v1.0-T04 the box's aliases kept `HostKeyAlias agentspace` (D128).
   Whether the rule belongs to the driver or to the shared alias step stays with
   [Q5](#open-questions).
8. **Q8: Closed for a failed `create` by [lease-api.md](lease-api.md#concurrency-and-atomicity)
   (E0.04-T05-S05, 2026-11-18): what happens when cleanup fails.** What a failed `create` MUST do
   when a removal fails, and what its message MUST name, is lease-api.md's. The prototype
   lets a cleanup's error replace the failure that began it in two cases, and the error is raw: a
   failed credential step whose folder removal then fails, and a failed alias step whose direct
   folder removal fails. This page requires the first failure to be the one reported.
9. **Q9: Closed for contract v0 by [lease-api.md](lease-api.md#exit-codes-and-errors)
   (E0.04-T04-S01, 2026-11-18): where the cause of a failure goes.** Nowhere: the CLI MAY drop it,
   as the prototype does, and MUST NOT put it in any output, or in any file
   [state.md](state.md) lists. "Kept" in
   [Failure](#failure) means kept apart from the message, up to the CLI. Later, not blocking: a
   place to keep it, such as a log ([lease-api.md](lease-api.md#open-questions), Q10).
10. **Closed for v0.12 (#0051) by D93 and D95:** a Windows lease is reached the same way,
    `ssh <host_alias>`, as a login user, `agent`, with a certificate of agentspace's CA, through
    Microsoft's OpenSSH Server, so the operations and their results are unchanged; only the user
    differs by platform ([What it supports](#what-it-supports)), and renew and `check_pending`
    carry the platform stored in the lease's record (architect, 2026-11-26, for v0.12-T01, pins
    P25 and P32). Whether a certificate stays the way in for every later
    backend is the vision's V2, not this boundary's.
    **Q10, as asked: What does a lease on a Windows host look like at this boundary?** The result carries a
    login user and an alias, which assume an SSH login. D4 says the lease model assumes a Linux
    user and a certificate until v0.12 (#0051), and the vision's V2 asks whether a certificate
    stays the way in. Whether the three operations survive that unchanged is not known.
11. **Later, not blocking:** today's driver needs nothing more than the driver's name, the lease ID
    and the project, and no v0 driver has a per-lease backend.
    **Q11: Where does a driver keep its own per-lease state?** The CLI hands back only the driver's
    name, the lease ID and the project. Today's driver needs nothing more. A per-lease backend (a
    container, D6) would need an identity to find the compute again, and no file is assigned to it
    in state.md.
12. **Later, not blocking:** the 30-second wait is fixed by
    [lease-api.md](lease-api.md#concurrency-and-atomicity), so how long the prototype takes is a
    run's observation, not behavior a drop-in copies.
    **Q12: How long does place take, in the prototype?** It starts a second program for the CA check
    and runs `ssh-keygen` three times, inside the CLI's lock. Only a run shows whether it comes
    near the 30-second wait that a concurrent `renew` or `release` has
    ([lease-api.md](lease-api.md#open-questions), Q11).
13. **Later, not blocking:** [state.md](state.md#release-and-what-it-leaves) states the behavior to
    build, that release fails until a person moves or deletes the file, so another outcome would be
    a later change.
    **Q13: What does a foreign file at a lease's alias place do to its release?** Release refuses
    to delete it and fails, so the lease can never be released until a person removes the file.
    Whether that is the right outcome, or a `released` lease with the file left, is for the
    architect.
14. **Q14: What does a caller see of a connection's own output?** Settled by the architect on
    2026-11-18: D1 holds at connect time too, so the transport MUST keep the backend out of what it
    prints. It is now a requirement in [Reachability](#reachability), carried by card #0087. The
    number is kept so that the questions after it keep theirs.
15. **Later, not blocking:** this page's SHOULD for a driver's name stands either way
    ([The driver's name](#the-drivers-name)), and whether D1 reaches files on the caller's machine
    is policy, not behavior to build.
    **Q15: Does D1 reach files on the caller's machine?** A client cannot tell the backend from the
    CLI's output, but the lease state file stores the driver's name, and the alias file's
    transport line names the ProxyCommand program's full path, which `ssh -G <alias>` prints.
    D1 says a client MUST NOT be able to tell the backend, and does not say whether a client that
    reads those files counts. This page says only that a driver's name SHOULD NOT name its backend.
16. **Q16: Closed (E0.04-T04-S01, 2026-11-18): which limits bind `ssh.user`.** Both stay as
    written ([state.md](state.md#the-lease-state-file)). lease-api.md's wider rule (1 to 64
    letters, digits, `.`, `_` and `-`, not starting with `.` or `-`) is what a caller MUST accept,
    so a later host needs no new contract version. The state schema's narrower one (a lowercase
    letter or `_`, then up to 31 lowercase letters, digits, `_` or `-`) binds a v0 driver's result,
    and a user it refuses fails the `create`. Widening the state schema later is internal, and
    changes no contract.
17. **Later, not blocking:** [The boundary](#the-boundary) states the rule to build, that a started
    program's output is captured for the failure's cause and never shown, so only whether the
    prototype meets it is open.
    **Q17: Does `ssh-keygen`'s error text reach the CLI's standard error in the prototype?** Making
    the key and checking its passphrase capture nothing, so reading says it most likely does. Only
    a run with a failing `ssh-keygen` settles it.
18. **Q18: Closed by [state.md](state.md#creation-in-order) (E0.04-T04-S01, 2026-11-18): a failed
    `create` leaves the `Include` line, a configuration backup and the alias folder it made, and
    MUST NOT remove them.** None is a lease, a key, a certificate or an alias, which is what
    [lease-api.md](lease-api.md#concurrency-and-atomicity) forbids a failed `create` to leave, and
    its message says that no lease was recorded, never that nothing was changed.
