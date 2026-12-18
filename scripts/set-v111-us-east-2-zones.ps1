# v1.11's one record of us-east-2's network (D183 R5, D184 L4): us-east-2 keeps Terry's own VPC, made by hand
# before v1.11 (D107, D111, D112), and this script records its public subnets, one a zone, in regions.json, so a
# stack deploy that creates a host there finds them as it finds the network `agentspace-operator network` makes in
# any other region. Terry runs it once, after v1.11's install, since auto mode refuses agentspace's writes to his
# real state. It prints counts and yes/no answers only, never an ID or a path. Process tool, not product (D28).
# RFC 2119 keywords; the capitals are load-bearing.
#
# Run: pwsh -NoProfile -File scripts\set-v111-us-east-2-zones.ps1
#
# What it does, and nothing else:
#   1. Reads <home>\.agentspace\stack-parameters.json's `parameters.SubnetId`, and refuses (exit 4, nothing written)
#      unless the file is version 0 with a `parameters` object whose `SubnetId` is a subnet ID's shape.
#   2. With the AWS CLI, every call `--region us-east-2 --output json` right after its operation: reads that subnet
#      (`ec2 describe-subnets --subnet-ids`) for its VPC, then the VPC's subnets (`ec2 describe-subnets --filters
#      Name=vpc-id,Values=<vpc>`) and its route tables (`ec2 describe-route-tables --filters Name=vpc-id,...`). It
#      makes no other call, and none that changes anything.
#   3. A candidate is a subnet that maps a public IP on launch and whose route table, the one explicitly associated
#      with it, else the VPC's main table, has a route for 0.0.0.0/0 whose gateway is an internet gateway (`igw-`).
#      It refuses (exit 4, nothing written) when there is no candidate, or when any zone of the VPC's subnets has
#      other than exactly one.
#   4. Reads <home>\.agentspace\regions.json when it exists, and refuses (exit 4, nothing written) when it is not
#      in agentspace's form, when it already lists us-east-2, or when regions.json.before-v1.11 exists beside it.
#      Its form is checked as strictly as agentspace-state's reader checks it: UTF-8 after an optional byte order
#      mark, one JSON value, exactly the members named (case-sensitive) and none twice, `version` the integer 0,
#      `networks` and each `subnets` arrays, at least one subnet a network, each value of its shape, a zone its
#      network's region and one letter, and no region and no zone twice.
#   5. When regions.json exists, copies it to regions.json.before-v1.11 beside it. When it does not, there is
#      nothing to copy, and no copy is made: a missing file is the default, us-east-2 current and no network.
#   6. Writes regions.json with its current region kept (us-east-2 when there was no file), every network kept,
#      and us-east-2's added, in exactly the bytes agentspace-state's writer writes (docs/state.md, The regions
#      file): two-space JSON, members in the order version, current, networks; region, vpc, subnets; zone, subnet;
#      networks sorted by region and subnets by zone; one LF; UTF-8 with no byte order mark. It writes a temp file
#      in the same folder, then moves it over regions.json.
#   7. Reads it back and checks its bytes are those meant. If the check fails it puts the saved copy back, or
#      removes the file when there was none before, and exits 5. An exception in steps 5 to 7 is undone the same
#      way, and its own text, which can name a path, MUST NOT be printed: it prints one fixed line and exits 5.
#
# -HomeDir and -Aws are for its test (scripts/test-set-v111-us-east-2-zones.ps1), which points them at a throwaway
# home and a stand-in AWS CLI; Terry runs it without either.
param(
  [string]$HomeDir = $env:USERPROFILE,
  [string]$Aws = 'C:\Program Files\Amazon\AWSCLIV2\aws.exe'
)
$ErrorActionPreference = 'Stop'
$region = 'us-east-2'
$dir = Join-Path $HomeDir '.agentspace'
$paramsFile = Join-Path $dir 'stack-parameters.json'
$file = Join-Path $dir 'regions.json'
$copyName = 'regions.json.before-v1.11'
$copy = Join-Path $dir $copyName
$utf8 = [Text.UTF8Encoding]::new($false)

# The shapes of docs/state.md, The regions file.
$regionShape = '^[a-z]{2}(-[a-z]+)+-[0-9]{1,2}\z'
$vpcShape = '^vpc-[0-9a-f]{8,17}\z'
$subnetShape = '^subnet-[0-9a-f]{8,17}\z'

function Stop-Refused([string]$Why) {
  Write-Output "Refused: $Why Nothing written."
  exit 4
}

