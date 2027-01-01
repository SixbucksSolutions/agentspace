#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Tests box/windows/agentspace-desktop.ps1 (E1.15-T01-S05, #0548; D206 P3), written from docs/operator.md, "The
# signed-in desktop" and "The tests' seams". The program runs a command on a GPU host's desktop from a session that
# has none, and passes its input, output, errors and exit code through. Its `size` form (E1.19-T02-S02, #0653) runs
# the setup that sits in the parent of the program's own folder, for which a copy of it is laid out with a stand-in.
#
# Seams (operator.md, The tests' seams): AGENTSPACE_DESKTOP_WORKER=child starts the worker as a process of the
# client's, so the pipes, the bytes, the exit codes and the loss of a client are real; =none never starts one.
# AGENTSPACE_DESKTOP_SIGNED_IN gives the signed-in answer. AGENTSPACE_ALIVE_FILE and AGENTSPACE_TOUCH_SECONDS are
# agentspace-touch's. AGENTSPACE_DESKTOP_CONNECTION is the process that stands for sshd's. What no case here shows is the task itself, conhost.exe --headless around the worker, and that
# no window appears: a live check on a GPU host does.
#
# The commands run under it are pwsh (this test's own) with a probe script this file writes, and cmd.exe, both by
# full path. No process is ended but one that a case started: through the Process the case holds, or, for one that
# was noted or listed, by its number and its start time together, never by its number alone, which Windows gives
# again. A label in brackets names the plant that fails the case.
#
# No case MAY raise a Windows message box, whatever the program under test does: this process turns them off for
# itself before the first case (SetErrorMode), and every process it starts inherits that. The one case that starts a
# file that is no program first shows that the command under the worker has the mode this process set, and stops when
# it has not. So that case cannot show that the program holds the boxes back itself, and the two D-BOX cases do.
param([string]$ScriptDir = '', [string]$Only = '', [string]$Part = '*')

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only
$script:WtPart = $Part

$scriptPath = Join-Path (Resolve-WtScriptDir $ScriptDir) 'agentspace-desktop.ps1'
$testHome = New-WtHome
$cmdExe = Join-Path $env:SystemRoot 'System32\cmd.exe'
$probe = Join-Path $testHome.Root 'probe.ps1'

# 0x8001 holds the boxes back. 0x0002 (SEM_NOGPFAULTERRORBOX), which the program never sets, marks the mode as this
# process's own where a case reads it back.
Add-Type -Namespace WtBox -Name Mode -MemberDefinition @'
[DllImport("kernel32.dll")] public static extern uint SetErrorMode(uint mode);
[DllImport("kernel32.dll")] public static extern uint GetErrorMode();
[DllImport("kernel32.dll")] public static extern uint GetThreadErrorMode();
[DllImport("kernel32.dll")] public static extern bool SetThreadErrorMode(uint mode, System.IntPtr old);
[DllImport("ntdll.dll")] static extern int NtQueryInformationProcess(System.IntPtr process, int what, out uint value, int size, System.IntPtr length);
// Another process's error mode. Windows keeps SEM_FAILCRITICALERRORS the other way round there.
public static uint Of(System.IntPtr process) { uint kept; if (NtQueryInformationProcess(process, 12, out kept, 4, System.IntPtr.Zero) != 0) throw new System.Exception("The mode could not be read"); return kept ^ 1; }
'@
[void][WtBox.Mode]::SetErrorMode(0x8003)
if ([WtBox.Mode]::GetErrorMode() -ne 0x8003) { throw 'Windows'' message boxes could not be turned off for this run, so no case was run' }

# What the command does: its arguments are read raw, since PowerShell splits some in $args.
$probeText = @'
$raw = [Environment]::GetCommandLineArgs()
$at = [Array]::IndexOf($raw, '-File') + 2
$mode = $raw[$at]
$more = @($raw | Select-Object -Skip ($at + 1))
$out = [Console]::OpenStandardOutput()
$err = [Console]::OpenStandardError()
$pw = [Environment]::ProcessPath
function Send($Stream, [byte[]]$Bytes) { $Stream.Write($Bytes, 0, $Bytes.Length); $Stream.Flush() }
function Send-Text($Stream, [string]$Text) { Send $Stream ([Text.Encoding]::UTF8.GetBytes($Text)) }
function New-Child([int]$Seconds, [string]$Note) {
  $i = [Diagnostics.ProcessStartInfo]::new($pw); $i.UseShellExecute = $false
  foreach ($a in @('-NoProfile', '-NonInteractive', '-Command', "Start-Sleep -Seconds $Seconds")) { $i.ArgumentList.Add($a) }
  $c = [Diagnostics.Process]::Start($i)
  [IO.File]::WriteAllText($Note, "$PID $([Diagnostics.Process]::GetCurrentProcess().StartTime.ToFileTimeUtc()) $($c.Id) $($c.StartTime.ToFileTimeUtc())")
  return $c
}
switch ($mode) {
  'bytes' { Send $out ([byte[]](0x63, 0xC3, 0xA9, 0x00, 0xFF, 0x0D, 0x0A, 0x0A, 0x65)); Send $err ([byte[]](0xE2, 0x82, 0xAC, 0x0D, 0x78)) }
  'echo' { [Console]::OpenStandardInput().CopyTo($out); $out.Flush(); Send-Text $err 'End' }
  'show' {
    Send-Text $out ("folder=" + [Environment]::CurrentDirectory + "`n")
    foreach ($n in 'WT_PLAIN', 'WT_EQUALS', 'WT_DATE', 'MSYS2_ARG_CONV_EXCL', 'AGENTSPACE_DESKTOP_SHIM', 'AGENTSPACE_DESKTOP_SHELL', 'WT_WORKER') { $v = [Environment]::GetEnvironmentVariable($n); Send-Text $out ($n + '=' + $(if ($null -eq $v) { '<none>' } else { $v }) + "`n") }
    foreach ($a in $more) { Send-Text $out ("arg=[" + $a + "]`n") }
    if ($more -contains 'exit6') { exit 6 }
  }
  'hold' { [void](New-Child ([int]$more[1]) $more[0]); Send-Text $out 'Whole'; exit 3 }
  'wait' { [void](New-Child 60 $more[0]); Start-Sleep -Seconds 60 }

  # Writes until every pipe up to a caller that does not read is full, which a write that does not end within 2 seconds
  # shows, and ends there. The note holds the bytes whose writes had ended.
  'fill' {
    $total = 0
    while ($total -lt 4000000 -and $out.WriteAsync([byte[]]::new(512), 0, 512).Wait(2000)) { $total += 512 }
    [IO.File]::WriteAllText($more[0], "$PID $total")
    [Environment]::Exit(0)
  }
  # Writes until its reader has gone or the seconds have passed, by a stream that says when a write failed, and notes
  # which. The Console's own stream does not say it.
  'until' {
    Add-Type -Namespace P -Name H -MemberDefinition '[DllImport("kernel32.dll")] public static extern System.IntPtr GetStdHandle(int which);'
    $to = @($more[1].Split('/') | ForEach-Object { [IO.Pipes.AnonymousPipeClientStream]::new('Out', [Microsoft.Win32.SafeHandles.SafePipeHandle]::new([P.H]::GetStdHandle([int]$_), $false)) })
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $end = 'nobody left'
    try { while ($clock.Elapsed.TotalSeconds -lt [int]$more[2]) { foreach ($one in $to) { Send-Text $one 'line'; Start-Sleep -Milliseconds 5 }; Start-Sleep -Milliseconds 20 }; $end = 'still written' } catch { }
    [IO.File]::WriteAllText($more[0], $end)
    exit 6
  }
  'both' { 1..60 | ForEach-Object { Send-Text $out ("out $_ " + ('o' * 40) + "`n"); Send-Text $err ("err $_ " + ('e' * 25) + "`n") } }
  'stamps' { 1..8 | ForEach-Object { Start-Sleep -Milliseconds 500; Send-Text $out ([string][IO.File]::GetLastWriteTimeUtc($more[0]).Ticks + "`n") } }
  'lines' {
    $mark = $more[0]
    $rows = @(Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -and $_.CommandLine.Contains($mark) -and $_.CommandLine.Contains('--worker') })
    Send-Text $out ("worker lines with the mark=" + $rows.Count + "; workers seen=" + @(Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -and $_.CommandLine.Contains('--worker agentspace-desktop-') }).Count)
  }
  # Writes 60,000 numbered lines to output and to errors at once.
  'flood' {
    $all = @(foreach ($letter in 'o', 'e') { $b = [Text.StringBuilder]::new(); for ($i = 0; $i -lt 60000; $i++) { [void]$b.Append($letter + $i.ToString('D8') + ('.' * 54) + "`n") }; , [Text.Encoding]::ASCII.GetBytes($b.ToString()) })
    [Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]@($out.WriteAsync($all[0], 0, $all[0].Length), $err.WriteAsync($all[1], 0, $all[1].Length)))
    exit 6
  }
  'quick' { Send-Text $out 'Ran' }
}
exit 0
'@
Write-WtText -TestHome $testHome -Path $probe -Text $probeText

# A case's folder, its proof file an hour old, and a note a command writes its processes in.
function New-WtDesk {
  $dir = New-WtCase -TestHome $testHome
  $c = [pscustomobject]@{ Dir = $dir; Alive = (Join-Path $dir 'alive'); Note = (Join-Path $dir 'note.txt'); Old = (Get-WtUnixNow) - 3600 }
  Write-WtText -TestHome $testHome -Path $c.Alive -Text '' -WrittenUnix $c.Old
  return $c
}
function Get-WtDeskAlive($Case) { return [DateTimeOffset]::new([IO.File]::GetLastWriteTimeUtc($Case.Alive), [TimeSpan]::Zero).ToUnixTimeMilliseconds() }

