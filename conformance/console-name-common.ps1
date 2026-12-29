#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# What a host is called in the EC2 console, for the conformance cases of both lanes (E1.15-T02-S14, #0585; E1.15-T02-S15, #0586;
# D210; docs/operator.md, "The host's name in the EC2 console"; from #0664, D248). A host's instance has two tags, set by one
# `aws ec2 create-tags` call: `Name`, which is
#   agentspace - project: <for whom> - <OS>/<arch> - <what it is for>
# and `agentspace`, which is `true`. For whom is the `for` of the newest live `ready` lease on it that has one, and with none the
# host's own project. What it is for is the label of the newest live `ready` lease on it that has one, a ticket, alone or with a
# word behind it, or a keyword, as its record holds it, and with none host-<nnn>: <nnn> is the platform's number in the project
# list's entry, from 001, as the project's stable alias has it. A host with neither a label nor a number gets the second tag
# alone, whatever its `for`. With no live `ready` lease on the host at all, the newest live `pending` one's `for` and label are
# used in the same way. Which lease's `for` and label they are, is the caller's to say: nothing here reads a lease.
#
# - **Every case that compares the call or the name MUST take what it expects from here**, and MUST NOT write the form itself, so
#   that the form is written once in the suite, and never taken from the program under test.
# - The functions are pure: they read no file and no variable of the environment, and each answers with text.
# - It is dot-sourced by the harness's callers that need it, and needs nothing itself.
# - Every name here has the prefix Cn.

# The name's middle part, by the host's platform.
$script:CnPlatform = [ordered]@{ 'linux/arm64' = 'Linux/arm64'; 'linux/amd64' = 'Linux/amd64'; 'windows/amd64' = 'Win/amd64' }

# The tag `Name` of a host. -Label is the label it is named by, in its normal form, and with none -Number is the platform's place in
# the project list's entry, from 1. A label wins over a number, and one of the two MUST be given. -For is for whom the host is,
# which stands in place of -Project; with none the project is named.
function Get-CnName {
  param([Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Platform, [ValidateRange(0, 999)][int]$Number = 0, [AllowEmptyString()][string]$Label = '', [AllowEmptyString()][string]$For = '')
  if (-not $script:CnPlatform.Contains($Platform)) { throw "There is no host platform '$Platform'." }
  if (-not $Label -and $Number -eq 0) { throw 'A host with neither a label nor a number has no name.' }
  $last = if ($Label) { $Label } else { "host-$($Number.ToString('000'))" }
  $whom = if ($For) { $For } else { $Project }
  "agentspace - project: $whom - $($script:CnPlatform[$Platform]) - $last"
}

# The arguments of the one call, from `ec2` on, each whole. -Number 0 with no -Label is a host with neither, which gets no `Name`,
# with a -For or without.
function Get-CnCallArguments {
  param([Parameter(Mandatory)][string]$InstanceId, [Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Platform, [ValidateRange(0, 999)][int]$Number = 0, [AllowEmptyString()][string]$Label = '', [AllowEmptyString()][string]$For = '', [string]$Region = 'us-east-2')
  $list = @('ec2', 'create-tags', '--region', $Region, '--output', 'json', '--resources', $InstanceId, '--tags')
  if ($Label -or $Number -gt 0) { $list += "Key=Name,Value=$(Get-CnName -Project $Project -Platform $Platform -Number $Number -Label $Label -For $For)" }
  $list += 'Key=agentspace,Value=true'
  return , $list
}

# The call in one line, as the harness reads a stand-in's record (Get-ConformanceAwsStandInCalls): an argument that holds a space
# is in double quotes, and every other is bare.
function Get-CnCallLine {
  param([Parameter(Mandatory)][string]$InstanceId, [Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Platform, [ValidateRange(0, 999)][int]$Number = 0, [AllowEmptyString()][string]$Label = '', [AllowEmptyString()][string]$For = '', [string]$Region = 'us-east-2')
  $list = Get-CnCallArguments -InstanceId $InstanceId -Project $Project -Platform $Platform -Number $Number -Label $Label -For $For -Region $Region
  (@($list | ForEach-Object { if ($_.Contains(' ')) { "`"$_`"" } else { $_ } }) -join ' ')
}

# Why a host was not named, by a short word: what the lease CLI says, which names no backend (lease-api.md, "Messages"), and what
# the operator says, on stderr and in a run's log (operator.md, "The host's name in the EC2 console").
$script:CnWhy = [ordered]@{
  'not-known'   = @{ Cli = 'the host is not known'; Operator = 'the instance is not known' }
  'not-started' = @{ Cli = 'the program that sets it could not be started'; Operator = 'the AWS CLI could not be started' }
  'no-answer'   = @{ Cli = 'there was no answer within 10 seconds'; Operator = 'there was no answer within 10 seconds' }
  'expired'     = @{ Cli = 'the sign-in has expired'; Operator = 'the AWS sign-in has expired' }
  'refused'     = @{ Cli = 'the call that sets it was refused'; Operator = 'AWS refused the call' }
}

# The lease CLI's one warning line for a `create` that is `ready` and whose host was not named, with its line feed.
function Get-CnCreateWarning {
  param([Parameter(Mandatory)][string]$Why)
  if (-not $script:CnWhy.Contains($Why)) { throw "There is no reason '$Why'." }
  "agentspace lease create: warning: The lease is ready, but its host's name in the console could not be set: $($script:CnWhy[$Why].Cli). The next lease made ready on that host sets it.`n"
}

# The operator's one warning line, without a line ending. -HostName is the host as the operator's messages name it: its project on
# linux/arm64, and <project>.<os>-<arch> on every other platform.
function Get-CnOperatorWarning {
  param([Parameter(Mandatory)][string]$HostName, [Parameter(Mandatory)][string]$Why)
  if (-not $script:CnWhy.Contains($Why)) { throw "There is no reason '$Why'." }
  "agentspace: The name of the host of '$HostName' in the EC2 console could not be set: $($script:CnWhy[$Why].Operator); its next deploy or ready lease sets it."
}

# The line of a run's log for a host that was not named, without its time.
function Get-CnLogLine {
  param([Parameter(Mandatory)][string]$Why)
  if (-not $script:CnWhy.Contains($Why)) { throw "There is no reason '$Why'." }
  "name failed reason=$($script:CnWhy[$Why].Operator)"
}
