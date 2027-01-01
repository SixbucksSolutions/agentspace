#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of `agentspace-operator retire` (docs/operator.md, "retire": its command line, its
# steps, what a failure leaves, what it never touches and its help; "Command line", "Messages", "Calls
# by command", "The top level"; docs/state.md, "A host's folder", "A host's operator alias",
# "Agentspace's host keys", "The host registry"; D104; docs/conformance.md, "v0.12-T06's cases for
# `retire`", cases X1 to X8). Card #0276 (E0.12-T06-S01).
#
# What it does: it runs the operator in a throwaway home with a stand-in for `aws` that logs every call and
# answers from a scenario (conformance/operator/host-commands-common.ps1), with a host registry, a lease state
# file, alias files, host folders and an agentspace known_hosts that the case seeds, and no CA (the CA is moved
# aside for every case but X8's, so a build that signed a certificate or made a key or an alias for the host
# would leave a file the case sees). `ssh` and `scp` stand-ins are in place and any start of either fails the
# case: `retire` starts neither.
#
# The REAL %SystemRoot%\System32\OpenSSH\ssh-keygen.exe has no seam (docs/operator.md, "The test seam", "Not
# covered"), so the cases run it against the throwaway home's known_hosts alone: the file makes its keys with
# it, and makes a hashed line by `ssh-keygen -H -f` on a file of its own in the home (pin P18). It never runs
# against the real %USERPROFILE%\.agentspace or ~/.ssh.
#
# Cases (the IDs are the spec's, in each result's name):
#   X1  The command line: retire's usage errors, -Confirm's rules, the other parameters' refusals, the order of
#       checks 4, 4a, 5, 6 and 7, retire's help and the top level's byte for byte, and the two command-list
#       messages naming retire last.
#   X2  Swimcoach's host, which is no special case, and the confirmation, by the command line alone,
#       before the home and the system folder.
#   X3  The refusals before any AWS call: a held provision.lock, waited for 60 seconds, a live lease, a lease
#       state file that is missing or not valid; and what is not refused, each of which reads the host's disks,
#       then runs on.
#   X4  A whole retire for a linux/arm64, a linux/amd64 and a windows/amd64 host: the calls, their order, the
#       record's instance_type removed before the first call, the files, the hashed and plain known_hosts lines,
#       marked in place (the whole file is compared, byte for byte), and the record; a record with no folder; -Quiet. From v1.15 a windows/amd64 host's retire ends with two
#       lines about its Tailscale device, here and in X6, and a Linux host's with neither (D208 S12; #0562).
#   X5  The stack's states: gone, being deleted, deleted, refused while in another operation, the wait's
#       failures, and #0034's sign-in text at each of the three calls.
#   X6  What is left, and the reruns: a person's file, an alias that is not the host's, -Quiet, a missing
#       known_hosts, a known_hosts.old, a file that cannot be removed and the rerun, and a host with no record.
#   X7  What it never touches.
#   X8  A lease made while the delete is held open answers pending, never ready, and starts no run. Its `aws`
#       stand-in is this file's own, which answers the read of the disks with none and holds describe-stacks at
#       DELETE_IN_PROGRESS until the case releases it, so the case runs the real lease CLI's create while retire
#       waits. From v1.05 the case seeds the lease-cli harness's holder lease (Add-ConformanceHolderLease) once
#       retire waits, after its steps 4a and 4, its only reads of the lease state file: a record that kept its
#       instance_type would then answer row 3a, `ready`, and not row 3b's `pending` with no run, which a record
#       whose type is removed answers too (D153 F1, D156 T4).
#
# A retire of a host with a record, once X3's refusals have passed it, reads the host's disks before any other call
# (step 4a; for a Linux host from #0567). "The first call" in the name of a result about the stack's state (X5)
# counts from the calls about the stack.
#
# Each case that a plant fails carries its tag in the form scripts\plant-verdict.ps1 reads; the plant is made by
# conformance\lease-cli\plants\make-ready-plants.ps1 (its README, "The v1.05 ready plants"):
#   rr14-retire-keeps-type    retire's step 5 leaves the record's instance_type in place.
# The plants of the mark and of the wait (conformance\operator\plants\README.md, "The v1.20 retire together plants"):
#   rk1-r-again, rk2-next-line, rk3-first-only, rk7-old-left  Retire's mark of known_hosts and its known_hosts.old.
#   rk4-no-wait, rk5-silent-wait, rk6-wait-5s                 Retire's wait for a held provision.lock.
# The plants of the two lines about Tailscale (E1.15-T02-S08, #0562; docs/conformance.md, "E1.15-T02-S08's cases and
# plants"):
#   ts25-retire-silent         The two lines are never printed after a Windows host's Retired line.
#   ts26-retire-linux-too      The two lines are printed for a Linux host too, after either line.
#   ts32-no-record-silent      They are not printed after a Windows host's line for the laptop files it left.
#   ts35-nothing-names-device  They are printed after "there is nothing to retire" too.
#
# NOT SHOWN HERE (docs/conformance.md): the wait's 30-minute deadline and its message, a lock file left
# because a new run took the lock (pin P17), and a real stack's delete. The operator crate's tests and
# E0.12-T07-S01's live run show them.
#
# A known_hosts line this file writes ends in CRLF, as Windows OpenSSH writes and rewrites it. Retire marks the
# host's lines in place, so the expected file is the seeded one with those lines' first byte made `#`.
#
# The waits: a held provision.lock takes 60 seconds, so three results hold one and each takes about 61 seconds:
# a windows/amd64 host, a linux/arm64 host with a live lease too, and a linux/amd64 host with no record, with
# -Quiet. Several retires at once are in test-retire-together.ps1.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes
# every AWS credential. Before any program that can reach AWS starts, the check confirms under the same
# environment that `aws sts get-caller-identity` fails for every AWS CLI the operator can run, and reports
# SKIPPED, running nothing, if it does not. Every ID is made up, every write and delete calls
# Assert-ConformancePath at the call, and a failure reason never quotes a program's output: it names the
# line of the spec's text that differs, or a path below the home by name.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test"). X8 also runs the lease CLI,
# the program AGENTSPACE_CMD names. This file names no AGENTSPACE_*_CMD variable that operator.md does not.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-host-retire.ps1
param([string]$Part = '*')
. (Join-Path $PSScriptRoot 'host-commands-common.ps1')
. (Join-Path $PSScriptRoot 'platform-common.ps1')
# This file reads SystemRoot at load, below, before Invoke-HostFile, so the harness's check of whether it can run
# here comes first (#0455; D165 R4a): off Windows, one SKIPPED line and exit 2.
Assert-ConformanceCanRun

$ErrorActionPreference = 'Stop'

# ---- The spec's texts, copied from docs/operator.md and never from a run ----

$script:RtHelpTop = @'
Usage: agentspace-operator <command> [-Host <project> | -All] [-Platform <os/arch>] [-GiB <n>] [-Alias <alias>] [-InstanceType <type>] [-Confirm <host name>] [-Unleased] [-Project <project>] [-Remove] [-Set <region>] [-Region <region>] [-Add <disk>] [-Grow <disk>] [-Rename <disk>] [-Name <new name>] [-DiscardWork] [-End | -PutAway | -BringBack] [-DryRun] [-Join] [-Check] [-Quiet] [--help]

Manages agentspace's hosts from the laptop: each host's stack, its power, its
system files and toolchain, the SSH CA they trust, the localswim Bot token
and each project's GitHub token they use, the region and network new hosts are
made in, and the disks a project adds to each host. A project can have
several hosts on one platform. Every command but ca, guard, github-token, region,
network, shared, tailscale-client and aws-roles names its host with -Host, or
every host with -All.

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
  shared     Make what the new hosts of a region share: roles, instance
             profiles and a security group; or bring it up to date
  disk       List, add, grow, rename or remove the disks a project adds to
             its host
  boot-disk  Put away a stopped host's boot disk or bring it back
  desktop    Open the desktop of a project's Windows GPU host in Amazon
             DCV's viewer
  tailscale-client
             Store the Tailscale client that lets a new Windows GPU host
             join your Tailscale network, encrypted, read from stdin; or
             remove it
  aws-roles  Make agentspace's two AWS roles and their profiles in your AWS
             settings, after a yes; check them; or remove them

