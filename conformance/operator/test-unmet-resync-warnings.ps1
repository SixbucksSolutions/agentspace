#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the resync's read-back of the install's warnings (docs/operator.md, "provision", step 7,
# "The provisioning run's log" and "The test seam"; docs/decisions.md, D138 S1, "Ruled a third time for #0350"):
# E1.2-T03-S01 (#0350). The operator MUST NOT read a child's stderr through a pipe for S1, so `install.sh` also
# appends each `install.sh: warning: ` line it writes to a warnings file on the host, `/var/lib/agentspace/
# install-warnings`, which it empties as its first action. After the resync's install exits 0, the operator copies
# that file back with one plain scp and logs each line that starts `install.sh: warning: ` as `<time> resync
# warning reason=<the rest of the line>` before `resync done`. A failed copy or read logs one `resync warning`
# saying the warnings could not be read back, and the resync still ends `done`. A failed install makes no copy.
# Step 6's `sync` never copies.
#
# EXPECTED TO FAIL AGAINST THE INSTALLED OPERATOR until E1.2-T03-S01 is installed: before it, the operator makes no
# such copy, so the calls of every case but the one that shows no copy differ, and no resync warning is logged. The
# name starts with `test-unmet-` for that reason, as the other files of the operator's checks do. A build that
# holds the story MUST pass every result line.
#
# What it does: each case makes its own throwaway home (the harness's, with a throwaway CA) and runs
# `provision -Host agentspace` whole through the test seam, with the stand-ins of
# conformance/operator/host-provision-common.ps1: an `aws` whose answers are the healthy ones (a host launched
# long ago and patched), and an `ssh` and an `scp` that record their arguments. The stand-in `scp` creates the
# local file of a download, empty by default, or holding the text a rule's `file` member gives, written as
# given; a rule's non-zero `code` makes the download fail with no file. The home holds a CLAUDE.md and a fake
# localswim receipt, so that `sync`'s rows 5, 6, 6a and 9 run, and no `go` is on PATH, so that its step 7 builds
# nothing. `ssh-keygen` has no seam (operator.md, Q30): the operator runs the real one against the throwaway CA.
#
# Cases (-Case takes a wildcard on these names; the default runs every case):
#   warnings (the copy holds two warning lines and one other line, for a new host and for a ready one),
#   unread (the copy exits 1, for a new host and for a ready one), install-fails (the resync's install exits
#   non-zero), arguments (the copy's arguments, its place, and exactly one download), crlf (a copy whose lines end
#   with a carriage return and a line feed and whose last warning has no line feed).
#
# NOT COVERED, with its reason:
#   - A windows/amd64 host's one copy, from C:/ProgramData/agentspace/install-warnings since v1.15 (#0551): not
#     driven here, since a Windows host's provisioning run goes through the Windows seam of windows-common.ps1,
#     which has no scp calls to count. agentspace-sync's own tests show it.
#   - What `install.sh` writes into the file, and that its write failure never changes its exit status: the
#     story's own tests of box/system/install.sh show it, and no stand-in shows a real host.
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
$alias = 'agentspace-host.agentspace'
$hostId = $script:HpHostId
$swId = $script:HpBoxId
$dsc = 'aws ec2 describe-instances'
$remoteFile = '/var/lib/agentspace/install-warnings'
$unreadReason = 'The install''s warnings could not be read back from the host.'
$warnPrefix = 'install.sh: warning: '
function Get-Selected([string]$Name) { $Name -like $Case }

# The log's lines of a run whose resync read back $Count warnings, then the rest of the run.
$stepsHead = 'run begun,deploy done,start done,sync done,bootstrap done'
$stepsTail = 'record done,place done placed=0,run done'
function Get-RwShape([int]$Warnings) { $stepsHead + (',resync warning' * $Warnings) + ',resync done,' + $stepsTail }

