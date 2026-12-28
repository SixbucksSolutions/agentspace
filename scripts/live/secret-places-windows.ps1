#Requires -Version 7
# RFC 2119 keywords; the capitals are load-bearing. Process tool, not product.
#
# Finds every place on a new Windows host where a secret lies or could lie, and names it, never its value (#0651).
# secret-places.py sends it to the host; secret-places.json judges what it finds. Run as agent, an administrator.
# - It MUST change nothing and write no file.
# - It MUST NOT print a value, a part of one, its length or its hash, in an error either: an exception is told by its
#   type's name alone.
# - It starts cmdkey alone, and ends nothing.
# - For the tests, variables set before it: SecretPlacesRoot, a made-up tree that stands for C:\; SecretPlacesSystem, in
#   place of every reading of Windows; SecretPlacesAccess, in place of a file's access rules; SecretPlacesNoMain.
# - SecretPlacesRules, set by secret-places.py, holds the skip rules.

$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'

$spMostFile = 32MB; $spMostFinds = 3000; $spMostTold = 100; $spMostSeconds = 170; $spOverlap = 16384
$spRoots = 'C:\', 'C:\Windows\Temp\', 'C:\Windows\Panther\', 'C:\Windows\System32\config\systemprofile\',
  'C:\Windows\ServiceProfiles\'
$spLeftoverRoots = 'C:\relay\', 'C:\Windows\Temp\', 'C:\Temp\', 'C:\Users\agent\'
$spGitSystem = 'C:\Program Files\Git\etc\gitconfig'
$spArchive = '\.(tar|tgz|zip|7z|gz|xz|zst|bz2)$'
$spNames = '.credentials.json', 'auth.json', 'bot.env', 'github.env', 'hosts.yml', '.git-credentials', '.netrc', '_netrc',
  '.npmrc', '.pypirc', 'credentials', 'credentials.json', 'credentials.toml', 'leases.json', 'server-state.conf',
  'tailscaled.state', 'tailscale-join-key'
$spEnvironmentName = 'TOKEN|SECRET|PASSWORD|PASSWD|API_?KEY|ACCESS_KEY|PRIVATE_KEY'

$before = '(?<![A-Za-z0-9])'
$spShapes = @(
  @{ Kind = 'private-key'; Literals = @('PRIVATE KEY')
     Pattern = '-----BEGIN [A-Z0-9 ]{0,40}PRIVATE KEY(?: BLOCK)?-----(?:\r|\n|\\r|\\n)+' +
    '(?:[A-Za-z][A-Za-z0-9-]{0,40}:[^\r\n\\]{0,200}(?:\r|\n|\\r|\\n)+){0,8}[ \t]*[A-Za-z0-9+/]{32}' }
  @{ Kind = 'ssh-certificate'; Literals = @('-cert-v01@openssh.com')
     Pattern = '(?:ssh-(?:rsa|dss|ed25519)|ecdsa-sha2-nistp[0-9]+|sk-[a-z0-9-]{1,40})' +
    '-cert-v01@openssh\.com[ \t]+AAAA[A-Za-z0-9+/=]{100}' }
  @{ Kind = 'github-token'; Literals = @('ghp_', 'gho_', 'ghu_', 'ghs_', 'ghr_', 'github_pat_')
     Pattern = $before + '(?:gh[pousr]_[A-Za-z0-9]{30}|github_pat_[A-Za-z0-9_]{30})' }
  @{ Kind = 'anthropic-key'; Literals = @('sk-ant-'); Pattern = $before + 'sk-ant-[A-Za-z0-9_-]{20}' }
  @{ Kind = 'openai-key'; Literals = @('sk-', 'sess-')
     Pattern = $before + '(?:sk-(?!ant-|ssh-|ecdsa-)(?=[A-Za-z0-9_-]{0,200}?[0-9])[A-Za-z0-9_-]{20}' +
    '|sess-(?=[A-Za-z0-9]{0,200}?[0-9])[A-Za-z0-9]{24})' }
  @{ Kind = 'aws-key-id'; Literals = @('AKIA', 'ASIA'); Pattern = '(?<![A-Za-z0-9])(?:AKIA|ASIA)[A-Z0-9]{16}(?![A-Za-z0-9])' }
  @{ Kind = 'tailscale-key'; Literals = @('tskey-')
     Pattern = 'tskey-(?:(?:auth|api|client|scim|webhook)-[A-Za-z0-9-]{10}|[A-Za-z0-9]{16})' }
  @{ Kind = 'tailscale-node-key'; Literals = @('privkey:'); Pattern = 'privkey:[0-9a-f]{64}' }
  @{ Kind = 'jwt'; Literals = @('eyJ'); Pattern = $before + 'eyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8}' }
  @{ Kind = 'slack-token'; Literals = @('xox', 'xapp-')
     Pattern = $before + '(?:xox[abeoprs]-(?=[A-Za-z-]{0,60}?[0-9])[A-Za-z0-9-]{10}|xapp-[0-9]-[A-Za-z0-9-]{20})' }
  @{ Kind = 'pypi-token'; Literals = @('pypi-'); Pattern = $before + 'pypi-[A-Za-z0-9_-]{50}' }
  @{ Kind = 'npm-token'; Literals = @('npm_'); Pattern = '(?<![A-Za-z0-9])npm_[A-Za-z0-9]{36}' }
)
foreach ($shape in $spShapes) { $shape.Regex = [regex]::new($shape.Pattern, 'CultureInvariant') }
$spAuthorization = [regex]::new('authorization\\?["'']?[ \t]*[:=][ \t]*\\?["'']?' +
    '(?:(?:bearer|basic|token|apikey)[ \t]+)?' +
    '(?=[a-z._~+/=-]{0,200}?[0-9])[a-z0-9._~+/=-]{16}', 'CultureInvariant')
