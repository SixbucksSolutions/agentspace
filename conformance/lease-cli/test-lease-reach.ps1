#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check under D34 (E1.08-T01-S02, #0469; D171 G4; D172 K6, K7; E1.15-T02-S03, #0555; D206 W4a): what `agentspace lease touch`
# and `agentspace lease renew` make of the host. From v1.08 each, for a lease that is `ready` on a Linux platform, makes one bounded ssh
# connection to the lease's host once its record is written and the lease state lock is free, so that the connection stamps the host's own
# proof file. From v1.15 each does so for a lease that is `ready` on windows/amd64 too, where the remote command runs the host's own stamp
# program, since a connection stamps nothing there, and not `true` (docs/lease-api.md, "agentspace lease touch", "agentspace lease renew",
# "Concurrency and atomicity"; docs/state.md, "What a recorded touch adds").
#
# - It drives the program that AGENTSPACE_CMD names, only through the harness, as separate processes, in a throwaway home. The home's ssh is a
#   stand-in the harness makes (Enable-ConformanceQuietSsh, New-ConformanceSshStandIn), never a real ssh: a stand-in records the raw %* of each
#   call and whether AGENTSPACE_NESTED and AGENTSPACE_NO_PROOF were defined, never a value, and no check here reads Terry's real ssh
#   configuration or reaches a host.
# - The touch cases need no CA: their records are written whole into the state file between commands, as test-lease-touch.ps1 writes
#   them. The renew cases need a ready lease made by create, and are SKIPPED, with the reason, when no throwaway CA could be made.
# - Every reason is masked, and prints a count or a name, never an alias, an ID or a path.
# - Windows only, like the lane: the stand-ins are .cmd files, and the hang case starts a pwsh child to find its process ID and start time.
#
# Results are of three kinds. (1) The start: how many times the stand-in was started, with which arguments (B2, B3; T2 for a windows/amd64 lease).
# (2) The failures: a stand-in that exits 255, one that cannot be started (a path that names nothing), one that hangs and, for a windows/amd64
# lease, one that exits 1, as the host's stamp program does when it cannot stamp, each give the one warning line of B6 on stderr, exit 0 and the
# same document as a quiet run. (3) The order: the lease state lock is free while the ssh runs, shown by a second lease command that
# takes the lock and ends at once while the first command's ssh waits for a file.
#
# The hang takes the real 90 seconds (D172 K6). The touch's hang and the renew's hang run at the same time, each as a background job with a
# harness timeout of 240 seconds, and afterwards the stand-in's own child process, found by its process ID and start time together, MUST be gone.
#
# A renew of a windows/amd64 lease is shown by test-unmet-lease-platform-create.ps1's M15, which makes one with a quiet stand-in in its home.
# This file shows the touch of one.
#
# Plants (docs/conformance.md, "v1.08-T01-S02's cases and plants" and "v1.15-T02-S03's cases and plants", rh1 to rh15, rh10 being retired):
# each result names the plant it MUST fail on as (plant rh<n>-<name>), or says (no plant: <why>).
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-lease-reach.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
# The stable alias's helpers: the two-warning case of a renew needs the warning the stable alias gives (E1.0-T00-S02, D118).
. (Join-Path $PSScriptRoot 'lease-stable-common.ps1')

Assert-ConformanceCanRun

$touch = 'lease-api.md#agentspace-lease-touch'
$renew = 'lease-api.md#agentspace-lease-renew'
$conc = 'lease-api.md#concurrency-and-atomicity'
$outp = 'lease-api.md#output'
$script:RhHarness = Join-Path $PSScriptRoot 'harness.ps1'
$idA = '8a000000-0000-4000-8000-00000000000a'
$idB = '8b000000-0000-4000-8000-00000000000b'
$idP = '8c000000-0000-4000-8000-00000000000c'
$idW = '8d000000-0000-4000-8000-00000000000d'
$idE = '8e000000-0000-4000-8000-00000000000e'
$idR = '8f000000-0000-4000-8000-00000000000f'
$idU = '80000000-0000-4000-8000-000000000001'
$unknownId = '3b6c1d2e-5f40-4a8b-9c7d-1e2f3a4b5c6d'

# A record as docs/state.md writes one, of project rhand (a project of its own, so that no renew of a lease made by create ever copies one of these
# records' alias files for the project's stable alias) on the platform given. A ready one has the platform's user in its ssh.
function New-RhRecord {
  param([Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)][string]$State, [string]$Platform = 'linux/arm64', [int]$ExpiresIn = 3600)
  $now = Get-CcNowSecond
  $win = ($Platform -ceq 'windows/amd64')
  $rec = [ordered]@{
    id = $Id; project = 'rhand'; state = $State; platform = $Platform; profile = $(if ($win) { 'agent-windows' } else { 'agent-linux' }); size = $(if ($win) { 'xl' } else { 'm' })
    ttl_seconds = 28800; created_at = (ConvertTo-CcTime $now.AddHours(-3))
  }
  if ($State -ne 'pending' -and $State -ne 'unsatisfiable') { $rec['expires_at'] = ConvertTo-CcTime $now.AddSeconds($ExpiresIn) }
  if ($State -eq 'ready') { $rec['ssh'] = [ordered]@{ host_alias = "agentspace-rhand-$($Id.Substring(0, 8))"; user = $(if ($win) { 'agent' } else { 'ubuntu' }) } }
  if ($State -eq 'released') { $rec['released_at'] = ConvertTo-CcTime $now.AddMinutes(-5) }
  if ($State -eq 'unsatisfiable') { $rec['reasons'] = @([ordered]@{ code = 'unsupported_size'; message = "Size 'xxl' is not supported." }) }
  $rec
}

