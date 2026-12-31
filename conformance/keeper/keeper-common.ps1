#Requires -Version 7
# A conformance helper under D34, shared by the keeper's checks: it starts the keeper only as a separate process, with a stand-in for ssh (a program outside agentspace). See docs/conformance.md.
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# The helpers that conformance/keeper/test-keeper.ps1 and conformance/keeper/test-unmet-holder-dies-mid-pass.ps1
# share. Each dot-sources this file once, on Windows:
#   . (Join-Path $PSScriptRoot 'keeper-common.ps1')
# and then sets $keeperCmd to Resolve-KeeperProgram's answer and calls Initialize-KeeperRun, both
# before the first case, with the call inside the try whose closing finally calls Remove-KeeperRunHome
# (D144 C10). A case strips every AGENTSPACE_* variable from the environment, that
# one among them. New-CaseHome then names four tripwires in the case's home (AGENTSPACE_GUARD_CMD,
# AGENTSPACE_AWS_CMD, AGENTSPACE_SSH_CMD, AGENTSPACE_SCP_CMD), and Get-KeeperTripwireStarts counts
# the starts each recorded. The caller MUST set $ErrorActionPreference = 'Stop'. Nothing here loads prototype
# code, and nothing names the prototype's keeper (docs/conformance.md, "Naming the program under test").
#
# What it touches:
# - Every case has its own throwaway folder under the run's folder, which is
#   $env:TEMP\agentspace-conformance-keeper-<guid>: a state folder, named by AGENTSPACE_STATE_DIR, with
#   a hand-written leases.json, and a home folder, named by USERPROFILE.
# - Every process a case starts, the keeper and the stand-ins included, gets the
#   environment that the harness's Get-ConformanceChildEnvironment builds for the case's home
#   (conformance/lease-cli/harness.ps1): USERPROFILE, HOME, LOCALAPPDATA, APPDATA, AGENTSPACE_STATE_DIR
#   and AGENTSPACE_SSH_DIR inside the case's folder, AWS_CONFIG_FILE and AWS_SHARED_CREDENTIALS_FILE
#   naming files that do not exist, AWS_EC2_METADATA_DISABLED=true, no AWS profile, key, session or
#   container-credential variable, and no AGENTSPACE_* or PSModulePath variable the caller's shell
#   held. Set-CaseEnvironment applies it to this process, which every child inherits, and
#   Restore-CaseEnvironment puts every variable back, in the caller's finally. The keeper's holders
#   are the exception (keeper.md, "Streams and environment"): the keeper starts them, and the
#   prototype's launcher, through WMI, so they get the user's logon environment and not this one.
#   That is safe only because the holder is the ssh stub, which touches nothing outside the run's
#   folder; a holder that was the real ssh would find the real home through the account.
# - The stand-in for ssh.exe is conformance\keeper\ssh-stub.cmd, copied into the run's folder so that
#   its command line is unique to this run. It prints a line, then waits about 20 minutes, and carries
#   its arguments on its own command line; the ping it runs is its child, which makes a tree.
# - A case's processes are found only from its roots (#0190): a Process object the case started, with
#   its handle taken so that its PID is pinned, or New-OwnRoot, a PID with the creation time that a
#   record holds (a holder's record, a launch result, a stand-in's own line). Nothing is found by a
#   search of every process's command line or image path. The run keeps every root it learns of
#   (Get-RunRoots): every process a case starts, every holder record and launch result in a case's
#   state folder, and every root file a case registers. The keeper starts its holders and its guard
#   through WMI, so they are never the keeper's descendants, and are found only by their records.
# - A case's watcher of launch results looks every 100 ms, never faster, and is stopped and joined when
#   the case ends (Stop-RunProcesses). A root file that is missing or unreadable, or whose line names a
#   PID that ran with another creation time, is a problem the run reports (Get-OwnRootFileProblems): a
#   check that no process was left behind MUST fail on it, never pass blind (R12, items 2 and 4).
# - The one read of every process at once is the snapshot, Get-CimInstance -ClassName Win32_Process -Property
#   ProcessId,ParentProcessId,CreationDate, and nothing more. A root is used only when the snapshot's
#   creation time for its PID is within 1 ms of the root's; below it, a process belongs to the tree
#   when its parent is in the tree and it was created no earlier than that parent. A command line is
#   read only for a process already in a root's tree, one at a time, and used only when the creation
#   time read with it equals the snapshot's (Get-OwnCommandLine).
# - Stop-OwnTree ends only such a tree, leaves first. It refuses a PID alone, and it never ends a root
#   whose creation time differs from the one it was given, nor anything below it. A holder is spared
#   when a case kills a keeper, because a holder MUST outlive its keeper (keeper.md, "What the keeper
#   does"). Each process is pinned by a handle and its start time checked again first, so a reused PID
#   is never stopped. taskkill /T, which follows parent PIDs alone, is never used.
# - Test-Alive takes a root too, and refuses a PID alone with a throw (#0311; D141 A12): a root is alive
#   only when a process runs with its PID now and was created within 1 ms of its creation time, so a PID
#   that another process took reads not alive. It reads one process, by the root's PID, and nothing else:
#   it opens that process with the least access that reads its running state and creation time, and reads
#   both through that one handle (Get-LiveStartTime); a process it may not open is read from Win32_Process
#   by its PID, ProcessId and CreationDate alone. A read that fails throws, and so does a process found
#   with no creation time; neither is read as no process. Test-RecordAlive is Test-Alive of the root a
#   record names.
# - What a case may have left is read from one snapshot of the three properties alone (#0309; D141 A12;
#   Get-CaseLeftovers), at the end of every Stop-RunProcesses. A root registered while its process runs is
#   pinned by a handle the run holds (AgentspaceTest.ProcessPin), so its PID cannot be reused, and a process
#   below it is the case's own even once the root is gone. A launcher's claim, "launcher <pid>", is a root
#   when the case's watcher pinned its PID at capture and the pinned process was created between its request's
#   and its claim's creation times, within 1 ms. The case's own processes are ended, as roots. A process
#   created in the case's window whose parent is gone and that no root ties to the case is possibly left
#   behind, and it MUST NOT be ended, since it can be anything of Terry's started in that window. It gets a
#   warning line that fails nothing only when its parent was one of the run's own processes, recorded at a
#   snapshot (Update-CaseDescendants; E1.4-T01-S04, #0392; D144 C11); every other one is counted, and the
#   count is printed once per file (Write-CaseLeftoverCount), before the summary line.
# - One case denies PROCESS_TERMINATE on a stub of its own, through the stub's DACL, so that the
#   keeper cannot open it to stop it. Lock-Process records the stub's Process object, whose handle pins
#   the PID, and its start time. Cleanup gives that right back, through that handle, to that stub
#   alone and only after its start time matches: it never rewrites the DACL of a process that the
#   case did not lock, or that it cannot prove is the one it locked.

$ci = [Globalization.CultureInfo]::InvariantCulture

# The harness resolves the program under test and builds the environment of every child.
. (Join-Path $PSScriptRoot '..\lease-cli\harness.ps1')

# The full path of the program that AGENTSPACE_KEEPER_CMD names, or its default from
# conformance/defaults.ps1, through the harness; $null when neither names one.
function Resolve-KeeperProgram {
  $p = Get-ConformanceProgram -Variable 'AGENTSPACE_KEEPER_CMD'
  if ([string]::IsNullOrWhiteSpace($p)) { return $null }
  [IO.Path]::GetFullPath($p)
}

