#Requires -Version 7
# Test of scripts/check-alias-names.ps1 (E1.4-T06-S03, #0421; D149). Process tool, not product (D28).
# RFC 2119 keywords; the capitals are load-bearing.
#
# Run: pwsh -NoProfile -File scripts/test-check-alias-names.ps1 [-Script <path>] [-Work <folder>]
#   -Script   The check under test, `check-alias-names.ps1` beside this script by default. Its list is the
#             `windows-pwsh-aliases.txt` beside it.
#   -Work     A folder that MUST NOT exist yet: the test makes it, builds its plants in it, one folder to
#             each case, and removes it at the end, and also its parent when the test made that too and it is
#             then empty (the `target` folder of an extraction). `target/alias-test` of the checkout by
#             default. A folder that exists is never touched: the test prints one `FAIL setup` line and
#             exits 1.
#
# What it does: writes small .ps1 plants into the work folder and runs the check on them as a child
# `pwsh -NoProfile -File <script> ...`. A plant is parsed by the check and NEVER run: nothing in this test
# dot-sources, imports or invokes one. Each case is judged by the child's exit code and by the lines it
# printed, and prints `PASS <case>` or `FAIL <case>: <why>`, then a count line. It exits 0 when every case
# passed and 1 otherwise.
#
# The cases:
#   plant rd, ri, del, h, r, ls, local, private
#                                 Eight files, each defining one function of that name, with the case varied
#                                 (`Rd`, `RI`, `Del`, `h`, `R`, `Ls`, `Rd`, `Ls`): `filter` for `RI` and for the
#                                 `private:` one, `global:` scope for `Del`, `script:` for `R`, `local:` for
#                                 the second `Rd`, and `h` nested in another function. Each MUST exit 1 with
#                                 its one hit line, at its own line, naming what the alias is.
#   function: drive <form>        Eleven files, each defining one function through the function: drive (D165 R6),
#                                 at line 3: `Set-Item function:rd { }`, `Set-Item -Path function:Rd -Value { }`,
#                                 `New-Item -Path function:rd -Value { }`, `New-Item function:\ls -Value { }`
#                                 (caught through the committed list off Windows), `${function:rd} = { }`,
#                                 `$function:del = { }`, `si function:h { }`, `Set-Item function:global:rd { }`,
#                                 `New-Item -Path function: -Name rd -Value { }`,
#                                 `Set-Item -LiteralPath function:/rd -Value { }` and `Set-Item FUNCTION:rd { }`.
#                                 Each MUST exit 1 with its one hit line, at line 3, naming what the alias is,
#                                 and `1 functions found`.
#   function: drive, not a hit    Five files, each holding its one line under test, each MUST exit 0 with 0 hits:
#                                 `Set-Item function:Get-Thing { }`, `Set-Item -Path env:rd -Value x` (not the
#                                 function drive), `${function:Invoke-Mine} = { }`, `Set-Item -Path $p -Value { }`
#                                 (not a constant, so it cannot be read) and
#                                 `New-Item -Path function: -Name Get-Thing`. The three on the drive MUST also
#                                 report `1 files checked, 1 functions found,`, so that a check that never read
#                                 the definition fails them; the env: and `$p` ones MUST report
#                                 `0 functions found,`.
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
#   class methods                 A class with methods named `Clear()` and `rd()`: exit 0, 0 hits and 0 functions
#                                 (a method is not a function). A `function rd` nested in a method's body is
#                                 still caught: exit 1, its hit at its own line.
#   no-parse                      A file that does not parse: exit 2, the `does not parse` line.
#   hit and no-parse              A folder with one `Rd` plant and one file that does not parse: exit 2 (a parse
#                                 failure wins over a hit), the hit line still printed, and `1 hits`.
#   nothing-checked               An empty folder: exit 2.
#   missing-path                  A path that does not exist: exit 2.
#   unreadable path               On Windows, a junction whose target is gone, given as a path argument: it
#                                 exists, and Get-ChildItem refuses it. Exit 2, a fixed `could not be read`
#                                 line, and no path in any line. Elsewhere it prints `SKIP`.
#   both-switches                 `-ListOnly` with `-RunningOnly`: exit 2.
#   own-files                     The check and this test, each run through the check: exit 0, 0 hits.
#   outside the repository        A copy of the check and the list in `<work>\repo-copy\scripts`, so its repository
#                                 root is `<work>\repo-copy`, run on plants elsewhere under the work folder: a
#                                 file argument prints its name alone (`plant.ps1:3: ...`), a folder argument
#                                 prints `(folder)/` and the place under it (`(folder)/sub/b.ps1:1: ...`, never
#                                 the folder's own name), and a file under that root prints its path from it.
#   self-check                    On Windows, `-SelfCheck` exits 0 and reports 0 extra, 0 missing and 0 changed;
#                                 elsewhere it exits 2.
#   capture                       On Windows, `-Capture` exits 0 and prints at least 100 lines that are each a
#                                 name, a tab and a command, `rd` and `Remove-Item` among them; elsewhere it
#                                 exits 2.
#   not Windows, by the seam      A copy of the check whose `$onWindows` is set to `$false`: `-Capture` and
#                                 `-SelfCheck` each exit 2 with a `Windows-only` line and no list lines, on
#                                 every platform.
#   self-check, a changed list    On Windows, a copy of the check beside a copy of the list with one real name
#                                 (`cat`) removed and one invented name added: `-SelfCheck` exits 1 with exactly
#                                 one `extra in the list` line (the invented name) and one `missing from the
#                                 list` line (`cat`).
#   self-check, a changed command On Windows, a copy of the list with `cat`'s command altered (`Get-Contentx`)
#                                 and the same names: `-SelfCheck` exits 1 with exactly one `changed: cat` line,
#                                 0 extra and 0 missing.
#   a repeated name               A list with the `ls` line twice and a `# Names:` line equal to its line count:
#                                 exit 2 and `Line <n> of the committed list repeats a name.`, `<n>` being the
#                                 second `ls` line.
#   a damaged list line           A copy of the check beside a list with one line spaced instead of tabbed:
#                                 exit 2 and a line naming that line's number, and not its text.
#   a wrong name count            A list whose `# Names:` line does not equal its names: exit 2.
#   a module that fails           On Windows, a copy of the check whose child imports a folder that holds one
#                                 module with a manifest and no root module: `-Capture` and `-SelfCheck` each
#                                 exit 2 with a line naming the module and no list lines.
#   path guard                    The guard on printed lines fires on the home folder in another case, on the
#                                 profile folder and on the work folder, and not on a clean line.
#
# Rules this test keeps:
#   - It MUST NOT print a path, an exception message or any value on an error path. A failure to build or
#     remove the work folder prints one fixed `FAIL setup` or `FAIL cleanup` line, counts as a failure, and
#     ends the test with exit 1.
#   - A case FAILS when any line the check printed holds the work folder's full path, or $HOME, or the
#     profile folder, compared without regard to case.
#   - It MUST NOT run, dot-source or import a plant. The one module the module case imports has a manifest
#     and no code.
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
$listSource = Join-Path (Split-Path -Parent $scriptPath) 'windows-pwsh-aliases.txt'
$pwshPath = [Environment]::ProcessPath
$utf8 = [Text.UTF8Encoding]::new($false)

