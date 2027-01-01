#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the operator's usage errors and help texts (docs/operator.md, "Command line",
# "The top level" and the "Help" block of each command). Card #0132 (E0.06-T04-S02), gap FB-25
# (docs/conformance.md, "Coverage of the operator and the keeper").
#
# EXPECTED TO FAIL AGAINST THE PROTOTYPE, which has no help of its own and reports each usage problem
# as its shell's own error record, not agentspace's message (docs/operator.md, "Command line", the
# note on where this came from, and "Requirements the prototype does not meet yet"). A rewrite MUST
# pass every result line. The result lines still say FAIL: nothing turns a FAIL into a pass.
#
# What it checks, each as its own result:
#   - Every usage error the "Command line" section gives, with its exact text on stderr, an empty
#     stdout and exit 1: no command, an unknown command (the whole word, never an abbreviation),
#     a second positional argument, an unknown parameter, a parameter given twice, a value that is
#     missing, a -GiB that is not a decimal integer in range, and a control character written as `?`.
#   - The order they are reported in when several apply: help first, then the arguments from left to
#     right, a missing command only once the whole line is read, a repeated name before a missing
#     value, then the two -Alias checks, then the home and the system folder.
#   - What is accepted, so that a refusal is not a blanket one: the command and the parameter names
#     without regard to case, -GiB's boundary values and its sign, and a value that looks like a
#     parameter.
#   - Every help block byte for byte (the top level and each of the ten commands), to stdout, with a
#     line feed after every line and no carriage return, exit 0, nothing on stderr; and every way the
#     spec says help is asked for: -h and --help in any case, before the command, after other
#     parameters, in a parameter's value position, with an unknown command or parameter, and beside
#     errors that help hides.
#   - The system folder: SystemRoot unset or empty fails every command with the spec's text, in the
#     spec's order, and help and usage errors need it not. USERPROFILE is in the throwaway home in
#     every case: no check runs a program with USERPROFILE unset or empty (docs/conformance.md, The
#     harness), so the home's refusal is shown by the operator's own tests.
#
# The help texts below are copied from docs/operator.md's "Help" blocks, the oracle, and never from a
# run of a build. A change to a block in the spec MUST be made here too.
#
# No case needs AWS. The four seam variables (AGENTSPACE_AWS_CMD, AGENTSPACE_SSH_CMD, AGENTSPACE_SCP_CMD
# and AGENTSPACE_CURL_CMD) name tripwires, and every refusal and every help case asserts that no tripwire
# was ever called. The cases that show an argument is accepted call the AWS tripwire on purpose, which
# fails at once as the CLI does with no sign-in, and assert only that it was called.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and
# removes every AWS credential. Before any program that can reach AWS starts, the check confirms under
# the same environment that `aws sts get-caller-identity` fails for every AWS CLI the operator can run,
# and reports SKIPPED, running nothing, if it does not. A failure reason never quotes the program's
# output: it names the line of the spec's text that differs.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-usage-help.ps1
. (Join-Path $PSScriptRoot 'helpers.ps1')

$ErrorActionPreference = 'Stop'