# Sets a process's DACL, so that one case can deny PROCESS_TERMINATE on a stub of its own; and a
# watcher that keeps a copy of the short-lived launch files a pass writes and removes; a process's
# running state and creation time read by its PID; and a pin, a handle held on a root's process. Compiled
# before any environment variable is changed.
if (-not ('AgentspaceTest.ProcessAcl' -as [type])) {
  Add-Type -TypeDefinition @'
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using System.Security.AccessControl;
using System.Threading;
namespace AgentspaceTest
{
    public static class ProcessAcl
    {
        [DllImport("advapi32.dll", SetLastError = true)] static extern bool SetKernelObjectSecurity(IntPtr h, uint information, byte[] descriptor);
        const uint DACL_SECURITY_INFORMATION = 0x4;
        // Sets the DACL of the process that a handle the caller holds names, never one found by PID.
        public static void SetByHandle(IntPtr handle, string sddl)
        {
            var sd = new RawSecurityDescriptor(sddl);
            byte[] bytes = new byte[sd.BinaryLength];
            sd.GetBinaryForm(bytes, 0);
            if (!SetKernelObjectSecurity(handle, DACL_SECURITY_INFORMATION, bytes)) throw new Win32Exception(Marshal.GetLastWin32Error());
        }
    }

    // Keeps the first complete copy of every board-holder-launch.* file that appears in a folder
    // (never a temporary file). A file is complete when it ends in a line feed. It looks every
    // IntervalMs milliseconds: 1 by default, for a watcher that lives for one pass and MUST see the
    // launch files however briefly they live; a case's own watcher of launch results (Start-CaseRootWatch)
    // looks every 100 ms, and never faster, since it runs for the whole case (R12, item 4).
    // The case's own watcher also pins claims (#0309, pin note P8): for each file it keeps, it records the
    // file's creation time, read through the handle it read the bytes with, and for a claim that reads
    // "launcher <pid>" it opens that PID at once (ProcessPin.Open), while the launcher that wrote it may still
    // run. Whether the pin makes the claim a root is decided later, against the request's creation time and
    // the claim's (Register-ClaimRoot); this class decides nothing.
    public sealed class FileCapture
    {
        readonly string dir;
        readonly int intervalMs;
        readonly bool pinClaims;
        Thread thread;
        volatile bool stop;
        readonly ConcurrentDictionary<string, byte[]> files = new ConcurrentDictionary<string, byte[]>(StringComparer.OrdinalIgnoreCase);
        readonly ConcurrentDictionary<string, long> created = new ConcurrentDictionary<string, long>(StringComparer.OrdinalIgnoreCase);
        readonly ConcurrentDictionary<string, ProcessPin> pins = new ConcurrentDictionary<string, ProcessPin>(StringComparer.OrdinalIgnoreCase);
        readonly ConcurrentDictionary<string, string> pinErrors = new ConcurrentDictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        public FileCapture(string dir) : this(dir, 1) { }
        public FileCapture(string dir, int intervalMs) : this(dir, intervalMs, false) { }
        public FileCapture(string dir, int intervalMs, bool pinClaims)
        {
            if (intervalMs < 1) throw new ArgumentOutOfRangeException("intervalMs");
            this.dir = dir;
            this.intervalMs = intervalMs;
            this.pinClaims = pinClaims;
        }
        // The time between two looks, in milliseconds.
        public int IntervalMs { get { return intervalMs; } }
        // True for the case's own watcher, which records creation times and pins claims.
        public bool PinsClaims { get { return pinClaims; } }
        // The creation time, in UTC ticks, of a kept file, read right after its bytes; -1 when it is not
        // known (a watcher that pins no claims, a file not kept, or a time that could not be read).
        public long CreatedTicks(string name) { long t; return created.TryGetValue(name, out t) ? t : -1; }
        // The pin a kept claim's "launcher <pid>" was given at capture, or null when its PID ran no process,
        // could not be opened for want of access, or the claim was not of that shape. A pin read that failed
        // in any other way throws here, so it is never taken for no process (P9, item 3).
        public ProcessPin ClaimPin(string name)
        {
            string e;
            if (pinErrors.TryGetValue(name, out e)) throw new InvalidOperationException("A claim's launcher could not be read: " + e);
            ProcessPin p;
            return pins.TryGetValue(name, out p) ? p : null;
        }
        // True while the watcher's thread runs: false before Start, and once Stop has joined it.
        public bool IsAlive { get { Thread t = thread; return t != null && t.IsAlive; } }
        public void Start() { thread = new Thread(Run); thread.IsBackground = true; thread.Start(); }
        // Ends the watcher and joins its thread; a second call joins a thread that has ended, at once.
        public ConcurrentDictionary<string, byte[]> Stop() { stop = true; Thread t = thread; if (t != null) t.Join(); return files; }
        // The files kept so far, while the watcher runs on.
        public KeyValuePair<string, byte[]>[] Snapshot() { return files.ToArray(); }
        void Run()
        {
            while (!stop)
            {
                try
                {
                    foreach (string path in Directory.EnumerateFiles(dir, "board-holder-launch.*"))
                    {
                        string name = Path.GetFileName(path);
                        if (name.EndsWith(".tmp", StringComparison.OrdinalIgnoreCase) || files.ContainsKey(name)) continue;
                        try
                        {
                            using (var fs = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
                            using (var ms = new MemoryStream())
                            {
                                fs.CopyTo(ms);
                                byte[] b = ms.ToArray();
                                if (b.Length > 0 && b[b.Length - 1] == 10)
                                {
                                    if (pinClaims) Note(name, b, fs);
                                    files[name] = b;
                                }
                            }
                        }
                        catch (IOException) { }
                        catch (UnauthorizedAccessException) { }
                    }
                }
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
                Thread.Sleep(intervalMs);
            }
        }
        // Records a kept file's creation time, read through the handle its bytes were read with, and pins the
        // PID of a claim that reads "launcher <pid>" and a line feed, at once. Never throws: a failure is kept
        // and thrown by ClaimPin, on the caller's thread.
        void Note(string name, byte[] bytes, FileStream fs)
        {
            try { created[name] = File.GetCreationTimeUtc(fs.SafeFileHandle).Ticks; }
            catch (Exception) { }
            if (!name.EndsWith(".claim", StringComparison.Ordinal)) return;
            string text;
            try { text = new System.Text.UTF8Encoding(false, true).GetString(bytes); } catch (Exception) { return; }
            var m = System.Text.RegularExpressions.Regex.Match(text, "\\Alauncher ([0-9]{1,10})\n\\z", System.Text.RegularExpressions.RegexOptions.CultureInvariant);
            if (!m.Success) return;
            long id;
            if (!long.TryParse(m.Groups[1].Value, System.Globalization.NumberStyles.None, System.Globalization.CultureInfo.InvariantCulture, out id) || id <= 0 || id > int.MaxValue) return;
            try
            {
                ProcessPin p = ProcessPin.Open((int)id);
                if (p != null) pins[name] = p;
            }
            catch (Exception e) { pinErrors[name] = e.Message; }
        }
    }

    // Whether a process runs with a PID now, and when it was created, both read through one handle that
    // is opened by the PID with the least access that reads them, so the two answers are of one process
    // (#0311). The handle is closed before the answer is returned.
    public static class ProcessIdentity
    {
        [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
        [DllImport("kernel32.dll", SetLastError = true)] static extern bool GetProcessTimes(IntPtr h, out long creation, out long exit, out long kernel, out long user);
        [DllImport("kernel32.dll", SetLastError = true)] static extern uint WaitForSingleObject(IntPtr h, uint milliseconds);
        [DllImport("kernel32.dll", SetLastError = true)] static extern bool CloseHandle(IntPtr h);
        const uint PROCESS_QUERY_LIMITED_INFORMATION = 0x1000;
        const uint SYNCHRONIZE = 0x100000;
        const int ERROR_ACCESS_DENIED = 5;
        const int ERROR_INVALID_PARAMETER = 87;
        const uint WAIT_OBJECT_0 = 0;
        const uint WAIT_TIMEOUT = 0x102;
        // The creation time, in UTC ticks, of the process that runs with the PID now. -1 when none does: no
        // process has the PID, or the one that has it has exited. -2 when the process cannot be opened for
        // want of access, so the caller reads it another way. Any other failure throws, so a read that
        // fails is never taken for no process.
        public static long RunningCreationUtcTicks(int pid)
        {
            if (pid <= 0) return -1;
            IntPtr h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE, false, pid);
            if (h == IntPtr.Zero)
            {
                int e = Marshal.GetLastWin32Error();
                if (e == ERROR_INVALID_PARAMETER) return -1;
                if (e == ERROR_ACCESS_DENIED) return -2;
                throw new Win32Exception(e);
            }
            try
            {
                uint w = WaitForSingleObject(h, 0);
                if (w == WAIT_OBJECT_0) return -1;
                if (w != WAIT_TIMEOUT) throw new Win32Exception(Marshal.GetLastWin32Error());
                long created, exited, kernel, user;
                if (!GetProcessTimes(h, out created, out exited, out kernel, out user)) throw new Win32Exception(Marshal.GetLastWin32Error());
                return DateTime.FromFileTimeUtc(created).Ticks;
            }
            finally { CloseHandle(h); }
        }
    }

    // A process pinned by a handle this run holds (#0309, pin note P7 and P8): Windows reuses no PID while a
    // handle to its process is open, so a root that carries a pin names that one process for the whole run,
    // even once it has exited. The handle is opened with the least access that reads the running state and
    // the creation time, and it is held for the run: Release is called only for a pin that is not kept.
    public sealed class ProcessPin
    {
        [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
        [DllImport("kernel32.dll", SetLastError = true)] static extern bool GetProcessTimes(IntPtr h, out long creation, out long exit, out long kernel, out long user);
        [DllImport("kernel32.dll", SetLastError = true)] static extern uint WaitForSingleObject(IntPtr h, uint milliseconds);
        [DllImport("kernel32.dll", SetLastError = true)] static extern bool CloseHandle(IntPtr h);
        const uint PROCESS_QUERY_LIMITED_INFORMATION = 0x1000;
        const uint SYNCHRONIZE = 0x100000;
        const int ERROR_ACCESS_DENIED = 5;
        const int ERROR_INVALID_PARAMETER = 87;
        const uint WAIT_OBJECT_0 = 0;
        const uint WAIT_TIMEOUT = 0x102;
        IntPtr handle;
        ProcessPin(int id, long creationUtcTicks, IntPtr h) { Id = id; CreationUtcTicks = creationUtcTicks; handle = h; }
        // The PID the pin holds.
        public int Id { get; private set; }
        // The pinned process's creation time, in UTC ticks.
        public long CreationUtcTicks { get; private set; }
        // True until Release.
        public bool IsHeld { get { return handle != IntPtr.Zero; } }
        // Pins the process that runs with the PID now: null when none does (no process has the PID, or the one
        // that has it has exited) and when it cannot be opened for want of access, so the root stays unpinned.
        // Any other failure throws, so a read that fails is never taken for no process.
        public static ProcessPin Open(int pid)
        {
            if (pid <= 0) return null;
            IntPtr h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE, false, pid);
            if (h == IntPtr.Zero)
            {
                int e = Marshal.GetLastWin32Error();
                if (e == ERROR_INVALID_PARAMETER || e == ERROR_ACCESS_DENIED) return null;
                throw new Win32Exception(e);
            }
            bool keep = false;
            try
            {
                uint w = WaitForSingleObject(h, 0);
                if (w == WAIT_OBJECT_0) return null;
                if (w != WAIT_TIMEOUT) throw new Win32Exception(Marshal.GetLastWin32Error());
                long created, exited, kernel, user;
                if (!GetProcessTimes(h, out created, out exited, out kernel, out user)) throw new Win32Exception(Marshal.GetLastWin32Error());
                keep = true;
                return new ProcessPin(pid, DateTime.FromFileTimeUtc(created).Ticks, h);
            }
            finally { if (!keep) CloseHandle(h); }
        }
        // Closes the handle of a pin that is not kept; a second call does nothing.
        public void Release()
        {
            IntPtr h = Interlocked.Exchange(ref handle, IntPtr.Zero);
            if (h != IntPtr.Zero) CloseHandle(h);
        }
    }
}
'@
}

$userSid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
# Every right for the user and SYSTEM; the locked list adds a deny of PROCESS_TERMINATE (0x1) for everyone first.
$openAcl = "D:(A;;0x1FFFFF;;;$userSid)(A;;0x1FFFFF;;;SY)"
$lockedAcl = "D:(D;;0x1;;;WD)(A;;0x1FFFFF;;;$userSid)(A;;0x1FFFFF;;;SY)"

# The processes whose DACL a case locked, by PID: the Process object the check started (its handle
# pins the PID, so the PID cannot be reused while the entry exists) and the start time it had.
$script:lockedProcesses = @{}

# Denies PROCESS_TERMINATE on a stub that Start-Stub returned. Throws when the list cannot be set.
function Lock-Process($Stub) {
  $handle = $Stub.Process.SafeHandle.DangerousGetHandle()
  [AgentspaceTest.ProcessAcl]::SetByHandle($handle, $lockedAcl)
  $script:lockedProcesses[[int]$Stub.Pid] = [pscustomobject]@{ Process = $Stub.Process; Started = $Stub.Process.StartTime.ToUniversalTime() }
}

# Gives PROCESS_TERMINATE back to the one process a case locked, and to no other. The process is
# pinned by the handle the case kept, and its start time MUST equal both the time recorded at the
# lock and the creation time of the entry in the snapshot that Stop-OwnTree is working from; the
# DACL of a PID that fails that, or that no case locked, is never rewritten.
function Unlock-LockedProcess([int]$ProcessId, [DateTime]$CreationDate) {
  $entry = $script:lockedProcesses[$ProcessId]
  if ($null -eq $entry) { return }
  try {
    if ($entry.Process.Id -ne $ProcessId) { return }
    $start = $entry.Process.StartTime.ToUniversalTime()
    if ([Math]::Abs(($start - $entry.Started).TotalMilliseconds) -ge 1) { return }
    if ([Math]::Abs(($start - $CreationDate.ToUniversalTime()).TotalMilliseconds) -ge 1) { return }
    [AgentspaceTest.ProcessAcl]::SetByHandle($entry.Process.SafeHandle.DangerousGetHandle(), $openAcl)
  } catch { }
  $script:lockedProcesses.Remove($ProcessId)
}

# The run's own folder, and a copy of the stub whose command line is unique to this run. The folder
# is directly under $env:TEMP and named agentspace-conformance-keeper-<32 hex>, one of the two exact forms
# of a conformance home, and holds the run's owner lock (harness.ps1, New-ConformanceHomeRoot).
function Initialize-KeeperRun {
  $script:temp = Join-Path $env:TEMP "agentspace-conformance-keeper-$([guid]::NewGuid().ToString('N'))"
  # The run's folder is a conformance home's root, so it is checked as one (Assert-ConformanceHomeRoot,
  # conformance.md, "The program under test is untrusted"); every write and delete under it is checked
  # at the call against $runHome, which names it as the root (Assert-ConformancePath). The harness's
  # New-ConformanceHomeRoot makes it, after the run's sweep, with its owner lock as the first thing in it
  # (E1.4-T04-S03, #0411; D147 E3). A lock that cannot be made prints its FAIL line and throws, which stops the
  # file; $script:temp already names the folder, so the file's closing Remove-KeeperRunHome removes it.
  [void](New-ConformanceHomeRoot -Root $script:temp)
  $script:runHome = [pscustomobject]@{ Root = $script:temp }
  $script:stub = Join-Path $script:temp 'ssh-stub.cmd'
  Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'ssh-stub.cmd') -Destination (Assert-ConformancePath -ConformanceHome $runHome -Path $script:stub)
}

