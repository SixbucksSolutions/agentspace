#Requires -Version 7
# RFC 2119 keywords. D262 P2 (#0732), run on Windows with the real binary streams of a pwsh process.
# Each stand-in MUST listen on a fresh loopback port alone. No request starts a command on the other side.
# box/tests/test_agentspace_line.py cuts every frame, with the same cases for this program and Linux's.
param([string]$ScriptDir = '', [string]$Only = '')

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only
$scriptPath = Join-Path (Resolve-WtScriptDir $ScriptDir) 'agentspace.ps1'
$testHome = New-WtHome

function Assert-WtLineBytes {
  param([IO.Stream]$Wire, [byte[]]$Expected)
  $actual = [byte[]]::new($Expected.Length)
  $Wire.ReadExactly($actual, 0, $actual.Length)
  Assert-Wt (Test-WtBytesEqual $actual $Expected) 'The client sent the wrong bytes'
}

function Start-WtRequest {
  param([IO.Stream]$Wire)
  $Wire.Write([byte[]]@(107,0,0,0,0)) # k
  Assert-WtLineBytes $Wire @(105,0,0,0,0) # The one empty i that starts the command
}

# Read the input as frames. In the ssh case echo each one immediately. The caller checks all the returned
# bytes together, which also checks that the client sent the right input for each frame.
function Read-WtLineInput {
  param([IO.Stream]$Wire, [byte[]]$Expected, [Diagnostics.Process]$ChildProcess)
  $header = [byte[]]::new(5)
  $bytes = [byte[]]::new($Expected.Length)
  $offset = 0
  if ($ChildProcess) { $write = $ChildProcess.StandardInput.BaseStream.WriteAsync($Expected, 0, $Expected.Length) }
  while ($offset -lt $Expected.Length) {
    $Wire.ReadExactly($header, 0, 5)
    Assert-WtEqual $header[0] 105 'Input kind'
    $size = [Net.IPAddress]::NetworkToHostOrder([BitConverter]::ToInt32($header, 1))
    Assert-Wt ($size -gt 0 -and $size -le 65536 -and $size -le $Expected.Length - $offset) 'Wrong input length'
    $Wire.ReadExactly($bytes, $offset, $size)
    if ($ChildProcess) {
      $header[0] = 111 # o
      $Wire.Write($header, 0, 5)
      $Wire.Write($bytes, $offset, $size)
    }
    $offset += $size
  }
  Assert-Wt (Test-WtBytesEqual $bytes $Expected) 'Input bytes changed'
  if ($ChildProcess) {
    Assert-Wt ($write.Wait(15000)) 'Input pipe did not drain'
    $ChildProcess.StandardInput.Close()
  }
  Assert-WtLineBytes $Wire @(101,0,0,0,0) # e
}

# Start-ConformanceProcess closes stdin and waits before it returns, so here the same environment and
# the same redirections go on a process held while the stand-in answers it. Only a failed test ends it.
function Invoke-WtLine {
  param([string[]]$Words, [string]$Request, [scriptblock]$Answer, [int]$Code,
        [byte[]]$OutBytes = @(), [byte[]]$ErrBytes = @(), [switch]$ByName, [switch]$Closed)
  $listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
  $client = $null
  $child = $null
  $stdout = [IO.MemoryStream]::new()
  $stderr = [IO.MemoryStream]::new()
  try {
    $listener.Start()
    $seam = @{
      AGENTSPACE_LINE_PORT = [string]$listener.LocalEndpoint.Port
      PATH = $testHome.GuardBin + ';' + $env:PATH
      WT_LINE_SOURCE = $scriptPath
    }
    $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override $seam
    $info = [Diagnostics.ProcessStartInfo]::new($script:WtPwsh)
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.WorkingDirectory = $testHome.UserProfile
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    foreach ($key in $childEnv.Keys) {
      if ($null -eq $childEnv[$key]) { [void]$info.Environment.Remove($key) }
      else { $info.Environment[$key] = [string]$childEnv[$key] }
    }
    $launch = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass')
    if ($ByName) { $launch += @('-Command', '& $env:WT_LINE_SOURCE lease list; exit $LASTEXITCODE') }
    else { $launch += @('-File', $scriptPath) + $Words }
    foreach ($word in $launch) { $info.ArgumentList.Add($word) }
    $child = [Diagnostics.Process]::Start($info)
    if ($Closed) {
      $child.StandardOutput.Close()
      $outTask = [Threading.Tasks.Task]::CompletedTask
    } else { $outTask = $child.StandardOutput.BaseStream.CopyToAsync($stdout) }
    $errTask = $child.StandardError.BaseStream.CopyToAsync($stderr)
    if ($Answer) {
      $accept = $listener.AcceptTcpClientAsync()
      Assert-Wt ($accept.Wait(30000)) 'The client never connected'
      $client = $accept.Result
      $wire = $client.GetStream()
      $wire.ReadTimeout = 30000
      $wire.WriteTimeout = 30000
      Assert-WtLineBytes $wire ($script:WtUtf8.GetBytes($Request + [char]10))
      & $Answer $wire $child
      $client.Dispose()
    }
    Assert-Wt ($child.WaitForExit(30000)) 'The client did not exit'
    Assert-Wt ($outTask.Wait(15000) -and $errTask.Wait(15000)) 'Output pipes did not drain'
    Assert-WtEqual $child.ExitCode $Code 'Exit code'
    Assert-Wt (Test-WtBytesEqual $stdout.ToArray() $OutBytes) 'Wrong stdout bytes'
    Assert-Wt (Test-WtBytesEqual $stderr.ToArray() $ErrBytes) 'Wrong stderr bytes'
    Assert-Wt (-not $listener.Pending()) 'Unexpected connection or retry'
  } finally {
    if ($client) { $client.Dispose() }
    $listener.Stop()
    if ($child) {
      if (-not $child.HasExited) { $child.Kill($true); [void]$child.WaitForExit(10000) }
      $child.Dispose()
    }
    $stdout.Dispose()
    $stderr.Dispose()
  }
}

