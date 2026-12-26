#Requires -Version 7
# agentspace-forwards.ps1: ends a dead ssh session that holds the board's forwarded ports on a Windows host (D206 W6 to
# W6b, #0557; docs/operator.md, "The board's ports on a Windows host"). Installed in C:\ProgramData\agentspace, and run
# as SYSTEM for as long as the host runs, by the scheduled task \agentspace\agentspace-forwards, under PowerShell 7. It
# takes no arguments, and writes its lines to C:\ProgramData\agentspace\forwards.log. RFC 2119 keywords; the capitals are
# load-bearing.
#
# - The laptop's board connection forwards 127.0.0.1:8811 and :53147 to the host. Microsoft's sshd lets two sessions
#   listen on one port, and the older takes every request. So one whose client died without a word starves a live newer
#   one, and requests through it keep sshd's own keepalive from dropping it.
# - A holder is a process that listens on exactly 127.0.0.1:<a board port>. It is a session only when it is sshd.exe, the
#   child of an sshd.exe whose command line ends in ` -R`. Its connection is found by the client port in the one Accepted
#   publickey line that the parent logged since it started. One that is not matched so is left, and is tried again at the
#   next look, and then once a minute. One holder at most is looked up at each look, so that slow lookups do not add up to a look that comes late.
# - Every 5 seconds it looks once. A session is silent while the bytes received on its connection, by Windows' own
#   counter, do not change; a counter that is not on gives no reading. From 30 seconds of silence it probes: it opens one
#   connection to the port, sends nothing, reads which holder took it, and closes it. A live client answers, which ends
#   the silence.
# - Probes MUST be at least 20 seconds apart over all the ports together: sshd counts a dead client only through whole
#   intervals of 15 seconds with nothing to do, so closer ones would keep a dead session alive.
# - A session MUST NOT be ended before it is silent for 90 seconds and has itself taken 3 probes in that silence, the
#   first of them 55 seconds old. One that took none is left to sshd, the oldest and the newest alike.
# - The end is of the child, the process that listens. It MUST come after a handle to that process is open and a second
#   read shows the same process, start time, ports, connection and bytes. One not seen within 2 seconds is logged at the
#   look that finds the process gone.
# - It MUST NOT act on a guess. What it leaves is said once, when it has held for two looks in a row.
# - It MUST NOT make an ssh connection, stamp the proof of life, write a file but its log, change a setting, turn the
#   counter on for a connection that it has not matched, or end any other process. No line of its log MAY hold an
#   address, a user, or a process's number, name or owner.
#
# AGENTSPACE_FORWARDS_STANDIN is the one test-only variable, for box/windows/tests alone (D63): it names a file that is
# dot-sourced in place of every function that touches the machine, and none of the real ones is then defined.

$ErrorActionPreference = 'Stop'
$scriptName = 'agentspace-forwards'
$seamNames = @('AGENTSPACE_FORWARDS_STANDIN')
$seamSet = @($seamNames | Where-Object { -not [string]::IsNullOrEmpty([Environment]::GetEnvironmentVariable($_)) })
$underSeam = ($seamSet.Count -eq $seamNames.Count)

