# agentspace-dcv.ps1: Amazon DCV on a Windows GPU host, so that a person can see the agents' desktop (D206
# V1 to V3, N2 and P4; D208 S4 and S5; docs/operator.md, Windows hosts, The desktop's viewer (DCV)), run under
# PowerShell 7, every form as SYSTEM, and -Start and -Stop as the host's own agent too, since a join of
# Tailscale runs them over ssh (#0560). RFC 2119 keywords in these comments; the capitals are load-bearing.
#
#   agentspace-dcv.ps1 -Check     Exit 0 when DCV works as below, 10 when it does not. It changes nothing,
#                                 and ends within 60 seconds.
#   agentspace-dcv.ps1 -Install   Exit 0 when done, 3010 when the host needs a restart first, 1 when it
#                                 failed. It never restarts the host.
#   agentspace-dcv.ps1 -Fetch     Exit 0 when the pinned package is fetched for a later -Install, or there is
#                                 nothing to fetch, 1 when it failed. It installs nothing.
#   agentspace-dcv.ps1 -Start     Exit 0 when DCV runs and listens on every address it should and on no
#                                 other, 1 when not. It ends within 180 seconds. Each boot's task runs it,
#                                 and a join of Tailscale does (#0560); it is safe at any time.
#   agentspace-dcv.ps1 -Stop      Exit 0 when no DCV server runs after it, 1 when one may, or while an install
#                                 runs. It ends within 60 seconds. A join of Tailscale runs it first (#0560).
#
# Any other arguments are one line on stderr and exit 2, with nothing done. The last line of stdout is
# always the answer in words. A host with no NVIDIA device is skipped in one line, exit 0 (N5), but for -Stop,
# which asks for no device: it stops a server wherever one runs.
#
# DCV asks for no password (V1), so WHERE IT LISTENS IS ITS ONE GUARD: 127.0.0.1:8443, and port 8443 of the
# host's Tailscale address when it has one, TCP and UDP both, and nothing else (S5). The server MUST NOT be
# started before its addresses are set: DCV's own default is every address of the host. No address of the
# host's is ever printed or logged; the words are loopback, the Tailscale address and another address.
#
# The Tailscale address is the first line of tailscale.exe ip -4, taken only when tailscale.exe status --json
# says Running and the address is in 100.64.0.0/10. Tailscale not installed, not joined or not running is no
# address, and no failure (S4). Nor is a Tailscale that has joined and gives no address now, for -Check and for
# -Install: DCV then listens on loopback, and nowhere else but the Tailscale address in its own settings, whose
# listeners may be missing. -Start is still 1 then. One bad answer of tailscale.exe or dcv.exe never causes an
# install or a restart of the server.
#
# -Check answers for a host with no NVIDIA device first, then 10 while a restart that an install asked for in
# this boot is still to come, then 10 while an install still runs. It then fails, naming all that is wrong,
# unless the server runs with agent's session, licensed by EC2 for good (a trial of 30 days is no pass); its
# processes listen where they should, over TCP and over UDP, and nowhere else, by the host's own list; every
# setting below holds its value; and the next boot would start it so. A server that is older than NVIDIA's
# driver is no failure, nor is a DCV of another version than the pinned one: a pass says it in its line.
#
# -Install holds dcv-install.lock in the state folder open, shared with nobody, from its start to the end of
# its process, so a second one meanwhile fails with nothing done. It then:
#   1. Answers for a host with no NVIDIA device. On any other it fails, with nothing started, while the
#      msiexec of an earlier install that died still runs: dcv-work was made in this boot and Windows
#      Installer is busy.
#      A dcv-work with no install behind it is removed first, and one that cannot be is a warning.
#   2. Answers 3010 again, with nothing started, while dcv-restart was written this boot (N2). It is written
#      as soon as msiexec asks for a restart, so that whatever fails after that does not lose it.
#   3. Passes over the install when the pinned version is there, its service too. Else it needs 2 GiB free on
#      C:. It waits for a -Fetch that still runs, for at most 300 seconds, and then takes the package that
#      -Fetch left, by moving it into dcv-work, when its SHA-256 is the pinned one there. One that is not, or
#      that cannot be moved, is thrown away, and the package is downloaded into dcv-work in at most 3 tries: a
#      fetch that failed MUST NOT fail an install. The SHA-256 is checked before anything opens the package.
#      It runs msiexec, with no limit, since an install MUST NOT be stopped half way. An msiexec that exits 1618
#      has installed nothing, since another install has Windows Installer: it is started again every 3 seconds
#      until 300 seconds have gone by since the first 1618. No other code is tried again. With no service, a DCV
#      that Windows still lists is removed first: msiexec does not put it right.
#   4. Removes a firewall rule of DCV's own, NICE DCV Server (In).
#   5. With the server stopped when a setting has another value or none: the service's Manual start, then a
#      list of addresses that is absent or unsafe, as loopback alone, then the other settings, the one that
#      asks for no password last; and then the recovery and the boot's task. The server is stopped for a
#      changed setting only, since a person may be connected.
#   6. Does -Start's work, unless msiexec asked for a restart: the next boot's task then starts the server.
# It needs neither the NVIDIA driver to have had its restart nor anybody signed in. At its end, whatever the
# answer, it removes dcv-fetch, unless a -Fetch still runs, with a warning when it cannot.
#
# -Fetch runs beside an install and beside every other form, and changes the answer of none. It installs nothing,
# starts nothing of the package, stops nothing and changes no setting: it writes dcv-fetch and dcv-fetch.lock in
# the state folder, and its lines in dcv.log. It holds dcv-fetch.lock open, shared with nobody, to the end of its
# process, so a second one meanwhile fails with nothing done. It first removes what an earlier fetch left, unless
# that is the package with the pinned SHA-256. It has nothing to fetch, exit 0, on a host with no NVIDIA device;
# while an install runs; while a restart that an install asked for is still to come; when the pinned version is
# installed, or which one is cannot be told, since -Install then installs none; and when the package is there. Else
# it downloads the package as step 3 does, under another name, checks its SHA-256, and only then gives it its own
# name. When it fails it removes dcv-fetch again.
#
# -Start waits at most 75 seconds for the address of a Tailscale that has joined and has none yet, and then
# starts the server on loopback alone, saying so, exit 1. It writes the addresses, and starts the server;
# one that runs is restarted for two causes alone, and the line says which: its addresses changed, with a
# viewer connected or not; or it started before NVIDIA's driver was installed, which can leave its own
# display at 25 Hz, and then only while nobody is connected and the driver's device works. A server that runs
# is left alone while the address cannot be told. One that at the end still listens on another address is
# stopped, never left, and stays down until the next -Start or -Install, exit 1.
#
# A server can hang, by a fault of Amazon's own, when Tailscale comes up under it: dcv.exe and sc.exe stop then
# give no answer. One that has not stopped in serverStopSeconds is ended by its service's own process ID, for
# -Start, for -Install and for -Stop alike, and the line says so. Windows starts an ended server again after 5
# or 10 seconds, so a stop that is to last looks for recoveryWaitSeconds more, and stops one that came back.
#
# Its lines go to C:\ProgramData\agentspace\dcv.log, with the time in UTC; -Check writes none.
#
# The test seam (docs/operator.md, Windows hosts, The tests' seams): AGENTSPACE_DCV_STATE and
# AGENTSPACE_DCV_FACTS, set together or not at all. Set, they name the state folder and a JSON file holding
# dcv, tailscale, netstat and msiexec, each the path of a program's stand-in; sha256, in place of the pin's;
# and host, the path of a PowerShell file that defines every function named *-AgentspaceHost*. Those
# functions are the only ones that touch Windows itself, and under the seam this file's own are never
# defined, so a test cannot reach the machine it runs on. Each path MUST be in the folder of the facts
# file. The waits are then a few seconds. No task, script or file the install puts on a host sets either.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
# The server, pinned, never the newest: its version, the SHA-256 of its package (80,359,424 bytes) and where
# it is. The link MUST be the version's own, never the one without a version, whose file changes. A move MUST
# change these four and operator.md's table together.
$DcvVersion = '2026.0'
$DcvBuild = '26285'
$DcvSha256 = 'ad5872981048626af14049ac2961d2c9727bec8f6d525daa8798dafb798f144a'
$DcvUrl = 'https://d1uj6qtbmh3dt5.cloudfront.net/2026.0/Servers/nice-dcv-server-x64-Release-2026.0-26285.msi'
$dcvName = 'DCV ' + $DcvVersion + '-' + $DcvBuild
$scriptName = 'agentspace-dcv'
$seamNames = @('AGENTSPACE_DCV_STATE', 'AGENTSPACE_DCV_FACTS')
$dcvPort = 8443
$dcvService = 'dcvserver'
$dcvSession = 'console'
$dcvOwner = 'agent'
# The settings, but for the two lists of addresses, which -Start writes: the key under DCV's own, the name,
# the registry's kind and the value. operator.md's table says why each is there. They are written in this order,
# and the one that asks for no password MUST stay the last. The layout's size is the one a desktop has when no other
# is kept (Set-AgentspaceKeptLayout).
$dcvSettings = @(
    @('connectivity', 'enable-quic-frontend', 'DWord', 1),
    @('connectivity', 'idle-timeout', 'DWord', 0),
    @('security', 'os-auto-lock', 'DWord', 0),
    @('session-management', 'create-session', 'DWord', 1),
    @('session-management\automatic-console-session', 'owner', 'String', $dcvOwner),
    @('display', 'target-fps', 'DWord', 60),
    @('display', 'enable-client-resize', 'DWord', 0),
    @('display', 'console-session-default-layout', 'String', '[{''w'':<1920>, ''h'':<1080>, ''x'':<0>, ''y'':<0>}]'),
    @('display', 'max-num-heads', 'DWord', 1),
    @('security', 'authentication', 'String', 'none')
)
$endpointNames = @('web-listen-endpoints', 'quic-listen-endpoints')
# The service's recovery: started again 5, 5 and 10 seconds after a failure, an exit of its own included,
# and the count back at 0 after a day.
$recoveryDelays = @(5000, 5000, 10000)
$recoveryResetSeconds = 86400
$pwsh7Path = 'C:\Program Files\PowerShell\7\pwsh.exe'
$taskArguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File C:\ProgramData\agentspace\agentspace-dcv.ps1 -Start'
# What an install needs free on C:, in GiB: the package's 0.1, the copy Windows Installer keeps, the
# server's own files, and some to spare.
$dcvNeededGiB = 2
# The limits, in seconds: Windows' answers through CIM, all of a run's together; one answer of dcv.exe, of
# tailscale.exe, and of netstat.exe, sc.exe or schtasks.exe; and what a program gets to end once it is
# stopped. -Check asks Windows at most twice, dcv.exe once, tailscale.exe twice, netstat.exe once and
# schtasks.exe once; and when all is right sc.exe once and Windows again, in what is left of its limit, for the
# server's age. The sum, 51, MUST stay under 60, which is what -Check promises; operator.md gives it. When
# Windows' own list does not name the pinned build, dcv.exe is asked for its version in what is left of
# checkEndSeconds, that same sum, so that this adds nothing to it.
$cimLimitSeconds = 15
$dcvLimitSeconds = 8
$tailscaleLimitSeconds = 3
$toolLimitSeconds = 3
$stopLimitSeconds = 2
$checkEndSeconds = 51
# -Start's own: from its start, the end of the wait for Tailscale's address; the wait for another -Start or
# -Stop; the server's stop, sc.exe's answer to it included; the end of one that did not stop; its start, until
# it listens where it should; the time, from -Start's start, by which that wait ends; and how long a server that
# is to stay down is looked at, which MUST be longer than the longest of recoveryDelays below. The sum with a
# hung server, which then listens on another address and hangs again, is 170, and MUST stay under 180, which is
# what -Start promises. -Stop's is 52, with stopAskSeconds for the one thing it may ask Windows through CIM, and
# MUST stay under 60. operator.md gives both.
$tailscaleWaitSeconds = 75
$startLockSeconds = 5
$serverStopSeconds = 10
$serverEndSeconds = 5
$serveSeconds = 35
$startEndSeconds = 123
$recoveryWaitSeconds = 12
$stopAskSeconds = 5
$askAgainMilliseconds = 3000
# How often a file or a folder that is still held is tried, askAgainMilliseconds apart.
$removeTries = 10
$downloadTries = 3
$downloadPauseSeconds = 5
# How long msiexec is tried again while another install holds Windows Installer, and how far apart.
$busyWaitSeconds = 300
$busyPauseSeconds = 3
# How long an install waits for a fetch that still runs.
$fetchWaitSeconds = 300

