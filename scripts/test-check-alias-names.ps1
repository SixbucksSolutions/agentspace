#Requires -Version 7
# Test of scripts/check-alias-names.ps1 (E1.4-T06-S03, #0421; D149). Process tool, not product (D28).
# RFC 2119 keywords; the capitals are load-bearing.
#
# Run: pwsh -NoProfile -File scripts/test-check-alias-names.ps1 [-Script <path>] [-Work <folder>]
#   -Script   The check under test, `check-alias-names.ps1` beside this script by default.
#   -Work     A folder that MUST NOT exist yet: the test makes it, builds its plants in it, one folder to
#             each case, and removes it at the end. `target/alias-test` of the checkout by default. A
#             folder that exists is never touched: the test prints one `FAIL setup` line and exits 1.
#
# What it does: writes small .ps1 plants into the work folder and runs the check on them as a child
# `pwsh -NoProfile -File <script> ...`. A plant is parsed by the check and NEVER run: nothing in this test
# dot-sources, imports or invokes one. Each case is judged by the child's exit code and by the lines it
# printed, and prints `PASS <case>` or `FAIL <case>: <why>`, then a count line. It exits 0 when every case
# passed and 1 otherwise.
#
# The cases:
#   plant rd, ri, del, h, r, ls   Six files, each defining one function of that name, with the case varied
#                                 (`Rd`, `RI`, `Del`, `h`, `R`, `Ls`): `filter` for `RI`, `global:` scope for
#                                 `Del`, `script:` scope for `R`, and `h` nested in another function. Each
#                                 MUST exit 1 with its one hit line, at its own line, naming what the alias is.
#   list-only ls                  `-ListOnly` on the `Ls` plant MUST exit 1 with its hit and report 0 names
#                                 from the running pwsh: the committed list alone catches `ls`.
#   running-only h, rd            `-RunningOnly` on the `h` plant MUST exit 1 and report 0 names from the list:
#                                 the running pwsh alone catches it. On Windows the `Rd` plant MUST be caught
#                                 that way too; elsewhere that case prints `SKIP` and is not counted.
#   beside.ps1 copy, analyze.ps1 copy   Copies of the two read helpers that deleted the gate files, each in a
#                                 file of that name in a folder of its own. Each MUST exit 1.
#   folder                        A folder argument with two plants below it, one more under a folder named
#                                 `target` (skipped) and one clean file: exit 1, 2 hits.
#   clean                         A file with an ordinary function, and a here-string that holds `function Rd`
#                                 as text only: exit 0, 0 hits.
#   no-parse                      A file that does not parse: exit 2, the `does not parse` line.
#   nothing-checked               An empty folder: exit 2.
#   missing-path                  A path that does not exist: exit 2.
#   both-switches                 `-ListOnly` with `-RunningOnly`: exit 2.
#   own-files                     The check and this test, each run through the check: exit 0, 0 hits.
#   self-check                    On Windows, `-SelfCheck` exits 0 and reports 0 extra and 0 missing; elsewhere
#                                 it exits 2.
#
# Rules this test keeps:
#   - It MUST NOT print a path, an exception message or any value on an error path. A failure to build or
#     remove the work folder prints one fixed `FAIL setup` or `FAIL cleanup` line, counts as a failure, and
#     ends the test with exit 1.
#   - A case FAILS when any line the check printed holds the work folder's full path.
#   - It MUST NOT run, dot-source or import a plant.
param(
  [string]$Script = (Join-Path $PSScriptRoot 'check-alias-names.ps1'),
  [string]$Work
)
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
if (-not $Work) { $Work = Join-Path $root 'target/alias-test' }
$workFull = [IO.Path]::GetFullPath($Work)
$scriptPath = [IO.Path]::GetFullPath($Script)
$thisPath = [IO.Path]::GetFullPath($PSCommandPath)
$pwshPath = [Environment]::ProcessPath
$utf8 = [Text.UTF8Encoding]::new($false)

$script:passed = 0
$script:failed = 0

function Write-Report([string]$Name, [bool]$Ok, [string]$Why) {
  if ($Ok) { $script:passed++; Write-Output "PASS $Name" }
  else { $script:failed++; Write-Output "FAIL ${Name}: $Why" }
}

# Writes one plant, with its folder made, and returns its path. The text is only ever parsed.
function Add-PlantFile([string]$Folder, [string]$File, [string]$Text) {
  $dir = Join-Path $workFull $Folder
  [void](New-Item -ItemType Directory -Path $dir -Force -ErrorAction Stop)
  $full = Join-Path $dir $File
  [IO.File]::WriteAllText($full, $Text, $utf8)
  return $full
}

