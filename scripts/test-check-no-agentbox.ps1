#Requires -Version 7
# Test of the no-box check beside this script, its check 2, the bare `agentspace` ssh host (E1.07-T01-S03,
# #0456; carries #0426; D165 R5). Process tool, not product (D28).
# RFC 2119 keywords; the capitals are load-bearing.
#
# This file names the check by its pieces: the word check 1 forbids (`agent` then `box`) MUST NOT stand
# whole anywhere in it, since this file is not on the check's kept list.
#
# Run: pwsh -NoProfile -File scripts/test-check-no-<word>.ps1 [-Script <path>] [-Work <folder>]
#   -Script   The check under test, the `check-no-<word>.ps1` beside this script by default.
#   -Work     A folder that MUST NOT exist yet: the test makes it, builds each case's root in it, one
#             folder to each case, and removes it at the end, and also its parent when the test made that
#             too and it is then empty (the `target` folder of an extraction). `target/<word>-test` of the
#             checkout by default. A folder that exists is never touched: the test prints one `FAIL setup`
#             line and exits 1.
#
# What it does: writes small .md, .rs and .txt plants into a root folder of each case's own, holding
# nothing else, and runs the check on it as a child `pwsh -NoProfile -File <script> -Root <case root>`. A
# plant is read by the check and NEVER run. Each case is judged by the child's exit code and by the lines
# it printed: a hit MUST be the one `<path>:<line>: bare agentspace ssh host` line, at the planted line's
# own number, with the count lines `0 <word> hits.` and `1 bare agentspace ssh host hits.`; a clean case
# MUST exit 0 with both counts 0. It prints `PASS <case>` or `FAIL <case>: <why>`, then a count line, and
# exits 0 when every case passed and 1 otherwise.
#
# The cases:
#   gap (a) to (f)                The six forms the check missed before D165 R5, each a hit: (a) a config
#                                 block's `Host agentspace` line inside a Rust string, at the string's start
#                                 and after a `\n` escape (two cases, .rs); (b) `ssh agentspace.` at a
#                                 sentence's end; (c) `ssh ubuntu@agentspace`; (d) `ssh -oBatchMode=yes
#                                 agentspace`, in a .md file and in a Rust string; (e) `ssh agentspace;`;
#                                 (f) `ssh agentspace|`.
#   left <form>                   The ssh form's left boundary, widened after review, each a hit: `ssh` after a
#                                 `\n` escape (`let s = "set -e\nssh agentspace true\n";`), a `\r` escape, a
#                                 `\t` escape (`"\tssh agentspace"`) and an escaped backslash then a `\n`
#                                 escape (`"a\\\nssh agentspace"`), each in a .rs file; and `x;ssh agentspace`,
#                                 `a&&ssh agentspace`, `a|ssh agentspace`, `[ssh agentspace](x)` and
#                                 `{ssh agentspace}` in a .md file.
#   kept                         The forms caught before D165 R5 stay caught, each a hit: `ssh agentspace`
#                                 at the line's end, before a space, inside double and single quotes, inside
#                                 backticks, before `)`, `"ssh agentspace\njournalctl"` in a Rust string,
#                                 `ssh -L 1455:localhost:1455 agentspace`, a bare `Host agentspace` line in a
#                                 .md code block, and `format!("ssh agentspace{}", x)` and
#                                 `format!("ssh agentspace{}", "-host.x")` in a .rs file (D144 C1).
#   not a hit                     Each exits 0 with 0 hits: `ssh agentspace-project.x`, `ssh
#                                 agentspace-host.x`, `ssh agentspace.example.com`, `ssh agentspace_x`,
#                                 `ssh agentspace2`, the word agentspace in prose, the operator's status
#                                 label in its `format!("Host      agentspace ({HOST_STACK}), ready")` and
#                                 `starts_with("Host      agentspace")` forms (.rs), a
#                                 `Host agentspace-project.x` line in a .md code block, `openssh agentspace`,
#                                 `xssh agentspace`, `autossh agentspace` and `ssh-copy-id agentspace` (`ssh` is
#                                 a whole word on its left, and white space follows it), an escaped backslash
#                                 then `nssh agentspace` (`"a\\nssh agentspace"`, .rs), and, in a .md file, the
#                                 operator's `agentspace-operator grow -Host agentspace -GiB 12` and its status
#                                 label as printed, `Host      agentspace (agentspace-host-agentspace), ready`:
#                                 a Host form loosened to be bounded only by what follows `agentspace` would
#                                 hit these two.
#   a file check 2 does not read  `ssh agentspace` in a .txt file: exit 0, 0 hits.
#   the history class             `ssh agentspace` in `docs/runs/x.md`, beside a clean `README.md`: exit 0,
#                                 0 hits, 1 file checked.
#   empty root                    A root with no file: exit 2.
#   path guard                    The guard on printed lines fires on the home folder, the profile folder
#                                 and the work folder, and not on a clean line.
#
# Rules this test keeps:
#   - It MUST NOT print a path, an exception message or any value on an error path. A failure to build or
#     remove the work folder prints one fixed `FAIL setup` or `FAIL cleanup` line, counts as a failure, and
#     ends the test with exit 1.
#   - A case FAILS when any line the check printed holds the work folder's full path, or $HOME, or the
#     profile folder, compared without regard to case.
#   - It MUST NOT run a plant.
#   - It holds the forms it plants as strings only: check 2 reads .md and .rs files, never a .ps1, so this
#     file is not a hit of its own.
param(
  [string]$Script,
  [string]$Work
)
$ErrorActionPreference = 'Stop'

