#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check of the suite itself (E1.18-T01-S02, #0630, carrying #0600; D34): a file that fakes a
# credential, run by a Windows user that cannot encrypt for itself, MUST say so as a SKIP with its reason and
# with what to do, and MUST NOT fail with no word of why. The fake's hex is made by
# Get-ConformanceProtectedHex (conformance/credential-common.ps1).
#
# Each run case starts cannot-encrypt-fixtures/place.ps1 in a child `pwsh -NoProfile -NonInteractive -File`,
# in which ConvertFrom-SecureString is a function that throws, and reads the child's exit code, every line of
# its stdout and its stderr. The three places that can be run alone are Initialize-HostFixture -Push,
# New-HpPushFixture and New-HpFakeLocalswim, and each has these five cases:
#   - The cryptographic error: one SKIPPED line, the summary and exit 2.
#   - The same error as an inner exception: the same.
#   - The same after an earlier FAIL: exit 1.
#   - An error of another kind: no SKIPPED line, a FAIL with that error's type, exit 1.
#   - A user that can encrypt: the hex in bot.json decrypts to the token in the child, exit 0. When the user
#     that runs this file cannot encrypt, this case is SKIPPED, since the real cmdlet then runs.
# Every case also checks that the child's `finally` removed the case's folder, and that the child's output
# holds no token, no user name and no path: the error that is thrown holds all three.
# The fourth place, the line of test-unmet-push.ps1, cannot be run alone, since it stands in a file that runs
# the operator. It and the three others are checked in their source, by PowerShell's parser: each calls
# Get-ConformanceProtectedHex once and ConvertFrom-SecureString nowhere, and loads credential-common.ps1; and
# test-unmet-push.ps1's call stands in a `try` whose `finally` removes the throwaway home.
#
# This file makes no home of the harness's, runs no program under test, reads no AGENTSPACE_*_CMD variable and
# reaches no AWS, ssh or board. It writes only under one folder of its own in the temp folder, which it removes.
# It runs on Linux as on Windows; on Linux the fixture replaces the harness's Assert-ConformancePath, which
# knows Windows paths alone. What Windows itself throws for such a user is not shown by a stand-in: the run of
# the files that fake a credential as such a user shows that.
#
# Run: pwsh -NoProfile -File conformance/operator/test-cannot-encrypt.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.

$ErrorActionPreference = 'Stop'
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'lease-cli\harness.ps1')

$sec = 'conformance.md#the-harness'
$fixture = Join-Path $PSScriptRoot 'cannot-encrypt-fixtures\place.ps1'
$planted = 'PlantedUser99'
$skipLine = 'SKIPPED conformance.md#the-harness: This Windows user can encrypt for itself, so a fake credential can be made: This Windows user cannot encrypt for itself (CryptProtectData), so no fake credential could be made and the checks of this file from here on did not run. Run the file as a Windows user who has signed in with a password, such as the test user of a Windows test host (D238 T2)'

