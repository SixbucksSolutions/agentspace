#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Tests box/windows/agentspace-desktop-setup.ps1 (E1.15-T01-S05, #0548; D206 P1, P2, P4, N2), written from
# docs/operator.md, "The signed-in desktop" and "The tests' seams".
#
# THIS SCRIPT SETS A PASSWORD, THE SIGN-IN AND THE SCREENS OF THE MACHINE IT RUNS ON, so no case and no plant MAY run
# it with its seam unset, but the one refusal, which runs -Check, the form that changes nothing, and only after the
# guard was read from the parse tree and found right. AGENTSPACE_DESKTOP_SETUP_STANDIN names a stand-in this file
# writes, which defines every function that touches the machine over a state in a JSON file and logs each call. The
# real ones are then not defined at all, which one case reads from the parse tree.
#
# What no case here shows, a live check on a GPU host does: that the real functions do what their names say. Their
# compiled part is compiled here and never called. A label in brackets names the plant that fails the case.
param([string]$ScriptDir = '', [string]$Only = '')

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only

$scriptPath = Join-Path (Resolve-WtScriptDir $ScriptDir) 'agentspace-desktop-setup.ps1'
$testHome = New-WtHome
$standIn = Join-Path $testHome.Root 'standin.ps1'
# PowerShell's own telemetry can hold its start for a minute when the home is moved, so it is off for what runs here.
$noTelemetry = '1'

# The stand-in. The state's file is beside the case's log, both named by variables no script reads but this one.
$standInText = @'
$wtStatePath = $env:WT_STATE
[IO.File]::WriteAllText($env:WT_LOG + '.pid', [string]$PID)
function Read-WtState { return [IO.File]::ReadAllText($wtStatePath) | ConvertFrom-Json -AsHashtable }
function Edit-WtState([string]$Name, $Value) { $s = Read-WtState; $s[$Name] = $Value; [IO.File]::WriteAllText($wtStatePath, ($s | ConvertTo-Json -Depth 6)) }
function Add-WtLog([string]$Line) { [IO.File]::AppendAllText($env:WT_LOG, $Line + "`n") }

# The device list reads from an uptime on.
function Assert-WtDeviceList { $s = Read-WtState; if ($s.uptime -lt $s.listFrom) { throw 'The device list could not be read' } }
function Get-DesktopGpu { Assert-WtDeviceList; $s = Read-WtState; if ($s.uptime -lt $s.gpuFrom) { return 'broken' }; return $s.gpu }
function Get-DesktopBasicAdapter { Assert-WtDeviceList; return (Read-WtState).basic }
function Disable-DesktopBasicAdapter { Add-WtLog 'set basic off'; $s = Read-WtState; if ($s.adapterStays) { return }; Edit-WtState 'basic' 'off'; Edit-WtState 'screens' @($s.screens | Where-Object { $_.Id -notlike 'PCI\VEN_1D0F*' }) }
function Enable-DesktopBasicAdapter { Add-WtLog 'set basic on'; Edit-WtState 'basic' 'on' }

function Get-DesktopSecretState { return (Read-WtState).secret }
function New-DesktopSecret { Add-WtLog 'set secret'; Edit-WtState 'secret' 'refused'; Write-Output (Read-WtState).password }
function Set-DesktopAccountPassword {
  Add-WtLog 'set password'
  $s = Read-WtState
  if ($s.passwordFails) { throw ('The password ' + $s.password + ' was refused') }
  Edit-WtState 'secret' $s.afterPassword
  Write-Output $s.password
}
function Test-DesktopMarker { return (Read-WtState).marker }
function Write-DesktopMarker { Add-WtLog 'set marker'; Edit-WtState 'marker' $true }

function Get-DesktopSetting([string]$Path, [string]$Name) { return (Read-WtState).registry[$Path + '|' + $Name] }
function Set-DesktopSetting([string]$Path, [string]$Name, $Value, [string]$Type) { Add-WtLog "set registry $Name $Type"; $r = (Read-WtState).registry; $r[$Path + '|' + $Name] = $Value; Edit-WtState 'registry' $r }
function Remove-DesktopSetting([string]$Path, [string]$Name) { Add-WtLog "set registry $Name gone"; $r = (Read-WtState).registry; $r.Remove($Path + '|' + $Name); Edit-WtState 'registry' $r }

function Read-DesktopBootNote([string]$Name) { return (Read-WtState).notes[$Name] }
function Write-DesktopBootNote([string]$Name, [string]$Text) { Add-WtLog "note $Name $($Text -replace '^\d+ ', '')"; $n = (Read-WtState).notes; $n[$Name] = $Text; Edit-WtState 'notes' $n }

function Get-DesktopUptime { return [long](Read-WtState).uptime }
function Start-DesktopWait([int]$Seconds) {
  Add-WtLog "wait $Seconds"
  $s = Read-WtState
  $now = $s.uptime + $Seconds
  Edit-WtState 'uptime' $now
  # A size and a screen that Windows puts back, and the screens as they are from a time on.
  if ($s.sizeBack.Count) { Edit-WtState 'screens' @($s.sizeBack); Edit-WtState 'sizeBack' @() }
  if ($s.gone.Count) { Edit-WtState 'screens' @(@($s.screens) + @($s.gone)); Edit-WtState 'gone' @() }
  foreach ($a in $s.arrivals) { if ($a.At -gt $s.uptime -and $a.At -le $now) { Edit-WtState 'screens' @($a.Screens) } }
}
function Test-DesktopSignedIn { $s = Read-WtState; return $s.signedIn -and $s.uptime -ge $s.signedInFrom }

function Test-DesktopPart([string]$Part) { return (Read-WtState).wrong -notcontains $Part }
function Set-DesktopPart([string]$Part) { Add-WtLog "set part $Part"; $s = Read-WtState; if ($s.stuck -cne $Part) { Edit-WtState 'wrong' @($s.wrong | Where-Object { $_ -cne $Part }) } }

function Get-DesktopScreens { return @((Read-WtState).screens | ForEach-Object { [pscustomobject]$_ }) }
function Set-DesktopScreenSize([string]$Name, [int]$Width, [int]$Height) {
  Add-WtLog "set size $Name $Width $Height"
  $s = Read-WtState
  if (-not $s.offers -or $s.uptime -lt $s.offersFrom) { return -2 }
  if ($s.sizeSlips -and -not $s.sizeBack.Count) { Edit-WtState 'sizeBack' @((Read-WtState).screens) }
  foreach ($one in $s.screens) { if ($one.Name -ceq $Name) { $one.Width = $Width; $one.Height = $Height } }
  Edit-WtState 'screens' @($s.screens)
  return 0
}
function Disable-DesktopScreen([string]$Name, [string]$Keep) {
  Add-WtLog "set screen $Name off, keep $Keep"
  $s = Read-WtState
  if ($s.offCode -ne 0) { return $s.offCode }
  $out = @($s.screens | Where-Object { $_.Name -ceq $Name })
  $left = @($s.screens | Where-Object { $_.Name -cne $Name })
  # The primary screen goes to the one that is kept, which MUST be on and be another; Windows refuses it otherwise.
  if ($out[0].Primary) {
    $next = @($left | Where-Object { $_.Name -ceq $Keep })
    if ($next.Count -ne 1) { return -5 }
    Add-WtLog "set primary $Keep"
    $next[0].Primary = $true
  }
  Edit-WtState 'screens' $left
  if ($s.comesBack) { Edit-WtState 'gone' $out }
  return 0
}
function Get-DesktopWallpaper { return (Read-WtState).wallpaper }
function Set-DesktopPlainBackground { Add-WtLog 'set plain background'; if (-not (Read-WtState).wallpaperStays) { Edit-WtState 'wallpaper' '' } }
function Remove-DesktopWallpaperImage([string]$Path) { Add-WtLog "set image gone $Path" }
function Read-DesktopLaunchConfig { return [string](Read-WtState).config }
function Write-DesktopLaunchConfig([string]$Text) { Add-WtLog 'set config'; Edit-WtState 'config' $Text }
function Test-DesktopWallpaperShortcut { return (Read-WtState).shortcut }
function Remove-DesktopWallpaperShortcut { Add-WtLog 'set shortcut gone'; Edit-WtState 'shortcut' $false }
function Disable-DesktopSaver {
  $s = Read-WtState
  if ($s.saverFails -gt 0) { Add-WtLog 'saver refused'; Edit-WtState 'saverFails' ($s.saverFails - 1); throw 'The screen saver was refused' }
  Add-WtLog 'set saver off'
}
'@
Write-WtText -TestHome $testHome -Path $standIn -Text $standInText

$winlogon = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
$system = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System'
$reliability = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\Reliability'
# Every registry value operator.md says the desktop has, and its type.
$rows = @(
  @("$winlogon|AutoAdminLogon", '1', 'String'), @("$winlogon|DefaultUserName", 'agent', 'String'), @("$winlogon|DefaultDomainName", '.', 'String'),
  @("$system|InactivityTimeoutSecs", 0, 'DWord'), @("$system|EnableFirstLogonAnimation", 0, 'DWord'),
  @('HKLM:\SOFTWARE\Microsoft\ServerManager|DoNotOpenServerManagerAtLogon', 1, 'DWord'),
  @('HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE|DisablePrivacyExperience', 1, 'DWord'),
  @("$reliability|ShutdownReasonOn", 0, 'DWord'), @("$reliability|ShutdownReasonUI", 0, 'DWord')
)
$partNames = @('never-expires', 'power', 'network-question', 'server-manager', 'firewall-question', 'command-task', 'screen-task')

