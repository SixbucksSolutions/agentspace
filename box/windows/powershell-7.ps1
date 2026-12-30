# powershell-7.ps1: the pinned PowerShell for a Windows host (D103, D247, D255).
# RFC 2119 keywords. The capitals are load-bearing.
# - The first connection calls -Now under Windows PowerShell 5.1. Success is silent.
#   A failure throws so that the caller can write the set-up's one failed line.
# - install.ps1 calls -Next under PowerShell 7. A new version waits for the next
#   boot, and the caller receives the warning to record, or an empty string.

# - An elevated -Next -Laptop carries profiles and changed settings before
#   queuing the restart. It needs no patch job on the next boot (D256 R3).
param([switch]$Now, [switch]$Next, [switch]$Laptop)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

# Whether an account name is the host's own user agent (pin P17): the local machine's account,
# <computer name>\agent, the computer name read from the process, compared whole and
# case-insensitively, as Windows compares account names. A domain's agent, or any other \agent, is
# not it. It MUST stay pure, since the account guard calls it.
function Test-AgentspaceHostAgent([string]$AccountName) {
    [string]::Equals($AccountName, ([Environment]::MachineName + '\agent'), [StringComparison]::OrdinalIgnoreCase)
}

# No file, process or registry operation MAY come before the account guard.
# The laptop takes -Next too, from an elevated session (D255 H11).
if ($Now -eq $Next -or ($Laptop -and -not $Next) -or $args.Count -ne 0) { throw 'PowerShell 7 takes -Now, -Next or -Next -Laptop' }
if ($Laptop) {
    $principal = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
    if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'The laptop update needs an elevated administrator' }
} elseif (-not (Test-AgentspaceHostAgent ([System.Security.Principal.WindowsIdentity]::GetCurrent().Name))) {
    throw 'The host installer runs only as the local agent'
}

# The release, its published SHA-256 for PowerShell-<version>-win-x64.zip and its asset base.
$PowerShell7Version = '7.7.1'
$PowerShell7ZipSha256 = '8f4c3878c8da9a5a599c23294fd585ab3c4269a4ec140cf18b7904cdca132a48'
$PowerShell7ReleaseBase = 'https://github.com/PowerShell/PowerShell/releases/download'
$pwsh7Path = 'C:\Program Files\PowerShell\7\pwsh.exe'
$pwsh7Mark = 'C:\ProgramData\agentspace\setup\installing-powershell-7'

# Quotes one argument for a Windows command line, as the C runtime reads it back.
function ConvertTo-AgentspaceArgument([string]$Text) {
    if ($Text.Length -gt 0 -and $Text -notmatch '[\s"]') { return $Text }
    $built = New-Object System.Text.StringBuilder
    [void]$built.Append('"')
    $slashes = 0
    foreach ($ch in $Text.ToCharArray()) {
        if ($ch -eq [char]92) {
            $slashes++
            continue
        }
        if ($ch -eq [char]34) {
            [void]$built.Append([char]92, (2 * $slashes + 1))
        } elseif ($slashes -gt 0) {
            [void]$built.Append([char]92, $slashes)
        }
        [void]$built.Append($ch)
        $slashes = 0
    }
    if ($slashes -gt 0) { [void]$built.Append([char]92, (2 * $slashes)) }
    [void]$built.Append('"')
    return $built.ToString()
}

# icacls can print a summary even with /Q. Neither stream belongs on the set-up connection.
function Invoke-AgentspaceProgram([string]$FilePath, [string[]]$ArgumentList) {
    $startInfo = New-Object System.Diagnostics.ProcessStartInfo
    $startInfo.FileName = $FilePath
    $startInfo.Arguments = (@($ArgumentList | ForEach-Object { ConvertTo-AgentspaceArgument $_ }) -join ' ')
    $startInfo.UseShellExecute = $false
    $startInfo.RedirectStandardOutput = $true
    $startInfo.RedirectStandardError = $true
    $process = [System.Diagnostics.Process]::Start($startInfo)
    try {
        $process.BeginOutputReadLine()
        $process.BeginErrorReadLine()
        $process.WaitForExit()
        return $process.ExitCode
    } finally {
        $process.Dispose()
    }
}

