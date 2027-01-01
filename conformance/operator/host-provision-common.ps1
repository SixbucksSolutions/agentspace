#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Shared code for the operator's per-host conformance files that drive `provision`, `bootstrap` and
# `sync` through the test seam (docs/operator.md, "The test seam"): test-unmet-host-provision*.ps1 and
# test-unmet-host-bootstrap-sync*.ps1. It dot-sources helpers.ps1 (and so the harness), starts no
# program of its own but the stand-ins it writes, and never starts the operator except through
# Invoke-ConformanceProgram.
#
# What it gives:
#   - One stand-in program for the AWS CLI, `ssh`, `scp` and `go` (a PowerShell 7 script that a .cmd
#     starts). It logs every call as one JSON line (arguments, the time, the class of an ssh, what
#     each local path argument held at the moment of the call, the operator's folders, whether
#     provision.lock was held, whether each lock a scenario's `locks` names was held, and whether
#     AGENTSPACE_READY_INSTANCE was set to the scenario's `readyInstance`, to another value or not at
#     all, as `match`, `other` or `none` and never as the value), snapshots hosts.json at each call,
#     records an ssh's standard input, and answers from scenario.json: the AWS CLI by
#     `<service> <operation>`, one answer per call with the last one repeating, and ssh, scp and go by
#     rules. A rule MAY make the stand-in stop at a named hook until the check releases it, so that a
#     check can change the throwaway home at a given point of a run.
#     The three `ssm` calls of a finished patch check have default answers, `Online`, a command ID of
#     zeros and `patched` (docs/operator.md, The patch wait), which a scenario's own key replaces.
#     With a scenario's `disks` key the EC2 calls of a host's disks are answered from a file of volumes that the calls
#     change (Get-DiskAnswer), and a disk's step on the host, of class `disk`, answers by the scenario's `diskSteps`.
#     With its `leasesSnap` key the lease state file named there is kept at each call, beside hosts.json.
#     With a scenario's `gpu` key, the Run Commands of the GPU setup (docs/operator.md, The GPU setup; #0550) are
#     answered by what each asks and not by the order of the calls: `<part> check`, `<part> install`, `mark`,
#     `restart` and `boot`, one answer per send with the last one repeating, and healthy by default. Each is noted in
#     gpu-calls.log, one line a send.
#     A download `scp`, whose arguments hold `<alias>:<remote path>` and then a local path, is logged with the
#     class `download`, and when it exits 0 it creates the local file: empty by default, or holding the text of
#     its rule's `file` member, written as given in UTF-8 with no byte order mark, so that a case can put
#     `\r\n` or no last line feed in it. A rule's non-zero `code` makes it exit with that code and write nothing,
#     and the file is written under the home's root alone (E1.2-T03-S01, #0350).
#     From E1.15-T02-S08 (#0562) the same program stands in for `curl` too, and for a Windows GPU host's three Tailscale
#     commands over ssh (docs/operator.md, "Joining Tailscale by a key"). Every run this file starts names it with
#     AGENTSPACE_CURL_CMD, so none can reach the real curl. **It opens no connection of its own, and MUST refuse what it
#     does not know**, with exit 97 and a line that says so: a curl given anything but `-q --config -` or asked for an
#     address other than the two of Tailscale's, and an ssh that names agentspace-tailscale.ps1 in any form but the
#     three. The scenario's `tailscale` key answers `address`, `install`, `join`, `token` and `key`, one answer per ask
#     with the last one repeating; each ask is noted in tailscale-calls.log, one line an ask, `unknown` for a refused
#     one. An ssh of it has the class `tailscale`. A curl's standard input is recorded as an ssh's is.
#     From E1.19-T01-S02 (#0647; docs/operator.md, provision, step 7) it is also the Linux host of a set-up. An ssh whose
#     command names `agentspace-setup` has the class `setup`, and one whose command names `agentspace-localswim` and
#     whose standard input is gzip'd has the class `localswim`; `sync`'s own install of the CLI, whose input is not,
#     keeps the class `sync`. Each answers by the scenario's `setup` or `localswim`, one answer per connection with the
#     last one repeating, or by the first rule of that class. A `setup` answer writes `lines` to stdout, each with the
#     prefix `agentspace-setup: ` (a line that starts `raw:` is written as it is, without it), `err` to stderr
#     (`setup-err` by default), and exits with `code`, or by its last line: `finished` 0, `failed` 1, `lost` 4, any
#     other 255. With no `lines` it writes a healthy run's. `hook` waits before the first line, `hookAfter` after that
#     many lines at the hook `after`, and `await` waits after the first line until a connection of that class was made.
#     Two of these connections are open at once, so one stand-in at a time numbers and logs its call (`standin.lock`).
#   - A host that answers the token push as docs/operator.md, "What the host does", says.
#   - Seeding of the throwaway home (the host registry, the project list, the stack parameters, the
#     public key, a fake localswim receipt and credential), reading of the registry and the log, and
#     the runner that starts the operator with the seam set and `go` kept off PATH.
#
# SAFETY. Every stand-in writes beside itself, in <home root>\standins, and nowhere else but the
# operator's own `-o` output of the `go` stand-in, which it refuses unless it is under the home's root.
# Every write and delete this file makes calls Assert-ConformancePath at the call (docs/conformance.md,
# "The program under test is untrusted"). A stand-in records the names of environment variables and
# the values of the three named Go variables alone, never the values of an environment. Of a scenario's `secrets`, a
# name to a made-up text, it records which names its environment holds the text of, and never where or what.

. (Join-Path $PSScriptRoot 'helpers.ps1')
. (Join-Path $PSScriptRoot '..\console-name-common.ps1')
. (Join-Path $PSScriptRoot '..\credential-common.ps1')

$script:HpHelpers = Join-Path $PSScriptRoot 'helpers.ps1'
$script:HpPwsh = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
$script:HpRepo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)

# The made-up values every file uses. None matches i-0[0-9a-f]{8,16}.
$script:HpBoxId = 'i-1234567890abcdef0'
$script:HpHostId = 'i-fedcba9876543210f'
$script:HpNewId = 'i-abcdef1234567890a'
$script:HpIdA = 'i-1111aaaa2222bbbb3'
$script:HpIdB = 'i-2222aaaa3333bbbb4'
$script:HpKeyLine = 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIEXAMPLEEXAMPLEEXAMPLEEXAMPLEEXAMPLEEXAMP user@example'
$script:HpSignIn = "agentspace: AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry."
# The public parameter of the linux/arm64 image, which every stack deploy creates on that platform reads once
# (docs/operator.md, deploy, step 3; dev lead, 2026-11-28, for v1.0-T00, pin L2), and the made-up image the
# stand-in aws answers it with. The parameter's name is passed from PowerShell, never from Git Bash, which
# rewrites an argument that starts with /aws/ into a Windows path.
$script:HpArmImageParameter = '/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/arm64/hvm/ebs-gp3/ami-id'
$script:HpImage = 'ami' + '-' + ('0' * 17)
# A Windows host's push sends the laptop's Windows zone ID, and refuses the IANA name that Get-HpEnvironment gives: it
# warns, and a provisioning run logs that warning. So a Windows case that reads the log MUST give its run this
# zone, in AGENTSPACE_TIMEZONE and as the scenario's `zone`, which the stand-in host answers the push with.
$script:HpWindowsZone = 'Mountain Standard Time'

# ---- The stand-in program -------------------------------------------------------------------------
$script:HpStandInScript = @'
$dir = $PSScriptRoot
$kind = [string]$args[0]
$a = @($args | Select-Object -Skip 1 | ForEach-Object { [string]$_ })
'@ + "`n" + $script:BootLookups + "`n" + @'
$cfg = Get-Content -LiteralPath (Join-Path $dir 'scenario.json') -Raw | ConvertFrom-Json -AsHashtable
$userHome = [string]$cfg['home']

# The alias an ssh or scp names, and the class of an ssh.
$alias = ''
if ($kind -eq 'ssh' -and $a.Count -ge 2) { $alias = $a[$a.Count - 2] }
if ($kind -eq 'scp') {
  foreach ($x in $a) { if ($x -match '^(?<al>[A-Za-z0-9._-]{2,}):(?<p>.*)$') { $alias = $Matches['al']; break } }
}
$stdin = [byte[]]@()
if ($kind -eq 'ssh' -or $kind -eq 'curl') {
  $m = New-Object IO.MemoryStream
  [Console]::OpenStandardInput().CopyTo($m)
  $stdin = $m.ToArray()
}
# A set-up's two connections run at the same time, so one stand-in at a time takes the next number, reads the calls
# before it and appends its own: an open with no sharing is the turn. The input was read first, so no caller waits on
# this to have its input read.
$turn = $null
$until = [DateTime]::UtcNow.AddSeconds(60)
while ($null -eq $turn) {
  try { $turn = [IO.File]::Open((Join-Path $dir 'standin.lock'), 'OpenOrCreate', 'ReadWrite', 'None') }
  catch {
    if ([DateTime]::UtcNow -ge $until) { [Console]::Error.WriteLine('The stand-in did not get its turn.'); exit 97 }
    Start-Sleep -Milliseconds 20
  }
}
$seqFile = Join-Path $dir 'seq.txt'
$n = 1
if (Test-Path -LiteralPath $seqFile) { $n = [int](Get-Content -LiteralPath $seqFile -Raw).Trim() + 1 }
[IO.File]::WriteAllText($seqFile, [string]$n)
if ($kind -eq 'ssh' -or $kind -eq 'curl') {
  New-Item -ItemType Directory -Force -Path (Join-Path $dir 'stdin') | Out-Null
  [IO.File]::WriteAllBytes((Join-Path $dir "stdin\$n.bin"), $stdin)
}
$class = ''
# A set-up's two connections (#0647, #0652). On Linux each is one ssh: the archive's, by its command, and the
# localswim CLI's, by its command and its gzip'd input. A Windows host's is one `scp` and then one ssh, whose command
# is an encoded PowerShell script and whose input is empty, so it is read for the copy's name in the decoded script.
$setup = ''
$windows = $false
if ($kind -eq 'ssh' -and $a.Count -ge 1) {
  $last = [string]$a[$a.Count - 1]
  $enc = [regex]::Match($last, '-EncodedCommand ([A-Za-z0-9+/=]+)')
  if ($enc.Success) {
    $decoded = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($enc.Groups[1].Value))
    if ($decoded -cmatch '\.agentspace-localswim-[a-z0-9]{10}') { $setup = 'localswim'; $windows = $true }
    elseif ($decoded -cmatch '\.agentspace-setup-[a-z0-9]{10}') { $setup = 'setup'; $windows = $true }
  }
  elseif ($last -cmatch 'agentspace-setup') { $setup = 'setup' }
  elseif ($last -cmatch 'agentspace-localswim' -and $stdin.Length -ge 2 -and $stdin[0] -eq 0x1f -and $stdin[1] -eq 0x8b) { $setup = 'localswim' }
}
# What a call of the Tailscale step asks (docs/operator.md, "Joining Tailscale by a key"; #0562): `address`, `install`,
# `join`, `token`, `key`, or `unknown` for anything this stand-in does not know, which it refuses below. The forms are
# whole and case-exact, so a build that sends another command or another argument is refused, never answered.
$tailscale = ''
if ($kind -eq 'ssh' -and @($a | Where-Object { $_ -match 'agentspace-tailscale' }).Count -gt 0) {
  $tailscale = 'unknown'
  $script1 = 'C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -OutputFormat Text -File C:/ProgramData/agentspace/agentspace-tailscale.ps1 '
  if ($a.Count -eq 7 -and (($a | Select-Object -First 5) -join ' ') -ceq '-T -o BatchMode=yes -o ClearAllForwardings=yes' -and $a[6].StartsWith($script1, [StringComparison]::Ordinal)) {
    $rest = $a[6].Substring($script1.Length)
    if ($rest -ceq '-Address') { $tailscale = 'address' }
    elseif ($rest -ceq '-Install') { $tailscale = 'install' }
    elseif ($rest -cmatch '\A-Join -Name [a-z0-9][a-z0-9-]*-windows-amd64 -KeyStdin\z') { $tailscale = 'join' }
  }
}
if ($kind -eq 'curl') {
  $tailscale = 'unknown'
  if (($a -join "`n") -ceq "-q`n--config`n-") {
    $urls = @([Text.Encoding]::UTF8.GetString($stdin) -split "`n" | Where-Object { $_ -match '^\s*url\b' })
    if ($urls.Count -eq 1) {
      if ($urls[0] -ceq 'url = "https://api.tailscale.com/api/v2/oauth/token"') { $tailscale = 'token' }
      elseif ($urls[0] -ceq 'url = "https://api.tailscale.com/api/v2/tailnet/-/keys"') { $tailscale = 'key' }
    }
  }
}
# The host's step of a disk (docs/operator.md, disk and "A lease's disks"; #0607, #0609): `<step> <name or letter>`,
# read from the Linux host's command, or from a Windows host's encoded one.
$disk = ''
if ($kind -eq 'ssh' -and $a.Count -ge 1) {
  $cmd = [string]$a[$a.Count - 1]
  $enc = [regex]::Match($cmd, '-EncodedCommand ([A-Za-z0-9+/=]+)')
  if ($enc.Success) { $cmd = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($enc.Groups[1].Value)) }
  if ($cmd -cmatch 'agentspace-disk\.ps1') {
    $dm = [regex]::Match($cmd, '-(SetUp|Release) -Volume vol-[0-9a-f]+ -Letter ([D-G])\b')
    if ($dm.Success) { $disk = $(if ($dm.Groups[1].Value -ceq 'SetUp') { 'set-up' } else { 'release' }) + ' ' + $dm.Groups[2].Value }
  } else {
    $dm = [regex]::Match($cmd, 'agentspace-disk (set-up|check|release)(?: --volume vol-[0-9a-f]+)? (?:--name|--letter) ([A-Za-z0-9-]+)')
    if ($dm.Success) { $disk = $dm.Groups[1].Value + ' ' + $dm.Groups[2].Value }
  }
}
if ($kind -eq 'ssh') {
  if ($tailscale) { $class = 'tailscale' }
  elseif ($disk) { $class = 'disk' }
  elseif ($setup) { $class = $setup }
  elseif ($a -contains 'BatchMode=yes') { $class = 'push' }
  else { $class = 'sync' }
}
# A download scp names `<alias>:<remote path>` before its last argument, a local path, where an upload ends on the
# remote. Its class is `download`, so that a rule can name it (with `nth`, the count among downloads alone), and an
# upload keeps the empty class it always had.
$download = $false
if ($kind -eq 'scp' -and $a.Count -ge 2 -and $a[$a.Count - 1] -match '^[A-Za-z]:[\\/]') {
  for ($di = 0; $di -lt $a.Count - 1; $di++) { if ($a[$di] -match '^[A-Za-z0-9._-]{2,}:') { $download = $true; break } }
}
if ($download) { $class = 'download' }
# A Windows host's copy of a connection's bytes has the class of that connection, and its local file is kept as the
# ssh's input is, since the program removes the file as soon as the copy is made.
if ($kind -eq 'scp' -and $a.Count -ge 2) {
  $copy = [regex]::Match([string]$a[$a.Count - 1], ':\.agentspace-(?<kind>setup|localswim)-[a-z0-9]{10}\.(tgz|gz)$')
  if ($copy.Success) {
    $class = $copy.Groups['kind'].Value
    if (Test-Path -LiteralPath $a[$a.Count - 2] -PathType Leaf) {
      New-Item -ItemType Directory -Force -Path (Join-Path $dir 'stdin') | Out-Null
      [IO.File]::WriteAllBytes((Join-Path $dir "stdin\$n.bin"), [IO.File]::ReadAllBytes($a[$a.Count - 2]))
    }
  }
}

