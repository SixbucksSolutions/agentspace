# A plant's verdict, read from both sides (docs/architect.md, "A turn that builds", the plant lessons of
# v1.0-T00b and v1.0-T02; #0285). Process tool, not product (D28).
#
# RFC 2119 keywords; the capitals are load-bearing.
#
# Usage: pwsh -NoProfile -File scripts\plant-verdict.ps1 -Output <masked file or folder> -Plant <plNN>
#   -Output  The plant run's masked output: a file, or a folder, of which only the files named
#            `*.masked.txt` (scripts\live\wrap.ps1's one file a reader prints) are read. A run's raw
#            `.out`, `.err` and per-file `.log` files MUST NOT be passed or read.
#   -Plant   The plant's id, such as `pl03`, or its whole name, such as `pl03-renew`. A case is tagged with
#            it when its name carries `(plant <id>-<name>)` or `(plants <id>-<name>, <id>-<name>)`, the
#            form of conformance/lease-cli/test-stable-alias-lease-commands.ps1. The id is matched whole,
#            so `pl1` never matches a case tagged `pl10-expired`. A tag list is split on `,` and `;`, and
#            the first word of each item is its tag, so a note after `;`, as in `(plant pl02-place; P11 b)`,
#            does not hide the tag.
#
# It reads the harness's result lines (conformance/lease-cli/harness.ps1, Write-ConformanceResult), which
# start with `PASS `, `FAIL ` or `SKIPPED ` in capitals, case-sensitively. A line's tag is the first
# `(plant ...)` or `(plants ...)` in it. It prints the tagged FAIL count, the tagged PASS count with each
# passing case's name, the tagged SKIPPED count and the untagged FAIL count. It prints no path.
#
# Exit codes:
#   0  At least one tagged case FAILED and no tagged case PASSED: the plant was caught by its cases and
#      by none that were meant to fail on it.
#   1  No tagged case failed, or any tagged case passed. A tagged pass is never a verdict (#0285: 11
#      tagged cases passed on their own plants, and a count of failures alone missed them); each is named,
#      and it MUST be explained or its tag corrected before the plant counts.
#   2  No verdict could be read: the output is missing, is empty, or holds no PASS or FAIL line at all.
#      An empty or wrong file never reads as a verdict. A tagged SKIPPED case is reported and does not
#      change the exit code, since the run's own exit 2 says it was incomplete.
#
# A tag that names the plant in a FAIL line's reason and not in its name cannot be told apart from a tag
# in its name, since the harness prints `FAIL <name>: <reason>`; case names MUST NOT carry `(plant` in
# a reason. The verdict counts untagged failures only to report them: they are the plant's collateral,
# or the head's own fault, and the caller reads them from the masked file.
param(
  [Parameter(Mandatory)][string]$Output,
  [Parameter(Mandatory)][ValidatePattern('^[A-Za-z][A-Za-z0-9]*(-[A-Za-z0-9-]+)?$')][string]$Plant
)
$ErrorActionPreference = 'Stop'

if (Test-Path -LiteralPath $Output -PathType Container) {
  $files = @(Get-ChildItem -LiteralPath $Output -File -Filter '*.masked.txt' | Sort-Object Name)
  if ($files.Count -eq 0) {
    'No verdict: The folder holds no masked.txt file.'
    exit 2
  }
}
elseif (Test-Path -LiteralPath $Output -PathType Leaf) {
  $files = @(Get-Item -LiteralPath $Output)
}
else {
  'No verdict: The output does not exist.'
  exit 2
}

$tagRx = [regex]'\(plants? ([^)]*)\)'
$taggedFail = 0
$taggedSkipped = 0
$untaggedFail = 0
$taggedPass = [System.Collections.Generic.List[string]]::new()
$resultLines = 0
foreach ($f in $files) {
  foreach ($line in [System.IO.File]::ReadLines($f.FullName)) {
    $kind = if ($line -cmatch '^PASS ') { 'PASS' } elseif ($line -cmatch '^FAIL ') { 'FAIL' } elseif ($line -cmatch '^SKIPPED ') { 'SKIPPED' } else { continue }
    if ($kind -ne 'SKIPPED') { $resultLines++ }
    $tagged = $false
    $m = $tagRx.Match($line)
    if ($m.Success) {
      foreach ($t in ($m.Groups[1].Value -split '[,;]')) {
        $t = ($t.Trim() -split '\s+')[0]
        if ($t -ceq $Plant -or $t.StartsWith("$Plant-", [StringComparison]::Ordinal)) { $tagged = $true; break }
      }
    }
    if ($tagged) {
      switch ($kind) {
        'FAIL' { $taggedFail++ }
        'PASS' { $taggedPass.Add($line.Substring(5).TrimEnd()) }
        'SKIPPED' { $taggedSkipped++ }
      }
    }
    elseif ($kind -eq 'FAIL') { $untaggedFail++ }
  }
}

if ($resultLines -eq 0) {
  'No verdict: The output holds no PASS or FAIL line.'
  exit 2
}

"Plant $Plant"
"Tagged FAIL: $taggedFail"
"Tagged PASS: $($taggedPass.Count)"
foreach ($n in $taggedPass) { "  Passed on its own plant: $n" }
"Tagged SKIPPED: $taggedSkipped"
"Untagged FAIL: $untaggedFail"

if ($taggedPass.Count -gt 0) {
  "Refused: $($taggedPass.Count) case(s) tagged with this plant passed. Explain each or correct its tag."
  exit 1
}
if ($taggedFail -lt 1) {
  'Refused: No case tagged with this plant failed, so the plant was not caught.'
  exit 1
}
if ($taggedSkipped -gt 0) {
  "Verdict: The plant was caught: every tagged case that ran failed, and $taggedSkipped tagged case(s) were SKIPPED, so the run is incomplete."
}
else {
  'Verdict: The plant was caught: every tagged case failed.'
}
exit 0
