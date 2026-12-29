#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# `agentspace project create` at a real Windows console, with a made-up token and no person (E1.13-T01-S06, #0510;
# D191 P6), from docs/lease-api.md, "agentspace project create", and docs/operator.md, "github-token" (D31). At a
# console, a project with no stored token has the installed operator's `github-token` run beside it, which prints the
# link, asks for the token and reads it.
#
# - The check starts a child pwsh with no window, which therefore has a console of its own. The child starts the
#   program under test with standard input and standard error that console's CONIN$ and CONOUT$, and standard output
#   a pipe. It waits for the screen to ask for the token, types with WriteConsoleInputW, reads the screen with
#   ReadConsoleOutputCharacterW, and writes what it found to a result file.
# - The child MUST type only into a console that it alone is attached to. Where another process shares it, the child
#   leaves it and makes its own.
# - The token is made up. The result file holds yes or no about it, never the token, and every text in it is
#   redacted.
# - The operator MUST be beside the program under test (the installed layout, or a target folder that holds both).
#   Without it, each case is SKIPPED. The operator's file is not opened.
# - Every wait has a bound. At a bound, only the processes this check started are ended.
#
# The cases: PC21, a token typed at the prompt is stored; PC22, Enter alone stores nothing. Each fails on the plant
# pc14-operator-stdout: what the operator prints goes to standard output, beside the document.
param([string]$ChildSpec = '')

$ErrorActionPreference = 'Stop'

# The made-up token, the marker a search looks for, and the line that asks for the token (operator.md).
$script:PccCore = '11S06CASEMARKER'
$script:PccToken = 'github_pat_' + $script:PccCore + ('x' * 24)
$script:PccPrompt = 'Then paste the token here and press Enter'

# The console calls the child makes.
$script:PccNative = @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;

public static class PccConsole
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

    public static bool EchoOn()
    {
        uint mode;
        Check(GetConsoleMode(input, out mode), "GetConsoleMode");
        return (mode & 4u) != 0u;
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

# Text with every token and the marker taken out.
function Get-PccRedacted {
  param([AllowNull()][AllowEmptyString()][string]$Text)
  return ((([string]$Text) -replace 'github_pat_[A-Za-z0-9_]*', '<token>').Replace($script:PccCore, '<token>'))
}

# --- The child: the process that has the console -------------------------------------------------------------------

function Invoke-PccChild {
  param([Parameter(Mandatory)][string]$SpecPath)
  $spec = [IO.File]::ReadAllText($SpecPath) | ConvertFrom-Json
  $found = [ordered]@{
    stage = 'Opening the console'; error = ''; exit_code = $null; timed_out = $false; prompt_seen = $false; echo_off = $false
    token_on_screen = $false; token_in_stdout = $false; stdout = ''; screen = ''
  }
  $program = $null
  try {
    Add-Type -TypeDefinition $script:PccNative
    [PccConsole]::Open()
    $psi = [Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = [string]$spec.program
    foreach ($a in @($spec.arguments)) { $psi.ArgumentList.Add([string]$a) }
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $found['stage'] = 'Starting the program'
    $program = [Diagnostics.Process]::Start($psi)
    $out = [IO.MemoryStream]::new()
    $copy = $program.StandardOutput.BaseStream.CopyToAsync($out)

    $found['stage'] = 'Waiting for the prompt'
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt 45) {
      if ([PccConsole]::Screen().Contains($script:PccPrompt)) { $found['prompt_seen'] = $true; break }
      if ($program.HasExited) { break }
      Start-Sleep -Milliseconds 200
    }
    if ($found['prompt_seen']) {
      # The operator turns the echo off after it asks, so the typing waits for that, bounded.
      for ($i = 0; $i -lt 50 -and [PccConsole]::EchoOn(); $i++) { Start-Sleep -Milliseconds 100 }
      $found['echo_off'] = -not [PccConsole]::EchoOn()
      Start-Sleep -Milliseconds 500
      $typed = if ($spec.type_token) { $script:PccToken } else { '' }
      [PccConsole]::Send($typed + "`r")
    }

    $found['stage'] = 'Waiting for the program to end'
    if (-not $program.WaitForExit(45000)) {
      $found['timed_out'] = $true
      $program.Kill($true)
      [void]$program.WaitForExit(10000)
    }
    if ($program.HasExited) { $found['exit_code'] = $program.ExitCode }
    [void]$copy.Wait(10000)
    $stdout = [Text.UTF8Encoding]::new($false).GetString($out.ToArray())
    $screen = [PccConsole]::Screen()
    $found['token_in_stdout'] = $stdout.Contains($script:PccCore)
    $found['token_on_screen'] = $screen.Contains($script:PccCore)
    $found['stdout'] = Get-PccRedacted $stdout
    $found['screen'] = Get-PccRedacted $screen
    $found['stage'] = 'Done'
  } catch {
    $found['error'] = Get-PccRedacted $_.Exception.Message
  } finally {
    if ($program -and -not $program.HasExited) { try { $program.Kill($true) } catch { } }
    [IO.File]::WriteAllText([string]$spec.result, ($found | ConvertTo-Json -Compress))
  }
}

if ($ChildSpec) { Invoke-PccChild -SpecPath $ChildSpec; exit 0 }

# --- The check ------------------------------------------------------------------------------------------------------

. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
Assert-ConformanceCanRun

# Runs `agentspace project create demo` at a console in a child, and returns what the child found, or $null with the
# reason added to $Problems.
function Invoke-PccAtConsole {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][bool]$TypeToken, [Parameter(Mandatory)][AllowEmptyCollection()][System.Collections.Generic.List[string]]$Problems)
  $dir = Join-Path $Lab.Root 'console'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $Lab -Path $dir) | Out-Null
  $specPath = Join-Path $dir 'spec.json'
  $resultPath = Join-Path $dir 'result.json'
  Write-PvText -Lab $Lab -Path $specPath -Text ([ordered]@{
      program = (Get-ConformanceProgram -Variable 'AGENTSPACE_CMD'); arguments = @('project', 'create', 'demo', '--repository', 'example/demo')
      type_token = $TypeToken; result = $resultPath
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
    try { $p.Kill($true) } catch { }
    [void]$p.WaitForExit(10000)
    $Problems.Add('The child did not end within 150 seconds, and was ended with what it started')
  }
  if (-not (Test-Path -LiteralPath $resultPath -PathType Leaf)) {
    $said = if ($err.Wait(10000)) { (ConvertTo-ConformanceMasked (Get-PccRedacted $err.Result)) -replace '\s+', ' ' } else { '' }
    if ($said.Length -gt 600) { $said = $said.Substring(0, 600) }
    $Problems.Add("The child wrote no result: $said")
    return $null
  }
  return ([IO.File]::ReadAllText($resultPath) | ConvertFrom-Json -AsHashtable)
}

