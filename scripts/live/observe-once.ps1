# The live kit's observer (docs/architect.md, "Live checks on Terry's laptop and the box"). Process
# tool, not product (D28). Rebuilt by the architect before v0.12-T05 from what
# docs/runs/e0.09-t05-s01.md records of v0.09-T05's observer, which was lost with its worktree.
#
# RFC 2119 keywords; the capitals are load-bearing.
#
# Usage, once a minute from a bounded foreground loop of the caller's own:
#   pwsh -NoProfile -File scripts\live\observe-once.ps1 -Out <folder under target\>
#   pwsh -NoProfile -File scripts\live\observe-once.ps1 -Out <folder> -Operator <stand-in .ps1>
#
# Each call makes ONE read: `status -All` through scripts\live\wrap.ps1, named 401-status-<nnnn>, the
# counter one more than the reads status.log holds. It then reads the wrapper's raw .out and .err
# (never printing them), takes each host's `Host`, `State` and `Type` lines (operator.md, status -All), and
# writes these files in -Out, which a reader MAY print, since they hold only host names, states,
# types, times and counts:
#   status.log    One line a read: `<utc> <local> PASS|FAIL exit=<n> <host>=<state>/<type> ...`.
#                 PASS is exit 0 with at least one Host line parsed; anything else is FAIL.
#                 A read whose wrapper files are gone (D147 E4, #0406) is a FAIL line that says
#                 which one: `exit=missing` when the read's .exit is
#                 missing, `exit=unreadable` when it holds no `exit=<n>` line, and ` start=missing` or
#                 ` start=unreadable` after the exit field for the .start, as in
#                 `<utc> <local> FAIL exit=missing start=missing`. The wrapper had returned, so a
#                 missing .exit never comes: it is never read as exit=1 from the command, and never
#                 as a read still going. A .exit is readable only with a line `exit=<n>`, and a
#                 .start only with a `start_utc=<yyyy-MM-ddTHH:mm:ssZ>` line that is a time and a
#                 `start_local=<h:mm:ssam|pm>` line. A file that cannot be read at all, one deleted
#                 between the test for it and its read included, counts as missing, and the script
#                 prints no text of PowerShell's error, which carries a path. When the .start is missing or unreadable, the line's
#                 `<utc> <local>` are the observer's own clock, read when the line is written, which
#                 the ` start=missing` or ` start=unreadable` field marks. Host lines are still parsed
#                 from the raw .out and .err when they exist, but a FAIL read changes no edge, hour or
#                 memory file.
#   edges.log     One line each time a host's state differs from its last read:
#                 `<utc> <local> <host> <from> -> <to> type=<type>`. A host's first read is an edge
#                 from `unseen`, and its first PASS read that does not name it an edge to `absent`.
#                 A read whose state is unchanged but whose type differs from the last read's is an
#                 edge too, `<host> <state> -> <state> type=<new> was=<old>`: a resize can fall
#                 wholly between two reads.
#   hours.json    The instance-hours intervals: an interval opens at a host's first read whose state
#                 is pending, running, stopping or shutting-down, and closes at its first read whose
#                 state is stopped or terminated, or that has no State line, or at its first PASS
#                 read that does not name it at all (a host retired, D104). So an interval can
#                 trail the start by up to one read's spacing and counts the stop's last minute as
#                 running: a slight overcount, as v0.09-T05's record explains. An open interval is
#                 summed up to the current read.
#   observer-state.json  Each host's last state and type; the observer's own memory between calls.
# It prints one line: `read <nnnn> at <local>: <host> <state> ...; hours <h.hhh>`. A FAIL read ends
# it with `; FAIL`, and with `; FAIL (.exit missing)`, `; FAIL (.start missing)` or both, comma
# separated, when a wrapper file is missing, or `.exit unreadable`, `.start unreadable`.
#
# -Wrap <wrapper .ps1> is a seam for scripts\live\observe-proof.ps1 only: it names a stand-in for
# scripts\live\wrap.ps1, which the proof uses to leave a read's .exit unwritten. A caller's loop
# MUST NOT give it; the default is the real wrap.ps1.
#
# Exit codes: 0, a read was made; 1, the read failed (its line in status.log is FAIL), a missing or
# unreadable .start or .exit included (D147 E4); 3, "done": a
# file named `stop` exists in -Out and this read shows every host stopped or terminated or with no
# instance. A caller's loop ends on 3, and on any read that is not 0 it stops and reports, since a
# failure is a finding.
#
# It MUST NOT be given a raw file to print, and it MUST NOT read, list, copy or hash the program it
# runs (AGENTS.md, "Terry's real files in a review").
param(
  [Parameter(Mandatory)][string]$Out,
  [string]$Operator,
  [string]$Wrap
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

New-Item -ItemType Directory -Force -Path $Out | Out-Null
$outDir = (Resolve-Path -LiteralPath $Out).Path
$statusLog = Join-Path $outDir 'status.log'
$edgesLog = Join-Path $outDir 'edges.log'
$hoursFile = Join-Path $outDir 'hours.json'
$stateFile = Join-Path $outDir 'observer-state.json'
$readsDir = Join-Path $outDir 'reads'

$count = if (Test-Path -LiteralPath $statusLog) { @(Get-Content -LiteralPath $statusLog).Count } else { 0 }
$name = '401-status-{0:D4}' -f ($count + 1)

if ($Operator) {
  $command = "& '" + ((Resolve-Path -LiteralPath $Operator).Path -replace "'", "''") + "' status -All"
}
else {
  $program = Join-Path $env:USERPROFILE '.agentspace\bin\agentspace-operator.exe'
  $command = "& '" + ($program -replace "'", "''") + "' status -All"
}

$wrapper = if ($Wrap) { (Resolve-Path -LiteralPath $Wrap).Path } else { Join-Path $PSScriptRoot 'wrap.ps1' }
& pwsh -NoProfile -NonInteractive -File $wrapper -Out $readsDir -Name $name -Command $command | Out-Null
$base = Join-Path $readsDir $name

# The wrapper has returned, so its .exit, written last, is either there or it never will be: a
# missing .start or .exit is reported as missing, never read as a run still going and never as
# exit=1 from the command (D147 E4; #0406, where a runner's helper deleted every .start and .exit).
$problems = [System.Collections.Generic.List[string]]::new()
$startPath = $base + '.start'
$exitPath = $base + '.exit'
$exitField = 'exit=missing'
$startField = ''
$code = $null
$utc = ''
$local = ''

# The lines of a wrapper file, or $null when it is missing or cannot be read. A file deleted between
# the test for it and its read is a missing one (#0406's kind of event, a concurrent deleter), and
# the failed read's own error text, which carries a path, is never printed.
function Read-ObserveLines([string]$Path) {
  try {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $null }
    $lines = @(Get-Content -LiteralPath $Path -ErrorAction Stop)
    return , $lines
  }
  catch { return $null }
}

