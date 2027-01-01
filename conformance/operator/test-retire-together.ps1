#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of several `agentspace-operator retire`s at once, of the wait for a held provision.lock, and of a
# rerun after a retire that failed at known_hosts (docs/operator.md, "retire"; docs/state.md, "Agentspace's host
# keys"; docs/conformance.md, "E1.20-T01-S05's cases and plants"). Card #0682 (E1.20-T01-S05).
#
# What it does: it runs the operator in a throwaway home (conformance/operator/host-commands-common.ps1), with a host
# registry, an empty lease state file, host known_hosts lines among other hosts' lines, and stand-ins for `aws`, `ssh`
# and `scp`; `ssh` and `scp` MUST NOT be started. The REAL %SystemRoot%\System32\OpenSSH\ssh-keygen.exe makes the key,
# hashes the lines and finds them, against files in the throwaway home alone.
#
# Cases:
#   T1  Sixteen retires started at the same moment, each of a host of its own (mixed platforms, plain and hashed
#       lines), whose stacks are gone, with 30 other hosts' lines before, between and after theirs and a
#       known_hosts.old beside known_hosts. The `aws` of this case is a small .cmd of its own, since the shared
#       stand-in writes its log and its counters from one process at a time.
#   T2  The same, while another program appends new hosts' lines one at a time, as ssh does.
#   W   A held provision.lock that is let go of after about 5 seconds: the retire waits, then ends well.
#   R   A retire that fails because known_hosts is held with no sharing, and the rerun that finishes it.
#
# Each case that a plant fails carries its tag in the form scripts\plant-verdict.ps1 reads
# (conformance\operator\plants\README.md, "The v1.20 retire together plants"):
#   rk1-r-again, rk2-next-line, rk3-first-only, rk7-old-left  Retire's mark of known_hosts and its known_hosts.old.
#   rk4-no-wait, rk5-silent-wait                              Retire's wait for a held provision.lock.
#
# NOT SHOWN HERE: a lock held for the full 60 seconds (test-unmet-host-retire.ps1), a retire that fails beside another
# for a lock it cannot take in 30 seconds, and another program that rewrites known_hosts while a retire marks it.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes every AWS
# credential. Before any program that can reach AWS starts, Invoke-HostFile confirms that
# `aws sts get-caller-identity` fails, and runs nothing if it does not. Every ID is made up, and every write and delete
# calls Assert-ConformancePath at the call. The only processes are those that Start-ConformanceProcess starts, which
# ends one only by its held handle.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-retire-together.ps1
. (Join-Path $PSScriptRoot 'host-commands-common.ps1')
. (Join-Path $PSScriptRoot 'platform-common.ps1')

$ErrorActionPreference = 'Stop'

$script:TgPlatforms = @('linux/arm64', 'linux/amd64', 'windows/amd64')
function Get-TgMsgGone([string]$Stack) { "Stack '$Stack' does not exist; removing the host's record and laptop files." }
function Get-TgMsgRetired([string]$Name, [string]$Stack) { "Retired '$Name': its stack '$Stack', its record and its laptop files are gone." }
function Get-TgMsgDevice([string]$Project, [string]$Platform) {
  if ($Platform -cne 'windows/amd64') { return }
  "If this host had joined Tailscale, its device '$Project-windows-amd64' is still listed there; agentspace does not remove it."
  "Remove it in Tailscale's admin console, if it is there: https://console.tailscale.com/admin/machines"
}
function Get-TgDone([string]$Project, [string]$Platform) {
  $name = Get-PfHostName $Project $Platform
  $stack = Get-PfStack $Project $Platform
  Join-Lines (@((Get-TgMsgGone $stack), (Get-TgMsgRetired $name $stack)) + @(Get-TgMsgDevice $Project $Platform))
}
function Get-TgArguments([string]$Project, [string]$Platform) {
  $a = @('retire', '-Host', $Project)
  if ($Platform -cne 'linux/arm64') { $a += @('-Platform', $Platform) }
  $a + @('-Confirm', (Get-PfHostName $Project $Platform))
}

# ---- Writing into the throwaway home, and ssh-keygen ----