# What a windows/amd64 host runs for the connection (D206 W4a): one argument, which the call's raw text holds in quotes, since it holds spaces.
$script:RhStamp = 'C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -OutputFormat Text -File C:/ProgramData/agentspace/bin/agentspace-touch.ps1'

# What B2 gives, exactly, and for -Windows what T2 gives: the arguments of the one ssh call, for a lease's host alias, as Get-RhArgumentText
# gives a call's.
function Get-RhArguments([Parameter(Mandatory)][string]$Alias, [switch]$Windows) {
  $remote = if ($Windows) { "`"$script:RhStamp`"" } else { 'true' }
  "-o BatchMode=yes -o ClearAllForwardings=yes $Alias $remote"
}

# A call's raw argument text with the quotes off each argument that is quoted whole and holds no space and no quote. Rust quotes an argument of a
# .cmd program that holds a character such as =, so the stand-in records "BatchMode=yes" where a real ssh.exe is given BatchMode=yes. An argument
# that holds a space keeps its quotes, so two arguments made one never read as two.
function Get-RhArgumentText([string]$Raw) { $Raw -creplace '(?<=\A| )"([^" ]+)"(?= |\z)', '$1' }

# The one warning line of B6, exactly, with its one line feed. $Sub is touch or renew, and $Why is the words of the reason.
function Get-RhWarning([Parameter(Mandatory)][string]$Sub, [Parameter(Mandatory)][string]$Why) {
  "agentspace lease ${Sub}: warning: The lease's host could not be reached: $Why. Its proof of life is recorded on this machine only.`n"
}

# A short account of a run that names no value: the exit code and the sizes of its streams.
function Format-RhRun($Run) {
  if ($null -eq $Run) { return 'There was no run.' }
  "exit $($Run.ExitCode), stdout $(([string]$Run.Stdout).Length) characters, stderr $(([string]$Run.Stderr).Length) characters"
}

# Runs `agentspace lease <Sub> <Id>` through Invoke-CcLease, with the home's quiet ssh by default or the environment given, and returns Run,
# Calls (the calls the stand-in named by $Counted recorded during it, as Get-ConformanceSshStandInCalls gives them) and Seconds.
function Invoke-RhCommand {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Sub, [Parameter(Mandatory)][string]$Id, [hashtable]$EnvVars = @{}, [string]$Counted = 'quiet', [string[]]$Extra = @())
  $seen = Get-ConformanceSshStandInCalls -ConformanceHome $Lab -Name $Counted
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $res = Invoke-CcLease -Lab $Lab -Arguments (@($Sub, $Id) + $Extra) -EnvVars $EnvVars
  $sw.Stop()
  $after = Get-ConformanceSshStandInCalls -ConformanceHome $Lab -Name $Counted
  [pscustomobject]@{ Run = $res; Calls = @($after | Select-Object -Skip $seen.Count); Seconds = $sw.Elapsed.TotalSeconds }
}

# The problem with a run that MUST be a quiet success: exit 0, one valid lease document and one line feed, nothing on stderr. $null when none.
function Get-RhSuccessProblem($Run) {
  if (Test-CcSuccess $Run) { return $null }
  "The run was not a valid success: $(Format-RhRun $Run)."
}

# The canonical text of a run's document, less the members given, or $null when stdout is not a document.
function Get-RhCanonical($Run, [string[]]$Skip = @()) {
  $doc = ConvertFrom-CcJson ([string]$Run.Stdout)
  if (-not $doc) { return $null }
  foreach ($m in $Skip) { [void]$doc.Remove($m) }
  ConvertTo-CcCanonical $doc
}

# The problem with a run that MUST exit 0 with one valid document that is the one a quiet run printed ($Want, from Get-RhCanonical with the same
# $Skip), whatever it wrote to stderr. $null when none.
function Get-RhDocumentProblem($Run, [string]$Want, [string[]]$Skip = @()) {
  if ($null -eq $Run) { return 'There was no run.' }
  if ($Run.TimedOut) { return 'The command did not end within the check''s own timeout.' }
  if ($Run.ExitCode -ne 0) { return "The exit code was $($Run.ExitCode), not 0." }
  $text = [string]$Run.Stdout
  if (-not ($text.EndsWith("`n") -and -not $text.EndsWith("`n`n"))) { return 'Stdout is not one document and one line feed.' }
  if (-not (Test-ConformanceSchema -Json $text.TrimEnd("`n") -Schema 'lease.output.schema.json')) { return 'The document does not validate.' }
  if (-not $Want) { return 'Setup: the quiet run printed no document to compare with.' }
  if ((Get-RhCanonical $Run $Skip) -cne $Want) { return 'The document is not the one a quiet run prints.' }
  $null
}

# The problem with a run whose stderr MUST be exactly the one warning line of B6, with this command and this reason. $null when none.
function Get-RhWarningProblem($Run, [string]$Sub, [string]$Why) {
  if ($null -eq $Run) { return 'There was no run.' }
  $want = Get-RhWarning $Sub $Why
  $got = [string]$Run.Stderr
  if ($got -ceq $want) { return $null }
  if ($got -eq '') { return 'There is no warning on stderr.' }
  "Stderr is not exactly the one warning line: it is $($got.Length) characters and the line is $($want.Length)."
}

