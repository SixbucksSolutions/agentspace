# The proof of scripts\live\observe-once.ps1 (docs/architect.md, "Live checks on Terry's laptop and the
# box": a change to the live kit keeps its proof passing). Process tool, not product (D28).
#
# RFC 2119 keywords; the capitals are load-bearing.
#
# Usage: pwsh -NoProfile -File scripts\live\observe-proof.ps1 -Out <folder under target\> [-Plant]
#
# It runs the observer against a stand-in operator that answers a fixed sequence of `status -All`
# reports, and checks status.log, edges.log, hours.json and the exit codes against what the sequence
# MUST give. No AWS call and no real program is run. With -Plant, the stand-in's third report names
# the host `running` where the sequence wants `stopped`, so the proof MUST fail: run it both ways
# before believing a pass. It prints `PASS <check>` or `FAIL <check>: <why>` lines and a count, and
# exits 0 only when every check passed.
#
# Phases 4 to 6 (D147 E4, #0406) plant a read whose .start is gone (the stand-in operator removes it
# while wrap.ps1 runs it), whose .exit is gone, and whose both are gone (a stand-in wrapper, given to
# observe-once through its -Wrap seam, writes no .exit), and check that each is reported missing: a
# FAIL line in status.log naming the file, exit code 1, no throw and no run still going. Phases 7 and
# 8 plant a read whose .exit is unreadable (empty, and `exit=abc`) and one whose .start is unreadable
# (no start_utc line, and `start_utc=garbage`), and check that each is a FAIL read that names
# `exit=unreadable` or `start=unreadable`, exits 1, and writes no edge, hours or state file. With
# -Plant the stand-ins leave the files in place and good, so every check of phases 4 to 8 MUST fail
# too.
param(
  [Parameter(Mandatory)][string]$Out,
  [switch]$Plant
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

if (Test-Path -LiteralPath $Out) { throw "The proof's folder already exists; give a new one: $(Split-Path -Leaf $Out)" }
New-Item -ItemType Directory -Path $Out | Out-Null
$dir = (Resolve-Path -LiteralPath $Out).Path
$obsDir = Join-Path $dir 'obs'
$seqFile = Join-Path $dir 'sequence.txt'

# The reports, one a read. Read 3 is the one -Plant changes.
$third = if ($Plant) { 'running' } else { 'stopped' }
$reports = @(
  @('stopped', 'stopped'),
  @('running', 'stopped'),
  @($third, 'running'),
  @('stopped', 'stopped')
)
$standIn = Join-Path $dir 'planted-operator.ps1'
Set-Content -LiteralPath $standIn -Value @'
$seq = Join-Path $PSScriptRoot 'sequence.txt'
$n = if (Test-Path -LiteralPath $seq) { [int](Get-Content -LiteralPath $seq) } else { 0 }
Set-Content -LiteralPath $seq -Value ($n + 1)
$reports = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'reports.json') -Raw | ConvertFrom-Json
$r = $reports[$n]
# The real program prints status -All to stderr (operator.md, status), so the stand-in does too.
[Console]::Error.WriteLine("Host      agentspace.linux-amd64 (agentspace-linux-amd64-host-agentspace), ready")
[Console]::Error.WriteLine("Platform  linux/amd64")
[Console]::Error.WriteLine("Instance  i-0123456789abcdef0")
[Console]::Error.WriteLine("State     $($r[0])")
[Console]::Error.WriteLine("Type      m8a.xlarge")
[Console]::Error.WriteLine("Leases    0 live")
[Console]::Error.WriteLine("Host      agentspace.windows-amd64 (agentspace-windows-amd64-host-agentspace), ready")
[Console]::Error.WriteLine("Platform  windows/amd64")
[Console]::Error.WriteLine("Instance  i-0fedcba9876543210")
[Console]::Error.WriteLine("State     $($r[1])")
[Console]::Error.WriteLine("Type      m8a.xlarge")
[Console]::Error.WriteLine("Leases    0 live")
exit 0
'@
Set-Content -LiteralPath (Join-Path $dir 'reports.json') -Value (ConvertTo-Json -InputObject $reports -Depth 3)

