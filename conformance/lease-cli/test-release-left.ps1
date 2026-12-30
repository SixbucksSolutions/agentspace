#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check (E1.20-T01-S07, #0684, carrying #0677; D252 A15): what `agentspace lease release` says of a process that it leaves
# running below one of the lease's connections. It is release.log's alone, as ` left=<n>` before the look at the line's end, and no lease answer
# changes (docs/driver.md, "The count" and "Where the count is logged"; docs/state.md, "The release log").
#
# EXPECTED TO FAIL against the programs of any release before v1.20, whose line never says what is left. A v1.20 build MUST pass it.
#
# - Each of the two cases makes a ready lease with `create`, starts a stand-in client of its alias, an `ssh.exe <alias>` with one child
#   below it, a `helper.exe`, and releases the lease. In case L1 the child has taken the right to end it away from everybody, its own user
#   among them, so the release ends the client and leaves the child. In case L2 it has not, and the release ends both.
# - The stand-in is one small program, built once in the throwaway home with the .NET Framework's csc.exe, as
#   test-unmet-release-ends-connections.ps1 builds its own, and copied under the image file name each process needs. It is a windowed program
#   that shows no window, so that no console host stands below it and is counted beside it. csc.exe is looked up only under
#   %SystemRoot%\Microsoft.NET, and the check is SKIPPED when there is none.
# - A stand-in reads the files beside itself: `child.txt` names a program to start, and `deny.txt` tells it to deny its own end once `go.txt`
#   is there. It writes `self.txt`, its process ID and creation time, and `denied.txt`, and it ends by itself once `stop.txt` is there, or after
#   120 seconds.
# - The check holds each stand-in by a handle that it opens before the stand-in denies its end, with the ID and the creation time checked
#   together, and ends one that is still there by that handle, never by its number.
# - A user who holds the debug privilege can end the child all the same, and nothing is then left. Case L1 is SKIPPED there, with that reason.
# - Every reason is masked, and prints a count or a name, never an alias, an ID or a path.
#
# Plants (docs/conformance.md, "E1.20-T01-S07's cases and plants"): each result names the plant it MUST fail on, as (plant rl<n>-<name>), or says
# (no plant: <why>).
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-release-left.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')

Assert-ConformanceCanRun

$aLog = 'driver.md#where-the-count-is-logged'
$aCount = 'driver.md#the-count'
$aRelease = 'lease-api.md#agentspace-lease-release'
$utf8 = [Text.UTF8Encoding]::new($false)
$script:LrStands = [System.Collections.Generic.List[object]]::new()

$script:LrStubSource = @'
using System;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;

public static class LeftStub
{
    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool ConvertStringSecurityDescriptorToSecurityDescriptorW(string text, uint revision, out IntPtr descriptor, IntPtr size);

    [DllImport("advapi32.dll", SetLastError = true)]
    static extern bool SetKernelObjectSecurity(IntPtr handle, uint which, IntPtr descriptor);

    [DllImport("kernel32.dll")]
    static extern IntPtr GetCurrentProcess();

    // Everybody may read this process and wait on it, and nobody may end it. A handle opened before keeps its rights.
    const string NoEnd = "D:P(D;;0x0001;;;WD)(A;;0x101000;;;WD)";
    const uint Dacl = 4;

    static readonly Stopwatch life = Stopwatch.StartNew();
    static string dir;

    static string Beside(string name) { return Path.Combine(dir, name); }

    // Written under another name first, so that whoever sees the file reads it whole.
    static void WriteWhole(string name, string text)
    {
        File.WriteAllText(Beside(name + ".part"), text);
        File.Move(Beside(name + ".part"), Beside(name));
    }

    static void WaitFor(string name)
    {
        while (!File.Exists(Beside(name)) && life.Elapsed < TimeSpan.FromSeconds(120)) Thread.Sleep(20);
    }

    static string DenyEnd()
    {
        IntPtr descriptor;
        if (!ConvertStringSecurityDescriptorToSecurityDescriptorW(NoEnd, 1, out descriptor, IntPtr.Zero)) return "failed";
        return SetKernelObjectSecurity(GetCurrentProcess(), Dacl, descriptor) ? "denied" : "failed";
    }

