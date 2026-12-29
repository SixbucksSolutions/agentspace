#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check under D34 (#0270, D138 C1): the harness's four isolation refusals and the keeper
# files' passed-through PASS, FAIL and SKIPPED lines MUST NOT print the Windows user name or the profile
# path (AGENTSPACE's AGENTS.md, "Terry's real files in a review"). The check plants a profile-shaped folder
# name, PlantedUser99, as the USERNAME, USERPROFILE and TEMP of a child PowerShell, loads the harness there,
# and makes each refusal throw with a path under that profile:
#   1. Assert-ConformanceHomeRoot, a folder that is not a conformance home under the temp folder.
#   2. Assert-ConformanceHomeRoot, a conformance home that is a junction.
#   3. Assert-ConformancePath, a path that is not under the throwaway home.
#   4. Assert-ConformancePath, a path through a junction.
#   5. Initialize-KeeperRegistryMode, a child run's PASS, FAIL and SKIPPED lines, each naming a path
#      under that profile.
# Each message MUST hold neither the planted name nor the real folder the plant sits in, and MUST hold a
# mask token. The detector is proven first on an unmasked planted line, which it MUST flag. It also looks for
# the real user's name, as a word of its own (name-common.ps1), and one result shows that it finds a planted
# one and not the same letters inside agentspace.
# It writes only under its own throwaway folder in the temp folder and removes it at the end.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-mask-throws.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
# This file reads TEMP and starts pwsh.exe children before any home is made, so the harness's check of whether it
# can run here comes first (#0455; D165 R4a): off Windows, one SKIPPED line and exit 2.
Assert-ConformanceCanRun

$sec = 'test-mask-throws.ps1'
$planted = 'PlantedUser99'
$base = Join-Path $env:TEMP ('agentspace-conformance-mask-' + [guid]::NewGuid().ToString('N').Substring(0, 12))

# True when a text carries the planted name, the folder the plant sits in, or the user's name as a word of its own.
function Test-Leaks([string]$Text, [string]$Base) {
  $Text -imatch [regex]::Escape($planted) -or $Text -imatch [regex]::Escape($Base) -or (Test-ConformanceNameIn -Text $Text -Name $env:USERNAME)
}

function Invoke-PlantedChild([string]$Script, [string[]]$ScriptArgs, [string]$Fake, [string]$FakeTemp) {
  $psi = [Diagnostics.ProcessStartInfo]::new((Join-Path $PSHOME 'pwsh.exe'))
  foreach ($a in @('-NoProfile', '-File', $Script) + $ScriptArgs) { $psi.ArgumentList.Add($a) }
  $psi.UseShellExecute = $false
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  $psi.Environment['USERPROFILE'] = $Fake
  $psi.Environment['HOME'] = $Fake
  $psi.Environment['USERNAME'] = $planted
  $psi.Environment['TEMP'] = $FakeTemp
  $psi.Environment['TMP'] = $FakeTemp
  # Telemetry off: a pwsh's first start in a new profile takes a mutex that the whole
  # Windows session shares, and two such starts at one moment can wait for each other (#0635).
  $psi.Environment['POWERSHELL_TELEMETRY_OPTOUT'] = '1'
  $p = [Diagnostics.Process]::Start($psi)
  $out = $p.StandardOutput.ReadToEndAsync()
  $err = $p.StandardError.ReadToEndAsync()
  if (-not $p.WaitForExit(120000)) { $p.Kill($true) }
  [pscustomobject]@{ Stdout = $out.Result; Stderr = $err.Result; ExitCode = $p.ExitCode }
}

