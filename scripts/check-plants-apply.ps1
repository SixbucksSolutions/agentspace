#Requires -Version 7.2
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
#      `/dev/null` is a new file, and nothing is copied for it). A path git writes C-quoted (`diff --git
#      "a/q/t\"ab.txt" "b/..."`, for a name with a quote, a backslash, a tab or a non-ASCII byte) is NOT parsed,
#      no committed patch has one: a patch that edits such a file finds no file there and is reported STALE,
#      which fails safe, and a patch that creates one is checked against an empty folder.
#   2. Copies each target that exists under Root into the folder at the same relative path, with every CRLF
#      made LF and the bytes otherwise exact.
#   3. Runs `git apply --check --whitespace=nowarn <patch>` with that folder as the working folder. It MUST NOT
#      use `--ignore-whitespace`: only the line-ending conversion is discounted, so a context line that differs
#      by a trailing space, or by a widened run of spaces, is still stale.
# A patch that adds a file applies to the empty folder when the file is not under Root. When it IS there, the
# patch's `diff --git a/X b/X` line makes step 2 copy it, git refuses the patch (the file already exists), and
# the patch is reported STALE.
#
# The environment: no user or system git setting may change the answer (`apply.whitespace=fix` makes a stale
# patch apply, and `apply.whitespace=error` makes a good patch that adds trailing whitespace stale). At its
# top the script removes from its own process environment GIT_DIR, GIT_WORK_TREE, GIT_INDEX_FILE,
# GIT_OBJECT_DIRECTORY, GIT_ALTERNATE_OBJECT_DIRECTORIES, GIT_COMMON_DIR, GIT_NAMESPACE, GIT_CONFIG_PARAMETERS
# and GIT_CONFIG_COUNT, sets GIT_CONFIG_NOSYSTEM=1, and points GIT_CONFIG_GLOBAL at the null device, so every
# git call it makes reads no configuration. It is a child process, so the caller's environment is not changed.
#
# The temporary folder is made under the system's temp folder with a random name and removed at the end
# (in a finally). It MUST be outside every git repository: inside one, `git apply` can apply relative to that
# repository's root and check nothing (docs/architect.md, "git apply inside a worktree's repository can apply
# nothing silently"), so the check confirms `git rev-parse --is-inside-work-tree` fails there first.
#
# Output, to stdout, no absolute path (a path is relative to Root, and one that git's text holds becomes
# `<root>`, `<tmp>` or `<home>`):
#   APPLIES <patch path>             One line for each patch that applies.
#   STALE <patch path>: <git's first line starting with `error:`, else its first line>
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

# No git setting of the caller's may change the answer (see "The environment" in the header).
foreach ($v in @('GIT_DIR', 'GIT_WORK_TREE', 'GIT_INDEX_FILE', 'GIT_OBJECT_DIRECTORY', 'GIT_ALTERNATE_OBJECT_DIRECTORIES',
    'GIT_COMMON_DIR', 'GIT_NAMESPACE', 'GIT_CONFIG_PARAMETERS', 'GIT_CONFIG_COUNT')) {
  Remove-Item -LiteralPath "Env:$v" -ErrorAction SilentlyContinue
}
[Environment]::SetEnvironmentVariable('GIT_CONFIG_NOSYSTEM', '1')
[Environment]::SetEnvironmentVariable('GIT_CONFIG_GLOBAL', $(if ($IsWindows) { 'NUL' } else { '/dev/null' }))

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
  if ([string]::IsNullOrWhiteSpace($Root)) {
    $lines.Add('FAIL Root is not a folder.')
    throw [InvalidOperationException]::new('handled')
  }
  $rootFull = [IO.Path]::GetFullPath($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Root))
  if (-not (Test-Path -LiteralPath $rootFull -PathType Container)) {
    $lines.Add('FAIL Root is not a folder.')
    throw [InvalidOperationException]::new('handled')
  }

  if (-not (Get-Command git -CommandType Application -ErrorAction SilentlyContinue)) {
    $lines.Add('FAIL git was not found.')
    throw [InvalidOperationException]::new('handled')
  }

  $patches = @()
  $conf = Join-Path $rootFull 'conformance'
  if (Test-Path -LiteralPath $conf -PathType Container) {
    foreach ($dir in Get-ChildItem -LiteralPath $conf -Directory -Force) {
      $pdir = Join-Path $dir.FullName 'plants/patches'
      if (Test-Path -LiteralPath $pdir -PathType Container) {
        $patches += @(Get-ChildItem -LiteralPath $pdir -File -Filter '*.patch' -Force)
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
  $tmp = Join-Path ([IO.Path]::GetFullPath($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($parent))) ('check-plants-apply-' + [IO.Path]::GetRandomFileName().Replace('.', ''))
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

    $out = & git -c core.autocrlf=false -c apply.ignorewhitespace=no -C $work apply --check --whitespace=nowarn $patchFull 2>&1
    $exit = $LASTEXITCODE
    if ($exit -eq 0) {
      $applies++
      $lines.Add("APPLIES $rel")
    } else {
      $stale++
      $msgLines = @($out | ForEach-Object { "$_" } | Where-Object { $_.Trim().Length -gt 0 })
      $errLines = @($msgLines | Where-Object { $_.StartsWith('error:', [StringComparison]::Ordinal) })
      $first = if ($errLines.Count -gt 0) { $errLines[0] } elseif ($msgLines.Count -gt 0) { $msgLines[0] } else { "git apply exited $exit with no message." }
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
