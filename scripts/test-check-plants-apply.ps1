#Requires -Version 7.2
# Test of scripts/check-plants-apply.ps1 (E1.07-T02-S01, #0459; carries #0449). Process tool, not product (D28).
# RFC 2119 keywords; the capitals are load-bearing.
#
# Run: pwsh -NoProfile -File scripts/test-check-plants-apply.ps1 [-Script <path>] [-Work <folder>]
#   -Script   The check under test, `check-plants-apply.ps1` beside this script by default.
#   -Work     A folder that MUST NOT exist yet: the test makes it, builds its fixtures in it, and removes it at
#             the end, and also its parent when the test made that too and it is then empty. `target/plants-apply-test`
#             of the checkout by default. A folder that exists is never touched: the test prints one `FAIL setup`
#             line and exits 1.
#
# What it does: builds a small git repository in the work folder, with the repository's own `.gitattributes`
# rules (`* text=auto eol=lf`, `*.ps1 text eol=crlf`), a .ps1 file, a .rs file and, under
# `conformance/fx/plants/patches/`, one plant on each, made with `git diff` from a real edit and committed. It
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
#   checkout, extraction          Each: exit 0, exactly two APPLIES lines, no STALE, and `Plants: 2 checked, 2 apply, 0 stale.`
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
#   the real tree                 The check at the tree this test sits in (`Split-Path -Parent $PSScriptRoot`): exit
#                                 0, every plant the test counts itself under `conformance/*/plants/patches` applies, so
#                                 the test fails when a committed plant goes stale.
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
  Test-Outcome 'checkout: both plants apply' $run 0 @('^Plants: 2 checked, 2 apply, 0 stale\.$', "^APPLIES $([regex]::Escape($p1))$", "^APPLIES $([regex]::Escape($p2))$") $twoApply
  $run = Invoke-Check $ex
  Test-Outcome 'extraction: both plants apply, the same answer' $run 0 @('^Plants: 2 checked, 2 apply, 0 stale\.$', "^APPLIES $([regex]::Escape($p1))$", "^APPLIES $([regex]::Escape($p2))$") $twoApply

  $oneStale = @{ '^APPLIES ' = 1; '^STALE ' = 1 }
  $run = Invoke-Check $coStale
  Test-Outcome 'stale .ps1 in the checkout' $run 1 @("^STALE $([regex]::Escape($p1)): ", "^APPLIES $([regex]::Escape($p2))$", '^Plants: 2 checked, 1 apply, 1 stale\.$') $oneStale
  $run = Invoke-Check $exStale
  Test-Outcome 'stale .ps1 in the extraction' $run 1 @("^STALE $([regex]::Escape($p1)): ", "^APPLIES $([regex]::Escape($p2))$", '^Plants: 2 checked, 1 apply, 1 stale\.$') $oneStale
  $run = Invoke-Check $exStaleRs
  Test-Outcome 'stale .rs in the extraction: no whitespace leniency' $run 1 @("^STALE $([regex]::Escape($p2)): ", "^APPLIES $([regex]::Escape($p1))$", '^Plants: 2 checked, 1 apply, 1 stale\.$') $oneStale
  $run = Invoke-Check $exGone
  Test-Outcome 'a missing target is stale' $run 1 @("^STALE $([regex]::Escape($p1)): ", "^APPLIES $([regex]::Escape($p2))$") $oneStale

  # Widened whitespace inside a context line: `git apply --ignore-whitespace` accepts it, so a check that ignores
  # whitespace passes these, and they fail. Each case names the plant that is stale.
  $run = Invoke-Check $coWide
  Test-Outcome 'widened whitespace, .ps1 in the checkout' $run 1 @("^STALE $([regex]::Escape($p1)): ", "^APPLIES $([regex]::Escape($p2))$", '^Plants: 2 checked, 1 apply, 1 stale\.$') $oneStale
  $run = Invoke-Check $coWideRs
  Test-Outcome 'widened whitespace, .rs in the checkout' $run 1 @("^STALE $([regex]::Escape($p2)): ", "^APPLIES $([regex]::Escape($p1))$", '^Plants: 2 checked, 1 apply, 1 stale\.$') $oneStale
  $run = Invoke-Check $exWide
  Test-Outcome 'widened whitespace, .ps1 in the extraction' $run 1 @("^STALE $([regex]::Escape($p1)): ", "^APPLIES $([regex]::Escape($p2))$", '^Plants: 2 checked, 1 apply, 1 stale\.$') $oneStale
  $run = Invoke-Check $exWideRs
  Test-Outcome 'widened whitespace, .rs in the extraction' $run 1 @("^STALE $([regex]::Escape($p2)): ", "^APPLIES $([regex]::Escape($p1))$", '^Plants: 2 checked, 1 apply, 1 stale\.$') $oneStale

  # The user's git settings: set for the one child call alone, restored by Invoke-Check, never printed.
  $run = Invoke-Check $exStaleRs @{ GIT_CONFIG_PARAMETERS = "'apply.whitespace'='fix'" }
  Test-Outcome 'git settings: apply.whitespace=fix in GIT_CONFIG_PARAMETERS does not make a stale plant apply' $run 1 @("^STALE $([regex]::Escape($p2)): ") $oneStale
  $run = Invoke-Check $exStaleRs @{ GIT_CONFIG_GLOBAL = $fixConfig }
  Test-Outcome 'git settings: apply.whitespace=fix in GIT_CONFIG_GLOBAL does not make a stale plant apply' $run 1 @("^STALE $([regex]::Escape($p2)): ") $oneStale
  $run = Invoke-Check $exWsAdd @{ GIT_CONFIG_PARAMETERS = "'apply.whitespace'='error'" }
  Test-Outcome 'git settings: apply.whitespace=error does not make a plant that adds a trailing space stale' $run 0 @('^Plants: 3 checked, 3 apply, 0 stale\.$') @{ '^APPLIES ' = 3; '^STALE ' = 0 }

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
    Test-Outcome 'the seam outside a repository: both plants apply' $run 0 @('^Plants: 2 checked, 2 apply, 0 stale\.$') $twoApply
    $left = @(Get-ChildItem -LiteralPath $seamOk -Force)
    Write-Report 'no leftovers: the seam folder is empty after a normal run' ($left.Count -eq 0) "$($left.Count) items were left"
  }

  # The real tree this test sits in: every committed plant applies. The count is the test's own.
  $realPatches = @(Get-ChildItem -LiteralPath (Join-Path $root 'conformance') -Directory -Force | ForEach-Object {
      $d = Join-Path $_.FullName 'plants/patches'
      if (Test-Path -LiteralPath $d) { Get-ChildItem -LiteralPath $d -File -Filter '*.patch' -Force }
    }).Count
  if ($realPatches -lt 1) {
    Write-Report 'the real tree: every committed plant applies' $false 'the test found no plant patch to expect'
  } else {
    $run = Invoke-Check $root
    Test-Outcome "the real tree: every committed plant applies ($realPatches)" $run 0 @("^Plants: $realPatches checked, $realPatches apply, 0 stale\.$") @{ '^STALE ' = 0; '^APPLIES ' = $realPatches }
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