function Write-TgText([string]$Path, [string]$Text) {
  $h = $script:Fx.H
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path (Split-Path -Parent $Path)) | Out-Null
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $h -Path $Path), [Text.UTF8Encoding]::new($false).GetBytes($Text))
}
function Invoke-TgKeygen([string[]]$Arguments) {
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $script:Fx.H
  Start-ConformanceProcess -FilePath (Join-Path $env:SystemRoot 'System32\OpenSSH\ssh-keygen.exe') -Arguments $Arguments -ChildEnvironment $childEnv -TimeoutSeconds 60
}
# One real ed25519 key, made once, outside the profile folder.
function Initialize-TgKey {
  $h = $script:Fx.H
  $dir = Join-Path $h.Root 'tgkeys'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $dir) | Out-Null
  $f = Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $dir 'k')
  $r = Invoke-TgKeygen @('-q', '-t', 'ed25519', '-N', '', '-f', $f)
  if ($r.ExitCode -ne 0 -or -not (Test-Path -LiteralPath "$f.pub" -PathType Leaf)) { throw 'ssh-keygen made no key for the case' }
  $script:TgBlob = ((Get-Content -LiteralPath "$f.pub" -Raw).Trim() -split '\s+')[1]
}
# known_hosts lines, each ending in CRLF as Windows OpenSSH writes them. Those of $Hashed are hashed by one real
# `ssh-keygen -H -f` over a file of the case's own, which keeps their order.
function ConvertTo-TgLines([string[]]$HostNames, [bool[]]$Hashed) {
  $lines = @($HostNames | ForEach-Object { "$_ ssh-ed25519 $($script:TgBlob)`r`n" })
  $at = @(0..($lines.Count - 1) | Where-Object { $Hashed[$_] })
  if ($at.Count -gt 0) {
    $src = Join-Path $script:Fx.H.Root 'tgkeys\hash-src'
    Write-TgText $src (-join @($at | ForEach-Object { $lines[$_] }))
    $r = Invoke-TgKeygen @('-H', '-f', (Assert-ConformancePath -ConformanceHome $script:Fx.H -Path $src))
    $out = if ($r.ExitCode -eq 0) { @([IO.File]::ReadAllText($src) -split "`n" | Where-Object { $_ -ne '' }) } else { @() }
    Remove-HomePath $src
    Remove-HomePath "$src.old"
    if ($out.Count -ne $at.Count -or @($out | Where-Object { -not $_.StartsWith('|1|') -or -not $_.EndsWith("`r") }).Count -gt 0) { throw 'ssh-keygen -H made no hashed lines for the case' }
    for ($i = 0; $i -lt $at.Count; $i++) { $lines[$at[$i]] = $out[$i] + "`n" }
  }
  , [string[]]$lines
}

# Puts the home back to its start and adds an empty lease state file, which retire needs.
function Reset-TgCase {
  Reset-HostCase
  foreach ($n in 'known_hosts', 'known_hosts.old') { Remove-HomePath (Join-Path $script:Fx.Agentspace $n) }
  Remove-HomePath $script:Fx.H.StateDir
  New-HomeFolder $script:Fx.H.StateDir
  Write-TgText (Join-Path $script:Fx.H.StateDir 'leases.lock') ''
  Set-PfLeases @()
}

# ---- Sixteen hosts ----

