# A plant's verdict, read from both sides (docs/architect.md, "A turn that builds", the plant lessons of
# v1.0-T00b and v1.0-T02; #0285). Process tool, not product (D28).
#
# RFC 2119 keywords; the capitals are load-bearing.
#
# Usage: pwsh -NoProfile -File scripts\plant-verdict.ps1 -Output <masked file or folder> -Plant <whole tag or ID>
#   -Output  The plant run's masked output: a file, or a folder, of which only the files named
#            `*.masked.txt` (scripts\live\wrap.ps1's one file a reader prints) are read. A run's raw
#            `.out`, `.err` and per-file `.log` files MUST NOT be passed or read.
#   -Plant   The plant's ID, such as `pl03`, or its whole tag, such as `pl03-renew`. Both are compared
#            case-sensitively. An ID is a tag's text before its first hyphen, so `pl1` never matches a case
#            tagged `pl10-expired`. A whole tag matches that tag alone, never one that only starts with it. An
#            ID that names two whole tags in the output is refused (exit 2): two plants can share an ID, as
#            `gp1-driver-no-gpu` and `gp1-2xl-gets-xl-type` do, so the whole tag SHOULD be given.
#
# It reads the harness's result lines (conformance/lease-cli/harness.ps1, Write-ConformanceResult), which
# start with `PASS `, `FAIL ` or `SKIPPED ` in capitals, case-sensitively, and the lines of
# conformance/new-host/plants/tag-results.ps1, which carry no reason. It prints the tagged FAIL count, the
# tagged PASS count with each passing case's name, the tagged SKIPPED count and the untagged FAIL count. It
# prints no path.
#
# How a tag is read (#0596):
#   - A tag list is a part of a bracket's contents that begins with `plant ` or `plants `, wherever it stands in
#     the bracket: `(plant pl03-renew)`, `(plants su1-a, ul4-b)` and `(D210 Y1, Y2; plants nt3-a, nt4-b)`. The
#     parts of a bracket are split on `;` and `,`. A nested bracket is read on its own and is no part of the one
#     around it. Every bracket of a line is read.
#   - A list's items are split on `,` and on the word `and`, and the first word of each is its tag. The list ends
#     at `;`, so a note after it, as in `(plant pl02-place; P11 b)`, is no tag. A part after the `;` that is a
#     whole tag and nothing else is still one, as in `(plants su1-a; ul4-b)`, when its ID ends in a number, or in a
#     number and a letter, or when it is the tag or the ID that -Plant asks for.
#   - A bracket that only mentions the word is no tag: `(no plant: no mm plant changes it)`, `(the plant ...)`,
#     `(a plant that ...)`.
#   - A tag that is a bare ID, `(plant dk13)`, names the plant of that ID: it counts for the ID and for its whole
#     tag. Where it could mean two whole tags, those of the output and the one asked for, the run is refused
#     (exit 2).
#   - A bracket that never closes is read to the end of a PASS line, so that it hides no pass. On a FAIL or
#     SKIPPED line it holds the reason too, so it is not read.
#   - A tag the mask replaced, `(plant <token>)`, cannot be read (conformance/operator/plants/README.md gives the
#     limit of a tag's length).
#
# Which tags of a FAIL or SKIPPED line are the case's (the harness prints `FAIL <name>: <reason>`), where "a
# colon" is one followed by a space or by the line's end:
#   - The first bracket of the line that holds a tag list, or that begins with `no plant`, is taken for the
#     name's. Tags are read up to the first colon after that bracket. What follows is the reason, and no tag in
#     it counts.
#   - When no colon comes after that bracket and one comes before it, the bracket is in the reason and does not
#     count. When no colon comes after it or before it, the line has no reason, and its tags count.
#   - THE LIMIT: A tag list in a reason counts when the case's name holds neither a tag list nor `(no plant ...)`
#     and a colon comes later in the reason, as in `FAIL <name>: got (plant pl03-renew): <more>`. It cannot be
#     told apart from a tag in a name that holds a colon of its own. A reason MUST NOT carry `(plant`.
#
# Exit codes:
#   0  At least one tagged case FAILED and no tagged case PASSED: the plant was caught by its cases and
#      by none that were meant to fail on it.
#   1  No tagged case failed, or any tagged case passed. A tagged pass is never a verdict (#0285: 11
#      tagged cases passed on their own plants, and a count of failures alone missed them); each is named,
#      and it MUST be explained or its tag corrected before the plant counts.
#   2  No verdict could be read: the output is missing, is empty, or holds no PASS or FAIL line at all, or
#      it holds two whole tags that the ID given, or a bare ID in a tag, could mean; each is named. An empty
#      or wrong file never reads as a verdict. A tagged SKIPPED case is reported and does not change the exit
#      code, since the run's own exit 2 says it was incomplete.
#
# The verdict counts untagged failures only to report them: they are the plant's collateral, or the
# head's own fault, and the caller reads them from the masked file.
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

$tagShape = '[A-Za-z][A-Za-z0-9]*(?:-[A-Za-z0-9]+)*'