# What each local path argument holds right now.
$paths = @()
foreach ($x in $a) {
  if ($x -match '^[A-Za-z]:[\\/]') {
    $info = @{ arg = $x; type = 'none'; files = @{} }
    if (Test-Path -LiteralPath $x -PathType Container) {
      $info.type = 'dir'
      $root = (Get-Item -LiteralPath $x).FullName.TrimEnd('\')
      foreach ($f in Get-ChildItem -LiteralPath $x -Recurse -File -Force) {
        $info.files[$f.FullName.Substring($root.Length + 1).Replace('\', '/')] = [BitConverter]::ToString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes($f.FullName))).Replace('-', '').ToLowerInvariant()
      }
    } elseif (Test-Path -LiteralPath $x -PathType Leaf) {
      $info.type = 'file'
      $info.sha = [BitConverter]::ToString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes($x))).Replace('-', '').ToLowerInvariant()
    }
    $paths += $info
  }
}
# The operator's folders at this moment.
$opDirs = @{}
$opRoot = Join-Path $userHome '.agentspace\operator'
if (Test-Path -LiteralPath $opRoot -PathType Container) {
  foreach ($d in Get-ChildItem -LiteralPath $opRoot -Directory -Force) { $opDirs[$d.Name] = @(Get-ChildItem -LiteralPath $d.FullName -Force | ForEach-Object { $_.Name }) }
}
# Whether provision.lock is held right now: a read open with no sharing fails while a program holds it.
$lockHeld = $null
if ($cfg.ContainsKey('provisionLock') -and $cfg['provisionLock'] -and (Test-Path -LiteralPath $cfg['provisionLock'] -PathType Leaf)) {
  try { $fs = [IO.File]::Open($cfg['provisionLock'], 'Open', 'Read', 'None'); $fs.Dispose(); $lockHeld = $false } catch { $lockHeld = $true }
}
# Whether each other lock a scenario names (`locks`: a name to a path) is held right now, tried the same way: true
# when held, false when the file exists and is free, and null when there is no such file. A scenario with no
# `locks` key logs an empty table, so a file that names none sees no change.
$lockStates = @{}
if ($cfg.ContainsKey('locks') -and $cfg['locks']) {
  foreach ($lk in @($cfg['locks'].Keys)) {
    $lp = [string]$cfg['locks'][$lk]
    $lockStates[$lk] = $null
    if (Test-Path -LiteralPath $lp -PathType Leaf) {
      try { $fs = [IO.File]::Open($lp, 'Open', 'Read', 'None'); $fs.Dispose(); $lockStates[$lk] = $false } catch { $lockStates[$lk] = $true }
    }
  }
}
$envNames = @()
$goEnv = @{}
# What AGENTSPACE_READY_INSTANCE is as this program starts, and never its value (E1.08-T02-S02): `none` when it is unset
# or empty, `match` when it is the made-up instance the scenario's `readyInstance` names, and `other` for anything else.
$readyIs = 'none'
if (-not [string]::IsNullOrEmpty($env:AGENTSPACE_READY_INSTANCE)) {
  $readyIs = if ($cfg.ContainsKey('readyInstance') -and $env:AGENTSPACE_READY_INSTANCE -ceq [string]$cfg['readyInstance']) { 'match' } else { 'other' }
}
if ($kind -eq 'go') {
  foreach ($k in 'GOOS', 'GOARCH', 'CGO_ENABLED') { $v = [Environment]::GetEnvironmentVariable($k); if ($null -ne $v) { $goEnv[$k] = $v } }
}
# The names of the scenario's `secrets` whose text a variable of this program's environment holds.
$envSecrets = @()
if ($cfg.ContainsKey('secrets') -and $cfg['secrets']) {
  $envValues = @([Environment]::GetEnvironmentVariables().Values | ForEach-Object { [string]$_ })
  $envSecrets = @(foreach ($sn in @($cfg['secrets'].Keys | Sort-Object)) { foreach ($ev in $envValues) { if ($ev.Contains([string]$cfg['secrets'][$sn])) { $sn; break } } })
}
# Snapshot of the host registry at this call.
New-Item -ItemType Directory -Force -Path (Join-Path $dir 'snap') | Out-Null
$hostsFile = Join-Path $userHome '.agentspace\hosts.json'
try { if (Test-Path -LiteralPath $hostsFile -PathType Leaf) { [IO.File]::WriteAllBytes((Join-Path $dir "snap\$n.json"), [IO.File]::ReadAllBytes($hostsFile)) } } catch { }

$prev = @()
$callsFile = Join-Path $dir 'calls.jsonl'
if (Test-Path -LiteralPath $callsFile) { $prev = @(Get-Content -LiteralPath $callsFile | Where-Object { $_.Trim() -ne '' } | ForEach-Object { ConvertFrom-Json -InputObject $_ -AsHashtable }) }
$entry = [ordered]@{ n = $n; kind = $kind; t = [string][DateTime]::UtcNow.Ticks; a = $a; alias = $alias; class = $class; paths = $paths; opdirs = $opDirs; lockHeld = $lockHeld; locks = $lockStates; cwd = (Get-Location).Path; goenv = $goEnv; ready = $readyIs; tailscale = $tailscale; envSecrets = $envSecrets; disk = $disk }
if ($cfg.ContainsKey('leasesSnap') -and $cfg['leasesSnap'] -and (Test-Path -LiteralPath $cfg['leasesSnap'] -PathType Leaf)) {
  try { [IO.File]::WriteAllBytes((Join-Path $dir "snap\$n.leases.json"), [IO.File]::ReadAllBytes($cfg['leasesSnap'])) } catch { }
}
[IO.File]::AppendAllText($callsFile, ((ConvertTo-Json -InputObject $entry -Compress -Depth 8) + "`n"))
$turn.Dispose()

# Which answer: aws by <service> <operation>; the others by rules.
$step = $null
# With a scenario's `disks` key the EC2 calls of a host's disks are answered from ec2-disks.json beside this script,
# which holds the instance, its zone, its device names and its volumes, and which each call changes as AWS would, at
# once. Set-HpScenario keeps that file, so that a run can go on from where another was cut off. `fail` of the key
# names a call's error code (`create`, `attach`, or `modify` by disk name), and `hook` an operation after which the
# stand-in waits at the hook `after-<operation>`, its change made.
function Get-DiskAnswer {
  $disks = $cfg['disks']
  $file = Join-Path $dir 'ec2-disks.json'
  $st = Get-Content -LiteralPath $file -Raw | ConvertFrom-Json -AsHashtable
  $op = [string]$a[1]
  $opt = { param($name) $i = [Array]::IndexOf($a, $name); if ($i -ge 0 -and $i + 1 -lt $a.Count) { [string]$a[$i + 1] } else { '' } }
  $fail = { param($code, $operation) @{ out = ''; err = "An error occurred ($code) when calling the $operation operation: planted"; code = 254 } }
  $byId = { param($id) @($st['volumes'] | Where-Object { $_['id'] -ceq $id })[0] }
  $doc = {
    param($v)
    $tags = @([ordered]@{ Key = 'agentspace-project'; Value = $v['project'] }, [ordered]@{ Key = 'agentspace-platform'; Value = $v['platform'] })
    if ($v['letter']) { $tags += [ordered]@{ Key = 'agentspace-letter'; Value = $v['letter'] } }
    if ($v['name']) { $tags += [ordered]@{ Key = 'agentspace-name'; Value = $v['name'] } }
    $att = @(); if ($v['instance']) { $att = @([ordered]@{ VolumeId = $v['id']; InstanceId = $v['instance']; State = 'attached' }) }
    [ordered]@{ VolumeId = $v['id']; Size = $v['size']; VolumeType = 'gp3'; Iops = $v['iops']; Throughput = $v['mbps']; State = $(if ($v['instance']) { 'in-use' } else { 'available' }); AvailabilityZone = $st['zone']; Attachments = $att; Tags = $tags }
  }
  $out = $null
  $answer = $null
  switch -CaseSensitive ($op) {
    'describe-instances' {
      $type = if ($disks['instanceType']) { $disks['instanceType'] } else { 'm9g.xlarge' }
      $mappings = @($st['devices'] | ForEach-Object { [ordered]@{ DeviceName = $_ } })
      $out = [ordered]@{ Reservations = @([ordered]@{ Instances = @([ordered]@{ InstanceId = (& $opt '--instance-ids'); State = [ordered]@{ Name = 'running' }; LaunchTime = '2020-01-01T00:00:00+00:00'; Placement = [ordered]@{ AvailabilityZone = $st['zone'] }; InstanceType = $type; BlockDeviceMappings = $mappings }) }) }
    }
    'describe-volumes' {
      $want = @{}
      foreach ($x in $a) { if ($x -cmatch '^Name=tag:(agentspace-project|agentspace-platform),Values=(.+)$') { $want[$Matches[1]] = $Matches[2] } }
      $out = [ordered]@{ Volumes = @($st['volumes'] | Where-Object { $_['project'] -ceq $want['agentspace-project'] -and $_['platform'] -ceq $want['agentspace-platform'] } | ForEach-Object { & $doc $_ }) }
    }
    'create-volume' {
      if ($disks['fail'] -and $disks['fail']['create']) { return (& $fail $disks['fail']['create'] 'CreateVolume') }
      $spec = & $opt '--tag-specifications'
      $st['next'] = [int]$st['next'] + 1
      $v = [ordered]@{ id = 'vol' + '-' + ('0c' + ('{0:x14}' -f [int]$st['next'])); project = [regex]::Match($spec, 'Key=agentspace-project,Value=([a-z0-9-]+)\}').Groups[1].Value
        platform = [regex]::Match($spec, 'Key=agentspace-platform,Value=([a-z0-9/]+)\}').Groups[1].Value
        name = [regex]::Match($spec, 'Key=agentspace-name,Value=([a-z0-9-]+)\}').Groups[1].Value; letter = [regex]::Match($spec, 'Key=agentspace-letter,Value=([D-G])\}').Groups[1].Value
        size = [int](& $opt '--size'); iops = [int](& $opt '--iops'); mbps = [int](& $opt '--throughput'); instance = '' }
      $st['volumes'] = @($st['volumes']) + @($v)
      $out = & $doc $v
    }
    'attach-volume' {
      if ($disks['fail'] -and $disks['fail']['attach']) { return (& $fail $disks['fail']['attach'] 'AttachVolume') }
      $v = & $byId (& $opt '--volume-id'); $v['instance'] = & $opt '--instance-id'
      $st['devices'] = @($st['devices']) + @(& $opt '--device')
      $out = [ordered]@{ State = 'attaching' }
    }
    'modify-volume' {
      $v = & $byId (& $opt '--volume-id')
      $key = if ($v['name']) { $v['name'] } else { $v['letter'] }
      if ($disks['fail'] -and $disks['fail']['modify'] -and $disks['fail']['modify'][$key]) { return (& $fail $disks['fail']['modify'][$key] 'ModifyVolume') }
      foreach ($pair in @(@('--size', 'size'), @('--iops', 'iops'), @('--throughput', 'mbps'))) { $given = & $opt $pair[0]; if ($given) { $v[$pair[1]] = [int]$given } }
      $out = [ordered]@{ VolumeModification = [ordered]@{ VolumeId = $v['id']; ModificationState = 'modifying'; TargetSize = $v['size']; TargetIops = $v['iops']; TargetThroughput = $v['mbps'] } }
    }
    'describe-volumes-modifications' {
      $id = ''
      foreach ($x in $a) { if ($x -cmatch '^Name=volume-id,Values=(.+)$') { $id = $Matches[1] } }
      $list = @(); if ($st['changes'] -and $st['changes'][$id]) { $list = @($st['changes'][$id]) }
      $out = [ordered]@{ VolumesModifications = $list }
    }
    'detach-volume' { $v = & $byId (& $opt '--volume-id'); $v['instance'] = ''; $out = [ordered]@{ State = 'detaching' } }
    'delete-volume' { $id = & $opt '--volume-id'; $st['volumes'] = @($st['volumes'] | Where-Object { $_['id'] -cne $id }) }
  }
  [IO.File]::WriteAllText($file, (ConvertTo-Json -InputObject $st -Depth 8))
  $answer = @{ out = $(if ($null -ne $out) { ConvertTo-Json -Compress -Depth 8 -InputObject $out } else { '' }); code = 0 }
  if ($disks['hook'] -and $disks['hook'] -ceq $op) { $answer['hook'] = "after-$op" }
  $answer
}
$diskOps = 'describe-volumes', 'create-volume', 'attach-volume', 'modify-volume', 'describe-volumes-modifications', 'detach-volume', 'delete-volume'
if ($kind -eq 'aws' -and $cfg.ContainsKey('disks') -and $a[0] -ceq 'ec2' -and ($diskOps -ccontains $a[1] -or ($a[1] -ceq 'describe-instances' -and $a -ccontains '--instance-ids'))) {
  $step = Get-DiskAnswer
} elseif ($kind -eq 'ssh' -and $disk) {
  # A disk's step on the host answers by `<step> <name or letter>` of the scenario's `diskSteps`, one answer per ask
  # with the last one repeating; with none it did its work.
  $answers = @(); if ($cfg.ContainsKey('diskSteps') -and $cfg['diskSteps'].ContainsKey($disk)) { $answers = @($cfg['diskSteps'][$disk]) }
  $same = @($prev | Where-Object { $_['disk'] -ceq $disk }).Count
  $step = if ($answers.Count -gt 0) { $answers[[Math]::Min($same, $answers.Count - 1)] } else { @{ code = 0 } }
} elseif ($kind -eq 'aws') {
  $key = ($a | Select-Object -First 2) -join ' '
  # The read of what a region's new hosts share (docs/operator.md, What a new host shares; #0646) has a key of its own,
  # 'cloudformation describe-stacks agentspace-shared', and is not counted among the reads of a host's stack. With no
  # key of its own it is answered as AWS answers for a stack that is not there.
  $sharedKey = 'cloudformation describe-stacks agentspace-shared'
  if ($key -ceq 'cloudformation describe-stacks' -and $a -ccontains 'agentspace-shared') { $key = $sharedKey }
  $same = @($prev | Where-Object { $_['kind'] -eq 'aws' -and $(if (($_['a'] | Select-Object -First 2) -join ' ' -ceq 'cloudformation describe-stacks' -and $_['a'] -ccontains 'agentspace-shared') { $sharedKey } else { ($_['a'] | Select-Object -First 2) -join ' ' }) -eq $key }).Count
  $steps = $null
  if ($cfg.ContainsKey('aws') -and $cfg['aws'].ContainsKey($key)) { $steps = @($cfg['aws'][$key]) }
  if ($steps -and $steps.Count -gt 0) { $step = $steps[[Math]::Min($same, $steps.Count - 1)] }
  # The default answers of the three Session Manager calls of a patch check that has finished (docs/operator.md,
  # Calls by command; The patch wait), and of `ssm get-parameter`, the made-up image of the all-zero form that
  # no real image has (deploy, step 3; dev lead, 2026-11-28, for v1.0-T00, pin L2). A case that gives a key of
  # its own for one of them keeps its answer, and the name of the parameter is asserted by the case's calls,
  # never by this default.
  if ($null -eq $step) {
    $default = switch ($key) {
      'ssm describe-instance-information' { '{"InstanceInformationList":[{"PingStatus":"Online"}]}' }
      'ssm send-command' { '{"Command":{"CommandId":"00000000-0000-0000-0000-000000000000"}}' }
      'ssm get-command-invocation' { '{"Status":"Success","StandardOutputContent":"patched\n"}' }
      'ssm get-parameter' { '{"Parameter":{"Value":"ami' + '-' + ('0' * 17) + '"}}' }
      default { $null }
    }
    if ($null -ne $default) { $step = @{ out = $default; code = 0 } }
    if ($key -ceq $sharedKey) { $step = @{ out = ''; err = 'An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id agentspace-shared does not exist'; code = 254 } }
  }
  # The Run Commands of the GPU setup, for a scenario with a `gpu` key alone (#0550).
  if ($cfg.ContainsKey('gpu')) {
    $at = [Array]::IndexOf($a, '--comment')
    if ($key -ceq 'ssm send-command' -and $at -ge 0 -and $a[$at + 1] -ceq 'agentspace provision: gpu') {
      $text = [string](ConvertFrom-Json -InputObject $a[[Array]::IndexOf($a, '--parameters') + 1]).commands[0]
      $part = if ($text -match 'agentspace-gpu\.ps1') { 'driver' } elseif ($text -match 'agentspace-desktop-setup\.ps1') { 'desktop' } elseif ($text -match 'agentspace-dcv\.ps1') { 'viewer' } else { '' }
      # The restart is told first: its command may also ask of the mark's key.
      $what = if ($text -match 'shutdown\.exe') { 'restart' }
      elseif ($text -match 'agentspace-restart') { if ($text -match 'Volatile') { 'mark' } else { 'boot' } }
      elseif ($part -and $text -match '-Install\b') { "$part install" }
      elseif ($part -and $text -match '-Check\b') { "$part check" }
      else { 'unknown' }
      # What the host's own scripts say when all is right, word for word (gpu-setup-common.ps1 holds the same).
      $realWords = @{
        'driver check'    = 'GPU check: passed; NVIDIA L4, driver 621.40, licensed as NVIDIA RTX Virtual Workstation'
        'desktop check'   = 'The desktop works: agent is signed in, and its screen was set to 1920 by 1080 at this boot''s sign-in.'
        'viewer check'    = 'DCV check: passed; DCV runs with agent''s session, licensed by EC2, and listens on loopback and the Tailscale address'
        'driver install'  = 'GPU install: done; NVIDIA L4, driver 621.40, licensed as NVIDIA RTX Virtual Workstation'
        'desktop install' = 'The desktop is set up and works.'
        'viewer install'  = 'DCV install: done; DCV runs and listens on loopback alone, since this host has no Tailscale address; the server was started; DCV 2026.0-26285 was installed'
      }
      $log = Join-Path $dir 'gpu-calls.log'
      # One command that asks all three checks (#0650) counts as the three asks, and answers one line for each.
      $look = $text -match '-Check\b' -and $text -notmatch '-Install\b' -and $text -match 'agentspace-gpu\.ps1' -and $text -match 'agentspace-desktop-setup\.ps1' -and $text -match 'agentspace-dcv\.ps1'
      $each = @(foreach ($one in $(if ($look) { 'driver check', 'desktop check', 'viewer check' } else { $what })) {
        $asked = @(); if (Test-Path -LiteralPath $log) { $asked = @(Get-Content -LiteralPath $log) }
        $same = @($asked | Where-Object { $_ -ceq $one }).Count
        [IO.File]::AppendAllText($log, "$one`n")
        $answers = @(); if ($cfg['gpu'].ContainsKey($one)) { $answers = @($cfg['gpu'][$one]) }
        if ($answers.Count -gt 0) { $answers[[Math]::Min($same, $answers.Count - 1)] }
        elseif ($realWords.ContainsKey($one)) { "agentspace-result 0 $($realWords[$one])`r`n" }
        elseif ($one -ceq 'mark') { "marked`r`n" }
        elseif ($one -ceq 'boot') { "restarted`r`n" }
        else { '' }
      })
      $other = @($each | Where-Object { $_ -isnot [string] })
      $answer = if ($other.Count -gt 0) { $other[0] } else { $each -join '' }
      if ($answer -is [string]) { $answer = @{ status = 'Success'; details = 'Success'; out = $answer } }
      if ($answer['noid']) {
        # A send that names no command, so that whether AWS took it is not known.
        $step = @{ out = '{"Command":{}}'; code = 0 }
      } else {
        $id = '99999999-0000-4000-8000-{0:d12}' -f $n
        [IO.File]::WriteAllText((Join-Path $dir "gpu-$id.json"), (ConvertTo-Json -Compress -InputObject ([ordered]@{ Status = $answer['status']; StatusDetails = $answer['details']; ResponseCode = $(if ($answer['status'] -ceq 'Success') { 0 } else { -1 }); StandardOutputContent = [string]$answer['out']; StandardErrorContent = '' })))
        $step = @{ out = ('{"Command":{"CommandId":"' + $id + '"}}'); code = 0 }
      }
    } elseif ($key -ceq 'ssm get-command-invocation') {
      $at = [Array]::IndexOf($a, '--command-id')
      if ($at -ge 0 -and $a[$at + 1].StartsWith('99999999-')) {
        $step = @{ out = [IO.File]::ReadAllText((Join-Path $dir ('gpu-' + $a[$at + 1] + '.json'))); code = 0 }
      }
    }
  }
} elseif ($setup) {
  $answers = @(); if ($cfg.ContainsKey($setup)) { $answers = @($cfg[$setup]) }
  if ($answers.Count -eq 0 -and $cfg.ContainsKey('rules')) { $answers = @(@($cfg['rules']) | Where-Object { $_['kind'] -eq 'ssh' -and $_['class'] -eq $setup } | Select-Object -First 1) }
  $same = @($prev | Where-Object { $_['kind'] -eq 'ssh' -and $_['class'] -ceq $setup }).Count
  $step = if ($answers.Count -gt 0) { $answers[[Math]::Min($same, $answers.Count - 1)] } else { @{} }
} elseif ($kind -eq 'go') {
  $step = if ($cfg.ContainsKey('go')) { $cfg['go'] } else { @{} }
} elseif ($tailscale) {
  $log = Join-Path $dir 'tailscale-calls.log'
  $asked = @(); if (Test-Path -LiteralPath $log) { $asked = @(Get-Content -LiteralPath $log) }
  $same = @($asked | Where-Object { $_ -ceq $tailscale }).Count
  [IO.File]::AppendAllText($log, "$tailscale`n")
  if ($tailscale -ceq 'unknown') { [Console]::Error.WriteLine("The $kind stand-in does not know this call."); exit 97 }
  $answers = @(); if ($cfg.ContainsKey('tailscale') -and $cfg['tailscale'].ContainsKey($tailscale)) { $answers = @($cfg['tailscale'][$tailscale]) }
  # With no answer of its own, a host has no Tailscale yet, which its script says on stderr alone, and all else is
  # refused: a case that reaches it says what comes.
  if ($answers.Count -gt 0) { $step = $answers[[Math]::Min($same, $answers.Count - 1)] }
  elseif ($tailscale -ceq 'address') { $step = @{ out = ''; err = "agentspace-tailscale: Tailscale is not installed on this host`r`n"; code = 11 } }
  elseif ($tailscale -ceq 'install') { $step = @{ out = "Tailscale 1.106.6 is installed and its service runs.`r`n"; code = 0 } }
  else { [Console]::Error.WriteLine("The $kind stand-in was given no answer for $tailscale."); exit 97 }
  # An answer MAY write one file under the home's root before it ends, such as the lease state file, so that what the
  # run reads next has changed, and MAY wait.
  if ($step.ContainsKey('write') -and $step['write']) {
    $writePath = [IO.Path]::GetFullPath([string]$step['write']['path'])
    $rootFull = [IO.Path]::GetFullPath([string]$cfg['root']).TrimEnd([IO.Path]::DirectorySeparatorChar) + [IO.Path]::DirectorySeparatorChar
    if (-not $writePath.StartsWith($rootFull, [StringComparison]::OrdinalIgnoreCase)) { [Console]::Error.WriteLine('The answer writes outside the home.'); exit 97 }
    [IO.File]::WriteAllBytes($writePath, [Text.UTF8Encoding]::new($false).GetBytes([string]$step['write']['text']))
  }
  if ($step.ContainsKey('seconds') -and $step['seconds']) { Start-Sleep -Seconds ([int]$step['seconds']) }
} else {
  $rules = @(); if ($cfg.ContainsKey('rules')) { $rules = @($cfg['rules']) }
  $sameKind = @($prev | Where-Object { $_['kind'] -eq $kind }).Count
  $sameAlias = @($prev | Where-Object { $_['kind'] -eq $kind -and $_['alias'] -eq $alias }).Count
  $sameClass = @($prev | Where-Object { $_['kind'] -eq $kind -and $_['class'] -eq $class }).Count
  foreach ($r in $rules) {
    if ($r['kind'] -ne $kind) { continue }
    if ($r.ContainsKey('class') -and $r['class'] -ne $class) { continue }
    if ($r.ContainsKey('alias') -and $r['alias'] -ne $alias) { continue }
    if ($r.ContainsKey('nth')) {
      $count = if ($r.ContainsKey('alias')) { $sameAlias } elseif ($r.ContainsKey('class')) { $sameClass } else { $sameKind }
      if ($r['nth'] -ne ($count + 1)) { continue }
    }
    $step = $r; break
  }
}
if ($null -ne $step -and $step.ContainsKey('hook') -and $step['hook']) {
  [IO.File]::WriteAllText((Join-Path $dir ('hook-' + $step['hook'] + '.reached')), 'x')
  $until = [DateTime]::UtcNow.AddSeconds(120)
  while (-not (Test-Path -LiteralPath (Join-Path $dir ('hook-' + $step['hook'] + '.go'))) -and [DateTime]::UtcNow -lt $until) { Start-Sleep -Milliseconds 100 }
}
$code = 0
if ($null -ne $step) {
  if ($step.ContainsKey('out') -and $step['out']) { [Console]::Out.Write([string]$step['out']); [Console]::Out.Flush() }
  if ($step.ContainsKey('err') -and $step['err']) { [Console]::Error.Write([string]$step['err']); [Console]::Error.Flush() }
  if ($step.ContainsKey('code')) { $code = [int]$step['code'] }
}
if ($setup -ceq 'setup') {
  # The host's side of the first connection: its lines, one write each, so that the program reads them as they come.
  if (-not $step.ContainsKey('err')) { [Console]::Error.Write("setup-err`n"); [Console]::Error.Flush() }
  # Kept an array whatever its length: an `if` gives a list of one line back as the line itself.
  $hostLines = @(if ($step.ContainsKey('lines') -and $null -ne $step['lines']) { $step['lines'] } elseif ($windows) { $cfg['setupDefaultWindows'] } else { $cfg['setupDefault'] })
  $stdout = [Console]::OpenStandardOutput()
  $written = 0
  foreach ($line in $hostLines) {
    $line = [string]$line
    $text = if ($line.StartsWith('raw:', [StringComparison]::Ordinal)) { $line.Substring(4) } else { "agentspace-setup: $line" }
    $bytes = [Text.Encoding]::UTF8.GetBytes($text + "`n")
    $stdout.Write($bytes, 0, $bytes.Length); $stdout.Flush()
    $written++
    if ($written -eq 1 -and $step.ContainsKey('await') -and $step['await']) {
      # Whether a connection of that class is made while this one is still open.
      $seen = $false
      $until = [DateTime]::UtcNow.AddSeconds(40)
      while (-not $seen -and [DateTime]::UtcNow -lt $until) {
        $seen = @(Get-Content -LiteralPath $callsFile | Where-Object { $_ -clike ('*"class":"' + [string]$step['await'] + '"*') }).Count -gt 0
        if (-not $seen) { Start-Sleep -Milliseconds 100 }
      }
      [IO.File]::WriteAllText((Join-Path $dir $(if ($seen) { 'await.seen' } else { 'await.missed' })), 'x')
    }
    if ($step.ContainsKey('hookAfter') -and $step['hookAfter'] -eq $written) {
      [IO.File]::WriteAllText((Join-Path $dir 'hook-after.reached'), 'x')
      $until = [DateTime]::UtcNow.AddSeconds(120)
      while (-not (Test-Path -LiteralPath (Join-Path $dir 'hook-after.go')) -and [DateTime]::UtcNow -lt $until) { Start-Sleep -Milliseconds 100 }
    }
  }
  if (-not $step.ContainsKey('code')) {
    $end = if ($hostLines.Count -gt 0) { ([string]$hostLines[-1] -split ' ')[0] } else { '' }
    $code = switch -CaseSensitive ($end) { 'finished' { 0 } 'failed' { 1 } 'lost' { 4 } default { 255 } }
  }
}
if ($kind -eq 'go' -and $code -eq 0) {
  $i = [Array]::IndexOf($a, '-o')
  if ($i -ge 0 -and $i + 1 -lt $a.Count) {
    $outPath = [IO.Path]::GetFullPath($a[$i + 1])
    $rootFull = [IO.Path]::GetFullPath([string]$cfg['root']).TrimEnd('\') + '\'
    if ($outPath.StartsWith($rootFull, [StringComparison]::OrdinalIgnoreCase)) { [IO.File]::WriteAllText($outPath, 'fake localswim build') }
  }
}
# A download scp that exits 0 creates its local file, empty unless the rule's `file` gives the text, and only under
# the home's root. One that exits non-zero writes nothing.
if ($download -and $code -eq 0) {
  $dlFull = [IO.Path]::GetFullPath($a[$a.Count - 1])
  $rootFull = [IO.Path]::GetFullPath([string]$cfg['root']).TrimEnd('\') + '\'
  if ($dlFull.StartsWith($rootFull, [StringComparison]::OrdinalIgnoreCase)) {
    $dlBytes = [byte[]]@()
    if ($null -ne $step -and $step.ContainsKey('file') -and $null -ne $step['file']) { $dlBytes = [Text.UTF8Encoding]::new($false).GetBytes([string]$step['file']) }
    [IO.File]::WriteAllBytes($dlFull, $dlBytes)
  }
}
# The host's half of the token push (docs/operator.md, "What the host does"), unless a rule answered it.
if ($kind -eq 'ssh' -and $class -eq 'push' -and ($null -eq $step) -and $code -eq 0) {
  $text = [Text.Encoding]::UTF8.GetString($stdin).Replace("`r", '')
  if ($text.Length -gt 0 -and $text[0] -eq [char]0xFEFF) { $text = $text.Substring(1) }
  $lines = @($text -split "`n" | Where-Object { $_ -ne '' })
  $norm = (($lines -join "`n") + "`n")
  $hash = [BitConverter]::ToString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($norm))).Replace('-', '').ToLowerInvariant()
  [Console]::Out.Write($hash + '  -' + "`n")
  if ($cfg.ContainsKey('zone') -and $cfg['zone']) { [Console]::Out.Write('zone ' + $cfg['zone'] + "`n") }
}
exit $code
'@

# ---- Writing files, always through the assert -----------------------------------------------------
function Write-HpFile {
  param([Parameter(Mandatory)]$H, [Parameter(Mandatory)][string]$Path, [Parameter(Mandatory)][AllowEmptyString()][string]$Text)
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $H -Path (Split-Path -Parent $Path)) | Out-Null
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $H -Path $Path), [Text.UTF8Encoding]::new($false).GetBytes($Text))
}
function Write-HpBytes {
  param([Parameter(Mandatory)]$H, [Parameter(Mandatory)][string]$Path, [AllowNull()]$Bytes)
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $H -Path (Split-Path -Parent $Path)) | Out-Null
  if ($null -eq $Bytes) { $Bytes = [byte[]]@() }
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $H -Path $Path), [byte[]]$Bytes)
}
function Remove-HpPath {
  param([Parameter(Mandatory)]$H, [Parameter(Mandatory)][string]$Path)
  if (Test-Path -LiteralPath $Path) { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $H -Path $Path) -Recurse -Force }
}

