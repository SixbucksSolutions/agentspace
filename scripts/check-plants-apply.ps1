#Requires -Version 7.2
# RFC 2119 keywords; the capitals are load-bearing.
#
# The plant apply check of E1.07-T02-S01 (#0459; carries #0449): every committed plant patch applies at a
# tree, and, from E1.14-T01-S02 (#0523; D197 F2), every plant a script makes still finds its text. The answer
# is the same in a git checkout and in a `git archive` extraction. Process tool, not product (D28).
#
#   pwsh -NoProfile -File scripts/check-plants-apply.ps1 [-Root <tree>]
#
#   -Root   The tree to check: a checkout or an extraction with no .git. The parent of this script's
#           folder by default. Every `<Root>/conformance/*/plants/patches/*.patch` is checked, and every
#           `.ps1` file directly under a `<Root>/conformance/*/plants` folder is run with -Check.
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
# The plant makers: every `.ps1` file directly under `<Root>/conformance/*/plants` is a maker, one that makes
# plants from definitions it holds, but those this script's $makesNoPlant names. So a script added later that
# cannot answer -Check fails the check instead of being missed. Each is run as a child `pwsh -NoProfile
# -NonInteractive -File <maker> -Check`, its working folder the temporary folder, and lines it writes to
# stderr are dropped.
#   - **Before it is run, a script is read with PowerShell's parser, without running it, and MUST declare a
#     [switch] named Check in its param block.** A script that declares no such switch takes a -Check it is
#     given into $args in silence and does its real work, so one that does not declare it, or does not parse,
#     MUST NOT be started.
#   - A maker is believed only when its lines agree with its closing line and its exit code: nothing but
#     FOUND and STALE lines and then the closing line, counts that are a plain count of those lines, at least
#     one plant, and exit 0 with no stale plant or exit 1 with some (scripts/plant-maker-check.ps1 gives the
#     lines).
#   - **A made plant that is a committed patch too, `patches/<id>.patch` beside its maker, MUST make the same file by
#     both** (#0672): the maker gives the planted file's digest, and the patch is applied to a copy and the file it
#     leaves compared with that. Line ends and a byte order mark apart, one byte that differs is STALE, and so is a
#     patch that changes another file. The two patches' own text is not compared, since its line numbers and
#     digests change with every edit elsewhere in the file.
#   - A maker that has not ended within 120 seconds is ended, with its children. One that has ended and left a
#     program holding its output is not believed, and that program is not ended.
# Anything else, a maker that cannot be read, parsed or run included, is exit 2, with a FAIL line naming the
# maker by its path in the tree. A maker's -Check writes nothing in the tree it reads.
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
#   FOUND <maker path> <id>          One line for each made plant that still finds its text.
#   STALE <maker path> <id>: <why>   One line for each made plant that does not.
#   Plants: <n> patches checked, <a> apply, <s> stale; <m> made by <k> scripts checked, <f> apply, <t> stale.
#   FAIL <what could not be done>    The line for an exit 2.
# The patches' lines come first, sorted by path, then the makers', sorted by maker path and then by id, each
# by ordinal. The closing line is printed only when every patch and every maker was checked.
#
# Exit codes:
#   0  Every patch applies, and every made plant finds its text.
#   1  One or more patches or made plants are stale, or a made plant and its committed patch differ: each has a
#      STALE line.
#   2  It could not run: Root is missing or is not a folder, git was not found, no patch or no maker was found
#      (an empty set MUST NOT read as a pass), a maker could not be checked (above), the temporary folder is
#      inside a repository, or any other failure.
#
# Test seams, for scripts/test-check-plants-apply.ps1 only. A person MUST NOT set them.
#   CHECK_PLANTS_APPLY_TEMP_PARENT   Names the folder the temporary folder is made under, instead of the
#                                    system's temp folder.
#   CHECK_PLANTS_APPLY_MAKER_SECONDS A shorter time limit for a maker, in whole seconds from 1 to 120.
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
# The scripts directly under conformance/*/plants that make no plant, by their paths in the tree.
$makesNoPlant = @('conformance/new-host/plants/tag-results.ps1')
$makerSeconds = 120
if ("$env:CHECK_PLANTS_APPLY_MAKER_SECONDS" -match '^[1-9][0-9]{0,2}$') { $makerSeconds = [Math]::Min(120, [int]$env:CHECK_PLANTS_APPLY_MAKER_SECONDS) }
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

