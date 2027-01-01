#Requires -Version 7
# The host side of D262 P2. Git Bash starts this file in a new PowerShell 7.
# When called by name, a new process likewise owns the reader of stdin. It ends
# with that process even if the command exits while the reader waits for a byte.
$ErrorActionPreference = 'Stop'
$raw = [Environment]::GetCommandLineArgs()
$fileIndex = -1
for ($n = 1; $n -lt $raw.Length - 1; $n++) {
    if ($raw[$n] -imatch '^--?f(i(le?)?)?$') {
        if ([IO.Path]::GetFullPath($raw[$n + 1]) -ieq $PSCommandPath) { $fileIndex = $n + 1 }
        break
    }
    if ($raw[$n] -imatch '^--?c') { break }
}

function Exit-LineError([string]$Text, [int]$Code = 2) {
    [Console]::OpenStandardError().Write([Text.Encoding]::UTF8.GetBytes($Text + [char]10))
    exit $Code
}

if ($fileIndex -lt 0) {
    # As with agentspace-touch, rejoin a comma list. Naming the pipeline
    # variable literally causes -File to consume stdin before the script runs.
    $words = @($args | ForEach-Object { if ($_ -is [array]) { $_ -join ',' } else { [string]$_ } })
    $shell = Join-Path $PSHOME $(if ($IsWindows) { 'pwsh.exe' } else { 'pwsh' })
    $PSNativeCommandArgumentPassing = 'Standard'
    $PSNativeCommandUseErrorActionPreference = $false
    try {
        if ($MyInvocation.ExpectingInput -and $words[0] -ceq 'ssh') {
            $piped = Get-Variable -Name input -ValueOnly
            $piped | & $shell -NoProfile -NonInteractive -File $PSCommandPath @words
        } else {
            & $shell -NoProfile -NonInteractive -File $PSCommandPath @words
        }
    } catch {
        Exit-LineError 'agentspace: The request is too large.'
    }
    exit $LASTEXITCODE
}

# Tests point this copy at a private loopback listener.
$port = 53148
$testPort = [Environment]::GetEnvironmentVariable('AGENTSPACE_LINE_PORT')
if ($testPort) {
    if ($testPort -cnotmatch '\A[0-9]{1,5}\z' -or -not [int]::TryParse($testPort, [ref]$port) -or $port -lt 1 -or $port -gt 65535) {
        Exit-LineError 'agentspace: Invalid test port.'
    }
}

# -File splits arguments such as -name:value. Its original words are intact here.
$words = @($raw | Select-Object -Skip ($fileIndex + 1))
$ssh = $words.Count -gt 0 -and $words[0].Equals('ssh') -and
    ($words.Count -eq 1 -or -not ($words[1].Equals('-h') -or $words[1].Equals('--help')))
