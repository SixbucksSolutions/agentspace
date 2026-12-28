#Requires -Version 7
# RFC 2119 keywords; the capitals are load-bearing. Process tool, not product.
#
# Finds every place on a new Windows host where a secret lies or could lie, and names it, never its value (#0651).
# secret-places.py sends it to the host; secret-places.json judges what it finds. Run as agent, an administrator.
# - It MUST change nothing and write no file.
# - It MUST NOT print a value, a part of one, its length or its hash, in an error either: an exception is told by its
#   type's name alone. The values of the host's own token files are held in memory alone, to find their copies.
# - What it did not read is a find of the kind `unread`, so that it never counts as clean.
# - It starts cmdkey alone, and ends nothing.
# - For the tests, variables set before it: SecretPlacesRoot, a made-up tree that stands for C:\; SecretPlacesSystem, in
#   place of every reading of Windows; SecretPlacesAccess, in place of a file's access rules; SecretPlacesNoMain.
# - SecretPlacesRules, set by secret-places.py, holds the skip rules.

$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'

$spMostFile = 32MB; $spMostFinds = 3000; $spMostTold = 100; $spMostSeconds = 170; $spOverlap = 16384
$spMostUnpacked = 128MB; $spMostDepth = 2; $spMostMembers = 5000; $spLeastValue = 12
$spMostEvents = 5000; $spMostEventText = 32MB
$spRoots = 'C:\', 'C:\Windows\Temp\', 'C:\Windows\Panther\', 'C:\Windows\System32\config\systemprofile\',
  'C:\Windows\ServiceProfiles\'
$spLeftoverRoots = 'C:\relay\', 'C:\Windows\Temp\', 'C:\Temp\', 'C:\Users\agent\'
$spGitSystem = 'C:\Program Files\Git\etc\gitconfig'
$spArchive = '\.(tar|tgz|zip|7z|gz|xz|zst|bz2)$'
$spHistories = '.bash_history', '.zsh_history', '.sh_history', 'consolehost_history.txt', '.python_history',
  '.mysql_history', '.psql_history', '.node_repl_history'
$spNames = '.credentials.json', 'auth.json', 'bot.env', 'github.env', 'hosts.yml', '.git-credentials', '.netrc', '_netrc',
  '.npmrc', '.pypirc', 'credentials', 'credentials.json', 'credentials.toml', 'leases.json', 'server-state.conf',
  'tailscaled.state', 'tailscale-join-key'
# PAT and AUTH are words of their own, so that PATH and XAUTHORITY are not.
$spEnvironmentName = 'TOKEN|SECRET|PASSWORD|PASSWD|API_?KEY|ACCESS_KEY|PRIVATE_KEY|CREDENTIAL|' +
  'CONN(?:ECTION)?_?STR|AUTH(?!ORIT|OR)|(?<![A-Za-z])PAT(?![A-Za-z])'

$before = '(?<![A-Za-z0-9])'
# The token files' values, filled as the look begins. They are held in memory alone.
$spValues = [Collections.Generic.List[object]]::new()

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
# Only where an equals sign or a colon follows the name, since a program's file holds these words thousands of times.
$spKeyword = [regex]::new('(?:token|secret|passw(?:or)?d|api[_-]?key)(?=[a-z0-9_.-]{0,100}(?:\\?["''])?[ \t]*[=:])',
  'CultureInvariant')
$spTail = [regex]::new('\G(\\?["''])?([ \t]*)(=>|=|:)([ \t]*)' +
    '(?:(\\?["''])((?:[^"''\\\r\n]|\\[^"''\r\n]){1,512})\\?["'']' +
    '|([^\s"'';|&<>`]{1,512}))', 'CultureInvariant')
$spOption = [regex]::new('(?:^|[ \t"''])(?:--?|/)((?:[a-z0-9]+-)*(?:password|passwd|token|secret|auth-?key|api-?key)' +
    '(?:-[a-z0-9]+)*)(?:[=:]|[ \t]+)(?:"([^"\r\n]{1,512})"|''([^''\r\n]{1,512})''|([^\s"''|;&<>`]{1,512}))',
  'IgnoreCase, CultureInvariant')
$spUserPassword = [regex]::new('(?:^|[ \t])(?:-u|--user)(?:[ \t]+|=)["'']?([A-Za-z][A-Za-z0-9._@\\+-]{0,128}):' +
    '([^\s"''|;&<>`]{4,512})', 'CultureInvariant')
