#Requires -Version 7.2
# Test of scripts/check-plants-apply.ps1 (E1.07-T02-S01, #0459; carries #0449), and of what a plant maker's -Check
# says through it and through scripts/plant-maker-check.ps1 (E1.14-T01-S02, #0523; D197 F2). Process tool, not
# product (D28). RFC 2119 keywords; the capitals are load-bearing.
#
# Run: pwsh -NoProfile -File scripts/test-check-plants-apply.ps1 [-Script <path>] [-Library <path>] [-Work <folder>]
#   -Script   The check under test, `check-plants-apply.ps1` beside this script by default.
#   -Library  The makers' shared check, copied into the fixtures, `plant-maker-check.ps1` beside this script by
#             default. The real tree's cases use the tree's own.
#   -Work     A folder that MUST NOT exist yet: the test makes it, builds its fixtures in it, and removes it at
#             the end, and also its parent when the test made that too and it is then empty. `target/plants-apply-test`
#             of the checkout by default. A folder that exists is never touched: the test prints one `FAIL setup`
#             line and exits 1.
#
# What it does: builds a small git repository in the work folder, with the repository's own `.gitattributes`
# rules (`* text=auto eol=lf`, `*.ps1 text eol=crlf`), a .ps1 file, a .rs file and, under
# `conformance/fx/plants/patches/`, one plant on each, made with `git diff` from a real edit and committed. Beside
# them is a made-up maker, `conformance/fx/plants/make-plants.ps1`, with three plants on three files of its own:
# fm1 (LF text, on a .ps1 that is CRLF on disk), fm2 (two edits, the second on what the first left) and fm3 (a
# here-string, CRLF in the checked-out maker, on an LF file). And `conformance/new-host/plants/tag-results.ps1`,
# a script the check names as making no plant, which leaves a marker if it is run. It
# then makes the two trees the check is to answer the same for: a fresh clone (a checkout, whose .ps1 is CRLF
# on disk) and a `git archive --format=zip` extraction with Expand-Archive (no .git, whose .ps1 is CRLF too).
# It runs the check as a child `pwsh -NoProfile -File <script> -Root <tree>`, judges each case by the child's exit
# code and the lines it printed, and prints `PASS <case>` or `FAIL <case>: <why>`, then a count line. It exits 0
# when every case passed and 1 otherwise.
#
# The cases:
#   fixture: the checkout's .ps1 is CRLF, its .rs is LF, the extraction's .ps1 is CRLF
#                                 Controls: the trees hold the line endings the fault needs.
#   control: plain git apply in the extraction
#                                 In a copy of the extraction under the system's temp folder, outside every
#                                 repository (confirmed first; if it is inside one the case FAILS, since it
#                                 could not be made honest), `git apply --check` of the .ps1 plant is REFUSED
#                                 (the CRLF fault, #0449), the .rs plant is accepted, and the .ps1 plant is
#                                 accepted with `--ignore-whitespace`. The copy is removed at the case's end.
#   checkout, extraction          Each: exit 0, exactly two APPLIES lines, no STALE, and `Plants: 2 patches checked, 2
#                                 apply, 0 stale; 3 made by 1 scripts checked, 3 apply, 0 stale.`, every line in its
#                                 order, the tree unchanged and no marker made.
#   stale .ps1, in the checkout and in the extraction
#                                 A trailing space on a context line of the .ps1 in a copy of the tree: exit 1,
#                                 exactly one STALE line, naming the .ps1 plant, and one APPLIES line, the .rs plant.
#   stale .rs, in the extraction  A trailing space on a context line of the .rs: exit 1, STALE for the .rs plant only,
#                                 so the check has no whitespace leniency of its own.
#   widened whitespace, on the .ps1 and on the .rs, in the checkout and in the extraction
#                                 A run of spaces already inside a context line made wider (`'fn four() {}'` to
#                                 `'fn four()  {}'`): exit 1, one STALE line naming the right plant. `git apply
#                                 --ignore-whitespace` still accepts these, which a trailing space does not, so these
#                                 cases fail a check that ignores whitespace.
#   the user's git settings       The check run with `apply.whitespace=fix` in GIT_CONFIG_PARAMETERS, and again in a
#                                 GIT_CONFIG_GLOBAL file, set for that one child alone, against the extraction whose
#                                 .rs has a trailing space on a context line (plain `git apply` with that setting
#                                 accepts it): still exit 1, STALE. And `apply.whitespace=error` in
#                                 GIT_CONFIG_PARAMETERS against a tree whose third plant adds a trailing space: still
#                                 exit 0, every plant applies. Without the check's isolation these three cases fail.
#   a missing target              The .ps1 removed from a copy of the extraction: exit 1, STALE for its plant.
#   exit 2: Root missing, no patches, an empty patch folder, git not found, the temporary folder inside a repository
#                                 The last through the check's test-only seam CHECK_PLANTS_APPLY_TEMP_PARENT, which
#                                 this test sets for that one child alone and unsets at once. It also confirms the
#                                 check left nothing in that folder.
#   no leftovers                  The seam's folder, made by the test under the system's temp folder with a random
#                                 name and confirmed outside every repository (the case FAILS if it is not), holds
#                                 nothing after a normal run, and the test removes it at its end.
#   made: stale plants            A made plant's text found no times and found twice (each in the checkout and in the
#                                 extraction), a second edit that is stale, an edit that changes nothing (one with CRLF
#                                 in its texts too), two edits that undo each other, a missing file,
#                                 an empty text, a file outside the tree or outside the maker's folder, a default list
#                                 that names no definition and a definition the list leaves out: each exit 1, with STALE
#                                 lines naming the plants and why.
#   made: exit 2                  A second maker, or the first, that the check MUST NOT believe: one that does not parse,
#                                 throws, prints nothing, has no closing line, disagrees with any one count of its
#                                 closing line, ends 0
#                                 with a stale plant or 1 with none, exits 3, prints another line, checks no plant, names
#                                 a plant twice, cannot be read (held open with no sharing), cannot read its plant's file,
#                                 declares no Check switch, one inside a function only or a Check that is no switch
#                                 (never run: no marker), a .PS1 with none, a
#                                 tag-results.ps1 outside its one path, one that outlasts the time limit (ended: its
#                                 process and its child's are gone and it never woke), one beside a stale plant (2, not
#                                 1), and no maker at all.
#   made: the order               A second maker that prints its ids out of order: the check's lines are sorted.
#   the real tree                 The check at the tree this test sits in (`Split-Path -Parent $PSScriptRoot`): exit
#                                 0, every plant the test counts itself under `conformance/*/plants/patches` applies, and
#                                 every definition the test counts itself in the five makers (their `$defs` tables, read
#                                 with PowerShell's parser, and script-plants.psd1) finds its text, so the test fails when
#                                 a committed or a made plant goes stale.
#   the real makers               Each of the five, run with -Check and an empty PATH: it covers every definition; it
#                                 refuses -Check with -Plants; and in a copy of the tree in which one plant's text was
#                                 changed, it says that plant is STALE and leaves the copy as it was.
#   no private path               No line of any case holds the work folder, the temp folder, $HOME or the profile folder.
#
# Rules this test keeps:
#   - It MUST NOT write outside its work folder, but for the control's copy, the seam's folder and the folders
#     the check makes and removes, all under the system's temp folder (or under the work folder, for the one
#     seam case that is meant to be inside a repository).
#   - Its environment: at its top it removes from its own process environment GIT_DIR, GIT_WORK_TREE,
#     GIT_INDEX_FILE, GIT_OBJECT_DIRECTORY, GIT_ALTERNATE_OBJECT_DIRECTORIES, GIT_COMMON_DIR, GIT_NAMESPACE,
#     GIT_CONFIG_PARAMETERS and GIT_CONFIG_COUNT (a GIT_DIR left set would make every fixture git call write into
#     that repository), and sets GIT_CONFIG_NOSYSTEM=1 and GIT_CONFIG_GLOBAL to the null device, so no setting of
#     the user's reaches a fixture. The cases of the user's git settings set GIT_CONFIG_PARAMETERS or
#     GIT_CONFIG_GLOBAL for the one child call alone and restore it at once, and never print it.
#   - It MUST NOT print a path, an exception message or any value on an error path. A failure to build or
#     remove the work folder prints one fixed `FAIL setup` or `FAIL cleanup` line, counts as a failure, and
#     ends the test with exit 1.
#   - The fixture repository's identity is a fixed fake one, set in that repository only.
param(
  [string]$Script = (Join-Path $PSScriptRoot 'check-plants-apply.ps1'),
  [string]$Library = (Join-Path $PSScriptRoot 'plant-maker-check.ps1'),
  [string]$Work
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false

# Nothing of the caller's git environment reaches a fixture (see the header, "Its environment").
foreach ($v in @('GIT_DIR', 'GIT_WORK_TREE', 'GIT_INDEX_FILE', 'GIT_OBJECT_DIRECTORY', 'GIT_ALTERNATE_OBJECT_DIRECTORIES',
    'GIT_COMMON_DIR', 'GIT_NAMESPACE', 'GIT_CONFIG_PARAMETERS', 'GIT_CONFIG_COUNT')) {
  Remove-Item -LiteralPath "Env:$v" -ErrorAction SilentlyContinue
}
$nullDevice = if ($IsWindows) { 'NUL' } else { '/dev/null' }
[Environment]::SetEnvironmentVariable('GIT_CONFIG_NOSYSTEM', '1')
[Environment]::SetEnvironmentVariable('GIT_CONFIG_GLOBAL', $nullDevice)

$root = Split-Path -Parent $PSScriptRoot
if (-not $Work) { $Work = Join-Path $root 'target/plants-apply-test' }
$workFull = [IO.Path]::GetFullPath($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Work))
$scriptPath = [IO.Path]::GetFullPath($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Script))
$libraryPath = [IO.Path]::GetFullPath($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Library))
$pwshPath = [Environment]::ProcessPath
$utf8 = [Text.UTF8Encoding]::new($false)
$latin1 = [Text.Encoding]::Latin1
$tempRoot = [IO.Path]::GetTempPath()

