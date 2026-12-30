#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# The question `agentspace lease create` asks at a real Windows console, with no person (E1.20-T01-S08, #0685; D249 W6,
# W9), from lease-api.md, "Output". With the size or the platform left out and no yes, a create at a console says how it
# read the request and asks ` Continue? Y/n `; an empty line, `y` and `yes` in any case are a yes, and anything else and
# the end of the input are a no. With --quiet nothing is asked. Its form is test-project-create-console.ps1's:
#
# - The check starts a child pwsh with no window, which therefore has a console of its own. The child starts the program
#   under test with standard input and standard error that console's CONIN$ and CONOUT$, and standard output a pipe. It
#   waits for the screen to show the question, types with WriteConsoleInputW, reads the screen with
#   ReadConsoleOutputCharacterW, and writes what it found to a result file.
# - The child MUST type only into a console that it alone is attached to. Where another process shares it, the child
#   leaves it and makes its own.
# - Every wait has a bound. At a bound, only the processes this check started are ended, each by the object that started it.
# - The home's project is listed for linux/amd64 alone, with no host, so a yes makes an unsatisfiable lease, which needs no
#   CA, no host and no run.
#
# The cases, RC1 to RC7, each carry their plant tag; the `rq` plants are in conformance/lease-cli/plants/README.md, "The
# v1.20 request reading plants". Off Windows the file is SKIPPED, as every console check is.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-request-reading-console.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.
param([string]$ChildSpec = '')

$ErrorActionPreference = 'Stop'

$script:RqcQuestion = ' Continue? Y/n'

# The console calls the child makes.
$script:RqcNative = @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;

