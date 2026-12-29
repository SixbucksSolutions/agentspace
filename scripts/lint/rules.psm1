#Requires -Version 7
# Our own rules for PSScriptAnalyzer (#0667, D250). Process tool, not product. RFC 2119 keywords; the capitals are load-bearing.
#
# PSScriptAnalyzerSettings.psd1 names this file. The linter calls the one exported function once for each file. The rules:
#   AgentspaceUnreadParameter   A function's parameter that nothing in it reads, nested blocks included. A function that uses
#                               $PSBoundParameters or $MyInvocation is passed over.
#   AgentspaceStringNeverNull   A [string] parameter compared with $null in its own scope. It is '' and never $null.
#   AgentspaceSilencedRead      In a script of box/windows, not its tests: a command with -ErrorAction SilentlyContinue or
#                               Ignore whose result is used. It MUST have its reason in a comment on its lines or right above
#                               it, or tell a failure from "none" with -ErrorVariable or with $? in the next statement.
#                               An editor gives the linter no file name, so this rule is silent there.
#   AgentspaceExemptionReason   An exemption without its Justification.
# A variable that nothing sets needs more than one file, so scripts/lint-powershell.py looks for it (AgentspaceUnsetVariable).

using namespace System.Management.Automation.Language

function New-Find([string]$Rule, $Extent, [string]$Message) {
  [Microsoft.Windows.PowerShell.ScriptAnalyzer.Generic.DiagnosticRecord]@{
    RuleName = $Rule; Severity = 'Warning'; Extent = $Extent; Message = $Message
  }
}

function Get-PlainName($Variable) { $Variable.VariablePath.UserPath -replace '^(script|global|local|private|using):', '' }

# The parameters of a function or a script block, in either way of writing them.
function Get-ParameterOf($Block) {
  if ($Block.ParamBlock) { $Block.ParamBlock.Parameters }
  if ($Block.Parent -is [FunctionDefinitionAst] -and $Block.Parent.Parameters) { $Block.Parent.Parameters }
}

function Find-UnreadParameter($Function) {
  $parameters = @(Get-ParameterOf $Function.Body)
  if (-not $parameters) { return }
  $names = @($parameters | ForEach-Object { $_.Name })
  $read = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
  foreach ($variable in $Function.FindAll({ $args[0] -is [VariableExpressionAst] }, $true)) {
    if ($variable -notin $names) { [void]$read.Add((Get-PlainName $variable)) }
  }
  if ($read.Contains('PSBoundParameters') -or $read.Contains('MyInvocation')) { return }
  foreach ($name in $names) {
    if ($read.Contains((Get-PlainName $name))) { continue }
    New-Find 'AgentspaceUnreadParameter' $name.Extent "Nothing in $($Function.Name) reads its parameter $($name.Extent.Text)"
  }
}

function Find-StringNeverNull($Comparison) {
  if ("$($Comparison.Operator)" -notin 'Ieq', 'Ine', 'Ceq', 'Cne') { return }
  $sides = @($Comparison.Left, $Comparison.Right | Where-Object { $_ -is [VariableExpressionAst] })
  if ($sides.Count -ne 2) { return }
  $other = @($sides | Where-Object { (Get-PlainName $_) -ne 'null' })
  if ($other.Count -ne 1) { return }
  $block = $Comparison.Parent
  while ($block -isnot [ScriptBlockAst]) { $block = $block.Parent }
  $name = Get-PlainName $other[0]
  if (-not (Get-ParameterOf $block | Where-Object { $_.StaticType -eq [string] -and (Get-PlainName $_.Name) -eq $name })) { return }
  New-Find 'AgentspaceStringNeverNull' $Comparison.Extent "`$$name is a [string] parameter, so it is '' and never `$null"
}

# What is done with a command's result, or nothing when it is thrown away.
function Get-UseOfResult($Command) {
  $pipeline = $Command.Parent
  if ($pipeline -isnot [PipelineAst]) { return 'used' }
  $elements = $pipeline.PipelineElements
  $last = $elements[$elements.Count - 1]
  if ($last -is [CommandAst] -and $last.GetCommandName() -eq 'Out-Null') { return }
  if ($last.Redirections | Where-Object { $_ -is [FileRedirectionAst] -and "$($_.FromStream)" -in 'Output', 'All' -and $_.Location.Extent.Text -eq '$null' }) { return }
  $place = $elements.IndexOf($Command)
  if ($place -lt $elements.Count - 1) {
    $next = $elements[$place + 1]
    return "piped on to $(if ($next -is [CommandAst]) { $next.GetCommandName() } else { 'an expression' })"
  }
  $here = $pipeline.Parent
  $words = @()
  while ($here) {
    if ($here -is [AssignmentStatementAst]) {
      if ($here.Left.Extent.Text -eq '$null') { return }
      return (@($words) + "kept in $($here.Left.Extent.Text)") -join ' and '
    }
    if ($here -is [ConvertExpressionAst] -and $here.Type.TypeName.Name -eq 'void') { return }
    if ($here -is [MemberExpressionAst]) { $words += "read for its $($here.Member.Extent.Text)" }
    elseif ($here -is [BinaryExpressionAst]) { $words += 'compared' }
    elseif ($here -is [IfStatementAst] -or $here -is [LoopStatementAst]) { return (@($words) + 'asked in a condition or a loop') -join ' and ' }
    elseif ($here -is [ReturnStatementAst]) { return (@($words) + 'given back') -join ' and ' }
    elseif ($here -is [StatementBlockAst] -or $here -is [NamedBlockAst]) {
      if ($here.Parent -isnot [SubExpressionAst] -and $here.Parent -isnot [ArrayExpressionAst]) { break }
    }
    $here = $here.Parent
  }
  if ($words) { return $words -join ' and ' }
  # A statement of its own. What only acts, such as Remove-Item, says nothing. What reads gives its result to the caller.
  if ("$($Command.GetCommandName())" -match '^(Get|Test|Find|Select|Resolve|Import|Read|Receive|Measure|Compare|ConvertFrom|ConvertTo)-') { 'given back' }
}

