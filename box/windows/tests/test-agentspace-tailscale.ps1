#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Tests box/windows/agentspace-tailscale.ps1 (E1.15-T01-S10, #0560; D208, D206 N2), written from docs/operator.md,
# "The desktop's private route" and "The tests' seams". The `-Fetch` cases, those of an install that takes what was
# fetched, and those of a busy Windows Installer are E1.19-T01-S05's (#0650; D244 B5).
#
# THIS LAPTOP HAS A TAILSCALE OF ITS OWN, so no case and no plant MAY run the script with its seam unset, but the one
# refusal, which runs only after the guard was read from the parse tree and found right. AGENTSPACE_TAILSCALE_STANDIN
# names a stand-in this file writes, which defines every function that touches the machine or runs Tailscale over a
# state in a JSON file and logs each call. The real ones are then not defined at all, which one case reads from the parse
# tree. As a last net, a tailscale and an msiexec that only record that they were started come first on the child's PATH.
#
# The stand-in's Tailscale prints a link, an address, a node's ID and names wherever the real one can, so that a script
# that passes its output on is caught. What no case here shows, a live check on a GPU host does: that the real functions
# do what their names say. A label in brackets names the plant that fails the case.
#
# The log holds every effect in the order it came, DCV's stop and start among them, and a case compares the whole of it:
# so what comes before what is asserted, and not only that each was done.
#
# No case starts a file that is no program, and this process turns Windows' message boxes off for itself, and so for
# every process it starts, before the first case.
param([string]$ScriptDir = '', [string]$Only = '')

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only

Add-Type -Namespace WtBox -Name Mode -MemberDefinition '[DllImport("kernel32.dll")] public static extern uint SetErrorMode(uint mode); [DllImport("kernel32.dll")] public static extern uint GetErrorMode();'
[void][WtBox.Mode]::SetErrorMode(0x8001)
if ([WtBox.Mode]::GetErrorMode() -ne 0x8001) { throw 'Windows'' message boxes could not be turned off for this run, so no case was run' }

$scriptPath = Join-Path (Resolve-WtScriptDir $ScriptDir) 'agentspace-tailscale.ps1'
$testHome = New-WtHome
$standIn = Join-Path $testHome.Root 'standin.ps1'
$tripped = Join-Path $testHome.Root 'tripped.txt'

# What MUST NOT get out, each made up here. The link is the one thing -Join MAY print, once.
$link = 'https://login.tailscale.com/a/0123abcd4567ef'
$ip = '100.101.102.103'
$key = 'tskey-auth-kSTANDINkey-T02S08abcdef'
$secrets = @($ip, 'fd7a:115c:a1e0::1234:5678', 'nSTANDIN11CNTRL', 'host-x.tail0000.ts.net', 'nodekey:00aa11bb', 'person@example.com', $key)
$tag = 'tag:agentspace-gpu'
$pin = '1.106.6'
$join = @('-Join', '-Name', 'proj-one')
$joinByKey = $join + '-KeyStdin'
# DCV's stop and start, as the log holds them.
$stop = 'viewer -Stop limit 120'
$start = 'viewer -Start limit 300'
$setOff = 'client set --auto-update=false limit 30'
$upWords = "client up --reset --unattended --hostname=proj-one --advertise-tags=$tag --accept-dns=false --accept-routes=false --timeout=12s limit 60"
# The same by the key, whose file is there and right when Tailscale's program looks, and the key's way to it.
$readKey = 'stdin limit 30'
$byKey = "key made|$($upWords.Replace(' limit 60', ' --auth-key=file:STANDIN-KEY limit 60'))|key seen=True"

$standInText = @'
function Read-WtState { return [IO.File]::ReadAllText($env:WT_STATE) | ConvertFrom-Json -AsHashtable }
function Edit-WtState([hashtable]$Change) { $s = Read-WtState; foreach ($k in $Change.Keys) { $s[$k] = $Change[$k] }; [IO.File]::WriteAllText($env:WT_STATE, ($s | ConvertTo-Json -Depth 8)) }
function Add-WtLog([string]$Line) { [IO.File]::AppendAllText($env:WT_LOG, $Line + "`n") }
$installerSha256 = (Read-WtState).sha256
$downloadFolder = (Read-WtState).folder
$keyPath = 'STANDIN-KEY'
# The fetch's folder, beside which the two locks are made, and the waits a case sets for a busy Windows Installer and
# for a running fetch.
$fetchFolder = (Read-WtState).fetch
if ($null -ne (Read-WtState).busyWait) { $busyWaitSeconds = (Read-WtState).busyWait }
if ($null -ne (Read-WtState).fetchWait) { $fetchWaitSeconds = (Read-WtState).fetchWait }

function Test-TailscaleGpu { $s = Read-WtState; if ($s.listFails) { throw ('The list could not be read ' + $s.link) }; return $s.gpu }
function Test-TailscaleProgram { return (Read-WtState).version -cne '' }
function Invoke-TailscaleClient([string[]]$Arguments, [int]$LimitSeconds) {
  $s = Read-WtState
  $line = $Arguments -join ' '
  if ($line -cnotin 'version', 'status --json', 'debug prefs') { Add-WtLog "client $line limit $LimitSeconds" }
  if ($line -cmatch 'auth-key') { Add-WtLog "key seen=$($s.keyFile -ceq $s.secrets[6])" }
  if ($s.throws -ceq $Arguments[0]) { throw ('Refused at ' + $s.link + ' for ' + $s.secrets[0] + $s.secrets[6]) }
  if ($s.late -ccontains $Arguments[0]) { return @{ ExitCode = $null; Output = '' } }
  # A service that does not run answers neither its state nor its settings, and one that has just started gives no answer
  # for as many reads as the case says.
  if ($Arguments[0] -cin 'status', 'debug') {
    $refused = @{ ExitCode = 1; Output = 'Failed to connect at ' + $s.secrets[0] }
    if ($s.status -cne 'Running') { return $refused }
    if ($s.deaf -gt 0) { Edit-WtState @{ deaf = $s.deaf - 1 }; return $refused }
  }
  switch ($Arguments[0]) {
    'version' { return @{ ExitCode = 0; Output = $s.version + "`n  tailscale commit: 00aa11bb`n  long version: $($s.version)-1-t00aa11bb`n  other commit: 00aa11cc`n  go version: go1.27.0`n" } }
    'status' {
      if ($null -ne $s.said) { return @{ ExitCode = 1; Output = $s.said } }
      $now = $s.states[0]
      # As Tailscale's own source has it, a host with no address has null there, and HaveNodeKey is left out when there is no key.
      $ips = $null
      if (@($now.ips).Count) { $ips = @($now.ips) }
      $self = [ordered]@{ ID = $s.secrets[2]; PublicKey = $s.secrets[4]; HostName = 'proj-one'; DNSName = $s.secrets[3] + '.'; TailscaleIPs = $ips }
      if ($now.tags.Count) { $self.Tags = $now.tags }
      $all = [ordered]@{ Version = "$($s.version)-t00aa11bb"; BackendState = $now.state; AuthURL = $now.link; TailscaleIPs = $ips; Self = $self; Peer = @{ 'nodekey:11' = @{ HostName = 'laptop'; TailscaleIPs = @('100.64.0.9') } }; User = @{ '1' = @{ LoginName = $s.secrets[5] } } }
      if ($now.state -cne 'NeedsLogin') { $all.HaveNodeKey = $true }
      return @{ ExitCode = 0; Output = ($all | ConvertTo-Json -Depth 8) }
    }
    'debug' {
      return @{ ExitCode = 0; Output = (@{ AutoUpdate = $s.update; AdvertiseTags = $s.held; Hostname = 'proj-one'; ControlURL = 'https://controlplane.tailscale.com' } | ConvertTo-Json) }
    }
    'set' {
      if ($s.setFails) { return @{ ExitCode = 1; Output = $s.link } }
      Edit-WtState @{ update = @{ Check = $false; Apply = $false } }
      return @{ ExitCode = 0; Output = '' }
    }
    # The next of the exit codes the case gives for a log-out, and 0 past them.
    'logout' {
      $codes = @($s.logouts)
      if ($codes.Count) { Edit-WtState @{ logouts = @($codes | Select-Object -Skip 1) }; if ($codes[0] -ne 0) { return @{ ExitCode = $codes[0]; Output = $s.link } } }
      Edit-WtState @{ states = @(@{ state = 'NeedsLogin'; tags = @(); ips = @(); link = '' }) }
      return @{ ExitCode = 0; Output = '' }
    }
    # The next of the states that `up` leads to, as the case gives them. Its --reset unsets the update setting.
    'up' {
      Edit-WtState @{ update = @{ Check = $false; Apply = $null } }
      $next = @($s.ups)
      if ($next.Count) { Edit-WtState @{ states = @($next[0]); ups = @($next | Select-Object -Skip 1) } }
      return @{ ExitCode = 1; Output = "To authenticate, visit:`n`n`t$($s.link)`n`ntimeout waiting for $($s.secrets[0]) with $($s.secrets[6])" }
    }
  }
  throw 'Unknown'
}
function Get-TailscaleService { $s = Read-WtState; return @{ Status = $s.status; StartType = $s.startType } }
function Start-TailscaleService { Add-WtLog 'set service'; if ((Read-WtState).serviceThrows) { throw ('Refused for ' + (Read-WtState).secrets[0]) }; if (-not (Read-WtState).stuck) { Edit-WtState @{ status = 'Running'; startType = 'Automatic' } } }
function Get-TailscalePolicy([string]$Policy) { return [string](Read-WtState).policies[$Policy] }
function Set-TailscalePolicy([string]$Policy, [string]$Value) {
  Add-WtLog "set $Policy $Value"
  $s = Read-WtState
  if ($s.policyThrows) { throw ('Refused for ' + $s.secrets[0]) }
  if (-not $s.policyStuck) { $s.policies[$Policy] = $Value; Edit-WtState @{ policies = $s.policies } }
}
function Test-TailscaleShortcut { return (Read-WtState).shortcut }
function Remove-TailscaleShortcut { Add-WtLog 'set shortcut gone'; Edit-WtState @{ shortcut = $false } }
function Save-TailscaleInstaller([string]$Url, [string]$Path) {
  Add-WtLog "download $Url"
  Edit-WtState @{ savedTo = $Path }
  [IO.File]::WriteAllText($Path, (Read-WtState).installer)
  if ((Read-WtState).downloadFails) { throw ('No route to ' + (Read-WtState).secrets[0]) }
}
function Start-TailscaleInstaller([string]$Path, [string[]]$Arguments) {
  $s = Read-WtState
  Add-WtLog "msiexec $([IO.Path]::GetFileName($Path)) there=$([IO.File]::Exists($Path)) $($Arguments -join ' ')"
  # The next of the codes the case gives for msiexec, and its one code past them.
  $code = $s.msiexec
  $codes = @($s.msiexecs)
  if ($codes.Count) { $code = $codes[0]; Edit-WtState @{ msiexecs = @($codes | Select-Object -Skip 1) } }
  if ($code -in 0, 3010, 1641) { Edit-WtState @{ version = $s.brings; status = $s.leaves; startType = $(if ($s.leaves -ceq 'missing') { 'missing' } else { 'Automatic' }); policies = @{ UnattendedMode = 'always'; InstallUpdates = 'never'; CheckUpdates = 'never' }; shortcut = $true } }
  return $code
}
function Test-TailscaleRestartNote { return (Read-WtState).note }
function Write-TailscaleRestartNote { Add-WtLog 'note restart'; Edit-WtState @{ note = $true } }
function Invoke-TailscaleViewer([string]$Form, [int]$LimitSeconds) {
  Add-WtLog "viewer $Form limit $LimitSeconds"
  $s = Read-WtState
  $said = $s.viewer[$Form]
  if ($said -ceq 'throws') { throw ('Refused for ' + $s.secrets[0]) }
  return $said
}
function Read-TailscaleStdin([int]$LimitSeconds) { Add-WtLog "stdin limit $LimitSeconds"; return (Read-WtState).stdin }
# The key's file, in the state: never made over one that is there, and one that is made in part before it fails.
function Write-TailscaleKeyFile([string]$Key) {
  Add-WtLog 'key made'
  $s = Read-WtState
  if ($s.keyFile -cne '') { throw 'It is there' }
  Edit-WtState @{ keyFile = $Key }
  if ($s.keyThrows) { throw ('No room for ' + $Key) }
}
function Remove-TailscaleKeyFile {
  $s = Read-WtState
  if ($s.keyFile -ceq '') { return $true }
  Add-WtLog 'key deleted'
  if ($s.keyStuck) { return $false }
  Edit-WtState @{ keyFile = '' }
  return $true
}
function Get-TailscaleMachineName { return 'MACHINE-ONE' }
function Start-TailscaleWait([int]$Seconds) {
  Add-WtLog "wait $Seconds"
  $s = Read-WtState
  if ($s.waitMs) { Start-Sleep -Milliseconds $s.waitMs }
  if (@($s.states).Count -gt 1) { Edit-WtState @{ states = @($s.states | Select-Object -Skip 1) } }
}
'@
Write-WtText -TestHome $testHome -Path $standIn -Text $standInText
foreach ($name in 'tailscale', 'msiexec', 'tailscaled', 'tailscale-ipn') {
  Write-WtText -TestHome $testHome -Path (Join-Path $testHome.GuardBin ($name + '.cmd')) -Text "@echo off`r`n>>`"$tripped`" echo $name`r`nexit /b 97`r`n"
}

# One state of Tailscale's: joined with the tag, unless a case says otherwise.
function New-WtNode([string]$State = 'Running', $Tags = @($tag), $Ips = @('100.101.102.103', 'fd7a:115c:a1e0::1234:5678'), [string]$Link = '') { return @{ state = $State; tags = @($Tags); ips = @($Ips); link = $Link } }
$waiting = New-WtNode 'NeedsLogin' @() @() $link
$out = New-WtNode 'NeedsLogin' @() @()

# Tailscale's policies, right but for what a case changes.
function New-WtPolicies([hashtable]$Change = @{}) {
  $p = @{ UnattendedMode = 'always'; InstallUpdates = 'never'; CheckUpdates = 'never' }
  foreach ($k in $Change.Keys) { $p[$k] = $Change[$k] }
  return $p
}

# A case's state. By default it is a GPU host with the pinned version set up and joined with the tag.
function New-WtTail([hashtable]$Change = @{}) {
  $dir = New-WtCase -TestHome $testHome
  $installer = 'The installer ' + [guid]::NewGuid().ToString('N')
  $s = @{
    gpu = $true; listFails = $false; version = $pin; brings = $pin; leaves = 'Running'; status = 'Running'; startType = 'Automatic'; policies = (New-WtPolicies); shortcut = $false; note = $false; stuck = $false; serviceThrows = $false
    update = @{ Check = $false; Apply = $false }; deaf = 0; setFails = $false; policyThrows = $false; policyStuck = $false
    states = @(New-WtNode); ups = @(); held = @($tag); said = $null; throws = ''; late = @(); logouts = @(); msiexec = 0; downloadFails = $false; viewer = @{ '-Stop' = '0'; '-Start' = '0' }
    stdin = $key + "`n"; keyFile = ''; keyThrows = $false; keyStuck = $false
    installer = $installer; sha256 = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($installer))).ToLowerInvariant()
    folder = (New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'download')); link = $link; secrets = $secrets
    fetch = (Join-Path (New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'state')) 'tailscale-fetch'); savedTo = ''; msiexecs = @(); busyWait = 0; fetchWait = $null; waitMs = 0
  }
  foreach ($k in $Change.Keys) { $s[$k] = $Change[$k] }
  $c = [pscustomobject]@{ Dir = $dir; State = (Join-Path $dir 'state.json'); Log = (Join-Path $dir 'log.txt') }
  Write-WtText -TestHome $testHome -Path $c.State -Text ($s | ConvertTo-Json -Depth 8)
  Write-WtText -TestHome $testHome -Path $c.Log -Text ''
  return $c
}
function Read-WtTail($Case) { return (Read-WtText -Path $Case.State) | ConvertFrom-Json -AsHashtable }

