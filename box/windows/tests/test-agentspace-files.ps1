#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Tests the rules of docs/operator.md, "The host agent's files", "The host agent's tasks", "The board's
# wrapper" and "What a Windows host is" that no seam of "The tests' seams" reaches (E0.12-T03-S07,
# #0260; D96, D101; pins P9, P15, P16, P18), written from operator.md and not from the scripts.
# - The file set, and no first-boot file.
# - Windows PowerShell 5.1: bootstrap.ps1, localswim.ps1 and install.ps1 (whose first step runs under
#   it, so the whole file is parsed by it) MUST parse under it and carry no #Requires for PowerShell 7.
#   The scripts are parsed, never run, under Windows PowerShell 5.1.
# - idle.conf's one setting (D156 T8); agentspace-touch's shim, as localswim's; localswim's line endings and its launch of PowerShell 7 by full path.
# - localswim.ps1's first refusal, run under PowerShell 7 and under Windows PowerShell 5.1. Its other
#   four steps need the CLI at its fixed path under C:\ProgramData, and no seam moves it, so they are
#   not tested here (reported to the architect as a missing seam).
# - The idle task's two triggers (E1.15-T02-S01, #0553; D206 W1, W1a), by the function that makes them, taken from
#   install.ps1's parse tree alone and run under PowerShell 7: it makes them in memory and registers nothing. By
#   text: every install registers the task with them, right after it stamps the proof file.
# - Text checks of what only a host shows: the three tasks' full-path PowerShell 7 command, folder,
#   account, limits and instances rule; Windows Update's policy values; DefaultShell's rule. A text check
#   shows that the rule is written, never that it works, and the live check (E0.12-T05-S02) shows it work.
# - PowerShell 7's pinned release (E0.12-T05-S03, #0273; D103; operator.md, "Which PowerShell 7 a host
#   gets"), which no seam reaches: install.ps1's step 1 is skipped under its seam, and bootstrap.ps1 has
#   none. From each script's parse tree: the three constants, assigned once each and the same in both
#   scripts; Install-AgentspacePowerShell7 and the two helpers it calls, text for text the same in both;
#   and each script's one call of it, with its constants, msiexec by full path, under the check that
#   keeps a PowerShell 7 already in place, and never the newest release or winget. Then the function
#   and its two helpers, taken from the parse tree alone as test-agentspace-guard.ps1's case 6 takes
#   the account test, run in a fresh Windows PowerShell 5.1, where both scripts run it on a host, and
#   never the script itself: against a stand-in release in the case's folder, reached by a file: URL
#   in place of the release's base, with a stand-in msiexec and a stand-in pwsh.exe path, and TMP and
#   TEMP moved into the case's folder. The stand-in MSI cannot have the pinned hash, so the case that
#   installs gives the stand-in's own hash, and the case that refuses gives the script's pinned one.
#   A release with no such asset MUST be refused naming the version and the URL tried. Taking the
#   function from the parse tree is the second exception to conformance.md's rule that a test runs a
#   script only as a subprocess ("box/windows/'s tests"), beside test-agentspace-guard.ps1's case 6.
#
# - The Amazon CloudWatch agent's pinned install, step 10 of install.ps1 (E1.0-T00-S03, #0287; D120, D121;
#   operator.md, "Which CloudWatch agent a host gets"), also no seam reaches: the three constants against
#   operator.md's table row, the config file against operator.md's block, the one call and its catch from the
#   parse tree, and Install-AgentspaceCloudWatchAgent with its helpers, taken from the parse tree alone and run in a
#   fresh Windows PowerShell 5.1 against a stand-in release reached by a file: URL, a stand-in msiexec, a
#   stand-in for the PowerShell that runs the agent's ctl (each a .cmd recording its call in one file) and
#   stand-ins for Get-Service and Set-Service, and never the script. The function takes every program and path as
#   a parameter, so nothing real is reached: no msiexec, no ctl, no service. Every run case passes the service
#   name AgentspaceTestCloudWatch, which no machine has, in place of AmazonCloudWatchAgent (held only by
#   install.ps1's one call), and a case checks that each generated driver defines both service stand-ins
#   ahead of its try. Option A of D121, the third
#   exception to conformance.md's rule that a test runs a script only as a subprocess. A case whose name
#   carries [W-NAME] is meant to fail on that plant, and [control] on none
#   (target\runs\windows\plants\table.md). The bounds of D121's amended ruling: the download's exact call, splatted, with
#   -TimeoutSec 600, and -OperationTimeoutSeconds 60 added only under $PSVersionTable.PSVersion.Major -ge 7, each part
#   asserted exactly from the parse tree ([W-NOTIMEOUT], [W-NOSTALL], [W-STALLALWAYS]), the ctl waited for at most 120
#   seconds and stopped with its children past it (the limit passed as a parameter, so a case runs in seconds), and msiexec's wait with no limit, each shown on a plant. The taskkill
#   that stops it, from install.ps1's parse tree: taskkill.exe by its path in the System folder, called once by
#   & $taskkill /T /F /PID $process.Id, and named by no other code ([W-TASKKILL-BARE], [W-TASKKILL-PID]). The review's
#   rulings (D121, as amended at the review): the ctl's stdout and stderr drained to nothing, shown by a ctl stand-in that
#   writes on both streams when it fails ([W-PASSTHROUGH]); the service waited for at most 30 seconds to read Running
#   after the ctl, by exactly $service.WaitForStatus('Running', [TimeSpan]::FromSeconds($ServiceWaitSeconds)) on the
#   object the Get-Service stand-in returns, whose WaitForStatus each case controls and records in bin\waits.txt, the
#   limit passed as a parameter so a case runs in seconds and the constant 30 asserted from the parse tree ([W-NOWAIT],
#   [W-WAITFOREVER], [W-WAITCATCH], [W-WAITSECS]); and a plant for each rule a [control] case alone had covered.
#   These cases run under Windows PowerShell 5.1, not 7, since 7's Invoke-WebRequest refuses a file: URI: the 7-only
#   -OperationTimeoutSeconds branch is shown by its text alone, and the first Windows host runs it (D120, D121).
# The script's folder is -ScriptDir (default: box/windows beside this folder).
param([string]$ScriptDir = '', [string]$Only = '')

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only

$resolvedDir = Resolve-WtScriptDir $ScriptDir
$testHome = New-WtHome
$winPowerShell = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'

function Read-WtScriptText { param([string]$Name) return Read-WtText -Path (Join-Path $resolvedDir $Name) }

# The script's text without its comment lines, so that a rule stated only in a comment shows as missing.
function Read-WtScriptCode {
  param([string]$Name)
  $lines = (Read-WtScriptText $Name) -split "`n" | Where-Object { -not $_.TrimStart().StartsWith('#') }
  return ($lines -join "`n")
}

# Parses a script with the parser of the PowerShell given and returns its error messages, one a line.
function Get-WtParseErrors {
  param([Parameter(Mandatory)][string]$Shell, [Parameter(Mandatory)][string]$Path)
  # The path goes into the snippet itself, since a -Command run takes no $args.
  $quoted = "'" + $Path.Replace("'", "''") + "'"
  $snippet = '$e = $null; $t = $null; [void][System.Management.Automation.Language.Parser]::ParseFile(' + $quoted + ', [ref]$t, [ref]$e); foreach ($x in $e) { "line " + $x.Extent.StartLineNumber + ": " + $x.Message }; exit 0'
  return Invoke-WtScriptBlock -Shell $Shell -Snippet $snippet
}

# Runs a -Command snippet in a shell, in the throwaway home's environment.
function Invoke-WtScriptBlock {
  param([Parameter(Mandatory)][string]$Shell, [Parameter(Mandatory)][string]$Snippet, [string[]]$Arguments = @())
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{}
  $argList = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-Command', $Snippet) + $Arguments
  return Start-ConformanceProcess -FilePath $Shell -Arguments $argList -ChildEnvironment $childEnv -TimeoutSeconds 120 -WorkingDirectory $testHome.UserProfile
}

# --- PowerShell 7's pinned release: the parse tree's parts ------------------------------------------------
$pinNames = @('PowerShell7Version', 'PowerShell7MsiSha256', 'PowerShell7ReleaseBase')
$pinFunction = 'Install-AgentspacePowerShell7'
$pinHelpers = @('Install-AgentspacePowerShell7', 'Invoke-AgentspaceProgram', 'ConvertTo-AgentspaceArgument')
$pinMsiexec = 'C:\Windows\System32\msiexec.exe'
$pinCallArgs = '$PowerShell7Version $PowerShell7MsiSha256 $PowerShell7ReleaseBase ''C:\Windows\System32\msiexec.exe'' $pwsh7Path'
$pinPresent = 'Test-Path -LiteralPath $pwsh7Path -PathType Leaf'

function Format-WtPinText { param([Parameter(Mandatory)]$Ast) return (($Ast.Extent.Text -replace '\s+', ' ').Trim()) }

function Get-WtScriptAst {
  param([Parameter(Mandatory)][string]$Name)
  $p = Join-Path $resolvedDir $Name
  Assert-WtScriptExists -Path $p
  $tokens = $null
  $parseErrors = $null
  $ast = [System.Management.Automation.Language.Parser]::ParseFile($p, [ref]$tokens, [ref]$parseErrors)
  if (@($parseErrors).Count -gt 0) { throw ('{0} does not parse: {1}' -f $Name, $parseErrors[0].Message) }
  return $ast
}

# The one string a variable is assigned in the whole file, which MUST be a top-level constant.
function Get-WtPinConstant {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Variable)
  $all = @($Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and $n.Left -is [System.Management.Automation.Language.VariableExpressionAst] -and $n.Left.VariablePath.UserPath -ieq $Variable }, $true))
  if ($all.Count -ne 1) { throw ('{0} MUST assign ${1} exactly once, and assigns it {2} times' -f $Name, $Variable, $all.Count) }
  $a = $all[0]
  if (@($Ast.EndBlock.Statements) -notcontains $a) { throw ('{0}: ${1} MUST be assigned at the top level' -f $Name, $Variable) }
  $right = $a.Right
  if (-not ($right -is [System.Management.Automation.Language.CommandExpressionAst] -and $right.Expression -is [System.Management.Automation.Language.StringConstantExpressionAst] -and $right.Expression.StringConstantType -eq 'SingleQuoted')) {
    throw ('{0}: ${1} MUST be assigned one single-quoted string, and is assigned {2}' -f $Name, $Variable, $right.Extent.Text)
  }
  return [string]$right.Expression.Value
}

# The text of the one definition of a function.
function Get-WtFunctionText {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Function)
  $defs = @($Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ieq $Function }, $true))
  if ($defs.Count -ne 1) { throw ('{0} MUST define {1} exactly once, and defines it {2} times' -f $Name, $Function, $defs.Count) }
  return ($defs[0].Extent.Text -replace "`r`n", "`n")
}

# The one call of the install function in a script.
function Get-WtPinCall {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string]$Name)
  $calls = @($Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq $pinFunction }, $true))
  if ($calls.Count -ne 1) { throw ('{0} MUST call {1} exactly once, and calls it {2} times' -f $Name, $pinFunction, $calls.Count) }
  return $calls[0]
}

# The stand-in msiexec: records its arguments in calls.txt beside itself, copies the file after /i to
# msi-seen.bin, makes the file install-to.txt names, and exits 0.
function New-WtMsiexecStandIn {
  param([Parameter(Mandatory)][string]$Folder, [Parameter(Mandatory)][string]$Pwsh7Path)
  $dir = New-WtFolder -TestHome $testHome -Path $Folder
  $cmd = "@echo off`r`n" +
    "setlocal`r`n" +
    ">>`"%~dp0calls.txt`" echo %*`r`n" +
    "copy /y `"%~2`" `"%~dp0msi-seen.bin`" >nul`r`n" +
    "set /p TARGET=<`"%~dp0install-to.txt`"`r`n" +
    "type nul > `"%TARGET%`"`r`n" +
    "exit /b 0`r`n"
  Write-WtText -TestHome $testHome -Path (Join-Path $dir 'msiexec-standin.cmd') -Text $cmd
  Write-WtText -TestHome $testHome -Path (Join-Path $dir 'install-to.txt') -Text ("{0}`r`n" -f $Pwsh7Path)
  return (Join-Path $dir 'msiexec-standin.cmd')
}

# The driver: its parameters, then the three definitions from the script's parse tree alone, then one
# call, printing `installed` on success and the thrown message on stderr with exit 1 otherwise.
function Get-WtPinDriver {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string]$Name)
  $defs = @($pinHelpers | ForEach-Object { Get-WtFunctionText -Ast $Ast -Name $Name -Function $_ })
  return "param([string]`$Version, [string]`$Sha256, [string]`$ReleaseBase, [string]`$MsiexecPath, [string]`$Pwsh7Path)`n" +
    "`$ErrorActionPreference = 'Stop'`n`$ProgressPreference = 'SilentlyContinue'`n" +
    ($defs -join "`n`n") + "`n" +
    "try { Install-AgentspacePowerShell7 `$Version `$Sha256 `$ReleaseBase `$MsiexecPath `$Pwsh7Path } catch { [Console]::Error.WriteLine(`$_.Exception.Message); exit 1 }`n" +
    "[Console]::Out.WriteLine('installed')`nexit 0`n"
}

# One run of the step from a script's parse tree. $Asset is the stand-in MSI's bytes, or $null for a
# release with no such asset; $Sha256 is the hash the run is given. Returns the run and the case's paths.
function Invoke-WtPinStep {
  param([Parameter(Mandatory)][string]$Name, [AllowNull()][byte[]]$Asset, [Parameter(Mandatory)][string]$Sha256)
  $ast = Get-WtScriptAst -Name $Name
  $version = Get-WtPinConstant -Ast $ast -Name $Name -Variable 'PowerShell7Version'
  $dir = New-WtCase -TestHome $testHome
  $c = [pscustomobject]@{
    Version = $version
    MsiName = 'PowerShell-' + $version + '-win-x64.msi'
    Release = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'release')
    Tmp = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'tmp')
    Pwsh7 = Join-Path (New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'pf\PowerShell\7')) 'pwsh.exe'
    StandIn = $null
    Driver = Join-Path $dir 'driver.ps1'
    Url = $null
    Result = $null
  }
  $releaseDir = New-WtFolder -TestHome $testHome -Path (Join-Path $c.Release ('v' + $version))
  if ($null -ne $Asset) { Write-WtBytes -TestHome $testHome -Path (Join-Path $releaseDir $c.MsiName) -Bytes $Asset }
  else {
    # Another release's asset beside it, so the refusal is of this release's name, not of an empty folder.
    $other = New-WtFolder -TestHome $testHome -Path (Join-Path $c.Release 'v0.0.1')
    Write-WtText -TestHome $testHome -Path (Join-Path $other 'PowerShell-0.0.1-win-x64.msi') -Text 'another release'
  }
  $c.StandIn = New-WtMsiexecStandIn -Folder (Join-Path $dir 'msiexec') -Pwsh7Path $c.Pwsh7
  Write-WtText -TestHome $testHome -Path $c.Driver -Text (Get-WtPinDriver -Ast $ast -Name $Name)
  $base = ([Uri]::new($c.Release)).AbsoluteUri.TrimEnd('/')
  $c.Url = $base + '/v' + $version + '/' + $c.MsiName
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{ TMP = $c.Tmp; TEMP = $c.Tmp }
  $argList = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $c.Driver, $version, $Sha256, $base, $c.StandIn, $c.Pwsh7)
  $c.Result = Start-ConformanceProcess -FilePath $winPowerShell -Arguments $argList -ChildEnvironment $childEnv -TimeoutSeconds 120 -WorkingDirectory $testHome.UserProfile
  return $c
}

function Get-WtStandInCalls {
  param([Parameter(Mandatory)]$Case)
  $p = Join-Path (Split-Path -Parent $Case.StandIn) 'calls.txt'
  if (-not (Test-Path -LiteralPath $p)) { return @() }
  return @(Get-WtLines -Text (Read-WtText -Path $p))
}

# What every refusal asserts: exit 1, msiexec never started, no pwsh.exe, and the download removed.
function Assert-WtPinRefused {
  param([Parameter(Mandatory)]$Case)
  $r = $Case.Result
  Assert-Wt (-not $r.TimedOut) 'The run MUST end, and it timed out'
  Assert-WtEqual $r.ExitCode 1 'Exit code of a refusal'
  Assert-Wt ($r.Stdout.Trim() -eq '') ("A refusal MUST NOT report an install. {0}" -f (Format-WtRun $r))
  Assert-WtEqual (@(Get-WtStandInCalls -Case $Case).Count) 0 'msiexec''s starts in a refusal'
  Assert-Wt (-not (Test-Path -LiteralPath $Case.Pwsh7)) 'A refusal MUST install nothing, and pwsh.exe is there'
  Assert-WtEqual ((Get-WtNames -Path $Case.Tmp) -join ',') '' 'The temp folder after a refusal (the download MUST be removed)'
}

# --- The CloudWatch agent's step (D120, D121; operator.md, "Which CloudWatch agent a host gets"): the parse tree's parts ---
# Plant tags: a case whose name carries [W-NAME] is meant to fail on that plant, and [control] marks a case
# that no plant is meant to fail (target\runs\windows\plants\table.md lists both).
$cwNames = @('CloudWatchAgentVersion', 'CloudWatchAgentMsiSha256', 'CloudWatchAgentBase')
$cwFunction = 'Install-AgentspaceCloudWatchAgent'
$cwHelpers = @('Install-AgentspaceCloudWatchAgent', 'Get-AgentspaceCloudWatchState', 'Invoke-AgentspaceProgram', 'Invoke-AgentspaceProgramLimited', 'ConvertTo-AgentspaceArgument', 'Test-AgentspaceSameBytes', 'Copy-AgentspaceFile', 'Write-AgentspaceOut', 'Write-AgentspaceError', 'Write-AgentspaceWarning')
$cwCallArgs = '$CloudWatchAgentVersion $CloudWatchAgentMsiSha256 $CloudWatchAgentBase (Join-Path $PSScriptRoot ''cloudwatch-agent.json'') $cloudWatchRecord $cloudWatchMsiexec $powershell51Path $cloudWatchCtl $cloudWatchVersionFile $cloudWatchService $cloudWatchCtlLimitSeconds $cloudWatchServiceWaitSeconds'
$cwWarningBody = '{ Write-AgentspaceWarning (''install.ps1: warning: the CloudWatch agent was not set up: '' + $_.Exception.Message + ''; memory is not reported, the host is usable, and the next sync tries again'') }'
$cwRuns = @{}
# The service name every run case passes in place of install.ps1's $cloudWatchService (AmazonCloudWatchAgent): a
# name no machine has, so that a driver which ever reached the laptop's service controller would find nothing and
# change nothing. The real name stays in install.ps1, held by its one call, which the (pin) and (call) cases check.
$cwTestService = 'AgentspaceTestCloudWatch'

# The one call of the step's function in install.ps1, and the try that holds it.
function Get-WtCwCall {
  param([Parameter(Mandatory)]$Ast)
  $calls = @($Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq $cwFunction }, $true))
  if ($calls.Count -ne 1) { throw ('install.ps1 MUST call {0} exactly once, and calls it {1} times' -f $cwFunction, $calls.Count) }
  return $calls[0]
}

function Get-WtCwTry {
  param([Parameter(Mandatory)]$Ast)
  $try = (Get-WtCwCall -Ast $Ast).Parent
  while ($null -ne $try -and -not ($try -is [System.Management.Automation.Language.TryStatementAst])) { $try = $try.Parent }
  if ($null -eq $try -or @($try.CatchClauses).Count -ne 1) { throw 'The call MUST sit inside a try with one catch' }
  return $try
}

# The calls of one command in the step's function, each as its extent text with LF line breaks.
function Get-WtCwStepCalls {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string]$Command)
  $def = @($Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ieq $cwFunction }, $true))
  if ($def.Count -ne 1) { throw ('install.ps1 MUST define {0} exactly once, and defines it {1} times' -f $cwFunction, $def.Count) }
  return @($def[0].FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq $Command }, $true) | ForEach-Object { $_.Extent.Text -replace "`r`n", "`n" })
}

# A limit as install.ps1 holds it: the variable assigned once, at the top level, one integer.
function Get-WtCwTopInt {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string]$Variable)
  $all = @($Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and $n.Left -is [System.Management.Automation.Language.VariableExpressionAst] -and $n.Left.VariablePath.UserPath -ieq $Variable }, $true))
  if ($all.Count -ne 1) { throw ('install.ps1 MUST assign ${0} exactly once, and assigns it {1} times' -f $Variable, $all.Count) }
  if (@($Ast.EndBlock.Statements) -notcontains $all[0]) { throw ('${0} MUST be assigned at the top level' -f $Variable) }
  $right = $all[0].Right
  if (-not ($right -is [System.Management.Automation.Language.CommandExpressionAst] -and $right.Expression -is [System.Management.Automation.Language.ConstantExpressionAst] -and $right.Expression.Value -is [int])) {
    throw ('${0} MUST be assigned one integer, and is assigned {1}' -f $Variable, $right.Extent.Text)
  }
  return [int]$right.Expression.Value
}

