#Requires -Version 7
# RFC 2119 keywords; the capitals are load-bearing.
#
# The plant apply check of E1.07-T02-S01 (#0459; carries #0449): every committed plant patch applies at a
# tree, and the answer is the same in a git checkout and in a `git archive` extraction. Process tool, not
# product (D28).
#
#   pwsh -NoProfile -File scripts/check-plants-apply.ps1 [-Root <tree>]
#
#   -Root   The tree to check: a checkout or an extraction with no .git. The parent of this script's
#           folder by default. Every `<Root>/conformance/*/plants/patches/*.patch` is checked.
#
# Why it exists: the repository stores every file with LF, and `.gitattributes` checks `*.ps1` out as CRLF
# (`*.ps1 text eol=crlf`), and `git archive` writes a .ps1 file as CRLF as well. In a checkout, `git apply
# --check` renormalizes and a patch on a .ps1 file passes. In an extraction, with no .git, plain `git apply
# --check` refuses it at the first context line (found in E1.07-T02-S01: 11 plants, S1 to S9, S2b and x1,
# read as "no longer applies" in card #0449, and none was stale). A check that gives two answers for one
# commit is no check, so this one discounts the line-ending conversion and nothing else.
#
# What it does, for each patch, in a fresh temporary folder:
#   1. Reads the patch's target paths from its `diff --git a/X b/Y` lines and its `--- a/X` lines (a
#      `/dev/null` is a new file, and nothing is copied for it).
#   2. Copies each target that exists under Root into the folder at the same relative path, with every CRLF
#      made LF and the bytes otherwise exact.
#   3. Runs `git apply --check <patch>` with that folder as the working folder, with core.autocrlf and
#      apply.ignorewhitespace set off for the one command, so no user setting loosens it. It MUST NOT use
#      `--ignore-whitespace`: only the line-ending conversion is discounted, so a context line that differs
#      by a trailing space is still stale.
# A patch that adds a new file always applies to the empty folder, so a plant that only adds a file is not
# checked against a file already there.
#
# The temporary folder is made under the system's temp folder with a random name and removed at the end
# (in a finally). It MUST be outside every git repository: inside one, `git apply` can apply relative to that
# repository's root and check nothing (docs/architect.md, "git apply inside a worktree's repository can apply
# nothing silently"), so the check confirms `git rev-parse --is-inside-work-tree` fails there first.
#
# Output, to stdout, no absolute path (a path is relative to Root, and one that git's text holds becomes
# `<root>`, `<tmp>` or `<home>`):
#   APPLIES <patch path>             One line for each patch that applies.
#   STALE <patch path>: <git's first error line>
#                                    One line for each patch that does not.
#   Plants: <n> checked, <a> apply, <s> stale.
#   FAIL <what could not be done>    The line for an exit 2.
#
# Exit codes:
#   0  Every patch applies.
#   1  One or more does not: each has a STALE line.
#   2  It could not run: Root is missing or is not a folder, git was not found, no patch was found (an empty
#      set MUST NOT read as a pass), the temporary folder is inside a repository, or any other failure.
#
# Test seam, for scripts/test-check-plants-apply.ps1 only: CHECK_PLANTS_APPLY_TEMP_PARENT names the folder
# the temporary folder is made under, instead of the system's temp folder. A person MUST NOT set it.
param(
  [string]$Root = (Split-Path -Parent $PSScriptRoot)
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false

$latin1 = [Text.Encoding]::Latin1
$code = 2
$tmp = $null
$rootFull = $null
$lines = [System.Collections.Generic.List[string]]::new()

# Hides every absolute path the text holds: the temporary folder first, then Root, then the home folder.
function Hide-Path([string]$Text) {
  $pairs = @()
  if ($tmp) { $pairs += , @($tmp, '<tmp>') }
  if ($rootFull) { $pairs += , @($rootFull, '<root>') }
  if ($HOME) { $pairs += , @($HOME, '<home>') }
  foreach ($p in $pairs) {
    foreach ($form in @($p[0], $p[0].Replace('\', '/'))) {
      $trimmed = $form.TrimEnd('/', '\')
      if ($trimmed.Length -ge 2) {
        $Text = [regex]::Replace($Text, [regex]::Escape($trimmed), $p[1], [Text.RegularExpressions.RegexOptions]::IgnoreCase)
      }
    }
  }
  return $Text
}

try {
  if (-not (Test-Path -LiteralPath $Root -PathType Container)) {
    $lines.Add('FAIL Root is not a folder.')
    throw [InvalidOperationException]::new('handled')
  }
  $rootFull = [IO.Path]::GetFullPath($Root)

  if (-not (Get-Command git -CommandType Application -ErrorAction SilentlyContinue)) {
    $lines.Add('FAIL git was not found.')
    throw [InvalidOperationException]::new('handled')
  }

  $patches = @()
  $conf = Join-Path $rootFull 'conformance'
  if (Test-Path -LiteralPath $conf -PathType Container) {
    foreach ($dir in Get-ChildItem -LiteralPath $conf -Directory) {
      $pdir = Join-Path $dir.FullName 'plants/patches'
      if (Test-Path -LiteralPath $pdir -PathType Container) {
        $patches += @(Get-ChildItem -LiteralPath $pdir -File -Filter '*.patch')
      }
    }
  }
  $rels = @($patches | ForEach-Object { [IO.Path]::GetRelativePath($rootFull, $_.FullName).Replace('\', '/') } | Sort-Object { $_ } -CaseSensitive)
  if ($rels.Count -eq 0) {
    $lines.Add('FAIL No plant patch was found under conformance/*/plants/patches in Root.')
    throw [InvalidOperationException]::new('handled')
  }

  # The temporary folder: outside every repository, or the check stops.
  $parent = $env:CHECK_PLANTS_APPLY_TEMP_PARENT
  if ([string]::IsNullOrEmpty($parent)) { $parent = [IO.Path]::GetTempPath() }
  $tmp = Join-Path ([IO.Path]::GetFullPath($parent)) ('check-plants-apply-' + [IO.Path]::GetRandomFileName().Replace('.', ''))
  [void](New-Item -ItemType Directory -Path $tmp -ErrorAction Stop)
  $null = & git -C $tmp rev-parse --is-inside-work-tree 2>&1
  if ($LASTEXITCODE -eq 0) {
    $lines.Add('FAIL The temporary folder is inside a git repository, and a check there could apply nothing.')
    throw [InvalidOperationException]::new('handled')
  }

  $applies = 0
  $stale = 0
  $n = 0
  foreach ($rel in $rels) {
    $n++
    $patchFull = Join-Path $rootFull $rel
    $work = Join-Path $tmp ('p{0:d3}' -f $n)
    [void](New-Item -ItemType Directory -Path $work -ErrorAction Stop)

    # The paths the patch edits: every `a/` side, from both header forms.
    $targets = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($l in [IO.File]::ReadAllLines($patchFull)) {
      if ($l -match '^diff --git a/(\S+) b/\S+$') { [void]$targets.Add($Matches[1]) }
      elseif ($l -match '^--- a/(.+?)\s*$') { [void]$targets.Add($Matches[1]) }
    }
    foreach ($t in $targets) {
      if ([IO.Path]::IsPathRooted($t) -or ($t -split '/') -contains '..') {
        $lines.Add('FAIL A patch names a target outside the tree.')
        throw [InvalidOperationException]::new('handled')
      }
      $src = Join-Path $rootFull $t
      if (-not (Test-Path -LiteralPath $src -PathType Leaf)) { continue }
      $dst = Join-Path $work $t
      [void](New-Item -ItemType Directory -Path (Split-Path -Parent $dst) -Force -ErrorAction Stop)
      # Latin1 maps every byte to one character and back, so the file is byte-exact but for CRLF.
      $text = $latin1.GetString([IO.File]::ReadAllBytes($src)).Replace("`r`n", "`n")
      [IO.File]::WriteAllBytes($dst, $latin1.GetBytes($text))
    }

    $out = & git -c core.autocrlf=false -c apply.ignorewhitespace=no -C $work apply --check $patchFull 2>&1
    $exit = $LASTEXITCODE
    if ($exit -eq 0) {
      $applies++
      $lines.Add("APPLIES $rel")
    } else {
      $stale++
      $msgLines = @($out | ForEach-Object { "$_" } | Where-Object { $_.Trim().Length -gt 0 })
      $first = if ($msgLines.Count -gt 0) { $msgLines[0] } else { "git apply exited $exit with no message." }
      $lines.Add("STALE ${rel}: $(Hide-Path $first)")
    }
  }
  $lines.Add("Plants: $($rels.Count) checked, $applies apply, $stale stale.")
  $code = if ($stale -eq 0) { 0 } else { 1 }
} catch {
  if ($_.Exception.Message -ne 'handled') {
    # No message is printed: its text can hold a path.
    $lines.Add('FAIL The check could not be run.')
  }
  $code = 2
} finally {
  if ($tmp -and (Test-Path -LiteralPath $tmp)) {
    try { Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction Stop } catch { $lines.Add('FAIL The temporary folder could not be removed.'); $code = 2 }
  }
}
foreach ($l in $lines) { Write-Output $l }
exit $code