# One run. What holds for every run is asserted here: nothing of Tailscale's own gets out, a link only as -Join's 12, and
# no error text on stderr but this script's own one line.
function Invoke-WtTail($Case, [string[]]$Form) {
  Write-WtText -TestHome $testHome -Path $Case.Log -Text ''
  $r = Invoke-WtScript -TestHome $testHome -ScriptPath $scriptPath -Arguments $Form -TimeoutSeconds 60 -Seam @{ POWERSHELL_TELEMETRY_OPTOUT = '1'; AGENTSPACE_TAILSCALE_STANDIN = $standIn; WT_STATE = $Case.State; WT_LOG = $Case.Log }
  $lines = @(Get-WtLines -Text $r.Stdout)
  $given = $r.Stdout + $r.Stderr
  foreach ($secret in $secrets) {
    if ($secret -ceq $ip -and $Form[0] -ceq '-Address' -and $r.ExitCode -eq 0) { continue }
    Assert-Wt (-not $given.Contains($secret)) ('Something Tailscale printed got out, with exit {0}' -f $r.ExitCode)
  }
  $links = [regex]::Matches($given, 'https://login').Count
  Assert-WtEqual $links $(if ($r.ExitCode -eq 12) { 1 } else { 0 }) ('Links printed, with exit {0}' -f $r.ExitCode)
  Assert-Wt (-not (Read-WtText -Path $Case.Log).Contains($key)) 'The key was an argument'
  return [pscustomobject]@{ ExitCode = $r.ExitCode; Last = $(if ($lines.Count) { $lines[-1] } else { '' }); Lines = $lines; Stdout = $r.Stdout; Stderr = $r.Stderr; Log = (@(Get-WtLines -Text (Read-WtText -Path $Case.Log)) -join '|') }
}
function Assert-WtSaid($Result, [int]$Code, [string]$Words, [string]$Log = $null) {
  Assert-Wt ($Result.ExitCode -eq $Code -and $Result.Last -ceq $Words) ("Expected exit {0} and '{1}', got exit {2}: {3} {4}" -f $Code, $Words, $Result.ExitCode, $Result.Stdout.Trim(), $Result.Stderr.Trim())
  Assert-WtEqual $Result.Stderr '' 'stderr'
  if ($PSBoundParameters.ContainsKey('Log')) { Assert-WtEqual $Result.Log $Log 'What was done' }
}
# -Address with no address: nothing at all on stdout, and one line in words on stderr.
function Assert-WtNoAddress($Result, [int]$Code, [string]$Words) {
  Assert-WtEqual $Result.ExitCode $Code 'Exit code'
  Assert-WtEqual $Result.Stdout '' 'stdout'
  Assert-WtEqual $Result.Stderr.Trim() ('agentspace-tailscale: ' + $Words) 'stderr'
}

$tree = [Management.Automation.Language.Parser]::ParseFile($scriptPath, [ref]$null, [ref]$null)
$scriptText = Read-WtText -Path $scriptPath
$scriptCode = (($scriptText -split "`n") | Where-Object { -not $_.TrimStart().StartsWith('#') }) -join "`n"
function Find-WtAst([scriptblock]$Where) { return @($tree.FindAll($Where, $true)) }
# A real function's own text, for a case that runs it in this process over stand-ins of its own.
function Get-WtFunction([string]$Name) {
  $found = @(Find-WtAst { param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq $Name }.GetNewClosure())
  Assert-WtEqual $found.Count 1 ("Definitions of {0}" -f $Name)
  return [scriptblock]::Create($found[0].Extent.Text)
}

# What is said of a host that is joined without the tag, or with another beside it.
$notAlone = "this host is joined and not as $tag alone, which is no pass"
$logout = 'client logout limit 30'
$works = "Tailscale $pin is installed and its service runs."
$joined = "This host is joined, as $tag."
$viewerDone = ' DCV''s start, agentspace-dcv.ps1 -Start, answered 0.'
$noViewer = @{ '-Stop' = 'missing'; '-Start' = 'missing' }
$waits = 'This host waits to be approved. Open this link where you are signed in to Tailscale, approve it, and run this again:'
$stays = "DCV's stop, agentspace-dcv.ps1 -Stop, answered 0: the desktop's server is stopped until agentspace-tailscale.ps1 -Join is run again after the approval. $waits"
$howTo = ' Run agentspace-tailscale.ps1 -Join -Name <name>.'
$download = "download https://pkgs.tailscale.com/stable/tailscale-setup-$pin-amd64.msi"
$msiexec = "msiexec tailscale-setup-$pin-amd64.msi there=True /qn /norestart TS_NOLAUNCH=1 TS_CHECKUPDATES=never TS_INSTALLUPDATES=never TS_UNATTENDEDMODE=always"