function Write-AgentspaceError([string]$Text) {
    [Console]::Error.WriteLine($Text)
}

function Get-AgentspaceUnixNow {
    return [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
}

# Appends one line to a log with the time in UTC; a log past 1 MiB is renamed over <name>.1 first.
function Write-AgentspaceLog([string]$LogPath, [string]$Text) {
    if ([string]::IsNullOrEmpty($LogPath)) { return }
    try {
        if ([IO.File]::Exists($LogPath) -and [IO.FileInfo]::new($LogPath).Length -gt 1048576) { Move-Item -LiteralPath $LogPath -Destination ($LogPath + '.1') -Force }
        $stamp = [DateTime]::UtcNow.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture)
        [IO.File]::AppendAllText($LogPath, ($stamp + ' ' + $Text + "`n"))
    } catch {
    }
}

# A JSON value that is a whole number, as a long; $null otherwise.
function ConvertTo-AgentspaceLong($Value) {
    if ($null -eq $Value) { return $null }
    if ($Value -is [bool] -or $Value -is [string]) { return $null }
    try {
        if ($Value -is [int] -or $Value -is [long] -or $Value -is [int16] -or $Value -is [byte]) { return [long]$Value }
        if ($Value -is [double] -or $Value -is [decimal] -or $Value -is [single]) {
            if ([Math]::Floor([double]$Value) -eq [double]$Value) { return [long]$Value }
            return $null
        }
        if ($Value.GetType().FullName -eq 'System.Numerics.BigInteger') { return [long]$Value }
    } catch {
        return $null
    }
    return $null
}

# Whether the file exists and its last write is at or after this boot's start.
function Test-AgentspaceThisBoot([string]$FilePath, [long]$BootSeconds) {
    if (-not (Test-Path -LiteralPath $FilePath -PathType Leaf)) { return $false }
    $fileItem = Get-Item -LiteralPath $FilePath -Force
    return ([DateTimeOffset]::new($fileItem.LastWriteTimeUtc).ToUnixTimeSeconds() -ge $BootSeconds)
}

# Text a program or an error gave, as part of one line, cut at Limit characters. An address of the host's
# MUST NOT be printed or logged, so whatever has the form of one is masked here, before the cut.
function Format-AgentspaceOneLine([string]$Text, [int]$Limit = 200) {
    $line = ($Text -replace '[\s\p{C}]+', ' ').Trim()
    $line = $line -replace '(?<![0-9.])[0-9]{1,3}(\.[0-9]{1,3}){3}(?![0-9])', '<address>'
    $line = $line -replace '(?i)(?<![0-9a-f:])(?=[0-9a-f:]*::|([0-9a-f]+:){4})[0-9a-f:]{3,}', '<address>'
    if ($line.Length -gt $Limit) { $line = $line.Substring(0, $Limit) + '...' }
    return $line
}

# Whether an account name is the host's own user agent: <computer name>\agent whole, compared as Windows compares
# account names, as install.ps1's Test-AgentspaceHostAgent (pin P17), whose name is one of the seam's here. A
# domain's agent, or any other \agent, is not it.
function Test-AgentspaceAgentAccount([string]$AccountName) {
    [string]::Equals($AccountName, ([Environment]::MachineName + '\agent'), [StringComparison]::OrdinalIgnoreCase)
}

# Whether an account may run a form: SYSTEM any, and the host's own agent -Start and -Stop alone. '' is arguments
# that are no form, which agent is told as SYSTEM is. Both MUST stay pure, since the account guard calls them.
function Test-AgentspaceMayRun([string]$Form, [string]$Sid, [string]$AccountName) {
    $Sid -eq 'S-1-5-18' -or (@('', '-Start', '-Stop') -contains $Form -and (Test-AgentspaceAgentAccount $AccountName))
}

$seamSet = @($seamNames | Where-Object { -not [string]::IsNullOrEmpty([Environment]::GetEnvironmentVariable($_)) })
if ($seamSet.Count -gt 0 -and $seamSet.Count -lt $seamNames.Count) {
    Write-AgentspaceError ($scriptName + ': ' + ($seamNames -join ', ') + ' are set together or not at all; nothing was done')
    exit 1
}
$underSeam = ($seamSet.Count -eq $seamNames.Count)

# The form asked for, or '' when the arguments are no one form. It is read here, with no effect, since the guard
# has to know it, and not by a param block.
$form = if ($args.Count -eq 1 -and @('-Check', '-Install', '-Fetch', '-Start', '-Stop') -contains [string]$args[0]) { [string]$args[0] } else { '' }