# The forms a printed line MUST NOT hold: the work folder, $HOME and the profile folder. A form shorter
# than 4 characters (a bare `/`) is left out, since it would match every path.
$privateForms = @($workFull, $HOME, [Environment]::GetFolderPath('UserProfile')) |
  Where-Object { -not [string]::IsNullOrWhiteSpace($_) -and $_.Length -ge 4 } | Select-Object -Unique

$script:passed = 0
$script:failed = 0

function Write-Report([string]$Name, [bool]$Ok, [string]$Why) {
  if ($Ok) { $script:passed++; Write-Output "PASS $Name" }
  else { $script:failed++; Write-Output "FAIL ${Name}: $Why" }
}

# True when any line holds one of the private forms, compared without regard to case.
function Test-HoldsPrivatePath([string[]]$Lines) {
  foreach ($l in $Lines) {
    foreach ($f in $privateForms) {
      if ($l.IndexOf($f, [StringComparison]::OrdinalIgnoreCase) -ge 0) { return $true }
    }
  }
  return $false
}

# Writes one plant, with its folder made, and returns its path. The text is only ever parsed.
function Add-PlantFile([string]$Folder, [string]$File, [string]$Text) {
  $dir = Join-Path $workFull $Folder
  [void](New-Item -ItemType Directory -Path $dir -Force -ErrorAction Stop)
  $full = Join-Path $dir $File
  [IO.File]::WriteAllText($full, $Text, $utf8)
  return $full
}

