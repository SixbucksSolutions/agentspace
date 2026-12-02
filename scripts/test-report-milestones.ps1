# Test of scripts\report-milestones.ps1's active hours across a restart (E1.1-T01-S03, #0326; D134, pins P5 to
# P9). Process tool, not product (D28).
# RFC 2119 keywords; the capitals are load-bearing.
#
# Run: pwsh -NoProfile -File scripts\test-report-milestones.ps1 [-Script <path>]
#
# What it does:
#   1. Runs the reporter under test once per case, as a child `pwsh -NoProfile -File <reporter> [-DryRun]`, with
#      USERPROFILE, HOME and AGENTSPACE_STATE_DIR pointed into a throwaway home under target\reporter\homes\<case>\
#      in this checkout, LOCALAPPDATA, APPDATA, TMP and TEMP inside that home, and the reporter's three test seams
#      (P9) set: AGENTSPACE_REPORTER_CONFIG to a planted milestones.json, and AGENTSPACE_REPORTER_LOCALSWIM and
#      AGENTSPACE_REPORTER_SWIMCOACH to stand-ins the case writes into the home. LOCALSWIM_TOKEN and LOCALSWIM_URL
#      are removed from the child's environment, so a stand-in that sees either one saw the board watcher's env.ps1.
#   2. Prints one line for each case, `PASS <case>` or `FAIL <case>: <why>`, then a count line, and exits 0 when
#      every case passed and 1 otherwise.
#
# The stand-ins print to the stream the real programs print to: the localswim stand-in prints the board's JSON on
# stdout, as `localswim board get --view lanes` does; the swimcoach stand-in prints, on stdout, the JSON body it
# was given with --dry-run, and one line without it, as swimcoach's report does (swimcoach-reporting.md, "Exit
# codes"). Each also appends one line per call to a log in its home, saying which program it is, its arguments,
# and yes or no for whether LOCALSWIM_TOKEN or LOCALSWIM_URL was set and whether USERPROFILE, HOME and
# AGENTSPACE_STATE_DIR were inside its home. The swimcoach stand-in also keeps each body it was given.
#
# A case name that ends in `(plant <id>-<name>)` is a case that MUST fail on that plant (scripts\plant-verdict.ps1
# reads the tag). The plants are kept out of the tree: pl01-no-reset removes the reset of the total for a changed
# start, and pl02-reset-no-start applies that reset to an entry with no recorded start. A case with no tag proves
# no plant.
#
# Rules this test keeps:
#   - It MUST refuse to run a child, before it starts it, unless USERPROFILE, HOME and AGENTSPACE_STATE_DIR all lie
#     inside the case's throwaway home under target\reporter\homes\, and none of them is the profile folder the test
#     started with. It prints only yes or no.
#   - It MUST NOT read, list or hash the real %USERPROFILE%\.agentspace, MUST NOT run the real localswim or
#     swimcoach, and MUST NOT write outside target\reporter\ of this checkout. It MUST NOT use %TEMP%.
#   - It runs no toolchain program under the moved home: only pwsh and cmd.
#   - A line it prints MUST NOT hold a value read from a child's output, a path or a captured environment.
param([string]$Script = (Join-Path $PSScriptRoot 'report-milestones.ps1'))
$ErrorActionPreference = 'Stop'

$startProfile = [string]$env:USERPROFILE
$startHome = [string]$env:HOME
$root = Split-Path -Parent $PSScriptRoot
$workRoot = [IO.Path]::GetFullPath((Join-Path $root 'target\reporter'))
$homesRoot = Join-Path $workRoot 'homes'
$scriptPath = [IO.Path]::GetFullPath($Script)
$pwshPath = [Environment]::ProcessPath
$utf8 = [Text.UTF8Encoding]::new($false)

$script:passed = 0
$script:failed = 0
$script:runs = 0
$script:dryReports = 0
$script:savedReports = 0
$script:homes = [Collections.Generic.List[string]]::new()