# The account guard: without its seam it acts on the machine it runs on, so it runs only as SYSTEM (S-1-5-18), as its
# task runs it. Nothing before it MAY write, make, start or log anything.
if (-not $underSeam -and [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value -ne 'S-1-5-18') {
    [Console]::Error.WriteLine($scriptName + ': without its test seam it runs only as SYSTEM; nothing was done')
    exit 1
}
if ($args.Count -gt 0) {
    [Console]::Error.WriteLine($scriptName + ': It takes no arguments')
    exit 2
}

# The board and its watcher's queue. Nothing else names them.
$boardPorts = @(8811, 53147)
$sshdPort = 22

# In seconds. A silence is probed from the first and ended from the second.
$probeFromSeconds = 30
$endFromSeconds = 90
# What an end needs of the probes: how many the session itself took, and how old the first of them is.
$probesNeeded = 3
$firstProbeSeconds = 55
$probeSpacingSeconds = 20
$lookSeconds = 5
# A look that comes later than this after the one before starts every count again.
$heldUpSeconds = 15
$matchAgainSeconds = 60
# sshd's login line can be read only about a second after the session listens, so a first try can come too early.
$matchSoonSeconds = 2

# Windows' numbers for a TCP connection's state.
$listening = 2
$established = 5

# --- Everything that touches the machine ------------------------------------------------------------------------------

if ($underSeam) {
    . ([Environment]::GetEnvironmentVariable('AGENTSPACE_FORWARDS_STANDIN'))
} else {
    $logPath = 'C:\ProgramData\agentspace\forwards.log'

    # One line in the log, with the time in UTC; a log past 1 MiB is renamed over forwards.log.1 first. A log that cannot
    # be written stops nothing.
    function Write-ForwardsLine([string]$Text) {
        try {
            $logItem = Get-Item -LiteralPath $logPath -Force -ErrorAction SilentlyContinue
            if ($null -ne $logItem -and -not $logItem.PSIsContainer -and $logItem.Length -gt 1048576) { Move-Item -LiteralPath $logPath -Destination ($logPath + '.1') -Force }
            $stamp = [DateTime]::UtcNow.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture)
            [IO.File]::AppendAllText($logPath, ($stamp + ' ' + $Text + "`n"))
        } catch {
        }
    }

    # Windows' TCP tables, IPv4 and IPv6, and its counters for one connection. Raw is the row as the counters' functions
    # take it, a MIB_TCPROW or a MIB_TCP6ROW, and Key is its two addresses and ports without its state. Without the type
    # nothing can be watched, so the program ends, and its task starts it again.
    try {
        Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Net;
using System.Runtime.InteropServices;

public class AgentspaceTcpRow {
    public bool V6;
    public int State;
    public string LocalAddress;
    public int LocalPort;
    public int RemotePort;
    public int Id;
    public byte[] Raw;
    public string Key;
}

public static class AgentspaceTcp {
    [DllImport("iphlpapi.dll")] static extern uint GetExtendedTcpTable(IntPtr table, ref int size, bool order, int family, int tableClass, uint reserved);
    [DllImport("iphlpapi.dll")] static extern uint GetPerTcpConnectionEStats(byte[] row, int type, byte[] rw, uint rwVersion, uint rwSize, IntPtr ros, uint rosVersion, uint rosSize, byte[] rod, uint rodVersion, uint rodSize);
    [DllImport("iphlpapi.dll")] static extern uint GetPerTcp6ConnectionEStats(byte[] row, int type, byte[] rw, uint rwVersion, uint rwSize, IntPtr ros, uint rosVersion, uint rosSize, byte[] rod, uint rodVersion, uint rodSize);
    [DllImport("iphlpapi.dll")] static extern uint SetPerTcpConnectionEStats(byte[] row, int type, byte[] rw, uint rwVersion, uint rwSize, uint offset);
    [DllImport("iphlpapi.dll")] static extern uint SetPerTcp6ConnectionEStats(byte[] row, int type, byte[] rw, uint rwVersion, uint rwSize, uint offset);

    const int OwnerPidAll = 5;
    const int StatsData = 1;
    const uint InsufficientBuffer = 122;

    static int PortAt(byte[] row, int at) { return (row[at] << 8) | row[at + 1]; }

    static byte[] Part(byte[] row, int at, int length) {
        byte[] part = new byte[length];
        Buffer.BlockCopy(row, at, part, 0, length);
        return part;
    }

    // One family's table. One that grew between the call for its size and the read is read again, with more room.
    static void Read(bool v6, List<AgentspaceTcpRow> rows) {
        int family = v6 ? 23 : 2;
        int length = v6 ? 56 : 24;
        int size = 0;
        GetExtendedTcpTable(IntPtr.Zero, ref size, false, family, OwnerPidAll, 0);
        for (int tries = 0; tries < 6; tries++) {
            size += 4096;
            IntPtr table = Marshal.AllocHGlobal(size);
            try {
                uint error = GetExtendedTcpTable(table, ref size, false, family, OwnerPidAll, 0);
                if (error == InsufficientBuffer) continue;
                if (error != 0) throw new InvalidOperationException("The TCP table could not be read: error " + error);
                int count = Marshal.ReadInt32(table);
                for (int i = 0; i < count; i++) {
                    byte[] b = new byte[length];
                    Marshal.Copy(IntPtr.Add(table, 4 + i * length), b, 0, length);
                    var row = new AgentspaceTcpRow { V6 = v6 };
                    if (v6) {
                        // Local address 16, scope 4, port 4, remote address 16, scope 4, port 4, state 4, process 4. A
                        // MIB_TCP6ROW has the state first.
                        row.State = BitConverter.ToInt32(b, 48);
                        row.LocalAddress = new IPAddress(Part(b, 0, 16)).ToString();
                        row.LocalPort = PortAt(b, 20);
                        row.RemotePort = PortAt(b, 44);
                        row.Id = BitConverter.ToInt32(b, 52);
                        row.Raw = new byte[52];
                        Buffer.BlockCopy(b, 48, row.Raw, 0, 4);
                        Buffer.BlockCopy(b, 0, row.Raw, 4, 48);
                    } else {
                        // State 4, local address 4, port 4, remote address 4, port 4, process 4.
                        row.State = BitConverter.ToInt32(b, 0);
                        row.LocalAddress = new IPAddress(Part(b, 4, 4)).ToString();
                        row.LocalPort = PortAt(b, 8);
                        row.RemotePort = PortAt(b, 16);
                        row.Id = BitConverter.ToInt32(b, 20);
                        row.Raw = Part(b, 0, 20);
                    }
                    row.Key = Convert.ToHexString(row.Raw, 4, row.Raw.Length - 4);
                    rows.Add(row);
                }
                return;
            } finally {
                Marshal.FreeHGlobal(table);
            }
        }
        throw new InvalidOperationException("The TCP table kept growing");
    }

    public static AgentspaceTcpRow[] Read() {
        var rows = new List<AgentspaceTcpRow>();
        Read(false, rows);
        Read(true, rows);
        return rows.ToArray();
    }

    // Turns on the counter of one connection's data.
    public static bool Enable(AgentspaceTcpRow row) {
        byte[] on = new byte[] { 1 };
        uint error = row.V6 ? SetPerTcp6ConnectionEStats(row.Raw, StatsData, on, 0, 1, 0) : SetPerTcpConnectionEStats(row.Raw, StatsData, on, 0, 1, 0);
        return error == 0;
    }

    // DataBytesIn, at byte 16 of the 96 of a TCP_ESTATS_DATA_ROD_v0, or null when Windows gave nothing or said, in the same
    // call, that the counter is not on. The number of one that is off does not move, as a dead client's does not.
    public static object BytesIn(AgentspaceTcpRow row) {
        byte[] on = new byte[1];
        byte[] data = new byte[96];
        uint error = row.V6
            ? GetPerTcp6ConnectionEStats(row.Raw, StatsData, on, 0, 1, IntPtr.Zero, 0, 0, data, 0, 96)
            : GetPerTcpConnectionEStats(row.Raw, StatsData, on, 0, 1, IntPtr.Zero, 0, 0, data, 0, 96);
        if (error != 0 || on[0] != 1) return null;
        return BitConverter.ToUInt64(data, 16);
    }
}
'@
    } catch {
        Write-ForwardsLine ('Could not start (' + $_.Exception.GetBaseException().GetType().Name + ')')
        exit 1
    }

    function Read-ForwardsTable { return [AgentspaceTcp]::Read() }
    function Enable-ForwardsCounter($Row) { return [AgentspaceTcp]::Enable($Row) }
    function Read-ForwardsBytes($Row) { return [AgentspaceTcp]::BytesIn($Row) }

    # When a process started, in ticks, or nothing when it is gone or cannot be asked. It makes no CIM call.
    function Get-ForwardsStart([int]$Id) {
        $process = $null
        try {
            $process = [Diagnostics.Process]::GetProcessById($Id)
            return $process.StartTime.ToUniversalTime().Ticks
        } catch {
            return $null
        } finally {
            if ($null -ne $process) { $process.Dispose() }
        }
    }

    # What only CIM says of a process, or nothing when there is none with this number.
    function Get-ForwardsProcess([int]$Id) {
        $found = Get-CimInstance -ClassName Win32_Process -Filter "ProcessId=$Id" -OperationTimeoutSec 5
        if ($null -eq $found) { return $null }
        return @{ Id = $Id; Name = [string]$found.Name; ParentId = [int]$found.ParentProcessId; CommandLine = [string]$found.CommandLine; Started = $found.CreationDate.ToUniversalTime().Ticks }
    }

    # The logins that the process with this number wrote to sshd's log, of any time: when, and the client's port.
    function Read-ForwardsLogins([int]$Id) {
        try {
            $events = @(Get-WinEvent -LogName 'OpenSSH/Operational' -FilterXPath "*[System[Execution[@ProcessID='$Id']]]")
        } catch {
            if ($_.FullyQualifiedErrorId -notlike 'NoMatchingEventsFound*') { throw }
            $events = @()
        }
        foreach ($entry in $events) {
            $login = [regex]::Match([string]$entry.Message, 'Accepted publickey for .+ from \S+ port (\d+) ')
            if ($login.Success) { @{ At = $entry.TimeCreated.ToUniversalTime().Ticks; Port = [int]$login.Groups[1].Value } }
        }
    }

    # Opens one connection to a port, sends nothing, reads who took it, and closes it. Opened is false when none was made.
    function Invoke-ForwardsProbe([int]$Port) {
        $client = [Net.Sockets.TcpClient]::new([Net.Sockets.AddressFamily]::InterNetwork)
        try {
            try {
                if (-not $client.ConnectAsync([Net.IPAddress]::Loopback, $Port).Wait(1000)) { return @{ Opened = $false; Takers = @() } }
            } catch {
                return @{ Opened = $false; Takers = @() }
            }
            $own = $client.Client.LocalEndPoint.Port
            $takers = @(foreach ($row in (Read-ForwardsTable)) { if (-not $row.V6 -and $row.LocalPort -eq $Port -and $row.RemotePort -eq $own) { $row.Id } })
            return @{ Opened = $true; Takers = $takers }
        } finally {
            $client.Dispose()
        }
    }

    # A process with its handle open, so that Windows cannot give its number to another, or nothing.
    function Open-ForwardsHolder([int]$Id) {
        $process = $null
        try {
            $process = [Diagnostics.Process]::GetProcessById($Id)
            [void]$process.Handle
            return $process
        } catch {
            if ($null -ne $process) { $process.Dispose() }
            return $null
        }
    }
    # Ends that process, by its handle: gone, when it is so within 2 seconds, asked, when Windows took the end and it is not,
    # or refused.
    function Stop-ForwardsHolder($Handle) {
        try { $Handle.Kill() } catch { return 'refused' }
        try { if ($Handle.WaitForExit(2000)) { return 'gone' } } catch { }
        return 'asked'
    }
    function Close-ForwardsHolder($Handle) { $Handle.Dispose() }

    # Seconds on a clock that only goes forward, whatever is done to the host's time.
    function Get-ForwardsClock { return [Diagnostics.Stopwatch]::GetTimestamp() / [double][Diagnostics.Stopwatch]::Frequency }
    function Start-ForwardsWait([double]$Seconds) { Start-Sleep -Milliseconds ([int]($Seconds * 1000)) }
}

