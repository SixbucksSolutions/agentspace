#Requires -Version 7
# RFC 2119 keywords; the capitals are load-bearing. Process tool, not product.
#
# Finds every place on a new Windows host where a secret lies or could lie, and names it, never its value (#0651).
# secret-places.py sends it to the host; secret-places.json judges what it finds. Run as agent, an administrator.
# - It MUST change nothing and write no file.
# - It MUST NOT print a value, a part of one, its length or its hash, in an error either: an exception is told by its
#   type's name alone. The values of the host's own token files are held in memory alone, to find their copies.
# - What it did not read is a find of the kind `unread`, so that it never counts as clean.
# - A size is told only for what is left over or was not read: elsewhere it would tell a value's length.
# - A process's own environment cannot be read simply on Windows, so none is, and every document says so.
# - It starts cmdkey alone, and ends nothing.
# - For the tests, variables set before it: SecretPlacesRoot, a made-up tree that stands for C:\; SecretPlacesSystem, in
#   place of every reading of Windows; SecretPlacesAccess, in place of a file's access rules; SecretPlacesNoMain.
# - SecretPlacesRules, set by secret-places.py, holds the skip rules.

$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'

# What was set before this file, and nothing for what was not.
$SecretPlacesRoot = Get-Variable SecretPlacesRoot -ValueOnly -ErrorAction Ignore
$SecretPlacesSystem = Get-Variable SecretPlacesSystem -ValueOnly -ErrorAction Ignore
$SecretPlacesAccess = Get-Variable SecretPlacesAccess -ValueOnly -ErrorAction Ignore
$SecretPlacesNoMain = Get-Variable SecretPlacesNoMain -ValueOnly -ErrorAction Ignore
$SecretPlacesRules = Get-Variable SecretPlacesRules -ValueOnly -ErrorAction Ignore

$spMostFile = 32MB; $spMostFinds = 3000; $spMostTold = 100; $spMostSeconds = 400; $spOverlap = 16384
$spMostUnpacked = 128MB; $spMostDepth = 2; $spMostMembers = 5000; $spLeastValue = 12
$spMostEvents = 5000; $spMostEventText = 32MB
$spRoots = 'C:\', 'C:\Windows\Temp\', 'C:\Windows\SystemTemp\', 'C:\Windows\Panther\',
  'C:\Windows\System32\config\systemprofile\',
  'C:\Windows\ServiceProfiles\', 'C:\Windows\System32\Sysprep\', 'C:\Windows\Setup\Scripts\',
  'C:\Windows\System32\LogFiles\', 'C:\Windows\debug\'
# A tree with none of these is not the host's: the walk has failed.
$spNeededRoots = 'C:\', 'C:\Users\', 'C:\ProgramData\', 'C:\Windows\Temp\'
$spLeftoverRoots = 'C:\relay\', 'C:\Windows\Temp\', 'C:\Windows\SystemTemp\', 'C:\Temp\', 'C:\Users\agent\'
$spGitSystem = 'C:\Program Files\Git\etc\gitconfig'
$spArchive = '\.(tar|tgz|zip|7z|gz|xz|zst|bz2)$'
# Scripts, a set-up's files and logs: a command's secret is looked for in them too, and in all of Systems Manager's folder.
$spCommandFiles = '\.(ps1|psm1|cmd|bat|sh|py|xml|ya?ml|json|log|txt)(\.[0-9-]+)?$'
$spCommandFolders = '^C:\\ProgramData\\Amazon\\SSM\\InstanceData\\'
$spByName = '\.(pem|key|pfx|p12|jks)$|^\.?npmrc$'
$spHistories = '.bash_history', '.zsh_history', '.sh_history', 'consolehost_history.txt', '.python_history',
  '.mysql_history', '.psql_history', '.node_repl_history'
$spNames = '.credentials.json', 'auth.json', 'bot.env', 'github.env', 'hosts.yml', '.git-credentials', '.netrc', '_netrc',
  '.npmrc', '.pypirc', 'credentials', 'credentials.json', 'credentials.toml', 'leases.json', 'server-state.conf',
  'tailscaled.state', 'tailscale-join-key'
# PAT and AUTH are words of their own, so that PATH and XAUTHORITY are not.
$spEnvironmentName = 'TOKEN|SECRET|PASSWORD|PASSWD|API_?KEY|ACCESS_KEY|PRIVATE_KEY|CREDENTIAL|' +
  'SSHPASS|PASSPHRASE|CONN(?:ECTION)?_?STR|AUTH(?!ORIT|OR)|(?<![A-Za-z])PAT(?![A-Za-z])'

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
# The words of a name that says a secret.
$spWords = 'token|secret|passw(?:or)?d|api[_-]?key|passphrase|sshpass|private_key|auth_?key|gh_pat'
$spKeyword = [regex]::new("(?:$spWords)" + '(?=[a-z0-9_.-]{0,100}(?:\\?["''])?[ \t]*[=:])',
  'CultureInvariant')
