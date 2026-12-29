#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the warnings of a host's install in a provisioning run (docs/operator.md, "provision", step 7,
# "The provisioning run's log" and "The test seam"; docs/decisions.md, D138 S1, "Ruled a third time for #0350", and
# D244 B3).
#
#   - A host, Linux or Windows, sends them on the set-up's own connection, as `warning <text>` lines (#0647, #0652).
#     Each MUST be logged as `<time> setup warning reason=<text>` in the order given, before the step's last line,
#     `setup done` or `setup failed`, a control character written `?`, none lost, and none printed. No file is copied
#     back.
#
# EXPECTED TO FAIL AGAINST A BUILD BEFORE #0652, which copies a Windows host's warnings file back after a resync. A
# build that holds the story MUST pass every result line.
#
# What it does: each case makes its own throwaway home (the harness's, with a throwaway CA) and runs
# `provision -Host agentspace` whole through the test seam, with the stand-ins of
# conformance/operator/host-provision-common.ps1: an `aws` whose answers are the healthy ones (a host launched
# long ago and patched), and an `ssh` and an `scp` that record their arguments. The stand-in set-up writes the lines the
# case gives. The home holds a CLAUDE.md and a fake localswim receipt, and no `go` is on PATH, so that nothing is
# built. `ssh-keygen` has no seam (operator.md, Q30): the operator runs the real one against the throwaway CA.
#
# Cases (-Case takes a wildcard on these names; the default runs every case):
#   setup (a linux host's warnings, for a new host and for a ready one), setup-masked (control characters and many
#   warnings), setup-failed (warnings of a set-up that fails), windows (a Windows host's warnings).
#
# NOT COVERED, with its reason:
#   - What `install.sh`, `install.ps1`, `setup.sh` and `setup.ps1` write and send, and that a write failure never
#     changes an exit status: the story's own tests of box\ show it, and no stand-in shows a real host.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes
# every AWS credential. Before any program that can reach AWS starts, the check confirms under the same
# environment that `aws sts get-caller-identity` fails for every AWS CLI the operator can run, and reports
# SKIPPED, running nothing, if it does not. Every program the operator can start is a stand-in through
# AGENTSPACE_AWS_CMD, AGENTSPACE_SSH_CMD and AGENTSPACE_SCP_CMD. A failure reason never quotes a program's
# output or a line of the copy, and the instance IDs are made up.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-resync-warnings.ps1 [-Case <wildcard>]
param(
  [string]$Case = '*'
)
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$pv = 'operator.md#provision'
$hostId = $script:HpHostId
$swId = $script:HpBoxId
function Get-Selected([string]$Name) { $Name -like $Case }
# The log's lines of one step and outcome, each its text after ` reason=`, or the whole raw line when it has none.
function Get-RwReasons($Log, [string]$Step) {
  @($Log.Lines | Where-Object { $_.Step -ceq $Step -and $_.Outcome -ceq 'warning' } | ForEach-Object { if ($_.Rest.StartsWith(' reason=', [StringComparison]::Ordinal)) { $_.Rest.Substring(8) } else { $_.Raw } })
}

# ---- A linux host's set-up -------------------------------------------------------------------------------------
# Runs `provision -Host agentspace` once on a linux host, new or ready, whose set-up writes $Lines.
function Invoke-RwSetup {
  param($H, $S, [bool]$Ready, [string[]]$Lines)
  $records = @()
  if ($Ready) { $records = @((New-HpRecord 'agentspace' 'ready' $hostId '2026-01-01T00:00:00Z')) }
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $swId -Records $records)
  New-HpClaudeMd $H
  New-HpFakeLocalswim -H $H | Out-Null
  $aws = Get-HpHostAws -Project 'agentspace' -Id $hostId -Exists:$Ready
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{ aws = $aws; setup = @(@{ lines = $Lines }) }
  $r = Invoke-HpOperator -H $H -S $S -Arguments @('provision', '-Host', 'agentspace')
  [pscustomobject]@{ Run = $r; Calls = @(Get-HpCalls $S); Lines = (Get-HpLines $r.Stderr); Log = (Read-HpLog $H 'agentspace') }
}
$setupHead = 'run begun,deploy done,start done,'
$setupTail = ',record done,place done placed=0,run done'

