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
#      alias `agentspace` as an ssh host (D165 R5, D169 X3). "A host" below is that alias, in any letter
#      case (`Agentspace`, `AGENTSPACE`), with or without a `user@` before it and with or without a `:path`
#      after it. A tool's name and the word `Host` are matched only as written here, so `SSH agentspace` and
#      `host agentspace` are not matched. Two shapes are matched, each bounded its own way:
#      - The command form: one of the tools `ssh`, `scp`, `sftp`, `rsync`, `ssh-copy-id` and `autossh`,
#        in three ways, each bounded on the left alike. The tool is at the line's start, or after white
#        space, a quote, a backtick, `(`, `[`, `{`, `|`, `;`, `&`, or a `\n`, `\r` or `\t` escape (a
#        backslash and that letter, the backslash not itself escaped by one before it), as in
#        `"set -e\nssh agentspace true"`, `a&&ssh agentspace`, `x;ssh agentspace` or `[ssh agentspace](x)`.
#        It is a whole word on its left, so `openssh agentspace` and `xssh agentspace` are not matched, and
#        white space follows it. An escaped backslash before the letter (`"\\nssh agentspace"`, a backslash
#        then `nssh`) is not an escape and is not matched. A line is read without knowing whether it sits in
#        a Rust raw string, where `\n` is two characters and no escape, so `r"\nssh agentspace"` is matched:
#        that errs toward a hit, never a miss.
#        a. The host directly after the tool and its options, for all six tools (`sftp agentspace`,
#           `ssh-copy-id -i k.pub ubuntu@agentspace`, `autossh -M 0 -N agentspace`, `scp agentspace:/tmp/x
#           .`). An option is a word starting with `-`, or with a quote and then `-` (`ssh "-o" "A B"
#           agentspace`, `ssh "-oBatchMode=yes" agentspace`), and optionally one value that does not start so
#           (`ssh -L 1455:localhost:1455 agentspace`, `ssh -oBatchMode=yes agentspace`). A word is read with
#           its quotes: a quoted run holds its spaces, so an option's value in quotes is one value, in double
#           quotes, single quotes or a Rust string's escaped double quotes (`ssh -o "A B" agentspace`, `ssh -o
#           'A B C' agentspace`, `ssh -o \"A B\" agentspace`, and glued to its flag, `ssh -o"A B" agentspace`,
#           `ssh -oProxyCommand="a b c" agentspace`). An unquoted host is bare when the character after it is
#           not a host-name character (`A` to `Z`, `a` to `z`, `0` to `9`, `_` or `-`), and is not a `.`
#           followed by one (which would make it the first label of a domain). So the line's end, white
#           space, a quote, a backtick, a parenthesis, `;`, `|`, `:`, a backslash (a Rust escape, as in
#           `"ssh agentspace\njournalctl"`), an opening brace (as in `format!("ssh agentspace{}", x)`) and a
#           `.` that ends a sentence all leave it bare. A word before the host that is neither an option nor
#           an option's value ends the match, as `ssh $OPTS agentspace` shows (see the limits below).
#        b. The host in quotes, with a `user@` inside them or before them, wherever (a) allows a host
#           (`ssh "agentspace"`, `ssh 'ubuntu@agentspace'`, `ssh ubuntu@"agentspace"`, and in a Rust string
#           `"ssh \"agentspace\" true"` and `"ssh \'agentspace\' true"`: an escaped quote counts as a quote).
#           The user before the quotes may itself hold quoted runs without white space (`ssh
#           "$USER"@agentspace`, `ssh 'ubuntu'@agentspace`, `ssh "ubuntu"@"agentspace"`). The quote of the same
#           kind closes the host right after the alias or its `:path`, and the rule of (a) for what follows a
#           bare host follows the closing quote, so `ssh "agentspace is a word"`, `ssh
#           "agentspace-project.x"`, `ssh "agentspace"-host.x` and `ssh "agentspace.example.com"` are not
#           matched, and neither is a quote of the other kind (`ssh "agentspace'`).
#        c. For `scp` and `rsync` alone, the host after one or more other words of the command, options
#           and operands (`scp x agentspace:/tmp`, `scp -r a b ubuntu@agentspace:/tmp`, `rsync -a -e "ssh -i
#           k" x/ ubuntu@agentspace:/tmp`, `scp x agentspace:`), and then only with the host's `:`. A quoted
#           host there has its `:` inside the quotes or right after the closing quote (`scp x
#           "agentspace:/tmp/a b"`, `scp x "agentspace":/tmp`, `scp x ubuntu@"agentspace":/tmp`). Such a word
#           does not cross `|`, `;`, `&` or a backtick outside quotes. Without the `:`, after an operand, the
#           word is a local file's name or prose, so `scp copies it to agentspace`, `scp x agentspace` and
#           `scp target/agentspace host:/x` are not matched: a later `scp` or `rsync` operand that names the
#           alias without a `:` is not seen, since it names a local file. It is otherwise right after a flag:
#           the check cannot know which flags take a value, and reads the word after any flag as that flag's
#           value, so `scp -r dir agentspace` and `rsync -a target/ agentspace` are hits, by (a). That errs
#           toward a hit. A prose line that names `agentspace:` after `scp` or `rsync` is a hit as well
#           (`scp copies it to agentspace: the host`).
#      - The Host form: an ssh config block's `Host agentspace` line (the alias in any letter case),
#        matched only as a whole config line, bounded on both sides: with only spaces or tabs around its two
#        words, it starts at the line's start, after a quote or backtick, or after a `\n` or `\r` escape,
#        and ends at the line's end or at a `\n` or `\r` escape (as in a Rust string `"Host agentspace\n
#        HostName ..."`). It is not bounded by what follows `agentspace` alone, since a Host form anchored
#        only that way would hit the operator's status label (`Host      agentspace
#        (agentspace-host-agentspace), ready`) and its `-Host agentspace` flag
#        (`agentspace-operator grow -Host agentspace -GiB 12`), neither of which is an ssh host.
#      `agentspace-project.<x>`, `agentspace-host.<x>`, `agentspace.example.com`, `agentspace_x`,
#      `agentspace2` and the word agentspace anywhere else are not matched. Rust source is read
#      because a message a program prints is written there (D144 C1): a test that asserts the bare
#      form is absent MUST build it in pieces (`format!("ssh {} ", "agentspace")`), so that no `.rs`
#      file outside the history class holds it whole.
#      Out of its reach, each shown so by a `not caught` case of the test (D169 X3): Rust's
#      `Command::new("ssh")` with the host as a later `.arg(...)`; a quoted host in a config block
#      (`Host "agentspace"`); a command split over lines; a word before the host that is neither an option
#      nor an option's value (`ssh $OPTS agentspace`), for `ssh`, `sftp`, `ssh-copy-id` and `autossh`, and
#      for `scp` and `rsync` when the host has no `:`; escaped quotes nested inside a quoted value (`ssh -o
#      "a \"b c\" d" agentspace`); twice-escaped quotes in a Rust string (`"bash -c \"ssh \\\"agentspace\\\"\""`);
#      a quoted tool name (`"ssh" agentspace`); and a stray quote that pairs with a later one on the line,
#      which makes a quoted run of what lies between them and so hides the host (`scp it's agentspace:/tmp
#      isn't`). A line that holds one of them is not a hit, which is a limit and not a wanted answer.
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
# Check 2's command form is built from named pieces, each a regex source, and joined into three patterns
# below (D165 R5, D169 X3). The line's start, then the pieces in the order they stand in a command.
#
# The left boundary of the tool: the line's start, white space, a quote, a backtick, `(`, `[`, `{`, `|`,
# `;` or `&`, or a `\n`, `\r` or `\t` escape whose backslash is not escaped itself (an even run of
# backslashes, not after another, then the escape's), so that the tool is a whole word on its left.
$sshLeft = '(?:^|[\s`"''(\[{|;&]|(?<!\\)(?:\\\\)*\\[nrt])'
# The six tools. The longer names come first, so that `ssh-copy-id` is not read as `ssh`.
$sshTool = '(?:ssh-copy-id|autossh|ssh|scp|sftp|rsync)'
# The two tools whose operands name a host with a `:`.
$copyTool = '(?:scp|rsync)'
# The alias in any letter case. The case-blind group ends at its closing parenthesis, so the tool's name
# and the word `Host` stay as they are.
$aliasName = '(?i:agentspace)'
# A bare host is the alias followed by neither a host-name character nor a `.` and a host-name character
# (D165 R5): the two lookaheads name what MUST NOT follow it.
$bareEnd = '(?![A-Za-z0-9_-])(?!\.[A-Za-z0-9_-])'
# A user and its `@`, in the plain form and inside a quoted host: a run of characters that are not white
# space, `@`, a quote or a backtick.
$userIn = '(?>[^\s@"''`]+)@'
# A user and its `@` before a host, in the quote-aware forms: the same, and a quoted run without white space
# may stand in it (`"$USER"@`, `'ubuntu'@`). The group is atomic.
$userAt = '(?>(?:"[^"\s]*"|''[^''\s]*''|[^\s@"''`])+)@'
# A quoted run, with its spaces. A double-quoted run also covers a Rust string's escaped quotes
# (`\"A B\"`: the backslash is a plain character before the run, and a last one inside it), and a
# single-quoted run its escaped single quotes alike.
$dqRun = '"[^"]*"'
$sqRun = '''[^'']*'''
# An option's start: a `-`, after an optional quote, itself after an optional backslash (`-o`, `"-o"`,
# `\"-o\"`). An option's value MUST NOT start so, or one word could be read both as an option and as a
# value, and a line of such words would make the match exponential.
$optStart = '(?:\\?["''])?-'
# One word of a command: quoted runs and plain characters, up to white space outside a quote. A plain
# character is not `|`, `;`, `&` or a backtick, so an operand never crosses them outside a quote. A quote
# opens a quoted run when one closes on the line, and is a plain character when none does. A stray quote
# that pairs with a later one on the line therefore makes a run of what lies between them, and hides a
# host there (`scp it's agentspace:/tmp isn't`). The group is atomic, so a hostile line cannot make it
# backtrack.
$wordRun = '(?>(?:' + $dqRun + '|' + $sqRun + '|[^\s"''`|;&]|["''])+)'
# An option: a word that starts so and goes on past its `-`, read whole from its first character, so that a
# quote that opens it closes it (`"-o"`, not `"-o" "`). A `-` alone is no option, as in the plain form.
$optWord = '(?=' + $optStart + '[^\s|;&`])' + $wordRun
# A quoted host: the alias in quotes of one kind (an escaped quote, in a Rust string, counts as a quote),
# after an optional user inside the quotes. The closing quote of the same kind MUST follow the alias or
# its path, and the same two lookaheads as a bare host's follow it, so `"agentspace is a word"`,
# `"agentspace-project.x"` and `"agentspace"-host.x` are not hosts. The `:path` is inside the quotes, and
# optional when $NeedPath is false. When it is true, the host MUST have a `:`, inside the quotes or right
# after the closing quote (`"agentspace":/tmp`).
function Get-QuotedHost([bool]$NeedPath) {
  $kinds = foreach ($mark in @('"', '''')) {
    $edge = '\\?' + $mark
    $inside = '[^' + $mark + ']*'
    if ($NeedPath) { $tail = '(?::' + $inside + $edge + $bareEnd + '|' + $edge + ':)' }
    else { $tail = '(?::' + $inside + ')?' + $edge + $bareEnd }
    $edge + '(?:' + $userIn + ')?' + $aliasName + $tail
  }
  '(?:' + ($kinds -join '|') + ')'
}
$quotedHost = Get-QuotedHost $false
$quotedHostPath = Get-QuotedHost $true
# The three are compiled: a hostile line of thousands of `scp` words, each a start, ran about 4 times
# faster so.
# Pattern 1, the plain form, as it stood for `ssh` alone and now for the six tools: any options (a word
# starting with `-`, with or without one value that does not), an optional user, then the bare host. Its
# words are runs of non-white-space, quotes and all, so that every line it matched before still is.
$sshPlain = [regex]::new($sshLeft + $sshTool + '(?:\s+-\S+(?:\s+[^\s-]\S*)?)*\s+(?:' + $userIn + ')?' +
    $aliasName + $bareEnd, 'Compiled')
# Pattern 2, the quoted form: the same, with each word read as a command's word (a quoted run holds its
# spaces, so an option's value in quotes is one value, and an option may be in quotes whole), and the host
# bare or in quotes.
$sshQuoted = [regex]::new($sshLeft + $sshTool + '(?:\s+' + $optWord + '(?:\s+(?!' + $optStart + ')' +
    $wordRun + ')?)*\s+(?:' + $userAt + ')?(?:' + $aliasName + $bareEnd + '|' + $quotedHost + ')', 'Compiled')
# Pattern 3, the operand form, for `scp` and `rsync`: one or more words of the command, then a host with
# its `:`, bare or in quotes. Without the `:`, a word after an operand is a local file's name or prose.
$sshOperand = [regex]::new($sshLeft + $copyTool + '(?:\s+' + $wordRun + ')+\s+(?:' + $userAt + ')?(?:' +
    $aliasName + ':|' + $quotedHostPath + ')', 'Compiled')
$sshPatterns = @($sshPlain, $sshQuoted, $sshOperand)
# The Host form: a config block's `Host agentspace` line, the alias in any letter case, alone on its line or
# bounded by a quote, a backtick or a `\n` or `\r` escape in a string, so that the operator's status label
# is not matched.
$hostPattern = [regex]::new('(^|["''`]|\\[nr])[ \t]*Host[ \t]+(?i:agentspace)[ \t]*($|\\[nr])')

function Test-AliasLine([string]$Line) {
  # Every pattern needs the alias, so a line without it is skipped before any of them runs.
  if ($Line.IndexOf('agentspace', [StringComparison]::OrdinalIgnoreCase) -lt 0) { return $false }
  foreach ($p in $sshPatterns) {
    if ($p.IsMatch($Line)) { return $true }
  }
  return $hostPattern.IsMatch($Line)
}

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
    if ($readsAlias -and (Test-AliasLine $lines[$i])) {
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
