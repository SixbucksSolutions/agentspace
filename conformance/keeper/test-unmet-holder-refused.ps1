#Requires -Version 7
# A conformance check under D34: it drives the keeper only as a separate process, through what docs/keeper.md documents, with a stand-in for ssh (a program outside agentspace). See docs/conformance.md.
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A HOLDER THE HOST REFUSED ITS PORTS (E1.13-T01-S04, card #0514; D191 F7; docs/keeper.md, "The holder's log" and "A keeper's own lines"). A
# `grace` or `backoff` line MUST end in " reason=The host refused the board's ports." when a holder THIS keeper started is found gone, and what
# was written to its host's holder log since that holder's start holds "remote port forwarding failed for listen port". A holder the keeper
# adopted or stopped adds nothing, and nor does a log that was rotated since the start, or an earlier holder's text in it. No wait changes.
# It checks behavior that a keeper before #0514 does not have, so R1 and R1b are expected to FAIL against such a keeper.
#
# Each case runs against the program that AGENTSPACE_KEEPER_CMD names (or its default, through the harness) with the keeper's own arguments
# unchanged: <program> -SshExe <stub> -Watch ... The stand-in is conformance\keeper\ssh-refused-stub.cmd, copied into the case's own state
# folder, which the case tells what to print, and when, through files beside it (the stub's own header). The words it prints for a refusal are
# those of real ssh under ExitOnForwardFailure=yes: "Error: remote port forwarding failed for listen port 8811". No ssh is run and nothing
# connects anywhere. A holder is told to end only after the keeper has logged its `started` line. A holder found gone by the look before a pass
# gets its hold-off line at once; one gone between the look and the pass is logged `lost` first and gets it after that pass. Either is right, so
# each case reads the first `grace` or `backoff` line after the line it marked.
#
# Cases (one result line per check, each named `keeper.md#the-holders-log (R<n>): <text> (plant <id>-<name>)`, or `(no plant: <why>)`):
#   R1   A holder the keeper started prints the refusal and ends: the grace line ends in the reason, its seconds are the grace's, and the next
#        holder is still started no sooner than the grace.
#   R1b  As R1, with a backoff longer than the grace: the backoff line ends in the reason, and its seconds are the backoff's.
#   R2   It prints another error of ssh and ends: the grace line ends at host=swimcoach.
#   R3   A second keeper adopts the holder a first one started and left running; it then prints the refusal and ends: no reason.
#   R4   It prints the refusal, its log passes 1 MiB so that a pass rotates it, it prints the refusal again and ends: no reason. The first
#        refusal is near the start of the rotated file, so that a keeper that reads that file finds it however much it reads at once.
#   R5   An earlier holder's refusal is in the log before the start, and this holder ends with another error: no reason.
#   R6   A holder the keeper stops, its lease released, has printed the refusal: the grace line after the stop ends at host=swimcoach.
#
# THE PLANT TABLE. Each plant is a patch file in conformance\keeper\plants\patches\, applied to a copy of the tree, never to a worktree
# (conformance\keeper\holder-refused-plants.md). A result line carries the ids of the plants it MUST fail on.
#   kf1-refusal-unsaid        The reason is never written. R1 and R1b.
#   kf2-any-end-refused       Any text in the log since the start counts. R2 and R5.
#   kf3-adopted-read          An adopted holder's log is read from 0. R3.
#   kf4-rotation-forgotten    A rotation is not noticed, and the rotated file is read. R4.
#   kf5-from-the-beginning    The log is read from 0, not from the holder's start. R5.
#
# What it touches: the same as test-keeper.ps1 (conformance/keeper/keeper-common.ps1): a throwaway folder per case under $env:TEMP, the
# harness's child environment for it on every process, and only processes this run started, each stopped by a checked PID. The real
# %USERPROFILE%\.agentspace, ~/.ssh, ssh.exe, keeper task and box are never read, written, listed or hashed, no AWS call is made, and nothing
# here stops a process this run did not start.
#
# Output: PASS <check name>, FAIL <check name>: <reason>, SKIPPED <check name>: <reason>, then one summary line; exit 0 when every check
# passed, 1 when any failed, 2 when none failed but any was skipped.
# Run:  pwsh -NoProfile -File conformance\keeper\test-unmet-holder-refused.ps1 [-Case <wildcard>]
param([ValidateSet('None', 'Box', 'Both')][string]$Registry = 'Both', [string]$Case = '*')

$ErrorActionPreference = 'Stop'

if (-not $IsWindows) {
  Write-Output 'SKIPPED keeper.md#where-it-runs: The keeper specified is a Windows keeper; this host is not Windows.'
  Write-Output '0 passed, 0 failed, 1 skipped'
  exit 2
}

. (Join-Path $PSScriptRoot 'keeper-common.ps1')
Initialize-KeeperRegistryMode $Registry $PSCommandPath $PSBoundParameters

# Resolved before the first case, which strips AGENTSPACE_* from the environment.
$keeperCmd = Resolve-KeeperProgram
if (-not $keeperCmd -or -not (Test-Path -LiteralPath $keeperCmd -PathType Leaf)) {
  Write-ConformanceResult -Name 'keeper.md#command-line: The program that AGENTSPACE_KEEPER_CMD names exists' -Status FAIL -Reason $(if ($keeperCmd) { "$(ConvertTo-ConformanceMasked $keeperCmd) is not a file." } else { 'Neither the variable nor its default names a program.' })
  Exit-ConformanceRun
}

# The run's folder is made inside this try, with everything after it down to the closing finally, so that the
# finally removes it whatever throws (D144 C10, #0391). The lines between are not indented, to keep the diff small.
try {
Initialize-KeeperRun

$farFuture = '2099-01-01T00:00:00Z'
$grace = 15
$longBackoff = 12
$refusal = 'Error: remote port forwarding failed for listen port 8811'
$otherError = 'Connection reset by 192.0.2.1 port 22'
$refusedEnd = " host=swimcoach reason=The host refused the board's ports."
$script:caseId = ''
$script:standDir = $null

# One result, named for the spec section and the case: keeper.md#the-holders-log (R<n>): <text> (plant <id>-<name>), or (no plant: <why>).
function Add-Check([bool]$Ok, [string]$CheckText, [string[]]$Plants = @(), [string]$NoPlant = '', [string]$Why = '') {
  $tag = if ($Plants.Count -eq 1) { "(plant $($Plants[0]))" } elseif ($Plants.Count -gt 1) { "(plants $($Plants -join ', '))" } else { "(no plant: $NoPlant)" }
  $name = "keeper.md#the-holders-log ($($script:caseId)): $CheckText $tag"
  if ($Ok) { Write-ConformanceResult -Name $name -Status PASS; return }
  if (-not $Why) { $Why = 'The check did not hold.' }
  Write-ConformanceResult -Name $name -Status FAIL -Reason (ConvertTo-ConformanceMasked $Why)
}

# -Case is a wildcard on a case's ID, and it also selects the lettered parts of a case: -Case R1 selects R1 and R1b.
function Test-Selected([string]$Id) { $Id -like $Case -or $Id -like "$Case[a-z]" }

# One case: a fresh state folder and home folder, with the harness's child environment for them, a copy of the stand-in in the state
# folder, the body, and a cleanup of every process the case started, in a finally.
function Invoke-RefusedCase([string]$Id, [scriptblock]$Body) {
  if (-not (Test-Selected $Id)) { return }
  $null = New-CaseHome
  $script:caseId = $Id
  try {
    $script:standDir = Join-Path $env:AGENTSPACE_STATE_DIR 'refused'
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $runHome -Path $script:standDir) | Out-Null
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'ssh-refused-stub.cmd') -Destination (Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:standDir 'ssh-refused-stub.cmd'))
    & $Body
  } catch { Add-Check $false 'No unexpected error' -NoPlant 'an error of the check is no outcome of a plant' -Why "An error stopped the case: $($_.Exception.Message)" } finally { Stop-RunProcesses }
}