# The version of the PowerShell 7 in a folder, as its pwsh.exe says it, and '' when it cannot be read.
function Get-AgentspacePowerShell7Version([string]$Folder) {
    try {
        return ([string][System.Diagnostics.FileVersionInfo]::GetVersionInfo((Join-Path $Folder 'pwsh.exe')).ProductVersion -split ' ')[0]
    } catch {
        return ''
    }
}

# Whether the PowerShell 7 in a folder starts, which it shows by saying its version. One whose pwsh.exe is there and a file
# beside it is not does not start, and one that says nothing for 2 minutes counts as such.
function Test-AgentspacePowerShell7([string]$Folder) {
    $program = Join-Path $Folder 'pwsh.exe'
    if (-not (Test-Path -LiteralPath $program -PathType Leaf)) { return $false }
    $startInfo = New-Object System.Diagnostics.ProcessStartInfo
    $startInfo.FileName = $program
    $startInfo.Arguments = '-Version'
    $startInfo.UseShellExecute = $false
    $startInfo.RedirectStandardOutput = $true
    $startInfo.RedirectStandardError = $true
    try { $process = [System.Diagnostics.Process]::Start($startInfo) } catch { return $false }
    try {
        $said = $process.StandardOutput.ReadToEndAsync()
        $process.BeginErrorReadLine()
        if (-not $process.WaitForExit(120000)) {
            $process.Kill()
            return $false
        }
        return ($process.ExitCode -eq 0 -and $said.Wait(5000) -and $said.Result -match '^PowerShell [0-9]')
    } catch {
        return $false
    } finally {
        $process.Dispose()
    }
}

# Removes a folder when it is there, tried for two seconds, since a scanner can hold a file for a moment.
function Remove-AgentspaceTree([string]$Path) {
    for ($i = 0; [IO.Directory]::Exists($Path); $i++) {
        $why = 'it is still there'
        try { [IO.Directory]::Delete($Path, $true) } catch { $why = $_.Exception.GetBaseException().Message }
        if (-not [IO.Directory]::Exists($Path)) { return }
        if ($i -ge 20) { throw ($Path + ' could not be removed: ' + $why) }
        Start-Sleep -Milliseconds 100
    }
}

# Gives a folder another name on its own volume, tried for 30 seconds, since a scanner can hold a new file for a moment.
function Move-AgentspaceFolder([string]$From, [string]$To) {
    $tried = [System.Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        try {
            [IO.Directory]::Move($From, $To)
            return
        } catch {
            if ($tried.Elapsed.TotalSeconds -ge 30) { throw $_.Exception.GetBaseException() }
            Start-Sleep -Milliseconds 100
        }
    }
}

# Removes a ready folder. Windows may have it queued to become `7` at the next start, so it MUST lose its name in one
# step, before anything of it is removed: a cut leaves it whole, or gone from the name that is queued.
function Remove-AgentspaceReadyFolder([string]$Path) {
    if (-not [IO.Directory]::Exists($Path)) { return }
    $unpacking = Join-Path (Split-Path -Parent $Path) 'agentspace-unpacking'
    Remove-AgentspaceTree $unpacking
    Move-AgentspaceFolder $Path $unpacking
    Remove-AgentspaceTree $unpacking
}