# Copies the check into a folder of its own, beside a list holding the given lines, and returns the copy's
# path. The copy's text is replaced first when $Replace is given (old, new), and the replacement MUST change it.
function New-CheckCopy([string]$Folder, [string[]]$ListLines, [string[]]$Replace) {
  $dir = Join-Path $workFull $Folder
  [void](New-Item -ItemType Directory -Path $dir -Force -ErrorAction Stop)
  $text = [IO.File]::ReadAllText($scriptPath)
  if ($Replace) {
    $changed = $text.Replace($Replace[0], $Replace[1])
    if ($changed -ceq $text) { throw 'the copy was not changed' }
    $text = $changed
  }
  $copy = Join-Path $dir 'check-alias-names.ps1'
  [IO.File]::WriteAllText($copy, $text, $utf8)
  [IO.File]::WriteAllText((Join-Path $dir 'windows-pwsh-aliases.txt'), (($ListLines -join "`n") + "`n"), $utf8)
  return $copy
}

# Runs the check as a child on the given arguments and returns its exit code and every line it printed.
function Invoke-Check([string[]]$CheckArgs, [string]$ScriptFile = $scriptPath) {
  $lines = @(& $pwshPath -NoProfile -File $ScriptFile @CheckArgs 2>&1 | ForEach-Object { "$_" })
  return @{ Code = $LASTEXITCODE; Lines = $lines }
}

