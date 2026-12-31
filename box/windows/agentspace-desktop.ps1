#Requires -Version 7
# agentspace-desktop.ps1: runs a command on a Windows GPU host's signed-in desktop from a session that has
# none, such as one over ssh (D206 P3; docs/operator.md, Windows hosts, "The signed-in desktop"), installed in
# C:\ProgramData\agentspace\bin, which is on the machine PATH, with a Git Bash shim, agentspace-desktop,
# beside it. RFC 2119 keywords; the capitals are load-bearing. It runs under PowerShell 7 alone.
#
#   agentspace-desktop -- <command> [args...]
#   agentspace-desktop size [<width>x<height>]
#
# - The command runs on agent's desktop in the caller's folder, with the caller's environment when the caller
#   is agent (another caller's, SYSTEM's above all, is not passed), and without what PowerShell 7 adds to an
#   environment. Its input, output and errors are the caller's, byte for byte, and its exit code is this program's.
# - size prints the desktop's size, or sets it for good: the file agentspace-desktop-setup.ps1 in the folder above this
#   one's is the command that is run, with -Size.
# - 127 for a command that cannot be found or started, 2 for any other argument shape, and 1, with one line on
#   stderr, when nobody is signed in or the desktop did not answer within 30 seconds.
# - It stamps the proof of life when the command starts and every 5 minutes while it runs, by agentspace-touch's
#   rules, and never after it, however long its last output takes to reach the caller. A failed stamp warns once and
#   changes nothing else.
# - A caller that stops reading is told to the command as a direct start would tell it: its next writes fail. A lost
#   ssh connection is not: the command runs on to its own end with its output thrown away, and is stamped until then.
# - Only -h or --help alone prints help on stdout. It starts no command and stamps nothing.
#
# How it works: the client, in the caller's session, makes four named pipes with a random name (control, input,
# output, errors) and starts the permanent task \agentspace\agentspace-desktop with that name as its one
# argument. The task runs this file as --worker <name> on the desktop, under conhost.exe --headless, so no
# console window appears. The folder, the environment and the arguments go over the control pipe and MUST NOT be
# written to disk or put on a command line of agentspace's.
# - When the client goes away, the worker ends the command's process tree, by exact process ID. A command that
#   ended by itself leaves its own children alone, and one of them that still holds the output is waited for at
#   most 2 seconds.
# - A caller that is itself on a desktop (a session above 0) has the command started directly.
#
# Test-only variables, for box/windows/tests alone (D63); no file or task the install puts on a host sets one:
# AGENTSPACE_ALIVE_FILE and AGENTSPACE_TOUCH_SECONDS are agentspace-touch's. AGENTSPACE_DESKTOP_SIGNED_IN gives
# the signed-in answer, "yes" or "no", or "here" for a caller already on the desktop. With "yes" the caller counts as
# agent; "other" is "yes" for a caller that counts as whoever it is.
# AGENTSPACE_DESKTOP_CONNECTION is the ID of the process whose end means that the ssh connection was lost, in sshd's place.
# AGENTSPACE_DESKTOP_WORKER names how the worker starts in the task's place: "child", as a process of the
# client's, or "none", never. Unset or empty, each means the real thing.

$ErrorActionPreference = 'Stop'

$taskFolder = '\agentspace'
$taskName = 'agentspace-desktop'
$workerWaitSeconds = 30
$drainMilliseconds = 2000
$pipeBytes = 65536
# What a command can have left in its own output pipe when it ends, read after the 2 seconds too.
$leftoverBytes = 65536

function Write-DesktopError([string]$Text) {
    [Console]::Error.WriteLine('agentspace-desktop: ' + $Text)
}

# The calls to Windows itself, made without a compiler, which would slow every command: four that hold its message
# boxes back, three that tell what a standard handle is, and two that tell whether a process has ended.
function Get-DesktopCalls {
    if ($null -ne $script:desktopCalls) { return $script:desktopCalls }
    $assembly = [Reflection.Emit.AssemblyBuilder]::DefineDynamicAssembly([Reflection.AssemblyName]::new('AgentspaceDesktopCalls'), 'Run')
    $type = $assembly.DefineDynamicModule('AgentspaceDesktopCalls').DefineType('AgentspaceDesktopCalls', 'Public')
    foreach ($call in @(
            @('GetThreadErrorMode', [uint32], @()), @('SetThreadErrorMode', [bool], @([uint32], [IntPtr])),
            @('GetErrorMode', [uint32], @()), @('SetErrorMode', [uint32], @([uint32])),
            @('GetStdHandle', [IntPtr], @([int])), @('GetFileType', [uint32], @([IntPtr])),
            @('CompareObjectHandles', [bool], @([IntPtr], [IntPtr])),
            @('OpenProcess', [IntPtr], @([uint32], [bool], [int])), @('WaitForSingleObject', [uint32], @([IntPtr], [uint32])))) {
        $method = $type.DefinePInvokeMethod($call[0], $(if ($call[0] -ceq 'CompareObjectHandles') { 'kernelbase.dll' } else { 'kernel32.dll' }), 'Public, Static, PinvokeImpl', 'Standard', $call[1], [type[]]$call[2], 'Winapi', 'Unicode')
        $method.SetImplementationFlags('PreserveSig')
    }
    $script:desktopCalls = $type.CreateType()
    return $script:desktopCalls
}

