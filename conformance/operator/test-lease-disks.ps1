#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of a provisioning run for a lease that asks for disks (E1.16-T02-S02, #0609; D217 K3 to K6,
# D219, D230 X2 and X4; docs/operator.md, "A lease's disks"; docs/state.md, "The provisioning run's refused note";
# docs/conformance.md, "E1.16-T02-S02's cases and plants" and "E1.17-T01-S02's cases and plants"), on a linux/arm64 and a windows/amd64 host. The
# program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1.
#
# What it does: it runs `provision -Host agentspace` in a throwaway home with the stand-ins of
# host-provision-common.ps1, whose `disks` key answers the EC2 calls of a host's disks from a file of volumes
# that each call changes, and whose `diskSteps` key answers the host's own step. It judges the exit code, the
# leases, the host's record, the note, the log, and the calls in order. A full run is made once per platform to
# record what a quick start needs, and the quick start's cases begin from that record.
#
# What it shows: a lease is `ready` only after its disk's calls and the host's step, in a full run, a quick start
# and on a held host; a new disk is made at 3,000 IOPS and 125 MiB/s, one that is there keeps its speed, and a
# change names its size alone, whatever speeds an older lease record holds; leases of one disk share one change at the
# largest GiB; a plain lease waits for no disk; each failure leaves its own note, log lines and exit 0; a fifth disk is refused with nothing made; a run
# cut off after the create, after the attach or during the host's step is finished by the next with no second
# volume; a disk that is there and right costs no change; a full run whose disk failed records what a quick
# start needs and no success; and no run detaches or deletes a volume, or calls AWS under the lease state lock
# or hosts.lock.
#
# Cases (the IDs are this file's own, in each result's name; `lin` and `win` name the platform):
#   FR  A full run with one new disk (lin, win).
#   QS  A quick start with one new disk (lin, win).
#   RD  A slower disk that is there and large enough, asked for by a lease recorded with speeds: the calls a run makes
#       for it (lin, win).
#   HH  A host that another ready lease holds (lin, win).
#   SH  Two leases of one new disk (lin, win), and of one disk that is there (lin).
#   PL  A plain lease beside a disk whose host step fails (lin, win).
#   AW  AWS refuses the change: still changing (AW1), no more changes (AW2), a change it has not finished (AW3);
#       the host refuses the check (AW4); two faults in one note (AW5) (lin).
#   FD  A fifth disk, by name (FD1), by file order (FD2) and beside a lettered disk (FD3) (lin).
#   CUT Cut off after create (CUT1), after attach (CUT2) and during the host's step (CUT3) (lin, win).
#   REC The record of a full run whose disk failed (REC1, lin), and one whose resync failed too (REC2, win: a
#       linux/arm64 host is set up over two connections and has no resync, #0647).
#   NP  A lease that cannot be placed beside a disk that fails: the note says `place` (lin).
#   LO  A lease that leaves the host's disk out, and a `down` after it (lin).
#
# Each case's tag is in the form scripts\plant-verdict.ps1 reads: `(plant <id>)` for one it MUST fail under
# (conformance/operator/plants), or `(no plant: <why>)`.
#
# SAFETY. See test-unmet-host-provision.ps1: the harness's isolation, the AWS gate, made-up IDs, stand-ins for
# `aws`, `ssh`, `scp`, `curl` and `go`. The cut-off cases start the operator themselves and hold its process
# handle; they end it, with the stand-ins it started, by that handle alone. A failure reason never quotes the
# program's output but for the fixed sentences the specs give.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-lease-disks.ps1
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#a-leases-disks'

# ---- The made-up data ----------------------------------------------------------------------------------------------

$hostId = $script:HpHostId
$oldTime = '2026-01-01T00:00:00Z'
$zone = 'us-east-2a'
$lin = @{ Tag = 'lin'; Platform = 'linux/arm64'; Extra = @(); HostName = 'agentspace'; Stack = 'agentspace-host-agentspace'; Type = 'c9g.xlarge'
  Disk = 'agentspace-git-repo'; NameFlag = '--name'; User = 'ubuntu'; Profile = 'agent-linux'; Size = 'm'; Check = $true; Memory = 16; Larger = 'm9g.xlarge'
  FullHead = $script:HpRunHead }
$win = @{ Tag = 'win'; Platform = 'windows/amd64'; Extra = @('-Platform', 'windows/amd64'); HostName = 'agentspace.windows-amd64'; Stack = 'agentspace-windows-amd64-host-agentspace'; Type = 'm8a.4xlarge'
  Disk = 'D'; NameFlag = '-Letter'; User = 'agent'; Profile = 'agent-windows'; Size = 'xl'; Check = $false; Memory = 128; Larger = 'r8a.4xlarge'
  FullHead = 'run begun,deploy done,start done,sync done,bootstrap done,resync done,record done' }

$id1 = '11111111-aaaa-4111-8111-111111111111'
$id2 = '22222222-bbbb-4222-8222-222222222222'
$id3 = '33333333-cccc-4333-8333-333333333333'
$id4 = '44444444-dddd-4444-8444-444444444444'
$idHolds = '99999999-eeee-4999-8999-999999999999'
function Get-LdVolumeId([int]$N) { 'vol' + '-' + ('0d' + ('{0:x14}' -f $N)) }

# A disk as a lease record holds it; iops and mbps only when given, as a record of before v1.17 may hold them.
function New-LdDisk([string]$Name, [int]$Gib, [int]$Iops = 0, [int]$Mbps = 0) {
  $d = [ordered]@{ name = $Name; gib = $Gib }
  if ($Iops) { $d['iops'] = $Iops }
  if ($Mbps) { $d['mbps'] = $Mbps }
  $d
}
# A lease record as `create` writes it: `pending`, or `ready` and held, with its disks after `size`.
function New-LdLease($Pf, [string]$Id, [object[]]$Disks = @(), [string]$State = 'pending') {
  $r = [ordered]@{ id = $Id; project = 'agentspace'; state = $State; platform = $Pf.Platform; profile = $Pf.Profile; size = $Pf.Size }
  if ($Disks.Count) { $r['disks'] = @($Disks) }
  $r['ttl_seconds'] = 3600
  $r['created_at'] = '2026-12-27T00:00:00Z'
  if ($State -ceq 'ready') {
    $r['expires_at'] = [DateTime]::UtcNow.AddMinutes(30).ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture)
    $r['ssh'] = [ordered]@{ host_alias = "agentspace-agentspace-$($Id.Substring(0, 8))"; user = $Pf.User }
  }
  $r['driver'] = 'ec2'
  $r
}
# A volume of the host: a name on Linux and a letter on Windows, attached to the host's instance unless -Detached.
function New-LdVolume($Pf, [int]$N, [string]$Name, [int]$Gib, [int]$Iops = 16000, [int]$Mbps = 1000, [switch]$Detached) {
  $letter = $Name -cmatch '^[D-G]$'
  @{ id = (Get-LdVolumeId $N); project = 'agentspace'; platform = $Pf.Platform; name = $(if ($letter) { '' } else { $Name }); letter = $(if ($letter) { $Name } else { '' })
    size = $Gib; iops = $Iops; mbps = $Mbps; instance = $(if ($Detached) { '' } else { $hostId }) }
}
# The volumes the stand-in holds, with the instance, its zone and its device names; $Changes is a volume's last
# change by its ID, as describe-volumes-modifications gives it.
function Set-LdVolumes($H, $S, [object[]]$Volumes = @(), [hashtable]$Changes = @{}) {
  $devices = @('/dev/sda1') + @($Volumes | Where-Object { $_['instance'] } | ForEach-Object -Begin { $d = 0 } -Process { "/dev/sd$([char]([int][char]'f' + $d))"; $d++ })
  Write-HpFile -H $H -Path (Join-Path $S.Dir 'ec2-disks.json') -Text (ConvertTo-Json -Compress -Depth 8 -InputObject @{ zone = $zone; devices = $devices; volumes = @($Volumes); changes = $Changes; next = 0 })
}
function Get-LdVolumes($S) {
  $f = Join-Path $S.Dir 'ec2-disks.json'
  @((ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($f)) -AsHashtable).volumes)
}

