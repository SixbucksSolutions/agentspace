#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# What test-gpu-setup.ps1 (E1.15-T01-S07, #0550) and test-gpu-tailscale.ps1 (E1.15-T02-S08, #0562) share: the home and
# the stand-ins' answers of a full run on a `windows/amd64` host of `agentspace` whose type has a GPU, the runs, what a
# failure says it found, and the seeded leases. It dot-sources host-provision-common.ps1 (and so helpers.ps1 and the
# harness), writes no result and runs nothing by itself. Moved out of test-gpu-setup.ps1 by E1.15-T02-S08; every write
# goes through host-provision-common.ps1's Write-HpFile, and every ID is made up.
#
# From #0650 a full run of a host with a GPU that no lease holds sends one Run Command more, the ahead command (D244
# B5; docs/operator.md, The GPU setup). The stand-in of host-provision-common.ps1 answers a send with another comment
# as it answers the patch check's, so Set-GsScenario gives the run's sends as a list, the ahead's own at its place, and
# writes the ahead command's end where the stand-in reads a made-up command's end from. **A run that sends no ahead
# command MUST be given -Ahead none**, else its patch check gets the ahead's ID. **Only an end with the result 0 says
# that the ahead command has ended**: with any other, and with none, the step installs the driver before it looks.
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$hostId = $script:HpHostId
$stack = 'agentspace-windows-amd64-host-agentspace'
$oldTime = '2026-01-01T00:00:00Z'
$zone = 'us-east-2a'
# A full run of a host with a GPU that no lease holds, where all three parts work and no Tailscale client is stored: it
# installs Tailscale, joins nothing, and so checks the viewer once more (docs/operator.md, "Joining Tailscale by a key").
# The first `gpu ahead` line says what the ahead command was sent to do, the second what it answered at the step's start.
$script:fullShape = 'run begun,deploy done,start done,gpu ahead,setup begun,setup done,gpu begun,gpu ahead,gpu done,tailscale begun,tailscale installed,tailscale skipped,record done,place done placed=0,run done'
$script:fullAsked = 'driver check,desktop check,viewer check,viewer check'

# ---- What the host's own scripts say ----------------------------------------------------------------------------------------
# The last lines of the three parts' scripts, box/windows/agentspace-gpu.ps1, -desktop-setup.ps1 and -dcv.ps1, word for
# word, as the command of a part prints them. The lines of what works were read on a GPU host on 2026-12-29 (#0672), and
# the others are the scripts' own text.
$script:gsWorks = [ordered]@{
  driver  = 'GPU check: passed; NVIDIA L4, driver 621.40, licensed as NVIDIA RTX Virtual Workstation'
  desktop = 'The desktop works: agent is signed in, and its screen was set to 1920 by 1080 at this boot''s sign-in.'
  viewer  = 'DCV check: passed; DCV runs with agent''s session, licensed by EC2, and listens on loopback and the Tailscale address'
}
$script:gsDriverMissing = 'GPU check: failed; the NVIDIA driver is not installed'
$script:gsDriverInstalled = 'GPU install: done; NVIDIA L4, driver 621.40, licensed as NVIDIA RTX Virtual Workstation'
$script:gsDriverRestart = 'GPU install: restart needed; NVIDIA''s setup exited 1, which asks for a restart'
$script:gsNoSignIn = 'The desktop does not work: nobody is signed in at the desktop; the sign-in''s step has not set the screen in this boot.'
$script:gsDesktopDone = 'The desktop is set up and works.'
$script:gsDesktopRestart = 'The desktop is set up, and a restart is needed before agent is signed in with it.'
$script:gsViewerDown = 'DCV check: failed; the DCV server is not running'
# The one line of a script that refuses the account it runs as, whose exit of 1 no check has otherwise.
$script:gsRefused = 'agentspace-desktop-setup: without its test seam it runs only as SYSTEM or agent; nothing was done'
# One line as a part's command prints it.
function New-GsSaid([int]$Code, [string]$Line) { "agentspace-result $Code $Line`r`n" }

