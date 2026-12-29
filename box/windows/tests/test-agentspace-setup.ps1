#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Tests box/windows/setup.ps1 (E1.19-T01-S04, #0649, and E1.19-T02-S01, #0652; D244 B5, D245 P2 and P3), written from
# the stories' pins and docs/operator.md, "What setup.ps1 does", and not from the script.
#
# Seam (operator.md, The tests' seams): AGENTSPACE_SETUP_STATE names the state folder, passes over the account
# guard and nothing else, and reaches the worker. The scripts that the worker runs are those beside setup.ps1, so
# each case stages a copy of setup.ps1 with stand-ins for install.ps1, bootstrap.ps1 and
# agentspace-patch-check.ps1 beside it, and with a `steps` file. A case's own folder is its home, by USERPROFILE, which
# the seam has setup.ps1 take its home from. No installer, no network and nothing of the machine's own is reached.
#
# - The follower is run under Windows PowerShell 5.1, as a host runs it. Its worker is started by WMI, so it is no
#   child of this test: it has the user's own environment, and it loads no refusal watch.
# - The stand-ins stand outside no rule: each writes a record when it starts and one when it ends, in `marks`,
#   which is beside the staged folder and never in it, since setup.ps1 takes the files of its folder for its
#   archive's hash. A file `marks\hold-<step>` holds that step's first start until `marks\release-<step>` is
#   there, for 90 seconds at most.
# - A process is ended only by a handle this test holds: its own follower's, or the one Stop-WtProcess opens and
#   checks by start time. Every case releases its holds and ends what is left of its own at its end.
# - A label (plant su<n>-<name>) names the plant that fails the case (conformance/operator/plants/README.md).
#
# The second half tests what the story changed in install.ps1 and bootstrap.ps1 (W3 to W5), which have no seam
# that reaches it: functions and top-level statements are taken from each script's parse tree and run with
# stand-ins, and neither script is ever run. Every function of install.ps1 that touches the machine, and every
# cmdlet that does, is replaced, and a run that would call anything else is refused before it starts. Windows
# PowerShell 5.1 runs what a host runs under it.
#
# The script's folder is -ScriptDir (default: box/windows beside this folder), and -Only runs the cases whose
# names match it.
param([string]$ScriptDir = '', [string]$Only = '')

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only

$resolvedDir = Resolve-WtScriptDir $ScriptDir
$setupPath = Join-Path $resolvedDir 'setup.ps1'
$testHome = New-WtHome
$winPowerShell = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'

$prefix = 'agentspace-setup: '
$toolSteps = @('powershell-7', 'git', 'uv', 'claude-code', 'node', 'gh')
# Every step that runs a script, and then every step there is: `rules` is the worker's own work.
$allSteps = @('powershell-7', 'git', 'uv', 'claude-code', 'install', 'node', 'gh', 'cloudwatch', 'tools', 'patch')
$everyStep = @('rules') + $allSteps
$stepNames = '(?:' + ($everyStep -join '|') + ')'
# Every line setup.ps1 may put on stdout, without its prefix (W2). `unpack` is no step, and fails before any.
$lineForm = '\A(?:waiting|begun [0-9]{1,20}|step ' + $stepNames + '|done ' + $stepNames + ' [0-9]+|patch-failed|warning .+|finished [0-9]+|failed (?:unpack|' + $stepNames + ') [0-9]+ .+|lost)\z'

# --- The stand-ins --------------------------------------------------------------------------------------------------
# They run under Windows PowerShell 5.1, but the patch check, which runs under PowerShell 7.

$standInCommon = @'
$ErrorActionPreference = 'Stop'
$marks = Join-Path (Split-Path -Parent $PSScriptRoot) 'marks'
$stage = Split-Path -Leaf $PSScriptRoot
function Test-Mark([string]$Name) { return [IO.File]::Exists((Join-Path $marks $Name)) }
function Write-Record([string]$Name, [string]$Text) {
  $path = Join-Path $marks $Name
  [IO.File]::WriteAllText($path + '.part', [string][DateTime]::UtcNow.Ticks + '|' + $Text)
  # A program that looks at each new file MAY hold it for a moment.
  for ($i = 0; $true; $i++) { try { [IO.File]::Move($path + '.part', $path); return } catch { if ($i -ge 50) { throw }; Start-Sleep -Milliseconds 100 } }
}
'@

$standInStep = @'
# Windows gives a process ID again, and a case MAY start one step twice, so the time makes the name one of its own.
$record = $step + '+' + $PID + '-' + [DateTime]::UtcNow.Ticks + '+' + $stage
$halfMark = [IO.File]::Exists((Join-Path (Split-Path -Parent $PSScriptRoot) ('state\installing-' + $step)))
Write-Record ($record + '.start') ([string][int]$halfMark + '|' + $given)
[Console]::Out.WriteLine('noise-out-' + $step)
[Console]::Error.WriteLine('noise-err-' + $step)
if (Test-Mark 'meet') {
  foreach ($group in @(@('powershell-7', 'git', 'uv', 'claude-code'), @('install', 'node', 'gh', 'cloudwatch'))) {
    if ($group -notcontains $step) { continue }
    # Once one of the group has waited in vain, the others do not wait too, so a run of one at a time still ends.
    $deadline = [DateTime]::UtcNow.AddSeconds(60)
    if (@($group | Where-Object { Test-Mark ('alone-' + $_) }).Count -gt 0) { continue }
    while (@($group | Where-Object { @([IO.Directory]::GetFiles($marks, $_ + '+*.start')).Count -eq 0 }).Count -gt 0) {
      if ([DateTime]::UtcNow -gt $deadline) { [IO.File]::WriteAllText((Join-Path $marks ('alone-' + $step)), ''); break }
      Start-Sleep -Milliseconds 100
    }
  }
}
if (Test-Mark ('warn-' + $step)) {
  foreach ($line in [IO.File]::ReadAllLines((Join-Path $marks ('warn-' + $step)))) { [Console]::Error.WriteLine('install.ps1: warning: ' + $line) }
}
$held = $false
try { [IO.File]::Move((Join-Path $marks ('hold-' + $step)), (Join-Path $marks ('held-' + $step))); $held = $true } catch { }
if ($held) {
  $deadline = [DateTime]::UtcNow.AddSeconds(90)
  while (-not (Test-Mark ('release-' + $step)) -and [DateTime]::UtcNow -lt $deadline) { Start-Sleep -Milliseconds 100 }
}
if (Test-Mark ('say-' + $step)) {
  foreach ($line in [IO.File]::ReadAllLines((Join-Path $marks ('say-' + $step)))) { [Console]::Error.WriteLine($line) }
}
$code = 0
if (Test-Mark ('exit-' + $step)) { $code = [int][IO.File]::ReadAllText((Join-Path $marks ('exit-' + $step))) }
Write-Record ($record + '.end') ([string]$code)
exit $code
'@

$standInBootstrap = "param([string]`$Tool)`r`n" + $standInCommon + @'

$step = $Tool
$given = (@('-Tool', $Tool) + $args) -join ' '

'@ + $standInStep

$standInInstall = "param([string]`$Only)`r`n" + $standInCommon + @'

$step = 'install-other'
if ($Only -ceq 'host') { $step = 'install' }
if ($Only -ceq 'cloudwatch') { $step = 'cloudwatch' }
if ($Only -ceq 'tools') { $step = 'tools' }
$given = (@('-Only', $Only) + $args) -join ' '

'@ + $standInStep

# The patch check: `pending` while hold-patch is there with no release-patch, else what patch-word says, `patched`
# with none.
$standInPatch = $standInCommon + @'

Write-Record ('patch+' + $PID + '+' + $stage + '+' + [DateTime]::UtcNow.Ticks + '.call') ([string]$PSVersionTable.PSVersion.Major)
$word = 'patched'
if (Test-Mark 'patch-word') { $word = [IO.File]::ReadAllText((Join-Path $marks 'patch-word')).Trim() }
if ((Test-Mark 'hold-patch') -and -not (Test-Mark 'release-patch')) { $word = 'pending' }
[Console]::Out.WriteLine($word)
exit 0

'@

# --- A case ---------------------------------------------------------------------------------------------------------

$script:WtCases = [Collections.Generic.List[object]]::new()

# The unpacked archive. A name of the form `.agentspace-setup-<10 characters>` is one that setup.ps1 removes; `stage`
# is not. -Limit: the seconds that its worker works, in the place of the 90 minutes.
function New-WtStage {
  param([Parameter(Mandatory)]$Case, [string]$Name = 'stage', [string[]]$Steps = $everyStep, [int]$Limit = 0)
  $stage = New-WtFolder -TestHome $testHome -Path (Join-Path $Case.Dir $Name)
  Copy-Item -LiteralPath $setupPath -Destination (Assert-ConformancePath -ConformanceHome $testHome -Path (Join-Path $stage 'setup.ps1'))
  Write-WtText -TestHome $testHome -Path (Join-Path $stage 'bootstrap.ps1') -Text $standInBootstrap
  Write-WtText -TestHome $testHome -Path (Join-Path $stage 'install.ps1') -Text $standInInstall
  Write-WtText -TestHome $testHome -Path (Join-Path $stage 'agentspace-patch-check.ps1') -Text $standInPatch
  Write-WtText -TestHome $testHome -Path (Join-Path $stage 'steps') -Text (($Steps -join ' ') + "`n")
  if ($Limit -gt 0) {
    $text = Read-WtText -Path $setupPath
    $line = '$workLimitSeconds = 5400'
    Assert-WtEqual ([regex]::Matches($text, [regex]::Escape($line))).Count 1 'The lines of setup.ps1 that give the limit'
    Write-WtText -TestHome $testHome -Path (Join-Path $stage 'setup.ps1') -Text $text.Replace($line, ('$workLimitSeconds = ' + $Limit))
  }
  return $stage
}

# A case: the staged folder, its records' folder, and a state folder that is not there yet, as on a new host.
function New-WtSetup {
  Assert-WtScriptExists -Path $setupPath
  $dir = New-WtCase -TestHome $testHome
  $c = [pscustomobject]@{
    Dir = $dir
    Marks = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'marks')
    State = Join-Path $dir 'state'
    # What every command line of this case's processes holds, and no other's.
    Key = (Split-Path -Leaf $testHome.Root) + '\cases\' + (Split-Path -Leaf $dir) + '\'
    Runs = [Collections.Generic.List[object]]::new()
  }
  [void](New-WtStage -Case $c)
  # Windows PowerShell 5.1 writes its module cache to its working folder in a home without this one (#0592).
  [void](New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'AppData\Local'))
  $script:WtCases.Add($c)
  return $c
}

function Set-WtMark {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$Name, [string[]]$Lines = @())
  Write-WtText -TestHome $testHome -Path (Join-Path $Case.Marks $Name) -Text (($Lines | ForEach-Object { $_ + "`r`n" }) -join '')
}

function Test-WtMark {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$Name)
  return (Test-Path -LiteralPath (Join-Path $Case.Marks $Name))
}

# A step's records of one kind, start or end, the oldest first: the ticks, the stage folder's name and, for a start,
# whether the step's half-installed mark was in the state folder and the arguments given.
function Get-WtRecords {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$Step, [Parameter(Mandatory)][string]$Kind)
  $found = foreach ($file in [IO.Directory]::GetFiles($Case.Marks, ($Step + '+*.' + $Kind))) {
    $name = [IO.Path]::GetFileNameWithoutExtension($file) -split '\+'
    $text = [IO.File]::ReadAllText($file) -split '\|', 3
    [pscustomobject]@{ Ticks = [long]$text[0]; Stage = $name[2]; Mark = $(if ($Kind -ceq 'start') { $text[1] }); Given = $(if ($Kind -ceq 'start') { $text[2] } else { $text[1] }) }
  }
  return @($found | Sort-Object -Property Ticks)
}

function Get-WtPatchCalls {
  param([Parameter(Mandatory)]$Case)
  return @([IO.Directory]::GetFiles($Case.Marks, 'patch+*.call'))
}

# The state's events, read while the worker may be writing them.
function Get-WtEvents {
  param([Parameter(Mandatory)]$Case)
  $path = Join-Path $Case.State 'events'
  if (-not (Test-Path -LiteralPath $path)) { return @() }
  $stream = [IO.FileStream]::new($path, [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
  $reader = [IO.StreamReader]::new($stream)
  try { return @(Get-WtLines -Text $reader.ReadToEnd()) } finally { $reader.Dispose() }
}

# Whether a worker holds run.lock, by a look that shares the file with every use.
function Test-WtLocked {
  param([Parameter(Mandatory)]$Case)
  try {
    [IO.File]::Open((Join-Path $Case.State 'run.lock'), [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)).Dispose()
    return $false
  } catch [IO.FileNotFoundException] { return $false } catch [IO.IOException] { return $true }
}

# Starts the follower and returns at once.
function Start-WtSetup {
  param([Parameter(Mandatory)]$Case, [string]$Stage = 'stage')
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{ AGENTSPACE_SETUP_STATE = $Case.State; PATH = ($testHome.GuardBin + ';' + $env:PATH) }
  $childEnv['USERPROFILE'] = Assert-ConformancePath -ConformanceHome $testHome -Path $Case.Dir
  $psi = [Diagnostics.ProcessStartInfo]::new($winPowerShell)
  foreach ($a in @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path (Join-Path $Case.Dir $Stage) 'setup.ps1'))) { $psi.ArgumentList.Add($a) }
  $psi.UseShellExecute = $false
  $psi.RedirectStandardInput = $true
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  $psi.WorkingDirectory = $testHome.UserProfile
  foreach ($name in $childEnv.Keys) {
    if ($null -eq $childEnv[$name]) { [void]$psi.Environment.Remove($name) } else { $psi.Environment[$name] = [string]$childEnv[$name] }
  }
  $process = [Diagnostics.Process]::Start($psi)
  [void]$process.Handle
  $process.StandardInput.Close()
  $run = [pscustomobject]@{ Process = $process; Out = $process.StandardOutput.ReadToEndAsync(); Err = $process.StandardError.ReadToEndAsync() }
  $Case.Runs.Add($run)
  return $run
}

# The follower's end: its exit code, its output, and the lines of its stdout without their prefix. A line with no
# prefix is given with a `!` before it, which no form has.
function Wait-WtSetup {
  param([Parameter(Mandatory)]$Run, [int]$Seconds = 60)
  if (-not $Run.Process.WaitForExit($Seconds * 1000)) { throw ('The follower did not end within {0} seconds' -f $Seconds) }
  if (-not [Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]@($Run.Out, $Run.Err), 15000)) { throw 'The follower ended and its output stayed open: a process that it started holds it, so it is a child that keeps the ssh session' }
  $said = @(foreach ($line in @(Get-WtLines -Text $Run.Out.Result)) { if ($line.StartsWith($prefix, [StringComparison]::Ordinal)) { $line.Substring($prefix.Length) } else { '!' + $line } })
  return [pscustomobject]@{ ExitCode = $Run.Process.ExitCode; Stdout = $Run.Out.Result; Stderr = $Run.Err.Result; Said = $said }
}

# A whole run of a case, start to end.
function Invoke-WtSetup {
  param([Parameter(Mandatory)]$Case, [string]$Stage = 'stage', [int]$Seconds = 90)
  return Wait-WtSetup -Run (Start-WtSetup -Case $Case -Stage $Stage) -Seconds $Seconds
}

# Waits for a condition, 100 ms at a time.
function Wait-WtFor {
  param([Parameter(Mandatory)][string]$Awaited, [Parameter(Mandatory)][scriptblock]$Condition, [int]$Limit = 45)
  $deadline = [DateTime]::UtcNow.AddSeconds($Limit)
  while (-not (& $Condition)) {
    if ([DateTime]::UtcNow -gt $deadline) { throw ('Waited {0} seconds for {1}' -f $Limit, $Awaited) }
    Start-Sleep -Milliseconds 100
  }
}

function Wait-WtHeld {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string[]]$Steps)
  foreach ($held in $Steps) { Wait-WtFor -Awaited ('the step ' + $held + ' to start') -Condition { Test-WtMark -Case $Case -Name ('held-' + $held) } }
}

function Wait-WtEnded {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string[]]$Steps)
  foreach ($ended in $Steps) { Wait-WtFor -Awaited ('the step ' + $ended + ' to end') -Condition { @(Get-WtRecords -Case $Case -Step $ended -Kind 'end').Count -gt 0 } }
}

# The processes whose command line holds this case's folder, and of those the workers.
function Get-WtCaseProcesses {
  param([Parameter(Mandatory)]$Case)
  return @(Get-CimInstance -ClassName Win32_Process | Where-Object { $null -ne $_.CommandLine -and $_.CommandLine.IndexOf($Case.Key, [StringComparison]::OrdinalIgnoreCase) -ge 0 })
}

