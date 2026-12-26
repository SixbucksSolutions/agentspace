#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Tests box/windows/agentspace-gpu.ps1 (E1.15-T01-S04, #0547; D206 N1, N2, N4, N5), written from
# docs/operator.md, "The NVIDIA driver on a GPU host" and "The tests' seams". Every case asserts the exit
# code and the last line of stdout, which is the script's answer.
#
# Seams (operator.md, The tests' seams): AGENTSPACE_GPU_STATE, the state folder, and AGENTSPACE_GPU_FACTS, a
# JSON file with boot, devices, free_bytes, smi, package, sha256 and setup. Without both, the script would act
# on the laptop, which may have an NVIDIA GPU of its own, so every run here sets both, or one alone to be
# refused, and test-agentspace-guard.ps1 alone runs it with neither.
#
# The stand-ins, each a .cmd that finds its case's folder in WT_GPU_CASE:
# - nvidia-smi: records its arguments in smi-calls.txt, prints answer.xml, exits with exit-code.txt's number,
#   and, when next.xml is there, makes it the answer of its next call.
# - The setup program: records its arguments, its folder and what is in gpu-work in setup-*.txt, puts the files
#   of installs\ in place as the driver it installs, and exits with setup-exit.txt's number.
# The package is a real archive, made once with Windows' tar.exe, so the unpack is really run.
#
# A case whose name carries [W-NAME] is meant to fail on that plant. A plant proof gives a planted copy under
# target\s04\planted-* as -ScriptDir, and -Only for the case. The script's folder is -ScriptDir (default:
# box/windows beside this folder).
param([string]$ScriptDir = '', [string]$Only = '')

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only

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

# One GPU of an answer. $License $null leaves the license's element out.
function Get-WtGpuXml {
  param([string]$Name = 'NVIDIA L4', [AllowNull()]$License = 'Licensed (Expiry: N/A)')
  $status = if ($null -eq $License) { '' } else { "<license_status>$License</license_status>" }
  return "<gpu id=`"00000000:00:00.0`"><product_name>$Name</product_name><vgpu_software_licensed_product><licensed_product_name>$vws</licensed_product_name>$status</vgpu_software_licensed_product></gpu>"
}

# A whole answer, in the form nvidia-smi -q -x gave on a g6 (its DOCTYPE included).
function Get-WtSmiXml {
  param([string[]]$Gpus = @((Get-WtGpuXml)), [string]$Version = $pinVersion, [string]$Dtd = 'nvsmi_device_v13.dtd')
  return "<?xml version=`"1.0`" ?>`n<!DOCTYPE nvidia_smi_log SYSTEM `"$Dtd`">`n<nvidia_smi_log>`n<driver_version>$Version</driver_version>`n<attached_gpus>$($Gpus.Count)</attached_gpus>`n$($Gpus -join "`n")`n</nvidia_smi_log>`n"
}

$smiCmd = "@echo off`r`n" +
  ">>`"%WT_GPU_CASE%\smi-calls.txt`" echo [%*]`r`n" +
  "if exist `"%~dp0hang.txt`" ping -n 40 127.0.0.1 >nul`r`n" +
  "if exist `"%~dp0noise.txt`" type `"%~dp0noise.txt`" 1>&2`r`n" +
  "type `"%~dp0answer.xml`"`r`n" +
  "set /p CODE=<`"%~dp0exit-code.txt`"`r`n" +
  "if exist `"%~dp0next.xml`" move /y `"%~dp0next.xml`" `"%~dp0answer.xml`" >nul`r`n" +
  "exit /b %CODE%`r`n"