# ---- The ahead command -------------------------------------------------------------------------------------------------
$aheadComment = 'agentspace provision: gpu ahead'
$aheadId = '99999999-aaaa-4000-8000-000000000001'
# What the ahead command answers when it ended and its work went well, after `agentspace-result 0 `.
$aheadWords = 'fetched: driver 0 in 55 s, viewer 0 in 4 s, route 0 in 3 s'
# The same of the one that installs too, whose fetches are the viewer's and the route's alone.
$script:aheadInstallWords = 'fetched: viewer 0 in 4 s, route 0 in 3 s; installed: route 0 in 31 s, viewer 0 in 74 s, desktop restart in 12 s, driver 0 in 155 s'
$aheadSend = '{"Command":{"CommandId":"' + $aheadId + '"}}'
$zeroSend = '{"Command":{"CommandId":"00000000-0000-0000-0000-000000000000"}}'
function Get-GsArgument($Call, [string]$Flag) {
  $a = @($Call['a'])
  $i = [Array]::IndexOf($a, $Flag)
  if ($i -lt 0 -or $i + 1 -ge $a.Count) { return $null }
  $a[$i + 1]
}
function Get-GsAheadSends($Calls) { @($Calls | Where-Object { $_['kind'] -eq 'aws' -and $_['a'][0] -ceq 'ssm' -and $_['a'][1] -ceq 'send-command' -and (Get-GsArgument $_ '--comment') -ceq $aheadComment }) }
function Get-GsAheadAsks($Calls) { @($Calls | Where-Object { $_['kind'] -eq 'aws' -and $_['a'][0] -ceq 'ssm' -and $_['a'][1] -ceq 'get-command-invocation' -and (Get-GsArgument $_ '--command-id') -ceq $aheadId }) }
# The one command string of the ahead command's send, or an empty text.
function Get-GsAheadCommand($Send) {
  try { [string]@((ConvertFrom-Json -InputObject (Get-GsArgument $Send '--parameters')).commands)[0] } catch { '' }
}
# A send that asks all three checks at once (D244 B5) counts as the three asks it holds, in their order, so that a
# result reads the same whether the checks are sent one by one or in one command.
function Test-GsLook($Send) {
  $command = Get-GsAheadCommand $Send
  $command -match '-Check\b' -and $command -notmatch '-Install\b' -and $command.Contains('agentspace-gpu.ps1') -and $command.Contains('agentspace-desktop-setup.ps1') -and $command.Contains('agentspace-dcv.ps1')
}
function Expand-GsLooks($Sends) { foreach ($c in @($Sends)) { if (Test-GsLook $c) { $c; $c; $c } else { $c } } }
# The ahead command's end, as the stand-in gives it to whoever asks.
function New-GsAheadEnd([string]$Status = 'Success', [string]$Out = "agentspace-result 0 $aheadWords`r`n") {
  [ordered]@{ Status = $Status; StatusDetails = $Status; ResponseCode = $(if ($Status -ceq 'Success') { 0 } else { -1 }); StandardOutputContent = $Out; StandardErrorContent = '' }
}
# Problems of the ahead command of one run. $Kind is `install` for one that fetches and installs, `fetch` for one that
# fetches alone, and `none` for a run that MUST send none. A run that sends one sends it once, after the deploy and
# before the set-up, and waits for it nowhere before the set-up.
function Add-GsAheadProblems($P, $Calls, [ValidateSet('install', 'fetch', 'none')][string]$Kind) {
  $sends = @(Get-GsAheadSends $Calls)
  if ($Kind -ceq 'none') {
    if ($sends.Count -ne 0) { $P.Add("An ahead command was sent $($sends.Count) time(s), and none MUST be. Found: $(Format-GsText (Get-GsAheadCommand $sends[0]))") }
    return
  }
  if ($sends.Count -ne 1) { $P.Add("The ahead command was sent $($sends.Count) times, not once"); return }
  $c = $sends[0]
  if ((Get-GsArgument $c '--instance-ids') -cne $hostId) { $P.Add('The ahead command is not sent to the host''s instance') }
  if ((Get-GsArgument $c '--document-name') -cne 'AWS-RunPowerShellScript') { $P.Add("The ahead command does not name AWS-RunPowerShellScript. Found: $(Format-GsText (Get-GsArgument $c '--document-name'))") }
  # It is delivered within 30 seconds or never, unlike every other command of the setup.
  if ((Get-GsArgument $c '--timeout-seconds') -cne '30') { $P.Add("The ahead command has no --timeout-seconds 30. Found: $(Format-GsText (Get-GsArgument $c '--timeout-seconds'))") }
  if ((Get-GsArgument $c '--region') -cne 'us-east-2') { $P.Add("The ahead command is not sent in the host's region. Found: $(Format-GsText (Get-GsArgument $c '--region'))") }
  $json = $null
  try { $json = ConvertFrom-Json -InputObject (Get-GsArgument $c '--parameters') -AsHashtable } catch { }
  if ($null -eq $json) { $P.Add('The ahead command''s --parameters is not JSON') }
  elseif ((@($json.Keys | Sort-Object) -join ',') -cne 'commands,executionTimeout' -or (@($json['executionTimeout']) -join ',') -cne '3600') { $P.Add("The ahead command's parameters are not commands and an executionTimeout of 3600. Found: $(Format-GsText (@($json.Keys | Sort-Object) -join ' ')) $(Format-GsText (@($json['executionTimeout']) -join ','))") }
  $command = Get-GsAheadCommand $c
  if (-not $command.Contains('agentspace-result')) { $P.Add('The ahead command does not print the agentspace-result line') }
  if (-not $command.Contains('C:\Program Files\PowerShell\7\pwsh.exe')) { $P.Add('The ahead command does not name PowerShell 7 by its full path') }
  if ($command -cnotmatch '\balive\b') { $P.Add('The ahead command does not name the proof of life') }
  # It waits for each script at the bytes the operator holds, which are the repository's.
  foreach ($script in 'agentspace-desktop-setup.ps1', 'agentspace-tailscale.ps1', 'agentspace-dcv.ps1', 'agentspace-gpu.ps1') {
    $hash = (Get-FileHash -LiteralPath (Join-Path $script:HpRepo "box/windows/$script") -Algorithm SHA256).Hash
    if (-not $command.Contains($script)) { $P.Add("The ahead command does not name $script") }
    if ($command.IndexOf($hash, [StringComparison]::OrdinalIgnoreCase) -lt 0) { $P.Add("The ahead command does not hold the SHA-256 of box/windows/$script") }
  }
  if ($command -cnotmatch '-Fetch\b') { $P.Add('The ahead command fetches nothing') }
  if ($Kind -ceq 'install') {
    if ($command -cnotmatch '-Install\b') { $P.Add('The ahead command of a host that was not ready installs nothing') }
    if (-not $command.Contains('Global\agentspace-gpu-install')) { $P.Add('The ahead command that installs does not take the installs'' mutex') }
    if ($command -cnotmatch '-Gpu\b\W+l4\b') { $P.Add('The ahead command that installs does not give the driver -Gpu l4') }
  } elseif ($command -cmatch '-Install\b') { $P.Add('The ahead command of a host that was ready installs, where it MUST only fetch') }
  foreach ($not in @(@('3010', 'the digits 3010'), @('{{', 'two braces in a row'), @('}}', 'two braces in a row'), @('-Join', '-Join'), @('-KeyStdin', '-KeyStdin'), @('tskey', 'a Tailscale key''s prefix'), @($hostId, 'the instance''s ID'))) {
    if ($command.Contains($not[0])) { $P.Add("The ahead command holds $($not[1])") }
  }
  # Sent after the deploy and before the set-up, and not waited for there.
  $deploy = @($Calls | Where-Object { $_['kind'] -eq 'aws' -and (Get-HpCallName $_) -ceq 'aws cloudformation deploy' })
  # The set-up's first call, the copy of its archive (docs/operator.md, The set-up over two connections).
  $sync = @($Calls | Where-Object { $_['kind'] -eq 'scp' -and $_['class'] -ceq 'setup' })
  if ($deploy.Count -gt 0 -and $c['n'] -lt $deploy[0]['n']) { $P.Add('The ahead command was sent before the deploy') }
  if ($sync.Count -gt 0 -and $c['n'] -gt $sync[0]['n']) { $P.Add('The ahead command was sent after the set-up had begun') }
  $asks = @(Get-GsAheadAsks $Calls)
  if ($sync.Count -gt 0 -and @($asks | Where-Object { $_['n'] -lt $sync[0]['n'] }).Count -gt 0) { $P.Add('The ahead command was waited for before the set-up') }
}

