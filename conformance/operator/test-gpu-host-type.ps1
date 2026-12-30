#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the instance type a provisioning run gives a host when leases wait for a GPU, and from #0574 for
# a class (D206 G4c)
# and from #0575 the size 4xl (D206 G4d), and from #0594 a size as a minimum and class r (D206 G4f)
# (docs/driver.md, "Sizes and instance types", its GPU types, and "On a `ready` host"; docs/operator.md,
# provision, step 4), run through the test seam. D206 G4 and G5 (E1.15-T01-S02, card #0545). Its sibling,
# test-gpu-host-zone.ps1, shows which zone takes such a host.
#
# What it does: each case makes its own throwaway home with the stand-ins of
# host-provision-common.ps1 and gpu-host-common.ps1, seeds the project `agentspace`'s `windows/amd64` host
# record (`ready`) and a lease state file, and runs `provision`. The stand-in `aws` answers that the stack
# exists, gives the two zone reads an update at a GPU type makes a zone that offers everything, and
# **refuses the `cloudformation deploy`**, so the run ends there, with exit 1. A result reads the type
# from that call's `InstanceType=` parameter. The stand-in `ssh` and `scp` answer nothing and no run here
# reaches them.
#
# Each result's name ends in `(plants gp<k>-<name>, ...)`, naming each plant of
# conformance/operator/plants/patches that it MUST fail under (#0574's are the `ct` plants, #0575's the `xt` ones and #0594's the `rt` ones), or in `(no plant: <why>)`. `ds03`, of
# conformance/new-host/plants, fails every result here, and no tag names it (docs/conformance.md,
# "v1.15-T01-S02's cases and plants").
#
# SAFETY. See host-provision-common.ps1: the harness's isolation, the AWS gate, stand-ins for `aws`, `ssh`,
# `scp` and `go`. Every ID is made up. No real hosts.json or leases.json is read or written: each is the
# throwaway home's own. A failure reason never quotes the program's output, an ID or a path: it names the
# instance types, the counts and what differs.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-gpu-host-type.ps1
. (Join-Path $PSScriptRoot 'gpu-host-common.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'driver.md#sizes-and-instance-types'

# One run over a `ready` Windows host of -Have with -Leases waiting: the one `cloudformation deploy` MUST pass
# InstanceType=<-Want>, or no parameter for ''. With -NoReads it MUST make no zone read.
function Test-GpType {
  param(
    [Parameter(Mandatory)][string]$Case, [Parameter(Mandatory)]$Leases, [Parameter(Mandatory)][AllowEmptyString()][string]$Want,
    [string]$Have = 'm8a.4xlarge', [switch]$NoReads
  )
  Invoke-HpInHome -Name $Case -Body {
    param($h, $s)
    Initialize-Gp -H $h -S $s -Record (New-GpRecord -Type $Have) -Leases $Leases -Aws (Get-GpExisting -Type $Have)
    $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $run 1
    Add-GpTypeProblem $p $calls $Want
    if ($NoReads -and @(Get-GpZoneReads $calls).Count -ne 0) { $p.Add("A zone read was made; the calls: $(Get-GpNames $calls)") }
    Write-HpProblems $Case $p
  }
}

# ---- The table: one lease of each model at each size that has a GPU type ----
$sizes = $script:GpSizes
for ($i = 0; $i -lt $sizes.Count; $i++) {
  $size = $sizes[$i]
  $plant = switch -CaseSensitive ($size) {
    '2xl' { '(plants gp1-2xl-gets-xl-type)' }
    '4xl' { '(plants gp1-2xl-gets-xl-type, xt7-gpu-4xl-gets-8xlarge)' }
    default { '(no plant: gp1 faults what meets a GPU lease at 2xl and 4xl and xt7 the table at 4xl, and each other cell of the table is the implementer''s unit test)' }
  }
  Test-GpType -Case "A: ${sec}: a lease of size $size asking l4 makes the host $($script:GpL4[$i]) $plant" `
    -Leases @((New-GpLease -N '1' -Size $size -Gpu 'l4')) -Want $script:GpL4[$i]
  Test-GpType -Case "B: ${sec}: a lease of size $size asking l40s makes the host $($script:GpL40s[$i]) $plant" `
    -Leases @((New-GpLease -N '1' -Size $size -Gpu 'l40s')) -Want $script:GpL40s[$i]
}

# ---- Several leases waiting ----
Test-GpType -Case "C: ${sec}: a plain lease at 2xl beside an l4 lease at xl: the l4 model at the larger size, g6.8xlarge (plants gp5-plain-size-not-counted, gp6-smallest-size-wins)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size 'xl' -Gpu 'l4' -Created '2026-11-21T00:00:02Z')) -Want 'g6.8xlarge'
Test-GpType -Case "D: ${sec}: a plain lease at xl beside an l4 lease at 2xl: the l4 lease's larger size wins, g6.8xlarge (plants gp1-2xl-gets-xl-type, gp6-smallest-size-wins)" `
  -Leases @((New-GpLease -N '1' -Size 'xl' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size '2xl' -Gpu 'l4' -Created '2026-11-21T00:00:02Z')) -Want 'g6.8xlarge'
Test-GpType -Case "E: ${sec}: two models waiting: the oldest GPU lease by created_at, l4 at xl, wins though it is later in the file, and the l40s lease's larger size does not count, g6.4xlarge (plants gp2-newest-model-wins, gp4-other-model-sizes)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Gpu 'l40s' -Created '2026-11-21T00:00:09Z'), (New-GpLease -N '2' -Size 'xl' -Gpu 'l4' -Created '2026-11-21T00:00:02Z')) -Want 'g6.4xlarge'
Test-GpType -Case "F: ${sec}: two models made at the same time: the file's order decides, l40s first, g6e.4xlarge (plants gp2-newest-model-wins, gp3-tie-by-model-name)" `
  -Leases @((New-GpLease -N '1' -Size 'xl' -Gpu 'l40s'), (New-GpLease -N '2' -Size 'xl' -Gpu 'l4')) -Want 'g6e.4xlarge'
Test-GpType -Case "G: ${sec}: a plain Windows lease alone on a host recorded at g6.4xlarge: today's type, m8a.4xlarge, so the GPU host becomes a plain one, with no zone read (plants gp7-plain-lease-takes-l4, gp19-zone-reads-for-plain-types, rt3-most-memory-wins, rt9-larger-host-kept)" `
  -Leases @((New-GpLease -N '1' -Size 'xl')) -Have 'g6.4xlarge' -Want 'm8a.4xlarge' -NoReads
Test-GpType -Case "H: ${sec}: a live ready lease holds the host and an l4 lease at 2xl waits: no InstanceType is passed, and no zone read is made (plants gp8-held-host-resized)" `
  -Leases @((New-GpLease -N '1' -Size 'xl' -State 'ready'), (New-GpLease -N '2' -Size '2xl' -Gpu 'l4')) -Want '' -NoReads
Test-GpType -Case "I: ${sec}: an l4 lease at m, which no run could place, sets neither the model nor the size: the l40s lease at xl decides, g6e.4xlarge (plants gp9-unplaceable-lease-counts)" `
  -Leases @((New-GpLease -N '1' -Size 'm' -Gpu 'l4' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size 'xl' -Gpu 'l40s' -Created '2026-11-21T00:00:02Z')) -Want 'g6e.4xlarge'

# D206 G4b: a host of a type that the map does not hold, which no lease holds, is made the type the waiting lease asks.
foreach ($c in @(@{ Have = 'm8a.xlarge'; Gpu = ''; Want = 'm8a.4xlarge' }, @{ Have = 'm8a.large'; Gpu = ''; Want = 'm8a.4xlarge' }, @{ Have = 'g6.xlarge'; Gpu = 'l4'; Want = 'g6.4xlarge' })) {
  Test-GpType -Case "L: ${sec}: a host recorded at $($c.Have), which the map holds no more, with no live lease and a lease at xl$(if ($c.Gpu) { " asking $($c.Gpu)" }) waiting, is made $($c.Want) $(if ($c.Gpu) { '(no plant: the type a run asks comes from the waiting leases alone)' } else { '(plants gp7-plain-lease-takes-l4, rt3-most-memory-wins)' })" `
    -Leases @((New-GpLease -N '1' -Size 'xl' -Gpu $c.Gpu)) -Have $c.Have -Want $c.Want
}
# D249 W1: the smallest Windows host, an m8a.2xlarge of size l.
Test-GpType -Case "BC: ${sec}: a plain lease at l alone, on a host recorded at m8a.4xlarge with no live lease, makes it m8a.2xlarge (plants gp7-plain-lease-takes-l4, rt3-most-memory-wins, rt9-larger-host-kept)" `
  -Leases @((New-GpLease -N '1' -Size 'l')) -Want 'm8a.2xlarge'
Test-GpType -Case "BD: ${sec}: a host recorded at m8a.2xlarge, of size l, with no live lease and a lease at xl waiting, is made m8a.4xlarge (plants gp7-plain-lease-takes-l4, rt3-most-memory-wins)" `
  -Leases @((New-GpLease -N '1' -Size 'xl')) -Have 'm8a.2xlarge' -Want 'm8a.4xlarge'
