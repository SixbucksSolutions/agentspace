#Requires -Version 7
# Test of scripts/plant-verdict.ps1 (E1.18-T01-S05, #0633; #0596). Process tool, not product (D28).
# RFC 2119 keywords; the capitals are load-bearing.
#
# Run: pwsh -NoProfile -File scripts/test-plant-verdict.ps1 [-Script <path>] [-Work <folder>]
#   -Script   The script under test, `plant-verdict.ps1` beside this script by default.
#   -Work     A folder that MUST NOT exist yet: the test makes it, writes its outputs in it, one folder to each
#             case, and removes it at the end, and also its parent when the test made that too and it is then
#             empty (the `target` folder of an extraction). `target/plant-verdict-test` of the checkout by
#             default. A folder that exists is never touched: the test prints one `FAIL setup` line and exits 1.
#
# What it does: writes made-up masked outputs into the work folder and runs the script on them as a child
# `pwsh -NoProfile -File <script> -Output <file or folder> -Plant <ID or tag>`. Each case is judged by the
# child's exit code and by whole lines it printed, compared with case. It prints `PASS <case>` or
# `FAIL <case>: <why>`, then a count line, and exits 0 when every case passed and 1 otherwise.
#
# The groups of cases, named by the first word of each:
#   place      A tag list is read wherever it stands in a bracket, in any bracket of the line, nested or beside
#              others, and in every form the case names of conformance/ and box/windows/tests hold.
#   note       A bracket that only mentions the word, or a note after a tag list, is no tag.
#   hidden     Nothing in a bracket hides a tagged PASS.
#   reason     A tag in a FAIL line's reason does not count where the script can tell, and the limit the
#              script's header names is as it says.
#   tag        A whole tag matches that tag alone; IDs are matched whole and by case.
#   two-plants An ID that names two whole tags is refused, with each tag in the line.
#   bare       A tag that is a bare ID counts for its plant, and is refused where it could mean two.
#   verdict    The exit codes and lines of a caught plant, a tagged pass, no tagged failure and a SKIPPED case.
#   no-verdict An output that is missing, empty or wrong, and a folder without a masked file, exit 2.
#   folder     Only the `*.masked.txt` files of a folder are read, and all of them.
#   path       No line the script printed holds the work folder, $HOME or the profile folder, in any case above.
#
# Rules this test keeps:
#   - It MUST NOT print a path, an exception message or any value on an error path. A failure to build or remove
#     the work folder prints one fixed `FAIL setup` or `FAIL cleanup` line, counts as a failure, and ends the test
#     with exit 1.
param(
  [string]$Script = (Join-Path $PSScriptRoot 'plant-verdict.ps1'),
  [string]$Work
)
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
if (-not $Work) { $Work = Join-Path $root 'target/plant-verdict-test' }
$workFull = [IO.Path]::GetFullPath($Work)
$scriptPath = [IO.Path]::GetFullPath($Script)
$pwshPath = [Environment]::ProcessPath
$utf8 = [Text.UTF8Encoding]::new($false)

# The forms a printed line MUST NOT hold. A form shorter than 4 characters (a bare `/`) is left out, since it
# would match every path.
$privateForms = @($workFull, $HOME, [Environment]::GetFolderPath('UserProfile')) |
  Where-Object { -not [string]::IsNullOrWhiteSpace($_) -and $_.Length -ge 4 } | Select-Object -Unique

$script:passed = 0
$script:failed = 0
$script:caseCount = 0
$script:pathSeen = 0

function Write-Report([string]$Name, [bool]$Ok, [string]$Why) {
  if ($Ok) { $script:passed++; Write-Output "PASS $Name" }
  else { $script:failed++; Write-Output "FAIL ${Name}: $Why" }
}