$spUrl = [regex]::new('://[A-Za-z0-9._%+~-]{0,64}:' +
    '[^\s/@:''"<>`$\\{}()\[\],;|*]{3,128}@[A-Za-z0-9\[]', 'CultureInvariant')
$spKeyword = [regex]::new('token|secret|passw(?:or)?d|api[_-]?key', 'CultureInvariant')
$spTail = [regex]::new('\G(\\?["''])?([ \t]*)(=>|=|:)([ \t]*)' +
    '(?:(\\?["''])((?:[^"''\\\r\n]|\\[^"''\r\n]){1,512})\\?["'']' +
    '|([^\s"'';|&<>`]{1,512}))', 'CultureInvariant')
$spFlag = [regex]::new('(?:^| |")(?:--?|/)[a-z-]{0,40}(?:token|secret|password|api-?key)' +
    '[a-z-]{0,20}[ :]+(?![-/])[^ ]{6}', 'IgnoreCase')
$spNotSecrets = 'true', 'false', 'yes', 'no', 'none', 'null', 'unset', 'disabled', 'enabled', 'required', 'optional'

# Whether a value written after a secret's name is one, and not a placeholder, a setting or a piece of code.
function Test-SecretPlacesLiteral([string]$Name, [string]$Value, [bool]$Quoted, [bool]$Spaced) {
  if (-not $Quoted) { $Value = $Value.TrimEnd(',', ')', ']', '}', ';') }
  $low = $Value.ToLowerInvariant(); $Name = $Name.ToLowerInvariant()
  if ($Value.Length -lt 4 -or '$%<{[(*=@'.Contains($Value[0])) { return $false }
  if ($low -cin $spNotSecrets -or $Value -cmatch '^[0-9]{1,9}$') { return $false }
  $setting = '(file|path|dir|directory|url|uri|name|type|prompt|field|ttl|seconds|regex|pattern|env|var)$'
  if ($Name -cmatch $setting) { return $false }
  if ($Value -cmatch '^(?:~|[A-Za-z]:)?[/\\](?:[\w.-]+[/\\])+[\w.-]*$' -or $Value -cmatch '^[xX*.]+$') { return $false }
  if ($low -ceq $Name.Trim('-', '_', '.')) { return $false }
  if ($Quoted) { return (-not ',); '.Contains($Value[0])) -and $Value -cnotmatch '^[A-Z_]+$' }
  if ($Value.Contains('(') -or $Value -cmatch '^[A-Za-z_]+(?:\.[A-Za-z_]+)+$') { return $false }
  if ($Spaced -and ($Value -cmatch '^[A-Za-z_][\w.]*\[' -or $Value -cmatch '^[A-Za-z_][A-Za-z_.-]*$')) { return $false }
  return $true
}

