#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the note a provisioning run leaves when the creation it was to make is refused because the
# region for new hosts has no network (E1.20-T01-S02, #0679; D252 A4; docs/operator.md, provision; docs/state.md,
# "The provisioning run's refused note"), run through the test seam (docs/operator.md, "The test seam"). The note is
# `run-refused` in the host's folder: the run's UTC time, a space, `This host's setup failed: no-network <region>.`
# and one line feed.
#
# A region has no network when regions.json's current one lists none, and it is not us-east-2, or when it is
# us-east-2 and there is no stack-parameters.json either, since then nothing names one. The person's message, the exit
# code and the order of the calls are as before.
#
# What it shows: a current region of us-east-1 with no network listed; us-east-2 with no network listed and no
# stack-parameters.json; and, with a network listed for the current region, a run that fails at its deploy, whose
# note is still of deploy. A build before #0679 fails the note of the first two. The plants are in
# docs/conformance.md, "E1.20-T01-S02's cases and plants".
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes every
# AWS credential. Before any program that can reach AWS starts, the check confirms under the same environment that
# `aws sts get-caller-identity` fails for every AWS CLI the operator can run, and reports SKIPPED, running nothing,
# if it does not. Every program under test reaches only the stand-ins. Every write and delete is at a path the
# harness's assert checked. A failure reason never quotes a program's output or a note's text, and every ID is made up.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-run-note-no-network.ps1 [-Case <wildcard>]
param(
  [string]$Case = '*'
)
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$pv = 'operator.md#provision'
$oldTime = '2026-01-01T00:00:00Z'
$leaseId = '11111111-1111-4111-8111-111111111111'
function Get-Selected([string]$Name) { $Name -like $Case }
# The message of a region with no network, of a person's deploy and of a run (operator.md, "Where a new host goes").
function Get-NnMessage([string]$Region) { "agentspace: Region '$Region' has no network; run 'agentspace-operator network -Region $Region' first." }

function Get-NnNotePath($H) { Join-Path (Get-HpHostFolder $H 'agentspace') 'run-refused' }
# The note is there and is, byte for byte, the one line of $Word with a time of the run from $From to $To.
function Add-NnNoteProblems($P, $H, [string]$Word, [DateTime]$From, [DateTime]$To) {
  $f = Get-NnNotePath $H
  if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { $P.Add("No note is in the host's folder, not one of $Word"); return }
  $bytes = [IO.File]::ReadAllBytes($f)
  $text = [Text.Encoding]::UTF8.GetString($bytes)
  $time = if ($text.Length -ge 20) { $text.Substring(0, 20) } else { '' }
  if ($time -cnotmatch $script:HpTimeForm) { $P.Add('The note does not start with a UTC time'); return }
  if (-not (Test-HpSameBytes $bytes ([Text.UTF8Encoding]::new($false).GetBytes("$time This host's setup failed: $Word.`n")))) { $P.Add("The note is not, byte for byte, the time, a space, the sentence of $Word and one line feed") }
  if (-not (Test-HpTimeBetween $time $From $To)) { $P.Add('The note''s time is not the run''s') }
}

# regions.json in its form (docs/state.md, The regions file), with -Current and, when -Listed, one network for it.
function Set-NnRegions($H, [string]$Current, [switch]$Listed) {
  $networks = @()
  if ($Listed) {
    $subnet = 'subnet-' + ('0b' * 8) + 'a'
    $networks = @([ordered]@{ region = $Current; vpc = 'vpc-' + ('0a' * 8) + '1'; subnets = @([ordered]@{ zone = "${Current}a"; subnet = $subnet }) })
  }
  $doc = [ordered]@{ version = 0; current = $Current; networks = $networks }
  Write-HpFile -H $H -Path (Join-Path $H.UserProfile '.agentspace\regions.json') -Text ((ConvertTo-Json -Compress -Depth 8 -InputObject $doc) + "`n")
}
# A home with the host `agentspace` as a record being made, one pending lease, no stack, and the answers of $Aws in
# place of the healthy ones.
function Initialize-NnHome($H, $S, [hashtable]$Aws = @{}) {
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @((New-HpRecord 'agentspace' 'creating' '' $oldTime)))
  Set-HpLeases $H @((New-HpLeaseRecord -Id $leaseId))
  $answers = Get-HpHostAws -Project 'agentspace' -Id $script:HpHostId
  foreach ($k in $Aws.Keys) { $answers[$k] = $Aws[$k] }
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{ aws = $answers; rules = @() }
}
function Invoke-NnProvision($H, $S) { Invoke-HpOperator -H $H -S $S -Arguments @('provision', '-Host', 'agentspace') -Timeout 180 }