# Runs what starts the command with this thread's error mode at 0x8001 (SEM_FAILCRITICALERRORS and
# SEM_NOOPENFILEERRORBOX) beside the bits it had, and puts it back right after, as crates/agentspace-launch does.
# Without it a file that is no program of this Windows' raises a message box that waits for a click, and on a host
# nobody can give one. The command's own mode is not changed by it; the worker changes that for itself.
function Invoke-DesktopQuietly([scriptblock]$Start) {
    $calls = Get-DesktopCalls
    $before = $calls::GetThreadErrorMode()
    [void]$calls::SetThreadErrorMode(($before -bor 0x8001), [IntPtr]::Zero)
    try { return & $Start } finally { [void]$calls::SetThreadErrorMode($before, [IntPtr]::Zero) }
}

# Takes out of what a command is started with what PowerShell 7 put in this process's own environment when it began:
# its folder at the front of PATH, its three module folders at the front of PSModulePath, and .CPL at the end of
# PATHEXT. Left in, Windows PowerShell 5.1 loads PowerShell 7's modules and has no Get-FileHash. What the caller had is
# left, except where it began with the same: PowerShell 7 adds nothing then, and the two cannot be told apart.
function Restore-DesktopEnvironment([Diagnostics.ProcessStartInfo]$Info) {
    $all = $Info.Environment
    foreach ($name in 'PATH', 'PSModulePath', 'PATHEXT') {
        if (-not $all.ContainsKey($name)) { continue }
        $value = [string]$all[$name]
        $front = @()
        if ($name -ceq 'PATH') { $front = @($PSHOME) }
        if ($name -ceq 'PSModulePath') { $front = @(foreach ($scope in 'User', 'Machine', 'Builtin') { [Management.Automation.ModuleIntrinsics]::GetPSModulePath($scope) }) }
        foreach ($folder in $front) {
            if (-not [string]::IsNullOrEmpty($folder) -and $value.StartsWith($folder + ';', [StringComparison]::OrdinalIgnoreCase)) { $value = $value.Substring($folder.Length + 1) }
        }
        # An empty first entry is what PowerShell 7 leaves when the caller had no such variable.
        if ($name -ceq 'PSModulePath') { $value = $value.TrimStart(';') }
        if ($name -ceq 'PATHEXT') { $value = $value -creplace '(^|;)\.CPL$', '' }
        if ($value -ceq '') { [void]$all.Remove($name) } else { $all[$name] = $value }
    }
}

# --- The worker, on the desktop ---------------------------------------------------------------------------------

# One direction of the command's input or output. State is read, write or done, and Waited runs while it is read.
function New-DesktopPump($Source, $Target) {
    return [pscustomobject]@{ Source = $Source; Target = $Target; Buffer = [byte[]]::new($pipeBytes); State = 'idle'; Task = $null; Leftover = 0; Waited = [Diagnostics.Stopwatch]::new() }
}

function Close-DesktopPump($Pump) {
    $Pump.State = 'done'
    $Pump.Task = $null
    # Each end tells its own side: the reader sees the end, a writer sees that nobody reads any more.
    try { $Pump.Target.Dispose() } catch { }
    try { $Pump.Source.Dispose() } catch { }
}

# Moves a pump on when its task has ended. Bytes are passed as they are.
function Step-DesktopPump($Pump) {
    if ($Pump.State -eq 'done') { return }
    try {
        if ($Pump.State -eq 'read') {
            $Pump.Waited.Stop()
            $count = $Pump.Task.GetAwaiter().GetResult()
            if ($count -eq 0) { Close-DesktopPump $Pump; return }
            $Pump.Leftover += $count
            $Pump.State = 'write'
            $Pump.Task = $Pump.Target.WriteAsync($Pump.Buffer, 0, $count)
            return
        }
        if ($Pump.State -eq 'write') {
            [void]$Pump.Task.GetAwaiter().GetResult()
            $Pump.Target.Flush()
        }
        $Pump.State = 'read'
        $Pump.Waited.Start()
        $Pump.Task = $Pump.Source.ReadAsync($Pump.Buffer, 0, $Pump.Buffer.Length)
    } catch {
        Close-DesktopPump $Pump
    }
}

function Connect-DesktopPipe([string]$Name, [IO.Pipes.PipeDirection]$Direction) {
    $pipe = [IO.Pipes.NamedPipeClientStream]::new('.', $Name, $Direction, [IO.Pipes.PipeOptions]::Asynchronous)
    $pipe.Connect(5000)
    return $pipe
}