# The forbidden word, in pieces, so that this file never holds it whole.
$word = 'agent' + 'box'
$checkName = "check-no-$word"

$root = Split-Path -Parent $PSScriptRoot
if (-not $PSBoundParameters.ContainsKey('Script') -or [string]::IsNullOrWhiteSpace($Script)) {
  $Script = Join-Path $PSScriptRoot "$checkName.ps1"
}
if (-not $PSBoundParameters.ContainsKey('Work') -or [string]::IsNullOrWhiteSpace($Work)) {
  $Work = Join-Path (Join-Path $root 'target') "$word-test"
}
$workFull = [IO.Path]::GetFullPath($Work)
$scriptPath = [IO.Path]::GetFullPath($Script)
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

# Makes a case's root folder under the work folder, writes each plant (a path relative to the root, with
# `/` separators, and its lines) into it, and returns the root's path. The text is only ever read.
function New-CaseRoot([string]$Folder, [System.Collections.Specialized.OrderedDictionary]$Plants) {
  $caseRoot = Join-Path $workFull $Folder
  [void](New-Item -ItemType Directory -Path $caseRoot -ErrorAction Stop)
  foreach ($rel in $Plants.Keys) {
    $full = Join-Path $caseRoot $rel
    [void](New-Item -ItemType Directory -Path (Split-Path -Parent $full) -Force -ErrorAction Stop)
    [IO.File]::WriteAllText($full, ((@($Plants[$rel]) -join "`n") + "`n"), $utf8)
  }
  return $caseRoot
}

# Runs the check as a child on one root and returns its exit code and every line it printed.
function Invoke-Check([string]$CaseRoot) {
  $lines = @(& $pwshPath -NoProfile -File $scriptPath -Root $CaseRoot 2>&1 | ForEach-Object { "$_" })
  return @{ Code = $LASTEXITCODE; Lines = $lines }
}

