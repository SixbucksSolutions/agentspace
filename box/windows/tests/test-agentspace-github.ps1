#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Tests box/windows/install.ps1's GitHub steps (E1.15-T01-S08, #0551; pins I1 to I5): gh's folder, its
# config.yml and the machine variable GH_CONFIG_DIR, then Git's SYSTEM configuration's credential helper.
# Written from the pins, not from the script. The last cases are of install.ps1's warnings file, which the
# two steps' failures are the first to need besides the CloudWatch agent's.
#
# - The script is never run. Its functions are taken from its parse tree, each with every function of the
#   script it names, and run in a fresh pwsh 7 process in the throwaway home with the script's own top-level
#   statement that calls it, so its own catch reports a failure. The same exception to conformance.md's
#   run-as-a-subprocess rule that test-agentspace-files.ps1 takes. In I1's run the function called is a
#   stand-in that drops the statement's two script blocks, which name the machine's variable, and calls the
#   script's own function with the case's two; before it runs, the statement MUST be shown to reach nothing
#   else.
# - The folder is made under a throwaway profile. The machine variable is read and set through a stand-in
#   that keeps its value in a file of the case. Git's SYSTEM configuration is a throwaway file that
#   GIT_CONFIG_SYSTEM names. No case reads or writes the machine's own.
# - Before any function runs, a case MUST show that it names no path, registry key or machine variable of
#   its own, so that what a run passes is all it can reach; a case that writes with git MUST first show
#   that git reads the throwaway file as the SYSTEM configuration. Each run case fails, and runs nothing,
#   when its guard does not hold.
# The script's folder is -ScriptDir (default: box/windows beside this folder).
param([string]$ScriptDir = '', [string]$Only = '')

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only

$resolvedDir = Resolve-WtScriptDir $ScriptDir
$sourcePath = Join-Path $resolvedDir 'install.ps1'
$testHome = New-WtHome

# The two functions under test.
$ghFolderFunction = 'Install-AgentspaceGhFolder'
$gitHelperFunction = 'Set-AgentspaceGitHubHelper'
$gitHelperStep = 'Invoke-AgentspaceGitHelperStep'
# Git's and gh's places on a host (I2), and the helper's two values on a host, in order. The second names
# gh by the path the step is given, with forward slashes; the (call) case holds that install.ps1 gives it
# the host's.
$hostGit = 'C:\Program Files\Git\cmd\git.exe'
$hostGh = 'C:\Program Files\GitHub CLI\gh.exe'
$helperKey = 'credential.https://github.com.helper'
$helperValues = @('', "!'C:/Program Files/GitHub CLI/gh.exe' auth git-credential")
# The three accounts of H6, but the running user: SYSTEM and Administrators.
$systemSid = 'S-1-5-18'
$administratorsSid = 'S-1-5-32-544'

# --- The parse tree ------------------------------------------------------------------------------------

function Get-WtGhAst {
  Assert-WtScriptExists -Path $sourcePath
  $tokens = $null
  $parseErrors = $null
  $ast = [System.Management.Automation.Language.Parser]::ParseFile($sourcePath, [ref]$tokens, [ref]$parseErrors)
  if (@($parseErrors).Count -gt 0) { throw ('install.ps1 does not parse: ' + $parseErrors[0].Message) }
  return $ast
}

# The definitions of the named functions and of every function of the script that they name, at any depth.
function Get-WtGhDefinitions {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string[]]$Names)
  $all = @($Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true))
  $found = [ordered]@{}
  $queue = [Collections.Generic.Queue[string]]::new()
  foreach ($n in $Names) { $queue.Enqueue($n) }
  while ($queue.Count -gt 0) {
    $name = $queue.Dequeue()
    if ($found.Contains($name.ToLowerInvariant())) { continue }
    $defs = @($all | Where-Object { $_.Name -ieq $name })
    if ($defs.Count -ne 1) { throw ('install.ps1 MUST define {0} exactly once, and defines it {1} times' -f $name, $defs.Count) }
    $found[$name.ToLowerInvariant()] = $defs[0]
    foreach ($command in $defs[0].FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true)) {
      $called = $command.GetCommandName()
      if ($null -ne $called -and @($all | Where-Object { $_.Name -ieq $called }).Count -gt 0) { $queue.Enqueue($called) }
    }
  }
  return @($found.Values)
}

# What a function and those it names reach of their own: one line a problem, none when what a caller
# passes is all they can reach (I4).
function Get-WtOwnReach {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string]$Function)
  $problems = @()
  foreach ($def in (Get-WtGhDefinitions -Ast $Ast -Names @($Function))) {
    $strings = @($def.FindAll({ param($n) $n -is [System.Management.Automation.Language.StringConstantExpressionAst] -or $n -is [System.Management.Automation.Language.ExpandableStringExpressionAst] }, $true))
    foreach ($s in $strings) {
      if ($s.Value -match '[A-Za-z]:\\' -or $s.Value -match '(?i)^HK(LM|CU):' -or $s.Value -match '(?i)^Machine$') { $problems += ($def.Name + ' names a path, a registry key or the machine''s scope') }
    }
    $code = ($def.Extent.Text -split "`n" | Where-Object { -not $_.TrimStart().StartsWith('#') }) -join "`n"
    foreach ($word in @('Microsoft.Win32.Registry', 'EnvironmentVariableTarget', 'setx', '$env:ProgramFiles', '$env:USERPROFILE', '$HOME')) {
      if ($code.IndexOf($word, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $problems += ($def.Name + ' names ' + $word) }
    }
    $bare = @($def.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -match '(?i)^(git|gh)(\.exe)?$' }, $true))
    if ($bare.Count -gt 0) { $problems += ($def.Name + ' starts git or gh by name') }
  }
  return @($problems | Sort-Object -Unique)
}

function Assert-WtGhIsolated {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string]$Function)
  $problems = @(Get-WtOwnReach -Ast $Ast -Function $Function)
  if ($problems.Count -gt 0) { throw ('{0} is not run, since it reaches the machine by itself: {1}' -f $Function, ($problems -join '; ')) }
}

# --- The driver ----------------------------------------------------------------------------------------

function ConvertTo-WtLiteral { param([AllowEmptyString()][string]$Text) return "'" + $Text.Replace("'", "''") + "'" }

# The one call of a command in the whole script.
function Get-WtGhCall {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string]$Function)
  $calls = @($Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq $Function }, $true))
  if ($calls.Count -ne 1) { throw ('install.ps1 MUST call {0} exactly once, and calls it {1} times' -f $Function, $calls.Count) }
  return $calls[0]
}