# Puts a file beside the stand-in, whole: it is written under another name and renamed into place.
function Set-StandFile([string]$Name, [string]$Content) {
  $whole = Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:standDir "$Name.tmp")
  [IO.File]::WriteAllText($whole, $Content, [Text.UTF8Encoding]::new($false))
  [IO.File]::Move($whole, (Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $script:standDir $Name)), $true)
}

# swimcoach's host's holder log, or the rotated one with -Suffix '.1', read sharing read, write and delete, as one text; '' when there is
# none or it cannot be read.
function Read-HolderLog([string]$Suffix = '') {
  $p = Join-Path $env:AGENTSPACE_STATE_DIR "board-holder-ssh.swimcoach.log$Suffix"
  if (-not (Test-Path -LiteralPath $p)) { return '' }
  try {
    $fs = [IO.File]::Open($p, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    try { [IO.StreamReader]::new($fs, [Text.UTF8Encoding]::new($false)).ReadToEnd() } finally { $fs.Dispose() }
  } catch { '' }
}

# The index of the first line after $From that matches, or -1.
function Find-LineAfter([int]$From, [string]$Pattern) {
  $log = Read-LogLines
  for ($i = $From + 1; $i -lt $log.Count; $i++) { if ($log[$i] -cmatch $Pattern) { return $i } }
  -1
}

# Waits up to -Seconds for a line after $From that matches, and gives its index, or -1.
function Wait-LineAfter([int]$From, [string]$Pattern, $KeeperProcess, [int]$Seconds = 90) {
  [void](Wait-Until { (Find-LineAfter $From $Pattern) -ge 0 } $Seconds $KeeperProcess)
  Find-LineAfter $From $Pattern
}

function Get-LineAt([int]$Index) { if ($Index -ge 0) { (Read-LogLines)[$Index] } else { '' } }

# The last lines of board-holder.log, for a reason. Read-LogLines gives its lines as one array, so it is assigned and never piped.
function Get-LogReason {
  $log = Read-LogLines
  'The log ends: ' + (($log | Select-Object -Last 3) -join ' | ')
}

# Starts a keeper over the ready lease 'a', with the stand-in as its -SshExe and passes a second apart. -FastFailureSeconds is far off, so a
# holder that ends is unproven: with the default timing the wait after it is the release grace (15), which a backoff of 1 second is told apart
# from; R1b gives it the other way round.
function Start-RefusedKeeper([string]$Tag = 'watch', [int]$GraceSeconds = $grace, [int]$BackoffSeconds = 1) {
  Start-Watch @('-IntervalSeconds', '1', '-MaxPasses', '400', '-BackoffBaseSeconds', "$BackoffSeconds", '-BackoffMaxSeconds', "$BackoffSeconds",
    '-FastFailureSeconds', '600', '-ReleaseGraceSeconds', "$GraceSeconds") (Join-Path $script:standDir 'ssh-refused-stub.cmd') -Tag $Tag
}

# Writes the ready lease, starts a keeper and waits for its `started` line. Gives the keeper's process, that line's index and the holder's
# record, which also makes the holder one of the run's roots; $null, with a FAIL line, when no holder was started.
function Start-HeldHolder([int]$GraceSeconds = $grace, [int]$BackoffSeconds = 1) {
  Write-Leases @((New-ReadyRecord 'a' $farFuture))
  $p = Start-RefusedKeeper 'watch' $GraceSeconds $BackoffSeconds
  $started = Wait-LineAfter -1 ' started ' $p 60
  if ($started -lt 0) {
    Add-Check $false 'The keeper starts a holder for the ready lease' -NoPlant 'the case''s setup' -Why "No started line appeared, because the keeper ended or 60 seconds passed. $(Get-LogReason)"
    return $null
  }
  [pscustomobject]@{ Process = $p; Index = $started; Record = (Read-Record) }
}

# The holder's end as the keeper saw it: the first hold-off line after $From. It is $Kind (grace or backoff) with $Want seconds less
# rounding, with or without a reason. Gives the line's index, or -1.
function Test-HoldOff($KeeperProcess, [int]$From, [string]$Kind, [int]$Want) {
  $i = Wait-LineAfter $From ' (grace|backoff) seconds=' $KeeperProcess
  $line = Get-LineAt $i
  $m = [regex]::Match($line, "\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ $Kind seconds=(\d+) host=swimcoach( reason=.*)?\z")
  Add-Check ($m.Success -and [int]$m.Groups[1].Value -ge ($Want - 2) -and [int]$m.Groups[1].Value -le $Want) "The first hold-off line after the holder's end is ""$Kind seconds=$Want host=swimcoach"" less rounding, whatever its reason" -NoPlant 'no plant of the table changes a wait' -Why "The line is '$line'."
  $i
}

function Test-Refused([int]$Index, [string[]]$Plants) {
  $line = Get-LineAt $Index
  Add-Check ($Index -ge 0 -and $line.EndsWith($refusedEnd, [StringComparison]::Ordinal)) "That line ends in$refusedEnd" -Plants $Plants -Why "The line is '$line'."
}

function Test-NoReason([int]$Index, [string[]]$Plants = @(), [string]$NoPlant = '') {
  $line = Get-LineAt $Index
  Add-Check ($Index -ge 0 -and $line -cmatch ' host=swimcoach\z') 'That line ends at host=swimcoach, with no reason' -Plants $Plants -NoPlant $NoPlant -Why "The line is '$line'."
}

# The next holder still waits the hold-off: the next `started` line comes no sooner than $Want seconds, less rounding, after the hold-off line.
function Test-NextStart($KeeperProcess, [int]$Index, [int]$Want) {
  $next = if ($Index -ge 0) { Wait-LineAfter $Index ' started ' $KeeperProcess ($Want + 60) } else { -1 }
  $gap = if ($next -ge 0) { ((Get-LogTime (Get-LineAt $next)) - (Get-LogTime (Get-LineAt $Index))).TotalSeconds } else { -1 }
  Add-Check ($next -ge 0 -and $gap -ge ($Want - 2)) "The next holder is started no sooner than $Want seconds, less rounding, after that line" -NoPlant 'no plant of the table changes a wait' -Why $(if ($next -ge 0) { "It was started $([Math]::Round($gap, 1)) seconds after the line." } else { 'No holder was started within the wait and a minute more.' })
}

function Test-LogHolds([string]$Suffix, [string]$Text, [string]$What) {
  Add-Check ((Read-HolderLog $Suffix).Contains($Text)) $What -NoPlant 'the case''s setup' -Why "board-holder-ssh.swimcoach.log$Suffix does not hold it."
}

  # R1. A holder the keeper started is refused its ports and ends: a grace line with the reason, and the grace is waited as before.
  Invoke-RefusedCase 'R1' {
    $h = Start-HeldHolder
    if (-not $h) { return }
    Set-StandFile 'say.txt' "$refusal`r`n"
    $i = Test-HoldOff $h.Process $h.Index 'grace' $grace
    Test-LogHolds '' $refusal 'The refusal reached the holder''s log'
    Test-Refused $i @('kf1-refusal-unsaid')
    Test-NextStart $h.Process $i $grace
  }

  # R1b. The same with a backoff longer than the grace: the line is a backoff line, and carries the reason as well.
  Invoke-RefusedCase 'R1b' {
    $h = Start-HeldHolder -GraceSeconds 1 -BackoffSeconds $longBackoff
    if (-not $h) { return }
    Set-StandFile 'say.txt' "$refusal`r`n"
    $i = Test-HoldOff $h.Process $h.Index 'backoff' $longBackoff
    Test-LogHolds '' $refusal 'The refusal reached the holder''s log'
    Test-Refused $i @('kf1-refusal-unsaid')
    Test-NextStart $h.Process $i $longBackoff
  }

  # R2. Another error of ssh is not the refusal.
  Invoke-RefusedCase 'R2' {
    $h = Start-HeldHolder
    if (-not $h) { return }
    Set-StandFile 'say.txt' "$otherError`r`n"
    $i = Test-HoldOff $h.Process $h.Index 'grace' $grace
    Test-LogHolds '' $otherError 'The other error reached the holder''s log'
    Test-NoReason $i @('kf2-any-end-refused')
  }

  # R3. An adopted holder adds nothing, since the keeper did not start it and does not know where its part of the log begins.
  Invoke-RefusedCase 'R3' {
    $h = Start-HeldHolder
    if (-not $h) { return }
    $killed = Stop-KeeperOnly $h.Process
    $gone = $h.Process.WaitForExit(30000)
    Add-Check ($killed -and $gone -and $h.Record -and (Test-RecordAlive $h.Record)) 'The first keeper is killed and its holder runs on' -NoPlant 'the case''s setup' -Why "Killed: $killed; ended: $gone."
    $from = (Read-LogLines).Count - 1
    $p2 = Start-RefusedKeeper 'second'
    $holderPid = if ($h.Record) { [int]$h.Record['pid'] } else { -1 }
    $kept = Wait-LineAfter $from ' kept ' $p2 60
    Add-Check ($kept -ge 0 -and (Test-LogLine (Get-LineAt $kept) 'kept' (Get-TestId 'a') (Get-TestAlias 'a') $holderPid)) 'The second keeper adopts the holder: its pass logs kept for it' -NoPlant 'the case''s setup' -Why "The line is '$(Get-LineAt $kept)'."
    if ($kept -lt 0) { return }
    Set-StandFile 'say.txt' "$refusal`r`n"
    $i = Test-HoldOff $p2 $kept 'grace' $grace
    Test-LogHolds '' $refusal 'The refusal reached the holder''s log'
    Test-NoReason $i @('kf3-adopted-read')
  }

  # R4. A log rotated since the start adds nothing: the holder keeps writing to the renamed file (keeper.md, The holder's log).
  Invoke-RefusedCase 'R4' {
    # 1.2 MB of lines that hold no word of a refusal.
    Set-StandFile 'big.txt' (("x" * 98 + "`r`n") * 12000)
    $h = Start-HeldHolder
    if (-not $h) { return }
    Set-StandFile 'note.txt' "$refusal`r`n"
    $noted = Wait-Until { (Read-HolderLog).Contains($refusal) } 60 $h.Process
    Add-Check $noted 'The refusal reaches the holder''s log while the holder runs' -NoPlant 'the case''s setup' -Why 'The log did not hold it within 60 seconds.'
    if (-not $noted) { return }
    Set-StandFile 'flood.txt' "flood`r`n"
    $rotated = Wait-LineAfter $h.Index ' rotated lease=- alias=- pid=- host=swimcoach\z' $h.Process 90
    Add-Check ($rotated -ge 0) 'A pass rotates the log while the holder runs' -NoPlant 'the case''s setup' -Why (Get-LogReason)
    if ($rotated -lt 0) { return }
    Set-StandFile 'say.txt' "$refusal`r`n"
    $i = Test-HoldOff $h.Process $h.Index 'grace' $grace
    $old = [IO.FileInfo]::new((Join-Path $env:AGENTSPACE_STATE_DIR 'board-holder-ssh.swimcoach.log.1'))
    $refusals = [regex]::Matches((Read-HolderLog '.1'), [regex]::Escape($refusal)).Count
    Add-Check ($old.Exists -and $old.Length -gt 1MB -and $refusals -ge 2) 'Both refusals are in board-holder-ssh.swimcoach.log.1, which is over 1 MiB: the holder wrote on in the renamed file' -NoPlant 'the case''s setup' -Why "The file exists: $($old.Exists); refusals in it: $refusals."
    Test-NoReason $i @('kf4-rotation-forgotten')
  }

  # R5. An earlier holder's refusal, already in the log at the start, does not count.
  Invoke-RefusedCase 'R5' {
    $earlier = "stub-started earlier`r`n$refusal`r`n"
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $env:AGENTSPACE_STATE_DIR 'board-holder-ssh.swimcoach.log')), $earlier, [Text.UTF8Encoding]::new($false))
    $h = Start-HeldHolder
    if (-not $h) { return }
    Set-StandFile 'say.txt' "$otherError`r`n"
    $i = Test-HoldOff $h.Process $h.Index 'grace' $grace
    $text = Read-HolderLog
    Add-Check ($text.StartsWith($earlier, [StringComparison]::Ordinal) -and $text.Contains($otherError)) 'The holder appended to the log that holds the earlier refusal' -NoPlant 'the case''s setup' -Why 'The log does not start with the earlier text, or does not hold this holder''s error.'
    Test-NoReason $i @('kf2-any-end-refused', 'kf5-from-the-beginning')
  }

  # R6. A holder the keeper stopped is not one found gone, so its stop's grace carries no reason, whatever it had written.
  Invoke-RefusedCase 'R6' {
    $h = Start-HeldHolder
    if (-not $h) { return }
    Set-StandFile 'note.txt' "$refusal`r`n"
    $noted = Wait-Until { (Read-HolderLog).Contains($refusal) } 60 $h.Process
    Add-Check $noted 'The refusal reaches the holder''s log while the holder runs' -NoPlant 'the case''s setup' -Why 'The log did not hold it within 60 seconds.'
    if (-not $noted) { return }
    Write-Leases @((New-ReleasedRecord 'a' $farFuture))
    $stopped = Wait-LineAfter $h.Index ' stopped ' $h.Process 60
    Add-Check ($stopped -ge 0) 'The keeper stops the holder of the released lease' -NoPlant 'the case''s setup' -Why (Get-LogReason)
    if ($stopped -lt 0) { return }
    $i = Test-HoldOff $h.Process $stopped 'grace' $grace
    Test-NoReason $i -NoPlant 'no plant of the table adds a reason to a stop'
  }
} finally {
  try {
    Restore-CaseEnvironment
    Stop-RunProcesses
    $leftBehind = @(Get-RunProcesses).Count
  } finally {
    # The run's folder goes whatever the steps above threw, and a throw from them still fails the file after it.
    Remove-KeeperRunHome
  }
}

if ($leftBehind -eq 0) { Write-ConformanceResult -Name 'keeper.md#checking-the-keeper: The run leaves no process behind (no plant: the cleanup is the harness''s)' -Status PASS }
else { Write-ConformanceResult -Name 'keeper.md#checking-the-keeper: The run leaves no process behind (no plant: the cleanup is the harness''s)' -Status FAIL -Reason "$leftBehind process(es) of this run were still running after the cleanup." }
$lp = Get-LogLineProblems
if ($lp.Checked -gt 0) { Write-ConformanceResult -Name "keeper.md#log-lines: Every line of swimcoach's host's turn and its hold-offs ends in host=swimcoach, and no skipped line carries a host= field (no plant: none of this file's plants edits the host field)" -Status $(if ($lp.Problems.Count) { 'FAIL' } else { 'PASS' }) -Reason (ConvertTo-ConformanceMasked ($lp.Problems -join ' ')) }
# The count line of D144 C11 (keeper-common.ps1, Write-CaseLeftoverCount), once, before the summary line.
Write-CaseLeftoverCount
Exit-ConformanceRun