$pass = 0; $fail = 0
function Write-ProofCheck([bool]$Ok, [string]$Check, [string]$Why) {
  if ($Ok) { Write-Output "PASS $Check"; $script:pass++ } else { Write-Output "FAIL ${Check}: $Why"; $script:fail++ }
}

$codes = @()
for ($i = 1; $i -le 4; $i++) {
  if ($i -eq 4) { New-Item -ItemType File -Path (Join-Path $obsDir 'stop') -Force | Out-Null }
  & pwsh -NoProfile -NonInteractive -File (Join-Path $PSScriptRoot 'observe-once.ps1') -Out $obsDir -Operator $standIn | Out-Null
  $codes += $LASTEXITCODE
  if ($i -lt 4) { Start-Sleep -Seconds 1 }
}

Write-ProofCheck (($codes -join ',') -eq '0,0,0,3') 'The exit codes are 0, 0, 0, then 3 once the stop file exists and every host is stopped' "They were $($codes -join ',')."
$status = @(Get-Content -LiteralPath (Join-Path $obsDir 'status.log'))
Write-ProofCheck ($status.Count -eq 4 -and @($status | Where-Object { $_ -match ' PASS exit=0 ' }).Count -eq 4) 'status.log holds 4 lines, each PASS exit=0' "It holds $($status.Count) lines."
$edges = @(Get-Content -LiteralPath (Join-Path $obsDir 'edges.log'))
$wantEdges = @(
  'agentspace.linux-amd64 unseen -> stopped', 'agentspace.windows-amd64 unseen -> stopped',
  'agentspace.linux-amd64 stopped -> running',
  'agentspace.linux-amd64 running -> stopped', 'agentspace.windows-amd64 stopped -> running',
  'agentspace.windows-amd64 running -> stopped'
)
$gotEdges = @($edges | ForEach-Object { ($_ -split ' ', 3)[2] -replace ' type=\S+$', '' })
Write-ProofCheck (($gotEdges -join '|') -eq ($wantEdges -join '|')) 'edges.log holds the six edges, in order' "It holds: $($gotEdges -join ' | ')"
$hours = @(Get-Content -LiteralPath (Join-Path $obsDir 'hours.json') -Raw | ConvertFrom-Json -DateKind String)
$closed = @($hours | Where-Object { $_.end_utc }).Count
Write-ProofCheck ($hours.Count -eq 2 -and $closed -eq 2) 'hours.json holds two intervals, one a host, both closed' "It holds $($hours.Count), $closed closed."
$planted = Get-Content -LiteralPath (Join-Path $obsDir 'reads\401-status-0001.masked.txt') -Raw
Write-ProofCheck ($planted -notmatch 'i-0123456789abcdef0') 'The read''s masked file holds no instance ID' 'The planted instance ID is in the masked file.'