# The script's top-level statement that holds the call of a function, shown to hold nothing that acts but
# that call and the script's two writers: no other command and no method call outside a script block.
function Get-WtGhStatement {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string]$Function)
  $call = Get-WtGhCall -Ast $Ast -Function $Function
  $statement = @($Ast.EndBlock.Statements | Where-Object { $_.Extent.StartOffset -le $call.Extent.StartOffset -and $_.Extent.EndOffset -ge $call.Extent.EndOffset })
  if ($statement.Count -ne 1) { throw ('The call of {0} MUST be in the script''s top level' -f $Function) }
  $inBlock = {
    param($node)
    for ($p = $node.Parent; $null -ne $p; $p = $p.Parent) { if ($p -is [System.Management.Automation.Language.ScriptBlockExpressionAst]) { return $true } }
    return $false
  }
  $allowed = @($Function, 'Write-AgentspaceOut', 'Write-AgentspaceWarning')
  foreach ($c in $statement[0].FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true)) {
    if ($allowed -notcontains $c.GetCommandName()) { throw ('It is not run: the statement that calls {0} also runs another command' -f $Function) }
  }
  foreach ($m in $statement[0].FindAll({ param($n) $n -is [System.Management.Automation.Language.InvokeMemberExpressionAst] }, $true)) {
    if (-not (& $inBlock $m)) { throw ('It is not run: the statement that calls {0} also calls a method of its own' -f $Function) }
  }
  return $statement[0]
}

# The names of the variables a call is given as its first $Count arguments.
function Get-WtGhArgumentNames {
  param([Parameter(Mandatory)]$Call, [Parameter(Mandatory)][int]$Count)
  $elements = @($Call.CommandElements)
  if ($elements.Count -lt $Count + 1) { throw ('{0} MUST be given at least {1} arguments' -f $Call.GetCommandName(), $Count) }
  $names = @()
  for ($i = 1; $i -le $Count; $i++) {
    if ($elements[$i] -isnot [System.Management.Automation.Language.VariableExpressionAst]) { throw ('Argument {0} of {1} MUST be a variable' -f $i, $Call.GetCommandName()) }
    $names += $elements[$i].VariablePath.UserPath
  }
  return $names
}

# A driver: the named functions from the parse tree alone, $Setup, then the script's own statement.
function Get-WtGhDriver {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string[]]$Names, [Parameter(Mandatory)][string]$Setup, [Parameter(Mandatory)][string]$Statement, [hashtable]$Rename = @{})
  $defs = @(Get-WtGhDefinitions -Ast $Ast -Names $Names | ForEach-Object {
      $text = $_.Extent.Text
      if ($Rename.ContainsKey($_.Name)) { $text = ([regex]('(?i)^function\s+' + [regex]::Escape($_.Name))).Replace($text, ('function ' + $Rename[$_.Name])) }
      $text
    })
  return "`$ErrorActionPreference = 'Stop'`n`$ProgressPreference = 'SilentlyContinue'`n" +
    ($defs -join "`n`n") + "`n" + $Setup + "`n" + $Statement + "`nexit 0`n"
}

function Invoke-WtGhDriver {
  param([Parameter(Mandatory)][string]$Folder, [Parameter(Mandatory)][string]$Text, [hashtable]$Seam = @{})
  $driver = Join-Path $Folder 'driver.ps1'
  Write-WtText -TestHome $testHome -Path $driver -Text $Text
  return Invoke-WtScript -TestHome $testHome -ScriptPath $driver -Seam $Seam
}

# --- I1's case and checks --------------------------------------------------------------------------------

# A case: a throwaway profile, and the files that stand for the machine variable and count its sets.
function New-WtGhCase {
  $dir = New-WtCase -TestHome $testHome
  $agentProfile = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'profile')
  return [pscustomobject]@{
    Dir = $dir
    Profile = $agentProfile
    Folder = Join-Path $agentProfile '.config\agentspace\gh'
    Config = Join-Path $agentProfile '.config\agentspace\gh\config.yml'
    Hosts = Join-Path $agentProfile '.config\agentspace\gh\hosts.yml'
    Variable = Join-Path $dir 'variable'
    Sets = Join-Path $dir 'variable-sets'
    RuleWrites = Join-Path $dir 'rule-writes'
  }
}