# A run that is refused: exit 1, today's message last on stderr, the note of no-network, no deploy, and the lease
# state file as it was.
function Add-NnRefusedProblems($P, $H, $S, [string]$Region) {
  $leases = Get-HpFileBytes (Get-HpLeasesFile $H)
  $t0 = [DateTime]::UtcNow
  $r = Invoke-NnProvision $H $S
  $t1 = [DateTime]::UtcNow
  Add-HpRunProblems $P $r 1
  $lines = Get-HpLines $r.Stderr
  if ($lines.Count -eq 0 -or $lines[-1] -cne (Get-NnMessage $Region)) { $P.Add('The last line of stderr is not the message of a region with no network') }
  Add-NnNoteProblems $P $H "no-network $Region" $t0 $t1
  if (@(Get-HpCalls $S | Where-Object { $_['kind'] -eq 'aws' -and $_['a'][0] -ceq 'cloudformation' -and $_['a'][1] -ceq 'deploy' }).Count -ne 0) { $P.Add('A cloudformation deploy was made') }
  if (-not (Test-HpSameBytes (Get-HpFileBytes (Get-HpLeasesFile $H)) $leases)) { $P.Add('The lease state file was written') }
}

if (Get-Selected 'other-region') {
  $name = "${pv}: With current us-east-1 and no network listed for it, a provisioning run fails as before and leaves the note of no-network us-east-1 (plant ta10-no-network-noted-as-deploy)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-NnHome $h $s
    Set-NnRegions $h 'us-east-1'
    $p = New-HpProblems
    Add-NnRefusedProblems $p $h $s 'us-east-1'
    Write-HpProblems $name $p
  }
}

# The message of us-east-2 with nothing that names a network is the missing stack-parameters.json's, whose path the
# throwaway home holds, so the last line is not compared: the note, the exit and the calls are.
if (Get-Selected 'default-region') {
  $name = "${pv}: With current us-east-2, no network listed and no stack-parameters.json, a provisioning run fails as before and leaves the note of no-network us-east-2 (plant ta10-no-network-noted-as-deploy)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-NnHome $h $s
    Set-NnRegions $h 'us-east-2'
    Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $h.UserProfile '.agentspace\stack-parameters.json')) -Force
    $p = New-HpProblems
    $leases = Get-HpFileBytes (Get-HpLeasesFile $h)
    $t0 = [DateTime]::UtcNow
    $r = Invoke-NnProvision $h $s
    $t1 = [DateTime]::UtcNow
    Add-HpRunProblems $p $r 1
    $lines = Get-HpLines $r.Stderr
    if ($lines.Count -eq 0 -or $lines[-1] -cnotmatch '\Aagentspace: .*stack-parameters\.json') { $p.Add('The last line of stderr does not name stack-parameters.json') }
    Add-NnNoteProblems $p $h 'no-network us-east-2' $t0 $t1
    if (@(Get-HpCalls $s | Where-Object { $_['kind'] -eq 'aws' -and $_['a'][0] -ceq 'cloudformation' -and $_['a'][1] -ceq 'deploy' }).Count -ne 0) { $p.Add('A cloudformation deploy was made') }
    if (-not (Test-HpSameBytes (Get-HpFileBytes (Get-HpLeasesFile $h)) $leases)) { $p.Add('The lease state file was written') }
    Write-HpProblems $name $p
  }
}

if (Get-Selected 'network-listed') {
  $name = "${pv}: With a network listed for the current region, a run whose deploy fails leaves the note of deploy, as before (no plant: a region with a network is not refused)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    # Every size of the ladder in the one zone, so that the zone is a candidate.
    $offered = @(foreach ($f in 'c9g', 'm9g', 'r9g') { foreach ($z in 'large', 'xlarge', '2xlarge', '4xlarge', '8xlarge', '16xlarge') { [ordered]@{ InstanceType = "$f.$z"; LocationType = 'availability-zone'; Location = 'us-east-1a' } } })
    Initialize-NnHome $h $s -Aws @{
      'ec2 describe-instance-type-offerings' = @((New-HpStep (ConvertTo-Json -Compress -Depth 6 -InputObject ([ordered]@{ InstanceTypeOfferings = $offered }))))
      'ec2 describe-instances' = @((New-HpStep '{"Reservations":[]}'))
      'cloudformation deploy' = @((New-HpStep '' 'An error occurred (ValidationError) when calling the CreateChangeSet operation: conformance-marker' 255))
    }
    Set-NnRegions $h 'us-east-1' -Listed
    $p = New-HpProblems
    $t0 = [DateTime]::UtcNow
    $r = Invoke-NnProvision $h $s
    $t1 = [DateTime]::UtcNow
    Add-HpRunProblems $p $r 1
    Add-NnNoteProblems $p $h 'deploy' $t0 $t1
    if (@(Get-HpCalls $s | Where-Object { $_['kind'] -eq 'aws' -and $_['a'][0] -ceq 'cloudformation' -and $_['a'][1] -ceq 'deploy' }).Count -lt 1) { $p.Add('No cloudformation deploy was made, so this case did not show what it is about') }
    Write-HpProblems $name $p
  }
}

Exit-ConformanceRun