# One read-only call, its JSON answer parsed. Its stderr is dropped, since the CLI's own text can hold an ID.
function Invoke-AwsRead([string]$Service, [string]$Operation, [string[]]$Rest, [string]$What) {
  $text = & $Aws $Service $Operation --region $region --output json @Rest 2>$null
  if ($LASTEXITCODE -ne 0) { Stop-Refused "the AWS CLI could not read $What (exit code $LASTEXITCODE; is the sign-in current?)." }
  try { return (($text -join "`n") | ConvertFrom-Json -AsHashtable -DateKind String) }
  catch { Stop-Refused "the AWS CLI's answer for $What is not JSON." }
}

# ---- 1. The stack parameters' subnet ----
if (-not (Test-Path -LiteralPath $paramsFile -PathType Leaf)) { Stop-Refused 'stack-parameters.json does not exist.' }
try { $params = Get-Content -LiteralPath $paramsFile -Raw | ConvertFrom-Json -AsHashtable -DateKind String }
catch { Stop-Refused 'stack-parameters.json is not JSON.' }
if ($params -isnot [Collections.IDictionary] -or $params['version'] -ne 0 -or $params['parameters'] -isnot [Collections.IDictionary]) {
  Stop-Refused 'stack-parameters.json is not version 0 with a parameters object.'
}
$ownSubnet = $params['parameters']['SubnetId']
if ($ownSubnet -isnot [string] -or $ownSubnet -cnotmatch $subnetShape) { Stop-Refused "stack-parameters.json's SubnetId is missing or not a subnet ID." }

# ---- 2. The subnet's VPC, its subnets and its route tables ----
$own = @((Invoke-AwsRead 'ec2' 'describe-subnets' @('--subnet-ids', $ownSubnet) "the stack parameters' subnet")['Subnets'])
if ($own.Count -ne 1 -or $own[0]['VpcId'] -isnot [string] -or $own[0]['VpcId'] -cnotmatch $vpcShape) {
  Stop-Refused "the stack parameters' subnet was found $($own.Count) times, or has no VPC ID."
}
$vpc = $own[0]['VpcId']
$byVpc = "Name=vpc-id,Values=$vpc"
$subnets = @((Invoke-AwsRead 'ec2' 'describe-subnets' @('--filters', $byVpc) "the VPC's subnets")['Subnets'])
$tables = @((Invoke-AwsRead 'ec2' 'describe-route-tables' @('--filters', $byVpc) "the VPC's route tables")['RouteTables'])

# ---- 3. The candidates, one a zone ----
function Test-RoutedToIgw($Table) {
  foreach ($route in @($Table['Routes'])) {
    if ($route -is [Collections.IDictionary] -and $route['DestinationCidrBlock'] -ceq '0.0.0.0/0' -and
      $route['GatewayId'] -is [string] -and $route['GatewayId'].StartsWith('igw-', [StringComparison]::Ordinal)) { return $true }
  }
  return $false
}
$mainTable = $null
$tableOf = @{}
foreach ($t in $tables) {
  foreach ($assoc in @($t['Associations'])) {
    if ($assoc -isnot [Collections.IDictionary]) { continue }
    if ($assoc['Main'] -eq $true) { $mainTable = $t }
    if ($assoc['SubnetId'] -is [string]) { $tableOf[$assoc['SubnetId']] = $t }
  }
}
$zones = [Collections.Generic.SortedDictionary[string, object]]::new([StringComparer]::Ordinal)
foreach ($s in $subnets) {
  $zone = $s['AvailabilityZone']
  $id = $s['SubnetId']
  if ($zone -isnot [string] -or $id -isnot [string] -or $s['VpcId'] -cne $vpc) { Stop-Refused 'a subnet of the VPC has no zone, no ID or another VPC.' }
  if (-not $zones.ContainsKey($zone)) { $zones[$zone] = [Collections.Generic.List[string]]::new() }
  $table = if ($tableOf.ContainsKey($id)) { $tableOf[$id] } else { $mainTable }
  if ($s['MapPublicIpOnLaunch'] -eq $true -and $null -ne $table -and (Test-RoutedToIgw $table)) { $zones[$zone].Add($id) }
}
$candidates = 0
$badZones = 0
foreach ($z in $zones.Keys) {
  $candidates += $zones[$z].Count
  if ($zones[$z].Count -ne 1) { $badZones++ }
}
if ($candidates -eq 0) { Stop-Refused "no public subnet routed to an internet gateway was found among the VPC's $($subnets.Count) subnets." }
if ($badZones -gt 0) { Stop-Refused "$badZones of the VPC's $($zones.Count) zones have other than exactly one public subnet routed to an internet gateway." }
$mine = [ordered]@{ Region = $region; Vpc = $vpc; Subnets = @() }
foreach ($z in $zones.Keys) {
  $id = $zones[$z][0]
  if ($z -cnotmatch ('^' + [regex]::Escape($region) + '[a-z]\z') -or $id -cnotmatch $subnetShape) { Stop-Refused 'a zone or a subnet ID is not of its form.' }
  $mine.Subnets += , [ordered]@{ Zone = $z; Subnet = $id }
}
if ($vpc -cnotmatch $vpcShape) { Stop-Refused 'the VPC ID is not of its form.' }

