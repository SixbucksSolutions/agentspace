#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Shared code for the checks of the operator's commands per host (docs/operator.md, "Which host a
# command acts on", "Which checks show it"): test-unmet-host-commands*.ps1 and
# test-unmet-host-deploy*.ps1 in conformance/operator/ (E0.07-T04-S02, card #0156). It dot-sources
# helpers.ps1 and so the harness, which starts every program and makes every home. This file starts no
# program under test itself and loads no program's code.
#
# What it gives: one fixture in a throwaway home (stand-ins for `aws`, `ssh` and `scp` that log every
# call and answer from files beside them, the host registry, the stack parameters file, the user's
# public key, an empty PATH folder so that `go` is never found), and a case runner that runs the
# operator once and compares its calls, its stderr, its exit code and what it wrote.
#
# The stand-ins write only beside themselves, under the home's standins folder (docs/conformance.md,
# "The program under test is untrusted": a stand-in's own writes). Every other write and delete that
# this file makes calls Assert-ConformancePath as the path argument of that very call.
. (Join-Path $PSScriptRoot 'helpers.ps1')
. (Join-Path $PSScriptRoot '..\console-name-common.ps1')
. (Join-Path $PSScriptRoot '..\credential-common.ps1')

# Made-up identifiers. None matches i-0[0-9a-f]{8,16}, and none is a real one.
$script:IdBox = 'i-1234567890abcdef0'
$script:IdA = 'i-fedcba9876543210f'
$script:IdB = 'i-2b2b2b2b2b2b2b2b2'
$script:IdC = 'i-3c3c3c3c3c3c3c3c3'
$script:IdNew = 'i-4d4d4d4d4d4d4d4d4'
$script:Fx = $null

# The volume made up for an instance: the same digits, with the volume prefix.
function Get-VolumeOf([string]$InstanceId) { 'vol-' + $InstanceId.Substring(2) }

# ---- The stand-ins' scripts. Each is a PowerShell 7 script that a .cmd starts, so that it sees its
# arguments as a program would. ----

# The aws stand-in. Each call is logged as one JSON line: its start time, its arguments, and what
# existed when it arrived (the alias files in agentspace.d, the hosts that hold a certificate, the
# host registry's text, the folders in the operator's folder, the projects whose provision.lock is held
# (`plHeld`, which the ssh and scp stand-ins log too), and for `cloudformation deploy` the
# template's path and the folder it is in). It answers from aws-scenario.json beside it: a key is
# "<service> <operation>", optionally followed by one argument's value (a stack name, an instance ID,
# a volume ID), and its value is a list of steps {out, err, code}; each call takes the next step of
# the first key that matches, and the last step repeats. A call with no key exits 0 with no output, but
# for the three `ssm` calls of a finished patch check, which get the answers of a host that is patched,
# and for `ssm get-parameter`, which gets the made-up image of the all-zero form that no real image has
# (docs/operator.md, deploy, step 3; dev lead, 2026-11-28, for v1.0-T00, pin L2). A case that gives a key
# of its own for it keeps its answer, and the name of the parameter is asserted by the case's calls, never
# by this default.
#
# A call by filter (`Name=instance-id,Values=a,b`, `Name=volume-id,Values=a,b`, `Key=InstanceIds,Values=a,b`;
# E1.13-T01-S03, D191 I1) is answered, when no key for the whole call matches, from the per-ID keys of the IDs
# it names, as AWS would answer it: the answer holds the elements of those documents, in the order the IDs are
# named, and an ID with no key of its own is absent. A named ID whose step fails fails the whole call with that
# step's text, since a call has one result. With no key for any ID named, the call is answered as any other
# call with no key, and the `ssm` default names each ID asked.
$script:AwsStandInScript = @'
$dir = $PSScriptRoot
$a = @($args | ForEach-Object { [string]$_ })
$k = $a[0] + ' ' + $a[1]
$up = $env:USERPROFILE
$entry = [ordered]@{ t = [string][DateTime]::UtcNow.Ticks; a = $a }
$ad = Join-Path $env:AGENTSPACE_SSH_DIR 'agentspace.d'
$entry.aliases = @(if (Test-Path -LiteralPath $ad) { Get-ChildItem -LiteralPath $ad -File | ForEach-Object { $_.Name } })
$entry.certs = @(Get-ChildItem -Path (Join-Path $up '.agentspace\hosts\*\id_ed25519-cert.pub') -ErrorAction SilentlyContinue | ForEach-Object { $_.Directory.Name })
$entry.plHeld = @(Get-ChildItem -Path (Join-Path $up '.agentspace\hosts\*\provision.lock') -File -ErrorAction SilentlyContinue | ForEach-Object {
    $held = $false
    try { [IO.FileStream]::new($_.FullName, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None).Dispose() } catch [IO.IOException] { $held = $true } catch { }
    if ($held) { $_.Directory.Name }
  })
# Whether the lease state lock is held when the call arrives (E1.05-T02-S01: a `down -Unleased` MUST let it go before any call).
# The folder is the operator's: AGENTSPACE_STATE_DIR when it is set, else <profile>\.agentspace (docs/state.md).
$sd = if ($env:AGENTSPACE_STATE_DIR) { $env:AGENTSPACE_STATE_DIR } else { Join-Path $up '.agentspace' }
$ll = Join-Path $sd 'leases.lock'
$entry.llHeld = $false
if (Test-Path -LiteralPath $ll -PathType Leaf) {
  try { [IO.FileStream]::new($ll, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None).Dispose() } catch [IO.IOException] { $entry.llHeld = $true } catch { }
}
$hf = Join-Path $up '.agentspace\hosts.json'
$entry.hosts = if (Test-Path -LiteralPath $hf -PathType Leaf) { [IO.File]::ReadAllText($hf) } else { $null }
$opd = Join-Path $up '.agentspace\operator'
$entry.ops = @(if (Test-Path -LiteralPath $opd -PathType Container) { Get-ChildItem -LiteralPath $opd -Force | ForEach-Object { $_.Name } })
if ($k -eq 'cloudformation deploy') {
  $i = [array]::IndexOf($a, '--template-file')
  if ($i -ge 0 -and $i + 1 -lt $a.Count) {
    $t = $a[$i + 1]
    $p = Split-Path -Parent $t
    $op = Split-Path -Parent $p
    $entry.tpl = [ordered]@{
      path = $t
      exists = [bool](Test-Path -LiteralPath $t -PathType Leaf)
      name = (Split-Path -Leaf $t)
      parentLeaf = (Split-Path -Leaf $p)
      opLeaf = (Split-Path -Leaf $op)
      marker = [bool](Test-Path -LiteralPath (Join-Path $op 'conformance-marker.txt'))
      siblings = @(if (Test-Path -LiteralPath $op -PathType Container) { Get-ChildItem -LiteralPath $op -Force | ForEach-Object { $_.Name } })
      size = $(if (Test-Path -LiteralPath $t -PathType Leaf) { (Get-Item -LiteralPath $t).Length } else { -1 })
    }
  }
}
[IO.File]::AppendAllText((Join-Path $dir 'aws-args.log'), ((ConvertTo-Json -Compress -Depth 6 -InputObject $entry) + "`n"))
$scn = $null
$f = Join-Path $dir 'aws-scenario.json'
if (Test-Path -LiteralPath $f) { $scn = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($f)) }
$cands = [System.Collections.Generic.List[string]]::new()
$named = @()
for ($j = 2; $j -lt $a.Count; $j++) {
  if ($a[$j] -match '^(Name=instance-id|Name=volume-id|Key=InstanceIds),Values=(.+)$') { $named = @($Matches[2] -split ',') }
  if ($a[$j] -match '^Key=InstanceIds,Values=(.+)$') { $cands.Add($k + ' ' + $Matches[1]) } else { $cands.Add($k + ' ' + $a[$j]) }
}
$cands.Add($k)
# The read of what a region's new hosts share (docs/operator.md, What a new host shares; #0646) is answered by keys of
# its own alone, "cloudformation describe-stacks agentspace-shared <region>" and then the same with no region: a key for
# every stack never answers it. With neither, it is answered as AWS answers for a stack that is not there, so that a
# host's stack makes its own role and group.
$shared = ($k -ceq 'cloudformation describe-stacks' -and $a -ccontains 'agentspace-shared')
if ($shared) {
  $cands.Clear()
  $ri = [array]::IndexOf($a, '--region')
  if ($ri -ge 0 -and $ri + 1 -lt $a.Count) { $cands.Add("$k agentspace-shared $($a[$ri + 1])") }
  $cands.Add("$k agentspace-shared")
}
$match = $null
if ($null -ne $scn) { foreach ($c in $cands) { if ($null -ne $scn.PSObject.Properties[$c]) { $match = $c; break } } }
# Takes the next step of a key, the last one repeating. A step MAY replace a file before it answers
# (E1.08-T01-S01): moveFrom, when it is there, is renamed over moveTo, done before the call ends, so a program
# that reads moveTo after the call finds the whole file. A case uses it to change the lease state file during
# `ec2 wait`. A step with `await` answers once that file is there, or after a minute: the program cannot go on to its next
# write until the case has taken the lock that the write needs (Start-LockHolder).
function Get-NextStep([string]$Key) {
  $steps = @($scn.PSObject.Properties[$Key].Value)
  $countFile = Join-Path $dir ('aws-count-' + ($Key -replace '[^A-Za-z0-9]', '_') + '.txt')
  $n = 0
  if (Test-Path -LiteralPath $countFile) { $n = [int]([IO.File]::ReadAllText($countFile).Trim()) }
  [IO.File]::WriteAllText($countFile, [string]($n + 1))
  $step = $steps[[Math]::Min($n, $steps.Count - 1)]
  if ($step.moveFrom -and $step.moveTo -and (Test-Path -LiteralPath $step.moveFrom -PathType Leaf)) { [IO.File]::Move([string]$step.moveFrom, [string]$step.moveTo, $true) }
  if ($step.await) {
    $until = [DateTime]::UtcNow.AddSeconds(60)
    while (-not [IO.File]::Exists([string]$step.await) -and [DateTime]::UtcNow -lt $until) { [Threading.Thread]::Sleep(20) }
  }
  $step
}
function Write-Step($Step) {
  if ($Step.err) { [Console]::Error.Write([string]$Step.err); [Console]::Error.Flush() }
  if ($Step.out) { [Console]::Out.Write([string]$Step.out); [Console]::Out.Flush() }
  exit ([int]$Step.code)
}
if ($null -eq $match -and $null -ne $scn -and $named.Count -gt 0) {
  $known = @($named | Where-Object { $null -ne $scn.PSObject.Properties["$k $_"] })
  if ($known.Count -gt 0) {
    $member = switch ($k) { 'ec2 describe-instances' { 'Reservations' } 'ec2 describe-volumes' { 'Volumes' } default { 'InstanceInformationList' } }
    $elements = [System.Collections.Generic.List[string]]::new()
    foreach ($id in $known) {
      $step = Get-NextStep "$k $id"
      if ([int]$step.code -ne 0) { Write-Step $step }
      try { $doc = [System.Text.Json.JsonDocument]::Parse([string]$step.out) } catch { Write-Step $step }
      $list = [System.Text.Json.JsonElement]::new()
      if ($doc.RootElement.TryGetProperty($member, [ref]$list)) { foreach ($e in $list.EnumerateArray()) { $elements.Add($e.GetRawText()) } }
    }
    [Console]::Out.Write('{"' + $member + '":[' + ($elements -join ',') + ']}'); [Console]::Out.Flush()
    exit 0
  }
}
if ($null -eq $match -and $shared) {
  [Console]::Error.Write('An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id agentspace-shared does not exist'); [Console]::Error.Flush()
  exit 254
}
if ($null -eq $match) {
  # The defaults of the three Session Manager calls of a patch check that has finished (docs/operator.md,
  # Calls by command; The patch wait): a case that gives a key of its own for one of them keeps its answer.
  # A call that names IDs is told that each of them is online.
  $default = switch ($k) {
    'ssm describe-instance-information' {
      if ($named.Count -gt 0) { '{"InstanceInformationList":[' + (($named | ForEach-Object { '{"InstanceId":"' + $_ + '","PingStatus":"Online"}' }) -join ',') + ']}' }
      else { '{"InstanceInformationList":[{"PingStatus":"Online"}]}' }
    }
    'ssm send-command' { '{"Command":{"CommandId":"00000000-0000-0000-0000-000000000000"}}' }
    'ssm get-command-invocation' { '{"Status":"Success","StandardOutputContent":"patched\n"}' }
    'ssm get-parameter' { '{"Parameter":{"Value":"ami' + '-' + ('0' * 17) + '"}}' }
    default { $null }
  }
  if ($null -ne $default) { [Console]::Out.Write($default); [Console]::Out.Flush() }
  exit 0
}
Write-Step (Get-NextStep $match)
'@