Test-GpType -Case "BE: ${sec}: a class r lease at l alone makes the host r8a.2xlarge (plants ct3-class-type-not-listed, ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp7-plain-lease-takes-l4)" `
  -Leases @((New-GpLease -N '1' -Size 'l' -Class 'r')) -Want 'r8a.2xlarge'
Test-GpType -Case "BF: ${sec}: a plain lease at l beside an l4 lease at xl makes the host g6.4xlarge, which meets the plain one too (plants gp5-plain-size-not-counted, gp6-smallest-size-wins)" `
  -Leases @((New-GpLease -N '1' -Size 'l' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size 'xl' -Gpu 'l4' -Created '2026-11-21T00:00:02Z')) -Want 'g6.4xlarge'
Test-GpType -Case "M: ${sec}: a live ready lease holds a host recorded at m8a.xlarge, which the map holds no more, and a lease at xl waits: the run passes no type (plant gp8-held-host-resized)" `
  -Leases @((New-GpLease -N '1' -Size 'm' -State 'ready'), (New-GpLease -N '2' -Size 'xl')) -Have 'm8a.xlarge' -Want '' -NoReads

# ---- Leases that ask for a class, and sizes as minimums (D206 G4c, G4d, G4f; #0574, #0575, #0594) ----
# With no GPU lease waiting, the type is the smallest with no GPU, by vCPUs and then by GiB, that has at least the vCPUs
# and the GiB of the type each waiting lease asks for. No class asks for the size's own minimum: 16 vCPUs and 64 GiB, 32
# and 64, 64 and 128.
Test-GpType -Case "N: ${sec}: a class c lease at 2xl alone makes the host c8a.8xlarge (plants gp7-plain-lease-takes-l4, rt1-win-2xl-plain-m8a, rt3-most-memory-wins)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Class 'c' -Created '2026-11-21T00:00:01Z')) -Want 'c8a.8xlarge'
Test-GpType -Case "O: ${sec}: a class c lease at 2xl beside a plain lease at xl makes the host c8a.8xlarge (plants gp6-smallest-size-wins, gp7-plain-lease-takes-l4, rt1-win-2xl-plain-m8a, rt3-most-memory-wins)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Class 'c' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size 'xl' -Created '2026-11-21T00:00:02Z')) -Want 'c8a.8xlarge'
Test-GpType -Case "P: ${sec}: a class c lease at 2xl beside a plain lease at 2xl, which ask for the same type, makes the host c8a.8xlarge (plants gp7-plain-lease-takes-l4, rt1-win-2xl-plain-m8a, rt3-most-memory-wins)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Class 'c' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size '2xl' -Created '2026-11-21T00:00:02Z')) -Want 'c8a.8xlarge'
Test-GpType -Case "Q: ${sec}: a class c lease beside a class m lease at 2xl makes the host m8a.8xlarge (plants ct1-class-type-beside-plain-2xl, ct3-class-type-not-listed, ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp6-smallest-size-wins, gp7-plain-lease-takes-l4, rt3-most-memory-wins)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Class 'c' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size '2xl' -Class 'm' -Created '2026-11-21T00:00:02Z')) -Want 'm8a.8xlarge'
Test-GpType -Case "R: ${sec}: a class m lease at 2xl alone makes the host m8a.8xlarge (plants ct3-class-type-not-listed, ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp7-plain-lease-takes-l4, rt3-most-memory-wins)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Class 'm' -Created '2026-11-21T00:00:01Z')) -Want 'm8a.8xlarge'
Test-GpType -Case "S: ${sec}: a plain lease at 2xl alone, on a host recorded at m8a.8xlarge with no live lease, makes it c8a.8xlarge, though the larger type would hold the lease (plants gp7-plain-lease-takes-l4, rt1-win-2xl-plain-m8a, rt3-most-memory-wins, rt9-larger-host-kept)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Created '2026-11-21T00:00:01Z')) -Have 'm8a.8xlarge' -Want 'c8a.8xlarge'
Test-GpType -Case "T: ${sec}: a class c lease at 2xl beside an l4 lease at xl makes the host g6.8xlarge, the l4 model's smallest type that has the class lease's vCPUs and memory (plants gp5-plain-size-not-counted, gp6-smallest-size-wins)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Class 'c' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size 'xl' -Gpu 'l4' -Created '2026-11-21T00:00:02Z')) -Want 'g6.8xlarge'
Test-GpType -Case "U: ${sec}: a live ready lease holds the host and a class c lease waits: no InstanceType is passed, and no zone read is made (plant gp8-held-host-resized)" `
  -Leases @((New-GpLease -N '1' -Size 'xl' -State 'ready' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size '2xl' -Class 'c' -Created '2026-11-21T00:00:02Z')) -Want '' -NoReads
