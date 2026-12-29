#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Tests box/windows/agentspace-gpu.ps1 (E1.15-T01-S04, #0547; D206 N1, N2, N4, N5), written from
# docs/operator.md, "The NVIDIA driver on a GPU host" and "The tests' seams". Every case asserts the exit
# code and the last line of stdout, which is the script's answer. The `-Fetch` cases and those of an install
# that takes what was fetched are E1.19-T01-S05's (#0650; D244 B5).
#
# Seams (operator.md, The tests' seams): AGENTSPACE_GPU_STATE, the state folder, and AGENTSPACE_GPU_FACTS, a
# JSON file with boot, devices, free_bytes, smi, package, sha256 and setup. Without both, the script would act
# on the laptop, which may have an NVIDIA GPU of its own, so every run here sets both, or one alone to be
# refused, and test-agentspace-guard.ps1 alone runs it with neither.
#
# The stand-ins, each a .cmd that finds its case's folder in WT_GPU_CASE:
# - nvidia-smi: records its arguments in smi-calls.txt, prints answer.xml, exits with exit-code.txt's number,
#   and, when next.xml is there, makes it the answer of its next call. slow.txt makes its next call take about 3
#   seconds, hang-once.txt makes it hang, once.txt makes it exit with the number it holds and print nothing,
#   hang.txt makes every call hang, and mode.ps1 is run first.
# - The setup program: records its arguments, its folder and what is in gpu-work in setup-*.txt, waits while
#   hold.txt is there, starts child.cmd and leaves it running, puts the files of installs\ in place as the driver
#   it installs, and exits with setup-exit.txt's number.
# The package is a real archive, made once with Windows' tar.exe, so the unpack is really run.
#
# The error mode: a file named .exe that is no program can put a dialog on the screen when it is started
# (conformance.md, on 0x8001). The one case that starts such a file MUST OR 0x8001 into this process's mode
# first and put the mode back after, and no other case MAY start one.
#
# The cases run side by side: with neither -Only nor -Shard, this file starts itself once for each part, each
# in a throwaway home of its own, prints their lines and counts them together. A case therefore MUST NOT need
# another, and MUST find a process of its own by something no other case has. With -Only, all is one process.
#
# A case whose name carries [W-NAME] is meant to fail on that plant. A plant proof gives a planted copy under
# target\s04\planted-* as -ScriptDir, and -Only for the case. The script's folder is -ScriptDir (default:
# box/windows beside this folder).
param([string]$ScriptDir = '', [string]$Only = '', [ValidateRange(0, 5)][int]$Shard = 0)

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only
$shardCount = 5

if ($Only -eq '' -and $Shard -eq 0) {
  $parts = @(foreach ($n in 1..$shardCount) {
    $psi = [Diagnostics.ProcessStartInfo]::new($script:WtPwsh)
    foreach ($a in @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath, '-Shard', [string]$n)) { $psi.ArgumentList.Add($a) }
    if ($ScriptDir -ne '') { $psi.ArgumentList.Add('-ScriptDir'); $psi.ArgumentList.Add((Resolve-WtScriptDir $ScriptDir)) }
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    # A stdin of its own, at its end: one shared with this process can hold every program the part starts.
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $p = [Diagnostics.Process]::Start($psi)
    $p.StandardInput.Close()
    [pscustomobject]@{ Number = $n; Process = $p; Out = $p.StandardOutput.ReadToEndAsync(); Err = $p.StandardError.ReadToEndAsync() }
  })
  foreach ($part in $parts) {
    $why = ''
    # Longer than any part takes on a loaded laptop. Only a process started above, and its children, is stopped.
    if (-not $part.Process.WaitForExit(1200000)) { $why = 'It did not end in 20 minutes'; $part.Process.Kill($true) }
    [void]$part.Out.Wait(10000)
    $counted = 0
    $summary = ''
    foreach ($line in @(Get-WtLines -Text $(if ($part.Out.IsCompleted) { $part.Out.Result } else { '' }))) {
      if ($line -cmatch '^(PASS|FAIL|SKIPPED) ') { $global:ConformanceCounts[$Matches[1]]++; $counted++; Write-Host $line }
      elseif ($line -cmatch '^(\d+) passed, (\d+) failed, (\d+) skipped$') { $summary = $line; if ([int]$Matches[1] + [int]$Matches[2] + [int]$Matches[3] -ne $counted) { $why = 'Its summary is not its lines: ' + $line } }
      else { Write-Host (ConvertTo-ConformanceMasked $line) }
    }
    if ($why -eq '' -and $summary -eq '') { $why = 'It ended with no summary, exit ' + $part.Process.ExitCode }
    if ($why -ne '') {
      if ($part.Err.IsCompleted) { $why += '. stderr: ' + (ConvertTo-ConformanceMasked ([string]$part.Err.Result)) }
      Write-ConformanceResult -Name ('Part {0} of this file ran to its end' -f $part.Number) -Status FAIL -Reason $why
    }
  }
  Exit-ConformanceRun
}

# A case of this file: Test-WtCase's, run when it is this part's. Every part counts the same cases in the same
# order, so each case is one part's alone.
$script:WtCaseNumber = 0
function Test-WtGpuCase {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][scriptblock]$Body)
  $script:WtCaseNumber++
  if ($Shard -gt 0 -and ($script:WtCaseNumber % $shardCount) -ne ($Shard - 1)) { return }
  Test-WtCase -Name $Name -Body $Body
}

$scriptName = 'agentspace-gpu'
$scriptPath = Join-Path (Resolve-WtScriptDir $ScriptDir) ($scriptName + '.ps1')
$testHome = New-WtHome
$bootUnix = (Get-WtUnixNow) - 3600
$gib = [long]1073741824
$l4Device = 'PCI\VEN_10DE&DEV_27B8&SUBSYS_00000000&REV_A1\0&00000000&0&0000'
$amdDevice = 'PCI\VEN_1002&DEV_0000&SUBSYS_00000000&REV_A1\0&00000000&0&0000'
$pinVersion = '621.40'
$vws = 'NVIDIA RTX Virtual Workstation'
$worksText = 'NVIDIA L4, driver 621.40, licensed as ' + $vws
$tarExe = Join-Path $env:SystemRoot 'System32\tar.exe'

# The product that an L4's license read for some seconds right after the driver's install.
$apps = 'NVIDIA Virtual Applications'

# One GPU of an answer. $License or $Product $null leaves its element out.
function Get-WtGpuXml {
  param([string]$Name = 'NVIDIA L4', [AllowNull()]$License = 'Licensed (Expiry: N/A)', [AllowNull()]$Product = $vws)
  $status = if ($null -eq $License) { '' } else { "<license_status>$License</license_status>" }
  $licensedAs = if ($null -eq $Product) { '' } else { "<licensed_product_name>$Product</licensed_product_name>" }
  return "<gpu id=`"00000000:00:00.0`"><product_name>$Name</product_name><vgpu_software_licensed_product>$licensedAs$status</vgpu_software_licensed_product></gpu>"
}

# A whole answer, in the form nvidia-smi -q -x gave on a g6 (its DOCTYPE, its line ends and the comment that names an
# element included).
function Get-WtSmiXml {
  param([string[]]$Gpus = @((Get-WtGpuXml)), [string]$Version = $pinVersion, [string]$Dtd = 'nvsmi_device_v13.dtd')
  return (@('<?xml version="1.0" ?>', "<!DOCTYPE nvidia_smi_log SYSTEM `"$Dtd`">", '<nvidia_smi_log>', "`t<timestamp>Tue Dec 29 15:15:02 2026</timestamp>", "`t<driver_version>$Version</driver_version>",
      "`t<!-- driver_version is deprecated and will be removed in CUDA 14.0; use kmd_version instead -->", "`t<attached_gpus>$($Gpus.Count)</attached_gpus>") + @($Gpus | ForEach-Object { "`t$_" }) + @('</nvidia_smi_log>', '')) -join "`r`n"
}

$smiCmd = "@echo off`r`n" +
  ">>`"%WT_GPU_CASE%\smi-calls.txt`" echo [%*]`r`n" +
  "if exist `"%~dp0mode.ps1`" `"%WT_PWSH%`" -NoProfile -NonInteractive -File `"%~dp0mode.ps1`"`r`n" +
  "if exist `"%~dp0slow.txt`" (del `"%~dp0slow.txt`" & ping -n 4 127.0.0.1 >nul)`r`n" +
  "if exist `"%~dp0hang-once.txt`" (del `"%~dp0hang-once.txt`" & ping -n 90 127.0.0.1 >nul)`r`n" +
  "if exist `"%~dp0once.txt`" (set /p CODE=<`"%~dp0once.txt`" & del `"%~dp0once.txt`" & goto end)`r`n" +
  "if exist `"%~dp0hang.txt`" set /p HANG=<`"%~dp0hang.txt`"`r`n" +
  "if exist `"%~dp0hang.txt`" ping -n 90 -w %HANG% 127.0.0.1 >nul`r`n" +
  "if exist `"%~dp0noise.txt`" type `"%~dp0noise.txt`" 1>&2`r`n" +
  "type `"%~dp0answer.xml`"`r`n" +
  "set /p CODE=<`"%~dp0exit-code.txt`"`r`n" +
  "if exist `"%~dp0next.xml`" move /y `"%~dp0next.xml`" `"%~dp0answer.xml`" >nul`r`n" +
  ":end`r`n" +
  "exit /b %CODE%`r`n"