# The problem with a quiet stand-in's calls of one command: exactly one, with these arguments, AGENTSPACE_NESTED and AGENTSPACE_NO_PROOF
# both undefined. $null when none.
function Get-RhCallsProblem($Calls, [string]$Alias, [switch]$Windows) {
  if ($Calls.Count -ne 1) { return "The stand-in was started $($Calls.Count) time(s), not once." }
  if ((Get-RhArgumentText $Calls[0].Arguments) -cne (Get-RhArguments $Alias -Windows:$Windows)) {
    $last = if ($Windows) { 'the one argument that runs the host''s stamp program' } else { 'true' }
    return "The ssh was given other arguments than -o BatchMode=yes -o ClearAllForwardings=yes, the lease's host alias and $last."
  }
  $null
}

# The folder the harness keeps its ssh stand-ins in, and a file in it.
function Get-RhDir($Lab) { Split-Path -Parent (Get-ConformanceSshTripwirePath -ConformanceHome $Lab) }

# A stand-in that waits, bounded at about 60 seconds, for ssh-<Tag>-go.txt to exist, and then exits 0. It records its call first.
function New-RhWaiter([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Tag) {
  New-ConformanceSshStandIn -ConformanceHome $Lab -Name $Tag -Body @(
    'set "Waited=0"', ':waitloop', "if exist `"%~dp0ssh-$Tag-go.txt`" exit /b 0", 'if %Waited% geq 60 exit /b 0', 'set /a Waited+=1', 'ping -n 2 127.0.0.1 >nul', 'goto waitloop')
}

# A stand-in that hangs for ten minutes in a child process of its own: it starts pwsh on a script that records its own process ID and start
# time, together, in ssh-<Tag>-child.txt beside it, and then sleeps. The stand-in is a cmd.exe, so the tree is the CLI, cmd.exe and pwsh.
function New-RhHang([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Tag) {
  $dir = Get-RhDir $Lab
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $Lab -Path $dir) | Out-Null
  $childText = @(
    '$self = Get-Process -Id $PID',
    '[IO.File]::WriteAllText((Join-Path $PSScriptRoot ''ssh-@TAG@-child.txt''), ("$PID " + $self.StartTime.ToFileTimeUtc()))',
    'Start-Sleep -Seconds 600') -join "`n"
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $Lab -Path (Join-Path $dir "ssh-$Tag-child.ps1")), [Text.UTF8Encoding]::new($false).GetBytes($childText.Replace('@TAG@', $Tag) + "`n"))
  $pwshExe = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
  New-ConformanceSshStandIn -ConformanceHome $Lab -Name $Tag -Body @("`"$pwshExe`" -NoProfile -NonInteractive -File `"%~dp0ssh-$Tag-child.ps1`"", 'exit /b 0')
}

# The problem with the child process a hang stand-in started: it MUST have been started, and MUST be gone, found by its process ID and its
# start time together (a process ID alone can be reused). A child still alive is ended here, since this check started it. $null when none.
function Get-RhChildProblem($Lab, [string]$Tag) {
  $file = Join-Path (Get-RhDir $Lab) "ssh-$Tag-child.txt"
  if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { return 'The stand-in never started its child process, so there was none to end.' }
  $parts = ([IO.File]::ReadAllText($file)).Trim() -split ' '
  if ($parts.Count -ne 2 -or $parts[0] -cnotmatch '\A[0-9]+\z' -or $parts[1] -cnotmatch '\A[0-9]+\z') { return 'The child''s record is not a process ID and a start time.' }
  $childId = [int]$parts[0]
  $childStart = [long]$parts[1]
  $alive = $false
  try {
    $child = [Diagnostics.Process]::GetProcessById($childId)
    $null = $child.Handle
    try { $alive = ($child.StartTime.ToFileTimeUtc() -eq $childStart) } catch { $alive = $false }
    if ($alive) { try { $child.Kill($true) } catch { } }
  } catch { $alive = $false }
  if ($alive) { return 'The stand-in''s child process was still running after the command ended.' }
  $null
}

# Starts `agentspace lease <Arguments>` as a background job (a runspace of its own, as test-lease-concurrency.ps1 does) with the check's ProxyCommand
# and the environment given, and a harness timeout of $TimeoutSeconds. The job's result holds ExitCode, Stdout, Stderr, TimedOut and Seconds.
function Start-RhCli {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string[]]$Arguments, [hashtable]$EnvVars = @{}, [int]$TimeoutSeconds = 240)
  $hp = $script:RhHarness
  $proxyCommand = $script:CcProxy
  @(1) | ForEach-Object -ThrottleLimit 1 -AsJob -Parallel {
    $harness = $using:hp
    . $harness
    $labObj = $using:Lab
    $argv = $using:Arguments
    $extra = $using:EnvVars
    $limit = $using:TimeoutSeconds
    $proxy = $using:proxyCommand
    [void](Assert-ConformancePath -ConformanceHome $labObj -Path $labObj.StateDir)
    $e = @{ AGENTSPACE_PROXY_COMMAND = $proxy }
    foreach ($k in @($extra.Keys)) { $e[$k] = $extra[$k] }
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $res = Invoke-ConformanceProgram -Variable 'AGENTSPACE_CMD' -ConformanceHome $labObj -Arguments (@('lease') + $argv) -Environment $e -TimeoutSeconds $limit
    $sw.Stop()
    [pscustomobject]@{ ExitCode = $res.ExitCode; Stdout = $res.Stdout; Stderr = $res.Stderr; TimedOut = $res.TimedOut; Seconds = $sw.Elapsed.TotalSeconds }
  }
}

# The result of a job Start-RhCli started, or $null when it gave none.
function Receive-RhCli($Job) {
  try { $got = @(Receive-Job -Job $Job -Wait) } catch { return $null }
  Remove-Job -Job $Job -Force -ErrorAction SilentlyContinue
  if ($got.Count -eq 0) { return $null }
  $got[$got.Count - 1]
}