function Invoke-WtFolderStep {
  param([Parameter(Mandatory)]$Case)
  $ast = Get-WtGhAst
  Assert-WtGhIsolated -Ast $ast -Function $ghFolderFunction
  $statement = Get-WtGhStatement -Ast $ast -Function $ghFolderFunction
  $profileName = @(Get-WtGhArgumentNames -Call (Get-WtGhCall -Ast $ast -Function $ghFolderFunction) -Count 1)[0]
  # The case's machine variable: a file, read and written by these two, each set counted in another.
  $read = '{ if (Test-Path -LiteralPath ' + (ConvertTo-WtLiteral $Case.Variable) + ') { [IO.File]::ReadAllText(' + (ConvertTo-WtLiteral $Case.Variable) + ') } else { $null } }'
  $set = '{ param($value) [IO.File]::WriteAllText(' + (ConvertTo-WtLiteral $Case.Variable) + ', [string]$value); [IO.File]::AppendAllText(' + (ConvertTo-WtLiteral $Case.Sets) + ", `"set``n`") }"
  $setup = '${' + $profileName + '} = ' + (ConvertTo-WtLiteral $Case.Profile) + "`n" +
    'function ' + $ghFolderFunction + ' { Invoke-WtRealGhFolder $args[0] ' + $read + ' ' + $set + " }`n" +
    # The real Set-Acl, each call counted in a file of the case's.
    'function Set-Acl { [IO.File]::AppendAllText(' + (ConvertTo-WtLiteral $Case.RuleWrites) + ", `"write``n`"); Microsoft.PowerShell.Security\Set-Acl @args }"
  $text = Get-WtGhDriver -Ast $ast -Names @($ghFolderFunction, 'Write-AgentspaceOut', 'Write-AgentspaceWarning') -Setup $setup -Statement $statement.Extent.Text -Rename @{ $ghFolderFunction = 'Invoke-WtRealGhFolder' }
  return Invoke-WtGhDriver -Folder $Case.Dir -Text $text
}

function Assert-WtStepDone {
  param([Parameter(Mandatory)]$Result)
  Assert-Wt ($Result.ExitCode -eq 0) ('The step MUST succeed. ' + (Format-WtRun $Result))
}

# H6's three rules on one path, explicit or inherited: inheritance off when -Protected, exactly the
# running user, SYSTEM and Administrators, each allowed full control.
function Assert-WtThreeRules {
  param([Parameter(Mandatory)][string]$Path, [switch]$Protected, [switch]$Inherited, [Parameter(Mandatory)][string]$What)
  $acl = Get-Acl -LiteralPath $Path
  if ($Protected) { Assert-Wt $acl.AreAccessRulesProtected ($What + ': inheritance MUST be off') }
  $rules = @($acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier]))
  Assert-Wt ($rules.Count -eq 3) ('{0}: MUST hold exactly three rules, and holds {1}' -f $What, $rules.Count)
  $me = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
  foreach ($pair in @(@($me, 'the running user'), @($systemSid, 'SYSTEM'), @($administratorsSid, 'Administrators'))) {
    $mine = @($rules | Where-Object { $_.IdentityReference.Value -eq $pair[0] })
    Assert-Wt ($mine.Count -eq 1) ('{0}: MUST hold one rule for {1}' -f $What, $pair[1])
    Assert-Wt ($mine[0].AccessControlType -eq 'Allow' -and $mine[0].FileSystemRights -eq [Security.AccessControl.FileSystemRights]::FullControl) ('{0}: {1} MUST be allowed full control' -f $What, $pair[1])
    if ($Inherited) { Assert-Wt $mine[0].IsInherited ('{0}: {1}''s rule MUST be inherited' -f $What, $pair[1]) }
  }
}

# --- I2's case and checks --------------------------------------------------------------------------------

$realGit = @(Get-Command git -CommandType Application -ErrorAction SilentlyContinue)[0].Source

# A case: a throwaway file that stands for Git's SYSTEM configuration, holding $Text, its last write time
# in the past, and a gh that is there.
function New-WtHelperCase {
  param([AllowEmptyString()][string]$Text = '')
  $dir = New-WtCase -TestHome $testHome
  $c = [pscustomobject]@{
    Dir = $dir
    System = Join-Path $dir 'gitconfig-system'
    Global = Join-Path $dir 'gitconfig-global'
    Gh = Join-Path $dir 'Program Files\GitHub CLI\gh.exe'
    Written = (Get-WtUnixNow) - 86400
  }
  Write-WtText -TestHome $testHome -Path $c.System -Text $Text -WrittenUnix $c.Written
  Write-WtText -TestHome $testHome -Path $c.Global -Text ''
  Write-WtText -TestHome $testHome -Path $c.Gh -Text 'a stand-in: only its being there is read'
  return $c
}

function Get-WtGitSeam {
  param([Parameter(Mandatory)]$Case)
  return @{ GIT_CONFIG_SYSTEM = $Case.System; GIT_CONFIG_GLOBAL = $Case.Global; GIT_CONFIG_NOSYSTEM = $null; GIT_CONFIG = $null; GIT_DIR = $null; GIT_CONFIG_COUNT = $null; GIT_CONFIG_PARAMETERS = $null; GIT_TERMINAL_PROMPT = '0' }
}

# The guard of every case that lets git write: in the case's environment, the SYSTEM configuration that
# git reads MUST be the throwaway file, shown by a key planted in a copy of it.
function Assert-WtGitRedirected {
  param([Parameter(Mandatory)]$Case)
  Assert-Wt (-not [string]::IsNullOrEmpty($realGit)) 'No git is on PATH for this test'
  $probe = Join-Path $Case.Dir 'gitconfig-probe'
  Write-WtText -TestHome $testHome -Path $probe -Text "[agentspacetest]`n`tmarker = redirected`n"
  $seam = Get-WtGitSeam -Case $Case
  $seam['GIT_CONFIG_SYSTEM'] = $probe
  $body = 'if ((& ' + (ConvertTo-WtLiteral $realGit) + ' config --system --get agentspacetest.marker) -cne ''redirected'') { exit 9 }'
  $r = Invoke-WtGhDriver -Folder $Case.Dir -Text ("`$ErrorActionPreference = 'Stop'`n" + $body + "`nexit 0`n") -Seam $seam
  Assert-Wt ($r.ExitCode -eq 0) 'git does not read GIT_CONFIG_SYSTEM as the SYSTEM configuration: nothing is written'
}

function Invoke-WtHelperStep {
  param([Parameter(Mandatory)]$Case, [string]$Git = '', [string]$Gh = '')
  if ($Git -eq '') { $Git = $realGit }
  if ($Gh -eq '') { $Gh = $Case.Gh }
  $ast = Get-WtGhAst
  Assert-WtGhIsolated -Ast $ast -Function $gitHelperFunction
  Assert-WtGitRedirected -Case $Case
  # The step's own function, which holds the call and its catch, and then the call that the install makes of it (#0649).
  $statement = Get-WtGhStatement -Ast $ast -Function $gitHelperFunction
  Assert-WtEqual $statement.Name $gitHelperStep 'The function that holds the one call of the helper''s step'
  $names = @(Get-WtGhArgumentNames -Call (Get-WtGhCall -Ast $ast -Function $gitHelperFunction) -Count 2)
  $setup = '${' + $names[0] + '} = ' + (ConvertTo-WtLiteral $Git) + "`n" + '${' + $names[1] + '} = ' + (ConvertTo-WtLiteral $Gh)
  $text = Get-WtGhDriver -Ast $ast -Names @($gitHelperFunction, 'Write-AgentspaceOut', 'Write-AgentspaceWarning') -Setup $setup -Statement ($statement.Extent.Text + "`n" + $gitHelperStep)
  return Invoke-WtGhDriver -Folder $Case.Dir -Text $text -Seam (Get-WtGitSeam -Case $Case)
}

# A key's values in the case's SYSTEM file, in order, read from that file alone. Joined with `|`, an
# empty value showing as nothing between two of them.
function Get-WtKeyValues {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$Key)
  $out = @(& $realGit config --file $Case.System --get-all $Key)
  return ('{0}:{1}' -f $out.Count, ($out -join '|'))
}