# Judges one run: the exit code, each wanted line (a regex that MUST match at least one line), the lines that
# MUST NOT appear, each regex of $Exactly with its exact number of matching lines, and no private path.
function Test-Outcome([string]$Case, $Run, [int]$WantCode, [string[]]$WantLines, [string[]]$RejectLines = @(), [hashtable]$Exactly = @{}) {
  if ($Run.Code -ne $WantCode) { Write-Report $Case $false "the exit code was $($Run.Code), not $WantCode"; return }
  foreach ($w in $WantLines) {
    if (@($Run.Lines | Where-Object { $_ -match $w }).Count -lt 1) {
      Write-Report $Case $false "no line matched /$w/"
      return
    }
  }
  foreach ($r in $RejectLines) {
    if (@($Run.Lines | Where-Object { $_ -match $r }).Count -gt 0) {
      Write-Report $Case $false "a line matched /$r/"
      return
    }
  }
  foreach ($k in $Exactly.Keys) {
    $n = @($Run.Lines | Where-Object { $_ -match $k }).Count
    if ($n -ne $Exactly[$k]) {
      Write-Report $Case $false "$n lines matched /$k/, not $($Exactly[$k])"
      return
    }
  }
  if (Test-HoldsPrivatePath $Run.Lines) {
    Write-Report $Case $false 'a line held the work folder, the home folder or the profile folder'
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
$junction = $null
# The work folder's parent, such as an extraction's `target`: removed at the end only when this test made it.
$parentFull = Split-Path -Parent $workFull
$parentExisted = Test-Path -LiteralPath $parentFull
try {
  [void](New-Item -ItemType Directory -Path $workFull -ErrorAction Stop)

  $plants = [ordered]@{
    rd      = @{ Text = "${hdr}function Rd { 'planted' }`n";                                  Name = 'Rd';  Line = 3; What = 'Remove-Item' }
    ri      = @{ Text = "${hdr}filter RI { `$_ }`n";                                          Name = 'RI';  Line = 3; What = 'Remove-Item' }
    del     = @{ Text = "${hdr}function global:Del { 'planted' }`n";                          Name = 'Del'; Line = 3; What = 'Remove-Item' }
    h       = @{ Text = "${hdr}function Outer-Thing {`n  function h { 'planted' }`n}`n";      Name = 'h';   Line = 4; What = 'Get-History' }
    r       = @{ Text = "${hdr}function script:R { 'planted' }`n";                            Name = 'R';   Line = 3; What = 'Invoke-History' }
    ls      = @{ Text = "${hdr}function Ls { 'planted' }`n";                                  Name = 'Ls';  Line = 3; What = 'Get-ChildItem' }
    local   = @{ Text = "${hdr}function local:Rd { 'planted' }`n";                            Name = 'Rd';  Line = 3; What = 'Remove-Item' }
    private = @{ Text = "${hdr}filter private:Ls { `$_ }`n";                                  Name = 'Ls';  Line = 3; What = 'Get-ChildItem' }
  }
  foreach ($k in $plants.Keys) { $plants[$k].Path = Add-PlantFile "plant-$k" 'plant.ps1' $plants[$k].Text }

  # Definitions through the function: drive (D165 R6), each at line 3. The forms sit in single-quoted strings,
  # so `$` and `{` are text.
  $drivePlants = [ordered]@{
    'Set-Item function:rd'              = @{ Form = 'Set-Item function:rd { }';                       Name = 'rd';  What = 'Remove-Item' }
    'Set-Item -Path function:Rd'        = @{ Form = 'Set-Item -Path function:Rd -Value { }';          Name = 'Rd';  What = 'Remove-Item' }
    'New-Item -Path function:rd'        = @{ Form = 'New-Item -Path function:rd -Value { }';          Name = 'rd';  What = 'Remove-Item' }
    'New-Item function:\ls'             = @{ Form = 'New-Item function:\ls -Value { }';               Name = 'ls';  What = 'Get-ChildItem' }
    '${function:rd} ='                  = @{ Form = '${function:rd} = { }';                           Name = 'rd';  What = 'Remove-Item' }
    '$function:del ='                   = @{ Form = '$function:del = { }';                            Name = 'del'; What = 'Remove-Item' }
    'si function:h'                     = @{ Form = 'si function:h { }';                              Name = 'h';   What = 'Get-History' }
    'Set-Item function:global:rd'       = @{ Form = 'Set-Item function:global:rd { }';                Name = 'rd';  What = 'Remove-Item' }
    'New-Item -Path function: -Name rd' = @{ Form = 'New-Item -Path function: -Name rd -Value { }';   Name = 'rd';  What = 'Remove-Item' }
    'Set-Item -LiteralPath function:/rd' = @{ Form = 'Set-Item -LiteralPath function:/rd -Value { }'; Name = 'rd';  What = 'Remove-Item' }
    'Set-Item FUNCTION:rd, in capitals' = @{ Form = 'Set-Item FUNCTION:rd { }';                       Name = 'rd';  What = 'Remove-Item' }
  }
  $n = 0
  foreach ($k in $drivePlants.Keys) {
    $n++
    $drivePlants[$k].Path = Add-PlantFile ('drive-hit-{0:d2}' -f $n) 'plant.ps1' ($hdr + $drivePlants[$k].Form + "`n")
  }
  # Each with the functions the check MUST find in it: a definition on the drive is read and counted (1), so a
  # pass is never a check that read nothing; a path off the drive or not a constant defines none (0). Each plant
  # holds its line under test and the comment header alone.
  $driveClean = [ordered]@{
    'Set-Item function:Get-Thing'              = @{ Form = 'Set-Item function:Get-Thing { }';          Functions = 1 }
    'Set-Item -Path env:rd, not the drive'     = @{ Form = 'Set-Item -Path env:rd -Value x';            Functions = 0 }
    '${function:Invoke-Mine} ='                = @{ Form = '${function:Invoke-Mine} = { }';             Functions = 1 }
    'Set-Item -Path $p, not a constant'        = @{ Form = 'Set-Item -Path $p -Value { }';              Functions = 0 }
    'New-Item -Path function: -Name Get-Thing' = @{ Form = 'New-Item -Path function: -Name Get-Thing'; Functions = 1 }
  }
  $n = 0
  foreach ($k in $driveClean.Keys) {
    $n++
    $driveClean[$k].Path = Add-PlantFile ('drive-clean-{0:d2}' -f $n) 'plant.ps1' ($hdr + $driveClean[$k].Form + "`n")
  }

  $beside = Add-PlantFile 'copy-beside' 'beside.ps1' "function Rd([string]`$Path) { Get-Content -Raw `$Path }`n"
  $analyze = Add-PlantFile 'copy-analyze' 'analyze.ps1' ("`$day = @()`nfunction Rd([string]`$p) {`n  if (Test-Path -LiteralPath `$p) { Get-Content -LiteralPath `$p }`n}`n")

  [void](Add-PlantFile 'multi' 'a-clean.ps1' "function Get-Thing { 1 }`n")
  [void](Add-PlantFile 'multi/sub' 'b.ps1' "function Rd { 'planted' }`n")
  [void](Add-PlantFile 'multi/sub' 'c.ps1' "filter RI { `$_ }`n")
  [void](Add-PlantFile 'multi/target' 'skipped.ps1' "function Rd { 'planted' }`n")
  $multi = Join-Path $workFull 'multi'

  [void](Add-PlantFile 'mix' 'a-hit.ps1' "function Rd { 'planted' }`n")
  [void](Add-PlantFile 'mix' 'b-bad.ps1' "function Broken {`n  if (`$true) {`n")
  $mix = Join-Path $workFull 'mix'

  $clean = Add-PlantFile 'clean' 'clean.ps1' ("function Get-Thing { 1 }`n`$text = @'`nfunction Rd { 'only text' }`n'@`n")
  $classClean = Add-PlantFile 'class-clean' 'class.ps1' "${hdr}class P {`n  [void] Clear() { }`n  [void] rd() { }`n}`n"
  $classNested = Add-PlantFile 'class-nested' 'class.ps1' "${hdr}class P {`n  [void] Other() {`n    function rd { 1 }`n  }`n}`n"
  $broken = Add-PlantFile 'no-parse' 'bad.ps1' "function Broken {`n  if (`$true) {`n"
  $empty = Join-Path $workFull 'empty'
  [void](New-Item -ItemType Directory -Path $empty -ErrorAction Stop)
  $nope = Join-Path $workFull 'nope.ps1'

  # An argument that exists and that Get-ChildItem refuses: a junction whose target was removed.
  if ($IsWindows) {
    $gone = Join-Path $workFull 'junction-gone'
    [void](New-Item -ItemType Directory -Path $gone -ErrorAction Stop)
    $junction = Join-Path $workFull 'junction-link'
    [void](New-Item -ItemType Junction -Path $junction -Target $gone -ErrorAction Stop)
    Remove-Item -LiteralPath $gone -Force -ErrorAction Stop
  }

  # Copies of the check beside changed lists, each in a folder of its own.
  $listLines = [IO.File]::ReadAllLines($listSource) | ForEach-Object { $_.TrimEnd("`r") }
  $swapped = @($listLines | Where-Object { -not $_.StartsWith("cat`t") })
  if ($swapped.Count -ne $listLines.Count - 1) { throw 'the list has no cat line' }
  $swapped += "zzfake`tGet-Nothing"
  $selfCopy = New-CheckCopy 'copy-selfcheck' $swapped

  $catAt = -1
  for ($i = 0; $i -lt $listLines.Count; $i++) { if ($listLines[$i].StartsWith("cat`t")) { $catAt = $i; break } }
  if ($catAt -lt 0) { throw 'the list has no cat line' }
  $altered = @($listLines)
  $altered[$catAt] = "cat`tGet-Contentx"
  $changedCopy = New-CheckCopy 'copy-changed' $altered

  # The same command in another case: -SelfCheck compares commands ordinally, so this is a change.
  $cased = @($listLines)
  $cased[$catAt] = "cat`tget-content"
  $casedCopy = New-CheckCopy 'copy-cased' $cased

  # The check and the list in repo-copy/scripts, so the copy's repository root is repo-copy: plants elsewhere
  # under the work folder are outside it, and one under repo-copy/inside is inside it.
  $repoCopy = New-CheckCopy 'repo-copy/scripts' $listLines
  $repoInside = Add-PlantFile 'repo-copy/inside' 'in.ps1' "function Rd { 'planted' }`n"

  # The platform seam: the copy believes it is not on Windows.
  $notWindowsCopy = New-CheckCopy 'copy-notwindows' $listLines @('$onWindows = $IsWindows', '$onWindows = $false')

  $spaceAt = -1
  for ($i = 0; $i -lt $listLines.Count; $i++) { if ($listLines[$i].StartsWith("ls`t")) { $spaceAt = $i; break } }
  if ($spaceAt -lt 0) { throw 'the list has no ls line' }
  $spaced = @($listLines)
  $spaced[$spaceAt] = $spaced[$spaceAt].Replace("`t", ' ')
  $spacedCopy = New-CheckCopy 'copy-spaced' $spaced

  $namesAt = -1
  for ($i = 0; $i -lt $listLines.Count; $i++) { if ($listLines[$i] -match '^# Names: \d+$') { $namesAt = $i; break } }
  if ($namesAt -lt 0) { throw 'the list has no Names line' }
  $miscount = @($listLines)
  $miscount[$namesAt] = '# Names: 1'
  $countCopy = New-CheckCopy 'copy-miscount' $miscount

  # The ls line twice, and the Names line made equal to the lines that are names, so only the repeat is wrong.
  $repeated = [System.Collections.Generic.List[string]]::new([string[]]$listLines)
  $repeated.Insert($spaceAt + 1, $listLines[$spaceAt])
  $repeatedNames = @($repeated | Where-Object { $_.Length -gt 0 -and -not $_.StartsWith('#') }).Count
  $repeated[$namesAt] = "# Names: $repeatedNames"
  $repeatCopy = New-CheckCopy 'copy-repeated' $repeated.ToArray()

  $badModules = Join-Path $workFull 'modules-bad'
  [void](Add-PlantFile 'modules-bad/Broken.Module' 'Broken.Module.psd1' "@{ ModuleVersion = '1.0'; RootModule = 'missing.psm1' }`n")
  $moduleCopy = New-CheckCopy 'copy-module' $listLines @("(Join-Path `$PSHOME 'Modules')", "'$badModules'")

  $phase = 'run'
  foreach ($k in $plants.Keys) {
    $p = $plants[$k]
    $run = Invoke-Check @($p.Path)
    Test-Outcome "plant $k ($($p.Name))" $run 1 @("^.*plant\.ps1:$($p.Line): $($p.Name) is an alias of $($p.What)$", $aliasLine)
  }

  foreach ($k in $drivePlants.Keys) {
    $p = $drivePlants[$k]
    $run = Invoke-Check @($p.Path)
    Test-Outcome "function: drive $k" $run 1 @("^.*plant\.ps1:3: $($p.Name) is an alias of $($p.What)$", $aliasLine, '^check-alias-names: 1 files checked, 1 functions found,')
  }
  foreach ($k in $driveClean.Keys) {
    $p = $driveClean[$k]
    $run = Invoke-Check @($p.Path)
    Test-Outcome "function: drive, not a hit: $k" $run 0 @('^check-alias-names: 0 hits\.$', "^check-alias-names: 1 files checked, $($p.Functions) functions found,")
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

  $run = Invoke-Check @($classClean)
  Test-Outcome 'class methods named Clear() and rd() are not functions' $run 0 @('^check-alias-names: 0 hits\.$', '^check-alias-names: 1 files checked, 0 functions found,')
  $run = Invoke-Check @($classNested)
  Test-Outcome 'a function nested in a class method is still caught' $run 1 @('^.*class\.ps1:5: rd is an alias of Remove-Item$', $aliasLine)

  $run = Invoke-Check @($broken)
  Test-Outcome 'a file that does not parse' $run 2 @('^.*bad\.ps1:\d+: does not parse$', '^check-alias-names: 1 files did not parse\.$')

  $run = Invoke-Check @($mix)
  Test-Outcome 'a hit and a file that does not parse' $run 2 @(
    '^(.*/)?mix/a-hit\.ps1:1: Rd is an alias of Remove-Item$', '^(.*/)?mix/b-bad\.ps1:\d+: does not parse$',
    $aliasLine, '^check-alias-names: 1 files did not parse\.$')

  $run = Invoke-Check @($empty)
  Test-Outcome 'nothing checked' $run 2 @('^check-alias-names: No \.ps1 file was found to check\.$')

  $run = Invoke-Check @($nope)
  Test-Outcome 'a path that does not exist' $run 2 @('^check-alias-names: 1 path argument\(s\) do not exist\.$')

  if ($IsWindows) {
    $run = Invoke-Check @($junction)
    Test-Outcome 'a path argument that exists and cannot be read' $run 2 @('^check-alias-names: 1 path argument\(s\) could not be read\.$') @('do not exist') @{ '^check-alias-names: ' = 1 }
  } else {
    Write-Output 'SKIP a path argument that cannot be read: the case is a Windows junction.'
  }

  $run = Invoke-Check @('-ListOnly', '-RunningOnly', $clean)
  Test-Outcome 'both switches' $run 2 @('cannot be given together')

  $run = Invoke-Check @($scriptPath, $thisPath)
  Test-Outcome 'own files, the check and this test' $run 0 @('^check-alias-names: 0 hits\.$', '^check-alias-names: 2 files checked, ')

  # A path outside the repository: the copy's root is repo-copy, so the plants elsewhere in the work folder are outside it.
  $run = Invoke-Check @($plants.rd.Path) $repoCopy
  Test-Outcome 'outside the repository, a file prints its name alone' $run 1 @('^plant\.ps1:3: Rd is an alias of Remove-Item$', $aliasLine)
  $run = Invoke-Check @($multi) $repoCopy
  Test-Outcome 'outside the repository, a folder prints (folder) and the place below it' $run 1 @(
    '^\(folder\)/sub/b\.ps1:1: Rd is an alias of Remove-Item$', '^\(folder\)/sub/c\.ps1:1: RI is an alias of Remove-Item$',
    '^check-alias-names: 2 hits\.$') @('multi') @{ '^\(folder\)/' = 2 }
  $run = Invoke-Check @($repoInside) $repoCopy
  Test-Outcome 'inside the repository, a file prints its path from the root' $run 1 @('^inside/in\.ps1:1: Rd is an alias of Remove-Item$', $aliasLine)

  $run = Invoke-Check @('-SelfCheck')
  if ($IsWindows) { Test-Outcome 'self-check' $run 0 @('; 0 extra, 0 missing, 0 changed\.$') }
  else { Test-Outcome 'self-check (not Windows)' $run 2 @('Windows-only') }
  if (-not $IsWindows) {
    $run = Invoke-Check @('-Capture')
    Test-Outcome 'capture (not Windows)' $run 2 @('^check-alias-names: -Capture is Windows-only here, so nothing was captured\.$') @('\t')
  }

  # The seam, on every platform: a copy that believes it is not on Windows refuses both.
  $run = Invoke-Check @('-Capture') $notWindowsCopy
  Test-Outcome '-Capture refuses when not on Windows (seam)' $run 2 @('^check-alias-names: -Capture is Windows-only here, so nothing was captured\.$') @('\t') @{ '^check-alias-names: ' = 1 }
  $run = Invoke-Check @('-SelfCheck') $notWindowsCopy
  Test-Outcome '-SelfCheck refuses when not on Windows (seam)' $run 2 @('^check-alias-names: -SelfCheck is Windows-only here, so nothing was compared\.$') @('extra in the list', 'missing from the list', 'changed:') @{ '^check-alias-names: ' = 1 }

  if ($IsWindows) {
    $run = Invoke-Check @('-Capture')
    Test-Outcome 'capture' $run 0 @('^rd\tRemove-Item$')
    $odd = @($run.Lines | Where-Object { $_ -notmatch '^\S+\t\S+$' })
    if ($run.Lines.Count -lt 100) { Write-Report 'capture lines' $false "only $($run.Lines.Count) lines" }
    elseif ($odd.Count -gt 0) { Write-Report 'capture lines' $false "$($odd.Count) lines were not a name, a tab and a command" }
    else { Write-Report 'capture lines' $true '' }

    $run = Invoke-Check @('-SelfCheck') $selfCopy
    Test-Outcome 'self-check, a list with a name removed and a name added' $run 1 @(
      '^check-alias-names: extra in the list: zzfake$', '^check-alias-names: missing from the list: cat$', '; 1 extra, 1 missing, 0 changed\.$') @() @{
      '^check-alias-names: extra in the list: ' = 1; '^check-alias-names: missing from the list: ' = 1 }

    $run = Invoke-Check @('-SelfCheck') $changedCopy
    Test-Outcome 'self-check, a list with one command changed' $run 1 @(
      '^check-alias-names: changed: cat$', '; 0 extra, 0 missing, 1 changed\.$') @('extra in the list', 'missing from the list') @{
      '^check-alias-names: changed: ' = 1 }

    $run = Invoke-Check @('-SelfCheck') $casedCopy
    Test-Outcome 'self-check, a list with one command changed in case only' $run 1 @(
      '^check-alias-names: changed: cat$', '; 0 extra, 0 missing, 1 changed\.$') @('extra in the list', 'missing from the list') @{
      '^check-alias-names: changed: ' = 1 }
  } else {
    Write-Output 'SKIP capture, self-check on a changed list, self-check on a changed command: all are Windows-only.'
  }

  $run = Invoke-Check @($clean) $spacedCopy
  Test-Outcome 'a damaged list line' $run 2 @("^check-alias-names: Line $($spaceAt + 1) of the committed list is damaged") @('Get-ChildItem')

  $run = Invoke-Check @($clean) $countCopy
  Test-Outcome 'a wrong name count' $run 2 @("^check-alias-names: The committed list holds \d+ names and its '# Names:' line says 1\.$")

  $run = Invoke-Check @($clean) $repeatCopy
  Test-Outcome 'a repeated name' $run 2 @("^check-alias-names: Line $($spaceAt + 2) of the committed list repeats a name\.$") @('hits')

  if ($IsWindows) {
    $run = Invoke-Check @('-Capture') $moduleCopy
    Test-Outcome 'a module that fails to import, -Capture' $run 2 @('^check-alias-names: The module Broken\.Module could not be imported') @('\t')
    $run = Invoke-Check @('-SelfCheck') $moduleCopy
    Test-Outcome 'a module that fails to import, -SelfCheck' $run 2 @('^check-alias-names: The module Broken\.Module could not be imported') @('extra in the list', 'missing from the list')
  } else {
    Write-Output 'SKIP a module that fails to import: the case is Windows-only.'
  }

  $sampleHome = "x $($HOME.ToUpperInvariant()) y"
  $sampleProfile = "x $([Environment]::GetFolderPath('UserProfile').ToLowerInvariant()) y"
  $sampleWork = "x $($workFull.ToUpperInvariant()) y"
  Write-Report 'path guard fires on $HOME in another case' (Test-HoldsPrivatePath @('clean line', $sampleHome)) 'it did not'
  Write-Report 'path guard fires on the profile folder in another case' (Test-HoldsPrivatePath @($sampleProfile)) 'it did not'
  Write-Report 'path guard fires on the work folder in another case' (Test-HoldsPrivatePath @($sampleWork)) 'it did not'
  Write-Report 'path guard passes a clean line' (-not (Test-HoldsPrivatePath @('check-alias-names: 0 hits.', 'plant.ps1:3: Rd is an alias of Remove-Item'))) 'it fired'
} catch {
  # No message, path or line of the exception is printed: its text can hold a home path.
  if ($phase -eq 'setup') { Write-Report 'setup' $false 'the plants could not be built.' }
  else { Write-Report 'run' $false 'a case could not be run.' }
} finally {
  try {
    # A junction is removed on its own first: only the link goes, never what it pointed at.
    if ($junction -and (Test-Path -LiteralPath $junction)) { [IO.Directory]::Delete($junction) }
    if (Test-Path -LiteralPath $workFull) { Remove-Item -LiteralPath $workFull -Recurse -Force -ErrorAction Stop }
    # The parent goes only when this test made it and nothing else is in it ([IO.Directory]::Delete refuses a non-empty one).
    if (-not $parentExisted -and (Test-Path -LiteralPath $parentFull) -and @(Get-ChildItem -LiteralPath $parentFull -Force).Count -eq 0) {
      [IO.Directory]::Delete($parentFull)
    }
  } catch {
    Write-Report 'cleanup' $false 'the work folder could not be removed.'
  }
}

Write-Output "$($script:passed) passed, $($script:failed) failed."
if ($script:failed -eq 0) { exit 0 } else { exit 1 }
