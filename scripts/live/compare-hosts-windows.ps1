# compare-hosts-windows.ps1: runs as agent on a new Windows host, under PowerShell 7, and prints what agentspace put
# there as one line of JSON (#0651, D244 B8). compare-hosts.py sends it. RFC 2119 keywords; the capitals are load-bearing.
#
# - It MUST change nothing on the host, and MUST NOT print what a file holds or what an environment variable says.
# - A file that the list leaves unhashed has no size either, unless its entry says so. A variable or a registry value
#   whose name tells of a secret is told as set or empty.
# - A service's command, a task's action and sshd's commands MAY hold a secret. Each is told by 16 hex digits of the
#   SHA-256 of the whole line and one harmless word of it, so that a difference is still seen.
# - An item it cannot read is recorded as unreadable, and a section that fails says why. Neither MAY be left out.
# - The line begins `COMPARE-HOSTS ` and every value in it is a string. A row is [fields, key]: the transport's mask
#   takes out whatever follows a key named token, secret or password, so no such name MAY come before a value here.
# - Dot-sourced, it defines its functions and collects nothing: scripts/test-compare-hosts.py does that.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$ListsJson = ''  # @LISTS@
$script:seconds = 100
$script:clock = [System.Diagnostics.Stopwatch]::StartNew()
$script:swaps = @()
$script:trees = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
$script:unhashed = @()
$script:sized = @()
# The board's program. What its help says is compared, since its bytes MAY differ by the way it was built.
$script:localswim = 'C:\ProgramData\agentspace\localswim\localswim.exe'
# Names that tell of a secret: secret-places-windows.ps1's $spEnvironmentName, and two wider words.
$script:secretName = 'TOKEN|SECRET|PASSWORD|PASSWD|API_?KEY|ACCESS_KEY|PRIVATE_KEY|CREDENTIAL|' +
    'SSHPASS|PASSPHRASE|CONN(?:ECTION)?_?STR|AUTH(?!ORIT|OR)|(?<![A-Za-z])PAT(?![A-Za-z])|passw|key'
$mostNormalised = 1MB
$mostHashed = 1GB  # Claude Code's program is over 300 MB.
$mostEntries = 30000
$agentProfile = 'C:\Users\agent'

# A version or a path as the transport's mask leaves it alone: no dot between digits, no 12 digits in a row.
function ConvertTo-ComparePlain([string]$Text) {
    $Text = $Text -replace '(?<=\d)\.(?=\d)', '^'
    return $Text -replace '(\d{11})(?=\d)', '$1`'
}

# The host's own names, each with the word that stands for it. SIDs keep their last number.
function Set-CompareNames([string]$Computer, [string[]]$Addresses, [string]$MachineSid, [string]$Project) {
    $swaps = @()
    if ($MachineSid) { $swaps += , @([regex]::Escape($MachineSid), '<machine>') }
    if ($Computer) { $swaps += , @(('(?<![A-Za-z0-9-])' + [regex]::Escape($Computer) + '(?![A-Za-z0-9-])'), '<host>') }
    foreach ($address in $Addresses) {
        $swaps += , @(('(?<![\d.])' + [regex]::Escape($address) + '(?![\d])'), '<host>')
        $dashed = [regex]::Escape($address.Replace('.', '-'))
        $swaps += , @(('(?<![A-Za-z0-9-])ip-' + $dashed + '(?![\d])'), '<host>')
    }
    if ($Project) { $swaps += , @([regex]::Escape($Project), '<project>') }
    $swaps += , @('(?<![A-Za-z0-9])i-(?:[0-9a-f]{17}|[0-9a-f]{8})(?![A-Za-z0-9])', '<instance>')
    $script:swaps = $swaps
}

function ConvertTo-CompareName([string]$Text) {
    foreach ($swap in $script:swaps) { $Text = $Text -ireplace $swap[0], $swap[1] }
    return $Text
}

function Add-CompareRow($Rows, [string]$Key, [System.Collections.IDictionary]$Fields) {
    [void]$Rows.Add([object[]]@($Fields, (ConvertTo-ComparePlain (ConvertTo-CompareName $Key))))
}

function Test-CompareTime {
    if ($script:clock.Elapsed.TotalSeconds -ge $script:seconds) {
        throw [TimeoutException]::new('The collection ran out of time')
    }
}