# ---- The home and the runs -----------------------------------------------------------------------------------------

# The host's record, ready and of its type, with no fingerprint, so that its first run is a full one.
function Initialize-LdHome($H, $Pf) {
  $record = '{"project":"agentspace",' + $(if ($Pf.Platform -cne 'linux/arm64') { '"platform":"' + $Pf.Platform + '",' }) + '"stack":"' + $Pf.Stack + '","state":"ready","instance_id":"' + $hostId + '","instance_type":"' + $Pf.Type + '","last_attempt_at":"' + $oldTime + '"}'
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($record))
  New-HpClaudeMd $H
}
function Set-LdScenario($H, $S, $Pf, [hashtable]$Disks = @{}, [hashtable]$Steps = @{}, [object[]]$Rules = @()) {
  $describe = New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Reservations = @(@{ Instances = @(@{ State = @{ Name = 'running' }; LaunchTime = '2020-01-01T00:00:00+00:00'; Placement = @{ AvailabilityZone = $zone } }) }) })
  $aws = @{
    'cloudformation describe-stacks' = @((New-HpStack $Pf.Stack 'UPDATE_COMPLETE' $hostId $Pf.Type))
    'cloudformation deploy'          = @((New-HpStep "deploy-out`n"))
    'ec2 describe-instances'         = @($describe)
  }
  Set-HpScenario -H $H -S $S -LockProject $Pf.HostName -Scenario @{
    aws = $aws; rules = @($Rules) + @((Get-HpBootstrapRule)); disks = $Disks; diskSteps = $Steps
    leasesSnap = (Get-HpLeasesFile $H)
    locks = @{ leases = (Join-Path $H.StateDir 'leases.lock'); hosts = (Join-Path $H.UserProfile '.agentspace\hosts.lock') }
  }
}
function Get-LdArguments($Pf) { @('provision', '-Host', 'agentspace') + $Pf.Extra }
function Invoke-LdRun($H, $S, $Pf) { Invoke-HpOperator -H $H -S $S -Arguments (Get-LdArguments $Pf) -Timeout 300 }
function Get-LdLog($H, $Pf) { Read-HpLog $H $Pf.HostName }
function Get-LdRecord($H, $Pf) {
  foreach ($r in @(Read-HpHosts $H)) {
    $pl = if ($r.ContainsKey('platform')) { $r['platform'] } else { 'linux/arm64' }
    if ($r['project'] -ceq 'agentspace' -and $pl -ceq $Pf.Platform) { return $r }
  }
  $null
}
function Get-LdLease($H, [string]$Id) { @(Read-HpLeases $H | Where-Object { $_['id'] -ceq $Id })[0] }
function Get-LdNotePath($H, $Pf) { Join-Path (Get-HpHostFolder $H $Pf.HostName) 'run-refused' }
# The log's lines as `<step> <outcome>`, with a disk line's `disk=`, a place line's `placed=` and a set-up part's
# `name=` kept.
function Get-LdShape($H, $Pf) {
  (@((Get-LdLog $H $Pf).Lines | ForEach-Object {
        if (-not $_.Ok) { '?' + (ConvertTo-HpMasked $_.Raw) }
        else { "$($_.Step) $($_.Outcome)" + $(if ($_.Step -ceq 'disk' -and $_.Rest -cmatch '^ disk=([A-Za-z0-9-]+)') { " $($Matches[1])" } elseif ($_.Step -ceq 'place' -and $_.Rest -cmatch '^ placed=\d+$') { $_.Rest } elseif ($_.Step -ceq 'setup' -and $_.Outcome -ceq 'part' -and $_.Rest -cmatch '^ (name=[a-z]+) ') { " $($Matches[1])" } else { '' }) }
      })) -join ','
}