public static class RqcConsole
{
    [StructLayout(LayoutKind.Sequential)]
    public struct Coord { public short X; public short Y; }

    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public short Left; public short Top; public short Right; public short Bottom; }

    [StructLayout(LayoutKind.Sequential)]
    public struct BufferInfo { public Coord Size; public Coord Cursor; public ushort Attributes; public Rect Window; public Coord Maximum; }

    [StructLayout(LayoutKind.Sequential)]
    public struct SecurityAttributes { public int Length; public IntPtr Descriptor; public int InheritHandle; }

    // An INPUT_RECORD that holds a KEY_EVENT_RECORD: 20 bytes.
    [StructLayout(LayoutKind.Explicit, CharSet = CharSet.Unicode)]
    public struct KeyRecord
    {
        [FieldOffset(0)] public ushort EventType;
        [FieldOffset(4)] public int KeyDown;
        [FieldOffset(8)] public ushort RepeatCount;
        [FieldOffset(10)] public ushort VirtualKeyCode;
        [FieldOffset(12)] public ushort VirtualScanCode;
        [FieldOffset(14)] public char UnicodeChar;
        [FieldOffset(16)] public uint ControlKeyState;
    }

    [DllImport("kernel32.dll", SetLastError = true)] static extern bool FreeConsole();
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool AllocConsole();
    [DllImport("kernel32.dll", SetLastError = true)] static extern uint GetConsoleProcessList([Out] uint[] processes, uint count);
    [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr GetConsoleWindow();
    [DllImport("user32.dll", SetLastError = true)] static extern bool ShowWindow(IntPtr window, int command);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr CreateFileW(string name, uint access, uint share, ref SecurityAttributes attributes, uint disposition, uint flags, IntPtr template);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool SetStdHandle(int which, IntPtr handle);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool GetConsoleMode(IntPtr handle, out uint mode);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool GetConsoleScreenBufferInfo(IntPtr handle, out BufferInfo info);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool ReadConsoleOutputCharacterW(IntPtr handle, [Out] char[] characters, uint length, Coord at, out uint read);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool WriteConsoleInputW(IntPtr handle, KeyRecord[] records, uint length, out uint written);

    static IntPtr input;
    static IntPtr output;

    static void Check(bool ok, string what)
    {
        if (!ok) { int error = Marshal.GetLastWin32Error(); throw new Win32Exception(error, what + " failed with " + error); }
    }

    static IntPtr Device(string name)
    {
        var attributes = new SecurityAttributes();
        attributes.Length = Marshal.SizeOf(typeof(SecurityAttributes));
        attributes.InheritHandle = 1;
        IntPtr handle = CreateFileW(name, 0xC0000000u, 3u, ref attributes, 3u, 0u, IntPtr.Zero);
        Check(handle != new IntPtr(-1), "CreateFileW of " + name);
        return handle;
    }

    // Gives this process a console of its own, and makes that console its standard input and standard error, which a
    // program it then starts receives.
    public static void Open()
    {
        var processes = new uint[16];
        if (GetConsoleProcessList(processes, 16u) != 1u)
        {
            FreeConsole();
            Check(AllocConsole(), "AllocConsole");
            IntPtr window = GetConsoleWindow();
            if (window != IntPtr.Zero) { ShowWindow(window, 0); }
        }
        input = Device("CONIN$");
        output = Device("CONOUT$");
        Check(SetStdHandle(-10, input), "SetStdHandle of standard input");
        Check(SetStdHandle(-12, output), "SetStdHandle of standard error");
    }

    // Every row down to the cursor's, joined with nothing between, so that a line the console wrapped is whole.
    public static string Screen()
    {
        BufferInfo info;
        Check(GetConsoleScreenBufferInfo(output, out info), "GetConsoleScreenBufferInfo");
        var row = new char[info.Size.X];
        var text = new StringBuilder();
        for (short y = 0; y <= info.Cursor.Y; y++)
        {
            uint read;
            var at = new Coord();
            at.Y = y;
            Check(ReadConsoleOutputCharacterW(output, row, (uint)row.Length, at, out read), "ReadConsoleOutputCharacterW");
            text.Append(row, 0, (int)read);
        }
        return text.ToString();
    }

    // A key down and a key up for each character.
    public static KeyRecord[] Keys(string text)
    {
        var records = new KeyRecord[text.Length * 2];
        for (int i = 0; i < records.Length; i++)
        {
            char c = text[i / 2];
            records[i].EventType = 1;
            records[i].KeyDown = (i % 2 == 0) ? 1 : 0;
            records[i].RepeatCount = 1;
            records[i].VirtualKeyCode = (ushort)(c == '\r' ? 0x0D : 0);
            records[i].UnicodeChar = c;
        }
        return records;
    }

    public static void Send(string text)
    {
        KeyRecord[] records = Keys(text);
        uint written;
        Check(WriteConsoleInputW(input, records, (uint)records.Length, out written) && written == records.Length, "WriteConsoleInputW");
    }
}
'@

# --- The child: the process that has the console -------------------------------------------------------------------