# Runs the check as a child on the given arguments and returns its exit code and every line it printed.
function Invoke-Check([string[]]$CheckArgs) {
  $lines = @(& $pwshPath -NoProfile -File $scriptPath @CheckArgs 2>&1 | ForEach-Object { "$_" })
  return @{ Code = $LASTEXITCODE; Lines = $lines }
}

# Judges one run: the exit code, each wanted line (a regex that MUST match at least one line), and no line
# holding the work folder's full path.
function Test-Outcome([string]$Case, $Run, [int]$WantCode, [string[]]$WantLines) {
  if ($Run.Code -ne $WantCode) { Write-Report $Case $false "the exit code was $($Run.Code), not $WantCode"; return }
  foreach ($w in $WantLines) {
    if (@($Run.Lines | Where-Object { $_ -match $w }).Count -lt 1) {
      Write-Report $Case $false "no line matched /$w/"
      return
    }
  }
  if (@($Run.Lines | Where-Object { $_.IndexOf($workFull, [StringComparison]::OrdinalIgnoreCase) -ge 0 }).Count -gt 0) {
    Write-Report $Case $false 'a line held the work folder''s full path'
    return
  }
  Write-Report $Case $true ''
}

if (Test-Path -LiteralPath $workFull) {
  Write-Output 'FAIL setup: the work folder exists already, and the test never touches a folder it did not make.'
  exit 1
}