# Phase 2 (v0.12-T07): a host retired (D104) leaves status -All, and a new host of the same name may
# come back. Its interval MUST close at the first read that does not name it, and the new host's open
# a new one. The stand-in omits the windows host when its state is `absent`.
$obs2 = Join-Path $dir 'obs-retire'
$standIn2 = Join-Path $dir 'planted-operator-retire.ps1'
Set-Content -LiteralPath $standIn2 -Value @'
$seq = Join-Path $PSScriptRoot 'sequence-retire.txt'
$n = if (Test-Path -LiteralPath $seq) { [int](Get-Content -LiteralPath $seq) } else { 0 }
Set-Content -LiteralPath $seq -Value ($n + 1)
$r = (Get-Content -LiteralPath (Join-Path $PSScriptRoot 'reports-retire.json') -Raw | ConvertFrom-Json)[$n]
[Console]::Error.WriteLine("Host      agentspace.linux-amd64 (agentspace-linux-amd64-host-agentspace), ready")
[Console]::Error.WriteLine("State     $($r[0])")
[Console]::Error.WriteLine("Type      m8a.xlarge")
if ($r[1] -ne 'absent') {
  [Console]::Error.WriteLine("Host      agentspace.windows-amd64 (agentspace-windows-amd64-host-agentspace), ready")
  [Console]::Error.WriteLine("State     $($r[1])")
  [Console]::Error.WriteLine("Type      m8a.xlarge")
}
exit 0
'@
# With -Plant the windows host is never absent, so its first interval never closes at the gap.
$gap = if ($Plant) { 'running' } else { 'absent' }
$reports2 = @(@('stopped', 'running'), @('stopped', $gap), @('stopped', 'running'), @('stopped', 'stopped'))
Set-Content -LiteralPath (Join-Path $dir 'reports-retire.json') -Value (ConvertTo-Json -InputObject $reports2 -Depth 3)
for ($i = 1; $i -le 4; $i++) {
  & pwsh -NoProfile -NonInteractive -File (Join-Path $PSScriptRoot 'observe-once.ps1') -Out $obs2 -Operator $standIn2 | Out-Null
  if ($i -lt 4) { Start-Sleep -Seconds 1 }
}
$edges2 = @(Get-Content -LiteralPath (Join-Path $obs2 'edges.log') | ForEach-Object { ($_ -split ' ', 3)[2] -replace ' type=\S+$', '' })
Write-ProofCheck ($edges2 -contains 'agentspace.windows-amd64 running -> absent' -and $edges2 -contains 'agentspace.windows-amd64 absent -> running') 'A retired host''s edge goes to absent, and a new host of its name comes back from absent' "Edges: $($edges2 -join ' | ')"
$hours2 = @(Get-Content -LiteralPath (Join-Path $obs2 'hours.json') -Raw | ConvertFrom-Json -DateKind String | Where-Object { $_.host -eq 'agentspace.windows-amd64' })
Write-ProofCheck ($hours2.Count -eq 2 -and @($hours2 | Where-Object { $_.end_utc }).Count -eq 2) 'The retired host''s interval closes at the gap, and the new host''s is its own, both closed' "It holds $($hours2.Count) windows intervals, $(@($hours2 | Where-Object { $_.end_utc }).Count) closed."

# Phase 3 (v1.0, 2026-11-29): a resize whose stop and start fall between two reads shows only as a
# type change on a host that reads `running` both times. It MUST be an edge. With -Plant the type
# never changes, so no such edge is written and the check fails.
$obs3 = Join-Path $dir 'obs-resize'
$standIn3 = Join-Path $dir 'planted-operator-resize.ps1'
Set-Content -LiteralPath $standIn3 -Value @'
$seq = Join-Path $PSScriptRoot 'sequence-resize.txt'
$n = if (Test-Path -LiteralPath $seq) { [int](Get-Content -LiteralPath $seq) } else { 0 }
Set-Content -LiteralPath $seq -Value ($n + 1)
$t = (Get-Content -LiteralPath (Join-Path $PSScriptRoot 'reports-resize.json') -Raw | ConvertFrom-Json)[$n]
[Console]::Error.WriteLine("Host      agentspace (agentspace-host-agentspace), ready")
[Console]::Error.WriteLine("State     running")
[Console]::Error.WriteLine("Type      $t")
exit 0
'@
$second = if ($Plant) { 'm9g.xlarge' } else { 'm9g.2xlarge' }
Set-Content -LiteralPath (Join-Path $dir 'reports-resize.json') -Value (ConvertTo-Json -InputObject @('m9g.xlarge', $second, $second) -Depth 2)
for ($i = 1; $i -le 3; $i++) {
  & pwsh -NoProfile -NonInteractive -File (Join-Path $PSScriptRoot 'observe-once.ps1') -Out $obs3 -Operator $standIn3 | Out-Null
  if ($i -lt 3) { Start-Sleep -Seconds 1 }
}
$edges3 = @(Get-Content -LiteralPath (Join-Path $obs3 'edges.log') | ForEach-Object { ($_ -split ' ', 3)[2] })
Write-ProofCheck ($edges3.Count -eq 2 -and $edges3[1] -eq 'agentspace running -> running type=m9g.2xlarge was=m9g.xlarge') 'A type change on a host that stays running is one edge, naming both types' "Edges: $($edges3 -join ' | ')"