# The problem with the lock being free while a command's ssh runs: the command runs with a waiting stand-in; once the stand-in has started, a
# second lease command that takes the lock (a touch of another lease) MUST succeed in under 20 seconds, and then the waiting one is let go and
# MUST end 0 as well. With the lock held across the ssh the second command waits for it up to 30 seconds and fails. $null when none.
function Get-RhLockProblem {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Sub, [Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)][string]$OtherId, [Parameter(Mandatory)][string]$Tag)
  $waiter = New-RhWaiter $Lab $Tag
  $goFile = Join-Path (Get-RhDir $Lab) "ssh-$Tag-go.txt"
  $job = Start-RhCli -Lab $Lab -Arguments @($Sub, $Id) -EnvVars @{ AGENTSPACE_SSH_CMD = $waiter } -TimeoutSeconds 150
  $problem = $null
  $first = $null
  try {
    $started = $false
    $deadline = [DateTime]::UtcNow.AddSeconds(60)
    while ([DateTime]::UtcNow -lt $deadline) {
      $calls = Get-ConformanceSshStandInCalls -ConformanceHome $Lab -Name $Tag
      if ($calls.Count -ge 1) { $started = $true; break }
      if ($job.State -ne 'Running') { break }
      Start-Sleep -Milliseconds 250
    }
    if (-not $started) { $problem = "The $Sub never started the ssh stand-in, so the lock could not be shown free while it ran." }
    else {
      $sw = [Diagnostics.Stopwatch]::StartNew()
      $other = Invoke-CcLease -Lab $Lab -Arguments @('touch', $OtherId)
      $sw.Stop()
      if (-not (Test-CcSuccess $other)) { $problem = "A touch of another lease did not succeed while the $Sub's ssh ran: $(Format-RhRun $other)." }
      elseif ($sw.Elapsed.TotalSeconds -ge 20) { $problem = "A touch of another lease took $([int]$sw.Elapsed.TotalSeconds) seconds while the $Sub's ssh ran, so the lock was held." }
    }
  }
  finally {
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $Lab -Path $goFile), 'go')
    $first = Receive-RhCli $job
  }
  if (-not $problem) {
    if ($null -eq $first -or $first.ExitCode -ne 0) { $problem = "The $Sub whose ssh waited did not end with exit 0." }
  }
  $problem
}

