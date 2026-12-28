# install.ps1: sync's installer for a Windows host, the counterpart of install.sh (D96; N1, pin
# P15), run by sync's row 4 as agent, elevated, from the staging folder <home>\.agentspace-system
# (docs/operator.md, Windows hosts, What the install does). Safe to run again: every sync runs it.
#
# It starts under Windows PowerShell 5.1, puts PowerShell 7 in place when it is missing, and runs
# the rest of itself under PowerShell 7, so this whole file is written in Windows PowerShell 5.1's
# syntax. In order:
#   1. Under Windows PowerShell 5.1: installs PowerShell 7 when C:\Program Files\PowerShell\7\pwsh.exe
#      is missing, from the release $PowerShell7Version names, its x64 MSI checked against
#      $PowerShell7MsiSha256 before it runs, then runs itself again under PowerShell 7, by that full
#      path, with the same arguments, and exits with that run's status.
#   2. Fails at once if agentspace_ca.pub is missing or empty beside itself, or is not one
#      ssh-ed25519 key on one line (D181 H2).
#   3. Makes C:\ProgramData\agentspace with its own access rules, and empties install-warnings there,
#      the file each `install.ps1: warning: ` line is also added to: a provisioning run's resync copies
#      it back to the laptop and logs its lines (D138 S1, as on Linux; #0551).
#   4. Installs the host agent's files from beside itself into that folder, and makes the proof of life's
#      file, C:\ProgramData\agentspace\alive, when it is missing, with an access rule that lets
#      BUILTIN\Users write it (D153 F12; D156 T9).
#   5. Turns off Windows Update's own installs and restarts.
#   6. Puts the tool folders on the machine PATH.
#   7. Applies DefaultShell's rule.
#   8. Stamps the proof of life's file, since a sync is somebody's work, and registers the scheduled tasks,
#      the idle check's with a trigger that starts it a minute later. It starts agentspace-forwards.ps1, the
#      program that ends a dead session that holds the board's ports (D206 W6; #0557), after stopping one that
#      runs an earlier script; its failure is one warning line. Then it has gh and git use the project's GitHub
#      token, which the token push keeps in gh's own sign-in file, hosts.yml, in agent's
#      .config\agentspace\gh (D206 K;
#      #0551): it makes that folder with its own access rules and has the machine variable GH_CONFIG_DIR
#      name it, and, once Git and gh are there, has Git's system configuration ask gh for github.com's
#      credentials. It never reads, prints or writes hosts.yml. A failure of either is one warning line.
#   9. Installs the CA's public key and the agentspace lines of sshd_config as one transaction,
#      and checks sshd's effective settings.
#  10. Puts the Amazon CloudWatch agent in place at the version $CloudWatchAgentVersion names, its
#      MSI checked against $CloudWatchAgentMsiSha256 before it runs, applies cloudwatch-agent.json
#      with the agent's own control tool and sets the service to start automatically. It is left
#      alone when the pinned version is there with that config applied and the service running and
#      automatic. A failure of this step prints one install.ps1: warning: line and changes nothing
#      else: the exit status is the other steps' (D120, D121). The download's connect waits at most
#      600 seconds and, under PowerShell 7, any stall at most 60 (a slow but steady download
#      finishes), and the control tool at most 120 (then it and all it started are ended, by a job
#      object), its output sent to NUL; then the service is waited for at most 30 seconds to read
#      Running. The MSI's install is never stopped, so msiexec's wait has no limit (D121, as
#      amended).
#  11. Starts this boot's patch run when it has not finished.
# The Installed: and Patch run: lines go to stdout, and every install.ps1: line to stderr. It never
# asks for input and never restarts the host.
#
# The test seam (docs/operator.md, Windows hosts, The tests' seams; pins P17 and P18):
# AGENTSPACE_INSTALL_ONLY set to sshd-config, AGENTSPACE_SSHD_CONFIG and
# AGENTSPACE_SSHD_TEST_PROGRAM, set together or not at all. Set, steps 1 to 8, 10 and 11 are skipped
# and step 9's edit runs alone, on the file AGENTSPACE_SSHD_CONFIG names, beside which the CA file
# is agentspace_ca.pub. sshd.exe -t -f <file> is the named program given the temporary file's full
# path as its one argument, and sshd -T for the PerSourcePenalties probe is the same program given
# the one argument -T. In place of restarting sshd and of step 9's sshd -T check, it writes
# sshd-restarted beside the file. No task, script or file the install puts on a host sets any of
# them.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
# The PowerShell 7 release that step 1 installs, pinned, never the newest (D103; docs/operator.md,
# Windows hosts, Which PowerShell 7 a host gets): its version, the SHA-256 that release publishes for
# PowerShell-<version>-win-x64.msi, and where its assets are. bootstrap.ps1 holds the same three, and
# a move MUST change both files together.
$PowerShell7Version = '7.6.10'
$PowerShell7MsiSha256 = '7d8daea48b450d4d62fcd1ac4d6faa7ac2db5e11aba5061ee81b7496adca8c07'
$PowerShell7ReleaseBase = 'https://github.com/PowerShell/PowerShell/releases/download'
# The Amazon CloudWatch agent that step 10 installs, pinned, never the newest (D120, D121; docs/
# operator.md, Which CloudWatch agent a host gets): its version as the agent's own CWAGENT_VERSION
# file holds it (the MSI's ProductVersion is not it), the SHA-256 of that version's
# windows/amd64/<version>/amazon-cloudwatch-agent.msi, and the bucket it is fetched from. A move
# MUST change the three, the two .deb pins of box/system/install.sh and operator.md's table together.
$CloudWatchAgentVersion = '1.300075.0b2061'
$CloudWatchAgentMsiSha256 = '139a79214b89449a80bc1f1574b04cd9f44436c33266e649720c7e928c494e24'
$CloudWatchAgentBase = 'https://amazoncloudwatch-agent.s3.amazonaws.com'
$scriptName = 'install'
$seamNames = @('AGENTSPACE_INSTALL_ONLY', 'AGENTSPACE_SSHD_CONFIG', 'AGENTSPACE_SSHD_TEST_PROGRAM')
$pwsh7Path = 'C:\Program Files\PowerShell\7\pwsh.exe'
$powershell51Path = 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe'
$gitBashPath = 'C:\Program Files\Git\bin\bash.exe'
# Git and gh as the bootstrap installs them, each by its full path, never by name.
$gitExe = 'C:\Program Files\Git\cmd\git.exe'
$ghExe = 'C:\Program Files\GitHub CLI\gh.exe'
# sshd by its full path, never by name (pin P13). Under the seam it is never started: the stand-in
# AGENTSPACE_SSHD_TEST_PROGRAM names takes its place.
$sshdExe = 'C:\Windows\System32\OpenSSH\sshd.exe'
# ssh-keygen by its full path, never by name, as sshd is (pin P13): the CA check's `ssh-keygen -l`
# reads the CA file alone, under the seam too (D181 H2).
$sshKeygenExe = 'C:\Windows\System32\OpenSSH\ssh-keygen.exe'
$agentspaceDir = 'C:\ProgramData\agentspace'
$hostSshdConfig = 'C:\ProgramData\ssh\sshd_config'
$penaltyLine = 'PerSourcePenaltyExemptList 127.0.0.1,::1'
# Step 10's programs and files, each by its full path, never by name.
$cloudWatchMsiexec = 'C:\Windows\System32\msiexec.exe'
$cloudWatchCtl = 'C:\Program Files\Amazon\AmazonCloudWatchAgent\amazon-cloudwatch-agent-ctl.ps1'
$cloudWatchVersionFile = 'C:\Program Files\Amazon\AmazonCloudWatchAgent\CWAGENT_VERSION'
$cloudWatchService = 'AmazonCloudWatchAgent'
$cloudWatchRecord = 'C:\ProgramData\agentspace\cloudwatch-agent.json'
# How long step 10 waits for the agent's control tool, in seconds, before it ends the tool and all it
# started (D121). The package install has no such limit and MUST NOT get one.
$cloudWatchCtlLimitSeconds = 120
# How long step 10 waits, after the control tool, for the service to read Running, in seconds; past
# it the step's check gives its "after the install" reason (D121, as amended at the review).
$cloudWatchServiceWaitSeconds = 30

function Write-AgentspaceOut([string]$Text) {
    [Console]::Out.WriteLine($Text)
}

function Write-AgentspaceError([string]$Text) {
    [Console]::Error.WriteLine($Text)
}

# Whether an account name is the host's own user agent (pin P17): the local machine's account,
# <computer name>\agent, the computer name read from the process, compared whole and
# case-insensitively, as Windows compares account names. A domain's agent, or any other \agent, is
# not it. It MUST stay pure, since the account guard calls it.
function Test-AgentspaceHostAgent([string]$AccountName) {
    [string]::Equals($AccountName, ([Environment]::MachineName + '\agent'), [StringComparison]::OrdinalIgnoreCase)
}