# ---- Where things are ------------------------------------------------------------------------------
function Get-HpAgentspaceDir($H) { Join-Path $H.UserProfile '.agentspace' }
function Get-HpHostsFile($H) { Join-Path $H.UserProfile '.agentspace\hosts.json' }
function Get-HpHostFolder($H, [string]$Project) { Join-Path $H.UserProfile ".agentspace\hosts\$Project" }
function Get-HpLogFile($H, [string]$Project) { Join-Path $H.UserProfile ".agentspace\hosts\$Project\provision.log" }
function Get-HpLockFile($H, [string]$Project) { Join-Path $H.UserProfile ".agentspace\hosts\$Project\provision.lock" }
function Get-HpLeasesFile($H) { Join-Path $H.StateDir 'leases.json' }
function Get-HpStandInDir($H) { Join-Path $H.Root 'standins' }

# ---- The stand-ins ---------------------------------------------------------------------------------
# Writes the stand-in script and the four .cmd files (and a go.cmd in its own folder) into the home,
# and returns their paths. $Standins is the folder the scenario, the logs and the snapshots live in.
function New-HpStandIns {
  param([Parameter(Mandatory)]$H)
  $dir = Get-HpStandInDir $H
  Write-HpFile -H $H -Path (Join-Path $dir 'standin.ps1') -Text $script:HpStandInScript
  $r = [ordered]@{ Dir = $dir }
  foreach ($k in 'aws', 'ssh', 'scp', 'curl') {
    $r[$k] = New-OperatorStandIn -ConformanceHome $H -Name $k -Body @(('"' + $script:HpPwsh + '" -NoProfile -File "%~dp0standin.ps1" ' + $k + ' %*'), 'exit /b %ERRORLEVEL%')
  }
  $goDir = Join-Path $H.Root 'gobin'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $H -Path $goDir) | Out-Null
  $goCmd = Join-Path $goDir 'go.cmd'
  Set-Content -LiteralPath (Assert-ConformancePath -ConformanceHome $H -Path $goCmd) -Encoding ascii -Value @('@echo off', ('"' + $script:HpPwsh + '" -NoProfile -File "' + (Join-Path $dir 'standin.ps1') + '" go %*'), 'exit /b %ERRORLEVEL%')
  $r['GoDir'] = $goDir
  [pscustomobject]$r
}

