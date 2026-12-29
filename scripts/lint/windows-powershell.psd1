# What is different for a script that starts under Windows PowerShell 5.1 (#0667). scripts/lint-powershell.py lays these rules
# over those of PSScriptAnalyzerSettings.psd1, for the scripts that its OLD_POWERSHELL names. An editor does not know them.
@{
  Rules = @{
    PSAvoidOverwritingBuiltInCmdlets = @{ Enable = $true; PowerShellVersion = @('desktop-5.1.14393.206-windows') }
    PSUseCompatibleCommands = @{
      Enable = $true
      TargetProfiles = @('win-8_x64_10.0.17763.0_5.1.17763.316_x64_4.0.30319.42000_framework')
    }
    PSUseCompatibleTypes = @{
      Enable = $true
      TargetProfiles = @('win-8_x64_10.0.17763.0_5.1.17763.316_x64_4.0.30319.42000_framework')
    }
    PSUseCompatibleSyntax = @{ Enable = $true; TargetVersions = @('5.1') }
  }
}