function Get-AgentspaceUnixNow {
    return [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
}

# Quotes one argument for a Windows command line, as the C runtime reads it back.
function ConvertTo-AgentspaceArgument([string]$Text) {
    if ($Text.Length -gt 0 -and $Text -notmatch '[\s"]') { return $Text }
    $built = New-Object System.Text.StringBuilder
    [void]$built.Append('"')
    $slashes = 0
    foreach ($ch in $Text.ToCharArray()) {
        if ($ch -eq [char]92) {
            $slashes++
            continue
        }
        if ($ch -eq [char]34) {
            [void]$built.Append([char]92, (2 * $slashes + 1))
        } elseif ($slashes -gt 0) {
            [void]$built.Append([char]92, $slashes)
        }
        [void]$built.Append($ch)
        $slashes = 0
    }
    if ($slashes -gt 0) { [void]$built.Append([char]92, (2 * $slashes)) }
    [void]$built.Append('"')
    return $built.ToString()
}

# Runs a program to its end with its output passed through, and returns its exit code.
function Invoke-AgentspaceProgram([string]$FilePath, [string[]]$ArgumentList) {
    $startInfo = New-Object System.Diagnostics.ProcessStartInfo
    $startInfo.FileName = $FilePath
    $startInfo.Arguments = (@($ArgumentList | ForEach-Object { ConvertTo-AgentspaceArgument $_ }) -join ' ')
    $startInfo.UseShellExecute = $false
    $process = [System.Diagnostics.Process]::Start($startInfo)
    $process.WaitForExit()
    return $process.ExitCode
}

# Runs a program with NUL for its stdin, stdout and stderr, waits at most LimitSeconds for it, and returns its
# exit code, or $null when it was still running then: it and all it started are ended. With no pipe, its output
# reaches neither of install.ps1's streams and nothing it writes can stop it, as Linux sends the ctl's to
# /dev/null, and it reads nothing of sync's. A program whose stopping is not safe MUST NOT be run with it (D121).
# - It is ended by a job object and never by its number, which Windows gives to another program soon after its
#   end (#0612). It is started suspended and put in the job before it runs, so all it starts is in the job too,
#   also what a child that has ended since left behind. The job has no limit of its own: a program that ends in
#   time leaves running what it started. It inherits every inheritable handle, as .NET's Process.Start has it.
# - When the type or the job cannot be made, or the program cannot be put in it or let run, the program, which
#   has not run, is ended by its handle, one warning says so, and it is started the plain way, its output drained
#   by .NET: past the limit it alone is ended, by its handle. A program that has run MUST NOT be started again,
#   so letting it run MUST stay the last thing in Start, and what fails after that is thrown.
# The C# is C# 5's, all that Windows PowerShell 5.1 compiles.
function Invoke-AgentspaceProgramLimited([string]$FilePath, [string[]]$ArgumentList, [int]$LimitSeconds) {
    $arguments = (@($ArgumentList | ForEach-Object { ConvertTo-AgentspaceArgument $_ }) -join ' ')
    $program = $null
    try {
        if (-not ('AgentspaceLimitedProgram' -as [type])) {
            Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public sealed class AgentspaceLimitedProgram {
    [StructLayout(LayoutKind.Sequential)]
    public struct SecurityAttributes { public int Size; public IntPtr Descriptor; public int Inherit; }
    [StructLayout(LayoutKind.Sequential)]
    public struct StartupInfo {
        public int Size; public IntPtr Reserved, Desktop, Title;
        public int X, Y, Width, Height, Columns, Rows, Fill, Flags;
        public short Show, ReservedSize; public IntPtr ReservedBytes, Input, Output, Error;
    }
    [StructLayout(LayoutKind.Sequential)]
    public struct StartedProgram { public IntPtr Process, Thread; public int ProcessId, ThreadId; }
    // JOBOBJECT_BASIC_ACCOUNTING_INFORMATION.
    [StructLayout(LayoutKind.Sequential)]
    public struct JobCounts { public long User, Kernel, PeriodUser, PeriodKernel; public int PageFaults, Total, Active, Terminated; }

    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr CreateFileW(string name, uint access, uint share, ref SecurityAttributes security, uint creation, uint flags, IntPtr template);
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr CreateJobObjectW(IntPtr security, string name);
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool CreateProcessW(string program, StringBuilder commandLine, IntPtr processSecurity, IntPtr threadSecurity, bool inherit, uint flags, IntPtr environment, string folder, ref StartupInfo startup, out StartedProgram started);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);
    [DllImport("kernel32.dll", SetLastError = true)] static extern uint ResumeThread(IntPtr thread);
    [DllImport("kernel32.dll", SetLastError = true)] static extern uint WaitForSingleObject(IntPtr handle, uint milliseconds);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool GetExitCodeProcess(IntPtr process, out int code);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool TerminateProcess(IntPtr process, uint code);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool TerminateJobObject(IntPtr job, uint code);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool QueryInformationJobObject(IntPtr job, int kind, out JobCounts counts, int size, IntPtr returned);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);

    const uint CreateSuspended = 0x4;
    static readonly IntPtr NoFile = new IntPtr(-1);
    IntPtr job, process;

    // Starts the program in a job of its own. What it throws, it throws before the program has run, and with it ended.
    public static AgentspaceLimitedProgram Start(string commandLine) {
        AgentspaceLimitedProgram running = new AgentspaceLimitedProgram();
        StartedProgram program = new StartedProgram();
        IntPtr[] nul = new IntPtr[] { NoFile, NoFile, NoFile };
        bool resumed = false;
        try {
            SecurityAttributes inherited = new SecurityAttributes();
            inherited.Size = Marshal.SizeOf(typeof(SecurityAttributes));
            inherited.Inherit = 1;
            // Read and write, shared, and a file that is there. Each stream MUST have a handle of its own: cmd.exe closes
            // its stdin for a redirection, and with one handle for all three its next writes failed, so that a .cmd that
            // ended with 7 gave 1.
            for (int i = 0; i < nul.Length; i++) {
                nul[i] = CreateFileW("NUL", 0xC0000000, 3, ref inherited, 3, 0, IntPtr.Zero);
                if (nul[i] == NoFile) throw new Win32Exception();
            }
            running.job = CreateJobObjectW(IntPtr.Zero, null);
            if (running.job == IntPtr.Zero) throw new Win32Exception();

            StartupInfo startup = new StartupInfo();
            startup.Size = Marshal.SizeOf(typeof(StartupInfo));
            startup.Flags = 0x100; // STARTF_USESTDHANDLES
            startup.Input = nul[0];
            startup.Output = nul[1];
            startup.Error = nul[2];
            if (!CreateProcessW(null, new StringBuilder(commandLine), IntPtr.Zero, IntPtr.Zero, true, CreateSuspended, IntPtr.Zero, null, ref startup, out program)) throw new Win32Exception();
            running.process = program.Process;
            if (!AssignProcessToJobObject(running.job, running.process)) throw new Win32Exception();
            if (ResumeThread(program.Thread) == uint.MaxValue) throw new Win32Exception();
            resumed = true;
            return running;
        } finally {
            if (program.Thread != IntPtr.Zero) CloseHandle(program.Thread);
            foreach (IntPtr stream in nul) { if (stream != NoFile) CloseHandle(stream); }
            if (!resumed) {
                if (running.process != IntPtr.Zero) { TerminateProcess(running.process, 1); WaitForSingleObject(running.process, 10000); }
                running.Close();
            }
        }
    }

    // The exit code, or null when the limit passed and the job was ended. A job that cannot be ended is thrown, with the
    // program itself ended by its handle.
    public object Wait(uint milliseconds) {
        try {
            if (WaitForSingleObject(process, milliseconds) == 0) {
                int code;
                if (!GetExitCodeProcess(process, out code)) throw new Win32Exception();
                return code;
            }
            // Up to 10 seconds. The job is ended again each time, since a program can be on its way into it.
            for (int tries = 0; tries < 200; tries++) {
                JobCounts counts;
                if (!TerminateJobObject(job, 1)) {
                    Win32Exception failed = new Win32Exception();
                    TerminateProcess(process, 1);
                    throw failed;
                }
                if (!QueryInformationJobObject(job, 1, out counts, Marshal.SizeOf(typeof(JobCounts)), IntPtr.Zero)) throw new Win32Exception();
                if (counts.Active == 0) break;
                Thread.Sleep(50);
            }
            return null;
        } finally {
            Close();
        }
    }

    void Close() {
        if (process != IntPtr.Zero) CloseHandle(process);
        if (job != IntPtr.Zero) CloseHandle(job);
        process = job = IntPtr.Zero;
    }
}
'@
        }
        # The command line as .NET's Process.Start makes it, the program quoted, so that a .cmd file runs too.
        $program = [AgentspaceLimitedProgram]::Start('"' + $FilePath + '" ' + $arguments)
    } catch {
        Write-AgentspaceWarning ('install.ps1: warning: what ' + $FilePath + ' starts cannot be ended with it: ' + ($_.Exception.GetBaseException().Message -replace '\s+', ' ') + '; it is started without a job object, and past its limit it alone is ended')
    }
    if ($null -ne $program) { return $program.Wait($LimitSeconds * 1000) }

    $startInfo = New-Object System.Diagnostics.ProcessStartInfo
    $startInfo.FileName = $FilePath
    $startInfo.Arguments = $arguments
    $startInfo.UseShellExecute = $false
    $startInfo.RedirectStandardOutput = $true
    $startInfo.RedirectStandardError = $true
    $process = [System.Diagnostics.Process]::Start($startInfo)
    $process.BeginOutputReadLine()
    $process.BeginErrorReadLine()
    if ($process.WaitForExit($LimitSeconds * 1000)) { return $process.ExitCode }
    try { $process.Kill() } catch { }
    [void]$process.WaitForExit(10000)
    return $null
}