# Phases 4 to 6 (v1.4-T04-S04, D147 E4, #0406): a read whose .start or .exit is gone MUST be reported
# missing, as a FAIL read that names the file, exit code 1, and never a throw or a run still going.
# With -Plant the stand-ins leave the files in place, so each read PASSes and the checks fail.
function Invoke-ProofObserve([string]$ObsDir, [string]$Operator, [string]$Wrapper) {
  $argList = @('-NoProfile', '-NonInteractive', '-File', (Join-Path $PSScriptRoot 'observe-once.ps1'), '-Out', $ObsDir, '-Operator', $Operator)
  if ($Wrapper) { $argList += @('-Wrap', $Wrapper) }
  $text = (& pwsh @argList 2>&1 | Out-String)
  return [pscustomobject]@{ Code = $LASTEXITCODE; Text = $text }
}
function Read-ProofLines([string]$Path) {
  if (Test-Path -LiteralPath $Path -PathType Leaf) { return @(Get-Content -LiteralPath $Path) }
  return @()
}
# status.log holds only host names, states, types, times and counts, so a failure prints its lines.
function Format-ProofLog([string[]]$Lines) {
  return "status.log holds $($Lines.Count) lines: " + ($Lines -join ' / ')
}
# True when a status line's utc is the observer's own clock, within 5 minutes of now.
function Test-ProofClock([string]$Line) {
  if ($Line -match '^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ) \d{1,2}:\d\d:\d\d(am|pm) ') {
    $t = [DateTime]::Parse($Matches[1], [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AdjustToUniversal -bor [Globalization.DateTimeStyles]::AssumeUniversal)
    return [Math]::Abs(([DateTime]::UtcNow - $t).TotalSeconds) -lt 300
  }
  return $false
}
$stderrHosts = @'
[Console]::Error.WriteLine("Host      agentspace.linux-amd64 (agentspace-linux-amd64-host-agentspace), ready")
[Console]::Error.WriteLine("State     stopped")
[Console]::Error.WriteLine("Type      m8a.xlarge")
'@

# Phase 4: the stand-in operator runs inside wrap.ps1, after .start is written, and removes the
# read's .start. The reads folder and the read's name are known: obs-nostart\reads, 401-status-0001.
$obs4 = Join-Path $dir 'obs-nostart'
$standIn4 = Join-Path $dir 'planted-operator-nostart.ps1'
$removeLine = if ($Plant) { '' } else { 'Remove-Item -LiteralPath (Join-Path $PSScriptRoot ''obs-nostart\reads\401-status-0001.start'') -Force' }
Set-Content -LiteralPath $standIn4 -Value ($removeLine + "`n" + $stderrHosts + "`nexit 0`n")
$r4 = Invoke-ProofObserve $obs4 $standIn4 $null
$log4 = @(Read-ProofLines (Join-Path $obs4 'status.log'))
$line4 = if ($log4.Count -eq 1) { $log4[0] } else { '' }
Write-ProofCheck ($r4.Code -eq 1) 'A read whose .start is missing exits 1' "It exited $($r4.Code)."
Write-ProofCheck ($log4.Count -eq 1 -and $line4 -match '^\S+ \S+ FAIL exit=0 start=missing agentspace\.linux-amd64=stopped/') 'A read whose .start is missing writes one FAIL line in status.log that names start=missing' (Format-ProofLog $log4)
Write-ProofCheck ($r4.Text -match '; FAIL \(\.start missing\)' -and $r4.Text -notmatch 'running') 'A read whose .start is missing prints FAIL (.start missing), and does not report a run' 'The printed line lacks FAIL (.start missing), or reports a run.'
Write-ProofCheck ($line4 -match ' start=missing ' -and (Test-ProofClock $line4)) 'A read whose .start is missing carries the observer''s own clock in its utc and local fields, marked start=missing' "The line is not marked start=missing with the observer's clock: $line4"
Write-ProofCheck (-not (Test-Path -LiteralPath (Join-Path $obs4 'edges.log')) -and -not (Test-Path -LiteralPath (Join-Path $obs4 'hours.json')) -and -not (Test-Path -LiteralPath (Join-Path $obs4 'observer-state.json'))) 'A read whose .start is missing writes no edge, no hours and no state' 'An edges.log, hours.json or observer-state.json exists.'

# Phases 5 and 6: a stand-in wrapper (observe-once's -Wrap seam) writes .start, .out and .err and no
# .exit (phase 5), or .out and .err alone (phase 6). The real wrapper writes .exit last, so the seam
# is the only way to leave it out.
$wrapTemplate = @'
param([string]$Out, [string]$Name, [string]$Command, [string]$Script)
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$base = Join-Path (Resolve-Path -LiteralPath $Out).Path $Name
if (@@START@@) { Set-Content -LiteralPath ($base + '.start') -Value @('start_utc=2026-01-01T00:00:00Z', 'start_local=12:00:00am', 'error_mode=0x8001') }
Set-Content -LiteralPath ($base + '.out') -Value ''
Set-Content -LiteralPath ($base + '.err') -Value @('Host      agentspace.linux-amd64 (agentspace-linux-amd64-host-agentspace), ready', 'State     stopped', 'Type      m8a.xlarge')
if (@@EXIT@@) { Set-Content -LiteralPath ($base + '.exit') -Value @('exit=0', 'end_utc=2026-01-01T00:00:01Z', 'end_local=12:00:01am') }
exit 0
'@
$plantText = if ($Plant) { '$true' } else { '$false' }
$wrap5 = Join-Path $dir 'planted-wrap-noexit.ps1'
Set-Content -LiteralPath $wrap5 -Value ($wrapTemplate.Replace('@@START@@', '$true').Replace('@@EXIT@@', $plantText))
$wrap6 = Join-Path $dir 'planted-wrap-nofiles.ps1'
Set-Content -LiteralPath $wrap6 -Value ($wrapTemplate.Replace('@@START@@', $plantText).Replace('@@EXIT@@', $plantText))
$standInAny = Join-Path $dir 'planted-operator-any.ps1'
Set-Content -LiteralPath $standInAny -Value "exit 0`n"

$obs5 = Join-Path $dir 'obs-noexit'
$r5 = Invoke-ProofObserve $obs5 $standInAny $wrap5
$log5 = @(Read-ProofLines (Join-Path $obs5 'status.log'))
$line5 = if ($log5.Count -eq 1) { $log5[0] } else { '' }
Write-ProofCheck ($r5.Code -eq 1) 'A read whose .exit is missing exits 1' "It exited $($r5.Code)."
Write-ProofCheck ($log5.Count -eq 1 -and $line5 -match '^2026-01-01T00:00:00Z 12:00:00am FAIL exit=missing agentspace\.linux-amd64=stopped/' -and $line5 -notmatch 'exit=1') 'A read whose .exit is missing writes one FAIL line in status.log that names exit=missing, never exit=1, with the .start''s times' (Format-ProofLog $log5)
Write-ProofCheck ($r5.Text -match '; FAIL \(\.exit missing\)' -and $r5.Text -notmatch 'running') 'A read whose .exit is missing prints FAIL (.exit missing), and does not report a run' 'The printed line lacks FAIL (.exit missing), or reports a run.'
Write-ProofCheck (-not (Test-Path -LiteralPath (Join-Path $obs5 'edges.log')) -and -not (Test-Path -LiteralPath (Join-Path $obs5 'hours.json'))) 'A read whose .exit is missing writes no edge and no hours' 'An edges.log or hours.json exists.'

$obs6 = Join-Path $dir 'obs-nofiles'
$r6 = Invoke-ProofObserve $obs6 $standInAny $wrap6
$log6 = @(Read-ProofLines (Join-Path $obs6 'status.log'))
$line6 = if ($log6.Count -eq 1) { $log6[0] } else { '' }
Write-ProofCheck ($r6.Code -eq 1 -and $log6.Count -eq 1 -and $line6 -match ' FAIL exit=missing start=missing ' -and $r6.Text -match '; FAIL \(\.exit missing, \.start missing\)') 'A read whose .start and .exit are both missing exits 1 and names both' "It exited $($r6.Code). $(Format-ProofLog $log6)"

# Phases 7 and 8 (D147 E4, the reviewer's finding on #0412): a .exit or .start that is there and
# cannot be read as one MUST be reported unreadable, the same way: a FAIL read that names the field,
# exit code 1, and no edge, hours or state file. A stand-in wrapper writes the planted content. With
# -Plant it writes good content, so each read PASSes and the checks fail. The `start_utc=garbage`
# read once wrote a PASS line, then every state file, then threw at the time parse.
$goodStart = "@('start_utc=2026-01-01T00:00:00Z', 'start_local=12:00:00am', 'error_mode=0x8001')"
$goodExit = "@('exit=0', 'end_utc=2026-01-01T00:00:01Z', 'end_local=12:00:01am')"
$wrapValuesTemplate = @'
param([string]$Out, [string]$Name, [string]$Command, [string]$Script)
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$base = Join-Path (Resolve-Path -LiteralPath $Out).Path $Name
Set-Content -LiteralPath ($base + '.start') -Value @@STARTLINES@@
Set-Content -LiteralPath ($base + '.out') -Value ''
Set-Content -LiteralPath ($base + '.err') -Value @('Host      agentspace.linux-amd64 (agentspace-linux-amd64-host-agentspace), ready', 'State     stopped', 'Type      m8a.xlarge')
Set-Content -LiteralPath ($base + '.exit') -Value @@EXITLINES@@
exit 0
'@
function Invoke-ProofUnreadable([string]$Key, [string]$What, [string]$StartLines, [string]$ExitLines, [string]$LinePattern, [string]$PrintedPattern, [bool]$OwnClock) {
  $wrapFile = Join-Path $dir "planted-wrap-$Key.ps1"
  $useStart = if ($Plant) { $goodStart } else { $StartLines }
  $useExit = if ($Plant) { $goodExit } else { $ExitLines }
  Set-Content -LiteralPath $wrapFile -Value ($wrapValuesTemplate.Replace('@@STARTLINES@@', $useStart).Replace('@@EXITLINES@@', $useExit))
  $obsKey = Join-Path $dir "obs-$Key"
  $r = Invoke-ProofObserve $obsKey $standInAny $wrapFile
  $log = @(Read-ProofLines (Join-Path $obsKey 'status.log'))
  $line = if ($log.Count -eq 1) { $log[0] } else { '' }
  Write-ProofCheck ($r.Code -eq 1) "A read whose $What exits 1" "It exited $($r.Code)."
  $lineOk = $log.Count -eq 1 -and $line -match $LinePattern
  if ($OwnClock) { $lineOk = $lineOk -and (Test-ProofClock $line) }
  Write-ProofCheck $lineOk "A read whose $What writes one FAIL line in status.log that names the field" (Format-ProofLog $log)
  Write-ProofCheck ($r.Text -match $PrintedPattern -and $r.Text -notmatch 'running') "A read whose $What prints its FAIL, and does not report a run" 'The printed line lacks the FAIL, or reports a run.'
  Write-ProofCheck (-not (Test-Path -LiteralPath (Join-Path $obsKey 'edges.log')) -and -not (Test-Path -LiteralPath (Join-Path $obsKey 'hours.json')) -and -not (Test-Path -LiteralPath (Join-Path $obsKey 'observer-state.json'))) "A read whose $What writes no edge, no hours and no state" 'An edges.log, hours.json or observer-state.json exists.'
}
$exitLinePattern = '^2026-01-01T00:00:00Z 12:00:00am FAIL exit=unreadable agentspace\.linux-amd64=stopped/'
$exitPrinted = '; FAIL \(\.exit unreadable\)'
$startLinePattern = '^\S+ \S+ FAIL exit=0 start=unreadable agentspace\.linux-amd64=stopped/'
$startPrinted = '; FAIL \(\.start unreadable\)'
Invoke-ProofUnreadable 'exit-empty' '.exit is empty' $goodStart '@()' $exitLinePattern $exitPrinted $false
Invoke-ProofUnreadable 'exit-abc' '.exit holds exit=abc' $goodStart "@('exit=abc', 'end_utc=2026-01-01T00:00:01Z')" $exitLinePattern $exitPrinted $false
Invoke-ProofUnreadable 'start-noutc' '.start has no start_utc line' "@('start_local=12:00:00am', 'error_mode=0x8001')" $goodExit $startLinePattern $startPrinted $true
Invoke-ProofUnreadable 'start-garbage' '.start holds start_utc=garbage' "@('start_utc=garbage', 'start_local=12:00:00am', 'error_mode=0x8001')" $goodExit $startLinePattern $startPrinted $true

Write-Output "$pass passed, $fail failed"
if ($fail -gt 0) { exit 1 }
exit 0