# What the child saw last, masked, for a reason. The screen's runs of spaces are folded, and its end is kept.
function Get-PccSeen {
  param([Parameter(Mandatory)]$Found)
  $screen = ((ConvertTo-ConformanceMasked (Get-PccRedacted $Found['screen'])) -replace '\s+', ' ').Trim()
  if ($screen.Length -gt 900) { $screen = '...' + $screen.Substring($screen.Length - 900) }
  $why = ConvertTo-ConformanceMasked (Get-PccRedacted $Found['error'])
  return "The child's stage was '$($Found['stage'])', the exit code '$($Found['exit_code'])', prompt seen '$($Found['prompt_seen'])', echo off '$($Found['echo_off'])', the error '$why', and the screen: '$screen'"
}

# The problems with what every run at a console MUST show: it ended with exit 0, it asked for the token, the link was
# on the screen, no output holds the token, and stdout is the one document with the token's state given.
function Get-PccRunProblems {
  param([Parameter(Mandatory)]$Found, [Parameter(Mandatory)][ValidateSet('stored', 'missing')][string]$Token)
  $p = [System.Collections.Generic.List[string]]::new()
  if ($Found['error']) { $p.Add('The child failed') }
  if ($Found['timed_out']) { $p.Add('The program did not end within 45 seconds') }
  if ($Found['exit_code'] -ne 0) { $p.Add("The exit code is '$($Found['exit_code'])', not 0") }
  if (-not $Found['prompt_seen']) { $p.Add('The screen never asked for the token') }
  if (-not ([string]$Found['screen']).Contains('https://github.com/settings/personal-access-tokens/new?name=demo&')) { $p.Add('The link was not on the screen') }
  if ($Found['token_on_screen']) { $p.Add('The token was on the screen') }
  if ($Found['token_in_stdout']) { $p.Add('The token was in stdout') }
  $stdout = [string]$Found['stdout']
  if (-not (Test-ConformanceOneLine $stdout)) { $p.Add('Stdout is not one line ending in one line feed') }
  else {
    $line = $stdout.TrimEnd("`n")
    $doc = ConvertFrom-ConformanceJson $line
    if ($doc -isnot [hashtable]) { $p.Add('Stdout is not a JSON document') }
    else {
      if (-not (Test-ConformanceSchema -Json $line -Schema 'project-create.output.schema.json')) { $p.Add('The document does not validate against project-create.output.schema.json') }
      if ($doc['name'] -cne 'demo' -or $doc['created'] -ne $true -or $doc['repository'] -cne 'example/demo') { $p.Add('The document is not of demo, created, with example/demo') }
      if ($doc['github_token'] -cne $Token) { $p.Add("github_token is not '$Token'") }
    }
  }
  return , $p
}