# The ssh stand-in. It drains its stdin to ssh-stdin-<n>.bin, logs its arguments and what existed when
# it arrived (the alias files, the hosts that hold a certificate), and answers from ans-ssh.json beside
# it ({out, err, code}, default exit 0). A push (BatchMode=yes among its arguments) is answered as the
# host answers it (docs/operator.md, "What the host does"): the SHA-256 of the normalized content, then
# `zone <zone>` when AGENTSPACE_TIMEZONE names one, and exit 0. With no ans-ssh.json, the first connection of a
# set-up, a `sync` or a `bootstrap`, is answered with the lines of a healthy run (#0647, #0652; docs/operator.md,
# provision, step 7): the program would otherwise take it for lost and connect again.
$script:SshStandInScript = @'
$dir = $PSScriptRoot
$a = @($args | ForEach-Object { [string]$_ })
$m = [IO.MemoryStream]::new()
[Console]::OpenStandardInput().CopyTo($m)
$bytes = $m.ToArray()
# Two connections run at the same time, so one stand-in at a time takes a number and writes the logs.
$one = $null
while ($null -eq $one) { try { $one = [IO.FileStream]::new((Join-Path $dir 'one-at-a-time'), [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None) } catch [IO.IOException] { [Threading.Thread]::Sleep(20) } }
$n = @(Get-ChildItem -LiteralPath $dir -Filter 'ssh-stdin-*.bin').Count + 1
[IO.File]::WriteAllBytes((Join-Path $dir "ssh-stdin-$n.bin"), $bytes)
$up = $env:USERPROFILE
$entry = [ordered]@{ t = [string][DateTime]::UtcNow.Ticks; a = $a; n = $n }
$ad = Join-Path $env:AGENTSPACE_SSH_DIR 'agentspace.d'
$entry.aliases = @(if (Test-Path -LiteralPath $ad) { Get-ChildItem -LiteralPath $ad -File | ForEach-Object { $_.Name } })
$entry.certs = @(Get-ChildItem -Path (Join-Path $up '.agentspace\hosts\*\id_ed25519-cert.pub') -ErrorAction SilentlyContinue | ForEach-Object { $_.Directory.Name })
$entry.plHeld = @(Get-ChildItem -Path (Join-Path $up '.agentspace\hosts\*\provision.lock') -File -ErrorAction SilentlyContinue | ForEach-Object {
    $held = $false
    try { [IO.FileStream]::new($_.FullName, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None).Dispose() } catch [IO.IOException] { $held = $true } catch { }
    if ($held) { $_.Directory.Name }
  })
$entry.nested = [string]$env:AGENTSPACE_NESTED
# Whether AGENTSPACE_NO_START is `1` when the ssh starts, and no other value of it (E1.08-T01-S01; never a value is logged).
$entry.noStart = ([string]$env:AGENTSPACE_NO_START -ceq '1')
[IO.File]::AppendAllText((Join-Path $dir 'ssh-args.log'), ((ConvertTo-Json -Compress -Depth 6 -InputObject $entry) + "`n"))
$one.Dispose()
if ($a -contains 'BatchMode=yes') {
  $text = [Text.Encoding]::UTF8.GetString($bytes).Replace("`r", '')
  if ($text.Length -gt 0 -and $text[0] -eq [char]0xFEFF) { $text = $text.Substring(1) }
  $lines = @($text -split "`n" | Where-Object { $_ -ne '' })
  $norm = (($lines -join "`n") + "`n")
  $hash = [BitConverter]::ToString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($norm))).Replace('-', '').ToLowerInvariant()
  [Console]::Out.Write($hash + '  -' + "`n")
  if ($env:AGENTSPACE_TIMEZONE) { [Console]::Out.Write('zone ' + $env:AGENTSPACE_TIMEZONE + "`n") }
  exit 0
}
$f = Join-Path $dir 'ans-ssh.json'
if (Test-Path -LiteralPath $f) {
  $s = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($f))
  if ($null -ne $s.on -and @($s.on) -notcontains $n) { exit 0 }
  if ($s.setupOnly) {
    # A set-up's connection, of a Linux host by its command and of a Windows host by the copy's name in its script.
    $last = if ($a.Count -ge 1) { [string]$a[$a.Count - 1] } else { '' }
    $enc = [regex]::Match($last, '-EncodedCommand ([A-Za-z0-9+/]+)')
    $text = if ($enc.Success) { [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($enc.Groups[1].Value)) } else { $last }
    if ($text -cnotmatch $(if ($enc.Success) { '\.agentspace-setup-[a-z0-9]{10}' } else { 'agentspace-setup' })) { exit 0 }
  }
  if ($s.err) { [Console]::Error.Write([string]$s.err); [Console]::Error.Flush() }
  if ($s.out) { [Console]::Out.Write([string]$s.out); [Console]::Out.Flush() }
  exit ([int]$s.code)
}
# A set-up's connection, of a Linux host by its command and of a Windows host by the copy's name in its encoded script.
$setup = $false
if ($a.Count -ge 1) {
  $last = [string]$a[$a.Count - 1]
  $enc = [regex]::Match($last, '-EncodedCommand ([A-Za-z0-9+/]+)')
  if ($enc.Success) { $setup = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($enc.Groups[1].Value)) -cmatch '\.agentspace-setup-[a-z0-9]{10}' }
  else { $setup = $last -cmatch 'agentspace-setup' }
}
if ($setup) {
  $lines = @('begun 1') + @(foreach ($step in 'install', 'patch', 'bootstrap', 'swap', 'rules') { "step $step"; "done $step 1" }) + @('finished 5')
  foreach ($line in $lines) { [Console]::Out.Write("agentspace-setup: $line`n") }
}
exit 0
'@