# The seam: every variable set, or none.
$seamSet = @($seamNames | Where-Object { -not [string]::IsNullOrEmpty([Environment]::GetEnvironmentVariable($_)) })
if ($seamSet.Count -gt 0 -and $seamSet.Count -lt $seamNames.Count) {
    Write-AgentspaceError ($scriptName + ': ' + ($seamNames -join ', ') + ' are set together or not at all; nothing was done')
    exit 1
}
$underSeam = ($seamSet.Count -eq $seamNames.Count)
if ($underSeam -and $env:AGENTSPACE_INSTALL_ONLY -cne 'sshd-config') {
    Write-AgentspaceError 'install.ps1: AGENTSPACE_INSTALL_ONLY names no step it can run alone; the one it takes is sshd-config'
    exit 1
}

# The account guard (pin P13): without its seam it changes the machine it runs on, so it runs only
# as the host's user agent, as sync runs it, and a run as anyone else, a test that left its seam
# unset among them, changes nothing. The account is compared whole with the local machine's agent,
# never as any \agent (pin P17). It MUST stay the first statement after the seam's detection, with
# nothing before it that writes, makes, starts or logs anything.
if (-not $underSeam -and -not (Test-AgentspaceHostAgent ([System.Security.Principal.WindowsIdentity]::GetCurrent().Name))) {
    Write-AgentspaceError ($scriptName + ': without its test seam it runs only as agent; nothing was done')
    exit 1
}

# Writes a warning, a line that starts `install.ps1: warning: `, to stderr and adds it to
# $installWarnings, which step 3 sets. A line that cannot be added is on stderr alone, and changes
# neither the install nor its exit status. It writes a file, so it MUST stay after the account guard,
# and nothing before the guard MAY call it.
function Write-AgentspaceWarning([string]$Text) {
    Write-AgentspaceError $Text
    try { [IO.File]::AppendAllText($installWarnings, $Text + "`n") } catch { }
}

# 1. PowerShell 7, then the rest of this file under it.

# Installs PowerShell 7 from one release: downloads PowerShell-<Version>-win-x64.msi from
# <ReleaseBase>/v<Version>/, checks its SHA-256 against Sha256 before msiexec sees it, and installs it
# for every user onto the system PATH. A failed download, a hash that differs, a failed msiexec or a
# missing pwsh.exe afterwards throws, naming the release, and a failed download also the URL it
# tried; the download is removed whatever happens.
# bootstrap.ps1 holds the same function, text for text.
function Install-AgentspacePowerShell7([string]$Version, [string]$Sha256, [string]$ReleaseBase, [string]$MsiexecPath, [string]$Pwsh7Path) {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $release = 'v' + $Version
    $msiName = 'PowerShell-' + $Version + '-win-x64.msi'
    $msiUrl = $ReleaseBase + '/' + $release + '/' + $msiName
    $msiPath = Join-Path ([IO.Path]::GetTempPath()) $msiName
    try {
        try {
            Invoke-WebRequest -UseBasicParsing -Uri $msiUrl -OutFile $msiPath
        } catch {
            throw ($msiName + ' could not be downloaded from release ' + $release + ', ' + $msiUrl + ': ' + $_.Exception.Message)
        }
        $actual = (Get-FileHash -LiteralPath $msiPath -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -cne $Sha256.ToLowerInvariant()) {
            throw ($msiName + ' from release ' + $release + ' has SHA-256 ' + $actual + ', not the pinned ' + $Sha256 + '; it was removed and nothing was installed')
        }
        $code = Invoke-AgentspaceProgram $MsiexecPath @('/i', $msiPath, '/quiet', '/norestart', 'ALLUSERS=1', 'ADD_PATH=1', 'USE_MU=0', 'ENABLE_MU=0')
    } finally {
        Remove-Item -LiteralPath $msiPath -Force -ErrorAction SilentlyContinue
    }
    if ($code -ne 0 -and $code -ne 3010) { throw ('msiexec exited ' + $code + ' installing ' + $msiName + ' from release ' + $release) }
    if (-not (Test-Path -LiteralPath $Pwsh7Path -PathType Leaf)) { throw ($Pwsh7Path + ' is still missing after the install of release ' + $release) }
}

if (-not $underSeam -and $PSVersionTable.PSVersion.Major -lt 7) {
    if (-not (Test-Path -LiteralPath $pwsh7Path -PathType Leaf)) {
        try {
            Install-AgentspacePowerShell7 $PowerShell7Version $PowerShell7MsiSha256 $PowerShell7ReleaseBase 'C:\Windows\System32\msiexec.exe' $pwsh7Path
        } catch {
            Write-AgentspaceError ('install.ps1: PowerShell 7 could not be installed: ' + $_.Exception.Message)
            exit 1
        }
        Write-AgentspaceOut ('Installed: PowerShell 7 (' + $PowerShell7Version + ')')
    }
    # By its full path: sshd, started before this install, keeps its old PATH for this session.
    & $pwsh7Path -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $PSCommandPath @args
    exit $LASTEXITCODE
}

# The rest runs under PowerShell 7.

# This boot's start, as Unix seconds.
function Get-AgentspaceBootSeconds {
    $bootTime = (Get-CimInstance -ClassName Win32_OperatingSystem).LastBootUpTime
    return [DateTimeOffset]::new($bootTime.ToUniversalTime()).ToUnixTimeSeconds()
}

# Writes a file whole to a temporary name in its folder, then renames it over the old one.
function Copy-AgentspaceFile([string]$Source, [string]$Destination) {
    $tempPath = $Destination + '.agentspace-new'
    [IO.File]::Copy($Source, $tempPath, $true)
    Move-Item -LiteralPath $tempPath -Destination $Destination -Force
}

function Test-AgentspaceSameBytes([byte[]]$Left, [byte[]]$Right) {
    if ($null -eq $Left -or $null -eq $Right) { return $false }
    if ($Left.Length -ne $Right.Length) { return $false }
    for ($i = 0; $i -lt $Left.Length; $i++) {
        if ($Left[$i] -ne $Right[$i]) { return $false }
    }
    return $true
}

# Inheritance off, and one rule for each grant, a SID and its rights, inherited by what is made in the
# folder: by default full control for SYSTEM and Administrators, read and execute for Users. Rules that
# are right already are not written: on a folder whose inheritance is off, Set-Acl also writes the audit
# section, which fails in a session without SeSecurityPrivilege (#0551).
function Set-AgentspaceFolderRules([string]$FolderPath, [object[]]$Grants = @(@('S-1-5-18', 'FullControl'), @('S-1-5-32-544', 'FullControl'), @('S-1-5-32-545', 'ReadAndExecute'))) {
    $acl = Get-Acl -LiteralPath $FolderPath
    $before = $acl.GetSecurityDescriptorSddlForm('Access')
    $acl.SetAccessRuleProtection($true, $false)
    foreach ($rule in @($acl.GetAccessRules($true, $false, [System.Security.Principal.SecurityIdentifier]))) {
        [void]$acl.RemoveAccessRuleSpecific($rule)
    }
    $inherit = [System.Security.AccessControl.InheritanceFlags]'ContainerInherit, ObjectInherit'
    $propagate = [System.Security.AccessControl.PropagationFlags]::None
    $allow = [System.Security.AccessControl.AccessControlType]::Allow
    foreach ($grant in $Grants) {
        $sid = New-Object System.Security.Principal.SecurityIdentifier($grant[0])
        $rights = [System.Security.AccessControl.FileSystemRights]$grant[1]
        $acl.AddAccessRule((New-Object System.Security.AccessControl.FileSystemAccessRule($sid, $rights, $inherit, $propagate, $allow)))
    }
    if ($acl.GetSecurityDescriptorSddlForm('Access') -ceq $before) { return }
    Set-Acl -LiteralPath $FolderPath -AclObject $acl
}

# The proof file's own rule on top of the folder's inherited ones (read and execute for Users): Users
# MAY write it, which lets any account set its time (D153 F12), and no account but SYSTEM and
# Administrators may delete or replace it.
function Set-AgentspaceProofFileRules([string]$FilePath) {
    $acl = Get-Acl -LiteralPath $FilePath
    $none = [System.Security.AccessControl.InheritanceFlags]::None
    $propagate = [System.Security.AccessControl.PropagationFlags]::None
    $allow = [System.Security.AccessControl.AccessControlType]::Allow
    $sid = New-Object System.Security.Principal.SecurityIdentifier('S-1-5-32-545')
    $rights = [System.Security.AccessControl.FileSystemRights]'Write, ReadAndExecute'
    $acl.AddAccessRule((New-Object System.Security.AccessControl.FileSystemAccessRule($sid, $rights, $none, $propagate, $allow)))
    Set-Acl -LiteralPath $FilePath -AclObject $acl
}

# Gives a file the access rules another file has: its DACL alone, never its owner.
function Copy-AgentspaceAccessRules([string]$FromPath, [string]$ToPath) {
    $sddl = (Get-Acl -LiteralPath $FromPath).GetSecurityDescriptorSddlForm('Access')
    $toAcl = New-Object System.Security.AccessControl.FileSecurity
    $toAcl.SetSecurityDescriptorSddlForm($sddl, 'Access')
    $toFile = New-Object System.IO.FileInfo($ToPath)
    if ('System.IO.FileSystemAclExtensions' -as [type]) {
        [System.IO.FileSystemAclExtensions]::SetAccessControl($toFile, $toAcl)
    } else {
        $toFile.SetAccessControl($toAcl)
    }
}