Parameters:
  -Host <project>.<hostname>
                   Select one host. With just <project>, select the
                   platform's default host even if others exist
  -Platform <os/arch>
                   With -Host: that host's platform, linux/arm64 (default),
                   linux/amd64 or windows/amd64, the one desktop is for and
                   means without it; disk has no default; ca, guard and -All
                   take none
  -All             For status, down and sync: every host, one at a time
  -GiB <n>         For grow: the GiB to add (default 2); for disk -Add: the
                   disk's size; for disk -Grow: the GiB to add
  -Alias <alias>   For up: the SSH host alias the token push uses
                   (default: the host's own)
  -InstanceType <type>
                   For deploy: the instance type to give the host
  -Confirm <host name>
                   For retire: the host's name, typed out; for disk
                   -Remove: <host name>:<disk>; for aws-roles:
                   agentspace-stacks
  -Unleased        For down: stop the host only if it has no live lease
                   and no run is making it
  -Project <project>
                   For github-token: the project whose GitHub token to store
                   or remove
  -Remove          For github-token: remove the project's token; for
                   tailscale-client: remove the client; for aws-roles:
                   remove the profiles, then the roles
  -Remove <disk>   For disk: the disk to remove, with everything on it
  -Set <region>    For region: the region new hosts are made in
  -Region <region> For network and shared: the region to make them in
  -Add <disk>      For disk: the disk to make or raise, by its name on Linux
                   and its letter, D, E, F or G, on Windows
  -Grow <disk>     For disk: the disk to grow
  -Rename <disk>   For disk on a Linux host: the disk to give another name
  -Name <new name> For disk -Rename: the disk's new name
  -DiscardWork     For disk -Remove on a Linux host: look for no unsaved work
  -End             For disk: apply the terms of the host's last lease hold
  -PutAway         For boot-disk, take one step to save the disk as a snapshot
  -BringBack       For boot-disk, return the disk to the same machine
  -DryRun          For disk -End and boot-disk, report without making changes
  -Join            For desktop: let the host join Tailscale first
  -Check           For aws-roles: change nothing, and say what differs
  -Quiet           Print no progress or warnings; failures, status and
                   disk's list, dry runs and boot-disk's result still print
  -h, --help       Print this help, or a command's, and exit

The operator's own messages go to stderr; deploy, sync, bootstrap, provision,
grow, network, shared and disk pass other programs' output through. up writes
nothing to stdout, so it is safe in an SSH ProxyCommand. github-token and
tailscale-client print their link and their result to stdout. A GitHub token
or a Tailscale secret on the command line is refused, by every command.

Exit codes:
  0  Success
  1  Failure or usage error; the message on stderr says which
'@
$script:RtHelpRetire = @'
Usage: agentspace-operator retire -Host <project> [-Platform <os/arch>] -Confirm <host name> [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Destroys a host for good: deletes its CloudFormation stack in the host's
region, which deletes the host's instance and its root volume, waits for the
delete to end, then removes the host's record from ~/.agentspace/hosts.json,
its folder in ~/.agentspace/hosts, its SSH alias and its host key. The root
volume, and everything on it, is gone for good. The next lease for that name
makes a new host.

  -Host <project>       The project whose host to retire.
  -Platform <os/arch>   The host's platform (default: linux/arm64).
  -Confirm <host name>  For a named host, <project>.<os>-<arch>.<hostname>.
                        For the original host, <project> on linux/arm64 or
                        <project>.<os>-<arch> on any other platform.

Refuses, before any AWS call, a host with a live lease,
and a host that a provisioning run or a deploy is working
on. It then reads the host's volumes and kept snapshots before its first
change. It refuses a host that still has a disk or whose disks cannot be
read. Use disk -Remove to remove one. A host with no record has
nothing to retire. Run it again to finish a retire that stopped part way.

Exit codes: 0 retired, or nothing to retire; 1 failure.
'@
function Get-RtHelp([string]$Text) { (($Text -replace "`r`n", "`n") + "`n") }

$script:RtSignIn = "agentspace: AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry."
$script:RtCredText = 'Unable to locate credentials. You can configure credentials by running "aws login".'
$script:RtCommands = 'The commands are deploy, up, sync, bootstrap, provision, ca, down, status, grow, guard, retire, github-token, region, network, shared, disk, boot-disk, desktop, tailscale-client and aws-roles.'
$script:RtTmpHex = 'a1b2c3d4e5f60718'
$script:RtKeygen = Join-Path $env:SystemRoot 'System32\OpenSSH\ssh-keygen.exe'

function Get-RtMsgDeleting([string]$Stack) { "Deleting stack '$Stack' in us-east-2, and with it the host's instance and its disk..." }
function Get-RtMsgDeleted([string]$Stack) { "Stack '$Stack' is deleted." }
function Get-RtMsgGone([string]$Stack) { "Stack '$Stack' does not exist; removing the host's record and laptop files." }
function Get-RtMsgWaiting([string]$Stack) { "Stack '$Stack' is already being deleted; waiting for it..." }
function Get-RtMsgRetired([string]$Name, [string]$Stack) { "Retired '$Name': its stack '$Stack', its record and its laptop files are gone." }
function Get-RtMsgBusy([string]$Name) { "agentspace: A provisioning run or deploy for '$Name' is already running; the retire did not run." }
# The one line a retire says once, first, while another command holds the host's provision.lock.
function Get-RtMsgWaitingLock([string]$Name) { "Another command is working on host '$Name'; waiting up to 60 seconds for it..." }
# The problem of a run that ended before its 60-second wait could have (59, so that a clock's grain fails nothing).
function Get-RtWaitProblems($C) {
  if ($C.Run.Elapsed -lt 59) { "The run ended after $([int]$C.Run.Elapsed) seconds, so it did not wait 60 for the lock" }
}
function Get-RtMsgLive([string]$Project, [string]$Platform, [string]$Name) { "agentspace: Project '$Project' has a live lease on $Platform, so its host '$Name' is not retired." }
function Get-RtMsgConfirm([string]$Arg, [string]$Name) { "agentspace: -Confirm '$Arg' is not the host's name, '$Name'; nothing was retired." }
function Get-RtMsgNoRecord([string]$Name) { "Host '$Name' has no record; there is nothing to retire." }
function Get-RtMsgLeft([string]$Name) { "Host '$Name' had no record; removed the laptop files it left." }
# The two lines that come last once a windows/amd64 host is gone, and none for a Linux host (retire, step 12; D208 S12;
# E1.15-T02-S08, #0562).
function Get-RtMsgDevice([string]$Project, [string]$Platform) {
  if ($Platform -cne 'windows/amd64') { return }
  "If this host had joined Tailscale, its device '$Project-windows-amd64' is still listed there; agentspace does not remove it."
  "Remove it in Tailscale's admin console, if it is there: https://console.tailscale.com/admin/machines"
}
# The plant that a result about those two lines MUST fail under, by platform (plants-wanted: ts25 and ts26).
function Get-RtDeviceTag([string]$Platform) {
  if ($Platform -ceq 'windows/amd64') { '(plant ts25-retire-silent)' } else { '(plant ts26-retire-linux-too)' }
}
$script:RtMsgNeedHost = 'agentspace: retire needs -Host <project>.'
$script:RtMsgNeedConfirm = 'agentspace: retire needs -Confirm <host name>.'
# The command line the failure messages suggest: -Platform follows -Host for a host not on linux/arm64, and only then.
function Get-RtRerun([string]$Project, [string]$Platform, [string]$Name) {
  $plat = if ($Platform -ceq 'linux/arm64') { '' } else { " -Platform $Platform" }
  "agentspace-operator retire -Host $Project$plat -Confirm $Name"
}
function Get-RtCallDelete([string]$Stack) { "cloudformation delete-stack --region us-east-2 --output json --stack-name $Stack" }
function Get-RtDoesNotExist([string]$Stack) { "An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id $Stack does not exist" }
function Get-RtRetireArgs([string]$Project, [string]$Platform, [switch]$Quiet) {
  $a = @('retire', '-Host', $Project)
  if ($Platform -cne 'linux/arm64') { $a += @('-Platform', $Platform) }
  $a += @('-Confirm', (Get-PfHostName $Project $Platform))
  if ($Quiet) { $a += '-Quiet' }
  $a
}
function Get-RtHostsText([string[]]$Records) { '{"version":0,"hosts":[' + ($Records -join ',') + ']}' + "`n" }
# The bytes of a text, as one object: an empty text gives an empty array, which a function would otherwise return as nothing.
function Get-RtUtf8([string]$Text) { , [Text.UTF8Encoding]::new($false).GetBytes($Text) }

# ---- Writing into the throwaway home ----

function Write-RtText([string]$Path, [string]$Text) {
  $h = $script:Fx.H
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path (Split-Path -Parent $Path)) | Out-Null
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $h -Path $Path), (Get-RtUtf8 $Text))
}
function Invoke-RtKeygen([string[]]$Arguments) {
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $script:Fx.H
  Start-ConformanceProcess -FilePath $script:RtKeygen -Arguments $Arguments -ChildEnvironment $childEnv -TimeoutSeconds 60
}
# Three real ed25519 keys, made by the real ssh-keygen in the home's root (outside the profile folder).
function Initialize-RtKeys {
  $h = $script:Fx.H
  $dir = Join-Path $h.Root 'rtkeys'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $dir) | Out-Null
  $script:RtBlob = @{}
  foreach ($n in 'k1', 'k2', 'k3') {
    $f = Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $dir $n)
    $r = Invoke-RtKeygen @('-q', '-t', 'ed25519', '-N', '', '-f', $f)
    if ($r.ExitCode -ne 0 -or -not (Test-Path -LiteralPath "$f.pub" -PathType Leaf)) { throw 'ssh-keygen made no key for the case' }
    $script:RtBlob[$n] = ((Get-Content -LiteralPath "$f.pub" -Raw).Trim() -split '\s+')[1]
  }
  $script:RtHashed = @{}
}
# One known_hosts line, ending in CRLF as Windows OpenSSH writes it. A hashed one is made by the real
# `ssh-keygen -H -f` on a file of the case's own, never by any other means (pin P18).
function Get-RtLine([string]$HostName, [string]$Key, [switch]$Hashed) {
  $line = "$HostName ssh-ed25519 $($script:RtBlob[$Key])`r`n"
  if (-not $Hashed) { return $line }
  $ck = "$HostName/$Key"
  if (-not $script:RtHashed.ContainsKey($ck)) {
    $src = Join-Path $script:Fx.H.Root 'rtkeys\hash-src'
    Write-RtText $src $line
    $r = Invoke-RtKeygen @('-H', '-f', (Assert-ConformancePath -ConformanceHome $script:Fx.H -Path $src))
    $text = if ($r.ExitCode -eq 0) { [IO.File]::ReadAllText($src) } else { '' }
    Remove-HomePath $src
    Remove-HomePath "$src.old"
    if (-not $text.StartsWith('|1|') -or -not $text.EndsWith("`r`n")) { throw 'ssh-keygen -H made no hashed line for the case' }
    $script:RtHashed[$ck] = $text
  }
  $script:RtHashed[$ck]
}

# ---- The world a case seeds ----

# Removes what Reset-HostCase leaves of a former case: agentspace's known_hosts and its .old, the guard's log,
# the lease folders, the state folder, the user's own known_hosts and an alias file's temporary files.
function Clear-RtExtras {
  $fx = $script:Fx
  foreach ($n in 'known_hosts', 'known_hosts.old', 'guard.log', 'leases') { Remove-HomePath (Join-Path $fx.Agentspace $n) }
  Remove-HomePath $fx.H.StateDir
  Remove-HomePath (Join-Path $fx.SshDir 'known_hosts')
  foreach ($f in @(Get-ChildItem -LiteralPath $fx.SshDir -Force -ErrorAction SilentlyContinue)) {
    if ($f.Name -like '*.agentspace-tmp-*') { Remove-HomePath $f.FullName }
  }
}
# A host's folder, by mode: full (the files state.md names, and the temporary files its sections name), none,
# keyonly (the key alone) or lockonly (provision.lock alone). Returns the paths it wrote.
function Add-RtHostFolder($Pf, [string]$Mode = 'full') {
  $made = [System.Collections.Generic.List[string]]::new()
  $add = { param($path, $text) Write-RtText $path $text; $made.Add($path) }
  if ($Mode -ceq 'none') { return @() }
  if ($Mode -ceq 'keyonly') { & $add $Pf.Key "not a key, a case's file`n"; return $made.ToArray() }
  if ($Mode -ceq 'lockonly') { & $add $Pf.Lock ''; return $made.ToArray() }
  & $add $Pf.Key "not a key, a case's file`n"
  & $add ($Pf.Key + '.pub') "not a public key, a case's file`n"
  & $add $Pf.Cert "not a certificate, a case's file`n"
  & $add $Pf.Log "a provisioning run's line`n"
  & $add $Pf.Stamp '{"stamp":"made up"}'
  & $add (Join-Path $Pf.Dir 'run-refused') "a refused run's note, a case's file`n"
  & $add $Pf.Lock ''
  & $add (Join-Path $Pf.Dir "sign-$($script:RtTmpHex).pub") "a killed signing's file`n"
  & $add (Join-Path $Pf.Dir "sign-$($script:RtTmpHex)-cert.pub") "a killed signing's file`n"
  & $add (Join-Path $Pf.Dir "localswim-pushed.json.$($script:RtTmpHex).tmp") "a killed push's file`n"
  $made.ToArray()
}
function Get-RtAliasText([string]$HostName) {
  "# agentspace host $HostName; written by agentspace. Do not edit.`nHost agentspace-host.$HostName`n  User ubuntu`n  StrictHostKeyChecking accept-new`n"
}
# A lease record of a windows/amd64 lease carries that platform's profile and login user, as the lease CLI writes it.
function Get-RtLeaseFix([string]$Text) {
  if ($Text -notlike '*"platform":"windows/amd64"*') { return $Text }
  $Text.Replace('"profile":"agent-linux@3"', '"profile":"agent-windows"').Replace('"user":"ubuntu"', '"user":"agent"')
}
# Seeds the world one case runs in, and returns what the case needs to know of it. The target is a host of
# $Project on $Platform; with it are the same project's host on another platform (whose name is the target's
# plus a suffix, or the target's without one, so a match by prefix is caught), another project's host,
# swimcoach's host, the lease state file, lease aliases and folders, the project list, the guard's log, the ssh config and the
# user's own known_hosts.
function Initialize-RtWorld {
  param(
    [string]$Project = 'agentspace', [string]$Platform = 'linux/arm64',
    [switch]$NoRecord, [switch]$NoType, [switch]$NoAlias,
    [ValidateSet('full', 'none', 'keyonly', 'lockonly')][string]$Folder = 'full',
    [ValidateSet('full', 'missing', 'others')][string]$KnownHosts = 'full',
    [string[]]$Leases = $null, [switch]$NoLeaseFile
  )
  $fx = $script:Fx
  $t = Get-PfFiles $Project $Platform
  $stack = Get-PfStack $Project $Platform
  $aliasName = Get-PfAlias $Project $Platform
  $platform2 = if ($Platform -ceq 'linux/arm64') { 'windows/amd64' } else { 'linux/arm64' }
  $o2 = Get-PfFiles $Project $platform2
  $o1 = Get-PfFiles 'bravo' 'linux/arm64'
  $type = if ($Platform -ceq 'linux/arm64') { 'm9g.xlarge' } elseif ($Platform -ceq 'windows/amd64') { 'm8a.4xlarge' } else { 'm8a.xlarge' }
  # The registry: swimcoach's host, the target, the project's other host, another project's host.
  $recT = New-PfRecord -Project $Project -Platform $Platform -InstanceId $script:IdA -InstanceType $type -NoInstanceType:$NoType
  $recTBare = New-PfRecord -Project $Project -Platform $Platform -InstanceId $script:IdA -NoInstanceType
  $recO2 = New-PfRecord -Project $Project -Platform $platform2 -InstanceId $script:IdB
  $recO1 = New-PfRecord -Project 'bravo' -InstanceId $script:IdC
  $box = New-BoxRecord
  $before = if ($NoRecord) { @($box, $recO2, $recO1) } else { @($box, $recT, $recO2, $recO1) }
  $first = if ($NoRecord) { $before } else { @($box, $recTBare, $recO2, $recO1) }
  $after = @($box, $recO2, $recO1)
  Set-HostsRecords $before
  # hosts.lock exists, as it does once the registry has been written: a run that takes it makes no new file.
  Write-RtText $fx.HostsLock ''
  # The folders and the operator aliases of the three hosts.
  $files = [System.Collections.Generic.List[string]]::new()
  foreach ($f in @(Add-RtHostFolder $t $Folder)) { $files.Add($f) }
  Add-RtHostFolder $o2 'full' | Out-Null
  Add-RtHostFolder $o1 'full' | Out-Null
  $tmpAlias = Join-Path $fx.SshDir "$aliasName.agentspace-tmp-$($script:RtTmpHex)"
  if (-not $NoAlias) {
    Write-RtText $t.Alias (Get-RtAliasText $t.Name)
    Write-RtText $tmpAlias (Get-RtAliasText $t.Name)
    $files.Add($t.Alias); $files.Add($tmpAlias)
  }
  foreach ($o in @($o2, $o1)) {
    Write-RtText $o.Alias (Get-RtAliasText $o.Name)
    Write-RtText (Join-Path $fx.SshDir "agentspace-host.$($o.Name).agentspace-tmp-$($script:RtTmpHex)") (Get-RtAliasText $o.Name)
  }
  Write-RtText (Join-Path $fx.SshDir 'config') "Include agentspace.d/*`nHost mine`n  User me`n"
  # agentspace's known_hosts: the target's lines, hashed and plain, among the other hosts' lines.
  $kh = Join-Path $fx.Agentspace 'known_hosts'
  $o1Alias = "agentspace-host.$($o1.Name)"
  $o2Alias = "agentspace-host.$($o2.Name)"
  $others = (Get-RtLine $o1Alias 'k2') + (Get-RtLine $o2Alias 'k3') + (Get-RtLine $o1Alias 'k2' -Hashed)
  $khText = $null
  $khMarked = $null
  if ($KnownHosts -ceq 'full') {
    $khFirst = Get-RtLine $o1Alias 'k2'
    $khHashed = Get-RtLine $aliasName 'k1' -Hashed
    $khMiddle = Get-RtLine $o2Alias 'k3'
    $khPlain = Get-RtLine $aliasName 'k1'
    $khLast = Get-RtLine $o1Alias 'k2' -Hashed
    $khText = $khFirst + $khHashed + $khMiddle + $khPlain + $khLast
    # What a retire leaves: the host's two lines with their first byte made '#', and no other byte changed.
    $khMarked = $khFirst + '#' + $khHashed.Substring(1) + $khMiddle + '#' + $khPlain.Substring(1) + $khLast
  } elseif ($KnownHosts -ceq 'others') { $khText = $others; $khMarked = $others }
  if ($null -ne $khText) { Write-RtText $kh $khText }
  Write-RtText (Join-Path $fx.SshDir 'known_hosts') ((Get-RtLine 'github.example' 'k2') + (Get-RtLine $aliasName 'k1'))
  # The lease state file, its lock, lease aliases and lease folders.
  New-HomeFolder $fx.H.StateDir
  Write-RtText (Join-Path $fx.H.StateDir 'leases.lock') ''
  if (-not $NoLeaseFile) {
    if ($null -eq $Leases) {
      $Leases = @(
        (New-PfLease -Project $Project -Platform $Platform -State released -Expires (Get-PfAhead 30) -Released (Get-PfAgo 20)),
        (New-PfLease -Project $Project -Platform $Platform -State ready -Expires (Get-PfAgo 10)),
        (New-PfLease -Project $Project -Platform $Platform -State unsatisfiable),
        (New-PfLease -Project 'bravo' -Platform $Platform -State ready -Expires (Get-PfAhead 30)),
        (New-PfLease -Project $Project -Platform $platform2 -State pending)
      )
    }
    $Leases = @($Leases | ForEach-Object { Get-RtLeaseFix $_ })
    Set-PfLeases $Leases
    foreach ($l in $Leases) {
      $d = ConvertFrom-Json -InputObject $l
      if ($d.state -ceq 'ready') {
        Write-RtText (Join-Path $fx.AliasDir $d.ssh.host_alias) "# agentspace lease $($d.id); written by agentspace. Do not edit.`nHost $($d.ssh.host_alias)`n  User ubuntu`n"
        Write-RtText (Join-Path $fx.Agentspace "leases\$($d.id)\id_ed25519") "not a key, a case's file`n"
      }
    }
  }
  Write-RtText (Join-Path $fx.Agentspace 'projects.json') ('{"version":0,"projects":[{"name":"agentspace","approved":"2026-11-20"},{"name":"bravo","approved":"2026-11-20"}]}' + "`n")
  Write-RtText (Join-Path $fx.Agentspace 'guard.log') "2026-11-27T00:00:00Z stopped host=bravo`n"
  [pscustomobject]@{
    Project = $Project; Platform = $Platform; Name = $t.Name; Stack = $stack; AliasName = $aliasName
    Dir = $t.Dir; Pf = $t; AliasPath = $t.Alias; AliasTmp = $tmpAlias; Files = $files.ToArray()
    KnownHosts = $kh; KnownHostsOld = "$kh.old"; OthersText = $others; MarkedText = $khMarked
    O1 = $o1; O2 = $o2; Platform2 = $platform2
    HostsBefore = (Get-RtHostsText $before); HostsFirst = (Get-RtHostsText $first); HostsAfter = (Get-RtHostsText $after)
  }
}