# Runs the script on an output and judges the exit code and the lines it MUST print, each a whole line.
function Test-Verdict([string]$Name, [string]$OutputPath, [string]$Plant, [int]$WantCode, [string[]]$WantLines) {
  $lines = @(& $pwshPath -NoProfile -File $scriptPath -Output $OutputPath -Plant $Plant 2>&1 | ForEach-Object { "$_" })
  $code = $LASTEXITCODE
  foreach ($l in $lines) {
    foreach ($p in $privateForms) { if ($l.IndexOf($p, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $script:pathSeen++ } }
  }
  if ($code -ne $WantCode) { Write-Report $Name $false "the exit code was $code, not $WantCode"; return }
  foreach ($w in $WantLines) {
    if ($lines -cnotcontains $w) { Write-Report $Name $false "no line is exactly '$w'"; return }
  }
  Write-Report $Name $true ''
}

# One case on a file of its own.
function Test-Lines([string]$Name, [string[]]$Lines, [string]$Plant, [int]$WantCode, [string[]]$WantLines) {
  $script:caseCount++
  $dir = Join-Path $workFull ('case-{0:d3}' -f $script:caseCount)
  [void](New-Item -ItemType Directory -Path $dir -ErrorAction Stop)
  $file = Join-Path $dir 'run.masked.txt'
  [IO.File]::WriteAllText($file, ($Lines -join "`n") + "`n", $utf8)
  Test-Verdict $Name $file $Plant $WantCode $WantLines
}

# A tagged PASS that MUST be seen beside a tagged FAIL: the run is refused, and the passing case is named.
function Test-PassSeen([string]$Name, [string]$CaseName, [string]$Plant) {
  Test-Lines $Name @("FAIL other (plant $Plant): no", "PASS $CaseName") $Plant 1 @('Tagged FAIL: 1', 'Tagged PASS: 1', "  Passed on its own plant: $CaseName")
}

# A line that MUST NOT count for the plant, whether it passed or failed.
function Test-NotTagged([string]$Name, [string]$CaseName, [string]$Plant) {
  Test-Lines "$Name, on a PASS" @("FAIL other (plant $Plant): no", "PASS $CaseName") $Plant 0 @('Tagged FAIL: 1', 'Tagged PASS: 0')
  Test-Lines "$Name, on a FAIL" @("FAIL ${CaseName}: no") $Plant 1 @('Tagged FAIL: 0', 'Untagged FAIL: 1')
}

if (Test-Path -LiteralPath $workFull) {
  Write-Output 'FAIL setup: the work folder exists already, and the test never touches a folder it did not make.'
  exit 1
}

$phase = 'setup'
# The work folder's parent, such as an extraction's `target`: removed at the end only when this test made it.
$parentFull = Split-Path -Parent $workFull
$parentExisted = Test-Path -LiteralPath $parentFull
try {
  [void](New-Item -ItemType Directory -Path $workFull -ErrorAction Stop)
  $phase = 'cases'

  # ---- Where a tag list stands ----
  $cardLines = @('PASS a deploy (D210 Y1, Y2; plants nt3-deploy-unnamed, nt4-x)', 'FAIL b deploy (plant nt3-deploy-unnamed): no')
  foreach ($p in 'nt3', 'nt3-deploy-unnamed') {
    Test-Lines "place the card's two lines, asked by $p" $cardLines $p 1 @('Tagged FAIL: 1', 'Tagged PASS: 1',
      '  Passed on its own plant: a deploy (D210 Y1, Y2; plants nt3-deploy-unnamed, nt4-x)',
      'Refused: 1 case(s) tagged with this plant passed. Explain each or correct its tag.')
  }
  Test-PassSeen 'place (plant <tag>)' 'x (plant nt3-a)' 'nt3-a'
  Test-PassSeen 'place (plants <tag>, <tag>), the second' 'x (plants nt1-z, nt3-a)' 'nt3-a'
  Test-PassSeen 'place (plants <tag>), one tag' 'x (plants nt3-a)' 'nt3-a'
  Test-PassSeen 'place (<words>; plant <tag>)' 'x (steps 4 to 7; The patch wait; D132; plant nt3-a)' 'nt3-a'
  Test-PassSeen 'place (<words>; plants <tag>, <tag>), the last' 'x (D210 Y4, Y9; plants nt2-b, lb10-c, nt3-a)' 'nt3-a'
  Test-PassSeen 'place (<words>, plant <tag>), after a comma' 'x (D210 Y4, plant nt3-a)' 'nt3-a'
  Test-PassSeen 'place a tag at the start of the name' '(plant nt3-a): bytes keep the session' 'nt3-a'
  Test-PassSeen 'place a tag before another bracket' 'x (plant nt3-a) (gap 3)' 'nt3-a'
  Test-PassSeen 'place a tag in the second bracket' 'x (D230 X1) (plant nt3-a)' 'nt3-a'
  Test-PassSeen 'place a tag in the second tagged bracket' '(plant fw1-b) (plant nt3-a): y' 'nt3-a'
  Test-PassSeen 'place a tag after a nested bracket' 'x (D210 Y1 (the first), Y2; plants nt3-a, nt4-b)' 'nt3-a'
  Test-PassSeen 'place a tag in a nested bracket' 'x (D210 (plant nt3-a) Y2)' 'nt3-a'
  Test-Lines 'place a FAIL counts with its tag after other words' @('FAIL x (D210 Y1; plants nt3-a, nt4-b): no') 'nt4-b' 0 @('Tagged FAIL: 1', 'Untagged FAIL: 0')
  Test-Lines 'place a FAIL counts with its tag in the second tagged bracket' @('FAIL (plant fw1-b) (plant nt3-a): y: no') 'nt3-a' 0 @('Tagged FAIL: 1', 'Untagged FAIL: 0')
  Test-Lines 'place a FAIL counts with a colon in its name before the tag' @('FAIL op.md#deploy: a run (plant nt3-a) (gap 3): no') 'nt3-a' 0 @('Tagged FAIL: 1', 'Untagged FAIL: 0')
  Test-Lines 'place a FAIL with no reason counts, as tag-results.ps1 writes it' @('FAIL tests/a.rs::x::y (plant nt3-a)') 'nt3-a' 0 @('Tagged FAIL: 1', 'Untagged FAIL: 0')

  # ---- What is no tag ----
  Test-NotTagged 'note (no plant: no <id> plant changes ...)' 'x (no plant: no nt3 plant changes this)' 'nt3'
  Test-NotTagged 'note (no plant: ... plants ...)' "x (no plant: none of nt3-a's plants nt3-a edits it)" 'nt3-a'
  Test-NotTagged 'note (Plant <tag>), in a capital' 'x (Plant nt3-a), no plant of the table' 'nt3-a'
  Test-NotTagged 'note (the plant <tag> ...)' 'x (the plant nt3-a leaves it)' 'nt3-a'
  Test-NotTagged 'note (a plant that ...)' 'x (a plant that is nt3-a leaves it)' 'nt3-a'
  Test-NotTagged 'note (each plant <tag>)' 'x (each plant nt3-a)' 'nt3-a'
  Test-NotTagged 'note a tag in no bracket' 'x plant nt3-a' 'nt3-a'
  Test-NotTagged 'note words after the tag list' 'x (plant pl02-place; P11 b)' 'P11'
  Test-NotTagged 'note words after the tag list, a tag among them' 'x (plant pl02-place; it leaves nt3-a, nt3-a too)' 'nt3-a'
  Test-Lines 'note the tag before a note still counts' @('FAIL x (plant pl02-place; P11 b): no') 'pl02' 0 @('Tagged FAIL: 1')

  # ---- What MUST NOT hide a tagged PASS ----
  Test-PassSeen 'hidden by words after the tag' 'x (plant nt3-a on Linux alone)' 'nt3-a'
  Test-PassSeen 'hidden by a colon after the tag' 'x (plant nt3-a: on Linux alone)' 'nt3-a'
  Test-PassSeen 'hidden by quotes' "x (plant 'nt3-a')" 'nt3-a'
  Test-PassSeen 'hidden by a semicolon between tags' 'x (plants pl02-place; nt3-a)' 'nt3-a'
  Test-PassSeen 'hidden by a semicolon, a tag whose ID has no number' 'x (plants pl02-place; is-not-emptied)' 'is-not-emptied'
  Test-PassSeen 'hidden by a semicolon, a bare ID' 'x (plants pl02-place; nt3)' 'nt3-a'
  Test-PassSeen 'hidden by the word and' 'x (plants pl02-place and nt3-a)' 'nt3-a'
  Test-PassSeen 'hidden by a bracket inside the list' 'x (plants pl02-place (the first), nt3-a)' 'nt3-a'
  Test-PassSeen 'hidden by a bracket that never closes' 'x (plant nt3-a' 'nt3-a'
  Test-PassSeen 'hidden by an open bracket before it' "x '(' is refused (plant nt3-a)" 'nt3-a'
  Test-PassSeen 'hidden by a closing bracket before it' 'a) x (plant nt3-a)' 'nt3-a'
  Test-PassSeen 'hidden by a colon before it' 'op.md: a (plant pl02-place): b (plant nt3-a)' 'nt3-a'

  # ---- A FAIL line's reason ----
  Test-Lines 'reason a tag after the name''s own tag' @('FAIL x (plant nt4-b): got (plant nt3-a): y') 'nt3-a' 1 @('Tagged FAIL: 0', 'Untagged FAIL: 1')
  Test-Lines 'reason a tag after (no plant: ...)' @('FAIL x (no plant: a control): got (plant nt3-a): y') 'nt3-a' 1 @('Tagged FAIL: 0', 'Untagged FAIL: 1')
  Test-Lines 'reason a tag that ends the line' @('FAIL x: got y (plant nt3-a)') 'nt3-a' 1 @('Tagged FAIL: 0', 'Untagged FAIL: 1')
  Test-Lines 'reason a tag that ends a SKIPPED line' @('FAIL x (plant nt3-a): no', 'SKIPPED y: no z (plant nt3-a)') 'nt3-a' 0 @('Tagged FAIL: 1', 'Tagged SKIPPED: 0')
  Test-Lines 'reason a bracket that never closes' @('FAIL x (plant nt3-a: no') 'nt3-a' 1 @('Tagged FAIL: 0', 'Untagged FAIL: 1')
  Test-Lines 'reason a second plant of the ID there does not refuse the ID' @('FAIL x (plant nt3-a): got (plant nt3-b): y') 'nt3' 0 @('Tagged FAIL: 1')
  Test-Lines 'reason the limit: a tag and a later colon, in a name with no tag' @('FAIL x: got (plant nt3-a): y') 'nt3-a' 0 @('Tagged FAIL: 1', 'Untagged FAIL: 0')

  # ---- An ID and a whole tag ----
  $gp = @('FAIL a (plant gp1-driver-no-gpu): no', 'FAIL b (plant gp1-2xl-gets-xl-type): no')
  Test-Lines 'tag a whole tag counts that tag alone' $gp 'gp1-driver-no-gpu' 0 @('Tagged FAIL: 1', 'Untagged FAIL: 1')
  Test-Lines 'tag a whole tag is not one that starts with it' @('FAIL a (plant nt3-a-late): no', 'FAIL b (plant nt3-ab): no') 'nt3-a' 1 @('Tagged FAIL: 0', 'Untagged FAIL: 2')
  Test-Lines 'tag a pass of a longer tag does not count' @('FAIL a (plant nt3-a): no', 'PASS b (plant nt3-a-late)') 'nt3-a' 0 @('Tagged FAIL: 1', 'Tagged PASS: 0')
  Test-Lines 'tag an ID is matched whole' @('FAIL a (plant pl10-expired): no') 'pl1' 1 @('Tagged FAIL: 0', 'Untagged FAIL: 1')
  Test-Lines 'tag an ID counts its one whole tag' @('FAIL a (plant R3-missing): no', 'FAIL b (plants R3-missing, R4-x): no') 'R3' 0 @('Plant R3', 'Tagged FAIL: 2')
  Test-Lines 'tag an ID is compared by case' @('FAIL a (plant r3-missing): no') 'R3' 1 @('Tagged FAIL: 0', 'Untagged FAIL: 1')
  Test-Lines 'tag a whole tag is compared by case' @('FAIL a (plant nt3-A): no') 'nt3-a' 1 @('Tagged FAIL: 0', 'Untagged FAIL: 1')

  # ---- An ID that names two plants ----
  $two = 'No verdict: The ID gp1 names 2 plants: gp1-2xl-gets-xl-type, gp1-driver-no-gpu. Give the whole tag.'
  Test-Lines 'two-plants both failed' $gp 'gp1' 2 @($two)
  Test-Lines 'two-plants one passed' @($gp[0], 'PASS b (D206; plant gp1-2xl-gets-xl-type)') 'gp1' 2 @($two)
  Test-Lines 'two-plants one is on a SKIPPED line' @($gp[0], 'SKIPPED b (plant gp1-2xl-gets-xl-type): no host') 'gp1' 2 @($two)
  Test-Lines 'two-plants in one tag list' @('FAIL a (plants gp1-driver-no-gpu, gp1-2xl-gets-xl-type): no') 'gp1' 2 @($two)
  Test-Lines 'two-plants of another ID do not matter' ($gp + 'FAIL c (plant nt3-a): no') 'nt3' 0 @('Tagged FAIL: 1', 'Untagged FAIL: 2')

  # ---- A tag that is a bare ID ----
  Test-Lines 'bare a FAIL counts for its ID' @('FAIL a (plant dk13): no') 'dk13' 0 @('Tagged FAIL: 1')
  Test-Lines 'bare a FAIL counts for its whole tag' @('FAIL a (plant dk13): no') 'dk13-rename' 0 @('Tagged FAIL: 1')
  Test-Lines 'bare a PASS counts for its whole tag' @('FAIL a (plant dk13-rename): no', 'PASS b (plant dk13)') 'dk13-rename' 1 @('Tagged FAIL: 1', 'Tagged PASS: 1', '  Passed on its own plant: b (plant dk13)')
  Test-Lines 'bare a PASS counts for its ID beside the whole tag' @('FAIL a (plant dk13-rename): no', 'PASS b (plant dk13)') 'dk13' 1 @('Tagged FAIL: 1', 'Tagged PASS: 1')
  Test-Lines 'bare beside two whole tags of the ID' ($gp + 'PASS c (plant gp1)') 'gp1-driver-no-gpu' 2 @(
    'No verdict: A case is tagged gp1 alone, which could mean 2 plants: gp1-2xl-gets-xl-type, gp1-driver-no-gpu. Give that case its whole tag.')
  Test-Lines 'bare beside another whole tag than the one asked for' @('FAIL a (plant gp1): no', $gp[1]) 'gp1-driver-no-gpu' 2 @(
    'No verdict: A case is tagged gp1 alone, which could mean 2 plants: gp1-2xl-gets-xl-type, gp1-driver-no-gpu. Give that case its whole tag.')

  # ---- The verdicts ----
  Test-Lines 'verdict caught' @('1 passed', 'FAIL a (plant pl03-renew): no', 'PASS b', 'FAIL c: no', 'PASS d (plant pl04-x)') 'pl03' 0 @(
    'Plant pl03', 'Tagged FAIL: 1', 'Tagged PASS: 0', 'Tagged SKIPPED: 0', 'Untagged FAIL: 1', 'Verdict: The plant was caught: every tagged case failed.')
  Test-Lines 'verdict no tagged failure' @('PASS a', 'FAIL b: no') 'pl03' 1 @('Tagged FAIL: 0', 'Untagged FAIL: 1', 'Refused: No case tagged with this plant failed, so the plant was not caught.')
  Test-Lines 'verdict only a tagged pass' @('PASS a (plant pl03-renew)') 'pl03' 1 @('Tagged PASS: 1', 'Refused: 1 case(s) tagged with this plant passed. Explain each or correct its tag.')
  Test-Lines 'verdict a tagged SKIPPED case' @('FAIL a (plant pl03-renew): no', 'SKIPPED b (plant pl03-renew): no host') 'pl03' 0 @('Tagged SKIPPED: 1',
    'Verdict: The plant was caught: every tagged case that ran failed, and 1 tagged case(s) were SKIPPED, so the run is incomplete.')

  # ---- No verdict ----
  Test-Lines 'no-verdict a wrong file' @('Pass a (plant pl03-renew)', ' FAIL b (plant pl03-renew): no', 'FAILS-AS-EXPECTED  c') 'pl03' 2 @('No verdict: The output holds no PASS or FAIL line.')
  Test-Lines 'no-verdict only a SKIPPED line' @('SKIPPED a (plant pl03-renew): no host') 'pl03' 2 @('No verdict: The output holds no PASS or FAIL line.')
  $empty = Join-Path $workFull 'empty.masked.txt'
  [IO.File]::WriteAllText($empty, '', $utf8)
  Test-Verdict 'no-verdict an empty file' $empty 'pl03' 2 @('No verdict: The output holds no PASS or FAIL line.')
  Test-Verdict 'no-verdict a missing file' (Join-Path $workFull 'missing.txt') 'pl03' 2 @('No verdict: The output does not exist.')

  # ---- A folder ----
  $folder = Join-Path $workFull 'folder'
  [void](New-Item -ItemType Directory -Path $folder -ErrorAction Stop)
  [IO.File]::WriteAllText((Join-Path $folder 'c.out'), "PASS c (plant gp1-driver-no-gpu)`n", $utf8)
  Test-Verdict 'folder with no masked file' $folder 'gp1' 2 @('No verdict: The folder holds no masked.txt file.')
  [IO.File]::WriteAllText((Join-Path $folder 'a.masked.txt'), "$($gp[0])`n", $utf8)
  Test-Verdict 'folder reads its masked files alone' $folder 'gp1' 0 @('Tagged FAIL: 1', 'Tagged PASS: 0')
  [IO.File]::WriteAllText((Join-Path $folder 'b.masked.txt'), "$($gp[1])`n", $utf8)
  Test-Verdict 'folder an ID with a plant in each of two files' $folder 'gp1' 2 @($two)

  Write-Report 'path no line the script printed holds a private path' ($script:pathSeen -eq 0) "$($script:pathSeen) lines held one"
}
catch {
  $script:failed++
  Write-Output "FAIL ${phase}: the test could not go on."
}
finally {
  try {
    if (Test-Path -LiteralPath $workFull) { Remove-Item -LiteralPath $workFull -Recurse -Force -ErrorAction Stop }
    if (-not $parentExisted -and (Test-Path -LiteralPath $parentFull) -and @(Get-ChildItem -LiteralPath $parentFull -Force).Count -eq 0) {
      Remove-Item -LiteralPath $parentFull -Force -ErrorAction Stop
    }
  }
  catch {
    $script:failed++
    Write-Output 'FAIL cleanup: the work folder could not be removed.'
  }
}

Write-Output "$($script:passed) passed, $($script:failed) failed"
if ($script:failed -gt 0) { exit 1 }
exit 0