# The one removal of the run's own folder (E1.4-T01-S03, #0391; D144 C10), for every keeper file's closing
# finally, where it runs whatever throws before it: the file's other closing steps (Restore-CaseEnvironment,
# Stop-RunProcesses, the leftover count) sit in a try whose finally is this call, so a throw from them still
# removes the folder and then still fails the file. It removes the one folder Initialize-KeeperRun made
# ($script:temp), and never any other: no name pattern and no age picks a folder here.
# It retries as the harness's Remove-ConformanceHome does (5 tries, 300 ms apart, harness.ps1). A folder that
# stays prints one FAIL line with the path masked and counts as a failure of the file, as the harness's line
# does; a folder that went prints nothing, so a run that removed it leaves its results and counts as they were.
# A name that names no folder that exists (the run threw before making it) prints nothing and counts nothing;
# the refusal line below is for a folder that exists and is refused. A folder whose owner lock this run holds is
# emptied under the lock, which is released before the folder goes (D147 E3). One this run made whose lock could
# not be made (that FAIL line is already printed) is removed the same way with no lock to release: that is
# D144 C10's end-of-run cleanup of the run's own folder, never a sweep. One this run did not make is left.
# A file that keeps its own failure count (test-keeper.ps1) passes -OnFail, which counts the one failure.
function Remove-KeeperRunHome([scriptblock]$OnFail = { $global:ConformanceCounts['FAIL']++ }) {
  if ([string]::IsNullOrEmpty($script:temp)) { return }
  # The folder's name is checked at the call: this run's folder, by the form Initialize-KeeperRun gives it.
  if ((Split-Path -Leaf $script:temp) -cnotmatch '\Aagentspace-conformance-keeper-[0-9a-f]{32}\z') { return }
  # A name that names no folder that exists prints nothing and counts nothing (E1.4-T04-S02, #0410; D147 E2):
  # a run whose Initialize-KeeperRun threw before it made the folder has nothing to remove, and a FAIL line here
  # would bury the first error.
  if (-not (Test-Path -LiteralPath $script:temp)) { return }
  $root = $null
  try { $root = Assert-ConformanceHomeRoot -Root $script:temp } catch { }
  if ($null -eq $root) {
    Write-Host 'FAIL Remove-KeeperRunHome: The run''s folder was refused as a conformance home, so it was not removed'
    & $OnFail
    return
  }
  # A folder whose lock this run holds is emptied while the lock is held, so no sweep takes it meanwhile, and the
  # lock is then released for the removal below (D147 E3). A folder this run made whose lock could not be made
  # (New-ConformanceHomeRoot printed its FAIL line and threw) has no lock to hold, and goes by the removal below
  # all the same. A folder this run did not make is left.
  if (Test-ConformanceHomeLocked -Root $root) {
    Clear-ConformanceHomeContent -Root $root
    [void](Unlock-ConformanceHome -Root $root)
  } elseif (-not (Test-ConformanceHomeMade -Root $root)) {
    return
  }
  for ($attempt = 0; $attempt -lt 5 -and (Test-Path -LiteralPath $root); $attempt++) {
    try { Remove-Item -LiteralPath (Assert-ConformanceHomeRoot -Root $script:temp) -Recurse -Force -ErrorAction Stop } catch { Start-Sleep -Milliseconds 300 }
  }
  if (Test-Path -LiteralPath $root) {
    Write-Host "FAIL Remove-KeeperRunHome: The run's folder could not be removed: $(ConvertTo-ConformanceMasked $root)"
    & $OnFail
  }
}

# Every environment variable a case changes, with the value it had before the run, put back by
# Restore-CaseEnvironment in the caller's finally.
$script:savedEnvironment = @{}

# A $null value removes the variable. PowerShell turns a $null passed to SetEnvironmentVariable into an
# empty string, which would leave an empty variable behind for every child to see, so a removal goes
# through the Env: drive.
function Set-ProcessVariable([string]$Name, $Value) {
  if ($null -eq $Value) { Remove-Item -LiteralPath "Env:\$Name" -ErrorAction SilentlyContinue }
  else { [Environment]::SetEnvironmentVariable($Name, [string]$Value) }
}

function Set-CaseEnvironment($ChildEnvironment) {
  foreach ($name in $ChildEnvironment.Keys) {
    if (-not $script:savedEnvironment.ContainsKey($name)) { $script:savedEnvironment[$name] = [Environment]::GetEnvironmentVariable($name) }
    Set-ProcessVariable $name $ChildEnvironment[$name]
  }
}

function Restore-CaseEnvironment {
  foreach ($name in @($script:savedEnvironment.Keys)) { Set-ProcessVariable $name $script:savedEnvironment[$name] }
  $script:savedEnvironment.Clear()
  Write-KeeperTripwireTotals
}

# The tripwires of v0.08 (E0.08-T03-S03; conformance.md, "The harness"; keeper.md, "Conformance cases for
# the guard's start"). Every case's environment names one for AGENTSPACE_GUARD_CMD, and one each for the
# operator's test seam, AGENTSPACE_AWS_CMD, AGENTSPACE_SSH_CMD and AGENTSPACE_SCP_CMD, so that a keeper
# that starts a guard, or a guard that starts aws, ssh or scp, reaches nothing real: unset, the guard
# is the build's own agentspace-operator.exe, which sees every host in a throwaway home as unexplained.
# A tripwire is a .cmd in <home>\tripwire that appends one line to <name>-starts.log beside itself and
# exits 1 at once. It records no argument and no variable, so that an argument holding a shell
# character cannot change what it does. A keeper starts a .cmd through cmd.exe, as keeper.md gives.
$script:tripwireNames = [ordered]@{ guard = 'AGENTSPACE_GUARD_CMD'; aws = 'AGENTSPACE_AWS_CMD'; ssh = 'AGENTSPACE_SSH_CMD'; scp = 'AGENTSPACE_SCP_CMD' }
$script:tripwireDir = $null
$script:tripwireTotals = [ordered]@{ guard = 0; aws = 0; ssh = 0; scp = 0 }

# Adds the current case's tripwire starts to the run's totals, once, before its home is replaced or
# removed.
function Add-KeeperTripwireTotals {
  if ($null -eq $script:tripwireDir) { return }
  foreach ($name in @($script:tripwireTotals.Keys)) { $script:tripwireTotals[$name] += Get-KeeperTripwireStarts $name }
  $script:tripwireDir = $null
}

# Prints the run's tripwire starts, one line, so a run against a build shows that the keeper started
# its guard and that nothing reached aws, ssh or scp. It prints counts only, never a path.
function Write-KeeperTripwireTotals {
  Add-KeeperTripwireTotals
  $t = $script:tripwireTotals
  "Tripwire starts in this run: guard $($t.guard), aws $($t.aws), ssh $($t.ssh), scp $($t.scp)."
}

# Writes the four tripwires into the home's tripwire folder, each write checked at the call, and returns
# the variables that name them.
function New-KeeperTripwires($CaseHome) {
  Add-KeeperTripwireTotals
  $dir = Join-Path $CaseHome.UserProfile 'tripwire'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $runHome -Path $dir) | Out-Null
  $script:tripwireDir = $dir
  $named = [ordered]@{}
  foreach ($name in $script:tripwireNames.Keys) {
    $path = Join-Path $dir "$name-tripwire.cmd"
    $body = ('@echo off', ">>`"%~dp0$name-starts.log`" echo Started", 'exit /b 1') -join "`r`n"
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path $path), $body + "`r`n")
    $named[$script:tripwireNames[$name]] = $path
  }
  $named
}

# The number of times the named tripwire (guard, aws, ssh or scp) was started in the current case's
# home: the lines of its <name>-starts.log, which is 0 when the file does not exist. Read shared, so a
# tripwire that is appending is never blocked.
function Get-KeeperTripwireStarts([Parameter(Mandatory)][ValidateSet('guard', 'aws', 'ssh', 'scp')][string]$Name) {
  if ($null -eq $script:tripwireDir) { return 0 }
  $p = Join-Path $script:tripwireDir "$Name-starts.log"
  if (-not (Test-Path -LiteralPath $p)) { return 0 }
  try {
    $fs = [IO.File]::Open($p, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    try { $text = [IO.StreamReader]::new($fs, [Text.UTF8Encoding]::new($false)).ReadToEnd() } finally { $fs.Dispose() }
    @($text -split "`r?`n" | Where-Object { $_ -ne '' }).Count
  } catch { 0 }
}

# Makes a case's throwaway folders and puts the harness's child environment for them on this
# process, which every process the case starts inherits. The environment names the four tripwires
# (above), set after the harness has stripped the caller's AGENTSPACE_* variables. A case that names
# its own value for one of them passes it in -Environment (a hashtable, as the harness's -Override
# takes it; an empty value or $null removes the variable), and then gets no tripwire for that
# variable: a case's own value wins. Returns the home object the harness takes:
# Root (the run's folder), UserProfile, StateDir and SshDir. The state folder is beside the home.
# Its first statement opens the case's window (#0309, pin note P2): a process created from then on, less
# 1 ms, and before the snapshot that Get-CaseLeftovers reads, is in it. A cleanup in the middle of the case
# (Stop-RunProcesses) MUST NOT reopen it. $script:caseOrdinal counts the cases of the run, for the report.
$script:caseWindowStart = $null
$script:caseOrdinal = 0
function New-CaseHome([hashtable]$Environment = @{}) {
  $script:caseWindowStart = [DateTime]::UtcNow
  $script:caseOrdinal++
  $dir = Join-Path $temp ([guid]::NewGuid().ToString('N'))
  $userProfile = Join-Path $dir 'home'
  $h = [pscustomobject]@{ Root = $temp; UserProfile = $userProfile; StateDir = Join-Path $dir 'state'; SshDir = Join-Path $userProfile '.ssh' }
  New-Item -ItemType Directory -Force -Path @($h.StateDir, $h.SshDir, (Join-Path $userProfile 'AppData\Local'), (Join-Path $userProfile 'AppData\Roaming') | ForEach-Object { Assert-ConformancePath -ConformanceHome $runHome -Path $_ }) | Out-Null
  Start-CaseRootWatch $h.StateDir
  $child = Get-ConformanceChildEnvironment -ConformanceHome $h -Override $Environment
  $tripwires = New-KeeperTripwires $h
  foreach ($variable in $tripwires.Keys) {
    if (-not $Environment.ContainsKey($variable)) { $child[$variable] = $tripwires[$variable] }
  }
  # The idle check's three seams name a program that does not exist (keeper.md, Checking the keeper; D156 T10), so a keeper whose check
  # finds a stale live lease starts no program for it and writes its step=status line instead. test-unmet-keeper-idle.ps1 names its
  # stand-ins after this; a case that passes its own value in -Environment keeps it.
  foreach ($variable in @('AGENTSPACE_IDLE_OPERATOR_CMD', 'AGENTSPACE_IDLE_LEASE_CMD', 'AGENTSPACE_IDLE_SSH_CMD')) {
    if (-not $Environment.ContainsKey($variable)) { $child[$variable] = Join-Path $userProfile 'tripwire\no-idle-program.cmd' }
  }
  Set-CaseEnvironment $child
  Write-CaseRegistry $h
  Write-CaseSignInRead $h
  $h
}

# A read of the AWS sign-in's end made now, so that no keeper of a case starts an aws for a day (keeper.md, The sign-in's end; Checking the
# keeper). Every case's home has one; test-unmet-keeper-sign-in.ps1 removes it.
function Write-CaseSignInRead($CaseHome) {
  $text = '{"version":0,"read_at":"' + [DateTime]::UtcNow.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", $ci) + '"}' + "`n"
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $CaseHome.StateDir 'sign-in-read.json')), $text, [Text.UTF8Encoding]::new($false))
}

# The lease fixtures: fixed times, so no case depends on the clock.
$now = '2026-11-17T12:00:00Z'
$created = '2026-11-17T08:00:00Z'
function Get-TestId([string]$Letter) { "0000000$Letter-0000-4000-8000-000000000000" }
function Get-TestAlias([string]$Letter) { "agentspace-swimcoach-0000000$Letter" }

function New-ReadyRecord([string]$Letter, [string]$Expires) {
  [ordered]@{
    id = Get-TestId $Letter; project = 'swimcoach'; state = 'ready'; platform = 'linux/arm64'; profile = 'agent-linux'
    size = 'm'; ttl_seconds = 28800; created_at = $created; expires_at = $Expires
    ssh = [ordered]@{ host_alias = Get-TestAlias $Letter; user = 'ubuntu' }
  }
}

function New-ReleasedRecord([string]$Letter, [string]$Expires) {
  $r = [ordered]@{
    id = Get-TestId $Letter; project = 'swimcoach'; state = 'released'; platform = 'linux/arm64'; profile = 'agent-linux'
    size = 'm'; ttl_seconds = 28800; created_at = $created
  }
  if ($Expires) { $r['expires_at'] = $Expires }
  $r['released_at'] = '2026-11-17T09:00:00Z'
  $r
}

function Write-Leases($Records) {
  $text = ([ordered]@{ version = 0; leases = @($Records) } | ConvertTo-Json -Compress -Depth 10) + "`n"
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $env:AGENTSPACE_STATE_DIR 'leases.json')), $text)
}

function Format-Utc([DateTime]$Time) { $Time.ToUniversalTime().ToString("yyyy-MM-dd\THH:mm:ss.fff\Z", $ci) }

function Write-Record([long]$ProcessId, [string]$StartedAt, [string]$LeaseId, [string]$Alias, [int]$Port = 0) {
  $record = [ordered]@{ pid = $ProcessId; process_started_at = $StartedAt; lease_id = $LeaseId; alias = $Alias }
  if ($Port) { $record['port'] = $Port }
  $text = $record | ConvertTo-Json -Compress
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $env:AGENTSPACE_STATE_DIR 'board-holder.swimcoach.json')), $text + "`n")
}