function Read-DesktopBytes($Stream, [int]$Count) {
    $bytes = [byte[]]::new($Count)
    $Stream.ReadExactly($bytes, 0, $Count)
    return , $bytes
}

function Send-DesktopLine($Stream, [string]$Text) {
    $bytes = [Text.Encoding]::ASCII.GetBytes($Text + "`n")
    $Stream.Write($bytes, 0, $bytes.Length)
    $Stream.Flush()
}

function Invoke-DesktopWorker([string]$PipeName) {
    $control = Connect-DesktopPipe ($PipeName + '-control') InOut
    $inPipe = Connect-DesktopPipe ($PipeName + '-in') In
    $outPipe = Connect-DesktopPipe ($PipeName + '-out') Out
    $errPipe = Connect-DesktopPipe ($PipeName + '-err') Out

    # The request: a length, then text parts, each ended by a NUL, which none of them can hold.
    $length = [BitConverter]::ToInt32((Read-DesktopBytes $control 4), 0)
    $parts = [Text.Encoding]::UTF8.GetString((Read-DesktopBytes $control $length)).Split([char]0)
    $startInfo = [Diagnostics.ProcessStartInfo]::new($parts[0])
    $startInfo.WorkingDirectory = $parts[1]
    $startInfo.UseShellExecute = $false
    $startInfo.CreateNoWindow = $true
    $startInfo.RedirectStandardInput = $true
    $startInfo.RedirectStandardOutput = $true
    $startInfo.RedirectStandardError = $true
    $argCount = [int]$parts[3]
    for ($i = 0; $i -lt $argCount; $i++) { $startInfo.ArgumentList.Add($parts[4 + $i]) }
    if ($parts[2] -ceq 'env') {
        $startInfo.Environment.Clear()
        for ($i = 4 + $argCount; $i -lt $parts.Length - 1; $i++) {
            $at = $parts[$i].IndexOf('=', 1)
            if ($at -gt 0) { $startInfo.Environment[$parts[$i].Substring(0, $at)] = $parts[$i].Substring($at + 1) }
        }
    } else {
        Restore-DesktopEnvironment $startInfo
    }

    # The command inherits this process's error mode, so a DLL that it lacks raises no message box either, which
    # Windows would show after the start. It is set beside the bits the process had.
    $calls = Get-DesktopCalls
    [void]$calls::SetErrorMode($calls::GetErrorMode() -bor 0x8001)
    try {
        $command = Invoke-DesktopQuietly { [Diagnostics.Process]::Start($startInfo) }
    } catch {
        Send-DesktopLine $control 'refused'
        return
    }
    # A client that is lost right after its request fails the very next step, so any failure from here ends the tree.
    # A command that has ended by itself leaves its children alone here too.
    try {
        Wait-DesktopCommand $command $control $inPipe $outPipe $errPipe
    } catch {
        if (-not $command.HasExited) { try { $command.Kill($true) } catch { } }
        throw
    }
}

# Passes everything between the client and the command that was started, until the command has ended.
function Wait-DesktopCommand($command, $control, $inPipe, $outPipe, $errPipe) {
    Send-DesktopLine $control 'started'

    $pumps = @(
        (New-DesktopPump $inPipe $command.StandardInput.BaseStream),
        (New-DesktopPump $command.StandardOutput.BaseStream $outPipe),
        (New-DesktopPump $command.StandardError.BaseStream $errPipe)
    )
    foreach ($pump in $pumps) { Step-DesktopPump $pump }
    # The client sends nothing more, so this read ends only when the client is gone.
    $gone = $control.ReadAsync([byte[]]::new(1), 0, 1)
    $ended = $command.WaitForExitAsync()

    while (-not $ended.IsCompleted) {
        $tasks = [Threading.Tasks.Task[]]@(@($ended, $gone) + @($pumps | Where-Object { $_.State -ne 'done' } | ForEach-Object { $_.Task }))
        [void][Threading.Tasks.Task]::WaitAny($tasks)
        if ($gone.IsCompleted -and -not $ended.IsCompleted) {
            try { $command.Kill($true) } catch { }
            return
        }
        foreach ($pump in $pumps) { if ($null -ne $pump.Task -and $pump.Task.IsCompleted) { Step-DesktopPump $pump } }
    }
    $code = $command.ExitCode
    # Sent before the rest of the output, which a slow caller can take long over: the client stamps no more from here.
    try { Send-DesktopLine $control 'ended' } catch { }

    # What the command wrote is passed on whole, however slowly the client reads. Only the wait for more from a
    # child of its own that still holds the output ends, after 2 seconds of waiting: the time a slow client takes is
    # not counted, or the last bytes in the command's own pipe would be lost.
    $output = @($pumps[1], $pumps[2])
    foreach ($pump in $output) {
        $pump.Leftover = 0
        if ($pump.State -eq 'read') { $pump.Waited.Restart() } else { $pump.Waited.Reset() }
    }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        foreach ($pump in $output) {
            while ($null -ne $pump.Task -and $pump.Task.IsCompleted) { Step-DesktopPump $pump }
            $quiet = $pump.State -eq 'read' -and $pump.Waited.ElapsedMilliseconds -ge $drainMilliseconds
            $flood = $clock.ElapsedMilliseconds -ge $drainMilliseconds -and $pump.Leftover -gt $leftoverBytes
            if ($quiet -or $flood) { Close-DesktopPump $pump }
        }
        $open = @($output | Where-Object { $_.State -ne 'done' })
        if ($open.Count -eq 0 -or $gone.IsCompleted) { break }
        [void][Threading.Tasks.Task]::WaitAny([Threading.Tasks.Task[]]@(@($gone) + @($open | ForEach-Object { $_.Task })), 100)
    }
    try { Send-DesktopLine $control ('exit ' + $code) } catch { }
}