# Seeds 16 hosts and returns them, the known_hosts lines and which of them are theirs, and the registry after.
# Each host has one line, and the first eight a second one too, so that each of the 24 own lines is followed by
# another host's line.
function Initialize-TgWorld {
  Reset-TgCase
  $fx = $script:Fx
  $hosts = @(1..16 | ForEach-Object {
      $project = 'together-{0:d2}' -f $_
      $platform = $script:TgPlatforms[$_ % 3]
      [pscustomobject]@{ N = $_; Project = $project; Platform = $platform; Name = (Get-PfHostName $project $platform); Stack = (Get-PfStack $project $platform); Alias = (Get-PfAlias $project $platform) }
    })
  $types = @{ 'linux/arm64' = 'm9g.xlarge'; 'linux/amd64' = 'm8a.xlarge'; 'windows/amd64' = 'm8a.4xlarge' }
  $records = @($hosts | ForEach-Object { New-PfRecord -Project $_.Project -Platform $_.Platform -InstanceId ('i-aaaaaaaaaaaaaaa{0:d2}' -f $_.N) -InstanceType $types[$_.Platform] })
  $box = New-BoxRecord
  $by = New-PfRecord -Project 'bystander' -InstanceId $script:IdC
  Set-HostsRecords (@($box) + $records + @($by))
  Write-TgText $fx.HostsLock ''
  $others = @(1..30 | ForEach-Object { 'agentspace-host.other-{0:d2}' -f $_ })
  # The own lines: A for each host, then B too for the first eight, of the other form than A.
  $own = @()
  foreach ($h in $hosts) {
    $own += [pscustomobject]@{ Name = $h.Alias; Hashed = ($h.N % 2 -eq 0) }
    if ($h.N -le 8) { $own += [pscustomobject]@{ Name = $h.Alias; Hashed = ($h.N % 2 -ne 0) } }
  }
  $names = [System.Collections.Generic.List[string]]::new()
  $hashed = [System.Collections.Generic.List[bool]]::new()
  $mine = [System.Collections.Generic.List[int]]::new()
  $next = 0
  $addOther = { $names.Add($others[$next]); $hashed.Add(($next % 3 -eq 2)) }
  while ($next -lt 6) { & $addOther; $next++ }
  foreach ($o in $own) {
    $mine.Add($names.Count); $names.Add($o.Name); $hashed.Add($o.Hashed)
    & $addOther; $next++
  }
  $lines = ConvertTo-TgLines $names.ToArray() $hashed.ToArray()
  Write-TgText (Join-Path $fx.Agentspace 'known_hosts') (-join $lines)
  Write-TgText (Join-Path $fx.Agentspace 'known_hosts.old') "an old file a killed run left`n"
  [pscustomobject]@{ Hosts = $hosts; Lines = $lines; Mine = $mine.ToArray(); Others = $others; After = (Get-HostsBytes @($box, $by)) }
}

# A stand-in `aws` that many programs can run at once: no disk, and no stack. Its log is New-OperatorStandIn's.
function New-TgAws {
  New-OperatorStandIn -ConformanceHome $script:Fx.H -Name 'aws-together' -Body @(
    'if "%~2"=="describe-stacks" goto stack',
    'if "%~2"=="describe-snapshots" (echo {"Snapshots":[]} & exit /b 0)',
    'echo {"Volumes":[]}',
    'exit /b 0',
    ':stack',
    'echo An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id %~8 does not exist 1>&2',
    'exit /b 254')
}

# Starts the operator once for each list of arguments, each on a thread of its own, and lets them all go at the same
# moment once every thread has loaded the harness. Returns one result of Start-ConformanceProcess for each, in order.
function Invoke-TgTogether($ArgumentLists, [hashtable]$Environment) {
  $fx = $script:Fx
  $merged = @{}
  foreach ($k in $fx.Env.Keys) { $merged[$k] = $fx.Env[$k] }
  foreach ($k in $Environment.Keys) { $merged[$k] = $Environment[$k] }
  $child = Get-ConformanceChildEnvironment -ConformanceHome $fx.H -Override $merged
  $env2 = @{}
  foreach ($k in $child.Keys) { $env2[$k] = $child[$k] }
  $harness = Join-Path $PSScriptRoot '..\lease-cli\harness.ps1'
  $program = Get-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD'
  $go = [Threading.ManualResetEventSlim]::new($false)
  $ready = [Threading.CountdownEvent]::new($ArgumentLists.Count)
  $runs = @()
  try {
    foreach ($arguments in $ArgumentLists) {
      $ps = [powershell]::Create()
      [void]$ps.AddScript({
          param($harness, $program, $arguments, $env2, $ready, $go)
          . $harness
          [void]$ready.Signal()
          [void]$go.Wait(120000)
          Start-ConformanceProcess -FilePath $program -Arguments $arguments -ChildEnvironment $env2 -TimeoutSeconds 150
        }).AddArgument($harness).AddArgument($program).AddArgument([string[]]$arguments).AddArgument($env2).AddArgument($ready).AddArgument($go)
      $runs += [pscustomobject]@{ Ps = $ps; Async = $ps.BeginInvoke() }
    }
    if (-not $ready.Wait(120000)) { throw 'Not every thread was ready to start the operator' }
  } finally {
    $go.Set()
  }
  foreach ($one in $runs) {
    $r = $null
    try { $r = @($one.Ps.EndInvoke($one.Async)) } catch { }
    $one.Ps.Dispose()
    if ($null -ne $r -and $r.Count -gt 0) { $r[$r.Count - 1] } else { $null }
  }
}