# ---- The home and the runs ------------------------------------------------------------------------------------------
# The Windows host's record, `ready` unless given, of the type given, with no fingerprint, so that its first run is a
# full one.
function Initialize-GsHome {
  param($H, [string]$Type = 'g6.4xlarge', [string]$State = 'ready')
  $record = '{"project":"agentspace","platform":"windows/amd64","stack":"' + $stack + '","state":"' + $State + '","instance_id":"' + $hostId + '"' + $(if ($State -ceq 'ready') { ',"instance_type":"' + $Type + '"' }) + ',"last_attempt_at":"' + $oldTime + '"}'
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($record))
  New-HpClaudeMd $H
}
# The host's instance, running, in its zone: a run that a waiting lease makes ask for a GPU type reads the zone first,
# and fails its deploy on an answer with none (docs/operator.md, "A host that becomes a GPU host").
function New-GsDescribe([string]$Type) {
  New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Reservations = @(@{ Instances = @(@{ InstanceId = $hostId; InstanceType = $Type; State = @{ Name = 'running' }; LaunchTime = '2020-01-01T00:00:00+00:00'; Placement = @{ AvailabilityZone = $zone } }) }) })
}
# $More adds keys of its own to the scenario, such as `tailscale` and `secrets`. The ahead command is the run's first
# send-command, or the one after $AheadAt others; $Ahead `none` is a run that sends none. $AheadEnd is what its end
# reads, and $Sends, when given, the whole list of the answers of send-command.
function Set-GsScenario($H, $S, [string]$Type = 'g6.4xlarge', [hashtable]$Gpu = @{}, [hashtable]$More = @{}, [ValidateSet('sent', 'none')][string]$Ahead = 'sent', [int]$AheadAt = 0, $AheadEnd = $null, [string[]]$Sends = @()) {
  $aws = @{
    'cloudformation describe-stacks' = @((New-HpStack $stack 'UPDATE_COMPLETE' $hostId $Type))
    'cloudformation deploy'          = @((New-HpStep "deploy-out`n"))
    'ec2 describe-instances'         = @((New-GsDescribe $Type))
    'ec2 describe-instance-type-offerings' = @((New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ InstanceTypeOfferings = @(@{ InstanceType = $Type; Location = $zone }) })))
  }
  if ($Sends.Count -eq 0 -and $Ahead -ceq 'sent') { $Sends = @(@($zeroSend) * $AheadAt) + @($aheadSend, $zeroSend) }
  if ($Sends.Count -gt 0) { $aws['ssm send-command'] = @(foreach ($answer in $Sends) { if ($answer -clike 'An error occurred*') { New-HpStep '' "$answer`n" 254 } else { New-HpStep $answer } }) }
  if ($null -eq $AheadEnd) { $AheadEnd = New-GsAheadEnd }
  Write-HpFile -H $H -Path (Join-Path $S.Dir "gpu-$aheadId.json") -Text (ConvertTo-Json -Compress -InputObject $AheadEnd)
  $scenario = @{ aws = $aws; gpu = $Gpu }
  foreach ($k in $More.Keys) { $scenario[$k] = $More[$k] }
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario $scenario
}
function Invoke-GsProvision($H, $S, [string[]]$Also = @(), [hashtable]$Extra = @{}, [int]$Timeout = 180) { Invoke-HpOperator -H $H -S $S -Arguments (@('provision', '-Host', 'agentspace', '-Platform', 'windows/amd64') + $Also) -Extra $Extra -Timeout $Timeout }
function Get-GsLog($H) { Read-HpLog $H 'agentspace.windows-amd64' }
function Get-GsNotePath($H) { Join-Path (Get-HpHostFolder $H 'agentspace.windows-amd64') 'run-refused' }
function Get-GsRecord($H) {
  foreach ($r in @(Read-HpHosts $H)) { if ($r['project'] -ceq 'agentspace' -and $r['platform'] -ceq 'windows/amd64') { return $r } }
  $null
}
# A `setup part` line is left out: the parts are the set-up's own, which other cases show.
function Get-GsShape($Lines) { (@($Lines | Where-Object { -not ($_.Step -ceq 'setup' -and $_.Outcome -ceq 'part') } | ForEach-Object { "$($_.Step) $($_.Outcome)" + $(if ($_.Step -ceq 'place' -and $_.Rest -cmatch '^ placed=\d+$') { $_.Rest }) })) -join ',' }
# The rest of every line of one step and outcome.
function Get-GsRest($Lines, [string]$Step, [string]$Outcome) { @($Lines | Where-Object { $_.Step -ceq $Step -and $_.Outcome -ceq $Outcome } | ForEach-Object { $_.Rest }) }