# swimcoach's host's holder record (D128), as a hashtable, or $null. A record that names a PID and its creation time is
# also kept as one of the run's roots (Register-RecordRoot), so that its holder is found and stopped
# even after the record is gone.
function Read-Record {
  $p = Join-Path $env:AGENTSPACE_STATE_DIR 'board-holder.swimcoach.json'
  if (-not (Test-Path -LiteralPath $p)) { return $null }
  $r = try { Get-Content -LiteralPath $p -Raw | ConvertFrom-Json -AsHashtable -DateKind String } catch { $null }
  Register-RecordRoot $r
  $r
}

# True when the line is one the keeper writes for the start of its guard (keeper.md, "The keeper's lines
# for it"; pin P18): "<time> guard started pid=<pid>", or the "failed" line whose reason starts "The guard
# could not be started:". They are the keeper's own lines and belong to no pass, no wait and no holder.
function Test-GuardLine([string]$Line) {
  $Line -cmatch '\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ guard started pid=(\d+|-)\z' -or
    $Line -cmatch '\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ failed lease=- alias=- pid=- reason=The guard could not be started: '
}

# The lines without the guard's. "A case MUST NOT assume a keeper's first line is a pass's" (keeper.md,
# "Conformance cases for the guard's start"): a guard line MUST NOT count as a pass's line, a timed line, a
# wait line or a pass boundary. Where a case counts lines or reads one by position, it MUST read through
# this filter, which Read-LogLines applies unless it is given -IncludeGuard.
function Remove-GuardLines($Lines) { @($Lines | Where-Object { -not (Test-GuardLine $_) }) }