# Makes one release of PowerShell 7 ready beside Folder, in agentspace-<Version>, and returns that folder. It MUST get
# its name only once it is whole: every file written through to the disk, and the owner and the rights as the MSI's
# files had them. Until then it is agentspace-unpacking, which nothing uses.
# - The zip's SHA-256 is taken from the same open file that is unpacked, before anything of it is used.
# - The zip stays open until the rename, so a second run at the same time fails at its download and touches nothing.
# - It throws one error for a failed download, a hash that differs or a failed unpacking, and removes the zip whatever
#   happens.
function Save-AgentspacePowerShell7([string]$Version, [string]$Sha256, [string]$ReleaseBase, [string]$Folder, [string]$OwnerSid = 'S-1-5-18') {
    $parent = Split-Path -Parent $Folder
    $ready = Join-Path $parent ('agentspace-' + $Version)
    if ([IO.File]::Exists((Join-Path $ready 'pwsh.exe'))) { return $ready }
    Remove-AgentspaceReadyFolder $ready
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $release = 'v' + $Version
    $zipName = 'PowerShell-' + $Version + '-win-x64.zip'
    $zipUrl = $ReleaseBase + '/' + $release + '/' + $zipName
    $zipPath = Join-Path ([IO.Path]::GetTempPath()) $zipName
    $unpacking = Join-Path $parent 'agentspace-unpacking'
    # Only PowerShell 7 has a limit for a download that stalls.
    $stalled = @{}
    if ($PSVersionTable.PSVersion.Major -ge 7) { $stalled['OperationTimeoutSeconds'] = 60 }
    $stream = $null
    $refused = ''
    try {
        try {
            Invoke-WebRequest @stalled -UseBasicParsing -Uri $zipUrl -OutFile $zipPath -TimeoutSec 600
        } catch {
            throw ($zipName + ' could not be downloaded from release ' + $release + ', ' + $zipUrl + ': ' + $_.Exception.Message)
        }
        try {
            $stream = New-Object System.IO.FileStream($zipPath, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
            $actual = [BitConverter]::ToString([System.Security.Cryptography.SHA256]::Create().ComputeHash($stream)).Replace('-', '').ToLowerInvariant()
            if ($actual -cne $Sha256.ToLowerInvariant()) {
                $refused = $zipName + ' from release ' + $release + ' has SHA-256 ' + $actual + ', not the pinned ' + $Sha256 + '; it was removed and nothing was installed'
            } else {
                [void]$stream.Seek(0, [IO.SeekOrigin]::Begin)
                Remove-AgentspaceTree $unpacking
                [void][IO.Directory]::CreateDirectory($unpacking)
                $root = [IO.Path]::GetFullPath($unpacking) + [IO.Path]::DirectorySeparatorChar
                # Add-Type is not used: both PowerShells load the zip's classes by this name.
                [void][Reflection.Assembly]::Load('System.IO.Compression, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089')
                $archive = New-Object System.IO.Compression.ZipArchive($stream, [System.IO.Compression.ZipArchiveMode]::Read)
                foreach ($entry in $archive.Entries) {
                    $target = [IO.Path]::GetFullPath($root + $entry.FullName)
                    if (-not $target.StartsWith($root, [StringComparison]::Ordinal)) { throw ('its entry ' + $entry.FullName + ' is outside the folder') }
                    if ($entry.FullName.EndsWith('/')) {
                        [void][IO.Directory]::CreateDirectory($target)
                        continue
                    }
                    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($target))
                    $file = New-Object System.IO.FileStream($target, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None, 1048576)
                    try {
                        $content = $entry.Open()
                        try { $content.CopyTo($file) } finally { $content.Dispose() }
                        $file.Flush($true)
                    } finally {
                        $file.Dispose()
                    }
                }
                # The settings as this version came with them, by which a later run knows whether somebody changed them.
                $settings = Join-Path $unpacking 'powershell.config.json'
                if ([IO.File]::Exists($settings)) {
                    $asItCame = Join-Path $unpacking 'agentspace-powershell.config.json'
                    [IO.File]::Copy($settings, $asItCame)
                    $file = New-Object System.IO.FileStream($asItCame, [IO.FileMode]::Open, [IO.FileAccess]::Write)
                    try { $file.Flush($true) } finally { $file.Dispose() }
                }
                # What agent makes is agent's own. While there is no Folder, the folder that holds it is one that this
                # function made, in this run or in one that was cut off.
                $owner = '*' + $OwnerSid
                $rights = @()
                if (-not [IO.Directory]::Exists($Folder)) { $rights += @(@($parent, '/setowner', $owner, '/Q'), @($parent, '/reset', '/Q')) }
                $rights += @(@($unpacking, '/setowner', $owner, '/T', '/Q'), @($unpacking, '/reset', '/T', '/Q'))
                foreach ($words in $rights) {
                    $code = Invoke-AgentspaceProgram 'C:\Windows\System32\icacls.exe' $words
                    if ($code -ne 0) { throw ('icacls ' + $words[1] + ' exited ' + $code + ' on ' + $words[0]) }
                }
                Move-AgentspaceFolder $unpacking $ready
            }
        } catch {
            throw ($zipName + ' from release ' + $release + ' could not be unpacked: ' + $_.Exception.GetBaseException().Message)
        }
    } finally {
        if ($null -ne $stream) { $stream.Dispose() }
        Remove-Item -LiteralPath $zipPath -Force -ErrorAction SilentlyContinue
    }
    if ($refused -ne '') { throw $refused }
    return $ready
}