# --- What is kept from one look to the next ----------------------------------------------------------------------------

# What is known of each holder, by its process's number, for as long as that process lives.
$known = [Collections.Generic.Dictionary[int, object]]::new()
$state = @{
    # When the last look began, and the last that could read the tables.
    LastBegan = $null
    # When the last look that came late began, and whether another came less than 90 seconds before it.
    LastLate = $null
    HeldUp = $false
    LastLook = $null
    # When the last probe was made, on any port, and on each.
    LastProbe = $null
    ProbedAt = @{}
    # Each Left line that held at the last look, and whether it has been written.
    Held = [Collections.Generic.Dictionary[string, bool]]::new()
}

# Starts a session's count again: the next reading of its bytes is the first, and no probe counts.
function Reset-ForwardsCount($Record) {
    $Record.Bytes = $null
    $Record.Probes = 0
}

# --- Who holds the ports, and by which connection ------------------------------------------------------------------------

# The board's ports that each process listens on, by its number.
function Get-ForwardsHolders($Rows) {
    $held = [Collections.Generic.Dictionary[int, object]]::new()
    foreach ($port in $boardPorts) {
        foreach ($row in $Rows) {
            if ($row.State -ne $listening -or $row.LocalPort -ne $port -or $row.LocalAddress -cne '127.0.0.1') { continue }
            if (-not $held.ContainsKey($row.Id)) { $held[$row.Id] = [Collections.Generic.List[int]]::new() }
            if (-not $held[$row.Id].Contains($port)) { $held[$row.Id].Add($port) }
        }
    }
    return $held
}