# The lines of board-holder.log, without the guard's. A case that reads the guard's own lines, or that
# scans every line for content and not by position, passes -IncludeGuard.
function Read-LogLines([switch]$IncludeGuard) {
  $p = Join-Path $env:AGENTSPACE_STATE_DIR 'board-holder.log'
  if (-not (Test-Path -LiteralPath $p)) { return , @() }
  try {
    # Shared the way a reader SHOULD share it (state.md, "The keeper's logs"), so a keeper that is writing is never blocked.
    $fs = [IO.File]::Open($p, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    try { $text = [IO.StreamReader]::new($fs, [Text.UTF8Encoding]::new($false)).ReadToEnd() } finally { $fs.Dispose() }
    $lines = @($text -split "`r?`n" | Where-Object { $_ -ne '' })
    Register-LogLines $lines
    if (-not $IncludeGuard) { $lines = @(Remove-GuardLines $lines) }
    , $lines
  } catch {
    # The keeper turns its log over, and it can be gone for a moment. One that stays unreadable is not one with no lines.
    if (-not (Test-Path -LiteralPath $p)) { return , @() }
    throw 'board-holder.log is there and could not be read'
  }
}

# ---- A case's own processes, found from its roots (#0190; the pin T02-S01-P1) ----
#
# A root is a System.Diagnostics.Process the case started, with its handle taken ($null = $p.Handle) so
# that its PID is pinned, or New-OwnRoot: a PID with the creation time that a record holds. A PID alone
# is never a root.

# A root from a PID and the creation time a record holds for it. A StartTime of Kind Unspecified is
# read as UTC, as the records write it.
function New-OwnRoot([Parameter(Mandatory)][int]$Id, [Parameter(Mandatory)][datetime]$StartTime) {
  if ($StartTime.Kind -eq [DateTimeKind]::Unspecified) { $StartTime = [DateTime]::SpecifyKind($StartTime, [DateTimeKind]::Utc) }
  [pscustomobject]@{ Id = $Id; StartTime = $StartTime.ToUniversalTime() }
}

# A root's PID, its creation time in UTC, and whether the case holds a handle that pins its PID: a Process
# object, or a root that carries a held AgentspaceTest.ProcessPin for its PID (Register-OwnRoot,
# Register-ClaimRoot; #0309, pin note P7 and P8). WalkFrom is the creation time a dead pinned root's walk
# starts from (Get-OwnTree): the pin's own, to the tick, when a held pin makes the root pinned, since a
# record's time is cut to the millisecond; the root's creation time otherwise. Throws for a PID alone (a
# number, or a string of digits), and for anything else that is not a root; the message starts with the
# caller's name.
function Get-RootIdentity($Root, [string]$Caller) {
  if ($null -eq $Root) { throw "$Caller refuses a root that is null." }
  if ($Root -is [Diagnostics.Process]) {
    try { $start = $Root.StartTime.ToUniversalTime() } catch { throw "$Caller cannot read the start time of a Process object it was given." }
    return [pscustomobject]@{ Id = [int]$Root.Id; StartTime = $start; Pinned = $true; WalkFrom = $start }
  }
  $code = [int][Type]::GetTypeCode($Root.GetType())
  if (($code -ge 5 -and $code -le 15) -or ($Root -is [string] -and $Root -match '\A\s*[+-]?\d+\s*\z')) {
    throw "$Caller refuses a PID alone: a root is a Process object the case started, or New-OwnRoot with the creation time its record holds."
  }
  $id = $Root.psobject.Properties['Id']
  $start = $Root.psobject.Properties['StartTime']
  if ($null -eq $id -or $null -eq $start -or -not ($start.Value -is [datetime]) -or $null -eq ($id.Value -as [int])) {
    throw "$Caller refuses a root without a PID and a creation time: a root is a Process object the case started, or New-OwnRoot."
  }
  $t = [datetime]$start.Value
  if ($t.Kind -eq [DateTimeKind]::Unspecified) { $t = [DateTime]::SpecifyKind($t, [DateTimeKind]::Utc) }
  $held = $Root.psobject.Properties['Process']
  $pinned = $null -ne $held -and $held.Value -is [Diagnostics.Process] -and $held.Value.Id -eq [int]$id.Value
  $pin = $Root.psobject.Properties['Pin']
  if (-not $pinned -and $null -ne $pin -and $pin.Value -is [AgentspaceTest.ProcessPin] -and $pin.Value.IsHeld -and $pin.Value.Id -eq [int]$id.Value) { $pinned = $true }
  $walkFrom = $t.ToUniversalTime()
  if ($pinned -and $null -ne $pin -and $pin.Value -is [AgentspaceTest.ProcessPin] -and $pin.Value.Id -eq [int]$id.Value) { $walkFrom = [DateTime]::new($pin.Value.CreationUtcTicks, [DateTimeKind]::Utc) }
  [pscustomobject]@{ Id = [int]$id.Value; StartTime = $t.ToUniversalTime(); Pinned = $pinned; WalkFrom = $walkFrom }
}

# The one read of every process: its PID, its parent's PID and its creation time, and nothing else. A
# read that fails MUST fail the case that made it, and is never read as no process (R18, item 4): its
# error is thrown, and so is a snapshot that holds no process, since this process is always running.
function Get-ProcessSnapshot {
  $s = @(Get-CimInstance -ClassName Win32_Process -Property ProcessId,ParentProcessId,CreationDate -ErrorAction Stop)
  if ($s.Count -eq 0) { throw 'Get-ProcessSnapshot read no process, so the snapshot failed.' }
  Update-CaseDescendants $s -ReadAt ([DateTime]::UtcNow)
  $s
}

# ---- The run's own processes, recorded at each snapshot (E1.4-T01-S04, #0392; D144 C11, as the architect ruled it) ----
#
# Get-ProcessSnapshot calls Update-CaseDescendants after a read that succeeded, and only then, with the read
# time taken once the read is known good (only its count check, which reads no clock and no process, comes
# between). It takes no snapshot of its own. It walks the run's roots as they stand ($script:ownRoots) with
# Get-OwnTree, with no -SparingHolders, so it reads no command line; it never gathers roots (Get-RunRoots,
# Update-RunRoots), which take snapshots. Every entry of the roots' trees, roots included, is recorded by PID
# as { Created; Gone }, once per creation time to the tick, for the whole run, and never cleared. Each snapshot
# sets Gone once on a record whose PID is absent from it, or held by a process created at another time: Gone is
# that other creation time when there is one, else the read time. The record holds no handle and no root. It
# is read by Update-CaseDescendants, Get-CaseLeftovers and Write-CaseLeftovers alone, and never by a function
# that ends a process (Get-OwnTree, Stop-OwnTree, Get-RunRoots, Update-RunRoots, Register-OwnRoot); L18 checks
# that from the text. A recorded process is not pinned, so a PID reused within one snapshot interval can tie an
# unrelated orphan, which costs a warning line and never an end (C11, Q6; conformance.md's gap G1).
$script:caseDescendants = @{}

function Update-CaseDescendants([object[]]$Snapshot, [object]$ReadAt = $null) {
  $at = if ($ReadAt -is [datetime]) { $ReadAt.ToUniversalTime() } else { [DateTime]::UtcNow }
  $now = @{}
  foreach ($e in @($Snapshot)) {
    if ($null -eq $e -or $null -eq $e.CreationDate) { continue }
    $now[[int]$e.ProcessId] = $e.CreationDate.ToUniversalTime()
  }
  foreach ($id in @($script:caseDescendants.Keys)) {
    foreach ($rec in $script:caseDescendants[$id]) {
      if ($null -ne $rec.Gone) { continue }
      $live = $now[$id]
      if ($null -eq $live) { $rec.Gone = $at }
      elseif ($live.Ticks -ne $rec.Created.Ticks) { $rec.Gone = $live }
    }
  }
  foreach ($e in @(Get-OwnTree @($script:ownRoots) $Snapshot 'Update-CaseDescendants')) {
    $id = [int]$e.ProcessId
    $created = $e.CreationDate.ToUniversalTime()
    $list = $script:caseDescendants[$id]
    if ($null -eq $list) { $list = [System.Collections.Generic.List[object]]::new(); $script:caseDescendants[$id] = $list }
    $known = $false
    foreach ($rec in $list) { if ($rec.Created.Ticks -eq $created.Ticks) { $known = $true; break } }
    if (-not $known) { $list.Add([pscustomobject]@{ Created = $created; Gone = $null }) }
  }
}

# The creation time, in UTC, of the process that runs now with a root's PID, when it is within 1 ms of the
# root's (#0311; D141 A12); $null when no process runs with the PID, when the one that does was created at
# another time (the PID was reused), or when a Process root has exited. The PID's process is opened once,
# and its running state and its creation time are read through that one handle
# (AgentspaceTest.ProcessIdentity), so the two answers are of one process. A process this one may not open
# is read by its PID from Win32_Process instead, ProcessId and CreationDate alone: no entry there is no
# process, and an entry with no CreationDate throws, as does a read that fails, so neither is ever taken
# for no process. A PID alone throws, as every root check does (Get-RootIdentity), with
# a message that starts with $Caller.
function Get-LiveStartTime($Root, [string]$Caller = 'Get-LiveStartTime') {
  if ($Root -is [Diagnostics.Process]) {
    $exited = try { $Root.HasExited } catch { $false }
    if ($exited) { return $null }
  }
  $r = Get-RootIdentity $Root $Caller
  $ticks = [AgentspaceTest.ProcessIdentity]::RunningCreationUtcTicks($r.Id)
  if ($ticks -eq -1) { return $null }
  if ($ticks -ge 0) { $start = [DateTime]::new($ticks, [DateTimeKind]::Utc) }
  else {
    $c = @(Get-CimInstance -ClassName Win32_Process -Filter "ProcessId=$($r.Id)" -Property ProcessId,CreationDate -ErrorAction Stop) | Select-Object -First 1
    if ($null -eq $c) { return $null }
    if ($null -eq $c.CreationDate) { throw "$Caller read a process at the root's PID with no creation time, so the read failed." }
    $start = $c.CreationDate.ToUniversalTime()
  }
  $same = [Math]::Abs(($start - $r.StartTime).TotalMilliseconds) -lt 1
  if (-not $same) { return $null }
  $start
}

# Whether the process a root names is running (#0311; D141 A12). A root is a Process object the case
# started, with its handle taken, or New-OwnRoot's PID and creation time. It is alive only when a process
# runs with the root's PID now and was created within 1 ms of the root's creation time (Get-LiveStartTime),
# so a PID that another process took reads not alive, and so does a Process root that has exited. A PID
# alone, an int or a string of digits, MUST NOT be read as a root: it throws a message that starts
# "Test-Alive refuses a PID alone", and so does anything else that is not a root.
function Test-Alive($Root) { $null -ne (Get-LiveStartTime $Root 'Test-Alive') }

# Whether the holder a record names (its pid and its process_started_at, ConvertTo-RecordRoot) is running,
# by Test-Alive. A record that names no root (none at all, or no PID or creation time of the records'
# shape) is not alive.
function Test-RecordAlive($Record) {
  $root = ConvertTo-RecordRoot $Record
  if ($null -eq $root) { return $false }
  Test-Alive $root
}

# The command line of one process already found in a root's tree (a snapshot entry), read on its own,
# and used only when the creation time read with it equals the snapshot's; '' otherwise.
function Get-OwnCommandLine($Entry) {
  if ($null -eq $Entry -or $null -eq $Entry.CreationDate) { return '' }
  $id = [int]$Entry.ProcessId
  $c = try { @(Get-CimInstance -ClassName Win32_Process -Filter "ProcessId=$id" -Property ProcessId,CreationDate,CommandLine) | Select-Object -First 1 } catch { $null }
  if ($null -eq $c -or $null -eq $c.CreationDate -or [int]$c.ProcessId -ne $id) { return '' }
  if ($c.CreationDate.ToUniversalTime() -ne $Entry.CreationDate.ToUniversalTime()) { return '' }
  [string]$c.CommandLine
}

# The snapshot entries of the roots' trees, roots first. A root is in its tree only when the snapshot
# holds its PID with a creation time within 1 ms of the root's; one whose time differs is not walked, and
# nothing below it is in the tree. A pinned root that has exited, a Process root or one that carries a held
# pin (Get-RootIdentity), is walked from its pinned PID: a process whose parent's PID is that PID and that
# was created no earlier than it (its WalkFrom, the pin's own creation time when it has one) can only be its
# child. A dead root that is not pinned is never walked
# (#0309, pin note P7, item 3): its PID may have been reused by a process that also ended.
# Below a root, a process is in the tree when its parent is, and it was created no earlier than that
# parent. -SparingHolders leaves out every holder below a root, and what is below it.
function Get-OwnTree([object[]]$Roots, [object[]]$Snapshot, [string]$Caller, [switch]$SparingHolders) {
  $byId = @{}
  $kids = @{}
  foreach ($e in @($Snapshot)) {
    if ($null -eq $e -or $null -eq $e.CreationDate) { continue }
    $byId[[int]$e.ProcessId] = $e
    $pp = [int]$e.ParentProcessId
    if (-not $kids.ContainsKey($pp)) { $kids[$pp] = [System.Collections.Generic.List[object]]::new() }
    $kids[$pp].Add($e)
  }
  $tree = [System.Collections.Generic.List[object]]::new()
  $seen = [System.Collections.Generic.HashSet[int]]::new()
  $walk = [System.Collections.Generic.List[object]]::new()
  foreach ($root in @($Roots)) {
    $r = Get-RootIdentity $root $Caller
    $live = $byId[$r.Id]
    if ($null -ne $live) {
      $created = $live.CreationDate.ToUniversalTime()
      if ([Math]::Abs(($created - $r.StartTime).TotalMilliseconds) -ge 1) { continue }
      if ($seen.Add($r.Id)) { $tree.Add($live); $walk.Add([pscustomobject]@{ Id = $r.Id; Created = $created }) }
    } elseif ($r.Pinned) {
      $walk.Add([pscustomobject]@{ Id = $r.Id; Created = $r.WalkFrom })
    }
  }
  for ($i = 0; $i -lt $walk.Count; $i++) {
    $up = $walk[$i]
    if (-not $kids.ContainsKey($up.Id)) { continue }
    foreach ($c in $kids[$up.Id]) {
      $cid = [int]$c.ProcessId
      if ($cid -eq $up.Id -or $seen.Contains($cid)) { continue }
      $created = $c.CreationDate.ToUniversalTime()
      if ($created -lt $up.Created) { continue }
      if ($SparingHolders -and (Test-HolderLine (Get-OwnCommandLine $c))) { continue }
      $null = $seen.Add($cid)
      $tree.Add($c)
      $walk.Add([pscustomobject]@{ Id = $cid; Created = $created })
    }
  }
  $tree.ToArray()
}

# The command line of a root, read only when the root is alive with its creation time; '' otherwise.
# $null gives ''.
function Get-CommandLine($Root) {
  if ($null -eq $Root) { return '' }
  $r = Get-RootIdentity $Root 'Get-CommandLine'
  $entry = @(Get-OwnTree @($Root) (Get-ProcessSnapshot) 'Get-CommandLine') | Where-Object { [int]$_.ProcessId -eq $r.Id } | Select-Object -First 1
  Get-OwnCommandLine $entry
}

# The PIDs of every process below the roots, in their trees (Get-OwnTree), the roots themselves left out.
function Get-DescendantPids([object[]]$Root) {
  $ids = [System.Collections.Generic.HashSet[int]]::new()
  foreach ($r in @($Root)) { $null = $ids.Add((Get-RootIdentity $r 'Get-DescendantPids').Id) }
  @(Get-OwnTree $Root (Get-ProcessSnapshot) 'Get-DescendantPids' | ForEach-Object { [int]$_.ProcessId } | Where-Object { -not $ids.Contains($_) })
}

# ---- The run's roots ----
#
# Every root the run learns of, kept for the whole run so that the cleanup finds every case's processes:
# each process a case starts (Register-OwnRoot), each record in the current case's state folder that
# names a PID and its creation time (a holder's, the box's or another host's), each launch result a
# watcher on that folder keeps (the launcher writes the holder's PID and creation time into it, and a
# holder that no record names is still found by it), and each line of a root file a case registers.
$script:ownRoots = [System.Collections.Generic.List[object]]::new()
$script:ownRootKeys = [System.Collections.Generic.HashSet[string]]::new()
$script:recordDirs = [System.Collections.Generic.List[string]]::new()
$script:resultCaptures = [System.Collections.Generic.List[object]]::new()
$script:rootFiles = [System.Collections.Generic.List[string]]::new()

# Keeps a root for the run. A Process object is kept with the handle it holds, so its PID stays pinned, and
# so is a root that carries a held pin (a claim's, Register-ClaimRoot). Any other root is pinned as it is
# registered (#0309, pin note P7): its PID is opened at once, and the handle is kept, for the run, only when
# the process runs and was created within 1 ms of the root's creation time; otherwise the root is kept
# unpinned. A root is registered once, so one first read while its process was gone stays unpinned.
function Register-OwnRoot($Root) {
  $r = Get-RootIdentity $Root 'Register-OwnRoot'
  if (-not $script:ownRootKeys.Add("$($r.Id)|$($r.StartTime.Ticks)|$($r.Pinned)")) { return }
  if ($Root -is [Diagnostics.Process]) { $script:ownRoots.Add([pscustomobject]@{ Id = $r.Id; StartTime = $r.StartTime; Process = $Root }); return }
  $kept = New-OwnRoot -Id $r.Id -StartTime $r.StartTime
  $carried = @('Pin', 'Process' | ForEach-Object { $Root.psobject.Properties[$_] } | Where-Object { $null -ne $_ -and $null -ne $_.Value })
  if ($r.Pinned -and $carried.Count -gt 0) {
    foreach ($c in $carried) { $kept | Add-Member -NotePropertyName $c.Name -NotePropertyValue $c.Value }
  } else {
    $pin = [AgentspaceTest.ProcessPin]::Open($r.Id)
    if ($null -ne $pin) {
      if ([Math]::Abs($pin.CreationUtcTicks - $r.StartTime.Ticks) -lt 10000) { $kept | Add-Member -NotePropertyName Pin -NotePropertyValue $pin }
      else { $pin.Release() }
    }
  }
  $script:ownRoots.Add($kept)
}

# A time as the records write it (YYYY-MM-DDTHH:MM:SS.fffZ), as a UTC DateTime, or $null.
function ConvertFrom-RecordTime($Text) {
  if (-not ($Text -is [string]) -or $Text -cnotmatch '\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d{1,7})?Z\z') { return $null }
  $t = [DateTime]::MinValue
  if ([DateTime]::TryParse($Text, $ci, [Globalization.DateTimeStyles]::AdjustToUniversal -bor [Globalization.DateTimeStyles]::AssumeUniversal, [ref]$t)) { $t } else { $null }
}

# The root a holder record or a launch result names (its pid and its process_started_at), or $null.
function ConvertTo-RecordRoot($Record) {
  if (-not ($Record -is [System.Collections.IDictionary])) { return $null }
  $p = $Record['pid']
  if (-not ($p -is [int] -or $p -is [long]) -or $p -le 0 -or $p -gt [int]::MaxValue) { return $null }
  $t = ConvertFrom-RecordTime $Record['process_started_at']
  if ($null -eq $t) { return $null }
  New-OwnRoot -Id ([int]$p) -StartTime $t
}

function Register-RecordRoot($Record) {
  $r = ConvertTo-RecordRoot $Record
  if ($null -ne $r) { Register-OwnRoot $r }
}

function ConvertFrom-JsonBytes([byte[]]$Bytes) {
  try { [Text.UTF8Encoding]::new($false).GetString($Bytes) | ConvertFrom-Json -AsHashtable -DateKind String } catch { $null }
}

# A root file: one line per root, "<pid> <creation time as the records write it>", written by a
# process the case made, for itself. Read shared. Returns Read (missing, unreadable or ok), Why (for
# missing and unreadable) and Roots (the roots of the lines of that shape). It is unreadable when it
# cannot be opened and read, when it holds a line of another shape, or when it holds no line.
function Read-OwnRootFileText([string]$Path) {
  if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return [pscustomobject]@{ Read = 'missing'; Why = 'it does not exist'; Roots = @() } }
  try {
    $fs = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    try { $text = [IO.StreamReader]::new($fs, [Text.Encoding]::ASCII).ReadToEnd() } finally { $fs.Dispose() }
  } catch { return [pscustomobject]@{ Read = 'unreadable'; Why = 'it could not be opened and read'; Roots = @() } }
  $roots = [System.Collections.Generic.List[object]]::new()
  $other = 0
  foreach ($l in ($text -split "`r?`n")) {
    if ($l -eq '') { continue }
    $root = $null
    if ($l -cmatch '\A(\d{1,10}) (\S+)\z') {
      $idText = $Matches[1]
      $t = ConvertFrom-RecordTime $Matches[2]
      if ($null -ne $t -and [long]$idText -gt 0 -and [long]$idText -le [int]::MaxValue) { $root = New-OwnRoot -Id ([int]$idText) -StartTime $t }
    }
    if ($null -ne $root) { $roots.Add($root) } else { $other++ }
  }
  if ($other -gt 0) { return [pscustomobject]@{ Read = 'unreadable'; Why = "it holds $other line(s) that are not ""<pid> <creation time>"""; Roots = $roots.ToArray() } }
  if ($roots.Count -eq 0) { return [pscustomobject]@{ Read = 'unreadable'; Why = 'it holds no line'; Roots = @() } }
  [pscustomobject]@{ Read = 'ok'; Why = ''; Roots = $roots.ToArray() }
}

# The roots of a root file's lines of the right shape (Read-OwnRootFileText).
function Read-OwnRootFile([string]$Path) { @((Read-OwnRootFileText $Path).Roots) }

# Each root file a case registered (Register-OwnRootFile), by path: the name its reasons give it, the
# outcome of its last read (Read and Why, as Read-OwnRootFileText gives them), and the check of each line
# it held (Lines, by "<pid>|<ticks>"): matched (the PID ran with the creation time the line holds),
# differs (the PID ran with another creation time) or not running. A line's check is made at its first
# read, against a snapshot taken after that read, and never changed, so that a PID reused later is never
# taken for the process the line named (R12, item 2).
$script:rootFileChecks = @{}

# Names a root file for the run to read whenever it gathers its roots, and to check at its end
# (Get-OwnRootFileProblems). -Name is what a reason calls it, such as "G1's guard-self.log".
function Register-OwnRootFile([string]$Path, [string]$Name = '') {
  if ($script:rootFiles.Contains($Path)) { return }
  $script:rootFiles.Add($Path)
  $label = if ($Name) { $Name } else { [IO.Path]::GetFileName($Path) }
  $script:rootFileChecks[$Path] = [pscustomobject]@{ Name = $label; Read = 'missing'; Why = 'it does not exist'; Lines = [System.Collections.Generic.Dictionary[string, string]]::new() }
}