function Get-WtWorkers {
  param([Parameter(Mandatory)]$Case)
  return @(Get-WtCaseProcesses -Case $Case | Where-Object { $_.CommandLine -match '(?i)setup\.ps1["'']?(\s.*)?\s-Run\b' })
}

function Get-WtOneWorker {
  param([Parameter(Mandatory)]$Case)
  $workers = @(Get-WtWorkers -Case $Case)
  Assert-Wt ($workers.Count -eq 1) ('One worker, setup.ps1 -Run, MUST be running, and {0} are' -f $workers.Count)
  return $workers[0]
}

# Ends what a case left: its holds released, then whatever still runs ended by a handle.
function Stop-WtSetupCase {
  param([Parameter(Mandatory)]$Case)
  foreach ($name in $allSteps) { try { Set-WtMark -Case $Case -Name ('release-' + $name) } catch { } }
  $deadline = [DateTime]::UtcNow.AddSeconds(15)
  while (@(Get-WtCaseProcesses -Case $Case).Count -gt 0 -and [DateTime]::UtcNow -lt $deadline) { Start-Sleep -Milliseconds 200 }
  foreach ($left in @(Get-WtCaseProcesses -Case $Case)) { [void](Stop-WtProcess -Id $left.ProcessId -Started $left.CreationDate) }
  foreach ($run in $Case.Runs) {
    if (-not $run.Process.HasExited) { $run.Process.Kill(); [void]$run.Process.WaitForExit(10000) }
  }
}

# --- What a run said ------------------------------------------------------------------------------------------------

function Format-WtSaid { param($Result) return ('exit {0}; lines: {1}' -f $Result.ExitCode, ($Result.Said -join ' / ')) }

function Assert-WtForm {
  param([Parameter(Mandatory)]$Result)
  $bad = @($Result.Said | Where-Object { $_ -cnotmatch $lineForm })
  Assert-Wt ($bad.Count -eq 0) ('Stdout MUST hold the pinned lines alone, each with the prefix; {0} are not: {1}' -f $bad.Count, (@($bad | Select-Object -First 3) -join ' / '))
}

# The run's number, from its one begun line, which MUST be the first but for one `waiting`.
function Get-WtNumber {
  param([Parameter(Mandatory)]$Result)
  $begun = @($Result.Said | Where-Object { $_ -clike 'begun *' })
  Assert-Wt ($begun.Count -eq 1) ('One begun line; {0}' -f (Format-WtSaid $Result))
  $first = 0
  if ($Result.Said[0] -ceq 'waiting') { $first = 1 }
  Assert-Wt ($Result.Said[$first] -ceq $begun[0]) ('begun MUST be the first line, but for one waiting; {0}' -f (Format-WtSaid $Result))
  Assert-Wt ($begun[0] -cmatch '\Abegun [0-9]{1,20}\z') ('begun is followed by 1 to 20 digits: {0}' -f $begun[0])
  return $begun[0].Substring(6)
}

# Whether a start said, once and as its first line, that it waits for the run of another archive.
function Assert-WtWaiting {
  param([Parameter(Mandatory)]$Result, [Parameter(Mandatory)][int]$Times)
  Assert-WtEqual @($Result.Said | Where-Object { $_ -ceq 'waiting' }).Count $Times ('Lines `waiting` ({0})' -f (Format-WtSaid $Result))
}

# Every warning that a run gave is on stderr once too, under setup.ps1's name: the laptop prints that, and no warning
# line. It is for a case whose stand-ins for install.ps1 warn of nothing.
function Assert-WtWarningsPrinted {
  param([Parameter(Mandatory)]$Result, [Parameter(Mandatory)][int]$Least)
  $told = @($Result.Said | Where-Object { $_ -clike 'warning *' } | ForEach-Object { $_.Substring(8) })
  Assert-Wt ($told.Count -ge $Least) ('{0} warnings at least; {1}' -f $Least, (Format-WtSaid $Result))
  $printed = @(Get-WtLines -Text $Result.Stderr)
  foreach ($text in $told) { Assert-WtEqual @($printed | Where-Object { $_ -ceq ('setup.ps1: warning: ' + $text) }).Count 1 ('Lines of stderr that say the warning "' + $text + '"') }
}

# Each of these steps has one step line and, later, one done line.
function Assert-WtStepsDone {
  param([Parameter(Mandatory)]$Result, [Parameter(Mandatory)][string[]]$Steps)
  foreach ($name in $Steps) {
    $at = @(for ($i = 0; $i -lt $Result.Said.Count; $i++) { if ($Result.Said[$i] -ceq ('step ' + $name)) { $i } })
    $done = @(for ($i = 0; $i -lt $Result.Said.Count; $i++) { if ($Result.Said[$i] -cmatch ('\Adone ' + $name + ' [0-9]+\z')) { $i } })
    Assert-Wt ($at.Count -eq 1 -and $done.Count -eq 1 -and $at[0] -lt $done[0]) ('The step {0} MUST have one step line and then one done line; {1}' -f $name, (Format-WtSaid $Result))
  }
}

# A run of every step that ended well.
function Assert-WtWholeRun {
  param([Parameter(Mandatory)]$Result)
  Assert-Wt ($Result.ExitCode -eq 0) ('A good run exits 0; {0}; stderr: {1}' -f (Format-WtSaid $Result), $Result.Stderr)
  Assert-WtForm -Result $Result
  [void](Get-WtNumber -Result $Result)
  Assert-Wt ($Result.Said[-1] -cmatch '\Afinished [0-9]+\z') ('The last line of a good run is finished <seconds>; {0}' -f (Format-WtSaid $Result))
  Assert-WtStepsDone -Result $Result -Steps $everyStep
}

# A run that failed: exit 1, one failed line, the last, and no finished.
function Assert-WtFailedRun {
  param([Parameter(Mandatory)]$Result)
  Assert-Wt ($Result.ExitCode -eq 1) ('A run with a failed step exits 1; {0}' -f (Format-WtSaid $Result))
  Assert-WtForm -Result $Result
  $failed = @($Result.Said | Where-Object { $_ -clike 'failed *' })
  Assert-Wt ($failed.Count -eq 1 -and $Result.Said[-1] -ceq $failed[0]) ('One failed line, and it is the last; {0}' -f (Format-WtSaid $Result))
  Assert-Wt (@($Result.Said | Where-Object { $_ -clike 'finished *' }).Count -eq 0) ('A run with a failed step MUST NOT say finished; {0}' -f (Format-WtSaid $Result))
  return ($failed[0] -split ' ')[1]
}

# The names in a case's home that a connection's copy or folder has.
function Get-WtArchives {
  param([Parameter(Mandatory)]$Case)
  return (@(Get-ChildItem -LiteralPath $Case.Dir -Force -Name | Where-Object { $_ -clike '.agentspace-*' } | Sort-Object) -join ' ')
}

# Runs one case over a case folder of its own, and ends what it left.
function Test-WtSetupCase {
  param([Parameter(Mandatory)][string]$Title, [Parameter(Mandatory)][scriptblock]$CaseSteps)
  # Test-WtCase has a Name and a Body of its own, so these two have other names.
  Test-WtCase $Title {
    $c = New-WtSetup
    try { & $CaseSteps $c } finally { Stop-WtSetupCase -Case $c }
  }
}

# The one whole run that several cases read, made by the first of them that runs.
$script:WtWhole = $null
function Get-WtWholeRun {
  if ($null -eq $script:WtWhole) {
    $c = New-WtSetup
    try {
      Set-WtMark -Case $c -Name 'meet'
      $r = Invoke-WtSetup -Case $c -Seconds 120
      $script:WtWhole = [pscustomobject]@{ Case = $c; Result = $r }
    } finally { Stop-WtSetupCase -Case $c }
  }
  return $script:WtWhole
}

# --- What is taken from install.ps1's and bootstrap.ps1's parse trees ------------------------------------------------

$script:WtAsts = @{}
function Get-WtAst {
  param([Parameter(Mandatory)][string]$Name)
  if (-not $script:WtAsts.ContainsKey($Name)) {
    $path = Join-Path $resolvedDir $Name
    Assert-WtScriptExists -Path $path
    $errors = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseFile($path, [ref]$null, [ref]$errors)
    if (@($errors).Count -gt 0) { throw ($Name + ' does not parse') }
    $script:WtAsts[$Name] = $ast
  }
  return $script:WtAsts[$Name]
}

function Get-WtDefinition {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Function)
  $found = @((Get-WtAst $Name).FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq $Function }, $true))
  if ($found.Count -ne 1) { throw ('{0} MUST define {1} once, and defines it {2} times' -f $Name, $Function, $found.Count) }
  return $found[0]
}

function Get-WtFunctionText {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Function)
  return (Get-WtDefinition -Name $Name -Function $Function).Extent.Text
}

# The one top-level statement that starts with a text.
function Get-WtStatement {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Start)
  $found = @((Get-WtAst $Name).EndBlock.Statements | Where-Object { $_.Extent.Text.StartsWith($Start, [StringComparison]::Ordinal) })
  if ($found.Count -ne 1) { throw ('{0} MUST hold one top-level statement that starts {1}, and holds {2}' -f $Name, $Start, $found.Count) }
  return $found[0].Extent.Text
}

# What the one top-level assignment of a variable gives it.
function Get-WtAssigned {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Variable)
  $text = Get-WtStatement -Name $Name -Start ('$' + $Variable + ' = ')
  return $text.Substring($Variable.Length + 4)
}

function ConvertTo-WtQuoted { param([Parameter(Mandatory)][AllowEmptyString()][string]$Text) return "'" + $Text.Replace("'", "''") + "'" }

function Invoke-WtDriver {
  param([Parameter(Mandatory)][string]$Shell, [Parameter(Mandatory)][string]$Path, [string[]]$Arguments = @(), [int]$Seconds = 60)
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{}
  $r = Start-ConformanceProcess -FilePath $Shell -Arguments (@('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $Path) + $Arguments) -ChildEnvironment $childEnv -TimeoutSeconds $Seconds -WorkingDirectory $testHome.UserProfile
  Assert-Wt (-not $r.TimedOut) ('The run did not end within {0} seconds' -f $Seconds)
  return $r
}

# Invoke-AgentspaceMsiexec, from install.ps1, over a stand-in that exits with the codes given, one for each run, the
# last one from then on. Returns what it gave or threw, the runs and the seconds.
function Invoke-WtMsiexecRun {
  param([Parameter(Mandatory)][string]$Codes, [Parameter(Mandatory)][double]$Pause, [Parameter(Mandatory)][double]$Limit)
  $dir = New-WtCase -TestHome $testHome
  $calls = Join-Path $dir 'calls.txt'
  $standIn = Join-Path $dir 'msiexec.ps1'
  Write-WtText -TestHome $testHome -Path $standIn -Text (@(
      'param([string]$Calls, [string]$Codes)'
      '[IO.File]::AppendAllText($Calls, "run`n")'
      '$all = $Codes -split '','''
      '$n = [IO.File]::ReadAllLines($Calls).Count'
      'exit [int]$all[[Math]::Min($n, $all.Count) - 1]') -join "`r`n")
  $driver = Join-Path $dir 'driver.ps1'
  $arguments = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $standIn, $calls, $Codes) | ForEach-Object { ConvertTo-WtQuoted $_ }
  Write-WtText -TestHome $testHome -Path $driver -Text (@(
      '$ErrorActionPreference = ''Stop'''
      (Get-WtFunctionText -Name 'install.ps1' -Function 'ConvertTo-AgentspaceArgument')
      (Get-WtFunctionText -Name 'install.ps1' -Function 'Invoke-AgentspaceProgram')
      (Get-WtFunctionText -Name 'install.ps1' -Function 'Invoke-AgentspaceMsiexec')
      '$watch = [System.Diagnostics.Stopwatch]::StartNew()'
      ('try {{ $said = ''code '' + (Invoke-AgentspaceMsiexec {0} @({1}) {2} {3}) }} catch {{ $said = ''threw '' + $_.Exception.Message }}' -f (ConvertTo-WtQuoted $script:WtPwsh), ($arguments -join ', '), $Pause.ToString([Globalization.CultureInfo]::InvariantCulture), $Limit.ToString([Globalization.CultureInfo]::InvariantCulture))
      '[Console]::Out.WriteLine($said)'
      '[Console]::Out.WriteLine($watch.Elapsed.TotalSeconds.ToString([Globalization.CultureInfo]::InvariantCulture))') -join "`r`n")
  $r = Invoke-WtDriver -Shell $winPowerShell -Path $driver -Seconds 90
  Assert-WtEqual $r.ExitCode 0 ('Exit code of the driver: {0}' -f $r.Stderr)
  $lines = @(Get-WtLines -Text $r.Stdout)
  return [pscustomobject]@{
    Said = $lines[0]
    Seconds = [double]::Parse($lines[1], [Globalization.CultureInfo]::InvariantCulture)
    Calls = @([IO.File]::ReadAllLines($calls)).Count
  }
}

# Install-AgentspaceTool and what it calls, from bootstrap.ps1, run for gh. -Present: its file is there before. -Mark:
# what installing-gh holds before. The scenario says what its installer does: `ok` makes the file, `program` starts a
# program that reads the mark while it runs and then makes the file, `fail` throws, `absent` does nothing, `fetch`
# first has PowerShell 7 installed from a release that lacks its file, then does as `ok`.
function Invoke-WtToolRun {
  param([Parameter(Mandatory)][string]$Scenario, [switch]$Present, [string]$Mark = '', [switch]$Winget)
  $dir = New-WtCase -TestHome $testHome
  $marks = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'marks')
  $markPath = Join-Path $marks 'installing-gh'
  $tool = Join-Path $dir 'gh.exe'
  if ($Present) { Write-WtText -TestHome $testHome -Path $tool -Text 'there' }
  if ($Mark -ne '') { Write-WtText -TestHome $testHome -Path $markPath -Text ($Mark + "`n") }
  $program = Join-Path $dir 'program.ps1'
  Write-WtText -TestHome $testHome -Path $program -Text (@(
      'param([string]$MarkPath, [string]$Folder)'
      'Start-Sleep -Seconds 3'
      '[IO.File]::WriteAllText((Join-Path $Folder ''mark-seen.txt''), [IO.File]::ReadAllText($MarkPath))'
      '$me = [Diagnostics.Process]::GetCurrentProcess()'
      '[IO.File]::WriteAllText((Join-Path $Folder ''self.txt''), ([string]$me.Id + '' '' + [string]$me.StartTime.ToUniversalTime().Ticks))') -join "`r`n")
  $install = @(
    '  [IO.File]::AppendAllText((Join-Path $dir ''installs.txt''), ([string][DateTime]::UtcNow.Ticks + "`n"))'
    '  [IO.File]::WriteAllText((Join-Path $dir ''mark-before.txt''), [string][IO.File]::Exists($markPath))')
  if ($Scenario -eq 'program') {
    $install += ('  $code = Invoke-AgentspaceProgram {0} @(''-NoProfile'', ''-NonInteractive'', ''-ExecutionPolicy'', ''Bypass'', ''-File'', {1}, $markPath, $dir)' -f (ConvertTo-WtQuoted $script:WtPwsh), (ConvertTo-WtQuoted $program))
    $install += '  if ($code -ne 0) { throw (''the program exited '' + $code) }'
  }
  if ($Scenario -eq 'fail') { $install += '  throw ''the stand-in installer failed''' }
  if ($Scenario -ne 'absent') { $install += '  [IO.File]::WriteAllText($tool, ''there'')' }
  $functions = @('Write-AgentspaceOut', 'Write-AgentspaceError', 'ConvertTo-AgentspaceArgument', 'Invoke-AgentspaceProgram', 'Invoke-AgentspaceMsiexec', 'Get-AgentspacePowerShell7Version', 'Remove-AgentspaceTree', 'Move-AgentspaceFolder', 'Save-AgentspacePowerShell7', 'Install-AgentspacePowerShell7', 'Write-AgentspaceMark', 'Remove-AgentspaceMark', 'Read-AgentspaceMarkText', 'Get-AgentspaceMarkText', 'Wait-AgentspaceMarkedInstaller', 'Install-AgentspaceTool')
  $lines = @('$ErrorActionPreference = ''Stop''', '$ProgressPreference = ''SilentlyContinue''')
  $lines += @($functions | ForEach-Object { Get-WtFunctionText -Name 'bootstrap.ps1' -Function $_ })
  $lines += (Get-WtStatement -Name 'bootstrap.ps1' -Start '$toolNames = ')
  $lines += @(
    ('$dir = ' + (ConvertTo-WtQuoted $dir))
    ('$tool = ' + (ConvertTo-WtQuoted $tool))
    ('$markPath = ' + (ConvertTo-WtQuoted $markPath))
    ('$markFolder = ' + (ConvertTo-WtQuoted $marks))
    '$onlyTool = ''gh'''
    ('$wingetWorks = $' + [bool]$Winget)
    # winget's own way, which installs nothing over a package that is there.
    'function Install-AgentspaceWinget([string]$PackageId) { throw ''winget found the package there'' }'
    '$failures = @()')
  if ($Scenario -eq 'fetch') {
    $release = ([Uri]::new((New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'release')))).AbsoluteUri.TrimEnd('/')
    $lines += '$onlyTool = ''powershell-7'''
    # Into a folder of the case's own, with the test user's SID: the run ends at the download.
    $lines += ('Install-AgentspaceTool ''PowerShell 7'' {{ $false }} '''' {{ Install-AgentspacePowerShell7 ''7.7.1'' (''0'' * 64) {0} (Join-Path $dir ''PowerShell\7'') ([Security.Principal.WindowsIdentity]::GetCurrent().User.Value) }}' -f (ConvertTo-WtQuoted $release))
    $lines += '$onlyTool = ''gh'''
  }
  $lines += @('Install-AgentspaceTool ''gh'' { Test-Path -LiteralPath $tool -PathType Leaf } ''GitHub.cli'' {') + $install + @('}', '[Console]::Out.WriteLine(''failed='' + ($failures -join '',''))')
  $driver = Join-Path $dir 'driver.ps1'
  Write-WtText -TestHome $testHome -Path $driver -Text ($lines -join "`r`n")
  $r = Invoke-WtDriver -Shell $winPowerShell -Path $driver -Seconds 45
  Assert-WtEqual $r.ExitCode 0 ('Exit code of the driver: {0}' -f $r.Stderr)
  $installs = Join-Path $dir 'installs.txt'
  $ran = @(); if (Test-Path -LiteralPath $installs) { $ran = @([IO.File]::ReadAllLines($installs)) }
  $before = Join-Path $dir 'mark-before.txt'
  return [pscustomobject]@{
    Dir = $dir
    MarkPath = $markPath
    Installs = $ran.Count
    InstalledAt = $(if ($ran.Count) { [long]$ran[0] } else { 0 })
    MarkBefore = ((Test-Path -LiteralPath $before) -and (Read-WtText -Path $before) -ceq 'True')
    Failed = (@(Get-WtLines -Text $r.Stdout | Where-Object { $_ -clike 'failed=*' })[-1]).Substring(7)
  }
}

