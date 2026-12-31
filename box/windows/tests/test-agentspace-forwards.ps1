#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Tests box/windows/agentspace-forwards.ps1 (E1.15-T02-S05, #0557; D206 W6 to W6b), written from docs/operator.md, "The
# board's ports on a Windows host" and "The tests' seams".
#
# Each case runs the program as its own pwsh with AGENTSPACE_FORWARDS_STANDIN set to a stand-in this file writes. The
# stand-in defines every function that touches the machine over a made-up host: its processes, TCP tables, sshd's log,
# counters and clock. The clock moves only when the program waits, so 90 seconds pass in no time and every look comes at
# an exact second. The real functions are then not defined at all, which one case reads from the parse tree. No case and
# no plant MAY run the program with its seam unset; the account guard's refusal is test-agentspace-guard.ps1's, on a
# copy that ends right after the guard.
#
# The made-up host is a few lines of PowerShell that a case gives, and the stand-in runs them. It behaves as Windows and
# sshd did on a live host (D206 W6a): several sessions listen on one port and the oldest takes every connection; a live
# client answers a keepalive every 15 seconds, and a connection to its port; a counter that is not on gives no reading;
# and ending a session's parent leaves its child listening.
#
# The record holds each effect with the second it came at, counted from the program's start, and a case compares whole
# lists of them. Its lines: `<s> probe <port> <taker>`, `<s> end <process>`, `<s> counter <client port>`,
# `<s> process <process>`, `<s> log-read <process>` and `<s> line <the program's log line>`.
#
# A few cases run a real function's own text in this process, against a listener, a child and a log of this file's own.
# What no case shows, a live host does: sshd's own processes and log, the counter, and the task.
# The label (plant fw<n>-<name>) names the plant that fails the case (conformance/operator/plants/README.md).
param([string]$ScriptDir = '', [string]$Only = '')

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only

$scriptPath = Join-Path (Resolve-WtScriptDir $ScriptDir) 'agentspace-forwards.ps1'
$testHome = New-WtHome
$standIn = Join-Path $testHome.Root 'standin.ps1'

$standInText = @'
# Ticks and seconds are apart on purpose: a process's start is a wall time, and the program's clock is not.
$WtNow = 1000.0
$WtUntil = [double]$env:WT_UNTIL
$WtSessions = [Collections.Generic.List[object]]::new()
$WtRows = [Collections.Generic.List[object]]::new()
$WtAt = @{}
$WtLate = @{}
$WtTaker = @{}
$WtThrow = @()
$WtOnOpen = $null
$WtOpenFails = $false
$WtStop = 'gone'
$WtSlow = @{}
$WtEnableFails = $false
$WtBytesFail = $false
$WtOn = @{}

function Add-WtRecord([string]$Text) { [IO.File]::AppendAllText($env:WT_LOG, "$([int]($script:WtNow - 1000)) $Text`n") }
function New-WtRow([int]$State, [string]$Address, [int]$Local, [int]$Remote, [int]$Id, [bool]$V6 = $false) {
  return [pscustomobject]@{ V6 = $V6; State = $State; LocalAddress = $Address; LocalPort = $Local; RemotePort = $Remote; Id = $Id; Key = "$V6 $Address $Local $Remote" }
}
# A session: Age orders the sessions, the oldest first. Client is how its client is: live, streaming (answers, but is
# sent no keepalive), or dead. Mute holds spans in which nothing comes from it, and what it owes comes after.
function Add-WtSession([int]$Id, [int]$Age, [int]$Port, [string]$Client = 'live', [int[]]$Ports = @(8811, 53147), [hashtable]$Change = @{}) {
  $s = @{
    Id = $Id; Start = 5000 + $Age; Ports = $Ports; Client = $Client; Mute = @(); Bytes = [long]3000; Owed = 0; Name = 'sshd.exe'
    ParentId = $Id + 1000; ParentName = 'sshd.exe'; ParentCommand = '"C:\Windows\System32\OpenSSH\sshd.exe" -R'; ParentStart = 4000 + $Age
    Logins = @(@{ At = 4500 + $Age; Port = $Port }); Connections = @(New-WtRow 5 '::1' 22 $Port 60001 $true)
  }
  foreach ($k in $Change.Keys) { $s[$k] = $Change[$k] }
  $script:WtSessions.Add($s)
}
function Remove-WtSession([int]$Id) { [void]$script:WtSessions.RemoveAll([Predicate[object]] { param($s) $s.Id -eq $Id }) }
function Get-WtSession([int]$Id) { return $script:WtSessions | Where-Object { $_.Id -eq $Id } }

# What is on every host beside the sessions: sshd's own listener, and other programs' rows, none of the board's.
$WtRows.Add((New-WtRow 2 '0.0.0.0' 22 0 60001))
$WtRows.Add((New-WtRow 2 '127.0.0.1' 8812 0 60002))
$WtRows.Add((New-WtRow 5 '127.0.0.1' 50099 22 60003))

