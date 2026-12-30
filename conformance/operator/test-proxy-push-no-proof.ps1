#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of E1.20-T01-S06 (#0683, carrying #0676; D252 A13): the ssh of the ProxyCommand's token push asks the
# host for no proof of life, so a connection that is to prove nothing proves nothing by its push either (docs/operator.md,
# "What the laptop sends"). It is run through the test seam, in a throwaway home, with the stand-ins of
# host-commands-common.ps1 for `aws` and `ssh`.
#
# Cases, with every plant each one fails under, `(plant <id>-<name>)` or `(no plant: <why>)`:
#   1. A push that is due, through the ProxyCommand: its one ssh is given `-o SetEnv=AGENTSPACE_NO_PROOF=1`, once and before
#      the alias, whether the connection's own environment asks for no proof or not (np1). The host's half, a session that
#      carries the variable and leaves the proof file as it is, is box/tests/test_agentspace_touch.py's.
#   2. A person's `up` with a push that is due: its ssh is given no such option, since a person asked for the host
#      (no plant: a control).
#
# The plant is one edit under crates\, conformance\operator\plants\patches\np1.patch, made by make-plants.ps1 there:
#   np1-push-proves     The push's ssh does not ask for no proof.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes every AWS
# credential, and Invoke-HostFile runs nothing when AWS can be reached. Every ID is made up, and a failure reason names what
# differs from the spec and never quotes a program's output.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-proxy-push-no-proof.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.
. (Join-Path $PSScriptRoot 'host-commands-common.ps1')
. (Join-Path $PSScriptRoot 'platform-common.ps1')

$ErrorActionPreference = 'Stop'

$script:NpAlias = 'agentspace-host.agentspace'
$script:NpOption = 'SetEnv=AGENTSPACE_NO_PROOF=1'

# The problems of the pushes that the stand-in ssh logged, each a call with BatchMode=yes among its arguments. Exactly one
# MUST be there, over the host's alias; $Asks says whether it MUST hold the option.
function Get-NpProblems([bool]$Asks) {
  $calls = @(Get-SshCalls | Where-Object { @($_.a) -ccontains 'BatchMode=yes' })
  if ($calls.Count -ne 1) { return "The push's ssh was started $($calls.Count) times, not once, so the case shows nothing" }
  $a = @($calls[0].a | ForEach-Object { [string]$_ })
  $at = [Array]::IndexOf($a, $script:NpAlias)
  if ($at -ne $a.Count - 2) { return 'The alias is not the push''s argument before its last' }
  $where = @(for ($i = 0; $i -lt $a.Count; $i++) { if ($a[$i] -cmatch 'AGENTSPACE_NO_PROOF') { $i } })
  if (-not $Asks) {
    if ($where.Count -ne 0) { 'The push of a person''s up names AGENTSPACE_NO_PROOF' }
    return
  }
  if ($where.Count -ne 1) { return "AGENTSPACE_NO_PROOF is named in $($where.Count) arguments, not in one" }
  $n = $where[0]
  if ($a[$n] -cne $script:NpOption -or $n -eq 0 -or $a[$n - 1] -cne '-o' -or $n -gt $at) { 'The push is not given -o SetEnv=AGENTSPACE_NO_PROOF=1 before the alias' }
}

# The host's record and a running instance, with no push stamp, so that the push is due.
function Reset-NpCase {
  Reset-HostCase
  Set-HostsRecords @((New-BoxRecord), (New-HostRecord -Project 'agentspace' -InstanceId $script:IdA))
  Set-AwsScenario (Merge-Scenario (Get-HealthyAnswers -Id $script:IdA -State 'running') (Get-HealthyAnswers -Id $script:IdBox))
}

function Test-NpCase([string]$Name, [bool]$Asks, [scriptblock]$Run) {
  try {
    Reset-NpCase
    $r = & $Run
    $p = [System.Collections.Generic.List[string]]::new()
    if ($r.TimedOut) { $p.Add('It timed out') }
    elseif ($r.ExitCode -ne 0) { $p.Add("Exit $($r.ExitCode), not 0") }
    foreach ($m in @(Get-NpProblems $Asks)) { if ($m) { $p.Add($m) } }
    if ($p.Count -eq 0) { Write-ConformanceResult -Name $Name -Status PASS }
    else { Write-ConformanceResult -Name $Name -Status FAIL -Reason (ConvertTo-ConformanceMasked ($p -join '; ')) }
  } catch {
    $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
    Write-ConformanceResult -Name $Name -Status FAIL -Reason "The check hit an error: $why at line $($_.InvocationInfo.ScriptLineNumber)"
  }
}

Invoke-HostFile -FileName 'test-proxy-push-no-proof.ps1' -Push -Body {
  param($fx)
  $send = 'operator.md#what-the-laptop-sends'
  $zone = @{ AGENTSPACE_TIMEZONE = 'America/New_York' }
  foreach ($case in @(
      @{ Word = 'with nothing said of proof'; Env = @{} },
      @{ Word = 'with AGENTSPACE_NO_PROOF and AGENTSPACE_NO_START set'; Env = @{ AGENTSPACE_NO_PROOF = '1'; AGENTSPACE_NO_START = '1' } })) {
    Test-NpCase "${send}: The push of a connection $($case.Word) asks the host for no proof of life (plant np1-push-proves)" $true {
      Invoke-ConformanceProgram -Variable 'AGENTSPACE_SSH_PROXY_CMD' -ConformanceHome $fx.H -Arguments @($script:NpAlias) -Environment ($fx.Env + $zone + $case.Env) -TimeoutSeconds 120
    }
  }
  Test-NpCase "${send}: The push of a person's up does not (no plant: a control)" $false {
    Invoke-HostRun -Arguments @('up', '-Host', 'agentspace') -Environment $zone
  }
}
Exit-ConformanceRun