# ---- Seeing what a run changed ----

# Every file under the home's profile folder as its relative path and a hash of its bytes, a lock file by its
# name alone (a held one cannot be read), and every folder. PowerShell's own start-up data is left out.
function Get-RtMap {
  $root = Assert-ConformancePath -ConformanceHome $script:Fx.H -Path $script:Fx.H.UserProfile
  $m = [ordered]@{}
  foreach ($f in @(Get-ChildItem -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue)) {
    $rel = $f.FullName.Substring($root.Length).TrimStart('\')
    if ($rel -like 'AppData\*') { continue }
    if ($f.PSIsContainer) { $m[$rel + '\'] = '(folder)'; continue }
    if ($f.Name -like '*.lock') { $m[$rel] = '(lock file)'; continue }
    try { $m[$rel] = [BitConverter]::ToString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes($f.FullName))) } catch { $m[$rel] = '(unreadable)' }
  }
  $m
}
# The relative paths that differ between two maps: changed, added or removed. Names only, never bytes.
function Get-RtMapDiff($A, $B) {
  $names = [System.Collections.Generic.SortedSet[string]]::new([StringComparer]::Ordinal)
  foreach ($k in $A.Keys) { if (-not $B.Contains($k) -or $A[$k] -cne $B[$k]) { [void]$names.Add($k) } }
  foreach ($k in $B.Keys) { if (-not $A.Contains($k)) { [void]$names.Add($k) } }
  @($names)
}
function Get-RtRel([string]$Path) {
  $root = Assert-ConformancePath -ConformanceHome $script:Fx.H -Path $script:Fx.H.UserProfile
  $full = Assert-ConformancePath -ConformanceHome $script:Fx.H -Path $Path
  $full.Substring($root.Length).TrimStart('\')
}
# A path in stderr written as the token the case names it by, in both spellings the home can have.
function ConvertTo-RtTokens([string]$Text, [hashtable]$Paths) {
  foreach ($k in @($Paths.Keys | Sort-Object { $Paths[$_].Length } -Descending)) {
    $p = [string]$Paths[$k]
    foreach ($s in @($p, (Assert-ConformancePath -ConformanceHome $script:Fx.H -Path $p) | Select-Object -Unique)) {
      $Text = $Text -ireplace [regex]::Escape($s), $k
    }
  }
  $Text
}

# ---- Running a case ----

# Runs the operator once. Invoke-HostRun takes no empty argument list, so the one case with none runs it directly.
function Invoke-RtOperator([string[]]$Arguments, [hashtable]$Environment = @{}) {
  if ($Arguments.Count -gt 0) { return Invoke-HostRun -Arguments $Arguments -Environment $Environment }
  $fx = $script:Fx
  Invoke-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD' -ConformanceHome $fx.H -Arguments @() -Environment ($fx.Env + $Environment) -TimeoutSeconds 120
}
# Resets the home, seeds it, hides the CA (unless the case needs it), takes the home's map and runs the operator once.
function Invoke-RtRun {
  param([string[]]$Arguments, [scriptblock]$Seed, [hashtable]$Environment = @{}, [switch]$KeepCa)
  Reset-HostCase
  Clear-RtExtras
  $w = $null
  if ($Seed) { $w = & $Seed }
  if (-not $KeepCa) { Hide-Ca }
  $beforeMap = Get-RtMap
  $r = Invoke-RtOperator $Arguments $Environment
  [pscustomobject]@{ Run = $r; Before = $beforeMap; W = $w }
}
# The problems of one run's exit code and streams. Stdout is exact. Stderr is exact too, with the paths in $Paths
# written as their tokens, or, with $Pattern, one regular expression matched against the whole of it.
function Get-RtRunProblems($R, [int]$Exit, [string]$Stdout = '', $Stderr = $null, [hashtable]$Paths = @{}, [string]$Pattern = '') {
  $p = [System.Collections.Generic.List[string]]::new()
  if ($R.TimedOut) { return @('It timed out') }
  if ($R.ExitCode -ne $Exit) { $p.Add("Exit $($R.ExitCode), not $Exit") }
  $x = Compare-Text 'Stdout' $R.Stdout $Stdout
  if ($x) { $p.Add($x) }
  if ($R.Stderr -match 'CategoryInfo|At line:|Exception|panicked') { $p.Add('Stderr shows a runtime error record') }
  if ($R.Stderr.Contains("`r") -or $R.Stdout.Contains("`r")) { $p.Add('A stream holds a carriage return') }
  $norm = ConvertTo-RtTokens $R.Stderr $Paths
  if ($Pattern) { if ($norm -cnotmatch $Pattern) { $p.Add('Stderr is not one line of the form the spec gives') } }
  elseif ($null -ne $Stderr) { $x = Compare-Text 'Stderr' $norm ([string]$Stderr); if ($x) { $p.Add($x) } }
  $p.ToArray()
}
# The problems of the stand-ins' calls: the AWS CLI's exactly as given, and no ssh or scp call at all.
function Get-RtCallProblems($Want) {
  $p = [System.Collections.Generic.List[string]]::new()
  Add-CallProblem $p 'The AWS CLI' (Get-AwsCalls) @($Want)
  Add-CallProblem $p 'ssh' (Get-SshCalls) @()
  Add-CallProblem $p 'scp' (Get-ScpCalls) @()
  $p.ToArray()
}
# One refusal, or one run whose whole outcome is its line: the exit code, stdout, stderr, the calls and, unless
# -AnyChange, that nothing in the home changed. -Stderr is the exact text, with a line feed added to a line
# that lacks one; none given means an empty stderr. $Check adds problems of its own.
function Test-RtLine {
  param(
    [Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][AllowEmptyCollection()][AllowEmptyString()][string[]]$Arguments,
    [int]$Exit = 1, [string]$Stdout = '', [string]$Stderr = '', [string]$StderrPattern = '',
    [string[]]$Calls = @(), [scriptblock]$Seed, [hashtable]$Environment = @{}, [hashtable]$Paths = @{},
    [switch]$KeepCa, [switch]$AnyChange, [scriptblock]$Check
  )
  $wantErr = if ($Stderr -ne '' -and -not $Stderr.EndsWith("`n")) { $Stderr + "`n" } else { $Stderr }
  Invoke-PfCase $Name {
    param($p)
    $c = Invoke-RtRun -Arguments $Arguments -Seed $Seed -Environment $Environment -KeepCa:$KeepCa
    foreach ($m in @(Get-RtRunProblems $c.Run $Exit $Stdout $wantErr $Paths $StderrPattern)) { $p.Add($m) }
    foreach ($m in @(Get-RtCallProblems $Calls)) { $p.Add($m) }
    if (-not $AnyChange) { foreach ($d in @(Get-RtMapDiff $c.Before (Get-RtMap))) { $p.Add("The home changed: $d") } }
    if ($Check) { foreach ($m in @(& $Check $c)) { if ($m) { $p.Add([string]$m) } } }
  }
}
# One run, and one result for each outcome: $Outcomes maps a name to a block that takes the run's record and
# returns problems.
function Test-RtOutcomes {
  param(
    [Parameter(Mandatory)][string]$Prefix, [Parameter(Mandatory)][string[]]$Arguments, [scriptblock]$Seed,
    [hashtable]$Environment = @{}, [switch]$KeepCa, [Parameter(Mandatory)]$Outcomes
  )
  $c = $null; $why = $null
  try { $c = Invoke-RtRun -Arguments $Arguments -Seed $Seed -Environment $Environment -KeepCa:$KeepCa } catch { $why = $_.Exception.Message }
  foreach ($k in @($Outcomes.Keys)) {
    $ob = $Outcomes[$k]
    Invoke-PfCase "${Prefix}: $k" {
      param($p)
      if ($null -eq $c) { throw "The run could not be made: $why" }
      foreach ($m in @(& $ob $c $k)) { if ($m) { $p.Add([string]$m) } }
    }
  }
}
# Both AWS calls a host's retire makes before its first change read its disks on the host's own
# platform. Every platform's retire makes it (#0546; D206 E5; and from #0567, D209 X14).
function Get-RtCallDisks([string]$Project, [string]$Platform) {
  "ec2 describe-volumes --region us-east-2 --output json --filters Name=tag:agentspace-project,Values=$Project Name=tag:agentspace-platform,Values=$Platform"
  "ec2 describe-snapshots --region us-east-2 --output json --owner-ids self --filters Name=tag:agentspace-project,Values=$Project Name=tag-key,Values=agentspace-kept"
}
# The boot inventory is read after the stack is gone, even on a rerun (D268 J19).
function Get-RtCallBoot([string]$Name) {
  "ec2 describe-volumes --region us-east-2 --output json --filters Name=tag:agentspace-boot,Values=$Name"
  "ec2 describe-snapshots --region us-east-2 --output json --owner-ids self --filters Name=tag:agentspace-boot,Values=$Name"
}
# The registry text the stand-in saw at a call (the call's `hosts` member).
function Get-RtHostsAtCall($Calls, [int]$Index) { if ($Calls.Count -gt $Index) { [string]$Calls[$Index].hosts } else { $null } }
# The problems of a retired host: nothing of its own left, and the registry without its record.
function Get-RtGoneProblems($C) {
  $w = $C.W
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($f in $w.Files) { if (Test-Path -LiteralPath $f) { $p.Add("The host's file is still there: $(Get-RtRel $f)") } }
  if (Test-Path -LiteralPath $w.Dir) { $p.Add('The host''s folder is still there') }
  if (-not (Test-SameBytes (Get-FileBytesOrNull $script:Fx.HostsFile) (Get-RtUtf8 $w.HostsAfter))) {
    $p.Add('hosts.json is not the registry without the host''s record, every other record as it was')
  }
  $p.ToArray()
}
# The problems of a host that is kept: every file but hosts.json as it was, and hosts.json holding the record
# with its instance_type removed (step 5) and nothing else changed.
function Get-RtKeptProblems($C) {
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($d in @(Get-RtMapDiff $C.Before (Get-RtMap))) { if ($d -cne '.agentspace\hosts.json') { $p.Add("The home changed: $d") } }
  if (-not (Test-SameBytes (Get-FileBytesOrNull $script:Fx.HostsFile) (Get-RtUtf8 $C.W.HostsFirst))) {
    $p.Add('hosts.json is not the registry with the host''s instance_type removed and nothing else changed')
  }
  $p.ToArray()
}
# The problems of a group of paths a run MUST NOT change (X7): a path ending in a backslash or a hyphen is a
# prefix, any other is the whole path.
function Get-RtGroupProblems($C, $Entries) {
  foreach ($d in @(Get-RtMapDiff $C.Before (Get-RtMap))) {
    foreach ($e in $Entries) {
      if ($d -ceq $e -or (($e.EndsWith('\') -or $e.EndsWith('-')) -and $d.StartsWith($e))) { "The home changed: $d"; break }
    }
  }
}
# The stand-in's scenario for a host's stack: describe-stacks's steps, and delete-stack's when given.
# The host's disks read as none, which retire asks before its first change (#0546; D206 E5; D209 X14).
function Set-RtStack([string]$Stack, $Describe, $Delete = $null) {
  $s = @{ "cloudformation describe-stacks $Stack" = @($Describe); 'ec2 describe-volumes' = @(New-Step '{"Volumes":[]}'); 'ec2 describe-snapshots' = @(New-Step '{"Snapshots":[]}') }
  if ($null -ne $Delete) { $s['cloudformation delete-stack'] = @($Delete) }
  Set-AwsScenario $s
}
function New-RtStep([string]$Stack, [string]$Status) { New-Step (New-StackDoc -StackName $Stack -Status $Status) }
# One of describe-stacks's answers, by a short code.
function New-RtDescribeStep([string]$Code, [string]$Stack) {
  if ($Code -cmatch '^S:(.+)$') { return (New-RtStep $Stack $Matches[1]) }
  switch ($Code) {
    'DNE' { return (New-Step '' (Get-RtDoesNotExist $Stack) 254) }
    'SIGNIN' { return (New-Step '' $script:RtCredText 255) }
    'ACCESS' { return (New-Step '' 'An error occurred (AccessDenied) when calling the DescribeStacks operation: User is not authorized' 254) }
    'NOSTATUS' { return (New-Step '{"Stacks":[{"StackName":"x","Outputs":[]}]}') }
    'NOSTRING' { return (New-Step '{"Stacks":[{"StackName":"x","StackStatus":5}]}') }
    'NOSTACKS' { return (New-Step '{"Stacks":[]}') }
  }
  throw "No such describe step: $Code"
}
function New-RtDeleteStep([string]$Code) {
  switch ($Code) {
    'SIGNIN' { return (New-Step '' $script:RtCredText 255) }
    'ACCESS' { return (New-Step '' 'An error occurred (AccessDenied) when calling the DeleteStack operation: User is not authorized' 254) }
  }
  throw "No such delete step: $Code"
}
# One case of the stack's states (X5): the describe-stacks steps, the delete-stack step, the exit code, the stderr
# lines ({S} the stack, {N} the host's name, {R} the command to run again), the calls (D describe, X delete) and
# whether the host is left gone or kept.
function Test-RtStackCase {
  param(
    [Parameter(Mandatory)][string]$Name, [string]$Platform = 'linux/arm64', [Parameter(Mandatory)][string[]]$Describe, [string]$Delete = '',
    [Parameter(Mandatory)][int]$ExitWanted, [Parameter(Mandatory)][string[]]$Lines, [Parameter(Mandatory)][string[]]$CallCodes,
    [Parameter(Mandatory)][ValidateSet('gone', 'kept')][string]$Leaves
  )
  $stackN = Get-PfStack 'agentspace' $Platform
  $nm = Get-PfHostName 'agentspace' $Platform
  $rr = Get-RtRerun 'agentspace' $Platform $nm
  $want = Join-Lines @($Lines | ForEach-Object { $_.Replace('{S}', $stackN).Replace('{N}', $nm).Replace('{R}', $rr) })
  $wantCalls = @(Get-RtCallDisks 'agentspace' $Platform) + @($CallCodes | ForEach-Object { if ($_ -ceq 'D') { Get-CallStack $stackN } else { Get-RtCallDelete $stackN } })
  if ($Leaves -ceq 'gone') { $wantCalls += @(Get-RtCallBoot $nm) }
  $seedCase = {
    $w = Initialize-RtWorld -Platform $Platform
    $steps = @($Describe | ForEach-Object { New-RtDescribeStep $_ $w.Stack })
    $del = if ($Delete) { New-RtDeleteStep $Delete } else { $null }
    Set-RtStack $w.Stack $steps $del
    $w
  }
  $left = if ($Leaves -ceq 'gone') { 'removes the host''s record and every file of it' } else { 'keeps every file and the host''s record, which has lost its instance_type (step 5)' }
  Test-RtOutcomes -Prefix $Name -Arguments (Get-RtRetireArgs 'agentspace' $Platform) -Seed $seedCase -Outcomes ([ordered]@{
      "exits $ExitWanted with exactly these lines on stderr and nothing on stdout" = { param($c) Get-RtRunProblems $c.Run $ExitWanted '' $want }
      'makes exactly these AWS calls, in this order, and no ec2 or ssm call but reads of the host''s disks' = { param($c) Get-RtCallProblems $wantCalls }
      $left = { param($c) if ($Leaves -ceq 'gone') { Get-RtGoneProblems $c } else { Get-RtKeptProblems $c } }
    })
}

# A process the case runs beside the case, for X8: the operator started through the harness, on a thread of its
# own, so that the case runs the lease CLI while it waits.
function Start-RtOperator([string[]]$Arguments, [hashtable]$Environment) {
  $fx = $script:Fx
  $merged = @{}
  foreach ($k in $fx.Env.Keys) { $merged[$k] = $fx.Env[$k] }
  foreach ($k in $Environment.Keys) { $merged[$k] = $Environment[$k] }
  $child = Get-ConformanceChildEnvironment -ConformanceHome $fx.H -Override $merged
  $env2 = @{}
  foreach ($k in $child.Keys) { $env2[$k] = $child[$k] }
  $harness = Join-Path $PSScriptRoot '..\lease-cli\harness.ps1'
  $ps = [powershell]::Create()
  [void]$ps.AddScript({
      param($harness, $program, $arguments, $env2)
      . $harness
      Start-ConformanceProcess -FilePath $program -Arguments $arguments -ChildEnvironment $env2 -TimeoutSeconds 150
    }).AddArgument($harness).AddArgument((Get-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD')).AddArgument($Arguments).AddArgument($env2)
  [pscustomobject]@{ Ps = $ps; Async = $ps.BeginInvoke() }
}
function Wait-RtOperator($H) {
  $r = $null
  try { $r = @($H.Ps.EndInvoke($H.Async)) } catch { }
  $H.Ps.Dispose()
  if ($null -ne $r -and $r.Count -gt 0) { return $r[$r.Count - 1] }
  $null
}
# The `aws` stand-in of X8: the read of the host's disks answers none (step 4a); describe-stacks answers
# CREATE_COMPLETE once and then DELETE_IN_PROGRESS, until the file hold-release.flag is beside it, and then "does
# not exist". Its calls are logged as the shared stand-in's.
$script:RtHoldScript = @'
$dir = $PSScriptRoot
$a = @($args | ForEach-Object { [string]$_ })
$entry = [ordered]@{ t = [string][DateTime]::UtcNow.Ticks; a = $a }
$hf = Join-Path $env:USERPROFILE '.agentspace\hosts.json'
$entry.hosts = if (Test-Path -LiteralPath $hf -PathType Leaf) { [IO.File]::ReadAllText($hf) } else { $null }
[IO.File]::AppendAllText((Join-Path $dir 'aws-args.log'), ((ConvertTo-Json -Compress -Depth 6 -InputObject $entry) + "`n"))
if (($a[0] + ' ' + $a[1]) -eq 'ec2 describe-snapshots') {
  [Console]::Out.Write('{"Snapshots":[]}')
  [Console]::Out.Flush()
}
if (($a[0] + ' ' + $a[1]) -eq 'ec2 describe-volumes') {
  [Console]::Out.Write('{"Volumes":[]}')
  [Console]::Out.Flush()
}
if (($a[0] + ' ' + $a[1]) -eq 'cloudformation describe-stacks') {
  $stack = $a[$a.Count - 1]
  $cf = Join-Path $dir 'hold-describes.txt'
  $n = 0
  if (Test-Path -LiteralPath $cf) { $n = [int]([IO.File]::ReadAllText($cf).Trim()) }
  [IO.File]::WriteAllText($cf, [string]($n + 1))
  if ($n -gt 0 -and (Test-Path -LiteralPath (Join-Path $dir 'hold-release.flag'))) {
    [Console]::Error.Write("An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id $stack does not exist")
    [Console]::Error.Flush()
    exit 254
  }
  $status = if ($n -eq 0) { 'CREATE_COMPLETE' } else { 'DELETE_IN_PROGRESS' }
  [Console]::Out.Write((ConvertTo-Json -Compress -Depth 5 -InputObject ([ordered]@{ Stacks = @([ordered]@{ StackName = $stack; StackStatus = $status }) })))
  [Console]::Out.Flush()
}
exit 0
'@

Invoke-HostFile -FileName 'test-unmet-host-retire.ps1' -Body {
  param($fx)
  Initialize-RtKeys
  $rt = 'operator.md#retire'
  $hostMsg = { param([string]$A) "agentspace: -Host MUST be a project name of 1 to 32 letters, digits and '-' that starts and ends with a letter or digit, not '$A'." }
  $tab = [string][char]9
  $lf = [string][char]10
  $platforms = @('linux/arm64', 'linux/amd64', 'windows/amd64')

  if ('X1-X3' -like $Part) {
  # ============ X1: the command line ============
  $x = "${rt}: X1"
  $c4 = $script:RtMsgNeedHost
  $all2 = 'agentspace: -All applies to status, down and sync alone.'
  $deployOnly = 'agentspace: -InstanceType applies to deploy alone.'
  $lines = @(
    @('retire with no -Host', @('retire'), $c4),
    @('retire -Confirm x with no -Host: check 4 comes before check 7', @('retire', '-Confirm', 'x'), $c4),
    @('retire -Quiet with no -Host: -Quiet hides no failure', @('retire', '-Quiet'), $c4),
    @('retire -Platform linux/amd64 -Confirm x: check 4 comes before check 4a, which retire never reaches (the spec''s own example)', @('retire', '-Platform', 'linux/amd64', '-Confirm', 'x'), $c4),
    @('retire -Platform linux/amd64: check 4 comes before check 7', @('retire', '-Platform', 'linux/amd64'), $c4),
    @('retire -Host x with no -Confirm', @('retire', '-Host', 'x'), $script:RtMsgNeedConfirm),
    @('retire -Host x -Platform windows/amd64 with no -Confirm', @('retire', '-Host', 'x', '-Platform', 'windows/amd64'), $script:RtMsgNeedConfirm),
    @('retire -Host x -Quiet with no -Confirm: -Quiet hides no failure', @('retire', '-Host', 'x', '-Quiet'), $script:RtMsgNeedConfirm),
    @('retire -Host x -InstanceType m8a.large: check 5 comes before check 7 (the spec''s own example)', @('retire', '-Host', 'x', '-InstanceType', 'm8a.large'), $deployOnly),
    @('retire -Host x -All: check 2 comes before check 7', @('retire', '-Host', 'x', '-All'), $all2),
    @('retire -All -Confirm x: check 2 comes before check 4', @('retire', '-All', '-Confirm', 'x'), $all2),
    @('retire -Host x -Confirm x -All: -All is refused by host check 2', @('retire', '-Host', 'x', '-Confirm', 'x', '-All'), $all2),
    @('retire -Host x -Confirm x -Alias y: -Alias is refused by the first -Alias check', @('retire', '-Host', 'x', '-Confirm', 'x', '-Alias', 'y'), 'agentspace: -Alias applies to up alone.'),
    @('retire -Host x -Confirm x -InstanceType m8a.large: -InstanceType is refused by host check 5', @('retire', '-Host', 'x', '-Confirm', 'x', '-InstanceType', 'm8a.large'), $deployOnly),
    @('retire -Host x -Confirm x -GiB abc: -GiB is checked for its form', @('retire', '-Host', 'x', '-Confirm', 'x', '-GiB', 'abc'), "agentspace: -GiB MUST be a whole number, not 'abc'."),
    @('retire -Host bad! -Confirm x: -Host''s form is checked first', @('retire', '-Host', 'bad!', '-Confirm', 'x'), (& $hostMsg 'bad!')),
    @('status -Platform linux/amd64 -Confirm x: check 4a comes before check 6', @('status', '-Platform', 'linux/amd64', '-Confirm', 'x'), 'agentspace: -Platform needs -Host <project>.'),
    @('status -Host x -InstanceType m9g.xlarge -Confirm x: check 5 comes before check 6', @('status', '-Host', 'x', '-InstanceType', 'm9g.xlarge', '-Confirm', 'x'), $deployOnly),
    @('-Confirm with no value', @('retire', '-Host', 'x', '-Confirm'), 'agentspace: -Confirm needs a value.'),
    @('-cOnFiRm with no value is named as the spec spells it', @('retire', '-Host', 'x', '-cOnFiRm'), 'agentspace: -Confirm needs a value.'),
    @('-Confirm given twice', @('retire', '-Host', 'x', '-Confirm', 'x', '-confirm', 'x'), 'agentspace: -Confirm is given more than once.'),
    @('-Confirm given twice is found before a missing value', @('retire', '-Host', 'x', '-Confirm', 'a', '-Confirm'), 'agentspace: -Confirm is given more than once.'),
    @('-Confirm -x: a value that looks like a parameter is a value', @('retire', '-Host', 'x', '-Confirm', '-x'), (Get-RtMsgConfirm '-x' 'x')),
    @('-Confirm -Quiet: the switch is taken as the value', @('retire', '-Host', 'x', '-Confirm', '-Quiet'), (Get-RtMsgConfirm '-Quiet' 'x')),
    @('-Confirm -Host x: -Host is the value, and x an unexpected argument', @('retire', '-Confirm', '-Host', 'x'), "agentspace: Unexpected argument 'x'.")
  )
  foreach ($cmd in 'deploy', 'up', 'sync', 'bootstrap', 'provision', 'ca', 'down', 'status', 'grow', 'guard') {
    $line = if ($cmd -ceq 'provision') { @($cmd, '-Host', 'x', '-Confirm', 'x') } else { @($cmd, '-Confirm', 'x') }
    $lines += , @("$cmd -Confirm x is refused by check 6, which only retire passes", $line, 'agentspace: -Confirm applies to retire, disk and aws-roles alone.')
  }
  $lines += , @('-Confirm before the command: -Confirm x status', @('-Confirm', 'x', 'status'), 'agentspace: -Confirm applies to retire, disk and aws-roles alone.')
  $lines += , @('no command: the command-list message names retire last', @(), "agentspace: No command given. $($script:RtCommands)")
  $lines += , @('an unknown command: the command-list message names retire last', @('bogus'), "agentspace: Unknown command 'bogus'. $($script:RtCommands)")
  $lines += , @('ret is an unknown command, never an abbreviation of retire', @('ret'), "agentspace: Unknown command 'ret'. $($script:RtCommands)")
  foreach ($l in $lines) { Test-RtLine "${x}: $($l[0])" ([string[]]$l[1]) -Stderr $l[2] }
  # Accepted: the line goes on, to a host with no record, which is nothing to retire (exit 0).
  $nothing = Get-RtMsgNoRecord 'x'
  foreach ($l in @(
      @('-GiB 0 has no check of its own for retire: only its form is checked', @('retire', '-Host', 'x', '-Confirm', 'x', '-GiB', '0')),
      @('-GiB -3 is a whole number, and its value is ignored', @('retire', '-Host', 'x', '-Confirm', 'x', '-GiB', '-3')),
      @('the command in capitals and the parameter names in other cases', @('RETIRE', '-hOsT', 'x', '-CONFIRM', 'x')),
      @('the parameters before the command', @('-Host', 'x', '-Confirm', 'x', 'retire'))
    )) {
    Test-RtLine "${x}: $($l[0])" ([string[]]$l[1]) -Exit 0 -Stderr $nothing
  }
  Test-RtLine "${x}: -Quiet hides the line of a host with no record" @('retire', '-Host', 'x', '-Confirm', 'x', '-Quiet') -Exit 0
  # Help: retire's and the top level's, byte for byte, on stdout, and nothing else.
  foreach ($l in @(
      @('retire -h prints retire''s help byte for byte', @('retire', '-h'), $script:RtHelpRetire),
      @('retire --help prints retire''s help byte for byte', @('retire', '--help'), $script:RtHelpRetire),
      @('RETIRE -H prints retire''s help', @('RETIRE', '-H'), $script:RtHelpRetire),
      @('help hides every check: retire -Host bad! -Confirm x --help', @('retire', '-Host', 'bad!', '-Confirm', 'x', '--help'), $script:RtHelpRetire),
      @('where a value is expected, -h is help: retire -Confirm -h', @('retire', '-Confirm', '-h'), $script:RtHelpRetire),
      @('the top level''s help for -h names retire and -Confirm, byte for byte', @('-h'), $script:RtHelpTop),
      @('the top level''s help for --help, byte for byte', @('--help'), $script:RtHelpTop),
      @('a value never names a command: -Confirm retire -h prints the top level''s help', @('-Confirm', 'retire', '-h'), $script:RtHelpTop)
    )) {
    Test-RtLine "${x}: $($l[0])" ([string[]]$l[1]) -Exit 0 -Stdout (Get-RtHelp $l[2])
  }

  # ============ X2: swimcoach's host, which is no special case, and the confirmation, by the command line alone ============
  $x = "${rt}: X2"
  # D128: no host is refused by name. Swimcoach's line passes the command line, as any project's does, and the
  # registry decides: with no record of swimcoach there is nothing to retire, exit 0.
  $noSwimcoachRecord = { Set-HostsRecords @((New-HostRecord -Project 'bravo' -InstanceId $script:IdC)); $null }
  foreach ($l in @(
      @('-Host swimcoach -Confirm swimcoach', @('retire', '-Host', 'swimcoach', '-Confirm', 'swimcoach')),
      @('-Platform linux/arm64', @('retire', '-Host', 'swimcoach', '-Platform', 'linux/arm64', '-Confirm', 'swimcoach')),
      @('swimcoach named in other cases', @('retire', '-Host', 'SwimCoach', '-Platform', 'LINUX/ARM64', '-Confirm', 'swimcoach'))
    )) {
    Test-RtLine "${x}: $($l[0]) is not refused by its name: the registry decides, and with no record there is nothing to retire (plant R6-box-refusal)" ([string[]]$l[1]) -Exit 0 -Stderr (Get-RtMsgNoRecord 'swimcoach') -Seed $noSwimcoachRecord
  }
  Test-RtLine "${x}: swimcoach's -Confirm is checked as any project's is: -Confirm nope is refused by the confirmation check alone (plant R6-box-refusal)" @('retire', '-Host', 'swimcoach', '-Confirm', 'nope') -Stderr (Get-RtMsgConfirm 'nope' 'swimcoach')
  Test-RtLine "${x}: swimcoach's -Confirm is refused with SystemRoot unset too, since its check needs no system folder (plant R6-box-refusal)" @('retire', '-Host', 'swimcoach', '-Confirm', 'nope') -Stderr (Get-RtMsgConfirm 'nope' 'swimcoach') -Environment @{ SystemRoot = $null }
  Test-RtLine "${x}: swimcoach's host on linux/amd64 is not refused by name: it is looked up, has no record and has nothing to retire" @('retire', '-Host', 'swimcoach', '-Platform', 'linux/amd64', '-Confirm', 'swimcoach.linux-amd64') -Exit 0 -Stderr (Get-RtMsgNoRecord 'swimcoach.linux-amd64')
  foreach ($l in @(
      @('another case', @('retire', '-Host', 'Agentspace', '-Confirm', 'Agentspace'), 'Agentspace', 'agentspace'),
      @('all capitals', @('retire', '-Host', 'agentspace', '-Confirm', 'AGENTSPACE'), 'AGENTSPACE', 'agentspace'),
      @('a trailing space', @('retire', '-Host', 'agentspace', '-Confirm', 'agentspace '), 'agentspace ', 'agentspace'),
      @('a leading space', @('retire', '-Host', 'agentspace', '-Confirm', ' agentspace'), ' agentspace', 'agentspace'),
      @('another platform''s name', @('retire', '-Host', 'agentspace', '-Platform', 'linux/amd64', '-Confirm', 'agentspace'), 'agentspace', 'agentspace.linux-amd64'),
      @('the project alone for a windows/amd64 host', @('retire', '-Host', 'agentspace', '-Platform', 'windows/amd64', '-Confirm', 'agentspace'), 'agentspace', 'agentspace.windows-amd64'),
      @('the arm64 host''s name given for a windows/amd64 host', @('retire', '-Host', 'agentspace', '-Platform', 'windows/amd64', '-Confirm', 'agentspace.linux-arm64'), 'agentspace.linux-arm64', 'agentspace.windows-amd64'),
      @('the stack''s name', @('retire', '-Host', 'agentspace', '-Confirm', 'agentspace-host-agentspace'), 'agentspace-host-agentspace', 'agentspace'),
      @('an empty value', @('retire', '-Host', 'agentspace', '-Confirm', ''), '', 'agentspace'),
      @('a control character, written ? (a tab)', @('retire', '-Host', 'agentspace', '-Confirm', "agent${tab}space"), 'agent?space', 'agentspace'),
      @('a control character, written ? (a line feed, so the message stays one line)', @('retire', '-Host', 'agentspace', '-Confirm', "agentspace${lf}"), 'agentspace?', 'agentspace')
    )) {
    Test-RtLine "${x}: a -Confirm that is not the host's name, $($l[0]), is refused" ([string[]]$l[1]) -Stderr (Get-RtMsgConfirm $l[2] $l[3])
  }
  Test-RtLine "${x}: the confirmation is refused with SystemRoot unset too, since its check needs no system folder" @('retire', '-Host', 'agentspace', '-Confirm', 'Agentspace') -Stderr (Get-RtMsgConfirm 'Agentspace' 'agentspace') -Environment @{ SystemRoot = $null }
  foreach ($plat in 'linux/arm64', 'windows/amd64') {
    $pn = Get-PfHostName 'agentspace' $plat
    Test-RtLine "${x}: the right name for a $plat host is not refused as a confirmation: the host has no record here and nothing to retire" (Get-RtRetireArgs 'agentspace' $plat) -Exit 0 -Stderr (Get-RtMsgNoRecord $pn)
  }

  # ============ X3: the refusals before any AWS call ============
  $x = "${rt}: X3"
  $leasesPath = Join-Path $fx.H.StateDir 'leases.json'
  foreach ($plat in 'linux/arm64', 'windows/amd64') {
    $platL = $plat
    $nm = Get-PfHostName 'agentspace' $platL
    $rargs = Get-RtRetireArgs 'agentspace' $platL
    foreach ($state in 'pending', 'ready') {
      $stL = $state
      Test-RtLine "${x}: a live $stL lease of the project on $platL refuses the retire of its host, with no call and no change" $rargs -Stderr (Get-RtMsgLive 'agentspace' $platL $nm) -Seed {
        $one = if ($stL -ceq 'ready') { New-PfLease -Project 'agentspace' -Platform $platL -State ready -Expires (Get-PfAhead 30) } else { New-PfLease -Project 'agentspace' -Platform $platL -State pending }
        Initialize-RtWorld -Platform $platL -Leases @($one) }
    }
  }
  # A held lock is waited for 60 seconds: said once, then today's refusal, with no call and no change.
  $winName = Get-PfHostName 'agentspace' 'windows/amd64'
  Test-RtLine "${x}: a provision.lock held by another program is waited for 60 seconds, said once, then refuses the retire of the windows/amd64 host, with no call and no change (plants rk4-no-wait, rk5-silent-wait, rk6-wait-5s)" (Get-RtRetireArgs 'agentspace' 'windows/amd64') `
    -Stderr (Join-Lines @((Get-RtMsgWaitingLock $winName), (Get-RtMsgBusy $winName))) -Check { param($c) Get-RtWaitProblems $c } -Seed {
    $w = Initialize-RtWorld -Platform 'windows/amd64'; Hold-ProvisionLock $w.Name; $w }
  Test-RtLine "${x}: a provision.lock held is met before the leases are read: with a live lease too, the linux/arm64 host waits 60 seconds and gives the lock's message (plants rk4-no-wait, rk5-silent-wait, rk6-wait-5s)" @('retire', '-Host', 'agentspace', '-Confirm', 'agentspace') `
    -Stderr (Join-Lines @((Get-RtMsgWaitingLock 'agentspace'), (Get-RtMsgBusy 'agentspace'))) -Check { param($c) Get-RtWaitProblems $c } -Seed {
    $w = Initialize-RtWorld -Leases @((New-PfLease -Project 'agentspace' -State pending)); Hold-ProvisionLock $w.Name; $w }
  Test-RtLine "${x}: a lease state file that is missing is not no leases: it refuses with the guard's message, the file does not exist, with no call and no change" @('retire', '-Host', 'agentspace', '-Confirm', 'agentspace') `
    -StderrPattern '\Aagentspace: The lease state file \{LEASES\} cannot be read: the file does not exist\.\n\z' -Paths @{ '{LEASES}' = $leasesPath } -Seed { Initialize-RtWorld -NoLeaseFile }
  foreach ($l in @(
      @('not JSON', '{"version":0,"leases":['),
      @('of version 1', '{"version":1,"leases":[]}' + "`n"),
      @('empty', '')
    )) {
    $text = $l[1]
    Test-RtLine "${x}: a lease state file that is $($l[0]) refuses the retire with the guard's message, with no call and no change" @('retire', '-Host', 'agentspace', '-Confirm', 'agentspace') `
      -StderrPattern '\Aagentspace: The lease state file \{LEASES\} cannot be read: [^\n]+\.\n\z' -Paths @{ '{LEASES}' = $leasesPath } -Seed {
      $w = Initialize-RtWorld -NoLeaseFile; Write-RtText $leasesPath $text; $w }
  }
  # Not refused: each runs on to its end against a stack that does not exist, and leaves the lease state file as it was.
  $stackA = 'agentspace-host-agentspace'
  foreach ($l in @(
      @('a live ready lease of the project on another platform', @((New-PfLease -Project 'agentspace' -Platform 'windows/amd64' -State ready -Expires (Get-PfAhead 30)))),
      @('a live pending lease of the project on another platform', @((New-PfLease -Project 'agentspace' -Platform 'linux/amd64' -State pending))),
      @('a live lease of another project on the platform', @((New-PfLease -Project 'bravo' -State pending), (New-PfLease -Project 'bravo' -State ready -Expires (Get-PfAhead 30)))),
      @('a released lease of the project on the platform that would not have expired', @((New-PfLease -Project 'agentspace' -State released -Expires (Get-PfAhead 30) -Released (Get-PfAgo 5)))),
      @('a ready lease of the project on the platform whose time has passed', @((New-PfLease -Project 'agentspace' -State ready -Expires (Get-PfAgo 5)))),
      @('an unsatisfiable lease of the project on the platform', @((New-PfLease -Project 'agentspace' -State unsatisfiable)))
    )) {
    $recs = [string[]]$l[1]
    Test-RtLine "${x}: $($l[0]) does not refuse the retire: it reads the host's disks, finds no stack and retires the host, and the lease state file is as it was" @('retire', '-Host', 'agentspace', '-Confirm', 'agentspace') -Exit 0 -AnyChange `
      -Seed { $w = Initialize-RtWorld -Leases $recs; Set-RtStack $w.Stack (New-Step '' (Get-RtDoesNotExist $w.Stack) 254); $w } `
      -Stderr (Join-Lines @((Get-RtMsgGone $stackA), (Get-RtMsgRetired 'agentspace' $stackA))) -Calls (@(Get-RtCallDisks 'agentspace' 'linux/arm64') + @(Get-CallStack $stackA) + @(Get-RtCallBoot 'agentspace')) -Check {
      param($c)
      $leasesRel = '.agentspace\state\leases.json'
      if ($c.Before[$leasesRel] -cne (Get-RtMap)[$leasesRel]) { 'The lease state file was changed' }
      if (Test-Path -LiteralPath $c.W.AliasPath) { 'The host was not retired: its alias is still there' } }
  }
  }

  if ('X4-X8' -like $Part) {
  # ============ X4: a whole retire ============
  $x = "${rt}: X4"
  foreach ($plat in $platforms) {
    $platL = $plat
    $nm = Get-PfHostName 'agentspace' $platL
    $stackN = Get-PfStack 'agentspace' $platL
    $want = Join-Lines (@((Get-RtMsgDeleting $stackN), (Get-RtMsgDeleted $stackN), (Get-RtMsgRetired $nm $stackN)) + @(Get-RtMsgDevice 'agentspace' $platL))
    $wantCalls = @(Get-RtCallDisks 'agentspace' $platL) + @((Get-CallStack $stackN), (Get-RtCallDelete $stackN), (Get-CallStack $stackN)) + @(Get-RtCallBoot $nm)
    Test-RtOutcomes -Prefix "${x}: a $platL host" -Arguments (Get-RtRetireArgs 'agentspace' $platL) -Seed {
      $w = Initialize-RtWorld -Platform $platL
      Set-RtStack $w.Stack @((New-RtStep $w.Stack 'CREATE_COMPLETE'), (New-Step '' (Get-RtDoesNotExist $w.Stack) 254)); $w } -Outcomes ([ordered]@{
        "exits 0 with the progress lines in order and the closing Retired line on stderr, and nothing on stdout; the two lines about its Tailscale device come last for a Windows host, and are not there for a Linux one $(Get-RtDeviceTag $platL)" = { param($c) Get-RtRunProblems $c.Run 0 '' $want }
        'reads data disks, deletes only the host''s own stack, then reads its boot volumes and snapshots, and starts no ssh or scp' = { param($c) Get-RtCallProblems $wantCalls }
        'has removed the record''s instance_type, and changed nothing else in the registry, when it makes its first call about the stack (pin P16) (plant rr14-retire-keeps-type)' = { param($c)
          $first = @(Get-RtCallDisks 'agentspace' $platL).Count
          $t = Get-RtHostsAtCall @(Get-AwsCalls) $first
          if ($null -eq $t) { 'No call was made, so there is no registry to read' } elseif ($t -cne $c.W.HostsFirst) { 'At its first call about the stack, hosts.json is not the registry with the record''s instance_type removed and nothing else changed' }
          if ($first -eq 1 -and (Get-RtHostsAtCall @(Get-AwsCalls) 0) -cne $c.W.HostsBefore) { 'At the read of the disks, the registry was already changed' } }
        'holds the host''s provision.lock at each of its calls' = { param($c)
          $calls = @(Get-AwsCalls)
          if ($calls.Count -eq 0) { 'No call was made' } else { foreach ($k in $calls) { if (@($k.plHeld) -cnotcontains $nm) { 'A call was made without the host''s provision.lock held'; break } } } }
        'removes the host''s operator alias and its temporary file' = { param($c)
          if ($c.Run.ExitCode -ne 0) { return 'The run failed' }
          if (Test-Path -LiteralPath $c.W.AliasPath) { 'The alias is still there' }
          if (Test-Path -LiteralPath $c.W.AliasTmp) { 'The alias''s temporary file is still there' } }
        'leaves known_hosts byte for byte as it was but the first byte of the host''s hashed line and plain line, now ''#'', and no known_hosts.old (plants rk1-r-again, rk2-next-line, rk3-first-only)' = { param($c)
          if ($c.Run.ExitCode -ne 0) { return 'The run failed' }
          if (-not (Test-SameBytes (Get-FileBytesOrNull $c.W.KnownHosts) (Get-RtUtf8 $c.W.MarkedText))) { 'known_hosts is not the seeded file with the host''s two lines marked' }
          if (Test-Path -LiteralPath $c.W.KnownHostsOld) { 'known_hosts.old is still there' } }
        'removes the host''s folder, its key, certificate, log, stamp, run-refused note, temporary files and lock (plant rc36-retire-keeps-note)' = { param($c)
          if ($c.Run.ExitCode -ne 0) { return 'The run failed' }
          if (Test-Path -LiteralPath $c.W.Dir) { 'The host''s folder is still there' } }
        'removes the host''s record from the registry, and every other record is as it was, in the same order' = { param($c)
          if (-not (Test-SameBytes (Get-FileBytesOrNull $script:Fx.HostsFile) (Get-RtUtf8 $c.W.HostsAfter))) { 'hosts.json is not the registry without the host''s record, every other record as it was' } }
      })
  }
  # A record with no folder is retired the same way: its folder is made for the lock, and gone at the end (pin P14).
  foreach ($plat in 'linux/arm64', 'windows/amd64') {
    $platL = $plat
    $nm = Get-PfHostName 'agentspace' $platL
    $stackN = Get-PfStack 'agentspace' $platL
    $want = Join-Lines (@((Get-RtMsgDeleting $stackN), (Get-RtMsgDeleted $stackN), (Get-RtMsgRetired $nm $stackN)) + @(Get-RtMsgDevice 'agentspace' $platL))
    Test-RtOutcomes -Prefix "${x}: a $platL host whose record has no folder" -Arguments (Get-RtRetireArgs 'agentspace' $platL) -Seed {
      $w = Initialize-RtWorld -Platform $platL -Folder none
      Set-RtStack $w.Stack @((New-RtStep $w.Stack 'CREATE_COMPLETE'), (New-Step '' (Get-RtDoesNotExist $w.Stack) 254)); $w } -Outcomes ([ordered]@{
        "exits 0 with the same lines on stderr and nothing on stdout $(Get-RtDeviceTag $platL)" = { param($c) Get-RtRunProblems $c.Run 0 '' $want }
        'holds a provision.lock it made in the host''s folder at each of its calls' = { param($c)
          $calls = @(Get-AwsCalls)
          if ($calls.Count -eq 0) { 'No call was made' } else { foreach ($k in $calls) { if (@($k.plHeld) -cnotcontains $nm) { 'A call was made without the host''s provision.lock held'; break } } } }
        'leaves no folder and no lock file, and has removed the alias and the record' = { param($c) Get-RtGoneProblems $c }
      })
  }
  foreach ($plat in 'linux/arm64', 'windows/amd64') {
    $platL = $plat
    Test-RtOutcomes -Prefix "${x}: a $platL host with -Quiet" -Arguments (Get-RtRetireArgs 'agentspace' $platL -Quiet) -Seed {
      $w = Initialize-RtWorld -Platform $platL
      Set-RtStack $w.Stack @((New-RtStep $w.Stack 'CREATE_COMPLETE'), (New-Step '' (Get-RtDoesNotExist $w.Stack) 254)); $w } -Outcomes ([ordered]@{
        'prints nothing at all on stderr or stdout, and exits 0 (pin P20)' = { param($c) Get-RtRunProblems $c.Run 0 '' '' }
        'still retires the host: its files and its record are gone, and its lines of known_hosts are marked (plants rk1-r-again, rk2-next-line, rk3-first-only)' = { param($c)
          Get-RtGoneProblems $c
          if (-not (Test-SameBytes (Get-FileBytesOrNull $c.W.KnownHosts) (Get-RtUtf8 $c.W.MarkedText))) { 'known_hosts is not the seeded file with the host''s two lines marked' } }
      })
  }

  # ============ X5: the stack's states ============
  $x = "${rt}: X5"
  $gone = @('Stack ''{S}'' does not exist; removing the host''s record and laptop files.', 'Retired ''{N}'': its stack ''{S}'', its record and its laptop files are gone.')
  $viaDelete = @('Deleting stack ''{S}'' in us-east-2, and with it the host''s instance and its disk...', 'Stack ''{S}'' is deleted.', 'Retired ''{N}'': its stack ''{S}'', its record and its laptop files are gone.')
  $deleting = 'Deleting stack ''{S}'' in us-east-2, and with it the host''s instance and its disk...'
  Test-RtStackCase -Name "${x}: a stack that does not exist at the first call gets no delete, and goes on to the files" -Describe @('DNE') -ExitWanted 0 -Lines $gone -CallCodes @('D') -Leaves gone
  Test-RtStackCase -Name "${x}: a stack in DELETE_COMPLETE gets no delete, and goes on to the files" -Describe @('S:DELETE_COMPLETE') -ExitWanted 0 -Lines $gone -CallCodes @('D') -Leaves gone
  foreach ($st in 'DELETE_IN_PROGRESS') {
    Test-RtStackCase -Name "${x}: a stack in $st gets no delete, and the wait" -Describe @("S:$st", 'DNE') -ExitWanted 0 -CallCodes @('D', 'D') -Leaves gone `
      -Lines @('Stack ''{S}'' is already being deleted; waiting for it...', 'Stack ''{S}'' is deleted.', 'Retired ''{N}'': its stack ''{S}'', its record and its laptop files are gone.')
    Test-RtStackCase -Name "${x}: a wait that reads DELETE_COMPLETE ends as one that reads no stack" -Describe @("S:$st", 'S:DELETE_COMPLETE') -ExitWanted 0 -CallCodes @('D', 'D') -Leaves gone `
      -Lines @('Stack ''{S}'' is already being deleted; waiting for it...', 'Stack ''{S}'' is deleted.', 'Retired ''{N}'': its stack ''{S}'', its record and its laptop files are gone.')
  }
  Test-RtStackCase -Name "${x}: a wait that reads DELETE_IN_PROGRESS checks again after its pause, and the delete is asked once" -Describe @('S:CREATE_COMPLETE', 'S:DELETE_IN_PROGRESS', 'DNE') -ExitWanted 0 -Lines $viaDelete -CallCodes @('D', 'X', 'D', 'D') -Leaves gone
  foreach ($st in 'DELETE_FAILED', 'ROLLBACK_COMPLETE', 'REVIEW_IN_PROGRESS', 'CREATE_FAILED', 'UPDATE_ROLLBACK_FAILED', 'UPDATE_COMPLETE') {
    Test-RtStackCase -Name "${x}: a stack in $st is deleted" -Describe @("S:$st", 'DNE') -ExitWanted 0 -Lines $viaDelete -CallCodes @('D', 'X', 'D') -Leaves gone
  }
  foreach ($st in 'UPDATE_IN_PROGRESS', 'CREATE_IN_PROGRESS', 'ROLLBACK_IN_PROGRESS', 'UPDATE_COMPLETE_CLEANUP_IN_PROGRESS') {
    Test-RtStackCase -Name "${x}: a stack in $st fails with deploy's message, no delete, every file and the record kept" -Describe @("S:$st") -ExitWanted 1 -CallCodes @('D') -Leaves kept `
      -Lines @("agentspace: Stack '{S}' is ${st}; try again once that operation has finished.")
  }
  foreach ($plat in $platforms) {
    Test-RtStackCase -Name "${x}: a wait that reads DELETE_FAILED fails naming the stack and the command to run again, on $plat" -Platform $plat -Describe @('S:CREATE_COMPLETE', 'S:DELETE_FAILED') -ExitWanted 1 -CallCodes @('D', 'X', 'D') -Leaves kept `
      -Lines @($deleting, "agentspace: Stack '{S}' is DELETE_FAILED; the host's record and laptop files are kept. Read its events, fix the cause, then run '{R}' again.")
  }
  Test-RtStackCase -Name "${x}: a wait that reads UPDATE_COMPLETE fails with its message, the record and the files kept" -Describe @('S:CREATE_COMPLETE', 'S:UPDATE_COMPLETE') -ExitWanted 1 -CallCodes @('D', 'X', 'D') -Leaves kept `
    -Lines @($deleting, "agentspace: Stack '{S}' is UPDATE_COMPLETE, not being deleted; the host's record and laptop files are kept. Look at its events.")
  Test-RtStackCase -Name "${x}: a wait that reads ROLLBACK_IN_PROGRESS fails with the same message, the record and the files kept" -Describe @('S:CREATE_COMPLETE', 'S:ROLLBACK_IN_PROGRESS') -ExitWanted 1 -CallCodes @('D', 'X', 'D') -Leaves kept `
    -Lines @($deleting, "agentspace: Stack '{S}' is ROLLBACK_IN_PROGRESS, not being deleted; the host's record and laptop files are kept. Look at its events.")
  foreach ($case in @(@('has no StackStatus', 'NOSTATUS'), @('has a StackStatus that is not a string', 'NOSTRING'), @('has no Stacks[0]', 'NOSTACKS'))) {
    $code = $case[1]
    Test-RtStackCase -Name "${x}: an answer that $($case[0]) at the first call fails with its message, nothing deleted, the files and the record kept" -Describe @($code) -ExitWanted 1 -CallCodes @('D') -Leaves kept `
      -Lines @('agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].StackStatus.')
  }
  Test-RtStackCase -Name "${x}: an answer with no StackStatus in the wait fails with the same message, the files and the record kept" -Describe @('S:CREATE_COMPLETE', 'NOSTATUS') -ExitWanted 1 -CallCodes @('D', 'X', 'D') -Leaves kept `
    -Lines @($deleting, 'agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].StackStatus.')
  Test-RtStackCase -Name "${x}: the sign-in text at the first call, describe-stacks, gives #0034's message and removes nothing more" -Describe @('SIGNIN') -ExitWanted 1 -CallCodes @('D') -Leaves kept -Lines @($script:RtSignIn)
  Test-RtStackCase -Name "${x}: the sign-in text at the second call, delete-stack, gives #0034's message and removes nothing more" -Describe @('S:CREATE_COMPLETE') -Delete 'SIGNIN' -ExitWanted 1 -CallCodes @('D', 'X') -Leaves kept -Lines @($deleting, $script:RtSignIn)
  Test-RtStackCase -Name "${x}: the sign-in text at the third call, the wait's describe-stacks, gives #0034's message and removes nothing more" -Describe @('S:CREATE_COMPLETE', 'SIGNIN') -ExitWanted 1 -CallCodes @('D', 'X', 'D') -Leaves kept -Lines @($deleting, $script:RtSignIn)
  Test-RtStackCase -Name "${x}: another failure of the first call fails under AWS failures with the CLI's own text, and removes nothing more" -Describe @('ACCESS') -ExitWanted 1 -CallCodes @('D') -Leaves kept -Lines @('agentspace: An error occurred (AccessDenied) when calling the DescribeStacks operation: User is not authorized')
  Test-RtStackCase -Name "${x}: another failure of delete-stack fails under AWS failures with the CLI's own text, and removes nothing more" -Describe @('S:CREATE_COMPLETE') -Delete 'ACCESS' -ExitWanted 1 -CallCodes @('D', 'X') -Leaves kept `
    -Lines @($deleting, 'agentspace: An error occurred (AccessDenied) when calling the DeleteStack operation: User is not authorized')

  # ============ X6: what is left, and the reruns ============
  $x = "${rt}: X6"
  foreach ($plat in 'linux/arm64', 'windows/amd64') {
    $platL = $plat
    $nm = Get-PfHostName 'agentspace' $platL
    $stackN = Get-PfStack 'agentspace' $platL
    $dirL = (Get-PfFiles 'agentspace' $platL).Dir
    $personal = "a person's file`n"
    $seedPerson = {
      $w = Initialize-RtWorld -Platform $platL
      Write-RtText (Join-Path $w.Dir 'notes.txt') $personal
      Set-RtStack $w.Stack @((New-RtStep $w.Stack 'CREATE_COMPLETE'), (New-Step '' (Get-RtDoesNotExist $w.Stack) 254)); $w }
    $wantLeft = Join-Lines (@((Get-RtMsgDeleting $stackN), (Get-RtMsgDeleted $stackN), "Left {FOLDER}: it holds files that are not agentspace's.", (Get-RtMsgRetired $nm $stackN)) + @(Get-RtMsgDevice 'agentspace' $platL))
    Test-RtOutcomes -Prefix "${x}: a person's file in a $platL host's folder" -Arguments (Get-RtRetireArgs 'agentspace' $platL) -Seed $seedPerson -Outcomes ([ordered]@{
        "is left, with the folder, and a Left line before the closing line, and the run exits 0 $(Get-RtDeviceTag $platL)" = { param($c) Get-RtRunProblems $c.Run 0 '' $wantLeft @{ '{FOLDER}' = $dirL } }
        'leaves that file byte for byte and nothing else in the folder, the lock file included, and the record is gone' = { param($c)
          $left = @(Get-ChildItem -LiteralPath $c.W.Dir -Force -Name -ErrorAction SilentlyContinue)
          if ($left.Count -ne 1 -or $left[0] -cne 'notes.txt') { 'The folder does not hold the person''s file alone' }
          if (-not (Test-SameBytes (Get-FileBytesOrNull (Join-Path $c.W.Dir 'notes.txt')) (Get-RtUtf8 $personal))) { 'The person''s file was changed' }
          if (-not (Test-SameBytes (Get-FileBytesOrNull $script:Fx.HostsFile) (Get-RtUtf8 $c.W.HostsAfter))) { 'The record is not gone' } }
      })
    Test-RtOutcomes -Prefix "${x}: a person's file in a $platL host's folder, with -Quiet" -Arguments (Get-RtRetireArgs 'agentspace' $platL -Quiet) -Seed $seedPerson -Outcomes ([ordered]@{
        'prints no Left line, and nothing else, and exits 0' = { param($c) Get-RtRunProblems $c.Run 0 '' '' }
        'still leaves the folder with the person''s file alone, and removes the record' = { param($c)
          $left = @(Get-ChildItem -LiteralPath $c.W.Dir -Force -Name -ErrorAction SilentlyContinue)
          if ($left.Count -ne 1 -or $left[0] -cne 'notes.txt') { 'The folder does not hold the person''s file alone' }
          if (-not (Test-SameBytes (Get-FileBytesOrNull $script:Fx.HostsFile) (Get-RtUtf8 $c.W.HostsAfter))) { 'The record is not gone' } }
      })
  }
  # A file at the alias's path that is not this host's alias is left, as it is, with a Left line.
  $aliasKinds = @(
    @('whose first line is the owner mark of the same project''s host on another platform', "# agentspace host agentspace.windows-amd64; a person's`nHost mine`n"),
    @('whose first line is a lease''s owner mark', "# agentspace lease 0b1c2d3e-0000-4000-8000-000000000001; a lease's`nHost mine`n"),
    @('with no owner mark', "Host mine`n  User me`n"),
    @('that is a folder, never followed', '')
  )
  foreach ($kind in $aliasKinds) {
    $content = $kind[1]
    $isFolder = ($kind[1] -ceq '')
    $stackA = 'agentspace-host-agentspace'
    $aliasPathL = (Get-PfFiles 'agentspace' 'linux/arm64').Alias
    $seedAlias = {
      $w = Initialize-RtWorld -NoAlias
      if ($isFolder) { Write-RtText (Join-Path $w.AliasPath 'inside.txt') "inside`n" } else { Write-RtText $w.AliasPath $content }
      Write-RtText $w.AliasTmp (Get-RtAliasText 'agentspace')
      Set-RtStack $w.Stack @((New-RtStep $w.Stack 'CREATE_COMPLETE'), (New-Step '' (Get-RtDoesNotExist $w.Stack) 254)); $w }
    $wantAlias = Join-Lines @((Get-RtMsgDeleting $stackA), (Get-RtMsgDeleted $stackA), "Left {ALIAS}: it is not agentspace's alias for 'agentspace'.", (Get-RtMsgRetired 'agentspace' $stackA))
    $stillThere = {
      param($c)
      if ($isFolder) {
        if (-not (Test-SameBytes (Get-FileBytesOrNull (Join-Path $c.W.AliasPath 'inside.txt')) (Get-RtUtf8 "inside`n"))) { 'The folder at the alias''s path, or its file, was changed' }
      } elseif (-not (Test-SameBytes (Get-FileBytesOrNull $c.W.AliasPath) (Get-RtUtf8 $content))) { 'The file at the alias''s path was changed or removed' }
      if (Test-Path -LiteralPath $c.W.AliasTmp) { 'The alias''s temporary file is still there' }
      Get-RtGoneProblems $c }
    Test-RtOutcomes -Prefix "${x}: a file at the alias's path $($kind[0])" -Arguments (Get-RtRetireArgs 'agentspace' 'linux/arm64') -Seed $seedAlias -Outcomes ([ordered]@{
        'is left with a Left line before the closing line, and the run exits 0' = { param($c) Get-RtRunProblems $c.Run 0 '' $wantAlias @{ '{ALIAS}' = $aliasPathL } }
        'is left as it is, and the host''s other files, its temporary alias file, its folder and its record are gone' = { param($c) & $stillThere $c }
      })
  }
  Test-RtOutcomes -Prefix "${x}: a file at the alias's path that is not the host's, with -Quiet" -Arguments (Get-RtRetireArgs 'agentspace' 'linux/arm64' -Quiet) -Seed {
    $w = Initialize-RtWorld -NoAlias; Write-RtText $w.AliasPath "Host mine`n"
    Set-RtStack $w.Stack @((New-RtStep $w.Stack 'CREATE_COMPLETE'), (New-Step '' (Get-RtDoesNotExist $w.Stack) 254)); $w } -Outcomes ([ordered]@{
      'prints no Left line, and nothing else, and exits 0, and the file is left' = { param($c)
        Get-RtRunProblems $c.Run 0 '' ''
        if (-not (Test-SameBytes (Get-FileBytesOrNull $c.W.AliasPath) (Get-RtUtf8 "Host mine`n"))) { 'The file at the alias''s path was changed or removed' } }
    })
  # known_hosts: missing, and holding no line of the host.
  $stackA = 'agentspace-host-agentspace'
  $wholeLines = Join-Lines @((Get-RtMsgDeleting $stackA), (Get-RtMsgDeleted $stackA), (Get-RtMsgRetired 'agentspace' $stackA))
  Test-RtOutcomes -Prefix "${x}: a known_hosts that is missing" -Arguments (Get-RtRetireArgs 'agentspace' 'linux/arm64') -Seed {
    $w = Initialize-RtWorld -KnownHosts missing
    Set-RtStack $w.Stack @((New-RtStep $w.Stack 'CREATE_COMPLETE'), (New-Step '' (Get-RtDoesNotExist $w.Stack) 254)); $w } -Outcomes ([ordered]@{
      'holds nothing to remove: the run exits 0 as a whole retire does' = { param($c) Get-RtRunProblems $c.Run 0 '' $wholeLines }
      'stays missing, with no known_hosts.old made, and the host is retired' = { param($c)
        if (Test-Path -LiteralPath $c.W.KnownHosts) { 'known_hosts was made' }
        if (Test-Path -LiteralPath $c.W.KnownHostsOld) { 'known_hosts.old was made' }
        Get-RtGoneProblems $c }
    })
  Test-RtOutcomes -Prefix "${x}: a known_hosts that holds no line of the host, with a known_hosts.old beside it" -Arguments (Get-RtRetireArgs 'agentspace' 'linux/arm64') -Seed {
    $w = Initialize-RtWorld -KnownHosts others
    Write-RtText $w.KnownHostsOld "an old file a killed run left`n"
    Set-RtStack $w.Stack @((New-RtStep $w.Stack 'CREATE_COMPLETE'), (New-Step '' (Get-RtDoesNotExist $w.Stack) 254)); $w } -Outcomes ([ordered]@{
      'the run exits 0 as a whole retire does' = { param($c) Get-RtRunProblems $c.Run 0 '' $wholeLines }
      'leaves known_hosts byte for byte as it was, removes the known_hosts.old, and retires the host (plant rk7-old-left)' = { param($c)
        if (-not (Test-SameBytes (Get-FileBytesOrNull $c.W.KnownHosts) (Get-RtUtf8 $c.W.OthersText))) { 'known_hosts was changed' }
        if (Test-Path -LiteralPath $c.W.KnownHostsOld) { 'known_hosts.old is still there' }
        Get-RtGoneProblems $c }
    })
  # A file that cannot be removed fails with its path and keeps the record, and a rerun finishes.
  $first = $null; $second = $null; $why = $null
  try {
    $first = Invoke-RtRun -Arguments (Get-RtRetireArgs 'agentspace' 'linux/arm64') -Seed {
      $w = Initialize-RtWorld
      Set-RtStack $w.Stack @((New-RtStep $w.Stack 'CREATE_COMPLETE'), (New-Step '' (Get-RtDoesNotExist $w.Stack) 254))
      $script:RtHeld = [IO.FileStream]::new((Assert-ConformancePath -ConformanceHome $fx.H -Path $w.Pf.Log), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
      $w }
    $firstLogLeft = Test-Path -LiteralPath (Get-PfFiles 'agentspace' 'linux/arm64').Log
    $firstHostsOk = Test-SameBytes (Get-FileBytesOrNull $script:Fx.HostsFile) (Get-RtUtf8 $first.W.HostsFirst)
    $script:RtHeld.Dispose(); $script:RtHeld = $null
    Clear-StandinLogs
    Set-RtStack $stackA (New-Step '' (Get-RtDoesNotExist $stackA) 254)
    $second = Invoke-HostRun -Arguments (Get-RtRetireArgs 'agentspace' 'linux/arm64')
    $secondCalls = @(Get-AwsCalls)
  } catch { $why = $_.Exception.Message } finally { if ($null -ne $script:RtHeld) { $script:RtHeld.Dispose(); $script:RtHeld = $null } }
  $logPath = (Get-PfFiles 'agentspace' 'linux/arm64').Log
  Invoke-PfCase "${x}: a file in the folder held open without delete sharing fails the retire with Cannot remove and its path, and the record is kept" {
    param($p)
    if ($null -eq $first) { throw "The run could not be made: $why" }
    foreach ($m in @(Get-RtRunProblems $first.Run 1 '' (Join-Lines @((Get-RtMsgDeleting $stackA), (Get-RtMsgDeleted $stackA), 'agentspace: Cannot remove {LOG}.')) @{ '{LOG}' = $logPath })) { $p.Add($m) }
    if (-not $firstLogLeft) { $p.Add('The file that was held is gone') }
    if (-not $firstHostsOk) { $p.Add('hosts.json is not the registry with the host''s instance_type removed and nothing else changed') }
  }
  Invoke-PfCase "${x}: a rerun with the file released finishes: it reads the disks, finds no stack, the files and the record go, and it exits 0" {
    param($p)
    if ($null -eq $second) { throw "The rerun could not be made: $why" }
    foreach ($m in @(Get-RtRunProblems $second 0 '' (Join-Lines @((Get-RtMsgGone $stackA), (Get-RtMsgRetired 'agentspace' $stackA))))) { $p.Add($m) }
    Add-CallProblem $p 'The rerun''s AWS CLI' $secondCalls (@(Get-RtCallDisks 'agentspace' 'linux/arm64') + @(Get-CallStack $stackA) + @(Get-RtCallBoot 'agentspace'))
    foreach ($m in @(Get-RtGoneProblems $first)) { $p.Add($m) }
  }
  # A host with no record has nothing to retire, and its laptop files that outlived its record are removed.
  $nr = 'agentspace'
  Test-RtLine "${x}: with no record and no file left: the line says there is nothing to retire, exit 0, no call and no write" (Get-RtRetireArgs 'agentspace' 'linux/arm64') -Exit 0 -Stderr (Get-RtMsgNoRecord $nr) -Seed {
    Initialize-RtWorld -NoRecord -Folder none -NoAlias -KnownHosts others }
  Test-RtLine "${x}: a windows/amd64 host with no record and no file left: the one line, and nothing about Tailscale, since there was no host to speak of (plant ts35-nothing-names-device)" (Get-RtRetireArgs 'agentspace' 'windows/amd64') -Exit 0 -Stderr (Get-RtMsgNoRecord (Get-PfHostName 'agentspace' 'windows/amd64')) -Seed {
    Initialize-RtWorld -Platform 'windows/amd64' -NoRecord -Folder none -NoAlias -KnownHosts others }
  Test-RtLine "${x}: with no record and no file left, -Quiet prints nothing" (Get-RtRetireArgs 'agentspace' 'linux/arm64' -Quiet) -Exit 0 -Seed {
    Initialize-RtWorld -NoRecord -Folder none -NoAlias -KnownHosts others }
  foreach ($plat in 'linux/arm64', 'windows/amd64') {
    $platL = $plat
    $nm = Get-PfHostName 'agentspace' $platL
    Test-RtOutcomes -Prefix "${x}: a $platL host with no record, an alias, a key and a line of the host in known_hosts left" -Arguments (Get-RtRetireArgs 'agentspace' $platL) -Seed {
      Initialize-RtWorld -Platform $platL -NoRecord -Folder keyonly } -Outcomes ([ordered]@{
        "prints that it removed the laptop files it left, and for a Windows host the two lines about its Tailscale device, makes no call, and exits 0 $(if ($platL -ceq 'windows/amd64') { '(plant ts32-no-record-silent)' } else { '(plant ts26-retire-linux-too)' })" = { param($c) @(Get-RtRunProblems $c.Run 0 '' (Join-Lines (@((Get-RtMsgLeft $nm)) + @(Get-RtMsgDevice 'agentspace' $platL)))) + @(Get-RtCallProblems @()) }
        'removes the alias, its temporary file, the key and the folder, marks the host''s lines of known_hosts and no other byte, and leaves the registry as it was (plants rk1-r-again, rk2-next-line, rk3-first-only)' = { param($c)
          Get-RtGoneProblems $c
          if (-not (Test-SameBytes (Get-FileBytesOrNull $c.W.KnownHosts) (Get-RtUtf8 $c.W.MarkedText))) { 'known_hosts is not the seeded file with the host''s two lines marked' }
          if (Test-Path -LiteralPath $c.W.KnownHostsOld) { 'known_hosts.old is still there' } }
      })
  }
  Test-RtOutcomes -Prefix "${x}: a host with no record, the files left, and -Quiet" -Arguments (Get-RtRetireArgs 'agentspace' 'linux/arm64' -Quiet) -Seed { Initialize-RtWorld -NoRecord -Folder keyonly } -Outcomes ([ordered]@{
      'prints nothing, and still removes the files it left' = { param($c) @(Get-RtRunProblems $c.Run 0 '' '') + @(Get-RtGoneProblems $c) }
    })
  Test-RtOutcomes -Prefix "${x}: a host with no record whose folder holds provision.lock alone" -Arguments (Get-RtRetireArgs 'agentspace' 'linux/arm64') -Seed { Initialize-RtWorld -NoRecord -Folder lockonly -NoAlias -KnownHosts others } -Outcomes ([ordered]@{
      'removes the lock file and the folder, prints the line for the laptop files it left, makes no call, and exits 0' = { param($c)
        Get-RtRunProblems $c.Run 0 '' (Join-Lines @((Get-RtMsgLeft $nr)))
        Get-RtCallProblems @()
        if (Test-Path -LiteralPath $c.W.Dir) { 'The folder is still there' } }
    })
  $amdName = Get-PfHostName 'agentspace' 'linux/amd64'
  Test-RtLine "${x}: a linux/amd64 host with no record whose folder's provision.lock is held waits 60 seconds as any retire does and is refused, with no call and no change; -Quiet hides the waiting line and never the failure (plants rk4-no-wait, rk6-wait-5s)" (Get-RtRetireArgs 'agentspace' 'linux/amd64' -Quiet) `
    -Stderr (Get-RtMsgBusy $amdName) -Check { param($c) Get-RtWaitProblems $c } -Seed {
    $w = Initialize-RtWorld -Platform 'linux/amd64' -NoRecord -Folder lockonly; Hold-ProvisionLock $w.Name; $w }

  # ============ X7: what it never touches ============
  $x = "${rt}: X7"
  foreach ($plat in 'linux/arm64', 'windows/amd64') {
    $platL = $plat
    $nm = Get-PfHostName 'agentspace' $platL
    $other2 = Get-PfHostName 'agentspace' $(if ($platL -ceq 'linux/arm64') { 'windows/amd64' } else { 'linux/arm64' })
    $groups = [ordered]@{
      'the project list' = @('.agentspace\projects.json')
      'the lease state file, every lease folder and every lease''s alias' = @('.agentspace\state\', '.agentspace\leases\', '.ssh\agentspace.d\agentspace-bravo-', '.ssh\agentspace.d\agentspace-agentspace-')
      'the ssh config with its Include line, and the user''s own known_hosts' = @('.ssh\config', '.ssh\known_hosts')
      'guard.log and stack-parameters.json' = @('.agentspace\guard.log', '.agentspace\stack-parameters.json')
      'every other host''s folder, operator alias and temporary files' = @('.agentspace\hosts\bravo\', ".agentspace\hosts\$other2\", '.ssh\agentspace.d\agentspace-host.bravo', ".ssh\agentspace.d\agentspace-host.$other2", '.ssh\agentspace-host.bravo.agentspace-tmp-', ".ssh\agentspace-host.$other2.agentspace-tmp-")
    }
    $outcomes = [ordered]@{}
    $byKey = @{}
    foreach ($g in @($groups.Keys)) {
      $outcomes["leaves $g exactly as it was, byte for byte"] = { param($c, $key) Get-RtGroupProblems $c $byKey[$key] }
      $byKey["leaves $g exactly as it was, byte for byte"] = $groups[$g]
    }
    $outcomes['writes no file the host did not have, and makes no operator folder: no certificate, key or alias, with no CA in the home'] = { param($c)
      foreach ($k in (Get-RtMap).Keys) { if (-not $c.Before.Contains($k)) { "A file or folder was made: $k" } }
      if (Test-Path -LiteralPath $script:Fx.OperatorDir) { 'An operator folder was made' } }
    Test-RtOutcomes -Prefix "${x}: across a whole retire of a $platL host" -Arguments (Get-RtRetireArgs 'agentspace' $platL) -Seed {
      $w = Initialize-RtWorld -Platform $platL
      Set-RtStack $w.Stack @((New-RtStep $w.Stack 'CREATE_COMPLETE'), (New-Step '' (Get-RtDoesNotExist $w.Stack) 254)); $w } -Outcomes $outcomes
  }

  # ============ X8: a lease made while the delete is held open is never placed ready ============
  $x = "${rt}: X8"
  $res = $null; $why = $null
  try {
    Reset-HostCase
    Clear-RtExtras
    $w = Initialize-RtWorld -Leases @()
    foreach ($n in 'hold-describes.txt', 'hold-release.flag') { Remove-HomePath (Join-Path $fx.Standins $n) }
    $pwsh = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
    $hold = New-OperatorStandIn -ConformanceHome $fx.H -Name 'awshold' -Body @(('"' + $pwsh + '" -NoProfile -File "%~dp0awshold-standin.ps1" %*'), 'exit /b %ERRORLEVEL%')
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $fx.H -Path (Join-Path (Split-Path -Parent $hold) 'awshold-standin.ps1')), $script:RtHoldScript)
    $recorder = New-OperatorStandIn -ConformanceHome $fx.H -Name 'provision-recorder' -Body @('exit /b 1')
    $op = Start-RtOperator (Get-RtRetireArgs 'agentspace' 'linux/arm64') @{ AGENTSPACE_AWS_CMD = $hold }
    # Retire is waiting for the delete once the stand-in has answered its second describe-stacks.
    $counter = Join-Path $fx.Standins 'hold-describes.txt'
    $held = $false
    $deadline = [DateTime]::UtcNow.AddSeconds(60)
    while ([DateTime]::UtcNow -lt $deadline) {
      $n = 0
      try { if (Test-Path -LiteralPath $counter) { $n = [int]([IO.File]::ReadAllText($counter).Trim()) } } catch { }
      if ($n -ge 2) { $held = $true; break }
      if ($op.Async.IsCompleted) { break }
      Start-Sleep -Milliseconds 100
    }
    $create = $null
    # From v1.05, a live ready lease of the project holds the host (driver.md, On a ready host, row 3; D153 F1): the
    # holder, seeded in the state folder the create uses once retire is past its steps 4a and 4, its only reads of
    # the lease state file, makes a record that kept its instance_type answer `ready`, so only step 5's removal
    # (row 2) answers `pending` here.
    if ($held) { [void](Add-ConformanceHolderLease -ConformanceHome $fx.H -Project 'agentspace') }
    if ($held) { $create = Invoke-AgentspaceCli -ConformanceHome $fx.H -Arguments @('lease', 'create', '--project', 'agentspace', '--size', 'm', '--platform', 'linux/arm64') -Environment @{ AGENTSPACE_PROVISION_CMD = $recorder } }
    Write-RtText (Join-Path $fx.Standins 'hold-release.flag') 'release'
    $done = Wait-RtOperator $op
    $res = [pscustomobject]@{ Held = $held; Create = $create; Done = $done; Starts = (Get-StandInCallCount (Join-Path $fx.Standins 'provision-recorder-calls.log')); W = $w }
  } catch { $why = $_.Exception.Message }
  $stackA = 'agentspace-host-agentspace'
  Invoke-PfCase "${x}: a create of the project, made while retire waits for the delete, answers pending and never ready (pin P16) (plant rr14-retire-keeps-type)" {
    param($p)
    if ($null -eq $res) { throw "The run could not be made: $why" }
    if (-not $res.Held) { $p.Add('retire did not come to its wait for the delete, so no create was made'); return }
    if ($res.Create.TimedOut -or $res.Create.ExitCode -ne 0) { $p.Add("The create exited $($res.Create.ExitCode)") }
    $state = if ($res.Create.Json -is [hashtable]) { [string]$res.Create.Json['state'] } else { '' }
    if ($state -cne 'pending') { $p.Add("The create answered '$state', not 'pending'") }
  }
  Invoke-PfCase "${x}: that create starts no provisioning run, since retire holds the host's provision.lock" {
    param($p)
    if ($null -eq $res) { throw "The run could not be made: $why" }
    if (-not $res.Held) { $p.Add('retire did not come to its wait for the delete, so no create was made'); return }
    if ($res.Starts -ne 0) { $p.Add("The provisioning run's stand-in was started $($res.Starts) time(s)") }
  }
  Invoke-PfCase "${x}: retire ends when the delete ends: it exits 0 and prints the closing line" {
    param($p)
    if ($null -eq $res) { throw "The run could not be made: $why" }
    if ($null -eq $res.Done) { $p.Add('retire gave no result'); return }
    foreach ($m in @(Get-RtRunProblems $res.Done 0 '' (Join-Lines @((Get-RtMsgDeleting $stackA), (Get-RtMsgDeleted $stackA), (Get-RtMsgRetired 'agentspace' $stackA))))) { $p.Add($m) }
  }
  }
}
Exit-ConformanceRun
