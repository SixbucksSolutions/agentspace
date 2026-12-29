#Requires -Version 7
# RFC 2119 keywords; the capitals are load-bearing.
#
# The alias check of E1.4-T06-S03 (#0421, D149; carries #0418): no PowerShell function or filter in a
# script is named like an alias. An alias wins over a function, so a helper named `Rd` runs as
# `Remove-Item`: it deleted the laptop's gate files twice in 12 hours (#0406, #0418). Process tool, not
# product (D28).
#
#   pwsh -NoProfile -File scripts\check-alias-names.ps1 [-ListOnly | -RunningOnly] [<path> ...]
#   pwsh -NoProfile -File scripts\check-alias-names.ps1 -SelfCheck
#   pwsh -NoProfile -File scripts\check-alias-names.ps1 -Capture
#
#   <path>        A .ps1 file, or a folder whose .ps1 files are checked, folders named .git and target
#                 skipped. With no path, every .ps1 file the repository tracks (`git ls-files '*.ps1'`
#                 from the repository root, so a git repository is needed: an extracted `git archive`
#                 MUST be `git init` and `git add -A` first). A dev lead SHOULD run it on a subagent's
#                 own scripts before they run, and every script of a run MUST pass before it runs.
#   -ListOnly     Compare against the committed list alone, leaving out the running pwsh's aliases. It
#                 shows the list catches a name, such as `ls`, that the running pwsh lacks (Linux).
#   -RunningOnly  Compare against the running pwsh's `Get-Alias` alone, leaving out the committed list.
#   -SelfCheck    On Windows, compare the committed list with the names and commands a child
#                 `pwsh -NoProfile` prints from `Get-Alias` after it imports every module under
#                 `$PSHOME\Modules` (the capture below), and print each extra name (in the list, not in
#                 pwsh), each missing name (in pwsh, not in the list) and each changed name (in both, with a
#                 different command): names are compared without regard to case, commands exactly. Exit 0
#                 when the two are equal, 1 when they differ, 2 off Windows, where it compares nothing, or
#                 when either side could not be read, or when a module could not be imported (the line names
#                 the module and the list is not compared).
#   -Capture      Print the capture, one `name<TAB>command` line for each alias, sorted by name without
#                 regard to case: the lines `windows-pwsh-aliases.txt` holds below its header. It reads
#                 nothing from the list. Exit 0, or 2 off Windows, where it captures nothing, or when a
#                 module could not be imported or the child's lines could not be read.
#
# The capture (how the committed list is taken, and what -SelfCheck compares it with): a child
# `pwsh -NoProfile -NonInteractive` runs
#   Get-ChildItem -LiteralPath (Join-Path $PSHOME 'Modules') -Directory | Sort-Object Name |
#     ForEach-Object { Import-Module -Name $_.FullName -ErrorAction Stop }; Get-Alias
# on Windows, so every module that ships with pwsh has added its aliases before they are read. On pwsh
# 7.6.10 and 7.7.1 that is 165 names: 135 in a fresh session and 30 more that Microsoft.PowerShell.Management,
# CimCmdlets, Microsoft.PowerShell.PSResourceGet and PowerShellGet add once they are imported (a first
# list, taken before any module loaded, missed all 30). The list is therefore a superset of the built-in
# aliases D149 N1 names, and a name an imported module adds is caught too. A module that fails to import
# fails the capture and the self-check by its name, and never leaves a shorter list. The capture's and
# -SelfCheck's child imports every $PSHOME module, which may create an empty
# `Documents\PowerShell\Scripts\InstalledScriptInfos` folder under the profile (PowerShellGet) and the files
# pwsh's own startup writes; it reads nothing else of the profile and prints no path.
#
# Which names are aliases: the union of the running pwsh's `Get-Alias` and `windows-pwsh-aliases.txt`
# beside this script, the capture taken on the laptop (its header names the pwsh version and how it was
# taken). Linux pwsh lacks many of the Windows aliases (`rm`, `ls`, `cp`, `mv`, `cat`, `sort`, `kill`,
# `ps` and `sleep` among them), so the running pwsh alone misses them on a Linux host. The list is read
# from the repository and from nowhere else. Names are compared without regard to case. A damaged list
# fails the run (exit 2, naming the line's number and never its text): every line of it but a comment
# MUST be a name with no whitespace, a tab and a command, a name MUST NOT repeat, and the `# Names: <n>`
# line MUST give the number of names.
#
# How it finds functions: PowerShell's own parser (System.Management.Automation.Language.Parser.ParseFile).
# Every FunctionDefinitionAst is read, which covers `function` and `filter`, nested definitions (a
# `function` written inside a class method's body included), and the global:, script:, local: and
# private: scopes (the prefix is stripped before the compare). A class method is not a function and is
# skipped (the parser gives it a FunctionDefinitionAst whose parent is a FunctionMemberAst). A function
# defined through the function: drive is read too (D165 R6), since an alias wins over it as well:
#   - A Set-Item or New-Item command (by either name or its alias, `si` or `ni`, without regard to case)
#     whose path, its first positional argument or the value of -Path or -LiteralPath (by its full name,
#     an alias of it such as -PSPath, or a prefix that names it alone), is a constant string `function:<name>`,
#     `function:\<name>` or `function:/<name>`, the drive's name compared without regard to case, such as
#     `Set-Item function:x { }` or `New-Item -Path function:x -Value { }`. A New-Item whose path is the drive
#     alone (`function:` or `function:\`) takes the name from a constant -Name.
#   - An assignment to a variable on the drive, `${function:x} = { }` or `$function:x = { }`, a type
#     constraint on it included.
# A scope after the drive (`function:global:x`) is stripped as above. Each such definition is counted among
# the functions found, and a hit is printed at the command's or the assignment's own line. Nothing is run.
#
# What it does not see, and a dev lead MUST NOT take a pass as a claim about these:
#   - A function written inside a string, such as a here-string a script writes to another file: the
#     check reads the file that defines it.
#   - A function: drive definition whose path or name is not a constant string, such as
#     `Set-Item -Path $p -Value { }` or `Set-Item "function:$n" { }`, or one given through splatting: it
#     cannot be read without running the script. Nor one made from text at run time, such as through
#     `Invoke-Expression`, or by another command on the drive, such as `Set-Content`, `Copy-Item` or
#     `Rename-Item`.
#   - A function: drive definition in a form the reading above does not take apart, though its path is a
#     constant: a path given as an array (`Set-Item -Path function:rd, function:ls { }`), a path after the
#     end-of-parameters marker (`Set-Item -- function:rd { }`, which PowerShell 7 binds as the path), or a
#     drive variable inside a multiple assignment (`$a, ${function:rd} = 1, { }`).
#   - PowerShell embedded in a file that is not a .ps1, such as a script block in a .cmd, a .sh, a .md
#     or a .json: only .ps1 files are read.
#
# Output: one line for each hit, `<path>:<line>: <name> is an alias of <what>`, never the file's text.
# <path> is relative to the repository root for a file under it, and else, for a path argument outside
# it, the file's name, or for a folder argument `(folder)/` then the file's place under it
# (`(folder)/sub/x.ps1`; the folder's own name is never printed, since it can be the home folder): never a
# full path, which holds the Windows user name. A folder argument that is an ancestor of the home folder
# (such as C:\Users) prints paths below it that can hold the user name, so a folder argument SHOULD be the
# scripts' own folder. A file that does not
# parse is reported as `<path>:<line>: does not parse` (the first error's line, never its text). Then
# three count lines.
#
# Exit codes: 0 when nothing hit and every file parsed; 1 when any hit and every file parsed; 2 when no
# file was checked (a check that read nothing is never a pass), when any file did not parse or could not
# be read (2 wins over 1, and the hits are still printed), when a path argument does not exist or could
# not be read (a dangling junction, say), when git cannot list the files, or when the list cannot be
# read. -SelfCheck's and -Capture's own codes are above.
param(
  [Parameter(ValueFromRemainingArguments)][string[]]$Path,
  [switch]$SelfCheck,
  [switch]$Capture,
  [switch]$ListOnly,
  [switch]$RunningOnly
)
$ErrorActionPreference = 'Stop'