if ($args.Count -eq 2 -and [string]$args[0] -ceq '--worker') {
    $workerExit = 0
    try { Invoke-DesktopWorker ([string]$args[1]) } catch { $workerExit = 1 }
    # Exits at once: a read of the client's input may still be waiting.
    [Environment]::Exit($workerExit)
}

# --- The client, in the caller's session --------------------------------------------------------------------------

# PowerShell splits an argument such as -name:value in $args, so the arguments are read from the process's own
# command line. Called by name from inside PowerShell, this file starts itself as a process of its own.
$raw = [Environment]::GetCommandLineArgs()
$at = -1
for ($i = 1; $i -lt $raw.Length; $i++) {
    if ($raw[$i] -ieq '-File') { $at = $i + 1; break }
}
$own = $false
if ($at -gt 0 -and $at -lt $raw.Length) {
    try { $own = [IO.Path]::GetFullPath($raw[$at]) -ieq [IO.Path]::GetFullPath($PSCommandPath) } catch { $own = $false }
}
# A call by name can lose its first --. As for size, a word behind that separator belongs to the command.
if ($own) {
    $given = @($raw | Select-Object -Skip ($at + 1))
} else {
    $given = @($args)
}
$asksHelp = $given.Count -gt 0 -and [string]$given[0] -cin '-h', '--help' -and
    ($own -or [string]$MyInvocation.Statement -cnotmatch '(^|\s)--\s+[''"]?--?h')
if ($asksHelp -and $given.Count -eq 1) {
    @'
Run a command on a Windows GPU host's signed-in desktop or set its size.
RFC 2119 keywords apply.

Usage
  agentspace-desktop -- <command> [args...]
  agentspace-desktop size [<width>x<height>]
  agentspace-desktop -h | --help    Print help without using the desktop.

An SSH session has no desktop. A program that opens a window or draws
with the GPU MUST run through this command from Git Bash or PowerShell 7.
Older PowerShell versions can refuse it and leave a stale exit code.

Examples
  agentspace-desktop size
  agentspace-desktop size 1720x1440
  agentspace-desktop -- pwsh -NoProfile -File check.ps1 > run.log 2>&1

Running a command
  When you run as agent, the command uses your folder and environment.
  Input, output, errors and the exit code pass through. For a long run
  you SHOULD send output to a log as above and read the log.
  In PowerShell, arguments like '-name:value' MUST be quoted. In Git Bash
  the command can be /c/tools/app.exe but paths in arguments MUST use
  Windows form such as C:/work.

  The command proves life every 5 minutes until it exits. It needs no
  agentspace-touch. Helpers left running give no proof. Their output can
  be lost after 2 seconds of silence. If SSH drops, the command runs on
  and its output is discarded. The lease MUST cover the run, so renew it
  before expiry if needed. See agentspace guide windows for the viewer.

  Exit 127 means the command could not start. Exit 1 can mean no sign-in
  or no answer in 30 seconds. Just after boot, try again in a minute.
  Exit 2 means wrong arguments. A program can return any of these too.
  The line on stderr tells them apart. Git Bash keeps only the low byte.
  For the full code you MUST use PowerShell 7 and read $LASTEXITCODE.

Choosing a size
  A new host starts at 1920x1080. A project SHOULD set its size during
  setup before work begins. A running program may need a restart to see a
  change. The size persists through sign-ins, stops, restarts and syncs.
  It is also meant to survive a resize of the host. That case is untested.

  Both dimensions MUST be even, width 640 to 4096 and height 480 to 2160.
  The shape MUST be no wider than 32 to 9. The separator is a lowercase x.
  The screen may refuse a size within those limits.

  With no dimensions, size prints the current size. With dimensions it
  sets and prints them. Exit 0 confirms the requested size. Exit 2 means
  bad syntax. Exit 1 gives a reason on stderr and says if a restart is
  needed. A printed size with exit 1 can differ from the requested size,
  for example with a connected viewer.

  During image comparisons the size, viewer window and display settings
  SHOULD stay unchanged. A viewer at a custom size is untested.
'@
    exit 0
}