    public static int Main()
    {
        Process me = Process.GetCurrentProcess();
        dir = Path.GetDirectoryName(me.MainModule.FileName);
        Process child = null;
        if (File.Exists(Beside("child.txt")))
        {
            ProcessStartInfo psi = new ProcessStartInfo(File.ReadAllText(Beside("child.txt")).Trim());
            psi.UseShellExecute = false;
            child = Process.Start(psi);
        }
        WriteWhole("self.txt", me.Id + " " + me.StartTime.ToFileTimeUtc());
        if (File.Exists(Beside("deny.txt")))
        {
            WaitFor("go.txt");
            WriteWhole("denied.txt", DenyEnd());
        }
        WaitFor("stop.txt");
        GC.KeepAlive(child);
        return 0;
    }
}
'@

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

// A process the check started, held by a handle that keeps its ID from being reused.
public sealed class LrHeld : IDisposable
{
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern IntPtr OpenProcess(uint access, bool inherit, int processId);

    [DllImport("kernel32.dll")]
    static extern bool CloseHandle(IntPtr handle);

    [DllImport("kernel32.dll")]
    static extern uint WaitForSingleObject(IntPtr handle, uint milliseconds);

    [DllImport("kernel32.dll")]
    static extern bool GetProcessTimes(IntPtr handle, out long creation, out long exit, out long kernel, out long user);

    [DllImport("kernel32.dll")]
    static extern bool TerminateProcess(IntPtr handle, uint code);

    const uint Terminate = 0x0001, Query = 0x1000, Synchronize = 0x00100000;

    IntPtr handle;

    LrHeld(IntPtr opened) { handle = opened; }

    // The process with this ID and this creation time, or null when there is none that this user may end.
    public static LrHeld Open(int processId, long start)
    {
        IntPtr opened = OpenProcess(Terminate | Query | Synchronize, false, processId);
        if (opened == IntPtr.Zero) return null;
        long creation, exit, kernel, user;
        if (GetProcessTimes(opened, out creation, out exit, out kernel, out user) && creation == start) return new LrHeld(opened);
        CloseHandle(opened);
        return null;
    }

    // Whether this user may open the process to end it now. It ends nothing.
    public static bool CanEnd(int processId)
    {
        IntPtr opened = OpenProcess(Terminate, false, processId);
        if (opened == IntPtr.Zero) return false;
        CloseHandle(opened);
        return true;
    }

    // Whether it has ended within this time.
    public bool EndsWithin(uint milliseconds) { return WaitForSingleObject(handle, milliseconds) == 0; }

    // Ends it, by the handle.
    public void End() { TerminateProcess(handle, 1); }

    public void Dispose()
    {
        if (handle != IntPtr.Zero) CloseHandle(handle);
        handle = IntPtr.Zero;
    }
}
'@

function Find-LrCsc {
  if (-not $env:SystemRoot) { return $null }
  foreach ($f in 'Framework64', 'Framework') {
    $p = Join-Path $env:SystemRoot "Microsoft.NET\$f\v4.0.30319\csc.exe"
    if (Test-Path -LiteralPath $p -PathType Leaf) { return $p }
  }
  return $null
}

# Builds the stand-in program in the throwaway home, within 120 seconds. Returns its path, or $null when it did not build.
function New-LrProgram {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Csc)
  $src = Join-Path $Lab.Root 'leftbuild\LeftStub.cs'
  $exe = Join-Path $Lab.Root 'leftbuild\left.exe'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $Lab -Path (Split-Path -Parent $src)) | Out-Null
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $Lab -Path $src), $script:LrStubSource, $utf8)
  $psi = [Diagnostics.ProcessStartInfo]::new($Csc)
  foreach ($a in '/nologo', '/target:winexe', ('/out:' + (Assert-ConformancePath -ConformanceHome $Lab -Path $exe)), $src) { $psi.ArgumentList.Add($a) }
  $psi.UseShellExecute = $false
  $psi.CreateNoWindow = $true
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  $proc = [Diagnostics.Process]::Start($psi)
  try {
    $null = $proc.StandardOutput.ReadToEndAsync()
    $null = $proc.StandardError.ReadToEndAsync()
    if (-not $proc.WaitForExit(120000)) { try { $proc.Kill($true) } catch { $null = $_ }; return $null }
    if ($proc.ExitCode -ne 0) { return $null }
  } finally { $proc.Dispose() }
  if (Test-Path -LiteralPath $exe -PathType Leaf) { return $exe }
  return $null
}

function Write-LrFile($Lab, [string]$Path, [string]$Text) {
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $Lab -Path $Path), $Text, $utf8)
}