$spEchoed = [regex]::new('\b(?:echo|Write-Output|printf(?:[ \t]+["'']?%s(?:\\n)?["'']?)?)(?:[ \t]+-[neE]+)*[ \t]+' +
    '(?:"([^"\s]{4,512})"|''([^''\s]{4,512})''|([^\s"''|;&<>`]{4,512}))[ \t]*\|([^\r\n]{0,200})', 'CultureInvariant')
$spStdinReaders = '--password-stdin|--with-token|--token-stdin|\bchpasswd\b|\bsudo[ \t]+-S\b|passwd[ \t]+--stdin'
$spNotSecrets = 'true', 'false', 'yes', 'no', 'none', 'null', 'unset', 'disabled', 'enabled', 'required', 'optional'

# Whether a value written after a secret's name is one, and not a placeholder, a setting or a piece of code.
function Test-SecretPlacesLiteral([string]$Name, [string]$Value, [bool]$Quoted, [bool]$Spaced) {
  if (-not $Quoted) { $Value = $Value.TrimEnd(',', ')', ']', '}', ';') }
  $low = $Value.ToLowerInvariant(); $Name = $Name.ToLowerInvariant()
  if ($Value.Length -lt 4 -or '$%<{[(*=@'.Contains($Value[0])) { return $false }
  if ($low -cin $spNotSecrets -or $Value -cmatch '^[0-9]{1,9}$') { return $false }
  $setting = '(publickeytoken|file|path|dir|directory|url|uri|name|type|prompt|field|ttl|seconds|regex|pattern|env|var)$'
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

# Whether what a variable or an option holds is itself the secret, and not where it is or how it is used.
function Test-SecretPlacesHeld([string]$Name, [string]$Value) {
  $v = $Value.Trim().Trim('"', "'")
  $settings = '(file|path|dir|directory|url|uri|name|type|prompt|field|ttl|seconds|regex|pattern|env|var|sock|socket|' +
    'mode|method|provider|stdin|id)$'
  if ($v.Length -lt 4 -or $v.ToLowerInvariant() -cin $spNotSecrets -or $v -cmatch '^[0-9]{1,9}$') { return $false }
  if ($Name -match $settings) { return $false }
  if ($v -cmatch '^(\$\{?[A-Za-z_]\w*\}?|\$\(.*|\$env:\w+|%[A-Za-z_]\w*%|<.*>|[xX*.]+|[A-Z_]+|-.*)$') { return $false }
  if ($v -cmatch '^(?:~|[A-Za-z]:)?[/\\](?:[\w.-]+[/\\])+[\w. -]*$' -or $v -match '^([A-Za-z]:\\|(unix|tcp):)') {
    return $false
  }
  return $v -cnotmatch '^[A-Za-z][A-Za-z0-9+.-]*://[^@]*$'  # A URL's password is a shape of its own.
}

# Whether a command line gives a secret as it is written.
function Test-SecretPlacesCommandSecret([string]$Line) {
  foreach ($hit in $spOption.Matches($Line)) {
    $value = $hit.Groups[2].Value + $hit.Groups[3].Value + $hit.Groups[4].Value
    if (Test-SecretPlacesHeld $hit.Groups[1].Value $value) { return $true }
  }
  foreach ($hit in $spUserPassword.Matches($Line)) {
    $password = $hit.Groups[2].Value
    if ($hit.Groups[1].Value -cne $password -and $password -cnotmatch '^[0-9]+$' -and
      (Test-SecretPlacesHeld 'password' $password)) { return $true }
  }
  foreach ($hit in $spEchoed.Matches($Line)) {
    $value = $hit.Groups[1].Value + $hit.Groups[2].Value + $hit.Groups[3].Value
    $token = $value.Length -ge 16 -and $value -cmatch '[0-9]' -and $value -cmatch '[A-Za-z]' -and -not $value.Contains('://')
    if (($token -or $hit.Groups[4].Value -cmatch $spStdinReaders) -and (Test-SecretPlacesHeld 'echo' $value)) { return $true }
  }
  return $false
}

# Adds to Have the kind of every shape that the text holds, and of every token file's value.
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
  foreach ($one in $spValues) {
    if ($Text.Contains($one.Value, [StringComparison]::Ordinal)) { [void]$Have.Add("a copy of $($one.Source)'s value") }
  }
}