if (-not $own -and -not $asksHelp) {
    # PowerShell drops an unquoted -- before a script sees it, so it is put back. The word size means another thing with
    # none, and there the caller's own statement tells.
    $rest = $given
    $dashes = $rest.Count -eq 0 -or [string]$rest[0] -cne 'size' -or [string]$MyInvocation.Statement -cmatch '(^|\s)--(\s|$)'
    if ($rest.Count -gt 0 -and [string]$rest[0] -ceq '--') { $rest = @($rest | Select-Object -Skip 1) }
    # PowerShell hands a script a,b as one array, and a program the word a,b.
    $rest = @($rest | ForEach-Object { if ($_ -is [array]) { $_ -join ',' } else { $_ } })
    $self = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath)
    if ($dashes) { $self += '--' }
    # What was piped to this script goes on to the command. The variable that holds it MUST NOT be written here by its
    # name after a dollar sign: PowerShell reads this process's own input up for any -File script that does so, and the
    # command would get none.
    $piped = $(if ($MyInvocation.ExpectingInput) { Get-Variable -Name input -ValueOnly })
    if ($MyInvocation.ExpectingInput) { $piped | & ([Environment]::ProcessPath) @self @rest } else { & ([Environment]::ProcessPath) @self @rest }
    exit $LASTEXITCODE
}

# The size is a command like any other, run on the desktop, where alone the screens can be seen.
if ($given.Count -in 1, 2 -and $given[0] -ceq 'size' -and ($given.Count -eq 1 -or $given[1] -cmatch '\A[1-9][0-9]{2,4}x[1-9][0-9]{2,4}\z')) {
    $sizeCommand = @([Environment]::ProcessPath, '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path (Split-Path -Parent $PSScriptRoot) 'agentspace-desktop-setup.ps1'), '-Size')
    if ($given.Count -eq 2) { $sizeCommand += '-To', $given[1] }
    $given = @('--') + $sizeCommand
}
if ($given.Count -lt 2 -or $given[0] -cne '--') {
    [Console]::Error.WriteLine('Usage: agentspace-desktop -- <command> [args...], or agentspace-desktop size [<width>x<height>]')
    exit 2
}
$commandName = $given[1]
$commandArgs = @($given | Select-Object -Skip 2)

$aliveFile = [Environment]::GetEnvironmentVariable('AGENTSPACE_ALIVE_FILE')
if ([string]::IsNullOrEmpty($aliveFile)) { $aliveFile = 'C:\ProgramData\agentspace\alive' }
$intervalText = [Environment]::GetEnvironmentVariable('AGENTSPACE_TOUCH_SECONDS')
$intervalSeconds = 300
if ($null -ne $intervalText -and $intervalText -cmatch '^[0-9]{1,6}$') {
    $parsedInterval = [int]::Parse($intervalText, [Globalization.CultureInfo]::InvariantCulture)
    if ($parsedInterval -gt 0) { $intervalSeconds = $parsedInterval }
}
$script:stampWarned = $false

# Stamps the proof file, by agentspace-touch's rules: the file is never made here, and a failure warns once.
function Invoke-DesktopStamp {
    try {
        if ([IO.File]::Exists($aliveFile)) {
            [IO.File]::SetLastWriteTimeUtc($aliveFile, [DateTime]::UtcNow)
            return
        }
    } catch { }
    if (-not $script:stampWarned) {
        $script:stampWarned = $true
        Write-DesktopError 'The proof file could not be stamped; the command goes on.'
    }
}

$signedInSeam = [Environment]::GetEnvironmentVariable('AGENTSPACE_DESKTOP_SIGNED_IN')
$workerSeam = [Environment]::GetEnvironmentVariable('AGENTSPACE_DESKTOP_WORKER')

# The shim keeps Git Bash from converting an argument that looks like a path, and says here what the caller's own
# setting was, so that the command gets that and not the shim's.
$shimSetting = [Environment]::GetEnvironmentVariable('AGENTSPACE_DESKTOP_SHIM')
if (-not [string]::IsNullOrEmpty($shimSetting)) {
    # Removed, and not set to nothing, which would leave the command an empty variable that its caller did not have.
    if ($shimSetting.StartsWith('set:')) {
        [Environment]::SetEnvironmentVariable('MSYS2_ARG_CONV_EXCL', $shimSetting.Substring(4))
    } else {
        Remove-Item -LiteralPath 'Env:MSYS2_ARG_CONV_EXCL' -ErrorAction Ignore
    }
}
Remove-Item -LiteralPath 'Env:AGENTSPACE_DESKTOP_SHIM' -ErrorAction Ignore

# The shim's outermost Git Bash process. Git Bash starts programs in ways that leave a process with no living parent
# in Windows' eyes, so the shim follows Git Bash's own list of parents and the walk to sshd goes on from there.
$outerShell = [Environment]::GetEnvironmentVariable('AGENTSPACE_DESKTOP_SHELL')
Remove-Item -LiteralPath 'Env:AGENTSPACE_DESKTOP_SHELL' -ErrorAction Ignore

# The command, by its resolved path: a name is looked up on the caller's PATH as a shell would.
$resolved = $null
if (-not [string]::IsNullOrEmpty($commandName)) {
    # What cannot be found is said below to be no command, and is not run.
    $found = Get-Command -Name $commandName -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -ne $found) { $resolved = $found.Source }
}
if ($null -eq $resolved -and -not [string]::IsNullOrEmpty($commandName) -and (Test-Path -LiteralPath $commandName -PathType Leaf)) { $resolved = (Resolve-Path -LiteralPath $commandName).ProviderPath }
if ($null -eq $resolved) {
    Write-DesktopError ($commandName + ': command not found')
    exit 127
}
$folder = (Get-Location -PSProvider FileSystem).ProviderPath