# The planted milestone, its card and the board. The start is milestones.json's text, with its Z.
$milestoneName = 'v9.9-T01'
$newStart = '2026-12-02T15:00:00Z'
$oldStart = '2026-12-01T09:00:00Z'
$sameInstantOtherText = '2026-12-02T15:00:00+00:00'
$config = '{"milestones":[{"name":"' + $milestoneName + '","start":"' + $newStart + '","cap_hours":3,"tickets":[9001]}]}' + "`n"
# Card 9001 sits in Ready For Work, so no pass adds time and every total is exact.
$board = '{"lanes":[{"id":"lane-rfw","key":"ready_for_work"},{"id":"lane-ip","key":"in_progress"}],"cards":[{"ticket":9001,"lane_id":"lane-rfw","title":"E9.9-T01-S01: planted"}]}'

function Write-Report([string]$Name, [bool]$Ok, [string]$Why) {
  if ($Ok) { $script:passed++; Write-Output "PASS $Name" }
  else { $script:failed++; Write-Output "FAIL ${Name}: $Why" }
}

function Test-Inside([string]$Path, [string]$Folder) {
  if ([string]::IsNullOrEmpty($Path)) { return $false }
  $p = [IO.Path]::GetFullPath($Path).TrimEnd('\', '/')
  $f = [IO.Path]::GetFullPath($Folder).TrimEnd('\', '/')
  [string]::Equals($p, $f, [StringComparison]::OrdinalIgnoreCase) -or $p.StartsWith($f + '\', [StringComparison]::OrdinalIgnoreCase)
}

function Test-RealProfile([string]$Path) {
  foreach ($real in @($startProfile, $startHome)) {
    if ($real -ne '' -and [string]::Equals(([IO.Path]::GetFullPath($Path)).TrimEnd('\', '/'), ([IO.Path]::GetFullPath($real)).TrimEnd('\', '/'), [StringComparison]::OrdinalIgnoreCase)) { return $true }
  }
  $false
}

# The stand-ins' scripts. Each takes its home from its own folder, and prints no path and no environment value.
$standinLocalswim = @'
$ErrorActionPreference = 'Stop'
$home_ = Split-Path -Parent $PSScriptRoot
function Test-In([string]$v) {
  if ([string]::IsNullOrEmpty($v)) { return 'no' }
  $p = [IO.Path]::GetFullPath($v).TrimEnd('\')
  if ($p.StartsWith($home_ + '\', [StringComparison]::OrdinalIgnoreCase) -or [string]::Equals($p, $home_, [StringComparison]::OrdinalIgnoreCase)) { 'yes' } else { 'no' }
}
$token = if ([string]::IsNullOrEmpty($env:LOCALSWIM_TOKEN) -and [string]::IsNullOrEmpty($env:LOCALSWIM_URL)) { 'no' } else { 'yes' }
$line = "localswim args=$($args -join ' ') credential=$token profile=$(Test-In $env:USERPROFILE) home=$(Test-In $env:HOME) state=$(Test-In $env:AGENTSPACE_STATE_DIR)"
[IO.File]::AppendAllText((Join-Path $home_ 'standin-calls.log'), $line + "`n")
[Console]::Out.Write([IO.File]::ReadAllText((Join-Path $PSScriptRoot 'board.json')))
exit 0
'@
$standinSwimcoach = @'
$ErrorActionPreference = 'Stop'
$home_ = Split-Path -Parent $PSScriptRoot
function Test-In([string]$v) {
  if ([string]::IsNullOrEmpty($v)) { return 'no' }
  $p = [IO.Path]::GetFullPath($v).TrimEnd('\')
  if ($p.StartsWith($home_ + '\', [StringComparison]::OrdinalIgnoreCase) -or [string]::Equals($p, $home_, [StringComparison]::OrdinalIgnoreCase)) { 'yes' } else { 'no' }
}
$body = [Console]::In.ReadToEnd().Trim()
$token = if ([string]::IsNullOrEmpty($env:LOCALSWIM_TOKEN) -and [string]::IsNullOrEmpty($env:LOCALSWIM_URL)) { 'no' } else { 'yes' }
$line = "swimcoach args=$($args -join ' ') credential=$token profile=$(Test-In $env:USERPROFILE) home=$(Test-In $env:HOME) state=$(Test-In $env:AGENTSPACE_STATE_DIR)"
[IO.File]::AppendAllText((Join-Path $home_ 'standin-calls.log'), $line + "`n")
[IO.File]::AppendAllText((Join-Path $home_ 'standin-bodies.log'), $body + "`n")
if ($args -contains '--dry-run') { [Console]::Out.WriteLine($body) }
else { [Console]::Out.WriteLine('Stored by the swimcoach stand-in.') }
exit 0
'@

# A throwaway home with the stand-ins, the planted milestones.json and, when given, a planted state file. It refuses,
# before anything is made, a path that is the real profile or lies outside the work folder.
function New-Home([string]$Case, $State) {
  $p = [IO.Path]::GetFullPath((Join-Path $homesRoot $Case))
  $real = Test-RealProfile $p
  if ($real -or -not $p.StartsWith($homesRoot + '\', [StringComparison]::OrdinalIgnoreCase)) {
    Write-Output "Refused: the throwaway home is the real profile folder or lies outside the work folder: $(if ($real) { 'yes' } else { 'no' })."
    exit 1
  }
  if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Recurse -Force }
  foreach ($d in @('.agentspace', 'tmp', 'AppData\Local', 'AppData\Roaming', 'standins')) { [void](New-Item -ItemType Directory -Force -Path (Join-Path $p $d)) }
  $s = Join-Path $p 'standins'
  [IO.File]::WriteAllText((Join-Path $s 'standin-localswim.ps1'), $standinLocalswim, $utf8)
  [IO.File]::WriteAllText((Join-Path $s 'standin-swimcoach.ps1'), $standinSwimcoach, $utf8)
  foreach ($n in @('localswim', 'swimcoach')) {
    [IO.File]::WriteAllText((Join-Path $s "$n.cmd"), "@`"$pwshPath`" -NoProfile -NonInteractive -File `"%~dp0standin-$n.ps1`" %*`r`n", $utf8)
  }
  [IO.File]::WriteAllText((Join-Path $s 'board.json'), $board, $utf8)
  [IO.File]::WriteAllText((Join-Path $p 'milestones.json'), $config, $utf8)
  if ($null -ne $State) { [IO.File]::WriteAllText((Join-Path $p '.agentspace\swimcoach-last.json'), $State, $utf8) }
  $script:homes.Add($p)
  $p
}

# One run of the reporter. It refuses, before the child starts, an environment that is not wholly inside the home.
# True only when USERPROFILE, HOME and AGENTSPACE_STATE_DIR of $Envs all lie inside $HomeDir, which lies inside the work
# folder's homes, and none of them is the profile folder the test started with.
function Test-HomeEnv($Envs, [string]$HomeDir) {
  foreach ($k in @('USERPROFILE', 'HOME', 'AGENTSPACE_STATE_DIR')) {
    $v = [string]$Envs[$k]
    if (-not ((Test-Inside $v $HomeDir) -and (Test-Inside $v $homesRoot)) -or (Test-RealProfile $v)) { return $false }
  }
  $true
}

# $Reports says whether the run is due to report: a run whose state holds a report less than 5 minutes old sends none.
function Invoke-Reporter([string]$HomeDir, [bool]$DryRun, [bool]$Reports = $true) {
  $envs = [ordered]@{
    USERPROFILE                   = $HomeDir
    HOME                          = $HomeDir
    AGENTSPACE_STATE_DIR          = Join-Path $HomeDir '.agentspace'
    LOCALAPPDATA                  = Join-Path $HomeDir 'AppData\Local'
    APPDATA                       = Join-Path $HomeDir 'AppData\Roaming'
    TMP                           = Join-Path $HomeDir 'tmp'
    TEMP                          = Join-Path $HomeDir 'tmp'
    AGENTSPACE_REPORTER_CONFIG    = Join-Path $HomeDir 'milestones.json'
    AGENTSPACE_REPORTER_LOCALSWIM = Join-Path $HomeDir 'standins\localswim.cmd'
    AGENTSPACE_REPORTER_SWIMCOACH = Join-Path $HomeDir 'standins\swimcoach.cmd'
  }
  if (-not (Test-HomeEnv $envs $HomeDir)) {
    Write-Output "Refused: USERPROFILE, HOME or AGENTSPACE_STATE_DIR is not inside the case's throwaway home: yes."
    exit 1
  }
  $psi = [Diagnostics.ProcessStartInfo]::new($pwshPath)
  foreach ($a in @('-NoProfile', '-NonInteractive', '-File', $scriptPath)) { $psi.ArgumentList.Add($a) }
  if ($DryRun) { $psi.ArgumentList.Add('-DryRun') }
  $psi.WorkingDirectory = $HomeDir
  $psi.UseShellExecute = $false
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  foreach ($k in $envs.Keys) { $psi.Environment[$k] = $envs[$k] }
  foreach ($k in @('LOCALSWIM_TOKEN', 'LOCALSWIM_URL')) { [void]$psi.Environment.Remove($k) }
  $proc = [Diagnostics.Process]::Start($psi)
  $errTask = $proc.StandardError.ReadToEndAsync()
  $out = $proc.StandardOutput.ReadToEnd()
  $proc.WaitForExit()
  $script:runs++
  if ($Reports) { if ($DryRun) { $script:dryReports++ } else { $script:savedReports++ } }
  [pscustomobject]@{ Code = $proc.ExitCode; Output = $out + $errTask.Result }
}

function Get-StateFile([string]$HomeDir) { Join-Path $HomeDir '.agentspace\swimcoach-last.json' }
function Get-Bytes([string]$File) {
  if (Test-Path -LiteralPath $File -PathType Leaf) { return , [IO.File]::ReadAllBytes($File) }
  return , ([byte[]]@())
}
function Test-SameBytes([byte[]]$A, [byte[]]$B) { [Convert]::ToBase64String($A) -ceq [Convert]::ToBase64String($B) }

# The bodies the swimcoach stand-in was given in a home, each read back as JSON.
function Get-Bodies([string]$HomeDir) {
  $f = Join-Path $HomeDir 'standin-bodies.log'
  if (-not (Test-Path -LiteralPath $f)) { return @() }
  @([IO.File]::ReadAllLines($f) | Where-Object { $_ -ne '' } | ForEach-Object { try { $_ | ConvertFrom-Json -DateKind String } catch { $null } })
}
# The one report of the planted milestone in a home, or $null when there is not exactly one.
function Get-OneReport([string]$HomeDir) {
  $mine = @(Get-Bodies $HomeDir | Where-Object { $_ -and $_.milestone -ceq $milestoneName })
  if ($mine.Count -ne 1) { return $null }
  $mine[0]
}
# The planted milestone's state entry after a saving run, read as text (P7), or $null.
function Get-Entry([string]$HomeDir) {
  $f = Get-StateFile $HomeDir
  if (-not (Test-Path -LiteralPath $f)) { return $null }
  try { $s = [IO.File]::ReadAllText($f) | ConvertFrom-Json -AsHashtable -DateKind String } catch { return $null }
  $s[$milestoneName]
}
function Test-Total($Value, [double]$Want) { ($null -ne $Value) -and ([Math]::Abs([double]$Value - $Want) -lt 1e-9) }

function New-State([string]$Entry) { '{"' + $milestoneName + '":' + $Entry + '}' }
$restarted = New-State ('{"active":4.6,"start":"' + $oldStart + '"}')
$unchanged = New-State ('{"active":1.25,"start":"' + $newStart + '"}')
$noStart = New-State '{"active":1.25}'
$sameInstant = New-State ('{"active":1.25,"start":"' + $sameInstantOtherText + '"}')

# --- The refusal is live: it refuses the profile the test started with, and a folder beside the home ----------------
$guardHome = [IO.Path]::GetFullPath((Join-Path $homesRoot 'guard'))
$inHome = @{ USERPROFILE = $guardHome; HOME = $guardHome; AGENTSPACE_STATE_DIR = (Join-Path $guardHome '.agentspace') }
Write-Report 'guard-accepts-a-home-inside' (Test-HomeEnv $inHome $guardHome) 'the refusal refused an environment wholly inside the throwaway home'
foreach ($k in @('USERPROFILE', 'HOME', 'AGENTSPACE_STATE_DIR')) {
  $real = $inHome.Clone(); $real[$k] = if ($startProfile) { $startProfile } else { $workRoot }
  Write-Report "guard-refuses-the-real-profile-as-$k" (-not (Test-HomeEnv $real $guardHome)) "the refusal let $k be the profile the test started with"
  $beside = $inHome.Clone(); $beside[$k] = Join-Path $homesRoot 'guard-beside'
  Write-Report "guard-refuses-a-folder-beside-the-home-as-$k" (-not (Test-HomeEnv $beside $guardHome)) "the refusal let $k lie outside the case's home"
}

# --- With -DryRun: the total each state puts on Terry's phone, and no state written ----------------------------------
foreach ($c in @(
    @{ Case = 'dry-restarted'; State = $restarted; Want = 0.0; Outcome = 'reports-0-for-a-changed-start'; Tag = ' (plant pl01-no-reset)'; Why = 'the report did not carry 0 active hours for a milestone whose start changed' },
    @{ Case = 'dry-unchanged'; State = $unchanged; Want = 1.25; Outcome = 'keeps-the-total-for-the-same-start'; Tag = ''; Why = 'the report did not carry the recorded total for an unchanged start' },
    @{ Case = 'dry-no-start'; State = $noStart; Want = 1.25; Outcome = 'keeps-the-total-of-an-entry-with-no-start'; Tag = ' (plant pl02-reset-no-start)'; Why = 'the report did not carry the recorded total for an entry with no recorded start' },
    @{ Case = 'dry-same-instant-other-text'; State = $sameInstant; Want = 0.0; Outcome = 'compares-starts-as-text'; Tag = ' (plant pl01-no-reset)'; Why = 'the report did not carry 0 active hours for a start of other text at the same instant' }
  )) {
  $h = New-Home $c.Case $c.State
  $before = Get-Bytes (Get-StateFile $h)
  $r = Invoke-Reporter $h $true
  Write-Report "$($c.Case) exit-0" ($r.Code -eq 0) 'the reporter did not exit 0'
  $rep = Get-OneReport $h
  Write-Report "$($c.Case) $($c.Outcome)$($c.Tag)" (($null -ne $rep) -and (Test-Total $rep.active_hours $c.Want)) $c.Why
  Write-Report "$($c.Case) writes-no-state" (Test-SameBytes $before (Get-Bytes (Get-StateFile $h))) 'the dry run changed the state file'
  Write-Report "$($c.Case) writes-no-milestones-copy" (-not (Test-Path -LiteralPath (Join-Path $h '.agentspace\milestones'))) 'the dry run wrote the milestones copy'
}

# --- Without -DryRun: what the state file records, against the stand-ins alone --------------------------------------
# (a) A changed start: the total is 0 and the new start recorded as milestones.json's text, Z and all.
$h = New-Home 'save-restarted' $restarted
$r = Invoke-Reporter $h $false
Write-Report 'save-restarted exit-0' ($r.Code -eq 0) 'the reporter did not exit 0'
$e = Get-Entry $h
Write-Report 'save-restarted total-is-0 (plant pl01-no-reset)' (($null -ne $e) -and (Test-Total $e['active'] 0.0)) 'the state did not record 0 active hours for a milestone whose start changed'
Write-Report 'save-restarted records-the-new-start-as-text' (($null -ne $e) -and ([string]$e['start'] -ceq $newStart)) 'the state did not record the new start as milestones.json''s exact text'
# A second pass reads the start it recorded, so the reset total is not reset again, and stays the same text. The first
# pass's report is under 5 minutes old, so this one sends none.
$r = Invoke-Reporter $h $false $false
$e = Get-Entry $h
Write-Report 'save-restarted second-pass-exit-0' ($r.Code -eq 0) 'the reporter did not exit 0 on the second pass'
Write-Report 'save-restarted second-pass-keeps-the-start' (($null -ne $e) -and ([string]$e['start'] -ceq $newStart)) 'a second pass changed the recorded start'
Write-Report 'save-restarted second-pass-keeps-the-total-at-0 (plant pl01-no-reset)' (($null -ne $e) -and (Test-Total $e['active'] 0.0)) 'a second pass changed the total'
# (b) The same start: the total and the start are kept.
$h = New-Home 'save-unchanged' $unchanged
$r = Invoke-Reporter $h $false
$e = Get-Entry $h
Write-Report 'save-unchanged exit-0' ($r.Code -eq 0) 'the reporter did not exit 0'
Write-Report 'save-unchanged keeps-the-total' (($null -ne $e) -and (Test-Total $e['active'] 1.25)) 'the state did not keep the total for an unchanged start'
Write-Report 'save-unchanged keeps-the-start' (($null -ne $e) -and ([string]$e['start'] -ceq $newStart)) 'the state did not keep the start as recorded'
# (c) No recorded start: the total is kept and the start the pass read is recorded.
$h = New-Home 'save-no-start' $noStart
$r = Invoke-Reporter $h $false
$e = Get-Entry $h
Write-Report 'save-no-start exit-0' ($r.Code -eq 0) 'the reporter did not exit 0'
Write-Report 'save-no-start keeps-the-total (plant pl02-reset-no-start)' (($null -ne $e) -and (Test-Total $e['active'] 1.25)) 'the state did not keep the total of an entry with no recorded start'
Write-Report 'save-no-start records-the-start-as-text' (($null -ne $e) -and ([string]$e['start'] -ceq $newStart)) 'the state did not record the start the pass read, as milestones.json''s exact text'
# The state folder is AGENTSPACE_STATE_DIR: the keeper's milestones copy lands there, inside the home.
Write-Report 'save-no-start writes-the-copy-in-the-state-folder' (Test-Path -LiteralPath (Join-Path $h '.agentspace\milestones\agentspace.json') -PathType Leaf) 'the milestones copy was not written in the throwaway state folder'

# --- The stand-ins, never the real programs, were run, with no credential and wholly inside each home ------------------
$calls = [Collections.Generic.List[string]]::new()
foreach ($h in $script:homes) {
  $f = Join-Path $h 'standin-calls.log'
  if (Test-Path -LiteralPath $f) { foreach ($l in [IO.File]::ReadAllLines($f)) { if ($l -ne '') { $calls.Add($l) } } }
}
$ls = @($calls | Where-Object { $_.StartsWith('localswim ', [StringComparison]::Ordinal) })
$sc = @($calls | Where-Object { $_.StartsWith('swimcoach ', [StringComparison]::Ordinal) })
Write-Report 'standin-localswim-ran-once-per-run' ($ls.Count -eq $script:runs -and $script:runs -gt 0) 'the localswim stand-in did not run once for each run of the reporter'
Write-Report 'standin-localswim-got-the-board-call' (@($ls | Where-Object { $_ -clike 'localswim args=board get --view lanes c74ddc68-9c3a-4434-8435-563c596d3229 *' }).Count -eq $ls.Count -and $ls.Count -gt 0) 'a localswim stand-in call was not the board get the reporter makes'
Write-Report 'standin-swimcoach-ran-once-per-report' ($sc.Count -eq ($script:dryReports + $script:savedReports) -and $sc.Count -gt 0) 'the swimcoach stand-in did not run once for each report the runs were due to send'
Write-Report 'standin-swimcoach-dry-run-only-for-dry-runs' (@($sc | Where-Object { $_ -clike 'swimcoach args=report --dry-run --file - *' }).Count -eq $script:dryReports -and @($sc | Where-Object { $_ -clike 'swimcoach args=report --file - *' }).Count -eq $script:savedReports) 'the swimcoach stand-in did not get --dry-run on exactly the dry runs'
Write-Report 'no-credential-was-set' (@($calls | Where-Object { $_ -cnotlike '* credential=no *' }).Count -eq 0 -and $calls.Count -gt 0) 'a stand-in saw LOCALSWIM_TOKEN or LOCALSWIM_URL set, so env.ps1 was loaded'
Write-Report 'every-call-ran-inside-its-home' (@($calls | Where-Object { $_ -cnotlike '* profile=yes home=yes state=yes' }).Count -eq 0 -and $calls.Count -gt 0) 'a stand-in saw USERPROFILE, HOME or AGENTSPACE_STATE_DIR outside its throwaway home'

$total = $script:passed + $script:failed
Write-Output "Cases: $total. Passed: $($script:passed). Failed: $($script:failed)."
if ($script:failed -eq 0) { exit 0 }
exit 1