# A connection that was matched, as it is in this read, or nothing when it is not established any more.
function Find-ForwardsRow($Rows, [string]$Key) {
    foreach ($row in $Rows) { if ($row.State -eq $established -and $row.Key -ceq $Key) { return $row } }
    return $null
}

# Finds out what a holder is, once, and its connection. What cannot be read, or fits more than one way, stays unmatched.
# Its reads can take seconds, so a look MUST NOT call it more than once.
function Find-ForwardsConnection($Record, $Rows) {
    try {
        if ($null -eq $Record.Parent) {
            $child = Get-ForwardsProcess $Record.Id
            if ($null -eq $child) { return }
            $parent = $null
            if ($child.Name -match '^sshd\.exe$') { $parent = Get-ForwardsProcess $child.ParentId }
            # A parent that started after its child has the number of one that is gone.
            $isPair = $null -ne $parent -and $parent.Name -match '^sshd\.exe$' -and $parent.Started -le $child.Started
            # An sshd whose command line Windows did not give is not known to be one or the other.
            if ($isPair -and [string]::IsNullOrWhiteSpace($parent.CommandLine)) { return }
            if (-not $isPair -or -not $parent.CommandLine.TrimEnd().EndsWith(' -R', [StringComparison]::Ordinal)) { $Record.Other = $true; return }
            if ($null -eq $Record.Start) { return }
            $Record.Parent = $parent
        }
        # The log can hold lines of an earlier process with the parent's number.
        $clientPorts = @(Read-ForwardsLogins $Record.Parent.Id | Where-Object { $_.At -ge $Record.Parent.Started } | ForEach-Object { $_.Port })
        if ($clientPorts.Count -ne 1) { return }
        $found = @($Rows | Where-Object { $_.State -eq $established -and $_.LocalPort -eq $sshdPort -and $_.RemotePort -eq $clientPorts[0] })
        if ($found.Count -eq 1) { $Record.Connection = $found[0].Key }
    } catch {
        # One holder that cannot be read MUST NOT stop the others from being judged.
    }
}