# The forms a printed line MUST NOT hold. A form shorter than 4 characters is left out.
$privateForms = @($workFull, $HOME, [Environment]::GetFolderPath('UserProfile'), $tempRoot.TrimEnd('/', '\')) |
  Where-Object { -not [string]::IsNullOrWhiteSpace($_) } |
  ForEach-Object { $_; $_.Replace('\', '/') } |
  Where-Object { $_.Length -ge 4 } | Select-Object -Unique

$script:passed = 0
$script:failed = 0

function Write-Report([string]$Name, [bool]$Ok, [string]$Why) {
  if ($Ok) { $script:passed++; Write-Output "PASS $Name" }
  else { $script:failed++; Write-Output "FAIL ${Name}: $Why" }
}

function Test-HoldsPrivatePath([string[]]$Lines) {
  foreach ($l in $Lines) {
    foreach ($f in $privateForms) {
      if ($l.IndexOf($f, [StringComparison]::OrdinalIgnoreCase) -ge 0) { return $true }
    }
  }
  return $false
}

# Runs git in a folder with the settings the fixtures need, and returns its exit code and stdout lines.
function Invoke-Git([string]$Dir, [string[]]$GitArgs) {
  $out = @(& git -c core.autocrlf=false -c init.defaultBranch=main -c commit.gpgsign=false -C $Dir @GitArgs 2>$null | ForEach-Object { "$_" })
  return @{ Code = $LASTEXITCODE; Lines = $out }
}

# Runs git apply --check the way the check does, optionally with --ignore-whitespace, and returns the exit code.
function Get-ApplyCode([string]$Dir, [string]$Patch, [bool]$IgnoreWhitespace) {
  $a = @('-c', 'core.autocrlf=false', '-c', 'apply.ignorewhitespace=no', '-C', $Dir, 'apply', '--check', '--whitespace=nowarn')
  if ($IgnoreWhitespace) { $a += '--ignore-whitespace' }
  $a += $Patch
  & git @a *> $null
  return $LASTEXITCODE
}

# Replaces one exact text, found once, in a file, byte-exact otherwise (CRLF stays).
function Edit-FileText([string]$Path, [string]$Old, [string]$New) {
  $t = $latin1.GetString([IO.File]::ReadAllBytes($Path))
  $i = $t.IndexOf($Old, [StringComparison]::Ordinal)
  if ($i -lt 0 -or $t.IndexOf($Old, $i + 1, [StringComparison]::Ordinal) -ge 0) { throw 'the text was not found exactly once' }
  [IO.File]::WriteAllBytes($Path, $latin1.GetBytes($t.Replace($Old, $New)))
}

function Test-HasCrlf([string]$Path) {
  return $latin1.GetString([IO.File]::ReadAllBytes($Path)).Contains("`r`n")
}

# Runs the check as a child on a tree and returns its exit code and every line it printed. $Env is set for the
# child alone: each name is restored to what it was before the call.
function Invoke-Check([string]$Tree, [hashtable]$Env = @{}) {
  $saved = @{}
  foreach ($k in $Env.Keys) { $saved[$k] = [Environment]::GetEnvironmentVariable($k); [Environment]::SetEnvironmentVariable($k, $Env[$k]) }
  try {
    $lines = @(& $pwshPath -NoProfile -File $scriptPath -Root $Tree 2>&1 | ForEach-Object { "$_" })
    $code = $LASTEXITCODE
  } finally {
    foreach ($k in $saved.Keys) { [Environment]::SetEnvironmentVariable($k, $(if ($null -eq $saved[$k]) { [NullString]::Value } else { $saved[$k] })) }
  }
  return @{ Code = $code; Lines = $lines }
}

function Test-Outcome([string]$Case, $Run, [int]$WantCode, [string[]]$WantLines, [hashtable]$Exactly = @{}, [string[]]$RejectLines = @()) {
  if ($Run.Code -ne $WantCode) { Write-Report $Case $false "the exit code was $($Run.Code), not $WantCode"; return }
  foreach ($w in $WantLines) {
    if (@($Run.Lines | Where-Object { $_ -match $w }).Count -lt 1) { Write-Report $Case $false "no line matched /$w/"; return }
  }
  foreach ($r in $RejectLines) {
    if (@($Run.Lines | Where-Object { $_ -match $r }).Count -gt 0) { Write-Report $Case $false "a line matched /$r/"; return }
  }
  foreach ($k in $Exactly.Keys) {
    $n = @($Run.Lines | Where-Object { $_ -match $k }).Count
    if ($n -ne $Exactly[$k]) { Write-Report $Case $false "$n lines matched /$k/, not $($Exactly[$k])"; return }
  }
  if (Test-HoldsPrivatePath $Run.Lines) { Write-Report $Case $false 'a line held the work folder, the temp folder, the home folder or the profile folder'; return }
  Write-Report $Case $true ''
}

# Every file of a tree, hidden ones and .git included, as `<path> <hash>`, sorted.
function Get-TreeState([string]$Tree) {
  return @(Get-ChildItem -LiteralPath $Tree -Recurse -File -Force | ForEach-Object {
      '{0} {1}' -f [IO.Path]::GetRelativePath($Tree, $_.FullName), (Get-FileHash -LiteralPath $_.FullName).Hash
    } | Sort-Object -CaseSensitive)
}

# A made-up maker in the real ones' form: its definitions, its default list and the folder it keeps to.
function Get-FxMakerText([string]$Defs, [string]$Listed = "'fm1', 'fm2', 'fm3'", [string]$Under = '') {
  $keep = if ($Under) { " -Under '$Under'" } else { '' }
  return @"
# A made-up plant maker.
param([switch]`$Check)
`$ErrorActionPreference = 'Stop'
`$repo = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent `$PSScriptRoot))
. (Join-Path `$repo 'scripts/plant-maker-check.ps1')
`$defs = [ordered]@{
$Defs
}
`$result = Invoke-PlantMakerCheck -Root `$repo -Defs `$defs -Listed @($Listed)$keep
`$result.Lines
exit `$result.Code

"@
}

# The exit 2 of a check that could not believe one maker: the FAIL line naming it, and no closing line.
function Test-Refused([string]$Case, $Run, [string]$Maker, [string]$Why) {
  Test-Outcome $Case $Run 2 @("^FAIL $([regex]::Escape($Maker)): $Why") @{ '^FAIL ' = 1; '^Plants: ' = 0 }
}

# The definitions of a real maker, by the test's own reading: the pairs of its `$defs = ...@{}` table, in order.
# Old is the text when it is a constant string, and otherwise $null.
function Get-MakerDefs([string]$Path) {
  $tokens = $null
  $errors = $null
  $ast = [System.Management.Automation.Language.Parser]::ParseFile($Path, [ref]$tokens, [ref]$errors)
  if (@($errors).Count -gt 0) { throw 'a maker does not parse' }
  $assign = $ast.Find({ param($a)
      $a -is [System.Management.Automation.Language.AssignmentStatementAst] -and
      $a.Left -is [System.Management.Automation.Language.VariableExpressionAst] -and $a.Left.VariablePath.UserPath -eq 'defs' }, $true)
  $isTable = { param($a) $a -is [System.Management.Automation.Language.HashtableAst] }
  foreach ($pair in $assign.Right.Find($isTable, $true).KeyValuePairs) {
    $old = $null
    foreach ($member in $pair.Item2.Find($isTable, $true).KeyValuePairs) {
      if ($member.Item1.Value -ne 'Old') { continue }
      $expression = $member.Item2.PipelineElements[0].Expression
      if ($expression -is [System.Management.Automation.Language.StringConstantExpressionAst]) { $old = $expression.Value }
    }
    [pscustomobject]@{ Id = [string]$pair.Item1.Value; Old = $old }
  }
}

# Runs a real maker as the check does, with an empty PATH, so it finds neither git nor tar.
function Invoke-Maker([string]$Path, [string]$EmptyPath, [string[]]$More = @()) {
  $saved = $env:PATH
  $env:PATH = $EmptyPath
  try {
    $lines = @(& $pwshPath -NoProfile -NonInteractive -File $Path -Check @More 2>&1 | ForEach-Object { "$_" })
    $code = $LASTEXITCODE
  } finally {
    $env:PATH = $saved
  }
  return @{ Code = $code; Lines = $lines }
}

if (Test-Path -LiteralPath $workFull) {
  Write-Output 'FAIL setup: the work folder exists already, and the test never touches a folder it did not make.'
  exit 1
}

$p1 = 'conformance/fx/plants/patches/p1.patch'
$p2 = 'conformance/fx/plants/patches/p2.patch'
$phase = 'setup'
$controlCopy = $null
$seamOk = $null
$parentFull = Split-Path -Parent $workFull
$parentExisted = Test-Path -LiteralPath $parentFull
try {
  [void](New-Item -ItemType Directory -Path $workFull -ErrorAction Stop)
  if (-not (Get-Command git -CommandType Application -ErrorAction SilentlyContinue)) { throw 'git' }

  # The fixture repository: the rules of the real .gitattributes, a .ps1 and a .rs, a plant on each.
  $src = Join-Path $workFull 'fx-src'
  [void](New-Item -ItemType Directory -Path $src -ErrorAction Stop)
  [void](Invoke-Git $src @('init', '-q'))
  [void](Invoke-Git $src @('config', 'user.name', 'test'))
  [void](Invoke-Git $src @('config', 'user.email', 'test@example.invalid'))
  [void](Invoke-Git $src @('config', 'core.autocrlf', 'false'))
  [IO.File]::WriteAllText((Join-Path $src '.gitattributes'), "*      text=auto eol=lf`n*.cmd  text eol=crlf`n*.ps1  text eol=crlf`n", $utf8)
  $psText = "# Fixture script.`n`$ErrorActionPreference = 'Stop'`nWrite-Output 'line three'`nWrite-Output 'line four'`nWrite-Output 'line five'`nWrite-Output 'line six'`nWrite-Output 'line seven'`nWrite-Output 'line eight'`nWrite-Output 'line nine'`nWrite-Output 'line ten'`n"
  $rsText = "// Fixture.`nfn one() {}`nfn two() {}`nfn three() {}`nfn four() {}`nfn five() {}`nfn six() {}`nfn seven() {}`nfn eight() {}`nfn nine() {}`n"
  [IO.File]::WriteAllText((Join-Path $src 'a.ps1'), $psText, $utf8)
  [IO.File]::WriteAllText((Join-Path $src 'b.rs'), $rsText, $utf8)
  # The made plants: their three files, their maker, the shared check, and a script that makes no plant.
  [IO.File]::WriteAllText((Join-Path $src 'm.ps1'), "# Fixture.`nWrite-Output 'one'`nWrite-Output 'two'`nWrite-Output 'three'`n", $utf8)
  [IO.File]::WriteAllText((Join-Path $src 'n.rs'), "// Fixture.`nfn one() {}`n", $utf8)
  [IO.File]::WriteAllText((Join-Path $src 'o.rs'), "// Fixture.`nfn alpha() {}`nfn beta() {}`n", $utf8)
  $fm1 = @'
  fm1 = @{ File = 'm.ps1'; Old = "Write-Output 'two'`nWrite-Output 'three'`n"; New = "Write-Output 'TWO'`nWrite-Output 'three'`n" }
'@
  $fm2 = @'
  fm2 = @{ File = 'n.rs'; Edits = @(@{ Old = 'fn one() {}'; New = 'fn one() { 1 }' }, @{ Old = 'fn one() { 1 }'; New = 'fn one() { 2 }' }) }
'@
  $fm3 = "  fm3 = @{ File = 'o.rs'; Old = @'`nfn alpha() {}`nfn beta() {}`n'@; New = 'fn gamma() {}' }"
  $soundDefs = $fm1, $fm2, $fm3 -join "`n"
  [void](New-Item -ItemType Directory -Path (Join-Path $src 'scripts'), (Join-Path $src 'conformance/fx/plants'), (Join-Path $src 'conformance/new-host/plants') -Force -ErrorAction Stop)
  Copy-Item -LiteralPath $libraryPath -Destination (Join-Path $src 'scripts/plant-maker-check.ps1') -ErrorAction Stop
  $maker = 'conformance/fx/plants/make-plants.ps1'
  [IO.File]::WriteAllText((Join-Path $src $maker), (Get-FxMakerText $soundDefs), $utf8)
  [IO.File]::WriteAllText((Join-Path $src 'conformance/new-host/plants/tag-results.ps1'), "[IO.File]::WriteAllText((Join-Path `$PSScriptRoot 'ran.marker'), 'ran')`n", $utf8)
  [void](Invoke-Git $src @('add', '-A'))
  $c = Invoke-Git $src @('commit', '-q', '-m', 'base')
  if ($c.Code -ne 0) { throw 'commit' }

  [void](New-Item -ItemType Directory -Path (Join-Path $src 'conformance/fx/plants/patches') -Force -ErrorAction Stop)
  foreach ($e in @(@('a.ps1', "'line six'", "'line SIX'", $p1), @('b.rs', 'fn five() {}', 'fn five() { 5 }', $p2))) {
    Edit-FileText (Join-Path $src $e[0]) $e[1] $e[2]
    $d = Invoke-Git $src @('diff', '--', $e[0])
    if ($d.Code -ne 0 -or $d.Lines.Count -lt 5) { throw 'diff' }
    [IO.File]::WriteAllText((Join-Path $src $e[3]), (($d.Lines -join "`n") + "`n"), $utf8)
    [void](Invoke-Git $src @('checkout', '--', $e[0]))
  }
  [void](Invoke-Git $src @('add', '-A'))
  $c = Invoke-Git $src @('commit', '-q', '-m', 'plants')
  if ($c.Code -ne 0) { throw 'commit' }

  # A third plant, kept out of the commit: a good one that adds a line ending in a space. It is written into one
  # copy of the extraction only, for the case that `apply.whitespace=error` must not make it stale.
  Edit-FileText (Join-Path $src 'b.rs') 'fn eight() {}' 'fn eight() {} '
  $d = Invoke-Git $src @('diff', '--', 'b.rs')
  if ($d.Code -ne 0 -or $d.Lines.Count -lt 5) { throw 'diff' }
  $p3Text = (($d.Lines -join "`n") + "`n")
  [void](Invoke-Git $src @('checkout', '--', 'b.rs'))
  if (-not [string]::IsNullOrEmpty((Invoke-Git $src @('status', '--porcelain')).Lines -join '')) { throw 'dirty' }

  # The two trees: a clone (a checkout) and a zip extraction (no .git).
  $co = Join-Path $workFull 'fx-checkout'
  & git -c core.autocrlf=false clone -q $src $co *> $null
  if ($LASTEXITCODE -ne 0) { throw 'clone' }
  $zip = Join-Path $workFull 'fx.zip'
  $z = Invoke-Git $src @('archive', '--format=zip', '-o', $zip, 'HEAD')
  if ($z.Code -ne 0) { throw 'archive' }
  $ex = Join-Path $workFull 'fx-extract'
  Expand-Archive -LiteralPath $zip -DestinationPath $ex -ErrorAction Stop
  Remove-Item -LiteralPath $zip -Force -ErrorAction Stop

  # Copies to make stale, each in a folder of its own.
  $coStale = Join-Path $workFull 'fx-checkout-stale'
  $exStale = Join-Path $workFull 'fx-extract-stale'
  $exStaleRs = Join-Path $workFull 'fx-extract-stale-rs'
  $exGone = Join-Path $workFull 'fx-extract-gone'
  # A run of spaces made wider inside a context line: stale for the check, not for `--ignore-whitespace`.
  $coWide = Join-Path $workFull 'fx-checkout-wide'
  $coWideRs = Join-Path $workFull 'fx-checkout-wide-rs'
  $exWide = Join-Path $workFull 'fx-extract-wide'
  $exWideRs = Join-Path $workFull 'fx-extract-wide-rs'
  # The extraction with a third, good plant that adds a trailing space.
  $exWsAdd = Join-Path $workFull 'fx-extract-ws-add'
  foreach ($pair in @(@($co, $coStale), @($ex, $exStale), @($ex, $exStaleRs), @($ex, $exGone), @($co, $coWide), @($co, $coWideRs),
      @($ex, $exWide), @($ex, $exWideRs), @($ex, $exWsAdd))) {
    Copy-Item -LiteralPath $pair[0] -Destination $pair[1] -Recurse -ErrorAction Stop
  }
  Edit-FileText (Join-Path $coStale 'a.ps1') "'line five'" "'line five' "
  Edit-FileText (Join-Path $exStale 'a.ps1') "'line five'" "'line five' "
  Edit-FileText (Join-Path $exStaleRs 'b.rs') 'fn four() {}' 'fn four() {} '
  Remove-Item -LiteralPath (Join-Path $exGone 'a.ps1') -Force -ErrorAction Stop
  Edit-FileText (Join-Path $coWide 'a.ps1') "Write-Output 'line five'" "Write-Output  'line five'"
  Edit-FileText (Join-Path $coWideRs 'b.rs') 'fn four() {}' 'fn four()  {}'
  Edit-FileText (Join-Path $exWide 'a.ps1') "Write-Output 'line five'" "Write-Output  'line five'"
  Edit-FileText (Join-Path $exWideRs 'b.rs') 'fn four() {}' 'fn four()  {}'
  $p3 = 'conformance/fx/plants/patches/p3.patch'
  [IO.File]::WriteAllText((Join-Path $exWsAdd $p3), $p3Text, $utf8)
  # A git config file that makes `git apply` fix whitespace, for GIT_CONFIG_GLOBAL.
  $fixConfig = Join-Path $workFull 'fix-whitespace.gitconfig'
  [IO.File]::WriteAllText($fixConfig, "[apply]`n`twhitespace = fix`n", $utf8)

  # Trees the check cannot run on.
  $noPatches = Join-Path $workFull 'fx-no-patches'
  [void](New-Item -ItemType Directory -Path $noPatches -ErrorAction Stop)
  $emptyPatches = Join-Path $workFull 'fx-empty-patches'
  [void](New-Item -ItemType Directory -Path (Join-Path $emptyPatches 'conformance/fx/plants/patches') -Force -ErrorAction Stop)
  $missing = Join-Path $workFull 'fx-missing'
  $noGit = Join-Path $workFull 'fx-no-git-path'
  [void](New-Item -ItemType Directory -Path $noGit -ErrorAction Stop)
  # The seam's parent folder, inside the checkout's repository.
  $seamParent = Join-Path $co 'seam-parent'
  [void](New-Item -ItemType Directory -Path $seamParent -ErrorAction Stop)
  # A seam parent folder outside every repository, for the no-leftovers case: under the system's temp folder, with
  # a random name, and removed in the finally. Its place is confirmed after it is made.
  $seamOk = Join-Path $tempRoot ('cpa-seam-' + [IO.Path]::GetRandomFileName().Replace('.', ''))
  [void](New-Item -ItemType Directory -Path $seamOk -ErrorAction Stop)

  # Copies for the made plants, each in a folder of its own.
  function New-Copy([string]$From, [string]$Name) {
    $to = Join-Path $workFull $Name
    Copy-Item -LiteralPath $From -Destination $to -Recurse -Force -ErrorAction Stop
    return $to
  }
  # A copy of the extraction whose first maker is written anew.
  function New-MakerCopy([string]$Name, [string]$Text) {
    $to = New-Copy $ex $Name
    [IO.File]::WriteAllText((Join-Path $to $maker), $Text, $utf8)
    return $to
  }
  # A copy of the extraction with a second maker beside the sound one.
  $more = 'conformance/fx/plants/make-more.ps1'
  function New-SecondCopy([string]$Name, [string]$Text) {
    $to = New-Copy $ex $Name
    [IO.File]::WriteAllText((Join-Path $to $more), $Text, $utf8)
    return $to
  }

  $phase = 'run'

  # The trees hold the line endings the fault needs.
  Write-Report 'fixture: the checkout''s .ps1 is CRLF' (Test-HasCrlf (Join-Path $co 'a.ps1')) 'it holds no CRLF'
  Write-Report 'fixture: the checkout''s .rs is LF' (-not (Test-HasCrlf (Join-Path $co 'b.rs'))) 'it holds CRLF'
  Write-Report 'fixture: the extraction''s .ps1 is CRLF' (Test-HasCrlf (Join-Path $ex 'a.ps1')) 'it holds no CRLF'
  Write-Report 'fixture: the extraction has no .git' (-not (Test-Path -LiteralPath (Join-Path $ex '.git'))) 'it has one'

  # The control: plain git apply of the .ps1 plant in the extraction, outside every repository.
  $controlCopy = Join-Path $tempRoot ('cpa-control-' + [IO.Path]::GetRandomFileName().Replace('.', ''))
  Copy-Item -LiteralPath $ex -Destination $controlCopy -Recurse -ErrorAction Stop
  & git -C $controlCopy rev-parse --is-inside-work-tree *> $null
  if ($LASTEXITCODE -eq 0) {
    Write-Report 'control: plain git apply in the extraction' $false 'the control copy is inside a repository, so the control is not honest'
  } else {
    $plain1 = Get-ApplyCode $controlCopy (Join-Path $controlCopy $p1) $false
    $plain2 = Get-ApplyCode $controlCopy (Join-Path $controlCopy $p2) $false
    $loose1 = Get-ApplyCode $controlCopy (Join-Path $controlCopy $p1) $true
    if ($plain1 -eq 0) { Write-Report 'control: plain git apply in the extraction' $false 'the .ps1 plant was accepted, so the fixture does not reproduce the CRLF fault' }
    elseif ($plain2 -ne 0) { Write-Report 'control: plain git apply in the extraction' $false 'the .rs plant was refused too, so the fault is not the line ending alone' }
    elseif ($loose1 -ne 0) { Write-Report 'control: plain git apply in the extraction' $false 'the .ps1 plant was refused even with --ignore-whitespace' }
    else { Write-Report 'control: plain git apply in the extraction' $true '' }
  }
  Remove-Item -LiteralPath $controlCopy -Recurse -Force -ErrorAction Stop
  $controlCopy = $null

  $twoApply = @{ '^APPLIES ' = 2; '^STALE ' = 0 }
  $run = Invoke-Check $co
  Test-Outcome 'checkout: both plants apply' $run 0 @('^Plants: 2 patches checked, 2 apply, 0 stale; 3 made by 1 scripts checked, 3 apply, 0 stale\.$', "^APPLIES $([regex]::Escape($p1))$", "^APPLIES $([regex]::Escape($p2))$") $twoApply
  $run = Invoke-Check $ex
  Test-Outcome 'extraction: both plants apply, the same answer' $run 0 @('^Plants: 2 patches checked, 2 apply, 0 stale; 3 made by 1 scripts checked, 3 apply, 0 stale\.$', "^APPLIES $([regex]::Escape($p1))$", "^APPLIES $([regex]::Escape($p2))$") $twoApply

  $oneStale = @{ '^APPLIES ' = 1; '^STALE ' = 1 }
  $run = Invoke-Check $coStale
  Test-Outcome 'stale .ps1 in the checkout' $run 1 @("^STALE $([regex]::Escape($p1)): ", "^APPLIES $([regex]::Escape($p2))$", '^Plants: 2 patches checked, 1 apply, 1 stale; 3 made by 1 scripts checked, 3 apply, 0 stale\.$') $oneStale
  $run = Invoke-Check $exStale
  Test-Outcome 'stale .ps1 in the extraction' $run 1 @("^STALE $([regex]::Escape($p1)): ", "^APPLIES $([regex]::Escape($p2))$", '^Plants: 2 patches checked, 1 apply, 1 stale; 3 made by 1 scripts checked, 3 apply, 0 stale\.$') $oneStale
  $run = Invoke-Check $exStaleRs
  Test-Outcome 'stale .rs in the extraction: no whitespace leniency' $run 1 @("^STALE $([regex]::Escape($p2)): ", "^APPLIES $([regex]::Escape($p1))$", '^Plants: 2 patches checked, 1 apply, 1 stale; 3 made by 1 scripts checked, 3 apply, 0 stale\.$') $oneStale
  $run = Invoke-Check $exGone
  Test-Outcome 'a missing target is stale' $run 1 @("^STALE $([regex]::Escape($p1)): ", "^APPLIES $([regex]::Escape($p2))$") $oneStale

  # Widened whitespace inside a context line: `git apply --ignore-whitespace` accepts it, so a check that ignores
  # whitespace passes these, and they fail. Each case names the plant that is stale.
  $run = Invoke-Check $coWide
  Test-Outcome 'widened whitespace, .ps1 in the checkout' $run 1 @("^STALE $([regex]::Escape($p1)): ", "^APPLIES $([regex]::Escape($p2))$", '^Plants: 2 patches checked, 1 apply, 1 stale; 3 made by 1 scripts checked, 3 apply, 0 stale\.$') $oneStale
  $run = Invoke-Check $coWideRs
  Test-Outcome 'widened whitespace, .rs in the checkout' $run 1 @("^STALE $([regex]::Escape($p2)): ", "^APPLIES $([regex]::Escape($p1))$", '^Plants: 2 patches checked, 1 apply, 1 stale; 3 made by 1 scripts checked, 3 apply, 0 stale\.$') $oneStale
  $run = Invoke-Check $exWide
  Test-Outcome 'widened whitespace, .ps1 in the extraction' $run 1 @("^STALE $([regex]::Escape($p1)): ", "^APPLIES $([regex]::Escape($p2))$", '^Plants: 2 patches checked, 1 apply, 1 stale; 3 made by 1 scripts checked, 3 apply, 0 stale\.$') $oneStale
  $run = Invoke-Check $exWideRs
  Test-Outcome 'widened whitespace, .rs in the extraction' $run 1 @("^STALE $([regex]::Escape($p2)): ", "^APPLIES $([regex]::Escape($p1))$", '^Plants: 2 patches checked, 1 apply, 1 stale; 3 made by 1 scripts checked, 3 apply, 0 stale\.$') $oneStale

  # The user's git settings: set for the one child call alone, restored by Invoke-Check, never printed.
  $run = Invoke-Check $exStaleRs @{ GIT_CONFIG_PARAMETERS = "'apply.whitespace'='fix'" }
  Test-Outcome 'git settings: apply.whitespace=fix in GIT_CONFIG_PARAMETERS does not make a stale plant apply' $run 1 @("^STALE $([regex]::Escape($p2)): ") $oneStale
  $run = Invoke-Check $exStaleRs @{ GIT_CONFIG_GLOBAL = $fixConfig }
  Test-Outcome 'git settings: apply.whitespace=fix in GIT_CONFIG_GLOBAL does not make a stale plant apply' $run 1 @("^STALE $([regex]::Escape($p2)): ") $oneStale
  $run = Invoke-Check $exWsAdd @{ GIT_CONFIG_PARAMETERS = "'apply.whitespace'='error'" }
  Test-Outcome 'git settings: apply.whitespace=error does not make a plant that adds a trailing space stale' $run 0 @('^Plants: 3 patches checked, 3 apply, 0 stale; 3 made by 1 scripts checked, 3 apply, 0 stale\.$') @{ '^APPLIES ' = 3; '^STALE ' = 0 }

  $run = Invoke-Check $missing
  Test-Outcome 'exit 2: Root missing' $run 2 @('^FAIL Root is not a folder\.$') @{ '^APPLIES ' = 0 }
  $run = Invoke-Check $noPatches
  Test-Outcome 'exit 2: no patches' $run 2 @('^FAIL No plant patch was found') @{ '^APPLIES ' = 0; '^Plants: ' = 0 }
  $run = Invoke-Check $emptyPatches
  Test-Outcome 'exit 2: an empty patch folder' $run 2 @('^FAIL No plant patch was found') @{ '^APPLIES ' = 0; '^Plants: ' = 0 }
  $run = Invoke-Check $co @{ PATH = $noGit }
  Test-Outcome 'exit 2: git not found' $run 2 @('^FAIL git was not found\.$') @{ '^APPLIES ' = 0 }
  $run = Invoke-Check $ex @{ CHECK_PLANTS_APPLY_TEMP_PARENT = $seamParent }
  Test-Outcome 'exit 2: the temporary folder inside a repository' $run 2 @('^FAIL The temporary folder is inside a git repository') @{ '^APPLIES ' = 0; '^Plants: ' = 0 }
  $left = @(Get-ChildItem -LiteralPath $seamParent -Force)
  Write-Report 'exit 2: nothing left in the repository after it' ($left.Count -eq 0) "$($left.Count) items were left"

  & git -C $seamOk rev-parse --is-inside-work-tree *> $null
  if ($LASTEXITCODE -eq 0) {
    $why = 'the seam folder is inside a repository, so the case is not honest'
    Write-Report 'the seam outside a repository: both plants apply' $false $why
    Write-Report 'no leftovers: the seam folder is empty after a normal run' $false $why
  } else {
    $run = Invoke-Check $ex @{ CHECK_PLANTS_APPLY_TEMP_PARENT = $seamOk }
    Test-Outcome 'the seam outside a repository: both plants apply' $run 0 @('^Plants: 2 patches checked, 2 apply, 0 stale; 3 made by 1 scripts checked, 3 apply, 0 stale\.$') $twoApply
    $left = @(Get-ChildItem -LiteralPath $seamOk -Force)
    Write-Report 'no leftovers: the seam folder is empty after a normal run' ($left.Count -eq 0) "$($left.Count) items were left"
  }

  # --- The plants that scripts make -----------------------------------------------------------------------------
  $m = [regex]::Escape($maker)
  $soundLines = @("APPLIES $p1", "APPLIES $p2", "FOUND $maker fm1", "FOUND $maker fm2", "FOUND $maker fm3",
    'Plants: 2 patches checked, 2 apply, 0 stale; 3 made by 1 scripts checked, 3 apply, 0 stale.')
  Write-Report 'made fixture: the checkout''s m.ps1 and maker are CRLF' ((Test-HasCrlf (Join-Path $co 'm.ps1')) -and (Test-HasCrlf (Join-Path $co $maker))) 'one holds no CRLF'
  Write-Report 'made fixture: the checkout''s o.rs is LF' (-not (Test-HasCrlf (Join-Path $co 'o.rs'))) 'it holds CRLF'
  foreach ($tree in @(@('checkout', $co), @('extraction', $ex))) {
    $before = Get-TreeState $tree[1]
    $run = Invoke-Check $tree[1]
    $same = ($run.Lines -join "`n") -ceq ($soundLines -join "`n")
    Write-Report "made, $($tree[0]): a CRLF file and an LF text, and an LF file and a CRLF text: all found, exit 0, the lines in order" ($run.Code -eq 0 -and $same) "exit $($run.Code), $($run.Lines.Count) lines"
    $after = Get-TreeState $tree[1]
    Write-Report "made, $($tree[0]): the tree is unchanged, and no script that makes no plant was run" (($before -join "`n") -ceq ($after -join "`n") -and $after.Count -gt 5) 'a file was changed, made or removed'
  }

  $oneMade = @{ '^STALE ' = 1; '^FOUND ' = 2; '^FAIL ' = 0 }
  $twoStale = 'Plants: 2 patches checked, 2 apply, 0 stale; 3 made by 1 scripts checked, 2 apply, 1 stale.'
  $closing = "^$([regex]::Escape($twoStale))$"
  foreach ($tree in @(@('checkout', $co), @('extraction', $ex))) {
    $zero = New-Copy $tree[1] "made-zero-$($tree[0])"
    Edit-FileText (Join-Path $zero 'm.ps1') "'two'" "'deux'"
    $run = Invoke-Check $zero
    Test-Outcome "made, $($tree[0]): a text found no times is stale" $run 1 @("^STALE $m fm1: the text to plant was found 0 times, not once$", $closing) $oneMade
    $twice = New-Copy $tree[1] "made-twice-$($tree[0])"
    [IO.File]::AppendAllText((Join-Path $twice 'm.ps1'), "Write-Output 'two'`r`nWrite-Output 'three'`r`n", $utf8)
    $run = Invoke-Check $twice
    Test-Outcome "made, $($tree[0]): a text found twice is stale" $run 1 @("^STALE $m fm1: the text to plant was found 2 times, not once$", $closing) $oneMade
  }

  $second = @'
  fm2 = @{ File = 'n.rs'; Edits = @(@{ Old = 'fn one() {}'; New = 'fn one() { 1 }' }, @{ Old = 'fn nine() {}'; New = 'fn one() { 2 }' }) }
'@
  $run = Invoke-Check (New-MakerCopy 'made-second' (Get-FxMakerText ($fm1, $second, $fm3 -join "`n")))
  Test-Outcome 'made: a second edit that is stale' $run 1 @("^STALE $m fm2: the text to plant was found 0 times, not once$", $closing) $oneMade
  foreach ($c in @(
      @('an edit that changes nothing', "  fm3 = @{ File = 'o.rs'; Old = 'fn alpha() {}'; New = 'fn alpha() {}' }", 'the file did not change'),
      @('an edit whose CRLF texts are the same', '  fm3 = @{ File = ''o.rs''; Old = "fn alpha() {}`r`nfn beta() {}"; New = "fn alpha() {}`r`nfn beta() {}" }', 'the file did not change'),
      @('a pair of edits that undo each other', "  fm3 = @{ File = 'o.rs'; Edits = @(@{ Old = 'fn alpha() {}'; New = 'fn gamma() {}' }, @{ Old = 'fn gamma() {}'; New = 'fn alpha() {}' }) }", 'the file did not change'),
      @('an empty text', "  fm3 = @{ File = 'o.rs'; Old = ''; New = 'fn gamma() {}' }", 'its exact text is empty'),
      @('a file outside the tree', "  fm3 = @{ File = '../o.rs'; Old = 'fn alpha() {}'; New = 'fn gamma() {}' }", 'its file is not a path inside the tree'))) {
    $run = Invoke-Check (New-MakerCopy "made-$($c[0] -replace ' ', '-')" (Get-FxMakerText ($fm1, $fm2, $c[1] -join "`n")))
    Test-Outcome "made: $($c[0]) is stale" $run 1 @("^STALE $m fm3: $($c[2])$", $closing) $oneMade
  }
  $gone = New-Copy $ex 'made-gone'
  Remove-Item -LiteralPath (Join-Path $gone 'o.rs') -Force -ErrorAction Stop
  $run = Invoke-Check $gone
  Test-Outcome 'made: a missing file is stale' $run 1 @("^STALE $m fm3: its file is missing$", $closing) $oneMade
  $run = Invoke-Check (New-MakerCopy 'made-under' (Get-FxMakerText $soundDefs -Under 'n'))
  Test-Outcome 'made: a file outside the folder its maker keeps to is stale' $run 1 @("^STALE $m fm1: its file is not under n$", "^STALE $m fm3: its file is not under n$") @{ '^STALE ' = 2; '^FOUND ' = 1 }
  $run = Invoke-Check (New-MakerCopy 'made-listed' (Get-FxMakerText $soundDefs -Listed "'fm1', 'fm2', 'fm3', 'fm9'"))
  Test-Outcome 'made: a default list that names no definition' $run 1 @("^STALE $m fm9: the default list names it, and no plant is defined$", '; 4 made by 1 scripts checked, 3 apply, 1 stale\.$') @{ '^STALE ' = 1; '^FOUND ' = 3 }
  $run = Invoke-Check (New-MakerCopy 'made-unlisted' (Get-FxMakerText $soundDefs -Listed "'fm1', 'fm2'"))
  Test-Outcome 'made: a definition the default list leaves out' $run 1 @("^STALE $m fm3: the default list does not name it$", $closing) $oneMade

  # Makers the check MUST NOT believe, each beside the sound one, so a check that skipped it would exit 0.
  $head = "param([switch]`$Check)`n"
  $digest = '0' * 64
  $found = "'FOUND x f $digest'`n"
  $one = "'Checked: 1 plants, 1 found, 0 stale.'`n"
  $marker = "[IO.File]::WriteAllText((Join-Path `$PSScriptRoot 'ran.marker'), 'ran')`n"
  foreach ($c in @(
      @('a maker that does not parse', "$head function {`n", 'it could not be read, or does not parse'),
      @('a maker that throws', "${head}throw 'no'`n", 'it did not end with its closing line'),
      @('a maker that ends 0 and prints nothing', "${head}exit 0`n", 'it did not end with its closing line'),
      @('a maker with no closing line', "$head$found", 'it did not end with its closing line'),
      @('a closing count of plants that disagrees', "$head$found'Checked: 9 plants, 1 found, 0 stale.'`n", 'its closing line does not agree'),
      @('a closing count of found plants that disagrees', "$head$found'Checked: 1 plants, 2 found, 0 stale.'`n", 'its closing line does not agree'),
      @('a closing count of stale plants that disagrees', "$head$found'Checked: 1 plants, 1 found, 5 stale.'`n", 'its closing line does not agree'),
      @('exit 0 with a stale plant', "$head'STALE x f: gone'`n'Checked: 1 plants, 0 found, 1 stale.'`nexit 0`n", 'its exit code does not agree'),
      @('exit 1 with no stale plant', "$head$found${one}exit 1`n", 'its exit code does not agree'),
      @('exit 3', "$head$found${one}exit 3`n", 'it exited 3\.'),
      @('a found line with no digest', "$head'FOUND x f'`n$one", 'it printed a line that is not a FOUND or a STALE line'),
      @('a maker that prints another line', "$head$found'Done.'`n$one", 'it printed a line that is not'),
      @('a maker that checks no plant', "$head'Checked: 0 plants, 0 found, 0 stale.'`n", 'it checked no plant'),
      @('a maker that names a plant twice', "$head$found$found'Checked: 2 plants, 2 found, 0 stale.'`n", 'it named a plant twice'))) {
    $run = Invoke-Check (New-SecondCopy "made-bad-$($c[0] -replace ' ', '-')" $c[1])
    Test-Refused "made, exit 2: $($c[0])" $run $more $c[2]
  }
  # A script with no Check switch takes -Check in silence and does its real work: it MUST NOT be run.
  foreach ($c in @(@('no Check switch', ''), @('a Check that is no switch', "param([string]`$Check)`n"),
      @('a Check switch in a function only', "param([string]`$Other)`nfunction Get-It { param([switch]`$Check) }`n"))) {
    $tree = New-SecondCopy "made-$($c[0] -replace ' ', '-')" "$($c[1])$marker$found$one"
    $run = Invoke-Check $tree
    Test-Refused "made, exit 2: $($c[0])" $run $more 'it declares no Check switch, so it was not run\.$'
    Write-Report "made: a script with $($c[0]) was never run" (-not (Test-Path -LiteralPath (Join-Path $tree 'conformance/fx/plants/ran.marker'))) 'its marker is there'
  }
  $upper = 'conformance/fx/plants/make-upper.PS1'
  $tree = New-Copy $ex 'made-upper'
  [IO.File]::WriteAllText((Join-Path $tree $upper), $marker, $utf8)
  $run = Invoke-Check $tree
  Test-Refused 'made, exit 2: a .PS1 script is looked at too' $run $upper 'it declares no Check switch'
  # A maker that cannot be believed beside a plant that is stale: 2, never 1.
  $tree = New-SecondCopy 'made-refused-and-stale' "${head}exit 3`n"
  Edit-FileText (Join-Path $tree 'm.ps1') "'two'" "'deux'"
  $run = Invoke-Check $tree
  Test-Outcome 'made, exit 2: a refused maker beside a stale plant' $run 2 @("^FAIL $([regex]::Escape($more)): it exited 3\.$", "^STALE $m fm1: ") @{ '^FAIL ' = 1; '^STALE ' = 1; '^Plants: ' = 0 }
  $tree = New-Copy $ex 'made-other-tag-results'
  [IO.File]::WriteAllText((Join-Path $tree 'conformance/fx/plants/tag-results.ps1'), $marker, $utf8)
  $run = Invoke-Check $tree
  Test-Refused 'made, exit 2: a tag-results.ps1 outside its one path is no exempt script' $run 'conformance/fx/plants/tag-results.ps1' 'it declares no Check switch'

  # Files held open with no sharing: the maker itself, then a plant's file.
  foreach ($c in @(@('a maker that cannot be read', $more, 'it could not be read'), @('a maker that cannot read a plant''s file', 'o.rs', 'it exited 2\.'))) {
    $tree = New-SecondCopy "made-locked-$($c[1] -replace '[/.]', '-')" "$head$found$one"
    $held = [IO.File]::Open((Join-Path $tree $c[1]), [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
    try { $run = Invoke-Check $tree } finally { $held.Dispose() }
    Test-Refused "made, exit 2: $($c[0])" $run $(if ($c[1] -ceq $more) { $more } else { $maker }) $c[2]
  }

  # A maker that outlasts the time limit, with a child of its own: both are ended, so neither process is left and it
  # never wakes. The limit leaves two starts of pwsh their time on a loaded host.
  $slow = @"
$head[IO.File]::WriteAllText((Join-Path `$PSScriptRoot 'pid.txt'), [string]`$PID)
`$env:FX_CHILD_PID = Join-Path `$PSScriptRoot 'child-pid.txt'
& ([Environment]::ProcessPath) -NoProfile -NonInteractive -Command '[IO.File]::WriteAllText(`$env:FX_CHILD_PID, [string]`$PID); Start-Sleep -Seconds 120'
[IO.File]::WriteAllText((Join-Path `$PSScriptRoot 'woke.marker'), 'woke')
$found$one
"@
  $tree = New-SecondCopy 'made-slow' $slow
  $run = Invoke-Check $tree @{ CHECK_PLANTS_APPLY_MAKER_SECONDS = '30' }
  Test-Refused 'made, exit 2: a maker that outlasts the time limit' $run $more 'it did not end within 30 seconds\.$'
  $plants = Join-Path $tree 'conformance/fx/plants'
  foreach ($c in @(@('the maker that outlasted the time limit', 'pid.txt'), @('its child', 'child-pid.txt'))) {
    $pidFile = Join-Path $plants $c[1]
    $alive = $true
    # An ended process can be listed for a moment.
    for ($i = 0; $alive -and $i -lt 20; $i++) {
      if ($i -gt 0) { Start-Sleep -Milliseconds 500 }
      $alive = -not (Test-Path -LiteralPath $pidFile) -or [bool](Get-Process -Id ([int][IO.File]::ReadAllText($pidFile)) -ErrorAction SilentlyContinue)
    }
    Write-Report "made: $($c[0]) was ended" (-not $alive) 'it is still there, or it never wrote its process id'
  }
  Write-Report 'made: the maker that outlasted the time limit never woke' (-not (Test-Path -LiteralPath (Join-Path $plants 'woke.marker'))) 'its marker is there'

  # A made plant that is a committed patch too: both MUST make the same file (#0672). The real tree, below, has pairs
  # of a file whose lines end with CRLF too.
  $twin = "$m tw1: the committed patch of that name"
  $eight = "  tw1 = @{ File = 'b.rs'; Old = 'fn eight() {}'; New = 'fn eight() {} ' }"
  foreach ($c in @(
      @('the same edit is no difference', $eight, $p3Text, 0, $null),
      @('one byte that differs is stale', $eight.Replace("{} ' }", "{}  ' }"), $p3Text, 1, "$twin makes another text$"),
      @('a patch of another file is stale', $eight, $p3Text.Replace('b.rs', 'o.rs'), 1, "$twin changes another file$"),
      @('a patch that gives its file another name is stale', $eight, $p3Text.Replace('+++ b/b.rs', '+++ b/c.rs').Replace(' b/b.rs', ' b/c.rs'), 1, "$twin changes another file$"))) {
    $to = New-MakerCopy "twin-$($c[0] -replace ' ', '-')" (Get-FxMakerText $c[1] "'tw1'")
    [IO.File]::WriteAllText((Join-Path $to 'conformance/fx/plants/patches/tw1.patch'), $c[2], $utf8)
    if ($c[2].Contains('o.rs')) { Copy-Item -LiteralPath (Join-Path $to 'b.rs') -Destination (Join-Path $to 'o.rs') -Force -ErrorAction Stop }
    $run = Invoke-Check $to
    $ends = '^Plants: 3 patches checked, 3 apply, 0 stale; 1 made by 1 scripts checked, {0} apply, {1} stale\.$' -f (1 - $c[3]), $c[3]
    Test-Outcome "made and committed: $($c[0])" $run $c[3] @(@($ends) + @(if ($c[4]) { "^STALE $($c[4])" })) @{ '^STALE ' = $c[3]; '^FOUND ' = 1 - $c[3] }
  }
  $elsewhere = New-MakerCopy 'twin-elsewhere' (Get-FxMakerText $eight.Replace("{} ' }", "{}  ' }") "'tw1'")
  [void](New-Item -ItemType Directory -Path (Join-Path $elsewhere 'conformance/gx/plants/patches') -Force -ErrorAction Stop)
  [IO.File]::WriteAllText((Join-Path $elsewhere 'conformance/gx/plants/patches/tw1.patch'), $p3Text, $utf8)
  $run = Invoke-Check $elsewhere
  Test-Outcome 'made and committed: a patch of that name in another lane is another plant' $run 0 @("^FOUND $m tw1$") @{ '^STALE ' = 0 }

  $none = New-Copy $ex 'made-none'
  Remove-Item -LiteralPath (Join-Path $none $maker) -Force -ErrorAction Stop
  $run = Invoke-Check $none
  Test-Outcome 'made, exit 2: no maker at all' $run 2 @('^FAIL No plant maker script was found') @{ '^Plants: ' = 0 }

  # The order: a second maker prints its ids out of order, one with a capital, which ordinal sorts first.
  $run = Invoke-Check (New-SecondCopy 'made-order' "$head'FOUND zz f $digest'`n'FOUND aa f $digest'`n'FOUND Bb f $digest'`n'Checked: 3 plants, 3 found, 0 stale.'`n")
  $wantLines = @("APPLIES $p1", "APPLIES $p2", "FOUND $more Bb", "FOUND $more aa", "FOUND $more zz", "FOUND $maker fm1", "FOUND $maker fm2", "FOUND $maker fm3",
    'Plants: 2 patches checked, 2 apply, 0 stale; 6 made by 2 scripts checked, 6 apply, 0 stale.')
  Write-Report 'made: the lines are sorted by maker and then by id, by ordinal' ($run.Code -eq 0 -and ($run.Lines -join "`n") -ceq ($wantLines -join "`n")) "exit $($run.Code), or another order"

  # --- The real tree and its makers ----------------------------------------------------------------------------
  # The real tree this test sits in: every committed plant applies and every made plant finds its text. The
  # counts are the test's own.
  $realPatches = @(Get-ChildItem -LiteralPath (Join-Path $root 'conformance') -Directory -Force | ForEach-Object {
      $d = Join-Path $_.FullName 'plants/patches'
      if (Test-Path -LiteralPath $d) { Get-ChildItem -LiteralPath $d -File -Filter '*.patch' -Force }
    }).Count
  $scriptPlants = Import-PowerShellDataFile -LiteralPath (Join-Path $root 'conformance/operator/plants/script-plants.psd1')
  $realMakers = @(
    'conformance/lease-cli/plants/make-plants.ps1', 'conformance/lease-cli/plants/make-ready-plants.ps1',
    'conformance/lease-cli/plants/make-stop-plants.ps1', 'conformance/new-host/plants/make-plants.ps1',
    'conformance/operator/plants/make-plants.ps1')
  $realDefs = @{}
  $realMade = 0
  foreach ($rel in $realMakers) {
    $defs = @(Get-MakerDefs (Join-Path $root $rel))
    if ($rel -ceq 'conformance/operator/plants/make-plants.ps1') {
      $defs += @($scriptPlants.Keys | ForEach-Object { [pscustomobject]@{ Id = [string]$_; Old = [string]$scriptPlants[$_].Old } })
    }
    $realDefs[$rel] = $defs
    $realMade += $defs.Count
  }
  if ($realPatches -lt 1 -or @($realMakers | Where-Object { $realDefs[$_].Count -lt 1 }).Count -gt 0) {
    Write-Report 'the real tree: every committed plant applies' $false 'the test found no plant to expect'
  } else {
    $run = Invoke-Check $root
    Test-Outcome "the real tree: $realPatches patches apply and $realMade made plants find their text" $run 0 @("^Plants: $realPatches patches checked, $realPatches apply, 0 stale; $realMade made by 5 scripts checked, $realMade apply, 0 stale\.$") @{ '^STALE ' = 0; '^APPLIES ' = $realPatches; '^FOUND ' = $realMade }
  }

  # Each real maker, on a copy of the tree in which one plant's text is changed. The operator's is done twice,
  # the second time for a plant of script-plants.psd1.
  $realCopy = Join-Path $workFull 'real-copy'
  [void](New-Item -ItemType Directory -Path $realCopy -ErrorAction Stop)
  foreach ($d in @('box', 'conformance', 'crates', 'infra', 'scripts')) {
    Copy-Item -LiteralPath (Join-Path $root $d) -Destination (Join-Path $realCopy $d) -Recurse -Force -ErrorAction Stop
  }
  foreach ($rel in $realMakers) {
    $defs = $realDefs[$rel]
    $count = $defs.Count
    $name = $rel -replace '^conformance/', ''
    $run = Invoke-Maker (Join-Path $root $rel) $noGit
    Test-Outcome "real $name -Check: all $count definitions, with no git or tar" $run 0 @("^Checked: $count plants, $count found, 0 stale\.$") @{ '^FOUND ' = $count; '^STALE ' = 0 }
    $files = @{}
    foreach ($l in $run.Lines) { if ($l -cmatch '^FOUND (\S+) (\S+) [0-9A-F]{64}$') { $files[$Matches[1]] = $Matches[2] } }
    $picked = @($defs | Where-Object { $_.Old })[0]
    $narrowed = Invoke-Maker (Join-Path $root $rel) $noGit @('-Plants', $picked.Id)
    Write-Report "real ${name}: -Check takes no -Plants" (@($narrowed.Lines | Where-Object { $_ -match '^Checked: ' }).Count -eq 0 -and $narrowed.Code -ne 0) "exit $($narrowed.Code)"
    $targets = @($picked)
    if ($rel -ceq 'conformance/operator/plants/make-plants.ps1') { $targets += @($defs | Where-Object { $scriptPlants.ContainsKey($_.Id) } | Sort-Object Id)[0] }
    foreach ($t in $targets) {
      $file = $files[$t.Id]
      $path = Join-Path $realCopy $file
      $bytes = [IO.File]::ReadAllBytes($path)
      $text = [IO.File]::ReadAllText($path, $utf8).Replace("`r`n", "`n")
      [IO.File]::WriteAllText($path, $text.Replace($t.Old.Replace("`r`n", "`n"), "changed by the test`n"), $utf8)
      $before = Get-TreeState $realCopy
      $run = Invoke-Maker (Join-Path $realCopy $rel) $noGit
      $after = Get-TreeState $realCopy
      Test-Outcome "real ${name}: $($t.Id) is stale once its text is changed" $run 1 @("^STALE $($t.Id) $([regex]::Escape($file)): the text to plant was found 0 times, not once$", "^Checked: $count plants, \d+ found, [1-9]\d* stale\.$")
      Write-Report "real ${name}: -Check wrote nothing ($($t.Id))" (($before -join "`n") -ceq ($after -join "`n")) 'a file was changed, made or removed'
      [IO.File]::WriteAllBytes($path, $bytes)
    }
  }
} catch {
  # No message, path or line of the exception is printed: its text can hold a home path.
  if ($phase -eq 'setup') { Write-Report 'setup' $false 'the fixtures could not be built.' }
  else { Write-Report 'run' $false 'a case could not be run.' }
} finally {
  try {
    if ($controlCopy -and (Test-Path -LiteralPath $controlCopy)) { Remove-Item -LiteralPath $controlCopy -Recurse -Force -ErrorAction Stop }
    if ($seamOk -and (Test-Path -LiteralPath $seamOk)) { Remove-Item -LiteralPath $seamOk -Recurse -Force -ErrorAction Stop }
    if (Test-Path -LiteralPath $workFull) { Remove-Item -LiteralPath $workFull -Recurse -Force -ErrorAction Stop }
    if (-not $parentExisted -and (Test-Path -LiteralPath $parentFull) -and @(Get-ChildItem -LiteralPath $parentFull -Force).Count -eq 0) {
      [IO.Directory]::Delete($parentFull)
    }
  } catch {
    Write-Report 'cleanup' $false 'the work folder could not be removed.'
  }
}

Write-Output "$($script:passed) passed, $($script:failed) failed."
if ($script:failed -eq 0) { exit 0 } else { exit 1 }