function Invoke-RqcChild {
  param([Parameter(Mandatory)][string]$SpecPath)
  $spec = [IO.File]::ReadAllText($SpecPath) | ConvertFrom-Json
  $found = [ordered]@{ stage = 'Opening the console'; error = ''; exit_code = $null; timed_out = $false; asked = $false; stdout = ''; screen = '' }
  $program = $null
  try {
    Add-Type -TypeDefinition $script:RqcNative
    [RqcConsole]::Open()
    $psi = [Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = [string]$spec.program
    foreach ($a in @($spec.arguments)) { $psi.ArgumentList.Add([string]$a) }
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = [bool]$spec.pipe_error
    $found['stage'] = 'Starting the program'
    $program = [Diagnostics.Process]::Start($psi)
    if ($spec.pipe_error) { $errors = $program.StandardError.ReadToEndAsync() }
    $out = [IO.MemoryStream]::new()
    $copy = $program.StandardOutput.BaseStream.CopyToAsync($out)

    if ($spec.type) {
      $found['stage'] = 'Waiting for the question'
      $watch = [Diagnostics.Stopwatch]::StartNew()
      while ($watch.Elapsed.TotalSeconds -lt 45) {
        if ([RqcConsole]::Screen().Contains($script:RqcQuestion)) { $found['asked'] = $true; break }
        if ($program.HasExited) { break }
        Start-Sleep -Milliseconds 200
      }
      if ($found['asked']) {
        Start-Sleep -Milliseconds 500
        [RqcConsole]::Send([string]$spec.answer + "`r")
      }
    }

    $found['stage'] = 'Waiting for the program to end'
    if (-not $program.WaitForExit(45000)) {
      $found['timed_out'] = $true
      $program.Kill($true)  # Only the program this child started, held by its object, and its children.
      [void]$program.WaitForExit(10000)
    }
    if ($program.HasExited) { $found['exit_code'] = $program.ExitCode }
    [void]$copy.Wait(10000)
    $found['stdout'] = [Text.UTF8Encoding]::new($false).GetString($out.ToArray())
    $found['screen'] = [RqcConsole]::Screen()
    if ($spec.pipe_error -and $errors.Wait(10000)) { $found['screen'] = [string]$found['screen'] + $errors.Result }
    if (([string]$found['screen']).Contains($script:RqcQuestion)) { $found['asked'] = $true }
    $found['stage'] = 'Done'
  } catch {
    $found['error'] = $_.Exception.Message
  } finally {
    if ($program -and -not $program.HasExited) { try { $program.Kill($true) } catch { } }
    [IO.File]::WriteAllText([string]$spec.result, ($found | ConvertTo-Json -Compress))
  }
}

if ($ChildSpec) { Invoke-RqcChild -SpecPath $ChildSpec; exit 0 }

# --- The check ------------------------------------------------------------------------------------------------------

. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
Assert-ConformanceCanRun

$script:RqcProject = 'rqcase'

# Runs `agentspace lease create` at a console in a child, types $Answer and Enter once the question shows (nothing when
# $Type is false), and returns what the child found, or $null with the reason added to $Problems.
function Invoke-RqcAtConsole {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][AllowEmptyCollection()][string[]]$Extra, [bool]$Type = $true, [bool]$PipeError = $false, [AllowEmptyString()][string]$Answer = '', [Parameter(Mandatory)][AllowEmptyCollection()][System.Collections.Generic.List[string]]$Problems)
  $dir = Join-Path $Lab.Root 'console'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $Lab -Path $dir) | Out-Null
  $specPath = Join-Path $dir 'spec.json'
  $resultPath = Join-Path $dir 'result.json'
  $program = Get-ConformanceProgram -Variable 'AGENTSPACE_CMD'
  $line = Get-ConformanceLeaseArguments -ConformanceHome $Lab -Arguments (@('lease', 'create', '--project', $script:RqcProject) + $Extra)
  Write-PvText -Lab $Lab -Path $specPath -Text ([ordered]@{
      program = $program; arguments = $line
      type = $Type; answer = $Answer; result = $resultPath; pipe_error = $PipeError
    } | ConvertTo-Json -Compress)

  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $Lab -Override @{
    AGENTSPACE_PROVISION_CMD = Initialize-ConformanceTripwire -ConformanceHome $Lab
    AGENTSPACE_SSH_CMD       = Get-ConformanceDefaultSsh -ConformanceHome $Lab
    AGENTSPACE_AWS_CMD       = Get-ConformanceDefaultAws -ConformanceHome $Lab
  }
  $psi = [Diagnostics.ProcessStartInfo]::new()
  $psi.FileName = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
  foreach ($a in @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath, '-ChildSpec', $specPath)) { $psi.ArgumentList.Add($a) }
  $psi.UseShellExecute = $false
  # With no shell, this gives the child a console of its own that has no window.
  $psi.CreateNoWindow = $true
  $psi.RedirectStandardInput = $true
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  foreach ($name in $childEnv.Keys) {
    if ($null -eq $childEnv[$name]) { [void]$psi.Environment.Remove($name) } else { $psi.Environment[$name] = [string]$childEnv[$name] }
  }
  $p = [Diagnostics.Process]::Start($psi)
  $p.StandardInput.Close()
  $null = $p.StandardOutput.ReadToEndAsync()
  $err = $p.StandardError.ReadToEndAsync()
  if (-not $p.WaitForExit(150000)) {
    try { $p.Kill($true) } catch { }  # Only the child started above, held by $p, and what it started.
    [void]$p.WaitForExit(10000)
    $Problems.Add('The child did not end within 150 seconds, and was ended with what it started')
  }
  if (-not (Test-Path -LiteralPath $resultPath -PathType Leaf)) {
    $said = if ($err.Wait(10000)) { (ConvertTo-ConformanceMasked $err.Result) -replace '\s+', ' ' } else { '' }
    if ($said.Length -gt 600) { $said = $said.Substring(0, 600) }
    $Problems.Add("The child wrote no result: $said")
    return $null
  }
  return ([IO.File]::ReadAllText($resultPath) | ConvertFrom-Json -AsHashtable)
}