# ---- What a failure says it found ---------------------------------------------------------------------------------------
# Captured text for a failure's reason: masked before anything else, on one line, and cut when it is long.
function Format-GsText([AllowNull()][AllowEmptyString()][string]$Text) {
  $t = ((ConvertTo-HpMasked $Text) -replace '\s+', ' ').Trim()
  if ($t.Length -eq 0) { return 'nothing' }
  if ($t.Length -gt 1500) { $t.Substring(0, 1500) + '...' } else { $t }
}
# Every line of the log without its time, its fields and reason kept; one that does not parse is whole, after a `?`.
function Format-GsLog($Lines) { Format-GsText ((@($Lines | ForEach-Object { if ($_.Ok) { "$($_.Step) $($_.Outcome)$($_.Rest)" } else { "?$($_.Raw)" } })) -join ' | ') }
# Each call by its name alone, never its arguments.
function Format-GsCalls($Calls) { Format-GsText (@($Calls | Where-Object { $null -ne $_ } | ForEach-Object { Get-HpCallName $_ }) -join ', ') }
function Format-GsRecord($Record) { if ($null -eq $Record) { 'no record' } else { Format-GsText ("state $($Record['state']), type $($Record['instance_type']), members " + (@($Record.Keys | Sort-Object) -join ' ')) } }
function Format-GsLease($Lease) { if ($null -eq $Lease) { 'no lease' } else { Format-GsText ("$($Lease['state']) " + (@($Lease['reasons'] | Where-Object { $_ } | ForEach-Object { $_['code'] }) -join ' ')) } }
# A problem when what was found is not what was wanted, saying both.
function Add-GsShapeProblem($P, $Lines, [string]$Want) { if ((Get-GsShape $Lines) -cne $Want) { $P.Add("The log's lines are not: $Want. Found: $(Format-GsLog $Lines)") } }
function Add-GsAskedProblem($P, $S, [string]$Want) { $got = @(Get-HpGpuAsked $S) -join ','; if ($got -cne $Want) { $P.Add("The GPU sends are not: $Want. Found: $(Format-GsText $got)") } }
function Add-GsRestProblem($P, $Lines, [string]$Step, [string]$Outcome, [string]$Want) { $got = @(Get-GsRest $Lines $Step $Outcome) -join '|'; if ($got -cne $Want) { $P.Add("The $Step $Outcome line does not end:$Want. Found: $(Format-GsText $got)") } }
# Get-HpLines gives its lines as one object, so it MUST stand in parentheses where it is piped: bare, the next command is
# handed every line at once and counts them as one (#0597).
function Add-GsStderrProblem($P, $Run, [string]$Message) { $n = @((Get-HpLines $Run.Stderr) | Where-Object { $_ -ceq $Message }).Count; if ($n -ne 1) { $P.Add("Stderr holds this line $n times and not once: $Message Found: $(Format-GsText $Run.Stderr)") } }
# A problem when stderr does not hold one line, and one only, that starts with $Start. $What says what that line tells.
function Add-GsStderrStartProblem($P, $Run, [string]$Start, [string]$What) { $n = @((Get-HpLines $Run.Stderr) | Where-Object { $_.StartsWith($Start, [StringComparison]::Ordinal) }).Count; if ($n -ne 1) { $P.Add("Stderr does not say once that $What, but in $n lines. Found: $(Format-GsText $Run.Stderr)") } }
function Add-GsLeaseProblem($P, $H, [string]$Id, [string]$What, [string]$State, [string]$Code = '') {
  $l = Get-GsLease $H $Id
  if ($null -eq $l -or $l['state'] -cne $State -or ($Code -and @($l['reasons'])[0]['code'] -cne $Code)) { $P.Add("$What is not $State$(if ($Code) { " with $Code" }). Found: $(Format-GsLease $l)") }
}
function Add-GsNoNoteProblem($P, $H) { $f = Get-GsNotePath $H; if (Test-Path -LiteralPath $f) { $P.Add("A note of a failed setup was left: $(Format-GsText ([IO.File]::ReadAllText($f)))") } }