$plan = [byte[]]::new(0)
if ($ssh) {
    $command = ($words | Select-Object -Skip 2) -join ' '
    if ([string]::IsNullOrWhiteSpace($words[1]) -or [string]::IsNullOrWhiteSpace($command)) {
        Exit-LineError 'Usage: agentspace ssh <hostname> <command>'
    }
    $request = [ordered]@{ v = 1; ssh = [ordered]@{ host = $words[1]; command = $command } }
} else {
    $arguments = [Collections.Generic.List[string]]::new()
    $path = $null
    for ($n = 0; $n -lt $words.Count; $n++) {
        $word = $words[$n]
        if ($word.Equals('--plan') -or $word.StartsWith('--plan=', [StringComparison]::Ordinal)) {
            $usage = 'agentspace: Give --plan once with a file.'
            if ($null -ne $path) { Exit-LineError $usage }
            if ($word.Equals('--plan')) {
                $n++
                if ($n -ge $words.Count -or $words[$n].StartsWith('--', [StringComparison]::Ordinal)) { Exit-LineError $usage }
                $path = $words[$n]
            } else {
                $path = $word.Substring(7)
            }
            if ($path.Length -eq 0) { Exit-LineError $usage }
            $arguments.Add('--plan')
            $arguments.Add('-')
        } else {
            $arguments.Add($word)
        }
    }
    if ($null -ne $path) {
        try {
            $file = Get-Item -LiteralPath $path -Force
            if ($file -isnot [IO.FileInfo] -or (-not $IsWindows -and $file.UnixStat.ItemType -ne 'File')) {
                throw 'Not a file'
            }
            $stream = [IO.File]::OpenRead($file.FullName)
            try {
                if (-not $stream.CanSeek) { throw 'Not a file' }
                $large = 'agentspace: The plan file is larger than 262144 bytes.'
                if ($stream.Length -gt 262144) { Exit-LineError $large }
                $plan = [byte[]]::new(262145)
                $count = $stream.ReadAtLeast($plan, $plan.Length, $false)
                if ($count -eq $plan.Length) { Exit-LineError $large }
                [Array]::Resize([ref]$plan, $count)
            } finally {
                $stream.Dispose()
            }
        } catch {
            Exit-LineError 'agentspace: The plan file could not be read.'
        }
    }
    $request = [ordered]@{ v = 1; args = $arguments.ToArray() }
}
$json = ConvertTo-Json -InputObject $request -Compress -Depth 4
$line = [Text.Encoding]::UTF8.GetBytes($json + [char]10)
if ($line.Length -gt 65536) { Exit-LineError 'agentspace: The request is too large.' }

# The two streams run independently. A runspace cannot keep up with binary
# frames in both directions, or interrupt a read of a quiet input pipe.
Add-Type -TypeDefinition @'
using System;
using System.Buffers.Binary;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;

public sealed class AgentspaceLine
{
    private const int Limit = 65536;
    private readonly byte[] header = new byte[5];
    private readonly byte[] payload = new byte[Limit];
    public bool Started { get; private set; }

    // A single clock bounds the whole opening exchange, including a split
    // header. After it, the keeper sends a heartbeat at least every 10 s.
    private static void Read(NetworkStream wire, Memory<byte> part, CancellationToken opening)
    {
        if (opening.CanBeCanceled)
            wire.ReadExactlyAsync(part, opening).AsTask().GetAwaiter().GetResult();
        else
            wire.ReadExactly(part.Span);
    }

    private (char kind, int size) Frame(NetworkStream wire, string allowed, CancellationToken opening)
    {
        Read(wire, header, opening);
        char kind = (char)header[0];
        uint size = BinaryPrimitives.ReadUInt32BigEndian(header.AsSpan(1));
        if (!allowed.Contains(kind) || size > Limit ||
            (kind == 'k' && size != 0) || (kind == 'x' && size != 4))
            throw new InvalidDataException();
        Read(wire, payload.AsMemory(0, (int)size), opening);
        return (kind, (int)size);
    }

    private static void SendInput(NetworkStream wire, Stream source)
    {
        var packet = new byte[5 + Limit];
        while (true)
        {
            int size;
            try { size = source.Read(packet, 5, Limit); }
            catch (IOException) { wire.Close(); return; }
            packet[0] = (byte)(size == 0 ? 'e' : 'i');
            BinaryPrimitives.WriteInt32BigEndian(packet.AsSpan(1), size);
            try { wire.Write(packet, 0, size + 5); }
            // A peer may already have sent its exit code. The reader decides.
            catch (IOException) { return; }
            catch (ObjectDisposedException) { return; }
            if (size == 0) return;
        }
    }

    [DllImport("kernel32.dll")]
    private static extern IntPtr GetStdHandle(int number);

    [DllImport("kernel32.dll")]
    private static extern bool WriteFile(IntPtr handle, byte[] data, int size, out int written, IntPtr overlapped);

    [DllImport("libc", EntryPoint = "write", SetLastError = true)]
    private static extern nint WriteUnix(int fd, ref byte first, nuint count);

