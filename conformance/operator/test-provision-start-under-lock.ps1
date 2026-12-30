#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of O1's other half (D138; card #0342; story #0348, E1.2-T01-S03): a provisioning
# run, which holds its host's provision.lock for its life, still starts its own stopped host. `up` tries
# the lock before it starts a stopped host and refuses when it is held, but the try is in the two `up`s
# and never in the shared start-and-wait step, since a run's own start (provision, step 5) runs there
# under the lock the run holds (the architect's sweep before v1.2-T01, 2026-12-03). A build that tried
# the lock in the shared step would refuse the run's own start and fail this check.
#
# What it does: it runs `provision -Host agentspace` in a throwaway home with the stand-ins of
# conformance/operator/host-provision-common.ps1, for a `ready` host whose stack exists and whose
# instance the stand-in `aws` first answers `stopped` and then `running`. It checks that the run exits 0,
# that the stand-in saw `ec2 start-instances` once, with provision.lock held at that call, and that the
# log says `start done` and `run done` and never `run failed`.
#
# SAFETY. See test-unmet-host-provision.ps1: the harness's isolation, the AWS gate, made-up instance IDs,
# stand-ins for `aws`, `ssh`, `scp` and `go`. A failure reason never quotes the program's output.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-provision-start-under-lock.ps1
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#provision'

Invoke-HpInHome -Name "${sec}: a provisioning run starts its own stopped host under the lock it holds" -Body {
  param($h, $s)
  $aws = Get-HpHostAws -Project 'agentspace' -Id $script:HpHostId -Exists
  # The first answer is that of the read before the deploy (D252 A6), and the next two are the start step's.
  $aws['ec2 describe-instances'] = @((New-HpDescribe 'stopped'), (New-HpDescribe 'stopped'), (New-HpDescribe 'running'))
  Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @(New-HpRecord 'agentspace' 'ready' $script:HpHostId))
  Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = $aws; rules = @() }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
  $calls = @(Get-HpCalls $s)
  $log = Read-HpLog $h 'agentspace'
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if ($r.Stderr -cmatch 'is under way; the host was not started') { $p.Add('The run''s own start was refused with the held-lock message') }
  $starts = @($calls | Where-Object { $_['kind'] -ceq 'aws' -and (($_['a'] | Select-Object -First 2) -join ' ') -ceq 'ec2 start-instances' })
  if ($starts.Count -ne 1) { $p.Add("ec2 start-instances was called $($starts.Count) times, not once") }
  elseif ($starts[0]['lockHeld'] -ne $true) { $p.Add('provision.lock was not held at the start, so the run did not hold it') }
  if (@($log.Lines | Where-Object { $_.Step -ceq 'start' -and $_.Outcome -ceq 'done' }).Count -ne 1) { $p.Add("The log has no single 'start done' line (its lines are: $(Get-HpLogShape $log))") }
  if (@($log.Lines | Where-Object { $_.Step -ceq 'run' -and $_.Outcome -ceq 'failed' }).Count -gt 0) { $p.Add('The log says run failed') }
  if (@($log.Lines | Where-Object { $_.Step -ceq 'run' -and $_.Outcome -ceq 'done' }).Count -ne 1) { $p.Add('The log has no single run done line') }
  Write-HpProblems "${sec}: a provisioning run starts its own stopped host under the lock it holds: exit 0, ec2 start-instances once with provision.lock held, start done and run done in the log (D138, O1)" $p
}
Exit-ConformanceRun