try {
  Assert-WtScriptExists -Path $scriptPath
  $realBefore = Get-WtRealMark

  # --- What keeps this laptop, and its own Tailscale, as they are ---------------------------------------------------
  $script:guardRight = $false
  Test-WtCase 'Guard [T-GUARD]: Without its seam it goes on only as SYSTEM or this machine''s agent, and that is its first test' {
    $guards = @($tree.EndBlock.Statements | Where-Object { $_ -is [Management.Automation.Language.IfStatementAst] })
    Assert-WtEqual (($guards[0].Clauses[0].Item1.Extent.Text -replace '\s+', ' ').Trim()) '-not $underSeam -and -not (Test-TailscaleAccount $identity.Name $identity.User.Value)' 'The first test'
    Assert-Wt ($guards[0].Clauses[0].Item2.Statements[-1] -is [Management.Automation.Language.ExitStatementAst]) 'The guard MUST end by exiting'
    . (Get-WtFunction 'Test-TailscaleAccount')
    $machine = [Environment]::MachineName
    $other = 'S-1-5-21-1-2-3-1001'
    foreach ($no in 'agent', 'OTHERDOMAIN\agent', "$machine\agentx", "$machine\Administrator", "${machine}X\agent") { Assert-Wt (-not (Test-TailscaleAccount $no $other)) 'An account that is not this machine''s agent MUST be refused' }
    foreach ($yes in "$machine\agent", "$machine\AGENT") { Assert-Wt (Test-TailscaleAccount $yes $other) 'This machine''s agent MUST be let in' }
    Assert-Wt (Test-TailscaleAccount 'NT AUTHORITY\SYSTEM' 'S-1-5-18') 'SYSTEM MUST be let in'
    $script:guardRight = $true
  }
  Test-WtCase 'Guard: As the laptop''s own user, with no seam, it refuses with its one line and exit 1' {
    Assert-Wt $script:guardRight 'The guard was not shown right in this run, so the script was not run'
    $r = Invoke-WtScript -TestHome $testHome -ScriptPath $scriptPath -Arguments @('-Check') -Seam @{ POWERSHELL_TELEMETRY_OPTOUT = '1'; AGENTSPACE_TAILSCALE_STANDIN = $null }
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    Assert-WtEqual $r.Stdout '' 'stdout'
    Assert-WtEqual $r.Stderr.Trim() 'agentspace-tailscale: without its test seam it runs only as SYSTEM or agent; nothing was done' 'stderr'
  }
  Test-WtCase 'Seam [T-REAL] [T-NAMED]: Every function the stand-in replaces, and every path of a real program, is only where the seam is unset' {
    $choice = @($tree.EndBlock.Statements | Where-Object { $_ -is [Management.Automation.Language.IfStatementAst] -and $_.Clauses[0].Item1.Extent.Text.Trim() -ceq '$underSeam' })
    Assert-WtEqual $choice.Count 1 'Places that read the seam'
    # The two short waits and the fetch's folder before the stand-in, which MAY set others, and the refusal of one that
    # names no folder after it.
    $under = @($choice[0].Clauses[0].Item2.Statements | ForEach-Object { ($_.Extent.Text -replace '\s+', ' ').Trim() })
    $underWanted = @('$busyWaitSeconds = 2', '$fetchWaitSeconds = 10', '$fetchFolder = ''''', '. $standIn',
      'if ([string]::IsNullOrEmpty($fetchFolder)) { [Console]::Error.WriteLine($scriptName + '': its stand-in names no $fetchFolder; nothing was done''); exit 1 }')
    Assert-WtEqual ($under -join ' | ') ($underWanted -join ' | ') 'What runs under the seam'
    $from = $choice[0].ElseClause.Extent.StartOffset
    $to = $choice[0].ElseClause.Extent.EndOffset
    $names = @([regex]::Matches($standInText, '(?m)^function ([A-Za-z]+-Tailscale\w*)') | ForEach-Object { $_.Groups[1].Value })
    $defined = @(Find-WtAst { param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] })
    # Each real function has its stand-in, but the one that only the others call.
    $real = @($defined | Where-Object { $_.Extent.StartOffset -gt $from -and $_.Extent.EndOffset -lt $to } | ForEach-Object { $_.Name } | Where-Object { $_ -cne 'Invoke-TailscaleProgram' } | Sort-Object)
    Assert-WtEqual ($real -join ', ') (@($names | Sort-Object) -join ', ') 'The real functions and the stand-in''s'
    foreach ($name in $names + 'Invoke-TailscaleProgram') { Assert-WtEqual @($defined | Where-Object { $_.Name -ceq $name }).Count 1 ("Definitions of {0}" -f $name) }
    $outside = @(Find-WtAst { param($n) $n -is [Management.Automation.Language.Ast] } | Where-Object { $_.Extent.StartOffset -lt $from -or $_.Extent.StartOffset -gt $to })
    $paths = @($outside | Where-Object { $_ -is [Management.Automation.Language.StringConstantExpressionAst] -or $_ -is [Management.Automation.Language.ExpandableStringExpressionAst] } | Where-Object { $_.Value -match '(?i)[A-Z]:\\|HKLM|tailscale\.exe|msiexec\.exe' })
    Assert-WtEqual $paths.Count 0 'Paths of the machine named outside the real functions'
    $reach = @($outside | Where-Object { $_ -is [Management.Automation.Language.CommandAst] } | ForEach-Object { [string]$_.GetCommandName() } | Where-Object { $_ -cnotmatch '^[A-Z][a-z]+-Tailscale' -and $_ -cnotin 'Join-Path', 'Get-FileHash', 'Test-Path', 'Remove-Item', 'Start-Sleep', 'ConvertFrom-Json', '' } | Select-Object -Unique)
    Assert-WtEqual ($reach -join ', ') '' 'Commands outside the real functions that could reach the machine'
    # What is looked for or removed there is the fetch's or the download's, which under the seam are the test's own.
    $pathUses = @($outside | Where-Object { $_ -is [Management.Automation.Language.CommandAst] -and $_.GetCommandName() -cin 'Test-Path', 'Remove-Item' } | ForEach-Object { $_.Extent.Text } | Where-Object { $_ -cnotmatch '^(Test-Path|Remove-Item) -LiteralPath \$(fetchFolder|fetchLockPath|installerPath)\b' })
    Assert-WtEqual ($pathUses -join ' | ') '' 'Paths looked for or removed outside the real functions'
    $starts = @($outside | Where-Object { $_ -is [Management.Automation.Language.TypeExpressionAst] -and $_.TypeName.FullName -match 'Process|Registry|ServiceController' })
    Assert-WtEqual $starts.Count 0 'Programs, services and the registry reached outside the real functions'
  }
  Test-WtCase 'Text [T-NET]: It names no firewall, sshd or restart, and stops nothing of Windows'' installer' {
    Assert-Wt ($scriptCode -notmatch '(?i)sshd|NetFirewall|netsh|Restart-Computer|shutdown|advfirewall|Stop-Process|Stop-Service|Restart-Service') 'It MUST leave them alone'
  }

  # --- -Check -------------------------------------------------------------------------------------------------------
  Test-WtCase 'Check [T-CHECK]: Set up and joined is 0, in words, and changes nothing' {
    Assert-WtSaid (Invoke-WtTail (New-WtTail) '-Check') 0 "$works $joined" ''
  }
  Test-WtCase 'Check [T-NOTJOINED] [T-TAG-ALONE]: Not being joined is no failure: 0, the reason and what to do' {
    $rows = @(@($waiting, 'this host is not joined'), @((New-WtNode 'Stopped'), 'Tailscale is stopped on this host'), @((New-WtNode 'Starting'), 'Tailscale is still starting'), @((New-WtNode 'NoState'), 'Tailscale is still starting'),
      @((New-WtNode 'NeedsMachineAuth' @()), 'this host waits for a device approval in Tailscale''s admin console'), @((New-WtNode 'Running' @()), $notAlone), @((New-WtNode 'Running' @($tag, 'tag:other')), $notAlone), @((New-WtNode 'Other'), 'Tailscale gave no answer that could be read'))
    foreach ($row in $rows) { Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($row[0]) }) '-Check') 0 "$works The desktop cannot be reached by it yet: $($row[1]).$howTo" '' }
  }
  Test-WtCase 'Check [T-FAULT-VERSION] [T-FAULT-STATUS] [T-FAULT-SILENT] [T-FAULT-AUTO] [T-FAULT-UNATTENDED] [T-FAULT-SHORTCUT] [T-FAULT-THERE]: Each thing that is not set up is 10, and named' {
    $rows = @(@(@{ version = '' }, 'it is not installed'), @(@{ version = '1.106.5' }, "version 1.106.5 is installed and not $pin"), @(@{ version = '1.106.60' }, "version 1.106.60 is installed and not $pin"), @(@{ version = 'garbled' }, 'its version could not be read'),
      @(@{ status = 'Stopped' }, 'its service is Stopped and not Running'), @(@{ status = 'missing'; startType = 'missing' }, 'its service is missing and not Running; its service''s start type is missing and not Automatic'),
      @(@{ startType = 'Manual' }, 'its service''s start type is Manual and not Automatic'), @(@{ policies = (New-WtPolicies @{ UnattendedMode = '' }) }, 'unattended mode is off'), @(@{ policies = (New-WtPolicies @{ UnattendedMode = 'user-decides' }) }, 'unattended mode is off'), @(@{ shortcut = $true }, 'its shortcut in the Startup folder opens it at each sign-in'))
    foreach ($row in $rows) { Assert-WtSaid (Invoke-WtTail (New-WtTail $row[0]) '-Check') 10 "Tailscale is not set up: $($row[1])." '' }
  }
  Test-WtCase 'Check [T-FAULT-INSTALLUPDATES] [T-FAULT-CHECKUPDATES] [T-FAULT-APPLY] [T-FAULT-APPLY-READ]: Tailscale''s own updates that are not off, by either policy or by its settings, are 10, and named' {
    foreach ($policy in 'InstallUpdates', 'CheckUpdates') {
      foreach ($value in '', 'always', 'user-decides', 'Never') { Assert-WtSaid (Invoke-WtTail (New-WtTail @{ policies = (New-WtPolicies @{ $policy = $value }) }) '-Check') 10 "Tailscale is not set up: its policy $policy is not never." '' }
    }
    foreach ($update in @{ Check = $false; Apply = $true }, @{ Check = $false; Apply = $null }, @{ Check = $false }, @{ Check = $false; Apply = 'false' }, $null) {
      Assert-WtSaid (Invoke-WtTail (New-WtTail @{ update = $update }) '-Check') 10 'Tailscale is not set up: installing its own updates is not off in its settings.' ''
    }
    foreach ($change in @{ deaf = 9 }, @{ late = @('debug') }) { Assert-WtSaid (Invoke-WtTail (New-WtTail $change) '-Check') 10 'Tailscale is not set up: whether it installs its own updates could not be read.' '' }
  }
  Test-WtCase 'Check [T-UNSET] [T-UNSET-JOINED] [T-UNSET-STATES] [T-UNSET-STOPPED] [T-UNSET-TRUE]: An update setting that is not set is a fault only on a host that has joined, and one that is on is a fault in every state' {
    $fault = 'Tailscale is not set up: installing its own updates is not off in its settings.'
    $rows = @(@($out, 'this host is not joined'), @((New-WtNode 'NoState' @() @()), 'Tailscale is still starting'), @((New-WtNode 'Starting'), 'Tailscale is still starting'),
      @((New-WtNode 'NeedsMachineAuth' @()), 'this host waits for a device approval in Tailscale''s admin console'), @((New-WtNode 'Other'), 'Tailscale gave no answer that could be read'))
    foreach ($row in $rows) {
      Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($row[0]); update = @{ Check = $false; Apply = $null } }) '-Check') 0 "$works The desktop cannot be reached by it yet: $($row[1]).$howTo" ''
      Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($row[0]); update = @{ Check = $false; Apply = $true } }) '-Check') 10 $fault ''
    }
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); update = @{ Check = $false } }) '-Check') 0 "$works The desktop cannot be reached by it yet: this host is not joined.$howTo" ''
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); update = $null }) '-Check') 10 $fault ''
    foreach ($node in (New-WtNode), (New-WtNode 'Stopped')) {
      foreach ($apply in $null, $true) { Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($node); update = @{ Check = $false; Apply = $apply } }) '-Check') 10 $fault '' }
    }
  }
  Test-WtCase 'Check [T-CHECK-NOTE]: While a restart is still needed it is 10' {
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ note = $true }) '-Check') 10 'Tailscale is not set up: a restart is still needed, which an install in this boot asked for.' ''
  }
  Test-WtCase 'Devices [T-NODEVICE]: With no NVIDIA device -Check and -Install are 0, say so and change nothing' {
    $c = New-WtTail @{ gpu = $false; version = '' }
    Assert-WtSaid (Invoke-WtTail $c '-Check') 0 'There is no NVIDIA device on this host, so it needs no Tailscale.' ''
    Assert-WtSaid (Invoke-WtTail $c '-Install') 0 'There is no NVIDIA device on this host, so Tailscale was not installed.' ''
  }
  Test-WtCase 'Devices [T-LIST] [T-ERROR]: A device list that cannot be read is no host without the device, and an error is told by its number alone' {
    $c = New-WtTail @{ listFails = $true; version = '' }
    Assert-WtSaid (Invoke-WtTail $c '-Check') 10 'Tailscale could not be checked: error 0x80131501.' ''
    Assert-WtSaid (Invoke-WtTail $c '-Install') 1 'Tailscale was not set up: this failed with error 0x80131501.' ''
    . (Get-WtFunction 'Test-TailscaleGpu')
    function Get-PnpDevice { [CmdletBinding()] param([switch]$PresentOnly) $devices | Where-Object { -not $PresentOnly -or -not $_.Gone }; if ($broken) { Write-Error 'The list could not be read' } }
    $disk = [pscustomobject]@{ InstanceId = 'PCI\VEN_1D0F&DEV_8061\1' }
    $broken = $false
    $devices = @($disk)
    Assert-WtEqual (Test-TailscaleGpu) $false 'A host without the device'
    # Windows goes on listing what a host of another type had.
    $devices = @($disk, [pscustomobject]@{ InstanceId = 'PCI\VEN_10DE&DEV_27B8\1'; Gone = $true })
    Assert-WtEqual (Test-TailscaleGpu) $false 'A host whose device is gone'
    $devices = @($disk, [pscustomobject]@{ InstanceId = 'PCI\VEN_10DE&DEV_27B8\1' })
    Assert-WtEqual (Test-TailscaleGpu) $true 'A host with the device'
    $devices = @($disk)
    $broken = $true
    Assert-WtEqual $(try { Test-TailscaleGpu } catch { 'threw' }) 'threw' 'A list that broke off'
  }

  # --- -Install -----------------------------------------------------------------------------------------------------
  Test-WtCase 'Install [T-INSTALL] [T-SHORTCUT]: A new host, whose Tailscale begins in NoState, gets the pinned version, its shortcut goes, the download is removed, and a second run changes nothing' {
    $new = @{ version = ''; status = 'missing'; startType = 'missing'; policies = @{}; states = @(New-WtNode 'NoState' @() @()); update = @{ Check = $false; Apply = $null } }
    $c = New-WtTail $new
    Assert-WtSaid (Invoke-WtTail $c '-Install') 0 "$works$viewerDone" "$stop|$download|$msiexec|set shortcut gone|$setOff|$start"
    Assert-WtEqual (@(Get-WtNames -Path (Read-WtTail $c).folder) -join ',') '' 'What is left of the download'
    Assert-WtSaid (Invoke-WtTail $c '-Install') 0 "Tailscale $pin is installed and its service runs; nothing was changed." ''
    Assert-WtSaid (Invoke-WtTail $c '-Check') 0 "$works The desktop cannot be reached by it yet: Tailscale is still starting.$howTo" ''
    # One that answers late, and one whose Tailscale refuses the setting before a join, are set up all the same.
    Assert-WtSaid (Invoke-WtTail (New-WtTail ($new + @{ deaf = 2 })) '-Install') 0 "$works$viewerDone" "$stop|$download|$msiexec|set shortcut gone|wait 2|wait 2|$setOff|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail ($new + @{ setFails = $true })) '-Install') 0 "$works$viewerDone" "$stop|$download|$msiexec|set shortcut gone|$setOff|$start"
  }
  Test-WtCase 'Install [T-REPLACE] [T-INSTALL-ORDER]: Another version, older or newer, is replaced, with DCV stopped before the download and started last' {
    foreach ($other in '1.98.2', '1.108.0', 'garbled') { Assert-WtSaid (Invoke-WtTail (New-WtTail @{ version = $other }) '-Install') 0 "$works$viewerDone" "$stop|$download|$msiexec|set shortcut gone|$start" }
  }
  Test-WtCase 'Install [T-INSTALL-SERVICE]: A service that does not run is started with DCV stopped before it and started after it' {
    foreach ($status in 'Stopped', 'Paused') { Assert-WtSaid (Invoke-WtTail (New-WtTail @{ status = $status }) '-Install') 0 "$works$viewerDone" "$stop|set service|$start" }
  }
  Test-WtCase 'Install [T-INSTALL-FIRST]: A first install stops DCV before the download and starts it last, also when it fails or its service has to be started' {
    $new = @{ version = ''; status = 'missing'; startType = 'missing'; policies = @{} }
    Assert-WtSaid (Invoke-WtTail (New-WtTail $new) '-Install') 0 "$works$viewerDone" "$stop|$download|$msiexec|set shortcut gone|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail ($new + @{ msiexec = 1603 })) '-Install') 1 "Tailscale was not installed: msiexec exited 1603.$viewerDone" "$stop|$download|$msiexec|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail ($new + @{ leaves = 'Stopped' })) '-Install') 0 "$works$viewerDone" "$stop|$download|$msiexec|set shortcut gone|set service|$start"
  }
  Test-WtCase 'Install [T-INSTALL-GONE]: With the pinned version there and its service missing, the installer runs, as for a host without it' {
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ status = 'missing'; startType = 'missing' }) '-Install') 0 "$works$viewerDone" "$stop|$download|$msiexec|set shortcut gone|$start"
  }
  Test-WtCase 'Install [T-INSTALL-IDLE]: An -Install that finds nothing to do stops nothing' {
    Assert-WtSaid (Invoke-WtTail (New-WtTail) '-Install') 0 "Tailscale $pin is installed and its service runs; nothing was changed." ''
  }
  Test-WtCase 'Install [T-INSTALL-STOPFAIL] [T-INSTALL-STOPFAIL-START]: When DCV''s stop is not 0, it is 1, Tailscale is not touched, and DCV is started' {
    foreach ($change in @{ version = '1.98.2' }, @{ version = ''; status = 'missing' }, @{ status = 'Stopped' }, @{ policies = (New-WtPolicies @{ UnattendedMode = '' }) }) {
      foreach ($row in @(@('1', 'exited 1'), @('late', 'gave no answer in 120 seconds'), @('throws', 'failed with error 0x80131501'))) {
        Assert-WtSaid (Invoke-WtTail (New-WtTail ($change + @{ viewer = @{ '-Stop' = $row[0]; '-Start' = '0' } })) '-Install') 1 "Tailscale was not set up: DCV's stop, agentspace-dcv.ps1 -Stop, $($row[1]), so Tailscale was not touched.$viewerDone" "$stop|$start"
      }
    }
  }
  Test-WtCase 'Install [T-INSTALL-FAILED] [T-INSTALL-THREW] [T-INSTALL-RESTART]: DCV is started after a replacement or a service''s start that failed, threw, or needs a restart' {
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ version = '1.98.2'; msiexec = 1603 }) '-Install') 1 "Tailscale was not installed: msiexec exited 1603.$viewerDone" "$stop|$download|$msiexec|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ status = 'Stopped'; serviceThrows = $true }) '-Install') 1 "Tailscale was not set up: this failed with error 0x80131501.$viewerDone" "$stop|set service|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ version = '1.98.2'; msiexec = 3010 }) '-Install') 3010 "Tailscale $pin was installed, and a restart is needed before it can be used.$viewerDone" "$stop|$download|$msiexec|note restart|set shortcut gone|$start"
  }
  Test-WtCase 'Install [T-INSTALL-CODE]: What DCV''s start answers is said and changes no exit code of -Install' {
    foreach ($row in @(@('1', 'exited 1'), @('late', 'gave no answer in 300 seconds'), @('throws', 'failed with error 0x80131501'))) {
      Assert-WtSaid (Invoke-WtTail (New-WtTail @{ version = '1.98.2'; viewer = @{ '-Stop' = '0'; '-Start' = $row[0] } }) '-Install') 0 "$works DCV's start, agentspace-dcv.ps1 -Start, $($row[1]), so DCV may not run." "$stop|$download|$msiexec|set shortcut gone|$start"
    }
  }
  Test-WtCase 'Install [T-INSTALL-NODCV]: With no agentspace-dcv.ps1 on the host an install or a replacement goes on, and nothing is said of DCV' {
    foreach ($version in '', '1.98.2') { Assert-WtSaid (Invoke-WtTail (New-WtTail @{ version = $version; viewer = $noViewer }) '-Install') 0 $works "$stop|$download|$msiexec|set shortcut gone" }
  }
  Test-WtCase 'Install [T-HASH]: An installer with another hash installs nothing and is removed' {
    $c = New-WtTail @{ version = ''; sha256 = ('0' * 64) }
    $r = Invoke-WtTail $c '-Install'
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    Assert-Wt ($r.Last -cmatch "^Tailscale was not installed: the installer has SHA-256 [0-9a-f]{64} and not the pinned 0{64}, so nothing was installed\.$([regex]::Escape($viewerDone))$") $r.Last
    Assert-WtEqual $r.Log "$stop|$download|$start" 'What was done'
    Assert-WtEqual (@(Get-WtNames -Path (Read-WtTail $c).folder) -join ',') '' 'What is left of the download'
  }
  Test-WtCase 'Install [T-DOWNLOAD]: A download that fails is 1, installs nothing, and leaves no part of itself' {
    $c = New-WtTail @{ version = ''; downloadFails = $true }
    Assert-WtSaid (Invoke-WtTail $c '-Install') 1 "Tailscale was not installed: $($download.Substring(9)) could not be downloaded, with error 0x80131501.$viewerDone" "$stop|$download|$start"
    Assert-WtEqual (@(Get-WtNames -Path (Read-WtTail $c).folder) -join ',') '' 'What is left of the download'
  }
  Test-WtCase 'Install [T-MSI] [T-BUSY]: An installer that fails is 1 with its code, and nothing else is set' {
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ version = ''; msiexec = 1603 }) '-Install') 1 "Tailscale was not installed: msiexec exited 1603.$viewerDone" "$stop|$download|$msiexec|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ version = ''; msiexec = 1618 }) '-Install') 1 "Tailscale was not installed: msiexec exited 1618: another installation kept Windows Installer busy for 0 seconds.$viewerDone" "$stop|$download|$msiexec|$start"
  }
  Test-WtCase 'Install [T-RESTART] [T-RESTART-AGAIN]: An installer that asks for a restart is 3010, at each run until the restart' {
    $words = "Tailscale $pin was installed, and a restart is needed before it can be used."
    foreach ($code in 3010, 1641) {
      $c = New-WtTail @{ version = ''; msiexec = $code }
      Assert-WtSaid (Invoke-WtTail $c '-Install') 3010 "$words$viewerDone" "$stop|$download|$msiexec|note restart|set shortcut gone|$start"
      Assert-WtSaid (Invoke-WtTail $c '-Install') 3010 $words ''
    }
  }
  Test-WtCase 'Install [T-MEND] [T-MEND-STOPS]: With the pinned version running, a start type or a shortcut is put right with no download, and DCV is left as it runs' {
    foreach ($row in @(@(@{ startType = 'Manual' }, 'set service'), @(@{ shortcut = $true }, 'set shortcut gone'))) {
      Assert-WtSaid (Invoke-WtTail (New-WtTail $row[0]) '-Install') 0 $works $row[1]
    }
  }
  Test-WtCase 'Install [T-MEND-UNATTENDED] [T-MEND-UNATTENDED-DCV]: Unattended mode is put back with DCV stopped before it and started after it, since an idle Tailscale may then come up' {
    foreach ($mode in 'never', '') { Assert-WtSaid (Invoke-WtTail (New-WtTail @{ policies = (New-WtPolicies @{ UnattendedMode = $mode }) }) '-Install') 0 "$works$viewerDone" "$stop|set UnattendedMode always|$start" }
  }
  Test-WtCase 'Install [T-MEND-INSTALLUPDATES] [T-MEND-CHECKUPDATES] [T-MEND-APPLY] [T-MEND-APPLY-LATE]: Tailscale''s own updates are turned off, by both policies and by its settings, with DCV left as it runs' {
    $rows = @(@(@{ policies = (New-WtPolicies @{ InstallUpdates = 'always' }) }, 'set InstallUpdates never'), @(@{ policies = (New-WtPolicies @{ CheckUpdates = '' }) }, 'set CheckUpdates never'),
      @(@{ update = @{ Apply = $true } }, $setOff), @(@{ update = @{ Apply = $null } }, $setOff), @(@{ policies = (New-WtPolicies @{ InstallUpdates = ''; CheckUpdates = 'always' }); update = $null }, "set InstallUpdates never|set CheckUpdates never|$setOff"))
    foreach ($row in $rows) {
      $c = New-WtTail $row[0]
      Assert-WtSaid (Invoke-WtTail $c '-Install') 0 $works $row[1]
      Assert-WtSaid (Invoke-WtTail $c '-Check') 0 "$works $joined" ''
    }
    # The settings of a service that has just started and answers late, and every setting at once.
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ policies = @{}; update = $null }) '-Install') 0 "$works$viewerDone" "$stop|set UnattendedMode always|set InstallUpdates never|set CheckUpdates never|$setOff|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ status = 'Stopped'; deaf = 2; update = @{ Apply = $true } }) '-Install') 0 "$works$viewerDone" "$stop|set service|wait 2|wait 2|$setOff|$start"
  }
  Test-WtCase 'Install [T-APPLY-HOLDS] [T-POLICY-HOLDS]: Updates that cannot be turned off are 1, and named' {
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ update = @{ Apply = $true }; setFails = $true }) '-Install') 1 'Tailscale was set up and is not right: installing its own updates is not off in its settings.' $setOff
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ policies = (New-WtPolicies @{ InstallUpdates = 'always' }); policyStuck = $true }) '-Install') 1 'Tailscale was set up and is not right: its policy InstallUpdates is not never.' 'set InstallUpdates never'
  }
  Test-WtCase 'Install [T-PROVE] [T-PROVE-GONE]: What was set and did not hold is 1, and named' {
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ status = 'Stopped'; stuck = $true }) '-Install') 1 "Tailscale was set up and is not right: its service is Stopped and not Running.$viewerDone" "$stop|set service|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ version = ''; brings = '1.106.5' }) '-Install') 1 "Tailscale was set up and is not right: version 1.106.5 is installed and not $pin.$viewerDone" "$stop|$download|$msiexec|set shortcut gone|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ version = ''; leaves = 'missing' }) '-Install') 1 "Tailscale was set up and is not right: its service is missing and not Running; its service's start type is missing and not Automatic.$viewerDone" "$stop|$download|$msiexec|set shortcut gone|$start"
  }
  Test-WtCase 'Install (text) [T-WAIT] [T-LIMITS]: msiexec is waited for with no limit and never stopped, and the download has both limits' {
    $text = (Get-WtFunction 'Start-TailscaleInstaller').ToString()
    Assert-Wt ($text.Contains('$process.WaitForExit()') -and $text -notmatch 'Kill|WaitForExit\([^)]') 'msiexec MUST be waited for with no limit'
    . (Get-WtFunction 'Save-TailscaleInstaller')
    function Invoke-WebRequest {
      [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSAvoidOverwritingBuiltInCmdlets', '', Justification = 'A stand-in, so that nothing is downloaded')]
      param([switch]$UseBasicParsing, $Uri, $OutFile, $TimeoutSec, $OperationTimeoutSeconds)
      return "$UseBasicParsing|$Uri|$OutFile|$TimeoutSec|$OperationTimeoutSeconds"
    }
    Assert-WtEqual (Save-TailscaleInstaller 'https://example.com/x' 'x.msi') 'True|https://example.com/x|x.msi|600|60' 'The download'
  }
  Test-WtCase 'Pin [T-PIN]: The version and the hash are operator.md''s' {
    $page = Read-WtText -Path (Join-Path $script:WtRepoRoot 'docs\operator.md')
    $section = [regex]::Match($page, '(?s)\n### The desktop''s private route\r?\n(.*?)\n### ').Groups[1].Value
    foreach ($row in @(@('Version', '\$tailscaleVersion = ''([^'']+)'''), @('SHA-256', '\$installerSha256 = ''([^'']+)'''))) {
      $held = [regex]::Matches($scriptCode, $row[1])
      Assert-WtEqual $held.Count 1 ("Places that set the {0}" -f $row[0])
      Assert-Wt $section.Contains(('| {0} | `{1}` |' -f $row[0], $held[0].Groups[1].Value)) ("operator.md's table MUST hold the script's {0}" -f $row[0])
    }
  }

  # --- -Address -----------------------------------------------------------------------------------------------------
  Test-WtCase 'Address [T-ADDRESS] [T-IPV4]: Joined, stdout is the IPv4 address and one LF, byte for byte, and nothing else' {
    foreach ($ips in @($ip, 'fd7a:115c:a1e0::1234:5678'), @('fd7a:115c:a1e0::1234:5678', ('10.0' + '.0.1'), '100.63.0.1', '100.128.0.1', $ip)) {
      $r = Invoke-WtTail (New-WtTail @{ states = @(New-WtNode 'Running' @($tag) $ips) }) '-Address'
      Assert-WtEqual $r.ExitCode 0 'Exit code'
      Assert-WtEqual $r.Stdout ($ip + "`n") 'stdout'
      Assert-WtEqual $r.Stderr '' 'stderr'
    }
  }
  Test-WtCase 'Address [T-ADDRESS-STOPPED] [T-ADDRESS-TAG] [T-TAG-ALONE] [T-ADDRESS-NONE]: Not joined, stopped, waiting for a device approval, or joined without the tag or with another beside it is 10, with nothing on stdout' {
    $rows = @(@($out, 'this host is not joined'), @((New-WtNode 'Stopped'), 'Tailscale is stopped on this host'), @((New-WtNode 'Starting'), 'Tailscale is still starting'), @((New-WtNode 'NeedsMachineAuth'), 'this host waits for a device approval in Tailscale''s admin console'), @((New-WtNode 'Running' @()), $notAlone),
      @((New-WtNode 'Running' @('tag:agentspace-gpu-x')), $notAlone), @((New-WtNode 'Running' @($tag, 'tag:other')), $notAlone), @((New-WtNode 'Running' @('tag:other', $tag)), $notAlone), @((New-WtNode 'Running' @($tag) @('fd7a:115c:a1e0::1234:5678')), 'this host is joined and has no Tailscale IPv4 address'))
    foreach ($row in $rows) { Assert-WtNoAddress (Invoke-WtTail (New-WtTail @{ states = @($row[0]) }) '-Address') 10 $row[1] }
  }
  Test-WtCase 'Address [T-ADDRESS-MISSING]: Not installed is 11, with nothing on stdout' {
    Assert-WtNoAddress (Invoke-WtTail (New-WtTail @{ version = '' }) '-Address') 11 'Tailscale is not installed on this host'
  }
  Test-WtCase 'Address [T-UNREADABLE]: An answer that is late, no JSON or an error, or none since the service does not run, is 10, and none of it gets out' {
    foreach ($change in @{ late = @('status') }, @{ status = 'Stopped' }, @{ said = "Failed to connect at $ip $link" }, @{ said = '' }, @{ said = '["x"]' }, @{ said = '{"Self":{}}' }) { Assert-WtNoAddress (Invoke-WtTail (New-WtTail $change) '-Address') 10 'Tailscale gave no answer that could be read' }
    Assert-WtNoAddress (Invoke-WtTail (New-WtTail @{ throws = 'status' }) '-Address') 10 'the address could not be read: error 0x80131501'
  }

  # --- -Join --------------------------------------------------------------------------------------------------------
  Test-WtCase 'Join [T-JOINED] [T-JOINED-STOPS]: A host that is joined with the tag is 0, asks nothing of Tailscale, stops nothing, and DCV''s start alone is run' {
    Assert-WtSaid (Invoke-WtTail (New-WtTail) $join) 0 "This host was joined already, as $tag.$viewerDone" $start
  }
  Test-WtCase 'Join [T-LINK] [T-ASKS] [T-WAITS-START] [T-WAITS-WORDS]: A host that is not joined is 12, with the link once as the last line, after exactly the settings that are asked; DCV is stopped before them, stays stopped, and the words say so' {
    $c = New-WtTail @{ states = @($out); ups = @($waiting) }
    $r = Invoke-WtTail $c $join
    Assert-WtSaid $r 12 $link "$stop|$upWords"
    Assert-WtEqual $r.Lines.Count 2 'Lines'
    Assert-WtEqual $r.Lines[0] $stays 'The first line'
  }
  Test-WtCase 'Join [T-NODCV] [T-NODCV-WORDS] [T-NODCV-START]: With no agentspace-dcv.ps1 on the host the join goes on, and nothing is said to be stopped' {
    $c = New-WtTail @{ states = @($out); ups = @($waiting); viewer = $noViewer }
    $r = Invoke-WtTail $c $join
    Assert-WtSaid $r 12 $link "$stop|$upWords"
    Assert-WtEqual $r.Lines.Count 2 'Lines'
    Assert-WtEqual $r.Lines[0] $waits 'The first line'
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); ups = @(New-WtNode); viewer = $noViewer }) $join) 0 "$joined DCV was not started: agentspace-dcv.ps1 is not on this host." "$stop|$upWords|$setOff|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); throws = 'up'; viewer = $noViewer }) $join) 1 'This host was not joined: this failed with error 0x80131501.' "$stop|$upWords"
  }
  Test-WtCase 'Join [T-STOPFAIL] [T-STOPFAIL-LATE] [T-STOPFAIL-START] [T-STOPFAIL-ERROR]: When DCV''s stop is not 0, it is 1 and says so, Tailscale is neither logged out nor asked to join, and DCV is started' {
    foreach ($from in $out, (New-WtNode 'Stopped'), (New-WtNode 'Running' @())) {
      foreach ($row in @(@('1', 'exited 1'), @('late', 'gave no answer in 120 seconds'), @('throws', 'failed with error 0x80131501'))) {
        Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($from); ups = @(New-WtNode); viewer = @{ '-Stop' = $row[0]; '-Start' = '0' } }) $join) 1 "This host was not joined: DCV's stop, agentspace-dcv.ps1 -Stop, $($row[1]), so Tailscale was not touched.$viewerDone" "$stop|$start"
      }
    }
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); viewer = @{ '-Stop' = '1'; '-Start' = '1' } }) $join) 1 "This host was not joined: DCV's stop, agentspace-dcv.ps1 -Stop, exited 1, so Tailscale was not touched. DCV's start, agentspace-dcv.ps1 -Start, exited 1, so DCV may not run." "$stop|$start"
  }
  Test-WtCase 'Join [T-LINK-FILE]: The link is in no file after -Join, but the state this test wrote' {
    $c = New-WtTail @{ states = @($out); ups = @($waiting) }
    Assert-WtEqual (Invoke-WtTail $c $join).ExitCode 12 'Exit code'
    $holds = @(Get-ChildItem -LiteralPath $testHome.UserProfile, $c.Dir -Recurse -File -Force | Where-Object { $_.FullName -cne $c.State -and [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($_.FullName)).Contains($link) })
    Assert-WtEqual $holds.Count 0 'Files that hold the link'
    Assert-Wt ($scriptCode -notmatch 'WriteAllText|AppendAll|Out-File|Set-Content|Add-Content|Tee-Object|Start-Transcript|Write-EventLog|StreamWriter|OpenWrite') 'The script MUST have nothing that writes a text to a file'
  }
  Test-WtCase 'Join [T-LOOKS]: A link that comes some seconds after `up` has ended is waited for' {
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); ups = @(, @($out, $out, $waiting)) }) $join) 12 $link "$stop|$upWords|wait 2|wait 2"
  }
  Test-WtCase 'Join [T-UP] [T-ORDER] [T-NOSTOP]: A host that is joined by `up` itself, a stopped one too, is 0, with DCV stopped before it and started after it' {
    foreach ($from in $out, (New-WtNode 'Stopped'), (New-WtNode 'Starting')) { Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($from); ups = @(New-WtNode) }) $join) 0 "$joined$viewerDone" "$stop|$upWords|$setOff|$start" }
  }
  Test-WtCase 'Join [T-TAG] [T-TAG-ALONE] [T-LOGOUT] [T-ORDER-LOGOUT]: A host that is joined without the tag, or with another beside it, is logged out before it is asked to join, with DCV stopped before the log-out' {
    foreach ($tags in @(), @('tag:other'), @($tag, 'tag:other')) {
      Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @(New-WtNode 'Running' $tags); ups = @($waiting) }) $join) 12 $link "$stop|$logout|$upWords"
    }
    # A stopped one shows it only once it runs.
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @(New-WtNode 'Stopped' @()); ups = @((New-WtNode 'Running' @()), $waiting) }) $join) 12 $link "$stop|$upWords|$logout|$upWords"
  }
  Test-WtCase 'Join [T-TAG-STAYS] [T-TAG-LEFT] [T-LOGOUT-FAILS] [T-LOGOUT-LAST]: One that is joined and not as the tag alone each time is logged out at the end too, and is 1, as is one that cannot be logged out; DCV is started after it' {
    $bare = New-WtNode 'Running' @()
    $both = New-WtNode 'Running' @($tag, 'tag:other')
    $left = "This host was not joined: Tailscale joined it and not as $tag alone, so it was logged out.$viewerDone"
    $stays = "This host is joined and not as $tag alone, and could not be logged out.$viewerDone"
    foreach ($node in $bare, $both) {
      $c = New-WtTail @{ states = @($node); ups = @($node, $node) }
      Assert-WtSaid (Invoke-WtTail $c $join) 1 $left "$stop|$logout|$upWords|$logout|$upWords|$logout|$start"
      Assert-WtEqual ((Read-WtTail $c).states[0].state) 'NeedsLogin' 'How the host is left'
    }
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @(New-WtNode 'Stopped' @()); ups = @($bare, $bare) }) $join) 1 $left "$stop|$upWords|$logout|$upWords|$logout|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($bare); logouts = @(1) }) $join) 1 $stays "$stop|$logout|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($bare); ups = @($bare, $bare); logouts = @(0, 0, 1) }) $join) 1 $stays "$stop|$logout|$upWords|$logout|$upWords|$logout|$start"
  }
  Test-WtCase 'Join [T-HELD]: When Tailscale does not hold the tag that was asked, it is 1 and the link is not given' {
    foreach ($held in @(), @('tag:other'), @($tag, 'tag:other')) {
      Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); ups = @($waiting); held = $held }) $join) 1 "This host was not joined: Tailscale did not take the settings that were asked, $tag among them, so its link is not given.$viewerDone" "$stop|$upWords|$start"
    }
  }
  Test-WtCase 'Join [T-NOLINK] [T-FORM] [T-FAILED-START]: No link, one of a form that is not known, or a device approval is 1, in words, and DCV is started after it' {
    $looks = 'wait 2|wait 2|wait 2|wait 2|wait 2'
    foreach ($odd in '', 'https://login.example.com/a/1', "https://login.tailscale.com/a/1 $ip") {
      Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); ups = @(New-WtNode 'NeedsLogin' @() @() $odd) }) $join) 1 "This host was not joined: Tailscale gave no link to approve; its servers may be out of reach.$viewerDone" "$stop|$upWords|$looks|$start"
    }
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); ups = @(New-WtNode 'NeedsMachineAuth' @() @() $link) }) $join) 1 "This host was not joined: this host waits for a device approval in Tailscale's admin console.$viewerDone" "$stop|$upWords|$start"
  }
  Test-WtCase 'Join [T-JOIN-MISSING] [T-JOIN-SERVICE] [T-JOIN-ERROR] [T-JOIN-STOPS] [T-THREW]: Not installed and a service that does not run are 1 and stop nothing; an error is 1, with DCV started after it when it was stopped; none of Tailscale''s text gets out' {
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ version = '' }) $join) 1 'This host was not joined: Tailscale is not installed. Run agentspace-tailscale.ps1 -Install first.' ''
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ status = 'Stopped' }) $join) 1 'This host was not joined: Tailscale''s service does not run. Run agentspace-tailscale.ps1 -Install first.' ''
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); throws = 'up' }) $join) 1 "This host was not joined: this failed with error 0x80131501.$viewerDone" "$stop|$upWords|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @(New-WtNode 'Running' @()); throws = 'logout' }) $join) 1 "This host was not joined: this failed with error 0x80131501.$viewerDone" "$stop|$logout|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ throws = 'status' }) $join) 1 'This host was not joined: this failed with error 0x80131501.' ''
  }
  Test-WtCase 'Join [T-JOIN-APPLY] [T-JOIN-POLICY] [T-JOINED-APPLY]: On a joined host, joined now or already, Tailscale''s own updates are turned off before DCV is started' {
    $on = @{ policies = (New-WtPolicies @{ InstallUpdates = 'always'; CheckUpdates = '' }); update = @{ Apply = $true } }
    $all = "set InstallUpdates never|set CheckUpdates never|$setOff"
    Assert-WtSaid (Invoke-WtTail (New-WtTail ($on + @{ states = @($out); ups = @(New-WtNode) })) $join) 0 "$joined$viewerDone" "$stop|$upWords|$all|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail $on) $join) 0 "This host was joined already, as $tag.$viewerDone" "$all|$start"
    # One that joined by itself at the approval still has the setting that `up` unset.
    $c = New-WtTail @{ update = @{ Check = $false; Apply = $null } }
    Assert-WtSaid (Invoke-WtTail $c $join) 0 "This host was joined already, as $tag.$viewerDone" "$setOff|$start"
    Assert-WtSaid (Invoke-WtTail $c '-Check') 0 "$works $joined" ''
  }
  Test-WtCase 'Join [T-JOIN-HOLDS] [T-JOIN-HOLDS-START] [T-JOIN-UPDATE-THREW]: A joined host whose updates cannot be turned off is 1, in words, with DCV started' {
    $off = 'and Tailscale is not set up as it MUST be: installing its own updates is not off in its settings.'
    $on = @{ update = @{ Apply = $true }; setFails = $true }
    Assert-WtSaid (Invoke-WtTail (New-WtTail ($on + @{ states = @($out); ups = @(New-WtNode) })) $join) 1 "This host is joined, as $tag, $off$viewerDone" "$stop|$upWords|$setOff|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail $on) $join) 1 "This host was joined already, as $tag, $off$viewerDone" "$setOff|$start"
    $r = Invoke-WtTail (New-WtTail @{ policies = (New-WtPolicies @{ CheckUpdates = '' }); policyThrows = $true }) $join
    Assert-WtSaid $r 1 "This host was joined already, as $tag, and Tailscale is not set up as it MUST be: this failed with error 0x80131501.$viewerDone" "set CheckUpdates never|$start"
  }
  Test-WtCase 'Join [T-NAME] [T-NAME-EC2] [T-NAME-STOPS]: A name that is not allowed, or EC2''s own, is exit 2, and nothing is done or repeated' {
    $c = New-WtTail @{ states = @($out); ups = @($waiting) }
    $allowed = 'agentspace-tailscale: -Name takes 1 to 63 letters, digits and hyphens, with no hyphen first or last; nothing was done'
    foreach ($bad in '-x', 'x-', 'a_b', 'a.b', 'a b', 'a,b', 'caf\u00e9'.Replace('\u00e9', [string][char]0xE9), ('a' * 64), "a`nb", "ab`n", '') {
      $r = Invoke-WtTail $c @('-Join', "-Name:$bad")
      if ($bad -ceq '') { $r = Invoke-WtTail $c @('-Join', '-Name', '') }
      Assert-WtEqual "$($r.ExitCode)|$($r.Stdout)|$($r.Stderr.Trim())|$($r.Log)" "2||$allowed|" ("A name of {0} characters" -f $bad.Length)
    }
    foreach ($own in 'EC2AMAZ-ABC1234', 'ec2amaz-abc1234', ('ip-10' + '-0-0-1'), 'machine-one') {
      $r = Invoke-WtTail $c @('-Join', '-Name', $own)
      Assert-WtEqual "$($r.ExitCode)|$($r.Stdout)|$($r.Stderr.Trim())|$($r.Log)" '2||agentspace-tailscale: -Name is EC2''s own name for this host, and MUST be the project''s; nothing was done|' 'EC2''s own name'
    }
    foreach ($good in 'a', '7', 'V115-b', ('a' * 63)) { Assert-WtEqual (Invoke-WtTail (New-WtTail @{ states = @($out); ups = @($waiting) }) @('-Join', '-Name', $good)).ExitCode 12 'A name that is allowed' }
  }

  # --- -Join by a key -----------------------------------------------------------------------------------------------
  Test-WtCase 'Key [T-KEY] [T-KEY-ORDER] [T-KEY-ARG] [T-KEY-DELETED]: A host that is not joined reads the key, then stops DCV, joins by the key''s file, which is deleted before DCV is started, and is 0' {
    foreach ($end in "`n", "`r`n") {
      foreach ($from in $out, $waiting, (New-WtNode 'Stopped')) {
        $c = New-WtTail @{ states = @($from); ups = @(New-WtNode); stdin = $key + $end }
        Assert-WtSaid (Invoke-WtTail $c $joinByKey) 0 "$joined$viewerDone" "$readKey|$stop|$byKey|$setOff|key deleted|$start"
        Assert-WtEqual (Read-WtTail $c).keyFile '' 'The key''s file'
      }
    }
    # One with the wrong tags is logged out first, and what `up --reset` unset is put right.
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @(New-WtNode 'Running' @()); ups = @(New-WtNode) }) $joinByKey) 0 "$joined$viewerDone" "$readKey|$stop|$($byKey.Replace('key made|', "key made|$logout|"))|$setOff|key deleted|$start"
  }
  Test-WtCase 'Key [T-KEY-JOINED]: A host that is joined already reads no key, stops nothing and is 0' {
    Assert-WtSaid (Invoke-WtTail (New-WtTail) $joinByKey) 0 "This host was joined already, as $tag.$viewerDone" $start
  }
  Test-WtCase 'Key [T-KEY-STARTING] [T-KEY-STARTING-LIMIT]: A Tailscale that is still starting is waited for, at most 30 seconds, before a key is read or DCV is stopped' {
    foreach ($state in 'Starting', 'NoState') {
      $wait = New-WtNode $state @() @()
      Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($wait, $wait, (New-WtNode)) }) $joinByKey) 0 "This host was joined already, as $tag.$viewerDone" "wait 2|wait 2|$start"
      Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($wait); ups = @(New-WtNode) }) $joinByKey) 0 "$joined$viewerDone" "$('wait 2|' * 15)$readKey|$stop|$byKey|$setOff|key deleted|$start"
    }
  }
  Test-WtCase 'Key [T-KEY-NONE] [T-KEY-BAD]: No key, or a line that is not one, is 1 in fixed words, with DCV not stopped and nothing asked of Tailscale' {
    $c = @{ states = @($out); ups = @(New-WtNode) }
    Assert-WtSaid (Invoke-WtTail (New-WtTail ($c + @{ stdin = '' })) $joinByKey) 1 'This host was not joined: no key came on stdin, so nothing was changed.' $readKey
    foreach ($bad in "`n", $key, "$key`r", " $key`n", "$key `n", "x$key`n", "$key`n$key`n", "$key;x`n", "tskey-auth-`n", "tskey-client-$key`n", "TSKEY-AUTH-abc`n", ('tskey-auth-' + 'a' * 201 + "`n"), ("$key" + [char]0xE9 + "`n")) {
      Assert-WtSaid (Invoke-WtTail (New-WtTail ($c + @{ stdin = $bad })) $joinByKey) 1 'This host was not joined: what came on stdin is not a key in Tailscale''s form, so nothing was changed.' $readKey
    }
    Assert-WtEqual (Invoke-WtTail (New-WtTail ($c + @{ stdin = 'tskey-auth-' + 'a' * 200 + "`n" })) $joinByKey).ExitCode 0 'The longest key'
  }
  Test-WtCase 'Key [T-KEY-REFUSED] [T-KEY-LINK]: A key that Tailscale does not take is 1, with its link never given, the file deleted and DCV started again' {
    $words = "This host was not joined: Tailscale did not take the key, or its servers may be out of reach.$viewerDone"
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); ups = @($waiting) }) $joinByKey) 1 $words "$readKey|$stop|$byKey|key deleted|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); ups = @($out) }) $joinByKey) 1 $words "$readKey|$stop|$byKey|$('wait 2|' * 5)key deleted|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); ups = @(New-WtNode 'NeedsMachineAuth' @() @() $link) }) $joinByKey) 1 "This host was not joined: this host waits for a device approval in Tailscale's admin console.$viewerDone" "$readKey|$stop|$byKey|key deleted|$start"
  }
  Test-WtCase 'Key [T-KEY-THREW] [T-KEY-UNMADE]: The file is deleted, one that was made in part too, when the join or the file''s making throws, and no error''s text gets out' {
    foreach ($row in @(@{ throws = 'up' }, 'this failed with error 0x80131501', "$($byKey.Replace('|key seen=True', ''))|key seen=True"), @(@{ keyThrows = $true }, 'the key''s file could not be made', 'key made')) {
      $c = New-WtTail (@{ states = @($out) } + $row[0])
      Assert-WtSaid (Invoke-WtTail $c $joinByKey) 1 "This host was not joined: $($row[1]).$viewerDone" "$readKey|$stop|$($row[2])|key deleted|$start"
      Assert-WtEqual (Read-WtTail $c).keyFile '' 'The key''s file'
    }
  }
  Test-WtCase 'Key [T-KEY-STUCK]: A file that cannot be deleted after the join is said, and is 1, a joined host''s too' {
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); ups = @(New-WtNode); keyStuck = $true }) $joinByKey) 1 "$joined The key's file could not be deleted.$viewerDone" "$readKey|$stop|$byKey|$setOff|key deleted|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); ups = @($waiting); keyStuck = $true }) $joinByKey) 1 "This host was not joined: Tailscale did not take the key, or its servers may be out of reach. The key's file could not be deleted.$viewerDone" "$readKey|$stop|$byKey|key deleted|$start"
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); throws = 'up'; keyStuck = $true }) $joinByKey) 1 "This host was not joined: this failed with error 0x80131501. The key's file could not be deleted.$viewerDone" "$readKey|$stop|$byKey|key deleted|$start"
  }
  Test-WtCase 'Key [T-KEY-LEFT] [T-KEY-LEFT-STUCK]: Every -Join and -Install first deletes a file that an earlier join left, and a -Join does nothing more when it cannot' {
    foreach ($form in $join, $joinByKey) {
      $c = New-WtTail @{ keyFile = 'left' }
      Assert-WtSaid (Invoke-WtTail $c $form) 0 "This host was joined already, as $tag.$viewerDone" "key deleted|$start"
      Assert-WtEqual (Read-WtTail $c).keyFile '' 'The key''s file'
      Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); keyFile = 'left'; keyStuck = $true }) $form) 1 'This host was not joined: the key''s file of an earlier join could not be deleted, so nothing was changed.' 'key deleted'
    }
    foreach ($form in '-Check', '-Address') { Assert-WtEqual (Invoke-WtTail (New-WtTail @{ keyFile = 'left' }) $form).Log '' 'What another form does' }
    foreach ($stuck in $false, $true) {
      $c = New-WtTail @{ keyFile = 'left'; keyStuck = $stuck }
      $done = Invoke-WtTail $c '-Install'
      Assert-WtEqual $done.ExitCode 0 'An install where a file was left'
      Assert-WtEqual $done.Log 'key deleted' 'What an install does with it'
      Assert-WtEqual (Read-WtTail $c).keyFile $(if ($stuck) { 'left' } else { '' }) 'The key''s file after an install'
    }
  }
  Test-WtCase 'Key [T-KEY-STOPFAIL]: When DCV''s stop is not 0, no file is made of the key' {
    Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); viewer = @{ '-Stop' = '1'; '-Start' = '0' } }) $joinByKey) 1 "This host was not joined: DCV's stop, agentspace-dcv.ps1 -Stop, exited 1, so Tailscale was not touched.$viewerDone" "$readKey|$stop|$start"
  }
  Test-WtCase 'Key [T-STDIN] [T-STDIN-LIMIT]: The real read takes the first line of stdin and its end, and waits no longer than it may' {
    $reader = Join-Path (New-WtCase -TestHome $testHome) 'reader.ps1'
    Write-WtText -TestHome $testHome -Path $reader -Text ("param([int]`$Limit)`n" + (Get-WtFunction 'Read-TailscaleStdin').ToString() + "`n[Console]::Out.Write((Read-TailscaleStdin `$Limit).Replace([string][char]13, 'CR').Replace([string][char]10, 'LF'))`n")
    # What is written, whether stdin is then ended, the limit, and what is read.
    $rows = @(@("$key`nmore`n", $false, 30, "${key}LF"), @("$key`r`n", $false, 30, "${key}CRLF"), @($key, $true, 30, "${key}LF"), @('', $true, 30, ''), @('', $false, 2, ''), @($key, $false, 2, $key), @(('a' * 3000), $false, 30, ('a' * 1024)))
    foreach ($row in $rows) {
      $info = [Diagnostics.ProcessStartInfo]::new($script:WtPwsh)
      foreach ($word in '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $reader, [string]$row[2]) { $info.ArgumentList.Add($word) }
      $info.UseShellExecute = $false
      $info.RedirectStandardInput = $true
      $info.RedirectStandardOutput = $true
      $process = [Diagnostics.Process]::Start($info)
      try {
        $said = $process.StandardOutput.ReadToEndAsync()
        $process.StandardInput.Write($row[0])
        $process.StandardInput.Flush()
        if ($row[1]) { $process.StandardInput.Close() }
        $ended = $process.WaitForExit(25000)
        if (-not $ended) { $process.Kill($true) }
        Assert-Wt $ended 'The read MUST end by itself'
        Assert-Wt ($said.Wait(5000) -and $said.Result -ceq $row[3]) ('Another line was read, of {0} characters given' -f $row[0].Length)
      } finally {
        $process.Dispose()
      }
    }
  }
  Test-WtCase 'Key [T-KEY-FILE] [T-KEY-RULES] [T-KEY-OVER]: The real file is made for SYSTEM, Administrators and one account alone, holds the key alone, is made over nothing, and is deleted' {
    # This laptop has no account agent, so the rules' third account is the one that runs this.
    $made = (Get-WtFunction 'Write-TailscaleKeyFile').ToString()
    Assert-WtEqual ([regex]::Matches($made, [regex]::Escape("[Environment]::MachineName + '\agent'")).Count) 1 'Where the account is named'
    . ([scriptblock]::Create($made.Replace("[Environment]::MachineName + '\agent'", '$me.Name')))
    . (Get-WtFunction 'Remove-TailscaleKeyFile')
    $me = [Security.Principal.WindowsIdentity]::GetCurrent()
    $keyPath = Join-Path (New-WtCase -TestHome $testHome) 'join-key'
    Assert-WtEqual (Remove-TailscaleKeyFile) $true 'With no file'
    Assert-WtEqual @(Write-TailscaleKeyFile $key).Count 0 'What it gives'
    Assert-Wt ((Read-WtText -Path $keyPath) -ceq $key) 'The file MUST hold the key alone'
    $rules = Get-Acl -LiteralPath $keyPath
    Assert-WtEqual $rules.AreAccessRulesProtected $true 'Nothing inherited'
    $given = @($rules.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier]) | ForEach-Object { "$($_.IdentityReference.Value) $($_.AccessControlType) $($_.FileSystemRights) $($_.IsInherited)" } | Sort-Object)
    $want = @('S-1-5-18', 'S-1-5-32-544', $me.User.Value | ForEach-Object { "$_ Allow FullControl False" } | Sort-Object)
    Assert-Wt (($given -join '|') -ceq ($want -join '|')) 'The file''s rules are others'
    Assert-WtEqual $(try { Write-TailscaleKeyFile 'other'; 'made' } catch { 'threw' }) 'threw' 'A file that is there'
    Assert-Wt ((Read-WtText -Path $keyPath) -ceq $key) 'The file that was there MUST stay as it was'
    $held = [IO.File]::Open($keyPath, 'Open', 'Read', 'None')
    try { Assert-WtEqual (Remove-TailscaleKeyFile) $false 'A file that is held' } finally { $held.Dispose() }
    Assert-WtEqual (Remove-TailscaleKeyFile) $true 'A file that is there'
    Assert-WtEqual ([IO.File]::Exists($keyPath)) $false 'The file after it'
  }

  # --- DCV's stop and start -----------------------------------------------------------------------------------------
  Test-WtCase 'DCV [T-DCV-FAILS] [T-DCV-MISSING] [T-DCV-ERROR]: When its start fails, is late or is not there, -Join says what it answered and is still 0' {
    $rows = @(@('missing', 'DCV was not started: agentspace-dcv.ps1 is not on this host.'), @('1', 'DCV''s start, agentspace-dcv.ps1 -Start, exited 1, so DCV may not run.'),
      @('late', 'DCV''s start, agentspace-dcv.ps1 -Start, gave no answer in 300 seconds, so DCV may not run.'), @('throws', 'DCV''s start, agentspace-dcv.ps1 -Start, failed with error 0x80131501, so DCV may not run.'))
    foreach ($row in $rows) {
      $viewer = @{ '-Stop' = $(if ($row[0] -ceq 'missing') { 'missing' } else { '0' }); '-Start' = $row[0] }
      Assert-WtSaid (Invoke-WtTail (New-WtTail @{ viewer = $viewer }) $join) 0 "This host was joined already, as $tag. $($row[1])" $start
      Assert-WtSaid (Invoke-WtTail (New-WtTail @{ states = @($out); ups = @(New-WtNode); viewer = $viewer }) $join) 0 "$joined $($row[1])" "$stop|$upWords|$setOff|$start"
    }
  }
  Test-WtCase 'DCV [T-DCV-RUN] [T-DCV-NOT-THERE] [T-DCV-LIMIT]: The real call runs the script beside it with the form it is given and no other, gives its exit code, and passes on nothing it prints' {
    . (Get-WtFunction 'Invoke-TailscaleProgram')
    . (Get-WtFunction 'Invoke-TailscaleViewer')
    $dir = New-WtCase -TestHome $testHome
    # Invoke-TailscaleViewer reads it.
    Set-Variable -Name pwshPath -Value $script:WtPwsh
    $viewerPath = Join-Path $dir 'none.ps1'
    Assert-WtEqual (Invoke-TailscaleViewer '-Stop' 60) 'missing' 'A script that is not there'
    $viewerPath = Join-Path $dir 'viewer.ps1'
    Write-WtText -TestHome $testHome -Path $viewerPath -Text "param([switch]`$Stop, [switch]`$Start)`nWrite-Output '$ip'`n[Console]::Error.WriteLine('$ip')`nif (`$Stop -and -not `$Start) { exit 4 }`nif (`$Start -and -not `$Stop) { exit 0 }`nexit 9`n"
    Assert-WtEqual (@(Invoke-TailscaleViewer '-Stop' 60) -join '|') '4' 'What -Stop gives'
    Assert-WtEqual (@(Invoke-TailscaleViewer '-Start' 60) -join '|') '0' 'What -Start gives'
    Write-WtText -TestHome $testHome -Path $viewerPath -Text "param([switch]`$Stop)`nStart-Sleep 60`n"
    Assert-WtEqual (Invoke-TailscaleViewer '-Stop' 3) 'late' 'A script that does not end'
  }
  Test-WtCase 'Programs [T-LIMIT] [T-PIPE]: A program is stopped at its limit with its children, and one that fills its error output is not held by it' {
    . (Get-WtFunction 'Invoke-TailscaleProgram')
    $pidFile = Join-Path (New-WtCase -TestHome $testHome) 'pid.txt'
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $r = Invoke-TailscaleProgram $script:WtPwsh @('-NoProfile', '-Command', "`$p = Start-Process '$($script:WtPwsh)' -ArgumentList '-NoProfile','-Command','Start-Sleep 60' -NoNewWindow -PassThru; [IO.File]::WriteAllText('$pidFile', [string]`$p.Id + ' ' + `$p.StartTime.ToFileTimeUtc()); Start-Sleep 60") 6
    Assert-Wt ($null -eq $r.ExitCode) 'A program past its limit MUST give no exit code'
    Assert-Wt ($clock.Elapsed.TotalSeconds -lt 30) 'It MUST end soon after its limit'
    # The child's ID may be another program's by now, so it is known by its start too (Stop-WtProcess).
    $child = @((Read-WtText -Path $pidFile) -split ' ')
    Assert-Wt ($child.Count -eq 2) 'Not shown: the child was not noted'
    try { [void](Get-Process -Id ([int]$child[0]) -ErrorAction Stop).WaitForExit(5000) } catch { }
    Assert-Wt (-not (Stop-WtProcess -Id ([int]$child[0]) -Started ([long]$child[1]))) 'Its child MUST be stopped with it'
    $r = Invoke-TailscaleProgram $script:WtPwsh @('-NoProfile', '-Command', "[Console]::Error.Write('x' * 300000); [Console]::Out.Write('done'); exit 7") 30
    Assert-WtEqual "$($r.ExitCode)|$($r.Output)" '7|done' 'A program that writes much to its error output'
  }

  # --- Usage --------------------------------------------------------------------------------------------------------
  # --- -Fetch (#0650; D244 B5) --------------------------------------------------------------------------------------
  $installerName = "tailscale-setup-$pin-amd64.msi"
  $fetchedWords = "The installer of Tailscale $pin was fetched, for -Install to take."
  # A host with no Tailscale, as T-INSTALL-FIRST has it.
  $bare = @{ version = ''; status = 'missing'; startType = 'missing'; policies = @{} }
  $taken = "$stop|$msiexec|set shortcut gone|$start"
  $fetchedNot = "$stop|$download|$msiexec|set shortcut gone|$start"
  # The waits of one file that stays held: nine of 3 seconds between ten tries.
  $triedAgain = (@('wait 3') * 9) -join '|'

  function Set-WtTail($Case, [hashtable]$Change) {
    $s = Read-WtTail $Case
    foreach ($k in $Change.Keys) { $s[$k] = $Change[$k] }
    Write-WtText -TestHome $testHome -Path $Case.State -Text ($s | ConvertTo-Json -Depth 8)
  }
  # The names of what is in the fetch's folder, joined; '' when it is empty or not there.
  function Get-WtFetchNames($Case) { return (@(Get-WtNames -Path (Read-WtTail $Case).fetch) -join ',') }
  # A file as an earlier fetch could leave it, in the fetch's folder.
  function Set-WtLeft($Case, [string]$Name, [string]$Text) { Write-WtText -TestHome $testHome -Path (Join-Path (Read-WtTail $Case).fetch $Name) -Text $Text }
  function Open-WtTailLock($Case, [string]$Name) { return [IO.File]::Open((Join-Path $Case.Dir ('state\' + $Name)), 'OpenOrCreate', 'ReadWrite', 'None') }
  function New-WtFetched([hashtable]$Change = $bare) {
    $c = New-WtTail $Change
    Assert-WtSaid (Invoke-WtTail $c '-Fetch') 0 $fetchedWords $download
    Assert-WtEqual (Get-WtFetchNames $c) $installerName 'What is in the fetch''s folder'
    return $c
  }
  # An install that succeeds, with what it did, and after it nothing left of the fetch or the download.
  function Assert-WtTailInstalled($Case, [string]$Log) {
    Assert-WtSaid (Invoke-WtTail $Case '-Install') 0 "$works$viewerDone" $Log
    Assert-Wt (-not (Test-Path -LiteralPath (Read-WtTail $Case).fetch)) 'The fetch''s folder MUST be gone after an install'
    Assert-WtEqual (@(Get-WtNames -Path (Read-WtTail $Case).folder) -join ',') '' 'What is left of the download'
  }
  # The same run as Invoke-WtTail, started and not waited for.
  function Start-WtTail($Case, [string]$Form) {
    Write-WtText -TestHome $testHome -Path $Case.Log -Text ''
    $psi = [Diagnostics.ProcessStartInfo]::new($script:WtPwsh)
    foreach ($a in @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $scriptPath, $Form)) { $psi.ArgumentList.Add($a) }
    $override = @{ POWERSHELL_TELEMETRY_OPTOUT = '1'; AGENTSPACE_TAILSCALE_STANDIN = $standIn; WT_STATE = $Case.State; WT_LOG = $Case.Log; PATH = ($testHome.GuardBin + ';' + $env:PATH) }
    $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override $override
    foreach ($k in $childEnv.Keys) { if ($null -eq $childEnv[$k]) { [void]$psi.Environment.Remove($k) } else { $psi.Environment[$k] = [string]$childEnv[$k] } }
    $psi.WorkingDirectory = $testHome.UserProfile
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.RedirectStandardInput = $true
    $p = [Diagnostics.Process]::Start($psi)
    $p.StandardInput.Close()
    return [pscustomobject]@{ Process = $p; Out = $p.StandardOutput.ReadToEndAsync(); Err = $p.StandardError.ReadToEndAsync() }
  }

  Test-WtCase 'Fetch [T-FETCH] [T-PART]: On a host without Tailscale it downloads the pinned installer once, to a .part name, keeps it under its own name once checked, and stops, installs and sets nothing' {
    $c = New-WtFetched
    $s = Read-WtTail $c
    Assert-Wt ([string]::Equals($s.savedTo, (Join-Path $s.fetch ($installerName + '.part')), [StringComparison]::OrdinalIgnoreCase)) 'The download MUST go to <name>.part in the fetch''s folder'
    Assert-WtEqual (Read-WtText -Path (Join-Path $s.fetch $installerName)) $s.installer 'The installer'
    Assert-WtEqual $s.version '' 'Tailscale after it'
    Assert-WtEqual (@(Get-WtNames -Path $s.folder) -join ',') '' 'The download folder'
    # A host with another version gets the pinned one fetched too.
    [void](New-WtFetched @{ version = '1.98.2' })
  }
  Test-WtCase 'Fetch [T-FETCH-NOTHING] [T-FETCH-KEY]: With no NVIDIA device, the pinned version installed, a restart still to come or an install running there is nothing to fetch, and nothing is touched' {
    $rows = @(
      @(@{ version = ''; gpu = $false }, 'There is no NVIDIA device on this host, so nothing was fetched.'),
      @(@{ keyFile = 'left' }, "Tailscale $pin is installed, so nothing was fetched."),
      @(@{ version = ''; note = $true }, 'A restart is still needed, which an install in this boot asked for, so nothing was fetched.'))
    foreach ($row in $rows) {
      $c = New-WtTail $row[0]
      Assert-WtSaid (Invoke-WtTail $c '-Fetch') 0 $row[1] ''
      Assert-WtEqual (Get-WtFetchNames $c) '' 'What is in the fetch''s folder'
    }
    $c = New-WtTail @{ keyFile = 'left' }
    Assert-WtSaid (Invoke-WtTail $c '-Fetch') 0 "Tailscale $pin is installed, so nothing was fetched." ''
    Assert-WtEqual (Read-WtTail $c).keyFile 'left' 'A join''s key file is not a fetch''s to delete'
    $c = New-WtTail $bare
    $held = Open-WtTailLock $c 'tailscale-install.lock'
    try { Assert-WtSaid (Invoke-WtTail $c '-Fetch') 0 'An install of Tailscale is running on this host, so nothing was fetched.' '' } finally { $held.Dispose() }
  }
  Test-WtCase 'Fetch [T-FETCH-TWICE] [T-FETCH-STALE]: A whole installer is not downloaded again, and one of another hash or a .part is removed and fetched again' {
    $c = New-WtFetched
    Assert-WtSaid (Invoke-WtTail $c '-Fetch') 0 "The installer of Tailscale $pin was fetched already." ''
    foreach ($left in $installerName, "$installerName.part") {
      $c = New-WtTail $bare
      Set-WtLeft $c $left 'Another file.'
      Assert-WtSaid (Invoke-WtTail $c '-Fetch') 0 $fetchedWords $download
      Assert-WtEqual (Get-WtFetchNames $c) $installerName 'What is in the fetch''s folder'
      Assert-WtEqual (Read-WtText -Path (Join-Path (Read-WtTail $c).fetch $installerName)) (Read-WtTail $c).installer 'The installer'
    }
  }
  Test-WtCase 'Fetch [T-FETCH-HASH] [T-FETCH-DOWNLOAD]: An installer of another hash, a download that fails or a device list that cannot be read is exit 1, in words, with nothing left that reads as whole' {
    $c = New-WtTail ($bare + @{ sha256 = ('0' * 64) })
    $r = Invoke-WtTail $c '-Fetch'
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    Assert-Wt ($r.Last -cmatch '^Tailscale was not fetched: the installer has SHA-256 [0-9a-f]{64} and not the pinned 0{64}, so nothing was installed\.$') $r.Last
    Assert-WtEqual $r.Log $download 'What was done'
    Assert-WtEqual (Get-WtFetchNames $c) '' 'What is in the fetch''s folder'
    $c = New-WtTail ($bare + @{ downloadFails = $true })
    Assert-WtSaid (Invoke-WtTail $c '-Fetch') 1 "Tailscale was not fetched: $($download.Substring(9)) could not be downloaded, with error 0x80131501." $download
    Assert-WtEqual (Get-WtFetchNames $c) '' 'What is in the fetch''s folder'
    Assert-WtSaid (Invoke-WtTail (New-WtTail ($bare + @{ listFails = $true })) '-Fetch') 1 'Tailscale was not fetched: this failed with error 0x80131501.' ''
  }
  Test-WtCase 'Fetch [T-FETCH-LOCK]: While another fetch holds the lock a second does nothing and says so, and one that cannot remove what was left downloads nothing' {
    $c = New-WtTail $bare
    Set-WtLeft $c "$installerName.part" 'half'
    $held = Open-WtTailLock $c 'tailscale-fetch.lock'
    try { Assert-WtSaid (Invoke-WtTail $c '-Fetch') 1 'Tailscale was not fetched: another fetch is running on this host, so this one did nothing.' '' } finally { $held.Dispose() }
    Assert-WtEqual (Get-WtFetchNames $c) "$installerName.part" 'What the running fetch has there MUST be left'
    $held = [IO.File]::Open((Join-Path (Read-WtTail $c).fetch "$installerName.part"), 'Open', 'Read', 'None')
    # The removal is tried ten times, with the stand-in's wait between, before anything is looked at.
    try { Assert-WtSaid (Invoke-WtTail $c '-Fetch') 1 'Tailscale was not fetched: what an earlier fetch left could not be removed.' $triedAgain } finally { $held.Dispose() }
  }

  # --- -Install with what -Fetch left --------------------------------------------------------------------------------
  Test-WtCase 'Fetched [T-TAKE]: An install takes the fetched installer and downloads nothing, on a new host and over another version, and the fetch''s folder is gone' {
    foreach ($before in @($bare, @{ version = '1.98.2' })) {
      $c = New-WtFetched $before
      # A download now would fail.
      Set-WtTail $c @{ downloadFails = $true }
      Assert-WtTailInstalled $c $taken
    }
  }
  Test-WtCase 'Fetched [T-TAKE-HASH] [T-TAKE-PART]: An installer of another hash and a .part that a fetch left are thrown away, and the install downloads for itself and succeeds' {
    foreach ($left in $installerName, "$installerName.part") {
      $c = New-WtTail $bare
      Set-WtLeft $c $left 'Another file.'
      Assert-WtTailInstalled $c $fetchedNot
    }
  }
  Test-WtCase 'Fetched [T-AFTER-FAILED]: After a fetch that failed, by its download or by a wrong hash, an install downloads for itself and succeeds' {
    foreach ($row in @(@{ downloadFails = $true }, @{ sha256 = ('0' * 64) })) {
      $c = New-WtTail $bare
      $back = @{ downloadFails = $false; sha256 = (Read-WtTail $c).sha256 }
      Set-WtTail $c $row
      Assert-WtEqual (Invoke-WtTail $c '-Fetch').ExitCode 1 'The failed fetch''s exit code'
      Set-WtTail $c $back
      Assert-WtTailInstalled $c $fetchedNot
    }
  }
  Test-WtCase 'Fetched [T-NOWAIT]: An install that would download waits while a fetch holds its lock, and then takes what it left' {
    $c = New-WtFetched
    Set-WtTail $c @{ downloadFails = $true }
    $held = Open-WtTailLock $c 'tailscale-fetch.lock'
    $run = $null
    try {
      try {
        $run = Start-WtTail $c '-Install'
        # Under the seam the wait ends after 10 seconds, counted from where the script comes to it.
        Start-Sleep -Seconds 6
        Assert-Wt (-not $run.Process.HasExited) 'The install MUST wait for the fetch'
        Assert-WtEqual (@(Get-WtLines -Text (Read-WtText -Path $c.Log)) -join '|') '' 'What the install did while the fetch runs'
      } finally {
        $held.Dispose()
      }
      Assert-Wt ($run.Process.WaitForExit(60000)) 'The install MUST end once the fetch has'
    } finally {
      # The process this case started, alone.
      if ($null -ne $run -and -not $run.Process.WaitForExit(30000)) { $run.Process.Kill($true) }
    }
    Assert-WtEqual (@(Get-WtLines -Text $run.Out.Result)[-1]) "$works$viewerDone" 'The install''s last line'
    Assert-WtEqual $run.Process.ExitCode 0 'The install''s exit code'
    Assert-WtEqual (@(Get-WtLines -Text (Read-WtText -Path $c.Log)) -join '|') $taken 'What was done'
  }
  Test-WtCase 'Fetched [T-WAIT-END]: A fetch that does not end in the wait is left to itself: the install downloads for itself, succeeds and leaves the fetch''s folder' {
    $c = New-WtFetched
    Set-WtTail $c @{ fetchWait = 1 }
    $held = Open-WtTailLock $c 'tailscale-fetch.lock'
    try { Assert-WtSaid (Invoke-WtTail $c '-Install') 0 "$works$viewerDone" $fetchedNot } finally { $held.Dispose() }
    Assert-WtEqual (Get-WtFetchNames $c) $installerName 'The fetch''s folder MUST be left while a fetch holds the lock'
    Assert-Wt ($scriptCode -cmatch '(?m)^\$fetchWaitSeconds = 300\r?$') 'On a host the wait MUST be 300 seconds'
  }
  Test-WtCase 'Fetched [T-MOVE]: When the fetched installer cannot be moved, the install downloads for itself and succeeds, and warns that the fetch''s folder stays' {
    $c = New-WtFetched
    # Held for reading alone: no rename and no delete of it goes through.
    $held = [IO.File]::Open((Join-Path (Read-WtTail $c).fetch $installerName), 'Open', 'Read', 'Read')
    try { $r = Invoke-WtTail $c '-Install' } finally { $held.Dispose() }
    Assert-Wt ($r.ExitCode -eq 0 -and $r.Last -ceq "$works$viewerDone") ("Exit {0}: {1}" -f $r.ExitCode, $r.Last)
    # Before DCV is stopped the move is tried ten times and then the folder's removal; at the install's end the removal
    # once more.
    Assert-WtEqual $r.Log "$triedAgain|$triedAgain|$fetchedNot|$triedAgain" 'What was done'
    Assert-Wt ($r.Stderr.Contains("agentspace-tailscale: warning: $((Read-WtTail $c).fetch) could not be removed; the next install tries again")) 'The warning of the folder that stays'
  }
  Test-WtCase 'Fetched [T-CLEAN]: An install that has nothing to do removes the fetch''s folder, and while a fetch holds the lock it leaves it' {
    $done = "Tailscale $pin is installed and its service runs; nothing was changed."
    $c = New-WtTail
    Set-WtLeft $c "$installerName.part" 'x'
    Assert-WtSaid (Invoke-WtTail $c '-Install') 0 $done ''
    Assert-Wt (-not (Test-Path -LiteralPath (Read-WtTail $c).fetch)) 'The fetch''s folder MUST be gone after an install'
    Set-WtLeft $c "$installerName.part" 'x'
    $held = Open-WtTailLock $c 'tailscale-fetch.lock'
    try { Assert-WtSaid (Invoke-WtTail $c '-Install') 0 $done '' } finally { $held.Dispose() }
    Assert-WtEqual (Get-WtFetchNames $c) "$installerName.part" 'The fetch''s folder MUST be left while a fetch holds the lock'
  }
  Test-WtCase 'Fetched [T-CHECK-FETCH]: A check answers the same whatever a fetch left or is doing' {
    $c = New-WtTail $bare
    $before = Invoke-WtTail $c '-Check'
    Assert-WtSaid (Invoke-WtTail $c '-Fetch') 0 $fetchedWords $download
    Assert-WtSaid (Invoke-WtTail $c '-Check') $before.ExitCode $before.Last ''
    $held = Open-WtTailLock $c 'tailscale-fetch.lock'
    try { Assert-WtSaid (Invoke-WtTail $c '-Check') $before.ExitCode $before.Last '' } finally { $held.Dispose() }
    Assert-WtEqual (Get-WtFetchNames $c) $installerName 'What is in the fetch''s folder'
  }
  Test-WtCase 'Install [T-ONE-INSTALL]: While another install holds its lock a second does nothing and says so' {
    $c = New-WtTail $bare
    $held = Open-WtTailLock $c 'tailscale-install.lock'
    try { Assert-WtSaid (Invoke-WtTail $c '-Install') 1 'Tailscale was not set up: another install of it is running on this host, so this one did nothing.' '' } finally { $held.Dispose() }
  }

  Test-WtCase 'Install [T-ONE-INSTALL-KEY]: A second install beside a running one leaves the key''s file of the join that may be running where it is' {
    $c = New-WtTail ($bare + @{ keyFile = 'left' })
    $held = Open-WtTailLock $c 'tailscale-install.lock'
    try { Assert-WtSaid (Invoke-WtTail $c '-Install') 1 'Tailscale was not set up: another install of it is running on this host, so this one did nothing.' '' } finally { $held.Dispose() }
    Assert-WtEqual (Read-WtTail $c).keyFile 'left' 'The key''s file'
  }

  # --- Windows Installer busy (#0650, P3) ----------------------------------------------------------------------------
  Test-WtCase 'Busy [T-BUSY-AGAIN]: An msiexec that exits 1618 is started again after 3 seconds, the installer still there, until it is not busy' {
    $c = New-WtTail ($bare + @{ msiexecs = @(1618, 1618, 0); busyWait = 30 })
    Assert-WtSaid (Invoke-WtTail $c '-Install') 0 "$works$viewerDone" "$stop|$download|$msiexec|wait 3|$msiexec|wait 3|$msiexec|set shortcut gone|$start"
  }
  Test-WtCase 'Busy [T-BUSY-END]: A Windows Installer that stays busy past the wait is a failure that says how long, with DCV started' {
    $c = New-WtTail ($bare + @{ msiexec = 1618; busyWait = 2; waitMs = 500 })
    $r = Invoke-WtTail $c '-Install'
    Assert-WtSaid $r 1 "Tailscale was not installed: msiexec exited 1618: another installation kept Windows Installer busy for 2 seconds.$viewerDone"
    $again = [regex]::Escape("|wait 3|$msiexec")
    Assert-Wt ($r.Log -cmatch ('^' + [regex]::Escape("$stop|$download|$msiexec") + "($again)+" + [regex]::Escape("|$start") + '$')) ('What was done: ' + $r.Log)
    Assert-Wt ($scriptCode -cmatch '\$busyWaitSeconds\s*=\s*300\b') 'On a host the wait MUST be 300 seconds'
  }

  Test-WtCase 'Usage [T-USAGE]: No form, two, a name without -Join, -Join without one, -KeyStdin without -Join, or anything more is exit 2 with the usage line' {
    $c = New-WtTail @{ states = @($out); ups = @($waiting) }
    foreach ($forms in @('-Name', 'x'), @('-Check', '-Install'), @('-Check', '-Name', 'x'), @('-Join'), @('-Check', '-Other'), @('-Join', '-Name', 'x', 'y'), @('-KeyStdin'), @('-Check', '-KeyStdin'), @('-Join', '-KeyStdin'), @('-Join', '-Name', 'x', '-KeyStdin', 'y'), @('-Fetch', '-Install'), @('-Fetch', '-Name', 'x'), @('-Fetch', '-KeyStdin')) {
      $r = Invoke-WtTail $c $forms
      Assert-WtEqual "$($r.ExitCode)|$($r.Stdout)|$($r.Stderr.Trim())|$($r.Log)" '2||Usage: agentspace-tailscale.ps1 -Check | -Install | -Fetch | -Address | -Join -Name <name> [-KeyStdin]|' ($forms -join ' ')
    }
  }

  Test-WtCase 'Seam [T-TRIP]: No run started a tailscale or an msiexec by its bare name, and nothing was written outside the throwaway home' {
    Assert-Wt (-not (Test-Path -LiteralPath $tripped)) 'A run started one of them'
    Assert-WtRealMarkUnchanged -Before $realBefore
  }
} finally {
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