Test-GpType -Case "V: ${sec}: a class c lease at 2xl alone, on a host recorded at m8a.8xlarge with no live lease, makes it c8a.8xlarge: a run sizes such a host for what waits (plants gp7-plain-lease-takes-l4, rt1-win-2xl-plain-m8a, rt3-most-memory-wins, rt9-larger-host-kept)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Class 'c' -Created '2026-11-21T00:00:01Z')) -Have 'm8a.8xlarge' -Want 'c8a.8xlarge'

# The size 4xl.
Test-GpType -Case "W: ${sec}: a class c lease at 4xl alone makes the host c8a.16xlarge (plants gp7-plain-lease-takes-l4, rt3-most-memory-wins)" `
  -Leases @((New-GpLease -N '1' -Size '4xl' -Class 'c' -Created '2026-11-21T00:00:01Z')) -Want 'c8a.16xlarge'
Test-GpType -Case "X: ${sec}: a class c lease at 4xl beside a plain lease at 2xl makes the host c8a.16xlarge (plants gp6-smallest-size-wins, gp7-plain-lease-takes-l4, rt3-most-memory-wins)" `
  -Leases @((New-GpLease -N '1' -Size '4xl' -Class 'c' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size '2xl' -Created '2026-11-21T00:00:02Z')) -Want 'c8a.16xlarge'