# ---- 4. regions.json as it is ----
# Read as strictly as agentspace-state's reader (docs/state.md, The regions file): UTF-8 after an optional byte
# order mark, one JSON value, exactly the members named, case-sensitive, none twice, version the integer 0,
# networks and each subnets real arrays, each value of its shape, no region and no zone twice. Anything else is
# refused, and nothing is written.
function Test-Members($Element, [string[]]$Names) {
  if ($Element.ValueKind -ne [Text.Json.JsonValueKind]::Object) { return $false }
  $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
  foreach ($prop in $Element.EnumerateObject()) {
    if ($Names -cnotcontains $prop.Name -or -not $seen.Add($prop.Name)) { return $false }
  }
  return $seen.Count -eq $Names.Count
}
function Get-JsonString($Element, [string]$Name, [string]$Shape) {
  $v = $Element.GetProperty($Name)
  if ($v.ValueKind -ne [Text.Json.JsonValueKind]::String) { return $null }
  $t = $v.GetString()
  if ($t -cnotmatch $Shape) { return $null }
  return $t
}
$current = $region
$networks = [Collections.Generic.List[object]]::new()
$hadFile = Test-Path -LiteralPath $file
if ($hadFile) {
  if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { Stop-Refused 'regions.json is not a file.' }
  $notForm = "regions.json is not in agentspace's form."
  $strict = [Text.UTF8Encoding]::new($false, $true)
  try { $raw = [IO.File]::ReadAllBytes($file) } catch { Stop-Refused 'regions.json could not be read.' }
  $at = if ($raw.Length -ge 3 -and $raw[0] -eq 0xEF -and $raw[1] -eq 0xBB -and $raw[2] -eq 0xBF) { 3 } else { 0 }
  try { $json = $strict.GetString($raw, $at, $raw.Length - $at); $parsed = [Text.Json.JsonDocument]::Parse($json) }
  catch { Stop-Refused 'regions.json is not JSON.' }
  $root = $parsed.RootElement
  if (-not (Test-Members $root @('version', 'current', 'networks'))) { Stop-Refused $notForm }
  $ver = $root.GetProperty('version')
  [long]$verValue = -1
  if ($ver.ValueKind -ne [Text.Json.JsonValueKind]::Number -or -not $ver.TryGetInt64([ref]$verValue) -or $verValue -ne 0) { Stop-Refused $notForm }
  $current = Get-JsonString $root 'current' $regionShape
  if ($null -eq $current) { Stop-Refused $notForm }
  $list = $root.GetProperty('networks')
  if ($list.ValueKind -ne [Text.Json.JsonValueKind]::Array) { Stop-Refused $notForm }
  $seenRegions = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
  $seenZones = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
  foreach ($n in $list.EnumerateArray()) {
    if (-not (Test-Members $n @('region', 'vpc', 'subnets'))) { Stop-Refused $notForm }
    $nRegion = Get-JsonString $n 'region' $regionShape
    $nVpc = Get-JsonString $n 'vpc' $vpcShape
    $subList = $n.GetProperty('subnets')
    if ($null -eq $nRegion -or $null -eq $nVpc -or $subList.ValueKind -ne [Text.Json.JsonValueKind]::Array -or $subList.GetArrayLength() -lt 1) { Stop-Refused $notForm }
    if (-not $seenRegions.Add($nRegion)) { Stop-Refused $notForm }
    $zoneShape = '^' + [regex]::Escape($nRegion) + '[a-z]\z'
    $subs = @()
    foreach ($sub in $subList.EnumerateArray()) {
      if (-not (Test-Members $sub @('zone', 'subnet'))) { Stop-Refused $notForm }
      $sZone = Get-JsonString $sub 'zone' $zoneShape
      $sId = Get-JsonString $sub 'subnet' $subnetShape
      if ($null -eq $sZone -or $null -eq $sId -or -not $seenZones.Add($sZone)) { Stop-Refused $notForm }
      $subs += , [ordered]@{ Zone = $sZone; Subnet = $sId }
    }
    $networks.Add([ordered]@{ Region = $nRegion; Vpc = $nVpc; Subnets = $subs })
  }
  $parsed.Dispose()
  if ($seenRegions.Contains($region)) { Stop-Refused 'regions.json already lists us-east-2.' }
}
if (Test-Path -LiteralPath $copy) { Stop-Refused "$copyName already exists." }