# Writes the scenario and forgets the calls, the snapshots, the hook flags and the counters of the last
# run. $Scenario holds aws (a hashtable of '<service> <operation>' to a list of steps), rules (ssh and
# scp), setup and localswim (a set-up's connections, a list of answers each; see the header), go (one step), gpu (a hashtable of what a GPU setup command asks to a list of answers, each the
# command's output, @{ status; details; out } or @{ noid } for a send that names no command), disks (@{ fail = @{ create;
# attach; modify = @{ <name> = <code> } }; hook = <operation> }, the volumes themselves being ec2-disks.json's),
# diskSteps (`<step> <name or letter>` to a list of answers), leasesSnap (the lease state file's path), tailscale (a hashtable of
# what the Tailscale step asks to a list of answers, each @{ out; err; code; write; seconds }), secrets, zone and readyInstance (the made-up instance a call's `ready` is `match` for). A step
# is @{ out; err; code; hook }, and a rule for a download scp (class 'download') MAY add file, the text the
# local copy holds when the scp exits 0.
function Set-HpScenario {
  param([Parameter(Mandatory)]$H, [Parameter(Mandatory)]$S, [hashtable]$Scenario = @{}, [string]$LockProject = '')
  foreach ($f in @(Get-ChildItem -LiteralPath $S.Dir -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -in 'calls.jsonl', 'seq.txt' -or $_.Name -like '*-calls.log' -or $_.Name -like 'hook-*' -or $_.Name -like 'await.*' -or $_.Name -in 'snap', 'stdin' })) {
    Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $H -Path $f.FullName) -Recurse -Force -ErrorAction SilentlyContinue
  }
  $doc = @{ home = $H.UserProfile; root = $H.Root; zone = 'America/New_York'; setupDefault = @(Get-HpSetupLines); setupDefaultWindows = @(Get-HpSetupLines -Platform 'windows/amd64') }
  if ($LockProject) { $doc['provisionLock'] = Get-HpLockFile $H $LockProject }
  foreach ($k in $Scenario.Keys) { $doc[$k] = $Scenario[$k] }
  Write-HpFile -H $H -Path (Join-Path $S.Dir 'scenario.json') -Text (ConvertTo-Json -InputObject $doc -Depth 12 -Compress)
}

# ---- Answers of the AWS CLI -------------------------------------------------------------------------
function New-HpStep([string]$Out = '', [string]$Err = '', [int]$Code = 0, [string]$Hook = '') {
  $s = @{ out = $Out; err = $Err; code = $Code }
  if ($Hook) { $s['hook'] = $Hook }
  $s
}
function New-HpDescribe([string]$State = 'running', [string]$Launch = '2020-01-01T00:00:00+00:00', [string]$Id = $script:HpHostId, [string]$Type = 'm9g.xlarge') {
  New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Reservations = @(@{ Instances = @(@{ InstanceId = $Id; InstanceType = $Type; State = @{ Name = $State }; LaunchTime = $Launch }) }) })
}
# A stack answer: its status and its InstanceId output (none when $Id is empty).
function New-HpStack([string]$Stack, [string]$Status = 'CREATE_COMPLETE', [string]$Id = '', [string]$InstanceType = 'm9g.xlarge') {
  $st = @{ StackName = $Stack; StackStatus = $Status }
  if ($Id) { $st['Outputs'] = @(@{ OutputKey = 'InstanceId'; OutputValue = $Id }) } else { $st['Outputs'] = @() }
  # The stack's InstanceType parameter, which every deploy reads back (docs/operator.md, deploy; pin P22).
  if ($InstanceType) { $st['Parameters'] = @(@{ ParameterKey = 'InstanceType'; ParameterValue = $InstanceType }) }
  New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Stacks = @($st) })
}
function New-HpNoStack([string]$Stack) {
  New-HpStep '' "An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id $Stack does not exist" 254
}