Test-GpType -Case "Y: ${sec}: a class c lease at 4xl beside a plain lease at 4xl, which ask for the same type, makes the host c8a.16xlarge (plants gp7-plain-lease-takes-l4, rt3-most-memory-wins)" `
  -Leases @((New-GpLease -N '1' -Size '4xl' -Class 'c' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size '4xl' -Created '2026-11-21T00:00:02Z')) -Want 'c8a.16xlarge'
Test-GpType -Case "Z: ${sec}: a class c lease at 2xl beside a plain lease at 4xl makes the host c8a.16xlarge (plants ct1-class-type-beside-plain-2xl, gp6-smallest-size-wins, gp7-plain-lease-takes-l4, rt3-most-memory-wins)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Class 'c' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size '4xl' -Created '2026-11-21T00:00:02Z')) -Want 'c8a.16xlarge'
Test-GpType -Case "AA: ${sec}: a class c lease at 2xl beside a class c lease at 4xl makes the host c8a.16xlarge (plants ct1-class-type-beside-plain-2xl, gp6-smallest-size-wins, gp7-plain-lease-takes-l4, rt3-most-memory-wins)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Class 'c' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size '4xl' -Class 'c' -Created '2026-11-21T00:00:02Z')) -Want 'c8a.16xlarge'
Test-GpType -Case "AB: ${sec}: a plain lease at 4xl alone makes the host c8a.16xlarge (plants gp7-plain-lease-takes-l4, rt3-most-memory-wins)" `
  -Leases @((New-GpLease -N '1' -Size '4xl' -Created '2026-11-21T00:00:01Z')) -Want 'c8a.16xlarge'