$prefix = 'check-alias-names:'
$repoRoot = [IO.Path]::GetFullPath((Split-Path -Parent $PSScriptRoot))
$listFile = Join-Path $PSScriptRoot 'windows-pwsh-aliases.txt'
# The platform test of -Capture and -SelfCheck, held in one variable so the test can run a copy of this script
# with it set to $false and see the refusal on Windows too ($IsWindows is read-only).
$onWindows = $IsWindows

# The script the capture's child runs. A module that fails to import prints its name, never the error
# (which can hold a path), and ends the child with 3.
$captureScript = @'
$ErrorActionPreference = 'Stop'
$WarningPreference = 'SilentlyContinue'
$ProgressPreference = 'SilentlyContinue'
foreach ($m in (Get-ChildItem -LiteralPath (Join-Path $PSHOME 'Modules') -Directory | Sort-Object Name)) {
  try { Import-Module -Name $m.FullName -ErrorAction Stop }
  catch { "MODULE-FAILED`t$($m.Name)"; exit 3 }
}
Get-Alias | ForEach-Object { "$($_.Name)`t$($_.Definition)" }
'@

# Reads the committed list. Returns an object with Table (a case-insensitive name -> command table, or
# $null) and Error (a fixed line, or $null). No message of an exception is printed: it can hold a path,
# and a damaged line is named by its number, never by its text.
function Read-AliasList([string]$File) {
  $table = [System.Collections.Generic.Dictionary[string, string]]::new([StringComparer]::OrdinalIgnoreCase)
  try { $lines = [IO.File]::ReadAllLines($File) }
  catch { return [pscustomobject]@{ Table = $null; Error = 'The committed list could not be read.' } }
  $declared = -1
  $number = 0
  foreach ($line in $lines) {
    $number++
    $text = $line.TrimEnd("`r")
    if ($text.Length -eq 0) { continue }
    if ($text.StartsWith('#')) {
      if ($text -match '^# Names: (\d+)\s*$') { $declared = [int]$Matches[1] }
      continue
    }
    $cells = $text.Split("`t")
    if ($cells.Count -ne 2 -or [string]::IsNullOrWhiteSpace($cells[0]) -or [string]::IsNullOrWhiteSpace($cells[1]) -or $cells[0] -match '\s') {
      return [pscustomobject]@{ Table = $null; Error = "Line $number of the committed list is damaged: it MUST be a name, a tab and a command." }
    }
    if ($table.ContainsKey($cells[0])) {
      return [pscustomobject]@{ Table = $null; Error = "Line $number of the committed list repeats a name." }
    }
    $table[$cells[0]] = $cells[1]
  }
  if ($table.Count -eq 0) { return [pscustomobject]@{ Table = $null; Error = 'The committed list holds no name.' } }
  if ($declared -lt 0) { return [pscustomobject]@{ Table = $null; Error = "The committed list has no '# Names: <n>' line." } }
  if ($declared -ne $table.Count) {
    return [pscustomobject]@{ Table = $null; Error = "The committed list holds $($table.Count) names and its '# Names:' line says $declared." }
  }
  return [pscustomobject]@{ Table = $table; Error = $null }
}