$lab = New-ConformanceHome
[void](Enable-ConformanceQuietSsh -ConformanceHome $lab)
try {
  # ---- Setup: the leases of the renew cases, made by create, and the records of the touch cases ---------------------------------------------
  $renewReady = $lab.CaReady
  $rl = $null
  $r2 = $null
  if ($renewReady) {
    $rl = New-CcReadyLease $lab 'rcase'
    $r2 = New-CcReadyLease $lab 'rcase'
  }
  Add-CcRecord $lab (New-RhRecord $idA 'ready')
  Add-CcRecord $lab (New-RhRecord $idB 'ready')
  Add-CcRecord $lab (New-RhRecord $idP 'pending')
  Add-CcRecord $lab (New-RhRecord $idW 'ready' -Platform 'windows/amd64')
  Add-CcRecord $lab (New-RhRecord $idE 'ready' -ExpiresIn -60)
  Add-CcRecord $lab (New-RhRecord $idR 'released')
  Add-CcRecord $lab (New-RhRecord $idU 'unsatisfiable')
  $aliasA = "agentspace-rhand-$($idA.Substring(0, 8))"
  $aliasW = "agentspace-rhand-$($idW.Substring(0, 8))"

  # ---- touch: a ready Linux lease starts the stand-in once, with B2's arguments ---------------------------------------------------------------
  $t1 = Invoke-RhCommand $lab 'touch' $idA
  $wantTouch = Get-RhCanonical $t1.Run
  Test-Cc "$touch`: A touch of a ready Linux lease starts the ssh stand-in exactly once, and still exits 0 with one valid document and nothing on stderr (plant rh1-touch-no-ssh)" {
    if ($t1.Calls.Count -ne 1) { return "The stand-in was started $($t1.Calls.Count) time(s), not once." }
    $p = Get-RhSuccessProblem $t1.Run
    if ($p) { return $p }
    $true
  }
  Test-Cc "$touch`: That ssh is given exactly -o BatchMode=yes -o ClearAllForwardings=yes, the lease's host alias and true, in that order and no others (plants rh1-touch-no-ssh, rh11-arguments, rh15-linux-gets-touch)" {
    $p = Get-RhCallsProblem $t1.Calls $aliasA
    if ($p) { return $p }
    $true
  }
  # A second touch, given both variables that MUST NOT reach the ssh: a nested caller's AGENTSPACE_NESTED and a read's AGENTSPACE_NO_PROOF.
  $t2 = Invoke-RhCommand $lab 'touch' $idA @{ AGENTSPACE_NESTED = '1'; AGENTSPACE_NO_PROOF = '1' }
  Test-Cc "$touch`: AGENTSPACE_NESTED is undefined in the ssh's environment, in a plain touch and in one the CLI was given it in (plant rh4-nested-left)" {
    if ($t1.Calls.Count -ne 1 -or $t2.Calls.Count -ne 1) { return "Setup: the stand-in was started $($t1.Calls.Count) and $($t2.Calls.Count) time(s), not once each." }
    if ($t1.Calls[0].Nested) { return 'AGENTSPACE_NESTED was defined in the ssh of a plain touch.' }
    if ($t2.Calls[0].Nested) { return 'AGENTSPACE_NESTED was defined in the ssh of a touch the CLI was given it in.' }
    $true
  }
  Test-Cc "$touch`: AGENTSPACE_NO_PROOF is undefined in the ssh's environment, though the CLI was given it, and the touch still exits 0 with nothing on stderr (plant rh5-no-proof-left)" {
    if ($t2.Calls.Count -ne 1) { return "Setup: the stand-in was started $($t2.Calls.Count) time(s), not once." }
    if ($t2.Calls[0].NoProof) { return 'AGENTSPACE_NO_PROOF was defined in the ssh of a touch the CLI was given it in.' }
    $p = Get-RhSuccessProblem $t2.Run
    if ($p) { return $p }
    $true
  }

  # ---- touch: the lock is free while the ssh runs ------------------------------------------------------------------------------------------
  Test-Cc "$conc`: The lease state lock is free while a touch's ssh runs: a touch of another lease succeeds in under 20 seconds, and the first ends 0 once its ssh does (plant rh3-lock-held)" {
    $p = Get-RhLockProblem -Lab $lab -Sub 'touch' -Id $idA -OtherId $idB -Tag 'waittouch'
    if ($p) { return $p }
    $true
  }

  # ---- touch: a stand-in that fails, and one that cannot be started ---------------------------------------------------------------------------
  $fail255 = New-ConformanceSshStandIn -ConformanceHome $lab -Name 'fail255' -Body @('exit /b 255')
  $noSuch = Join-Path (Get-RhDir $lab) 'ssh-no-such-program.cmd'
  $t255 = Invoke-RhCommand $lab 'touch' $idA @{ AGENTSPACE_SSH_CMD = $fail255 } -Counted 'fail255'
  Test-Cc "$touch`: A touch whose ssh exits 255 starts it once, exits 0 and prints the document a quiet run prints (plant rh7-failure-fails)" {
    if ($t255.Calls.Count -ne 1) { return "The stand-in was started $($t255.Calls.Count) time(s), not once." }
    $p = Get-RhDocumentProblem $t255.Run $wantTouch
    if ($p) { return $p }
    $true
  }
  Test-Cc "$touch`: A touch whose ssh exits 255 writes exactly one warning line to stderr, with the reason ssh exited 255 and no path, alias or ID (plant rh6-no-warning)" {
    $p = Get-RhWarningProblem $t255.Run 'touch' 'ssh exited 255'
    if ($p) { return $p }
    $true
  }
  $tNo = Invoke-RhCommand $lab 'touch' $idA @{ AGENTSPACE_SSH_CMD = $noSuch }
  Test-Cc "$touch`: A touch whose ssh cannot be started (AGENTSPACE_SSH_CMD names a path that names nothing) exits 0 and prints the document a quiet run prints (plant rh7-failure-fails)" {
    $p = Get-RhDocumentProblem $tNo.Run $wantTouch
    if ($p) { return $p }
    $true
  }
  Test-Cc "$touch`: A touch whose ssh cannot be started writes exactly one warning line to stderr, with the reason ssh could not be started (plant rh6-no-warning)" {
    $p = Get-RhWarningProblem $tNo.Run 'touch' 'ssh could not be started'
    if ($p) { return $p }
    $true
  }

  # ---- touch: a pending lease starts none ------------------------------------------------------------------------------------------------
  $tP = Invoke-RhCommand $lab 'touch' $idP
  Test-Cc "$touch`: A touch of a pending lease, which has no host alias yet, starts no ssh and exits 0 with nothing on stderr (plant rh9-pending-reached)" {
    if ($tP.Calls.Count -ne 0) { return "The stand-in was started $($tP.Calls.Count) time(s), not never." }
    $p = Get-RhSuccessProblem $tP.Run
    if ($p) { return $p }
    if ((ConvertFrom-CcJson ([string]$tP.Run.Stdout))['state'] -cne 'pending') { return 'The document is not pending.' }
    $true
  }
  # ---- touch: a ready windows/amd64 lease runs the host's stamp program, and a stamp that fails warns ------------------------------------
  $tW = Invoke-RhCommand $lab 'touch' $idW
  $wantWindows = Get-RhCanonical $tW.Run
  Test-Cc "$touch`: A touch of a ready windows/amd64 lease starts the ssh stand-in exactly once, and exits 0 with one valid document and nothing on stderr (plants rh1-touch-no-ssh, rh13-windows-left)" {
    if ($tW.Calls.Count -ne 1) { return "The stand-in was started $($tW.Calls.Count) time(s), not once." }
    $p = Get-RhSuccessProblem $tW.Run
    if ($p) { return $p }
    $true
  }
  Test-Cc "$touch`: That ssh is given exactly -o BatchMode=yes -o ClearAllForwardings=yes, the lease's host alias and the one argument that runs the host's stamp program, in that order and no others (plants rh1-touch-no-ssh, rh11-arguments, rh13-windows-left, rh14-windows-true)" {
    $p = Get-RhCallsProblem $tW.Calls $aliasW -Windows
    if ($p) { return $p }
    $true
  }
  $fail1 = New-ConformanceSshStandIn -ConformanceHome $lab -Name 'fail1' -Body @('exit /b 1')
  $tW1 = Invoke-RhCommand $lab 'touch' $idW @{ AGENTSPACE_SSH_CMD = $fail1 } -Counted 'fail1'
  Test-Cc "$touch`: A touch of a ready windows/amd64 lease whose ssh exits 1, as the host's stamp program does when it cannot stamp, starts it once, exits 0 and prints the document a quiet run prints (plants rh7-failure-fails, rh13-windows-left)" {
    if ($tW1.Calls.Count -ne 1) { return "The stand-in was started $($tW1.Calls.Count) time(s), not once." }
    $p = Get-RhDocumentProblem $tW1.Run $wantWindows
    if ($p) { return $p }
    $true
  }
  Test-Cc "$touch`: That touch writes exactly one warning line to stderr, with the reason ssh exited 1 and no path, alias or ID (plants rh6-no-warning, rh13-windows-left)" {
    $p = Get-RhWarningProblem $tW1.Run 'touch' 'ssh exited 1'
    if ($p) { return $p }
    $true
  }

  # ---- touch: a refused touch starts none ----------------------------------------------------------------------------------------------------
  $refusedTouch = [System.Collections.Generic.List[string]]::new()
  $seenRefused = (Get-ConformanceSshStandInCalls -ConformanceHome $lab -Name 'quiet').Count
  foreach ($c in @(
      @{ Line = @('touch', $idE); Exit = 4; Code = 'invalid_state'; Word = 'expired' },
      @{ Line = @('touch', $idR); Exit = 4; Code = 'invalid_state'; Word = 'released' },
      @{ Line = @('touch', $idU); Exit = 4; Code = 'invalid_state'; Word = 'unsatisfiable' },
      @{ Line = @('touch', $unknownId); Exit = 3; Code = 'not_found'; Word = 'unknown' },
      @{ Line = @('touch'); Exit = 2; Code = 'usage'; Word = 'no ID' },
      @{ Line = @('touch', $idA, '--ttl', '8h'); Exit = 2; Code = 'usage'; Word = 'a --ttl' })) {
    $run = Invoke-CcLease $lab $c.Line
    if (-not (Test-CcFailure $run $c.Exit $c.Code)) { $refusedTouch.Add("The touch with $($c.Word) was not refused as $($c.Code) (exit $($c.Exit)): $(Format-RhRun $run).") }
  }
  $refusedCalls = (Get-ConformanceSshStandInCalls -ConformanceHome $lab -Name 'quiet').Count - $seenRefused
  Test-Cc "$touch`: A touch that is refused (expired, released, unsatisfiable, unknown, no ID, a --ttl) starts no ssh (no plant: no plant of rh1 to rh15 reaches a host for a refused touch)" {
    if ($refusedTouch.Count -gt 0) { return ($refusedTouch -join ' ') }
    if ($refusedCalls -ne 0) { return "The stand-in was started $refusedCalls time(s), not never." }
    $true
  }

  # ---- renew: the same, with a ready lease made by create ------------------------------------------------------------------------------------
  $renewHang = $false
  if (-not $renewReady) {
    Write-ConformanceResult -Name "$renew`: renew of a ready Linux lease starts the ssh stand-in once, its failures, its lock and its refusals" -Status SKIPPED -Reason "No throwaway CA could be made: $($lab.CaReason)"
  }
  elseif (-not $rl.Ok -or -not $r2.Ok) {
    Write-ConformanceResult -Name "$renew`: Setup, two ready leases are made by create" -Status FAIL -Reason "create gave $(Format-RhRun $(if (-not $rl.Ok) { $rl.Run } else { $r2.Run }))."
  }
  else {
    $renewHang = $true
    $rid = [string]$rl.Doc['id']
    $ralias = [string]$rl.Doc['ssh']['host_alias']
    $rid2 = [string]$r2.Doc['id']
    $q1 = Invoke-RhCommand $lab 'renew' $rid
    $wantRenew = Get-RhCanonical $q1.Run @('expires_at')
    Test-Cc "$renew`: A renew of a ready Linux lease starts the ssh stand-in exactly once, and still exits 0 with one valid document and nothing on stderr (plant rh2-renew-no-ssh)" {
      if ($q1.Calls.Count -ne 1) { return "The stand-in was started $($q1.Calls.Count) time(s), not once." }
      $p = Get-RhSuccessProblem $q1.Run
      if ($p) { return $p }
      $true
    }
    Test-Cc "$renew`: That ssh is given exactly -o BatchMode=yes -o ClearAllForwardings=yes, the lease's host alias and true, in that order and no others (plants rh2-renew-no-ssh, rh11-arguments, rh15-linux-gets-touch)" {
      $p = Get-RhCallsProblem $q1.Calls $ralias
      if ($p) { return $p }
      $true
    }
    $q2 = Invoke-RhCommand $lab 'renew' $rid @{ AGENTSPACE_NESTED = '1'; AGENTSPACE_NO_PROOF = '1' }
    Test-Cc "$renew`: AGENTSPACE_NESTED is undefined in the ssh's environment, in a plain renew and in one the CLI was given it in (plant rh4-nested-left)" {
      if ($q1.Calls.Count -ne 1 -or $q2.Calls.Count -ne 1) { return "Setup: the stand-in was started $($q1.Calls.Count) and $($q2.Calls.Count) time(s), not once each." }
      if ($q1.Calls[0].Nested) { return 'AGENTSPACE_NESTED was defined in the ssh of a plain renew.' }
      if ($q2.Calls[0].Nested) { return 'AGENTSPACE_NESTED was defined in the ssh of a renew the CLI was given it in.' }
      $true
    }
    Test-Cc "$renew`: AGENTSPACE_NO_PROOF is undefined in the ssh's environment, though the CLI was given it, and the renew still exits 0 with nothing on stderr (plant rh5-no-proof-left)" {
      if ($q2.Calls.Count -ne 1) { return "Setup: the stand-in was started $($q2.Calls.Count) time(s), not once." }
      if ($q2.Calls[0].NoProof) { return 'AGENTSPACE_NO_PROOF was defined in the ssh of a renew the CLI was given it in.' }
      $p = Get-RhSuccessProblem $q2.Run
      if ($p) { return $p }
      $true
    }
    Test-Cc "$conc`: The lease state lock is free while a renew's ssh runs, including the stable alias's write: a touch of another lease succeeds in under 20 seconds, and the renew ends 0 once its ssh does (plant rh3-lock-held)" {
      $p = Get-RhLockProblem -Lab $lab -Sub 'renew' -Id $rid2 -OtherId $idB -Tag 'waitrenew'
      if ($p) { return $p }
      $true
    }
    $q255 = Invoke-RhCommand $lab 'renew' $rid @{ AGENTSPACE_SSH_CMD = $fail255 } -Counted 'fail255'
    Test-Cc "$renew`: A renew whose ssh exits 255 starts it once, exits 0 and prints the document a quiet run prints but for expires_at (plant rh7-failure-fails)" {
      if ($q255.Calls.Count -ne 1) { return "The stand-in was started $($q255.Calls.Count) time(s), not once." }
      $p = Get-RhDocumentProblem $q255.Run $wantRenew @('expires_at')
      if ($p) { return $p }
      $true
    }
    Test-Cc "$renew`: A renew whose ssh exits 255 writes exactly one warning line to stderr, with the reason ssh exited 255 and no path, alias or ID (plant rh6-no-warning)" {
      $p = Get-RhWarningProblem $q255.Run 'renew' 'ssh exited 255'
      if ($p) { return $p }
      $true
    }
    $qNo = Invoke-RhCommand $lab 'renew' $rid @{ AGENTSPACE_SSH_CMD = $noSuch }
    Test-Cc "$renew`: A renew whose ssh cannot be started exits 0 and prints the document a quiet run prints but for expires_at (plant rh7-failure-fails)" {
      $p = Get-RhDocumentProblem $qNo.Run $wantRenew @('expires_at')
      if ($p) { return $p }
      $true
    }
    Test-Cc "$renew`: A renew whose ssh cannot be started writes exactly one warning line to stderr, with the reason ssh could not be started (plant rh6-no-warning)" {
      $p = Get-RhWarningProblem $qNo.Run 'renew' 'ssh could not be started'
      if ($p) { return $p }
      $true
    }

    # A renew that could not write the stable alias and could not reach the host: two warning lines, the stable alias's first (B7).
    $blkProject = 'rhblk'
    [void](Add-ConformanceReadyHost -ConformanceHome $lab -Project $blkProject)
    $blkPath = Get-SaStablePath -Lab $lab -Project $blkProject -Platform 'linux/arm64'
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $lab -Path (Split-Path -Parent $blkPath)) | Out-Null
    [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $lab -Path $blkPath), [Text.UTF8Encoding]::new($false).GetBytes("# a person's own alias for this project`nHost agentspace-project.rhblk`n  User me`n"))
    $blkCreate = Invoke-CcLease $lab @('create', '--project', $blkProject, '--platform', 'linux/arm64', '--ttl', '60m', '--size', 'm')
    $blkDoc = ConvertFrom-CcJson ([string]$blkCreate.Stdout)
    $blkId = if ($blkDoc -is [hashtable] -and [string]$blkDoc['id'] -cmatch '\A[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}\z') { [string]$blkDoc['id'] } else { '' }
    $qBlk = if ($blkId) { Invoke-RhCommand $lab 'renew' $blkId @{ AGENTSPACE_SSH_CMD = $fail255 } -Counted 'fail255' } else { $null }
    Test-Cc "$renew`: A renew that could not write the stable alias and could not reach the host writes two warning lines, the stable alias's first, and still exits 0 (no plant: no plant of rh1 to rh15 changes the order of the two)" {
      if (-not $blkId) { return "Setup: the create gave $(Format-RhRun $blkCreate)." }
      if ($qBlk.Calls.Count -ne 1) { return "The stand-in was started $($qBlk.Calls.Count) time(s), not once." }
      if ($qBlk.Run.ExitCode -ne 0) { return "The exit code was $($qBlk.Run.ExitCode), not 0." }
      $want = (Get-SaWarning -Sub renew -Project $blkProject -Platform 'linux/arm64' -Why $script:SaWhyForeign) + (Get-RhWarning 'renew' 'ssh exited 255')
      if ([string]$qBlk.Run.Stderr -cne $want) { return "Stderr is not the stable alias's warning line and then the host's: it is $(([string]$qBlk.Run.Stderr).Length) characters and the two lines are $($want.Length)." }
      $true
    }

    # A refused renew starts none: an expired, a released, a pending and an unsatisfiable lease, an unknown ID, and a TTL out of range.
    $refusedRenew = [System.Collections.Generic.List[string]]::new()
    $seenRenew = (Get-ConformanceSshStandInCalls -ConformanceHome $lab -Name 'quiet').Count
    foreach ($c in @(
        @{ Line = @('renew', $idE); Exit = 4; Code = 'invalid_state'; Word = 'an expired lease' },
        @{ Line = @('renew', $idR); Exit = 4; Code = 'invalid_state'; Word = 'a released lease' },
        @{ Line = @('renew', $idP); Exit = 4; Code = 'invalid_state'; Word = 'a pending lease' },
        @{ Line = @('renew', $idU); Exit = 4; Code = 'invalid_state'; Word = 'an unsatisfiable lease' },
        @{ Line = @('renew', $unknownId); Exit = 3; Code = 'not_found'; Word = 'an unknown ID' },
        @{ Line = @('renew', $rid, '--ttl', '59s'); Exit = 2; Code = 'out_of_range'; Word = 'a TTL under a minute' })) {
      $run = Invoke-CcLease $lab $c.Line
      if (-not (Test-CcFailure $run $c.Exit $c.Code)) { $refusedRenew.Add("The renew of $($c.Word) was not refused as $($c.Code) (exit $($c.Exit)): $(Format-RhRun $run).") }
    }
    $refusedRenewCalls = (Get-ConformanceSshStandInCalls -ConformanceHome $lab -Name 'quiet').Count - $seenRenew
    Test-Cc "$renew`: A renew that is refused (expired, released, pending, unsatisfiable, unknown, a TTL out of range) starts no ssh (no plant: no plant of rh1 to rh15 reaches a host for a refused renew)" {
      if ($refusedRenew.Count -gt 0) { return ($refusedRenew -join ' ') }
      if ($refusedRenewCalls -ne 0) { return "The stand-in was started $refusedRenewCalls time(s), not never." }
      $true
    }
  }

  # ---- The hang: the bound, and the stand-in's own child process gone ------------------------------------------------------------------------
  # The touch's hang and the renew's hang run at the same time, each as a job with a harness timeout well above the bound of 90 seconds.
  $hangTouch = New-RhHang $lab 'hangtouch'
  $jobTouch = Start-RhCli -Lab $lab -Arguments @('touch', $idA) -EnvVars @{ AGENTSPACE_SSH_CMD = $hangTouch } -TimeoutSeconds 240
  $jobRenew = $null
  if ($renewHang) {
    $hangRenew = New-RhHang $lab 'hangrenew'
    $jobRenew = Start-RhCli -Lab $lab -Arguments @('renew', $rid) -EnvVars @{ AGENTSPACE_SSH_CMD = $hangRenew } -TimeoutSeconds 240
  }
  $hung = Receive-RhCli $jobTouch
  $hungRenew = if ($jobRenew) { Receive-RhCli $jobRenew } else { $null }
  $hangTouchCalls = Get-ConformanceSshStandInCalls -ConformanceHome $lab -Name 'hangtouch'
  Test-Cc "$touch`: A touch whose ssh hangs ends at the bound of 90 seconds, not before and not much after, exits 0 and prints the document a quiet run prints (plants rh8-no-bound, rh7-failure-fails)" {
    if ($null -eq $hung) { return 'The job gave no result.' }
    if ($hangTouchCalls.Count -ne 1) { return "The stand-in was started $($hangTouchCalls.Count) time(s), not once." }
    $p = Get-RhDocumentProblem $hung $wantTouch
    if ($p) { return $p }
    if ($hung.Seconds -lt 85 -or $hung.Seconds -gt 150) { return "The command took $([int]$hung.Seconds) seconds, not about 90." }
    $true
  }
  Test-Cc "$touch`: A touch whose ssh hangs writes exactly one warning line to stderr, which says that the host is still starting and to touch it again in a minute (plants rh6-no-warning, rh17-old-words)" {
    $p = Get-RhWarningProblem $hung 'touch' 'the host is still starting. Touch it again in a minute'
    if ($p) { return $p }
    $true
  }
  Test-Cc "$touch`: A touch whose ssh hangs ends the stand-in's whole tree at the bound: its own child process, found by process ID and start time together, is gone (plant rh12-tree-left)" {
    $p = Get-RhChildProblem $lab 'hangtouch'
    if ($p) { return $p }
    $true
  }
  if ($renewHang) {
    $hangRenewCalls = Get-ConformanceSshStandInCalls -ConformanceHome $lab -Name 'hangrenew'
    Test-Cc "$renew`: A renew whose ssh hangs ends at the bound of 90 seconds, not before and not much after, exits 0 and prints the document a quiet run prints but for expires_at (plants rh8-no-bound, rh7-failure-fails)" {
      if ($null -eq $hungRenew) { return 'The job gave no result.' }
      if ($hangRenewCalls.Count -ne 1) { return "The stand-in was started $($hangRenewCalls.Count) time(s), not once." }
      $p = Get-RhDocumentProblem $hungRenew $wantRenew @('expires_at')
      if ($p) { return $p }
      if ($hungRenew.Seconds -lt 85 -or $hungRenew.Seconds -gt 150) { return "The command took $([int]$hungRenew.Seconds) seconds, not about 90." }
      $true
    }
    Test-Cc "$renew`: A renew whose ssh hangs writes exactly one warning line to stderr, which says that the host is still starting and to touch it again in a minute (plants rh6-no-warning, rh17-old-words)" {
      $p = Get-RhWarningProblem $hungRenew 'renew' 'the host is still starting. Touch it again in a minute'
      if ($p) { return $p }
      $true
    }
    Test-Cc "$renew`: A renew whose ssh hangs ends the stand-in's whole tree at the bound: its own child process, found by process ID and start time together, is gone (plant rh12-tree-left)" {
      $p = Get-RhChildProblem $lab 'hangrenew'
      if ($p) { return $p }
      $true
    }
  }

  Test-Cc "$outp`: The state file validates against its schema after the run (no plant: the state crate's schema)" {
    if (Test-CcStateFile $lab) { $true } else { 'The state file does not validate.' }
  }
}
catch {
  Write-ConformanceResult -Name 'No unexpected error in test-lease-reach' -Status FAIL -Reason ("It threw: " + ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '\s+', ' '))
}
finally {
  # A child process of a hang stand-in that a failed run left behind is ended here: this check started it.
  foreach ($tag in 'hangtouch', 'hangrenew') { try { [void](Get-RhChildProblem $lab $tag) } catch { } }
  Remove-ConformanceHome -ConformanceHome $lab
}
Exit-ConformanceRun