Test-GpType -Case "AC: ${sec}: a plain lease at 4xl beside an l4 lease at xl: the l4 model at the larger size, g6.16xlarge (plants gp5-plain-size-not-counted, gp6-smallest-size-wins, xt7-gpu-4xl-gets-8xlarge)" `
  -Leases @((New-GpLease -N '1' -Size '4xl' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size 'xl' -Gpu 'l4' -Created '2026-11-21T00:00:02Z')) -Want 'g6.16xlarge'
Test-GpType -Case "AD: ${sec}: a class c lease at 4xl on a host recorded at m8a.16xlarge with no live lease makes it c8a.16xlarge (plants gp7-plain-lease-takes-l4, rt3-most-memory-wins, rt9-larger-host-kept)" `
  -Leases @((New-GpLease -N '1' -Size '4xl' -Class 'c' -Created '2026-11-21T00:00:01Z')) -Have 'm8a.16xlarge' -Want 'c8a.16xlarge'

# D206 G4f (#0594): the plain type at 2xl, class m at each size, and class r.
Test-GpType -Case "AF: ${sec}: a plain lease at 2xl alone makes the host c8a.8xlarge, the type of the size's own minimum (plants gp7-plain-lease-takes-l4, rt1-win-2xl-plain-m8a, rt3-most-memory-wins)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Created '2026-11-21T00:00:01Z')) -Want 'c8a.8xlarge'
Test-GpType -Case "AG: ${sec}: a class m lease at xl alone makes the host m8a.4xlarge (plants gp7-plain-lease-takes-l4, rt3-most-memory-wins, rt9-larger-host-kept)" `
  -Leases @((New-GpLease -N '1' -Size 'xl' -Class 'm' -Created '2026-11-21T00:00:01Z')) -Have 'm8a.8xlarge' -Want 'm8a.4xlarge'
Test-GpType -Case "AH: ${sec}: a class m lease at 4xl alone makes the host m8a.16xlarge (plants ct3-class-type-not-listed, ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp7-plain-lease-takes-l4, rt3-most-memory-wins, xt1-class-4xl-never-chosen, xt8-c8a-4xl-meets-class-m)" `
  -Leases @((New-GpLease -N '1' -Size '4xl' -Class 'm' -Created '2026-11-21T00:00:01Z')) -Want 'm8a.16xlarge'