# The whole run's calls for a host with a CLAUDE.md and a fake receipt, no go on PATH, and a host that answers the
# patch wait at once. A new host's stack is created, with the read of the image's public parameter; a ready host's is
# updated. The resync's install is followed by its one scp, the read-back, before its patch wait (D138 S1, ruled a
# third time for #0350); step 6's sync has none. $UpToInstall ends the list at the resync's install, for a run whose
# install fails.
function Get-RwWant([bool]$Ready, [switch]$UpToInstall) {
  $stack = if ($Ready) { @('aws cloudformation describe-stacks', 'aws cloudformation deploy', 'aws cloudformation describe-stacks') } else { @('aws cloudformation describe-stacks', 'aws ssm get-parameter', 'aws cloudformation describe-stacks', 'aws cloudformation deploy', 'aws cloudformation describe-stacks') }
  # Once the deploy has succeeded, one call names the host in the EC2 console.
  $want = $stack + @('aws ec2 create-tags') + @($dsc, $dsc, $dsc, $dsc) + @('ssh:sync', 'scp', 'scp', 'ssh:sync') + $script:HpPatchWaitSequence + @('ssh:sync', 'scp', 'ssh:sync', 'ssh:push') + @(1..2 | ForEach-Object { $dsc }) + @('ssh:bootstrap') + @(1..2 | ForEach-Object { $dsc })
  if ($UpToInstall) { return @($want + @('ssh:sync', 'scp', 'scp', 'ssh:sync')) }
  @($want + @('ssh:sync', 'scp', 'scp', 'ssh:sync', 'scp') + $script:HpPatchWaitSequence + @('ssh:sync', 'scp', 'ssh:sync', 'ssh:push'))
}
function Add-RwSequenceProblems($P, $Calls, [string[]]$Want, [string]$What) {
  # The creation's one read of agentspace-shared, exactly, and none for a stack that is updated (#0646).
  foreach ($m in (Get-HpSharedReadProblems $Calls $(if ($Want -ccontains 'aws ssm get-parameter') { 'Create' } else { 'Update' }))) { $P.Add($m) }
  $got = @(Get-HpSequence $Calls)
  if ($got.Count -eq $Want.Count -and (($got -join [char]0) -ceq ($Want -join [char]0))) { return }
  $i = 0
  while ($i -lt $got.Count -and $i -lt $Want.Count -and $got[$i] -ceq $Want[$i]) { $i++ }
  $P.Add("The calls of $What differ at call $($i + 1) of $($Want.Count) (expected $(if ($i -lt $Want.Count) { ConvertTo-ConformanceMasked $Want[$i] } else { 'no more' }), got $(if ($i -lt $got.Count) { ConvertTo-ConformanceMasked $got[$i] } else { 'none' }); $($got.Count) calls were made)")
}

# The download scps of a run: the stand-in's class for a scp that names `<alias>:<remote path>` before its last
# argument, a local path.
function Get-RwDownloads($Calls) { @($Calls | Where-Object { $_['kind'] -eq 'scp' -and $_['class'] -eq 'download' }) }
# The local copy's path: `install-warnings` in the host's own folder, the one that holds provision.log.
function Get-RwLocalCopy($H) { Join-Path (Get-HpHostFolder $H 'agentspace') 'install-warnings' }

# Makes the home and runs `provision -Host agentspace` once. $CopyText is what the stand-in's download writes
# (left $null, the stand-in's default, an empty file); $CopyCode makes the download exit with that code and write
# nothing; $InstallFails makes the resync's install, the sixth `sync` ssh of the run, exit 1; $Stale puts a file
# named install-warnings in the host's folder before the run, holding a warning line the run MUST NOT log.
function Invoke-RwRun {
  param($H, $S, [bool]$Ready = $false, $CopyText = $null, [int]$CopyCode = 0, [switch]$InstallFails, [switch]$Stale)
  $records = @()
  if ($Ready) { $records = @((New-HpRecord 'agentspace' 'ready' $hostId '2026-01-01T00:00:00Z')) }
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $swId -Records $records)
  New-HpClaudeMd $H
  New-HpFakeLocalswim -H $H | Out-Null
  $aws = Get-HpHostAws -Project 'agentspace' -Id $hostId -Exists:$Ready
  $rules = @((Get-HpBootstrapRule))
  if ($InstallFails) { $rules += @{ kind = 'ssh'; class = 'sync'; nth = 6; code = 1; err = "install wrote this`n" } }
  if ($CopyCode -ne 0) { $rules += @{ kind = 'scp'; class = 'download'; nth = 1; code = $CopyCode; err = "scp wrote this`n" } }
  elseif ($null -ne $CopyText) { $rules += @{ kind = 'scp'; class = 'download'; nth = 1; file = $CopyText } }
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{ aws = $aws; rules = $rules }
  if ($Stale) { Write-HpFile -H $H -Path (Get-RwLocalCopy $H) -Text ($warnPrefix + "Stale text of an earlier run`n") }
  $r = Invoke-HpOperator -H $H -S $S -Arguments @('provision', '-Host', 'agentspace')
  [pscustomobject]@{ Run = $r; Calls = @(Get-HpCalls $S); Lines = (Get-HpLines $r.Stderr); Log = (Read-HpLog $H 'agentspace') }
}
# The resync's warning lines of a log: each line's text after ` reason=`, or the whole raw line when it has no such text.
function Get-RwReasons($Log) {
  @($Log.Lines | Where-Object { $_.Step -eq 'resync' -and $_.Outcome -eq 'warning' } | ForEach-Object { if ($_.Rest.StartsWith(' reason=', [StringComparison]::Ordinal)) { $_.Rest.Substring(8) } else { $_.Raw } })
}
# The problems every case that ends a run shares: the run, the host recorded ready with its instance ID, and no
# copy of the warnings left in the host's folder (a bare name check, never a listing).
function Add-RwEndProblems($P, $H, $Result) {
  Add-HpRunProblems $P $Result.Run 0
  $fin = Get-HpRecord $H 'agentspace'
  if ($null -eq $fin -or $fin['state'] -cne 'ready' -or $fin['instance_id'] -cne $hostId) { $P.Add('The host is not recorded ready with its instance ID') }
  if (Test-Path -LiteralPath (Get-RwLocalCopy $H)) { $P.Add('A file named install-warnings was left in the host''s folder: the operator MUST delete its local copy after reading it') }
}