# Takes the capture: a child pwsh imports every module under $PSHOME\Modules, then prints Get-Alias.
# Returns an object with Table (name -> command, deduplicated without regard to case, or $null) and Error
# (a fixed line, or $null). A module that fails to import is named; no path or exception text is printed.
function Get-LiveAliases {
  $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($captureScript))
  try {
    $printed = @(& ([Environment]::ProcessPath) -NoProfile -NonInteractive -EncodedCommand $encoded 2>$null)
    $code = $LASTEXITCODE
  } catch {
    return [pscustomobject]@{ Table = $null; Error = "The running pwsh's aliases could not be read." }
  }
  $table = [System.Collections.Generic.Dictionary[string, string]]::new([StringComparer]::OrdinalIgnoreCase)
  foreach ($raw in $printed) {
    $text = ([string]$raw).TrimEnd("`r")
    if ($text.Length -eq 0) { continue }
    $cells = $text.Split("`t")
    if ($cells.Count -eq 2 -and $cells[0] -ceq 'MODULE-FAILED') {
      if ($cells[1] -match '^[A-Za-z0-9._-]+$') {
        return [pscustomobject]@{ Table = $null; Error = "The module $($cells[1]) could not be imported, so the aliases were not read." }
      }
      return [pscustomobject]@{ Table = $null; Error = 'A module could not be imported, so the aliases were not read.' }
    }
    if ($cells.Count -ne 2 -or [string]::IsNullOrWhiteSpace($cells[0]) -or [string]::IsNullOrWhiteSpace($cells[1]) -or $cells[0] -match '\s') {
      return [pscustomobject]@{ Table = $null; Error = "The running pwsh's aliases could not be read: a line it printed was not a name and a command." }
    }
    if (-not $table.ContainsKey($cells[0])) { $table[$cells[0]] = $cells[1] }
  }
  if ($code -ne 0) { return [pscustomobject]@{ Table = $null; Error = "The running pwsh's aliases could not be read." } }
  if ($table.Count -eq 0) { return [pscustomobject]@{ Table = $null; Error = 'The running pwsh printed no alias.' } }
  return [pscustomobject]@{ Table = $table; Error = $null }
}