# Waits, for at most 30 seconds, for a file a stand-in writes, and returns its text, or '' when it never came.
function Wait-LrText([string]$Path) {
  $until = [DateTime]::UtcNow.AddSeconds(30)
  while (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
    if ([DateTime]::UtcNow -gt $until) { return '' }
    Start-Sleep -Milliseconds 25
  }
  ([IO.File]::ReadAllText($Path)).Trim()
}

# A stand-in's folder, holding the program under its image file name, and the program it starts, when it starts one.
function New-LrStand {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Program, [Parameter(Mandatory)][string]$Case, [Parameter(Mandatory)][string]$Image, $Child, [switch]$Deny)
  $dir = Join-Path $Lab.Root "left\$Case\$([IO.Path]::GetFileNameWithoutExtension($Image))"
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $Lab -Path $dir) | Out-Null
  $exe = Join-Path $dir $Image
  Copy-Item -LiteralPath $Program -Destination (Assert-ConformancePath -ConformanceHome $Lab -Path $exe) -Force
  if ($Child) { Write-LrFile $Lab (Join-Path $dir 'child.txt') $Child.Exe }
  if ($Deny) { Write-LrFile $Lab (Join-Path $dir 'deny.txt') '' }
  $stand = [pscustomobject]@{ Dir = $dir; Exe = $exe; ProcessId = 0; Start = [long]0; Held = $null }
  $script:LrStands.Add($stand)
  $stand
}

# Reads a stand-in's own record and holds its process. Returns whether it did.
function Test-LrHeld($Stand) {
  $parts = (Wait-LrText (Join-Path $Stand.Dir 'self.txt')) -split ' '
  if ($parts.Count -ne 2) { return $false }
  $Stand.ProcessId = [int]$parts[0]
  $Stand.Start = [long]$parts[1]
  $Stand.Held = [LrHeld]::Open($Stand.ProcessId, $Stand.Start)
  $null -ne $Stand.Held
}

# Whether the process of a stand-in's record runs, found anew by its ID and creation time together.
function Test-LrRuns($Stand) {
  $p = $null
  try { $p = [Diagnostics.Process]::GetProcessById($Stand.ProcessId) } catch { return $false }
  try { return ((-not $p.HasExited) -and $p.StartTime.ToFileTimeUtc() -eq $Stand.Start) } catch { return $false } finally { $p.Dispose() }
}

# Starts `ssh.exe <alias>` with the child below it, in the harness's environment for the throwaway home, and holds both.
function Start-LrClient {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Client, [Parameter(Mandatory)]$Child, [Parameter(Mandatory)][string]$Alias)
  $psi = [Diagnostics.ProcessStartInfo]::new($Client.Exe)
  $psi.ArgumentList.Add($Alias)
  $psi.UseShellExecute = $false
  $psi.WorkingDirectory = $Client.Dir
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $Lab
  foreach ($n in $childEnv.Keys) {
    if ($null -eq $childEnv[$n]) { [void]$psi.Environment.Remove([string]$n) } else { $psi.Environment[[string]$n] = [string]$childEnv[$n] }
  }
  $proc = [Diagnostics.Process]::Start($psi)
  $proc.Dispose()
  (Test-LrHeld $Client) -and (Test-LrHeld $Child)
}

# A ready lease of a project of its own, made by a create that names its size and its platform. Returns Id, Alias, Doc and Run, Id being ''
# when the create gave none.
function New-LrLease {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Project)
  [void](Add-ConformanceReadyHost -ConformanceHome $Lab -Project $Project)
  $run = Invoke-CcLease -Lab $Lab -Arguments @('create', '--project', $Project, '--platform', 'linux/arm64', '--size', 'm')
  $doc = ConvertFrom-CcJson $run.Stdout
  if (-not ((Test-CcSuccess $run) -and $doc -and $doc['state'] -ceq 'ready')) { return [pscustomobject]@{ Id = ''; Alias = ''; Doc = $null; Run = $run } }
  [pscustomobject]@{ Id = [string]$doc['id']; Alias = [string]$doc['ssh']['host_alias']; Doc = $doc; Run = $run }
}