# ---- a. Two warnings and one other line ---------------------------------------------------------------------------
$reasonA1 = 'The swap file was not made: the root filesystem has no room for it.'
$reasonA2 = 'A second made-up warning, after a line that is not one.'
# The other line holds the prefix further along, which MUST NOT count: only a line that starts with it does.
$otherLine = 'The install also said ' + $warnPrefix + 'this one is not at the start of its line.'
$copyA = $warnPrefix + $reasonA1 + "`n" + $otherLine + "`n" + $warnPrefix + $reasonA2 + "`n"
if (Get-Selected 'warnings') {
  foreach ($ready in $false, $true) {
    $label = if ($ready) { 'a host that was ready' } else { 'a new host' }
    Invoke-HpInHome -Name "${pv}: the resync's warnings, $label" -Body {
      param($h, $s)
      $res = Invoke-RwRun $h $s -Ready $ready -CopyText $copyA
      $p = New-HpProblems
      Add-RwEndProblems $p $h $res
      $shape = Get-HpLogShape $res.Log
      if ($shape -cne (Get-RwShape 2)) { $p.Add("The log's lines are not: $(Get-RwShape 2)") }
      $got = @(Get-RwReasons $res.Log)
      if ($got.Count -ne 2 -or $got[0] -cne $reasonA1 -or $got[1] -cne $reasonA2) { $p.Add("The resync warnings' reasons are not exactly the rests of the copy's two warning lines, in the file's order ($($got.Count) reasons)") }
      if ($res.Run.Stderr -cmatch 'install\.sh: warning:') { $p.Add('Stderr holds an install.sh: warning: line: the operator prints nothing of the copy') }
      if ($res.Run.Stderr -cmatch 'install-warnings') { $p.Add('Stderr names the copy: the operator prints nothing new for the read-back') }
      Write-HpProblems "${pv}: after the resync's install exits 0 the operator copies the install's warnings file back and logs each line that starts install.sh: warning: as resync warning reason=<the rest>, in file order, before resync done, and a line that holds the prefix further along gives none; nothing is printed, the host is recorded ready, exit 0, and no copy is left, for $label (step 7; D138 S1; #0350)" $p
    }
  }
}

# ---- b. The copy fails ----------------------------------------------------------------------------------------------
if (Get-Selected 'unread') {
  foreach ($ready in $false, $true) {
    $label = if ($ready) { 'a host that was ready' } else { 'a new host' }
    Invoke-HpInHome -Name "${pv}: the resync's warnings cannot be read back, $label" -Body {
      param($h, $s)
      # A stale copy from an earlier run is in the folder: a failed scp writes nothing, so a read that did not
      # delete it first would log its line.
      $res = Invoke-RwRun $h $s -Ready $ready -CopyCode 1 -Stale
      $p = New-HpProblems
      Add-RwEndProblems $p $h $res
      if ((Get-HpLogShape $res.Log) -cne (Get-RwShape 1)) { $p.Add("The log's lines are not: $(Get-RwShape 1)") }
      $got = @(Get-RwReasons $res.Log)
      if ($got.Count -ne 1 -or $got[0] -cne $unreadReason) { $p.Add("The one resync warning's reason is not exactly: $unreadReason ($($got.Count) reasons)") }
      Add-RwSequenceProblems $p $res.Calls (Get-RwWant $ready) 'a run whose read-back fails'
      Write-HpProblems "${pv}: a failed copy of the install's warnings logs exactly one resync warning saying they could not be read back, the stale copy of an earlier run is not read, the resync still ends done, the host is recorded ready, exit 0, and no copy is left, for $label (step 7; D138 S1; #0350)" $p
    }
  }
}

