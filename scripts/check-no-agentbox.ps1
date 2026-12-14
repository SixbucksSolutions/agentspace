#Requires -Version 7
# RFC 2119 keywords; the capitals are load-bearing.
#
# The done-when check of E1.0-T05-S01 (#0308, D128): nothing of the box is left outside history.
# Process tool, not product (D28).
#
#   pwsh -NoProfile -File scripts\check-no-agentbox.ps1 [-Root <folder>]
#
#   -Root  The tree checked: a checkout, or a copy of one (an extracted `git archive`); the
#          checkout this script is in by default. Folders named .git and target are skipped.
#
# It checks two things, each by its shape, and prints one line per hit as `<path>:<line>: <kind>`,
# the path relative to the root and never the line's text, then one count line per check:
#   1. No line of any file outside the history class holds `agentbox`, compared without regard to
#      case.
#   2. No line of a Markdown (`.md`) or Rust (`.rs`) file outside the history class uses the bare
#      alias `agentspace` as an ssh host (D165 R5). Two shapes are matched, each bounded its own way:
#      - The ssh form: `ssh` at the line's start, or after white space, a quote, a backtick, `(`, `[`,
#        `{`, `|`, `;`, `&`, or a `\n`, `\r` or `\t` escape (a backslash and that letter, the backslash
#        not itself escaped by one before it), as in `"set -e\nssh agentspace true"`, `a&&ssh
#        agentspace`, `x;ssh agentspace` or `[ssh agentspace](x)`; then any ssh options, each a word
#        starting with `-` and optionally one value that does not (`ssh -L 1455:localhost:1455
#        agentspace`, `ssh -oBatchMode=yes agentspace`), then the host, optionally after a user
#        (`ssh ubuntu@agentspace`). `ssh` is a whole word on its left, so `openssh agentspace`,
#        `xssh agentspace` and `autossh agentspace` are not matched, and white space follows it, so
#        `ssh-copy-id agentspace` is not either. An escaped backslash before the letter
#        (`"\\nssh agentspace"`, a backslash then `nssh`) is not an escape and is not matched. A line is
#        read without knowing whether it sits in a Rust raw string, where `\n` is two characters and no
#        escape, so `r"\nssh agentspace"` is matched: that errs toward a hit, never a miss.
#        In this form, `agentspace` is a bare host when the character after it is not a host-name
#        character (`A` to `Z`, `a` to `z`, `0` to `9`, `_` or `-`), and is not a `.` followed by one
#        (which would make it the first label of a domain). So the line's end, white space, a quote, a
#        backtick, a parenthesis, `;`, `|`, a backslash (a Rust escape, as in
#        `"ssh agentspace\njournalctl"`), an opening brace (as in `format!("ssh agentspace{}", x)`) and
#        a `.` that ends a sentence all leave it bare. This rule of what follows `agentspace` is the
#        ssh form's alone.
#      - The Host form: an ssh config block's `Host agentspace` line, matched only as a whole config
#        line, bounded on both sides: with only spaces or tabs around its two words, it starts at the
#        line's start, after a quote or backtick, or after a `\n` or `\r` escape, and ends at the
#        line's end or at a `\n` or `\r` escape (as in a Rust string `"Host agentspace\n  HostName
#        ..."`). It is not bounded by what follows `agentspace` alone, since a Host form anchored only
#        that way would hit the operator's status label (`Host      agentspace
#        (agentspace-host-agentspace), ready`) and its `-Host agentspace` flag
#        (`agentspace-operator grow -Host agentspace -GiB 12`), neither of which is an ssh host.
#      `agentspace-project.<x>`, `agentspace-host.<x>`, `agentspace.example.com`, `agentspace_x`,
#      `agentspace2` and the word agentspace anywhere else are not matched. Rust source is read
#      because a message a program prints is written there (D144 C1): a test that asserts the bare
#      form is absent MUST build it in pieces (`format!("ssh {} ", "agentspace")`), so that no `.rs`
#      file outside the history class holds it whole.
#
# Exit codes: 0 when both checks find nothing; 1 when either finds a hit; 2 when the root holds no
# file to check, since a check that read nothing is never a pass.
param(
  [string]$Root = (Split-Path -Parent $PSScriptRoot)
)
$ErrorActionPreference = 'Stop'

# The history class, in one place: files that record what happened and are never rewritten (D128;
# AGENTS.md, "What this is"). Each entry is a path relative to the root with `/` separators; one
# that ends in `/` is a folder and everything under it.
$HistoryClass = @(
  'docs/decisions.md'
  'docs/runs/'
  'docs/handoff-*.md'
  'docs/how-it-was-built.md'
)