# A driver of what bootstrap.ps1 makes of its arguments: its own two statements, then a line that says it went on.
function New-WtToolArguments {
  $text = @(
    (Get-WtStatement -Name 'bootstrap.ps1' -Start '$toolNames = ')
    (Get-WtFunctionText -Name 'bootstrap.ps1' -Function 'Write-AgentspaceError')
    (Get-WtStatement -Name 'bootstrap.ps1' -Start 'if ($args.Count')
    (Get-WtStatement -Name 'bootstrap.ps1' -Start '$onlyTool = ')
    '[Console]::Out.WriteLine(''went on with ['' + $onlyTool + '']'')') -join "`r`n"
  $driver = Join-Path (New-WtCase -TestHome $testHome) 'args.ps1'
  Write-WtText -TestHome $testHome -Path $driver -Text $text
  return $driver
}

# A program of the test's own that stands for an installer that still runs: it sleeps, writes the time it ends at, and
# exits 0. Its handle is held. -TakesMark: then it takes away each installing-gh that names it, as the patch run does with
# a mark that it took over, and works on for 90 seconds.
function Start-WtSleeper {
  param([Parameter(Mandatory)][int]$Seconds, [switch]$TakesMark)
  $dir = New-WtCase -TestHome $testHome
  $done = Join-Path $dir 'done.txt'
  $script = Join-Path $dir 'sleeper.ps1'
  Write-WtText -TestHome $testHome -Path $script -Text ("Start-Sleep -Seconds {0}`r`n{2}[IO.File]::WriteAllText({1}, [string][DateTime]::UtcNow.Ticks)`r`n{3}exit 0`r`n" -f $Seconds, (ConvertTo-WtQuoted $done), $(if ($TakesMark) { "Get-ChildItem -LiteralPath {0} -Recurse -Filter 'installing-gh' | Where-Object {{ (Get-Content -LiteralPath `$_.FullName -Raw).StartsWith(`"`$PID `") }} | ForEach-Object {{ [IO.File]::Delete(`$_.FullName) }}`r`n" -f (ConvertTo-WtQuoted (Split-Path -Parent $dir)) } else { '' }), $(if ($TakesMark) { "Start-Sleep -Seconds 90`r`n" } else { '' }))
  $psi = [Diagnostics.ProcessStartInfo]::new($script:WtPwsh)
  foreach ($a in @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $script)) { $psi.ArgumentList.Add($a) }
  $psi.UseShellExecute = $false
  $process = [Diagnostics.Process]::Start($psi)
  [void]$process.Handle
  return [pscustomobject]@{ Process = $process; Done = $done }
}

function Stop-WtSleeper {
  param([Parameter(Mandatory)]$Sleeper)
  if (-not $Sleeper.Process.HasExited) { $Sleeper.Process.Kill(); [void]$Sleeper.Process.WaitForExit(10000) }
  $Sleeper.Process.Dispose()
}

# install.ps1's own flow: its top-level statements in their order, but the account guard and the start under
# PowerShell 7, run by PowerShell 7 in a copy of box/windows, with agentspace's folder and the four programs' paths
# moved into the case. Its functions that touch the machine, and the cmdlets that do, are replaced by stand-ins that
# say their names; a run that would call anything else is refused before it starts. -There: which of pwsh7, git, node
# and gh are there. -Refuse: Task Scheduler refuses to start the patch run. -Notice: the warning's text that
# Update-AgentspacePowerShell7 returns, '' otherwise.
function Invoke-WtInstallFlow {
  param([AllowEmptyCollection()][string[]]$Arguments, [string[]]$There = @(), [switch]$Refuse, [string]$Notice = '')
  $ast = Get-WtAst 'install.ps1'
  $dir = New-WtCase -TestHome $testHome
  $stage = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'stage')
  foreach ($file in (Get-ChildItem -LiteralPath $resolvedDir -File -Force)) { Copy-Item -LiteralPath $file.FullName -Destination (Assert-ConformancePath -ConformanceHome $testHome -Path (Join-Path $stage $file.Name)) }
  $agentspace = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'agentspace')
  $warnings = Join-Path $agentspace 'install-warnings'
  Write-WtText -TestHome $testHome -Path $warnings -Text "of an earlier step`n"
  $agentProfile = Join-Path $dir 'profile'
  $folders = @{}
  $moved = @{ agentspaceDir = $agentspace }
  foreach ($row in @(@('pwsh7', 'pwsh7Path'), @('git', 'gitExe'), @('node', 'nodeExe'), @('gh', 'ghExe'))) {
    $folders[$row[0]] = Join-Path $dir ('programs\' + $row[0])
    $program = Join-Path $folders[$row[0]] ($row[0] + '.exe')
    if ($There -contains $row[0]) { Write-WtText -TestHome $testHome -Path $program -Text 'there' }
    $moved[$row[1]] = $program
  }

  # The functions kept as they are: they read nothing of the machine and write in the case's folder alone.
  $kept = @('ConvertTo-AgentspaceArgument', 'Test-AgentspaceSameBytes', 'Copy-AgentspaceFile', 'Get-AgentspaceToolFolders', 'Get-AgentspaceInstalledFolders', 'Join-AgentspacePath')
  $names = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true) | ForEach-Object { $_.Name })
  $stubs = @{}
  foreach ($name in $names) { if ($kept -cnotcontains $name) { $stubs[$name] = "function $name { [Console]::Out.WriteLine('call $name') }" } }
  $stubs['Write-AgentspaceOut'] = 'function Write-AgentspaceOut([string]$Text) { [Console]::Out.WriteLine(''out '' + $Text) }'
  $stubs['Write-AgentspaceError'] = 'function Write-AgentspaceError([string]$Text) { [Console]::Out.WriteLine(''err '' + $Text) }'
  $stubs['Write-AgentspaceWarning'] = 'function Write-AgentspaceWarning([string]$Text) { [Console]::Out.WriteLine(''err '' + $Text) }'
  $stubs['Update-AgentspacePowerShell7'] = 'function Update-AgentspacePowerShell7 { [Console]::Out.WriteLine(''call Update-AgentspacePowerShell7''); return ' + (ConvertTo-WtQuoted $Notice) + ' }'
  $stubs['Get-AgentspaceAgentProfile'] = 'function Get-AgentspaceAgentProfile { [Console]::Out.WriteLine(''call Get-AgentspaceAgentProfile''); return ' + (ConvertTo-WtQuoted $agentProfile) + ' }'
  $stubs['Update-AgentspaceMachinePath'] = 'function Update-AgentspaceMachinePath([string[]]$Folders, [string]$What, [bool]$InOrder = $false) { [Console]::Out.WriteLine(''call Update-AgentspaceMachinePath'' + $(if ($InOrder) { '' in order'' })); foreach ($f in $Folders) { [Console]::Out.WriteLine(''path '' + $f) } }'
  $stubs['Get-AgentspaceBootSeconds'] = 'function Get-AgentspaceBootSeconds { return 0 }'
  $stubs['New-AgentspaceTaskAction'] = 'function New-AgentspaceTaskAction { ''action'' }'
  $stubs['New-AgentspaceTaskSettings'] = 'function New-AgentspaceTaskSettings { ''settings'' }'
  $stubs['New-AgentspaceIdleTriggers'] = 'function New-AgentspaceIdleTriggers { ''trigger'' }'
  $cmdlets = @(
    'function New-ScheduledTaskPrincipal { ''principal'' }'
    'function New-ScheduledTaskTrigger { ''trigger'' }'
    '$up = @{}'
    'function Register-ScheduledTask { param($TaskPath, $TaskName) [Console]::Out.WriteLine(''register '' + $TaskName) }'
    ('function Start-ScheduledTask {{ param($TaskPath, $TaskName) [Console]::Out.WriteLine(''start '' + $TaskName); if (${0} -and $TaskName -eq ''agentspace-patch'') {{ throw ''Refused'' }}; $script:up[$TaskName] = $true }}' -f ([string][bool]$Refuse).ToLowerInvariant())
    'function Stop-ScheduledTask { param($TaskPath, $TaskName) $script:up[$TaskName] = $false }'
    'function Get-ScheduledTask { param($TaskPath, $TaskName) New-Object PSObject -Property @{ State = $(if ($script:up[$TaskName]) { ''Running'' } else { ''Ready'' }) } }'
    'function Start-Sleep { }')

  $statements = @($ast.EndBlock.Statements | Where-Object {
      $_ -isnot [System.Management.Automation.Language.FunctionDefinitionAst] -and
      -not ($_ -is [System.Management.Automation.Language.IfStatementAst] -and ($_.Clauses[0].Item1.Extent.Text.Contains('Test-AgentspaceHostAgent') -or $_.Clauses[0].Item1.Extent.Text.Contains('PSVersion.Major -lt 7'))) })
  # Nothing is run that calls a command with no stand-in, or writes the registry or a variable of the machine's.
  $allowed = @($stubs.Keys) + $kept + @('New-ScheduledTaskPrincipal', 'New-ScheduledTaskTrigger', 'Register-ScheduledTask', 'Start-ScheduledTask', 'Stop-ScheduledTask', 'Get-ScheduledTask', 'Start-Sleep', 'Join-Path', 'Test-Path', 'Get-Item', 'New-Item', 'New-Object', 'New-TimeSpan', 'Out-Null', 'Where-Object', 'Split-Path')
  foreach ($statement in $statements) {
    foreach ($command in $statement.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true)) {
      Assert-Wt ($allowed -contains $command.GetCommandName()) ('Not run: line {0} of install.ps1 calls a command that has no stand-in here: {1}' -f $command.Extent.StartLineNumber, $command.GetCommandName())
    }
    foreach ($member in $statement.FindAll({ param($n) $n -is [System.Management.Automation.Language.InvokeMemberExpressionAst] }, $true)) {
      $inBlock = $false
      for ($p = $member.Parent; $null -ne $p; $p = $p.Parent) { if ($p -is [System.Management.Automation.Language.ScriptBlockExpressionAst]) { $inBlock = $true } }
      Assert-Wt ($inBlock -or $member.Extent.Text -notmatch '(?i)Registry|SetEnvironmentVariable|SetAccessControl') ('Not run: line {0} of install.ps1 writes to the machine' -f $member.Extent.StartLineNumber)
    }
  }
  $text = [Collections.Generic.List[string]]::new()
  foreach ($name in $kept) { if ($names -ccontains $name) { $text.Add((Get-WtFunctionText -Name 'install.ps1' -Function $name)) } }
  foreach ($stub in $stubs.Values) { $text.Add($stub) }
  foreach ($line in $cmdlets) { $text.Add($line) }
  foreach ($statement in $statements) {
    $text.Add($statement.Extent.Text)
    if ($statement -is [System.Management.Automation.Language.AssignmentStatementAst] -and $statement.Left -is [System.Management.Automation.Language.VariableExpressionAst]) {
      $variable = $statement.Left.VariablePath.UserPath
      if ($moved.ContainsKey($variable)) { $text.Add('$' + $variable + ' = ' + (ConvertTo-WtQuoted $moved[$variable])) }
    }
  }
  $driver = Join-Path $stage 'flow.ps1'
  Write-WtText -TestHome $testHome -Path $driver -Text ($text -join "`r`n")
  $r = Invoke-WtDriver -Shell $script:WtPwsh -Path $driver -Arguments $Arguments -Seconds 60
  $out = @(Get-WtLines -Text $r.Stdout)
  $made = @(Get-ChildItem -LiteralPath $agentspace -Force -Name | Where-Object { $_ -cne 'install-warnings' } | Sort-Object)
  return [pscustomobject]@{
    ExitCode = $r.ExitCode
    Stderr = $r.Stderr
    Said = $out
    Calls = @($out | Where-Object { $_ -clike 'call *' -or $_ -clike 'register *' -or $_ -clike 'start *' } | ForEach-Object { $_ -creplace '\Acall ', '' })
    Path = @($out | Where-Object { $_ -clike 'path *' } | ForEach-Object { $_.Substring(5) })
    Errors = @($out | Where-Object { $_ -clike 'err *' }).Count + @(Get-WtLines -Text $r.Stderr).Count
    Own = @((Join-Path $agentspace 'bin'), (Join-Path $agentProfile '.local\bin'), (Join-Path $agentProfile 'AppData\Roaming\npm'))
    Folders = $folders
    Made = $made -join ','
    Warnings = Read-WtText -Path $warnings
  }
}

# The login shell's rule over stand-ins for the two cmdlets that write it: Git Bash only when bash.exe is there and
# Git's mark is not.
function Assert-WtShellRule {
  param([Parameter(Mandatory)][string]$Body)
  foreach ($row in @(@('there', 'no mark', 'bash'), @('there', 'a mark', 'other'), @('missing', 'no mark', 'other'))) {
    $dir = New-WtCase -TestHome $testHome
    $bash = Join-Path $dir 'bash.exe'
    $mark = Join-Path $dir 'installing-git'
    if ($row[0] -eq 'there') { Write-WtText -TestHome $testHome -Path $bash -Text 'there' }
    if ($row[1] -eq 'a mark') { Write-WtText -TestHome $testHome -Path $mark -Text "starting`n" }
    $text = @(
      '$ErrorActionPreference = ''Stop'''
      'function Test-Path { param($LiteralPath, $PathType) if ([string]$LiteralPath -like ''HKLM:*'') { return $true }; return (Microsoft.PowerShell.Management\Test-Path -LiteralPath $LiteralPath) }'
      'function New-Item { }'
      'function New-ItemProperty { param($LiteralPath, $Name, $PropertyType, $Value, [switch]$Force) if ($Name -eq ''DefaultShell'') { [Console]::Out.WriteLine(''shell '' + $Value) } }'
      ('$gitBashPath = ' + (ConvertTo-WtQuoted $bash))
      ('$gitMark = ' + (ConvertTo-WtQuoted $mark))
      '$powershell51Path = ''the other shell'''
      $Body) -join "`r`n"
    $driver = Join-Path $dir 'driver.ps1'
    Write-WtText -TestHome $testHome -Path $driver -Text $text
    $r = Invoke-WtDriver -Shell $winPowerShell -Path $driver
    Assert-WtEqual $r.ExitCode 0 ('Exit code of the driver: {0}' -f $r.Stderr)
    $want = 'shell ' + $(if ($row[2] -eq 'bash') { $bash } else { 'the other shell' })
    Assert-WtEqual (@(Get-WtLines -Text $r.Stdout | Where-Object { $_ -clike 'shell *' }) -join '|') $want ('With bash.exe {0} and {1}' -f $row[0], $row[1])
  }
}