# Reads each registered root file of $Paths, records the outcome and checks each new line (above), and
# returns the roots the files name. One snapshot serves every new line; a snapshot that holds no process
# (the read failed) settles no line.
function Update-OwnRootFileChecks([string[]]$Paths) {
  $times = $null
  foreach ($path in @($Paths)) {
    $st = $script:rootFileChecks[$path]
    if ($null -eq $st) { continue }
    $c = Read-OwnRootFileText $path
    $st.Read = $c.Read
    $st.Why = $c.Why
    foreach ($r in @($c.Roots)) {
      $key = "$($r.Id)|$($r.StartTime.Ticks)"
      if ($st.Lines.ContainsKey($key)) { continue }
      if ($null -eq $times) {
        $times = @{}
        foreach ($e in @(Get-ProcessSnapshot)) { if ($null -ne $e -and $null -ne $e.CreationDate) { $times[[int]$e.ProcessId] = $e.CreationDate.ToUniversalTime() } }
      }
      if ($times.Count -eq 0) { continue }
      $t = $times[$r.Id]
      $st.Lines[$key] = if ($null -eq $t) { 'not running' } elseif ([Math]::Abs(($t - $r.StartTime).TotalMilliseconds) -lt 1) { 'matched' } else { 'differs' }
    }
    $c.Roots
  }
}

# The check of a registered root file's lines for one PID: matched when any of them matched, else
# differs, else not running, else absent (no line names the PID, or the file is not registered).
function Get-OwnRootFileLineCheck([string]$Path, [int]$Id) {
  $st = $script:rootFileChecks[$Path]
  if ($null -eq $st) { return 'absent' }
  $found = @($st.Lines.Keys | Where-Object { $_ -cmatch "\A$Id\|" } | ForEach-Object { $st.Lines[$_] })
  foreach ($v in 'matched', 'differs', 'not running') { if ($found -ccontains $v) { return $v } }
  'absent'
}

# The problems of every registered root file, each one sentence that names the file and says why, after
# one more read of each: a file that is missing or unreadable, and a line that names a PID which ran with
# another creation time. A root file is the only way the run finds the process that wrote it, so while one
# of these holds the run cannot say that it left no process behind (R12, item 2). No path is printed.
function Get-OwnRootFileProblems {
  $null = Update-OwnRootFileChecks @($script:rootFiles)
  foreach ($path in @($script:rootFiles)) {
    $st = $script:rootFileChecks[$path]
    if ($st.Read -ceq 'missing') { "$($st.Name) is missing ($($st.Why)), so the process that was to record itself in it cannot be found or stopped." }
    elseif ($st.Read -cne 'ok') { "$($st.Name) is unreadable ($($st.Why)), so the process that was to record itself in it cannot be found or stopped." }
    $differs = @($st.Lines.Keys | Where-Object { $st.Lines[$_] -ceq 'differs' } | ForEach-Object { ($_ -split '\|')[0] })
    if ($differs.Count -gt 0) { "$($st.Name) names PID $($differs -join ', '), which ran with a creation time other than the one recorded, so its line is not that process's and the process it recorded cannot be found." }
  }
}

# Gathers the roots that the records, the launch results and the root files name.
function Update-RunRoots {
  foreach ($dir in @($script:recordDirs)) {
    $paths = try { [IO.Directory]::GetFiles($dir, 'board-holder*.json') } catch { @() }
    foreach ($path in $paths) {
      if ([IO.Path]::GetFileName($path) -cnotmatch '\Aboard-holder(\..+)?\.json\z') { continue }
      try {
        $fs = [IO.File]::Open($path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
        try { $ms = [IO.MemoryStream]::new(); $fs.CopyTo($ms); $bytes = $ms.ToArray() } finally { $fs.Dispose() }
      } catch { continue }
      Register-RecordRoot (ConvertFrom-JsonBytes $bytes)
    }
  }
  foreach ($cap in @($script:resultCaptures)) { Register-CapturedRoots $cap.Snapshot() $cap }
  foreach ($r in @(Update-OwnRootFileChecks @($script:rootFiles))) { Register-OwnRoot $r }
}

# The roots of the files a watcher kept: each launch result's, and, given the case's own watcher as
# $Capture, each claim's (Register-ClaimRoot).
function Register-CapturedRoots($Pairs, $Capture = $null) {
  foreach ($kv in @($Pairs)) {
    if ([string]$kv.Key -cmatch '\Aboard-holder-launch\.[0-9a-f]{32}\.result\.json\z') { Register-RecordRoot (ConvertFrom-JsonBytes $kv.Value) }
    if ($null -ne $Capture -and [string]$kv.Key -cmatch '\Aboard-holder-launch\.([0-9a-f]{32})\.claim\z') { Register-ClaimRoot $Capture $Matches[1] }
  }
}

# A launcher's claim as a root (#0309, pin note P8). The case's watcher pinned the PID a claim
# "launcher <pid>" names when it kept the claim. The pin is kept, and the claim's launcher is a root, only
# when the pinned process was created between its request's creation time and its claim's, each within
# 1 ms: the launcher was running when it created its claim, so a process at its PID created no later than
# the claim is the launcher, and one created before the request is not, since the pass writes the request
# before the launcher is created (keeper.md, "Starting a holder"). A claim whose request the watcher did not
# keep is no root, and its pin is released, as is a pin outside the bounds.
function Register-ClaimRoot($Capture, [string]$Token) {
  $claimName = "board-holder-launch.$Token.claim"
  $pin = $Capture.ClaimPin($claimName)
  if ($null -eq $pin -or -not $pin.IsHeld) { return }
  $tClaim = $Capture.CreatedTicks($claimName)
  $tRequest = $Capture.CreatedTicks("board-holder-launch.$Token.json")
  if ($tClaim -lt 0 -or $tRequest -lt 0) { $pin.Release(); return }
  $c = $pin.CreationUtcTicks
  $afterRequest = $c -ge $tRequest - 10000
  $beforeClaim = $c -le $tClaim + 10000
  if (-not ($afterRequest -and $beforeClaim)) { $pin.Release(); return }
  Register-OwnRoot ([pscustomobject]@{ Id = $pin.Id; StartTime = [DateTime]::new($c, [DateTimeKind]::Utc); Pin = $pin })
}

# The case's watcher of launch results (R12, item 4): it looks every 100 ms and never faster, and it is
# stopped and joined when the case ends (Stop-RunProcesses, which every case's cleanup calls), or at the
# latest when the next case's home is made. $script:caseWatches holds every watcher made for the current
# case, running or ended, for Get-CaseRootWatches.
$script:caseWatchIntervalMs = 100
$script:caseWatchDir = $null
$script:caseWatches = [System.Collections.Generic.List[object]]::new()

# Starts a watcher on the case's state folder.
function Start-CaseRootWatchThread {
  $cap = [AgentspaceTest.FileCapture]::new($script:caseWatchDir, $script:caseWatchIntervalMs, $true)
  $cap.Start()
  $script:resultCaptures.Add($cap)
  $script:caseWatches.Add($cap)
}

# Stops every running watcher and joins its thread, then keeps the roots of the launch results it caught.
function Stop-CaseRootWatch {
  foreach ($cap in @($script:resultCaptures)) {
    $caught = $cap.Stop()
    Register-CapturedRoots ($caught.ToArray()) $cap
  }
  $script:resultCaptures.Clear()
}

# Starts the case's watcher again when a keeper starts after a cleanup in the middle of the case
# (Stop-RunProcesses) stopped it; a watcher that runs is left as it is.
function Resume-CaseRootWatch {
  if ($null -eq $script:caseWatchDir -or $script:resultCaptures.Count -gt 0) { return }
  Start-CaseRootWatchThread
}

# The current case's watchers, running or ended: IntervalMs and IsAlive of each.
function Get-CaseRootWatches {
  @($script:caseWatches | ForEach-Object { [pscustomobject]@{ IntervalMs = $_.IntervalMs; IsAlive = $_.IsAlive } })
}

# Called by New-CaseHome: gathers the last case's roots, stops its watcher if it still runs, and watches
# the new case's state folder for launch results.
function Start-CaseRootWatch([string]$StateDir) {
  Update-RunRoots
  Stop-CaseRootWatch
  $script:recordDirs.Clear()
  $script:recordDirs.Add($StateDir)
  $script:caseWatchDir = $StateDir
  $script:caseWatches.Clear()
  Start-CaseRootWatchThread
}

# Every root the run knows of, gathered afresh.
function Get-RunRoots {
  Update-RunRoots
  $script:ownRoots.ToArray()
}

# Waits until the condition holds, or the deadline passes. A process the check started, when given,
# ends the wait early once it has exited and the condition still does not hold.
function Wait-Until([scriptblock]$Condition, [int]$Seconds = 30, $Process = $null) {
  $deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
  while ([DateTime]::UtcNow -lt $deadline) {
    if (& $Condition) { return $true }
    if ($null -ne $Process -and $Process.HasExited) { return [bool](& $Condition) }
    Start-Sleep -Milliseconds 100
  }
  [bool](& $Condition)
}

# A holder is a process whose command line is this run's stub with the holder's arguments (keeper.md,
# "The holder command"); the keeper's own command line holds the stub's path but not those arguments.
# The started form and the earlier form both hold ExitOnForwardFailure=yes, so both are found.
function Test-HolderLine([string]$CommandLine) {
  [bool]($CommandLine -and $CommandLine.Contains($temp) -and $CommandLine.Contains('ExitOnForwardFailure=yes'))
}

# The holders in the roots' trees (Get-OwnTree): each process there whose own command line, read on its
# own (Get-OwnCommandLine), is a holder's. With no -Root, the run's roots (Get-RunRoots). Returns
# objects with ProcessId, ParentProcessId, CreationDate and CommandLine.
function Get-HolderProcesses([object[]]$Root) {
  if (-not $PSBoundParameters.ContainsKey('Root')) { $Root = @(Get-RunRoots) }
  @(foreach ($e in @(Get-OwnTree $Root (Get-ProcessSnapshot) 'Get-HolderProcesses')) {
      $cl = Get-OwnCommandLine $e
      if (Test-HolderLine $cl) { [pscustomobject]@{ ProcessId = [int]$e.ProcessId; ParentProcessId = [int]$e.ParentProcessId; CreationDate = $e.CreationDate; CommandLine = $cl } }
    })
}

# Stops the roots' trees (Get-OwnTree), leaves first. A root is a Process object the case started, or
# New-OwnRoot; a PID alone is refused with a throw, before anything is stopped. A root whose creation
# time differs from the one given by 1 ms or more is not stopped, and nothing below it is stopped
# through it. Every process is pinned by a handle and its start time checked against the snapshot
# again before it is stopped, so a reused PID is never stopped. The one process whose DACL a case
# locked, if it is in the tree, gets its right back first, through the handle the case kept and only
# when its start time matches (Unlock-LockedProcess); no other process's DACL is touched.
# -SparingHolders leaves every holder below a root, and what is below it, running: a keeper that is
# killed MUST leave its holder.
function Stop-OwnTree([object[]]$Roots, [switch]$SparingHolders) {
  foreach ($r in @($Roots)) { $null = Get-RootIdentity $r 'Stop-OwnTree' }
  if (@($Roots).Count -eq 0) { return }
  $tree = @(Get-OwnTree $Roots (Get-ProcessSnapshot) 'Stop-OwnTree' -SparingHolders:$SparingHolders)
  for ($i = $tree.Count - 1; $i -ge 0; $i--) {
    $m = $tree[$i]
    Unlock-LockedProcess ([int]$m.ProcessId) $m.CreationDate
    try {
      $p = [Diagnostics.Process]::GetProcessById([int]$m.ProcessId)
      $null = $p.Handle
      if ([Math]::Abs(($p.StartTime.ToUniversalTime() - $m.CreationDate.ToUniversalTime()).TotalMilliseconds) -lt 1) { $p.Kill() }
    } catch { }
  }
}

# The processes of the roots' trees that are running (Get-OwnTree), as snapshot entries; reads no
# command line. With no -Root, the run's roots (Get-RunRoots): the run's own cleanup.
function Get-RunProcesses([object[]]$Root) {
  if (-not $PSBoundParameters.ContainsKey('Root')) { $Root = @(Get-RunRoots) }
  @(Get-OwnTree $Root (Get-ProcessSnapshot) 'Get-RunProcesses')
}

# ---- What a case may have left: its own, and possibly left behind (#0309; D141 A12; the pin note P1 to P6) ----
#
# Get-CaseLeftovers classifies one snapshot (Get-ProcessSnapshot: the three properties, no filter) against
# the run's roots and the case's window, and ends nothing. Own, class (a): the roots' trees (Get-OwnTree),
# a pinned dead root's children among them. PossiblyLeftBehind, class (b): each process outside those trees
# that was created in the case's window and whose parent is gone (no process has its parent's PID, or the
# one that has it was created after it, so the PID was reused), with the processes below it as one group.
# Everything else, class (c), is left alone: a process created before the window, or one whose parent runs
# and is not the case's. Class (b) MUST NOT be ended by any helper: it can be anything of Terry's started in
# the window. A snapshot that cannot be read throws, and nothing is classified from it (R18, P9).
# Each class (b) group carries Tied (E1.4-T01-S04, #0392; D144 C11, as the architect ruled it): true when a
# record of the run's own processes (Update-CaseDescendants) at its head's parent PID was created no later than
# the head, and either is not yet gone or went no earlier than 1 ms before the head was created, since a child is
# never born after its parent ended. Get-CaseLeftovers keeps no state of its own and remembers no group's tie; its
# snapshot updates the record, as every snapshot does. Every class (b) group is still returned, tied or not. A
# tied head is still never ended unless A12 ties it to a pinned root. $script:caseLeftoverCounted holds each
# untied head once per run, by "<PID>|<ticks>".
$script:caseLeftoverSeen = [System.Collections.Generic.HashSet[string]]::new()
$script:caseLeftoverReports = [System.Collections.Generic.List[object]]::new()
$script:caseLeftoverCounted = [System.Collections.Generic.HashSet[string]]::new()

function Get-CaseLeftovers([object[]]$Roots) {
  if (-not $PSBoundParameters.ContainsKey('Roots')) { $Roots = @(Get-RunRoots) }
  $leftSnap = @(Get-ProcessSnapshot)
  $own = @(Get-OwnTree $Roots $leftSnap 'Get-CaseLeftovers')
  $ownIds = [System.Collections.Generic.HashSet[int]]::new()
  foreach ($e in $own) { $null = $ownIds.Add([int]$e.ProcessId) }
  $byId = @{}
  $kids = @{}
  foreach ($e in $leftSnap) {
    if ($null -eq $e -or $null -eq $e.CreationDate) { continue }
    $byId[[int]$e.ProcessId] = $e
    $pp = [int]$e.ParentProcessId
    if (-not $kids.ContainsKey($pp)) { $kids[$pp] = [System.Collections.Generic.List[object]]::new() }
    $kids[$pp].Add($e)
  }
  $from = $script:caseWindowStart
  $groups = [System.Collections.Generic.List[object]]::new()
  foreach ($e in @($byId.Values)) {
    $id = [int]$e.ProcessId
    if ($ownIds.Contains($id)) { continue }
    $born = $e.CreationDate.ToUniversalTime()
    $inWindow = $null -ne $from -and $born -ge $from.AddMilliseconds(-1)
    if (-not $inWindow) { continue }
    $parent = $byId[[int]$e.ParentProcessId]
    $parentGone = $null -eq $parent -or $parent.CreationDate.ToUniversalTime() -gt $born
    if (-not $parentGone) { continue }
    $tied = @($script:caseDescendants[[int]$e.ParentProcessId] | Where-Object { $null -ne $_ -and $_.Created -le $born -and ($null -eq $_.Gone -or $born -le $_.Gone.AddMilliseconds(1)) }).Count -gt 0
    $below = [System.Collections.Generic.List[int]]::new()
    $walk = [System.Collections.Generic.List[object]]::new()
    $walk.Add([pscustomobject]@{ Id = $id; Born = $born })
    for ($i = 0; $i -lt $walk.Count; $i++) {
      $up = $walk[$i]
      if (-not $kids.ContainsKey($up.Id)) { continue }
      foreach ($c in $kids[$up.Id]) {
        $cid = [int]$c.ProcessId
        if ($cid -eq $up.Id -or $cid -eq $id -or $ownIds.Contains($cid) -or $below.Contains($cid)) { continue }
        $cBorn = $c.CreationDate.ToUniversalTime()
        if ($cBorn -lt $up.Born) { continue }
        $below.Add($cid)
        $walk.Add([pscustomobject]@{ Id = $cid; Born = $cBorn })
      }
    }
    $groups.Add([pscustomobject]@{ ProcessId = $id; ParentProcessId = [int]$e.ParentProcessId; CreationDate = $born; Below = $below.ToArray(); Tied = $tied })
  }
  [pscustomobject]@{ Own = $own; PossiblyLeftBehind = $groups.ToArray() }
}

# Classifies each class (b) group once per run, when first found (pin note P6; the architect's ruling, Q3;
# E1.4-T01-S04, #0392; D144 C11). A tied group gets one warning line that carries the group's PID, the seconds
# from the case's start to its creation and the case's ordinal, and nothing else, through the run's mask. It
# fails nothing. It is written to the host, not to the pipeline, so a caller that keeps Stop-RunProcesses's
# output gets none, and it is kept in $script:caseLeftoverReports for a check to read. An untied group gets no
# line of its own: it is added to $script:caseLeftoverCounted, which Write-CaseLeftoverCount prints as a count.
function Write-CaseLeftovers($Groups) {
  foreach ($g in @($Groups)) {
    if ($null -eq $g) { continue }
    $born = $g.CreationDate.ToUniversalTime()
    $key = "$([int]$g.ProcessId)|$($born.Ticks)"
    if (-not $script:caseLeftoverSeen.Add($key)) { continue }
    if (-not $g.Tied) { $null = $script:caseLeftoverCounted.Add($key); continue }
    $seconds = if ($null -ne $script:caseWindowStart) { ($born - $script:caseWindowStart).TotalSeconds } else { 0 }
    $line = ConvertTo-ConformanceMasked "Possibly left behind: PID $([int]$g.ProcessId), created $($seconds.ToString('0.0', $ci)) s into case $($script:caseOrdinal) of this run, whose parent was one of the run's own processes and has ended. It was not ended."
    $script:caseLeftoverReports.Add([pscustomobject]@{ ProcessId = [int]$g.ProcessId; CreationDate = $born; Line = $line })
    Write-Host $line
  }
}

# The count line (E1.4-T01-S04, #0392; D144 C11, as the architect ruled it, Q5 and Q7): how many processes born
# in a case's window, whose parent is gone, could not be tied to the case, its noun agreeing with the count.
function Format-CaseLeftoverCount([int]$Count) {
  $noun = if ($Count -eq 1) { 'process' } else { 'processes' }
  "$Count $noun born in the window whose parent is gone could not be tied to the case; none was ended."
}

# Prints the count line once, a count of 0 included, so that a missing line means the check did not run. Each
# of the keeper lane's files calls it once, just before its exit, so it comes before the summary line, which
# scripts\run-conformance-files.ps1 reads alone. It counts the run's untied heads ($script:caseLeftoverCounted).
function Write-CaseLeftoverCount {
  Write-Host (Format-CaseLeftoverCount -Count $script:caseLeftoverCounted.Count)
}

# Stops the case's watcher of launch results and joins it, then stops every tree of the run's roots, and
# waits up to 30 seconds for them to be gone. Every case's cleanup calls it, so the watcher never outlives
# its case (R12, item 4). Then it reads what the case may have left from a fresh snapshot
# (Get-CaseLeftovers) and reports class (b) (Write-CaseLeftovers), ending none of it. A snapshot that cannot
# be read throws, here as everywhere (R18; the architect's ruling, Q5): the file ends with exit 1.
function Stop-RunProcesses {
  Update-RunRoots
  Stop-CaseRootWatch
  $roots = @(Get-RunRoots)
  if ($roots.Count -gt 0) { Stop-OwnTree -Roots $roots }
  Wait-Until { (Get-RunProcesses -Root @(Get-RunRoots)).Count -eq 0 } 30 | Out-Null
  $left = Get-CaseLeftovers -Roots @(Get-RunRoots)
  Write-CaseLeftovers $left.PossiblyLeftBehind
}

# True when a command line is ping's: the stub's child.
function Test-PingLine([string]$CommandLine) { $CommandLine -match '(?i)(\A|[\\"\s])ping(\.exe)?("|\s|\z)' }

# A test that needs a current holder creates the same claim as a watching keeper.
# The stub binds nothing. Only the keeper listens, in the case's own state folder.
function New-HolderPort([string]$Name) {
  $dir = Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $env:AGENTSPACE_STATE_DIR 'line-ports')
  [void][IO.Directory]::CreateDirectory($dir)
  for ($attempt = 0; $attempt -lt 64; $attempt++) {
    $port = Get-Random -Minimum 32768 -Maximum 49152
    $path = Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $dir "$port")
    if (Test-Path -LiteralPath $path) { continue }
    $socket = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, $port)
    try {
      try { $socket.Start() } catch [Net.Sockets.SocketException] { continue }
      [IO.File]::WriteAllText($path, "$Name`n")
      return $port
    } finally { $socket.Stop() }
  }
  throw 'No free test port was found.'
}

