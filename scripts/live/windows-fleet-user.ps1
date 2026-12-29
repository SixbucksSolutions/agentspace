#Requires -Version 7
# RFC 2119 keywords; the capitals are load-bearing.
#
# On a Windows test host, once, as agent: makes the plain local user that the tests run as, and its scheduled task (#0629,
# D238 T1, T2). windows-fleet.py pipes it to the host after windows-fleet-tools.ps1. It MAY be run again; the user then gets
# a new password, and what the user ran is ended.
#
# - The user, `quokka`, has a password because Windows encrypts for a user that has one, and for no other. It is in Users
#   alone, with the right to log on as a batch job, which a scheduled task needs. It dies with the host.
# - The password is random, made here, and given to Windows alone: to the user and to its task. It MUST NOT be printed or
#   written. All that this file prints goes through Out-Say, which refuses a text that holds it; an error is printed with it
#   taken out; and before it is forgotten, the files written here are searched for it.
# - The task, `t-runner`, starts with the machine and has no time limit. It runs C:\t\runner.ps1, which starts the resident
#   program windows-fleet-host.py with C:\t's own Python. `windows-fleet-run.py ready` puts that program there.
#
# Exit 0: set up. 1: not, with why. -Root is for the tests, which run this with stand-ins for Windows' commands.
param([string]$Root = 'C:\t')
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
$user = 'quokka'; $task = 't-runner'
$bytes = [byte[]]::new(24); [Security.Cryptography.RandomNumberGenerator]::Fill($bytes)
$password = 'Aa1!' + [Convert]::ToBase64String($bytes)
$private = Join-Path ([IO.Path]::GetTempPath()) "fleet-$([guid]::NewGuid().ToString('N'))"

function Out-Say([string]$Text) {
  if ($password -and $Text.Contains($password)) { throw 'A line held the password, so it was not printed' }
  [Console]::Out.WriteLine($Text)
}
function ConvertTo-UserSecret {
  [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSAvoidUsingConvertToSecureStringWithPlainText', '', Justification = 'The password is made here, and Set-LocalUser and New-LocalUser take it in this form alone')]
  param([string]$Text)
  ConvertTo-SecureString $Text -AsPlainText -Force
}
function Set-Text([string]$Path, [string]$Text) {
  if ($Text.Contains($password)) { throw 'A file was to hold the password, so it was not written' }
  [IO.File]::WriteAllText($Path, $Text, [Text.UTF8Encoding]::new($false))
}
function Test-HoldsPassword([string]$Path) {
  $all = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($Path))  # A character for each byte.
  foreach ($as in [Text.Encoding]::UTF8, [Text.Encoding]::Unicode, [Text.Encoding]::BigEndianUnicode) {
    if ($all.Contains([Text.Encoding]::Latin1.GetString($as.GetBytes($password)))) { return $true }
  }
  $false
}