# ---- A set-up over two connections (#0647, #0652; docs/operator.md, provision, step 7) ------------------------
# The host's steps, by the kind of run, each in its table's order (#0652's W2). A Windows host's set-up starts several
# at once, so its lines here are in an order that the script MAY give; the program asks for none.
$script:HpSteps = @{
  'linux' = @{ setup = @('install', 'patch', 'bootstrap', 'swap', 'rules'); sync = @('install', 'patch', 'swap', 'rules'); bootstrap = @('bootstrap') }
  'windows' = @{
    setup = @('powershell-7', 'git', 'uv', 'claude-code', 'rules', 'install', 'node', 'gh', 'cloudwatch', 'tools', 'patch')
    sync = @('powershell-7', 'install', 'cloudwatch', 'tools', 'patch', 'rules')
    bootstrap = @('powershell-7', 'git', 'uv', 'claude-code', 'node', 'gh', 'tools')
  }
}
function Get-HpSteps([string]$Platform = 'linux/arm64', [string]$Kind = 'setup') { @($script:HpSteps[$(if ($Platform -clike 'windows/*') { 'windows' } else { 'linux' })][$Kind]) }
$script:HpSetupSteps = @(Get-HpSteps)
$script:HpSetupSeconds = @{ install = 4; patch = 1; bootstrap = 22; swap = 1; rules = 0; 'powershell-7' = 6; git = 3; uv = 2; 'claude-code' = 5; node = 4; gh = 2; cloudwatch = 2; tools = 3 }
$script:HpSetupTotal = 40
# The lines of one run of the host's script, without their prefix. With -Upto the run stops after that step started,
# with no end, as one whose connection was lost. -FailAt ends it at that step with `failed` and -Why. -Warn puts
# warnings before the named step's `done`, where the host's script sends them (a hashtable of step name to texts).
# -PatchFailed puts `patch-failed` in the
# patch step. -End replaces the last line, `''` for none. It has no type, since [string] would make $null into ''.
function Get-HpSetupLines {
  param([int]$Run = 1, [string]$Upto = '', [string]$FailAt = '', [string]$Why = 'it ended with exit code 100', [hashtable]$Warn = @{}, [switch]$PatchFailed, [AllowNull()]$End = $null, [string]$Platform = 'linux/arm64', [ValidateSet('setup', 'sync', 'bootstrap')][string]$Kind = 'setup')
  $lines = [System.Collections.Generic.List[string]]::new()
  $lines.Add("begun $Run")
  foreach ($step in (Get-HpSteps $Platform $Kind)) {
    $lines.Add("step $step")
    if ($Upto -ceq $step) { return $lines.ToArray() }
    if ($PatchFailed -and $step -ceq 'patch') { $lines.Add('patch-failed') }
    if ($FailAt -ceq $step) { $lines.Add("failed $step 3 $Why"); return $lines.ToArray() }
    foreach ($w in @($Warn[$step])) { if ($null -ne $w) { $lines.Add("warning $w") } }
    $lines.Add("done $step $($script:HpSetupSeconds[$step])")
  }
  if ($null -eq $End) { $lines.Add("finished $($script:HpSetupTotal)") } elseif ($End -ne '') { $lines.Add($End) }
  $lines.ToArray()
}
# The log's words of a run's set-up that went well, as Get-HpLogShape gives them. The localswim part is not in it: its
# line lands wherever the build and the copy end, and a case that builds it checks it by itself.
function Get-HpSetupShape([string]$Platform = 'linux/arm64') { 'setup begun,' + ((Get-HpSteps $Platform | ForEach-Object { "setup part name=$_" }) -join ',') + ',setup done' }
$script:HpSetupShape = Get-HpSetupShape
$script:HpWindowsSetupShape = Get-HpSetupShape 'windows/amd64'
# A full run's lines up to the record, for a host of either system: both are set up over two connections.
$script:HpRunHead = 'run begun,deploy done,start done,' + $script:HpSetupShape + ',record done'
$script:HpWindowsRunHead = 'run begun,deploy done,start done,' + $script:HpWindowsSetupShape + ',record done'
# The message of a set-up that failed at its step $Step, after `agentspace: `. The steps `connect` and `unpack` leave no
# output file on the host, so their message names none.
function Get-HpSetupFailedReason([string]$Step, [string]$Why) {
  $file = if ($Step -cin 'connect', 'unpack') { '' } else { ' Its output is in /run/agentspace-setup/output on the host.' }
  "The set-up of the host failed at its step '$Step': $Why.$file"
}
# Every connection of a set-up of a run, in order.
function Get-HpSetupCalls($Calls, [string]$Class = 'setup') { @($Calls | Where-Object { $_['kind'] -eq 'ssh' -and $_['class'] -ceq $Class }) }
# The copies a Windows host's connections of a class are sent by.
function Get-HpCopyCalls($Calls, [string]$Class = 'setup') { @($Calls | Where-Object { $_['kind'] -eq 'scp' -and $_['class'] -ceq $Class }) }
# The bytes each connection of a class brought, in order: an ssh's standard input on Linux, and on Windows the file its
# copy was made from.
function Get-HpSentBytes($S, $Calls, [string]$Class = 'setup', [string]$Platform = 'linux/arm64') {
  $from = if ($Platform -clike 'windows/*') { @(Get-HpCopyCalls $Calls $Class) } else { @(Get-HpSetupCalls $Calls $Class) }
  foreach ($c in $from) { , (Get-HpStdin $S ([int]$c['n'])) }
}
# What is wrong with the connections of a class for a host whose alias is $Alias (#0652's W3 and W4): $Count of them,
# each on Linux one ssh that brings its bytes on stdin, and on Windows one scp of the two names, then one ssh with an
# empty stdin whose command is the encoded form. Forwards are cleared and the connect timeout set on every one. A copy's
# name ends in a stamp of 10 lowercase letters and digits, new for every connection.
function Get-HpConnectionProblems {
  param([Parameter(Mandatory)]$S, [Parameter(Mandatory)]$Calls, [Parameter(Mandatory)][string]$Alias, [string]$Platform = 'linux/arm64', [ValidateSet('setup', 'localswim')][string]$Class = 'setup', [int]$Count = 1)
  $p = [System.Collections.Generic.List[string]]::new()
  $ssh = @(Get-HpSetupCalls $Calls $Class)
  $scp = @(Get-HpCopyCalls $Calls $Class)
  $win = $Platform -clike 'windows/*'
  if ($ssh.Count -ne $Count) { $p.Add("There are $($ssh.Count) ssh connections of the $Class class, not $Count") }
  if ($scp.Count -ne $(if ($win) { $Count } else { 0 })) { $p.Add("There are $($scp.Count) copies of the $Class class, not $(if ($win) { $Count } else { 0 })") }
  $options = @('-o', 'ClearAllForwardings=yes', '-o', 'ConnectTimeout=120')
  $stamps = @()
  foreach ($c in $ssh) {
    $a = @($c['a'])
    if ($a.Count -ne 6 -or ($a[0..3] -join ' ') -cne ($options -join ' ') -or $a[4] -cne $Alias) { $p.Add("An ssh of the $Class class is not -o ClearAllForwardings=yes -o ConnectTimeout=120 $Alias <command>"); continue }
    if ($win) {
      $cmd = [string]$a[5]
      $prefix = if ($Class -ceq 'setup') { 'powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass ' }
                else { 'C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -OutputFormat Text ' }
      if ($cmd -cnotmatch ('\A' + [regex]::Escape($prefix) + '-EncodedCommand [A-Za-z0-9+/]+\z')) { $p.Add("The $Class ssh used the wrong PowerShell or encoded form") }
      if ($cmd.Length -gt 8191) { $p.Add("The command of the $Class ssh is $($cmd.Length) characters, over 8,191") }
      $in = Get-HpStdin $S ([int]$c['n'])
      if ($null -ne $in -and $in.Length -ne 0) { $p.Add("The $Class ssh of a Windows host was given $($in.Length) bytes on stdin, not none") }
    }
  }
  foreach ($c in $scp) {
    $a = @($c['a'])
    if ($a.Count -lt 6) { $p.Add("The scp of the $Class class has too few arguments"); continue }
    $head = $a[0..($a.Count - 3)] -join ' '
    foreach ($o in '-o ClearAllForwardings=yes', '-o ConnectTimeout=120') { if (-not $head.Contains($o)) { $p.Add("The scp of the $Class class has no $o") } }
    $ext = if ($Class -ceq 'setup') { 'tgz' } else { 'gz' }
    $m = [regex]::Match([string]$a[$a.Count - 1], '\A' + [regex]::Escape($Alias) + ':\.agentspace-' + $Class + '-(?<stamp>[a-z0-9]{10})\.' + $ext + '\z')
    if (-not $m.Success) { $p.Add("The scp of the $Class class does not copy to ${Alias}:.agentspace-$Class-<stamp>.$ext"); continue }
    $stamps += $m.Groups['stamp'].Value
    # The copy and the ssh that reads it name the same file.
    $same = @($ssh | Where-Object { [int]$_['n'] -gt [int]$c['n'] }) | Select-Object -First 1
    if ($same) {
      $enc = [regex]::Match([string]$same['a'][-1], '-EncodedCommand ([A-Za-z0-9+/]+)')
      if ($enc.Success -and -not [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($enc.Groups[1].Value)).Contains(".agentspace-$Class-$($m.Groups['stamp'].Value)")) { $p.Add("The ssh after a copy of the $Class class does not name the copy's file") }
    } else { $p.Add("No ssh followed a copy of the $Class class") }
  }
  if (@($stamps | Select-Object -Unique).Count -ne $stamps.Count) { $p.Add('A stamp was used for two copies') }
  $p.ToArray()
}

# The archive a set-up's first connection was given, read through .NET alone: gzip, then tar. Each entry is its name,
# its bytes, its tar format, its type and its mode, in the order of the file. $null when the bytes are no gzip'd tar.
function Read-HpArchive([byte[]]$Bytes) {
  if ($null -eq $Bytes -or $Bytes.Length -lt 2) { return $null }
  try {
    $plain = [IO.MemoryStream]::new()
    $gz = [IO.Compression.GZipStream]::new([IO.MemoryStream]::new($Bytes), [IO.Compression.CompressionMode]::Decompress)
    try { $gz.CopyTo($plain) } finally { $gz.Dispose() }
    $plain.Position = 0
    $tar = [System.Formats.Tar.TarReader]::new($plain)
    $entries = [System.Collections.Generic.List[object]]::new()
    try {
      while ($null -ne ($e = $tar.GetNextEntry($true))) {
        $data = [byte[]]@()
        if ($null -ne $e.DataStream) { $m = [IO.MemoryStream]::new(); $e.DataStream.CopyTo($m); $data = $m.ToArray() }
        $entries.Add([pscustomobject]@{ Name = $e.Name; Bytes = $data; Format = [string]$e.Format; Type = [string]$e.EntryType; Mode = [int]$e.Mode })
      }
    } finally { $tar.Dispose() }
    , $entries.ToArray()
  } catch { return $null }
}
function Get-HpSha256([byte[]]$Bytes) { [BitConverter]::ToString([Security.Cryptography.SHA256]::HashData($Bytes)).Replace('-', '').ToLowerInvariant() }
# The repository's files of box\windows that a Windows host takes, by name: those that are not in box\windows\tests.
function Get-HpRepoWindowsMap {
  $root = Join-Path $script:HpRepo 'box\windows'
  $map = @{}
  foreach ($f in Get-ChildItem -LiteralPath $root -File -Force) { $map[$f.Name] = Get-HpSha256 ([IO.File]::ReadAllBytes($f.FullName)) }
  $loc = Join-Path $root 'localswim'
  if (Test-Path -LiteralPath $loc -PathType Leaf) { $map['localswim'] = Get-HpSha256 ([IO.File]::ReadAllBytes($loc)) }
  $map
}
# The steps an archive asks for, from its `steps` entry, or $null when it has none that is one line.
function Get-HpArchiveSteps([AllowNull()][byte[]]$Bytes) {
  $entries = Read-HpArchive $Bytes
  $e = @($entries | Where-Object { $_.Name -ceq 'steps' })
  if ($e.Count -ne 1) { return $null }
  $text = [Text.Encoding]::UTF8.GetString($e[0].Bytes)
  if ($text -cnotmatch '\A[a-z0-9-]+( [a-z0-9-]+)*\n\z') { return $null }
  , @($text.TrimEnd("`n") -split ' ')
}
# What is wrong with an archive for a host that is set up from it: its form (ustar, regular files alone, mode 0600,
# the manifest first, then `steps`, the platform's scripts, its files, the CA's line and CLAUDE.md), the manifest's
# own form and hashes, the steps of the kind of run, each file's bytes against the repository's, and that nothing in it
# is a private key or any text of $Secrets. -ClaudeMd is the laptop's file's text, or $null when it has none. A Linux
# host's files are under `system/`, with setup.sh and bootstrap.sh before them; a Windows host's archive is flat.
function Get-HpArchiveProblems {
  param([Parameter(Mandatory)]$H, [AllowNull()][byte[]]$Bytes, [AllowNull()]$ClaudeMd, [string[]]$Secrets = @(), [string]$Platform = 'linux/arm64', [ValidateSet('setup', 'sync', 'bootstrap')][string]$Kind = 'setup')
  $p = [System.Collections.Generic.List[string]]::new()
  $entries = Read-HpArchive $Bytes
  if ($null -eq $entries) { $p.Add('The first connection''s bytes are not a gzip''d tar'); return $p.ToArray() }
  $names = @($entries | ForEach-Object { $_.Name })
  if (@($entries | Where-Object { $_.Format -cne 'Ustar' }).Count -gt 0) { $p.Add('An entry is not of the ustar format') }
  if (@($entries | Where-Object { $_.Type -cne 'RegularFile' }).Count -gt 0) { $p.Add('An entry is not a regular file') }
  if (@($entries | Where-Object { $_.Mode -ne 384 }).Count -gt 0) { $p.Add('An entry''s mode is not 0600') }
  if (@($names | Select-Object -Unique).Count -ne $names.Count) { $p.Add('A name is in the archive twice') }
  $win = $Platform -clike 'windows/*'
  $folder = if ($win) { '' } else { 'system/' }
  $scripts = if ($win) { @() } else { @('setup.sh', 'bootstrap.sh') }
  $files = if ($win) { Get-HpRepoWindowsMap } else { Get-HpRepoSystemMap }
  $fileNames = @($files.Keys | ForEach-Object { "$folder$_" })
  $claude = if ($null -ne $ClaudeMd) { @('CLAUDE.md') } else { @() }
  $first = @('manifest.json', 'steps') + $scripts
  if ($names.Count -lt $first.Count -or (($names[0..($first.Count - 1)]) -join "`n") -cne ($first -join "`n")) { $p.Add("The archive does not start with $($first -join ', ')"); return $p.ToArray() }
  $last = @("${folder}agentspace_ca.pub") + $claude
  $tail = @($names | Select-Object -Last $last.Count)
  if (($tail -join "`n") -cne ($last -join "`n")) { $p.Add("The archive does not end with $($last -join ' and ')") }
  $middle = @($names | Select-Object -Skip $first.Count | Select-Object -SkipLast $last.Count)
  if ((@($middle | Sort-Object) -join "`n") -cne (@($fileNames | Sort-Object) -join "`n")) { $p.Add('The file entries are not exactly the platform''s files of the repository') }
  # The manifest: its lines, no others, each ending in one line feed, one for each other entry in its order.
  $want = '{"format":1,"entries":[' + "`n"
  $rest = @($entries | Select-Object -Skip 1)
  for ($i = 0; $i -lt $rest.Count; $i++) {
    $want += '{"path":"' + $rest[$i].Name + '","sha256":"' + (Get-HpSha256 $rest[$i].Bytes) + '"}' + $(if ($i -lt $rest.Count - 1) { ',' } else { '' }) + "`n"
  }
  $want += "]}`n"
  if (-not (Test-HpSameBytes $entries[0].Bytes ([Text.UTF8Encoding]::new($false).GetBytes($want)))) { $p.Add('manifest.json is not its pinned lines, naming every other entry with its SHA-256 in the archive''s order') }
  $steps = Get-HpArchiveSteps $Bytes
  if ($null -eq $steps) { $p.Add('The steps entry is not one line of step names with one space between, ending in one line feed') }
  elseif ((@($steps | Sort-Object) -join ' ') -cne (@(Get-HpSteps $Platform $Kind | Sort-Object) -join ' ')) { $p.Add("The steps of the archive are not those of a $Kind of $Platform (they are $($steps -join ' '))") }
  if (-not $win) {
    $setupScript = Join-Path $script:HpRepo 'box\setup.sh'
    $at = [Array]::IndexOf($names, 'setup.sh')
    if ($at -ge 0 -and (-not (Test-Path -LiteralPath $setupScript -PathType Leaf) -or -not (Test-HpSameBytes $entries[$at].Bytes ([IO.File]::ReadAllBytes($setupScript))))) { $p.Add('setup.sh is not the repository''s box\setup.sh') }
    $at = [Array]::IndexOf($names, 'bootstrap.sh')
    if ($at -ge 0 -and -not (Test-HpSameBytes $entries[$at].Bytes (Get-HpBootstrapBytes))) { $p.Add('bootstrap.sh is not the repository''s box\bootstrap.sh') }
  }
  foreach ($e in @($entries | Where-Object { $fileNames -ccontains $_.Name })) {
    $key = $e.Name.Substring($folder.Length)
    if ((Get-HpSha256 $e.Bytes) -cne $files[$key]) { $p.Add("$($e.Name) is not the repository's file"); break }
  }
  $ca = @($entries | Where-Object { $_.Name -ceq "${folder}agentspace_ca.pub" })
  if ($ca.Count -eq 1) {
    $pub = ([IO.File]::ReadAllText((Join-Path $H.UserProfile '.agentspace\ca\agentspace_ca.pub')).Trim() -split '\s+')[0..1] -join ' '
    if (-not (Test-HpSameBytes $ca[0].Bytes ([Text.UTF8Encoding]::new($false).GetBytes("$pub`n")))) { $p.Add('The CA entry is not the CA''s key and one line feed') }
  }
  if ($claude.Count) {
    $md = @($entries | Where-Object { $_.Name -ceq 'CLAUDE.md' })
    if ($md.Count -eq 1 -and -not (Test-HpSameBytes $md[0].Bytes ([Text.UTF8Encoding]::new($false).GetBytes($ClaudeMd)))) { $p.Add('CLAUDE.md is not the laptop''s file, byte for byte') }
  }
  # Nothing secret travels: no private key and no token, in any entry (the archive is not where the tokens go).
  foreach ($e in $entries) {
    $text = [Text.Encoding]::UTF8.GetString($e.Bytes)
    if ($text -cmatch 'PRIVATE KEY') { $p.Add("The entry $($e.Name) holds a private key"); break }
    foreach ($s in $Secrets) { if ($s -and $text.Contains($s)) { $p.Add("The entry $($e.Name) holds a token"); break } }
  }
  $p.ToArray()
}

