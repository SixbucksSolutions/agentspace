#Requires -Version 7
# Puts each case's plant tag on its result line, so scripts\plant-verdict.ps1 can read a run of the sync
# crate's tests or of box/tests (E1.0-T05-S02, #0303; D132). Process tool, not product (D28).
#
# RFC 2119 keywords; the capitals are load-bearing.
#
# Usage: pwsh -NoProfile -File conformance\new-host\plants\tag-results.ps1 -Output <masked file>
#          -Source <checkout> -Out <file>
#   -Output  A run's masked output (scripts\live\wrap.ps1's `<Name>.masked.txt`): `cargo test` result lines,
#            `test <path>::<name> ... ok|FAILED|ignored`, and `python3 -m unittest -v` result lines,
#            `<name> (<module>.<Class>.<name>) ... ok|FAIL|ERROR|skipped ...`. A run's raw `.out` and `.err`
#            MUST NOT be passed.
#   -Source  The tree the run was built from (a `git archive` of the head, or of a planted head): the tags
#            are read from its sources, never from the run.
#   -Out     The file to write, one line per case: `PASS <case>`, `FAIL <case>` or `SKIPPED <case>`, then the
#            case's tag when it has one. It is the file plant-verdict.ps1 reads with -Output.
#
# A Rust case's tag is the first `(plant ...)` or `(plants ...)` in the `///` doc comment just above its
# `fn`, in crates/agentspace-sync's src and tests. A Python case's tag is the first one in a comment of
# its body, in box/tests/test_agentspace_install.py, keyed by its class and name. A case whose result line
# appears more than once (a rig's child echoes its own) counts once, as FAIL when any of its lines failed.
# It prints the counts of cases read and tagged, and no path; it exits 2 when it read no result line, so
# an empty run never reads as a verdict.
param(
  [Parameter(Mandatory)][string]$Output,
  [Parameter(Mandatory)][string]$Source,
  [Parameter(Mandatory)][string]$Out
)
$ErrorActionPreference = 'Stop'
$tagRx = [regex]'\(plants? [^)]*\)'

# Rust: <fn name> -> tag.
$rust = @{}
$rustRoot = Join-Path $Source 'crates\agentspace-sync'
foreach ($f in Get-ChildItem -LiteralPath $rustRoot -Recurse -File -Filter '*.rs') {
  $lines = [IO.File]::ReadAllLines($f.FullName)
  for ($i = 0; $i -lt $lines.Count; $i++) {
    if ($lines[$i] -match '^\s*(?:pub(?:\([a-z]+\))? )?fn ([a-z0-9_]+)\s*\(') {
      $name = $Matches[1]
      $doc = @()
      for ($j = $i - 1; $j -ge 0; $j--) {
        $t = $lines[$j].Trim()
        if ($t.StartsWith('///')) { $doc = @($t) + $doc }
        elseif ($t.StartsWith('#[')) { continue }
        else { break }
      }
      $m = $tagRx.Match(($doc -join ' '))
      if ($m.Success) {
        if ($rust.ContainsKey($name) -and $rust[$name] -ne $m.Value) { throw "Two Rust cases named $name carry different tags." }
        $rust[$name] = $m.Value
      }
    }
  }
}

# Python: <Class>.<name> -> tag.
$py = @{}
$pyFile = Join-Path $Source 'box\tests\test_agentspace_install.py'
$class = ''
$case = ''
foreach ($l in [IO.File]::ReadAllLines($pyFile)) {
  if ($l -match '^class (\w+)') { $class = $Matches[1]; $case = ''; continue }
  if ($l -match '^    def (\w+)\(') { $case = if ($Matches[1].StartsWith('test_')) { "$class.$($Matches[1])" } else { '' }; continue }
  if ($l -match '^\S') { $case = ''; continue }
  if ($case -and $l.TrimStart().StartsWith('#') -and -not $py.ContainsKey($case)) {
    $m = $tagRx.Match($l)
    if ($m.Success) { $py[$case] = $m.Value }
  }
}

# The results, in the order first seen.
$results = [ordered]@{}
foreach ($l in [IO.File]::ReadLines((Resolve-Path -LiteralPath $Output).Path)) {
  $name = $null; $kind = $null; $tag = ''
  if ($l -cmatch '^test (\S+) \.\.\. (ok|FAILED|ignored)\s*$') {
    $name = $Matches[1]
    $kind = @{ ok = 'PASS'; FAILED = 'FAIL'; ignored = 'SKIPPED' }[$Matches[2]]
    $fn = ($name -split '::')[-1]
    if ($rust.ContainsKey($fn)) { $tag = $rust[$fn] }
  }
  elseif ($l -cmatch '^(test_\w+) \(([\w.]+)\) \.\.\. (ok|FAIL|ERROR|skipped)') {
    $parts = $Matches[2] -split '\.'
    $cls = if ($parts[-1] -eq $Matches[1]) { $parts[-2] } else { $parts[-1] }
    $name = "$cls.$($Matches[1])"
    $kind = @{ ok = 'PASS'; FAIL = 'FAIL'; ERROR = 'FAIL'; skipped = 'SKIPPED' }[$Matches[3]]
    if ($py.ContainsKey($name)) { $tag = $py[$name] }
  }
  if (-not $name) { continue }
  if ($results.Contains($name)) {
    if ($kind -eq 'FAIL') { $results[$name].kind = 'FAIL' }
  }
  else { $results[$name] = @{ kind = $kind; tag = $tag } }
}
if ($results.Count -eq 0) {
  'No result line was read.'
  exit 2
}
$text = foreach ($k in $results.Keys) { ("$($results[$k].kind) $k $($results[$k].tag)").TrimEnd() }
[IO.File]::WriteAllText($Out, (($text -join "`n") + "`n"), [Text.UTF8Encoding]::new($false))
"Cases read: $($results.Count); tagged: $(@($results.Values | Where-Object { $_.tag }).Count)"
exit 0
