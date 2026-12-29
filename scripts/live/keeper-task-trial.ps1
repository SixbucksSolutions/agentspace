# Installs the keeper's task on a throwaway Windows test host with one build's installer and then with another's, and shows
# whether Windows holds the same task (#0673, D251). Process tool, not product.
#
# RFC 2119 keywords; the capitals are load-bearing.
#
#   Get-Content scripts/live/keeper-task-trial.ps1 -Raw, with its parameters set below, through windows-fleet-run.py's `script`,
#   or on the host: pwsh -NoProfile -File keeper-task-trial.ps1 -Before <dist folder> -After <dist folder>
#
# - Task Scheduler's calls run in no test, so a new version of the windows crate MUST be tried with this.
# - **It MUST run on a test host alone,** and refuses where a task of that name is there already or C:\t is not.
# - **No keeper runs:** a stand-in that writes a line and waits takes the keeper's name, below a home that is thrown away. The
#   task's launcher is the real one.
# - The task wants its user signed in at the screen. Nobody is on a test host, so the script gives it a sign-in without one
#   before it starts it, and a second install puts the installer's own back.
# - It prints no user name and no path of a home.
#
# Exit 0: both builds do the same, and nothing is left. 1: something differs or is left, each named. 2: refused.
param([string]$Before, [string]$After)
$ErrorActionPreference = 'Stop'
$name = 'agentspace board holder'
$root = 'C:\t\keeper-task-trial'
$userHome = "$root\home"
$bin = "$userHome\.agentspace\bin"
$script:wrong = 0
function Write-Wrong([string]$Text) { "WRONG: $Text"; $script:wrong++ }
function Get-Shown([string]$Text) { $Text.Replace($userHome, '<home>') -replace "(?<!\w)$([regex]::Escape($env:USERNAME))(?!\w)", '<user>' }
function Find-Task { Get-ScheduledTask -TaskPath '\' -TaskName $name -ErrorAction SilentlyContinue }
function Find-Program { @(Get-Process agentspace-keeper, agentspace-keeper-task -ErrorAction SilentlyContinue | Where-Object { "$($_.Path)".StartsWith($root, 'OrdinalIgnoreCase') }) }
function Invoke-Installer([string[]]$Words) {
  $real = $env:USERPROFILE
  try {
    $env:USERPROFILE = $userHome
    $said = @(& "$bin\agentspace-keeper-install.exe" @Words 2>&1 | ForEach-Object { Get-Shown "$_" })
    [pscustomobject]@{ Exit = $LASTEXITCODE; Said = $said }
  } finally { $env:USERPROFILE = $real }
}
# What differs from one install to the next whatever built the installer: the times.
function Get-TaskText { ((schtasks.exe /query /tn $name /xml | Where-Object { $_.Trim() }) -join "`n") -replace '\d{4}-\d\d-\d\dT[\d:.]+(Z|[+-]\d\d:\d\d)?', '<time>' }
function Wait-For([scriptblock]$What, [int]$Seconds) {
  $until = (Get-Date).AddSeconds($Seconds)
  while ((Get-Date) -lt $until) { if (& $What) { return $true }; Start-Sleep -Milliseconds 200 }
  $false
}

if (-not (Test-Path C:\t\windows-fleet-host.py)) { 'REFUSED: This is no test host'; exit 2 }
if (Find-Task) { 'REFUSED: The task is there already'; exit 2 }
if (Test-Path $root) { "REFUSED: $root is there already"; exit 2 }
foreach ($dist in $Before, $After) { if (-not (Test-Path "$dist\agentspace-keeper-install.exe")) { "REFUSED: No installer in $dist"; exit 2 } }

[void](New-Item -ItemType Directory $bin)
$standIn = @'
use std::io::Write;
fn main() {
    let folder = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(folder.join("started.txt")).unwrap();
    writeln!(f, "{:?}", std::env::args().skip(1).collect::<Vec<_>>()).unwrap();
    drop(f);
    for _ in 0..3000 {
        if folder.join("stop").exists() { return; }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
'@
[IO.File]::WriteAllText("$root\stand-in.rs", $standIn)
$env:CARGO_HOME = 'C:\t\cargo'; $env:RUSTUP_HOME = 'C:\t\rustup'
& C:\t\cargo\bin\rustc.exe --edition 2024 -o "$bin\agentspace-keeper.exe" "$root\stand-in.rs"
if ($LASTEXITCODE) { Remove-Item $root -Recurse -Force; 'REFUSED: The stand-in was not built'; exit 2 }

$seen = @{}
try {
  foreach ($build in @(@('before', $Before), @('after', $After))) {
    $which, $dist = $build
    "== The build $which"
    foreach ($program in 'agentspace-keeper-install.exe', 'agentspace-keeper-task.exe') { Copy-Item "$dist\$program" "$bin\$program" -Force }
    $lines = [Collections.Generic.List[string]]::new()
    foreach ($round in 'first', 'second') {
      Remove-Item "$bin\started.txt", "$bin\stop" -ErrorAction SilentlyContinue
      $did = Invoke-Installer @()
      $lines.Add("install $round exit=$($did.Exit): $($did.Said -join ' | ')")
      if (-not (Find-Task)) { Write-Wrong "No task after the $round install"; continue }
      $lines.Add((Get-TaskText))
      # The task wants its user signed in at the screen, which nobody is on a test host. So it gets a sign-in without one.
      $by = 'by the installer'
      if (-not (Wait-For { Test-Path "$bin\started.txt" } 3)) {
        $by = 'by hand, with a sign-in that needs no screen'
        [void](Set-ScheduledTask -TaskPath '\' -TaskName $name -Principal (New-ScheduledTaskPrincipal -UserId $env:USERNAME -LogonType S4U))
        Start-ScheduledTask -TaskPath '\' -TaskName $name
      }
      $started = Wait-For { Test-Path "$bin\started.txt" } 20
      if (-not $started) { Write-Wrong 'The program did not start' }
      $lines.Add("The program started $($by): $started, $(if ($started) { Get-Content "$bin\started.txt" -First 1 })")
      if ($started) {
        $refused = Invoke-Installer @()
        $lines.Add("install while it runs exit=$($refused.Exit): $($refused.Said -join ' | ' -replace 'PID: \d+', 'PID: <pid>')")
      }
      if ($round -eq 'first') {
        [void](New-Item "$bin\stop" -Force)
        if (-not (Wait-For { -not (Find-Program) -and (Find-Task).State -ne 'Running' } 20)) { Write-Wrong 'The program did not end' }
      }
    }
    $gone = Invoke-Installer @('-Uninstall')
    $lines.Add("uninstall exit=$($gone.Exit): $($gone.Said -join ' | ')")
    $lines.Add("The task is there: $([bool](Find-Task))")
    Start-Sleep -Seconds 1
    $lines.Add("Programs left: $((Find-Program | ForEach-Object ProcessName | Sort-Object) -join ', ')")
    [void](New-Item "$bin\stop" -Force)
    if (-not (Wait-For { -not (Find-Program) } 20)) { Write-Wrong 'A program is left' }
    $again = Invoke-Installer @('-Uninstall')
    $lines.Add("uninstall again exit=$($again.Exit): $($again.Said -join ' | ')")
    $seen[$which] = $lines | ForEach-Object { (Get-Shown $_) -replace '\d{4}-\d\d-\d\d[T ][\d:.]+(Z|[+-]\d\d:\d\d)?', '<time>' }
    $seen[$which] | Where-Object { $_ -notlike '<*' }
  }
  '== The task as Windows holds it'
  $seen['after'] | Where-Object { $_ -like '<*' } | Select-Object -First 1
  if (($seen['before'] -join "`n") -cne ($seen['after'] -join "`n")) {
    Write-Wrong 'The two builds differ'
    Compare-Object $seen['before'] $seen['after'] | Format-List | Out-String
  } else { 'Both builds did the same' }
} finally {
  [void](New-Item "$bin\stop" -Force)
  if (Find-Task) { Unregister-ScheduledTask -TaskPath '\' -TaskName $name -Confirm:$false; Write-Wrong 'The task was left, and this script took it away' }
  [void](Wait-For { -not (Find-Program) } 20)
  Remove-Item $root -Recurse -Force
  "Left: task $([bool](Find-Task)), programs $((Find-Program).Count), folder $(Test-Path $root)"
}
exit $(if ($script:wrong) { 1 } else { 0 })