# ---- Seeding the home ------------------------------------------------------------------------------
# The host registry as a writer writes it (docs/state.md, The host registry): swimcoach's ordinary
# record first (D128), each record's members in the table's order, compact, UTF-8 without a byte order
# mark, one LF.
function Get-HpHostsText {
  param([string]$BoxId = '', [string[]]$Records = @(), [string]$BoxLastAttempt = '', [switch]$NoInstanceType)
  $box = '{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"' + $(if ($BoxId) { ',"instance_id":"' + $BoxId + '"' } else { '' }) + $(if (-not $NoInstanceType) { ',"instance_type":"m9g.xlarge"' } else { '' }) + $(if ($BoxLastAttempt) { ',"last_attempt_at":"' + $BoxLastAttempt + '"' } else { '' }) + '}'
  '{"version":0,"hosts":[' + ((@($box) + $Records) -join ',') + ']}' + "`n"
}
function New-HpRecord([string]$Project, [string]$State, [string]$Id = '', [string]$LastAttempt = '', [switch]$NoInstanceType) {
  '{"project":"' + $Project + '","stack":"agentspace-host-' + $Project + '","state":"' + $State + '"' + $(if ($Id) { ',"instance_id":"' + $Id + '"' } else { '' }) + $(if ($State -ceq 'ready' -and -not $NoInstanceType) { ',"instance_type":"m9g.xlarge"' } else { '' }) + $(if ($LastAttempt) { ',"last_attempt_at":"' + $LastAttempt + '"' } else { '' }) + '}'
}
function Set-HpHosts($H, [string]$Text) { Write-HpFile -H $H -Path (Get-HpHostsFile $H) -Text $Text }
# The registry as parsed JSON: the records in order, or $null when there is no valid file.
function Read-HpHosts($H) {
  $f = Get-HpHostsFile $H
  if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { return $null }
  try { (ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($f)) -AsHashtable -DateKind String).hosts } catch { $null }
}
function Get-HpRecord($H, [string]$Project) {
  $hosts = Read-HpHosts $H
  if ($null -eq $hosts) { return $null }
  foreach ($r in $hosts) { if ($r['project'] -ceq $Project) { return $r } }
  $null
}
function Get-HpRecordFromText([string]$Text, [string]$Project) {
  try { foreach ($r in (ConvertFrom-Json -InputObject $Text -AsHashtable -DateKind String).hosts) { if ($r['project'] -ceq $Project) { return $r } } } catch { }
  $null
}
function Get-HpFileBytes([string]$Path) { if (Test-Path -LiteralPath $Path -PathType Leaf) { [IO.File]::ReadAllBytes($Path) } else { $null } }
function Test-HpSameBytes($A, $B) {
  $x = if ($null -eq $A) { '' } else { [Convert]::ToBase64String([byte[]]$A) }
  $y = if ($null -eq $B) { '' } else { [Convert]::ToBase64String([byte[]]$B) }
  $x -ceq $y
}

# The files `deploy` and the project list need: the public key, the stack parameters (their
# `InstanceType` and `RootVolumeGiB` among them, which no host takes from the file: a new host's
# stack takes `SubnetId` and `VpcId` alone), the project list and the registry.
function Initialize-HpHome {
  param(
    [Parameter(Mandatory)]$H,
    [string]$HostsText = (Get-HpHostsText -BoxId $script:HpBoxId),
    [string]$ProjectsText = '{"version":0,"projects":[{"name":"agentspace","approved":"2026-11-20"}]}' + "`n",
    [switch]$NoProjects
  )
  Write-HpFile -H $H -Path (Join-Path $H.UserProfile '.ssh\id_ed25519.pub') -Text "$($script:HpKeyLine)`r`n"
  Write-HpFile -H $H -Path (Join-Path $H.UserProfile '.agentspace\stack-parameters.json') -Text '{"version":0,"parameters":{"SubnetId":"SUBNET_VALUE","VpcId":"VPC_VALUE","InstanceType":"m9g.4xlarge","RootVolumeGiB":"64"}}'
  if ($HostsText) { Set-HpHosts $H $HostsText }
  if (-not $NoProjects) { Write-HpFile -H $H -Path (Join-Path $H.UserProfile '.agentspace\projects.json') -Text $ProjectsText }
}

# A fake localswim receipt and Bot credential (DPAPI-protected for the current user, as localswim's is),
# so that `sync`'s push is due and reaches the stand-in ssh. The token is made up and never printed.
function New-HpFakeLocalswim {
  param([Parameter(Mandatory)]$H)
  $base = 'http://127.0.0.1:18811'
  $token = 'conformance-fake-token-' + [guid]::NewGuid().ToString('N').Substring(0, 20)
  $lsDir = Join-Path $H.UserProfile 'AppData\Local\localswim-v2'
  $credDir = Join-Path $lsDir 'cred'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $H -Path $credDir) | Out-Null
  Write-HpFile -H $H -Path (Join-Path $lsDir 'service.json') -Text (ConvertTo-Json -Compress -InputObject @{ base = $base; credential_directory = $credDir })
  $hex = Get-ConformanceProtectedHex -Plain $token
  Write-HpFile -H $H -Path (Join-Path $credDir 'bot.json') -Text (ConvertTo-Json -Compress -InputObject ([ordered]@{ format = 'localswim-credential'; format_version = 1; role = 'bot'; token_dpapi_hex = $hex }))
  $token
}
# A CLAUDE.md for `sync`'s steps 5 and 6.
function New-HpClaudeMd($H) { Write-HpFile -H $H -Path (Join-Path $H.UserProfile '.claude\CLAUDE.md') -Text "A made-up instruction file.`n" }

# One lease record of the lease state file, as create writes a pending one.
function New-HpLeaseRecord {
  param([string]$Id, [string]$Project = 'agentspace', [string]$State = 'pending')
  $r = [ordered]@{ id = $Id; project = $Project; state = $State; platform = 'linux/arm64'; profile = 'agent-linux'; size = 'm'; ttl_seconds = 3600; created_at = '2026-11-21T00:00:00Z' }
  if ($State -eq 'released') { $r['released_at'] = '2026-11-21T00:10:00Z' }
  $r['driver'] = 'ec2'
  $r
}
function Set-HpLeases($H, $Records) {
  Write-HpFile -H $H -Path (Get-HpLeasesFile $H) -Text ((ConvertTo-Json -InputObject ([ordered]@{ version = 0; leases = @($Records) }) -Compress -Depth 8) + "`n")
}
function Read-HpLeases($H) {
  $f = Get-HpLeasesFile $H
  if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { return $null }
  try { (ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($f)) -AsHashtable -DateKind String).leases } catch { $null }
}

# ---- Running the operator ---------------------------------------------------------------------------
# The environment of one run: the four seam variables, the zone, no ProxyCommand override unless the
# case gives one, and a PATH that finds no `go` unless $WithGo (a run with $WithGo builds with the `go`
# stand-in, and only when C:\Projects\localswim exists: see Invoke-HpInHome -NeedsLocalswim), with only
# Windows' own folder on it.
function Get-HpEnvironment {
  param([Parameter(Mandatory)]$S, [switch]$WithGo, [hashtable]$Extra = @{})
  $sys = Join-Path $env:SystemRoot 'System32'
  $path = if ($WithGo) { $S.GoDir + ';' + $sys } else { $sys }
  $e = @{ AGENTSPACE_AWS_CMD = $S.aws; AGENTSPACE_SSH_CMD = $S.ssh; AGENTSPACE_SCP_CMD = $S.scp; AGENTSPACE_CURL_CMD = $S.curl; AGENTSPACE_TIMEZONE = 'America/New_York'; AGENTSPACE_PROXY_COMMAND = $null; PATH = $path }
  foreach ($k in $Extra.Keys) { $e[$k] = $Extra[$k] }
  $e
}
function Invoke-HpOperator {
  param([Parameter(Mandatory)]$H, [Parameter(Mandatory)]$S, [Parameter(Mandatory)][string[]]$Arguments, [switch]$WithGo, [hashtable]$Extra = @{}, [int]$Timeout = 300)
  Invoke-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD' -ConformanceHome $H -Arguments $Arguments -Environment (Get-HpEnvironment -S $S -WithGo:$WithGo -Extra $Extra) -TimeoutSeconds $Timeout
}
# Starts the operator in a thread job, through the harness, so that the check can act at a hook while
# it runs. Receive it with Wait-HpOperatorJob.
function Start-HpOperatorJob {
  param([Parameter(Mandatory)]$H, [Parameter(Mandatory)]$S, [Parameter(Mandatory)][string[]]$Arguments, [switch]$WithGo, [hashtable]$Extra = @{}, [int]$Timeout = 300)
  $envir = Get-HpEnvironment -S $S -WithGo:$WithGo -Extra $Extra
  Start-ThreadJob -ArgumentList $script:HpHelpers, $H, $Arguments, $envir, $Timeout -ScriptBlock {
    param($helpers, $home1, $args1, $env1, $timeout)
    . $helpers
    Invoke-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD' -ConformanceHome $home1 -Arguments $args1 -Environment $env1 -TimeoutSeconds $timeout
  }
}
function Wait-HpOperatorJob($Job) {
  $r = $Job | Wait-Job | Receive-Job
  $Job | Remove-Job -Force
  $r
}
# Waits for a hook's stand-in to reach it (up to $Seconds), or for the run's job to end; returns whether
# the hook was reached. A build that never reaches the hook (the v0.06 operator, which has no provision)
# ends its job at once, so the check never waits out the limit.
function Wait-HpHook {
  param([Parameter(Mandatory)]$S, [Parameter(Mandatory)][string]$Name, $Job, [int]$Seconds = 240)
  $flag = Join-Path $S.Dir "hook-$Name.reached"
  $until = [DateTime]::UtcNow.AddSeconds($Seconds)
  while (-not (Test-Path -LiteralPath $flag) -and [DateTime]::UtcNow -lt $until) {
    if ($Job -and $Job.State -in 'Completed', 'Failed', 'Stopped') { break }
    Start-Sleep -Milliseconds 100
  }
  Test-Path -LiteralPath $flag
}
function Release-HpHook {
  param([Parameter(Mandatory)]$H, [Parameter(Mandatory)]$S, [Parameter(Mandatory)][string]$Name)
  Write-HpFile -H $H -Path (Join-Path $S.Dir "hook-$Name.go") -Text 'x'
}

# ---- What the stand-ins saw -------------------------------------------------------------------------
# Every call in order: n, kind, ticks, args, alias, class, paths, opdirs, lockHeld, cwd, goenv, ready, tailscale and
# envSecrets.
function Get-HpCalls($S) {
  $log = Join-Path $S.Dir 'calls.jsonl'
  if (-not (Test-Path -LiteralPath $log -PathType Leaf)) { return @() }
  @(Get-Content -LiteralPath $log | Where-Object { $_.Trim() -ne '' } | ForEach-Object { ConvertFrom-Json -InputObject $_ -AsHashtable })
}
# What each Run Command of the GPU setup asked, in order (the stand-in's gpu-calls.log).
function Get-HpGpuAsked($S) {
  $log = Join-Path $S.Dir 'gpu-calls.log'
  if (-not (Test-Path -LiteralPath $log -PathType Leaf)) { return @() }
  @(Get-Content -LiteralPath $log | Where-Object { $_ -ne '' })
}
# What each call of the Tailscale step asked, in order (the stand-in's tailscale-calls.log).
function Get-HpTailscaleAsked($S) {
  $log = Join-Path $S.Dir 'tailscale-calls.log'
  if (-not (Test-Path -LiteralPath $log -PathType Leaf)) { return @() }
  @(Get-Content -LiteralPath $log | Where-Object { $_ -ne '' })
}
# The name a call goes by: `aws <service> <operation>`, `ssh`, `scp`, `go`.
function Get-HpCallName($Call) {
  if ($Call['kind'] -eq 'aws') { return 'aws ' + (($Call['a'] | Select-Object -First 2) -join ' ') }
  $Call['kind']
}
function Get-HpStdin($S, [int]$N) {
  $f = Join-Path $S.Dir "stdin\$N.bin"
  if (Test-Path -LiteralPath $f -PathType Leaf) { [IO.File]::ReadAllBytes($f) } else { $null }
}
function Get-HpSnapshotText($S, [int]$N) {
  $f = Join-Path $S.Dir "snap\$N.json"
  if (Test-Path -LiteralPath $f -PathType Leaf) { [IO.File]::ReadAllText($f) } else { $null }
}

