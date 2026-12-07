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
# 7.6.10 that is 165 names: 135 in a fresh session and 30 more that Microsoft.PowerShell.Management,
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
# skipped (the parser gives it a FunctionDefinitionAst whose parent is a FunctionMemberAst). Nothing is run.
#
# What it does not see, and a dev lead MUST NOT take a pass as a claim about these:
#   - A function written inside a string, such as a here-string a script writes to another file: the
#     check reads the file that defines it.
#   - A function defined through the function: drive, such as `Set-Item function:x { }`,
#     `New-Item -Path function:x -Value { }` or `${function:x} = { }`.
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
  $defs = $ast.FindAll({ param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true)
  foreach ($d in $defs) {
    # A class method is not a function: the parser hands it a FunctionDefinitionAst under a FunctionMemberAst.
    if ($d.Parent -is [System.Management.Automation.Language.FunctionMemberAst]) { continue }
    $functions++
    $name = $scopePrefix.Replace($d.Name, '')
    if ($aliases.ContainsKey($name)) {
      "$($t.Shown):$($d.Extent.StartLineNumber): $name is an alias of $($aliases[$name])"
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