# The problem with a release that MUST succeed as it always did: exit 0, nothing on stderr, and the document that `create` printed, now
# released, with no way in and no expiry. $null when there is none.
function Get-LrAnswerProblem($Run, $Created) {
  if (-not (Test-CcSuccess $Run)) { return "The release did not succeed as the contract says: $(Format-CcRun $Run)" }
  $doc = ConvertFrom-CcJson $Run.Stdout
  if ([string]$doc['released_at'] -cnotmatch '\A\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z\z') { return 'The document has no released_at that is a time.' }
  [void]$doc.Remove('released_at')
  $want = @{}
  foreach ($k in $Created.Keys) { if ($k -notin 'ssh', 'expires_at') { $want[$k] = $Created[$k] } }
  $want['state'] = 'released'
  if ((ConvertTo-CcCanonical $doc) -cne (ConvertTo-CcCanonical $want)) { return 'The document is not the lease as it was made, now released.' }
  $null
}

# The problem with the lines of release.log that name the lease: exactly one, whose text is `Ended 1 of the lease's connections.`, then $Left, then
# the look, a file time, the last thing on the line. $null when there is none. The reason shows the text as read, which holds counts and a time.
function Get-LrLineProblem($Lab, [string]$Id, [string]$Left) {
  $path = Join-Path $Lab.StateDir 'release.log'
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return 'release.log was not written.' }
  $text = $utf8.GetString([IO.File]::ReadAllBytes($path))
  $lines = @([regex]::Matches($text, '[^\n]*\n') | ForEach-Object Value | Where-Object { $_.Contains(" lease=$Id ") })
  if ($lines.Count -ne 1) { return "release.log has $($lines.Count) lines for the lease, not 1." }
  $m = [regex]::Match($lines[0], '\A\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z lease=' + [regex]::Escape($Id) + ' (.*)\n\z')
  if (-not $m.Success) { return 'The line is not a UTC time, the lease, a text and one line feed.' }
  $said = $m.Groups[1].Value
  if ($said -cmatch ('\AEnded 1 of the lease''s connections\.' + [regex]::Escape($Left) + ' last-look=[0-9]+\z')) { return $null }
  "The text is not `"Ended 1 of the lease's connections.$Left last-look=<a file time>`": it is `"$said`"."
}