# The seconds field of a `done` line's rest (D244 B10): ` seconds=<n>`, a whole number, the line's last field but
# for a ` reason=`, which runs to the line's end. `Rest` is the rest without it, and `Seconds` the number, or
# $null. A field that is malformed, or stands anywhere else, is left in `Rest`, so that a case sees it.
function Split-HpSeconds([AllowEmptyString()][string]$Rest) {
  $at = $Rest.IndexOf(' reason=', [StringComparison]::Ordinal)
  $head = if ($at -ge 0) { $Rest.Substring(0, $at) } else { $Rest }
  $tail = if ($at -ge 0) { $Rest.Substring($at) } else { '' }
  $m = [regex]::Match($head, '\A(?<before>.*) seconds=(?<n>0|[1-9][0-9]*)\z')
  $n = [long]0
  if ($m.Success -and [long]::TryParse($m.Groups['n'].Value, [ref]$n)) { return [pscustomobject]@{ Rest = $m.Groups['before'].Value + $tail; Seconds = $n } }
  [pscustomobject]@{ Rest = $Rest; Seconds = $null }
}

# The lines of the provisioning log: each parsed into Time, Step, Outcome, the rest and, for a `done` line, its
# Seconds, which `Rest` then does not hold (Split-HpSeconds). $Raw holds the lines as written, and $Bytes the
# file's bytes (or $null when there is no file).
#
# **A new host's `deploy unshared` line is in Unshared and not in Lines** (operator.md, provision; #0646), so a case's
# lines are its steps' alone. It is taken out only in its place, right before the deploy step's next line, and only with
# the exact reason of a region that has no agentspace-shared, as the stand-in answers: any other stays in Lines, where a
# case's comparison finds it. test-shared-stack.ps1 holds the line itself, in the file as it was written.
function Read-HpLog($H, [string]$Project) {
  $f = Get-HpLogFile $H $Project
  $bytes = Get-HpFileBytes $f
  $lines = @()
  if ($null -ne $bytes) {
    $text = [Text.UTF8Encoding]::new($false).GetString($bytes)
    $lines = @($text -split "`n" | Where-Object { $_ -ne '' })
  }
  $parsed = @(foreach ($l in $lines) {
      $m = [regex]::Match($l, '^(?<t>\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ) (?<step>[a-z]+) (?<out>[a-z]+)(?<rest>.*)$')
      $rest = $m.Groups['rest'].Value
      $seconds = $null
      if ($m.Success -and $m.Groups['out'].Value -ceq 'done') {
        $split = Split-HpSeconds $rest
        $rest = $split.Rest
        $seconds = $split.Seconds
      }
      [pscustomobject]@{ Raw = $l; Ok = $m.Success; Time = $m.Groups['t'].Value; Step = $m.Groups['step'].Value; Outcome = $m.Groups['out'].Value; Rest = $rest; Seconds = $seconds }
    })
  $own = @(for ($i = 0; $i -lt $parsed.Count - 1; $i++) {
      $l = $parsed[$i]
      if ($l.Step -ceq 'deploy' -and $l.Outcome -ceq 'unshared' -and $parsed[$i + 1].Step -ceq 'deploy' -and $parsed[$i + 1].Outcome -cne 'unshared' -and
        $l.Rest -cmatch '^ reason=.* longer: (?<region>[a-z0-9-]+) has no stack ' -and $l.Rest -ceq " reason=$(Get-HpNoSharedLine $Matches['region'])") { $l }
    })
  [pscustomobject]@{ Bytes = $bytes; Lines = @($parsed | Where-Object { $own -notcontains $_ }); Unshared = $own }
}
# What D244 B10 says of a run's seconds, over the lines of one run that ended well: every `done` line has them,
# no other line holds the field, and `run done`'s, the time of the whole run, are not under any step's.
function Add-HpSecondsProblems($Problems, $Lines) {
  $all = @($Lines | Where-Object { $_.Ok })
  $done = @($all | Where-Object { $_.Outcome -ceq 'done' })
  if ($done.Count -eq 0) { $Problems.Add('The log holds no done line'); return }
  $without = @($done | Where-Object { $null -eq $_.Seconds })
  if ($without.Count -gt 0) { $Problems.Add("$($without.Count) done line(s) have no seconds=<n> as the last field before any reason, the first the $($without[0].Step) line") }
  # A set-up's `part` line holds the host's own seconds (#0647).
  $stray = @($all | Where-Object { -not ($_.Step -ceq 'setup' -and $_.Outcome -ceq 'part') -and @($_.Rest -csplit ' reason=', 2)[0] -cmatch ' seconds=' })
  if ($stray.Count -gt 0) { $Problems.Add("The $($stray[0].Step) $($stray[0].Outcome) line holds seconds= where none MUST be") }
  $run = @($done | Where-Object { $_.Step -ceq 'run' })
  if ($run.Count -ne 1) { $Problems.Add("There are $($run.Count) run done lines, not one") }
  elseif ($null -ne $run[0].Seconds) {
    $longer = @($done | Where-Object { $_.Step -cne 'run' -and $null -ne $_.Seconds -and $_.Seconds -gt $run[0].Seconds })
    if ($longer.Count -gt 0) { $Problems.Add("The $($longer[0].Step) done line's seconds are more than run done's") }
  }
}
# ---- Masking what a failure reason quotes -----------------------------------------------------------
# A line the log's parser cannot parse is quoted raw in a failure's reason (Get-HpLogShape), and a case's log
# is in its throwaway home, which New-ConformanceHome makes under %TEMP%, so such a line MAY name the temp
# folder or the profile, and so the Windows user name, in its long form or its 8.3 short form (card #0230).
# Every raw line a reason quotes MUST pass through ConvertTo-HpMasked first (AGENTS.md, "Terry's real files in
# a review"). It is the suite's one mask, ConvertTo-ConformanceMasked (conformance\mask-common.ps1, which the
# harness dot-sources; #0243), kept under this name for the files that call it.
function ConvertTo-HpMasked([AllowNull()][AllowEmptyString()][string]$Text) { ConvertTo-ConformanceMasked $Text }

# `<step> <outcome>` of each line, joined by commas, with a `place done placed=<n>` kept whole, and a `setup part`
# with its name and without its seconds. A line that does
# not parse is quoted after a `?`, masked: a parsed line holds a step and an outcome of [a-z]+ and a place line's
# ` placed=<n>`, none of which can name a path, so a case that compares the shape sees the same value as before.
function Get-HpLogShape($Log) {
  # A set-up's part keeps its name and not its seconds, and the localswim part is left out (Get-HpLocalswimPartProblems).
  (@($Log.Lines | Where-Object { -not ($_.Ok -and $_.Step -ceq 'setup' -and $_.Outcome -ceq 'part' -and $_.Rest -cmatch '^ name=localswim(\s|$)') } | ForEach-Object { if ($_.Ok) { "$($_.Step) $($_.Outcome)" + $(if ($_.Step -eq 'place' -and $_.Rest -match '^ placed=\d+$') { $_.Rest } elseif ($_.Step -ceq 'setup' -and $_.Outcome -ceq 'part' -and $_.Rest -cmatch '^ (name=[a-z0-9-]+) ') { " $($Matches[1])" } else { '' }) } else { '?' + (ConvertTo-HpMasked $_.Raw) } })) -join ','
}

# The stderr of a run split at line feeds, the last line feed ending no further line.
function Get-HpLines([string]$Text) {
  if ($Text.Length -eq 0) { return , @() }
  if ($Text.EndsWith("`n")) { $Text = $Text.Substring(0, $Text.Length - 1) }
  , @($Text -split "`n")
}

# The line that ends the stderr of a run that succeeded when the host could not then be stopped (docs/operator.md,
# provision, "When a run has ended"; D252 A9). A home with no lease state file, as Initialize-HpHome leaves it, is such a
# case, and $Why is then that file's reason. A run that failed prints no such line. What a run's end does to its host is
# test-provision-end-stop.ps1's to show.
function Get-HpNotStoppedLine($H, [string]$Why = "The lease state file $(Get-HpLeasesFile $H) cannot be read: the file does not exist.") {
  "agentspace: The host was not stopped after its run: $Why"
}
# The reason of that line when the lease state lock was held past its 30 seconds.
function Get-HpLeaseLockHeld($H) { "The lease state lock $(Join-Path $H.StateDir 'leases.lock') is held by another program; try again." }

# ---- Reporting ---------------------------------------------------------------------------------------
function New-HpProblems { , [System.Collections.Generic.List[string]]::new() }
function Write-HpProblems([string]$Name, $Problems) {
  if ($Problems.Count -eq 0) { Write-ConformanceResult -Name $Name -Status PASS }
  else { Write-ConformanceResult -Name $Name -Status FAIL -Reason (ConvertTo-ConformanceMasked ($Problems -join '; ')) }
}
function Add-HpRunProblems($Problems, $Run, [int]$ExitCode) {
  if ($Run.TimedOut) { $Problems.Add('It timed out') }
  elseif ($Run.ExitCode -ne $ExitCode) { $Problems.Add("Exit $($Run.ExitCode), not $ExitCode") }
  if ($Run.Stderr -match 'CategoryInfo|At line:|Exception|panicked') { $Problems.Add('Stderr shows a runtime error record') }
}
# The UTC time form of the registry and the log.
$script:HpTimeForm = '^\d{4}-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])T([01]\d|2[0-3]):[0-5]\d:[0-5]\dZ$'