$setupCmd = "@echo off`r`n" +
  ">>`"%WT_GPU_CASE%\setup-calls.txt`" echo [%*]`r`n" +
  ">`"%WT_GPU_CASE%\setup-folder.txt`" echo %CD%`r`n" +
  "dir /b `"%~dp0..`" >`"%WT_GPU_CASE%\setup-work.txt`"`r`n" +
  ":hold`r`n" +
  "if exist `"%WT_GPU_CASE%\hold.txt`" (ping -n 2 127.0.0.1 >nul & goto hold)`r`n" +
  "if exist `"%WT_GPU_CASE%\child.cmd`" start `"`" /b /d `"%WT_GPU_CASE%`" cmd /d /c `"%WT_GPU_CASE%\child.cmd`"`r`n" +
  "if exist `"%WT_GPU_CASE%\installs`" copy /y `"%WT_GPU_CASE%\installs\*`" `"%WT_GPU_CASE%\smi`" >nul`r`n" +
  "set /p CODE=<`"%WT_GPU_CASE%\setup-exit.txt`"`r`n" +
  "exit /b %CODE%`r`n"

# What nvidia-smi prints, on stdout, when it fails: with the GPU turned off, exit 9, and for a GPU that is not there, exit
# 6. Both as a g6 gave them on 2026-12-29 (#0672).
$smiNoDriver = "NVIDIA-SMI has failed because it couldn't communicate with the NVIDIA driver. Make sure that the latest NVIDIA driver is installed and running. This can also be happening if non-NVIDIA GPU is running as primary display, and NVIDIA GPU is in WDDM mode.`r`n`r`n"
$smiNoDevice = "No devices were found`r`n"

# Puts nvidia-smi's stand-in in a folder, with its answer and, when given, the answer after that one.
function Write-WtSmi {
  param([Parameter(Mandatory)][string]$Folder, [Parameter(Mandatory)][AllowEmptyString()][string]$Answer, [string]$Next = '', [int]$ExitCode = 0)
  Write-WtText -TestHome $testHome -Path (Join-Path $Folder 'nvidia-smi.cmd') -Text $smiCmd
  Write-WtText -TestHome $testHome -Path (Join-Path $Folder 'answer.xml') -Text $Answer
  Write-WtText -TestHome $testHome -Path (Join-Path $Folder 'exit-code.txt') -Text ("{0}`r`n" -f $ExitCode)
  if ($Next -ne '') { Write-WtText -TestHome $testHome -Path (Join-Path $Folder 'next.xml') -Text $Next }
}

# A case. $Smi is nvidia-smi's answer now ($null: no driver), $SmiNext its next one; $Installs and
# $InstallsNext are the same once the setup has run ($null: the setup installs nothing).
function New-WtGpu {
  param(
    [AllowNull()]$Smi = $null, [string]$SmiNext = '', [int]$SmiExit = 0,
    [AllowNull()]$Installs = $null, [string]$InstallsNext = '', [int]$SetupExit = 0,
    [string[]]$Devices = @($l4Device), [long]$Free = 20 * $gib, [hashtable]$Change = @{}, [switch]$NoState
  )
  $dir = New-WtCase -TestHome $testHome
  $c = [pscustomobject]@{
    Dir = $dir
    State = Join-Path $dir 'state'
    Smi = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'smi')
    FactsPath = Join-Path $dir 'facts.json'
    Facts = $null
  }
  if (-not $NoState) { [void](New-WtFolder -TestHome $testHome -Path $c.State) }
  if ($null -ne $Smi) { Write-WtSmi -Folder $c.Smi -Answer $Smi -Next $SmiNext -ExitCode $SmiExit }
  if ($null -ne $Installs) { Write-WtSmi -Folder (New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'installs')) -Answer $Installs -Next $InstallsNext }
  Write-WtText -TestHome $testHome -Path (Join-Path $dir 'setup-exit.txt') -Text ("{0}`r`n" -f $SetupExit)
  $c.Facts = [ordered]@{ boot = $bootUnix; devices = $Devices; free_bytes = $Free; smi = (Join-Path $c.Smi 'nvidia-smi.cmd'); package = $script:WtPackage; sha256 = $script:WtPackageHash; setup = 'setup-standin.cmd' }
  foreach ($k in $Change.Keys) { $c.Facts[$k] = $Change[$k] }
  Write-WtJson -TestHome $testHome -Path $c.FactsPath -Object $c.Facts
  return $c
}

function Invoke-WtGpu {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][AllowEmptyCollection()][string[]]$Arguments, [hashtable]$Seam = $null)
  if ($null -eq $Seam) { $Seam = @{ AGENTSPACE_GPU_STATE = $Case.State; AGENTSPACE_GPU_FACTS = $Case.FactsPath } }
  $Seam['WT_GPU_CASE'] = $Case.Dir
  $Seam['WT_PWSH'] = $script:WtPwsh
  return Invoke-WtScript -TestHome $testHome -ScriptPath $scriptPath -Seam $Seam -Arguments $Arguments -TimeoutSeconds 300
}

# The same run, started and not waited for: its process and its two streams' reads.
function Start-WtGpu {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string[]]$Arguments)
  $psi = [Diagnostics.ProcessStartInfo]::new($script:WtPwsh)
  foreach ($a in @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $scriptPath) + $Arguments) { $psi.ArgumentList.Add($a) }
  $override = @{ AGENTSPACE_GPU_STATE = $Case.State; AGENTSPACE_GPU_FACTS = $Case.FactsPath; WT_GPU_CASE = $Case.Dir; WT_PWSH = $script:WtPwsh; PATH = ($testHome.GuardBin + ';' + $env:PATH) }
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override $override
  foreach ($k in $childEnv.Keys) { if ($null -eq $childEnv[$k]) { [void]$psi.Environment.Remove($k) } else { $psi.Environment[$k] = [string]$childEnv[$k] } }
  $psi.WorkingDirectory = $testHome.UserProfile
  $psi.UseShellExecute = $false
  $psi.CreateNoWindow = $true
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  $psi.RedirectStandardInput = $true
  $p = [Diagnostics.Process]::Start($psi)
  $p.StandardInput.Close()
  return [pscustomobject]@{ Process = $p; Out = $p.StandardOutput.ReadToEndAsync(); Err = $p.StandardError.ReadToEndAsync() }
}

# Waits until a file is there, and fails when it does not come.
function Wait-WtFile {
  param([Parameter(Mandatory)][string]$Path, [int]$Seconds = 180)
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while (-not (Test-Path -LiteralPath $Path)) {
    Assert-Wt ($clock.Elapsed.TotalSeconds -lt $Seconds) ('{0} did not come in {1} seconds' -f (Split-Path -Leaf $Path), $Seconds)
    Start-Sleep -Milliseconds 100
  }
}

# The processes whose command line holds a text that only one case uses.
function Get-WtProcesses {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Holding)
  return @(Get-CimInstance -ClassName Win32_Process -Filter "Name = '$Name'" | Where-Object { $null -ne $_.CommandLine -and $_.CommandLine.Contains($Holding) })
}

# Ends the one process that a record of Get-WtProcesses names, and no child of it. Windows gives a number again soon
# after its process has ended, so a number alone MUST NOT end one. The process is opened and its handle held first,
# which keeps the number from being given again, and it is ended through that handle only when its start is the
# record's. A process that has gone, one that is another and one that cannot be opened are left alone.
function Stop-WtProcess {
  param([Parameter(Mandatory)]$Record)
  try { $process = [Diagnostics.Process]::GetProcessById([int]$Record.ProcessId) } catch { return }
  try {
    [void]$process.SafeHandle
    # The record gives the start to the microsecond and Process to 100 nanoseconds, so the two differ by under one
    # microsecond for one process. 1 millisecond leaves room for that, and no number is given twice within it.
    $apart = $process.StartTime.ToUniversalTime() - $Record.CreationDate.ToUniversalTime()
    if ([Math]::Abs($apart.Ticks) -lt [TimeSpan]::TicksPerMillisecond) { $process.Kill() }
  } catch {
  } finally {
    $process.Dispose()
  }
}

# This process's error mode, read and set.
function Get-WtErrorModeType {
  if (-not ('WtGpu.ErrorMode' -as [type])) {
    Add-Type -Namespace WtGpu -Name ErrorMode -MemberDefinition '[System.Runtime.InteropServices.DllImport("kernel32.dll")] public static extern uint SetErrorMode(uint uMode); [System.Runtime.InteropServices.DllImport("kernel32.dll")] public static extern uint GetErrorMode();'
  }
  return ('WtGpu.ErrorMode' -as [type])
}

# Makes a file and holds it open to read, sharing reads and writes and not delete: a copy over it and a read of it go
# through, and no delete of it can. The handle is one that an oplock can be asked on.
function Open-WtHold {
  param([Parameter(Mandatory)][string]$Path)
  if (-not ('WtGpu.Hold' -as [type])) {
    Add-Type -Namespace WtGpu -Name Hold -MemberDefinition ('[System.Runtime.InteropServices.DllImport("kernel32.dll", SetLastError = true, CharSet = System.Runtime.InteropServices.CharSet.Unicode)] public static extern Microsoft.Win32.SafeHandles.SafeFileHandle CreateFileW(string name, uint access, uint share, System.IntPtr security, uint disposition, uint flags, System.IntPtr template);' +
      '[System.Runtime.InteropServices.DllImport("kernel32.dll", SetLastError = true)] public static extern bool DeviceIoControl(Microsoft.Win32.SafeHandles.SafeFileHandle device, uint code, byte[] input, int inputSize, System.IntPtr output, int outputSize, System.IntPtr returned, System.IntPtr overlapped);')
  }
  # GENERIC_READ; FILE_SHARE_READ and FILE_SHARE_WRITE; CREATE_NEW; FILE_FLAG_OVERLAPPED.
  $handle = ('WtGpu.Hold' -as [type])::CreateFileW($Path, [uint32]'0x80000000', 3, [IntPtr]::Zero, 1, [uint32]'0x40000000', [IntPtr]::Zero)
  Assert-Wt (-not $handle.IsInvalid) 'The file to hold could not be made'
  return $handle
}

# FSCTL_REQUEST_OPLOCK on a held file. With -Flags 1 and -Level 3 it asks for a read and handle oplock: an open that
# the hold would refuse, a delete's among them, then waits, Done is set, and Output tells what that open asked for.
# With -Flags 2 and -Level 0 it answers such a break, and the open goes on. Taken is false when Windows gave no
# oplock. Output and Overlapped are Windows' until Done is set or the handle is closed.
function Request-WtOplock {
  param([Parameter(Mandatory)]$Handle, [Parameter(Mandatory)][uint32]$Level, [Parameter(Mandatory)][uint32]$Flags)
  $marshal = [Runtime.InteropServices.Marshal]
  $done = [Threading.ManualResetEvent]::new($false)
  $output = $marshal::AllocHGlobal(64)
  $overlapped = $marshal::AllocHGlobal(64)
  foreach ($i in 0..63) { $marshal::WriteByte($output, $i, 0); $marshal::WriteByte($overlapped, $i, 0) }
  # OVERLAPPED's hEvent, after two pointers and two 32-bit offsets.
  $marshal::WriteIntPtr($overlapped, 2 * [IntPtr]::Size + 8, $done.SafeWaitHandle.DangerousGetHandle())
  # REQUEST_OPLOCK_INPUT_BUFFER: its version and length, the level and the flags.
  $asks = [byte[]]@([BitConverter]::GetBytes([uint16]1) + [BitConverter]::GetBytes([uint16]12) + [BitConverter]::GetBytes($Level) + [BitConverter]::GetBytes($Flags))
  $now = ('WtGpu.Hold' -as [type])::DeviceIoControl($Handle, [uint32]0x00090240, $asks, $asks.Length, $output, 24, [IntPtr]::Zero, $overlapped)
  # 997 is ERROR_IO_PENDING: the oplock is held, and Done is set at its break.
  $taken = $now -or $marshal::GetLastPInvokeError() -eq 997
  return [pscustomobject]@{ Taken = $taken; Done = $done; Output = $output; Overlapped = $overlapped }
}

# Runs the script and asserts its exit code, its last line whole and its stderr, empty unless given. Returns the run.
function Assert-WtGpuRun {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string[]]$Arguments, [Parameter(Mandatory)][int]$Exit, [Parameter(Mandatory)][string]$Last, [string]$Stderr = '')
  $r = Invoke-WtGpu -Case $Case -Arguments $Arguments
  $lines = @(Get-WtLines -Text $r.Stdout)
  $got = if ($lines.Count -gt 0) { $lines[-1] } else { '' }
  Assert-Wt ($r.ExitCode -eq $Exit -and $got -ceq $Last) ("Expected exit {0} and the last line '{1}'. {2}" -f $Exit, $Last, (Format-WtRun $r))
  Assert-WtEqual $r.Stderr.Trim() $Stderr 'stderr'
  return $r
}

function Get-WtRecord {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$Name)
  $p = Join-Path $Case.Dir $Name
  if (-not (Test-Path -LiteralPath $p)) { return @() }
  return @(Get-WtLines -Text (Read-WtText -Path $p) | ForEach-Object { $_.Trim() })
}

function Get-WtGpuLog { param([Parameter(Mandatory)]$Case) return @(Get-WtRecord -Case $Case -Name 'state\gpu.log') }
function Get-WtDownloads { param([Parameter(Mandatory)]$Case) return @(Get-WtGpuLog -Case $Case | Where-Object { $_ -match ' Download, try ' }).Count }

# The state folder's files, by a hash each, and the last write of the restart's marker, which is what the script
# reads of it. A lock file that is held cannot be read, so a case takes this while none is.
function Get-WtGpuState {
  param([Parameter(Mandatory)]$Case)
  $marker = Get-Item -LiteralPath (Join-Path $Case.State 'gpu-restart') -Force -ErrorAction SilentlyContinue
  $written = if ($null -eq $marker) { 'none' } else { [string]$marker.LastWriteTimeUtc.Ticks }
  return (Get-WtSnapshot -Path $Case.State) + "`ngpu-restart written " + $written
}

# A program whose own file is in the case's gpu-work, as an installer that outlived its script: a copy of cmd.exe
# that waits for a line on its stdin, so it also ends when this process does.
function Start-WtLeftSetup {
  param([Parameter(Mandatory)]$Case)
  $exe = Join-Path $Case.State 'gpu-work\x\left-setup.exe'
  [void](New-WtFolder -TestHome $testHome -Path (Split-Path -Parent $exe))
  Copy-Item -LiteralPath (Join-Path $env:SystemRoot 'System32\cmd.exe') -Destination (Assert-ConformancePath -ConformanceHome $testHome -Path $exe)
  $psi = [Diagnostics.ProcessStartInfo]::new($exe)
  foreach ($a in @('/d', '/c', 'set /p WAIT=')) { $psi.ArgumentList.Add($a) }
  $psi.WorkingDirectory = $testHome.UserProfile
  $psi.UseShellExecute = $false
  $psi.CreateNoWindow = $true
  $psi.RedirectStandardInput = $true
  $psi.RedirectStandardOutput = $true
  return [Diagnostics.Process]::Start($psi)
}

function Stop-WtLeftSetup {
  param([Parameter(Mandatory)][Diagnostics.Process]$Process)
  $Process.StandardInput.Close()
  if (-not $Process.WaitForExit(10000)) { $Process.Kill(); [void]$Process.WaitForExit(10000) }
}

# The setup never ran, and gpu-work is not there.
function Assert-WtNoSetup {
  param([Parameter(Mandatory)]$Case)
  Assert-WtEqual (@(Get-WtRecord -Case $Case -Name 'setup-calls.txt').Count) 0 'The setup program''s starts'
  Assert-WtNoWork -Case $Case
}

function Assert-WtNoWork {
  param([Parameter(Mandatory)]$Case)
  Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $Case.State 'gpu-work'))) 'gpu-work MUST be gone'
}

# The marker of a restart still needed: one Unix time of this run, or not there.
function Assert-WtMarker {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][bool]$Present)
  $t = Read-WtUnixLine -Path (Join-Path $Case.State 'gpu-restart')
  if (-not $Present) { Assert-Wt ($null -eq $t) 'gpu-restart MUST NOT be there'; return }
  Assert-Wt ($null -ne $t) 'gpu-restart MUST be written'
  Assert-Wt ([math]::Abs($t - (Get-WtUnixNow)) -lt 300) 'gpu-restart MUST hold the time as Unix seconds'
}

