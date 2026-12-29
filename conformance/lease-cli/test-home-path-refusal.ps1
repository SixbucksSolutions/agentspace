#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check under D34 (E1.3-T01-S04, #0369; D141 A13): the harness's isolation checks MUST
# refuse a home path that holds a dollar sign or a percent sign, an unexpanded variable in either shell.
# A home path with an unexpanded `$H` once made PowerShell take a folder inside the checkout as
# USERPROFILE, and the harness builds every home from $env:TEMP, so a legitimate path never holds
# either character. It enforces, on planted paths only:
#   1. Assert-ConformancePath refuses a path that holds `$`, and a path that holds `%`, under a fake
#      home object.
#   2. Assert-ConformancePath refuses a home whose root holds `$` or `%`, whatever the path, and by the
#      root's own check when the path is clean.
#   3. Assert-ConformanceHomeRoot refuses a root that holds `$` or `%`, and, by its own TEMP check, a
#      temp folder that holds `$` in a segment its full path drops.
#   4. New-ConformanceHome refuses a TEMP that holds `$`, and one that holds `%`, by its own check,
#      before it makes any folder: the planted TEMP is never created and the operator, named as a
#      marker stand-in, is never started.
#   Each of the five checks has a case that fails when that check alone is removed.
#   5. Controls: a clean path under a clean fake root is accepted by Assert-ConformancePath and a clean
#      root under the real temp folder by Assert-ConformanceHomeRoot, so the refusals are not a
#      refusal of everything.
#   6. Each refusal's message names the fault, holds a mask token and holds neither the user name, the
#      profile path nor the real temp folder's path, shown on planted paths under the real temp
#      folder. The leak detector is proven first on an unmasked planted line, which it MUST flag. It looks
#      for the user name as a word of its own (name-common.ps1), and one result shows that it finds a planted
#      one and not the same letters inside agentspace.
# No home is made by a refusal case. The only folder this check makes is one case folder under the temp
# folder, for the operator's marker stand-in, which it removes at the end. A case that sets TEMP puts
# it back in a finally block.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-home-path-refusal.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
# This file reads TEMP and checks Windows paths before any home is made, so the harness's check of whether it can
# run here comes first (#0455; D165 R4a): off Windows, one SKIPPED line and exit 2.
Assert-ConformanceCanRun

