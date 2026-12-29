#Requires -Version 7
# agentspace-tailscale.ps1: the private route to a Windows GPU host's desktop, by Tailscale (D208; D206 N2;
# docs/operator.md, Windows hosts, "The desktop's private route"), installed in C:\ProgramData\agentspace. RFC 2119
# keywords; the capitals are load-bearing. It runs under PowerShell 7, as SYSTEM or as agent with its administrator's
# rights.
#
#   agentspace-tailscale.ps1 -Check              Exits 0 when Tailscale is set up and 10 when it is not
#   agentspace-tailscale.ps1 -Install            Exits 0 when done, 3010 when a restart is needed, 1 when it failed
#   agentspace-tailscale.ps1 -Fetch              Exits 0 when the pinned installer is fetched for a later -Install, or there
#                                                is nothing to fetch, 1 when it failed; it installs nothing
#   agentspace-tailscale.ps1 -Address            Exits 0 and prints the host's Tailscale IPv4 address alone, 10 when the
#                                                host is not joined or is stopped, 11 when Tailscale is not installed
#   agentspace-tailscale.ps1 -Join -Name <name>  Exits 0 when the host is joined, 12 with the link to approve as its last
#                                                line, 1 when it failed
#   agentspace-tailscale.ps1 -Join -Name <name> -KeyStdin
#                                                Joins by the key on stdin, with nobody clicking (D208 S11): exits 0 when
#                                                the host is joined and 1 when it failed, never 12
#
# The last line of stdout says the result in words, but for -Address, whose stdout is the address or nothing, and for the
# link; -Address says 10 and 11 in words on stderr. Bad usage is exit 2, with one line on stderr. Each form is safe to run
# twice.
#
# - What Tailscale's own program prints can hold the link, an address, a node's ID or a name. So its output, and the text
#   of any error, MUST NOT be printed, logged or put in an error: a failure is told in this script's own words, with an
#   exit code or an error's number. The link is printed by -Join alone, once, and MUST NOT be written to a file.
# - The key of -KeyStdin is one line of stdin. It is read only once a join is due, before DCV is stopped, and for a bounded
#   time, and its form is checked. It MUST NOT be printed, logged, put in an error or given as an argument: Tailscale gets it
#   as a file, made with its access rules in its create call, for SYSTEM, Administrators and agent alone, and deleted whatever
#   came of the join. Every -Join first deletes one that a power cut or a cut-off join left, and so does every -Install once
#   it holds its lock. What is said of the key is fixed words alone.
# - With -KeyStdin a Tailscale that is still starting is waited for first, so that a host that joined long since is not
#   joined again. A key that is not taken is 1, and no link is printed.
# - A host joins as tag:agentspace-gpu and as nothing else, since the tailnet's policy gives that tag no way to another
#   device (D208 S3). One that is joined without the tag, or with another beside it, is no pass: -Address and -Join say
#   so, and -Join logs it out before it joins again, and also when it joined that way again. `up --reset` puts every
#   setting that is not named back to Tailscale's default: no exit node, no advertised routes, no Tailscale ssh.
# - The link is given out only when Tailscale holds the settings the join asked for: one left by another login would join
#   the host without the tag.
# - Not being joined is no fault of the installation (D208 S4), so -Check answers 0 and says what to do.
# - The installer is pinned by version and SHA-256, and the hash is checked before msiexec sees the file. msiexec is
#   waited for with no limit, and MUST NOT be stopped: that would not stop the Installer service's own work. An msiexec
#   that exits 1618 has installed nothing, since another install has Windows Installer: it is started again every 3 seconds
#   until 300 seconds have gone by since the first 1618. No other code is tried again.
# - One install at a time: -Install holds tailscale-install.lock, beside this script, open and shared with nobody to its end,
#   and a second one meanwhile is 1, with nothing done.
# - -Fetch runs beside every other form and changes the answer of none. It installs nothing, starts nothing that it fetched,
#   stops nothing and changes no setting: it writes tailscale-fetch and tailscale-fetch.lock beside this script, and holds
#   that lock open, shared with nobody, to the end of its process, so a second one meanwhile is 1, with nothing done. It
#   first removes what an earlier fetch left, unless that is the installer with the pinned SHA-256. It has nothing to fetch,
#   exit 0, on a host with no NVIDIA device; while an install runs; while a restart that an install asked for is still to
#   come; when the pinned version is installed; and when the installer is there. Else it downloads the installer under
#   another name, checks its SHA-256, and only then gives it its own name. When it fails it removes tailscale-fetch again.
# - Where -Install has to install, it first waits for a -Fetch that still runs, for at most 300 seconds, and then moves the
#   installer that -Fetch left to where it downloads to, before DCV is stopped. Its SHA-256 is checked there as a
#   downloaded one's is. One that is not whole, or cannot be moved, is thrown away, and -Install downloads for itself: a
#   fetch that failed MUST NOT fail an install. At its end, whatever its answer, -Install removes tailscale-fetch, unless
#   a -Fetch still runs, with a warning on stderr when it cannot.
# - Tailscale's own updates MUST be off: an update restarts its service, and one that restarts under a running DCV can hang
#   DCV. So the policies InstallUpdates and CheckUpdates are never, and AutoUpdate.Apply is false in Tailscale's own
#   settings; the version is this script's pin alone. -Install sets both, and so does -Join after every join, since `up
#   --reset` may unset the last, and on a host that is joined already; it is 1 when they do not hold.
# - No firewall rule is touched. Tailscale makes its own at each start, and on a joined host the tailnet's policy is what
#   holds the ports (D208 S6).
# - Amazon's DCV server can hang, and take memory without end, when Tailscale comes up while it runs. So before this
#   script runs msiexec, a first install included, starts Tailscale's service, joins or logs out Tailscale, or has -Install
#   put unattended mode back, which may bring an idle Tailscale up, DCV MUST be stopped, with agentspace-dcv.ps1 -Stop, and
#   MUST be started again after, with -Start, also when the work between them failed. When -Stop does not answer 0,
#   Tailscale MUST NOT be touched: the form is 1, and -Start is run. One case differs: while -Join waits for an approval,
#   exit 12, DCV stays stopped, since the host joins by itself at the approval. The words before the link say so, and the
#   next -Join starts DCV.
# - A host that is joined already has nothing stopped, since its Tailscale is up: -Join runs -Start alone, which has DCV
#   listen on the address.
# - What -Start answers is said in words and changes no exit code. The words say what was asked of agentspace-dcv.ps1 and
#   what it answered, and MUST NOT say that the desktop works. Without that script both forms go on without it.
#
# AGENTSPACE_TAILSCALE_STANDIN is the one test-only variable, for box/windows/tests alone (D63): it names a file that is
# dot-sourced in place of every function that touches the machine or runs Tailscale, and none of the real ones is then
# defined.

