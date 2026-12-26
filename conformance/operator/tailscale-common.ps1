#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# What the conformance files of E1.15-T02-S08 (#0562; D208 S11, S12) share: three made-up Tailscale secrets, the search
# for them, the stored client's file, and the problems a run adds when one of the three is where it MUST NOT be
# (docs/operator.md, "Joining Tailscale by a key", "tailscale-client"; docs/state.md, "The Tailscale client"). It writes
# no result, starts no program but through the harness, and expects the harness to be dot-sourced already.
#
# **Every secret here is made up.** Each has the documented form and holds a marker that no real one has, and each is put
# together from parts, so no line of this file holds one whole. A secret MUST NOT be printed, made up or not: a problem
# names it as `client`, `token` or `key`.

$script:TsPrefix = 'tskey' + '-'
$script:TsClientId = 'kS08MADEUPid01'
$script:TsClientRest = 'S08MADEUPclientREST' + ('c' * 16)
$script:TsClient = $script:TsPrefix + 'client-' + $script:TsClientId + '-' + $script:TsClientRest
# A second client, for a store over the first.
$script:TsClientRest2 = 'S08MADEUPsecondREST' + ('d' * 16)
$script:TsClient2 = $script:TsPrefix + 'client-kS08MADEUPid02-' + $script:TsClientRest2
# Every character the access token's form allows beside letters and digits is in it.
$script:TsTokenMark = 'S08MADEUPaccessTOKEN'
$script:TsToken = 'a.b_c~d+e/f-' + $script:TsTokenMark + ('t' * 16) + '=='
$script:TsKeyMark = 'S08MADEUPkeyONE'
$script:TsKeyMark2 = 'S08MADEUPkeyTWO'
$script:TsKey = $script:TsPrefix + 'auth-k' + $script:TsKeyMark + '-' + $script:TsKeyMark2 + ('k' * 16)
# Each secret by name, whole, for a stand-in's look at its own environment.
$script:TsSecrets = [ordered]@{ client = $script:TsClient; token = $script:TsToken; key = $script:TsKey }
# What is searched for by name: the part of each that no other text has, so that a piece of a secret is found too.
$script:TsMarks = [ordered]@{ client = @($script:TsClientRest, $script:TsClientRest2); token = @($script:TsTokenMark); key = @($script:TsKeyMark, $script:TsKeyMark2) }