# The account guard (pin P13): without its seam it acts on the machine it runs on, so it runs only as SYSTEM
# (S-1-5-18), as a full run and the boot's task run it, and for -Start and -Stop as the host's own agent, as a
# join of Tailscale runs them. A run as anyone else, a test that left its seam unset among them, does nothing.
# It MUST stay the first statement after the form, with nothing before it that writes, makes, starts or logs
# anything.
if (-not $underSeam -and -not (Test-AgentspaceMayRun $form ([System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value) ([System.Security.Principal.WindowsIdentity]::GetCurrent().Name))) {
    Write-AgentspaceError ($scriptName + ': without its test seam it runs only as SYSTEM, and as agent for -Start and -Stop alone; nothing was done')
    exit 1
}

if ($form -eq '') {
    Write-AgentspaceError ($scriptName + ': give -Check, -Install, -Fetch, -Start or -Stop, exactly one, and nothing else; nothing was done')
    exit 2
}
$action = $form.Substring(1).ToLowerInvariant()

if ($underSeam) {
    $stateDir = $env:AGENTSPACE_DCV_STATE
    $factsPath = $env:AGENTSPACE_DCV_FACTS
    $factsBad = $false
    $facts = $null
    try {
        $facts = Get-Content -LiteralPath $factsPath -Raw -ErrorAction Stop | ConvertFrom-Json -ErrorAction Stop
        $factsFolder = [IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($factsPath)) + '\'
        if (-not ($facts -is [System.Management.Automation.PSCustomObject])) { $factsBad = $true }
        foreach ($name in @('dcv', 'tailscale', 'netstat', 'msiexec', 'host')) {
            # A path outside the test's own folder could be a program of the machine's.
            if ($factsBad -or -not ($facts.$name -is [string]) -or -not [IO.Path]::IsPathFullyQualified($facts.$name) -or
                -not [IO.Path]::GetFullPath($facts.$name).StartsWith($factsFolder, [StringComparison]::OrdinalIgnoreCase)) { $factsBad = $true }
        }
        if (-not $factsBad -and (-not ($facts.sha256 -is [string]) -or $facts.sha256 -notmatch '^[0-9a-f]{64}$')) { $factsBad = $true }
        if (-not $factsBad -and -not (Test-Path -LiteralPath $facts.host -PathType Leaf)) { $factsBad = $true }
    } catch {
        $factsBad = $true
    }
    if ($factsBad) {
        Write-AgentspaceError ($scriptName + ': ' + $factsPath + ' cannot be read as the test''s facts; nothing was done')
        exit 1
    }
    $dcvExe = $facts.dcv
    $tailscaleExe = $facts.tailscale
    $netstatExe = $facts.netstat
    $msiexecExe = $facts.msiexec
    $packageSha256 = $facts.sha256
    $dcvLimitSeconds = 15
    $tailscaleLimitSeconds = 15
    $toolLimitSeconds = 15
    $tailscaleWaitSeconds = 4
    $startLockSeconds = 1
    $serverStopSeconds = 2
    $serverEndSeconds = 2
    $serveSeconds = 2
    $recoveryWaitSeconds = 2
    $checkEndSeconds = 120
    $askAgainMilliseconds = 200
    $downloadPauseSeconds = 0
    $busyWaitSeconds = 2
    $busyPauseSeconds = 0
    $fetchWaitSeconds = 10
    # Every function named *-AgentspaceHost*, the test's own.
    . $facts.host
} else {
    $stateDir = 'C:\ProgramData\agentspace'
    $dcvExe = 'C:\Program Files\NICE\DCV\Server\bin\dcv.exe'
    $tailscaleExe = 'C:\Program Files\Tailscale\tailscale.exe'
    $netstatExe = 'C:\Windows\System32\netstat.exe'
    $msiexecExe = 'C:\Windows\System32\msiexec.exe'
    $packageSha256 = $DcvSha256

    # Windows itself. Whatever reads or changes it, but for the four programs above, MUST be a function
    # here, named *-AgentspaceHost*, so that the seam replaces it.

    # One query of Windows, in what is left of the queries' own limit: all of a class, or one property of a
    # Win32_PnPEntity. Every query MUST be made here.
    function Get-AgentspaceHostCim([string]$ClassName, $Device = $null, [string]$PropertyKey = '') {
        $clock = [System.Diagnostics.Stopwatch]::StartNew()
        $limit = [Math]::Max(1, $script:cimLimitSeconds)
        try {
            if ($null -eq $Device) { return @(Get-CimInstance -ClassName $ClassName -OperationTimeoutSec $limit) }
            return @((Invoke-CimMethod -InputObject $Device -MethodName 'GetDeviceProperties' -Arguments @{ devicePropertyKeys = [string[]]@($PropertyKey) } -OperationTimeoutSec $limit).deviceProperties)
        } finally {
            $script:cimLimitSeconds -= [int][Math]::Ceiling($clock.Elapsed.TotalSeconds)
        }
    }

    # The PNP device IDs of the devices that are there now.
    function Get-AgentspaceHostDevices {
        return @(Get-AgentspaceHostCim 'Win32_PnPEntity' | Where-Object { $_.Present } | ForEach-Object { [string]$_.PNPDeviceID })
    }

    # This boot's start, as Unix seconds.
    function Get-AgentspaceHostBoot {
        $bootTime = @(Get-AgentspaceHostCim 'Win32_OperatingSystem')[0].LastBootUpTime
        return [DateTimeOffset]::new($bootTime.ToUniversalTime()).ToUnixTimeSeconds()
    }

    # NVIDIA's display devices: when the newest of their drivers was installed, as Unix seconds, and whether
    # every one works. Windows keeps that date over a restart. $null when there is no such device, no date, or
    # nothing left of the queries' limit, so that this adds nothing to it.
    function Get-AgentspaceHostDriver {
        if ($script:cimLimitSeconds -lt 1) { return $null }
        $devices = @(Get-AgentspaceHostCim 'Win32_PnPEntity' | Where-Object { $_.Present -and $_.PNPClass -ceq 'Display' -and ([string]$_.PNPDeviceID).StartsWith('PCI\VEN_10DE', [StringComparison]::OrdinalIgnoreCase) })
        $newest = $null
        foreach ($device in $devices) {
            if ($script:cimLimitSeconds -lt 1) { return $null }
            $said = @(Get-AgentspaceHostCim 'Win32_PnPEntity' $device 'DEVPKEY_Device_InstallDate')[0].Data
            if (-not ($said -is [DateTime])) { return $null }
            $seconds = [DateTimeOffset]::new($said.ToUniversalTime()).ToUnixTimeSeconds()
            if ($null -eq $newest -or $seconds -gt $newest) { $newest = $seconds }
        }
        if ($null -eq $newest) { return $null }
        return @{ InstalledAt = $newest; Works = (@($devices | Where-Object { $_.ConfigManagerErrorCode -ne 0 }).Count -eq 0) }
    }

    function Get-AgentspaceHostFreeBytes {
        return [IO.DriveInfo]::new('C').AvailableFreeSpace
    }

    # A service's state and start mode, or $null when Windows says that there is no such service. One that Windows gives no
    # answer for is unreadable, neither absent nor Stopped: an install removes and puts in anew a DCV that is absent, and
    # -Stop says of either that no server runs. Get-Service MUST NOT be asked, since it calls every failure "not found".
    function Get-AgentspaceHostService([string]$Name) {
        $service = [System.ServiceProcess.ServiceController]::new($Name)
        try {
            # By their methods, since PowerShell reads a property that fails as $null.
            return @{ State = [string]$service.get_Status(); StartMode = [string]$service.get_StartType() }
        } catch {
            # 1060: there is no such service.
            if ($_.Exception.GetBaseException().NativeErrorCode -eq 1060) { return $null }
            return @{ State = 'unreadable'; StartMode = 'unreadable' }
        } finally {
            $service.Dispose()
        }
    }

    # sc.exe on DCV's service. Its answer to a start or a stop only says that Windows took the order.
    function Invoke-AgentspaceHostServiceControl([string[]]$ArgumentList) {
        $answer = Invoke-AgentspaceBounded 'C:\Windows\System32\sc.exe' $ArgumentList $toolLimitSeconds
        if ($null -eq $answer.ExitCode) { throw ('sc.exe ' + $ArgumentList[0] + ' gave no answer in ' + $toolLimitSeconds + ' seconds') }
        return $answer.ExitCode
    }

    function Start-AgentspaceHostServer {
        [void](Invoke-AgentspaceHostServiceControl @('start', $dcvService))
    }

    function Stop-AgentspaceHostServer {
        [void](Invoke-AgentspaceHostServiceControl @('stop', $dcvService))
    }

    # The server's process, by the ID that its service has for it, or $null when it has none. It MUST NOT be
    # looked for by a name.
    function Get-AgentspaceHostServerProcess {
        $answer = Invoke-AgentspaceBounded 'C:\Windows\System32\sc.exe' @('queryex', $dcvService) $toolLimitSeconds
        if ($answer.ExitCode -ne 0 -or $answer.Output -notmatch '(?m)^\s*PID\s*:\s*([1-9][0-9]*)\s*$') { return $null }
        return [System.Diagnostics.Process]::GetProcessById([int]$Matches[1])
    }

    # When the server's process started, as Unix seconds, or $null.
    function Get-AgentspaceHostServerStarted {
        $process = Get-AgentspaceHostServerProcess
        if ($null -eq $process) { return $null }
        try { return [DateTimeOffset]::new($process.StartTime.ToUniversalTime()).ToUnixTimeSeconds() } finally { $process.Dispose() }
    }

    # Ends the server's process, that one alone, as its own crash does.
    function Stop-AgentspaceHostServerProcess {
        $process = Get-AgentspaceHostServerProcess
        if ($null -eq $process) { return }
        try { $process.Kill() } finally { $process.Dispose() }
    }

    # What Windows keeps of the service's recovery: its actions, as bytes, and whether an exit of the
    # service's own counts as a failure.
    function Get-AgentspaceHostRecovery {
        $key = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey('SYSTEM\CurrentControlSet\Services\' + $dcvService)
        if ($null -eq $key) { return @{ Actions = $null; Flag = $null } }
        try {
            return @{ Actions = $key.GetValue('FailureActions'); Flag = $key.GetValue('FailureActionsOnNonCrashFailures') }
        } finally {
            $key.Dispose()
        }
    }

    function Set-AgentspaceHostRecovery {
        $steps = (@($recoveryDelays | ForEach-Object { 'restart/' + $_ }) -join '/')
        $code = Invoke-AgentspaceHostServiceControl @('failure', $dcvService, 'reset=', [string]$recoveryResetSeconds, 'actions=', $steps)
        if ($code -ne 0) { throw ('sc.exe failure exited ' + $code) }
        $code = Invoke-AgentspaceHostServiceControl @('failureflag', $dcvService, '1')
        if ($code -ne 0) { throw ('sc.exe failureflag exited ' + $code) }
    }

    function Set-AgentspaceHostManualStart {
        $code = Invoke-AgentspaceHostServiceControl @('config', $dcvService, 'start=', 'demand')
        if ($code -ne 0) { throw ('sc.exe config exited ' + $code) }
    }

    # One setting of DCV's, its kind and its value, or $null. DCV runs as SYSTEM and reads SYSTEM's own.
    function Get-AgentspaceHostSetting([string]$Key, [string]$Name) {
        $open = [Microsoft.Win32.Registry]::Users.OpenSubKey('S-1-5-18\Software\GSettings\com\nicesoftware\dcv\' + $Key)
        if ($null -eq $open) { return $null }
        try {
            $value = $open.GetValue($Name)
            if ($null -eq $value) { return $null }
            return @{ Kind = [string]$open.GetValueKind($Name); Value = $value }
        } finally {
            $open.Dispose()
        }
    }

    function Set-AgentspaceHostSetting([string]$Key, [string]$Name, [string]$Kind, $Value) {
        $open = [Microsoft.Win32.Registry]::Users.CreateSubKey('S-1-5-18\Software\GSettings\com\nicesoftware\dcv\' + $Key)
        try {
            $open.SetValue($Name, $Value, [Microsoft.Win32.RegistryValueKind]$Kind)
        } finally {
            $open.Dispose()
        }
    }

    # What Windows lists as installed, each a Key, which is the product's code for a package of Windows
    # Installer's, a Name and a Version.
    function Get-AgentspaceHostInstalled {
        $root = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey('SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall')
        try {
            return @(foreach ($name in $root.GetSubKeyNames()) {
                $entry = $root.OpenSubKey($name)
                if ($null -eq $entry) { continue }
                try { @{ Key = $name; Name = [string]$entry.GetValue('DisplayName'); Version = [string]$entry.GetValue('DisplayVersion') } } finally { $entry.Dispose() }
            })
        } finally {
            $root.Dispose()
        }
    }

    # The boot's task as Task Scheduler's own XML, or '' when it is not registered.
    function Get-AgentspaceHostTask {
        $answer = Invoke-AgentspaceBounded 'C:\Windows\System32\schtasks.exe' @('/query', '/tn', '\agentspace\agentspace-dcv-start', '/xml') $toolLimitSeconds
        if ($null -eq $answer.ExitCode) { throw ('schtasks.exe gave no answer in ' + $toolLimitSeconds + ' seconds') }
        if ($answer.ExitCode -ne 0) { return '' }
        return $answer.Output
    }

    function Set-AgentspaceHostTask {
        $principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
        $taskAction = New-ScheduledTaskAction -Execute $pwsh7Path -Argument $taskArguments
        $settings = New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew -ExecutionTimeLimit (New-TimeSpan -Minutes 10) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
        Register-ScheduledTask -TaskPath '\agentspace\' -TaskName 'agentspace-dcv-start' -Action $taskAction -Trigger (New-ScheduledTaskTrigger -AtStartup) -Principal $principal -Settings $settings -Force | Out-Null
    }

    # Asks a question whose answer may be that there is none, which a cmdlet says by an error of the category ObjectNotFound.
    # Any other error is no answer, and is thrown. So is that of a cmdlet that is not there, whose category is the same.
    # agentspace-idle-check.ps1, agentspace-patch.ps1 and agentspace-desktop-setup.ps1 hold the same function, and agentspace-dcv.ps1
    # does as Get-AgentspaceHostAnswer.
    function Get-AgentspaceHostAnswer([scriptblock]$Question) {
        try {
            & $Question
        } catch {
            if ($_.Exception -is [Management.Automation.CommandNotFoundException] -or $_.CategoryInfo.Category -ne [Management.Automation.ErrorCategory]::ObjectNotFound) { throw }
        }
    }

    # Removes DCV's own inbound rule, and answers how many there were. It throws when that cannot be read.
    function Remove-AgentspaceHostFirewallRule {
        $rules = @(Get-AgentspaceHostAnswer { Get-NetFirewallRule -DisplayName 'NICE DCV Server (In)' -ErrorAction Stop })
        $rules | Remove-NetFirewallRule
        return $rules.Count
    }

    # The file that agentspace-desktop size keeps the desktop's size in, whole, or $null when there is none.
    function Get-AgentspaceHostKeptSize {
        $path = 'C:\ProgramData\agentspace\desktop-size'
        if (-not [IO.File]::Exists($path)) { return $null }
        return [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($path))
    }

    # The process IDs of DCV's own programs, the server's and its agents'.
    function Get-AgentspaceHostDcvProcesses {
        $ids = @()
        foreach ($process in [System.Diagnostics.Process]::GetProcesses()) {
            if ($process.ProcessName.StartsWith('dcv', [StringComparison]::OrdinalIgnoreCase)) { $ids += $process.Id }
            $process.Dispose()
        }
        return $ids
    }

    # Whether Windows Installer is installing something, by its own mutex, taken and given back at once.
    function Test-AgentspaceHostInstallerBusy {
        $mutex = $null
        try {
            if (-not [System.Threading.Mutex]::TryOpenExisting('Global\_MSIExecute', [ref]$mutex)) { return $false }
        } catch [System.UnauthorizedAccessException] {
            return $true
        }
        try {
            try { $free = $mutex.WaitOne(0) } catch [System.Threading.AbandonedMutexException] { $free = $true }
            if ($free) { $mutex.ReleaseMutex() }
            return (-not $free)
        } finally {
            $mutex.Dispose()
        }
    }

    # The limits install.ps1's CloudWatch step uses: the connect, and any stall. A slow but steady download
    # finishes.
    function Save-AgentspaceHostPackage([string]$Url, [string]$PackagePath) {
        $download = @{ UseBasicParsing = $true; Uri = $Url; OutFile = $PackagePath; TimeoutSec = 600; OperationTimeoutSeconds = 60 }
        Invoke-WebRequest @download
    }
}
$logPath = Join-Path $stateDir 'dcv.log'
$workDir = Join-Path $stateDir 'dcv-work'
$restartPath = Join-Path $stateDir 'dcv-restart'
$lockPath = Join-Path $stateDir 'dcv-install.lock'
$startLockPath = Join-Path $stateDir 'dcv-start.lock'
$packageName = [IO.Path]::GetFileName($DcvUrl)
$fetchDir = Join-Path $stateDir 'dcv-fetch'
$fetchedPath = Join-Path $fetchDir $packageName
$fetchLockPath = $fetchDir + '.lock'

function Write-AgentspaceWarning([string]$Text) {
    Write-AgentspaceLog $logPath ('Warning: ' + $Text)
    Write-AgentspaceError ($scriptName + ': warning: ' + $Text)
}

# Adds 0x8001 (SEM_FAILCRITICALERRORS and SEM_NOOPENFILEERRORBOX) to this process's error mode, so that a
# damaged program file fails its start at once: with neither, Windows can show a dialog that nobody on a
# host can click, and the start waits for it. It adds the bits and clears none. It MUST run before this
# script starts any program. A program started directly, all but msiexec, inherits the mode. msiexec is
# started through the shell and may not inherit it, so nothing here promises that it does. The two calls are
# declared in memory, which takes no compiler. A failure here is one warning line on stderr, since -Check
# writes no log, and it changes no answer.
function Set-AgentspaceErrorMode {
    try {
        Add-AgentspaceErrorMode
    } catch {
        Write-AgentspaceError ($scriptName + ': warning: the error mode could not be set, so a damaged program file may wait on a dialog: ' + (Format-AgentspaceOneLine $_.Exception.Message))
    }
}

function Add-AgentspaceErrorMode {
    $assembly = [System.Reflection.Emit.AssemblyBuilder]::DefineDynamicAssembly([System.Reflection.AssemblyName]::new('AgentspaceErrorMode'), [System.Reflection.Emit.AssemblyBuilderAccess]::Run)
    $builder = $assembly.DefineDynamicModule('AgentspaceErrorMode').DefineType('AgentspaceErrorMode', [System.Reflection.TypeAttributes]::Public)
    foreach ($call in @(@{ Name = 'GetErrorMode'; Takes = [Type[]]@() }, @{ Name = 'SetErrorMode'; Takes = [Type[]]@([uint32]) })) {
        $method = $builder.DefinePInvokeMethod($call.Name, 'kernel32.dll', [System.Reflection.MethodAttributes]'Public, Static, PinvokeImpl', [System.Reflection.CallingConventions]::Standard, [uint32], $call.Takes, [System.Runtime.InteropServices.CallingConvention]::Winapi, [System.Runtime.InteropServices.CharSet]::Unicode)
        $method.SetImplementationFlags([System.Reflection.MethodImplAttributes]::PreserveSig)
    }
    $kernel = $builder.CreateType()
    [void]$kernel::SetErrorMode($kernel::GetErrorMode() -bor 0x8001)
}

# Runs a program that is safe to stop, both its streams read as it writes them so a full pipe never
# holds it, for at most LimitSeconds. Past that it and its children are stopped. Every wait after that
# comes out of stopLimitSeconds, so the whole call ends within the two together. ExitCode is $null when it
# gave no whole answer in time.
function Invoke-AgentspaceBounded([string]$FilePath, [string[]]$ArgumentList, [int]$LimitSeconds) {
    $startInfo = [System.Diagnostics.ProcessStartInfo]::new()
    $startInfo.FileName = $FilePath
    foreach ($argument in $ArgumentList) { $startInfo.ArgumentList.Add($argument) }
    $startInfo.UseShellExecute = $false
    $startInfo.CreateNoWindow = $true
    $startInfo.RedirectStandardInput = $true
    $startInfo.RedirectStandardOutput = $true
    $startInfo.RedirectStandardError = $true
    $startInfo.StandardOutputEncoding = [Text.UTF8Encoding]::new($false)
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $endsAt = ($LimitSeconds + $stopLimitSeconds) * 1000
    $process = [System.Diagnostics.Process]::Start($startInfo)
    try {
        $process.StandardInput.Close()
        $outRead = $process.StandardOutput.ReadToEndAsync()
        $errRead = $process.StandardError.ReadToEndAsync()
        if (-not $process.WaitForExit($LimitSeconds * 1000)) {
            try { $process.Kill($true) } catch { }
            [void]$process.WaitForExit([int][Math]::Max(0, $endsAt - $clock.ElapsedMilliseconds))
            return @{ ExitCode = $null; Output = ''; ErrorOutput = '' }
        }
        foreach ($read in @($outRead, $errRead)) {
            if (-not $read.Wait([int][Math]::Max(0, $endsAt - $clock.ElapsedMilliseconds))) { return @{ ExitCode = $null; Output = ''; ErrorOutput = '' } }
        }
        return @{ ExitCode = $process.ExitCode; Output = $outRead.Result; ErrorOutput = $errRead.Result }
    } finally {
        $process.Dispose()
    }
}

# The NVIDIA devices that are there now. At a boot Windows may not list them yet, so with Tries more than 1
# an answer of none, or no answer, is asked again.
function Get-AgentspaceNvidiaDevices([int]$Tries = 1) {
    for ($try = 1; $true; $try++) {
        $failed = $null
        $ids = @()
        try {
            $ids = @(Get-AgentspaceHostDevices | Where-Object { $_.StartsWith('PCI\VEN_10DE', [StringComparison]::OrdinalIgnoreCase) })
        } catch {
            $failed = $_
        }
        if ($ids.Count -gt 0 -or ($try -ge $Tries -and $null -eq $failed)) { return $ids }
        if ($try -ge $Tries) { throw $failed }
        Start-Sleep -Milliseconds $askAgainMilliseconds
    }
}

# This boot's start, as Unix seconds, asked of Windows once in a run.
function Get-AgentspaceBoot {
    if ($null -eq $script:bootSeconds) { $script:bootSeconds = Get-AgentspaceHostBoot }
    return $script:bootSeconds
}

# Whether a restart that an install asked for in this boot is still to come. It reads only.
function Test-AgentspaceRestartDue {
    if (-not (Test-Path -LiteralPath $restartPath -PathType Leaf)) { return $false }
    return (Test-AgentspaceThisBoot $restartPath (Get-AgentspaceBoot))
}

# Whether another process holds a lock. The file is opened to read, sharing it with everyone, and closed at
# once.
function Test-AgentspaceLockHeld([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $false }
    try {
        [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]'ReadWrite, Delete').Dispose()
        return $false
    } catch {
        # 0x80070020: another process has it open.
        if ($_.Exception.GetBaseException().HResult -ne -2147024864) { throw }
        return $true
    }
}

# Opens a lock for as long as this process lives, or until it is disposed, or answers $null while another
# process has it. It is tried for LimitSeconds, since a check or a scanner can hold it for a moment.
function Open-AgentspaceLock([string]$Path, [int]$LimitSeconds) {
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        try {
            return [IO.File]::Open($Path, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
        } catch {
            # 0x80070020: another process has it open.
            if ($_.Exception.GetBaseException().HResult -ne -2147024864) { throw }
            if ($clock.Elapsed.TotalSeconds -ge $LimitSeconds) { return $null }
            Start-Sleep -Milliseconds 200
        }
    }
}

# Whether an earlier install's msiexec still runs. It runs from System32 and names nothing of the install's,
# so what shows it is dcv-work, which an install that ends removes, beside a busy Windows Installer. No program
# outlives a restart, so a folder made before this boot shows none.
function Test-AgentspaceLeftInstall {
    if (-not (Test-Path -LiteralPath $workDir) -or -not (Test-AgentspaceHostInstallerBusy)) { return $false }
    $made = (Get-Item -LiteralPath $workDir -Force).CreationTimeUtc
    return ([DateTimeOffset]::new($made).ToUnixTimeSeconds() -ge (Get-AgentspaceBoot))
}

# Removes a file or a folder, tried a few times, since a scanner can hold what it has just seen. It says
# whether it is gone.
function Remove-AgentspacePath([string]$Path) {
    for ($try = 1; $try -le $removeTries; $try++) {
        if (-not (Test-Path -LiteralPath $Path)) { return $true }
        if ($try -gt 1) { Start-Sleep -Milliseconds $askAgainMilliseconds }
        try { Remove-Item -LiteralPath $Path -Recurse -Force -ErrorAction Stop } catch { }
    }
    return (-not (Test-Path -LiteralPath $Path))
}

# Asks a program for JSON, once. Why is '' when Json holds its answer, and else says what came of it.
function Get-AgentspaceJson([string]$FilePath, [string[]]$ArgumentList, [int]$LimitSeconds) {
    $name = [IO.Path]::GetFileNameWithoutExtension($FilePath) + '.exe'
    try {
        $answer = Invoke-AgentspaceBounded $FilePath $ArgumentList $LimitSeconds
    } catch {
        return @{ Why = ($name + ' could not be run: ' + (Format-AgentspaceOneLine $_.Exception.Message)); Json = $null }
    }
    if ($null -eq $answer.ExitCode) { return @{ Why = ($name + ' gave no answer in ' + $LimitSeconds + ' seconds'); Json = $null } }
    if ($answer.ExitCode -ne 0) { return @{ Why = ($name + ' ' + $ArgumentList[0] + ' exited ' + $answer.ExitCode); Json = $null } }
    $json = $null
    try { $json = $answer.Output | ConvertFrom-Json -AsHashtable -ErrorAction Stop } catch { }
    if (-not ($json -is [System.Collections.IDictionary])) { return @{ Why = ('the answer of ' + $name + ' ' + $ArgumentList[0] + ' could not be read'); Json = $null } }
    return @{ Why = ''; Json = $json }
}

# Whether an address is in 100.64.0.0/10, the range Tailscale gives its addresses from: the second number is 64
# to 127.
function Test-AgentspaceTailscaleRange([string]$Address) {
    return ($Address -cmatch '^100\.([0-9]{1,3})\.([0-9]{1,3})\.([0-9]{1,3})$' -and [int]$Matches[1] -ge 64 -and [int]$Matches[1] -le 127 -and [int]$Matches[2] -le 255 -and [int]$Matches[3] -le 255)
}

# Tailscale's address, asked for once. Kind is address, with Address; none, when Tailscale is not there, has
# not joined or is turned off; quiet, when its service does not run or it says nothing of having joined,
# which at a boot can be a moment and later is none; waiting, when it has joined and has no address yet; and
# unknown, when it could not be asked. Text says the last two in words.
function Get-AgentspaceTailscale([int]$LimitSeconds) {
    if (-not (Test-Path -LiteralPath $tailscaleExe -PathType Leaf)) { return @{ Kind = 'none'; Address = ''; Text = '' } }
    $status = Get-AgentspaceJson $tailscaleExe @('status', '--json') $LimitSeconds
    if ($status.Why -ne '') {
        $service = Get-AgentspaceHostService 'Tailscale'
        if ($null -eq $service -or $service.State -ceq 'Stopped') { return @{ Kind = 'quiet'; Address = ''; Text = '' } }
        return @{ Kind = 'unknown'; Address = ''; Text = $status.Why }
    }
    $state = [string]$status.Json['BackendState']
    $waiting = @{ Kind = 'waiting'; Address = ''; Text = 'Tailscale has joined and has no address yet' }
    if ($state -ceq 'Starting') { return $waiting }
    if ($state -ceq 'NoState') {
        if ($status.Json['HaveNodeKey'] -eq $true) { return $waiting }
        return @{ Kind = 'quiet'; Address = ''; Text = '' }
    }
    if ($state -ceq '') { return @{ Kind = 'unknown'; Address = ''; Text = 'tailscale.exe status gives no BackendState' } }
    if ($state -cne 'Running') { return @{ Kind = 'none'; Address = ''; Text = '' } }
    try {
        $answer = Invoke-AgentspaceBounded $tailscaleExe @('ip', '-4') $LimitSeconds
    } catch {
        return @{ Kind = 'unknown'; Address = ''; Text = ('tailscale.exe could not be run: ' + (Format-AgentspaceOneLine $_.Exception.Message)) }
    }
    if ($null -eq $answer.ExitCode) { return @{ Kind = 'unknown'; Address = ''; Text = ('tailscale.exe gave no answer in ' + $LimitSeconds + ' seconds') } }
    $first = (($answer.Output -split "`n")[0]).Trim()
    if ($answer.ExitCode -ne 0 -or $first -eq '') { return $waiting }
    if (-not (Test-AgentspaceTailscaleRange $first)) {
        return @{ Kind = 'unknown'; Address = ''; Text = 'tailscale.exe gave an address that is not one of Tailscale''s' }
    }
    return @{ Kind = 'address'; Address = $first; Text = '' }
}

# Tailscale's address for a start, which is at a boot before Tailscale has one: asked until it answers, and
# to $tailscaleWaitSeconds of the start's own clock at most. An answer of none is asked for twice, since it
# can take an address away from a server that runs. Kind is then address, none, waiting or unknown, the last two
# as the last answer gave them.
function Wait-AgentspaceTailscale {
    $nones = 0
    while ($true) {
        $left = $tailscaleWaitSeconds - $script:startClock.Elapsed.TotalSeconds
        $answer = Get-AgentspaceTailscale ([int][Math]::Max(1, [Math]::Min($tailscaleLimitSeconds, $left)))
        if ($answer.Kind -ceq 'address') { return $answer }
        if ($answer.Kind -ceq 'none') { $nones++ } else { $nones = 0 }
        if ($nones -ge 2 -or -not (Test-Path -LiteralPath $tailscaleExe -PathType Leaf)) { return $answer }
        if ($script:startClock.Elapsed.TotalSeconds + $askAgainMilliseconds / 1000 -ge $tailscaleWaitSeconds) {
            if ($answer.Kind -ceq 'quiet') { $answer.Kind = 'none' }
            return $answer
        }
        Start-Sleep -Milliseconds $askAgainMilliseconds
    }
}

# The two lists of addresses as DCV's settings hold them.
function Get-AgentspaceEndpoints([string]$TailscaleAddress) {
    $addresses = @('127.0.0.1')
    if ($TailscaleAddress -ne '') { $addresses += $TailscaleAddress }
    return '[' + (@($addresses | ForEach-Object { '''' + $_ + ':' + $dcvPort + '''' }) -join ', ') + ']'
}

function Test-AgentspaceSetting([string]$Key, [string]$Name, [string]$Kind, $Value) {
    $now = Get-AgentspaceHostSetting $Key $Name
    return ($null -ne $now -and $now.Kind -ceq $Kind -and [string]$now.Value -ceq [string]$Value)
}

# Puts the size that a project keeps for the desktop, when it keeps one, in the layout that the settings above give.
# A file with anything but a size that a desktop MAY have counts as none here: agentspace-desktop-setup.ps1 -Check names
# that fault. The rule and the text MUST be that script's (its Test-DesktopSizeRule): the server gives its screen this
# layout at each start, and 4096 by 480 turned that screen off.
function Set-AgentspaceKeptLayout {
    if ([string](Get-AgentspaceHostKeptSize) -cnotmatch '\A([1-9][0-9]{2,4})x([1-9][0-9]{2,4})\n\z') { return }
    $width = [int]$Matches[1]
    $height = [int]$Matches[2]
    if ($width % 2 -ne 0 -or $height % 2 -ne 0 -or $width -lt 640 -or $width -gt 4096 -or $height -lt 480 -or $height -gt 2160 -or $width * 9 -gt $height * 32) { return }
    $layout = "[{'w':<$width>, 'h':<$height>, 'x':<0>, 'y':<0>}]"
    foreach ($setting in $dcvSettings) { if ($setting[1] -ceq 'console-session-default-layout') { $setting[3] = $layout } }
}

# The names of the settings that hold another value than agentspace's, or none.
function Get-AgentspaceWrongSettings {
    Set-AgentspaceKeptLayout
    return @($dcvSettings | Where-Object { -not (Test-AgentspaceSetting $_[0] $_[1] $_[2] $_[3]) } | ForEach-Object { ($_[0] -replace '\\', '/') + '/' + $_[1] })
}

function Test-AgentspaceEndpoints([string]$TailscaleAddress) {
    $wanted = Get-AgentspaceEndpoints $TailscaleAddress
    return (@($endpointNames | Where-Object { -not (Test-AgentspaceSetting 'connectivity' $_ 'String' $wanted) }).Count -eq 0)
}

# The address beside loopback in one list of DCV's settings, or '' for loopback alone. $null when the list is not
# safe: it is absent, or holds anything but loopback and one address of Tailscale's, each at DCV's port.
function Get-AgentspaceListAddress([string]$Name) {
    $now = Get-AgentspaceHostSetting 'connectivity' $Name
    if ($null -eq $now -or $now.Kind -cne 'String') { return $null }
    $value = [string]$now.Value
    if ($value -ceq (Get-AgentspaceEndpoints '')) { return '' }
    if ($value -cnotmatch ', ''([0-9.]+):[0-9]+''\]$') { return $null }
    $address = $Matches[1]
    if ((Test-AgentspaceTailscaleRange $address) -and $value -ceq (Get-AgentspaceEndpoints $address)) { return $address }
    return $null
}

# The same of both lists together: $null as well when they differ.
function Get-AgentspaceOwnAddress {
    $web = Get-AgentspaceListAddress $endpointNames[0]
    $quic = Get-AgentspaceListAddress $endpointNames[1]
    if ($null -eq $web -or $null -eq $quic -or $web -cne $quic) { return $null }
    return $web
}

# Windows keeps the recovery as SERVICE_FAILURE_ACTIONS, each number 4 bytes: the reset in seconds first, the
# count of the actions fourth, and from the 20th byte each action's kind, 1 for a restart, and its delay.
function Test-AgentspaceRecovery {
    $now = Get-AgentspaceHostRecovery
    $bytes = [byte[]]@($now.Actions)
    if ($now.Flag -ne 1 -or $bytes.Length -lt (20 + 8 * $recoveryDelays.Count)) { return $false }
    if ([BitConverter]::ToInt32($bytes, 0) -ne $recoveryResetSeconds -or [BitConverter]::ToInt32($bytes, 12) -ne $recoveryDelays.Count) { return $false }
    for ($i = 0; $i -lt $recoveryDelays.Count; $i++) {
        if ([BitConverter]::ToInt32($bytes, 20 + 8 * $i) -ne 1 -or [BitConverter]::ToInt32($bytes, 24 + 8 * $i) -ne $recoveryDelays[$i]) { return $false }
    }
    return $true
}

# Whether the boot's task is registered as Set-AgentspaceHostTask registers it, and is not turned off.
function Test-AgentspaceBootTask {
    $text = ((Get-AgentspaceHostTask) -replace "`0", '').Trim()
    if ($text -eq '') { return $false }
    try { $task = ([xml]$text).Task } catch { return $false }
    if ($null -eq $task.Triggers.SelectSingleNode('*[local-name()="BootTrigger"]')) { return $false }
    if ([string]$task.Settings.Enabled -ieq 'false' -or [string]$task.Triggers.BootTrigger.Enabled -ieq 'false') { return $false }
    return ([string]$task.Actions.Exec.Command -ieq $pwsh7Path -and [string]$task.Actions.Exec.Arguments -ceq $taskArguments)
}

# What is wrong with where DCV listens, in words with no address in them; none when it is right: TCP and UDP
# on each wanted address at DCV's port, and nothing else. It is read from the host's own list, by the IDs of
# DCV's own processes. In netstat's list a TCP listener is a line whose other end is port 0, whatever word
# Windows' language has for its state, and every UDP line is a listener. With AddressMayBeMissing, a listener on
# the Tailscale address may be missing, since the host does not have that address now.
function Get-AgentspaceListenerFaults([string]$TailscaleAddress, [bool]$AddressMayBeMissing = $false) {
    $answer = Invoke-AgentspaceBounded $netstatExe @('-ano') $toolLimitSeconds
    if ($null -eq $answer.ExitCode) { return @('netstat.exe gave no answer in ' + $toolLimitSeconds + ' seconds, so where DCV listens is not known') }
    $ids = @(Get-AgentspaceHostDcvProcesses | ForEach-Object { [string]$_ })
    $found = @()
    $rows = 0
    foreach ($line in ($answer.Output -split "`n")) {
        $parts = @($line.Trim() -split '\s+')
        if ($parts[0] -ceq 'TCP' -and $parts.Count -ge 5) {
            $rows++
            if (-not $parts[2].EndsWith(':0', [StringComparison]::Ordinal)) { continue }
        } elseif ($parts[0] -ceq 'UDP' -and $parts.Count -ge 4) {
            $rows++
        } else {
            continue
        }
        if ($ids -contains $parts[-1]) { $found += ($parts[0] + ' ' + $parts[1]) }
    }
    if ($answer.ExitCode -ne 0 -or $rows -eq 0) { return @('the answer of netstat.exe could not be read, so where DCV listens is not known') }
    $faults = @()
    $wanted = @()
    $places = @(, @('loopback', '127.0.0.1'))
    if ($TailscaleAddress -ne '') { $places += , @('the Tailscale address', $TailscaleAddress) }
    foreach ($place in $places) {
        foreach ($protocol in @('TCP', 'UDP')) {
            $one = $protocol + ' ' + $place[1] + ':' + $dcvPort
            $wanted += $one
            if ($AddressMayBeMissing -and $place[1] -ceq $TailscaleAddress) { continue }
            if ($found -cnotcontains $one) { $faults += ('DCV does not listen over ' + $protocol + ' on ' + $place[0]) }
        }
    }
    $elsewhere = 0
    $otherPort = 0
    foreach ($one in $found) {
        if ($wanted -ccontains $one) { continue }
        $address = $one.Substring(4, $one.LastIndexOf(':') - 4)
        if (@($places | Where-Object { $_[1] -ceq $address }).Count -gt 0) { $otherPort++ } else { $elsewhere++ }
    }
    if ($elsewhere -gt 0) { $faults += ('DCV listens on another address (listeners: ' + $elsewhere + ')') }
    if ($otherPort -gt 0) { $faults += ('DCV listens on another port (listeners: ' + $otherPort + ')') }
    return $faults
}

# Whether those words say that DCV listens on another address.
function Test-AgentspaceElsewhere([string[]]$Faults) {
    return (@($Faults | Where-Object { $_ -like 'DCV listens on another address*' }).Count -gt 0)
}

# What is wrong with DCV's session and its license, in words; none when both are right.
function Get-AgentspaceSessionFaults {
    $answer = Get-AgentspaceJson $dcvExe @('describe-session', $dcvSession, '--json') $dcvLimitSeconds
    if ($answer.Why -ne '') { return @($answer.Why + ', asked for the session ' + $dcvSession) }
    $session = $answer.Json
    $faults = @()
    foreach ($pair in @(@('owner', $dcvOwner), @('status', 'running'))) {
        if ([string]$session[$pair[0]] -ine $pair[1]) { $faults += ('the session''s ' + $pair[0] + ' is ' + (Format-AgentspaceSaid $session[$pair[0]]) + ', not ' + $pair[1]) }
    }
    # Licensed for good, by EC2: a trial opens a session too, for 30 days, and then does not.
    $license = $null
    foreach ($one in @($session['licenses'])) {
        if ($one -is [System.Collections.IDictionary] -and [string]$one['product'] -ceq 'dcv') { $license = $one }
    }
    if ($null -eq $license) { $license = @{} }
    if ([string]$session['licensing-mode'] -cne 'EC2' -or [string]$license['status'] -ine 'licensed' -or [string]$license['expiration-date'] -ne '') {
        $faults += ('the license is not EC2''s: DCV says licensing-mode ' + (Format-AgentspaceSaid $session['licensing-mode']) + ', status ' + (Format-AgentspaceSaid $license['status']) + ', expiration-date ' + (Format-AgentspaceSaid $license['expiration-date']))
    }
    return $faults
}

# One value of DCV's answer, quoted in a line.
function Format-AgentspaceSaid($Value) {
    if ($Value -is [DateTime]) { $Value = $Value.ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture) }
    $text = Format-AgentspaceOneLine ([string]$Value) 60
    if ($text -eq '') { return 'nothing' }
    return $text
}

# Everything that keeps DCV from being right, in words, the ones a person meets first in front. It changes
# nothing.
function Get-AgentspaceDcvFaults {
    $service = Get-AgentspaceHostService $dcvService
    if ($null -eq $service) { return @('DCV is not installed') }
    if ($service.State -ceq 'unreadable') { return @('DCV''s service could not be read') }
    $faults = @()
    if ($service.State -cne 'Running') {
        $faults += 'the DCV server is not running'
    } else {
        $faults += @(Get-AgentspaceSessionFaults)
        $tailscale = Get-AgentspaceTailscale $tailscaleLimitSeconds
        if ($tailscale.Kind -ceq 'unknown') {
            $faults += ($tailscale.Text + ', so where DCV should listen is not known')
        } else {
            # Joined with no address now: the address in DCV's own settings is then the one it may listen on (S4).
            $waiting = ($tailscale.Kind -ceq 'waiting')
            $address = $tailscale.Address
            if ($waiting) { $address = Get-AgentspaceOwnAddress }
            $script:checkPlaces = Format-AgentspacePlaces $address $waiting
            $faults += @(Get-AgentspaceListenerFaults $address $waiting)
            if ($null -eq $address -or -not (Test-AgentspaceEndpoints $address)) { $faults += 'the listen addresses in DCV''s settings are not the ones this host should have' }
        }
    }
    foreach ($name in @(Get-AgentspaceWrongSettings)) { $faults += ('the setting ' + $name + ' is not agentspace''s') }
    if ($service.StartMode -cne 'Manual') { $faults += 'the service''s start is not Manual' }
    if (-not (Test-AgentspaceRecovery)) { $faults += 'the service''s recovery is not agentspace''s' }
    if (-not (Test-AgentspaceBootTask)) { $faults += 'the task that starts DCV at each boot is not agentspace''s' }
    return $faults
}

# Where DCV listens when all is right, in words. Waiting is a Tailscale that has joined and has no address now.
function Format-AgentspacePlaces([string]$TailscaleAddress, [bool]$Waiting = $false) {
    if ($Waiting) { return 'loopback; the viewer has no Tailscale address now, so a person reaches the desktop by the ssh tunnel' }
    if ($TailscaleAddress -ne '') { return 'loopback and the Tailscale address' }
    return 'loopback alone, since this host has no Tailscale address'
}

# Whether the server that runs is older than NVIDIA's driver: older, newer or unknown. A read that failed is
# unknown, never older. Works is whether the driver's device does.
function Get-AgentspaceServerAge {
    try {
        $driver = Get-AgentspaceHostDriver
        $started = Get-AgentspaceHostServerStarted
    } catch {
        return @{ Kind = 'unknown'; Works = $false }
    }
    if ($null -eq $driver -or $null -eq $started) { return @{ Kind = 'unknown'; Works = $false } }
    if ($driver.InstalledAt -gt $started) { return @{ Kind = 'older'; Works = $driver.Works } }
    return @{ Kind = 'newer'; Works = $driver.Works }
}

# How many viewers are connected, or $null when DCV does not say.
function Get-AgentspaceConnections {
    $answer = Get-AgentspaceJson $dcvExe @('describe-session', $dcvSession, '--json') $dcvLimitSeconds
    if ($answer.Why -ne '') { return $null }
    return (ConvertTo-AgentspaceLong $answer.Json['num-of-connections'])
}

# Waits until the service reads Stopped, to a clock's LimitSeconds, and says whether it does.
function Wait-AgentspaceStopped([System.Diagnostics.Stopwatch]$Clock, [int]$LimitSeconds) {
    while ((Get-AgentspaceHostService $dcvService).State -cne 'Stopped') {
        if ($Clock.Elapsed.TotalSeconds -ge $LimitSeconds) { return $false }
        Start-Sleep -Milliseconds 200
    }
    return $true
}

# Asks the server to stop, and says whether it did in serverStopSeconds. A hung one gives sc.exe no answer, which
# is only not stopped yet. Windows refuses the order while the server is still starting, so that is waited for
# first, for half the time at most.
function Request-AgentspaceStop {
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    while ((Get-AgentspaceHostService $dcvService).State -ceq 'StartPending' -and $clock.Elapsed.TotalSeconds -lt $serverStopSeconds / 2) { Start-Sleep -Milliseconds 200 }
    try {
        Stop-AgentspaceHostServer
    } catch {
        Write-AgentspaceLog $logPath ('Not stopped yet: ' + (Format-AgentspaceOneLine $_.Exception.Message))
    }
    return (Wait-AgentspaceStopped $clock $serverStopSeconds)
}

# Stops a server that runs, and ends one that does not stop in time: stopped, ended or failed.
function Stop-AgentspaceServerNow {
    if (Request-AgentspaceStop) { return 'stopped' }
    try {
        Stop-AgentspaceHostServerProcess
    } catch {
        Write-AgentspaceLog $logPath ('The server''s process could not be ended: ' + (Format-AgentspaceOneLine $_.Exception.Message))
    }
    if (Wait-AgentspaceStopped ([System.Diagnostics.Stopwatch]::StartNew()) $serverEndSeconds) { return 'ended' }
    return 'failed'
}

# Stops the server and sees to it that it stays down: Down is whether no server runs, and Text says what was
# done, or why one may run. Windows starts a server that crashed or was ended again, recoveryDelays after it, and
# a server that reads Stopped at the first look can be such a one. So it is looked at for recoveryWaitSeconds
# whatever stopped it, and one that comes back is asked to stop: after a stop that it does itself Windows starts
# it no more. The recovery itself is never changed, so nothing is left wrong when this dies half way.
function Stop-AgentspaceForGood {
    $text = 'the server was stopped already'
    if ((Get-AgentspaceHostService $dcvService).State -cne 'Stopped') {
        $how = Stop-AgentspaceServerNow
        if ($how -ceq 'failed') { return @{ Down = $false; Text = ('the DCV server did not stop in ' + $serverStopSeconds + ' seconds and could not be ended') } }
        $text = 'the server was stopped'
        if ($how -ceq 'ended') { $text = 'the server did not stop in ' + $serverStopSeconds + ' seconds, so it was ended' }
    }
    Write-AgentspaceLog $logPath ('To stay down: ' + $text)
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $back = ''
    while ($true) {
        # Read before the look, so that the last look is never earlier than the end.
        $last = ($clock.Elapsed.TotalSeconds -ge $recoveryWaitSeconds)
        if ((Get-AgentspaceHostService $dcvService).State -cne 'Stopped') {
            Write-AgentspaceLog $logPath 'Windows started the server again'
            if (-not (Request-AgentspaceStop)) { return @{ Down = $false; Text = ($text + '; Windows started it again, and it did not stop in ' + $serverStopSeconds + ' seconds') } }
            $back = '; Windows started it again, and it was stopped once more'
        }
        if ($last) { return @{ Down = $true; Text = ($text + $back) } }
        Start-Sleep -Milliseconds 200
    }
}

# Stops a server that runs, to start it again, and remembers why, and whether a viewer was connected, for the
# answer. Windows starts an ended server again after 5 seconds, so the caller MUST write what it has to write at
# once.
function Stop-AgentspaceServer([string]$For, $Connections) {
    $viewer = 'whether a viewer was connected could not be told'
    if ($Connections -eq 0) { $viewer = 'no viewer was connected' } elseif ($null -ne $Connections) { $viewer = 'a viewer was connected and lost its connection' }
    $ended = ''
    $how = Stop-AgentspaceServerNow
    if ($how -ceq 'failed') { throw ('the DCV server did not stop in ' + $serverStopSeconds + ' seconds and could not be ended, so it was not restarted for ' + $For + ', and nothing was written') }
    if ($how -ceq 'ended') { $ended = '; it did not stop in ' + $serverStopSeconds + ' seconds, so it was ended' }
    $script:restarted = 'the server was restarted for ' + $For + ', and ' + $viewer + $ended
    Write-AgentspaceLog $logPath ('Stopped the server for ' + $For + '; ' + $viewer + $ended)
}

# -Start's work, and the last of -Install's: the addresses, then the server, then a look that it listens
# where it should. The addresses are written with the server stopped, so whatever ends this half way leaves
# no server that listens on others than the settings say. WaitingPasses is -Install's: a Tailscale that has joined
# and has no address is then no failure (S4).
function Start-AgentspaceDcv([bool]$WaitingPasses = $false) {
    if ($null -eq (Get-AgentspaceHostService $dcvService)) { return @{ Code = 1; Text = 'failed; DCV is not installed, so nothing was started' } }
    # Read before the wait for Tailscale, whose limit then holds the time of this too.
    $age = @{ Kind = ''; Works = $false }
    if ((Get-AgentspaceHostService $dcvService).State -cne 'Stopped') { $age = Get-AgentspaceServerAge }
    $tailscale = Wait-AgentspaceTailscale
    $startLock = Open-AgentspaceLock $startLockPath $startLockSeconds
    if ($null -eq $startLock) { return @{ Code = 1; Text = 'failed; another start or a stop is running on this host, so this one did nothing' } }
    try {
        $state = (Get-AgentspaceHostService $dcvService).State
        $running = ($state -cne 'Stopped')
        # One that was asked to stop and still does serves nobody, and no start could begin beside it.
        if ($state -ceq 'StopPending') {
            Stop-AgentspaceServer 'a stop that had not ended' $null
            $running = $false
        }
        # While the address cannot be told, a server that runs keeps the one in its settings, when that is safe.
        # One that does not run cannot start on an address the host does not have, so it gets loopback alone.
        $untold = (@('waiting', 'unknown') -ccontains $tailscale.Kind)
        $address = $tailscale.Address
        $keep = $false
        if ($untold -and $running) {
            $own = Get-AgentspaceOwnAddress
            if ($null -ne $own) { $address = $own; $keep = $true }
        }
        $done = 'the server was running already, and nothing was changed'
        $left = ''
        if (-not (Test-AgentspaceEndpoints $address)) {
            if ($running) {
                Stop-AgentspaceServer 'changed addresses' (Get-AgentspaceConnections)
                $running = $false
            }
            $wanted = Get-AgentspaceEndpoints $address
            foreach ($name in $endpointNames) { Set-AgentspaceHostSetting 'connectivity' $name 'String' $wanted }
            Write-AgentspaceLog $logPath ('Wrote the listen addresses: ' + (Format-AgentspacePlaces $address))
        } elseif ($keep) {
            Write-AgentspaceLog $logPath ('The server runs, and is left as it is: ' + $tailscale.Text)
        } elseif ($running -and $age.Kind -ceq 'unknown') {
            $left = '; whether the server is older than NVIDIA''s driver is not known'
        } elseif ($running -and $age.Kind -ceq 'older') {
            $why = 'the driver''s device does not work'
            if ($age.Works) {
                $connections = Get-AgentspaceConnections
                if ($connections -eq 0) {
                    Stop-AgentspaceServer 'a newer NVIDIA driver' $connections
                    $running = $false
                } elseif ($null -eq $connections) {
                    $why = 'whether a viewer is connected could not be told'
                } else {
                    $why = 'a viewer is connected'
                }
            }
            if ($running) { $left = '; the server is older than NVIDIA''s driver, and was left so, since ' + $why }
        }
        if (-not $running) {
            Write-AgentspaceLog $logPath 'Starting the server'
            Start-AgentspaceHostServer
            $done = 'the server was started'
        }
        if ($script:restarted -ne '') { $done = $script:restarted }
        $done += $left

        # Until it runs and listens as it should: right after a start it does neither yet.
        $clock = [System.Diagnostics.Stopwatch]::StartNew()
        $limit = [Math]::Max(3, [Math]::Min($serveSeconds, $startEndSeconds - $script:startClock.Elapsed.TotalSeconds))
        while ($true) {
            $faults = @('the DCV server is not running')
            if ((Get-AgentspaceHostService $dcvService).State -ceq 'Running') { $faults = @(Get-AgentspaceListenerFaults $address $keep) }
            if ($faults.Count -eq 0 -or $clock.Elapsed.TotalSeconds -ge $limit) { break }
            Start-Sleep -Milliseconds 500
        }
        if (Test-AgentspaceElsewhere $faults) {
            # Where it listens is its one guard, so it MUST NOT be left running so (D208 S5).
            $stop = Stop-AgentspaceForGood
            $end = '; it stays down until the next -Start or -Install'
            if (-not $stop.Down) { $end = '; it may still listen there' }
            return @{ Code = 1; Text = ('failed; ' + ($faults -join '; ') + '; ' + $stop.Text + $end) }
        }
        if ($faults.Count -gt 0) { return @{ Code = 1; Text = ('failed; ' + ($faults -join '; ') + '; ' + $done) } }
        $waiting = ($tailscale.Kind -ceq 'waiting')
        if ($untold -and -not ($waiting -and $WaitingPasses)) {
            if ($keep) { return @{ Code = 1; Text = ('failed; ' + $tailscale.Text + '; the server runs, and was left as it was') } }
            return @{ Code = 1; Text = ('failed; ' + $tailscale.Text + ' after ' + [int]$script:startClock.Elapsed.TotalSeconds + ' seconds, so DCV runs and listens on loopback alone') }
        }
        return @{ Code = 0; Text = ('done; DCV runs and listens on ' + (Format-AgentspacePlaces $address $waiting) + '; ' + $done) }
    } finally {
        $startLock.Dispose()
    }
}

# -Stop's work.
function Get-AgentspaceStopAnswer {
    $script:cimLimitSeconds = $stopAskSeconds
    if ((Test-AgentspaceLockHeld $lockPath) -or (Test-AgentspaceLeftInstall)) { return @{ Code = 1; Text = 'failed; an install is still running on this host, and it starts DCV itself; nothing was stopped' } }
    if ($null -eq (Get-AgentspaceHostService $dcvService)) { return @{ Code = 0; Text = 'done; no DCV server runs now; DCV is not installed' } }
    $startLock = Open-AgentspaceLock $startLockPath $startLockSeconds
    if ($null -eq $startLock) { return @{ Code = 1; Text = 'failed; a start or another stop is running on this host, so this one did nothing' } }
    try {
        $stop = Stop-AgentspaceForGood
        if (-not $stop.Down) { return @{ Code = 1; Text = ('failed; ' + $stop.Text) } }
        return @{ Code = 0; Text = ('done; no DCV server runs now; ' + $stop.Text) }
    } finally {
        $startLock.Dispose()
    }
}

# Whether Windows' own list of what is installed names the pinned build, by the build's number, whose place in
# the version it shows is not agentspace's to say.
function Test-AgentspaceListed {
    $build = '(^|[^0-9])' + $DcvBuild + '([^0-9]|$)'
    foreach ($entry in @(Get-AgentspaceHostInstalled)) {
        if ($entry.Name -match 'DCV.*Server' -and ($entry.Version -match $build -or $entry.Name -match $build)) { return $true }
    }
    return $false
}

# The version that dcv.exe gives, asked once, in the form of $dcvName, or '' when it gives none.
function Get-AgentspaceDcvVersion([int]$LimitSeconds) {
    try { $answer = Invoke-AgentspaceBounded $dcvExe @('version') $LimitSeconds } catch { return '' }
    if ($answer.ExitCode -ne 0 -or $answer.Output -notmatch 'DCV ([0-9]+\.[0-9]+) \(r([0-9]+)\)') { return '' }
    return ('DCV ' + $Matches[1] + '-' + $Matches[2])
}

# Which DCV is there: absent, pinned, other or unknown. An install that was cut off half way can leave dcv.exe
# and Windows' entry with no service, which is absent. Then Windows' list answers, and dcv.exe is asked only when
# that list does not name the pinned build, and more than once before it is unknown, so that one bad answer never
# causes an install.
function Get-AgentspaceDcvInstalled {
    if ($null -eq (Get-AgentspaceHostService $dcvService) -or -not (Test-Path -LiteralPath $dcvExe -PathType Leaf)) { return 'absent' }
    if (Test-AgentspaceListed) { return 'pinned' }
    for ($try = 1; $try -le 3; $try++) {
        if ($try -gt 1) { Start-Sleep -Milliseconds $askAgainMilliseconds }
        $version = Get-AgentspaceDcvVersion $dcvLimitSeconds
        if ($version -eq '') { continue }
        if ($version -ceq $dcvName) { return 'pinned' }
        Write-AgentspaceLog $logPath ($version + ' is installed, and the pin is ' + $dcvName)
        return 'other'
    }
    return 'unknown'
}

# What -Check's line says of another version than the pinned one, or ''. It is no failure, so nothing here MAY
# throw, and it is asked for in what is left of checkEndSeconds.
function Get-AgentspaceVersionNote {
    try {
        if (Test-AgentspaceListed) { return '' }
        $left = [int][Math]::Floor($checkEndSeconds - $stopLimitSeconds - $script:startClock.Elapsed.TotalSeconds)
        $version = ''
        if ($left -ge 1) { $version = Get-AgentspaceDcvVersion ([Math]::Min($dcvLimitSeconds, $left)) }
        if ($version -ceq $dcvName) { return '' }
        if ($version -ne '') { return ('; ' + $version + ' is installed, not the pinned ' + $dcvName + ', which -Install puts in') }
    } catch {
    }
    return '; which version of DCV is installed could not be told'
}

# Writes that a restart is still needed, for the next -Install and for -Check.
function Write-AgentspaceRestart {
    try {
        [IO.File]::WriteAllText($restartPath, ([string](Get-AgentspaceUnixNow) + "`n"))
    } catch {
        Write-AgentspaceWarning ($restartPath + ' could not be written, so neither -Check nor the next -Install will know that a restart is still needed')
    }
}

# Runs msiexec in dcv-work, again while another install holds Windows Installer, and gives its meaning: Code is
# 0, 3010 or 1. Doing is what it does, for the line. It is waited for with no limit, and started through the
# shell, so that it inherits none of this script's streams: it starts DCV's own services, and a stream they held
# would keep the caller's session open.
function Invoke-AgentspaceMsi([string[]]$Arguments, [string]$Doing) {
    $busyClock = $null
    while ($true) {
        $startInfo = [System.Diagnostics.ProcessStartInfo]::new()
        $startInfo.FileName = $msiexecExe
        foreach ($argument in $Arguments) { $startInfo.ArgumentList.Add($argument) }
        $startInfo.WorkingDirectory = $workDir
        $startInfo.UseShellExecute = $true
        $startInfo.WindowStyle = [System.Diagnostics.ProcessWindowStyle]::Hidden
        Write-AgentspaceLog $logPath ('msiexec started: ' + ($Arguments -join ' '))
        $clock = [System.Diagnostics.Stopwatch]::StartNew()
        $process = [System.Diagnostics.Process]::Start($startInfo)
        $process.WaitForExit()
        $code = $process.ExitCode
        Write-AgentspaceLog $logPath ('msiexec exited ' + $code + ' after ' + [int]$clock.Elapsed.TotalSeconds + ' seconds')
        # 1618: another install has Windows Installer, and this one did nothing.
        if ($code -ne 1618) { break }
        if ($null -eq $busyClock) { $busyClock = [System.Diagnostics.Stopwatch]::StartNew() }
        if ($busyClock.Elapsed.TotalSeconds -ge $busyWaitSeconds) { break }
        Start-Sleep -Milliseconds ([Math]::Max($askAgainMilliseconds, $busyPauseSeconds * 1000))
    }
    if ($code -eq 3010 -or $code -eq 1641) {
        # At once: whatever fails from here on, this restart MUST NOT be forgotten.
        Write-AgentspaceRestart
        return @{ Code = 3010; Text = ('msiexec exited ' + $code + ', which asks for a restart'); Next = 'DCV starts at the next boot' }
    }
    if ($code -eq 1618) { return @{ Code = 1; Text = ('failed; msiexec exited 1618, since another install kept Windows Installer busy for ' + $busyWaitSeconds + ' seconds; nothing was installed') } }
    if ($code -ne 0) { return @{ Code = 1; Text = ('failed; msiexec exited ' + $code + ' ' + $Doing) } }
    return @{ Code = 0; Text = '' }
}

# The SHA-256 of a file, as the pin is written.
function Get-AgentspaceHash([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

# Whether the package that a fetch left is there, whole.
function Test-AgentspaceFetched {
    return ((Test-Path -LiteralPath $fetchedPath -PathType Leaf) -and (Get-AgentspaceHash $fetchedPath) -ceq $packageSha256)
}

# Moves the package that a fetch left to PackagePath, and checks its SHA-256 there. It says why that was not done,
# or ''.
function Move-AgentspaceFetched([string]$PackagePath) {
    if (-not (Test-Path -LiteralPath $fetchedPath -PathType Leaf)) { return 'it is not whole' }
    $why = ''
    for ($try = 1; $try -le $removeTries; $try++) {
        if ($try -gt 1) { Start-Sleep -Milliseconds $askAgainMilliseconds }
        try {
            [IO.File]::Move($fetchedPath, $PackagePath, $true)
            $why = ''
            break
        } catch {
            $why = Format-AgentspaceOneLine $_.Exception.Message
        }
    }
    if ($why -ne '') { return $why }
    if ((Get-AgentspaceHash $PackagePath) -ceq $packageSha256) { return '' }
    [void](Remove-AgentspacePath $PackagePath)
    return 'its SHA-256 is not the pinned one'
}

# Takes what a fetch left, for an install, and says whether it did. A fetch that still runs is waited for first.
# What is not taken is thrown away, unless that fetch still runs. It never throws: whatever goes wrong here, the
# caller downloads for itself.
function Receive-AgentspaceFetched([string]$PackagePath) {
    $fetchLock = $null
    try {
        if (-not (Test-Path -LiteralPath $fetchLockPath) -and -not (Test-Path -LiteralPath $fetchDir)) { return $false }
        $fetchLock = Open-AgentspaceLock $fetchLockPath 0
        if ($null -eq $fetchLock) {
            Write-AgentspaceLog $logPath ('A -Fetch is still running; it is waited for, for at most ' + $fetchWaitSeconds + ' seconds')
            $fetchLock = Open-AgentspaceLock $fetchLockPath $fetchWaitSeconds
        }
        if ($null -eq $fetchLock) {
            Write-AgentspaceLog $logPath ('The -Fetch did not end in ' + $fetchWaitSeconds + ' seconds, so nothing of it is taken')
            return $false
        }
        if (-not (Test-Path -LiteralPath $fetchDir)) { return $false }
        try { $why = Move-AgentspaceFetched $PackagePath } catch { $why = Format-AgentspaceOneLine $_.Exception.Message }
        if ($why -eq '') {
            Write-AgentspaceLog $logPath ('Took what -Fetch left: ' + $packageName + '; its SHA-256 is the pinned one')
        } else {
            Write-AgentspaceLog $logPath ('What -Fetch left is thrown away: ' + $why)
        }
        [void](Remove-AgentspacePath $fetchDir)
        return ($why -eq '')
    } catch {
        Write-AgentspaceLog $logPath ('What -Fetch left could not be asked for: ' + (Format-AgentspaceOneLine $_.Exception.Message))
        return $false
    } finally {
        if ($null -ne $fetchLock) { $fetchLock.Dispose() }
    }
}

# Removes dcv-fetch at an install's end, unless a fetch still runs. It never throws.
function Clear-AgentspaceFetched {
    try {
        if (-not (Test-Path -LiteralPath $fetchDir)) { return }
        $fetchLock = Open-AgentspaceLock $fetchLockPath 0
        if ($null -eq $fetchLock) { return }
        try {
            if (-not (Remove-AgentspacePath $fetchDir)) { Write-AgentspaceWarning ($fetchDir + ' could not be removed: a file in it is in use or cannot be deleted; the next install tries again') }
        } finally {
            $fetchLock.Dispose()
        }
    } catch {
        Write-AgentspaceWarning ($fetchDir + ' could not be removed: ' + (Format-AgentspaceOneLine $_.Exception.Message) + '; the next install tries again')
    }
}

# Downloads the pinned package to PackagePath and checks its SHA-256, before anything opens it. It gives '' when
# done, and else the answer's text, with no file left there.
function Save-AgentspacePackage([string]$PackagePath) {
    $downloaded = $false
    $lastError = ''
    for ($try = 1; $try -le $downloadTries -and -not $downloaded; $try++) {
        if ($try -gt 1) { Start-Sleep -Seconds $downloadPauseSeconds }
        Write-AgentspaceLog $logPath ('Download, try ' + $try + ' of ' + $downloadTries + ': ' + $DcvUrl)
        try {
            Save-AgentspaceHostPackage $DcvUrl $PackagePath
            $downloaded = $true
        } catch {
            $lastError = Format-AgentspaceOneLine $_.Exception.Message
            Write-AgentspaceLog $logPath ('Download failed: ' + $lastError)
            [void](Remove-AgentspacePath $PackagePath)
        }
    }
    if (-not $downloaded) { return ('failed; ' + $dcvName + ' could not be downloaded in ' + $downloadTries + ' tries: ' + $lastError) }
    $actual = Get-AgentspaceHash $PackagePath
    if ($actual -cne $packageSha256) {
        [void](Remove-AgentspacePath $PackagePath)
        return ('failed; DCV''s package has SHA-256 ' + $actual + ', not the pinned ' + $packageSha256 + '; nothing was installed')
    }
    Write-AgentspaceLog $logPath 'Downloaded; its SHA-256 is the pinned one'
    return ''
}

# Step 3's install, inside dcv-work, which the caller made and removes. Code is msiexec's meaning: 0, 3010
# or 1.
function Install-AgentspaceDcvPackage {
    $packagePath = Join-Path $workDir $packageName
    if (-not (Receive-AgentspaceFetched $packagePath)) {
        $fault = Save-AgentspacePackage $packagePath
        if ($fault -ne '') { return @{ Code = 1; Text = $fault } }
    }

    # A DCV with no service that Windows still lists, of any build: msiexec exits 1603 over it, with and without
    # REINSTALL, as was seen live, and installs once it is removed. Only now, so that a failed download leaves the
    # host as it was.
    if ($null -eq (Get-AgentspaceHostService $dcvService)) {
        foreach ($entry in @(Get-AgentspaceHostInstalled)) {
            if ($entry.Name -notmatch 'DCV.*Server' -or $entry.Key -notmatch '^\{[0-9A-Fa-f]{8}(-[0-9A-Fa-f]{4}){3}-[0-9A-Fa-f]{12}\}\z') { continue }
            $removed = Invoke-AgentspaceMsi @('/x', $entry.Key, '/quiet', '/norestart') 'removing the DCV that had no service'
            if ($removed.Code -eq 3010) { $removed.Next = 'after it an -Install puts DCV in' }
            if ($removed.Code -ne 0) { return $removed }
        }
    }

    # DISABLE_FIREWALL=1 MUST NOT be given: against its name it ADDS the inbound rule for port 8443, as AWS's page
    # says and as was seen live.
    $done = Invoke-AgentspaceMsi @('/i', $packagePath, '/quiet', '/norestart', 'DISABLE_SERVER_AUTOSTART=1', ('AUTOMATIC_SESSION_OWNER=' + $dcvOwner)) ('installing ' + $dcvName)
    if ($done.Code -ne 0) { return $done }
    if ($null -eq (Get-AgentspaceHostService $dcvService)) { return @{ Code = 1; Text = 'failed; msiexec exited 0, and the service ' + $dcvService + ' is not there' } }
    return @{ Code = 0; Text = ($dcvName + ' was installed') }
}

function Get-AgentspaceInstallAnswer {
    # 1. What an earlier install left goes first, unless that install still runs.
    $leftWhy = ''
    $leftRuns = Test-AgentspaceLeftInstall
    if ($leftRuns) {
        $leftWhy = 'Windows Installer is still busy with an earlier install'
    } elseif (-not (Remove-AgentspacePath $workDir)) {
        $leftWhy = 'a file in it is in use or cannot be deleted'
    }
    if ($leftWhy -ne '') { Write-AgentspaceWarning ($workDir + ' could not be removed: ' + $leftWhy + '; the next install tries again') }
    if (@(Get-AgentspaceNvidiaDevices).Count -eq 0) { return @{ Code = 0; Text = 'done; this host has no NVIDIA device, so nothing was installed' } }
    if ($leftRuns) { return @{ Code = 1; Text = 'failed; an earlier install''s msiexec is still running; nothing was started' } }

    # 2. A restart asked for in this boot is still to come.
    if (Test-AgentspaceRestartDue) { return @{ Code = 3010; Text = 'restart needed; an earlier install in this boot asked for it, so nothing was started' } }
    Remove-Item -LiteralPath $restartPath -Force -ErrorAction SilentlyContinue

    # 3. The server's own files.
    $installed = @{ Code = 0; Text = ($dcvName + ' was there already') }
    $there = Get-AgentspaceDcvInstalled
    if ($there -ceq 'unknown') { return @{ Code = 1; Text = 'failed; DCV is installed, and dcv.exe gave no version in 3 tries, so nothing was installed over it' } }
    if ($there -cne 'pinned') {
        if ($leftWhy -ne '') { return @{ Code = 1; Text = ('failed; ' + $workDir + ' could not be removed: ' + $leftWhy + '; nothing was installed') } }
        $freeBytes = Get-AgentspaceHostFreeBytes
        if ($freeBytes -lt $dcvNeededGiB * 1GB) {
            # Rounded down, so a disk just short of the need never reads as enough.
            $freeText = ([Math]::Floor($freeBytes / 1GB * 10) / 10).ToString('0.0', [Globalization.CultureInfo]::InvariantCulture)
            return @{ Code = 1; Text = ('failed; C: has ' + $freeText + ' GiB free, and DCV''s install needs ' + $dcvNeededGiB + ' GiB; nothing was downloaded') }
        }
        New-Item -ItemType Directory -Path $workDir -Force | Out-Null
        try {
            $installed = Install-AgentspaceDcvPackage
        } finally {
            if (-not (Remove-AgentspacePath $workDir)) { Write-AgentspaceWarning ($workDir + ' could not be removed: a file in it is in use or cannot be deleted; the next install tries again') }
        }
        if ($installed.Code -eq 1) { return $installed }
    }

    # 4. DCV's own inbound rule. Nothing of the host's is open to the network (D208 S6).
    # What fails from here on ends this only once the lists of addresses are written, below.
    $fault = $null
    $rules = 0
    try { $rules = Remove-AgentspaceHostFirewallRule } catch { $fault = $_ }
    if ($rules -gt 0) { Write-AgentspaceLog $logPath ('Removed the firewall rule NICE DCV Server (In) (' + $rules + ')') }

    # 5. The settings, with the server stopped, and what the next boot starts it by. The order MUST stay so: a
    # server that asks for no password and has no list of addresses listens on every address of the host, so
    # wherever this ends half way, a start of the server by Windows itself finds loopback alone. A list that is
    # safe is left, since a viewer may be connected through it; step 6 puts the Tailscale address in.
    $unsafe = @($endpointNames | Where-Object { $null -eq (Get-AgentspaceListAddress $_) })
    $wrong = @(Get-AgentspaceWrongSettings)
    $service = Get-AgentspaceHostService $dcvService
    if ($unsafe.Count + $wrong.Count -gt 0 -and $null -ne $service -and $service.State -cne 'Stopped') {
        try { Stop-AgentspaceServer 'changed settings' (Get-AgentspaceConnections) } catch { $fault ??= $_ }
    }
    if ($null -ne $service -and $service.StartMode -cne 'Manual') {
        try {
            Set-AgentspaceHostManualStart
            Write-AgentspaceLog $logPath 'Set the service to start Manual'
        } catch {
            $fault ??= $_
        }
    }
    foreach ($name in $unsafe) { Set-AgentspaceHostSetting 'connectivity' $name 'String' (Get-AgentspaceEndpoints '') }
    if ($unsafe.Count -gt 0) { Write-AgentspaceLog $logPath ('Wrote loopback alone as the listen addresses: ' + ($unsafe -join ', ')) }
    # Only now: the lists come before anything that can end this.
    if ($null -ne $fault) { throw $fault }
    foreach ($setting in $dcvSettings) {
        if (-not (Test-AgentspaceSetting $setting[0] $setting[1] $setting[2] $setting[3])) { Set-AgentspaceHostSetting $setting[0] $setting[1] $setting[2] $setting[3] }
    }
    if ($wrong.Count -gt 0) { Write-AgentspaceLog $logPath ('Wrote the settings: ' + ($wrong -join ', ')) }
    if ($null -ne $service -and -not (Test-AgentspaceRecovery)) {
        Set-AgentspaceHostRecovery
        Write-AgentspaceLog $logPath 'Set the service''s recovery'
    }
    if (-not (Test-AgentspaceBootTask)) {
        Set-AgentspaceHostTask
        Write-AgentspaceLog $logPath 'Registered the task that starts DCV at each boot'
    }

    # 6. The server.
    if ($installed.Code -eq 3010) { return @{ Code = 3010; Text = ('restart needed; ' + $installed.Text + '; ' + $installed.Next) } }
    $script:startClock = [System.Diagnostics.Stopwatch]::StartNew()
    $started = Start-AgentspaceDcv $true
    return @{ Code = $started.Code; Text = ($started.Text + '; ' + $installed.Text) }
}

# Why there is nothing to fetch, in words, or '' when there is. An install that runs is looked for before the
# restart, so that one which ends between the two is seen by what it asked for.
function Get-AgentspaceNoFetchReason {
    if (@(Get-AgentspaceNvidiaDevices).Count -eq 0) { return 'this host has no NVIDIA device, so nothing was fetched' }
    if ((Test-AgentspaceLockHeld $lockPath) -or (Test-AgentspaceLeftInstall)) { return 'an install is running on this host, so nothing was fetched' }
    if (Test-AgentspaceRestartDue) { return 'a restart is still needed, which an install in this boot asked for, so nothing was fetched' }
    $there = Get-AgentspaceDcvInstalled
    if ($there -ceq 'pinned') { return ($dcvName + ' is installed, so nothing was fetched') }
    if ($there -ceq 'unknown') { return 'DCV is installed, and dcv.exe gave no version in 3 tries, so nothing was fetched' }
    if (Test-AgentspaceFetched) { return ($dcvName + ' was fetched already') }
    return ''
}

# -Fetch's work, with its lock held.
function Get-AgentspaceFetchAnswer {
    $gone = $true
    if ((Test-Path -LiteralPath $fetchDir) -and -not (Test-AgentspaceFetched)) {
        Write-AgentspaceLog $logPath 'Removing what an earlier -Fetch left, which is not whole'
        $gone = Remove-AgentspacePath $fetchDir
    }
    $reason = Get-AgentspaceNoFetchReason
    if ($reason -ne '') { return @{ Code = 0; Text = ('done; ' + $reason) } }
    if (-not $gone) { return @{ Code = 1; Text = ('failed; ' + $fetchDir + ' could not be removed: a file in it is in use or cannot be deleted; nothing was downloaded') } }

    $whole = $false
    try {
        New-Item -ItemType Directory -Path $fetchDir -Force | Out-Null
        $partPath = $fetchedPath + '.part'
        $fault = Save-AgentspacePackage $partPath
        if ($fault -ne '') { return @{ Code = 1; Text = $fault } }
        # Last: an install takes nothing of another name.
        [IO.File]::Move($partPath, $fetchedPath, $true)
        $whole = $true
    } finally {
        if (-not $whole -and -not (Remove-AgentspacePath $fetchDir)) { Write-AgentspaceWarning ($fetchDir + ' could not be removed: a file in it is in use or cannot be deleted; the next install tries again') }
    }
    return @{ Code = 0; Text = ('done; ' + $dcvName + ' was fetched, for -Install to take') }
}

$script:restarted = ''
$script:checkPlaces = ''
$script:bootSeconds = $null
$script:startClock = [System.Diagnostics.Stopwatch]::StartNew()

if ($action -ceq 'check') {
    $code = 10
    try {
        Set-AgentspaceErrorMode
        if (@(Get-AgentspaceNvidiaDevices).Count -eq 0) {
            $line = 'passed; this host has no NVIDIA device'
            $code = 0
        } elseif (Test-AgentspaceRestartDue) {
            $line = 'failed; a restart is still needed, which an install in this boot asked for'
        } elseif ((Test-AgentspaceLockHeld $lockPath) -or (Test-AgentspaceLeftInstall)) {
            $line = 'failed; an install is still running on this host'
        } else {
            $faults = @(Get-AgentspaceDcvFaults)
            if ($faults.Count -eq 0) {
                $line = 'passed; DCV runs with ' + $dcvOwner + '''s session, licensed by EC2, and listens on ' + $script:checkPlaces
                $code = 0
                # MUST stay a pass: a full run checks each part before it installs any, and a check that began to
                # fail once the driver was in would fail that run.
                $age = Get-AgentspaceServerAge
                if ($age.Kind -ceq 'older') { $line += '; the server is older than NVIDIA''s driver, so its own display can be at 25 Hz until DCV''s service or the host is restarted' }
                if ($age.Kind -ceq 'unknown') { $line += '; whether the server is older than NVIDIA''s driver is not known' }
                $line += Get-AgentspaceVersionNote
            } else {
                $line = 'failed; ' + ($faults -join '; ')
            }
        }
    } catch {
        $code = 10
        $line = 'failed; ' + (Format-AgentspaceOneLine $_.Exception.Message)
    }
    [Console]::Out.WriteLine('DCV check: ' + $line)
    exit $code
}

try {
    if (-not (Test-Path -LiteralPath $stateDir -PathType Container)) { New-Item -ItemType Directory -Path $stateDir -Force | Out-Null }
    Set-AgentspaceErrorMode
    if ($action -ceq 'install') {
        # Never closed here: the end of this process, however it comes, is what releases it.
        $installLock = Open-AgentspaceLock $lockPath 3
        if ($null -eq $installLock) {
            $result = @{ Code = 1; Text = 'failed; another install is running on this host, so this one did nothing' }
        } else {
            Write-AgentspaceLog $logPath 'Install started'
            try {
                $result = Get-AgentspaceInstallAnswer
            } finally {
                Clear-AgentspaceFetched
            }
        }
    } elseif ($action -ceq 'fetch') {
        # As the install's: never closed here.
        $fetchLock = Open-AgentspaceLock $fetchLockPath 3
        if ($null -eq $fetchLock) {
            $result = @{ Code = 1; Text = 'failed; another fetch is running on this host, so this one did nothing' }
        } else {
            Write-AgentspaceLog $logPath 'Fetch started'
            $result = Get-AgentspaceFetchAnswer
        }
    } elseif ($action -ceq 'stop') {
        $result = Get-AgentspaceStopAnswer
    } elseif (@(Get-AgentspaceNvidiaDevices 3).Count -eq 0) {
        $result = @{ Code = 0; Text = 'done; this host has no NVIDIA device, so nothing was started' }
    } elseif (Test-AgentspaceRestartDue) {
        $result = @{ Code = 1; Text = 'failed; a restart is still needed, which an install in this boot asked for, so nothing was started' }
    } elseif ((Test-AgentspaceLockHeld $lockPath) -or (Test-AgentspaceLeftInstall)) {
        $result = @{ Code = 1; Text = 'failed; an install is still running on this host, and it starts DCV itself; nothing was started' }
    } else {
        $result = Start-AgentspaceDcv
    }
} catch {
    $result = @{ Code = 1; Text = ('failed; ' + (Format-AgentspaceOneLine $_.Exception.Message)) }
}
$answerName = 'DCV ' + $action + ': '
Write-AgentspaceLog $logPath ($answerName + $result.Text)
[Console]::Out.WriteLine($answerName + $result.Text)
exit $result.Code