$w1 = 'The swap file was not made: the root filesystem has no room for it.'
$w2 = 'A second made-up warning of the install.'
$w3 = 'A made-up warning of the swap step, which comes after the bootstrap.'
$w4 = '~/.codex/AGENTS.md on the instance is not agentspace''s, so it was left alone and Codex does not get the global rules there.'
if (Get-Selected 'setup') {
  foreach ($ready in $false, $true) {
    $label = if ($ready) { 'a host that was ready' } else { 'a new host' }
    Invoke-HpInHome -Name "${pv}: a set-up's warnings, $label" -Body {
      param($h, $s)
      $res = Invoke-RwSetup $h $s -Ready $ready -Lines @(Get-HpSetupLines -Warn @{ install = @($w1, $w2); swap = @($w3); rules = @($w4) })
      $p = New-HpProblems
      Add-HpRunProblems $p $res.Run 0
      $want = $setupHead + 'setup begun,setup warning,setup warning,setup part name=install,setup part name=patch,setup part name=bootstrap,setup warning,setup part name=swap,setup warning,setup part name=rules,setup done' + $setupTail
      if ((Get-HpLogShape $res.Log) -cne $want) { $p.Add("The log's lines are not: $want (they are: $(Get-HpLogShape $res.Log))") }
      $got = @(Get-RwReasons $res.Log 'setup')
      if (($got -join "`n") -cne (@($w1, $w2, $w3, $w4) -join "`n")) { $p.Add("The setup warnings' reasons are not the host's four, in order ($($got.Count) reasons)") }
      if (@($res.Calls | Where-Object { $_['kind'] -ceq 'scp' }).Count -gt 0) { $p.Add('An scp was made: a linux host''s warnings come on the set-up''s connection') }
      if (@($res.Lines | Where-Object { $_.Contains($w1) -or $_.Contains($w3) }).Count -gt 0) { $p.Add('A warning of the host''s was printed') }
      $fin = Get-HpRecord $h 'agentspace'
      if ($null -eq $fin -or $fin['state'] -cne 'ready' -or $fin['instance_id'] -cne $hostId) { $p.Add('The host is not recorded ready with its instance ID') }
      Write-HpProblems "${pv}: a linux set-up's warnings are logged as setup warning reason=<text>, in order, before the step's line that follows them and before setup done, nothing printed and no copy made, for $label (step 7; #0647; D138 S1; plant tw19-warning-dropped)" $p
    }
  }
}
if (Get-Selected 'setup-masked') {
  Invoke-HpInHome -Name "${pv}: warnings with control characters, and many" -Body {
    param($h, $s)
    $odd = "A warning with an escape $([char]27)[31mred$([char]27)[0m and a tab$([char]9)in it."
    $want1 = 'A warning with an escape ?[31mred?[0m and a tab?in it.'
    $many = @(1..40 | ForEach-Object { "Made-up warning number $_." })
    $res = Invoke-RwSetup $h $s -Ready $true -Lines @(Get-HpSetupLines -Warn @{ install = (@($odd) + $many) })
    $p = New-HpProblems
    Add-HpRunProblems $p $res.Run 0
    $got = @(Get-RwReasons $res.Log 'setup')
    if ($got.Count -ne 41) { $p.Add("There are $($got.Count) setup warnings, not 41: none may be lost") }
    else {
      if ($got[0] -cne $want1) { $p.Add('A control character was not written ? in the reason') }
      if ((@($got | Select-Object -Skip 1) -join "`n") -cne ($many -join "`n")) { $p.Add('The warnings are not all there in the host''s order') }
    }
    $bytes = [byte[]]$res.Log.Bytes
    if ($null -eq $bytes -or [Array]::IndexOf($bytes, [byte]27) -ge 0 -or [Array]::IndexOf($bytes, [byte]9) -ge 0) { $p.Add('The log holds an escape or a tab byte, or there is no log') }
    if ($res.Run.Stderr.Contains([string][char]27)) { $p.Add('Stderr holds an escape character of the host''s') }
    Write-HpProblems "${pv}: a warning's control characters are written ? in the log, forty warnings are all logged in order, and none of the host's bytes reaches the terminal (step 7; #0647; no plant: the log's line is masked a second time as every reason is)" $p
  }
}
if (Get-Selected 'setup-failed') {
  Invoke-HpInHome -Name "${pv}: the warnings of a set-up that fails" -Body {
    param($h, $s)
    $res = Invoke-RwSetup $h $s -Ready $false -Lines @(Get-HpSetupLines -Warn @{ install = @($w1) } -FailAt 'bootstrap')
    $p = New-HpProblems
    Add-HpRunProblems $p $res.Run 1
    $want = $setupHead + 'setup begun,setup warning,setup part name=install,setup part name=patch,setup failed'
    if ((Get-HpLogShape $res.Log) -cne $want) { $p.Add("The log's lines are not: $want (they are: $(Get-HpLogShape $res.Log))") }
    if ((@(Get-RwReasons $res.Log 'setup') -join "`n") -cne $w1) { $p.Add('The warning given before the failure was lost') }
    Write-HpProblems "${pv}: a set-up that fails keeps the warnings given before it, logged before setup failed (step 7; #0647; plant tw19-warning-dropped)" $p
  }
}