try {
  New-Item -ItemType Directory -Path (Assert-ConformanceHomeRoot -Root $base) | Out-Null
  $fake = Join-Path $base $planted
  $fakeTemp = Join-Path $fake 'AppData\Local\Temp'
  New-Item -ItemType Directory -Force -Path $fakeTemp | Out-Null
  $harnessPath = Join-Path $PSScriptRoot 'harness.ps1'
  $keeperCommon = Join-Path (Split-Path -Parent $PSScriptRoot) 'keeper\keeper-common.ps1'

  # The detector is proven on a planted unmasked line first.
  $rawLine = "Refusing a path that is not under the throwaway home: $fake\x"
  Write-ConformanceResult -Name "$sec`: The leak detector flags an unmasked planted line" -Status $(if (Test-Leaks $rawLine $base) { 'PASS' } else { 'FAIL' }) -Reason 'The detector missed a planted unmasked path.'
  Write-ConformanceResult -Name "$sec`: The leak detector passes a masked planted line" -Status $(if (Test-Leaks 'Refusing a path that is not under the throwaway home: %USERPROFILE%\x' $base) { 'FAIL' } else { 'PASS' }) -Reason 'The detector flagged a masked line.'
  # A planted user name, set for these calls alone. PlantedUser99 is looked for anywhere, as before.
  $savedName = $env:USERNAME
  try {
    $env:USERNAME = 'agent'
    $found = (Test-Leaks 'Refusing a home of agent.' $base) -and (Test-Leaks 'Refusing AGENT' $base) -and (Test-Leaks 'Refusing a path: ~\Users\Agent\x' $base) -and (Test-Leaks "Refusing x$($planted)x" $base)
    $passed = -not (Test-Leaks 'agentspace refused a path' $base)
  } finally {
    $env:USERNAME = $savedName
  }
  Write-ConformanceResult -Name "$sec`: The leak detector finds a planted user name alone, in another case and as a folder of a path, and not inside agentspace" -Status $(if ($found -and $passed) { 'PASS' } else { 'FAIL' }) -Reason 'A planted name was missed, or the user name was found inside agentspace.'

  # The child that makes the four refusals. Each result is one line, CASE|message.
  $child = @'
param([string]$Harness, [string]$Mode)
$ErrorActionPreference = 'Stop'
. $Harness
function Show($tag, [scriptblock]$Body) {
  try { & $Body; Write-Output "$tag|NO THROW" } catch { Write-Output ("$tag|" + (($_.Exception.Message) -replace '\s+', ' ')) }
}
Show 'T1' { [void](Assert-ConformanceHomeRoot -Root (Join-Path $env:USERPROFILE 'Documents\somewhere')) }
$junc = Join-Path $env:TEMP 'agentspace-conformance-junc'
$tgt = Join-Path $env:TEMP 'junction-target'
New-Item -ItemType Directory -Force -Path $tgt | Out-Null
try { New-Item -ItemType Junction -Path $junc -Target $tgt | Out-Null } catch { Write-Output 'NOJUNCTION|'; exit 0 }
Show 'T2' { [void](Assert-ConformanceHomeRoot -Root $junc) }
$root = Join-Path $env:TEMP 'agentspace-conformance-root'
New-Item -ItemType Directory -Force -Path $root | Out-Null
$h = [pscustomobject]@{ Root = $root }
Show 'T3' { [void](Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $env:USERPROFILE 'Documents\outside')) }
New-Item -ItemType Junction -Path (Join-Path $root 'link') -Target $tgt | Out-Null
Show 'T4' { [void](Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $root 'link\inside')) }
'@
  $childPath = Join-Path $base 'child-throws.ps1'
  [IO.File]::WriteAllText($childPath, $child)
  $r = Invoke-PlantedChild $childPath @($harnessPath, 'x') $fake $fakeTemp
  $lines = @($r.Stdout -split "`r?`n" | Where-Object { $_ })
  $names = @{
    T1 = 'Assert-ConformanceHomeRoot, a folder that is not a conformance home'
    T2 = 'Assert-ConformanceHomeRoot, a home that is a junction'
    T3 = 'Assert-ConformancePath, a path not under the home'
    T4 = 'Assert-ConformancePath, a path through a junction'
  }
  if ($lines -contains 'NOJUNCTION|') {
    foreach ($t in 'T2', 'T4') { Write-ConformanceResult -Name "$sec`: The refusal of $($names[$t]) names no user name or profile path" -Status SKIPPED -Reason 'No junction could be made in the planted folder.' }
    $names.Remove('T2'); $names.Remove('T4')
  }
  foreach ($t in @($names.Keys | Sort-Object)) {
    $line = @($lines | Where-Object { $_ -like "$t|*" }) | Select-Object -First 1
    $msg = if ($line) { $line.Substring($t.Length + 1) } else { '' }
    $ok = $msg -like 'Refusing*' -and -not (Test-Leaks $msg $base) -and ($msg -like '*%TEMP%*' -or $msg -like '*%USERPROFILE%*')
    Write-ConformanceResult -Name "$sec`: The refusal of $($names[$t]) names no user name or profile path" -Status $(if ($ok) { 'PASS' } else { 'FAIL' }) -Reason "The refusal did not throw masked: $(if ($msg) { 'a leak or no token' } else { 'no line from the child' }), exit $($r.ExitCode)."
  }

  # The keeper's pass-through: a fake file prints a PASS, a FAIL and a SKIPPED line, each naming a path under
  # the planted profile, and the helper runs it as a child the way a keeper file's -Registry Both does.
  $fakeFile = Join-Path $base 'fake-keeper.ps1'
  [IO.File]::WriteAllText($fakeFile, @'
param([string]$Registry = 'Both')
Write-Output "PASS keeper.md#x: ok $env:USERPROFILE\a"
Write-Output "FAIL keeper.md#y: bad $env:USERPROFILE\b"
Write-Output "SKIPPED keeper.md#z: skip $env:USERPROFILE\c"
Write-Output '1 passed, 1 failed, 1 skipped'
exit 1
'@)
  $keeperChild = @'
param([string]$Common, [string]$Fake)
$ErrorActionPreference = 'Stop'
. $Common
Initialize-KeeperRegistryMode 'Both' $Fake @{}
'@
  $kPath = Join-Path $base 'child-keeper.ps1'
  [IO.File]::WriteAllText($kPath, $keeperChild)
  $r2 = Invoke-PlantedChild $kPath @($keeperCommon, $fakeFile) $fake $fakeTemp
  $k = @($r2.Stdout -split "`r?`n" | Where-Object { $_ -match '^(PASS|FAIL|SKIPPED) ' })
  $kOk = $k.Count -eq 3 -and -not (Test-Leaks ($k -join "`n") $base) -and (@($k | Where-Object { $_ -like '*%USERPROFILE%*' -and $_.EndsWith(' [H1 registry=Box]') }).Count -eq 3)
  Write-ConformanceResult -Name "$sec`: The keeper helper's passed-through PASS, FAIL and SKIPPED lines name no user name or profile path" -Status $(if ($kOk) { 'PASS' } else { 'FAIL' }) -Reason "Lines passed through: $($k.Count) of 3, exit $($r2.ExitCode); a leak, a missing token or a missing registry tag."
} catch {
  $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
  Write-ConformanceResult -Name "$sec`: The check ran to its end without an unexpected error" -Status FAIL -Reason "$why at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  try {
    $root = Assert-ConformanceHomeRoot -Root $base
    # Junctions are removed first, so the delete never follows one.
    foreach ($j in @(Get-ChildItem -LiteralPath $root -Recurse -Force -Attributes ReparsePoint -ErrorAction SilentlyContinue)) { [IO.Directory]::Delete($j.FullName) }
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
  } catch { }
}
if (Test-Path -LiteralPath $base) { Write-ConformanceResult -Name "${sec}: This file's own folder is removed" -Status FAIL -Reason 'It could not be removed' }
Exit-ConformanceRun