# Copied from docs/operator.md, the Help block of each section, by key: the top level, then each command.
$helpText = [ordered]@{
  'top' = @'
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
  'deploy' = @'
Usage: agentspace-operator deploy -Host <project> [-Platform <os/arch>] [-InstanceType <type>] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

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
                        type, and a new host gets m9g.xlarge, m8a.xlarge
                        on linux/amd64, or m8a.4xlarge on windows/amd64.
                        On windows/amd64 it takes agentspace's own types
                        alone, each with at least 32 GiB of memory.

Never change the template's ImageId on a live stack: it replaces the instance
and its disk.

Exit codes: 0 success, 1 failure.
'@
  'up' = @'
Usage: agentspace-operator up -Host <project> [-Platform <os/arch>] [-Alias <alias>] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Starts a host if it is stopped, waits until its boot-time patch run has
finished, and sends the localswim Bot token and the laptop's time zone if
either has changed since the last confirmed send.

  -Host <project>  The project whose host to start; required.
  -Platform <os/arch>
                   With -Host: that host's platform (default: linux/arm64).
  -Alias <alias>   The SSH host alias the token push connects with
                   (default: agentspace-host.<host name>, including
                   .<os>-<arch>.<hostname> for a named host). Letters,
                   digits, '.', '_' and '-', not starting with '-'.

Writes nothing to stdout, so it is safe inside an SSH ProxyCommand.
A failed token push warns and still exits 0.

Exit codes: 0 the host is ready, 1 failure.
'@
  'sync' = @'
Usage: agentspace-operator sync (-Host <project> | -All) [-Platform <os/arch>] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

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
'@
  'bootstrap' = @'
Usage: agentspace-operator bootstrap -Host <project> [-Platform <os/arch>] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Runs the agent toolchain's bootstrap on a host as its login user: gh, Node
through fnm, Claude Code, Codex, uv, build-essential, and Rust through
rustup. Starts the host first if it is stopped. Safe to run again. It needs
-Host; -Platform picks the host's platform (default: linux/arm64).

Exit codes: 0 success, 1 failure.
'@
  'provision' = @'
Usage: agentspace-operator provision -Host <project> [-Platform <os/arch>] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Makes a project's host, or makes it again: deploys its stack, starts it and
waits, runs sync and bootstrap, records it ready in ~/.agentspace/hosts.json,
and places this host's pending leases. Its deploy gives the host the
instance type the largest of those leases needs, unless a ready lease holds
the host. -Platform picks the host's platform (default: linux/arm64). A
project's host on a platform is made only if ~/.agentspace/projects.json
approves that platform for it. One run per host at a time; each run logs to
provision.log in the host's folder under ~/.agentspace/hosts.

Lease commands start a run on their own when a lease needs a host; you can
also run it yourself. When the run has ended, good or bad, and no lease on
this host is live, it stops the host.

Exit codes: 0 the host is ready, 1 failure.
'@
  'ca' = @'
Usage: agentspace-operator ca [-Quiet]

Creates the agentspace SSH CA (ed25519, no passphrase) in
%USERPROFILE%\.agentspace\ca the first time, locked to the current user.
Later runs change nothing: they check the key pair and its access rules, and
print its paths and fingerprint.

A half-made, mismatched or loosened CA fails with what is wrong. ca never
repairs or overwrites a CA. Run it without "Run as administrator".

Exit codes: 0 the CA exists and is sound, 1 failure.
'@
  'down' = @'
Usage: agentspace-operator down (-Host <project> [-Unleased] | -All) [-Platform <os/arch>] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Stops a host, or with -All every host. Does not wait for it to stop. Open
sessions on it end. A connection starts it again only while a lease on that
host is live. The up command starts it without one. It needs -Host or
-All; -Platform picks the host's platform (default: linux/arm64).

With -Unleased, which needs -Host and never -All, it stops the host only when
no live lease on that host exists and no provisioning run or deploy
holds the host; otherwise it stops nothing, exits 0 and says why on stderr,
-Quiet or not. It writes no alias and signs no certificate. A lease's last
release asks for this stop.

Exit codes: 0 the stop was requested, or none was needed; 1 failure.
'@
  'status' = @'
Usage: agentspace-operator status (-Host <project> | -All) [-Platform <os/arch>] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Shows the hostname, when a ready lease last used the host if the lease
file can be read, the instance ID, state, type, root disk and volume, and
whether Session Manager can reach it. With -All, each host's report starts
with its full name and ends with its count of live leases and any guard stop.
Never starts a host. Prints to stderr. It needs -Host or -All; -Platform
picks the host's platform (default: linux/arm64).

With -Host, it signs a fresh one-hour certificate for ssh to
agentspace-host.<host name>. For a named host the full name is
<project>.<os>-<arch>.<hostname>. The guard stops an unleased host.

Exit codes: 0 success, 1 failure.
'@
  'grow' = @'
Usage: agentspace-operator grow -Host <project> [-Platform <os/arch>] [-GiB <n>] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Grows a host's root volume by -GiB, a whole number of 1 or more (default 2),
and, if the host is running, its filesystem online; a stopped host grows its
filesystem at next boot. EBS volumes never shrink, and AWS allows four
changes of one in 24 hours, each once the one before has completed. It needs
-Host; -Platform picks the host's platform (default: linux/arm64).

Exit codes: 0 success, 1 failure.
'@
  'guard' = @'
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
'@
}

# The ten commands whose help and system-folder refusal this file shows. Retire's help, and its refusals, which come before
# the system folder, are test-unmet-host-retire.ps1's (docs/conformance.md, v0.12-T06's case X1).
$commands = 'deploy', 'up', 'sync', 'bootstrap', 'provision', 'ca', 'down', 'status', 'grow', 'guard'
$noCommand = 'agentspace: No command given. The commands are deploy, up, sync, bootstrap, provision, ca, down, status, grow, guard, retire, github-token, region, network, shared, disk, boot-disk, desktop, tailscale-client and aws-roles.'
$tab = [string][char]9
$lf = [string][char]10
$soh = [string][char]1

function Get-ExpectedHelp([string]$Which) { (($helpText[$Which] -replace "`r`n", "`n") + "`n") }