$lab = New-ConformanceHome
$nameLeft = "${aLog}: L1 A release that ends a client and leaves its child running, which nobody may end, adds one line with left=1 between the text and last-look (plants rl1-left-unwritten, rl2-left-passed-over)"
$nameRuns = "${aCount}: L1 The client has ended, and the child that was counted still runs after the release (no plant: no plant of rl1 to rl3 changes what a release ends)"
$nameAnswer = "${aRelease}: L1 That release exits 0, prints the lease as it was made, now released, and writes nothing to stderr (no plant: no plant of rl1 to rl3 changes an answer)"
$nameGone = "${aCount}: L1 The child ends by itself once the check tells it to, and is gone (no plant: the check's own stand-in)"
$nameNone = "${aLog}: L2 A release that ends a client and its child adds one line with no left, as before v1.20 (plant rl3-zero-written)"
$nameEnded = "${aCount}: L2 The client and its child have both ended when the release has returned (no plant: no plant of rl1 to rl3 changes what a release ends)"
$nameAnswer2 = "${aRelease}: L2 That release exits 0, prints the lease as it was made, now released, and writes nothing to stderr (no plant: no plant of rl1 to rl3 changes an answer)"
$left = $nameLeft, $nameRuns, $nameAnswer, $nameGone
$none = $nameNone, $nameEnded, $nameAnswer2
try {
  $csc = Find-LrCsc
  $program = if ($csc) { New-LrProgram -Lab $lab -Csc $csc } else { $null }
  if (-not $lab.CaReady) {
    foreach ($n in $left + $none) { Write-ConformanceResult -Name $n -Status SKIPPED -Reason "No throwaway CA could be made: $($lab.CaReason)" }
  }
  elseif (-not $csc) {
    foreach ($n in $left + $none) { Write-ConformanceResult -Name $n -Status SKIPPED -Reason 'This Windows has no csc.exe of the .NET Framework, so there is no stand-in' }
  }
  elseif (-not $program) {
    foreach ($n in $left + $none) { Write-ConformanceResult -Name $n -Status FAIL -Reason 'Setup: csc.exe did not build the stand-in' }
  }
  else {
    # ---- L1: the child cannot be ended -----------------------------------------------------------------------------------------------------
    $child = New-LrStand -Lab $lab -Program $program -Case 'l1' -Image 'helper.exe' -Deny
    $client = New-LrStand -Lab $lab -Program $program -Case 'l1' -Image 'ssh.exe' -Child $child
    $lease = New-LrLease -Lab $lab -Project 'leftone'
    $setup = ''
    if (-not $lease.Id) { $setup = "Setup: create gave no ready lease: $(Format-CcRun $lease.Run)" }
    elseif (-not (Start-LrClient -Lab $lab -Client $client -Child $child -Alias $lease.Alias)) { $setup = 'Setup: the client and its child did not both start and record themselves' }
    else {
      Write-LrFile $lab (Join-Path $child.Dir 'go.txt') ''
      if ((Wait-LrText (Join-Path $child.Dir 'denied.txt')) -cne 'denied') { $setup = 'Setup: the child could not take the right to end it away' }
    }
    if ($setup) { foreach ($n in $left) { Write-ConformanceResult -Name $n -Status FAIL -Reason $setup } }
    elseif ([LrHeld]::CanEnd($child.ProcessId)) {
      foreach ($n in $left) { Write-ConformanceResult -Name $n -Status SKIPPED -Reason 'This user may end any process, by the debug privilege, so nothing can be left' }
    }
    else {
      $run = Invoke-CcLease -Lab $lab -Arguments @('release', $lease.Id)
      $runs = (-not $child.Held.EndsWithin(0)) -and (Test-LrRuns $child)
      Test-Cc $nameLeft {
        $p = Get-LrLineProblem $lab $lease.Id ' left=1'
        if ($p) { return $p }
        $true
      }
      Test-Cc $nameRuns {
        if (-not $client.Held.EndsWithin(0)) { return 'The client was still running when the release had returned.' }
        if (-not $runs) { return 'The child was not running when the release had returned.' }
        $true
      }
      Test-Cc $nameAnswer {
        $p = Get-LrAnswerProblem $run $lease.Doc
        if ($p) { return $p }
        $true
      }
      Write-LrFile $lab (Join-Path $child.Dir 'stop.txt') ''
      $endedAlone = $child.Held.EndsWithin(10000)
      Test-Cc $nameGone {
        if (-not $endedAlone) { return 'The child was still running 10 seconds after it was told to end.' }
        if (Test-LrRuns $child) { return 'A process with the child''s ID and creation time still runs.' }
        $true
      }
    }

    # ---- L2: the same client, and a child that can be ended ----------------------------------------------------------------------------------
    $child2 = New-LrStand -Lab $lab -Program $program -Case 'l2' -Image 'helper.exe'
    $client2 = New-LrStand -Lab $lab -Program $program -Case 'l2' -Image 'ssh.exe' -Child $child2
    $lease2 = New-LrLease -Lab $lab -Project 'lefttwo'
    $setup = ''
    if (-not $lease2.Id) { $setup = "Setup: create gave no ready lease: $(Format-CcRun $lease2.Run)" }
    elseif (-not (Start-LrClient -Lab $lab -Client $client2 -Child $child2 -Alias $lease2.Alias)) { $setup = 'Setup: the client and its child did not both start and record themselves' }
    if ($setup) { foreach ($n in $none) { Write-ConformanceResult -Name $n -Status FAIL -Reason $setup } }
    else {
      $run2 = Invoke-CcLease -Lab $lab -Arguments @('release', $lease2.Id)
      $ended2 = $client2.Held.EndsWithin(0) -and $child2.Held.EndsWithin(0)
      Test-Cc $nameNone {
        $p = Get-LrLineProblem $lab $lease2.Id ''
        if ($p) { return $p }
        $true
      }
      Test-Cc $nameEnded { if ($ended2) { $true } else { 'The client or its child was still running when the release had returned.' } }
      Test-Cc $nameAnswer2 {
        $p = Get-LrAnswerProblem $run2 $lease2.Doc
        if ($p) { return $p }
        $true
      }
    }
  }
}
catch {
  Write-ConformanceResult -Name 'No unexpected error in test-release-left' -Status FAIL -Reason ("It threw: " + ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '\s+', ' '))
}
finally {
  # Every stand-in is told to end, and one that is held and does not is ended by the handle. One that was never held ends by itself.
  foreach ($s in $script:LrStands) { try { Write-LrFile $lab (Join-Path $s.Dir 'stop.txt') '' } catch { $null = $_ } }
  foreach ($s in $script:LrStands) {
    if ($null -eq $s.Held) { continue }
    if (-not $s.Held.EndsWithin(5000)) { $s.Held.End(); [void]$s.Held.EndsWithin(5000) }
    $s.Held.Dispose()
  }
  Remove-ConformanceHome -ConformanceHome $lab
}
Exit-ConformanceRun
