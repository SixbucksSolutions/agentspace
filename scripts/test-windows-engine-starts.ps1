# Synthetic classic records. The report MUST NOT emit any free text from the host (RFC 2119).
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'live/windows-engine-starts.ps1')

function Get-SyntheticRecord([string]$Command, [string]$Version = '5.1.0') {
    $block = "    HostApplication=$Command`r`n    EngineVersion=$Version`r`n    User=private"
    @{ Properties = @(@{ Value = 'Available' }, @{ Value = 'None' }, @{ Value = $block }) }
}

$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes('.agentspace-setup-private'))
$cases = @(
    @('app -File private.ps1 setup.ps1', '-File Other script'),
    @('app -File private.ps1 -c pwsh -EncodedCommand private', '-File Other script'),
    @('app -f "private\orchestration\private\_script.ps1"', 'Run Command, -File _script.ps1'),
    @('app -File C:\Program Files\Amazon\AmazonCloudWatchAgent\permission.ps1', 'CloudWatch installation, -File permission.ps1'),
    @('app -File C:\Program Files\Amazon\AmazonCloudWatchAgent\amazon-cloudwatch-agent-ctl.ps1 -c private', '-File amazon-cloudwatch-agent-ctl.ps1'),
    @('app -c Write-Output pwsh', 'Other -Command'),
    @('app -c Write-Output scp private', 'Other -Command'),
    @('app -c Write-Output sftp-server.exe', 'Other -Command'),
    @('app -c & "C:\Program Files\PowerShell\7\pwsh.exe" private', 'Login shell, PowerShell 7'),
    @('app -c sftp-server.exe', 'Login shell, SFTP'),
    @('app -c pwsh -EncodedCommand private', 'Login shell, PowerShell 7'),
    @('app -ExecutionPolicy bypass "private\EC2Launch_private\UserScript.ps1"', 'EC2Launch, first boot'),
    @('app Get-ItemProperty "HKLM:\private\Windows NT\CurrentVersion" | Select-Object ProductName,BuildLabEx,CurrentMajorVersionNumber,CurrentMinorVersionNumber | ConvertTo-Json', 'SSM agent, Windows build registry query'),
    @('app -File "private\setup.ps1" -Run private', '-File setup.ps1 -Run'),
    @('app -File "private\bootstrap.ps1" -Tool uv private', '-File bootstrap.ps1 -Tool uv'),
    @('app -File private\install.ps1 -Only host private', '-File install.ps1 -Only host'),
    @('app -File private\agentspace-uv-install.ps1', '-File agentspace-uv-install.ps1'),
    @('app -File private\agentspace-claude-install.ps1', '-File agentspace-claude-install.ps1'),
    @('app -File private\amazon-cloudwatch-agent-ctl.ps1', '-File amazon-cloudwatch-agent-ctl.ps1'),
    @('app -File private\private.ps1', '-File Other script'),
    @("app -EncodedCommand $encoded", '-EncodedCommand Set-up archive'),
    @("app -c powershell -EncodedCommand $encoded", 'Login shell, -EncodedCommand Set-up archive'),
    @('app -EncodedCommand private', 'Unreadable encoded command'),
    @('private -Command private', 'Other -Command'),
    @('private', 'Other host application')
)
foreach ($case in $cases) {
    $answer = @(Read-LegacyStart (Get-SyntheticRecord $case[0]))
    if ($answer.Count -ne 1 -or $answer[0] -cne $case[1]) { throw "Bad report for $($case[1])" }
}
if ($null -ne (Read-LegacyStart (Get-SyntheticRecord 'private' '7.0'))) { throw 'Wrong engine' }
foreach ($bad in @((Get-SyntheticRecord ''), (Get-SyntheticRecord 'private' ''))) {
    $failed = $false
    try { Read-LegacyStart $bad | Out-Null } catch { $failed = $true }
    if (-not $failed) { throw 'A missing field was passed over' }
}
"Passed $($cases.Count) command forms, another engine and two unreadable records."