# Windows Update installs nothing and schedules no restart by itself (N10).
function Set-AgentspaceUpdatePolicy {
    $policyKey = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU'
    if (-not (Test-Path -LiteralPath $policyKey)) { New-Item -Path $policyKey -Force | Out-Null }
    New-ItemProperty -LiteralPath $policyKey -Name 'NoAutoUpdate' -PropertyType DWord -Value 1 -Force | Out-Null
    New-ItemProperty -LiteralPath $policyKey -Name 'NoAutoRebootWithLoggedOnUsers' -PropertyType DWord -Value 1 -Force | Out-Null
}

# DefaultShell: Git Bash when it is installed, Windows PowerShell 5.1 otherwise (N12, pin P15).
function Set-AgentspaceDefaultShell {
    if (Test-Path -LiteralPath $gitBashPath -PathType Leaf) { $shellPath = $gitBashPath } else { $shellPath = $powershell51Path }
    $openSshKey = 'HKLM:\SOFTWARE\OpenSSH'
    if (-not (Test-Path -LiteralPath $openSshKey)) { New-Item -Path $openSshKey -Force | Out-Null }
    New-ItemProperty -LiteralPath $openSshKey -Name 'DefaultShell' -PropertyType String -Value $shellPath -Force | Out-Null
    return $shellPath
}

# The idle check's two triggers, each repeating every 5 minutes with no end (D206 W1; #0553):
# - At startup, 5 minutes after it.
# - When the task is registered, 1 minute after it. A startup trigger registered after the boot does not
#   fire until the next one, so without this one the check would not run on a new host's first boot.
# It makes both in memory and registers nothing.
function New-AgentspaceIdleTriggers {
    $repetition = (New-ScheduledTaskTrigger -Once -At ([DateTime]::Now) -RepetitionInterval (New-TimeSpan -Minutes 5)).Repetition
    $atStartup = New-ScheduledTaskTrigger -AtStartup
    $atStartup.Delay = 'PT5M'
    $atStartup.Repetition = $repetition
    # New-ScheduledTaskTrigger has no parameter for this kind, so it is made from its class.
    $registrationClass = Get-CimClass -Namespace 'Root/Microsoft/Windows/TaskScheduler' -ClassName 'MSFT_TaskRegistrationTrigger'
    $atRegistration = New-CimInstance -CimClass $registrationClass -ClientOnly
    $atRegistration.Enabled = $true
    $atRegistration.Delay = 'PT1M'
    $atRegistration.Repetition = $repetition
    return @($atStartup, $atRegistration)
}

