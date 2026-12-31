#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Tests the rules of docs/operator.md, "The host agent's files", "The host agent's tasks", "The board's
# wrapper" and "What a Windows host is" that no seam of "The tests' seams" reaches (E0.12-T03-S07,
# #0260; D96, D101; pins P9, P15, P16, P18), written from operator.md and not from the scripts.
# - The file set, and no first-boot file.
# - Windows PowerShell 5.1: the PowerShell 7 installer and the two project-facing wrappers MUST parse under it.
#   Setup, install and bootstrap MUST require PowerShell 7.
# - idle.conf's one setting (D156 T8); agentspace-touch's shim, as localswim's; localswim's line endings and its launch of PowerShell 7 by full path.
# - localswim.ps1's first refusal, run under PowerShell 7 and under Windows PowerShell 5.1. Its other
#   four steps need the CLI at its fixed path under C:\ProgramData, and no seam moves it, so they are
#   not tested here (reported to the architect as a missing seam).
# - The idle task's two triggers (E1.15-T02-S01, #0553; D206 W1, W1a), by the function that makes them, taken from
#   install.ps1's parse tree alone and run under PowerShell 7: it makes them in memory and registers nothing. By
#   text: every install registers the task with them, right after it stamps the proof file.
# - Text checks of what only a host shows: the three tasks' full-path PowerShell 7 command, folder,
#   account, limits and instances rule; Windows Update's policy values; DefaultShell's rule. A text check
#   shows that the rule is written, never that it works, and the live check (E0.12-T05-S02) shows it work.
# - PowerShell 7's pinned release (D103, D247, D255): the pin and shared installer live in powershell-7.ps1.
#   The install's tools part calls -Next. The new door cases run a copy of powershell-7.ps1 -Now in a child
#   process, with paths and release confined to the case and the owner set to the test user. Both drivers
#   substitute the task commands locally. The door cases record the stop and start of only running agentspace
#   tasks using the installation, and hold the old executable in use to show the restart after a refusal. The finer-grained
#   cases take its functions from the parse tree and run them in Windows PowerShell 5.1 and PowerShell 7 with
#   TMP and TEMP moved into the case. Update-AgentspacePowerShell7 gets a key of the test's own under HKCU in
#   place of Session Manager, and the tests reproduce the renames to the case's folders alone. The two removal
#   functions from agentspace-tools.ps1 run the same way, with HKCU keys of the test's own and a stand-in
#   msiexec. Taking a function from the parse tree is the second
#   exception to conformance.md's rule that a test runs a script only as a subprocess ("box/windows/'s tests"), beside
#   test-agentspace-guard.ps1's case 6. What no test here shows: that Windows itself does the renames, and that the
#   owner is SYSTEM; the live check shows both.
#
# - The Amazon CloudWatch agent's pinned install, step 10 of install.ps1 (E1.0-T00-S03, #0287; D120, D121;
#   operator.md, "Which CloudWatch agent a host gets"), also no seam reaches: the three constants against
#   operator.md's table row, the config file against operator.md's block, the one call and its catch from the
#   parse tree, and Install-AgentspaceCloudWatchAgent with its helpers, taken from the parse tree alone and run in a
#   fresh PowerShell 7 against a stand-in release on loopback, a stand-in msiexec, a
#   stand-in for the PowerShell that runs the agent's ctl (each a .cmd recording its call in one file) and
#   stand-ins for Get-Service and Set-Service, and never the script. The function takes every program and path as
#   a parameter, so nothing real is reached: no msiexec, no ctl, no service. Every run case passes the service
#   name AgentspaceTestCloudWatch, which no machine has, in place of AmazonCloudWatchAgent (held only by
#   install.ps1's one call), and a case checks that each generated driver defines both service stand-ins
#   ahead of its try. Option A of D121, the third
#   exception to conformance.md's rule that a test runs a script only as a subprocess. A case whose name
#   carries [W-NAME] is meant to fail on that plant, and [control] on none
#   (target\runs\windows\plants\table.md). The bounds of D121's amended ruling: the download's exact call, splatted, with
#   -TimeoutSec 600 and -OperationTimeoutSeconds 60, both asserted from the parse tree. A server that stops
#   halfway through the body shows the stall limit with a shorter wait. The ctl is waited for at most 120
#   seconds and stopped with its children past it (the limit passed as a parameter, so a case runs in seconds), and msiexec's wait with no limit, each shown on a plant. What
#   ends the ctl, the job object of Invoke-AgentspaceProgramLimited (#0612, #0634), from install.ps1's parse tree and the
#   C#'s: started suspended, in the job before it runs, ended by the job past the limit, with no kill-on-close, and
#   nothing in install.ps1 that ends a process by its number ([W-LIMIT-...]). That function alone is also run, under
#   PowerShell 7 against a console executable made in the throwaway home by Windows PowerShell 5.1's Add-Type.
#   ended with its child and grandchild, also when the child has ended before; a program whose starter's number the
#   ended one got left alone; a child left running by one that ends in time; and its streams ([W-LIMIT-RUN...]).
#   A test here ends a program only by a handle it holds (Get-WtHeldProgram). The review's
#   rulings (D121, as amended at the review): the ctl's stdout and stderr drained to nothing, shown by a ctl stand-in that
#   writes on both streams when it fails ([W-PASSTHROUGH]); the service waited for at most 30 seconds to read Running
#   after the ctl, by exactly $service.WaitForStatus('Running', [TimeSpan]::FromSeconds($ServiceWaitSeconds)) on the
#   object the Get-Service stand-in returns, whose WaitForStatus each case controls and records in bin\waits.txt, the
#   limit passed as a parameter so a case runs in seconds and the constant 30 asserted from the parse tree ([W-NOWAIT],
#   [W-WAITFOREVER], [W-WAITCATCH], [W-WAITSECS]); and a plant for each rule a [control] case alone had covered.
# The script's folder is -ScriptDir (default: box/windows beside this folder).
param([string]$ScriptDir = '', [string]$Only = '')

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only

$resolvedDir = Resolve-WtScriptDir $ScriptDir
$testHome = New-WtHome
$winPowerShell = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'

function Read-WtScriptText { param([string]$Name) return Read-WtText -Path (Join-Path $resolvedDir $Name) }

# The script's text without its comment lines, so that a rule stated only in a comment shows as missing.
function Read-WtScriptCode {
  param([string]$Name)
  $lines = (Read-WtScriptText $Name) -split "`n" | Where-Object { -not $_.TrimStart().StartsWith('#') }
  return ($lines -join "`n")
}

# Parses a script with the parser of the PowerShell given and returns its error messages, one a line.
function Get-WtParseErrors {
  param([Parameter(Mandatory)][string]$Shell, [Parameter(Mandatory)][string]$Path)
  # The path goes into the snippet itself, since a -Command run takes no $args.
  $quoted = "'" + $Path.Replace("'", "''") + "'"
  $snippet = '$e = $null; $t = $null; [void][System.Management.Automation.Language.Parser]::ParseFile(' + $quoted + ', [ref]$t, [ref]$e); foreach ($x in $e) { "line " + $x.Extent.StartLineNumber + ": " + $x.Message }; exit 0'
  return Invoke-WtScriptBlock -Shell $Shell -Snippet $snippet
}

# Runs a -Command snippet in a shell, in the throwaway home's environment.
function Invoke-WtScriptBlock {
  param([Parameter(Mandatory)][string]$Shell, [Parameter(Mandatory)][string]$Snippet, [string[]]$Arguments = @())
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{}
  $argList = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-Command', $Snippet) + $Arguments
  return Start-ConformanceProcess -FilePath $Shell -Arguments $argList -ChildEnvironment $childEnv -TimeoutSeconds 120 -WorkingDirectory $testHome.UserProfile
}

# --- PowerShell 7's pinned release: the zip's parts (D247; operator.md, "Which PowerShell 7 a host gets") --------
$pinNames = @('PowerShell7Version', 'PowerShell7ZipSha256', 'PowerShell7ReleaseBase')
# The functions shared by the door and the next-start update.
$ps7Shared = @('Get-AgentspacePowerShell7Version', 'Test-AgentspacePowerShell7', 'Remove-AgentspaceTree', 'Move-AgentspaceFolder', 'Remove-AgentspaceReadyFolder', 'Save-AgentspacePowerShell7', 'Install-AgentspacePowerShell7')
$ps7Shells = @(@('Windows PowerShell 5.1', $winPowerShell), @('PowerShell 7', $script:WtPwsh))
# A version that is not the pin's: the one a host of before has.
$ps7Old = '7.6.10'
# The files are the test user's: a plain user can set no other owner, so this stands for SYSTEM.
$ps7Sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value

function Format-WtPinText { param([Parameter(Mandatory)]$Ast) return (($Ast.Extent.Text -replace '\s+', ' ').Trim()) }

function Get-WtScriptAst {
  param([Parameter(Mandatory)][string]$Name)
  $p = Join-Path $resolvedDir $Name
  Assert-WtScriptExists -Path $p
  $tokens = $null
  $parseErrors = $null
  $ast = [System.Management.Automation.Language.Parser]::ParseFile($p, [ref]$tokens, [ref]$parseErrors)
  if (@($parseErrors).Count -gt 0) { throw ('{0} does not parse: {1}' -f $Name, $parseErrors[0].Message) }
  return $ast
}

# The one string a variable is assigned in the whole file, which MUST be a top-level constant.
function Get-WtPinConstant {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Variable)
  $all = @($Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and $n.Left -is [System.Management.Automation.Language.VariableExpressionAst] -and $n.Left.VariablePath.UserPath -ieq $Variable }, $true))
  if ($all.Count -ne 1) { throw ('{0} MUST assign ${1} exactly once, and assigns it {2} times' -f $Name, $Variable, $all.Count) }
  $a = $all[0]
  if (@($Ast.EndBlock.Statements) -notcontains $a) { throw ('{0}: ${1} MUST be assigned at the top level' -f $Name, $Variable) }
  $right = $a.Right
  if (-not ($right -is [System.Management.Automation.Language.CommandExpressionAst] -and $right.Expression -is [System.Management.Automation.Language.StringConstantExpressionAst] -and $right.Expression.StringConstantType -eq 'SingleQuoted')) {
    throw ('{0}: ${1} MUST be assigned one single-quoted string, and is assigned {2}' -f $Name, $Variable, $right.Extent.Text)
  }
  return [string]$right.Expression.Value
}

# The text of the one definition of a function.
function Get-WtFunctionText {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Function)
  $defs = @($Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ieq $Function }, $true))
  if ($defs.Count -ne 1) { throw ('{0} MUST define {1} exactly once, and defines it {2} times' -f $Name, $Function, $defs.Count) }
  return ($defs[0].Extent.Text -replace "`r`n", "`n")
}

# The one call of a function in a script.
function Get-WtPinCall {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Function)
  $calls = @($Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq $Function }, $true))
  if ($calls.Count -ne 1) { throw ('{0} MUST call {1} exactly once, and calls it {2} times' -f $Name, $Function, $calls.Count) }
  return $calls[0]
}

# The installer functions and every function of the script that one of them names.
function Get-WtPs7Closure {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string]$Name)
  $defined = @{}
  foreach ($d in $Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true)) { $defined[$d.Name] = $d }
  $found = [Collections.Generic.List[string]]::new()
  $next = [Collections.Generic.Queue[string]]::new()
  foreach ($f in $ps7Shared) {
    if (-not $defined.ContainsKey($f)) { throw ('{0} MUST define {1}' -f $Name, $f) }
    $next.Enqueue($f)
  }
  while ($next.Count -gt 0) {
    $f = $next.Dequeue()
    if ($found -contains $f) { continue }
    $found.Add($f)
    foreach ($c in $defined[$f].FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true)) {
      $called = $c.GetCommandName()
      if ($called -and $defined.ContainsKey($called)) { $next.Enqueue($called) }
    }
  }
  return @($found)
}

# A release served on the loopback interface by this process, since PowerShell 7's download takes no file: URL and a
# cut or a stalled answer needs a server. Mode `whole` sends the file; `short` announces all of it, sends half and
# closes; `stall` sends half and holds the connection until Release, 180 seconds at most, and `pause` then sends the rest.
$ps7ServerSource = @'
using System;
using System.Collections.Generic;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Threading;

public sealed class WtReleaseServer : IDisposable {
  readonly TcpListener listener;
  readonly string root;
  readonly ManualResetEventSlim release = new ManualResetEventSlim(false);
  readonly List<string> requests = new List<string>();
  public volatile string Mode = "whole";
  public volatile bool Holding;
  public readonly string Base;

  public WtReleaseServer(string folder) {
    root = Path.GetFullPath(folder);
    listener = new TcpListener(IPAddress.Loopback, 0);
    listener.Start();
    Base = "http://127.0.0.1:" + ((IPEndPoint)listener.LocalEndpoint).Port;
    new Thread(Accept) { IsBackground = true }.Start();
  }

  public string[] Requests() { lock (requests) return requests.ToArray(); }

  public void Release() { release.Set(); }

  public void Hold() { release.Reset(); Holding = false; Mode = "stall"; }

  void Accept() {
    while (true) {
      TcpClient client;
      try { client = listener.AcceptTcpClient(); } catch { return; }
      new Thread(() => Serve(client)) { IsBackground = true }.Start();
    }
  }

  void Serve(TcpClient client) {
    try {
      using (client) {
        var stream = client.GetStream();
        var head = new StringBuilder();
        while (!head.ToString().EndsWith("\r\n\r\n", StringComparison.Ordinal)) {
          int b = stream.ReadByte();
          if (b < 0 || head.Length > 16384) return;
          head.Append((char)b);
        }
        string[] first = head.ToString().Split('\r')[0].Split(' ');
        string asked = first.Length > 1 ? first[1] : "";
        lock (requests) requests.Add(asked);
        string file = Path.GetFullPath(Path.Combine(root, asked.TrimStart('/').Replace('/', Path.DirectorySeparatorChar)));
        if (!file.StartsWith(root + Path.DirectorySeparatorChar, StringComparison.Ordinal) || !File.Exists(file)) {
          Send(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        } else {
          byte[] body = File.ReadAllBytes(file);
          string mode = Mode;
          Send(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: " + body.Length + "\r\nConnection: close\r\n\r\n");
          stream.Write(body, 0, mode == "whole" ? body.Length : body.Length / 2);
          stream.Flush();
          if (mode == "stall" || mode == "pause") { Holding = true; release.Wait(180000); }
          if (mode == "pause") { stream.Write(body, body.Length / 2, body.Length - body.Length / 2); stream.Flush(); }
        }
        client.Client.Shutdown(SocketShutdown.Send);
      }
    } catch { }
  }

  static void Send(Stream stream, string text) {
    byte[] bytes = Encoding.ASCII.GetBytes(text);
    stream.Write(bytes, 0, bytes.Length);
  }

  public void Dispose() { release.Set(); listener.Stop(); }
}
'@
$ps7Server = $null
function Get-WtPs7Server {
  if ($null -eq $script:ps7Server) {
    if (-not ('WtReleaseServer' -as [type])) { Add-Type -TypeDefinition $ps7ServerSource -ErrorAction Stop }
    $root = New-WtFolder -TestHome $testHome -Path (Join-Path $testHome.Root 'ps7-release')
    $script:ps7Server = [WtReleaseServer]::new($root)
    $script:ps7ServerRoot = $root
  }
  return $script:ps7Server
}

# A small program whose file says that version, as pwsh.exe's does: `7.6.10 SHA: abc`. `wait <file>` writes the file
# and sleeps, for at most 180 seconds. `-Version` says the version, and with -Broken nothing, as a pwsh.exe does that a file
# beside it is gone from. Made once for each, by Windows PowerShell 5.1's Add-Type.
$ps7Programs = @{}
function Get-WtPs7Program {
  param([Parameter(Mandatory)][string]$Version, [switch]$Broken)
  $key = "$Version $Broken"
  if (-not $ps7Programs.ContainsKey($key)) {
    $dir = New-WtCase -TestHome $testHome
    $source = Join-Path $dir 'program.cs'
    $exe = Join-Path $dir 'program.exe'
    Write-WtText -TestHome $testHome -Path $source -Text (@(
        'using System.IO;'
        'using System.Threading;'
        ('[assembly: System.Reflection.AssemblyInformationalVersion("{0} SHA: abc")]' -f $Version)
        'public static class Program {'
        '  public static int Main(string[] a) {'
        '    if (a.Length == 2 && a[0] == "wait") { File.WriteAllText(a[1], "here"); Thread.Sleep(180000); }'
        ('    if (a.Length == 1 && a[0] == "-Version") { ' + $(if ($Broken) { 'System.Console.Error.WriteLine("The library hostfxr.dll could not be found"); return 131;' } else { ('System.Console.WriteLine("PowerShell {0}");' -f $Version) }) + ' }')
        '    return 0;'
        '  }'
        '}') -join "`r`n")
    $r = Invoke-WtScriptBlock -Shell $winPowerShell -Snippet ('$ErrorActionPreference = ''Stop''; Add-Type -TypeDefinition ([IO.File]::ReadAllText(' + (Format-WtCwLiteral $source) + ')) -OutputAssembly ' + (Format-WtCwLiteral $exe) + ' -OutputType ConsoleApplication')
    Assert-Wt ($r.ExitCode -eq 0 -and (Test-Path -LiteralPath $exe)) ('The stand-in program could not be made: {0}' -f (Format-WtRun $r))
    $ps7Programs[$key] = [IO.File]::ReadAllBytes($exe)
  }
  return , $ps7Programs[$key]
}

# A zip of the entries, in their order. A name that ends in / is a folder's entry.
function New-WtPs7Zip {
  param([Parameter(Mandatory)][Collections.IDictionary]$Entries)
  $memory = [IO.MemoryStream]::new()
  $zip = [IO.Compression.ZipArchive]::new($memory, [IO.Compression.ZipArchiveMode]::Create, $true)
  foreach ($name in $Entries.Keys) {
    $entry = $zip.CreateEntry($name)
    $bytes = $Entries[$name]
    if ($null -ne $bytes -and $bytes.Length -gt 0) {
      $stream = $entry.Open()
      try { $stream.Write($bytes, 0, $bytes.Length) } finally { $stream.Dispose() }
    }
  }
  $zip.Dispose()
  return , $memory.ToArray()
}

# What a release's zip holds, in small: pwsh.exe first, nested folders, an empty file and a folder with nothing in it.
# -Many: that many files more, so that unpacking takes a time a test can act in.
function Get-WtPs7Entries {
  param([Parameter(Mandatory)][string]$Version, [int]$Many = 0)
  $entries = [ordered]@{
    'pwsh.exe' = (Get-WtPs7Program -Version $Version)
    'Modules/Microsoft.PowerShell.Utility/Utility.psd1' = $script:WtUtf8.GetBytes("a module of $Version")
    'empty.txt' = [byte[]]@()
    'ref/' = $null
    'de-DE/help/about.xml' = $script:WtUtf8.GetBytes('help')
  }
  if ($Many -gt 0) {
    $bytes = $script:WtUtf8.GetBytes(('x' * 4096))
    foreach ($i in 1..$Many) { $entries['many/f{0:D4}.bin' -f $i] = $bytes }
  }
  return $entries
}

function Get-WtPs7Sha {
  param([Parameter(Mandatory)][byte[]]$Bytes)
  return [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($Bytes)).ToLowerInvariant()
}

# Loaded by both child drivers before any installer function runs, even when there are no tasks to model.
$ps7TaskStubs = @'
$ps7Tasks = @()
$ps7TaskLog = Join-Path $PSScriptRoot 'task-calls.txt'
if ([IO.File]::Exists((Join-Path $PSScriptRoot 'task-scenario'))) {
    $currentExe = Join-Path $ps7CurrentFolder 'pwsh.exe'
    $ps7Tasks = foreach ($entry in @(
        @('\agentspace\', 'agentspace-forwards', 'Running', $currentExe),
        @('\agentspace\', 'agentspace-idle', 'Running', $currentExe),
        @('\agentspace\', 'agentspace-boot', 'Running', $currentExe),
        @('\agentspace\', 'agentspace-patch', 'Running', $currentExe),
        @('\agentspace\', 'project-task', 'Running', $currentExe),
        @('\another\', 'agentspace-forwards', 'Running', $currentExe)
    )) {
        [pscustomobject]@{
            TaskPath = $entry[0]
            TaskName = $entry[1]
            State = $entry[2]
            Actions = @([pscustomobject]@{ Execute = $entry[3] })
            StopPending = $false
        }
    }
}
function Get-ScheduledTask {
    [CmdletBinding()]
    param([string]$TaskPath, [string]$TaskName)
    foreach ($task in $ps7Tasks) {
        if ($TaskPath -and $task.TaskPath -notlike $TaskPath) { continue }
        if ($TaskName -and $task.TaskName -notlike $TaskName) { continue }
        [pscustomobject]@{ TaskPath = $task.TaskPath; TaskName = $task.TaskName; State = $task.State; Actions = $task.Actions }
        if ($task.StopPending) {
            $task.State = 'Ready'
            $task.StopPending = $false
        }
    }
}
function Stop-ScheduledTask {
    [CmdletBinding()]
    param([string]$TaskPath, [string]$TaskName)
    $selected = @($ps7Tasks | Where-Object { $_.TaskPath -eq $TaskPath -and $_.TaskName -eq $TaskName })
    if ($selected.Count -ne 1 -or $selected[0].State -ne 'Running') { throw 'The stand-in received an unexpected task stop' }
    $selected[0].StopPending = $true
    $staged = [IO.File]::Exists((Join-Path $ps7ReadyFolder 'Modules\Microsoft.PowerShell.Utility\Utility.psd1'))
    $oldInPlace = [IO.File]::Exists((Join-Path $ps7CurrentFolder 'of-before.txt'))
    [IO.File]::AppendAllText($ps7TaskLog, "Stop $TaskPath${TaskName}: staged $staged, old in place $oldInPlace" + [Environment]::NewLine)
}
function Start-ScheduledTask {
    [CmdletBinding()]
    param([string]$TaskPath, [string]$TaskName)
    $selected = @($ps7Tasks | Where-Object { $_.TaskPath -eq $TaskPath -and $_.TaskName -eq $TaskName })
    if ($selected.Count -ne 1 -or $selected[0].State -ne 'Ready') { throw 'The stand-in received an unexpected task start' }
    $selected[0].State = 'Running'
    $exeInPlace = [IO.File]::Exists((Join-Path $ps7CurrentFolder 'pwsh.exe'))
    $oldInPlace = [IO.File]::Exists((Join-Path $ps7CurrentFolder 'of-before.txt'))
    [IO.File]::AppendAllText($ps7TaskLog, "Start $TaskPath${TaskName}: executable in place $exeInPlace, old in place $oldInPlace" + [Environment]::NewLine)
}
'@

function Enable-WtPs7Tasks {
  param([Parameter(Mandatory)]$Case)
  Write-WtText -TestHome $testHome -Path (Join-Path $Case.Dir 'task-scenario') -Text 'Tasks present'
}

function Get-WtPs7TaskCalls {
  param([Parameter(Mandatory)]$Case)
  $log = Join-Path $Case.Dir 'task-calls.txt'
  if ([IO.File]::Exists($log)) { return [IO.File]::ReadAllLines($log) }
}

function Assert-WtPs7TasksRestored {
  param([Parameter(Mandatory)]$Case, [bool]$OldInPlace)
  $calls = @(Get-WtPs7TaskCalls $Case)
  $stops = foreach ($task in 'agentspace-idle', 'agentspace-forwards') {
    "Stop \agentspace\${task}: staged True, old in place True"
  }
  $starts = foreach ($task in 'agentspace-forwards', 'agentspace-idle') {
    "Start \agentspace\${task}: executable in place True, old in place $OldInPlace"
  }
  Assert-WtEqual (($calls | Select-Object -First 2) -join '|') ($stops -join '|') 'Tasks stopped after staging and before moving the old folder'
  Assert-WtEqual (($calls | Select-Object -Skip 2) -join '|') ($starts -join '|') 'Tasks restored after the swap attempt'
}

# One case's folders: pf, where PowerShell's folder is not yet made, a temp folder of its own and a release of its own.
function New-WtPs7Case {
  $ast = Get-WtScriptAst -Name 'powershell-7.ps1'
  $version = Get-WtPinConstant -Ast $ast -Name 'powershell-7.ps1' -Variable 'PowerShell7Version'
  $dir = New-WtCase -TestHome $testHome
  $server = Get-WtPs7Server
  $leaf = Split-Path -Leaf $dir
  $parent = Join-Path (New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'pf')) 'PowerShell'
  $c = [pscustomobject]@{
    Version = $version
    Zip = 'PowerShell-' + $version + '-win-x64.zip'
    Dir = $dir
    Server = $server
    Path = '/' + $leaf + '/v' + $version + '/PowerShell-' + $version + '-win-x64.zip'
    Base = $server.Base + '/' + $leaf
    Release = Join-Path $script:ps7ServerRoot ($leaf + '\v' + $version)
    Url = $server.Base + '/' + $leaf + '/v' + $version + '/PowerShell-' + $version + '-win-x64.zip'
    Tmp = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'tmp')
    Parent = $parent
    Folder = Join-Path $parent '7'
    Ready = Join-Path $parent ('agentspace-' + $version)
    Old = Join-Path $parent 'agentspace-old'
    Unpacking = Join-Path $parent 'agentspace-unpacking'
    Driver = Join-Path $dir 'driver.ps1'
  }
  # Qualified or different scheduler commands would bypass the child drivers' stand-ins.
  foreach ($command in $ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true)) {
    $name = $command.GetCommandName()
    if ($name -match '(?:-ScheduledTask|(?:^|\\)schtasks(?:\.exe)?$)') {
      Assert-Wt ($name -iin @('Get-ScheduledTask', 'Stop-ScheduledTask', 'Start-ScheduledTask')) 'Every scheduler command in the installer MUST use the child driver stand-ins'
    }
  }
  $stubText = '$ps7CurrentFolder = ' + (Format-WtCwLiteral $c.Folder) + "`n" +
    '$ps7ReadyFolder = ' + (Format-WtCwLiteral $c.Ready) + "`n" + $ps7TaskStubs
  Write-WtText -TestHome $testHome -Path (Join-Path $c.Dir 'task-stubs.ps1') -Text $stubText
  # Every function of the installer and nothing else of it.
  $defs = @($ast.EndBlock.Statements | Where-Object { $_ -is [System.Management.Automation.Language.FunctionDefinitionAst] } | ForEach-Object { $_.Extent.Text })
  $text = "param([string]`$Mode, [string]`$Version, [string]`$Sha256, [string]`$ReleaseBase, [string]`$Folder, [string]`$OwnerSid, [string]`$SessionKey)`n" +
    "`$ErrorActionPreference = 'Stop'`n`$ProgressPreference = 'SilentlyContinue'`n" +
    ". (Join-Path `$PSScriptRoot 'task-stubs.ps1')`n" +
    ($defs -join "`n`n") + "`n" +
    "try {`n" +
    "  if (`$Mode -eq 'version') { [Console]::Out.WriteLine('wt:[' + (Get-AgentspacePowerShell7Version `$Folder) + ']') }`n" +
    "  if (`$Mode -eq 'save') { `$said = @(Save-AgentspacePowerShell7 `$Version `$Sha256 `$ReleaseBase `$Folder `$OwnerSid); [Console]::Out.WriteLine('wt:' + [string]`$said.Count + ' ' + (`$said -join '|')) }`n" +
    "  if (`$Mode -eq 'install') { `$null = Install-AgentspacePowerShell7 `$Version `$Sha256 `$ReleaseBase `$Folder `$OwnerSid; [Console]::Out.WriteLine('wt:installed') }`n" +
    "  if (`$Mode -in @('update', 'laptop')) { `$said = @(Update-AgentspacePowerShell7 `$Version `$Sha256 `$ReleaseBase `$Folder `$SessionKey `$OwnerSid -ForLaptop:(`$Mode -eq 'laptop')); [Console]::Out.WriteLine('wt:' + [string]`$said.Count + ' ' + (`$said -join '|')) }`n" +
    "} catch { [Console]::Error.WriteLine(`$_.Exception.Message); exit 1 }`nexit 0`n"
  Write-WtText -TestHome $testHome -Path $c.Driver -Text $text
  return $c
}

# Puts a zip in the case's release and returns its SHA-256.
function Set-WtPs7Asset {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][byte[]]$Bytes)
  Write-WtBytes -TestHome $testHome -Path (Join-Path $Case.Release $Case.Zip) -Bytes $Bytes
  return Get-WtPs7Sha -Bytes $Bytes
}

# Starts a run of the case's driver, its streams read as it goes and its handle held, so that a case can end it.
function Start-WtPs7Process {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$Shell, [Parameter(Mandatory)][AllowEmptyString()][string[]]$Arguments)
  $psi = [Diagnostics.ProcessStartInfo]::new($Shell)
  foreach ($a in (@('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File') + $Arguments)) { $psi.ArgumentList.Add($a) }
  $psi.UseShellExecute = $false
  $psi.RedirectStandardInput = $true
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  $psi.WorkingDirectory = $testHome.UserProfile
  $environment = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{ TMP = $Case.Tmp; TEMP = $Case.Tmp }
  foreach ($name in $environment.Keys) {
    if ($null -eq $environment[$name]) { [void]$psi.Environment.Remove($name) } else { $psi.Environment[$name] = [string]$environment[$name] }
  }
  $process = [Diagnostics.Process]::Start($psi)
  [void]$process.Handle
  $process.StandardInput.Close()
  return [pscustomobject]@{ Process = $process; Out = $process.StandardOutput.ReadToEndAsync(); Err = $process.StandardError.ReadToEndAsync() }
}

function Start-WtPs7 {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$Shell, [Parameter(Mandatory)][string]$Mode, [string]$Sha256 = ('0' * 64), [string]$SessionKey = '')
  $arguments = @($Case.Driver, $Mode, $Case.Version, $Sha256, $Case.Base, $Case.Folder, $ps7Sid, $SessionKey)
  return Start-WtPs7Process -Case $Case -Shell $Shell -Arguments $arguments
}

# Ends a run by the handle held, if it still runs.
function Stop-WtPs7 {
  param([AllowNull()]$Run)
  if ($null -eq $Run) { return }
  if (-not $Run.Process.HasExited) { $Run.Process.Kill(); [void]$Run.Process.WaitForExit(20000) }
}

function Complete-WtPs7 {
  param([Parameter(Mandatory)]$Run)
  if (-not $Run.Process.WaitForExit(150000)) { Stop-WtPs7 -Run $Run; throw 'The run MUST end, and it timed out' }
  Assert-Wt ($Run.Out.Wait(20000) -and $Run.Err.Wait(20000)) 'The run''s streams MUST end with it'
  # What the driver itself says starts with wt:, since a program that a function starts writes on the same stream.
  $said = @(Get-WtLines -Text ([string]$Run.Out.Result) | Where-Object { $_.StartsWith('wt:', [StringComparison]::Ordinal) } | ForEach-Object { $_.Substring(3) }) -join "`n"
  return [pscustomobject]@{ ExitCode = $Run.Process.ExitCode; Stdout = [string]$Run.Out.Result; Said = $said.Trim(); Stderr = [string]$Run.Err.Result; TimedOut = $false }
}

function Invoke-WtPs7 {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$Shell, [Parameter(Mandatory)][string]$Mode, [string]$Sha256 = ('0' * 64), [string]$SessionKey = '')
  return Complete-WtPs7 -Run (Start-WtPs7 -Case $Case -Shell $Shell -Mode $Mode -Sha256 $Sha256 -SessionKey $SessionKey)
}

# Waits until the condition holds, while the run goes on.
function Wait-WtPs7 {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][scriptblock]$Until, [Parameter(Mandatory)][string]$What, [int]$Seconds = 90, [int]$Every = 10)
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while (-not (& $Until)) {
    if ($Run.Process.HasExited) { throw ('The run ended before {0}, so nothing was shown: {1}' -f $What, (Format-WtRun (Complete-WtPs7 -Run $Run))) }
    if ($clock.Elapsed.TotalSeconds -gt $Seconds) { throw ('Not seen within {0} seconds: {1}' -f $Seconds, $What) }
    Start-Sleep -Milliseconds $Every
  }
}

function Get-WtPs7FileCount {
  param([Parameter(Mandatory)][string]$Path)
  try { return [IO.Directory]::GetFiles($Path, '*', [IO.SearchOption]::AllDirectories).Length } catch { return 0 }
}

# A file of a whole set of entries in the folder, each byte for byte, its folders there and nothing more.
function Assert-WtPs7Whole {
  param([Parameter(Mandatory)][string]$Folder, [Parameter(Mandatory)][Collections.IDictionary]$Entries, [string]$What = 'The folder')
  Assert-Wt (Test-Path -LiteralPath $Folder -PathType Container) ($What + ' MUST be there')
  $want = @($Entries.Keys | Where-Object { -not $_.EndsWith('/') } | ForEach-Object { $_.Replace('/', '\') } | Sort-Object)
  $got = @(Get-ChildItem -LiteralPath $Folder -Recurse -Force -File | ForEach-Object { $_.FullName.Substring((Get-Item -LiteralPath $Folder).FullName.Length + 1) } | Sort-Object)
  Assert-WtEqual $got.Count $want.Count ($What + ': the number of files')
  Assert-WtEqual ($got -join '|') ($want -join '|') ($What + ': the files')
  foreach ($name in $Entries.Keys) {
    $path = Join-Path $Folder $name.TrimEnd('/').Replace('/', '\')
    if ($name.EndsWith('/')) { Assert-Wt (Test-Path -LiteralPath $path -PathType Container) ($What + ': the folder ' + $name) }
    else { Assert-WtBytes ([IO.File]::ReadAllBytes($path)) ([byte[]]$Entries[$name]) ($What + ': ' + $name) }
  }
}

# Runs the door itself in a child. The copy uses the case's paths and test user, and its release is loopback only.
# The production script needs no test switches. Its registry call is refused in the copy if -Now ever reaches it.
function New-WtPs7Door {
  param([switch]$BadDigest)
  $case = New-WtPs7Case
  $entries = Get-WtPs7Entries -Version $case.Version
  $sha = Set-WtPs7Asset -Case $case -Bytes (New-WtPs7Zip -Entries $entries)
  $case | Add-Member -NotePropertyName Entries -NotePropertyValue $entries
  $case | Add-Member -NotePropertyName AssetDigest -NotePropertyValue $sha
  $case | Add-Member -NotePropertyName Mark -NotePropertyValue (Join-Path $case.Dir 'setup\installing-powershell-7')
  $case | Add-Member -NotePropertyName Door -NotePropertyValue (Join-Path $case.Dir 'powershell-7.ps1')
  $case | Add-Member -NotePropertyName DoorDriver -NotePropertyValue (Join-Path $case.Dir 'door-driver.ps1')
  $case | Add-Member -NotePropertyName Waiting -NotePropertyValue (Join-Path $case.Dir 'door-waiting')

  $ast = Get-WtScriptAst -Name 'powershell-7.ps1'
  $pinned = Get-WtPinConstant -Ast $ast -Name 'powershell-7.ps1' -Variable 'PowerShell7ZipSha256'
  $case | Add-Member -NotePropertyName ExpectedDigest -NotePropertyValue $(if ($BadDigest) { $pinned } else { $sha })
  $values = @{
    PowerShell7ZipSha256 = $case.ExpectedDigest
    PowerShell7ReleaseBase = $case.Base
    pwsh7Path = Join-Path $case.Folder 'pwsh.exe'
    pwsh7Mark = $case.Mark
  }
  $edits = [Collections.Generic.List[object]]::new()
  foreach ($name in $values.Keys) {
    $assignments = @($ast.EndBlock.Statements | Where-Object {
        $_ -is [System.Management.Automation.Language.AssignmentStatementAst] -and
        $_.Left -is [System.Management.Automation.Language.VariableExpressionAst] -and
        $_.Left.VariablePath.UserPath -ceq $name
      })
    Assert-WtEqual $assignments.Count 1 ('The top-level assignment of $' + $name)
    $edits.Add([pscustomobject]@{ Extent = $assignments[0].Right.Extent; Text = (Format-WtCwLiteral $values[$name]) })
  }
  $owners = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.ParameterAst] -and $n.Name.VariablePath.UserPath -ceq 'OwnerSid' -and $null -ne $n.DefaultValue }, $true))
  Assert-Wt ($owners.Count -gt 0) 'The door copy MUST assign the test user as owner'
  foreach ($owner in $owners) {
    Assert-WtEqual $owner.DefaultValue.Extent.Text "'S-1-5-18'" 'Default owner in the installer'
    $edits.Add([pscustomobject]@{ Extent = $owner.DefaultValue.Extent; Text = (Format-WtCwLiteral $ps7Sid) })
  }
  foreach ($name in @('Test-AgentspaceHostAgent', 'Update-AgentspacePowerShell7')) {
    $definitions = @($ast.EndBlock.Statements | Where-Object {
        $_ -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $_.Name -ceq $name
      })
    Assert-WtEqual $definitions.Count 1 ('The definition of ' + $name)
    $body = if ($name -eq 'Test-AgentspaceHostAgent') { '{ return $true }' } else { "{ throw 'The -Now test MUST NOT reach the registry update' }" }
    $edits.Add([pscustomobject]@{ Extent = $definitions[0].Body.Extent; Text = $body })
  }
  # Shorten the lock deadline in the copy so a stranded lock is reported by the door within the case's deadline.
  $limits = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.ParameterAst] -and $n.Name.VariablePath.UserPath -ceq 'LimitSeconds' -and $null -ne $n.DefaultValue }, $true))
  Assert-WtEqual $limits.Count 1 'The limit of the door lock'
  $edits.Add([pscustomobject]@{ Extent = $limits[0].DefaultValue.Extent; Text = '25' })

  $copy = $ast.Extent.Text
  foreach ($edit in ($edits | Sort-Object { $_.Extent.StartOffset } -Descending)) {
    $offset = $edit.Extent.StartOffset
    $copy = $copy.Remove($offset, $edit.Extent.EndOffset - $offset).Insert($offset, $edit.Text)
  }
  Assert-Wt ($copy -notmatch '(?i)C:\\(?:Program Files|ProgramData)\\') 'The door copy MUST NOT name a machine path'
  Assert-Wt ($copy -notmatch '(?i)https://') 'The door copy MUST NOT name an external release'
  Write-WtText -TestHome $testHome -Path $case.Door -Text $copy
  Write-WtText -TestHome $testHome -Path $case.DoorDriver -Text @'
param([string]$Door, [string]$Waiting = '')
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
. (Join-Path $PSScriptRoot 'task-stubs.ps1')
function Start-Sleep([int]$Milliseconds) {
    if ($Waiting -and (Get-PSCallStack)[1].FunctionName -eq 'Invoke-AgentspacePowerShell7Locked') {
        [IO.File]::WriteAllText($Waiting, 'Waiting')
    }
    Microsoft.PowerShell.Utility\Start-Sleep -Milliseconds $Milliseconds
}
try {
    & $Door -Now
    exit 0
} catch {
    [Console]::Error.WriteLine($_.Exception.Message)
    exit 1
}
'@
  return $case
}

function Start-WtPs7Door {
  param([Parameter(Mandatory)]$Case, [switch]$Follower, [string]$Shell = $winPowerShell)
  $arguments = @($Case.DoorDriver, $Case.Door)
  if ($Follower) { $arguments += $Case.Waiting }
  return Start-WtPs7Process -Case $Case -Shell $Shell -Arguments $arguments
}

function Get-WtPs7DoorDownloads {
  param([Parameter(Mandatory)]$Case)
  return @($Case.Server.Requests() | Where-Object { $_ -ceq $Case.Path }).Count
}

function Assert-WtPs7DoorInstalled {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)]$Run)
  Assert-WtEqual $Run.ExitCode 0 'The door exit code'
  Assert-WtEqual $Run.Stdout.Length 0 'The door stdout length'
  Assert-WtEqual $Run.Stderr.Length 0 'The door stderr length'
  Assert-Wt (-not (Test-Path -LiteralPath $Case.Mark)) 'The install mark MUST be gone after success'
  Assert-WtPs7Whole -Folder $Case.Folder -Entries $Case.Entries -What 'The installed PowerShell 7'
}

# Pauses the first download until the second door is observed waiting. The abandoned run ends by its held handle.
function Test-WtPs7DoorOverlap {
  param([switch]$CutFirst)
  $case = New-WtPs7Door
  $first = $null
  $follower = $null
  $case.Server.Hold()
  if (-not $CutFirst) { $case.Server.Mode = 'pause' }
  try {
    $first = Start-WtPs7Door -Case $case
    Wait-WtPs7 -Run $first -What 'the first download paused' -Until { $case.Server.Holding }
    Assert-Wt (Test-Path -LiteralPath $case.Mark -PathType Leaf) 'The first door MUST write its mark before downloading'
    $follower = Start-WtPs7Door -Case $case -Follower
    Wait-WtPs7 -Run $follower -What 'the follower waited or tried a second download' -Seconds 20 -Until {
      (Test-Path -LiteralPath $case.Waiting -PathType Leaf) -or (Get-WtPs7DoorDownloads $case) -gt 1
    }
    Assert-WtEqual (Get-WtPs7DoorDownloads $case) 1 'Downloads before the first door releases its lock'
    Assert-Wt (-not $first.Process.HasExited) 'The first door MUST still be in its download'
    Assert-Wt (-not $follower.Process.HasExited) 'The follower MUST be waiting for the first door'
    Assert-Wt (-not (Test-Path -LiteralPath $case.Folder)) 'The first door MUST still be downloading'

    if ($CutFirst) {
      # The paused response keeps its original mode. Any request after the cut gets the whole ZIP.
      $case.Server.Mode = 'whole'
      Stop-WtPs7 -Run $first
      Assert-Wt $first.Process.HasExited 'The first door MUST end before its download is released'
    }
    $case.Server.Release()
    if (-not $CutFirst) { Assert-WtPs7DoorInstalled -Case $case -Run (Complete-WtPs7 -Run $first) }
    Assert-WtPs7DoorInstalled -Case $case -Run (Complete-WtPs7 -Run $follower)
    $expected = if ($CutFirst) { 2 } else { 1 }
    Assert-WtEqual (Get-WtPs7DoorDownloads $case) $expected 'Downloads after the follower finishes'
    Assert-WtPs7Clean -Case $case
  } finally {
    Stop-WtPs7 -Run $follower
    Stop-WtPs7 -Run $first
    if ($null -ne $follower) { $follower.Process.Dispose() }
    if ($null -ne $first) { $first.Process.Dispose() }
    $case.Server.Release()
    $case.Server.Mode = 'whole'
  }
}

# What a whole install leaves: nothing beside 7, and no zip.
function Assert-WtPs7Clean {
  param([Parameter(Mandatory)]$Case, [string]$Names = '7')
  Assert-WtEqual ((Get-WtNames -Path $Case.Parent) -join ',') $Names 'What PowerShell''s folder holds'
  Assert-WtEqual ((Get-WtNames -Path $Case.Tmp) -join ',') '' 'The temp folder (the zip MUST be removed)'
}

# What every refusal asserts: exit 1, nothing said, no 7, no whole folder and no zip.
function Assert-WtPs7Refused {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)]$Run)
  Assert-WtEqual $Run.ExitCode 1 ('Exit code of a refusal; {0}' -f (Format-WtRun $Run))
  Assert-Wt ($Run.Said -eq '') ('A refusal MUST NOT report an install. {0}' -f (Format-WtRun $Run))
  Assert-Wt (-not (Test-Path -LiteralPath $Case.Folder)) 'A refusal MUST install nothing, and 7 is there'
  Assert-Wt (-not (Test-Path -LiteralPath $Case.Ready)) 'A refusal MUST leave no folder that reads as whole'
  Assert-WtEqual ((Get-WtNames -Path $Case.Tmp) -join ',') '' 'The temp folder after a refusal (the zip MUST be removed)'
}

# A folder with a pwsh.exe of that version and one file more.
function New-WtPs7Installed {
  param([Parameter(Mandatory)][string]$Folder, [Parameter(Mandatory)][string]$Version)
  Write-WtBytes -TestHome $testHome -Path (Join-Path $Folder 'pwsh.exe') -Bytes (Get-WtPs7Program -Version $Version)
  Write-WtText -TestHome $testHome -Path (Join-Path $Folder 'of-before.txt') -Text ('a file of ' + $Version)
}

# A folder written from a set of entries, as an unpacking that ran to its end leaves it.
function New-WtPs7Tree {
  param([Parameter(Mandatory)][string]$Folder, [Parameter(Mandatory)][Collections.IDictionary]$Entries)
  [void](New-WtFolder -TestHome $testHome -Path $Folder)
  foreach ($name in $Entries.Keys) {
    $path = Join-Path $Folder $name.TrimEnd('/').Replace('/', '\')
    if ($name.EndsWith('/')) { [void](New-WtFolder -TestHome $testHome -Path $path) }
    else { Write-WtBytes -TestHome $testHome -Path $path -Bytes ([byte[]]$Entries[$name]) }
  }
}

# Starts the program of a folder, which then runs from it, and holds it.
function Start-WtPs7Holder {
  param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Dir)
  $marker = Join-Path $Dir ('holds-' + [guid]::NewGuid().ToString('N'))
  $psi = [Diagnostics.ProcessStartInfo]::new($Exe)
  foreach ($a in @('wait', $marker)) { $psi.ArgumentList.Add($a) }
  $psi.UseShellExecute = $false
  $psi.WorkingDirectory = $testHome.UserProfile
  $process = [Diagnostics.Process]::Start($psi)
  [void]$process.Handle
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while (-not (Test-Path -LiteralPath $marker)) {
    if ($process.HasExited -or $clock.Elapsed.TotalSeconds -gt 30) { Stop-WtPs7Holder $process; throw 'The program that holds the folder did not start' }
    Start-Sleep -Milliseconds 20
  }
  return $process
}

function Stop-WtPs7Holder {
  param([AllowNull()]$Process)
  if ($null -eq $Process) { return }
  if (-not $Process.HasExited) { $Process.Kill(); [void]$Process.WaitForExit(20000) }
  $Process.Dispose()
}

# --- What Windows does at its next start: the value of Session Manager ----------------------------------------------
# A key of the test's own under HKCU, never HKLM. What it holds before is what other programs put there: files to
# delete (a pair with an empty second string, the last among them), one in the newer form with a *1, and one rename.
$ps7Foreign = @('*1\??\C:\agentspace-test-none\old.tmp', '', '\??\C:\agentspace-test-none\a.dll', '\??\C:\agentspace-test-none\b.dll', '\??\C:\agentspace-test-none\two.tmp', '')

function New-WtPs7Key {
  param([AllowNull()][string[]]$Value)
  $name = 'agentspace-test-' + [guid]::NewGuid().ToString('N')
  $sub = 'Software\' + $name + '\Session Manager'
  $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($sub)
  try {
    if ($null -ne $Value) { $key.SetValue('PendingFileRenameOperations', $Value, [Microsoft.Win32.RegistryValueKind]::MultiString) }
  } finally { $key.Dispose() }
  return [pscustomobject]@{ Name = $name; Sub = $sub; Path = 'HKCU:\' + $sub }
}

# The value's strings joined with |, or (none).
function Get-WtPs7Pending {
  param([Parameter(Mandatory)]$Key)
  $open = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($Key.Sub)
  try {
    $value = $open.GetValue('PendingFileRenameOperations', $null)
    if ($null -eq $value) { return '(none)' }
    Assert-WtEqual ([string]$open.GetValueKind('PendingFileRenameOperations')) 'MultiString' 'The value''s kind'
    return (@($value) -join '|')
  } finally { $open.Dispose() }
}

function Set-WtPs7Pending {
  param([Parameter(Mandatory)]$Key, [Parameter(Mandatory)][AllowEmptyString()][string[]]$Value)
  $open = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($Key.Sub, $true)
  try { $open.SetValue('PendingFileRenameOperations', $Value, [Microsoft.Win32.RegistryValueKind]::MultiString) } finally { $open.Dispose() }
}

function Remove-WtPs7Key {
  param([AllowNull()]$Key)
  if ($null -eq $Key) { return }
  if ($Key.Name -cnotmatch '\Aagentspace-test-[0-9a-f]{32}\z') { throw 'Refusing to remove a key that is not the test''s own' }
  [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree('Software\' + $Key.Name, $false)
}

# The three pairs for a case's folders: 7 to the old name, the new one to 7, and the old one back to 7.
function Get-WtPs7Pairs {
  param([Parameter(Mandatory)]$Case)
  return @(('\??\' + $Case.Folder), ('\??\' + $Case.Old), ('\??\' + $Case.Ready), ('\??\' + $Case.Folder), ('\??\' + $Case.Old), ('\??\' + $Case.Folder))
}

# What Windows does at its start with the pairs, in order, passing over a pair that cannot be done. Only the case's own
# pairs are done: each of the others names nothing that is there.
function Invoke-WtPs7Renames {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$Value)
  $words = @($Value -split '\|')
  for ($i = 0; $i + 1 -lt $words.Count; $i += 2) {
    if (-not $words[$i].StartsWith('\??\' + $Case.Dir, [StringComparison]::OrdinalIgnoreCase) -or $words[$i + 1] -eq '') { continue }
    $from = Assert-ConformancePath -ConformanceHome $testHome -Path $words[$i].Substring(4)
    $to = Assert-ConformancePath -ConformanceHome $testHome -Path $words[$i + 1].Substring(4)
    try { [IO.Directory]::Move($from, $to) } catch { }
  }
}

# A host with the old version in 7, as Update-AgentspacePowerShell7 finds it, and a release that holds the pin's.
function New-WtPs7Update {
  param([AllowNull()][string[]]$Value, [string]$Settings = '')
  $c = New-WtPs7Case
  New-WtPs7Installed -Folder $c.Folder -Version $ps7Old
  $entries = Get-WtPs7Entries -Version $c.Version
  if ($Settings -ne '') { $entries['powershell.config.json'] = $script:WtUtf8.GetBytes($Settings) }
  $sha = Set-WtPs7Asset -Case $c -Bytes (New-WtPs7Zip -Entries $entries)
  $c | Add-Member -NotePropertyName Entries -NotePropertyValue $entries
  $c | Add-Member -NotePropertyName Sha -NotePropertyValue $sha
  $c | Add-Member -NotePropertyName Key -NotePropertyValue (New-WtPs7Key -Value $Value)
  $c | Add-Member -NotePropertyName Notice -NotePropertyValue ('This host has PowerShell {0} until its next start, which puts {1} in its place' -f $ps7Old, $c.Version)
  return $c
}

function Invoke-WtPs7Update {
  param([Parameter(Mandatory)]$Case, [string]$Sha256 = '')
  if ($Sha256 -eq '') { $Sha256 = $Case.Sha }
  $r = Invoke-WtPs7 -Case $Case -Shell $script:WtPwsh -Mode 'update' -Sha256 $Sha256 -SessionKey $Case.Key.Path
  Assert-WtEqual $r.ExitCode 0 ('An update is never a failed install; {0}' -f (Format-WtRun $r))
  Assert-WtEqual $r.Stderr.Trim() '' 'stderr'
  return $r
}

# A warning of an update that did not come about: its two ends.
function Assert-WtPs7NotBrought {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$Said, [string]$Because = '')
  $start = '1 PowerShell {0} could not be brought to {1}: {2}' -f $ps7Old, $Case.Version, $Because
  Assert-Wt ($Said.StartsWith($start, [StringComparison]::Ordinal)) ("The warning MUST start '{0}': {1}" -f $start, $Said)
  Assert-Wt ($Said.EndsWith('; the host is usable, and the next sync tries again', [StringComparison]::Ordinal)) ('The warning''s end: {0}' -f $Said)
}

# --- agentspace-tools.ps1's two removals, from its parse tree, under PowerShell 7 as the patch run starts it --------
# A run of one of them with a stand-in for the log. -Mode old: Remove-AgentspaceOldPowerShell7. -Mode msi:
# Remove-AgentspacePowerShell7Msi with the test's own keys and msiexec.
function Invoke-WtPs7Tools {
  param([Parameter(Mandatory)][string]$Mode, [Parameter(Mandatory)][string]$Folder, [string[]]$Keys = @(), [string]$Msiexec = '')
  $dir = New-WtCase -TestHome $testHome
  $ast = Get-WtScriptAst -Name 'agentspace-tools.ps1'
  $defs = @($ast.EndBlock.Statements | Where-Object { $_ -is [System.Management.Automation.Language.FunctionDefinitionAst] } | ForEach-Object { $_.Extent.Text })
  $text = "param([string]`$Mode, [string]`$Folder, [string]`$RecordKey, [string]`$ComponentsKey, [string]`$SharedKey, [string]`$EnvironmentKey, [string]`$MsiexecPath)`n" +
    "`$ErrorActionPreference = 'Stop'`n" +
    ($defs -join "`n`n") + "`n" +
    "function Write-AgentspaceLog([string]`$Text) { [Console]::Out.WriteLine('wt:' + `$Text) }`n" +
    "try {`n" +
    "  if (`$Mode -eq 'old') { Remove-AgentspaceOldPowerShell7 `$Folder }`n" +
    "  if (`$Mode -eq 'msi') { Remove-AgentspacePowerShell7Msi `$Folder `$RecordKey `$ComponentsKey `$SharedKey `$EnvironmentKey `$MsiexecPath }`n" +
    "} catch { [Console]::Error.WriteLine(`$_.Exception.Message); exit 1 }`nexit 0`n"
  $driver = Join-Path $dir 'driver.ps1'
  Write-WtText -TestHome $testHome -Path $driver -Text $text
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{}
  $argList = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $driver, $Mode, $Folder) + $Keys
  if ($Msiexec) { $argList += $Msiexec }
  $r = Start-ConformanceProcess -FilePath $script:WtPwsh -Arguments $argList -ChildEnvironment $childEnv -TimeoutSeconds 120 -WorkingDirectory $testHome.UserProfile
  Assert-Wt (-not $r.TimedOut) 'The run MUST end, and it timed out'
  $said = @(Get-WtLines -Text $r.Stdout | Where-Object { $_.StartsWith('wt:', [StringComparison]::Ordinal) } | ForEach-Object { $_.Substring(3) }) -join "`n"
  return [pscustomobject]@{ ExitCode = $r.ExitCode; Said = $said; Stderr = $r.Stderr.Trim(); Stdout = $r.Stdout }
}

# What a registry key holds, as `name=value` lines sorted by name; the value of a REG_EXPAND_SZ is not expanded.
function Get-WtPs7Values {
  param([Parameter(Mandatory)][string]$Sub)
  $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($Sub)
  if ($null -eq $key) { return '' }
  try {
    return (@($key.GetValueNames() | Sort-Object | ForEach-Object { '{0}={1}' -f $_, $key.GetValue($_, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames) }) -join "`n")
  } finally { $key.Dispose() }
}

function Set-WtPs7Value {
  param([Parameter(Mandatory)][string]$Sub, [Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)]$Value, [string]$Kind = 'String')
  if (-not $Sub.StartsWith('Software\agentspace-test-', [StringComparison]::Ordinal)) { throw 'Refusing to write outside the test''s own key' }
  $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($Sub)
  try { $key.SetValue($Name, $Value, [Microsoft.Win32.RegistryValueKind]$Kind) } finally { $key.Dispose() }
}

# The MSI's record of a PowerShell 7 of before, as Windows Installer and the MSI leave it, under the test's own key:
# the product code, its name as Windows Installer packs it, its components' files, a count of 1 and one of 5 that were
# there before, and the machine PATH. A stand-in msiexec notes its arguments and what the counts and the PATH are as it runs, and
# exits with the codes given, one for each run, the last one from then on. -Change puts other values in the record.
function New-WtPs7Msi {
  param([hashtable]$Change = @{}, [int[]]$Codes = @(0), [switch]$NoComponents, [switch]$NoRecord)
  $pin = Get-WtPinConstant -Ast (Get-WtScriptAst -Name 'powershell-7.ps1') -Name 'powershell-7.ps1' -Variable 'PowerShell7Version'
  $dir = New-WtCase -TestHome $testHome
  $folder = Join-Path $dir 'pf\PowerShell\7'
  Write-WtBytes -TestHome $testHome -Path (Join-Path $folder 'pwsh.exe') -Bytes (Get-WtPs7Program -Version $pin)
  $key = New-WtPs7Key -Value $null
  $root = 'Software\' + $key.Name
  $product = '{1A2B3C4D-5E6F-7081-92A3-B4C5D6E7F809}'
  $packed = 'D4C3B2A1F6E51807293A4B5C6D7E8F90'
  $m = [pscustomobject]@{
    Key = $key
    Folder = $folder
    Product = $product
    Pin = $pin
    Record = $root + '\Record'
    Components = $root + '\Components'
    Shared = $root + '\SharedDLLs'
    Environment = $root + '\Environment'
    Bin = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'msiexec')
    Msiexec = ''
    PathBefore = ''
    PathAfter = ''
    SharedBefore = ''
  }
  if (-not $NoRecord) {
    $record = @{ SemanticVersion = $ps7Old; InstallLocation = $folder + '\'; ProductCode = $product }
    foreach ($name in $Change.Keys) { $record[$name] = $Change[$name] }
    foreach ($name in $record.Keys) { Set-WtPs7Value -Sub $m.Record -Name $name -Value $record[$name] }
  }
  $components = [ordered]@{
    '00000000000000000000000000000001' = @($packed, (Join-Path $folder 'pwsh.exe'))
    '00000000000000000000000000000002' = @($packed, (Join-Path $folder 'Modules\x.psd1'))
    '00000000000000000000000000000003' = @($packed, (Join-Path $folder 'shared.dll'))
    '00000000000000000000000000000004' = @($packed, ($folder + '\'))
    '00000000000000000000000000000005' = @($packed, 'C:\agentspace-test-none\other.dll')
    '00000000000000000000000000000006' = @('00000000000000000000000000000000', (Join-Path $folder 'another-product.dll'))
    '00000000000000000000000000000007' = @($packed, ($folder + '-preview\z.dll'))
    '00000000000000000000000000000008' = @($packed, (Join-Path $folder 'counted-once.dll'))
  }
  if ($NoComponents) { $components = [ordered]@{ '00000000000000000000000000000006' = $components['00000000000000000000000000000006'] } }
  foreach ($name in $components.Keys) { Set-WtPs7Value -Sub ($m.Components + '\' + $name) -Name $components[$name][0] -Value $components[$name][1] }
  Set-WtPs7Value -Sub $m.Shared -Name (Join-Path $folder 'shared.dll') -Value 5 -Kind 'DWord'
  Set-WtPs7Value -Sub $m.Shared -Name (Join-Path $folder 'counted-once.dll') -Value 1 -Kind 'DWord'
  Set-WtPs7Value -Sub $m.Shared -Name 'C:\agentspace-test-none\k.dll' -Value 1 -Kind 'DWord'
  $m.PathBefore = '%SystemRoot%\system32;' + $folder + '\;C:\agentspace-test-none\x\;;' + $folder + '-preview\;C:\agentspace-test-none\tail'
  $m.PathAfter = '%SystemRoot%\system32;' + $folder + ';C:\agentspace-test-none\x\;;' + $folder + '-preview\;C:\agentspace-test-none\tail'
  Set-WtPs7Value -Sub $m.Environment -Name 'Path' -Value $m.PathBefore -Kind 'ExpandString'
  $m.SharedBefore = Get-WtPs7Values -Sub $m.Shared
  Write-WtText -TestHome $testHome -Path (Join-Path $m.Bin 'codes.txt') -Text ((@($Codes) -join "`r`n") + "`r`n")
  $m.Msiexec = Join-Path $m.Bin 'msiexec-standin.cmd'
  # The run's number picks its code. reg.exe only reads the test's own key.
  Write-WtText -TestHome $testHome -Path $m.Msiexec -Text ("@echo off`r`n" +
    "setlocal enabledelayedexpansion`r`n" +
    ">>`"%~dp0calls.txt`" echo %*`r`n" +
    "reg query `"HKCU\$($m.Shared)`" > `"%~dp0shared-at-run.txt`" 2>nul`r`n" +
    "reg query `"HKCU\$($m.Environment)`" /v Path > `"%~dp0path-at-run.txt`" 2>nul`r`n" +
    "set N=0`r`n" +
    "for /f `"usebackq`" %%L in (`"%~dp0calls.txt`") do set /a N+=1`r`n" +
    "set I=0`r`n" +
    "for /f `"usebackq`" %%C in (`"%~dp0codes.txt`") do (`r`n" +
    "  set /a I+=1`r`n" +
    "  if !I! leq !N! set CODE=%%C`r`n" +
    ")`r`n" +
    "exit /b %CODE%`r`n")
  return $m
}

function Invoke-WtPs7Msi {
  param([Parameter(Mandatory)]$Msi)
  $keys = @($Msi.Record, $Msi.Components, $Msi.Shared, $Msi.Environment | ForEach-Object { 'HKCU:\' + $_ })
  return Invoke-WtPs7Tools -Mode 'msi' -Folder $Msi.Folder -Keys $keys -Msiexec $Msi.Msiexec
}

function Get-WtPs7MsiCalls {
  param([Parameter(Mandatory)]$Msi)
  $p = Join-Path $Msi.Bin 'calls.txt'
  if (-not (Test-Path -LiteralPath $p)) { return @() }
  return @(Get-WtLines -Text (Read-WtText -Path $p) | ForEach-Object { $_.Trim() })
}

# The counts as msiexec's last run saw them, as `name=number` lines sorted by name, from reg.exe's own form.
function Get-WtPs7CountsAtRun {
  param([Parameter(Mandatory)]$Msi)
  $rows = foreach ($line in (Get-WtLines -Text (Read-WtText -Path (Join-Path $Msi.Bin 'shared-at-run.txt')))) {
    if ($line -cmatch '\A {4}(.+?) {4}REG_DWORD {4}0x([0-9a-fA-F]+)\s*\z') { '{0}={1}' -f $Matches[1], [Convert]::ToInt32($Matches[2], 16) }
  }
  return (@($rows | Sort-Object) -join "`n")
}

# The machine PATH of the test's key, and its kind.
function Get-WtPs7Path {
  param([Parameter(Mandatory)]$Msi)
  $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($Msi.Environment)
  try { return ('{0} {1}' -f $key.GetValueKind('Path'), $key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)) } finally { $key.Dispose() }
}

# --- The CloudWatch agent's step (D120, D121; operator.md, "Which CloudWatch agent a host gets"): the parse tree's parts ---
# Plant tags: a case whose name carries [W-NAME] is meant to fail on that plant, and [control] marks a case
# that no plant is meant to fail (target\runs\windows\plants\table.md lists both).
$cwNames = @('CloudWatchAgentVersion', 'CloudWatchAgentMsiSha256', 'CloudWatchAgentBase')
$cwFunction = 'Install-AgentspaceCloudWatchAgent'
$cwHelpers = @('Install-AgentspaceCloudWatchAgent', 'Get-AgentspaceCloudWatchState', 'Invoke-AgentspaceMsiexec', 'Invoke-AgentspaceProgram', 'Invoke-AgentspaceProgramLimited', 'ConvertTo-AgentspaceArgument', 'Test-AgentspaceSameBytes', 'Copy-AgentspaceFile', 'Write-AgentspaceOut', 'Write-AgentspaceError', 'Write-AgentspaceWarning')
$cwCallArgs = '$CloudWatchAgentVersion $CloudWatchAgentMsiSha256 $CloudWatchAgentBase (Join-Path $PSScriptRoot ''cloudwatch-agent.json'') $cloudWatchRecord $cloudWatchMsiexec $pwsh7Path $cloudWatchCtl $cloudWatchVersionFile $cloudWatchService $cloudWatchCtlLimitSeconds $cloudWatchServiceWaitSeconds'
$cwWarningBody = '{ Write-AgentspaceWarning (''install.ps1: warning: the CloudWatch agent was not set up: '' + $_.Exception.Message + ''; memory is not reported, the host is usable, and the next sync tries again'') }'
$cwRuns = @{}
# The service name every run case passes in place of install.ps1's $cloudWatchService (AmazonCloudWatchAgent): a
# name no machine has, so that a driver which ever reached the laptop's service controller would find nothing and
# change nothing. The real name stays in install.ps1, held by its one call, which the (pin) and (call) cases check.
$cwTestService = 'AgentspaceTestCloudWatch'

# The one call of the step's function in install.ps1, and the try that holds it.
function Get-WtCwCall {
  param([Parameter(Mandatory)]$Ast)
  $calls = @($Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq $cwFunction }, $true))
  if ($calls.Count -ne 1) { throw ('install.ps1 MUST call {0} exactly once, and calls it {1} times' -f $cwFunction, $calls.Count) }
  return $calls[0]
}

function Get-WtCwTry {
  param([Parameter(Mandatory)]$Ast)
  $try = (Get-WtCwCall -Ast $Ast).Parent
  while ($null -ne $try -and -not ($try -is [System.Management.Automation.Language.TryStatementAst])) { $try = $try.Parent }
  if ($null -eq $try -or @($try.CatchClauses).Count -ne 1) { throw 'The call MUST sit inside a try with one catch' }
  return $try
}

# The calls of one command in the step's function, each as its extent text with LF line breaks.
function Get-WtCwStepCalls {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string]$Command)
  $def = @($Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ieq $cwFunction }, $true))
  if ($def.Count -ne 1) { throw ('install.ps1 MUST define {0} exactly once, and defines it {1} times' -f $cwFunction, $def.Count) }
  return @($def[0].FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq $Command }, $true) | ForEach-Object { $_.Extent.Text -replace "`r`n", "`n" })
}

# A limit as install.ps1 holds it: the variable assigned once, at the top level, one integer.
function Get-WtCwTopInt {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)][string]$Variable)
  $all = @($Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and $n.Left -is [System.Management.Automation.Language.VariableExpressionAst] -and $n.Left.VariablePath.UserPath -ieq $Variable }, $true))
  if ($all.Count -ne 1) { throw ('install.ps1 MUST assign ${0} exactly once, and assigns it {1} times' -f $Variable, $all.Count) }
  if (@($Ast.EndBlock.Statements) -notcontains $all[0]) { throw ('${0} MUST be assigned at the top level' -f $Variable) }
  $right = $all[0].Right
  if (-not ($right -is [System.Management.Automation.Language.CommandExpressionAst] -and $right.Expression -is [System.Management.Automation.Language.ConstantExpressionAst] -and $right.Expression.Value -is [int])) {
    throw ('${0} MUST be assigned one integer, and is assigned {1}' -f $Variable, $right.Extent.Text)
  }
  return [int]$right.Expression.Value
}

# The ctl's limit as install.ps1 holds it: $cloudWatchCtlLimitSeconds.
function Get-WtCwCtlLimit { param([Parameter(Mandatory)]$Ast) return (Get-WtCwTopInt -Ast $Ast -Variable 'cloudWatchCtlLimitSeconds') }

# The service's wait as install.ps1 holds it: $cloudWatchServiceWaitSeconds.
function Get-WtCwServiceWait { param([Parameter(Mandatory)]$Ast) return (Get-WtCwTopInt -Ast $Ast -Variable 'cloudWatchServiceWaitSeconds') }

# The step's waits for the service, each as its extent text: every call of a method named WaitForStatus in the function.
function Get-WtCwWaitCalls {
  param([Parameter(Mandatory)]$Ast)
  $def = @($Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ieq $cwFunction }, $true))
  if ($def.Count -ne 1) { throw ('install.ps1 MUST define {0} exactly once, and defines it {1} times' -f $cwFunction, $def.Count) }
  return @($def[0].FindAll({ param($n) $n -is [System.Management.Automation.Language.InvokeMemberExpressionAst] -and $n.Member -is [System.Management.Automation.Language.StringConstantExpressionAst] -and $n.Member.Value -ieq 'WaitForStatus' }, $true) | ForEach-Object { $_.Extent.Text })
}

# How Invoke-AgentspaceProgramLimited ends a program past its limit (D121; #0612, #0634), found from parse trees and tokens
# and never by matching text: PowerShell's for install.ps1, and the C# compiler's own, which PowerShell 7 carries, for the
# C# the function gives Add-Type, a string to PowerShell's parser. A comment in either is no code. Returns one line per
# problem; none means that:
# - No code of install.ps1 names taskkill, tskill, wmic, Stop-Process or its aliases, GetProcessById, OpenProcess or a
#   Terminate, and its two Kills are of the objects that the same functions started, so nothing in it ends a program that it reaches by
#   its number.
# - Start makes a job, starts the program suspended, puts it in the job and resumes it, and Wait waits for it and past the
#   limit ends the job: each method makes exactly those calls, in that order.
# - The C# sets no limit on the job, so none that ends what is in it when its last handle is closed, and it reads no
#   program's number.
# - A program that has run is never started again. In Start nothing follows the resume but the return, and the try whose catch
#   warns and goes on to the plain start holds the type and Start alone, with Wait right after it.
# - Each wait of the plain start has a limit.
# It cannot see a name put together at run time or what another program that install.ps1 starts ends.
# The [W-LIMIT-RUN...] cases run the function to see what Windows does with those calls.
$limitFunction = 'Invoke-AgentspaceProgramLimited'
$limitCalls = [ordered]@{
  Start = @(
    'CreateJobObjectW(IntPtr.Zero, null)'
    'CreateProcessW(null, new StringBuilder(commandLine), IntPtr.Zero, IntPtr.Zero, true, CreateSuspended, IntPtr.Zero, null, ref startup, out program)'
    'AssignProcessToJobObject(running.job, running.process)'
    'ResumeThread(program.Thread)'
    'TerminateProcess(running.process, 1)'
    'WaitForSingleObject(running.process, 10000)')
  Wait = @(
    'WaitForSingleObject(process, milliseconds)'
    'TerminateJobObject(job, 1)'
    'TerminateProcess(process, 1)')
}
$limitFirstStart = 'if -not (''AgentspaceLimitedProgram'' -as [type]) { Add-Type }; $program = [AgentspaceLimitedProgram]::Start(''"'' + $FilePath + ''" '' + $arguments); catch Write-AgentspaceWarning; if ($null -ne $program) { return $program.Wait($LimitSeconds * 1000) }'
function Get-WtLimitProblems {
  param([Parameter(Mandatory)][string]$Text)
  $tokens = $null; $errors = $null
  $parsed = [System.Management.Automation.Language.Parser]::ParseInput($Text, [ref]$tokens, [ref]$errors)
  if (@($errors).Count -gt 0) { return @('The script does not parse') }
  $defs = @($parsed.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ieq $limitFunction }, $true))
  if ($defs.Count -ne 1) { return @('The script MUST define ' + $limitFunction + ' once, and defines it ' + $defs.Count + ' times') }
  $def = $defs[0]
  $problems = @()

  # The C#: the one string the script's one Add-Type is given.
  $adds = @($parsed.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq 'Add-Type' }, $true))
  $source = $null
  if ($adds.Count -eq 1 -and @($adds[0].CommandElements).Count -eq 3 -and $adds[0].CommandElements[1].Extent.Text -ceq '-TypeDefinition' -and $adds[0].CommandElements[2] -is [System.Management.Automation.Language.StringConstantExpressionAst]) { $source = $adds[0].CommandElements[2] }
  else { $problems += 'The script MUST make one type, by Add-Type -TypeDefinition and one constant string' }

  # The version probe moved to powershell-7.ps1. Both scripts still have the same limits on stopping a process.
  $doorTokens = $null; $doorErrors = $null
  $door = [System.Management.Automation.Language.Parser]::ParseInput((Read-WtScriptText 'powershell-7.ps1'), [ref]$doorTokens, [ref]$doorErrors)
  if (@($doorErrors).Count -gt 0) { return @('The PowerShell 7 installer does not parse') }
  $code = @($tokens | Where-Object { $_.Kind -ne [System.Management.Automation.Language.TokenKind]::Comment -and ($null -eq $source -or $_.Extent.StartOffset -ne $source.Extent.StartOffset) })
  $code += @($doorTokens | Where-Object { $_.Kind -ne [System.Management.Automation.Language.TokenKind]::Comment })
  foreach ($word in @('taskkill', 'tskill', 'wmic', 'Stop-Process', 'GetProcessById', 'OpenProcess', 'Terminate')) {
    $named = @($code | Where-Object { $_.Text -match ('(?i)(?<![a-z])' + $word + '(?![a-z])') })
    if ($named.Count -gt 0) { $problems += ('No code MAY name ' + $word + ', and it is named ' + $named.Count + ' times') }
  }
  $aliases = @($door, $parsed | ForEach-Object { $_.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -in 'spps', 'kill' }, $true) })
  if ($aliases.Count -gt 0) { $problems += ('No code MAY run an alias of Stop-Process, and ' + $aliases[0].GetCommandName() + ' is run') }
  $kills = @($door, $parsed | ForEach-Object { $_.FindAll({ param($n) $n -is [System.Management.Automation.Language.InvokeMemberExpressionAst] -and $n.Member.Extent.Text.Trim("'", '"') -ieq 'Kill' }, $true) })
  # That of the program with a limit, and that of the PowerShell 7 that is asked for its version (#0672): each of $process,
  # which that same function started, and given to it once.
  $asks = @($door.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq 'Test-AgentspacePowerShell7' }, $true))
  $mine = @(@($def) + $asks | ForEach-Object { $_.FindAll({ param($n) $n -is [System.Management.Automation.Language.InvokeMemberExpressionAst] -and $n.Extent.Text -ceq '$process.Kill()' }, $true) })
  $started = @(@($def) + $asks | ForEach-Object { $_.FindAll({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and $n.Left.Extent.Text -ieq '$process' }, $true) } | ForEach-Object { $_.Right.Extent.Text })
  $start = '[System.Diagnostics.Process]::Start($startInfo)'
  if ($asks.Count -ne 1 -or $kills.Count -ne 2 -or $mine.Count -ne 2 -or ($started -join ', ') -cne "$start, $start") {
    $problems += ('The two Kills MUST be $process.Kill() of the program that the same function started, and called are: ' + (@($kills | ForEach-Object { Format-WtPinText $_ }) -join ', ') + ', $process being ' + ($started -join ', '))
  }
  $waits = @($def.FindAll({ param($n) $n -is [System.Management.Automation.Language.InvokeMemberExpressionAst] -and $n.Member.Extent.Text -ieq 'WaitForExit' }, $true) | ForEach-Object { $_.Extent.Text }) -join ', '
  if ($waits -cne '$process.WaitForExit($LimitSeconds * 1000), $process.WaitForExit(10000)') { $problems += ('The plain start MUST wait for its limit and then for 10 seconds, and waits by: ' + $waits) }

  # The first start: the try that goes on to the plain one, statement by statement, and what comes right after it.
  $body = @($def.Body.EndBlock.Statements)
  $tries = @($body | Where-Object { $_ -is [System.Management.Automation.Language.TryStatementAst] })
  $said = @()
  if ($tries.Count -ge 1) {
    foreach ($s in $tries[0].Body.Statements) {
      if ($s -is [System.Management.Automation.Language.IfStatementAst]) { $said += ('if ' + $s.Clauses[0].Item1.Extent.Text + ' { ' + (@($s.Clauses[0].Item2.Statements | ForEach-Object { ($_.Extent.Text -split '\s')[0] }) -join '; ') + ' }') } else { $said += (Format-WtPinText $s) }
    }
    foreach ($c in $tries[0].CatchClauses) { $said += ('catch ' + (@($c.Body.Statements | ForEach-Object { ($_.Extent.Text -split '\s')[0] }) -join '; ')) }
    $said += (Format-WtPinText $body[$body.IndexOf($tries[0]) + 1])
  }
  if (($said -join '; ') -cne $limitFirstStart) { $problems += ('A program that has run MUST NOT be started again: the first start MUST be ' + $limitFirstStart + ', and is ' + ($said -join '; ')) }
  if ($null -eq $source) { return $problems }

  # The C#'s own parse tree.
  if (-not ('Microsoft.CodeAnalysis.CSharp.CSharpSyntaxTree' -as [type])) { [void][Reflection.Assembly]::LoadFrom((Join-Path $PSHOME 'Microsoft.CodeAnalysis.CSharp.dll')) }
  $tree = [Microsoft.CodeAnalysis.CSharp.CSharpSyntaxTree]::ParseText($source.Value)
  $wrong = @($tree.GetDiagnostics())
  if ($wrong.Count -gt 0) { $problems += ('The C# MUST parse: ' + $wrong[0].ToString()) }
  $root = $tree.GetRoot()
  $nodes = @($root.DescendantNodes())
  $names = @($root.DescendantTokens() | Where-Object { $_.Parent.GetType().Name -cne 'LiteralExpressionSyntax' } | ForEach-Object { $_.ValueText })
  if ($names -ccontains 'SetInformationJobObject') { $problems += 'The job MUST have no limit of its own (kill-on-close is one), and the C# names SetInformationJobObject' }
  foreach ($word in @('OpenProcess', 'GetProcessById', 'Kill', 'Diagnostics')) { if ($names -ccontains $word) { $problems += ('The C# MUST reach no program by its number, and names ' + $word) } }
  if (@($names | Where-Object { $_ -ceq 'ProcessId' }).Count -ne 1) { $problems += 'The C# MUST NOT read a program''s number: ProcessId is named once, where the structure is laid out' }
  $flag = @($nodes | Where-Object { $_.GetType().Name -ceq 'VariableDeclaratorSyntax' -and $_.Identifier.ValueText -ceq 'CreateSuspended' })
  if ($flag.Count -ne 1 -or $flag[0].Initializer.Value.ToString() -cne '0x4') { $problems += 'The program MUST be started suspended: CreateSuspended MUST be CREATE_SUSPENDED, 0x4' }

  # Each method's calls of the functions $limitCalls names: those, each once, by exactly its text, in that order.
  $watched = @($limitCalls.Values | ForEach-Object { $_ } | ForEach-Object { $_.Substring(0, $_.IndexOf('(')) } | Select-Object -Unique)
  $calls = @($nodes | Where-Object { $_.GetType().Name -ceq 'InvocationExpressionSyntax' -and $watched -ccontains $_.Expression.ToString() })
  $by = @{}
  foreach ($c in $calls) { $by[$c.Expression.ToString()] = $c }
  if ($by.ContainsKey('CreateProcessW') -and [string]$by['CreateProcessW'].ArgumentList.Arguments[5] -cne 'CreateSuspended') { $problems += ('The program MUST be started suspended, and its flags are ' + $by['CreateProcessW'].ArgumentList.Arguments[5]) }
  if (-not ($by.ContainsKey('AssignProcessToJobObject') -and $by.ContainsKey('ResumeThread')) -or $by['AssignProcessToJobObject'].SpanStart -gt $by['ResumeThread'].SpanStart) { $problems += 'The program MUST be put in the job before it is resumed' }
  if (-not $by.ContainsKey('TerminateJobObject')) { $problems += 'The job MUST be ended past the limit, and never is' }
  $expected = 0
  foreach ($method in $limitCalls.Keys) {
    $expected += $limitCalls[$method].Count
    $in = @($nodes | Where-Object { $_.GetType().Name -ceq 'MethodDeclarationSyntax' -and $_.Identifier.ValueText -ceq $method -and $null -ne $_.Body })
    $made = @($calls | Where-Object { $in.Count -eq 1 -and $in[0].Span.Contains($_.Span) } | ForEach-Object { $_.ToString() -replace '\s+', ' ' })
    if (($made -join '; ') -cne ($limitCalls[$method] -join '; ')) { $problems += ($method + ' MUST call, in this order, ' + ($limitCalls[$method] -join '; ') + ', and calls ' + ($made -join '; ')) }
  }
  if ($calls.Count -ne $expected) { $problems += 'No other part of the C# MAY start, wait for or end a program' }
  # What failed after the resume would lead to a second start of a program that has run, so only the return follows it.
  $resume = @($nodes | Where-Object { $_.GetType().Name -ceq 'IfStatementSyntax' -and $_.Condition.ToString() -ceq 'ResumeThread(program.Thread) == uint.MaxValue' })
  $after = ''
  if ($resume.Count -eq 1) { $after = @($resume[0].Parent.Statements | Where-Object { $_.SpanStart -gt $resume[0].SpanStart } | ForEach-Object { $_.ToString() -replace '\s+', ' ' }) -join ' ' }
  if ($after -cne 'resumed = true; return running;') { $problems += ('In Start nothing MAY follow the resume but the return, and what follows is: ' + $after) }
  return $problems
}

# The only two uses of $download are its assignment and the splat. A later change to either
# timeout, by index, member or method, would be a third use.
$cwDownload = '$download = @{ UseBasicParsing = $true; Uri = $msiUrl; OutFile = $msiPath; TimeoutSec = 600; OperationTimeoutSeconds = 60 }'
function Get-WtCwDownloadProblems {
  param([Parameter(Mandatory)][string]$Text)
  $tokens = $null; $errors = $null
  $parsed = [System.Management.Automation.Language.Parser]::ParseInput($Text, [ref]$tokens, [ref]$errors)
  if (@($errors).Count -gt 0) { return 'The script does not parse' }
  $defs = @($parsed.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ieq $cwFunction }, $true))
  if ($defs.Count -ne 1) { return 'The script MUST define the CloudWatch step once' }
  $uses = @($defs[0].FindAll({ param($n) $n -is [System.Management.Automation.Language.VariableExpressionAst] -and $n.VariablePath.UserPath -ieq 'download' }, $true))
  if ($uses.Count -ne 2) { return 'The step MUST set $download once and splat it once' }
  $assignment = $uses[0].Parent
  if ($assignment -isnot [System.Management.Automation.Language.AssignmentStatementAst] -or (Format-WtPinText $assignment) -cne $cwDownload) {
    return 'The download MUST carry both limits in its one assignment'
  }
  $calls = @($defs[0].FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq 'Invoke-WebRequest' }, $true))
  if ($calls.Count -ne 1 -or (Format-WtPinText $calls[0]) -cne 'Invoke-WebRequest @download' -or $assignment.Extent.EndOffset -gt $calls[0].Extent.StartOffset) {
    return 'The step MUST call Invoke-WebRequest @download once after the assignment'
  }
}

# One argument as a Windows command line holds it: quoted when it has white space.
function Format-WtCwArgument {
  param([Parameter(Mandatory)][string]$Text)
  if ($Text -match '\s') { return '"' + $Text + '"' }
  return $Text
}

function Format-WtCwLiteral { param([Parameter(Mandatory)][string]$Text) return "'" + $Text.Replace("'", "''") + "'" }

# The reason a failed step gives, in the one warning line install.ps1 prints.
function Get-WtCwWarning {
  param([Parameter(Mandatory)][string]$Reason)
  return 'install.ps1: warning: the CloudWatch agent was not set up: ' + $Reason + '; memory is not reported, the host is usable, and the next sync tries again'
}

# The driver: the step's function and the helpers it calls, and the try that calls it, all taken from
# install.ps1's parse tree alone, under stand-ins for the service cmdlets; the variables the try names are
# the case's. It ends with exit 0, so a catch that exits shows as another status.
function Get-WtCwDriver {
  param([Parameter(Mandatory)]$Ast, [Parameter(Mandatory)]$Case)
  $defs = @($cwHelpers | ForEach-Object { Get-WtFunctionText -Ast $Ast -Name 'install.ps1' -Function $_ })
  $try = ((Get-WtCwTry -Ast $Ast).Extent.Text -replace "`r`n", "`n")
  $vars = @(
    ('$CloudWatchAgentVersion = ' + (Format-WtCwLiteral $Case.Version)),
    ('$CloudWatchAgentMsiSha256 = ' + (Format-WtCwLiteral $Case.HashGiven)),
    ('$CloudWatchAgentBase = ' + (Format-WtCwLiteral $Case.Base)),
    ('$cloudWatchRecord = ' + (Format-WtCwLiteral $Case.Record)),
    ('$cloudWatchMsiexec = ' + (Format-WtCwLiteral $Case.Msiexec)),
    ('$pwsh7Path = ' + (Format-WtCwLiteral $Case.CtlRunner)),
    ('$cloudWatchCtl = ' + (Format-WtCwLiteral $Case.Ctl)),
    ('$cloudWatchVersionFile = ' + (Format-WtCwLiteral $Case.VersionFile)),
    ('$cloudWatchService = ' + (Format-WtCwLiteral $Case.Service)),
    ('$cloudWatchCtlLimitSeconds = ' + [int]$Case.CtlLimit),
    ('$cloudWatchServiceWaitSeconds = ' + [int]$Case.ServiceWait)
  )
  $standIns = @'
function Get-Service {
    [CmdletBinding()]
    param([string]$Name)
    $bin = __BIN__
    if ($Name -cne __SERVICE__) { return $null }
    $statusFile = Join-Path $bin 'service-status.txt'
    if (-not (Test-Path -LiteralPath $statusFile)) { return $null }
    $service = [pscustomobject]@{ Name = $Name; Status = [IO.File]::ReadAllText($statusFile).Trim(); StartType = [IO.File]::ReadAllText((Join-Path $bin 'service-start.txt')).Trim() }
    # WaitForStatus as ServiceController's: it records its call in waits.txt, returns at once when the status is the one
    # asked for, makes it so when the case says the service gets there, and otherwise waits out its timeout and throws.
    # With no timeout it waits 25 seconds, longer than any case's limit, as the real one would wait for ever.
    $wait = {
        param($Status, $Timeout)
        $bin = __BIN__
        $limit = 'none'
        if ($null -ne $Timeout) { $limit = [string]([TimeSpan]$Timeout).TotalSeconds }
        [IO.File]::AppendAllText((Join-Path $bin 'waits.txt'), ('WaitForStatus ' + $Status + ' ' + $limit + "`r`n"))
        $statusFile = Join-Path $bin 'service-status.txt'
        if ([IO.File]::ReadAllText($statusFile).Trim() -ceq [string]$Status) { return }
        if (Test-Path -LiteralPath (Join-Path $bin 'service-gets-there.txt')) {
            [IO.File]::WriteAllText($statusFile, ([string]$Status + "`r`n"))
            return
        }
        if ($null -eq $Timeout) { Start-Sleep -Seconds 25 } else { Start-Sleep -Milliseconds ([int]([TimeSpan]$Timeout).TotalMilliseconds) }
        throw 'Time out has expired and the operation has not been completed.'
    }
    $service | Add-Member -MemberType ScriptMethod -Name WaitForStatus -Value $wait
    return $service
}
function Set-Service {
    [CmdletBinding()]
    param([string]$Name, [string]$StartupType)
    $bin = __BIN__
    [IO.File]::AppendAllText((Join-Path $bin 'calls.txt'), ('Set-Service ' + $Name + ' ' + $StartupType + "`r`n"))
    # Windows' own words, as Windows PowerShell 5.1 says them.
    if (Test-Path -LiteralPath (Join-Path $bin 'set-service-fails.txt')) { throw ("Service '" + $Name + ' (' + $Name + ")' cannot be configured due to the following error: Access is denied") }
    [IO.File]::WriteAllText((Join-Path $bin 'service-start.txt'), ($StartupType + "`r`n"))
}
'@
  $standIns = $standIns.Replace('__BIN__', (Format-WtCwLiteral $Case.Bin)).Replace('__SERVICE__', (Format-WtCwLiteral $Case.Service))
  return "`$ErrorActionPreference = 'Stop'`n`$ProgressPreference = 'SilentlyContinue'`n" + ($vars -join "`n") + "`n" + ($defs -join "`n`n") + "`n" + $standIns + "`n" + $try + "`nexit 0`n"
}

# What a generated driver MUST define ahead of its try, found from the driver's own parse tree and never by matching
# text: Get-Service and Set-Service, each once, at the top level, so that the step's calls reach the stand-ins and
# never the laptop's service controller. Returns one line per problem; none means the driver is sound.
function Get-WtCwDriverStandInProblems {
  param([Parameter(Mandatory)][string]$Text)
  $tokens = $null; $errors = $null
  $parsed = [System.Management.Automation.Language.Parser]::ParseInput($Text, [ref]$tokens, [ref]$errors)
  if (@($errors).Count -gt 0) { return @('The driver does not parse') }
  $top = @($parsed.EndBlock.Statements)
  $tries = @($top | Where-Object { $_ -is [System.Management.Automation.Language.TryStatementAst] })
  if ($tries.Count -ne 1) { return @('The driver MUST hold one top-level try, and holds ' + $tries.Count) }
  $problems = @()
  foreach ($name in @('Get-Service', 'Set-Service')) {
    $defs = @($top | Where-Object { $_ -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $_.Name -ieq $name })
    if ($defs.Count -ne 1) { $problems += ('The driver MUST define {0} once at the top level, and defines it {1} times' -f $name, $defs.Count); continue }
    if ($defs[0].Extent.StartOffset -gt $tries[0].Extent.StartOffset) { $problems += ('The driver MUST define {0} ahead of its try' -f $name) }
  }
  return $problems
}

# The text of a driver with one top-level function cut out of it, for a planted driver.
function Remove-WtCwDriverFunction {
  param([Parameter(Mandatory)][string]$Text, [Parameter(Mandatory)][string]$Name)
  $tokens = $null; $errors = $null
  $parsed = [System.Management.Automation.Language.Parser]::ParseInput($Text, [ref]$tokens, [ref]$errors)
  $def = @($parsed.EndBlock.Statements | Where-Object { $_ -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $_.Name -ieq $Name })
  if ($def.Count -ne 1) { throw ('The driver MUST define {0} once to plant without it' -f $Name) }
  return $Text.Remove($def[0].Extent.StartOffset, $def[0].Extent.EndOffset - $def[0].Extent.StartOffset)
}

# The service name a driver assigns to $cloudWatchService at its top level, from its parse tree ($null when none).
function Get-WtCwDriverService {
  param([Parameter(Mandatory)][string]$Text)
  $tokens = $null; $errors = $null
  $parsed = [System.Management.Automation.Language.Parser]::ParseInput($Text, [ref]$tokens, [ref]$errors)
  $all = @($parsed.EndBlock.Statements | Where-Object { $_ -is [System.Management.Automation.Language.AssignmentStatementAst] -and $_.Left -is [System.Management.Automation.Language.VariableExpressionAst] -and $_.Left.VariablePath.UserPath -ieq 'cloudWatchService' })
  if ($all.Count -ne 1) { return $null }
  $right = $all[0].Right
  if ($right -is [System.Management.Automation.Language.CommandExpressionAst] -and $right.Expression -is [System.Management.Automation.Language.StringConstantExpressionAst]) { return [string]$right.Expression.Value }
  return $null
}

# One run of the step in PowerShell 7 against a stand-in release on loopback (Stall holds the
# second half of the MSI), a stand-in msiexec and a stand-in for the PowerShell that
# runs the ctl (each a .cmd that records its arguments in bin\calls.txt), and stand-ins for Get-Service and
# Set-Service. Nothing here starts msiexec, the real ctl or touches a service. $State says what the case finds:
#   Installed ($null or a version), Service ($null or @{ Status; Start }), Record ('none', 'same', 'different'),
#   Asset ('stand-in' or 'none'), Hash ('asset' or 'pinned'), MsiExit, CtlExit, MsiInstalls (the version the
#   MSI leaves; the pinned one by default), MsiStart, CtlStarts, SetServiceFails, NoConfig, CtlHangs (the ctl stand-in waits 15 seconds before it applies),
#   CtlLimit (the seconds the step waits for the ctl: install.ps1's own constant unless the case gives one),
#   ServiceWait (the seconds the step waits for the service to read Running: install.ps1's own constant unless the case
#   gives one), CtlLeavesStarting (the ctl leaves the service StartPending, not Running) and ServiceGetsThere (the
#   service reads Running once it is waited for).
# A run is made once however many cases read it.
function Get-WtCwRun {
  param([hashtable]$State = @{})
  $o = @{ Installed = $null; Service = $null; Record = 'none'; Asset = 'stand-in'; Stall = $false; Hash = 'asset'; MsiExit = 0; CtlExit = 0; MsiInstalls = $null; MsiStart = 'Automatic'; CtlStarts = $true; SetServiceFails = $false; NoConfig = $false; CtlHangs = $false; CtlLimit = $null; ServiceWait = $null; CtlLeavesStarting = $false; ServiceGetsThere = $false }
  foreach ($k in $State.Keys) { $o[$k] = $State[$k] }
  $key = (($o.Keys | Sort-Object | ForEach-Object { '{0}={1}' -f $_, ($o[$_] | ConvertTo-Json -Compress -Depth 3) }) -join ';')
  if ($cwRuns.ContainsKey($key)) { return $cwRuns[$key] }

  $ast = Get-WtScriptAst -Name 'install.ps1'
  $version = Get-WtPinConstant -Ast $ast -Name 'install.ps1' -Variable 'CloudWatchAgentVersion'
  $pinned = Get-WtPinConstant -Ast $ast -Name 'install.ps1' -Variable 'CloudWatchAgentMsiSha256'
  if ($o.Installed -eq '*') { $o.Installed = $version }
  if ($null -eq $o.CtlLimit) { $o.CtlLimit = Get-WtCwCtlLimit -Ast $ast }
  if ($null -eq $o.ServiceWait) { $o.ServiceWait = Get-WtCwServiceWait -Ast $ast }
  $dir = New-WtCase -TestHome $testHome
  $server = Get-WtPs7Server
  $leaf = 'cw-' + (Split-Path -Leaf $dir)
  $c = [pscustomobject]@{
    Dir = $dir
    Bin = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'bin')
    Pf = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'pf')
    Tmp = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'tmp')
    Release = New-WtFolder -TestHome $testHome -Path (Join-Path $script:ps7ServerRoot $leaf)
    Config = Join-Path $dir 'cloudwatch-agent.json'
    Record = Join-Path (New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'programdata')) 'cloudwatch-agent.json'
    Driver = Join-Path $dir 'driver.ps1'
    Version = $version
    Service = $cwTestService
    Ctl = Get-WtPinConstant -Ast $ast -Name 'install.ps1' -Variable 'cloudWatchCtl'
    MsiName = 'amazon-cloudwatch-agent.msi'
    AssetBytes = $script:WtUtf8.GetBytes('agentspace stand-in CloudWatch agent MSI')
    ConfigBytes = $null
    Base = $null
    Url = $null
    HashGiven = $null
    AssetHash = $null
    VersionFile = $null
    Msiexec = $null
    CtlRunner = $null
    CtlLimit = $o.CtlLimit
    ServiceWait = $o.ServiceWait
    Seconds = 0.0
    Result = $null
  }
  $c.VersionFile = Join-Path $c.Pf 'CWAGENT_VERSION'
  $c.Msiexec = Join-Path $c.Bin 'msiexec-standin.cmd'
  $c.CtlRunner = Join-Path $c.Bin 'ctl-runner-standin.cmd'
  $c.AssetHash = (Get-FileHash -InputStream ([IO.MemoryStream]::new($c.AssetBytes)) -Algorithm SHA256).Hash.ToLowerInvariant()
  $c.HashGiven = if ($o.Hash -eq 'asset') { $c.AssetHash } else { $pinned }

  # The release: windows/amd64/<version>/amazon-cloudwatch-agent.msi, or another version's alone.
  if ($o.Asset -eq 'stand-in') {
    $releaseDir = New-WtFolder -TestHome $testHome -Path (Join-Path $c.Release ('windows\amd64\' + $version))
    Write-WtBytes -TestHome $testHome -Path (Join-Path $releaseDir $c.MsiName) -Bytes $c.AssetBytes
  } else {
    $other = New-WtFolder -TestHome $testHome -Path (Join-Path $c.Release 'windows\amd64\0.0.1')
    Write-WtText -TestHome $testHome -Path (Join-Path $other $c.MsiName) -Text 'another version'
  }
  $c.Base = $server.Base + '/' + $leaf
  $c.Url = $c.Base + '/windows/amd64/' + $version + '/' + $c.MsiName

  # The staged config, as sync stages it beside install.ps1, and the record.
  if (-not $o.NoConfig) {
    $c.ConfigBytes = Read-WtBytes -Path (Join-Path $resolvedDir 'cloudwatch-agent.json')
    Write-WtBytes -TestHome $testHome -Path $c.Config -Bytes $c.ConfigBytes
    if ($o.Record -eq 'same') { Write-WtBytes -TestHome $testHome -Path $c.Record -Bytes $c.ConfigBytes }
    if ($o.Record -eq 'different') { Write-WtText -TestHome $testHome -Path $c.Record -Text "{`n  `"an older config`": true`n}`n" }
  }

  # What the host holds before the run.
  if ($null -ne $o.Installed) { Write-WtText -TestHome $testHome -Path $c.VersionFile -Text ($o.Installed + "`r`n") }
  if ($null -ne $o.Service) {
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'service-status.txt') -Text ($o.Service.Status + "`r`n")
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'service-start.txt') -Text ($o.Service.Start + "`r`n")
  }

  # The stand-ins: msiexec as the MSI's install (the version file, a stopped service of the start type the MSI
  # sets), and the ctl runner as the ctl (the service started).
  $installs = if ($null -ne $o.MsiInstalls) { $o.MsiInstalls } else { $version }
  $msiexecCmd = "@echo off`r`n" +
    "setlocal`r`n" +
    ">>`"%~dp0calls.txt`" echo msiexec %*`r`n" +
    "copy /y `"%~2`" `"%~dp0msi-seen.bin`" >nul`r`n" +
    "set /p CODE=<`"%~dp0msiexec-exit.txt`"`r`n" +
    "if not `"%CODE%`"==`"0`" if not `"%CODE%`"==`"3010`" exit /b %CODE%`r`n" +
    "set /p VFILE=<`"%~dp0version-file.txt`"`r`n" +
    "set /p INSTALLED=<`"%~dp0msi-installs.txt`"`r`n" +
    "set /p STARTTYPE=<`"%~dp0msi-start.txt`"`r`n" +
    ">`"%VFILE%`" echo %INSTALLED%`r`n" +
    ">`"%~dp0service-status.txt`" echo Stopped`r`n" +
    ">`"%~dp0service-start.txt`" echo %STARTTYPE%`r`n" +
    "exit /b %CODE%`r`n"
  $ctlCmd = "@echo off`r`n" +
    "setlocal`r`n" +
    ">>`"%~dp0calls.txt`" echo ctl %*`r`n" +
    "set /p CODE=<`"%~dp0ctl-exit.txt`"`r`n" +
    "if exist `"%~dp0ctl-hangs.txt`" ping -n 16 127.0.0.1 >nul`r`n" +
    ">`"%~dp0ctl-finished.txt`" echo finished`r`n" +
    "if not `"%CODE%`"==`"0`" goto failed`r`n" +
    "if exist `"%~dp0ctl-no-start.txt`" goto done`r`n" +
    "if exist `"%~dp0ctl-leaves-starting.txt`" goto starting`r`n" +
    ">`"%~dp0service-status.txt`" echo Running`r`n" +
    "goto done`r`n" +
    ":starting`r`n" +
    ">`"%~dp0service-status.txt`" echo StartPending`r`n" +
    ":done`r`n" +
    "echo amazon-cloudwatch-agent-ctl: configuration applied`r`n" +
    "exit /b 0`r`n" +
    ":failed`r`n" +
    "echo amazon-cloudwatch-agent-ctl: configuration not applied`r`n" +
    "1>&2 echo amazon-cloudwatch-agent-ctl: error: the configuration could not be applied`r`n" +
    "exit /b %CODE%`r`n"
  Write-WtText -TestHome $testHome -Path $c.Msiexec -Text $msiexecCmd
  Write-WtText -TestHome $testHome -Path $c.CtlRunner -Text $ctlCmd
  Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'version-file.txt') -Text ($c.VersionFile + "`r`n")
  Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'msi-installs.txt') -Text ($installs + "`r`n")
  Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'msi-start.txt') -Text ($o.MsiStart + "`r`n")
  Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'msiexec-exit.txt') -Text ("{0}`r`n" -f $o.MsiExit)
  Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'ctl-exit.txt') -Text ("{0}`r`n" -f $o.CtlExit)
  if ($o.CtlHangs) { Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'ctl-hangs.txt') -Text 'x' }
  if (-not $o.CtlStarts) { Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'ctl-no-start.txt') -Text 'x' }
  if ($o.SetServiceFails) { Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'set-service-fails.txt') -Text 'x' }
  if ($o.CtlLeavesStarting) { Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'ctl-leaves-starting.txt') -Text 'x' }
  if ($o.ServiceGetsThere) { Write-WtText -TestHome $testHome -Path (Join-Path $c.Bin 'service-gets-there.txt') -Text 'x' }

  $driver = Get-WtCwDriver -Ast $ast -Case $c
  if ($o.Stall) {
    Assert-WtEqual ([regex]::Matches($driver, 'OperationTimeoutSeconds = 60').Count) 1 'The stall limit to shorten'
    $driver = $driver.Replace('OperationTimeoutSeconds = 60', 'OperationTimeoutSeconds = 2')
  }
  Write-WtText -TestHome $testHome -Path $c.Driver -Text $driver
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{ TMP = $c.Tmp; TEMP = $c.Tmp }
  $argList = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $c.Driver)
  $clock = [Diagnostics.Stopwatch]::StartNew()
  if ($o.Stall) { $server.Hold() }
  try {
    $c.Result = Start-ConformanceProcess -FilePath $script:WtPwsh -Arguments $argList -ChildEnvironment $childEnv -TimeoutSeconds 120 -WorkingDirectory $testHome.UserProfile
    if ($o.Stall) { Assert-Wt $server.Holding 'The server MUST have held the second half of the MSI' }
  } finally {
    if ($o.Stall) { $server.Release(); $server.Mode = 'whole' }
  }
  $c.Seconds = $clock.Elapsed.TotalSeconds
  $cwRuns[$key] = $c
  return $c
}

# The calls the stand-ins recorded, in order: msiexec, ctl and Set-Service lines, each trimmed.
function Get-WtCwCalls {
  param([Parameter(Mandatory)]$Run)
  $p = Join-Path $Run.Bin 'calls.txt'
  if (-not (Test-Path -LiteralPath $p)) { return @() }
  return @(Get-WtLines -Text (Read-WtText -Path $p) | ForEach-Object { $_.Trim() })
}

# The waits for the service the Get-Service stand-in recorded, in order, each trimmed.
function Get-WtCwWaits {
  param([Parameter(Mandatory)]$Run)
  $p = Join-Path $Run.Bin 'waits.txt'
  if (-not (Test-Path -LiteralPath $p)) { return @() }
  return @(Get-WtLines -Text (Read-WtText -Path $p) | ForEach-Object { $_.Trim() })
}

# A running program as an object whose handle is held from here on, so its number cannot become another's, or $null when no
# program has the number now, or one that started at another time. What a test ends, it ends by such an object.
function Get-WtHeldProgram {
  param([Parameter(Mandatory)][int]$Number, [Parameter(Mandatory)][DateTime]$StartedUtc)
  $held = $null
  try {
    $held = [Diagnostics.Process]::GetProcessById($Number)
    [void]$held.SafeHandle
    if ([Math]::Abs(($held.StartTime.ToUniversalTime() - $StartedUtc).TotalMilliseconds) -lt 1 -and -not $held.HasExited) { return $held }
  } catch { }
  if ($null -ne $held) { $held.Dispose() }
  return $null
}

# Ends held programs, each by its handle.
function Stop-WtHeldPrograms {
  param([AllowEmptyCollection()][object[]]$Held = @())
  foreach ($p in $Held) {
    if ($null -eq $p) { continue }
    try { if (-not $p.HasExited) { $p.Kill(); [void]$p.WaitForExit(10000) } } catch { }
    $p.Dispose()
  }
}

# The ctl stand-in's cmd.exe processes still running after a run, found by the stand-in's own path in their command
# line (compared, never printed). They are stopped here, so a failure leaves nothing behind: each by the handle of the
# program with that number and that start time.
function Get-WtCwSurvivors {
  param([Parameter(Mandatory)]$Run)
  $found = @(Get-CimInstance -ClassName Win32_Process -Filter "Name = 'cmd.exe'" | Where-Object { $null -ne $_.CommandLine -and $_.CommandLine.Contains($Run.CtlRunner) })
  foreach ($p in $found) { Stop-WtHeldPrograms -Held @(Get-WtHeldProgram -Number $p.ProcessId -StartedUtc $p.CreationDate.ToUniversalTime()) }
  return $found.Count
}

# The program the [W-LIMIT-RUN...] cases have Invoke-AgentspaceProgramLimited run, made once, in the throwaway home, by
# Windows PowerShell 5.1's Add-Type. A program it starts gets its own streams. Each that is to be looked for writes
# <folder>\<name>.txt: its number, its start time as a file time, and how many characters its stdin held (-1, not read). One
# that waits does so for at most 300 seconds, so nothing is left for long whatever a case does. Its first argument says what
# it does:
#   hold <folder> <name> [<name>...]   Writes its record, starts itself with the names left, and waits
#   gone <folder> <a> <b> <c>          As hold, but <b> ends once <c>, which it started, has written its record
#   start <folder> <name> <child>      Writes its record, starts a hold of the child, and exits 0 once that has its record
#   leave <folder> <name> <child>      As start, but reads its stdin, writes a line on both streams, and exits 5
#   once <folder>                      Adds a line to <folder>\starts.log and exits 6
#   stay <folder> <name>               As once, then writes its record and waits
#   code <number>                      Exits with that number
#   flood <bytes>                      Writes that many bytes on each of its streams, and exits 7
#   pick <folder> <file>               Exits 9, or, when the file holds its own number, writes the record "picked" and waits
$limitProgramSource = @'
using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Threading;

public static class WtLimitProgram {
    static void Record(string folder, string name, int read) {
        Process me = Process.GetCurrentProcess();
        string path = Path.Combine(folder, name + ".txt");
        File.WriteAllText(path + ".new", me.Id + " " + me.StartTime.ToFileTimeUtc() + " " + read);
        File.Move(path + ".new", path);
    }
    static void Start(string mode, string folder, string[] names, int from) {
        string arguments = mode + " \"" + folder + "\"";
        for (int i = from; i < names.Length; i++) arguments += " " + names[i];
        ProcessStartInfo info = new ProcessStartInfo(Assembly.GetExecutingAssembly().Location, arguments);
        info.UseShellExecute = false;
        Process.Start(info).Dispose();
    }
    static void WaitFor(string folder, string name) {
        for (int i = 0; i < 6000 && !File.Exists(Path.Combine(folder, name + ".txt")); i++) Thread.Sleep(10);
    }
    public static int Main(string[] args) {
        string mode = args[0];
        if (mode == "flood") {
            string line = new string('x', 1023) + "\n";
            for (int i = 0; i < int.Parse(args[1]) / 1024; i++) { Console.Out.Write(line); Console.Error.Write(line); }
            return 7;
        }
        if (mode == "code") return int.Parse(args[1]);
        string folder = args[1];
        if (mode == "pick") {
            if (Array.IndexOf(File.ReadAllLines(args[2]), Process.GetCurrentProcess().Id.ToString()) < 0) return 9;
            Record(folder, "picked", -1);
        } else if (mode == "once" || mode == "stay") {
            File.AppendAllText(Path.Combine(folder, "starts.log"), mode + "\n");
            if (mode == "once") return 6;
            Record(folder, args[2], -1);
        } else {
            Record(folder, args[2], mode == "leave" ? Console.In.ReadToEnd().Length : -1);
            if (mode == "gone") Start("start", folder, args, 3);
            else if (args.Length > 3) Start("hold", folder, args, 3);
            if (mode == "leave") { Console.Out.WriteLine("on stdout"); Console.Error.WriteLine("on stderr"); }
            if (mode == "start" || mode == "leave") { WaitFor(folder, args[3]); return mode == "leave" ? 5 : 0; }
        }
        Thread.Sleep(300000);
        return 0;
    }
}
'@
$script:limitProgram = $null
function Get-WtLimitProgram {
  if ($null -ne $script:limitProgram) { return $script:limitProgram }
  $dir = New-WtCase -TestHome $testHome
  Write-WtText -TestHome $testHome -Path (Join-Path $dir 'limit.cs') -Text $limitProgramSource
  $exe = Join-Path $dir 'limit-program.exe'
  $r = Invoke-WtScriptBlock -Shell $winPowerShell -Snippet ('$ErrorActionPreference = ''Stop''; Add-Type -TypeDefinition ([IO.File]::ReadAllText(' + (Format-WtCwLiteral (Join-Path $dir 'limit.cs')) + ')) -OutputAssembly ' + (Format-WtCwLiteral $exe) + ' -OutputType ConsoleApplication')
  Assert-Wt (Test-Path -LiteralPath $exe) ("The program the cases run could not be made. {0}" -f (Format-WtRun $r))
  $script:limitProgram = $exe
  return $exe
}

# Starts a program in the home's environment with its streams held here, and a line on its stdin. -Unread leaves its streams
# unread: a read holds a thread for as long as anything that inherited the stream runs.
function Start-WtLimitProcess {
  param([Parameter(Mandatory)][string]$FilePath, [Parameter(Mandatory)][string[]]$Arguments, [switch]$Unread)
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{}
  $info = [Diagnostics.ProcessStartInfo]::new($FilePath)
  foreach ($a in $Arguments) { $info.ArgumentList.Add($a) }
  $info.UseShellExecute = $false
  $info.RedirectStandardInput = $true
  $info.RedirectStandardOutput = $true
  $info.RedirectStandardError = $true
  $info.WorkingDirectory = $testHome.UserProfile
  foreach ($name in $childEnv.Keys) { if ($null -eq $childEnv[$name]) { [void]$info.Environment.Remove($name) } else { $info.Environment[$name] = [string]$childEnv[$name] } }
  $p = [Diagnostics.Process]::Start($info)
  $run = [pscustomobject]@{ Process = $p; Out = $null; Err = $null; Warnings = $null }
  if (-not $Unread) { $run.Out = $p.StandardOutput.ReadToEndAsync(); $run.Err = $p.StandardError.ReadToEndAsync() }
  $p.StandardInput.Write("a line of the caller's stdin`n")
  $p.StandardInput.Close()
  return $run
}

# Runs PowerShell code that calls Invoke-AgentspaceProgramLimited, taken with its helpers from install.ps1's parse tree
# alone, in a fresh PowerShell 7 process. $Call reads the program's path as $exe and writes what it has to say
# with Say. $Fault puts one text in place of another in the function first. It does not wait for the run:
# Complete-WtLimitRun does. The warnings go to stderr and to the file Warnings names, as install.ps1's do.
function Start-WtLimitRun {
  param([Parameter(Mandatory)][string]$Call, [string[]]$Fault = @())
  $exe = Get-WtLimitProgram
  $ast = Get-WtScriptAst -Name 'install.ps1'
  $defs = @(@('ConvertTo-AgentspaceArgument', 'Write-AgentspaceError', 'Write-AgentspaceWarning', $limitFunction) | ForEach-Object { Get-WtFunctionText -Ast $ast -Name 'install.ps1' -Function $_ })
  if ($Fault.Count -eq 2) {
    Assert-WtEqual ([regex]::Matches($defs[-1], [regex]::Escape($Fault[0])).Count) 1 'The text the fault takes the place of'
    $defs[-1] = $defs[-1].Replace($Fault[0], $Fault[1])
  }
  $dir = New-WtCase -TestHome $testHome
  $driver = Join-Path $dir 'limit-driver.ps1'
  $text = "`$ErrorActionPreference = 'Stop'`n`$ProgressPreference = 'SilentlyContinue'`n" + ($defs -join "`n`n") + "`n" +
    "function Say(`$Value) { if (`$null -eq `$Value) { [Console]::Out.WriteLine('null') } else { [Console]::Out.WriteLine([string]`$Value + ' ' + `$Value.GetType().Name) } }`n" +
    '$installWarnings = ' + (Format-WtCwLiteral (Join-Path $dir 'install-warnings')) + "`n" + '$exe = ' + (Format-WtCwLiteral $exe) + "`n" + $Call + "`nexit 0`n"
  Write-WtText -TestHome $testHome -Path $driver -Text $text
  $run = Start-WtLimitProcess -FilePath $script:WtPwsh -Arguments @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $driver)
  $run.Warnings = Join-Path $dir 'install-warnings'
  return $run
}

# Waits for a run's own end and returns its exit code. Its streams are read by Read-WtLimitRun, once nothing that inherited
# them is left.
function Complete-WtLimitRun {
  param([Parameter(Mandatory)]$Run, [int]$TimeoutSeconds = 120)
  if (-not $Run.Process.WaitForExit($TimeoutSeconds * 1000)) { $Run.Process.Kill($true); throw 'The run of the function did not end' }
  return $Run.Process.ExitCode
}
function Read-WtLimitRun {
  param([Parameter(Mandatory)]$Run)
  Assert-Wt ([Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]@($Run.Out, $Run.Err), 10000)) 'The run''s streams stayed open'
  return [pscustomobject]@{ Out = ((Get-WtLines -Text $Run.Out.Result) -join ' | '); Err = ((Get-WtLines -Text $Run.Err.Result) -join ' | ') }
}

# A record the program wrote, waited for: its number, its start time and what its stdin held. The rename that puts it there
# can still hold the file when it is first seen, so a read that fails is tried again.
function Wait-WtLimitRecord {
  param([Parameter(Mandatory)][string]$Folder, [Parameter(Mandatory)][string]$Name, [int]$TimeoutSeconds = 60)
  $p = Join-Path $Folder ($Name + '.txt')
  $clock = [Diagnostics.Stopwatch]::StartNew()
  $text = $null
  while ($null -eq $text) {
    if (Test-Path -LiteralPath $p) { try { $text = Read-WtText -Path $p } catch { } }
    if ($null -ne $text) { break }
    if ($clock.Elapsed.TotalSeconds -gt $TimeoutSeconds) { throw ('The program "' + $Name + '" wrote no record, so nothing was shown') }
    Start-Sleep -Milliseconds 20
  }
  $f = $text -split ' '
  return [pscustomobject]@{ Name = $Name; Number = [int]$f[0]; StartedUtc = [DateTime]::FromFileTimeUtc([long]$f[1]); Stdin = [int]$f[2] }
}
function Get-WtHeldRecord {
  param([Parameter(Mandatory)]$Record)
  $held = Get-WtHeldProgram -Number $Record.Number -StartedUtc $Record.StartedUtc
  Assert-Wt ($null -ne $held) ('The program "' + $Record.Name + '" MUST run at this point, and does not, so nothing was shown')
  return $held
}

# How many times the program was started, and how many of the starts are still there, one never let run among them: programs
# whose command line holds the case's folder (compared, never printed). Those are ended here, each by its handle.
function Get-WtLimitStarts {
  param([Parameter(Mandatory)][string]$Folder)
  $log = Join-Path $Folder 'starts.log'
  $there = @(Get-CimInstance -ClassName Win32_Process -Filter "Name = 'limit-program.exe'" | Where-Object { $null -ne $_.CommandLine -and $_.CommandLine.Contains($Folder) } | ForEach-Object { Get-WtHeldProgram -Number $_.ProcessId -StartedUtc $_.CreationDate.ToUniversalTime() } | Where-Object { $null -ne $_ })
  Stop-WtHeldPrograms -Held $there
  return [pscustomobject]@{ Ran = $(if (Test-Path -LiteralPath $log) { @(Get-WtLines -Text (Read-WtText -Path $log)).Count } else { 0 }); Left = $there.Count }
}

# What every case ends with, whatever it showed: the run, the programs it holds, and all that its folder's programs left.
function Stop-WtLimitCase {
  param([Parameter(Mandatory)][string]$Folder, [AllowNull()]$Run, [AllowEmptyCollection()][object[]]$Held = @())
  if ($null -ne $Run) { Stop-WtHeldPrograms -Held @($Run.Process) }
  Stop-WtHeldPrograms -Held $Held
  [void](Get-WtLimitStarts -Folder $Folder)
}

# The run of the [W-LIMIT-RUN-REUSE] case. WtNumbers makes short threads one after another, each of which takes the next
# free number and gives it back to the end of the row, and learns the row's order from them; it stops when the next number is
# one of those asked for. The function is called once before, so that the type is there and its compiler has ended. It is
# called until the program has written its record: on a busy host one can pass its limit before it has read its number.
$limitNumbersCall = @'
Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class WtNumbers {
    [DllImport("kernel32.dll", CharSet = CharSet.Ansi)] static extern IntPtr GetProcAddress(IntPtr module, string name);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr GetModuleHandleW(string name);
    [DllImport("kernel32.dll")] static extern IntPtr CreateThread(IntPtr security, IntPtr stack, IntPtr start, IntPtr argument, uint flags, out uint number);
    [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr handle, uint milliseconds);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    static readonly Dictionary<uint, uint> next = new Dictionary<uint, uint>();
    public static bool StopBefore(string[] wanted, int most) {
        HashSet<uint> asked = new HashSet<uint>();
        foreach (string w in wanted) asked.Add(uint.Parse(w));
        IntPtr sleep = GetProcAddress(GetModuleHandleW("kernel32.dll"), "Sleep");
        uint last = 0;
        for (int i = 0; i < most; i++) {
            uint number;
            IntPtr thread = CreateThread(IntPtr.Zero, IntPtr.Zero, sleep, IntPtr.Zero, 0, out number);
            WaitForSingleObject(thread, 0xFFFFFFFF);
            CloseHandle(thread);
            if (last != 0) next[last] = number;
            last = number;
            uint after;
            if (next.TryGetValue(number, out after) && asked.Contains(after)) return true;
        }
        return false;
    }
}
"@
$wanted = [IO.File]::ReadAllLines(__FILE__)
[void](Invoke-AgentspaceProgramLimited $exe @('flood', '0') 60)
$end = [DateTime]::UtcNow.AddSeconds(60)
$tries = 0
do {
    $tries++
    [void][WtNumbers]::StopBefore($wanted, 100000)
    $r = Invoke-AgentspaceProgramLimited $exe @('pick', __DIR__, __FILE__) 2
} while (-not [IO.File]::Exists(__PICKED__) -and [DateTime]::UtcNow -lt $end)
Say $r
[Console]::Out.WriteLine('tries: ' + $tries)
'@

# The ctl's call as the step makes it: the PowerShell that runs it, by the arguments Amazon's form gives, the
# config applied from the staging folder.
function Get-WtCwCtlCall {
  param([Parameter(Mandatory)]$Run)
  return 'ctl -NoProfile -NonInteractive -ExecutionPolicy Bypass -File ' + (Format-WtCwArgument $Run.Ctl) + ' -a fetch-config -m ec2 -s -c ' + (Format-WtCwArgument ('file:' + $Run.Config))
}

function Get-WtCwMsiexecCall {
  param([Parameter(Mandatory)]$Run)
  return 'msiexec /i ' + (Format-WtCwArgument (Join-Path $Run.Tmp $Run.MsiName)) + ' /qn /norestart'
}

function Get-WtCwInstalledLine {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$State)
  return 'Installed: CloudWatch agent ' + $Run.Version + ' sends memory and disk to CWAgent every 60 seconds (' + $State + ')'
}

# The run ended, and exited as install.ps1 does: the step never changes the exit status.
function Assert-WtCwEnded {
  param([Parameter(Mandatory)]$Run)
  Assert-Wt (-not $Run.Result.TimedOut) 'The run MUST end, and it timed out'
  Assert-WtEqual $Run.Result.ExitCode 0 ("Exit code of the run. {0}" -f (Format-WtRun $Run.Result))
}

# What a failed step reports: the one warning line on stderr, whatever the reason.
function Assert-WtCwWarning {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$Reason)
  Assert-WtCwEnded -Run $Run
  $lines = @(Get-WtLines -Text $Run.Result.Stderr)
  Assert-WtEqual $lines.Count 1 ("stderr's lines: {0}" -f $Run.Result.Stderr)
  Assert-WtEqual $lines[0] (Get-WtCwWarning -Reason $Reason) 'The warning'
}

function Assert-WtCwNoInstalledLine {
  param([Parameter(Mandatory)]$Run)
  foreach ($l in (Get-WtLines -Text $Run.Result.Stdout)) {
    Assert-Wt (-not $l.StartsWith('Installed:', [StringComparison]::Ordinal)) ("A failed step MUST NOT report an install: {0}" -f $l)
  }
}

# A fenced block of operator.md after a phrase, its lines joined with LF and one LF after the last.
function Get-WtSpecBlock {
  param([Parameter(Mandatory)][string]$After)
  $spec = (Read-WtText -Path (Join-Path $script:WtRepoRoot 'docs\operator.md')) -replace "`r`n", "`n"
  $i = $spec.IndexOf($After, [StringComparison]::Ordinal)
  if ($i -lt 0) { throw ("operator.md has no '{0}'" -f $After) }
  $m = [regex]::Match($spec.Substring($i), '(?s)```json\n(.*?)\n```')
  if (-not $m.Success) { throw ("operator.md has no json block after '{0}'" -f $After) }
  return $m.Groups[1].Value + "`n"
}

# operator.md's table of the pin: the Windows MSI's row as its URL and SHA-256, and the pinned version.
function Get-WtSpecPin {
  $spec = (Read-WtText -Path (Join-Path $script:WtRepoRoot 'docs\operator.md')) -replace "`r`n", "`n"
  $head = '### Which CloudWatch agent a host gets'
  $i = $spec.IndexOf($head, [StringComparison]::Ordinal)
  if ($i -lt 0) { throw ("operator.md has no section '{0}'" -f $head) }
  $rest = $spec.Substring($i + $head.Length)
  $j = $rest.IndexOf("`n### ", [StringComparison]::Ordinal)
  $section = if ($j -ge 0) { $rest.Substring(0, $j) } else { $rest }
  $v = [regex]::Match($section, 'The pinned version is `([^`]+)`')
  if (-not $v.Success) { throw 'The section has no "The pinned version is `<version>`"' }
  $rows = @($section -split "`n" | Where-Object { $_.StartsWith('| Windows amd64 MSI |', [StringComparison]::Ordinal) })
  if ($rows.Count -ne 1) { throw ('The table MUST hold one Windows amd64 MSI row, and holds {0}' -f $rows.Count) }
  $cells = @($rows[0].Trim().Trim('|') -split '\|' | ForEach-Object { $_.Trim().Trim('`') })
  return [pscustomobject]@{ Version = $v.Groups[1].Value; Url = $cells[1]; Sha256 = $cells[3] }
}

try {
  $realBefore = Get-WtRealMark

  # --- The file set -----------------------------------------------------------------------------------------------
  Test-WtCase 'Files [W-LIST]: box/windows holds exactly the files operator.md lists and the tests folder' {
    $want = @('agentspace', 'agentspace.ps1', 'agentspace-boot.ps1', 'agentspace-dcv.ps1', 'agentspace-desktop', 'agentspace-desktop-setup.ps1', 'agentspace-desktop.ps1', 'agentspace-disk.ps1', 'agentspace-forwards.ps1', 'agentspace-gpu.ps1', 'agentspace-idle-check.ps1', 'agentspace-patch-check.ps1', 'agentspace-patch.ps1', 'agentspace-scratch.ps1', 'agentspace-tailscale.ps1', 'agentspace-tools.ps1', 'agentspace-touch', 'agentspace-touch.ps1', 'bootstrap.ps1', 'cloudwatch-agent.json', 'idle.conf', 'install.ps1', 'localswim', 'localswim.ps1', 'powershell-7.ps1', 'setup.ps1', 'sshd_config.agentspace')
    $got = @(Get-ChildItem -LiteralPath $resolvedDir -File -Force -Name | Sort-Object)
    $wantSorted = @($want | Sort-Object)
    Assert-WtEqual ($got -join ',') ($wantSorted -join ',') 'The files of box/windows'
  }
  Test-WtCase 'Files: box/windows holds no first-boot file (pin P15 withdrew it)' {
    $hits = @(Get-ChildItem -LiteralPath $resolvedDir -Recurse -Force -Name | Where-Object { $_ -match '(?i)first[-_ ]?boot|userdata|user-data' })
    Assert-Wt ($hits.Count -eq 0) ("A first-boot file is not part of box/windows: {0}" -f ($hits -join ', '))
  }

  Test-WtCase 'Scratch (plant ws-install): Install puts the command beside the boot task' {
    $code = (Read-WtScriptCode 'install.ps1').Replace("`r", '')
    Assert-Wt $code.Contains("    @('agentspace-scratch.ps1', `$agentspaceDir),`n") 'The command MUST be installed in the state folder'
  }

  # --- idle.conf -----------------------------------------------------------------------------------------------------
  # Fails on the plant W-CONF (IDLE_MINUTES put back) as well as test-agentspace-idle-check.ps1's repository-conf case.
  Test-WtCase 'Idle.conf [W-CONF]: it sets HORIZON_GRACE_MINUTES=15 and nothing else (D156 T8: IDLE_MINUTES and BUSY_CPU_SECONDS are gone)' {
    $lines = @((Read-WtScriptText 'idle.conf') -split "`n" | ForEach-Object { $_.TrimEnd("`r") } | Where-Object { $_.Trim() -ne '' -and -not $_.TrimStart().StartsWith('#') })
    Assert-WtEqual (($lines | Sort-Object) -join ',') 'HORIZON_GRACE_MINUTES=15' 'idle.conf settings'
  }

  # --- localswim, the Git Bash shim ------------------------------------------------------------------------------------
  Test-WtCase 'Localswim: The shim holds LF line endings alone' {
    $bytes = Read-WtBytes -Path (Join-Path $resolvedDir 'localswim')
    Assert-Wt ($bytes.Length -gt 0) 'localswim MUST NOT be empty'
    Assert-Wt (-not ($bytes -contains [byte]13)) 'localswim MUST hold no CR (bash needs LF alone)'
  }
  Test-WtCase 'Localswim: The shim sets MSYS2_ARG_CONV_EXCL to * so Git Bash converts no argument' {
    $t = Read-WtScriptText 'localswim'
    Assert-Wt ($t -match "(?m)^\s*(export\s+)?MSYS2_ARG_CONV_EXCL=(['""]?)\*\2\s*$") 'The shim MUST set MSYS2_ARG_CONV_EXCL to *'
  }
  Test-WtCase 'Localswim: The shim runs PowerShell 7 by its full path with -NoProfile -NonInteractive -File and the wrapper, never pwsh by name' {
    $t = Read-WtScriptText 'localswim'
    Assert-Wt ($t -match '(?i)C:[\\/]+Program Files[\\/]+PowerShell[\\/]+7[\\/]+pwsh\.exe') 'The shim MUST name C:\Program Files\PowerShell\7\pwsh.exe'
    Assert-Wt ($t -match '-NoProfile\s+-NonInteractive\s+-File\s+C:/ProgramData/agentspace/bin/localswim\.ps1') 'The shim MUST pass -NoProfile -NonInteractive -File C:/ProgramData/agentspace/bin/localswim.ps1'
    Assert-Wt ($t -match '"\$@"') 'The shim MUST pass its own arguments as given ("$@")'
    $bare = @(($t -split "`n") | Where-Object { $_ -match '^\s*(exec\s+)?pwsh(\.exe)?\s' })
    Assert-Wt ($bare.Count -eq 0) 'The shim MUST NOT run pwsh by name'
  }
  Test-WtCase 'Localswim: The shim exits with the status of the wrapper (exec, or exit $?)' {
    $t = Read-WtScriptText 'localswim'
    Assert-Wt ($t -match '(?m)^\s*exec\s+.*localswim\.ps1' -or $t -match '(?m)exit\s+\$\?' -or $t -match '(?m)exit\s+\$rc') 'The shim MUST exit with the wrapper''s status'
  }

  Test-WtCase 'Host command: Both files go in bin and the Git Bash shim preserves the arguments' {
    $code = Read-WtScriptCode 'install.ps1'
    foreach ($name in 'agentspace', 'agentspace.ps1') {
      Assert-Wt ($code.Contains("@('$name', (Join-Path `$agentspaceDir 'bin'))")) "The install MUST put $name in bin"
    }
    $bytes = Read-WtBytes -Path (Join-Path $resolvedDir 'agentspace')
    Assert-Wt (-not ($bytes -contains [byte]13)) 'The shim MUST use LF alone'
    $shim = Read-WtScriptText 'agentspace'
    Assert-Wt ($shim.Contains('MSYS2_ARG_CONV_EXCL') -and $shim.Contains('"$@"')) 'The shim MUST pass its arguments without path conversion'
    Assert-Wt ($shim.Contains('C:/ProgramData/agentspace/bin/agentspace.ps1')) 'The shim MUST run the installed client'
  }

  # --- agentspace-touch, the Git Bash shim of the proof of life (D153 F11; D156 T9) -------------------------------------------
  Test-WtCase 'Touch: The shim holds LF line endings alone' {
    $bytes = Read-WtBytes -Path (Join-Path $resolvedDir 'agentspace-touch')
    Assert-Wt ($bytes.Length -gt 0) 'agentspace-touch MUST NOT be empty'
    Assert-Wt (-not ($bytes -contains [byte]13)) 'agentspace-touch MUST hold no CR (bash needs LF alone)'
  }
  Test-WtCase 'Touch: The shim sets MSYS2_ARG_CONV_EXCL to * so Git Bash converts no argument, and passes its arguments as given' {
    $t = Read-WtScriptText 'agentspace-touch'
    Assert-Wt ($t -match "(?m)^\s*(export\s+)?MSYS2_ARG_CONV_EXCL=(['""]?)\*\2\s*$") 'The shim MUST set MSYS2_ARG_CONV_EXCL to *'
    Assert-Wt ($t -match '"\$@"') 'The shim MUST pass its own arguments as given ("$@")'
  }
  Test-WtCase 'Touch: The shim runs PowerShell 7 by its full path with -NoProfile -NonInteractive -File and agentspace-touch.ps1, never pwsh by name, and exits with its status' {
    $t = Read-WtScriptText 'agentspace-touch'
    Assert-Wt ($t -match '(?i)C:[\\/]+Program Files[\\/]+PowerShell[\\/]+7[\\/]+pwsh\.exe') 'The shim MUST name C:\Program Files\PowerShell\7\pwsh.exe'
    Assert-Wt ($t -match '-NoProfile\s+-NonInteractive\s+-File\s+C:/ProgramData/agentspace/bin/agentspace-touch\.ps1') 'The shim MUST pass -NoProfile -NonInteractive -File C:/ProgramData/agentspace/bin/agentspace-touch.ps1'
    $bare = @(($t -split "`n") | Where-Object { $_ -match '^\s*(exec\s+)?pwsh(\.exe)?\s' })
    Assert-Wt ($bare.Count -eq 0) 'The shim MUST NOT run pwsh by name'
    Assert-Wt ($t -match '(?m)^\s*exec\s+.*agentspace-touch\.ps1' -or $t -match '(?m)exit\s+\$\?' -or $t -match '(?m)exit\s+\$rc') 'The shim MUST exit with the program''s status'
  }

  # --- agentspace-desktop, the Git Bash shim of the signed-in desktop (D206 P3) ------------------------------------------------
  Test-WtCase 'Desktop: The shim holds LF line endings alone' {
    $bytes = Read-WtBytes -Path (Join-Path $resolvedDir 'agentspace-desktop')
    Assert-Wt ($bytes.Length -gt 0) 'agentspace-desktop MUST NOT be empty'
    Assert-Wt (-not ($bytes -contains [byte]13)) 'agentspace-desktop MUST hold no CR (bash needs LF alone)'
  }
  Test-WtCase 'Desktop [W-SHIM]: The shim converts no argument, passes on the caller''s own MSYS2_ARG_CONV_EXCL, runs PowerShell 7 by its full path, and exits with its status' {
    $t = Read-WtScriptText 'agentspace-desktop'
    Assert-Wt ($t -match "(?m)^export MSYS2_ARG_CONV_EXCL='\*'\s*$") 'The shim MUST set MSYS2_ARG_CONV_EXCL to *'
    Assert-Wt ($t.IndexOf('AGENTSPACE_DESKTOP_SHIM="set:$MSYS2_ARG_CONV_EXCL"') -gt 0 -and $t.IndexOf('AGENTSPACE_DESKTOP_SHIM="set:$MSYS2_ARG_CONV_EXCL"') -lt $t.IndexOf("export MSYS2_ARG_CONV_EXCL=")) 'The shim MUST note the caller''s own setting before it sets its own'
    Assert-Wt ($t.EndsWith("`nexec 'C:\Program Files\PowerShell\7\pwsh.exe' -NoProfile -NonInteractive -File C:/ProgramData/agentspace/bin/agentspace-desktop.ps1 `"`$@`"`n")) 'The shim MUST run agentspace-desktop.ps1 in its own place, with its arguments as given, and so exit with its status'
  }
  Test-WtCase 'Desktop (text) [W-DESKTOP]: install.ps1 puts the program and its shim in the bin folder, and the setup beside the other scripts' {
    $t = Read-WtScriptCode 'install.ps1'
    foreach ($line in "@('agentspace-desktop.ps1', (Join-Path `$agentspaceDir 'bin'))", "@('agentspace-desktop', (Join-Path `$agentspaceDir 'bin'))", "@('agentspace-desktop-setup.ps1', `$agentspaceDir)") { Assert-Wt $t.Contains($line) ("install.ps1 MUST hold {0}" -f $line) }
  }
  Test-WtCase 'Tailscale (text) [W-TAILSCALE]: install.ps1 puts the script beside the others' {
    Assert-Wt (Read-WtScriptCode 'install.ps1').Contains("@('agentspace-tailscale.ps1', `$agentspaceDir)") 'install.ps1 MUST hold it'
  }

  # --- Windows PowerShell 5.1 -------------------------------------------------------------------------------------------
  Assert-Wt (Test-Path -LiteralPath $winPowerShell -PathType Leaf) 'Windows PowerShell 5.1 is not on this laptop'
  foreach ($name in @('powershell-7.ps1', 'localswim.ps1', 'agentspace-touch.ps1')) {
    $nameCopy = $name
    Test-WtCase "Windows PowerShell 5.1: $nameCopy parses under it with no error" {
      $p = Join-Path $resolvedDir $nameCopy
      Assert-Wt (Test-Path -LiteralPath $p -PathType Leaf) "$nameCopy is missing"
      $r = Get-WtParseErrors -Shell $winPowerShell -Path $p
      Assert-WtEqual $r.ExitCode 0 'Exit code of the parse'
      Assert-Wt ($r.Stdout.Trim() -eq '') ("Windows PowerShell 5.1 parse errors: {0}" -f $r.Stdout.Trim())
    }
    Test-WtCase "Windows PowerShell 5.1: $nameCopy carries no #Requires for PowerShell 6 or 7" {
      $t = Read-WtScriptText $nameCopy
      Assert-Wt ($t -notmatch '(?im)^\s*#requires\s+-version\s+[67]') "$nameCopy MUST run under Windows PowerShell 5.1"
    }
    Test-WtCase "Windows PowerShell 5.1: $nameCopy uses no PowerShell 7 operator or parameter" {
      $t = Read-WtScriptText $nameCopy
      $code = (($t -split "`n") | Where-Object { -not $_.TrimStart().StartsWith('#') }) -join "`n"
      # \??\ is how Windows writes a path in its own lists, and no operator.
      Assert-Wt ($code.Replace('\??\', '') -notmatch '\?\?') 'The null-coalescing operator is PowerShell 7'
      Assert-Wt ($code -notmatch '-Parallel\b') 'ForEach-Object -Parallel is PowerShell 7'
      Assert-Wt ($code -notmatch '-AsArray\b|-SchemaFile\b|-ErrorAction\s+Break') 'A PowerShell 7 parameter'
    }
  }
  foreach ($requiredScript in @('agentspace.ps1', 'agentspace-scratch.ps1', 'setup.ps1', 'install.ps1', 'bootstrap.ps1')) {
    Test-WtCase "PowerShell 7: $requiredScript requires PowerShell 7" {
      Assert-Wt ((Read-WtScriptText $requiredScript) -match '(?im)^\s*#requires\s+-version\s+7(?:\.\d+)?\s*$') ($requiredScript + ' MUST require PowerShell 7')
    }
  }
  foreach ($name in @('agentspace.ps1', 'agentspace-boot.ps1', 'agentspace-dcv.ps1', 'agentspace-desktop-setup.ps1', 'agentspace-desktop.ps1', 'agentspace-disk.ps1', 'agentspace-forwards.ps1', 'agentspace-gpu.ps1', 'agentspace-patch.ps1', 'agentspace-patch-check.ps1', 'agentspace-idle-check.ps1', 'agentspace-scratch.ps1', 'agentspace-tailscale.ps1', 'agentspace-tools.ps1', 'agentspace-touch.ps1', 'bootstrap.ps1', 'install.ps1', 'localswim.ps1', 'powershell-7.ps1', 'setup.ps1')) {
    $nameCopy = $name
    Test-WtCase "Parse: $nameCopy parses under PowerShell 7 with no error" {
      $p = Join-Path $resolvedDir $nameCopy
      Assert-Wt (Test-Path -LiteralPath $p -PathType Leaf) "$nameCopy is missing"
      $r = Get-WtParseErrors -Shell $script:WtPwsh -Path $p
      Assert-Wt ($r.Stdout.Trim() -eq '') ("PowerShell 7 parse errors: {0}" -f $r.Stdout.Trim())
    }
  }

  # --- localswim.ps1's first refusal ---------------------------------------------------------------------------------------
  # The machine may have the CLI at its fixed path, as every host has, so the run is of a copy whose one $cliPath line
  # names a folder of the test's own, with no CLI in it. The first case holds the script's own line.
  $cliLine = '$cliPath = ''C:\ProgramData\agentspace\localswim\localswim.exe'''
  Test-WtCase 'Localswim [W-CLIPATH]: The script looks for the CLI at its fixed path, C:\ProgramData\agentspace\localswim\localswim.exe, assigned once' {
    $all = @((Get-WtScriptAst -Name 'localswim.ps1').FindAll({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and $n.Left.Extent.Text -ieq '$cliPath' }, $true))
    Assert-WtEqual (($all | ForEach-Object { Format-WtPinText $_ }) -join ' | ') $cliLine 'The assignments of $cliPath'
  }
  foreach ($shellLabel in @('PowerShell 7', 'Windows PowerShell 5.1')) {
    $labelCopy = $shellLabel
    Test-WtCase "Localswim: Under $labelCopy, with the CLI not installed, it refuses with its message and exit 1" {
      $dir = New-WtCase -TestHome $testHome
      $real = Read-WtScriptText 'localswim.ps1'
      Assert-WtEqual ([regex]::Matches($real, [regex]::Escape($cliLine)).Count) 1 'The $cliPath line, which the copy replaces'
      $copy = Join-Path $dir 'localswim.ps1'
      Write-WtText -TestHome $testHome -Path $copy -Text $real.Replace($cliLine, '$cliPath = ' + (Format-WtCwLiteral (Join-Path $dir 'no-cli\localswim.exe')))
      Assert-Wt (-not (Read-WtText -Path $copy).Contains($cliLine)) 'The copy MUST NOT look at the fixed path'
      # A credential file is there, so the refusal shown is the CLI's and not the credentials'.
      Write-WtText -TestHome $testHome -Path (Join-Path $testHome.UserProfile '.config\localswim\bot.env') -Text "LOCALSWIM_URL=http://127.0.0.1:1`nLOCALSWIM_TOKEN=test-only`n"
      $shell = if ($labelCopy -eq 'PowerShell 7') { $script:WtPwsh } else { $winPowerShell }
      $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{}
      $r = Start-ConformanceProcess -FilePath $shell -Arguments @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $copy, 'card', 'get', '1') -ChildEnvironment $childEnv -TimeoutSeconds 60 -WorkingDirectory $testHome.UserProfile
      Assert-WtEqual $r.ExitCode 1 'Exit code'
      Assert-Wt ($r.Stderr.Contains('localswim: The CLI is not installed; run agentspace-operator sync for this host on the laptop.')) ("stderr MUST hold the refusal. {0}" -f (Format-WtRun $r))
      Assert-WtEqual $r.Stdout.Trim() '' 'stdout'
    }
  }

  # --- What only a host shows: the rule is written ---------------------------------------------------------------------------
  Test-WtCase 'Tasks (text): Each task names PowerShell 7 by its full path, never pwsh by name' {
    $t = Read-WtScriptCode 'install.ps1'
    Assert-Wt ($t -match '(?i)C:\\Program Files\\PowerShell\\7\\pwsh\.exe') 'install.ps1 MUST name C:\Program Files\PowerShell\7\pwsh.exe'
    Assert-Wt ($t -notmatch "(?i)-Execute\s+['""]?pwsh(\.exe)?['""]?(\s|\))") 'A task action MUST NOT run pwsh by name'
  }
  Test-WtCase 'Tasks (text): The three tasks are in the \agentspace\ folder, as SYSTEM, highest privileges' {
    $t = Read-WtScriptCode 'install.ps1'
    foreach ($n in @('agentspace-boot', 'agentspace-patch', 'agentspace-idle')) { Assert-Wt ($t.Contains($n)) "install.ps1 MUST register the task $n" }
    Assert-Wt ($t -match '(?i)\\agentspace\\') 'The tasks MUST be in Task Scheduler''s folder \agentspace\'
    Assert-Wt ($t -match '(?i)SYSTEM') 'The tasks MUST run as SYSTEM'
    Assert-Wt ($t -match '(?i)Highest') 'The tasks MUST run with the highest privileges'
  }
  Test-WtCase 'Tasks (text): The tasks start no second instance while one runs, with limits of 10, 20 and 4 minutes' {
    $t = Read-WtScriptCode 'install.ps1'
    Assert-Wt ($t -match '(?i)IgnoreNew') 'The tasks MUST NOT start a second instance (MultipleInstances IgnoreNew)'
    Assert-Wt ($t -match '(?i)ExecutionTimeLimit') 'The tasks MUST carry a time limit (ExecutionTimeLimit)'
    # Each task's registration, within 600 characters of its name, holds its limit in minutes.
    foreach ($pair in @(@('agentspace-boot', '10'), @('agentspace-patch', '20'), @('agentspace-idle', '4'))) {
      $i = $t.IndexOf("'" + $pair[0] + "'")
      Assert-Wt ($i -ge 0) ("install.ps1 MUST register the task '{0}'" -f $pair[0])
      $window = $t.Substring($i, [Math]::Min(600, $t.Length - $i))
      Assert-Wt ($window -match ('(?i)\b' + $pair[1] + '\b')) ("The limit of {0} is {1} minutes" -f $pair[0], $pair[1])
    }
  }
  # The idle check on a new host's first boot (E1.15-T02-S01, #0553; D206 W1): a startup trigger registered after
  # the boot does not fire until the next one. New-AgentspaceIdleTriggers, taken from the parse tree alone, makes its
  # triggers in memory and registers nothing, so it runs here for real. That Task Scheduler fires them is live alone.
  Test-WtCase 'Idle task [W-IDLE-NOREG] [W-IDLE-REGONCE] [W-IDLE-REGLATE] [W-IDLE-NOBOOT]: Its triggers are at startup after 5 minutes and at registration after 1, each repeating every 5 minutes with no end' {
    $body = Get-WtFunctionText -Ast (Get-WtScriptAst -Name 'install.ps1') -Name 'install.ps1' -Function 'New-AgentspaceIdleTriggers'
    $snippet = "`$ErrorActionPreference = 'Stop'`n" + $body + "`n" +
      'foreach ($t in (New-AgentspaceIdleTriggers)) { "{0}|{1}|{2}|{3}|{4}|{5}|{6}" -f $t.CimClass.CimClassName, $t.Enabled, $t.Delay, $t.Repetition.Interval, $t.Repetition.Duration, $t.StartBoundary, $t.EndBoundary }; exit 0'
    $r = Invoke-WtScriptBlock -Shell $script:WtPwsh -Snippet $snippet
    Assert-WtEqual $r.ExitCode 0 ("Exit code. {0}" -f (Format-WtRun $r))
    $got = @(($r.Stdout -replace "`r`n", "`n").Trim() -split "`n" | Sort-Object)
    Assert-WtEqual ($got -join ' ; ') 'MSFT_TaskBootTrigger|True|PT5M|PT5M||| ; MSFT_TaskRegistrationTrigger|True|PT1M|PT5M|||' 'The idle task''s triggers'
  }
  Test-WtCase 'Idle task (text) [W-IDLE-UNUSED] [W-IDLE-COND] [W-IDLE-UNDO]: Every install registers it with the triggers New-AgentspaceIdleTriggers makes, and nothing takes it away' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $calls = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq 'Register-ScheduledTask' }, $true) | Where-Object { $_.Extent.Text.Contains("-TaskName 'agentspace-idle'") })
    Assert-WtEqual $calls.Count 1 'Registrations of agentspace-idle'
    Assert-Wt ($calls[0].Extent.Text.Contains(' -Trigger (New-AgentspaceIdleTriggers) ')) ('agentspace-idle MUST be registered with both triggers: {0}' -f $calls[0].Extent.Text)
    # After any sync the next check runs within 5 minutes (D206 W1a), so every run of the install registers it again.
    Assert-Wt ($calls[0].Extent.Text.Contains(' -Force')) 'agentspace-idle MUST be registered with -Force, over the task that is there'
    Assert-Wt ([object]::ReferenceEquals($calls[0].Parent.Parent, $ast.EndBlock)) 'agentspace-idle MUST be registered at the script''s top level, under no condition'
    $undo = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -in 'Unregister-ScheduledTask', 'Disable-ScheduledTask', 'Stop-ScheduledTask', 'Set-ScheduledTask' }, $true) | Where-Object {
      # One that names another task by a literal name does not reach this one; every other form is refused.
      $_.Extent.Text -cnotmatch "-TaskName '(?!agentspace-idle')[^'*?]+'" })
    Assert-WtEqual $undo.Count 0 'Commands that could take the idle task away, stop it or change it'
  }
  Test-WtCase 'Idle task (text) [W-IDLE-NOSTAMP] [W-IDLE-STAMPLATE] [W-IDLE-STAMPFILE] [W-IDLE-EXIT]: The install stamps the proof file just before it registers the task, so the check it starts does not power the host off under the sync' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $top = @($ast.EndBlock.Statements)
    $stamp = @(0..($top.Count - 1) | Where-Object { $top[$_].Extent.Text -ceq '[IO.File]::SetLastWriteTimeUtc($aliveFile, [DateTime]::UtcNow)' })
    $register = @(0..($top.Count - 1) | Where-Object { $top[$_].Extent.Text.Contains("-TaskName 'agentspace-idle'") -and $top[$_].Extent.Text.StartsWith('Register-ScheduledTask') })
    Assert-WtEqual $stamp.Count 1 'Stamps of the proof file at the script''s top level'
    Assert-WtEqual $register.Count 1 'Registrations of agentspace-idle at the script''s top level'
    # The stamp is of the proof file and is reached: its path is set once, and nothing from there ends the script but a step that failed.
    $paths = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and $n.Left.Extent.Text -ceq '$aliveFile' }, $true))
    Assert-WtEqual $paths.Count 1 'Assignments of $aliveFile'
    Assert-WtEqual $paths[0].Extent.Text '$aliveFile = Join-Path $agentspaceDir ''alive''' 'The proof file''s path'
    $from = @(0..($top.Count - 1) | Where-Object { [object]::ReferenceEquals($top[$_], $paths[0]) })
    Assert-WtEqual $from.Count 1 'The proof file''s path, set at the script''s top level'
    $quiet = @($top[$from[0]..$register[0]] | ForEach-Object { $_.FindAll({ param($n) $n -is [System.Management.Automation.Language.ExitStatementAst] -or $n -is [System.Management.Automation.Language.ReturnStatementAst] }, $false) } | Where-Object { $_.Extent.Text -cne 'exit 1' })
    Assert-WtEqual $quiet.Count 0 ('Ways out before the registration that are not a failure: {0}' -f (@($quiet | ForEach-Object { $_.Extent.Text }) -join ', '))
    Assert-Wt ($stamp[0] -lt $register[0] -and ($register[0] - $stamp[0]) -le 3) ('The stamp MUST come just before the registration: statements {0} and {1}' -f $stamp[0], $register[0])
  }
  # --- The task that ends a dead session on the board's ports (E1.15-T02-S05, #0557; D206 W6) ------------------------------
  Test-WtCase 'Forwards (text) (no plant: its settings are read from the parse tree): install.ps1 puts the script beside the others, and registers its task as SYSTEM, at startup and every 5 minutes, with no time limit and no second instance' {
    $t = (Read-WtScriptCode 'install.ps1').Replace("`r", '')
    Assert-Wt $t.Contains("    @('agentspace-disk.ps1', `$agentspaceDir),`n    @('agentspace-forwards.ps1', `$agentspaceDir),`n") 'install.ps1 MUST hold it after agentspace-disk.ps1'
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $registers = @($ast.FindAll({ param($n) $n -is [Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ceq 'Register-ScheduledTask' -and $n.Extent.Text.Contains('''agentspace-forwards''') }, $true))
    Assert-WtEqual $registers.Count 1 'Registrations of the task'
    Assert-WtEqual (Format-WtPinText $registers[0]) 'Register-ScheduledTask -TaskPath $taskPath -TaskName ''agentspace-forwards'' -ErrorAction Stop -Action (New-AgentspaceTaskAction ''agentspace-forwards.ps1'') -Trigger $forwardsTriggers -Principal $principal -Settings (New-AgentspaceTaskSettings 0 @{ Priority = 4 }) -Force' 'The registration'
    # What the shared parts are, each assigned or defined once: SYSTEM, PowerShell 7 by its full path, and IgnoreNew.
    foreach ($text in '$principal = New-ScheduledTaskPrincipal -UserId ''SYSTEM'' -LogonType ServiceAccount -RunLevel Highest', 'return New-ScheduledTaskAction -Execute $pwsh7Path -Argument $argument', 'return New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew -ExecutionTimeLimit (New-TimeSpan -Minutes $LimitMinutes) ', '$forwardsTriggers = @(New-ScheduledTaskTrigger -AtStartup) + @(New-AgentspaceIdleTriggers)') {
      Assert-WtEqual ([regex]::Matches($t, [regex]::Escape($text)).Count) 1 ('Places that hold: ' + $text)
    }
  }
  Test-WtCase 'Forwards (text) (no plant: read from the settings that are made): The task runs at priority 4, an ordinary program''s, with no time limit and no second instance, and it alone is given a priority' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $define = @($ast.FindAll({ param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq 'New-AgentspaceTaskSettings' }, $true))
    Assert-WtEqual $define.Count 1 'Definitions of New-AgentspaceTaskSettings'
    $calls = @($ast.FindAll({ param($n) $n -is [Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ceq 'New-AgentspaceTaskSettings' }, $true) | ForEach-Object { $_.Extent.Text })
    Assert-WtEqual ($calls -join ' | ') 'New-AgentspaceTaskSettings 20 | New-AgentspaceTaskSettings 10 | New-AgentspaceTaskSettings 4 | New-AgentspaceTaskSettings 0 @{ Priority = 4 }' 'The settings of the four tasks'
    # Objects in memory, which register nothing, made by the install's own function.
    . ([scriptblock]::Create($define[0].Extent.Text))
    $made = @($calls | ForEach-Object { $s = & ([scriptblock]::Create($_)); "$($s.Priority) $($s.ExecutionTimeLimit) $($s.MultipleInstances)" })
    Assert-WtEqual ($made -join ' | ') '7 PT20M IgnoreNew | 7 PT10M IgnoreNew | 7 PT4M IgnoreNew | 4 PT0S IgnoreNew' 'What each task gets'
  }
  # The install's own text for the task, run over stand-ins for every Task Scheduler cmdlet, under both PowerShells. The
  # script it finds installed holds `new`. Record is what forwards-started holds first, or nothing for no file, and each of
  # Faults is one install, over what the one before left. One line for each shell: what each install did, and the record.
  $forwardsHash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::ASCII.GetBytes('new'))).ToLowerInvariant()
  $forwardsDriver = {
    param([AllowNull()][string]$Record, [string[]]$Faults, [switch]$Slept)
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $top = @($ast.EndBlock.Statements)
    $copy = @($top | Where-Object { $_ -is [Management.Automation.Language.ForEachStatementAst] -and $_.Condition.Extent.Text -ceq '$installs' })
    $name = @($top | Where-Object { $_.Extent.Text -ceq '$forwardsRecord = Join-Path $agentspaceDir ''forwards-started''' })
    $block = @($top | Where-Object { $_ -is [Management.Automation.Language.TryStatementAst] -and $_.Extent.Text.Contains('$forwardsTriggers') })
    Assert-WtEqual "$($copy.Count) $($name.Count) $($block.Count)" '1 1 1' 'The parts of install.ps1'
    Assert-Wt ($name[0].Extent.StartOffset -lt $copy[0].Extent.StartOffset -and $copy[0].Extent.StartOffset -lt $block[0].Extent.StartOffset) 'The script MUST be in place before its task is started'
    $idle = $ast.Extent.Text.IndexOf('-TaskName ''agentspace-idle'' -Action', [StringComparison]::Ordinal)
    $state = $ast.Extent.Text.IndexOf('$idleState = ', [StringComparison]::Ordinal)
    Assert-Wt ($idle -gt 0 -and $idle -lt $block[0].Extent.StartOffset -and $block[0].Extent.StartOffset -lt $state) 'The task MUST be registered after the idle check''s, and before its line'
    $text = @'
param([string]$Fault)
$ErrorActionPreference = 'Stop'
Import-Module Microsoft.PowerShell.Management, Microsoft.PowerShell.Utility
$PSModuleAutoLoadingPreference = 'None'
$agentspaceDir = Split-Path -Parent $PSCommandPath
$running = ($Fault -ne 'new host')
$started = $false
$slept = 0
$log = Join-Path $agentspaceDir 'forwards.log'
$oldTime = '2026-01-01T00:00:00Z'
$newTime = '2026-01-02T03:04:05Z'
if ($Fault -eq 'old cannot') { [IO.File]::WriteAllText($log, "$oldTime Could not start (Old)`n") }
if ($Fault -eq 'old started') { [IO.File]::WriteAllText($log, "$oldTime Started: watches ports 8811 and 53147`n") }
if ($Fault -eq 'cut') { [IO.File]::WriteAllText($log, ("$oldTime Started: watches ports 8811 and 53147`n" * 20)) }
function Add-StandInLine([string]$Text) { [IO.File]::AppendAllText($log, $Text) }
$taskPath = '\agentspace\'
$principal = 'system'
function Write-AgentspaceOut([string]$Text) { [Console]::Out.WriteLine($Text) }
function Write-AgentspaceWarning([string]$Text) { [Console]::Out.WriteLine($Text) }
function New-AgentspaceTaskAction([string]$Script) { $Script }
function New-AgentspaceTaskSettings([int]$LimitMinutes, [hashtable]$More) { $LimitMinutes }
function New-ScheduledTaskTrigger { 'trigger' }
function New-AgentspaceIdleTriggers { 'idle trigger 1'; 'idle trigger 2' }
function New-TimeSpan { 5 }
function Out-Null { }
function Start-Sleep {
  param($Milliseconds)
  if (-not $script:started) { return }
  $script:slept += $Milliseconds
  if ($Fault -eq 'late' -and $script:slept -eq 3000) { Add-StandInLine "$newTime Started: watches ports 8811 and 53147`n" }
}
function Get-FileHash { throw 'A cmdlet that a Windows PowerShell 5.1 session may lack' }
function Get-StandInRecord { if ([IO.File]::Exists((Join-Path $agentspaceDir 'forwards-started'))) { 'a record' } else { 'no record' } }
function Register-ScheduledTask { [Console]::Out.WriteLine('register'); if ($Fault -eq 'register') { throw "Not`r`n  allowed" } }
function Stop-ScheduledTask { [Console]::Out.WriteLine('stop, ' + (Get-StandInRecord)); if ($Fault -ne 'stop') { $script:running = $false } }
function Get-ScheduledTask {
  $state = 'Ready'
  if ($script:running) {
    $state = 'Running'
    if ($script:started -and (($Fault -eq 'slow' -and $script:slept -lt 9000) -or ($Fault -eq 'too slow' -and $script:slept -lt 16000))) { $state = 'Queued' }
  }
  New-Object PSObject -Property @{ State = $state }
}
function Start-ScheduledTask {
  [Console]::Out.WriteLine('start, one runs: ' + $script:running + ', ' + (Get-StandInRecord))
  if ($Fault -eq 'start') { throw 'Refused' }
  $script:started = $true
  $script:running = (@('ends', 'dies', 'old started') -notcontains $Fault)
  if (@('none', 'new host', 'stop', 'dies') -contains $Fault) { Add-StandInLine "$newTime Started: watches ports 8811 and 53147`n" }
  if ($Fault -eq 'cannot') { Add-StandInLine "$newTime Could not start (Win32Exception)`n" }
  if ($Fault -eq 'partial') { Add-StandInLine "$newTime Could not start (Partial)" }
  if ($Fault -eq 'cut') { [IO.File]::WriteAllText($log, "$newTime Could not start (Cut)`n") }
}
'@
    $text += "`r`n" + $name[0].Extent.Text + "`r`n" + $block[0].Extent.Text + "`r`n[Console]::Out.WriteLine('went on')`r`n[IO.File]::WriteAllText((Join-Path `$agentspaceDir 'slept'), [string]`$script:slept)`r`n"
    $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{}
    foreach ($shell in $winPowerShell, $script:WtPwsh) {
      $dir = New-WtCase -TestHome $testHome
      $driver = Join-Path $dir 'driver.ps1'
      $kept = Join-Path $dir 'forwards-started'
      Write-WtText -TestHome $testHome -Path $driver -Text $text
      Write-WtText -TestHome $testHome -Path (Join-Path $dir 'agentspace-forwards.ps1') -Text 'new'
      if ($Record) { Write-WtText -TestHome $testHome -Path $kept -Text $Record }
      $did = foreach ($fault in $Faults) {
        $r = Start-ConformanceProcess -FilePath $shell -Arguments @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $driver, $fault) -ChildEnvironment $childEnv -TimeoutSeconds 60 -WorkingDirectory $testHome.UserProfile
        "$($r.ExitCode)|" + (@(Get-WtLines -Text $r.Stdout) -join '|') + '|' + $r.Stderr.Trim()
        $holds = if ([IO.File]::Exists($kept)) { [IO.File]::ReadAllText($kept) } else { 'none' }
        if ($holds -ceq "$forwardsHash`n") { 'new' } else { $holds.TrimEnd() }
        if ($Slept) { 'slept ' + [IO.File]::ReadAllText((Join-Path $dir 'slept')) }
      }
      $did -join ' '
    }
  }
  $forwardsLine = 'Installed: agentspace-forwards ends a dead session that holds the board''s ports (task Running)'
  $forwardsWarning = { param([string]$Why) "install.ps1: warning: agentspace-forwards was not started: $Why; a dead session may hold the board's ports, the host is usable, and the next sync tries again" }
  $forwardsRestart = "0|register|stop, no record|start, one runs: False, no record|$forwardsLine|went on| new"
  Test-WtCase 'Forwards (run) (plant fw11-stop-always): An install whose script is the one last started leaves the one that runs running' {
    foreach ($got in (& $forwardsDriver "$forwardsHash`n" 'none')) { Assert-WtEqual $got "0|register|start, one runs: True, a record|$forwardsLine|went on| new" 'What the install did' }
  }
  Test-WtCase 'Forwards (run) (no plant: the case above has it): An install with no record, or whose record is of another script, stops the one that runs, waits for its end, starts it and records it' {
    foreach ($record in '', "$('0' * 64)`n", $forwardsHash) { foreach ($got in (& $forwardsDriver $record 'none')) { Assert-WtEqual $got $forwardsRestart 'What the install did' } }
    # A task that is started and does not run yet is waited for, 15 seconds at most.
    foreach ($got in (& $forwardsDriver '' 'slow')) { Assert-WtEqual $got $forwardsRestart 'What an install did whose task was slow to run' }
  }
  Test-WtCase 'Forwards (run) (no plant: it is the control): An install on a host where none runs stops nothing, starts it and records it' {
    foreach ($got in (& $forwardsDriver '' 'new host')) { Assert-WtEqual $got "0|register|start, one runs: False, no record|$forwardsLine|went on| new" 'What the install did' }
  }
  Test-WtCase 'Forwards (run) (no plant: which files are compared): The record goes before the script is replaced by another, and stays when the script is the same' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $top = @($ast.EndBlock.Statements)
    $at = @(0..($top.Count - 1) | Where-Object { $top[$_].Extent.Text.StartsWith('$forwardsPair = ') })
    Assert-WtEqual $at.Count 1 'Statements that read the two scripts'
    Assert-Wt ($top[$at[0] + 2].Extent.Text.StartsWith('foreach ($entry in $installs)')) 'The record MUST go just before the copy'
    $text = "`$ErrorActionPreference = 'Stop'`r`n`$agentspaceDir = Join-Path `$PSScriptRoot 'installed'`r`n" + ((-1..1 | ForEach-Object { $top[$at[0] + $_].Extent.Text }) -join "`r`n") + "`r`n[Console]::Out.WriteLine([IO.File]::Exists(`$forwardsRecord))`r`n"
    $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{}
    foreach ($shell in $winPowerShell, $script:WtPwsh) {
      foreach ($pair in @(@('the same', 'a', 'a', 'True'), @('another', 'a', 'b', 'False'), @('one in place of none', '', 'b', 'False'))) {
        $dir = New-WtCase -TestHome $testHome
        $driver = Join-Path $dir 'driver.ps1'
        $installed = Join-Path $dir 'installed'
        [void][IO.Directory]::CreateDirectory($installed)
        Write-WtText -TestHome $testHome -Path $driver -Text $text
        Write-WtText -TestHome $testHome -Path (Join-Path $installed 'forwards-started') -Text 'x'
        if ($pair[1]) { Write-WtText -TestHome $testHome -Path (Join-Path $installed 'agentspace-forwards.ps1') -Text $pair[1] }
        Write-WtText -TestHome $testHome -Path (Join-Path $dir 'agentspace-forwards.ps1') -Text $pair[2]
        $r = Start-ConformanceProcess -FilePath $shell -Arguments @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $driver) -ChildEnvironment $childEnv -TimeoutSeconds 60 -WorkingDirectory $testHome.UserProfile
        Assert-WtEqual "$($r.ExitCode)|$($r.Stdout.Trim())|$($r.Stderr.Trim())" "0|$($pair[3])|" "Whether the record is there after $($pair[0])"
      }
    }
  }
  Test-WtCase 'Forwards (run) (no plant: the record''s order): After an install whose stop, or whose start, failed, the next one stops the one that runs and starts it' {
    foreach ($fault in @(
        @('stop', ('0|register|stop, no record|' + (& $forwardsWarning 'The one that runs did not stop within 30 seconds') + '|went on| none')),
        @('start', ('0|register|stop, no record|start, one runs: False, no record|' + (& $forwardsWarning 'Refused') + '|went on| none')))) {
      foreach ($got in (& $forwardsDriver "$('0' * 64)`n" @($fault[0], 'none'))) { Assert-WtEqual $got "$($fault[1]) $forwardsRestart" 'What the two installs did' }
    }
  }
  Test-WtCase 'Forwards (run) (no plant: it is said and nothing stops): A failure is the one warning line, with nothing on stderr of PowerShell''s own, no record is written, and the install goes on' {
    foreach ($got in (& $forwardsDriver "$('0' * 64)`n" 'register')) { Assert-WtEqual $got ('0|register|' + (& $forwardsWarning 'Not allowed') + "|went on| $('0' * 64)") 'A registration that fails' }
    foreach ($fault in @(@('ends', 'Ready'), @('too slow', 'Queued'))) {
      foreach ($got in (& $forwardsDriver '' $fault[0])) { Assert-WtEqual $got ('0|register|stop, no record|start, one runs: False, no record|' + (& $forwardsWarning "Its task reads $($fault[1]), not Running, 15 seconds after its start") + '|went on| none') 'A task that does not run' }
    }
    foreach ($got in (& $forwardsDriver '' 'dies')) { Assert-WtEqual $got ('0|register|stop, no record|start, one runs: False, no record|' + (& $forwardsWarning 'Its task reads Ready after it started; its log, forwards.log, may say why') + '|went on| none') 'A task that runs for a moment and ends' }
  }
  # The wait for what agentspace-forwards says of itself (E1.19-T01-S04, #0649): its log has a new line since the start,
  # `Started: ` or `Could not start (`, looked for every 100 ms; with none within 15 seconds the task's state decides.
  # `slept` is the sum of the stand-in Start-Sleep's milliseconds after the start.
  $forwardsFirst = "0|register|stop, no record|start, one runs: False, no record|"
  $forwardsSame = {
    param([string]$Fault, [string]$Said, [string]$Kept, [int]$Slept)
    foreach ($got in (& $forwardsDriver '' $Fault -Slept)) { Assert-WtEqual $got "$forwardsFirst$Said|went on| $Kept slept $Slept" "What the install did ($Fault)" }
  }
  Test-WtCase 'Forwards (wait) (plant su20-no-early-end): The wait ends as soon as the log has its new Started line' {
    & $forwardsSame 'late' $forwardsLine 'new' 3000
  }
  Test-WtCase 'Forwards (wait) (no plant: the line''s two forms): A new Could not start line is the one warning line, at once' {
    & $forwardsSame 'cannot' (& $forwardsWarning 'Its log, forwards.log, says: Could not start (Win32Exception)') 'none' 100
  }
  Test-WtCase 'Forwards (wait) (plant su19-reads-old-lines): A line that the log held before the start is not read, a Could not start and a Started alike' {
    & $forwardsSame 'old cannot' $forwardsLine 'new' 15000
    & $forwardsSame 'old started' (& $forwardsWarning 'Its task reads Ready, not Running, 15 seconds after its start') 'none' 15000
  }
  Test-WtCase 'Forwards (wait) (no plant: the fallback): With no new line, or with half a line, the task''s state after 15 seconds decides' {
    & $forwardsSame 'silent' $forwardsLine 'new' 15000
    & $forwardsSame 'partial' $forwardsLine 'new' 15000
    & $forwardsSame 'ends' (& $forwardsWarning 'Its task reads Ready, not Running, 15 seconds after its start') 'none' 15000
  }
  Test-WtCase 'Forwards (wait) (no plant: a log that was cut short): A log shorter than it was is read from its start' {
    & $forwardsSame 'cut' (& $forwardsWarning 'Its log, forwards.log, says: Could not start (Cut)') 'none' 100
  }
  Test-WtCase 'Forwards (text) (no plant: neither names the other): The program is no proof of life: the idle check reads nothing of it, and it names no proof file' {
    $idle = Read-WtScriptCode 'agentspace-idle-check.ps1'
    foreach ($never in 'forwards', '8811', '53147', '53148', 'OpenSSH/Operational') { Assert-Wt ($idle.IndexOf($never, [StringComparison]::OrdinalIgnoreCase) -lt 0) ("agentspace-idle-check.ps1 MUST NOT name {0}" -f $never) }
    $program = Read-WtScriptCode 'agentspace-forwards.ps1'
    foreach ($never in 'alive', 'last-active', 'agentspace-touch', '.claude') { Assert-Wt ($program.IndexOf($never, [StringComparison]::OrdinalIgnoreCase) -lt 0) ("agentspace-forwards.ps1 MUST NOT name {0}" -f $never) }
  }
  Test-WtCase 'Policy (text): The install sets Windows Update''s NoAutoUpdate and NoAutoRebootWithLoggedOnUsers to 1 under the AU policy key' {
    $t = Read-WtScriptCode 'install.ps1'
    Assert-Wt ($t -match 'SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate\\AU') 'The AU policy key'
    Assert-Wt ($t.Contains('NoAutoUpdate') -and $t.Contains('NoAutoRebootWithLoggedOnUsers')) 'Both policy values'
  }
  Test-WtCase 'DefaultShell (text): The install writes DefaultShell under HKLM:\SOFTWARE\OpenSSH, and no DefaultShellCommandOption' {
    $t = Read-WtScriptCode 'install.ps1'
    Assert-Wt ($t -match '[''"]DefaultShell[''"]' -and $t -match 'SOFTWARE\\OpenSSH') 'install.ps1 MUST write DefaultShell under HKLM:\SOFTWARE\OpenSSH'
    Assert-Wt ($t -notmatch 'DefaultShellCommandOption') 'install.ps1 MUST NOT write DefaultShellCommandOption'
    Assert-Wt ($t -match '(?i)C:\\Program Files\\Git\\bin\\bash\.exe') 'install.ps1 MUST name Git Bash''s launcher'
    Assert-Wt ($t -match '(?i)C:\\Windows\\System32\\WindowsPowerShell\\v1\.0\\powershell\.exe') 'install.ps1 MUST name Windows PowerShell 5.1 as the fallback'
  }
  Test-WtCase 'Policy, DefaultShell (text): The bootstrap, which runs one tool at a time beside the install, leaves both to it' {
    $t = Read-WtScriptCode 'bootstrap.ps1'
    foreach ($n in @('DefaultShell', 'WindowsUpdate', 'NoAutoUpdate', 'HKLM:')) { Assert-Wt (-not $t.Contains($n)) "bootstrap.ps1 MUST NOT name $n" }
  }
  Test-WtCase 'Tools (text): agentspace-tools.ps1 does not update PowerShell 7' {
    $t = Read-WtScriptCode 'agentspace-tools.ps1'
    Assert-Wt ($t -notmatch '(?i)winget\s+upgrade[^\n]*Microsoft\.PowerShell') 'The tools script MUST NOT winget-upgrade PowerShell 7'
  }
  Test-WtCase 'Patch (text): The patch run searches with the criteria IsInstalled=0 and IsHidden=0 and Type=''Software''' {
    $t = Read-WtScriptCode 'agentspace-patch.ps1'
    Assert-Wt ($t.Contains("IsInstalled=0 and IsHidden=0 and Type='Software'")) 'The search criteria'
    Assert-Wt ($t.Contains('Microsoft.Update.Session')) 'The Windows Update Agent API'
  }
  Test-WtCase 'Patch (text): The patch run restarts with shutdown.exe /r /t 0' {
    $t = Read-WtScriptCode 'agentspace-patch.ps1'
    Assert-Wt ($t -match '(?i)\bshutdown(\.exe)?[''"]?\s+/r\s+/t\s+0') 'shutdown.exe /r /t 0'
  }
  Test-WtCase 'Idle (text): The idle check powers off with shutdown.exe /s /t 0' {
    $t = Read-WtScriptCode 'agentspace-idle-check.ps1'
    Assert-Wt ($t -match '(?i)\bshutdown(\.exe)?[''"]?\s+/s\s+/t\s+0') 'shutdown.exe /s /t 0'
  }

  Test-WtCase 'Touch (text): install.ps1 puts agentspace-touch.ps1 and its shim in the bin folder, makes the proof file, lets BUILTIN\Users write it, and prints its line' {
    $t = Read-WtScriptCode 'install.ps1'
    Assert-Wt ($t -match '@\(''agentspace-touch\.ps1'', \(Join-Path \$agentspaceDir ''bin''\)\)') 'install.ps1 MUST install agentspace-touch.ps1 into the bin folder'
    Assert-Wt ($t -match '@\(''agentspace-touch'', \(Join-Path \$agentspaceDir ''bin''\)\)') 'install.ps1 MUST install the agentspace-touch shim into the bin folder'
    Assert-Wt ($t -match 'Join-Path \$agentspaceDir ''alive''') 'install.ps1 MUST make C:\ProgramData\agentspace\alive'
    Assert-Wt ($t.Contains('S-1-5-32-545')) 'install.ps1 MUST name BUILTIN\Users by its SID'
    Assert-Wt ($t.Contains("'Installed: proof of life, agentspace-touch and the proof file (users may write it), stamped at boot by the boot task'")) 'install.ps1 MUST print its proof-of-life Installed: line'
  }
  Test-WtCase 'Touch (text): agentspace-touch.ps1 names the proof file by its fixed path and prints nothing of its own on stdout' {
    $t = Read-WtScriptCode 'agentspace-touch.ps1'
    Assert-Wt ($t.Contains("'C:\ProgramData\agentspace\alive'")) 'agentspace-touch.ps1 MUST name C:\ProgramData\agentspace\alive'
    Assert-Wt ($t -notmatch '(?m)^\s*Write-Host\b|\bWrite-Output\b|\[Console\]::Out\b') 'agentspace-touch.ps1 MUST NOT write to stdout itself'
  }
  # The architect, 7:51am Eastern, 2026-12-11: a projects folder counted as proof because it cannot be read
  # writes its line to idle.log on every check that counts it. The check's seam writes no log, so its
  # run cases cannot see the write; this reads it from the script (reviewer of #0431). Plant: W-UNREADABLE-LOG.
  Test-WtCase 'Idle (text) [W-UNREADABLE-LOG]: The Proof unreadable line goes to stderr and to idle.log, and the check writes it wherever it counts an unreadable read' {
    $ast = Get-WtScriptAst -Name 'agentspace-idle-check.ps1'
    $defs = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq 'Write-AgentspaceUnreadable' }, $true))
    Assert-WtEqual $defs.Count 1 'Write-AgentspaceUnreadable definitions'
    $inner = @($defs[0].Body.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true))
    Assert-Wt (@($inner | Where-Object { $_.GetCommandName() -eq 'Write-AgentspaceError' }).Count -eq 1) 'Write-AgentspaceUnreadable MUST write its line to stderr'
    $logCalls = @($inner | Where-Object {
        $_.GetCommandName() -eq 'Write-AgentspaceLog' -and $_.CommandElements.Count -ge 3 -and
        $_.CommandElements[1] -is [System.Management.Automation.Language.VariableExpressionAst] -and
        $_.CommandElements[1].VariablePath.UserPath -eq 'logPath' })
    Assert-WtEqual $logCalls.Count 1 'Write-AgentspaceUnreadable''s writes to $logPath'
    $uses = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -eq 'Write-AgentspaceUnreadable' }, $true))
    Assert-Wt ($uses.Count -ge 1) 'The check MUST write the line through Write-AgentspaceUnreadable'
    $t = Read-WtScriptCode 'agentspace-idle-check.ps1'
    Assert-Wt ($t.Contains("`$logPath = 'C:\ProgramData\agentspace\idle.log'")) 'Without its seam the check''s log MUST be C:\ProgramData\agentspace\idle.log'
    Assert-WtEqual ([regex]::Matches($t, "' unreadable: '").Count) 1 'The places that build an unreadable line'
  }

  # --- PowerShell 7's pinned release, from its zip (D247) ----------------------------------------------------------------
  Test-WtCase 'PowerShell 7 (pin): powershell-7.ps1 alone assigns the version, the zip digest and the release base' {
    $name = 'powershell-7.ps1'
    $ast = Get-WtScriptAst -Name $name
    $v = @($pinNames | ForEach-Object { Get-WtPinConstant -Ast $ast -Name $name -Variable $_ })
    Assert-Wt ($v[0] -cmatch '^\d+\.\d+\.\d+$') '$PowerShell7Version MUST take the form of a stable release version'
    Assert-Wt ($v[1] -cmatch '^[0-9a-f]{64}$') '$PowerShell7ZipSha256 MUST be 64 lower-case hex digits'
    Assert-WtEqual $v[2] 'https://github.com/PowerShell/PowerShell/releases/download' '$PowerShell7ReleaseBase'
    foreach ($file in @('install.ps1', 'bootstrap.ps1', 'setup.ps1')) {
      $code = Read-WtScriptCode $file
      foreach ($variable in $pinNames) {
        Assert-Wt ($code -notmatch ('\$' + [regex]::Escape($variable) + '\s*=')) ($file + ' MUST use the shared installer pin')
      }
    }
  }
  Test-WtCase 'PowerShell 7 (pin): The shared functions name no URL, pwsh.exe''s folder or msiexec of their own, and Save and Install give the files to SYSTEM unless told otherwise' {
    $name = 'powershell-7.ps1'
    $ast = Get-WtScriptAst -Name $name
    foreach ($f in (Get-WtPs7Closure -Ast $ast -Name $name)) {
      $ft = Get-WtFunctionText -Ast $ast -Name $name -Function $f
      Assert-Wt (-not ($ft -match '(?i)https?://')) ($f + ' MUST take the release base as a parameter and hold no URL of its own')
      Assert-Wt (-not ($ft -match '(?i)Program Files')) ($f + ' MUST take the folder as a parameter, so that a run reaches no real one')
      Assert-Wt (-not ($ft -match '(?i)msiexec\.exe')) ($f + ' MUST NOT name msiexec')
    }
    foreach ($f in @('Save-AgentspacePowerShell7', 'Install-AgentspacePowerShell7', 'Update-AgentspacePowerShell7')) {
      $defs = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ieq $f }, $true))
      Assert-WtEqual $defs.Count 1 ('Definitions of ' + $f)
      $params = @($defs[0].Parameters) + @($defs[0].Body.ParamBlock.Parameters) | Where-Object { $null -ne $_ }
      $owner = @($params | Where-Object { $_.Name.VariablePath.UserPath -ieq 'OwnerSid' })
      Assert-WtEqual $owner.Count 1 ($f + '''s OwnerSid')
      Assert-WtEqual $owner[0].DefaultValue.Extent.Text '''S-1-5-18''' ($f + '''s default owner')
    }
  }
  Test-WtCase 'PowerShell 7 (text): No script reads the newest release of PowerShell 7 or asks winget for it, and none names its MSI''s asset' {
    foreach ($file in (Get-ChildItem -LiteralPath $resolvedDir -File -Filter '*.ps1')) {
      $code = Read-WtScriptCode $file.Name
      Assert-Wt ($code -notmatch '(?i)PowerShell/PowerShell/releases/latest') ($file.Name + ' MUST NOT read PowerShell 7''s newest release')
      Assert-Wt ($code -notmatch '(?i)[''"]PowerShell/PowerShell[''"]') ($file.Name + ' MUST NOT look PowerShell 7''s release up by its repository')
      Assert-Wt ($code -notmatch '(?i)[''"]Microsoft\.PowerShell(-Preview)?[''"]') ($file.Name + ' MUST NOT give winget PowerShell 7''s id')
      Assert-Wt ($code -notmatch '(?i)winget(\.exe)?\s[^\n]*Microsoft\.PowerShell') ($file.Name + ' MUST NOT start winget for PowerShell 7')
    }
    foreach ($n in @('powershell-7.ps1', 'install.ps1', 'bootstrap.ps1', 'agentspace-tools.ps1')) {
      Assert-Wt ((Read-WtScriptText $n) -notmatch '(?i)win-x64\.msi') ($n + ' MUST NOT name the release''s MSI')
    }
  }
  Test-WtCase 'PowerShell 7 (text): -Only tools calls powershell-7.ps1 -Next after every other thing of that part' {
    $installer = Get-WtScriptAst -Name 'powershell-7.ps1'
    $update = Get-WtPinCall -Ast $installer -Name 'powershell-7.ps1' -Function 'Update-AgentspacePowerShell7'
    Assert-WtEqual (Format-WtPinText $update) 'Update-AgentspacePowerShell7 $PowerShell7Version $PowerShell7ZipSha256 $PowerShell7ReleaseBase $pwsh7Folder ''HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager'' -ForLaptop:$Laptop' 'The pin, Session Manager and laptop switch'
    $branch = $update.Parent.Parent.Parent
    Assert-Wt ($branch -is [System.Management.Automation.Language.IfStatementAst] -and $branch.Clauses[0].Item1.Extent.Text -ceq '$Now' -and $branch.ElseClause -eq $update.Parent.Parent) 'The update MUST be in the other arm of -Now'
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $calls = @($ast.FindAll({
        param($n)
        $n -is [System.Management.Automation.Language.CommandAst] -and
        $n.InvocationOperator -eq [System.Management.Automation.Language.TokenKind]::Ampersand -and
        (Format-WtPinText $n) -ceq "& (Join-Path `$PSScriptRoot 'powershell-7.ps1') -Next"
      }, $true))
    Assert-WtEqual $calls.Count 1 'Calls to the shared installer with -Next'
    $call = $calls[0]
    $part = @($ast.EndBlock.Statements | Where-Object { $_ -is [System.Management.Automation.Language.IfStatementAst] -and (Format-WtPinText $_.Clauses[0].Item1) -ceq '$only -eq ''tools''' })
    Assert-WtEqual $part.Count 1 'The parts for -Only tools'
    $statements = @($part[0].Clauses[0].Item2.Statements)
    $at = @(0..($statements.Count - 1) | Where-Object { $call.Extent.StartOffset -ge $statements[$_].Extent.StartOffset -and $call.Extent.EndOffset -le $statements[$_].Extent.EndOffset })
    Assert-WtEqual $at.Count 1 'The call MUST be a statement of -Only tools'
    $after = @($statements | Select-Object -Skip ($at[0] + 1))
    Assert-Wt ($after.Count -ge 1 -and $after[-1].Extent.Text -ceq 'exit 0') 'The part MUST end with exit 0'
    $names = @($after | ForEach-Object { $_.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true) } | ForEach-Object { $_.GetCommandName() } | Where-Object { $_ -cne 'Write-AgentspaceWarning' })
    Assert-WtEqual ($names -join ', ') '' 'What -Only tools does after the update, its warning aside'
    $said = (@($statements[$at[0]]) + $after | ForEach-Object { $_.Extent.Text }) -join "`n"
    Assert-Wt ($said.Contains("'install.ps1: warning: '")) 'What the update says MUST be written after install.ps1: warning:'
  }

  Test-WtCase 'PowerShell 7 (door) [D7-DIGEST]: -Now rejects the wrong digest before installing anything' {
    $case = New-WtPs7Door -BadDigest
    Enable-WtPs7Tasks -Case $case
    $run = Start-WtPs7Door -Case $case
    try {
      $result = Complete-WtPs7 -Run $run
      Assert-WtPs7Refused -Case $case -Run $result
      Assert-WtEqual $result.Stdout.Length 0 'The failed door stdout length'
      $want = '{0} from release v{1} has SHA-256 {2}, not the pinned {3}; it was removed and nothing was installed' -f $case.Zip, $case.Version, $case.AssetDigest, $case.ExpectedDigest
      Assert-WtEqual $result.Stderr.Trim() $want 'The digest refusal'
      Assert-WtEqual (Get-WtPs7DoorDownloads $case) 1 'Downloads of the mismatched ZIP'
      Assert-WtEqual @(Get-WtPs7TaskCalls $case).Count 0 'Task changes before the release was ready'
    } finally { Stop-WtPs7 -Run $run; $run.Process.Dispose() }
    # The mark of the first refusal forces the door to repair an existing older installation too.
    New-WtPs7Installed -Folder $case.Folder -Version $ps7Old
    $before = Get-WtSnapshot -Path $case.Folder
    $run = Start-WtPs7Door -Case $case
    try {
      $result = Complete-WtPs7 -Run $run
      Assert-WtEqual $result.ExitCode 1 'Exit code of a digest refusal over an existing installation'
      Assert-WtEqual $result.Stderr.Trim() $want 'The digest refusal over an existing installation'
      Assert-WtEqual (Get-WtSnapshot -Path $case.Folder) $before 'Existing installation after the refusal'
      Assert-WtEqual @(Get-WtPs7TaskCalls $case).Count 0 'Task changes on a digest refusal with an existing installation'
    } finally { Stop-WtPs7 -Run $run; $run.Process.Dispose() }
  }
  Test-WtCase 'PowerShell 7 (door) [D7-SERIAL]: Two -Now invocations finish after one download' {
    Test-WtPs7DoorOverlap
  }
  Test-WtCase 'PowerShell 7 (door) [D7-ABANDONED]: A waiting -Now installs after the first is ended mid-download' {
    Test-WtPs7DoorOverlap -CutFirst
  }
  Test-WtCase 'PowerShell 7 (door) [D7-BROKEN]: -Now repairs a pinned pwsh.exe that fails its version check' {
    $case = New-WtPs7Door
    Enable-WtPs7Tasks -Case $case
    Write-WtBytes -TestHome $testHome -Path (Join-Path $case.Folder 'pwsh.exe') -Bytes (Get-WtPs7Program -Version $case.Version -Broken)
    Write-WtText -TestHome $testHome -Path (Join-Path $case.Folder 'of-before.txt') -Text 'The broken installation'
    $run = Start-WtPs7Door -Case $case
    try {
      Assert-WtPs7DoorInstalled -Case $case -Run (Complete-WtPs7 -Run $run)
      Assert-WtEqual (Get-WtPs7DoorDownloads $case) 1 'Downloads when repairing the broken install'
      Assert-WtPs7TasksRestored -Case $case -OldInPlace $false
      Assert-WtPs7Clean -Case $case -Names '7,agentspace-old'
    } finally { Stop-WtPs7 -Run $run; $run.Process.Dispose() }
  }
  Test-WtCase 'PowerShell 7 (door) [D7-TASK-REFUSAL]: -Now restores the tasks when another program still holds the old folder' {
    $case = New-WtPs7Door
    Enable-WtPs7Tasks -Case $case
    New-WtPs7Installed -Folder $case.Folder -Version $ps7Old
    Write-WtText -TestHome $testHome -Path $case.Mark -Text "Starting`n"
    $holder = $null
    $held = $null
    $run = $null
    try {
      $holder = Start-WtPs7Holder -Exe (Join-Path $case.Folder 'pwsh.exe') -Dir $case.Dir
      # Running the stand-in alone did not prevent the rename on a test host.
      # Hold a file without delete sharing, as in the interrupted swap cases.
      $held = [IO.File]::Open((Join-Path $case.Folder 'of-before.txt'), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
      $run = Start-WtPs7Door -Case $case
      $result = Complete-WtPs7 -Run $run
      Assert-WtEqual $result.ExitCode 1 'Exit code while another program holds the folder'
      Assert-WtEqual $result.Stdout.Length 0 'The failed door stdout length'
      $lines = @(Get-WtLines -Text $result.Stderr)
      Assert-WtEqual $lines.Count 1 'Number of error lines'
      Assert-Wt ($lines[0].Contains('could not be moved away') -and $lines[0].Contains("the host's next start")) 'The refusal MUST still name the failed move and the next start'
      Assert-Wt (-not $holder.HasExited) 'The unrelated program MUST still run'
      Assert-WtPs7TasksRestored -Case $case -OldInPlace $true
      Assert-WtPs7Whole -Folder $case.Ready -Entries $case.Entries -What 'The staged PowerShell 7'
      Assert-Wt (Test-Path -LiteralPath $case.Mark -PathType Leaf) 'The install mark MUST survive the refusal'
    } finally {
      Stop-WtPs7 -Run $run
      if ($null -ne $run) { $run.Process.Dispose() }
      if ($null -ne $held) { $held.Dispose() }
      Stop-WtPs7Holder $holder
    }
  }
  Test-WtCase 'PowerShell 7 (door) [D7-MARK]: -Now repairs a healthy older pwsh.exe when an install mark is left' {
    $case = New-WtPs7Door
    New-WtPs7Installed -Folder $case.Folder -Version $ps7Old
    Write-WtText -TestHome $testHome -Path $case.Mark -Text "Starting`n"
    $run = Start-WtPs7Door -Case $case
    try {
      Assert-WtPs7DoorInstalled -Case $case -Run (Complete-WtPs7 -Run $run)
      Assert-WtEqual (Get-WtPs7DoorDownloads $case) 1 'Downloads when repairing the interrupted install'
      Assert-WtPs7Clean -Case $case -Names '7,agentspace-old'
    } finally { Stop-WtPs7 -Run $run; $run.Process.Dispose() }
  }
  Test-WtCase 'PowerShell 7 (door) [D7-SILENT]: -Now is silent after installing and after finding the installation healthy' {
    $case = New-WtPs7Door
    Enable-WtPs7Tasks -Case $case
    foreach ($shell in @($winPowerShell, $script:WtPwsh)) {
      $run = Start-WtPs7Door -Case $case -Shell $shell
      try { Assert-WtPs7DoorInstalled -Case $case -Run (Complete-WtPs7 -Run $run) }
      finally { Stop-WtPs7 -Run $run; $run.Process.Dispose() }
      Assert-WtEqual (Get-WtPs7DoorDownloads $case) 1 'Downloads with an installation already in place'
      Assert-WtEqual @(Get-WtPs7TaskCalls $case).Count 0 'Task changes on a new or healthy installation'
    }
    Assert-WtPs7Clean -Case $case
  }

  # The shared functions, run by each PowerShell from the script's parse tree, against a release served here.
  foreach ($ps7Row in $ps7Shells) {
    $label = $ps7Row[0]
    $shell = $ps7Row[1]
    Test-WtCase "PowerShell 7 (version): Under $label, the version is the first word of pwsh.exe's ProductVersion, and '' when there is none to read" {
      $c = New-WtPs7Case
      foreach ($row in @(@('there', '[7.6.10]'), @('text', '[]'), @('missing', '[]'))) {
        if ($row[0] -eq 'there') { New-WtPs7Installed -Folder $c.Folder -Version $ps7Old }
        if ($row[0] -eq 'text') { Write-WtText -TestHome $testHome -Path (Join-Path $c.Folder 'pwsh.exe') -Text 'no program' }
        if ($row[0] -eq 'missing') { Remove-WtFile -TestHome $testHome -Path (Join-Path $c.Folder 'pwsh.exe') }
        $r = Invoke-WtPs7 -Case $c -Shell $shell -Mode 'version'
        Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr.Trim())" "0|$($row[1])|" ('With pwsh.exe ' + $row[0])
      }
    }
    Test-WtCase "PowerShell 7 (zip run): Under $label, a new host gets 7 whole from the release's zip, with nothing left beside it, no zip in the temp folder and the files' rights the inherited ones" {
      $c = New-WtPs7Case
      $entries = Get-WtPs7Entries -Version $c.Version
      $sha = Set-WtPs7Asset -Case $c -Bytes (New-WtPs7Zip -Entries $entries)
      $r = Invoke-WtPs7 -Case $c -Shell $shell -Mode 'install' -Sha256 $sha
      Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr.Trim())" '0|installed|' 'The run'
      Assert-WtEqual (@($c.Server.Requests() | Where-Object { $_ -ceq $c.Path }).Count) 1 ('Requests of {0}; asked: {1}' -f $c.Path, ($c.Server.Requests() -join ' '))
      Assert-WtPs7Whole -Folder $c.Folder -Entries $entries -What '7'
      Assert-WtPs7Clean -Case $c
      foreach ($path in @($c.Parent) + @(Get-ChildItem -LiteralPath $c.Parent -Recurse -Force | ForEach-Object { $_.FullName })) {
        $acl = Get-Acl -LiteralPath $path
        $what = $path.Substring($c.Dir.Length + 1)
        Assert-WtEqual $acl.GetOwner([Security.Principal.SecurityIdentifier]).Value $ps7Sid ('The owner, the SID given, of ' + $what)
        Assert-Wt (-not $acl.AreAccessRulesProtected) ('The rules MUST be inherited: ' + $what)
        Assert-WtEqual @($acl.GetAccessRules($true, $false, [Security.Principal.SecurityIdentifier])).Count 0 ('Rules of its own: ' + $what)
      }
    }
    Test-WtCase "PowerShell 7 (zip run) (plant zp1-no-digest): Under $label, a zip whose SHA-256 is not the pinned one is refused naming both, nothing is unpacked, the zip is removed and a 7 that is there stays" {
      $ast = Get-WtScriptAst -Name 'powershell-7.ps1'
      $pinned = Get-WtPinConstant -Ast $ast -Name 'powershell-7.ps1' -Variable 'PowerShell7ZipSha256'
      $c = New-WtPs7Case
      $actual = Set-WtPs7Asset -Case $c -Bytes (New-WtPs7Zip -Entries (Get-WtPs7Entries -Version $c.Version))
      $r = Invoke-WtPs7 -Case $c -Shell $shell -Mode 'install' -Sha256 $pinned
      Assert-WtPs7Refused -Case $c -Run $r
      Assert-WtEqual $r.Stderr.Trim() ('{0} from release v{1} has SHA-256 {2}, not the pinned {3}; it was removed and nothing was installed' -f $c.Zip, $c.Version, $actual, $pinned) 'stderr'
      Assert-WtEqual @(Get-WtNames -Path $c.Parent | Where-Object { $_ -ne '7' }).Count 0 'Folders that the refusal left'
      New-WtPs7Installed -Folder $c.Folder -Version $ps7Old
      $before = Get-WtSnapshot -Path $c.Folder
      $r = Invoke-WtPs7 -Case $c -Shell $shell -Mode 'install' -Sha256 $pinned
      Assert-WtEqual $r.ExitCode 1 'Exit code over a 7 that is there'
      Assert-WtEqual (Get-WtSnapshot -Path $c.Folder) $before '7 after a refusal'
      Assert-WtPs7Clean -Case $c
    }
    Test-WtCase "PowerShell 7 (zip run): Under $label, an answer that ends before the bytes it announced installs nothing and leaves no zip" {
      $c = New-WtPs7Case
      $sha = Set-WtPs7Asset -Case $c -Bytes (New-WtPs7Zip -Entries (Get-WtPs7Entries -Version $c.Version))
      $c.Server.Mode = 'short'
      try { $r = Invoke-WtPs7 -Case $c -Shell $shell -Mode 'install' -Sha256 $sha } finally { $c.Server.Mode = 'whole' }
      Assert-WtPs7Refused -Case $c -Run $r
      $download = '{0} could not be downloaded from release v{1}, {2}: ' -f $c.Zip, $c.Version, $c.Url
      $digest = '{0} from release v{1} has SHA-256 ' -f $c.Zip, $c.Version
      Assert-Wt ($r.Stderr.StartsWith($download, [StringComparison]::Ordinal) -or $r.Stderr.StartsWith($digest, [StringComparison]::Ordinal)) ('stderr: {0}' -f $r.Stderr.Trim())
    }
    Test-WtCase "PowerShell 7 (zip run) (plant zp1-no-digest): Under $label, a whole answer that is a cut zip is refused by its SHA-256, and one whose SHA-256 is the given one is refused as it is unpacked" {
      $c = New-WtPs7Case
      $whole = New-WtPs7Zip -Entries (Get-WtPs7Entries -Version $c.Version)
      $cut = [byte[]]($whole[0..([int]($whole.Length / 2))])
      [void](Set-WtPs7Asset -Case $c -Bytes $cut)
      $r = Invoke-WtPs7 -Case $c -Shell $shell -Mode 'install' -Sha256 (Get-WtPs7Sha -Bytes $whole)
      Assert-WtPs7Refused -Case $c -Run $r
      $digest = '{0} from release v{1} has SHA-256 {2}, not the pinned {3}; it was removed and nothing was installed' -f $c.Zip, $c.Version, (Get-WtPs7Sha -Bytes $cut), (Get-WtPs7Sha -Bytes $whole)
      Assert-WtEqual $r.Stderr.Trim() $digest 'stderr of a cut zip'
      $r = Invoke-WtPs7 -Case $c -Shell $shell -Mode 'install' -Sha256 (Get-WtPs7Sha -Bytes $cut)
      Assert-WtPs7Refused -Case $c -Run $r
      $unpack = '{0} from release v{1} could not be unpacked: ' -f $c.Zip, $c.Version
      Assert-Wt ($r.Stderr.StartsWith($unpack, [StringComparison]::Ordinal)) ("stderr MUST start '{0}': {1}" -f $unpack, $r.Stderr.Trim())
    }
    Test-WtCase "PowerShell 7 (zip run): Under $label, a release with no such asset is refused, naming the release and the URL it tried" {
      $c = New-WtPs7Case
      $r = Invoke-WtPs7 -Case $c -Shell $shell -Mode 'install'
      Assert-WtPs7Refused -Case $c -Run $r
      $want = '{0} could not be downloaded from release v{1}, {2}: ' -f $c.Zip, $c.Version, $c.Url
      Assert-Wt ($r.Stderr.StartsWith($want, [StringComparison]::Ordinal)) ("stderr MUST start '{0}': {1}" -f $want, $r.Stderr.Trim())
      Assert-Wt ($r.Stderr.Trim().Length -gt $want.Trim().Length) 'The message MUST carry the download''s own error after the URL'
      Assert-WtEqual (@($c.Server.Requests() | Where-Object { $_ -ceq $c.Path }).Count) 1 'Requests of the zip'
    }
    Test-WtCase "PowerShell 7 (zip run): Under $label, a zip with no pwsh.exe says that it is still missing" {
      $c = New-WtPs7Case
      $sha = Set-WtPs7Asset -Case $c -Bytes (New-WtPs7Zip -Entries ([ordered]@{ 'other.txt' = $script:WtUtf8.GetBytes('x') }))
      $r = Invoke-WtPs7 -Case $c -Shell $shell -Mode 'install' -Sha256 $sha
      Assert-WtEqual $r.ExitCode 1 'Exit code'
      Assert-WtEqual $r.Stderr.Trim() ('{0}\pwsh.exe is still missing after the install of release v{1}' -f $c.Folder, $c.Version) 'stderr'
    }
    Test-WtCase "PowerShell 7 (zip run): Under $label, an entry whose path leads outside the folder is refused, and nothing is written outside" {
      $c = New-WtPs7Case
      $outside = Join-Path $c.Dir 'agentspace-slip.txt'
      foreach ($name in @('../agentspace-slip.txt', '..\..\agentspace-slip.txt', 'many/../../../agentspace-slip.txt', '../agentspace-unpacking-x/agentspace-slip.txt', $outside)) {
        $entries = [ordered]@{ 'pwsh.exe' = (Get-WtPs7Program -Version $c.Version); $name = $script:WtUtf8.GetBytes('out') }
        $sha = Set-WtPs7Asset -Case $c -Bytes (New-WtPs7Zip -Entries $entries)
        $r = Invoke-WtPs7 -Case $c -Shell $shell -Mode 'install' -Sha256 $sha
        $shown = $name.Replace($c.Dir, '<case>')
        $written = @(Get-ChildItem -LiteralPath $c.Dir -Recurse -Force -File -Filter 'agentspace-slip.txt')
        Assert-WtEqual $written.Count 0 ('Files written outside by the entry ' + $shown)
        Assert-WtPs7Refused -Case $c -Run $r
        $unpack = '{0} from release v{1} could not be unpacked: ' -f $c.Zip, $c.Version
        Assert-Wt ($r.Stderr.StartsWith($unpack, [StringComparison]::Ordinal)) ('The entry {0}: stderr: {1}' -f $shown, $r.Stderr.Trim())
        Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $c.Parent 'agentspace-unpacking-x'))) ('A folder beside the unpacking one was made by ' + $shown)
      }
    }
    Test-WtCase "PowerShell 7 (zip run): Under $label, a version that waits whole is returned at once and nothing is fetched" {
      $c = New-WtPs7Case
      $entries = Get-WtPs7Entries -Version $c.Version
      New-WtPs7Tree -Folder $c.Ready -Entries $entries
      $r = Invoke-WtPs7 -Case $c -Shell $shell -Mode 'save'
      Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr.Trim())" "0|1 $($c.Ready)|" 'What Save returned'
      Assert-WtEqual (@($c.Server.Requests() | Where-Object { $_ -ceq $c.Path }).Count) 0 'Requests of the zip'
      Assert-WtPs7Whole -Folder $c.Ready -Entries $entries -What 'The waiting folder'
    }
    Test-WtCase "PowerShell 7 (zip run): Under $label, Save unpacks a version beside 7 and leaves 7 as it is" {
      $c = New-WtPs7Case
      New-WtPs7Installed -Folder $c.Folder -Version $ps7Old
      $before = Get-WtSnapshot -Path $c.Folder
      $entries = Get-WtPs7Entries -Version $c.Version
      $sha = Set-WtPs7Asset -Case $c -Bytes (New-WtPs7Zip -Entries $entries)
      $r = Invoke-WtPs7 -Case $c -Shell $shell -Mode 'save' -Sha256 $sha
      Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr.Trim())" "0|1 $($c.Ready)|" 'What Save returned'
      Assert-WtPs7Whole -Folder $c.Ready -Entries $entries -What 'The waiting folder'
      Assert-WtEqual (Get-WtSnapshot -Path $c.Folder) $before '7'
      Assert-WtPs7Clean -Case $c -Names ('7,agentspace-' + $c.Version)
    }
    Test-WtCase "PowerShell 7 (zip run): Under $label, a 7 that has the pinned version already is kept as it is, and nothing is fetched" {
      $c = New-WtPs7Case
      New-WtPs7Installed -Folder $c.Folder -Version $c.Version
      $before = Get-WtSnapshot -Path $c.Folder
      $r = Invoke-WtPs7 -Case $c -Shell $shell -Mode 'install'
      Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr.Trim())" '0|installed|' 'The run'
      Assert-WtEqual (Get-WtSnapshot -Path $c.Folder) $before '7'
      Assert-WtEqual (@($c.Server.Requests() | Where-Object { $_ -ceq $c.Path }).Count) 0 'Requests of the zip'
      Assert-WtPs7Clean -Case $c
    }
    Test-WtCase "PowerShell 7 (zip run) [P-NO-START]: Under $label, a 7 of this very version whose pwsh.exe does not start is moved to agentspace-old, and 7 is whole" {
      $c = New-WtPs7Case
      [void](New-WtFolder -TestHome $testHome -Path $c.Folder)
      [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $testHome -Path (Join-Path $c.Folder 'pwsh.exe')), (Get-WtPs7Program -Version $c.Version -Broken))
      $entries = Get-WtPs7Entries -Version $c.Version
      $sha = Set-WtPs7Asset -Case $c -Bytes (New-WtPs7Zip -Entries $entries)
      $r = Invoke-WtPs7 -Case $c -Shell $shell -Mode 'install' -Sha256 $sha
      Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr.Trim())" '0|installed|' 'The run'
      Assert-WtPs7Whole -Folder $c.Folder -Entries $entries -What '7'
      Assert-WtEqual ((Get-WtNames -Path $c.Old) -join ',') 'pwsh.exe' 'agentspace-old'
      Assert-WtPs7Clean -Case $c -Names '7,agentspace-old'
    }
    Test-WtCase "PowerShell 7 (zip run): Under $label, over an install that was cut off, the half one is moved to agentspace-old in place of an older one, and 7 is whole" {
      $c = New-WtPs7Case
      Write-WtText -TestHome $testHome -Path (Join-Path $c.Folder 'half.txt') -Text 'half'
      Write-WtText -TestHome $testHome -Path (Join-Path $c.Old 'older.txt') -Text 'older'
      $entries = Get-WtPs7Entries -Version $c.Version
      $sha = Set-WtPs7Asset -Case $c -Bytes (New-WtPs7Zip -Entries $entries)
      $r = Invoke-WtPs7 -Case $c -Shell $shell -Mode 'install' -Sha256 $sha
      Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr.Trim())" '0|installed|' 'The run'
      Assert-WtPs7Whole -Folder $c.Folder -Entries $entries -What '7'
      Assert-WtEqual ((Get-WtNames -Path $c.Old) -join ',') 'half.txt' 'agentspace-old'
      Assert-WtPs7Clean -Case $c -Names '7,agentspace-old'
    }
  }

  # --- A run that is ended in each step, and run again: under Windows PowerShell 5.1, where a host's step 1 runs. ------
  # Each run is ended by the handle the test holds.
  Test-WtCase 'PowerShell 7 (cut): A run that is ended while it downloads, and run again, comes out with 7 whole' {
    $c = New-WtPs7Case
    $entries = Get-WtPs7Entries -Version $c.Version
    $sha = Set-WtPs7Asset -Case $c -Bytes (New-WtPs7Zip -Entries $entries)
    $run = $null
    $c.Server.Hold()
    try {
      $run = Start-WtPs7 -Case $c -Shell $winPowerShell -Mode 'install' -Sha256 $sha
      Wait-WtPs7 -Run $run -What 'the download stopped half way' -Until { $c.Server.Holding }
      Stop-WtPs7 -Run $run
    } finally { Stop-WtPs7 -Run $run; $c.Server.Release(); $c.Server.Mode = 'whole' }
    Assert-Wt (-not (Test-Path -LiteralPath $c.Folder) -and -not (Test-Path -LiteralPath $c.Ready)) 'A cut download MUST leave neither 7 nor a folder that reads as whole'
    $r = Invoke-WtPs7 -Case $c -Shell $winPowerShell -Mode 'install' -Sha256 $sha
    Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr.Trim())" '0|installed|' 'The run again'
    Assert-WtPs7Whole -Folder $c.Folder -Entries $entries -What '7'
    Assert-WtPs7Clean -Case $c
  }
  Test-WtCase 'PowerShell 7 (cut) (plant zp2-unpack-in-place): A run that is ended while it unpacks leaves no folder that reads as whole, and the next comes out with 7 whole' {
    $c = New-WtPs7Case
    $entries = Get-WtPs7Entries -Version $c.Version -Many 800
    $sha = Set-WtPs7Asset -Case $c -Bytes (New-WtPs7Zip -Entries $entries)
    $total = @($entries.Keys | Where-Object { -not $_.EndsWith('/') }).Count
    $run = $null
    try {
      $run = Start-WtPs7 -Case $c -Shell $winPowerShell -Mode 'install' -Sha256 $sha
      Wait-WtPs7 -Run $run -What 'twenty files unpacked' -Until { (Get-WtPs7FileCount $c.Unpacking) -ge 20 -or (Get-WtPs7FileCount $c.Ready) -ge 20 }
      Stop-WtPs7 -Run $run
    } finally { Stop-WtPs7 -Run $run }
    $half = (Get-WtPs7FileCount $c.Unpacking) + (Get-WtPs7FileCount $c.Ready)
    Assert-Wt ($half -gt 0 -and $half -lt $total) ('The run MUST have been ended in the unpacking, so nothing was shown: {0} of {1} files' -f $half, $total)
    Assert-Wt (-not (Test-Path -LiteralPath $c.Folder)) '7 MUST NOT be there'
    $r = Invoke-WtPs7 -Case $c -Shell $winPowerShell -Mode 'install' -Sha256 $sha
    Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr.Trim())" '0|installed|' 'The run again'
    Assert-WtPs7Whole -Folder $c.Folder -Entries $entries -What '7'
    Assert-WtPs7Clean -Case $c
  }
  # Made by hand: what a run that was ended in the middle of unpacking leaves, with pwsh.exe and a file of another zip in it.
  Test-WtCase 'PowerShell 7 (cut) (plant zp3-half-taken-whole): A half-full agentspace-unpacking, pwsh.exe in it, is never used: it is unpacked anew' {
    $c = New-WtPs7Case
    $entries = Get-WtPs7Entries -Version $c.Version
    $sha = Set-WtPs7Asset -Case $c -Bytes (New-WtPs7Zip -Entries $entries)
    New-WtPs7Installed -Folder $c.Unpacking -Version $c.Version
    $r = Invoke-WtPs7 -Case $c -Shell $winPowerShell -Mode 'install' -Sha256 $sha
    Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr.Trim())" '0|installed|' 'The run'
    Assert-WtPs7Whole -Folder $c.Folder -Entries $entries -What '7'
    Assert-WtPs7Clean -Case $c
  }
  # A file held open in a folder keeps the folder from being renamed, so the run stays at that step and can be ended there.
  Test-WtCase 'PowerShell 7 (cut): A run that is ended after the unpacking and before the folder is renamed, and run again, comes out with 7 whole' {
    $c = New-WtPs7Case
    $entries = Get-WtPs7Entries -Version $c.Version -Many 200
    $sha = Set-WtPs7Asset -Case $c -Bytes (New-WtPs7Zip -Entries $entries)
    $total = @($entries.Keys | Where-Object { -not $_.EndsWith('/') }).Count
    $run = $null; $held = $null
    try {
      $run = Start-WtPs7 -Case $c -Shell $winPowerShell -Mode 'install' -Sha256 $sha
      Wait-WtPs7 -Run $run -What 'two files unpacked' -Every 2 -Until { (Get-WtPs7FileCount $c.Unpacking) -ge 2 }
      Wait-WtPs7 -Run $run -What 'pwsh.exe held' -Every 2 -Until {
        try { $script:ps7Held = [IO.File]::Open((Join-Path $c.Unpacking 'pwsh.exe'), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite); $true } catch { $false }
      }
      $held = $script:ps7Held
      Wait-WtPs7 -Run $run -What 'every file unpacked' -Until { (Get-WtPs7FileCount $c.Unpacking) -eq $total }
      Start-Sleep -Seconds 3
      Assert-Wt (-not $run.Process.HasExited) 'The run MUST still be at the rename, so nothing was shown'
      Assert-Wt (-not (Test-Path -LiteralPath $c.Ready) -and -not (Test-Path -LiteralPath $c.Folder)) 'Nothing MUST read as whole before the rename'
      Stop-WtPs7 -Run $run
    } finally { Stop-WtPs7 -Run $run; if ($null -ne $held) { $held.Dispose() } }
    $r = Invoke-WtPs7 -Case $c -Shell $winPowerShell -Mode 'install' -Sha256 $sha
    Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr.Trim())" '0|installed|' 'The run again'
    Assert-WtPs7Whole -Folder $c.Folder -Entries $entries -What '7'
    Assert-WtPs7Clean -Case $c
  }
  # The waiting folder is made by hand, so that a file in it can be held before the run moves it.
  Test-WtCase 'PowerShell 7 (cut): A run that is ended after 7 was moved away and before the new one is there, and run again, comes out with 7 whole and fetches nothing' {
    $c = New-WtPs7Case
    $entries = Get-WtPs7Entries -Version $c.Version
    New-WtPs7Tree -Folder $c.Ready -Entries $entries
    New-WtPs7Installed -Folder $c.Folder -Version $ps7Old
    $run = $null; $held = $null
    try {
      $held = [IO.File]::Open((Join-Path $c.Ready 'empty.txt'), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
      $run = Start-WtPs7 -Case $c -Shell $winPowerShell -Mode 'install'
      Wait-WtPs7 -Run $run -What '7 moved away' -Until { (Test-Path -LiteralPath $c.Old) -and -not (Test-Path -LiteralPath $c.Folder) }
      Stop-WtPs7 -Run $run
    } finally { Stop-WtPs7 -Run $run; if ($null -ne $held) { $held.Dispose() } }
    Assert-Wt (-not (Test-Path -LiteralPath $c.Folder)) '7 MUST be missing after the cut, so nothing was shown'
    $r = Invoke-WtPs7 -Case $c -Shell $winPowerShell -Mode 'install'
    Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr.Trim())" '0|installed|' 'The run again'
    Assert-WtPs7Whole -Folder $c.Folder -Entries $entries -What '7'
    Assert-WtEqual (@($c.Server.Requests() | Where-Object { $_ -ceq $c.Path }).Count) 0 'Requests of the zip'
    Assert-WtPs7Clean -Case $c -Names '7,agentspace-old'
  }
  Test-WtCase 'PowerShell 7 (cut): A folder that is held for a moment, as a scanner holds a new file, is moved once it is let go' {
    $c = New-WtPs7Case
    $entries = Get-WtPs7Entries -Version $c.Version
    New-WtPs7Tree -Folder $c.Ready -Entries $entries
    New-WtPs7Installed -Folder $c.Folder -Version $ps7Old
    $run = $null; $held = $null
    try {
      $held = [IO.File]::Open((Join-Path $c.Ready 'empty.txt'), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
      $run = Start-WtPs7 -Case $c -Shell $winPowerShell -Mode 'install'
      # From here on the held folder is the next that it moves.
      Wait-WtPs7 -Run $run -What '7 moved away' -Until { (Test-Path -LiteralPath $c.Old) -and -not (Test-Path -LiteralPath $c.Folder) }
      Start-Sleep -Seconds 1
      Assert-Wt (-not $run.Process.HasExited) 'The run MUST wait for the folder it cannot move'
      $held.Dispose(); $held = $null
      $r = Complete-WtPs7 -Run $run
    } finally { Stop-WtPs7 -Run $run; if ($null -ne $held) { $held.Dispose() } }
    Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr.Trim())" '0|installed|' 'The run'
    Assert-WtPs7Whole -Folder $c.Folder -Entries $entries -What '7'
  }

  Test-WtCase 'PowerShell 7 (laptop) [D7-LAPTOP]: The next restart carries both profiles and changed settings, and another update can follow it' {
    $c = New-WtPs7Update -Value $ps7Foreign -Settings 'new defaults'
    try {
      $files = [ordered]@{ 'profile.ps1' = 'shared'; 'Microsoft.PowerShell_profile.ps1' = 'user'; 'powershell.config.json' = 'changed' }
      foreach ($name in $files.Keys) { Write-WtText -TestHome $testHome -Path (Join-Path $c.Folder $name) -Text $files[$name] }
      Write-WtText -TestHome $testHome -Path (Join-Path $c.Folder 'agentspace-powershell.config.json') -Text 'old defaults'
      New-WtPs7Installed -Folder $c.Old -Version $ps7Old
      $before = Get-WtSnapshot -Path $c.Folder
      $r = Invoke-WtPs7 -Case $c -Shell $script:WtPwsh -Mode 'laptop' -Sha256 $c.Sha -SessionKey $c.Key.Path
      Assert-WtEqual $r.ExitCode 0 (Format-WtRun $r)
      Assert-WtEqual $r.Said ('1 ' + $c.Notice) 'The staged update'
      Assert-WtEqual (Get-WtSnapshot -Path $c.Folder) $before 'The version in use'
      Assert-Wt (-not [IO.Directory]::Exists($c.Old)) 'The name of the old folder MUST be available before the restart'
      $value = Get-WtPs7Pending -Key $c.Key
      Assert-Wt ($value -ieq (($ps7Foreign + @(Get-WtPs7Pairs -Case $c)) -join '|')) 'The three pairs MUST follow the existing ones'
      Invoke-WtPs7Renames -Case $c -Value $value
      foreach ($name in $files.Keys) { Assert-WtEqual (Read-WtText -Path (Join-Path $c.Folder $name)) $files[$name] $name }
      Assert-WtEqual (Read-WtText -Path (Join-Path $c.Folder 'agentspace-powershell.config.json')) 'new defaults' 'The settings as shipped'
      Set-WtPs7Pending -Key $c.Key -Value $ps7Foreign
      $r = Invoke-WtPs7 -Case $c -Shell $script:WtPwsh -Mode 'laptop' -Sha256 $c.Sha -SessionKey $c.Key.Path
      Assert-WtEqual $r.ExitCode 0 (Format-WtRun $r)
      Assert-Wt (-not [IO.Directory]::Exists($c.Old)) 'The next invocation MUST clear the previous installation'
    } finally { Remove-WtPs7Key $c.Key }
  }
  Test-WtCase 'PowerShell 7 (laptop) [D7-BACKUP]: The previous profile survives if it changed after staging' {
    $c = New-WtPs7Update -Value $null
    try {
      Write-WtText -TestHome $testHome -Path (Join-Path $c.Old 'profile.ps1') -Text 'later change'
      $r = Invoke-WtPs7 -Case $c -Shell $script:WtPwsh -Mode 'laptop' -Sha256 $c.Sha -SessionKey $c.Key.Path
      Assert-WtEqual $r.ExitCode 0 (Format-WtRun $r)
      Assert-WtEqual $r.Said ('1 ' + $c.Notice) 'The staged update'
      $saved = [IO.Directory]::GetDirectories($c.Parent, 'agentspace-old-*')
      Assert-WtEqual $saved.Length 1 'Previous installations kept'
      Assert-WtEqual (Read-WtText -Path (Join-Path $saved[0] 'profile.ps1')) 'later change' 'The sole copy of the profile'
    } finally { Remove-WtPs7Key $c.Key }
  }
  Test-WtCase 'PowerShell 7 (laptop) [D7-REFUSE]: A broken active shell leaves the previous installation and the rename list intact' {
    $c = New-WtPs7Update -Value $ps7Foreign
    try {
      Write-WtBytes -TestHome $testHome -Path (Join-Path $c.Folder 'pwsh.exe') -Bytes (Get-WtPs7Program -Version $ps7Old -Broken)
      New-WtPs7Installed -Folder $c.Old -Version $ps7Old
      $before = Get-WtSnapshot -Path $c.Old
      $r = Invoke-WtPs7 -Case $c -Shell $script:WtPwsh -Mode 'laptop' -Sha256 $c.Sha -SessionKey $c.Key.Path
      Assert-WtEqual $r.ExitCode 1 'The broken installation'
      Assert-Wt ($r.Stderr.Contains('The current PowerShell 7 does not start')) 'The error MUST name the failed start'
      Assert-WtEqual (Get-WtSnapshot -Path $c.Old) $before 'The previous installation'
      Assert-WtEqual (Get-WtPs7Pending -Key $c.Key) ($ps7Foreign -join '|') 'The rename list'
    } finally { Remove-WtPs7Key $c.Key }
  }
  Test-WtCase 'PowerShell 7 (laptop) [D7-DEFAULTS]: Shipped settings stay with their release' {
    $c = New-WtPs7Update -Value $null -Settings 'new defaults'
    try {
      foreach ($name in 'powershell.config.json', 'agentspace-powershell.config.json') {
        Write-WtText -TestHome $testHome -Path (Join-Path $c.Folder $name) -Text 'old defaults'
      }
      $r = Invoke-WtPs7 -Case $c -Shell $script:WtPwsh -Mode 'laptop' -Sha256 $c.Sha -SessionKey $c.Key.Path
      Assert-WtEqual $r.ExitCode 0 (Format-WtRun $r)
      Assert-WtEqual (Read-WtText -Path (Join-Path $c.Ready 'powershell.config.json')) 'new defaults' 'The new settings'
    } finally { Remove-WtPs7Key $c.Key }
  }

  # --- A host that is there: Update-AgentspacePowerShell7, the last thing of -Only tools, run under PowerShell 7. ------
  Test-WtCase 'PowerShell 7 (update) (plants zp4-moved-in-use, zp5-no-third-pair): With another version in use in 7, the pin''s waits whole beside it, 7 and its program are untouched, the three pairs go after what was there, and a second run adds none' {
    $c = New-WtPs7Update -Value $ps7Foreign
    $holder = $null
    try {
      Write-WtText -TestHome $testHome -Path (Join-Path $c.Parent 'agentspace-7.6.99\pwsh.exe') -Text 'an earlier pin''s'
      Write-WtText -TestHome $testHome -Path (Join-Path $c.Parent '7-preview\x.txt') -Text 'another''s'
      $holder = Start-WtPs7Holder -Exe (Join-Path $c.Folder 'pwsh.exe') -Dir $c.Dir
      $before = Get-WtSnapshot -Path $c.Folder
      $want = ($ps7Foreign + @(Get-WtPs7Pairs -Case $c)) -join '|'
      foreach ($time in 'first', 'second') {
        $r = Invoke-WtPs7Update -Case $c
        Assert-WtEqual $r.Said ('1 ' + $c.Notice) "What the $time run returned"
        Assert-Wt ((Get-WtPs7Pending -Key $c.Key) -ieq $want) ("The value after the {0} run: {1}" -f $time, (Get-WtPs7Pending -Key $c.Key).Replace($c.Dir, '<case>'))
      }
      Assert-Wt (-not $holder.HasExited) 'The program that runs from 7 MUST still run'
      Assert-WtEqual (Get-WtSnapshot -Path $c.Folder) $before '7'
      Assert-WtPs7Whole -Folder $c.Ready -Entries $c.Entries -What 'The waiting folder'
      Assert-WtPs7Clean -Case $c -Names ('7,7-preview,agentspace-' + $c.Version)
      Assert-WtEqual (@($c.Server.Requests() | Where-Object { $_ -ceq $c.Path }).Count) 1 'Requests of the zip in the two runs'
    } finally { Stop-WtPs7Holder $holder; Remove-WtPs7Key $c.Key }
  }
  Test-WtCase 'PowerShell 7 (update) (plants zp4-moved-in-use, zp5-no-third-pair): What Windows does at its start with the pairs puts the new one in 7 and the old one in agentspace-old' {
    $c = New-WtPs7Update -Value $null
    try {
      $r = Invoke-WtPs7Update -Case $c
      Assert-WtEqual $r.Said ('1 ' + $c.Notice) 'What it returned'
      $value = Get-WtPs7Pending -Key $c.Key
      Assert-Wt ($value -ieq (@(Get-WtPs7Pairs -Case $c) -join '|')) ('The value, where there was none: {0}' -f $value.Replace($c.Dir, '<case>'))
      Invoke-WtPs7Renames -Case $c -Value $value
      Assert-WtPs7Whole -Folder $c.Folder -Entries $c.Entries -What '7'
      Assert-WtEqual ((Get-WtNames -Path $c.Old) -join ',') 'of-before.txt,pwsh.exe' 'agentspace-old'
      Assert-WtPs7Clean -Case $c -Names '7,agentspace-old'
    } finally { Remove-WtPs7Key $c.Key }
  }
  Test-WtCase 'PowerShell 7 (update) (plant zp5-no-third-pair): With the waiting folder gone before Windows starts, the old one is back in 7' {
    $c = New-WtPs7Update -Value $null
    try {
      [void](Invoke-WtPs7Update -Case $c)
      $before = Get-WtSnapshot -Path $c.Folder
      Assert-Wt (Test-Path -LiteralPath $c.Ready) 'The waiting folder MUST be there to be taken away, or nothing is shown'
      Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $testHome -Path $c.Ready) -Recurse -Force
      Invoke-WtPs7Renames -Case $c -Value (Get-WtPs7Pending -Key $c.Key)
      Assert-WtEqual (Get-WtSnapshot -Path $c.Folder) $before '7'
      Assert-WtPs7Clean -Case $c
    } finally { Remove-WtPs7Key $c.Key }
  }
  Test-WtCase 'PowerShell 7 (update): With the pin''s version in 7, nothing is said or written, and a waiting folder, a cut unpacking and an earlier pin''s are removed' {
    $c = New-WtPs7Update -Value $ps7Foreign
    try {
      New-WtPs7Installed -Folder $c.Folder -Version $c.Version
      foreach ($folder in $c.Ready, $c.Unpacking, (Join-Path $c.Parent 'agentspace-7.6.99')) { Write-WtText -TestHome $testHome -Path (Join-Path $folder 'x.txt') -Text 'x' }
      $before = Get-WtSnapshot -Path $c.Folder
      $r = Invoke-WtPs7Update -Case $c
      Assert-WtEqual $r.Said '1' 'What it returned: one empty text'
      Assert-WtEqual (Get-WtPs7Pending -Key $c.Key) ($ps7Foreign -join '|') 'The value'
      Assert-WtEqual (Get-WtSnapshot -Path $c.Folder) $before '7'
      Assert-WtPs7Clean -Case $c
      Assert-WtEqual (@($c.Server.Requests() | Where-Object { $_ -ceq $c.Path }).Count) 0 'Requests of the zip'
    } finally { Remove-WtPs7Key $c.Key }
  }
  Test-WtCase 'PowerShell 7 (update): A download that fails is a warning, never a failed install: 7 is untouched and no pair is written' {
    $c = New-WtPs7Update -Value $ps7Foreign
    try {
      Remove-WtFile -TestHome $testHome -Path (Join-Path $c.Release $c.Zip)
      $before = Get-WtSnapshot -Path $c.Folder
      $r = Invoke-WtPs7Update -Case $c
      Assert-WtPs7NotBrought -Case $c -Said $r.Said -Because ('{0} could not be downloaded from release v{1}, {2}: ' -f $c.Zip, $c.Version, $c.Url)
      Assert-WtEqual (Get-WtSnapshot -Path $c.Folder) $before '7'
      Assert-WtEqual (Get-WtPs7Pending -Key $c.Key) ($ps7Foreign -join '|') 'The value'
      Assert-WtPs7Clean -Case $c
    } finally { Remove-WtPs7Key $c.Key }
  }
  Test-WtCase 'PowerShell 7 (update) (plant zp1-no-digest): A zip with another SHA-256 is a warning that names it, and no pair is written' {
    $c = New-WtPs7Update -Value $null
    try {
      $r = Invoke-WtPs7Update -Case $c -Sha256 ('0' * 64)
      Assert-WtPs7NotBrought -Case $c -Said $r.Said -Because ('{0} from release v{1} has SHA-256 {2}, not the pinned {3}; ' -f $c.Zip, $c.Version, $c.Sha, ('0' * 64))
      Assert-WtEqual (Get-WtPs7Pending -Key $c.Key) '(none)' 'The value'
      Assert-WtPs7Clean -Case $c
    } finally { Remove-WtPs7Key $c.Key }
  }
  Test-WtCase 'PowerShell 7 (update): An earlier pin''s folder that cannot be removed is a warning too, and no pair is written' {
    $c = New-WtPs7Update -Value $null
    $holder = $null
    try {
      $earlier = Join-Path $c.Parent 'agentspace-7.6.99'
      New-WtPs7Installed -Folder $earlier -Version '7.6.99'
      $holder = Start-WtPs7Holder -Exe (Join-Path $earlier 'pwsh.exe') -Dir $c.Dir
      $before = Get-WtSnapshot -Path $c.Folder
      $r = Invoke-WtPs7Update -Case $c
      Assert-WtPs7NotBrought -Case $c -Said $r.Said
      Assert-WtEqual (Get-WtPs7Pending -Key $c.Key) '(none)' 'The value'
      Assert-WtEqual (Get-WtSnapshot -Path $c.Folder) $before '7'
      Assert-Wt (-not $holder.HasExited) 'The program in that folder MUST NOT be ended'
    } finally { Stop-WtPs7Holder $holder; Remove-WtPs7Key $c.Key }
  }

  Test-WtCase 'PowerShell 7 (update) (plant zp7-ready-removed-in-place): When the pin moves while an earlier version is queued, its pairs leave the list before its folder, and a folder that is held stays whole' {
    $c = New-WtPs7Update -Value $null
    $held = $null
    try {
      $earlier = Join-Path $c.Parent 'agentspace-7.6.99'
      $entries = Get-WtPs7Entries -Version '7.6.99'
      New-WtPs7Tree -Folder $earlier -Entries $entries
      Set-WtPs7Pending -Key $c.Key -Value ($ps7Foreign + @(Get-WtPs7Pairs -Case ([pscustomobject]@{ Folder = $c.Folder; Old = $c.Old; Ready = $earlier })))
      $before = Get-WtSnapshot -Path $c.Folder
      $held = [IO.File]::Open((Join-Path $earlier 'empty.txt'), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
      $r = Invoke-WtPs7Update -Case $c
      Assert-WtPs7NotBrought -Case $c -Said $r.Said
      Assert-WtEqual (Get-WtPs7Pending -Key $c.Key) ($ps7Foreign -join '|') 'The value: what others put there and nothing more'
      Assert-WtPs7Whole -Folder $earlier -Entries $entries -What 'The folder that is held'
      Assert-WtEqual (Get-WtSnapshot -Path $c.Folder) $before '7'
      $held.Dispose(); $held = $null
      $r = Invoke-WtPs7Update -Case $c
      Assert-WtEqual $r.Said ('1 ' + $c.Notice) 'What the run after it returned'
      $value = Get-WtPs7Pending -Key $c.Key
      Assert-Wt ($value -ieq (($ps7Foreign + @(Get-WtPs7Pairs -Case $c)) -join '|')) ('The value: {0}' -f $value.Replace($c.Dir, '<case>'))
      Invoke-WtPs7Renames -Case $c -Value $value
      Assert-WtPs7Whole -Folder $c.Folder -Entries $c.Entries -What '7 after the start'
    } finally { if ($null -ne $held) { $held.Dispose() }; Remove-WtPs7Key $c.Key }
  }
  Test-WtCase 'PowerShell 7 (update): When the pin goes back to the version in 7 while another waits, the pairs of that one leave the list, and the value goes when nothing else is in it' {
    foreach ($others in $ps7Foreign, @()) {
      $c = New-WtPs7Update -Value $null
      try {
        New-WtPs7Installed -Folder $c.Folder -Version $c.Version
        $waits = Join-Path $c.Parent 'agentspace-7.6.99'
        Write-WtText -TestHome $testHome -Path (Join-Path $waits 'pwsh.exe') -Text 'waits'
        Set-WtPs7Pending -Key $c.Key -Value (@($others) + @(Get-WtPs7Pairs -Case ([pscustomobject]@{ Folder = $c.Folder; Old = $c.Old; Ready = $waits })))
        $r = Invoke-WtPs7Update -Case $c
        Assert-WtEqual $r.Said '1' 'What it returned: one empty text'
        $want = if (@($others).Count -gt 0) { $ps7Foreign -join '|' } else { '(none)' }
        Assert-WtEqual (Get-WtPs7Pending -Key $c.Key) $want 'The value'
        Assert-WtPs7Clean -Case $c
      } finally { Remove-WtPs7Key $c.Key }
    }
  }
  Test-WtCase 'PowerShell 7 (update): A start that is cut after the first rename: with the list still there the next start ends it, and without it the next set-up does, fetching nothing' {
    foreach ($again in 'the list', 'a set-up') {
      $c = New-WtPs7Update -Value $null
      try {
        [void](Invoke-WtPs7Update -Case $c)
        $value = Get-WtPs7Pending -Key $c.Key
        Invoke-WtPs7Renames -Case $c -Value (@($value -split '\|')[0..1] -join '|')
        Assert-Wt (-not (Test-Path -LiteralPath $c.Folder) -and (Test-Path -LiteralPath $c.Old)) '7 MUST be gone after the first rename, or nothing is shown'
        if ($again -ceq 'the list') { Invoke-WtPs7Renames -Case $c -Value $value }
        else {
          $r = Invoke-WtPs7 -Case $c -Shell $winPowerShell -Mode 'install' -Sha256 $c.Sha
          Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr.Trim())" '0|installed|' 'The set-up'
        }
        Assert-WtPs7Whole -Folder $c.Folder -Entries $c.Entries -What ('7 after ' + $again)
        Assert-WtEqual (@($c.Server.Requests() | Where-Object { $_ -ceq $c.Path }).Count) 1 'Requests of the zip, the update''s alone'
      } finally { Remove-WtPs7Key $c.Key }
    }
  }
  Test-WtCase 'PowerShell 7 (update): A start at which 7 itself cannot be renamed leaves the old one in 7 as it was, and the new one waits' {
    $c = New-WtPs7Update -Value $null
    $held = $null
    try {
      [void](Invoke-WtPs7Update -Case $c)
      $before = Get-WtSnapshot -Path $c.Folder
      $held = [IO.File]::Open((Join-Path $c.Folder 'of-before.txt'), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
      Invoke-WtPs7Renames -Case $c -Value (Get-WtPs7Pending -Key $c.Key)
      $held.Dispose(); $held = $null
      Assert-WtEqual (Get-WtSnapshot -Path $c.Folder) $before '7'
      Assert-WtPs7Whole -Folder $c.Ready -Entries $c.Entries -What 'The waiting folder'
    } finally { if ($null -ne $held) { $held.Dispose() }; Remove-WtPs7Key $c.Key }
  }

  Test-WtCase 'PowerShell 7 (update) (plant zp10-list-read-once): What another program adds to the list while the new version is fetched is kept' {
    $c = New-WtPs7Update -Value $ps7Foreign
    $run = $null
    try {
      $c.Server.Hold()
      $c.Server.Mode = 'pause'
      $run = Start-WtPs7 -Case $c -Shell $script:WtPwsh -Mode 'update' -Sha256 $c.Sha -SessionKey $c.Key.Path
      Wait-WtPs7 -Run $run -What 'the download' -Until { $c.Server.Holding }
      $added = $ps7Foreign + @('\??\C:\agentspace-test-none\late.dll', '\??\C:\agentspace-test-none\new.dll')
      Set-WtPs7Pending -Key $c.Key -Value $added
      $c.Server.Mode = 'whole'
      $c.Server.Release()
      $r = Complete-WtPs7 -Run $run
      Assert-WtEqual $r.Said ('1 ' + $c.Notice) 'What it returned'
      $value = Get-WtPs7Pending -Key $c.Key
      Assert-Wt ($value -ieq (($added + @(Get-WtPs7Pairs -Case $c)) -join '|')) ('The value: {0}' -f $value.Replace($c.Dir, '<case>'))
    } finally { $c.Server.Mode = 'whole'; $c.Server.Release(); Stop-WtPs7 -Run $run; Remove-WtPs7Key $c.Key }
  }
  Test-WtCase 'PowerShell 7 (update): While the folder of before is still there, nothing is fetched or written, and the warning says why' {
    $c = New-WtPs7Update -Value $ps7Foreign
    try {
      Write-WtText -TestHome $testHome -Path (Join-Path $c.Old 'profile.ps1') -Text 'not taken over yet'
      $r = Invoke-WtPs7Update -Case $c
      Assert-WtPs7NotBrought -Case $c -Said $r.Said -Because ($c.Old + ' is still there')
      Assert-WtEqual (Get-WtPs7Pending -Key $c.Key) ($ps7Foreign -join '|') 'The value'
      Assert-WtEqual (@($c.Server.Requests() | Where-Object { $_ -ceq $c.Path }).Count) 0 'Requests of the zip'
      Assert-WtPs7Clean -Case $c -Names '7,agentspace-old'
    } finally { Remove-WtPs7Key $c.Key }
  }

  # What somebody wrote into the folder of before itself. A row is a file, its text there, in 7 before and in 7 after,
  # each $null when it is not there.
  $msi = "{`r`n  `"Microsoft.PowerShell:ExecutionPolicy`": `"RemoteSigned`",`r`n  `"WindowsPowerShellCompatibilityModuleDenyList`": [`r`n    `"PSScheduledJob`",`r`n    `"BestPractices`",`r`n    `"UpdateServices`"`r`n  ]`r`n}`r`n"
  $settings = 'powershell.config.json'
  $own = 'agentspace-powershell.config.json'
  $took = 'Tools: {0} of the PowerShell 7 of before was taken over'
  $differ = 'Tools: The new PowerShell 7 comes with other settings than the one of before, and those that somebody changed on this host take their place'
  foreach ($row in @(
      @('(plant zp8-changes-lost): Both profiles and changed settings are taken over, and the log says when the new version''s own settings are others too', @(@('profile.ps1', 'one', $null, 'one'), @('Microsoft.PowerShell_profile.ps1', 'two', $null, 'two'), @($settings, 'changed', 'new', 'changed'), @($own, 'old', 'new', 'new')), @(($took -f 'profile.ps1'), ($took -f 'Microsoft.PowerShell_profile.ps1'), $differ, ($took -f $settings))),
      @('(plant zp8-changes-lost): Changed settings of the MSI''s version are taken over, with no word of others when the new version''s are the same', @(@($settings, 'changed', $msi, 'changed'), @($own, $null, $msi, $msi)), @(($took -f $settings))),
      @('(plant zp9-own-settings-kept): Settings as that version came with them stay behind, by its own copy', @(@($settings, 'old', 'new', 'new'), @($own, 'old', 'new', 'new')), @()),
      @('(plant zp9-own-settings-kept): Settings as the MSI''s version came with them stay behind, by their hash', @(@($settings, $msi, 'new', 'new'), @($own, $null, 'new', 'new')), @()),
      @('(no plant): A profile that is in the new one already stays as it is there', @(, @('profile.ps1', 'one', 'newer', 'newer')), @()))) {
    Test-WtCase "PowerShell 7 (changes) $($row[0])" {
      $dir = New-WtCase -TestHome $testHome
      $folder = Join-Path $dir 'pf\PowerShell\7'
      $old = Join-Path $dir 'pf\PowerShell\agentspace-old'
      foreach ($place in $folder, $old) { Write-WtText -TestHome $testHome -Path (Join-Path $place 'pwsh.exe') -Text 'x' }
      # A module that somebody cloned there has read-only files.
      Write-WtText -TestHome $testHome -Path (Join-Path $old 'Modules\cloned\object') -Text 'x'
      (Get-Item -LiteralPath (Join-Path $old 'Modules\cloned\object')).IsReadOnly = $true
      foreach ($file in $row[1]) {
        if ($null -ne $file[1]) { Write-WtText -TestHome $testHome -Path (Join-Path $old $file[0]) -Text $file[1] }
        if ($null -ne $file[2]) { Write-WtText -TestHome $testHome -Path (Join-Path $folder $file[0]) -Text $file[2] }
      }
      $r = Invoke-WtPs7Tools -Mode 'old' -Folder $folder
      Assert-WtEqual "$($r.ExitCode)|$($r.Stderr)" '0|' 'The run'
      Assert-WtEqual $r.Said ((@($row[2]) + 'Tools: the PowerShell 7 of before was removed') -join "`n") 'Its log'
      foreach ($file in $row[1]) {
        $path = Join-Path $folder $file[0]
        if ($null -eq $file[3]) { Assert-Wt (-not (Test-Path -LiteralPath $path)) ('Not in 7: ' + $file[0]) } else { Assert-WtEqual (Read-WtText -Path $path) $file[3] ('In 7: ' + $file[0]) }
      }
      Assert-WtEqual ((Get-WtNames -Path (Join-Path $dir 'pf\PowerShell')) -join ',') '7' 'What PowerShell''s folder holds'
      Assert-WtEqual (@(Get-WtNames -Path $folder | Where-Object { $_ -like '*agentspace-new' }).Count) 0 'Copies that were not finished'
    }
  }
  Test-WtCase 'PowerShell 7 (changes) (no plant): A version from the zip keeps its settings as they came beside them, byte for byte' {
    $c = New-WtPs7Update -Value $null -Settings 'new'
    try {
      $r = Invoke-WtPs7Update -Case $c
      Assert-WtEqual $r.Said ('1 ' + $c.Notice) 'What it returned'
      foreach ($name in $settings, $own) { Assert-WtEqual (Read-WtText -Path (Join-Path $c.Ready $name)) 'new' $name }
    } finally { Remove-WtPs7Key $c.Key }
  }
  Test-WtCase 'PowerShell 7 (update): Where the last file to delete has lost its empty second string, it gets it back, so that the three pairs are read as pairs' {
    $c = New-WtPs7Update -Value $ps7Foreign[0..($ps7Foreign.Count - 2)]
    try {
      $r = Invoke-WtPs7Update -Case $c
      Assert-WtEqual $r.Said ('1 ' + $c.Notice) 'What it returned'
      Assert-Wt ((Get-WtPs7Pending -Key $c.Key) -ieq (($ps7Foreign + @(Get-WtPs7Pairs -Case $c)) -join '|')) ('The value: {0}' -f (Get-WtPs7Pending -Key $c.Key).Replace($c.Dir, '<case>'))
    } finally { Remove-WtPs7Key $c.Key }
  }

  # --- What the next start's agentspace-tools.ps1 takes away: the folder of before and the MSI's record. --------------
  Test-WtCase 'PowerShell 7 (tools): agentspace-old is removed once 7\pwsh.exe is there, with one log line, and stays while it is missing' {
    $dir = New-WtCase -TestHome $testHome
    $folder = Join-Path $dir 'pf\PowerShell\7'
    $old = Join-Path $dir 'pf\PowerShell\agentspace-old'
    Write-WtText -TestHome $testHome -Path (Join-Path $old 'Modules\a.txt') -Text 'a'
    Write-WtText -TestHome $testHome -Path (Join-Path $folder 'other.txt') -Text 'x'
    $r = Invoke-WtPs7Tools -Mode 'old' -Folder $folder
    Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr)" '0||' 'With no pwsh.exe in 7'
    Assert-Wt (Test-Path -LiteralPath (Join-Path $old 'Modules\a.txt')) 'agentspace-old MUST stay while 7\pwsh.exe is missing'
    Write-WtText -TestHome $testHome -Path (Join-Path $folder 'pwsh.exe') -Text 'there'
    $r = Invoke-WtPs7Tools -Mode 'old' -Folder $folder
    Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr)" '0|Tools: the PowerShell 7 of before was removed|' 'With pwsh.exe in 7'
    Assert-WtEqual ((Get-WtNames -Path (Join-Path $dir 'pf\PowerShell')) -join ',') '7' 'What PowerShell''s folder holds'
    $r = Invoke-WtPs7Tools -Mode 'old' -Folder $folder
    Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr)" '0||' 'With no agentspace-old'
  }
  Test-WtCase 'PowerShell 7 (MSI record) (plant zp6-no-shared-counts): Each file of the MSI''s under 7 has a count of 2 or more as msiexec runs, the counts that were there are as before after it, the ones set are gone, and the PATH entry stays in its place without its backslash' {
    $m = New-WtPs7Msi
    try {
      $r = Invoke-WtPs7Msi -Msi $m
      Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr)" "0|Tools: the record of the MSI of PowerShell $ps7Old was taken away|" 'The run'
      Assert-WtEqual ((Get-WtPs7MsiCalls -Msi $m) -join ' | ') ('/x ' + $m.Product + ' /quiet /norestart MSIRESTARTMANAGERCONTROL=Disable') 'msiexec''s runs and arguments'
      $atRun = @{}
      foreach ($line in ((Get-WtPs7CountsAtRun -Msi $m) -split "`n")) { $at = $line.LastIndexOf('='); $atRun[$line.Substring(0, $at)] = [int]$line.Substring($at + 1) }
      foreach ($file in 'pwsh.exe', 'Modules\x.psd1') { Assert-WtEqual $atRun[(Join-Path $m.Folder $file)] 2 ('The count as msiexec ran, where there was none: ' + $file) }
      foreach ($file in 'shared.dll', 'counted-once.dll') { Assert-Wt ($atRun[(Join-Path $m.Folder $file)] -ge 2) ('The count as msiexec ran, where there was one: {0} is {1}' -f $file, $atRun[(Join-Path $m.Folder $file)]) }
      Assert-WtEqual $atRun['C:\agentspace-test-none\k.dll'] 1 'Another program''s count'
      Assert-WtEqual $atRun.Count 5 'The counts as msiexec ran: none for the folder''s own component, a file outside 7, another product''s or one beside 7'
      Assert-WtEqual (Get-WtPs7Values -Sub $m.Shared) $m.SharedBefore 'The counts after'
      Assert-WtEqual (Get-WtPs7Path -Msi $m) ('ExpandString ' + $m.PathAfter) 'The machine PATH after'
      $atRun = Read-WtText -Path (Join-Path $m.Bin 'path-at-run.txt')
      Assert-Wt ($atRun.Contains($m.PathAfter)) 'The PATH entry MUST be changed before msiexec runs'
    } finally { Remove-WtPs7Key $m.Key }
  }
  Test-WtCase 'PowerShell 7 (MSI record) (plant zp6-no-shared-counts): When msiexec fails, the counts that were set are taken away all the same, and the one that was there stays' {
    $m = New-WtPs7Msi -Codes 1603
    try {
      $r = Invoke-WtPs7Msi -Msi $m
      Assert-WtEqual $r.ExitCode 1 'Exit code'
      Assert-WtEqual $r.Said '' 'No line says that the record was taken away'
      Assert-WtEqual @(Get-WtPs7MsiCalls -Msi $m).Count 1 'msiexec''s runs'
      Assert-Wt ((Get-WtPs7CountsAtRun -Msi $m).Contains((Join-Path $m.Folder 'pwsh.exe') + '=2')) 'pwsh.exe''s count as msiexec ran'
      Assert-WtEqual (Get-WtPs7Values -Sub $m.Shared) $m.SharedBefore 'The counts after'
    } finally { Remove-WtPs7Key $m.Key }
  }
  Test-WtCase 'PowerShell 7 (MSI record): An msiexec that finds another at work, 1618, is run again' {
    $m = New-WtPs7Msi -Codes 1618, 0
    try {
      $r = Invoke-WtPs7Msi -Msi $m
      Assert-WtEqual "$($r.ExitCode)|$($r.Stderr)" '0|' 'The run'
      Assert-WtEqual @(Get-WtPs7MsiCalls -Msi $m).Count 2 'msiexec''s runs'
      Assert-WtEqual (Get-WtPs7Values -Sub $m.Shared) $m.SharedBefore 'The counts after'
    } finally { Remove-WtPs7Key $m.Key }
  }
  Test-WtCase 'PowerShell 7 (MSI record): msiexec never runs, and the PATH and the counts stay, when the record is of the version in 7, of another folder, with no product code in braces, or there is none' {
    $pin = Get-WtPinConstant -Ast (Get-WtScriptAst -Name 'powershell-7.ps1') -Name 'powershell-7.ps1' -Variable 'PowerShell7Version'
    foreach ($row in @(
        @('the version in 7', @{ SemanticVersion = $pin }),
        @('another folder', @{ InstallLocation = 'C:\agentspace-test-none\PowerShell\7\' }),
        @('a product code with no braces', @{ ProductCode = '1A2B3C4D-5E6F-7081-92A3-B4C5D6E7F809' }),
        @('a product code that is none', @{ ProductCode = '{PowerShell}' }),
        @('no record', $null))) {
      $m = if ($null -eq $row[1]) { New-WtPs7Msi -NoRecord } else { New-WtPs7Msi -Change $row[1] }
      try {
        $r = Invoke-WtPs7Msi -Msi $m
        Assert-WtEqual "$($r.ExitCode)|$($r.Said)|$($r.Stderr)" '0||' ('With ' + $row[0])
        Assert-WtEqual @(Get-WtPs7MsiCalls -Msi $m).Count 0 ('msiexec''s runs with ' + $row[0])
        Assert-WtEqual (Get-WtPs7Path -Msi $m) ('ExpandString ' + $m.PathBefore) ('The PATH with ' + $row[0])
        Assert-WtEqual (Get-WtPs7Values -Sub $m.Shared) $m.SharedBefore ('The counts with ' + $row[0])
      } finally { Remove-WtPs7Key $m.Key }
    }
  }
  Test-WtCase 'PowerShell 7 (MSI record): With no component of the MSI''s found, msiexec never runs and no count is set' {
    $m = New-WtPs7Msi -NoComponents
    try {
      $r = Invoke-WtPs7Msi -Msi $m
      Assert-WtEqual $r.Said '' 'No line says that the record was taken away'
      Assert-WtEqual @(Get-WtPs7MsiCalls -Msi $m).Count 0 'msiexec''s runs'
      Assert-WtEqual (Get-WtPs7Values -Sub $m.Shared) $m.SharedBefore 'The counts'
    } finally { Remove-WtPs7Key $m.Key }
  }
  Test-WtCase 'PowerShell 7 (tools text): agentspace-tools.ps1 calls both removals once, each in its own try, before its Tools: line' {
    $ast = Get-WtScriptAst -Name 'agentspace-tools.ps1'
    $line = @($ast.EndBlock.Statements | Where-Object { $_.Extent.Text.Contains("('Tools: ' + (`$versions") })
    Assert-WtEqual $line.Count 1 'The Tools: line with the versions'
    foreach ($f in 'Remove-AgentspaceOldPowerShell7', 'Remove-AgentspacePowerShell7Msi') {
      $call = Get-WtPinCall -Ast $ast -Name 'agentspace-tools.ps1' -Function $f
      Assert-Wt ($call.Extent.StartOffset -lt $line[0].Extent.StartOffset) ($f + ' MUST run before the Tools: line')
      $try = $call.Parent
      while ($null -ne $try -and -not ($try -is [System.Management.Automation.Language.TryStatementAst])) { $try = $try.Parent }
      Assert-Wt ($null -ne $try -and @($try.CatchClauses).Count -ge 1 -and @($try.Body.Statements).Count -eq 1) ($f + ' MUST be alone in a try, so that its failure stops nothing')
    }
  }

  # --- The CloudWatch agent's pinned install, step 10 (E1.0-T00-S03, #0287; D120, D121) ------------------------------------
  # From the parse tree: the three constants, the one call and its try, and the paths and programs by their full
  # names. Then the functions, taken from the parse tree alone and run in PowerShell 7 against stand-ins
  # (Get-WtCwRun above), never the script and never the real msiexec, ctl or service. Option A of the pins (D121): no
  # seam; the third exception to conformance.md's rule that a test runs a script only as a subprocess.
  Test-WtCase 'CloudWatch (pin) [W-PIN]: install.ps1''s version, MSI SHA-256 and base equal operator.md''s table row for the Windows MSI, each shaped as pinned' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $v = @($cwNames | ForEach-Object { Get-WtPinConstant -Ast $ast -Name 'install.ps1' -Variable $_ })
    Assert-Wt ($v[0] -cmatch '^1\.[0-9]+\.[0-9]+b[0-9]+$') ('$CloudWatchAgentVersion MUST be the agent''s version, as 1.300075.0b2061: {0}' -f $v[0])
    Assert-Wt ($v[1] -cmatch '^[0-9a-f]{64}$') ('$CloudWatchAgentMsiSha256 MUST be 64 lower-case hex digits: {0}' -f $v[1])
    Assert-WtEqual $v[2] 'https://amazoncloudwatch-agent.s3.amazonaws.com' '$CloudWatchAgentBase'
    $spec = Get-WtSpecPin
    Assert-WtEqual $v[0] $spec.Version 'The version, against operator.md''s'
    Assert-WtEqual $v[1] $spec.Sha256 'The MSI''s SHA-256, against operator.md''s table'
    Assert-WtEqual ($v[2] + '/windows/amd64/' + $v[0] + '/amazon-cloudwatch-agent.msi') $spec.Url 'The MSI''s URL, built from the constants, against operator.md''s table'
  }
  Test-WtCase 'CloudWatch (pin) [control]: the shapes refuse a planted wrong version and a planted wrong hash' {
    foreach ($bad in @('1.300075.0', '1.300075.0b', '2.300075.0b2061', 'v1.300075.0b2061', '1.300075.0b2061-1', 'latest', '')) {
      Assert-Wt ($bad -cnotmatch '^1\.[0-9]+\.[0-9]+b[0-9]+$') ("The version shape accepts '{0}'" -f $bad)
    }
    $good = '139a79214b89449a80bc1f1574b04cd9f44436c33266e649720c7e928c494e24'
    foreach ($bad in @($good.Substring(1), ($good + '0'), $good.ToUpperInvariant(), ($good.Substring(0, 63) + 'g'), '')) {
      Assert-Wt ($bad -cnotmatch '^[0-9a-f]{64}$') ("The hash shape accepts '{0}'" -f $bad)
    }
    Assert-Wt ($good -cmatch '^[0-9a-f]{64}$') 'The hash shape MUST accept a real hash'
    Assert-Wt ('1.300075.0b2061' -cmatch '^1\.[0-9]+\.[0-9]+b[0-9]+$') 'The version shape MUST accept the pinned version'
  }
  Test-WtCase 'CloudWatch (pin) [control]: install.ps1 holds the programs, files and service by their full names, each assigned once' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $want = [ordered]@{
      cloudWatchMsiexec = 'C:\Windows\System32\msiexec.exe'
      cloudWatchCtl = 'C:\Program Files\Amazon\AmazonCloudWatchAgent\amazon-cloudwatch-agent-ctl.ps1'
      cloudWatchVersionFile = 'C:\Program Files\Amazon\AmazonCloudWatchAgent\CWAGENT_VERSION'
      cloudWatchService = 'AmazonCloudWatchAgent'
      cloudWatchRecord = 'C:\ProgramData\agentspace\cloudwatch-agent.json'
      pwsh7Path = 'C:\Program Files\PowerShell\7\pwsh.exe'
    }
    foreach ($k in $want.Keys) { Assert-WtEqual (Get-WtPinConstant -Ast $ast -Name 'install.ps1' -Variable $k) $want[$k] ('install.ps1''s ${0}' -f $k) }
  }
  Test-WtCase 'CloudWatch (pin) [W-OWNPATH]: Install-AgentspaceCloudWatchAgent names no URL, program, path or service of its own, so the run cases reach only their stand-ins' {
    $ft = Get-WtFunctionText -Ast (Get-WtScriptAst -Name 'install.ps1') -Name 'install.ps1' -Function $cwFunction
    Assert-Wt (-not ($ft -match '(?i)https?:')) 'The function MUST take the base URL as a parameter and hold no URL of its own'
    Assert-Wt (-not ($ft -match '(?i)msiexec\.exe')) 'The function MUST take msiexec''s path as a parameter'
    Assert-Wt (-not ($ft -match '(?i)powershell\.exe|pwsh\.exe')) 'The function MUST take the ctl runner''s path as a parameter'
    Assert-Wt (-not ($ft -match '(?i)Program Files|ProgramData|System32|amazon-cloudwatch-agent-ctl\.ps1|\\CWAGENT_VERSION')) 'The function MUST take every path as a parameter'
    Assert-Wt (-not ($ft -match '(?i)AmazonCloudWatchAgent')) 'The function MUST take the service''s name as a parameter'
    Assert-Wt (-not ($ft -match '(?i)latest')) 'The function MUST NOT name a latest path'
  }
  Test-WtCase 'CloudWatch (call) [W-CALLARGS]: install.ps1 calls the step once, by its exact 12 arguments: its constants, the paths it holds, the ctl''s limit and the service''s wait' {
    $call = Get-WtCwCall -Ast (Get-WtScriptAst -Name 'install.ps1')
    Assert-WtEqual ((@($call.CommandElements | Select-Object -Skip 1) | ForEach-Object { $_.Extent.Text }) -join ' ') $cwCallArgs 'install.ps1''s call'
  }
  Test-WtCase 'CloudWatch (call) [W-PLACE]: the step''s one call is in Invoke-AgentspaceCloudWatchStep, which -Only cloudwatch runs and then ends, no other part runs, and which waits for nothing of -Only host''s; -Only host starts the patch run before step 9''s SSH step' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $holder = (Get-WtCwCall -Ast $ast).Parent
    while ($null -ne $holder -and -not ($holder -is [System.Management.Automation.Language.FunctionDefinitionAst])) { $holder = $holder.Parent }
    Assert-Wt ($null -ne $holder -and $holder.Name -ceq 'Invoke-AgentspaceCloudWatchStep') 'The call MUST be in Invoke-AgentspaceCloudWatchStep'
    $top = @($ast.EndBlock.Statements | ForEach-Object { Format-WtPinText $_ })
    $patch = @(0..($top.Count - 1) | Where-Object { $top[$_].Contains("Start-ScheduledTask -TaskPath `$taskPath -TaskName 'agentspace-patch'") })
    $ssh = [Array]::IndexOf($top, 'Install-AgentspaceSshdConfig $hostSshdConfig ''''')
    $step = [Array]::IndexOf($top, 'if ($only -eq ''cloudwatch'') { Invoke-AgentspaceCloudWatchStep exit 0 }')
    $ca = [Array]::IndexOf($top, 'Test-AgentspaceCaFile $caSource')
    $runs = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq 'Invoke-AgentspaceCloudWatchStep' }, $true))
    Assert-Wt ($runs.Count -eq 1 -and $step -ge 0) ('Step 10 MUST run in -Only cloudwatch alone, which ends there: {0} calls, statement {1}' -f $runs.Count, $step)
    Assert-Wt ($step -lt $ca) ('Step 10 MUST come before step 2, the first of -Only host: statements {0} and {1}' -f $step, $ca)
    Assert-Wt ($patch.Count -eq 1 -and $ssh -ge 0 -and $ca -lt $patch[0] -and $patch[0] -lt $ssh) ('The patch run and the SSH step MUST come in that order: statements {0} and {1}' -f ($patch -join ','), $ssh)
  }
  Test-WtCase 'CloudWatch (call) [W-NOTIMEOUT, W-NOSTALL] The MSI download bounds the connection at 600 seconds and each stall at 60' {
    Assert-WtEqual ((Get-WtCwDownloadProblems -Text (Read-WtScriptText 'install.ps1')) -join ' | ') '' 'The problems of the download'
  }
  Test-WtCase 'CloudWatch (call) [control] The download check refuses missing or changed limits, an override, an unsplatted call and a second call' {
    $real = Read-WtScriptText 'install.ps1'
    Assert-WtEqual (@(Get-WtCwDownloadProblems -Text $real).Count) 0 'The problems of the real script'
    $call = 'Invoke-WebRequest @download'
    $plants = [ordered]@{
      'No connection limit' = $real.Replace($cwDownload, $cwDownload.Replace('; TimeoutSec = 600', ''))
      'Longer connection limit' = $real.Replace($cwDownload, $cwDownload.Replace('600', '6000'))
      'No stall limit' = $real.Replace($cwDownload, $cwDownload.Replace('; OperationTimeoutSeconds = 60', ''))
      'Shorter stall limit' = $real.Replace($cwDownload, $cwDownload.Replace('Seconds = 60', 'Seconds = 30'))
      'Override' = $real.Replace($call, '$download.OperationTimeoutSeconds = 0; ' + $call)
      'Unsplatted' = $real.Replace($call, 'Invoke-WebRequest -Uri $msiUrl -OutFile $msiPath')
      'Second call' = $real.Replace($call, $call + '; ' + $call)
    }
    foreach ($k in $plants.Keys) {
      Assert-Wt ($plants[$k] -cne $real) ("The plant '{0}' MUST change the text" -f $k)
      Assert-Wt (@(Get-WtCwDownloadProblems -Text $plants[$k]).Count -ge 1) ("The check MUST refuse the plant '{0}'" -f $k)
    }
  }
  Test-WtCase 'CloudWatch (run) [W-NOSTALL] A stalled download warns once, removes the partial MSI and installs nothing' {
    $c = Get-WtCwRun -State @{ Stall = $true }
    Assert-WtCwEnded -Run $c
    Assert-WtCwNoInstalledLine -Run $c
    $lines = @(Get-WtLines -Text $c.Result.Stderr)
    Assert-WtEqual $lines.Count 1 'The number of warnings'
    Assert-Wt ($lines[0].Contains($c.Url + ' could not be downloaded (')) 'The warning MUST name the failed download'
    Assert-WtEqual @(Get-WtCwCalls -Run $c).Count 0 'The calls of msiexec, the ctl and Set-Service'
    Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $c.Tmp $c.MsiName))) 'The partial MSI MUST be removed'
    Assert-Wt (-not (Test-Path -LiteralPath $c.Record)) 'The step MUST write no record'
  }
  Test-WtCase 'CloudWatch (call) [W-CTLSECS]: the ctl''s limit is one integer, 120, assigned once at the top level of install.ps1' {
    Assert-WtEqual (Get-WtCwCtlLimit -Ast (Get-WtScriptAst -Name 'install.ps1')) 120 'install.ps1''s $cloudWatchCtlLimitSeconds'
  }
  Test-WtCase 'CloudWatch (call) [W-WAITSECS]: the service''s wait is one integer, 30, assigned once at the top level of install.ps1' {
    Assert-WtEqual (Get-WtCwServiceWait -Ast (Get-WtScriptAst -Name 'install.ps1')) 30 'install.ps1''s $cloudWatchServiceWaitSeconds'
  }
  Test-WtCase 'CloudWatch (call) [W-NOWAIT] [W-WAITFOREVER]: the step waits for the service once, by exactly $service.WaitForStatus(''Running'', [TimeSpan]::FromSeconds($ServiceWaitSeconds))' {
    $waits = @(Get-WtCwWaitCalls -Ast (Get-WtScriptAst -Name 'install.ps1'))
    Assert-WtEqual ($waits -join ' | ') '$service.WaitForStatus(''Running'', [TimeSpan]::FromSeconds($ServiceWaitSeconds))' 'The step''s waits for the service'
  }
  Test-WtCase 'CloudWatch (call) [W-CTLWAIT]: the ctl is run by Invoke-AgentspaceProgramLimited, once, by its exact call, with the limit' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $calls = @(Get-WtCwStepCalls -Ast $ast -Command 'Invoke-AgentspaceProgramLimited')
    Assert-WtEqual $calls.Count 1 'The step''s calls of Invoke-AgentspaceProgramLimited'
    Assert-WtEqual $calls[0] 'Invoke-AgentspaceProgramLimited $PowerShellPath @(''-NoProfile'', ''-NonInteractive'', ''-ExecutionPolicy'', ''Bypass'', ''-File'', $CtlPath, ''-a'', ''fetch-config'', ''-m'', ''ec2'', ''-s'', ''-c'', (''file:'' + $ConfigSource)) $CtlLimitSeconds' 'The ctl''s call'
  }
  Test-WtCase 'CloudWatch (call) [W-MSILIMIT]: msiexec is run by Invoke-AgentspaceMsiexec, once, by its exact call, and the wait for each msiexec has no limit and no kill' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    Assert-WtEqual @(Get-WtCwStepCalls -Ast $ast -Command 'Invoke-AgentspaceProgram').Count 0 'The step''s own calls of Invoke-AgentspaceProgram'
    $calls = @(Get-WtCwStepCalls -Ast $ast -Command 'Invoke-AgentspaceMsiexec')
    Assert-WtEqual $calls.Count 1 'The step''s calls of Invoke-AgentspaceMsiexec'
    Assert-WtEqual $calls[0] 'Invoke-AgentspaceMsiexec $MsiexecPath @(''/i'', $msiPath, ''/qn'', ''/norestart'')' 'msiexec''s call'
    $again = Get-WtFunctionText -Ast $ast -Name 'install.ps1' -Function 'Invoke-AgentspaceMsiexec'
    Assert-Wt ($again.Contains('Invoke-AgentspaceProgram $MsiexecPath $ArgumentList')) 'Invoke-AgentspaceMsiexec MUST run msiexec by Invoke-AgentspaceProgram'
    Assert-Wt (-not ($again -match '(?i)kill|taskkill|Stop-Process')) 'Invoke-AgentspaceMsiexec MUST NOT stop msiexec'
    $wait = Get-WtFunctionText -Ast $ast -Name 'install.ps1' -Function 'Invoke-AgentspaceProgram'
    Assert-WtEqual ([regex]::Matches($wait, 'WaitForExit').Count) 1 'The waits in Invoke-AgentspaceProgram'
    Assert-Wt ($wait.Contains('$process.WaitForExit()')) 'Invoke-AgentspaceProgram MUST wait with no limit: $process.WaitForExit()'
    Assert-Wt (-not ($wait -match '(?i)kill|taskkill|Stop-Process')) 'Invoke-AgentspaceProgram MUST NOT stop the program it waits for'
  }
  # How a program past its limit is ended (D121; #0612, #0634), from the parse trees: Get-WtLimitProblems. The cases that run
  # the function are the [W-LIMIT-RUN...] ones below.
  Test-WtCase 'CloudWatch (limit) [W-LIMIT-TASKKILL] [W-LIMIT-RESUME] [W-LIMIT-SUSPEND] [W-LIMIT-END] [W-LIMIT-CLOSE] [W-LIMIT-TWICE]: Invoke-AgentspaceProgramLimited starts its program suspended, puts it in a job before it resumes it, ends the job past the limit, sets no limit on the job, starts no program again that has run, and nothing in install.ps1 ends a process by its number' {
    Assert-WtEqual ((Get-WtLimitProblems -Text (Read-WtScriptText 'install.ps1')) -join ' | ') '' 'The problems of install.ps1'
  }
  # The plants, made in the test on copies of install.ps1's text, each refused by the words of its own reason.
  Test-WtCase 'CloudWatch (limit) [control]: the check refuses each planted text for its own reason: taskkill in its old form, by full path, bare, quoted; Stop-Process and its alias; a Kill or a Terminate by number, in PowerShell and in the C#; the resume before the job; no suspended start; a job never ended; kill-on-close; a second start after the program has run; and a wait with no limit' {
    $real = (Read-WtScriptText 'install.ps1').Replace("`r`n", "`n")
    Assert-WtEqual ((Get-WtLimitProblems -Text $real) -join ' | ') '' 'The problems of the real script, the plants'' base'
    $suspended = 'true, CreateSuspended, IntPtr.Zero'
    $flag = 'const uint CreateSuspended = 0x4;'
    $assign = '            if (!AssignProcessToJobObject(running.job, running.process)) throw new Win32Exception();' + "`n"
    $resume = '            if (ResumeThread(program.Thread) == uint.MaxValue) throw new Win32Exception();' + "`n"
    $end = 'if (!TerminateJobObject(job, 1)) {'
    $import = '    [DllImport("kernel32.dll", SetLastError = true)] static extern uint ResumeThread(IntPtr thread);' + "`n"
    $start = '        $program = [AgentspaceLimitedProgram]::Start(''"'' + $FilePath + ''" '' + $arguments)' + "`n"
    $limited = 'if ($process.WaitForExit($LimitSeconds * 1000)) { return $process.ExitCode }'
    $kill = 'try { $process.Kill() } catch { }'
    foreach ($part in @($suspended, $flag, $assign, $resume, $end, $import, $start, $limited, $kill)) { Assert-WtEqual ([regex]::Matches($real, [regex]::Escape($part)).Count) 1 ('The text in install.ps1: ' + $part.Trim()) }
    $old = '$taskkill = Join-Path ([Environment]::GetFolderPath(''System'')) ''taskkill.exe''; try { & $taskkill /T /F /PID $process.Id 2>$null | Out-Null } catch { }'
    $plants = [ordered]@{
      'W-LIMIT-TASKKILL, the old form' = @($real.Replace($kill, $old), 'name taskkill, and it is named 3 times')
      'W-LIMIT-TASKPATH, by its full path' = @(($real + "`nC:\Windows\System32\taskkill.exe /F /PID 4242`n"), 'name taskkill')
      'W-LIMIT-TASKBARE, bare' = @(($real + "`ntaskkill /F /IM msiexec.exe`n"), 'name taskkill')
      'W-LIMIT-TASKQUOTED, quoted' = @(($real + "`n& 'taskkill' /F /PID 4242`n"), 'name taskkill')
      'W-LIMIT-STOPPROC, Stop-Process -Id' = @(($real + "`nStop-Process -Id 4242 -Force`n"), 'name Stop-Process')
      'W-LIMIT-ALIAS, its alias' = @(($real + "`nspps 4242`n"), 'an alias of Stop-Process, and spps is run')
      'W-LIMIT-NUMBER, a Kill by number' = @(($real + "`n[Diagnostics.Process]::GetProcessById(4242).Kill()`n"), 'name GetProcessById')
      'W-LIMIT-GETPROC, Get-Process -Id and its Kill' = @(($real + "`n(Get-Process -Id 4242).Kill()`n"), 'called are: $process.Kill(), $process.Kill(), (Get-Process -Id 4242).Kill()')
      'W-LIMIT-OTHER, $process another program' = @($real.Replace($kill, '$process = Get-Process -Id $PID; ' + $kill), '$process being [System.Diagnostics.Process]::Start($startInfo), Get-Process -Id $PID')
      'W-LIMIT-CIM, CIM''s Terminate' = @(($real + "`nGet-CimInstance Win32_Process -Filter 'ProcessId = 4242' | Invoke-CimMethod -MethodName Terminate`n"), 'name Terminate')
      'W-LIMIT-OPEN, a handle opened by number in the C#' = @($real.Replace('TerminateProcess(running.process, 1);', 'TerminateProcess(OpenProcess(1, false, program.ProcessId), 1);'), 'reach no program by its number, and names OpenProcess')
      'W-LIMIT-RESUME, resumed before it is in the job' = @($real.Replace($assign + $resume, $resume + $assign), 'MUST be put in the job before it is resumed')
      'W-LIMIT-SUSPEND, not started suspended' = @($real.Replace($suspended, 'true, 0, IntPtr.Zero'), 'started suspended, and its flags are 0')
      'W-LIMIT-FLAG, another value under the flag''s name' = @($real.Replace($flag, 'const uint CreateSuspended = 0x0;'), 'CreateSuspended MUST be CREATE_SUSPENDED')
      'W-LIMIT-END, the job never ended' = @($real.Replace($end, 'if (job == IntPtr.Zero) {'), 'MUST be ended past the limit, and never is')
      'W-LIMIT-CLOSE, kill-on-close' = @($real.Replace($import, $import + $import.Replace('uint ResumeThread(IntPtr thread)', 'bool SetInformationJobObject(IntPtr job, int kind, IntPtr limits, int size)')), 'kill-on-close is one')
      'W-LIMIT-TWICE, a failed wait leads to a second start' = @($real.Replace($start, $start + '        return $program.Wait($LimitSeconds * 1000)' + "`n"), 'MUST NOT be started again')
      'W-LIMIT-AFTER, a failure after the resume leads to a second start' = @($real.Replace($resume, $resume + '            if (!CloseHandle(program.Thread)) throw new Win32Exception();' + "`n"), 'nothing MAY follow the resume but the return')
      'W-LIMIT-ENDLESS, the plain start waits with no limit' = @($real.Replace($limited, '$process.WaitForExit(); return $process.ExitCode'), 'MUST wait for its limit')
    }
    foreach ($k in $plants.Keys) {
      Assert-Wt ($plants[$k][0] -cne $real) ("The plant '{0}' MUST change the text" -f $k)
      $found = @(Get-WtLimitProblems -Text $plants[$k][0]) -join ' | '
      Assert-Wt ($found.Contains($plants[$k][1])) ("The check MUST refuse the plant '{0}' with '{1}', and says: {2}" -f $k, $plants[$k][1], $found)
    }
  }
  Test-WtCase 'CloudWatch (limit) [control]: the check accepts the real text with one more comment that names taskkill, in PowerShell and in the C#, since a comment is no code' {
    $real = (Read-WtScriptText 'install.ps1').Replace("`r`n", "`n")
    $commented = $real.Replace('    const uint CreateSuspended', "    // Never taskkill /F, nor SetInformationJobObject.`n    const uint CreateSuspended") + "`n# A comment that says taskkill /F /IM msiexec.exe`n"
    Assert-WtEqual ([regex]::Matches($commented, 'taskkill').Count - [regex]::Matches($real, 'taskkill').Count) 2 'The comments put in'
    Assert-WtEqual ((Get-WtLimitProblems -Text $commented) -join ' | ') '' 'The problems of the text with the comments'
  }
  Test-WtCase 'CloudWatch (call) [W-EXIT]: the catch around the step has no exit, so a failed step leaves install.ps1''s exit status as it was' {
    $try = Get-WtCwTry -Ast (Get-WtScriptAst -Name 'install.ps1')
    $exits = @($try.CatchClauses[0].Body.FindAll({ param($n) $n -is [System.Management.Automation.Language.ExitStatementAst] }, $true))
    Assert-WtEqual $exits.Count 0 'The exit statements in the catch'
    Assert-WtEqual (Format-WtPinText $try.CatchClauses[0].Body) $cwWarningBody 'The catch'
  }
  Test-WtCase 'CloudWatch (call) [W-STREAM]: the catch writes its one warning with Write-AgentspaceWarning, which goes to stderr through Write-AgentspaceError, never Write-AgentspaceOut' {
    $ast = Get-WtScriptAst -Name 'install.ps1'
    $try = Get-WtCwTry -Ast $ast
    $cmds = @($try.CatchClauses[0].Body.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true) | ForEach-Object { $_.GetCommandName() } | Where-Object { $null -ne $_ })
    Assert-WtEqual ($cmds -join ',') 'Write-AgentspaceWarning' 'The commands the catch runs'
    $writer = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ieq 'Write-AgentspaceWarning' }, $true))
    Assert-WtEqual $writer.Count 1 'The definitions of Write-AgentspaceWarning'
    $inner = @($writer[0].Body.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true) | ForEach-Object { $_.GetCommandName() })
    Assert-WtEqual ($inner -join ',') 'Write-AgentspaceError' 'The commands Write-AgentspaceWarning runs'
    $ok = @($try.Body.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq 'Write-AgentspaceOut' }, $true))
    Assert-WtEqual $ok.Count 1 'The step''s Installed: line is written with Write-AgentspaceOut, once'
  }
  Test-WtCase 'Bootstrap runs both vendor scripts in PowerShell 7 by full path' {
    $ast = Get-WtScriptAst -Name 'bootstrap.ps1'
    Assert-WtEqual (Get-WtPinConstant -Ast $ast -Name 'bootstrap.ps1' -Variable 'pwsh7Path') 'C:\Program Files\PowerShell\7\pwsh.exe' 'The installer shell'
    $calls = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq 'Invoke-AgentspaceScriptInstaller' }, $true))
    Assert-WtEqual $calls.Count 2 'The script installers'
    Assert-WtEqual (Format-WtPinText $calls[0]) "Invoke-AgentspaceScriptInstaller 'https://astral.sh/uv/install.ps1' 'agentspace-uv-install.ps1'" 'The uv installer'
    Assert-WtEqual (Format-WtPinText $calls[1]) "Invoke-AgentspaceScriptInstaller 'https://claude.ai/install.ps1' 'agentspace-claude-install.ps1'" 'The Claude Code installer'
    $defs = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ieq 'Invoke-AgentspaceScriptInstaller' }, $true))
    Assert-WtEqual $defs.Count 1 'The script installer helper'
    $runs = @($defs[0].FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -ieq 'Invoke-AgentspaceProgram' }, $true))
    Assert-WtEqual $runs.Count 1 'The installer launches'
    Assert-WtEqual (Format-WtPinText $runs[0]) 'Invoke-AgentspaceProgram $pwsh7Path @(''-NoProfile'', ''-NonInteractive'', ''-ExecutionPolicy'', ''Bypass'', ''-File'', $scriptPath)' 'The installer command'
  }
  Test-WtCase 'CloudWatch (config) [W-JSON]: box/windows/cloudwatch-agent.json holds exactly the bytes of operator.md''s block, LF, UTF-8, no BOM, and nothing else' {
    $want = Get-WtSpecBlock -After '`box/windows/cloudwatch-agent.json` holds exactly these bytes'
    $bytes = Read-WtBytes -Path (Join-Path $resolvedDir 'cloudwatch-agent.json')
    Assert-WtBytes $bytes $script:WtUtf8.GetBytes($want) 'cloudwatch-agent.json'
    Assert-Wt (-not ($bytes -contains [byte]13)) 'The file MUST hold LF line endings alone'
  }

  # --- Left alone, replaced, re-applied ---
  Test-WtCase 'CloudWatch (run) [W-AGAIN]: the pinned version there, its config recorded and the service running and automatic: no program starts, no download' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'same' }
    Assert-WtCwEnded -Run $c
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') '' 'The calls of msiexec, the ctl and Set-Service'
  }
  Test-WtCase 'CloudWatch (run) [W-AGAIN]: left alone, it reports already there and nothing else' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'same' }
    Assert-WtEqual ((Get-WtLines -Text $c.Result.Stdout) -join ' | ') (Get-WtCwInstalledLine -Run $c -State 'already there') 'stdout'
    Assert-WtEqual $c.Result.Stderr.Trim() '' 'stderr'
  }
  Test-WtCase 'CloudWatch (run) [control]: a host with nothing gets the agent, and the step reports installed' {
    $c = Get-WtCwRun -State @{}
    Assert-WtCwEnded -Run $c
    Assert-Wt (@(Get-WtLines -Text $c.Result.Stdout) -ccontains (Get-WtCwInstalledLine -Run $c -State 'installed')) ("stdout MUST hold the Installed: line. {0}" -f (Format-WtRun $c.Result))
    Assert-WtEqual $c.Result.Stderr.Trim() '' 'stderr'
  }
  Test-WtCase 'CloudWatch (run) [W-PASSTHROUGH]: with nothing there, stdout holds the Installed: line alone, none of the ctl''s' {
    $c = Get-WtCwRun -State @{}
    Assert-WtEqual ((Get-WtLines -Text $c.Result.Stdout) -join ' | ') (Get-WtCwInstalledLine -Run $c -State 'installed') 'stdout'
  }
  Test-WtCase 'CloudWatch (run) [W-LATEST]: with nothing there, msiexec is started once, by its exact call, with the MSI of the version-pinned URL' {
    $c = Get-WtCwRun -State @{}
    $calls = @(Get-WtCwCalls -Run $c)
    Assert-Wt ($calls.Count -ge 1) ("No program started. {0}" -f (Format-WtRun $c.Result))
    Assert-Wt ([string]::Equals($calls[0], (Get-WtCwMsiexecCall -Run $c), [StringComparison]::OrdinalIgnoreCase)) ("msiexec's call: expected '{0}', got '{1}'" -f (Get-WtCwMsiexecCall -Run $c), $calls[0])
    Assert-WtBytes (Read-WtBytes -Path (Join-Path $c.Bin 'msi-seen.bin')) $c.AssetBytes 'The MSI msiexec was given'
  }
  Test-WtCase 'CloudWatch (run) [W-NOS]: with nothing there, the ctl is started once after msiexec, by the exact call of Amazon''s form with -s' {
    $c = Get-WtCwRun -State @{}
    $calls = @(Get-WtCwCalls -Run $c)
    Assert-WtEqual $calls.Count 2 ("The calls: {0}" -f ($calls -join ' | '))
    Assert-WtEqual $calls[1] (Get-WtCwCtlCall -Run $c) 'The ctl''s call'
  }
  Test-WtCase 'CloudWatch (run) [control]: with nothing there, the service is not set again when the MSI made it automatic' {
    $c = Get-WtCwRun -State @{}
    Assert-WtEqual (@(Get-WtCwCalls -Run $c | Where-Object { $_.StartsWith('Set-Service') }).Count) 0 'Set-Service''s calls'
  }
  Test-WtCase 'CloudWatch (run) [W-RECORD-NEVER]: with nothing there, the record is the staged config byte for byte' {
    $c = Get-WtCwRun -State @{}
    Assert-WtBytes (Read-WtBytes -Path $c.Record) $c.ConfigBytes 'The record'
  }
  Test-WtCase 'CloudWatch (run) [control]: the download is removed from the temp folder after an install' {
    $c = Get-WtCwRun -State @{}
    Assert-WtEqual ((Get-WtNames -Path $c.Tmp) -join ',') '' 'The temp folder after the install'
  }
  Test-WtCase 'CloudWatch (run) [W-3010]: an msiexec that exits 3010, a restart wanted, counts as an install, and the step reports installed' {
    $c = Get-WtCwRun -State @{ MsiExit = 3010 }
    Assert-WtCwEnded -Run $c
    Assert-Wt (@(Get-WtLines -Text $c.Result.Stdout) -ccontains (Get-WtCwInstalledLine -Run $c -State 'installed')) ("stdout MUST hold the Installed: line. {0}" -f (Format-WtRun $c.Result))
  }
  Test-WtCase 'CloudWatch (run) [W-OTHER]: an older version there is replaced, by msiexec and then the ctl' {
    $c = Get-WtCwRun -State @{ Installed = '1.300074.0'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'same' }
    $calls = @(Get-WtCwCalls -Run $c)
    Assert-WtEqual $calls.Count 2 ("The calls: {0}" -f ($calls -join ' | '))
    Assert-Wt ([string]::Equals($calls[0], (Get-WtCwMsiexecCall -Run $c), [StringComparison]::OrdinalIgnoreCase)) ("msiexec's call: {0}" -f $calls[0])
    Assert-WtEqual $calls[1] (Get-WtCwCtlCall -Run $c) 'The ctl''s call'
  }
  Test-WtCase 'CloudWatch (run) [W-OTHER]: an older version there is reported as replaced, naming it' {
    $c = Get-WtCwRun -State @{ Installed = '1.300074.0'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'same' }
    Assert-Wt (@(Get-WtLines -Text $c.Result.Stdout) -ccontains (Get-WtCwInstalledLine -Run $c -State 'replaced 1.300074.0')) ("stdout MUST hold the Installed: line. {0}" -f (Format-WtRun $c.Result))
  }
  Test-WtCase 'CloudWatch (run) [W-OTHER]: a newer version there is replaced too, reported naming it' {
    $c = Get-WtCwRun -State @{ Installed = '1.300076.0b2070'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'same' }
    Assert-Wt (@(Get-WtLines -Text $c.Result.Stdout) -ccontains (Get-WtCwInstalledLine -Run $c -State 'replaced 1.300076.0b2070')) ("stdout MUST hold the Installed: line. {0}" -f (Format-WtRun $c.Result))
    Assert-WtEqual (@(Get-WtCwCalls -Run $c).Count) 2 'The calls (msiexec, then the ctl)'
  }
  Test-WtCase 'CloudWatch (run) [W-CONFIG]: the pinned version there with another config recorded: no download, the ctl applies the staged config alone' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'different' }
    Assert-WtCwEnded -Run $c
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') (Get-WtCwCtlCall -Run $c) 'The calls'
  }
  Test-WtCase 'CloudWatch (run) [W-CONFIG]: the pinned version there with another config recorded: the record becomes the staged config, reported as config applied' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'different' }
    Assert-WtBytes (Read-WtBytes -Path $c.Record) $c.ConfigBytes 'The record'
    Assert-Wt (@(Get-WtLines -Text $c.Result.Stdout) -ccontains (Get-WtCwInstalledLine -Run $c -State 'config applied')) ("stdout MUST hold the Installed: line. {0}" -f (Format-WtRun $c.Result))
  }
  Test-WtCase 'CloudWatch (run) [control]: the pinned version there with no config recorded: the ctl applies it, and nothing is downloaded' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'none' }
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') (Get-WtCwCtlCall -Run $c) 'The calls'
  }
  Test-WtCase 'CloudWatch (run) [W-RECORD-NEVER]: the pinned version there with no config recorded: the record becomes the staged config' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'none' }
    Assert-WtBytes (Read-WtBytes -Path $c.Record) $c.ConfigBytes 'The record'
  }
  Test-WtCase 'CloudWatch (run) [W-STOPPED]: the pinned version there with its service stopped: the ctl is started, and nothing is downloaded' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Stopped'; Start = 'Automatic' }; Record = 'same' }
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') (Get-WtCwCtlCall -Run $c) 'The calls'
  }
  Test-WtCase 'CloudWatch (run) [W-STOPPED]: the pinned version there with its service stopped is reported as config applied' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Stopped'; Start = 'Automatic' }; Record = 'same' }
    Assert-Wt (@(Get-WtLines -Text $c.Result.Stdout) -ccontains (Get-WtCwInstalledLine -Run $c -State 'config applied')) ("stdout MUST hold the Installed: line. {0}" -f (Format-WtRun $c.Result))
  }
  Test-WtCase 'CloudWatch (run) [W-AUTO]: the pinned version there with its service set to start manually: the ctl runs, then Set-Service sets it automatic' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Manual' }; Record = 'same' }
    Assert-WtCwEnded -Run $c
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') ((Get-WtCwCtlCall -Run $c) + ' | Set-Service ' + $c.Service + ' Automatic') 'The calls'
  }

  # --- A hash that differs, a download that fails ---
  Test-WtCase 'CloudWatch (run) [W-HASH] [W-ORDER]: an MSI whose SHA-256 is not the pinned one: msiexec and the ctl never start' {
    $c = Get-WtCwRun -State @{ Hash = 'pinned' }
    Assert-WtCwEnded -Run $c
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') '' 'The calls of msiexec, the ctl and Set-Service'
  }
  Test-WtCase 'CloudWatch (run) [W-HASH]: an MSI whose SHA-256 is not the pinned one is refused naming the URL, the hash it has and the pinned one' {
    $c = Get-WtCwRun -State @{ Hash = 'pinned' }
    $pinned = $c.HashGiven
    Assert-WtCwWarning -Run $c -Reason ('amazon-cloudwatch-agent.msi from {0} has SHA-256 {1}, not the pinned {2}; it was removed and nothing was installed' -f $c.Url, $c.AssetHash, $pinned)
    Assert-WtCwNoInstalledLine -Run $c
  }
  Test-WtCase 'CloudWatch (run) [W-KEEP]: an MSI whose SHA-256 is not the pinned one is removed from the temp folder' {
    $c = Get-WtCwRun -State @{ Hash = 'pinned' }
    Assert-WtEqual ((Get-WtNames -Path $c.Tmp) -join ',') '' 'The temp folder after the refusal'
  }
  Test-WtCase 'CloudWatch (run) [W-HASH]: an MSI whose SHA-256 is not the pinned one leaves no record and no version file' {
    $c = Get-WtCwRun -State @{ Hash = 'pinned' }
    Assert-Wt (-not (Test-Path -LiteralPath $c.Record)) 'A refusal MUST NOT write the record'
    Assert-Wt (-not (Test-Path -LiteralPath $c.VersionFile)) 'A refusal MUST install nothing, and a version file is there'
  }
  Test-WtCase 'CloudWatch (run) [W-LATEST]: a release with no MSI at the version-pinned URL is refused, naming that URL, and nothing starts' {
    $c = Get-WtCwRun -State @{ Asset = 'none' }
    Assert-WtCwEnded -Run $c
    $lines = @(Get-WtLines -Text $c.Result.Stderr)
    Assert-WtEqual $lines.Count 1 ("stderr's lines: {0}" -f $c.Result.Stderr)
    $head = 'install.ps1: warning: the CloudWatch agent was not set up: ' + $c.Url + ' could not be downloaded ('
    Assert-Wt ($lines[0].StartsWith($head, [StringComparison]::Ordinal)) ("stderr MUST start '{0}': {1}" -f $head, $lines[0])
    Assert-Wt ($lines[0].EndsWith('); memory is not reported, the host is usable, and the next sync tries again', [StringComparison]::Ordinal)) ("stderr MUST end with the warning's tail: {0}" -f $lines[0])
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') '' 'The calls of msiexec, the ctl and Set-Service'
  }

  # --- Each other failure is one warning, and changes nothing else ---
  Test-WtCase 'CloudWatch (run) [W-MSIEXIT]: an msiexec that fails is reported by its exit code' {
    $c = Get-WtCwRun -State @{ MsiExit = 1603 }
    Assert-WtCwWarning -Run $c -Reason ('msiexec exited 1603 installing amazon-cloudwatch-agent ' + $c.Version)
  }
  Test-WtCase 'CloudWatch (run) [W-MSIEXIT]: an msiexec that fails starts no ctl' {
    $c = Get-WtCwRun -State @{ MsiExit = 1603 }
    Assert-WtEqual (@(Get-WtCwCalls -Run $c | Where-Object { $_.StartsWith('ctl ', [StringComparison]::Ordinal) }).Count) 0 'The ctl''s calls'
  }
  Test-WtCase 'CloudWatch (run) [control]: an msiexec that fails writes no record' {
    $c = Get-WtCwRun -State @{ MsiExit = 1603 }
    Assert-Wt (-not (Test-Path -LiteralPath $c.Record)) 'A failed install MUST NOT write the record'
  }
  Test-WtCase 'CloudWatch (run) [W-EXIT]: a ctl that fails leaves the run''s exit status as it was' {
    $c = Get-WtCwRun -State @{ CtlExit = 7 }
    Assert-WtCwEnded -Run $c
  }
  Test-WtCase 'CloudWatch (run) [W-STREAM]: a ctl that fails is reported on stderr, and stdout holds no warning' {
    $c = Get-WtCwRun -State @{ CtlExit = 7 }
    Assert-WtCwWarning -Run $c -Reason 'amazon-cloudwatch-agent-ctl exited 7 applying cloudwatch-agent.json'
    foreach ($l in (Get-WtLines -Text $c.Result.Stdout)) { Assert-Wt (-not $l.Contains('warning:')) ("stdout MUST hold no warning: {0}" -f $l) }
    Assert-WtCwNoInstalledLine -Run $c
  }
  Test-WtCase 'CloudWatch (run) [W-PASSTHROUGH]: a ctl that fails writing on both of its streams: stderr holds the step''s warning line alone' {
    $c = Get-WtCwRun -State @{ CtlExit = 7 }
    Assert-WtEqual ((Get-WtLines -Text $c.Result.Stderr) -join ' | ') (Get-WtCwWarning -Reason 'amazon-cloudwatch-agent-ctl exited 7 applying cloudwatch-agent.json') 'stderr'
  }
  Test-WtCase 'CloudWatch (run) [W-PASSTHROUGH]: a ctl that fails writing on both of its streams: stdout holds no line of the ctl''s' {
    $c = Get-WtCwRun -State @{ CtlExit = 7 }
    $ctl = @(Get-WtLines -Text $c.Result.Stdout | Where-Object { $_.StartsWith('amazon-cloudwatch-agent-ctl', [StringComparison]::Ordinal) })
    Assert-WtEqual ($ctl -join ' | ') '' 'The ctl''s lines on stdout'
  }
  Test-WtCase 'CloudWatch (run) [W-RECORD]: a ctl that fails leaves no record, so the next sync tries again' {
    $c = Get-WtCwRun -State @{ CtlExit = 7 }
    Assert-Wt (-not (Test-Path -LiteralPath $c.Record)) 'A failed apply MUST NOT write the record'
  }
  Test-WtCase 'CloudWatch (run) [W-CHECK]: a version file that does not hold the pinned version after the install is reported, naming what it holds' {
    $c = Get-WtCwRun -State @{ MsiInstalls = '1.0.0' }
    Assert-WtCwWarning -Run $c -Reason ('after the install, CWAGENT_VERSION 1.0.0 where ' + $c.Version + ' was expected')
  }
  Test-WtCase 'CloudWatch (run) [W-RECORD-EARLY]: a version file that does not hold the pinned version after the install leaves no record' {
    $c = Get-WtCwRun -State @{ MsiInstalls = '1.0.0' }
    Assert-Wt (-not (Test-Path -LiteralPath $c.Record)) 'A step that failed its check MUST NOT write the record'
  }
  # A service that never reads Running: the ctl starts nothing, and the wait, given 2 seconds, runs out (Q1 of the review).
  Test-WtCase 'CloudWatch (run) [W-CHECK] [W-WAITCATCH]: a service that never reads Running after the ctl and the wait is reported with the after-the-install reason, naming its state' {
    $c = Get-WtCwRun -State @{ CtlStarts = $false; ServiceWait = 2 }
    Assert-WtCwWarning -Run $c -Reason ('after the install, the service ' + $c.Service + ' is Stopped with start type Automatic where Running and Automatic was expected')
  }
  Test-WtCase 'CloudWatch (run) [W-RECORD-EARLY]: a service that never reads Running after the ctl and the wait leaves no record' {
    $c = Get-WtCwRun -State @{ CtlStarts = $false; ServiceWait = 2 }
    Assert-Wt (-not (Test-Path -LiteralPath $c.Record)) 'A step that failed its check MUST NOT write the record'
  }
  Test-WtCase 'CloudWatch (run) [W-WAITFOREVER]: a service that never reads Running is waited for once, for Running, with the step''s limit' {
    $c = Get-WtCwRun -State @{ CtlStarts = $false; ServiceWait = 2 }
    Assert-WtEqual ((Get-WtCwWaits -Run $c) -join ' | ') 'WaitForStatus Running 2' 'The waits the stand-in recorded'
  }
  Test-WtCase 'CloudWatch (run) [W-WAITFOREVER]: a service that never reads Running is waited for at most the limit, then the step ends' {
    $c = Get-WtCwRun -State @{ CtlStarts = $false; ServiceWait = 2 }
    Assert-Wt ($c.Seconds -lt 15) ('The run MUST stop waiting at its limit of 2 seconds, and the stand-in waits 25 without one; the run took {0:N1} seconds' -f $c.Seconds)
  }
  Test-WtCase 'CloudWatch (run) [W-NOWAIT]: a service the ctl leaves starting, which reads Running once waited for, is reported installed' {
    $c = Get-WtCwRun -State @{ CtlLeavesStarting = $true; ServiceGetsThere = $true; ServiceWait = 2 }
    Assert-WtEqual ((Get-WtLines -Text $c.Result.Stdout) -join ' | ') (Get-WtCwInstalledLine -Run $c -State 'installed') 'stdout'
  }
  Test-WtCase 'CloudWatch (run) [W-CTLWAIT]: a ctl that outlasts its limit is reported once, naming the limit, and the run exits as it was' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'different'; CtlHangs = $true; CtlLimit = 2 }
    Assert-WtCwWarning -Run $c -Reason 'amazon-cloudwatch-agent-ctl did not finish applying cloudwatch-agent.json within 2 seconds and was stopped'
    Assert-WtCwNoInstalledLine -Run $c
  }
  Test-WtCase 'CloudWatch (run) [control]: a ctl that outlasts its limit is started once, by its exact call' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'different'; CtlHangs = $true; CtlLimit = 2 }
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') (Get-WtCwCtlCall -Run $c) 'The calls (the ctl, started once)'
  }
  Test-WtCase 'CloudWatch (run) [W-CTLWAIT]: a ctl that outlasts its limit is stopped at the limit, not waited for' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'different'; CtlHangs = $true; CtlLimit = 2 }
    Assert-Wt ($c.Seconds -lt 10) ('The run MUST stop the ctl at its limit of 2 seconds, and the stand-in waits 15; the run took {0:N1} seconds' -f $c.Seconds)
  }
  Test-WtCase 'CloudWatch (run) [W-CTLWAIT]: a ctl that outlasts its limit does not finish' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'different'; CtlHangs = $true; CtlLimit = 2 }
    Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $c.Bin 'ctl-finished.txt'))) 'A stopped ctl MUST NOT finish'
  }
  Test-WtCase 'CloudWatch (run) [control]: a ctl that outlasts its limit leaves none of its stand-in''s processes running' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'different'; CtlHangs = $true; CtlLimit = 2 }
    Assert-WtEqual (Get-WtCwSurvivors -Run $c) 0 'The ctl stand-in''s processes still running after the run'
  }
  Test-WtCase 'CloudWatch (run) [W-CTLWAIT]: a ctl that outlasts its limit leaves the old record, so the next sync applies again' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Automatic' }; Record = 'different'; CtlHangs = $true; CtlLimit = 2 }
    Assert-Wt ((Read-WtText -Path $c.Record) -cmatch 'an older config') 'The record MUST stay the old one after a ctl that was stopped'
  }
  Test-WtCase 'CloudWatch (run) [W-SETSVC]: a Set-Service that fails is reported with its reason, on stderr, and the run exits as it was' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Manual' }; Record = 'different'; SetServiceFails = $true }
    Assert-WtCwWarning -Run $c -Reason ('the service ' + $c.Service + ' could not be set to start automatically (Service ''' + $c.Service + ' (' + $c.Service + ')'' cannot be configured due to the following error: Access is denied)')
    Assert-WtCwNoInstalledLine -Run $c
  }
  Test-WtCase 'CloudWatch (run) [W-RECORD]: a Set-Service that fails leaves the old record, so the next sync tries again' {
    $c = Get-WtCwRun -State @{ Installed = '*'; Service = @{ Status = 'Running'; Start = 'Manual' }; Record = 'different'; SetServiceFails = $true }
    Assert-Wt ((Read-WtText -Path $c.Record) -cmatch 'an older config') 'The record MUST stay the old one after a step that failed'
  }
  Test-WtCase 'CloudWatch (run) [W-NOCONFIG]: a staged config that is missing is refused with its reason, on stderr, and the run exits as it was' {
    $c = Get-WtCwRun -State @{ NoConfig = $true }
    Assert-WtCwWarning -Run $c -Reason 'cloudwatch-agent.json is missing beside install.ps1; run agentspace-operator sync, which sends it'
    Assert-WtCwNoInstalledLine -Run $c
  }
  Test-WtCase 'CloudWatch (run) [control]: a staged config that is missing starts nothing and writes no record' {
    $c = Get-WtCwRun -State @{ NoConfig = $true }
    Assert-WtEqual ((Get-WtCwCalls -Run $c) -join ' | ') '' 'The calls of msiexec, the ctl and Set-Service'
    Assert-Wt (-not (Test-Path -LiteralPath $c.Record)) 'A step with no staged config MUST NOT write the record'
  }

  # Each case runs the function from install.ps1 in a fresh PowerShell 7 so the type is compiled anew.
  Test-WtCase 'CloudWatch (limit run) [control]: What these cases end is a program with the number and the start time given: another start time finds none, and the program runs on' {
    $dir = New-WtCase -TestHome $testHome
    $run = $null; $held = @()
    try {
      $run = Start-WtLimitProcess -FilePath (Get-WtLimitProgram) -Arguments @('hold', $dir, 'first')
      $first = Wait-WtLimitRecord -Folder $dir -Name 'first'
      foreach ($off in -10, 10) { Assert-Wt ($null -eq (Get-WtHeldProgram -Number $first.Number -StartedUtc $first.StartedUtc.AddMilliseconds($off))) "A start time $off ms off MUST find no program" }
      $held += Get-WtHeldRecord -Record $first
      Assert-Wt (-not $run.Process.HasExited) 'The program MUST run on'
    } finally { Stop-WtLimitCase -Folder $dir -Run $run -Held $held }
  }
  # Keep the planted faults local to the limit tests.
  & {
    Test-WtCase "CloudWatch (limit run) [W-LIMIT-RUN-TREE]: Under PowerShell 7, a program past its limit is ended with its child and its grandchild, and `$null comes back" {
      $dir = New-WtCase -TestHome $testHome
      $held = [ordered]@{}; $run = $null
      try {
        $run = Start-WtLimitRun -Call ('Say (Invoke-AgentspaceProgramLimited $exe @(''hold'', ' + (Format-WtCwLiteral $dir) + ', ''first'', ''child'', ''grandchild'') 8)')
        foreach ($name in @('first', 'child', 'grandchild')) { $held[$name] = Get-WtHeldRecord -Record (Wait-WtLimitRecord -Folder $dir -Name $name) }
        Assert-WtEqual (Complete-WtLimitRun -Run $run) 0 'Exit code of the run'
        Assert-WtEqual (@($held.Keys | Where-Object { -not $held[$_].WaitForExit(2000) }) -join ', ') '' 'What still runs after the limit'
        $said = Read-WtLimitRun -Run $run
        Assert-WtEqual $said.Out 'null' 'What the function returned'
        Assert-WtEqual $said.Err '' 'stderr'
      } finally { Stop-WtLimitCase -Folder $dir -Run $run -Held @($held.Values) }
    }

    Test-WtCase "CloudWatch (limit run) [W-LIMIT-RUN-GONE]: Under PowerShell 7, a grandchild is ended at the limit though the child that started it has ended before" {
      $dir = New-WtCase -TestHome $testHome
      $held = @(); $run = $null
      try {
        $run = Start-WtLimitRun -Call ('Say (Invoke-AgentspaceProgramLimited $exe @(''gone'', ' + (Format-WtCwLiteral $dir) + ', ''first'', ''child'', ''grandchild'') 8)')
        $held += Get-WtHeldRecord -Record (Wait-WtLimitRecord -Folder $dir -Name 'first')
        $held += Get-WtHeldRecord -Record (Wait-WtLimitRecord -Folder $dir -Name 'grandchild')
        $child = Wait-WtLimitRecord -Folder $dir -Name 'child'
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while ($true) {
          $now = Get-WtHeldProgram -Number $child.Number -StartedUtc $child.StartedUtc
          if ($null -eq $now) { break }
          $now.Dispose()
          Assert-Wt ($clock.Elapsed.TotalSeconds -lt 20) 'The child MUST end by itself, and runs, so nothing was shown'
          Start-Sleep -Milliseconds 20
        }
        Assert-Wt (-not $held[0].HasExited -and -not $held[1].HasExited) 'The first program and the grandchild MUST still run once the child has ended, so nothing was shown'
        Assert-WtEqual (Complete-WtLimitRun -Run $run) 0 'Exit code of the run'
        Assert-Wt ($held[0].WaitForExit(2000)) 'The first program still runs after the limit'
        Assert-Wt ($held[1].WaitForExit(2000)) 'The grandchild, whose own parent had ended, still runs after the limit'
        Assert-WtEqual (Read-WtLimitRun -Run $run).Out 'null' 'What the function returned'
      } finally { Stop-WtLimitCase -Folder $dir -Run $run -Held $held }
    }

    # Windows gives a number again once every number freed before it has been given (measured on Windows Server 2025, #0634:
    # about 4,300 of them, a fraction of a second of short threads, which take their numbers from the same row). So a program
    # that has nothing to do with the limited one can have a starter that had the limited one's number, and a search for
    # children by their parent's number alone takes it for one. (taskkill /T did not, 5 of 5 times on Windows Server 2025, on
    # 2026-12-28; Windows 11 was not tried. It misses the grandchild of the case above, and it goes by numbers, which can be
    # given again before it uses them.) Strangers whose starters have ended are made first. Then the run makes threads until the next number is one of those starters', and calls the function
    # with a program that ends at once when it got another one after all.
    Test-WtCase "CloudWatch (limit run) [W-LIMIT-RUN-REUSE]: Under PowerShell 7, a program is left alone when the one that started it had the number that the ended one has now" {
      $dir = New-WtCase -TestHome $testHome
      $held = @(); $run = $null
      try {
        $starters = [ordered]@{}
        foreach ($i in 1..30) {
          $a = Start-WtLimitProcess -FilePath (Get-WtLimitProgram) -Arguments @('start', $dir, "starter$i", "stranger$i") -Unread
          $held += Get-WtHeldRecord -Record (Wait-WtLimitRecord -Folder $dir -Name "stranger$i")
          Assert-Wt ($a.Process.WaitForExit(20000)) 'A stranger''s starter MUST end'
          $a.Process.Dispose()
          $starters[[string](Wait-WtLimitRecord -Folder $dir -Name "starter$i").Number] = $held[-1]
        }
        $numbers = Join-Path $dir 'numbers.list'
        Write-WtText -TestHome $testHome -Path $numbers -Text (($starters.Keys -join "`n") + "`n")
        $call = $limitNumbersCall.Replace('__PICKED__', (Format-WtCwLiteral (Join-Path $dir 'picked.txt'))).Replace('__DIR__', (Format-WtCwLiteral $dir)).Replace('__FILE__', (Format-WtCwLiteral $numbers))
        $run = Start-WtLimitRun -Call $call
        Assert-WtEqual (Complete-WtLimitRun -Run $run) 0 'Exit code of the run'
        $said = Read-WtLimitRun -Run $run
        Assert-Wt ($said.Out.StartsWith('null | ')) ('No program got the number of a stranger''s starter, so nothing was shown: {0} {1}' -f $said.Out, $said.Err)
        $picked = Wait-WtLimitRecord -Folder $dir -Name 'picked' -TimeoutSeconds 1
        Assert-Wt ($starters.Contains([string]$picked.Number)) 'The number of the ended program MUST have been a starter''s, so nothing was shown'
        Assert-Wt ($null -eq (Get-WtHeldProgram -Number $picked.Number -StartedUtc $picked.StartedUtc)) 'The program past its limit MUST have ended'
        Assert-Wt (-not $starters[[string]$picked.Number].WaitForExit(1000)) 'The stranger whose starter had the ended program''s number MUST run on, and was ended with it'
        Assert-WtEqual (@($held | Where-Object { $_.HasExited }).Count) 0 'The strangers that were ended'
      } finally { Stop-WtLimitCase -Folder $dir -Run $run -Held $held }
    }

    Test-WtCase "CloudWatch (limit run) [W-LIMIT-RUN-LEAVES]: Under PowerShell 7, a program that ends in time gives its exit code, a child it left running runs on, its stdin is empty, and nothing it writes reaches the caller" {
      $dir = New-WtCase -TestHome $testHome
      $held = @(); $run = $null
      try {
        $run = Start-WtLimitRun -Call ('Say (Invoke-AgentspaceProgramLimited $exe @(''leave'', ' + (Format-WtCwLiteral $dir) + ', ''first'', ''child'') 60)')
        $first = Wait-WtLimitRecord -Folder $dir -Name 'first'
        $held += Get-WtHeldRecord -Record (Wait-WtLimitRecord -Folder $dir -Name 'child')
        Assert-WtEqual (Complete-WtLimitRun -Run $run) 0 'Exit code of the run'
        Assert-Wt (-not $held[0].WaitForExit(1000)) 'A child left running by a program that ended in time MUST run on, and has ended'
        Assert-WtEqual $first.Stdin 0 'The characters the program read from its stdin'
        # The child inherited the run's own streams, which end with it.
        Stop-WtHeldPrograms -Held $held; $held = @()
        $said = Read-WtLimitRun -Run $run
        Assert-WtEqual $said.Out '5 Int32' 'stdout: what the function returned, and nothing of the program''s'
        Assert-WtEqual $said.Err '' 'stderr'
      } finally { Stop-WtLimitCase -Folder $dir -Run $run -Held $held }
    }

    Test-WtCase "CloudWatch (limit run) [W-LIMIT-RUN-FLOOD]: Under PowerShell 7, a program that writes 1 MiB on each of its streams ends in time, the first time, when the type is made, and a second time in one session, and none of it reaches the caller" {
      $run = Start-WtLimitRun -Call '[Console]::Out.WriteLine("there before: " + [bool](''AgentspaceLimitedProgram'' -as [type])); foreach ($i in 1, 2) { Say (Invoke-AgentspaceProgramLimited $exe @(''flood'', ''1048576'') 60) }; [Console]::Out.WriteLine("there after: " + [bool](''AgentspaceLimitedProgram'' -as [type]))'
      try {
        Assert-WtEqual (Complete-WtLimitRun -Run $run) 0 'Exit code of the run'
        $said = Read-WtLimitRun -Run $run
        Assert-WtEqual $said.Out 'there before: False | 7 Int32 | 7 Int32 | there after: True' 'stdout: the type, and what the function returned'
        Assert-WtEqual $said.Err '' 'stderr, a warning of the plain start among it'
      } finally { Stop-WtHeldPrograms -Held @($run.Process) }
    }

    # A .cmd reads its code from a file by a redirection and writes on both streams, as the ctl stand-in does: with one NUL
    # handle for all three streams it gave 1 each time (#0634).
    foreach ($way in @(@('in its job', @(), 0), @('by the plain start', @('public sealed class AgentspaceLimitedProgram {', 'public sealed class AgentspaceLimitedProgram { broken'), 8))) {
      $wayCopy = $way
      Test-WtCase "CloudWatch (limit run) [W-LIMIT-RUN-CODE]: Under PowerShell 7, a program's own exit code comes back unchanged $($way[0]): 0, 7, 255 and 70000, from an .exe and from a .cmd that redirects its stdin and writes on both streams" {
        $dir = New-WtCase -TestHome $testHome
        foreach ($code in 0, 7, 255, 70000) { Write-WtText -TestHome $testHome -Path (Join-Path $dir "$code.txt") -Text "$code`r`n" }
        Write-WtText -TestHome $testHome -Path (Join-Path $dir 'code.cmd') -Text ("@echo off`r`nsetlocal`r`nset /p CODE=<`"%~dp0%1.txt`"`r`necho on stdout`r`n1>&2 echo on stderr`r`nexit /b %CODE%`r`n")
        $run = Start-WtLimitRun -Fault $wayCopy[1] -Call ('foreach ($program in @(@($exe, ''code''), @(' + (Format-WtCwLiteral (Join-Path $dir 'code.cmd')) + '))) { foreach ($code in ''0'', ''7'', ''255'', ''70000'') { Say (Invoke-AgentspaceProgramLimited $program[0] @(@($program | Select-Object -Skip 1) + $code) 60) } }')
        try {
          Assert-WtEqual (Complete-WtLimitRun -Run $run) 0 'Exit code of the run'
          $said = Read-WtLimitRun -Run $run
          Assert-WtEqual $said.Out '0 Int32 | 7 Int32 | 255 Int32 | 70000 Int32 | 0 Int32 | 7 Int32 | 255 Int32 | 70000 Int32' 'The codes, the .exe''s and then the .cmd''s'
          Assert-WtEqual (@(Get-WtLines -Text $run.Err.Result | Where-Object { $_.StartsWith('install.ps1: warning: ', [StringComparison]::Ordinal) }).Count) $wayCopy[2] 'The warnings, one for each plain start'
        } finally { Stop-WtHeldPrograms -Held @($run.Process) }
      }
    }

    # The plain start, for a program that could not be put in a job, and only for one that has not run (the ruling of
    # 2026-12-28 on #0634): the fault is put in the text of the function that the case runs.
    $faults = [ordered]@{
      'the type cannot be made' = @('public sealed class AgentspaceLimitedProgram {', 'public sealed class AgentspaceLimitedProgram { broken')
      'the program cannot be put in the job' = @('AssignProcessToJobObject(running.job, running.process)', 'AssignProcessToJobObject(IntPtr.Zero, running.process)')
      'the program cannot be resumed' = @('ResumeThread(program.Thread)', 'ResumeThread(IntPtr.Zero)')
    }
    foreach ($faultName in $faults.Keys) {
      $faultCopy = $faultName
      Test-WtCase "CloudWatch (limit run) [W-LIMIT-RUN-PLAIN]: Under PowerShell 7, when $faultCopy, it runs once, its exit code comes back, and one warning says so" {
        $dir = New-WtCase -TestHome $testHome
        $run = Start-WtLimitRun -Fault $faults[$faultCopy] -Call ('Say (Invoke-AgentspaceProgramLimited $exe @(''once'', ' + (Format-WtCwLiteral $dir) + ') 60)')
        try {
          Assert-WtEqual (Complete-WtLimitRun -Run $run) 0 'Exit code of the run'
          $starts = Get-WtLimitStarts -Folder $dir
          Assert-WtEqual $starts.Ran 1 'How often the program ran'
          Assert-WtEqual $starts.Left 0 'Starts still there, one never resumed among them'
          $said = Read-WtLimitRun -Run $run
          Assert-WtEqual $said.Out '6 Int32' 'What the function returned'
          Assert-Wt ($said.Err -cmatch '^install\.ps1: warning: what [^|]+ starts cannot be ended with it: [^|]+; it is started without a job object, and past its limit it alone is ended$') ('stderr MUST be the one warning: {0}' -f $said.Err)
          Assert-WtEqual ((Get-WtLines -Text (Read-WtText -Path $run.Warnings)) -join ' | ') $said.Err 'The warnings'' file'
        } finally { Stop-WtLimitCase -Folder $dir -Run $run }
      }
      Test-WtCase "CloudWatch (limit run) [W-LIMIT-RUN-PLAIN]: Under PowerShell 7, when $faultCopy, it runs once and is ended past its limit all the same, and `$null comes back" {
        $dir = New-WtCase -TestHome $testHome
        $held = @(); $run = $null
        try {
          $run = Start-WtLimitRun -Fault $faults[$faultCopy] -Call ('Say (Invoke-AgentspaceProgramLimited $exe @(''stay'', ' + (Format-WtCwLiteral $dir) + ', ''first'') 5)')
          $held += Get-WtHeldRecord -Record (Wait-WtLimitRecord -Folder $dir -Name 'first')
          Assert-WtEqual (Complete-WtLimitRun -Run $run) 0 'Exit code of the run'
          Assert-Wt ($held[0].WaitForExit(2000)) 'The program still runs after its limit'
          $starts = Get-WtLimitStarts -Folder $dir
          Assert-WtEqual $starts.Ran 1 'How often the program ran'
          Assert-WtEqual $starts.Left 0 'Starts still there, one never resumed among them'
          Assert-WtEqual (Read-WtLimitRun -Run $run).Out 'null' 'What the function returned'
        } finally { Stop-WtLimitCase -Folder $dir -Run $run -Held $held }
      }
    }

    # What fails once the program has run: its exit code cannot be read, or its job cannot be ended.
    foreach ($after in @(
        @('its exit code cannot be read', 'GetExitCodeProcess(process, out code)', 'GetExitCodeProcess(IntPtr.Zero, out code)', '''once'', __DIR__', '60'),
        @('its job cannot be ended', 'TerminateJobObject(job, 1)', 'TerminateJobObject(IntPtr.Zero, 1)', '''stay'', __DIR__, ''first''', '5'))) {
      $afterCopy = $after
      Test-WtCase "CloudWatch (limit run) [W-LIMIT-RUN-TWICE]: Under PowerShell 7, when $($after[0]), a program that has run is not started again: that is thrown, with no warning, and nothing is left running" {
        $dir = New-WtCase -TestHome $testHome
        $run = Start-WtLimitRun -Fault $afterCopy[1, 2] -Call ('try { Say (Invoke-AgentspaceProgramLimited $exe @(' + $afterCopy[3].Replace('__DIR__', (Format-WtCwLiteral $dir)) + ') ' + $afterCopy[4] + ') } catch { [Console]::Out.WriteLine(''threw '' + $_.Exception.GetBaseException().GetType().Name) }')
        try {
          Assert-WtEqual (Complete-WtLimitRun -Run $run) 0 'Exit code of the run'
          $starts = Get-WtLimitStarts -Folder $dir
          Assert-WtEqual $starts.Ran 1 'How often the program ran'
          Assert-WtEqual $starts.Left 0 'Starts still there'
          $said = Read-WtLimitRun -Run $run
          Assert-WtEqual $said.Out 'threw Win32Exception' 'What the function did'
          Assert-WtEqual $said.Err '' 'stderr'
        } finally { Stop-WtLimitCase -Folder $dir -Run $run }
      }
    }

    Test-WtCase "CloudWatch (limit run) [W-LIMIT-RUN-HANDLES]: Under PowerShell 7, the function leaves no handle open, whether the program ends in time, passes its limit or cannot be started, which it throws" {
      $dir = New-WtCase -TestHome $testHome
      $call = @'
function Get-Handles { $me = [Diagnostics.Process]::GetCurrentProcess(); $n = $me.HandleCount; $me.Dispose(); $n }
$threw = 0
foreach ($way in 'ends', 'passes', 'missing') {
    foreach ($i in 0..20) {
        if ($i -eq 1) { [GC]::Collect(); [GC]::WaitForPendingFinalizers(); $before = Get-Handles }
        if ($way -eq 'ends') { [void](Invoke-AgentspaceProgramLimited $exe @('flood', '0') 60) }
        elseif ($way -eq 'passes') { [void](Invoke-AgentspaceProgramLimited $exe @('hold', __DIR__, ('n' + $i)) 0) }
        else { try { [void](Invoke-AgentspaceProgramLimited ($exe + '.no') @('flood', '0') 60) } catch { $threw++ } }
    }
    [GC]::Collect(); [GC]::WaitForPendingFinalizers()
    if ((Get-Handles) - $before -ge 15) { [Console]::Out.WriteLine($way + ': 20 calls left ' + ((Get-Handles) - $before) + ' handles open') }
}
[Console]::Out.WriteLine('threw ' + $threw)
'@
      $run = Start-WtLimitRun -Call $call.Replace('__DIR__', (Format-WtCwLiteral $dir))
      try {
        Assert-WtEqual (Complete-WtLimitRun -Run $run) 0 'Exit code of the run'
        $said = Read-WtLimitRun -Run $run
        Assert-WtEqual $said.Out 'threw 21' 'What the run says of its handles, and how often a program that is not there was thrown'
        Assert-WtEqual (@($said.Err -split ' \| ').Count) 21 ('The warnings, one for each program that is not there: {0}' -f $said.Err)
      } finally { Stop-WtHeldPrograms -Held @($run.Process) }
    }
  }

  # --- The run cases never reach the laptop's service controller ---
  # W-STANDINS is the checker's own plant, made in the test: the control case after the first plants a driver
  # without them, as a copy of a real driver's text, and shows the checker refusing it.
  Test-WtCase 'CloudWatch (driver) [W-STANDINS]: every generated driver defines both Get-Service and Set-Service at its top level, ahead of its try' {
    $null = Get-WtCwRun -State @{}
    $drivers = @($cwRuns.Values | ForEach-Object { $_.Driver })
    Assert-Wt ($drivers.Count -ge 1) 'The run cases MUST have generated at least one driver'
    foreach ($d in $drivers) {
      $problems = @(Get-WtCwDriverStandInProblems -Text (Read-WtText -Path $d))
      Assert-WtEqual ($problems -join ' | ') '' 'The stand-in problems of a generated driver'
    }
  }
  Test-WtCase 'CloudWatch (driver) [control]: the stand-in check refuses a planted driver without Get-Service, without Set-Service, without both, or with them after its try (the plant of W-STANDINS)' {
    $c = Get-WtCwRun -State @{}
    $real = Read-WtText -Path $c.Driver
    Assert-WtEqual (@(Get-WtCwDriverStandInProblems -Text $real).Count) 0 'The real driver, the plant''s base'
    $noGet = Remove-WtCwDriverFunction -Text $real -Name 'Get-Service'
    $noSet = Remove-WtCwDriverFunction -Text $real -Name 'Set-Service'
    $neither = Remove-WtCwDriverFunction -Text $noGet -Name 'Set-Service'
    $getDef = $real.Substring($real.IndexOf('function Get-Service'), $real.IndexOf('function Set-Service') - $real.IndexOf('function Get-Service'))
    $cut = Remove-WtCwDriverFunction -Text $real -Name 'Get-Service'
    $late = $cut.Insert($cut.LastIndexOf('exit 0'), $getDef + "`n")
    Assert-WtEqual (@(Get-WtCwDriverStandInProblems -Text $noGet).Count) 1 'Problems of a driver without Get-Service'
    Assert-WtEqual (@(Get-WtCwDriverStandInProblems -Text $noSet).Count) 1 'Problems of a driver without Set-Service'
    Assert-WtEqual (@(Get-WtCwDriverStandInProblems -Text $neither).Count) 2 'Problems of a driver with neither'
    Assert-WtEqual (@(Get-WtCwDriverStandInProblems -Text $late).Count) 1 'Problems of a driver that defines Get-Service after its try'
  }
  Test-WtCase 'CloudWatch (driver) [control]: every generated driver is given the service name no machine has, never the real one' {
    $null = Get-WtCwRun -State @{}
    foreach ($d in @($cwRuns.Values | ForEach-Object { $_.Driver })) {
      Assert-WtEqual (Get-WtCwDriverService -Text (Read-WtText -Path $d)) $cwTestService 'The service name a generated driver assigns'
    }
  }
  Test-WtCase 'CloudWatch (driver) [control]: the service-name check refuses a planted driver given the real name, or none' {
    $c = Get-WtCwRun -State @{}
    $real = Read-WtText -Path $c.Driver
    $realName = Get-WtPinConstant -Ast (Get-WtScriptAst -Name 'install.ps1') -Name 'install.ps1' -Variable 'cloudWatchService'
    Assert-WtEqual $realName 'AmazonCloudWatchAgent' 'install.ps1''s $cloudWatchService'
    $planted = $real.Replace('$cloudWatchService = ' + (Format-WtCwLiteral $cwTestService), '$cloudWatchService = ' + (Format-WtCwLiteral $realName))
    Assert-Wt ($planted -cne $real) 'The plant MUST change the driver'
    Assert-WtEqual (Get-WtCwDriverService -Text $planted) $realName 'The planted driver''s service name'
    Assert-Wt ((Get-WtCwDriverService -Text $planted) -cne $cwTestService) 'A driver given the real name MUST differ from the test name'
    $none = $real.Replace('$cloudWatchService = ' + (Format-WtCwLiteral $cwTestService), '')
    Assert-WtEqual (Get-WtCwDriverService -Text $none) $null 'The planted driver without the assignment'
  }

  Test-WtCase 'Seam: Nothing was written outside the throwaway home' { Assert-WtRealMarkUnchanged -Before $realBefore }
} finally {
  if ($null -ne $script:ps7Server) { $script:ps7Server.Dispose() }
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