Test-GpType -Case "AI: ${sec}: a class r lease at xl alone makes the host r8a.4xlarge (plants ct3-class-type-not-listed, ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp7-plain-lease-takes-l4)" `
  -Leases @((New-GpLease -N '1' -Size 'xl' -Class 'r' -Created '2026-11-21T00:00:01Z')) -Want 'r8a.4xlarge'
Test-GpType -Case "AJ: ${sec}: a class r lease at 2xl alone makes the host r8a.8xlarge (plants ct3-class-type-not-listed, ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp7-plain-lease-takes-l4)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Class 'r' -Created '2026-11-21T00:00:01Z')) -Want 'r8a.8xlarge'
Test-GpType -Case "AK: ${sec}: a class r lease at 4xl alone makes the host r8a.16xlarge (plants ct3-class-type-not-listed, ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp7-plain-lease-takes-l4, xt1-class-4xl-never-chosen)" `
  -Leases @((New-GpLease -N '1' -Size '4xl' -Class 'r' -Created '2026-11-21T00:00:01Z')) -Want 'r8a.16xlarge'
Test-GpType -Case "AL: ${sec}: a class r lease beside a plain lease, both at xl, makes the host r8a.4xlarge, which meets both (plants ct3-class-type-not-listed, ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp6-smallest-size-wins, gp7-plain-lease-takes-l4)" `
  -Leases @((New-GpLease -N '1' -Size 'xl' -Class 'r' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size 'xl' -Created '2026-11-21T00:00:02Z')) -Want 'r8a.4xlarge'
Test-GpType -Case "AM: ${sec}: a plain lease at 2xl beside a class r lease at xl makes the host m8a.8xlarge, a type that neither asks for by itself (plants ct1-class-type-beside-plain-2xl, ct3-class-type-not-listed, ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp6-smallest-size-wins, gp7-plain-lease-takes-l4, rt1-win-2xl-plain-m8a, rt2-smaller-leases-not-counted, rt3-most-memory-wins)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size 'xl' -Class 'r' -Created '2026-11-21T00:00:02Z')) -Want 'm8a.8xlarge'
Test-GpType -Case "AN: ${sec}: a class c lease at 2xl beside a class r lease at xl makes the host m8a.8xlarge (plants ct1-class-type-beside-plain-2xl, ct3-class-type-not-listed, ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp6-smallest-size-wins, gp7-plain-lease-takes-l4, rt1-win-2xl-plain-m8a, rt2-smaller-leases-not-counted, rt3-most-memory-wins)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Class 'c' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size 'xl' -Class 'r' -Created '2026-11-21T00:00:02Z')) -Want 'm8a.8xlarge'
Test-GpType -Case "AO: ${sec}: a plain lease at 4xl beside a class r lease at xl makes the host c8a.16xlarge, whose 128 GiB meet both (plants ct1-class-type-beside-plain-2xl, gp6-smallest-size-wins, gp7-plain-lease-takes-l4, rt3-most-memory-wins)" `
  -Leases @((New-GpLease -N '1' -Size '4xl' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size 'xl' -Class 'r' -Created '2026-11-21T00:00:02Z')) -Want 'c8a.16xlarge'
Test-GpType -Case "AP: ${sec}: a plain lease at 4xl beside a class r lease at 2xl makes the host m8a.16xlarge (plants ct1-class-type-beside-plain-2xl, ct3-class-type-not-listed, ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp6-smallest-size-wins, gp7-plain-lease-takes-l4, rt2-smaller-leases-not-counted, rt3-most-memory-wins, xt8-c8a-4xl-meets-class-m)" `
  -Leases @((New-GpLease -N '1' -Size '4xl' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size '2xl' -Class 'r' -Created '2026-11-21T00:00:02Z')) -Want 'm8a.16xlarge'
Test-GpType -Case "AQ: ${sec}: a class m lease at 2xl beside a class r lease at 2xl makes the host r8a.8xlarge (plants ct1-class-type-beside-plain-2xl, ct3-class-type-not-listed, ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp6-smallest-size-wins, gp7-plain-lease-takes-l4)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Class 'm' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size '2xl' -Class 'r' -Created '2026-11-21T00:00:02Z')) -Want 'r8a.8xlarge'
Test-GpType -Case "AR: ${sec}: a class c lease at 4xl, a class m lease at 2xl and a class r lease at 2xl make the host m8a.16xlarge (plants ct1-class-type-beside-plain-2xl, ct3-class-type-not-listed, ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp6-smallest-size-wins, gp7-plain-lease-takes-l4, rt2-smaller-leases-not-counted, rt3-most-memory-wins, xt8-c8a-4xl-meets-class-m)" `
  -Leases @((New-GpLease -N '1' -Size '4xl' -Class 'c' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size '2xl' -Class 'm' -Created '2026-11-21T00:00:02Z'), (New-GpLease -N '3' -Size '2xl' -Class 'r' -Created '2026-11-21T00:00:03Z')) -Want 'm8a.16xlarge'
