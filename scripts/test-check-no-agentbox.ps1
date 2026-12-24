#Requires -Version 7
# Test of the no-box check beside this script, its check 2, the bare `agentspace` ssh host (E1.07-T01-S03,
# #0456; carries #0426; D165 R5; and E1.07-T03-S02, #0465; carries #0462; D169 X3). Process tool, not
# product (D28).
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
#   left <form>                   The command form's left boundary, widened after review, each a hit: `ssh` after a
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
#   X3 <form>                     The forms D169 X3 added, each a hit that the check at main misses, each name
#                                 starting `X3 `. A quoted host: single quotes, double quotes, `user@` inside
#                                 the quotes and before them, and escaped quotes in a Rust string (.rs). A
#                                 quote that closes before the colon: `scp x "agentspace":/tmp`, the same in
#                                 single quotes, with `user@` before the quote and inside it, and in escaped
#                                 quotes (.rs). Escaped single quotes (.rs): around the host, around `user@`
#                                 and the host, and around a host and its path after `scp`. A quoted user
#                                 before the host: `ssh "$USER"@agentspace`, `ssh 'ubuntu'@agentspace`, `ssh
#                                 "ubuntu"@"agentspace"` and `scp x "$USER"@agentspace:/tmp`. A whole option
#                                 in quotes: `ssh "-oBatchMode=yes" agentspace`, `ssh "-o" "A B"
#                                 agentspace` and `ssh "-o" "A B C" agentspace` (also in escaped quotes,
#                                 .rs). An option value in quotes before the host, with two to four words:
#                                 double, single and escaped quotes (.rs), and glued to its flag (`-o"A B
#                                 C"`, `-oProxyCommand="a b c"`). The host capitalized and in all
#                                 capitals, with `user@` and in quotes; `Host Agentspace` and `Host
#                                 AGENTSPACE` in a config block (.md) and `Host Agentspace` in a Rust string.
#                                 For each of `sftp`, `ssh-copy-id`, `autossh`, `scp` and `rsync`: the plain
#                                 form, a quoted host, a quoted option value before the host, and another
#                                 form (`ssh-copy-id agentspace`, `autossh agentspace` and `scp agentspace`,
#                                 which were not a hit before X3, a host with a `:path`, an option and
#                                 `user@`); `scp` and `rsync` also after one or more operands, with the
#                                 host's `:` (bare, capitalized, in quotes, with `user@`, and in a Rust
#                                 string after a `\n` escape and in escaped quotes). What the header states of
#                                 the operand form: `scp -r dir agentspace` and `rsync -a target/ agentspace`
#                                 (a flag's word is read as its value), `scp it's agentspace:/tmp` (a stray
#                                 quote before the host) and the prose `scp copies it to agentspace: the
#                                 host`.
#   kept (glued option)           `ssh -o"A B" agentspace` and `ssh -oProxyCommand="a b" agentspace`, which
#                                 the check at main caught by chance, each a hit.
#   not a hit (X3's bounds)       Each exits 0 with 0 hits: `ssh "agentspace is a word"`, `ssh
#                                 "agentspace-project.x"`, `ssh "agentspace.example.com"`, `ssh
#                                 "agentspace"-project.x`, `ssh "agentspace"-host.x` and `ssh
#                                 "agentspace".example.com` (the shell joins the closing quote to what
#                                 follows), `scp copies it to agentspace`, `scp x agentspace`, `scp
#                                 target/agentspace host:/x`, `scp x agentspace-project.y:/tmp`, `rsync x
#                                 agentspace.example.com:/tmp`, a `|`, `;`, `&` or backtick between the tool
#                                 and `agentspace:`, `SSH agentspace` (the tool's name stays lower case),
#                                 `host agentspace` (so does `Host`), `sftp agentspace-project.x`, `openscp`
#                                 and `xrsync`; and the lines that tell a loosened check apart: `ssh x
#                                 agentspace:/tmp` and `sftp x agentspace:/tmp` (the operand form is scp's
#                                 and rsync's alone), ``scp `x` agentspace:/tmp`` (a backtick among the
#                                 operands), `ssh "agentspace'` and `ssh 'agentspace"` (a quote of the other
#                                 kind does not close it), `ssh agentspace-host-x` and `ssh - agentspace` (a
#                                 dash alone is no option).
#   not a hit (the new name)      Each exits 0 with 0 hits (D194; a project's stable alias also answers to
#                                 `host-<nnn>.<project>.project.agentspace`): `ssh
#                                 host-001.x.project.agentspace`, in double quotes, in single quotes and with a
#                                 command after it, `scp x host-001.y.project.agentspace:/tmp`, `sftp
#                                 host-001.x.project.agentspace`, a `Host host-001.x.project.agentspace
#                                 agentspace-project.x` line in a .md code block, and the same `ssh` and `Host`
#                                 forms for a project named agentspace.
#   not caught                    Nine cases of lines the check does not catch, each named `not caught` so that its
#                                 name says it is a limit and not a wanted answer, and each in the check's
#                                 header: Rust's `Command::new("ssh").arg("agentspace")` (.rs); `Host
#                                 "agentspace"` in a config block; `ssh \` then `agentspace` on the next
#                                 line; `ssh $OPTS agentspace`, and the same after `sftp`, `ssh-copy-id`,
#                                 `autossh`, `scp` and `rsync` (the last two with no `:`); escaped quotes
#                                 nested in a quoted value, `ssh -o "a \"b c\" d" agentspace`;
#                                 twice-escaped quotes in a Rust string (.rs); a quoted tool name, `"ssh"
#                                 agentspace`; and a stray quote that pairs with a later one, `scp it's
#                                 agentspace:/tmp isn't`.
#   not a hit                     Each exits 0 with 0 hits: `ssh agentspace-project.x`, `ssh
#                                 agentspace-host.x`, `ssh agentspace.example.com`, `ssh agentspace_x`,
#                                 `ssh agentspace2`, the word agentspace in prose, the operator's status
#                                 label in its `format!("Host      agentspace ({HOST_STACK}), ready")` and
#                                 `starts_with("Host      agentspace")` forms (.rs), a
#                                 `Host agentspace-project.x` line in a .md code block, `openssh agentspace` and
#                                 `xssh agentspace` (`ssh` is a whole word on its left), an escaped backslash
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

  # The left boundary of the command form, widened after review: `ssh` after an escape or a separator.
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

  # D169 X3: the forms the check MUST catch: a quoted host, a quoted option value, the host in any letter case, and the other tools.
  @{ Name = 'X3 single-quoted host: ssh ''agentspace'''; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', 'Run ssh ''agentspace'' true from the laptop.') }
  @{ Name = 'X3 double-quoted host: ssh "agentspace"'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', 'Run ssh "agentspace" true from the laptop.') }
  @{ Name = 'X3 user@ inside the quotes: ssh "ubuntu@agentspace"'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh "ubuntu@agentspace"') }
  @{ Name = 'X3 user@ inside single quotes: ssh ''ubuntu@agentspace'''; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh ''ubuntu@agentspace''') }
  @{ Name = 'X3 user@ before a quote: ssh ubuntu@"agentspace"'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh ubuntu@"agentspace"') }
  @{ Name = 'X3 user@ before a single quote: ssh ubuntu@''agentspace'''; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh ubuntu@''agentspace''') }
  @{ Name = 'X3 escaped quotes around the host (.rs)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "ssh \"agentspace\" true";') }
  @{ Name = 'X3 escaped quotes around user@host (.rs)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "ssh \"ubuntu@agentspace\" true";') }
  @{ Name = 'X3 option value in double quotes: ssh -o "A B" agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh -o "A B" agentspace') }
  @{ Name = 'X3 option value in single quotes: ssh -o ''A B'' agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh -o ''A B'' agentspace') }
  @{ Name = 'X3 option value in escaped quotes (.rs)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "ssh -o \"A B\" agentspace";') }
  @{ Name = 'X3 option value of three words in double quotes'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh -o "A B C" agentspace') }
  @{ Name = 'X3 option value of four words in single quotes'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh -o ''A B C D'' agentspace') }
  @{ Name = 'X3 option value of three words in escaped quotes (.rs)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "ssh -o \"A B C\" agentspace";') }
  @{ Name = 'X3 option glued to its quoted value, three words: ssh -o"A B C" agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh -o"A B C" agentspace') }
  @{ Name = 'X3 option glued to its quoted value, three words: ssh -oProxyCommand="a b c" agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh -oProxyCommand="a b c" agentspace') }
  @{ Name = 'X3 two quoted option values then the host'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh -o "A B" -p 22 -o ''C D'' agentspace') }
  @{ Name = 'X3 quoted option value then a quoted host with user@'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh -o "A B" "ubuntu@agentspace"') }
  @{ Name = 'X3 host capitalized: ssh Agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh Agentspace') }
  @{ Name = 'X3 host in all capitals: ssh AGENTSPACE'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh AGENTSPACE') }
  @{ Name = 'X3 capitalized host with user@: ssh ubuntu@Agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh ubuntu@Agentspace') }
  @{ Name = 'X3 capitalized host in quotes: ssh "Agentspace"'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh "Agentspace"') }
  @{ Name = 'X3 Host Agentspace in a .md code block'; File = 'plant.md'; Hit = 4; Lines = @(
      '# A plant', '', '```', 'Host Agentspace', '  HostName 10.0.0.1', '```') }
  @{ Name = 'X3 Host AGENTSPACE in a .md code block'; File = 'plant.md'; Hit = 4; Lines = @(
      '# A plant', '', '```', 'Host AGENTSPACE', '  HostName 10.0.0.1', '```') }
  @{ Name = 'X3 Host Agentspace in a Rust string (.rs)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CFG: &str = "Host Agentspace\n  HostName 10.0.0.1\n";') }
  @{ Name = 'X3 sftp plain: sftp agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    sftp agentspace') }
  @{ Name = 'X3 sftp quoted host: sftp "agentspace"'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    sftp "agentspace"') }
  @{ Name = 'X3 sftp quoted option value before the host'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    sftp -o "A B" agentspace') }
  @{ Name = 'X3 sftp with an option and user@: sftp -P 22 ubuntu@agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    sftp -P 22 ubuntu@agentspace') }
  @{ Name = 'X3 sftp host with a path: sftp agentspace:/tmp'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    sftp agentspace:/tmp') }
  @{ Name = 'X3 ssh-copy-id plain: ssh-copy-id -i k.pub ubuntu@agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh-copy-id -i k.pub ubuntu@agentspace') }
  @{ Name = 'X3 ssh-copy-id quoted host: ssh-copy-id -i k.pub ''ubuntu@agentspace'''; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh-copy-id -i k.pub ''ubuntu@agentspace''') }
  @{ Name = 'X3 ssh-copy-id quoted option value before the host'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh-copy-id -o "A B" agentspace') }
  @{ Name = 'X3 ssh-copy-id agentspace (a not-a-hit before X3)'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh-copy-id agentspace') }
  @{ Name = 'X3 autossh plain: autossh -M 0 -N agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    autossh -M 0 -N agentspace') }
  @{ Name = 'X3 autossh quoted host: autossh -M 0 -N "agentspace"'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    autossh -M 0 -N "agentspace"') }
  @{ Name = 'X3 autossh quoted option value before the host'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    autossh -M 0 -o "A B" agentspace') }
  @{ Name = 'X3 autossh agentspace (a not-a-hit before X3)'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    autossh agentspace') }
  @{ Name = 'X3 scp plain: scp agentspace:/tmp/x .'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp agentspace:/tmp/x .') }
  @{ Name = 'X3 scp quoted host with a path: scp "agentspace:/tmp/a b" .'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp "agentspace:/tmp/a b" .') }
  @{ Name = 'X3 scp quoted option value before the host'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp -o "A B" agentspace:/tmp/x .') }
  @{ Name = 'X3 scp with an option and user@: scp -P 22 ubuntu@agentspace:/tmp/x .'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp -P 22 ubuntu@agentspace:/tmp/x .') }
  @{ Name = 'X3 scp host alone: scp agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp agentspace') }
  @{ Name = 'X3 scp after an operand: scp x agentspace:/tmp'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp x agentspace:/tmp') }
  @{ Name = 'X3 scp after operands, with user@: scp -r a b ubuntu@agentspace:/tmp'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp -r a b ubuntu@agentspace:/tmp') }
  @{ Name = 'X3 scp after an operand, the host with a colon alone: scp x agentspace:'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp x agentspace:') }
  @{ Name = 'X3 scp after an operand, a quoted host with a path: scp x "agentspace:/tmp/a b"'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp x "agentspace:/tmp/a b"') }
  @{ Name = 'X3 scp after an operand, the host capitalized: scp x Agentspace:/tmp'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp x Agentspace:/tmp') }
  @{ Name = 'X3 scp after an operand, a single-quoted host: scp x ''ubuntu@agentspace:/tmp'''; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp x ''ubuntu@agentspace:/tmp''') }
  @{ Name = 'X3 scp after a \n escape and an operand (.rs)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "set -e\nscp x agentspace:/tmp";') }
  @{ Name = 'X3 scp with a quoted host in escaped quotes (.rs)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "scp x \"agentspace:/tmp/a b\"";') }
  @{ Name = 'X3 rsync plain: rsync agentspace:/tmp/x .'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    rsync agentspace:/tmp/x .') }
  @{ Name = 'X3 rsync quoted host: rsync "agentspace:/tmp/x" .'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    rsync "agentspace:/tmp/x" .') }
  @{ Name = 'X3 rsync quoted option value before the host'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    rsync -o "A B" agentspace:/tmp/x .') }
  @{ Name = 'X3 rsync with an option and user@: rsync -a ubuntu@agentspace:/tmp/ y/'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    rsync -a ubuntu@agentspace:/tmp/ y/') }
  @{ Name = 'X3 rsync after operands: rsync -a -e "ssh -i k" x/ ubuntu@agentspace:/tmp'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    rsync -a -e "ssh -i k" x/ ubuntu@agentspace:/tmp') }
  @{ Name = 'X3 rsync after an operand, a quoted host: rsync x/ ''ubuntu@agentspace:/tmp/a b'''; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    rsync x/ ''ubuntu@agentspace:/tmp/a b''') }
  @{ Name = 'X3 rsync after operands, escaped quotes (.rs)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "rsync -a -e \"ssh -i k\" x/ ubuntu@agentspace:/tmp";') }

  # D169 X3, found in review: a quote with the colon outside, an escaped single quote, a quoted user, a quoted option, and what the header states of a flag's word, a stray quote and prose.
  @{ Name = 'X3 scp after an operand, a double-quoted host with the colon outside: scp x "agentspace":/tmp'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp x "agentspace":/tmp') }
  @{ Name = 'X3 scp after an operand, a single-quoted host with the colon outside: scp x ''agentspace'':/tmp'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp x ''agentspace'':/tmp') }
  @{ Name = 'X3 scp after an operand, user@ before a quoted host with the colon outside: scp x ubuntu@"agentspace":/tmp'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp x ubuntu@"agentspace":/tmp') }
  @{ Name = 'X3 scp after an operand, user@ inside the quotes and the colon outside: scp x "ubuntu@agentspace":/tmp'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp x "ubuntu@agentspace":/tmp') }
  @{ Name = 'X3 scp after an operand, escaped quotes and the colon outside (.rs)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "scp x \"agentspace\":/tmp";') }
  @{ Name = 'X3 escaped single quotes around the host (.rs)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "ssh \''agentspace\'' true";') }
  @{ Name = 'X3 escaped single quotes around user@ and the host (.rs)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "ssh ubuntu@\''agentspace\'' true";') }
  @{ Name = 'X3 scp with a host and its path in escaped single quotes (.rs)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "scp x \''agentspace:/tmp\''";') }
  @{ Name = 'X3 quoted user before the host: ssh "$USER"@agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh "$USER"@agentspace') }
  @{ Name = 'X3 single-quoted user before the host: ssh ''ubuntu''@agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh ''ubuntu''@agentspace') }
  @{ Name = 'X3 quoted user before a quoted host: ssh "ubuntu"@"agentspace"'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh "ubuntu"@"agentspace"') }
  @{ Name = 'X3 scp after an operand, a quoted user: scp x "$USER"@agentspace:/tmp'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp x "$USER"@agentspace:/tmp') }
  @{ Name = 'X3 a whole option in quotes: ssh "-oBatchMode=yes" agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh "-oBatchMode=yes" agentspace') }
  @{ Name = 'X3 a whole option and its value in quotes: ssh "-o" "A B" agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh "-o" "A B" agentspace') }
  @{ Name = 'X3 a whole option and a value of three words in quotes: ssh "-o" "A B C" agentspace'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh "-o" "A B C" agentspace') }
  @{ Name = 'X3 a whole option and a value of three words in escaped quotes (.rs)'; File = 'plant.rs'; Hit = 2; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "ssh \"-o\" \"A B C\" agentspace";') }
  @{ Name = 'X3 scp after a flag, the host without a colon: scp -r dir agentspace (the flag''s word is read as its value)'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp -r dir agentspace') }
  @{ Name = 'X3 rsync after a flag, the host without a colon: rsync -a target/ agentspace (the flag''s word is read as its value)'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    rsync -a target/ agentspace') }
  @{ Name = 'X3 scp with a stray quote before the host: scp it''s agentspace:/tmp'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp it''s agentspace:/tmp') }
  @{ Name = 'X3 prose that names agentspace: after scp is a hit: scp copies it to agentspace: the host'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    scp copies it to agentspace: the host') }

  # The glued spellings main's check caught before D169 X3, which MUST stay caught.
  @{ Name = 'kept ssh -o"A B" agentspace (an option glued to a two-word value)'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh -o"A B" agentspace') }
  @{ Name = 'kept ssh -oProxyCommand="a b" agentspace (an option glued to a two-word value)'; File = 'plant.md'; Hit = 3; Lines = @(
      '# A plant', '', '    ssh -oProxyCommand="a b" agentspace') }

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
  @{ Name = 'not a hit: an escaped backslash then nssh agentspace (.rs)'; File = 'plant.rs'; Hit = 0; Lines = @(
      '// A plant: read by the check, never run.', 'const TEXT: &str = "a\\nssh agentspace";') }
  @{ Name = 'not a hit: the operator''s -Host agentspace flag (.md)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    agentspace-operator grow -Host agentspace -GiB 12') }
  @{ Name = 'not a hit: the operator''s status label as printed (.md)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '```', 'Host      agentspace (agentspace-host-agentspace), ready', '```') }
  @{ Name = 'not a hit: a .txt file, which check 2 does not read'; File = 'plant.txt'; Hit = 0; Lines = @(
      'A plant.', '    ssh agentspace') }

  # Not a host, and the forms that bound X3's.
  @{ Name = 'not a hit: ssh "agentspace is a word"'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh "agentspace is a word"') }
  @{ Name = 'not a hit: ssh "agentspace-project.x"'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh "agentspace-project.x"') }
  @{ Name = 'not a hit: ssh "agentspace.example.com"'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh "agentspace.example.com"') }
  @{ Name = 'not a hit: ssh ''agentspace.example.com'''; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh ''agentspace.example.com''') }
  @{ Name = 'not a hit: scp copies it to agentspace'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    scp copies it to agentspace') }
  @{ Name = 'not a hit: scp x agentspace (no colon after an operand)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    scp x agentspace') }
  @{ Name = 'not a hit: scp target/agentspace host:/x'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    scp target/agentspace host:/x') }
  @{ Name = 'not a hit: scp x agentspace-project.y:/tmp'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    scp x agentspace-project.y:/tmp') }
  @{ Name = 'not a hit: rsync x agentspace.example.com:/tmp'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    rsync x agentspace.example.com:/tmp') }
  @{ Name = 'not a hit: scp x "agentspace-project.y:/tmp"'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    scp x "agentspace-project.y:/tmp"') }
  @{ Name = 'not a hit: a pipe between the tool and agentspace:'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    scp x | agentspace:/tmp') }
  @{ Name = 'not a hit: a semicolon between the tool and agentspace:'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    scp x ; agentspace:/tmp') }
  @{ Name = 'not a hit: a backtick between the tool and agentspace:'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    scp x `agentspace:/tmp`') }
  @{ Name = 'not a hit: an ampersand between the tool and agentspace:'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    rsync x & agentspace:/tmp') }
  @{ Name = 'not a hit: a pipe inside the operands before agentspace:'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    rsync a | b agentspace:/tmp') }
  @{ Name = 'not a hit: SSH agentspace (the tool is matched in lower case)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    SSH agentspace') }
  @{ Name = 'not a hit: host agentspace alone on a line (Host is matched as written)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', 'host agentspace') }
  @{ Name = 'not a hit: sftp agentspace-project.x'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    sftp agentspace-project.x') }
  @{ Name = 'not a hit: openscp x agentspace:/tmp'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    openscp x agentspace:/tmp') }
  @{ Name = 'not a hit: xrsync x agentspace:/tmp'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    xrsync x agentspace:/tmp') }

  @{ Name = 'not a hit: ssh "agentspace"-project.x (the shell joins the quote and the rest)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh "agentspace"-project.x') }
  @{ Name = 'not a hit: ssh "agentspace"-host.x'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh "agentspace"-host.x') }
  @{ Name = 'not a hit: ssh "agentspace".example.com'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh "agentspace".example.com') }
  @{ Name = 'not a hit: ssh - agentspace (a dash alone is no option)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh - agentspace') }
  @{ Name = 'not a hit: ssh x agentspace:/tmp (the operand form is scp''s and rsync''s alone)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh x agentspace:/tmp') }
  @{ Name = 'not a hit: sftp x agentspace:/tmp (the operand form is scp''s and rsync''s alone)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    sftp x agentspace:/tmp') }
  @{ Name = 'not a hit: a backtick among the operands: scp `x` agentspace:/tmp'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    scp `x` agentspace:/tmp') }
  @{ Name = 'not a hit: ssh "agentspace'' (a quote of the other kind does not close it)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh "agentspace''') }
  @{ Name = 'not a hit: ssh ''agentspace" (a quote of the other kind does not close it)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh ''agentspace"') }
  @{ Name = 'not a hit: ssh agentspace-host-x'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh agentspace-host-x') }

  # The new name of a project's stable alias, which ends in `.agentspace` (D194), is not the bare alias.
  @{ Name = 'not a hit: ssh host-001.x.project.agentspace'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh host-001.x.project.agentspace') }
  @{ Name = 'not a hit: ssh "host-001.x.project.agentspace"'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh "host-001.x.project.agentspace"') }
  @{ Name = 'not a hit: ssh ''host-001.x.project.agentspace'''; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh ''host-001.x.project.agentspace''') }
  @{ Name = 'not a hit: ssh host-001.x.project.agentspace with a command after it'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh host-001.x.project.agentspace true') }
  @{ Name = 'not a hit: scp x host-001.y.project.agentspace:/tmp'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    scp x host-001.y.project.agentspace:/tmp') }
  @{ Name = 'not a hit: sftp host-001.x.project.agentspace'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    sftp host-001.x.project.agentspace') }
  @{ Name = 'not a hit: Host host-001.x.project.agentspace agentspace-project.x in a .md code block'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '```', 'Host host-001.x.project.agentspace agentspace-project.x', '  HostName 10.0.0.1', '```') }
  @{ Name = 'not a hit: ssh host-001.agentspace.project.agentspace, the project named agentspace'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh host-001.agentspace.project.agentspace') }
  @{ Name = 'not a hit: Host host-001.agentspace.project.agentspace agentspace-project.agentspace in a .md code block'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '```', 'Host host-001.agentspace.project.agentspace agentspace-project.agentspace', '  HostName 10.0.0.1', '```') }

  # Known limits, each a line the check does not catch; the header says so (D169 X3).
  @{ Name = 'not caught: Rust Command::new("ssh") with .arg("agentspace") (a limit, not a wanted answer)'; File = 'plant.rs'; Hit = 0; Lines = @(
      '// A plant: read by the check, never run.', 'fn plant() {', '    let _c = std::process::Command::new("ssh").arg("agentspace");', '}') }
  @{ Name = 'not caught: a quoted host in a config block, Host "agentspace" (a limit, not a wanted answer)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '```', 'Host "agentspace"', '  HostName 10.0.0.1', '```') }
  @{ Name = 'not caught: a command split over lines, ssh then agentspace (a limit, not a wanted answer)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '```', 'ssh \', '  agentspace', '```') }
  @{ Name = 'not caught: a word before the host that is not an option, ssh $OPTS agentspace (a limit, not a wanted answer)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh $OPTS agentspace') }
  @{ Name = 'not caught: escaped quotes nested in a quoted value, ssh -o "a \"b c\" d" agentspace (a limit, not a wanted answer)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    ssh -o "a \"b c\" d" agentspace') }
  @{ Name = 'not caught: twice-escaped quotes in a Rust string, "bash -c \"ssh \\\"agentspace\\\"\"" (a limit, not a wanted answer)'; File = 'plant.rs'; Hit = 0; Lines = @(
      '// A plant: read by the check, never run.', 'const CMD: &str = "bash -c \"ssh \\\"agentspace\\\"\"";') }
  @{ Name = 'not caught: a quoted tool name, "ssh" agentspace (a limit, not a wanted answer)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    "ssh" agentspace') }
  @{ Name = 'not caught: a stray quote that pairs with a later one, scp it''s agentspace:/tmp isn''t (a limit, not a wanted answer)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    scp it''s agentspace:/tmp isn''t') }
  @{ Name = 'not caught: a word before the host that is not an option, after sftp, ssh-copy-id, autossh, scp and rsync (the last two with no colon) (a limit, not a wanted answer)'; File = 'plant.md'; Hit = 0; Lines = @(
      '# A plant', '', '    sftp $OPTS agentspace', '    ssh-copy-id $OPTS agentspace', '    autossh $OPTS agentspace', '    scp $OPTS agentspace', '    rsync $OPTS agentspace') }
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