# ---- The leases that hold the host or wait for it ----------------------------------------------------------------------
# One lease of the Windows host, as `create` writes it: `ready` or `pending`, with a GPU when it has one. **A `ready` one
# MUST expire before a lease the run places, which has an hour from then**: the project's stable alias follows the lease
# that expires last and copies its alias file (docs/state.md, "A project's stable alias"), and a seeded lease has none,
# so the run would log `place alias failed`.
function New-GsLease([string]$Id, [string]$State, [string]$Gpu) {
  $r = [ordered]@{ id = $Id; project = 'agentspace'; state = $State; platform = 'windows/amd64'; profile = 'agent-windows'; size = 'xl'; ttl_seconds = 3600; created_at = '2026-12-25T00:00:00Z' }
  if ($Gpu) { $r['gpu'] = $Gpu }
  if ($State -ceq 'ready') { $r['expires_at'] = [DateTime]::UtcNow.AddMinutes(30).ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture); $r['ssh'] = [ordered]@{ host_alias = "agentspace-agentspace-$($Id.Substring(0, 8))"; user = 'agent' } }
  $r['driver'] = 'ec2'
  $r
}
# The IDs that the files loading this one give their leases.
$script:idHolds = '1a2b3c4d-0000-4000-8000-000000000001'
$script:idWaits = '2a2b3c4d-0000-4000-8000-000000000002'
$script:idPlain = '3a2b3c4d-0000-4000-8000-000000000003'
# One lease's record after the run, by its ID.
function Get-GsLease($H, [string]$Id) { @(Read-HpLeases $H | Where-Object { $_['id'] -ceq $Id })[0] }

# ---- What a quick start needs ----------------------------------------------------------------------------------------
# A first run, a full one, records full_run_at and the fingerprint, so that the next run is a quick start.
function Invoke-GsFullRun($P, $H, $S) {
  Initialize-GsHome $H
  Set-GsScenario $H $S
  $r = Invoke-GsProvision $H $S
  $text = if (Test-Path -LiteralPath (Get-HpHostsFile $H)) { [IO.File]::ReadAllText((Get-HpHostsFile $H)) } else { '' }
  if ($r.TimedOut -or $r.ExitCode -ne 0 -or $text -cnotmatch '"full_run_at":"[^"]*","fingerprint":\{') { $P.Add("The first run, a full run, did not leave what a quick start needs. Found: exit $($r.ExitCode), $(Format-GsLog (Get-GsLog $H).Lines)"); return $false }
  $true
}