# Runs a maker with -Check and returns how it ended: TimedOut, Held (it ended, and its output was still held open
# 10 seconds later), or its exit code and the lines of its stdout.
function Invoke-Maker([string]$Path) {
  $start = [Diagnostics.ProcessStartInfo]::new([Environment]::ProcessPath)
  foreach ($a in @('-NoProfile', '-NonInteractive', '-File', $Path, '-Check')) { $start.ArgumentList.Add($a) }
  $start.UseShellExecute = $false
  $start.RedirectStandardInput = $true
  $start.RedirectStandardOutput = $true
  $start.RedirectStandardError = $true
  $start.WorkingDirectory = $tmp
  $child = [Diagnostics.Process]::Start($start)
  try {
    $child.StandardInput.Close()
    $stdout = $child.StandardOutput.ReadToEndAsync()
    $stderr = $child.StandardError.ReadToEndAsync()
    if (-not $child.WaitForExit($makerSeconds * 1000)) { return @{ TimedOut = $true } }
    # A program the maker started can hold its pipes open after it has ended.
    if (-not [Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]@($stdout, $stderr), 10000)) { return @{ TimedOut = $false; Held = $true } }
    return @{ TimedOut = $false; Code = $child.ExitCode; Lines = @($stdout.Result -split "`r?`n" | Where-Object { $_.Length -gt 0 }) }
  } finally {
    if (-not $child.HasExited) {
      $child.Kill($true)
      [void]$child.WaitForExit(10000)
    }
    $child.Dispose()
  }
}

# Checks one maker. Returns Why, the reason it could not be checked, or else Lines, its plants' lines for the
# output, sorted by id, with the counts Found and Stale.
# Says why a committed patch does not make the file that its maker makes, or gives $null when it does.
function Get-Difference([string]$Work, [string]$Patch, [string[]]$Targets, [string]$File, [string]$Digest) {
  if ($Targets.Count -ne 1 -or $Targets[0] -cne $File) { return 'the committed patch of that name changes another file' }
  $null = & git -c core.autocrlf=false -c apply.ignorewhitespace=no -C $Work apply --whitespace=nowarn $Patch 2>&1
  if ($LASTEXITCODE -ne 0) { return 'the committed patch of that name could not be applied' }
  $made = Join-Path $Work $File
  if (-not (Test-Path -LiteralPath $made -PathType Leaf)) { return 'the committed patch of that name changes another file' }
  $utf8 = [Text.UTF8Encoding]::new($false)
  $text = [IO.File]::ReadAllText($made, $utf8).Replace("`r`n", "`n")
  if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($utf8.GetBytes($text))) -ceq $Digest) { return $null }
  return 'the committed patch of that name makes another text'
}