# The disk work of a run's calls, one string each, in order: the volume calls by operation with their figures,
# and the host's steps as `disk:<step> <name>`.
function Get-LdWork($Calls) {
  @($Calls | ForEach-Object {
      if ($_['kind'] -ceq 'ssh' -and $_['disk']) { "disk:$($_['disk'])" }
      elseif ($_['kind'] -ceq 'aws' -and $_['a'][0] -ceq 'ec2') {
        $a = @($_['a'])
        $opt = { param($n) $i = [Array]::IndexOf($a, $n); if ($i -ge 0) { $a[$i + 1] } else { '-' } }
        switch -CaseSensitive ($a[1]) {
          'describe-volumes' { 'describe-volumes' }
          'describe-volumes-modifications' { 'describe-volumes-modifications' }
          'create-volume' { "create-volume $(& $opt '--size') $(& $opt '--iops') $(& $opt '--throughput')" }
          'attach-volume' { 'attach-volume' }
          'modify-volume' { "modify-volume $(& $opt '--size') $(& $opt '--iops') $(& $opt '--throughput')" }
          'detach-volume' { 'detach-volume' }
          'delete-volume' { 'delete-volume' }
        }
      }
    })
}
# The disk work that changes or sets up: every read of AWS left out.
function Get-LdChanges($Calls) { @(Get-LdWork $Calls | Where-Object { $_ -cnotlike 'describe-*' }) }
function Add-LdListProblem($P, [string]$What, [string[]]$Got, [string[]]$Want) {
  if (($Got -join '|') -cne ($Want -join '|')) { $P.Add("$What are [$(ConvertTo-ConformanceMasked ($Got -join ', '))], not [$($Want -join ', ')]") }
}
# What holds for every run: nothing detached or deleted (D217 K4), no AWS call under the lease state lock or
# hosts.lock, and every call made under the run's provision.lock.
function Add-LdSafeProblems($P, $Calls) {
  $gone = @(Get-LdWork $Calls | Where-Object { $_ -cin 'detach-volume', 'delete-volume' })
  if ($gone.Count) { $P.Add("The run detached or deleted a volume ($($gone.Count) calls)") }
  $held = @($Calls | Where-Object { $_['kind'] -ceq 'aws' -and ($_['locks']['leases'] -eq $true -or $_['locks']['hosts'] -eq $true) })
  if ($held.Count) { $P.Add("$($held.Count) AWS calls were made while the lease state lock or hosts.lock was held, the first of them call $($held[0]['n'])") }
  $free = @($Calls | Where-Object { $_['lockHeld'] -eq $false })
  if ($free.Count) { $P.Add("provision.lock was not held at call $($free[0]['n'])") }
}
function Add-LdStateProblem($P, $H, [string]$Id, [string]$What, [string]$State) {
  $l = Get-LdLease $H $Id
  if ($null -eq $l) { $P.Add("$What's record is gone") }
  elseif ($l['state'] -cne $State) { $P.Add("$What is $($l['state']), not $State") }
}
# The lease as the lease state file held it at call $N.
function Get-LdSnapState($S, [int]$N, [string]$Id) {
  $f = Join-Path $S.Dir "snap\$N.leases.json"
  if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { return 'no snapshot' }
  $l = @((ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($f)) -AsHashtable).leases | Where-Object { $_['id'] -ceq $Id })[0]
  if ($l) { [string]$l['state'] } else { 'no record' }
}
# The note: one line, its time and its sentence, or none at all with an empty sentence.
function Add-LdNoteProblem($P, $H, $Pf, [string[]]$Sentences) {
  $f = Get-LdNotePath $H $Pf
  $text = if (Test-Path -LiteralPath $f -PathType Leaf) { [IO.File]::ReadAllText($f) } else { '' }
  if (-not $Sentences -or -not $Sentences[0]) {
    if ($text) { $P.Add("A note was left: $(ConvertTo-ConformanceMasked $text.Trim())") }
    return
  }
  $m = [regex]::Match($text, '\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ (?<s>[^\n]*)\n\z')
  if (-not $m.Success) { $P.Add('There is no note of one line with its time') }
  elseif ($Sentences -cnotcontains $m.Groups['s'].Value) { $P.Add("The note says '$(ConvertTo-ConformanceMasked $m.Groups['s'].Value)', not '$($Sentences[0])'") }
}
function Get-LdNotReady([string[]]$Disk) {
  if ($Disk.Count -eq 1) { "Its disk $($Disk[0]) is not ready on the host." } else { "Its disks $($Disk -join ' and ') are not ready on the host." }
}
# The log's `place failed lease=<id> reason=<message>` lines are exactly these, each once and after every disk
# line. A lease of two disks MAY have either order of their names, which no spec gives.
function Add-LdWaitedProblems($P, $H, $Pf, [hashtable]$Waited) {
  $lines = @((Get-LdLog $H $Pf).Lines)
  $failed = @($lines | Where-Object { $_.Step -ceq 'place' -and $_.Outcome -ceq 'failed' })
  if ($failed.Count -ne $Waited.Count) { $P.Add("There are $($failed.Count) place failed lines, not $($Waited.Count)") }
  foreach ($id in $Waited.Keys) {
    $want = @($Waited[$id] | ForEach-Object { " lease=$id reason=$_" })
    if (@($failed | Where-Object { $want -ccontains $_.Rest }).Count -ne 1) { $P.Add("There is no one line place failed lease=<$($id.Substring(0, 8))> reason=$(@($Waited[$id])[0])") }
  }
  $last = -1; $first = $lines.Count
  for ($i = 0; $i -lt $lines.Count; $i++) {
    if ($lines[$i].Step -ceq 'disk') { $last = $i }
    if ($lines[$i].Step -ceq 'place' -and $lines[$i].Outcome -ceq 'failed' -and $i -lt $first) { $first = $i }
  }
  if ($failed.Count -and $first -lt $last) { $P.Add('A place failed line of a disk comes before the last disk line') }
}
# A `disk failed disk=<name> reason=<message>` line for each name, its reason not empty.
function Add-LdFailedDiskProblem($P, $H, $Pf, [string]$Name) {
  $l = @((Get-LdLog $H $Pf).Lines | Where-Object { $_.Step -ceq 'disk' -and $_.Outcome -ceq 'failed' -and $_.Rest -cmatch "^ disk=$Name reason=\S" })
  if ($l.Count -ne 1) { $P.Add("There are $($l.Count) lines disk failed disk=$Name with a reason, not 1") }
}

# One case: its body returns a table of names to problems, or fills one list, and an error is its FAIL.
function Invoke-LdCase([string]$CaseName, [scriptblock]$Body) {
  $p = New-HpProblems
  try { & $Body $p; Write-HpProblems "${sec}: $CaseName" $p }
  catch {
    $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
    Write-ConformanceResult -Name "${sec}: $CaseName" -Status FAIL -Reason "The check hit an error: $why at line $($_.InvocationInfo.ScriptLineNumber)"
  }
}

# ---- A run that is cut off -----------------------------------------------------------------------------------------

# Starts the operator under the harness's environment and holds its handle, waits until the stand-in is at the
# hook $Hook, then ends it and the stand-ins it started, by that handle. Returns whether the hook was reached.
function Stop-LdAtHook($H, $S, $Pf, [string]$Hook) {
  $environment = Get-ConformanceChildEnvironment -ConformanceHome $H -Override (Get-HpEnvironment -S $S)
  $psi = [Diagnostics.ProcessStartInfo]::new()
  $psi.FileName = Get-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD'
  foreach ($a in (Get-LdArguments $Pf)) { $psi.ArgumentList.Add($a) }
  $psi.UseShellExecute = $false
  $psi.RedirectStandardInput = $true
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  foreach ($k in $environment.Keys) { if ($null -eq $environment[$k]) { [void]$psi.Environment.Remove($k) } else { $psi.Environment[$k] = [string]$environment[$k] } }
  $process = [Diagnostics.Process]::Start($psi)
  try {
    $process.StandardInput.Close()
    $out = [IO.MemoryStream]::new(); $err = [IO.MemoryStream]::new()
    $t1 = $process.StandardOutput.BaseStream.CopyToAsync($out)
    $t2 = $process.StandardError.BaseStream.CopyToAsync($err)
    $flag = Join-Path $S.Dir "hook-$Hook.reached"
    $until = [DateTime]::UtcNow.AddSeconds(150)
    while (-not (Test-Path -LiteralPath $flag) -and -not $process.HasExited -and [DateTime]::UtcNow -lt $until) { Start-Sleep -Milliseconds 100 }
    $reached = (Test-Path -LiteralPath $flag) -and -not $process.HasExited
  } finally {
    # By the handle this function holds: the run it started, and that run's own stand-ins.
    if (-not $process.HasExited) { $process.Kill($true) }
    [void]$process.WaitForExit(10000)
    $process.Dispose()
  }
  $reached
}

# ---- The cases of one platform -------------------------------------------------------------------------------------