# A pwsh process of a case's, in its folder, its three streams open here. $Seam is laid over the home's environment.
# $Program is started in pwsh's place, with $List alone as its arguments.
function Start-WtDeskProcess([Parameter(Mandatory)]$Case, [string[]]$List, [hashtable]$Seam, [string]$Program = '') {
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override $Seam
  $info = [Diagnostics.ProcessStartInfo]::new($(if ($Program -ne '') { $Program } else { $script:WtPwsh }))
  foreach ($a in $(if ($Program -ne '') { $List } else { @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass') + $List })) { $info.ArgumentList.Add($a) }
  $info.UseShellExecute = $false
  $info.CreateNoWindow = $true
  $info.RedirectStandardInput = $true
  $info.RedirectStandardOutput = $true
  $info.RedirectStandardError = $true
  $info.WorkingDirectory = $Case.Dir
  foreach ($name in $childEnv.Keys) { if ($null -eq $childEnv[$name]) { [void]$info.Environment.Remove($name) } else { $info.Environment[$name] = [string]$childEnv[$name] } }
  return [Diagnostics.Process]::Start($info)
}

# Starts the program. -Command runs it by name from inside PowerShell.
function Start-WtDesk {
  param([Parameter(Mandatory)]$Case, [string[]]$Arguments = @(), [hashtable]$Extra = @{}, [string]$InPowerShell = '', [string]$Script = '')
  # PowerShell's own telemetry can hold its start for a minute when the home is moved, so it is off for what runs here.
  $seam = @{ POWERSHELL_TELEMETRY_OPTOUT = '1'; AGENTSPACE_ALIVE_FILE = $Case.Alive; AGENTSPACE_TOUCH_SECONDS = $null; AGENTSPACE_DESKTOP_SIGNED_IN = 'yes'; AGENTSPACE_DESKTOP_WORKER = 'child'; PATH = ($testHome.GuardBin + ';' + $env:PATH) }
  foreach ($k in $Extra.Keys) { $seam[$k] = $Extra[$k] }
  $list = if ($InPowerShell -ne '') { @('-Command', $InPowerShell) } else { @('-File', $(if ($Script -ne '') { $Script } else { $scriptPath })) + $Arguments }
  return Start-WtDeskProcess $Case $list $seam
}

# Runs it to its end. The clock is the program's own, from its start to its exit.
function Invoke-WtDesk {
  param([Parameter(Mandatory)]$Case, [string[]]$Arguments = @(), [hashtable]$Extra = @{}, [string]$InPowerShell = '', [byte[]]$InputBytes = $null, [int]$TimeoutSeconds = 60, [switch]$ReadLate, [string]$Script = '')
  $p = Start-WtDesk -Case $Case -Arguments $Arguments -Extra $Extra -InPowerShell $InPowerShell -Script $Script
  $out = [IO.MemoryStream]::new()
  $err = [IO.MemoryStream]::new()
  $t2 = $p.StandardError.BaseStream.CopyToAsync($err)
  # Late is 5 seconds after the command wrote its note, its last act, so past the 2 seconds the output is waited for.
  if ($ReadLate) {
    try { [void](Read-WtDeskNote $Case) } catch { try { $p.Kill($true) } catch { }; [void]$p.WaitForExit(10000); [void]$t2.Wait(5000); throw ('The command never started: ' + $script:WtUtf8.GetString($err.ToArray())) }
    Start-Sleep -Seconds 5
  }
  $t1 = $p.StandardOutput.BaseStream.CopyToAsync($out)
  try { if ($null -ne $InputBytes) { $p.StandardInput.BaseStream.Write($InputBytes, 0, $InputBytes.Length) }; $p.StandardInput.Close() } catch { }
  $timedOut = -not $p.WaitForExit($TimeoutSeconds * 1000)
  if ($timedOut) { try { $p.Kill($true) } catch { }; [void]$p.WaitForExit(10000) }
  try { [void]$t1.Wait(5000); [void]$t2.Wait(5000) } catch { }
  return [pscustomobject]@{
    ExitCode = $(if ($timedOut) { 'timeout' } else { $p.ExitCode })
    Out = $out.ToArray(); Err = $err.ToArray()
    Stdout = $script:WtUtf8.GetString($out.ToArray()); Stderr = $script:WtUtf8.GetString($err.ToArray())
    Seconds = ($p.ExitTime - $p.StartTime).TotalSeconds
  }
}
# The error mode of a command that the program starts, read from outside while the command waits for its input. The
# command is findstr.exe, since a PowerShell now and then sets its own mode anew as it starts.
function Get-WtCommandMode([string]$Place) {
  $mark = 'mark' + [guid]::NewGuid().ToString('N')
  $p = Start-WtDesk -Case (New-WtDesk) -Arguments @('--', (Join-Path $env:SystemRoot 'System32\findstr.exe'), $mark) -Extra @{ AGENTSPACE_DESKTOP_SIGNED_IN = $Place }
  try {
    for ($i = 0; $i -lt 100; $i++) {
      $it = @(Get-CimInstance Win32_Process -Filter "Name='findstr.exe'" | Where-Object { $_.CommandLine -and $_.CommandLine.Contains($mark) })
      if ($it.Count -eq 1) { return [WtBox.Mode]::Of([Diagnostics.Process]::GetProcessById([int]$it[0].ProcessId).Handle) }
      Start-Sleep -Milliseconds 200
    }
    throw 'The command never started'
  } finally { $p.StandardInput.Close(); if (-not $p.WaitForExit(20000)) { Stop-WtOwn @($p) } }
}
function Get-WtProbe([string[]]$Rest) { return @('--', $script:WtPwsh, '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $probe) + $Rest }

# The program laid out as an install has it: a copy of it in bin, and in bin's parent a stand-in for the setup, which
# prints what it was given and exits with WT_SIZE_EXIT. A wrong one beside the copy shows a look in the wrong folder.
# size.cmd is a program of that name, for `-- size`.
function New-WtLay {
  $dir = New-WtCase -TestHome $testHome
  $bin = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'bin')
  $copy = Join-Path $bin 'agentspace-desktop.ps1'
  Write-WtBytes -TestHome $testHome -Path $copy -Bytes (Read-WtBytes -Path $scriptPath)
  $setup = @'
$raw = [Environment]::GetCommandLineArgs()
$at = [Array]::IndexOf($raw, '-File') + 2
foreach ($a in @($raw | Select-Object -Skip $at)) { [Console]::Out.WriteLine("arg=[$a]") }
[Console]::Error.WriteLine('From the setup')
exit [int]$env:WT_SIZE_EXIT
'@
  Write-WtText -TestHome $testHome -Path (Join-Path $dir 'agentspace-desktop-setup.ps1') -Text $setup
  Write-WtText -TestHome $testHome -Path (Join-Path $bin 'agentspace-desktop-setup.ps1') -Text "'The wrong folder'`nexit 9`n"
  Write-WtText -TestHome $testHome -Path (Join-Path $bin 'size.cmd') -Text "@echo off`r`necho program [%*]`r`nexit /b 7`r`n"
  return [pscustomobject]@{ Dir = $dir; Bin = $bin; Script = $copy; Path = ($bin + ';' + $testHome.GuardBin + ';' + $env:PATH) }
}
# What a run of the laid out program printed, as lines joined by |.
function Get-WtSaid($Result) { return (@(Get-WtLines -Text $Result.Stdout) -join '|') }

# The program's pipes on this machine, and those that came since a look. Nothing tells one run's from another's, so a
# run of this file waits until no other one is on (below).
function Get-WtDeskPipes { return @([IO.Directory]::GetFiles('\\.\pipe\') | Where-Object { $_ -like '*agentspace-desktop-*' }) }
function Wait-WtDeskPipes([string[]]$Before) {
  $made = @()
  for ($i = 0; $i -lt 100 -and $made.Count -lt 4; $i++) { Start-Sleep -Milliseconds 100; $made = @(Get-WtDeskPipes | Where-Object { $Before -notcontains $_ }) }
  return $made
}

# The numbers a command noted: for one with a child, its own number and start time (UTC file time) and then the
# child's; for 'fill', its number and a count of bytes.
function Read-WtDeskNote($Case) {
  # Longer than the 30 seconds the program itself waits for its worker.
  for ($i = 0; $i -lt 450; $i++) {
    # The command MAY be writing it, which refuses the read.
    if (Test-Path -LiteralPath $Case.Note) { $t = try { Read-WtText -Path $Case.Note } catch { '' }; if ($t -match '^\d+ \d+( \d+ \d+)?$') { return [long[]]($t -split ' ') } }
    Start-Sleep -Milliseconds 100
  }
  throw 'The command never started'
}
# The two processes a command with a child noted, its own first and the child second.
function Read-WtDeskProcesses($Case) {
  $n = @(Read-WtDeskNote $Case)
  if ($n.Count -ne 4) { throw 'The note does not hold two processes' }
  return @([pscustomobject]@{ Id = [int]$n[0]; Started = $n[1] }, [pscustomobject]@{ Id = [int]$n[2]; Started = $n[3] })
}
# Whether a noted process still runs: a process with its number that started at another time is not it. One whose
# start cannot be read is not the test's user's, so it is not it either.
function Test-WtRuns($Noted) {
  $p = Get-Process -Id $Noted.Id -ErrorAction SilentlyContinue
  if ($null -eq $p) { return $false }
  try { return [math]::Abs($p.StartTime.ToFileTimeUtc() - $Noted.Started) -le [TimeSpan]::TicksPerMillisecond } catch { return $false }
}
function Wait-WtGone([object[]]$Noted, [int]$Seconds) {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while ($clock.Elapsed.TotalSeconds -lt $Seconds) { if (@($Noted | Where-Object { Test-WtRuns $_ }).Count -eq 0) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
# Ends what a case started and left: a Process the case holds through that object, and any other, with an Id and a
# Started, only while the number is still that process's (Stop-WtProcess). It MUST NOT end one by its number alone.
function Stop-WtOwn([object[]]$Own) {
  foreach ($one in $Own) {
    if ($one -is [Diagnostics.Process]) { try { $one.Kill() } catch { } } else { [void](Stop-WtProcess -Id $one.Id -Started $one.Started) }
  }
}

# One run of this file at a time on a machine, since it looks at the machine's list of pipes. A run that was ended
# while it held this leaves it to the next one.
$turn = $null
$myTurn = $false
try {
  Assert-WtScriptExists -Path $scriptPath
  $realBefore = Get-WtRealMark
  $turn = [Threading.Mutex]::new($false, 'Global\agentspace-test-desktop')
  try {
    $myTurn = $turn.WaitOne(0)
    if (-not $myTurn) { Write-Host 'Another run of this file is on, so this one waits for its turn.'; $myTurn = $turn.WaitOne([TimeSpan]::FromMinutes(90)) }
  } catch [Threading.AbandonedMutexException] { $myTurn = $true }
  if (-not $myTurn) { throw 'This run did not get its turn in 90 minutes: other runs of this file were on' }

  # --- The exit code ----------------------------------------------------------------------------------------------
  Test-WtCase 'Exit [D-EXIT]: The command''s exit code is the program''s' {
    foreach ($code in @(0, 7, 127, 255, 3010, -1)) {
      $r = Invoke-WtDesk -Case (New-WtDesk) -Arguments @('--', $cmdExe, '/c', "exit $code")
      Assert-WtEqual $r.ExitCode $code 'Exit code'
      Assert-WtEqual ($r.Stdout + $r.Stderr) '' 'Output'
    }
  }
  Test-WtCase 'Exit [D-MISSING] [D-EMPTY]: A command that cannot be found, or has no name, is 127, with one line, and no stamp' {
    foreach ($name in 'agentspace-no-such-command-1', '') {
      $c = New-WtDesk
      $r = Invoke-WtDesk -Case $c -Arguments @('--', $name)
      Assert-WtEqual $r.ExitCode 127 ("Exit code of '{0}'" -f $name)
      Assert-WtEqual $r.Stdout '' 'stdout'
      Assert-WtEqual @(Get-WtLines -Text $r.Stderr).Count 1 'stderr lines'
      Assert-WtEqual (Get-WtDeskAlive $c) ($c.Old * 1000) 'The proof file''s time'
    }
  }
  Test-WtCase 'Exit [D-REFUSED]: A file that Windows cannot start is 127, with one line that says so' {
    foreach ($place in 'yes', 'here') {
      $c = New-WtDesk
      Assert-WtEqual (Get-WtCommandMode $place) 0x8003 'The error mode that reached the command, without which this case starts nothing'
      $bad = Join-Path $c.Dir 'not-a-program.exe'
      Write-WtText -TestHome $testHome -Path $bad -Text 'No program'
      $r = Invoke-WtDesk -Case $c -Arguments @('--', $bad) -Extra @{ AGENTSPACE_DESKTOP_SIGNED_IN = $place }
      Assert-WtEqual $r.ExitCode 127 'Exit code'
      Assert-WtEqual $r.Stdout '' 'stdout'
      Assert-WtEqual @(Get-WtLines -Text $r.Stderr).Count 1 'stderr lines'
      Assert-Wt ($r.Stderr.TrimEnd().EndsWith(': the command could not be started')) ("stderr: {0}" -f $r.Stderr)
    }
  }
  # The program's own two functions, taken from its parse tree and run in this process: nothing is started.
  Test-WtCase 'Boxes [D-BOX-MODE] [D-BOX-BACK]: The start runs with 0x8001 beside the thread''s own bits, and the mode is put back, after a failure too' {
    $tree = [Management.Automation.Language.Parser]::ParseFile($scriptPath, [ref]$null, [ref]$null)
    foreach ($name in 'Get-DesktopCalls', 'Invoke-DesktopQuietly') {
      $found = @($tree.FindAll({ param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq $name }, $true))
      Assert-WtEqual $found.Count 1 ("Definitions of {0}" -f $name)
      . ([scriptblock]::Create($found[0].Extent.Text))
    }
    $own = [WtBox.Mode]::GetThreadErrorMode()
    try {
      foreach ($before in 0, 1, 2) {
        [void][WtBox.Mode]::SetThreadErrorMode($before, [IntPtr]::Zero)
        Assert-WtEqual (Invoke-DesktopQuietly { [WtBox.Mode]::GetThreadErrorMode() }) ($before -bor 0x8001) 'The mode at the start'
        Assert-WtEqual ([WtBox.Mode]::GetThreadErrorMode()) $before 'The mode after it'
        try { [void](Invoke-DesktopQuietly { throw 'Refused' }) } catch { }
        Assert-WtEqual ([WtBox.Mode]::GetThreadErrorMode()) $before 'The mode after a start that failed'
      }
    } finally { [void][WtBox.Mode]::SetThreadErrorMode($own, [IntPtr]::Zero) }
  }
  Test-WtCase 'Boxes [D-BOX-WORKER] [D-BOX-HERE]: Both places that start the command do it so' {
    $tree = [Management.Automation.Language.Parser]::ParseFile($scriptPath, [ref]$null, [ref]$null)
    $starts = @($tree.FindAll({ param($n) $n -is [Management.Automation.Language.InvokeMemberExpressionAst] -and [string]$n.Member -ceq 'Start' -and $n.Extent.Text -match '\(\$startInfo\)' }, $true))
    Assert-WtEqual $starts.Count 2 'Places that start the command'
    foreach ($s in $starts) {
      $up = $s.Parent
      while ($null -ne $up -and -not ($up -is [Management.Automation.Language.CommandAst])) { $up = $up.Parent }
      Assert-Wt ($null -ne $up -and $up.GetCommandName() -ceq 'Invoke-DesktopQuietly') ("The start on line {0} is not run by Invoke-DesktopQuietly" -f $s.Extent.StartLineNumber)
    }
  }
  # The mode is taken away from this process while the client starts, and every process here is one that Windows can
  # start with every DLL it needs. 0x0002 stays, so the worker is seen to keep the bits it had.
  Test-WtCase 'Boxes [D-BOX-COMMAND]: The command of the worker itself runs with 0x8001, so a missing DLL raises no box; a direct one keeps the caller''s mode' {
    foreach ($place in @{ Seam = 'yes'; Mode = 0x8003 }, @{ Seam = 'here'; Mode = 0x0002 }) {
      [void][WtBox.Mode]::SetErrorMode(0x0002)
      try { $mode = Get-WtCommandMode $place.Seam } finally { [void][WtBox.Mode]::SetErrorMode(0x8003) }
      Assert-WtEqual $mode $place.Mode ("The command's own mode with '{0}'" -f $place.Seam)
    }
  }
  Test-WtCase 'Help: Works by file and from PowerShell with no desktop or stamp' {
    foreach ($flag in '-h', '--help') {
      $c = New-WtDesk
      $seam = @{ AGENTSPACE_DESKTOP_SIGNED_IN = 'no' }
      $r = if ($flag -eq '-h') {
        Invoke-WtDesk -Case $c -Arguments @($flag) -Extra $seam
      } else {
        Invoke-WtDesk -Case $c -InPowerShell "& '$scriptPath' --help; exit `$LASTEXITCODE" -Extra $seam
      }
      Assert-WtEqual $r.ExitCode 0 'Help exit'
      Assert-WtEqual $r.Stderr '' 'Help stderr'
      Assert-WtEqual (Get-WtDeskAlive $c) ($c.Old * 1000) 'Proof time after help'
      foreach ($phrase in 'agentspace-desktop -- pwsh', 'agentspace-desktop size', '640 to 4096', '127') {
        Assert-Wt ($r.Stdout.Contains($phrase)) ("Missing help text for {0}" -f $phrase)
      }
      foreach ($line in Get-WtLines -Text $r.Stdout) { Assert-Wt ($line.Length -le 80) 'Help line too long' }
    }
  }
  Test-WtCase 'Usage [D-USAGE]: Every other shape is exit 2 with a usage line, nothing on stdout and no stamp' {
    foreach ($shape in @(@(), @('--'), @('x'), @('--help', 'x'), @('a', '--', 'b'))) {
      $c = New-WtDesk
      $r = Invoke-WtDesk -Case $c -Arguments $shape
      Assert-WtEqual $r.ExitCode 2 ("Exit code for '{0}'" -f ($shape -join ' '))
      Assert-WtEqual $r.Stdout '' 'stdout'
      Assert-Wt ($r.Stderr.StartsWith('Usage: agentspace-desktop -- ')) ("stderr: {0}" -f $r.Stderr)
      Assert-WtEqual (Get-WtDeskAlive $c) ($c.Old * 1000) 'The proof file''s time'
    }
  }

  # The shim names its script in the install's folder, so a copy that names the script under test is what runs here.
  $gitBash = 'C:\Program Files\Git\bin\bash.exe'
  $installed = 'C:/ProgramData/agentspace/bin/agentspace-desktop.ps1'
  $shimCopy = Join-Path $testHome.Root 'agentspace-desktop'
  if (Test-Path -LiteralPath $gitBash -PathType Leaf) {
    $shimText = Read-WtText -Path (Join-Path (Split-Path -Parent $scriptPath) 'agentspace-desktop')
    if ([regex]::Matches($shimText, [regex]::Escape($installed)).Count -ne 1) { throw 'The shim MUST name its script once' }
    Write-WtText -TestHome $testHome -Path $shimCopy -Text $shimText.Replace($installed, "'" + $scriptPath.Replace('\', '/') + "'")
  }

  # --- Bytes --------------------------------------------------------------------------------------------------------
  Test-WtCase 'Bytes [D-APART] [D-TEXT]: Stdout and stderr come back apart and byte for byte, with no newline added' {
    $r = Invoke-WtDesk -Case (New-WtDesk) -Arguments (Get-WtProbe @('bytes'))
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    Assert-WtBytes $r.Out ([byte[]](0x63, 0xC3, 0xA9, 0x00, 0xFF, 0x0D, 0x0A, 0x0A, 0x65)) 'stdout'
    Assert-WtBytes $r.Err ([byte[]](0xE2, 0x82, 0xAC, 0x0D, 0x78)) 'stderr'
  }
  Test-WtCase 'Input [D-STDIN]: The caller''s input reaches the command whole, and so does its end' {
    $given = [byte[]]::new(300001)
    [Random]::new(7).NextBytes($given)
    $r = Invoke-WtDesk -Case (New-WtDesk) -Arguments (Get-WtProbe @('echo')) -InputBytes $given -TimeoutSeconds 30
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    Assert-Wt (Test-WtBytesEqual -Left $r.Out -Right $given) ("{0} bytes came back of {1}, or they differ" -f $r.Out.Length, $given.Length)
    Assert-WtEqual $r.Stderr 'End' 'stderr'
  }
  Test-WtCase 'Output [D-SLOW] [D-ENDED]: A caller that reads late loses nothing of what the command wrote, and nothing stamps after the command''s end' {
    $c = New-WtDesk
    $r = Invoke-WtDesk -Case $c -Arguments (Get-WtProbe @('fill', $c.Note)) -Extra @{ AGENTSPACE_TOUCH_SECONDS = '1' } -ReadLate
    # The note is the command's last act, and the caller begins to read 5 seconds after it.
    $after = (Get-WtDeskAlive $c) - [DateTimeOffset]::new([IO.File]::GetLastWriteTimeUtc($c.Note), [TimeSpan]::Zero).ToUnixTimeMilliseconds()
    Assert-Wt ($after -gt -60000) 'The proof file MUST have been stamped while the command ran'
    Assert-Wt ($after -lt 2000) ("The last stamp came {0} ms after the command's end" -f $after)
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    # The write that did not end was given up by the command, so it is no loss.
    $wrote = (Read-WtDeskNote $c)[1]
    Assert-Wt ($wrote -gt 65536 -and $wrote -lt 4000000) ("The pipes were never full: {0} bytes" -f $wrote)
    Assert-Wt ($r.Out.Length -ge $wrote) ("{0} bytes of {1} arrived" -f $r.Out.Length, $wrote)
  }

  Test-WtCase 'Output [D-READER]: A caller that stops reading its output or its errors is noticed: the command''s writes fail' {
    foreach ($which in '-11', '-12') {
      $c = New-WtDesk
      $p = Start-WtDesk -Case $c -Arguments (Get-WtProbe @('until', $c.Note, $which, '25'))
      try {
        $stream = $(if ($which -eq '-11') { $p.StandardOutput } else { $p.StandardError }).BaseStream
        Assert-Wt ($stream.Read([byte[]]::new(4), 0, 4) -gt 0) 'The command MUST have written'
        $stream.Dispose()
        $clock = [Diagnostics.Stopwatch]::StartNew()
        Assert-Wt ($p.WaitForExit(60000)) 'The client MUST end'
        Assert-WtEqual (Read-WtText -Path $c.Note) 'nobody left' ("How the writes to {0} ended" -f $which)
        Assert-Wt ($clock.Elapsed.TotalSeconds -lt 15) ("It took {0:N0} seconds" -f $clock.Elapsed.TotalSeconds)
        Assert-WtEqual $p.ExitCode 6 'Exit code'
      } finally { Stop-WtOwn @($p) }
    }
  }
  # The process that stands for sshd's is one this case starts, and it is ended through its own Process or left running.
  Test-WtCase 'Connection [D-CLOSED] [D-DROPPED] [D-DROPPED-LATE] [D-CONN-STAMP] [D-CONN-GONE]: A closed pipe is told to the command, a lost connection leaves it running to its own end, and neither is stamped after that (plant dt1-two-looks)' {
    foreach ($way in 'closed', 'lost', 'lost late', 'lost before the client looked') {
      $c = New-WtDesk
      # One that is gone is a number no process has, which Windows refuses as it does an ended one's. An ended one's own
      # number can be another process's before the client looks, and the connection is then there.
      $sshdId = 2147483644
      if ($way -cnotlike '*looked') { $sshd = Start-WtDeskProcess $c @('-Command', 'Start-Sleep -Seconds 120') @{ POWERSHELL_TELEMETRY_OPTOUT = '1' }; $sshdId = $sshd.Id }
      $p = Start-WtDesk -Case $c -Arguments (Get-WtProbe @('until', $c.Note, '-11/-12', '9')) -Extra @{ AGENTSPACE_DESKTOP_CONNECTION = [string]$sshdId; AGENTSPACE_TOUCH_SECONDS = '1' }
      try {
        foreach ($stream in $p.StandardOutput.BaseStream, $p.StandardError.BaseStream) { Assert-Wt ($stream.Read([byte[]]::new(4), 0, 4) -gt 0) 'The command MUST have written' }
        if ($way -ceq 'lost') { $sshd.Kill(); [void]$sshd.WaitForExit(5000) }
        $p.StandardOutput.BaseStream.Dispose(); $p.StandardError.BaseStream.Dispose()
        if ($way -ceq 'lost late') { Start-Sleep -Milliseconds 700; $sshd.Kill() }
        Assert-Wt ($p.WaitForExit(60000)) 'The client MUST end'
        Assert-WtEqual (Read-WtText -Path $c.Note) $(if ($way -ceq 'closed') { 'nobody left' } else { 'still written' }) ("How the writes ended when it was {0}" -f $way)
        Assert-WtEqual $p.ExitCode 6 'Exit code'
        $end = [DateTimeOffset]::new([IO.File]::GetLastWriteTimeUtc($c.Note), [TimeSpan]::Zero).ToUnixTimeMilliseconds()
        $at = Get-WtDeskAlive $c
        Assert-Wt ([math]::Abs($at - $end) -lt 3500) ("It MUST have been stamped until its end when it was {0}: the last stamp is {1} ms after it" -f $way, ($at - $end))
        Start-Sleep -Seconds 3
        Assert-WtEqual (Get-WtDeskAlive $c) $at ("The proof file's time after the end when it was {0}" -f $way)
      } finally { Stop-WtOwn @($p); if ($way -cnotlike '*looked') { Stop-WtOwn @($sshd) } }
    }
  }
  # The desktop answers only after the connection has gone: its worker is started here, by hand, once sshd's stand-in, the
  # client's own parent, has ended.
  Test-WtCase 'Connection [D-CONN-EARLY]: A connection that is lost while the desktop is still asked is lost, and no closed pipe' {
    $c = New-WtDesk
    $sshdExe = Join-Path $testHome.Root 'sshd-wt-early.exe'
    Copy-Item -LiteralPath $cmdExe -Destination (Assert-ConformancePath -ConformanceHome $testHome -Path $sshdExe)
    $start = Join-Path $c.Dir 'start.cmd'
    Write-WtText -TestHome $testHome -Path $start -Text ('@' + ((@($script:WtPwsh, '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $scriptPath) + (Get-WtProbe @('until', $c.Note, '-11', '6')) | ForEach-Object { '"' + $_ + '"' }) -join ' ') + "`r`n")
    $before = @(Get-WtDeskPipes)
    $sshd = Start-WtDeskProcess $c @('/d', '/c', $start) @{ POWERSHELL_TELEMETRY_OPTOUT = '1'; AGENTSPACE_ALIVE_FILE = $c.Alive; AGENTSPACE_DESKTOP_SIGNED_IN = 'yes'; AGENTSPACE_DESKTOP_WORKER = 'none' } $sshdExe
    $worker = $null
    try {
      $made = @(Wait-WtDeskPipes $before)
      Assert-WtEqual $made.Count 4 'Pipes'
      $sshd.Kill(); [void]$sshd.WaitForExit(5000)
      $name = [IO.Path]::GetFileName(@($made | Where-Object { $_.EndsWith('-control') })[0]) -replace '-control$', ''
      $worker = Start-WtDeskProcess $c @('-File', $scriptPath, '--worker', $name) @{ POWERSHELL_TELEMETRY_OPTOUT = '1' }
      Assert-Wt ($sshd.StandardOutput.BaseStream.Read([byte[]]::new(4), 0, 4) -gt 0) 'The command MUST have written'
      $sshd.StandardOutput.BaseStream.Dispose()
      for ($i = 0; $i -lt 300 -and -not (Test-Path -LiteralPath $c.Note); $i++) { Start-Sleep -Milliseconds 100 }
      Start-Sleep -Milliseconds 300
      Assert-WtEqual (Read-WtText -Path $c.Note) 'still written' 'How the writes ended'
    } finally { Stop-WtOwn @($sshd); if ($null -ne $worker) { [void]$worker.WaitForExit(10000); Stop-WtOwn @($worker) } }
  }
  # A copy of cmd.exe under a name that begins with sshd starts the caller, and is ended through its own Process. Git
  # Bash runs a command that is not its last one in a process whose parent has gone, so there the shim's part shows.
  Test-WtCase 'Connection [D-WALK] [D-WALK-BASH]: The connection is the nearest ancestor whose name begins with sshd, from PowerShell and from Git Bash' {
    $sshdExe = Join-Path $testHome.Root 'sshd-wt.exe'
    Copy-Item -LiteralPath $cmdExe -Destination (Assert-ConformancePath -ConformanceHome $testHome -Path $sshdExe)
    $ways = @('PowerShell') + $(if (Test-Path -LiteralPath $shimCopy) { 'Git Bash' })
    foreach ($way in $ways) {
      $c = New-WtDesk
      $words = @(Get-WtProbe @('until', $c.Note, '-11', '9'))
      if ($way -ceq 'PowerShell') {
        $line = (@($script:WtPwsh, '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $scriptPath) + $words | ForEach-Object { '"' + $_ + '"' }) -join ' '
      } else {
        $run = Join-Path $c.Dir 'run.sh'
        Write-WtText -TestHome $testHome -Path $run -Text ("'" + $shimCopy.Replace('\', '/') + "' " + (($words | ForEach-Object { "'$_'" }) -join ' ') + "`ntrue`n")
        $line = '"' + $gitBash + '" "' + $run + '"'
      }
      $start = Join-Path $c.Dir 'start.cmd'
      Write-WtText -TestHome $testHome -Path $start -Text ("@" + $line + "`r`n")
      $sshd = Start-WtDeskProcess $c @('/d', '/c', $start) @{ POWERSHELL_TELEMETRY_OPTOUT = '1'; AGENTSPACE_ALIVE_FILE = $c.Alive; AGENTSPACE_DESKTOP_SIGNED_IN = 'yes'; AGENTSPACE_DESKTOP_WORKER = 'child' } $sshdExe
      try {
        Assert-Wt ($sshd.StandardOutput.BaseStream.Read([byte[]]::new(4), 0, 4) -gt 0) 'The command MUST have written'
        $sshd.Kill()
        [void]$sshd.WaitForExit(5000)
        $sshd.StandardOutput.BaseStream.Dispose()
        for ($i = 0; $i -lt 300 -and -not (Test-Path -LiteralPath $c.Note); $i++) { Start-Sleep -Milliseconds 100 }
        Start-Sleep -Milliseconds 300
        Assert-WtEqual (Read-WtText -Path $c.Note) 'still written' ("How the writes ended from {0}" -f $way)
      } finally { Stop-WtOwn @($sshd) }
    }
  }
  Test-WtCase 'Output [D-ONEFILE]: Output and errors sent to one file are both there whole' {
    $c = New-WtDesk
    $words = @(@($script:WtPwsh, '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $scriptPath) + (Get-WtProbe @('both')) | ForEach-Object { '"' + $_ + '"' }) -join ' '
    $line = Join-Path $c.Dir 'one.cmd'
    $file = Join-Path $c.Dir 'one.txt'
    Write-WtText -TestHome $testHome -Path $line -Text ("@" + $words + ' > "' + $file + '" 2>&1' + "`r`n")
    $r = Invoke-WtDesk -Case $c -InPowerShell "& '$line'; exit `$LASTEXITCODE"
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    # The worker of the "child" seam has the file open too, and ends just after its client.
    $got = $null
    for ($i = 0; $i -lt 100 -and $null -eq $got; $i++) { try { $got = Read-WtText -Path $file } catch { Start-Sleep -Milliseconds 100 } }
    Assert-Wt ($null -ne $got) 'The file MUST be readable once the run has ended'
    $missing = @(1..60 | ForEach-Object { "out $_ " + ('o' * 40) + "`n"; "err $_ " + ('e' * 25) + "`n" } | Where-Object { -not $got.Contains($_) })
    Assert-WtEqual $missing.Count 0 'Writes missing from the file'
    Assert-WtEqual $got.Length (@(1..60 | ForEach-Object { 77 + 2 * ([string]$_).Length }) | Measure-Object -Sum).Sum 'Characters in the file'
  }

  Test-WtCase 'Input [D-PIPED]: What is piped to it from inside PowerShell reaches the command' {
    $words = (Get-WtProbe @('echo') | Select-Object -Skip 1 | ForEach-Object { "'$_'" }) -join ' '
    $r = Invoke-WtDesk -Case (New-WtDesk) -InPowerShell "'one', 'two' | & '$scriptPath' -- $words"
    Assert-WtEqual (@(Get-WtLines -Text $r.Stdout) -join '|') 'one|two' 'What the command read'
  }

  # --- The folder, the environment and the arguments --------------------------------------------------------------------
  Test-WtCase 'Caller [D-FOLDER] [D-ENV]: The command has the caller''s folder and environment, and not the shim''s own settings' {
    $c = New-WtDesk
    $extra = @{ WT_PLAIN = "caf$([char]0xE9)"; WT_EQUALS = 'a=b=c'; WT_DATE = '2026-12-25T01:02:03Z'; MSYS2_ARG_CONV_EXCL = '*'; AGENTSPACE_DESKTOP_SHIM = 'set:/keep'; AGENTSPACE_DESKTOP_SHELL = '1' }
    $r = Invoke-WtDesk -Case $c -Arguments (Get-WtProbe @('show')) -Extra $extra
    $want = @("folder=$($c.Dir)", "WT_PLAIN=caf$([char]0xE9)", 'WT_EQUALS=a=b=c', 'WT_DATE=2026-12-25T01:02:03Z', 'MSYS2_ARG_CONV_EXCL=/keep', 'AGENTSPACE_DESKTOP_SHIM=<none>', 'AGENTSPACE_DESKTOP_SHELL=<none>', 'WT_WORKER=<none>')
    Assert-WtEqual (@(Get-WtLines -Text $r.Stdout) -join '|') ($want -join '|') 'What the command saw'
  }
  # The test's own process is a PowerShell 7 too, so the caller here has its module folders, as a session's shell can.
  Test-WtCase 'Caller [D-PS51] [D-PS51-HERE]: Windows PowerShell 5.1 runs as it does without this program: it has its own Get-FileHash' {
    $c = New-WtDesk
    $powershell = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
    foreach ($place in 'yes', 'here') {
      $r = Invoke-WtDesk -Case $c -Arguments @('--', $powershell, '-NoProfile', '-NonInteractive', '-Command', "(Get-FileHash -LiteralPath '$($c.Alive)').Algorithm") -Extra @{ AGENTSPACE_DESKTOP_SIGNED_IN = $place }
      Assert-WtEqual $r.Stdout.Trim() 'SHA256' ("What it said with '{0}'" -f $place)
    }
  }
  # cmd.exe says what it was given: a PowerShell command would change these variables for itself again.
  Test-WtCase 'Caller [D-OWN] [D-OWN-PATH] [D-OWN-EXT]: PATH, PSModulePath and PATHEXT are the caller''s to the letter, with nothing of PowerShell 7''s' {
    $theirs = @{ PATH = ($testHome.GuardBin + ';C:\Windows\System32;' + $PSHOME + '\'); PSModulePath = 'C:\wt mine;C:\wt more'; PATHEXT = '.COM;.EXE;.WTX' }
    foreach ($place in 'yes', 'here') {
      $extra = @{ AGENTSPACE_DESKTOP_SIGNED_IN = $place }
      foreach ($name in $theirs.Keys) { $extra[$name] = $theirs[$name] }
      foreach ($name in $theirs.Keys) {
        $r = Invoke-WtDesk -Case (New-WtDesk) -Arguments @('--', $cmdExe, '/c', "echo %$name%") -Extra $extra
        Assert-Wt ($r.Stdout.TrimEnd("`r", "`n") -ceq $theirs[$name]) ("{0} is not the caller's with '{1}'" -f $name, $place)
      }
    }
  }
  # Every worker of the "child" seam inherits the caller's environment, so what is sent shows only in a worker that has
  # another one, as the task's has. The client is told to start none, and this file starts one, as the task would.
  Test-WtCase 'Caller [D-ENV-2]: The environment is sent: the command has the caller''s and nothing of the worker''s own' {
    $c = New-WtDesk
    $before = Get-WtDeskPipes
    $p = Start-WtDesk -Case $c -Arguments (Get-WtProbe @('show')) -Extra @{ AGENTSPACE_DESKTOP_WORKER = 'none'; WT_PLAIN = 'From the caller' }
    $own = @($p)
    try {
      $made = Wait-WtDeskPipes $before
      Assert-WtEqual $made.Count 4 'Pipes, of this case''s client alone'
      $name = ($made | Where-Object { $_ -like '*-control' }) -replace '^.*pipe\\', '' -replace '-control$', ''
      $worker = Start-WtDeskProcess $c @('-File', $scriptPath, '--worker', $name) @{ POWERSHELL_TELEMETRY_OPTOUT = '1'; WT_PLAIN = $null; WT_WORKER = 'From the worker' }
      $own += $worker
      $out = $p.StandardOutput.ReadToEndAsync()
      $p.StandardInput.Close()
      Assert-Wt ($p.WaitForExit(60000)) 'The client MUST end'
      Assert-WtEqual $p.ExitCode 0 'Exit code'
      $seen = @(Get-WtLines -Text $out.GetAwaiter().GetResult() | Where-Object { $_ -match '^WT_(PLAIN|WORKER)=' })
      Assert-WtEqual ($seen -join '|') 'WT_PLAIN=From the caller|WT_WORKER=<none>' 'What the command saw'
    } finally { Stop-WtOwn $own }
  }
  # The laptop's user is no host's agent, and "other" lets the program see who calls it.
  Test-WtCase 'Caller [D-OTHER] [D-OTHER-PS]: Another caller''s environment is not sent: the command has the desktop''s own, without PowerShell 7''s part' {
    $c = New-WtDesk
    $before = Get-WtDeskPipes
    $line = 'echo %WT_PLAIN%/%WT_WORKER%/%PSModulePath%'
    $p = Start-WtDesk -Case $c -Arguments @('--', $cmdExe, '/c', $line) -Extra @{ AGENTSPACE_DESKTOP_SIGNED_IN = 'other'; AGENTSPACE_DESKTOP_WORKER = 'none'; WT_PLAIN = 'From the caller'; PSModulePath = 'C:\wt caller' }
    $own = @($p)
    try {
      $made = Wait-WtDeskPipes $before
      Assert-WtEqual $made.Count 4 'Pipes, of this case''s client alone'
      $name = ($made | Where-Object { $_ -like '*-control' }) -replace '^.*pipe\\', '' -replace '-control$', ''
      $worker = Start-WtDeskProcess $c @('-File', $scriptPath, '--worker', $name) @{ POWERSHELL_TELEMETRY_OPTOUT = '1'; WT_PLAIN = $null; WT_WORKER = 'From the worker'; PSModulePath = 'C:\wt worker' }
      $own += $worker
      $out = $p.StandardOutput.ReadToEndAsync()
      $p.StandardInput.Close()
      Assert-Wt ($p.WaitForExit(60000)) 'The client MUST end'
      Assert-WtEqual $p.ExitCode 0 'Exit code'
      Assert-WtEqual $out.GetAwaiter().GetResult().Trim() '%WT_PLAIN%/From the worker/C:\wt worker' 'What the command saw'
    } finally { Stop-WtOwn $own }
  }
  Test-WtCase 'Caller [D-ARGS]: Arguments arrive as given: spaces, quotes, an empty one, a colon, a last backslash and non-ASCII' {
    $given = @('two words', 'a "quoted" one', '', '-name:value', 'C:\end\', "caf$([char]0xE9)", '--', '$HOME')
    $r = Invoke-WtDesk -Case (New-WtDesk) -Arguments (Get-WtProbe (@('show') + $given))
    $got = @(Get-WtLines -Text $r.Stdout | Where-Object { $_.StartsWith('arg=') })
    Assert-WtEqual ($got -join '|') (@($given | ForEach-Object { "arg=[$_]" }) -join '|') 'Arguments'
  }
  Test-WtCase 'Caller [D-INSIDE]: Called by name from inside PowerShell, with an unquoted --, it runs the command and leaves its exit code' {
    $line = "& '$scriptPath' -- '$cmdExe' /c 'echo two words& exit 9'; 'Code ' + `$LASTEXITCODE"
    $r = Invoke-WtDesk -Case (New-WtDesk) -InPowerShell $line
    Assert-WtEqual (@(Get-WtLines -Text $r.Stdout) -join '|') 'two words|Code 9' 'What PowerShell saw'
  }
  Test-WtCase 'Caller [D-COMMA]: From inside PowerShell a,b is one argument, as a program started there gets it' {
    $words = (Get-WtProbe @('show') | Select-Object -Skip 1 | ForEach-Object { "'$_'" }) -join ' '
    $r = Invoke-WtDesk -Case (New-WtDesk) -InPowerShell "& '$scriptPath' -- $words a,b,c '' 1.10 007 'd,e'"
    Assert-WtEqual (@(Get-WtLines -Text $r.Stdout | Where-Object { $_.StartsWith('arg=') }) -join '|') 'arg=[a,b,c]|arg=[]|arg=[1.10]|arg=[007]|arg=[d,e]' 'Arguments'
  }
  $shimName = 'Shim [D-SHIM]: From Git Bash a /c/... path is the command, every argument is left as it is, and the exit code comes back'
  if (Test-Path -LiteralPath $gitBash -PathType Leaf) {
    Test-WtCase $shimName {
      $c = New-WtDesk
      $words = (@('--', ('/c' + $script:WtPwsh.Substring(2).Replace('\', '/'))) + @(Get-WtProbe @('show', '/c/one', '/two words', '', 'exit6') | Select-Object -Skip 2) | ForEach-Object { "'$_'" }) -join ' '
      $run = Join-Path $c.Dir 'run.sh'
      Write-WtText -TestHome $testHome -Path $run -Text ("'" + $shimCopy.Replace('\', '/') + "' " + $words + "`nexit `$?`n")
      $r = Invoke-WtDesk -Case $c -InPowerShell "& '$gitBash' '$run'; exit `$LASTEXITCODE" -Extra @{ MSYS2_ARG_CONV_EXCL = $null }
      Assert-WtEqual (@(Get-WtLines -Text $r.Stdout | Where-Object { $_.StartsWith('arg=') }) -join '|') 'arg=[/c/one]|arg=[/two words]|arg=[]|arg=[exit6]' ("Arguments. stderr: {0}" -f $r.Stderr)
      Assert-WtEqual (@(Get-WtLines -Text $r.Stdout | Where-Object { $_ -match '^(MSYS2|AGENTSPACE)_' }) -join '|') 'MSYS2_ARG_CONV_EXCL=<none>|AGENTSPACE_DESKTOP_SHIM=<none>|AGENTSPACE_DESKTOP_SHELL=<none>' 'The shim''s own variables, which the caller had none of'
      Assert-WtEqual $r.ExitCode 6 'Exit code'
    }
  } elseif ($shimName -like $script:WtPart) {
    Write-ConformanceResult -Name $shimName -Status SKIPPED -Reason 'Git Bash is not in its usual folder here, so the shim could not be run'
  }
  # Git Bash's own pipes are the ones that take overlapped writes, so these two need it.
  $bashNames = 'Shim [D-ONEPIPE]: Output and errors in one Git Bash pipe, both large, arrive whole with the exit code', 'Shim [D-KILL]: Ending the shim ends the command with it'
  if (Test-Path -LiteralPath $gitBash -PathType Leaf) {
    Test-WtCase $bashNames[0] {
      $c = New-WtDesk
      $words = (@("'" + $shimCopy.Replace('\', '/') + "'") + @(Get-WtProbe @('flood') | ForEach-Object { "'$_'" })) -join ' '
      $run = Join-Path $c.Dir 'run.sh'
      # A write that is lost is a matter of timing, so it is asked four times, of a reader that is late and of one that is not.
      foreach ($late in 0, 3, 0, 0) {
        Write-WtText -TestHome $testHome -Path $run -Text ($words + " 2>&1 | { sleep $late; cat > all.txt; }`nexit `${PIPESTATUS[0]}`n")
        $r = Invoke-WtDesk -Case $c -InPowerShell "& '$gitBash' '$run'; exit `$LASTEXITCODE" -TimeoutSeconds 90
        $bytes = [IO.File]::ReadAllBytes((Join-Path $c.Dir 'all.txt'))
        Assert-WtEqual $r.ExitCode 6 ('Exit code, with {0} bytes' -f $bytes.Length)
        Assert-WtEqual $bytes.Length 7680000 'Bytes'
        $sums = @{ 'o' = 0; 'e' = 0 }
        foreach ($m in [regex]::Matches([Text.Encoding]::ASCII.GetString($bytes), '[oe]\d{8}')) { $sums[$m.Value.Substring(0, 1)] += [int]$m.Value.Substring(1) }
        Assert-WtEqual ('{0} {1}' -f $sums['o'], $sums['e']) '1799970000 1799970000' 'The line numbers of each, added up'
      }
    }
    Test-WtCase $bashNames[1] {
      $c = New-WtDesk
      $words = (@("'" + $shimCopy.Replace('\', '/') + "'") + @(Get-WtProbe @('wait', $c.Note) | ForEach-Object { "'$_'" })) -join ' '
      $run = Join-Path $c.Dir 'run.sh'
      Write-WtText -TestHome $testHome -Path $run -Text ($words + " &`nfor i in {1..400}; do [ -e note.txt ] && break; sleep 0.1; done`nsleep 1`nkill `$!`nwait`n")
      [void](Invoke-WtDesk -Case $c -InPowerShell "& '$gitBash' '$run'")
      $noted = @(Read-WtDeskProcesses $c)
      try { Assert-Wt (Wait-WtGone $noted 10) 'The command and its child MUST end when the shim is killed' } finally { Stop-WtOwn $noted }
    }
  } else {
    foreach ($name in ($bashNames -like $script:WtPart)) { Write-ConformanceResult -Name $name -Status SKIPPED -Reason 'Git Bash is not in its usual folder here' }
  }
  Test-WtCase 'Request [D-LINE]: The arguments are on no command line of the worker''s and in no file' {
    $c = New-WtDesk
    $mark = 'mark' + [guid]::NewGuid().ToString('N')
    $r = Invoke-WtDesk -Case $c -Arguments (Get-WtProbe @('lines', $mark))
    Assert-Wt ($r.Stdout -match 'workers seen=[1-9]') ("The look MUST have seen a worker: {0}" -f $r.Stdout)
    Assert-Wt ($r.Stdout.StartsWith('worker lines with the mark=0;')) $r.Stdout
    $hits = @(Get-ChildItem -LiteralPath $testHome.Root -Recurse -File -Force | Where-Object { -not (Test-ConformanceHomeLockFile -Path $_.FullName) -and (Read-WtText -Path $_.FullName).Contains($mark) })
    Assert-WtEqual $hits.Count 0 'Files that hold the mark'
  }

  # --- The size (#0653) ------------------------------------------------------------------------------------------------------------
  Test-WtCase 'Size [D-SIZE] [D-SIZE-TO] [D-SIZE-EXIT] [D-SIZE-FOLDER] [D-SIZE-STAMP]: size and size <w>x<h> run the setup beside bin as a command on the desktop: its arguments, output, errors and exit code, and a stamp' {
    $lay = New-WtLay
    foreach ($place in 'yes', 'here') {
      foreach ($row in @(@(@('size'), 'arg=[-Size]', 0), @(@('size'), 'arg=[-Size]', 1), @(@('size', '1720x1440'), 'arg=[-Size]|arg=[-To]|arg=[1720x1440]', 0), @(@('size', '640x480'), 'arg=[-Size]|arg=[-To]|arg=[640x480]', 1))) {
        $c = New-WtDesk
        $r = Invoke-WtDesk -Case $c -Script $lay.Script -Arguments $row[0] -Extra @{ AGENTSPACE_DESKTOP_SIGNED_IN = $place; WT_SIZE_EXIT = [string]$row[2]; PATH = $lay.Path }
        $what = "'{0}' with '{1}'" -f ($row[0] -join ' '), $place
        Assert-WtEqual (Get-WtSaid $r) $row[1] ("What the setup was given for {0}. stderr: {1}" -f $what, $r.Stderr)
        Assert-WtEqual $r.Stderr.Trim() 'From the setup' 'stderr'
        Assert-WtEqual $r.ExitCode $row[2] ("Exit code of {0}" -f $what)
        Assert-Wt ((Get-WtDeskAlive $c) -gt $c.Old * 1000) 'The proof file MUST be stamped'
      }
    }
  }
  Test-WtCase 'Size [D-SIZE-NOBODY]: With nobody signed in size says what a command does: exit 1, one line that names -Check, and nothing run' {
    $lay = New-WtLay
    foreach ($words in @(@('size'), @('size', '1720x1440'))) {
      $c = New-WtDesk
      $r = Invoke-WtDesk -Case $c -Script $lay.Script -Arguments $words -Extra @{ AGENTSPACE_DESKTOP_SIGNED_IN = 'no'; PATH = $lay.Path }
      Assert-WtEqual $r.ExitCode 1 'Exit code'
      Assert-WtEqual $r.Stdout '' 'stdout'
      Assert-Wt ($r.Stderr.Contains('Nobody is signed in') -and $r.Stderr.Contains('agentspace-desktop-setup.ps1 -Check')) $r.Stderr
      Assert-WtEqual (Get-WtDeskAlive $c) ($c.Old * 1000) 'The proof file''s time'
    }
  }
  Test-WtCase 'Size [D-SIZE-USAGE] [D-SIZE-SHAPE]: Every other shape of size is exit 2 with the usage, which names both forms, before the desktop is asked' {
    $lay = New-WtLay
    $shapes = @(@('size', '1720X1440'), @('size', '1720', 'x', '1440'), @('size', '1720 x 1440'), @('size', '1720'), @('size', 'x1440'), @('size', '1720x'), @('size', '1720x1440x60'), @('size', '1720x1440', 'now'), @('size', '-1720x1440'), @('size', ''), @('size', '--'))
    foreach ($words in $shapes) {
      $c = New-WtDesk
      $r = Invoke-WtDesk -Case $c -Script $lay.Script -Arguments $words -Extra @{ AGENTSPACE_DESKTOP_SIGNED_IN = 'no'; PATH = $lay.Path }
      $what = "'{0}'" -f ($words -join "' '")
      Assert-WtEqual $r.ExitCode 2 ("Exit code of {0}: {1}{2}" -f $what, $r.Stdout, $r.Stderr)
      Assert-WtEqual $r.Stdout '' 'stdout'
      Assert-Wt ($r.Stderr.StartsWith('Usage: agentspace-desktop -- <command> [args...]')) ("stderr: {0}" -f $r.Stderr)
      Assert-Wt ($r.Stderr -cmatch '\bsize\b') ("The usage MUST name the size form: {0}" -f $r.Stderr)
      Assert-WtEqual (Get-WtDeskAlive $c) ($c.Old * 1000) 'The proof file''s time'
    }
  }
  Test-WtCase 'Size [D-SIZE-PROGRAM]: -- size still runs a program of that name, with its arguments and its exit code' {
    $lay = New-WtLay
    foreach ($place in 'yes', 'here') {
      foreach ($row in @(@(@('--', 'size'), 'program []'), @(@('--', 'size', '1720x1440'), 'program [1720x1440]'))) {
        $r = Invoke-WtDesk -Case (New-WtDesk) -Script $lay.Script -Arguments $row[0] -Extra @{ AGENTSPACE_DESKTOP_SIGNED_IN = $place; PATH = $lay.Path }
        Assert-WtEqual (Get-WtSaid $r) $row[1] ("What '{0}' ran with '{1}'. stderr: {2}" -f ($row[0] -join ' '), $place, $r.Stderr)
        Assert-WtEqual $r.ExitCode 7 'Exit code'
      }
    }
  }
  Test-WtCase 'Size [D-SIZE-PS] [D-SIZE-PS-PROGRAM]: From inside PowerShell, by its path and by its name, size is the size form and -- size the program' {
    $lay = New-WtLay
    $given = 'arg=[-Size]|arg=[-To]|arg=[1720x1440]'
    foreach ($call in @("& '$($lay.Script)'", 'agentspace-desktop')) {
      $rows = @(
        @("$call size", 'arg=[-Size]', 0), @("$call size 1720x1440", $given, 0), @("$call -- size", 'program []', 7), @("$call -- size 1720x1440", 'program [1720x1440]', 7),
        @("$call '--' size", 'program []', 7), @("$call -- size; $call size", 'program []|arg=[-Size]', 0), @("$call size; $call -- size", 'arg=[-Size]|program []', 7))
      foreach ($row in $rows) {
        $r = Invoke-WtDesk -Case (New-WtDesk) -InPowerShell ($row[0] + '; exit $LASTEXITCODE') -Extra @{ WT_SIZE_EXIT = '0'; PATH = $lay.Path }
        Assert-WtEqual (Get-WtSaid $r) $row[1] ("What {0} ran. stderr: {1}" -f $row[0], $r.Stderr)
        Assert-WtEqual $r.ExitCode $row[2] ("Exit code of {0}" -f $row[0])
      }
      $r = Invoke-WtDesk -Case (New-WtDesk) -InPowerShell "$call size 1720X1440; exit `$LASTEXITCODE" -Extra @{ PATH = $lay.Path }
      Assert-WtEqual $r.ExitCode 2 ("Exit code of a wrong shape: {0}{1}" -f $r.Stdout, $r.Stderr)
      Assert-WtEqual $r.Stdout '' 'stdout'
    }
  }
  $sizeBashName = 'Size [D-SIZE-BASH]: From Git Bash size is the size form and -- size the program, with the shim as it is'
  if (Test-Path -LiteralPath $gitBash -PathType Leaf) {
    Test-WtCase $sizeBashName {
      $lay = New-WtLay
      $shim = Join-Path $lay.Dir 'agentspace-desktop'
      $shimSource = Read-WtText -Path (Join-Path (Split-Path -Parent $scriptPath) 'agentspace-desktop')
      Write-WtText -TestHome $testHome -Path $shim -Text $shimSource.Replace($installed, "'" + $lay.Script.Replace('\', '/') + "'")
      $run = Join-Path $lay.Dir 'run.sh'
      $rows = @(@('size', 'arg=[-Size]', 0), @('size 1720x1440', 'arg=[-Size]|arg=[-To]|arg=[1720x1440]', 1), @('-- size', 'program []', 7), @('-- size 1720x1440', 'program [1720x1440]', 7), @('size 1720X1440', '', 2))
      foreach ($row in $rows) {
        # Git's own bash puts its folders first on PATH, so the lay's is put before them.
        Write-WtText -TestHome $testHome -Path $run -Text ('PATH="$(/usr/bin/cygpath -u ''' + $lay.Bin + '''):$PATH"' + "`n'" + $shim.Replace('\', '/') + "' " + $row[0] + "`nexit `$?`n")
        $r = Invoke-WtDesk -Case (New-WtDesk) -InPowerShell "& '$gitBash' '$run'; exit `$LASTEXITCODE" -Extra @{ MSYS2_ARG_CONV_EXCL = $null; WT_SIZE_EXIT = [string]$(if ($row[2] -eq 1) { 1 } else { 0 }); PATH = $lay.Path }
        Assert-WtEqual (Get-WtSaid $r) $row[1] ("What '{0}' ran. stderr: {1}" -f $row[0], $r.Stderr)
        Assert-WtEqual $r.ExitCode $row[2] ("Exit code of '{0}'" -f $row[0])
      }
    }
  } elseif ($sizeBashName -like $script:WtPart) {
    Write-ConformanceResult -Name $sizeBashName -Status SKIPPED -Reason 'Git Bash is not in its usual folder here, so the shim could not be run'
  }

  # --- Nobody there -------------------------------------------------------------------------------------------------------
  Test-WtCase 'Nobody [D-NOBODY]: With nobody signed in it is exit 1, one line that says so and names -Check, no stamp, and no command run' {
    $c = New-WtDesk
    $r = Invoke-WtDesk -Case $c -Arguments (Get-WtProbe @('quick')) -Extra @{ AGENTSPACE_DESKTOP_SIGNED_IN = 'no' }
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    Assert-WtEqual $r.Stdout '' 'stdout'
    Assert-WtEqual @(Get-WtLines -Text $r.Stderr).Count 1 'stderr lines'
    Assert-Wt ($r.Stderr.Contains('Nobody is signed in') -and $r.Stderr.Contains('agentspace-desktop-setup.ps1 -Check')) $r.Stderr
    Assert-WtEqual (Get-WtDeskAlive $c) ($c.Old * 1000) 'The proof file''s time'
  }
  Test-WtCase 'Nobody [D-WAIT]: With no worker it gives up after 30 seconds, exit 1, one line that names -Check' {
    $r = Invoke-WtDesk -Case (New-WtDesk) -Arguments (Get-WtProbe @('quick')) -Extra @{ AGENTSPACE_DESKTOP_WORKER = 'none' } -TimeoutSeconds 90
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    Assert-Wt ($r.Seconds -ge 29 -and $r.Seconds -lt 45) ("It took {0:N0} seconds" -f $r.Seconds)
    Assert-WtEqual @(Get-WtLines -Text $r.Stderr).Count 1 'stderr lines'
    Assert-Wt ($r.Stderr.Contains('did not answer within 30 seconds') -and $r.Stderr.Contains('-Check')) $r.Stderr
  }
  Test-WtCase 'Here [D-HERE]: A caller already on a desktop has the command started directly, with no worker, and stamps' {
    $c = New-WtDesk
    $r = Invoke-WtDesk -Case $c -Arguments @('--', $cmdExe, '/c', 'echo here& exit 5') -Extra @{ AGENTSPACE_DESKTOP_SIGNED_IN = 'here'; AGENTSPACE_DESKTOP_WORKER = 'none' }
    Assert-WtEqual $r.ExitCode 5 'Exit code'
    Assert-WtEqual $r.Stdout.Trim() 'here' 'stdout'
    Assert-Wt ((Get-WtDeskAlive $c) -gt $c.Old * 1000) 'The proof file MUST be stamped'
  }

  # --- Who may open the pipes ------------------------------------------------------------------------------------------------
  Test-WtCase 'Pipes [D-ACL]: Only the caller, SYSTEM and agent may open them' {
    $c = New-WtDesk
    $before = Get-WtDeskPipes
    $p = Start-WtDesk -Case $c -Arguments (Get-WtProbe @('quick')) -Extra @{ AGENTSPACE_DESKTOP_WORKER = 'none' }
    try {
      $made = Wait-WtDeskPipes $before
      Assert-WtEqual $made.Count 4 'Pipes'
      $name = ($made | Where-Object { $_ -like '*-control' }) -replace '^.*pipe\\', ''
      $client = [IO.Pipes.NamedPipeClientStream]::new('.', $name, [IO.Pipes.PipeDirection]::InOut)
      try {
        $client.Connect(3000)
        $rules = [IO.Pipes.PipesAclExtensions]::GetAccessControl($client).GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])
      } finally { $client.Dispose() }
      $allowed = @('S-1-5-18', [Security.Principal.WindowsIdentity]::GetCurrent().User.Value)
      try { $allowed += [Security.Principal.NTAccount]::new([Environment]::MachineName, 'agent').Translate([Security.Principal.SecurityIdentifier]).Value } catch { }
      Assert-Wt (@($rules).Count -ge 2) 'The pipe MUST have its own rules'
      Assert-WtEqual @($rules | Where-Object { $allowed -notcontains $_.IdentityReference.Value }).Count 0 'Rules for anyone else'
    } finally { Stop-WtOwn @($p) }
  }

  # --- When the command ends -----------------------------------------------------------------------------------------------------
  Test-WtCase 'End [D-DRAIN] [D-CHILDREN]: A child that holds the output delays the end by 2 seconds at most, loses no output, and is left alone' {
    $c = New-WtDesk
    $r = Invoke-WtDesk -Case $c -Arguments (Get-WtProbe @('hold', $c.Note, '25'))
    $noted = @(Read-WtDeskProcesses $c)
    try {
      Assert-WtEqual $r.ExitCode 3 'Exit code'
      Assert-WtEqual $r.Stdout 'Whole' 'stdout'
      Assert-Wt ($r.Seconds -lt 15) ("It took {0:N0} seconds, and the child holds the output for 25" -f $r.Seconds)
      Assert-Wt (Test-WtRuns $noted[1]) 'The child of a command that ended by itself MUST be left alone'
    } finally { Stop-WtOwn @($noted[1]) }
  }
  Test-WtCase 'Lost [D-LOST] [D-TREE] [D-AFTER]: When the client is killed, the command and its child end, and nothing stamps any more' {
    $c = New-WtDesk
    $p = Start-WtDesk -Case $c -Arguments (Get-WtProbe @('wait', $c.Note)) -Extra @{ AGENTSPACE_TOUCH_SECONDS = '1' }
    $noted = @()
    try {
      $noted = @(Read-WtDeskProcesses $c)
      Assert-Wt ((Test-WtRuns $noted[0]) -and (Test-WtRuns $noted[1])) 'The command and its child MUST run before the client is lost'
      $p.Kill()
      [void]$p.WaitForExit(5000)
      Assert-Wt (Wait-WtGone @($noted[0]) 10) 'The command MUST end when the client is lost'
      Assert-Wt (Wait-WtGone @($noted[1]) 10) 'The command''s child MUST end too'
      $at = Get-WtDeskAlive $c
      Assert-Wt ($at -gt $c.Old * 1000) 'The proof file MUST have been stamped while the command ran'
      Start-Sleep -Seconds 3
      Assert-WtEqual (Get-WtDeskAlive $c) $at 'The proof file''s time after the client was lost'
    } finally { Stop-WtOwn (@($p) + $noted) }
  }

  # The pipes are this case's own, and so is the worker. The command may be ended before it says a word, so it is looked
  # for by a mark on its command line; that it is started at all shows in the plant, which leaves it running.
  Test-WtCase 'Lost [D-EARLY]: A client that is lost right after its request leaves no command running' {
    $c = New-WtDesk
    $mark = 'mark' + [guid]::NewGuid().ToString('N')
    $name = 'wt-early-' + [guid]::NewGuid().ToString('N')
    $pipes = @(foreach ($end in @('control', 'InOut'), @('in', 'Out'), @('out', 'In'), @('err', 'In')) { [IO.Pipes.NamedPipeServerStream]::new($name + '-' + $end[0], $end[1], 1, 'Byte', 'Asynchronous', 65536, 65536) })
    $worker = Start-WtDeskProcess $c @('-File', $scriptPath, '--worker', $name) @{ POWERSHELL_TELEMETRY_OPTOUT = '1' }
    try {
      $waits = [Threading.Tasks.Task[]]@($pipes | ForEach-Object { $_.WaitForConnectionAsync() })
      Assert-Wt ([Threading.Tasks.Task]::WaitAll($waits, 40000)) 'The worker MUST open the pipes'
      $words = @('-NoProfile', '-NonInteractive', '-Command', "Start-Sleep -Seconds 40 # $mark")
      $body = [Text.Encoding]::UTF8.GetBytes((@($script:WtPwsh, $c.Dir, 'none', [string]$words.Count) + $words -join "`0") + "`0")
      $all = [BitConverter]::GetBytes([int]$body.Length) + $body
      $pipes[0].Write($all, 0, $all.Length)
      foreach ($pipe in $pipes) { $pipe.Dispose() }
      Assert-Wt ($worker.WaitForExit(20000)) 'The worker MUST end'
      Start-Sleep -Seconds 1
      $left = @(Get-CimInstance Win32_Process | Where-Object { $_.ProcessId -ne $PID -and $_.CommandLine -and $_.CommandLine.Contains($mark) } | ForEach-Object { [pscustomobject]@{ Id = [int]$_.ProcessId; Started = $_.CreationDate } })
      Stop-WtOwn $left
      Assert-WtEqual $left.Count 0 'Commands left running'
    } finally { foreach ($pipe in $pipes) { $pipe.Dispose() }; Stop-WtOwn @($worker) }
  }

  # --- The proof of life --------------------------------------------------------------------------------------------------------------
  Test-WtCase 'Stamp [D-LOOP] [D-AFTER]: With a 1-second interval a 4-second command is stamped again and again, and never after its end' {
    $c = New-WtDesk
    $r = Invoke-WtDesk -Case $c -Arguments (Get-WtProbe @('stamps', $c.Alive)) -Extra @{ AGENTSPACE_TOUCH_SECONDS = '1' }
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    $seen = @(Get-WtLines -Text $r.Stdout | Select-Object -Unique)
    Assert-Wt ($seen.Count -ge 3) ("The first stamp and at least two more MUST show: {0} distinct times" -f $seen.Count)
    $at = Get-WtDeskAlive $c
    Start-Sleep -Seconds 3
    Assert-WtEqual (Get-WtDeskAlive $c) $at 'The proof file''s time after the end'
  }
  Test-WtCase 'Stamp [D-START]: With the default interval the command is stamped once, at its start' {
    $c = New-WtDesk
    $r = Invoke-WtDesk -Case $c -Arguments (Get-WtProbe @('stamps', $c.Alive))
    $seen = @(Get-WtLines -Text $r.Stdout | Select-Object -Unique)
    Assert-WtEqual $seen.Count 1 'Distinct times seen'
    Assert-Wt ((Get-WtDeskAlive $c) -gt ($c.Old + 1800) * 1000) 'The proof file MUST be stamped'
  }
  Test-WtCase 'Stamp [D-WARN]: A proof file that is missing warns once, is not made, and changes neither the exit code nor the command' {
    $c = New-WtDesk
    Remove-WtFile -TestHome $testHome -Path $c.Alive
    $r = Invoke-WtDesk -Case $c -Arguments @('--', $cmdExe, '/c', 'echo ran& ping -n 4 127.0.0.1 >nul& exit 5') -Extra @{ AGENTSPACE_TOUCH_SECONDS = '1' }
    Assert-WtEqual $r.ExitCode 5 'Exit code'
    Assert-WtEqual $r.Stdout.Trim() 'ran' 'stdout'
    Assert-WtEqual @(Get-WtLines -Text $r.Stderr).Count 1 'stderr lines'
    Assert-Wt (-not (Test-Path -LiteralPath $c.Alive)) 'The program MUST NOT make the proof file'
  }

  # --- What only a host shows, as text -----------------------------------------------------------------------------------------------------
  Test-WtCase 'Text [D-WINDOW]: The worker starts the command with no console window' {
    Assert-WtEqual ([regex]::Matches((Read-WtText -Path $scriptPath), '(?m)^\s*\$startInfo\.CreateNoWindow = \$true\r?$').Count) 1 'Lines that ask for no window'
  }

  Test-WtCase 'Seam: Nothing was written outside the throwaway home' { Assert-WtRealMarkUnchanged -Before $realBefore } -CheckEachPart
} finally {
  if ($myTurn) { $turn.ReleaseMutex() }
  if ($null -ne $turn) { $turn.Dispose() }
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