if ($Capture) {
  if ($Path -or $ListOnly -or $RunningOnly -or $SelfCheck) {
    "$prefix -Capture takes no path and no other switch."
    exit 2
  }
  if (-not $onWindows) {
    "$prefix -Capture is Windows-only here, so nothing was captured."
    exit 2
  }
  $live = Get-LiveAliases
  if ($null -ne $live.Error) {
    "$prefix $($live.Error)"
    exit 2
  }
  $names = [string[]]@($live.Table.Keys)
  [Array]::Sort($names, [StringComparer]::OrdinalIgnoreCase)
  foreach ($n in $names) { "$n`t$($live.Table[$n])" }
  exit 0
}

if ($SelfCheck) {
  if ($Path -or $ListOnly -or $RunningOnly) {
    "$prefix -SelfCheck takes no path and no other switch."
    exit 2
  }
  if (-not $onWindows) {
    "$prefix -SelfCheck is Windows-only here, so nothing was compared."
    exit 2
  }
  $committed = Read-AliasList $listFile
  if ($null -ne $committed.Error) {
    "$prefix $($committed.Error)"
    exit 2
  }
  $live = Get-LiveAliases
  if ($null -ne $live.Error) {
    "$prefix $($live.Error)"
    exit 2
  }
  $extra = @($committed.Table.Keys | Where-Object { -not $live.Table.ContainsKey($_) } | Sort-Object)
  $missing = @($live.Table.Keys | Where-Object { -not $committed.Table.ContainsKey($_) } | Sort-Object)
  $changed = @($committed.Table.Keys | Where-Object { $live.Table.ContainsKey($_) -and -not [string]::Equals($live.Table[$_], $committed.Table[$_], [System.StringComparison]::Ordinal) } | Sort-Object)
  foreach ($n in $extra) { "$prefix extra in the list: $n" }
  foreach ($n in $missing) { "$prefix missing from the list: $n" }
  foreach ($n in $changed) { "$prefix changed: $n" }
  "$prefix The list holds $($committed.Table.Count) names and the capture $($live.Table.Count); $($extra.Count) extra, $($missing.Count) missing, $($changed.Count) changed."
  if ($extra.Count -eq 0 -and $missing.Count -eq 0 -and $changed.Count -eq 0) { exit 0 }
  exit 1
}

if ($ListOnly -and $RunningOnly) {
  "$prefix -ListOnly and -RunningOnly cannot be given together."
  exit 2
}

# The alias names, each with what it resolves to.
$aliases = [System.Collections.Generic.Dictionary[string, string]]::new([StringComparer]::OrdinalIgnoreCase)
$fromRunning = 0
$fromList = 0
if (-not $ListOnly) {
  foreach ($a in Get-Alias) {
    if (-not $aliases.ContainsKey($a.Name)) { $aliases[$a.Name] = [string]$a.Definition; $fromRunning++ }
  }
}
if (-not $RunningOnly) {
  $committed = Read-AliasList $listFile
  if ($null -ne $committed.Error) {
    "$prefix $($committed.Error)"
    exit 2
  }
  foreach ($k in $committed.Table.Keys) {
    if (-not $aliases.ContainsKey($k)) { $aliases[$k] = $committed.Table[$k]; $fromList++ }
  }
}
if ($aliases.Count -eq 0) {
  "$prefix No alias name was loaded."
  exit 2
}