function Test-Maker([string]$Rel) {
  $full = Join-Path $rootFull $Rel
  try {
    $tokens = $null
    $errors = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseFile($full, [ref]$tokens, [ref]$errors)
  } catch {
    return @{ Why = 'it could not be read.' }
  }
  if (@($errors).Count -gt 0) { return @{ Why = 'it could not be read, or does not parse, so it was not run.' } }
  $declared = @(if ($ast.ParamBlock) {
      $ast.ParamBlock.Parameters | Where-Object { $_.Name.VariablePath.UserPath -eq 'Check' -and $_.StaticType -eq [System.Management.Automation.SwitchParameter] }
    })
  if ($declared.Count -ne 1) { return @{ Why = 'it declares no Check switch, so it was not run.' } }

  $ran = Invoke-Maker $full
  if ($ran.TimedOut) { return @{ Why = "it did not end within $makerSeconds seconds." } }
  if ($ran.Held) { return @{ Why = 'it ended and left a program running that holds its output.' } }
  if ($ran.Code -ne 0 -and $ran.Code -ne 1) { return @{ Why = "it exited $($ran.Code)." } }
  $all = @($ran.Lines)
  if ($all.Count -eq 0 -or $all[-1] -cnotmatch '^Checked: ([0-9]{1,6}) plants, ([0-9]{1,6}) found, ([0-9]{1,6}) stale\.$') {
    return @{ Why = 'it did not end with its closing line.' }
  }
  $n = [int]$Matches[1]
  $f = [int]$Matches[2]
  $s = [int]$Matches[3]
  $byId = [System.Collections.Generic.SortedDictionary[string, string]]::new([StringComparer]::Ordinal)
  $differ = 0
  $found = 0
  $stale = 0
  foreach ($line in @($all | Select-Object -SkipLast 1)) {
    if ($line -cmatch '^FOUND (\S+) (\S+) ([0-9A-F]{64})$') {
      $found++
      $id = $Matches[1]
      $said = "FOUND $Rel $id"
      $twin = $applied["$(Split-Path -Parent $Rel | ForEach-Object { $_.Replace('\', '/') })/patches/$id.patch"]
      if ($twin) {
        $differs = Get-Difference $twin.Work $twin.Patch $twin.Targets $Matches[2] $Matches[3]
        if ($differs) {
          $said = "STALE $Rel ${id}: $differs"
          $differ++
        }
      }
    } elseif ($line -cmatch '^STALE (\S+) \S+: (.+)$') {
      $stale++
      $id = $Matches[1]
      $said = "STALE $Rel ${id}: $(Hide-Path $Matches[2])"
    } else {
      return @{ Why = 'it printed a line that is not a FOUND or a STALE line.' }
    }
    if ($byId.ContainsKey($id)) { return @{ Why = 'it named a plant twice.' } }
    $byId.Add($id, $said)
  }
  if ($n -ne ($found + $stale) -or $f -ne $found -or $s -ne $stale) { return @{ Why = 'its closing line does not agree with its lines.' } }
  if ($n -lt 1) { return @{ Why = 'it checked no plant.' } }
  if (($ran.Code -eq 0) -ne ($stale -eq 0)) { return @{ Why = 'its exit code does not agree with its lines.' } }
  return @{ Why = $null; Lines = @($byId.Values); Found = $found - $differ; Stale = $stale + $differ }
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
  # Each patch that applies, by its path in the tree, with its folder: for its maker, when it has one.
  $applied = [System.Collections.Generic.Dictionary[string, object]]::new([StringComparer]::Ordinal)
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
      $applied[$rel] = @{ Work = $work; Patch = $patchFull; Targets = [string[]]@($targets) }
      $lines.Add("APPLIES $rel")
    } else {
      $stale++
      $msgLines = @($out | ForEach-Object { "$_" } | Where-Object { $_.Trim().Length -gt 0 })
      $errLines = @($msgLines | Where-Object { $_.StartsWith('error:', [StringComparison]::Ordinal) })
      $first = if ($errLines.Count -gt 0) { $errLines[0] } elseif ($msgLines.Count -gt 0) { $msgLines[0] } else { "git apply exited $exit with no message." }
      $lines.Add("STALE ${rel}: $(Hide-Path $first)")
    }
  }
  # The plants that scripts make.
  $makers = @()
  foreach ($dir in Get-ChildItem -LiteralPath $conf -Directory -Force) {
    $mdir = Join-Path $dir.FullName 'plants'
    if (Test-Path -LiteralPath $mdir -PathType Container) {
      $makers += @(Get-ChildItem -LiteralPath $mdir -File -Force | Where-Object { $_.Extension -ieq '.ps1' })
    }
  }
  [string[]]$makerRels = @($makers | ForEach-Object { [IO.Path]::GetRelativePath($rootFull, $_.FullName).Replace('\', '/') } | Where-Object { $makesNoPlant -cnotcontains $_ })
  if ($makerRels.Count -eq 0) {
    $lines.Add('FAIL No plant maker script was found under conformance/*/plants in Root.')
    throw [InvalidOperationException]::new('handled')
  }
  [Array]::Sort($makerRels, [StringComparer]::Ordinal)
  $madeFound = 0
  $madeStale = 0
  $unchecked = 0
  foreach ($rel in $makerRels) {
    try { $maker = Test-Maker $rel } catch { $maker = @{ Why = 'it could not be run.' } }
    if ($maker.Why) {
      $unchecked++
      $lines.Add("FAIL ${rel}: $($maker.Why)")
      continue
    }
    foreach ($l in $maker.Lines) { $lines.Add($l) }
    $madeFound += $maker.Found
    $madeStale += $maker.Stale
  }
  if ($unchecked -gt 0) { throw [InvalidOperationException]::new('handled') }
  $lines.Add("Plants: $($rels.Count) patches checked, $applies apply, $stale stale; $($madeFound + $madeStale) made by $($makerRels.Count) scripts checked, $madeFound apply, $madeStale stale.")
  $code = if ($stale -eq 0 -and $madeStale -eq 0) { 0 } else { 1 }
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