Test-GpType -Case "AS: ${sec}: a class r lease at xl beside an l4 lease at xl makes the host g6.8xlarge, the smallest g6 type with 128 GiB (plants ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp5-plain-size-not-counted, gp6-smallest-size-wins, rt5-gpu-by-largest-size, rt6-g6-8xlarge-64-gib)" `
  -Leases @((New-GpLease -N '1' -Size 'xl' -Class 'r' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size 'xl' -Gpu 'l4' -Created '2026-11-21T00:00:02Z')) -Want 'g6.8xlarge'
Test-GpType -Case "AT: ${sec}: a class r lease at xl beside an l40s lease at xl makes the host g6e.4xlarge, which has 128 GiB (no plant: rt5's largest size alone gives this type too, and rt6 faults the memory of g6.8xlarge)" `
  -Leases @((New-GpLease -N '1' -Size 'xl' -Class 'r' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size 'xl' -Gpu 'l40s' -Created '2026-11-21T00:00:02Z')) -Want 'g6e.4xlarge'
Test-GpType -Case "AU: ${sec}: a class r lease at 2xl beside an l4 lease at xl makes the host g6.16xlarge, the smallest g6 type with 256 GiB (plants ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp5-plain-size-not-counted, gp6-smallest-size-wins, rt5-gpu-by-largest-size, xt7-gpu-4xl-gets-8xlarge)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Class 'r' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size 'xl' -Gpu 'l4' -Created '2026-11-21T00:00:02Z')) -Want 'g6.16xlarge'
Test-GpType -Case "AV: ${sec}: a class r lease at 4xl beside an l4 lease at xl, which no g6 type meets, makes the host g6.16xlarge, the model at the largest size asked (plants gp5-plain-size-not-counted, gp6-smallest-size-wins, xt7-gpu-4xl-gets-8xlarge)" `
  -Leases @((New-GpLease -N '1' -Size '4xl' -Class 'r' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size 'xl' -Gpu 'l4' -Created '2026-11-21T00:00:02Z')) -Want 'g6.16xlarge'
Test-GpType -Case "AW: ${sec}: a plain lease at xl alone, on a host recorded at r8a.4xlarge with no live lease, makes it m8a.4xlarge (plants gp7-plain-lease-takes-l4, rt3-most-memory-wins, rt9-larger-host-kept)" `
  -Leases @((New-GpLease -N '1' -Size 'xl' -Created '2026-11-21T00:00:01Z')) -Have 'r8a.4xlarge' -Want 'm8a.4xlarge'
Test-GpType -Case "AX: ${sec}: a live ready lease holds the host and a class r lease waits: no InstanceType is passed, and no zone read is made (plant gp8-held-host-resized)" `
  -Leases @((New-GpLease -N '1' -Size 'xl' -State 'ready' -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size 'xl' -Class 'r' -Created '2026-11-21T00:00:02Z')) -Want '' -NoReads

# ---- Leases that ask for memory (E1.16-T02-S01, #0608; D217 M2) ----
# A lease with memory past its size's own asks for the first C, M or R type at its vCPUs that has it, and the run's type is
# the smallest that meets every waiting lease, memory included; beside a GPU lease, a plain lease's memory counts too.
Test-GpType -Case "AY: ${sec}: a plain lease at xl with 128 GiB makes the host r8a.4xlarge (plant mm1-memory-not-met)" `
  -Leases @((New-GpLease -N '1' -Size 'xl' -Memory 128)) -Want 'r8a.4xlarge'