# Only the idle check and the port guard MAY be paused here. A patch or a boot
# may be in the middle of installing something and MUST NOT be interrupted.
# The port guard stops last and starts first. Task Scheduler ignores a start while
# the old instance is still running, so wait for each stop before the rename.
function Switch-AgentspacePowerShell7Folder([string]$Folder, [string]$Ready, [string]$Old) {
    $program = Join-Path $Folder 'pwsh.exe'
    $taskPath = '\agentspace\'
    $stopped = @()
    $swapped = $false
    try {
        foreach ($name in 'agentspace-idle', 'agentspace-forwards') {
            # A first install cut short may have registered none of these.
            $task = Get-ScheduledTask -TaskPath $taskPath -TaskName $name -ErrorAction SilentlyContinue
            if ($null -eq $task -or [string]$task.State -ne 'Running' -or
                $task.Actions.Count -ne 1 -or $task.Actions[0].Execute -ne $program) { continue }
            Stop-ScheduledTask -TaskPath $taskPath -TaskName $name -ErrorAction Stop
            $stopped = @($name) + $stopped
            $watch = [Diagnostics.Stopwatch]::StartNew()
            while ([string](Get-ScheduledTask -TaskPath $taskPath -TaskName $name -ErrorAction Stop).State -eq 'Running') {
                if ($watch.Elapsed.TotalSeconds -ge 30) { throw ($name + ' did not stop within 30 seconds') }
                Start-Sleep -Milliseconds 100
            }
        }
        try {
            Move-AgentspaceFolder $Folder $Old
        } catch {
            throw ($Folder + ' could not be moved away, as when a program still runs from it, which the host''s next start ends: ' + $_.Exception.GetBaseException().Message)
        }
        Move-AgentspaceFolder $Ready $Folder
        $swapped = $true
    } finally {
        # Try every restart even if one fails. A failed move keeps its own error.
        $refused = @()
        foreach ($name in $stopped) {
            try {
                Start-ScheduledTask -TaskPath $taskPath -TaskName $name -ErrorAction Stop
            } catch {
                $refused += $name
            }
        }
        if ($swapped -and $refused.Count) { throw ('Task Scheduler refused to restart ' + ($refused -join ', ')) }
    }
}