# Brings what is known up to this read: drops a process that is gone, or whose number another has now, adds each new
# holder, and looks up one at most, the one whose turn came first. A new holder's turn comes when it is first seen, that of
# one not matched then at the next look, and after that a minute after its last. An end that was asked and not seen is
# logged here, once it is.
function Update-ForwardsKnown($Held, $Rows, [double]$Now) {
    foreach ($id in @($known.Keys)) {
        $start = Get-ForwardsStart $id
        $isHeld = $Held.ContainsKey($id)
        if ($start -ne $known[$id].Start -or ($null -eq $start -and -not $isHeld)) {
            if ($null -ne $known[$id].Asked) { Write-ForwardsLine $known[$id].Asked }
            [void]$known.Remove($id)
            continue
        }
        if (-not $isHeld) { Reset-ForwardsCount $known[$id] }
    }
    $next = $null
    foreach ($id in $Held.Keys) {
        if (-not $known.ContainsKey($id)) {
            $known[$id] = @{ Id = $id; Start = (Get-ForwardsStart $id); Other = $false; Parent = $null; Connection = $null; Tried = $false; NextTry = $Now; Counted = $false; Bytes = $null; Since = $Now; Probes = 0; FirstProbe = $Now; Asked = $null; Ports = @() }
        }
        $record = $known[$id]
        $record.Ports = @($Held[$id])
        if ($record.Other -or $null -ne $record.Connection -or $Now -lt $record.NextTry) { continue }
        if ($null -eq $next -or $record.NextTry -lt $next.NextTry) { $next = $record }
    }
    if ($null -eq $next) { return }
    $next.NextTry = $Now + $(if ($next.Tried) { $matchAgainSeconds } else { $matchSoonSeconds })
    $next.Tried = $true
    Find-ForwardsConnection $next $Rows
}

# Reads a matched connection's bytes. Any change ends the silence and forgets the probes counted in it. False when there
# is no count to read, and the counter is then turned on again at the next look.
function Update-ForwardsSilence($Record, $Row) {
    if (-not $Record.Counted) { $Record.Counted = [bool](Enable-ForwardsCounter $Row) }
    $bytes = $null
    if ($Record.Counted) { $bytes = Read-ForwardsBytes $Row }
    if ($null -eq $bytes) { $Record.Counted = $false; Reset-ForwardsCount $Record; return $false }
    if ($null -eq $Record.Bytes -or $bytes -ne $Record.Bytes) {
        $Record.Bytes = $bytes
        $Record.Since = Get-ForwardsClock
        $Record.Probes = 0
    }
    return $true
}