# --- A caller already on a desktop ---
$onDesktop = [Diagnostics.Process]::GetCurrentProcess().SessionId -gt 0
if (-not [string]::IsNullOrEmpty($signedInSeam)) { $onDesktop = $signedInSeam -ceq 'here' }
if ($onDesktop) {
    $startInfo = [Diagnostics.ProcessStartInfo]::new($resolved)
    $startInfo.UseShellExecute = $false
    $startInfo.WorkingDirectory = $folder
    foreach ($item in $commandArgs) { $startInfo.ArgumentList.Add($item) }
    Restore-DesktopEnvironment $startInfo
    try {
        $direct = Invoke-DesktopQuietly { [Diagnostics.Process]::Start($startInfo) }
    } catch {
        Write-DesktopError ($commandName + ': the command could not be started')
        exit 127
    }
    Invoke-DesktopStamp
    while (-not $direct.WaitForExit($intervalSeconds * 1000)) { Invoke-DesktopStamp }
    exit $direct.ExitCode
}

# --- A caller with no desktop ---
# A handle to the process that carries the caller's ssh connection, its nearest ancestor whose name begins with sshd,
# or zero when it has none. .Parent looks a parent up by its ID and takes one only when it started before its child,
# since Windows uses IDs again. An sshd that is found and cannot be opened, as one that has just ended, counts as lost.
$lostAlready = [IntPtr]::new(-1)
function Open-DesktopConnection {
    try {
        $id = [Environment]::GetEnvironmentVariable('AGENTSPACE_DESKTOP_CONNECTION')
        if ([string]::IsNullOrEmpty($id)) {
            $process = $(if ([string]::IsNullOrEmpty($outerShell)) { [Diagnostics.Process]::GetCurrentProcess() } else { [Diagnostics.Process]::GetProcessById([int]$outerShell) })
            for ($i = 0; $i -lt 64 -and $null -ne $process -and $process.ProcessName -notlike 'sshd*'; $i++) { $process = $process.Parent }
            if ($null -eq $process -or $process.ProcessName -notlike 'sshd*') { return [IntPtr]::Zero }
            $id = $process.Id
        }
        # 0x00100000 is SYNCHRONIZE, the right to wait for its end and no other.
        $opened = (Get-DesktopCalls)::OpenProcess(0x00100000, $false, [int]$id)
        if ($opened -eq [IntPtr]::Zero) { return $lostAlready }
        return $opened
    } catch { return [IntPtr]::Zero }
}
# Before the desktop is asked, which can take 30 seconds: the handle then tells of a connection lost meanwhile too.
$connection = Open-DesktopConnection

$callerSid = [Security.Principal.WindowsIdentity]::GetCurrent().User
$agentSid = $null
try { $agentSid = ([Security.Principal.NTAccount]::new([Environment]::MachineName, 'agent')).Translate([Security.Principal.SecurityIdentifier]) } catch { }

$signedIn = $false
if (-not [string]::IsNullOrEmpty($signedInSeam)) {
    $signedIn = $signedInSeam -cin 'yes', 'other'
} else {
    # A look that fails reads as nobody. The command is then not run, and -Check, which the message names, asks again.
    $shells = @(Get-Process -Name explorer -IncludeUserName -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -gt 0 -and $_.UserName -like '*\agent' })
    $signedIn = $shells.Count -gt 0
}
$checkAdvice = 'C:\ProgramData\agentspace\agentspace-desktop-setup.ps1 -Check says what is missing.'
if (-not $signedIn) {
    Write-DesktopError ('Nobody is signed in at this host''s desktop, so the command was not run. ' + $checkAdvice)
    exit 1
}