# A stand-in process started by the check itself: it is foreign to the keeper. Returns its PID, its
# start time as the record writes it, its children (the ping among them), each as a root (New-OwnRoot,
# with the creation time the snapshot gives it), and the Process object,
# whose handle pins the PID for as long as the object is held. The process is one of the run's roots.
# Its arguments are those of the holder a pass starts (keeper.md, "The holder command"), or, with
# -EarlierForm, those of the earlier form, the same without -o ConnectTimeout=120.
function Start-Stub([string]$Alias, [switch]$EarlierForm, [int]$Port = 0) {
  $options = @('-N', '-o', 'ExitOnForwardFailure=yes')
  if (-not $EarlierForm) { $options += @('-o', 'ConnectTimeout=120') }
  if ($Port) { $options += @('-R', "127.0.0.1:53148:127.0.0.1:$Port") }
  $p = Start-Process -FilePath $stub -ArgumentList ($options + $Alias) -PassThru -WindowStyle Hidden
  $null = $p.Handle
  Register-OwnRoot $p
  Wait-Until {
    @(Get-OwnTree @($p) (Get-ProcessSnapshot) 'Start-Stub' | Where-Object { [int]$_.ProcessId -ne $p.Id -and (Test-PingLine (Get-OwnCommandLine $_)) }).Count -gt 0
  } 30 | Out-Null
  $kids = @(Get-OwnTree @($p) (Get-ProcessSnapshot) 'Start-Stub' | Where-Object { [int]$_.ProcessId -ne $p.Id } | ForEach-Object { New-OwnRoot -Id ([int]$_.ProcessId) -StartTime $_.CreationDate })
  [pscustomobject]@{ Pid = $p.Id; Started = (Format-Utc $p.StartTime); Children = $kids; Process = $p }
}

# True when the process and every child recorded for it are alive, each by its root (Test-Alive): the
# stub by its Process object, and each child by its PID and the creation time the snapshot gave it.
function Test-TreeAlive($Process) {
  (Test-Alive $Process.Process) -and $Process.Children.Count -gt 0 -and @($Process.Children | Where-Object { Test-Alive $_ }).Count -eq $Process.Children.Count
}

# Starts the program under test with the arguments given, unchanged, and returns the process the check
# started. Output goes to files, never to a pipe, so a holder it starts cannot keep this run waiting.
function ConvertTo-ArgString([string[]]$Items) {
  ($Items | ForEach-Object { if ($_ -eq '' -or $_ -match '\s') { '"' + $_ + '"' } else { $_ } }) -join ' '
}

function Start-KeeperProcess([string[]]$KeeperArgs, [string]$Tag) {
  $out = Join-Path $env:AGENTSPACE_STATE_DIR "$Tag.out"
  $err = Join-Path $env:AGENTSPACE_STATE_DIR "$Tag.err"
  Resume-CaseRootWatch
  $p = Start-Process -FilePath $keeperCmd -ArgumentList (ConvertTo-ArgString $KeeperArgs) -PassThru -WindowStyle Hidden -RedirectStandardOutput (Assert-ConformancePath -ConformanceHome $runHome -Path $out) -RedirectStandardError (Assert-ConformancePath -ConformanceHome $runHome -Path $err)
  $null = $p.Handle
  Register-OwnRoot $p
  $p
}

