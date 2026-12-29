#Requires -Version 7
# RFC 2119 keywords; the capitals are load-bearing.
#
# On a Windows test host, once, as agent: installs what building agentspace needs (#0629, D238): Microsoft's C++ Build Tools
# (the x64 tools and the 10.0.26100 SDK, no IDE), and Rust 1.101.0 under C:\t, where the test user can use it. It also makes
# the empty folder C:\Projects\localswim, without which five operator tests cannot run.
#
# - It MUST NOT be run on a host unless its owner accepted Microsoft's license of the Build Tools for that host (D211 R6).
#   `windows-fleet.py make` asks for that by --license-accepted.
# - The installer is taken only when Microsoft signed it, and rustup-init only when its SHA-256 is the one its maker gives.
# - The work is done by a scheduled task of agent's, without a password, so an ssh connection that dies ends nothing. Run
#   again while it works, this file waits for the same task; run again when all is there, it installs nothing.
#
# Exit 0: all is there. 3: too little room on C:. 4: a download is not what its maker made. 5: an install is not whole.
# 6: no end in 45 minutes. 9: anything else. The log's last line, `STOP: ...`, says why.
param([switch]$Inside)
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
$folder = 'C:\relay'; $log = "$folder\t-tools.log"; $ended = "$folder\t-tools.exit"; $copy = "$folder\t-tools.ps1"; $task = 't-tools'
$rust = '1.101.0'; $cargo = 'C:\t\cargo\bin'
$vsUrl = 'https://download.visualstudio.microsoft.com/download/pr/9c7f87fc-cb71-46b9-8031-d25fdb20ff5a/dea6ceb162acfebec31d8e3b64f9e6b03dd7383cc43352061ea8d55217a71129/vs_BuildTools.exe'  # Build Tools 18.13.2
$ruUrl = 'https://static.rust-lang.org/rustup/archive/1.29.4/x86_64-pc-windows-msvc/rustup-init.exe'
$parts = 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64', 'Microsoft.VisualStudio.Component.Windows11SDK.26100'

