# The PowerShell linter's settings (#0667, D250). RFC 2119 keywords; the capitals are load-bearing.
#
# PSScriptAnalyzer 1.25.0 reads this file from scripts/lint-powershell.py, and so do an editor and the language server, which
# look for this name at the repository's root. Every rule that is not named under ExcludeRules is on.
#
# - A rule MUST NOT be turned off here without its reason in one line. The question for it is D250 K2: does it report a real
#   mistake in our code?
# - One place that is right as it is MUST have an exemption beside it, and not a rule that is off:
#     [Diagnostics.CodeAnalysis.SuppressMessageAttribute('<rule>', '', Justification = '<why>')]
#   above a function's or a script's param block. Its second word MUST stay empty for a rule of our own.
# - scripts/lint/windows-powershell.psd1 is laid over this file for the scripts that start under Windows PowerShell 5.1.
# - Our own rules are in scripts/lint/rules.psm1. An editor finds them when its working folder is the repository's root.
@{
  IncludeDefaultRules = $true
  CustomRulePath = @('scripts/lint/rules.psm1')

  ExcludeRules = @(
    'PSAlignAssignmentStatement'                    # Taste, and each new line would move its neighbours.
    'PSAvoidLongLines'                              # Taste. The names of our tests are long on purpose.
    'PSAvoidUsingDoubleQuotesForConstantString'     # Taste.
    'PSAvoidUsingEmptyCatchBlock'                   # Those of box/windows/*.ps1 were read, and none is a mistake. Those of the tests and tools were not.
    'PSAvoidUsingPositionalParameters'              # Our own helpers take two or three plain arguments.
    'PSAvoidUsingWriteHost'                         # Test results and process tools print for a person.
    'PSPlaceCloseBrace'                             # Layout, and no formatter is used.
    'PSPlaceOpenBrace'                              # Layout, and no formatter is used.
    'PSReviewUnusedParameter'                       # It does not look into a script block. AgentspaceUnreadParameter does.
    'PSUseApprovedVerbs'                            # Hold- and Release- of a lock in the tests say what they do.
    'PSUseConsistentIndentation'                    # Layout, and no formatter is used.
    'PSUseConsistentParametersKind'                 # Taste: `function F([string]$x)` against a param block.
    'PSUseConsistentWhitespace'                     # Layout, and no formatter is used.
    'PSUseConstrainedLanguageMode'                  # For a machine that runs PowerShell locked down. None of ours does.
    'PSUseCorrectCasing'                            # It crashes the linter by chance, on 35 of 310 files on Windows, and finds only -eq for -EQ.
    'PSUseLiteralInitializerForHashtable'           # All that it finds need a table that knows upper from lower case.
    'PSUseShouldProcessForStateChangingFunctions'   # For cmdlets that a person runs with -WhatIf. Ours are inner functions.
    'PSUseSingularNouns'                            # Names.
    'PSUseUsingScopeModifierInNewRunspaces'         # Wrong for a block that takes its parameters, as ours do.
  )

  # Rules that need a setting, or are off until they are asked for.
  Rules = @{
    PSAvoidExclaimOperator = @{ Enable = $true }
    # PowerShell 7's commands. The newest list that the linter has is 6.1's.
    PSAvoidOverwritingBuiltInCmdlets = @{ Enable = $true; PowerShellVersion = @('core-6.1.0-windows') }
    PSAvoidSemicolonsAsLineTerminators = @{ Enable = $true }
    PSProvideCommentHelp = @{ Enable = $true }
    # Off but for 5.1: their newest list is of 7.0, and what they find is what is newer, such as -DateKind.
    PSUseCompatibleCommands = @{ Enable = $false }
    PSUseCompatibleTypes = @{ Enable = $false }
    PSUseCompatibleSyntax = @{ Enable = $true; TargetVersions = @('7.0') }
    PSUseConsistentParameterSetName = @{ Enable = $true }
    PSUseSingleValueFromPipelineParameter = @{ Enable = $true }
  }
}