# The number of files under the home's root that hold the marker, as UTF-8 or UTF-16LE.
function Get-PccMarkerFiles {
  param([Parameter(Mandatory)]$Lab)
  $latin = [Text.Encoding]::Latin1
  $forms = @(foreach ($encoding in @([Text.Encoding]::UTF8, [Text.Encoding]::Unicode)) { $latin.GetString($encoding.GetBytes($script:PccCore)) })
  $holding = 0
  foreach ($file in @(Get-ChildItem -LiteralPath (Assert-ConformancePath -ConformanceHome $Lab -Path $Lab.Root) -Recurse -Force -File)) {
    if (Test-ConformanceHomeLockFile -Path $file.FullName) { continue }
    try { $text = $latin.GetString([IO.File]::ReadAllBytes($file.FullName)) }
    catch [IO.FileNotFoundException], [IO.DirectoryNotFoundException] { continue }
    catch { throw 'A file of the home could not be read, so nothing shows what it holds' }
    if ($text.Contains($forms[0]) -or $text.Contains($forms[1])) { $holding++ }
  }
  return $holding
}

$sec = 'lease-api.md#agentspace-project-create; operator.md#github-token'
$pc21 = "PC21 ($sec): At a real console, the link is shown, a token typed at the prompt is stored and never shown, the document says stored, and a later run with no console says stored (plant pc14-operator-stdout)"
$pc22 = "PC22 ($sec): At a real console, Enter alone at the prompt stores nothing, and the command succeeds with missing and its one line (plant pc14-operator-stdout)"

$program = Get-ConformanceProgram -Variable 'AGENTSPACE_CMD'
if (-not $program -or -not (Test-Path -LiteralPath (Join-Path (Split-Path -Parent ([IO.Path]::GetFullPath($program))) 'agentspace-operator.exe') -PathType Leaf)) {
  foreach ($name in $pc21, $pc22) {
    Write-ConformanceResult -Name $name -Status SKIPPED -Reason 'agentspace-operator.exe is not beside the program under test, so there is nothing for it to run at the console'
  }
  Exit-ConformanceRun
}

Use-PvLab -NoCa -Name $pc21 -Body {
  param($lab)
  $p = [System.Collections.Generic.List[string]]::new()
  $found = Invoke-PccAtConsole -Lab $lab -TypeToken $true -Problems $p
  if ($null -eq $found) { return , $p }
  foreach ($x in (Get-PccRunProblems -Found $found -Token 'stored')) { $p.Add($x) }
  if (([string]$found['screen']).Contains('agentspace project create: The GitHub token of demo')) { $p.Add('The line for a missing token was written') }
  $file = Join-Path $lab.UserProfile '.agentspace\github\demo.json'
  if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { $p.Add('There is no token file') }
  $holding = Get-PccMarkerFiles -Lab $lab
  if ($holding -ne 0) { $p.Add("$holding file(s) of the home hold the token in the clear") }
  if ($p.Count -gt 0) { $p.Add((Get-PccSeen -Found $found)); return , $p }

  # The operator's own reader accepts the file it wrote: a run with no console finds the token stored.
  $r = Invoke-AgentspaceCli -ConformanceHome $lab -Arguments @('project', 'create', 'demo')
  if ($r.ExitCode -ne 0) { $p.Add("The later run exited $($r.ExitCode), not 0") }
  if ($r.StderrBytes.Length -ne 0) { $p.Add("The later run's stderr holds $($r.StderrBytes.Length) bytes") }
  if ($r.Json -isnot [hashtable] -or $r.Json['github_token'] -cne 'stored' -or $r.Json['created'] -ne $false) { $p.Add('The later run does not say stored and created false') }
  if (([string]$r.Stdout + [string]$r.Stderr).Contains($script:PccCore)) { $p.Add('The later run wrote the token') }
  return , $p
}

Use-PvLab -NoCa -Name $pc22 -Body {
  param($lab)
  $p = [System.Collections.Generic.List[string]]::new()
  $found = Invoke-PccAtConsole -Lab $lab -TypeToken $false -Problems $p
  if ($null -eq $found) { return , $p }
  foreach ($x in (Get-PccRunProblems -Found $found -Token 'missing')) { $p.Add($x) }
  $line = "agentspace project create: The GitHub token of demo is not stored. A lease works without it; gh and git over https on the project's hosts wait for it. To store it, a person runs this at a console: agentspace-operator github-token -Project demo"
  if (-not ([string]$found['screen']).Contains($line)) { $p.Add('The line for a missing token is not on the screen') }
  if (Test-Path -LiteralPath (Join-Path $lab.UserProfile '.agentspace\github\demo.json')) { $p.Add('A token file was made') }
  if ($p.Count -gt 0) { $p.Add((Get-PccSeen -Found $found)) }
  return , $p
}

Exit-ConformanceRun