$spTail = [regex]::new('\G(\\?["''])?([ \t]*)(=>|=|:)([ \t]*)' +
    '(?:(\\?["''])((?:[^"''\\\r\n]|\\[^"''\r\n]){1,512})\\?["'']' +
    '|([^\s"'';|&<>`]{1,512}))', 'CultureInvariant')
$spOption = [regex]::new('(?:^|[ \t"''])(?:--?|/)((?:[a-z0-9]+-)*(?:password|passwd|passphrase|token|secret|auth-?key|api-?key)' +
    '(?:-[a-z0-9]+)*)(?:[=:]|[ \t]+)(?:"([^"\r\n]{1,512})"|''([^''\r\n]{1,512})''|([^\s"''|;&<>`]{1,512}))',
  'IgnoreCase, Multiline, CultureInvariant')
$spUserPassword = [regex]::new('(?:^|[ \t])(?:-u|--user)(?:[ \t]+|=)["'']?([A-Za-z][A-Za-z0-9._@\\+-]{0,128}):' +
    '([^\s"''|;&<>`]{4,512})', 'Multiline, CultureInvariant')
$spEchoed = [regex]::new('\b(?:echo|Write-Output|printf(?:[ \t]+["'']?%s(?:\\n)?["'']?)?)(?:[ \t]+-[neE]+)*[ \t]+' +
    '(?:"([^"\s]{4,512})"|''([^''\s]{4,512})''|([^\s"''|;&<>`]{4,512}))[ \t]*\|([^\r\n]{0,200})', 'CultureInvariant')
$spStdinReaders = '--password-stdin|--with-token|--token-stdin|\bchpasswd\b|\bsudo[ \t]+-S\b|passwd[ \t]+--stdin'
# The password that sshpass and MySQL's programs take after -p. MySQL's is one only when nothing stands between.
$spAttached = @(
  [regex]::new('\bsshpass\b(?:[ \t]+-[ev]\b|[ \t]+-[fdP][ \t]*[^\s;|&]+)*[ \t]+-p[ \t]*' +
    '(?:"([^"\r\n]{1,512})"|''([^''\r\n]{1,512})''|([^\s"''|;&<>`]{1,512}))', 'CultureInvariant')
  [regex]::new('\b(?:mysql|mysqldump|mysqladmin|mariadb|mariadb-dump)(?:\.exe)?\b[^|;&\r\n]{0,400}?[ \t]-p' +
    '(?:"([^"\r\n]{1,512})"|''([^''\r\n]{1,512})''|([^\s"''|;&<>`]{1,512}))', 'CultureInvariant')
)
$spNetUser = [regex]::new('(?:^|[;&|({=\\/]|/c[ \t])[ \t]*["'']?net1?(?:\.exe)?["'']?[ \t]+user' +
  '(?:[ \t]+/[a-z]+(?::[^\s;|&]*)?)*[ \t]+(?!/)(?:"[^"\r\n]*"|''[^''\r\n]*''|[^\s"'';|&]+)[ \t]+' +
  '(?:"([^"$`\r\n]{1,512})"|''([^''\r\n]{1,512})''|([^\s"''|;&<>()$`@/*%{\[#-][^\s"''|;&<>()]{0,511}))',
  'IgnoreCase, Multiline, CultureInvariant')
$spSecureString = [regex]::new('ConvertTo-SecureString(?:[ \t]+-(?:String|AsPlainText|Force)(?::\$true)?)*[ \t]+' +
  '(?:''([^''\r\n]{1,512})''|"([^"$`\r\n]{1,512})")|(?:''([^''\r\n]{1,512})''|"([^"$`\r\n]{1,512})")' +
  '[ \t]*\|[ \t]*ConvertTo-SecureString', 'IgnoreCase, CultureInvariant')