# ---- A writer beside them ----

# Appends one new host's line at a time to known_hosts as ssh does: opened for append, sharing read and write, one
# whole line written, closed. Each line written is queued with the time of the write, until Stop is set.
function Start-TgWriter([string]$Path) {
  $queue = [System.Collections.Concurrent.ConcurrentQueue[object]]::new()
  $stop = [Threading.ManualResetEventSlim]::new($false)
  $ps = [powershell]::Create()
  [void]$ps.AddScript({
      param($path, $blob, $queue, $stop)
      $n = 0
      $deadline = [DateTime]::UtcNow.AddSeconds(300)
      while (-not $stop.IsSet -and [DateTime]::UtcNow -lt $deadline) {
        $n++
        $line = "agentspace-host.new-{0:d5} ssh-ed25519 {1}`r`n" -f $n, $blob
        $bytes = [Text.Encoding]::ASCII.GetBytes($line)
        try {
          $s = [IO.FileStream]::new($path, [IO.FileMode]::Append, [IO.FileAccess]::Write, [IO.FileShare]::ReadWrite)
          try { $s.Write($bytes, 0, $bytes.Length) } finally { $s.Dispose() }
          $queue.Enqueue([pscustomobject]@{ Line = $line; Time = [DateTime]::UtcNow.ToFileTimeUtc() })
        } catch [IO.IOException] { $n-- }
        [Threading.Thread]::Sleep(10)
      }
    }).AddArgument($Path).AddArgument($script:TgBlob).AddArgument($queue).AddArgument($stop)
  [pscustomobject]@{ Ps = $ps; Async = $ps.BeginInvoke(); Stop = $stop; Queue = $queue }
}
# Waits for the writer to have written one more line than it had.
function Wait-TgWriter($Writer) {
  $had = $Writer.Queue.Count
  $until = [DateTime]::UtcNow.AddSeconds(30)
  while ($Writer.Queue.Count -le $had -and [DateTime]::UtcNow -lt $until) { Start-Sleep -Milliseconds 10 }
}
function Stop-TgWriter($Writer) {
  $Writer.Stop.Set()
  try { $null = $Writer.Ps.EndInvoke($Writer.Async) } catch { }
  $Writer.Ps.Dispose()
}

# The lines of a known_hosts, each with its line feed.
function Get-TgFileLines([string]$Path) {
  $text = [IO.File]::ReadAllText((Assert-ConformancePath -ConformanceHome $script:Fx.H -Path $Path))
  , [string[]]@([regex]::Matches($text, '[^\n]*\n|[^\n]+$') | ForEach-Object { $_.Value })
}
# The names that `ssh-keygen -F` finds or does not find otherwise than $Found says.
function Get-TgFindProblems([string[]]$Names, [bool]$Found) {
  $kh = Assert-ConformancePath -ConformanceHome $script:Fx.H -Path (Join-Path $script:Fx.Agentspace 'known_hosts')
  $wrong = 0
  foreach ($n in $Names) {
    $r = Invoke-TgKeygen @('-F', $n, '-f', $kh)
    if ($r.ExitCode -ne $(if ($Found) { 0 } else { 1 })) { $wrong++ }
  }
  if ($wrong -gt 0) { "ssh-keygen -F $(if ($Found) { 'did not find' } else { 'found' }) $wrong of $($Names.Count) names" }
}