param(
    [switch]$Check,
    [switch]$Install,
    [switch]$Fetch,
    [switch]$Address,
    [switch]$Join,
    [string]$Name = '',
    [switch]$KeyStdin
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$scriptName = 'agentspace-tailscale'
$standIn = [Environment]::GetEnvironmentVariable('AGENTSPACE_TAILSCALE_STANDIN')
$underSeam = -not [string]::IsNullOrEmpty($standIn)

function Test-TailscaleAccount([string]$AccountName, [string]$AccountSid) {
    if ($AccountSid -ceq 'S-1-5-18') { return $true }
    return [string]::Equals($AccountName, ([Environment]::MachineName + '\agent'), [StringComparison]::OrdinalIgnoreCase)
}

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $underSeam -and -not (Test-TailscaleAccount $identity.Name $identity.User.Value)) {
    [Console]::Error.WriteLine($scriptName + ': without its test seam it runs only as SYSTEM or agent; nothing was done')
    exit 1
}
$forms = [int][bool]$Check + [int][bool]$Install + [int][bool]$Fetch + [int][bool]$Address + [int][bool]$Join
if ($forms -ne 1 -or $args.Count -gt 0 -or $PSBoundParameters.ContainsKey('Name') -ne [bool]$Join -or ($KeyStdin -and -not $Join)) {
    [Console]::Error.WriteLine('Usage: agentspace-tailscale.ps1 -Check | -Install | -Fetch | -Address | -Join -Name <name> [-KeyStdin]')
    exit 2
}

# Tailscale, pinned, never the newest: its version and its installer's SHA-256. A move MUST change these two and
# operator.md's table together.
$tailscaleVersion = '1.106.6'
$installerSha256 = '9b7bef47bc3b6eb717118fc591413321eb0737c59b801c5347ec71dd25cab38b'
$installerFile = 'tailscale-setup-' + $tailscaleVersion + '-amd64.msi'
$installerUrl = 'https://pkgs.tailscale.com/stable/' + $installerFile
# Quiet and with no restart; the program is not opened, never looks for or installs an update, and runs with nobody
# signed in.
$installerArguments = @('/qn', '/norestart', 'TS_NOLAUNCH=1', 'TS_CHECKUPDATES=never', 'TS_INSTALLUPDATES=never', 'TS_UNATTENDEDMODE=always')
# Tailscale's policies in the registry, which its installer writes from the last three of those, and what each MUST be.
# UnattendedMode keeps it running with nobody signed in, whatever a person or a program sets.
$policies = [ordered]@{ UnattendedMode = 'always'; InstallUpdates = 'never'; CheckUpdates = 'never' }
$hostTag = 'tag:agentspace-gpu'
# The limits, in seconds: one answer of Tailscale's program, `up`'s own wait for the approval, the whole of an `up`,
# DCV's stop, which may take 60, and its start, which may take 180.
$clientLimitSeconds = 30
$approvalSeconds = 12
$upLimitSeconds = 60
$viewerStopLimitSeconds = 120
$viewerStartLimitSeconds = 300
# How often the state is read after an `up`, and Tailscale's settings after its service's start, 2 seconds apart, until
# they say something.
$stateLooks = 6
# With -KeyStdin: the state's reads, 2 seconds apart, while Tailscale is still starting, before a key is read, and how long
# the key is waited for, in seconds.
$startingLooks = 15
$keyLimitSeconds = 30
# How long msiexec is tried again while another install has Windows Installer, and how far apart; how long an install waits
# for a fetch that still runs; and how long a lock is tried for, since a scanner can hold it for a moment. In seconds.
$busyWaitSeconds = 300
$busyPauseSeconds = 3
$fetchWaitSeconds = 300
$lockSeconds = 3
# How often a file that is still held is tried, busyPauseSeconds apart.
$removeTries = 10

# --- Everything that touches the machine or runs Tailscale ----------------------------------------------------------