# What the child saw last, masked, for a reason.
function Get-RqcSeen {
  param([Parameter(Mandatory)]$Found)
  $screen = ((ConvertTo-ConformanceMasked ([string]$Found['screen'])) -replace '\s+', ' ').Trim()
  if ($screen.Length -gt 700) { $screen = '...' + $screen.Substring($screen.Length - 700) }
  return "The child's stage was '$($Found['stage'])', the exit code '$($Found['exit_code'])', asked '$($Found['asked'])', the error '$(ConvertTo-ConformanceMasked ([string]$Found['error']))', and the screen: '$screen'"
}

# One case: a create at a console. $Make says whether the answer is a yes. $Line is the line as lease-api.md gives it,
# and $Size the lease's size when one is made. With $Asks false the question MUST NOT show, and nothing is typed.
function Test-RqcCase {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][AllowEmptyCollection()][string[]]$Extra, [AllowEmptyString()][string]$Answer = '',
    [Parameter(Mandatory)][bool]$Make, [Parameter(Mandatory)][string]$Line, [string]$Size = '', [string]$Missing = '', [string]$First = '', [bool]$Asks = $true, [bool]$PipeError = $false)
  $sub = @{ Extra = $Extra; Answer = $Answer; Make = $Make; Line = $Line; Size = $Size; Missing = $Missing; First = $First; Asks = $Asks; PipeError = $PipeError }
  Use-PvLab -NoCa -Name $Name -Body {
    param($lab)
    Set-ConformanceListedElsewhere -ConformanceHome $lab -Name $script:RqcProject
    $p = [System.Collections.Generic.List[string]]::new()
    if (Test-ConformanceHostFlag -ConformanceHome $lab) {
      $hostname = if ($sub.Extra -contains 'windows/amd64') { 'gpu-desktop' } else { 'architect' }
      $sub.Line += " Host $hostname of $script:RqcProject is new, and is made for this lease."
    }
    $found = Invoke-RqcAtConsole -Lab $lab -Extra $sub.Extra -Type $sub.Asks -Answer $sub.Answer -PipeError $sub.PipeError -Problems $p
    if ($null -eq $found) { return , $p }
    if ($found['error']) { $p.Add('The child failed') }
    if ($found['timed_out']) { $p.Add('The program did not end within 45 seconds') }
    $screen = [string]$found['screen']
    if ($sub.Asks) {
      if (-not $screen.Contains("$($sub.Line)$($script:RqcQuestion)")) { $p.Add('The screen did not show the line with the question after it') }
    } elseif ($found['asked']) { $p.Add('A question was asked') }
    $records = Get-PvRecordCount -Lab $lab
    $stdout = [string]$found['stdout']
    if ($sub.Make) {
      if ($found['exit_code'] -ne 0) { $p.Add("The exit code is '$($found['exit_code'])', not 0") }
      if (-not (Test-ConformanceOneLine $stdout)) { $p.Add('Stdout is not one line ending in one line feed') }
      else {
        $doc = ConvertFrom-ConformanceJson $stdout.TrimEnd("`n")
        if ($doc -isnot [hashtable] -or $doc['size'] -cne $sub.Size) { $p.Add("The lease is not at size $($sub.Size)") }
      }
      if ($records -ne 1) { $p.Add("The lease state file holds $records records, not 1") }
      if ($screen.Contains('No lease was made')) { $p.Add('The screen says that no lease was made') }
    } else {
      if ($found['exit_code'] -ne 2) { $p.Add("The exit code is '$($found['exit_code'])', not 2") }
      if ($stdout -cne '') { $p.Add("Stdout holds $($stdout.Length) characters") }
      if ($records -ne 0) { $p.Add("The lease state file holds $records records, not 0") }
      $message = "$($sub.First) $($sub.Line) It names $($sub.Missing): name what it needs, or add --yes to take it as parsed. Run 'agentspace lease create --help'."
      $field = if ($sub.Missing -ceq 'no --size') { 'size' } else { 'platform' }
      $want = '{"code":"usage","message":' + (ConvertTo-Json -InputObject $message -Compress) + ',"field":"' + $field + '"}'
      if (-not $screen.Contains($want)) { $p.Add('The screen does not hold the error document, byte for byte') }
    }
    if ($p.Count -gt 0) { $p.Add((Get-RqcSeen -Found $found)) }
    return , $p
  }
}