# The scp stand-in. It logs its arguments and, for each argument that is a local Windows path, whether
# it exists, whether it is a folder, how many files are in it, the leaf of its folder, and whether the
# operator's folder holds the check's marker file (so the path is shown to be under this home's
# operator folder). It answers from ans-scp.json beside it ({out, err, code}, default exit 0).
$script:ScpStandInScript = @'
$dir = $PSScriptRoot
$a = @($args | ForEach-Object { [string]$_ })
$up = $env:USERPROFILE
$entry = [ordered]@{ t = [string][DateTime]::UtcNow.Ticks; a = $a }
$ad = Join-Path $env:AGENTSPACE_SSH_DIR 'agentspace.d'
$entry.aliases = @(if (Test-Path -LiteralPath $ad) { Get-ChildItem -LiteralPath $ad -File | ForEach-Object { $_.Name } })
$entry.certs = @(Get-ChildItem -Path (Join-Path $up '.agentspace\hosts\*\id_ed25519-cert.pub') -ErrorAction SilentlyContinue | ForEach-Object { $_.Directory.Name })
$entry.plHeld = @(Get-ChildItem -Path (Join-Path $up '.agentspace\hosts\*\provision.lock') -File -ErrorAction SilentlyContinue | ForEach-Object {
    $held = $false
    try { [IO.FileStream]::new($_.FullName, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None).Dispose() } catch [IO.IOException] { $held = $true } catch { }
    if ($held) { $_.Directory.Name }
  })
$locals = @()
foreach ($x in $a) {
  if ($x -match '^[A-Za-z]:\\') {
    $isDir = [bool](Test-Path -LiteralPath $x -PathType Container)
    $p = Split-Path -Parent $x
    $op = if ($p) { Split-Path -Parent $p } else { '' }
    $locals += [ordered]@{
      path = $x
      exists = [bool](Test-Path -LiteralPath $x)
      isDir = $isDir
      files = $(if ($isDir) { @(Get-ChildItem -LiteralPath $x -Recurse -File -Force).Count } else { -1 })
      parentLeaf = $(if ($p) { Split-Path -Leaf $p } else { '' })
      opLeaf = $(if ($op) { Split-Path -Leaf $op } else { '' })
      marker = $(if ($op) { [bool](Test-Path -LiteralPath (Join-Path $op 'conformance-marker.txt')) } else { $false })
    }
  }
}
$entry.locals = @($locals)
# Two connections run at the same time, so one stand-in at a time takes a number and writes the logs.
$one = $null
while ($null -eq $one) { try { $one = [IO.FileStream]::new((Join-Path $dir 'one-at-a-time'), [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None) } catch [IO.IOException] { [Threading.Thread]::Sleep(20) } }
[IO.File]::AppendAllText((Join-Path $dir 'scp-args.log'), ((ConvertTo-Json -Compress -Depth 6 -InputObject $entry) + "`n"))
$one.Dispose()
$f = Join-Path $dir 'ans-scp.json'
if (Test-Path -LiteralPath $f) {
  $s = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($f))
  if ($s.err) { [Console]::Error.Write([string]$s.err); [Console]::Error.Flush() }
  if ($s.out) { [Console]::Out.Write([string]$s.out); [Console]::Out.Flush() }
  exit ([int]$s.code)
}
exit 0
'@

# ---- The fixture ----

# Writes the stand-ins and the files every case starts from into the home, and keeps what the cases
# need in $script:Fx. -Push also writes a fake localswim receipt and a fake DPAPI-protected Bot
# credential for the current user (as test-unmet-push.ps1 does), so that a push is considered.
function Initialize-HostFixture {
  param([Parameter(Mandatory)]$ConformanceHome, [switch]$Push)
  $h = $ConformanceHome
  $pwsh = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
  $mk = {
    param($Name, $Script)
    $cmd = New-OperatorStandIn -ConformanceHome $h -Name $Name -Body @(('"' + $pwsh + '" -NoProfile -File "%~dp0' + $Name + '-standin.ps1" %*'), 'exit /b %ERRORLEVEL%')
    $dir = Split-Path -Parent $cmd
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $dir "$Name-standin.ps1")), $Script)
    $cmd
  }
  $aws = & $mk 'aws' $script:AwsStandInScript
  $ssh = & $mk 'ssh' $script:SshStandInScript
  $scp = & $mk 'scp' $script:ScpStandInScript
  $standins = Split-Path -Parent $aws
  $emptyBin = Join-Path $h.Root 'emptybin'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $emptyBin) | Out-Null
  $agentspace = Join-Path $h.UserProfile '.agentspace'
  $fx = [pscustomobject]@{
    H = $h
    Program = Get-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD'
    Aws = $aws; Ssh = $ssh; Scp = $scp
    Standins = $standins
    Agentspace = $agentspace
    HostsFile = Join-Path $agentspace 'hosts.json'
    HostsLock = Join-Path $agentspace 'hosts.lock'
    HostsDir = Join-Path $agentspace 'hosts'
    OperatorDir = Join-Path $agentspace 'operator'
    ParamsFile = Join-Path $agentspace 'stack-parameters.json'
    PubKeyFile = Join-Path $h.UserProfile '.ssh\id_ed25519.pub'
    SshDir = $h.SshDir
    AliasDir = Join-Path $h.SshDir 'agentspace.d'
    CaDir = Join-Path $agentspace 'ca'
    RetiredFile = Join-Path $agentspace 'instance-id.json'
    Env = @{
      AGENTSPACE_AWS_CMD = $aws; AGENTSPACE_SSH_CMD = $ssh; AGENTSPACE_SCP_CMD = $scp
      PATH = ($emptyBin + ';' + (Join-Path $env:SystemRoot 'System32'))
    }
    Push = [bool]$Push
    Token = 'conformance-fake-token-' + [guid]::NewGuid().ToString('N').Substring(0, 20)
    BaseUrl = 'http://127.0.0.1:18811'
    PubKey = 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIEXAMPLEEXAMPLEEXAMPLEEXAMPLEEXAMPLEEXAMP user@example'
    SubnetValue = 'SUBNET_VALUE'
    VpcValue = 'VPC_VALUE'
  }
  $script:Fx = $fx
  if ($Push) {
    $lsDir = Join-Path $h.UserProfile 'AppData\Local\localswim-v2'
    $credDir = Join-Path $lsDir 'cred'
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $credDir) | Out-Null
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $lsDir 'service.json')), (ConvertTo-Json -Compress -InputObject @{ base = $fx.BaseUrl; credential_directory = $credDir }))
    $botText = ConvertTo-Json -Compress -InputObject ([ordered]@{ format = 'localswim-credential'; format_version = 1; role = 'bot'; token_dpapi_hex = (Get-ConformanceProtectedHex -Plain $fx.Token) })
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $credDir 'bot.json')), $botText)
  }
  return $fx
}

function Get-Sha256Hex([string]$Text) {
  [BitConverter]::ToString([Security.Cryptography.SHA256]::HashData([Text.UTF8Encoding]::new($false).GetBytes($Text))).Replace('-', '').ToLowerInvariant()
}

# ---- The host registry (docs/state.md, "The host registry") ----

# One record as text, its members in the order of the schema's table.
function New-HostRecord {
  param([Parameter(Mandatory)][string]$Project, [string]$State = 'ready', [string]$InstanceId = '', [string]$LastAttempt = '', [string]$Stack = '', [string]$InstanceType = 'm9g.xlarge', [switch]$NoInstanceType, [switch]$Typed, [string]$Region = '')
  if (-not $Stack) { $Stack = "agentspace-host-$Project" }
  $t = '{"project":"' + $Project + '"'
  # A writer omits us-east-2 (schemas/state/hosts.state.schema.json, region, written after platform).
  if ($Region -and $Region -cne 'us-east-2') { $t += ',"region":"' + $Region + '"' }
  $t += ',"stack":"' + $Stack + '","state":"' + $State + '"'
  if ($InstanceId) { $t += ',"instance_id":"' + $InstanceId + '"' }
  if (($State -ceq 'ready' -or $Typed) -and -not $NoInstanceType) { $t += ',"instance_type":"' + $InstanceType + '"' }
  if ($LastAttempt) { $t += ',"last_attempt_at":"' + $LastAttempt + '"' }
  $t + '}'
}
function New-BoxRecord([string]$InstanceId = $script:IdBox, [switch]$NoInstanceType) { New-HostRecord -Project 'swimcoach' -State 'ready' -InstanceId $InstanceId -NoInstanceType:$NoInstanceType }