# Whether a name that holds TOKEN, SECRET, PASSWORD or API_KEY is given a literal value anywhere in the text.
function Test-SecretPlacesAssignment([string]$Text, [string]$Low, [bool]$AtStart, [bool]$Final) {
  $nameChar = '^[A-Za-z0-9_.-]$'
  foreach ($hit in $spKeyword.Matches($Low)) {
    $start = $hit.Index; $end = $hit.Index + $hit.Length
    while ($start -gt 0 -and $hit.Index - $start -lt 80 -and [string]$Text[$start - 1] -cmatch $nameChar) { $start-- }
    while ($end -lt $Text.Length -and $end - $hit.Index -lt 100 -and [string]$Text[$end] -cmatch $nameChar) { $end++ }
    $m = $spTail.Match($Text, $end)
    if (-not $m.Success) { continue }
    $quoted = $m.Groups[5].Success
    $value = if ($quoted) { $m.Groups[6].Value } else { $m.Groups[7].Value }
    if ($m.Groups[3].Value -ceq ':' -and -not ($m.Groups[1].Success -and $quoted)) {
      $at = $start
      while ($at -gt 0 -and " `t`"'-".Contains($Text[$at - 1])) { $at-- }
      $lineStart = if ($at -gt 0) { "`r`n".Contains($Text[$at - 1]) } else { $AtStart }
      if (-not $lineStart) { continue }
      if (-not $quoted) {
        $after = $m.Index + $m.Length
        $rest = $Text.Substring($after, [Math]::Min(40, $Text.Length - $after)).TrimStart(' ', "`t")
        $ends = ($rest.Length -gt 0 -and "`r`n#".Contains($rest[0])) -or ($rest.Length -eq 0 -and $Final)
        if ($value.Length -lt 8 -or -not $ends) { continue }
      }
    }
    $spaced = $m.Groups[2].Length -gt 0 -or $m.Groups[4].Length -gt 0
    if (Test-SecretPlacesLiteral $Text.Substring($start, $end - $start) $value $quoted $spaced) { return $true }
  }
  return $false
}

# Adds to Have the kind of every shape that the text holds.
function Add-SecretPlacesKinds([string]$Text, [bool]$AtStart, [bool]$Final, [Collections.Generic.HashSet[string]]$Have) {
  foreach ($shape in $spShapes) {
    if ($Have.Contains($shape.Kind)) { continue }
    foreach ($literal in $shape.Literals) {
      if ($Text.Contains($literal)) {
        if ($shape.Regex.IsMatch($Text)) { [void]$Have.Add($shape.Kind) }
        break
      }
    }
  }
  $low = $Text.ToLowerInvariant()
  if ($low.Contains('authorization') -and $spAuthorization.IsMatch($low)) { [void]$Have.Add('authorization-header') }
  if ($Text.Contains('://') -and $spUrl.IsMatch($Text)) { [void]$Have.Add('url-password') }
  if (-not $Have.Contains('secret-assignment') -and (Test-SecretPlacesAssignment $Text $low $AtStart $Final)) {
    [void]$Have.Add('secret-assignment')
  }
}

# A name is told as one line of text, and one that holds a secret's shape is told without it.
function ConvertTo-SecretPlacesName([string]$Text) {
  # A secret's name and `=` with what follows, then each shape with all that runs on from it.
  $Text = $Text -replace '((?:token|secret|passw(?:or)?d|api[_-]?key)[a-z0-9_.-]{0,40}=)[^\\]+', '$1<value>'
  foreach ($shape in $spShapes) { $Text = [regex]::Replace($Text, $shape.Pattern + '[A-Za-z0-9_+=-]*', '<value>') }
  $Text = $Text -replace '\p{C}', '?'
  if ($Text.Length -gt 400) { $Text = $Text.Substring(0, 400) }
  return $Text
}

function Add-SecretPlacesTold([Collections.Generic.List[string]]$Where, [string]$Text) {
  if ($Where.Count -lt $spMostTold -and -not $Where.Contains($Text)) { $Where.Add($Text) }
}

function Get-SecretPlacesPrincipal($Sid) {
  try { $account = $Sid.Translate([Security.Principal.NTAccount]).Value } catch { return [string]$Sid.Value }
  $parts = $account.Split('\', 2)
  if ($parts.Count -eq 2 -and $parts[0] -in 'BUILTIN', 'NT AUTHORITY', 'NT SERVICE', 'APPLICATION PACKAGE AUTHORITY',
    [Environment]::MachineName) { return $parts[1] }
  return $account
}

function Get-SecretPlacesFileAccess([string]$Path) {
  $acl = Get-Acl -LiteralPath $Path
  $sidType = [Security.Principal.SecurityIdentifier]
  $readers = [Collections.Generic.List[string]]::new()
  foreach ($rule in $acl.GetAccessRules($true, $true, $sidType)) {
    if ([string]$rule.AccessControlType -ne 'Allow' -or ([int]$rule.PropagationFlags -band 2)) { continue }
    # ReadData, GENERIC_READ and GENERIC_ALL.
    if (-not (([int]$rule.FileSystemRights) -band 0x90000001)) { continue }
    $name = Get-SecretPlacesPrincipal $rule.IdentityReference
    if (-not $readers.Contains($name)) { $readers.Add($name) }
  }
  return @{ owner = (Get-SecretPlacesPrincipal $acl.GetOwner($sidType)); readers = ($readers -join ';') }
}

function Add-SecretPlacesFind($State, [string]$Kind, [string]$Place, [string]$Real, [string]$Size) {
  $Place = ConvertTo-SecretPlacesName $Place
  if (-not $State.Seen.Add($Kind + "`n" + $Place)) { return }
  if ($State.Finds.Count -ge $spMostFinds) { throw [OverflowException]::new() }
  $owner = ''; $readers = ''
  if ($Real) {
    try {
      $access = if ($SecretPlacesAccess) { & $SecretPlacesAccess $Place } else { Get-SecretPlacesFileAccess $Real }
      $owner = [string]$access.owner; $readers = [string]$access.readers
    } catch { Add-SecretPlacesTold $State.Unreadable ('Access rules of ' + $Place) }
  }
  $State.Finds.Add([ordered]@{ kind = $Kind; place = $Place; owner = $owner; group = ''; mode = $readers; size = $Size })
}

function Get-SecretPlacesReal([string]$Display) {
  if (-not $SecretPlacesRoot) { return $Display }
  return Join-Path $SecretPlacesRoot $Display.Substring(3).Replace('\', [IO.Path]::DirectorySeparatorChar)
}

function Test-SecretPlacesSkipped($State, [string]$Display) {
  foreach ($rule in $State.Skip) {
    if ($rule.Regex.IsMatch($Display)) {
      Add-SecretPlacesTold $State.Notes ('Skipped by rule: ' + $rule.Reason)
      return $true
    }
  }
  return $false
}

function Read-SecretPlacesFile($State, [string]$Display, [string]$Real) {
  $have = [Collections.Generic.HashSet[string]]::new()
  $latin = [Text.Encoding]::Latin1
  $stream = [IO.FileStream]::new($Real, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]'ReadWrite, Delete')
  try {
    $buffer = [byte[]]::new(1MB); $tail = ''; $total = 0; $wide = $null; $public = $false; $private = $false; $first = ''
    while ($true) {
      if ($State.Clock.Elapsed.TotalSeconds -gt $spMostSeconds) { throw [TimeoutException]::new() }
      $count = if ($total -lt $spMostFile) { $stream.Read($buffer, 0, $buffer.Length) } else { 0 }
      $total += $count
      $block = $latin.GetString($buffer, 0, $count)
      if ($null -eq $wide) {
        $first = $block
        # UTF-16 by its mark, or by how much of the start is zeros.
        $head = $block.Substring(0, [Math]::Min(4096, $block.Length))
        $zeros = $head.Length - $head.Replace("`0", '').Length
        $mark = if ($count -ge 2) { '{0:x2}{1:x2}' -f $buffer[0], $buffer[1] } else { '' }
        $wide = $mark -in 'fffe', 'feff' -or ($head.Length -gt 16 -and $zeros -gt 0.35 * $head.Length)
      }
      $text = $tail + $block
      $atStart = $total -eq $text.Length
      Add-SecretPlacesKinds $text $atStart ($count -eq 0) $have
      if ($wide) { Add-SecretPlacesKinds ($text.Replace("`0", '')) $atStart ($count -eq 0) $have }
      $private = $private -or $text.Contains('PRIVATE')
      $public = $public -or $text.Contains('-----BEGIN CERTIFICATE-----') -or $text.Contains('PUBLIC KEY-----')
      if ($count -eq 0) { break }
      $tail = if ($text.Length -gt $spOverlap) { $text.Substring($text.Length - $spOverlap) } else { $text }
    }
  } finally { $stream.Dispose() }
  return @{ Have = $have; Public = ($public -and -not $private); First = $first }
}

function Add-SecretPlacesGit($State, [string]$Display, [string]$Real, [string]$Size) {
  $section = ''
  foreach ($line in [IO.File]::ReadAllLines($Real)) {
    $line = $line.Trim()
    if ($line.StartsWith('[')) { $section = (($line.Substring(1) -split '\]')[0] -split '\s+')[0]; continue }
    $parts = $line.Split('=', 2)
    if ($parts.Count -lt 2 -or -not $parts[1].Trim().Trim('"', "'")) { continue }
    if ($section -eq 'credential' -and $parts[0].Trim() -eq 'helper') {
      Add-SecretPlacesFind $State 'git-credential-helper' $Display $Real $Size
    }
    if ($parts[0].Trim() -eq 'extraheader') { Add-SecretPlacesFind $State 'git-extraheader' $Display $Real $Size }
  }
}

function Search-SecretPlacesFile($State, [string]$Display, [IO.FileInfo]$Info) {
  $name = $Info.Name.ToLowerInvariant(); $size = [string]$Info.Length; $real = $Info.FullName
  if ($name -in '.gitconfig', 'gitconfig' -or $Display -match '\\\.git\\config$|\\\.config\\git\\config$|\\Git\\config$') {
    $State.Git.Add(@{ Display = $Display; Real = $real; Size = $size })
  }
  foreach ($root in $spLeftoverRoots) {
    if ($Display.StartsWith($root, 'OrdinalIgnoreCase') -and ($name -match $spArchive -or $name -match '^\.?agentspace[-.]')) {
      Add-SecretPlacesFind $State 'leftover' $Display $real $size
    }
  }
  $named = $name -in $spNames -or $name -match '\.(pem|key)$|-cert\.pub$' -or $Display -match '\\\.aws\\' -or
    ($name.StartsWith('id_') -and -not $name.EndsWith('.pub')) -or $Display -match '\\\.docker\\config\.json$'
  if ($Info.Length -gt $spMostFile) {
    Add-SecretPlacesTold $State.Notes ('Skipped for its size, past 32 MiB: ' + (ConvertTo-SecretPlacesName $Display))
    if ($named) { Add-SecretPlacesFind $State 'secret-file' $Display $real $size }
    return
  }
  $read = Read-SecretPlacesFile $State $Display $real
  $State.FilesRead++
  foreach ($kind in @($read.Have)) { Add-SecretPlacesFind $State $kind $Display $real $size }
  if ($named -and -not ($read.Public -and $name -match '\.(pem|key)$')) {
    Add-SecretPlacesFind $State 'secret-file' $Display $real $size
  }
  # A DPAPI blob, as bytes, as base64 or as hex, under agentspace's own folders.
  $ours = '^C:\\ProgramData\\agentspace\\|\\\.agentspace\\|\\\.config\\agentspace\\'
  if ($Display -match $ours) {
    $blob = [Text.Encoding]::Latin1.GetString([byte[]](1, 0, 0, 0, 0xD0, 0x8C, 0x9D, 0xDF, 0x01, 0x15, 0xD1, 0x11))
    $plain = $read.First.Replace("`0", '')
    if ($read.First.Contains($blob) -or $plain.Contains('AQAAANCMnd8BFdERjHoAwE/Cl+s') -or
      $plain.Contains('01000000d08c9ddf0115d1118c7a00c04fc297eb')) {
      Add-SecretPlacesFind $State 'dpapi-file' $Display $real $size
    }
  }
}

function Search-SecretPlacesTree($State) {
  if (-not [IO.Directory]::Exists((Get-SecretPlacesReal 'C:\'))) { throw [IO.DirectoryNotFoundException]::new() }
  $stack = [Collections.Generic.Stack[string]]::new()
  foreach ($root in $spRoots) { $stack.Push($root) }
  while ($stack.Count) {
    if ($State.Clock.Elapsed.TotalSeconds -gt $spMostSeconds) { throw [TimeoutException]::new() }
    $folder = $stack.Pop()
    $real = Get-SecretPlacesReal $folder
    if (-not [IO.Directory]::Exists($real)) { continue }
    try { $items = @([IO.DirectoryInfo]::new($real).GetFileSystemInfos()) }
    catch { Add-SecretPlacesTold $State.Unreadable (ConvertTo-SecretPlacesName $folder); continue }
    foreach ($item in $items) {
      $display = $folder + $item.Name
      try {
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        if ($item -is [IO.DirectoryInfo]) {
          if (Test-SecretPlacesSkipped $State ($display + '\')) { continue }
          foreach ($root in $spLeftoverRoots) {
            if ($display.StartsWith($root, 'OrdinalIgnoreCase') -and $item.Name -match '^\.?agentspace-') {
              Add-SecretPlacesFind $State 'leftover' $display $item.FullName ''
            }
          }
          $stack.Push($display + '\')
        } elseif (-not (Test-SecretPlacesSkipped $State $display)) {
          Search-SecretPlacesFile $State $display $item
        }
      } catch [TimeoutException], [OverflowException], [OutOfMemoryException] {
        throw
      } catch {
        Add-SecretPlacesTold $State.Unreadable (ConvertTo-SecretPlacesName $display)
      }
    }
  }
}

# What Windows itself holds, by section. SecretPlacesSystem stands for all of it in a test.
function Get-SecretPlacesSystem([string]$Section) {
  if ($null -ne $SecretPlacesSystem) { return $SecretPlacesSystem[$Section] }
  if (-not $IsWindows) { throw [PlatformNotSupportedException]::new() }
  switch ($Section) {
    'processes' {
      Get-CimInstance Win32_Process | Where-Object ProcessId -ne $PID |
        ForEach-Object { @{ name = $_.Name; command = [string]$_.CommandLine } }
    }
    'services' { Get-CimInstance Win32_Service | ForEach-Object { @{ name = $_.Name; command = [string]$_.PathName } } }
    'tasks' {
      foreach ($task in Get-ScheduledTask) {
        foreach ($action in $task.Actions) { @{ name = $task.TaskName; command = "$($action.Execute) $($action.Arguments)" } }
      }
    }
    'environment' {
      foreach ($scope in 'Machine', 'User') {
        $all = [Environment]::GetEnvironmentVariables($scope)
        foreach ($key in $all.Keys) { @{ scope = $scope; name = [string]$key; set = ([string]$all[$key]).Length -gt 0 } }
      }
    }
    'winlogon' {
      $key = Get-Item -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
      @{ auto = [string]$key.GetValue('AutoAdminLogon'); password = $key.GetValueNames() -contains 'DefaultPassword' }
    }
    'cmdkey' {
      $said = @(& "$env:SystemRoot\System32\cmdkey.exe" /list 2>$null)
      if ($LASTEXITCODE -eq 0) { @($said | Where-Object { $_ -match '^\s*Target:' }).Count } else { -1 }
    }
  }
}

function Add-SecretPlacesCommand($State, [string]$Place, [string]$Command) {
  $have = [Collections.Generic.HashSet[string]]::new()
  Add-SecretPlacesKinds $Command $true $true $have
  if ($spFlag.IsMatch($Command)) { [void]$have.Add('secret-assignment') }
  foreach ($kind in @($have)) { Add-SecretPlacesFind $State $kind $Place '' '' }
}

function Invoke-SecretPlaces {
  $skip = @()
  if ($SecretPlacesRules) {
    $skip = @((ConvertFrom-Json $SecretPlacesRules).skip | ForEach-Object {
        @{ Regex = [regex]::new($_.place, 'IgnoreCase, CultureInvariant'); Reason = $_.reason }
      })
  }
  $state = @{
    Skip = $skip; Clock = [Diagnostics.Stopwatch]::StartNew(); FilesRead = 0
    Finds = [Collections.Generic.List[object]]::new(); Seen = [Collections.Generic.HashSet[string]]::new()
    Unreadable = [Collections.Generic.List[string]]::new(); Notes = [Collections.Generic.List[string]]::new()
    Git = [Collections.Generic.List[object]]::new()
  }
  $steps = [ordered]@{
    walk = { Search-SecretPlacesTree $state }
    git = {
      $system = Get-SecretPlacesReal $spGitSystem
      if ([IO.File]::Exists($system)) {
        $state.Git.Add(@{ Display = $spGitSystem; Real = $system; Size = [string][IO.FileInfo]::new($system).Length })
      }
      foreach ($one in $state.Git) {
        try { Add-SecretPlacesGit $state $one.Display $one.Real $one.Size }
        catch { Add-SecretPlacesTold $state.Unreadable (ConvertTo-SecretPlacesName $one.Display) }
      }
    }
    environment = {
      foreach ($one in Get-SecretPlacesSystem 'environment') {
        if ($one.set -and $one.name -match $spEnvironmentName) {
          Add-SecretPlacesFind $state 'environment-name' "$($one.scope) environment, variable $($one.name)" '' ''
        }
      }
    }
    processes = {
      foreach ($one in Get-SecretPlacesSystem 'processes') {
        Add-SecretPlacesCommand $state "Command line of $($one.name)" $one.command
      }
    }
    services = {
      foreach ($one in Get-SecretPlacesSystem 'services') {
        Add-SecretPlacesCommand $state "Command line of service $($one.name)" $one.command
      }
    }
    tasks = {
      foreach ($one in Get-SecretPlacesSystem 'tasks') {
        Add-SecretPlacesCommand $state "Arguments of task $($one.name)" $one.command
      }
    }
    registry = {
      $held = Get-SecretPlacesSystem 'winlogon'
      if ($held -and $held.auto -eq '1') { Add-SecretPlacesFind $state 'auto-sign-in' 'Registry Winlogon AutoAdminLogon' '' '' }
      if ($held -and $held.password) { Add-SecretPlacesFind $state 'auto-sign-in' 'Registry Winlogon DefaultPassword' '' '' }
    }
    cmdkey = {
      $count = Get-SecretPlacesSystem 'cmdkey'
      if ($count -gt 0) {
        Add-SecretPlacesFind $state 'stored-credential' "Cmdkey's entries" '' ''
        Add-SecretPlacesTold $state.Notes "Cmdkey's stored entries: $count"
      }
      elseif ($count -lt 0) { Add-SecretPlacesTold $state.Unreadable "Cmdkey's entries" }
    }
  }
  $sections = [ordered]@{}
  foreach ($name in $steps.Keys) {
    # An exception's text can hold a value, so its type's name alone is told.
    try { & $steps[$name]; $sections[$name] = 'ok' } catch { $sections[$name] = 'failed ' + $_.Exception.GetType().Name }
  }
  $document = [ordered]@{
    v = '1'; system = 'windows'; files_read = [string]$state.FilesRead; count = [string]$state.Finds.Count
    finds = $state.Finds; unreadable = $state.Unreadable; notes = $state.Notes; sections = $sections; end = 'end'
  }
  $json = ConvertTo-Json -InputObject $document -Compress -Depth 5 -EscapeHandling EscapeNonAscii
  [Console]::Out.WriteLine('SECRET-PLACES ' + $json)
}

if (-not $SecretPlacesNoMain) {
  try { Invoke-SecretPlaces; exit 0 }
  catch { [Console]::Out.WriteLine('SECRET-PLACES-FAILED ' + $_.Exception.GetType().Name); exit 3 }
}
