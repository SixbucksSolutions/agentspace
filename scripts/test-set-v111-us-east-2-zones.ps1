# Test of scripts/set-v111-us-east-2-zones.ps1 (E1.11-T01-S02, #0494; D183 R5, D184). Process tool, not product (D28).
# RFC 2119 keywords; the capitals are load-bearing.
#
# Run: pwsh -NoProfile -File scripts/test-set-v111-us-east-2-zones.ps1 [-Script <path>]
#
# What it does:
#   1. Runs the script under test as a child `pwsh -NoProfile -File`, once per case, with USERPROFILE and
#      HOME pointed at a throwaway home under target/test-set-v111/homes/<case>/ in this checkout, TMP and TEMP
#      kept set inside that home, and the script's two parameters, -HomeDir (that home) and -Aws (a stand-in).
#   2. The stand-in `aws` is a small pwsh script this test writes into the throwaway home, started by a wrapper
#      named by its full path (a .cmd on Windows, an executable shell file elsewhere). It answers each call from
#      fixtures this test writes, by the call's arguments, and records every call. It starts no other program.
#   3. Prints one line for each case, `PASS <case>` or `FAIL <case>: <why>`, then a count line, and exits 0 when
#      every case passed and 1 otherwise.
#
# The script's job (D183 R5): it reads <home>/.agentspace/stack-parameters.json's parameters.SubnetId, then with
# the AWS CLI finds that subnet's VPC and the VPC's public subnets (a subnet that maps a public IP on launch and
# is routed 0.0.0.0/0 to an igw- by its explicitly associated route table, else the VPC's main one), and
# records us-east-2's network, one subnet a zone, in regions.json. Exit 0 records it; exit 4 writes nothing when
# a zone has two candidates, when none is found, when regions.json already lists us-east-2 (so a second run is
# refused), or when regions.json.before-v1.11 exists. A regions.json that exists is copied to
# regions.json.before-v1.11 first. It prints counts and yes/no only, never an ID.
#
# Rules this test keeps:
#   - It MUST NOT run the real aws, and every call goes to its stand-in, named to the script by -Aws.
#   - It MUST refuse to run, before any child starts, when a throwaway home is the profile folder the test
#     started with. It compares by equality and prints only yes or no.
#   - It MUST NOT read, list or hash the real %USERPROFILE%\.agentspace, and MUST NOT write outside
#     target/test-set-v111/ of this checkout.
#   - Every ID in it is made up, in AWS's shapes, with a marker (vpc-0a0a..., subnet-0b0b...).
#   - A line it prints MUST NOT hold a value read from a child's output, a path or an ID.
param([string]$Script = (Join-Path $PSScriptRoot 'set-v111-us-east-2-zones.ps1'))
$ErrorActionPreference = 'Stop'

$startProfile = [string]$env:USERPROFILE
$startHome = [string]$env:HOME
$root = Split-Path -Parent $PSScriptRoot
$workRoot = Join-Path (Join-Path $root 'target') 'test-set-v111'
$homesRoot = Join-Path $workRoot 'homes'
$scriptPath = [IO.Path]::GetFullPath($Script)
$utf8 = [Text.UTF8Encoding]::new($false)
$copyName = 'regions.json.before-v1.11'
$pwshPath = [Environment]::ProcessPath

$script:passed = 0
$script:failed = 0
$script:outputs = [Collections.Generic.List[string]]::new()

if (-not (Test-Path -LiteralPath $scriptPath -PathType Leaf)) {
  Write-Output 'FAIL the-script-exists: the script under test is not there'
  Write-Output '0 passed, 1 failed'
  exit 1
}

# ---- The made-up IDs ----
$vpc = 'vpc-0a0a0a0a0a0a0a0a0'
$igw = 'igw-0f0f0f0f0f0f0f0f0'
$nat = 'nat-0f0f0f0f0f0f0f0f1'
function Get-Sub([int]$N) { "subnet-0b0b0b0b0b0b0b0b$N" }
function Get-Rtb([int]$N) { "rtb-0e0e0e0e0e0e0e0e$N" }

function Write-Report([string]$Name, [bool]$Ok, [string]$Why) {
  if ($Ok) { $script:passed++; Write-Output "PASS $Name" }
  else { $script:failed++; Write-Output "FAIL ${Name}: $Why" }
}