# Runs one pass of the keeper and returns its exit code, or -999 when it did not end in time.
function Invoke-Keeper([string]$At) {
  $a = @('-SshExe', $stub)
  if ($At) { $a += @('-Now', $At) }
  $p = Start-KeeperProcess $a 'keeper'
  if (-not $p.WaitForExit(180000)) {
    Stop-OwnTree -Roots $p
    return -999
  }
  $p.ExitCode
}

function Test-LogLine([string]$Line, [string]$Action, [string]$LeaseId, [string]$Alias, $ProcessId) {
  $Line -cmatch ('\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ ' + $Action + ' lease=' + [regex]::Escape($LeaseId) + ' alias=' + [regex]::Escape($Alias) + ' pid=' + $ProcessId + '(\s|\z)')
}

# A running holder that the keeper would trust: a stub with the holder's arguments, and its record.
# -EarlierForm gives the stub the earlier form (Start-Stub).
function Start-TrustedHolder([string]$Letter, [switch]$EarlierForm, [switch]$Forward) {
  $port = if ($Forward) { New-HolderPort 'swimcoach' } else { 0 }
  $h = Start-Stub (Get-TestAlias $Letter) -EarlierForm:$EarlierForm -Port $port
  Write-Record $h.Pid $h.Started (Get-TestId $Letter) (Get-TestAlias $Letter) -Port $port
  $h
}

# ---- -Watch helpers ----

# A stand-in for ssh.exe that fails at once, and one that fails at once except its third start, which
# lives about 10 seconds first. Each counts its starts in a file beside itself, so no environment
# variable has to reach it. Both are written into the case's own state folder and exit by themselves.
# -EveryLife <n> makes every start live about n seconds instead (a ping of n + 1 echoes).
function New-FailStub([bool]$LongThird, [int]$EveryLife = 0) {
  $path = Join-Path $env:AGENTSPACE_STATE_DIR 'ssh-fail.cmd'
  $lines = @('@echo off', 'set "f=%~dp0starts.txt"', 'set n=0', 'if exist "%f%" set /p n=<"%f%"', 'set /a n+=1', '>"%f%" echo %n%',
    'echo stub-fail start %n% %*')
  if ($LongThird) { $lines += 'if %n%==3 ping -n 11 127.0.0.1 >nul' }
  if ($EveryLife -gt 0) { $lines += "ping -n $($EveryLife + 1) 127.0.0.1 >nul" }
  $lines += 'exit /b 1'
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path $path), (($lines -join "`r`n") + "`r`n"))
  $path
}

function Get-StartCount {
  $starts = Join-Path $env:AGENTSPACE_STATE_DIR 'starts.txt'
  if (-not (Test-Path -LiteralPath $starts)) { return 0 }
  try { [int](Get-Content -LiteralPath $starts -TotalCount 1) } catch { 0 }
}

# Starts the keeper with -Watch and returns the process the check started. The release grace is 95
# seconds by default, which would stretch every case that restarts a holder. Unless the case names
# -ReleaseGraceSeconds itself, or asks for the default with -DefaultGrace, the run gets a grace of 1
# second, shorter than every backoff these cases use. -Tag names the output files, so that two
# keepers started in one case do not share them.
function Start-Watch([string[]]$Extra, [string]$Ssh, [switch]$DefaultGrace, [string]$Tag = 'watch') {
  if (-not $DefaultGrace -and -not ($Extra -contains '-ReleaseGraceSeconds')) { $Extra = @($Extra) + @('-ReleaseGraceSeconds', '1') }
  Start-KeeperProcess (@('-SshExe', $Ssh, '-Watch') + $Extra) $Tag
}

# Waits for the process to end on its own; one that does not within the limit is stopped and gives -999.
function Wait-Watch($Process, [int]$Seconds = 240) {
  if (-not $Process.WaitForExit($Seconds * 1000)) { Stop-OwnTree -Roots $Process; return -999 }
  $Process.ExitCode
}

# The times of the log lines whose action is the given one, in order.
function Get-ActionTimes($Log, [string]$Action) {
  @($Log | Where-Object { $_ -cmatch ('\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ ' + $Action + '(\s|\z)') } | ForEach-Object { Get-LogTime $_ })
}

# The n of every "grace seconds=<n>" line, in order.
function Get-GraceSeconds($Log) {
  # swimcoach's host's grace lines, which carry its host= field (D128).
  @($Log | ForEach-Object { if ($_ -cmatch '\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ grace seconds=(\d+) host=swimcoach\z') { [int]$Matches[1] } })
}

# Stops a keeper the check started, once the case has seen what it needs.
function Stop-Watch($Process) { if (-not $Process.HasExited) { Stop-OwnTree -Roots $Process } }

function Get-LogTime([string]$Line) {
  if ($Line -cmatch '\A(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ) ') {
    [DateTime]::ParseExact($Matches[1], "yyyy-MM-dd'T'HH:mm:ss'Z'", $ci, [Globalization.DateTimeStyles]::AdjustToUniversal -bor [Globalization.DateTimeStyles]::AssumeUniversal)
  }
}

function Get-BackoffSeconds($Log) {
  @($Log | ForEach-Object { if ($_ -cmatch '\bbackoff seconds=(\d+)(\s|\z)') { [int]$Matches[1] } })
}

# Kills the keeper the check started, by the PID of the process it started and that process's own
# children (the program under test may be a wrapper over the keeper), and spares every holder, so
# that the holder it started lives on, as it does when the keeper is killed for real. The process
# object holds a handle, which pins the PID. Returns true when it was killed.
function Stop-KeeperOnly($Process) {
  try {
    $null = $Process.Handle
    if ($Process.HasExited) { return $false }
    Stop-OwnTree -Roots $Process -SparingHolders
    return $true
  } catch { return $false }
}

# The "another keeper is running" lines of a log.
function Get-OtherKeeperLines($Log) {
  @($Log | Where-Object { $_ -cmatch '\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ another keeper is running pid=(\d+|-)\z' })
}

# True when the line's PID field is the PID of a process the first keeper runs as, or - for a PID that
# could not be read. The first keeper is the process the check started or one of its descendants.
function Test-OtherKeeperPid([string]$Line, [int[]]$KeeperPids) {
  $Line -cmatch 'pid=(\d+|-)\z' -and ($Matches[1] -ceq '-' -or $KeeperPids -contains [int]$Matches[1])
}


# The launch files of one start (state.md, "A holder's launch files"): a request, a claim and a result
# sharing one token of 32 lowercase hex digits, matched case-sensitively (D35). Returns the first
# token for which all three names are in $Names, as an object with Token, Request, Claim and Result,
# or $null when no token has all three.
function Find-LaunchSet([string[]]$Names) {
    foreach ($n in $Names) {
        if ($n -cmatch '\Aboard-holder-launch\.([0-9a-f]{32})\.json\z') {
            $t = $Matches[1]
            $res = "board-holder-launch.$t.result.json"; $claim = "board-holder-launch.$t.claim"
            if (($Names -ccontains $res) -and ($Names -ccontains $claim)) {
                return [pscustomobject]@{ Token = $t; Request = $n; Claim = $claim; Result = $res }
            }
        }
    }
    return $null
}

# The registry modes (keeper.md, "Conformance cases for a host per project", H1). Every v0.06 case of
# the keeper runs with a registry that holds swimcoach's record alone (D128), written by the case into
# <USERPROFILE>\.agentspace\hosts.json of its throwaway home (-Registry Box). A missing registry reads as
# no records from v1.0-T04, so the keeper holds nothing and a v0.06 case has nothing to show with none
# (-Registry None, which writes no registry, is left for a case that shows exactly that). -Registry Both,
# the default of each keeper file, is -Registry Box run as a child process, and ends each result line
# with " [H1 registry=Box]", after the name (and after the reason of a FAIL or SKIPPED line), so that a
# name still starts with the spec section it enforces (conformance.md, the result-name rule).
$script:registryMode = 'None'
$script:boxRegistryJson = '{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"}]}'

# Called by each keeper file right after it dot-sources this one, with the file's own -Registry, its
# $PSCommandPath and its $PSBoundParameters. For None or Box it sets the mode and returns; for Both it
# runs the file once per mode, prints the combined summary line and exits with the worst code.
function Initialize-KeeperRegistryMode([string]$Registry, [string]$File, [hashtable]$Bound) {
  if ($Registry -ne 'Both') { $script:registryMode = $Registry; return }
  $pass = 0; $fail = 0; $skip = 0; $code = 0
  foreach ($mode in 'Box') {
    $childArgs = @('-NoProfile', '-File', $File, '-Registry', $mode)
    foreach ($k in $Bound.Keys) {
      if ($k -eq 'Registry') { continue }
      if ($Bound[$k] -is [System.Management.Automation.SwitchParameter]) { if ($Bound[$k].IsPresent) { $childArgs += "-$k" } }
      else { $childArgs += "-$k"; $childArgs += [string]$Bound[$k] }
    }
    & (Join-Path $PSHOME 'pwsh.exe') @childArgs 2>&1 | ForEach-Object {
      $line = [string]$_
      if ($line -match '^(\d+) passed, (\d+) failed, (\d+) skipped$') { $pass += [int]$Matches[1]; $fail += [int]$Matches[2]; $skip += [int]$Matches[3] }
      elseif ($line -match '^(PASS|FAIL|SKIPPED) ') { Write-Output "$(ConvertTo-ConformanceMasked $line) [H1 registry=$mode]" }
      else { Write-Output (ConvertTo-ConformanceMasked $line) }
    }
    $c = $LASTEXITCODE
    if ($c -eq 1 -or ($c -ne 0 -and $c -ne 2)) { $code = 1 } elseif ($c -eq 2 -and $code -eq 0) { $code = 2 }
  }
  if ($pass + $fail + $skip -gt 0) { Write-Output "$pass passed, $fail failed, $skip skipped" }
  exit $code
}

# With -Registry Box, writes the registry holding swimcoach's ordinary record alone (D128) into the case's home, at the
# path the keeper reads (keeper.md, Hosts). Each write is checked at the call.
function Write-CaseRegistry($CaseHome) {
  if ($script:registryMode -ne 'Box') { return }
  $dir = Join-Path $CaseHome.UserProfile '.agentspace'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $runHome -Path $dir) | Out-Null
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $dir 'hosts.json')), $script:boxRegistryJson + "`n")
}

# swimcoach's host's log lines, line for line as v0.06 wrote the box's, but for " host=swimcoach" at the
# end of every line of its turn (started, kept, stopped, lost, idle, rotated, and a failed that names a
# lease) and of its backoff and grace lines, whatever the registry mode (keeper.md, Log lines; D128). A
# line of the whole pass (skipped) carries none, and a failed line with lease=- MAY carry it, since it is
# a turn's when it does. Every line Read-LogLines returns is registered, and each file reports the
# problems at its end through Get-LogLineProblems.
$script:logLinesChecked = 0
$script:logLineProblems = [System.Collections.Generic.List[string]]::new()
$script:logLinesSeen = [System.Collections.Generic.HashSet[string]]::new()

function Register-LogLines($Lines) {
  foreach ($l in $Lines) {
    if (-not $script:logLinesSeen.Add([string]$l)) { continue }
    if ($l -notmatch '^\S+ (started|kept|stopped|lost|idle|failed|skipped|rotated|backoff|grace)( |$)') { continue }
    $action = $Matches[1]
    $body = ($l -split ' reason=', 2)[0]
    $script:logLinesChecked++
    $turn = $action -in 'started', 'kept', 'stopped', 'lost', 'idle', 'rotated' -or ($action -eq 'failed' -and $body -notmatch ' lease=- ')
    $holdOff = $action -in 'backoff', 'grace'
    $hasHost = $body -match ' host='
    $ends = if ($holdOff) { $body -match ' seconds=\d+ host=swimcoach$' } else { $body -match ' pid=\S+ host=swimcoach$' }
    if (($turn -or $holdOff) -and -not $ends) { $script:logLineProblems.Add("A $action line of swimcoach's host lacks its final host=swimcoach.") }
    elseif ($action -eq 'skipped' -and $hasHost) { $script:logLineProblems.Add('A skipped line, a line of the whole pass, carries a host= field.') }
  }
}

# Returns @{ Checked = <lines checked>; Problems = <distinct problem texts> }.
function Get-LogLineProblems {
  @{ Checked = $script:logLinesChecked; Problems = @($script:logLineProblems | Select-Object -Unique) }
}
