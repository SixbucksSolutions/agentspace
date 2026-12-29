#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of how Codex's rules on a Linux host are brought up to date (docs/operator.md, sync; D197 R1 to R3):
# E1.14-T02-S01 (#0530), and #0652 (E1.19-T02-S01), which made it the host script's own `rules` step. It is run through
# the test seam, in throwaway homes, with the stand-ins of host-provision-common.ps1.
#
# EXPECTED TO FAIL AGAINST A BUILD BEFORE #0652, whose `sync` makes an ssh of its own for it. A build of the story MUST
# pass every result line.
#
# The laptop makes no ssh of its own for Codex, in a `sync` or a provisioning run: the host's script runs
# `agentspace-codex-rules` in its `rules` step, which every `sync`'s archive asks for, and gives what came of it as a
# `warning` line. The laptop logs that line in a provisioning run and prints none. A windows/amd64 host's `rules` step
# copies CLAUDE.md alone (W7). What the program on the host does is box/tests/test_agentspace_codex_rules.py's, and the
# step itself is box/tests/test_agentspace_setup.py's.
#
# Cases, with every plant each one fails under:
#   1. A `sync` of a Linux host with a rules warning: its archive asks for `rules`, no ssh names the program, the
#      laptop prints no line about it, exit 0 (ya16).
#   2. A provisioning run whose rules step warns: the warning is logged once as `setup warning reason=...`, not printed
#      by the laptop, the host recorded ready (tw16, tw19).
#   3. A windows/amd64 host's `sync` asks for `rules` and makes no ssh that names the program (ya16).
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes every AWS
# credential. Before any program that can reach AWS starts, the check confirms under the same environment that
# `aws sts get-caller-identity` fails for every AWS CLI the operator can run, and reports SKIPPED, running nothing, if it
# does not. Every program the operator can start is a stand-in. Every instance ID is made up, and a failure reason never
# quotes a program's output.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-codex-rules.ps1
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$sy = 'operator.md#sync'
$pv = 'operator.md#provision'
$hostId = $script:HpHostId
$win = 'windows/amd64'
$setupRulesWarning = 'Codex''s rules on the instance could not be brought up to date; the set-up goes on without them.'

# The ssh calls whose arguments, decoded for a Windows host's, hold the program's name.
function Get-RulesCalls($Calls) {
  @($Calls | Where-Object {
      if ($_['kind'] -ne 'ssh') { return $false }
      $t = @($_['a']) -join ' '
      $m = [regex]::Match($t, '-EncodedCommand ([A-Za-z0-9+/]+)')
      if ($m.Success) { $t += ' ' + [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($m.Groups[1].Value)) }
      $t.Contains('agentspace-codex-rules') })
}

# ---- 1. A sync of a linux host ----
Invoke-HpInHome -Name "${sy}: sync of a linux host and Codex's rules" -Body {
  param($h, $s)
  Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @((New-HpRecord 'agentspace' 'ready' $hostId '2026-01-01T00:00:00Z')))
  New-HpClaudeMd $h
  Set-HpScenario -H $h -S $s -Scenario @{ aws = @{ 'ec2 describe-instances' = @((New-HpDescribe)) }; setup = @(@{ lines = @(Get-HpSetupLines -Kind sync -Warn @{ rules = @($setupRulesWarning) }) }) }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('sync', '-Host', 'agentspace')
  $calls = @(Get-HpCalls $s)
  $lines = Get-HpLines $r.Stderr
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if (@(Get-RulesCalls $calls).Count -ne 0) { $p.Add('An ssh names agentspace-codex-rules') }
  $bytes = @(Get-HpSentBytes $s $calls)
  if ($bytes.Count -ne 1 -or (Get-HpArchiveSteps $bytes[0]) -cnotcontains 'rules') { $p.Add('The one archive sync sent does not ask for the step rules') }
  if (@($lines | Where-Object { $_.Contains($setupRulesWarning) }).Count -ne 0) { $p.Add('The laptop printed the warning of the host''s line') }
  Write-HpProblems "${sy}: a Linux host's sync asks its script for the rules step, makes no ssh for Codex, prints no line about a warning of that step and exits 0 (W2, W9; plants ya12-sync-no-rules, ya16-sync-prints-warning)" $p
}

