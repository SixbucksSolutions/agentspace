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
#
#   <path>        A .ps1 file, or a folder whose .ps1 files are checked, folders named .git and target
#                 skipped. With no path, every .ps1 file the repository tracks (`git ls-files '*.ps1'`
#                 from the repository root, so a git repository is needed: an extracted `git archive`
#                 MUST be `git init` and `git add -A` first). A dev lead SHOULD run it on a subagent's
#                 own scripts before they run, and every script of a run MUST pass before it runs.
#   -ListOnly     Compare against the committed list alone, leaving out the running pwsh's aliases. It
#                 shows the list catches a name, such as `ls`, that the running pwsh lacks (Linux).
#   -RunningOnly  Compare against the running pwsh's `Get-Alias` alone, leaving out the committed list.
#   -SelfCheck    On Windows, compare the committed list with the names `Get-Alias` prints in a fresh
#                 `pwsh -NoProfile`, and print each extra name (in the list, not in pwsh) and each
#                 missing name (in pwsh, not in the list). Exit 0 when the two are equal, 1 when they
#                 differ, 2 on any other platform (the check is Windows-only there) or when either side
#                 could not be read.
#
# Which names are aliases: the union of the running pwsh's `Get-Alias` and `windows-pwsh-aliases.txt`
# beside this script, a list of Windows pwsh 7's built-in aliases captured on the laptop (its header
# names the pwsh version). Linux pwsh lacks many of them (`rm`, `ls`, `cp`, `mv`, `cat`, `sort`, `kill`,
# `ps` and `sleep` among them), so the running pwsh alone misses them on a Linux host. The list is read
# from the repository and from nowhere else. Names are compared without regard to case.
#
# How it finds functions: PowerShell's own parser (System.Management.Automation.Language.Parser.ParseFile).
# Every FunctionDefinitionAst is read, which covers `function` and `filter`, nested definitions, and the
# global:, script:, local: and private: scopes (the prefix is stripped before the compare). Nothing is run.
# A function written inside a string, such as a here-string a script writes to another file, is not seen:
# the check reads the file that defines it.
#
# Output: one line for each hit, `<path>:<line>: <name> is an alias of <what>`, never the file's text.
# <path> is relative to the repository root for a file under it, and else, for a path argument outside
# it, the file's name, or for a folder argument the folder's name then the file's place under it
# (`run-folder/sub/x.ps1`): never a full path, which holds the Windows user name. A file that does not
# parse is reported as `<path>:<line>: does not parse` (the first error's line, never its text). Then
# three count lines.
#
# Exit codes: 0 when nothing hit and every file parsed; 1 when any hit and every file parsed; 2 when no
# file was checked (a check that read nothing is never a pass), when any file did not parse or could not
# be read (2 wins over 1, and the hits are still printed), when a path argument does not exist, when
# git cannot list the files, or when the list cannot be read. -SelfCheck's own codes are above.
param(
  [Parameter(ValueFromRemainingArguments)][string[]]$Path,
  [switch]$SelfCheck,
  [switch]$ListOnly,
  [switch]$RunningOnly
)
$ErrorActionPreference = 'Stop'

$prefix = 'check-alias-names:'
$repoRoot = [IO.Path]::GetFullPath((Split-Path -Parent $PSScriptRoot))
$listFile = Join-Path $PSScriptRoot 'windows-pwsh-aliases.txt'

# Reads the committed list into a case-insensitive name -> command table, or returns $null when it
# cannot be read or holds no name. No message of the failure is printed: it can hold a path.
function Read-AliasList([string]$File) {
  $table = [System.Collections.Generic.Dictionary[string, string]]::new([StringComparer]::OrdinalIgnoreCase)
  try {
    foreach ($line in [IO.File]::ReadAllLines($File)) {
      $text = $line.TrimEnd("`r")
      if ($text.Length -eq 0 -or $text.StartsWith('#')) { continue }
      $cells = $text.Split("`t")
      $what = if ($cells.Count -gt 1) { $cells[1] } else { '(unnamed)' }
      $table[$cells[0]] = $what
    }
  } catch { return $null }
  if ($table.Count -eq 0) { return $null }
  return $table
}

if ($SelfCheck) {
  if ($Path -or $ListOnly -or $RunningOnly) {
    "$prefix -SelfCheck takes no path and no other switch."
    exit 2
  }
  if (-not $IsWindows) {
    "$prefix -SelfCheck is Windows-only here, so nothing was compared."
    exit 2
  }
  $committed = Read-AliasList $listFile
  if ($null -eq $committed) {
    "$prefix The committed list could not be read."
    exit 2
  }
  $live = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
  try {
    $printed = @(& ([Environment]::ProcessPath) -NoProfile -NonInteractive -Command '(Get-Alias).Name' 2>$null)
    if ($LASTEXITCODE -ne 0) { throw 'child failed' }
    foreach ($n in $printed) { if (-not [string]::IsNullOrWhiteSpace($n)) { [void]$live.Add(([string]$n).Trim()) } }
  } catch {
    "$prefix The running pwsh's aliases could not be read."
    exit 2
  }
  if ($live.Count -eq 0) {
    "$prefix The running pwsh printed no alias."
    exit 2
  }
  $extra = @($committed.Keys | Where-Object { -not $live.Contains($_) } | Sort-Object)
  $missing = @($live | Where-Object { -not $committed.ContainsKey($_) } | Sort-Object)
  foreach ($n in $extra) { "$prefix extra in the list: $n" }
  foreach ($n in $missing) { "$prefix missing from the list: $n" }
  "$prefix The list holds $($committed.Count) names and the running pwsh $($live.Count); $($extra.Count) extra, $($missing.Count) missing."
  if ($extra.Count -eq 0 -and $missing.Count -eq 0) { exit 0 }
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
  if ($null -eq $committed) {
    "$prefix The committed list could not be read."
    exit 2
  }
  foreach ($k in $committed.Keys) {
    if (-not $aliases.ContainsKey($k)) { $aliases[$k] = $committed[$k]; $fromList++ }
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
  foreach ($p in $Path) {
    if ([string]::IsNullOrWhiteSpace($p) -or -not (Test-Path -LiteralPath $p)) { $missingArgs++; continue }
    $full = [IO.Path]::GetFullPath((Resolve-Path -LiteralPath $p).ProviderPath)
    if (Test-Path -LiteralPath $full -PathType Container) {
      $folder = $full.TrimEnd('\', '/')
      $folderName = [IO.Path]::GetFileName($folder)
      if ([string]::IsNullOrEmpty($folderName)) { $folderName = '(root)' }
      foreach ($f in (Get-ChildItem -LiteralPath $full -Recurse -File -Filter '*.ps1' | Sort-Object FullName)) {
        $below = [IO.Path]::GetRelativePath($full, $f.FullName).Replace('\', '/')
        if (@($below.Split('/') | Select-Object -SkipLast 1 | Where-Object { $_ -eq '.git' -or $_ -eq 'target' }).Count -gt 0) { continue }
        $inRepo = Get-RepoRelative $f.FullName
        $shown = if ($null -ne $inRepo) { $inRepo } else { "$folderName/$below" }
        $targets.Add([pscustomobject]@{ Full = $f.FullName; Shown = $shown })
      }
    } else {
      $inRepo = Get-RepoRelative $full
      $shown = if ($null -ne $inRepo) { $inRepo } else { [IO.Path]::GetFileName($full) }
      $targets.Add([pscustomobject]@{ Full = $full; Shown = $shown })
    }
  }
  if ($missingArgs -gt 0) {
    "$prefix $missingArgs path argument(s) do not exist."
    exit 2
  }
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