# A program's output. It is ended past its limit through the object that started it, never by its number.
# With -Only, the program gets those variables and no other, and starts at the root of its drive.
function Invoke-CompareProgram([string]$FilePath, [string[]]$ArgumentList, [int]$LimitSeconds = 20,
    [System.Collections.IDictionary]$Only) {
    $start = [System.Diagnostics.ProcessStartInfo]::new($FilePath)
    if ($Only) {
        $start.Environment.Clear()
        foreach ($name in $Only.Keys) { $start.Environment[$name] = [string]$Only[$name] }
        $start.WorkingDirectory = [System.IO.Path]::GetPathRoot($FilePath)
    }
    foreach ($one in $ArgumentList) { [void]$start.ArgumentList.Add($one) }
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.RedirectStandardInput = $true
    $process = [System.Diagnostics.Process]::Start($start)
    $process.StandardInput.Close()
    $out = $process.StandardOutput.ReadToEndAsync()
    [void]$process.StandardError.ReadToEndAsync()
    if (-not $process.WaitForExit($LimitSeconds * 1000)) {
        $process.Kill()
        throw [TimeoutException]::new('A program did not end in time')
    }
    if ($process.ExitCode -ne 0) { throw [InvalidOperationException]::new('A program failed') }
    return $out.Result
}

function Get-CompareHash([byte[]]$Bytes) {
    return [Convert]::ToHexString([System.Security.Cryptography.SHA256]::HashData($Bytes)).ToLowerInvariant()
}

# The program a line starts: what is quoted, or a path to a program with no argument before its end, or else its first
# word. A word that sets a value, or is none a program could have, is not shown.
function Get-CompareCommandWord([string]$Line) {
    if ($Line -match '^\s*"([^"]*)"') { return $Matches[1] }
    if ($Line -match '^\s*((?:[A-Za-z]:|%\w+%|\\)[^"=&|<>]*?\.(?:exe|com|cmd|bat))(?=\s|$)' -and
        $Matches[1] -notmatch '\s(?:[-/%]|[A-Za-z]:)') { return $Matches[1] }
    $word = ($Line.Trim() -split '\s+')[0]
    if ($word -match '^[A-Za-z0-9_.\\:%()+-]+$') { return $word }
    return '(a command)'
}

# The hash is of the line with Defender's version folder taken out, so that its update shows in the path alone. It
# comes first: the transport's mask takes out what follows a word such as `PASSWORD=`.
function ConvertTo-CompareCommand([string]$Line, [string]$Program) {
    if (-not $Line) { return '' }
    $steady = (ConvertTo-CompareName $Line) -ireplace '(?<=Windows Defender\\Platform\\)[0-9.]+-[0-9]+(?=\\)', '<v>'
    $hash = (Get-CompareHash ([System.Text.Encoding]::UTF8.GetBytes($steady))).Substring(0, 16)
    $word = Get-CompareCommandWord $(if ($Program) { $Program } else { $Line })
    return '#' + $hash + ' ' + (ConvertTo-ComparePlain (ConvertTo-CompareName $word))
}

# ---- Files ----------------------------------------------------------------------------------------------------------