if (Get-Selected 'windows') {
  Invoke-HpInHome -Name "${pv}: a windows host's set-up warnings" -Body {
    param($h, $s)
    $record = '{"project":"agentspace","platform":"windows/amd64","stack":"agentspace-windows-amd64-host-agentspace","state":"ready","instance_id":"' + $hostId + '","instance_type":"m8a.4xlarge","last_attempt_at":"2026-01-01T00:00:00Z"}'
    Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $swId -Records @($record))
    New-HpClaudeMd $h
    New-HpFakeLocalswim -H $h | Out-Null
    $aws = Get-HpHostAws -Project 'agentspace' -Id $hostId -Exists
    $aws['cloudformation describe-stacks'] = @((New-HpStack 'agentspace-windows-amd64-host-agentspace' 'UPDATE_COMPLETE' $hostId 'm8a.4xlarge'))
    $lines = @(Get-HpSetupLines -Platform 'windows/amd64' -Warn @{ install = @($w1); tools = @($w2) })
    Set-HpScenario -H $h -S $s -LockProject 'agentspace.windows-amd64' -Scenario @{ aws = $aws; zone = $script:HpWindowsZone; setup = @(@{ lines = $lines }) }
    $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace', '-Platform', 'windows/amd64') -Extra @{ AGENTSPACE_TIMEZONE = $script:HpWindowsZone }
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h 'agentspace.windows-amd64'
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    $got = @(Get-RwReasons $log 'setup')
    if (($got -join "`n") -cne (@($w1, $w2) -join "`n")) { $p.Add("The setup warnings' reasons are not the host's two, in order ($($got.Count) reasons)") }
    if (@($calls | Where-Object { $_['class'] -ceq 'download' }).Count -gt 0) { $p.Add('A file was copied back: a windows host''s warnings come on the set-up''s connection') }
    if (@($log.Lines | Where-Object { $_.Step -ceq 'resync' }).Count -gt 0) { $p.Add('The log holds a resync line') }
    Write-HpProblems "${pv}: a windows/amd64 set-up's warnings are logged as setup warning reason=<text>, in order, with no file copied back and no resync (step 7; #0652; plant tw19-warning-dropped)" $p
  }
}

Exit-ConformanceRun
