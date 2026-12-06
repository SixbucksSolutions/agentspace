#Requires -Version 7.0
# Test of scripts/scan-identifiers.ps1's computer name and user name patterns (E1.3-T02-S05, #0374; D141 A8,
# #0365). Process tool, not product (D28). PowerShell 7 is enough.
# RFC 2119 keywords; the capitals are load-bearing.
#
# Run: pwsh -NoProfile -File scripts/test-scan-identifiers.ps1 [-Script <path>]
#   -Script   The scan under test, `scan-identifiers.ps1` beside this script by default.
#
# What it does:
#   1. Makes a throwaway git repository under target/scan-test/ of the checkout it runs from, with one base
#      commit and three branches, each one commit on the base that adds one line to a file, and removes the
#      folder at the end. Its commits set user.name and user.email locally to a fixed test identity.
#   2. Runs the scan under test once per branch, as a child `pwsh -NoProfile -File <script> -Head <branch>
#      -Base <base>` with the repository as its working folder, and reads the child's output.
#   3. Prints one line for each case, `PASS <case>` or `FAIL <case>: <why>`, then a count line, and exits 0
#      when every case passed and 1 otherwise.
#
# The cases:
#   host-name   The added line holds the host name, picked as the scan picks it ($env:COMPUTERNAME when set,
#               else [Environment]::MachineName). The scan MUST print `diff: computer name, 1 distinct`.
#   user-name   The added line holds the user name, picked as the scan picks it ($env:USERNAME when set, else
#               [Environment]::UserName). The scan MUST print `diff: user name, 1 distinct`.
#   clean       The added line holds neither name nor any other identifier. The scan MUST print
#               `Scan done: 0 distinct hits to look at.` and no `computer name` or `user name` line.
# Each case also needs the child to exit 0. A case asserts its own pattern's line, not that it is the only hit,
# since a host name MAY match another pattern, such as an `ip-` host name's.
#
# A case name that ends in `(plant <id>-<name>)` is a case that MUST fail on that plant (scripts/plant-verdict.ps1
# reads the tag). The plant is kept out of the tree: pl01-no-fallback removes the .NET fallback for both names,
# so the scan on Linux, where the variables are empty, exits 2. A case with no tag proves no plant.
#
# Rules this test keeps:
#   - It MUST NOT print the host name, the user name or a line of a child's output other than a scan summary
#     line it matched by an anchored pattern (`^(diff|commits|pr body): ` and `^Scan done: `), and those carry
#     no value by the scan's design. A FAIL line says what was expected, never a value.
#   - It reads the two names at run time and MUST NOT write them into a file of the tree. They appear only in
#     the throwaway repository, which is removed.
#   - It MUST NOT write outside target/scan-test/ of this checkout, and MUST NOT use a temp folder.
#   - A commit message it makes MUST NOT hold either name, so each hit comes from the diff.
param([string]$Script = (Join-Path $PSScriptRoot 'scan-identifiers.ps1'))
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$workRoot = [IO.Path]::GetFullPath((Join-Path $root 'target/scan-test'))
$repo = Join-Path $workRoot 'repo'
$scriptPath = [IO.Path]::GetFullPath($Script)
$pwshPath = [Environment]::ProcessPath
$utf8 = [Text.UTF8Encoding]::new($false)

$script:passed = 0
$script:failed = 0

function Write-Report([string]$Name, [bool]$Ok, [string]$Why) {
  if ($Ok) { $script:passed++; Write-Output "PASS $Name" }
  else { $script:failed++; Write-Output "FAIL ${Name}: $Why" }
}

# Runs git in the throwaway repository, with its output discarded, and stops the test when git fails.
function Invoke-Git {
  & git -C $repo @args *> $null
  if ($LASTEXITCODE -ne 0) { throw 'A git command in the throwaway repository failed.' }
}

# Names as the scan under test picks them.
$hostName = if ($env:COMPUTERNAME) { $env:COMPUTERNAME } else { [Environment]::MachineName }
$userName = if ($env:USERNAME) { $env:USERNAME } else { [Environment]::UserName }
if ([string]::IsNullOrWhiteSpace($hostName) -or [string]::IsNullOrWhiteSpace($userName)) {
  Write-Output 'FAIL setup: the host name or the user name is empty on this machine, so the test cannot plant it.'
  exit 1
}

$cases = @(
  @{ Case = 'host-name gives-a-computer-name-hit (plant pl01-no-fallback)'; Branch = 'host-name'; Line = "note: seen on $hostName today"
     Want = '^diff: computer name, 1 distinct$'; Absent = $null; Why = 'the scan did not print `diff: computer name, 1 distinct`' },
  @{ Case = 'user-name gives-a-user-name-hit (plant pl01-no-fallback)'; Branch = 'user-name'; Line = "note: owned by $userName today"
     Want = '^diff: user name, 1 distinct$'; Absent = $null; Why = 'the scan did not print `diff: user name, 1 distinct`' },
  @{ Case = 'clean gives-no-name-hit (plant pl01-no-fallback)'; Branch = 'clean'; Line = 'note: nothing of interest here'
     Want = '^Scan done: 0 distinct hits to look at\.$'; Absent = '^(diff|commits|pr body): (computer|user) name, '
     Why = 'the scan did not print `Scan done: 0 distinct hits to look at.` or printed a name hit' }
)

try {
  if (Test-Path -LiteralPath $workRoot) { Remove-Item -LiteralPath $workRoot -Recurse -Force }
  [void](New-Item -ItemType Directory -Path $repo -Force)
  Invoke-Git init -q -b base
  Invoke-Git config user.name 'Scan Test'
  Invoke-Git config user.email 'scan-test@example.invalid'
  Invoke-Git config commit.gpgsign false
  $file = Join-Path $repo 'notes.txt'
  [IO.File]::WriteAllText($file, "base line`n", $utf8)
  Invoke-Git add notes.txt
  Invoke-Git commit -q -m 'Base commit'
  foreach ($c in $cases) {
    Invoke-Git checkout -q -b $c.Branch base
    [IO.File]::AppendAllText($file, $c.Line + "`n", $utf8)
    Invoke-Git commit -q -am 'Add one line'
    Invoke-Git checkout -q base
  }

  foreach ($c in $cases) {
    Push-Location -LiteralPath $repo
    try {
      $lines = @(& $pwshPath -NoProfile -File $scriptPath -Head $c.Branch -Base base 2>&1 | ForEach-Object { "$_" })
      $code = $LASTEXITCODE
    } finally { Pop-Location }
    $summary = @($lines | Where-Object { $_ -match '^(diff|commits|pr body): ' -or $_ -match '^Scan done: ' })
    $hasWant = @($summary | Where-Object { $_ -match $c.Want }).Count -ge 1
    $hasAbsent = $c.Absent -and (@($summary | Where-Object { $_ -match $c.Absent }).Count -ge 1)
    if ($code -ne 0) { Write-Report $c.Case $false "the scan exited with a code other than 0 ($code)" }
    elseif (-not $hasWant -or $hasAbsent) { Write-Report $c.Case $false $c.Why }
    else { Write-Report $c.Case $true '' }
  }
} finally {
  if (Test-Path -LiteralPath $workRoot) { Remove-Item -LiteralPath $workRoot -Recurse -Force }
}

Write-Output "$($script:passed) passed, $($script:failed) failed."
if ($script:failed -eq 0) { exit 0 } else { exit 1 }