try {
  # A task that runs is stopped first, so that nothing uses the user while it changes.
  foreach ($old in @(Get-ScheduledTask -TaskName $task -ErrorAction SilentlyContinue)) {
    if ($old) { Stop-ScheduledTask -TaskName $task; Unregister-ScheduledTask -TaskName $task -Confirm:$false }
  }
  $secret = ConvertTo-UserSecret $password
  if (Get-LocalUser -Name $user -ErrorAction SilentlyContinue) { Set-LocalUser -Name $user -Password $secret }
  else { [void](New-LocalUser -Name $user -Password $secret -PasswordNeverExpires -Description 'Runs tests; dies with this host') }
  if (-not (Get-LocalGroupMember -Group 'Users' | Where-Object { $_.Name -like "*\$user" })) { Add-LocalGroupMember -Group 'Users' -Member $user }
  $sid = "$((Get-LocalUser -Name $user).SID)"
  if (-not $sid) { throw 'Windows gave the test user no SID' }

  foreach ($folder in '', 'q', 'run', 'out', 'src', 'bin') { [void][IO.Directory]::CreateDirectory((Join-Path $Root $folder)) }
  $null = icacls $Root /grant "*${sid}:(OI)(CI)M" /Q
  if ($LASTEXITCODE) { throw "icacls ended with $LASTEXITCODE" }

  # The right to log on as a batch job. The policy goes through agent's own folder, where the test user cannot write.
  [void][IO.Directory]::CreateDirectory($private)
  $policy = Join-Path $private 'rights.inf'
  $null = secedit /export /cfg $policy /areas USER_RIGHTS /quiet
  if (-not (Test-Path -LiteralPath $policy)) { throw "secedit wrote no policy, and ended with $LASTEXITCODE" }
  $text = [IO.File]::ReadAllText($policy)
  $line = [regex]::Match($text, '(?m)^SeBatchLogonRight\s*=\s*([^\r\n]*)')
  if (-not ($line.Success -and $line.Value.Contains($sid))) {
    if ($line.Success) { $text = $text.Remove($line.Index, $line.Length).Insert($line.Index, "SeBatchLogonRight = $($line.Groups[1].Value.TrimEnd()),*$sid") }
    else { $text = $text.Replace('[Privilege Rights]', "[Privilege Rights]`r`nSeBatchLogonRight = *$sid") }
    [IO.File]::WriteAllText($policy, $text, [Text.Encoding]::Unicode)
    $null = secedit /configure /db (Join-Path $private 'rights.sdb') /cfg $policy /areas USER_RIGHTS /quiet
    if ($LASTEXITCODE) { throw "secedit ended with $LASTEXITCODE" }
  }

  # windows-fleet-run.py holds the same two lines, and puts them back when they differ.
  $runner = Join-Path $Root 'runner.ps1'; $python = Join-Path $Root 'python.txt'; $program = Join-Path $Root 'windows-fleet-host.py'
  Set-Text $runner ("`$python=[IO.File]::ReadAllText('$python').Trim()`n& `$python -I $program --root $Root serve *>> $(Join-Path (Join-Path $Root 'out') 'runner.log')`n")

  # Python, for the test user's program. A host has uv, for agent alone. `ready` does this too, when it is not there.
  $uv = Join-Path (Join-Path $Root 'bin') 'uv.exe'; $have = Join-Path $HOME '.local/bin/uv.exe'
  if (-not (Test-Path -LiteralPath $uv) -and (Test-Path -LiteralPath $have)) { Copy-Item -LiteralPath $have -Destination $uv }
  if (Test-Path -LiteralPath $uv) {
    $pythonVersion = '3.15'
    $env:UV_PYTHON_INSTALL_DIR = Join-Path $Root 'python'
    $null = & $uv python install --no-bin --no-registry $pythonVersion 2>&1
    $found = "$(& $uv python find --managed-python $pythonVersion 2>$null | Select-Object -Last 1)".Trim()
    if (-not $found -or -not (Test-Path -LiteralPath $found)) { throw 'uv put no Python there' }
    Set-Text $python $found
    Out-Say 'Python is there, for the test user'
  } else { Out-Say 'There is no uv on this host, so Python is not there yet' }

  $action = New-ScheduledTaskAction -Execute (Get-Process -Id $PID).Path -Argument "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File $runner" -WorkingDirectory $Root
  $settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -Priority 5 -MultipleInstances IgnoreNew
  $boot = New-ScheduledTaskTrigger -AtStartup
  [void](Register-ScheduledTask -TaskName $task -Action $action -Trigger $boot -Settings $settings -User $user -Password $password -RunLevel Limited)

  $written = @(Get-ChildItem -LiteralPath $Root -File) + @(Get-ChildItem -LiteralPath $private -File)
  foreach ($file in $written) {
    if (Test-HoldsPassword $file.FullName) { Remove-Item -LiteralPath $file.FullName -Force; throw "The file $($file.Name) held the password. It was deleted" }
  }
  $password = $null; $secret = $null; $bytes = $null
  if (Test-Path -LiteralPath $program) { Start-ScheduledTask -TaskName $task; Out-Say 'Its task was started' }
  Out-Say "The user $user is there, with a password that nobody has, and its task starts with the machine"
  $code = 0
} catch {
  $why = "$($_.Exception.Message)"
  if ($password) { $why = $why.Replace($password, '<password>') }
  $password = $null
  Out-Say "STOP: The test user was not made: $why"
  $code = 1
} finally {
  $password = $null
  if (Test-Path -LiteralPath $private) { Remove-Item -LiteralPath $private -Recurse -Force -ErrorAction SilentlyContinue }
}
exit $code