if ($underSeam) {
    # Short, and the stand-in MAY set others. It MUST name $fetchFolder, in the test's own folder.
    $busyWaitSeconds = 2
    $fetchWaitSeconds = 10
    $fetchFolder = ''
    . $standIn
    if ([string]::IsNullOrEmpty($fetchFolder)) { [Console]::Error.WriteLine($scriptName + ': its stand-in names no $fetchFolder; nothing was done'); exit 1 }
} else {
    $clientPath = 'C:\Program Files\Tailscale\tailscale.exe'
    $msiexecPath = 'C:\Windows\System32\msiexec.exe'
    $pwshPath = 'C:\Program Files\PowerShell\7\pwsh.exe'
    $viewerPath = 'C:\ProgramData\agentspace\agentspace-dcv.ps1'
    $shortcutPath = 'C:\ProgramData\Microsoft\Windows\Start Menu\Programs\StartUp\Tailscale.lnk'
    $policyKey = 'HKLM:\SOFTWARE\Policies\Tailscale'
    $bootKey = 'SOFTWARE\agentspace-tailscale-this-boot'
    $downloadFolder = [IO.Path]::GetTempPath()
    $fetchFolder = 'C:\ProgramData\agentspace\tailscale-fetch'
    $keyPath = 'C:\ProgramData\agentspace\tailscale-join-key'

    # Runs a program that is safe to stop, for at most LimitSeconds, and stops it and its children past that. ExitCode is
    # $null when it did not end in time. Its error output is read, so that a full pipe never holds it, and dropped.
    function Invoke-TailscaleProgram([string]$Program, [string[]]$Arguments, [int]$LimitSeconds) {
        $startInfo = [Diagnostics.ProcessStartInfo]::new()
        $startInfo.FileName = $Program
        foreach ($argument in $Arguments) { $startInfo.ArgumentList.Add($argument) }
        $startInfo.UseShellExecute = $false
        $startInfo.CreateNoWindow = $true
        $startInfo.RedirectStandardInput = $true
        $startInfo.RedirectStandardOutput = $true
        $startInfo.RedirectStandardError = $true
        $startInfo.StandardOutputEncoding = [Text.UTF8Encoding]::new($false)
        $process = [Diagnostics.Process]::Start($startInfo)
        try {
            $process.StandardInput.Close()
            $out = $process.StandardOutput.ReadToEndAsync()
            $err = $process.StandardError.ReadToEndAsync()
            if (-not $process.WaitForExit($LimitSeconds * 1000)) {
                try { $process.Kill($true) } catch { }
                return @{ ExitCode = $null; Output = '' }
            }
            # A child it left behind can still hold a pipe, so the output is waited for a moment and not longer.
            $text = ''
            if ($out.Wait(5000)) { $text = $out.Result }
            [void]$err.Wait(1000)
            return @{ ExitCode = $process.ExitCode; Output = $text }
        } finally {
            $process.Dispose()
        }
    }

    function Test-TailscaleProgram { return [IO.File]::Exists($clientPath) }
    function Invoke-TailscaleClient([string[]]$Arguments, [int]$LimitSeconds) { return Invoke-TailscaleProgram $clientPath $Arguments $LimitSeconds }

    # Whether the host has an NVIDIA device. A device list that cannot be read MUST NOT be taken for a host without one,
    # so it throws; the whole list is read, since Get-PnpDevice gives an error too when the one it is asked for is not there.
    function Test-TailscaleGpu {
        return @(Get-PnpDevice -PresentOnly -ErrorAction Stop | Where-Object { $_.InstanceId -like 'PCI\VEN_10DE*' }).Count -gt 0
    }

    # The service's status and start type, each missing when there is no such service.
    function Get-TailscaleService {
        # One that Windows gives no answer for reads as missing too: an install then runs the same installer once more, and a
        # check or a join says that the service is missing or does not run.
        $service = Get-Service -Name 'Tailscale' -ErrorAction SilentlyContinue
        if ($null -eq $service) { return @{ Status = 'missing'; StartType = 'missing' } }
        return @{ Status = [string]$service.Status; StartType = [string]$service.StartType }
    }
    function Start-TailscaleService {
        Set-Service -Name 'Tailscale' -StartupType Automatic
        Start-Service -Name 'Tailscale'
        (Get-Service -Name 'Tailscale').WaitForStatus('Running', [TimeSpan]::FromSeconds(60))
    }

    # One of Tailscale's policies in the registry, '' when it is not there.
    function Get-TailscalePolicy([string]$Policy) {
        if (-not (Test-Path -LiteralPath $policyKey)) { return '' }
        return [string](Get-Item -LiteralPath $policyKey).GetValue($Policy, '')
    }
    function Set-TailscalePolicy([string]$Policy, [string]$Value) {
        if (-not (Test-Path -LiteralPath $policyKey)) { New-Item -Path $policyKey -Force | Out-Null }
        New-ItemProperty -LiteralPath $policyKey -Name $Policy -Value $Value -PropertyType String -Force | Out-Null
    }

    function Test-TailscaleShortcut { return [IO.File]::Exists($shortcutPath) }
    function Remove-TailscaleShortcut { [IO.File]::Delete($shortcutPath) }

    # The limits of install.ps1's CloudWatch step: the connect, and any stall. A slow but steady download finishes.
    function Save-TailscaleInstaller([string]$Url, [string]$Path) {
        Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $Path -TimeoutSec 600 -OperationTimeoutSeconds 60
    }
    # Started through the shell, so that nothing it leaves running holds the caller's session open.
    function Start-TailscaleInstaller([string]$Path, [string[]]$Arguments) {
        $startInfo = [Diagnostics.ProcessStartInfo]::new()
        $startInfo.FileName = $msiexecPath
        foreach ($argument in @('/i', $Path) + $Arguments) { $startInfo.ArgumentList.Add($argument) }
        $startInfo.UseShellExecute = $true
        $startInfo.WindowStyle = [Diagnostics.ProcessWindowStyle]::Hidden
        $process = [Diagnostics.Process]::Start($startInfo)
        try {
            $process.WaitForExit()
            return $process.ExitCode
        } finally {
            $process.Dispose()
        }
    }

    # Whether an install in this boot asked for a restart, in a registry key that Windows drops when it stops.
    function Test-TailscaleRestartNote {
        $key = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey($bootKey)
        if ($null -eq $key) { return $false }
        $key.Dispose()
        return $true
    }
    function Write-TailscaleRestartNote {
        [Microsoft.Win32.Registry]::LocalMachine.CreateSubKey($bootKey, $true, [Microsoft.Win32.RegistryOptions]::Volatile).Dispose()
    }

    # Asks DCV's script for one of its forms, -Stop or -Start: missing when the script is not there, late when it gave no
    # answer in time, and else its exit code. What it printed is dropped.
    function Invoke-TailscaleViewer([string]$Form, [int]$LimitSeconds) {
        if (-not [IO.File]::Exists($viewerPath)) { return 'missing' }
        $done = Invoke-TailscaleProgram $pwshPath @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $viewerPath, $Form) $LimitSeconds
        if ($null -eq $done.ExitCode) { return 'late' }
        return [string]$done.ExitCode
    }

    # The first line of stdin with its end, for at most LimitSeconds. The end of stdin after some text counts as a line's end,
    # and a line that is longer than any key, or did not end in time, is given as it is, without one. '' is nothing at all. A
    # read that stays behind ends with this script.
    function Read-TailscaleStdin([int]$LimitSeconds) {
        $stream = [Console]::OpenStandardInput()
        $one = [byte[]]::new(1)
        $text = [Text.StringBuilder]::new()
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while ($text.Length -lt 1024) {
            $left = $LimitSeconds * 1000 - $clock.ElapsedMilliseconds
            if ($left -le 0) { break }
            $read = $stream.ReadAsync($one, 0, 1)
            if (-not $read.Wait([int]$left)) { break }
            if ($read.Result -lt 1) { if ($text.Length -gt 0) { [void]$text.Append("`n") }; break }
            [void]$text.Append([char]$one[0])
            if ($one[0] -eq 10) { break }
        }
        return $text.ToString()
    }

    # Makes the key's file, with its access rules in the one call that makes it, and never over one that is there.
    function Write-TailscaleKeyFile([string]$Key) {
        $rules = [Security.AccessControl.FileSecurity]::new()
        $rules.SetAccessRuleProtection($true, $false)
        $agent = [Security.Principal.NTAccount]::new([Environment]::MachineName + '\agent').Translate([Security.Principal.SecurityIdentifier])
        foreach ($sid in [Security.Principal.SecurityIdentifier]::new('S-1-5-18'), [Security.Principal.SecurityIdentifier]::new('S-1-5-32-544'), $agent) {
            $rules.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($sid, 'FullControl', 'Allow'))
        }
        $bytes = [Text.Encoding]::ASCII.GetBytes($Key)
        $file = [IO.FileSystemAclExtensions]::Create([IO.FileInfo]::new($keyPath), [IO.FileMode]::CreateNew, [Security.AccessControl.FileSystemRights]::Write, [IO.FileShare]::None, 4096, [IO.FileOptions]::None, $rules)
        try { $file.Write($bytes, 0, $bytes.Length) } finally { $file.Dispose() }
    }
    # Whether the key's file is gone, once it was deleted where there was one.
    function Remove-TailscaleKeyFile {
        try { [IO.File]::Delete($keyPath) } catch { return $false }
        return -not [IO.File]::Exists($keyPath)
    }

    function Get-TailscaleMachineName { return [Environment]::MachineName }
    function Start-TailscaleWait([int]$Seconds) { Start-Sleep -Seconds $Seconds }
}