# One round of the sixteen, with or without the writer, and its results.
function Test-TgRound([string]$Prefix, [switch]$WithWriter) {
  $w = $null; $runs = $null; $calls = @(); $written = @(); $after = $null; $why = $null; $writer = $null
  try {
    $w = Initialize-TgWorld
    $aws = New-TgAws
    $lists = @($w.Hosts | ForEach-Object { , [string[]](Get-TgArguments $_.Project $_.Platform) })
    $kh = Assert-ConformancePath -ConformanceHome $script:Fx.H -Path (Join-Path $script:Fx.Agentspace 'known_hosts')
    if ($WithWriter) { $writer = Start-TgWriter $kh; Wait-TgWriter $writer }
    $runs = @(Invoke-TgTogether $lists @{ AGENTSPACE_AWS_CMD = $aws })
    if ($WithWriter) { Wait-TgWriter $writer; Stop-TgWriter $writer; $written = @($writer.Queue.ToArray()); $writer = $null }
    $calls = @(Get-Content -LiteralPath (Join-Path $script:Fx.Standins 'aws-together-calls.log') -ErrorAction SilentlyContinue | ForEach-Object { $_.Trim() })
    $after = Get-TgFileLines $kh
  } catch { $why = $_.Exception.Message } finally { if ($null -ne $writer) { Stop-TgWriter $writer } }
  $made = { if ($null -eq $after) { throw "The round could not be run: $why" } }

  Invoke-PfCase "${Prefix}: all sixteen exit 0 with their own lines on stderr, nothing on stdout, and the five AWS calls each makes (no plant: none of the plants makes a retire fail beside another)" {
    param($p)
    & $made
    if ($runs.Count -ne 16) { $p.Add("There are $($runs.Count) results, not 16"); return }
    for ($i = 0; $i -lt 16; $i++) {
      $h = $w.Hosts[$i]
      $r = $runs[$i]
      if ($null -eq $r -or $r.TimedOut) { $p.Add("Host $($h.N) gave no result"); continue }
      if ($r.ExitCode -ne 0) { $p.Add("Host $($h.N) exited $($r.ExitCode)") }
      if ($r.Stdout -cne '') { $p.Add("Host $($h.N) wrote to stdout") }
      if ($r.Stderr -cne (Get-TgDone $h.Project $h.Platform)) { $p.Add("Host $($h.N)'s stderr is not its Stack and Retired lines") }
    }
    $snapshots = @($calls | Where-Object { $_ -ceq 'ec2 describe-snapshots' }).Count
    $disks = @($calls | Where-Object { $_ -ceq 'ec2 describe-volumes' }).Count
    $stacks = @($calls | Where-Object { $_ -ceq 'cloudformation describe-stacks' }).Count
    if ($disks -ne 32 -or $stacks -ne 16 -or $snapshots -ne 32 -or $calls.Count -ne 80) { $p.Add("The AWS CLI was called $($calls.Count) times, $disks for disks, $snapshots for snapshots and $stacks for stacks. Expected 32, 32 and 16") }
    if (@(Get-SshCalls).Count -ne 0 -or @(Get-ScpCalls).Count -ne 0) { $p.Add('ssh or scp was started') }
  }
  Invoke-PfCase "${Prefix}: every other host's line is byte for byte as it was, in its place (plant rk2-next-line)" {
    param($p)
    & $made
    if ($after.Count -lt $w.Lines.Count) { $p.Add("known_hosts has $($after.Count) lines, fewer than the $($w.Lines.Count) seeded"); return }
    $bad = @(0..($w.Lines.Count - 1) | Where-Object { $w.Mine -notcontains $_ -and $after[$_] -cne $w.Lines[$_] })
    if ($bad.Count -gt 0) { $p.Add("$($bad.Count) other lines changed") }
  }
  Invoke-PfCase "${Prefix}: each of the sixteen hosts' own 24 lines begins with '#' and is otherwise as it was (plants rk1-r-again, rk2-next-line, rk3-first-only)" {
    param($p)
    & $made
    if ($after.Count -lt $w.Lines.Count) { $p.Add("known_hosts has $($after.Count) lines, fewer than the $($w.Lines.Count) seeded"); return }
    $bad = @($w.Mine | Where-Object { $after[$_] -cne ('#' + $w.Lines[$_].Substring(1)) })
    if ($bad.Count -gt 0) { $p.Add("$($bad.Count) of the $($w.Mine.Count) own lines are not marked in place") }
  }
  Invoke-PfCase "${Prefix}: the real ssh-keygen -F finds none of the sixteen (plants rk2-next-line, rk3-first-only)" {
    param($p)
    & $made
    foreach ($m in @(Get-TgFindProblems @($w.Hosts | ForEach-Object { $_.Alias }) $false)) { $p.Add($m) }
  }
  Invoke-PfCase "${Prefix}: the real ssh-keygen -F finds each of the 30 others (plant rk2-next-line)" {
    param($p)
    & $made
    foreach ($m in @(Get-TgFindProblems $w.Others $true)) { $p.Add($m) }
  }
  Invoke-PfCase "${Prefix}: the sixteen records are gone, and the other two records are as they were (no plant: none of the plants touches the registry)" {
    param($p)
    & $made
    if (-not (Test-SameBytes (Get-FileBytesOrNull $script:Fx.HostsFile) $w.After)) { $p.Add('hosts.json is not the registry without the sixteen records') }
  }
  Invoke-PfCase "${Prefix}: beside known_hosts there is no known_hosts.* file, the seeded known_hosts.old removed (plant rk7-old-left)" {
    param($p)
    & $made
    $beside = @(Get-ChildItem -LiteralPath $script:Fx.Agentspace -Force -Name | Where-Object { $_ -like 'known_hosts.*' })
    if ($beside.Count -gt 0) { $p.Add("$($beside.Count) known_hosts.* files are there") }
  }
  if (-not $WithWriter) { return }
  Invoke-PfCase "${Prefix}: every line the writer appended is there once, and at least one was written while a retire ran (no plant: none of the plants loses an appended line for certain)" {
    param($p)
    & $made
    if ($written.Count -eq 0) { $p.Add('The writer wrote nothing'); return }
    $during = @($written | Where-Object { $t = $_.Time; @($runs | Where-Object { $null -ne $_ -and $t -ge $_.StartTimeUtc -and $t -le $_.ExitTimeUtc }).Count -gt 0 })
    if ($during.Count -eq 0) { $p.Add('No line was written while a retire ran, so this proves nothing') }
    $count = @{}
    for ($i = $w.Lines.Count; $i -lt $after.Count; $i++) { $count[$after[$i]] = 1 + $count[$after[$i]] }
    $lost = @($written | Where-Object { $count[$_.Line] -ne 1 })
    if ($lost.Count -gt 0) { $p.Add("$($lost.Count) of $($written.Count) appended lines are not there once") }
  }
}