# What a valid registry holds and a writer writes: the records in order, compact, UTF-8, one LF.
function Get-HostsBytes([string[]]$Records) {
  [Text.UTF8Encoding]::new($false).GetBytes('{"version":0,"hosts":[' + ($Records -join ',') + ']}' + "`n")
}
function Set-HostsFile([byte[]]$Bytes) {
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $script:Fx.H -Path $script:Fx.HostsFile), $Bytes)
}
function Set-HostsRecords([string[]]$Records) { Set-HostsFile (Get-HostsBytes $Records) }
function Get-FileBytesOrNull([string]$Path) { if (Test-Path -LiteralPath $Path -PathType Leaf) { , [IO.File]::ReadAllBytes($Path) } else { $null } }
# The text of one member of one project's record in a registry's text, or $null when the record or the
# member is not there (the member is a record's own, never another record's).
function Get-RecordMember([string]$HostsText, [string]$Project, [string]$Member) {
  if (-not $HostsText) { return $null }
  try { $d = ConvertFrom-Json -InputObject $HostsText -AsHashtable -ErrorAction Stop } catch { return $null }
  foreach ($r in @($d.hosts)) { if ($r.project -ceq $Project) { if ($r.ContainsKey($Member)) { return [string]$r[$Member] } else { return $null } } }
  $null
}
function Test-SameBytes($A, $B) {
  $x = if ($null -eq $A) { '' } else { [Convert]::ToBase64String([byte[]]$A) }
  $y = if ($null -eq $B) { '' } else { [Convert]::ToBase64String([byte[]]$B) }
  $x -ceq $y
}

# ---- The case's state ----

function Remove-HomePath([string]$Path) {
  if (Test-Path -LiteralPath $Path) { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $script:Fx.H -Path $Path) -Recurse -Force }
}
function New-HomeFolder([string]$Path) {
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $script:Fx.H -Path $Path) | Out-Null
}

# Puts every case back to its start: the stand-ins' logs and answers, the host registry (the box's
# record with the made-up instance ID), the stack parameters file and the user's public key as
# `deploy` reads them, and no host folder, alias, ssh config, operator folder or retired cache. The CA
# is kept: it belongs to the home.
function Reset-HostCase {
  Close-HostsLock
  Stop-CaseHolders
  Restore-Ca
  $fx = $script:Fx
  foreach ($f in Get-ChildItem -LiteralPath $fx.Standins -File -ErrorAction SilentlyContinue) {
    if ($f.Name -like '*.log' -or $f.Name -like 'aws-count-*' -or $f.Name -like 'ssh-stdin-*' -or $f.Name -like 'ans-*' -or $f.Name -like 'aws-scenario*') {
      Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $fx.H -Path $f.FullName) -Force
    }
  }
  # The stand-ins' own call counters are logs too; New-OperatorStandIn's lines go to *-calls.log.
  Remove-HomePath $fx.HostsFile
  Remove-HomePath $fx.HostsLock
  Remove-HomePath $fx.HostsDir
  Remove-HomePath $fx.OperatorDir
  Remove-HomePath $fx.RetiredFile
  Remove-HomePath $fx.AliasDir
  Remove-HomePath (Join-Path $fx.SshDir 'config')
  foreach ($g in Get-ChildItem -LiteralPath $fx.SshDir -File -Force -ErrorAction SilentlyContinue) {
    if ($g.Name -like 'config.agentspace-*') { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $fx.H -Path $g.FullName) -Force }
  }
  Set-HostsRecords @(New-BoxRecord)
  New-HomeFolder (Split-Path -Parent $fx.PubKeyFile)
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $fx.H -Path $fx.PubKeyFile), $fx.PubKey + "`r`n")
  Set-ParamsFile ('{"version":0,"parameters":{"SubnetId":"' + $fx.SubnetValue + '","VpcId":"' + $fx.VpcValue + '"}}')
  foreach ($f in Get-ChildItem -LiteralPath $fx.Agentspace -File -ErrorAction SilentlyContinue) {
    if ($f.Name -like 'localswim-pushed.json*' -or $f.Name -eq 'projects.json') { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $fx.H -Path $f.FullName) -Force }
  }
}
function Set-ParamsFile([string]$Text) {
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $script:Fx.H -Path $script:Fx.ParamsFile), $Text)
}

# Puts the answers of the stand-in aws for the next run: a hashtable of "<service> <operation>[ <value>]"
# to a list of steps. The scenario file is rewritten, and the call counters are forgotten.
function Set-AwsScenario([hashtable]$Scenario) {
  $fx = $script:Fx
  foreach ($f in Get-ChildItem -LiteralPath $fx.Standins -File -Filter 'aws-count-*' -ErrorAction SilentlyContinue) {
    Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $fx.H -Path $f.FullName) -Force
  }
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $fx.H -Path (Join-Path $fx.Standins 'aws-scenario.json')), (ConvertTo-Json -Depth 10 -Compress -InputObject $Scenario))
}
function Set-ProgramAnswer([ValidateSet('ssh', 'scp')][string]$Program, [string]$Out = '', [string]$Err = '', [int]$Code = 0, [int[]]$On = @(), [switch]$SetupOnly) {
  $doc = @{ out = $Out; err = $Err; code = $Code }
  # With -SetupOnly every ssh call that is no set-up's connection exits 0 and writes nothing.
  if ($SetupOnly) { $doc.setupOnly = $true }
  if ($PSBoundParameters.ContainsKey("On")) { $doc.on = @($On) }
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $script:Fx.H -Path (Join-Path $script:Fx.Standins "ans-$Program.json")), (ConvertTo-Json -Compress -InputObject $doc))
}
function New-Step([string]$Out = '', [string]$Err = '', [int]$Code = 0) { @{ out = $Out; err = $Err; code = $Code } }

# ---- Documents the stand-in aws answers with, in the JSON form the AWS CLI prints ----
function New-InstanceDoc {
  param([string]$Id = $script:IdBox, [string]$State = 'running', [string]$Type = 'm9g.xlarge', [string]$Launch = '2020-01-01T00:00:00+00:00')
  ConvertTo-Json -Compress -Depth 10 -InputObject ([ordered]@{ Reservations = @([ordered]@{ Instances = @([ordered]@{
          InstanceId = $Id; State = [ordered]@{ Name = $State }; LaunchTime = $Launch; InstanceType = $Type; RootDeviceName = '/dev/sda1'
          BlockDeviceMappings = @([ordered]@{ DeviceName = '/dev/sda1'; Ebs = [ordered]@{ VolumeId = (Get-VolumeOf $Id) } })
        }) }) })
}
function New-VolumesDoc([string]$Id = $script:IdBox, [long]$Size = 20) {
  ConvertTo-Json -Compress -Depth 10 -InputObject ([ordered]@{ Volumes = @([ordered]@{ VolumeId = (Get-VolumeOf $Id); Size = $Size; VolumeType = 'gp3' }) })
}
function New-SsmDoc([string]$Id = $script:IdBox, [string]$Ping = 'Online') {
  ConvertTo-Json -Compress -Depth 10 -InputObject ([ordered]@{ InstanceInformationList = @([ordered]@{ InstanceId = $Id; PingStatus = $Ping }) })
}
function New-StackDoc([string]$StackName = 'agentspace-host-swimcoach', [string]$Id = '', [string]$Status = 'CREATE_COMPLETE', [string]$InstanceType = 'm9g.xlarge') {
  $stack = [ordered]@{ StackName = $StackName; StackStatus = $Status }
  if ($Id) { $stack.Outputs = @([ordered]@{ OutputKey = 'InstanceId'; OutputValue = $Id }) } else { $stack.Outputs = @() }
  # The stack's InstanceType parameter, which every deploy reads back (docs/operator.md, deploy; pin P22).
  if ($InstanceType) { $stack.Parameters = @([ordered]@{ ParameterKey = 'InstanceType'; ParameterValue = $InstanceType }) }
  ConvertTo-Json -Compress -Depth 10 -InputObject ([ordered]@{ Stacks = @($stack) })
}

# The answers of a healthy host whose instance is $Id: running, launched long ago (so no wait), its
# volume, and Session Manager online. Added to a scenario by `+`.
function Get-HealthyAnswers {
  param([string]$Id = $script:IdBox, [string]$State = 'running', [string]$Type = 'm9g.xlarge', [long]$Size = 20, [string]$Ping = 'Online')
  @{
    "ec2 describe-instances $Id" = @(New-Step (New-InstanceDoc -Id $Id -State $State -Type $Type))
    "ec2 describe-volumes $(Get-VolumeOf $Id)" = @(New-Step (New-VolumesDoc -Id $Id -Size $Size))
    "ssm describe-instance-information $Id" = @(New-Step (New-SsmDoc -Id $Id -Ping $Ping))
  }
}
# The answer of a host's stack with nothing under way, which `grow` asks for before it changes the volume
# (docs/operator.md, grow; D252 A8). Added to a scenario as those are.
function Get-QuietStack([string]$Stack = 'agentspace-host-swimcoach') {
  @{ "cloudformation describe-stacks $Stack" = @(New-Step (New-StackDoc -StackName $Stack)) }
}