# The full run that records what a quick start needs, and the registry it left.
function Invoke-LdFirstRun($H, $S, $Pf) {
  Initialize-LdHome $H $Pf
  Set-LdVolumes $H $S
  Set-LdScenario $H $S $Pf
  $r = Invoke-LdRun $H $S $Pf
  $text = [IO.File]::ReadAllText((Get-HpHostsFile $H))
  if ($r.ExitCode -ne 0 -or $text -cnotmatch '"full_run_at":"[^"]*","fingerprint":\{') { throw "the first run, a full one, exited $($r.ExitCode) and left no fingerprint; its log is $(Get-LdShape $H $Pf)" }
  $text
}
# Puts the home back as the first run left it, with these leases and volumes, and no log or note.
function Reset-LdHome($H, $S, $Pf, [string]$Registry, [object[]]$Leases, [object[]]$Volumes = @(), [hashtable]$Changes = @{}) {
  Set-HpHosts $H $Registry
  Set-HpLeases $H $Leases
  Set-LdVolumes $H $S $Volumes $Changes
  Remove-HpPath -H $H -Path (Get-LdNotePath $H $Pf)
  Remove-HpPath -H $H -Path (Get-HpLogFile $H $Pf.HostName)
}

$quickHead = 'run begun,quick begun,start done,record done'
function Get-LdDiskShape([string]$Head, [int]$First, [string[]]$Lines, [int]$Then, [string]$Failed = '') {
  "$Head,place done placed=$First," + ($Lines -join ',') + ",place done placed=$Then" + $Failed + ',run done'
}
function Get-LdNewWork($Pf, [string]$Name, [int]$Gib = 64) {
  @($(if ($Pf.Check) { "disk:check $Name" })) + @("create-volume $Gib 3000 125", 'attach-volume', "disk:set-up $Name")
}

# A run that makes one new disk, full or quick: its calls, its log, and the lease ready only once the host's step
# had run.
function Add-LdNewDiskProblems($P, $H, $S, $Pf, $Run, [string]$Head) {
  $calls = @(Get-HpCalls $S)
  Add-HpRunProblems $P $Run 0
  Add-LdListProblem $P 'The disk changes' @(Get-LdChanges $calls) @(Get-LdNewWork $Pf $Pf.Disk)
  Add-LdSafeProblems $P $calls
  $create = @($calls | Where-Object { $_['kind'] -ceq 'aws' -and $_['a'][1] -ceq 'create-volume' })[0]
  if ($create) {
    $spec = @($create['a'])[[Array]::IndexOf(@($create['a']), '--tag-specifications') + 1]
    $tag = if ($Pf.Disk -cmatch '^[D-G]$') { "{Key=agentspace-letter,Value=$($Pf.Disk)}" } else { "{Key=agentspace-name,Value=$($Pf.Disk)}" }
    if (-not $spec -or -not $spec.Contains($tag)) { $P.Add('The volume was not made with its name tag') }
    if (@($create['a']) -cnotcontains '--encrypted') { $P.Add('The volume was not made encrypted') }
  }
  $setUp = @($calls | Where-Object { $_['disk'] -ceq "set-up $($Pf.Disk)" })[0]
  if ($setUp) {
    $state = Get-LdSnapState $S $setUp['n'] $id1
    if ($state -cne 'pending') { $P.Add("The lease was $state while the host's step ran") }
  }
  Add-LdStateProblem $P $H $id1 'The lease' 'ready'
  $want = Get-LdDiskShape $Head 0 @("disk begun $($Pf.Disk)", "disk done $($Pf.Disk)") 1
  $got = Get-LdShape $H $Pf
  if ($got -cne $want) { $P.Add("The log is $got, not $want") }
  $record = Get-LdRecord $H $Pf
  if ($null -eq $record -or $record['state'] -cne 'ready' -or -not $record.ContainsKey('last_success_at')) { $P.Add('The host is not ready with last_success_at') }
  Add-LdNoteProblem $P $H $Pf ''
}