# Step 8's gh folder (D206 K; #0551), .config\agentspace\gh under the profile given, where the token push
# keeps gh's sign-in file, hosts.yml:
# - The folder is made when it is missing, with full control for the running user, SYSTEM and
#   Administrators alone, inherited by what is made in it. A folder that exists gets the same rules again.
# - config.yml is written in it only when none is there. Without one, gh changes hosts.yml to a newer form.
# - GH_CONFIG_DIR is set to the folder's full path when it differs, so gh.exe reads it from any shell or
#   program. ReadVariable gives the variable's value and SetVariable takes the new one: the caller alone
#   names the machine's, so a test never reaches it.
# It MUST NOT read, print or write hosts.yml. Returns the Installed: line, which names no path, and
# throws on a failure.
function Install-AgentspaceGhFolder([string]$ProfilePath, [scriptblock]$ReadVariable, [scriptblock]$SetVariable) {
    $ghFolder = Join-Path $ProfilePath '.config\agentspace\gh'
    $state = 'already there'
    if (-not (Test-Path -LiteralPath $ghFolder -PathType Container)) {
        New-Item -ItemType Directory -Path $ghFolder -Force | Out-Null
        $state = 'added'
    }
    $userSid = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    Set-AgentspaceFolderRules $ghFolder @(@($userSid, 'FullControl'), @('S-1-5-18', 'FullControl'), @('S-1-5-32-544', 'FullControl'))
    $configPath = Join-Path $ghFolder 'config.yml'
    if (-not (Test-Path -LiteralPath $configPath)) {
        [IO.File]::WriteAllText($configPath, "version: `"1`"`n")
        $state = 'added'
    }
    if ([string](& $ReadVariable) -cne $ghFolder) {
        & $SetVariable $ghFolder | Out-Null
        $state = 'added'
    }
    return ('Installed: gh keeps its sign-in in agentspace''s own folder, which GH_CONFIG_DIR names (' + $state + ')')
}

# Runs git config --system with the arguments given, its output read and never passed on, and returns
# its exit code, its stdout as one text and the first line of its stderr.
function Invoke-AgentspaceGitConfig([string]$GitPath, [string[]]$ArgumentList) {
    $startInfo = New-Object System.Diagnostics.ProcessStartInfo
    $startInfo.FileName = $GitPath
    $startInfo.Arguments = (@(@('config', '--system') + $ArgumentList | ForEach-Object { ConvertTo-AgentspaceArgument $_ }) -join ' ')
    $startInfo.UseShellExecute = $false
    $startInfo.RedirectStandardOutput = $true
    $startInfo.RedirectStandardError = $true
    $process = [System.Diagnostics.Process]::Start($startInfo)
    $errorRead = $process.StandardError.ReadToEndAsync()
    $outText = $process.StandardOutput.ReadToEnd()
    $process.WaitForExit()
    return @{ ExitCode = $process.ExitCode; Text = $outText; Reason = ($errorRead.Result -split "`n")[0].Trim() }
}

# Step 8's git half (D206 K; #0551): Git's system configuration holds exactly two values for
# credential.https://github.com.helper: the empty one, which drops every helper named before it, then
# !'C:/Program Files/GitHub CLI/gh.exe' auth git-credential. Other values of that key are replaced and
# every other key is left; nothing is written when the two are already right. While Git or gh is missing,
# as on a new host's first sync, it changes nothing and fails nothing. Returns the Installed: line, and
# throws on a failure. A test gives its own two programs, and its own file through GIT_CONFIG_SYSTEM.
function Set-AgentspaceGitHubHelper([string]$GitPath, [string]$GhPath) {
    foreach ($program in @($GitPath, $GhPath)) {
        if (-not (Test-Path -LiteralPath $program -PathType Leaf)) {
            return 'Installed: git does not ask gh for github.com''s credentials yet, as Git or gh is not there; the next sync sets it'
        }
    }
    $doneLine = 'Installed: git asks gh for github.com''s credentials ('
    $helperKey = 'credential.https://github.com.helper'
    $helper = '!''' + $GhPath.Replace('\', '/') + ''' auth git-credential'
    # Each value ends in a NUL. They are compared with Equals, since -ceq passes over a NUL.
    $readValues = @('--null', '--get-all', $helperKey)
    $wanted = "`0" + $helper + "`0"
    if ([string]::Equals((Invoke-AgentspaceGitConfig $GitPath $readValues).Text, $wanted, [StringComparison]::Ordinal)) { return ($doneLine + 'already there)') }
    foreach ($change in @(@('--replace-all', $helperKey, ''), @('--add', $helperKey, $helper))) {
        $written = Invoke-AgentspaceGitConfig $GitPath $change
        if ($written.ExitCode -ne 0) {
            # The empty value alone would leave github.com with no helper at all, so it is taken out again.
            if ($change[0] -ceq '--add') { [void](Invoke-AgentspaceGitConfig $GitPath @('--unset-all', $helperKey)) }
            throw ('git config exited ' + $written.ExitCode + ' (' + $written.Reason + ')')
        }
    }
    if (-not [string]::Equals((Invoke-AgentspaceGitConfig $GitPath $readValues).Text, $wanted, [StringComparison]::Ordinal)) {
        throw ('Git''s system configuration does not hold the two values of ' + $helperKey + ' after they were written')
    }
    return ($doneLine + 'added)')
}

# Runs the seam's stand-in or sshd.exe with the arguments given, returning its stdout lines and its
# exit code. A .ps1 stand-in runs in a PowerShell of its own, so its exit code and output are a
# program's.
function Invoke-AgentspaceSshd([string]$SeamProgram, [string[]]$SshdArguments) {
    $ErrorActionPreference = 'Continue'
    if ([string]::IsNullOrEmpty($SeamProgram)) {
        $lines = @(& $sshdExe @SshdArguments)
    } elseif ($SeamProgram -match '\.ps1$') {
        $selfPath = [System.Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
        $lines = @(& $selfPath -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $SeamProgram @SshdArguments)
    } else {
        $lines = @(& $SeamProgram @SshdArguments)
    }
    return @{ Lines = @($lines | ForEach-Object { [string]$_ }); ExitCode = $LASTEXITCODE }
}

# The CA's fingerprint as ssh-keygen -l prints it: SHA256: and the unpadded base64 of the key's hash.
function Get-AgentspaceFingerprint([byte[]]$KeyBytes) {
    try {
        $keyText = [Text.Encoding]::ASCII.GetString($KeyBytes)
        $firstLine = @($keyText -split "`n" | Where-Object { $_.Trim() -ne '' })[0]
        $blob = [Convert]::FromBase64String((($firstLine.Trim()) -split '\s+')[1])
        $sha = [System.Security.Cryptography.SHA256]::Create()
        $hash = $sha.ComputeHash($blob)
        return 'SHA256:' + ([Convert]::ToBase64String($hash)).TrimEnd('=')
    } catch {
        return 'unreadable key'
    }
}

# The CA check, step 2's and step 9's alike (D181 H2): the file at $Path MUST be the CA's key alone,
# since sshd trusts every key in the file it is given. A missing or empty file keeps its own message.
# Any other file is accepted only when its bytes are exactly one line and one line feed, with no
# carriage return and nothing after the line feed; the line is ssh-ed25519, one space and the key's
# base64, with no comment; and ssh-keygen -l, by its full path, exits 0 and prints one line. Else it
# exits 1 with a message that never shows the file's content. It reads the file and writes nothing.
function Test-AgentspaceCaFile([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf) -or (Get-Item -LiteralPath $Path).Length -eq 0) {
        Write-AgentspaceError 'install.ps1: agentspace_ca.pub is missing; run agentspace-operator sync, which sends it'
        exit 1
    }
    $refusal = 'install.ps1: agentspace_ca.pub is not one ssh-ed25519 key on one line; run agentspace-operator sync, which sends the CA''s key alone'
    $text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($Path))
    if ($text -cnotmatch '\Assh-ed25519 [A-Za-z0-9+/]+={0,2}\n\z') {
        Write-AgentspaceError $refusal
        exit 1
    }
    $ErrorActionPreference = 'Continue'
    $lines = @()
    $keygenExit = -1
    try {
        $lines = @(& $sshKeygenExe -l -f $Path 2>$null)
        $keygenExit = $LASTEXITCODE
    } catch {
        $keygenExit = -1
    }
    if ($keygenExit -ne 0 -or $lines.Count -ne 1) {
        Write-AgentspaceError $refusal
        exit 1
    }
}

# Step 9: the CA's public key and the agentspace lines of sshd_config, as one transaction
# (docs/operator.md, Windows hosts, sshd's settings on a Windows host; #0193's twin). Exits 1 on
# any failure, with the files as they were.
function Install-AgentspaceSshdConfig([string]$ConfigPath, [string]$SeamProgram) {
    $sourceCa = Join-Path $PSScriptRoot 'agentspace_ca.pub'
    $sourceLines = Join-Path $PSScriptRoot 'sshd_config.agentspace'
    $sshDir = Split-Path -Parent $ConfigPath
    $destCa = Join-Path $sshDir 'agentspace_ca.pub'
    $latin1 = [Text.Encoding]::GetEncoding(28591)

    Test-AgentspaceCaFile $sourceCa
    if (-not (Test-Path -LiteralPath $sourceLines -PathType Leaf)) {
        Write-AgentspaceError 'install.ps1: sshd_config.agentspace is missing beside install.ps1; run agentspace-operator sync, which sends it'
        exit 1
    }
    if (-not (Test-Path -LiteralPath $ConfigPath -PathType Leaf)) {
        Write-AgentspaceError ('install.ps1: ' + $ConfigPath + ' is missing; the host''s first boot makes it, so check C:\ProgramData\agentspace\first-boot.log')
        exit 1
    }

    # 1. sshd_config as bytes, split into lines at each LF, each line keeping its own ending.
    $oldBytes = [IO.File]::ReadAllBytes($ConfigPath)
    $lines = New-Object System.Collections.Generic.List[byte[]]
    $start = 0
    for ($i = 0; $i -lt $oldBytes.Length; $i++) {
        if ($oldBytes[$i] -eq 10) {
            $segment = New-Object byte[] ($i - $start + 1)
            [Array]::Copy($oldBytes, $start, $segment, 0, $segment.Length)
            $lines.Add($segment)
            $start = $i + 1
        }
    }
    if ($start -lt $oldBytes.Length) {
        $segment = New-Object byte[] ($oldBytes.Length - $start)
        [Array]::Copy($oldBytes, $start, $segment, 0, $segment.Length)
        $lines.Add($segment)
    }
    $texts = New-Object System.Collections.Generic.List[string]
    foreach ($segment in $lines) {
        $text = $latin1.GetString($segment)
        if ($text.EndsWith("`n")) { $text = $text.Substring(0, $text.Length - 1) }
        if ($text.EndsWith("`r")) { $text = $text.Substring(0, $text.Length - 1) }
        $texts.Add($text)
    }

    # 2. Every block of agentspace lines removed; a begin line with no end line after it refused.
    $kept = New-Object System.Collections.Generic.List[byte[]]
    $index = 0
    while ($index -lt $lines.Count) {
        if ($texts[$index].StartsWith('# agentspace begin:', [StringComparison]::Ordinal)) {
            $endIndex = -1
            for ($j = $index + 1; $j -lt $lines.Count; $j++) {
                if ($texts[$j] -ceq '# agentspace end') {
                    $endIndex = $j
                    break
                }
            }
            if ($endIndex -lt 0) {
                Write-AgentspaceError ('install.ps1: line ' + ($index + 1) + ' of ' + $ConfigPath + ' starts agentspace''s lines with no end line after it; the file is left as it was, so fix it by hand and run agentspace-operator sync again')
                exit 1
            }
            $index = $endIndex + 1
            continue
        }
        $kept.Add($lines[$index])
        $index++
    }

    # The PerSourcePenalties probe: sshd -T printing a persourcepenaltyexemptlist line.
    $probe = Invoke-AgentspaceSshd $SeamProgram @('-T')
    $knowsPenalties = $false
    foreach ($probeLine in $probe.Lines) {
        if ($probeLine -imatch '^persourcepenaltyexemptlist(\s|$)') { $knowsPenalties = $true }
    }

    # 3. The new file: the agentspace lines, each ending in CR LF, then every remaining line.
    $agentspaceLines = New-Object System.Collections.Generic.List[string]
    foreach ($sourceLine in ([IO.File]::ReadAllText($sourceLines) -split "`n")) {
        $line = $sourceLine
        if ($line.EndsWith("`r")) { $line = $line.Substring(0, $line.Length - 1) }
        $agentspaceLines.Add($line)
    }
    if ($agentspaceLines.Count -gt 0 -and $agentspaceLines[$agentspaceLines.Count - 1] -eq '') {
        $agentspaceLines.RemoveAt($agentspaceLines.Count - 1)
    }
    if ($knowsPenalties) {
        $endAt = $agentspaceLines.IndexOf('# agentspace end')
        if ($endAt -lt 0) { $endAt = $agentspaceLines.Count }
        $agentspaceLines.Insert($endAt, $penaltyLine)
    }
    $newStream = New-Object System.IO.MemoryStream
    foreach ($line in $agentspaceLines) {
        $lineBytes = [Text.Encoding]::ASCII.GetBytes($line + "`r`n")
        $newStream.Write($lineBytes, 0, $lineBytes.Length)
    }
    foreach ($segment in $kept) {
        $newStream.Write($segment, 0, $segment.Length)
    }
    $newBytes = $newStream.ToArray()

    # 6. The CA's public key is replaced whatever step 4 finds, never added to; the old bytes are
    # kept for step 5's failure.
    $oldCa = $null
    if (Test-Path -LiteralPath $destCa -PathType Leaf) { $oldCa = [IO.File]::ReadAllBytes($destCa) }
    $caBytes = [IO.File]::ReadAllBytes($sourceCa)
    [IO.File]::WriteAllBytes($destCa, $caBytes)

    if (Test-AgentspaceSameBytes $oldBytes $newBytes) {
        # 4. The same bytes: nothing written, sshd not restarted.
        Write-AgentspaceOut 'Installed: sshd_config holds the agentspace lines (already there)'
    } else {
        # 5. The new file in a temporary file beside sshd_config, with its access rules, tested by
        # sshd -t before it replaces sshd_config.
        $suffix = [Guid]::NewGuid().ToString('N').Substring(0, 8)
        $tempConfig = Join-Path $sshDir ('sshd_config.agentspace-' + $suffix + '.tmp')
        $testPassed = $false
        try {
            [IO.File]::WriteAllBytes($tempConfig, $newBytes)
            Copy-AgentspaceAccessRules $ConfigPath $tempConfig
        } catch {
            Remove-Item -LiteralPath $tempConfig -Force -ErrorAction SilentlyContinue
            if ($null -ne $oldCa) { [IO.File]::WriteAllBytes($destCa, $oldCa) } else { Remove-Item -LiteralPath $destCa -Force -ErrorAction SilentlyContinue }
            Write-AgentspaceError ('install.ps1: the new sshd_config could not be written beside the old one (' + $_.Exception.Message + '); the old files were kept and sshd was not restarted')
            exit 1
        }
        try {
            if ([string]::IsNullOrEmpty($SeamProgram)) {
                $test = Invoke-AgentspaceSshd '' @('-t', '-f', $tempConfig)
            } else {
                $test = Invoke-AgentspaceSshd $SeamProgram @($tempConfig)
            }
            $testPassed = ($test.ExitCode -eq 0)
        } catch {
            $testPassed = $false
        }
        if (-not $testPassed) {
            Remove-Item -LiteralPath $tempConfig -Force -ErrorAction SilentlyContinue
            if ($null -ne $oldCa) { [IO.File]::WriteAllBytes($destCa, $oldCa) } else { Remove-Item -LiteralPath $destCa -Force -ErrorAction SilentlyContinue }
            Write-AgentspaceError 'install.ps1: sshd -t rejected the new sshd_config; the old files were kept and sshd was not restarted'
            exit 1
        }
        Move-Item -LiteralPath $tempConfig -Destination $ConfigPath -Force
        if ([string]::IsNullOrEmpty($SeamProgram)) {
            Restart-Service -Name 'sshd' -Force
        } else {
            [IO.File]::WriteAllText((Join-Path $sshDir 'sshd-restarted'), ([string](Get-AgentspaceUnixNow) + "`n"))
        }
        Write-AgentspaceOut 'Installed: sshd_config holds the agentspace lines (added)'
    }

    # 7. sshd's effective settings; under the seam, sshd-restarted stands in for this check.
    if ([string]::IsNullOrEmpty($SeamProgram)) {
        $effective = Invoke-AgentspaceSshd '' @('-T')
        $wanted = [ordered]@{
            'pubkeyauthentication'         = 'yes'
            'passwordauthentication'       = 'no'
            'kbdinteractiveauthentication' = 'no'
            'allowusers'                   = 'agent'
            'logingracetime'               = '30'
            'clientaliveinterval'          = '15'
            'clientalivecountmax'          = '5'
        }
        if ($knowsPenalties) { $wanted['persourcepenaltyexemptlist'] = '127.0.0.1,::1' }
        $seen = @{}
        $reported = New-Object System.Collections.Generic.List[string]
        foreach ($effectiveLine in $effective.Lines) {
            $parts = $effectiveLine.Trim() -split '\s+', 2
            $keyword = $parts[0].ToLowerInvariant()
            if ($keyword -eq 'trustedusercakeys' -or $wanted.Contains($keyword)) {
                $value = ''
                if ($parts.Count -gt 1) { $value = $parts[1] }
                if (-not $seen.ContainsKey($keyword)) { $seen[$keyword] = $value }
                $reported.Add($keyword + ' ' + $value)
            }
        }
        $good = ($effective.ExitCode -eq 0)
        if (-not $seen.ContainsKey('trustedusercakeys') -or $seen['trustedusercakeys'] -notmatch '[\\/]ssh[\\/]agentspace_ca\.pub$') { $good = $false }
        foreach ($keyword in $wanted.Keys) {
            if (-not $seen.ContainsKey($keyword) -or $seen[$keyword] -ne $wanted[$keyword]) { $good = $false }
        }
        if (-not $good) {
            $sorted = @($reported | Sort-Object)
            Write-AgentspaceError ('install.ps1: sshd reports ''' + ($sorted -join ' ') + '''; another setting overrides the agentspace lines of sshd_config')
            exit 1
        }
    }

    # 8. The closing lines.
    if ($knowsPenalties) { $penalties = '127.0.0.1 and ::1 exempt from sshd penalties' } else { $penalties = 'this sshd has no PerSourcePenalties' }
    Write-AgentspaceOut ('Installed: SSH trusts the agentspace CA (' + (Get-AgentspaceFingerprint $caBytes) + '), password login closed, agent the only login')
    Write-AgentspaceOut ('Installed: login grace time 30 seconds; ' + $penalties)
    Write-AgentspaceOut 'Installed: a session whose client has gone is dropped about 90 seconds after it goes quiet (probe every 15 seconds, 5 unanswered)'
}

# What step 10 finds: the agent's own version file (the installed version, never the MSI's product
# version), and the service's state. A version file or a service that is not there reads as $null and
# missing.
function Get-AgentspaceCloudWatchState([string]$VersionFile, [string]$ServiceName) {
    $version = $null
    if (Test-Path -LiteralPath $VersionFile -PathType Leaf) {
        $version = ([IO.File]::ReadAllText($VersionFile) -split "`n")[0].Trim()
    }
    $status = 'missing'
    $startType = 'missing'
    $service = Get-Service -Name $ServiceName -ErrorAction SilentlyContinue
    if ($null -ne $service) {
        $status = [string]$service.Status
        $startType = [string]$service.StartType
    }
    return @{ Version = $version; Status = $status; StartType = $startType; Running = ($status -ceq 'Running'); Automatic = ($startType -ceq 'Automatic') }
}

# Step 10 (D120, D121): puts the CloudWatch agent of one version in place and applies its config.
# - Left alone, with no download, no msiexec and no ctl, when the installed version is Version, the
#   record at RecordPath is byte for byte ConfigSource, and the service is running and automatic.
# - A version other than Version, or none, is replaced: <Base>/windows/amd64/<Version>/
#   amazon-cloudwatch-agent.msi is downloaded into the temp folder, its SHA-256 checked against Sha256
#   before msiexec sees it (one that differs installs nothing), and installed by the MSI's own major
#   upgrade. The download is removed whatever happens.
# - The download is bounded by -TimeoutSec 600 and, under PowerShell 7 alone, -OperationTimeoutSeconds 60 (D121, as
#   amended), each splatted from one hashtable so Windows PowerShell 5.1, which has no -OperationTimeoutSeconds, parses
#   and runs the step. Under 5.1 -TimeoutSec is the request's own timeout; under PowerShell 7 it is an alias of
#   -ConnectionTimeoutSeconds, which bounds the connect, and -OperationTimeoutSeconds bounds any stall of 60 seconds,
#   not the whole body, so a slow but steady download finishes. A timeout is a failed download.
# - The config is applied with the agent's own control tool, run by PowerShellPath, whose -s starts
#   the service, its stdout and stderr sent to NUL, and waited for at most CtlLimitSeconds: past
#   that the tool and all it started are ended and the step fails, with no record, so the next
#   sync applies again. msiexec is waited for without a limit, and MUST NOT be stopped: a killed
#   client does not stop the Installer service's install (D121). Then the service is set to start
#   automatically when it does not, and waited for at most ServiceWaitSeconds to read Running; past
#   that the check gives its "after the install" reason. The record is written only once the
#   version, the service and the start type are as pinned, so a failure is retried by the next sync.
# Returns the Installed: line and throws one error otherwise; the caller turns it into the warning.
function Install-AgentspaceCloudWatchAgent([string]$Version, [string]$Sha256, [string]$Base, [string]$ConfigSource, [string]$RecordPath, [string]$MsiexecPath, [string]$PowerShellPath, [string]$CtlPath, [string]$VersionFile, [string]$ServiceName, [int]$CtlLimitSeconds, [int]$ServiceWaitSeconds) {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $msiName = 'amazon-cloudwatch-agent.msi'
    $msiUrl = $Base + '/windows/amd64/' + $Version + '/' + $msiName
    $doneLine = 'Installed: CloudWatch agent ' + $Version + ' sends memory and disk to CWAgent every 60 seconds ('
    if (-not (Test-Path -LiteralPath $ConfigSource -PathType Leaf)) {
        throw 'cloudwatch-agent.json is missing beside install.ps1; run agentspace-operator sync, which sends it'
    }
    $configBytes = [IO.File]::ReadAllBytes($ConfigSource)
    $recordBytes = $null
    if (Test-Path -LiteralPath $RecordPath -PathType Leaf) { $recordBytes = [IO.File]::ReadAllBytes($RecordPath) }
    $found = Get-AgentspaceCloudWatchState $VersionFile $ServiceName
    $pinnedThere = ($null -ne $found.Version -and $found.Version -ceq $Version)
    if ($pinnedThere -and (Test-AgentspaceSameBytes $recordBytes $configBytes) -and $found.Running -and $found.Automatic) {
        return ($doneLine + 'already there)')
    }
    if ($pinnedThere) {
        $how = 'config applied'
    } else {
        if ($null -eq $found.Version) { $how = 'installed' } else { $how = 'replaced ' + $found.Version }
        $msiPath = Join-Path ([IO.Path]::GetTempPath()) $msiName
        $download = @{ UseBasicParsing = $true; Uri = $msiUrl; OutFile = $msiPath; TimeoutSec = 600 }
        if ($PSVersionTable.PSVersion.Major -ge 7) { $download['OperationTimeoutSeconds'] = 60 }
        try {
            try {
                Invoke-WebRequest @download
            } catch {
                throw ($msiUrl + ' could not be downloaded (' + $_.Exception.Message + ')')
            }
            $actual = (Get-FileHash -LiteralPath $msiPath -Algorithm SHA256).Hash.ToLowerInvariant()
            if ($actual -cne $Sha256.ToLowerInvariant()) {
                throw ($msiName + ' from ' + $msiUrl + ' has SHA-256 ' + $actual + ', not the pinned ' + $Sha256 + '; it was removed and nothing was installed')
            }
            $code = Invoke-AgentspaceProgram $MsiexecPath @('/i', $msiPath, '/qn', '/norestart')
        } finally {
            Remove-Item -LiteralPath $msiPath -Force -ErrorAction SilentlyContinue
        }
        if ($code -ne 0 -and $code -ne 3010) { throw ('msiexec exited ' + $code + ' installing amazon-cloudwatch-agent ' + $Version) }
    }
    $code = Invoke-AgentspaceProgramLimited $PowerShellPath @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $CtlPath, '-a', 'fetch-config', '-m', 'ec2', '-s', '-c', ('file:' + $ConfigSource)) $CtlLimitSeconds
    if ($null -eq $code) { throw ('amazon-cloudwatch-agent-ctl did not finish applying cloudwatch-agent.json within ' + $CtlLimitSeconds + ' seconds and was stopped') }
    if ($code -ne 0) { throw ('amazon-cloudwatch-agent-ctl exited ' + $code + ' applying cloudwatch-agent.json') }
    $now = Get-AgentspaceCloudWatchState $VersionFile $ServiceName
    if (-not $now.Automatic) {
        try {
            Set-Service -Name $ServiceName -StartupType Automatic
        } catch {
            throw ('the service ' + $ServiceName + ' could not be set to start automatically (' + $_.Exception.Message + ')')
        }
    }
    # The ctl's -s starts the service, which may still be starting: it is waited for, at most ServiceWaitSeconds, to read
    # Running. A wait that runs out is no failure of its own; the check below reads the state and gives the reason.
    $service = Get-Service -Name $ServiceName -ErrorAction SilentlyContinue
    if ($null -ne $service) {
        try { $service.WaitForStatus('Running', [TimeSpan]::FromSeconds($ServiceWaitSeconds)) } catch { }
    }
    $now = Get-AgentspaceCloudWatchState $VersionFile $ServiceName
    if ($null -eq $now.Version -or $now.Version -cne $Version) {
        if ($null -eq $now.Version) { $seen = 'no CWAGENT_VERSION' } else { $seen = 'CWAGENT_VERSION ' + $now.Version }
        throw ('after the install, ' + $seen + ' where ' + $Version + ' was expected')
    }
    if (-not ($now.Running -and $now.Automatic)) {
        throw ('after the install, the service ' + $ServiceName + ' is ' + $now.Status + ' with start type ' + $now.StartType + ' where Running and Automatic was expected')
    }
    Copy-AgentspaceFile $ConfigSource $RecordPath
    return ($doneLine + $how + ')')
}

# The seam's one step: nothing before or after it runs.
if ($underSeam) {
    Install-AgentspaceSshdConfig $env:AGENTSPACE_SSHD_CONFIG $env:AGENTSPACE_SSHD_TEST_PROGRAM
    exit 0
}

# 2. sync sends the CA's public key beside these files; it is never in the repository (D17).
$caSource = Join-Path $PSScriptRoot 'agentspace_ca.pub'
Test-AgentspaceCaFile $caSource

# 3. C:\ProgramData\agentspace, so no account but an administrator can change a script SYSTEM runs.
foreach ($folder in @($agentspaceDir, (Join-Path $agentspaceDir 'bin'), (Join-Path $agentspaceDir 'localswim'))) {
    if (-not (Test-Path -LiteralPath $folder -PathType Container)) { New-Item -ItemType Directory -Path $folder -Force | Out-Null }
}
Set-AgentspaceFolderRules $agentspaceDir
# This run's warnings alone: a file that cannot be emptied changes nothing else.
$installWarnings = Join-Path $agentspaceDir 'install-warnings'
try { [IO.File]::WriteAllText($installWarnings, '') } catch { }

# 4. The host agent's files, each replaced; idle.conf only when it differs.
$installs = @(
    @('agentspace-boot.ps1', $agentspaceDir),
    @('agentspace-dcv.ps1', $agentspaceDir),
    @('agentspace-disk.ps1', $agentspaceDir),
    @('agentspace-forwards.ps1', $agentspaceDir),
    @('agentspace-patch.ps1', $agentspaceDir),
    @('agentspace-patch-check.ps1', $agentspaceDir),
    @('agentspace-idle-check.ps1', $agentspaceDir),
    @('agentspace-tools.ps1', $agentspaceDir),
    @('agentspace-gpu.ps1', $agentspaceDir),
    @('localswim.ps1', (Join-Path $agentspaceDir 'bin')),
    @('localswim', (Join-Path $agentspaceDir 'bin')),
    @('agentspace-touch.ps1', (Join-Path $agentspaceDir 'bin')),
    @('agentspace-touch', (Join-Path $agentspaceDir 'bin')),
    @('agentspace-desktop-setup.ps1', $agentspaceDir),
    @('agentspace-desktop.ps1', (Join-Path $agentspaceDir 'bin')),
    @('agentspace-desktop', (Join-Path $agentspaceDir 'bin')),
    @('agentspace-tailscale.ps1', $agentspaceDir),
    @('idle.conf', $agentspaceDir)
)
# The record of the agentspace-forwards.ps1 last started (step 8) goes before that script is replaced by another, so an
# install that stops half way cannot leave a record of one script beside a loop that a trigger started with the other.
$forwardsRecord = Join-Path $agentspaceDir 'forwards-started'
$forwardsPair = @(foreach ($folder in $agentspaceDir, $PSScriptRoot) { $file = Join-Path $folder 'agentspace-forwards.ps1'; if ([IO.File]::Exists($file)) { [Convert]::ToBase64String([IO.File]::ReadAllBytes($file)) } })
if ($forwardsPair.Count -ne 2 -or $forwardsPair[0] -cne $forwardsPair[1]) { [IO.File]::Delete($forwardsRecord) }
foreach ($entry in $installs) {
    $source = Join-Path $PSScriptRoot $entry[0]
    $destination = Join-Path $entry[1] $entry[0]
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
        Write-AgentspaceError ('install.ps1: ' + $entry[0] + ' is missing beside install.ps1; run agentspace-operator sync, which sends it')
        exit 1
    }
    if ($entry[0] -eq 'idle.conf' -and (Test-Path -LiteralPath $destination -PathType Leaf)) {
        if (Test-AgentspaceSameBytes ([IO.File]::ReadAllBytes($source)) ([IO.File]::ReadAllBytes($destination))) { continue }
    }
    Copy-AgentspaceFile $source $destination
}

# The proof file (D153 F12): made when it is missing, empty. A file already there keeps its content, and
# step 8 stamps its time. Its rule is put right at every run.
$aliveFile = Join-Path $agentspaceDir 'alive'
if (-not (Test-Path -LiteralPath $aliveFile -PathType Leaf)) { [IO.File]::WriteAllBytes($aliveFile, [byte[]]@()) }
Set-AgentspaceProofFileRules $aliveFile
Write-AgentspaceOut 'Installed: proof of life, agentspace-touch and the proof file (users may write it), stamped at boot by the boot task'

# 5. Windows Update's own installs and restarts off again, for a policy changed by hand.
Set-AgentspaceUpdatePolicy

# 6. The machine PATH: agentspace's bin, then agent's .local\bin and AppData\Roaming\npm, each
# appended when it is not already an entry (N15, #0166's twin).
$agentProfile = $null
try {
    $agentSid = (New-Object System.Security.Principal.NTAccount('agent')).Translate([System.Security.Principal.SecurityIdentifier]).Value
    $profileKey = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\' + $agentSid
    $agentProfile = (Get-ItemProperty -LiteralPath $profileKey -Name 'ProfileImagePath').ProfileImagePath
} catch {
    $agentProfile = $null
}
if ([string]::IsNullOrEmpty($agentProfile)) { $agentProfile = $env:USERPROFILE }
$toolFolders = @((Join-Path $agentspaceDir 'bin'), (Join-Path $agentProfile '.local\bin'), (Join-Path $agentProfile 'AppData\Roaming\npm'))
$envKey = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey('SYSTEM\CurrentControlSet\Control\Session Manager\Environment', $true)
$machinePath = [string]$envKey.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
$entries = @($machinePath -split ';')
$added = @()
foreach ($folder in $toolFolders) {
    $want = $folder.TrimEnd('\')
    $present = $false
    foreach ($entry in ($entries + $added)) {
        foreach ($form in @($entry, [Environment]::ExpandEnvironmentVariables($entry))) {
            if ([string]::Equals($form.TrimEnd('\'), $want, [StringComparison]::OrdinalIgnoreCase)) { $present = $true }
        }
    }
    if (-not $present) { $added += $folder }
}
if ($added.Count -gt 0) {
    if ($machinePath -eq '') { $newPath = ($added -join ';') }
    elseif ($machinePath.EndsWith(';')) { $newPath = $machinePath + ($added -join ';') }
    else { $newPath = $machinePath + ';' + ($added -join ';') }
    $envKey.SetValue('Path', $newPath, [Microsoft.Win32.RegistryValueKind]::ExpandString)
    Write-AgentspaceOut 'Installed: the machine PATH holds agentspace''s and agent''s tool folders (added)'
} else {
    Write-AgentspaceOut 'Installed: the machine PATH holds agentspace''s and agent''s tool folders (already there)'
}
$envKey.Close()

# 7. DefaultShell's rule.
$loginShell = Set-AgentspaceDefaultShell
Write-AgentspaceOut ('Installed: the login shell is ' + $loginShell)

# 8. The scheduled tasks, each in \agentspace\, as SYSTEM with the highest privileges, starting
# PowerShell 7 by its full path, and never a second instance while one runs (N21).
$taskPath = '\agentspace\'
$principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
function New-AgentspaceTaskAction([string]$Script) {
    $argument = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File ' + (ConvertTo-AgentspaceArgument (Join-Path $agentspaceDir $Script))
    return New-ScheduledTaskAction -Execute $pwsh7Path -Argument $argument
}
function New-AgentspaceTaskSettings([int]$LimitMinutes, [hashtable]$More = @{}) {
    return New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew -ExecutionTimeLimit (New-TimeSpan -Minutes $LimitMinutes) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries @More
}
$bootTrigger = New-ScheduledTaskTrigger -AtStartup
# A sync is somebody's work, so it is proof of life (#0553). It is stamped before the idle task is registered,
# which starts a check a minute later: on a host with no proof for an hour, that check would otherwise power the
# host off under this sync.
[IO.File]::SetLastWriteTimeUtc($aliveFile, [DateTime]::UtcNow)
Register-ScheduledTask -TaskPath $taskPath -TaskName 'agentspace-boot' -Action (New-AgentspaceTaskAction 'agentspace-boot.ps1') -Trigger $bootTrigger -Principal $principal -Settings (New-AgentspaceTaskSettings 10) -Force | Out-Null
Register-ScheduledTask -TaskPath $taskPath -TaskName 'agentspace-patch' -Action (New-AgentspaceTaskAction 'agentspace-patch.ps1') -Principal $principal -Settings (New-AgentspaceTaskSettings 20) -Force | Out-Null
Register-ScheduledTask -TaskPath $taskPath -TaskName 'agentspace-idle' -Action (New-AgentspaceTaskAction 'agentspace-idle-check.ps1') -Trigger (New-AgentspaceIdleTriggers) -Principal $principal -Settings (New-AgentspaceTaskSettings 4) -Force | Out-Null
# The loop that ends a dead session that holds the board's ports (D206 W6; #0557). A limit of 0 minutes is no limit
# (PT0S), and priority 4 is an ordinary program's, without which a busy processor holds its looks up. The idle
# check's two triggers start it again within 5 minutes of an end, on the boot it is registered in too. It is stopped only when its script differs from the one last started, since a
# stop forgets every silence it has counted, and its end is waited for, since a start is ignored while one runs. The script
# last started is known by its SHA-256 in forwards-started. That record is removed before a stop and written only once the
# task runs, so an install that stopped half way is mended by the next.
try {
    $forwardsTriggers = @(New-ScheduledTaskTrigger -AtStartup) + @(New-AgentspaceIdleTriggers)
    Register-ScheduledTask -TaskPath $taskPath -TaskName 'agentspace-forwards' -ErrorAction Stop -Action (New-AgentspaceTaskAction 'agentspace-forwards.ps1') -Trigger $forwardsTriggers -Principal $principal -Settings (New-AgentspaceTaskSettings 0 @{ Priority = 4 }) -Force | Out-Null
    $forwardsHash = [System.Security.Cryptography.SHA256]::Create().ComputeHash([IO.File]::ReadAllBytes((Join-Path $agentspaceDir 'agentspace-forwards.ps1')))
    $forwardsNow = [BitConverter]::ToString($forwardsHash).Replace('-', '').ToLowerInvariant() + "`n"
    $forwardsStarted = ''
    if ([IO.File]::Exists($forwardsRecord)) { $forwardsStarted = [IO.File]::ReadAllText($forwardsRecord) }
    if ($forwardsStarted -cne $forwardsNow) {
        [IO.File]::Delete($forwardsRecord)
        if ([string](Get-ScheduledTask -TaskPath $taskPath -TaskName 'agentspace-forwards' -ErrorAction Stop).State -eq 'Running') { Stop-ScheduledTask -TaskPath $taskPath -TaskName 'agentspace-forwards' -ErrorAction Stop }
        for ($i = 0; $i -lt 60 -and [string](Get-ScheduledTask -TaskPath $taskPath -TaskName 'agentspace-forwards' -ErrorAction Stop).State -eq 'Running'; $i++) { Start-Sleep -Milliseconds 500 }
        if ([string](Get-ScheduledTask -TaskPath $taskPath -TaskName 'agentspace-forwards' -ErrorAction Stop).State -eq 'Running') { throw 'The one that runs did not stop within 30 seconds' }
    }
    Start-ScheduledTask -TaskPath $taskPath -TaskName 'agentspace-forwards' -ErrorAction Stop
    for ($i = 0; $i -le 20; $i++) {
        $forwardsState = [string](Get-ScheduledTask -TaskPath $taskPath -TaskName 'agentspace-forwards' -ErrorAction Stop).State
        if ($forwardsState -eq 'Running') { break }
        if ($i -lt 20) { Start-Sleep -Milliseconds 500 }
    }
    if ($forwardsState -ne 'Running') { throw ('Its task reads ' + $forwardsState + ', not Running, 10 seconds after its start') }
    # One that cannot be set up runs for a moment before it ends.
    Start-Sleep -Seconds 5
    $forwardsState = [string](Get-ScheduledTask -TaskPath $taskPath -TaskName 'agentspace-forwards' -ErrorAction Stop).State
    if ($forwardsState -ne 'Running') { throw ('Its task reads ' + $forwardsState + ' 5 seconds after it ran; its log, forwards.log, may say why') }
    [IO.File]::WriteAllText($forwardsRecord, $forwardsNow)
    Write-AgentspaceOut ('Installed: agentspace-forwards ends a dead session that holds the board''s ports (task ' + $forwardsState + ')')
} catch {
    Write-AgentspaceWarning ('install.ps1: warning: agentspace-forwards was not started: ' + ($_.Exception.Message -replace '\s+', ' ') + '; a dead session may hold the board''s ports, the host is usable, and the next sync tries again')
}
$idleState = [string](Get-ScheduledTask -TaskPath $taskPath -TaskName 'agentspace-idle').State
$patchState = [string](Get-ScheduledTask -TaskPath $taskPath -TaskName 'agentspace-patch').State
Write-AgentspaceOut ('Installed: idle check (task ' + $idleState + '), patch at boot (task ' + $patchState + ')')

# Then gh and git use the project's GitHub token (D206 K; #0551). sshd is not restarted for GH_CONFIG_DIR:
# on Windows Server 2025 the next new ssh session saw a machine variable set while sshd was running
# (host B, 2026-12-25). A failure of either is one warning line on stderr and does not stop the steps after it,
# as step 10's does not, and the next sync tries again.
try {
    $ghFolderLine = Install-AgentspaceGhFolder $agentProfile { [Environment]::GetEnvironmentVariable('GH_CONFIG_DIR', 'Machine') } { param($value) [Environment]::SetEnvironmentVariable('GH_CONFIG_DIR', $value, 'Machine') }
    Write-AgentspaceOut $ghFolderLine
} catch {
    Write-AgentspaceWarning ('install.ps1: warning: gh''s folder was not set up: ' + ($_.Exception.Message -replace '\s+', ' ') + '; gh may not use the project''s GitHub token, the host is usable, and the next sync tries again')
}
try {
    Write-AgentspaceOut (Set-AgentspaceGitHubHelper $gitExe $ghExe)
} catch {
    Write-AgentspaceWarning ('install.ps1: warning: git was not set to ask gh for github.com''s credentials: ' + ($_.Exception.Message -replace '\s+', ' ') + '; git may not use the project''s GitHub token, the host is usable, and the next sync tries again')
}

# 9. The CA's public key and sshd_config's agentspace lines.
Install-AgentspaceSshdConfig $hostSshdConfig ''

# 10. The CloudWatch agent (D120, D121). A failure is one warning line on stderr and changes nothing
# else, so the exit status stays the other steps' and the host stays usable without memory in the
# console; the next sync tries again.
try {
    $cloudWatchLine = Install-AgentspaceCloudWatchAgent $CloudWatchAgentVersion $CloudWatchAgentMsiSha256 $CloudWatchAgentBase (Join-Path $PSScriptRoot 'cloudwatch-agent.json') $cloudWatchRecord $cloudWatchMsiexec $powershell51Path $cloudWatchCtl $cloudWatchVersionFile $cloudWatchService $cloudWatchCtlLimitSeconds $cloudWatchServiceWaitSeconds
    Write-AgentspaceOut $cloudWatchLine
} catch {
    Write-AgentspaceWarning ('install.ps1: warning: the CloudWatch agent was not set up: ' + $_.Exception.Message + '; memory is not reported, the host is usable, and the next sync tries again')
}

# 11. Last, this boot's patch run, when it has not finished (#0163's twin).
$patchedPath = Join-Path $agentspaceDir 'patched'
$patchedThisBoot = $false
if (Test-Path -LiteralPath $patchedPath -PathType Leaf) {
    $patchedWrite = [DateTimeOffset]::new((Get-Item -LiteralPath $patchedPath -Force).LastWriteTimeUtc).ToUnixTimeSeconds()
    $patchedThisBoot = ($patchedWrite -ge (Get-AgentspaceBootSeconds))
}
if ($patchedThisBoot) {
    Write-AgentspaceOut 'Patch run: finished this boot; not started again'
} else {
    $patchBefore = [string](Get-ScheduledTask -TaskPath $taskPath -TaskName 'agentspace-patch').State
    try {
        Start-ScheduledTask -TaskPath $taskPath -TaskName 'agentspace-patch' -ErrorAction Stop
    } catch {
        Write-AgentspaceError 'install.ps1: Task Scheduler refused to start agentspace-patch; this boot''s patch run has not started'
        exit 1
    }
    if ($patchBefore -eq 'Running' -or $patchBefore -eq 'Queued') {
        Write-AgentspaceOut 'Patch run: already running this boot; not started again'
    } else {
        Write-AgentspaceOut 'Patch run: started for this boot, as C:\ProgramData\agentspace\patched is missing'
    }
}
exit 0