# ---- Reading what the stand-ins logged ----
function Read-JsonLog([string]$Path) {
  if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return @() }
  @(Get-Content -LiteralPath $Path | Where-Object { $_.Trim() -ne '' } | ForEach-Object {
      $o = ConvertFrom-Json -InputObject $_ -AsHashtable
      $o.a = @($o.a | ForEach-Object { [string]$_ })
      $o.Text = $o.a -join ' '
      [pscustomobject]$o
    })
}
function Get-AwsCalls { Read-JsonLog (Join-Path $script:Fx.Standins 'aws-args.log') }
function Get-SshCalls { Read-JsonLog (Join-Path $script:Fx.Standins 'ssh-args.log') }
function Get-ScpCalls { Read-JsonLog (Join-Path $script:Fx.Standins 'scp-args.log') }

# One wanted argument matches the argument the program got: `re:` starts a regular expression, matched
# case-sensitively; anything else is compared exactly.
function Test-ArgumentMatch([string]$Want, [string]$Got) {
  if ($Want.StartsWith('re:')) { return $Got -cmatch $Want.Substring(3) }
  $Got -ceq $Want
}
# A wanted call is a list of arguments, or one string split at single spaces.
function Test-CallMatch($Want, [string[]]$Got) {
  $w = if ($Want -is [string]) { @($Want -split ' ') } else { @($Want) }
  if ($w.Count -ne $Got.Count) { return $false }
  for ($i = 0; $i -lt $w.Count; $i++) { if (-not (Test-ArgumentMatch ([string]$w[$i]) $Got[$i])) { return $false } }
  $true
}
# Adds one problem when the calls differ from the wanted ones, naming the first that does not match.
function Add-CallProblem($Problems, [string]$What, $Calls, $Want) {
  $want = @($Want | Where-Object { $null -ne $_ })
  $calls = @($Calls | Where-Object { $null -ne $_ })
  if ($calls.Count -ne $want.Count) { $Problems.Add("$What was called $($calls.Count) times, not $($want.Count)") }
  for ($i = 0; $i -lt [Math]::Min($calls.Count, $want.Count); $i++) {
    if (-not (Test-CallMatch $want[$i] $calls[$i].a)) {
      $w = if ($want[$i] -is [string]) { $want[$i] } else { @($want[$i]) -join ' ' }
      $Problems.Add("$What call $($i + 1) is not '$($w -replace '\s+', ' ')'")
      break
    }
  }
}

# ---- The files a signing leaves ----
function Get-HostFiles([string]$Project) {
  $fx = $script:Fx
  $dir = Join-Path $fx.HostsDir $Project
  [pscustomobject]@{
    Dir = $dir
    Key = Join-Path $dir 'id_ed25519'
    Pub = Join-Path $dir 'id_ed25519.pub'
    Cert = Join-Path $dir 'id_ed25519-cert.pub'
    Alias = Join-Path $fx.AliasDir "agentspace-host.$Project"
    Stamp = Join-Path $dir 'localswim-pushed.json'
    Log = Join-Path $dir 'provision.log'
  }
}
# What an operator command that signs for a host leaves: the key, the certificate, the alias file and
# the Include line. Returns a list of problems; none means all four are there.
function Get-SignProblems([string]$Project) {
  $f = Get-HostFiles $Project
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($x in @(@('the operator''s key', $f.Key), @('the certificate', $f.Cert), @('the alias file', $f.Alias))) {
    if (-not (Test-Path -LiteralPath $x[1] -PathType Leaf)) { $p.Add("$($x[0]) for '$Project' was not written") }
  }
  $cfg = Join-Path $script:Fx.SshDir 'config'
  if (-not (Test-Path -LiteralPath $cfg -PathType Leaf)) { $p.Add('The ssh config holds no Include line') }
  elseif (-not ([IO.File]::ReadAllText($cfg) -match '(?im)^\s*Include\s+agentspace\.d/\*\s*$')) { $p.Add('The ssh config holds no Include line') }
  if ($p.Count -eq 0) {
    $kg = Join-Path $env:SystemRoot 'System32\OpenSSH\ssh-keygen.exe'
    $out = (& $kg -L -f $f.Cert 2>&1 | Out-String)
    if ($out -notmatch ('Key ID: "operator-' + [regex]::Escape($Project) + '"')) { $p.Add("The certificate's key ID is not operator-$Project") }
    if ($out -notmatch 'Type: ssh-ed25519-cert-v01@openssh\.com user certificate') { $p.Add('The certificate is not an ed25519 user certificate') }
  }
  return $p.ToArray()
}
# True when nothing was written for any host's operator access: no hosts folder, no alias, no ssh config.
# -ProvisionLockOf names the project whose host folder a deploy MAY make: every person's deploy takes its host's
# provision.lock, creating hosts\<project>\ and the lock file (docs/operator.md, deploy; pin P34), so the hosts
# folder then holds that one folder with that one file and nothing else.
function Get-NothingSignedProblems {
  param([string]$ProvisionLockOf = '')
  $fx = $script:Fx
  $p = [System.Collections.Generic.List[string]]::new()
  if (Test-Path -LiteralPath $fx.HostsDir) {
    $left = @(Get-ChildItem -LiteralPath $fx.HostsDir -Force -Recurse -Name -ErrorAction SilentlyContinue)
    $allowed = if ($ProvisionLockOf) { @($ProvisionLockOf, (Join-Path $ProvisionLockOf 'provision.lock')) } else { @() }
    if (@($left | Where-Object { $allowed -cnotcontains $_ }).Count -gt 0) { $p.Add('A hosts folder was made') }
  }
  if (Test-Path -LiteralPath $fx.AliasDir) {
    if (@(Get-ChildItem -LiteralPath $fx.AliasDir -Force -ErrorAction SilentlyContinue).Count -gt 0) { $p.Add('An alias file was written') }
  }
  if (Test-Path -LiteralPath (Join-Path $fx.SshDir 'config')) { $p.Add('An ssh config was written') }
  return $p.ToArray()
}

# Moves the CA's folder aside and back, so that a case can run with no CA and then restore it with its
# access rules (a move keeps them; a copy would not).
function Hide-Ca {
  $fx = $script:Fx
  $away = Join-Path $fx.H.Root 'ca-away'
  Move-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $fx.H -Path $fx.CaDir) -Destination (Assert-ConformancePath -ConformanceHome $fx.H -Path $away)
}
function Restore-Ca {
  $fx = $script:Fx
  $away = Join-Path $fx.H.Root 'ca-away'
  if (Test-Path -LiteralPath $away) {
    Move-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $fx.H -Path $away) -Destination (Assert-ConformancePath -ConformanceHome $fx.H -Path $fx.CaDir)
  }
}

# ---- Running a case ----

# Runs the operator once with the stand-ins and returns the harness's result with Started (UTC) and
# Elapsed (seconds) added. Nothing is reset first and nothing is checked.
function Invoke-HostRun {
  param([Parameter(Mandatory)][AllowEmptyString()][string[]]$Arguments, [hashtable]$Environment = @{}, [int]$Timeout = 120)
  $fx = $script:Fx
  $started = [DateTime]::UtcNow
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $r = Invoke-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD' -ConformanceHome $fx.H -Arguments $Arguments -Environment ($fx.Env + $Environment) -TimeoutSeconds $Timeout
  $r | Add-Member -NotePropertyName Started -NotePropertyValue $started -Force
  $r | Add-Member -NotePropertyName Elapsed -NotePropertyValue $sw.Elapsed.TotalSeconds -Force
  $r
}
# Forgets what the stand-ins logged (the calls, the counters, the stdin files), keeping their answers.
function Clear-StandinLogs {
  $fx = $script:Fx
  foreach ($f in Get-ChildItem -LiteralPath $fx.Standins -File -ErrorAction SilentlyContinue) {
    if ($f.Name -like '*.log' -or $f.Name -like 'aws-count-*' -or $f.Name -like 'ssh-stdin-*') {
      Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $fx.H -Path $f.FullName) -Force
    }
  }
}