# The pipes: only agent, SYSTEM and the caller may open them.
$pipeName = 'agentspace-desktop-' + [Guid]::NewGuid().ToString('N')
$security = [IO.Pipes.PipeSecurity]::new()
$allowed = @($callerSid, [Security.Principal.SecurityIdentifier]::new('S-1-5-18'))
if ($null -ne $agentSid) { $allowed += $agentSid }
foreach ($sid in $allowed) { $security.AddAccessRule([IO.Pipes.PipeAccessRule]::new($sid, 'FullControl', 'Allow')) }
$security.SetAccessRuleProtection($true, $false)
function New-DesktopPipe([string]$Suffix, [IO.Pipes.PipeDirection]$Direction) {
    return [IO.Pipes.NamedPipeServerStreamAcl]::Create($pipeName + $Suffix, $Direction, 1, [IO.Pipes.PipeTransmissionMode]::Byte, [IO.Pipes.PipeOptions]::Asynchronous, $pipeBytes, $pipeBytes, $security)
}
$control = New-DesktopPipe '-control' InOut
$inPipe = New-DesktopPipe '-in' Out
$outPipe = New-DesktopPipe '-out' In
$errPipe = New-DesktopPipe '-err' In
$waits = [Threading.Tasks.Task[]]@($control.WaitForConnectionAsync(), $inPipe.WaitForConnectionAsync(), $outPipe.WaitForConnectionAsync(), $errPipe.WaitForConnectionAsync())

if ($workerSeam -ceq 'child') {
    $workerInfo = [Diagnostics.ProcessStartInfo]::new([Environment]::ProcessPath)
    foreach ($item in @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath, '--worker', $pipeName)) { $workerInfo.ArgumentList.Add($item) }
    $workerInfo.UseShellExecute = $false
    $workerInfo.CreateNoWindow = $true
    [void][Diagnostics.Process]::Start($workerInfo)
} elseif ([string]::IsNullOrEmpty($workerSeam)) {
    try {
        $scheduler = New-Object -ComObject Schedule.Service
        $scheduler.Connect()
        [void]$scheduler.GetFolder($taskFolder).GetTask($taskName).Run($pipeName)
    } catch {
        Write-DesktopError ('The desktop''s task could not be started, so the command was not run. ' + $checkAdvice)
        exit 1
    }
}
$answered = $false
try { $answered = [Threading.Tasks.Task]::WaitAll($waits, $workerWaitSeconds * 1000) } catch { }
if (-not $answered) {
    Write-DesktopError ('The desktop did not answer within ' + $workerWaitSeconds + ' seconds, so the command was not run. ' + $checkAdvice)
    [Environment]::Exit(1)
}

$request = [Collections.Generic.List[string]]::new()
$request.Add($resolved)
$request.Add($folder)
$passEnvironment = $signedInSeam -ceq 'yes' -or ($null -ne $agentSid -and $agentSid.Equals($callerSid))
$request.Add($(if ($passEnvironment) { 'env' } else { 'none' }))
$request.Add([string]$commandArgs.Count)
foreach ($item in $commandArgs) { $request.Add($item) }
if ($passEnvironment) {
    $callerInfo = [Diagnostics.ProcessStartInfo]::new()
    Restore-DesktopEnvironment $callerInfo
    foreach ($pair in $callerInfo.Environment.GetEnumerator()) { $request.Add($pair.Key + '=' + $pair.Value) }
}
$body = [Text.Encoding]::UTF8.GetBytes(($request -join "`0") + "`0")

# Whether the output broke because the connection was lost. sshd closes it just before it ends, so it is given 2
# seconds. With sshd still there, or none, whoever read the output has closed it.
function Test-DesktopConnectionLost {
    if ($connection -eq $lostAlready) { return $true }
    return $connection -ne [IntPtr]::Zero -and (Get-DesktopCalls)::WaitForSingleObject($connection, 2000) -eq 0
}

# The caller's standard output (-11) or errors (-12). The Console's own stream takes a pipe that nobody reads any more
# for a good write, so the command would never learn that its reader has gone, and a pipe has a stream here that says
# it. Anything else keeps the Console's: a file's writes MUST go to the handle's own place, or output and errors sent
# to one file would overwrite each other. The pipe's stream MUST NOT be a FileStream, which fails when output and
# errors are one pipe that was opened for overlapped writes, as a server's can be.
function Open-DesktopOutput([int]$Which) {
    $calls = Get-DesktopCalls
    $handle = $calls::GetStdHandle($Which)
    if ($calls::GetFileType($handle) -eq 3) {
        return [IO.Pipes.AnonymousPipeClientStream]::new([IO.Pipes.PipeDirection]::Out, [Microsoft.Win32.SafeHandles.SafePipeHandle]::new($handle, $false))
    }
    if ($Which -eq -12) { return [Console]::OpenStandardError() }
    return [Console]::OpenStandardOutput()
}