# ---- The search -----------------------------------------------------------------------------------------------------
# The needles of one mark: its UTF-8 and its UTF-16LE bytes, the hex of each in either case, and its base64, whose three
# phases are cut to the characters that the bytes around them cannot change. Latin-1 maps a byte to a character, so a
# search of the characters is a search of the bytes.
function Get-TsNeedles([string]$Mark) {
  $latin = [Text.Encoding]::Latin1
  foreach ($bytes in @([Text.Encoding]::UTF8.GetBytes($Mark), [Text.Encoding]::Unicode.GetBytes($Mark))) {
    $latin.GetString($bytes)
    [Convert]::ToHexString($bytes)
    [Convert]::ToHexString($bytes).ToLowerInvariant()
    foreach ($phase in 0, 1, 2) {
      $shifted = [byte[]]::new($phase) + $bytes
      $text = [Convert]::ToBase64String($shifted)
      $from = @(0, 2, 3)[$phase]
      $keep = [Math]::Floor($shifted.Length * 8 / 6) - $from
      $text.Substring($from, $keep)
    }
  }
}
$script:TsNeedles = [ordered]@{}
foreach ($tsName in $script:TsMarks.Keys) { $script:TsNeedles[$tsName] = @(foreach ($tsMark in $script:TsMarks[$tsName]) { Get-TsNeedles $tsMark }) }
# The names of the secrets that some bytes hold, in the order client, token, key.
function Find-TsSecrets([AllowNull()][byte[]]$Bytes) {
  if ($null -eq $Bytes -or $Bytes.Length -eq 0) { return }
  $text = [Text.Encoding]::Latin1.GetString($Bytes)
  foreach ($name in $script:TsNeedles.Keys) {
    foreach ($needle in $script:TsNeedles[$name]) { if ($text.Contains($needle, [StringComparison]::Ordinal)) { $name; break } }
  }
}
function Find-TsSecretsInText([AllowNull()][AllowEmptyString()][string]$Text) { Find-TsSecrets ([Text.Encoding]::UTF8.GetBytes([string]$Text)) }
# A text for a failure's reason with every made-up secret, and every mark left of one, replaced by its name.
function Hide-TsSecrets([AllowNull()][AllowEmptyString()][string]$Text) {
  $t = [string]$Text
  foreach ($name in $script:TsSecrets.Keys) { $t = $t.Replace($script:TsSecrets[$name], "<$name>") }
  $t = $t.Replace($script:TsClient2, '<client>')
  foreach ($name in $script:TsMarks.Keys) { foreach ($mark in $script:TsMarks[$name]) { $t = $t.Replace($mark, "<part of $name>") } }
  $t
}
# The files below a folder that hold a secret, as `<name of the secret> in <path below the folder>`, and those that could
# not be read, which are a problem too: a file nobody searched is not one that holds nothing. -Except names files by their
# path below the folder, `/` between its parts, as wildcards.
function Find-TsFiles([string]$Root, [string[]]$Except = @()) {
  $full = [IO.Path]::GetFullPath($Root).TrimEnd('\', '/')
  foreach ($f in @(Get-ChildItem -LiteralPath $full -Recurse -File -Force)) {
    # The harness's own lock of the home, an empty file it holds open with no sharing until the home is removed.
    if ($script:ConformanceHomeLockName -and $f.Name -ceq $script:ConformanceHomeLockName) { continue }
    $below = $f.FullName.Substring($full.Length + 1).Replace('\', '/')
    if (@($Except | Where-Object { $below -like $_ }).Count -gt 0) { continue }
    $bytes = $null
    try { $bytes = [IO.File]::ReadAllBytes($f.FullName) } catch { "$below could not be read"; continue }
    foreach ($name in @(Find-TsSecrets $bytes)) { "The $name is in $below" }
  }
}

# ---- The stored client's file -----------------------------------------------------------------------------------------
function Get-TsFile($H) { Join-Path $H.UserProfile '.agentspace\tailscale-client.json' }
# Its temporary files, which MUST NOT be left.
function Get-TsTempFiles($H) { @(Get-ChildItem -LiteralPath (Join-Path $H.UserProfile '.agentspace') -Force -Name -ErrorAction SilentlyContinue | Where-Object { $_ -like 'tailscale-client.json.?*' }) }
# One run of `tailscale-client`, with the text given on its stdin.
function Invoke-TsClient($H, [hashtable]$Environment, [string]$InputText = '', [string[]]$Also = @()) {
  Invoke-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD' -ConformanceHome $H -Arguments (@('tailscale-client') + $Also) -InputJson $InputText -Environment $Environment -TimeoutSeconds 90
}
# Writes the file's text over the file that is there, in place, so that it keeps its access rules; with no file there it
# is made with the rules its folder passes down, which are not owner-only.
function Set-TsFileText($H, [string]$Text) {
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $H -Path (Get-TsFile $H)), [Text.UTF8Encoding]::new($false).GetBytes($Text))
}
# The blob of a file's text, or $null when the text is not one line in the file's form.
function Get-TsBlob([AllowNull()][AllowEmptyString()][string]$Text) {
  $m = [regex]::Match([string]$Text, '\A\{"version":0,"stored_at":"[^"]*","secret_dpapi_hex":"((?:[0-9a-f]{2})+)"\}\n\z')
  if (-not $m.Success) { return $null }
  , [Convert]::FromHexString($m.Groups[1].Value)
}