# Holds hosts.lock the way a registry writer does, open with no sharing, until Close-HostsLock.
function Hold-HostsLock {
  $fx = $script:Fx
  $script:LockStream = [IO.FileStream]::new((Assert-ConformancePath -ConformanceHome $fx.H -Path $fx.HostsLock), [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
}
function Close-HostsLock {
  if ($null -ne $script:LockStream) { $script:LockStream.Dispose(); $script:LockStream = $null }
}

# ---- Locks and watchers a case holds beyond hosts.lock (E0.09-T04-S02, card #0206) ----
# Every function here writes only inside the throwaway home, each write checked at the call by
# Assert-ConformancePath, and every one is undone by Stop-CaseHolders, which Reset-HostCase calls.

# A host's provision.lock, in the host's folder under the home.
function Get-ProvisionLockPath([string]$Project) { Join-Path $script:Fx.HostsDir "$Project\provision.lock" }
# Holds a host's provision.lock the way a run holds it, open with no sharing, until Close-ProvisionLock,
# making the host's folder and the file when they are missing.
function Hold-ProvisionLock([string]$Project) {
  $fx = $script:Fx
  $path = Get-ProvisionLockPath $Project
  New-HomeFolder (Split-Path -Parent $path)
  $script:ProvisionLockStream = [IO.FileStream]::new((Assert-ConformancePath -ConformanceHome $fx.H -Path $path), [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
}
function Close-ProvisionLock {
  if ($null -ne $script:ProvisionLockStream) { $script:ProvisionLockStream.Dispose(); $script:ProvisionLockStream = $null }
}
# True when nobody holds the file (or it is missing): a read and write open with no sharing fails while a
# program holds it. It opens and closes the file and writes nothing.
function Test-LockFree([string]$Path) {
  if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $true }
  try { [IO.FileStream]::new($Path, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None).Dispose(); return $true } catch { return $false }
}

# Holds hosts.lock from the moment the stand-in aws's log holds -AfterCalls entries (the stand-in logs a
# call as it starts, so the entry for a call is there while the operator waits for its answer) until
# Stop-LockHolder or -HoldSeconds. It takes the lock the way Hold-HostsLock does, with no sharing, and
# retries until it has it, so a lock the operator holds at that moment is taken as it is released. A case
# uses it to hold the lock at a step after the operator has made an earlier write. **The stand-in's answer to that call MUST
# wait for the lock**, by `await` with Get-LockHeldPath in its step: on a busy host the operator's next write else comes
# first, and the lock is then held one write too late (#0672).
function Get-LockHeldPath { Assert-ConformancePath -ConformanceHome $script:Fx.H -Path (Join-Path $script:Fx.Standins 'lock-held.txt') }
function Start-LockHolder {
  param([Parameter(Mandatory)][int]$AfterCalls, [int]$HoldSeconds = 50)
  Stop-LockHolder | Out-Null
  $fx = $script:Fx
  $lock = Assert-ConformancePath -ConformanceHome $fx.H -Path $fx.HostsLock
  $log = Join-Path $fx.Standins 'aws-args.log'
  $held = Get-LockHeldPath
  [IO.File]::Delete($held)
  $stop = [Threading.ManualResetEventSlim]::new($false)
  $ps = [powershell]::Create()
  [void]$ps.AddScript({
      param($lock, $log, $after, $holdMs, $stop, $held)
      $res = @{ Acquired = $false; Seen = 0 }
      $deadline = [DateTime]::UtcNow.AddSeconds(300)
      while (-not $stop.IsSet -and [DateTime]::UtcNow -lt $deadline) {
        $n = 0
        try {
          $s = [IO.FileStream]::new($log, [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
          try { $b = [byte[]]::new($s.Length); [void]$s.Read($b, 0, $b.Length); foreach ($x in $b) { if ($x -eq 10) { $n++ } } } finally { $s.Dispose() }
        } catch { }
        $res.Seen = $n
        if ($n -ge $after) { break }
        [Threading.Thread]::Sleep(2)
      }
      $fs = $null
      while (-not $stop.IsSet -and $null -eq $fs -and [DateTime]::UtcNow -lt $deadline) {
        try { $fs = [IO.FileStream]::new($lock, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None) } catch { [Threading.Thread]::Sleep(2) }
      }
      if ($null -ne $fs) { $res.Acquired = $true; [IO.File]::WriteAllText($held, ''); [void]$stop.Wait($holdMs); $fs.Dispose() }
      $res
    }).AddArgument($lock).AddArgument($log).AddArgument($AfterCalls).AddArgument($HoldSeconds * 1000).AddArgument($stop).AddArgument($held)
  $script:LockHolder = [pscustomobject]@{ Ps = $ps; Async = $ps.BeginInvoke(); Stop = $stop }
}
# Releases the lock Start-LockHolder holds and returns what it did: Acquired, and Seen, the log entries it saw.
function Stop-LockHolder {
  $h = $script:LockHolder
  if ($null -eq $h) { return $null }
  $script:LockHolder = $null
  $h.Stop.Set()
  $r = $null
  try { $r = $h.Ps.EndInvoke($h.Async) } catch { }
  $h.Ps.Dispose()
  if ($null -ne $r -and @($r).Count -gt 0) { return @($r)[0] }
  $null
}

# Records every distinct text hosts.json holds while the operator runs (it is replaced atomically, so
# a read sees one whole file), polling every millisecond, until Stop-HostsWatcher returns them in order.
function Start-HostsWatcher {
  Stop-HostsWatcher | Out-Null
  $fx = $script:Fx
  $path = Assert-ConformancePath -ConformanceHome $fx.H -Path $fx.HostsFile
  $stop = [Threading.ManualResetEventSlim]::new($false)
  $ps = [powershell]::Create()
  [void]$ps.AddScript({
      param($path, $stop)
      $seen = [System.Collections.Generic.List[string]]::new()
      $deadline = [DateTime]::UtcNow.AddSeconds(300)
      while (-not $stop.IsSet -and [DateTime]::UtcNow -lt $deadline) {
        try {
          $s = [IO.FileStream]::new($path, [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
          try { $b = [byte[]]::new($s.Length); [void]$s.Read($b, 0, $b.Length) } finally { $s.Dispose() }
          $t = [Text.Encoding]::UTF8.GetString($b)
          if ($seen.Count -eq 0 -or $seen[$seen.Count - 1] -cne $t) { $seen.Add($t) }
        } catch { }
        [Threading.Thread]::Sleep(1)
      }
      , $seen.ToArray()
    }).AddArgument($path).AddArgument($stop)
  $script:HostsWatcher = [pscustomobject]@{ Ps = $ps; Async = $ps.BeginInvoke(); Stop = $stop }
}
function Stop-HostsWatcher {
  $h = $script:HostsWatcher
  if ($null -eq $h) { return @() }
  $script:HostsWatcher = $null
  $h.Stop.Set()
  $r = $null
  try { $r = $h.Ps.EndInvoke($h.Async) } catch { }
  $h.Ps.Dispose()
  # The runspace returns one list; it is given back as the texts themselves, which a caller collects with @().
  if ($null -ne $r -and $r.Count -gt 0) { foreach ($x in $r[0]) { [string]$x } }
}
# Lets go of everything above that a case still holds.
function Stop-CaseHolders {
  Stop-LockHolder | Out-Null
  Stop-HostsWatcher | Out-Null
  Close-ProvisionLock
}

# ---- The case's processes (E0.10-T02-S05, card #0218) ----
# Invoke-HostFile ends, in its `finally`, every process its case started: a process that is a child,
# or a descendant of a child, of the process running the file and that was not running when the file's
# case began, and a process the case registered by its PID with Register-CaseProcess. A process is
# identified by its PID and the time it was created together, so that a PID the system gave to another
# program later is never taken for the case's own, and it is ended by that PID alone. A process of the
# same name that the case did not start is never touched, and nothing is selected by name alone.

# One row for every process, from the system's own list: its PID, its parent's PID, its name and the
# time it was created as ticks. Nothing about a command line is read.
function Get-CaseProcessTable {
  @(Get-CimInstance -ClassName Win32_Process -Property ProcessId, ParentProcessId, Name, CreationDate -ErrorAction SilentlyContinue | ForEach-Object {
      [pscustomobject]@{ ProcessId = [int]$_.ProcessId; ParentProcessId = [int]$_.ParentProcessId; Name = [string]$_.Name; Created = [long]$_.CreationDate.Ticks }
    })
}
# The processes under this one: its children, their children and so on, as rows of the table. A row
# whose parent was created after it is a reused parent PID, not a child, and is left out.
function Get-CaseDescendants {
  $table = Get-CaseProcessTable
  $byId = @{}
  foreach ($r in $table) { $byId[$r.ProcessId] = $r }
  $found = [System.Collections.Generic.List[object]]::new()
  $wanted = [System.Collections.Generic.HashSet[int]]::new()
  [void]$wanted.Add($PID)
  $grew = $true
  while ($grew) {
    $grew = $false
    foreach ($r in $table) {
      if ($r.ProcessId -eq $PID -or $wanted.Contains($r.ProcessId) -or -not $wanted.Contains($r.ParentProcessId)) { continue }
      $parent = $byId[$r.ParentProcessId]
      if ($null -ne $parent -and $parent.Created -gt $r.Created) { continue }
      [void]$wanted.Add($r.ProcessId)
      $found.Add($r)
      $grew = $true
    }
  }
  $found.ToArray()
}
function Get-CaseProcessKeys {
  $keys = [System.Collections.Generic.HashSet[string]]::new()
  foreach ($r in Get-CaseDescendants) { [void]$keys.Add("$($r.ProcessId):$($r.Created)") }
  , $keys
}
# Records a process the case started that is not this process's descendant (a program started detached,
# whose parent has gone): its PID, with the time it was created, which is read now.
function Register-CaseProcess([Parameter(Mandatory)][int]$ProcessId) {
  $row = Get-CaseProcessTable | Where-Object { $_.ProcessId -eq $ProcessId } | Select-Object -First 1
  if ($null -eq $row) { return }
  if ($null -eq $script:CaseRegisteredProcesses) { $script:CaseRegisteredProcesses = [System.Collections.Generic.List[object]]::new() }
  $script:CaseRegisteredProcesses.Add($row)
}
# Ends each process the case started: the descendants that were not in $Before, and the registered ones.
# Each is read again by its PID at the moment it is ended and ended only when its creation time is still
# the one recorded. Returns what it ended, as rows of PID and name, and ends only those.
function Stop-CaseProcesses {
  param([System.Collections.Generic.HashSet[string]]$Before = [System.Collections.Generic.HashSet[string]]::new())
  $mine = [System.Collections.Generic.List[object]]::new()
  foreach ($r in Get-CaseDescendants) { if (-not $Before.Contains("$($r.ProcessId):$($r.Created)")) { $mine.Add($r) } }
  foreach ($r in @($script:CaseRegisteredProcesses)) { if ($null -ne $r -and -not ($mine | Where-Object { $_.ProcessId -eq $r.ProcessId })) { $mine.Add($r) } }
  $script:CaseRegisteredProcesses = [System.Collections.Generic.List[object]]::new()
  $ended = [System.Collections.Generic.List[object]]::new()
  $left = 0
  foreach ($r in $mine) {
    if ($r.ProcessId -eq $PID) { continue }
    $p = $null
    try {
      $p = [Diagnostics.Process]::GetProcessById($r.ProcessId)
      # Held from here, and the same to a millisecond, so that a number given again ends nobody else's (#0672).
      $null = $p.Handle
      if ([math]::Abs($p.StartTime.Ticks - $r.Created) -ge 10000) { continue }
      $p.Kill($true)
      [void]$p.WaitForExit(10000)
      $ended.Add([pscustomobject]@{ ProcessId = $r.ProcessId; Name = $r.Name })
    } catch {
      # With no process of that number it has ended by itself.
      $gone = $false
      try { $gone = $null -eq $p -or $p.HasExited } catch { $gone = $false }
      if (-not $gone) { $left++ }
    }
  }
  if ($left -gt 0) { Write-ConformanceResult -Name 'Stop-CaseProcesses: What the case started is ended' -Status FAIL -Reason "$left process(es) could not be ended" }
  $ended.ToArray()
}

# The AWS calls of Calls by command, as one string each (their arguments separated by one space).
function Get-CallStack([string]$Stack, [string]$Region = 'us-east-2') { "cloudformation describe-stacks --region $Region --output json --stack-name $Stack" }
# The one read of what a region's new hosts share that a deploy makes for a stack it creates (docs/operator.md,
# deploy, step 3, and What a new host shares; #0646), and the line it prints, without -Quiet, when there is no such
# stack, as the stand-in answers by default.
function Get-CallShared([string]$Region = 'us-east-2') { Get-CallStack 'agentspace-shared' $Region }
function Get-NoSharedLine([string]$Region = 'us-east-2') { "This host's stack makes its own role and security group, about 2 minutes longer: $Region has no stack agentspace-shared; 'agentspace-operator shared -Region $Region' makes one." }
# The public parameter of the linux/arm64 image, which every stack deploy creates on that platform reads once
# (docs/operator.md, deploy, step 3; dev lead, 2026-11-28, for v1.0-T00, pin L2), and the made-up image the
# stand-in aws answers it with. The parameter's name is passed from PowerShell, never from Git Bash, which
# rewrites an argument that starts with /aws/ into a Windows path.
$script:ArmImageParameter = '/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/arm64/hvm/ebs-gp3/ami-id'
$script:StandInImage = 'ami' + '-' + ('0' * 17)
function Get-CallGetParameter([string]$Name) { "ssm get-parameter --region us-east-2 --output json --name $Name" }
function Get-CallDescribe([string]$Id) { "ec2 describe-instances --region us-east-2 --output json --instance-ids $Id" }
function Get-CallVolumes([string]$Id) { "ec2 describe-volumes --region us-east-2 --output json --volume-ids $(Get-VolumeOf $Id)" }
function Get-CallSsm([string]$Id) { "ssm describe-instance-information --region us-east-2 --output json --filters Key=InstanceIds,Values=$Id" }
# `status -All`'s three calls by filter, one a region, over the IDs named in the registry's order
# (docs/operator.md, Calls by command; D191 I1). The volumes are named for their instances' IDs.
function Get-CallDescribeAll([string[]]$Id, [string]$Region = 'us-east-2') { "ec2 describe-instances --region $Region --output json --filters Name=instance-id,Values=$($Id -join ',')" }
function Get-CallVolumesAll([string[]]$Id, [string]$Region = 'us-east-2') { "ec2 describe-volumes --region $Region --output json --filters Name=volume-id,Values=$(@($Id | ForEach-Object { Get-VolumeOf $_ }) -join ',')" }
function Get-CallSsmAll([string[]]$Id, [string]$Region = 'us-east-2') { "ssm describe-instance-information --region $Region --output json --filters Key=InstanceIds,Values=$($Id -join ',')" }
# The poll of a patch check's command (docs/operator.md, Calls by command): with the stand-in's default answer to the
# send, the command it names is the command ID of zeros.
$script:PatchWaitCommandId = '00000000-0000-0000-0000-000000000000'
function Get-CallPatchPoll([string]$Id, [string]$CommandId = $script:PatchWaitCommandId) { "ssm get-command-invocation --region us-east-2 --output json --command-id $CommandId --instance-id $Id" }
function Get-CallStop([string]$Id) { "ec2 stop-instances --region us-east-2 --output json --instance-ids $Id" }
function Get-CallStart([string]$Id) { "ec2 start-instances --region us-east-2 --output json --instance-ids $Id" }
# The one call that names a host in the EC2 console, which a deploy that succeeded makes right after its step 5 (docs/operator.md,
# "The host's name in the EC2 console"; E1.15-T02-S14, #0585). It is a list and never one string, since the name holds spaces.
# $Number is 0 for a host with no number, which every host here has unless its case writes a project list: Reset-HostCase leaves
# none. The stand-in answers the call with its default, exit 0 and no output.
function Get-CallTags([string]$Id, [string]$Project = 'agentspace', [string]$Platform = 'linux/arm64', [int]$Number = 0, [string]$Region = 'us-east-2') { Get-CnCallArguments -InstanceId $Id -Project $Project -Platform $Platform -Number $Number -Region $Region }
function Get-CallModify([string]$Id, [long]$Size) { "ec2 modify-volume --region us-east-2 --output json --volume-id $(Get-VolumeOf $Id) --size $Size" }
function Get-StatusLines([string]$Id, [string]$State = 'running', [string]$Type = 'm9g.xlarge', [long]$Size = 20, [string]$Ssm = 'online') {
  Join-Lines @("Instance  $Id", "State     $State", "Type      $Type", "Disk      $Size GiB gp3 ($(Get-VolumeOf $Id))", "SSM       $Ssm")
}

# D259 H5, H13. An exact check of the old report sees just that report. Only the new lines in
# their specified place and form, with this platform's name, come out. RawStderr keeps both.
function Get-StatusBeforeHostNames {
  param([AllowEmptyString()][string]$Text, [switch]$All)
  $begin = if ($All) { '^Host      [^\r\n]+\n' } else { '\A' }
  $when = '(?:now|never|(?:[1-9]|1[0-2]):[0-5][0-9](?:am|pm), [0-9]{4}-[0-9]{2}-[0-9]{2})'
  $part = '(?m)(' + $begin + '(?:Platform  (linux/amd64|windows/amd64)\n)?)Hostname  ([a-z0-9-]+)\n(?:Last used ' + $when + '\n)?'
  return $Text -creplace $part, {
    $platform = if ($_.Groups[2].Success) { $_.Groups[2].Value } else { 'linux/arm64' }
    if ($_.Groups[3].Value -ceq (Get-ConformanceHostName $platform)) { $_.Groups[1].Value } else { $_.Value }
  }
}

# Runs the operator once with the stand-ins and reports one result. $Expect holds:
#   Exit       The exit code (required).
#   Stdout     The exact stdout (default empty).
#   Stderr     The exact stderr; or StderrLines, lines that each MUST be a whole line of it, in order,
#              as a subsequence; and StderrNot, text that MUST NOT appear in it.
#   Calls      The aws calls, in order (see Test-CallMatch); SshCalls and ScpCalls likewise. A call count
#              is checked only when the key is given, except that ssh and scp default to none.
#   Check      A scriptblock taking the run and the start time, returning problems (strings).
# $Setup runs after Reset-HostCase and before the operator starts.
function Test-HostCase {
  param(
    [Parameter(Mandatory)][string]$Name,
    [Parameter(Mandatory)][AllowEmptyString()][string[]]$Arguments,
    [Parameter(Mandatory)][hashtable]$Expect,
    [scriptblock]$Setup = {},
    [hashtable]$Environment = @{},
    [int]$Timeout = 120
  )
  $fx = $script:Fx
  try {
    Reset-HostCase
    & $Setup
    $r = Invoke-HostRun -Arguments $Arguments -Environment $Environment -Timeout $Timeout
    if ($Arguments[0] -ieq 'status') {
      $r.Stderr = Get-StatusBeforeHostNames $r.Stderr -All:($Arguments -icontains '-All')
      $r.StderrBytes = [Text.Encoding]::UTF8.GetBytes($r.Stderr)
    }
    $started = $r.Started
    $p = [System.Collections.Generic.List[string]]::new()
    if ($r.TimedOut) { $p.Add('It timed out') }
    elseif ($r.ExitCode -ne $Expect.Exit) { $p.Add("Exit $($r.ExitCode), not $($Expect.Exit)") }
    $wantOut = if ($Expect.ContainsKey('Stdout')) { $Expect.Stdout } else { '' }
    if (-not $Expect.StdoutAny -and $r.Stdout -cne $wantOut) { $p.Add("Stdout is not the expected $($wantOut.Length) characters (it has $($r.Stdout.Length))") }
    if ($r.Stderr -match 'CategoryInfo|At line:|Exception|panicked') { $p.Add('Stderr shows a runtime error record') }
    if ($r.Stderr.Contains("`r")) { $p.Add('Stderr holds a carriage return') }
    # A stand-in is a .cmd file, and cmd.exe starts nothing for a line over 8,191 characters (docs/conformance.md, "The
    # operator's Windows cases"): said here, so that it does not read as a program that was never asked for.
    if ($r.Stderr.Contains('The command line is too long')) { $p.Add('cmd.exe refused a stand-in''s line, over 8,191 characters with the stand-in''s own path in it, so the stand-in never started') }
    if ($Expect.ContainsKey('Stderr')) {
      $x = Compare-Text 'Stderr' $r.Stderr $Expect.Stderr
      if ($x) { $p.Add($x) }
    }
    if ($Expect.ContainsKey('StderrLines')) {
      $lines = @($r.Stderr -split "`n" | Where-Object { $_ -ne '' })
      $at = 0
      foreach ($want in @($Expect.StderrLines)) {
        $found = $false
        while ($at -lt $lines.Count) {
          $ok = if ($want.StartsWith('re:')) { $lines[$at] -cmatch $want.Substring(3) } else { $lines[$at] -ceq $want }
          $at++
          if ($ok) { $found = $true; break }
        }
        if (-not $found) { $p.Add("Stderr lacks the line '$($want -replace '\s+', ' ')' (or it is out of order)"); break }
      }
    }
    if ($Expect.ContainsKey('StderrNot')) {
      foreach ($bad in @($Expect.StderrNot)) { if ($r.Stderr.Contains($bad)) { $p.Add("Stderr holds '$bad'") } }
    }
    if ($Expect.ContainsKey('Calls') -and -not ($Expect.Calls -is [string] -and $Expect.Calls -eq 'any')) { Add-CallProblem $p 'The AWS CLI' (Get-AwsCalls) $Expect.Calls }
    # ssh and scp default to no call; the value 'any' leaves the calls unchecked here (a case that reads them itself).
    foreach ($prog in @(@('SshCalls', 'ssh'), @('ScpCalls', 'scp'))) {
      $wantSshScp = @()
      if ($Expect.ContainsKey($prog[0])) { $wantSshScp = $Expect[$prog[0]] }
      if ($wantSshScp -is [string] -and $wantSshScp -eq 'any') { continue }
      Add-CallProblem $p $prog[1] $(if ($prog[1] -eq 'ssh') { Get-SshCalls } else { Get-ScpCalls }) $wantSshScp
    }
    if ($Expect.ContainsKey('Check')) { foreach ($m in @(& $Expect.Check $r $started)) { if ($m) { $p.Add([string]$m) } } }
    if ($p.Count -eq 0) { Write-ConformanceResult -Name $Name -Status PASS }
    else { Write-ConformanceResult -Name $Name -Status FAIL -Reason (ConvertTo-ConformanceMasked ($p -join '; ')) }
  } catch {
    $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
    Write-ConformanceResult -Name $Name -Status FAIL -Reason "The check hit an error: $why at line $($_.InvocationInfo.ScriptLineNumber)"
  }
}

# The spec's line as a failure reason quotes it: the temp, profile and other drive paths in it masked, and the
# suite's mask (conformance\mask-common.ps1) applied before the drive-path step,
# since an expected line built from a throwaway home's path holds the Windows user name (AGENTS.md; the
# architect, 2026-11-22, for v0.08-T04, fixing T03's $leasesMissing in test-unmet-host-commands-all.ps1).
function Format-QuotedSpec([string]$Line) {
  $m = $Line
  foreach ($pair in @(@($env:TEMP, '<temp>'), @($env:USERPROFILE, '<profile>'))) {
    if ($pair[0]) { $m = $m -ireplace [regex]::Escape($pair[0]), $pair[1] }
  }
  $m = ConvertTo-ConformanceMasked $m
  $m -replace '[A-Za-z]:\\[^\s''"]*', '<path>'
}

# A failure reason names the line that differs and quotes the spec's text, never the program's.
function Compare-Text([string]$What, [string]$Got, [string]$Want) {
  if ($Got -ceq $Want) { return $null }
  $g = $Got -split "`n"
  $w = $Want -split "`n"
  for ($i = 0; $i -lt [Math]::Max($g.Count, $w.Count); $i++) {
    $a = if ($i -lt $g.Count) { $g[$i] } else { $null }
    $b = if ($i -lt $w.Count) { $w[$i] } else { $null }
    if ($a -cne $b) {
      if ($null -eq $b) { return "$What has more lines than the spec's $($w.Count - 1)" }
      if ($null -eq $a) { return "$What stops before line $($i + 1), which is '$(Format-QuotedSpec $b)'" }
      return "$What line $($i + 1) is not '$(Format-QuotedSpec $b)'"
    }
  }
  "$What differs from the spec's text"
}
function Join-Lines([string[]]$Lines) { ($Lines -join "`n") + "`n" }

# Runs the setup the whole file needs once: the throwaway home, the AWS gate and the fixture. Calls
# $Body with the fixture when the gate is open and the program is named; otherwise writes the one
# SKIPPED or FAIL result and returns.
function Invoke-HostFile {
  param([Parameter(Mandatory)][string]$FileName, [Parameter(Mandatory)][scriptblock]$Body, [switch]$Push)
  # A host where the harness cannot run ends the run here with its one line, before the process table below,
  # which is read through CIM, a Windows-only command (#0455; D165 R4a).
  Assert-ConformanceCanRun
  # What runs under this process before the case starts, so that the `finally` ends only what the case
  # started after it.
  $before = Get-CaseProcessKeys
  $script:CaseRegisteredProcesses = [System.Collections.Generic.List[object]]::new()
  $h = New-ConformanceHome
  try {
    $program = Get-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD'
    $gate = Test-AwsUnreachable -ConformanceHome $h
    $seamName = "operator.md#the-test-seam: $FileName runs the stand-ins"
    if (-not $gate.Unreachable) {
      Write-ConformanceResult -Name $seamName -Status SKIPPED -Reason $gate.Reason
    } elseif (-not $program) {
      Write-ConformanceResult -Name $seamName -Status FAIL -Reason 'Neither AGENTSPACE_OPERATOR_CMD nor its default names a program'
    } elseif (-not $h.CaReady) {
      Write-ConformanceResult -Name $seamName -Status SKIPPED -Reason "The throwaway home has no CA: $($h.CaReason)"
    } else {
      $fx = Initialize-HostFixture -ConformanceHome $h -Push:$Push
      & $Body $fx
    }
  } catch {
    $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
    Write-ConformanceResult -Name "${FileName}: The check ran to its end without an unexpected error" -Status FAIL -Reason "$why at line $($_.InvocationInfo.ScriptLineNumber)"
  } finally {
    # A case that failed, or threw, still holds what it started. Each is let go before the home is
    # removed, since a lock held open or a process running inside the home keeps its files from going.
    Stop-CaseHolders
    Close-HostsLock
    $script:CaseEndedProcesses = @(Stop-CaseProcesses -Before $before)
    Remove-ConformanceHome -ConformanceHome $h
  }
}

# Joins scenarios: a key given by a later one replaces the same key of an earlier one.
function Merge-Scenario {
  $o = @{}
  foreach ($s in $args) { foreach ($k in $s.Keys) { $o[$k] = $s[$k] } }
  $o
}