foreach ($pf in $lin, $win) {
  $t = $pf.Tag
  $disk = $pf.Disk

  Invoke-HpInHome -Name "${sec}: FR $t" -Body {
    param($h, $s)
    Invoke-LdCase "FR $t a full run places a lease that asks for a new disk only after its calls and the host's step (plant dk17-create-old-speed)" {
      param($p)
      Initialize-LdHome $h $pf
      Set-HpLeases $h @((New-LdLease $pf $id1 @((New-LdDisk $disk 64))))
      Set-LdVolumes $h $s
      Set-LdScenario $h $s $pf
      $r = Invoke-LdRun $h $s $pf
      Add-LdNewDiskProblems $p $h $s $pf $r $pf.FullHead
    }
  }

  Invoke-HpInHome -Name "${sec}: MD $t" -Body {
    param($h, $s)
    Invoke-LdCase "MD $t a lease that asks for memory and a disk, on a host with less memory that no lease holds: the run gives the host the type with the memory, then makes the disk, and places the lease (plant dk17-create-old-speed)" {
      param($p)
      Initialize-LdHome $h $pf
      $lease = New-LdLease $pf $id1 @((New-LdDisk $disk 64))
      $lease.Insert(6, 'memory_gib', $pf.Memory)
      Set-HpLeases $h @($lease)
      Set-LdVolumes $h $s
      # The stack as it reads once the run has given it the larger type.
      $larger = $pf.Clone(); $larger.Type = $pf.Larger
      Set-LdScenario $h $s $larger
      $r = Invoke-LdRun $h $s $pf
      Add-LdNewDiskProblems $p $h $s $pf $r $pf.FullHead
      $deploy = @(Get-HpCalls $s | Where-Object { (Get-HpCallName $_) -ceq 'aws cloudformation deploy' })
      if ($deploy.Count -ne 1 -or @($deploy[0]['a']) -cnotcontains "InstanceType=$($pf.Larger)") { $p.Add("The run's one deploy did not ask for $($pf.Larger)") }
      if ((Get-LdRecord $h $pf)['instance_type'] -cne $pf.Larger) { $p.Add("The host is not recorded as $($pf.Larger)") }
    }
  }

  Invoke-HpInHome -Name "${sec}: the quick starts of $t" -Body {
    param($h, $s)
    $registry = Invoke-LdFirstRun $h $s $pf

    Invoke-LdCase "QS $t a quick start places a lease that asks for a new disk only after its calls and the host's step, with no read of the boot disk (plant dk17-create-old-speed)" {
      param($p)
      Reset-LdHome $h $s $pf $registry @((New-LdLease $pf $id1 @((New-LdDisk $disk 64))))
      Set-LdScenario $h $s $pf
      $r = Invoke-LdRun $h $s $pf
      Add-LdNewDiskProblems $p $h $s $pf $r $quickHead
      if (@(Get-HpCalls $s | Where-Object { $_['kind'] -ceq 'aws' -and @($_['a']) -ccontains 'Name=attachment.device,Values=/dev/sda1' }).Count) { $p.Add('A quick start read the boot disk') }
    }

    Invoke-LdCase "RD $t a slower disk that is there and large enough, asked for by a lease recorded with speeds, keeps its speed: no change is asked of AWS, and it costs one read of the instance and two of the disks (no plant: the engine is given no speed to send)" {
      param($p)
      Reset-LdHome $h $s $pf $registry @((New-LdLease $pf $id1))
      Set-LdScenario $h $s $pf
      $r = Invoke-LdRun $h $s $pf
      Add-HpRunProblems $p $r 0
      $plain = @(Get-HpCalls $s | Where-Object { $_['kind'] -ceq 'aws' } | ForEach-Object { (@($_['a'])[0..1]) -join ' ' })
      $plainLog = Get-LdShape $h $pf
      if ($plainLog -cne "$quickHead,place done placed=1,run done") { $p.Add("The log of a lease with no disk is $plainLog") }
      if (@(Get-LdWork (Get-HpCalls $s)).Count) { $p.Add('A lease with no disk made a disk call') }
      Reset-LdHome $h $s $pf $registry @((New-LdLease $pf $id1 @((New-LdDisk $disk 64 16000 1000)))) @((New-LdVolume $pf 1 $disk 128 3000 125))
      Set-LdScenario $h $s $pf
      $r = Invoke-LdRun $h $s $pf
      Add-HpRunProblems $p $r 0
      $calls = @(Get-HpCalls $s)
      $with = @($calls | Where-Object { $_['kind'] -ceq 'aws' } | ForEach-Object { (@($_['a'])[0..1]) -join ' ' })
      # What the disk adds to the plain run's AWS calls, as a count of each operation.
      $extra = [System.Collections.Generic.List[string]]::new([string[]]$with)
      foreach ($c in $plain) { if (-not $extra.Remove($c)) { $p.Add("The run with the disk made fewer '$c' calls than the run without") } }
      Add-LdListProblem $p 'The AWS calls the disk adds' @($extra | Sort-Object) @('ec2 describe-instances', 'ec2 describe-volumes', 'ec2 describe-volumes')
      Add-LdListProblem $p 'The disk changes' @(Get-LdChanges $calls) (@($(if ($pf.Check) { "disk:check $disk" })) + @("disk:set-up $disk"))
      Add-LdSafeProblems $p $calls
      Add-LdStateProblem $p $h $id1 'The lease' 'ready'
      $v = @(Get-LdVolumes $s)
      if ($v.Count -ne 1 -or $v[0]['size'] -ne 128 -or $v[0]['iops'] -ne 3000 -or $v[0]['mbps'] -ne 125) { $p.Add('The volume was changed') }
    }

    Invoke-LdCase "HH $t a host that another ready lease holds gets the disk, and the lease that holds it is left as it was (plant dk17-create-old-speed)" {
      param($p)
      Reset-LdHome $h $s $pf $registry @((New-LdLease $pf $idHolds @() 'ready'), (New-LdLease $pf $id1 @((New-LdDisk $disk 64))))
      $held = ConvertTo-Json -Compress -Depth 8 -InputObject (Get-LdLease $h $idHolds)
      Set-LdScenario $h $s $pf
      $r = Invoke-LdRun $h $s $pf
      Add-LdNewDiskProblems $p $h $s $pf $r $quickHead
      if ((ConvertTo-Json -Compress -Depth 8 -InputObject (Get-LdLease $h $idHolds)) -cne $held) { $p.Add('The lease that holds the host was changed') }
    }

    Invoke-LdCase "SH1 $t two leases that name one new disk, recorded with speeds, share one volume made at the larger GiB at 3,000 IOPS and 125 MiB/s, and both are placed (plants ld4-one-change-each-lease, dk17-create-old-speed)" {
      param($p)
      Reset-LdHome $h $s $pf $registry @((New-LdLease $pf $id1 @((New-LdDisk $disk 64 4000))), (New-LdLease $pf $id2 @((New-LdDisk $disk 128 8000 500))))
      Set-LdScenario $h $s $pf
      $r = Invoke-LdRun $h $s $pf
      Add-HpRunProblems $p $r 0
      $calls = @(Get-HpCalls $s)
      Add-LdListProblem $p 'The disk changes' @(Get-LdChanges $calls) @(Get-LdNewWork $pf $disk 128)
      Add-LdSafeProblems $p $calls
      Add-LdStateProblem $p $h $id1 'The first lease' 'ready'
      Add-LdStateProblem $p $h $id2 'The second lease' 'ready'
      $want = Get-LdDiskShape $quickHead 0 @("disk begun $disk", "disk done $disk") 2
      if ((Get-LdShape $h $pf) -cne $want) { $p.Add("The log is $(Get-LdShape $h $pf), not $want") }
    }

    Invoke-LdCase "PL $t a plain lease beside a disk whose host step fails is placed before the disk is touched, and the other stays pending with the note disk (plants ld1-placed-on-failed-step, ld2-disk-holds-back-plain, dk17-create-old-speed)" {
      param($p)
      Reset-LdHome $h $s $pf $registry @((New-LdLease $pf $id1 @((New-LdDisk $disk 64))), (New-LdLease $pf $id2))
      Set-LdScenario $h $s $pf -Steps @{ "set-up $disk" = @(@{ code = 1; err = "planted`n" }) }
      $r = Invoke-LdRun $h $s $pf
      Add-HpRunProblems $p $r 0
      $calls = @(Get-HpCalls $s)
      $first = @($calls | Where-Object { $_['disk'] -or ($_['kind'] -ceq 'aws' -and @($_['a'])[1] -ceq 'create-volume') })[0]
      if ($first -and (Get-LdSnapState $s $first['n'] $id2) -cne 'ready') { $p.Add('The plain lease was not placed before the first disk step') }
      Add-LdStateProblem $p $h $id1 'The lease that asks for the disk' 'pending'
      Add-LdStateProblem $p $h $id2 'The plain lease' 'ready'
      Add-LdSafeProblems $p $calls
      Add-LdListProblem $p 'The disk changes' @(Get-LdChanges $calls) @(Get-LdNewWork $pf $disk)
      $want = Get-LdDiskShape $quickHead 1 @("disk begun $disk", "disk failed $disk") 0 ',place failed'
      if ((Get-LdShape $h $pf) -cne $want) { $p.Add("The log is $(Get-LdShape $h $pf), not $want") }
      Add-LdFailedDiskProblem $p $h $pf $disk
      Add-LdWaitedProblems $p $h $pf @{ $id1 = (Get-LdNotReady @($disk)) }
      Add-LdNoteProblem $p $h $pf "This host's disks failed: $disk disk."
      $record = Get-LdRecord $h $pf
      if ($null -eq $record -or $record['state'] -cne 'ready' -or $record.ContainsKey('last_success_at')) { $p.Add('The host is not ready, or a run with a failed disk wrote last_success_at') }
      if (@(Get-LdVolumes $s).Count -ne 1) { $p.Add('The volume was not left as it was') }
    }

    foreach ($cut in @(
        @{ Id = 'CUT1'; Say = 'after create-volume'; Disks = @{ hook = 'create-volume' }; Steps = @{}; Hook = 'after-create-volume' },
        @{ Id = 'CUT2'; Say = 'after attach-volume'; Disks = @{ hook = 'attach-volume' }; Steps = @{}; Hook = 'after-attach-volume' },
        @{ Id = 'CUT3'; Say = 'during the host''s step, before the lease is placed'; Disks = @{}; Steps = @{ "set-up $disk" = @(@{ code = 0; hook = 'after-set-up' }) }; Hook = 'after-set-up' })) {
      Invoke-LdCase "$($cut.Id) $t a run cut off $($cut.Say) is finished by the next, which makes no second volume and places the lease (no plant: the steps are the engine's own, which #0607's tests cover)" {
        param($p)
        Reset-LdHome $h $s $pf $registry @((New-LdLease $pf $id1 @((New-LdDisk $disk 64))))
        Set-LdScenario $h $s $pf -Disks $cut.Disks -Steps $cut.Steps
        if (-not (Stop-LdAtHook $h $s $pf $cut.Hook)) { $p.Add("The first run did not get to the point where it was to be cut off; its log is $(Get-LdShape $h $pf)"); return }
        Add-LdStateProblem $p $h $id1 'The lease, after the run was cut off,' 'pending'
        if (@(Get-LdVolumes $s).Count -ne 1) { $p.Add('The first run did not leave one volume') }
        Set-LdScenario $h $s $pf
        $r = Invoke-LdRun $h $s $pf
        Add-HpRunProblems $p $r 0
        $calls = @(Get-HpCalls $s)
        $want = @($(if ($pf.Check) { "disk:check $disk" })) + $(if ($cut.Id -ceq 'CUT1') { @('attach-volume') } else { @() }) + @("disk:set-up $disk")
        Add-LdListProblem $p 'The next run''s disk changes' @(Get-LdChanges $calls) $want
        Add-LdSafeProblems $p $calls
        if (@(Get-LdVolumes $s).Count -ne 1) { $p.Add('There is not one volume after the next run') }
        Add-LdStateProblem $p $h $id1 'The lease' 'ready'
      }
    }

    if ($pf.Tag -cne 'lin') { return }

    foreach ($aw in @(
        @{ Id = 'AW1'; Code = 'IncorrectModificationState'; Word = 'disk-changing'; Say = 'AWS refuses the change as still changing'; Tag = '(plant dk18-modify-sends-speed)' },
        @{ Id = 'AW2'; Code = 'VolumeModificationRateExceeded'; Word = 'disk-limit'; Say = 'AWS refuses the change as past the four in 24 hours'; Tag = '(plant dk18-modify-sends-speed)' })) {
      Invoke-LdCase "$($aw.Id) lin $($aw.Say): the lease stays pending with the note $($aw.Word), no host step, exit 0 $($aw.Tag)" {
        param($p)
        Reset-LdHome $h $s $pf $registry @((New-LdLease $pf $id1 @((New-LdDisk $disk 256)))) @((New-LdVolume $pf 1 $disk 128))
        Set-LdScenario $h $s $pf -Disks @{ fail = @{ modify = @{ $disk = $aw.Code } } }
        $r = Invoke-LdRun $h $s $pf
        Add-HpRunProblems $p $r 0
        $calls = @(Get-HpCalls $s)
        Add-LdListProblem $p 'The disk changes' @(Get-LdChanges $calls) @("disk:check $disk", 'modify-volume 256 - -')
        Add-LdSafeProblems $p $calls
        Add-LdStateProblem $p $h $id1 'The lease' 'pending'
        Add-LdFailedDiskProblem $p $h $pf $disk
        Add-LdWaitedProblems $p $h $pf @{ $id1 = (Get-LdNotReady @($disk)) }
        Add-LdNoteProblem $p $h $pf "This host's disks failed: $disk $($aw.Word)."
      }
    }

    Invoke-LdCase 'AW3 lin a change AWS has not finished refuses the larger lease with no change, and the lease it already serves is tried by itself and placed (plant ld2-disk-holds-back-plain)' {
      param($p)
      $v = New-LdVolume $pf 1 $disk 64
      Reset-LdHome $h $s $pf $registry @((New-LdLease $pf $id1 @((New-LdDisk $disk 512))), (New-LdLease $pf $id2 @((New-LdDisk $disk 256)))) @($v) `
        @{ $v['id'] = @(@{ VolumeId = $v['id']; ModificationState = 'modifying'; TargetSize = 256; TargetIops = 3000; TargetThroughput = 125 }) }
      Set-LdScenario $h $s $pf
      $r = Invoke-LdRun $h $s $pf
      Add-HpRunProblems $p $r 0
      $calls = @(Get-HpCalls $s)
      Add-LdListProblem $p 'The disk changes' @(Get-LdChanges $calls | Where-Object { $_ -cnotlike 'disk:check *' }) @("disk:set-up $disk")
      Add-LdSafeProblems $p $calls
      Add-LdStateProblem $p $h $id1 'The larger lease' 'pending'
      Add-LdStateProblem $p $h $id2 'The lease the disk serves' 'ready'
      Add-LdNoteProblem $p $h $pf "This host's disks failed: $disk disk-changing."
      Add-LdWaitedProblems $p $h $pf @{ $id1 = (Get-LdNotReady @($disk)) }
    }

    Invoke-LdCase 'AW4 lin a host that refuses the check leaves the lease pending with the note disk and nothing made (no plant: none made for the check)' {
      param($p)
      Reset-LdHome $h $s $pf $registry @((New-LdLease $pf $id1 @((New-LdDisk $disk 64))))
      Set-LdScenario $h $s $pf -Steps @{ "check $disk" = @(@{ code = 1; err = "planted`n" }) }
      $r = Invoke-LdRun $h $s $pf
      Add-HpRunProblems $p $r 0
      $calls = @(Get-HpCalls $s)
      Add-LdListProblem $p 'The disk changes' @(Get-LdChanges $calls) @("disk:check $disk")
      Add-LdSafeProblems $p $calls
      Add-LdStateProblem $p $h $id1 'The lease' 'pending'
      Add-LdNoteProblem $p $h $pf "This host's disks failed: $disk disk."
      Add-LdWaitedProblems $p $h $pf @{ $id1 = (Get-LdNotReady @($disk)) }
    }

    Invoke-LdCase 'AW5 lin two disks that fail are both in one note, each with its own word, and a lease of both is told of both on its place failed line (plant ld1-placed-on-failed-step)' {
      param($p)
      $other = 'agentspace-build-cache'
      Reset-LdHome $h $s $pf $registry @((New-LdLease $pf $id1 @((New-LdDisk $disk 256))), (New-LdLease $pf $id2 @((New-LdDisk $other 64), (New-LdDisk $disk 256)))) @((New-LdVolume $pf 1 $disk 128))
      Set-LdScenario $h $s $pf -Disks @{ fail = @{ modify = @{ $disk = 'VolumeModificationRateExceeded' } } } -Steps @{ "set-up $other" = @(@{ code = 1 }) }
      $r = Invoke-LdRun $h $s $pf
      Add-HpRunProblems $p $r 0
      $calls = @(Get-HpCalls $s)
      Add-LdSafeProblems $p $calls
      Add-LdStateProblem $p $h $id1 'The first lease' 'pending'
      Add-LdStateProblem $p $h $id2 'The second lease' 'pending'
      Add-LdNoteProblem $p $h $pf @("This host's disks failed: $disk disk-limit, $other disk.", "This host's disks failed: $other disk, $disk disk-limit.")
      Add-LdWaitedProblems $p $h $pf @{ $id1 = (Get-LdNotReady @($disk)); $id2 = @((Get-LdNotReady @($other, $disk)), (Get-LdNotReady @($disk, $other))) }
    }

    $four = @('a-disk-repo', 'b-disk-repo', 'c-disk-repo', 'd-disk-repo')
    $has = 'a host can have four disks, and the project''s host already has a-disk-repo, b-disk-repo, c-disk-repo and d-disk-repo. Ask for one of those by its name.'
    $fourVolumes = @(0..3 | ForEach-Object { New-LdVolume $pf ($_ + 1) $four[$_] 64 })
    function Add-LdRefusedProblem($P, [string]$Id, [string]$What, [string]$Message) {
      $l = Get-LdLease $h $Id
      if ($null -eq $l -or $l['state'] -cne 'unsatisfiable') { $P.Add("$What is not unsatisfiable"); return }
      $reasons = @($l['reasons'])
      if ($reasons.Count -ne 1 -or $reasons[0]['code'] -cne 'unsupported_disk') { $P.Add("$What has not the one reason unsupported_disk") }
      elseif ($reasons[0]['message'] -cne $Message) { $P.Add("$What's message is '$(ConvertTo-ConformanceMasked ([string]$reasons[0]['message']))', not '$Message'") }
      if (@((Get-LdLog $h $pf).Lines | Where-Object { $_.Step -ceq 'place' -and $_.Outcome -ceq 'refused' -and $_.Rest -ceq " lease=$Id" }).Count -ne 1) { $P.Add("$What has no one line place refused lease=<id>") }
    }

    Invoke-LdCase 'FD1 lin a lease that would give the host a fifth disk is unsupported_disk with the four named, nothing is made for it, and a lease that asks for one of the four is placed (no plant: none made for the limit)' {
      param($p)
      Reset-LdHome $h $s $pf $registry @(
        (New-LdLease $pf $id1 @((New-LdDisk 'e-disk-repo' 64))),
        (New-LdLease $pf $id2 @((New-LdDisk 'a-disk-repo' 64), (New-LdDisk 'f-disk-repo' 64))),
        (New-LdLease $pf $id3 @((New-LdDisk 'e-disk-repo' 64), (New-LdDisk 'f-disk-repo' 64))),
        (New-LdLease $pf $id4 @((New-LdDisk 'b-disk-repo' 64)))) $fourVolumes
      Set-LdScenario $h $s $pf
      $r = Invoke-LdRun $h $s $pf
      Add-HpRunProblems $p $r 0
      $calls = @(Get-HpCalls $s)
      Add-LdListProblem $p 'The disk changes' @(Get-LdChanges $calls) @('disk:check b-disk-repo', 'disk:set-up b-disk-repo')
      Add-LdSafeProblems $p $calls
      Add-LdRefusedProblem $p $id1 'The first lease' "Disk 'e-disk-repo' cannot be added: $has"
      Add-LdRefusedProblem $p $id2 'The second lease' "Disk 'f-disk-repo' cannot be added: $has"
      Add-LdRefusedProblem $p $id3 'The third lease' "Disks 'e-disk-repo' and 'f-disk-repo' cannot be added: $has"
      Add-LdStateProblem $p $h $id4 'The lease of one of the four' 'ready'
      if (@(Get-LdVolumes $s).Count -ne 4) { $p.Add('There are not four volumes') }
    }

    Invoke-LdCase 'FD2 lin on a host with three disks the first lease in the file gets the fourth, and the next new name is refused (plant dk17-create-old-speed)' {
      param($p)
      Reset-LdHome $h $s $pf $registry @((New-LdLease $pf $id1 @((New-LdDisk 'x-disk-repo' 64))), (New-LdLease $pf $id2 @((New-LdDisk 'y-disk-repo' 64)))) @($fourVolumes[0..2])
      Set-LdScenario $h $s $pf
      $r = Invoke-LdRun $h $s $pf
      Add-HpRunProblems $p $r 0
      $calls = @(Get-HpCalls $s)
      Add-LdListProblem $p 'The disk changes' @(Get-LdChanges $calls) @(Get-LdNewWork $pf 'x-disk-repo')
      Add-LdSafeProblems $p $calls
      Add-LdStateProblem $p $h $id1 'The first lease' 'ready'
      $l = Get-LdLease $h $id2
      if ($null -eq $l -or $l['state'] -cne 'unsatisfiable' -or -not ([string]@($l['reasons'])[0]['message']).StartsWith("Disk 'y-disk-repo' cannot be added: ", [StringComparison]::Ordinal)) { $p.Add('The second lease is not unsupported_disk for y-disk-repo') }
      if (@(Get-LdVolumes $s).Count -ne 4) { $p.Add('There are not four volumes') }
    }

    Invoke-LdCase 'FD3 lin a disk with a letter counts as one of the four, and is named by its letter (no plant: none made for the limit)' {
      param($p)
      $volumes = @((New-LdVolume $pf 1 'D' 64), $fourVolumes[0], $fourVolumes[1], $fourVolumes[2])
      Reset-LdHome $h $s $pf $registry @((New-LdLease $pf $id1 @((New-LdDisk 'e-disk-repo' 64)))) $volumes
      Set-LdScenario $h $s $pf
      $r = Invoke-LdRun $h $s $pf
      Add-HpRunProblems $p $r 0
      Add-LdListProblem $p 'The disk changes' @(Get-LdChanges (Get-HpCalls $s)) @()
      $l = Get-LdLease $h $id1
      $m = if ($l) { [string]@($l['reasons'])[0]['message'] } else { '' }
      if ($null -eq $l -or $l['state'] -cne 'unsatisfiable') { $p.Add('The lease is not unsatisfiable') }
      elseif ($m -cnotmatch "\ADisk 'e-disk-repo' cannot be added: a host can have four disks, and the project's host already has D, a-disk-repo, b-disk-repo and c-disk-repo\. Ask for one of those by its name\.\z") { $p.Add("The message is '$(ConvertTo-ConformanceMasked $m)'") }
    }

    Invoke-LdCase 'NP lin a lease that fails to be placed for another reason beside a disk that fails leaves the note of the place step, not of the disks (plants ld1-placed-on-failed-step, ld2-disk-holds-back-plain)' {
      param($p)
      Reset-LdHome $h $s $pf $registry @((New-LdLease $pf $id1 @((New-LdDisk $disk 64))), (New-LdLease $pf $id2))
      # A file of somebody else's at the plain lease's alias: that lease cannot be placed (driver.md, place_pending).
      $alias = Get-HpAliasFile $h "agentspace-agentspace-$($id2.Substring(0, 8))"
      Write-HpFile -H $h -Path $alias -Text "Host somebody-else`n"
      Set-LdScenario $h $s $pf -Steps @{ "set-up $disk" = @(@{ code = 1 }) }
      $r = Invoke-LdRun $h $s $pf
      Add-HpRunProblems $p $r 0
      Add-LdStateProblem $p $h $id1 'The lease that asks for the disk' 'pending'
      Add-LdStateProblem $p $h $id2 'The other lease' 'pending'
      Add-LdNoteProblem $p $h $pf "This host's setup failed: place."
      Remove-HpPath -H $h -Path $alias
    }

    Invoke-LdCase 'LO lin a lease that leaves the host''s disk out, and a down after it, make no disk call and no change to the volume (no plant: none made for a lease that leaves a disk out)' {
      param($p)
      Reset-LdHome $h $s $pf $registry @((New-LdLease $pf $id1)) @((New-LdVolume $pf 1 $disk 64 3000 125 -Detached))
      Set-LdScenario $h $s $pf
      $r = Invoke-LdRun $h $s $pf
      Add-HpRunProblems $p $r 0
      Add-LdListProblem $p 'The disk calls of the run' @(Get-LdWork (Get-HpCalls $s)) @()
      if ((Get-LdShape $h $pf) -cne "$quickHead,place done placed=1,run done") { $p.Add("The log is $(Get-LdShape $h $pf)") }
      Add-LdStateProblem $p $h $id1 'The lease' 'ready'
      Set-LdScenario $h $s $pf
      $d = Invoke-HpOperator -H $h -S $s -Arguments @('down', '-Host', 'agentspace')
      $calls = @(Get-HpCalls $s)
      Add-LdListProblem $p 'The disk calls of down' @(Get-LdWork $calls) @()
      if (@($calls | Where-Object { $_['kind'] -ceq 'aws' -and @($_['a'])[1] -ceq 'stop-instances' }).Count -ne 1) { $p.Add("down, exit $($d.ExitCode), did not stop the host, so nothing shows what a stop leaves") }
      $v = @(Get-LdVolumes $s)
      if ($v.Count -ne 1 -or $v[0]['size'] -ne 64 -or $v[0]['iops'] -ne 3000 -or $v[0]['instance']) { $p.Add('The volume was changed') }
    }

    Invoke-LdCase 'SH2 lin two leases of one disk that is there and smaller get it raised by one change of its size alone, at the larger GiB, its speed left (plants ld4-one-change-each-lease, dk18-modify-sends-speed)' {
      param($p)
      Reset-LdHome $h $s $pf $registry @((New-LdLease $pf $id1 @((New-LdDisk $disk 384 8000))), (New-LdLease $pf $id2 @((New-LdDisk $disk 512 3000 700)))) @((New-LdVolume $pf 1 $disk 256 4000 750))
      Set-LdScenario $h $s $pf
      $r = Invoke-LdRun $h $s $pf
      Add-HpRunProblems $p $r 0
      $calls = @(Get-HpCalls $s)
      Add-LdListProblem $p 'The disk changes' @(Get-LdChanges $calls) @("disk:check $disk", 'modify-volume 512 - -', "disk:set-up $disk")
      Add-LdSafeProblems $p $calls
      Add-LdStateProblem $p $h $id1 'The first lease' 'ready'
      Add-LdStateProblem $p $h $id2 'The second lease' 'ready'
      $v = @(Get-LdVolumes $s)
      if ($v.Count -ne 1 -or $v[0]['size'] -ne 512 -or $v[0]['iops'] -ne 4000 -or $v[0]['mbps'] -ne 750) { $p.Add('The volume is not 512 GiB at the speed it had') }
    }
  }
}