    // Console's streams silently drop writes when a pipe closes. A local reader
    // that has finished is a reason to stop, independent of the laptop's health.
    private static bool Emit(bool error, byte[] bytes, int size)
    {
        if (size == 0) return true;
        try
        {
            if (!(error ? Console.IsErrorRedirected : Console.IsOutputRedirected))
                (error ? Console.OpenStandardError() : Console.OpenStandardOutput()).Write(bytes, 0, size);
            else if (OperatingSystem.IsWindows())
            {
                var pipe = GetStdHandle(error ? -12 : -11);
                if (!WriteFile(pipe, bytes, size, out int written, IntPtr.Zero) || written != size)
                    return false;
            }
            else
            {
                // Use the descriptor's current offset even for append and combined redirection.
                for (int offset = 0; offset < size;)
                {
                    nint n = WriteUnix(error ? 2 : 1, ref bytes[offset], (nuint)(size - offset));
                    if (n < 0 && Marshal.GetLastPInvokeError() == 4) continue; // EINTR
                    if (n <= 0) return false;
                    offset += (int)n;
                }
            }
        }
        catch (IOException) { return false; }
        return true;
    }

    public int Run(int port, byte[] line, byte[] plan, bool ssh)
    {
        using var client = new TcpClient(AddressFamily.InterNetwork) { NoDelay = true };
        using var deadline = new CancellationTokenSource(TimeSpan.FromSeconds(10));
        var opening = deadline.Token;
        client.ConnectAsync(IPAddress.Loopback, port, opening).AsTask().GetAwaiter().GetResult();
        var wire = client.GetStream();
        wire.ReadTimeout = 30000;
        wire.WriteAsync(line, opening).AsTask().GetAwaiter().GetResult();
        var answer = Frame(wire, "kro", opening);
        if (answer.kind != 'k')
        {
            // A refusal can span frames. Hold it until x so a cut gives only the local error.
            using var stdout = new MemoryStream();
            using var stderr = new MemoryStream();
            while (answer.kind != 'x')
            {
                if (stdout.Length + stderr.Length + answer.size > 1048576)
                    throw new InvalidDataException();
                (answer.kind == 'r' ? stderr : stdout).Write(payload, 0, answer.size);
                answer = Frame(wire, "rox", opening);
            }
            if (!Emit(false, stdout.GetBuffer(), (int)stdout.Length) ||
                !Emit(true, stderr.GetBuffer(), (int)stderr.Length))
                return OperatingSystem.IsWindows() ? 1 : 141;
            return BinaryPrimitives.ReadInt32BigEndian(payload);
        }

        // The keeper starts nothing before this empty input frame.
        wire.WriteAsync(new byte[] { (byte)'i', 0, 0, 0, 0 }, opening).AsTask().GetAwaiter().GetResult();
        Started = true;
        Stream source = ssh ? Console.OpenStandardInput() : new MemoryStream(plan);
        _ = Task.Run(() => SendInput(wire, source));
        while (true)
        {
            var (kind, size) = Frame(wire, "orkx", CancellationToken.None);
            if (kind == 'x') return BinaryPrimitives.ReadInt32BigEndian(payload);
            if (kind != 'k' && !Emit(kind == 'r', payload, size))
                return OperatingSystem.IsWindows() ? 1 : 141;
        }
    }
}
'@

$connection = [AgentspaceLine]::new()
try {
    $result = $connection.Run($port, $line, $plan, $ssh)
} catch {
    if (-not $connection.Started) {
        Exit-LineError 'agentspace: The laptop does not answer. Nothing was done. It may be asleep, or have no connection to this host yet: try again in a minute.' 69
    }
    $lost = 'agentspace: The connection to the laptop was lost before the answer was whole. '
    if ($ssh) { Exit-LineError ($lost + 'The command may have run, or may still run.') 75 }
    Exit-LineError ($lost + 'What you asked for may have been done: run "agentspace lease list --all" first.') 75
}
if ($result -lt 0 -or $result -gt 255) { exit 1 }
exit $result