# The screens as Windows gives them on a GPU host: the L4's, DCV's own, the basic adapter's and Windows' plain fallback.
function New-WtScreen([string]$Name, [int]$Width = 1920, [int]$Height = 1080, [bool]$Primary = $false) {
  $ids = @{ L4 = 'PCI\VEN_10DE&DEV_27B8&SUBSYS_00000000&REV_A1'; DCV = 'AWSIddDriver'; BASIC = 'PCI\VEN_1D0F&DEV_1111&SUBSYS_00000000&REV_00'; PLAIN = 'ROOT\BasicDisplay'; OTHER = 'ROOT\SOMETHING' }
  $words = @{ L4 = 'NVIDIA L4'; DCV = 'AWS Indirect Display Device'; BASIC = 'Microsoft Basic Display Adapter'; PLAIN = 'Microsoft Basic Display Driver'; OTHER = 'Some other screen' }
  return @{ Name = $Name; Id = $ids[$Name]; Words = $words[$Name]; Primary = $Primary; Width = $Width; Height = $Height }
}
# EC2Launch's configuration as a host has it, with CRLF, a comment and a byte that is no ASCII, each character one byte.
$configHead = "version: 1.0`r`n# caf$([char]0xC3)$([char]0xA9)`r`nconfig:`r`n  - stage: preReady`r`n    tasks:`r`n"
$configFirst = "      - task: activateWindows`r`n        inputs:`r`n          activation:`r`n            type: amazon`r`n"
$configTask = "      - task: setWallpaper`r`n        inputs:`r`n          attributes:`r`n            - hostName`r`n            - instanceId`r`n`r`n# A note`r`n          path: C:\Windows\Web\Wallpaper\Windows\img0.jpg`r`n"
$configLast = "      - task: setAdminAccount`r`n        inputs:`r`n          password:`r`n            type: random`r`n"
$configEnd = "  - stage: postReady`r`n    tasks:`r`n      - task: startSsm`r`n"

# A case's state. By default it is a host that works, set up before this boot, 10 minutes after it.
function New-WtSetup {
  param([hashtable]$Change = @{})
  $dir = New-WtCase -TestHome $testHome
  $registry = @{}
  foreach ($r in $rows) { $registry[$r[0]] = $r[1] }
  $s = @{
    gpu = 'works'; gpuFrom = 0; basic = 'off'; secret = 'works'; afterPassword = 'works'; passwordFails = $false; password = ('Pw-' + [guid]::NewGuid().ToString('N')); marker = $true
    registry = $registry; notes = @{ Screen = ('{0} right 1920 by 1080' -f ((Get-WtUnixNow) - 500)) }; uptime = 600; signedIn = $true; signedInFrom = 0; wrong = @(); stuck = ''
    screens = @(New-WtScreen 'L4'); offers = $true; offersFrom = 0; offCode = 0; comesBack = $false; gone = @(); arrivals = @(); adapterStays = $false
    listFrom = 0; sizeSlips = $false; sizeBack = @(); saverFails = 0
    wallpaper = 'C:\Users\Public\own.jpg'; wallpaperStays = $false; config = ($configHead + $configFirst + $configLast + $configEnd); shortcut = $false
  }
  foreach ($k in $Change.Keys) { $s[$k] = $Change[$k] }
  $c = [pscustomobject]@{ Dir = $dir; State = (Join-Path $dir 'state.json'); Log = (Join-Path $dir 'log.txt'); Password = $s.password }
  Write-WtText -TestHome $testHome -Path $c.State -Text ($s | ConvertTo-Json -Depth 6)
  Write-WtText -TestHome $testHome -Path $c.Log -Text ''
  return $c
}
# A new host: nothing set, the basic adapter on, and Windows' own screen beside the GPU's.
function New-WtFresh([hashtable]$Change = @{}) {
  $s = @{ secret = 'none'; marker = $false; registry = @{ "$winlogon|DefaultPassword" = 'x' }; notes = @{}; signedIn = $false; wrong = $partNames; basic = 'on'
    config = ($configHead + $configFirst + $configTask + $configLast + $configEnd); shortcut = $true
    screens = @((New-WtScreen 'BASIC' 800 600), (New-WtScreen 'L4' 1280 800)) }
  foreach ($k in $Change.Keys) { $s[$k] = $Change[$k] }
  return New-WtSetup $s
}
function Edit-WtSetup($Case, [hashtable]$Change) {
  $s = (Read-WtText -Path $Case.State) | ConvertFrom-Json -AsHashtable
  foreach ($k in $Change.Keys) { $s[$k] = $Change[$k] }
  Write-WtText -TestHome $testHome -Path $Case.State -Text ($s | ConvertTo-Json -Depth 6)
}
function Read-WtSetup($Case) { return (Read-WtText -Path $Case.State) | ConvertFrom-Json -AsHashtable }
# A restart: what a boot alone keeps is gone.
function Restart-WtSetup($Case, [hashtable]$Change = @{}) { Edit-WtSetup $Case (@{ notes = @{}; uptime = 5 } + $Change) }

function Invoke-WtSetup {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$Form, [int]$TimeoutSeconds = 60)
  $clock = [Diagnostics.Stopwatch]::StartNew()
  $r = Invoke-WtScript -TestHome $testHome -ScriptPath $scriptPath -Arguments @($Form) -TimeoutSeconds $TimeoutSeconds -Seam @{ POWERSHELL_TELEMETRY_OPTOUT = $noTelemetry; AGENTSPACE_DESKTOP_SETUP_STANDIN = $standIn; WT_STATE = $Case.State; WT_LOG = $Case.Log }
  $lines = @(Get-WtLines -Text $r.Stdout)
  return [pscustomobject]@{ ExitCode = $r.ExitCode; Last = $(if ($lines.Count) { $lines[-1] } else { '' }); Stdout = $r.Stdout; Stderr = $r.Stderr; Seconds = $clock.Elapsed.TotalSeconds; Ended = $r.ExitTimeUtc; Log = @(Get-WtLines -Text (Read-WtText -Path $Case.Log)) }
}
function Clear-WtLog($Case) { Write-WtText -TestHome $testHome -Path $Case.Log -Text '' }
function Assert-WtAnswer($Result, [int]$Code, [string]$Words) {
  Assert-Wt ($Result.ExitCode -eq $Code -and $Result.Last.Contains($Words)) ("Expected exit {0} and '{1}', got exit {2}: {3} {4}" -f $Code, $Words, $Result.ExitCode, $Result.Stdout.Trim(), $Result.Stderr.Trim())
  Assert-WtEqual $Result.Stderr '' 'stderr'
}
function Get-WtSets($Result) { return @($Result.Log | Where-Object { $_.StartsWith('set ') }) }
function Get-WtNotes($Result) { return @($Result.Log | Where-Object { $_.StartsWith('note Screen ') } | ForEach-Object { $_.Substring(12) }) }
# One run of the sign-in's step on a host that works but for what a case changes, 20 seconds after its boot.
function Invoke-WtSignIn([hashtable]$Change = @{}) {
  $c = New-WtSetup (@{ notes = @{}; uptime = 20 } + $Change)
  $r = Invoke-WtSetup -Case $c -Form '-SignIn'
  Assert-WtEqual $r.Stderr '' 'stderr'
  return [pscustomobject]@{ Case = $c; ExitCode = $r.ExitCode; Log = $r.Log; Sets = ((Get-WtSets $r) -join '|'); Notes = ((Get-WtNotes $r) -join '|') }
}

$tree = [Management.Automation.Language.Parser]::ParseFile($scriptPath, [ref]$null, [ref]$null)
$scriptText = Read-WtText -Path $scriptPath
function Find-WtAst([scriptblock]$Where) { return @($tree.FindAll($Where, $true)) }