# ---- 5 to 7, each failure undone ----
# From the saved copy on, an exception prints a fixed message, never its own text (which can name a path), and puts
# regions.json back as it was: the saved copy back over it, or the new file removed when there was none before.
$copied = $false
$temp = Join-Path $dir ('regions.json.' + [guid]::NewGuid().ToString('N') + '.tmp')
function Undo-Write {
  try {
    if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp -Force }
    if ($hadFile -and -not $copied) {
      if (Test-Path -LiteralPath $copy) { Remove-Item -LiteralPath $copy -Force }
      return 'regions.json was not changed.'
    }
    if ($hadFile) { Copy-Item -LiteralPath $copy -Destination $file -Force; return 'The saved copy was put back.' }
    if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file -Force }
    return 'The file was removed, as there was none before.'
  }
  catch { return "It could not be undone; regions.json MUST be checked by hand against $copyName." }
}
try {
  # ---- 5. The saved copy ----
  if ($hadFile) { Copy-Item -LiteralPath $file -Destination $copy; $copied = $true }

  # ---- 6. The new regions.json, in the writer's bytes ----
  $networks.Add($mine)
  $ordinal = [StringComparer]::Ordinal
  $sorted = [Collections.Generic.List[object]]::new()
  foreach ($n in $networks) { $sorted.Add($n) }
  $sorted.Sort([Comparison[object]] { param($a, $b) $ordinal.Compare($a.Region, $b.Region) })
  $lines = [Collections.Generic.List[string]]::new()
  $lines.Add('{'); $lines.Add('  "version": 0,'); $lines.Add('  "current": "' + $current + '",')
  $lines.Add('  "networks": [')
  for ($i = 0; $i -lt $sorted.Count; $i++) {
    $n = $sorted[$i]
    $subs = [Collections.Generic.List[object]]::new()
    foreach ($s in @($n.Subnets)) { $subs.Add($s) }
    $subs.Sort([Comparison[object]] { param($a, $b) $ordinal.Compare($a.Zone, $b.Zone) })
    $lines.Add('    {'); $lines.Add('      "region": "' + $n.Region + '",'); $lines.Add('      "vpc": "' + $n.Vpc + '",'); $lines.Add('      "subnets": [')
    for ($j = 0; $j -lt $subs.Count; $j++) {
      $lines.Add('        {'); $lines.Add('          "zone": "' + $subs[$j].Zone + '",'); $lines.Add('          "subnet": "' + $subs[$j].Subnet + '"')
      $lines.Add('        }' + $(if ($j -lt $subs.Count - 1) { ',' } else { '' }))
    }
    $lines.Add('      ]'); $lines.Add('    }' + $(if ($i -lt $sorted.Count - 1) { ',' } else { '' }))
  }
  $lines.Add('  ]'); $lines.Add('}')
  $text = ($lines -join "`n") + "`n"
  $bytes = $utf8.GetBytes($text)
  if (-not (Test-Path -LiteralPath $dir -PathType Container)) { [void](New-Item -ItemType Directory -Path $dir) }
  [IO.File]::WriteAllBytes($temp, $bytes)
  Move-Item -LiteralPath $temp -Destination $file -Force

  # ---- 7. The read-back ----
  $back = [IO.File]::ReadAllBytes($file)
  $same = [Convert]::ToBase64String($back) -ceq [Convert]::ToBase64String($bytes)
}
catch {
  $undo = Undo-Write
  Write-Output "Failed: regions.json could not be written. $undo"
  exit 5
}
if (-not $same) {
  $undo = Undo-Write
  Write-Output "Check failed: regions.json does not read back as written. $undo"
  exit 5
}
$otherCount = $sorted.Count - 1
$keptCurrent = if ($hadFile) { 'yes' } else { 'no file before; us-east-2' }
Write-Output "Done. us-east-2 recorded with $($mine.Subnets.Count) zones, one public subnet each, of the VPC's $($subnets.Count) subnets. Other networks kept: $otherCount. Current region kept: $keptCurrent. Saved copy made: $(if ($hadFile) { 'yes' } else { 'no, there was no file' })."
exit 0