$sec = 'test-home-path-refusal.ps1'
$realTemp = [IO.Path]::GetFullPath([string]$env:TEMP).TrimEnd('\')
$caseRoot = Join-Path $realTemp ('agentspace-conformance-refusal-' + [guid]::NewGuid().ToString('N').Substring(0, 12))
$fakeRoot = Join-Path $realTemp ('agentspace-conformance-fake-' + [guid]::NewGuid().ToString('N').Substring(0, 12))
$dollarPath = Join-Path $fakeRoot '$H\home'
$percentPath = Join-Path $fakeRoot '%USERPROFILE%\home'
$cleanPath = Join-Path $fakeRoot 'home\.agentspace'
$messages = [System.Collections.Generic.List[string]]::new()

# True when a text carries the user name as a word of its own, the profile path or the real temp folder's path.
function Test-Leaks([string]$Text) {
  (Test-ConformanceNameIn -Text $Text -Name ([string]$env:USERNAME)) -or $Text -imatch [regex]::Escape([string]$env:USERPROFILE) -or $Text -imatch [regex]::Escape($realTemp)
}

# Runs a block and returns its exception's message, or $null when it did not throw. A message is kept for
# the leak check.
function Get-Refusal([scriptblock]$Body) {
  try { & $Body | Out-Null; return $null } catch { $m = ($_.Exception.Message -replace '\s+', ' '); $messages.Add($m); return $m }
}

# A refusal passes when it threw, named the fault and was not the other refusals' words by accident.
function Test-Refused($Message) {
  $null -ne $Message -and $Message -like 'Refusing*' -and $Message -like '*dollar sign or a percent sign*'
}

function Write-Case([string]$Name, [bool]$Ok, [string]$Reason) {
  Write-ConformanceResult -Name "$sec`: $Name" -Status $(if ($Ok) { 'PASS' } else { 'FAIL' }) -Reason $Reason
}

$savedTemp = $env:TEMP
$savedTmp = $env:TMP
$savedOperator = $env:AGENTSPACE_OPERATOR_CMD
try {
  # The detector is proven on a planted unmasked line first.
  $rawLine = "Refusing a path: $realTemp\x"
  Write-Case 'The leak detector flags an unmasked planted line' (Test-Leaks $rawLine) 'The detector missed a planted unmasked path.'
  Write-Case 'The leak detector passes a masked planted line' (-not (Test-Leaks 'Refusing a path: %TEMP%\x')) 'The detector flagged a masked line.'
  # A planted user name, set for these calls alone.
  $savedName = $env:USERNAME
  try {
    $env:USERNAME = 'agent'
    $found = (Test-Leaks 'Refusing a home of agent.') -and (Test-Leaks 'Refusing AGENT') -and (Test-Leaks 'Refusing a path: ~\Users\Agent\x')
    $passed = -not (Test-Leaks 'agentspace refused a path')
  } finally {
    $env:USERNAME = $savedName
  }
  Write-Case 'The leak detector finds a planted user name alone, in another case and as a folder of a path, and not inside agentspace' ($found -and $passed) 'The planted name was missed, or found inside agentspace.'

  # 1. Assert-ConformancePath, a path.
  $fakeHome = [pscustomobject]@{ Root = $fakeRoot }
  $m = Get-Refusal { Assert-ConformancePath -ConformanceHome $fakeHome -Path $dollarPath }
  Write-Case 'Assert-ConformancePath refuses a path that holds a dollar sign' (Test-Refused $m) 'The path with a dollar sign was accepted, or refused for another reason.'
  $m = Get-Refusal { Assert-ConformancePath -ConformanceHome $fakeHome -Path $percentPath }
  Write-Case 'Assert-ConformancePath refuses a path that holds a percent sign' (Test-Refused $m) 'The path with a percent sign was accepted, or refused for another reason.'

  # 2. Assert-ConformancePath, a root.
  $m = Get-Refusal { Assert-ConformancePath -ConformanceHome ([pscustomobject]@{ Root = (Join-Path $realTemp 'agentspace-conformance-$H') }) -Path (Join-Path $realTemp 'agentspace-conformance-$H\home') }
  Write-Case 'Assert-ConformancePath refuses a home whose root holds a dollar sign' (Test-Refused $m) 'The root with a dollar sign was accepted, or refused for another reason.'
  $m = Get-Refusal { Assert-ConformancePath -ConformanceHome ([pscustomobject]@{ Root = (Join-Path $realTemp 'agentspace-conformance-%X%') }) -Path (Join-Path $realTemp 'agentspace-conformance-%X%\home') }
  Write-Case 'Assert-ConformancePath refuses a home whose root holds a percent sign' (Test-Refused $m) 'The root with a percent sign was accepted, or refused for another reason.'
  # The root's own check, alone: the path is clean and outside the root, so only the root's check gives
  # the variable refusal; without it the refusal is "not under the throwaway home".
  $m = Get-Refusal { Assert-ConformancePath -ConformanceHome ([pscustomobject]@{ Root = (Join-Path $realTemp 'agentspace-conformance-$H') }) -Path (Join-Path $realTemp 'agentspace-conformance-clean\home') }
  Write-Case 'Assert-ConformancePath refuses a root that holds a dollar sign by its own check, with a clean path' ($m -like 'Refusing a throwaway home that holds a dollar sign*') 'The root was accepted, or refused by another check.'

  # 3. Assert-ConformanceHomeRoot, a root and a temp folder.
  $m = Get-Refusal { Assert-ConformanceHomeRoot -Root (Join-Path $realTemp 'agentspace-conformance-$H') }
  Write-Case 'Assert-ConformanceHomeRoot refuses a root that holds a dollar sign' (Test-Refused $m) 'The root with a dollar sign was accepted, or refused for another reason.'
  $m = Get-Refusal { Assert-ConformanceHomeRoot -Root (Join-Path $realTemp 'agentspace-conformance-%X%') }
  Write-Case 'Assert-ConformanceHomeRoot refuses a root that holds a percent sign' (Test-Refused $m) 'The root with a percent sign was accepted, or refused for another reason.'
  # A TEMP that holds a dollar sign in a segment its full path drops (`x$H\..`), with a clean root under
  # the real temp folder: only the TEMP check refuses it. The planted TEMP is never made.
  $m = $null
  try {
    $env:TEMP = $realTemp + '\x$H\..'
    $env:TMP = $env:TEMP
    $m = Get-Refusal { Assert-ConformanceHomeRoot -Root (Join-Path $realTemp 'agentspace-conformance-probe') }
  } finally {
    $env:TEMP = $savedTemp
    $env:TMP = $savedTmp
  }
  Write-Case 'Assert-ConformanceHomeRoot refuses a temp folder that holds a dollar sign' ($m -like 'Refusing a temp folder that holds a dollar sign*') 'The temp folder was accepted, or refused by another check.'

  # 4. New-ConformanceHome, a TEMP that holds either character. The operator is a marker stand-in that
  # would write a file if it were ever started, and the planted TEMP is never made.
  New-Item -ItemType Directory -Path (Assert-ConformanceHomeRoot -Root $caseRoot) | Out-Null
  $marker = Join-Path $caseRoot 'operator-started.txt'
  $standin = Join-Path $caseRoot 'operator-standin.cmd'
  [IO.File]::WriteAllText($standin, ('@echo off' + "`r`n" + 'echo started>"' + $marker + '"' + "`r`n" + 'exit /b 1' + "`r`n"))
  $env:AGENTSPACE_OPERATOR_CMD = $standin
  foreach ($case in @(
      @{ Name = 'a dollar sign'; Temp = (Join-Path $caseRoot 'temp$H') }
      @{ Name = 'a percent sign'; Temp = (Join-Path $caseRoot 'temp%X%') }
    )) {
    $made = $null
    try {
      $env:TEMP = $case.Temp
      $env:TMP = $case.Temp
      $made = Get-Refusal { New-ConformanceHome }
    } finally {
      $env:TEMP = $savedTemp
      $env:TMP = $savedTmp
    }
    # The refusal MUST be New-ConformanceHome's own TEMP check, before any root is named: a refusal of the
    # root by Assert-ConformanceHomeRoot says "a conformance home" instead.
    Write-Case "New-ConformanceHome refuses a TEMP that holds $($case.Name)" ((Test-Refused $made) -and $made -like 'Refusing a temp folder*') 'The TEMP was accepted, or refused by another check.'
    $none = -not (Test-Path -LiteralPath $case.Temp) -and -not (Test-Path -LiteralPath $marker)
    Write-Case "The refusal of a TEMP that holds $($case.Name) made no folder and started no operator" $none 'The planted TEMP folder was made, or the operator stand-in was started.'
  }
  $env:AGENTSPACE_OPERATOR_CMD = $savedOperator

  # 5. Controls.
  $got = $null
  try { $got = Assert-ConformancePath -ConformanceHome $fakeHome -Path $cleanPath } catch { $got = $null }
  Write-Case 'Assert-ConformancePath accepts a clean path under a clean fake root' ($got -eq $cleanPath) 'A clean path was refused.'
  $cleanRoot = Join-Path $realTemp ('agentspace-conformance-control-' + [guid]::NewGuid().ToString('N').Substring(0, 12))
  $got = $null
  try { $got = Assert-ConformanceHomeRoot -Root $cleanRoot } catch { $got = $null }
  Write-Case 'Assert-ConformanceHomeRoot accepts a clean root under the real temp folder' ($got -eq $cleanRoot) 'A clean root was refused.'

  # 6. The messages.
  $held = @($messages | Where-Object { $_ -like '*dollar sign or a percent sign*' })
  $leaks = @($held | Where-Object { Test-Leaks $_ })
  $tokens = @($held | Where-Object { $_ -like '*%TEMP%*' })
  Write-Case 'Every refusal names no user name, no profile path and no real temp folder' ($held.Count -eq 10 -and $leaks.Count -eq 0) "Refusals seen: $($held.Count) of 10, with $($leaks.Count) leaking."
  Write-Case 'Every refusal prints its path through the mask' ($held.Count -eq 10 -and $tokens.Count -eq 10) "Refusals with a mask token: $($tokens.Count) of $($held.Count)."
} catch {
  $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
  Write-ConformanceResult -Name "$sec`: The check ran to its end without an unexpected error" -Status FAIL -Reason "$why at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  $env:TEMP = $savedTemp
  $env:TMP = $savedTmp
  $env:AGENTSPACE_OPERATOR_CMD = $savedOperator
  if ($null -eq $savedOperator) { Remove-Item Env:\AGENTSPACE_OPERATOR_CMD -ErrorAction SilentlyContinue }
  try {
    if (Test-Path -LiteralPath $caseRoot) { Remove-Item -LiteralPath (Assert-ConformanceHomeRoot -Root $caseRoot) -Recurse -Force -ErrorAction SilentlyContinue }
  } catch { }
}
if (Test-Path -LiteralPath $caseRoot) { Write-ConformanceResult -Name "${sec}: This file's own folder is removed" -Status FAIL -Reason 'It could not be removed' }
Exit-ConformanceRun