# A throwaway home. It refuses, before anything is made, a path that is the profile the test started with.
function New-Home([string]$Case) {
  $p = [IO.Path]::GetFullPath((Join-Path $homesRoot $Case))
  $same = $false
  foreach ($real in @($startProfile, $startHome)) {
    if ($real -ne '' -and [string]::Equals($p.TrimEnd('\', '/'), ([IO.Path]::GetFullPath($real)).TrimEnd('\', '/'), [StringComparison]::OrdinalIgnoreCase)) { $same = $true }
  }
  $prefix = $homesRoot.TrimEnd('\', '/') + [IO.Path]::DirectorySeparatorChar
  if ($same -or -not $p.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
    Write-Output "Refused: the throwaway home is the real profile folder or lies outside the work folder: $(if ($same) { 'yes' } else { 'no' })."
    exit 1
  }
  if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Recurse -Force }
  foreach ($d in @('.agentspace', 'tmp', 'standin')) { [void](New-Item -ItemType Directory -Force -Path (Join-Path $p $d)) }
  $p
}

# The stand-in's own logic, and the wrapper that starts it. It logs each call as one line holding the JSON array of
# its arguments, answers describe-subnets with the subnet's own record when the call has --subnet-ids and with the
# VPC's subnets otherwise, describe-route-tables with the VPC's route tables, and anything else with exit 2.
$standInScript = @'
$ErrorActionPreference = 'Stop'
$dir = $PSScriptRoot
$a = [string[]]$args
[IO.File]::AppendAllText((Join-Path $dir 'calls.log'), ((ConvertTo-Json -InputObject $a -Compress) + "`n"))
$file = $null
if ($a.Count -ge 2 -and $a[0] -ceq 'ec2' -and $a[1] -ceq 'describe-subnets') {
  if ($a -contains '--subnet-ids') { $file = 'by-id.json' } else { $file = 'in-vpc.json' }
} elseif ($a.Count -ge 2 -and $a[0] -ceq 'ec2' -and $a[1] -ceq 'describe-route-tables') {
  $file = 'routes.json'
}
if ($null -eq $file) { [Console]::Error.Write("An unexpected call.`n"); exit 2 }
[Console]::Out.Write([IO.File]::ReadAllText((Join-Path $dir $file)))
[Console]::Out.Flush()
exit 0
'@

function Write-StandIn([string]$HomeDir) {
  $dir = Join-Path $HomeDir 'standin'
  [IO.File]::WriteAllText((Join-Path $dir 'standin.ps1'), $standInScript)
  if ($IsWindows) {
    $wrapper = Join-Path $dir 'aws.cmd'
    [IO.File]::WriteAllText($wrapper, "@echo off`r`n`"$pwshPath`" -NoProfile -File `"%~dp0standin.ps1`" %*`r`nexit /b %ERRORLEVEL%`r`n")
  } else {
    $wrapper = Join-Path $dir 'aws'
    [IO.File]::WriteAllText($wrapper, "#!/bin/sh`nexec `"$pwshPath`" -NoProfile -File `"`$(dirname `"`$0`")/standin.ps1`" `"`$@`"`n")
    [IO.File]::SetUnixFileMode($wrapper, [IO.UnixFileMode]'UserRead,UserWrite,UserExecute')
  }
  $wrapper
}

# The fixtures. The subnets' zones are us-east-2a to c. $Public names the zones (a, b, c) that get a public subnet
# that the script MUST find; $TwoInB adds a second candidate in 2b. Two subnets are always there that it MUST
# ignore: one in 2a that maps a public IP but is routed through a NAT gateway (the route is not an igw-), and one in
# 2b that is routed to the igw- by the main route table but maps no public IP. 2a and 2c are associated to a route
# table of their own with the igw- route; 2b has no association and so takes the main one, which also has it.
function Write-Fixtures([string]$HomeDir, [string[]]$Public = @('a', 'b', 'c'), [switch]$TwoInB) {
  $dir = Join-Path $HomeDir 'standin'
  $subnets = [Collections.Generic.List[object]]::new()
  $assoc1 = [Collections.Generic.List[object]]::new()
  $zoneOf = @{ a = 'us-east-2a'; b = 'us-east-2b'; c = 'us-east-2c' }
  $idOf = @{ a = 1; b = 2; c = 3 }
  foreach ($z in $Public) {
    $subnets.Add([ordered]@{ SubnetId = (Get-Sub $idOf[$z]); VpcId = $vpc; AvailabilityZone = $zoneOf[$z]; MapPublicIpOnLaunch = $true; CidrBlock = "10.10.$($idOf[$z]).0/24" })
    if ($z -ne 'b') { $assoc1.Add([ordered]@{ RouteTableAssociationId = "rtbassoc-0e0e0e0e0e0e0e0e$($idOf[$z])"; RouteTableId = (Get-Rtb 1); SubnetId = (Get-Sub $idOf[$z]); Main = $false }) }
  }
  # Ignored: a public IP on launch, routed through a NAT gateway (route table 2).
  $subnets.Add([ordered]@{ SubnetId = (Get-Sub 4); VpcId = $vpc; AvailabilityZone = 'us-east-2a'; MapPublicIpOnLaunch = $true; CidrBlock = '10.10.4.0/24' })
  # Ignored: routed to the igw- through the main table, with no public IP on launch.
  $subnets.Add([ordered]@{ SubnetId = (Get-Sub 5); VpcId = $vpc; AvailabilityZone = 'us-east-2b'; MapPublicIpOnLaunch = $false; CidrBlock = '10.10.5.0/24' })
  $assoc2 = @([ordered]@{ RouteTableAssociationId = 'rtbassoc-0e0e0e0e0e0e0e0e4'; RouteTableId = (Get-Rtb 2); SubnetId = (Get-Sub 4); Main = $false })
  if ($TwoInB) {
    $subnets.Add([ordered]@{ SubnetId = (Get-Sub 6); VpcId = $vpc; AvailabilityZone = 'us-east-2b'; MapPublicIpOnLaunch = $true; CidrBlock = '10.10.6.0/24' })
    $assoc1.Add([ordered]@{ RouteTableAssociationId = 'rtbassoc-0e0e0e0e0e0e0e0e6'; RouteTableId = (Get-Rtb 1); SubnetId = (Get-Sub 6); Main = $false })
  }
  $local = [ordered]@{ DestinationCidrBlock = '10.10.0.0/16'; GatewayId = 'local'; State = 'active' }
  $toIgw = [ordered]@{ DestinationCidrBlock = '0.0.0.0/0'; GatewayId = $igw; State = 'active' }
  $toNat = [ordered]@{ DestinationCidrBlock = '0.0.0.0/0'; NatGatewayId = $nat; State = 'active' }
  $tables = @(
    [ordered]@{ RouteTableId = (Get-Rtb 1); VpcId = $vpc; Associations = @($assoc1); Routes = @($local, $toIgw) },
    [ordered]@{ RouteTableId = (Get-Rtb 2); VpcId = $vpc; Associations = @($assoc2); Routes = @($local, $toNat) },
    [ordered]@{ RouteTableId = (Get-Rtb 3); VpcId = $vpc; Associations = @([ordered]@{ RouteTableAssociationId = 'rtbassoc-0e0e0e0e0e0e0e0e9'; RouteTableId = (Get-Rtb 3); Main = $true }); Routes = @($local, $toIgw) }
  )
  # The subnet of the stack parameters is the first (2a) when it is public; else the ignored one in 2a.
  $own = if ($Public -contains 'a') { $subnets[0] } else { $subnets | Where-Object { $_.SubnetId -ceq (Get-Sub 4) } | Select-Object -First 1 }
  [IO.File]::WriteAllText((Join-Path $dir 'by-id.json'), ([ordered]@{ Subnets = @($own) } | ConvertTo-Json -Depth 8))
  [IO.File]::WriteAllText((Join-Path $dir 'in-vpc.json'), ([ordered]@{ Subnets = @($subnets) } | ConvertTo-Json -Depth 8))
  [IO.File]::WriteAllText((Join-Path $dir 'routes.json'), ([ordered]@{ RouteTables = $tables } | ConvertTo-Json -Depth 8))
}

# The stack parameters the script reads: its SubnetId and one other member that it MUST leave alone.
function Write-StackParameters([string]$HomeDir) {
  $text = '{"version":0,"parameters":{"SubnetId":"' + (Get-Sub 1) + '","KeyName":"test-marker"}}' + "`n"
  [IO.File]::WriteAllBytes((Join-Path (Join-Path $HomeDir '.agentspace') 'stack-parameters.json'), $utf8.GetBytes($text))
}

# regions.json in the form the operator writes it (D183 R3): two-space JSON, version, current, networks (region, vpc,
# subnets of zone and subnet), one LF. $Networks: @{ Region; Vpc; Subnets = @(@{ Zone; Subnet }) } in the order written.
function Get-Text([string]$Current, [object[]]$Networks) {
  $l = [Collections.Generic.List[string]]::new()
  $l.Add('{'); $l.Add('  "version": 0,'); $l.Add('  "current": "' + $Current + '",')
  $n = @($Networks)
  if ($n.Count -eq 0) { $l.Add('  "networks": []') } else {
    $l.Add('  "networks": [')
    for ($i = 0; $i -lt $n.Count; $i++) {
      $l.Add('    {'); $l.Add('      "region": "' + $n[$i].Region + '",'); $l.Add('      "vpc": "' + $n[$i].Vpc + '",'); $l.Add('      "subnets": [')
      $s = @($n[$i].Subnets)
      for ($j = 0; $j -lt $s.Count; $j++) {
        $l.Add('        {'); $l.Add('          "zone": "' + $s[$j].Zone + '",'); $l.Add('          "subnet": "' + $s[$j].Subnet + '"')
        $l.Add('        }' + $(if ($j -lt $s.Count - 1) { ',' } else { '' }))
      }
      $l.Add('      ]'); $l.Add('    }' + $(if ($i -lt $n.Count - 1) { ',' } else { '' }))
    }
    $l.Add('  ]')
  }
  $l.Add('}')
  ($l -join "`n") + "`n"
}
$mine = @{ Region = 'us-east-2'; Vpc = $vpc; Subnets = @(@{ Zone = 'us-east-2a'; Subnet = (Get-Sub 1) }, @{ Zone = 'us-east-2b'; Subnet = (Get-Sub 2) }, @{ Zone = 'us-east-2c'; Subnet = (Get-Sub 3) }) }
$other = @{ Region = 'us-east-1'; Vpc = 'vpc-0c0c0c0c0c0c0c0c0'; Subnets = @(@{ Zone = 'us-east-1a'; Subnet = 'subnet-0d0d0d0d0d0d0d0d1' }, @{ Zone = 'us-east-1b'; Subnet = 'subnet-0d0d0d0d0d0d0d0d2' }) }

function Invoke-Child([string]$HomeDir, [string]$Aws) {
  $psi = [Diagnostics.ProcessStartInfo]::new($pwshPath)
  foreach ($a in @('-NoProfile', '-File', $scriptPath, '-HomeDir', $HomeDir, '-Aws', $Aws)) { $psi.ArgumentList.Add($a) }
  $psi.WorkingDirectory = $HomeDir
  $psi.UseShellExecute = $false
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  $psi.Environment['USERPROFILE'] = $HomeDir
  $psi.Environment['HOME'] = $HomeDir
  # PowerShell's telemetry off: its first start in a new profile takes a mutex that all of the Windows session shares (#0635).
  $psi.Environment['POWERSHELL_TELEMETRY_OPTOUT'] = '1'
  $psi.Environment['LOCALAPPDATA'] = Join-Path $HomeDir 'tmp'
  $psi.Environment['APPDATA'] = Join-Path $HomeDir 'tmp'
  $psi.Environment['TMP'] = Join-Path $HomeDir 'tmp'
  $psi.Environment['TEMP'] = Join-Path $HomeDir 'tmp'
  $psi.Environment['TMPDIR'] = Join-Path $HomeDir 'tmp'
  foreach ($k in @('AWS_PROFILE', 'AWS_ACCESS_KEY_ID', 'AWS_SECRET_ACCESS_KEY', 'AWS_SESSION_TOKEN')) { [void]$psi.Environment.Remove($k) }
  $proc = [Diagnostics.Process]::Start($psi)
  $errTask = $proc.StandardError.ReadToEndAsync()
  $out = $proc.StandardOutput.ReadToEnd()
  if (-not $proc.WaitForExit(240000)) { $proc.Kill($true); return [pscustomobject]@{ Code = -1; Output = $out + $errTask.Result; TimedOut = $true } }
  $text = $out + $errTask.Result
  $script:outputs.Add($text)
  [pscustomobject]@{ Code = $proc.ExitCode; Output = $text; TimedOut = $false }
}

function Get-RegPath([string]$HomeDir, [string]$Name = 'regions.json') { Join-Path (Join-Path $HomeDir '.agentspace') $Name }
function Get-Bytes([string]$HomeDir, [string]$Name = 'regions.json') {
  $f = Get-RegPath $HomeDir $Name
  if (Test-Path -LiteralPath $f -PathType Leaf) { return , [IO.File]::ReadAllBytes($f) }
  return , ([byte[]]@())
}
function Set-Bytes([string]$HomeDir, [string]$Text, [string]$Name = 'regions.json') { [IO.File]::WriteAllBytes((Get-RegPath $HomeDir $Name), $utf8.GetBytes($Text)) }
function Test-SameBytes([byte[]]$A, [byte[]]$B) { [Convert]::ToBase64String($A) -ceq [Convert]::ToBase64String($B) }
function Get-Names([string]$HomeDir) {
  (@(Get-ChildItem -Force -Name -LiteralPath (Join-Path $HomeDir '.agentspace') | Where-Object { $_ -notmatch '\.lock$' } | Sort-Object)) -join ','
}
function Get-Calls([string]$HomeDir) {
  $log = Join-Path (Join-Path $HomeDir 'standin') 'calls.log'
  $out = [Collections.Generic.List[object]]::new()
  if (Test-Path -LiteralPath $log -PathType Leaf) {
    foreach ($line in @(Get-Content -LiteralPath $log | Where-Object { $_.Trim() -ne '' })) { $out.Add([string[]]@(ConvertFrom-Json -InputObject $line)) }
  }
  return , $out.ToArray()
}
# The number of places a text holds an ID's shape: a VPC, subnet, internet gateway, route table or NAT gateway.
function Get-IdHits([string]$Text) { if (-not $Text) { return 0 }; ([regex]::Matches($Text, '(?i)\b(vpc|subnet|igw|rtb|nat)-[0-9a-f]{8,}')).Count }

# The bytes of a regions.json against what is meant: content first (parsed), then the exact two-space form.
function Get-FileProblems([byte[]]$Bytes, [string]$Expected, [string]$Label) {
  $p = [Collections.Generic.List[string]]::new()
  if (-not $Bytes -or $Bytes.Length -eq 0) { $p.Add("${Label}: regions.json is missing or empty"); return , $p }
  if ($Bytes.Length -ge 3 -and $Bytes[0] -eq 0xEF -and $Bytes[1] -eq 0xBB -and $Bytes[2] -eq 0xBF) { $p.Add("${Label}: the file begins with a byte order mark") }
  if (-not (Test-SameBytes $Bytes ($utf8.GetBytes($Expected)))) {
    $parsed = $null; $want = $null
    try { $parsed = ([Text.Encoding]::UTF8.GetString($Bytes).TrimStart([char]0xFEFF)) | ConvertFrom-Json -AsHashtable -DateKind String -ErrorAction Stop } catch { $parsed = $null }
    try { $want = $Expected | ConvertFrom-Json -AsHashtable -DateKind String } catch { $want = $null }
    if ($null -eq $parsed) { $p.Add("${Label}: the file is not JSON") }
    elseif ((ConvertTo-Json -InputObject $parsed -Depth 10 -Compress) -ceq (ConvertTo-Json -InputObject $want -Depth 10 -Compress)) { $p.Add("${Label}: the content is right but the bytes are not the two-space form, members in order, one LF") }
    else { $p.Add("${Label}: the content differs from the expected (the current region, or the networks, their order, zones or IDs)") }
  }
  return , $p
}

# A case's arrangement and run. $Seed is regions.json's text (or $null for none), $CopySeed the before-copy's.
function Start-Case {
  param([string]$Case, [string[]]$Public = @('a', 'b', 'c'), [switch]$TwoInB, [object]$Seed = $null, [object]$CopySeed = $null)
  $h = New-Home $Case
  Write-StackParameters $h
  $aws = Write-StandIn $h
  Write-Fixtures $h -Public $Public -TwoInB:$TwoInB
  if ($null -ne $Seed) { Set-Bytes $h $Seed }
  if ($null -ne $CopySeed) { Set-Bytes $h $CopySeed $copyName }
  [pscustomobject]@{ Home = $h; Aws = $aws }
}

# One refused run: exit 4, and nothing written (regions.json, the before-copy and every other file as they were).
function Test-Refusal {
  param([string]$Case, [string]$Why, [string[]]$Public = @('a', 'b', 'c'), [switch]$TwoInB, [object]$Seed = $null, [object]$CopySeed = $null)
  $c = Start-Case -Case $Case -Public $Public -TwoInB:$TwoInB -Seed $Seed -CopySeed $CopySeed
  $names = Get-Names $c.Home
  $before = Get-Bytes $c.Home
  $beforeCopy = Get-Bytes $c.Home $copyName
  $paramsBefore = Get-Bytes $c.Home 'stack-parameters.json'
  $r = Invoke-Child $c.Home $c.Aws
  Write-Report "$Case-exit-4" ((-not $r.TimedOut) -and $r.Code -eq 4) "the exit code was not 4 ($Why)"
  $same = (Test-SameBytes $before (Get-Bytes $c.Home)) -and (Test-SameBytes $beforeCopy (Get-Bytes $c.Home $copyName)) -and (Test-SameBytes $paramsBefore (Get-Bytes $c.Home 'stack-parameters.json'))
  Write-Report "$Case-writes-nothing" ($same -and ((Get-Names $c.Home) -ceq $names)) 'a file changed or a file was made'
}

# --- Three zones recorded, with no regions.json before ----------------------------------------------------------
$c = Start-Case -Case 'three-zones'
$paramsBefore = Get-Bytes $c.Home 'stack-parameters.json'
$r = Invoke-Child $c.Home $c.Aws
Write-Report 'three-zones-exit-0' ((-not $r.TimedOut) -and $r.Code -eq 0) 'the exit code was not 0'
$p = Get-FileProblems (Get-Bytes $c.Home) (Get-Text 'us-east-2' @($mine)) 'three zones'
Write-Report 'three-zones-records-2a-2b-2c-and-ignores-the-two-it-must' ($p.Count -eq 0) ($p -join '; ')
Write-Report 'three-zones-makes-no-before-copy-when-there-was-no-file' ((Get-Names $c.Home) -ceq 'regions.json,stack-parameters.json') 'a file other than regions.json was made, or regions.json is missing'
Write-Report 'three-zones-leaves-the-stack-parameters-alone' (Test-SameBytes $paramsBefore (Get-Bytes $c.Home 'stack-parameters.json')) 'stack-parameters.json changed'
$calls = Get-Calls $c.Home
$services = @($calls | ForEach-Object { ([string[]]$_)[0] + ' ' + ([string[]]$_)[1] } | Sort-Object -Unique)
$ops = @('ec2 describe-subnets', 'ec2 describe-route-tables')
$onlyReads = ($calls.Count -ge 3) -and (@($services | Where-Object { $ops -cnotcontains $_ }).Count -eq 0) -and ($services -contains 'ec2 describe-subnets') -and ($services -contains 'ec2 describe-route-tables')
Write-Report 'three-zones-makes-read-only-calls-of-the-three-kinds' $onlyReads "the calls were $($calls.Count) of $($services.Count) kinds, or one was not a read of subnets or route tables"
$regionOk = $true; foreach ($call in $calls) { $a = [string[]]$call; if (-not ($a.Count -ge 4 -and $a[2] -ceq '--region' -and $a[3] -ceq 'us-east-2')) { $regionOk = $false } }
Write-Report 'three-zones-names-us-east-2-after-each-operation' ($calls.Count -gt 0 -and $regionOk) 'a call did not carry --region us-east-2 right after the operation'
$first = [string[]]@()
if ($calls.Count -gt 0) { $first = [string[]]$calls[0] }
$idIndex = [Array]::IndexOf($first, '--subnet-ids')
Write-Report 'three-zones-asks-for-the-parameters-subnet-first' ($first.Count -gt 3 -and $first[1] -ceq 'describe-subnets' -and $idIndex -ge 0 -and $idIndex + 1 -lt $first.Count -and $first[$idIndex + 1] -ceq (Get-Sub 1)) 'the first call was not describe-subnets with the stack parameters SubnetId'
$vpcFilter = @($calls | Where-Object { ([string[]]$_) -contains "Name=vpc-id,Values=$vpc" })
Write-Report 'three-zones-filters-the-rest-by-the-subnets-vpc' ($vpcFilter.Count -ge 2) "$($vpcFilter.Count) calls were filtered by the VPC of the subnet, not 2 or more"
Write-Report 'three-zones-says-counts-only-and-prints-no-id' (($r.Output.Trim().Length -gt 0) -and ((Get-IdHits $r.Output) -eq 0)) "the output was empty, or held $(Get-IdHits $r.Output) IDs"

# --- A zone with two candidates: refused, nothing written -------------------------------------------------------
Test-Refusal -Case 'two-in-a-zone' -Why 'zone 2b has two public routed subnets' -TwoInB

# --- None found: refused, nothing written -----------------------------------------------------------------------
Test-Refusal -Case 'none-found' -Why 'no public routed subnet' -Public @()

# --- A regions.json before: copied, and a us-east-1 network kept ------------------------------------------------
$seed = Get-Text 'us-east-1' @($other)
$c = Start-Case -Case 'keeps-the-other-network' -Seed $seed
$seedBytes = Get-Bytes $c.Home
$r = Invoke-Child $c.Home $c.Aws
Write-Report 'keeps-the-other-network-exit-0' ((-not $r.TimedOut) -and $r.Code -eq 0) 'the exit code was not 0'
$gotCopy = Get-Bytes $c.Home $copyName
Write-Report 'keeps-the-other-network-copies-the-file-first' ($gotCopy.Length -gt 0 -and (Test-SameBytes $seedBytes $gotCopy)) 'the saved copy is missing or differs from regions.json as it was'
$p = Get-FileProblems (Get-Bytes $c.Home) (Get-Text 'us-east-1' @($other, $mine)) 'with a file'
Write-Report 'keeps-the-other-network-keeps-current-and-adds-us-east-2-in-order' ($p.Count -eq 0) ($p -join '; ')
Write-Report 'keeps-the-other-network-prints-no-id' ((Get-IdHits $r.Output) -eq 0) "the output held $(Get-IdHits $r.Output) IDs"

# --- A second run is refused -------------------------------------------------------------------------------------
$afterFirst = Get-Bytes $c.Home
$namesAfterFirst = Get-Names $c.Home
$r2 = Invoke-Child $c.Home $c.Aws
Write-Report 'second-run-exit-4' ((-not $r2.TimedOut) -and $r2.Code -eq 4) 'the exit code was not 4'
Write-Report 'second-run-changes-nothing' ((Test-SameBytes $afterFirst (Get-Bytes $c.Home)) -and (Test-SameBytes $seedBytes (Get-Bytes $c.Home $copyName)) -and ((Get-Names $c.Home) -ceq $namesAfterFirst)) 'regions.json or the saved copy changed, or a file was made'

# --- A regions.json that already lists us-east-2, and no copy: refused, no copy made ----------------------------
Test-Refusal -Case 'already-lists-us-east-2' -Why 'regions.json lists us-east-2' -Seed (Get-Text 'us-east-2' @($mine))

# --- A saved copy that exists already, us-east-2 not listed: refused -------------------------------------------
Test-Refusal -Case 'copy-exists' -Why 'regions.json.before-v1.11 exists' -Seed $seed -CopySeed 'sentinel'

# --- A regions.json the Rust reader refuses is refused here too: nothing written --------------------------------
Test-Refusal -Case 'version-a-string' -Why 'version is the string "0"' -Seed ($seed.Replace('"version": 0,', '"version": "0",'))
Test-Refusal -Case 'upper-case-member' -Why 'a member is named Version, not version' -Seed ($seed.Replace('"version": 0,', '"Version": 0,'))
Test-Refusal -Case 'member-twice' -Why 'current is named twice' -Seed ($seed.Replace('"version": 0,', '"version": 0, "current": "us-east-1",'))

# --- No ID in any output of any run -----------------------------------------------------------------------------
$hits = 0; $runs = 0
foreach ($o in $script:outputs) { $n = Get-IdHits $o; if ($n -gt 0) { $runs++; $hits += $n } }
Write-Report 'no-run-printed-an-id' ($hits -eq 0) "$runs of $($script:outputs.Count) runs printed $hits IDs"

Write-Output "$($script:passed) passed, $($script:failed) failed"
if ($script:failed -gt 0) { exit 1 }
exit 0