# Puts one release of PowerShell 7 in Folder, on a host that has none there, whose last install was cut off or whose
# PowerShell 7 does not start. What is there goes to agentspace-old. A Folder of this version that starts stays: it gets
# its name by a rename alone, so only the mark of the run that made it was left.
function Install-AgentspacePowerShell7([string]$Version, [string]$Sha256, [string]$ReleaseBase, [string]$Folder, [string]$OwnerSid = 'S-1-5-18') {
    if ((Get-AgentspacePowerShell7Version $Folder) -ceq $Version -and (Test-AgentspacePowerShell7 $Folder)) { return }
    $ready = Save-AgentspacePowerShell7 $Version $Sha256 $ReleaseBase $Folder $OwnerSid
    if ([IO.Directory]::Exists($Folder)) {
        $old = Join-Path (Split-Path -Parent $Folder) 'agentspace-old'
        Remove-AgentspaceTree $old
        Switch-AgentspacePowerShell7Folder $Folder $ready $old
    } else {
        Move-AgentspaceFolder $ready $Folder
    }
    $program = Join-Path $Folder 'pwsh.exe'
    if (-not (Test-Path -LiteralPath $program -PathType Leaf)) { throw ($program + ' is still missing after the install of release v' + $Version) }
}

# Writes a mark whole and through to the disk, so that a power cut cannot leave a tool half installed with
# no mark. A program that looks at it at that moment can have it open, so it is tried for two seconds.
function Write-AgentspaceMark([string]$MarkPath, [string]$Text) {
    [void][IO.Directory]::CreateDirectory((Split-Path -Parent $MarkPath))
    $bytes = [Text.Encoding]::ASCII.GetBytes($Text + "`n")
    for ($i = 0; $true; $i++) {
        try {
            $stream = New-Object System.IO.FileStream($MarkPath, [IO.FileMode]::Create, [IO.FileAccess]::Write, [IO.FileShare]::Read, 4096, [IO.FileOptions]::WriteThrough)
            try {
                $stream.Write($bytes, 0, $bytes.Length)
                $stream.Flush($true)
            } finally {
                $stream.Dispose()
            }
            return
        } catch {
            if ($i -ge 20) { throw }
            Start-Sleep -Milliseconds 100
        }
    }
}

# Takes a mark away, tried for two seconds as its writing is.
function Remove-AgentspaceMark([string]$MarkPath) {
    for ($i = 0; $true; $i++) {
        try {
            [IO.File]::Delete($MarkPath)
            return
        } catch {
            if ($i -ge 20) { throw }
            Start-Sleep -Milliseconds 100
        }
    }
}