# The ctl's limit as install.ps1 holds it: $cloudWatchCtlLimitSeconds.
function Get-WtCwCtlLimit { param([Parameter(Mandatory)]$Ast) return (Get-WtCwTopInt -Ast $Ast -Variable 'cloudWatchCtlLimitSeconds') }

# The service's wait as install.ps1 holds it: $cloudWatchServiceWaitSeconds.
function Get-WtCwServiceWait { param([Parameter(Mandatory)]$Ast) return (Get-WtCwTopInt -Ast $Ast -Variable 'cloudWatchServiceWaitSeconds') }

# The step's waits for the service, each as its extent text: every call of a method named WaitForStatus in the function.
function Get-WtCwWaitCalls {
  param([Parameter(Mandatory)]$Ast)
  $def = @($Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ieq $cwFunction }, $true))
  if ($def.Count -ne 1) { throw ('install.ps1 MUST define {0} exactly once, and defines it {1} times' -f $cwFunction, $def.Count) }
  return @($def[0].FindAll({ param($n) $n -is [System.Management.Automation.Language.InvokeMemberExpressionAst] -and $n.Member -is [System.Management.Automation.Language.StringConstantExpressionAst] -and $n.Member.Value -ieq 'WaitForStatus' }, $true) | ForEach-Object { $_.Extent.Text })
}

# The taskkill lines of Invoke-AgentspaceProgramLimited (D121), found from the script's parse tree and tokens and never by
# matching text: the one assignment of $taskkill, the one call of it, the variable $process the call takes its PID from, and
# every token of the script that names taskkill (a comment is no token of code). Returns one line per problem; none means
# both lines are exactly as ruled and taskkill appears nowhere else.
function Get-WtTaskkillProblems {
  param([Parameter(Mandatory)][string]$Text)
  $tokens = $null; $errors = $null
  $parsed = [System.Management.Automation.Language.Parser]::ParseInput($Text, [ref]$tokens, [ref]$errors)
  if (@($errors).Count -gt 0) { return @('The script does not parse') }
  $defs = @($parsed.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ieq 'Invoke-AgentspaceProgramLimited' }, $true))
  if ($defs.Count -ne 1) { return @('The script MUST define Invoke-AgentspaceProgramLimited once, and defines it ' + $defs.Count + ' times') }
  $def = $defs[0]
  $problems = @()
  $isAssign = { param($n, $v) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and $n.Left -is [System.Management.Automation.Language.VariableExpressionAst] -and $n.Left.VariablePath.UserPath -ieq $v }

  # Every token of code that names taskkill, in order: the variable, the file's name, the variable again, and no other.
  $named = @($tokens | Where-Object { $_.Kind -ne [System.Management.Automation.Language.TokenKind]::Comment -and $_.Text -match '(?i)taskkill' } | ForEach-Object { $_.Text })
  if (($named -join ' ') -cne '$taskkill ''taskkill.exe'' $taskkill') { $problems += ('The tokens of code that name taskkill MUST be $taskkill, ''taskkill.exe'' and $taskkill, and are: ' + ($named -join ' ')) }

  # The path, assigned once, in the function, by exactly this line.
  $paths = @($parsed.FindAll({ param($n) & $isAssign $n 'taskkill' }, $true))
  if ($paths.Count -ne 1) { $problems += ('$taskkill MUST be assigned exactly once, and is assigned ' + $paths.Count + ' times') }
  else {
    if ($paths[0].Extent.StartOffset -lt $def.Extent.StartOffset -or $paths[0].Extent.EndOffset -gt $def.Extent.EndOffset) { $problems += '$taskkill MUST be assigned inside Invoke-AgentspaceProgramLimited' }
    $want = '$taskkill = Join-Path ([Environment]::GetFolderPath(''System'')) ''taskkill.exe'''
    if ((Format-WtPinText $paths[0]) -cne $want) { $problems += ('The assignment MUST be ' + $want + ', and is ' + (Format-WtPinText $paths[0])) }
  }

  # The process the PID comes from: $process, assigned once in the function, to the one the helper started.
  $procs = @($def.FindAll({ param($n) & $isAssign $n 'process' }, $true))
  if ($procs.Count -ne 1) { $problems += ('$process MUST be assigned exactly once in the function, and is assigned ' + $procs.Count + ' times') }
  elseif ((Format-WtPinText $procs[0].Right) -cne '[System.Diagnostics.Process]::Start($startInfo)') { $problems += ('$process MUST hold [System.Diagnostics.Process]::Start($startInfo), and holds ' + (Format-WtPinText $procs[0].Right)) }

  # The call, once, in the function: & $taskkill /T /F /PID $process.Id 2>$null | Out-Null, element by element.
  $calls = @($parsed.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.CommandElements[0] -is [System.Management.Automation.Language.VariableExpressionAst] -and $n.CommandElements[0].VariablePath.UserPath -ieq 'taskkill' }, $true))
  if ($calls.Count -ne 1) { $problems += ('$taskkill MUST be invoked exactly once, and is invoked ' + $calls.Count + ' times'); return $problems }
  $call = $calls[0]
  if ($call.Extent.StartOffset -lt $def.Extent.StartOffset -or $call.Extent.EndOffset -gt $def.Extent.EndOffset) { $problems += 'The call MUST be inside Invoke-AgentspaceProgramLimited' }
  if ([string]$call.InvocationOperator -cne 'Ampersand') { $problems += 'The call MUST be made with the & operator' }
  $els = @($call.CommandElements)
  if ($els.Count -ne 5) { $problems += ('The call MUST have the invoked variable and four arguments, and has ' + $els.Count + ' elements'); return $problems }
  $flags = @('/T', '/F', '/PID')
  for ($i = 0; $i -lt 3; $i++) {
    $e = $els[$i + 1]
    if (-not ($e -is [System.Management.Automation.Language.StringConstantExpressionAst] -and [string]$e.StringConstantType -ceq 'BareWord' -and $e.Value -ceq $flags[$i])) { $problems += ('Argument ' + ($i + 1) + ' MUST be the bare word ' + $flags[$i] + ', and is ' + $e.Extent.Text) }
  }
  $pid4 = $els[4]
  if (-not ($pid4 -is [System.Management.Automation.Language.MemberExpressionAst] -and -not $pid4.Static -and $pid4.Expression -is [System.Management.Automation.Language.VariableExpressionAst] -and $pid4.Expression.VariablePath.UserPath -ceq 'process' -and $pid4.Member -is [System.Management.Automation.Language.StringConstantExpressionAst] -and $pid4.Member.Value -ceq 'Id')) {
    $problems += ('The PID MUST be $process.Id, and is ' + $pid4.Extent.Text)
  }
  $reds = @($call.Redirections)
  if ($reds.Count -ne 1 -or -not ($reds[0] -is [System.Management.Automation.Language.FileRedirectionAst]) -or [string]$reds[0].FromStream -cne 'Error' -or $reds[0].Location.Extent.Text -cne '$null') { $problems += 'The call MUST redirect only stderr to $null (2>$null)' }
  $pipe = $call.Parent
  if (-not ($pipe -is [System.Management.Automation.Language.PipelineAst]) -or (Format-WtPinText $pipe) -cne '& $taskkill /T /F /PID $process.Id 2>$null | Out-Null') {
    $problems += ('The call MUST be the pipeline & $taskkill /T /F /PID $process.Id 2>$null | Out-Null, and is ' + (Format-WtPinText $call.Parent))
  }
  return $problems
}

# The MSI download of step 10 as D121's amended ruling has it, found from the parse tree of install.ps1's text and never by
# matching text, in three parts, each returning one line per problem (none means the part is exactly as ruled):
# - base: $download assigned once in Install-AgentspaceCloudWatchAgent, to a hashtable of exactly $cwDownloadBase, and
#   the function's one Invoke-WebRequest, after it, exactly Invoke-WebRequest @download. Under Windows PowerShell 5.1
#   this is the whole download.
# - key: one more write to $download and no other, exactly $download['OperationTimeoutSeconds'] = 60, after the
#   hashtable's assignment and before the call, with no member of $download assigned and no method of it called. Under
#   PowerShell 7 the download carries it.
# - guard: every write of a key to $download is the one statement of an if with one clause and no else, whose condition is
#   exactly $PSVersionTable.PSVersion.Major -ge 7, beside the hashtable's assignment, under no other condition, so a 5.1
#   run never binds a parameter it does not have.
$cwDownloadBase = 'UseBasicParsing = $true; Uri = $msiUrl; OutFile = $msiPath; TimeoutSec = 600'
$cwDownloadKey = '$download[''OperationTimeoutSeconds''] = 60'
$cwDownloadGuard = '$PSVersionTable.PSVersion.Major -ge 7'
function Get-WtCwDownloadProblems {
  param([Parameter(Mandatory)][string]$Text, [Parameter(Mandatory)][ValidateSet('base', 'key', 'guard')][string]$Part)
  $tokens = $null; $errors = $null
  $parsed = [System.Management.Automation.Language.Parser]::ParseInput($Text, [ref]$tokens, [ref]$errors)
  if (@($errors).Count -gt 0) { return @('The script does not parse') }
  $defs = @($parsed.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ieq $cwFunction }, $true))
  if ($defs.Count -ne 1) { return @('The script MUST define ' + $cwFunction + ' once, and defines it ' + $defs.Count + ' times') }
  $def = $defs[0]
  $problems = @()
  $isDownload = { param($e) $e -is [System.Management.Automation.Language.VariableExpressionAst] -and $e.VariablePath.UserPath -ieq 'download' }

  # Every assignment in the function to $download: plain, by an index, or to a member, through any cast.
  $plain = @(); $indexed = @(); $member = @()
  foreach ($a in @($def.FindAll({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] }, $true))) {
    $left = $a.Left
    while ($left -is [System.Management.Automation.Language.AttributedExpressionAst]) { $left = $left.Child }
    if (& $isDownload $left) { $plain += $a }
    elseif ($left -is [System.Management.Automation.Language.IndexExpressionAst] -and (& $isDownload $left.Target)) { $indexed += $a }
    elseif ($left -is [System.Management.Automation.Language.MemberExpressionAst] -and (& $isDownload $left.Expression)) { $member += $a }
  }
  $methods = @($def.FindAll({ param($n) $n -is [System.Management.Automation.Language.InvokeMemberExpressionAst] -and (& $isDownload $n.Expression) }, $true))
  $calls = @($def.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq 'Invoke-WebRequest' }, $true))
  $base = $null
  if ($plain.Count -eq 1) { $base = $plain[0] }

  if ($Part -ceq 'base') {
    if ($plain.Count -ne 1) { $problems += ('$download MUST be assigned once, and is assigned ' + $plain.Count + ' times') }
    elseif (-not ($base.Right -is [System.Management.Automation.Language.CommandExpressionAst] -and $base.Right.Expression -is [System.Management.Automation.Language.HashtableAst])) {
      $problems += ('$download MUST be assigned a hashtable, and is assigned ' + (Format-WtPinText $base.Right))
    } else {
      $pairs = @($base.Right.Expression.KeyValuePairs | ForEach-Object { (Format-WtPinText $_.Item1) + ' = ' + (Format-WtPinText $_.Item2) }) -join '; '
      if ($pairs -cne $cwDownloadBase) { $problems += ('The download''s hashtable MUST be exactly @{ ' + $cwDownloadBase + ' }, and is @{ ' + $pairs + ' }') }
    }
    if ($calls.Count -ne 1) { $problems += ('The step MUST call Invoke-WebRequest once, and calls it ' + $calls.Count + ' times') }
    else {
      if ((Format-WtPinText $calls[0]) -cne 'Invoke-WebRequest @download') { $problems += ('The download''s call MUST be exactly Invoke-WebRequest @download, and is ' + (Format-WtPinText $calls[0])) }
      if ($null -ne $base -and $base.Extent.EndOffset -gt $calls[0].Extent.StartOffset) { $problems += '$download MUST be assigned before the call' }
    }
    return $problems
  }

  if ($Part -ceq 'key') {
    if ($member.Count -gt 0) { $problems += ('No member of $download MAY be assigned, and ' + $member.Count + ' are') }
    if ($methods.Count -gt 0) { $problems += ('No method of $download MAY be called, and ' + $methods.Count + ' are') }
    if ($indexed.Count -ne 1) { $problems += ('A key MUST be written to $download once, by ' + $cwDownloadKey + ', and keys are written ' + $indexed.Count + ' times'); return $problems }
    $k = $indexed[0]
    if ((Format-WtPinText $k) -cne $cwDownloadKey) { $problems += ('The key''s write MUST be exactly ' + $cwDownloadKey + ', and is ' + (Format-WtPinText $k)) }
    if ($null -eq $base -or $k.Extent.StartOffset -lt $base.Extent.EndOffset) { $problems += 'The key MUST be written after the hashtable''s one assignment' }
    if ($calls.Count -ne 1 -or $k.Extent.EndOffset -gt $calls[0].Extent.StartOffset) { $problems += 'The key MUST be written before the one call' }
    return $problems
  }

  # guard
  foreach ($k in @($indexed + $member)) {
    $what = Format-WtPinText $k
    $block = $k.Parent
    $if = $null
    if ($block -is [System.Management.Automation.Language.StatementBlockAst]) { $if = $block.Parent }
    if (-not ($if -is [System.Management.Automation.Language.IfStatementAst]) -or @($block.Statements).Count -ne 1) { $problems += ($what + ' MUST be the one statement of an if'); continue }
    if (@($if.Clauses).Count -ne 1 -or $null -ne $if.ElseClause -or -not [object]::ReferenceEquals($if.Clauses[0].Item2, $block)) { $problems += ($what + ' MUST be under an if with one clause and no else') ; continue }
    if ((Format-WtPinText $if.Clauses[0].Item1) -cne $cwDownloadGuard) { $problems += ($what + '''s condition MUST be exactly ' + $cwDownloadGuard + ', and is ' + (Format-WtPinText $if.Clauses[0].Item1)) }
    if ($null -eq $base -or -not [object]::ReferenceEquals($if.Parent, $base.Parent)) { $problems += ($what + '''s if MUST sit beside the hashtable''s assignment, under no other condition') }
  }
  return $problems
}

# One argument as a Windows command line holds it: quoted when it has white space.
function Format-WtCwArgument {
  param([Parameter(Mandatory)][string]$Text)
  if ($Text -match '\s') { return '"' + $Text + '"' }
  return $Text
}

function Format-WtCwLiteral { param([Parameter(Mandatory)][string]$Text) return "'" + $Text.Replace("'", "''") + "'" }

# The reason a failed step gives, in the one warning line install.ps1 prints.
function Get-WtCwWarning {
  param([Parameter(Mandatory)][string]$Reason)
  return 'install.ps1: warning: the CloudWatch agent was not set up: ' + $Reason + '; memory is not reported, the host is usable, and the next sync tries again'
}

# The driver: the step's function and the helpers it calls, and the try that calls it, all taken from
# install.ps1's parse tree alone, under stand-ins for the service cmdlets; the variables the try names are
# the case's. It ends with exit 0, so a catch that exits shows as another status.
function Get-WtCwDriver {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)]$Case)
  $defs = @($cwHelpers | ForEach-Object { Get-WtFunctionText -Ast $Ast -Name 'install.ps1' -Function $_ })
  $try = ((Get-WtCwTry -Ast $Ast).Extent.Text -replace "`r`n", "`n")
  $vars = @(
    ('$CloudWatchAgentVersion = ' + (Format-WtCwLiteral $Case.Version)),
    ('$CloudWatchAgentMsiSha256 = ' + (Format-WtCwLiteral $Case.HashGiven)),
    ('$CloudWatchAgentBase = ' + (Format-WtCwLiteral $Case.Base)),
    ('$cloudWatchRecord = ' + (Format-WtCwLiteral $Case.Record)),
    ('$cloudWatchMsiexec = ' + (Format-WtCwLiteral $Case.Msiexec)),
    ('$powershell51Path = ' + (Format-WtCwLiteral $Case.CtlRunner)),
    ('$cloudWatchCtl = ' + (Format-WtCwLiteral $Case.Ctl)),
    ('$cloudWatchVersionFile = ' + (Format-WtCwLiteral $Case.VersionFile)),
    ('$cloudWatchService = ' + (Format-WtCwLiteral $Case.Service)),
    ('$cloudWatchCtlLimitSeconds = ' + [int]$Case.CtlLimit),
    ('$cloudWatchServiceWaitSeconds = ' + [int]$Case.ServiceWait)
  )
  $standIns = @'
function Get-Service {
    [CmdletBinding()]
    param([string]$Name)
    $bin = __BIN__
    if ($Name -cne __SERVICE__) { return $null }
    $statusFile = Join-Path $bin 'service-status.txt'
    if (-not (Test-Path -LiteralPath $statusFile)) { return $null }
    $service = [pscustomobject]@{ Name = $Name; Status = [IO.File]::ReadAllText($statusFile).Trim(); StartType = [IO.File]::ReadAllText((Join-Path $bin 'service-start.txt')).Trim() }
    # WaitForStatus as ServiceController's: it records its call in waits.txt, returns at once when the status is the one
    # asked for, makes it so when the case says the service gets there, and otherwise waits out its timeout and throws.
    # With no timeout it waits 25 seconds, longer than any case's limit, as the real one would wait for ever.
    $wait = {
        param($Status, $Timeout)
        $bin = __BIN__
        $limit = 'none'
        if ($null -ne $Timeout) { $limit = [string]([TimeSpan]$Timeout).TotalSeconds }
        [IO.File]::AppendAllText((Join-Path $bin 'waits.txt'), ('WaitForStatus ' + $Status + ' ' + $limit + "`r`n"))
        $statusFile = Join-Path $bin 'service-status.txt'
        if ([IO.File]::ReadAllText($statusFile).Trim() -ceq [string]$Status) { return }
        if (Test-Path -LiteralPath (Join-Path $bin 'service-gets-there.txt')) {
            [IO.File]::WriteAllText($statusFile, ([string]$Status + "`r`n"))
            return
        }
        if ($null -eq $Timeout) { Start-Sleep -Seconds 25 } else { Start-Sleep -Milliseconds ([int]([TimeSpan]$Timeout).TotalMilliseconds) }
        throw 'Time out has expired and the operation has not been completed.'
    }
    $service | Add-Member -MemberType ScriptMethod -Name WaitForStatus -Value $wait
    return $service
}
function Set-Service {
    [CmdletBinding()]
    param([string]$Name, [string]$StartupType)
    $bin = __BIN__
    [IO.File]::AppendAllText((Join-Path $bin 'calls.txt'), ('Set-Service ' + $Name + ' ' + $StartupType + "`r`n"))
    if (Test-Path -LiteralPath (Join-Path $bin 'set-service-fails.txt')) { throw 'Access is denied' }
    [IO.File]::WriteAllText((Join-Path $bin 'service-start.txt'), ($StartupType + "`r`n"))
}
'@
  $standIns = $standIns.Replace('__BIN__', (Format-WtCwLiteral $Case.Bin)).Replace('__SERVICE__', (Format-WtCwLiteral $Case.Service))
  return "`$ErrorActionPreference = 'Stop'`n`$ProgressPreference = 'SilentlyContinue'`n" + ($vars -join "`n") + "`n" + ($defs -join "`n`n") + "`n" + $standIns + "`n" + $try + "`nexit 0`n"
}

# What a generated driver MUST define ahead of its try, found from the driver's own parse tree and never by matching
# text: Get-Service and Set-Service, each once, at the top level, so that the step's calls reach the stand-ins and
# never the laptop's service controller. Returns one line per problem; none means the driver is sound.
function Get-WtCwDriverStandInProblems {
  param([Parameter(Mandatory)][string]$Text)
  $tokens = $null; $errors = $null
  $parsed = [System.Management.Automation.Language.Parser]::ParseInput($Text, [ref]$tokens, [ref]$errors)
  if (@($errors).Count -gt 0) { return @('The driver does not parse') }
  $top = @($parsed.EndBlock.Statements)
  $tries = @($top | Where-Object { $_ -is [System.Management.Automation.Language.TryStatementAst] })
  if ($tries.Count -ne 1) { return @('The driver MUST hold one top-level try, and holds ' + $tries.Count) }
  $problems = @()
  foreach ($name in @('Get-Service', 'Set-Service')) {
    $defs = @($top | Where-Object { $_ -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $_.Name -ieq $name })
    if ($defs.Count -ne 1) { $problems += ('The driver MUST define {0} once at the top level, and defines it {1} times' -f $name, $defs.Count); continue }
    if ($defs[0].Extent.StartOffset -gt $tries[0].Extent.StartOffset) { $problems += ('The driver MUST define {0} ahead of its try' -f $name) }
  }
  return $problems
}