# The files to check: a path to read and the name to print for it.
$targets = [System.Collections.Generic.List[object]]::new()

# A path relative to the repository root, with `/` separators, or $null when the path is outside it.
function Get-RepoRelative([string]$Full) {
  $rel = [IO.Path]::GetRelativePath($repoRoot, $Full)
  if ([IO.Path]::IsPathRooted($rel) -or $rel -eq '..' -or $rel.StartsWith('..' + [IO.Path]::DirectorySeparatorChar) -or $rel.StartsWith('../')) { return $null }
  return $rel.Replace('\', '/')
}

if (-not $Path) {
  try {
    $tracked = @(& git -C $repoRoot -c core.quotepath=off ls-files '*.ps1' 2>$null)
    if ($LASTEXITCODE -ne 0) { throw 'git failed' }
  } catch {
    "$prefix git could not list the tracked .ps1 files here, so give a path or run it in a git repository."
    exit 2
  }
  foreach ($t in ($tracked | Sort-Object)) {
    if ([string]::IsNullOrWhiteSpace($t)) { continue }
    $targets.Add([pscustomobject]@{ Full = (Join-Path $repoRoot $t); Shown = $t })
  }
} else {
  $missingArgs = 0
  $unreadArgs = 0
  foreach ($p in $Path) {
    # Any error on the way to a path's files is counted, never printed: its text holds the path.
    try {
      if ([string]::IsNullOrWhiteSpace($p) -or -not (Test-Path -LiteralPath $p)) { $missingArgs++; continue }
      $full = [IO.Path]::GetFullPath((Resolve-Path -LiteralPath $p).ProviderPath)
      if (Test-Path -LiteralPath $full -PathType Container) {
        foreach ($f in (Get-ChildItem -LiteralPath $full -Recurse -File -Filter '*.ps1' | Sort-Object FullName)) {
          $below = [IO.Path]::GetRelativePath($full, $f.FullName).Replace('\', '/')
          if (@($below.Split('/') | Select-Object -SkipLast 1 | Where-Object { $_ -eq '.git' -or $_ -eq 'target' }).Count -gt 0) { continue }
          $inRepo = Get-RepoRelative $f.FullName
          $shown = if ($null -ne $inRepo) { $inRepo } else { "(folder)/$below" }
          $targets.Add([pscustomobject]@{ Full = $f.FullName; Shown = $shown })
        }
      } else {
        $inRepo = Get-RepoRelative $full
        $shown = if ($null -ne $inRepo) { $inRepo } else { [IO.Path]::GetFileName($full) }
        $targets.Add([pscustomobject]@{ Full = $full; Shown = $shown })
      }
    } catch {
      $unreadArgs++
    }
  }
  if ($missingArgs -gt 0) { "$prefix $missingArgs path argument(s) do not exist." }
  if ($unreadArgs -gt 0) { "$prefix $unreadArgs path argument(s) could not be read." }
  if ($missingArgs -gt 0 -or $unreadArgs -gt 0) { exit 2 }
}
if ($targets.Count -eq 0) {
  "$prefix No .ps1 file was found to check."
  exit 2
}

$scopePrefix = [regex]::new('^(global|script|local|private):', 'IgnoreCase')

# The function: drive (D165 R6). A path on it is `function:`, then an optional `\` or `/`, then the name with
# an optional scope; the drive's name is compared without regard to case.
$functionDrivePath = [regex]::new('^function:[\\/]?(.*)$', 'IgnoreCase')
# The commands that define a function through the drive, by the name or alias a script calls them by, a module
# qualifier (`Microsoft.PowerShell.Management\`) stripped first.
$driveCommands = @{ 'set-item' = 'Set-Item'; 'si' = 'Set-Item'; 'new-item' = 'New-Item'; 'ni' = 'New-Item' }
# Each command's parameters, so that a typed name or an unambiguous prefix of one resolves to its parameter,
# and the switches among them, which take no value. Path is each one's first positional parameter.
$commonParameters = @('Verbose', 'Debug', 'ErrorAction', 'WarningAction', 'InformationAction', 'ProgressAction',
  'ErrorVariable', 'WarningVariable', 'InformationVariable', 'OutVariable', 'OutBuffer', 'PipelineVariable', 'WhatIf', 'Confirm')
$driveParameters = @{
  'Set-Item' = @('Path', 'LiteralPath', 'Value', 'Force', 'PassThru', 'Filter', 'Include', 'Exclude', 'Credential', 'Options') + $commonParameters
  'New-Item' = @('Path', 'Name', 'ItemType', 'Value', 'Force', 'Credential', 'Options') + $commonParameters
}
$parameterAliases = @{
  'pspath' = 'LiteralPath'; 'lp' = 'LiteralPath'; 'type' = 'ItemType'; 'vb' = 'Verbose'; 'db' = 'Debug'; 'ea' = 'ErrorAction'
  'wa' = 'WarningAction'; 'infa' = 'InformationAction'; 'proga' = 'ProgressAction'; 'ev' = 'ErrorVariable'
  'wv' = 'WarningVariable'; 'iv' = 'InformationVariable'; 'ov' = 'OutVariable'; 'ob' = 'OutBuffer'; 'pv' = 'PipelineVariable'
  'wi' = 'WhatIf'; 'cf' = 'Confirm'
}
$switchParameters = @('Verbose', 'Debug', 'WhatIf', 'Confirm', 'Force', 'PassThru')

# The parameter a typed name resolves to for a command: its full name, an alias, or a prefix of exactly one of
# its parameters; else $null.
function Resolve-DriveParameter([string]$Command, [string]$Typed) {
  $all = $driveParameters[$Command]
  foreach ($p in $all) { if ([string]::Equals($p, $Typed, [StringComparison]::OrdinalIgnoreCase)) { return $p } }
  if ($parameterAliases.ContainsKey($Typed) -and $all -contains $parameterAliases[$Typed]) { return $parameterAliases[$Typed] }
  $matching = @($all | Where-Object { $_.StartsWith($Typed, [StringComparison]::OrdinalIgnoreCase) })
  if ($Typed.Length -gt 0 -and $matching.Count -eq 1) { return $matching[0] }
  return $null
}

# The text of an argument when it is a constant string, else $null: a variable or an expandable string with
# a variable in it cannot be read without running the script.
function Get-ConstantText($Element) {
  if ($Element -is [System.Management.Automation.Language.StringConstantExpressionAst]) { return $Element.Value }
  if ($Element -is [System.Management.Automation.Language.ExpandableStringExpressionAst] -and $Element.NestedExpressions.Count -eq 0) { return $Element.Value }
  return $null
}

# The function name a Set-Item or New-Item command defines on the function: drive, or $null when it defines
# none that can be read: the path, positional or by -Path or -LiteralPath, MUST be a constant on the drive,
# and New-Item takes the name from a constant -Name when the path names the drive alone.
function Get-DriveCommandName([System.Management.Automation.Language.CommandAst]$Cmd) {
  $called = $Cmd.GetCommandName()
  if ([string]::IsNullOrEmpty($called)) { return $null }
  $called = $called.Substring($called.LastIndexOf('\') + 1)
  if (-not $driveCommands.ContainsKey($called.ToLowerInvariant())) { return $null }
  $command = $driveCommands[$called.ToLowerInvariant()]
  $values = @{}
  $positional = [System.Collections.Generic.List[object]]::new()
  $elements = $Cmd.CommandElements
  $i = 1
  while ($i -lt $elements.Count) {
    $e = $elements[$i]
    if ($e -is [System.Management.Automation.Language.CommandParameterAst]) {
      $param = Resolve-DriveParameter $command $e.ParameterName
      if ($null -ne $e.Argument) {
        if ($null -ne $param) { $values[$param] = $e.Argument }
      } elseif ($null -eq $param -or $switchParameters -notcontains $param) {
        # A parameter that takes a value, or one that does not resolve, takes the next element as its value.
        if ($i + 1 -lt $elements.Count) {
          if ($null -ne $param) { $values[$param] = $elements[$i + 1] }
          $i++
        }
      }
    } else {
      $positional.Add($e)
    }
    $i++
  }
  $pathElement = if ($values.ContainsKey('Path')) { $values['Path'] }
    elseif ($values.ContainsKey('LiteralPath')) { $values['LiteralPath'] }
    elseif ($positional.Count -gt 0) { $positional[0] }
    else { $null }
  if ($null -eq $pathElement) { return $null }
  $pathText = Get-ConstantText $pathElement
  if ($null -eq $pathText) { return $null }
  $m = $functionDrivePath.Match($pathText)
  if (-not $m.Success) { return $null }
  $name = $scopePrefix.Replace($m.Groups[1].Value, '')
  if ($name.Length -eq 0 -and $command -eq 'New-Item' -and $values.ContainsKey('Name')) {
    $nameText = Get-ConstantText $values['Name']
    if ($null -ne $nameText) { $name = $scopePrefix.Replace($nameText, '') }
  }
  if ($name.Length -eq 0) { return $null }
  return $name
}

# The function name an assignment to a function: drive variable defines (`${function:x} = { }` or
# `$function:x = { }`, a type constraint on it included), or $null.
function Get-DriveAssignmentName([System.Management.Automation.Language.AssignmentStatementAst]$Assign) {
  $left = $Assign.Left
  while ($left -is [System.Management.Automation.Language.AttributedExpressionAst]) { $left = $left.Child }
  if ($left -isnot [System.Management.Automation.Language.VariableExpressionAst]) { return $null }
  $m = $functionDrivePath.Match($left.VariablePath.UserPath)
  if (-not $m.Success) { return $null }
  $name = $scopePrefix.Replace($m.Groups[1].Value, '')
  if ($name.Length -eq 0) { return $null }
  return $name
}

$checked = 0
$functions = 0
$hits = 0
$unparsed = 0
foreach ($t in $targets) {
  $checked++
  $tokens = $null
  $errors = $null
  try {
    $ast = [System.Management.Automation.Language.Parser]::ParseFile($t.Full, [ref]$tokens, [ref]$errors)
  } catch {
    "$($t.Shown):1: could not be read"
    $unparsed++
    continue
  }
  if ($errors.Count -gt 0) {
    "$($t.Shown):$($errors[0].Extent.StartLineNumber): does not parse"
    $unparsed++
    continue
  }
  # Every definition, by keyword or through the function: drive, as its name and line, in the file's order.
  $found = [System.Collections.Generic.List[object]]::new()
  $nodes = $ast.FindAll({ param($node)
      $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -or
      $node -is [System.Management.Automation.Language.CommandAst] -or
      $node -is [System.Management.Automation.Language.AssignmentStatementAst] }, $true)
  foreach ($d in $nodes) {
    $name = $null
    if ($d -is [System.Management.Automation.Language.FunctionDefinitionAst]) {
      # A class method is not a function: the parser hands it a FunctionDefinitionAst under a FunctionMemberAst.
      if ($d.Parent -is [System.Management.Automation.Language.FunctionMemberAst]) { continue }
      $name = $scopePrefix.Replace($d.Name, '')
    } elseif ($d -is [System.Management.Automation.Language.CommandAst]) {
      $name = Get-DriveCommandName $d
    } else {
      $name = Get-DriveAssignmentName $d
    }
    if ($null -eq $name) { continue }
    $found.Add([pscustomobject]@{ Name = $name; Line = $d.Extent.StartLineNumber; Offset = $d.Extent.StartOffset })
  }
  foreach ($f in ($found | Sort-Object Offset)) {
    $functions++
    if ($aliases.ContainsKey($f.Name)) {
      "$($t.Shown):$($f.Line): $($f.Name) is an alias of $($aliases[$f.Name])"
      $hits++
    }
  }
}

$source = if ($ListOnly) { 'the committed list alone' } elseif ($RunningOnly) { 'the running pwsh alone' } else { 'the running pwsh and the committed list' }
"$prefix $checked files checked, $functions functions found, against $($aliases.Count) alias names from $source ($fromRunning from the running pwsh, $fromList from the list)."
"$prefix $hits hits."
"$prefix $unparsed files did not parse."
if ($unparsed -gt 0) { exit 2 }
if ($hits -gt 0) { exit 1 }
exit 0