# Windows' list of what it renames at its next start, as pairs of a path and its new name: Ours, those of agentspace's
# folders in Parent, and Others, every other program's, both in their order.
function Read-AgentspaceRenameList([Microsoft.Win32.RegistryKey]$Key, [string]$Parent) {
    $list = @([string[]]$Key.GetValue('PendingFileRenameOperations', [string[]]@()))
    # A path that lost its second half is one to delete. Without this, every pair after it would be read one off.
    if ($list.Count % 2 -eq 1) { $list += '' }
    $read = @{ Ours = @(); Others = @() }
    for ($i = 0; $i -lt $list.Count; $i += 2) {
        $pair = @($list[$i], $list[$i + 1])
        if (($pair -join '|') -like ('*\??\' + $Parent + '\agentspace-*')) { $read.Ours += $pair } else { $read.Others += $pair }
    }
    return $read
}

# Writes that list whole, in one write, through to the disk.
function Write-AgentspaceRenameList([Microsoft.Win32.RegistryKey]$Key, [string[]]$List) {
    if ($List.Count -gt 0) { $Key.SetValue('PendingFileRenameOperations', $List, [Microsoft.Win32.RegistryValueKind]::MultiString) } else { $Key.DeleteValue('PendingFileRenameOperations', $false) }
    $Key.Flush()
}

# A laptop has no patch job after a restart. Only the profiles shared by all users
# and settings somebody changed travel with it (the same rule as agentspace-tools.ps1).
function Get-AgentspacePowerShell7PersonalFiles([string]$Folder) {
    foreach ($name in @('profile.ps1', 'Microsoft.PowerShell_profile.ps1')) {
        if ([IO.File]::Exists((Join-Path $Folder $name))) { $name }
    }
    $settings = Join-Path $Folder 'powershell.config.json'
    if (-not [IO.File]::Exists($settings)) { return }
    $original = Join-Path $Folder 'agentspace-powershell.config.json'
    # The settings shipped by the last MSI, which did not leave a second copy.
    $hash = '98c0e5b6ee17eb8b8f4e4940c2b2528689cec8470db4bde427ad16d90d6a52d4'
    if ([IO.File]::Exists($original)) { $hash = (Get-FileHash -LiteralPath $original -Algorithm SHA256).Hash }
    if ((Get-FileHash -LiteralPath $settings -Algorithm SHA256).Hash -ne $hash) { 'powershell.config.json' }
}

# What was edited between staging the previous release and restarting can be in
# the old folder alone. Keep that folder under a fresh name in that case.
function Remove-AgentspaceLaptopPrevious([string]$Folder, [string]$Old) {
    if (-not (Test-AgentspacePowerShell7 $Folder)) { throw 'The current PowerShell 7 does not start. The previous installation was kept.' }
    if (-not [IO.Directory]::Exists($Old)) { return }
    foreach ($name in (Get-AgentspacePowerShell7PersonalFiles $Old)) {
        $current = Join-Path $Folder $name
        if (-not [IO.File]::Exists($current) -or
            (Get-FileHash -LiteralPath $current -Algorithm SHA256).Hash -ne (Get-FileHash -LiteralPath (Join-Path $Old $name) -Algorithm SHA256).Hash) {
            Move-AgentspaceFolder $Old ($Old + '-' + [DateTime]::UtcNow.Ticks)
            return
        }
    }
    Remove-AgentspaceTree $Old
}

# Brings a host that has another PowerShell 7 to Version. Programs run from Folder at all times and Windows renames no
# folder in use, so the new one is made ready beside it, and Windows itself changes the two at its next start, before
# any program runs. It MUST NOT move, change or end anything of Folder. Returns '' when there is nothing to say, and
# otherwise one warning's text, a failure's too.
# - Windows takes the pairs in their order and passes over one that cannot be done. The third pair puts the old one back
#   when the second could not put the new one in place.
# - The list is every program's, and an installer beside this run can add to it. So it is read again right before the
#   write, and only pairs of agentspace's folders are taken out: an earlier version's before its folder is removed, so
#   that Windows never finds half a folder under a name of the list.
function Update-AgentspacePowerShell7([string]$Version, [string]$Sha256, [string]$ReleaseBase, [string]$Folder, [string]$SessionKey, [string]$OwnerSid = 'S-1-5-18', [switch]$ForLaptop) {
    $now = Get-AgentspacePowerShell7Version $Folder
    try {
        $parent = Split-Path -Parent $Folder
        if ($ForLaptop) { Remove-AgentspaceLaptopPrevious $Folder (Join-Path $parent 'agentspace-old') }
        $readyName = 'agentspace-' + $Version
        $ready = Join-Path $parent $readyName
        $old = Join-Path $parent 'agentspace-old'
        $wanted = @()
        if ($now -cne $Version) { foreach ($path in @($Folder, $old, $ready, $Folder, $old, $Folder)) { $wanted += ('\??\' + $path) } }

        # Opened to write, since only the object that wrote can flush the key to the disk.
        $key = (Get-Item -LiteralPath $SessionKey).OpenSubKey('', $true)
        $renames = Read-AgentspaceRenameList $key $parent
        if ($renames.Ours.Count -gt 0 -and ($ForLaptop -or ($renames.Ours -join '|') -ne ($wanted -join '|'))) { Write-AgentspaceRenameList $key $renames.Others }
        foreach ($path in [IO.Directory]::GetDirectories($parent, 'agentspace-*')) {
            $name = [IO.Path]::GetFileName($path)
            if ($name -match '^agentspace-[0-9]' -and ($name -ne $readyName -or $now -ceq $Version)) { Remove-AgentspaceReadyFolder $path }
        }
        if ($now -ceq $Version) {
            Remove-AgentspaceTree (Join-Path $parent 'agentspace-unpacking')
            return ''
        }
        # The first pair cannot be done while it is there, and what somebody changed in it is not taken over yet.
        if ([IO.Directory]::Exists($old)) { throw ($old + ' is still there, which the patch run of a start takes away') }
        # Nothing MAY be queued until the laptop's copy is complete. A retry
        # starts with the original release even if a previous copy was interrupted.
        if ($ForLaptop) { Remove-AgentspaceReadyFolder $ready }
        $ready = Save-AgentspacePowerShell7 $Version $Sha256 $ReleaseBase $Folder $OwnerSid
        if ($ForLaptop) {
            foreach ($name in (Get-AgentspacePowerShell7PersonalFiles $Folder)) {
                $to = Join-Path $ready $name
                [IO.File]::Copy((Join-Path $Folder $name), $to, $true)
                $file = [IO.File]::OpenWrite($to)
                try { $file.Flush($true) } finally { $file.Dispose() }
            }
        }
        if (-not [IO.File]::Exists((Join-Path $ready 'pwsh.exe'))) { throw ($ready + ' has no pwsh.exe') }
        $renames = Read-AgentspaceRenameList $key $parent
        if (($renames.Ours -join '|') -ne ($wanted -join '|')) { Write-AgentspaceRenameList $key ($renames.Others + $wanted) }
        return ('This host has PowerShell ' + $now + ' until its next start, which puts ' + $Version + ' in its place')
    } catch {
        if ($ForLaptop) { throw }
        return ('PowerShell ' + $now + ' could not be brought to ' + $Version + ': ' + ($_.Exception.GetBaseException().Message -replace '\s+', ' ') + '; the host is usable, and the next sync tries again')
    }
}

# A lost connection can leave its download running. Both modes use the same folders
# and MUST hold this lock from the first look until the last change. Windows closes
# the handle even when the process dies. The file itself stays between runs.
function Invoke-AgentspacePowerShell7Locked([string]$LockPath, [scriptblock]$Action, [int]$LimitSeconds = 900) {
    [void][IO.Directory]::CreateDirectory((Split-Path -Parent $LockPath))
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        try {
            $lock = [IO.File]::Open($LockPath, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
            break
        } catch {
            # Retry a sharing violation only. A full disk or bad path fails at once.
            if (($_.Exception.GetBaseException().HResult -band 0xffff) -ne 32) { throw }
            if ($watch.Elapsed.TotalSeconds -ge $LimitSeconds) { throw 'Another PowerShell 7 install still holds the lock' }
            Start-Sleep -Milliseconds 100
        }
    }
    try { & $Action } finally { $lock.Dispose() }
}

# An unmarked version that starts stays in use until -Next has queued its replacement.
# The mark survives an interrupted install, including a cut after the last rename.
function Invoke-AgentspacePowerShell7Now([string]$Version, [string]$Sha256, [string]$ReleaseBase, [string]$Folder, [string]$MarkPath, [string]$OwnerSid = 'S-1-5-18') {
    if (-not (Test-Path -LiteralPath $MarkPath) -and (Test-AgentspacePowerShell7 $Folder)) { return }
    Write-AgentspaceMark $MarkPath 'starting'
    Install-AgentspacePowerShell7 $Version $Sha256 $ReleaseBase $Folder $OwnerSid
    if (-not (Test-AgentspacePowerShell7 $Folder)) { throw 'PowerShell 7 does not start after its install' }
    Remove-AgentspaceMark $MarkPath
}

$pwsh7Folder = Split-Path -Parent $pwsh7Path
Invoke-AgentspacePowerShell7Locked ($pwsh7Mark + '.lock') {
    if ($Now) {
        Invoke-AgentspacePowerShell7Now $PowerShell7Version $PowerShell7ZipSha256 $PowerShell7ReleaseBase $pwsh7Folder $pwsh7Mark
    } else {
        Update-AgentspacePowerShell7 $PowerShell7Version $PowerShell7ZipSha256 $PowerShell7ReleaseBase $pwsh7Folder 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager' -ForLaptop:$Laptop
    }
}