# Judges one run: the exit code, each wanted line (a regex that MUST match at least one line), each regex of
# $Exactly with its exact number of matching lines, and no private path.
function Test-Outcome([string]$Case, $Run, [int]$WantCode, [string[]]$WantLines, [hashtable]$Exactly = @{}) {
  if ($Run.Code -ne $WantCode) { Write-Report $Case $false "the exit code was $($Run.Code), not $WantCode"; return }
  foreach ($w in $WantLines) {
    if (@($Run.Lines | Where-Object { $_ -match $w }).Count -lt 1) {
      Write-Report $Case $false "no line matched /$w/"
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

$hitLine = ': bare agentspace ssh host$'
$wordZero = "^$([regex]::Escape($checkName)): 0 $word hits\.$"
$aliasOne = "^$([regex]::Escape($checkName)): 1 bare agentspace ssh host hits\.$"
$aliasZero = "^$([regex]::Escape($checkName)): 0 bare agentspace ssh host hits\.$"

# Each case: a name, the plant's file name, its lines, and for a hit the line number the hit MUST name (0
# for a case that MUST NOT hit). The forms sit in single-quoted strings, so `$`, a backtick and `\` are text.
$cases = @(
  # The six forms the check missed before D165 R5.
  @{ Name = 'gap (a) Host line at a Rust string''s start'; File = 'plant.rs'; Hit = 3; Lines = @(
      '// A plant: read by the check, never run.', 'fn plant() {', '    let cfg = "Host agentspace\n  HostName 10.0.0.1\n";', '}') }
  @{ Name = 'gap (a) Host line after a \n escape in a Rust string'; File = 'plant.rs'; Hit = 4; Lines = @(
      '// A plant: read by the check, never run.', 'fn plant() {', '    let other = 1;', '    let cfg = "# Kept by agentspace\nHost agentspace\n  User ubuntu\n";', '}') }
  @{ Name = 'gap (b) ssh agentspace. at a sentence''s end'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', 'To look at the host, run ssh agentspace.', 'Then read the log.') }
  @{ Name = 'gap (c) ssh ubuntu@agentspace'; File = 'plant.md'; Hit = 4; Lines = @(
      '# A plant', '', 'Text.', 'Run ssh ubuntu@agentspace to get in.') }
  @{ Name = 'gap (d) ssh -oBatchMode=yes agentspace (.md)'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh -oBatchMode=yes agentspace true') }
  @{ Name = 'gap (d) ssh -oBatchMode=yes agentspace (.rs string)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "ssh -oBatchMode=yes agentspace true";') }
  @{ Name = 'gap (e) ssh agentspace;'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh agentspace; echo done') }
  @{ Name = 'gap (f) ssh agentspace|'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh agentspace| tee out.log') }

  # The left boundary of the ssh form, widened after review: `ssh` after an escape or a separator.
  @{ Name = 'left ssh after a \n escape in a Rust string (.rs)'; File = 'plant.rs'; Hit = 3; Lines = @(
      '// A plant: read by the check, never run.', 'fn plant() {', '    let s = "set -e\nssh agentspace true\n";', '}') }
  @{ Name = 'left ssh after a \r escape in a Rust string (.rs)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "set -e\rssh agentspace true";') }
  @{ Name = 'left ssh after a \t escape in a Rust string (.rs)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "\tssh agentspace";') }
  @{ Name = 'left ssh after an escaped backslash and a \n escape (.rs)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "a\\\nssh agentspace";') }
  @{ Name = 'left x;ssh agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    x;ssh agentspace') }
  @{ Name = 'left a&&ssh agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    a&&ssh agentspace') }
  @{ Name = 'left a|ssh agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    a|ssh agentspace') }
  @{ Name = 'left [ssh agentspace](x)'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', 'See [ssh agentspace](x) for more.') }
  @{ Name = 'left {ssh agentspace}'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', 'The form {ssh agentspace} in a template.') }

  # The forms the check caught before D165 R5, which MUST stay caught.
  @{ Name = 'kept ssh agentspace at the line''s end'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh agentspace') }
  @{ Name = 'kept ssh agentspace before a space'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh agentspace uptime') }
  @{ Name = 'kept ssh agentspace in double quotes'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', 'Run "ssh agentspace" from the laptop.') }
  @{ Name = 'kept ssh agentspace in single quotes'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', 'Run ''ssh agentspace'' from the laptop.') }
  @{ Name = 'kept ssh agentspace in backticks'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', 'Run `ssh agentspace` from the laptop.') }
  @{ Name = 'kept ssh agentspace before a closing parenthesis'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', 'From the laptop (ssh agentspace) it works.') }
  @{ Name = 'kept ssh agentspace before a \n escape (.rs)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "ssh agentspace\njournalctl";') }
  @{ Name = 'kept ssh -L 1455:localhost:1455 agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh -L 1455:localhost:1455 agentspace') }
  @{ Name = 'kept Host agentspace in a .md code block'; File = 'plant.md'; Hit = 4; Lines = @(
      '# A plant', '', '```', 'Host agentspace', '  HostName 10.0.0.1', '```') }
  @{ Name = 'kept format! with a brace after the host (.rs)'; File = 'plant.rs'; Hit = 3; Lines = @(
      '// A plant: read by the check, never run.', 'fn plant(x: &str) -> String {', '    format!("ssh agentspace{}", x)', '}') }
  @{ Name = 'kept format! that builds a host name in pieces (.rs)'; File = 'plant.rs'; Hit = 3; Lines = @(
      '// A plant: read by the check, never run.', 'fn plant() -> String {', '    format!("ssh agentspace{}", "-host.x")', '}') }

  # Not a bare host.
  @{ Name = 'not a hit: ssh agentspace-project.x'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh agentspace-project.x') }
  @{ Name = 'not a hit: ssh agentspace-host.x'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh agentspace-host.x') }
  @{ Name = 'not a hit: ssh agentspace.example.com'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh agentspace.example.com') }
  @{ Name = 'not a hit: ssh agentspace_x'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh agentspace_x') }
  @{ Name = 'not a hit: ssh agentspace2'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh agentspace2') }
  @{ Name = 'not a hit: the word agentspace in prose'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', 'agentspace is a lease API; its host is reached by its alias, and ssh works there.') }
  @{ Name = 'not a hit: the operator''s status label, format! form (.rs)'; File = 'plant.rs'; Hit = 0; Lines = @(
      '// A plant: read by the check, never run.', 'fn plant() -> String {', '    format!("Host      agentspace ({HOST_STACK}), ready")', '}') }
  @{ Name = 'not a hit: the operator''s status label, starts_with form (.rs)'; File = 'plant.rs'; Hit = 0; Lines = @(
      '// A plant: read by the check, never run.', 'fn plant(line: &str) -> bool {', '    line.starts_with("Host      agentspace")', '}') }
  @{ Name = 'not a hit: Host agentspace-project.x in a .md code block'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '```', 'Host agentspace-project.x', '  HostName 10.0.0.1', '```') }
  @{ Name = 'not a hit: openssh agentspace'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    openssh agentspace') }
  @{ Name = 'not a hit: xssh agentspace'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    xssh agentspace') }
  @{ Name = 'not a hit: autossh agentspace'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    autossh agentspace') }
  @{ Name = 'not a hit: ssh-copy-id agentspace'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh-copy-id agentspace') }
  @{ Name = 'not a hit: an escaped backslash then nssh agentspace (.rs)'; File = 'plant.rs'; Hit = 0; Lines = @(
      '// A plant: read by the check, never run.', 'const TEXT: &str = "a\\nssh agentspace";') }
  @{ Name = 'not a hit: the operator''s -Host agentspace flag (.md)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    agentspace-operator grow -Host agentspace -GiB 12') }
  @{ Name = 'not a hit: the operator''s status label as printed (.md)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '```', 'Host      agentspace (agentspace-host-agentspace), ready', '```') }
  @{ Name = 'not a hit: a .txt file, which check 2 does not read'; File = 'plant.txt'; Hit = 0; Lines = @(
      'A plant.', '    ssh agentspace') }
)

$phase = 'setup'
# The work folder's parent, such as an extraction's `target`: removed at the end only when this test made it.
$parentFull = Split-Path -Parent $workFull
$parentExisted = Test-Path -LiteralPath $parentFull
try {
  [void](New-Item -ItemType Directory -Path $workFull -ErrorAction Stop)

  $n = 0
  foreach ($c in $cases) {
    $n++
    $plants = [ordered]@{}
    $plants[$c.File] = $c.Lines
    $c.Root = New-CaseRoot ('case-{0:d2}' -f $n) $plants
  }

  $historyPlants = [ordered]@{}
  $historyPlants['README.md'] = @('# A plant', '', 'agentspace is a lease API.')
  $historyPlants['docs/runs/x.md'] = @('# A plant', '', '    ssh agentspace')
  $historyRoot = New-CaseRoot 'case-history' $historyPlants

  $emptyRoot = Join-Path $workFull 'case-empty'
  [void](New-Item -ItemType Directory -Path $emptyRoot -ErrorAction Stop)

  $phase = 'run'
  foreach ($c in $cases) {
    $run = Invoke-Check $c.Root
    if ($c.Hit -gt 0) {
      $at = "^$([regex]::Escape($c.File)):$($c.Hit)$hitLine"
      Test-Outcome $c.Name $run 1 @($at, $wordZero, $aliasOne) @{ $hitLine = 1 }
    } else {
      Test-Outcome $c.Name $run 0 @($wordZero, $aliasZero) @{ $hitLine = 0 }
    }
  }

  $run = Invoke-Check $historyRoot
  Test-Outcome 'not a hit: a form under the history class (docs/runs/x.md)' $run 0 @(
    $wordZero, $aliasZero, "^$([regex]::Escape($checkName)): 1 files checked outside the history class\.$") @{ $hitLine = 0 }

  $run = Invoke-Check $emptyRoot
  Test-Outcome 'an empty root' $run 2 @("^$([regex]::Escape($checkName)): The root holds no file to check\.$")

  $sampleHome = "x $($HOME.ToUpperInvariant()) y"
  $sampleProfile = "x $([Environment]::GetFolderPath('UserProfile').ToLowerInvariant()) y"
  $sampleWork = "x $($workFull.ToUpperInvariant()) y"
  Write-Report 'path guard fires on $HOME in another case' (Test-HoldsPrivatePath @('clean line', $sampleHome)) 'it did not'
  Write-Report 'path guard fires on the profile folder in another case' (Test-HoldsPrivatePath @($sampleProfile)) 'it did not'
  Write-Report 'path guard fires on the work folder in another case' (Test-HoldsPrivatePath @($sampleWork)) 'it did not'
  Write-Report 'path guard passes a clean line' (-not (Test-HoldsPrivatePath @("${checkName}: 0 bare agentspace ssh host hits.", 'plant.md:3: bare agentspace ssh host'))) 'it fired'
} catch {
  # No message, path or line of the exception is printed: its text can hold a home path.
  if ($phase -eq 'setup') { Write-Report 'setup' $false 'the plants could not be built.' }
  else { Write-Report 'run' $false 'a case could not be run.' }
} finally {
  try {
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