# ---- 2. A provisioning run ----
Invoke-HpInHome -Name "${pv}: a set-up whose rules step warns" -Body {
  param($h, $s)
  Initialize-HpHome -H $h
  New-HpClaudeMd $h
  New-HpFakeLocalswim -H $h | Out-Null
  $aws = Get-HpHostAws -Project 'agentspace' -Id $hostId
  Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = $aws; setup = @(@{ lines = @(Get-HpSetupLines -Warn @{ rules = @($setupRulesWarning) }) }) }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
  $calls = @(Get-HpCalls $s)
  $lines = Get-HpLines $r.Stderr
  $log = Read-HpLog $h 'agentspace'
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if (@(Get-RulesCalls $calls).Count -ne 0) { $p.Add('An ssh names agentspace-codex-rules') }
  $shape = $script:HpRunHead.Replace('setup part name=rules', 'setup warning,setup part name=rules') + ',place done placed=0,run done'
  if ((Get-HpLogShape $log) -cne $shape) { $p.Add("The log's lines are not: $shape") }
  $sw = @($log.Lines | Where-Object { $_.Step -ceq 'setup' -and $_.Outcome -ceq 'warning' })
  if ($sw.Count -ne 1 -or $sw[0].Rest -cne " reason=$setupRulesWarning") { $p.Add('There is not one setup warning line whose reason is the host''s warning') }
  if (@($lines | Where-Object { $_.Contains($setupRulesWarning) }).Count -ne 0) { $p.Add('The laptop printed the warning of the host''s line, which the run only logs') }
  $rec = Get-HpRecord $h 'agentspace'
  if ($null -eq $rec -or $rec['state'] -cne 'ready' -or $rec['instance_id'] -cne $hostId) { $p.Add('The host is not recorded ready with its instance ID') }
  Write-HpProblems "${pv}: a linux host's provisioning run makes no ssh for Codex, logs the warning of the set-up's rules step once as setup warning reason=<it> and does not print that line itself, and records the host ready, exit 0 (plants tw16-lines-printed, tw19-warning-dropped)" $p
}

# ---- 3. A Windows host ----
Invoke-HpInHome -Name "${sy}: a windows/amd64 host and Codex's rules" -Body {
  param($h, $s)
  $record = '{"project":"agentspace","platform":"windows/amd64","stack":"agentspace-windows-amd64-host-agentspace","state":"ready","instance_id":"' + $hostId + '","instance_type":"m8a.4xlarge","last_attempt_at":"2026-01-01T00:00:00Z"}'
  Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($record))
  New-HpClaudeMd $h
  Set-HpScenario -H $h -S $s -Scenario @{ aws = @{ 'ec2 describe-instances' = @((New-HpDescribe)) }; zone = $script:HpWindowsZone; setup = @(@{ lines = @(Get-HpSetupLines -Platform $win -Kind sync) }) }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('sync', '-Host', 'agentspace', '-Platform', $win) -Extra @{ AGENTSPACE_TIMEZONE = $script:HpWindowsZone }
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if (@(Get-RulesCalls $calls).Count -ne 0) { $p.Add('An ssh of a windows/amd64 host names agentspace-codex-rules') }
  $bytes = @(Get-HpSentBytes $s $calls -Platform $win)
  if ($bytes.Count -ne 1 -or (Get-HpArchiveSteps $bytes[0]) -cnotcontains 'rules') { $p.Add('The one archive sync sent does not ask for the step rules') }
  Write-HpProblems "${sy}: a windows/amd64 host's sync asks for the rules step, which copies CLAUDE.md alone, and makes no ssh for Codex (W2, W7; plant ya16-sync-prints-warning)" $p
}

Exit-ConformanceRun