try {
  Assert-WtScriptExists -Path $scriptPath
  $realBefore = Get-WtRealMark

  # The package, made once: the setup program at the top beside its files, as the real one unpacks.
  $src = New-WtFolder -TestHome $testHome -Path (Join-Path $testHome.Root 'package-src')
  Write-WtText -TestHome $testHome -Path (Join-Path $src 'setup-standin.cmd') -Text $setupCmd
  Write-WtText -TestHome $testHome -Path (Join-Path $src 'setup.cfg') -Text 'stand-in'
  Write-WtText -TestHome $testHome -Path (Join-Path $src 'Display.Driver\driver.inf') -Text 'stand-in'
  $script:WtPackage = Assert-ConformancePath -ConformanceHome $testHome -Path (Join-Path $testHome.Root 'package.tar')
  & $tarExe -cf $script:WtPackage -C $src setup-standin.cmd setup.cfg Display.Driver
  Assert-Wt ($LASTEXITCODE -eq 0) 'The test''s own package could not be made'
  $script:WtPackageHash = (Get-FileHash -LiteralPath $script:WtPackage -Algorithm SHA256).Hash.ToLowerInvariant()

  # --- -Check -------------------------------------------------------------------------------------------------
  Test-WtGpuCase 'Check: No NVIDIA device and none asked passes, in one line' {
    $r = Assert-WtGpuRun -Case (New-WtGpu -Devices @()) -Arguments @('-Check') -Exit 0 -Last 'GPU check: passed; this host has no NVIDIA device'
    Assert-WtEqual (@(Get-WtLines -Text $r.Stdout).Count) 1 'stdout''s lines'
  }
  Test-WtGpuCase 'Check: No NVIDIA device, another maker''s there, and an L4 asked fails and says so' {
    [void](Assert-WtGpuRun -Case (New-WtGpu -Devices @($amdDevice)) -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last 'GPU check: failed; this host has no NVIDIA device, and an NVIDIA L4 was asked')
  }
  Test-WtGpuCase 'Check: An NVIDIA device with no driver fails, whether nvidia-smi''s path holds nothing or none is given' {
    [void](Assert-WtGpuRun -Case (New-WtGpu) -Arguments @('-Check') -Exit 10 -Last 'GPU check: failed; the NVIDIA driver is not installed')
    [void](Assert-WtGpuRun -Case (New-WtGpu -Change @{ smi = $null }) -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last 'GPU check: failed; the NVIDIA driver is not installed')
  }
  Test-WtGpuCase 'Check: The asked L4, licensed, passes, and nvidia-smi is given -q -x once' {
    $c = New-WtGpu -Smi (Get-WtSmiXml)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Check', '-Gpu', 'l4') -Exit 0 -Last ('GPU check: passed; ' + $worksText))
    Assert-WtEqual ((Get-WtRecord -Case $c -Name 'smi-calls.txt') -join '|') '[-q -x]' 'nvidia-smi''s calls'
  }
  Test-WtGpuCase 'Check: Any licensed GPU passes when none was asked' {
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -Name 'NVIDIA A10G')))) -Arguments @('-Check') -Exit 0 -Last ('GPU check: passed; NVIDIA A10G, driver 621.40, licensed as ' + $vws))
  }
  Test-WtGpuCase 'Check: The model is trimmed and read in any case, and an L40S passes for l40s' {
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -Name 'NVIDIA L40S')))) -Arguments @('-check', '-GPU', ' L40S ') -Exit 0 -Last ('GPU check: passed; NVIDIA L40S, driver 621.40, licensed as ' + $vws))
  }
  Test-WtGpuCase 'Check [W-PREFIX]: An L40S does not pass for l4' {
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -Name 'NVIDIA L40S')))) -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last 'GPU check: failed; nvidia-smi lists NVIDIA L40S and not the asked NVIDIA L4')
  }
  Test-WtGpuCase 'Check: An L4 does not pass for l40s' {
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml)) -Arguments @('-Check', '-Gpu', 'l40s') -Exit 10 -Last 'GPU check: failed; nvidia-smi lists NVIDIA L4 and not the asked NVIDIA L40S')
  }
  Test-WtGpuCase 'Check [W-UNLICENSED]: An Unlicensed GPU fails' {
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -License 'Unlicensed (Unrestricted)')))) -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last 'GPU check: failed; the license of the NVIDIA L4 reads Unlicensed (Unrestricted)')
  }
  Test-WtGpuCase 'Check: A license in another case, an empty one and one not given each fail' {
    foreach ($pair in @(@('licensed', 'licensed'), @('', 'nothing'), @($null, 'nothing'))) {
      [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -License $pair[0])))) -Arguments @('-Check') -Exit 10 -Last ('GPU check: failed; the license of the NVIDIA L4 reads ' + $pair[1]))
    }
  }
  Test-WtGpuCase 'Check: Of two GPUs, the license read is the asked one''s own' {
    $two = Get-WtSmiXml -Gpus @((Get-WtGpuXml -Name 'NVIDIA L40S'), (Get-WtGpuXml -License 'Unlicensed'))
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi $two) -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last 'GPU check: failed; the license of the NVIDIA L4 reads Unlicensed')
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi $two) -Arguments @('-Check', '-Gpu', 'l40s') -Exit 0 -Last ('GPU check: passed; NVIDIA L40S, driver 621.40, licensed as ' + $vws))
  }
  Test-WtGpuCase 'Check: A driver at another version than the pin passes, and the line names both' {
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Version '610.00')) -Arguments @('-Check', '-Gpu', 'l4') -Exit 0 -Last ('GPU check: passed; NVIDIA L4, driver 610.00 (the pin is 621.40), licensed as ' + $vws))
  }
  Test-WtGpuCase 'Check [W-PRODUCT]: A GPU licensed as any product but the workstation''s, or as none, fails, and the line names it' {
    # Another product, none given, an empty one, the right one in another case and one that only starts as it does.
    foreach ($pair in @(@($apps, $apps), @($null, 'nothing'), @('', 'nothing'), @($vws.ToUpperInvariant(), $vws.ToUpperInvariant()), @(($vws + ' Lite'), ($vws + ' Lite')))) {
      [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -Product $pair[0])))) -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last ('GPU check: failed; the NVIDIA L4 is licensed as ' + $pair[1] + ', not ' + $vws))
    }
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -Product $apps)))) -Arguments @('-Check') -Exit 10 -Last ('GPU check: failed; the NVIDIA L4 is licensed as ' + $apps + ', not ' + $vws))
  }
  Test-WtGpuCase 'Check [W-ONE-OF-TWO]: Of two GPUs of the asked model, one licensed as the workstation is enough, and its status and product are one GPU''s' {
    $other = Get-WtGpuXml -Product $apps
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Gpus @($other, (Get-WtGpuXml)))) -Arguments @('-Check', '-Gpu', 'l4') -Exit 0 -Last ('GPU check: passed; ' + $worksText))
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Gpus @($other, (Get-WtGpuXml -License 'Unlicensed')))) -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last ('GPU check: failed; the NVIDIA L4 is licensed as ' + $apps + ', not ' + $vws))
  }
  Test-WtGpuCase 'Check: nvidia-smi exiting 9 or 6 fails with its number, whatever it printed' {
    foreach ($row in @(@($smiNoDriver, 9), @($smiNoDevice, 6), @((Get-WtSmiXml), 9))) {
      [void](Assert-WtGpuRun -Case (New-WtGpu -Smi $row[0] -SmiExit $row[1]) -Arguments @('-Check') -Exit 10 -Last ('GPU check: failed; nvidia-smi exited ' + $row[1]))
    }
  }
  Test-WtGpuCase 'Check: An answer that is no XML, another document or empty cannot be read' {
    foreach ($bad in @('No devices were found', '<other><gpu/></other>', '')) {
      [void](Assert-WtGpuRun -Case (New-WtGpu -Smi $bad) -Arguments @('-Check') -Exit 10 -Last 'GPU check: failed; nvidia-smi''s answer could not be read')
    }
  }
  Test-WtGpuCase 'Check: An answer that lists no GPU fails, and names the asked one' {
    $none = '<?xml version="1.0" ?><nvidia_smi_log><driver_version>621.40</driver_version></nvidia_smi_log>'
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi $none) -Arguments @('-Check') -Exit 10 -Last 'GPU check: failed; nvidia-smi lists no GPU')
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi $none) -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last 'GPU check: failed; nvidia-smi lists no GPU, and an NVIDIA L4 was asked')
  }
  Test-WtGpuCase 'Check [W-DTD]: The answer''s DOCTYPE is not fetched' {
    # A DTD that cannot be parsed, by an address that can be opened: a reader that fetched it would fail.
    $dtd = Join-Path (New-WtCase -TestHome $testHome) 'planted.dtd'
    Write-WtText -TestHome $testHome -Path $dtd -Text '<!ELEMENT broken'
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Dtd ([Uri]::new($dtd)).AbsoluteUri)) -Arguments @('-Check') -Exit 0 -Last ('GPU check: passed; ' + $worksText))
  }
  Test-WtGpuCase 'Check: A long answer beside a long stderr is read whole' {
    $long = (Get-WtSmiXml) -replace '</nvidia_smi_log>', ('<pad>' + ('x' * 400000) + '</pad></nvidia_smi_log>')
    $c = New-WtGpu -Smi $long
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Smi 'noise.txt') -Text (("noise`r`n") * 40000)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Check') -Exit 0 -Last ('GPU check: passed; ' + $worksText))
  }
  Test-WtGpuCase 'Check [W-CHILDREN]: An nvidia-smi that never answers is stopped with its children, and fails' {
    $c = New-WtGpu -Smi (Get-WtSmiXml)
    # A number no other case has, which its ping carries on its command line.
    $token = [string](Get-Random -Minimum 100000000 -Maximum 999999999)
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Smi 'hang.txt') -Text ($token + "`r`n")
    $clock = [Diagnostics.Stopwatch]::StartNew()
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Check') -Exit 10 -Last 'GPU check: failed; nvidia-smi gave no answer in 20 seconds')
    Assert-Wt ($clock.Elapsed.TotalSeconds -lt 80) 'The run MUST end soon after its limit, not when nvidia-smi does'
    $left = @(Get-WtProcesses -Name 'cmd.exe' -Holding $c.Smi) + @(Get-WtProcesses -Name 'PING.EXE' -Holding $token)
    foreach ($process in $left) { Stop-WtProcess -Record $process }
    Assert-WtEqual $left.Count 0 'The stand-in''s processes still running'
  }
  Test-WtGpuCase 'Check [W-CHECK-MARKER]: While a restart that an install asked for in this boot is still to come it fails, whatever nvidia-smi says, and asks it nothing' {
    $due = 'GPU check: failed; a restart is still needed, which an install in this boot asked for'
    $c = New-WtGpu -Installs (Get-WtSmiXml) -SetupExit 1
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 3010 -Last 'GPU install: restart needed; NVIDIA''s setup exited 1, which asks for a restart')
    $before = Get-WtGpuState -Case $c
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last $due)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Check') -Exit 10 -Last $due)
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'smi-calls.txt').Count) 0 'nvidia-smi''s calls'
    Assert-WtEqual (Get-WtGpuState -Case $c) $before 'The state folder'
    # The same host after its restart.
    $c.Facts['boot'] = (Get-WtUnixNow) + 60
    Write-WtJson -TestHome $testHome -Path $c.FactsPath -Object $c.Facts
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Check', '-Gpu', 'l4') -Exit 0 -Last ('GPU check: passed; ' + $worksText))
    Assert-WtEqual (Get-WtGpuState -Case $c) $before 'The state folder, the marker of the last boot in it'
  }
  Test-WtGpuCase 'Check: A host with no NVIDIA device answers so, whatever the marker of a restart says' {
    $c = New-WtGpu -Devices @()
    Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-restart') -Text "$(Get-WtUnixNow)`n"
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Check') -Exit 0 -Last 'GPU check: passed; this host has no NVIDIA device')
  }
  Test-WtGpuCase 'Check [W-MODE]: Started from error mode 0, it starts nvidia-smi with 0x8001 in the mode' {
    $c = New-WtGpu -Smi (Get-WtSmiXml)
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Smi 'mode.ps1') -Text ("Add-Type -Namespace WtGpu -Name ErrorMode -MemberDefinition '[System.Runtime.InteropServices.DllImport(`"kernel32.dll`")] public static extern uint GetErrorMode();'`r`n" +
      "[IO.File]::WriteAllText((Join-Path `$env:WT_GPU_CASE 'mode.txt'), [string][WtGpu.ErrorMode]::GetErrorMode())`r`n")
    # Every program this run starts is a real one, so mode 0 can raise nothing.
    $kernel = Get-WtErrorModeType
    $mode = $kernel::GetErrorMode()
    try {
      [void]$kernel::SetErrorMode(0)
      # Reading the mode takes the stand-in a PowerShell of its own. The harness's environment keeps it from
      # waiting for this run's (#0635), so one that gives no answer in time is a failure, and is not made again.
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Check') -Exit 0 -Last ('GPU check: passed; ' + $worksText))
    } finally {
      [void]$kernel::SetErrorMode($mode)
    }
    $read = [uint32]((Get-WtRecord -Case $c -Name 'mode.txt') -join '')
    Assert-Wt (($read -band 0x8001) -eq 0x8001) ('nvidia-smi''s error mode MUST hold 0x8001: 0x{0:X4}' -f $read)
  }
  Test-WtGpuCase 'Check: An nvidia-smi.exe that is no program could not be run, and no dialog holds the check' {
    $c = New-WtGpu
    $bad = Join-Path $c.Smi 'nvidia-smi.exe'
    Write-WtText -TestHome $testHome -Path $bad -Text 'This is no program.'
    $c.Facts['smi'] = $bad
    Write-WtJson -TestHome $testHome -Path $c.FactsPath -Object $c.Facts
    # MUST hold before the start: see the header.
    $kernel = Get-WtErrorModeType
    $mode = $kernel::GetErrorMode()
    try {
      [void]$kernel::SetErrorMode($mode -bor 0x8001)
      Assert-Wt (($kernel::GetErrorMode() -band 0x8001) -eq 0x8001) 'Not run: this process''s error mode lacks 0x8001'
      $r = Invoke-WtGpu -Case $c -Arguments @('-Check')
    } finally {
      [void]$kernel::SetErrorMode($mode)
    }
    $lines = @(Get-WtLines -Text $r.Stdout)
    Assert-Wt ($r.ExitCode -eq 10 -and $lines.Count -eq 1 -and $lines[0] -cmatch '^GPU check: failed; nvidia-smi could not be run: \S') ('The answer. ' + (Format-WtRun $r))
    Assert-WtEqual $r.Stderr.Trim() '' 'stderr'
  }
  Test-WtGpuCase 'Check [W-CHECK-LOCK]: While another process holds the install''s lock it fails, whatever the driver answers, and asks nvidia-smi nothing' {
    $running = 'GPU check: failed; an install is still running on this host'
    $c = New-WtGpu -Smi (Get-WtSmiXml)
    $none = New-WtGpu -Devices @()
    $due = New-WtGpu -Smi (Get-WtSmiXml)
    Write-WtText -TestHome $testHome -Path (Join-Path $due.State 'gpu-restart') -Text "$(Get-WtUnixNow)`n"
    $held = @(foreach ($case in @($c, $none, $due)) {
      $lock = Join-Path $case.State 'gpu-install.lock'
      Write-WtText -TestHome $testHome -Path $lock -Text ''
      [pscustomobject]@{ Case = $case; Before = (Get-WtGpuState -Case $case); File = [IO.File]::Open($lock, 'Open', 'ReadWrite', 'None') }
    })
    try {
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last $running)
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Check') -Exit 10 -Last $running)
      Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'smi-calls.txt').Count) 0 'nvidia-smi''s calls'
      # What is answered before it.
      [void](Assert-WtGpuRun -Case $none -Arguments @('-Check') -Exit 0 -Last 'GPU check: passed; this host has no NVIDIA device')
      [void](Assert-WtGpuRun -Case $due -Arguments @('-Check') -Exit 10 -Last 'GPU check: failed; a restart is still needed, which an install in this boot asked for')
    } finally {
      foreach ($one in $held) { $one.File.Dispose() }
    }
    foreach ($one in $held) { Assert-WtEqual (Get-WtGpuState -Case $one.Case) $one.Before 'The state folder' }
    # The file an ended install left, open in another check, blocks nothing.
    $other = [IO.File]::Open((Join-Path $c.State 'gpu-install.lock'), 'Open', 'Read', 'ReadWrite, Delete')
    try { [void](Assert-WtGpuRun -Case $c -Arguments @('-Check') -Exit 0 -Last ('GPU check: passed; ' + $worksText)) } finally { $other.Dispose() }
    Assert-WtEqual (Get-WtGpuState -Case $c) $held[0].Before 'The state folder, after a check that passed'
  }
  Test-WtGpuCase 'Check [W-CHECK-RUNNING]: While a program runs from gpu-work it fails, whatever the driver answers, and deletes nothing; once that has ended it passes' {
    $c = New-WtGpu -Smi (Get-WtSmiXml)
    $running = Start-WtLeftSetup -Case $c
    try {
      $before = Get-WtGpuState -Case $c
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last 'GPU check: failed; an install is still running on this host')
      Assert-Wt (-not $running.HasExited) 'The program MUST be left running'
      Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'smi-calls.txt').Count) 0 'nvidia-smi''s calls'
    } finally {
      Stop-WtLeftSetup -Process $running
    }
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Check', '-Gpu', 'l4') -Exit 0 -Last ('GPU check: passed; ' + $worksText))
    Assert-WtEqual (Get-WtGpuState -Case $c) $before 'The state folder, gpu-work in it'
  }
  Test-WtGpuCase 'Check [W-CHECK-WRITES]: It changes nothing, passed or failed: no state folder made, and one that is there left as it was' {
    $c = New-WtGpu -Smi (Get-WtSmiXml) -NoState
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Check') -Exit 0 -Last ('GPU check: passed; ' + $worksText))
    Assert-Wt (-not (Test-Path -LiteralPath $c.State)) 'A check MUST NOT make the state folder'
    foreach ($row in @(@('Licensed', 0, ('passed; ' + $worksText)), @('Unlicensed', 10, 'failed; the license of the NVIDIA L4 reads Unlicensed'))) {
      $c = New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -License $row[0])))
      Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-restart') -Text "1`n" -WrittenUnix ($bootUnix - 60)
      Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-work\left') -Text 'x'
      $before = Get-WtGpuState -Case $c
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Check') -Exit $row[1] -Last ('GPU check: ' + $row[2]))
      Assert-WtEqual (Get-WtGpuState -Case $c) $before 'The state folder'
    }
  }

  # --- -Install: what needs no install ----------------------------------------------------------------------------
  Test-WtGpuCase 'Install: No NVIDIA device and none asked is done, with nothing installed' {
    $c = New-WtGpu -Devices @()
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 0 -Last 'GPU install: done; this host has no NVIDIA device, so nothing was installed')
    Assert-WtNoSetup -Case $c
  }
  Test-WtGpuCase 'Install: No NVIDIA device and an L4 asked fails, with nothing installed' {
    $c = New-WtGpu -Devices @()
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 1 -Last 'GPU install: failed; this host has no NVIDIA device, and an NVIDIA L4 was asked')
    Assert-WtNoSetup -Case $c
    Assert-WtMarker -Case $c -Present $false
  }
  Test-WtGpuCase 'Install [W-DOWNLOAD]: A driver that works already is done with nothing changed and no download' {
    $c = New-WtGpu -Smi (Get-WtSmiXml)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last ('GPU install: done; ' + $worksText + '; nothing was changed'))
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
    Assert-WtNoSetup -Case $c
    Assert-WtEqual ((Get-WtNames -Path $c.State) -join ',') 'gpu-install.lock,gpu.log' 'The state folder'
  }
  Test-WtGpuCase 'Install: A driver that works at another version than the pin is kept, with no room on C: at all, and the line names both' {
    $c = New-WtGpu -Smi (Get-WtSmiXml -Version '610.00') -Free 0
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 0 -Last ('GPU install: done; NVIDIA L4, driver 610.00 (the pin is 621.40), licensed as ' + $vws + '; nothing was changed'))
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
  }
  Test-WtGpuCase 'Install: A license that is not ready yet is asked for again, and then nothing is downloaded' {
    $c = New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -License 'Unlicensed'))) -SmiNext (Get-WtSmiXml)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last ('GPU install: done; ' + $worksText + '; nothing was changed'))
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'smi-calls.txt').Count) 2 'nvidia-smi''s calls'
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
  }
  Test-WtGpuCase 'Install [W-PRODUCT-BEFORE]: A working driver licensed as another product is asked again, and once it is the workstation''s nothing is downloaded' {
    $c = New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -Product $apps))) -SmiNext (Get-WtSmiXml) -Installs (Get-WtSmiXml)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last ('GPU install: done; ' + $worksText + '; nothing was changed'))
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'smi-calls.txt').Count) 2 'nvidia-smi''s calls'
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
    Assert-WtNoSetup -Case $c
  }

  Test-WtGpuCase 'Install [W-ONE-ASK]: A first answer slower than the whole wait is still asked for again' {
    $c = New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -License 'Unlicensed'))) -SmiNext (Get-WtSmiXml)
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Smi 'slow.txt') -Text 'x'
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last ('GPU install: done; ' + $worksText + '; nothing was changed'))
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'smi-calls.txt').Count) 2 'nvidia-smi''s calls'
  }
  Test-WtGpuCase 'Install [W-ONE-BAD]: An nvidia-smi that exits 6 once, lists no GPU once or gives an unreadable answer once, and then works, is done with nothing changed and no download' {
    $done = 'GPU install: done; ' + $worksText + '; nothing was changed'
    $exits = New-WtGpu -Smi (Get-WtSmiXml) -Installs (Get-WtSmiXml)
    Write-WtText -TestHome $testHome -Path (Join-Path $exits.Smi 'once.txt') -Text "6`r`n"
    foreach ($c in @($exits, (New-WtGpu -Smi (Get-WtSmiXml -Gpus @()) -SmiNext (Get-WtSmiXml) -Installs (Get-WtSmiXml)), (New-WtGpu -Smi 'Not ready' -SmiNext (Get-WtSmiXml) -Installs (Get-WtSmiXml)))) {
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last $done)
      Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'smi-calls.txt').Count) 2 'nvidia-smi''s calls'
      Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
      Assert-WtNoSetup -Case $c
    }
  }
  Test-WtGpuCase 'Install [W-ONE-HANG]: An nvidia-smi that gives no answer once, and then works, is done with nothing changed and no download' {
    $c = New-WtGpu -Smi (Get-WtSmiXml) -Installs (Get-WtSmiXml)
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Smi 'hang-once.txt') -Text 'x'
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last ('GPU install: done; ' + $worksText + '; nothing was changed'))
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'smi-calls.txt').Count) 2 'nvidia-smi''s calls'
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
    Assert-WtNoSetup -Case $c
  }
  Test-WtGpuCase 'Install [W-STILL-BAD]: An nvidia-smi that goes on failing is installed over' {
    $c = New-WtGpu -Smi $smiNoDriver -SmiExit 9 -Installs (Get-WtSmiXml)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last ('GPU install: done; ' + $worksText))
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'setup-calls.txt').Count) 1 'The setup program''s starts'
  }
  Test-WtGpuCase 'Install [W-SETTLED]: The pinned driver with another model licensed fails with no download' {
    $c = New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -Name 'NVIDIA L40S'))) -Installs (Get-WtSmiXml)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 1 -Last 'GPU install: failed; nvidia-smi lists NVIDIA L40S and not the asked NVIDIA L4, and the driver is already the pinned 621.40, so nothing was downloaded')
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
    Assert-WtNoSetup -Case $c
    Assert-WtMarker -Case $c -Present $false
  }
  Test-WtGpuCase 'Install [W-SETTLED-PRODUCT]: Another model with an older driver, or with the pinned one and no license or another product''s, is installed over' {
    foreach ($now in @((Get-WtSmiXml -Version '610.00' -Gpus @((Get-WtGpuXml -Name 'NVIDIA L40S'))), (Get-WtSmiXml -Gpus @((Get-WtGpuXml -Name 'NVIDIA L40S' -License 'Unlicensed'))), (Get-WtSmiXml -Gpus @((Get-WtGpuXml -Name 'NVIDIA L40S' -Product $apps))))) {
      $c = New-WtGpu -Smi $now -Installs (Get-WtSmiXml)
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last ('GPU install: done; ' + $worksText))
      Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'setup-calls.txt').Count) 1 'The setup program''s starts'
    }
  }

  # --- -Install: the room, the download, the hash and the unpack --------------------------------------------------------
  Test-WtGpuCase 'Install [W-ROOM]: One byte under 8 GiB free on C: fails before any download, naming what it has and needs' {
    $c = New-WtGpu -Free (8 * $gib - 1) -Installs (Get-WtSmiXml)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 1 -Last 'GPU install: failed; C: has 7.9 GiB free, and the driver''s install needs 8 GiB; nothing was downloaded')
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
    Assert-WtNoSetup -Case $c
  }
  Test-WtGpuCase 'Install: A download that fails is tried 3 times, and then the install fails' {
    $c = New-WtGpu -Change @{ package = $null }
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 1 -Last 'GPU install: failed; the driver 621.40 could not be downloaded in 3 tries: the facts give a failed download')
    Assert-WtEqual (Get-WtDownloads -Case $c) 3 'Downloads'
    Assert-WtNoSetup -Case $c
    Assert-WtMarker -Case $c -Present $false
  }
  Test-WtGpuCase 'Install [W-HASH]: A package whose SHA-256 is not the pinned one is removed, and nothing of it was unpacked before that was known' {
    $pinned = '0' * 64
    # A watch on the state folder names each file made in it, those that are removed again too. The first run, with
    # the pinned hash, shows that the watch sees an unpack.
    foreach ($good in @($true, $false)) {
      $c = New-WtGpu -Installs (Get-WtSmiXml)
      if (-not $good) { $c.Facts['sha256'] = $pinned; Write-WtJson -TestHome $testHome -Path $c.FactsPath -Object $c.Facts }
      $watch = [IO.FileSystemWatcher]::new($c.State)
      $watch.IncludeSubdirectories = $true
      $source = 'WtGpuWatch' + $c.Dir
      Register-ObjectEvent -InputObject $watch -EventName Created -SourceIdentifier $source
      try {
        $watch.EnableRaisingEvents = $true
        if ($good) {
          [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 0 -Last ('GPU install: done; ' + $worksText))
        } else {
          [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 1 -Last ("GPU install: failed; the driver's package has SHA-256 {0}, not the pinned {1}; it was removed and nothing was installed" -f $script:WtPackageHash, $pinned))
        }
        Start-Sleep -Milliseconds 300
        $made = @(Get-Event -SourceIdentifier $source -ErrorAction SilentlyContinue | ForEach-Object { $_.SourceEventArgs.Name })
      } finally {
        Unregister-Event -SourceIdentifier $source
        Get-Event -SourceIdentifier $source -ErrorAction SilentlyContinue | Remove-Event
        $watch.Dispose()
      }
      Assert-Wt (@($made | Where-Object { $_ -clike 'gpu-work\*.exe' }).Count -eq 1) 'The watch MUST see the package come'
      $unpacked = @($made | Where-Object { $_ -clike 'gpu-work\x*' })
      if ($good) { Assert-Wt ($unpacked -ccontains 'gpu-work\x\setup-standin.cmd') 'The watch MUST see a good package unpacked' }
      else { Assert-WtEqual ($unpacked -join ',') '' 'What was unpacked of a package with another hash' }
    }
    Assert-WtEqual (Get-WtDownloads -Case $c) 1 'Downloads'
    Assert-WtNoSetup -Case $c
    # And one that is no archive: its hash is what fails it, never tar.
    $bad = Join-Path (New-WtCase -TestHome $testHome) 'bad.exe'
    Write-WtText -TestHome $testHome -Path $bad -Text 'no archive at all'
    $c = New-WtGpu -Change @{ package = $bad; sha256 = $pinned }
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 1 -Last ("GPU install: failed; the driver's package has SHA-256 {0}, not the pinned {1}; it was removed and nothing was installed" -f (Get-FileHash -LiteralPath $bad -Algorithm SHA256).Hash.ToLowerInvariant(), $pinned))
  }
  Test-WtGpuCase 'Install: A package with the pinned hash that is no archive fails at the unpack, with tar''s words in the answer and the log' {
    $bad = Join-Path (New-WtCase -TestHome $testHome) 'bad.exe'
    Write-WtText -TestHome $testHome -Path $bad -Text 'no archive at all'
    $says = ((@(& $tarExe -xf $bad -C (Split-Path -Parent $bad) 2>&1 | ForEach-Object { [string]$_ }) -join ' ') -replace '\s+', ' ').Trim()
    Assert-Wt ($says -ne '' -and $says.Length -lt 200) 'This Windows'' tar MUST say in one short line why it fails'
    $c = New-WtGpu -Change @{ package = $bad; sha256 = (Get-FileHash -LiteralPath $bad -Algorithm SHA256).Hash.ToLowerInvariant() }
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 1 -Last ('GPU install: failed; the driver''s package could not be unpacked: tar exited 1 (' + $says + '), and nothing was installed'))
    Assert-WtEqual (@(Get-WtGpuLog -Case $c | Where-Object { $_.EndsWith(' Tar said: ' + $says) }).Count) 1 'gpu.log''s line of tar''s words'
    Assert-WtNoSetup -Case $c
  }
  Test-WtGpuCase 'Install [W-PACKAGE-HELD]: A package that something holds for a moment is still deleted, and the answer is the hash''s' {
    $pinned = '0' * 64
    # As a scanner does: held from outside when the script wants it gone, and let go while it still tries. The first
    # nvidia-smi call, which comes before the download, waits while this case makes the package's file and holds it, so
    # the script copies the package over a file already held. An oplock then stops the first delete until this case
    # answers, which refuses that delete, and a second one stops the next delete until the hold is let go. So the
    # script's tries do not run out while this case waits. A stall of a second or more in this case just before it asks
    # for an oplock can still use them up: the case then fails, and never passes without the hold.
    $c = New-WtGpu -Smi 'Not ready' -Change @{ sha256 = $pinned }
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Smi 'mode.ps1') -Text ("[IO.File]::WriteAllText((Join-Path `$env:WT_GPU_CASE 'smi-waits.txt'), 'x')`r`n" +
      "`$clock = [Diagnostics.Stopwatch]::StartNew()`r`n" +
      "while (-not (Test-Path -LiteralPath (Join-Path `$env:WT_GPU_CASE 'package-held.txt')) -and `$clock.Elapsed.TotalSeconds -lt 15) { Start-Sleep -Milliseconds 20 }`r`n")
    $file = [regex]::Match((Read-WtText -Path $scriptPath), '(?m)^\$GpuDriverFile = ''([^'']+)''').Groups[1].Value
    Assert-Wt ($file -ne '') 'The script MUST set $GpuDriverFile'
    $package = Assert-ConformancePath -ConformanceHome $testHome -Path (Join-Path $c.State ('gpu-work\' + $file))
    $whole = [IO.FileInfo]::new($script:WtPackage).Length
    $held = $null
    $requests = [Collections.Generic.List[object]]::new()
    $access = 0
    $refused = $false
    $kept = $false
    $run = Start-WtGpu -Case $c -Arguments @('-Install')
    try {
      Wait-WtFile -Path (Join-Path $c.Dir 'smi-waits.txt')
      [void](New-WtFolder -TestHome $testHome -Path (Split-Path -Parent $package))
      $held = Open-WtHold -Path $package
      Write-WtText -TestHome $testHome -Path (Join-Path $c.Dir 'package-held.txt') -Text 'x'
      $clock = [Diagnostics.Stopwatch]::StartNew()
      while (-not $kept -and -not $run.Process.HasExited -and $clock.Elapsed.TotalSeconds -lt 120) {
        $asked = $null
        # The first oplock is asked once the copy is over, since the copy breaks one too: the file is then whole, and
        # opens for a reader that shares reads alone.
        try {
          if (-not $refused) {
            if ([IO.RandomAccess]::GetLength($held) -ne $whole) { throw [IO.IOException]::new('Not whole yet') }
            [IO.File]::Open($package, 'Open', 'Read', 'Read').Dispose()
          }
          $asked = Request-WtOplock -Handle $held -Level 3 -Flags 1
        } catch [IO.IOException] { }
        if ($null -eq $asked -or -not $asked.Taken) { Start-Sleep -Milliseconds 2; continue }
        $requests.Add($asked)
        while (-not $asked.Done.WaitOne(20) -and -not $run.Process.HasExited -and $clock.Elapsed.TotalSeconds -lt 120) { }
        if (-not $asked.Done.WaitOne(0)) { break }
        if ($refused) {
          # The next delete waits now, and goes through once the hold is let go.
          $kept = Test-Path -LiteralPath $package
          break
        }
        # What the open that met the hold asked for. DELETE is 0x10000 and FILE_WRITE_DATA is 2, so it was a delete's
        # and not a write's. The answer keeps the hold, so that open is refused; one that was no delete's is passed over.
        $access = [Runtime.InteropServices.Marshal]::ReadInt32($asked.Output, 16)
        $refused = ($access -band 0x10000) -ne 0 -and ($access -band 2) -eq 0
        $requests.Add((Request-WtOplock -Handle $held -Level 0 -Flags 2))
      }
    } finally {
      if ($null -ne $held) { $held.Dispose() }
      foreach ($one in $requests) {
        if ($one.Done.WaitOne(5000)) {
          [Runtime.InteropServices.Marshal]::FreeHGlobal($one.Output)
          [Runtime.InteropServices.Marshal]::FreeHGlobal($one.Overlapped)
          $one.Done.Dispose()
        }
      }
      # The process this case started, alone: what it starts here ends by itself.
      if (-not $run.Process.WaitForExit(120000)) { $run.Process.Kill() }
    }
    Assert-WtEqual (@(Get-WtLines -Text $run.Out.Result)[-1]) ("GPU install: failed; the driver's package has SHA-256 {0}, not the pinned {1}; it was removed and nothing was installed" -f $script:WtPackageHash, $pinned) 'The last line'
    Assert-WtEqual $run.Process.ExitCode 1 'The exit code'
    Assert-WtEqual $run.Err.Result.Trim() '' 'stderr'
    Assert-Wt $refused ('A delete MUST have asked for the package while it was held. The access asked for: 0x{0:X8}' -f $access)
    Assert-Wt $kept 'The package MUST still be there when the script tries again, after the delete that met the hold'
    Assert-WtNoSetup -Case $c
  }
  Test-WtGpuCase 'Install: A package with no setup program in it fails, naming the program' {
    $c = New-WtGpu -Change @{ setup = 'other.cmd' }
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 1 -Last 'GPU install: failed; the driver''s package holds no other.cmd, and nothing was installed')
    Assert-WtNoSetup -Case $c
  }

  # --- -Install: the setup and its answers -------------------------------------------------------------------------------
  Test-WtGpuCase 'Install: With exactly 8 GiB free, the setup is run once with its three arguments in its own unpacked folder, and the driver then works' {
    $c = New-WtGpu -Free (8 * $gib) -Installs (Get-WtSmiXml)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last ('GPU install: done; ' + $worksText))
    Assert-WtEqual ((Get-WtRecord -Case $c -Name 'setup-calls.txt') -join '|') '[-s -noreboot -noeula]' 'The setup program''s calls'
    Assert-Wt ([string]::Equals(@(Get-WtRecord -Case $c -Name 'setup-folder.txt')[0], (Join-Path $c.State 'gpu-work\x'), [StringComparison]::OrdinalIgnoreCase)) 'The setup MUST run in gpu-work\x'
    Assert-WtEqual ((Get-WtRecord -Case $c -Name 'setup-work.txt') -join ',') 'x' 'gpu-work while the setup runs (the package MUST be deleted)'
    Assert-WtNoWork -Case $c
    Assert-WtMarker -Case $c -Present $false
    $log = @(Get-WtGpuLog -Case $c)
    Assert-Wt (@($log | Where-Object { $_ -notmatch '^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ [A-Z]' }).Count -eq 0) 'Each line of gpu.log MUST start with the time in UTC'
    Assert-Wt ($log[-1].EndsWith('GPU install: done; ' + $worksText)) 'gpu.log MUST end with the answer'
  }
  Test-WtGpuCase 'Install: After a setup that exits 0, a license that comes a moment later is waited for' {
    $c = New-WtGpu -Installs (Get-WtSmiXml -Gpus @((Get-WtGpuXml -License 'Unlicensed'))) -InstallsNext (Get-WtSmiXml)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last ('GPU install: done; ' + $worksText))
    Assert-WtNoWork -Case $c
  }
  Test-WtGpuCase 'Install [W-PRODUCT-AFTER]: After a setup that exits 0, a GPU licensed as another product first is waited for' {
    $c = New-WtGpu -Installs (Get-WtSmiXml -Gpus @((Get-WtGpuXml -Product $apps))) -InstallsNext (Get-WtSmiXml)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last ('GPU install: done; ' + $worksText))
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'smi-calls.txt').Count) 2 'nvidia-smi''s calls'
    Assert-WtNoWork -Case $c
    Assert-WtMarker -Case $c -Present $false
  }
  Test-WtGpuCase 'Install [W-3010] [W-PRODUCT-NEVER]: After a setup that exits 0, a GPU that stays licensed as another product needs a restart, and the marker is written' {
    $c = New-WtGpu -Installs (Get-WtSmiXml -Gpus @((Get-WtGpuXml -Product $apps)))
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 3010 -Last ('GPU install: restart needed; the setup finished, and the NVIDIA L4 is licensed as ' + $apps + ', not ' + $vws))
    Assert-WtNoWork -Case $c
    Assert-WtMarker -Case $c -Present $true
  }
  Test-WtGpuCase 'Install: After a setup that exits 0, another model than the asked one is a failure and asks for no restart' {
    $c = New-WtGpu -Installs (Get-WtSmiXml -Gpus @((Get-WtGpuXml -Name 'NVIDIA L40S')))
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 1 -Last 'GPU install: failed; the setup finished, and nvidia-smi lists NVIDIA L40S and not the asked NVIDIA L4')
    Assert-WtNoWork -Case $c
    Assert-WtMarker -Case $c -Present $false
  }
  Test-WtGpuCase 'Install [W-3010]: After a setup that exits 0, a license that never comes needs a restart, exit 3010, and the marker is written' {
    $c = New-WtGpu -Installs (Get-WtSmiXml -Gpus @((Get-WtGpuXml -License 'Unlicensed')))
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 3010 -Last 'GPU install: restart needed; the setup finished, and the license of the NVIDIA L4 reads Unlicensed')
    Assert-WtNoWork -Case $c
    Assert-WtMarker -Case $c -Present $true
  }
  Test-WtGpuCase 'Install [W-3010]: After a setup that exits 0, an nvidia-smi that is not there yet needs a restart' {
    $c = New-WtGpu
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 3010 -Last 'GPU install: restart needed; the setup finished, and the NVIDIA driver is not installed')
    Assert-WtMarker -Case $c -Present $true
  }
  Test-WtGpuCase 'Install [W-3010]: A setup that exits 1 needs a restart, even with a driver that answers' {
    $c = New-WtGpu -Installs (Get-WtSmiXml) -SetupExit 1
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 3010 -Last 'GPU install: restart needed; NVIDIA''s setup exited 1, which asks for a restart')
    Assert-WtNoWork -Case $c
    Assert-WtMarker -Case $c -Present $true
  }
  Test-WtGpuCase 'Install: Any other exit of the setup is a failure, with its number in decimal and hex' {
    foreach ($pair in @(@(-522190748, '-522190748 (0xE0E00064)'), @(2, '2 (0x00000002)'))) {
      $c = New-WtGpu -Installs (Get-WtSmiXml) -SetupExit $pair[0]
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 1 -Last ('GPU install: failed; NVIDIA''s setup exited ' + $pair[1]))
      Assert-WtNoWork -Case $c
      Assert-WtMarker -Case $c -Present $false
    }
  }

  Test-WtGpuCase 'Install [W-SHELL]: A program the setup leaves running neither holds the script nor writes after its answer' {
    $c = New-WtGpu -Installs (Get-WtSmiXml)
    # It writes only once the answer is in gpu.log and a second more has gone by, and gives up after 2 minutes.
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Dir 'child.cmd') -Text ("@echo off`r`n" +
      "for /l %%i in (1,1,120) do (`r`n" +
      "  findstr /c:`"GPU install: `" `"%WT_GPU_CASE%\state\gpu.log`" >nul && goto say`r`n" +
      "  ping -n 2 127.0.0.1 >nul`r`n" +
      ")`r`n" +
      ":say`r`n" +
      "ping -n 3 127.0.0.1 >nul`r`n" +
      "echo A line written late`r`n" +
      ">`"%WT_GPU_CASE%\child-done.txt`" echo done`r`n")
    try {
      $r = Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 0 -Last ('GPU install: done; ' + $worksText)
      Wait-WtFile -Path (Join-Path $c.Dir 'child-done.txt')
      $done = (Get-Item -LiteralPath (Join-Path $c.Dir 'child-done.txt')).CreationTimeUtc.ToFileTimeUtc()
      Assert-Wt ($r.ExitTimeUtc -lt $done) 'The script MUST NOT wait for what the setup left running'
      Assert-Wt (-not $r.Stdout.Contains('A line written late')) 'What the setup left running MUST NOT write to the script''s stdout'
      Assert-WtNoWork -Case $c
    } finally {
      # Its own processes alone, by the case's folder on their command lines: none is left. Their children, a ping
      # and a findstr, are not ended here: each ends by itself within seconds.
      $clock = [Diagnostics.Stopwatch]::StartNew()
      while (@(Get-WtProcesses -Name 'cmd.exe' -Holding $c.Dir).Count -gt 0 -and $clock.Elapsed.TotalSeconds -lt 10) { Start-Sleep -Milliseconds 200 }
      $left = @(Get-WtProcesses -Name 'cmd.exe' -Holding $c.Dir)
      foreach ($process in $left) { Stop-WtProcess -Record $process }
    }
    Assert-WtEqual $left.Count 0 'The case''s processes still running at its end'
  }

  # --- -Install: the restart that is still to come ---------------------------------------------------------------------------
  Test-WtGpuCase 'Restart [W-MARKER]: A second install before the restart answers 3010 again and starts nothing' {
    $c = New-WtGpu -Installs (Get-WtSmiXml) -SetupExit 1
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 3010 -Last 'GPU install: restart needed; NVIDIA''s setup exited 1, which asks for a restart')
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 3010 -Last 'GPU install: restart needed; an earlier install in this boot asked for it, so nothing was started')
    Assert-WtEqual (Get-WtDownloads -Case $c) 1 'Downloads of the two runs'
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'setup-calls.txt').Count) 1 'The setup program''s starts in the two runs'
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'smi-calls.txt').Count) 0 'nvidia-smi''s starts in the two runs'
    Assert-WtMarker -Case $c -Present $true
    # The same host after its restart: this boot's start is later than the marker.
    $c.Facts['boot'] = (Get-WtUnixNow) + 60
    Write-WtJson -TestHome $testHome -Path $c.FactsPath -Object $c.Facts
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last ('GPU install: done; ' + $worksText + '; nothing was changed'))
    Assert-WtMarker -Case $c -Present $false
  }
  Test-WtGpuCase 'Restart: A marker written exactly at this boot''s start counts, and one from a second before does not' {
    $c = New-WtGpu -Smi (Get-WtSmiXml)
    Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-restart') -Text "$bootUnix`n" -WrittenUnix $bootUnix
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 3010 -Last 'GPU install: restart needed; an earlier install in this boot asked for it, so nothing was started')
    $c = New-WtGpu -Smi (Get-WtSmiXml)
    Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-restart') -Text "$bootUnix`n" -WrittenUnix ($bootUnix - 1)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 0 -Last ('GPU install: done; ' + $worksText + '; nothing was changed'))
    Assert-WtMarker -Case $c -Present $false
  }
  Test-WtGpuCase 'Restart [W-MARKER-HELD]: When the marker cannot be written, the answer is 3010 all the same, and the warning names both forms' {
    $c = New-WtGpu -Installs (Get-WtSmiXml) -SetupExit 1
    # One of the last boot, open so that nobody can write or remove it.
    $marker = Join-Path $c.State 'gpu-restart'
    Write-WtText -TestHome $testHome -Path $marker -Text "1`n" -WrittenUnix ($bootUnix - 60)
    $held = [IO.File]::Open($marker, 'Open', 'Read', 'Read')
    try {
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 3010 -Last 'GPU install: restart needed; NVIDIA''s setup exited 1, which asks for a restart' -Stderr ('agentspace-gpu: warning: ' + $marker + ' could not be written, so neither -Check nor the next -Install will know that a restart is still needed'))
    } finally {
      $held.Dispose()
    }
    Assert-WtEqual (@(Get-WtGpuLog -Case $c | Where-Object { $_.EndsWith(' Warning: ' + $marker + ' could not be written') }).Count) 1 'gpu.log''s warning'
  }
  Test-WtGpuCase 'Restart: A host with no NVIDIA device answers so, whatever the marker says' {
    $c = New-WtGpu -Devices @()
    Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-restart') -Text "$(Get-WtUnixNow)`n"
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 0 -Last 'GPU install: done; this host has no NVIDIA device, so nothing was installed')
  }

  # --- gpu-work left by an install cut short -----------------------------------------------------------------------------------
  Test-WtGpuCase 'Work folder: One left by an install cut short is removed, and nothing of it is used' {
    $c = New-WtGpu -Installs (Get-WtSmiXml)
    Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-work\x\old.txt') -Text 'x'
    Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-work\old.txt') -Text 'x'
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 0 -Last ('GPU install: done; ' + $worksText))
    Assert-WtEqual ((Get-WtRecord -Case $c -Name 'setup-work.txt') -join ',') 'x' 'gpu-work while the setup runs'
    Assert-WtNoWork -Case $c
  }
  Test-WtGpuCase 'Work folder [W-HELD]: One with a file in use fails the install before any download, and a working driver still answers 0 with a warning' {
    $c = New-WtGpu -Installs (Get-WtSmiXml)
    $work = Join-Path $c.State 'gpu-work'
    $heldPath = Join-Path $work 'held.txt'
    Write-WtText -TestHome $testHome -Path $heldPath -Text 'x'
    $held = [IO.File]::Open($heldPath, 'Open', 'Read', 'None')
    try {
      $why = $work + ' could not be removed: a file in it is in use or cannot be deleted; '
      $warning = 'agentspace-gpu: warning: ' + $why + 'the next install tries again'
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 1 -Last ('GPU install: failed; ' + $why + 'nothing was installed') -Stderr $warning)
      Write-WtSmi -Folder $c.Smi -Answer (Get-WtSmiXml)
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 0 -Last ('GPU install: done; ' + $worksText + '; nothing was changed') -Stderr $warning)
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Check') -Exit 0 -Last ('GPU check: passed; ' + $worksText))
    } finally {
      $held.Dispose()
    }
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'setup-calls.txt').Count) 0 'The setup program''s starts'
  }
  Test-WtGpuCase 'Work folder [W-LEFT]: One left behind is removed whatever the answer: a driver that works, a restart to come and no NVIDIA device' {
    $works = New-WtGpu -Smi (Get-WtSmiXml)
    $due = New-WtGpu -Smi (Get-WtSmiXml)
    Write-WtText -TestHome $testHome -Path (Join-Path $due.State 'gpu-restart') -Text "$(Get-WtUnixNow)`n"
    foreach ($row in @(
      @($works, 0, ('done; ' + $worksText + '; nothing was changed')),
      @($due, 3010, 'restart needed; an earlier install in this boot asked for it, so nothing was started'),
      @((New-WtGpu -Devices @()), 0, 'done; this host has no NVIDIA device, so nothing was installed'))) {
      Write-WtText -TestHome $testHome -Path (Join-Path $row[0].State 'gpu-work\x\big.bin') -Text 'x'
      [void](Assert-WtGpuRun -Case $row[0] -Arguments @('-Install') -Exit $row[1] -Last ('GPU install: ' + $row[2]))
      Assert-WtNoSetup -Case $row[0]
      Assert-WtEqual (Get-WtDownloads -Case $row[0]) 0 'Downloads'
    }
  }
  Test-WtGpuCase 'Work folder [W-RUNNING]: While a program in it runs an install fails, whatever the driver answers and with a restart still to come, starts nothing and deletes nothing' {
    $c = New-WtGpu -Installs (Get-WtSmiXml)
    $work = Join-Path $c.State 'gpu-work'
    Write-WtText -TestHome $testHome -Path (Join-Path $work 'x\a.txt') -Text 'x'
    Write-WtText -TestHome $testHome -Path (Join-Path $work 'x\z.txt') -Text 'x'
    $running = Start-WtLeftSetup -Case $c
    try {
      $before = Get-WtSnapshot -Path $work
      $last = 'GPU install: failed; an earlier install''s setup is still running: left-setup.exe in ' + $work + '; nothing was started'
      $warning = 'agentspace-gpu: warning: ' + $work + ' could not be removed: left-setup.exe in it is still running; the next install tries again'
      # With no driver, then with a working one, then with a restart still to come too, which stays to come.
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 1 -Last $last -Stderr $warning)
      Write-WtSmi -Folder $c.Smi -Answer (Get-WtSmiXml)
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 1 -Last $last -Stderr $warning)
      Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-restart') -Text "$(Get-WtUnixNow)`n"
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 1 -Last $last -Stderr $warning)
      Assert-WtMarker -Case $c -Present $true
      Remove-WtFile -TestHome $testHome -Path (Join-Path $c.State 'gpu-restart')
      Assert-Wt (-not $running.HasExited) 'The program MUST be left running'
      Assert-WtEqual (Get-WtSnapshot -Path $work) $before 'gpu-work'
      Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
      Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'setup-calls.txt').Count) 0 'The setup program''s starts'
      Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'smi-calls.txt').Count) 0 'nvidia-smi''s calls'
      # A host with no NVIDIA device is answered first.
      $c.Facts['devices'] = @()
      Write-WtJson -TestHome $testHome -Path $c.FactsPath -Object $c.Facts
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 0 -Last 'GPU install: done; this host has no NVIDIA device, so nothing was installed' -Stderr $warning)
      $c.Facts['devices'] = @($l4Device)
      Write-WtJson -TestHome $testHome -Path $c.FactsPath -Object $c.Facts
    } finally {
      Stop-WtLeftSetup -Process $running
    }
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 0 -Last ('GPU install: done; ' + $worksText + '; nothing was changed'))
    Assert-WtNoWork -Case $c
  }

  # --- Two installs at once ----------------------------------------------------------------------------------------------------
  Test-WtGpuCase 'Two installs [W-LOCK]: A second one while the first''s setup runs fails, deletes nothing of it, and the first still finishes' {
    $c = New-WtGpu -Installs (Get-WtSmiXml)
    $work = Join-Path $c.State 'gpu-work'
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Dir 'hold.txt') -Text 'x'
    $first = Start-WtGpu -Case $c -Arguments @('-Install', '-Gpu', 'l4')
    try {
      Wait-WtFile -Path (Join-Path $c.Dir 'setup-work.txt')
      $before = Get-WtSnapshot -Path $work
      Assert-Wt ($before.Contains('setup-standin.cmd')) 'The first install MUST have its files in gpu-work'
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last 'GPU check: failed; an install is still running on this host')
      $second = Invoke-WtGpu -Case $c -Arguments @('-Install', '-Gpu', 'l4')
      Assert-WtEqual (Get-WtSnapshot -Path $work) $before 'The first install''s files, after the second'
      Assert-Wt ($second.ExitCode -eq 1 -and @(Get-WtLines -Text $second.Stdout)[-1] -ceq 'GPU install: failed; another install is running on this host, so this one did nothing') ('The second install''s answer. ' + (Format-WtRun $second))
      Assert-WtEqual $second.Stderr.Trim() '' 'The second install''s stderr'
      Remove-WtFile -TestHome $testHome -Path (Join-Path $c.Dir 'hold.txt')
      Assert-Wt ($first.Process.WaitForExit(300000)) 'The first install MUST end once its setup does'
      Assert-WtEqual $first.Process.ExitCode 0 'The first install''s exit code'
      Assert-WtEqual (@(Get-WtLines -Text $first.Out.Result)[-1]) ('GPU install: done; ' + $worksText) 'The first install''s last line'
    } finally {
      Remove-WtFile -TestHome $testHome -Path (Join-Path $c.Dir 'hold.txt')
      if (-not $first.Process.WaitForExit(30000)) { $first.Process.Kill($true) }
    }
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'setup-calls.txt').Count) 1 'The setup program''s starts in the two runs'
    Assert-WtNoWork -Case $c
  }
  Test-WtGpuCase 'Two installs [W-LOCK-WAIT]: A lock that a check holds for a moment is waited for, and one that stays held is given up after about 3 seconds' {
    $c = New-WtGpu -Smi (Get-WtSmiXml)
    $lock = Join-Path $c.State 'gpu-install.lock'
    Write-WtText -TestHome $testHome -Path $lock -Text ''
    # Held as a check holds it, until 2 seconds after the install's start.
    $held = [IO.File]::Open($lock, 'Open', 'Read', 'ReadWrite, Delete')
    try {
      $run = Start-WtGpu -Case $c -Arguments @('-Install')
      Start-Sleep -Milliseconds 2000
    } finally {
      $held.Dispose()
    }
    Assert-Wt ($run.Process.WaitForExit(120000)) 'The install MUST end'
    Assert-WtEqual (@(Get-WtLines -Text $run.Out.Result)[-1]) ('GPU install: done; ' + $worksText + '; nothing was changed') 'The last line, after a lock held for a moment'
    Assert-WtEqual $run.Process.ExitCode 0 'The exit code, after a lock held for a moment'
    $held = [IO.File]::Open($lock, 'Open', 'Read', 'ReadWrite, Delete')
    try {
      $clock = [Diagnostics.Stopwatch]::StartNew()
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 1 -Last 'GPU install: failed; another install is running on this host, so this one did nothing')
      Assert-Wt ($clock.Elapsed.TotalSeconds -ge 3) 'The lock MUST be tried for about 3 seconds'
    } finally {
      $held.Dispose()
    }
  }
  Test-WtGpuCase 'Two installs: One that was killed leaves no block, and its lock file stays' {
    $c = New-WtGpu -Installs (Get-WtSmiXml)
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Dir 'hold.txt') -Text 'x'
    $first = Start-WtGpu -Case $c -Arguments @('-Install')
    try {
      Wait-WtFile -Path (Join-Path $c.Dir 'setup-work.txt')
    } finally {
      # The process this case started, and the setup it started.
      $first.Process.Kill($true)
      [void]$first.Process.WaitForExit(10000)
      Remove-WtFile -TestHome $testHome -Path (Join-Path $c.Dir 'hold.txt')
    }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (@(Get-WtProcesses -Name 'cmd.exe' -Holding $c.State).Count -gt 0 -and $clock.Elapsed.TotalSeconds -lt 20) { Start-Sleep -Milliseconds 200 }
    Assert-Wt (Test-Path -LiteralPath (Join-Path $c.State 'gpu-install.lock')) 'The killed install''s lock file'
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 0 -Last ('GPU install: done; ' + $worksText))
    Assert-WtNoWork -Case $c
  }

  # --- -Fetch (#0650; D244 B5) --------------------------------------------------------------------------------------------------
  $fetch = @('-Fetch', '-Gpu', 'l4')
  $fetched = 'GPU fetch: done; the driver 621.40 was fetched and unpacked, for -Install to take'
  $took = 'Took what -Fetch left: the driver 621.40, unpacked'
  # Under the seam the wait is 10 seconds; the host's 300 is read from the script's text, with the other limits.
  $waiting = 'A -Fetch is still running; it is waited for, for at most 10 seconds'

  # Runs -Fetch and asserts its exit code, its last line whole and an empty stderr, and that gpu.log ends with that line.
  function Assert-WtGpuFetch {
    param([Parameter(Mandatory)]$Case, [int]$Exit = 0, [string]$Last = $fetched, [string[]]$Arguments = $fetch)
    $r = Assert-WtGpuRun -Case $Case -Arguments $Arguments -Exit $Exit -Last $Last
    $log = @(Get-WtGpuLog -Case $Case)
    Assert-Wt ($log.Count -gt 0 -and $log[-1].EndsWith($Last)) 'gpu.log MUST end with the answer'
    return $r
  }
  function Set-WtFacts {
    param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][hashtable]$Change)
    foreach ($k in $Change.Keys) { $Case.Facts[$k] = $Change[$k] }
    Write-WtJson -TestHome $testHome -Path $Case.FactsPath -Object $Case.Facts
  }
  function Get-WtReady { param([Parameter(Mandatory)]$Case) return (Join-Path $Case.State 'gpu-fetch\ready') }
  # Nothing in gpu-fetch reads as a whole fetch, and no package is left there.
  function Assert-WtNotFetched {
    param([Parameter(Mandatory)]$Case)
    Assert-Wt (-not (Test-Path -LiteralPath (Get-WtReady -Case $Case))) 'gpu-fetch\ready MUST NOT be there'
    $packages = @(Get-ChildItem -LiteralPath (Join-Path $Case.State 'gpu-fetch') -Filter '*.exe*' -Recurse -Force -File -ErrorAction SilentlyContinue)
    Assert-WtEqual $packages.Count 0 'Packages left in gpu-fetch'
  }
  # What a whole fetch leaves: the files unpacked, the mark with the package's hash, no package, and nothing of an
  # install.
  function Assert-WtFetched {
    param([Parameter(Mandatory)]$Case)
    foreach ($file in 'gpu-fetch\x\setup-standin.cmd', 'gpu-fetch\x\setup.cfg', 'gpu-fetch\x\Display.Driver\driver.inf') {
      Assert-Wt (Test-Path -LiteralPath (Join-Path $Case.State $file)) ($file + ' MUST be there')
    }
    Assert-Wt (Test-Path -LiteralPath (Get-WtReady -Case $Case)) 'gpu-fetch\ready MUST be written'
    Assert-WtEqual (Read-WtText -Path (Get-WtReady -Case $Case)) ($script:WtPackageHash + "`n") 'gpu-fetch\ready'
    Assert-WtEqual @(Get-ChildItem -LiteralPath (Join-Path $Case.State 'gpu-fetch') -Filter '*.exe*' -Recurse -Force -File).Count 0 'Packages left in gpu-fetch'
    Assert-WtNoSetup -Case $Case
    Assert-WtMarker -Case $Case -Present $false
  }
  # A case whose setup installs a working driver, after a fetch that left its package whole.
  function New-WtFetched {
    $c = New-WtGpu -Installs (Get-WtSmiXml)
    [void](Assert-WtGpuFetch -Case $c)
    Assert-WtFetched -Case $c
    return $c
  }
  function Assert-WtNoFetchFolder {
    param([Parameter(Mandatory)]$Case)
    Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $Case.State 'gpu-fetch'))) 'gpu-fetch MUST be gone after an install'
  }
  # An install that succeeds with the setup run once, and the downloads of the whole case counted.
  function Assert-WtInstalled {
    param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][int]$Downloads)
    [void](Assert-WtGpuRun -Case $Case -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last ('GPU install: done; ' + $worksText))
    Assert-WtEqual (Get-WtDownloads -Case $Case) $Downloads 'Downloads of the case''s runs'
    Assert-WtEqual (@(Get-WtRecord -Case $Case -Name 'setup-calls.txt').Count) 1 'The setup program''s starts'
    Assert-WtNoWork -Case $Case
    Assert-WtNoFetchFolder -Case $Case
  }
  function Get-WtTaken { param([Parameter(Mandatory)]$Case) return @(Get-WtGpuLog -Case $Case | Where-Object { $_.Contains($took) }).Count }

  Test-WtGpuCase 'Fetch [W-FETCH]: With no driver it downloads the pinned package once, unpacks it and marks it whole with its SHA-256, runs no setup and writes its folder, its lock and the log alone' {
    $c = New-WtGpu -Installs (Get-WtSmiXml)
    [void](Assert-WtGpuFetch -Case $c)
    Assert-WtFetched -Case $c
    Assert-WtEqual (Get-WtDownloads -Case $c) 1 'Downloads'
    Assert-WtEqual (@(Get-WtGpuLog -Case $c | Where-Object { $_ -cmatch ' Download, try 1 of 3: https://ec2-windows-nvidia-drivers\.s3\.amazonaws\.com/grid-' }).Count) 1 'gpu.log''s line of the pinned address'
    Assert-WtEqual ((Get-WtNames -Path $c.State) -join ',') 'gpu-fetch,gpu-fetch.lock,gpu.log' 'The state folder'
    # And with no model named.
    $c = New-WtGpu
    [void](Assert-WtGpuFetch -Case $c -Arguments @('-Fetch'))
    Assert-WtFetched -Case $c
  }
  Test-WtGpuCase 'Fetch [W-FETCH-ROOM]: One byte under 8 GiB free fails before any download, and exactly 8 GiB is enough' {
    $c = New-WtGpu -Free (8 * $gib - 1)
    [void](Assert-WtGpuFetch -Case $c -Exit 1 -Last 'GPU fetch: failed; C: has 7.9 GiB free, and the driver''s fetch needs 8 GiB; nothing was downloaded')
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
    Assert-WtNotFetched -Case $c
    $c = New-WtGpu -Free (8 * $gib)
    [void](Assert-WtGpuFetch -Case $c)
    Assert-WtFetched -Case $c
  }
  Test-WtGpuCase 'Fetch [W-FETCH-DEVICE]: On a host with no NVIDIA device there is nothing to fetch, a model named or not' {
    foreach ($words in @(@('-Fetch'), $fetch)) {
      $c = New-WtGpu -Devices @($amdDevice)
      [void](Assert-WtGpuFetch -Case $c -Arguments $words -Last 'GPU fetch: done; this host has no NVIDIA device, so nothing was fetched')
      Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
      Assert-WtNotFetched -Case $c
      Assert-WtNoSetup -Case $c
    }
  }
  Test-WtGpuCase 'Fetch [W-FETCH-WORKS]: A driver that works already, one whose license comes a moment late, and the pinned driver of another model are nothing to fetch' {
    $rows = @(
      @((New-WtGpu -Smi (Get-WtSmiXml)), ('GPU fetch: done; ' + $worksText + ', so nothing was fetched')),
      @((New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -License 'Unlicensed'))) -SmiNext (Get-WtSmiXml)), ('GPU fetch: done; ' + $worksText + ', so nothing was fetched')),
      @((New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -Name 'NVIDIA L40S')))), 'GPU fetch: done; nvidia-smi lists NVIDIA L40S and not the asked NVIDIA L4, and the driver is already the pinned 621.40, so nothing was fetched'))
    foreach ($row in $rows) {
      [void](Assert-WtGpuFetch -Case $row[0] -Last $row[1])
      Assert-WtEqual (Get-WtDownloads -Case $row[0]) 0 'Downloads'
      Assert-WtNotFetched -Case $row[0]
      Assert-WtNoSetup -Case $row[0]
    }
  }
  Test-WtGpuCase 'Fetch [W-FETCH-PINNED]: When nvidia-smi names the pinned version there is nothing to fetch, whatever its license reads or its GPU is, and an install that has to install it downloads for itself' {
    $rows = @(
      @((Get-WtSmiXml -Gpus @((Get-WtGpuXml -License 'Unlicensed'))), 'the license of the NVIDIA L4 reads Unlicensed'),
      @((Get-WtSmiXml -Gpus @((Get-WtGpuXml -Product $apps))), ('the NVIDIA L4 is licensed as ' + $apps + ', not ' + $vws)),
      @((Get-WtSmiXml -Gpus @()), 'nvidia-smi lists no GPU, and an NVIDIA L4 was asked'),
      @((Get-WtSmiXml -Gpus @((Get-WtGpuXml -Name 'NVIDIA L40S' -License 'Unlicensed'))), 'nvidia-smi lists NVIDIA L40S and not the asked NVIDIA L4'))
    foreach ($row in $rows) {
      $c = New-WtGpu -Smi $row[0] -Installs (Get-WtSmiXml)
      [void](Assert-WtGpuFetch -Case $c -Last ('GPU fetch: done; ' + $row[1] + ', and the driver is already the pinned 621.40, so nothing was fetched'))
      Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
      Assert-WtNotFetched -Case $c
      Assert-WtNoSetup -Case $c
      Assert-WtInstalled -Case $c -Downloads 1
    }
    # Another version with no license is fetched.
    $c = New-WtGpu -Smi (Get-WtSmiXml -Version '610.00' -Gpus @((Get-WtGpuXml -License 'Unlicensed')))
    [void](Assert-WtGpuFetch -Case $c)
    Assert-WtFetched -Case $c
  }
  Test-WtGpuCase 'Fetch [W-FETCH-BUSY]: While an install holds its lock, or a program runs from gpu-work, there is nothing to fetch and nothing is touched' {
    $c = New-WtGpu
    $lock = Join-Path $c.State 'gpu-install.lock'
    Write-WtText -TestHome $testHome -Path $lock -Text ''
    $held = [IO.File]::Open($lock, 'Open', 'ReadWrite', 'None')
    $busy = 'GPU fetch: done; an install is running on this host, so nothing was fetched'
    try {
      [void](Assert-WtGpuFetch -Case $c -Last $busy)
    } finally { $held.Dispose() }
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
    Assert-WtNotFetched -Case $c
    $c = New-WtGpu
    $running = Start-WtLeftSetup -Case $c
    try {
      $before = Get-WtSnapshot -Path (Join-Path $c.State 'gpu-work')
      [void](Assert-WtGpuFetch -Case $c -Last $busy)
      Assert-Wt (-not $running.HasExited) 'The program MUST be left running'
      Assert-WtEqual (Get-WtSnapshot -Path (Join-Path $c.State 'gpu-work')) $before 'gpu-work'
    } finally {
      Stop-WtLeftSetup -Process $running
    }
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
    Assert-WtNotFetched -Case $c
  }
  Test-WtGpuCase 'Fetch [W-FETCH-RESTART]: While a restart that an install asked for is still to come there is nothing to fetch, and one of an earlier boot holds nothing back' {
    $c = New-WtGpu
    Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-restart') -Text "$(Get-WtUnixNow)`n"
    [void](Assert-WtGpuFetch -Case $c -Last 'GPU fetch: done; a restart is still needed, which an install in this boot asked for, so nothing was fetched')
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
    Assert-WtNotFetched -Case $c
    Assert-WtMarker -Case $c -Present $true
    Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-restart') -Text "1`n" -WrittenUnix ($bootUnix - 60)
    [void](Assert-WtGpuFetch -Case $c)
    Assert-WtEqual (Get-WtDownloads -Case $c) 1 'Downloads'
    Assert-Wt (Test-Path -LiteralPath (Get-WtReady -Case $c)) 'gpu-fetch\ready MUST be written'
  }
  Test-WtGpuCase 'Fetch [W-FETCH-TWICE]: A second fetch that finds a whole one of this boot downloads nothing and leaves it as it was' {
    $c = New-WtFetched
    $folder = Join-Path $c.State 'gpu-fetch'
    $before = Get-WtSnapshot -Path $folder
    [void](Assert-WtGpuFetch -Case $c -Last 'GPU fetch: done; the driver 621.40 was fetched and unpacked already')
    Assert-WtEqual (Get-WtDownloads -Case $c) 1 'Downloads of the two runs'
    Assert-WtEqual (Get-WtSnapshot -Path $folder) $before 'gpu-fetch'
  }
  Test-WtGpuCase 'Fetch [W-FETCH-STALE] [W-FETCH-BOOT]: What an earlier fetch left that is not whole is removed and fetched again: with no mark, with a mark of an earlier boot or with another hash' {
    foreach ($how in 'no-mark', 'earlier-boot', 'other-hash') {
      $c = New-WtFetched
      $stale = Join-Path $c.State 'gpu-fetch\x\stale.txt'
      Write-WtText -TestHome $testHome -Path $stale -Text 'x'
      if ($how -ceq 'no-mark') { Remove-WtFile -TestHome $testHome -Path (Get-WtReady -Case $c) }
      elseif ($how -ceq 'earlier-boot') { Set-WtWritten -TestHome $testHome -Path (Get-WtReady -Case $c) -WrittenUnix ($bootUnix - 60) }
      else { Write-WtText -TestHome $testHome -Path (Get-WtReady -Case $c) -Text (('0' * 64) + "`n") }
      [void](Assert-WtGpuFetch -Case $c)
      Assert-Wt (-not (Test-Path -LiteralPath $stale)) ('What was left, {0}, MUST be removed' -f $how)
      Assert-WtEqual (Get-WtDownloads -Case $c) 2 ('Downloads of the two runs, {0}' -f $how)
      Assert-WtFetched -Case $c
    }
  }
  Test-WtGpuCase 'Fetch [W-FETCH-HASH]: A package with another SHA-256 is removed before anything opens it, exit 1 in the install''s words, with nothing unpacked and no mark' {
    $pinned = '0' * 64
    $c = New-WtGpu -Change @{ sha256 = $pinned }
    [void](Assert-WtGpuFetch -Case $c -Exit 1 -Last ("GPU fetch: failed; the driver's package has SHA-256 {0}, not the pinned {1}; it was removed and nothing was installed" -f $script:WtPackageHash, $pinned))
    Assert-WtNotFetched -Case $c
    Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $c.State 'gpu-fetch'))) 'A failed fetch MUST remove gpu-fetch'
    Assert-WtNoSetup -Case $c
  }
  Test-WtGpuCase 'Fetch [W-FETCH-DOWNLOAD]: A download that fails in all 3 tries is exit 1 and leaves nothing that reads as whole' {
    $c = New-WtGpu -Change @{ package = $null }
    [void](Assert-WtGpuFetch -Case $c -Exit 1 -Last 'GPU fetch: failed; the driver 621.40 could not be downloaded in 3 tries: the facts give a failed download')
    Assert-WtEqual (Get-WtDownloads -Case $c) 3 'Downloads'
    Assert-WtNotFetched -Case $c
    Assert-WtNoSetup -Case $c
    Assert-WtMarker -Case $c -Present $false
  }
  Test-WtGpuCase 'Fetch [W-FETCH-MARK]: A package with no setup program in it, or that is no archive, is exit 1 and gets no mark' {
    $bad = Join-Path (New-WtCase -TestHome $testHome) 'bad.exe'
    Write-WtText -TestHome $testHome -Path $bad -Text 'no archive at all'
    $says = ((@(& $tarExe -xf $bad -C (Split-Path -Parent $bad) 2>&1 | ForEach-Object { [string]$_ }) -join ' ') -replace '\s+', ' ').Trim()
    $rows = @(
      @(@{ setup = 'other.cmd' }, 'GPU fetch: failed; the driver''s package holds no other.cmd, and nothing was installed'),
      @(@{ package = $bad; sha256 = (Get-FileHash -LiteralPath $bad -Algorithm SHA256).Hash.ToLowerInvariant() }, ('GPU fetch: failed; the driver''s package could not be unpacked: tar exited 1 (' + $says + '), and nothing was installed')))
    foreach ($row in $rows) {
      $c = New-WtGpu -Change $row[0]
      [void](Assert-WtGpuFetch -Case $c -Exit 1 -Last $row[1])
      Assert-Wt (-not (Test-Path -LiteralPath (Get-WtReady -Case $c))) 'gpu-fetch\ready MUST NOT be written'
      Assert-WtNoSetup -Case $c
    }
  }
  Test-WtGpuCase 'Fetch [W-FETCH-LOCK]: While another fetch holds the lock, a second does nothing and says so' {
    $c = New-WtGpu
    $lock = Join-Path $c.State 'gpu-fetch.lock'
    Write-WtText -TestHome $testHome -Path $lock -Text ''
    $half = Join-Path $c.State 'gpu-fetch\x\half.txt'
    Write-WtText -TestHome $testHome -Path $half -Text 'x'
    $held = [IO.File]::Open($lock, 'Open', 'ReadWrite', 'None')
    try {
      [void](Assert-WtGpuRun -Case $c -Arguments $fetch -Exit 1 -Last 'GPU fetch: failed; another fetch is running on this host, so this one did nothing')
    } finally { $held.Dispose() }
    Assert-Wt (Test-Path -LiteralPath $half) 'What the running fetch has there MUST be left'
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
    Assert-WtNoSetup -Case $c
  }

  Test-WtGpuCase 'Fetch [W-FETCH-HELD]: When what an earlier fetch left cannot be removed, the fetch fails and downloads nothing' {
    $c = New-WtGpu
    $left = Join-Path $c.State 'gpu-fetch\x\held.txt'
    Write-WtText -TestHome $testHome -Path $left -Text 'x'
    $held = [IO.File]::Open($left, 'Open', 'Read', 'None')
    try {
      $r = Invoke-WtGpu -Case $c -Arguments $fetch
    } finally { $held.Dispose() }
    $last = @(Get-WtLines -Text $r.Stdout)[-1]
    $want = 'GPU fetch: failed; ' + (Join-Path $c.State 'gpu-fetch') + ' could not be removed: a file in it is in use or cannot be deleted; nothing was downloaded'
    Assert-Wt ($r.ExitCode -eq 1 -and $last -ceq $want) ('The answer. ' + (Format-WtRun $r))
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
  }

  # --- -Install with what -Fetch left --------------------------------------------------------------------------------------------
  Test-WtGpuCase 'Fetched [W-TAKE]: An install takes what was fetched and downloads nothing: its setup runs from gpu-work, the driver works, the log says so and gpu-fetch is gone' {
    $c = New-WtFetched
    # A download now would fail.
    Set-WtFacts -Case $c -Change @{ package = $null }
    Assert-WtInstalled -Case $c -Downloads 1
    Assert-Wt ([string]::Equals(@(Get-WtRecord -Case $c -Name 'setup-folder.txt')[0], (Join-Path $c.State 'gpu-work\x'), [StringComparison]::OrdinalIgnoreCase)) 'The setup MUST run in gpu-work\x'
    Assert-WtEqual (Get-WtTaken -Case $c) 1 'gpu.log''s line of what was taken'
  }
  # gpu.log's line of a fetch that the install throws away, as not whole.
  function Get-WtThrown { param([Parameter(Mandatory)]$Case) return @(Get-WtGpuLog -Case $Case | Where-Object { $_.EndsWith('What -Fetch left is thrown away: it is not whole, or is of an earlier boot') }).Count }
  Test-WtGpuCase 'Fetched [W-ROOM-TAKEN]: With what was fetched an install needs 4 GiB free, and one byte under fails naming 4; with nothing fetched it still needs 8' {
    $c = New-WtFetched
    Set-WtFacts -Case $c -Change @{ free_bytes = 4 * $gib }
    Assert-WtInstalled -Case $c -Downloads 1
    $c = New-WtFetched
    Set-WtFacts -Case $c -Change @{ free_bytes = 4 * $gib - 1 }
    $r = Invoke-WtGpu -Case $c -Arguments @('-Install', '-Gpu', 'l4')
    $last = @(Get-WtLines -Text $r.Stdout)[-1]
    Assert-Wt ($r.ExitCode -eq 1 -and $last -ceq 'GPU install: failed; C: has 3.9 GiB free, and the driver''s install needs 4 GiB; nothing was downloaded') ('The answer. ' + (Format-WtRun $r))
    Assert-WtNoSetup -Case $c
    $c = New-WtGpu -Free (4 * $gib) -Installs (Get-WtSmiXml)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 1 -Last 'GPU install: failed; C: has 4.0 GiB free, and the driver''s install needs 8 GiB; nothing was downloaded')
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
  }
  Test-WtGpuCase 'Fetched [W-TAKE-UNMARKED] [W-TAKE-HASH] [W-TAKE-BOOT]: After a fetch that is half, or whose mark is of an earlier boot or has another hash, an install throws it away, downloads for itself and succeeds' {
    foreach ($how in 'no-mark', 'earlier-boot', 'other-hash') {
      $c = New-WtFetched
      if ($how -ceq 'no-mark') { Remove-WtFile -TestHome $testHome -Path (Get-WtReady -Case $c) }
      elseif ($how -ceq 'earlier-boot') { Set-WtWritten -TestHome $testHome -Path (Get-WtReady -Case $c) -WrittenUnix ($bootUnix - 60) }
      else { Write-WtText -TestHome $testHome -Path (Get-WtReady -Case $c) -Text (('0' * 64) + "`n") }
      Assert-WtInstalled -Case $c -Downloads 2
      Assert-WtEqual (Get-WtTaken -Case $c) 0 ('gpu.log''s line of what was taken, {0}' -f $how)
      Assert-WtEqual (Get-WtThrown -Case $c) 1 ('gpu.log''s line of what was thrown away, {0}' -f $how)
    }
    # Files that a fetch cut short left: none of them is used.
    $c = New-WtGpu -Installs (Get-WtSmiXml)
    Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-fetch\x\setup-standin.cmd') -Text "@exit /b 7`r`n"
    Assert-WtInstalled -Case $c -Downloads 1
  }
  Test-WtGpuCase 'Fetched [W-AFTER-FAILED]: After a fetch that failed, by its download or by a wrong hash, an install downloads for itself and succeeds' {
    $c = New-WtGpu -Installs (Get-WtSmiXml) -Change @{ package = $null }
    Assert-WtEqual (Invoke-WtGpu -Case $c -Arguments $fetch).ExitCode 1 'The failed fetch''s exit code'
    Set-WtFacts -Case $c -Change @{ package = $script:WtPackage }
    Assert-WtInstalled -Case $c -Downloads 4
    $c = New-WtGpu -Installs (Get-WtSmiXml) -Change @{ sha256 = '0' * 64 }
    Assert-WtEqual (Invoke-WtGpu -Case $c -Arguments $fetch).ExitCode 1 'The failed fetch''s exit code'
    Set-WtFacts -Case $c -Change @{ sha256 = $script:WtPackageHash }
    Assert-WtInstalled -Case $c -Downloads 2
  }
  Test-WtGpuCase 'Fetched [W-MOVE]: When what was fetched cannot be moved, the install downloads for itself and succeeds, and warns that the fetch folder stays' {
    $c = New-WtFetched
    # A file open in gpu-fetch\x holds the folder: no rename of it goes through.
    $held = [IO.File]::Open((Join-Path $c.State 'gpu-fetch\x\setup.cfg'), 'Open', 'Read', 'Read')
    try {
      $r = Invoke-WtGpu -Case $c -Arguments @('-Install', '-Gpu', 'l4')
    } finally { $held.Dispose() }
    $last = @(Get-WtLines -Text $r.Stdout)[-1]
    Assert-Wt ($r.ExitCode -eq 0 -and $last -ceq ('GPU install: done; ' + $worksText)) ('The answer. ' + (Format-WtRun $r))
    $warning = 'agentspace-gpu: warning: ' + (Join-Path $c.State 'gpu-fetch') + ' could not be removed: a file in it is in use or cannot be deleted; the next install tries again'
    Assert-Wt ($r.Stderr.Contains($warning)) ('The warning of the folder that stays. ' + (Format-WtRun $r))
    Assert-WtEqual (Get-WtDownloads -Case $c) 2 'Downloads of the two runs'
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'setup-calls.txt').Count) 1 'The setup program''s starts'
  }
  Test-WtGpuCase 'Fetched [W-NOWAIT]: An install that would download waits while a fetch holds its lock, and then takes what it left' {
    $c = New-WtFetched
    $held = [IO.File]::Open((Join-Path $c.State 'gpu-fetch.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
    $run = $null
    try {
      try {
        $run = Start-WtGpu -Case $c -Arguments @('-Install', '-Gpu', 'l4')
        # The line of the wait, which under the seam ends after 10 seconds. The log is read while the script writes
        # it, so a read that fails is made again.
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $there = $false
        while (-not $there) {
          Assert-Wt (-not $run.Process.HasExited -and $clock.Elapsed.TotalSeconds -lt 120) 'The install MUST say that it waits for the fetch, and go on running'
          Start-Sleep -Milliseconds 300
          try {
            # Shared with the writer: a line that the script cannot append while it is read would be lost.
            $stream = [IO.FileStream]::new((Join-Path $c.State 'gpu.log'), 'Open', 'Read', 'ReadWrite')
            try { $there = [IO.StreamReader]::new($stream).ReadToEnd().Contains($waiting) } finally { $stream.Dispose() }
          } catch [IO.IOException] { }
        }
        Start-Sleep -Seconds 3
        Assert-Wt (-not $run.Process.HasExited) 'The install MUST wait for the fetch'
        Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'setup-calls.txt').Count) 0 'The setup program''s starts while the fetch runs'
      } finally {
        $held.Dispose()
      }
      Assert-Wt ($run.Process.WaitForExit(300000)) 'The install MUST end once the fetch has'
    } finally {
      # The process this case started, alone.
      if ($null -ne $run -and -not $run.Process.WaitForExit(30000)) { $run.Process.Kill($true) }
    }
    Assert-WtEqual (@(Get-WtLines -Text $run.Out.Result)[-1]) ('GPU install: done; ' + $worksText) 'The install''s last line'
    Assert-WtEqual $run.Process.ExitCode 0 'The install''s exit code'
    Assert-WtEqual (Get-WtDownloads -Case $c) 1 'Downloads of the two runs'
    Assert-WtEqual (Get-WtTaken -Case $c) 1 'gpu.log''s line of what was taken'
  }
  Test-WtGpuCase 'Fetched [W-WAIT-END]: A fetch that does not end in the wait is left to itself: the install downloads for itself, succeeds and leaves the fetch folder' {
    $c = New-WtFetched
    $held = [IO.File]::Open((Join-Path $c.State 'gpu-fetch.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
    try {
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last ('GPU install: done; ' + $worksText))
    } finally { $held.Dispose() }
    Assert-WtEqual (Get-WtDownloads -Case $c) 2 'Downloads of the two runs'
    Assert-WtEqual (Get-WtTaken -Case $c) 0 'gpu.log''s line of what was taken'
    Assert-WtEqual (@(Get-WtGpuLog -Case $c | Where-Object { $_.EndsWith('The -Fetch did not end in 10 seconds, so nothing of it is taken') }).Count) 1 'gpu.log''s line of the wait''s end'
    Assert-Wt (Test-Path -LiteralPath (Get-WtReady -Case $c)) 'gpu-fetch MUST be left while a fetch holds the lock'
    Assert-WtNoWork -Case $c
  }
  Test-WtGpuCase 'Fetched [W-CLEAN]: An install that has nothing to do removes the fetch folder, and while a fetch holds the lock it leaves it and does not wait' {
    $c = New-WtGpu -Smi (Get-WtSmiXml)
    $done = 'GPU install: done; ' + $worksText + '; nothing was changed'
    Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-fetch\x\a.txt') -Text 'x'
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last $done)
    Assert-WtNoFetchFolder -Case $c
    $half = Join-Path $c.State 'gpu-fetch\x\a.txt'
    Write-WtText -TestHome $testHome -Path $half -Text 'x'
    $held = [IO.File]::Open((Join-Path $c.State 'gpu-fetch.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
    try {
      $clock = [Diagnostics.Stopwatch]::StartNew()
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last $done)
      Assert-Wt ($clock.Elapsed.TotalSeconds -lt 60) 'An install with nothing to download MUST NOT wait for a fetch'
    } finally { $held.Dispose() }
    Assert-Wt (Test-Path -LiteralPath $half) 'gpu-fetch MUST be left while a fetch holds the lock'
  }
  Test-WtGpuCase 'Fetched [W-CHECK-FETCH]: A check answers the same whatever a fetch left or is doing, and changes nothing of it' {
    $missing = 'GPU check: failed; the NVIDIA driver is not installed'
    $c = New-WtGpu
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last $missing)
    [void](Assert-WtGpuFetch -Case $c)
    $folder = Join-Path $c.State 'gpu-fetch'
    $before = Get-WtSnapshot -Path $folder
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last $missing)
    $works = New-WtGpu -Smi (Get-WtSmiXml)
    $held = @(foreach ($case in @($c, $works)) { [IO.File]::Open((Join-Path $case.State 'gpu-fetch.lock'), 'OpenOrCreate', 'ReadWrite', 'None') })
    try {
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last $missing)
      [void](Assert-WtGpuRun -Case $works -Arguments @('-Check', '-Gpu', 'l4') -Exit 0 -Last ('GPU check: passed; ' + $worksText))
    } finally {
      foreach ($one in $held) { $one.Dispose() }
    }
    Assert-WtEqual (Get-WtSnapshot -Path $folder) $before 'gpu-fetch'
  }

  # --- The arguments -------------------------------------------------------------------------------------------------------------
  Test-WtGpuCase 'Arguments: Anything but one of -Check, -Install and -Fetch and at most one known -Gpu is exit 2 with one line on stderr, nothing done' {
    $c = New-WtGpu -Smi (Get-WtSmiXml) -NoState
    foreach ($words in @(@(), @('-Check', '-Install'), @('-Install', '-Install'), @('-Gpu', 'l4'), @('-Install', '-Gpu'), @('-Install', '-Gpu', 't4'), @('-Install', '-Gpu', 'l4', '-Gpu', 'l4'), @('-Install', '-Force'), @('Install'), @('-Fetch', '-Install'), @('-Fetch', '-Check'), @('-Fetch', '-Fetch'))) {
      $r = Invoke-WtGpu -Case $c -Arguments $words
      Assert-Wt ($r.ExitCode -eq 2) ("Arguments '{0}' MUST exit 2. {1}" -f ($words -join ' '), (Format-WtRun $r))
      # The line names the three forms.
      $said = $r.Stderr.TrimEnd("`r", "`n")
      Assert-Wt ($said -cmatch '\Aagentspace-gpu: give [^\r\n]*; nothing was done\z' -and $said.Contains('-Check') -and $said.Contains('-Install') -and $said.Contains('-Fetch')) ('The usage line. ' + (Format-WtRun $r))
      Assert-WtEqual $r.Stdout.Trim() '' 'stdout'
    }
    Assert-Wt (-not (Test-Path -LiteralPath $c.State)) 'A refused run MUST NOT make the state folder'
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'smi-calls.txt').Count) 0 'nvidia-smi''s starts'
  }

  # --- The seam --------------------------------------------------------------------------------------------------------------------
  $gpuNames = @('AGENTSPACE_GPU_STATE', 'AGENTSPACE_GPU_FACTS')
  foreach ($only in @(0, 1)) {
    $onlyCopy = $only
    Test-WtGpuCase ("Seam: Only {0} set is refused, nothing done" -f $gpuNames[$only]) {
      $c = New-WtGpu -Installs (Get-WtSmiXml)
      $all = @{ AGENTSPACE_GPU_STATE = $c.State; AGENTSPACE_GPU_FACTS = $c.FactsPath }
      $seam = @{ AGENTSPACE_GPU_STATE = $null; AGENTSPACE_GPU_FACTS = $null }
      $seam[$gpuNames[$onlyCopy]] = $all[$gpuNames[$onlyCopy]]
      $before = Get-WtSnapshot -Path $c.Dir
      $r = Invoke-WtGpu -Case $c -Arguments @('-Install') -Seam $seam
      Assert-WtSeamRefusal -Result $r -ScriptName $scriptName -Variables $gpuNames
      Assert-WtEqual $r.Stdout.Trim() '' 'stdout'
      Assert-WtEqual (Get-WtSnapshot -Path $c.Dir) $before 'The case folder'
    }
  }
  Test-WtGpuCase 'Seam: Facts that are missing, are no JSON or hold a member that is missing or of another kind are refused, nothing done' {
    foreach ($bad in @('missing', 'text', 'no-boot', 'devices', 'free_bytes', 'sha256', 'setup')) {
      $c = New-WtGpu -Installs (Get-WtSmiXml)
      if ($bad -eq 'missing') { Remove-WtFile -TestHome $testHome -Path $c.FactsPath }
      elseif ($bad -eq 'text') { Write-WtText -TestHome $testHome -Path $c.FactsPath -Text '{"boot": 1' }
      else {
        if ($bad -eq 'no-boot') { $c.Facts.Remove('boot') }
        elseif ($bad -eq 'setup') { $c.Facts['setup'] = '..\setup.cmd' }
        else { $c.Facts[$bad] = 'x' }
        Write-WtJson -TestHome $testHome -Path $c.FactsPath -Object $c.Facts
      }
      $before = Get-WtSnapshot -Path $c.Dir
      $r = Invoke-WtGpu -Case $c -Arguments @('-Install')
      Assert-Wt ($r.ExitCode -eq 1) ("Facts bad by '{0}' MUST exit 1. {1}" -f $bad, (Format-WtRun $r))
      Assert-WtEqual ($r.Stderr.TrimEnd("`r", "`n")) ($scriptName + ': ' + $c.FactsPath + ' cannot be read as the test''s facts; nothing was done') 'stderr'
      Assert-WtEqual $r.Stdout.Trim() '' 'stdout'
      Assert-WtEqual (Get-WtSnapshot -Path $c.Dir) $before 'The case folder'
    }
  }

  # --- What no run here reaches: the text --------------------------------------------------------------------------------------------
  $tokens = $null
  $parseErrors = $null
  $ast = [System.Management.Automation.Language.Parser]::ParseFile($scriptPath, [ref]$tokens, [ref]$parseErrors)
  $code = (@($tokens | Where-Object { $_.Kind -ne [System.Management.Automation.Language.TokenKind]::Comment } | ForEach-Object { $_.Text }) -join ' ')
  Test-WtGpuCase 'Pin (text): The version, release, file, SHA-256 and base are constants assigned once, and are operator.md''s table' {
    $spec = (Read-WtText -Path (Join-Path $script:WtRepoRoot 'docs\operator.md')) -replace "`r`n", "`n"
    $m = [regex]::Match($spec, '(?s)\n### The NVIDIA driver on a GPU host\n(.*?)\n### ')
    Assert-Wt $m.Success 'operator.md MUST have the section "The NVIDIA driver on a GPU host"'
    foreach ($row in @(@('GpuDriverVersion', 'Version', '^\d+\.\d+$'), @('GpuDriverRelease', 'Release', '^grid-\d+\.\d+$'), @('GpuDriverFile', 'File', '^\d+\.\d+_grid_.*server2025.*\.exe$'), @('GpuDriverSha256', 'SHA-256', '^[0-9a-f]{64}$'), @('GpuDriverBase', 'Base', '^https://[a-z0-9.-]+$'))) {
      $name = $row[0]
      $set = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and $n.Left -is [System.Management.Automation.Language.VariableExpressionAst] -and $n.Left.VariablePath.UserPath -ieq $name }, $true))
      Assert-WtEqual $set.Count 1 ('Assignments of $' + $name)
      $value = [string]$set[0].Right.Expression.Value
      Assert-Wt ($value -cmatch $row[2]) ('${0} is not of its form: {1}' -f $name, $value)
      $cell = [regex]::Match($m.Groups[1].Value, ('(?m)^\| ' + [regex]::Escape($row[1]) + ' \| `([^`]+)` \|'))
      Assert-Wt $cell.Success ('operator.md''s table MUST have the row {0}' -f $row[1])
      Assert-WtEqual $value $cell.Groups[1].Value ('$' + $name + ', against operator.md''s table')
    }
    Assert-Wt ($code -notmatch '(?i)latest') 'The script MUST NOT name latest/'
  }
  Test-WtGpuCase 'Host (text): The download''s limits are install.ps1''s, -Check''s limits stay under 60 seconds, and the setup is waited for with no limit' {
    Assert-Wt ($ast.Extent.Text.Contains('$download = @{ UseBasicParsing = $true; Uri = $url; OutFile = $packagePath; TimeoutSec = 600; OperationTimeoutSeconds = 60 }')) 'The download''s call'
    foreach ($want in @('$cimLimitSeconds = 15', '$programLimitSeconds = 3', '$smiLimitSeconds = 30', '$stopLimitSeconds = 5', '$checkWaitSeconds = 60', '$gpuNeededGiB = 8', '$downloadTries = 3', '$fetchWaitSeconds = 300')) {
      Assert-Wt (@($ast.EndBlock.Statements | Where-Object { $_.Extent.Text -ceq $want }).Count -eq 1) ('The script MUST set {0} at its top level' -f $want)
    }
    # What -Check can wait for is the first four together, 53 seconds, and 1 more for a second query's least time.
    Assert-Wt ($ast.Extent.Text.Contains('return ((Get-AgentspaceGpuWorkProgram $programLimitSeconds) -ne '''')')) '-Check''s search for a program in gpu-work MUST have its limit'
    $queries = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -like '*Cim*' -and $n.GetCommandName() -ne 'Get-AgentspaceCim' }, $true) | ForEach-Object { $_.Extent.Text })
    Assert-WtEqual ($queries -join '|') 'Get-CimInstance -ClassName $ClassName -OperationTimeoutSec ([Math]::Max(1, $script:cimLimitSeconds))' 'The queries, one place that makes them all'
    $install = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq 'Install-AgentspaceGpuDriver' }, $true))
    Assert-WtEqual $install.Count 1 'Install-AgentspaceGpuDriver''s definitions'
    $waits = @($install[0].FindAll({ param($n) $n -is [System.Management.Automation.Language.InvokeMemberExpressionAst] -and [string]$n.Member.Value -in @('WaitForExit', 'Kill') }, $true) | ForEach-Object { $_.Extent.Text })
    Assert-WtEqual ($waits -join '|') '$process.WaitForExit()' 'The setup program''s waits and stops'
  }
  Test-WtGpuCase 'Host (function) [W-SEARCH-LIMIT]: The search for a program in gpu-work ends at its limit and says so, as it does of a folder that cannot be read, and looks at nothing when there is no gpu-work' {
    $search = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq 'Get-AgentspaceGpuWorkProgram' }, $true))
    Assert-WtEqual $search.Count 1 'Get-AgentspaceGpuWorkProgram''s definitions'
    . ([scriptblock]::Create($search[0].Extent.Text))
    $workDir = Join-Path (New-WtCase -TestHome $testHome) 'gpu-work'
    Assert-WtEqual (Get-AgentspaceGpuWorkProgram 0) '' 'With no gpu-work'
    Write-WtText -TestHome $testHome -Path (Join-Path $workDir 'x\a.txt') -Text 'x'
    Assert-WtEqual (Get-AgentspaceGpuWorkProgram) '' 'With no limit'
    $said = ''
    try { [void](Get-AgentspaceGpuWorkProgram 0) } catch { $said = [string]$_.Exception.Message }
    Assert-WtEqual $said ('what runs from ' + $workDir + ' could not be read in 0 seconds') 'Past its limit'
    # The list as Windows gives it, and then an error of a folder in it.
    function Get-ChildItem {
      [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSAvoidOverwritingBuiltInCmdlets', '', Justification = 'A stand-in for a folder that cannot be read')]
      [CmdletBinding()]
      param($LiteralPath, [switch]$Recurse, [switch]$Force, [switch]$File)
      Microsoft.PowerShell.Management\Get-ChildItem @PSBoundParameters
      $PSCmdlet.WriteError([Management.Automation.ErrorRecord]::new($fault, 'StandIn', 'ReadError', $null))
    }
    $fault = [IO.DirectoryNotFoundException]::new('gone')
    Assert-WtEqual (Get-AgentspaceGpuWorkProgram) '' 'With a folder that went away meanwhile'
    $fault = [UnauthorizedAccessException]::new('denied')
    $said = try { Get-AgentspaceGpuWorkProgram } catch { [string]$_.Exception.Message }
    Assert-WtEqual $said ('what runs from ' + $workDir + ' could not be read: denied') 'With a folder that cannot be read'
  }
  Test-WtGpuCase 'Host (text) [W-ASK-KINDS]: An install and a fetch ask again for every failure one more ask can change, and for a driver that is not there only after the setup' {
    $kinds = @($ast.EndBlock.Statements | Where-Object { $_.Extent.Text -clike '$askAgainKinds =*' } | ForEach-Object { $_.Extent.Text })
    Assert-WtEqual ($kinds -join '|') '$askAgainKinds = @(''license'', ''no-gpu'', ''no-answer'', ''exit'', ''unreadable'')' 'The kinds'
    $asks = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -eq 'Wait-AgentspaceGpuCheck' }, $true) | ForEach-Object { $_.Extent.Text })
    Assert-WtEqual ($asks -join '|') 'Wait-AgentspaceGpuCheck ($askAgainKinds + ''not-installed'')|Wait-AgentspaceGpuCheck $askAgainKinds|Wait-AgentspaceGpuCheck $askAgainKinds' 'The asks, after the setup, before a download and before a fetch'
  }
  Test-WtGpuCase 'Host (text): Every program is named by its full path, and nothing restarts the host' {
    foreach ($want in @('C:\Windows\System32\nvidia-smi.exe', 'C:\Windows\System32\tar.exe', 'C:\ProgramData\agentspace')) {
      Assert-Wt ($code.Contains("'" + $want + "'")) ('The script MUST name {0}' -f $want)
    }
    Assert-Wt ($code -notmatch '(?i)shutdown|Restart-Computer|Stop-Computer') 'The script MUST NOT restart the host'
    Assert-Wt ($code -notmatch '(?i)Windows\\Temp') 'The script MUST NOT name C:\Windows\Temp'
  }

  Test-WtCase ('Seam: Nothing was written outside the throwaway home' + $(if ($Shard -gt 0) { ', by part ' + $Shard })) { Assert-WtRealMarkUnchanged -Before $realBefore }
} finally {
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