try {
  $realBefore = Get-WtRealMark

  # --- A good run ---------------------------------------------------------------------------------------------------
  Test-WtCase 'Run (no plant: the whole run is its control): begun is first, each step has its step and done lines, finished is last, and the exit is 0' {
    $whole = Get-WtWholeRun
    Assert-WtWholeRun -Result $whole.Result
  }
  Test-WtCase 'Run (plant su4-one-at-a-time): powershell-7, git, uv and claude-code run together, and so do install, node, gh and cloudwatch' {
    $whole = Get-WtWholeRun
    Assert-WtWholeRun -Result $whole.Result
    $alone = @([IO.Directory]::GetFiles($whole.Case.Marks, 'alone-*') | ForEach-Object { (Split-Path -Leaf $_).Substring(6) })
    Assert-Wt ($alone.Count -eq 0) ('These steps waited 25 seconds for a step that runs beside them, which had not started: {0}' -f ($alone -join ', '))
  }
  Test-WtCase 'Forms (no plant: what each stand-in was given): install.ps1 gets -Only host, cloudwatch and tools, bootstrap.ps1 -Tool for each of its six, each once, and the patch check runs under PowerShell 7' {
    $whole = Get-WtWholeRun
    $want = [ordered]@{ 'install' = '-Only host'; 'cloudwatch' = '-Only cloudwatch'; 'tools' = '-Only tools' }
    foreach ($tool in $toolSteps) { $want[$tool] = '-Tool ' + $tool }
    foreach ($name in $want.Keys) {
      $starts = @(Get-WtRecords -Case $whole.Case -Step $name -Kind 'start')
      Assert-WtEqual $starts.Count 1 ('The runs of the step ' + $name)
      Assert-WtEqual $starts[0].Given $want[$name] ('The arguments of the step ' + $name)
    }
    Assert-WtEqual @(Get-WtRecords -Case $whole.Case -Step 'install-other' -Kind 'start').Count 0 'Runs of install.ps1 in another form'
    $calls = @(Get-WtPatchCalls -Case $whole.Case)
    Assert-Wt ($calls.Count -ge 1) 'The patch step MUST ask agentspace-patch-check.ps1 beside setup.ps1'
    foreach ($call in $calls) { Assert-Wt ([int](([IO.File]::ReadAllText($call) -split '\|')[1]) -ge 7) 'The patch check MUST run under PowerShell 7' }
  }
  Test-WtCase 'State (no plant: read from the whole run): Nothing but the lines is on stdout, the rest is on stderr and in output, events holds the lines without their prefix, and archive a SHA-256' {
    $whole = Get-WtWholeRun
    $state = $whole.Case.State
    Assert-WtForm -Result $whole.Result
    Assert-Wt ($whole.Result.Stderr.Contains('noise-err-git')) 'What a step writes on its stderr MUST reach the follower''s stderr'
    Assert-Wt ($whole.Result.Stderr.Contains('noise-out-git')) 'What a step writes on its stdout MUST reach the follower''s stderr'
    $output = Read-WtText -Path (Join-Path $state 'output')
    Assert-Wt ($output.Contains('noise-err-git') -and $output.Contains('noise-out-git')) 'output MUST hold what the steps write'
    Assert-WtEqual ((Get-WtEvents -Case $whole.Case) -join "`n") ($whole.Result.Said -join "`n") 'events, against the lines of stdout without their prefix'
    Assert-Wt ((Read-WtText -Path (Join-Path $state 'archive')).Trim() -match '\A[0-9a-fA-F]{64}\z') 'archive MUST hold the SHA-256 of the folder''s files'
    Assert-Wt (Test-Path -LiteralPath (Join-Path $state 'run.lock') -PathType Leaf) 'run.lock MUST be in the state folder'
  }

  # --- What waits for what ------------------------------------------------------------------------------------------
  Test-WtSetupCase 'Order (plant su5-msi-early): install, node, gh and cloudwatch start only once powershell-7 has ended' {
    param($c)
    Set-WtMark -Case $c -Name 'hold-powershell-7'
    $run = Start-WtSetup -Case $c
    Wait-WtHeld -Case $c -Steps @('powershell-7')
    Wait-WtEnded -Case $c -Steps @('git', 'uv', 'claude-code')
    Start-Sleep -Seconds 4
    foreach ($name in @('install', 'node', 'gh', 'cloudwatch', 'tools')) { Assert-WtEqual @(Get-WtRecords -Case $c -Step $name -Kind 'start').Count 0 ('Starts of ' + $name + ' while powershell-7 runs') }
    Assert-WtEqual @(Get-WtPatchCalls -Case $c).Count 0 'Asks of the patch check while powershell-7 runs'
    Set-WtMark -Case $c -Name 'release-powershell-7'
    $r = Wait-WtSetup -Run $run
    Assert-WtWholeRun -Result $r
    $seconds = @($r.Said | Where-Object { $_ -clike 'done powershell-7 *' })[0] -split ' '
    Assert-Wt ([int]$seconds[2] -ge 3) ('done gives the whole seconds of its step, which was held 4 seconds or more: {0}' -f ($seconds -join ' '))
  }
  foreach ($row in @(@('git', '(no plant: su6 is gh''s)'), @('gh', '(plant su6-tools-not-gh)'), @('node', '(no plant: su6 is gh''s)'), @('install', '(plant su7-patch-early)'))) {
    $awaited = $row[0]
    Test-WtSetupCase ("Order {0}: tools starts only once {1} has ended{2}" -f $row[1], $awaited, $(if ($awaited -ceq 'install') { ', and so does the wait for the patch run' })) {
      param($c)
      Set-WtMark -Case $c -Name ('hold-' + $awaited)
      $run = Start-WtSetup -Case $c
      Wait-WtHeld -Case $c -Steps @($awaited)
      Wait-WtEnded -Case $c -Steps @(@('powershell-7', 'git', 'gh', 'node', 'install', 'cloudwatch') | Where-Object { $_ -cne $awaited })
      Start-Sleep -Seconds 4
      Assert-WtEqual @(Get-WtRecords -Case $c -Step 'tools' -Kind 'start').Count 0 ('Starts of tools while ' + $awaited + ' runs')
      if ($awaited -ceq 'install') { Assert-WtEqual @(Get-WtPatchCalls -Case $c).Count 0 'Asks of the patch check while install runs' }
      Set-WtMark -Case $c -Name ('release-' + $awaited)
      $r = Wait-WtSetup -Run $run
      Assert-WtWholeRun -Result $r
      Assert-Wt (@(Get-WtRecords -Case $c -Step 'tools' -Kind 'start')[0].Ticks -ge @(Get-WtRecords -Case $c -Step $awaited -Kind 'end')[0].Ticks) ('tools MUST start after {0} ended' -f $awaited)
    }
  }

  # --- The patch run ------------------------------------------------------------------------------------------------
  Test-WtSetupCase 'Patch (plant su8-pending-is-done): Nothing says finished while the patch run is pending, and the check is asked again' {
    param($c)
    Set-WtMark -Case $c -Name 'hold-patch'
    $run = Start-WtSetup -Case $c
    Wait-WtEnded -Case $c -Steps @($allSteps | Where-Object { $_ -cne 'patch' })
    Wait-WtFor -Awaited 'the first ask of the patch check' -Condition { @(Get-WtPatchCalls -Case $c).Count -ge 1 }
    Wait-WtFor -Awaited 'two more asks of the patch check' -Condition { @(Get-WtPatchCalls -Case $c).Count -ge 3 }
    Assert-Wt (-not $run.Process.HasExited) 'The follower MUST still follow while the patch run is pending'
    $events = @(Get-WtEvents -Case $c)
    Assert-Wt (@($events | Where-Object { $_ -clike 'finished *' }).Count -eq 0) ('finished MUST NOT be said while the patch run is pending: {0}' -f ($events -join ' / '))
    Assert-Wt (@(Get-WtPatchCalls -Case $c).Count -ge 2) 'The patch check MUST be asked again while it says pending'
    Set-WtMark -Case $c -Name 'release-patch'
    Assert-WtWholeRun -Result (Wait-WtSetup -Run $run)
  }
  Test-WtSetupCase 'Patch (plant su9-no-patch-failed): A failed patch run gives patch-failed once, and the run finishes with exit 0' {
    param($c)
    Set-WtMark -Case $c -Name 'patch-word' -Lines @('failed')
    $r = Invoke-WtSetup -Case $c
    Assert-Wt ($r.ExitCode -eq 0) (Format-WtSaid $r)
    Assert-WtForm -Result $r
    Assert-WtEqual @($r.Said | Where-Object { $_ -ceq 'patch-failed' }).Count 1 'patch-failed lines'
    Assert-Wt ($r.Said[-1] -clike 'finished *') (Format-WtSaid $r)
  }

  # --- Warnings -----------------------------------------------------------------------------------------------------
  Test-WtSetupCase 'Warnings (plant su10-keeps-prefix): Every install.ps1 warning of the three parts comes once as warning <text>, without its prefix, nothing else of those steps does, and install-warnings loses what an earlier run left' {
    param($c)
    $expected = @(1..20 | ForEach-Object { 'warning-host-{0}' -f $_ }) + @(1..20 | ForEach-Object { 'warning-cw-{0}' -f $_ }) + @('warning-tools-1', 'warning-tools-2 with "quotes", %PATH% and a \')
    Set-WtMark -Case $c -Name 'meet'
    Set-WtMark -Case $c -Name 'warn-install' -Lines @($expected[0..19])
    Set-WtMark -Case $c -Name 'warn-cloudwatch' -Lines @($expected[20..39])
    Set-WtMark -Case $c -Name 'warn-tools' -Lines @($expected[40..41])
    Set-WtMark -Case $c -Name 'say-install' -Lines @('install.ps1: not-a-warning line')
    $file = Join-Path (Split-Path -Parent $c.State) 'install-warnings'
    Write-WtText -TestHome $testHome -Path $file -Text "install.ps1: warning: of an earlier run`n"
    $r = Invoke-WtSetup -Case $c -Seconds 120
    Assert-WtWholeRun -Result $r
    $got = @($r.Said | Where-Object { $_ -clike 'warning *' } | ForEach-Object { $_.Substring(8) })
    $lost = @($expected | Where-Object { $got -cnotcontains $_ })
    Assert-Wt ($lost.Count -eq 0) ('{0} warnings are lost or changed, the first: {1}; the warnings given: {2}' -f $lost.Count, $lost[0], (@($got | Select-Object -First 3) -join ' / '))
    Assert-WtEqual $got.Count $expected.Count 'The warning lines'
    Assert-Wt (-not $r.Stdout.Contains('install.ps1:')) 'No line of stdout MAY keep install.ps1''s prefix'
    Assert-Wt (-not $r.Stdout.Contains('not-a-warning')) 'A line that is no warning MUST NOT reach stdout'
    Assert-WtEqual (Read-WtText -Path $file) '' 'install-warnings, to which no stand-in adds a line'
  }

  # --- A step that fails --------------------------------------------------------------------------------------------
  Test-WtSetupCase 'Failed (plant su11-fail-stops): A tool that fails stops no other: every other step is done, and failed <name> is the last line, with exit 1' {
    param($c)
    Set-WtMark -Case $c -Name 'exit-uv' -Lines @('1')
    Set-WtMark -Case $c -Name 'say-uv' -Lines @('bootstrap.ps1: uv could not be installed: the stand-in says no')
    $r = Invoke-WtSetup -Case $c
    Assert-WtEqual (Assert-WtFailedRun -Result $r) 'uv' 'The failed step'
    Assert-WtStepsDone -Result $r -Steps @($allSteps | Where-Object { $_ -cne 'uv' })
    Assert-Wt (@($r.Said | Where-Object { $_ -clike 'done uv *' }).Count -eq 0) 'A failed step MUST NOT be done'
  }
  Test-WtSetupCase 'Failed (plants su12-two-failed, su58-warning-unseen): Of two tools that fail, one is a warning <name> failed after <seconds> seconds: <why>, before the one failed line' {
    param($c)
    Set-WtMark -Case $c -Name 'exit-git' -Lines @('1')
    Set-WtMark -Case $c -Name 'exit-node' -Lines @('3')
    $r = Invoke-WtSetup -Case $c
    $last = Assert-WtFailedRun -Result $r
    $other = @($r.Said | Where-Object { $_ -cmatch '\Awarning (git|node) failed after [0-9]+ seconds: .+\z' })
    Assert-WtEqual $other.Count 1 ('Warnings of the other failed step ({0})' -f (Format-WtSaid $r))
    $named = @($last, ($other[0] -split ' ')[1]) | Sort-Object
    Assert-WtEqual ($named -join ',') 'git,node' 'The two failed steps'
    Assert-WtWarningsPrinted -Result $r -Least 1
    Assert-WtStepsDone -Result $r -Steps @($allSteps | Where-Object { $_ -cne 'git' -and $_ -cne 'node' })
  }
  Test-WtSetupCase 'Failed (plants su13-runs-without-ps7, su58-warning-unseen): powershell-7 failed: git, uv and claude-code are done, the six that need it are not run and are named, and the run fails' {
    param($c)
    Set-WtMark -Case $c -Name 'exit-powershell-7' -Lines @('1')
    $r = Invoke-WtSetup -Case $c
    $last = Assert-WtFailedRun -Result $r
    Assert-Wt ($last -cne 'cloudwatch') 'cloudwatch is never a failed step'
    Assert-WtStepsDone -Result $r -Steps @('git', 'uv', 'claude-code')
    foreach ($name in @('install', 'node', 'gh', 'cloudwatch', 'tools')) { Assert-WtEqual @(Get-WtRecords -Case $c -Step $name -Kind 'start').Count 0 ('Runs of ' + $name + ' with no PowerShell 7') }
    Assert-WtEqual @(Get-WtPatchCalls -Case $c).Count 0 'Asks of the patch check with no PowerShell 7'
    $told = @($r.Said | Where-Object { $_ -clike 'warning *' -or $_ -clike 'failed *' }) -join "`n"
    foreach ($name in @('powershell-7', 'install', 'node', 'gh', 'cloudwatch', 'tools', 'patch')) { Assert-Wt ($told -cmatch ('(?<![A-Za-z0-9-])' + $name + '(?![A-Za-z0-9-])')) ('The lines MUST say that {0} did not run or failed: {1}' -f $name, (Format-WtSaid $r)) }
    Assert-WtWarningsPrinted -Result $r -Least 1
  }
  Test-WtSetupCase 'Failed (plants su14-cloudwatch-fails, su58-warning-unseen): A cloudwatch step that fails is a warning and never a failed step' {
    param($c)
    Set-WtMark -Case $c -Name 'exit-cloudwatch' -Lines @('1')
    $r = Invoke-WtSetup -Case $c
    Assert-Wt ($r.ExitCode -eq 0) (Format-WtSaid $r)
    Assert-WtForm -Result $r
    Assert-Wt ($r.Said[-1] -clike 'finished *') (Format-WtSaid $r)
    Assert-Wt (@($r.Said | Where-Object { $_ -clike 'failed *' }).Count -eq 0) (Format-WtSaid $r)
    Assert-Wt (@($r.Said | Where-Object { $_ -clike 'warning *' -and $_ -match '(?i)cloudwatch' }).Count -ge 1) ('A warning MUST say it: {0}' -f (Format-WtSaid $r))
    Assert-WtWarningsPrinted -Result $r -Least 1
  }
  Test-WtSetupCase 'Failed (no plant: su11 bounds it): install fails: its warnings come all the same, tools still runs, and failed install is the last line' {
    param($c)
    Set-WtMark -Case $c -Name 'warn-install' -Lines @('warning-before-the-failure')
    Set-WtMark -Case $c -Name 'exit-install' -Lines @('1')
    $r = Invoke-WtSetup -Case $c
    Assert-WtEqual (Assert-WtFailedRun -Result $r) 'install' 'The failed step'
    Assert-Wt ($r.Said -ccontains 'warning warning-before-the-failure') (Format-WtSaid $r)
    Assert-WtEqual @(Get-WtRecords -Case $c -Step 'tools' -Kind 'start').Count 1 'Runs of tools'
  }

  # --- A worker that is killed --------------------------------------------------------------------------------------
  foreach ($killed in $allSteps) {
    $tags = if ($killed -ceq 'git') { '(plants su15-no-lost, su16-marks-cleared, su32-beside-old)' } elseif ($killed -ceq 'patch') { '(plant su15-no-lost)' } else { '(plants su15-no-lost, su32-beside-old)' }
    Test-WtSetupCase ("Killed {0}: A worker killed in the step {1}: the follower says lost with exit 4, and the next start waits for that step's end, goes on, ends right and reads no line of the dead run" -f $tags, $killed) {
      param($c)
      Set-WtMark -Case $c -Name ('hold-' + $killed)
      if ($killed -ceq 'install') { Set-WtMark -Case $c -Name ('warn-' + $killed) -Lines @('warning-of-the-dead-run') }
      $first = Start-WtSetup -Case $c
      if ($killed -ceq 'patch') { Wait-WtFor -Awaited 'the first ask of the patch check' -Condition { @(Get-WtPatchCalls -Case $c).Count -ge 1 } }
      else { Wait-WtHeld -Case $c -Steps @($killed) }
      Start-Sleep -Seconds 1
      $worker = Get-WtOneWorker -Case $c
      Assert-Wt (Stop-WtProcess -Id $worker.ProcessId -Started $worker.CreationDate) 'The worker was not ended'
      $r1 = Wait-WtSetup -Run $first -Seconds 30
      Assert-WtForm -Result $r1
      Assert-WtEqual $r1.ExitCode 4 ('Exit code of the follower of a killed worker ({0})' -f (Format-WtSaid $r1))
      Assert-WtEqual $r1.Said[-1] 'lost' 'The last line of the follower of a killed worker'
      Assert-Wt (@($r1.Said | Where-Object { $_ -clike 'finished *' -or $_ -clike 'failed *' }).Count -eq 0) (Format-WtSaid $r1)
      if ($killed -ceq 'patch') { Set-WtMark -Case $c -Name 'release-patch' }
      if ($killed -ceq 'install') { Remove-WtFile -TestHome $testHome -Path (Join-Path $c.Marks ('warn-' + $killed)) }
      # A tool's mark that the dead run left, which bootstrap.ps1 reads at its next start (W4).
      if ($killed -ceq 'git') { Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'installing-git') -Text "1 1`r`n" }
      # The step that the dead worker started still runs. Beside a second one of its kind it could take a mark away or
      # replace a file under it, so the next worker MUST begin nothing until it has ended. The patch run's looks end at once.
      $second = Start-WtSetup -Case $c
      if ($killed -cne 'patch') {
        # It holds the lock before it looks for steps left at work.
        Wait-WtFor -Awaited 'the next worker to hold the lock' -Condition { Test-WtLocked -Case $c }
        Start-Sleep -Seconds 2
        Assert-WtEqual (@(Get-WtEvents -Case $c)[0]) ('begun ' + (Get-WtNumber -Result $r1)) 'The run that events holds while a step of the dead worker still runs'
        Set-WtMark -Case $c -Name ('release-' + $killed)
      }
      $r2 = Wait-WtSetup -Run $second -Seconds 90
      Assert-WtWholeRun -Result $r2
      Assert-Wt ((Get-WtNumber -Result $r2) -cne (Get-WtNumber -Result $r1)) 'The next start MUST have a number of its own'
      Assert-Wt (-not $r2.Stdout.Contains('warning-of-the-dead-run')) 'The next start MUST read no line of the dead run'
      if ($killed -ceq 'git') {
        $starts = @(Get-WtRecords -Case $c -Step 'git' -Kind 'start')
        Assert-WtEqual $starts[-1].Mark '1' 'Whether installing-git was still there when the next run started git'
      }
    }
  }

  Test-WtSetupCase 'Killed (plant su38-no-reason): A worker that ends before it begins leaves its reason, and the follower says it, and lost with exit 4' {
    param($c)
    # A folder in the place of `output`, which no worker can make a file of.
    [void](New-WtFolder -TestHome $testHome -Path (Join-Path $c.State 'output'))
    $r = Invoke-WtSetup -Case $c
    Assert-WtEqual $r.ExitCode 4 ('Exit code ({0})' -f (Format-WtSaid $r))
    Assert-WtEqual ($r.Said -join ' / ') 'lost' 'Stdout'
    Assert-Wt ($r.Stderr -match 'ended before it began its first step: (?!it left no reason)\S') ('Stderr MUST give the reason: {0}' -f $r.Stderr)
  }
  Test-WtCase 'Number (plant su37-held-is-none): The number of a run is read once a program that holds events lets it go, and is none only when the file is not there' {
    $dir = New-WtCase -TestHome $testHome
    $events = Join-Path $dir 'events'
    Write-WtText -TestHome $testHome -Path $events -Text "begun 77`nfinished 9`n"
    $driver = Join-Path $dir 'driver.ps1'
    Write-WtText -TestHome $testHome -Path $driver -Text (@(
        '$ErrorActionPreference = ''Stop'''
        (Get-WtFunctionText -Name 'setup.ps1' -Function 'Open-AgentspaceShared')
        (Get-WtFunctionText -Name 'setup.ps1' -Function 'Get-AgentspaceRunNumber')
        ('[Console]::Out.WriteLine(''none='' + (Get-AgentspaceRunNumber {0}))' -f (ConvertTo-WtQuoted (Join-Path $dir 'nothing')))
        ('[IO.File]::WriteAllText({0}, ''asks'')' -f (ConvertTo-WtQuoted (Join-Path $dir 'asks')))
        ('[Console]::Out.WriteLine(''held='' + (Get-AgentspaceRunNumber {0}))' -f (ConvertTo-WtQuoted $events))) -join "`r`n")
    $hold = [IO.File]::Open($events, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::None)
    try {
      $task = [Diagnostics.ProcessStartInfo]::new($winPowerShell)
      foreach ($a in @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $driver)) { $task.ArgumentList.Add($a) }
      $task.UseShellExecute = $false
      $task.RedirectStandardOutput = $true
      $process = [Diagnostics.Process]::Start($task)
      $out = $process.StandardOutput.ReadToEndAsync()
      Wait-WtFor -Awaited 'the driver to ask' -Condition { Test-Path -LiteralPath (Join-Path $dir 'asks') }
      Start-Sleep -Seconds 2
    } finally { $hold.Dispose() }
    Assert-Wt ($process.WaitForExit(30000)) 'The driver did not end'
    Assert-WtEqual (@(Get-WtLines -Text $out.Result) -join ',') 'none=,held=77' 'The numbers'
  }
  Test-WtCase 'Limits (no plant: read from the constants): A worker works for 90 minutes at most and waits 10 minutes at most for the lock, longer than for the steps that an earlier one left' {
    Assert-WtEqual (Get-WtAssigned -Name 'setup.ps1' -Variable 'workLimitSeconds') '5400' '$workLimitSeconds'
    Assert-WtEqual (Get-WtAssigned -Name 'setup.ps1' -Variable 'lockLimitSeconds') '600' '$lockLimitSeconds'
    Assert-Wt ((Get-WtFunctionText -Name 'setup.ps1' -Function 'Wait-AgentspaceOldSteps') -match 'TotalSeconds -lt 300 ') 'The wait for old steps MUST end at 300 seconds'
    foreach ($call in @((Get-WtAst 'bootstrap.ps1').FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and @('Invoke-WebRequest', 'Invoke-RestMethod') -contains $n.GetCommandName() }, $true))) {
      Assert-Wt ($call.Extent.Text -match ' -TimeoutSec (\$answerSeconds|600)$') ('A web call with no limit: line {0}' -f $call.Extent.StartLineNumber)
    }
  }

  # --- One worker, and its followers --------------------------------------------------------------------------------
  Test-WtSetupCase 'Worker (plant su2-child-worker): The worker is no child of the follower' {
    param($c)
    Set-WtMark -Case $c -Name 'hold-git'
    $run = Start-WtSetup -Case $c
    Wait-WtHeld -Case $c -Steps @('git')
    $worker = Get-WtOneWorker -Case $c
    Assert-Wt ($worker.ParentProcessId -ne $run.Process.Id) 'The worker MUST NOT be the follower''s child, since the end of an ssh session ends its children'
    Set-WtMark -Case $c -Name 'release-git'
    Assert-WtWholeRun -Result (Wait-WtSetup -Run $run)
  }
  Test-WtSetupCase 'Lock (plant su1-shared-lock): The worker holds run.lock, shared with nobody, while it runs, and it is free once the worker has ended' {
    param($c)
    Set-WtMark -Case $c -Name 'hold-git'
    $run = Start-WtSetup -Case $c
    Wait-WtHeld -Case $c -Steps @('git')
    $lock = Join-Path $c.State 'run.lock'
    $refused = $false
    try { [IO.File]::Open($lock, [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)).Dispose() } catch [IO.IOException] { $refused = $true }
    Assert-Wt $refused 'run.lock MUST be held, shared with nobody, while the worker runs'
    Set-WtMark -Case $c -Name 'release-git'
    Assert-WtWholeRun -Result (Wait-WtSetup -Run $run)
    Wait-WtFor -Awaited 'the worker to end' -Condition { @(Get-WtWorkers -Case $c).Count -eq 0 }
    [IO.File]::Open($lock, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::None).Dispose()
  }
  Test-WtSetupCase 'Follow (no plant: su3 and su1 bound it): A killed follower leaves the worker running, and a second start with the same files follows the same run from its first line' {
    param($c)
    Set-WtMark -Case $c -Name 'hold-git'
    $first = Start-WtSetup -Case $c
    Wait-WtHeld -Case $c -Steps @('git')
    Wait-WtFor -Awaited 'the first line of the run' -Condition { @(Get-WtEvents -Case $c | Where-Object { $_ -clike 'begun *' }).Count -eq 1 }
    $begun = @(Get-WtEvents -Case $c)[0]
    $worker = Get-WtOneWorker -Case $c
    $first.Process.Kill()
    [void]$first.Process.WaitForExit(10000)
    Start-Sleep -Seconds 2
    Assert-WtEqual (Get-WtOneWorker -Case $c).ProcessId $worker.ProcessId 'The worker, once its follower is gone'
    $second = Start-WtSetup -Case $c
    Start-Sleep -Seconds 4
    Assert-Wt (-not $second.Process.HasExited) 'The second start MUST follow the run that is under way'
    Set-WtMark -Case $c -Name 'release-git'
    $r = Wait-WtSetup -Run $second
    Assert-WtWholeRun -Result $r
    Assert-WtEqual $r.Said[0] $begun 'The first line of the second follower'
    Assert-WtEqual ($r.Said -join "`n") ((Get-WtEvents -Case $c) -join "`n") 'The second follower''s lines, against the run''s whole events'
    foreach ($name in @($allSteps | Where-Object { $_ -cne 'patch' })) { Assert-WtEqual @(Get-WtRecords -Case $c -Step $name -Kind 'start').Count 1 ('Starts of ' + $name + ', over both followers') }
  }
  Test-WtSetupCase 'Two at once (plant su1-shared-lock): Two starts at the same moment give one worker, and both follow it to its end' {
    param($c)
    Set-WtMark -Case $c -Name 'hold-git'
    $one = Start-WtSetup -Case $c
    $two = Start-WtSetup -Case $c
    Wait-WtHeld -Case $c -Steps @('git')
    Start-Sleep -Seconds 5
    [void](Get-WtOneWorker -Case $c)
    Set-WtMark -Case $c -Name 'release-git'
    $r1 = Wait-WtSetup -Run $one
    $r2 = Wait-WtSetup -Run $two
    Assert-WtWholeRun -Result $r1
    Assert-WtWholeRun -Result $r2
    Assert-WtEqual (Get-WtNumber -Result $r2) (Get-WtNumber -Result $r1) 'The number of the two followers'
    foreach ($name in @($allSteps | Where-Object { $_ -cne 'patch' })) { Assert-WtEqual @(Get-WtRecords -Case $c -Step $name -Kind 'start').Count 1 ('Starts of ' + $name) }
  }
  foreach ($row in @(@('changed bytes', '(plants su3-follows-any, su59-waits-unsaid)'), @('a file under another name with the same bytes', '(plants su17-names-unhashed, su59-waits-unsaid)'))) {
    $kind = $row[0]
    Test-WtSetupCase ("Other files {0}: A start whose folder has {1} says that it waits, waits for the run under way to end, then has a run of its own with a new number" -f $row[1], $kind) {
      param($c)
      $other = New-WtStage -Case $c -Name 'stage2'
      if ($kind -ceq 'changed bytes') { Write-WtText -TestHome $testHome -Path (Join-Path $other 'install.ps1') -Text ($standInInstall + "`r`n# Another version`r`n") }
      else {
        # Both sort after every other file, so the folders differ in this one name alone.
        Write-WtText -TestHome $testHome -Path (Join-Path $c.Dir 'stage\z-one.txt') -Text 'the same'
        Write-WtText -TestHome $testHome -Path (Join-Path $other 'z-two.txt') -Text 'the same'
      }
      Set-WtMark -Case $c -Name 'hold-git'
      $first = Start-WtSetup -Case $c
      Wait-WtHeld -Case $c -Steps @('git')
      $second = Start-WtSetup -Case $c -Stage 'stage2'
      Start-Sleep -Seconds 6
      Assert-Wt (-not $second.Process.HasExited) 'The second start MUST wait'
      Assert-WtEqual @(Get-WtRecords -Case $c -Step 'git' -Kind 'start').Count 1 'Starts of git while the first run is under way'
      Set-WtMark -Case $c -Name 'release-git'
      $r1 = Wait-WtSetup -Run $first
      $r2 = Wait-WtSetup -Run $second
      Assert-WtWholeRun -Result $r1
      Assert-WtWholeRun -Result $r2
      Assert-WtWaiting -Result $r1 -Times 0
      Assert-WtWaiting -Result $r2 -Times 1
      Assert-Wt ((Get-WtNumber -Result $r2) -cne (Get-WtNumber -Result $r1)) 'The second start MUST have a run of its own'
      $ownStarts = @(foreach ($name in $allSteps) { Get-WtRecords -Case $c -Step $name -Kind 'start' | Where-Object { $_.Stage -ceq 'stage2' } })
      Assert-WtEqual $ownStarts.Count 9 'Steps run from the second folder'
      $firstEnds = @(foreach ($name in $allSteps) { Get-WtRecords -Case $c -Step $name -Kind 'end' | Where-Object { $_.Stage -ceq 'stage' } })
      Assert-Wt (($ownStarts.Ticks | Measure-Object -Minimum).Minimum -ge ($firstEnds.Ticks | Measure-Object -Maximum).Maximum) 'The second run MUST start once the first one''s steps have ended'
    }
  }
  Test-WtSetupCase 'Again (plant su18-same-number): A start after a finished run is a new run, with a new number, events begun anew and every step run again' {
    param($c)
    $r1 = Invoke-WtSetup -Case $c
    Assert-WtWholeRun -Result $r1
    Wait-WtFor -Awaited 'the worker to end' -Condition { @(Get-WtWorkers -Case $c).Count -eq 0 }
    $r2 = Invoke-WtSetup -Case $c
    Assert-WtWholeRun -Result $r2
    Assert-Wt ((Get-WtNumber -Result $r2) -cne (Get-WtNumber -Result $r1)) 'Each run has a new number'
    Assert-WtEqual @(Get-WtEvents -Case $c | Where-Object { $_ -clike 'begun *' }).Count 1 'begun lines in events after two runs'
    Assert-WtEqual ([regex]::Matches((Read-WtText -Path (Join-Path $c.State 'output')), 'noise-err-git')).Count 1 'The lines of git in output after two runs'
    foreach ($name in @($allSteps | Where-Object { $_ -cne 'patch' })) { Assert-WtEqual @(Get-WtRecords -Case $c -Step $name -Kind 'start').Count 2 ('Starts of ' + $name + ' over two runs') }
  }

  # --- The steps that the archive names (#0652, W1) -----------------------------------------------------------------
  foreach ($row in @(
      @('no steps file', $null, 'the archive has no steps'),
      @('an empty file', '', "the archive's steps are not one line of names"),
      @('an empty line', "`n", "the archive's steps are not one line of names"),
      @('two lines', "git`nuv`n", "the archive's steps are not one line of names"),
      @('two spaces', "git  uv`n", "the archive's steps are not one line of names"),
      @('a name twice', "git uv git`n", "the step 'git' is named twice"),
      @('a name that is not known', "git Git`n", "the archive's steps are not one line of names"),
      @('another platform''s step', "git swap`n", "the step 'swap' is not one this host knows"))) {
    $given = $row[1]
    $why = $row[2]
    Test-WtSetupCase ('Steps (plant su46-steps-unchecked): An archive with {0} is failed unpack 0 <why>, before any step, and its folder is gone' -f $row[0]) {
      param($c)
      $stage = New-WtStage -Case $c -Name '.agentspace-setup-aaaaaaaaaa'
      if ($null -eq $given) { Remove-WtFile -TestHome $testHome -Path (Join-Path $stage 'steps') } else { Write-WtText -TestHome $testHome -Path (Join-Path $stage 'steps') -Text $given }
      $r = Invoke-WtSetup -Case $c -Stage '.agentspace-setup-aaaaaaaaaa'
      Assert-WtEqual ($r.Said -join ' / ') ('failed unpack 0 ' + $why) 'Stdout'
      Assert-WtEqual $r.ExitCode 1 'Exit code'
      Assert-WtEqual (Get-WtArchives -Case $c) '' 'What is left in the home'
      Assert-WtEqual @([IO.Directory]::GetFiles($c.Marks)).Count 0 'Scripts that were run'
      Assert-Wt (-not (Test-Path -LiteralPath $c.State)) 'No worker MAY be started'
    }
  }
  foreach ($row in @(
      @('sync', @('rules', 'powershell-7', 'install', 'cloudwatch', 'tools', 'patch')),
      @('bootstrap', @('powershell-7', 'git', 'uv', 'claude-code', 'node', 'gh', 'tools')),
      @('one', @('tools')))) {
    $asked = $row[1]
    Test-WtSetupCase ('Steps (plant su47-every-step): The steps of {0} are run, each once, and no other is, and a wait for one that is not named counts for nothing' -f $row[0]) {
      param($c)
      # In the file they are in another order, which is not the one they run in.
      $turned = @($asked)
      [Array]::Reverse($turned)
      [void](New-WtStage -Case $c -Steps $turned)
      $r = Invoke-WtSetup -Case $c
      Assert-WtEqual $r.ExitCode 0 (Format-WtSaid $r)
      Assert-WtForm -Result $r
      Assert-Wt ($r.Said[-1] -clike 'finished *') (Format-WtSaid $r)
      Assert-WtStepsDone -Result $r -Steps $asked
      Assert-WtEqual @($r.Said | Where-Object { $_ -clike 'step *' }).Count $asked.Count 'The steps that were started'
      foreach ($name in @($allSteps | Where-Object { $_ -cne 'patch' })) { Assert-WtEqual @(Get-WtRecords -Case $c -Step $name -Kind 'start').Count ([int]($asked -ccontains $name)) ('Starts of ' + $name) }
      if ($asked -cnotcontains 'patch') { Assert-WtEqual @(Get-WtPatchCalls -Case $c).Count 0 'Asks of the patch check' }
      if ($asked -ccontains 'install') { Assert-Wt (@(Get-WtRecords -Case $c -Step 'tools' -Kind 'start')[0].Ticks -ge @(Get-WtRecords -Case $c -Step 'install' -Kind 'end')[0].Ticks) 'tools MUST still wait for install' }
    }
  }
  Test-WtSetupCase 'Steps (plant su48-steps-joined): A start with the same files and other steps waits for the run under way, then has one of its own' {
    param($c)
    [void](New-WtStage -Case $c -Name 'stage2' -Steps @('uv'))
    Set-WtMark -Case $c -Name 'hold-git'
    $first = Start-WtSetup -Case $c
    Wait-WtHeld -Case $c -Steps @('git')
    $second = Start-WtSetup -Case $c -Stage 'stage2'
    Start-Sleep -Seconds 4
    Assert-Wt (-not $second.Process.HasExited) 'The second start MUST wait'
    Set-WtMark -Case $c -Name 'release-git'
    Assert-WtWholeRun -Result (Wait-WtSetup -Run $first)
    $r = Wait-WtSetup -Run $second
    Assert-WtEqual (@($r.Said | Where-Object { $_ -clike 'step *' }) -join ' / ') 'step uv' 'The second run''s steps'
  }

  # --- rules (W7) ---------------------------------------------------------------------------------------------------
  Test-WtSetupCase 'Rules (plant su49-no-rules): The archive''s CLAUDE.md goes to .claude in the home, over an old one, and with none in the archive nothing is changed' {
    param($c)
    $there = Join-Path $c.Dir '.claude\CLAUDE.md'
    Assert-WtWholeRun -Result (Invoke-WtSetup -Case $c)
    Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $c.Dir '.claude'))) 'With no CLAUDE.md in the archive nothing MAY be made'
    foreach ($text in @("the first`n", "another`n")) {
      Write-WtText -TestHome $testHome -Path (Join-Path $c.Dir 'stage\CLAUDE.md') -Text $text
      Assert-WtWholeRun -Result (Invoke-WtSetup -Case $c)
      Assert-WtEqual (Read-WtText -Path $there) $text '.claude\CLAUDE.md'
    }
    Remove-WtFile -TestHome $testHome -Path (Join-Path $c.Dir 'stage\CLAUDE.md')
    Assert-WtWholeRun -Result (Invoke-WtSetup -Case $c)
    Assert-WtEqual (Read-WtText -Path $there) "another`n" '.claude\CLAUDE.md, after a run with none'
  }
  Test-WtSetupCase 'Rules (no plant: su11 bounds it): A CLAUDE.md that cannot be copied fails the step rules and stops no other' {
    param($c)
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Dir 'stage\CLAUDE.md') -Text "the first`n"
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Dir '.claude') -Text 'a file in the place of the folder'
    $r = Invoke-WtSetup -Case $c
    Assert-WtEqual (Assert-WtFailedRun -Result $r) 'rules' 'The failed step'
    Assert-WtStepsDone -Result $r -Steps $allSteps
  }

  # --- The end of the folder (W5) -----------------------------------------------------------------------------------
  Test-WtSetupCase 'Folder (plant su50-folder-stays): The worker removes its own folder before its last line, after a good run and after a failed one, and leaves a folder of any other name' {
    param($c)
    foreach ($exit in @('0', '1')) {
      $name = '.agentspace-setup-aaaaaaaaa' + $exit
      [void](New-WtStage -Case $c -Name $name)
      Set-WtMark -Case $c -Name 'exit-uv' -Lines @($exit)
      # The step that ends last is held, so that the folder is seen while the run goes on.
      Set-WtMark -Case $c -Name 'hold-tools'
      $run = Start-WtSetup -Case $c -Stage $name
      Wait-WtHeld -Case $c -Steps @('tools')
      Assert-WtEqual (Get-WtArchives -Case $c) $name 'The folder while its run is under way'
      Set-WtMark -Case $c -Name 'release-tools'
      $r = Wait-WtSetup -Run $run
      Assert-WtEqual $r.ExitCode ([int]$exit) (Format-WtSaid $r)
      Assert-WtEqual (Get-WtArchives -Case $c) '' 'What is left in the home'
      foreach ($mark in @('held-tools', 'release-tools')) { Remove-WtFile -TestHome $testHome -Path (Join-Path $c.Marks $mark) }
    }
    Assert-Wt (Test-Path -LiteralPath (Join-Path $c.Dir 'stage\setup.ps1')) 'A folder of another name MUST be left'
  }
  Test-WtSetupCase 'Folder (plant su51-joined-stays): A follower that joined another''s run removes its own folder at the end and not that run''s, and nothing of its name is compared' {
    param($c)
    $names = @('.agentspace-setup-aaaaaaaaaa', '.agentspace-setup-bbbbbbbbbb')
    foreach ($name in $names) { [void](New-WtStage -Case $c -Name $name) }
    Set-WtMark -Case $c -Name 'hold-git'
    $first = Start-WtSetup -Case $c -Stage $names[0]
    Wait-WtHeld -Case $c -Steps @('git')
    $second = Start-WtSetup -Case $c -Stage $names[1]
    Start-Sleep -Seconds 4
    Assert-WtEqual (Get-WtArchives -Case $c) ($names -join ' ') 'The folders while the run is under way'
    Set-WtMark -Case $c -Name 'release-git'
    $r1 = Wait-WtSetup -Run $first
    $r2 = Wait-WtSetup -Run $second
    Assert-WtWholeRun -Result $r1
    Assert-WtEqual ($r2.Said -join "`n") ($r1.Said -join "`n") 'The second follower''s lines, against the first one''s'
    Assert-WtEqual (Get-WtArchives -Case $c) '' 'What is left in the home'
  }
  Test-WtSetupCase 'Folder (plant su52-sweeps-young): A worker removes what earlier connections left more than 2 hours ago, and nothing younger or of another name' {
    param($c)
    $old = [DateTime]::UtcNow.AddMinutes(-125)
    $young = [DateTime]::UtcNow.AddMinutes(-115)
    foreach ($row in @(@('c', $old), @('d', $young))) {
      $folder = New-WtFolder -TestHome $testHome -Path (Join-Path $c.Dir ('.agentspace-setup-' + $row[0] * 10))
      Write-WtText -TestHome $testHome -Path (Join-Path $folder 'setup.ps1') -Text 'x'
      [IO.Directory]::SetCreationTimeUtc($folder, $row[1])
      foreach ($name in @(('.agentspace-setup-' + $row[0] * 10 + '.tgz'), ('.agentspace-localswim-' + $row[0] * 10 + '.gz'), ('.agentspace-other-' + $row[0]))) {
        Write-WtText -TestHome $testHome -Path (Join-Path $c.Dir $name) -Text 'x'
        [IO.File]::SetCreationTimeUtc((Join-Path $c.Dir $name), $row[1])
      }
    }
    # A follower that waited for long owns an old folder, which its own worker MUST NOT take for one that was left.
    $own = New-WtStage -Case $c -Name '.agentspace-setup-eeeeeeeeee'
    [IO.Directory]::SetCreationTimeUtc($own, $old)
    Assert-WtWholeRun -Result (Invoke-WtSetup -Case $c -Stage '.agentspace-setup-eeeeeeeeee')
    Assert-WtEqual (Get-WtArchives -Case $c) '.agentspace-localswim-dddddddddd.gz .agentspace-other-c .agentspace-other-d .agentspace-setup-dddddddddd .agentspace-setup-dddddddddd.tgz' 'What is left in the home'
  }

  # --- The limit (W6) -----------------------------------------------------------------------------------------------
  Test-WtSetupCase 'Limit (plants su53-limit-is-lost, su54-limit-unmarked, su58-warning-unseen): A run at its limit fails with its first step still at work, names the others in warnings and keeps its folder, and the next one waits for those steps, then removes it' {
    param($c)
    $names = @('.agentspace-setup-aaaaaaaaaa', '.agentspace-setup-bbbbbbbbbb')
    [void](New-WtStage -Case $c -Name $names[0] -Limit 45)
    [void](New-WtStage -Case $c -Name $names[1])
    foreach ($name in @('git', 'gh')) { Set-WtMark -Case $c -Name ('hold-' + $name) }
    Set-WtMark -Case $c -Name 'exit-uv' -Lines @('1')
    $r1 = Invoke-WtSetup -Case $c -Stage $names[0] -Seconds 80
    Assert-WtEqual (Assert-WtFailedRun -Result $r1) 'git' 'The failed step'
    $limit = "the set-up's limit of 0.75 minutes"
    Assert-Wt ($r1.Said[-1] -cmatch ('\Afailed git [0-9]+ it did not end before ' + [regex]::Escape($limit) + '\z')) (Format-WtSaid $r1)
    foreach ($form in @('\Awarning uv failed after [0-9]+ seconds: .+\z', ('\Awarning gh did not end before ' + [regex]::Escape($limit) + ' either, after [0-9]+ seconds\z'), ('\Awarning tools was not started before ' + [regex]::Escape($limit) + '\z'))) {
      Assert-WtEqual @($r1.Said | Where-Object { $_ -cmatch $form }).Count 1 ('Lines of the form {0} ({1})' -f $form, (Format-WtSaid $r1))
    }
    Assert-WtWarningsPrinted -Result $r1 -Least 3
    Assert-WtEqual (Get-WtArchives -Case $c) ($names -join ' ') 'The folders after the limit'
    Remove-WtFile -TestHome $testHome -Path (Join-Path $c.Marks 'exit-uv')
    $second = Start-WtSetup -Case $c -Stage $names[1]
    Wait-WtFor -Awaited 'the next worker to hold the lock' -Condition { Test-WtLocked -Case $c }
    Start-Sleep -Seconds 3
    Assert-WtEqual (@(Get-WtEvents -Case $c)[0]) ('begun ' + (Get-WtNumber -Result $r1)) 'The run that events holds while the old steps still run'
    Assert-WtEqual (Get-WtArchives -Case $c) ($names -join ' ') 'The folders while the old steps still run'
    foreach ($name in @('git', 'gh')) { Set-WtMark -Case $c -Name ('release-' + $name) }
    Assert-WtWholeRun -Result (Wait-WtSetup -Run $second -Seconds 90)
    Assert-WtEqual (Get-WtArchives -Case $c) '' 'What is left in the home'
    Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $c.State 'limit'))) 'The file of the limit MUST go with the steps that it names'
  }
  Test-WtSetupCase 'Limit: A list of steps still at work that cannot be read ends the run before its first step, with the reason, and the next one that can read it goes on' {
    param($c)
    [void](New-WtStage -Case $c -Name '.agentspace-setup-aaaaaaaaaa')
    $limit = Join-Path $c.State 'limit'
    Write-WtText -TestHome $testHome -Path $limit -Text ((Join-Path $c.Dir '.agentspace-setup-zzzzzzzzzz') + "`r`n")
    $hold = [IO.File]::Open($limit, 'Open', 'Read', 'None')
    try { $r = Invoke-WtSetup -Case $c -Stage '.agentspace-setup-aaaaaaaaaa' } finally { $hold.Dispose() }
    Assert-Wt ($r.ExitCode -ne 0 -and @($r.Said | Where-Object { $_ -clike 'step *' }).Count -eq 0) ('No step MUST have begun; {0}' -f (Format-WtSaid $r))
    Assert-Wt ($r.Stderr -match 'ended before it began its first step: (?!it left no reason)\S') ('Stderr MUST give the reason: {0}' -f $r.Stderr)
    Assert-Wt (Test-Path -LiteralPath $limit) 'The list MUST be kept'
    [void](New-WtStage -Case $c -Name '.agentspace-setup-bbbbbbbbbb')
    Assert-WtWholeRun -Result (Invoke-WtSetup -Case $c -Stage '.agentspace-setup-bbbbbbbbbb')
    Assert-Wt (-not (Test-Path -LiteralPath $limit)) 'The list MUST go once it is read'
  }
  Test-WtSetupCase 'Limit (plant su55-waits-after-any): After any other failed run nothing is waited for, though a program left in the background holds a print file' {
    param($c)
    Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'events') -Text "begun 5`nstep uv`nfailed uv 1 it broke`n"
    $print = Join-Path $c.State 'print-5-1'
    Write-WtText -TestHome $testHome -Path $print -Text 'x'
    $held = [IO.File]::Open($print, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::ReadWrite)
    try { Assert-WtWholeRun -Result (Invoke-WtSetup -Case $c -Seconds 100) } finally { $held.Dispose() }
  }

  # --- Every msiexec, and the one that finds another at work (W5) -----------------------------------------------------
  Test-WtCase 'Msiexec (plant su24-no-1618): An msiexec that exits 1618 twice and then 0 is run three times, with a pause, and is a success' {
    $r = Invoke-WtMsiexecRun -Codes '1618,1618,0' -Pause 0.4 -Limit 30
    Assert-WtEqual $r.Said 'code 0' 'What the function gave'
    Assert-WtEqual $r.Calls 3 'Runs of msiexec'
    Assert-Wt ($r.Seconds -ge 0.8) ('The two pauses of 0.4 seconds MUST pass between the runs, and {0} seconds passed in all' -f $r.Seconds)
  }
  Test-WtCase 'Msiexec (plant su24-no-1618): One that goes on giving 1618 fails after the limit, with the pinned words' {
    $r = Invoke-WtMsiexecRun -Codes '1618' -Pause 0.5 -Limit 4
    Assert-WtEqual $r.Said 'threw another install kept Windows Installer busy for 4 seconds' 'What the function did'
    Assert-Wt ($r.Calls -ge 2) ('It MUST be run again until the limit: {0} runs' -f $r.Calls)
    Assert-Wt ($r.Seconds -ge 4) ('It MUST NOT give up before the limit: {0} seconds' -f $r.Seconds)
  }
  Test-WtCase 'Msiexec (plant su25-retries-any-code): Any other code is given back after one run, 1603 and 3010 alike' {
    foreach ($code in @('1603', '3010', '1619')) {
      $r = Invoke-WtMsiexecRun -Codes ($code + ',0') -Pause 0.2 -Limit 10
      Assert-WtEqual $r.Said ('code ' + $code) ('What the function gave for ' + $code)
      Assert-WtEqual $r.Calls 1 ('Runs of an msiexec that exits ' + $code)
    }
  }
  Test-WtCase 'Msiexec (no plant: read from the parse tree): It waits 3 seconds between runs and gives up 300 seconds after the first 1618, unless told otherwise' {
    foreach ($n in @('install.ps1', 'bootstrap.ps1')) {
      $def = Get-WtDefinition -Name $n -Function 'Invoke-AgentspaceMsiexec'
      $got = @($def.Parameters | ForEach-Object { '{0}={1}' -f $_.Name.VariablePath.UserPath, $(if ($null -ne $_.DefaultValue) { $_.DefaultValue.Extent.Text }) })
      Assert-WtEqual ($got -join ', ') 'MsiexecPath=, ArgumentList=, PauseSeconds=3, LimitSeconds=300' ($n + '''s parameters')
    }
  }
  Test-WtCase 'Msiexec (plant su31-msi-direct): In both scripts only Invoke-AgentspaceMsiexec hands msiexec to Invoke-AgentspaceProgram' {
    foreach ($n in @('install.ps1', 'bootstrap.ps1')) {
      $calls = @((Get-WtAst $n).FindAll({ param($c) $c -is [System.Management.Automation.Language.CommandAst] -and $c.GetCommandName() -ceq 'Invoke-AgentspaceProgram' -and $c.CommandElements[1].Extent.Text -match '(?i)msiexec' }, $true))
      $outside = @(foreach ($call in $calls) {
          $holder = $call.Parent
          while ($null -ne $holder -and -not ($holder -is [System.Management.Automation.Language.FunctionDefinitionAst])) { $holder = $holder.Parent }
          if ($null -eq $holder -or $holder.Name -cne 'Invoke-AgentspaceMsiexec') { 'line {0}' -f $call.Extent.StartLineNumber }
        })
      Assert-Wt ($outside.Count -eq 0) ('{0} runs msiexec past the function that tries again: {1}' -f $n, ($outside -join ', '))
    }
  }

  # --- A tool half installed (W4) -------------------------------------------------------------------------------------
  Test-WtCase 'Mark (no plant: it is the control): A tool that is there with no mark is left as it is' {
    $r = Invoke-WtToolRun -Scenario 'ok' -Present
    Assert-WtEqual $r.Installs 0 'Runs of the installer'
    Assert-WtEqual $r.Failed '' 'Tools that failed'
  }
  Test-WtCase 'Mark (plant su21-mark-ignored): A tool whose files are there and whose mark is there is installed again, and the mark goes once it is there' {
    $r = Invoke-WtToolRun -Scenario 'ok' -Present -Mark 'starting'
    Assert-WtEqual $r.Installs 1 'Runs of the installer'
    Assert-WtEqual $r.Failed '' 'Tools that failed'
    Assert-Wt (-not (Test-Path -LiteralPath $r.MarkPath)) 'The mark MUST be removed once the tool is shown to be there'
  }
  Test-WtCase 'Mark (plant su30-mark-no-process): The mark is written before the installer starts, and holds its process ID and start time while it runs' {
    $r = Invoke-WtToolRun -Scenario 'program'
    Assert-WtEqual $r.Installs 1 'Runs of the installer'
    Assert-Wt $r.MarkBefore 'The mark MUST be there before the installer starts a program'
    $seen = (Read-WtText -Path (Join-Path $r.Dir 'mark-seen.txt')).Trim()
    $self = (Read-WtText -Path (Join-Path $r.Dir 'self.txt')).Trim()
    Assert-WtEqual $seen $self 'installing-gh as the installer''s program read it, against its own process ID and start time'
    Assert-Wt (-not (Test-Path -LiteralPath $r.MarkPath)) 'The mark MUST be removed once the tool is shown to be there'
  }
  Test-WtCase 'Mark (no plant: su21 bounds it): An installer that fails, and one after which the tool is not found, leave the mark' {
    foreach ($scenario in @('fail', 'absent')) {
      $r = Invoke-WtToolRun -Scenario $scenario
      Assert-WtEqual $r.Failed 'gh' ('Tools that failed (' + $scenario + ')')
      Assert-Wt (Test-Path -LiteralPath $r.MarkPath) ('The mark MUST stay (' + $scenario + ')')
    }
  }
  Test-WtCase 'Mark (plant su23-no-wait): An installer of an earlier run that still runs is waited for, is not ended, and the tool is installed again after it' {
    $old = Start-WtSleeper -Seconds 15
    try {
      $r = Invoke-WtToolRun -Scenario 'ok' -Mark ('{0} {1}' -f $old.Process.Id, $old.Process.StartTime.ToUniversalTime().Ticks)
      Assert-WtEqual $r.Installs 1 'Runs of the installer'
      Assert-Wt ($old.Process.WaitForExit(1000)) 'The installer of the earlier run MUST have ended before the tool is installed again'
      Assert-WtEqual $old.Process.ExitCode 0 'Its exit code, which an end by force would change'
      Assert-Wt (Test-Path -LiteralPath $old.Done) 'It MUST run to its own end'
      Assert-Wt ($r.InstalledAt -ge [long](Read-WtText -Path $old.Done).Trim()) 'The tool MUST be installed again after the earlier installer ended'
    } finally { Stop-WtSleeper $old }
  }
  Test-WtCase 'Mark (plants su40-again-after, su44-waits-for-process): An installer that is waited for and takes the mark away itself has done it: it is not waited for any longer, and the tool is not installed a second time' {
    $old = Start-WtSleeper -Seconds 15 -TakesMark
    try {
      $r = Invoke-WtToolRun -Scenario 'ok' -Present -Mark ('{0} {1}' -f $old.Process.Id, $old.Process.StartTime.ToUniversalTime().Ticks)
      Wait-WtFor -Awaited 'the installer to take its mark away' -Limit 5 -Condition { Test-Path -LiteralPath $old.Done }
      Assert-Wt (-not $old.Process.HasExited) 'It MUST NOT be ended, and its own end MUST NOT be waited for'
      Assert-WtEqual $r.Installs 0 'Runs of the installer'
      Assert-WtEqual $r.Failed '' 'Tools that failed'
    } finally { Stop-WtSleeper $old }
  }
  Test-WtCase 'Mark (plant su41-winget-over-mark): With winget there, a tool that was cut off is installed by its own installer' {
    $r = Invoke-WtToolRun -Scenario 'ok' -Present -Mark 'starting' -Winget
    Assert-WtEqual $r.Installs 1 'Runs of its own installer'
    Assert-WtEqual $r.Failed '' 'Tools that failed'
    Assert-Wt (-not (Test-Path -LiteralPath $r.MarkPath)) 'The mark MUST be removed'
  }
  Test-WtCase 'Mark (plant su22-any-start-time): A process that has the marked ID and another start time is not waited for' {
    $other = Start-WtSleeper -Seconds 90
    try {
      $r = Invoke-WtToolRun -Scenario 'ok' -Mark ('{0} {1}' -f $other.Process.Id, ($other.Process.StartTime.ToUniversalTime().Ticks - 10000000))
      Assert-WtEqual $r.Installs 1 'Runs of the installer'
      Assert-Wt (-not $other.Process.HasExited) 'The other program MUST NOT be ended, and the run MUST NOT wait for it'
    } finally { Stop-WtSleeper $other }
  }
  # What agentspace-tools.ps1 makes of a mark, whose patch run goes on beside the installs: its function alone, from the
  # parse tree, under PowerShell 7, as the patch run starts it.
  function Get-WtMarkState {
    param([AllowNull()][string]$Text, [int]$AgeSeconds = 0, [int]$BootSecondsAgo = 3600)
    $dir = New-WtCase -TestHome $testHome
    $mark = Join-Path $dir 'installing-git'
    if ($Text -ne '') {
      Write-WtText -TestHome $testHome -Path $mark -Text ($Text + "`n")
      [IO.File]::SetLastWriteTimeUtc($mark, [DateTime]::UtcNow.AddSeconds(-$AgeSeconds))
    }
    $driver = Join-Path $dir 'driver.ps1'
    Write-WtText -TestHome $testHome -Path $driver -Text (@(
        '$ErrorActionPreference = ''Stop'''
        (Get-WtFunctionText -Name 'agentspace-tools.ps1' -Function 'Read-AgentspaceMarkText')
        (Get-WtFunctionText -Name 'agentspace-tools.ps1' -Function 'Get-AgentspaceMarkState')
        ('[Console]::Out.WriteLine((Get-AgentspaceMarkState {0} ([DateTime]::UtcNow.AddSeconds(-{1})) 600))' -f (ConvertTo-WtQuoted $mark), $BootSecondsAgo)) -join "`r`n")
    $r = Invoke-WtDriver -Shell $script:WtPwsh -Path $driver
    Assert-WtEqual $r.ExitCode 0 ('Exit code of the driver: {0}' -f $r.Stderr)
    return $r.Stdout.Trim()
  }
  Test-WtCase 'Tools (plants su33-tools-any-mark, su35-tools-no-boot, su36-tools-id-alone): The patch run leaves a tool alone while its installer runs, or its fetch does, and no longer than that' {
    $live = Start-WtSleeper -Seconds 90
    try {
      $now = '{0} {1}' -f $live.Process.Id, $live.Process.StartTime.ToUniversalTime().Ticks
      $other = '{0} {1}' -f $live.Process.Id, ($live.Process.StartTime.ToUniversalTime().Ticks - 10000000)
      Assert-WtEqual (Get-WtMarkState -Text '') 'none' 'No mark'
      Assert-WtEqual (Get-WtMarkState -Text $now) 'held' 'An installer that runs'
      Assert-WtEqual (Get-WtMarkState -Text $now -AgeSeconds 1200) 'held' 'An installer that has run for 20 minutes'
      Assert-WtEqual (Get-WtMarkState -Text 'starting') 'held' 'A fetch that began a moment ago'
      Assert-WtEqual (Get-WtMarkState -Text $other) 'left' 'An ID that another program has now'
      Assert-WtEqual (Get-WtMarkState -Text 'starting' -AgeSeconds 900) 'left' 'A fetch of 15 minutes ago'
      Assert-WtEqual (Get-WtMarkState -Text $now -AgeSeconds 120 -BootSecondsAgo 60) 'held' 'An installer that runs, with a clock that was set since'
      Assert-WtEqual (Get-WtMarkState -Text 'starting' -AgeSeconds 120 -BootSecondsAgo 60) 'left' 'A fetch of the last boot'
    } finally { Stop-WtSleeper $live }
    Assert-WtEqual (Get-WtMarkState -Text $now) 'left' 'An installer that has ended'
  }
  Test-WtCase 'Tools (plants su39-clears-any-mark, su45-takes-any-mark): The patch run takes a left mark over in its own name, no other one, and takes away no mark but its own' {
    $dir = New-WtCase -TestHome $testHome
    $mark = Join-Path $dir 'installing-git'
    Write-WtText -TestHome $testHome -Path $mark -Text "1 1`n"
    $driver = Join-Path $dir 'driver.ps1'
    Write-WtText -TestHome $testHome -Path $driver -Text (@(
        '$ErrorActionPreference = ''Stop'''
        '$bootUtc = [DateTime]::UtcNow.AddSeconds(-3600)'
        (Get-WtStatement -Name 'agentspace-tools.ps1' -Start '$ownMark = ')
        (Get-WtFunctionText -Name 'agentspace-tools.ps1' -Function 'Read-AgentspaceMarkText')
        (Get-WtFunctionText -Name 'agentspace-tools.ps1' -Function 'Get-AgentspaceMarkState')
        (Get-WtFunctionText -Name 'agentspace-tools.ps1' -Function 'Set-AgentspaceOwnMark')
        (Get-WtFunctionText -Name 'agentspace-tools.ps1' -Function 'Clear-AgentspaceOwnMark')
        ('$mark = ' + (ConvertTo-WtQuoted $mark))
        'function Say { [Console]::Out.WriteLine((Get-AgentspaceMarkState $mark ([DateTime]::UtcNow.AddSeconds(-3600)) 600)) }'
        'Say; Set-AgentspaceOwnMark $mark; Say'
        '[IO.File]::WriteAllText($mark, "2 2`n"); Clear-AgentspaceOwnMark $mark; Say'
        'Set-AgentspaceOwnMark $mark; Clear-AgentspaceOwnMark $mark; Say'
        '[IO.File]::WriteAllText($mark, "starting`n")'
        'try { Set-AgentspaceOwnMark $mark; [Console]::Out.WriteLine(''taken'') } catch { [Console]::Out.WriteLine(''refused'') }'
        '[Console]::Out.WriteLine([IO.File]::ReadAllText($mark).Trim())') -join "`r`n")
    $r = Invoke-WtDriver -Shell $script:WtPwsh -Path $driver
    Assert-WtEqual $r.ExitCode 0 ('Exit code of the driver: {0}' -f $r.Stderr)
    Assert-WtEqual (@(Get-WtLines -Text $r.Stdout) -join ',') 'left,held,left,none,refused,starting' 'The mark as it was left, taken over, replaced by another''s, taken away, and that of a fetch that has begun'
  }
  Test-WtCase 'Tools (plant su34-tools-one-mark): The patch run looks at the mark of each of the four tools before it, and installs again Node, gh and Git when it was left' {
    $code = (Get-WtAst 'agentspace-tools.ps1').Extent.Text -replace "`r`n", "`n"
    $names = @([regex]::Matches($code, '(?m)^    \$mark = Read-AgentspaceMark ''([a-z]+)'' ''[^'']+''\n    if \(\$mark -eq ''held''\) \{\n        # Said there\.\n    \} elseif ') | ForEach-Object { $_.Groups[1].Value })
    Assert-WtEqual ($names -join ',') 'node,uv,gh,git' 'The tools whose mark is looked at first'
    Assert-WtEqual ([regex]::Matches($code, '\(\$mark -eq ''left'' -or \$null -eq \$installed -or \$installed -lt \$newest\)').Count) 3 'The tools that are installed again when their mark was left'
    foreach ($name in @('node', 'gh', 'git')) { foreach ($verb in @('Set', 'Clear')) { Assert-WtEqual ([regex]::Matches($code, [regex]::Escape("if (`$mark -eq 'left') { $verb-AgentspaceOwnMark (Join-Path `$markFolder 'installing-$name') }")).Count) 1 ('{0}-AgentspaceOwnMark for {1}' -f $verb, $name) } }
    Assert-WtEqual ([regex]::Matches($code, '(?m)^        \} else \{\n            if \(\$mark -eq ''left''\) \{ Set-AgentspaceOwnMark [^\n]*\n            \$(index|release) = ').Count) 3 'The marks that are taken over before anything is asked for'
    Assert-WtEqual ([regex]::Matches($code, 'if \(\$wingetWorks -and \$mark -ne ''left''\) \{').Count) 3 'The tools whose left-over mark keeps winget out, which installs nothing over what is there'
  }
  Test-WtCase 'Mark (no plant: the function''s own refusal is test-agentspace-files.ps1''s): A release with no such file fails that tool alone, and the next tool is installed' {
    $r = Invoke-WtToolRun -Scenario 'fetch'
    Assert-WtEqual $r.Failed 'PowerShell 7' 'Tools that failed'
    Assert-WtEqual $r.Installs 1 'Runs of the next tool''s installer'
    Assert-Wt (-not (Test-Path -LiteralPath $r.MarkPath)) 'The next tool''s mark MUST be removed'
  }
  Test-WtCase 'Mark (no plant: read from the parse tree): Both scripts name the marks in setup.ps1''s state folder, and the six -Tool names are the six steps''' {
    $b = Get-WtAst 'bootstrap.ps1'
    Assert-WtEqual (Get-WtAssigned -Name 'bootstrap.ps1' -Variable 'markFolder') '''C:\ProgramData\agentspace\setup''' 'bootstrap.ps1''s $markFolder'
    Assert-WtEqual (Get-WtAssigned -Name 'install.ps1' -Variable 'pwsh7Mark') '''C:\ProgramData\agentspace\setup\installing-powershell-7''' 'install.ps1''s $pwsh7Mark'
    Assert-WtEqual (Get-WtAssigned -Name 'install.ps1' -Variable 'gitMark') '''C:\ProgramData\agentspace\setup\installing-git''' 'install.ps1''s $gitMark'
    . ([scriptblock]::Create((Get-WtStatement -Name 'bootstrap.ps1' -Start '$toolNames = ')))
    Assert-WtEqual ((@($toolNames.Values) | Sort-Object) -join ',') ((@($toolSteps) | Sort-Object) -join ',') 'The names that -Tool takes'
    $titles = @($b.FindAll({ param($c) $c -is [System.Management.Automation.Language.CommandAst] -and $c.GetCommandName() -ceq 'Install-AgentspaceTool' }, $true) | ForEach-Object { $_.CommandElements[1].Value })
    Assert-WtEqual $titles.Count 6 'Tools that the bootstrap installs'
    foreach ($title in $titles) { Assert-Wt ($toolNames.ContainsKey($title)) ('The tool {0} has no -Tool name, so nothing would install it' -f $title) }
  }
  Test-WtCase 'Tool (plant su57-bootstrap-no-tool): With no argument bootstrap.ps1 is one line that names the six tools and exit 1, before it runs any command' {
    $r = Invoke-WtDriver -Shell $winPowerShell -Path (New-WtToolArguments)
    Assert-WtEqual "$($r.ExitCode)|$($r.Stdout.Trim())" '1|' 'bootstrap.ps1 with no argument'
    Assert-WtEqual (@(Get-WtLines -Text $r.Stderr) -join '|') 'bootstrap.ps1: It takes -Tool and one of powershell-7, git, node, uv, claude-code and gh; nothing was done' 'stderr'
    $before = @((Get-WtAst 'bootstrap.ps1').EndBlock.Statements | Where-Object { $_ -isnot [System.Management.Automation.Language.FunctionDefinitionAst] })
    $at = @(0..($before.Count - 1) | Where-Object { $before[$_].Extent.Text.StartsWith('if ($args.Count') })
    Assert-WtEqual $at.Count 1 'Statements that read the arguments'
    for ($i = 0; $i -lt $at[0]; $i++) {
      Assert-WtEqual @($before[$i].FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true)).Count 0 ('Commands run before the arguments are read, in line {0}' -f $before[$i].Extent.StartLineNumber)
    }
  }
  Test-WtCase 'Tool (no plant: the form''s own parse): bootstrap.ps1 takes -Tool and one of the six names, and anything else is one line and exit 1' {
    $driver = New-WtToolArguments
    foreach ($good in @(@('-Tool', 'powershell-7'), @('-Tool', 'git'), @('-Tool', 'node'), @('-Tool', 'uv'), @('-Tool', 'claude-code'), @('-Tool', 'gh'))) {
      $r = Invoke-WtDriver -Shell $winPowerShell -Path $driver -Arguments $good
      Assert-WtEqual "$($r.ExitCode)|$($r.Stdout.Trim())" ("0|went on with [{0}]" -f $good[1]) ('bootstrap.ps1 ' + ($good -join ' '))
    }
    foreach ($bad in @(@('-Tool'), @('-Tool', 'codex'), @('git'), @('-Tool', 'git', 'uv'), @('-Only', 'git'))) {
      $r = Invoke-WtDriver -Shell $winPowerShell -Path $driver -Arguments $bad
      Assert-WtEqual "$($r.ExitCode)|$($r.Stdout.Trim())|$(@(Get-WtLines -Text $r.Stderr).Count)" '1||1' ('bootstrap.ps1 ' + ($bad -join ' '))
    }
  }

  # --- install.ps1's parts (W3) ---------------------------------------------------------------------------------------
  Test-WtCase 'Only (plant su56-install-no-part): With no argument install.ps1 is one line that names the three parts and exit 1, before anything is done' {
    $r = Invoke-WtInstallFlow -Arguments @() -There @('pwsh7', 'git', 'node', 'gh')
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    Assert-WtEqual ($r.Said -join '|') 'err install.ps1: It takes -Only and one of host, cloudwatch and tools; nothing was done' 'What it said and did'
    Assert-WtEqual "$($r.Made)|$($r.Warnings)" "|of an earlier step`n" 'What it wrote'
    # The run above leaves out the account guard and the start under PowerShell 7: the arguments are read right after
    # the first, and before the second, which can install.
    $all = @((Get-WtAst 'install.ps1').EndBlock.Statements | Where-Object { $_ -isnot [System.Management.Automation.Language.FunctionDefinitionAst] } | ForEach-Object { $_.Extent.Text })
    $guard = @(0..($all.Count - 1) | Where-Object { $all[$_].Contains('Test-AgentspaceHostAgent') })
    $started = @(0..($all.Count - 1) | Where-Object { $all[$_].Contains('PSVersion.Major -lt 7') })
    Assert-Wt ($guard.Count -eq 1 -and $started.Count -eq 1) 'The guard and the start under PowerShell 7 MUST be one statement each'
    Assert-Wt ($all[$guard[0] + 1] -ceq '$only = ''''' -and $all[$guard[0] + 2].Contains('$args.Count')) ('What comes right after the guard: {0}' -f $all[$guard[0] + 1])
    Assert-Wt ($started[0] -gt $guard[0] + 2) 'PowerShell 7 MUST NOT be installed before the arguments are read'
  }
  Test-WtCase 'Only (no plant: it is the control): host, cloudwatch and tools, in setup.ps1''s order, do every step once between them, and none empties install-warnings' {
    $parts = @(foreach ($part in @('host', 'cloudwatch', 'tools')) { Invoke-WtInstallFlow -Arguments @('-Only', $part) -There @('pwsh7', 'git', 'node', 'gh') })
    foreach ($r in $parts) {
      Assert-WtEqual $r.ExitCode 0 ('Exit code; {0}' -f $r.Stderr)
      Assert-WtEqual $r.Warnings "of an earlier step`n" 'install-warnings'
    }
    $calls = @($parts | ForEach-Object { $_.Calls })
    foreach ($call in @('Test-AgentspaceCaFile', 'Set-AgentspaceUpdatePolicy', 'register agentspace-patch', 'start agentspace-patch', 'register agentspace-idle', 'register agentspace-boot', 'register agentspace-forwards', 'Install-AgentspaceGhFolder', 'Invoke-AgentspaceGitHelperStep', 'Set-AgentspaceDefaultShell', 'Install-AgentspaceSshdConfig', 'Invoke-AgentspaceCloudWatchStep', 'Update-AgentspaceMachinePath', 'Update-AgentspaceMachinePath in order', 'Update-AgentspacePowerShell7')) {
      Assert-WtEqual @($calls | Where-Object { $_ -ceq $call }).Count 1 ('Calls of ' + $call)
    }
  }
  Test-WtCase 'Only (plant su26-host-cloudwatch): -Only host does all but the CloudWatch agent and what tools does, and leaves install-warnings as it is' {
    $r = Invoke-WtInstallFlow -Arguments @('-Only', 'host') -There @('pwsh7', 'git', 'node', 'gh')
    Assert-WtEqual $r.ExitCode 0 ('Exit code; {0}' -f $r.Stderr)
    foreach ($call in @('Test-AgentspaceCaFile', 'Set-AgentspaceUpdatePolicy', 'start agentspace-patch', 'register agentspace-idle', 'Install-AgentspaceGhFolder', 'Install-AgentspaceSshdConfig', 'Update-AgentspaceMachinePath')) {
      Assert-WtEqual @($r.Calls | Where-Object { $_ -ceq $call }).Count 1 ('Calls of ' + $call)
    }
    foreach ($call in @('Invoke-AgentspaceGitHelperStep', 'Set-AgentspaceDefaultShell', 'Invoke-AgentspaceCloudWatchStep', 'Update-AgentspacePowerShell7')) { Assert-Wt ($r.Calls -cnotcontains $call) ('-Only host MUST NOT call ' + $call) }
    Assert-WtEqual $r.Warnings "of an earlier step`n" 'install-warnings'
    Assert-WtEqual ($r.Path -join ';') (@($r.Own) -join ';') 'The folders asked for on the machine PATH, while the tools'' installers may still run'
  }
  Test-WtCase 'Only (no plant: su26 bounds it): -Only cloudwatch runs step 10 and nothing else' {
    $r = Invoke-WtInstallFlow -Arguments @('-Only', 'cloudwatch')
    Assert-WtEqual $r.ExitCode 0 ('Exit code; {0}' -f $r.Stderr)
    Assert-WtEqual ($r.Calls -join ', ') 'Invoke-AgentspaceCloudWatchStep' 'What it did'
    Assert-WtEqual $r.Made '' 'What it made in agentspace''s folder'
    Assert-WtEqual $r.Warnings "of an earlier step`n" 'install-warnings'
  }
  Test-WtCase 'Only (plants su29-path-no-gh, su42-path-any-order): -Only tools sets the login shell and git''s helper, and puts on the machine PATH the three folders and that of each program that is there, in today''s order' {
    $r = Invoke-WtInstallFlow -Arguments @('-Only', 'tools') -There @('pwsh7', 'node', 'gh')
    Assert-WtEqual $r.ExitCode 0 ('Exit code; {0}' -f $r.Stderr)
    Assert-WtEqual ($r.Calls -join ', ') 'Set-AgentspaceDefaultShell, Invoke-AgentspaceGitHelperStep, Get-AgentspaceAgentProfile, Update-AgentspaceMachinePath in order, Update-AgentspacePowerShell7' 'What it did'
    Assert-WtEqual $r.Made '' 'What it made in agentspace''s folder'
    $want = @($r.Folders['pwsh7']) + @($r.Own) + @($r.Folders['node'], $r.Folders['gh'])
    Assert-WtEqual ($r.Path -join ';') ($want -join ';') 'The folders asked for on the machine PATH'
    $all = Invoke-WtInstallFlow -Arguments @('-Only', 'tools') -There @('pwsh7', 'git', 'node', 'gh')
    Assert-WtEqual ($all.Path -join ';') ((@($all.Folders['pwsh7']) + @($all.Own) + @($all.Folders['git'], $all.Folders['node'], $all.Folders['gh'])) -join ';') 'The folders with all four programs there'
    $none = Invoke-WtInstallFlow -Arguments @('-Only', 'tools')
    Assert-WtEqual $none.Path.Count 3 'Folders with none of the four programs there'
  }
  Test-WtCase 'Only (no plant: it is read from the run): What -Only tools'' update of PowerShell 7 returns is one warning after install.ps1: warning:, nothing when it returns nothing, and exit 0 either way' {
    $notice = 'This host has PowerShell 7.6.10 until its next start, which puts 7.7.1 in its place'
    $r = Invoke-WtInstallFlow -Arguments @('-Only', 'tools') -There @('pwsh7', 'git', 'node', 'gh') -Notice $notice
    Assert-WtEqual $r.ExitCode 0 ('Exit code; {0}' -f $r.Stderr)
    Assert-WtEqual (@($r.Said | Where-Object { $_ -clike 'err *' }) -join '|') ('err install.ps1: warning: ' + $notice) 'The warnings'
    $none = Invoke-WtInstallFlow -Arguments @('-Only', 'tools') -There @('pwsh7', 'git', 'node', 'gh')
    Assert-WtEqual "$($none.ExitCode)|$($none.Errors)" '0|0' 'With nothing to say'
  }
  Test-WtCase 'Only (no plant: it is the control): An argument that is not known is one line and exit 1, before anything is done' {
    foreach ($bad in @(@('-Only'), @('-Only', 'bogus'), @('host'), @('-Only', 'host', 'tools'), @('-Tool', 'git'), @('-Only', ''))) {
      $r = Invoke-WtInstallFlow -Arguments $bad
      Assert-WtEqual $r.ExitCode 1 ('Exit code of ' + ($bad -join ' '))
      Assert-WtEqual $r.Calls.Count 0 ('Calls made by ' + ($bad -join ' '))
      Assert-WtEqual $r.Errors 1 ('Lines said by ' + ($bad -join ' '))
      Assert-WtEqual "$($r.Made)|$($r.Warnings)" "|of an earlier step`n" ('What ' + ($bad -join ' ') + ' wrote')
    }
  }
  Test-WtCase 'Patch start (plant su27-host-no-patch): -Only host starts the patch run as soon as its task is registered, before the other tasks and the SSH step' {
    $r = Invoke-WtInstallFlow -Arguments @('-Only', 'host')
    $at = [Array]::IndexOf([string[]]$r.Calls, 'register agentspace-patch')
    Assert-Wt ($at -ge 0 -and $r.Calls[$at + 1] -ceq 'start agentspace-patch') ('The start MUST come right after the registration: {0}' -f ($r.Calls -join ', '))
    Assert-Wt ($at -lt [Array]::IndexOf([string[]]$r.Calls, 'register agentspace-idle')) 'The patch run MUST NOT wait for the other tasks'
    Assert-Wt ($at -lt [Array]::IndexOf([string[]]$r.Calls, 'Install-AgentspaceSshdConfig')) 'The patch run MUST NOT wait for the SSH step'
  }
  Test-WtCase 'Patch start (no plant: it is said and the rest is done): A start that Task Scheduler refuses ends the run with exit 1, after its other steps' {
    $r = Invoke-WtInstallFlow -Arguments @('-Only', 'host') -Refuse
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    foreach ($call in @('register agentspace-idle', 'Install-AgentspaceGhFolder', 'Install-AgentspaceSshdConfig')) { Assert-Wt ($r.Calls -ccontains $call) ('Still done: ' + $call) }
  }

  # --- The login shell and the PATH (W3) ------------------------------------------------------------------------------
  Test-WtCase 'Shell (plant su28-bash-with-mark): bash.exe with Git''s mark is not Git Bash as the login shell, in install.ps1' {
    $text = (Get-WtFunctionText -Name 'install.ps1' -Function 'Set-AgentspaceDefaultShell') + "`n[void](Set-AgentspaceDefaultShell)`n"
    Assert-WtShellRule -Body $text
  }
  Test-WtCase 'PATH (plant su43-order-moves-others): Set-AgentspacePathOrder puts the folders given in their order, in the places that they have, and moves no other entry' {
    . ([scriptblock]::Create((Get-WtFunctionText -Name 'install.ps1' -Function 'Set-AgentspacePathOrder')))
    $order = @('C:\p7', 'C:\bin', 'C:\git', 'C:\node', 'C:\gh')
    Assert-WtEqual (Set-AgentspacePathOrder 'C:\w;C:\p7;C:\bin;C:\git;C:\node;C:\gh' $order) 'C:\w;C:\p7;C:\bin;C:\git;C:\node;C:\gh' 'In order already'
    Assert-WtEqual (Set-AgentspacePathOrder 'C:\w;C:\bin;C:\p7\;C:\gh\;C:\x;c:\Node;C:\git;C:\y' $order) 'C:\w;C:\p7\;C:\bin;C:\git;C:\x;c:\Node;C:\gh\;C:\y' 'Out of order, with others between, each entry''s own text kept'
    Assert-WtEqual (Set-AgentspacePathOrder 'C:\gh;C:\x;C:\p7' $order) 'C:\p7;C:\x;C:\gh' 'With some missing'
    Assert-WtEqual (Set-AgentspacePathOrder 'C:\gh;C:\p7;C:\gh' $order) 'C:\p7;C:\gh;C:\gh' 'With one there twice'
    Assert-WtEqual (Set-AgentspacePathOrder ('C:\gh;%SystemRoot%\x;') @((Join-Path $env:SystemRoot 'x'), 'C:\gh')) '%SystemRoot%\x;C:\gh;' 'With a variable, and a semicolon at the end'
    Assert-WtEqual (Set-AgentspacePathOrder '' $order) '' 'An empty PATH'
    Assert-WtEqual (Set-AgentspacePathOrder 'C:\w' @()) 'C:\w' 'No folders'
  }
  Test-WtCase 'PATH (no plant: the tools case has the list): Join-AgentspacePath appends what is missing alone, whatever its case, a last backslash or a variable' {
    . ([scriptblock]::Create((Get-WtFunctionText -Name 'install.ps1' -Function 'Join-AgentspacePath')))
    Assert-WtEqual (Join-AgentspacePath 'C:\a;C:\b' @('C:\a', 'C:\b')) 'C:\a;C:\b' 'With all there'
    Assert-WtEqual (Join-AgentspacePath 'c:\A\;C:\b' @('C:\a', 'C:\B\')) 'c:\A\;C:\b' 'With all there in another form'
    Assert-WtEqual (Join-AgentspacePath 'C:\a' @('C:\b', 'C:\c')) 'C:\a;C:\b;C:\c' 'With two missing'
    Assert-WtEqual (Join-AgentspacePath 'C:\a;' @('C:\b')) 'C:\a;C:\b' 'After a last semicolon'
    Assert-WtEqual (Join-AgentspacePath '' @('C:\b', 'C:\b')) 'C:\b' 'On an empty PATH, one folder given twice'
    Assert-WtEqual (Join-AgentspacePath '%SystemRoot%\x' @((Join-Path $env:SystemRoot 'x'))) '%SystemRoot%\x' 'An entry with a variable'
  }

  # --- The account guard, under both PowerShells ----------------------------------------------------------------------
  # A copy cut right after the guard, since setup.ps1 beside the real scripts would install. PowerShell 7 is run too,
  # so that a process under the refusal watch runs setup.ps1's own text.
  $me = ([System.Security.Principal.WindowsIdentity]::GetCurrent().Name -split '\\')[-1]
  foreach ($row in @(@('Windows PowerShell 5.1', $winPowerShell), @('PowerShell 7', $script:WtPwsh))) {
    $label = $row[0]
    $shell = $row[1]
    $caseName = "Guard (no plant: test-agentspace-guard.ps1 holds the guard): Without its seam, as this user, setup.ps1 exits 1 with its message under $label"
    if ($me -ieq 'agent') { if ([string]::IsNullOrEmpty($Only) -or $caseName -match $Only) { Write-ConformanceResult -Name $caseName -Status SKIPPED -Reason 'This user is agent, whom the guard lets through' }; continue }
    Test-WtCase $caseName {
      Assert-WtScriptExists -Path $setupPath
      $copy = New-WtGuardOnlyCopy -TestHome $testHome -Path $setupPath
      $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{ AGENTSPACE_SETUP_STATE = $null }
      $r = Start-ConformanceProcess -FilePath $shell -Arguments @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $copy) -ChildEnvironment $childEnv -TimeoutSeconds 60 -WorkingDirectory $testHome.UserProfile
      Assert-WtEqual $r.ExitCode 1 'Exit code'
      Assert-WtEqual $r.Stdout.Trim() '' 'stdout'
      Assert-WtEqual $r.Stderr.Trim() 'setup: without its test seam it runs only as agent; nothing was done' 'stderr'
    }
  }

  Test-WtCase 'Seam: Nothing was written outside the throwaway home' { Assert-WtRealMarkUnchanged -Before $realBefore }
} finally {
  foreach ($c in $script:WtCases) { try { Stop-WtSetupCase -Case $c } catch { } }
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