# ---- The record of a full run whose disk failed (B9) ----------------------------------------------------------------

Invoke-HpInHome -Name "${sec}: REC1" -Body {
  param($h, $s)
  Invoke-LdCase 'REC1 lin a full run whose only unplaced lease waits for a disk records full_run_at and the fingerprint and no last_success_at, so the next run is a quick start that places it (plant ld1-placed-on-failed-step)' {
    param($p)
    Initialize-LdHome $h $lin
    Set-HpLeases $h @((New-LdLease $lin $id1 @((New-LdDisk $lin.Disk 64))))
    Set-LdVolumes $h $s
    Set-LdScenario $h $s $lin -Steps @{ "set-up $($lin.Disk)" = @(@{ code = 1 }) }
    $r = Invoke-LdRun $h $s $lin
    Add-HpRunProblems $p $r 0
    Add-LdStateProblem $p $h $id1 'The lease' 'pending'
    $record = Get-LdRecord $h $lin
    if (-not $record.ContainsKey('full_run_at') -or -not $record.ContainsKey('fingerprint')) { $p.Add('The record holds no full_run_at or no fingerprint') }
    if ($record.ContainsKey('last_success_at')) { $p.Add('The record holds last_success_at') }
    $fullRunAt = [string]$record['full_run_at']
    # A minute ago, so that nothing keeps the next run from being made at once.
    Set-LdScenario $h $s $lin
    $r = Invoke-LdRun $h $s $lin
    Add-HpRunProblems $p $r 0
    $got = Get-LdShape $h $lin
    if ($got -cnotlike '*,run begun,quick begun,start done,*') { $p.Add("The next run was not a quick start: $got") }
    Add-LdStateProblem $p $h $id1 'The lease' 'ready'
    $record = Get-LdRecord $h $lin
    if (-not $record.ContainsKey('last_success_at') -or [string]$record['full_run_at'] -cne $fullRunAt) { $p.Add('The quick start did not record its success and keep full_run_at') }
    if (@(Get-LdVolumes $s).Count -ne 1) { $p.Add('There is not one volume') }
  }
}

