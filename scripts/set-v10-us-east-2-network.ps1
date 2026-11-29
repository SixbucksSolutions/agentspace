# v1.0-T00's one write to Terry's stack parameters (D107, D111, D112): `VpcId` and `SubnetId` become
# us-east-2's, so a stack `deploy` creates there lands in the region's one VPC, in its public subnet
# 10.10.10.0/24 in us-east-2a. Terry runs this himself, after v1.0-T00's install, since auto mode
# refuses agentspace's writes to his real state. It prints counts and yes/no answers only, never an
# ID. Process tool, not product (D28).
#
# Run: pwsh -NoProfile -File scripts\set-v10-us-east-2-network.ps1
#
# What it does, and nothing else:
#   1. Reads, with the AWS CLI, us-east-2's VPCs and refuses (exit 4, nothing written) unless there
#      is exactly one, and that VPC's subnets, refusing unless exactly one is 10.10.10.0/24 and it
#      maps a public IP on launch.
#   2. Reads <home>\.agentspace\stack-parameters.json and refuses (exit 4) unless it is version 0
#      with a `parameters` object, or if stack-parameters.json.before-v1.0 already exists.
#   3. Copies the file to stack-parameters.json.before-v1.0 beside it.
#   4. Sets `parameters.VpcId` and `parameters.SubnetId`; every other member is kept as it is.
#   5. Writes JSON plus one LF, UTF-8 without a BOM, to a temp file in the same folder, then moves it
#      over stack-parameters.json.
#   6. Reads it back and checks every other member is unchanged and the two are as meant. If a check
#      fails it puts the saved copy back and exits 5.
#
# -HomeDir is for its test, which points it at a throwaway home; Terry runs it without.
param([string]$HomeDir = $env:USERPROFILE)
$ErrorActionPreference = 'Stop'
$aws = 'C:\Program Files\Amazon\AWSCLIV2\aws.exe'
$region = 'us-east-2'
$cidr = '10.10.10.0/24'
$dir = Join-Path $HomeDir '.agentspace'
$file = Join-Path $dir 'stack-parameters.json'
$copy = Join-Path $dir 'stack-parameters.json.before-v1.0'

$vpcs = @((& $aws ec2 describe-vpcs --region $region --output json | ConvertFrom-Json).Vpcs)
if ($LASTEXITCODE -ne 0) { Write-Output 'Refused: the AWS CLI could not read the VPCs (is the sign-in current?). Nothing written.'; exit 4 }
if ($vpcs.Count -ne 1) { Write-Output "Refused: $region has $($vpcs.Count) VPCs, not exactly 1. Nothing written."; exit 4 }
$vpcId = $vpcs[0].VpcId
$subs = @((& $aws ec2 describe-subnets --region $region --filters "Name=vpc-id,Values=$vpcId" --output json | ConvertFrom-Json).Subnets)
if ($LASTEXITCODE -ne 0) { Write-Output 'Refused: the AWS CLI could not read the subnets. Nothing written.'; exit 4 }
$mine = @($subs | Where-Object { $_.CidrBlock -ceq $cidr })
if ($mine.Count -ne 1 -or -not $mine[0].MapPublicIpOnLaunch) {
  Write-Output "Refused: subnets with $cidr $($mine.Count), maps a public IP: $(if ($mine.Count -eq 1) { $mine[0].MapPublicIpOnLaunch } else { 'n/a' }). Nothing written."
  exit 4
}
$subnetId = $mine[0].SubnetId

if (-not (Test-Path -LiteralPath $file)) { Write-Output 'Refused: stack-parameters.json does not exist. Nothing written.'; exit 4 }
$doc = Get-Content -LiteralPath $file -Raw | ConvertFrom-Json -AsHashtable -DateKind String
if ($doc.version -ne 0 -or -not ($doc.parameters -is [System.Collections.IDictionary])) {
  Write-Output "Refused: version $($doc.version), parameters is an object: $($doc.parameters -is [System.Collections.IDictionary]). Nothing written."
  exit 4
}
if (Test-Path -LiteralPath $copy) { Write-Output 'Refused: stack-parameters.json.before-v1.0 already exists. Nothing written.'; exit 4 }

$othersOf = { param($d) @($d.parameters.Keys | Where-Object { $_ -cne 'VpcId' -and $_ -cne 'SubnetId' } | Sort-Object | ForEach-Object { "$_=" + ($d.parameters[$_] | ConvertTo-Json -Compress -Depth 5) }) -join "`n" }
$topOf = { param($d) @($d.Keys | Where-Object { $_ -cne 'parameters' } | Sort-Object | ForEach-Object { "$_=" + ($d[$_] | ConvertTo-Json -Compress -Depth 5) }) -join "`n" }
$beforeOthers = & $othersOf $doc
$beforeTop = & $topOf $doc
$hadVpc = $doc.parameters.Contains('VpcId')
$hadSubnet = $doc.parameters.Contains('SubnetId')
Copy-Item -LiteralPath $file -Destination $copy

$doc.parameters['VpcId'] = $vpcId
$doc.parameters['SubnetId'] = $subnetId
$json = ($doc | ConvertTo-Json -Depth 6) + "`n"
$temp = Join-Path $dir ('stack-parameters.json.tmp-' + [guid]::NewGuid().ToString('N'))
[IO.File]::WriteAllText($temp, $json, [Text.UTF8Encoding]::new($false))
Move-Item -LiteralPath $temp -Destination $file -Force

$check = Get-Content -LiteralPath $file -Raw | ConvertFrom-Json -AsHashtable -DateKind String
$othersSame = ((& $othersOf $check) -ceq $beforeOthers) -and ((& $topOf $check) -ceq $beforeTop)
$twoRight = $check.parameters['VpcId'] -ceq $vpcId -and $check.parameters['SubnetId'] -ceq $subnetId
$endsLf = [IO.File]::ReadAllBytes($file)[-1] -eq 10
if (-not ($othersSame -and $twoRight -and $endsLf)) {
  Copy-Item -LiteralPath $copy -Destination $file -Force
  Write-Output "Check failed (others unchanged: $othersSame, VpcId and SubnetId right: $twoRight, ends in LF: $endsLf). The saved copy was put back."
  exit 5
}
Write-Output "Done. Parameters: $($check.parameters.Count). Others unchanged: $othersSame. VpcId and SubnetId set to $region's one VPC and its subnet $cidr (had them before: $hadVpc, $hadSubnet). Saved copy: stack-parameters.json.before-v1.0."
exit 0
