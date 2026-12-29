#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# The fake credential of the operator's checks (E1.18-T01-S02, #0630, carrying #0600). The token push reads
# localswim's bot.json, whose token is a user-scope DPAPI blob (CryptProtectData) written as hex, so a check
# that makes a fake one needs a Windows user who can encrypt for itself. A user that cannot gets one SKIPPED
# line that says so and what to do, and not a failure with no word of why.
#
# This file defines functions only. It needs the harness (conformance/lease-cli/harness.ps1) loaded before
# Get-ConformanceProtectedHex is called, for Write-ConformanceResult and Exit-ConformanceRun. A file that
# fakes a credential in conformance/operator/ MUST make its hex with Get-ConformanceProtectedHex.
# conformance/operator/test-cannot-encrypt.ps1 checks this file and its callers.

# True when an exception, or one that it wraps, is a CryptographicException.
function Test-ConformanceCryptographicError([AllowNull()][Exception]$Exception) {
  for ($e = $Exception; $null -ne $e; $e = $e.InnerException) {
    if ($e -is [System.Security.Cryptography.CryptographicException]) { return $true }
  }
  return $false
}

# The DPAPI hex of a fake credential's token, as ConvertFrom-SecureString gives it. When this user cannot
# encrypt, it writes one SKIPPED line and ends the run through Exit-ConformanceRun: exit 2, or 1 when an
# earlier result failed. `exit` runs the callers' `finally` blocks, so a throwaway home is still removed. The
# line never holds the error's own text. Any other error goes on as it was.
function Get-ConformanceProtectedHex {
  [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSAvoidUsingConvertToSecureStringWithPlainText', '', Justification = 'The token is made up, and a fake of what localswim stores.')]
  param([Parameter(Mandatory)][string]$Plain)
  try {
    return ConvertFrom-SecureString -SecureString (ConvertTo-SecureString -String $Plain -AsPlainText -Force)
  } catch {
    if (-not (Test-ConformanceCryptographicError $_.Exception)) { throw }
    Write-ConformanceResult -Name 'conformance.md#the-harness: This Windows user can encrypt for itself, so a fake credential can be made' -Status SKIPPED -Reason 'This Windows user cannot encrypt for itself (CryptProtectData), so no fake credential could be made and the checks of this file from here on did not run. Run the file as a Windows user who has signed in with a password, such as the test user of a Windows test host (D238 T2)'
    Exit-ConformanceRun
  }
}