# A line's brackets in the order they open, each with where it opens and closes and its own text, a nested
# bracket's text left out. A bracket that never closes has Close -1 and the text to the line's end.
function Get-LineBrackets([string]$Line) {
  $all = [System.Collections.Generic.List[object]]::new()
  $open = [System.Collections.Generic.Stack[object]]::new()
  for ($i = 0; $i -lt $Line.Length; $i++) {
    $c = $Line[$i]
    if ($c -eq [char]'(') {
      if ($open.Count -gt 0) { [void]$open.Peek().Text.Append(' ') }
      $b = [pscustomobject]@{ Open = $i; Close = -1; Text = [System.Text.StringBuilder]::new() }
      $all.Add($b)
      $open.Push($b)
    }
    elseif ($c -eq [char]')') { if ($open.Count -gt 0) { $open.Pop().Close = $i } }
    elseif ($open.Count -gt 0) { [void]$open.Peek().Text.Append($c) }
  }
  foreach ($b in $all) { $b }
}

# The tags in one bracket's own text.
function Get-BracketTags([string]$Text) {
  $listSeen = $false
  foreach ($part in ($Text -split ';')) {
    $inList = $false
    foreach ($item in ($part -split ',|\sand\s')) {
      $item = $item.Trim()
      if ($item -cmatch '^plants?\s+(.*)$') {
        $inList = $true
        $listSeen = $true
        $item = $Matches[1]
      }
      if ($inList) {
        if ($item -cmatch "^[``'""]*($tagShape)") { $Matches[1] }
      }
      elseif ($listSeen -and ($item -cmatch '^[A-Za-z]+[0-9]+[a-z]?(?:-[A-Za-z0-9]+)+$' -or $item -cin $Plant, ($Plant -split '-')[0])) { $item }
    }
  }
}

# The tags of one result line's case.
function Get-CaseTags([string]$Kind, [string]$Line) {
  if (-not $Line.Contains('plant')) { return }
  $brackets = @(foreach ($b in (Get-LineBrackets $Line)) {
      $text = $b.Text.ToString()
      [pscustomobject]@{ Open = $b.Open; Close = $b.Close; Tags = @(Get-BracketTags $text); None = $text -cmatch '^\s*no plant\b' }
    })
  if ($Kind -ceq 'PASS') { return @($brackets | ForEach-Object { $_.Tags }) }
  $closed = @($brackets | Where-Object { $_.Close -ge 0 })
  $first = $closed | Where-Object { $_.None -or $_.Tags.Count -gt 0 } | Select-Object -First 1
  if (-not $first) { return }
  $colon = [regex]':(?=\s|$)'
  $until = $Line.Length
  $end = $colon.Match($Line, $first.Close)
  if ($end.Success) { $until = $end.Index }
  elseif ($colon.IsMatch($Line.Substring(0, $first.Open))) { return }
  @($closed | Where-Object { $_.Open -lt $until } | ForEach-Object { $_.Tags })
}

$cases = [System.Collections.Generic.List[object]]::new()
$resultLines = 0
foreach ($f in $files) {
  foreach ($line in [System.IO.File]::ReadLines($f.FullName)) {
    $kind = if ($line -cmatch '^PASS ') { 'PASS' } elseif ($line -cmatch '^FAIL ') { 'FAIL' } elseif ($line -cmatch '^SKIPPED ') { 'SKIPPED' } else { continue }
    if ($kind -ne 'SKIPPED') { $resultLines++ }
    $cases.Add([pscustomobject]@{ Kind = $kind; Line = $line; Tags = @(Get-CaseTags $kind $line) })
  }
}

if ($resultLines -eq 0) {
  'No verdict: The output holds no PASS or FAIL line.'
  exit 2
}

# The whole tags the ID could mean: those of the output, and the one asked for. Every compare is by case.
$id = ($Plant -split '-')[0]
$byId = $Plant -ceq $id
$whole = [System.Collections.Generic.SortedSet[string]]::new([StringComparer]::Ordinal)
if (-not $byId) { [void]$whole.Add($Plant) }
$bare = $false
foreach ($c in $cases) {
  foreach ($t in $c.Tags) {
    if ($t -ceq $id) { $bare = $true }
    elseif ($t.StartsWith("$id-", [StringComparison]::Ordinal)) { [void]$whole.Add($t) }
  }
}
if ($whole.Count -gt 1 -and $byId) {
  "No verdict: The ID $id names $($whole.Count) plants: $($whole -join ', '). Give the whole tag."
  exit 2
}
if ($whole.Count -gt 1 -and $bare) {
  "No verdict: A case is tagged $id alone, which could mean $($whole.Count) plants: $($whole -join ', '). Give that case its whole tag."
  exit 2
}

# From here the ID means one plant: its bare form counts, and by the ID its one whole tag does too.
$wanted = @($id, $Plant) + @(if ($byId) { $whole })
$taggedFail = 0
$taggedSkipped = 0
$untaggedFail = 0
$taggedPass = [System.Collections.Generic.List[string]]::new()
foreach ($c in $cases) {
  if (@($c.Tags | Where-Object { $wanted -ccontains $_ }).Count -gt 0) {
    switch ($c.Kind) {
      'FAIL' { $taggedFail++ }
      'PASS' { $taggedPass.Add($c.Line.Substring(5).TrimEnd()) }
      'SKIPPED' { $taggedSkipped++ }
    }
  }
  elseif ($c.Kind -eq 'FAIL') { $untaggedFail++ }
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