# Whether the user that runs this file can encrypt for itself, asked without the helper under test.
function Test-CanEncrypt {
  [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSAvoidUsingConvertToSecureStringWithPlainText', '', Justification = 'The text is made up, a probe.')]
  param()
  try { [void](ConvertFrom-SecureString -SecureString (ConvertTo-SecureString -String 'conformance-probe' -AsPlainText -Force)); return $true }
  catch {
    for ($e = $_.Exception; $null -ne $e; $e = $e.InnerException) { if ($e -is [System.Security.Cryptography.CryptographicException]) { return $false } }
    throw
  }
}

# The problem of a child's output that holds what it MUST NOT, or $null: a fake token, the planted user name or
# the folder that this run works in.
function Get-LeakProblem([string]$Output, [string]$Folder) {
  foreach ($what in 'conformance-fake-token-', $planted, $Folder, ($Folder -replace '\\', '/')) {
    if ($Output.IndexOf($what, [StringComparison]::OrdinalIgnoreCase) -ge 0) { return 'printed a token, the user name or a path' }
  }
  return $null
}

# The problems of one of the four places in its source.
function Get-SourceProblems([System.Management.Automation.Language.Ast]$Ast, [switch]$InTry) {
  $p = [System.Collections.Generic.List[string]]::new()
  $commands = @($Ast.FindAll({ param($a) $a -is [System.Management.Automation.Language.CommandAst] }, $true))
  $own = @($commands | Where-Object { $_.GetCommandName() -ieq 'ConvertFrom-SecureString' })
  if ($own.Count -ne 0) { $p.Add("It calls ConvertFrom-SecureString itself $($own.Count) time(s)") }
  $calls = @($commands | Where-Object { $_.GetCommandName() -ieq 'Get-ConformanceProtectedHex' })
  if ($calls.Count -ne 1) { $p.Add("It calls Get-ConformanceProtectedHex $($calls.Count) times, not once") }
  $loads = @($commands | Where-Object { $_.InvocationOperator -eq [System.Management.Automation.Language.TokenKind]::Dot -and $_.Extent.Text -like '*credential-common.ps1*' })
  if ($loads.Count -ne 1) { $p.Add("It loads credential-common.ps1 $($loads.Count) times, not once") }
  if ($InTry -and $calls.Count -eq 1) {
    $removed = $false
    for ($up = $calls[0].Parent; $null -ne $up; $up = $up.Parent) {
      if ($up -isnot [System.Management.Automation.Language.TryStatementAst] -or $null -eq $up.Finally) { continue }
      if (@($up.Finally.FindAll({ param($a) $a -is [System.Management.Automation.Language.CommandAst] -and $a.GetCommandName() -ieq 'Remove-ConformanceHome' }, $true)).Count -gt 0) { $removed = $true }
    }
    if (-not $removed) { $p.Add('The call stands in no try whose finally removes the throwaway home') }
  }
  return , $p
}

function Write-Check([string]$Name, [System.Collections.Generic.List[string]]$Problems, [string]$Lead = '') {
  if ($Problems.Count -eq 0) { Write-ConformanceResult -Name "$sec`: $Name" -Status PASS }
  else { Write-ConformanceResult -Name "$sec`: $Name" -Status FAIL -Reason ($Lead + ($Problems -join '; ')) }
}

$savedTemp = $env:TEMP
$base = $null
try {
  # ---- The four places in their source --------------------------------------------------------------------------
  $probe = [System.Management.Automation.Language.Parser]::ParseInput('$hex = ConvertFrom-SecureString -SecureString $s', [ref]$null, [ref]$null)
  $p = [System.Collections.Generic.List[string]]::new()
  if (@((Get-SourceProblems -Ast $probe) | Where-Object { $_ -like 'It calls ConvertFrom-SecureString itself*' }).Count -eq 0) { $p.Add('It did not flag a planted line') }
  Write-Check 'The source check flags a planted line that calls ConvertFrom-SecureString itself' $p
  foreach ($file in 'host-commands-common.ps1', 'host-proxy-common.ps1', 'host-provision-common.ps1', 'test-unmet-push.ps1') {
    $errors = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot $file), [ref]$null, [ref]$errors)
    $p = Get-SourceProblems -Ast $ast -InTry:($file -ceq 'test-unmet-push.ps1')
    if (@($errors).Count -gt 0) { $p.Add('It does not parse') }
    Write-Check "$file makes its fake credential's hex with Get-ConformanceProtectedHex alone$(if ($file -ceq 'test-unmet-push.ps1') { ', inside a try whose finally removes the throwaway home' })" $p
  }

  # ---- The places that run ---------------------------------------------------------------------------------------
  $temp = if ([string]::IsNullOrWhiteSpace($savedTemp)) { [IO.Path]::GetTempPath() } else { $savedTemp }
  $env:TEMP = $temp.TrimEnd('\', '/')
  $base = Assert-ConformanceHomeRoot -Root (Join-Path $env:TEMP ('agentspace-conformance-encrypt-' + [guid]::NewGuid().ToString('N').Substring(0, 12)))
  New-Item -ItemType Directory -Path (Assert-ConformanceHomeRoot -Root $base) | Out-Null
  $pwsh = [Environment]::ProcessPath
  $canEncrypt = Test-CanEncrypt
  $fake = Join-Path $base $planted
  New-Item -ItemType Directory -Path (Join-Path $base $planted) | Out-Null
  # Telemetry off: a pwsh's first start in a new profile takes a mutex that the whole
  # Windows session shares, and two such starts at one moment can wait for each other (#0635).
  $childEnv = @{ USERNAME = $planted; USERPROFILE = $fake; HOME = $fake; TEMP = $base; TMP = $base; POWERSHELL_TELEMETRY_OPTOUT = '1' }

  $places = [ordered]@{ 'host-fixture' = 'Initialize-HostFixture -Push'; 'push-fixture' = 'New-HpPushFixture'; 'fake-localswim' = 'New-HpFakeLocalswim' }
  $failed = 'FAIL fixture: An earlier check: A planted failure'
  $other = 'FAIL fixture: The check ran to its end without an unexpected error: System.InvalidOperationException'
  $passed = 'PASS fixture: The hex in bot.json is lower case and decrypts to the token'
  $cases = @(
    @{ Encrypt = 'cryptographic'; Name = 'a user that cannot encrypt gets one SKIPPED line that says why and what to do, and exit 2'; Exit = 2; Lines = @($skipLine, '0 passed, 0 failed, 1 skipped') }
    @{ Encrypt = 'wrapped'; Name = 'the same when the cryptographic error is an inner exception'; Exit = 2; Lines = @($skipLine, '0 passed, 0 failed, 1 skipped') }
    @{ Encrypt = 'cryptographic'; AfterFail = $true; Name = 'after an earlier FAIL the exit is 1'; Exit = 1; Lines = @($failed, $skipLine, '0 passed, 1 failed, 1 skipped') }
    @{ Encrypt = 'other'; Name = 'an error of another kind is not turned into a SKIP'; Exit = 1; Lines = @($other, '0 passed, 1 failed, 0 skipped') }
    @{ Encrypt = 'none'; Name = 'a user that can encrypt gets a hex that decrypts to the token'; Exit = 0; Lines = @($passed, '1 passed, 0 failed, 0 skipped') }
  )
  foreach ($place in $places.Keys) {
    foreach ($case in $cases) {
      $name = "$($places[$place]): $($case.Name)"
      $folder = Join-Path $base ('agentspace-conformance-' + [guid]::NewGuid().ToString('N').Substring(0, 12))
      New-Item -ItemType Directory -Path $folder | Out-Null
      $arguments = @('-NoProfile', '-NonInteractive', '-File', $fixture, '-Place', $place, '-Encrypt', $case.Encrypt, '-Folder', $folder)
      if ($case.ContainsKey('AfterFail')) { $arguments += '-AfterFail' }
      $r = Start-ConformanceProcess -FilePath $pwsh -Arguments $arguments -ChildEnvironment $childEnv -TimeoutSeconds 120
      $lines = @(($r.Stdout -replace "`r", '') -split "`n" | Where-Object { $_ -ne '' })
      # A user that cannot encrypt meets the real cmdlet in the last case, which then shows nothing of the hex.
      if ($case.Encrypt -ceq 'none' -and -not $canEncrypt -and $r.ExitCode -eq 2 -and ($lines -join "`n") -ceq (@($skipLine, '0 passed, 0 failed, 1 skipped') -join "`n")) {
        Write-ConformanceResult -Name "$sec`: $name" -Status SKIPPED -Reason 'This Windows user cannot encrypt for itself'
        continue
      }
      $p = [System.Collections.Generic.List[string]]::new()
      if ($r.TimedOut) { $p.Add('did not end within 120 seconds') }
      elseif ($r.ExitCode -ne $case.Exit) { $p.Add("exited $($r.ExitCode), not $($case.Exit)") }
      if (($lines -join "`n") -cne ($case.Lines -join "`n")) { $p.Add("printed $($lines.Count) stdout line(s) that are not the $($case.Lines.Count) expected") }
      if ($r.StderrBytes.Length -gt 0) { $p.Add("wrote $($r.StderrBytes.Length) bytes to stderr") }
      $leak = Get-LeakProblem -Output ($r.Stdout + $r.Stderr) -Folder $base
      if ($leak) { $p.Add($leak) }
      if (Test-Path -LiteralPath $folder) { $p.Add('left the case''s folder, so its finally did not run') }
      Write-Check $name $p 'The child '
    }
  }
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($line in "with conformance-fake-token-0123", "for $($planted.ToLowerInvariant())", "at $base") {
    if (-not (Get-LeakProblem -Output $line -Folder $base)) { $p.Add('It passed a planted line') }
  }
  if (Get-LeakProblem -Output $skipLine -Folder $base) { $p.Add('It flagged the SKIPPED line') }
  Write-Check 'The check of a child''s output flags a planted token, user name and folder, and passes the SKIPPED line' $p
} catch {
  $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
  Write-ConformanceResult -Name "$sec`: test-cannot-encrypt.ps1 ran to its end without an unexpected error" -Status FAIL -Reason "$why at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  if ($base -and (Test-Path -LiteralPath $base)) { Remove-Item -LiteralPath (Assert-ConformanceHomeRoot -Root $base) -Recurse -Force -ErrorAction SilentlyContinue }
  $env:TEMP = $savedTemp
}
Exit-ConformanceRun
