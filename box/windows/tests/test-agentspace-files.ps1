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
# - idle.conf's three settings; localswim's line endings and its launch of PowerShell 7 by full path.
# - localswim.ps1's first refusal, run under PowerShell 7 and under Windows PowerShell 5.1. Its other
#   four steps need the CLI at its fixed path under C:\ProgramData, and no seam moves it, so they are
#   not tested here (reported to the architect as a missing seam).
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

try {
  $realBefore = Get-WtRealMark

  # --- The file set -----------------------------------------------------------------------------------------------
  Test-WtCase 'Files: box/windows holds exactly the files operator.md lists and the tests folder' {
    $want = @('agentspace-boot.ps1', 'agentspace-idle-check.ps1', 'agentspace-patch-check.ps1', 'agentspace-patch.ps1', 'agentspace-tools.ps1', 'bootstrap.ps1', 'idle.conf', 'install.ps1', 'localswim', 'localswim.ps1', 'sshd_config.agentspace')
    $got = @(Get-ChildItem -LiteralPath $resolvedDir -File -Force -Name | Sort-Object)
    $wantSorted = @($want | Sort-Object)
    Assert-WtEqual ($got -join ',') ($wantSorted -join ',') 'The files of box/windows'
  }
  Test-WtCase 'Files: box/windows holds no first-boot file (pin P15 withdrew it)' {
    $hits = @(Get-ChildItem -LiteralPath $resolvedDir -Recurse -Force -Name | Where-Object { $_ -match '(?i)first[-_ ]?boot|userdata|user-data' })
    Assert-Wt ($hits.Count -eq 0) ("A first-boot file is not part of box/windows: {0}" -f ($hits -join ', '))
  }

  # --- idle.conf -----------------------------------------------------------------------------------------------------
  Test-WtCase 'Idle.conf: it sets IDLE_MINUTES=60, BUSY_CPU_SECONDS=6 and HORIZON_GRACE_MINUTES=15, and nothing else' {
    $lines = @((Read-WtScriptText 'idle.conf') -split "`n" | ForEach-Object { $_.TrimEnd("`r") } | Where-Object { $_.Trim() -ne '' -and -not $_.TrimStart().StartsWith('#') })
    Assert-WtEqual (($lines | Sort-Object) -join ',') (@('BUSY_CPU_SECONDS=6', 'HORIZON_GRACE_MINUTES=15', 'IDLE_MINUTES=60') -join ',') 'idle.conf settings'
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

  # --- Windows PowerShell 5.1 -------------------------------------------------------------------------------------------
  Assert-Wt (Test-Path -LiteralPath $winPowerShell -PathType Leaf) 'Windows PowerShell 5.1 is not on this laptop'
  foreach ($name in @('bootstrap.ps1', 'localswim.ps1', 'install.ps1')) {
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
  foreach ($name in @('agentspace-boot.ps1', 'agentspace-patch.ps1', 'agentspace-patch-check.ps1', 'agentspace-idle-check.ps1', 'agentspace-tools.ps1', 'bootstrap.ps1', 'install.ps1', 'localswim.ps1')) {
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

  Test-WtCase 'Seam: Nothing was written outside the throwaway home' { Assert-WtRealMarkUnchanged -Before $realBefore }
} finally {
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