$exitLines = Read-ObserveLines $exitPath
if ($null -ne $exitLines) {
  $exitLine = $exitLines | Where-Object { $_ -match '^exit=-?\d+$' } | Select-Object -First 1
  if ($exitLine) {
    $code = [int]($exitLine -replace '^exit=', '')
    $exitField = "exit=$code"
  }
  else {
    $exitField = 'exit=unreadable'
    $problems.Add('.exit unreadable')
  }
}
else {
  $problems.Add('.exit missing')
}

$startLines = Read-ObserveLines $startPath
if ($null -ne $startLines) {
  # Readable only with a start_utc that is a time and a start_local of the wrapper's form: a value
  # that is neither goes to the status line and to the interval arithmetic below, so it is refused here.
  $utcLine = $startLines | Where-Object { $_ -match '^start_utc=\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$' } | Select-Object -First 1
  $localLine = $startLines | Where-Object { $_ -match '^start_local=\d{1,2}:\d\d:\d\d(am|pm)$' } | Select-Object -First 1
  $parsed = [DateTime]::MinValue
  $utcValue = if ($utcLine) { $utcLine -replace '^start_utc=', '' } else { '' }
  $isTime = $utcValue -and [DateTime]::TryParseExact($utcValue, "yyyy-MM-dd\THH:mm:ss\Z", [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AdjustToUniversal -bor [Globalization.DateTimeStyles]::AssumeUniversal, [ref]$parsed)
  if ($isTime -and $localLine) {
    $utc = $utcValue
    $local = $localLine -replace '^start_local=', ''
  }
  else {
    $startField = ' start=unreadable'
    $problems.Add('.start unreadable')
  }
}
else {
  $startField = ' start=missing'
  $problems.Add('.start missing')
}
if ($startField) {
  # The read has no start time of its own: its times are the observer's clock, read now.
  [TimeZoneInfo]::ClearCachedData()
  $clock = Get-Date
  $utc = $clock.ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ', [Globalization.CultureInfo]::InvariantCulture)
  $local = $clock.ToString('h:mm:ss', [Globalization.CultureInfo]::InvariantCulture) + $clock.ToString('tt', [Globalization.CultureInfo]::InvariantCulture).ToLowerInvariant()
}

# Parse the raw streams into hosts, in the order printed: stdout's lines, then stderr's. The operator prints
# status -All to stderr (operator.md, status: "Prints to stderr"), so stdout alone holds no Host line.
$hosts = [System.Collections.Generic.List[object]]::new()
$current = $null
$raw = @(foreach ($stream in '.out', '.err') { $streamLines = Read-ObserveLines ($base + $stream); if ($null -ne $streamLines) { $streamLines } })
foreach ($line in $raw) {
  if ($line -match '^Host {6}(\S+) \(') {
    $current = [ordered]@{ host = $Matches[1]; state = 'none'; type = '-' }
    $hosts.Add($current)
  }
  elseif ($null -ne $current -and $line -match '^State {5}(\S+)') { $current.state = $Matches[1] }
  elseif ($null -ne $current -and $line -match '^Type {6}(\S+)') { $current.type = $Matches[1] }
}

$verdict = if ($problems.Count -eq 0 -and $code -eq 0 -and $hosts.Count -gt 0) { 'PASS' } else { 'FAIL' }
$hostText = ($hosts | ForEach-Object { '{0}={1}/{2}' -f $_.host, $_.state, $_.type }) -join ' '
Add-Content -LiteralPath $statusLog -Value ("{0} {1} {2} {3}{4} {5}" -f $utc, $local, $verdict, $exitField, $startField, $hostText).TrimEnd()

$memory = if (Test-Path -LiteralPath $stateFile) { Get-Content -LiteralPath $stateFile -Raw | ConvertFrom-Json -AsHashtable -DateKind String } else { @{} }
$hours = if (Test-Path -LiteralPath $hoursFile) { @(Get-Content -LiteralPath $hoursFile -Raw | ConvertFrom-Json -AsHashtable -DateKind String) } else { @() }
$intervals = [System.Collections.Generic.List[object]]::new()
foreach ($i in $hours) { if ($null -ne $i) { $intervals.Add($i) } }
$on = @('pending', 'running', 'stopping', 'shutting-down')

if ($verdict -eq 'PASS') {
  foreach ($h in $hosts) {
    $last = if ($memory.ContainsKey($h.host)) { $memory[$h.host].state } else { 'unseen' }
    $lastType = if ($memory.ContainsKey($h.host)) { $memory[$h.host].type } else { $null }
    if ($last -ne $h.state) {
      Add-Content -LiteralPath $edgesLog -Value ("{0} {1} {2} {3} -> {4} type={5}" -f $utc, $local, $h.host, $last, $h.state, $h.type)
    }
    elseif ($lastType -and $lastType -ne '-' -and $h.type -ne '-' -and $lastType -ne $h.type) {
      # A resize whose stop and start both fall between two reads changes only the type (found
      # 2026-11-29, ItineraryWatch's m to l in under a minute), so a type change is an edge too.
      Add-Content -LiteralPath $edgesLog -Value ("{0} {1} {2} {3} -> {4} type={5} was={6}" -f $utc, $local, $h.host, $last, $h.state, $h.type, $lastType)
    }
    $open = $intervals | Where-Object { $_.host -eq $h.host -and -not $_.end_utc } | Select-Object -First 1
    if ($on -contains $h.state) {
      if (-not $open) { $intervals.Add([ordered]@{ host = $h.host; start_utc = $utc; start_local = $local; end_utc = $null; end_local = $null }) }
    }
    elseif ($open) {
      $open.end_utc = $utc
      $open.end_local = $local
    }
    $memory[$h.host] = @{ state = $h.state; type = $h.type }
  }
  # A host the observer has seen that this PASS read does not name has left the registry (retire, D104):
  # its edge goes to `absent`, and an open interval of its closes at this read.
  $named = @($hosts | ForEach-Object { $_.host })
  foreach ($gone in @($memory.Keys | Where-Object { $named -notcontains $_ -and $memory[$_].state -ne 'absent' })) {
    Add-Content -LiteralPath $edgesLog -Value ("{0} {1} {2} {3} -> absent type={4}" -f $utc, $local, $gone, $memory[$gone].state, $memory[$gone].type)
    $open = $intervals | Where-Object { $_.host -eq $gone -and -not $_.end_utc } | Select-Object -First 1
    if ($open) {
      $open.end_utc = $utc
      $open.end_local = $local
    }
    $memory[$gone] = @{ state = 'absent'; type = $memory[$gone].type }
  }
  Set-Content -LiteralPath $stateFile -Value ($memory | ConvertTo-Json -Depth 4)
  Set-Content -LiteralPath $hoursFile -Value (ConvertTo-Json -InputObject @($intervals) -Depth 4)
}

$now = [DateTime]::Parse($utc, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AdjustToUniversal -bor [Globalization.DateTimeStyles]::AssumeUniversal)
$total = 0.0
foreach ($i in $intervals) {
  $s = [DateTime]::Parse($i.start_utc, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AdjustToUniversal -bor [Globalization.DateTimeStyles]::AssumeUniversal)
  $e = if ($i.end_utc) { [DateTime]::Parse($i.end_utc, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AdjustToUniversal -bor [Globalization.DateTimeStyles]::AssumeUniversal) } else { $now }
  $total += ($e - $s).TotalHours
}

. (Join-Path $PSScriptRoot 'mask.ps1')
$summary = ($hosts | ForEach-Object { '{0} {1}' -f $_.host, $_.state }) -join ', '
Write-Output (ConvertTo-LiveMasked -Text ("read {0} at {1}: {2}; hours {3:N3}{4}" -f ($count + 1), $local, $summary, $total, $(if ($problems.Count -gt 0) { '; FAIL (' + ($problems -join ', ') + ')' } elseif ($verdict -eq 'FAIL') { '; FAIL' } else { '' })))

if ($verdict -eq 'FAIL') { exit 1 }
$allDown = @($hosts | Where-Object { $on -contains $_.state }).Count -eq 0
if ((Test-Path -LiteralPath (Join-Path $outDir 'stop')) -and $allDown) { exit 3 }
exit 0