# The helper's two values for a gh at the path given.
function Get-WtHelperValues { param([Parameter(Mandatory)][string]$Gh) return @('', ("!'" + $Gh.Replace('\', '/') + "' auth git-credential")) }

function Assert-WtHelperValues {
  param([Parameter(Mandatory)]$Case)
  $values = @(Get-WtHelperValues -Gh $Case.Gh)
  $want = '{0}:{1}' -f $values.Count, ($values -join '|')
  Assert-WtEqual (Get-WtKeyValues -Case $Case -Key $helperKey) $want ('The values of ' + $helperKey + ', their count first, in order')
}

# A case's SYSTEM file MUST be as it was made: its bytes, and a write time no run has touched.
function Assert-WtNotWritten {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][AllowEmptyCollection()][byte[]]$Before)
  Assert-WtBytes -Actual (Read-WtBytes -Path $Case.System) -Expected $Before -What 'The SYSTEM configuration'
  $at = [DateTimeOffset]::new([IO.File]::GetLastWriteTimeUtc($Case.System)).ToUnixTimeSeconds()
  Assert-WtEqual $at $Case.Written 'The SYSTEM configuration''s last write time'
}

# The one Installed: line of a run, which MUST NOT hold the case's folders.
function Get-WtInstalledLine {
  param([Parameter(Mandatory)]$Result, [Parameter(Mandatory)]$Case)
  $lines = @(Get-WtLines -Text $Result.Stdout)
  Assert-Wt ($lines.Count -eq 1) ('The step MUST print one line, and prints {0}. {1}' -f $lines.Count, (Format-WtRun $Result))
  Assert-Wt ($lines[0].StartsWith('Installed: ', [StringComparison]::Ordinal)) ('The line MUST start Installed: . ' + (Format-WtRun $Result))
  foreach ($path in @($Case.Dir, $testHome.Root)) {
    Assert-Wt ($lines[0].IndexOf($path, [StringComparison]::OrdinalIgnoreCase) -lt 0) 'The line MUST NOT hold the profile path'
  }
  return $lines[0]
}

# A failure: one `install.ps1: warning: ` line on stderr, and the install goes on, so the run ends with 0.
function Assert-WtStepFailed {
  param([Parameter(Mandatory)]$Result)
  Assert-Wt ($Result.ExitCode -eq 0) ('A failure MUST NOT end the install. ' + (Format-WtRun $Result))
  $lines = @(Get-WtLines -Text $Result.Stderr)
  Assert-Wt ($lines.Count -eq 1 -and $lines[0].StartsWith('install.ps1: warning: ', [StringComparison]::Ordinal)) ('A failure MUST be one install.ps1: warning: line on stderr. ' + (Format-WtRun $Result))
  Assert-Wt (@(Get-WtLines -Text $Result.Stdout | Where-Object { $_.StartsWith('Installed: ') }).Count -eq 0) ('A failure MUST NOT report an install. ' + (Format-WtRun $Result))
}

# --- The machine's own, which no case may change -------------------------------------------------------

# The write time and size of the machine's Git SYSTEM configuration, by its file's own facts, and the
# machine variable's value. Neither is ever printed. They are looked at only on a machine with no agentspace
# folder: on a host its next install writes both when it likes, and this run, a plain user's, can write neither.
function Get-WtGitMark {
  $mark = 'absent'
  $programs = [Environment]::GetFolderPath('ProgramFiles')
  $file = if ($programs -ne '') { Join-Path $programs 'Git\etc\gitconfig' } else { '' }
  if ($file -ne '' -and (Test-Path -LiteralPath $file -PathType Leaf)) {
    $i = Get-Item -LiteralPath $file -Force
    $mark = '{0}|{1}' -f $i.LastWriteTimeUtc.Ticks, $i.Length
  }
  return ($mark, [string][Environment]::GetEnvironmentVariable('GH_CONFIG_DIR', 'Machine'))
}

try {
  Assert-Wt (Test-Path -LiteralPath $sourcePath -PathType Leaf) 'The script under test is missing: install.ps1'
  $realBefore = Get-WtRealMark
  $gitMarkBefore = @(Get-WtGitMark)

  # --- What the functions reach, and where the script calls them ---------------------------------------
  Test-WtCase 'Pin [W-OWNPATH]: gh''s folder step names no path, registry key or machine variable of its own (I4)' {
    $problems = @(Get-WtOwnReach -Ast (Get-WtGhAst) -Function $ghFolderFunction)
    Assert-WtEqual ($problems -join '; ') '' 'What the step reaches by itself'
  }
  Test-WtCase 'Pin [W-OWNPATH]: The credential helper''s step names no path, registry key or machine variable of its own (I4)' {
    $problems = @(Get-WtOwnReach -Ast (Get-WtGhAst) -Function $gitHelperFunction)
    Assert-WtEqual ($problems -join '; ') '' 'What the step reaches by itself'
  }
  Test-WtCase 'Call [W-ORDER]: install.ps1 calls each step once, the folder''s in -Only host before the sshd step, and the helper''s in -Only tools, which setup.ps1 starts once -Only host has ended (I1, I2)' {
    $ast = Get-WtGhAst
    $folderAt = (Get-WtGhCall -Ast $ast -Function $ghFolderFunction).Extent.StartOffset
    $helperCalls = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq $gitHelperStep }, $true) | Sort-Object { $_.Extent.StartOffset })
    Assert-WtEqual $helperCalls.Count 1 'Calls of the helper''s step in install.ps1'
    $tools = @($ast.EndBlock.Statements | Where-Object { $_ -is [System.Management.Automation.Language.IfStatementAst] -and $_.Clauses[0].Item1.Extent.Text -ceq '$only -eq ''tools''' })
    Assert-WtEqual $tools.Count 1 'The statements of install.ps1 that are -Only tools'
    $inTools = { param($At) $At -gt $tools[0].Extent.StartOffset -and $At -lt $tools[0].Extent.EndOffset }
    Assert-Wt (& $inTools $helperCalls[0].Extent.StartOffset) 'The helper''s step MUST be in -Only tools'
    Assert-Wt ($tools[0].Clauses[0].Item2.Statements[-1].Extent.Text -ceq 'exit 0') '-Only tools MUST end there'
    $sshd = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq 'Install-AgentspaceSshdConfig' }, $true) | Where-Object { $_.Extent.Text.Contains('$hostSshdConfig') })
    Assert-Wt ($sshd.Count -eq 1) 'install.ps1 MUST call the sshd step on the host''s file exactly once'
    Assert-Wt ($folderAt -gt $tools[0].Extent.EndOffset) 'The folder''s step MUST be in -Only host'
    Assert-Wt ($folderAt -lt $sshd[0].Extent.StartOffset) 'The folder''s step MUST come before the sshd step'
    $errors = $null
    $setup = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $resolvedDir 'setup.ps1'), [ref]$null, [ref]$errors)
    $rows = @($setup.FindAll({ param($n) $n -is [System.Management.Automation.Language.HashtableAst] -and $n.Extent.Text.Contains('Name = ''tools''') }, $true) | ForEach-Object { $_.SafeGetValue() } | Where-Object { $_.Name -ceq 'tools' })
    Assert-Wt ($rows.Count -eq 1 -and $rows[0].Arguments -ceq '-Only tools' -and $rows[0].After -ccontains 'install') 'setup.ps1 MUST start -Only tools once -Only host has ended'
  }
  Test-WtCase 'Call [W-PATHS]: install.ps1 gives the helper''s step Git''s and gh''s places on a host (I2)' {
    $ast = Get-WtGhAst
    $names = @(Get-WtGhArgumentNames -Call (Get-WtGhCall -Ast $ast -Function $gitHelperFunction) -Count 2)
    $want = @($hostGit, $hostGh)
    for ($i = 0; $i -lt 2; $i++) {
      $variable = $names[$i]
      $sets = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and $n.Left -is [System.Management.Automation.Language.VariableExpressionAst] -and $n.Left.VariablePath.UserPath -ieq $variable }, $true))
      Assert-Wt ($sets.Count -eq 1) ('install.ps1 MUST assign ${0} exactly once, and assigns it {1} times' -f $variable, $sets.Count)
      Assert-WtEqual $sets[0].Right.Extent.Text ("'" + $want[$i] + "'") ('Argument {0} of the helper''s step' -f ($i + 1))
    }
  }
  Test-WtCase 'Call [W-AGENT]: The folder is made in agent''s profile, as the PATH step finds it, and the variable is the machine''s GH_CONFIG_DIR (I1)' {
    $ast = Get-WtGhAst
    $call = Get-WtGhCall -Ast $ast -Function $ghFolderFunction
    Assert-WtEqual (@(Get-WtGhArgumentNames -Call $call -Count 1)[0]) 'agentProfile' 'The profile''s variable'
    $found = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and $n.Left.Extent.Text -ieq '$agentProfile' }, $true))
    Assert-Wt ($found.Count -gt 0 -and @($found | Where-Object { $_.Extent.StartOffset -gt $call.Extent.StartOffset }).Count -eq 0) '$agentProfile MUST be found before the step'
    $code = $call.Extent.Text
    Assert-Wt ($code -match "GetEnvironmentVariable\('GH_CONFIG_DIR',\s*'Machine'\)") 'The step MUST read the machine''s GH_CONFIG_DIR'
    Assert-Wt ($code -match "SetEnvironmentVariable\('GH_CONFIG_DIR',\s*\`$\w+,\s*'Machine'\)") 'The step MUST set the machine''s GH_CONFIG_DIR'
  }

  # --- I1: gh's folder, config.yml and GH_CONFIG_DIR ---------------------------------------------------
  Test-WtCase 'Folder [W-RULES]: It is made at <profile>\.config\agentspace\gh with inheritance off and exactly three rules' {
    $c = New-WtGhCase
    Assert-WtStepDone (Invoke-WtFolderStep -Case $c)
    Assert-Wt (Test-Path -LiteralPath $c.Folder -PathType Container) 'The folder MUST be made'
    Assert-WtThreeRules -Path $c.Folder -Protected -What 'The folder'
  }
  Test-WtCase 'Folder [W-INHERIT]: What is made in it takes the three rules' {
    $c = New-WtGhCase
    Assert-WtStepDone (Invoke-WtFolderStep -Case $c)
    $later = Join-Path $c.Folder 'later.txt'
    Write-WtText -TestHome $testHome -Path $later -Text 'x'
    Assert-WtThreeRules -Path $later -Inherited -What 'A file made in the folder later'
    Assert-WtThreeRules -Path $c.Config -What 'config.yml'
  }
  Test-WtCase 'Folder [W-EXISTING]: A folder that is there with other rules is put right' {
    $c = New-WtGhCase
    [void](New-WtFolder -TestHome $testHome -Path $c.Folder)
    $acl = Get-Acl -LiteralPath $c.Folder
    $users = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-545')
    $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($users, 'ReadAndExecute', 'ContainerInherit,ObjectInherit', 'None', 'Allow'))
    Set-Acl -LiteralPath $c.Folder -AclObject $acl
    Assert-Wt (-not (Get-Acl -LiteralPath $c.Folder).AreAccessRulesProtected) 'The case''s folder MUST start with inheritance on'
    Assert-WtStepDone (Invoke-WtFolderStep -Case $c)
    Assert-WtThreeRules -Path $c.Folder -Protected -What 'The folder'
  }
  Test-WtCase 'Folder [W-RULESONCE]: Rules that are right already are not written again, and rules that are not are' {
    $c = New-WtGhCase
    $writes = { @(Get-WtLines -Text (Read-WtText -Path $c.RuleWrites)).Count }
    Assert-WtStepDone (Invoke-WtFolderStep -Case $c)
    Assert-WtEqual (& $writes) 1 'The number of writes of the rules after the first run'
    Assert-WtStepDone (Invoke-WtFolderStep -Case $c)
    Assert-WtEqual (& $writes) 1 'The number of writes of the rules after a second run'
    Assert-WtThreeRules -Path $c.Folder -Protected -What 'The folder'
    # Inheritance on again, which the running user may write with no privilege.
    $acl = Get-Acl -LiteralPath $c.Folder
    $acl.SetAccessRuleProtection($false, $false)
    [System.IO.FileSystemAclExtensions]::SetAccessControl([System.IO.DirectoryInfo]::new($c.Folder), $acl)
    Assert-Wt (-not (Get-Acl -LiteralPath $c.Folder).AreAccessRulesProtected) 'The case MUST turn the folder''s inheritance on'
    Assert-WtStepDone (Invoke-WtFolderStep -Case $c)
    Assert-WtEqual (& $writes) 2 'The number of writes of the rules after they were changed'
    Assert-WtThreeRules -Path $c.Folder -Protected -What 'The folder, put right'
  }
  Test-WtCase 'Config [W-CONFIG]: config.yml is made with the one line version: "1" and an LF, and no byte order mark' {
    $c = New-WtGhCase
    Assert-WtStepDone (Invoke-WtFolderStep -Case $c)
    Assert-Wt (Test-Path -LiteralPath $c.Config -PathType Leaf) 'config.yml MUST be made'
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Config) -Expected $script:WtUtf8.GetBytes("version: `"1`"`n") -What 'config.yml'
  }
  Test-WtCase 'Config [W-CONFIGKEPT]: A config.yml that is there is kept byte for byte' {
    $c = New-WtGhCase
    $old = "version: `"1`"`r`npager: less`r`n"
    Write-WtText -TestHome $testHome -Path $c.Config -Text $old
    Assert-WtStepDone (Invoke-WtFolderStep -Case $c)
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Config) -Expected $script:WtUtf8.GetBytes($old) -What 'config.yml'
  }
  Test-WtCase 'Sign-in [W-NOHOSTS]: With none there, no hosts.yml is made' {
    $c = New-WtGhCase
    Assert-WtStepDone (Invoke-WtFolderStep -Case $c)
    Assert-WtEqual ((Get-WtNames -Path $c.Folder) -join ',') 'config.yml' 'The names in the folder'
  }
  Test-WtCase 'Sign-in [W-HOSTS]: A hosts.yml that is there is neither read, written nor removed' {
    $c = New-WtGhCase
    $written = (Get-WtUnixNow) - 86400
    $old = "github.com:`n    oauth_token: madeup-not-a-token`n    git_protocol: https`n"
    Write-WtText -TestHome $testHome -Path $c.Hosts -Text $old -WrittenUnix $written
    # Held with no sharing while the step runs: a step that reads, writes or deletes it fails.
    $held = [IO.File]::Open((Assert-ConformancePath -ConformanceHome $testHome -Path $c.Hosts), 'Open', 'Read', 'None')
    try { $r = Invoke-WtFolderStep -Case $c } finally { $held.Dispose() }
    Assert-WtStepDone $r
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Hosts) -Expected $script:WtUtf8.GetBytes($old) -What 'hosts.yml'
    Assert-WtEqual ([DateTimeOffset]::new([IO.File]::GetLastWriteTimeUtc($c.Hosts)).ToUnixTimeSeconds()) $written 'hosts.yml''s last write time'
    Assert-Wt (-not ($r.Stdout + $r.Stderr).Contains('madeup-not-a-token')) 'Nothing of hosts.yml MUST be printed'
  }
  Test-WtCase 'Variable [W-VARIABLE]: GH_CONFIG_DIR is set to the folder''s full path when it is missing or differs' {
    foreach ($before in @($null, 'another-folder')) {
      $c = New-WtGhCase
      if ($null -ne $before) { Write-WtText -TestHome $testHome -Path $c.Variable -Text $before }
      Assert-WtStepDone (Invoke-WtFolderStep -Case $c)
      Assert-Wt (Test-Path -LiteralPath $c.Variable) 'The variable MUST be set'
      Assert-WtEqual (Read-WtText -Path $c.Variable) $c.Folder 'The variable''s value'
      Assert-WtEqual (@(Get-WtLines -Text (Read-WtText -Path $c.Sets)).Count) 1 'The number of sets'
    }
  }
  Test-WtCase 'Variable [W-VARALWAYS]: A second run sets nothing and changes nothing' {
    $c = New-WtGhCase
    Assert-WtStepDone (Invoke-WtFolderStep -Case $c)
    $before = Get-WtSnapshot -Path $c.Profile
    $r = Invoke-WtFolderStep -Case $c
    Assert-WtStepDone $r
    Assert-WtEqual (@(Get-WtLines -Text (Read-WtText -Path $c.Sets)).Count) 1 'The number of sets after two runs'
    Assert-WtEqual (Get-WtSnapshot -Path $c.Profile) $before 'The profile'
    [void](Get-WtInstalledLine -Result $r -Case $c)
  }
  Test-WtCase 'Line [W-PROFILEPATH]: The folder''s step prints one Installed: line, without the profile path' {
    $c = New-WtGhCase
    $r = Invoke-WtFolderStep -Case $c
    Assert-WtStepDone $r
    [void](Get-WtInstalledLine -Result $r -Case $c)
  }
  Test-WtCase 'Failure [W-SWALLOW]: A folder that cannot be made is one warning line, and the install goes on' {
    $c = New-WtGhCase
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Profile '.config\agentspace') -Text 'a file where the folder would be'
    $r = Invoke-WtFolderStep -Case $c
    Assert-WtStepFailed $r
    Assert-Wt (-not (Test-Path -LiteralPath $c.Variable)) 'The variable MUST NOT be set to a folder that was not made'
  }

  # --- I2: Git's SYSTEM configuration ------------------------------------------------------------------
  Test-WtCase 'Helper [W-VALUES]: A SYSTEM file without the key gets exactly the two values, in order' {
    $c = New-WtHelperCase
    $r = Invoke-WtHelperStep -Case $c
    Assert-WtStepDone $r
    Assert-WtHelperValues -Case $c
    [void](Get-WtInstalledLine -Result $r -Case $c)
  }
  Test-WtCase 'Helper [W-REWRITE]: Already right, a second run writes nothing' {
    $c = New-WtHelperCase
    Assert-WtStepDone (Invoke-WtHelperStep -Case $c)
    Set-WtWritten -TestHome $testHome -Path $c.System -WrittenUnix $c.Written
    $before = Read-WtBytes -Path $c.System
    $r = Invoke-WtHelperStep -Case $c
    Assert-WtStepDone $r
    Assert-WtNotWritten -Case $c -Before $before
    [void](Get-WtInstalledLine -Result $r -Case $c)
  }
  Test-WtCase 'Helper [W-APPEND]: Wrong old values of the key are replaced, however many' {
    foreach ($old in @(
        "[credential `"https://github.com`"]`n`thelper = store`n",
        "[credential `"https://github.com`"]`n`thelper = `n`thelper = !gh auth git-credential`n",
        "[credential `"https://github.com`"]`n`thelper = store`n`thelper = cache`n`thelper = manager`n")) {
      $c = New-WtHelperCase -Text $old
      Assert-WtStepDone (Invoke-WtHelperStep -Case $c)
      Assert-WtHelperValues -Case $c
    }
  }
  Test-WtCase 'Helper [W-ORDERVALUES]: The two values in the wrong order, the second alone, and the two with a third, are put right' {
    foreach ($old in @('second,empty', 'second', 'empty,second,third')) {
      $c = New-WtHelperCase
      $second = @(Get-WtHelperValues -Gh $c.Gh)[1]
      $lines = @{ empty = 'helper = '; second = ('helper = ' + $second); third = 'helper = store' }
      $text = "[credential `"https://github.com`"]`n" + (@($old -split ',' | ForEach-Object { "`t" + $lines[$_] + "`n" }) -join '')
      Write-WtText -TestHome $testHome -Path $c.System -Text $text -WrittenUnix $c.Written
      Assert-WtStepDone (Invoke-WtHelperStep -Case $c)
      Assert-WtHelperValues -Case $c
    }
  }
  Test-WtCase 'Helper [W-OTHERKEYS]: Every other key of the SYSTEM file is left' {
    $old = "[core]`n`tautocrlf = true`n[credential]`n`thelper = manager`n" +
      "[credential `"https://example.com`"]`n`thelper = store`n" +
      "[credential `"https://github.com`"]`n`tusername = someone`n`thelper = store`n"
    $c = New-WtHelperCase -Text $old
    Assert-WtStepDone (Invoke-WtHelperStep -Case $c)
    Assert-WtHelperValues -Case $c
    Assert-WtEqual (Get-WtKeyValues -Case $c -Key 'core.autocrlf') '1:true' 'core.autocrlf'
    Assert-WtEqual (Get-WtKeyValues -Case $c -Key 'credential.helper') '1:manager' 'credential.helper'
    Assert-WtEqual (Get-WtKeyValues -Case $c -Key 'credential.https://example.com.helper') '1:store' 'The other host''s helper'
    Assert-WtEqual (Get-WtKeyValues -Case $c -Key 'credential.https://github.com.username') '1:someone' 'The same section''s other key'
  }
  foreach ($missing in @('git', 'gh')) {
    Test-WtCase "Helper [W-MISSING]: With $missing not there, one Installed: line says the next sync sets it, and nothing fails" {
      $c = New-WtHelperCase
      $before = Read-WtBytes -Path $c.System
      $absent = Join-Path $c.Dir 'not-there\absent.exe'
      if ($missing -eq 'git') { $r = Invoke-WtHelperStep -Case $c -Git $absent } else { $r = Invoke-WtHelperStep -Case $c -Gh $absent }
      Assert-WtStepDone $r
      $line = Get-WtInstalledLine -Result $r -Case $c
      Assert-Wt ($line -match '(?i)\bsync\b') 'The line MUST say that the next sync sets it'
      Assert-WtEqual $r.Stderr.Trim() '' 'Stderr'
      Assert-WtNotWritten -Case $c -Before $before
    }
  }
  Test-WtCase 'Helper [W-GITFAIL]: A git that fails is one warning line, and the install goes on' {
    $c = New-WtHelperCase
    $failing = Join-Path $c.Dir 'git-standin.cmd'
    Write-WtText -TestHome $testHome -Path $failing -Text "@echo off`r`n>&2 echo stand-in git failed`r`nexit /b 3`r`n"
    $before = Read-WtBytes -Path $c.System
    $r = Invoke-WtHelperStep -Case $c -Git $failing
    Assert-WtStepFailed $r
    Assert-WtNotWritten -Case $c -Before $before
  }

  # A git that does as the real one, but for `--add`, which fails; and one whose writes exit 0 and do
  # nothing. Each is a .cmd on Windows and a shell script elsewhere.
  $newGitStandIn = {
    param($Case, [string]$When, [int]$Exit)
    $cmd = "@echo off`r`necho %* | `"%SystemRoot%\System32\find.exe`" `"--$When`" >nul`r`nif not errorlevel 1 exit /b $Exit`r`n`"$realGit`" %*`r`n"
    $sh = "#!/bin/sh`ncase `" `$* `" in *`" --$When`"*) exit $Exit;; esac`nexec '$realGit' `"`$@`"`n"
    $path = Join-Path $Case.Dir ($IsWindows ? 'git-partly.cmd' : 'git-partly.sh')
    Write-WtText -TestHome $testHome -Path $path -Text ($IsWindows ? $cmd : $sh)
    if (-not $IsWindows) { & /bin/chmod +x $path }
    return $path
  }
  Test-WtCase 'Helper [W-HALFWRITTEN]: When the second value cannot be added, github.com is not left with an empty helper alone' {
    $c = New-WtHelperCase -Text "[credential]`n`thelper = manager`n"
    $git = & $newGitStandIn $c 'add' 3
    $r = Invoke-WtHelperStep -Case $c -Git $git
    Assert-WtStepFailed $r
    Assert-WtEqual (Get-WtKeyValues -Case $c -Key $helperKey) '0:' ('The values of ' + $helperKey)
    Assert-WtEqual (Get-WtKeyValues -Case $c -Key 'credential.helper') '1:manager' 'credential.helper'
  }
  Test-WtCase 'Helper [W-NOTHINGWRITTEN]: A git whose writes do nothing and exit 0 is a warning, never an Installed: line' {
    $c = New-WtHelperCase
    $before = Read-WtBytes -Path $c.System
    # Both writes name the key right after --replace-all or --add; reads name it after --get-all.
    $git = & $newGitStandIn $c 'replace-all' 0
    $text = [IO.File]::ReadAllText($git)
    Write-WtText -TestHome $testHome -Path $git -Text $(if ($IsWindows) { $text.Replace('"%SystemRoot%\System32\find.exe" "--replace-all"', '"%SystemRoot%\System32\findstr.exe" /c:"--replace-all" /c:"--add"') } else { $text.Replace('*" --replace-all"*)', '*" --replace-all"*|*" --add"*)') })
    if (-not $IsWindows) { & /bin/chmod +x $git }
    $r = Invoke-WtHelperStep -Case $c -Git $git
    Assert-WtStepFailed $r
    Assert-WtNotWritten -Case $c -Before $before
  }

  # Git asks a helper of the SYSTEM file that is named for every host, as Git for Windows names `manager`,
  # until the step's empty value for github.com drops it. A stand-in that marks its asking takes the place
  # of `manager`, which MUST NOT be started: it could answer with a real sign-in. Neither answer is printed.
  Test-WtCase 'Helper [W-NOTMANAGER]: A helper named for every host is not asked for github.com, and gh is' {
    $c = New-WtHelperCase
    $anyMark = Join-Path $c.Dir 'any-asked'
    $ghMark = Join-Path $c.Dir 'gh-asked'
    $anyHelper = Join-Path $c.Dir 'any-helper'
    Write-WtText -TestHome $testHome -Path $anyHelper -Text ("#!/bin/sh`necho asked >> '" + $anyMark.Replace('\', '/') + "'`nprintf 'username=any\npassword=made-up-any\n'`n")
    Write-WtText -TestHome $testHome -Path $c.Gh -Text ("#!/bin/sh`necho asked >> '" + $ghMark.Replace('\', '/') + "'`nprintf 'username=x-access-token\npassword=made-up-gh\n'`n")
    if (-not $IsWindows) { & /bin/chmod +x $anyHelper $c.Gh }
    Write-WtText -TestHome $testHome -Path $c.System -Text ("[credential]`n`thelper = !'" + $anyHelper.Replace('\', '/') + "'`n") -WrittenUnix $c.Written
    # What git's credentials for a host are: 21 gh's, 22 the other helper's, 8 for none.
    $fill = {
      param([string]$HostName)
      $body = @(
        '$ErrorActionPreference = "Stop"'
        ('$i = [Diagnostics.ProcessStartInfo]::new(' + (ConvertTo-WtLiteral $realGit) + ', "credential fill")')
        '$i.UseShellExecute = $false; $i.RedirectStandardInput = $true; $i.RedirectStandardOutput = $true; $i.RedirectStandardError = $true'
        '$p = [Diagnostics.Process]::Start($i)'
        ('$p.StandardInput.Write("protocol=https`nhost=' + $HostName + '`n`n"); $p.StandardInput.Close()')
        '$said = $p.StandardOutput.ReadToEnd(); $p.WaitForExit()'
        'if ($p.ExitCode -ne 0) { exit 8 }'
        'if ($said -match "(?m)^password=made-up-gh\r?$") { exit 21 }'
        'if ($said -match "(?m)^password=made-up-any\r?$") { exit 22 }'
        'exit 9') -join "`n"
      return (Invoke-WtGhDriver -Folder $c.Dir -Text $body -Seam (Get-WtGitSeam -Case $c)).ExitCode
    }
    Assert-WtGitRedirected -Case $c
    Assert-WtEqual (& $fill 'github.com') 22 'Before the step, the helper for every host answers for github.com (22)'
    Remove-Item -LiteralPath $anyMark -Force
    Assert-WtStepDone (Invoke-WtHelperStep -Case $c)
    Assert-WtEqual (& $fill 'github.com') 21 'After the step, gh answers for github.com (21)'
    Assert-Wt (-not (Test-Path -LiteralPath $anyMark)) 'The helper for every host MUST NOT be asked for github.com'
    Assert-Wt (Test-Path -LiteralPath $ghMark) 'gh MUST be asked for github.com'
    Remove-Item -LiteralPath $ghMark -Force
    Assert-WtEqual (& $fill 'example.com') 22 'After the step, the helper for every host still answers for another host (22)'
    Assert-Wt (-not (Test-Path -LiteralPath $ghMark)) 'gh MUST NOT be asked for another host'
  }

  # --- The install's warnings file (D138 S1, as on Linux) ----------------------------------------------
  # The script's own top-level statement that names $installWarnings, run with a throwaway folder in place
  # of $agentspaceDir, then its own two writers of stderr lines. setup.ps1 empties the file, which
  # test-agentspace-setup.ps1 shows.
  $runWarnings = {
    param($Dir)
    $ast = Get-WtGhAst
    $statements = @($ast.EndBlock.Statements | Where-Object { $_ -isnot [System.Management.Automation.Language.FunctionDefinitionAst] -and $_.Extent.Text.Contains('$installWarnings') } | ForEach-Object { $_.Extent.Text })
    Assert-WtEqual $statements.Count 1 'The top-level statements that name $installWarnings: no part MAY empty the file, since the parts beside it write there too'
    Assert-WtEqual $statements[0] '$installWarnings = Join-Path $agentspaceDir ''install-warnings''' 'The one statement'
    $lines = $statements + @(
      'Write-AgentspaceWarning "install.ps1: warning: one; the next sync tries again"'
      'Write-AgentspaceError "install.ps1: a failure that is no warning"'
      'Write-AgentspaceWarning "install.ps1: warning: two"')
    $text = Get-WtGhDriver -Ast $ast -Names @('Write-AgentspaceError', 'Write-AgentspaceWarning') -Setup ('$agentspaceDir = ' + (ConvertTo-WtLiteral $Dir)) -Statement ($lines -join "`n")
    $r = Invoke-WtGhDriver -Folder $Dir -Text $text
    Assert-WtEqual $r.ExitCode 0 'The exit code'
    Assert-WtEqual (@(Get-WtLines -Text $r.Stderr) -join '|') 'install.ps1: warning: one; the next sync tries again|install.ps1: a failure that is no warning|install.ps1: warning: two' 'Stderr'
  }
  Test-WtCase 'Warnings [W-WARNFILE]: A part adds its warning lines alone to the file, in order, after those of the parts beside it' {
    $dir = New-WtCase -TestHome $testHome
    $file = Join-Path $dir 'install-warnings'
    Write-WtText -TestHome $testHome -Path $file -Text "install.ps1: warning: of another part`n"
    & $runWarnings $dir
    Assert-WtEqual ([IO.File]::ReadAllText($file)) "install.ps1: warning: of another part`ninstall.ps1: warning: one; the next sync tries again`ninstall.ps1: warning: two`n" 'The warnings file'
  }
  Test-WtCase 'Warnings [W-WARNBLOCKED]: A file that cannot be written changes nothing else' {
    $dir = New-WtCase -TestHome $testHome
    [void](New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'install-warnings'))
    & $runWarnings $dir
  }

  # The function writes whatever it is given, so the script's text is what keeps the two apart.
  Test-WtCase 'Warnings [W-WARNSITES]: Every warning line of the script is written by Write-AgentspaceWarning, and no other line is' {
    $calls = @((Get-WtGhAst).FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and @('Write-AgentspaceOut', 'Write-AgentspaceError', 'Write-AgentspaceWarning') -contains $n.GetCommandName() }, $true))
    $inWriter = { param($n) for ($p = $n.Parent; $null -ne $p; $p = $p.Parent) { if ($p -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $p.Name -ieq 'Write-AgentspaceWarning') { return $true } } return $false }
    $warnings = 0
    foreach ($call in $calls) {
      if (& $inWriter $call) { continue }
      $isWarning = ($call.Extent.Text -match "^\S+ \(?'install\.ps1: warning: ")
      if ($isWarning) { $warnings++ }
      Assert-WtEqual ($call.GetCommandName() -ieq 'Write-AgentspaceWarning') $isWarning ('Line {0} written as a warning' -f $call.Extent.StartLineNumber)
    }
    Assert-WtEqual $warnings 6 'The warning lines: agentspace-forwards, gh''s folder, git''s helper, the CloudWatch agent, PowerShell 7 and a program started without a job object'
  }

  # --- Nothing of the machine's -------------------------------------------------------------------------
  $looksAtGit = $realBefore -ceq 'absent'
  Test-WtCase ('Machine: No function went to the machine''s agentspace folder' + $(if ($looksAtGit) { ', and its Git SYSTEM configuration and GH_CONFIG_DIR are as they were' })) {
    Assert-WtRealMarkUnchanged -Before $realBefore
    if (-not $looksAtGit) { return }
    $after = @(Get-WtGitMark)
    Assert-Wt ($after[0] -ceq $gitMarkBefore[0]) 'The machine''s Git SYSTEM configuration changed'
    Assert-Wt ($after[1] -ceq $gitMarkBefore[1]) 'The machine variable GH_CONFIG_DIR changed'
  }
} finally {
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