# A failure reason names the line of the spec's text that differs, and never quotes the program's output.
function Compare-Text([string]$What, [string]$Got, [string]$Want) {
  if ($Got -ceq $Want) { return $null }
  if ($Got.Contains("`r")) { return "$What holds a carriage return" }
  if ($Want.EndsWith("`n") -and -not $Got.EndsWith("`n")) { return "$What does not end in a line feed" }
  $g = $Got -split "`n"
  $w = $Want -split "`n"
  for ($i = 0; $i -lt [Math]::Max($g.Count, $w.Count); $i++) {
    $a = if ($i -lt $g.Count) { $g[$i] } else { $null }
    $b = if ($i -lt $w.Count) { $w[$i] } else { $null }
    if ($a -cne $b) {
      if ($null -eq $b) { return "$What has more lines than the spec's $($w.Count - 1)" }
      if ($null -eq $a) { return "$What stops before line $($i + 1), which is '$b'" }
      return "$What line $($i + 1) is not '$b'"
    }
  }
  "$What differs from the spec's text"
}

$h = New-ConformanceHome
try {
  $program = Get-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD'
  $gate = Test-AwsUnreachable -ConformanceHome $h
  if (-not $gate.Unreachable) {
    Write-ConformanceResult -Name 'operator.md#command-line: the usage errors and help texts' -Status SKIPPED -Reason $gate.Reason
  } elseif (-not $program) {
    Write-ConformanceResult -Name 'operator.md#command-line: the usage errors and help texts' -Status FAIL -Reason 'Neither AGENTSPACE_OPERATOR_CMD nor its default names a program'
  } else {
    $trip = Get-OperatorTripwireEnvironment -ConformanceHome $h
    $standins = Join-Path $h.Root 'standins'
    $tripLogs = 'aws-tripwire-calls.log', 'ssh-tripwire-calls.log', 'scp-tripwire-calls.log', 'curl-tripwire-calls.log' | ForEach-Object { Join-Path $standins $_ }
    $utf8 = [Text.UTF8Encoding]::new($false)

    function Reset-Tripwires {
      foreach ($f in $tripLogs) {
        if (Test-Path -LiteralPath $f) { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path $f) -Force }
      }
    }
    function Get-TripwireCalls { [int](($tripLogs | ForEach-Object { Get-StandInCallCount -Log $_ } | Measure-Object -Sum).Sum) }
    function Get-AwsTripwireCalls { Get-StandInCallCount -Log $tripLogs[0] }

    # Runs the operator with the harness's environment and the four tripwires. $Unset names variables
    # to remove from the child, and $Empty names variables to set to the empty string. They MUST NOT
    # name USERPROFILE (docs/conformance.md, The harness), and the function throws if they do.
    function Invoke-Operator([string[]]$Arguments, [string[]]$Unset = @(), [string[]]$Empty = @()) {
      $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $h -Override $trip
      if (@($Unset + $Empty) -contains 'USERPROFILE') { throw 'A case MUST NOT run a program with USERPROFILE unset or empty.' }
      foreach ($n in $Unset) { $childEnv[$n] = $null }
      foreach ($n in $Empty) { $childEnv[$n] = '' }
      Start-ConformanceProcess -FilePath $program -Arguments $Arguments -ChildEnvironment $childEnv -TimeoutSeconds 60
    }
    function Write-Problems([string]$Name, $Problems) {
      if ($Problems.Count -eq 0) { Write-ConformanceResult -Name $Name -Status PASS }
      else { Write-ConformanceResult -Name $Name -Status FAIL -Reason (ConvertTo-ConformanceMasked ($Problems -join '; ')) }
    }
    # A usage error or another refusal: exit 1, exactly one message on stderr, nothing on stdout, no
    # program started.
    function Test-Refusal([string]$Name, [string[]]$Arguments, [string]$Message, [string[]]$Unset = @(), [string[]]$Empty = @()) {
      try {
        Reset-Tripwires
        $r = Invoke-Operator $Arguments -Unset $Unset -Empty $Empty
        $p = [System.Collections.Generic.List[string]]::new()
        if ($r.TimedOut) { $p.Add('It timed out') } elseif ($r.ExitCode -ne 1) { $p.Add("Exit $($r.ExitCode), not 1") }
        $x = Compare-Text 'Stdout' $r.Stdout ''
        if ($x) { $p.Add($x) }
        $x = Compare-Text 'Stderr' $r.Stderr ($Message + "`n")
        if ($x) { $p.Add($x) }
        if ($r.Stderr -match 'CategoryInfo|At line:|Exception|panicked') { $p.Add('Stderr shows a runtime error record') }
        if ((Get-TripwireCalls) -gt 0) { $p.Add('A program outside agentspace was started') }
        Write-Problems $Name $p
      } catch {
        $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
        Write-ConformanceResult -Name $Name -Status FAIL -Reason "The check hit an error: $why at line $($_.InvocationInfo.ScriptLineNumber)"
      }
    }
    # Help: exit 0, the block's bytes on stdout, nothing on stderr, no program started.
    function Test-Help([string]$Name, [string[]]$Arguments, [string]$Which, [string[]]$Unset = @(), [string[]]$Empty = @()) {
      try {
        Reset-Tripwires
        $r = Invoke-Operator $Arguments -Unset $Unset -Empty $Empty
        $p = [System.Collections.Generic.List[string]]::new()
        if ($r.TimedOut) { $p.Add('It timed out') } elseif ($r.ExitCode -ne 0) { $p.Add("Exit $($r.ExitCode), not 0") }
        $want = Get-ExpectedHelp $Which
        $bytesEqual = [System.Linq.Enumerable]::SequenceEqual([byte[]]$r.StdoutBytes, [byte[]]$utf8.GetBytes($want))
        if (-not $bytesEqual) {
          $x = Compare-Text 'Stdout' $r.Stdout $want
          $p.Add($(if ($x) { $x } else { 'Stdout differs from the spec''s help block in its bytes' }))
        }
        $x = Compare-Text 'Stderr' $r.Stderr ''
        if ($x) { $p.Add($x) }
        if ((Get-TripwireCalls) -gt 0) { $p.Add('A program outside agentspace was started') }
        Write-Problems $Name $p
      } catch {
        $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
        Write-ConformanceResult -Name $Name -Status FAIL -Reason "The check hit an error: $why at line $($_.InvocationInfo.ScriptLineNumber)"
      }
    }
    # An argument that is not a usage error: the command got past the command line and called the
    # AWS CLI, which here is a tripwire that fails at once. Only that is checked.
    $usagePatterns = '^agentspace: (No command given|Unknown command|Unexpected argument|Unknown parameter|-\w+ is given more than once|-\w+ needs a value|-GiB MUST be a whole number)'
    # A command with no -Host is refused (D128, the last command-line check), so each accepted line is given
    # `-Host swimcoach`, and the home holds swimcoach's record, an ordinary host's (D128), so that the
    # command gets as far as the AWS CLI.
    function Test-Accepted([string]$Name, [string[]]$Arguments) {
      try {
        Reset-Tripwires
        $hostsPath = Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $h.UserProfile '.agentspace\hosts.json')
        [IO.File]::WriteAllBytes($hostsPath, $utf8.GetBytes('{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready","instance_id":"i-0aaaaaaaaaaaaaaaa","instance_type":"m9g.xlarge"}]}' + "`n"))
        $r = Invoke-Operator ($Arguments + @('-Host', 'swimcoach'))
        $p = [System.Collections.Generic.List[string]]::new()
        if ($r.TimedOut) { $p.Add('It timed out') }
        if ($r.Stderr -cmatch ('(?m)' + $usagePatterns)) { $p.Add('It was refused as a usage error') }
        if ((Get-AwsTripwireCalls) -eq 0) { $p.Add('It never reached the AWS CLI, so the command line was not accepted') }
        Write-Problems $Name $p
      } catch {
        $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
        Write-ConformanceResult -Name $Name -Status FAIL -Reason "The check hit an error: $why at line $($_.InvocationInfo.ScriptLineNumber)"
      }
    }
    function Show([string]$Text) { $Text.Replace($tab, '<TAB>').Replace($lf, '<LF>').Replace($soh, '<SOH>') }

    # =============== Usage errors, one each (Command line, the table) ===============
    $c = 'operator.md#command-line'
    $unknown = { param([string]$A) "agentspace: Unknown command '$A'. The commands are deploy, up, sync, bootstrap, provision, ca, down, status, grow, guard, retire, github-token, region, network, shared, disk, boot-disk, desktop, tailscale-client and aws-roles." }
    $cases = @(
      @{ N = 'no arguments is No command given'; A = @(); M = $noCommand }
      @{ N = '-Quiet alone is No command given (the command is found missing once the whole line is read)'; A = @('-Quiet'); M = $noCommand }
      @{ N = '-GiB 3 alone is No command given'; A = @('-GiB', '3'); M = $noCommand }
      @{ N = '-Alias x alone is No command given'; A = @('-Alias', 'x'); M = $noCommand }
      @{ N = 'an unknown command bogus'; A = @('bogus'); M = (& $unknown 'bogus') }
      @{ N = 'st is an unknown command, never an abbreviation of status'; A = @('st'); M = (& $unknown 'st') }
      @{ N = 'statu is an unknown command, never an abbreviation of status'; A = @('statu'); M = (& $unknown 'statu') }
      @{ N = 'upx is an unknown command'; A = @('upx'); M = (& $unknown 'upx') }
      @{ N = 'an unknown command keeps the case it was given'; A = @('BoGuS'); M = (& $unknown 'BoGuS') }
      @{ N = 'a control character in an unknown command is written as ?  (a tab)'; A = @("bo${tab}gus"); M = (& $unknown 'bo?gus') }
      @{ N = 'a control character in an unknown command is written as ?  (a line feed, so the message stays one line)'; A = @("bo${lf}gus"); M = (& $unknown 'bo?gus') }
      @{ N = 'a control character in an unknown command is written as ?  (U+0001)'; A = @("bo${soh}gus"); M = (& $unknown 'bo?gus') }
      @{ N = 'a second positional argument: up extra'; A = @('up', 'extra'); M = "agentspace: Unexpected argument 'extra'." }
      @{ N = 'a second positional argument that is itself a command: status up'; A = @('status', 'up'); M = "agentspace: Unexpected argument 'up'." }
      @{ N = 'a second positional argument before the parameters: down extra -Quiet'; A = @('down', 'extra', '-Quiet'); M = "agentspace: Unexpected argument 'extra'." }
      @{ N = 'a control character in an unexpected argument is written as ?'; A = @('up', "ex${tab}tra"); M = "agentspace: Unexpected argument 'ex?tra'." }
      @{ N = 'an unknown parameter: up -Foo'; A = @('up', '-Foo'); M = "agentspace: Unknown parameter '-Foo'." }
      @{ N = 'an unknown parameter with no command: -Foo'; A = @('-Foo'); M = "agentspace: Unknown parameter '-Foo'." }
      @{ N = 'an argument that starts with - and is not a value is a parameter, known or not: status -5'; A = @('status', '-5'); M = "agentspace: Unknown parameter '-5'." }
      @{ N = 'a lone - is an unknown parameter'; A = @('status', '-'); M = "agentspace: Unknown parameter '-'." }
      @{ N = 'a double-dash word other than --help is an unknown parameter: status --foo'; A = @('status', '--foo'); M = "agentspace: Unknown parameter '--foo'." }
      @{ N = 'an unknown parameter keeps its case: status -qUiEtly'; A = @('status', '-qUiEtly'); M = "agentspace: Unknown parameter '-qUiEtly'." }
      @{ N = 'a control character in an unknown parameter is written as ?'; A = @('status', "-Fo${tab}o"); M = "agentspace: Unknown parameter '-Fo?o'." }
      @{ N = '-Quiet given twice'; A = @('status', '-Quiet', '-Quiet'); M = 'agentspace: -Quiet is given more than once.' }
      @{ N = '-Quiet given twice in two cases is named as the spec spells it'; A = @('status', '-quiet', '-QUIET'); M = 'agentspace: -Quiet is given more than once.' }
      @{ N = '-GiB given twice, the second in another case'; A = @('status', '-GiB', '1', '-gib', '2'); M = 'agentspace: -GiB is given more than once.' }
      @{ N = '-Alias given twice'; A = @('up', '-Alias', 'a', '-ALIAS', 'b'); M = 'agentspace: -Alias is given more than once.' }
      @{ N = '-GiB as the last argument has no value'; A = @('status', '-GiB'); M = 'agentspace: -GiB needs a value.' }
      @{ N = '-Alias as the last argument has no value'; A = @('up', '-Alias'); M = 'agentspace: -Alias needs a value.' }
      @{ N = 'a missing value names the parameter as the spec spells it: -gib'; A = @('status', '-gib'); M = 'agentspace: -GiB needs a value.' }
      @{ N = 'a missing value names the parameter as the spec spells it: -aLiAs'; A = @('up', '-aLiAs'); M = 'agentspace: -Alias needs a value.' }
      @{ N = '-GiB with no value and no command'; A = @('-GiB'); M = 'agentspace: -GiB needs a value.' }
      @{ N = 'a -Quiet does not quiet a usage error'; A = @('status', '-Quiet', '-Foo'); M = "agentspace: Unknown parameter '-Foo'." }
    )
    foreach ($case in $cases) { Test-Refusal "${c}: $($case.N)" $case.A $case.M }

    # ---- -GiB's value: a decimal integer from -2147483648 to 2147483647, and nothing else ----
    $arabic = [string][char]0x0663
    $fullWidth = [string][char]0xFF11
    $badGiB = @(
      @('abc', 'abc'), @('two words', '1 2'), @('a double sign', '--1'), @('a sign with no digits', '+'), @('a lone minus', '-'),
      @('a plus then a minus', '+-1'), @('a trailing minus', '1-'), @('one past the largest', '2147483648'),
      @('one past the smallest', '-2147483649'), @('an underscore', '1_000'),
      @('an Arabic-Indic digit (not ASCII)', $arabic), @('a full-width digit (not ASCII)', $fullWidth),
      @('a very long number', ('9' * 40)), @('a parameter name, since a value is whatever it looks like', '-Alias'), @('another parameter name', '-Quiet'),
      @('a control character, written as ?', "a${tab}b"))
    foreach ($b in $badGiB) {
      $value = $b[1]
      $shown = Show $value
      $msgValue = ($value -replace '[\x00-\x1f\x7f]', '?')
      Test-Refusal "${c}: status -GiB with $($b[0]) ('$shown') is refused as not a whole number" @('status', '-GiB', $value) "agentspace: -GiB MUST be a whole number, not '$msgValue'."
    }
    Test-Refusal "${c}: every command checks -GiB's form, so even deploy -GiB abc is refused" @('deploy', '-GiB', 'abc') "agentspace: -GiB MUST be a whole number, not 'abc'."
    Test-Refusal "${c}: -Quiet does not hide a refused -GiB" @('down', '-Quiet', '-GiB', 'abc') "agentspace: -GiB MUST be a whole number, not 'abc'."

    # =============== The order they are reported in ===============
    $o = 'operator.md#command-line: order'
    $orderCases = @(
      @{ N = 'status -GiB abc -Alias bad! reports the -GiB message (the spec''s own example)'; A = @('status', '-GiB', 'abc', '-Alias', 'bad!'); M = "agentspace: -GiB MUST be a whole number, not 'abc'." }
      @{ N = 'a repeated name is found before a missing value: status -GiB 1 -GiB'; A = @('status', '-GiB', '1', '-GiB'); M = 'agentspace: -GiB is given more than once.' }
      @{ N = 'a repeated name is found before a missing value: up -Alias a -Alias'; A = @('up', '-Alias', 'a', '-Alias'); M = 'agentspace: -Alias is given more than once.' }
      @{ N = 'an earlier repeat wins over a later missing value: status -Quiet -Quiet -GiB'; A = @('status', '-Quiet', '-Quiet', '-GiB'); M = 'agentspace: -Quiet is given more than once.' }
      @{ N = 'arguments are read from left to right: -Foo before a bad -GiB'; A = @('status', '-Foo', '-GiB', 'abc'); M = "agentspace: Unknown parameter '-Foo'." }
      @{ N = 'arguments are read from left to right: a bad -GiB before -Foo'; A = @('status', '-GiB', 'abc', '-Foo'); M = "agentspace: -GiB MUST be a whole number, not 'abc'." }
      @{ N = 'arguments are read from left to right: -Foo before an unknown command'; A = @('-Foo', 'bogus'); M = "agentspace: Unknown parameter '-Foo'." }
      @{ N = 'arguments are read from left to right: an unknown command before -Foo'; A = @('bogus', '-Foo'); M = (& $unknown 'bogus') }
      @{ N = 'an unknown command comes before the unexpected argument after it'; A = @('bogus', 'extra'); M = (& $unknown 'bogus') }
      @{ N = 'the unexpected argument comes before an unknown word after it: up extra bogus'; A = @('up', 'extra', 'bogus'); M = "agentspace: Unexpected argument 'extra'." }
      @{ N = 'a known command with an unknown word: up bogus -GiB abc reports the word'; A = @('up', 'bogus', '-GiB', 'abc'); M = "agentspace: Unexpected argument 'bogus'." }
      @{ N = 'the first of several problems wins: status -GiB 1 -Foo -GiB 2'; A = @('status', '-GiB', '1', '-Foo', '-GiB', '2'); M = "agentspace: Unknown parameter '-Foo'." }
      @{ N = 'a missing command is found only once the whole line is read: -Quiet -Quiet'; A = @('-Quiet', '-Quiet'); M = 'agentspace: -Quiet is given more than once.' }
      @{ N = 'a missing command is found only once the whole line is read: -GiB abc'; A = @('-GiB', 'abc'); M = "agentspace: -GiB MUST be a whole number, not 'abc'." }
      @{ N = 'a missing command is found only once the whole line is read: -Foo'; A = @('-Quiet', '-Foo'); M = "agentspace: Unknown parameter '-Foo'." }
      @{ N = 'the usage errors come before the -Alias checks: status -Alias x -GiB abc'; A = @('status', '-Alias', 'x', '-GiB', 'abc'); M = "agentspace: -GiB MUST be a whole number, not 'abc'." }
      @{ N = 'the usage errors come before the -Alias checks: up -Alias bad! -Foo'; A = @('up', '-Alias', 'bad!', '-Foo'); M = "agentspace: Unknown parameter '-Foo'." }
      @{ N = 'the first -Alias check comes before the second: status -Alias bad! is refused as applying to up alone'; A = @('status', '-Alias', 'bad!'); M = 'agentspace: -Alias applies to up alone.' }
      @{ N = 'the argument after -Alias is its value, whatever it looks like: status -Alias -Fx'; A = @('status', '-Alias', '-Fx'); M = 'agentspace: -Alias applies to up alone.' }
      @{ N = 'the argument after -Alias is its value, whatever it looks like: up -Alias -Fx'; A = @('up', '-Alias', '-Fx'); M = "agentspace: -Alias MUST be an SSH host alias of letters, digits, '.', '_' and '-' that does not start with '-'." }
      @{ N = 'the argument after -GiB is its value, whatever it looks like: -GiB -Alias'; A = @('status', '-GiB', '-Alias'); M = "agentspace: -GiB MUST be a whole number, not '-Alias'." }
      @{ N = 'a value is taken before a parameter is: -Alias -Quiet makes -Quiet the alias'; A = @('status', '-Alias', '-Quiet'); M = 'agentspace: -Alias applies to up alone.' }
      @{ N = 'an unknown command with an alias that is bad reports the command'; A = @('bogus', '-Alias', 'bad!'); M = (& $unknown 'bogus') }
    )
    foreach ($case in $orderCases) { Test-Refusal "${o}: $($case.N)" $case.A $case.M }
    # A bad -GiB value that comes before a repeated -GiB is checked as it is read: operator.md,
    # Command line, "the arguments read from left to right, the first usage error found among them
    # reported", so the value message wins over the later repeat.
    Test-Refusal "${o}: a bad -GiB value is found as it is read, before a later repeat: status -GiB abc -GiB 2" @('status', '-GiB', 'abc', '-GiB', '2') "agentspace: -GiB MUST be a whole number, not 'abc'."

    # =============== Accepted: the refusals above are not blanket ===============
    $a = 'operator.md#command-line: accepted'
    foreach ($case in @(
        @{ N = 'the command is matched without regard to case: STATUS'; A = @('STATUS') }
        @{ N = 'the command is matched without regard to case: Down'; A = @('Down') }
        @{ N = 'the parameter names are matched without regard to case: status -GIB 3 -qUiEt'; A = @('status', '-GIB', '3', '-qUiEt') }
        @{ N = '-GiB takes a negative value, whatever it looks like: status -GiB -1'; A = @('status', '-GiB', '-1') }
        @{ N = '-GiB takes a plus sign: status -GiB +5'; A = @('status', '-GiB', '+5') }
        @{ N = '-GiB takes leading zeros: status -GiB 007'; A = @('status', '-GiB', '007') }
        @{ N = '-GiB takes the largest value: 2147483647'; A = @('status', '-GiB', '2147483647') }
        @{ N = '-GiB takes the smallest value: -2147483648'; A = @('status', '-GiB', '-2147483648') }
        @{ N = 'the parameters come before the command: -Quiet -GiB 3 status'; A = @('-Quiet', '-GiB', '3', 'status') }
        @{ N = 'a parameter between the command and the rest: status -Quiet'; A = @('status', '-Quiet') }
        @{ N = 'up -Alias with an alias of letters, digits, dot, underscore and hyphen'; A = @('up', '-Alias', 'Lease-1.a_b') }
      )) {
      Test-Accepted "${a}: $($case.N)" $case.A
    }

    # =============== The system folder (Command line) ===============
    # No case here runs the operator with USERPROFILE unset or empty (docs/conformance.md, The harness):
    # USERPROFILE stays in the throwaway home, and its refusal is shown by the operator's own tests.
    $e = 'operator.md#command-line: the system folder'
    $noSystem = "agentspace: SystemRoot is not set, so Windows' programs cannot be found."
    foreach ($cmd in $commands) {
      # Every command but ca and guard needs -Host (operator.md, "Command line", the host checks, check 4,
      # and the last command-line check, D128), so each is given one.
      $line = if ($cmd -in 'ca', 'guard') { @($cmd) } else { @($cmd, '-Host', 'x') }
      Test-Refusal "${e}: $cmd with SystemRoot unset fails with the spec's text" $line $noSystem -Unset @('SystemRoot')
    }
    Test-Refusal "${e}: SystemRoot set to the empty string is not set" @('status', '-Host', 'x') $noSystem -Empty @('SystemRoot')
    Test-Refusal "${e}: a usage error needs no system folder (bogus with SystemRoot unset)" @('bogus') (& $unknown 'bogus') -Unset @('SystemRoot')
    Test-Refusal "${e}: the -Alias check needs no system folder, and comes before it (status -Alias x with SystemRoot unset)" @('status', '-Alias', 'x') 'agentspace: -Alias applies to up alone.' -Unset @('SystemRoot')
    Test-Help "${e}: help needs no system folder (the top level's help with SystemRoot unset)" @('--help') 'top' -Unset @('SystemRoot')
    Test-Help "${e}: a command's help needs no system folder (grow -h with SystemRoot unset)" @('grow', '-h') 'grow' -Unset @('SystemRoot')

    # =============== Help: every block byte for byte ===============
    $sectionOf = @{ top = 'the-top-level'; deploy = 'deploy'; up = 'up'; sync = 'sync'; bootstrap = 'bootstrap'; provision = 'provision'; ca = 'ca'; down = 'down'; status = 'status'; grow = 'grow'; guard = 'guard' }
    foreach ($flag in '-h', '--help', '-H', '--HELP', '--Help') {
      Test-Help "operator.md#the-top-level: the top level's help for $flag, byte for byte, on stdout with exit 0" @($flag) 'top'
    }
    foreach ($cmd in $commands) {
      foreach ($flag in '-h', '--help') {
        Test-Help "operator.md#$($sectionOf[$cmd]): $cmd $flag prints $cmd's help byte for byte, with a line feed after every line and no carriage return" @($cmd, $flag) $cmd
      }
    }
    Test-Help 'operator.md#command-line: the top level help ends with a line feed after its last line, and has no carriage return' @('-h') 'top'

    # ---- Every way the spec says help is asked for ----
    $hp = 'operator.md#command-line: help'
    $helpWays = @(
      @{ N = 'a command in capitals: STATUS -H'; A = @('STATUS', '-H'); W = 'status' }
      @{ N = 'a command in mixed case: Sync --HELP'; A = @('Sync', '--HELP'); W = 'sync' }
      @{ N = 'before the command: --help up'; A = @('--help', 'up'); W = 'up' }
      @{ N = 'before the command: -h grow'; A = @('-h', 'grow'); W = 'grow' }
      @{ N = 'after another parameter: sync -Alias x --help (the spec''s own example)'; A = @('sync', '-Alias', 'x', '--help'); W = 'sync' }
      @{ N = 'after a value: up -Alias x -h'; A = @('up', '-Alias', 'x', '-h'); W = 'up' }
      @{ N = 'after -Quiet: down -Quiet -h'; A = @('down', '-Quiet', '-h'); W = 'down' }
      @{ N = 'where a value is expected: -Alias -h up names up'; A = @('-Alias', '-h', 'up'); W = 'up' }
      @{ N = 'where a value is expected: -GiB -h status names status'; A = @('-GiB', '-h', 'status'); W = 'status' }
      @{ N = 'where a value is expected, and no command follows: status -GiB -h'; A = @('status', '-GiB', '-h'); W = 'status' }
      @{ N = 'a value never names a command: -Alias up -h prints the top level''s help'; A = @('-Alias', 'up', '-h'); W = 'top' }
      @{ N = 'a value never names a command: -GiB up -h prints the top level''s help'; A = @('-GiB', 'up', '-h'); W = 'top' }
      @{ N = 'an unknown parameter counts as a parameter: -Foo up -h prints up''s help'; A = @('-Foo', 'up', '-h'); W = 'up' }
      @{ N = 'an unknown parameter is never reported when help is asked for: down -Foo --help'; A = @('down', '-Foo', '--help'); W = 'down' }
      @{ N = 'an unknown command gets the top level''s help: bogus -h'; A = @('bogus', '-h'); W = 'top' }
      @{ N = 'an abbreviation is an unknown command: st --help prints the top level''s help'; A = @('st', '--help'); W = 'top' }
      @{ N = 'no command at all: -Quiet -h'; A = @('-Quiet', '-h'); W = 'top' }
      @{ N = 'help twice: -h -h'; A = @('-h', '-h'); W = 'top' }
      @{ N = 'both spellings: status -h --help'; A = @('status', '-h', '--help'); W = 'status' }
      @{ N = 'help hides a repeated name: -Quiet -Quiet -h'; A = @('-Quiet', '-Quiet', '-h'); W = 'top' }
      @{ N = 'help hides a bad -GiB and a bad alias: status -GiB abc -Alias bad! -h'; A = @('status', '-GiB', 'abc', '-Alias', 'bad!', '-h'); W = 'status' }
      @{ N = 'help hides an unexpected argument: up extra -h'; A = @('up', 'extra', '-h'); W = 'up' }
      @{ N = 'help hides a missing value: grow -GiB 1 -GiB --help'; A = @('grow', '-GiB', '1', '-GiB', '--help'); W = 'grow' }
      @{ N = 'help hides an -Alias given to a command that refuses it: ca -Alias x -h'; A = @('ca', '-Alias', 'x', '-h'); W = 'ca' }
      @{ N = 'help hides an unknown command beside a known one: deploy bogus -h'; A = @('deploy', 'bogus', '-h'); W = 'deploy' }
    )
    foreach ($case in $helpWays) { Test-Help "${hp}: $($case.N)" $case.A $case.W }
  }
} catch {
  $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
  Write-ConformanceResult -Name 'test-unmet-usage-help.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$why at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  Remove-ConformanceHome -ConformanceHome $h
}
Exit-ConformanceRun
