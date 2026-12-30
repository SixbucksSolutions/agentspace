# D255 H8. Run in PowerShell 7 on the new Windows host, after ready. RFC 2119 keywords.
# A command or even a file name MAY hold a credential. Only fixed descriptions of known
# commands MUST leave the host. Nothing taken from a command line is evaluated or printed.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

function Get-LegacyCommand([string]$Command) {
    # A login shell can have another shell's entire command in its -c argument.
    $prefix = if ($Command -match '\s-(?:c|command)\s') { 'Login shell, ' } else { '' }
    if ($Command -match '\s-EncodedCommand\s+([A-Za-z0-9+/=]+)') {
        try {
            $body = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($Matches[1]))
        } catch {
            return 'Unreadable encoded command'
        }
        $part = switch -Regex ($body) {
            '\.agentspace-setup-' { 'Set-up archive'; break }
            '\.agentspace-localswim-' { 'Localswim install'; break }
            'bot\.env' { 'Credential push'; break }
            'Resize-Partition' { 'Grow'; break }
            'agentspace-disk\.ps1' { 'Disk'; break }
            'Net\.Sockets\.TcpClient' { 'Desktop certificate'; break }
            default { 'Other encoded command' }
        }
        return $prefix + '-EncodedCommand ' + $part
    }
    if ($Command -match '\s-File\s+') {
        foreach ($file in @('setup.ps1', 'bootstrap.ps1', 'install.ps1', 'agentspace-uv-install.ps1',
                'agentspace-claude-install.ps1', 'amazon-cloudwatch-agent-ctl.ps1', 'powershell-7.ps1',
                'UserScript.ps1', 'UserData.ps1', '_script.ps1')) {
            if ($Command -notmatch ('(?:^|[\s"''\\/])' + [regex]::Escape($file) + '(?=["''\s]|$)')) { continue }
            $detail = ''
            foreach ($option in @('-Run', '-Now', '-Next', '-Only host', '-Only cloudwatch', '-Only tools',
                    '-Tool powershell-7', '-Tool git', '-Tool uv', '-Tool claude-code', '-Tool node', '-Tool gh')) {
                if ($Command -match ('\s' + $option + '(?=\s|$)')) { $detail = ' ' + $option; break }
            }
            return $prefix + '-File ' + $file + $detail
        }
        if ($Command -match '\\orchestration\\') { return '-File Run Command' }
        return '-File Other script'
    }
    if ($Command -match '\bscp(?:\.exe)?\s') { return 'Login shell, scp' }
    if ($Command -match '\bpwsh(?:\.exe)?\b') { return 'Login shell, PowerShell 7' }
    if ($Command -match '\bEC2Launch\b') { return 'EC2Launch' }
    if ($prefix) { return 'Other -Command' }
    return 'Other host application'
}

function Read-LegacyStart($Record) {
    # Classic event 400 has an unlocalized field block. Message rendering depends on the host.
    $fields = @($Record.Properties | ForEach-Object { [string]$_.Value }) -join "`n"
    if ($fields -notmatch '(?m)^\s*EngineVersion=5\.1(?:\.|\s|$)') {
        if ($fields -match '(?m)^\s*EngineVersion=\d+\.') { return }
        throw 'Missing engine version'
    }
    if ($fields -notmatch '(?m)^\s*HostApplication=([^\r\n]+)') { throw 'Missing application' }
    Get-LegacyCommand $Matches[1]
}

if ($MyInvocation.InvocationName -eq '.') { return }
try {
    # First boot can precede a patch restart. Find the boot that created the template's log.
    $first = (Get-Item -LiteralPath 'C:\ProgramData\agentspace\first-boot.log').CreationTime
    $boot = (Get-WinEvent -FilterHashtable @{
        LogName = 'System'; ProviderName = 'Microsoft-Windows-Kernel-General'; Id = 12; EndTime = $first
    } -MaxEvents 1).TimeCreated
    if (-not $boot) { throw 'Missing first boot' }
    $log = 'Windows PowerShell'
    $oldest = Get-WinEvent -LogName $log -Oldest -MaxEvents 1
    if ($oldest.RecordId -gt 1 -and $oldest.TimeCreated -gt $boot) { throw 'History lost' }
    $count = 0
    Get-WinEvent -FilterHashtable @{ LogName = $log; Id = 400; StartTime = $boot } -Oldest | ForEach-Object {
        $command = Read-LegacyStart $_
        if ($command) {
            $count++
            $seconds = [long]($_.TimeCreated - $boot).TotalSeconds
            "Start $count (+${seconds}s) $command"
        }
    }
    if (-not $count) { throw 'No starts' }
    "Total starts $count"
} catch {
    [Console]::Error.WriteLine('Incomplete Windows engine history. Check the first boot log, System log and classic event 400 records.')
    exit 1
}
