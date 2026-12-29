#Requires -Version 7
# One process of scripts/lint-powershell.py (#0667). Process tool, not product. RFC 2119 keywords; the capitals are load-bearing.
#
# It reads one line of JSON for each file, { path, name, old, lint }, and answers each with one line of JSON:
#   finds   What the linter found: line, rule, message. Empty when `lint` is false, which asks for the names alone.
#   crash   Why the linter gave no whole answer, or nothing.
#   names   For the search for a variable that nothing sets: those that the file sets, those that it uses, the scripts that it
#           dot-sources, those that it takes a piece of, as in `. ([scriptblock]::Create((Get-Piece 'install.ps1')))`, and its
#           exemptions from that rule.
# Its first line says that it is ready, once the linter has found what a text of its own breaks. Everything it writes is ASCII, so that no console's code page can change it.
using namespace System.Management.Automation.Language
param([string]$Module, [string]$Settings, [string]$OldSettings, [string]$Rules)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

function Write-Answer($Value) {
  [Console]::Out.WriteLine((ConvertTo-Json -InputObject $Value -Compress -Depth 6 -EscapeHandling EscapeNonAscii))
  [Console]::Out.Flush()
}

# The settings for a file: this repository's, and over them those for Windows PowerShell 5.1.
function Get-Setting([bool]$Old) {
  $all = Import-PowerShellDataFile -LiteralPath $Settings
  $all.CustomRulePath = @($Rules)
  if ($Old) {
    $over = Import-PowerShellDataFile -LiteralPath $OldSettings
    foreach ($rule in $over.Rules.Keys) { $all.Rules[$rule] = $over.Rules[$rule] }
  }
  $all
}

function Get-PlainName([string]$Name) { $Name -replace '^(script|global|local|private|using):', '' }

# The .ps1 names in a piece of the file, and in what is given to the variables that it uses.
function Get-ScriptName($Node, $Given, [int]$Deep) {
  foreach ($part in $Node.FindAll({ $true }, $true)) {
    if ($part -is [StringConstantExpressionAst] -or $part -is [ExpandableStringExpressionAst]) {
      if ($part.Value -match '\.ps1$') { $part.Value }
    } elseif ($part -is [VariableExpressionAst] -and $Deep -lt 4) {
      foreach ($value in $Given[(Get-PlainName $part.VariablePath.UserPath)]) { Get-ScriptName $value $Given ($Deep + 1) }
    }
  }
}

