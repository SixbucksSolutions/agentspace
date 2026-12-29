#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Tests box/windows/agentspace-dcv.ps1 (E1.15-T01-S06, #0549; D206 V1 to V3, N2, N5 and P4; D208 S4 and S5),
# written from docs/operator.md, "The desktop's viewer (DCV)" and "The tests' seams". Every case asserts the
# exit code, the last line of stdout, which is the script's answer, and that no address was printed or logged.
# The `-Fetch` cases, those of an install that takes what was fetched, and Windows Installer's 3 seconds are
# E1.19-T01-S05's (#0650; D244 B5), and those of the desktop's size a project chooses E1.19-T02-S02's (#0653):
# the facts' keptSize is the text of the kept size's file, absent meaning no file.
#
# Terry's laptop has DCV's viewer and Tailscale installed, and no case MAY reach them, nor a service, a
# registry setting, a task, a firewall rule, a listener or msiexec of the machine it runs on. So every run
# sets both seams (operator.md, The tests' seams), AGENTSPACE_DCV_STATE, the state folder, and
# AGENTSPACE_DCV_FACTS, a JSON file with dcv, tailscale, netstat, msiexec, sha256 and host, or one alone to be
# refused; test-agentspace-guard.ps1 alone runs the script with neither.
#
# The stand-ins, all in the case's own folder:
# - host.ps1 defines every function that touches Windows, over host.json: the services, the settings, the
#   recovery, the task, the firewall rules, what is installed, the devices and the disk. Its start of the
#   server listens where the settings say at that moment, or on every address when they say nothing, as DCV
#   does, into netstat.txt, and keeps every listener there ever was in listened.txt. acts.txt holds each
#   change in order. In host.json, stop_hangs makes sc.exe's stop give no answer, stop_fails makes a stop do
#   nothing, stop_reads is how many looks a stop takes, and end_fails is how an end fails. comes_back is after
#   how many looks Windows starts an ended server again, as its recovery does, and coming the same for one that
#   crashed before the run; it reads StartPending for one look, in which a stop is refused, and is then sound
#   unless hangs_again. manual_fails and rule_fails make that step throw.
# - dcv\dcv.cmd, tailscale.cmd, netstat.cmd and msiexec.cmd record their arguments in <name>-calls.txt and
#   print files of the case. msiexec.cmd puts host-after.json and installs\ in place as what it installs. While
#   listed.txt is there an install exits 1603, as over a DCV that has lost its service; /x takes it away, puts
#   host-removed.json in place, and exits with msi-remove.txt's codes, one a call.
#
# The error mode: a file named .exe that is no program can put a dialog on the screen when it is started
# (conformance.md, on 0x8001). The one case that starts such a file MUST OR 0x8001 into this process's mode
# first and put the mode back after, and no other case MAY start one.
#
# The cases run side by side: with neither -Only nor -Shard, this file starts itself once for each part, each
# in a throwaway home of its own, prints their lines and counts them together. A case therefore MUST NOT need
# another. With -Only, all is one process.
#
# A case whose name carries [W-NAME] is meant to fail on that plant. A plant proof gives a planted copy under
# target\s06\planted-* as -ScriptDir, and -Only for the case. The script's folder is -ScriptDir (default:
# box/windows beside this folder).
param([string]$ScriptDir = '', [string]$Only = '', [ValidateRange(0, 6)][int]$Shard = 0)

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only
$shardCount = 6

if ($Only -eq '' -and $Shard -eq 0) {
  $parts = @(foreach ($n in 1..$shardCount) {
    $psi = [Diagnostics.ProcessStartInfo]::new($script:WtPwsh)
    foreach ($a in @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath, '-Shard', [string]$n)) { $psi.ArgumentList.Add($a) }
    if ($ScriptDir -ne '') { $psi.ArgumentList.Add('-ScriptDir'); $psi.ArgumentList.Add((Resolve-WtScriptDir $ScriptDir)) }
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    # A stdin of its own, at its end: one shared with this process can hold every program the part starts.
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $p = [Diagnostics.Process]::Start($psi)
    $p.StandardInput.Close()
    [pscustomobject]@{ Number = $n; Process = $p; Out = $p.StandardOutput.ReadToEndAsync(); Err = $p.StandardError.ReadToEndAsync() }
  })
  foreach ($part in $parts) {
    $why = ''
    # Longer than any part takes on a loaded laptop. Only a process started above, and its children, is stopped.
    if (-not $part.Process.WaitForExit(1200000)) { $why = 'It did not end in 20 minutes'; $part.Process.Kill($true) }
    [void]$part.Out.Wait(10000)
    $counted = 0
    $summary = ''
    foreach ($line in @(Get-WtLines -Text $(if ($part.Out.IsCompleted) { $part.Out.Result } else { '' }))) {
      if ($line -cmatch '^(PASS|FAIL|SKIPPED) ') { $global:ConformanceCounts[$Matches[1]]++; $counted++; Write-Host $line }
      elseif ($line -cmatch '^(\d+) passed, (\d+) failed, (\d+) skipped$') { $summary = $line; if ([int]$Matches[1] + [int]$Matches[2] + [int]$Matches[3] -ne $counted) { $why = 'Its summary is not its lines: ' + $line } }
      else { Write-Host (ConvertTo-ConformanceMasked $line) }
    }
    if ($why -eq '' -and $summary -eq '') { $why = 'It ended with no summary, exit ' + $part.Process.ExitCode }
    if ($why -ne '') {
      if ($part.Err.IsCompleted) { $why += '. stderr: ' + (ConvertTo-ConformanceMasked ([string]$part.Err.Result)) }
      Write-ConformanceResult -Name ('Part {0} of this file ran to its end' -f $part.Number) -Status FAIL -Reason $why
    }
  }
  Exit-ConformanceRun
}

# A case of this file: Test-WtCase's, run when it is this part's. Every part counts the same cases in the same
# order, so each case is one part's alone.
$script:WtCaseNumber = 0
function Test-WtDcvCase {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][scriptblock]$Body)
  $script:WtCaseNumber++
  if ($Shard -gt 0 -and ($script:WtCaseNumber % $shardCount) -ne ($Shard - 1)) { return }
  Test-WtCase -Name $Name -Body $Body
}

$scriptName = 'agentspace-dcv'
$scriptPath = Join-Path (Resolve-WtScriptDir $ScriptDir) ($scriptName + '.ps1')
$testHome = New-WtHome
$bootUnix = (Get-WtUnixNow) - 3600
$gib = [long]1073741824
$l4Device = 'PCI\VEN_10DE&DEV_27B8&SUBSYS_00000000&REV_A1\0&00000000&0&0000'
$amdDevice = 'PCI\VEN_1002&DEV_0000&SUBSYS_00000000&REV_A1\0&00000000&0&0000'
$tail = '100.64.0.1'
$tailNew = '100.127.255.254'
$tcp = 'connectivity\web-listen-endpoints'
$udp = 'connectivity\quic-listen-endpoints'
$pinned = 'DCV 2026.0-26285'
$both = 'loopback and the Tailscale address'
$alone = 'loopback alone, since this host has no Tailscale address'
$passed = 'DCV check: passed; DCV runs with agent''s session, licensed by EC2, and listens on '
$wasRunning = 'the server was running already, and nothing was changed'
$there = "; $pinned was there already"
$noAddress = 'loopback; the viewer has no Tailscale address now, so a person reaches the desktop by the ssh tunnel'
$elsewhere = 'DCV listens on another address (listeners: 1); '
$staysDown = '; it stays down until the next -Start or -Install'
$noServer = 'DCV stop: done; no DCV server runs now; '
$bare = @{ installed = @(@{ Name = 'Amazon DCV Server'; Version = '26.0' }) }
$older = @{ driver_date = $bootUnix + 180 }
$olderCheck = '; the server is older than NVIDIA''s driver, so its own display can be at 25 Hz until DCV''s service or the host is restarted'
$ageUnknown = '; whether the server is older than NVIDIA''s driver is not known'
$olderLeft = '; the server is older than NVIDIA''s driver, and was left so, since '
$forDriver = 'the server was restarted for a newer NVIDIA driver, and no viewer was connected'

# operator.md's table of settings, but for the two lists of addresses, in the order they are written in: the one
# that asks for no password is the last.
$settingRows = [ordered]@{
  'connectivity\enable-quic-frontend' = @('DWord', 1)
  'connectivity\idle-timeout' = @('DWord', 0)
  'security\os-auto-lock' = @('DWord', 0)
  'session-management\create-session' = @('DWord', 1)
  'session-management\automatic-console-session\owner' = @('String', 'agent')
  'display\target-fps' = @('DWord', 60)
  'display\enable-client-resize' = @('DWord', 0)
  'display\console-session-default-layout' = @('String', '[{''w'':<1920>, ''h'':<1080>, ''x'':<0>, ''y'':<0>}]')
  'display\max-num-heads' = @('DWord', 1)
  'security\authentication' = @('String', 'none')
}
# SERVICE_FAILURE_ACTIONS as Windows keeps it for restart/5000/restart/5000/restart/10000 and reset= 86400.
$recoveryBytes = [Convert]::ToBase64String([byte[]](@(86400, 0, 0, 3, 20, 1, 5000, 1, 5000, 1, 10000) | ForEach-Object { [BitConverter]::GetBytes([int]$_) }))
$taskCommand = 'C:\Program Files\PowerShell\7\pwsh.exe'
$taskArguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File C:\ProgramData\agentspace\agentspace-dcv.ps1 -Start'

# The task as schtasks.exe gives it back, read on a GPU host on 2026-12-29 (#0672): each line ended by CR, CR and LF, the
# last by nothing, and Enabled there only while the task is off.
function Get-WtTaskXml {
  param([string]$Command = $taskCommand, [string]$Arguments = $taskArguments, [string]$Trigger = 'BootTrigger', [switch]$Off)
  $enabled = @(if ($Off) { '    <Enabled>false</Enabled>' })
  $lines = @('<?xml version="1.0" encoding="UTF-16"?>', '<Task version="1.3" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">', '  <RegistrationInfo>',
    '    <URI>\agentspace\agentspace-dcv-start</URI>', '  </RegistrationInfo>', '  <Principals>', '    <Principal id="Author">', '      <UserId>S-1-5-18</UserId>', '      <RunLevel>HighestAvailable</RunLevel>',
    '    </Principal>', '  </Principals>', '  <Settings>', '    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>', '    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>') + $enabled + @(
    '    <ExecutionTimeLimit>PT10M</ExecutionTimeLimit>', '    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>', '    <IdleSettings>', '      <Duration>PT10M</Duration>', '      <WaitTimeout>PT1H</WaitTimeout>',
    '      <StopOnIdleEnd>true</StopOnIdleEnd>', '      <RestartOnIdle>false</RestartOnIdle>', '    </IdleSettings>', '    <UseUnifiedSchedulingEngine>true</UseUnifiedSchedulingEngine>', '  </Settings>', '  <Triggers>',
    "    <$Trigger />", '  </Triggers>', '  <Actions Context="Author">', '    <Exec>', "      <Command>$Command</Command>", "      <Arguments>$Arguments</Arguments>", '    </Exec>', '  </Actions>', '</Task>')
  return $lines -join "`r`r`n"
}

function Get-WtEndpoints { param([string[]]$Addresses) return '[' + (@($Addresses | ForEach-Object { "'${_}:8443'" }) -join ', ') + ']' }

# netstat's list: other programs' lines, a connection of DCV's own, and DCV's listeners, each 'TCP address' or
# 'UDP address'.
function Get-WtNetstat {
  param([AllowEmptyCollection()][string[]]$Listeners = @())
  $lines = @('', 'Aktive Verbindungen', '', '  Proto  Lokale Adresse  Remoteadresse  Status  PID', '  TCP    0.0.0.0:135            0.0.0.0:0              ABHOEREN       500', '  TCP    [::]:445               [::]:0                 ABHOEREN       4',
    ('  TCP    {0}:8443        100.64.0.9:50000       HERGESTELLT     4000' -f $tail), '  UDP    0.0.0.0:123            *:*                                    500')
  foreach ($one in $Listeners) {
    $p, $a = $one -split ' '
    if ($p -ceq 'TCP') { $lines += "  TCP    $a         $(if ($a.StartsWith('[')) { '[::]:0' } else { '0.0.0.0:0' })              ABHOEREN       4000" } else { $lines += "  UDP    $a         *:*                                    4001" }
  }
  return ($lines -join "`r`n") + "`r`n"
}
function Get-WtListeners { param([string[]]$Addresses) return @(foreach ($a in $Addresses) { "TCP ${a}:8443"; "UDP ${a}:8443" }) }

# DCV's answer about its session, with every member that a g6 gave on 2026-12-29 (#0672), in its order.
function Get-WtDescribe {
  param([hashtable]$Change = @{}, [hashtable]$License = @{})
  $one = [ordered]@{ product = 'dcv'; status = 'licensed'; 'check-timestamp' = '2026-12-29T20:12:29.126367Z'; 'expiration-date' = '' }
  foreach ($k in $License.Keys) { $one[$k] = $License[$k] }
  $d = [ordered]@{
    id = 'console'; owner = 'agent'; user = 'SYSTEM'; 'num-of-connections' = 0; 'creation-time' = '2026-12-29T20:12:28.967167Z'; 'last-disconnection-time' = ''
    licenses = @($one); 'licensing-mode' = 'EC2'; 'storage-root' = ''; type = 'console'; status = 'running'; 'win-session-id' = 1
    'display-layout' = @([ordered]@{ width = 1920; height = 1080; x = 0; y = 0 }); 'enable-pdf-print' = $true
  }
  foreach ($k in $Change.Keys) { if ($null -eq $Change[$k]) { $d.Remove($k) } else { $d[$k] = $Change[$k] } }
  return ConvertTo-Json -InputObject $d -Depth 6
}

# What dcv.exe version prints: a blank line first, and the version on the second.
function Get-WtVersionText { param([string]$Version) return "`r`n$Version`r`nCopyright (C) 2010-2026 NICE s.r.l.`r`nAll rights reserved.`r`n`r`nThis product is protected by copyright and`r`nlicenses restricting use, copying, distribution, and decompilation.`r`n`r`n" }