# --- The end, and the probe ----------------------------------------------------------------------------------------------

# Ends a session that is dead by every count, and says what came of it: ended, left when the second read shows anything
# else, or failed. The Ended line of an end that was asked and is not seen yet is kept, with these counts.
function Stop-ForwardsSession($Record, [double]$Now) {
    $handle = Open-ForwardsHolder $Record.Id
    if ($null -eq $handle) { return 'failed' }
    try {
        if ((Get-ForwardsStart $Record.Id) -ne $Record.Start) { return 'left' }
        $rows = @(Read-ForwardsTable)
        $held = Get-ForwardsHolders $rows
        if (-not $held.ContainsKey($Record.Id) -or ($held[$Record.Id] -join ' ') -cne ($Record.Ports -join ' ')) { return 'left' }
        $row = Find-ForwardsRow $rows $Record.Connection
        if ($null -eq $row) { return 'left' }
        $bytes = Read-ForwardsBytes $row
        if ($null -eq $bytes) { $Record.Counted = $false; Reset-ForwardsCount $Record; return 'left' }
        if ($bytes -ne $Record.Bytes) { return 'left' }
        $came = Stop-ForwardsHolder $handle
    } finally {
        Close-ForwardsHolder $handle
    }
    if ($came -ceq 'refused') { return 'failed' }
    if ($null -eq $Record.Asked) {
        $where = $(if ($Record.Ports.Count -gt 1) { 'ports ' } else { 'port ' }) + ($Record.Ports -join ' and ')
        $Record.Asked = 'Ended a dead session on ' + $where + ': nothing received for ' + [Math]::Floor($Now - $Record.Since) + ' s, ' + $Record.Probes + ' probes unanswered'
    }
    if ($came -cne 'gone') { return 'failed' }
    Write-ForwardsLine $Record.Asked
    return 'ended'
}

# Probes one port, and counts the probe for the holder that took it, and for no other. Returns taken, unknown when no one
# holder of the port was named, or none when no connection was made.
function Invoke-ForwardsAsk([int]$Port, $Held) {
    $asked = Get-ForwardsClock
    $state.LastProbe = $asked
    $state.ProbedAt[$Port] = $asked
    $probe = Invoke-ForwardsProbe $Port
    if (-not $probe.Opened) { return 'none' }
    $takers = @($probe.Takers)
    if ($takers.Count -ne 1 -or -not $Held.ContainsKey($takers[0]) -or -not $Held[$takers[0]].Contains($Port)) { return 'unknown' }
    $taker = $known[$takers[0]]
    if ($null -eq $taker) { return 'unknown' }
    if ($taker.Probes -eq 0) { $taker.FirstProbe = $asked }
    $taker.Probes++
    return 'taken'
}

# --- The Left lines ------------------------------------------------------------------------------------------------------

# Writes each line that held at the look before too, once. One that holds no more is forgotten, but for those a look could
# say nothing about: Undecided, or every other line with -Failed.
function Write-ForwardsLeft([string[]]$Lines, [string[]]$Undecided = @(), [switch]$Failed) {
    foreach ($line in @($state.Held.Keys)) {
        if ($Lines -ccontains $line -or $Undecided -ccontains $line) { continue }
        if ($Failed -and -not $line.StartsWith('Left every port: ', [StringComparison]::Ordinal)) { continue }
        [void]$state.Held.Remove($line)
    }
    foreach ($line in @($Lines | Select-Object -Unique)) {
        if (-not $state.Held.ContainsKey($line)) { $state.Held[$line] = $false; continue }
        if (-not $state.Held[$line]) { $state.Held[$line] = $true; Write-ForwardsLine $line }
    }
}

# --- One look ------------------------------------------------------------------------------------------------------------

