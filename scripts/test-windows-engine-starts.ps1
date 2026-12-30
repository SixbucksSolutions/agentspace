# Synthetic classic records. The report MUST NOT emit any free text from the host (RFC 2119).
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'live/windows-engine-starts.ps1')

function Get-SyntheticRecord([string]$Command, [string]$Version = '5.1.0') {
    $block = "    HostApplication=$Command`r`n    EngineVersion=$Version`r`n    User=private"
    @{ Properties = @(@{ Value = 'Available' }, @{ Value = 'None' }, @{ Value = $block }) }
}

$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes('.agentspace-setup-private'))
$cases = @(
    @('app -File "private\setup.ps1" -Run private', '-File setup.ps1 -Run'),
    @('app -File "private\bootstrap.ps1" -Tool uv private', '-File bootstrap.ps1 -Tool uv'),
    @('app -File private\install.ps1 -Only host private', '-File install.ps1 -Only host'),
    @('app -File private\agentspace-uv-install.ps1', '-File agentspace-uv-install.ps1'),
    @('app -File private\agentspace-claude-install.ps1', '-File agentspace-claude-install.ps1'),
    @('app -File private\amazon-cloudwatch-agent-ctl.ps1', '-File amazon-cloudwatch-agent-ctl.ps1'),
    @('app -File private\private.ps1', '-File Other script'),
    @("app -EncodedCommand $encoded", '-EncodedCommand Set-up archive'),
    @("app -c app -EncodedCommand $encoded", 'Login shell, -EncodedCommand Set-up archive'),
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