# ---- One host ----

# A world with one host of agentspace on $Platform: its record, and with -Keys its known_hosts lines among two others',
# its key and its alias.
function Initialize-TgOne([string]$Platform, [switch]$Keys) {
  Reset-TgCase
  $fx = $script:Fx
  $t = Get-PfFiles 'agentspace' $Platform
  $box = New-BoxRecord
  $rec = New-PfRecord -Project 'agentspace' -Platform $Platform -InstanceId $script:IdA
  Set-HostsRecords @($box, $rec)
  Write-TgText $fx.HostsLock ''
  $kh = Join-Path $fx.Agentspace 'known_hosts'
  $marked = $null
  if ($Keys) {
    $alias = Get-PfAlias 'agentspace' $Platform
    $lines = ConvertTo-TgLines @('agentspace-host.other-01', $alias, 'agentspace-host.other-02', $alias) @($false, $true, $true, $false)
    Write-TgText $kh (-join $lines)
    $marked = $lines[0] + '#' + $lines[1].Substring(1) + $lines[2] + '#' + $lines[3].Substring(1)
    Write-TgText $t.Key "not a key, a case's file`n"
    Write-TgText $t.Alias "# agentspace host $($t.Name); written by agentspace. Do not edit.`nHost agentspace-host.$($t.Name)`n  User ubuntu`n"
  }
  [pscustomobject]@{
    Platform = $Platform; Name = $t.Name; Stack = (Get-PfStack 'agentspace' $Platform); Files = $t; KnownHosts = $kh
    Marked = $marked; After = (Get-HostsBytes @($box)); Kept = (Get-HostsBytes @($box, (New-PfRecord -Project 'agentspace' -Platform $Platform -InstanceId $script:IdA -NoInstanceType)))
  }
}
function Set-TgStack([string]$Stack, $Describe) {
  Set-AwsScenario @{ "cloudformation describe-stacks $Stack" = @($Describe); 'ec2 describe-volumes' = @(New-Step '{"Volumes":[]}'); 'ec2 describe-snapshots' = @(New-Step '{"Snapshots":[]}') }
}
function Get-TgNoStack([string]$Stack) { New-Step '' "An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id $Stack does not exist" 254 }

