# The architect's and a runner's formatting gate over the Rust workspace (docs/architect.md, "A turn that
# builds", the plant lessons of v0.12-T02 and v1.0-T02; #0288). Process tool, not product (D28).
#
# RFC 2119 keywords; the capitals are load-bearing.
#
# Usage: pwsh -NoProfile -File scripts\fmt-check.ps1 [-Checkout <folder>] [-Cargo <program>]
#   -Checkout  The checkout whose workspace is checked; the current folder by default. It is named by
#              `--manifest-path` and never entered, so a folder too deep to be a process's current
#              folder is still checked, and shows its os error 206 if it has one.
#   -Cargo     The cargo program; `cargo` by default. A test stand-in MAY be named, and MUST answer
#              `metadata` as cargo does and print `fmt`'s errors to the stream cargo prints them to.
#
# It reads the workspace's members from `cargo metadata --no-deps --format-version 1` (workspace_members),
# never from a list written by hand, and runs `cargo fmt -p <member> --check` for each. It never runs
# `cargo fmt` without `--check`, and never `--all`: `cargo fmt --all --check` fails with os error 206 from a
# deep folder, formatting nothing, and a gate that reads only the exit code cannot tell that from a real
# fault (#0288).
#
# It reports each member as exactly one of:
#   clean                   Exit 0.
#   formatting difference   Exit 1 with rustfmt's `Diff in` lines; the files, relative to the workspace.
#   os error 206            The error text `os error 206` in the output, whatever the exit code: the
#                           command line was too long, so NOTHING WAS CHECKED for that member.
#   other error             Any other nonzero exit, with its first lines, paths masked.
#
# Exit codes:
#   0  Every member is clean.
#   1  Any member has a formatting difference, an os error 206 or another error. A 206 is a failure,
#      never a pass: a member that was not checked is not a clean one.
#   2  The member list could not be read, or holds no member.
#
# It prints no absolute path, the workspace's included: `cargo metadata` and rustfmt print them, and this
# script removes the workspace's root from every line it echoes.
param(
  [string]$Checkout = '.',
  [string]$Cargo = 'cargo'
)
$ErrorActionPreference = 'Stop'

function Get-RelativeText([string]$Text, [string]$Root) {
  $t = $Text -replace '\\\\\?\\', ''
  foreach ($r in @($Root, ($Root -replace '\\', '/'))) {
    if ($r) { $t = [regex]::Replace($t, [regex]::Escape($r) + '[\\/]?', '', 'IgnoreCase') }
  }
  # Any absolute path left is outside the workspace.
  $t = [regex]::Replace($t, '(?<![A-Za-z0-9])[A-Za-z]:[\\/][^\s:''"`]*', '<path>')
  return $t
}

function Invoke-FmtCheck {
  # The manifest is named, never entered: a process cannot start with a current folder past MAX_PATH, and
  # os error 206 is shown from a deep folder (#0288).
  $manifest = Join-Path $Checkout 'Cargo.toml'
  if (-not (Test-Path -LiteralPath $manifest -PathType Leaf)) {
    'No gate: The checkout has no Cargo.toml.'
    $script:Code = 2; return
  }
  $metaText = (& $Cargo metadata --no-deps --format-version 1 --manifest-path $manifest 2>$null) -join "`n"
  $metaCode = $LASTEXITCODE
  if ($metaCode -ne 0 -or -not $metaText) {
    "No gate: cargo metadata failed (exit $metaCode)."
    $script:Code = 2; return
  }
  try { $meta = $metaText | ConvertFrom-Json } catch { 'No gate: cargo metadata printed no JSON.'; $script:Code = 2; return }
  $root = [string]$meta.workspace_root
  $ids = @($meta.workspace_members)
  $names = @($meta.packages | Where-Object { $ids -contains $_.id } | ForEach-Object { $_.name } | Sort-Object -Unique -CaseSensitive)
  if ($names.Count -eq 0 -or $names.Count -ne $ids.Count) {
    "No gate: The workspace lists $($ids.Count) member ids and $($names.Count) names."
    $script:Code = 2; return
  }
  "Members read from cargo metadata: $($names.Count)"

  $bad = 0
  foreach ($name in $names) {
    try {
      $raw = @(& $Cargo fmt --manifest-path $manifest -p $name --check 2>&1 | ForEach-Object { "$_" })
      $code = $LASTEXITCODE
    }
    catch {
      $raw = @('The program could not be run.')
      $code = -1
    }
    if (($raw -join "`n") -cmatch 'os error 206') {
      $bad++
      "${name}: os error 206 (exit $code). Nothing was checked for this member: the command line was too long. Run from a shorter folder."
    }
    elseif ($code -eq 0) {
      "${name}: clean"
    }
    elseif ($code -eq 1 -and ($raw | Where-Object { $_ -cmatch '^Diff in ' })) {
      $bad++
      $hunks = @($raw | Where-Object { $_ -cmatch '^Diff in ' })
      $files = @($hunks | ForEach-Object { ($_ -creplace '^Diff in ', '' -creplace ':\d+:?\s*$', '') } |
          ForEach-Object { Get-RelativeText $_ $root } | Sort-Object -Unique)
      "${name}: formatting difference, $($hunks.Count) hunk(s) in $($files.Count) file(s)"
      foreach ($f in ($files | Select-Object -First 20)) { "  $f" }
    }
    else {
      $bad++
      "${name}: other error (exit $code)"
      foreach ($l in ($raw | Where-Object { $_.Trim() } | Select-Object -First 3)) { "  $(Get-RelativeText $l $root)" }
    }
  }
  if ($bad -gt 0) {
    "Failed: $bad of $($names.Count) member(s) are not clean."
    $script:Code = 1; return
  }
  "Clean: all $($names.Count) members."
  $script:Code = 0; return
}

# The code is set by the function, never inferred: a function that ends without setting it exits 2.
$script:Code = 2
try { Invoke-FmtCheck }
catch { 'No gate: The check stopped on an error.'; $script:Code = 2 }
exit $script:Code