$hdr = "# A plant: parsed by the check, never run.`n# Line 2.`n"
$aliasLine = '^check-alias-names: 1 hits\.$'
$phase = 'setup'
try {
  [void](New-Item -ItemType Directory -Path $workFull -ErrorAction Stop)

  $plants = [ordered]@{
    rd  = @{ Text = "${hdr}function Rd { 'planted' }`n";                                  Name = 'Rd';  Line = 3; What = 'Remove-Item' }
    ri  = @{ Text = "${hdr}filter RI { `$_ }`n";                                          Name = 'RI';  Line = 3; What = 'Remove-Item' }
    del = @{ Text = "${hdr}function global:Del { 'planted' }`n";                          Name = 'Del'; Line = 3; What = 'Remove-Item' }
    h   = @{ Text = "${hdr}function Outer-Thing {`n  function h { 'planted' }`n}`n";      Name = 'h';   Line = 4; What = 'Get-History' }
    r   = @{ Text = "${hdr}function script:R { 'planted' }`n";                            Name = 'R';   Line = 3; What = 'Invoke-History' }
    ls  = @{ Text = "${hdr}function Ls { 'planted' }`n";                                  Name = 'Ls';  Line = 3; What = 'Get-ChildItem' }
  }
  foreach ($k in $plants.Keys) { $plants[$k].Path = Add-PlantFile "plant-$k" 'plant.ps1' $plants[$k].Text }

  $beside = Add-PlantFile 'copy-beside' 'beside.ps1' "function Rd([string]`$Path) { Get-Content -Raw `$Path }`n"
  $analyze = Add-PlantFile 'copy-analyze' 'analyze.ps1' ("`$day = @()`nfunction Rd([string]`$p) {`n  if (Test-Path -LiteralPath `$p) { Get-Content -LiteralPath `$p }`n}`n")

  [void](Add-PlantFile 'multi' 'a-clean.ps1' "function Get-Thing { 1 }`n")
  [void](Add-PlantFile 'multi/sub' 'b.ps1' "function Rd { 'planted' }`n")
  [void](Add-PlantFile 'multi/sub' 'c.ps1' "filter RI { `$_ }`n")
  [void](Add-PlantFile 'multi/target' 'skipped.ps1' "function Rd { 'planted' }`n")
  $multi = Join-Path $workFull 'multi'

  $clean = Add-PlantFile 'clean' 'clean.ps1' ("function Get-Thing { 1 }`n`$text = @'`nfunction Rd { 'only text' }`n'@`n")
  $broken = Add-PlantFile 'no-parse' 'bad.ps1' "function Broken {`n  if (`$true) {`n"
  $empty = Join-Path $workFull 'empty'
  [void](New-Item -ItemType Directory -Path $empty -ErrorAction Stop)
  $nope = Join-Path $workFull 'nope.ps1'

  $phase = 'run'
  foreach ($k in $plants.Keys) {
    $p = $plants[$k]
    $run = Invoke-Check @($p.Path)
    Test-Outcome "plant $k ($($p.Name))" $run 1 @("^.*plant\.ps1:$($p.Line): $($p.Name) is an alias of $($p.What)$", $aliasLine)
  }

  $run = Invoke-Check @('-ListOnly', $plants.ls.Path)
  Test-Outcome 'list-only ls' $run 1 @('^.*plant\.ps1:3: Ls is an alias of Get-ChildItem$', $aliasLine, '\(0 from the running pwsh, \d+ from the list\)\.$')

  $run = Invoke-Check @('-RunningOnly', $plants.h.Path)
  Test-Outcome 'running-only h' $run 1 @('^.*plant\.ps1:4: h is an alias of Get-History$', $aliasLine, '\(\d+ from the running pwsh, 0 from the list\)\.$')
  if ($IsWindows) {
    $run = Invoke-Check @('-RunningOnly', $plants.rd.Path)
    Test-Outcome 'running-only rd' $run 1 @('^.*plant\.ps1:3: Rd is an alias of Remove-Item$', $aliasLine, '\(\d+ from the running pwsh, 0 from the list\)\.$')
  } else {
    Write-Output 'SKIP running-only rd: the running pwsh has no rd alias off Windows.'
  }

  $run = Invoke-Check @($beside)
  Test-Outcome 'beside.ps1 copy (Rd)' $run 1 @('^.*beside\.ps1:1: Rd is an alias of Remove-Item$', $aliasLine)
  $run = Invoke-Check @($analyze)
  Test-Outcome 'analyze.ps1 copy (Rd)' $run 1 @('^.*analyze\.ps1:2: Rd is an alias of Remove-Item$', $aliasLine)

  $run = Invoke-Check @($multi)
  Test-Outcome 'folder with two plants and a skipped target folder' $run 1 @(
    '^(.*/)?multi/sub/b\.ps1:1: Rd is an alias of Remove-Item$', '^(.*/)?multi/sub/c\.ps1:1: RI is an alias of Remove-Item$',
    '^check-alias-names: 2 hits\.$', '^check-alias-names: 3 files checked, ')
  if (@($run.Lines | Where-Object { $_ -match 'skipped\.ps1' }).Count -gt 0) { Write-Report 'folder skips target' $false 'a file under a target folder was read' }
  else { Write-Report 'folder skips target' $true '' }

  $run = Invoke-Check @($clean)
  Test-Outcome 'clean file, function text only inside a here-string' $run 0 @('^check-alias-names: 0 hits\.$', '^check-alias-names: 1 files checked, 1 functions found,')

  $run = Invoke-Check @($broken)
  Test-Outcome 'a file that does not parse' $run 2 @('^.*bad\.ps1:\d+: does not parse$', '^check-alias-names: 1 files did not parse\.$')

  $run = Invoke-Check @($empty)
  Test-Outcome 'nothing checked' $run 2 @('^check-alias-names: No \.ps1 file was found to check\.$')

  $run = Invoke-Check @($nope)
  Test-Outcome 'a path that does not exist' $run 2 @('^check-alias-names: 1 path argument\(s\) do not exist\.$')

  $run = Invoke-Check @('-ListOnly', '-RunningOnly', $clean)
  Test-Outcome 'both switches' $run 2 @('cannot be given together')

  $run = Invoke-Check @($scriptPath, $thisPath)
  Test-Outcome 'own files, the check and this test' $run 0 @('^check-alias-names: 0 hits\.$', '^check-alias-names: 2 files checked, ')

  $run = Invoke-Check @('-SelfCheck')
  if ($IsWindows) { Test-Outcome 'self-check' $run 0 @('; 0 extra, 0 missing\.$') }
  else { Test-Outcome 'self-check (not Windows)' $run 2 @('Windows-only') }
} catch {
  # No message, path or line of the exception is printed: its text can hold a home path.
  if ($phase -eq 'setup') { Write-Report 'setup' $false 'the plants could not be built.' }
  else { Write-Report 'run' $false 'a case could not be run.' }
} finally {
  try {
    if (Test-Path -LiteralPath $workFull) { Remove-Item -LiteralPath $workFull -Recurse -Force -ErrorAction Stop }
  } catch {
    Write-Report 'cleanup' $false 'the work folder could not be removed.'
  }
}

Write-Output "$($script:passed) passed, $($script:failed) failed."
if ($script:failed -eq 0) { exit 0 } else { exit 1 }