$setupCmd = "@echo off`r`n" +
  ">>`"%WT_GPU_CASE%\setup-calls.txt`" echo [%*]`r`n" +
  ">`"%WT_GPU_CASE%\setup-folder.txt`" echo %CD%`r`n" +
  "dir /b `"%~dp0..`" >`"%WT_GPU_CASE%\setup-work.txt`"`r`n" +
  "if exist `"%WT_GPU_CASE%\installs`" copy /y `"%WT_GPU_CASE%\installs\*`" `"%WT_GPU_CASE%\smi`" >nul`r`n" +
  "set /p CODE=<`"%WT_GPU_CASE%\setup-exit.txt`"`r`n" +
  "exit /b %CODE%`r`n"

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
  return Invoke-WtScript -TestHome $testHome -ScriptPath $scriptPath -Seam $Seam -Arguments $Arguments
}

# Runs the script and asserts its exit code, its last line whole and an empty stderr. Returns the run.
function Assert-WtGpuRun {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string[]]$Arguments, [Parameter(Mandatory)][int]$Exit, [Parameter(Mandatory)][string]$Last)
  $r = Invoke-WtGpu -Case $Case -Arguments $Arguments
  $lines = @(Get-WtLines -Text $r.Stdout)
  $got = if ($lines.Count -gt 0) { $lines[-1] } else { '' }
  Assert-Wt ($r.ExitCode -eq $Exit -and $got -ceq $Last) ("Expected exit {0} and the last line '{1}'. {2}" -f $Exit, $Last, (Format-WtRun $r))
  Assert-WtEqual $r.Stderr.Trim() '' 'stderr'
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
  Test-WtCase 'Check: No NVIDIA device and none asked passes, in one line' {
    $r = Assert-WtGpuRun -Case (New-WtGpu -Devices @()) -Arguments @('-Check') -Exit 0 -Last 'GPU check: passed; this host has no NVIDIA device'
    Assert-WtEqual (@(Get-WtLines -Text $r.Stdout).Count) 1 'stdout''s lines'
  }
  Test-WtCase 'Check: No NVIDIA device, another maker''s there, and an L4 asked fails and says so' {
    [void](Assert-WtGpuRun -Case (New-WtGpu -Devices @($amdDevice)) -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last 'GPU check: failed; this host has no NVIDIA device, and an NVIDIA L4 was asked')
  }
  Test-WtCase 'Check: An NVIDIA device with no driver fails, whether nvidia-smi''s path holds nothing or none is given' {
    [void](Assert-WtGpuRun -Case (New-WtGpu) -Arguments @('-Check') -Exit 10 -Last 'GPU check: failed; the NVIDIA driver is not installed')
    [void](Assert-WtGpuRun -Case (New-WtGpu -Change @{ smi = $null }) -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last 'GPU check: failed; the NVIDIA driver is not installed')
  }
  Test-WtCase 'Check: The asked L4, licensed, passes, and nvidia-smi is given -q -x once' {
    $c = New-WtGpu -Smi (Get-WtSmiXml)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Check', '-Gpu', 'l4') -Exit 0 -Last ('GPU check: passed; ' + $worksText))
    Assert-WtEqual ((Get-WtRecord -Case $c -Name 'smi-calls.txt') -join '|') '[-q -x]' 'nvidia-smi''s calls'
  }
  Test-WtCase 'Check: Any licensed GPU passes when none was asked' {
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -Name 'NVIDIA A10G')))) -Arguments @('-Check') -Exit 0 -Last ('GPU check: passed; NVIDIA A10G, driver 621.40, licensed as ' + $vws))
  }
  Test-WtCase 'Check: The model is trimmed and read in any case, and an L40S passes for l40s' {
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -Name 'NVIDIA L40S')))) -Arguments @('-check', '-GPU', ' L40S ') -Exit 0 -Last ('GPU check: passed; NVIDIA L40S, driver 621.40, licensed as ' + $vws))
  }
  Test-WtCase 'Check [W-PREFIX]: An L40S does not pass for l4' {
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -Name 'NVIDIA L40S')))) -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last 'GPU check: failed; nvidia-smi lists NVIDIA L40S and not the asked NVIDIA L4')
  }
  Test-WtCase 'Check: An L4 does not pass for l40s' {
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml)) -Arguments @('-Check', '-Gpu', 'l40s') -Exit 10 -Last 'GPU check: failed; nvidia-smi lists NVIDIA L4 and not the asked NVIDIA L40S')
  }
  Test-WtCase 'Check [W-UNLICENSED]: An Unlicensed GPU fails' {
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -License 'Unlicensed (Unrestricted)')))) -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last 'GPU check: failed; the license of the NVIDIA L4 reads Unlicensed (Unrestricted)')
  }
  Test-WtCase 'Check: A license in another case, an empty one and one not given each fail' {
    foreach ($pair in @(@('licensed', 'licensed'), @('', 'nothing'), @($null, 'nothing'))) {
      [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -License $pair[0])))) -Arguments @('-Check') -Exit 10 -Last ('GPU check: failed; the license of the NVIDIA L4 reads ' + $pair[1]))
    }
  }
  Test-WtCase 'Check: Of two GPUs, the license read is the asked one''s own' {
    $two = Get-WtSmiXml -Gpus @((Get-WtGpuXml -Name 'NVIDIA L40S'), (Get-WtGpuXml -License 'Unlicensed'))
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi $two) -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last 'GPU check: failed; the license of the NVIDIA L4 reads Unlicensed')
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi $two) -Arguments @('-Check', '-Gpu', 'l40s') -Exit 0 -Last ('GPU check: passed; NVIDIA L40S, driver 621.40, licensed as ' + $vws))
  }
  Test-WtCase 'Check: A driver at another version than the pin passes, and the line names both' {
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Version '610.00')) -Arguments @('-Check', '-Gpu', 'l4') -Exit 0 -Last ('GPU check: passed; NVIDIA L4, driver 610.00 (the pin is 621.40), licensed as ' + $vws))
  }
  Test-WtCase 'Check: nvidia-smi exiting 9 fails with its number, whatever it printed' {
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml) -SmiExit 9) -Arguments @('-Check') -Exit 10 -Last 'GPU check: failed; nvidia-smi exited 9')
  }
  Test-WtCase 'Check: An answer that is no XML, another document or empty cannot be read' {
    foreach ($bad in @('No devices were found', '<other><gpu/></other>', '')) {
      [void](Assert-WtGpuRun -Case (New-WtGpu -Smi $bad) -Arguments @('-Check') -Exit 10 -Last 'GPU check: failed; nvidia-smi''s answer could not be read')
    }
  }
  Test-WtCase 'Check: An answer that lists no GPU fails, and names the asked one' {
    $none = '<?xml version="1.0" ?><nvidia_smi_log><driver_version>621.40</driver_version></nvidia_smi_log>'
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi $none) -Arguments @('-Check') -Exit 10 -Last 'GPU check: failed; nvidia-smi lists no GPU')
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi $none) -Arguments @('-Check', '-Gpu', 'l4') -Exit 10 -Last 'GPU check: failed; nvidia-smi lists no GPU, and an NVIDIA L4 was asked')
  }
  Test-WtCase 'Check [W-DTD]: The answer''s DOCTYPE is not fetched' {
    # A DTD that cannot be parsed, by an address that can be opened: a reader that fetched it would fail.
    $dtd = Join-Path (New-WtCase -TestHome $testHome) 'planted.dtd'
    Write-WtText -TestHome $testHome -Path $dtd -Text '<!ELEMENT broken'
    [void](Assert-WtGpuRun -Case (New-WtGpu -Smi (Get-WtSmiXml -Dtd ([Uri]::new($dtd)).AbsoluteUri)) -Arguments @('-Check') -Exit 0 -Last ('GPU check: passed; ' + $worksText))
  }
  Test-WtCase 'Check: A long answer beside a long stderr is read whole' {
    $long = (Get-WtSmiXml) -replace '</nvidia_smi_log>', ('<pad>' + ('x' * 400000) + '</pad></nvidia_smi_log>')
    $c = New-WtGpu -Smi $long
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Smi 'noise.txt') -Text (("noise`r`n") * 40000)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Check') -Exit 0 -Last ('GPU check: passed; ' + $worksText))
  }
  Test-WtCase 'Check: An nvidia-smi that never answers is stopped with its children, and fails' {
    $c = New-WtGpu -Smi (Get-WtSmiXml)
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Smi 'hang.txt') -Text 'x'
    $clock = [Diagnostics.Stopwatch]::StartNew()
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Check') -Exit 10 -Last 'GPU check: failed; nvidia-smi gave no answer in 8 seconds')
    Assert-Wt ($clock.Elapsed.TotalSeconds -lt 30) 'The run MUST end soon after its limit, not when nvidia-smi does'
    $left = @(Get-CimInstance -ClassName Win32_Process -Filter "Name = 'cmd.exe'" | Where-Object { $null -ne $_.CommandLine -and $_.CommandLine.Contains($c.Smi) })
    Assert-WtEqual $left.Count 0 'The stand-in''s processes still running'
  }
  Test-WtCase 'Check: It changes nothing, passed or failed: no state folder made, and one that is there left as it was' {
    $c = New-WtGpu -Smi (Get-WtSmiXml) -NoState
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Check') -Exit 0 -Last ('GPU check: passed; ' + $worksText))
    Assert-Wt (-not (Test-Path -LiteralPath $c.State)) 'A check MUST NOT make the state folder'
    foreach ($license in @('Licensed', 'Unlicensed')) {
      $c = New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -License $license)))
      Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-restart') -Text "1`n"
      Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-work\left') -Text 'x'
      $before = Get-WtSnapshot -Path $c.State
      [void](Invoke-WtGpu -Case $c -Arguments @('-Check'))
      Assert-WtEqual (Get-WtSnapshot -Path $c.State) $before 'The state folder'
    }
  }

  # --- -Install: what needs no install ----------------------------------------------------------------------------
  Test-WtCase 'Install: No NVIDIA device and none asked is done, with nothing installed' {
    $c = New-WtGpu -Devices @()
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 0 -Last 'GPU install: done; this host has no NVIDIA device, so nothing was installed')
    Assert-WtNoSetup -Case $c
  }
  Test-WtCase 'Install: No NVIDIA device and an L4 asked fails, with nothing installed' {
    $c = New-WtGpu -Devices @()
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 1 -Last 'GPU install: failed; this host has no NVIDIA device, and an NVIDIA L4 was asked')
    Assert-WtNoSetup -Case $c
    Assert-WtMarker -Case $c -Present $false
  }
  Test-WtCase 'Install [W-DOWNLOAD]: A driver that works already is done with nothing changed and no download' {
    $c = New-WtGpu -Smi (Get-WtSmiXml)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last ('GPU install: done; ' + $worksText + '; nothing was changed'))
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
    Assert-WtNoSetup -Case $c
    Assert-WtEqual ((Get-WtNames -Path $c.State) -join ',') 'gpu.log' 'The state folder'
  }
  Test-WtCase 'Install: A driver that works at another version than the pin is kept, with no room on C: at all, and the line names both' {
    $c = New-WtGpu -Smi (Get-WtSmiXml -Version '610.00') -Free 0
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 0 -Last ('GPU install: done; NVIDIA L4, driver 610.00 (the pin is 621.40), licensed as ' + $vws + '; nothing was changed'))
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
  }
  Test-WtCase 'Install: A license that is not ready yet is asked for again, and then nothing is downloaded' {
    $c = New-WtGpu -Smi (Get-WtSmiXml -Gpus @((Get-WtGpuXml -License 'Unlicensed'))) -SmiNext (Get-WtSmiXml)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last ('GPU install: done; ' + $worksText + '; nothing was changed'))
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'smi-calls.txt').Count) 2 'nvidia-smi''s calls'
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
  }

  # --- -Install: the room, the download, the hash and the unpack --------------------------------------------------------
  Test-WtCase 'Install [W-ROOM]: One byte under 8 GiB free on C: fails before any download, naming what it has and needs' {
    $c = New-WtGpu -Free (8 * $gib - 1) -Installs (Get-WtSmiXml)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 1 -Last 'GPU install: failed; C: has 7.9 GB free, and the driver''s install needs 8 GB; nothing was downloaded')
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
    Assert-WtNoSetup -Case $c
  }
  Test-WtCase 'Install: A download that fails is tried 3 times, and then the install fails' {
    $c = New-WtGpu -Change @{ package = $null }
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 1 -Last 'GPU install: failed; the driver 621.40 could not be downloaded in 3 tries: the facts give a failed download')
    Assert-WtEqual (Get-WtDownloads -Case $c) 3 'Downloads'
    Assert-WtNoSetup -Case $c
    Assert-WtMarker -Case $c -Present $false
  }
  Test-WtCase 'Install [W-HASH]: A package whose SHA-256 is not the pinned one is removed and never opened' {
    $pinned = '0' * 64
    $c = New-WtGpu -Installs (Get-WtSmiXml) -Change @{ sha256 = $pinned }
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 1 -Last ("GPU install: failed; the driver's package has SHA-256 {0}, not the pinned {1}; it was removed and nothing was installed" -f $script:WtPackageHash, $pinned))
    Assert-WtEqual (Get-WtDownloads -Case $c) 1 'Downloads'
    Assert-WtNoSetup -Case $c
  }
  Test-WtCase 'Install: A package with the pinned hash that is no archive fails at the unpack' {
    $bad = Join-Path (New-WtCase -TestHome $testHome) 'bad.exe'
    Write-WtText -TestHome $testHome -Path $bad -Text 'no archive at all'
    $c = New-WtGpu -Change @{ package = $bad; sha256 = (Get-FileHash -LiteralPath $bad -Algorithm SHA256).Hash.ToLowerInvariant() }
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 1 -Last 'GPU install: failed; the driver''s package could not be unpacked: tar exited 1, and nothing was installed')
    Assert-WtNoSetup -Case $c
  }
  Test-WtCase 'Install: A package with no setup program in it fails, naming the program' {
    $c = New-WtGpu -Change @{ setup = 'other.cmd' }
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 1 -Last 'GPU install: failed; the driver''s package holds no other.cmd, and nothing was installed')
    Assert-WtNoSetup -Case $c
  }

  # --- -Install: the setup and its answers -------------------------------------------------------------------------------
  Test-WtCase 'Install: With exactly 8 GiB free, the setup is run once with its three arguments in its own unpacked folder, and the driver then works' {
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
  Test-WtCase 'Install: After a setup that exits 0, a license that comes a moment later is waited for' {
    $c = New-WtGpu -Installs (Get-WtSmiXml -Gpus @((Get-WtGpuXml -License 'Unlicensed'))) -InstallsNext (Get-WtSmiXml)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 0 -Last ('GPU install: done; ' + $worksText))
    Assert-WtNoWork -Case $c
  }
  Test-WtCase 'Install: After a setup that exits 0, another model than the asked one is a failure and asks for no restart' {
    $c = New-WtGpu -Installs (Get-WtSmiXml -Gpus @((Get-WtGpuXml -Name 'NVIDIA L40S')))
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 1 -Last 'GPU install: failed; the driver is installed, and nvidia-smi lists NVIDIA L40S and not the asked NVIDIA L4')
    Assert-WtNoWork -Case $c
    Assert-WtMarker -Case $c -Present $false
  }
  Test-WtCase 'Install [W-3010]: After a setup that exits 0, a license that never comes needs a restart, exit 3010, and the marker is written' {
    $c = New-WtGpu -Installs (Get-WtSmiXml -Gpus @((Get-WtGpuXml -License 'Unlicensed')))
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 3010 -Last 'GPU install: restart needed; the driver is installed, and the license of the NVIDIA L4 reads Unlicensed')
    Assert-WtNoWork -Case $c
    Assert-WtMarker -Case $c -Present $true
  }
  Test-WtCase 'Install [W-3010]: After a setup that exits 0, an nvidia-smi that is not there yet needs a restart' {
    $c = New-WtGpu
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 3010 -Last 'GPU install: restart needed; the driver is installed, and the NVIDIA driver is not installed')
    Assert-WtMarker -Case $c -Present $true
  }
  Test-WtCase 'Install [W-3010]: A setup that exits 1 needs a restart, even with a driver that answers' {
    $c = New-WtGpu -Installs (Get-WtSmiXml) -SetupExit 1
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install', '-Gpu', 'l4') -Exit 3010 -Last 'GPU install: restart needed; NVIDIA''s setup exited 1, which asks for a restart')
    Assert-WtNoWork -Case $c
    Assert-WtMarker -Case $c -Present $true
  }
  Test-WtCase 'Install: Any other exit of the setup is a failure, with its number in decimal and hex' {
    foreach ($pair in @(@(-522190748, '-522190748 (0xE0E00064)'), @(2, '2 (0x00000002)'))) {
      $c = New-WtGpu -Installs (Get-WtSmiXml) -SetupExit $pair[0]
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 1 -Last ('GPU install: failed; NVIDIA''s setup exited ' + $pair[1]))
      Assert-WtNoWork -Case $c
      Assert-WtMarker -Case $c -Present $false
    }
  }

  # --- -Install: the restart that is still to come ---------------------------------------------------------------------------
  Test-WtCase 'Restart [W-MARKER]: A second install before the restart answers 3010 again and starts nothing' {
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
  Test-WtCase 'Restart: A marker written exactly at this boot''s start counts, and one from a second before does not' {
    $c = New-WtGpu -Smi (Get-WtSmiXml)
    Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-restart') -Text "$bootUnix`n" -WrittenUnix $bootUnix
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 3010 -Last 'GPU install: restart needed; an earlier install in this boot asked for it, so nothing was started')
    $c = New-WtGpu -Smi (Get-WtSmiXml)
    Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-restart') -Text "$bootUnix`n" -WrittenUnix ($bootUnix - 1)
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 0 -Last ('GPU install: done; ' + $worksText + '; nothing was changed'))
    Assert-WtMarker -Case $c -Present $false
  }
  Test-WtCase 'Restart: A host with no NVIDIA device answers so, whatever the marker says' {
    $c = New-WtGpu -Devices @()
    Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-restart') -Text "$(Get-WtUnixNow)`n"
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 0 -Last 'GPU install: done; this host has no NVIDIA device, so nothing was installed')
  }

  # --- gpu-work left by an install cut short -----------------------------------------------------------------------------------
  Test-WtCase 'Work folder: One left by an install cut short is removed, and nothing of it is used' {
    $c = New-WtGpu -Installs (Get-WtSmiXml)
    Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-work\x\old.txt') -Text 'x'
    Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'gpu-work\old.txt') -Text 'x'
    [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 0 -Last ('GPU install: done; ' + $worksText))
    Assert-WtEqual ((Get-WtRecord -Case $c -Name 'setup-work.txt') -join ',') 'x' 'gpu-work while the setup runs'
    Assert-WtNoWork -Case $c
  }
  Test-WtCase 'Work folder: One that is in use fails the install before any download' {
    $c = New-WtGpu -Installs (Get-WtSmiXml)
    $heldPath = Join-Path $c.State 'gpu-work\held.txt'
    Write-WtText -TestHome $testHome -Path $heldPath -Text 'x'
    $held = [IO.File]::Open($heldPath, 'Open', 'Read', 'None')
    try {
      [void](Assert-WtGpuRun -Case $c -Arguments @('-Install') -Exit 1 -Last ('GPU install: failed; ' + (Join-Path $c.State 'gpu-work') + ' is in use, so another install may be running; nothing was installed'))
    } finally {
      $held.Dispose()
    }
    Assert-WtEqual (Get-WtDownloads -Case $c) 0 'Downloads'
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'setup-calls.txt').Count) 0 'The setup program''s starts'
  }

  # --- The arguments -------------------------------------------------------------------------------------------------------------
  Test-WtCase 'Arguments: Anything but one of -Check and -Install and at most one known -Gpu is exit 2 with one line on stderr, nothing done' {
    $c = New-WtGpu -Smi (Get-WtSmiXml) -NoState
    foreach ($words in @(@(), @('-Check', '-Install'), @('-Install', '-Install'), @('-Gpu', 'l4'), @('-Install', '-Gpu'), @('-Install', '-Gpu', 't4'), @('-Install', '-Gpu', 'l4', '-Gpu', 'l4'), @('-Install', '-Force'), @('Install'))) {
      $r = Invoke-WtGpu -Case $c -Arguments $words
      Assert-Wt ($r.ExitCode -eq 2) ("Arguments '{0}' MUST exit 2. {1}" -f ($words -join ' '), (Format-WtRun $r))
      Assert-WtEqual ($r.Stderr.TrimEnd("`r", "`n")) 'agentspace-gpu: give -Check or -Install, exactly one, and at most one -Gpu, l4 or l40s; nothing was done' 'stderr'
      Assert-WtEqual $r.Stdout.Trim() '' 'stdout'
    }
    Assert-Wt (-not (Test-Path -LiteralPath $c.State)) 'A refused run MUST NOT make the state folder'
    Assert-WtEqual (@(Get-WtRecord -Case $c -Name 'smi-calls.txt').Count) 0 'nvidia-smi''s starts'
  }

  # --- The seam --------------------------------------------------------------------------------------------------------------------
  $gpuNames = @('AGENTSPACE_GPU_STATE', 'AGENTSPACE_GPU_FACTS')
  foreach ($only in @(0, 1)) {
    $onlyCopy = $only
    Test-WtCase ("Seam: Only {0} set is refused, nothing done" -f $gpuNames[$only]) {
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
  Test-WtCase 'Seam: Facts that are missing, are no JSON or hold a member that is missing or of another kind are refused, nothing done' {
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
  Test-WtCase 'Pin (text): The version, release, file, SHA-256 and base are constants assigned once, and are operator.md''s table' {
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
  Test-WtCase 'Host (text): The download''s limits are install.ps1''s, nvidia-smi and the check have 60 seconds, and the setup is waited for with no limit' {
    Assert-Wt ($ast.Extent.Text.Contains('$download = @{ UseBasicParsing = $true; Uri = $url; OutFile = $packagePath; TimeoutSec = 600; OperationTimeoutSeconds = 60 }')) 'The download''s call'
    foreach ($want in @('$smiLimitSeconds = 60', '$checkWaitSeconds = 60', '$gpuNeededGiB = 8', '$downloadTries = 3')) {
      Assert-Wt (@($ast.EndBlock.Statements | Where-Object { $_.Extent.Text -ceq $want }).Count -eq 1) ('The script MUST set {0} at its top level' -f $want)
    }
    $install = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq 'Install-AgentspaceGpuDriver' }, $true))
    Assert-WtEqual $install.Count 1 'Install-AgentspaceGpuDriver''s definitions'
    $waits = @($install[0].FindAll({ param($n) $n -is [System.Management.Automation.Language.InvokeMemberExpressionAst] -and [string]$n.Member.Value -in @('WaitForExit', 'Kill') }, $true) | ForEach-Object { $_.Extent.Text })
    Assert-WtEqual ($waits -join '|') '$process.WaitForExit()' 'The setup program''s waits and stops'
  }
  Test-WtCase 'Host (text): Every program is named by its full path, and nothing restarts the host' {
    foreach ($want in @('C:\Windows\System32\nvidia-smi.exe', 'C:\Windows\System32\tar.exe', 'C:\ProgramData\agentspace')) {
      Assert-Wt ($code.Contains("'" + $want + "'")) ('The script MUST name {0}' -f $want)
    }
    Assert-Wt ($code -notmatch '(?i)shutdown|Restart-Computer|Stop-Computer') 'The script MUST NOT restart the host'
    Assert-Wt ($code -notmatch '(?i)Windows\\Temp') 'The script MUST NOT name C:\Windows\Temp'
  }

  Test-WtCase 'Seam: Nothing was written outside the throwaway home' { Assert-WtRealMarkUnchanged -Before $realBefore }
} finally {
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