# Paths outside the history class that MUST keep the word, each with why, and no others (the
# architect's ruling (4) on E1.0-T05-S01). Every entry is a path relative to the root with `/`
# separators, and names one file.
$KeptOutsideHistory = [ordered]@{
  # The one-time scripts Terry ran to migrate the box's record (D111, D128): code that migrates an
  # old box's files, kept with their tests as the record of what they did.
  'scripts/approve-v10-us-east-2.ps1'      = 'D111''s one-time migration of the box''s record'
  'scripts/test-approve-v10-us-east-2.ps1' = 'The test of that migration'
  'scripts/retire-v10-box-record.ps1'      = 'D128''s one-time removal of the box''s record'
  'scripts/test-retire-v10-box-record.ps1' = 'The test of that removal'
  'conformance/operator/plants/patches/S6.patch' = 'Plants of retire-v10-box-record.ps1, the D128 migration script excluded under ruling (4)'
  'conformance/operator/plants/patches/S8.patch' = 'Plants of retire-v10-box-record.ps1, the D128 migration script excluded under ruling (4)'
  # A byte-for-byte copy of the template at commit 5d88698, which a test compares against
  # (conformance.md calls it historical).
  'crates/agentspace-sync/tests/fixtures/template-5d88698.yaml' = 'The template as it was at 5d88698'
  # This script, which names the word it looks for.
  'scripts/check-no-agentbox.ps1'          = 'This check'
}

function Test-PathIn([string]$Path, [string[]]$Patterns) {
  foreach ($p in $Patterns) {
    if ($p.EndsWith('/')) {
      if ($Path.StartsWith($p, [StringComparison]::Ordinal)) { return $true }
    } elseif ($Path -clike $p) {
      return $true
    }
  }
  return $false
}

$rootFull = (Resolve-Path -LiteralPath $Root).ProviderPath.TrimEnd('\', '/')
$skipFolders = @('.git', 'target')
$files = [System.Collections.Generic.List[string]]::new()
$stack = [System.Collections.Generic.Stack[string]]::new()
$stack.Push($rootFull)
while ($stack.Count -gt 0) {
  $dir = $stack.Pop()
  foreach ($d in [System.IO.Directory]::GetDirectories($dir)) {
    if ($skipFolders -notcontains [System.IO.Path]::GetFileName($d)) { $stack.Push($d) }
  }
  foreach ($f in [System.IO.Directory]::GetFiles($dir)) {
    $files.Add($f.Substring($rootFull.Length + 1).Replace('\', '/'))
  }
}
if ($files.Count -eq 0) {
  'check-no-agentbox: The root holds no file to check.'
  exit 2
}

$wordPattern = [regex]::new('agentbox', 'IgnoreCase')
# A bare host is `agentspace` followed by neither a host-name character nor a `.` and a host-name
# character (D165 R5): the two lookaheads name what MUST NOT follow it.
# The ssh form: `ssh`, any options (a word starting with `-`, with or without one value that does not),
# an optional `user@`, then the bare host. Its left boundary: the line's start, white space, a quote, a
# backtick, `(`, `[`, `{`, `|`, `;` or `&`, or a `\n`, `\r` or `\t` escape whose backslash is not escaped
# itself (an even run of backslashes, not after another, then the escape's), so that `ssh` is a whole word
# on its left.
$sshPattern = [regex]::new('(^|[\s`"''(\[{|;&]|(?<!\\)(?:\\\\)*\\[nrt])ssh(\s+-\S+(\s+[^\s-][^\s]*)?)*\s+([^\s@"''`]+@)?agentspace(?![A-Za-z0-9_-])(?!\.[A-Za-z0-9_-])')
# The Host form: a config block's `Host agentspace` line, alone on its line or bounded by a quote, a
# backtick or a `\n` or `\r` escape in a string, so that the operator's status label is not matched.
$hostPattern = [regex]::new('(^|["''`]|\\[nr])[ \t]*Host[ \t]+agentspace[ \t]*($|\\[nr])')

$wordHits = 0
$aliasHits = 0
$checked = 0
foreach ($rel in ($files | Sort-Object)) {
  if (Test-PathIn $rel $HistoryClass) { continue }
  $checked++
  $keep = Test-PathIn $rel @($KeptOutsideHistory.Keys)
  $text = [System.IO.File]::ReadAllText((Join-Path $rootFull $rel))
  $lines = $text -split "`r?`n"
  # Check 2 reads Markdown and Rust source alike (D144 C1).
  $readsAlias = $rel.EndsWith('.md', [StringComparison]::OrdinalIgnoreCase) -or
    $rel.EndsWith('.rs', [StringComparison]::OrdinalIgnoreCase)
  for ($i = 0; $i -lt $lines.Count; $i++) {
    if (-not $keep -and $wordPattern.IsMatch($lines[$i])) {
      "${rel}:$($i + 1): agentbox"
      $wordHits++
    }
    if ($readsAlias -and ($sshPattern.IsMatch($lines[$i]) -or $hostPattern.IsMatch($lines[$i]))) {
      "${rel}:$($i + 1): bare agentspace ssh host"
      $aliasHits++
    }
  }
}
if ($checked -eq 0) {
  'check-no-agentbox: No file outside the history class was checked.'
  exit 2
}
"check-no-agentbox: $checked files checked outside the history class."
"check-no-agentbox: $wordHits agentbox hits."
"check-no-agentbox: $aliasHits bare agentspace ssh host hits."
if ($wordHits -gt 0 -or $aliasHits -gt 0) { exit 1 }
exit 0