$sec = 'lease-api.md#output; D249 W6, W9'
$both = 'That request is parsed as CPU: 2, mem: 4 GiB, OS: linux, arch: arm64, GPU: none.'
$winLine = "That request is parsed as CPU: 8, mem: $script:ConformanceWindowsLeastGib GiB, OS: windows, arch: amd64, GPU: none."
$none = 'no --platform and no --size'
$answered = 'No lease was made, as you answered.'

Test-RqcCase -Name "RC1 ($sec): At a console, with no size or platform, the line ends in the question, and Enter alone makes the lease at xs (plants rq24-never-asks-at-console, rd1-linux-default-m)" -Extra @() -Answer '' -Make $true -Line $both -Size 'xs'
Test-RqcCase -Name "RC2 ($sec): y is a yes, and with --platform windows/amd64 the lease is made at l (plants rq24-never-asks-at-console, ws3-win-default-size-m)" -Extra @('--platform', 'windows/amd64') -Answer 'y' -Make $true -Line $winLine -Size 'l'
Test-RqcCase -Name "RC3 ($sec): ' YES ' is a yes, in any case and trimmed (plant rq24-never-asks-at-console)" -Extra @() -Answer ' YES ' -Make $true -Line $both -Size 'xs'
Test-RqcCase -Name "RC4 ($sec): n is a no: no lease, exit 2, and the error says that it was answered (plants rq16-answer-any-yes, rq24-never-asks-at-console)" -Extra @() -Answer 'n' -Make $false -Line $both -Missing $none -First $answered
Test-RqcCase -Name "RC5 ($sec): yess is neither y nor yes, so it is a no (plants rq16-answer-any-yes, rq24-never-asks-at-console)" -Extra @('--size', 'xs') -Answer 'yess' -Make $false -Line $both -Missing 'no --platform' -First $answered
Test-RqcCase -Name "RC6 ($sec): The end of the input, Ctrl+Z and Enter, is a no, and the error starts on a line of its own (plant rq24-never-asks-at-console)" -Extra @() -Answer ([string][char]26) -Make $false -Line $both -Missing $none -First $answered
Test-RqcCase -Name "RC7 ($sec): With -q at a console nothing is asked: the error, whose message has the line, and no lease (plants rq12-quiet-is-a-yes, rq22-quiet-asks)" -Extra @('-q') -Make $false -Line $both -Missing $none -First 'No lease was made.' -Asks $false
Test-RqcCase -Name "RC8 ($sec): With stdin a console and stderr a pipe nobody can see a question, so nothing is asked: the error, and no lease (plant rq25-half-a-console)" -Extra @() -Make $false -Line $both -Missing $none -First 'No lease was made.' -Asks $false -PipeError $true

Exit-ConformanceRun