# Late holds the line of a program that is held up, or nothing.
function Invoke-ForwardsLook([double]$Now, [string[]]$Late) {
    $rows = @(Read-ForwardsTable)
    # The program was held up, or could not read the tables, and cannot tell a silence from its own.
    if ($null -ne $state.LastLook -and $Now - $state.LastLook -gt $heldUpSeconds) { foreach ($record in $known.Values) { Reset-ForwardsCount $record } }
    $state.LastLook = $Now
    $held = Get-ForwardsHolders $rows
    Update-ForwardsKnown $held $rows $Now

    $left = [Collections.Generic.List[string]]::new()
    foreach ($line in $Late) { $left.Add($line) }
    $silent = [Collections.Generic.List[object]]::new()
    foreach ($id in $held.Keys) {
        $record = $known[$id]
        $row = $null
        if ($null -ne $record.Connection) { $row = Find-ForwardsRow $rows $record.Connection }
        # One that waits for its first lookup is not known, so nothing is said of it.
        if (-not $record.Tried) { continue }
        if ($record.Other) {
            $why = 'a holder is not an sshd session'
        } elseif ($null -eq $row) {
            Reset-ForwardsCount $record
            $why = 'a session''s connection could not be matched'
        } elseif (-not (Update-ForwardsSilence $record $row)) {
            $why = 'a session''s received bytes could not be read'
        } else {
            if ($Now - $record.Since -ge $probeFromSeconds) { $silent.Add($record) }
            continue
        }
        foreach ($port in $record.Ports) { $left.Add("Left port ${port}: $why") }
    }

    # Ends come before this look's probe, so every probe counted was made at an earlier look. The last of them may have had
    # little time to be answered, since the wait after a slow look is short; the first has had 55 seconds.
    foreach ($record in $silent.ToArray()) {
        if ($Now - $record.Since -lt $endFromSeconds) { continue }
        if ($record.Probes -lt $probesNeeded) { continue }
        if ($Now - $record.FirstProbe -lt $firstProbeSeconds) { continue }
        $came = Stop-ForwardsSession $record $Now
        if ($came -ceq 'ended') { [void]$known.Remove($record.Id); [void]$silent.Remove($record) }
        if ($came -ceq 'failed') { foreach ($port in $record.Ports) { $left.Add("Left port ${port}: a dead session could not be ended") } }
    }

    # One probe at most, on the port with a silent holder that was probed longest ago. A look says of a port that it did
    # not probe nothing about who takes its probes.
    $undecided = [Collections.Generic.List[string]]::new()
    $ports = @($boardPorts | Where-Object { $port = $_; @($silent | Where-Object { $_.Ports -contains $port }).Count -gt 0 } | Sort-Object -Stable { if ($state.ProbedAt.ContainsKey($_)) { $state.ProbedAt[$_] } else { [double]::MinValue } })
    $isDue = $ports.Count -gt 0 -and ($null -eq $state.LastProbe -or (Get-ForwardsClock) - $state.LastProbe -ge $probeSpacingSeconds)
    foreach ($port in $ports) {
        $line = "Left port ${port}: which session took a probe could not be read"
        $answer = 'none'
        if ($isDue) { $answer = Invoke-ForwardsAsk $port $held; $isDue = $false }
        if ($answer -ceq 'unknown') { $left.Add($line) }
        if ($answer -ceq 'none') { $undecided.Add($line) }
    }
    Write-ForwardsLeft $left.ToArray() $undecided.ToArray()
}

Write-ForwardsLine ('Started: watches ports ' + ($boardPorts -join ' and '))
while ($true) {
    $began = Get-ForwardsClock
    # Each late look starts every count again, so two of them less than an end's 90 seconds apart mean that nothing can be
    # ended. That is said until 90 seconds pass without one.
    if ($null -ne $state.LastLate -and $began - $state.LastLate -ge $endFromSeconds) { $state.LastLate = $null; $state.HeldUp = $false }
    if ($null -ne $state.LastBegan -and $began - $state.LastBegan -gt $heldUpSeconds) {
        $state.HeldUp = $null -ne $state.LastLate
        $state.LastLate = $began
    }
    $late = @(if ($state.HeldUp) { 'Left every port: its looks often come more than ' + $heldUpSeconds + ' seconds apart' })
    $state.LastBegan = $began
    try {
        Invoke-ForwardsLook $began $late
    } catch {
        Write-ForwardsLeft ($late + @('Left every port: the look failed (' + $_.Exception.GetBaseException().GetType().Name + ')')) -Failed
    }
    Start-ForwardsWait ([Math]::Max(0.1, $lookSeconds - ((Get-ForwardsClock) - $began)))
}