$fetchLockPath = $fetchFolder + '.lock'
$installLockPath = Join-Path ([IO.Path]::GetDirectoryName($fetchFolder)) 'tailscale-install.lock'
$fetchedPath = Join-Path $fetchFolder $installerFile
$installerPath = Join-Path $downloadFolder $installerFile

# --- The words, and what Tailscale says ------------------------------------------------------------------------------

function Write-TailscaleLine([string]$Text) { [Console]::Out.WriteLine($Text) }

# An error is told by its number alone: its own text could hold what MUST NOT be printed.
function Format-TailscaleError($Record) { return ('error 0x{0:X8}' -f $Record.Exception.GetBaseException().HResult) }

# The installed version, or nothing when Tailscale's program gave none that can be read.
function Get-TailscaleVersion {
    $answer = Invoke-TailscaleClient @('version') $clientLimitSeconds
    $match = [regex]::Match([string]$answer.Output, '\A(\d+\.\d+\.\d+)\s')
    if ($answer.ExitCode -ne 0 -or -not $match.Success) { return '' }
    return $match.Groups[1].Value
}

# Where the host stands in the tailnet. State is Tailscale's own word (Running, Stopped, Starting, NoState, NeedsLogin,
# NeedsMachineAuth), or unreadable. Address is its IPv4 address and Link the one to approve, each '' for one that is not
# there or has a form that is not known. Tagged is set when the host's tag is its only one.
function Read-TailscaleState {
    $read = @{ State = 'unreadable'; Tagged = $false; Address = ''; Link = '' }
    $answer = Invoke-TailscaleClient @('status', '--json') $clientLimitSeconds
    if ($null -eq $answer.ExitCode) { return $read }
    try { $said = $answer.Output | ConvertFrom-Json -AsHashtable } catch { return $read }
    if ($said -isnot [Collections.IDictionary] -or [string]::IsNullOrEmpty([string]$said['BackendState'])) { return $read }
    $read.State = [string]$said['BackendState']
    if ([string]$said['AuthURL'] -cmatch '\Ahttps://login\.tailscale\.com/[A-Za-z0-9/_-]+\z') { $read.Link = [string]$said['AuthURL'] }
    $self = $said['Self']
    if ($self -isnot [Collections.IDictionary]) { return $read }
    $read.Tagged = (@($self['Tags']) -join ',') -ceq $hostTag
    foreach ($text in @($self['TailscaleIPs'])) {
        $parsed = $null
        if (-not [Net.IPAddress]::TryParse([string]$text, [ref]$parsed) -or $parsed.AddressFamily -ne 'InterNetwork') { continue }
        # Tailscale gives a host an address in 100.64.0.0/10 alone.
        $bytes = $parsed.GetAddressBytes()
        if ($bytes[0] -eq 100 -and $bytes[1] -ge 64 -and $bytes[1] -le 127) { $read.Address = $parsed.ToString(); break }
    }
    return $read
}

# Why the host is not joined as it MUST be, in words, or '' when it is.
function Get-TailscaleJoinFault($Seen) {
    if ($Seen.State -ceq 'Running' -and $Seen.Tagged) { return '' }
    switch -CaseSensitive ($Seen.State) {
        'Running' { return "this host is joined and not as $hostTag alone, which is no pass" }
        'Stopped' { return 'Tailscale is stopped on this host' }
        'Starting' { return 'Tailscale is still starting' }
        'NoState' { return 'Tailscale is still starting' }
        'NeedsLogin' { return 'this host is not joined' }
        'NeedsMachineAuth' { return 'this host waits for a device approval in Tailscale''s admin console' }
        default { return 'Tailscale gave no answer that could be read' }
    }
}

# Tailscale's own settings, or $null when it gave none that can be read.
function Read-TailscalePrefs {
    $answer = Invoke-TailscaleClient @('debug', 'prefs') $clientLimitSeconds
    if ($answer.ExitCode -ne 0) { return $null }
    try { $held = $answer.Output | ConvertFrom-Json -AsHashtable } catch { return $null }
    if ($held -isnot [Collections.IDictionary]) { return $null }
    return $held
}

# --- Tailscale's own updates, kept off -------------------------------------------------------------------------------

# Why Tailscale could still update itself, by its own settings, in words, or '' when it cannot. Anything but false is a
# fault, but that a value that is not set is none when UnsetPasses says so: the policy turns a true to false and leaves an
# unset one, and it is the join that can bring the tailnet's own.
function Get-TailscaleApplyFault([bool]$UnsetPasses = $false) {
    $held = Read-TailscalePrefs
    if ($null -eq $held) { return 'whether it installs its own updates could not be read' }
    $update = $held['AutoUpdate']
    if ($UnsetPasses -and $update -is [Collections.IDictionary] -and $null -eq $update['Apply']) { return '' }
    if ($update -is [Collections.IDictionary] -and $update['Apply'] -is [bool] -and -not $update['Apply']) { return '' }
    return 'installing its own updates is not off in its settings'
}

# Each policy that is not as it MUST be, in words.
function Get-TailscalePolicyFaults {
    $faults = [Collections.Generic.List[string]]::new()
    foreach ($policy in $policies.Keys) {
        if ((Get-TailscalePolicy $policy) -ceq $policies[$policy]) { continue }
        $faults.Add($(if ($policy -ceq 'UnattendedMode') { 'unattended mode is off' } else { "its policy $policy is not $($policies[$policy])" }))
    }
    return , $faults
}
function Set-TailscalePolicies {
    foreach ($policy in $policies.Keys) {
        if ((Get-TailscalePolicy $policy) -cne $policies[$policy]) { [void](Set-TailscalePolicy $policy $policies[$policy]) }
    }
}

