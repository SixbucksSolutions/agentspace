#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of what `sync` makes of a failed patch run, and of `up`, which does not wait on one (docs/operator.md,
# "sync", "What up waits for", "The patch wait"), run through the test seam: E0.08-T04-S01 (#0182) and #0652
# (E1.19-T02-S01). From #0652 the wait is the host script's own `patch` step, which box/tests/test_agentspace_setup.py
# shows; the laptop's `sync` asks Session Manager nothing, and only reads the line `patch-failed`.
#
# EXPECTED TO FAIL AGAINST A BUILD BEFORE #0652, but the `up` result, which every build passes.
#
# What it does: each case makes its own throwaway home holding a host registry, and the stand-ins of
# host-provision-common.ps1, whose set-up connection gives the lines of a run. No `go` is on the check's PATH, so no
# case reaches the real `go` or anything under C:\Projects\localswim.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-sync-patch-wait.ps1
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$pw = 'operator.md#the-patch-wait'
$uw = 'operator.md#what-up-waits-for'
$hostId = $script:HpHostId
$alias = 'agentspace-host.agentspace'
$patchLines = @(Get-HpSetupLines -Kind sync -PatchFailed)

function Get-PatchWarningPattern([string]$Id, [string]$Alias1) {
  '\Aagentspace: The patch run on ' + [regex]::Escape($Id) + ' failed; .+ goes on without it\. Check: ssh ' + [regex]::Escape($Alias1) + ' journalctl -u agentspace-patch\z'
}
function Initialize-PatchHome($H, $S, [string[]]$Records, [hashtable]$Scenario) {
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records $Records)
  New-HpClaudeMd $H
  Set-HpScenario -H $H -S $S -Scenario $Scenario
}
$one = New-HpRecord 'agentspace' 'ready' $hostId '2026-01-01T00:00:00Z'
$aws = @{ 'ec2 describe-instances' = @((New-HpDescribe)) }

# ---- 1. One host whose patch run failed ----
Invoke-HpInHome -Name "${pw}: sync of a host whose patch run failed" -Body {
  param($h, $s)
  Initialize-PatchHome $h $s @($one) @{ aws = $aws; setup = @(@{ lines = $patchLines }) }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('sync', '-Host', 'agentspace')
  $calls = @(Get-HpCalls $s)
  $lines = Get-HpLines $r.Stderr
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  $pattern = Get-PatchWarningPattern $hostId $alias
  if (@($lines | Where-Object { $_ -cmatch $pattern }).Count -ne 1) { $p.Add('The warning of a failed patch run, naming the host and its alias, is not on stderr exactly once') }
  if (@($calls | Where-Object { $_['kind'] -eq 'aws' -and $_['a'][0] -ceq 'ssm' }).Count -ne 0) { $p.Add('sync made a Session Manager call') }
  Write-HpProblems "${pw}: a set-up's patch-failed line gives sync one warning naming the host's alias and journalctl -u agentspace-patch, exit 0, and no Session Manager call (plant ya17-patch-failed-silent)" $p

  Set-HpScenario -H $h -S $s -Scenario @{ aws = $aws; setup = @(@{ lines = $patchLines }) }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('sync', '-Host', 'agentspace', '-Quiet')
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if ($r.Stderr -cmatch 'patch run') { $p.Add('-Quiet did not withhold the warning') }
  Write-HpProblems "${pw}: -Quiet withholds the warning of a failed patch run, and sync still exits 0" $p
}

# ---- 2. -All ----
Invoke-HpInHome -Name "${pw}: sync -All with a failed patch run" -Body {
  param($h, $s)
  $records = @((New-HpRecord 'alpha' 'ready' $script:HpIdA '2026-01-01T00:00:00Z'), (New-HpRecord 'delta' 'ready' $hostId '2026-01-02T00:00:00Z'))
  Initialize-PatchHome $h $s $records @{ aws = $aws; setup = @(@{ lines = $patchLines }) }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('sync', '-All')
  $lines = Get-HpLines $r.Stderr
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  foreach ($pair in @(@($script:HpBoxId, 'agentspace-host.swimcoach'), @($script:HpIdA, 'agentspace-host.alpha'), @($hostId, 'agentspace-host.delta'))) {
    $pattern = Get-PatchWarningPattern $pair[0] $pair[1]
    if (@($lines | Where-Object { $_ -cmatch $pattern }).Count -ne 1) { $p.Add("There is not exactly one warning naming $($pair[1])") }
  }
  if ($lines | Where-Object { $_ -match '^agentspace: \d+ of \d+ hosts failed\.$' }) { $p.Add('A host whose patch run failed was counted as failed') }
  Write-HpProblems "${pw}: with -All each host's warning names its own alias, none is counted as failed and the command exits 0 (The patch wait; Every host at once; plant ya17-patch-failed-silent)" $p
}

# ---- 3. up does not wait on a failed run ----
Invoke-HpInHome -Name "${uw}: up of a host whose patch run failed" -Body {
  param($h, $s)
  $launch = [DateTime]::UtcNow.AddMinutes(-2).ToString("yyyy-MM-dd'T'HH:mm:ss'+00:00'", [Globalization.CultureInfo]::InvariantCulture)
  Initialize-PatchHome $h $s @($one) @{ aws = @{ 'ec2 describe-instances' = @((New-HpDescribe 'running' $launch)); 'ssm get-command-invocation' = @((New-HpStep '{"Status":"Success","StandardOutputContent":"failed\n"}')) } }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('up', '-Host', 'agentspace') -Extra @{ AGENTSPACE_NESTED = '1' }
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if ((Get-HpLines $r.Stderr) -join "`n" -cne "Ready: $hostId") { $p.Add('Stderr is not exactly Ready: <id>') }
  if ($r.Stdout.Length -gt 0) { $p.Add('Stdout is not empty') }
  if (@($calls | Where-Object { $_['kind'] -eq 'aws' -and $_['a'][1] -ceq 'send-command' }).Count -ne 1) { $p.Add('up did not ask the question exactly once') }
  if (@($calls | Where-Object { $_['kind'] -in 'ssh', 'scp' }).Count -ne 0) { $p.Add('An ssh or scp was started') }
  Write-HpProblems "${uw}: up does not wait on a failed patch run: a host launched 2 minutes ago that answers failed to the one question is ready at once, with Ready: <id> alone on stderr, nothing on stdout, exit 0 and no ssh (P21, P24)" $p
}

Exit-ConformanceRun