try {
  Assert-WtScriptExists -Path $scriptPath
  $realBefore = Get-WtRealMark

  # --- What keeps this laptop as it is -----------------------------------------------------------------------------
  $script:guardRight = $false
  Test-WtCase 'Guard [S-GUARD]: Without its seam it goes on only as SYSTEM or this machine''s agent, and that is its first test' {
    $guards = @($tree.EndBlock.Statements | Where-Object { $_ -is [Management.Automation.Language.IfStatementAst] })
    $text = ($guards[0].Clauses[0].Item1.Extent.Text -replace '\s+', ' ').Trim()
    Assert-WtEqual $text '-not $underSeam -and -not (Test-DesktopSetupAccount $identity.Name $identity.User.Value)' 'The first test'
    Assert-Wt ($guards[0].Clauses[0].Item2.Statements[-1] -is [Management.Automation.Language.ExitStatementAst]) 'The guard MUST end by exiting'
    $helper = @(Find-WtAst { param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq 'Test-DesktopSetupAccount' })
    Assert-WtEqual $helper.Count 1 'Definitions of the account''s test'
    . ([scriptblock]::Create($helper[0].Extent.Text))
    $machine = [Environment]::MachineName
    $other = 'S-1-5-21-1-2-3-1001'
    foreach ($no in 'agent', 'OTHERDOMAIN\agent', "$machine\agentx", "$machine\Administrator", "${machine}X\agent") { Assert-Wt (-not (Test-DesktopSetupAccount $no $other)) 'An account that is not this machine''s agent MUST be refused' }
    foreach ($yes in "$machine\agent", "$machine\AGENT") { Assert-Wt (Test-DesktopSetupAccount $yes $other) 'This machine''s agent MUST be let in' }
    Assert-Wt (Test-DesktopSetupAccount 'NT AUTHORITY\SYSTEM' 'S-1-5-18') 'SYSTEM MUST be let in'
    $script:guardRight = $true
  }
  Test-WtCase 'Guard: As the laptop''s own user, with no seam, it refuses with its one line and exit 1' {
    Assert-Wt $script:guardRight 'The guard was not shown right in this run, so the script was not run'
    $r = Invoke-WtScript -TestHome $testHome -ScriptPath $scriptPath -Arguments @('-Check') -Seam @{ POWERSHELL_TELEMETRY_OPTOUT = $noTelemetry; AGENTSPACE_DESKTOP_SETUP_STANDIN = $null }
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    Assert-WtEqual $r.Stdout '' 'stdout'
    Assert-WtEqual $r.Stderr.Trim() 'agentspace-desktop-setup: without its test seam it runs only as SYSTEM or agent; nothing was done' 'stderr'
  }
  Test-WtCase 'Seam [S-REAL]: Every function the stand-in replaces is defined only where the seam is unset' {
    $choice = @($tree.EndBlock.Statements | Where-Object { $_ -is [Management.Automation.Language.IfStatementAst] -and $_.Clauses[0].Item1.Extent.Text.Trim() -ceq '$underSeam' })
    Assert-WtEqual $choice.Count 1 'Places that read the seam'
    Assert-WtEqual $choice[0].Clauses[0].Item2.Extent.Text.Trim(' ', '{', '}', "`r", "`n") '. $standIn' 'What runs under the seam'
    $names = @([regex]::Matches($standInText, '(?m)^function ([A-Za-z]+-Desktop\w*)') | ForEach-Object { $_.Groups[1].Value })
    Assert-Wt ($names.Count -ge 20) 'The stand-in MUST name the functions'
    foreach ($name in $names) {
      $nameCopy = $name
      $defined = @(Find-WtAst { param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq $nameCopy })
      Assert-WtEqual $defined.Count 1 ("Definitions of {0}" -f $name)
      Assert-Wt ($defined[0].Extent.StartOffset -gt $choice[0].ElseClause.Extent.StartOffset -and $defined[0].Extent.EndOffset -lt $choice[0].ElseClause.Extent.EndOffset) ("{0} is defined under the seam too" -f $name)
    }
    # Nothing outside that place reaches the machine by itself.
    $outside = @(Find-WtAst { param($n) $n -is [Management.Automation.Language.CommandAst] } | Where-Object { $_.Extent.StartOffset -lt $choice[0].Extent.StartOffset -or $_.Extent.StartOffset -gt $choice[0].Extent.EndOffset } | ForEach-Object { [string]$_.GetCommandName() } | Where-Object { $_ -match '^(Get|Set|New|Remove|Start|Stop|Enable|Disable|Register|Unregister|Add|Invoke|Restart)-' -and $_ -notmatch '-Desktop' } | Select-Object -Unique)
    Assert-WtEqual ($outside -join ', ') '' 'Commands outside the real functions that could reach the machine'
  }

  # --- The device list ------------------------------------------------------------------------------------------------------
  # The real functions, taken from the parse tree and run in this process over a list of this case's own, which gives an
  # error as Windows' does: when it cannot be read, and when it was asked for one device and there is none.
  Test-WtCase 'Devices [S-LIST] [S-LIST-BASIC] [S-LIST-NONE]: A list that cannot be read, or not to its end, is an error, and a list without the device is none' {
    foreach ($name in 'Get-DesktopGpu', 'Get-DesktopBasicDevice', 'Get-DesktopBasicAdapter') {
      $nameCopy = $name
      $found = @(Find-WtAst { param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq $nameCopy })
      Assert-WtEqual $found.Count 1 ("Definitions of {0}" -f $name)
      . ([scriptblock]::Create($found[0].Extent.Text))
    }
    function Get-PnpDevice {
      [CmdletBinding()]
      param([string]$InstanceId, [switch]$PresentOnly)
      $all = @($deviceList | Where-Object { -not $InstanceId -or $_.InstanceId -like $InstanceId })
      $all
      if ($listBroken) { Write-Error 'The list could not be read' } elseif ($all.Count -eq 0) { Write-Error 'No such device was found' }
    }
    $disk = [pscustomobject]@{ InstanceId = 'PCI\VEN_1D0F&DEV_8061\1'; Status = 'OK'; Class = 'SCSIAdapter'; Problem = 'CM_PROB_NONE' }
    $l4 = [pscustomobject]@{ InstanceId = 'PCI\VEN_10DE&DEV_27B8\1'; Status = 'OK'; Class = 'Display'; Problem = 'CM_PROB_NONE' }
    $basic = [pscustomobject]@{ InstanceId = 'PCI\VEN_1D0F&DEV_1111\1'; Status = 'Error'; Class = 'Display'; Problem = 'CM_PROB_DISABLED' }
    $listBroken = $false
    $deviceList = @($disk)
    Assert-WtEqual ((Get-DesktopGpu) + '|' + (Get-DesktopBasicAdapter)) 'none|none' 'A host with neither device'
    $deviceList = @($disk, $l4, $basic)
    Assert-WtEqual ((Get-DesktopGpu) + '|' + (Get-DesktopBasicAdapter)) 'works|off' 'A host with both'
    $listBroken = $true
    foreach ($some in @(@(), @($disk))) {
      $deviceList = $some
      foreach ($read in 'Get-DesktopGpu', 'Get-DesktopBasicAdapter') {
        $answer = try { & $read } catch { 'threw' }
        Assert-WtEqual $answer 'threw' ("{0} over a list that broke off after {1} devices" -f $read, $some.Count)
      }
    }
  }
  Test-WtCase 'Devices [S-LIST-SAID]: With a list that cannot be read -Check is 10, -Install is 1 and changes nothing, and the sign-in''s note is waiting until it can be read' {
    foreach ($made in (New-WtSetup @{ listFrom = 9999 }), (New-WtFresh @{ listFrom = 9999 })) {
      Assert-WtAnswer (Invoke-WtSetup -Case $made -Form '-Check') 10 'The desktop could not be checked: error 0x'
      $r = Invoke-WtSetup -Case $made -Form '-Install'
      Assert-WtAnswer $r 1 ': the look for an NVIDIA device.'
      Assert-WtEqual $r.Log.Count 0 'Calls that change something'
    }
    $s = Invoke-WtSignIn @{ listFrom = 40 }
    Assert-Wt ($s.Notes -cmatch '^waiting the sign-in''s step failed with error 0x[0-9A-F]{8}\|right 1920 by 1080$') ("The notes: {0}" -f $s.Notes)
    Assert-WtEqual $s.Sets 'set saver off' 'What was set'
  }

  # --- No NVIDIA device ---------------------------------------------------------------------------------------------
  Test-WtCase 'No device [S-NODEVICE]: With no NVIDIA device both exit 0, say so, change nothing, and say nothing of the screen' {
    foreach ($form in '-Check', '-Install') {
      $c = New-WtFresh @{ gpu = 'none' }
      $r = Invoke-WtSetup -Case $c -Form $form
      Assert-WtAnswer $r 0 'There is no NVIDIA device on this host'
      Assert-WtEqual $r.Log.Count 0 'Calls that change something'
      Assert-Wt ($r.Stdout -notmatch 'screen|adapter') $r.Stdout
    }
  }

  # --- The first run, the restart, and the runs after it ----------------------------------------------------------------
  Test-WtCase 'First run [S-ORDER]: It stores the secret, then sets the password, then writes the marker, sets the rest, and answers 3010' {
    $c = New-WtFresh
    $r = Invoke-WtSetup -Case $c -Form '-Install'
    Assert-WtAnswer $r 3010 'a restart is needed'
    $sets = Get-WtSets $r
    Assert-WtEqual (@($sets | Select-Object -First 3) -join '|') 'set secret|set password|set marker' 'The order'
    Assert-WtEqual @($sets | Where-Object { $_ -like 'set part *' }).Count $partNames.Count 'Parts set'
    Assert-WtEqual (@($sets | Select-Object -Last 2) -join '|') 'set config|set shortcut gone' 'The wallpaper'
    Assert-WtEqual $r.Log[0] 'note RestartNeeded yes' 'The first thing it does, so that a run that dies still asks for its restart'
    Assert-Wt (@($sets | Where-Object { $_ -like 'set basic*' -or $_ -like 'set screen*' -or $_ -like 'set size*' }).Count -eq 0) 'The screen and its adapter are the sign-in''s to set'
  }
  Test-WtCase 'Settings [S-ROW]: Every registry value and part that is wrong makes -Check 10 and is put right by -Install' {
    foreach ($r0 in $rows) {
      $c = New-WtSetup
      $registry = (Read-WtSetup $c).registry
      $registry.Remove($r0[0])
      Edit-WtSetup $c @{ registry = $registry }
      Assert-WtAnswer (Invoke-WtSetup -Case $c -Form '-Check') 10 'this is not set'
      $r = Invoke-WtSetup -Case $c -Form '-Install'
      Assert-WtAnswer $r 3010 'a restart is needed'
      Assert-WtEqual ((Get-WtSets $r) -join '|') ('set registry {0} {1}' -f ($r0[0] -split '\|')[1], $r0[2]) 'What was set'
      Assert-WtEqual ([string](Read-WtSetup $c).registry[$r0[0]]) ([string]$r0[1]) $r0[0]
    }
  }
  Test-WtCase 'Settings [S-PART]: Every other part that is wrong makes -Check 10 and is put right by -Install' {
    foreach ($part in $partNames) {
      $c = New-WtSetup @{ wrong = @($part) }
      Assert-WtAnswer (Invoke-WtSetup -Case $c -Form '-Check') 10 'this is not set'
      $r = Invoke-WtSetup -Case $c -Form '-Install'
      Assert-WtAnswer $r 3010 'a restart is needed'
      Assert-WtEqual ((Get-WtSets $r) -join '|') "set part $part" 'What was set'
    }
  }
  Test-WtCase 'Settings [S-STUCK]: A part that was set and did not hold is exit 1, and named' {
    $r = Invoke-WtSetup -Case (New-WtSetup @{ wrong = @('power'); stuck = 'power' }) -Form '-Install'
    Assert-WtAnswer $r 1 'did not hold: no sleep'
  }
  Test-WtCase 'Settings [S-PLAIN]: A DefaultPassword value in the registry makes -Check 10 and is removed' {
    $c = New-WtSetup
    $registry = (Read-WtSetup $c).registry
    $registry["$winlogon|DefaultPassword"] = 'x'
    Edit-WtSetup $c @{ registry = $registry }
    Assert-WtAnswer (Invoke-WtSetup -Case $c -Form '-Check') 10 'the registry holds a password'
    Assert-WtAnswer (Invoke-WtSetup -Case $c -Form '-Install') 3010 'a restart is needed'
    Assert-Wt (-not (Read-WtSetup $c).registry.ContainsKey("$winlogon|DefaultPassword")) 'The value MUST be gone'
  }
  # --- Amazon's wallpaper --------------------------------------------------------------------------------------------------------
  Test-WtCase 'Wallpaper [S-WP-TASK] [S-WP-BYTES]: The task that makes it is taken out of the file, wherever it is in its stage, and every other byte stays' {
    $places = @(
      @(($configHead + $configFirst), ($configLast + $configEnd)),
      @(($configHead + $configFirst), $configEnd),
      @($configHead, ($configLast + $configEnd)),
      @(($configHead + $configFirst + $configLast), '')
    )
    foreach ($ending in "`r`n", "`n") {
      foreach ($place in $places) {
        $with = ($place[0] + $configTask + $place[1]).Replace("`r`n", $ending)
        $c = New-WtSetup @{ config = $with }
        Assert-WtAnswer (Invoke-WtSetup -Case $c -Form '-Check') 10 'this is not set: no instance details on the wallpaper'
        $r = Invoke-WtSetup -Case $c -Form '-Install'
        Assert-WtAnswer $r 3010 'a restart is needed'
        Assert-WtEqual ((Get-WtSets $r) -join '|') 'set config' 'What was set'
        Assert-WtEqual (Read-WtSetup $c).config ($place[0] + $place[1]).Replace("`r`n", $ending) 'The file'
      }
    }
  }
  Test-WtCase 'Wallpaper [S-WP-LEFT] [S-WP-KEPT]: With the task gone and its shortcut left it is 10, and the shortcut alone is removed; with both, both go' {
    $c = New-WtSetup @{ shortcut = $true }
    Assert-WtAnswer (Invoke-WtSetup -Case $c -Form '-Check') 10 'no instance details on the wallpaper'
    $r = Invoke-WtSetup -Case $c -Form '-Install'
    Assert-WtAnswer $r 3010 'a restart is needed'
    Assert-WtEqual ((Get-WtSets $r) -join '|') 'set shortcut gone' 'What was set with the task gone'
    $r = Invoke-WtSetup -Case (New-WtSetup @{ shortcut = $true; config = ($configHead + $configTask + $configLast) }) -Form '-Install'
    Assert-WtAnswer $r 3010 'a restart is needed'
    Assert-WtEqual ((Get-WtSets $r) -join '|') 'set config|set shortcut gone' 'What was set with both'
  }
  Test-WtCase 'Wallpaper [S-WP-NONE]: No file, or none of that task in it, is right already' {
    foreach ($text in '', ($configHead + $configFirst + "      # - task: setWallpaper`r`n" + $configEnd), "Anything: else`n") {
      Assert-WtAnswer (Invoke-WtSetup -Case (New-WtSetup @{ config = $text }) -Form '-Check') 0 'The desktop works'
      $r = Invoke-WtSetup -Case (New-WtSetup @{ config = $text }) -Form '-Install'
      Assert-WtAnswer $r 0 'is set up and works'
      Assert-WtEqual $r.Log.Count 0 'Calls that change something'
    }
  }
  Test-WtCase 'Wallpaper [S-WP-SHAPE] [S-WP-SHAPE-ONLY] [S-WP-SHAPE-WORDS] [S-WP-SHAPE-LINK] [S-WP-SHAPE-AGAIN]: A file of a shape that is not understood is left alone, keeps no host from working, and is named in the last line; its shortcut goes, and asks for no restart' {
    $words = ' EC2Launch''s configuration was not understood and was left alone, so Amazon''s wallpaper is taken off at each sign-in instead.'
    $shapes = @(
      ($configHead + "      - {task: setWallpaper}`r`n" + $configLast),
      ($configHead + "      - inputs:`r`n          path: x`r`n        task: setWallpaper`r`n" + $configLast),
      ($configHead + $configTask + $configTask + $configLast),
      ($configHead + $configTask + $configEnd),
      ("steps:`r`n" + $configFirst + $configTask),
      ($configHead + $configFirst + $configTask.Replace('        inputs', "`tinputs") + $configLast),
      ($configHead + $configFirst + $configTask + $configLast).Replace('t', "t$([char]0)")
    )
    foreach ($text in $shapes) {
      $c = New-WtSetup @{ config = $text; shortcut = $true }
      Assert-WtAnswer (Invoke-WtSetup -Case $c -Form '-Check') 0 $words
      $r = Invoke-WtSetup -Case $c -Form '-Install'
      Assert-WtAnswer $r 0 ('is set up and works.' + $words)
      Assert-WtEqual ((Get-WtSets $r) -join '|') 'set shortcut gone' 'What was set'
      Assert-WtEqual (Read-WtSetup $c).config $text 'The file'
    }
    $c = New-WtFresh @{ config = $shapes[0] }
    foreach ($run in 1, 2) { Assert-WtAnswer (Invoke-WtSetup -Case $c -Form '-Install') 3010 ('before agent is signed in with it.' + $words) }
    Assert-WtAnswer (Invoke-WtSetup -Case (New-WtSetup @{ config = $shapes[0]; signedIn = $false }) -Form '-Check') 10 $words
    Assert-Wt (-not (Invoke-WtSetup -Case (New-WtSetup) -Form '-Check').Stdout.Contains('EC2Launch')) 'A file that is understood was named'
  }
  # The real functions, taken from the parse tree and run in this process on files of this case's own.
  Test-WtCase 'Wallpaper [S-WP-FILE] [S-WP-RULES] [S-WP-ABSENT] [S-WP-WHERE]: The file goes back byte for byte with its own access rules and nothing left beside it, a file that is gone is not made, and one shortcut alone goes' {
    foreach ($name in 'Read-DesktopLaunchConfig', 'Write-DesktopLaunchConfig', 'Get-DesktopWallpaperShortcut', 'Test-DesktopWallpaperShortcut', 'Remove-DesktopWallpaperShortcut') {
      $nameCopy = $name
      $found = @(Find-WtAst { param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq $nameCopy })
      Assert-WtEqual $found.Count 1 ("Definitions of {0}" -f $name)
      . ([scriptblock]::Create($found[0].Extent.Text))
    }
    $dir = New-WtCase -TestHome $testHome
    $launchConfigPath = Assert-ConformancePath -ConformanceHome $testHome -Path (Join-Path $dir 'agent-config.yml')
    $profileList = 'LIST'
    # What the shortcut's place is asked of: the account's ID, and the profile folder the registry names for it.
    function Get-LocalUser([string]$Name) { return [pscustomobject]@{ SID = [pscustomobject]@{ Value = 'S-of-' + $Name } } }
    function Get-DesktopSetting([string]$Path, [string]$Name) { if ("$Path|$Name" -ceq 'LIST\S-of-agent|ProfileImagePath') { return $profileFolder }; return $null }
    Assert-WtEqual (Read-DesktopLaunchConfig) '' 'A file that is not there'
    Write-DesktopLaunchConfig 'x'
    Assert-WtEqual (Get-WtNames -Path $dir).Count 0 'Files made where there was none'
    $bytes = [byte[]](0..255 + 13, 10)
    Write-WtBytes -TestHome $testHome -Path $launchConfigPath -Bytes $bytes
    $text = Read-DesktopLaunchConfig
    Write-WtText -TestHome $testHome -Path $launchConfigPath -Text 'Another'
    # Rules of its own, which are not what a new file in this folder gets.
    $rules = Get-Acl -LiteralPath $launchConfigPath
    $rules.SetAccessRuleProtection($true, $false)
    foreach ($row in @([Security.Principal.WindowsIdentity]::GetCurrent().User, 'FullControl'), @([Security.Principal.SecurityIdentifier]::new('S-1-5-19'), 'Read')) { $rules.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($row[0], $row[1], 'Allow')) }
    Set-Acl -LiteralPath (Assert-ConformancePath -ConformanceHome $testHome -Path $launchConfigPath) -AclObject $rules
    $ruled = (Get-Acl -LiteralPath $launchConfigPath).Sddl
    Write-DesktopLaunchConfig $text
    Assert-Wt ((Get-Acl -LiteralPath $launchConfigPath).Sddl -ceq $ruled) 'The file''s access rules MUST stay as they were'
    Assert-WtBytes (Read-WtBytes -Path $launchConfigPath) $bytes 'The file'
    Assert-WtEqual ((Get-WtNames -Path $dir) -join '|') 'agent-config.yml' 'What is in its folder'
    $profileFolder = $null
    Assert-Wt (-not (Test-DesktopWallpaperShortcut)) 'With no profile there is no shortcut'
    $profileFolder = Assert-ConformancePath -ConformanceHome $testHome -Path (Join-Path $dir 'agent.HOST')
    Assert-Wt (-not (Test-DesktopWallpaperShortcut)) 'With an empty profile there is no shortcut'
    $startup = Join-Path $profileFolder 'AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup'
    foreach ($file in 'setwallpaper.lnk', 'own.lnk') { Write-WtText -TestHome $testHome -Path (Join-Path $startup $file) -Text 'x' }
    Assert-Wt (Test-DesktopWallpaperShortcut) 'The shortcut MUST be found'
    Remove-DesktopWallpaperShortcut
    Assert-WtEqual ((Get-WtNames -Path $startup) -join '|') 'own.lnk' 'What is left in the Startup folder'
  }
  Test-WtCase 'Restart [S-AGAIN]: -Install answers 3010 each time until the restart, then 0, and sets nothing more' {
    $c = New-WtFresh
    Assert-WtAnswer (Invoke-WtSetup -Case $c -Form '-Install') 3010 'a restart is needed'
    Clear-WtLog $c
    foreach ($i in 1, 2) {
      $r = Invoke-WtSetup -Case $c -Form '-Install'
      Assert-WtAnswer $r 3010 'a restart is needed'
      Assert-WtEqual (Get-WtSets $r).Count 0 'What a later run sets'
    }
    Restart-WtSetup $c @{ signedIn = $true }
    [void](Invoke-WtSetup -Case $c -Form '-SignIn')
    Clear-WtLog $c
    $r = Invoke-WtSetup -Case $c -Form '-Install'
    Assert-WtAnswer $r 0 'is set up and works'
    Assert-WtEqual (Get-WtSets $r).Count 0 'What a run on a finished host sets'
    Assert-WtAnswer (Invoke-WtSetup -Case $c -Form '-Check') 0 'The desktop works'
  }
  Test-WtCase 'Restart [S-NOBODY] [S-EARLY]: Set up before this boot, it waits for the sign-in until 5 minutes after the boot, then is 1' {
    $c = New-WtSetup @{ uptime = 100; signedInFrom = 180; notes = @{ Screen = ('{0} right 1920 by 1080' -f (Get-WtUnixNow)) } }
    $r = Invoke-WtSetup -Case $c -Form '-Install'
    Assert-WtAnswer $r 0 'is set up and works'
    Assert-WtEqual (Read-WtSetup $c).uptime 180 'When it was done'
    $c = New-WtSetup @{ uptime = 100; signedIn = $false; notes = @{} }
    $r = Invoke-WtSetup -Case $c -Form '-Install'
    Assert-WtAnswer $r 1 'nobody was signed in within 5 minutes'
    Assert-WtEqual (Read-WtSetup $c).uptime 300 'When it gave up'
  }
  Test-WtCase 'Restart [S-SIGNED-OUT]: When agent was signed in in this boot and is no longer, whatever the sign-in noted, a restart is asked for' {
    $now = Get-WtUnixNow
    foreach ($note in 'right 1920 by 1080', 'wrong the screen is 1280 by 800', 'waiting the NVIDIA device did not work at the sign-in') {
      $r = Invoke-WtSetup -Case (New-WtSetup @{ signedIn = $false; notes = @{ Screen = "$now $note" } }) -Form '-Install'
      Assert-WtAnswer $r 3010 'a restart is needed: agent was signed out'
    }
    Assert-WtAnswer (Invoke-WtSetup -Case (New-WtSetup @{ signedIn = $false; notes = @{} }) -Form '-Install') 1 'nobody was signed in within 5 minutes'
  }
  Test-WtCase 'Restart [S-DRIVER] [S-HOPELESS]: A driver that came after the sign-in asks for a restart; a size the working driver refused does not' {
    $now = Get-WtUnixNow
    foreach ($notes in @(@{}, @{ Screen = "$now waiting the NVIDIA device did not work at the sign-in" })) { Assert-WtAnswer (Invoke-WtSetup -Case (New-WtSetup @{ notes = $notes }) -Form '-Install') 3010 'a restart is needed' }
    Assert-WtAnswer (Invoke-WtSetup -Case (New-WtSetup @{ notes = @{ Screen = "$now wrong the screen is 1280 by 800 and not 1920 by 1080" } }) -Form '-Install') 1 'the screen is 1280 by 800'
  }

  # --- The password, once ----------------------------------------------------------------------------------------------------
  Test-WtCase 'Password [S-ONCE]: With the marker and a working secret it is never set again' {
    $r = Invoke-WtSetup -Case (New-WtSetup) -Form '-Install'
    Assert-WtAnswer $r 0 'is set up and works'
    Assert-WtEqual $r.Log.Count 0 'Calls that change something'
  }
  Test-WtCase 'Password [S-LOST] [S-DIFFERS]: A marker with no secret, or with one that does not sign in, is exit 1 in words, and changes nothing' {
    foreach ($secret in 'none', 'refused') {
      $c = New-WtFresh @{ marker = $true; secret = $secret }
      $before = Read-WtText -Path $c.State
      $r = Invoke-WtSetup -Case $c -Form '-Install'
      Assert-WtAnswer $r 1 'so it is not set again'
      Assert-WtEqual $r.Log.Count 0 'Calls that change something'
      Assert-WtEqual (Read-WtText -Path $c.State) $before 'The state'
      Assert-WtEqual (Invoke-WtSetup -Case $c -Form '-Check').ExitCode 10 '-Check''s exit code'
    }
  }
  Test-WtCase 'Password [S-FINISH] [S-ADOPT]: Without the marker a secret that does not work is never made the password: a new one is made; and a host whose secret works gets its marker alone' {
    $r = Invoke-WtSetup -Case (New-WtSetup @{ marker = $false; secret = 'refused' }) -Form '-Install'
    Assert-WtAnswer $r 3010 'a restart is needed'
    Assert-WtEqual ((Get-WtSets $r) -join '|') 'set secret|set password|set marker' 'What was set beside a secret that does not work'
    $r = Invoke-WtSetup -Case (New-WtSetup @{ marker = $false }) -Form '-Install'
    Assert-WtEqual ((Get-WtSets $r) -join '|') 'set marker' 'What was set on a host whose secret works'
  }
  Test-WtCase 'Password [S-PROVE]: A password that does not sign agent in after it was set is exit 1, and no marker is written' {
    $c = New-WtFresh @{ afterPassword = 'refused' }
    Assert-WtAnswer (Invoke-WtSetup -Case $c -Form '-Install') 1 'does not sign agent in'
    Assert-Wt (-not (Read-WtSetup $c).marker) 'No marker MAY be written'
  }
  Test-WtCase 'Password [S-LEAK] [S-ERROR]: It is in no output and no file, on a run that works and on one whose error holds it' {
    foreach ($fails in $false, $true) {
      $c = New-WtFresh @{ passwordFails = $fails }
      $r = Invoke-WtSetup -Case $c -Form '-Install'
      $c2 = Invoke-WtSetup -Case $c -Form '-Check'
      $said = $r.Stdout + $r.Stderr + $c2.Stdout + $c2.Stderr
      Assert-WtEqual ([regex]::Matches($said, [regex]::Escape($c.Password)).Count) 0 'Times the password was printed'
      # The state's own file is the stand-in for Windows' store.
      $hits = @(Get-ChildItem -LiteralPath $testHome.Root -Recurse -File -Force | Where-Object { $_.FullName -cne $c.State -and -not (Test-ConformanceHomeLockFile -Path $_.FullName) -and (Read-WtText -Path $_.FullName).Contains($c.Password) })
      Assert-WtEqual $hits.Count 0 'Files that hold the password'
      # After the counts, since a run that prints it may fail for that too.
      Assert-WtEqual $r.ExitCode $(if ($fails) { 1 } else { 3010 }) 'Exit code'
      if ($fails) { Assert-Wt ($r.Last -match 'failed with error 0x[0-9A-F]{8}: agent''s password\.$') $r.Last }
    }
  }
  Test-WtCase 'Password [S-PUBLIC]: The compiled class compiles, and nothing public in it returns the password or takes one' {
    $source = [regex]::Match($scriptText, "(?s)\`$nativeSource = @'\r?\n(.*?)\r?\n'@").Groups[1].Value
    $types = @(Add-Type -TypeDefinition $source -PassThru)
    $class = $types | Where-Object { $_.Name -ceq 'AgentspaceDesktopSecret' }
    $members = @($class.GetMembers('Public, Static, Instance, DeclaredOnly') | ForEach-Object { [string]$_ } | Sort-Object)
    Assert-WtEqual ($members -join '|') 'System.String State(System.String)|Void Make()|Void SetOnAccount(System.String)' 'Its public members'
    $state = [regex]::Match($source, '(?s)public static string State\(.*?\n    \}').Value
    $returns = @([regex]::Matches($state, 'return ([^;]+);') | ForEach-Object { $_.Groups[1].Value })
    Assert-WtEqual ($returns -join '|') '"none"|"works"|"refused"' 'What State returns'
  }

  # --- What -Check says of the screen -------------------------------------------------------------------------------------------------
  Test-WtCase 'Check [S-BASIC]: Windows'' basic adapter on is 10, whatever the sign-in noted' {
    Assert-WtAnswer (Invoke-WtSetup -Case (New-WtSetup @{ basic = 'on' }) -Form '-Check') 10 'basic display adapter is on'
  }
  Test-WtCase 'Check [S-WORDS]: Its last line says what the sign-in set, and not what the screen is now' {
    $r = Invoke-WtSetup -Case (New-WtSetup) -Form '-Check'
    Assert-WtAnswer $r 0 'The desktop works'
    Assert-WtEqual $r.Last 'The desktop works: agent is signed in, and its screen was set to 1920 by 1080 at this boot''s sign-in.' 'The last line'
  }
  Test-WtCase 'Check [S-BROKEN]: An NVIDIA device that does not work is 10, whatever the sign-in noted' {
    Assert-WtAnswer (Invoke-WtSetup -Case (New-WtSetup @{ gpu = 'broken' }) -Form '-Check') 10 'the NVIDIA device does not work'
  }
  Test-WtCase 'Check [S-SIZE]: Another size, or no note in this boot, is 10, and the size seen is named' {
    $c = New-WtSetup @{ notes = @{ Screen = ('{0} wrong the screen is 1280 by 800 and not 1920 by 1080' -f (Get-WtUnixNow)) } }
    Assert-WtAnswer (Invoke-WtSetup -Case $c -Form '-Check') 10 'the screen is 1280 by 800 and not 1920 by 1080'
    Assert-WtAnswer (Invoke-WtSetup -Case (New-WtSetup @{ notes = @{} }) -Form '-Check') 10 'has not set the screen in this boot'
  }
  Test-WtCase 'Check [S-STALE]: A right answer from before this boot counts as none' {
    $c = New-WtSetup @{ uptime = 600; notes = @{ Screen = ('{0} right 1920 by 1080' -f ((Get-WtUnixNow) - 900)) } }
    Assert-WtAnswer (Invoke-WtSetup -Case $c -Form '-Check') 10 'has not set the screen in this boot'
  }
  Test-WtCase 'Check [S-CHECK-RESTART]: While a restart that an install in this boot asked for is still to come it is 10 in those words, also when everything else is right; after the restart it is as before, and with no NVIDIA device it is 0' {
    $words = 'The desktop does not work: a restart is still needed, which an install in this boot asked for.'
    $screen = '{0} right 1920 by 1080' -f (Get-WtUnixNow)
    foreach ($change in @{ notes = @{ Screen = $screen; RestartNeeded = 'yes' } }, @{ notes = @{ RestartNeeded = 'yes' }; gpu = 'broken' }) {
      $r = Invoke-WtSetup -Case (New-WtSetup $change) -Form '-Check'
      Assert-WtAnswer $r 10 $words
      Assert-WtEqual $r.Last $words 'The last line'
      Assert-WtEqual $r.Log.Count 0 'Calls that change something'
    }
    Assert-WtAnswer (Invoke-WtSetup -Case (New-WtSetup @{ notes = @{ Screen = $screen } }) -Form '-Check') 0 'The desktop works'
    Assert-WtAnswer (Invoke-WtSetup -Case (New-WtSetup @{ gpu = 'none'; notes = @{ RestartNeeded = 'yes' } }) -Form '-Check') 0 'There is no NVIDIA device on this host'
    # What a new host reads between its install and its restart.
    $c = New-WtFresh
    Assert-WtAnswer (Invoke-WtSetup -Case $c -Form '-Install') 3010 'a restart is needed'
    $r = Invoke-WtSetup -Case $c -Form '-Check'
    Assert-WtAnswer $r 10 $words
    Restart-WtSetup $c @{ signedIn = $true }
    $r = Invoke-WtSetup -Case $c -Form '-Check'
    Assert-WtAnswer $r 10 'has not set the screen in this boot'
    Assert-Wt (-not $r.Last.Contains('a restart is still needed')) $r.Last
  }
  Test-WtCase 'Check [S-WAITS]: On a host where nothing works it answers at once, waits for nothing and changes nothing' {
    $r = Invoke-WtSetup -Case (New-WtFresh @{ uptime = 5 }) -Form '-Check'
    Assert-WtAnswer $r 10 'nobody is signed in at the desktop'
    Assert-WtEqual $r.Log.Count 0 'Waits and changes'
    Assert-Wt ($r.Seconds -lt 60) ("It took {0:N0} seconds" -f $r.Seconds)
  }
  Test-WtCase 'Install [S-LEFT]: It leaves no program of its own running' {
    $c = New-WtFresh
    $since = Get-Date
    $r = Invoke-WtSetup -Case $c -Form '-Install'
    # Windows keeps the parent's process ID after the parent has ended, and the stand-in noted it. That ID can be another
    # program's once the setup has ended, so only what was started before then is the setup's. It is counted and never
    # stopped: another session's program is not this file's.
    Assert-Wt ($null -ne $r.Ended) 'The setup did not end by itself'
    $setupId = [int](Read-WtText -Path ($c.Log + '.pid'))
    for ($look = 0; $look -lt 6; $look++) {
      $left = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$setupId" | Where-Object { $_.CreationDate -ge $since -and $_.CreationDate.ToFileTimeUtc() -le $r.Ended })
      if ($left.Count -eq 0) { break }
      Start-Sleep -Milliseconds 500
    }
    Assert-WtEqual $left.Count 0 'Programs left'
  }

  # --- The sign-in's step --------------------------------------------------------------------------------------------------------------
  $back = 'the desktop was just put right, and is looked at again'
  Test-WtCase 'Sign-in [S-OFF] [S-ONLY]: With a driver that works it turns the basic adapter off, sets the GPU''s screen to 1920 by 1080, takes every other screen out, and notes it' {
    $c = New-WtFresh @{ uptime = 10 }
    $r = Invoke-WtSetup -Case $c -Form '-SignIn'
    Assert-WtEqual ((Get-WtSets $r) -join '|') 'set saver off|set basic off|set size L4 1920 1080' 'What was set'
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    Assert-WtEqual ((Get-WtNotes $r) -join '|') "wrong $back|right 1920 by 1080" 'The notes'
    $s = Invoke-WtSignIn @{ screens = @((New-WtScreen 'OTHER'), (New-WtScreen 'PLAIN' 800 600), (New-WtScreen 'L4')) }
    Assert-WtEqual $s.Sets 'set saver off|set screen PLAIN off, keep L4|set screen OTHER off, keep L4' 'What was set beside other screens'
    Assert-WtEqual $s.Notes "wrong $back|right 1920 by 1080" 'The notes'
  }
  Test-WtCase 'Sign-in [S-QUIET]: When all is well it changes nothing in its 5 minutes, and writes its note once' {
    $s = Invoke-WtSignIn
    Assert-WtEqual $s.Sets 'set saver off' 'What was set'
    Assert-WtEqual $s.Notes 'right 1920 by 1080' 'The notes'
    Assert-WtEqual $s.ExitCode 0 'Exit code'
  }
  Test-WtCase 'Sign-in [S-THREE]: It notes the screen as right only after three good looks in a row, and no later' {
    $s = Invoke-WtSignIn
    $at = [Array]::IndexOf($s.Log, 'note Screen right 1920 by 1080')
    Assert-WtEqual @($s.Log | Select-Object -First $at | Where-Object { $_ -like 'wait*' }).Count 2 'Waits before the note'
  }
  Test-WtCase 'Sign-in [S-FIVE]: It looks every 5 seconds, and ends 5 minutes after it started' {
    $s = Invoke-WtSignIn
    Assert-WtEqual (Read-WtSetup $s.Case).uptime 320 'When it ended'
    Assert-WtEqual @($s.Log | Where-Object { $_ -ceq 'wait 5' }).Count 60 'Waits'
  }
  Test-WtCase 'Sign-in [S-LATER]: A basic screen that comes on after it was noted as right is taken out, and the note follows at once' {
    $s = Invoke-WtSignIn @{ arrivals = @(@{ At = 70; Screens = @((New-WtScreen 'L4'), (New-WtScreen 'PLAIN' 800 600)) }) }
    Assert-WtEqual $s.Sets 'set saver off|set screen PLAIN off, keep L4' 'What was set'
    Assert-WtEqual $s.Notes "right 1920 by 1080|wrong $back|right 1920 by 1080" 'The notes'
    Assert-WtEqual $s.ExitCode 0 'Exit code'
    Assert-WtAnswer (Invoke-WtSetup -Case $s.Case -Form '-Check') 0 'The desktop works'
  }
  Test-WtCase 'Sign-in [S-JUDGE] [S-TRIES] [S-NAMED]: A screen that comes back each time is never noted as right, is taken out 3 times and no more, and -Check is 10 and names it' {
    $s = Invoke-WtSignIn @{ screens = @((New-WtScreen 'L4'), (New-WtScreen 'PLAIN' 800 600)); comesBack = $true }
    Assert-Wt (-not $s.Notes.Contains('right 1920')) ("It was noted as right: {0}" -f $s.Notes)
    Assert-WtEqual $s.Sets ('set saver off' + ('|set screen PLAIN off, keep L4' * 3)) 'What was set'
    Assert-WtEqual $s.ExitCode 10 'Exit code'
    $words = 'a screen that is neither the NVIDIA device''s nor DCV''s stays on: Microsoft Basic Display Driver (ChangeDisplaySettingsExW gave 0)'
    Assert-WtEqual $s.Notes "wrong $back|wrong $words" 'The notes'
    Assert-WtAnswer (Invoke-WtSetup -Case $s.Case -Form '-Check') 10 $words
  }
  Test-WtCase 'Sign-in [S-SAVER] [S-SAVER-ONCE] [S-SAVER-NOTE]: A screen saver that cannot be turned off ends nothing: it is tried at each look until it can, and is named until then' {
    $s = Invoke-WtSignIn @{ saverFails = 2; screens = @(New-WtScreen 'L4' 1280 800) }
    Assert-WtEqual $s.Sets 'set size L4 1920 1080|set saver off' 'What was set'
    Assert-Wt ($s.Notes -cmatch '^wrong the screen saver could not be turned off: error 0x[0-9A-F]{8}\|right 1920 by 1080$') ("The notes: {0}" -f $s.Notes)
    Assert-WtEqual @($s.Log | Where-Object { $_ -ceq 'saver refused' }).Count 2 'Times it was refused'
    $s = Invoke-WtSignIn @{ saverFails = 999 }
    Assert-WtEqual $s.ExitCode 10 'Exit code'
    Assert-WtAnswer (Invoke-WtSetup -Case $s.Case -Form '-Check') 10 'the screen saver could not be turned off'
  }
  Test-WtCase 'Sign-in [S-SIZE-TRIES] [S-SIZE-CODE]: A size that does not hold is set 3 times for each screen and no more, is never noted as right, and is named with Windows'' code' {
    $s = Invoke-WtSignIn @{ screens = @((New-WtScreen 'L4' 1280 800), (New-WtScreen 'DCV' 1024 768)); sizeSlips = $true }
    Assert-WtEqual $s.Sets ('set saver off' + ('|set size L4 1920 1080|set size DCV 1920 1080' * 3)) 'What was set'
    Assert-WtEqual $s.ExitCode 10 'Exit code'
    $words = 'the screen is 1280 by 800 and not 1920 by 1080 (ChangeDisplaySettingsExW gave 0); the screen is 1024 by 768 and not 1920 by 1080 (ChangeDisplaySettingsExW gave 0)'
    Assert-WtEqual $s.Notes "wrong $back|wrong $words" 'The notes'
    Assert-WtAnswer (Invoke-WtSetup -Case $s.Case -Form '-Check') 10 $words
  }
  Test-WtCase 'Sign-in [S-HAND-OVER]: When the screen that is taken out is the primary one, the one that is kept is made that' {
    foreach ($kept in 'L4', 'DCV') {
      $s = Invoke-WtSignIn @{ screens = @((New-WtScreen 'PLAIN' 800 600 $true), (New-WtScreen $kept)) }
      Assert-WtEqual $s.Sets "set saver off|set screen PLAIN off, keep $kept|set primary $kept" 'What was set'
      Assert-WtEqual (@((Read-WtSetup $s.Case).screens | ForEach-Object { '{0} {1}' -f $_.Name, $_.Primary }) -join '|') "$kept True" 'The screens at the end'
      Assert-WtEqual $s.Notes "wrong $back|right 1920 by 1080" 'The notes'
    }
    $s = Invoke-WtSignIn @{ screens = @((New-WtScreen 'PLAIN' 800 600), (New-WtScreen 'L4' 1920 1080 $true)) }
    Assert-WtEqual $s.Sets 'set saver off|set screen PLAIN off, keep L4' 'What was set when the primary one is right'
  }
  Test-WtCase 'Sign-in [S-SETTLE]: A change in its last looks is looked at again until it was good three times, and no longer' {
    $s = Invoke-WtSignIn @{ arrivals = @(@{ At = 315; Screens = @((New-WtScreen 'L4'), (New-WtScreen 'PLAIN' 800 600)) }) }
    Assert-WtEqual $s.Notes "right 1920 by 1080|wrong $back|right 1920 by 1080" 'The notes'
    Assert-WtEqual $s.ExitCode 0 'Exit code'
    Assert-WtEqual (Read-WtSetup $s.Case).uptime 335 'When it ended'
    # A fault that stays needs no more looks.
    $s = Invoke-WtSignIn @{ screens = @((New-WtScreen 'L4'), (New-WtScreen 'PLAIN' 800 600)); comesBack = $true }
    Assert-WtEqual (Read-WtSetup $s.Case).uptime 320 'When it ended with a fault that stays'
  }
  Test-WtCase 'Sign-in [S-SETTLE-END] [S-SETTLE-WORDS]: It goes on for 60 seconds at most, and a desktop that never settled is not said to be looked at again' {
    $s = Invoke-WtSignIn @{ arrivals = @(@(315, 'L4'), @(325, 'DCV'), @(335, 'L4'), @(345, 'DCV'), @(355, 'L4'), @(365, 'DCV') | ForEach-Object { @{ At = $_[0]; Screens = @(New-WtScreen $_[1] 1280 800) } }) + @(@{ At = 375; Screens = @((New-WtScreen 'L4'), (New-WtScreen 'PLAIN' 800 600)) }) }
    Assert-WtEqual (Read-WtSetup $s.Case).uptime 380 'When it ended'
    Assert-WtEqual $s.Notes "right 1920 by 1080|wrong $back|wrong the desktop changed in the step's last looks, and was not seen to stay right" 'The notes'
    Assert-WtEqual $s.ExitCode 10 'Exit code'
  }
  Test-WtCase 'Sign-in [S-CODE]: When Windows does not take a screen out, the note and -Check hold the code it gave' {
    $s = Invoke-WtSignIn @{ screens = @((New-WtScreen 'L4'), (New-WtScreen 'PLAIN' 800 600)); offCode = -1 }
    Assert-WtAnswer (Invoke-WtSetup -Case $s.Case -Form '-Check') 10 'Microsoft Basic Display Driver (ChangeDisplaySettingsExW gave -1)'
  }
  Test-WtCase 'Sign-in [S-ALONE]: A basic screen that is the only one is left on, and is not right' {
    $s = Invoke-WtSignIn @{ screens = @(New-WtScreen 'PLAIN' 800 600) }
    Assert-WtEqual $s.Sets 'set saver off' 'What was set'
    Assert-WtAnswer (Invoke-WtSetup -Case $s.Case -Form '-Check') 10 'the desktop has neither the NVIDIA device''s screen nor DCV''s'
  }
  Test-WtCase 'Sign-in [S-ADAPTER]: A basic adapter that comes back on is turned off 3 times and no more, and is never right' {
    $s = Invoke-WtSignIn @{ basic = 'on'; adapterStays = $true }
    Assert-WtEqual $s.Sets ('set saver off' + ('|set basic off' * 3)) 'What was set'
    Assert-WtEqual $s.Notes 'wrong Windows'' basic display adapter stays on' 'The notes'
  }

  # --- DCV's own screen ------------------------------------------------------------------------------------------------------------------
  Test-WtCase 'DCV [S-DCV-ALONE]: Its screen alone is right: nothing is changed, the L4''s is not turned on, and -Check is 0' {
    $s = Invoke-WtSignIn @{ screens = @(New-WtScreen 'DCV') }
    Assert-WtEqual $s.Notes 'right 1920 by 1080' 'The notes'
    Assert-WtEqual $s.Sets 'set saver off' 'What was set'
    Assert-WtAnswer (Invoke-WtSetup -Case $s.Case -Form '-Check') 0 'The desktop works'
  }
  Test-WtCase 'DCV [S-DCV-BESIDE]: Its screen beside the L4''s is right too, and stays on' {
    $s = Invoke-WtSignIn @{ screens = @((New-WtScreen 'DCV'), (New-WtScreen 'L4')) }
    Assert-WtEqual $s.Sets 'set saver off' 'What was set'
    Assert-WtEqual $s.Notes 'right 1920 by 1080' 'The notes'
    Assert-WtAnswer (Invoke-WtSetup -Case $s.Case -Form '-Check') 0 'The desktop works'
  }
  Test-WtCase 'DCV [S-DCV-LATER]: Its screen coming on after the L4''s was set, in its place or beside it, is a good look and changes nothing' {
    foreach ($after in @('DCV'), @('L4', 'DCV')) {
      $s = Invoke-WtSignIn @{ screens = @(New-WtScreen 'L4' 1280 800); arrivals = @(@{ At = 25; Screens = @($after | ForEach-Object { New-WtScreen $_ }) }) }
      Assert-WtEqual $s.Sets 'set saver off|set size L4 1920 1080' 'What was set'
      Assert-WtEqual $s.Notes "wrong $back|right 1920 by 1080" 'The notes'
    }
  }
  Test-WtCase 'DCV [S-DCV-SIZE] [S-DCV-BASIC]: Its screen at another size is set to 1920 by 1080, and a basic one beside it is taken out' {
    $s = Invoke-WtSignIn @{ screens = @((New-WtScreen 'PLAIN' 800 600), (New-WtScreen 'DCV' 1024 768)) }
    Assert-WtEqual $s.Sets 'set saver off|set size DCV 1920 1080|set screen PLAIN off, keep DCV' 'What was set'
    Assert-WtEqual $s.Notes "wrong $back|right 1920 by 1080" 'The notes'
  }

  # --- The driver, and the wallpaper on the desktop ------------------------------------------------------------------------------------------
  Test-WtCase 'Sign-in [S-KEEP] [S-BACK]: With a driver that does not work it never turns the basic adapter off, and turns it back on when it is off' {
    $c = New-WtFresh @{ uptime = 10; gpu = 'broken' }
    $r = Invoke-WtSetup -Case $c -Form '-SignIn'
    Assert-WtEqual $r.ExitCode 10 'Exit code'
    Assert-WtEqual ((Get-WtSets $r) -join '|') 'set saver off' 'What was set with the basic adapter on'
    $s = Invoke-WtSignIn @{ gpu = 'broken' }
    Assert-WtEqual $s.Sets 'set saver off|set basic on' 'What was set with the basic adapter off'
    Assert-WtAnswer (Invoke-WtSetup -Case $s.Case -Form '-Check') 10 'did not work at the sign-in'
  }
  Test-WtCase 'Sign-in [S-ABSENT]: With no NVIDIA device at all and the basic adapter off, it turns the basic adapter back on' {
    $s = Invoke-WtSignIn @{ gpu = 'none'; screens = @(New-WtScreen 'PLAIN' 800 600) }
    Assert-WtEqual $s.Sets 'set saver off|set basic on' 'What was set'
  }
  Test-WtCase 'Sign-in [S-LATE]: A driver that comes up after the sign-in is waited for, and the screen is then set' {
    $c = New-WtFresh @{ uptime = 10; gpuFrom = 60 }
    $r = Invoke-WtSetup -Case $c -Form '-SignIn'
    Assert-WtEqual @(Get-WtNotes $r)[-1] 'right 1920 by 1080' 'The note'
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    Assert-WtEqual (@($r.Log | Where-Object { $_ -like 'set basic*' }) -join '|') 'set basic off' 'The basic adapter'
  }
  Test-WtCase 'Sign-in [S-REFUSED]: A size the screen does not take is noted as seen, with Windows'' code' {
    $c = New-WtFresh @{ uptime = 0; offers = $false }
    $r = Invoke-WtSetup -Case $c -Form '-SignIn'
    Assert-WtEqual $r.ExitCode 10 'Exit code'
    Assert-WtEqual ((Get-WtNotes $r) -join '|') 'wrong the screen is 1280 by 800 and not 1920 by 1080 (ChangeDisplaySettingsExW gave -2)' 'The notes'
  }
  Test-WtCase 'Sign-in [S-REFUSED-LATE]: A size that is refused at first and taken a minute later is set, since a refusal uses up no try' {
    $s = Invoke-WtSignIn @{ screens = @((New-WtScreen 'L4' 1280 800)); offersFrom = 80 }
    Assert-WtEqual $s.ExitCode 0 'Exit code'
    Assert-WtEqual $s.Notes "wrong the screen is 1280 by 800 and not 1920 by 1080 (ChangeDisplaySettingsExW gave -2)|wrong $back|right 1920 by 1080" 'The notes'
  }
  $amazon = 'C:\Users\agent\AppData\Local\Ec2Wallpaper_Info.jpg'
  Test-WtCase 'Sign-in [S-WALL] [S-WALL-IMAGE]: Amazon''s wallpaper gives way to a plain background, and its picture is deleted, with the driver at work or not' {
    $s = Invoke-WtSignIn @{ wallpaper = $amazon }
    Assert-WtEqual $s.Sets "set saver off|set plain background|set image gone $amazon" 'What was set'
    Assert-WtEqual $s.Notes "wrong $back|right 1920 by 1080" 'The notes'
    Assert-WtEqual (Invoke-WtSignIn @{ wallpaper = $amazon; gpu = 'broken'; basic = 'on' }).Sets "set saver off|set plain background|set image gone $amazon" 'What was set with a driver that does not work'
  }
  Test-WtCase 'Sign-in [S-WALL-OWN]: Any other wallpaper, or none, stays as it is' {
    foreach ($own in 'C:\Users\agent\Pictures\Ec2Wallpaper_Info.png', 'C:\Ec2Wallpaper_Info.jpg\own.jpg', '') {
      $s = Invoke-WtSignIn @{ wallpaper = $own }
      Assert-WtEqual $s.Sets 'set saver off' 'What was set'
      Assert-WtEqual (Read-WtSetup $s.Case).wallpaper $own 'The wallpaper'
    }
  }
  Test-WtCase 'Sign-in [S-WALL-NOTE]: While Amazon''s wallpaper stays, the note is not right, its picture is kept, and -Check is 10' {
    $s = Invoke-WtSignIn @{ wallpaper = $amazon; wallpaperStays = $true }
    Assert-Wt (-not $s.Notes.Contains('right 1920')) ("It was noted as right: {0}" -f $s.Notes)
    Assert-Wt (-not $s.Sets.Contains('image gone')) 'The picture MUST stay while it is shown'
    Assert-WtAnswer (Invoke-WtSetup -Case $s.Case -Form '-Check') 10 'Amazon''s wallpaper, which shows the instance''s details, stays on the desktop'
  }

  # --- What only a host shows, as text -----------------------------------------------------------------------------------------------------
  Test-WtCase 'Tasks [S-TASK]: Both run as agent, on its desktop, with highest rights, under conhost.exe --headless, at an ordinary program''s priority' {
    $want = @(
      "'command-task' = @{ Name = 'agentspace-desktop'; Arguments = `$headless + `$agentspaceDir + '\bin\agentspace-desktop.ps1 --worker `$(Arg0)'; Limit = 'PT0S'; Instances = 'Parallel'; AtSignIn = `$false }",
      "'screen-task' = @{ Name = 'agentspace-desktop-screen'; Arguments = `$headless + `$agentspaceDir + '\agentspace-desktop-setup.ps1 -SignIn'; Limit = 'PT10M'; Instances = 'IgnoreNew'; AtSignIn = `$true }",
      "`$headless = '--headless `"' + `$pwshPath + '`" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File '",
      "New-ScheduledTaskPrincipal -UserId 'agent' -LogonType Interactive -RunLevel Highest",
      "-Priority 4 -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries",
      "New-ScheduledTaskAction -Execute `$conhostPath -Argument `$Wanted.Arguments",
      "New-ScheduledTaskTrigger -AtLogOn -User 'agent'")
    foreach ($line in $want) { Assert-Wt $scriptText.Contains($line) ("The script MUST hold: {0}" -f $line) }
  }
  Test-WtCase 'Text [S-NET]: It names no sshd, adds and removes no firewall rule, and restarts nothing' {
    $code = (($scriptText -split "`n") | Where-Object { -not $_.TrimStart().StartsWith('#') }) -join "`n"
    Assert-Wt ($code -notmatch '(?i)sshd|NetFirewallRule|netsh|Restart-Computer|shutdown\.exe|New-NetFirewall|-DefaultInboundAction') 'It MUST leave them alone'
  }
  Test-WtCase 'Usage: No form, or two, is exit 2 with a usage line, and nothing is done' {
    $c = New-WtFresh
    foreach ($forms in @(@(), @('-Check', '-Install'))) {
      $r = Invoke-WtScript -TestHome $testHome -ScriptPath $scriptPath -Arguments $forms -Seam @{ POWERSHELL_TELEMETRY_OPTOUT = $noTelemetry; AGENTSPACE_DESKTOP_SETUP_STANDIN = $standIn; WT_STATE = $c.State; WT_LOG = $c.Log }
      Assert-WtEqual $r.ExitCode 2 'Exit code'
      Assert-WtEqual $r.Stderr.Trim() 'Usage: agentspace-desktop-setup.ps1 -Check | -Install' 'stderr'
    }
    Assert-WtEqual (Read-WtText -Path $c.Log) '' 'What was done'
  }

  Test-WtCase 'Seam: Nothing was written outside the throwaway home' { Assert-WtRealMarkUnchanged -Before $realBefore }
} finally {
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