# The text of a driver with one top-level function cut out of it, for a planted driver.
function Remove-WtCwDriverFunction {
  param([Parameter(Mandatory)][string]$Text, [Parameter(Mandatory)][string]$Name)
  $tokens = $null; $errors = $null
  $parsed = [System.Management.Automation.Language.Parser]::ParseInput($Text, [ref]$tokens, [ref]$errors)
  $def = @($parsed.EndBlock.Statements | Where-Object { $_ -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $_.Name -ieq $Name })
  if ($def.Count -ne 1) { throw ('The driver MUST define {0} once to plant without it' -f $Name) }
  return $Text.Remove($def[0].Extent.StartOffset, $def[0].Extent.EndOffset - $def[0].Extent.StartOffset)
}

# The service name a driver assigns to $cloudWatchService at its top level, from its parse tree ($null when none).
function Get-WtCwDriverService {
  param([Parameter(Mandatory)][string]$Text)
  $tokens = $null; $errors = $null
  $parsed = [System.Management.Automation.Language.Parser]::ParseInput($Text, [ref]$tokens, [ref]$errors)
  $all = @($parsed.EndBlock.Statements | Where-Object { $_ -is [System.Management.Automation.Language.AssignmentStatementAst] -and $_.Left -is [System.Management.Automation.Language.VariableExpressionAst] -and $_.Left.VariablePath.UserPath -ieq 'cloudWatchService' })
  if ($all.Count -ne 1) { return $null }
  $right = $all[0].Right
  if ($right -is [System.Management.Automation.Language.CommandExpressionAst] -and $right.Expression -is [System.Management.Automation.Language.StringConstantExpressionAst]) { return [string]$right.Expression.Value }
  return $null
}

# One run of the step, in Windows PowerShell 5.1 where install.ps1's step 10 is also parsed, in a case's folder,
# against a stand-in release reached by a file: URL, a stand-in msiexec and a stand-in for the PowerShell that
# runs the ctl (each a .cmd that records its arguments in bin\calls.txt), and stand-ins for Get-Service and
# Set-Service. Nothing here starts msiexec, the real ctl or touches a service. $State says what the case finds:
#   Installed ($null or a version), Service ($null or @{ Status; Start }), Record ('none', 'same', 'different'),
#   Asset ('stand-in' or 'none'), Hash ('asset' or 'pinned'), MsiExit, CtlExit, MsiInstalls (the version the
#   MSI leaves; the pinned one by default), MsiStart, CtlStarts, SetServiceFails, NoConfig, CtlHangs (the ctl stand-in waits 15 seconds before it applies),
#   CtlLimit (the seconds the step waits for the ctl: install.ps1's own constant unless the case gives one),
#   ServiceWait (the seconds the step waits for the service to read Running: install.ps1's own constant unless the case
#   gives one), CtlLeavesStarting (the ctl leaves the service StartPending, not Running) and ServiceGetsThere (the
#   service reads Running once it is waited for).
# A run is made once however many cases read it.
function Get-WtCwRun {
  param([hashtable]$State = @{})
  $o = @{ Installed = $null; Service = $null; Record = 'none'; Asset = 'stand-in'; Hash = 'asset'; MsiExit = 0; CtlExit = 0; MsiInstalls = $null; MsiStart = 'Automatic'; CtlStarts = $true; SetServiceFails = $false; NoConfig = $false; CtlHangs = $false; CtlLimit = $null; ServiceWait = $null; CtlLeavesStarting = $false; ServiceGetsThere = $false }
  foreach ($k in $State.Keys) { $o[$k] = $State[$k] }
  $key = (($o.Keys | Sort-Object | ForEach-Object { '{0}={1}' -f $_, ($o[$_] | ConvertTo-Json -Compress -Depth 3) }) -join ';')
  if ($cwRuns.ContainsKey($key)) { return $cwRuns[$key] }

  $ast = Get-WtScriptAst -Name 'install.ps1'
  $version = Get-WtPinConstant -Ast $ast -Name 'install.ps1' -Variable 'CloudWatchAgentVersion'
  $pinned = Get-WtPinConstant -Ast $ast -Name 'install.ps1' -Variable 'CloudWatchAgentMsiSha256'
  if ($o.Installed -eq '*') { $o.Installed = $version }
  if ($null -eq $o.CtlLimit) { $o.CtlLimit = Get-WtCwCtlLimit -Ast $ast }
  if ($null -eq $o.ServiceWait) { $o.ServiceWait = Get-WtCwServiceWait -Ast $ast }
  $dir = New-WtCase -TestHome $testHome
  $c = [pscustomobject]@{
    Dir = $dir
    Bin = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'bin')
    Pf = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'pf')
    Tmp = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'tmp')
    Release = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'release')
    Config = Join-Path $dir 'cloudwatch-agent.json'
    Record = Join-Path (New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'programdata')) 'cloudwatch-agent.json'
    Driver = Join-Path $dir 'driver.ps1'
    Version = $version
    Service = $cwTestService
    Ctl = Get-WtPinConstant -Ast $ast -Name 'install.ps1' -Variable 'cloudWatchCtl'
    MsiName = 'amazon-cloudwatch-agent.msi'
    AssetBytes = $script:WtUtf8.GetBytes('agentspace stand-in CloudWatch agent MSI')
    ConfigBytes = $null
    Base = $null
    Url = $null
    HashGiven = $null
    AssetHash = $null
    VersionFile = $null
    Msiexec = $null
    CtlRunner = $null
    CtlLimit = $o.CtlLimit
    ServiceWait = $o.ServiceWait
    Seconds = 0.0
    Result = $null
  }
  $c.VersionFile = Join-Path $c.Pf 'CWAGENT_VERSION'
  $c.Msiexec = Join-Path $c.Bin 'msiexec-standin.cmd'
  $c.CtlRunner = Join-Path $c.Bin 'ctl-runner-standin.cmd'
  $c.AssetHash = (Get-FileHash -InputStream ([IO.MemoryStream]::new($c.AssetBytes)) -Algorithm SHA256).Hash.ToLowerInvariant()
  $c.HashGiven = if ($o.Hash -eq 'asset') { $c.AssetHash } else { $pinned }

  # The release: windows/amd64/<version>/amazon-cloudwatch-agent.msi, or another version's alone.
  if ($o.Asset -eq 'stand-in') {
    $releaseDir = New-WtFolder -TestHome $testHome -Path (Join-Path $c.Release ('windows\amd64\' + $version))
    Write-WtBytes -TestHome $testHome -Path (Join-Path $releaseDir $c.MsiName) -Bytes $c.AssetBytes
  } else {
    $other = New-WtFolder -TestHome $testHome -Path (Join-Path $c.Release 'windows\amd64\0.0.1')
    Write-WtText -TestHome $testHome -Path (Join-Path $other $c.MsiName) -Text 'another version'
  }
  $c.Base = ([Uri]::new($c.Release)).AbsoluteUri.TrimEnd('/')
  $c.Url = $c.Base + '/windows/amd64/' + $version + '/' + $c.MsiName

  # The staged config, as sync stages it beside install.ps1, and the record.
  if (-not $o.NoConfig) {
    $c.ConfigBytes = Read-WtBytes -Path (Join-Path $resolvedDir 'cloudwatch-agent.json')
    Write-WtBytes -TestHome $testHome -Path $c.Config -Bytes $c.ConfigBytes
    if ($o.Record -eq 'same') { Write-WtBytes -TestHome $testHome -Path $c.Record -Bytes $c.ConfigBytes }
    if ($o.Record -eq 'different') { Write-WtText -TestHome $testHome -Path $c.Record -Text "{`n  `"an older config`": true`n}`n" }
  }

  # What the host holds before the run.
  if ($null -ne $o.Installed) { Write-WtText -TestHome $testHome -Path $c.VersionFile -Text ($o.Installed + "`r`n") }
  if ($null -ne $o.Service) {
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'service-status.txt') -Text ($o.Service.Status + "`r`n")
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'service-start.txt') -Text ($o.Service.Start + "`r`n")
  }

  # The stand-ins: msiexec as the MSI's install (the version file, a stopped service of the start type the MSI
  # sets), and the ctl runner as the ctl (the service started).
  $installs = if ($null -ne $o.MsiInstalls) { $o.MsiInstalls } else { $version }
  $msiexecCmd = "@echo off`r`n" +
    "setlocal`r`n" +
    ">>`"%~dp0calls.txt`" echo msiexec %*`r`n" +
    "copy /y `"%~2`" `"%~dp0msi-seen.bin`" >nul`r`n" +
    "set /p CODE=<`"%~dp0msiexec-exit.txt`"`r`n" +
    "if not `"%CODE%`"==`"0`" if not `"%CODE%`"==`"3010`" exit /b %CODE%`r`n" +
    "set /p VFILE=<`"%~dp0version-file.txt`"`r`n" +
    "set /p INSTALLED=<`"%~dp0msi-installs.txt`"`r`n" +
    "set /p STARTTYPE=<`"%~dp0msi-start.txt`"`r`n" +
    ">`"%VFILE%`" echo %INSTALLED%`r`n" +
    ">`"%~dp0service-status.txt`" echo Stopped`r`n" +
    ">`"%~dp0service-start.txt`" echo %STARTTYPE%`r`n" +
    "exit /b %CODE%`r`n"
  $ctlCmd = "@echo off`r`n" +
    "setlocal`r`n" +
    ">>`"%~dp0calls.txt`" echo ctl %*`r`n" +
    "set /p CODE=<`"%~dp0ctl-exit.txt`"`r`n" +
    "if exist `"%~dp0ctl-hangs.txt`" ping -n 16 127.0.0.1 >nul`r`n" +
    ">`"%~dp0ctl-finished.txt`" echo finished`r`n" +
    "if not `"%CODE%`"==`"0`" goto failed`r`n" +
    "if exist `"%~dp0ctl-no-start.txt`" goto done`r`n" +
    "if exist `"%~dp0ctl-leaves-starting.txt`" goto starting`r`n" +
    ">`"%~dp0service-status.txt`" echo Running`r`n" +
    "goto done`r`n" +
    ":starting`r`n" +
    ">`"%~dp0service-status.txt`" echo StartPending`r`n" +
    ":done`r`n" +
    "echo amazon-cloudwatch-agent-ctl: configuration applied`r`n" +
    "exit /b 0`r`n" +
    ":failed`r`n" +
    "echo amazon-cloudwatch-agent-ctl: configuration not applied`r`n" +
    "1>&2 echo amazon-cloudwatch-agent-ctl: error: the configuration could not be applied`r`n" +
    "exit /b %CODE%`r`n"
  Write-WtText -TestHome $testHome -Path $c.Msiexec -Text $msiexecCmd
  Write-WtText -TestHome $testHome -Path $c.CtlRunner -Text $ctlCmd
  Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'version-file.txt') -Text ($c.VersionFile + "`r`n")
  Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'msi-installs.txt') -Text ($installs + "`r`n")
  Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'msi-start.txt') -Text ($o.MsiStart + "`r`n")
  Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'msiexec-exit.txt') -Text ("{0}`r`n" -f $o.MsiExit)
  Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'ctl-exit.txt') -Text ("{0}`r`n" -f $o.CtlExit)
  if ($o.CtlHangs) { Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'ctl-hangs.txt') -Text 'x' }
  if (-not $o.CtlStarts) { Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'ctl-no-start.txt') -Text 'x' }
  if ($o.SetServiceFails) { Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'set-service-fails.txt') -Text 'x' }
  if ($o.CtlLeavesStarting) { Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'ctl-leaves-starting.txt') -Text 'x' }
  if ($o.ServiceGetsThere) { Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'service-gets-there.txt') -Text 'x' }

  Write-WtText -TestHome $testHome -Path $c.Driver -Text (Get-WtCwDriver -Ast $ast -Case $c)
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{ TMP = $c.Tmp; TEMP = $c.Tmp }
  $argList = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $c.Driver)
  $clock = [Diagnostics.Stopwatch]::StartNew()
  $c.Result = Start-ConformanceProcess -FilePath $winPowerShell -Arguments $argList -ChildEnvironment $childEnv -TimeoutSeconds 120 -WorkingDirectory $testHome.UserProfile
  $c.Seconds = $clock.Elapsed.TotalSeconds
  $cwRuns[$key] = $c
  return $c
}

# The calls the stand-ins recorded, in order: msiexec, ctl and Set-Service lines, each trimmed.
function Get-WtCwCalls {
  param([Parameter(Mandatory)]$Run)
  $p = Join-Path $Run.Bin 'calls.txt'
  if (-not (Test-Path -LiteralPath $p)) { return @() }
  return @(Get-WtLines -Text (Read-WtText -Path $p) | ForEach-Object { $_.Trim() })
}

# The waits for the service the Get-Service stand-in recorded, in order, each trimmed.
function Get-WtCwWaits {
  param([Parameter(Mandatory)]$Run)
  $p = Join-Path $Run.Bin 'waits.txt'
  if (-not (Test-Path -LiteralPath $p)) { return @() }
  return @(Get-WtLines -Text (Read-WtText -Path $p) | ForEach-Object { $_.Trim() })
}

# The ctl stand-in's cmd.exe processes still running after a run, found by the stand-in's own path in their command
# line (compared, never printed). They are stopped here, so a failure leaves nothing behind.
function Get-WtCwSurvivors {
  param([Parameter(Mandatory)]$Run)
  $found = @(Get-CimInstance -ClassName Win32_Process -Filter "Name = 'cmd.exe'" | Where-Object { $null -ne $_.CommandLine -and $_.CommandLine.Contains($Run.CtlRunner) })
  foreach ($p in $found) { try { Stop-Process -Id $p.ProcessId -Force -ErrorAction Stop } catch { } }
  return $found.Count
}

# The ctl's call as the step makes it: the PowerShell that runs it, by the arguments Amazon's form gives, the
# config applied from the staging folder.
function Get-WtCwCtlCall {
  param([Parameter(Mandatory)]$Run)
  return 'ctl -NoProfile -NonInteractive -ExecutionPolicy Bypass -File ' + (Format-WtCwArgument $Run.Ctl) + ' -a fetch-config -m ec2 -s -c ' + (Format-WtCwArgument ('file:' + $Run.Config))
}

function Get-WtCwMsiexecCall {
  param([Parameter(Mandatory)]$Run)
  return 'msiexec /i ' + (Format-WtCwArgument (Join-Path $Run.Tmp $Run.MsiName)) + ' /qn /norestart'
}

function Get-WtCwInstalledLine {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$State)
  return 'Installed: CloudWatch agent ' + $Run.Version + ' sends memory and disk to CWAgent every 60 seconds (' + $State + ')'
}

# The run ended, and exited as install.ps1 does: the step never changes the exit status.
function Assert-WtCwEnded {
  param([Parameter(Mandatory)]$Run)
  Assert-Wt (-not $Run.Result.TimedOut) 'The run MUST end, and it timed out'
  Assert-WtEqual $Run.Result.ExitCode 0 ("Exit code of the run. {0}" -f (Format-WtRun $Run.Result))
}

# What a failed step reports: the one warning line on stderr, whatever the reason.
function Assert-WtCwWarning {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$Reason)
  Assert-WtCwEnded -Run $Run
  $lines = @(Get-WtLines -Text $Run.Result.Stderr)
  Assert-WtEqual $lines.Count 1 ("stderr's lines: {0}" -f $Run.Result.Stderr)
  Assert-WtEqual $lines[0] (Get-WtCwWarning -Reason $Reason) 'The warning'
}

function Assert-WtCwNoInstalledLine {
  param([Parameter(Mandatory)]$Run)
  foreach ($l in (Get-WtLines -Text $Run.Result.Stdout)) {
    Assert-Wt (-not $l.StartsWith('Installed:', [StringComparison]::Ordinal)) ("A failed step MUST NOT report an install: {0}" -f $l)
  }
}

# A fenced block of operator.md after a phrase, its lines joined with LF and one LF after the last.
function Get-WtSpecBlock {
  param([Parameter(Mandatory)][string]$After)
  $spec = (Read-WtText -Path (Join-Path $script:WtRepoRoot 'docs\operator.md')) -replace "`r`n", "`n"
  $i = $spec.IndexOf($After, [StringComparison]::Ordinal)
  if ($i -lt 0) { throw ("operator.md has no '{0}'" -f $After) }
  $m = [regex]::Match($spec.Substring($i), '(?s)```json\n(.*?)\n```')
  if (-not $m.Success) { throw ("operator.md has no json block after '{0}'" -f $After) }
  return $m.Groups[1].Value + "`n"
}

# operator.md's table of the pin: the Windows MSI's row as its URL and SHA-256, and the pinned version.
function Get-WtSpecPin {
  $spec = (Read-WtText -Path (Join-Path $script:WtRepoRoot 'docs\operator.md')) -replace "`r`n", "`n"
  $head = '### Which CloudWatch agent a host gets'
  $i = $spec.IndexOf($head, [StringComparison]::Ordinal)
  if ($i -lt 0) { throw ("operator.md has no section '{0}'" -f $head) }
  $rest = $spec.Substring($i + $head.Length)
  $j = $rest.IndexOf("`n### ", [StringComparison]::Ordinal)
  $section = if ($j -ge 0) { $rest.Substring(0, $j) } else { $rest }
  $v = [regex]::Match($section, 'The pinned version is `([^`]+)`')
  if (-not $v.Success) { throw 'The section has no "The pinned version is `<version>`"' }
  $rows = @($section -split "`n" | Where-Object { $_.StartsWith('| Windows amd64 MSI |', [StringComparison]::Ordinal) })
  if ($rows.Count -ne 1) { throw ('The table MUST hold one Windows amd64 MSI row, and holds {0}' -f $rows.Count) }
  $cells = @($rows[0].Trim().Trim('|') -split '\|' | ForEach-Object { $_.Trim().Trim('`') })
  return [pscustomobject]@{ Version = $v.Groups[1].Value; Url = $cells[1]; Sha256 = $cells[3] }
}