# ---- Shared checks ------------------------------------------------------------------------------------
# The one reason of a case whose operator, named by AGENTSPACE_OPERATOR_CMD, has no agentspace-ssh-proxy.exe beside
# it (E1.4-T06-S01, #0415; D147 E7). It is fixed text and MUST name no path.
$script:HpNoProxyReason = 'agentspace-ssh-proxy.exe is not beside the program AGENTSPACE_OPERATOR_CMD names, so this build is not the one under test: a run that reaches sync fails at its alias step without it, as operator.md, How each program finds the others, and How the operator reaches a host, step 4, say it MUST; none of the case''s own steps was run, its AWS gate included: build every program into one folder with cargo xtask dist, and name the operator there'
# True when the gate and the program allow the file's checks to run; otherwise writes the one result.
#   1. When AGENTSPACE_OPERATOR_CMD is set and not empty, and agentspace-ssh-proxy.exe is not a file in the folder
#      of the program it names, the case is a FAIL with $script:HpNoProxyReason, and none of the case's own work
#      runs: not the AWS gate, the stand-ins or $Body. New-ConformanceHome has already run the operator's
#      ca -Quiet for the throwaway home by then. A run that reaches sync fails at its alias step without the proxy,
#      as it MUST (docs/operator.md, How each program finds the others; How the operator reaches a host, step 4),
#      though many cases here end before sync. So such a build is not the one under test, and every case fails
#      alike with the one reason (D147 E7, R1). The check is made only on that
#      path, the one Get-ConformanceProgram takes for a set variable. With the variable unset or empty, the
#      program is the install folder's default, which a check touches only by running it (docs/conformance.md,
#      Naming the program under test), so no check is made there.
#   2. The AWS gate, once per file: SKIPPED with its reason unless every AWS CLI is unreachable.
#   3. A FAIL when no program is named, or when the harness made no throwaway CA.
function Test-HpReady {
  param([Parameter(Mandatory)]$H, [Parameter(Mandatory)][string]$Name)
  $set = [Environment]::GetEnvironmentVariable('AGENTSPACE_OPERATOR_CMD')
  if (-not [string]::IsNullOrEmpty($set)) {
    $proxy = Join-Path (Split-Path -Parent ([IO.Path]::GetFullPath($set))) 'agentspace-ssh-proxy.exe'
    if (-not (Test-Path -LiteralPath $proxy -PathType Leaf)) { Write-ConformanceResult -Name $Name -Status FAIL -Reason $script:HpNoProxyReason; return $false }
  }
  $program = Get-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD'
  # The AWS gate runs once per file: it probes every AWS CLI the operator can run (docs/conformance.md, The harness).
  if ($null -eq $script:HpGate) { $script:HpGate = Test-AwsUnreachable -ConformanceHome $H }
  if (-not $script:HpGate.Unreachable) { Write-ConformanceResult -Name $Name -Status SKIPPED -Reason $script:HpGate.Reason; return $false }
  if (-not $program) { Write-ConformanceResult -Name $Name -Status FAIL -Reason 'Neither AGENTSPACE_OPERATOR_CMD nor its default names a program'; return $false }
  if (-not $H.CaReady) { Write-ConformanceResult -Name $Name -Status FAIL -Reason "The harness made no throwaway CA ($($H.CaReason))"; return $false }
  $true
}
$script:HpGate = $null
# Makes a throwaway home and the stand-ins, runs $Body with them, and removes the home in a finally. An
# unexpected error is the case's FAIL, named $Name. A home for each case keeps every case independent.
# A case whose run builds the localswim CLI (a run with -WithGo) MUST pass -NeedsLocalswim: sync's step 7
# builds only when the localswim checkout exists on the machine (docs/operator.md, sync, step 7), so with
# no such folder the case reports SKIPPED, naming the folder. The check is one Test-Path -PathType
# Container on the folder and nothing more: it never lists, reads or writes anything in it.
$script:HpLocalswimCheckout = 'C:\Projects\localswim'
function Test-HpLocalswimFolder { Test-Path -LiteralPath $script:HpLocalswimCheckout -PathType Container }
function Invoke-HpInHome {
  param([Parameter(Mandatory)][scriptblock]$Body, [Parameter(Mandatory)][string]$Name, [switch]$NeedsLocalswim)
  # The localswim folder below is a Windows path, read before New-ConformanceHome, so the harness's check of
  # whether it can run here comes first (#0455; D165 R4a).
  Assert-ConformanceCanRun
  if ($NeedsLocalswim -and -not (Test-HpLocalswimFolder)) {
    Write-ConformanceResult -Name $Name -Status SKIPPED -Reason "The folder $($script:HpLocalswimCheckout) does not exist on this machine, so sync's step 7 builds nothing and a case that shows the build cannot run"
    return
  }
  $h = New-ConformanceHome
  try {
    if (-not (Test-HpReady -H $h -Name $Name)) { return }
    & $Body $h (New-HpStandIns $h)
  } catch {
    $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
    Write-ConformanceResult -Name $Name -Status FAIL -Reason "The check hit an error: $why at line $($_.InvocationInfo.ScriptLineNumber)"
  } finally {
    Remove-ConformanceHome -ConformanceHome $h
  }
}
# The files of the repository's box\system as relative path to SHA-256, and box\bootstrap.sh's bytes.
function Get-HpRepoSystemMap {
  $root = Join-Path $script:HpRepo 'box\system'
  $map = @{}
  foreach ($f in Get-ChildItem -LiteralPath $root -Recurse -File -Force) {
    $map[$f.FullName.Substring($root.TrimEnd('\').Length + 1).Replace('\', '/')] = [BitConverter]::ToString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes($f.FullName))).Replace('-', '').ToLowerInvariant()
  }
  $map
}
function Get-HpBootstrapBytes { [IO.File]::ReadAllBytes((Join-Path $script:HpRepo 'box\bootstrap.sh')) }
# Two path texts name the same place, without regard to case.
function Test-HpSamePath([string]$A, [string]$B) {
  if ([string]::IsNullOrEmpty($A) -or [string]::IsNullOrEmpty($B)) { return $false }
  [IO.Path]::GetFullPath($A).TrimEnd('\') -ieq [IO.Path]::GetFullPath($B).TrimEnd('\')
}
# The 32-hex folder name under the operator's folder that a path argument names, or $null.
function Get-HpOperatorHex($H, [string]$Path) {
  $root = (Join-Path $H.UserProfile '.agentspace\operator').TrimEnd('\') + '\'
  if ($Path.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) {
    $first = ($Path.Substring($root.Length) -split '\\')[0]
    if ($first -cmatch '^[0-9a-f]{32}$') { return $first }
  }
  $null
}
# The 32-hex folders that exist under the operator's folder now.
function Get-HpOperatorFolders($H) {
  $root = Join-Path $H.UserProfile '.agentspace\operator'
  if (-not (Test-Path -LiteralPath $root -PathType Container)) { return @() }
  @(Get-ChildItem -LiteralPath $root -Directory -Force | Where-Object { $_.Name -cmatch '^[0-9a-f]{32}$' } | ForEach-Object { $_.Name })
}
# True when a file can be opened for read with no sharing, that is, nobody holds it.
function Test-HpFreeLock([string]$Path) {
  if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $true }
  try { $fs = [IO.File]::Open($Path, 'Open', 'Read', 'None'); $fs.Dispose(); $true } catch { $false }
}
# Holds a lock file as the operator does: the open handle with no sharing is the lock. Returns the stream.
function Hold-HpLock {
  param([Parameter(Mandatory)]$H, [Parameter(Mandatory)][string]$Path)
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $H -Path (Split-Path -Parent $Path)) | Out-Null
  [IO.File]::Open((Assert-ConformancePath -ConformanceHome $H -Path $Path), 'OpenOrCreate', 'ReadWrite', 'None')
}
# The AWS answers of a healthy run for a host: the stack's existence check and its
# InstanceId output, the deploy (which writes a marker to stdout), and a running instance launched long ago.
function Get-HpHostAws {
  param([string]$Project = 'agentspace', [string]$Id = $script:HpHostId, [switch]$Exists, [string]$Status = 'UPDATE_COMPLETE')
  $stack = "agentspace-host-$Project"
  $ds = if ($Exists) { @((New-HpStack $stack $Status $Id)) } else { @((New-HpNoStack $stack), (New-HpStack $stack 'CREATE_COMPLETE' $Id)) }
  @{ 'cloudformation describe-stacks' = $ds; 'cloudformation deploy' = @((New-HpStep "deploy-out`n")); 'ec2 describe-instances' = @((New-HpDescribe -Id $Id)) }
}
# The read of the host's machine that a provisioning run makes right before the `cloudformation deploy` of a stack that
# is there, for a host whose record holds an instance ID: the baseline of the look while the stack waits (D252 A6;
# docs/operator.md, deploy, "A machine that AWS could not start"). Its name as Get-HpSequence gives it, and its
# arguments as one text, without the program's name.
$script:HpLookCall = 'aws ec2 describe-instances'
function Get-HpLookArguments([string]$Id = $script:HpHostId, [string]$Region = 'us-east-2') { "ec2 describe-instances --region $Region --output json --instance-ids $Id" }
# The names of every call in order, with an ssh as ssh:<class>.
function Get-HpSequence($Calls) {
  @($Calls | ForEach-Object { if ($_['kind'] -eq 'ssh') { 'ssh:' + $_['class'] } elseif ($_['kind'] -eq 'scp' -and $_['class'] -cin 'setup', 'localswim') { 'scp:' + $_['class'] } else { Get-HpCallName $_ } })
}
# The AWS calls of a patch wait by Session Manager for the host whose instance is $Id, as the argument lists the
# stand-in logs, in the order of docs/operator.md, Calls by command, and The patch wait: one `ssm
# describe-instance-information`, one `ssm send-command` with the comment `agentspace sync: patch check`, and
# one `ssm get-command-invocation` of the command the send answered, which with the stand-in's default
# answers is the command ID of zeros. The send's question is the patch check's own wording, so its value is `commands=`
# and then anything. From #0652 the GPU setup's restart alone waits with that comment: a set-up, `sync` and
# `bootstrap` wait for the patch run on the host.
$script:HpPatchWaitCommandId = '00000000-0000-0000-0000-000000000000'
$script:HpPatchWaitSequence = @('aws ssm describe-instance-information', 'aws ssm send-command', 'aws ssm get-command-invocation')
function Get-HpPatchWaitCalls([string]$Id) {
  $calls = [System.Collections.Generic.List[object]]::new()
  $calls.Add([string[]]@('ssm', 'describe-instance-information', '--region', 'us-east-2', '--output', 'json', '--filters', "Key=InstanceIds,Values=$Id"))
  $calls.Add([string[]]@('ssm', 'send-command', '--region', 'us-east-2', '--output', 'json', '--instance-ids', $Id, '--document-name', 'AWS-RunShellScript', '--comment', 'agentspace sync: patch check', '--parameters', 're:^commands='))
  $calls.Add([string[]]@('ssm', 'get-command-invocation', '--region', 'us-east-2', '--output', 'json', '--command-id', $script:HpPatchWaitCommandId, '--instance-id', $Id))
  $calls.ToArray()
}
# The line a deploy prints for a stack it creates when the region has no agentspace-shared, which is how the stand-in
# answers by default (docs/operator.md, What a new host shares; #0646), and the arguments of the one read it makes.
function Get-HpNoSharedLine([string]$Region = 'us-east-2') { "This host's stack makes its own role and security group, about 2 minutes longer: $Region has no stack agentspace-shared; 'agentspace-operator shared -Region $Region' makes one." }
function Get-HpCallSharedArgs([string]$Region = 'us-east-2') { , [string[]]@('cloudformation', 'describe-stacks', '--region', $Region, '--output', 'json', '--stack-name', 'agentspace-shared') }
# Problems found in a run's reads of agentspace-shared (#0646): a run that created a stack MUST make exactly one, with
# the arguments of Get-HpCallSharedArgs, after its image read and before its first cloudformation deploy; any other
# run MUST make none.
function Get-HpSharedReadProblems($Calls, [ValidateSet('Create', 'Update', 'None')][string]$Deploy, [string]$Region = 'us-east-2') {
  $problems = [System.Collections.Generic.List[string]]::new()
  $all = @($Calls)
  $reads = @(); $deployAt = -1; $imageAt = -1
  for ($i = 0; $i -lt $all.Count; $i++) {
    $c = $all[$i]
    if ($c['kind'] -ne 'aws') { continue }
    if ($c['a'] -ccontains 'agentspace-shared') { $reads += , @($i, @($c['a'])) }
    if ($c['a'][0] -ceq 'ssm' -and $c['a'][1] -ceq 'get-parameter' -and $imageAt -lt 0) { $imageAt = $i }
    if ($c['a'][0] -ceq 'cloudformation' -and $c['a'][1] -ceq 'deploy' -and $deployAt -lt 0) { $deployAt = $i }
  }
  if ($Deploy -ne 'Create') {
    if ($reads.Count -ne 0) { $problems.Add("There were $($reads.Count) reads of agentspace-shared, not none, for a run whose deploy created no stack") }
    return $problems.ToArray()
  }
  if ($reads.Count -ne 1) { $problems.Add("There were $($reads.Count) reads of agentspace-shared, not the creating deploy's one"); return $problems.ToArray() }
  if ((@($reads[0][1]) -join "`n") -cne ((Get-HpCallSharedArgs $Region) -join "`n")) { $problems.Add("The read of the shared stack is not 'cloudformation describe-stacks --region $Region --output json --stack-name agentspace-shared'") }
  if ($imageAt -lt 0 -or $reads[0][0] -lt $imageAt) { $problems.Add('The read of agentspace-shared did not come after the image read') }
  if ($deployAt -lt 0 -or $reads[0][0] -gt $deployAt) { $problems.Add('The read of agentspace-shared did not come before cloudformation deploy') }
  $problems.ToArray()
}
# Problems found in a run's image reads, its `ssm get-parameter` calls (deploy, step 3; pins L2 and L3 of v1.0-T00;
# the architect's P13 of v1.0-T00). $Deploy says what the run's deploy did: 'Create', a stack it created, which
# MUST make exactly one read, of linux/arm64's public parameter, with the arguments of Calls by command, before
# `cloudformation deploy`; 'Update', a stack it updated, and 'None', a run with no deploy, which MUST make none.
function Get-HpImageReadProblems($Calls, [ValidateSet('Create', 'Update', 'None')][string]$Deploy) {
  $problems = [System.Collections.Generic.List[string]]::new()
  foreach ($m in (Get-HpSharedReadProblems $Calls $Deploy)) { $problems.Add($m) }
  $all = @($Calls)
  $reads = @(); $deployAt = -1
  for ($i = 0; $i -lt $all.Count; $i++) {
    $c = $all[$i]
    if ($c['kind'] -ne 'aws') { continue }
    if ($c['a'][0] -ceq 'ssm' -and $c['a'][1] -ceq 'get-parameter') { $reads += , @($i, @($c['a'])) }
    if ($c['a'][0] -ceq 'cloudformation' -and $c['a'][1] -ceq 'deploy' -and $deployAt -lt 0) { $deployAt = $i }
  }
  if ($Deploy -ne 'Create') {
    if ($reads.Count -ne 0) { $problems.Add("There were $($reads.Count) ssm get-parameter calls, not none, for a run whose deploy created no stack") }
    return $problems.ToArray()
  }
  if ($reads.Count -ne 1) { $problems.Add("There were $($reads.Count) ssm get-parameter calls, not the creating deploy's one"); return $problems.ToArray() }
  $want = @('ssm', 'get-parameter', '--region', 'us-east-2', '--output', 'json', '--name', $script:HpArmImageParameter)
  $got = @($reads[0][1])
  if (($got -join "`n") -cne ($want -join "`n")) { $problems.Add("The ssm get-parameter call is not 'ssm get-parameter --region us-east-2 --output json --name <linux/arm64's public parameter>'") }
  if ($deployAt -lt 0) { $problems.Add('The run made no cloudformation deploy after its ssm get-parameter') }
  elseif ($reads[0][0] -gt $deployAt) { $problems.Add('The ssm get-parameter call came after cloudformation deploy, not before it') }
  $problems.ToArray()
}
# Problems found in the `ssm` calls among $Calls (a run's calls) for a run that waited $Waits times by Session
# Manager, for the host whose instance is $Id, and whose host answered the stand-in's defaults at once: none means
# exactly the three calls of Get-HpPatchWaitCalls, in that order, once for each wait, among the ssm calls other than
# `ssm get-parameter`, the deploy's image read, which Get-HpImageReadProblems checks for the $Deploy the run made
# (the architect's P13 of v1.0-T00). A set-up makes none, so its cases give -Waits 0.
function Get-HpPatchWaitProblems($Calls, [string]$Id, [Parameter(Mandatory)][ValidateSet('Create', 'Update', 'None')][string]$Deploy, [ValidateRange(0, 2)][int]$Waits = 1) {
  $problems = [System.Collections.Generic.List[string]]::new()
  foreach ($m in (Get-HpImageReadProblems $Calls $Deploy)) { $problems.Add($m) }
  $ssm = @($Calls | Where-Object { $_['kind'] -eq 'aws' -and $_['a'][0] -ceq 'ssm' -and $_['a'][1] -cne 'get-parameter' })
  $want = @(Get-HpPatchWaitCalls $Id)
  if ($ssm.Count -ne 3 * $Waits) { $problems.Add("There were $($ssm.Count) ssm calls other than get-parameter, not the patch wait's 3 for each of $Waits wait(s)"); return $problems.ToArray() }
  for ($i = 0; $i -lt 3 * $Waits; $i++) {
    $got = @($ssm[$i]['a'])
    $w = @($want[$i % 3])
    $ok = $got.Count -eq $w.Count
    for ($j = 0; $ok -and $j -lt $w.Count; $j++) {
      if ($w[$j].StartsWith('re:')) { if ($got[$j] -cnotmatch $w[$j].Substring(3)) { $ok = $false } } elseif ($got[$j] -cne $w[$j]) { $ok = $false }
    }
    if (-not $ok) { $problems.Add("The patch wait's ssm call $($i % 3 + 1) of wait $([Math]::Floor($i / 3) + 1) is not '$(($w -join ' ') -replace 're:\^commands=', 'commands=<question>')'") }
  }
  $problems.ToArray()
}
# A time in the log's or the registry's form, as a DateTime in UTC, or $null.
function ConvertFrom-HpTime([string]$Text) {
  $t = [DateTime]::MinValue
  if ([DateTime]::TryParseExact($Text, "yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AssumeUniversal -bor [Globalization.DateTimeStyles]::AdjustToUniversal, [ref]$t)) { return $t }
  $null
}
# True when a time in the form lies from $From minus a second to $To plus a second.
function Test-HpTimeBetween([string]$Text, [DateTime]$From, [DateTime]$To) {
  $t = ConvertFrom-HpTime $Text
  if ($null -eq $t) { return $false }
  $t -ge $From.AddSeconds(-1.5) -and $t -le $To.AddSeconds(1.5)
}
# The path of a host's or a lease's alias file in the home's ssh folder.
function Get-HpAliasFile($H, [string]$Alias) { Join-Path $H.SshDir "agentspace.d\$Alias" }