# Turns the updates off in Tailscale's settings when they are not. A service that has just started can take some seconds to
# answer, so the settings are waited for. What came of it is read again by the caller.
function Set-TailscaleApplyOff {
    for ($look = 1; $look -lt $stateLooks -and (Get-TailscaleApplyFault) -cmatch 'could not be read'; $look++) { Start-TailscaleWait 2 }
    if ((Get-TailscaleApplyFault) -cne '') { [void](Invoke-TailscaleClient @('set', '--auto-update=false') $clientLimitSeconds) }
}

# --- DCV, stopped before Tailscale is touched and started after --------------------------------------------------------

# What DCV's script answered to one of its forms, in words, or '' when it is not on this host.
function Get-TailscaleViewerAnswer([string]$Form, [int]$LimitSeconds) {
    try { $said = Invoke-TailscaleViewer $Form $LimitSeconds } catch { return 'failed with ' + (Format-TailscaleError $_) }
    switch -CaseSensitive ($said) {
        '0' { return 'answered 0' }
        'missing' { return '' }
        'late' { return "gave no answer in $LimitSeconds seconds" }
        default { return "exited $said" }
    }
}

# Asks for DCV's start, and says what came of it.
function Get-TailscaleViewerWords {
    $answer = Get-TailscaleViewerAnswer '-Start' $viewerStartLimitSeconds
    if ($answer -ceq '') { return 'DCV was not started: agentspace-dcv.ps1 is not on this host.' }
    if ($answer -ceq 'answered 0') { return 'DCV''s start, agentspace-dcv.ps1 -Start, answered 0.' }
    return "DCV's start, agentspace-dcv.ps1 -Start, $answer, so DCV may not run."
}

# Does Work, which touches Tailscale, in the order the header gives, and returns Work's result with what DCV's script
# answered. Refusal begins the words of a failure. Started is set when DCV's start was asked for here.
function Invoke-TailscaleWork([string]$Refusal, [scriptblock]$Work) {
    $stop = Get-TailscaleViewerAnswer '-Stop' $viewerStopLimitSeconds
    if ($stop -cne '' -and $stop -cne 'answered 0') {
        $result = @{ Code = 1; Text = "${Refusal}: DCV's stop, agentspace-dcv.ps1 -Stop, $stop, so Tailscale was not touched." }
    } else {
        try { $result = & $Work } catch { $result = @{ Code = 1; Text = "${Refusal}: this failed with " + (Format-TailscaleError $_) + '.' } }
    }
    if ($stop -ceq '') { return $result }
    if ($result.Code -eq 12) {
        $result.Text = 'DCV''s stop, agentspace-dcv.ps1 -Stop, answered 0: the desktop''s server is stopped until agentspace-tailscale.ps1 -Join is run again after the approval. ' + $result.Text
        return $result
    }
    $result.Text += ' ' + (Get-TailscaleViewerWords)
    $result.Started = $true
    return $result
}

# --- The installation ------------------------------------------------------------------------------------------------

# Everything that is not as it MUST be, in words. It changes nothing.
function Get-TailscaleFaults {
    $faults = [Collections.Generic.List[string]]::new()
    if (-not (Test-TailscaleProgram)) { $faults.Add('it is not installed'); return , $faults }
    $version = Get-TailscaleVersion
    if ($version -ceq '') { $faults.Add('its version could not be read') } elseif ($version -cne $tailscaleVersion) { $faults.Add("version $version is installed and not $tailscaleVersion") }
    $service = Get-TailscaleService
    if ($service.Status -cne 'Running') { $faults.Add("its service is $($service.Status) and not Running") }
    if ($service.StartType -cne 'Automatic') { $faults.Add("its service's start type is $($service.StartType) and not Automatic") }
    foreach ($fault in (Get-TailscalePolicyFaults)) { $faults.Add($fault) }
    if (Test-TailscaleShortcut) { $faults.Add('its shortcut in the Startup folder opens it at each sign-in') }
    # A service that does not run answers nothing, and is named above. Only a host that has joined is Running or Stopped.
    if ($service.Status -ceq 'Running') {
        $fault = Get-TailscaleApplyFault ((Read-TailscaleState).State -cnotin 'Running', 'Stopped')
        if ($fault -cne '') { $faults.Add($fault) }
    }
    return , $faults
}

# Opens a lock for as long as this process lives, or until it is disposed, or answers $null while another process has it.
function Open-TailscaleLock([string]$Path, [int]$LimitSeconds) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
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

# Whether an install runs now. The lock is opened to read, sharing it with everyone, and closed at once.
function Test-TailscaleInstallRuns {
    if (-not [IO.File]::Exists($installLockPath)) { return $false }
    try {
        [IO.File]::Open($installLockPath, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]'ReadWrite, Delete').Dispose()
        return $false
    } catch {
        # 0x80070020: another process has it open.
        if ($_.Exception.GetBaseException().HResult -ne -2147024864) { throw }
        return $true
    }
}

# Removes the fetch's folder, tried a few times, since a scanner can hold what it has just seen. It says whether it is gone.
function Remove-TailscaleFetch {
    for ($try = 1; $try -le $removeTries; $try++) {
        if (-not (Test-Path -LiteralPath $fetchFolder)) { return $true }
        if ($try -gt 1) { Start-TailscaleWait $busyPauseSeconds }
        try { Remove-Item -LiteralPath $fetchFolder -Recurse -Force -ErrorAction Stop } catch { }
    }
    return -not (Test-Path -LiteralPath $fetchFolder)
}
function Write-TailscaleFetchLeft { [Console]::Error.WriteLine($scriptName + ': warning: ' + $fetchFolder + ' could not be removed; the next install tries again') }

# Removes what a fetch left, at an install's end, unless a fetch still runs. It never throws.
function Clear-TailscaleFetch {
    try {
        if (-not (Test-Path -LiteralPath $fetchFolder)) { return }
        $fetchLock = Open-TailscaleLock $fetchLockPath 0
        if ($null -eq $fetchLock) { return }
        try { if (-not (Remove-TailscaleFetch)) { Write-TailscaleFetchLeft } } finally { $fetchLock.Dispose() }
    } catch {
        Write-TailscaleFetchLeft
    }
}