# What stands in for Windows. A function of the script's that is not here fails the run by its name.
$hostText = @'
$standFolder = $PSScriptRoot
function Read-AgentspaceHostState { return (Get-Content -LiteralPath (Join-Path $standFolder 'host.json') -Raw | ConvertFrom-Json -AsHashtable) }
function Save-AgentspaceHostState($State, [string]$Act) {
  [IO.File]::WriteAllText((Join-Path $standFolder 'host.json'), (ConvertTo-Json -InputObject $State -Depth 8))
  [IO.File]::AppendAllText((Join-Path $standFolder 'acts.txt'), $Act + "`n")
}
function Get-AgentspaceHostDevices {
  $s = Read-AgentspaceHostState
  if ($s.devices_late -gt 0) { $s.devices_late--; Save-AgentspaceHostState $s 'devices asked too early'; return @() }
  return @($s.devices)
}
function Get-AgentspaceHostBoot { return [long](Read-AgentspaceHostState).boot }
function Get-AgentspaceHostFreeBytes { return [long](Read-AgentspaceHostState).free_bytes }
function Get-AgentspaceHostService([string]$Name) {
  $s = Read-AgentspaceHostState
  if ($Name -ceq 'dcvserver' -and $null -ne $s.services.dcvserver -and $s.services.dcvserver.State -ceq 'StopPending') {
    if (--$s.stop_reads -le 0) { $s.services.dcvserver.State = 'Stopped' }
    [IO.File]::WriteAllText((Join-Path $standFolder 'host.json'), (ConvertTo-Json -InputObject $s -Depth 8))
  } elseif ($Name -ceq 'dcvserver' -and $null -ne $s.services.dcvserver -and $s.services.dcvserver.State -ceq 'StartPending') {
    $s.services.dcvserver.State = 'Running'
    if (-not $s.hangs_again) { $s.stop_hangs = $false; $s.stop_fails = $false }
    Set-AgentspaceHostListeners $s
    Save-AgentspaceHostState $s 'recovered'
  } elseif ($Name -ceq 'dcvserver' -and $null -ne $s.services.dcvserver -and $s.services.dcvserver.State -ceq 'Stopped' -and $s.coming -gt 0) {
    if (--$s.coming -le 0) { $s.services.dcvserver.State = 'StartPending' }
    [IO.File]::WriteAllText((Join-Path $standFolder 'host.json'), (ConvertTo-Json -InputObject $s -Depth 8))
  }
  return $s.services[$Name]
}
function Get-AgentspaceHostDriver {
  $s = Read-AgentspaceHostState
  if ($s.driver_date -ceq 'throws') { throw 'Windows gave no answer' }
  if ($null -eq $s.driver_date) { return $null }
  return @{ InstalledAt = [long]$s.driver_date; Works = [bool]$s.driver_works }
}
# A service that is stopped has no process.
function Get-AgentspaceHostServerStarted { $s = Read-AgentspaceHostState; if ($s.services.dcvserver.State -ceq 'Stopped') { return $null }; return $s.server_started }
function Stop-AgentspaceHostServerProcess {
  $s = Read-AgentspaceHostState
  if ($null -eq $s.end_fails) { $s.services.dcvserver.State = 'Stopped'; $s.coming = $s.comes_back }
  Set-AgentspaceHostListeners $s
  Save-AgentspaceHostState $s 'end'
  if ($s.end_fails -ceq 'throws') { throw 'Access is denied' }
}
function Set-AgentspaceHostListeners($State) {
  $rows = @()
  if ($State.services.dcvserver.State -ceq 'Running') {
    foreach ($pair in @(@('TCP', 'connectivity\web-listen-endpoints'), @('UDP', 'connectivity\quic-listen-endpoints'))) {
      $said = $State.settings[$pair[1]]
      $where = @('0.0.0.0:8443', '[::]:8443')
      if ($null -ne $said) { $where = @([regex]::Matches($said[1], "'([^']+)'") | ForEach-Object { $_.Groups[1].Value }) }
      foreach ($one in $where) { $rows += ($pair[0] + ' ' + $one) }
    }
    $rows += @($State.extra_listeners)
  }
  $text = "  TCP    0.0.0.0:135   0.0.0.0:0   LISTENING   500`r`n"
  foreach ($row in $rows) {
    $p, $a = $row -split ' '
    if ($p -ceq 'TCP') { $text += "  TCP    $a   $(if ($a.StartsWith('[')) { '[::]:0' } else { '0.0.0.0:0' })   LISTENING   4000`r`n" } else { $text += "  UDP    $a   *:*   4001`r`n" }
    [IO.File]::AppendAllText((Join-Path $standFolder 'listened.txt'), $row + "`n")
  }
  [IO.File]::WriteAllText((Join-Path $standFolder 'netstat.txt'), $text)
}
function Start-AgentspaceHostServer {
  $s = Read-AgentspaceHostState
  $s.coming = 0
  if (-not $s.start_fails) { $s.services.dcvserver.State = 'Running'; $s.server_started = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() }
  Set-AgentspaceHostListeners $s
  Save-AgentspaceHostState $s 'start'
}
function Stop-AgentspaceHostServer {
  $s = Read-AgentspaceHostState
  if ($s.services.dcvserver.State -ceq 'StartPending') { Save-AgentspaceHostState $s 'stop refused'; return }
  if ($s.stop_reads -gt 0) { $s.services.dcvserver.State = 'StopPending' } elseif (-not $s.stop_fails -and -not $s.stop_hangs) { $s.services.dcvserver.State = 'Stopped' }
  Set-AgentspaceHostListeners $s
  Save-AgentspaceHostState $s 'stop'
  if ($s.stop_hangs) { throw 'sc.exe stop gave no answer in 3 seconds' }
}
function Get-AgentspaceHostRecovery {
  $s = Read-AgentspaceHostState
  $bytes = $null
  if ($null -ne $s.recovery) { $bytes = [Convert]::FromBase64String($s.recovery) }
  return @{ Actions = $bytes; Flag = $s.recovery_flag }
}
function Set-AgentspaceHostRecovery { $s = Read-AgentspaceHostState; $s.recovery = '@RECOVERY@'; $s.recovery_flag = 1; Save-AgentspaceHostState $s 'recovery' }
function Set-AgentspaceHostManualStart { $s = Read-AgentspaceHostState; if ($s.manual_fails) { throw 'Access is denied' }; $s.services.dcvserver.StartMode = 'Manual'; Save-AgentspaceHostState $s 'manual' }
function Get-AgentspaceHostSetting([string]$Key, [string]$Name) {
  $now = (Read-AgentspaceHostState).settings[$Key + '\' + $Name]
  if ($null -eq $now) { return $null }
  return @{ Kind = $now[0]; Value = $now[1] }
}
function Set-AgentspaceHostSetting([string]$Key, [string]$Name, [string]$Kind, $Value) {
  $s = Read-AgentspaceHostState
  $s.settings[$Key + '\' + $Name] = @($Kind, $Value)
  Save-AgentspaceHostState $s ('set ' + $Key + '\' + $Name)
}
function Get-AgentspaceHostInstalled { return @((Read-AgentspaceHostState).installed) }
function Get-AgentspaceHostTask { return [string](Read-AgentspaceHostState).task }
function Set-AgentspaceHostTask { $s = Read-AgentspaceHostState; $s.task = [IO.File]::ReadAllText((Join-Path $standFolder 'task.xml')); Save-AgentspaceHostState $s 'task' }
function Remove-AgentspaceHostFirewallRule {
  $s = Read-AgentspaceHostState
  if ($s.rule_fails) { throw 'Access is denied' }
  $n = [int]$s.rules
  if ($n -gt 0) { $s.rules = 0; Save-AgentspaceHostState $s 'rule removed' }
  return $n
}
function Get-AgentspaceHostDcvProcesses { return @(4000, 4001) }
function Get-AgentspaceHostKeptSize {
  $facts = Get-Content -LiteralPath (Join-Path $standFolder 'facts.json') -Raw | ConvertFrom-Json -AsHashtable
  if ($facts.ContainsKey('keptSize')) { return [string]$facts.keptSize }
  return $null
}
function Test-AgentspaceHostInstallerBusy { return [bool](Read-AgentspaceHostState).installer_busy }
function Save-AgentspaceHostPackage([string]$Url, [string]$PackagePath) {
  [IO.File]::AppendAllText((Join-Path $standFolder 'downloads.txt'), $Url + "`n")
  [IO.File]::AppendAllText((Join-Path $standFolder 'download-paths.txt'), $PackagePath + "`n")
  $s = Read-AgentspaceHostState
  if ($s.downloads_fail -gt 0) {
    $s.downloads_fail--
    Save-AgentspaceHostState $s 'download failed'
    [IO.File]::WriteAllText($PackagePath, 'half')
    throw 'the link at 192.0.2.7:443 or [2001:db8::7] did not answer'
  }
  [IO.File]::Copy((Join-Path $standFolder 'package.msi'), $PackagePath, $true)
}
'@.Replace('@RECOVERY@', $recoveryBytes)

# Every stand-in program: its call is recorded, and <name>-hang.txt makes every call hang, <name>-hang-once.txt
# one, and <name>-once.txt makes one exit with the number it holds and print nothing.
function Get-WtCmd {
  param([string]$Name, [string]$Body)
  return "@echo off`r`n>>`"%~dp0$Name-calls.txt`" echo [%*]`r`n" +
    "if exist `"%~dp0$Name-hang-once.txt`" (del `"%~dp0$Name-hang-once.txt`" & ping -n 90 127.0.0.1 >nul)`r`n" +
    "if exist `"%~dp0$Name-hang.txt`" set /p HANG=<`"%~dp0$Name-hang.txt`"`r`n" +
    "if exist `"%~dp0$Name-hang.txt`" ping -n 90 -w %HANG% 127.0.0.1 >nul`r`n" +
    "if exist `"%~dp0$Name-once.txt`" (set /p CODE=<`"%~dp0$Name-once.txt`" & del `"%~dp0$Name-once.txt`" & goto end)`r`n" +
    "set CODE=0`r`n" + $Body + ":end`r`nexit /b %CODE%`r`n"
}
$dcvCmd = Get-WtCmd 'dcv' ("if exist `"%~dp0mode.ps1`" `"%WT_PWSH%`" -NoProfile -NonInteractive -File `"%~dp0mode.ps1`"`r`n" +
  "if `"%~1`"==`"version`" (type `"%~dp0version.txt`" & goto end)`r`n" +
  "if exist `"%~dp0noise.txt`" type `"%~dp0noise.txt`" 1>&2`r`n" +
  "type `"%~dp0describe.json`"`r`n" +
  "if exist `"%~dp0dcv-exit.txt`" set /p CODE=<`"%~dp0dcv-exit.txt`"`r`n")
# status.json and ip.txt are each the next answer; the -2, -3 and -4 files follow in turn.
$tailscaleCmd = Get-WtCmd 'tailscale' ("set WHAT=status.json`r`nset MORE=status`r`nset EXT=json`r`n" +
  "if `"%~1`"==`"ip`" (set WHAT=ip.txt& set MORE=ip& set EXT=txt)`r`n" +
  "if not exist `"%~dp0%WHAT%`" (set CODE=1& goto end)`r`n" +
  "type `"%~dp0%WHAT%`"`r`n" +
  "if exist `"%~dp0%MORE%-2.%EXT%`" move /y `"%~dp0%MORE%-2.%EXT%`" `"%~dp0%WHAT%`" >nul`r`n" +
  "if exist `"%~dp0%MORE%-3.%EXT%`" move /y `"%~dp0%MORE%-3.%EXT%`" `"%~dp0%MORE%-2.%EXT%`" >nul`r`n" +
  "if exist `"%~dp0%MORE%-4.%EXT%`" move /y `"%~dp0%MORE%-4.%EXT%`" `"%~dp0%MORE%-3.%EXT%`" >nul`r`n")
$netstatCmd = Get-WtCmd 'netstat' "type `"%~dp0netstat.txt`"`r`n"
# msi-exit.txt holds its exit code; with msi-exit-2.txt there, that call installs nothing and the next one has that.
$msiexecCmd = Get-WtCmd 'msiexec' ("if not `"%~1`"==`"/x`" goto install`r`n" +
  "if exist `"%~dp0msi-remove.txt`" set /p CODE=<`"%~dp0msi-remove.txt`"`r`n" +
  "if exist `"%~dp0msi-remove-2.txt`" (move /y `"%~dp0msi-remove-2.txt`" `"%~dp0msi-remove.txt`" >nul & goto end)`r`n" +
  "if `"%CODE%`"==`"1618`" goto end`r`nif `"%CODE%`"==`"1603`" goto end`r`n" +
  "del `"%~dp0listed.txt`"`r`ncopy /y `"%~dp0host-removed.json`" `"%~dp0host.json`" >nul`r`ngoto end`r`n" +
  ":install`r`nif exist `"%~dp0listed.txt`" (set CODE=1603& goto end)`r`n" +
  "if exist `"%~2`" >>`"%~dp0msi-saw.txt`" echo package`r`n" +
  "copy /y `"%~dp0host.json`" `"%~dp0host-before-msi.json`" >nul`r`n" +
  "if exist `"%~dp0slow.txt`" (del `"%~dp0slow.txt`" & ping -n 4 127.0.0.1 >nul)`r`n" +
  "set /p CODE=<`"%~dp0msi-exit.txt`"`r`n" +
  "if exist `"%~dp0msi-exit-2.txt`" (move /y `"%~dp0msi-exit-2.txt`" `"%~dp0msi-exit.txt`" >nul & goto end)`r`n" +
  ":hold`r`n" +
  "if exist `"%~dp0hold.txt`" (ping -n 2 127.0.0.1 >nul & goto hold)`r`n" +
  "if exist `"%~dp0child.cmd`" start `"`" /b /d `"%~dp0.`" cmd /d /c `"%~dp0child.cmd`"`r`n" +
  "if exist `"%~dp0host-after.json`" copy /y `"%~dp0host-after.json`" `"%~dp0host.json`" >nul`r`n" +
  "if exist `"%~dp0installs`" copy /y `"%~dp0installs\*`" `"%~dp0dcv`" >nul`r`n")

# A case. By default all is right on it: DCV installed, set, running and licensed, and Tailscale joined with an
# address. -Fresh is a host with no DCV, on which msiexec installs it, with the server Manual, stopped and
# with none of the settings, the owner that msiexec was given among them, and with DCV's own firewall rule, as was seen live. The server is younger than NVIDIA's driver. $Tail is Tailscale's address, '' for one with none to give.
function New-WtDcv {
  param([switch]$Fresh, [switch]$Stopped, [switch]$NoTailscale, [string]$Tail = $tail, [string]$State = 'Running', [hashtable]$Change = @{}, [hashtable]$Settings = @{}, [AllowNull()][string]$Describe = $null, [string]$Version = "Amazon DCV 2026.0 (r26285)", [int]$MsiExit = 0, [switch]$NoState, $Kept = $null)
  $dir = New-WtCase -TestHome $testHome
  $c = [pscustomobject]@{ Dir = $dir; State = Join-Path $dir 'state'; Dcv = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'dcv'); FactsPath = Join-Path $dir 'facts.json'; Facts = $null }
  if (-not $NoState) { [void](New-WtFolder -TestHome $testHome -Path $c.State) }
  $addresses = @('127.0.0.1')
  if (-not $NoTailscale -and $Tail -ne '' -and $State -ceq 'Running') { $addresses += $Tail }
  $set = [ordered]@{}
  foreach ($k in $settingRows.Keys) { $set[$k] = $settingRows[$k] }
  $set[$tcp] = @('String', (Get-WtEndpoints $addresses))
  $set[$udp] = @('String', (Get-WtEndpoints $addresses))
  foreach ($k in $Settings.Keys) { if ($null -eq $Settings[$k]) { $set.Remove($k) } else { $set[$k] = $Settings[$k] } }
  # DCV's own entry and one of its two driver packages, by the names and in the forms a GPU host lists them.
  $listedNow = @([ordered]@{ Key = 'Another'; Name = 'Another program'; Version = '1.26285' },
    [ordered]@{ Key = ('EB0F' + '0' * 36); Name = 'Windows Driver Package - Amazon DCVVideoMiniport (07/31/2025 1.0.0.0)'; Version = '07/31/2025 1.0.0.0' },
    [ordered]@{ Key = '{0A1B2C3D-1111-2222-3333-0123456789AB}'; Name = 'Amazon DCV Server'; Version = '26.0.26285.0' })
  $right = [ordered]@{
    boot = $bootUnix; devices = @($l4Device); free_bytes = 20 * $gib
    services = [ordered]@{ dcvserver = [ordered]@{ State = $(if ($Stopped) { 'Stopped' } else { 'Running' }); StartMode = 'Manual' } }
    settings = $set; recovery = $recoveryBytes; recovery_flag = 1; task = (Get-WtTaskXml); rules = 0
    installed = $listedNow; extra_listeners = @(); installer_busy = $false
    driver_date = $bootUnix + 60; driver_works = $true; server_started = $bootUnix + 120
  }
  if (-not $NoTailscale) { $right.services['Tailscale'] = [ordered]@{ State = 'Running'; StartMode = 'Automatic' } }
  if ($Describe -eq '') { $Describe = Get-WtDescribe }
  $programs = $(if ($Fresh) { New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'installs') } else { $c.Dcv })
  Write-WtText -TestHome $testHome -Path (Join-Path $programs 'dcv.cmd') -Text $dcvCmd
  Write-WtText -TestHome $testHome -Path (Join-Path $programs 'describe.json') -Text $Describe
  Write-WtText -TestHome $testHome -Path (Join-Path $programs 'version.txt') -Text (Get-WtVersionText $Version)
  if ($Fresh) {
    $after = [ordered]@{}
    foreach ($k in $right.Keys) { $after[$k] = $right[$k] }
    $after.services = [ordered]@{ dcvserver = [ordered]@{ State = 'Stopped'; StartMode = 'Manual' } }
    if (-not $NoTailscale) { $after.services['Tailscale'] = $right.services['Tailscale'] }
    $after.settings = [ordered]@{}; $after.rules = 1
    $after.recovery = $null; $after.recovery_flag = $null; $after.task = ''
    foreach ($k in $Change.Keys) { $after[$k] = $Change[$k] }
    Write-WtJson -TestHome $testHome -Path (Join-Path $dir 'host-after.json') -Object $after
    $right.services.Remove('dcvserver'); $right.settings = [ordered]@{}; $right.recovery = $null; $right.recovery_flag = $null; $right.task = ''; $right.installed = @()
  }
  foreach ($k in $Change.Keys) { $right[$k] = $Change[$k] }
  Write-WtJson -TestHome $testHome -Path (Join-Path $dir 'host.json') -Object $right
  Write-WtText -TestHome $testHome -Path (Join-Path $dir 'netstat.txt') -Text (Get-WtNetstat $(if ($Fresh -or $Stopped) { @() } else { Get-WtListeners $addresses }))
  Write-WtText -TestHome $testHome -Path (Join-Path $dir 'host.ps1') -Text $hostText
  Write-WtText -TestHome $testHome -Path (Join-Path $dir 'task.xml') -Text (Get-WtTaskXml)
  Write-WtText -TestHome $testHome -Path (Join-Path $dir 'netstat.cmd') -Text $netstatCmd
  Write-WtText -TestHome $testHome -Path (Join-Path $dir 'msiexec.cmd') -Text $msiexecCmd
  Write-WtText -TestHome $testHome -Path (Join-Path $dir 'msi-exit.txt') -Text "$MsiExit`r`n"
  Write-WtText -TestHome $testHome -Path (Join-Path $dir 'package.msi') -Text 'The stand-in for the package.'
  if (-not $NoTailscale) {
    Write-WtText -TestHome $testHome -Path (Join-Path $dir 'tailscale.cmd') -Text $tailscaleCmd
    Set-WtStatus -Case $c -State $State
    if ($Tail -ne '') { Write-WtText -TestHome $testHome -Path (Join-Path $dir 'ip.txt') -Text ($Tail + "`r`n") }
  }
  $c.Facts = [ordered]@{ dcv = (Join-Path $c.Dcv 'dcv.cmd'); tailscale = (Join-Path $dir 'tailscale.cmd'); netstat = (Join-Path $dir 'netstat.cmd'); msiexec = (Join-Path $dir 'msiexec.cmd'); host = (Join-Path $dir 'host.ps1'); sha256 = $script:WtPackageHash }
  if ($null -ne $Kept) { $c.Facts['keptSize'] = [string]$Kept }
  Write-WtJson -TestHome $testHome -Path $c.FactsPath -Object $c.Facts
  return $c
}

function Set-WtFile { param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][AllowEmptyString()][string]$Text) Write-WtText -TestHome $testHome -Path (Join-Path $Case.Dir $Name) -Text $Text }
function Set-WtStatus {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$State, [string]$Name = 'status.json', [bool]$Key = $true)
  $s = [ordered]@{ Version = '1.90.0'; BackendState = $State }
  if ($Key) { $s['HaveNodeKey'] = $true }
  Set-WtFile -Case $Case -Name $Name -Text (ConvertTo-Json -InputObject $s)
}
function Get-WtHostState { param([Parameter(Mandatory)]$Case) return (Get-Content -LiteralPath (Join-Path $Case.Dir 'host.json') -Raw | ConvertFrom-Json -AsHashtable) }
function Set-WtHostState { param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)]$State) Write-WtJson -TestHome $testHome -Path (Join-Path $Case.Dir 'host.json') -Object $State }

# The server started by Windows itself, at a boot or by its recovery, over whatever the settings hold now.
function Start-WtServer {
  param([Parameter(Mandatory)]$Case)
  [void](Assert-ConformancePath -ConformanceHome $testHome -Path (Join-Path $Case.Dir 'host.json'))
  & { . (Join-Path $Case.Dir 'host.ps1'); Start-AgentspaceHostServer }
}

# PowerShell's telemetry is off in every child: with a home that has never had a PowerShell, as each throwaway
# home is, starts made at the same time wait for one another in it, seen at up to 115 seconds against 1.
function Get-WtSeam { param([Parameter(Mandatory)]$Case) return @{ AGENTSPACE_DCV_STATE = $Case.State; AGENTSPACE_DCV_FACTS = $Case.FactsPath; WT_PWSH = $script:WtPwsh; POWERSHELL_TELEMETRY_OPTOUT = '1' } }
function Invoke-WtDcv {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][AllowEmptyCollection()][string[]]$Arguments)
  return Invoke-WtScript -TestHome $testHome -ScriptPath $scriptPath -Seam (Get-WtSeam -Case $Case) -Arguments $Arguments -TimeoutSeconds 300
}

# The same run, started and not waited for: its process and its two streams' reads.
function Start-WtDcv {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string[]]$Arguments)
  $psi = [Diagnostics.ProcessStartInfo]::new($script:WtPwsh)
  foreach ($a in @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $scriptPath) + $Arguments) { $psi.ArgumentList.Add($a) }
  $override = (Get-WtSeam -Case $Case) + @{ PATH = ($testHome.GuardBin + ';' + $env:PATH) }
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override $override
  foreach ($k in $childEnv.Keys) { if ($null -eq $childEnv[$k]) { [void]$psi.Environment.Remove($k) } else { $psi.Environment[$k] = [string]$childEnv[$k] } }
  $psi.WorkingDirectory = $testHome.UserProfile
  $psi.UseShellExecute = $false
  $psi.CreateNoWindow = $true
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  $psi.RedirectStandardInput = $true
  $p = [Diagnostics.Process]::Start($psi)
  $p.StandardInput.Close()
  return [pscustomobject]@{ Process = $p; Out = $p.StandardOutput.ReadToEndAsync(); Err = $p.StandardError.ReadToEndAsync() }
}

# Waits until a file is there, and fails when it does not come.
function Wait-WtFile {
  param([Parameter(Mandatory)][string]$Path, [int]$Seconds = 180)
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while (-not (Test-Path -LiteralPath $Path)) {
    Assert-Wt ($clock.Elapsed.TotalSeconds -lt $Seconds) ('{0} did not come in {1} seconds' -f (Split-Path -Leaf $Path), $Seconds)
    Start-Sleep -Milliseconds 100
  }
}

# The processes whose command line holds a text that only one case uses.
function Get-WtProcesses {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Holding)
  return @(Get-CimInstance -ClassName Win32_Process -Filter "Name = '$Name'" | Where-Object { $null -ne $_.CommandLine -and $_.CommandLine.Contains($Holding) })
}

# This process's error mode, read and set.
function Get-WtErrorModeType {
  if (-not ('WtDcv.ErrorMode' -as [type])) {
    Add-Type -Namespace WtDcv -Name ErrorMode -MemberDefinition '[System.Runtime.InteropServices.DllImport("kernel32.dll")] public static extern uint SetErrorMode(uint uMode); [System.Runtime.InteropServices.DllImport("kernel32.dll")] public static extern uint GetErrorMode();'
  }
  return ('WtDcv.ErrorMode' -as [type])
}

function Get-WtRecord {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$Name)
  $p = Join-Path $Case.Dir $Name
  if (-not (Test-Path -LiteralPath $p)) { return @() }
  return @(Get-WtLines -Text (Read-WtText -Path $p) | ForEach-Object { $_.Trim() })
}
function Get-WtDcvLog { param([Parameter(Mandatory)]$Case) return @(Get-WtRecord -Case $Case -Name 'state\dcv.log') }
function Assert-WtServerDown { param([Parameter(Mandatory)]$Case) Assert-WtEqual (Get-WtHostState -Case $Case).services.dcvserver.State 'Stopped' 'The server''s state' }
function Get-WtActs { param([Parameter(Mandatory)]$Case) return (@(Get-WtRecord -Case $Case -Name 'acts.txt') -join '|') }

# No address, of the host's or another, in a text: the script MUST NOT print or log one.
function Assert-WtNoAddress {
  param([Parameter(Mandatory)][AllowEmptyString()][string]$Text, [Parameter(Mandatory)][string]$What)
  Assert-Wt ($Text -notmatch '(?<![0-9.])[0-9]{1,3}(\.[0-9]{1,3}){3}(?![0-9])' -and $Text -notmatch '::') ($What + ' MUST hold no address')
}

# Runs the script and asserts its exit code, its last line whole and its stderr, empty unless given. Returns the run.
function Assert-WtDcvRun {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$Argument, [Parameter(Mandatory)][int]$Exit, [Parameter(Mandatory)][string]$Last, [string]$Stderr = '')
  $r = Invoke-WtDcv -Case $Case -Arguments @($Argument)
  $lines = @(Get-WtLines -Text $r.Stdout)
  $got = if ($lines.Count -gt 0) { $lines[-1] } else { '' }
  Assert-WtNoAddress -Text ($r.Stdout + $r.Stderr) -What 'The output'
  Assert-WtNoAddress -Text ((Get-WtDcvLog -Case $Case) -join "`n") -What 'dcv.log'
  Assert-Wt ($r.ExitCode -eq $Exit -and $got -ceq $Last) ("Expected exit {0} and the last line '{1}'. {2}" -f $Exit, $Last, (Format-WtRun $r))
  Assert-WtEqual $lines.Count 1 'stdout''s lines'
  Assert-WtEqual $r.Stderr.Trim() $Stderr 'stderr'
  return $r
}
function Assert-WtCheckFails { param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$Why) [void](Assert-WtDcvRun -Case $Case -Argument '-Check' -Exit 10 -Last ('DCV check: failed; ' + $Why)) }

# Every file of the case but the stand-ins' records of their calls: its path, its last write and a hash.
function Get-WtWhole {
  param([Parameter(Mandatory)]$Case)
  return (@(Get-ChildItem -LiteralPath $Case.Dir -Recurse -Force | Where-Object { $_.Name -notlike '*-calls.txt' } | Sort-Object FullName | ForEach-Object {
        # A folder's own last write moves with a call's record, so it is its name alone.
        if ($_.PSIsContainer) { $_.FullName } else { '{0} {1} {2}' -f $_.FullName, $_.LastWriteTimeUtc.Ticks, (Get-FileHash -LiteralPath $_.FullName).Hash }
      }) -join "`n")
}

# msiexec never ran, nothing was downloaded, and dcv-work is not there.
function Assert-WtNoInstall {
  param([Parameter(Mandatory)]$Case)
  Assert-WtEqual (@(Get-WtRecord -Case $Case -Name 'msiexec-calls.txt').Count) 0 'msiexec''s starts'
  Assert-WtEqual (@(Get-WtRecord -Case $Case -Name 'downloads.txt').Count) 0 'Downloads'
  Assert-WtNoWork -Case $Case
}
function Assert-WtNoWork { param([Parameter(Mandatory)]$Case) Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $Case.State 'dcv-work'))) 'dcv-work MUST be gone' }

# The marker of a restart still needed: one Unix time of this run, or not there.
function Assert-WtMarker {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][bool]$Present)
  $t = Read-WtUnixLine -Path (Join-Path $Case.State 'dcv-restart')
  if (-not $Present) { Assert-Wt ($null -eq $t) 'dcv-restart MUST NOT be there'; return }
  Assert-Wt ($null -ne $t) 'dcv-restart MUST be written'
  Assert-Wt ([math]::Abs($t - (Get-WtUnixNow)) -lt 300) 'dcv-restart MUST hold the time as Unix seconds'
}