Invoke-HpInHome -Name "${sec}: REC2" -Body {
  param($h, $s)
  Invoke-LdCase 'REC2 win a full run whose resync failed, with a disk that failed, records neither full_run_at nor the fingerprint (plant ld1-placed-on-failed-step)' {
    param($p)
    Initialize-LdHome $h $win
    Set-HpLeases $h @((New-LdLease $win $id1 @((New-LdDisk $win.Disk 64))))
    Set-LdVolumes $h $s
    # The resync's install is the sixth ssh of the sync's class (test-unmet-resync-warnings.ps1's).
    Set-LdScenario $h $s $win -Steps @{ "set-up $($win.Disk)" = @(@{ code = 1 }) } -Rules @(@{ kind = 'ssh'; class = 'sync'; nth = 6; code = 1; err = "planted`n" })
    $r = Invoke-LdRun $h $s $win
    Add-HpRunProblems $p $r 0
    if ((Get-LdShape $h $win) -cnotlike '*,resync failed,*') { $p.Add("The resync did not fail, so nothing is shown: $(Get-LdShape $h $win)") }
    $record = Get-LdRecord $h $win
    foreach ($m in 'full_run_at', 'fingerprint', 'last_success_at') { if ($record.ContainsKey($m)) { $p.Add("The record holds $m") } }
  }
}

Exit-ConformanceRun
