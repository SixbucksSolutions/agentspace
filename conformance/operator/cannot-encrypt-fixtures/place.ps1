#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A fixture of conformance/operator/test-cannot-encrypt.ps1 (E1.18-T01-S02, #0630; #0600). It is never a case
# file: its name does not start with test-, so no sweep or runner takes it for one. It loads the common file of
# one place that makes a fake credential, puts in the place of ConvertFrom-SecureString a function that throws
# as -Encrypt says, and calls the place inside a `try` whose `finally` removes the case's folder, as the place's
# callers remove their throwaway home. It starts no program.
#
# -Encrypt: cryptographic (the error Windows gives a user that cannot encrypt), wrapped (the same as an inner
# exception), other (an error of another kind) or none (the real ConvertFrom-SecureString).
# -Folder MUST be a folder named agentspace-conformance-<something> directly under $env:TEMP.
param(
  [Parameter(Mandatory)][ValidateSet('host-fixture', 'push-fixture', 'fake-localswim')][string]$Place,
  [Parameter(Mandatory)][ValidateSet('cryptographic', 'wrapped', 'other', 'none')][string]$Encrypt,
  [Parameter(Mandatory)][string]$Folder,
  [switch]$AfterFail
)
$ErrorActionPreference = 'Stop'
$common = @{ 'host-fixture' = 'host-commands-common.ps1'; 'push-fixture' = 'host-proxy-common.ps1'; 'fake-localswim' = 'host-provision-common.ps1' }[$Place]
. (Join-Path (Split-Path -Parent $PSScriptRoot) $common)
$ErrorActionPreference = 'Stop'

$root = Assert-ConformanceHomeRoot -Root $Folder
$userProfile = Join-Path $root 'home'
$caseHome = [pscustomobject]@{ Root = $root; UserProfile = $userProfile; SshDir = Join-Path $userProfile '.ssh' }

if (-not $IsWindows) {
  # The harness's own check splits a path on '\', so it refuses every path here. This one keeps the rule that
  # matters to this fixture: a write goes under the case's folder alone.
  function Assert-ConformancePath {
    param([Parameter(Mandatory)]$ConformanceHome, [Parameter(Mandatory)][string]$Path)
    $full = [IO.Path]::GetFullPath($Path)
    $under = [IO.Path]::GetFullPath([string]$ConformanceHome.Root) + '/'
    if (-not $full.StartsWith($under, [StringComparison]::Ordinal)) { throw 'Refusing a path that is not under the case''s folder.' }
    return $full
  }
  # Initialize-HostFixture puts this folder in a PATH that no case here uses.
  $env:SystemRoot = $root
}

if ($Encrypt -cne 'none') {
  function ConvertFrom-SecureString {
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSAvoidOverwritingBuiltInCmdlets', '', Justification = 'A stand-in on purpose: the code under test is to find it in place of the real one.')]
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('AgentspaceUnreadParameter', '', Justification = 'It takes what the real one takes, and only throws.')]
    [CmdletBinding()]
    param([securestring]$SecureString)
    # The error's text holds what MUST NOT be printed: a user name, a profile path and a token.
    $said = "A planted error for PlantedUser99 at $env:USERPROFILE with conformance-fake-token-planted"
    $cryptographic = [System.Security.Cryptography.CryptographicException]::new($said)
    if ($Encrypt -ceq 'cryptographic') {
      $PSCmdlet.ThrowTerminatingError([System.Management.Automation.ErrorRecord]::new($cryptographic, 'PlantedCannotEncrypt', 'NotSpecified', $null))
    }
    if ($Encrypt -ceq 'wrapped') { throw [InvalidOperationException]::new($said, $cryptographic) }
    throw [InvalidOperationException]::new($said)
  }
}

try {
  if ($AfterFail) { Write-ConformanceResult -Name 'fixture: An earlier check' -Status FAIL -Reason 'A planted failure' }
  try {
    switch ($Place) {
      'host-fixture' { $token = (Initialize-HostFixture -ConformanceHome $caseHome -Push).Token }
      'push-fixture' { $token = (New-HpPushFixture $caseHome).Token }
      'fake-localswim' { $token = New-HpFakeLocalswim -H $caseHome }
    }
    # The file's bytes are what they were before the helper: these four members, and the hex in lower case.
    $text = [IO.File]::ReadAllText((Join-Path $userProfile 'AppData\Local\localswim-v2\cred\bot.json'))
    $form = '\A\{"format":"localswim-credential","format_version":1,"role":"bot","token_dpapi_hex":"([0-9a-f]+)"\}\z'
    $good = $false
    if ($text -cmatch $form) {
      $back = [Net.NetworkCredential]::new('', (ConvertTo-SecureString -String $Matches[1])).Password
      $good = $back -ceq $token
    }
    Write-ConformanceResult -Name 'fixture: The hex in bot.json is lower case and decrypts to the token' -Status $(if ($good) { 'PASS' } else { 'FAIL' }) -Reason 'bot.json is not the four members with a hex that decrypts to the token'
  } catch {
    Write-ConformanceResult -Name 'fixture: The check ran to its end without an unexpected error' -Status FAIL -Reason $_.Exception.GetType().FullName
  }
} finally {
  Remove-Item -LiteralPath (Assert-ConformanceHomeRoot -Root $Folder) -Recurse -Force
}
Exit-ConformanceRun