function Find-SilencedRead($Command, $Comments) {
  $silent = $false
  $words = $Command.CommandElements
  for ($i = 1; $i -lt $words.Count; $i++) {
    if ($words[$i] -isnot [CommandParameterAst]) { continue }
    if ($words[$i].ParameterName -match '^(EV|ErrorV\w*)$') { return }
    if ($words[$i].ParameterName -notmatch '^(EA|ErrorA\w*)$') { continue }
    $value = $words[$i].Argument ?? ($i + 1 -lt $words.Count ? $words[$i + 1] : $null)
    $silent = $value -and $value.Extent.Text.Trim("'", '"') -in 'SilentlyContinue', 'Ignore', '0', '4'
  }
  if (-not $silent) { return }
  $use = Get-UseOfResult $Command
  if (-not $use) { return }
  $statement = $Command
  while ($statement.Parent -and $statement.Parent -isnot [StatementBlockAst] -and $statement.Parent -isnot [NamedBlockAst]) { $statement = $statement.Parent }
  $after = @($statement.Parent.Statements)
  $place = $after.IndexOf($statement)
  if ($place -ge 0 -and $place + 1 -lt $after.Count -and $after[$place + 1].Find({ $args[0] -is [VariableExpressionAst] -and $args[0].VariablePath.UserPath -eq '?' }, $true)) { return }
  $first = $Command.Extent.StartLineNumber
  foreach ($comment in $Comments) {
    $start = $comment.Extent.StartLineNumber
    $end = $comment.Extent.EndLineNumber
    if ($start -ge $first -and $start -le $Command.Extent.EndLineNumber) { return }
    # A comment behind the code of the line above says something of that line.
    $alone = -not $comment.Extent.StartScriptPosition.Line.Substring(0, $comment.Extent.StartColumnNumber - 1).Trim()
    if ($alone -and ($end -eq $first - 1 -or $end -eq $statement.Extent.StartLineNumber - 1)) { return }
  }
  New-Find 'AgentspaceSilencedRead' $Command.Extent ("$($Command.GetCommandName()) is silenced, and its result is ${use}: what does the script believe when this fails? " +
    'Say in a comment beside it why that is right, or tell a failure from "none"')
}

function Find-ExemptionReason($Attribute) {
  if ($Attribute.TypeName.Name -notmatch '(^|\.)SuppressMessage(Attribute)?$') { return }
  $reason = $Attribute.NamedArguments | Where-Object { $_.ArgumentName -eq 'Justification' }
  if ($reason -and $reason.Argument -is [StringConstantExpressionAst] -and $reason.Argument.Value.Trim()) { return }
  New-Find 'AgentspaceExemptionReason' $Attribute.Extent 'An exemption MUST say why, in its Justification'
}

function Measure-AgentspaceRule {
  <#
  .SYNOPSIS
  Runs our own rules over one file.
  .DESCRIPTION
  It takes the tokens, since the linter gives a rule those once for each file, and a syntax tree once for each of its blocks.
  .PARAMETER TestToken
  Every token of the file, its comments among them.
  #>
  [CmdletBinding()]
  [OutputType([Microsoft.Windows.PowerShell.ScriptAnalyzer.Generic.DiagnosticRecord[]])]
  param([Parameter(Mandatory)][ValidateNotNullOrEmpty()][Token[]]$TestToken)
  $file = $TestToken[0].Extent.File
  $tokens = $errors = $null
  $tree = [Parser]::ParseInput($TestToken[0].Extent.StartScriptPosition.GetFullScript(), $file, [ref]$tokens, [ref]$errors)
  $comments = @($tokens | Where-Object { $_.Kind -eq 'Comment' })
  $ofHost = "$file" -match '[\\/]box[\\/]windows[\\/][^\\/]+$'
  foreach ($node in $tree.FindAll({ $true }, $true)) {
    # A method of a class is a function to the parser, and its parameters are the caller's to read.
    if ($node -is [FunctionDefinitionAst]) { if ($node.Parent -isnot [FunctionMemberAst]) { Find-UnreadParameter $node } }
    elseif ($node -is [BinaryExpressionAst]) { Find-StringNeverNull $node }
    elseif ($node -is [AttributeAst]) { Find-ExemptionReason $node }
    elseif ($ofHost -and $node -is [CommandAst]) { Find-SilencedRead $node $comments }
  }
}

Export-ModuleMember -Function Measure-AgentspaceRule