Test-GpType -Case "AZ: ${sec}: a plain lease at 2xl with 65 GiB, one past its own c8a.8xlarge's 64, makes the host m8a.8xlarge (plant mm1-memory-not-met)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Memory 65)) -Want 'm8a.8xlarge'
Test-GpType -Case "BA: ${sec}: a plain lease at xl with 128 GiB beside an l4 lease at xl makes the host g6.8xlarge, the smallest g6 type with 128 GiB (plant mm1-memory-not-met)" `
  -Leases @((New-GpLease -N '1' -Size 'xl' -Memory 128 -Created '2026-11-21T00:00:01Z'), (New-GpLease -N '2' -Size 'xl' -Gpu 'l4' -Created '2026-11-21T00:00:02Z')) -Want 'g6.8xlarge'
Test-GpType -Case "BB: ${sec}: a plain lease at xl with 64 GiB, what m8a.4xlarge has, on a host recorded at r8a.4xlarge with no live lease, makes it m8a.4xlarge (no plant: a lease met at its own type is met with the memory judged or not)" `
  -Leases @((New-GpLease -N '1' -Size 'xl' -Memory 64)) -Have 'r8a.4xlarge' -Want 'm8a.4xlarge'

# ---- The same project's Linux host, whose run a GPU lease MUST NOT change ----
function Test-GpLinux {
  param([Parameter(Mandatory)][string]$Case, [Parameter(Mandatory)]$Leases, [Parameter(Mandatory)][string]$Want)
  Invoke-HpInHome -Name $Case -Body {
    param($h, $s)
    $linuxStack = 'agentspace-host-agentspace'
    Initialize-Gp -H $h -S $s -Record (New-HpRecord 'agentspace' 'ready' $script:HpHostId) -Leases $Leases -Aws @{
      'cloudformation describe-stacks' = @((New-HpStack $linuxStack 'UPDATE_COMPLETE' $script:HpHostId 'm9g.xlarge'))
      'cloudformation deploy' = @((New-GpRefusedDeploy))
    }
    $run = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $run 1
    Add-GpTypeProblem $p $calls $Want
    if (@(Get-GpZoneReads $calls).Count -ne 0) { $p.Add("A zone read was made; the calls: $(Get-GpNames $calls)") }
    Write-HpProblems $Case $p
  }
}
Test-GpLinux -Case "J: ${sec}: a Linux run of a project whose Windows host waits for an l4 lease at 2xl: the Linux host's type is today's, c9g.2xlarge (no plant: a run counts its own platform's leases alone since D91, which is older than this story)" `
  -Leases @((New-GpLease -N '1' -Size '2xl' -Gpu 'l4'), (New-GpLease -N '2' -Size 'l' -Platform 'linux/arm64')) -Want 'c9g.2xlarge'
Test-GpLinux -Case "K: ${sec}: a Linux lease that a hand edit gave a GPU sets no type: the plain lease at s decides, c9g.large (plants gp9-unplaceable-lease-counts)" `
  -Leases @((New-GpLease -N '1' -Size 's' -Platform 'linux/arm64'), (New-GpLease -N '2' -Size 'm' -Gpu 'l4' -Platform 'linux/arm64')) -Want 'c9g.large'
Test-GpLinux -Case "AE: ${sec}: a Linux lease at 4xl makes the Linux host c9g.16xlarge (no plant: no xt plant edits the linux/arm64 column, which the lease CLI's xs3 does)" `
  -Leases @((New-GpLease -N '1' -Size '4xl' -Platform 'linux/arm64')) -Want 'c9g.16xlarge'

Exit-ConformanceRun