# Whether the pinned installer is at Path, by its SHA-256.
function Test-TailscaleInstaller([string]$Path) {
    return [IO.File]::Exists($Path) -and (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ieq $installerSha256
}

# Moves the installer that a fetch left to where it is downloaded to. A fetch that still runs is waited for first. What is
# not taken is thrown away, unless that fetch still runs. It never throws: the installer is then not there, or is not the
# pinned one, and Install-TailscaleVersion downloads for itself.
function Receive-TailscaleFetch {
    $fetchLock = $null
    try {
        if (-not (Test-Path -LiteralPath $fetchLockPath) -and -not (Test-Path -LiteralPath $fetchFolder)) { return }
        $fetchLock = Open-TailscaleLock $fetchLockPath $fetchWaitSeconds
        if ($null -eq $fetchLock) { return }
        for ($try = 1; $try -le $removeTries -and [IO.File]::Exists($fetchedPath); $try++) {
            if ($try -gt 1) { Start-TailscaleWait $busyPauseSeconds }
            try { [IO.File]::Move($fetchedPath, $installerPath, $true) } catch { }
        }
        [void](Remove-TailscaleFetch)
    } catch {
    } finally {
        if ($null -ne $fetchLock) { $fetchLock.Dispose() }
    }
}

# Downloads the pinned installer to Path and checks it. Returns the words of a failure, or ''.
function Get-TailscaleInstaller([string]$Path) {
    try { [void](Save-TailscaleInstaller $installerUrl $Path) } catch { return $installerUrl + ' could not be downloaded, with ' + (Format-TailscaleError $_) }
    if (Test-TailscaleInstaller $Path) { return '' }
    $hash = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    return "the installer has SHA-256 $hash and not the pinned $installerSha256, so nothing was installed"
}

# Runs msiexec, and again while another install has Windows Installer, and gives its exit code.
function Invoke-TailscaleInstaller {
    $clock = $null
    while ($true) {
        $code = Start-TailscaleInstaller $installerPath $installerArguments
        # 1618: another install has Windows Installer, and this one did nothing.
        if ($code -ne 1618) { return $code }
        if ($null -eq $clock) { $clock = [Diagnostics.Stopwatch]::StartNew() }
        if ($clock.Elapsed.TotalSeconds -ge $busyWaitSeconds) { return $code }
        Start-TailscaleWait $busyPauseSeconds
    }
}

# Runs the pinned installer, the one that a fetch left or one that it downloads. Its SHA-256 is checked right before.
# Returns the words of a failure, or ''.
function Install-TailscaleVersion {
    if (-not (Test-TailscaleInstaller $installerPath)) {
        $why = Get-TailscaleInstaller $installerPath
        if ($why -cne '') { return $why }
    }
    $code = Invoke-TailscaleInstaller
    if ($code -eq 3010 -or $code -eq 1641) { [void](Write-TailscaleRestartNote); return '' }
    if ($code -eq 1618) { return "msiexec exited 1618: another installation kept Windows Installer busy for $busyWaitSeconds seconds" }
    if ($code -ne 0) { return "msiexec exited $code" }
    return ''
}

# -Install, one at a time.
function Invoke-TailscaleInstallAlone {
    $installLock = Open-TailscaleLock $installLockPath $lockSeconds
    if ($null -eq $installLock) { return @{ Code = 1; Text = 'Tailscale was not set up: another install of it is running on this host, so this one did nothing.' } }
    try {
        # What a cut-off join left. Its key is worth nothing after 10 minutes, so one that stays is no failure of an install.
        [void](Remove-TailscaleKeyFile)
        return Invoke-TailscaleInstall
    } finally {
        Clear-TailscaleFetch
        $installLock.Dispose()
    }
}

function Invoke-TailscaleInstall {
    if (-not (Test-TailscaleGpu)) { return @{ Code = 0; Text = 'There is no NVIDIA device on this host, so Tailscale was not installed.' } }
    $restart = @{ Code = 3010; Text = "Tailscale $tailscaleVersion was installed, and a restart is needed before it can be used." }
    if (Test-TailscaleRestartNote) { return $restart }
    if ((Get-TailscaleFaults).Count -eq 0) { return @{ Code = 0; Text = "Tailscale $tailscaleVersion is installed and its service runs; nothing was changed." } }

    $service = Get-TailscaleService
    $replace = -not (Test-TailscaleProgram) -or $service.Status -ceq 'missing' -or (Get-TailscaleVersion) -cne $tailscaleVersion
    $work = {
        if ($replace) {
            $why = Install-TailscaleVersion
            if ($why -cne '') { return @{ Code = 1; Text = "Tailscale was not installed: $why." } }
        }
        if (Test-TailscaleShortcut) { [void](Remove-TailscaleShortcut) }
        Set-TailscalePolicies
        if (Test-TailscaleRestartNote) { return $restart }
        $service = Get-TailscaleService
        if ($service.Status -cne 'missing' -and ($service.Status -cne 'Running' -or $service.StartType -cne 'Automatic')) { [void](Start-TailscaleService) }
        if ((Get-TailscaleService).Status -ceq 'Running') { Set-TailscaleApplyOff }

        $faults = Get-TailscaleFaults
        if ($faults.Count -gt 0) { return @{ Code = 1; Text = 'Tailscale was set up and is not right: ' + ($faults -join '; ') + '.' } }
        return @{ Code = 0; Text = "Tailscale $tailscaleVersion is installed and its service runs." }
    }
    # What can bring Tailscale up: msiexec, its service's start, and unattended mode put back. The other repairs, a start
    # type among them, leave it as it runs, and DCV with it.
    $starts = $replace -or $service.Status -cne 'Running' -or (Get-TailscalePolicy 'UnattendedMode') -cne $policies['UnattendedMode']
    if (-not $starts) { return & $work }
    if (-not $replace) { return Invoke-TailscaleWork 'Tailscale was not set up' $work }
    try {
        # Before DCV is stopped, since a fetch that still runs is waited for.
        Remove-Item -LiteralPath $installerPath -Force -ErrorAction SilentlyContinue
        Receive-TailscaleFetch
        return Invoke-TailscaleWork 'Tailscale was not set up' $work
    } finally {
        Remove-Item -LiteralPath $installerPath -Force -ErrorAction SilentlyContinue
    }
}

# --- The fetch ---------------------------------------------------------------------------------------------------------

# Why there is nothing to fetch, in words, or '' when there is. An install that runs is looked for before the restart, so
# that one which ends between the two is seen by what it asked for.
function Get-TailscaleNoFetchReason {
    if (-not (Test-TailscaleGpu)) { return 'There is no NVIDIA device on this host, so nothing was fetched.' }
    if (Test-TailscaleInstallRuns) { return 'An install of Tailscale is running on this host, so nothing was fetched.' }
    if (Test-TailscaleRestartNote) { return 'A restart is still needed, which an install in this boot asked for, so nothing was fetched.' }
    if ((Test-TailscaleProgram) -and (Get-TailscaleService).Status -cne 'missing' -and (Get-TailscaleVersion) -ceq $tailscaleVersion) { return "Tailscale $tailscaleVersion is installed, so nothing was fetched." }
    if (Test-TailscaleInstaller $fetchedPath) { return "The installer of Tailscale $tailscaleVersion was fetched already." }
    return ''
}

# The fetch's work, with its lock held.
function Invoke-TailscaleFetch {
    $gone = $true
    if ((Test-Path -LiteralPath $fetchFolder) -and -not (Test-TailscaleInstaller $fetchedPath)) { $gone = Remove-TailscaleFetch }
    $reason = Get-TailscaleNoFetchReason
    if ($reason -cne '') { return @{ Code = 0; Text = $reason } }
    if (-not $gone) { return @{ Code = 1; Text = 'Tailscale was not fetched: what an earlier fetch left could not be removed.' } }

    $whole = $false
    try {
        [void][IO.Directory]::CreateDirectory($fetchFolder)
        $partPath = $fetchedPath + '.part'
        $why = Get-TailscaleInstaller $partPath
        if ($why -cne '') { return @{ Code = 1; Text = "Tailscale was not fetched: $why." } }
        # Last: an install takes nothing of another name.
        [IO.File]::Move($partPath, $fetchedPath, $true)
        $whole = $true
    } finally {
        if (-not $whole -and -not (Remove-TailscaleFetch)) { Write-TailscaleFetchLeft }
    }
    return @{ Code = 0; Text = "The installer of Tailscale $tailscaleVersion was fetched, for -Install to take." }
}

# --- The join --------------------------------------------------------------------------------------------------------

# Asks Tailscale to join the host, and reads the state until it is joined or has a link. The limit in `up` is its own: it
# then ends with an error, and the link stays good with nobody waiting for it. ByKey has it join by the key in its file.
function Start-TailscaleJoin([string]$HostName, [bool]$ByKey) {
    $asked = @('up', '--reset', '--unattended', "--hostname=$HostName", "--advertise-tags=$hostTag", '--accept-dns=false', '--accept-routes=false', "--timeout=${approvalSeconds}s")
    if ($ByKey) { $asked += "--auth-key=file:$keyPath" }
    [void](Invoke-TailscaleClient $asked $upLimitSeconds)
    for ($look = 1; $true; $look++) {
        $seen = Read-TailscaleState
        if ($seen.State -ceq 'Running' -or $seen.State -ceq 'NeedsMachineAuth' -or $seen.Link -cne '' -or $look -ge $stateLooks) { return $seen }
        Start-TailscaleWait 2
    }
}

# Whether Tailscale holds the tag that the join asked for, and no other.
function Test-TailscaleAsked {
    $held = Read-TailscalePrefs
    return $null -ne $held -and (@($held['AdvertiseTags']) -join ',') -ceq $hostTag
}

# The result for a host that is joined, which Words says: 0 once Tailscale's own updates are off, and else 1. `up --reset`
# may unset that setting, and the tailnet may bring its own, so it is turned off here, after every join. Joined has
# DCV started whichever it is.
function Complete-TailscaleJoin([string]$Words) {
    try {
        Set-TailscalePolicies
        Set-TailscaleApplyOff
        $faults = Get-TailscalePolicyFaults
        $fault = Get-TailscaleApplyFault
        if ($fault -cne '') { $faults.Add($fault) }
        $why = $faults -join '; '
    } catch {
        $why = 'this failed with ' + (Format-TailscaleError $_)
    }
    if ($why -ceq '') { return @{ Code = 0; Text = "$Words."; Joined = $true } }
    return @{ Code = 1; Text = "$Words, and Tailscale is not set up as it MUST be: $why."; Joined = $true }
}

# Asks for the join, with DCV stopped. Seen is where the host stood before it.
function Invoke-TailscaleJoinWork([string]$HostName, $Seen, [bool]$ByKey) {
    # Two joins at most: a host that was stopped shows that its tags are wrong only once it runs again. One that is
    # joined and not as it MUST be is logged out, after the last join too.
    for ($try = 1; $true; $try++) {
        if ($seen.State -ceq 'Running') {
            if ((Invoke-TailscaleClient @('logout') $clientLimitSeconds).ExitCode -ne 0) { return @{ Code = 1; Text = "This host is joined and not as $hostTag alone, and could not be logged out." } }
            if ($try -gt 2) { return @{ Code = 1; Text = "This host was not joined: Tailscale joined it and not as $hostTag alone, so it was logged out." } }
        }
        $seen = Start-TailscaleJoin $HostName $ByKey
        $fault = Get-TailscaleJoinFault $seen
        if ($fault -ceq '') { return Complete-TailscaleJoin "This host is joined, as $hostTag" }
        if ($seen.State -cne 'Running') { break }
    }
    # A link is never given where a key was: nobody is there to open it.
    if ($seen.State -ceq 'NeedsLogin' -and $ByKey) { return @{ Code = 1; Text = 'This host was not joined: Tailscale did not take the key, or its servers may be out of reach.' } }
    if ($seen.State -ceq 'NeedsLogin' -and $seen.Link -cne '') {
        if (-not (Test-TailscaleAsked)) { return @{ Code = 1; Text = "This host was not joined: Tailscale did not take the settings that were asked, $hostTag among them, so its link is not given." } }
        return @{ Code = 12; Text = 'This host waits to be approved. Open this link where you are signed in to Tailscale, approve it, and run this again:'; Link = $seen.Link }
    }
    if ($seen.State -ceq 'NeedsLogin') { $fault = 'Tailscale gave no link to approve; its servers may be out of reach' }
    return @{ Code = 1; Text = "This host was not joined: $fault." }
}

# Joins the host as HostName: by a link that a person approves, or, with ByKey, by the key on stdin.
function Invoke-TailscaleJoin([string]$HostName, [bool]$ByKey) {
    if (-not (Remove-TailscaleKeyFile)) { return @{ Code = 1; Text = 'This host was not joined: the key''s file of an earlier join could not be deleted, so nothing was changed.' } }
    if (-not (Test-TailscaleProgram)) { return @{ Code = 1; Text = 'This host was not joined: Tailscale is not installed. Run agentspace-tailscale.ps1 -Install first.' } }
    if ((Get-TailscaleService).Status -cne 'Running') { return @{ Code = 1; Text = 'This host was not joined: Tailscale''s service does not run. Run agentspace-tailscale.ps1 -Install first.' } }
    $seen = Read-TailscaleState
    for ($look = 1; $ByKey -and $look -le $startingLooks -and $seen.State -cin 'Starting', 'NoState'; $look++) {
        Start-TailscaleWait 2
        $seen = Read-TailscaleState
    }
    if ((Get-TailscaleJoinFault $seen) -ceq '') { return Complete-TailscaleJoin "This host was joined already, as $hostTag" }
    if (-not $ByKey) { return Invoke-TailscaleWork 'This host was not joined' { Invoke-TailscaleJoinWork $HostName $seen $false } }

    # A line with no end came late or is too long, and is no key.
    $line = Read-TailscaleStdin $keyLimitSeconds
    if ($line -ceq '') { return @{ Code = 1; Text = 'This host was not joined: no key came on stdin, so nothing was changed.' } }
    if ($line -cnotmatch '\Atskey-auth-[A-Za-z0-9-]{1,200}\r?\n\z') { return @{ Code = 1; Text = 'This host was not joined: what came on stdin is not a key in Tailscale''s form, so nothing was changed.' } }
    return Invoke-TailscaleWork 'This host was not joined' {
        # The key's file is there for the join alone, and is deleted before DCV is started, whatever came of the join.
        $gone = $true
        try {
            $made = $true
            try { [void](Write-TailscaleKeyFile $line.TrimEnd()) } catch { $made = $false }
            if ($made) { $result = Invoke-TailscaleJoinWork $HostName $seen $true } else { $result = @{ Code = 1; Text = 'This host was not joined: the key''s file could not be made.' } }
        } catch {
            $result = @{ Code = 1; Text = 'This host was not joined: this failed with ' + (Format-TailscaleError $_) + '.' }
        } finally {
            $gone = Remove-TailscaleKeyFile
        }
        if (-not $gone) { $result.Code = 1; $result.Text += ' The key''s file could not be deleted.' }
        return $result
    }
}

# --- The five forms --------------------------------------------------------------------------------------------------

if ($Check) {
    try {
        if (-not (Test-TailscaleGpu)) { Write-TailscaleLine 'There is no NVIDIA device on this host, so it needs no Tailscale.'; exit 0 }
        if (Test-TailscaleRestartNote) { Write-TailscaleLine 'Tailscale is not set up: a restart is still needed, which an install in this boot asked for.'; exit 10 }
        $faults = Get-TailscaleFaults
        if ($faults.Count -gt 0) { Write-TailscaleLine ('Tailscale is not set up: ' + ($faults -join '; ') + '.'); exit 10 }
        $fault = Get-TailscaleJoinFault (Read-TailscaleState)
    } catch {
        Write-TailscaleLine ('Tailscale could not be checked: ' + (Format-TailscaleError $_) + '.')
        exit 10
    }
    $words = "This host is joined, as $hostTag."
    if ($fault -cne '') { $words = "The desktop cannot be reached by it yet: $fault. Run agentspace-tailscale.ps1 -Join -Name <name>." }
    Write-TailscaleLine "Tailscale $tailscaleVersion is installed and its service runs. $words"
    exit 0
}

if ($Install) {
    try { $result = Invoke-TailscaleInstallAlone } catch { $result = @{ Code = 1; Text = 'Tailscale was not set up: this failed with ' + (Format-TailscaleError $_) + '.' } }
    Write-TailscaleLine $result.Text
    exit $result.Code
}

if ($Fetch) {
    try {
        # Never closed here: the end of this process, however it comes, is what releases it.
        $fetchLock = Open-TailscaleLock $fetchLockPath $lockSeconds
        if ($null -eq $fetchLock) { $result = @{ Code = 1; Text = 'Tailscale was not fetched: another fetch is running on this host, so this one did nothing.' } } else { $result = Invoke-TailscaleFetch }
    } catch {
        $result = @{ Code = 1; Text = 'Tailscale was not fetched: this failed with ' + (Format-TailscaleError $_) + '.' }
    }
    Write-TailscaleLine $result.Text
    exit $result.Code
}

if ($Address) {
    try {
        if (-not (Test-TailscaleProgram)) { [Console]::Error.WriteLine($scriptName + ': Tailscale is not installed on this host'); exit 11 }
        $seen = Read-TailscaleState
        $fault = Get-TailscaleJoinFault $seen
        if ($fault -ceq '' -and $seen.Address -ceq '') { $fault = 'this host is joined and has no Tailscale IPv4 address' }
    } catch {
        $fault = 'the address could not be read: ' + (Format-TailscaleError $_)
    }
    if ($fault -cne '') { [Console]::Error.WriteLine($scriptName + ': ' + $fault); exit 10 }
    # One LF and no CR, which a Git Bash caller would keep.
    [Console]::Out.Write($seen.Address + "`n")
    exit 0
}

# -Join. The name is what the tailnet shows, and EC2's own name for the host MUST NOT get there.
if ($Name -cnotmatch '\A[A-Za-z0-9]([A-Za-z0-9-]{0,61}[A-Za-z0-9])?\z') {
    [Console]::Error.WriteLine($scriptName + ': -Name takes 1 to 63 letters, digits and hyphens, with no hyphen first or last; nothing was done')
    exit 2
}
if ($Name -match '\A(EC2AMAZ-|ip-\d)' -or $Name -ieq (Get-TailscaleMachineName)) {
    [Console]::Error.WriteLine($scriptName + ': -Name is EC2''s own name for this host, and MUST be the project''s; nothing was done')
    exit 2
}
try { $result = Invoke-TailscaleJoin $Name ([bool]$KeyStdin) } catch { $result = @{ Code = 1; Text = 'This host was not joined: this failed with ' + (Format-TailscaleError $_) + '.' } }
if ($result.Joined -and -not $result.Started) { $result.Text += ' ' + (Get-TailscaleViewerWords) }
Write-TailscaleLine $result.Text
if ($result.Code -eq 12) { Write-TailscaleLine $result.Link }
exit $result.Code