# ---- c. The resync's install fails ----------------------------------------------------------------------------------
if (Get-Selected 'install-fails') {
  Invoke-HpInHome -Name "${pv}: the resync's install fails" -Body {
    param($h, $s)
    $res = Invoke-RwRun $h $s -InstallFails
    $p = New-HpProblems
    Add-RwEndProblems $p $h $res
    Add-RwSequenceProblems $p $res.Calls (Get-RwWant $false -UpToInstall) 'a run whose resync install fails'
    if (@(Get-RwDownloads $res.Calls).Count -ne 0) { $p.Add('A scp was made to read the warnings back after a failed install: a failed install makes no copy') }
    $want = $stepsHead + ',resync failed,' + $stepsTail
    if ((Get-HpLogShape $res.Log) -cne $want) { $p.Add("The log's lines are not: $want") }
    if (@(Get-RwReasons $res.Log).Count -ne 0) { $p.Add('A resync warning line was logged for a failed install') }
    Write-HpProblems "${pv}: a failed resync install makes no copy of the warnings: the calls end at the install, the log has resync failed and no resync warning, the run goes on, the host is recorded ready and the exit is 0 (step 7; D138 S1; #0350)" $p
  }
}

# ---- d. The copy's arguments and place ------------------------------------------------------------------------------
if (Get-Selected 'arguments') {
  Invoke-HpInHome -Name "${pv}: the read-back's scp" -Body {
    param($h, $s)
    # A stale copy is in the folder, so that the file's absence at the call shows the operator deleted it first.
    $res = Invoke-RwRun $h $s -Stale
    $p = New-HpProblems
    Add-RwEndProblems $p $h $res
    Add-RwSequenceProblems $p $res.Calls (Get-RwWant $false) 'a run with a read-back'
    $dl = @(Get-RwDownloads $res.Calls)
    if ($dl.Count -ne 1) { $p.Add("The run made $($dl.Count) download scps, not exactly one: step 6's sync makes none") }
    else {
      $call = $dl[0]
      $local = Get-RwLocalCopy $h
      $a = @($call['a'])
      $wantA = @('-o', 'ClearAllForwardings=yes', '-q', "${alias}:$remoteFile")
      if ($a.Count -ne 5) { $p.Add("The scp has $($a.Count) arguments, not 5") }
      else {
        for ($i = 0; $i -lt 4; $i++) { if ($a[$i] -cne $wantA[$i]) { $p.Add("The scp's argument $($i + 1) is not as pinned"); break } }
        if (-not (Test-HpSamePath $a[4] $local)) { $p.Add('The scp''s local path is not install-warnings in the host''s own folder') }
        if (-not (Test-HpSamePath (Split-Path -Parent $a[4]) (Split-Path -Parent (Get-HpLogFile $h 'agentspace')))) { $p.Add('The scp''s local path is not in the folder that holds provision.log') }
        if ((Split-Path -Leaf $a[4]) -cne 'install-warnings') { $p.Add('The scp''s local file is not named install-warnings') }
      }
      if ($call['alias'] -cne $alias) { $p.Add('The scp does not name the host''s own alias') }
      $held = @($call['paths'] | Where-Object { $_['arg'] -ceq $a[$a.Count - 1] })
      if ($held.Count -ne 1 -or $held[0]['type'] -ne 'none') { $p.Add('A file was at the local path when the scp was called: the operator MUST delete a stale copy before the scp') }
    }
    Write-HpProblems "${pv}: the read-back is one scp through the operator's usual scp, with exactly -o ClearAllForwardings=yes -q <alias>:/var/lib/agentspace/install-warnings <local copy>, the local copy install-warnings in the folder that holds provision.log and deleted before the call, placed right after the resync's install and before its patch wait, and the run makes no other download (step 7; D138 S1; #0350)" $p
  }
}

# ---- e. Carriage returns and a last line with no line feed -------------------------------------------------------------
if (Get-Selected 'crlf') {
  Invoke-HpInHome -Name "${pv}: a copy that ends its lines with a carriage return" -Body {
    param($h, $s)
    $r1 = 'The first warning of a copy written on a host with carriage returns.'
    $r2 = 'The last warning, which has no line feed after it.'
    $copy = 'Made-up output of the install, not a warning' + "`r`n" + $warnPrefix + $r1 + "`r`n" + $warnPrefix + $r2
    $res = Invoke-RwRun $h $s -CopyText $copy
    $p = New-HpProblems
    Add-RwEndProblems $p $h $res
    if ((Get-HpLogShape $res.Log) -cne (Get-RwShape 2)) { $p.Add("The log's lines are not: $(Get-RwShape 2)") }
    $got = @(Get-RwReasons $res.Log)
    if ($got.Count -ne 2 -or $got[0] -cne $r1 -or $got[1] -cne $r2) { $p.Add("The two reasons are not the two warnings' rests, without a carriage return and with the last one whole ($($got.Count) reasons)") }
    if ($null -ne $res.Log.Bytes -and [Array]::IndexOf([byte[]]$res.Log.Bytes, [byte]13) -ge 0) { $p.Add('The log holds a carriage return') }
    Write-HpProblems "${pv}: a copy whose lines end with a carriage return and a line feed, and whose last warning has no line feed, logs both warnings whole, with no carriage return in a reason or anywhere in the log (step 7; D138 S1; #0350)" $p
  }
}

Exit-ConformanceRun