function Read-ForwardsTable {
  if ($WtThrow -contains [int]($WtNow - 1000)) { throw [IO.IOException]::new('Process 64101 at 127.0.0.1') }
  $WtRows
  foreach ($s in $WtSessions) { foreach ($p in $s.Ports) { New-WtRow 2 '127.0.0.1' $p 0 $s.Id }; $s.Connections }
}
# CIM tells a start in whole microseconds, so it is up to 9 ticks before what the process itself says.
function Get-ForwardsStart([int]$Id) { $s = Get-WtSession $Id; if ($s) { return $s.Start }; if ($Id -ge 60001 -and $Id -lt 60100) { return 1 } }
function Get-ForwardsProcess([int]$Id) {
  Add-WtRecord "process $Id"
  if ($Id -ge 60001 -and $Id -lt 60100) { return @{ Id = $Id; Name = 'python.exe'; ParentId = 1; CommandLine = 'python.exe'; Started = 1 } }
  foreach ($s in $WtSessions) {
    if ($s.Id -eq $Id) { return @{ Id = $Id; Name = $s.Name; ParentId = $s.ParentId; CommandLine = '"C:\Windows\System32\OpenSSH\sshd.exe" -z'; Started = $s.Start - $s.Start % 10 } }
    if ($s.ParentId -eq $Id -and $s.ParentName) { return @{ Id = $Id; Name = $s.ParentName; ParentId = 60001; CommandLine = $s.ParentCommand; Started = $s.ParentStart } }
  }
}
function Read-ForwardsLogins([int]$Id) {
  Add-WtRecord "log-read $Id"
  $script:WtNow += [double]$WtSlow[$Id]
  foreach ($s in $WtSessions) { if ($s.ParentId -eq $Id) { $s.Logins } }
}
function Enable-ForwardsCounter($Row) {
  Add-WtRecord "counter $($Row.RemotePort)"
  if ($WtEnableFails) { return $false }
  $WtOn[$Row.Key] = $true
  return $true
}
function Read-ForwardsBytes($Row) {
  if ($WtBytesFail) { return $null }
  if (-not $WtOn[$Row.Key]) { return $null }
  foreach ($s in $WtSessions) { foreach ($c in $s.Connections) { if ($c.Key -ceq $Row.Key) { return [uint64]$s.Bytes } } }
}
function Invoke-ForwardsProbe([int]$Port) {
  $takers = @($WtSessions | Where-Object { $_.Ports -contains $Port } | Sort-Object { $_.Start } | Select-Object -First 1 | ForEach-Object { $_.Id })
  $opened = $true
  $told = $WtTaker[[int]($WtNow - 1000)]
  if ($null -eq $told) { $told = $WtTaker['always'] }
  if ($told -ceq 'closed') { $opened = $false; $takers = @() } elseif ($null -ne $told) { $takers = @($told) }
  if ($opened) { foreach ($s in $WtSessions) { if ($takers -contains $s.Id) { $s.Owed++ } } }
  Add-WtRecord "probe $Port $(if ($opened) { $takers -join '+' } else { 'closed' })"
  return @{ Opened = $opened; Takers = $takers }
}
function Open-ForwardsHolder([int]$Id) {
  if ($WtOpenFails) { return $null }
  if ($WtOnOpen) { $run = $WtOnOpen; $script:WtOnOpen = $null; . $run }
  return @{ Id = $Id }
}
function Stop-ForwardsHolder($Handle) {
  Add-WtRecord "end $($Handle.Id)"
  if ($WtStop -ceq 'gone') { Remove-WtSession $Handle.Id }
  return $WtStop
}
function Close-ForwardsHolder($Handle) { }
function Write-ForwardsLine([string]$Text) { Add-WtRecord "line $Text" }
function Get-ForwardsClock { return $WtNow }
function Start-ForwardsWait([double]$Seconds) {
  $to = $WtNow + $Seconds + [double]$WtLate[[int]($WtNow - 1000)]
  while ($WtNow -lt $to) {
    $script:WtNow++
    $t = [int]($WtNow - 1000)
    if ($WtAt[$t]) { . $WtAt[$t] }
    foreach ($s in $WtSessions) {
      $isMute = $false
      for ($i = 0; $i -lt $s.Mute.Count; $i += 2) { if ($t -ge $s.Mute[$i] -and $t -le $s.Mute[$i + 1]) { $isMute = $true } }
      if ($s.Client -ceq 'dead' -or $isMute) { continue }
      if ($s.Client -ceq 'live' -and $t % 15 -eq 0) { $s.Bytes += 28 }
      if ($s.Owed) { $s.Bytes += 36 * $s.Owed; $s.Owed = 0 }
    }
  }
  if ($WtNow - 1000 -ge $WtUntil) { Add-WtRecord "kept $($known.Count)"; exit 0 }
}
. $env:WT_WORLD
'@
Write-WtText -TestHome $testHome -Path $standIn -Text $standInText

$started = '0 Started: watches ports 8811 and 53147 and 53148'
$ended = 'Ended a dead session on ports 8811 and 53147: nothing received for 90 s, 3 probes unanswered'

# One run over a made-up host, until the second given. What holds for every run is asserted here: it prints nothing, and no
# line of its log holds a number of a process, a client's port or an address.
function Invoke-WtForwards([string]$World, [int]$Until, [string[]]$Arguments = @()) {
  $dir = New-WtCase -TestHome $testHome
  $worldPath = Join-Path $dir 'world.ps1'
  $log = Join-Path $dir 'record.txt'
  Write-WtText -TestHome $testHome -Path $worldPath -Text $World
  Write-WtText -TestHome $testHome -Path $log -Text ''
  $r = Invoke-WtScript -TestHome $testHome -ScriptPath $scriptPath -Arguments $Arguments -TimeoutSeconds 90 -Seam @{ POWERSHELL_TELEMETRY_OPTOUT = '1'; AGENTSPACE_FORWARDS_STANDIN = $standIn; WT_WORLD = $worldPath; WT_LOG = $log; WT_UNTIL = [string]$Until }
  $all = @(Get-WtLines -Text (Read-WtText -Path $log))
  $pick = { param([string]$Kind) @($all | Where-Object { $_ -cmatch "^\d+ $Kind " } | ForEach-Object { $_ -creplace "^(\d+) $Kind ", '$1 ' }) }
  $result = [pscustomobject]@{ ExitCode = $r.ExitCode; Stdout = $r.Stdout; Stderr = $r.Stderr; All = $all; Lines = @(& $pick 'line'); Ends = (@(& $pick 'end') -join ', '); Probes = @(& $pick 'probe'); Counters = (@(& $pick 'counter') -join ', '); Processes = @(& $pick 'process'); LogReads = @(& $pick 'log-read'); Kept = (@(& $pick 'kept') -join '') }
  if ($Arguments.Count) { return $result }
  Assert-WtEqual "$($r.ExitCode)|$($r.Stdout.Trim())|$($r.Stderr.Trim())" '0||' 'What the run gave'
  foreach ($line in $result.Lines) { Assert-Wt ($line -cnotmatch '\d+ .*(6\d{4}|50\d{3}|127\.0|::1|sshd\.exe|python)') ('A line MUST NOT hold a process, a port of a client or an address: ' + $line) }
  return $result
}
# The whole of what it logged and ended.
function Assert-WtRun($Result, [string[]]$Lines, [string]$Ends) {
  Assert-WtEqual ($Result.Lines -join ' | ') (@($started) + $Lines -join ' | ') 'The log'
  Assert-WtEqual $Result.Ends $Ends 'The processes ended'
}
function Format-WtLeft([int]$At, [string]$Why, [int[]]$Ports = @(8811, 53147)) { foreach ($p in $Ports) { "$At Left port ${p}: $Why" } }
$unmatched = 'a session''s connection could not be matched'
$notSession = 'a holder is not an sshd session'
$noBytes = 'a session''s received bytes could not be read'
$noTaker = 'which session took a probe could not be read'
$noEnd = 'a dead session could not be ended'
$heldUp = 'Left every port: its looks often come more than 15 seconds apart'