# One file or folder's fields.
function Get-CompareEntry([System.IO.FileSystemInfo]$Item) {
    $fields = [ordered]@{}
    $path = $Item.FullName.Replace('\', '/')
    try {
        $acl = Get-Acl -LiteralPath $Item.FullName
        $sid = [System.Security.Principal.SecurityIdentifier]
        $fields.owner = ConvertTo-CompareName $acl.GetOwner($sid).Value
        $fields.acl = ConvertTo-CompareName $acl.GetSecurityDescriptorSddlForm('Access')
    } catch {
        $fields.owner = 'unreadable'
        $fields.acl = 'unreadable'
        $fields.state = 'unreadable'
    }
    if ($Item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) {
        $fields.type = 'link'
        $fields.target = ConvertTo-ComparePlain (ConvertTo-CompareName ([string]$Item.LinkTarget).Replace('\', '/'))
    } elseif ($Item -is [System.IO.DirectoryInfo]) {
        $fields.type = 'dir'
    } else {
        $fields.type = 'file'
        $fields.size = [string]$Item.Length
        $hidden = $false
        $named = ConvertTo-CompareName $path
        foreach ($pattern in $script:unhashed) { if ($named -imatch ('\A(?:' + $pattern + ')\z')) { $hidden = $true } }
        if ($hidden) {
            $sized = $false
            foreach ($pattern in $script:sized) { if ($named -imatch ('\A(?:' + $pattern + ')\z')) { $sized = $true } }
            if (-not $sized) { $fields.Remove('size') }
            $fields.empty = if ($Item.Length -eq 0) { 'yes' } else { 'no' }
            return $fields
        }
        if ($Item.Length -gt $mostHashed) {
            $fields.sha256 = 'too large to take'
            $fields.state = 'unreadable'
            $fields.empty = 'no'
            return $fields
        }
        try {
            $share = [System.IO.FileShare]'ReadWrite, Delete'
            $stream = [System.IO.FileStream]::new($Item.FullName, 'Open', 'Read', $share)
            try {
                if ($stream.Length -le $mostNormalised) {
                    # Latin-1 keeps every byte as it is, so the names can be taken out of any file.
                    $latin = [System.Text.Encoding]::GetEncoding(28591)
                    $memory = [System.IO.MemoryStream]::new()
                    $stream.CopyTo($memory)
                    $bytes = $latin.GetBytes((ConvertTo-CompareName $latin.GetString($memory.ToArray())))
                    $fields.size = [string]$bytes.Length
                    $fields.sha256 = Get-CompareHash $bytes
                } else {
                    $sha = [System.Security.Cryptography.SHA256]::Create()
                    $fields.sha256 = [Convert]::ToHexString($sha.ComputeHash($stream)).ToLowerInvariant()
                }
            } finally {
                $stream.Dispose()
            }
        } catch {
            $fields.state = 'unreadable'
            $fields.empty = if ($Item.Length -eq 0) { 'yes' } else { 'no' }
        }
    }
    return $fields
}

# Every file and folder under the roots. A root that is not there is left out, and links are not followed.
function Get-CompareFiles($Rows, [string[]]$Roots) {
    $waiting = [System.Collections.Generic.Stack[object]]::new()
    foreach ($root in $Roots) {
        if (Test-Path -LiteralPath $root) { $waiting.Push((Get-Item -LiteralPath $root -Force)) }
    }
    $count = 0
    while ($waiting.Count -gt 0) {
        Test-CompareTime
        $item = $waiting.Pop()
        $path = $item.FullName.Replace('\', '/')
        $fields = Get-CompareEntry $item
        if ($fields.type -eq 'dir') {
            if ($script:trees.Contains($path)) {
                $fields.inside = 'not walked'
            } else {
                try {
                    $children = @(Get-ChildItem -LiteralPath $item.FullName -Force | Sort-Object -Property Name -Descending)
                    foreach ($child in $children) { $waiting.Push($child) }
                } catch {
                    $fields.state = 'unreadable'
                }
            }
        }
        Add-CompareRow $Rows $path $fields
        $count++
        if ($count -gt $mostEntries) { throw [InvalidOperationException]::new('There are too many files and folders') }
    }
}

# ---- Programs and tools ---------------------------------------------------------------------------------------------

function Get-ComparePrograms($Rows) {
    $roots = @(
        @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall', ''),
        @('HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall', ' (32-bit)'),
        @('HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall', ' (user)'))
    foreach ($root in $roots) {
        if (-not (Test-Path -LiteralPath $root[0])) { continue }
        foreach ($key in @(Get-ChildItem -LiteralPath $root[0])) {
            $name = [string]$key.GetValue('DisplayName', '')
            if ($name) {
                $version = [string]$key.GetValue('DisplayVersion', 'none')
                Add-CompareRow $Rows ($name + $root[1]) ([ordered]@{ version = ConvertTo-ComparePlain $version })
            }
        }
    }
}

# The packages every user is given, read from the registry, which is quick.
function Get-CompareAppx($Rows) {
    $root = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Appx\AppxAllUserStore\Applications'
    foreach ($key in @(Get-ChildItem -LiteralPath $root)) {
        $parts = $key.PSChildName -split '_'
        if ($parts.Count -ge 3) {
            Add-CompareRow $Rows ($parts[0] + ' ' + $parts[2]) ([ordered]@{ version = ConvertTo-ComparePlain $parts[1] })
        }
    }
    if ($Rows.Count -eq 0) { Add-CompareRow $Rows '(none)' ([ordered]@{ count = '0' }) }
}

# A program's version: its file's own, or else what it says.
function Get-CompareVersion([string]$Path) {
    $version = [string][System.Diagnostics.FileVersionInfo]::GetVersionInfo($Path).ProductVersion
    if (-not $version) { $version = [string]((Invoke-CompareProgram $Path @('--version')) -split "`n")[0] }
    if (-not $version.Trim()) { throw [InvalidOperationException]::new('No version was told') }
    return ConvertTo-ComparePlain $version.Trim()
}

# A hash of what the program's help says, asked with no variable but Windows' folder and a home that is not there.
function Add-CompareHelp($Rows, [string]$Name, [string]$Path) {
    $only = @{}
    foreach ($one in 'USERPROFILE', 'HOME', 'APPDATA', 'LOCALAPPDATA') { $only[$one] = 'C:\nonexistent' }
    if ($env:SystemRoot) { $only.SystemRoot = $env:SystemRoot }
    try {
        $said = [string](Invoke-CompareProgram $Path @('--help') -Only $only)
        if (-not $said.Trim()) { throw [InvalidOperationException]::new('No help was told') }
        $bytes = [System.Text.Encoding]::UTF8.GetBytes((ConvertTo-CompareName $said))
        Add-CompareRow $Rows $Name ([ordered]@{ sha256 = Get-CompareHash $bytes })
    } catch {
        Add-CompareRow $Rows $Name ([ordered]@{ state = 'unreadable' })
    }
}

function Get-CompareTools($Rows) {
    if (Test-Path -LiteralPath $script:localswim -PathType Leaf) { Add-CompareHelp $Rows 'localswim help' $script:localswim }
    $known = [ordered]@{
        pwsh = 'C:\Program Files\PowerShell\7\pwsh.exe'
        git = 'C:\Program Files\Git\cmd\git.exe'
        gh = 'C:\Program Files\GitHub CLI\gh.exe'
        node = 'C:\Program Files\nodejs\node.exe'
        claude = $agentProfile + '\.local\bin\claude.exe'
        uv = $agentProfile + '\.local\bin\uv.exe'
        'nvidia-smi' = 'C:\Windows\System32\nvidia-smi.exe'
    }
    foreach ($name in $known.Keys) {
        $path = $known[$name]
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
            $found = Get-Command -Name ($name + '.exe') -CommandType Application -ErrorAction SilentlyContinue |
                Select-Object -First 1
            if ($null -eq $found) { continue }
            $path = $found.Source
        }
        try {
            $where = ConvertTo-ComparePlain (ConvertTo-CompareName $path)
            Add-CompareRow $Rows $name ([ordered]@{ version = Get-CompareVersion $path; path = $where })
        } catch {
            Add-CompareRow $Rows $name ([ordered]@{ state = 'unreadable' })
        }
    }
    $agentVersion = 'C:\Program Files\Amazon\AmazonCloudWatchAgent\CWAGENT_VERSION'
    if (Test-Path -LiteralPath $agentVersion -PathType Leaf) {
        $text = [IO.File]::ReadAllText($agentVersion).Trim()
        Add-CompareRow $Rows 'cloudwatch-agent' ([ordered]@{ version = ConvertTo-ComparePlain $text })
    }
    foreach ($modules in @(($agentProfile + '\AppData\Roaming\npm\node_modules'), 'C:\Program Files\nodejs\node_modules')) {
        if (-not (Test-Path -LiteralPath $modules -PathType Container)) { continue }
        foreach ($folder in @(Get-ChildItem -LiteralPath $modules -Directory -Force)) {
            $scoped = $folder.Name.StartsWith('@')
            $packages = if ($scoped) { @(Get-ChildItem -LiteralPath $folder.FullName -Directory -Force) } else { @($folder) }
            foreach ($package in $packages) {
                $document = Join-Path $package.FullName 'package.json'
                if (-not (Test-Path -LiteralPath $document -PathType Leaf)) { continue }
                $name = if ($folder.Name.StartsWith('@')) { $folder.Name + '/' + $package.Name } else { $package.Name }
                $where = if ($modules.StartsWith($agentProfile)) { 'npm ' } else { 'npm of node ' }
                $version = [string](Get-Content -LiteralPath $document -Raw | ConvertFrom-Json).version
                Add-CompareRow $Rows ($where + $name) ([ordered]@{ version = ConvertTo-ComparePlain $version })
            }
        }
    }
}

# ---- Services, tasks, users and settings ----------------------------------------------------------------------------

function Get-CompareServices($Rows) {
    foreach ($service in @(Get-CimInstance -ClassName Win32_Service)) {
        $name = $service.Name -replace '_[0-9a-f]{4,8}$', '_<luid>'
        Add-CompareRow $Rows $name ([ordered]@{
            start = [string]$service.StartMode
            delayed = [string]$service.DelayedAutoStart
            state = [string]$service.State
            account = ConvertTo-CompareName ([string]$service.StartName)
            command = ConvertTo-CompareCommand ([string]$service.PathName) ''
        })
    }
}

function Get-CompareTasks($Rows) {
    foreach ($task in @(Get-ScheduledTask)) {
        Test-CompareTime
        $actions = @($task.Actions | ForEach-Object {
            if (-not $_.PSObject.Properties['Execute']) { return 'a handler' }
            $line = ([string]$_.Execute + ' ' + [string]$_.Arguments).Trim()
            ConvertTo-CompareCommand $line ([string]$_.Execute)
        })
        $triggers = @($task.Triggers | ForEach-Object { if ($null -ne $_) { [string]$_.CimClass.CimClassName } } | Sort-Object)
        $user = [string]$task.Principal.UserId
        if (-not $user) { $user = [string]$task.Principal.GroupId }
        Add-CompareRow $Rows (($task.TaskPath + $task.TaskName).Replace('\', '/')) ([ordered]@{
            state = [string]$task.State
            action = $actions -join ' ; '
            user = ConvertTo-CompareName $user
            level = [string]$task.Principal.RunLevel
            triggers = $triggers -join ' '
        })
    }
}

function Get-CompareUsers($Rows) {
    foreach ($user in @(Get-LocalUser)) {
        Add-CompareRow $Rows $user.Name ([ordered]@{
            enabled = [string]$user.Enabled
            sid = ConvertTo-CompareName $user.SID.Value
            required = [string]$user.PasswordRequired
            expires = $(if ($null -eq $user.PasswordExpires) { 'never' } else { 'set' })
        })
    }
}

function Get-CompareGroups($Rows) {
    foreach ($group in @(Get-LocalGroup)) {
        $fields = [ordered]@{ sid = ConvertTo-CompareName $group.SID.Value }
        try {
            $members = @(Get-LocalGroupMember -SID $group.SID | ForEach-Object { ConvertTo-CompareName $_.Name } | Sort-Object)
            $fields.members = $members -join ','
        } catch {
            $fields.state = 'unreadable'
        }
        Add-CompareRow $Rows $group.Name $fields
    }
}

# A value of sshd's that MAY hold a secret, as compare-hosts-linux.py hides it: a hash of the line, and one harmless word.
function ConvertTo-CompareHidden([string]$Key, [string]$Value) {
    $word = ($Value.Trim() -split '\s+')[0]
    if ($word -match '^([A-Za-z_][A-Za-z0-9_]*)\s*=') { $word = $Matches[1] + '=' }
    elseif ($word -notmatch '^[A-Za-z0-9_.+/-]+$') { $word = '(a line)' }
    $hash = (Get-CompareHash ([System.Text.Encoding]::UTF8.GetBytes($Key + ' ' + $Value))).Substring(0, 16)
    return '#' + $hash + ' ' + $word
}

function Get-CompareSshd($Rows) {
    $found = [ordered]@{}
    foreach ($line in ((Invoke-CompareProgram 'C:\Windows\System32\OpenSSH\sshd.exe' @('-T')) -split "`n")) {
        $key, $value = $line.Trim() -split ' ', 2
        if (-not $key) { continue }
        if (-not $found.Contains($key)) { $found[$key] = @() }
        $value = ConvertTo-CompareName ([string]$value)
        if (($key -eq 'setenv' -or $key -like '*command') -and $value -ne 'none') {
            $value = ConvertTo-CompareHidden ([string]$key) $value
        }
        $found[$key] += $value
    }
    foreach ($key in $found.Keys) { Add-CompareRow $Rows $key ([ordered]@{ value = $found[$key] -join '; ' }) }
}

function Get-ComparePath($Rows) {
    foreach ($scope in @('Machine', 'User')) {
        $value = [string][Environment]::GetEnvironmentVariable('Path', $scope)
        if ($value) { Add-CompareRow $Rows $scope ([ordered]@{ value = ConvertTo-ComparePlain (ConvertTo-CompareName $value) }) }
    }
}

# What a variable or a registry value says: a hash, or set or empty where its name tells of a secret.
function Add-CompareSaid([System.Collections.IDictionary]$Fields, [string]$Name, [string]$Said) {
    if ($Name -match $script:secretName) {
        $Fields.value = $(if ($Said) { 'set' } else { 'empty' })
    } else {
        $Fields.hash = Get-CompareHash ([System.Text.Encoding]::UTF8.GetBytes((ConvertTo-CompareName $Said)))
    }
}

# The variables' names, with what each says.
function Get-CompareVariables($Rows, [string]$Scope, [System.Collections.IDictionary]$Variables) {
    foreach ($name in @($Variables.Keys | Sort-Object)) {
        $fields = [ordered]@{ there = 'yes' }
        Add-CompareSaid $fields $name ([string]$Variables[$name])
        Add-CompareRow $Rows ($Scope + ' ' + $name) $fields
    }
}

function Get-CompareEnvironment($Rows) {
    foreach ($scope in @('Machine', 'User')) {
        Get-CompareVariables $Rows $scope ([Environment]::GetEnvironmentVariables($scope))
    }
}

function Get-CompareFeatures($Rows) {
    foreach ($feature in @(Get-CimInstance -ClassName Win32_OptionalFeature)) {
        $state = @{ 1 = 'enabled'; 2 = 'disabled'; 3 = 'absent' }[[int]$feature.InstallState]
        Add-CompareRow $Rows ('optional ' + $feature.Name) ([ordered]@{ state = [string]$state })
    }
    foreach ($feature in @(Get-CimInstance -ClassName Win32_ServerFeature)) {
        Add-CompareRow $Rows ('server ' + $feature.Name) ([ordered]@{ state = 'installed' })
    }
}

# One query's filters, by the rule each belongs to. Asked for all rules at once, which is quick; rule by rule is not.
function Get-CompareByRule($Filters) {
    $found = @{}
    foreach ($filter in @($Filters)) { $found[[string]$filter.InstanceID] = $filter }
    return $found
}

function ConvertTo-CompareList($Values) {
    $text = @(@($Values) | ForEach-Object { [string]$_ } | Sort-Object) -join ','
    return ConvertTo-ComparePlain (ConvertTo-CompareName $text)
}

function Get-CompareFirewall($Rows) {
    $rules = @(Get-NetFirewallRule)
    $ports = Get-CompareByRule (Get-NetFirewallPortFilter -All)
    $addresses = Get-CompareByRule (Get-NetFirewallAddressFilter -All)
    $programs = Get-CompareByRule (Get-NetFirewallApplicationFilter -All)
    foreach ($rule in $rules) {
        Test-CompareTime
        $fields = [ordered]@{
            enabled = [string]$rule.Enabled
            action = [string]$rule.Action
            profile = [string]$rule.Profile
        }
        $id = [string]$rule.InstanceID
        $port = $ports[$id]
        $address = $addresses[$id]
        $program = $programs[$id]
        if ($null -eq $port -or $null -eq $address -or $null -eq $program) {
            $fields.state = 'unreadable'
        } else {
            $fields.protocol = [string]$port.Protocol
            $fields.localPort = ConvertTo-CompareList $port.LocalPort
            $fields.remotePort = ConvertTo-CompareList $port.RemotePort
            $fields.localAddress = ConvertTo-CompareList $address.LocalAddress
            $fields.remoteAddress = ConvertTo-CompareList $address.RemoteAddress
            $fields.program = ConvertTo-CompareList $program.Program
        }
        Add-CompareRow $Rows ($rule.DisplayName + ' | ' + $rule.Direction) $fields
    }
}

function Get-ComparePagefile($Rows) {
    $automatic = (Get-CimInstance -ClassName Win32_ComputerSystem).AutomaticManagedPagefile
    Add-CompareRow $Rows 'managed by Windows' ([ordered]@{ value = [string]$automatic })
    foreach ($file in @(Get-CimInstance -ClassName Win32_PageFileSetting)) {
        $sizes = [ordered]@{ initial = [string]$file.InitialSize; most = [string]$file.MaximumSize }
        Add-CompareRow $Rows ('set ' + $file.Name) $sizes
    }
    foreach ($file in @(Get-CimInstance -ClassName Win32_PageFileUsage)) {
        Add-CompareRow $Rows ('in use ' + $file.Name) ([ordered]@{ there = 'yes' })
    }
}

function Get-ComparePower($Rows) {
    # The plan's name, not its ID, which the mask would make the same as every other.
    $text = Invoke-CompareProgram 'C:\Windows\System32\powercfg.exe' @('/getactivescheme')
    if ($text -notmatch '\(([^)]+)\)') { throw [InvalidOperationException]::new('No plan was named') }
    Add-CompareRow $Rows 'power plan' ([ordered]@{ value = $Matches[1] })
}

function Get-CompareTime($Rows) {
    Add-CompareRow $Rows 'time zone' ([ordered]@{ value = (Get-TimeZone).Id })
    Add-CompareRow $Rows 'culture' ([ordered]@{ value = (Get-Culture).Name })
    Add-CompareRow $Rows 'system locale' ([ordered]@{ value = (Get-WinSystemLocale).Name })
}

# Every value under a key, for keys whose value names are not known here: hashed or told as set, never shown.
function Get-CompareKeyTree($Rows, [string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return }
    foreach ($key in @((Get-Item -LiteralPath $Path)) + @(Get-ChildItem -LiteralPath $Path -Recurse)) {
        foreach ($name in $key.GetValueNames()) {
            $fields = [ordered]@{ there = 'yes' }
            $said = (@($key.GetValue($name)) | ForEach-Object { [string]$_ }) -join ' '
            Add-CompareSaid $fields $name $said
            Add-CompareRow $Rows ($key.Name.Replace('\', '/') + ' : ' + $name) $fields
        }
    }
}

# The values that install.ps1, bootstrap.ps1 and the desktop's set-up set.
function Get-CompareRegistry($Rows) {
    $windows = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion'
    $nt = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
    $policies = 'HKLM:\SOFTWARE\Policies\Microsoft'
    $control = 'HKLM:\SYSTEM\CurrentControlSet\Control'
    $values = @(
        @("$policies\Windows\WindowsUpdate\AU", 'NoAutoUpdate'),
        @("$policies\Windows\WindowsUpdate\AU", 'NoAutoRebootWithLoggedOnUsers'),
        @('HKLM:\SOFTWARE\OpenSSH', 'DefaultShell'),
        @("$control\FileSystem", 'LongPathsEnabled'),
        @("$control\Power", 'HibernateEnabled'),
        @("$nt\Winlogon", 'AutoAdminLogon'),
        @("$nt\Winlogon", 'DefaultUserName'),
        @("$nt\Winlogon", 'DefaultDomainName'),
        @("$nt\Winlogon", 'AutoLogonCount'),
        @("$windows\Policies\System", 'InactivityTimeoutSecs'),
        @("$windows\Policies\System", 'EnableFirstLogonAnimation'),
        @('HKLM:\SOFTWARE\Microsoft\ServerManager', 'DoNotOpenServerManagerAtLogon'),
        @("$policies\Windows\OOBE", 'DisablePrivacyExperience'),
        @("$policies\Windows NT\Reliability", 'ShutdownReasonOn'),
        @("$policies\Windows NT\Reliability", 'ShutdownReasonUI'))
    foreach ($one in $values) {
        $value = 'not there'
        if (Test-Path -LiteralPath $one[0]) {
            $read = (Get-Item -LiteralPath $one[0]).GetValue($one[1], $null)
            if ($null -ne $read) { $value = ConvertTo-ComparePlain (ConvertTo-CompareName ([string]$read)) }
        }
        Add-CompareRow $Rows ($one[0] + ' : ' + $one[1]) ([ordered]@{ value = $value })
    }
    # A password in the registry is told as there or not, and never read into the document.
    $winlogon = "$nt\Winlogon"
    $names = @()
    if (Test-Path -LiteralPath $winlogon) { $names = @((Get-Item -LiteralPath $winlogon).GetValueNames()) }
    $there = $names -contains 'DefaultPassword'
    Add-CompareRow $Rows 'Winlogon holds a password' ([ordered]@{ value = [string]$there })
    $networkKey = "$control\Network\NewNetworkWindowOff"
    Add-CompareRow $Rows $networkKey ([ordered]@{ value = [string](Test-Path -LiteralPath $networkKey) })
    Get-CompareKeyTree $Rows 'HKLM:\SOFTWARE\Policies\Tailscale'
    Get-CompareKeyTree $Rows 'HKLM:\SOFTWARE\GSettings'
    Get-CompareKeyTree $Rows 'Registry::HKEY_USERS\S-1-5-18\Software\GSettings'
}

function Get-CompareKernel($Rows) {
    $system = Get-CimInstance -ClassName Win32_OperatingSystem
    $update = (Get-Item -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion').GetValue('UBR', '')
    Add-CompareRow $Rows 'release' ([ordered]@{ version = ConvertTo-ComparePlain ($system.Version + '.' + [string]$update) })
    Add-CompareRow $Rows 'edition' ([ordered]@{ value = [string]$system.Caption })
}

function Get-CompareDisk($Rows) {
    foreach ($disk in @(Get-CimInstance -ClassName Win32_LogicalDisk -Filter 'DriveType=3')) {
        Add-CompareRow $Rows ('drive ' + $disk.DeviceID) ([ordered]@{
            gib = [string][Math]::Round($disk.Size / 1GB)
            format = [string]$disk.FileSystem
        })
    }
}

# ---- The document ---------------------------------------------------------------------------------------------------

function Get-CompareSections {
    $files = @('C:\ProgramData\agentspace', 'C:\ProgramData\ssh', 'C:\Program Files\agentspace', $agentProfile,
        'C:\Program Files\Git\etc\gitconfig', 'C:\ProgramData\Amazon\EC2Launch\config\agent-config.yml')
    return [ordered]@{
        programs = { param($rows) Get-ComparePrograms $rows }
        appx = { param($rows) Get-CompareAppx $rows }
        tools = { param($rows) Get-CompareTools $rows }
        files = { param($rows) Get-CompareFiles $rows $files }.GetNewClosure()
        services = { param($rows) Get-CompareServices $rows }
        tasks = { param($rows) Get-CompareTasks $rows }
        users = { param($rows) Get-CompareUsers $rows }
        groups = { param($rows) Get-CompareGroups $rows }
        sshd = { param($rows) Get-CompareSshd $rows }
        path = { param($rows) Get-ComparePath $rows }
        environment = { param($rows) Get-CompareEnvironment $rows }
        features = { param($rows) Get-CompareFeatures $rows }
        firewall = { param($rows) Get-CompareFirewall $rows }
        pagefile = { param($rows) Get-ComparePagefile $rows }
        power = { param($rows) Get-ComparePower $rows }
        time = { param($rows) Get-CompareTime $rows }
        registry = { param($rows) Get-CompareRegistry $rows }
        kernel = { param($rows) Get-CompareKernel $rows }
        disk = { param($rows) Get-CompareDisk $rows }
    }
}

# The whole line. A section that fails keeps no rows and says why, by the failure's kind alone.
function Get-CompareDocument([System.Collections.IDictionary]$Sections, [string]$Project) {
    $collected = [System.Collections.Generic.List[object]]::new()
    foreach ($name in $Sections.Keys) {
        $rows = [System.Collections.Generic.List[object]]::new()
        $reason = ''
        try {
            Test-CompareTime
            & $Sections[$name] $rows
            if ($rows.Count -eq 0) { $reason = 'It found nothing' }
        } catch {
            $rows.Clear()
            $reason = 'It failed: ' + $_.Exception.GetBaseException().GetType().Name
        }
        $collected.Add([object[]]@($rows, $reason, $name))
    }
    # The project is as it was given, so that the comparer can tell two hosts apart.
    $document = [ordered]@{ format = '1'; system = 'windows/amd64'; project = $Project; sections = $collected; end = 'end' }
    return 'COMPARE-HOSTS ' + (ConvertTo-Json -InputObject $document -Depth 8 -Compress -EscapeHandling EscapeNonAscii)
}

function Invoke-CompareHosts {
    $lists = if ($ListsJson) { $ListsJson | ConvertFrom-Json } else { $null }
    $project = ''
    if ($null -ne $lists) {
        $project = [string]$lists.project
        foreach ($tree in @($lists.trees)) { [void]$script:trees.Add([string]$tree.path) }
        $script:unhashed = @($lists.unhashed | ForEach-Object { [string]$_.pattern })
        $sized = @($lists.unhashed | Where-Object { $_.PSObject.Properties['size'] -and $_.size })
        $script:sized = @($sized | ForEach-Object { [string]$_.pattern })
    }
    $sections = Get-CompareSections
    $machine = ''
    $addresses = @()
    try {
        $machine = [string](Get-LocalUser -Name agent).SID.AccountDomainSid.Value
        $addresses = @(Get-NetIPAddress -AddressFamily IPv4 | ForEach-Object { $_.IPAddress } |
                Where-Object { $_ -notmatch '^(127\.|169\.254\.)' })
    } catch { $machine = '' }
    # Without both names the rows would hold the host's own address and SID, so no section is read.
    if (-not $machine -or -not $addresses) {
        foreach ($name in @($sections.Keys)) { $sections[$name] = { throw 'The names of this host could not be read' } }
    }
    Set-CompareNames ([Environment]::MachineName) $addresses $machine $project
    [Console]::Out.WriteLine((Get-CompareDocument $sections $project))
}

if ($MyInvocation.InvocationName -ne '.') { Invoke-CompareHosts }