# A name is told as one line of text, and one that holds a secret's shape is told without it.
function ConvertTo-SecretPlacesName([string]$Text) {
  # A token file's value, a secret's name and `=` with what follows, then each shape with all that runs on from it.
  foreach ($one in $spValues) { $Text = $Text.Replace($one.Value, '<value>') }
  $Text = $Text -replace '((?:token|secret|passw(?:or)?d|api[_-]?key)[a-z0-9_.-]{0,40}=)[^\\]+', '$1<value>'
  foreach ($shape in $spShapes) { $Text = [regex]::Replace($Text, $shape.Pattern + '[A-Za-z0-9_+=-]*', '<value>') }
  $Text = $Text -replace '\p{C}', '?'
  if ($Text.Length -gt 400) { $Text = $Text.Substring(0, 400) }
  return $Text
}

function Add-SecretPlacesNote($State, [string]$Text) {
  if ($State.Notes.Contains($Text)) { return }
  if ($State.Notes.Count -lt $spMostTold) { $State.Notes.Add($Text) } else { $State.NotesMore++ }
}

function Add-SecretPlacesGone($State, [string]$Display) {
  Add-SecretPlacesNote $State ('Gone before it was read: ' + (ConvertTo-SecretPlacesName $Display))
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

function Add-SecretPlacesFind($State, [string]$Kind, [string]$Place, [string]$Real, [string]$Size, [string]$Why) {
  $Place = ConvertTo-SecretPlacesName $Place
  if (-not $State.Seen.Add($Kind + "`n" + $Place)) { return }
  if ($State.Finds.Count -ge $spMostFinds) { throw [OverflowException]::new() }
  $owner = ''; $readers = ''
  if ($Real) {
    try {
      $access = if ($SecretPlacesAccess) { & $SecretPlacesAccess $Place } else { Get-SecretPlacesFileAccess $Real }
      $owner = [string]$access.owner; $readers = [string]$access.readers
    } catch { $owner = ''; $readers = '' }  # The judge says that who may read it is unknown.
  }
  # A token file's size would tell its value's length.
  if ($State.Sources.Contains($Place)) { $Size = '' }
  $find = [ordered]@{ kind = $Kind; place = $Place; owner = $owner; group = ''; mode = $readers; size = $Size }
  if ($Why) { $find.why = $Why }
  $State.Finds.Add($find)
}

# What was not read. No access rules are asked for, since Windows cannot say them for a file it holds locked.
function Add-SecretPlacesUnread($State, [string]$Place, [string]$Why, [string]$Size) {
  if ($State.Seen.Contains("unread`n" + (ConvertTo-SecretPlacesName $Place))) { return }
  if ($State.UnreadTold -ge $spMostTold) { $State.UnreadMore++; return }
  $State.UnreadTold++
  Add-SecretPlacesFind $State 'unread' $Place '' $Size $Why
}

function Get-SecretPlacesReal([string]$Display) {
  if (-not $SecretPlacesRoot) { return $Display }
  return Join-Path $SecretPlacesRoot $Display.Substring(3).Replace('\', [IO.Path]::DirectorySeparatorChar)
}

function Test-SecretPlacesSkipped($State, [string]$Display) {
  foreach ($rule in $State.Skip) {
    if ($rule.Regex.IsMatch($Display)) {
      Add-SecretPlacesNote $State ('Skipped by rule: ' + $rule.Reason)
      return $true
    }
  }
  return $false
}

function Test-SecretPlacesTime($State) {
  if ($State.Clock.Elapsed.TotalSeconds -gt $spMostSeconds) { throw [TimeoutException]::new() }
}

# The format that a file's first bytes say it is packed in, or nothing. The text is the bytes as Latin-1.
function Get-SecretPlacesFormat([string]$Head) {
  if ($Head.StartsWith("`u{1F}`u{8B}`u{8}", 'Ordinal')) { return 'gzip' }
  if ($Head.StartsWith("`u{FD}7zXZ`0", 'Ordinal')) { return 'xz' }
  if ($Head.StartsWith("(`u{B5}/`u{FD}", 'Ordinal')) { return 'zstd' }
  if ($Head.StartsWith("PK`u{3}`u{4}", 'Ordinal') -or $Head.StartsWith("PK`u{5}`u{6}", 'Ordinal')) { return 'zip' }
  if ($Head.StartsWith("7z`u{BC}`u{AF}'`u{1C}", 'Ordinal')) { return '7z' }
  if ($Head.StartsWith("MSCF`0`0`0`0", 'Ordinal')) { return 'cab' }
  if ($Head.Length -ge 262 -and $Head.Substring(257, 5) -ceq 'ustar') { return 'tar' }
  if ($Head -cmatch '^BZh[1-9](1AY&SY|\x17rE8P\x90)') { return 'bzip2' }
  return ''
}

# The first bytes of a stream, as Latin-1 text, and the bytes themselves.
function Read-SecretPlacesHead([IO.Stream]$Stream, [int]$Count = 512) {
  $buffer = [byte[]]::new($Count); $have = 0
  while ($have -lt $Count) {
    $read = $Stream.Read($buffer, $have, $Count - $have)
    if ($read -le 0) { break }
    $have += $read
  }
  return @{ Bytes = $buffer; Count = $have; Text = [Text.Encoding]::Latin1.GetString($buffer, 0, $have) }
}

# Reads at most Most bytes for the shapes, behind a head already taken from the stream. Into, when given, keeps them.
function Read-SecretPlacesStream($State, [IO.Stream]$Stream, $Head, [long]$Most, $Have, [IO.Stream]$Into) {
  $latin = [Text.Encoding]::Latin1
  $buffer = [byte[]]::new(1MB); $tail = ''; $total = [long]0; $wide = $null; $public = $false; $private = $false
  $cut = $false
  while ($true) {
    Test-SecretPlacesTime $State
    if ($Head -and $Head.Count -gt 0) {
      $count = $Head.Count; [Array]::Copy($Head.Bytes, $buffer, $count); $Head = $null
    } elseif ($total -lt $Most) {
      $count = $Stream.Read($buffer, 0, $buffer.Length)
    } else {
      $count = 0; $cut = $Stream.Read($buffer, 0, 1) -gt 0
    }
    $total += $count
    if ($Into -and $count -gt 0) { $Into.Write($buffer, 0, $count) }
    $block = $latin.GetString($buffer, 0, $count)
    if ($null -eq $wide) {
      # UTF-16 by its mark, or by how much of the start is zeros.
      $start = $block.Substring(0, [Math]::Min(4096, $block.Length))
      $zeros = $start.Length - $start.Replace("`0", '').Length
      $mark = if ($count -ge 2) { '{0:x2}{1:x2}' -f $buffer[0], $buffer[1] } else { '' }
      $wide = $mark -in 'fffe', 'feff' -or ($start.Length -gt 16 -and $zeros -gt 0.35 * $start.Length)
    }
    $text = $tail + $block
    $atStart = $total -eq $text.Length
    Add-SecretPlacesKinds $text $atStart ($count -eq 0) $Have
    if ($wide) { Add-SecretPlacesKinds ($text.Replace("`0", '')) $atStart ($count -eq 0) $Have }
    $private = $private -or $text.Contains('PRIVATE')
    $public = $public -or $text.Contains('-----BEGIN CERTIFICATE-----') -or $text.Contains('PUBLIC KEY-----')
    if ($count -eq 0) { break }
    $tail = if ($text.Length -gt $spOverlap) { $text.Substring($text.Length - $spOverlap) } else { $text }
  }
  return @{ Total = $total; Cut = $cut; Public = ($public -and -not $private) }
}

$spPastBound = "it unpacks past the bound of $($spMostUnpacked / 1MB) MiB"

# Reads what is packed in a stream that can be sought: every byte, then each file of an archive. What was not read is
# added to Missed. Left holds what is left of the bound on unpacked size.
function Search-SecretPlacesPacked($State, [IO.Stream]$Stream, [string]$Form, $Have, $Missed, [long[]]$Left, [int]$Depth) {
  try {
    $Stream.Position = 0
    switch ($Form) {
      'gzip' {
        $gzip = [IO.Compression.GZipStream]::new($Stream, [IO.Compression.CompressionMode]::Decompress, $true)
        $plain = [IO.MemoryStream]::new()
        try {
          $read = Read-SecretPlacesStream $State $gzip $null $Left[0] $Have $plain
        } finally { $gzip.Dispose() }
        if ($read.Cut) { [void]$Missed.Add($spPastBound); return }
        $Left[0] -= $read.Total
        # A cut stream reads without an error, so its own count of bytes at its end is held against what was read.
        $trailer = [byte[]]::new(4)
        $Stream.Position = [Math]::Max(0, $Stream.Length - 4)
        [void]$Stream.Read($trailer, 0, 4)
        if ([BitConverter]::ToUInt32($trailer, 0) -ne ($read.Total % 4294967296)) { [void]$Missed.Add('it is damaged or cut') }
        $plain.Position = 0
        $head = Read-SecretPlacesHead $plain
        $inner = Get-SecretPlacesFormat $head.Text
        if ($inner -eq 'tar') { Search-SecretPlacesTar $State $plain $Have $Missed $Left $Depth }
        elseif ($inner) { Search-SecretPlacesNested $State $plain $null $inner $Have $Missed $Left $Depth }
      }
      'tar' { Search-SecretPlacesTar $State $Stream $Have $Missed $Left $Depth }
      'zip' {
        $zip = [IO.Compression.ZipArchive]::new($Stream, [IO.Compression.ZipArchiveMode]::Read, $true)
        try {
          if ($zip.Entries.Count -gt $spMostMembers) { [void]$Missed.Add('it holds more files than are opened'); return }
          foreach ($entry in $zip.Entries) {
            if ($entry.FullName.EndsWith('/')) { continue }
            try { $member = $entry.Open() } catch { [void]$Missed.Add('it holds a file that cannot be opened'); continue }
            try {
              $Left[0] -= $entry.Length
              if ($Left[0] -lt 0) { [void]$Missed.Add($spPastBound); return }
              Search-SecretPlacesMember $State $member $Have $Missed $Left $Depth
            } finally { $member.Dispose() }
          }
        } finally { $zip.Dispose() }
      }
      default { [void]$Missed.Add('its format is not opened') }
    }
  } catch [TimeoutException], [OverflowException], [OutOfMemoryException] {
    throw
  } catch {
    # A damaged or cut archive raises many types, and their texts can hold a value.
    [void]$Missed.Add('it is damaged or cut')
  }
}

function Search-SecretPlacesTar($State, [IO.Stream]$Stream, $Have, $Missed, [long[]]$Left, [int]$Depth) {
  $Stream.Position = 0
  $tar = [System.Formats.Tar.TarReader]::new($Stream, $true)
  try {
    $count = 0
    while ($entry = $tar.GetNextEntry()) {
      Test-SecretPlacesTime $State
      if (++$count -gt $spMostMembers) { [void]$Missed.Add('it holds more files than are opened'); return }
      if ($entry.DataStream) { Search-SecretPlacesMember $State $entry.DataStream $Have $Missed $Left $Depth }
    }
  } finally { $tar.Dispose() }
}

function Search-SecretPlacesMember($State, [IO.Stream]$Stream, $Have, $Missed, [long[]]$Left, [int]$Depth) {
  $head = Read-SecretPlacesHead $Stream
  $form = Get-SecretPlacesFormat $head.Text
  if ($form) { Search-SecretPlacesNested $State $Stream $head $form $Have $Missed $Left $Depth }
  else { [void](Read-SecretPlacesStream $State $Stream $head $spMostUnpacked $Have $null) }
}

# A packed file inside a packed file.
function Search-SecretPlacesNested($State, [IO.Stream]$Stream, $Head, [string]$Form, $Have, $Missed, [long[]]$Left, [int]$Depth) {
  if ($Depth -ge $spMostDepth) { [void]$Missed.Add('an archive inside an archive inside it is not opened'); return }
  if (-not $Head) { $Stream.Position = 0 }
  $data = [IO.MemoryStream]::new()
  $read = Read-SecretPlacesStream $State $Stream $Head $Left[0] $Have $data
  if ($read.Cut) { [void]$Missed.Add($spPastBound); return }
  Search-SecretPlacesPacked $State $data $Form $Have $Missed $Left ($Depth + 1)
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
  $named = $name -in $spNames -or $name -match '\.(pem|key)$|-cert\.pub$' -or $Display -match '\\\.aws\\' -or
    ($name.StartsWith('id_') -and -not $name.EndsWith('.pub')) -or $Display -match '\\\.docker\\config\.json$'
  $leftover = $false
  foreach ($root in $spLeftoverRoots) {
    if ($Display.StartsWith($root, 'OrdinalIgnoreCase') -and ($name -match $spArchive -or $name -match '^\.?agentspace[-.]')) {
      $leftover = $true
    }
  }
  if ($leftover) { Add-SecretPlacesFind $State 'leftover' $Display $real $size }
  if ($named -and $Info.Length -gt $spMostFile) { Add-SecretPlacesFind $State 'secret-file' $Display $real $size }
  $stream = [IO.FileStream]::new($real, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]'ReadWrite, Delete')
  try {
    $head = Read-SecretPlacesHead $stream
    $form = Get-SecretPlacesFormat $head.Text
    # An archive is told by its first bytes, whatever its name.
    if ($form) { Add-SecretPlacesFind $State 'leftover' $Display $real $size }
    if ($Info.Length -gt $spMostFile) {
      Add-SecretPlacesUnread $State $Display "past the size limit of $($spMostFile / 1MB) MiB" $size
      return
    }
    $stream.Position = 0
    $have = [Collections.Generic.HashSet[string]]::new(); $missed = [Collections.Generic.HashSet[string]]::new()
    # A DPAPI blob is looked for in the first block of agentspace's own files, so that block is kept.
    $ours = $Display -match '^C:\\ProgramData\\agentspace\\|\\\.agentspace\\|\\\.config\\agentspace\\'
    $first = ''
    if ($ours) { $first = (Read-SecretPlacesHead $stream 1MB).Text; $stream.Position = 0 }
    $read = Read-SecretPlacesStream $State $stream $null $spMostFile $have $null
    if ($read.Cut) { [void]$missed.Add('it grew past the size limit while it was read') }
    if ($form) { Search-SecretPlacesPacked $State $stream $form $have $missed ([long[]]@($spMostUnpacked)) 1 }
    if ($name -in $spHistories) {
      $stream.Position = 0
      $lines = [IO.StreamReader]::new($stream)
      while ($null -ne ($line = $lines.ReadLine())) {
        Test-SecretPlacesTime $State
        if (Test-SecretPlacesCommandSecret $line) { [void]$have.Add('secret-assignment'); break }
      }
    }
  } finally { $stream.Dispose() }
  $State.FilesRead++
  [void]$have.Remove("a copy of $($Display)'s value")
  foreach ($kind in @($have)) { Add-SecretPlacesFind $State $kind $Display $real $size }
  if ($missed.Count) { Add-SecretPlacesUnread $State $Display (@($missed) -join '; ') $size }
  if ($named -and -not ($read.Public -and $name -match '\.(pem|key)$')) {
    Add-SecretPlacesFind $State 'secret-file' $Display $real $size
  }
  # A DPAPI blob, as bytes, as base64 or as hex, under agentspace's own folders.
  if ($ours) {
    $blob = [Text.Encoding]::Latin1.GetString([byte[]](1, 0, 0, 0, 0xD0, 0x8C, 0x9D, 0xDF, 0x01, 0x15, 0xD1, 0x11))
    $plain = $first.Replace("`0", '')
    if ($first.Contains($blob) -or $plain.Contains('AQAAANCMnd8BFdERjHoAwE/Cl+s') -or
      $plain.Contains('01000000d08c9ddf0115d1118c7a00c04fc297eb')) {
      Add-SecretPlacesFind $State 'dpapi-file' $Display $real $size
    }
  }
}

# The values that this host's own token files hold, so that a copy of one is found anywhere else.
function Find-SecretPlacesValues($State) {
  $users = Get-SecretPlacesReal 'C:\Users\'
  if (-not [IO.Directory]::Exists($users)) { return }
  foreach ($user in [IO.DirectoryInfo]::new($users).GetDirectories()) {
    if ($user.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
    foreach ($one in @(@{ Name = '.config\localswim\bot.env'; Line = '^\s*(?:export\s+)?([A-Za-z_]\w*)=(.*)$' },
        @{ Name = '.config\agentspace\gh\hosts.yml'; Line = '^\s*(oauth_token):(.*)$' })) {
      $display = 'C:\Users\' + $user.Name + '\' + $one.Name
      try {
        $real = Get-SecretPlacesReal $display
        if (-not [IO.File]::Exists($real)) { continue }
        if ([IO.FileInfo]::new($real).Length -gt 1MB) {
          Add-SecretPlacesUnread $State $display 'its values were not read for their copies, past 1 MiB' ''
          continue
        }
        [void]$State.Sources.Add($display)
        $found = 0
        foreach ($line in [IO.File]::ReadAllLines($real)) {
          if ($line -notmatch $one.Line) { continue }
          $name = $Matches[1]; $value = $Matches[2].Trim().Trim('"', "'")
          if ($name -match $spEnvironmentName -and $value.Length -ge $spLeastValue) {
            $spValues.Add(@{ Source = $display; Value = $value }); $found++
          }
        }
        if (-not $found) {
          Add-SecretPlacesNote $State ('No copy was searched for, since no value to search for is in ' + $display)
        }
      } catch {
        Add-SecretPlacesUnread $State $display 'its value could not be read, so no copy of it was searched for' ''
      }
    }
  }
}

function Search-SecretPlacesTree($State) {
  if (-not [IO.Directory]::Exists((Get-SecretPlacesReal 'C:\'))) { throw [IO.DirectoryNotFoundException]::new() }
  $stack = [Collections.Generic.Stack[string]]::new()
  foreach ($root in $spRoots) { $stack.Push($root) }
  while ($stack.Count) {
    Test-SecretPlacesTime $State
    $folder = $stack.Pop()
    $real = Get-SecretPlacesReal $folder
    if (-not [IO.Directory]::Exists($real)) {
      if ($folder -cnotin $spRoots) { Add-SecretPlacesGone $State $folder }
      continue
    }
    try { $items = @([IO.DirectoryInfo]::new($real).GetFileSystemInfos()) }
    catch [IO.DirectoryNotFoundException] { Add-SecretPlacesGone $State $folder; continue }
    catch { Add-SecretPlacesUnread $State $folder 'the folder could not be listed' ''; continue }
    foreach ($item in $items) {
      $display = $folder + $item.Name
      try {
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        if ($item -is [IO.DirectoryInfo]) {
          if (Test-SecretPlacesSkipped $State ($display + '\')) { continue }
          $leftover = $item.Name -match '^\.agentspace-setup\.'
          foreach ($root in $spLeftoverRoots) {
            if ($display.StartsWith($root, 'OrdinalIgnoreCase') -and $item.Name -match '^\.?agentspace-') { $leftover = $true }
          }
          if ($leftover) { Add-SecretPlacesFind $State 'leftover' $display $item.FullName '' }
          $stack.Push($display + '\')
        } elseif (-not (Test-SecretPlacesSkipped $State $display)) {
          Search-SecretPlacesFile $State $display $item
        }
      } catch [TimeoutException], [OverflowException], [OutOfMemoryException] {
        throw
      } catch [IO.FileNotFoundException], [IO.DirectoryNotFoundException] {
        Add-SecretPlacesGone $State $display
      } catch {
        $size = if ($item -is [IO.FileInfo]) { try { [string]$item.Length } catch { '' } } else { '' }
        Add-SecretPlacesUnread $State $display 'it could not be read' $size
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
        foreach ($key in $all.Keys) { @{ scope = $scope; name = [string]$key; value = [string]$all[$key] } }
      }
    }
    'powershell-log' {
      $texts = [Collections.Generic.List[object]]::new(); $total = [long]0; $cut = $false
      foreach ($log in 'Microsoft-Windows-PowerShell/Operational', 'PowerShellCore/Operational') {
        try {
          $events = @(Get-WinEvent -FilterHashtable @{ LogName = $log; Id = 4104 } -MaxEvents ($spMostEvents + 1))
        } catch {
          if ($_.FullyQualifiedErrorId -like 'NoMatchingEventsFound*') { continue }
          # A host with no PowerShell 7 event source has no such log.
          if ($log -like 'PowerShellCore*' -and $_.FullyQualifiedErrorId -like 'NoMatchingLogsFound*') { continue }
          throw
        }
        if ($events.Count -gt $spMostEvents) { $cut = $true }
        foreach ($one in $events | Select-Object -First $spMostEvents) {
          $text = [string]$one.Properties[2].Value
          $total += $text.Length
          if ($total -gt $spMostEventText) { $cut = $true; break }
          # Systems Manager runs each command's step in a folder of the step's name, which tells whose script it is.
          $from = if ([string]$one.Properties[4].Value -match '\\orchestration\\[^\\]+\\([A-Za-z0-9_-]{1,60})\\') { $Matches[1] }
          $texts.Add(@{ text = $text; from = $from })
        }
      }
      @{ texts = $texts; cut = $cut }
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
  if (Test-SecretPlacesCommandSecret $Command) { [void]$have.Add('secret-assignment') }
  foreach ($kind in @($have)) { Add-SecretPlacesFind $State $kind $Place '' '' }
}

function Invoke-SecretPlaces {
  $skip = @()
  if ($SecretPlacesRules) {
    $skip = @((ConvertFrom-Json $SecretPlacesRules).skip | ForEach-Object {
        @{ Regex = [regex]::new($_.place, 'IgnoreCase, CultureInvariant'); Reason = $_.reason }
      })
  }
  $spValues.Clear()
  $state = @{
    Skip = $skip; Clock = [Diagnostics.Stopwatch]::StartNew(); FilesRead = 0
    Finds = [Collections.Generic.List[object]]::new(); Seen = [Collections.Generic.HashSet[string]]::new()
    UnreadTold = 0; UnreadMore = 0; NotesMore = 0; Notes = [Collections.Generic.List[string]]::new()
    Git = [Collections.Generic.List[object]]::new()
    Sources = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
  }
  $steps = [ordered]@{
    copies = { Find-SecretPlacesValues $state }
    walk = { Search-SecretPlacesTree $state }
    git = {
      $system = Get-SecretPlacesReal $spGitSystem
      if ([IO.File]::Exists($system)) {
        $state.Git.Add(@{ Display = $spGitSystem; Real = $system; Size = [string][IO.FileInfo]::new($system).Length })
      }
      foreach ($one in $state.Git) {
        try { Add-SecretPlacesGit $state $one.Display $one.Real $one.Size }
        catch { Add-SecretPlacesUnread $state $one.Display 'its git settings could not be read' $one.Size }
      }
    }
    environment = {
      foreach ($one in Get-SecretPlacesSystem 'environment') {
        $place = "$($one.scope) environment, variable $($one.name)"
        $value = [string]$one.value
        $have = [Collections.Generic.HashSet[string]]::new()
        Add-SecretPlacesKinds $value $true $true $have
        foreach ($kind in @($have)) { Add-SecretPlacesFind $state $kind $place '' '' }
        if ($one.name -match $spEnvironmentName -and (Test-SecretPlacesHeld $one.name $value)) {
          Add-SecretPlacesFind $state 'environment-name' $place '' ''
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
        Add-SecretPlacesNote $state "Cmdkey's stored entries: $count"
      }
      elseif ($count -lt 0) { Add-SecretPlacesUnread $state "Cmdkey's entries" 'cmdkey did not list them' '' }
    }
    'powershell-log' = {
      $log = Get-SecretPlacesSystem 'powershell-log'
      foreach ($one in $log.texts) {
        $text = if ($one -is [string]) { $one } else { $one.text }
        $place = "PowerShell's script block log"
        if ($one -isnot [string] -and $one.from) { $place += " of $($one.from)" }
        Test-SecretPlacesTime $state
        $have = [Collections.Generic.HashSet[string]]::new()
        Add-SecretPlacesKinds ([string]$text) $true $true $have
        # The log is every script's code, where a name with a value is no secret. A shape, a command's option and a copy of
        # a token file's value count.
        [void]$have.Remove('secret-assignment')
        foreach ($line in $text -split "\n") {
          if (Test-SecretPlacesCommandSecret $line) { [void]$have.Add('secret-assignment'); break }
        }
        foreach ($kind in @($have)) { Add-SecretPlacesFind $state $kind $place '' '' }
      }
      if ($log.cut) { Add-SecretPlacesUnread $state "PowerShell's script block log" 'read in part, its newest events alone' '' }
      Add-SecretPlacesNote $state 'The other event logs, in C:\Windows\System32\winevt\Logs, were not read'
    }
  }
  $sections = [ordered]@{}
  foreach ($name in $steps.Keys) {
    # An exception's text can hold a value, so its type's name alone is told.
    try { & $steps[$name]; $sections[$name] = 'ok' } catch { $sections[$name] = 'failed ' + $_.Exception.GetType().Name }
  }
  if ($state.NotesMore) { $state.Notes.Add("$($state.NotesMore) more notes were not kept") }
  $document = [ordered]@{
    v = '1'; system = 'windows'; files_read = [string]$state.FilesRead; count = [string]$state.Finds.Count
    finds = $state.Finds; unread_more = [string]$state.UnreadMore; notes = $state.Notes; sections = $sections; end = 'end'
  }
  $json = ConvertTo-Json -InputObject $document -Compress -Depth 5 -EscapeHandling EscapeNonAscii
  [Console]::Out.WriteLine('SECRET-PLACES ' + $json)
}

if (-not $SecretPlacesNoMain) {
  try { Invoke-SecretPlaces; exit 0 }
  catch { [Console]::Out.WriteLine('SECRET-PLACES-FAILED ' + $_.Exception.GetType().Name); exit 3 }
}