function Get-NameOf([string]$File) {
  $tokens = $errors = $null
  $tree = [Parser]::ParseFile($File, [ref]$tokens, [ref]$errors)
  $set = [Collections.Generic.HashSet[string]]::new()
  $given = @{}
  $used = [Collections.Generic.List[object]]::new()
  $dots = [Collections.Generic.List[object]]::new()
  $exempt = [Collections.Generic.List[object]]::new()
  foreach ($node in $tree.FindAll({ $true }, $true)) {
    $target = $value = $null
    if ($node -is [VariableExpressionAst]) {
      if ($node.VariablePath.IsVariable) { $used.Add(@($node.Extent.StartLineNumber, (Get-PlainName $node.VariablePath.UserPath))) }
    } elseif ($node -is [AssignmentStatementAst]) {
      $target = $node.Left
      $value = $node.Right
    } elseif ($node -is [ParameterAst]) {
      $target = $node.Name
      $value = $node.DefaultValue
    } elseif ($node -is [ForEachStatementAst]) {
      $target = $node.Variable
      $value = $node.Condition
    } elseif ($node -is [DataStatementAst]) {
      if ($node.Variable) { [void]$set.Add($node.Variable.ToLowerInvariant()) }
    } elseif ($node -is [ConvertExpressionAst]) {
      if ($node.Type.TypeName.Name -eq 'ref') { $target = $node.Child }
    } elseif ($node -is [AttributeAst]) {
      if ($node.TypeName.Name -notmatch '(^|\.)SuppressMessage(Attribute)?$') { continue }
      if ($node.PositionalArguments[0].Value -ne 'AgentspaceUnsetVariable') { continue }
      $block = $node.Parent
      while ($block -isnot [ScriptBlockAst]) { $block = $block.Parent }
      $exempt.Add(@($block.Extent.StartLineNumber, $block.Extent.EndLineNumber))
    } elseif ($node -is [CommandAst]) {
      if ($node.InvocationOperator -eq 'Dot') { $dots.Add($node) }
      $words = $node.CommandElements
      $setter = $node.GetCommandName() -in 'Set-Variable', 'New-Variable'
      for ($i = 1; $i -lt $words.Count; $i++) {
        # `-ErrorVariable x` and its like, and the name that Set-Variable takes.
        $named = $null
        if ($setter -and $i -eq 1 -and $words[1] -isnot [CommandParameterAst]) { $named = $words[1] }
        if ($words[$i] -is [CommandParameterAst]) {
          $option = $words[$i].ParameterName
          if ($option -match 'Variable$' -or $option -in 'OV', 'EV', 'WV', 'IV', 'PV' -or ($setter -and $option -eq 'Name')) {
            $named = $words[$i].Argument
            if (-not $named -and $i + 1 -lt $words.Count) { $named = $words[$i + 1] }
          }
        }
        if ($named) { [void]$set.Add($named.Extent.Text.Trim("'", '"').TrimStart('+').ToLowerInvariant()) }
      }
    }
    if (-not $target) { continue }
    foreach ($variable in $target.FindAll({ $args[0] -is [VariableExpressionAst] }, $true)) {
      # In `$table[$key] = 1` nothing is given to either name.
      $holder = $variable.Parent
      while ($holder -ne $node -and $holder -isnot [IndexExpressionAst] -and $holder -isnot [MemberExpressionAst]) { $holder = $holder.Parent }
      if ($holder -ne $node) { continue }
      $name = Get-PlainName $variable.VariablePath.UserPath
      [void]$set.Add($name.ToLowerInvariant())
      if ($value) { $given[$name] = @(@($given[$name]) + $value | Where-Object { $_ }) }
    }
  }
  $made = { $args[0] -is [InvokeMemberExpressionAst] -and "$($args[0].Member)" -eq 'Create' }
  $whole = @($dots | Where-Object { -not $_.CommandElements[0].Find($made, $true) })
  $piece = @($dots | Where-Object { $_.CommandElements[0].Find($made, $true) })
  @{
    set = @($set)
    used = $used
    dots = @($whole | ForEach-Object { Get-ScriptName $_.CommandElements[0] $given 0 } | Select-Object -Unique)
    takes = @($piece | ForEach-Object { Get-ScriptName $_.CommandElements[0] $given 0 } | Select-Object -Unique)
    exempt = $exempt
  }
}

Import-Module $Module
$setting = @{ $false = Get-Setting $false; $true = Get-Setting $true }
# A module of rules that does not load is no error to the linter, which then goes on without it and finds nothing.
$known = "function Get-Known(`$Unread) { gci }"
$said = @((Invoke-ScriptAnalyzer -ScriptDefinition $known -Settings $setting[$false] -ErrorAction SilentlyContinue).RuleName)
foreach ($rule in 'AgentspaceUnreadParameter', 'PSAvoidUsingCmdletAliases') {
  if ($rule -notin $said) {
    [Console]::Out.WriteLine("$rule did not find what a text of the check's own breaks")
    exit 1
  }
}
Write-Answer @{ ready = $true }
while ($null -ne ($line = [Console]::In.ReadLine())) {
  $asked = ConvertFrom-Json -InputObject $line
  $answer = @{ name = $asked.name; finds = @(); crash = ''; names = $null }
  try {
    if ($asked.lint) {
      # -Path is a pattern, and one that matches nothing is no error. So a name with brackets is escaped.
      # A rule that fails is an error of the linter, which then goes on without it. So its errors are read, and none is lost.
      $wrong = $null
      $found = Invoke-ScriptAnalyzer -Path ([WildcardPattern]::Escape($asked.path)) -Settings $setting[$asked.old] -ErrorAction SilentlyContinue -ErrorVariable wrong
      $finds = [Collections.Generic.List[object]]::new()
      foreach ($find in $found) { $finds.Add(@([int]$find.Line, $find.RuleName, $find.Message)) }
      foreach ($message in $wrong | ForEach-Object { "$_" } | Select-Object -Unique) {
        # An exemption that the linter cannot use, such as one for a name that nothing reports.
        if ($message -match '^Suppression Message Attribute error at line (\d+)') {
          $finds.Add(@([int]$Matches[1], 'AgentspaceExemptionReason', $message))
        } else { $answer.crash = $message }
      }
      $answer.finds = $finds
    }
    $answer.names = Get-NameOf $asked.path
  } catch { $answer.crash = "$_" }
  Write-Answer $answer
}