try {
  $realBefore = Get-WtRealMark

  # --- The file set -----------------------------------------------------------------------------------------------
  Test-WtCase 'Files [W-LIST]: box/windows holds exactly the files operator.md lists and the tests folder' {
    $want = @('agentspace-boot.ps1', 'agentspace-dcv.ps1', 'agentspace-desktop', 'agentspace-desktop-setup.ps1', 'agentspace-desktop.ps1', 'agentspace-disk.ps1', 'agentspace-forwards.ps1', 'agentspace-gpu.ps1', 'agentspace-idle-check.ps1', 'agentspace-patch-check.ps1', 'agentspace-patch.ps1', 'agentspace-tailscale.ps1', 'agentspace-tools.ps1', 'agentspace-touch', 'agentspace-touch.ps1', 'bootstrap.ps1', 'cloudwatch-agent.json', 'idle.conf', 'install.ps1', 'localswim', 'localswim.ps1', 'sshd_config.agentspace')
    $got = @(Get-ChildItem -LiteralPath $resolvedDir -File -Force -Name | Sort-Object)
    $wantSorted = @($want | Sort-Object)
    Assert-WtEqual ($got -join ',') ($wantSorted -join ',') 'The files of box/windows'
  }
  Test-WtCase 'Files: box/windows holds no first-boot file (pin P15 withdrew it)' {
    $hits = @(Get-ChildItem -LiteralPath $resolvedDir -Recurse -Force -Name | Where-Object { $_ -match '(?i)first[-_ ]?boot|userdata|user-data' })
    Assert-Wt ($hits.Count -eq 0) ("A first-boot file is not part of box/windows: {0}" -f ($hits -join ', '))
  }

  # --- idle.conf -----------------------------------------------------------------------------------------------------
  # Fails on the plant W-CONF (IDLE_MINUTES put back) as well as test-agentspace-idle-check.ps1's repository-conf case.
  Test-WtCase 'Idle.conf [W-CONF]: it sets HORIZON_GRACE_MINUTES=15 and nothing else (D156 T8: IDLE_MINUTES and BUSY_CPU_SECONDS are gone)' {
    $lines = @((Read-WtScriptText 'idle.conf') -split "`n" | ForEach-Object { $_.TrimEnd("`r") } | Where-Object { $_.Trim() -ne '' -and -not $_.TrimStart().StartsWith('#') })
    Assert-WtEqual (($lines | Sort-Object) -join ',') 'HORIZON_GRACE_MINUTES=15' 'idle.conf settings'
  }

  # --- localswim, the Git Bash shim ------------------------------------------------------------------------------------
  Test-WtCase 'Localswim: The shim holds LF line endings alone' {
    $bytes = Read-WtBytes -Path (Join-Path $resolvedDir 'localswim')
    Assert-Wt ($bytes.Length -gt 0) 'localswim MUST NOT be empty'
    Assert-Wt (-not ($bytes -contains [byte]13)) 'localswim MUST hold no CR (bash needs LF alone)'
  }
  Test-WtCase 'Localswim: The shim sets MSYS2_ARG_CONV_EXCL to * so Git Bash converts no argument' {
    $t = Read-WtScriptText 'localswim'
    Assert-Wt ($t -match "(?m)^\s*(export\s+)?MSYS2_ARG_CONV_EXCL=(['""]?)\*\2\s*$") 'The shim MUST set MSYS2_ARG_CONV_EXCL to *'
  }
  Test-WtCase 'Localswim: The shim runs PowerShell 7 by its full path with -NoProfile -NonInteractive -File and the wrapper, never pwsh by name' {
    $t = Read-WtScriptText 'localswim'
    Assert-Wt ($t -match '(?i)C:[\\/]+Program Files[\\/]+PowerShell[\\/]+7[\\/]+pwsh\.exe') 'The shim MUST name C:\Program Files\PowerShell\7\pwsh.exe'
    Assert-Wt ($t -match '-NoProfile\s+-NonInteractive\s+-File\s+C:/ProgramData/agentspace/bin/localswim\.ps1') 'The shim MUST pass -NoProfile -NonInteractive -File C:/ProgramData/agentspace/bin/localswim.ps1'
    Assert-Wt ($t -match '"\$@"') 'The shim MUST pass its own arguments as given ("$@")'
    $bare = @(($t -split "`n") | Where-Object { $_ -match '^\s*(exec\s+)?pwsh(\.exe)?\s' })
    Assert-Wt ($bare.Count -eq 0) 'The shim MUST NOT run pwsh by name'
  }
  Test-WtCase 'Localswim: The shim exits with the status of the wrapper (exec, or exit $?)' {
    $t = Read-WtScriptText 'localswim'
    Assert-Wt ($t -match '(?m)^\s*exec\s+.*localswim\.ps1' -or $t -match '(?m)exit\s+\$\?' -or $t -match '(?m)exit\s+\$rc') 'The shim MUST exit with the wrapper''s status'
  }

  # --- agentspace-touch, the Git Bash shim of the proof of life (D153 F11; D156 T9) -------------------------------------------
  Test-WtCase 'Touch: The shim holds LF line endings alone' {
    $bytes = Read-WtBytes -Path (Join-Path $resolvedDir 'agentspace-touch')
    Assert-Wt ($bytes.Length -gt 0) 'agentspace-touch MUST NOT be empty'
    Assert-Wt (-not ($bytes -contains [byte]13)) 'agentspace-touch MUST hold no CR (bash needs LF alone)'
  }
  Test-WtCase 'Touch: The shim sets MSYS2_ARG_CONV_EXCL to * so Git Bash converts no argument, and passes its arguments as given' {
    $t = Read-WtScriptText 'agentspace-touch'
    Assert-Wt ($t -match "(?m)^\s*(export\s+)?MSYS2_ARG_CONV_EXCL=(['""]?)\*\2\s*$") 'The shim MUST set MSYS2_ARG_CONV_EXCL to *'
    Assert-Wt ($t -match '"\$@"') 'The shim MUST pass its own arguments as given ("$@")'
  }
  Test-WtCase 'Touch: The shim runs PowerShell 7 by its full path with -NoProfile -NonInteractive -File and agentspace-touch.ps1, never pwsh by name, and exits with its status' {
    $t = Read-WtScriptText 'agentspace-touch'
    Assert-Wt ($t -match '(?i)C:[\\/]+Program Files[\\/]+PowerShell[\\/]+7[\\/]+pwsh\.exe') 'The shim MUST name C:\Program Files\PowerShell\7\pwsh.exe'
    Assert-Wt ($t -match '-NoProfile\s+-NonInteractive\s+-File\s+C:/ProgramData/agentspace/bin/agentspace-touch\.ps1') 'The shim MUST pass -NoProfile -NonInteractive -File C:/ProgramData/agentspace/bin/agentspace-touch.ps1'
    $bare = @(($t -split "`n") | Where-Object { $_ -match '^\s*(exec\s+)?pwsh(\.exe)?\s' })
    Assert-Wt ($bare.Count -eq 0) 'The shim MUST NOT run pwsh by name'
    Assert-Wt ($t -match '(?m)^\s*exec\s+.*agentspace-touch\.ps1' -or $t -match '(?m)exit\s+\$\?' -or $t -match '(?m)exit\s+\$rc') 'The shim MUST exit with the program''s status'
  }

  # --- agentspace-desktop, the Git Bash shim of the signed-in desktop (D206 P3) ------------------------------------------------
  Test-WtCase 'Desktop: The shim holds LF line endings alone' {
    $bytes = Read-WtBytes -Path (Join-Path $resolvedDir 'agentspace-desktop')
    Assert-Wt ($bytes.Length -gt 0) 'agentspace-desktop MUST NOT be empty'
    Assert-Wt (-not ($bytes -contains [byte]13)) 'agentspace-desktop MUST hold no CR (bash needs LF alone)'
  }
  Test-WtCase 'Desktop [W-SHIM]: The shim converts no argument, passes on the caller''s own MSYS2_ARG_CONV_EXCL, runs PowerShell 7 by its full path, and exits with its status' {
    $t = Read-WtScriptText 'agentspace-desktop'
    Assert-Wt ($t -match "(?m)^export MSYS2_ARG_CONV_EXCL='\*'\s*$") 'The shim MUST set MSYS2_ARG_CONV_EXCL to *'
    Assert-Wt ($t.IndexOf('AGENTSPACE_DESKTOP_SHIM="set:$MSYS2_ARG_CONV_EXCL"') -gt 0 -and $t.IndexOf('AGENTSPACE_DESKTOP_SHIM="set:$MSYS2_ARG_CONV_EXCL"') -lt $t.IndexOf("export MSYS2_ARG_CONV_EXCL=")) 'The shim MUST note the caller''s own setting before it sets its own'
    Assert-Wt ($t.EndsWith("`nexec 'C:\Program Files\PowerShell\7\pwsh.exe' -NoProfile -NonInteractive -File C:/ProgramData/agentspace/bin/agentspace-desktop.ps1 `"`$@`"`n")) 'The shim MUST run agentspace-desktop.ps1 in its own place, with its arguments as given, and so exit with its status'
  }
  Test-WtCase 'Desktop (text) [W-DESKTOP]: install.ps1 puts the program and its shim in the bin folder, and the setup beside the other scripts' {
    $t = Read-WtScriptCode 'install.ps1'
    foreach ($line in "@('agentspace-desktop.ps1', (Join-Path `$agentspaceDir 'bin'))", "@('agentspace-desktop', (Join-Path `$agentspaceDir 'bin'))", "@('agentspace-desktop-setup.ps1', `$agentspaceDir)") { Assert-Wt $t.Contains($line) ("install.ps1 MUST hold {0}" -f $line) }
  }
  Test-WtCase 'Tailscale (text) [W-TAILSCALE]: install.ps1 puts the script beside the others' {
    Assert-Wt (Read-WtScriptCode 'install.ps1').Contains("@('agentspace-tailscale.ps1', `$agentspaceDir)") 'install.ps1 MUST hold it'
  }

  # --- Windows PowerShell 5.1 -------------------------------------------------------------------------------------------
  Assert-Wt (Test-Path -LiteralPath $winPowerShell -PathType Leaf) 'Windows PowerShell 5.1 is not on this laptop'
  # install.ps1's two cases below fail on the plant W-51 (a PowerShell 7 operator in the CloudWatch step), and so
  # does the dedicated case among the CloudWatch ones; the other two scripts' pass it.
  foreach ($name in @('bootstrap.ps1', 'localswim.ps1', 'install.ps1', 'agentspace-touch.ps1')) {
    $nameCopy = $name
    Test-WtCase "Windows PowerShell 5.1: $nameCopy parses under it with no error" {
      $p = Join-Path $resolvedDir $nameCopy
      Assert-Wt (Test-Path -LiteralPath $p -PathType Leaf) "$nameCopy is missing"
      $r = Get-WtParseErrors -Shell $winPowerShell -Path $p
      Assert-WtEqual $r.ExitCode 0 'Exit code of the parse'
      Assert-Wt ($r.Stdout.Trim() -eq '') ("Windows PowerShell 5.1 parse errors: {0}" -f $r.Stdout.Trim())
    }
    Test-WtCase "Windows PowerShell 5.1: $nameCopy carries no #Requires for PowerShell 6 or 7" {
      $t = Read-WtScriptText $nameCopy
      Assert-Wt ($t -notmatch '(?im)^\s*#requires\s+-version\s+[67]') "$nameCopy MUST run under Windows PowerShell 5.1"
    }
    Test-WtCase "Windows PowerShell 5.1: $nameCopy uses no PowerShell 7 operator or parameter" {
      $t = Read-WtScriptText $nameCopy
      $code = (($t -split "`n") | Where-Object { -not $_.TrimStart().StartsWith('#') }) -join "`n"
      Assert-Wt ($code -notmatch '\?\?') 'The null-coalescing operator is PowerShell 7'
      Assert-Wt ($code -notmatch '-Parallel\b') 'ForEach-Object -Parallel is PowerShell 7'
      Assert-Wt ($code -notmatch '-AsArray\b|-SchemaFile\b|-ErrorAction\s+Break') 'A PowerShell 7 parameter'
    }
  }
  foreach ($name in @('agentspace-boot.ps1', 'agentspace-dcv.ps1', 'agentspace-desktop-setup.ps1', 'agentspace-desktop.ps1', 'agentspace-disk.ps1', 'agentspace-forwards.ps1', 'agentspace-gpu.ps1', 'agentspace-patch.ps1', 'agentspace-patch-check.ps1', 'agentspace-idle-check.ps1', 'agentspace-tailscale.ps1', 'agentspace-tools.ps1', 'agentspace-touch.ps1', 'bootstrap.ps1', 'install.ps1', 'localswim.ps1')) {
    $nameCopy = $name
    Test-WtCase "Parse: $nameCopy parses under PowerShell 7 with no error" {
      $p = Join-Path $resolvedDir $nameCopy
      Assert-Wt (Test-Path -LiteralPath $p -PathType Leaf) "$nameCopy is missing"
      $r = Get-WtParseErrors -Shell $script:WtPwsh -Path $p
      Assert-Wt ($r.Stdout.Trim() -eq '') ("PowerShell 7 parse errors: {0}" -f $r.Stdout.Trim())
    }
  }

  # --- localswim.ps1's first refusal ---------------------------------------------------------------------------------------
  $cliPath = Join-Path ([Environment]::GetFolderPath('CommonApplicationData')) 'agentspace\localswim\localswim.exe'
  foreach ($shellLabel in @('PowerShell 7', 'Windows PowerShell 5.1')) {
    $labelCopy = $shellLabel
    Test-WtCase "Localswim: Under $labelCopy, with the CLI not installed, it refuses with its message and exit 1" {
      if (Test-Path -LiteralPath $cliPath) { throw 'The machine has the localswim CLI installed at its fixed path, so rule 1 cannot be shown here' }
      # A credential file is there, so the refusal shown is the CLI's and not the credentials'.
      Write-WtText -TestHome $testHome -Path (Join-Path $testHome.UserProfile '.config\localswim\bot.env') -Text "LOCALSWIM_URL=http://127.0.0.1:1`nLOCALSWIM_TOKEN=test-only`n"
      $shell = if ($labelCopy -eq 'PowerShell 7') { $script:WtPwsh } else { $winPowerShell }
      $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{}
      $r = Start-ConformanceProcess -FilePath $shell -Arguments @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $resolvedDir 'localswim.ps1'), 'card', 'get', '1') -ChildEnvironment $childEnv -TimeoutSeconds 60 -WorkingDirectory $testHome.UserProfile
      Assert-WtEqual $r.ExitCode 1 'Exit code'
      Assert-Wt ($r.Stderr.Contains('localswim: The CLI is not installed; run agentspace-operator sync for this host on the laptop.')) ("stderr MUST hold the refusal. {0}" -f (Format-WtRun $r))
      Assert-WtEqual $r.Stdout.Trim() '' 'stdout'
    }
  }

  # --- What only a host shows: the rule is written ---------------------------------------------------------------------------
  Test-WtCase 'Tasks (text): Each task names PowerShell 7 by its full path, never pwsh by name' {
    $t = Read-WtScriptCode 'install.ps1'
    Assert-Wt ($t -match '(?i)C:\\Program Files\\PowerShell\\7\\pwsh\.exe') 'install.ps1 MUST name C:\Program Files\PowerShell\7\pwsh.exe'
    Assert-Wt ($t -notmatch "(?i)-Execute\s+['""]?pwsh(\.exe)?['""]?(\s|\))") 'A task action MUST NOT run pwsh by name'
  }
  Test-WtCase 'Tasks (text): The three tasks are in the \agentspace\ folder, as SYSTEM, highest privileges' {
    $t = Read-WtScriptCode 'install.ps1'
    foreach ($n in @('agentspace-boot', 'agentspace-patch', 'agentspace-idle')) { Assert-Wt ($t.Contains($n)) "install.ps1 MUST register the task $n" }
    Assert-Wt ($t -match '(?i)\\agentspace\\') 'The tasks MUST be in Task Scheduler''s folder \agentspace\'
    Assert-Wt ($t -match '(?i)SYSTEM') 'The tasks MUST run as SYSTEM'
    Assert-Wt ($t -match '(?i)Highest') 'The tasks MUST run with the highest privileges'
  }
  Test-WtCase 'Tasks (text): The tasks start no second instance while one runs, with limits of 10, 20 and 4 minutes' {
    $t = Read-WtScriptCode 'install.ps1'
    Assert-Wt ($t -match '(?i)IgnoreNew') 'The tasks MUST NOT start a second instance (MultipleInstances IgnoreNew)'
    Assert-Wt ($t -match '(?i)ExecutionTimeLimit') 'The tasks MUST carry a time limit (ExecutionTimeLimit)'
    # Each task's registration, within 600 characters of its name, holds its limit in minutes.
    foreach ($pair in @(@('agentspace-boot', '10'), @('agentspace-patch', '20'), @('agentspace-idle', '4'))) {
      $i = $t.IndexOf("'" + $pair[0] + "'")
      Assert-Wt ($i -ge 0) ("install.ps1 MUST register the task '{0}'" -f $pair[0])
      $window = $t.Substring($i, [Math]::Min(600, $t.Length - $i))
      Assert-Wt ($window -match ('(?i)\b' + $pair[1] + '\b')) ("The limit of {0} is {1} minutes" -f $pair[0], $pair[1])
    }
  }
  # The idle check on a new host's first boot (E1.15-T02-S01, #0553; D206 W1): a startup trigger registered after
  # the boot does not fire until the next one. New-AgentspaceIdleTriggers, taken from the parse tree alone, makes its
  # triggers in memory and registers nothing, so it runs here for real. That Task Scheduler fires them is live alone.
  Test-WtCase 'Idle task [W-IDLE-NOREG] [W-IDLE-REGONCE] [W-IDLE-REGLATE] [W-IDLE-NOBOOT]: Its triggers are at startup after 5 minutes and at registration after 1, each repeating every 5 minutes with no end' {
    $body = Get-WtFunctionText -Ast (Get-WtScriptAst -Name 'install.ps1') -Name 'install.ps1' -Function 'New-AgentspaceIdleTriggers'
    $snippet = "`$ErrorActionPreference = 'Stop'`n" + $body + "`n" +
      'foreach ($t in (New-AgentspaceIdleTriggers)) { "{0}|{1}|{2}|{3}|{4}|{5}|{6}" -f $t.CimClass.CimClassName, $t.Enabled, $t.Delay, $t.Repetition.Interval, $t.Repetition.Duration, $t.StartBoundary, $t.EndBoundary }; exit 0'
    $r = Invoke-WtScriptBlock -Shell $script:WtPwsh -Snippet $snippet
    Assert-WtEqual $r.ExitCode 0 ("Exit code. {0}" -f (Format-WtRun $r))
    $got = @(($r.Stdout -replace "`r`n", "`n").Trim() -split "`n" | Sort-Object)
    Assert-WtEqual ($got -join ' ; ') 'MSFT_TaskBootTrigger|True|PT5M|PT5M||| ; MSFT_TaskRegistrationTrigger|True|PT1M|PT5M|||' 'The idle task''s triggers'
  }
  Test-WtCase 'Idle task (text) [W-IDLE-UNUSED] [W-IDLE-COND] [W-IDLE-UNDO]: Every install registers it with the triggers New-AgentspaceIdleTriggers makes, and nothing takes it away' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $calls = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq 'Register-ScheduledTask' }, $true) | Where-Object { $_.Extent.Text.Contains("-TaskName 'agentspace-idle'") })
    Assert-WtEqual $calls.Count 1 'Registrations of agentspace-idle'
    Assert-Wt ($calls[0].Extent.Text.Contains(' -Trigger (New-AgentspaceIdleTriggers) ')) ('agentspace-idle MUST be registered with both triggers: {0}' -f $calls[0].Extent.Text)
    # After any sync the next check runs within 5 minutes (D206 W1a), so every run of the install registers it again.
    Assert-Wt ($calls[0].Extent.Text.Contains(' -Force')) 'agentspace-idle MUST be registered with -Force, over the task that is there'
    Assert-Wt ([object]::ReferenceEquals($calls[0].Parent.Parent, $ast.EndBlock)) 'agentspace-idle MUST be registered at the script''s top level, under no condition'
    $undo = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -in 'Unregister-ScheduledTask', 'Disable-ScheduledTask', 'Stop-ScheduledTask', 'Set-ScheduledTask' }, $true) | Where-Object {
      # One that names another task by a literal name does not reach this one; every other form is refused.
      $_.Extent.Text -cnotmatch "-TaskName '(?!agentspace-idle')[^'*?]+'" })
    Assert-WtEqual $undo.Count 0 'Commands that could take the idle task away, stop it or change it'
  }
  Test-WtCase 'Idle task (text) [W-IDLE-NOSTAMP] [W-IDLE-STAMPLATE] [W-IDLE-STAMPFILE] [W-IDLE-EXIT]: The install stamps the proof file just before it registers the task, so the check it starts does not power the host off under the sync' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $top = @($ast.EndBlock.Statements)
    $stamp = @(0..($top.Count - 1) | Where-Object { $top[$_].Extent.Text -ceq '[IO.File]::SetLastWriteTimeUtc($aliveFile, [DateTime]::UtcNow)' })
    $register = @(0..($top.Count - 1) | Where-Object { $top[$_].Extent.Text.Contains("-TaskName 'agentspace-idle'") -and $top[$_].Extent.Text.StartsWith('Register-ScheduledTask') })
    Assert-WtEqual $stamp.Count 1 'Stamps of the proof file at the script''s top level'
    Assert-WtEqual $register.Count 1 'Registrations of agentspace-idle at the script''s top level'
    # The stamp is of the proof file and is reached: its path is set once, and nothing from there ends the script but a step that failed.
    $paths = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and $n.Left.Extent.Text -ceq '$aliveFile' }, $true))
    Assert-WtEqual $paths.Count 1 'Assignments of $aliveFile'
    Assert-WtEqual $paths[0].Extent.Text '$aliveFile = Join-Path $agentspaceDir ''alive''' 'The proof file''s path'
    $from = @(0..($top.Count - 1) | Where-Object { [object]::ReferenceEquals($top[$_], $paths[0]) })
    Assert-WtEqual $from.Count 1 'The proof file''s path, set at the script''s top level'
    $quiet = @($top[$from[0]..$register[0]] | ForEach-Object { $_.FindAll({ param($n) $n -is [System.Management.Automation.Language.ExitStatementAst] -or $n -is [System.Management.Automation.Language.ReturnStatementAst] }, $false) } | Where-Object { $_.Extent.Text -cne 'exit 1' })
    Assert-WtEqual $quiet.Count 0 ('Ways out before the registration that are not a failure: {0}' -f (@($quiet | ForEach-Object { $_.Extent.Text }) -join ', '))
    Assert-Wt ($stamp[0] -lt $register[0] -and ($register[0] - $stamp[0]) -le 3) ('The stamp MUST come just before the registration: statements {0} and {1}' -f $stamp[0], $register[0])
  }
  # --- The task that ends a dead session on the board's ports (E1.15-T02-S05, #0557; D206 W6) ------------------------------
  Test-WtCase 'Forwards (text) (no plant: its settings are read from the parse tree): install.ps1 puts the script beside the others, and registers its task as SYSTEM, at startup and every 5 minutes, with no time limit and no second instance' {
    $t = (Read-WtScriptCode 'install.ps1').Replace("`r", '')
    Assert-Wt $t.Contains("    @('agentspace-disk.ps1', `$agentspaceDir),`n    @('agentspace-forwards.ps1', `$agentspaceDir),`n") 'install.ps1 MUST hold it after agentspace-disk.ps1'
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $registers = @($ast.FindAll({ param($n) $n -is [Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ceq 'Register-ScheduledTask' -and $n.Extent.Text.Contains('''agentspace-forwards''') }, $true))
    Assert-WtEqual $registers.Count 1 'Registrations of the task'
    Assert-WtEqual (Format-WtPinText $registers[0]) 'Register-ScheduledTask -TaskPath $taskPath -TaskName ''agentspace-forwards'' -ErrorAction Stop -Action (New-AgentspaceTaskAction ''agentspace-forwards.ps1'') -Trigger $forwardsTriggers -Principal $principal -Settings (New-AgentspaceTaskSettings 0 @{ Priority = 4 }) -Force' 'The registration'
    # What the shared parts are, each assigned or defined once: SYSTEM, PowerShell 7 by its full path, and IgnoreNew.
    foreach ($text in '$principal = New-ScheduledTaskPrincipal -UserId ''SYSTEM'' -LogonType ServiceAccount -RunLevel Highest', 'return New-ScheduledTaskAction -Execute $pwsh7Path -Argument $argument', 'return New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew -ExecutionTimeLimit (New-TimeSpan -Minutes $LimitMinutes) ', '$forwardsTriggers = @(New-ScheduledTaskTrigger -AtStartup) + @(New-AgentspaceIdleTriggers)') {
      Assert-WtEqual ([regex]::Matches($t, [regex]::Escape($text)).Count) 1 ('Places that hold: ' + $text)
    }
  }
  Test-WtCase 'Forwards (text) (no plant: read from the settings that are made): The task runs at priority 4, an ordinary program''s, with no time limit and no second instance, and it alone is given a priority' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $define = @($ast.FindAll({ param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq 'New-AgentspaceTaskSettings' }, $true))
    Assert-WtEqual $define.Count 1 'Definitions of New-AgentspaceTaskSettings'
    $calls = @($ast.FindAll({ param($n) $n -is [Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ceq 'New-AgentspaceTaskSettings' }, $true) | ForEach-Object { $_.Extent.Text })
    Assert-WtEqual ($calls -join ' | ') 'New-AgentspaceTaskSettings 10 | New-AgentspaceTaskSettings 20 | New-AgentspaceTaskSettings 4 | New-AgentspaceTaskSettings 0 @{ Priority = 4 }' 'The settings of the four tasks'
    # Objects in memory, which register nothing, made by the install's own function.
    . ([scriptblock]::Create($define[0].Extent.Text))
    $made = @($calls | ForEach-Object { $s = & ([scriptblock]::Create($_)); "$($s.Priority) $($s.ExecutionTimeLimit) $($s.MultipleInstances)" })
    Assert-WtEqual ($made -join ' | ') '7 PT10M IgnoreNew | 7 PT20M IgnoreNew | 7 PT4M IgnoreNew | 4 PT0S IgnoreNew' 'What each task gets'
  }
  # The install's own text for the task, run over stand-ins for every Task Scheduler cmdlet, under both PowerShells. The
  # script it finds installed holds `new`. Record is what forwards-started holds first, or nothing for no file, and each of
  # Faults is one install, over what the one before left. One line for each shell: what each install did, and the record.
  $forwardsHash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::ASCII.GetBytes('new'))).ToLowerInvariant()
  $forwardsDriver = {
    param([AllowNull()][string]$Record, [string[]]$Faults)
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $top = @($ast.EndBlock.Statements)
    $copy = @($top | Where-Object { $_ -is [Management.Automation.Language.ForEachStatementAst] -and $_.Condition.Extent.Text -ceq '$installs' })
    $name = @($top | Where-Object { $_.Extent.Text -ceq '$forwardsRecord = Join-Path $agentspaceDir ''forwards-started''' })
    $block = @($top | Where-Object { $_ -is [Management.Automation.Language.TryStatementAst] -and $_.Extent.Text.Contains('$forwardsTriggers') })
    Assert-WtEqual "$($copy.Count) $($name.Count) $($block.Count)" '1 1 1' 'The parts of install.ps1'
    Assert-Wt ($name[0].Extent.StartOffset -lt $copy[0].Extent.StartOffset -and $copy[0].Extent.StartOffset -lt $block[0].Extent.StartOffset) 'The script MUST be in place before its task is started'
    $idle = $ast.Extent.Text.IndexOf('-TaskName ''agentspace-idle'' -Action', [StringComparison]::Ordinal)
    $state = $ast.Extent.Text.IndexOf('$idleState = ', [StringComparison]::Ordinal)
    Assert-Wt ($idle -gt 0 -and $idle -lt $block[0].Extent.StartOffset -and $block[0].Extent.StartOffset -lt $state) 'The task MUST be registered after the idle check''s, and before its line'
    $text = @'
param([string]$Fault)
$ErrorActionPreference = 'Stop'
Import-Module Microsoft.PowerShell.Management, Microsoft.PowerShell.Utility
$PSModuleAutoLoadingPreference = 'None'
$agentspaceDir = Split-Path -Parent $PSCommandPath
$running = ($Fault -ne 'new host')
$reads = 0
$left = 99
$taskPath = '\agentspace\'
$principal = 'system'
function Write-AgentspaceOut([string]$Text) { [Console]::Out.WriteLine($Text) }
function Write-AgentspaceWarning([string]$Text) { [Console]::Out.WriteLine($Text) }
function New-AgentspaceTaskAction([string]$Script) { $Script }
function New-AgentspaceTaskSettings([int]$LimitMinutes, [hashtable]$More) { $LimitMinutes }
function New-ScheduledTaskTrigger { 'trigger' }
function New-AgentspaceIdleTriggers { 'idle trigger 1'; 'idle trigger 2' }
function New-TimeSpan { 5 }
function Out-Null { }
function Start-Sleep { }
function Get-FileHash { throw 'A cmdlet that a Windows PowerShell 5.1 session may lack' }
function Get-StandInRecord { if ([IO.File]::Exists((Join-Path $agentspaceDir 'forwards-started'))) { 'a record' } else { 'no record' } }
function Register-ScheduledTask { [Console]::Out.WriteLine('register'); if ($Fault -eq 'register') { throw "Not`r`n  allowed" } }
function Stop-ScheduledTask { [Console]::Out.WriteLine('stop, ' + (Get-StandInRecord)); if ($Fault -ne 'stop') { $script:running = $false } }
function Get-ScheduledTask {
  if ($script:running -and $script:reads -gt 0) { $script:reads--; return New-Object PSObject -Property @{ State = 'Queued' } }
  if ($script:running) { $script:left--; if ($script:left -lt 0) { $script:running = $false } }
  New-Object PSObject -Property @{ State = $(if ($script:running) { 'Running' } else { 'Ready' }) }
}
function Start-ScheduledTask {
  [Console]::Out.WriteLine('start, one runs: ' + $script:running + ', ' + (Get-StandInRecord))
  if ($Fault -eq 'start') { throw 'Refused' }
  $script:running = ($Fault -ne 'ends')
  if ($Fault -eq 'slow') { $script:reads = 20 }
  if ($Fault -eq 'too slow') { $script:reads = 21 }
  if ($Fault -eq 'dies') { $script:left = 1 }
}
'@
    $text += "`r`n" + $name[0].Extent.Text + "`r`n" + $block[0].Extent.Text + "`r`n[Console]::Out.WriteLine('went on')`r`n"
    $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{}
    foreach ($shell in $winPowerShell, $script:WtPwsh) {
      $dir = New-WtCase -TestHome $testHome
      $driver = Join-Path $dir 'driver.ps1'
      $kept = Join-Path $dir 'forwards-started'
      Write-WtText -TestHome $testHome -Path $driver -Text $text
      Write-WtText -TestHome $testHome -Path (Join-Path $dir 'agentspace-forwards.ps1') -Text 'new'
      if ($Record) { Write-WtText -TestHome $testHome -Path $kept -Text $Record }
      $did = foreach ($fault in $Faults) {
        $r = Start-ConformanceProcess -FilePath $shell -Arguments @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $driver, $fault) -ChildEnvironment $childEnv -TimeoutSeconds 60 -WorkingDirectory $testHome.UserProfile
        "$($r.ExitCode)|" + (@(Get-WtLines -Text $r.Stdout) -join '|') + '|' + $r.Stderr.Trim()
        $holds = if ([IO.File]::Exists($kept)) { [IO.File]::ReadAllText($kept) } else { 'none' }
        if ($holds -ceq "$forwardsHash`n") { 'new' } else { $holds.TrimEnd() }
      }
      $did -join ' '
    }
  }
  $forwardsLine = 'Installed: agentspace-forwards ends a dead session that holds the board''s ports (task Running)'
  $forwardsWarning = { param([string]$Why) "install.ps1: warning: agentspace-forwards was not started: $Why; a dead session may hold the board's ports, the host is usable, and the next sync tries again" }
  $forwardsRestart = "0|register|stop, no record|start, one runs: False, no record|$forwardsLine|went on| new"
  Test-WtCase 'Forwards (run) (plant fw11-stop-always): An install whose script is the one last started leaves the one that runs running' {
    foreach ($got in (& $forwardsDriver "$forwardsHash`n" 'none')) { Assert-WtEqual $got "0|register|start, one runs: True, a record|$forwardsLine|went on| new" 'What the install did' }
  }
  Test-WtCase 'Forwards (run) (no plant: the case above has it): An install with no record, or whose record is of another script, stops the one that runs, waits for its end, starts it and records it' {
    foreach ($record in '', "$('0' * 64)`n", $forwardsHash) { foreach ($got in (& $forwardsDriver $record 'none')) { Assert-WtEqual $got $forwardsRestart 'What the install did' } }
    # Up to 10 seconds are given to a task that is started and does not run yet.
    foreach ($got in (& $forwardsDriver '' 'slow')) { Assert-WtEqual $got $forwardsRestart 'What an install did whose task was slow to run' }
  }
  Test-WtCase 'Forwards (run) (no plant: it is the control): An install on a host where none runs stops nothing, starts it and records it' {
    foreach ($got in (& $forwardsDriver '' 'new host')) { Assert-WtEqual $got "0|register|start, one runs: False, no record|$forwardsLine|went on| new" 'What the install did' }
  }
  Test-WtCase 'Forwards (run) (no plant: which files are compared): The record goes before the script is replaced by another, and stays when the script is the same' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $top = @($ast.EndBlock.Statements)
    $at = @(0..($top.Count - 1) | Where-Object { $top[$_].Extent.Text.StartsWith('$forwardsPair = ') })
    Assert-WtEqual $at.Count 1 'Statements that read the two scripts'
    Assert-Wt ($top[$at[0] + 2].Extent.Text.StartsWith('foreach ($entry in $installs)')) 'The record MUST go just before the copy'
    $text = "`$ErrorActionPreference = 'Stop'`r`n`$agentspaceDir = Join-Path `$PSScriptRoot 'installed'`r`n" + ((-1..1 | ForEach-Object { $top[$at[0] + $_].Extent.Text }) -join "`r`n") + "`r`n[Console]::Out.WriteLine([IO.File]::Exists(`$forwardsRecord))`r`n"
    $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{}
    foreach ($shell in $winPowerShell, $script:WtPwsh) {
      foreach ($pair in @(@('the same', 'a', 'a', 'True'), @('another', 'a', 'b', 'False'), @('one in place of none', '', 'b', 'False'))) {
        $dir = New-WtCase -TestHome $testHome
        $driver = Join-Path $dir 'driver.ps1'
        $installed = Join-Path $dir 'installed'
        [void][IO.Directory]::CreateDirectory($installed)
        Write-WtText -TestHome $testHome -Path $driver -Text $text
        Write-WtText -TestHome $testHome -Path (Join-Path $installed 'forwards-started') -Text 'x'
        if ($pair[1]) { Write-WtText -TestHome $testHome -Path (Join-Path $installed 'agentspace-forwards.ps1') -Text $pair[1] }
        Write-WtText -TestHome $testHome -Path (Join-Path $dir 'agentspace-forwards.ps1') -Text $pair[2]
        $r = Start-ConformanceProcess -FilePath $shell -Arguments @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $driver) -ChildEnvironment $childEnv -TimeoutSeconds 60 -WorkingDirectory $testHome.UserProfile
        Assert-WtEqual "$($r.ExitCode)|$($r.Stdout.Trim())|$($r.Stderr.Trim())" "0|$($pair[3])|" "Whether the record is there after $($pair[0])"
      }
    }
  }
  Test-WtCase 'Forwards (run) (no plant: the record''s order): After an install whose stop, or whose start, failed, the next one stops the one that runs and starts it' {
    foreach ($fault in @(
        @('stop', ('0|register|stop, no record|' + (& $forwardsWarning 'The one that runs did not stop within 30 seconds') + '|went on| none')),
        @('start', ('0|register|stop, no record|start, one runs: False, no record|' + (& $forwardsWarning 'Refused') + '|went on| none')))) {
      foreach ($got in (& $forwardsDriver "$('0' * 64)`n" @($fault[0], 'none'))) { Assert-WtEqual $got "$($fault[1]) $forwardsRestart" 'What the two installs did' }
    }
  }
  Test-WtCase 'Forwards (run) (no plant: it is said and nothing stops): A failure is the one warning line, with nothing on stderr of PowerShell''s own, no record is written, and the install goes on' {
    foreach ($got in (& $forwardsDriver "$('0' * 64)`n" 'register')) { Assert-WtEqual $got ('0|register|' + (& $forwardsWarning 'Not allowed') + "|went on| $('0' * 64)") 'A registration that fails' }
    foreach ($fault in @(@('ends', 'Ready'), @('too slow', 'Queued'))) {
      foreach ($got in (& $forwardsDriver '' $fault[0])) { Assert-WtEqual $got ('0|register|stop, no record|start, one runs: False, no record|' + (& $forwardsWarning "Its task reads $($fault[1]), not Running, 10 seconds after its start") + '|went on| none') 'A task that does not run' }
    }
    foreach ($got in (& $forwardsDriver '' 'dies')) { Assert-WtEqual $got ('0|register|stop, no record|start, one runs: False, no record|' + (& $forwardsWarning 'Its task reads Ready 5 seconds after it ran; its log, forwards.log, may say why') + '|went on| none') 'A task that runs for a moment and ends' }
  }
  Test-WtCase 'Forwards (text) (no plant: neither names the other): The program is no proof of life: the idle check reads nothing of it, and it names no proof file' {
    $idle = Read-WtScriptCode 'agentspace-idle-check.ps1'
    foreach ($never in 'forwards', '8811', '53147', 'OpenSSH/Operational') { Assert-Wt ($idle.IndexOf($never, [StringComparison]::OrdinalIgnoreCase) -lt 0) ("agentspace-idle-check.ps1 MUST NOT name {0}" -f $never) }
    $program = Read-WtScriptCode 'agentspace-forwards.ps1'
    foreach ($never in 'alive', 'last-active', 'agentspace-touch', '.claude') { Assert-Wt ($program.IndexOf($never, [StringComparison]::OrdinalIgnoreCase) -lt 0) ("agentspace-forwards.ps1 MUST NOT name {0}" -f $never) }
  }
  Test-WtCase 'Policy (text): The install sets Windows Update''s NoAutoUpdate and NoAutoRebootWithLoggedOnUsers to 1 under the AU policy key' {
    $t = Read-WtScriptCode 'install.ps1'
    Assert-Wt ($t -match 'SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate\\AU') 'The AU policy key'
    Assert-Wt ($t.Contains('NoAutoUpdate') -and $t.Contains('NoAutoRebootWithLoggedOnUsers')) 'Both policy values'
  }
  Test-WtCase 'Policy (text): The bootstrap sets the same Windows Update policy' {
    $t = Read-WtScriptCode 'bootstrap.ps1'
    Assert-Wt ($t -match 'SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate\\AU') 'The AU policy key'
    Assert-Wt ($t.Contains('NoAutoUpdate') -and $t.Contains('NoAutoRebootWithLoggedOnUsers')) 'Both policy values'
  }
  Test-WtCase 'DefaultShell (text): The install and the bootstrap write DefaultShell under HKLM:\SOFTWARE\OpenSSH, and no DefaultShellCommandOption' {
    foreach ($n in @('install.ps1', 'bootstrap.ps1')) {
      $t = Read-WtScriptCode $n
      Assert-Wt ($t -match '[''"]DefaultShell[''"]' -and $t -match 'SOFTWARE\\OpenSSH') "$n MUST write DefaultShell under HKLM:\SOFTWARE\OpenSSH"
      Assert-Wt ($t -notmatch 'DefaultShellCommandOption') "$n MUST NOT write DefaultShellCommandOption"
      Assert-Wt ($t -match '(?i)C:\\Program Files\\Git\\bin\\bash\.exe') "$n MUST name Git Bash's launcher"
      Assert-Wt ($t -match '(?i)C:\\Windows\\System32\\WindowsPowerShell\\v1\.0\\powershell\.exe') "$n MUST name Windows PowerShell 5.1 as the fallback"
    }
  }
  Test-WtCase 'Tools (text): agentspace-tools.ps1 does not update PowerShell 7' {
    $t = Read-WtScriptCode 'agentspace-tools.ps1'
    Assert-Wt ($t -notmatch '(?i)winget\s+upgrade[^\n]*Microsoft\.PowerShell') 'The tools script MUST NOT winget-upgrade PowerShell 7'
  }
  Test-WtCase 'Patch (text): The patch run searches with the criteria IsInstalled=0 and IsHidden=0 and Type=''Software''' {
    $t = Read-WtScriptCode 'agentspace-patch.ps1'
    Assert-Wt ($t.Contains("IsInstalled=0 and IsHidden=0 and Type='Software'")) 'The search criteria'
    Assert-Wt ($t.Contains('Microsoft.Update.Session')) 'The Windows Update Agent API'
  }
  Test-WtCase 'Patch (text): The patch run restarts with shutdown.exe /r /t 0' {
    $t = Read-WtScriptCode 'agentspace-patch.ps1'
    Assert-Wt ($t -match '(?i)\bshutdown(\.exe)?[''"]?\s+/r\s+/t\s+0') 'shutdown.exe /r /t 0'
  }
  Test-WtCase 'Idle (text): The idle check powers off with shutdown.exe /s /t 0' {
    $t = Read-WtScriptCode 'agentspace-idle-check.ps1'
    Assert-Wt ($t -match '(?i)\bshutdown(\.exe)?[''"]?\s+/s\s+/t\s+0') 'shutdown.exe /s /t 0'
  }

  Test-WtCase 'Touch (text): install.ps1 puts agentspace-touch.ps1 and its shim in the bin folder, makes the proof file, lets BUILTIN\Users write it, and prints its line' {
    $t = Read-WtScriptCode 'install.ps1'
    Assert-Wt ($t -match '@\(''agentspace-touch\.ps1'', \(Join-Path \$agentspaceDir ''bin''\)\)') 'install.ps1 MUST install agentspace-touch.ps1 into the bin folder'
    Assert-Wt ($t -match '@\(''agentspace-touch'', \(Join-Path \$agentspaceDir ''bin''\)\)') 'install.ps1 MUST install the agentspace-touch shim into the bin folder'
    Assert-Wt ($t -match 'Join-Path \$agentspaceDir ''alive''') 'install.ps1 MUST make C:\ProgramData\agentspace\alive'
    Assert-Wt ($t.Contains('S-1-5-32-545')) 'install.ps1 MUST name BUILTIN\Users by its SID'
    Assert-Wt ($t.Contains("'Installed: proof of life, agentspace-touch and the proof file (users may write it), stamped at boot by the boot task'")) 'install.ps1 MUST print its proof-of-life Installed: line'
  }
  Test-WtCase 'Touch (text): agentspace-touch.ps1 names the proof file by its fixed path and prints nothing of its own on stdout' {
    $t = Read-WtScriptCode 'agentspace-touch.ps1'
    Assert-Wt ($t.Contains("'C:\ProgramData\agentspace\alive'")) 'agentspace-touch.ps1 MUST name C:\ProgramData\agentspace\alive'
    Assert-Wt ($t -notmatch '(?m)^\s*Write-Host\b|\bWrite-Output\b|\[Console\]::Out\b') 'agentspace-touch.ps1 MUST NOT write to stdout itself'
  }
  # The architect, 7:51am Eastern, 2026-12-11: a projects folder counted as proof because it cannot be read
  # writes its line to idle.log on every check that counts it. The check's seam writes no log, so its
  # run cases cannot see the write; this reads it from the script (reviewer of #0431). Plant: W-UNREADABLE-LOG.
  Test-WtCase 'Idle (text) [W-UNREADABLE-LOG]: The Proof unreadable line goes to stderr and to idle.log, and the check writes it wherever it counts an unreadable read' {
    $ast = Get-WtScriptAst -Name 'agentspace-idle-check.ps1'
    $defs = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq 'Write-AgentspaceUnreadable' }, $true))
    Assert-WtEqual $defs.Count 1 'Write-AgentspaceUnreadable definitions'
    $inner = @($defs[0].Body.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true))
    Assert-Wt (@($inner | Where-Object { $_.GetCommandName() -eq 'Write-AgentspaceError' }).Count -eq 1) 'Write-AgentspaceUnreadable MUST write its line to stderr'
    $logCalls = @($inner | Where-Object {
        $_.GetCommandName() -eq 'Write-AgentspaceLog' -and $_.CommandElements.Count -ge 3 -and
        $_.CommandElements[1] -is [System.Management.Automation.Language.VariableExpressionAst] -and
        $_.CommandElements[1].VariablePath.UserPath -eq 'logPath' })
    Assert-WtEqual $logCalls.Count 1 'Write-AgentspaceUnreadable''s writes to $logPath'
    $uses = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -eq 'Write-AgentspaceUnreadable' }, $true))
    Assert-Wt ($uses.Count -ge 1) 'The check MUST write the line through Write-AgentspaceUnreadable'
    $t = Read-WtScriptCode 'agentspace-idle-check.ps1'
    Assert-Wt ($t.Contains("`$logPath = 'C:\ProgramData\agentspace\idle.log'")) 'Without its seam the check''s log MUST be C:\ProgramData\agentspace\idle.log'
    Assert-WtEqual ([regex]::Matches($t, "'Proof unreadable: '").Count) 1 'The places that build the Proof unreadable line'
  }

  # --- PowerShell 7's pinned release ------------------------------------------------------------------------------------
  Test-WtCase 'PowerShell 7 (pin): install.ps1 and bootstrap.ps1 each assign the version, the SHA-256 and the release base once, as constants, to the same values' {
    $got = @{}
    foreach ($n in @('install.ps1', 'bootstrap.ps1')) {
      $ast = Get-WtScriptAst -Name $n
      $got[$n] = @($pinNames | ForEach-Object { Get-WtPinConstant -Ast $ast -Name $n -Variable $_ })
    }
    $v = $got['install.ps1']
    Assert-Wt ($v[0] -cmatch '^\d+\.\d+\.\d+$') ('$PowerShell7Version MUST be a release''s version, as 7.6.10: {0}' -f $v[0])
    Assert-Wt ($v[1] -cmatch '^[0-9a-f]{64}$') ('$PowerShell7MsiSha256 MUST be 64 lower-case hex digits, as the release publishes it: {0}' -f $v[1])
    Assert-WtEqual $v[2] 'https://github.com/PowerShell/PowerShell/releases/download' '$PowerShell7ReleaseBase'
    for ($i = 0; $i -lt $pinNames.Count; $i++) {
      Assert-WtEqual $got['bootstrap.ps1'][$i] $v[$i] ('bootstrap.ps1''s ${0}, against install.ps1''s' -f $pinNames[$i])
    }
  }
  Test-WtCase 'PowerShell 7 (pin): Both scripts define Install-AgentspacePowerShell7 and the two helpers it calls once each, text for text the same' {
    $ia = Get-WtScriptAst -Name 'install.ps1'
    $ba = Get-WtScriptAst -Name 'bootstrap.ps1'
    foreach ($f in $pinHelpers) {
      $it = Get-WtFunctionText -Ast $ia -Name 'install.ps1' -Function $f
      $bt = Get-WtFunctionText -Ast $ba -Name 'bootstrap.ps1' -Function $f
      Assert-Wt ($it -ceq $bt) ('{0} MUST be text for text the same in install.ps1 and bootstrap.ps1' -f $f)
    }
  }
  Test-WtCase 'PowerShell 7 (pin): Install-AgentspacePowerShell7 names no URL, msiexec or pwsh.exe of its own, so the run cases reach only their stand-ins' {
    $ft = Get-WtFunctionText -Ast (Get-WtScriptAst -Name 'install.ps1') -Name 'install.ps1' -Function 'Install-AgentspacePowerShell7'
    Assert-Wt (-not ($ft -match '(?i)https?:')) 'Install-AgentspacePowerShell7 MUST take the release base as a parameter and hold no URL of its own'
    Assert-Wt (-not ($ft -match '(?i)msiexec\.exe')) 'Install-AgentspacePowerShell7 MUST take msiexec''s path as a parameter'
    Assert-Wt (-not ($ft -match '(?i)pwsh\.exe')) 'Install-AgentspacePowerShell7 MUST take pwsh.exe''s path as a parameter'
  }
  Test-WtCase 'PowerShell 7 (pin): install.ps1 calls it once, with its constants and msiexec by full path, only when pwsh.exe is missing, and fails by its own message' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $call = Get-WtPinCall -Ast $ast -Name 'install.ps1'
    Assert-WtEqual ((@($call.CommandElements | Select-Object -Skip 1) | ForEach-Object { $_.Extent.Text }) -join ' ') $pinCallArgs 'install.ps1''s call'
    $guard = $call.Parent
    while ($null -ne $guard -and -not ($guard -is [System.Management.Automation.Language.IfStatementAst])) { $guard = $guard.Parent }
    Assert-Wt ($null -ne $guard) 'The call MUST sit inside an if'
    Assert-WtEqual (Format-WtPinText $guard.Clauses[0].Item1) ('-not (' + $pinPresent + ')') 'The condition the call sits under (a PowerShell 7 in place is kept)'
    $try = $call.Parent
    while ($null -ne $try -and -not ($try -is [System.Management.Automation.Language.TryStatementAst])) { $try = $try.Parent }
    Assert-Wt ($null -ne $try -and @($try.CatchClauses).Count -eq 1) 'The call MUST sit inside a try with one catch'
    $catchText = Format-WtPinText $try.CatchClauses[0].Body
    Assert-Wt ($catchText.Contains("Write-AgentspaceError ('install.ps1: PowerShell 7 could not be installed: ' + `$_.Exception.Message)")) ("The catch MUST write install.ps1's message: {0}" -f $catchText)
    Assert-Wt ($catchText -match 'exit 1 \}$') ("The catch MUST end with exit 1: {0}" -f $catchText)
  }
  Test-WtCase 'PowerShell 7 (pin): bootstrap.ps1 calls it once, as PowerShell 7''s own installer with no winget id, with its constants and msiexec by full path' {
    $ast = Get-WtScriptAst -Name 'bootstrap.ps1'
    $call = Get-WtPinCall -Ast $ast -Name 'bootstrap.ps1'
    Assert-WtEqual ((@($call.CommandElements | Select-Object -Skip 1) | ForEach-Object { $_.Extent.Text }) -join ' ') $pinCallArgs 'bootstrap.ps1''s call'
    $block = $call.Parent
    while ($null -ne $block -and -not ($block -is [System.Management.Automation.Language.ScriptBlockExpressionAst])) { $block = $block.Parent }
    Assert-Wt ($null -ne $block -and $block.Parent -is [System.Management.Automation.Language.CommandAst]) 'The call MUST be in a script block given to a command'
    $tool = $block.Parent
    Assert-WtEqual $tool.GetCommandName() 'Install-AgentspaceTool' 'The command the call''s block is given to'
    $e = @($tool.CommandElements)
    Assert-WtEqual $e.Count 5 'Install-AgentspaceTool''s elements'
    Assert-WtEqual $e[1].Extent.Text "'PowerShell 7'" 'The tool''s title'
    Assert-WtEqual (Format-WtPinText $e[2]) ('{ ' + $pinPresent + ' }') 'The tool''s presence check (a PowerShell 7 in place is kept)'
    Assert-WtEqual $e[3].Extent.Text "''" 'PowerShell 7''s winget id (winget installs the newest)'
    Assert-Wt ([object]::ReferenceEquals($e[4], $block)) 'The call MUST be the tool''s own installer'
  }
  Test-WtCase 'PowerShell 7 (pin): Neither script asks for the newest release of PowerShell 7' {
    foreach ($n in @('install.ps1', 'bootstrap.ps1')) {
      $code = Read-WtScriptCode $n
      Assert-Wt ($code -notmatch '(?i)PowerShell/PowerShell/releases/latest') "$n MUST NOT read PowerShell 7's newest release"
      Assert-Wt ($code -notmatch '(?i)[''"]PowerShell/PowerShell[''"]') "$n MUST NOT look PowerShell 7's release up by its repository"
      Assert-Wt ($code -notmatch '(?i)Microsoft\.PowerShell\b') "$n MUST NOT install PowerShell 7 by winget"
    }
  }
  foreach ($name in @('install.ps1', 'bootstrap.ps1')) {
    $nameCopy = $name
    Test-WtCase "PowerShell 7 (run): $nameCopy's step, against a stand-in release holding the pinned version's MSI with the hash it is given, installs it" {
      $bytes = $script:WtUtf8.GetBytes('agentspace stand-in MSI for ' + $nameCopy)
      $hash = (Get-FileHash -InputStream ([IO.MemoryStream]::new($bytes)) -Algorithm SHA256).Hash.ToLowerInvariant()
      $c = Invoke-WtPinStep -Name $nameCopy -Asset $bytes -Sha256 $hash
      $r = $c.Result
      Assert-Wt (-not $r.TimedOut) 'The run MUST end, and it timed out'
      Assert-WtEqual $r.ExitCode 0 ("Exit code of the install. {0}" -f (Format-WtRun $r))
      Assert-WtEqual $r.Stdout.Trim() 'installed' 'stdout'
      Assert-WtEqual $r.Stderr.Trim() '' 'stderr'
      $calls = @(Get-WtStandInCalls -Case $c)
      Assert-WtEqual $calls.Count 1 'msiexec''s starts'
      $words = @($calls[0].Trim() -split '\s+')
      Assert-WtEqual $words.Count 8 ("msiexec's arguments: {0}" -f $calls[0])
      Assert-WtEqual $words[0] '/i' 'msiexec''s first argument'
      Assert-Wt ([string]::Equals($words[1], (Join-Path $c.Tmp $c.MsiName), [StringComparison]::OrdinalIgnoreCase)) 'msiexec MUST be given the download, in the temp folder, under the release''s asset name'
      Assert-WtEqual (($words | Select-Object -Skip 2) -join ' ') '/quiet /norestart ALLUSERS=1 ADD_PATH=1 USE_MU=0 ENABLE_MU=0' 'msiexec''s other arguments'
      Assert-WtBytes (Read-WtBytes -Path (Join-Path (Split-Path -Parent $c.StandIn) 'msi-seen.bin')) $bytes 'The MSI msiexec was given'
      Assert-Wt (Test-Path -LiteralPath $c.Pwsh7 -PathType Leaf) 'pwsh.exe MUST be there after the install'
      Assert-WtEqual ((Get-WtNames -Path $c.Tmp) -join ',') '' 'The temp folder after the install (the download MUST be removed)'
    }
    Test-WtCase "PowerShell 7 (run): $nameCopy's step refuses an MSI whose SHA-256 is not the pinned one, naming the release, and installs nothing" {
      $ast = Get-WtScriptAst -Name $nameCopy
      $pinned = Get-WtPinConstant -Ast $ast -Name $nameCopy -Variable 'PowerShell7MsiSha256'
      $bytes = $script:WtUtf8.GetBytes('agentspace stand-in MSI, not the release''s, for ' + $nameCopy)
      $actual = (Get-FileHash -InputStream ([IO.MemoryStream]::new($bytes)) -Algorithm SHA256).Hash.ToLowerInvariant()
      $c = Invoke-WtPinStep -Name $nameCopy -Asset $bytes -Sha256 $pinned
      Assert-WtPinRefused -Case $c
      $want = '{0} from release v{1} has SHA-256 {2}, not the pinned {3}; it was removed and nothing was installed' -f $c.MsiName, $c.Version, $actual, $pinned
      Assert-WtEqual $c.Result.Stderr.Trim() $want 'stderr'
    }
    Test-WtCase "PowerShell 7 (run): $nameCopy's step refuses a release with no such asset, naming the release and the URL it tried, and installs nothing" {
      $c = Invoke-WtPinStep -Name $nameCopy -Asset $null -Sha256 ('0' * 64)
      Assert-WtPinRefused -Case $c
      $lines = @(Get-WtLines -Text $c.Result.Stderr)
      Assert-WtEqual $lines.Count 1 ("stderr's lines: {0}" -f $c.Result.Stderr)
      $want = '{0} could not be downloaded from release v{1}, {2}: ' -f $c.MsiName, $c.Version, $c.Url
      Assert-Wt ($lines[0].StartsWith($want, [StringComparison]::Ordinal)) ("stderr MUST start '{0}': {1}" -f $want, $lines[0])
      Assert-Wt ($lines[0].Length -gt $want.Length) 'The message MUST carry the download''s own error after the URL'
    }
  }

  # --- The CloudWatch agent's pinned install, step 10 (E1.0-T00-S03, #0287; D120, D121) ------------------------------------
  # From the parse tree: the three constants, the one call and its try, and the paths and programs by their full
  # names. Then the functions, taken from the parse tree alone and run in Windows PowerShell 5.1 against stand-ins
  # (Get-WtCwRun above), never the script and never the real msiexec, ctl or service. Option A of the pins (D121): no
  # seam; the third exception to conformance.md's rule that a test runs a script only as a subprocess.
  Test-WtCase 'CloudWatch (pin) [W-PIN]: install.ps1''s version, MSI SHA-256 and base equal operator.md''s table row for the Windows MSI, each shaped as pinned' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $v = @($cwNames | ForEach-Object { Get-WtPinConstant -Ast $ast -Name 'install.ps1' -Variable $_ })
    Assert-Wt ($v[0] -cmatch '^1\.[0-9]+\.[0-9]+b[0-9]+$') ('$CloudWatchAgentVersion MUST be the agent''s version, as 1.300075.0b2061: {0}' -f $v[0])
    Assert-Wt ($v[1] -cmatch '^[0-9a-f]{64}$') ('$CloudWatchAgentMsiSha256 MUST be 64 lower-case hex digits: {0}' -f $v[1])
    Assert-WtEqual $v[2] 'https://amazoncloudwatch-agent.s3.amazonaws.com' '$CloudWatchAgentBase'
    $spec = Get-WtSpecPin
    Assert-WtEqual $v[0] $spec.Version 'The version, against operator.md''s'
    Assert-WtEqual $v[1] $spec.Sha256 'The MSI''s SHA-256, against operator.md''s table'
    Assert-WtEqual ($v[2] + '/windows/amd64/' + $v[0] + '/amazon-cloudwatch-agent.msi') $spec.Url 'The MSI''s URL, built from the constants, against operator.md''s table'
  }
  Test-WtCase 'CloudWatch (pin) [control]: the shapes refuse a planted wrong version and a planted wrong hash' {
    foreach ($bad in @('1.300075.0', '1.300075.0b', '2.300075.0b2061', 'v1.300075.0b2061', '1.300075.0b2061-1', 'latest', '')) {
      Assert-Wt ($bad -cnotmatch '^1\.[0-9]+\.[0-9]+b[0-9]+$') ("The version shape accepts '{0}'" -f $bad)
    }
    $good = '139a79214b89449a80bc1f1574b04cd9f44436c33266e649720c7e928c494e24'
    foreach ($bad in @($good.Substring(1), ($good + '0'), $good.ToUpperInvariant(), ($good.Substring(0, 63) + 'g'), '')) {
      Assert-Wt ($bad -cnotmatch '^[0-9a-f]{64}$') ("The hash shape accepts '{0}'" -f $bad)
    }
    Assert-Wt ($good -cmatch '^[0-9a-f]{64}$') 'The hash shape MUST accept a real hash'
    Assert-Wt ('1.300075.0b2061' -cmatch '^1\.[0-9]+\.[0-9]+b[0-9]+$') 'The version shape MUST accept the pinned version'
  }
  Test-WtCase 'CloudWatch (pin) [control]: install.ps1 holds the programs, files and service by their full names, each assigned once' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $want = [ordered]@{
      cloudWatchMsiexec = 'C:\Windows\System32\msiexec.exe'
      cloudWatchCtl = 'C:\Program Files\Amazon\AmazonCloudWatchAgent\amazon-cloudwatch-agent-ctl.ps1'
      cloudWatchVersionFile = 'C:\Program Files\Amazon\AmazonCloudWatchAgent\CWAGENT_VERSION'
      cloudWatchService = 'AmazonCloudWatchAgent'
      cloudWatchRecord = 'C:\ProgramData\agentspace\cloudwatch-agent.json'
      powershell51Path = 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe'
    }
    foreach ($k in $want.Keys) { Assert-WtEqual (Get-WtPinConstant -Ast $ast -Name 'install.ps1' -Variable $k) $want[$k] ('install.ps1''s ${0}' -f $k) }
  }
  Test-WtCase 'CloudWatch (pin) [W-OWNPATH]: Install-AgentspaceCloudWatchAgent names no URL, program, path or service of its own, so the run cases reach only their stand-ins' {
    $ft = Get-WtFunctionText -Ast (Get-WtScriptAst -Name 'install.ps1') -Name 'install.ps1' -Function $cwFunction
    Assert-Wt (-not ($ft -match '(?i)https?:')) 'The function MUST take the base URL as a parameter and hold no URL of its own'
    Assert-Wt (-not ($ft -match '(?i)msiexec\.exe')) 'The function MUST take msiexec''s path as a parameter'
    Assert-Wt (-not ($ft -match '(?i)powershell\.exe|pwsh\.exe')) 'The function MUST take the ctl runner''s path as a parameter'
    Assert-Wt (-not ($ft -match '(?i)Program Files|ProgramData|System32|amazon-cloudwatch-agent-ctl\.ps1|\\CWAGENT_VERSION')) 'The function MUST take every path as a parameter'
    Assert-Wt (-not ($ft -match '(?i)AmazonCloudWatchAgent')) 'The function MUST take the service''s name as a parameter'
    Assert-Wt (-not ($ft -match '(?i)latest')) 'The function MUST NOT name a latest path'
  }
  Test-WtCase 'CloudWatch (call) [W-CALLARGS]: install.ps1 calls the step once, by its exact 12 arguments: its constants, the paths it holds, the ctl''s limit and the service''s wait' {
    $call = Get-WtCwCall -Ast (Get-WtScriptAst -Name 'install.ps1')
    Assert-WtEqual ((@($call.CommandElements | Select-Object -Skip 1) | ForEach-Object { $_.Extent.Text }) -join ' ') $cwCallArgs 'install.ps1''s call'
  }
  Test-WtCase 'CloudWatch (call) [W-PLACE]: the step''s one call comes after step 9''s SSH step and before this boot''s patch run is started' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $call = Get-WtCwCall -Ast $ast
    $text = (Read-WtScriptText 'install.ps1')
    $ssh = $text.IndexOf('Install-AgentspaceSshdConfig $hostSshdConfig', [StringComparison]::Ordinal)
    $at = $call.Extent.StartOffset
    $patch = $text.IndexOf('Start-ScheduledTask -TaskPath $taskPath -TaskName ''agentspace-patch''', [StringComparison]::Ordinal)
    Assert-Wt ($ssh -ge 0 -and $ssh -lt $at -and $patch -gt $at) ('The step MUST come after the SSH step and before the patch run is started: SSH step at {0}, the step at {1}, the patch run at {2}' -f $ssh, $at, $patch)
  }
  # D121's amended download, from the parse tree (Get-WtCwDownloadProblems): the base call 5.1 makes, the key PowerShell 7
  # adds, and the condition that keeps it from 5.1.
  Test-WtCase 'CloudWatch (call) [W-NOTIMEOUT]: the MSI is downloaded by one call, exactly Invoke-WebRequest @download, splatting a hashtable assigned once before it of exactly -UseBasicParsing, -Uri $msiUrl, -OutFile $msiPath and -TimeoutSec 600' {
    Assert-WtEqual ((Get-WtCwDownloadProblems -Text (Read-WtScriptText 'install.ps1') -Part base) -join ' | ') '' 'The problems of the download''s base call'
  }
  Test-WtCase 'CloudWatch (call) [W-NOSTALL]: under PowerShell 7 the download carries -OperationTimeoutSeconds 60: one write to the hashtable, exactly $download[''OperationTimeoutSeconds''] = 60, between its assignment and the call' {
    Assert-WtEqual ((Get-WtCwDownloadProblems -Text (Read-WtScriptText 'install.ps1') -Part key) -join ' | ') '' 'The problems of the PowerShell 7 key'
  }
  Test-WtCase 'CloudWatch (call) [W-STALLALWAYS]: the key is written only as the one statement of an if, beside the hashtable, with no else, whose condition is exactly $PSVersionTable.PSVersion.Major -ge 7, so a 5.1 run never binds it' {
    Assert-WtEqual ((Get-WtCwDownloadProblems -Text (Read-WtScriptText 'install.ps1') -Part guard) -join ' | ') '' 'The problems of the key''s condition'
  }
  # The plants of W-NOTIMEOUT, W-NOSTALL and W-STALLALWAYS, and their near misses, made in the test on copies of
  # install.ps1's text, each refused by its part of the check.
  Test-WtCase 'CloudWatch (call) [control]: the download check refuses planted texts in each part (base without -TimeoutSec, another limit, unsplatted, a second call; key missing, 30, misspelt, as a member, by .Add, twice; guard dropped, -ge 6, -gt 7, with -or, an else, nested) and accepts the real text in all three' {
    $real = (Read-WtScriptText 'install.ps1').Replace("`r`n", "`n")
    foreach ($part in @('base', 'key', 'guard')) { Assert-WtEqual (@(Get-WtCwDownloadProblems -Text $real -Part $part).Count) 0 ('The ' + $part + ' problems of the real script, the plants'' base') }
    $hash = '        $download = @{ UseBasicParsing = $true; Uri = $msiUrl; OutFile = $msiPath; TimeoutSec = 600 }' + "`n"
    $ifLine = '        if ($PSVersionTable.PSVersion.Major -ge 7) { $download[''OperationTimeoutSeconds''] = 60 }' + "`n"
    $call = '                Invoke-WebRequest @download' + "`n"
    foreach ($line in @($hash, $ifLine, $call)) { Assert-WtEqual ([regex]::Matches($real, [regex]::Escape($line)).Count) 1 ('The line in install.ps1: ' + $line.Trim()) }
    $plants = [ordered]@{
      'base: no -TimeoutSec' = @('base', $real.Replace($hash, $hash.Replace('; TimeoutSec = 600', '')))
      'base: -TimeoutSec 6000' = @('base', $real.Replace($hash, $hash.Replace('TimeoutSec = 600', 'TimeoutSec = 6000')))
      'base: the key in the hashtable' = @('base', $real.Replace($hash, $hash.Replace('TimeoutSec = 600 }', 'TimeoutSec = 600; OperationTimeoutSeconds = 60 }')))
      'base: the call unsplatted' = @('base', $real.Replace($call, '                Invoke-WebRequest -UseBasicParsing -Uri $msiUrl -OutFile $msiPath -TimeoutSec 600' + "`n"))
      'base: a second call' = @('base', $real.Replace($call, $call + '                Invoke-WebRequest @download' + "`n"))
      'key: missing (W-NOSTALL)' = @('key', $real.Replace($ifLine, ''))
      'key: 30' = @('key', $real.Replace($ifLine, $ifLine.Replace('= 60', '= 30')))
      'key: misspelt' = @('key', $real.Replace($ifLine, $ifLine.Replace('OperationTimeoutSeconds', 'OperationTimeoutSecond')))
      'key: as a member' = @('key', $real.Replace($ifLine, $ifLine.Replace('$download[''OperationTimeoutSeconds''] = 60', '$download.OperationTimeoutSeconds = 60')))
      'key: by .Add' = @('key', $real.Replace($ifLine, $ifLine.Replace('$download[''OperationTimeoutSeconds''] = 60', '$download.Add(''OperationTimeoutSeconds'', 60)')))
      'key: twice' = @('key', $real.Replace($ifLine, $ifLine + $ifLine))
      'guard: dropped (W-STALLALWAYS)' = @('guard', $real.Replace($ifLine, '        $download[''OperationTimeoutSeconds''] = 60' + "`n"))
      'guard: -ge 6' = @('guard', $real.Replace($ifLine, $ifLine.Replace('-ge 7', '-ge 6')))
      'guard: -gt 7' = @('guard', $real.Replace($ifLine, $ifLine.Replace('-ge 7', '-gt 7')))
      'guard: with -or' = @('guard', $real.Replace($ifLine, $ifLine.Replace('-ge 7)', '-ge 7 -or $true)')))
      'guard: an else' = @('guard', $real.Replace($ifLine, $ifLine.Replace('= 60 }', '= 60 } else { $download[''OperationTimeoutSeconds''] = 60 }')))
      'guard: nested' = @('guard', $real.Replace($ifLine, '        if ($true) { ' + $ifLine.Trim() + ' }' + "`n"))
    }
    foreach ($k in $plants.Keys) {
      Assert-Wt ($plants[$k][1] -cne $real) ("The plant '{0}' MUST change the text" -f $k)
      Assert-Wt (@(Get-WtCwDownloadProblems -Text $plants[$k][1] -Part $plants[$k][0]).Count -ge 1) ("The {0} check MUST refuse the plant '{1}'" -f $plants[$k][0], $k)
    }
  }
  Test-WtCase 'CloudWatch (call) [W-CTLSECS]: the ctl''s limit is one integer, 120, assigned once at the top level of install.ps1' {
    Assert-WtEqual (Get-WtCwCtlLimit -Ast (Get-WtScriptAst -Name 'install.ps1')) 120 'install.ps1''s $cloudWatchCtlLimitSeconds'
  }
  Test-WtCase 'CloudWatch (call) [W-WAITSECS]: the service''s wait is one integer, 30, assigned once at the top level of install.ps1' {
    Assert-WtEqual (Get-WtCwServiceWait -Ast (Get-WtScriptAst -Name 'install.ps1')) 30 'install.ps1''s $cloudWatchServiceWaitSeconds'
  }
  Test-WtCase 'CloudWatch (call) [W-NOWAIT] [W-WAITFOREVER]: the step waits for the service once, by exactly $service.WaitForStatus(''Running'', [TimeSpan]::FromSeconds($ServiceWaitSeconds))' {
    $waits = @(Get-WtCwWaitCalls -Ast (Get-WtScriptAst -Name 'install.ps1'))
    Assert-WtEqual ($waits -join ' | ') '$service.WaitForStatus(''Running'', [TimeSpan]::FromSeconds($ServiceWaitSeconds))' 'The step''s waits for the service'
  }
  Test-WtCase 'CloudWatch (call) [W-CTLWAIT]: the ctl is run by Invoke-AgentspaceProgramLimited, once, by its exact call, with the limit' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $calls = @(Get-WtCwStepCalls -Ast $ast -Command 'Invoke-AgentspaceProgramLimited')
    Assert-WtEqual $calls.Count 1 'The step''s calls of Invoke-AgentspaceProgramLimited'
    Assert-WtEqual $calls[0] 'Invoke-AgentspaceProgramLimited $PowerShellPath @(''-NoProfile'', ''-NonInteractive'', ''-ExecutionPolicy'', ''Bypass'', ''-File'', $CtlPath, ''-a'', ''fetch-config'', ''-m'', ''ec2'', ''-s'', ''-c'', (''file:'' + $ConfigSource)) $CtlLimitSeconds' 'The ctl''s call'
  }
  Test-WtCase 'CloudWatch (call) [W-MSILIMIT]: msiexec is run by Invoke-AgentspaceProgram, once, by its exact call, whose wait has no limit and no kill' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $calls = @(Get-WtCwStepCalls -Ast $ast -Command 'Invoke-AgentspaceProgram')
    Assert-WtEqual $calls.Count 1 'The step''s calls of Invoke-AgentspaceProgram'
    Assert-WtEqual $calls[0] 'Invoke-AgentspaceProgram $MsiexecPath @(''/i'', $msiPath, ''/qn'', ''/norestart'')' 'msiexec''s call'
    $wait = Get-WtFunctionText -Ast $ast -Name 'install.ps1' -Function 'Invoke-AgentspaceProgram'
    Assert-WtEqual ([regex]::Matches($wait, 'WaitForExit').Count) 1 'The waits in Invoke-AgentspaceProgram'
    Assert-Wt ($wait.Contains('$process.WaitForExit()')) 'Invoke-AgentspaceProgram MUST wait with no limit: $process.WaitForExit()'
    Assert-Wt (-not ($wait -match '(?i)kill|taskkill|Stop-Process')) 'Invoke-AgentspaceProgram MUST NOT stop the program it waits for'
  }
  # D121's taskkill pair, from the parse tree: the path of taskkill.exe from the System folder, and the call of it by that
  # path with the PID of the process the helper started. The dynamic case of the limit stays as it is (W-CTLWAIT).
  Test-WtCase 'CloudWatch (taskkill) [W-TASKKILL-BARE] [W-TASKKILL-PID]: Invoke-AgentspaceProgramLimited assigns $taskkill from the System folder once and calls it once, by & $taskkill /T /F /PID $process.Id 2>$null | Out-Null, and no other code names taskkill' {
    Assert-WtEqual ((Get-WtTaskkillProblems -Text (Read-WtScriptText 'install.ps1')) -join ' | ') '' 'The taskkill problems of install.ps1'
  }
  # The plants of W-TASKKILL-BARE and W-TASKKILL-PID are made in the test, on copies of install.ps1's text, and refused.
  Test-WtCase 'CloudWatch (taskkill) [control]: the check refuses a planted bare taskkill (path line removed, or kept and unused), a PID from anything but $process, other flags, another taskkill, a second assignment and a $process assigned otherwise' {
    $real = (Read-WtScriptText 'install.ps1').Replace("`r`n", "`n")
    Assert-WtEqual (@(Get-WtTaskkillProblems -Text $real).Count) 0 'The problems of the real script, the plants'' base'
    $pathLine = '    $taskkill = Join-Path ([Environment]::GetFolderPath(''System'')) ''taskkill.exe''' + "`n"
    $callText = '& $taskkill /T /F /PID $process.Id 2>$null | Out-Null'
    $startText = '$process = [System.Diagnostics.Process]::Start($startInfo)'
    Assert-WtEqual ([regex]::Matches($real, [regex]::Escape($pathLine)).Count) 1 'The path line in install.ps1'
    Assert-WtEqual ([regex]::Matches($real, [regex]::Escape($callText)).Count) 1 'The call in install.ps1'
    $plants = [ordered]@{
      'bare, path line removed' = $real.Replace($pathLine, '').Replace($callText, '& taskkill /T /F /PID $process.Id 2>$null | Out-Null')
      'bare, path line kept' = $real.Replace($callText, '& taskkill /T /F /PID $process.Id 2>$null | Out-Null')
      'bare, quoted' = $real.Replace($callText, '& ''taskkill'' /T /F /PID $process.Id 2>$null | Out-Null')
      'PID of the script' = $real.Replace($callText, '& $taskkill /T /F /PID $PID 2>$null | Out-Null')
      'PID of another variable' = $real.Replace($callText, '& $taskkill /T /F /PID $startInfo.Id 2>$null | Out-Null')
      'PID of a property other than Id' = $real.Replace($callText, '& $taskkill /T /F /PID $process.Handle 2>$null | Out-Null')
      'no /T' = $real.Replace($callText, '& $taskkill /F /PID $process.Id 2>$null | Out-Null')
      'no /F' = $real.Replace($callText, '& $taskkill /T /PID $process.Id 2>$null | Out-Null')
      'no 2>$null' = $real.Replace($callText, '& $taskkill /T /F /PID $process.Id | Out-Null')
      'the path from another folder' = $real.Replace($pathLine, '    $taskkill = Join-Path ([Environment]::GetFolderPath(''Windows'')) ''taskkill.exe''' + "`n")
      'another taskkill' = $real + "`ntaskkill /F /IM msiexec.exe`n"
      'a second assignment' = $real.Replace($callText, '$taskkill = ''taskkill.exe''; ' + $callText)
      '$process assigned otherwise' = $real.Replace($startText, '$process = Get-Process -Id $PID')
    }
    foreach ($k in $plants.Keys) {
      Assert-Wt ($plants[$k] -cne $real) ("The plant '{0}' MUST change the text" -f $k)
      Assert-Wt (@(Get-WtTaskkillProblems -Text $plants[$k]).Count -ge 1) ("The check MUST refuse the plant '{0}'" -f $k)
    }
  }
  Test-WtCase 'CloudWatch (taskkill) [control]: the check accepts the real text with one more comment that names taskkill, since a comment is no code' {
    $real = Read-WtScriptText 'install.ps1'
    $commented = $real + "`n# A comment that says taskkill /F /IM msiexec.exe`n"
    Assert-Wt ($commented -cne $real) 'The comment MUST change the text'
    Assert-WtEqual (@(Get-WtTaskkillProblems -Text $commented).Count) 0 'The problems of the text with a comment naming taskkill'
  }
  Test-WtCase 'CloudWatch (call) [W-EXIT]: the catch around the step has no exit, so a failed step leaves install.ps1''s exit status as it was' {
    $try = Get-WtCwTry -Ast (Get-WtScriptAst -Name 'install.ps1')
    $exits = @($try.CatchClauses[0].Body.FindAll({ param($n) $n -is [System.Management.Automation.Language.ExitStatementAst] }, $true))
    Assert-WtEqual $exits.Count 0 'The exit statements in the catch'
    Assert-WtEqual (Format-WtPinText $try.CatchClauses[0].Body) $cwWarningBody 'The catch'
  }
  Test-WtCase 'CloudWatch (call) [W-STREAM]: the catch writes its one warning with Write-AgentspaceWarning, which goes to stderr through Write-AgentspaceError, never Write-AgentspaceOut' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $try = Get-WtCwTry -Ast $ast
    $cmds = @($try.CatchClauses[0].Body.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true) | ForEach-Object { $_.GetCommandName() } | Where-Object { $null -ne $_ })
    Assert-WtEqual ($cmds -join ',') 'Write-AgentspaceWarning' 'The commands the catch runs'
    $writer = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ieq 'Write-AgentspaceWarning' }, $true))
    Assert-WtEqual $writer.Count 1 'The definitions of Write-AgentspaceWarning'
    $inner = @($writer[0].Body.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true) | ForEach-Object { $_.GetCommandName() })
    Assert-WtEqual ($inner -join ',') 'Write-AgentspaceError' 'The commands Write-AgentspaceWarning runs'
    $ok = @($try.Body.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq 'Write-AgentspaceOut' }, $true))
    Assert-WtEqual $ok.Count 1 'The step''s Installed: line is written with Write-AgentspaceOut, once'
  }
  Test-WtCase 'CloudWatch (5.1) [W-51]: install.ps1 parses under Windows PowerShell 5.1 with the step in it, and the step''s function and catch use no PowerShell 7 operator' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $r = Get-WtParseErrors -Shell $winPowerShell -Path (Join-Path $resolvedDir 'install.ps1')
    Assert-Wt ($r.Stdout.Trim() -eq '') ("Windows PowerShell 5.1 parse errors: {0}" -f $r.Stdout.Trim())
    $mine = (Get-WtFunctionText -Ast $ast -Name 'install.ps1' -Function $cwFunction) + "`n" + (Get-WtFunctionText -Ast $ast -Name 'install.ps1' -Function 'Get-AgentspaceCloudWatchState') + "`n" + (Get-WtCwTry -Ast $ast).Extent.Text
    Assert-Wt ($mine -notmatch '\?\?|\?\.|\?\[|&&|\|\||-Parallel\b') 'The step MUST use no PowerShell 7 operator (??, ?., ?[], && or ||)'
  }
  Test-WtCase 'CloudWatch (config) [W-JSON]: box/windows/cloudwatch-agent.json holds exactly the bytes of operator.md''s block, LF, UTF-8, no BOM, and nothing else' {
    $want = Get-WtSpecBlock -After '`box/windows/cloudwatch-agent.json` holds exactly these bytes'
    $bytes = Read-WtBytes -Path (Join-Path $resolvedDir 'cloudwatch-agent.json')
    Assert-WtBytes $bytes $script:WtUtf8.GetBytes($want) 'cloudwatch-agent.json'
    Assert-Wt (-not ($bytes -contains [byte]13)) 'The file MUST hold LF line endings alone'
  }

  # --- Left alone, replaced, re-applied ---
  Test-WtCase 'CloudWatch (run) [W-AGAIN]: the pinned version there, its config recorded and the service running and automatic: no program starts, no download' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'same' }
    Assert-WtCwEnded -Run $c
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') '' 'The calls of msiexec, the ctl and Set-Service'
  }
  Test-WtCase 'CloudWatch (run) [W-AGAIN]: left alone, it reports already there and nothing else' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'same' }
    Assert-WtEqual ((Get-WtLines -Text $c.Result.Stdout) -join ' | ') (Get-WtCwInstalledLine -Run $c -State 'already there') 'stdout'
    Assert-WtEqual $c.Result.Stderr.Trim() '' 'stderr'
  }
  Test-WtCase 'CloudWatch (run) [control]: a host with nothing gets the agent, and the step reports installed' {
    $c = Get-WtCwRun -State @{}
    Assert-WtCwEnded -Run $c
    Assert-Wt (@(Get-WtLines -Text $c.Result.Stdout) -ccontains (Get-WtCwInstalledLine -Run $c -State 'installed')) ("stdout MUST hold the Installed: line. {0}" -f (Format-WtRun $c.Result))
    Assert-WtEqual $c.Result.Stderr.Trim() '' 'stderr'
  }
  Test-WtCase 'CloudWatch (run) [W-PASSTHROUGH]: with nothing there, stdout holds the Installed: line alone, none of the ctl''s' {
    $c = Get-WtCwRun -State @{}
    Assert-WtEqual ((Get-WtLines -Text $c.Result.Stdout) -join ' | ') (Get-WtCwInstalledLine -Run $c -State 'installed') 'stdout'
  }
  Test-WtCase 'CloudWatch (run) [W-LATEST]: with nothing there, msiexec is started once, by its exact call, with the MSI of the version-pinned URL' {
    $c = Get-WtCwRun -State @{}
    $calls = @(Get-WtCwCalls -Run $c)
    Assert-Wt ($calls.Count -ge 1) ("No program started. {0}" -f (Format-WtRun $c.Result))
    Assert-Wt ([string]::Equals($calls[0], (Get-WtCwMsiexecCall -Run $c), [StringComparison]::OrdinalIgnoreCase)) ("msiexec's call: expected '{0}', got '{1}'" -f (Get-WtCwMsiexecCall -Run $c), $calls[0])
    Assert-WtBytes (Read-WtBytes -Path (Join-Path $c.Bin 'msi-seen.bin')) $c.AssetBytes 'The MSI msiexec was given'
  }
  Test-WtCase 'CloudWatch (run) [W-NOS]: with nothing there, the ctl is started once after msiexec, by the exact call of Amazon''s form with -s' {
    $c = Get-WtCwRun -State @{}
    $calls = @(Get-WtCwCalls -Run $c)
    Assert-WtEqual $calls.Count 2 ("The calls: {0}" -f ($calls -join ' | '))
    Assert-WtEqual $calls[1] (Get-WtCwCtlCall -Run $c) 'The ctl''s call'
  }
  Test-WtCase 'CloudWatch (run) [control]: with nothing there, the service is not set again when the MSI made it automatic' {
    $c = Get-WtCwRun -State @{}
    Assert-WtEqual (@(Get-WtCwCalls -Run $c | Where-Object { $_.StartsWith('Set-Service') }).Count) 0 'Set-Service''s calls'
  }
  Test-WtCase 'CloudWatch (run) [W-RECORD-NEVER]: with nothing there, the record is the staged config byte for byte' {
    $c = Get-WtCwRun -State @{}
    Assert-WtBytes (Read-WtBytes -Path $c.Record) $c.ConfigBytes 'The record'
  }
  Test-WtCase 'CloudWatch (run) [control]: the download is removed from the temp folder after an install' {
    $c = Get-WtCwRun -State @{}
    Assert-WtEqual ((Get-WtNames -Path $c.Tmp) -join ',') '' 'The temp folder after the install'
  }
  Test-WtCase 'CloudWatch (run) [W-3010]: an msiexec that exits 3010, a restart wanted, counts as an install, and the step reports installed' {
    $c = Get-WtCwRun -State @{ MsiExit = 3010 }
    Assert-WtCwEnded -Run $c
    Assert-Wt (@(Get-WtLines -Text $c.Result.Stdout) -ccontains (Get-WtCwInstalledLine -Run $c -State 'installed')) ("stdout MUST hold the Installed: line. {0}" -f (Format-WtRun $c.Result))
  }
  Test-WtCase 'CloudWatch (run) [W-OTHER]: an older version there is replaced, by msiexec and then the ctl' {
    $c = Get-WtCwRun -State @{ Installed = '1.300074.0'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'same' }
    $calls = @(Get-WtCwCalls -Run $c)
    Assert-WtEqual $calls.Count 2 ("The calls: {0}" -f ($calls -join ' | '))
    Assert-Wt ([string]::Equals($calls[0], (Get-WtCwMsiexecCall -Run $c), [StringComparison]::OrdinalIgnoreCase)) ("msiexec's call: {0}" -f $calls[0])
    Assert-WtEqual $calls[1] (Get-WtCwCtlCall -Run $c) 'The ctl''s call'
  }
  Test-WtCase 'CloudWatch (run) [W-OTHER]: an older version there is reported as replaced, naming it' {
    $c = Get-WtCwRun -State @{ Installed = '1.300074.0'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'same' }
    Assert-Wt (@(Get-WtLines -Text $c.Result.Stdout) -ccontains (Get-WtCwInstalledLine -Run $c -State 'replaced 1.300074.0')) ("stdout MUST hold the Installed: line. {0}" -f (Format-WtRun $c.Result))
  }
  Test-WtCase 'CloudWatch (run) [W-OTHER]: a newer version there is replaced too, reported naming it' {
    $c = Get-WtCwRun -State @{ Installed = '1.300076.0b2070'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'same' }
    Assert-Wt (@(Get-WtLines -Text $c.Result.Stdout) -ccontains (Get-WtCwInstalledLine -Run $c -State 'replaced 1.300076.0b2070')) ("stdout MUST hold the Installed: line. {0}" -f (Format-WtRun $c.Result))
    Assert-WtEqual (@(Get-WtCwCalls -Run $c).Count) 2 'The calls (msiexec, then the ctl)'
  }
  Test-WtCase 'CloudWatch (run) [W-CONFIG]: the pinned version there with another config recorded: no download, the ctl applies the staged config alone' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'different' }
    Assert-WtCwEnded -Run $c
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') (Get-WtCwCtlCall -Run $c) 'The calls'
  }
  Test-WtCase 'CloudWatch (run) [W-CONFIG]: the pinned version there with another config recorded: the record becomes the staged config, reported as config applied' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'different' }
    Assert-WtBytes (Read-WtBytes -Path $c.Record) $c.ConfigBytes 'The record'
    Assert-Wt (@(Get-WtLines -Text $c.Result.Stdout) -ccontains (Get-WtCwInstalledLine -Run $c -State 'config applied')) ("stdout MUST hold the Installed: line. {0}" -f (Format-WtRun $c.Result))
  }
  Test-WtCase 'CloudWatch (run) [control]: the pinned version there with no config recorded: the ctl applies it, and nothing is downloaded' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'none' }
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') (Get-WtCwCtlCall -Run $c) 'The calls'
  }
  Test-WtCase 'CloudWatch (run) [W-RECORD-NEVER]: the pinned version there with no config recorded: the record becomes the staged config' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'none' }
    Assert-WtBytes (Read-WtBytes -Path $c.Record) $c.ConfigBytes 'The record'
  }
  Test-WtCase 'CloudWatch (run) [W-STOPPED]: the pinned version there with its service stopped: the ctl is started, and nothing is downloaded' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Stopped'; Start = 'Automatic' }; Record = 'same' }
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') (Get-WtCwCtlCall -Run $c) 'The calls'
  }
  Test-WtCase 'CloudWatch (run) [W-STOPPED]: the pinned version there with its service stopped is reported as config applied' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Stopped'; Start = 'Automatic' }; Record = 'same' }
    Assert-Wt (@(Get-WtLines -Text $c.Result.Stdout) -ccontains (Get-WtCwInstalledLine -Run $c -State 'config applied')) ("stdout MUST hold the Installed: line. {0}" -f (Format-WtRun $c.Result))
  }
  Test-WtCase 'CloudWatch (run) [W-AUTO]: the pinned version there with its service set to start manually: the ctl runs, then Set-Service sets it automatic' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Manual' }; Record = 'same' }
    Assert-WtCwEnded -Run $c
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') ((Get-WtCwCtlCall -Run $c) + ' | Set-Service ' + $c.Service + ' Automatic') 'The calls'
  }

  # --- A hash that differs, a download that fails ---
  Test-WtCase 'CloudWatch (run) [W-HASH] [W-ORDER]: an MSI whose SHA-256 is not the pinned one: msiexec and the ctl never start' {
    $c = Get-WtCwRun -State @{ Hash = 'pinned' }
    Assert-WtCwEnded -Run $c
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') '' 'The calls of msiexec, the ctl and Set-Service'
  }
  Test-WtCase 'CloudWatch (run) [W-HASH]: an MSI whose SHA-256 is not the pinned one is refused naming the URL, the hash it has and the pinned one' {
    $c = Get-WtCwRun -State @{ Hash = 'pinned' }
    $pinned = $c.HashGiven
    Assert-WtCwWarning -Run $c -Reason ('amazon-cloudwatch-agent.msi from {0} has SHA-256 {1}, not the pinned {2}; it was removed and nothing was installed' -f $c.Url, $c.AssetHash, $pinned)
    Assert-WtCwNoInstalledLine -Run $c
  }
  Test-WtCase 'CloudWatch (run) [W-KEEP]: an MSI whose SHA-256 is not the pinned one is removed from the temp folder' {
    $c = Get-WtCwRun -State @{ Hash = 'pinned' }
    Assert-WtEqual ((Get-WtNames -Path $c.Tmp) -join ',') '' 'The temp folder after the refusal'
  }
  Test-WtCase 'CloudWatch (run) [W-HASH]: an MSI whose SHA-256 is not the pinned one leaves no record and no version file' {
    $c = Get-WtCwRun -State @{ Hash = 'pinned' }
    Assert-Wt (-not (Test-Path -LiteralPath $c.Record)) 'A refusal MUST NOT write the record'
    Assert-Wt (-not (Test-Path -LiteralPath $c.VersionFile)) 'A refusal MUST install nothing, and a version file is there'
  }
  Test-WtCase 'CloudWatch (run) [W-LATEST]: a release with no MSI at the version-pinned URL is refused, naming that URL, and nothing starts' {
    $c = Get-WtCwRun -State @{ Asset = 'none' }
    Assert-WtCwEnded -Run $c
    $lines = @(Get-WtLines -Text $c.Result.Stderr)
    Assert-WtEqual $lines.Count 1 ("stderr's lines: {0}" -f $c.Result.Stderr)
    $head = 'install.ps1: warning: the CloudWatch agent was not set up: ' + $c.Url + ' could not be downloaded ('
    Assert-Wt ($lines[0].StartsWith($head, [StringComparison]::Ordinal)) ("stderr MUST start '{0}': {1}" -f $head, $lines[0])
    Assert-Wt ($lines[0].EndsWith('); memory is not reported, the host is usable, and the next sync tries again', [StringComparison]::Ordinal)) ("stderr MUST end with the warning's tail: {0}" -f $lines[0])
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') '' 'The calls of msiexec, the ctl and Set-Service'
  }

  # --- Each other failure is one warning, and changes nothing else ---
  Test-WtCase 'CloudWatch (run) [W-MSIEXIT]: an msiexec that fails is reported by its exit code' {
    $c = Get-WtCwRun -State @{ MsiExit = 1603 }
    Assert-WtCwWarning -Run $c -Reason ('msiexec exited 1603 installing amazon-cloudwatch-agent ' + $c.Version)
  }
  Test-WtCase 'CloudWatch (run) [W-MSIEXIT]: an msiexec that fails starts no ctl' {
    $c = Get-WtCwRun -State @{ MsiExit = 1603 }
    Assert-WtEqual (@(Get-WtCwCalls -Run $c | Where-Object { $_.StartsWith('ctl ', [StringComparison]::Ordinal) }).Count) 0 'The ctl''s calls'
  }
  Test-WtCase 'CloudWatch (run) [control]: an msiexec that fails writes no record' {
    $c = Get-WtCwRun -State @{ MsiExit = 1603 }
    Assert-Wt (-not (Test-Path -LiteralPath $c.Record)) 'A failed install MUST NOT write the record'
  }
  Test-WtCase 'CloudWatch (run) [W-EXIT]: a ctl that fails leaves the run''s exit status as it was' {
    $c = Get-WtCwRun -State @{ CtlExit = 7 }
    Assert-WtCwEnded -Run $c
  }
  Test-WtCase 'CloudWatch (run) [W-STREAM]: a ctl that fails is reported on stderr, and stdout holds no warning' {
    $c = Get-WtCwRun -State @{ CtlExit = 7 }
    Assert-WtCwWarning -Run $c -Reason 'amazon-cloudwatch-agent-ctl exited 7 applying cloudwatch-agent.json'
    foreach ($l in (Get-WtLines -Text $c.Result.Stdout)) { Assert-Wt (-not $l.Contains('warning:')) ("stdout MUST hold no warning: {0}" -f $l) }
    Assert-WtCwNoInstalledLine -Run $c
  }
  Test-WtCase 'CloudWatch (run) [W-PASSTHROUGH]: a ctl that fails writing on both of its streams: stderr holds the step''s warning line alone' {
    $c = Get-WtCwRun -State @{ CtlExit = 7 }
    Assert-WtEqual ((Get-WtLines -Text $c.Result.Stderr) -join ' | ') (Get-WtCwWarning -Reason 'amazon-cloudwatch-agent-ctl exited 7 applying cloudwatch-agent.json') 'stderr'
  }
  Test-WtCase 'CloudWatch (run) [W-PASSTHROUGH]: a ctl that fails writing on both of its streams: stdout holds no line of the ctl''s' {
    $c = Get-WtCwRun -State @{ CtlExit = 7 }
    $ctl = @(Get-WtLines -Text $c.Result.Stdout | Where-Object { $_.StartsWith('amazon-cloudwatch-agent-ctl', [StringComparison]::Ordinal) })
    Assert-WtEqual ($ctl -join ' | ') '' 'The ctl''s lines on stdout'
  }
  Test-WtCase 'CloudWatch (run) [W-RECORD]: a ctl that fails leaves no record, so the next sync tries again' {
    $c = Get-WtCwRun -State @{ CtlExit = 7 }
    Assert-Wt (-not (Test-Path -LiteralPath $c.Record)) 'A failed apply MUST NOT write the record'
  }
  Test-WtCase 'CloudWatch (run) [W-CHECK]: a version file that does not hold the pinned version after the install is reported, naming what it holds' {
    $c = Get-WtCwRun -State @{ MsiInstalls = '1.0.0' }
    Assert-WtCwWarning -Run $c -Reason ('after the install, CWAGENT_VERSION 1.0.0 where ' + $c.Version + ' was expected')
  }
  Test-WtCase 'CloudWatch (run) [W-RECORD-EARLY]: a version file that does not hold the pinned version after the install leaves no record' {
    $c = Get-WtCwRun -State @{ MsiInstalls = '1.0.0' }
    Assert-Wt (-not (Test-Path -LiteralPath $c.Record)) 'A step that failed its check MUST NOT write the record'
  }
  # A service that never reads Running: the ctl starts nothing, and the wait, given 2 seconds, runs out (Q1 of the review).
  Test-WtCase 'CloudWatch (run) [W-CHECK] [W-WAITCATCH]: a service that never reads Running after the ctl and the wait is reported with the after-the-install reason, naming its state' {
    $c = Get-WtCwRun -State @{ CtlStarts = $false; ServiceWait = 2 }
    Assert-WtCwWarning -Run $c -Reason ('after the install, the service ' + $c.Service + ' is Stopped with start type Automatic where Running and Automatic was expected')
  }
  Test-WtCase 'CloudWatch (run) [W-RECORD-EARLY]: a service that never reads Running after the ctl and the wait leaves no record' {
    $c = Get-WtCwRun -State @{ CtlStarts = $false; ServiceWait = 2 }
    Assert-Wt (-not (Test-Path -LiteralPath $c.Record)) 'A step that failed its check MUST NOT write the record'
  }
  Test-WtCase 'CloudWatch (run) [W-WAITFOREVER]: a service that never reads Running is waited for once, for Running, with the step''s limit' {
    $c = Get-WtCwRun -State @{ CtlStarts = $false; ServiceWait = 2 }
    Assert-WtEqual ((Get-WtCwWaits -Run $c) -join ' | ') 'WaitForStatus Running 2' 'The waits the stand-in recorded'
  }
  Test-WtCase 'CloudWatch (run) [W-WAITFOREVER]: a service that never reads Running is waited for at most the limit, then the step ends' {
    $c = Get-WtCwRun -State @{ CtlStarts = $false; ServiceWait = 2 }
    Assert-Wt ($c.Seconds -lt 15) ('The run MUST stop waiting at its limit of 2 seconds, and the stand-in waits 25 without one; the run took {0:N1} seconds' -f $c.Seconds)
  }
  Test-WtCase 'CloudWatch (run) [W-NOWAIT]: a service the ctl leaves starting, which reads Running once waited for, is reported installed' {
    $c = Get-WtCwRun -State @{ CtlLeavesStarting = $true; ServiceGetsThere = $true; ServiceWait = 2 }
    Assert-WtEqual ((Get-WtLines -Text $c.Result.Stdout) -join ' | ') (Get-WtCwInstalledLine -Run $c -State 'installed') 'stdout'
  }
  Test-WtCase 'CloudWatch (run) [W-CTLWAIT]: a ctl that outlasts its limit is reported once, naming the limit, and the run exits as it was' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'different'; CtlHangs = $true; CtlLimit = 2 }
    Assert-WtCwWarning -Run $c -Reason 'amazon-cloudwatch-agent-ctl did not finish applying cloudwatch-agent.json within 2 seconds and was stopped'
    Assert-WtCwNoInstalledLine -Run $c
  }
  Test-WtCase 'CloudWatch (run) [control]: a ctl that outlasts its limit is started once, by its exact call' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'different'; CtlHangs = $true; CtlLimit = 2 }
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') (Get-WtCwCtlCall -Run $c) 'The calls (the ctl, started once)'
  }
  Test-WtCase 'CloudWatch (run) [W-CTLWAIT]: a ctl that outlasts its limit is stopped at the limit, not waited for' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'different'; CtlHangs = $true; CtlLimit = 2 }
    Assert-Wt ($c.Seconds -lt 10) ('The run MUST stop the ctl at its limit of 2 seconds, and the stand-in waits 15; the run took {0:N1} seconds' -f $c.Seconds)
  }
  Test-WtCase 'CloudWatch (run) [W-CTLWAIT]: a ctl that outlasts its limit does not finish' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'different'; CtlHangs = $true; CtlLimit = 2 }
    Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $c.Bin 'ctl-finished.txt'))) 'A stopped ctl MUST NOT finish'
  }
  Test-WtCase 'CloudWatch (run) [control]: a ctl that outlasts its limit leaves none of its stand-in''s processes running' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'different'; CtlHangs = $true; CtlLimit = 2 }
    Assert-WtEqual (Get-WtCwSurvivors -Run $c) 0 'The ctl stand-in''s processes still running after the run'
  }
  Test-WtCase 'CloudWatch (run) [W-CTLWAIT]: a ctl that outlasts its limit leaves the old record, so the next sync applies again' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'different'; CtlHangs = $true; CtlLimit = 2 }
    Assert-Wt ((Read-WtText -Path $c.Record) -cmatch 'an older config') 'The record MUST stay the old one after a ctl that was stopped'
  }
  Test-WtCase 'CloudWatch (run) [W-SETSVC]: a Set-Service that fails is reported with its reason, on stderr, and the run exits as it was' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Manual' }; Record = 'different'; SetServiceFails = $true }
    Assert-WtCwWarning -Run $c -Reason ('the service ' + $c.Service + ' could not be set to start automatically (Access is denied)')
    Assert-WtCwNoInstalledLine -Run $c
  }
  Test-WtCase 'CloudWatch (run) [W-RECORD]: a Set-Service that fails leaves the old record, so the next sync tries again' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Manual' }; Record = 'different'; SetServiceFails = $true }
    Assert-Wt ((Read-WtText -Path $c.Record) -cmatch 'an older config') 'The record MUST stay the old one after a step that failed'
  }
  Test-WtCase 'CloudWatch (run) [W-NOCONFIG]: a staged config that is missing is refused with its reason, on stderr, and the run exits as it was' {
    $c = Get-WtCwRun -State @{ NoConfig = $true }
    Assert-WtCwWarning -Run $c -Reason 'cloudwatch-agent.json is missing beside install.ps1; run agentspace-operator sync, which sends it'
    Assert-WtCwNoInstalledLine -Run $c
  }
  Test-WtCase 'CloudWatch (run) [control]: a staged config that is missing starts nothing and writes no record' {
    $c = Get-WtCwRun -State @{ NoConfig = $true }
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') '' 'The calls of msiexec, the ctl and Set-Service'
    Assert-Wt (-not (Test-Path -LiteralPath $c.Record)) 'A step with no staged config MUST NOT write the record'
  }

  # --- The run cases never reach the laptop's service controller ---
  # W-STANDINS is the checker's own plant, made in the test: the control case after the first plants a driver
  # without them, as a copy of a real driver's text, and shows the checker refusing it.
  Test-WtCase 'CloudWatch (driver) [W-STANDINS]: every generated driver defines both Get-Service and Set-Service at its top level, ahead of its try' {
    $null = Get-WtCwRun -State @{}
    $drivers = @($cwRuns.Values | ForEach-Object { $_.Driver })
    Assert-Wt ($drivers.Count -ge 1) 'The run cases MUST have generated at least one driver'
    foreach ($d in $drivers) {
      $problems = @(Get-WtCwDriverStandInProblems -Text (Read-WtText -Path $d))
      Assert-WtEqual ($problems -join ' | ') '' 'The stand-in problems of a generated driver'
    }
  }
  Test-WtCase 'CloudWatch (driver) [control]: the stand-in check refuses a planted driver without Get-Service, without Set-Service, without both, or with them after its try (the plant of W-STANDINS)' {
    $c = Get-WtCwRun -State @{}
    $real = Read-WtText -Path $c.Driver
    Assert-WtEqual (@(Get-WtCwDriverStandInProblems -Text $real).Count) 0 'The real driver, the plant''s base'
    $noGet = Remove-WtCwDriverFunction -Text $real -Name 'Get-Service'
    $noSet = Remove-WtCwDriverFunction -Text $real -Name 'Set-Service'
    $neither = Remove-WtCwDriverFunction -Text $noGet -Name 'Set-Service'
    $getDef = $real.Substring($real.IndexOf('function Get-Service'), $real.IndexOf('function Set-Service') - $real.IndexOf('function Get-Service'))
    $cut = Remove-WtCwDriverFunction -Text $real -Name 'Get-Service'
    $late = $cut.Insert($cut.LastIndexOf('exit 0'), $getDef + "`n")
    Assert-WtEqual (@(Get-WtCwDriverStandInProblems -Text $noGet).Count) 1 'Problems of a driver without Get-Service'
    Assert-WtEqual (@(Get-WtCwDriverStandInProblems -Text $noSet).Count) 1 'Problems of a driver without Set-Service'
    Assert-WtEqual (@(Get-WtCwDriverStandInProblems -Text $neither).Count) 2 'Problems of a driver with neither'
    Assert-WtEqual (@(Get-WtCwDriverStandInProblems -Text $late).Count) 1 'Problems of a driver that defines Get-Service after its try'
  }
  Test-WtCase 'CloudWatch (driver) [control]: every generated driver is given the service name no machine has, never the real one' {
    $null = Get-WtCwRun -State @{}
    foreach ($d in @($cwRuns.Values | ForEach-Object { $_.Driver })) {
      Assert-WtEqual (Get-WtCwDriverService -Text (Read-WtText -Path $d)) $cwTestService 'The service name a generated driver assigns'
    }
  }
  Test-WtCase 'CloudWatch (driver) [control]: the service-name check refuses a planted driver given the real name, or none' {
    $c = Get-WtCwRun -State @{}
    $real = Read-WtText -Path $c.Driver
    $realName = Get-WtPinConstant -Ast (Get-WtScriptAst -Name 'install.ps1') -Name 'install.ps1' -Variable 'cloudWatchService'
    Assert-WtEqual $realName 'AmazonCloudWatchAgent' 'install.ps1''s $cloudWatchService'
    $planted = $real.Replace('$cloudWatchService = ' + (Format-WtCwLiteral $cwTestService), '$cloudWatchService = ' + (Format-WtCwLiteral $realName))
    Assert-Wt ($planted -cne $real) 'The plant MUST change the driver'
    Assert-WtEqual (Get-WtCwDriverService -Text $planted) $realName 'The planted driver''s service name'
    Assert-Wt ((Get-WtCwDriverService -Text $planted) -cne $cwTestService) 'A driver given the real name MUST differ from the test name'
    $none = $real.Replace('$cloudWatchService = ' + (Format-WtCwLiteral $cwTestService), '')
    Assert-WtEqual (Get-WtCwDriverService -Text $none) $null 'The planted driver without the assignment'
  }

  Test-WtCase 'Seam: Nothing was written outside the throwaway home' { Assert-WtRealMarkUnchanged -Before $realBefore }
} finally {
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