$exitCode = $null
$refused = $false
try {
    $control.Write([BitConverter]::GetBytes([int]$body.Length), 0, 4)
    $control.Write($body, 0, $body.Length)
    $control.Flush()

    $toOut = Open-DesktopOutput -11
    $toErr = Open-DesktopOutput -12
    # Output and errors in one pipe MUST be written one at a time. Git Bash opens its pipes for overlapped writes, and
    # there two at once lose output or end this process. A buffer of 1 byte holds nothing back and lets one write in at
    # a time. Two pipes MUST NOT share it: a caller that reads one of them first would wait for ever.
    $calls = Get-DesktopCalls
    if ($toOut -is [IO.Pipes.PipeStream] -and $toErr -is [IO.Pipes.PipeStream] -and $calls::CompareObjectHandles($calls::GetStdHandle(-11), $calls::GetStdHandle(-12))) {
        $toOut = [IO.BufferedStream]::new($toOut, 1)
        $toErr = $toOut
    }
    $outCopy = $outPipe.CopyToAsync($toOut)
    $errCopy = $errPipe.CopyToAsync($toErr)
    $inCopy = $null
    $answer = [byte[]]::new(256)
    $text = ''
    $read = $control.ReadAsync($answer, 0, $answer.Length)
    $nextStamp = $null
    while ($null -eq $exitCode -and -not $refused) {
        $tasks = [Collections.Generic.List[Threading.Tasks.Task]]::new()
        $tasks.Add($read)
        foreach ($copy in @($inCopy, $outCopy, $errCopy)) { if ($null -ne $copy) { $tasks.Add($copy) } }
        $wait = -1
        if ($null -ne $nextStamp) { $wait = [int][math]::Max(0, [math]::Min([int]::MaxValue, ($nextStamp - [DateTime]::UtcNow).TotalMilliseconds)) }
        [void][Threading.Tasks.Task]::WaitAny($tasks.ToArray(), $wait)
        # The end of the caller's input reaches the command; an output the caller no longer reads is closed to it.
        if ($null -ne $inCopy -and $inCopy.IsCompleted) { $inPipe.Dispose(); $inCopy = $null }
        # When it was the connection that broke, what the command writes is read on and thrown away. Whether a copy has
        # ended MUST be looked at once: one that broke between two looks would be closed to a command that has to run on.
        if ($null -ne $outCopy -and $outCopy.IsCompleted) {
            if ($outCopy.IsFaulted -and (Test-DesktopConnectionLost)) { $outCopy = $outPipe.CopyToAsync([IO.Stream]::Null) } else { $outPipe.Dispose(); $outCopy = $null }
        }
        if ($null -ne $errCopy -and $errCopy.IsCompleted) {
            if ($errCopy.IsFaulted -and (Test-DesktopConnectionLost)) { $errCopy = $errPipe.CopyToAsync([IO.Stream]::Null) } else { $errPipe.Dispose(); $errCopy = $null }
        }
        if ($read.IsCompleted) {
            $count = $read.GetAwaiter().GetResult()
            if ($count -eq 0) { break }
            $text += [Text.Encoding]::ASCII.GetString($answer, 0, $count)
            while (($end = $text.IndexOf("`n")) -ge 0) {
                $line = $text.Substring(0, $end)
                $text = $text.Substring($end + 1)
                if ($line -ceq 'started') {
                    Invoke-DesktopStamp
                    $nextStamp = [DateTime]::UtcNow.AddSeconds($intervalSeconds)
                    $inCopy = [Console]::OpenStandardInput().CopyToAsync($inPipe)
                } elseif ($line -ceq 'ended') {
                    $nextStamp = $null
                } elseif ($line -ceq 'refused') {
                    $refused = $true
                } elseif ($line.StartsWith('exit ')) {
                    $exitCode = [int]::Parse($line.Substring(5), [Globalization.CultureInfo]::InvariantCulture)
                }
            }
            if ($null -eq $exitCode -and -not $refused) { $read = $control.ReadAsync($answer, 0, $answer.Length) }
        }
        # After the worker's lines, so that a command that has just ended is not stamped again.
        if ($null -ne $nextStamp -and [DateTime]::UtcNow -ge $nextStamp) {
            Invoke-DesktopStamp
            $nextStamp = [DateTime]::UtcNow.AddSeconds($intervalSeconds)
        }
    }
    foreach ($copy in @($outCopy, $errCopy)) { if ($null -ne $copy) { try { [void]$copy.GetAwaiter().GetResult() } catch { } } }
} catch { }

if ($refused) {
    Write-DesktopError ($commandName + ': the command could not be started')
    [Environment]::Exit(127)
}
if ($null -eq $exitCode) {
    Write-DesktopError 'The desktop''s side ended before the command did, so its exit code is not known.'
    [Environment]::Exit(1)
}
# Exits at once: a read of the caller's input may still be waiting.
[Environment]::Exit($exitCode)