$tree = [Management.Automation.Language.Parser]::ParseFile($scriptPath, [ref]$null, [ref]$null)
$scriptCode = ((Read-WtText -Path $scriptPath) -split "`r?`n" | Where-Object { -not $_.TrimStart().StartsWith('#') }) -join "`n"
function Find-WtAst([scriptblock]$Where) { return @($tree.FindAll($Where, $true)) }
# A real function's own text, for a case that runs it in this process.
function Get-WtFunction([string]$Name) {
  $found = @(Find-WtAst { param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq $Name }.GetNewClosure())
  Assert-WtEqual $found.Count 1 ("Definitions of {0}" -f $Name)
  return [scriptblock]::Create($found[0].Extent.Text)
}

try {
  Assert-WtScriptExists -Path $scriptPath
  $realBefore = Get-WtRealMark

  # --- The seam ---------------------------------------------------------------------------------------------------------
  Test-WtCase 'Seam: Every function the stand-in replaces, and every path and type of the machine''s, is only where the seam is unset (no plant: read from the parse tree)' {
    $choice = @($tree.EndBlock.Statements | Where-Object { $_ -is [Management.Automation.Language.IfStatementAst] -and $_.Clauses[0].Item1.Extent.Text.Trim() -ceq '$underSeam' })
    Assert-WtEqual $choice.Count 1 'Places that read the seam'
    Assert-WtEqual $choice[0].Clauses[0].Item2.Extent.Text.Trim(' ', '{', '}', "`r", "`n") '. ([Environment]::GetEnvironmentVariable(''AGENTSPACE_FORWARDS_STANDIN''))' 'What runs under the seam'
    $from = $choice[0].ElseClause.Extent.StartOffset
    $to = $choice[0].ElseClause.Extent.EndOffset
    $names = @([regex]::Matches($standInText, '(?m)^function ([A-Za-z]+-Forwards\w*)') | ForEach-Object { $_.Groups[1].Value } | Sort-Object)
    $defined = @(Find-WtAst { param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] })
    $real = @($defined | Where-Object { $_.Extent.StartOffset -gt $from -and $_.Extent.EndOffset -lt $to } | ForEach-Object { $_.Name } | Sort-Object)
    Assert-WtEqual ($real -join ', ') ($names -join ', ') 'The real functions and the stand-in''s'
    # Outside them, no command but these and the program's own is run, and no path or Windows type is named.
    $own = @($defined | ForEach-Object { $_.Name })
    foreach ($call in (Find-WtAst { param($n) $n -is [Management.Automation.Language.CommandAst] })) {
      if ($call.Extent.StartOffset -gt $from -and $call.Extent.StartOffset -lt $to) { continue }
      $name = $call.GetCommandName()
      if ($null -eq $name) { Assert-WtEqual $call.Extent.Text '. ([Environment]::GetEnvironmentVariable(''AGENTSPACE_FORWARDS_STANDIN''))' 'A command with no name'; continue }
      Assert-Wt ($own -ccontains $name -or $name -cin 'Where-Object', 'ForEach-Object', 'Select-Object', 'Sort-Object') ("A command outside the real functions: {0}" -f $name)
    }
    $tail = $tree.Extent.Text.Substring(0, $from) + $tree.Extent.Text.Substring($to)
    $tail = (($tail -split "`r?`n") | Where-Object { -not $_.TrimStart().StartsWith('#') }) -join "`n"
    foreach ($never in 'C:\', '[IO.', '[Diagnostics.', '[Net.', '[AgentspaceTcp]', 'DateTime') { Assert-Wt (-not $tail.Contains($never)) ("Outside the real functions: {0}" -f $never) }
  }
  Test-WtCase 'Seam: Any argument is refused with one line and exit 2, and nothing is done (no plant: one line)' {
    $r = Invoke-WtForwards 'Add-WtSession 64101 1 50101 dead' 20 @('-Once')
    Assert-WtEqual "$($r.ExitCode)|$($r.Stdout)|$($r.Stderr.Trim())|$($r.All.Count)" '2||agentspace-forwards: It takes no arguments|0' 'The refusal'
  }
  Test-WtCase 'Ports: The three ports are named once, on one line of their own, and nowhere else (no plant: the live trial changes that line alone)' {
    Assert-WtEqual ([regex]::Matches($scriptCode, '(?m)^\$boardPorts = @\(8811, 53147, 53148\)$').Count) 1 'The line'
    Assert-WtEqual ([regex]::Matches($scriptCode, '8811|53147|53148').Count) 3 'The ports in the code'
  }
  Test-WtCase 'Bounds: It runs no command that could reach further than its work, ends a process in one place, and writes to its log alone (no plant: read from the parse tree)' {
    $own = @(Find-WtAst { param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] } | ForEach-Object { $_.Name })
    $others = @(Find-WtAst { param($n) $n -is [Management.Automation.Language.CommandAst] } | ForEach-Object { $_.GetCommandName() } | Where-Object { $null -ne $_ -and $own -cnotcontains $_ } | Sort-Object -Unique)
    Assert-WtEqual ($others -join ', ') 'Add-Type, ForEach-Object, Get-CimInstance, Get-WinEvent, Move-Item, Select-Object, Sort-Object, Start-Sleep, Where-Object' 'The commands it runs'
    Assert-WtEqual ([regex]::Matches($scriptCode, '\.Kill\(').Count) 1 'Places that end a process'
    Assert-WtEqual (@([regex]::Matches($scriptCode, '\[IO\.\w+\]::\w+\([^,)]*') | ForEach-Object { $_.Value }) -join ', ') '[IO.File]::Exists($logPath, [IO.FileInfo]::new($logPath, [IO.File]::AppendAllText($logPath' 'The files that it looks at and writes'
    Assert-WtEqual ([regex]::Matches($scriptCode, "(?m)^\s*\`$logPath = 'C:\\ProgramData\\agentspace\\forwards\.log'$").Count) 1 'The log''s path'
  }

  # --- What is ended -----------------------------------------------------------------------------------------------------
  Test-WtCase 'End: A dead holder of all three ports takes one probe per look at most and ends once' {
    $r = Invoke-WtForwards 'Add-WtSession 64101 1 50101 dead @(8811, 53147, 53148)' 130
    Assert-WtRun $r @('90 Ended a dead session on ports 8811 and 53147 and 53148: nothing received for 90 s, 3 probes unanswered') '90 64101'
    Assert-WtEqual ($r.Probes -join ', ') '30 8811 64101, 50 53147 64101, 70 53148 64101' 'The probes'
  }
  Test-WtCase 'End: A session holding the command port alone ends only when dead' {
    $r = Invoke-WtForwards 'Add-WtSession 64101 1 50101 streaming @(53148)' 170
    Assert-WtRun $r @() ''
    Assert-Wt ($r.Probes.Count -gt 0) 'A quiet session MUST be probed'
    $r = Invoke-WtForwards 'Add-WtSession 64101 1 50101 dead @(53148)' 130
    Assert-WtRun $r @('90 Ended a dead session on port 53148: nothing received for 90 s, 3 probes unanswered') '90 64101'
  }
  Test-WtCase 'End (plant fw1-only-holder) (plant fw2-parent): A dead session that is the only holder is ended at 90 seconds: the process that listens, once, named once with both ports' {
    $r = Invoke-WtForwards 'Add-WtSession 64101 1 50101 dead' 130
    Assert-WtRun $r @("90 $ended") '90 64101'
    Assert-WtEqual ($r.Probes -join ', ') '30 8811 64101, 50 53147 64101, 70 8811 64101' 'The probes'
  }
  Test-WtCase 'End (no plant: fw1 and fw3 bound it): A dead older session beside a live newer one: the older alone is ended' {
    $r = Invoke-WtForwards "Add-WtSession 64102 2 50102`nAdd-WtSession 64101 1 50101 dead" 400
    # It is looked up second, so its silence counts from 5 seconds.
    Assert-WtRun $r @("95 $ended") '95 64101'
  }
  Test-WtCase 'End (no plant: it is the control): A live older session beside a live newer one: nothing is probed or ended' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101`nAdd-WtSession 64102 2 50102" 400
    Assert-WtRun $r @() ''
    Assert-WtEqual $r.Probes.Count 0 'Probes'
  }
  Test-WtCase 'End (plant fw3-taker): A dead newer session beside a live older one, which takes every probe, is never ended' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101`nAdd-WtSession 64102 2 50102 dead" 600
    Assert-WtRun $r @() ''
    Assert-Wt ($r.Probes.Count -ge 20 -and @($r.Probes | Where-Object { $_ -cnotmatch ' 64101$' }).Count -eq 0) ('The older MUST have taken every probe: ' + ($r.Probes -join ', '))
  }
  Test-WtCase 'End (no plant: fw3 bounds it): Of two dead sessions the newer is ended only after it has itself taken 3 probes, which come once the older is gone' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`nAdd-WtSession 64102 2 50102 dead" 200
    Assert-WtRun $r @("90 $ended", '145 Ended a dead session on ports 8811 and 53147: nothing received for 140 s, 3 probes unanswered') '90 64101, 145 64102'
  }
  Test-WtCase 'Live (no plant: it is the control): A live session with nothing to do, which answers sshd''s keepalive alone, is never probed' {
    $r = Invoke-WtForwards 'Add-WtSession 64101 1 50101' 600
    Assert-WtRun $r @() ''
    Assert-WtEqual $r.Probes.Count 0 'Probes'
  }
  Test-WtCase 'Live (no plant: it is the control): A live session that only takes a stream, and so is sent no keepalive, answers each probe and is never ended' {
    $r = Invoke-WtForwards 'Add-WtSession 64101 1 50101 streaming' 600
    Assert-WtRun $r @() ''
    Assert-WtEqual (@($r.Probes | Select-Object -First 4 | ForEach-Object { ($_ -split ' ')[0] }) -join ', ') '30, 65, 100, 135' 'When it was probed'
  }
  Test-WtCase 'Live (no plant: fw5 bounds it): A client that stops for 55 seconds and comes back is not ended' {
    Assert-WtRun (Invoke-WtForwards 'Add-WtSession 64101 1 50101 live -Change @{ Mute = @(16, 70) }' 300) @() ''
  }
  Test-WtCase 'End (plant fw5-ninety): A client that comes back 88 seconds into its silence, with 3 probes taken, is not ended' {
    Assert-WtRun (Invoke-WtForwards 'Add-WtSession 64101 1 50101 live -Change @{ Mute = @(1, 88) }' 300) @() ''
  }

  # --- What an end needs ------------------------------------------------------------------------------------------------
  Test-WtCase 'End (plant fw4-three-probes): At 90 seconds with 2 probes taken it is not ended, and is at the look after the third' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtTaker[50] = 'closed'" 130
    Assert-WtRun $r @('95 Ended a dead session on ports 8811 and 53147: nothing received for 95 s, 3 probes unanswered') '95 64101'
  }
  Test-WtCase 'End (plant fw6-first-probe): With 3 probes taken, the first of them under 55 seconds old, it is not ended until that one is 55 seconds old' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtTaker[30] = 'closed'" 130
    Assert-WtEqual ($r.Probes -join ', ') '30 8811 closed, 50 53147 64101, 70 8811 64101, 90 53147 64101' 'The probes'
    Assert-WtRun $r @('105 Ended a dead session on ports 8811 and 53147: nothing received for 105 s, 3 probes unanswered') '105 64101'
  }
  Test-WtCase 'Second read (plant fw7-second-read): Bytes received between the last look and the end keep the session, and its count starts again' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtOnOpen = { (Get-WtSession 64101).Bytes++ }" 200
    Assert-WtRun $r @("185 $ended") '185 64101'
  }
  foreach ($change in @(
      @('another start time', '(Get-WtSession 64101).Start = 5900'),
      @('no such process', 'Remove-WtSession 64101'),
      @('another connection', '(Get-WtSession 64101).Connections = @(New-WtRow 5 ''::1'' 22 50199 60001 $true)'),
      @('a connection that is no longer established', '(Get-WtSession 64101).Connections = @(New-WtRow 8 ''::1'' 22 50101 60001 $true)'),
      @('a process that no longer listens', '(Get-WtSession 64101).Ports = @()'),
      @('a process that listens on one of its ports alone', '(Get-WtSession 64101).Ports = @(53147)'),
      @('bytes that cannot be read', '$script:WtBytesFail = $true'))) {
    Test-WtCase "Second read (no plant: fw7 is the read's own): $($change[0]) ends nothing" {
      Assert-WtRun (Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtOnOpen = { $($change[1]) }" 94) @() ''
    }
  }
  Test-WtCase 'Probes (plant fw8-spacing): With both ports held by dead sessions of their own, the probes take turns and are 20 seconds apart over both' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead @(8811)`nAdd-WtSession 64102 2 50102 dead @(53147)" 160
    Assert-WtEqual ($r.Probes -join ', ') '30 8811 64101, 50 53147 64102, 70 8811 64101, 90 53147 64102, 110 8811 64101, 130 53147 64102' 'The probes'
    Assert-WtRun $r @('115 Ended a dead session on port 8811: nothing received for 115 s, 3 probes unanswered', '135 Ended a dead session on port 53147: nothing received for 130 s, 3 probes unanswered') '115 64101, 135 64102'
  }
  Test-WtCase 'Held up (no plant: the next case is its bound): A look 16 seconds after the one before starts every count again' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtLate[40] = 11" 160
    Assert-WtRun $r @("146 $ended") '146 64101'
  }
  Test-WtCase 'Held up (no plant: the log''s form): Looks that come late in a row are said once' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtLate = @{ 10 = 11; 26 = 11; 42 = 11; 63 = 11; 84 = 11; 100 = 11 }" 130
    Assert-WtRun $r @("58 $heldUp") ''
  }
  Test-WtCase 'Held up (no plant: which looks count is compared): One late look every 66 seconds is said, though most looks come in time, until 90 seconds pass without one' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtLate = @{ 40 = 11; 106 = 11; 172 = 11 }" 300
    Assert-WtRun $r @("127 $heldUp", "278 $ended") '278 64101'
  }
  Test-WtCase 'Held up (no plant: the log''s form): Late looks that also fail are said as both' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtLate = @{ 10 = 11; 26 = 11 }`n`$WtThrow = @(26, 42)" 60
    Assert-WtRun $r @('42 Left every port: the look failed (IOException)', "47 $heldUp") ''
  }
  Test-WtCase 'Held up (no plant: it is the control): A look 15 seconds after the one before does not' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtLate[40] = 10" 160
    Assert-WtRun $r @("90 $ended") '90 64101'
  }

  # --- Which connection is a session's --------------------------------------------------------------------------------------
  foreach ($match in @(
      @('no login line', '(no plant: fw9 is the match''s own)', '@{ Logins = @() }'),
      @('two login lines', '(plant fw9-match)', '@{ Logins = @(@{ At = 4600; Port = 50101 }, @{ At = 4700; Port = 50102 }) }'),
      @('a login line older than the parent', '(no plant: fw9 is the match''s own)', '@{ Logins = @(@{ At = 3999; Port = 50101 }) }'),
      @('no connection from that port', '(no plant: fw9 is the match''s own)', '@{ Connections = @() }'),
      @('two connections from that port', '(no plant: fw9 is the match''s own)', '@{ Connections = @((New-WtRow 5 ''::1'' 22 50101 60001 $true), (New-WtRow 5 ''127.0.0.1'' 22 50101 60001)) }'),
      @('a connection that is not established', '(no plant: fw9 is the match''s own)', '@{ Connections = @(New-WtRow 8 ''::1'' 22 50101 60001 $true) }'))) {
    Test-WtCase "Match $($match[1]): A session with $($match[0]) is left, said once, and tried again at the next look and then once a minute" {
      $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead -Change $($match[2])" 200
      Assert-WtRun $r (Format-WtLeft 5 $unmatched) ''
      Assert-WtEqual "$($r.Counters)|$($r.Probes.Count)" '|0' 'Counters turned on, and probes'
      Assert-WtEqual ($r.LogReads -join ', ') '0 65101, 5 65101, 65 65101, 125 65101, 185 65101' 'When the log was read'
    }
  }
  Test-WtCase 'Match (no plant: it is the control): A session whose login line comes a minute late is matched at the next try, and its silence counts from there' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead -Change @{ Logins = @() }`n`$WtAt[70] = { (Get-WtSession 64101).Logins = @(@{ At = 4600; Port = 50101 }) }" 230
    Assert-WtRun $r (@(Format-WtLeft 5 $unmatched) + "215 $ended") '215 64101'
  }
  Test-WtCase 'Match (plant fw15-second-try): A session whose login line cannot be read for the first second is matched at the next look, and nothing is said of it' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead -Change @{ Logins = @() }`n`$WtAt[1] = { (Get-WtSession 64101).Logins = @(@{ At = 4600; Port = 50101 }) }" 110
    Assert-WtRun $r @("95 $ended") '95 64101'
    Assert-WtEqual ($r.LogReads -join ', ') '0 65101, 5 65101' 'When the log was read'
  }
  Test-WtCase 'Match (plant fw14-ssh-port): A connection from the same remote port to another port of the host is not the session''s, which is matched and ended' {
    Assert-WtRun (Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtRows.Add((New-WtRow 5 '127.0.0.1' 50098 50101 60003))" 100) @("90 $ended") '90 64101'
  }
  Test-WtCase 'Match (plant fw13-no-command-line): A session whose parent''s command line cannot be read at first is unmatched, not another program, and is matched at the next try' {
    foreach ($none in "''", '$null', "' '") {
      $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead -Change @{ ParentCommand = $none }`n`$WtAt[3] = { (Get-WtSession 64101).ParentCommand = '`"C:\Windows\System32\OpenSSH\sshd.exe`" -R' }" 160
      Assert-WtRun $r @("95 $ended") '95 64101'
      Assert-WtEqual ($r.Processes -join ', ') '0 64101, 0 65101, 5 64101, 5 65101' 'When its processes were asked'
    }
  }
  Test-WtCase 'Match (no plant: it is the control): An IPv4 connection counts as an IPv6 one does' {
    Assert-WtRun (Invoke-WtForwards 'Add-WtSession 64101 1 50101 dead -Change @{ Connections = @(New-WtRow 5 ''192.0.2.7'' 22 50101 60001) }' 100) @("90 $ended") '90 64101'
  }
  foreach ($holder in @(
      @('is another program', '@{ Name = ''python.exe'' }'),
      @('has a parent that is not sshd', '@{ ParentName = ''services.exe'' }'),
      @('has a parent with no -R', '@{ ParentCommand = ''"C:\Windows\System32\OpenSSH\sshd.exe"'' }'),
      @('has a parent whose -R is not at its end', '@{ ParentCommand = ''"C:\Windows\System32\OpenSSH\sshd.exe" -R -E log'' }'),
      @('has no parent any more', '@{ ParentName = '''' }'),
      @('has a parent younger than itself', '@{ ParentStart = 5999 }'))) {
    Test-WtCase "Holder (no plant: one condition of six): One that $($holder[0]) is left and said once, and its log is not read" {
      $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead -Change $($holder[1])" 200
      Assert-WtRun $r (Format-WtLeft 5 $notSession) ''
      Assert-WtEqual "$($r.Counters)|$($r.Probes.Count)|$($r.LogReads.Count)" '|0|0' 'Counters, probes and log reads'
    }
  }
  Test-WtCase 'Lookup (no plant: when each came is compared): One holder at most is looked up at each look, the first seen first, and nothing is said of one that waits' {
    $r = Invoke-WtForwards (@(foreach ($i in 1..4) { "Add-WtSession 6410$i $i 5010$i live -Change @{ Logins = @() }" }) -join "`n") 85
    Assert-WtEqual ($r.LogReads -join ', ') '0 65101, 5 65102, 10 65103, 15 65104, 20 65101, 25 65102, 30 65103, 35 65104, 80 65101' 'When each was looked up'
    Assert-WtRun $r (Format-WtLeft 5 $unmatched) ''
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101`nAdd-WtSession 64102 2 50102`nAdd-WtSession 64103 3 50103" 60
    Assert-WtEqual ($r.LogReads -join ', ') '0 65101, 5 65102, 10 65103' 'When each session that is matched was looked up'
    Assert-WtRun $r @() ''
  }
  Test-WtCase 'Lookup (no plant: when it is ended is compared): Two slow lookups that are due together do not hold a look up for more than 15 seconds, and a dead session is ended' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`nAdd-WtSession 64102 2 50102 live @(8811) @{ Logins = @() }`nAdd-WtSession 64103 3 50103 live @(8811) @{ Logins = @() }`n`$WtSlow = @{ 65102 = 9; 65103 = 9 }" 150
    Assert-WtRun $r (@(Format-WtLeft 24 $unmatched 8811) + "105 $($ended -replace '90 s', '105 s')") '105 64101'
  }
  Test-WtCase 'Holder (no plant: it is the control): One that is left does not stop a dead session on the same port from being ended' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`nAdd-WtSession 64102 2 50102 dead -Change @{ Name = 'python.exe' }" 100
    Assert-WtRun $r (@(Format-WtLeft 10 $notSession) + "90 $ended") '90 64101'
  }
  Test-WtCase 'Holder (no plant: it is the control): A listener on another address or another port is no holder, and nothing is asked of its process' {
    $r = Invoke-WtForwards "foreach (`$a in '::1', '0.0.0.0', '127.0.0.2') { `$WtRows.Add((New-WtRow 2 `$a 8811 0 60004)) }" 60
    Assert-WtRun $r @() ''
    Assert-WtEqual "$($r.Processes.Count)|$($r.Probes.Count)" '0|0' 'Processes asked, and probes'
  }

  # --- The counter ----------------------------------------------------------------------------------------------------------
  Test-WtCase 'Counter (plant fw10-scope): It is turned on once for each matched connection, and for no other ssh connection' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101`nAdd-WtSession 64102 2 50102 live -Change @{ Logins = @() }`n`$WtRows.Add((New-WtRow 5 '192.0.2.7' 22 50103 60001))" 100
    Assert-WtEqual $r.Counters '0 50101' 'The counters turned on'
  }
  Test-WtCase 'Counter (no plant: fw12 is the reading''s own): One that is turned off gives no reading, and is turned on again at the next look: a live session is not ended, and a dead one''s count starts again' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 streaming`n`$WtAt[20] = { `$WtOn.Clear() }" 300
    Assert-WtRun $r @() ''
    Assert-WtEqual $r.Counters '0 50101, 25 50101' 'The counters turned on'
    Assert-WtRun (Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtAt[20] = { `$WtOn.Clear() }" 130) @("115 $ended") '115 64101'
  }
  Test-WtCase 'Counter (no plant: fw12 is the reading''s own): One that is turned off before the second read keeps the session, live or dead, and is turned on again at the next look' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 live -Change @{ Mute = @(1, 90) }`n`$WtOnOpen = { `$WtOn.Clear() }" 300
    Assert-WtRun $r @() ''
    Assert-WtEqual $r.Counters '0 50101, 95 50101' 'The counters turned on'
    Assert-WtRun (Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtOnOpen = { `$WtOn.Clear() }" 200) @("185 $ended") '185 64101'
  }
  foreach ($fault in @(@('be turned on', '$WtEnableFails'), @('be read', '$WtBytesFail'))) {
    Test-WtCase "Counter (no plant: it is said and nothing is done): One that cannot $($fault[0]) is said once, and the session is neither probed nor ended" {
      $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n$($fault[1]) = `$true" 200
      Assert-WtRun $r (Format-WtLeft 5 $noBytes) ''
      Assert-WtEqual $r.Probes.Count 0 'Probes'
    }
  }

  # --- What is said of what is left --------------------------------------------------------------------------------------------
  foreach ($taker in @(@('none of the holders', '60001'), @('nobody', '@()'), @('two holders', '@(64101, 64102)'))) {
    Test-WtCase "Taker (no plant: fw3 is the taker's own): A probe that the table gives to $($taker[0]) counts for no session, and is said once at the second" {
      $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead @(8811)`nAdd-WtSession 64102 2 50102 live @(8811)`n`$WtTaker['always'] = $($taker[1])" 200
      Assert-WtRun $r (Format-WtLeft 50 $noTaker 8811) ''
    }
  }
  Test-WtCase 'Said (no plant: the log''s form): A line is written at the second look in a row, once, and again only after it did not hold' {
    $r = Invoke-WtForwards @'
$python = { Add-WtSession 64101 1 50101 dead @(8811) @{ Name = 'python.exe' } }
. $python
$WtAt[12] = { Remove-WtSession 64101 }
$WtAt[22] = $python
$WtAt[27] = { Remove-WtSession 64101 }
$WtAt[37] = $python
'@ 80
    Assert-WtRun $r (@(Format-WtLeft 5 $notSession 8811) + @(Format-WtLeft 45 $notSession 8811)) ''
  }
  $fourEnds = '90 64101, 95 64101, 100 64101, 105 64101'
  foreach ($fault in @(@('whose handle cannot be opened', '$WtOpenFails = $true', ''), @('that Windows refuses to end', '$WtStop = ''refused''', $fourEnds), @('that is still there after the end', '$WtStop = ''asked''', $fourEnds))) {
    Test-WtCase "End (no plant: it is said and tried again): A dead session $($fault[0]) is said once at the second look, and tried at each" {
      $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n$($fault[1])" 110
      Assert-WtRun $r (Format-WtLeft 95 $noEnd) $fault[2]
    }
  }
  Test-WtCase 'End (no plant: the log''s form): One that was asked and not seen in 2 seconds is logged at the look that finds the process gone, once, with the counts of when it was asked' {
    foreach ($gone in 'Remove-WtSession 64101', '(Get-WtSession 64101).Start = 5900; $script:WtStop = ''gone''') {
      Assert-WtRun (Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtStop = 'asked'`n`$WtAt[93] = { $gone }" 130) @("95 $ended") '90 64101'
    }
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtStop = 'asked'`n`$WtAt[103] = { Remove-WtSession 64101 }" 130
    Assert-WtRun $r (@(Format-WtLeft 95 $noEnd) + "105 $ended") '90 64101, 95 64101, 100 64101'
  }
  Test-WtCase 'End (no plant: the log''s form): One that Windows refused, whose process then goes by itself, is not logged as ended' {
    Assert-WtRun (Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtStop = 'refused'`n`$WtAt[93] = { Remove-WtSession 64101 }" 130) @() '90 64101'
  }
  Test-WtCase 'Failed look (no plant: the loop goes on): One that throws is not said, and the next goes on with the same count' {
    Assert-WtRun (Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtThrow = @(40)" 100) @("90 $ended") '90 64101'
  }
  Test-WtCase 'Failed look (no plant: the loop goes on): Those that throw in a row are said once, by the exception''s type alone, and the counts start again after 15 seconds of them' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtThrow = @(40, 45, 50, 160, 165)" 180
    $failed = 'Left every port: the look failed (IOException)'
    Assert-WtRun $r @("45 $failed", "145 $ended", "165 $failed") '145 64101'
  }

  # --- What is kept -----------------------------------------------------------------------------------------------------------
  Test-WtCase 'Kept (no plant: the look''s cost): CIM and the log are asked once for a session, however long it lives' {
    $r = Invoke-WtForwards 'Add-WtSession 64101 1 50101' 600
    Assert-WtEqual "$($r.Processes -join ', ')|$($r.LogReads -join ', ')" '0 64101, 0 65101|0 65101' 'What was asked'
  }
  Test-WtCase 'Kept (no plant: read at the run''s end): Nothing is kept of a process that is gone' {
    $r = Invoke-WtForwards 'foreach ($i in 0..39) { $id = 64200 + $i; $WtAt[1 + 5 * $i] = [scriptblock]::Create("`$script:WtSessions.Clear(); Add-WtSession $id $i $(50200 + $i)") }' 250
    Assert-WtRun $r @() ''
    Assert-WtEqual $r.Kept '250 1' 'What is kept at the end'
  }
  Test-WtCase 'Kept (no plant: read by the end''s time): A process''s number that another session has now carries nothing over' {
    $r = Invoke-WtForwards "Add-WtSession 64101 1 50101 dead`n`$WtAt[58] = { Remove-WtSession 64101; Add-WtSession 64101 9 50109 dead }" 160
    Assert-WtRun $r @("150 $ended") '150 64101'
    Assert-WtEqual $r.Counters '0 50101, 60 50109' 'The counters turned on'
  }

  # --- The real functions that need no sshd and no SYSTEM --------------------------------------------------------------------
  Test-WtCase 'Real (no plant: this file''s own listener and connection): The table names a listener, its process and both ends of a connection, over IPv4 and IPv6, and a probe names its taker' {
    $source = @(Find-WtAst { param($n) $n -is [Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ceq 'Add-Type' })
    Assert-WtEqual $source.Count 1 'Calls of Add-Type'
    . ([scriptblock]::Create($source[0].Extent.Text))
    foreach ($name in 'Read-ForwardsTable', 'Invoke-ForwardsProbe') { . (Get-WtFunction $name) }
    foreach ($address in [Net.IPAddress]::Loopback, [Net.IPAddress]::IPv6Loopback) {
      $isV6 = $address.AddressFamily -eq [Net.Sockets.AddressFamily]::InterNetworkV6
      $listener = [Net.Sockets.TcpListener]::new($address, 0)
      $client = [Net.Sockets.TcpClient]::new($address.AddressFamily)
      try {
        $listener.Start()
        $port = $listener.LocalEndpoint.Port
        $client.Connect($address, $port)
        $own = $client.Client.LocalEndPoint.Port
        $rows = @(Read-ForwardsTable | Where-Object { $_.V6 -eq $isV6 -and $_.Id -eq $PID })
        $words = @($rows | Where-Object { $port -in $_.LocalPort, $_.RemotePort } | ForEach-Object { "$($_.State) $($_.LocalAddress) $($_.LocalPort -eq $port) $(if ($_.State -eq 5) { $_.RemotePort -in $port, $own })".Trim() } | Sort-Object)
        Assert-WtEqual ($words -join ', ') "2 $address True, 5 $address False True, 5 $address True True" 'The rows of the listener and its connection'
        Assert-WtEqual @($rows | ForEach-Object { $_.Key } | Sort-Object -Unique).Count $rows.Count 'Keys that differ'
        if (-not $isV6) { $probe = Invoke-ForwardsProbe $port; Assert-WtEqual "$($probe.Opened) $($probe.Takers -join '+')" "True $PID" 'The probe' }
      } finally { $client.Dispose(); $listener.Stop() }
    }
    Assert-WtEqual (Invoke-ForwardsProbe $port).Opened $false 'A probe of a port with no listener'
  }
  Test-WtCase 'Real (plant fw12-flag): The bytes of a connection whose counter is not on are no reading, over IPv4 and IPv6' {
    foreach ($address in [Net.IPAddress]::Loopback, [Net.IPAddress]::IPv6Loopback) {
      $listener = [Net.Sockets.TcpListener]::new($address, 0)
      $client = [Net.Sockets.TcpClient]::new($address.AddressFamily)
      try {
        $listener.Start()
        $port = $listener.LocalEndpoint.Port
        $client.Connect($address, $port)
        $rows = @([AgentspaceTcp]::Read() | Where-Object { $_.State -eq 5 -and $_.LocalPort -eq $port })
        Assert-WtEqual $rows.Count 1 'The rows of the connection'
        # This turns nothing on, so it asks nothing of the machine but the reading.
        $bytes = [AgentspaceTcp]::BytesIn($rows[0])
        Assert-Wt ($null -eq $bytes) ("A counter that is not on gave a number, over {0}" -f $address.AddressFamily)
      } finally { $client.Dispose(); $listener.Stop() }
    }
  }
  Test-WtCase 'Real (no plant: this file''s own processes): A type that cannot be made is one line in the log and exit 1, a log that cannot be written is silent, and one that can goes on' {
    $setUp = @(Find-WtAst { param($n) $n -is [Management.Automation.Language.TryStatementAst] -and $n.Body.Statements.Count -eq 1 -and $n.Body.Statements[0].Extent.Text.StartsWith('Add-Type ') })
    Assert-WtEqual $setUp.Count 1 'Places that make the type'
    $code = $setUp[0].Extent.Text
    $broken = $code.Replace('public static class AgentspaceTcp {', 'public static class AgentspaceTcp { broken')
    Assert-Wt ($broken -cne $code) 'The type MUST be broken for this case'
    foreach ($run in @(@('broken', $broken, $true, '1|', $true), @('broken, with no log', $broken, $false, '1|', $false), @('whole', $code, $true, '0|went on', $false))) {
      $dir = New-WtCase -TestHome $testHome
      $logPath = Join-Path $dir $(if ($run[2]) { 'forwards.log' } else { 'none\forwards.log' })
      $driver = Join-Path $dir 'driver.ps1'
      Write-WtText -TestHome $testHome -Path $driver -Text ("`$ErrorActionPreference = 'Stop'`r`n`$logPath = '" + $logPath.Replace("'", "''") + "'`r`n" + (Get-WtFunction 'Write-ForwardsLine') + "`r`n" + $run[1] + "`r`n'went on'`r`n")
      $r = Invoke-WtScript -TestHome $testHome -ScriptPath $driver -Arguments @() -TimeoutSeconds 60 -Seam @{ POWERSHELL_TELEMETRY_OPTOUT = '1' }
      Assert-WtEqual "$($r.ExitCode)|$($r.Stdout.Trim())$($r.Stderr.Trim())" $run[3] ('What it gave: ' + $run[0])
      Assert-WtEqual ([IO.File]::Exists($logPath)) $run[4] ('Whether it has a log: ' + $run[0])
      if ($run[4]) { Assert-Wt ((Read-WtText -Path $logPath) -cmatch '^\S+Z Could not start \([A-Za-z]*Exception\)\n$') ('The line: ' + (Read-WtText -Path $logPath)) }
    }
  }
  Test-WtCase 'Real (no plant: this file''s own child): A process''s start is the same by both reads, and its end is by an open handle' {
    foreach ($name in 'Get-ForwardsStart', 'Get-ForwardsProcess', 'Open-ForwardsHolder', 'Stop-ForwardsHolder', 'Close-ForwardsHolder') { . (Get-WtFunction $name) }
    $child = Start-Process -FilePath $script:WtPwsh -ArgumentList '-NoProfile', '-Command', 'Start-Sleep 60 # -R' -WindowStyle Hidden -PassThru
    try {
      $facts = Get-ForwardsProcess $child.Id
      Assert-WtEqual "$($facts.Name) $($facts.ParentId)" "pwsh.exe $PID" 'Its name and its parent'
      Assert-Wt $facts.CommandLine.EndsWith(' -R') 'Its command line''s end'
      Assert-Wt ([Math]::Abs($facts.Started - (Get-ForwardsStart $child.Id)) -lt 100000) 'Its start by both reads, within 10 ms'
      $handle = Open-ForwardsHolder $child.Id
      Assert-WtEqual (Stop-ForwardsHolder $handle) 'gone' 'The end'
      Close-ForwardsHolder $handle
      Assert-Wt $child.WaitForExit(5000) 'It MUST be gone'
      Assert-WtEqual "$(Get-ForwardsProcess $child.Id)|$(Get-ForwardsStart $child.Id)|$(Open-ForwardsHolder $child.Id)" '||' 'What is read of a process that is gone'
    } finally { if (-not $child.HasExited) { $child.Kill() } }
  }
  Test-WtCase 'Real (no plant: sshd''s own words): A login is read from the line that Windows'' sshd writes for it, over IPv4 and IPv6, and from no other of its lines' {
    # As sshd 9.5p2 wrote them on a Windows Server 2025 host on 2026-12-29, with made-up ports and names. The second, of IPv4
    # and a plain key, is made after the first: every login there came over ::1 with a certificate.
    $failure = ''
    function Get-WinEvent {
      [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSAvoidOverwritingBuiltInCmdlets', '', Justification = 'A stand-in for sshd''s log')]
      param($LogName, $FilterXPath)
      if ($failure) { Write-Error -Message "$LogName, $FilterXPath" -ErrorId $failure -Category ObjectNotFound -ErrorAction Stop }
      foreach ($text in 'sshd: Accepted publickey for agent from ::1 port 50101 ssh2: ED25519-CERT SHA256:x ID y (serial 0) CA ED25519 SHA256:z', 'sshd: Accepted publickey for agent from 192.0.2.1 port 50102 ssh2: ED25519 SHA256:x',
        'sshd: Received disconnect from ::1 port 50103:11: disconnected by user', 'sshd: Disconnected from ::1 port 50104', 'sshd: Timeout, client not responding from ::1 port 50105', 'sshd: Server listening on :: port 22.') {
        [pscustomobject]@{ Message = $text; TimeCreated = [DateTime]::new(2026, 12, 29, 15, 0, 0, [DateTimeKind]::Local) }
      }
    }
    . (Get-WtFunction 'Read-ForwardsLogins')
    $logins = @(Read-ForwardsLogins 4)
    Assert-WtEqual (@($logins | ForEach-Object { $_.Port }) -join ' ') '50101 50102' 'The clients'' ports'
    Assert-WtEqual $logins[0].At ([DateTime]::new(2026, 12, 29, 15, 0, 0, [DateTimeKind]::Local).ToUniversalTime().Ticks) 'The time of a login, in UTC'
    $failure = 'NoMatchingEventsFound'
    Assert-WtEqual @(Read-ForwardsLogins 4).Count 0 'Logins when the log has no line of that process'
    $failure = 'NoMatchingLogsFound'
    $said = try { [void](Read-ForwardsLogins 4); 'an answer' } catch { 'an error' }
    Assert-WtEqual $said 'an error' 'When there is no log'
  }
  Test-WtCase 'Real (no plant: this file''s own log): A log line is the UTC time and the text, and a log past 1 MiB is renamed over forwards.log.1 first' {
    . (Get-WtFunction 'Write-ForwardsLine')
    $logPath = Join-Path (New-WtCase -TestHome $testHome) 'forwards.log'
    Write-ForwardsLine 'One'
    Write-ForwardsLine 'Two'
    Assert-Wt ((Read-WtText -Path $logPath) -cmatch '^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ One\n\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ Two\n$') 'The two lines'
    foreach ($size in 1048576, 1048577) {
      [IO.File]::WriteAllText($logPath, 'x' * $size)
      Write-ForwardsLine 'Next'
      Assert-WtEqual ([IO.File]::Exists($logPath + '.1')) ($size -gt 1048576) "Whether a log of $size bytes was renamed"
    }
    Assert-WtEqual (@(Get-WtLines -Text (Read-WtText -Path $logPath)).Count) 1 'The lines of the new log'
  }

  Test-WtCase 'Real (no plant: isolation): Nothing was written outside the throwaway home' { Assert-WtRealMarkUnchanged -Before $realBefore }
} finally {
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