try {
  Assert-WtScriptExists -Path $scriptPath
  $realBefore = Get-WtRealMark
  $list = '{"v":1,"args":["lease","list"]}'
  $ssh = '{"v":1,"ssh":{"host":"builder","command":"cat"}}'

  Test-WtCase 'SSH echoes 100 MiB through native pipes and keeps stderr separate' {
    $payload = [byte[]]::new(100MB)
    [Random]::new(732).NextBytes($payload)
    Invoke-WtLine -Words ssh,builder,cat -Request $ssh -Code 213 -OutBytes $payload -ErrBytes @(255,0,13,10) -Answer {
      param($wire, $childProcess)
      Start-WtRequest $wire
      $wire.Write([byte[]]@(114,0,0,0,4,255,0,13,10))
      Read-WtLineInput $wire $payload $childProcess
      $wire.Write([byte[]]@(107,0,0,0,0,120,0,0,0,4,0,0,0,213))
    }
  }
  Test-WtCase 'SSH can finish while the input pipe is still open' {
    Invoke-WtLine -Words ssh,builder,cat -Request $ssh -Code 3 -Answer {
      param($wire)
      Start-WtRequest $wire
      $wire.Write([byte[]]@(120,0,0,0,4,0,0,0,3))
    }
  }
  Test-WtCase 'A closed local output pipe ends quietly' {
    Invoke-WtLine -Words lease,list -Request $list -Code 1 -Closed -Answer {
      param($wire)
      Start-WtRequest $wire
      Assert-WtLineBytes $wire @(101,0,0,0,0)
      $wire.Write([byte[]]@(111,0,0,0,1,65))
      Assert-WtEqual $wire.ReadByte() -1 'The writer did not end'
    }
  }
  Test-WtCase 'An exit of 256 cannot become success' {
    Invoke-WtLine -Words lease,list -Request $list -Code 1 -Answer {
      param($wire)
      Start-WtRequest $wire
      Assert-WtLineBytes $wire @(101,0,0,0,0)
      $wire.Write([byte[]]@(120,0,0,0,4,0,0,1,0))
    }
  }
  Test-WtCase 'A command called from PowerShell passes the exit code back to its caller' {
    Invoke-WtLine -ByName -Request $list -Code 37 -Answer {
      param($wire)
      Start-WtRequest $wire
      Assert-WtLineBytes $wire @(101,0,0,0,0)
      $wire.Write([byte[]]@(120,0,0,0,4,0,0,0,37))
    }
  }
  Test-WtCase 'The plan with a space in its name goes as bytes for either spelling' {
    $plan = [byte[]]::new(262144)
    [Random]::new(643).NextBytes($plan)
    Write-WtBytes -TestHome $testHome -Path (Join-Path $testHome.UserProfile 'my plan') -Bytes $plan
    foreach ($spelling in @(@('--plan', 'my plan'), @('--plan=my plan'))) {
      Invoke-WtLine -Words (@('lease','create') + $spelling) -Request '{"v":1,"args":["lease","create","--plan","-"]}' -Code 0 -Answer {
        param($wire)
        Start-WtRequest $wire
        Read-WtLineInput $wire $plan
        $wire.Write([byte[]]@(120,0,0,0,4,0,0,0,0))
      }
    }
  }
  Test-WtCase 'A missing plan fails locally without a connection' {
    $message = $script:WtUtf8.GetBytes('agentspace: The plan file could not be read.' + [char]10)
    Invoke-WtLine -Words lease,create,--plan,missing -Code 2 -ErrBytes $message
  }
  Test-WtCase 'A cut before permission says that nothing was done' {
    $message = $script:WtUtf8.GetBytes('agentspace: The laptop does not answer. Nothing was done. It may be asleep, or have no connection to this host yet: try again in a minute.' + [char]10)
    Invoke-WtLine -Words lease,list -Request $list -Code 69 -ErrBytes $message -Answer {
      param($wire)
      $wire.Write([byte[]]@(107,0,0,0))
    }
  }
  Test-WtCase 'A cut inside the last frame warns that the command may have run' {
    $message = $script:WtUtf8.GetBytes('agentspace: The connection to the laptop was lost before the answer was whole. The command may have run, or may still run.' + [char]10)
    Invoke-WtLine -Words ssh,builder,cat -Request $ssh -Code 75 -ErrBytes $message -Answer {
      param($wire)
      Start-WtRequest $wire
      $wire.Write([byte[]]@(120,0,0,0,4,0,0,0))
    }
  }
  Test-WtCase 'Seam: Nothing was written outside the throwaway home' { Assert-WtRealMarkUnchanged -Before $realBefore }
} finally {
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
