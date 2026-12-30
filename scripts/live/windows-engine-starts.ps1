# D255 H8. Run in PowerShell 7 on the new Windows host, after ready. RFC 2119 keywords.
# A command or even a file name MAY hold a credential. Only fixed descriptions of known
# commands MUST leave the host. Nothing taken from a command line is evaluated or printed.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

function Get-LegacyCommand([string]$Command) {
    # A login shell can have another shell's entire command in its -c argument.
    $prefix = ''
    if ($Command -match '^(?:(?!\s-(?:f|file|encodedcommand)\s).)*?\s-(?:c|command)\s+(.+)$') {
        $prefix = 'Login shell, '
        $Command = $Matches[1]
        # Match the executable, never a word among the arguments of some other command.
        if ($Command -notmatch '^\s*(?:&\s*)?(?:"([^"]+)"|''([^'']+)''|(C:\\Program Files\\PowerShell\\7\\pwsh\.exe|\S+))(?=\s|$)') {
            return 'Other -Command'
        }
        $executable = $Matches[1] + $Matches[2] + $Matches[3]
        switch -Regex (($executable -split '[\\/]')[-1]) {
            '^sftp-server(?:\.exe)?$' { return $prefix + 'SFTP' }
            '^scp(?:\.exe)?$' { return $prefix + 'scp' }
            '^pwsh(?:\.exe)?$' { return $prefix + 'PowerShell 7' }
            '^powershell(?:\.exe)?$' { break }
            default { return 'Other -Command' }
        }
    }
    if ($Command -match '(?:^|\s)-(f|file|encodedcommand)\s+(.*)$') {
        $switch = $Matches[1]
        $tail = $Matches[2]
        if ($switch -ieq 'EncodedCommand') {
            if ($tail -notmatch '^([A-Za-z0-9+/=]+)(?:\s|$)') { return 'Unreadable encoded command' }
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
        # Only the first argument names the file. A later argument can name a different script.
        # Event 400 drops the quotes even around a path with a space.
        if ($tail -notmatch '^(?:"([^"]+)"|''([^'']+)''|([^"''\s].*?\.ps1))(?=\s|$)(.*)$') { return '-File Other script' }
        $path = $Matches[1] + $Matches[2] + $Matches[3]
        $options = $Matches[4]
        if ($path -match '\\orchestration\\.+\\_script\.ps1$') { return 'Run Command, -File _script.ps1' }
        if ($path -ieq 'C:\Program Files\Amazon\AmazonCloudWatchAgent\permission.ps1') {
            return 'CloudWatch installation, -File permission.ps1'
        }
        $leaf = ($path -split '[\\/]')[-1]
        foreach ($file in @('setup.ps1', 'bootstrap.ps1', 'install.ps1', 'agentspace-uv-install.ps1',
                'agentspace-claude-install.ps1', 'amazon-cloudwatch-agent-ctl.ps1', 'powershell-7.ps1')) {
            if ($leaf -ine $file) { continue }
            $detail = ''
            foreach ($option in @('-Run', '-Now', '-Next', '-Only host', '-Only cloudwatch', '-Only tools',
                    '-Tool powershell-7', '-Tool git', '-Tool uv', '-Tool claude-code', '-Tool node', '-Tool gh')) {
                if ($options -match ('\s' + $option + '(?=\s|$)')) { $detail = ' ' + $option; break }
            }
            return $prefix + '-File ' + $file + $detail
        }
        return '-File Other script'
    }
    if ($Command -match 'EC2Launch[_\\]' -and $Command -match 'UserScript\.ps1') { return 'EC2Launch, first boot' }
    if ($Command -match 'Get-ItemProperty' -and $Command -match 'Windows NT\\CurrentVersion' -and
        $Command -match 'ProductName' -and $Command -match 'BuildLab' -and
        $Command -match 'CurrentMajorVersionNumber' -and $Command -match 'CurrentMinorVersionNumber' -and
        $Command -match 'ConvertTo-Json') { return 'SSM agent, Windows build registry query' }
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