if (-not $Inside) {
  # Over ssh: starts the task, or finds it at work, and waits for its end.
  [void][IO.Directory]::CreateDirectory($folder)
  $there = Get-ScheduledTask -TaskName $task -ErrorAction SilentlyContinue
  if (-not $there -or $there.State -ne 'Running') {
    Copy-Item -LiteralPath $PSCommandPath -Destination $copy -Force
    Remove-Item $log, $ended -Force -ErrorAction SilentlyContinue
    $pwsh = (Get-Process -Id $PID).Path
    $action = New-ScheduledTaskAction -Execute $pwsh -Argument "-NoProfile -NonInteractive -ExecutionPolicy Bypass -Command `"agentspace-touch '--' '$pwsh' -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $copy -Inside`""
    $who = New-ScheduledTaskPrincipal -UserId $env:USERNAME -LogonType S4U -RunLevel Highest
    $settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit (New-TimeSpan -Hours 2) -Priority 5
    [void](Register-ScheduledTask -TaskName $task -Action $action -Principal $who -Settings $settings -Force)
    Start-ScheduledTask -TaskName $task
  }
  $until = (Get-Date).AddMinutes(45); $gone = 0
  while (-not (Test-Path -LiteralPath $ended)) {
    if ((Get-Date) -gt $until) { 'STOP: No end in 45 minutes. The install MAY still run'; exit 6 }
    $gone = $(if ((Get-ScheduledTask -TaskName $task).State -eq 'Running') { 0 } else { $gone + 1 })
    if ($gone -gt 10) { if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log }; 'STOP: The install ended without a word'; exit 9 }
    Start-Sleep -Seconds 2
  }
  Start-Sleep -Milliseconds 500
  Get-Content -LiteralPath $log
  $code = [int][IO.File]::ReadAllText($ended)
  Unregister-ScheduledTask -TaskName $task -Confirm:$false
  exit $code
}

# In the task.
function Write-Line([string]$Text) { Add-Content -LiteralPath $log -Value $Text }
function Get-Clock { (Get-Date).ToString('h:mmtt').ToLower() }
function Get-Room { [math]::Round((Get-PSDrive C).Free / 1GB, 1) }
function Stop-Here([int]$Code, [string]$Why) { Write-Line "STOP: $Why"; $script:stopped = $Code; throw 'stopped' }
$finder = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
function Get-Vs { if (Test-Path $finder) { & $finder -products Microsoft.VisualStudio.Product.BuildTools -requires $parts -format json | ConvertFrom-Json | Select-Object -First 1 } }
function Test-Rust {
  if (-not (Test-Path "$cargo\rustup.exe")) { return $false }
  $has = "$(& "$cargo\rustup.exe" component list --toolchain $rust --installed 2>$null)"
  $LASTEXITCODE -eq 0 -and $has -match 'rustc' -and $has -match 'cargo' -and $has -match 'clippy' -and $has -match 'rustfmt' -and $has -match 'rust-src'
}
$stopped = 9
try {
  Write-Line "Tools start at $(Get-Clock), C: has $(Get-Room) GB free"
  $env:CARGO_HOME = 'C:\t\cargo'; $env:RUSTUP_HOME = 'C:\t\rustup'
  [void][IO.Directory]::CreateDirectory('C:\Projects\localswim')
  if (-not (Get-Vs)) {
    if ((Get-Room) -lt 25) { Stop-Here 3 "C: has $(Get-Room) GB free. The Build Tools want 10, and 15 stay free" }
    $file = "$folder\vs_BuildTools.exe"; Invoke-WebRequest -Uri $vsUrl -OutFile $file -MaximumRetryCount 3 -RetryIntervalSec 5
    $signed = Get-AuthenticodeSignature $file
    Write-Line "Build Tools installer: signature $($signed.Status), SHA-256 $((Get-FileHash $file).Hash)"
    if ($signed.Status -ne 'Valid' -or $signed.SignerCertificate.Subject -notmatch '^CN=Microsoft Corporation, .*O=Microsoft Corporation') { Stop-Here 4 'The installer is not signed by Microsoft' }
    $asked = @('--quiet', '--wait', '--norestart', '--nocache') + ($parts | ForEach-Object { '--add', $_ })
    $p = Start-Process $file -ArgumentList $asked -PassThru -Wait
    Write-Line "Build Tools: exit $($p.ExitCode) at $(Get-Clock)$(if ($p.ExitCode -eq 3010) { ', a restart is wanted and was not made' })"
    if ($p.ExitCode -notin 0, 3010 -or -not (Get-Vs)) { Stop-Here 5 'The Build Tools are not whole' }
    Remove-Item -LiteralPath $file -Force
  }
  if (-not (Test-Rust)) {
    $file = "$folder\rustup-init.exe"; Invoke-WebRequest -Uri $ruUrl -OutFile $file -MaximumRetryCount 3 -RetryIntervalSec 5
    $answer = (Invoke-WebRequest -Uri "$ruUrl.sha256" -MaximumRetryCount 3 -RetryIntervalSec 5).Content
    $said = "$($answer -is [byte[]] ? [Text.Encoding]::ASCII.GetString($answer) : $answer)".Trim()
    $is = (Get-FileHash $file).Hash
    if ($said.Length -lt 64 -or $is -ne $said.Substring(0, 64)) { Stop-Here 4 'rustup-init is not what its maker says' }
    Write-Line "rustup-init 1.29.4: SHA-256 $is, its maker's the same"
    & $file -y --no-modify-path --profile minimal --default-toolchain $rust -c clippy -c rustfmt -c rust-src *> "$folder\rustup.txt"
    Write-Line "Rust: exit $LASTEXITCODE at $(Get-Clock)"
    if ($LASTEXITCODE -or -not (Test-Rust)) { Stop-Here 5 'Rust is not whole' }
    Remove-Item -LiteralPath $file -Force
  }
  $vs = Get-Vs
  Write-Line "Build Tools $($vs.catalog.productDisplayVersion), C++ tools $((Get-ChildItem "$($vs.installationPath)\VC\Tools\MSVC" -Name) -join ', '), SDK $((Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\Lib" -Name) -join ', ')"
  Write-Line "$(& "$cargo\rustc.exe" "+$rust" --version)"
  if ((Get-Room) -lt 15) { Stop-Here 3 "C: has $(Get-Room) GB free after the install" }
  Write-Line "Ends at $(Get-Clock), C: has $(Get-Room) GB free"
  $stopped = 0
} catch {
  if ($_.Exception.Message -ne 'stopped') { Write-Line "STOP: $($_.Exception.Message)" }
}
[IO.File]::WriteAllText("$ended.part", "$stopped"); [IO.File]::Move("$ended.part", $ended, $true)
exit $stopped