# The addresses in DCV's settings, both lists, and every listener that DCV ever had.
function Assert-WtEndpoints { param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string[]]$Addresses) foreach ($k in @($tcp, $udp)) { Assert-WtEqual ((Get-WtHostState -Case $Case).settings[$k] -join ' ') ('String ' + (Get-WtEndpoints $Addresses)) $k } }
function Assert-WtListened { param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string[]]$Addresses) Assert-WtEqual ((Get-WtRecord -Case $Case -Name 'listened.txt' | Sort-Object -Unique) -join '|') ((Get-WtListeners $Addresses | Sort-Object) -join '|') 'Every listener there was' }

$setAll = (@($settingRows.Keys | ForEach-Object { "set $_" }) -join '|')
$setAddresses = "set $tcp|set $udp"

try {
  Assert-WtScriptExists -Path $scriptPath
  $realBefore = Get-WtRealMark
  $package = Assert-ConformancePath -ConformanceHome $testHome -Path (Join-Path $testHome.Root 'package.msi')
  Write-WtText -TestHome $testHome -Path $package -Text 'The stand-in for the package.'
  $script:WtPackageHash = (Get-FileHash -LiteralPath $package -Algorithm SHA256).Hash.ToLowerInvariant()

  # --- -Check -------------------------------------------------------------------------------------------------
  Test-WtDcvCase 'Check: No NVIDIA device passes in one line, whatever else is so, and asks nothing more' {
    $c = New-WtDcv -Fresh -Change @{ devices = @($amdDevice) }
    Set-WtFile $c 'state\dcv-restart' "$(Get-WtUnixNow)`n"
    [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last 'DCV check: passed; this host has no NVIDIA device')
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'tailscale-calls.txt').Count) 0 'tailscale.exe''s calls'
  }
  Test-WtDcvCase 'Check: All right passes, with a Tailscale address and with none, and asks each program as the page says' {
    $c = New-WtDcv
    [void](Assert-WtDcvRun -Case $c -Argument '-check' -Exit 0 -Last ($passed + $both))
    Assert-WtEqual ((Get-WtRecord -Case $c -Name 'dcv\dcv-calls.txt') -join '|') '[describe-session console --json]' 'dcv.exe''s calls'
    Assert-WtEqual ((Get-WtRecord -Case $c -Name 'tailscale-calls.txt') -join '|') '[status --json]|[ip -4]' 'tailscale.exe''s calls'
    Assert-WtEqual ((Get-WtRecord -Case $c -Name 'netstat-calls.txt') -join '|') '[-ano]' 'netstat.exe''s calls'
    [void](Assert-WtDcvRun -Case (New-WtDcv -NoTailscale) -Argument '-Check' -Exit 0 -Last ($passed + $alone))
  }
  Test-WtDcvCase 'Check [W-NOT-JOINED]: A Tailscale that has not joined, is turned off, or whose service is stopped is no address and no failure' {
    foreach ($state in @('NeedsLogin', 'NeedsMachineAuth', 'Stopped')) { [void](Assert-WtDcvRun -Case (New-WtDcv -State $state) -Argument '-Check' -Exit 0 -Last ($passed + $alone)) }
    $c = New-WtDcv -State 'NoState'
    Set-WtStatus -Case $c -State 'NoState' -Key $false
    [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $alone))
    $c = New-WtDcv -State 'x'
    Remove-WtFile -TestHome $testHome -Path (Join-Path $c.Dir 'status.json')
    $s = Get-WtHostState $c; $s.services.Tailscale.State = 'Stopped'; Set-WtHostState $c $s
    [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $alone))
  }
  Test-WtDcvCase 'Check [W-NOADDR-CHECK]: A Tailscale that has joined and gives no address passes, with loopback alone and with the address that went still in the settings, listened on or not, and the line says how the desktop is reached' {
    foreach ($state in @('Starting', 'NoState')) { [void](Assert-WtDcvRun -Case (New-WtDcv -State $state) -Argument '-Check' -Exit 0 -Last ($passed + $noAddress)) }
    [void](Assert-WtDcvRun -Case (New-WtDcv -Tail '') -Argument '-Check' -Exit 0 -Last ($passed + $noAddress))
    foreach ($addresses in @(@('127.0.0.1', $tail), @('127.0.0.1'))) {
      $c = New-WtDcv; Set-WtFile $c 'ip.txt' ''; Set-WtFile $c 'netstat.txt' (Get-WtNetstat (Get-WtListeners $addresses))
      [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $noAddress))
    }
  }
  Test-WtDcvCase 'Check [W-NOADDR-ELSEWHERE]: With no Tailscale address now, loopback MUST be listened on, and nothing but the address in the settings beside it, which MUST be one of Tailscale''s at DCV''s port in both lists' {
    $lists = 'the listen addresses in DCV''s settings are not the ones this host should have'
    $c = New-WtDcv; Set-WtFile $c 'ip.txt' ''; Set-WtFile $c 'netstat.txt' (Get-WtNetstat @('TCP 127.0.0.1:8443'))
    Assert-WtCheckFails $c 'DCV does not listen over UDP on loopback'
    $c = New-WtDcv; Set-WtFile $c 'ip.txt' ''; Set-WtFile $c 'netstat.txt' (Get-WtNetstat ((Get-WtListeners @('127.0.0.1', $tail)) + @('TCP 0.0.0.0:8443')))
    Assert-WtCheckFails $c 'DCV listens on another address (listeners: 1)'
    # Loopback alone in the settings: Tailscale's old address is then another one.
    $c = New-WtDcv -Tail ''; Set-WtFile $c 'netstat.txt' (Get-WtNetstat (Get-WtListeners @('127.0.0.1', $tail)))
    Assert-WtCheckFails $c 'DCV listens on another address (listeners: 2)'
    foreach ($bad in @('10.0.0.4', '100.63.255.255', '100.128.0.0')) {
      $list = @('String', (Get-WtEndpoints @('127.0.0.1', $bad)))
      $c = New-WtDcv -Tail '' -Settings @{ $tcp = $list; $udp = $list }
      Set-WtFile $c 'netstat.txt' (Get-WtNetstat (Get-WtListeners @('127.0.0.1', $bad)))
      Assert-WtCheckFails $c ('DCV listens on another address (listeners: 2); ' + $lists)
    }
    foreach ($bad in @($null, @('String', "['127.0.0.1:8443', '${tail}:8444']"), @('String', (Get-WtEndpoints @('127.0.0.1', $tail))))) { Assert-WtCheckFails (New-WtDcv -Tail '' -Settings @{ $udp = $bad }) $lists }
  }
  Test-WtDcvCase 'Check: A Tailscale that cannot be asked fails and says so' {
    $unknown = ', so where DCV should listen is not known'
    $c = New-WtDcv; Set-WtFile $c 'tailscale-once.txt' "3`r`n"
    Assert-WtCheckFails $c ('tailscale.exe status exited 3' + $unknown)
    foreach ($text in @('no JSON', '[]', '')) { $c = New-WtDcv; Set-WtFile $c 'status.json' $text; Assert-WtCheckFails $c ('the answer of tailscale.exe status could not be read' + $unknown) }
    $c = New-WtDcv; Set-WtFile $c 'status.json' '{}'; Assert-WtCheckFails $c ('tailscale.exe status gives no BackendState' + $unknown)
  }
  Test-WtDcvCase 'Check [W-RANGE]: An address that is not one of Tailscale''s is not taken' {
    foreach ($bad in @('100.63.255.255', '100.128.0.0', '192.0.2.1', '100.64.0.256', '100.64.0', 'fd7a::1')) {
      $c = New-WtDcv; Set-WtFile $c 'ip.txt' ($bad + "`r`n")
      Assert-WtCheckFails $c 'tailscale.exe gave an address that is not one of Tailscale''s, so where DCV should listen is not known'
    }
    [void](Assert-WtDcvRun -Case (New-WtDcv -Tail $tailNew) -Argument '-Check' -Exit 0 -Last ($passed + $both))
  }
  Test-WtDcvCase 'Check: DCV not installed, and a server that does not run, each fail, and dcv.exe is asked nothing' {
    Assert-WtCheckFails (New-WtDcv -Fresh) 'DCV is not installed'
    $c = New-WtDcv -Stopped
    Assert-WtCheckFails $c 'the DCV server is not running'
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'dcv\dcv-calls.txt').Count) 0 'dcv.exe''s calls'
  }
  Test-WtDcvCase 'Check: Another owner, another status and neither given each fail, by what DCV said' {
    # A real server says created for some tenths of a second after its start.
    Assert-WtCheckFails (New-WtDcv -Describe (Get-WtDescribe @{ owner = 'SYSTEM' })) 'the session''s owner is SYSTEM, not agent'
    Assert-WtCheckFails (New-WtDcv -Describe (Get-WtDescribe @{ status = 'created' })) 'the session''s status is created, not running'
    Assert-WtCheckFails (New-WtDcv -Describe (Get-WtDescribe @{ status = $null; owner = $null })) 'the session''s owner is nothing, not agent; the session''s status is nothing, not running'
  }
  Test-WtDcvCase 'Check [W-TRIAL]: Only a license by EC2 with no end passes; a trial or anything else fails and quotes DCV' {
    $say = { param($mode, $status, $ends) "the license is not EC2's: DCV says licensing-mode $mode, status $status, expiration-date $ends" }
    $ends = '2027-01-24T00:00:00Z'
    Assert-WtCheckFails (New-WtDcv -Describe (Get-WtDescribe @{ 'licensing-mode' = 'DEMO' } @{ status = 'LICENSED'; 'expiration-date' = $ends })) (& $say 'DEMO' 'LICENSED' $ends)
    Assert-WtCheckFails (New-WtDcv -Describe (Get-WtDescribe @{} @{ 'expiration-date' = $ends })) (& $say 'EC2' 'licensed' $ends)
    Assert-WtCheckFails (New-WtDcv -Describe (Get-WtDescribe @{ 'licensing-mode' = 'DEMO' })) (& $say 'DEMO' 'licensed' 'nothing')
    Assert-WtCheckFails (New-WtDcv -Describe (Get-WtDescribe @{} @{ status = 'unlicensed' })) (& $say 'EC2' 'unlicensed' 'nothing')
    Assert-WtCheckFails (New-WtDcv -Describe (Get-WtDescribe @{ 'licensing-mode' = $null; licenses = @() })) (& $say 'nothing' 'nothing' 'nothing')
    # Another product's license says nothing of DCV's, first in the list or last.
    $gl = [ordered]@{ product = 'dcv-gl'; status = 'unlicensed'; 'expiration-date' = 'x' }
    $own = [ordered]@{ product = 'dcv'; status = 'licensed'; 'expiration-date' = '' }
    foreach ($list in @(@($gl, $own), @($own, $gl))) { [void](Assert-WtDcvRun -Case (New-WtDcv -Describe (Get-WtDescribe @{ licenses = $list })) -Argument '-Check' -Exit 0 -Last ($passed + $both)) }
    Assert-WtCheckFails (New-WtDcv -Describe (Get-WtDescribe @{ licenses = @([ordered]@{ product = 'dcv-gl'; status = 'licensed'; 'expiration-date' = '' }) })) (& $say 'EC2' 'nothing' 'nothing')
    # AWS's page gives the status in capitals too.
    [void](Assert-WtDcvRun -Case (New-WtDcv -Describe (Get-WtDescribe @{} @{ status = 'LICENSED'; 'expiration-date' = $null })) -Argument '-Check' -Exit 0 -Last ($passed + $both))
  }
  Test-WtDcvCase 'Check: A dcv.exe that fails, cannot be read or says an address is a failure in words, with the address masked' {
    # As a real one does while its server is down: exit 1, nothing on stdout and its words on stderr.
    $c = New-WtDcv; Set-WtFile $c 'dcv\dcv-exit.txt' "1`r`n"; Set-WtFile $c 'dcv\describe.json' ''
    Set-WtFile $c 'dcv\noise.txt' "Could not describe session. Check the server is running and launch the dcv command as an administrator.`r`n"
    Assert-WtCheckFails $c 'dcv.exe describe-session exited 1, asked for the session console'
    Assert-WtCheckFails (New-WtDcv -Describe 'There is no session') 'the answer of dcv.exe describe-session could not be read, asked for the session console'
    Assert-WtCheckFails (New-WtDcv -Describe (Get-WtDescribe @{ owner = 'x at 198.51.100.4 and fd7a:115c::9' })) 'the session''s owner is x at <address> and <address>, not agent'
  }
  Test-WtDcvCase 'Check [W-THIRD]: A listener on any other address fails, by its count and never by its address' {
    foreach ($row in @(@('TCP 0.0.0.0:8443', 1), @('UDP 0.0.0.0:8443', 1), @('TCP [::]:8443', 1), @('TCP 10.0.0.4:8443,UDP 10.0.0.4:8443,TCP [::1]:8443', 3), @('UDP 10.0.0.4:50000', 1))) {
      $c = New-WtDcv; Set-WtFile $c 'netstat.txt' (Get-WtNetstat ((Get-WtListeners @('127.0.0.1', $tail)) + ($row[0] -split ',')))
      Assert-WtCheckFails $c ('DCV listens on another address (listeners: ' + $row[1] + ')')
    }
    # An address that is Tailscale's no longer is another address too.
    $c = New-WtDcv -State 'NeedsLogin'; Set-WtFile $c 'netstat.txt' (Get-WtNetstat (Get-WtListeners @('127.0.0.1', $tail)))
    Assert-WtCheckFails $c 'DCV listens on another address (listeners: 2)'
  }
  Test-WtDcvCase 'Check: A listener on another port of a right address fails' {
    $c = New-WtDcv; Set-WtFile $c 'netstat.txt' (Get-WtNetstat ((Get-WtListeners @('127.0.0.1', $tail)) + @('TCP 127.0.0.1:8444')))
    Assert-WtCheckFails $c 'DCV listens on another port (listeners: 1)'
  }
  Test-WtDcvCase 'Check [W-UDP]: TCP and UDP are both looked at, on loopback and on the Tailscale address' {
    foreach ($row in @(@('UDP 127.0.0.1:8443', 'UDP on loopback'), @("UDP ${tail}:8443", 'UDP on the Tailscale address'), @('TCP 127.0.0.1:8443', 'TCP on loopback'), @("TCP ${tail}:8443", 'TCP on the Tailscale address'))) {
      $c = New-WtDcv; Set-WtFile $c 'netstat.txt' (Get-WtNetstat (Get-WtListeners @('127.0.0.1', $tail) | Where-Object { $_ -cne $row[0] }))
      Assert-WtCheckFails $c ('DCV does not listen over ' + $row[1])
    }
  }
  Test-WtDcvCase 'Check: Another program''s listener at DCV''s port is not DCV''s, and a netstat that fails or lists nothing is no pass' {
    $c = New-WtDcv; Set-WtFile $c 'netstat.txt' ((Get-WtNetstat (Get-WtListeners @('127.0.0.1', $tail) | Select-Object -Skip 1)) + "  TCP    127.0.0.1:8443    0.0.0.0:0    LISTENING    500`r`n")
    Assert-WtCheckFails $c 'DCV does not listen over TCP on loopback'
    $unread = 'the answer of netstat.exe could not be read, so where DCV listens is not known'
    $c = New-WtDcv; Set-WtFile $c 'netstat-once.txt' "1`r`n"; Assert-WtCheckFails $c $unread
    $c = New-WtDcv; Set-WtFile $c 'netstat.txt' ''; Assert-WtCheckFails $c $unread
  }
  Test-WtDcvCase 'Check [W-SETTING]: Each setting that is missing, of another value or of another kind fails by its name, the two of the display among them' {
    foreach ($k in $settingRows.Keys) {
      Assert-WtCheckFails (New-WtDcv -Settings @{ $k = $null }) ('the setting ' + $k.Replace('\', '/') + ' is not agentspace''s')
    }
    Assert-WtCheckFails (New-WtDcv -Settings @{ 'display\max-num-heads' = @('DWord', 2); 'display\console-session-default-layout' = @('String', '[]') }) 'the setting display/console-session-default-layout is not agentspace''s; the setting display/max-num-heads is not agentspace''s'
    Assert-WtCheckFails (New-WtDcv -Settings @{ 'security\os-auto-lock' = @('String', '0') }) 'the setting security/os-auto-lock is not agentspace''s'
  }
  Test-WtDcvCase 'Check: Listen addresses in the settings that the next start would use wrongly fail, though DCV listens rightly now' {
    foreach ($k in @($tcp, $udp)) { Assert-WtCheckFails (New-WtDcv -Settings @{ $k = @('String', "['0.0.0.0:8443']") }) 'the listen addresses in DCV''s settings are not the ones this host should have' }
  }
  Test-WtDcvCase 'Check: What the next boot starts DCV by is looked at: the Manual start, the recovery and the task' {
    Assert-WtCheckFails (New-WtDcv -Change @{ services = [ordered]@{ dcvserver = @{ State = 'Running'; StartMode = 'Automatic' }; Tailscale = @{ State = 'Running'; StartMode = 'Automatic' } } }) 'the service''s start is not Manual'
    $other = [Convert]::ToBase64String([byte[]](@(86400, 0, 0, 3, 20, 1, 5000, 1, 5000, 0, 0) | ForEach-Object { [BitConverter]::GetBytes([int]$_) }))
    foreach ($bad in @(@{ recovery = $null }, @{ recovery_flag = 0 }, @{ recovery_flag = $null }, @{ recovery = $other })) { Assert-WtCheckFails (New-WtDcv -Change $bad) 'the service''s recovery is not agentspace''s' }
    foreach ($bad in @('', 'no XML', (Get-WtTaskXml -Trigger 'TimeTrigger'), (Get-WtTaskXml -Off), (Get-WtTaskXml -Command 'pwsh.exe'), (Get-WtTaskXml -Arguments $taskArguments.Replace('-Start', '-Check')))) {
      Assert-WtCheckFails (New-WtDcv -Change @{ task = $bad }) 'the task that starts DCV at each boot is not agentspace''s'
    }
  }
  Test-WtDcvCase 'Check: All that is wrong is named in one line, the session first' {
    $c = New-WtDcv -Describe (Get-WtDescribe @{ owner = 'x' }) -Settings @{ 'display\target-fps' = $null } -Change @{ task = '' }
    Set-WtFile $c 'netstat.txt' (Get-WtNetstat ((Get-WtListeners @('127.0.0.1', $tail)) + @('TCP 0.0.0.0:8443')))
    Assert-WtCheckFails $c 'the session''s owner is x, not agent; DCV listens on another address (listeners: 1); the setting display/target-fps is not agentspace''s; the task that starts DCV at each boot is not agentspace''s'
  }
  Test-WtDcvCase 'Check [W-CHILDREN]: A dcv.exe that never answers is stopped with its children, and fails' {
    $c = New-WtDcv
    # A number no other case has, which its ping carries on its command line.
    $token = [string](Get-Random -Minimum 100000000 -Maximum 999999999)
    Set-WtFile $c 'dcv\dcv-hang.txt' ($token + "`r`n")
    $clock = [Diagnostics.Stopwatch]::StartNew()
    Assert-WtCheckFails $c 'dcv.exe gave no answer in 15 seconds, asked for the session console'
    Assert-Wt ($clock.Elapsed.TotalSeconds -lt 70) 'The run MUST end soon after its limit, not when dcv.exe does'
    $left = @(Get-WtProcesses -Name 'cmd.exe' -Holding $c.Dcv) + @(Get-WtProcesses -Name 'PING.EXE' -Holding $token)
    foreach ($process in $left) { [void](Stop-WtProcess -Id $process.ProcessId -Started $process.CreationDate) }
    Assert-WtEqual $left.Count 0 'The stand-in''s processes still running'
  }
  Test-WtDcvCase 'Check: A tailscale.exe that never answers is stopped with its children, and fails' {
    $c = New-WtDcv
    $token = [string](Get-Random -Minimum 100000000 -Maximum 999999999)
    Set-WtFile $c 'tailscale-hang.txt' ($token + "`r`n")
    Assert-WtCheckFails $c 'tailscale.exe gave no answer in 15 seconds, so where DCV should listen is not known'
    $left = @(Get-WtProcesses -Name 'PING.EXE' -Holding $token)
    foreach ($process in $left) { [void](Stop-WtProcess -Id $process.ProcessId -Started $process.CreationDate) }
    Assert-WtEqual $left.Count 0 'The stand-in''s processes still running'
  }
  Test-WtDcvCase 'Check: A long answer beside a long stderr is read whole' {
    $c = New-WtDcv -Describe (Get-WtDescribe @{ pad = ('x' * 300000) })
    Set-WtFile $c 'dcv\noise.txt' (("noise`r`n") * 30000)
    [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
  }
  Test-WtDcvCase 'Check [W-CHECK-MARKER]: While a restart that an install asked for in this boot is still to come it fails, and passes in the next boot' {
    $c = New-WtDcv
    Set-WtFile $c 'state\dcv-restart' "$(Get-WtUnixNow)`n"
    $before = Get-WtWhole $c
    Assert-WtCheckFails $c 'a restart is still needed, which an install in this boot asked for'
    Assert-WtEqual (Get-WtWhole $c) $before 'The case''s folder'
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'dcv\dcv-calls.txt').Count) 0 'dcv.exe''s calls'
    $s = Get-WtHostState $c; $s.boot = (Get-WtUnixNow) + 60; Set-WtHostState $c $s
    [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
  }
  Test-WtDcvCase 'Check [W-CHECK-LOCK]: While an install holds its lock, or its msiexec outlived it, it fails; an ended install''s lock file and folder block nothing' {
    $running = 'an install is still running on this host'
    $c = New-WtDcv
    $lock = Join-Path $c.State 'dcv-install.lock'
    Write-WtText -TestHome $testHome -Path $lock -Text ''
    $held = [IO.File]::Open($lock, 'Open', 'ReadWrite', 'None')
    try { Assert-WtCheckFails $c $running } finally { $held.Dispose() }
    [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
    # Windows Installer busy with another program's install, and then with DCV's own.
    $s = Get-WtHostState $c; $s.installer_busy = $true; Set-WtHostState $c $s
    [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
    Set-WtFile $c 'state\dcv-work\left.msi' 'x'
    $before = Get-WtWhole $c
    Assert-WtCheckFails $c $running
    Assert-WtEqual (Get-WtWhole $c) $before 'The case''s folder'
    $s.installer_busy = $false; Set-WtHostState $c $s
    [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
  }
  Test-WtDcvCase 'Check [W-CHECK-WRITES]: It changes nothing, passed or failed, by content and by write time, and makes no state folder' {
    $c = New-WtDcv -NoState
    [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
    Assert-Wt (-not (Test-Path -LiteralPath $c.State)) 'A check MUST NOT make the state folder'
    foreach ($wrong in @($false, $true)) {
      $c = $(if ($wrong) { New-WtDcv -Stopped -Settings @{ $tcp = $null } -Change @{ task = ''; rules = 1; recovery = $null } } else { New-WtDcv })
      Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'dcv-restart') -Text "1`n" -WrittenUnix ($bootUnix - 60)
      Set-WtFile $c 'state\dcv-work\left' 'x'
      $before = Get-WtWhole $c
      Assert-WtEqual (Invoke-WtDcv -Case $c -Arguments @('-Check')).ExitCode $(if ($wrong) { 10 } else { 0 }) 'The exit code'
      Assert-WtEqual (Get-WtWhole $c) $before 'The case''s folder'
      Assert-WtEqual (Get-WtActs $c) '' 'The changes'
    }
  }
  Test-WtDcvCase 'Check [W-MODE]: Started from error mode 0, it starts dcv.exe with 0x8001 in the mode' {
    $c = New-WtDcv
    Set-WtFile $c 'dcv\mode.ps1' ("Add-Type -Namespace WtDcv -Name ErrorMode -MemberDefinition '[System.Runtime.InteropServices.DllImport(`"kernel32.dll`")] public static extern uint GetErrorMode();'`r`n" +
      "[IO.File]::WriteAllText((Join-Path `$PSScriptRoot 'mode.txt'), [string][WtDcv.ErrorMode]::GetErrorMode())`r`n")
    # Every program this run starts is a real one, so mode 0 can raise nothing.
    $kernel = Get-WtErrorModeType
    $mode = $kernel::GetErrorMode()
    try {
      [void]$kernel::SetErrorMode(0)
      # Reading the mode takes the stand-in a PowerShell of its own, which a loaded laptop can hold past
      # dcv.exe's limit, so a run that ended so is made again.
      for ($try = 1; $try -lt 4 -and (Invoke-WtDcv -Case $c -Arguments @('-Check')).Stdout -match 'gave no answer'; $try++) { }
      [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
    } finally {
      [void]$kernel::SetErrorMode($mode)
    }
    $read = [uint32]((Get-WtRecord -Case $c -Name 'dcv\mode.txt') -join '')
    Assert-Wt (($read -band 0x8001) -eq 0x8001) ('dcv.exe''s error mode MUST hold 0x8001: 0x{0:X4}' -f $read)
  }
  Test-WtDcvCase 'Check: A dcv.exe that is no program could not be run, and no dialog holds the check' {
    $c = New-WtDcv
    $c.Facts['dcv'] = Join-Path $c.Dcv 'dcv.exe'
    Set-WtFile $c 'dcv\dcv.exe' 'This is no program.'
    Write-WtJson -TestHome $testHome -Path $c.FactsPath -Object $c.Facts
    # MUST hold before the start: see the header.
    $kernel = Get-WtErrorModeType
    $mode = $kernel::GetErrorMode()
    try {
      [void]$kernel::SetErrorMode($mode -bor 0x8001)
      Assert-Wt (($kernel::GetErrorMode() -band 0x8001) -eq 0x8001) 'Not run: this process''s error mode lacks 0x8001'
      $r = Invoke-WtDcv -Case $c -Arguments @('-Check')
    } finally {
      [void]$kernel::SetErrorMode($mode)
    }
    Assert-Wt ($r.ExitCode -eq 10 -and $r.Stdout.Trim() -cmatch '^DCV check: failed; dcv\.exe could not be run: \S.*, asked for the session console$') ('The answer. ' + (Format-WtRun $r))
  }

  Test-WtDcvCase 'Check [W-VERSION]: Another version than the pin''s, or none told, still passes, and the line names it; dcv.exe is asked only when Windows'' list does not name the pin''s' {
    foreach ($row in @(@('Amazon DCV 2025.0 (r20103)', "; DCV 2025.0-20103 is installed, not the pinned $pinned, which -Install puts in"), @('What?', '; which version of DCV is installed could not be told'), @('Amazon DCV 2026.0 (r26285)', ''))) {
      $c = New-WtDcv -Change $bare -Version $row[0]
      $before = Get-WtWhole $c
      [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both + $row[1]))
      Assert-WtEqual ((Get-WtRecord -Case $c -Name 'dcv\dcv-calls.txt') -join '|') '[describe-session console --json]|[version]' 'dcv.exe''s calls'
      Assert-WtEqual (Get-WtWhole $c) $before 'The case''s folder'
    }
  }

  # --- -Install: a host with no DCV ---------------------------------------------------------------------------------
  Test-WtDcvCase 'Install [W-FIREWALL] [W-ORDER]: A host with no DCV gets it: msiexec''s exact arguments, then loopback alone as its addresses, every setting with the authentication last, the recovery and the task, then the start, and DCV never listens elsewhere' {
    $c = New-WtDcv -Fresh
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; the server was started; $pinned was installed")
    $msi = Join-Path $c.State 'dcv-work\nice-dcv-server-x64-Release-2026.0-26285.msi'
    Assert-WtEqual ((Get-WtRecord -Case $c -Name 'msiexec-calls.txt') -join '|') "[/i $msi /quiet /norestart DISABLE_SERVER_AUTOSTART=1 AUTOMATIC_SESSION_OWNER=agent]" 'msiexec''s calls'
    Assert-WtEqual ((Get-WtRecord -Case $c -Name 'msi-saw.txt') -join '|') 'package' 'What msiexec found'
    Assert-WtEqual (Get-WtActs $c) "rule removed|$setAddresses|$setAll|recovery|task|$setAddresses|start" 'The changes, in order'
    Assert-Wt $setAll.EndsWith('|set security\authentication') 'The authentication MUST be the last setting written'
    Assert-WtListened $c @('127.0.0.1', $tail)
    $s = Get-WtHostState $c
    foreach ($k in $settingRows.Keys) { Assert-WtEqual ($s.settings[$k] -join ' ') ($settingRows[$k] -join ' ') $k }
    Assert-WtEqual $s.settings.Count ($settingRows.Count + 2) 'The settings'' count'
    Assert-WtEndpoints $c @('127.0.0.1', $tail)
    Assert-WtNoWork $c
    Assert-WtMarker $c $false
    [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
  }
  Test-WtDcvCase 'Install: A second install, on a host where all is right, changes nothing, downloads nothing and leaves the server and its viewer alone' {
    $c = New-WtDcv -Describe (Get-WtDescribe @{ 'num-of-connections' = 1 })
    $before = Get-WtWhole $c
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; $wasRunning$there")
    Assert-WtEqual (Get-WtActs $c) '' 'The changes'
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'dcv\dcv-calls.txt').Count) 0 'dcv.exe''s calls'
    Assert-WtNoInstall $c
    Assert-WtEqual ((Get-WtNames -Path $c.State) -join ',') 'dcv-install.lock,dcv-start.lock,dcv.log' 'The state folder'
    foreach ($name in Get-WtNames -Path $c.State) { Remove-WtFile -TestHome $testHome -Path (Join-Path $c.State $name) }
    Assert-WtEqual (Get-WtWhole $c) $before 'The case''s folder'
  }
  Test-WtDcvCase 'Install: No NVIDIA device is done with nothing installed' {
    $c = New-WtDcv -Fresh -Change @{ devices = @() }
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last 'DCV install: done; this host has no NVIDIA device, so nothing was installed')
    Assert-WtNoInstall $c
  }
  Test-WtDcvCase 'Install: A driver that still waits for its restart, by its own marker, does not matter' {
    $c = New-WtDcv -Fresh
    Set-WtFile $c 'state\gpu-restart' "$(Get-WtUnixNow)`n"
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; the server was started; $pinned was installed")
  }
  Test-WtDcvCase 'Install [W-NOT-JOINED-START]: A host whose Tailscale is not there or has not joined gets DCV on loopback alone, which is done' {
    foreach ($c in @((New-WtDcv -Fresh -NoTailscale), (New-WtDcv -Fresh -State 'NeedsLogin'))) {
      [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $alone; the server was started; $pinned was installed")
      Assert-WtListened $c @('127.0.0.1')
      Assert-WtEndpoints $c @('127.0.0.1')
    }
  }
  Test-WtDcvCase 'Install: A server that msiexec started all the same is stopped before its settings are written' {
    $c = New-WtDcv -Fresh -Change @{ services = [ordered]@{} }
    $after = Get-Content -LiteralPath (Join-Path $c.Dir 'host-after.json') -Raw | ConvertFrom-Json -AsHashtable
    $after.services = @{ dcvserver = @{ State = 'Running'; StartMode = 'Automatic' } }
    Write-WtJson -TestHome $testHome -Path (Join-Path $c.Dir 'host-after.json') -Object $after
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; the server was restarted for changed settings, and no viewer was connected; $pinned was installed")
    Assert-WtEqual (Get-WtActs $c) "rule removed|stop|manual|$setAddresses|$setAll|recovery|task|$setAddresses|start" 'The changes, in order'
  }
  Test-WtDcvCase 'Install [W-OPEN]: Cut off at the Manual start or at DCV''s own firewall rule, on a new host and on one whose lists are absent or open, it leaves lists by which the next start, by Windows itself, listens on loopback alone' {
    $automatic = [ordered]@{ dcvserver = @{ State = 'Running'; StartMode = 'Automatic' }; Tailscale = @{ State = 'Running'; StartMode = 'Automatic' } }
    $cases = @()
    foreach ($fault in 'manual_fails', 'rule_fails') {
      # A run that the firewall rule ends has set the Manual start by then.
      $manual = $(if ($fault -ceq 'rule_fails') { 'manual|' } else { '' })
      $c = New-WtDcv -Fresh -Change @{ $fault = $true }
      $after = Get-Content -LiteralPath (Join-Path $c.Dir 'host-after.json') -Raw | ConvertFrom-Json -AsHashtable
      $after.services.dcvserver.StartMode = 'Automatic'
      Write-WtJson -TestHome $testHome -Path (Join-Path $c.Dir 'host-after.json') -Object $after
      # The rule goes before the Manual start, so a run that the Manual start ends has removed it.
      $cases += , @($c, "$(if ($fault -ceq 'manual_fails') { 'rule removed|' })$manual$setAddresses")
      foreach ($stale in @($null, @('String', "['0.0.0.0:8443', '[::]:8443']"), @('String', (Get-WtEndpoints @('127.0.0.1', '10.0.0.4'))), @('String', "['127.0.0.1:8443', '${tail}:8444']"))) {
        $cases += , @((New-WtDcv -Settings @{ $tcp = $stale; $udp = $stale; 'security\authentication' = $null } -Change @{ $fault = $true; services = $automatic }), "stop|$manual$setAddresses")
      }
    }
    foreach ($row in $cases) {
      [void](Assert-WtDcvRun -Case $row[0] -Argument '-Install' -Exit 1 -Last 'DCV install: failed; Access is denied')
      Assert-WtEqual (Get-WtActs $row[0]) $row[1] 'The changes, in order'
      Start-WtServer $row[0]
      Assert-WtListened $row[0] @('127.0.0.1')
    }
  }
  Test-WtDcvCase 'Install [W-NOADDR-INSTALL]: A Tailscale that has joined and gives no address is no failure: a server that runs keeps its address, one that does not starts on loopback alone, and the line says how the desktop is reached' {
    foreach ($addresses in @(@('127.0.0.1', $tail), @('127.0.0.1'))) {
      $c = New-WtDcv; Set-WtFile $c 'ip.txt' ''; Set-WtFile $c 'netstat.txt' (Get-WtNetstat (Get-WtListeners $addresses))
      [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $noAddress; $wasRunning$there")
      Assert-WtEqual (Get-WtActs $c) '' 'The changes'
      Assert-WtEndpoints $c @('127.0.0.1', $tail)
    }
    $c = New-WtDcv -Stopped; Set-WtFile $c 'ip.txt' ''
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $noAddress; the server was started$there")
    Assert-WtEqual (Get-WtActs $c) "$setAddresses|start" 'The changes, in order'
    Assert-WtListened $c @('127.0.0.1')
    $c = New-WtDcv -Fresh -Tail ''
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $noAddress; the server was started; $pinned was installed")
    Assert-WtEqual (Get-WtActs $c) "rule removed|$setAddresses|$setAll|recovery|task|start" 'The changes, in order'
    Assert-WtListened $c @('127.0.0.1')
    [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $noAddress))
    # A Tailscale that cannot be asked stays a failure.
    $c = New-WtDcv; Set-WtFile $c 'status.json' 'no JSON'
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 1 -Last "DCV install: failed; the answer of tailscale.exe status could not be read; the server runs, and was left as it was$there")
    Assert-WtEqual (Get-WtActs $c) '' 'The changes'
  }
  Test-WtDcvCase 'Install: DCV''s own firewall rule is removed, after an install and when DCV was there already' {
    $c = New-WtDcv -Fresh
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; the server was started; $pinned was installed")
    Assert-WtEqual (Get-WtActs $c) "rule removed|$setAddresses|$setAll|recovery|task|$setAddresses|start" 'The changes, in order'
    $c = New-WtDcv -Change @{ rules = 2 }
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; $wasRunning$there")
    Assert-WtEqual (Get-WtActs $c) 'rule removed' 'The changes'
    Assert-Wt (@(Get-WtDcvLog $c | Where-Object { $_ -like '*Removed the firewall rule NICE DCV Server (In) (2)' }).Count -eq 1) 'dcv.log MUST say it'
  }

  # --- -Install: the package ---------------------------------------------------------------------------------------------
  Test-WtDcvCase 'Package [W-HASH]: Another SHA-256 than the pin''s installs nothing, and msiexec never sees it' {
    $c = New-WtDcv -Fresh
    Set-WtFile $c 'package.msi' 'Another file.'
    $actual = (Get-FileHash -LiteralPath (Join-Path $c.Dir 'package.msi') -Algorithm SHA256).Hash.ToLowerInvariant()
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 1 -Last "DCV install: failed; DCV's package has SHA-256 $actual, not the pinned $($script:WtPackageHash); nothing was installed")
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'msiexec-calls.txt').Count) 0 'msiexec''s starts'
    Assert-WtNoWork $c
    Assert-WtEqual (Get-WtActs $c) '' 'The changes'
  }
  Test-WtDcvCase 'Package: The third try can bring it, three failures are the end, and an address in the error is masked' {
    $c = New-WtDcv -Fresh -Change @{ downloads_fail = 2 }
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; the server was started; $pinned was installed")
    $url = 'https://d1uj6qtbmh3dt5.cloudfront.net/2026.0/Servers/nice-dcv-server-x64-Release-2026.0-26285.msi'
    Assert-WtEqual ((Get-WtRecord -Case $c -Name 'downloads.txt') -join '|') "$url|$url|$url" 'The links asked'
    $c = New-WtDcv -Fresh -Change @{ downloads_fail = 9 }
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 1 -Last "DCV install: failed; $pinned could not be downloaded in 3 tries: the link at <address>:443 or [<address>] did not answer")
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'downloads.txt').Count) 3 'Downloads'
    Assert-WtNoWork $c
  }
  Test-WtDcvCase 'Package: Too little room on C: is said before anything is downloaded, rounded down, and does not matter when DCV is there' {
    $c = New-WtDcv -Fresh -Change @{ free_bytes = 2 * $gib - 1 }
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 1 -Last 'DCV install: failed; C: has 1.9 GiB free, and DCV''s install needs 2 GiB; nothing was downloaded')
    Assert-WtNoInstall $c
    [void](Assert-WtDcvRun -Case (New-WtDcv -Change @{ free_bytes = 0 }) -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; $wasRunning$there")
    [void](Assert-WtDcvRun -Case (New-WtDcv -Fresh -Change @{ free_bytes = 2 * $gib }) -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; the server was started; $pinned was installed")
  }
  Test-WtDcvCase 'Version [W-ONE-BAD]: Windows'' own list or dcv.exe names the pinned build; one bad answer installs nothing, and none at all fails with nothing installed' {
    $done = "DCV install: done; DCV runs and listens on $both; $wasRunning$there"
    foreach ($bad in @('', 'dcv-once.txt')) {
      $c = New-WtDcv -Change $bare
      if ($bad -ne '') { Set-WtFile $c "dcv\$bad" "5`r`n" }
      [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last $done)
      Assert-WtNoInstall $c
    }
    $c = New-WtDcv -Change $bare -Version 'What?'
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 1 -Last 'DCV install: failed; DCV is installed, and dcv.exe gave no version in 3 tries, so nothing was installed over it')
    Assert-WtEqual ((Get-WtRecord -Case $c -Name 'dcv\dcv-calls.txt') -join '|') '[version]|[version]|[version]' 'dcv.exe''s calls'
    Assert-WtNoInstall $c
    Assert-WtEqual (Get-WtActs $c) '' 'The changes'
  }
  Test-WtDcvCase 'Version: Another DCV than the pin''s is installed over, by whichever number differs' {
    foreach ($version in @('Amazon DCV 2025.0 (r20103)', 'NICE DCV 2026.0 (r126285)')) {
      $c = New-WtDcv -Change @{ installed = @(@{ Name = 'NICE DCV Server'; Version = '1.126285' }) } -Version $version
      [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; $wasRunning; $pinned was installed")
      Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'msiexec-calls.txt').Count) 1 'msiexec''s starts'
    }
  }

  # A host whose DCV has lost its service: dcv.exe is there, and Windows lists what $Listed names.
  function New-WtCut {
    param([Parameter(Mandatory)][object[]]$Listed)
    $c = New-WtDcv -Fresh
    Set-WtFile $c 'dcv\dcv.cmd' $dcvCmd
    Set-WtFile $c 'dcv\version.txt' (Get-WtVersionText 'Amazon DCV 2026.0 (r26285)')
    $s = Get-WtHostState $c
    Write-WtJson -TestHome $testHome -Path (Join-Path $c.Dir 'host-removed.json') -Object $s
    $s.installed = $Listed; Set-WtHostState $c $s
    if (@($Listed | Where-Object { $_.Name -match 'DCV' }).Count -gt 0) { Set-WtFile $c 'listed.txt' 'x' }
    return $c
  }
  $product = '{0A1B2C3D-1111-2222-3333-0123456789ab}'
  $cutInstall = "/quiet /norestart DISABLE_SERVER_AUTOSTART=1 AUTOMATIC_SESSION_OWNER=agent]"
  $cutDone = "DCV install: done; DCV runs and listens on $both; the server was started; $pinned was installed"
  Test-WtDcvCase 'Cut [W-CUT]: With no service DCV is not there, whatever dcv.exe and Windows'' list say: any build of DCV Server on that list is removed by its product code, and the pinned one is installed; with none listed it is installed plainly' {
    $other = @{ Key = '{99999999-1111-2222-3333-0123456789AB}'; Name = 'Another program'; Version = '26285' }
    foreach ($row in @(@(@($other, @{ Key = $product; Name = 'NICE DCV Server'; Version = '26.0.26285' }), "[/x $product /quiet /norestart]|"), @(@($other, @{ Key = $product; Name = 'Amazon DCV Server'; Version = '25.0.20103' }), "[/x $product /quiet /norestart]|"), @(@($other), ''))) {
      $c = New-WtCut $row[0]
      Assert-WtCheckFails $c 'DCV is not installed'
      [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last $cutDone)
      $msi = Join-Path $c.State 'dcv-work\nice-dcv-server-x64-Release-2026.0-26285.msi'
      Assert-WtEqual ((Get-WtRecord -Case $c -Name 'msiexec-calls.txt') -join '|') "$($row[1])[/i $msi $cutInstall" 'msiexec''s calls'
      [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
      Assert-WtNoWork $c
    }
  }
  Test-WtDcvCase 'Cut [W-CUT-KEY]: Only a key with the form of a product''s code is given to msiexec' {
    foreach ($key in @('NICE DCV Server', "$product /i x", ($product.Trim('{', '}')), '')) {
      $c = New-WtCut @(@{ Key = $key; Name = 'NICE DCV Server'; Version = '26.0.26285' })
      [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 1 -Last "DCV install: failed; msiexec exited 1603 installing $pinned")
      Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'msiexec-calls.txt' | Where-Object { $_ -like '*/x*' }).Count) 0 'Removals'
    }
  }
  Test-WtDcvCase 'Cut [W-CUT-LATE]: A package that cannot be downloaded, or has another hash, removes nothing' {
    foreach ($how in @('none', 'other')) {
      $c = New-WtCut @(@{ Key = $product; Name = 'NICE DCV Server'; Version = '26.0.26285' })
      if ($how -ceq 'none') { Remove-WtFile -TestHome $testHome -Path (Join-Path $c.Dir 'package.msi') } else { Set-WtFile $c 'package.msi' 'Another file.' }
      $r = Invoke-WtDcv -Case $c -Arguments @('-Install')
      Assert-WtEqual $r.ExitCode 1 'The exit code'
      Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'msiexec-calls.txt').Count) 0 'msiexec''s starts'
    }
  }
  Test-WtDcvCase 'Cut [W-CUT-RESTART]: A removal that asks for a restart is a restart needed, kept at once, and the install after that restart puts DCV in' {
    foreach ($code in @(3010, 1641)) {
      $c = New-WtCut @(@{ Key = $product; Name = 'NICE DCV Server'; Version = '26.0.26285' })
      Set-WtFile $c 'msi-remove.txt' "$code`r`n"
      [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 3010 -Last "DCV install: restart needed; msiexec exited $code, which asks for a restart; after it an -Install puts DCV in")
      Assert-WtMarker $c $true
      Assert-WtEqual ((Get-WtRecord -Case $c -Name 'msiexec-calls.txt') -join '|') "[/x $product /quiet /norestart]" 'msiexec''s calls'
      [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 3010 -Last 'DCV install: restart needed; an earlier install in this boot asked for it, so nothing was started')
    }
    # The same host after its restart.
    foreach ($name in @('host.json', 'host-after.json')) {
      $s = Get-Content -LiteralPath (Join-Path $c.Dir $name) -Raw | ConvertFrom-Json -AsHashtable
      $s.boot = (Get-WtUnixNow) + 60
      Write-WtJson -TestHome $testHome -Path (Join-Path $c.Dir $name) -Object $s
    }
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last $cutDone)
  }
  Test-WtDcvCase 'Cut [W-CUT-FAILS]: A removal waits for a busy Windows Installer as an install does, and any other exit is a failure with its number, with nothing installed' {
    $listed = @(@{ Key = $product; Name = 'NICE DCV Server'; Version = '26.0.26285' })
    $c = New-WtCut $listed
    Set-WtFile $c 'msi-remove.txt' "1618`r`n"; Set-WtFile $c 'msi-remove-2.txt' "0`r`n"
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last $cutDone)
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'msiexec-calls.txt').Count) 3 'msiexec''s starts'
    $c = New-WtCut $listed
    Set-WtFile $c 'msi-remove.txt' "1603`r`n"
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 1 -Last 'DCV install: failed; msiexec exited 1603 removing the DCV that had no service')
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'msiexec-calls.txt').Count) 1 'msiexec''s starts'
    Assert-WtEqual (Get-WtActs $c) '' 'The changes'
    Assert-WtMarker $c $false
    Assert-WtNoWork $c
  }

  # --- -Install: msiexec's answers -------------------------------------------------------------------------------------------
  Test-WtDcvCase 'msiexec [W-RESTART]: 3010 and 1641 are a restart needed, with the settings and the task in place and the server not started; it stays 3010 this boot, and the next boot''s start brings DCV up' {
    foreach ($code in @(3010, 1641)) {
      $c = New-WtDcv -Fresh -MsiExit $code
      [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 3010 -Last "DCV install: restart needed; msiexec exited $code, which asks for a restart; DCV starts at the next boot")
      Assert-WtEqual (Get-WtActs $c) "rule removed|$setAddresses|$setAll|recovery|task" 'The changes'
      Assert-WtMarker $c $true
    }
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 3010 -Last 'DCV install: restart needed; an earlier install in this boot asked for it, so nothing was started')
    Assert-WtMarker $c $true
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'msiexec-calls.txt').Count) 1 'msiexec''s starts'
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 1 -Last 'DCV start: failed; a restart is still needed, which an install in this boot asked for, so nothing was started')
    Assert-WtCheckFails $c 'a restart is still needed, which an install in this boot asked for'
    # The same host after its restart.
    $s = Get-WtHostState $c; $s.boot = (Get-WtUnixNow) + 60; Set-WtHostState $c $s
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; the server was started")
    [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; $wasRunning$there")
    Assert-WtMarker $c $false
  }
  Test-WtDcvCase 'msiexec [W-KEPT]: A restart that msiexec asked for is not lost when the next step fails: the next install answers 3010, and a check fails for it' {
    foreach ($code in @(3010, 1641)) {
      $c = New-WtDcv -Fresh -MsiExit $code -Change @{ rule_fails = $true }
      [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 1 -Last 'DCV install: failed; Access is denied')
      Assert-WtMarker $c $true
      Assert-WtEqual (Get-WtActs $c) $setAddresses 'The changes of the first install, which are the lists alone'
      Assert-WtCheckFails $c 'a restart is still needed, which an install in this boot asked for'
      [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 3010 -Last 'DCV install: restart needed; an earlier install in this boot asked for it, so nothing was started')
      Assert-WtEqual (Get-WtActs $c) $setAddresses 'The changes of both, of which the second makes none'
    }
  }
  Test-WtDcvCase 'msiexec: 1618 is tried again, and is a failure once it has gone on too long' {
    $c = New-WtDcv -Fresh -MsiExit 1618
    Set-WtFile $c 'msi-exit-2.txt' "0`r`n"
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; the server was started; $pinned was installed")
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'msiexec-calls.txt').Count) 2 'msiexec''s starts'
    $c = New-WtDcv -Fresh -MsiExit 1618
    Remove-WtFile -TestHome $testHome -Path (Join-Path $c.Dir 'host-after.json')
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 1 -Last 'DCV install: failed; msiexec exited 1618, since another install kept Windows Installer busy for 2 seconds; nothing was installed')
    Assert-Wt (@(Get-WtRecord -Case $c -Name 'msiexec-calls.txt').Count -ge 2) 'msiexec MUST be tried more than once'
    Assert-WtNoWork $c
  }
  Test-WtDcvCase 'msiexec: Any other exit is a failure with its code, and an exit of 0 with no service is one too' {
    $c = New-WtDcv -Fresh -MsiExit 1603
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 1 -Last "DCV install: failed; msiexec exited 1603 installing $pinned")
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'msiexec-calls.txt').Count) 1 'msiexec''s starts'
    Assert-WtEqual (Get-WtActs $c) '' 'The changes'
    Assert-WtMarker $c $false
    $c = New-WtDcv -Fresh
    Remove-WtFile -TestHome $testHome -Path (Join-Path $c.Dir 'host-after.json')
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 1 -Last 'DCV install: failed; msiexec exited 0, and the service dcvserver is not there')
  }
  Test-WtDcvCase 'msiexec [W-SHELL]: What msiexec leaves running holds none of the script''s streams, so the caller''s read ends with the script' {
    $c = New-WtDcv -Fresh
    Set-WtFile $c 'child.cmd' ("@echo off`r`n>`"%~dp0child-on.txt`" echo on`r`n:wait`r`nping -n 2 127.0.0.1 >nul`r`nif not exist `"%~dp0child-stop.txt`" goto wait`r`n>`"%~dp0child-off.txt`" echo off`r`n")
    $run = Start-WtDcv -Case $c -Arguments @('-Install')
    try {
      Assert-Wt ($run.Process.WaitForExit(240000)) 'The install MUST end'
      Assert-Wt ($run.Out.Wait(10000) -and $run.Err.Wait(10000)) 'The script''s streams MUST end with it'
      Wait-WtFile -Path (Join-Path $c.Dir 'child-on.txt') -Seconds 30
      Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $c.Dir 'child-off.txt'))) 'The program that msiexec left MUST still run'
      Assert-WtEqual $run.Process.ExitCode 0 'The exit code'
    } finally {
      Set-WtFile $c 'child-stop.txt' 'x'
      if (-not $run.Process.HasExited) { $run.Process.Kill($true) }
    }
    Wait-WtFile -Path (Join-Path $c.Dir 'child-off.txt') -Seconds 60
  }

  # --- -Install: what is wrong is put right --------------------------------------------------------------------------------------
  Test-WtDcvCase 'Settings [W-DISPLAY]: Each one missing or of another value is written alone, with the server stopped for it and started again' {
    foreach ($row in @(@('display\max-num-heads', $null), @('display\console-session-default-layout', $null), @('security\authentication', @('String', 'system')))) {
      $c = New-WtDcv -Settings @{ $row[0] = $row[1] }
      [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; the server was restarted for changed settings, and no viewer was connected$there")
      Assert-WtEqual (Get-WtActs $c) "stop|set $($row[0])|start" 'The changes, in order'
      Assert-WtEqual ((Get-WtHostState $c).settings[$row[0]] -join ' ') ($settingRows[$row[0]] -join ' ') $row[0]
      [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
    }
  }
  Test-WtDcvCase 'Settings: The Manual start, the recovery and the task are put right with the server left running' {
    $c = New-WtDcv -Change @{ recovery = $null; task = (Get-WtTaskXml -Command 'pwsh'); services = [ordered]@{ dcvserver = @{ State = 'Running'; StartMode = 'Automatic' }; Tailscale = @{ State = 'Running'; StartMode = 'Automatic' } } }
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; $wasRunning$there")
    Assert-WtEqual (Get-WtActs $c) 'manual|recovery|task' 'The changes'
    [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
  }
  Test-WtDcvCase 'Settings: A server that does not stop and cannot be ended keeps its settings, and the install fails' {
    $c = New-WtDcv -Settings @{ 'display\max-num-heads' = $null } -Change @{ stop_fails = $true; end_fails = 'throws' }
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 1 -Last 'DCV install: failed; the DCV server did not stop in 2 seconds and could not be ended, so it was not restarted for changed settings, and nothing was written')
    Assert-WtEqual (Get-WtActs $c) 'stop|end' 'The changes'
  }

  # --- The desktop's size, as a project chooses it (#0653) -----------------------------------------------------------------------
  Test-WtDcvCase 'Size [W-KEPT] [W-KEPT-CHECK] [W-KEPT-ABSENT]: With a kept size DCV''s layout is that one, for -Check and for -Install; without it, 1920 by 1080' {
    $key = 'display\console-session-default-layout'
    $changed = "DCV install: done; DCV runs and listens on $both; the server was restarted for changed settings, and no viewer was connected$there"
    foreach ($row in @(@("1720x1440`n", '1720', '1440', '1920', '1080'), @($null, '1920', '1080', '1720', '1440'))) {
      $want = "[{'w':<$($row[1])>, 'h':<$($row[2])>, 'x':<0>, 'y':<0>}]"
      $other = "[{'w':<$($row[3])>, 'h':<$($row[4])>, 'x':<0>, 'y':<0>}]"
      $c = New-WtDcv -Kept $row[0] -Settings @{ $key = @('String', $other) }
      Assert-WtCheckFails $c 'the setting display/console-session-default-layout is not agentspace''s'
      [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last $changed)
      Assert-WtEqual (Get-WtActs $c) "stop|set $key|start" 'The changes, in order'
      Assert-WtEqual ((Get-WtHostState $c).settings[$key] -join ' ') "String $want" 'The layout'
      [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
      $c = New-WtDcv -Kept $row[0] -Settings @{ $key = @('String', $want) }
      [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
      [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; $wasRunning$there")
      Assert-WtEqual (Get-WtActs $c) '' 'Changes to a layout that is right'
    }
  }
  Test-WtDcvCase 'Size [W-KEPT-FRESH]: A new install sets the layout to the kept size' {
    $c = New-WtDcv -Fresh -Kept "3840x2160`n"
    $r = Invoke-WtDcv -Case $c -Arguments @('-Install')
    Assert-Wt ($r.ExitCode -eq 0) ('The install. ' + (Format-WtRun $r))
    Assert-WtEqual ((Get-WtHostState $c).settings['display\console-session-default-layout'] -join ' ') "String [{'w':<3840>, 'h':<2160>, 'x':<0>, 'y':<0>}]" 'The layout'
  }
  Test-WtDcvCase 'Size [W-KEPT-SHAPE] [W-KEPT-RULE]: A file of another shape, or with a size that breaks DCV''s screen, counts as 1920 by 1080' {
    $key = 'display\console-session-default-layout'
    foreach ($bad in @('', '1720x1440', "1720X1440`n", "1720x1440`r`n", "0720x1440`n", "123456x1440`n", "1720x1440`n`n", "4096x480`n")) {
      [void](Assert-WtDcvRun -Case (New-WtDcv -Kept $bad) -Argument '-Check' -Exit 0 -Last ($passed + $both))
    }
    $c = New-WtDcv -Kept "1720X1440`n" -Settings @{ $key = @('String', "[{'w':<1720>, 'h':<1440>, 'x':<0>, 'y':<0>}]") }
    $r = Invoke-WtDcv -Case $c -Arguments @('-Install')
    Assert-Wt ($r.ExitCode -eq 0) ('The install. ' + (Format-WtRun $r))
    Assert-WtEqual ((Get-WtHostState $c).settings[$key] -join ' ') ($settingRows[$key] -join ' ') 'The layout'
  }

  # --- -Start ------------------------------------------------------------------------------------------------------------------------
  Test-WtDcvCase 'Start: A server that does not run is started where it should listen, with the addresses written first' {
    foreach ($stale in @($null, @('String', "['127.0.0.1:8443']"), @('String', "['0.0.0.0:8443']"))) {
      $c = New-WtDcv -Stopped -Settings @{ $tcp = $stale; $udp = $stale }
      [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; the server was started")
      Assert-WtEqual (Get-WtActs $c) "$setAddresses|start" 'The changes, in order'
      Assert-WtListened $c @('127.0.0.1', $tail)
      Assert-WtEndpoints $c @('127.0.0.1', $tail)
    }
    $c = New-WtDcv -Stopped
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; the server was started")
    Assert-WtEqual (Get-WtActs $c) 'start' 'The changes, with the addresses right already'
  }
  Test-WtDcvCase 'Start: A server that runs with the right addresses is left alone' {
    $c = New-WtDcv -Describe (Get-WtDescribe @{ 'num-of-connections' = 1 })
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; $wasRunning")
    Assert-WtEqual (Get-WtActs $c) '' 'The changes'
  }
  Test-WtDcvCase 'Start [W-STOP-FIRST]: A changed address restarts the server, a connected viewer or not, and the line says so; the server is stopped before the addresses are written' {
    foreach ($row in @(@(0, 'no viewer was connected'), @(2, 'a viewer was connected and lost its connection'), @($null, 'whether a viewer was connected could not be told'))) {
      $c = New-WtDcv -Describe (Get-WtDescribe @{ 'num-of-connections' = $row[0] })
      Set-WtFile $c 'ip.txt' ($tailNew + "`r`n")
      [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last ("DCV start: done; DCV runs and listens on $both; the server was restarted for changed addresses, and " + $row[1]))
      Assert-WtEqual (Get-WtActs $c) "stop|$setAddresses|start" 'The changes, in order'
      Assert-WtEndpoints $c @('127.0.0.1', $tailNew)
      Assert-WtListened $c @('127.0.0.1', $tailNew)
    }
  }
  Test-WtDcvCase 'Start: A host that has joined since gets its Tailscale address, and one that has left loses it' {
    $c = New-WtDcv -State 'NeedsLogin'
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $alone; $wasRunning")
    Set-WtStatus -Case $c -State 'Running'
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; the server was restarted for changed addresses, and no viewer was connected")
    Set-WtStatus -Case $c -State 'NeedsLogin'
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $alone; the server was restarted for changed addresses, and no viewer was connected")
    Assert-WtEndpoints $c @('127.0.0.1')
  }
  Test-WtDcvCase 'Start [W-WAIT]: At a boot it waits for the address of a Tailscale that has joined: starting, with no state or service yet, and running with none' {
    $c = New-WtDcv -Stopped
    Set-WtStatus -Case $c -State 'NoState' -Key $false
    Set-WtStatus -Case $c -State 'Starting' -Name 'status-2.json'
    Set-WtStatus -Case $c -State 'Running' -Name 'status-3.json'
    Set-WtFile $c 'ip.txt' ''
    Set-WtFile $c 'ip-2.txt' "$tail`r`n"
    Set-WtFile $c 'tailscale-once.txt' "1`r`n"
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; the server was started")
    Assert-WtListened $c @('127.0.0.1', $tail)
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'tailscale-calls.txt').Count) 7 'tailscale.exe''s calls'
  }
  Test-WtDcvCase 'Start: A Tailscale that has joined and gets no address in time leaves DCV on loopback alone, which is said and is no success' {
    foreach ($state in @('Starting', 'Running')) {
      $c = New-WtDcv -Stopped -State $state -Tail '' -Settings @{ $tcp = @('String', (Get-WtEndpoints @('127.0.0.1', $tail))) }
      $r = Invoke-WtDcv -Case $c -Arguments @('-Start')
      Assert-Wt ($r.ExitCode -eq 1 -and $r.Stdout.Trim() -cmatch '^DCV start: failed; Tailscale has joined and has no address yet after \d+ seconds, so DCV runs and listens on loopback alone$') ('The answer. ' + (Format-WtRun $r))
      Assert-WtListened $c @('127.0.0.1')
      Assert-WtEndpoints $c @('127.0.0.1')
    }
  }
  Test-WtDcvCase 'Start [W-ONE-BAD-START]: One bad answer of tailscale.exe, or one that says it has not joined, never restarts the server; an address that cannot be told leaves it as it was' {
    $right = "DCV start: done; DCV runs and listens on $both; $wasRunning"
    $c = New-WtDcv; Set-WtFile $c 'tailscale-once.txt' "1`r`n"
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last $right)
    foreach ($first in @('Stopped', 'NeedsLogin')) {
      $c = New-WtDcv; Set-WtStatus -Case $c -State $first; Set-WtStatus -Case $c -State 'Running' -Name 'status-2.json'
      [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last $right)
      Assert-WtEqual (Get-WtActs $c) '' 'The changes'
    }
    $c = New-WtDcv; Set-WtFile $c 'status.json' 'no JSON'
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 1 -Last 'DCV start: failed; the answer of tailscale.exe status could not be read; the server runs, and was left as it was')
    Assert-WtEqual (Get-WtActs $c) '' 'The changes'
  }
  Test-WtDcvCase 'Start [W-NOADDR-START]: With no Tailscale address now a server that runs is left with the one in its settings, and that is still no success' {
    foreach ($addresses in @(@('127.0.0.1', $tail), @('127.0.0.1'))) {
      $c = New-WtDcv; Set-WtFile $c 'ip.txt' ''; Set-WtFile $c 'netstat.txt' (Get-WtNetstat (Get-WtListeners $addresses))
      [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 1 -Last 'DCV start: failed; Tailscale has joined and has no address yet; the server runs, and was left as it was')
      Assert-WtEqual (Get-WtActs $c) '' 'The changes'
    }
  }
  Test-WtDcvCase 'Start [W-UNTOLD-LIST]: While the address cannot be told, a server that runs with lists that are absent or open does not keep them, and gets loopback alone' {
    foreach ($stale in @($null, @('String', "['0.0.0.0:8443']"))) {
      $c = New-WtDcv -Settings @{ $tcp = $stale; $udp = $stale }; Set-WtFile $c 'status.json' 'no JSON'
      $r = Invoke-WtDcv -Case $c -Arguments @('-Start')
      Assert-Wt ($r.ExitCode -eq 1 -and $r.Stdout.Trim() -cmatch '^DCV start: failed; the answer of tailscale\.exe status could not be read after \d+ seconds, so DCV runs and listens on loopback alone$') ('The answer. ' + (Format-WtRun $r))
      Assert-WtEqual (Get-WtActs $c) "stop|$setAddresses|start" 'The changes, in order'
      Assert-WtListened $c @('127.0.0.1')
    }
  }
  Test-WtDcvCase 'Start: A server that does not come up fails and says so' {
    $c = New-WtDcv -Stopped -Change @{ start_fails = $true }
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 1 -Last 'DCV start: failed; the DCV server is not running; the server was started')
  }
  Test-WtDcvCase 'Elsewhere [W-ELSEWHERE]: A server that still listens on another address at the end is stopped and stays down, by a start and by an install, whether it was started or ran already, and with no Tailscale address now; the next start brings it back' {
    $open = @{ extra_listeners = @('TCP 0.0.0.0:8443') }
    $c = New-WtDcv -Stopped -Change $open
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 1 -Last "DCV start: failed; ${elsewhere}the server was stopped$staysDown")
    Assert-WtEqual (Get-WtActs $c) 'start|stop' 'The changes, in order'
    Assert-WtServerDown $c
    $netstat = Get-WtNetstat ((Get-WtListeners @('127.0.0.1', $tail)) + @('TCP 0.0.0.0:8443'))
    foreach ($row in @(@('-Start', 'start', '', $false), @('-Start', 'start', '', $true), @('-Install', 'install', $there, $false), @('-Install', 'install', $there, $true))) {
      $c = New-WtDcv -Change $open; Set-WtFile $c 'netstat.txt' $netstat
      if ($row[3]) { Set-WtFile $c 'ip.txt' '' }
      [void](Assert-WtDcvRun -Case $c -Argument $row[0] -Exit 1 -Last "DCV $($row[1]): failed; ${elsewhere}the server was stopped$staysDown$($row[2])")
      Assert-WtEqual (Get-WtActs $c) 'stop' 'The changes'
      Assert-WtServerDown $c
    }
    $s = Get-WtHostState $c; $s.extra_listeners = @(); Set-WtHostState $c $s; Set-WtFile $c 'ip.txt' "$tail`r`n"
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; the server was started")
    [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
  }
  Test-WtDcvCase 'Elsewhere [W-ELSEWHERE-HUNG]: One that hangs is ended, and stopped once more when Windows starts it again; one that cannot be ended is said to listen there still' {
    $netstat = Get-WtNetstat ((Get-WtListeners @('127.0.0.1', $tail)) + @('TCP 0.0.0.0:8443'))
    $hung = @{ extra_listeners = @('TCP 0.0.0.0:8443'); stop_hangs = $true }
    $c = New-WtDcv -Change ($hung + @{ comes_back = 3 }); Set-WtFile $c 'netstat.txt' $netstat
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 1 -Last "DCV start: failed; ${elsewhere}the server did not stop in 2 seconds, so it was ended; Windows started it again, and it was stopped once more$staysDown")
    Assert-WtEqual (Get-WtActs $c) 'stop|end|recovered|stop' 'The changes, in order'
    Assert-WtServerDown $c
    $c = New-WtDcv -Change ($hung + @{ end_fails = 'throws' }); Set-WtFile $c 'netstat.txt' $netstat
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 1 -Last "DCV start: failed; ${elsewhere}the DCV server did not stop in 2 seconds and could not be ended; it may still listen there")
    Assert-WtEqual (Get-WtActs $c) 'stop|end' 'The changes, in order'
  }
  Test-WtDcvCase 'Start: No DCV fails, and no NVIDIA device is skipped, unless Windows only lists it late' {
    $c = New-WtDcv -Fresh
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 1 -Last 'DCV start: failed; DCV is not installed, so nothing was started')
    $c = New-WtDcv -Stopped -Change @{ devices = @($amdDevice) }
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last 'DCV start: done; this host has no NVIDIA device, so nothing was started')
    Assert-WtEqual (Get-WtActs $c) '' 'The changes'
    $c = New-WtDcv -Stopped -Change @{ devices_late = 2 }
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; the server was started")
  }
  Test-WtDcvCase 'Start: While an install or another start runs it does nothing, and says which' {
    $c = New-WtDcv -Stopped
    foreach ($row in @(@('dcv-install.lock', 'an install is still running on this host, and it starts DCV itself; nothing was started'), @('dcv-start.lock', 'another start or a stop is running on this host, so this one did nothing'))) {
      $lock = Join-Path $c.State $row[0]
      Write-WtText -TestHome $testHome -Path $lock -Text ''
      $held = [IO.File]::Open($lock, 'Open', 'ReadWrite', 'None')
      try { [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 1 -Last ('DCV start: failed; ' + $row[1])) } finally { $held.Dispose() }
      Assert-WtEqual (Get-WtActs $c) '' 'The changes'
    }
  }

  # --- -Stop -----------------------------------------------------------------------------------------------------------------------------
  Test-WtDcvCase 'Stop [W-DOWN]: A server that runs is stopped, with an NVIDIA device or none and a restart still to come or not, and nothing else is changed; the next start brings all back' {
    foreach ($change in @(@{}, @{ devices = @() })) {
      $c = New-WtDcv -Change $change
      if ($change.Count -gt 0) { Set-WtFile $c 'state\dcv-restart' "$(Get-WtUnixNow)`n" }
      [void](Assert-WtDcvRun -Case $c -Argument '-Stop' -Exit 0 -Last "${noServer}the server was stopped")
      Assert-WtEqual (Get-WtActs $c) 'stop' 'The changes'
      Assert-WtServerDown $c
      foreach ($name in @('dcv\dcv-calls.txt', 'tailscale-calls.txt', 'netstat-calls.txt')) { Assert-WtEqual (@(Get-WtRecord -Case $c -Name $name).Count) 0 $name }
    }
    $c = New-WtDcv
    [void](Assert-WtDcvRun -Case $c -Argument '-Stop' -Exit 0 -Last "${noServer}the server was stopped")
    [void](Assert-WtDcvRun -Case $c -Argument '-Stop' -Exit 0 -Last "${noServer}the server was stopped already")
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; the server was started")
    [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
    Assert-WtEqual (Get-WtActs $c) 'stop|start' 'The changes, in order'
  }
  Test-WtDcvCase 'Stop [W-NONE]: No DCV, on a host with an NVIDIA device or none, is done' {
    foreach ($devices in @(@($l4Device), @())) {
      $c = New-WtDcv -Fresh -Change @{ devices = $devices }
      [void](Assert-WtDcvRun -Case $c -Argument '-Stop' -Exit 0 -Last "${noServer}DCV is not installed")
      Assert-WtEqual (Get-WtActs $c) '' 'The changes'
    }
  }
  Test-WtDcvCase 'Stop [W-BACK]: A server that Windows starts again, after it was ended or had crashed before the stop, is stopped once more, and the recovery is left as it was' {
    $again = '; Windows started it again, and it was stopped once more'
    $c = New-WtDcv -Change @{ stop_hangs = $true; comes_back = 3 }
    [void](Assert-WtDcvRun -Case $c -Argument '-Stop' -Exit 0 -Last "${noServer}the server did not stop in 2 seconds, so it was ended$again")
    Assert-WtEqual (Get-WtActs $c) 'stop|end|recovered|stop' 'The changes, in order'
    Assert-WtServerDown $c
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; the server was started")
    [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
    $c = New-WtDcv -Stopped -Change @{ coming = 4 }
    [void](Assert-WtDcvRun -Case $c -Argument '-Stop' -Exit 0 -Last "${noServer}the server was stopped already$again")
    Assert-WtEqual (Get-WtActs $c) 'recovered|stop' 'The changes, in order'
    Assert-WtServerDown $c
  }
  Test-WtDcvCase 'Stop [W-NOT-DOWN]: A server that cannot be ended, and one that comes back and hangs again, are failures and say so' {
    foreach ($how in @('throws', 'stays')) {
      $c = New-WtDcv -Change @{ stop_hangs = $true; end_fails = $how }
      [void](Assert-WtDcvRun -Case $c -Argument '-Stop' -Exit 1 -Last 'DCV stop: failed; the DCV server did not stop in 2 seconds and could not be ended')
      Assert-WtEqual (Get-WtActs $c) 'stop|end' 'The changes, in order'
    }
    $c = New-WtDcv -Change @{ stop_hangs = $true; comes_back = 3; hangs_again = $true }
    [void](Assert-WtDcvRun -Case $c -Argument '-Stop' -Exit 1 -Last 'DCV stop: failed; the server did not stop in 2 seconds, so it was ended; Windows started it again, and it did not stop in 2 seconds')
    Assert-WtEqual (Get-WtActs $c) 'stop|end|recovered|stop' 'The changes, in order'
  }
  Test-WtDcvCase 'Stop [W-STOP-BUSY]: While an install, a start or another stop runs it does nothing, and says which' {
    $c = New-WtDcv
    $installs = 'DCV stop: failed; an install is still running on this host, and it starts DCV itself; nothing was stopped'
    foreach ($row in @(@('dcv-install.lock', $installs), @('dcv-start.lock', 'DCV stop: failed; a start or another stop is running on this host, so this one did nothing'))) {
      $lock = Join-Path $c.State $row[0]
      Write-WtText -TestHome $testHome -Path $lock -Text ''
      $held = [IO.File]::Open($lock, 'Open', 'ReadWrite', 'None')
      try { [void](Assert-WtDcvRun -Case $c -Argument '-Stop' -Exit 1 -Last $row[1]) } finally { $held.Dispose() }
    }
    # The msiexec of an install that died.
    Set-WtFile $c 'state\dcv-work\left.msi' 'x'
    $s = Get-WtHostState $c; $s.installer_busy = $true; Set-WtHostState $c $s
    [void](Assert-WtDcvRun -Case $c -Argument '-Stop' -Exit 1 -Last $installs)
    Assert-WtEqual (Get-WtActs $c) '' 'The changes'
  }

  # --- A server that hangs ---------------------------------------------------------------------------------------------------------------
  Test-WtDcvCase 'Hung [W-HUNG] [W-END]: A server whose dcv.exe and stop give no answer is ended, the addresses are written at once, it is started on them, and the line says so' {
    foreach ($how in @('stop_hangs', 'stop_fails')) {
      $c = New-WtDcv -Change @{ $how = $true }
      Set-WtFile $c 'ip.txt' ($tailNew + "`r`n")
      Set-WtFile $c $(if ($how -ceq 'stop_hangs') { 'dcv\dcv-hang-once.txt' } else { 'dcv\dcv-exit.txt' }) "4`r`n"
      [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; the server was restarted for changed addresses, and whether a viewer was connected could not be told; it did not stop in 2 seconds, so it was ended")
      Assert-WtEqual (Get-WtActs $c) "stop|end|$setAddresses|start" 'The changes, in order'
      Assert-WtEndpoints $c @('127.0.0.1', $tailNew)
      Assert-Wt (@(Get-WtDcvLog $c | Where-Object { $_ -like '*Not stopped yet: sc.exe stop gave no answer in 3 seconds' }).Count -eq $(if ($how -ceq 'stop_hangs') { 1 } else { 0 })) 'dcv.log MUST say that sc.exe gave no answer'
    }
    $c = New-WtDcv -Settings @{ 'display\max-num-heads' = $null } -Change @{ stop_hangs = $true }
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; the server was restarted for changed settings, and no viewer was connected; it did not stop in 2 seconds, so it was ended$there")
    Assert-WtEqual (Get-WtActs $c) 'stop|end|set display\max-num-heads|start' 'The changes, in order'
  }
  Test-WtDcvCase 'Hung [W-STOPPING]: A server that a stop left in StopPending is ended and started again, and one that ends meanwhile is only started' {
    # Its reads never end it, as a server that hangs.
    foreach ($row in @(@(1000, 'stop|end|start', '; it did not stop in 2 seconds, so it was ended'), @(8, 'stop|start', ''))) {
      $c = New-WtDcv -Change @{ stop_reads = $row[0] }
      $s = Get-WtHostState $c; $s.services.dcvserver.State = 'StopPending'; Set-WtHostState $c $s
      [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; the server was restarted for a stop that had not ended, and whether a viewer was connected could not be told$($row[2])")
      Assert-WtEqual (Get-WtActs $c) $row[1] 'The changes, in order'
    }
  }
  Test-WtDcvCase 'Hung [W-NO-END]: A server that cannot be ended is a failure, with nothing written and nothing started' {
    foreach ($how in @('throws', 'stays')) {
      $c = New-WtDcv -Change @{ stop_hangs = $true; end_fails = $how }
      Set-WtFile $c 'ip.txt' ($tailNew + "`r`n")
      [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 1 -Last 'DCV start: failed; the DCV server did not stop in 2 seconds and could not be ended, so it was not restarted for changed addresses, and nothing was written')
      Assert-WtEqual (Get-WtActs $c) 'stop|end' 'The changes'
      Assert-WtEndpoints $c @('127.0.0.1', $tail)
    }
  }
  Test-WtDcvCase 'Hung [W-IN-TIME]: A server that takes a moment to stop, or stops though sc.exe gave no answer, is never ended' {
    foreach ($how in @(@{ stop_reads = 2 }, @{ stop_reads = 2; stop_hangs = $true })) {
      $c = New-WtDcv -Change $how
      Set-WtFile $c 'ip.txt' ($tailNew + "`r`n")
      [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; the server was restarted for changed addresses, and no viewer was connected")
      Assert-WtEqual (Get-WtActs $c) "stop|$setAddresses|start" 'The changes, in order'
    }
  }

  # --- A server that is older than its driver ----------------------------------------------------------------------------------------------
  Test-WtDcvCase 'Older [W-OLDER]: One that nobody is connected to is restarted by a start and by an install, with nothing else changed, and is then older no more' {
    foreach ($row in @(@('-Start', 'start', ''), @('-Install', 'install', $there))) {
      $c = New-WtDcv -Change $older
      [void](Assert-WtDcvRun -Case $c -Argument $row[0] -Exit 0 -Last "DCV $($row[1]): done; DCV runs and listens on $both; $forDriver$($row[2])")
      Assert-WtEqual (Get-WtActs $c) 'stop|start' 'The changes, in order'
      [void](Assert-WtDcvRun -Case $c -Argument $row[0] -Exit 0 -Last "DCV $($row[1]): done; DCV runs and listens on $both; $wasRunning$($row[2])")
      [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
    }
    # One that hangs at the stop is ended for this too.
    $c = New-WtDcv -Change ($older + @{ stop_hangs = $true })
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; $forDriver; it did not stop in 2 seconds, so it was ended")
    Assert-WtEqual (Get-WtActs $c) 'stop|end|start' 'The changes, in order'
  }
  Test-WtDcvCase 'Older [W-OLDER-VIEWER]: One that a viewer is connected to is left alone, and the line says so; changed addresses restart it all the same' {
    foreach ($row in @(@('-Start', 'start', ''), @('-Install', 'install', $there))) {
      $c = New-WtDcv -Change $older -Describe (Get-WtDescribe @{ 'num-of-connections' = 1 })
      [void](Assert-WtDcvRun -Case $c -Argument $row[0] -Exit 0 -Last "DCV $($row[1]): done; DCV runs and listens on $both; $wasRunning${olderLeft}a viewer is connected$($row[2])")
      Assert-WtEqual (Get-WtActs $c) '' 'The changes'
    }
    Set-WtFile $c 'ip.txt' ($tailNew + "`r`n")
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; the server was restarted for changed addresses, and a viewer was connected and lost its connection")
    Assert-WtEqual (Get-WtActs $c) "stop|$setAddresses|start" 'The changes, in order'
  }
  Test-WtDcvCase 'Older [W-OLDER-UNTOLD]: One whose connections cannot be read is left alone, and the line says so' {
    $told = "DCV start: done; DCV runs and listens on $both; $wasRunning${olderLeft}whether a viewer is connected could not be told"
    foreach ($bad in @(@{ 'num-of-connections' = $null }, @{ 'num-of-connections' = 'none' })) {
      $c = New-WtDcv -Change $older -Describe (Get-WtDescribe $bad)
      [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last $told)
      Assert-WtEqual (Get-WtActs $c) '' 'The changes'
    }
    $c = New-WtDcv -Change $older; Set-WtFile $c 'dcv\dcv-exit.txt' "4`r`n"
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last $told)
    Assert-WtEqual (Get-WtActs $c) '' 'The changes'
  }
  Test-WtDcvCase 'Older [W-OLDER-DEVICE]: While the driver''s device does not work the server is left alone, and the line says so' {
    $c = New-WtDcv -Change ($older + @{ driver_works = $false })
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; $wasRunning${olderLeft}the driver's device does not work")
    Assert-WtEqual (Get-WtActs $c) '' 'The changes'
  }
  Test-WtDcvCase 'Older [W-OLDER-DATE]: A driver''s date or a server''s start that cannot be read is not known, never older' {
    foreach ($bad in @(@{ driver_date = $null }, @{ driver_date = 'throws' }, @{ server_started = $null })) {
      $c = New-WtDcv -Change $bad
      [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; $wasRunning$ageUnknown")
      [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both + $ageUnknown))
      Assert-WtEqual (Get-WtActs $c) '' 'The changes'
    }
  }
  Test-WtDcvCase 'Older [W-NOT-OLDER]: A server that started with its driver there, in the same second or later, is left alone and nothing is said' {
    foreach ($date in @(($bootUnix + 120), ($bootUnix - 9999))) {
      $c = New-WtDcv -Change @{ driver_date = $date }
      [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; $wasRunning")
      [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
      Assert-WtEqual (Get-WtActs $c) '' 'The changes'
    }
  }
  Test-WtDcvCase 'Check [W-OLDER-CHECK]: A server older than its driver passes, a viewer connected or not and the device working or not, the line says it, and nothing changes' {
    foreach ($row in @(@($older, 0), @($older, 1), @($older, $null), @(($older + @{ driver_works = $false }), 0))) {
      $c = New-WtDcv -Change $row[0] -Describe (Get-WtDescribe @{ 'num-of-connections' = $row[1] })
      $before = Get-WtWhole $c
      [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both + $olderCheck))
      Assert-WtEqual (Get-WtWhole $c) $before 'The case''s folder'
    }
  }

  # --- What an earlier install left, and two at once -----------------------------------------------------------------------------------
  Test-WtDcvCase 'Work folder [W-RUNNING]: While an earlier install''s msiexec runs, an install fails with nothing started and nothing deleted, whatever else is so' {
    $c = New-WtDcv -Fresh -Change @{ installer_busy = $true }
    Set-WtFile $c 'state\dcv-work\left.msi' 'x'
    $work = Join-Path $c.State 'dcv-work'
    $warning = "agentspace-dcv: warning: $work could not be removed: Windows Installer is still busy with an earlier install; the next install tries again"
    $last = 'DCV install: failed; an earlier install''s msiexec is still running; nothing was started'
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 1 -Last $last -Stderr $warning)
    Set-WtFile $c 'state\dcv-restart' "$(Get-WtUnixNow)`n"
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 1 -Last $last -Stderr $warning)
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 1 -Last 'DCV start: failed; a restart is still needed, which an install in this boot asked for, so nothing was started')
    Remove-WtFile -TestHome $testHome -Path (Join-Path $c.State 'dcv-restart')
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 1 -Last 'DCV start: failed; an install is still running on this host, and it starts DCV itself; nothing was started')
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'msiexec-calls.txt').Count) 0 'msiexec''s starts'
    Assert-Wt (Test-Path -LiteralPath (Join-Path $work 'left.msi')) 'The folder MUST be left'
    $s = Get-WtHostState $c; $s.installer_busy = $false; Set-WtHostState $c $s
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; the server was started; $pinned was installed")
    Assert-WtNoWork $c
  }
  Test-WtDcvCase 'Work folder: One left behind goes first, whatever the answer, and one that cannot be removed is a warning, and a failure only when an install needs it' {
    foreach ($c in @((New-WtDcv), (New-WtDcv -Fresh -Change @{ devices = @() }))) {
      Set-WtFile $c 'state\dcv-work\x\left.msi' 'x'
      Assert-WtEqual (Invoke-WtDcv -Case $c -Arguments @('-Install')).ExitCode 0 'The exit code'
      Assert-WtNoInstall $c
    }
    foreach ($fresh in @($false, $true)) {
      $c = $(if ($fresh) { New-WtDcv -Fresh } else { New-WtDcv })
      Set-WtFile $c 'state\dcv-work\left.msi' 'x'
      $work = Join-Path $c.State 'dcv-work'
      $why = "$work could not be removed: a file in it is in use or cannot be deleted; "
      $held = [IO.File]::Open((Join-Path $work 'left.msi'), 'Open', 'Read', 'None')
      try {
        $last = $(if ($fresh) { "failed; ${why}nothing was installed" } else { "done; DCV runs and listens on $both; $wasRunning$there" })
        [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit $(if ($fresh) { 1 } else { 0 }) -Last ('DCV install: ' + $last) -Stderr "agentspace-dcv: warning: ${why}the next install tries again")
      } finally { $held.Dispose() }
      Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'downloads.txt').Count) 0 'Downloads'
    }
  }
  Test-WtDcvCase 'Work folder [W-OLDWORK]: One made before this boot is no running install, however busy Windows Installer is: a check passes, a start and a stop work, and an install removes it' {
    $c = New-WtDcv -Change @{ installer_busy = $true }
    Set-WtFile $c 'state\dcv-work\left.msi' 'x'
    [IO.Directory]::SetCreationTimeUtc((Assert-ConformancePath -ConformanceHome $testHome -Path (Join-Path $c.State 'dcv-work')), [DateTimeOffset]::FromUnixTimeSeconds($bootUnix - 60).UtcDateTime)
    [void](Assert-WtDcvRun -Case $c -Argument '-Check' -Exit 0 -Last ($passed + $both))
    [void](Assert-WtDcvRun -Case $c -Argument '-Stop' -Exit 0 -Last "${noServer}the server was stopped")
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; the server was started")
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last "DCV install: done; DCV runs and listens on $both; $wasRunning$there")
    Assert-WtNoInstall $c
  }
  Test-WtDcvCase 'Two installs [W-LOCK]: A second one while the first''s msiexec runs fails and does nothing, a check fails, and the first still finishes' {
    $c = New-WtDcv -Fresh
    Set-WtFile $c 'hold.txt' 'x'
    $first = Start-WtDcv -Case $c -Arguments @('-Install')
    try {
      Wait-WtFile -Path (Join-Path $c.Dir 'host-before-msi.json')
      Assert-WtCheckFails $c 'an install is still running on this host'
      [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 1 -Last 'DCV install: failed; another install is running on this host, so this one did nothing')
      Remove-WtFile -TestHome $testHome -Path (Join-Path $c.Dir 'hold.txt')
      Assert-Wt ($first.Process.WaitForExit(300000)) 'The first install MUST end once its msiexec does'
      Assert-WtEqual $first.Process.ExitCode 0 'The first install''s exit code'
      Assert-WtEqual (@(Get-WtLines -Text $first.Out.Result)[-1]) "DCV install: done; DCV runs and listens on $both; the server was started; $pinned was installed" 'The first install''s last line'
    } finally {
      Remove-WtFile -TestHome $testHome -Path (Join-Path $c.Dir 'hold.txt')
      if (-not $first.Process.WaitForExit(30000)) { $first.Process.Kill($true) }
    }
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'msiexec-calls.txt').Count) 1 'msiexec''s starts in the two runs'
  }

  # --- -Fetch (#0650; D244 B5) --------------------------------------------------------------------------------------------------
  $msiName = 'nice-dcv-server-x64-Release-2026.0-26285.msi'
  $dcvUrlSaid = 'https://d1uj6qtbmh3dt5.cloudfront.net/2026.0/Servers/' + $msiName
  $dcvFetched = "DCV fetch: done; $pinned was fetched, for -Install to take"
  $dcvTook = "Took what -Fetch left: $msiName; its SHA-256 is the pinned one"
  # Under the seam the wait is 10 seconds; the host's 300 is read from the script's text, with the waits of msiexec.
  $dcvWaiting = 'A -Fetch is still running; it is waited for, for at most 10 seconds'
  $installedNow = "DCV install: done; DCV runs and listens on $both; the server was started; $pinned was installed"

  # Runs -Fetch and asserts its exit code, its one line whole, an empty stderr, no address, and that dcv.log ends with it.
  function Assert-WtDcvFetch {
    param([Parameter(Mandatory)]$Case, [int]$Exit = 0, [string]$Last = $dcvFetched)
    [void](Assert-WtDcvRun -Case $Case -Argument '-Fetch' -Exit $Exit -Last $Last)
    $log = @(Get-WtDcvLog $Case)
    Assert-Wt ($log.Count -gt 0 -and $log[-1].EndsWith($Last)) 'dcv.log MUST end with the answer'
  }
  function Get-WtDcvDownloads { param([Parameter(Mandatory)]$Case) return @(Get-WtRecord -Case $Case -Name 'downloads.txt').Count }
  function Get-WtFetchFolder { param([Parameter(Mandatory)]$Case) return (Join-Path $Case.State 'dcv-fetch') }
  # The names of what is in dcv-fetch, joined; '' when it is empty or not there.
  function Get-WtFetchNames { param([Parameter(Mandatory)]$Case) return (@(Get-WtNames -Path (Get-WtFetchFolder $Case)) -join ',') }
  function Get-WtDcvSaid { param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$Text) return @(Get-WtDcvLog $Case | Where-Object { $_.EndsWith($Text) }).Count }
  function Set-WtDownloadsFail {
    param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][int]$Times)
    $s = Get-WtHostState $Case; $s.downloads_fail = $Times; Set-WtHostState $Case $s
  }
  # A host with no DCV, after a fetch that left the package whole.
  function New-WtDcvFetched {
    $c = New-WtDcv -Fresh
    Assert-WtDcvFetch -Case $c
    Assert-WtEqual (Get-WtFetchNames $c) $msiName 'What is in dcv-fetch'
    return $c
  }
  # The install of such a host succeeds, msiexec run once on the package in dcv-work, and the case's downloads counted.
  function Assert-WtDcvInstalled {
    param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][int]$Downloads)
    [void](Assert-WtDcvRun -Case $Case -Argument '-Install' -Exit 0 -Last $installedNow)
    Assert-WtEqual (Get-WtDcvDownloads $Case) $Downloads 'Downloads of the case''s runs'
    $msi = Join-Path $Case.State ('dcv-work\' + $msiName)
    Assert-WtEqual ((Get-WtRecord -Case $Case -Name 'msiexec-calls.txt') -join '|') "[/i $msi /quiet /norestart DISABLE_SERVER_AUTOSTART=1 AUTOMATIC_SESSION_OWNER=agent]" 'msiexec''s calls'
    Assert-WtEqual ((Get-WtRecord -Case $Case -Name 'msi-saw.txt') -join '|') 'package' 'What msiexec found'
    Assert-WtNoWork $Case
    Assert-Wt (-not (Test-Path -LiteralPath (Get-WtFetchFolder $Case))) 'dcv-fetch MUST be gone after an install'
  }

  Test-WtDcvCase 'Fetch [W-FETCH] [W-PART]: On a host with no DCV it downloads the pinned package once, to a .part name, keeps it under its own name once checked, runs no msiexec, changes nothing of the host and writes its folder, its lock and the log alone' {
    $c = New-WtDcv -Fresh
    $before = Read-WtText -Path (Join-Path $c.Dir 'host.json')
    Assert-WtDcvFetch -Case $c
    Assert-WtEqual ((Get-WtRecord -Case $c -Name 'downloads.txt') -join '|') $dcvUrlSaid 'The links asked'
    $to = @(Get-WtRecord -Case $c -Name 'download-paths.txt')[0]
    Assert-Wt ([string]::Equals($to, (Join-Path (Get-WtFetchFolder $c) ($msiName + '.part')), [StringComparison]::OrdinalIgnoreCase)) 'The download MUST go to <name>.part in dcv-fetch'
    Assert-WtEqual (Get-WtFetchNames $c) $msiName 'What is in dcv-fetch'
    Assert-WtEqual (Read-WtText -Path (Join-Path (Get-WtFetchFolder $c) $msiName)) 'The stand-in for the package.' 'The package'
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'msiexec-calls.txt').Count) 0 'msiexec''s starts'
    Assert-WtEqual (Get-WtActs $c) '' 'The changes'
    Assert-WtEqual (Read-WtText -Path (Join-Path $c.Dir 'host.json')) $before 'The host'
    Assert-WtEqual ((Get-WtNames -Path $c.State) -join ',') 'dcv-fetch,dcv-fetch.lock,dcv.log' 'The state folder'
    Assert-WtNoWork $c
  }
  Test-WtDcvCase 'Fetch [W-FETCH-NOTHING]: With no NVIDIA device, the pinned DCV installed, no version told, an install running or a restart still to come there is nothing to fetch, and nothing is touched' {
    $restart = New-WtDcv -Fresh
    Set-WtFile $restart 'state\dcv-restart' "$(Get-WtUnixNow)`n"
    $left = New-WtDcv -Fresh -Change @{ installer_busy = $true }
    Set-WtFile $left 'state\dcv-work\left.msi' 'x'
    $stopped = New-WtDcv -Stopped
    $rows = @(
      @((New-WtDcv -Fresh -Change @{ devices = @($amdDevice) }), 'DCV fetch: done; this host has no NVIDIA device, so nothing was fetched'),
      @($stopped, "DCV fetch: done; $pinned is installed, so nothing was fetched"),
      @((New-WtDcv -Change $bare -Version 'What?'), 'DCV fetch: done; DCV is installed, and dcv.exe gave no version in 3 tries, so nothing was fetched'),
      @($left, 'DCV fetch: done; an install is running on this host, so nothing was fetched'),
      @($restart, 'DCV fetch: done; a restart is still needed, which an install in this boot asked for, so nothing was fetched'))
    foreach ($row in $rows) {
      Assert-WtDcvFetch -Case $row[0] -Last $row[1]
      Assert-WtEqual (Get-WtDcvDownloads $row[0]) 0 'Downloads'
      Assert-WtEqual (@(Get-WtRecord -Case $row[0] -Name 'msiexec-calls.txt').Count) 0 'msiexec''s starts'
      Assert-WtEqual (Get-WtActs $row[0]) '' 'The changes'
      Assert-WtEqual (Get-WtFetchNames $row[0]) '' 'What is in dcv-fetch'
    }
    Assert-WtServerDown $stopped
    Assert-Wt (Test-Path -LiteralPath (Join-Path $left.State 'dcv-work\left.msi')) 'The running install''s folder MUST be left'
    # The install's lock, held by another process.
    $c = New-WtDcv -Fresh
    Set-WtFile $c 'state\dcv-install.lock' ''
    $held = [IO.File]::Open((Join-Path $c.State 'dcv-install.lock'), 'Open', 'ReadWrite', 'None')
    try { Assert-WtDcvFetch -Case $c -Last 'DCV fetch: done; an install is running on this host, so nothing was fetched' } finally { $held.Dispose() }
    Assert-WtEqual (Get-WtDcvDownloads $c) 0 'Downloads'
  }
  Test-WtDcvCase 'Fetch [W-FETCH-TWICE]: A second fetch that finds the package whole downloads nothing and leaves it' {
    $c = New-WtDcvFetched
    $before = Get-WtSnapshot -Path (Get-WtFetchFolder $c)
    Assert-WtDcvFetch -Case $c -Last "DCV fetch: done; $pinned was fetched already"
    Assert-WtEqual (Get-WtDcvDownloads $c) 1 'Downloads of the two runs'
    Assert-WtEqual (Get-WtSnapshot -Path (Get-WtFetchFolder $c)) $before 'dcv-fetch'
  }
  Test-WtDcvCase 'Fetch [W-FETCH-STALE]: What an earlier fetch left that is not whole, a .part or a package of another hash, is removed and fetched again' {
    foreach ($left in "dcv-fetch\$msiName.part", "dcv-fetch\$msiName") {
      $c = New-WtDcv -Fresh
      Set-WtFile $c "state\$left" 'Another file.'
      Assert-WtDcvFetch -Case $c
      Assert-WtEqual (Get-WtDcvDownloads $c) 1 'Downloads'
      Assert-WtEqual (Get-WtFetchNames $c) $msiName 'What is in dcv-fetch'
      Assert-WtEqual (Read-WtText -Path (Join-Path (Get-WtFetchFolder $c) $msiName)) 'The stand-in for the package.' 'The package'
    }
  }
  Test-WtDcvCase 'Fetch [W-FETCH-HASH]: A package with another SHA-256 is removed, exit 1 in the install''s words, and msiexec never sees it' {
    $c = New-WtDcv -Fresh
    Set-WtFile $c 'package.msi' 'Another file.'
    $actual = (Get-FileHash -LiteralPath (Join-Path $c.Dir 'package.msi') -Algorithm SHA256).Hash.ToLowerInvariant()
    Assert-WtDcvFetch -Case $c -Exit 1 -Last "DCV fetch: failed; DCV's package has SHA-256 $actual, not the pinned $($script:WtPackageHash); nothing was installed"
    Assert-WtEqual (Get-WtFetchNames $c) '' 'What is in dcv-fetch'
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'msiexec-calls.txt').Count) 0 'msiexec''s starts'
  }
  Test-WtDcvCase 'Fetch [W-FETCH-DOWNLOAD]: A download that fails in all 3 tries is exit 1, leaves no part of itself and shows no address' {
    $c = New-WtDcv -Fresh -Change @{ downloads_fail = 9 }
    Assert-WtDcvFetch -Case $c -Exit 1 -Last "DCV fetch: failed; $pinned could not be downloaded in 3 tries: the link at <address>:443 or [<address>] did not answer"
    Assert-WtEqual (Get-WtDcvDownloads $c) 3 'Downloads'
    Assert-WtEqual (Get-WtFetchNames $c) '' 'What is in dcv-fetch'
  }
  Test-WtDcvCase 'Fetch [W-FETCH-LOCK]: While another fetch holds the lock a second does nothing and says so, and one that cannot remove what was left downloads nothing' {
    $c = New-WtDcv -Fresh
    Set-WtFile $c 'state\dcv-fetch.lock' ''
    Set-WtFile $c "state\dcv-fetch\$msiName.part" 'half'
    $held = [IO.File]::Open((Join-Path $c.State 'dcv-fetch.lock'), 'Open', 'ReadWrite', 'None')
    try {
      [void](Assert-WtDcvRun -Case $c -Argument '-Fetch' -Exit 1 -Last 'DCV fetch: failed; another fetch is running on this host, so this one did nothing')
    } finally { $held.Dispose() }
    Assert-WtEqual (Get-WtFetchNames $c) "$msiName.part" 'What the running fetch has there MUST be left'
    Assert-WtEqual (Get-WtDcvDownloads $c) 0 'Downloads'
    $held = [IO.File]::Open((Join-Path (Get-WtFetchFolder $c) "$msiName.part"), 'Open', 'Read', 'None')
    try {
      [void](Assert-WtDcvRun -Case $c -Argument '-Fetch' -Exit 1 -Last ('DCV fetch: failed; ' + (Get-WtFetchFolder $c) + ' could not be removed: a file in it is in use or cannot be deleted; nothing was downloaded'))
    } finally { $held.Dispose() }
    Assert-WtEqual (Get-WtDcvDownloads $c) 0 'Downloads'
  }
  Test-WtDcvCase 'Fetch [W-FETCH-AGENT]: The host''s agent may not run -Fetch, which SYSTEM may' {
    $errors = $null
    $tree = [Management.Automation.Language.Parser]::ParseFile($scriptPath, [ref]$null, [ref]$errors)
    foreach ($name in 'Test-AgentspaceAgentAccount', 'Test-AgentspaceMayRun') {
      $found = @($tree.FindAll({ param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq $name }.GetNewClosure(), $true))
      Assert-WtEqual $found.Count 1 ('Definitions of ' + $name)
      . ([scriptblock]::Create($found[0].Extent.Text))
    }
    $agent = [Environment]::MachineName + '\agent'
    Assert-Wt (-not (Test-AgentspaceMayRun '-Fetch' 'S-1-5-21-1-2-3-1001' $agent)) 'agent MUST be refused -Fetch'
    Assert-Wt (Test-AgentspaceMayRun '-Fetch' 'S-1-5-18' 'NT AUTHORITY\SYSTEM') 'SYSTEM MUST be let run -Fetch'
    Assert-Wt (Test-AgentspaceMayRun '-Start' 'S-1-5-21-1-2-3-1001' $agent) 'agent MUST be let run -Start, which shows that the test can pass'
  }

  Test-WtDcvCase 'D122 [W-FAILEDRULE]: DCV''s own firewall rule is none only when Windows says so, and a look that fails is a failed install; a service is none only when Windows says so too' {
    $remove = { param($body) try { Invoke-WtHostLook -ScriptPath $scriptPath -Names 'Get-AgentspaceHostAnswer', 'Remove-AgentspaceHostFirewallRule' -Call 'Remove-AgentspaceHostFirewallRule' -StandIn @{ 'Get-NetFirewallRule' = $body; 'Remove-NetFirewallRule' = '' } } catch { 'an error' } }
    Assert-WtEqual (& $remove $script:WtLookNone) 0 'With none'
    Assert-WtEqual (& $remove '1') 1 'With one'
    Assert-WtEqual (& $remove $script:WtLookFails) 'an error' 'When the question fails'
    # Windows is asked for two services, and nothing is changed: one that every Windows runs, which the account of this test
    # may have no right to read, and one that is on none.
    $service = { param($name) Invoke-WtHostLook -ScriptPath $scriptPath -Names 'Get-AgentspaceHostService' -Call "Get-AgentspaceHostService '$name'" }
    $said = (& $service 'EventLog').State
    Assert-Wt ($said -cin 'Running', 'unreadable') ("A service that runs was read as '{0}'" -f $said)
    Assert-Wt ($null -eq (& $service 'agentspace-test-none')) 'A service that is not there MUST be none, and not one that could not be read'
  }

  # --- -Install with what -Fetch left --------------------------------------------------------------------------------------------
  Test-WtDcvCase 'Fetched [W-TAKE]: An install takes what was fetched and downloads nothing: msiexec gets it from dcv-work, the log says so and dcv-fetch is gone' {
    $c = New-WtDcvFetched
    # A download now would fail.
    Set-WtDownloadsFail $c 9
    Assert-WtDcvInstalled -Case $c -Downloads 1
    Assert-WtEqual (Get-WtDcvSaid $c $dcvTook) 1 'dcv.log''s line of what was taken'
  }
  Test-WtDcvCase 'Fetched [W-TAKE-HASH] [W-TAKE-PART]: A package of another hash and a .part that a fetch left are thrown away, and the install downloads for itself and succeeds' {
    foreach ($row in @(@($msiName, 'What -Fetch left is thrown away: its SHA-256 is not the pinned one'), @("$msiName.part", 'What -Fetch left is thrown away: it is not whole'))) {
      $c = New-WtDcv -Fresh
      Set-WtFile $c ('state\dcv-fetch\' + $row[0]) 'Another file.'
      Assert-WtDcvInstalled -Case $c -Downloads 1
      Assert-WtEqual (Get-WtDcvSaid $c $row[1]) 1 'dcv.log''s line of what was thrown away'
      Assert-WtEqual (Get-WtDcvSaid $c $dcvTook) 0 'dcv.log''s line of what was taken'
    }
  }
  Test-WtDcvCase 'Fetched [W-AFTER-FAILED]: After a fetch that failed, by its download or by a wrong hash, an install downloads for itself and succeeds' {
    $c = New-WtDcv -Fresh -Change @{ downloads_fail = 3 }
    Assert-WtEqual (Invoke-WtDcv -Case $c -Arguments @('-Fetch')).ExitCode 1 'The failed fetch''s exit code'
    Assert-WtDcvInstalled -Case $c -Downloads 4
    $c = New-WtDcv -Fresh
    Set-WtFile $c 'package.msi' 'Another file.'
    Assert-WtEqual (Invoke-WtDcv -Case $c -Arguments @('-Fetch')).ExitCode 1 'The failed fetch''s exit code'
    Set-WtFile $c 'package.msi' 'The stand-in for the package.'
    Assert-WtDcvInstalled -Case $c -Downloads 2
  }
  Test-WtDcvCase 'Fetched [W-MOVE]: When what was fetched cannot be moved, the install downloads for itself and succeeds, and warns that the fetch folder stays' {
    $c = New-WtDcvFetched
    # Held for reading alone: no rename and no delete of it goes through.
    $held = [IO.File]::Open((Join-Path (Get-WtFetchFolder $c) $msiName), 'Open', 'Read', 'Read')
    try { $r = Invoke-WtDcv -Case $c -Arguments @('-Install') } finally { $held.Dispose() }
    $last = @(Get-WtLines -Text $r.Stdout)[-1]
    Assert-Wt ($r.ExitCode -eq 0 -and $last -ceq $installedNow) ('The answer. ' + (Format-WtRun $r))
    Assert-Wt ($r.Stderr.Contains('agentspace-dcv: warning: ' + (Get-WtFetchFolder $c) + ' could not be removed')) ('The warning of the folder that stays. ' + (Format-WtRun $r))
    Assert-WtEqual (Get-WtDcvDownloads $c) 2 'Downloads of the two runs'
  }
  Test-WtDcvCase 'Fetched [W-NOWAIT]: An install that would download waits while a fetch holds its lock, and then takes what it left' {
    $c = New-WtDcvFetched
    $held = [IO.File]::Open((Join-Path $c.State 'dcv-fetch.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
    $run = $null
    try {
      try {
        $run = Start-WtDcv -Case $c -Arguments @('-Install')
        # Under the seam the wait ends after 10 seconds. The log is read while the script writes it, so a read that
        # fails is made again.
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $there = $false
        while (-not $there) {
          Assert-Wt (-not $run.Process.HasExited -and $clock.Elapsed.TotalSeconds -lt 120) 'The install MUST say that it waits for the fetch, and go on running'
          Start-Sleep -Milliseconds 300
          try {
            # Shared with the writer: a line that the script cannot append while it is read would be lost.
            $stream = [IO.FileStream]::new((Join-Path $c.State 'dcv.log'), 'Open', 'Read', 'ReadWrite')
            try { $there = [IO.StreamReader]::new($stream).ReadToEnd().Contains($dcvWaiting) } finally { $stream.Dispose() }
          } catch [IO.IOException] { }
        }
        Start-Sleep -Seconds 3
        Assert-Wt (-not $run.Process.HasExited) 'The install MUST wait for the fetch'
        Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'msiexec-calls.txt').Count) 0 'msiexec''s starts while the fetch runs'
      } finally {
        $held.Dispose()
      }
      Assert-Wt ($run.Process.WaitForExit(300000)) 'The install MUST end once the fetch has'
    } finally {
      # The process this case started, alone.
      if ($null -ne $run -and -not $run.Process.WaitForExit(30000)) { $run.Process.Kill($true) }
    }
    Assert-WtEqual (@(Get-WtLines -Text $run.Out.Result)[-1]) $installedNow 'The install''s last line'
    Assert-WtEqual $run.Process.ExitCode 0 'The install''s exit code'
    Assert-WtEqual (Get-WtDcvDownloads $c) 1 'Downloads of the two runs'
    Assert-WtEqual (Get-WtDcvSaid $c $dcvTook) 1 'dcv.log''s line of what was taken'
  }
  Test-WtDcvCase 'Fetched [W-WAIT-END]: A fetch that does not end in the wait is left to itself: the install downloads for itself, succeeds and leaves the fetch folder' {
    $c = New-WtDcvFetched
    $held = [IO.File]::Open((Join-Path $c.State 'dcv-fetch.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
    try { [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last $installedNow) } finally { $held.Dispose() }
    Assert-WtEqual (Get-WtDcvDownloads $c) 2 'Downloads of the two runs'
    Assert-WtEqual (Get-WtDcvSaid $c 'The -Fetch did not end in 10 seconds, so nothing of it is taken') 1 'dcv.log''s line of the wait''s end'
    Assert-WtEqual (Get-WtDcvSaid $c $dcvTook) 0 'dcv.log''s line of what was taken'
    Assert-WtEqual (Get-WtFetchNames $c) $msiName 'dcv-fetch MUST be left while a fetch holds the lock'
  }
  Test-WtDcvCase 'Fetched [W-CLEAN]: An install that has nothing to do removes the fetch folder, and while a fetch holds the lock it leaves it and does not wait' {
    $done = "DCV install: done; DCV runs and listens on $both; $wasRunning$there"
    $c = New-WtDcv
    Set-WtFile $c "state\dcv-fetch\$msiName.part" 'x'
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last $done)
    Assert-Wt (-not (Test-Path -LiteralPath (Get-WtFetchFolder $c))) 'dcv-fetch MUST be gone after an install'
    Set-WtFile $c "state\dcv-fetch\$msiName.part" 'x'
    $held = [IO.File]::Open((Join-Path $c.State 'dcv-fetch.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
    try { [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last $done) } finally { $held.Dispose() }
    Assert-WtEqual (Get-WtFetchNames $c) "$msiName.part" 'dcv-fetch MUST be left while a fetch holds the lock'
    Assert-WtEqual (Get-WtDcvSaid $c $dcvWaiting) 0 'An install with nothing to download MUST NOT wait for a fetch'
  }
  Test-WtDcvCase 'Fetched [W-CHECK-FETCH]: A check answers the same whatever a fetch left or is doing, and changes nothing of it' {
    $c = New-WtDcv -Fresh
    Assert-WtCheckFails $c 'DCV is not installed'
    Assert-WtDcvFetch -Case $c
    $before = Get-WtSnapshot -Path (Get-WtFetchFolder $c)
    Assert-WtCheckFails $c 'DCV is not installed'
    $works = New-WtDcv
    $held = @(foreach ($case in @($c, $works)) { [IO.File]::Open((Join-Path $case.State 'dcv-fetch.lock'), 'OpenOrCreate', 'ReadWrite', 'None') })
    try {
      Assert-WtCheckFails $c 'DCV is not installed'
      [void](Assert-WtDcvRun -Case $works -Argument '-Check' -Exit 0 -Last ($passed + $both))
    } finally {
      foreach ($one in $held) { $one.Dispose() }
    }
    Assert-WtEqual (Get-WtSnapshot -Path (Get-WtFetchFolder $c)) $before 'dcv-fetch'
  }

  # --- Windows Installer busy (#0650, P3) ----------------------------------------------------------------------------------------
  Test-WtDcvCase 'msiexec [W-BUSY-FROM]: The wait for a busy Windows Installer counts from the first 1618, so a slow first try is still tried again' {
    $c = New-WtDcv -Fresh -MsiExit 1618
    Set-WtFile $c 'msi-exit-2.txt' "0`r`n"
    # The first msiexec takes longer than the whole wait under the seam, which is 2 seconds.
    Set-WtFile $c 'slow.txt' 'x'
    [void](Assert-WtDcvRun -Case $c -Argument '-Install' -Exit 0 -Last $installedNow)
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'msiexec-calls.txt').Count) 2 'msiexec''s starts'
  }

  # --- The arguments, the seam and the log ----------------------------------------------------------------------------------------------
  Test-WtDcvCase 'Arguments: Anything but one of the five forms is one line on stderr and exit 2, with nothing done' {
    foreach ($bad in @(@(), @('-Check', '-Start'), @('-Install', '-Install'), @('-Restart'), @('-Stop', '-Start'), @('check'), @('-Check', '-Gpu', 'l4'), @('-Fetch', '-Install'), @('-Fetch', '-Fetch'))) {
      $c = New-WtDcv -Fresh -NoState
      $r = Invoke-WtDcv -Case $c -Arguments $bad
      Assert-Wt ($r.ExitCode -eq 2 -and $r.Stdout -eq '' -and $r.Stderr.Trim() -ceq 'agentspace-dcv: give -Check, -Install, -Fetch, -Start or -Stop, exactly one, and nothing else; nothing was done') ('The answer. ' + (Format-WtRun $r))
      Assert-Wt (-not (Test-Path -LiteralPath $c.State)) 'No state folder MAY be made'
    }
  }
  Test-WtDcvCase 'Seam [W-SEAM]: Set in part, or with facts that cannot be read or that name a path outside the facts'' folder, the script does nothing' {
    $c = New-WtDcv -Fresh
    $names = 'AGENTSPACE_DCV_STATE, AGENTSPACE_DCV_FACTS'
    # The script itself MUST NOT be started here with a variable of its seam unset: a copy cut after its guard is.
    $cut = New-WtGuardOnlyCopy -TestHome $testHome -Path $scriptPath
    foreach ($one in @(@{ AGENTSPACE_DCV_STATE = $c.State; POWERSHELL_TELEMETRY_OPTOUT = '1' }, @{ AGENTSPACE_DCV_FACTS = $c.FactsPath; POWERSHELL_TELEMETRY_OPTOUT = '1' })) {
      $r = Invoke-WtScript -TestHome $testHome -ScriptPath $cut -Seam $one -Arguments @('-Check')
      Assert-Wt ($r.ExitCode -eq 1 -and $r.Stdout -eq '' -and $r.Stderr.Trim() -ceq "agentspace-dcv: $names are set together or not at all; nothing was done") ('The answer. ' + (Format-WtRun $r))
    }
    $outside = Join-Path (New-WtCase -TestHome $testHome) 'dcv.cmd'
    foreach ($bad in @('', 'no JSON', '[]', @{ dcv = $outside }, @{ msiexec = 'msiexec.exe' }, @{ tailscale = $null }, @{ netstat = (Join-Path $c.Dir '..\netstat.cmd') }, @{ host = (Join-Path $c.Dir 'none.ps1') }, @{ sha256 = 'x' })) {
      $text = $bad
      if ($bad -is [hashtable]) { $f = [ordered]@{}; foreach ($k in $c.Facts.Keys) { $f[$k] = $c.Facts[$k] }; foreach ($k in $bad.Keys) { $f[$k] = $bad[$k] }; $text = ConvertTo-Json -InputObject $f }
      Set-WtFile $c 'facts.json' $text
      foreach ($argument in @('-Install')) {
        $r = Invoke-WtDcv -Case $c -Arguments @($argument)
        Assert-Wt ($r.ExitCode -eq 1 -and $r.Stdout -eq '' -and $r.Stderr.Trim() -ceq ("agentspace-dcv: $($c.FactsPath) cannot be read as the test's facts; nothing was done")) ('The answer. ' + (Format-WtRun $r))
      }
    }
    Assert-WtNoInstall $c
    Assert-WtEqual (@(Get-WtNames -Path $c.State).Count) 0 'The state folder''s files'
  }
  Test-WtDcvCase 'Log: Each line has its time in UTC, and a log past 1 MiB is kept as dcv.log.1' {
    $c = New-WtDcv
    Set-WtFile $c 'state\dcv.log' ('x' * 1048577)
    [void](Assert-WtDcvRun -Case $c -Argument '-Start' -Exit 0 -Last "DCV start: done; DCV runs and listens on $both; $wasRunning")
    Assert-WtEqual (Get-Item -LiteralPath (Join-Path $c.State 'dcv.log.1')).Length 1048577 'dcv.log.1''s length'
    foreach ($line in Get-WtDcvLog $c) { Assert-Wt ($line -cmatch '^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ [A-Zm]') 'A line of dcv.log MUST start with its time' }
  }

  # --- What only the script's text can show here ----------------------------------------------------------------------------------------------
  $errors = $null
  $ast = [Management.Automation.Language.Parser]::ParseFile($scriptPath, [ref]$null, [ref]$errors)
  $seamIf = @($ast.EndBlock.Statements | Where-Object { $_ -is [Management.Automation.Language.IfStatementAst] -and $_.Clauses[0].Item1.Extent.Text -ceq '$underSeam' })
  Test-WtDcvCase 'Text [W-REACH]: Everything that touches Windows is in the functions the seam replaces, which the script defines only when its seam is unset' {
    Assert-WtEqual $seamIf.Count 1 'The top-level tests of $underSeam alone'
    $real = $seamIf[0].ElseClause
    $isFunction = { $args[0] -is [Management.Automation.Language.FunctionDefinitionAst] }
    $defined = @($real.FindAll($isFunction, $true) | ForEach-Object { $_.Name } | Sort-Object)
    Assert-Wt ($defined.Count -ge 20) 'The parser MUST find the functions'
    Assert-WtEqual (@($ast.FindAll($isFunction, $true) | Where-Object { $_.Name -like '*-AgentspaceHost*' }).Count) $defined.Count 'The functions named *-AgentspaceHost* in the whole script'
    $calls = @($ast.FindAll({ $args[0] -is [Management.Automation.Language.CommandAst] }, $true))
    $inside = { param($node) $node.Extent.StartOffset -ge $real.Extent.StartOffset -and $node.Extent.EndOffset -le $real.Extent.EndOffset }
    $used = @($calls | Where-Object { -not (& $inside $_) } | ForEach-Object { $_.GetCommandName() } | Where-Object { $_ -like '*-AgentspaceHost*' } | Sort-Object -Unique)
    $standIns = @([Management.Automation.Language.Parser]::ParseInput($hostText, [ref]$null, [ref]$null).FindAll($isFunction, $true) | ForEach-Object { $_.Name })
    foreach ($name in $used) { Assert-Wt ($defined -ccontains $name -and $standIns -ccontains $name) ($name + ' MUST be defined for a host and in the test''s host.ps1') }
    # Outside them, only commands that touch files, text and time.
    $allowed = @('Get-Item', 'Move-Item', 'Test-Path', 'Get-Content', 'ConvertFrom-Json', 'Where-Object', 'ForEach-Object', 'Join-Path', 'Start-Sleep', 'Remove-Item', 'New-Item', 'Get-FileHash', 'Out-Null')
    $own = @($ast.FindAll($isFunction, $true) | ForEach-Object { $_.Name })
    $rest = @($calls | Where-Object { -not (& $inside $_) } | ForEach-Object { $n = $_.GetCommandName(); if ($null -eq $n) { $_.Extent.Text } else { $n } } | Where-Object { $allowed -notcontains $_ -and $own -notcontains $_ } | Sort-Object -Unique)
    Assert-WtEqual ($rest -join '|') '. $facts.host' 'Every other command outside the functions'
    foreach ($node in $ast.FindAll({ $args[0] -is [Management.Automation.Language.TypeExpressionAst] }, $true)) {
      if ($node.TypeName.FullName -match 'Registry|Mutex|DriveInfo|ServiceController') { Assert-Wt (& $inside $node) ($node.TypeName.FullName + ' MUST be used in those functions alone') }
    }
    foreach ($node in $ast.FindAll({ $args[0] -is [Management.Automation.Language.StringConstantExpressionAst] }, $true)) {
      if ($node.Value -match '^[A-Za-z]:\\' -and -not (& $inside $node)) { Assert-WtEqual $node.Value $taskCommand 'The one path of the machine outside them, which is only compared' }
    }
  }
  $code = (@($ast.EndBlock.Extent.Text -split "`r?`n" | Where-Object { $_ -notmatch '^\s*#' }) -join "`n")
  Test-WtDcvCase 'Text [W-SAME] [W-SAME-RULE]: Both scripts make the same layout text for the same size, and take the same sizes' {
    $isFunction = { $args[0] -is [Management.Automation.Language.FunctionDefinitionAst] }
    $setup = [Management.Automation.Language.Parser]::ParseFile((Join-Path (Split-Path -Parent $scriptPath) 'agentspace-desktop-setup.ps1'), [ref]$null, [ref]$null)
    foreach ($one in @(@($setup, 'ConvertTo-DesktopSize'), @($setup, 'Format-DesktopDcvLayout'), @($setup, 'Test-DesktopSizeRule'), @($ast, 'Set-AgentspaceKeptLayout'))) {
      $found = @($one[0].FindAll($isFunction, $true) | Where-Object { $_.Name -ceq $one[1] })
      Assert-WtEqual $found.Count 1 ('Definitions of ' + $one[1])
      . ([scriptblock]::Create($found[0].Extent.Text))
    }
    $table = @($ast.EndBlock.Statements | Where-Object { $_ -is [Management.Automation.Language.AssignmentStatementAst] -and $_.Left.Extent.Text -ceq '$dcvSettings' })
    Assert-WtEqual $table.Count 1 'Settings'' tables'
    $taken = @('640x480', '1280x720', '1720x1440', '1920x1080', '3840x2160', '4096x2160', '4096x1152')
    foreach ($size in $taken + @('638x480', '640x478', '641x480', '640x481', '4098x2160', '4096x2162', '4096x1150', '4096x480')) {
      $dcvSettings = @()
      . ([scriptblock]::Create("`$dcvOwner = 'agent'`n" + $table[0].Extent.Text))
      function Get-AgentspaceHostKeptSize { return "$size`n" }
      Set-AgentspaceKeptLayout
      $mine = @($dcvSettings | Where-Object { $_[1] -ceq 'console-session-default-layout' })
      $wanted = ConvertTo-DesktopSize $size
      Assert-WtEqual (Test-DesktopSizeRule $wanted) ($taken -ccontains $size) ('Whether the desktop may have ' + $size)
      if ($taken -cnotcontains $size) { $wanted = ConvertTo-DesktopSize '1920x1080' }
      Assert-WtEqual $mine[0][3] (Format-DesktopDcvLayout $wanted) ('The layout for ' + $size)
    }
  }
  Test-WtDcvCase 'Text: The pin is the version''s own link, and the hash the page gives' {
    foreach ($text in @('$DcvVersion = ''2026.0''', '$DcvBuild = ''26285''', '$DcvSha256 = ''ad5872981048626af14049ac2961d2c9727bec8f6d525daa8798dafb798f144a''', '$packageSha256 = $DcvSha256')) { Assert-Wt $code.Contains($text) ('The script MUST hold ' + $text) }
  }
  Test-WtDcvCase 'Text [W-PIN]: The pin and the settings are those of operator.md''s two tables' {
    $page = [IO.File]::ReadAllText((Join-Path $script:WtRepoRoot 'docs\operator.md')).Replace("`r`n", "`n")
    $from = $page.IndexOf("`n### The desktop's viewer (DCV)`n", [StringComparison]::Ordinal)
    Assert-Wt ($from -ge 0) 'operator.md MUST hold the part The desktop''s viewer (DCV)'
    $part = $page.Substring($from + 1, $page.IndexOf("`n### ", $from + 5, [StringComparison]::Ordinal) - $from - 1)
    $rows = @($part -split "`n" | Where-Object { $_.StartsWith('| ', [StringComparison]::Ordinal) } | ForEach-Object { , @($_.Trim('|', ' ') -split ' \| ') })
    $pin = @{}
    foreach ($row in $rows) { if ($row[0] -like 'DCV *' -and $row.Count -eq 2) { $pin[$row[0]] = $row[1].Trim('`') } }
    $said = @{}
    foreach ($name in @('DcvVersion', 'DcvBuild', 'DcvSha256', 'DcvUrl')) {
      Assert-Wt ($code -cmatch ('(?m)^\$' + $name + ' = ''([^'']+)''$')) ('$' + $name + ' MUST be a text at the top')
      $said[$name] = $Matches[1]
    }
    Assert-WtEqual ($said.DcvVersion + '-' + $said.DcvBuild) $pin['DCV version'] 'The version'
    Assert-WtEqual $said.DcvSha256 $pin['DCV SHA-256'] 'The SHA-256'
    Assert-WtEqual $said.DcvUrl $pin['DCV file'] 'The link'
    Assert-Wt ($said.DcvUrl.Contains($said.DcvVersion + '-' + $said.DcvBuild)) 'The link MUST be the version''s own'
    # Each row's key, name and value, but for the two lists of addresses, whose value is the host's.
    $table = @($rows | Where-Object { $_.Count -eq 4 -and $_[1] -notlike '*listen-endpoints*' -and $_[0].StartsWith('`') } | ForEach-Object { ($_[0..2] | ForEach-Object { $_.Trim('`') }) -join '|' } | Sort-Object)
    $mine = @([regex]::Matches($code, "(?m)^    @\('([^']+)', '([^']+)', '(?:DWord|String)', (.+?)\),?$") | ForEach-Object {
      $value = $_.Groups[3].Value
      if ($value -ceq '$dcvOwner') { $value = 'agent' } elseif ($value.StartsWith("'")) { $value = $value.Substring(1, $value.Length - 2).Replace("''", "'") }
      $_.Groups[1].Value + '|' + $_.Groups[2].Value + '|' + $value
    } | Sort-Object)
    Assert-WtEqual $mine.Count 10 'The script''s settings'
    Assert-WtEqual ($mine -join "`n") ($table -join "`n") 'The settings'
  }
  Test-WtDcvCase 'Text [W-BUSY]: On a host a busy Windows Installer is tried again every 3 seconds, for 300 seconds, and a running fetch is waited for for 300 seconds' {
    foreach ($text in '$busyPauseSeconds = 3', '$busyWaitSeconds = 300', '$fetchWaitSeconds = 300') { Assert-Wt ($code -cmatch ('(?m)^' + [regex]::Escape($text) + '$')) ('The script MUST hold ' + $text) }
  }
  Test-WtDcvCase 'Text: What a host is told, that no case here can run: sc.exe''s orders, the server''s own process, the driver''s date, the settings'' key, the rule''s name, the task and the mutex' {
    foreach ($text in @('''C:\Windows\System32\sc.exe''', '@(''config'', $dcvService, ''start='', ''demand'')', '@(''failure'', $dcvService, ''reset='', [string]$recoveryResetSeconds, ''actions='', $steps)', '@(''failureflag'', $dcvService, ''1'')',
        '@(''queryex'', $dcvService)', '[System.Diagnostics.Process]::GetProcessById([int]$Matches[1])', '''DEVPKEY_Device_InstallDate''', '$_.PNPClass -ceq ''Display''',
        '[Microsoft.Win32.Registry]::Users.CreateSubKey(''S-1-5-18\Software\GSettings\com\nicesoftware\dcv\'' + $Key)', '[Microsoft.Win32.Registry]::Users.OpenSubKey(''S-1-5-18\Software\GSettings\com\nicesoftware\dcv\'' + $Key)',
        'Get-NetFirewallRule -DisplayName ''NICE DCV Server (In)''', '''Global\_MSIExecute''', '-TaskPath ''\agentspace\'' -TaskName ''agentspace-dcv-start''', '(New-ScheduledTaskTrigger -AtStartup)', '-UserId ''SYSTEM'' -LogonType ServiceAccount -RunLevel Highest', '-ExecutionTimeLimit (New-TimeSpan -Minutes 10)', '$pwsh7Path = ''' + $taskCommand + '''', '$taskArguments = ''' + $taskArguments + '''',
        '$recoveryDelays = @(5000, 5000, 10000)', '$recoveryResetSeconds = 86400', '$dcvExe = ''C:\Program Files\NICE\DCV\Server\bin\dcv.exe''', '$tailscaleExe = ''C:\Program Files\Tailscale\tailscale.exe''', '$msiexecExe = ''C:\Windows\System32\msiexec.exe''')) {
      Assert-Wt $code.Contains($text) ('The script MUST hold ' + $text)
    }
    Assert-Wt (-not $code.Contains('DISABLE_FIREWALL')) 'DISABLE_FIREWALL MUST NOT be given'
  }
  Test-WtDcvCase 'Text [W-SUM]: The limits a check, a start and a stop can use up end inside 60, 180 and 60 seconds, and a server that is to stay down is looked at for longer than its recovery takes' {
    $n = @{}
    foreach ($name in @('cimLimitSeconds', 'dcvLimitSeconds', 'tailscaleLimitSeconds', 'toolLimitSeconds', 'stopLimitSeconds', 'tailscaleWaitSeconds', 'startLockSeconds', 'serverStopSeconds', 'serverEndSeconds', 'startEndSeconds', 'recoveryWaitSeconds', 'checkEndSeconds', 'stopAskSeconds')) {
      Assert-Wt ($code -cmatch ('(?m)^\$' + $name + ' = (\d+)$')) ('$' + $name + ' MUST be a number at the top')
      $n[$name] = [int]$Matches[1]
    }
    $stop = $n.stopLimitSeconds
    # Two queries of Windows, the second with a second of its own, and those for the driver's date in what is left;
    # dcv.exe, tailscale.exe twice, netstat.exe, schtasks.exe and sc.exe.
    $check = $n.cimLimitSeconds + 1 + ($n.dcvLimitSeconds + $stop) + 2 * ($n.tailscaleLimitSeconds + $stop) + 3 * ($n.toolLimitSeconds + $stop)
    Assert-WtEqual $check 51 'A check''s limits, in seconds, as operator.md gives them'
    # The version is asked for in what is left of that same sum.
    Assert-WtEqual $n.checkEndSeconds $check 'The end of a check''s last ask, in seconds'
    # With a hung server: the wait and its last answer of tailscale.exe, two asks that began before the wait's end;
    # the other start's lock; the viewers' ask; the stop, which holds sc.exe's own limit; sc.exe for the process's
    # ID, and the end; the start; and the last look.
    Assert-Wt ($n.serverStopSeconds / 2 -ge $n.toolLimitSeconds + $stop) 'Half of the stop''s limit MUST hold sc.exe''s, since the other half can go to a server that is still starting'
    # A stop that is to last: the stop, sc.exe for the process's ID, the end, the look for one that comes back, and
    # its stop.
    $down = $n.serverStopSeconds + ($n.toolLimitSeconds + $stop) + $n.serverEndSeconds + $n.recoveryWaitSeconds + $n.serverStopSeconds
    Assert-Wt ($code -cmatch '(?m)^\$recoveryDelays = @\(([0-9, ]+)\)$') '$recoveryDelays MUST be numbers at the top'
    Assert-Wt ($n.recoveryWaitSeconds -gt (@($Matches[1] -split ', ' | ForEach-Object { [int]$_ }) | Measure-Object -Maximum).Maximum / 1000) 'The look MUST be longer than the recovery''s longest delay'
    $start = $n.tailscaleWaitSeconds + $n.tailscaleLimitSeconds + $stop + $n.startLockSeconds + ($n.dcvLimitSeconds + $stop) + $n.serverStopSeconds + ($n.toolLimitSeconds + $stop) + $n.serverEndSeconds + ($n.toolLimitSeconds + $stop)
    # At its longest it then finds the server on another address.
    $start = [Math]::Max($start + 3, $n.startEndSeconds) + $n.toolLimitSeconds + $stop + $down
    Assert-WtEqual $start 170 'A start''s limits, in seconds, as operator.md gives them'
    Assert-WtEqual ($n.stopAskSeconds + $n.startLockSeconds + $down) 52 'A stop''s limits, in seconds, as operator.md gives them'
  }

  Test-WtCase ('Seam: Nothing was written outside the throwaway home' + $(if ($Shard -gt 0) { ', by part ' + $Shard })) { Assert-WtRealMarkUnchanged -Before $realBefore }
} finally {
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