# In a script's code: a secret's name given a quoted text of 8 characters or more. Group 1 is what follows the word.
$spCodeLiteral = [regex]::new('(?:password|passwd|passphrase|sshpass|private_key|auth_?key|gh_pat|secret|(?<!PublicKey)token|' +
  'api[_-]?key)([A-Za-z0-9_-]{0,60})' +
  '(?:["'']?\]|["''}])?[ \t]*=[ \t]*(?:''((?:[^''\r\n]|''''){8,512})''|"([^"$`\r\n]{8,512})")', 'IgnoreCase, CultureInvariant')
$spCodeSettings = '(file|path|dir|directory|url|uri|name|type|prompt|field|ttl|seconds|regex|pattern|env|var|sock|socket|' +
  'mode|method|provider|stdin|id|header|label|message|title|variable|format|prefix|suffix)$'
# A compressed stream or an archive carried inside a script or a program.
$spCarried = [regex]::new('\x1F\x8B\x08[\x00-\x1F].{4}[\x00\x02\x04][\x00-\x0D\xFF]|PK\x03\x04|' +
  '\xFD7zXZ\x00(?:\x00\x00\xFF\x12\xD9\x41|\x00\x01\x69\x22\xDE\x36|\x00\x04\xE6\xD6\xB4\x46|\x00\x0A\xE1\xFB\x0C\xA1)',
  'Singleline, CultureInvariant')
$spWideRun = [regex]::new('(?:[\x20-\x7E]\x00){16}', 'CultureInvariant')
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
  if ($v -cmatch '^(?:~|[A-Za-z]:)?[/\\](?:[\w.-]+[/\\])+[\w. -]*$' -or $v -match '^([A-Za-z]:\\|(unix|tcp|file):)') {
    return $false
  }
  return $v -cnotmatch '^[A-Za-z][A-Za-z0-9+.-]*://[^@]*$'  # A URL's password is a shape of its own.
}

# Whether a script's code holds a secret as a literal: not a variable, a call, a type, a format, an interpolated text,
# a path, a prompt's words or a setting's name.
function Test-SecretPlacesCodeLiteral([string]$Text) {
  foreach ($hit in $spCodeLiteral.Matches($Text)) {
    if ($hit.Groups[1].Value -match $spCodeSettings) { continue }
    $v = $hit.Groups[2].Value + $hit.Groups[3].Value
    # A quote that closes a text such as 'TOKEN=' opens no literal.
    if ($v -match '^[,);+\s]') { continue }
    if ($v -match '^(\$\{?[\w:]+\}?$|\$\(|\[|<.*>$|%\w+%$)|\{\d+[^}]*\}|^[xX*.]+$') { continue }
    # Two words or more are a prompt's.
    if ($v -cmatch '^[A-Z_]+$|^[A-Za-z_]+(\.[A-Za-z_]+)+$|^[A-Za-z][A-Za-z''-]*[,:;.?!]* +[A-Za-z][A-Za-z''-]*[,:;.?!]*( |$)') {
      continue
    }
    if ($v -match '^([A-Za-z]:\\|\\\\|HK(LM|CU):|[A-Za-z][A-Za-z0-9+.-]*://[^@]*$)') { continue }
    if ($v -cmatch '^~?[/\\](?:[\w.-]+[/\\])+[\w. -]*$') { continue }
    return $true
  }
  return $false
}

# Whether a value given to a command is a secret. In a file, a variable, a piece of code and a usage text's word are
# none: there an unquoted word of letters alone is not told.
function Test-SecretPlacesGiven([string]$Name, [string]$Value, [bool]$Quoted, [bool]$InFile) {
  if ($InFile) {
    if ($Value -match '\$[\w({:]|%\w+%|\{\d+[^}]*\}|<[^>]*>|^[\s+,)\]\[:{]') { return $false }
    if (-not $Quoted -and $Value -cmatch '^[A-Za-z]+(-[A-Za-z]+)*[.,:!?)\]}]*$') { return $false }
  }
  return Test-SecretPlacesHeld $Name $Value
}

# Whether a command line, or a file's text, gives a secret as it is written. Each shape is tried only where its words are.
function Test-SecretPlacesCommandSecret([string]$Line, [bool]$InFile) {
  if ($Line -match 'sshpass|mysql|mariadb') {
    foreach ($pattern in $spAttached) {
      foreach ($hit in $pattern.Matches($Line)) {
        $value = $hit.Groups[1].Value + $hit.Groups[2].Value + $hit.Groups[3].Value
        if (Test-SecretPlacesGiven 'password' $value (-not $hit.Groups[3].Success) $InFile) { return $true }
      }
    }
  }
  $low = $Line.ToLowerInvariant()
  if ($low.Contains('net') -and $low.Contains('user')) {
    foreach ($hit in $spNetUser.Matches($Line)) {
      $value = $hit.Groups[1].Value + $hit.Groups[2].Value + $hit.Groups[3].Value
      if (Test-SecretPlacesGiven 'password' $value (-not $hit.Groups[3].Success) $InFile) { return $true }
    }
  }
  if ($low.Contains('convertto-securestring') -and $low.Contains('-asplaintext')) {
    foreach ($hit in $spSecureString.Matches($Line)) {
      $value = $hit.Groups[1].Value + $hit.Groups[2].Value + $hit.Groups[3].Value + $hit.Groups[4].Value
      if (Test-SecretPlacesGiven 'password' $value $true $InFile) { return $true }
    }
  }
  if ($low.Contains('passw') -or $low.Contains('passphrase') -or $low.Contains('token') -or $low.Contains('secret') -or
    $low.Contains('key')) {
    foreach ($hit in $spOption.Matches($Line)) {
      $value = $hit.Groups[2].Value + $hit.Groups[3].Value + $hit.Groups[4].Value
      if (Test-SecretPlacesGiven $hit.Groups[1].Value $value (-not $hit.Groups[4].Success) $InFile) { return $true }
    }
  }
  if ($low.Contains('-u')) {
    foreach ($hit in $spUserPassword.Matches($Line)) {
      $password = $hit.Groups[2].Value
      if ($hit.Groups[1].Value -cne $password -and $password -cnotmatch '^[0-9]+$' -and
        (Test-SecretPlacesGiven 'password' $password $false $InFile)) { return $true }
    }
  }
  if ($Line.Contains('|') -and ($low.Contains('echo') -or $low.Contains('write-output') -or $low.Contains('printf'))) {
    foreach ($hit in $spEchoed.Matches($Line)) {
      $value = $hit.Groups[1].Value + $hit.Groups[2].Value + $hit.Groups[3].Value
      $token = $value.Length -ge 16 -and $value -cmatch '[0-9]' -and $value -cmatch '[A-Za-z]' -and -not $value.Contains('://')
      if (($token -or $hit.Groups[4].Value -cmatch $spStdinReaders) -and
        (Test-SecretPlacesGiven 'echo' $value (-not $hit.Groups[3].Success) $InFile)) { return $true }
    }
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
  $Text = $Text -replace "((?:$spWords)[a-z0-9_.-]{0,40}=)[^\\]+", '$1<value>'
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
  # A size tells a value's length, a token file's above all.
  if ($Kind -cnotin 'leftover', 'unread' -or $State.Sources.Contains($Place)) { $Size = '' }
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
  if ($Head.StartsWith("!<arch>`n", 'Ordinal')) { return 'ar' }
  if ($Head.StartsWith("PACK`0`0`0", 'Ordinal')) { return 'pack' }
  if ($Head -cmatch '^07070[127]') { return 'cpio' }
  if ($Head.StartsWith('hsqs', 'Ordinal')) { return 'squashfs' }
  if ($Head -cmatch '^(\x04\x22\x4D\x18|\x02\x21\x4C\x18)') { return 'lz4' }
  if ($Head -cmatch '^\xED\xAB\xEE\xDB') { return 'rpm' }
  if ($Head -cmatch '^Rar!\x1A\x07') { return 'rar' }
  if ($Head -cmatch '^\x89LZO\x00') { return 'lzop' }
  if ($Head -cmatch '^\x1F\x9D\x90') { return 'compress' }
  if ($Head -cmatch '^\]\x00\x00[\s\S]{2}(\xFF{8}|[\s\S]{5}\x00\x00\x00)') { return 'lzma' }
  if ($Head -cmatch '^x[\x01\x9C\xDA]') { return 'zlib' }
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
function Read-SecretPlacesStream($State, [IO.Stream]$Stream, $Head, [long]$Most, $Have, [IO.Stream]$Into, [bool]$Commands) {
  $latin = [Text.Encoding]::Latin1
  $buffer = [byte[]]::new(1MB); $tail = ''; $total = [long]0; $program = $null; $public = $false; $private = $false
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
    if ($null -eq $program) { $program = $block -cmatch '^(MZ|\x7FELF)' }
    $text = $tail + $block
    $atStart = $total -eq $text.Length
    Add-SecretPlacesKinds $text $atStart ($count -eq 0) $Have
    # UTF-16 may begin anywhere, so each block is judged: by how much of it is zeros, or, outside a program, by one run
    # of two-byte characters. A program's own such texts are not read for that alone.
    $plain = $text.Replace("`0", '')
    $zeros = $text.Length - $plain.Length
    $wide = $zeros -gt 0.3 * $text.Length -or (-not $program -and $zeros -ge 16 -and $spWideRun.IsMatch($text))
    if ($wide) { Add-SecretPlacesKinds $plain $atStart ($count -eq 0) $Have }
    if ($Commands -and -not $Have.Contains('secret-assignment') -and
      (Test-SecretPlacesCommandSecret $(if ($wide) { $plain } else { $text }) $true)) { [void]$Have.Add('secret-assignment') }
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
          # An empty zip is 22 bytes. A longer one with no file has not been read.
          if ($zip.Entries.Count -eq 0 -and $Stream.Length -gt 22) { [void]$Missed.Add('it is damaged or cut') }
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
      'ar' {
        $Stream.Position = 8; $count = 0
        while (($header = Read-SecretPlacesHead $Stream 60).Count) {
          Test-SecretPlacesTime $State
          if (++$count -gt $spMostMembers) { [void]$Missed.Add('it holds more files than are opened'); return }
          if ($header.Count -lt 60 -or $header.Text.Substring(58) -cne "`u{60}`n") { throw [IO.InvalidDataException]::new() }
          $size = [int]$header.Text.Substring(48, 10).Trim()
          if ($size -gt $Stream.Length - $Stream.Position) { throw [IO.InvalidDataException]::new() }
          $body = Read-SecretPlacesHead $Stream ($size + $size % 2)
          $member = [IO.MemoryStream]::new($body.Bytes, 0, $size, $false)
          Search-SecretPlacesMember $State $member $Have $Missed $Left $Depth
        }
      }
      'zlib' {
        $zlib = [IO.Compression.ZLibStream]::new($Stream, [IO.Compression.CompressionMode]::Decompress, $true)
        $plain = [IO.MemoryStream]::new()
        try {
          $read = Read-SecretPlacesStream $State $zlib $null $Left[0] $Have $plain
        } finally { $zlib.Dispose() }
        if ($read.Cut) { [void]$Missed.Add($spPastBound); return }
        $Left[0] -= $read.Total
        $plain.Position = 0
        $head = Read-SecretPlacesHead $plain
        # A git object says its own length, which tells a cut one: the stream reads it without an error.
        $skip = 0
        if ($head.Text -cmatch '^(?:blob|commit|tree|tag) ([0-9]{1,12})\x00') {
          $skip = $Matches[0].Length
          if ([long]$Matches[1] -ne $read.Total - $skip) { [void]$Missed.Add('it is damaged or cut') }
        } else { [void]$Missed.Add('it is no git object, so whether it is whole cannot be told') }
        $rest = [IO.MemoryStream]::new($plain.GetBuffer(), $skip, [int]$plain.Length - $skip, $false)
        $inner = Get-SecretPlacesFormat (Read-SecretPlacesHead $rest).Text
        if ($inner) { Search-SecretPlacesNested $State $rest $null $inner $Have $Missed $Left $Depth }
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
  if ($form -eq 'zlib') {
    # A git object is no archive, so it does not count as one inside another.
    $data = [IO.MemoryStream]::new()
    $read = Read-SecretPlacesStream $State $Stream $head $Left[0] $Have $data
    if ($read.Cut) { [void]$Missed.Add($spPastBound); return }
    Search-SecretPlacesPacked $State $data $form $Have $Missed $Left $Depth
  }
  elseif ($form) { Search-SecretPlacesNested $State $Stream $head $form $Have $Missed $Left $Depth }
  else { [void](Read-SecretPlacesStream $State $Stream $head $spMostUnpacked $Have $null) }
}

# A compressed stream or a zip that a script or a program carries. A program's own code can hold such a mark by chance,
# so what does not open there is passed over.
function Search-SecretPlacesCarried($State, [byte[]]$Bytes, [bool]$Script, $Have, $Missed) {
  $text = [Text.Encoding]::Latin1.GetString($Bytes)
  $left = [long[]]@($spMostUnpacked); $count = 0; $zipped = $false
  $broken = 'it carries a packed file that is damaged or cut'
  foreach ($hit in $spCarried.Matches($text)) {
    Test-SecretPlacesTime $State
    $at = $hit.Index
    if ($text[$at] -ceq [char]'P') {
      if ($zipped) { continue }
      $zipped = $true
      # .NET finds no file in a zip with something before it, so its own start is found from its end.
      $end = $text.LastIndexOf("PK`u{5}`u{6}", [StringComparison]::Ordinal)
      $start = -1
      if ($end -ge 0 -and $end + 22 -le $Bytes.Length) {
        $start = $end - [long][BitConverter]::ToUInt32($Bytes, $end + 12) - [BitConverter]::ToUInt32($Bytes, $end + 16)
      }
      $zip = $null
      if ($start -ge 0 -and $start -lt $end -and [string]::CompareOrdinal($text, [int]$start, "PK`u{3}`u{4}", 0, 4) -eq 0) {
        $zip = [IO.MemoryStream]::new($Bytes, [int]$start, $Bytes.Length - [int]$start, $false)
        # A program's marks are its own until the whole opens as a zip.
        if (-not $Script) {
          try { [IO.Compression.ZipArchive]::new($zip, [IO.Compression.ZipArchiveMode]::Read, $true).Dispose() }
          catch { $zip = $null }
        }
      }
      if ($zip) { Search-SecretPlacesPacked $State $zip 'zip' $Have $Missed $left 1 }
      elseif ($Script) { [void]$Missed.Add('it carries a zip that is damaged or cut') }
      continue
    }
    if ($text[$at] -ceq [char]0xFD) { [void]$Missed.Add('it carries a packed file that is not opened'); continue }
    if (++$count -gt $spMostMembers) { [void]$Missed.Add('it carries more files than are opened'); return }
    $data = [IO.MemoryStream]::new($Bytes, $at, $Bytes.Length - $at, $false)
    $gzip = [IO.Compression.GZipStream]::new($data, [IO.Compression.CompressionMode]::Decompress, $true)
    $plain = [IO.MemoryStream]::new()
    try {
      $head = Read-SecretPlacesHead $gzip
      $read = Read-SecretPlacesStream $State $gzip $head $left[0] $Have $plain
    } catch [TimeoutException], [OverflowException], [OutOfMemoryException] {
      throw
    } catch {
      if ($Script) { [void]$Missed.Add($broken) }
      continue
    } finally { $gzip.Dispose() }
    if ($read.Cut) { [void]$Missed.Add($spPastBound); return }
    $left[0] -= $read.Total
    $plain.Position = 0
    $inner = Get-SecretPlacesFormat (Read-SecretPlacesHead $plain).Text
    if ($inner -eq 'tar') { Search-SecretPlacesTar $State $plain $Have $Missed $left 1 }
    elseif ($inner) { Search-SecretPlacesNested $State $plain $null $inner $Have $Missed $left 1 }
  }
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
  $named = $name -in $spNames -or $name -match '\.(pem|key|pfx|p12|jks)$|-cert\.pub$' -or $Display -match '\\\.aws\\' -or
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
    # An archive is told by its first bytes, whatever its name. A git object and a static library are none.
    if ($form -and $form -cnotin 'zlib', 'pack' -and
      ($form -cne 'ar' -or ($head.Count -ge 21 -and $head.Text.Substring(8, 13) -ceq 'debian-binary'))) {
      Add-SecretPlacesFind $State 'leftover' $Display $real $size
    }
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
    # A history is read line by line below, as a command line is.
    $commands = $name -notin $spHistories -and ($name -match $spCommandFiles -or $Display -match $spCommandFolders)
    $read = Read-SecretPlacesStream $State $stream $null $spMostFile $have $null $commands
    if ($read.Cut) { [void]$missed.Add('it grew past the size limit while it was read') }
    $script = $head.Text.StartsWith('#!', 'Ordinal') -or $name -match '\.(ps1|psm1|cmd|bat|sh)$'
    if ($form) { Search-SecretPlacesPacked $State $stream $form $have $missed ([long[]]@($spMostUnpacked)) 1 }
    elseif ($script -or $head.Text -cmatch '^(MZ|\x7FELF)') {
      $stream.Position = 0
      $all = Read-SecretPlacesHead $stream ([int]$stream.Length)
      Search-SecretPlacesCarried $State $all.Bytes $script $have $missed
    }
    if ($name -in $spHistories) {
      $stream.Position = 0
      $lines = [IO.StreamReader]::new($stream)
      while ($null -ne ($line = $lines.ReadLine())) {
        Test-SecretPlacesTime $State
        if (Test-SecretPlacesCommandSecret $line.Replace("`0", '')) { [void]$have.Add('secret-assignment'); break }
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

# A skipped folder of installed programs is still listed, for npmrc files and keys by their names. No program is read.
function Search-SecretPlacesByName($State, [string]$Top) {
  $stack = [Collections.Generic.Stack[string]]::new()
  $stack.Push($Top)
  while ($stack.Count) {
    Test-SecretPlacesTime $State
    $folder = $stack.Pop()
    try { $items = @([IO.DirectoryInfo]::new((Get-SecretPlacesReal $folder)).GetFileSystemInfos()) }
    catch [IO.DirectoryNotFoundException] { Add-SecretPlacesGone $State $folder; continue }
    catch { Add-SecretPlacesUnread $State $folder 'the folder could not be listed' ''; continue }
    foreach ($item in $items) {
      $folderNext = $item -is [IO.DirectoryInfo]
      if (-not $folderNext -and $item.Name -notmatch $spByName) { continue }
      if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
      $display = $folder + $item.Name
      if ($folderNext) { $stack.Push($display + '\'); continue }
      try {
        if ($item.Name -match 'npmrc$') { Search-SecretPlacesFile $State $display $item }
        elseif ($item.Name -match '\.(pfx|p12|jks)$') {
          Add-SecretPlacesFind $State 'secret-file' $display $item.FullName ([string]$item.Length)
        } elseif ($item.Length -gt $spMostFile) {
          Add-SecretPlacesUnread $State $display "past the size limit of $($spMostFile / 1MB) MiB" ([string]$item.Length)
        } else {
          # A public certificate is no find here: a private key's shape alone is told.
          $have = [Collections.Generic.HashSet[string]]::new()
          Add-SecretPlacesKinds ([Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($item.FullName))) $true $true $have
          foreach ($kind in @($have)) { Add-SecretPlacesFind $State $kind $display $item.FullName ([string]$item.Length) }
        }
      } catch [TimeoutException], [OverflowException], [OutOfMemoryException] {
        throw
      } catch {
        Add-SecretPlacesUnread $State $display 'it could not be read' ''
      }
    }
  }
}

function Search-SecretPlacesTree($State) {
  $lost = @($spNeededRoots | Where-Object { -not [IO.Directory]::Exists((Get-SecretPlacesReal $_)) })
  $stack = [Collections.Generic.Stack[string]]::new()
  foreach ($root in $spRoots + 'C:\Users\', 'C:\ProgramData\') { $stack.Push($root) }
  $listed = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
  while ($stack.Count) {
    Test-SecretPlacesTime $State
    $folder = $stack.Pop()
    if (-not $listed.Add($folder)) { continue }
    try { $items = @([IO.DirectoryInfo]::new((Get-SecretPlacesReal $folder)).GetFileSystemInfos()) }
    catch [IO.DirectoryNotFoundException] {
      if ($folder -cin $spRoots) { Add-SecretPlacesNote $State ("$folder is not there, so nothing of it was read") }
      else { Add-SecretPlacesGone $State $folder }
      continue
    }
    catch { Add-SecretPlacesUnread $State $folder 'the folder could not be listed' ''; continue }
    foreach ($item in $items) {
      $display = $folder + $item.Name
      try {
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        if ($item -is [IO.DirectoryInfo]) {
          if (Test-SecretPlacesSkipped $State ($display + '\')) {
            if ($display -match '^C:\\Program Files( \(x86\))?\\') { Search-SecretPlacesByName $State ($display + '\') }
            continue
          }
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
  if ($lost.Count) { throw [IO.DirectoryNotFoundException]::new() }
}

# The newest events of PowerShell's logs: each script block, and from the classic log the events 400 and 800, which hold
# command lines.
function Get-SecretPlacesLogTexts {
  $texts = [Collections.Generic.List[object]]::new(); $total = [long]0; $cut = $false; $absent = $false
  $logs = @{ Name = 'Microsoft-Windows-PowerShell/Operational'; Ids = 4104 },
    @{ Name = 'PowerShellCore/Operational'; Ids = 4104 },
    @{ Name = 'Windows PowerShell'; Ids = 400, 800; Classic = $true }
  foreach ($log in $logs) {
    try {
      $events = @(Get-WinEvent -FilterHashtable @{ LogName = $log.Name; Id = $log.Ids } -MaxEvents ($spMostEvents + 1))
    } catch {
      if ($_.FullyQualifiedErrorId -like 'NoMatchingEventsFound*') { continue }
      # A host with no PowerShell 7 event source has no such log. That is no fault, and the document MUST say it.
      if ($log.Name -like 'PowerShellCore*' -and $_.FullyQualifiedErrorId -like 'NoMatchingLogsFound*') {
        $absent = $true; continue
      }
      throw
    }
    if ($events.Count -gt $spMostEvents) { $cut = $true }
    foreach ($one in $events | Select-Object -First $spMostEvents) {
      if ($log.Classic) { $text = @($one.Properties | ForEach-Object { [string]$_.Value }) -join "`n"; $where = $text }
      else { $text = [string]$one.Properties[2].Value; $where = [string]$one.Properties[4].Value }
      $total += $text.Length
      if ($total -gt $spMostEventText) { $cut = $true; break }
      # Systems Manager runs each command's step in a folder of the step's name, which tells whose script it is.
      $from = if ($where -match '\\orchestration\\[^\\]+\\([A-Za-z0-9_-]{1,60})\\') { $Matches[1] }
      $texts.Add(@{ text = $text; from = $from; classic = [bool]$log.Classic })
    }
  }
  @{ texts = $texts; cut = $cut; absent = $absent }
}

# Each service's own variables, from its registry key.
function Get-SecretPlacesServiceVariables {
  $denied = $null
  $keys = @(Get-ChildItem -LiteralPath 'HKLM:\SYSTEM\CurrentControlSet\Services' -ErrorAction SilentlyContinue `
      -ErrorVariable denied)
  if (-not $keys.Count) { throw [IO.IOException]::new() }
  $unread = if ($denied) { @($denied).Count } else { 0 }
  foreach ($key in $keys) {
    try { $lines = @($key.GetValue('Environment')) } catch { $unread++; continue }
    foreach ($line in $lines) {
      $pair = ([string]$line).Split('=', 2)
      if ($pair.Count -eq 2) { @{ scope = "Service $($key.PSChildName)"; name = $pair[0]; value = $pair[1] } }
    }
  }
  if ($unread) { @{ unread = $unread } }
}

# What Windows itself holds, by section. SecretPlacesSystem stands for all of it in a test.
function Get-SecretPlacesSystem([string]$Section) {
  if ($null -ne $SecretPlacesSystem) { return $SecretPlacesSystem[$Section] }
  if (-not $IsWindows) { throw [PlatformNotSupportedException]::new() }
  switch ($Section) {
    'processes' {
      Get-CimInstance Win32_Process | Where-Object { $_.ProcessId -ne $PID } |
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
      Get-SecretPlacesServiceVariables
    }
    'powershell-log' { Get-SecretPlacesLogTexts }
    'drives' {
      [IO.DriveInfo]::GetDrives() | Where-Object { $_.DriveType -eq 'Fixed' -and $_.Name -ne "$env:SystemDrive\" } |
        ForEach-Object { $_.Name }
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
        if ($one.unread) {
          Add-SecretPlacesUnread $state "Services' registry keys" "$($one.unread) of them could not be read" ''
          continue
        }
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
      $blank = 0
      foreach ($one in Get-SecretPlacesSystem 'processes') {
        if (-not $one.command) { $blank++ }
        Add-SecretPlacesCommand $state "Command line of $($one.name)" $one.command
      }
      if ($blank) { Add-SecretPlacesNote $state "Processes whose command line could not be read, or is empty: $blank" }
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
        $place = if ($one -isnot [string] -and $one.classic) { "PowerShell's classic log" }
        else { "PowerShell's script block log" }
        if ($one -isnot [string] -and $one.from) { $place += " of $($one.from)" }
        Test-SecretPlacesTime $state
        $have = [Collections.Generic.HashSet[string]]::new()
        Add-SecretPlacesKinds ([string]$text) $true $true $have
        # The log is every script's code, where a name with a value is mostly code. A shape, a quoted literal, a command's
        # option and a copy of a token file's value count.
        [void]$have.Remove('secret-assignment')
        if (Test-SecretPlacesCodeLiteral ([string]$text)) { [void]$have.Add('secret-assignment') }
        foreach ($line in $text -split "\n") {
          if (Test-SecretPlacesCommandSecret $line) { [void]$have.Add('secret-assignment'); break }
        }
        foreach ($kind in @($have)) { Add-SecretPlacesFind $state $kind $place '' '' }
      }
      if ($log.cut) { Add-SecretPlacesUnread $state "PowerShell's script block log" 'read in part, its newest events alone' '' }
      if ($log.absent) {
        Add-SecretPlacesNote $state "The host has no PowerShellCore/Operational, PowerShell 7's log, so nothing of it was read"
      }
      Add-SecretPlacesNote $state 'The other event logs, in C:\Windows\System32\winevt\Logs, were not read'
    }
  }
  Add-SecretPlacesNote $state "A process's own environment cannot be read on Windows, so none was"
  try { $drives = "$(@(Get-SecretPlacesSystem 'drives' | Where-Object { $_ }).Count)" } catch { $drives = 'an unknown number' }
  Add-SecretPlacesNote $state "C: alone is walked. Other fixed drives, not read: $drives"
  Add-SecretPlacesNote $state ("The registry's SOFTWARE and SYSTEM hives were not searched, but for Winlogon and services' " +
    'Environment')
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