Invoke-HostFile -FileName 'test-retire-together.ps1' -Body {
  param($fx)
  Initialize-TgKey
  $rt = 'operator.md#retire'

  Test-TgRound "${rt}: T1 sixteen retires at once"
  Test-TgRound "${rt}: T2 sixteen retires at once beside a program that appends lines" -WithWriter

  # ============ W: a held lock that is let go of ============
  $w = $null; $r = $null; $calls = @(); $released = 0; $why = $null; $releaser = $null
  try {
    $w = Initialize-TgOne 'linux/arm64'
    Set-TgStack $w.Stack (Get-TgNoStack $w.Stack)
    Hold-ProvisionLock $w.Name
    $box = [hashtable]::Synchronized(@{ At = [long]0 })
    $releaser = [powershell]::Create()
    [void]$releaser.AddScript({
        param($stream, $box)
        Start-Sleep -Seconds 5
        $box.At = [DateTime]::UtcNow.Ticks
        $stream.Dispose()
      }).AddArgument($script:ProvisionLockStream).AddArgument($box)
    $async = $releaser.BeginInvoke()
    $r = Invoke-HostRun -Arguments (Get-TgArguments 'agentspace' 'linux/arm64')
    $null = $releaser.EndInvoke($async)
    $released = $box.At
    $calls = @(Get-AwsCalls)
  } catch { $why = $_.Exception.Message } finally { if ($null -ne $releaser) { $releaser.Dispose() }; Close-ProvisionLock }
  Invoke-PfCase "${rt}: W a retire that meets a held provision.lock says it waits, then once the lock is let go of ends well, exit 0 (plants rk4-no-wait, rk5-silent-wait)" {
    param($p)
    if ($null -eq $r) { throw "The run could not be made: $why" }
    if ($r.TimedOut -or $r.ExitCode -ne 0) { $p.Add("Exit $($r.ExitCode), not 0") }
    if ($r.Stdout -cne '') { $p.Add('Stdout is not empty') }
    $want = Join-Lines @("Another command is working on host '$($w.Name)'; waiting up to 60 seconds for it...", (Get-TgMsgGone $w.Stack), (Get-TgMsgRetired $w.Name $w.Stack))
    $x = Compare-Text 'Stderr' $r.Stderr $want
    if ($x) { $p.Add($x) }
  }
  Invoke-PfCase "${rt}: W it makes no AWS call before the lock is free (plant rk4-no-wait)" {
    param($p)
    if ($null -eq $r) { throw "The run could not be made: $why" }
    if ($calls.Count -eq 0) { $p.Add('No AWS call was made'); return }
    if (@($calls | Where-Object { [long]$_.t -lt $released }).Count -gt 0) { $p.Add('An AWS call was made before the lock was let go of') }
  }
  Invoke-PfCase "${rt}: W the host is then retired: its record is gone (plant rk4-no-wait)" {
    param($p)
    if ($null -eq $r) { throw "The run could not be made: $why" }
    if (-not (Test-SameBytes (Get-FileBytesOrNull $script:Fx.HostsFile) $w.After)) { $p.Add('hosts.json is not the registry without the record') }
  }

  # ============ R: a rerun after a failure at known_hosts ============
  $w = $null; $first = $null; $second = $null; $secondCalls = @(); $why = $null; $held = $null
  $keptOk = $false; $keyLeft = $false; $khSame = $false
  try {
    $w = Initialize-TgOne 'linux/amd64' -Keys
    $before = Get-FileBytesOrNull $w.KnownHosts
    Set-TgStack $w.Stack @((New-Step (New-StackDoc -StackName $w.Stack -Status 'CREATE_COMPLETE')), (Get-TgNoStack $w.Stack))
    # Held with no sharing for the whole run, which is longer than the 10 seconds retire waits for it.
    $held = [IO.FileStream]::new((Assert-ConformancePath -ConformanceHome $fx.H -Path $w.KnownHosts), [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
    $first = Invoke-HostRun -Arguments (Get-TgArguments 'agentspace' 'linux/amd64')
    $held.Dispose(); $held = $null
    $keptOk = Test-SameBytes (Get-FileBytesOrNull $script:Fx.HostsFile) $w.Kept
    $keyLeft = Test-Path -LiteralPath $w.Files.Key
    $khSame = Test-SameBytes (Get-FileBytesOrNull $w.KnownHosts) $before
    Clear-StandinLogs
    Set-TgStack $w.Stack (Get-TgNoStack $w.Stack)
    $second = Invoke-HostRun -Arguments (Get-TgArguments 'agentspace' 'linux/amd64')
    $secondCalls = @(Get-AwsCalls)
  } catch { $why = $_.Exception.Message } finally { if ($null -ne $held) { $held.Dispose() } }
  Invoke-PfCase "${rt}: R a retire whose known_hosts is held with no sharing fails naming it, exit 1, with the record and the host's files kept and known_hosts as it was (no plant: none of the plants changes a file that cannot be opened)" {
    param($p)
    if ($null -eq $first) { throw "The run could not be made: $why" }
    if ($first.TimedOut -or $first.ExitCode -ne 1) { $p.Add("Exit $($first.ExitCode), not 1") }
    $last = @($first.Stderr -split "`n" | Where-Object { $_ -ne '' }) | Select-Object -Last 1
    if (-not ([string]$last).StartsWith('agentspace: ') -or -not ([string]$last).Contains('known_hosts')) { $p.Add('The last stderr line is not a failure that names known_hosts') }
    if ($first.Stderr -match 'CategoryInfo|At line:|Exception|panicked') { $p.Add('Stderr shows a runtime error record') }
    if (-not $keptOk) { $p.Add('hosts.json is not the registry with the host''s instance_type removed and nothing else changed') }
    if (-not $keyLeft) { $p.Add('The host''s key file is gone') }
    if (-not $khSame) { $p.Add('known_hosts was changed') }
  }
  Invoke-PfCase "${rt}: R the rerun asks for the stack again and ends well, exit 0 (no plant: none of the plants changes a rerun's lines or calls)" {
    param($p)
    if ($null -eq $second) { throw "The rerun could not be made: $why" }
    if ($second.TimedOut -or $second.ExitCode -ne 0) { $p.Add("Exit $($second.ExitCode), not 0") }
    $x = Compare-Text 'Stderr' $second.Stderr (Get-TgDone 'agentspace' 'linux/amd64')
    if ($x) { $p.Add($x) }
    Add-CallProblem $p 'The rerun''s AWS CLI' $secondCalls @(
      "ec2 describe-volumes --region us-east-2 --output json --filters Name=tag:agentspace-project,Values=agentspace Name=tag:agentspace-platform,Values=linux/amd64",
      "ec2 describe-snapshots --region us-east-2 --output json --owner-ids self --filters Name=tag:agentspace-project,Values=agentspace Name=tag-key,Values=agentspace-kept",
      (Get-CallStack $w.Stack),
      "ec2 describe-volumes --region us-east-2 --output json --filters Name=tag:agentspace-boot,Values=$($w.Name)",
      "ec2 describe-snapshots --region us-east-2 --output json --owner-ids self --filters Name=tag:agentspace-boot,Values=$($w.Name)")
  }
  Invoke-PfCase "${rt}: R the rerun leaves everything gone: the record, the folder and the alias, and the host's lines of known_hosts marked (plants rk1-r-again, rk2-next-line, rk3-first-only)" {
    param($p)
    if ($null -eq $second) { throw "The rerun could not be made: $why" }
    if (-not (Test-SameBytes (Get-FileBytesOrNull $script:Fx.HostsFile) $w.After)) { $p.Add('hosts.json is not the registry without the record') }
    if (Test-Path -LiteralPath $w.Files.Dir) { $p.Add('The host''s folder is still there') }
    if (Test-Path -LiteralPath $w.Files.Alias) { $p.Add('The alias is still there') }
    if (-not (Test-SameBytes (Get-FileBytesOrNull $w.KnownHosts) ([Text.UTF8Encoding]::new($false).GetBytes($w.Marked)))) { $p.Add('known_hosts is not the seeded file with the host''s two lines marked') }
  }
}
Exit-ConformanceRun
