//! The operator's own text for each Windows step (docs/operator.md, Windows hosts; D34).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! operator.md says what each remote step MUST do, never its text, and this module is that text,
//! written from the page alone. Every script here but the patch check's, the horizon's and the GPU
//! setup's, which go by Run Command, runs under Windows PowerShell 5.1, wrapped in the encoded form
//! by the caller or by [`crate::encoded::remote_command`], and MUST NOT assume Git Bash or
//! PowerShell 7 (operator.md, What a Windows host is: every operator step before the bootstrap ends
//! works under Windows PowerShell 5.1). Each starts in the login user's profile folder and builds its paths from
//! `$HOME` (The remote command on Windows). Each script's lines end in LF alone.
//!
//! **Each script that goes by the encoded form to Windows PowerShell 5.1 MUST start with the header
//! of [`plain_errors`]** (#0556), but the push, which writes its own short and silent one after its
//! `using` lines. Under 5.1 an error record or a progress record reaches a piped stderr as XML
//! ([`crate::encoded`]), so a script MUST NOT leave one to be written: **a step that fails says why
//! on one line of stderr**, written by `[Console]::Error.WriteLine`, the push alone excepted, since
//! it says nothing before its hash line. The proof script goes to PowerShell 7 and starts with two
//! lines of its own.

use agentspace_operator_api::{DiskStep, GpuPart, GpuSetup};
use sha2::{Digest, Sha256};

use std::net::Ipv4Addr;

/// The folder of the host agent's files and its state, on the host.
pub const PROGRAM_DATA: &str = r"C:\ProgramData\agentspace";

/// Windows PowerShell 5.1, by its full path from the system folder, so no `PATH` decides which
/// PowerShell runs a staged script.
const WINDOWS_POWERSHELL: &str = r#"& "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File"#;

/// The header of a script for Windows PowerShell 5.1: its first three lines, each ending in LF
/// (#0556). `what` names the step, as `Growing the C: partition`; a `'` in it is doubled, as
/// PowerShell's single quotes want.
///
/// - **Progress is off**, so no cmdlet makes a progress record.
/// - **A cmdlet's error ends the script**, so none is written as a record and passed over. A call
///   that MAY fail MUST name its own `-ErrorAction`.
/// - **The trap takes every error that no `try`/`catch` of the script takes**: it writes
///   `<what> failed: <reason>` on stderr, the reason being the error's own message made one line,
///   and exits 1.
///
/// The trap, a `try`/`catch` and progress off each gave plain text alone under 5.1 on 2026-12-26.
/// The preference line and the `-replace` were not part of that measurement.
pub fn plain_errors(what: &str) -> String {
    let what = what.replace('\'', "''");
    format!(
        "$ProgressPreference = 'SilentlyContinue'\n\
         $ErrorActionPreference = 'Stop'\n\
         trap {{ [Console]::Error.WriteLine('{what} failed: ' + ($_.Exception.Message -replace '\\s+', ' ')); exit 1 }}\n"
    )
}

/// Bootstrap on a Windows host, step 3: run `<home>\.agentspace-bootstrap.ps1` under Windows
/// PowerShell 5.1 with `-File`, never prompting, to its end, remove the copy whatever its
/// status, and exit with the script's status. A run that could not start at all says why on one
/// line of stderr, removes the copy all the same, and exits 1. A removal that fails changes nothing,
/// so it is in a `try` of its own, out of the header's trap.
pub fn bootstrap_run() -> String {
    let header = plain_errors("Starting the bootstrap");
    format!(
        "{header}\
         $f = Join-Path $HOME '.agentspace-bootstrap.ps1'\n\
         try {{\n\
         {WINDOWS_POWERSHELL} $f\n\
         }} catch {{\n\
         [Console]::Error.WriteLine('Starting the bootstrap failed: ' + ($_.Exception.Message -replace '\\s+', ' '))\n\
         }}\n\
         $c = $LASTEXITCODE\n\
         try {{ Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue }} catch {{}}\n\
         if ($null -eq $c) {{ $c = 1 }}\n\
         exit $c\n"
    )
}

/// Sync on a Windows host, row 1: remove `<home>\.agentspace-system` and everything in it. A
/// folder that is not there is not an error; exit 0 only when it is gone, and otherwise say on
/// stderr the first error of the removal.
pub fn clear_staging() -> String {
    plain_errors("Removing the old staging folder") + CLEAR_STAGING
}

/// [`clear_staging`]'s lines after its header. A `Test-Path` that cannot look answers no, as it did
/// before the header made a cmdlet's error end the script.
const CLEAR_STAGING: &str = "$d = Join-Path $HOME '.agentspace-system'\n\
if (Test-Path -LiteralPath $d -ErrorAction SilentlyContinue) { Remove-Item -LiteralPath $d -Recurse -Force -ErrorAction SilentlyContinue -ErrorVariable e }\n\
if (Test-Path -LiteralPath $d -ErrorAction SilentlyContinue) {\n\
$why = if ($e) { $e[0].Exception.Message } else { 'it is still there' }\n\
[Console]::Error.WriteLine('Removing the old staging folder failed: ' + ($why -replace '\\s+', ' '))\n\
exit 1\n\
}\n\
exit 0\n";

/// Sync on a Windows host, row 4: run `<home>\.agentspace-system\install.ps1` under Windows
/// PowerShell 5.1 with `-File`, never prompting; then, only if it exited 0, remove the staging
/// folder. Exit with the install's status, or the removal's. A failed install says its own words,
/// and the step adds none; an install that could not start, and a removal that fails after it,
/// each say so on one line of stderr.
///
/// The removal is in a `try` of its own, so that an error that ends it is not told by the header's
/// trap as a start of the install.
pub fn install() -> String {
    let header = plain_errors("Starting the install");
    format!(
        "{header}\
         $d = Join-Path $HOME '.agentspace-system'\n\
         {WINDOWS_POWERSHELL} (Join-Path $d 'install.ps1')\n\
         $c = $LASTEXITCODE\n\
         if ($null -eq $c) {{ exit 1 }}\n\
         if ($c -ne 0) {{ exit $c }}\n\
         try {{ Remove-Item -LiteralPath $d -Recurse -Force -ErrorAction SilentlyContinue -ErrorVariable e }} catch {{ $e = @($_) }}\n\
         if (Test-Path -LiteralPath $d -ErrorAction SilentlyContinue) {{\n\
         $why = if ($e) {{ $e[0].Exception.Message }} else {{ 'it is still there' }}\n\
         [Console]::Error.WriteLine('The install succeeded, but its staging folder could not be removed: ' + ($why -replace '\\s+', ' '))\n\
         exit 1\n\
         }}\n\
         exit 0\n"
    )
}

/// Sync on a Windows host, row 5: make sure `<home>\.claude` exists. A folder already there is
/// not an error, and its access rules are left as they are; a new one takes its parent's. A
/// failure says why on stderr, though `sync` does not check this step's status.
pub fn make_claude_folder() -> String {
    plain_errors("Making the .claude folder") + MAKE_CLAUDE_FOLDER
}

/// [`make_claude_folder`]'s lines after its header.
const MAKE_CLAUDE_FOLDER: &str = "try { [void][IO.Directory]::CreateDirectory((Join-Path $HOME '.claude')) } catch {\n\
[Console]::Error.WriteLine('Making the .claude folder failed: ' + ($_.Exception.Message -replace '\\s+', ' '))\n\
exit 1\n\
}\n\
exit 0\n";

/// Sync on a Windows host, row 8: install `<home>\.agentspace-localswim.exe` as
/// `C:\ProgramData\agentspace\localswim\localswim.exe`, creating the folder. A copy that is there,
/// which may be running, is moved aside first to `localswim.exe.old`, since Windows refuses to
/// replace a running program but lets it be renamed; `localswim.exe.old` is removed when it can
/// be, its failure ignored. Then, only if the install succeeded, the staged copy is removed. Exits
/// non-zero if either failed.
///
/// An old copy that cannot be removed, because it is still running from an earlier move, leaves
/// no name to move the current copy to; the current copy is then replaced in place, which works
/// when it is not running and fails the step when it is. A copy that fails after the move puts
/// the moved copy back.
///
/// Each failure says why on stderr. The copy's reason is kept before the moved copy is put back,
/// since that `try` has a `$_` of its own.
pub fn install_localswim() -> String {
    plain_errors("Installing the localswim CLI") + INSTALL_LOCALSWIM
}

/// [`install_localswim`]'s lines after its header.
const INSTALL_LOCALSWIM: &str = "$s = Join-Path $HOME '.agentspace-localswim.exe'\n\
$t = 'C:\\ProgramData\\agentspace\\localswim\\localswim.exe'\n\
$o = 'C:\\ProgramData\\agentspace\\localswim\\localswim.exe.old'\n\
try {\n\
[void][IO.Directory]::CreateDirectory('C:\\ProgramData\\agentspace\\localswim')\n\
if ([IO.File]::Exists($t)) {\n\
Remove-Item -LiteralPath $o -Force -ErrorAction SilentlyContinue\n\
if ([IO.File]::Exists($o)) { [IO.File]::Copy($s, $t, $true) } else { [IO.File]::Move($t, $o); [IO.File]::Copy($s, $t) }\n\
} else { [IO.File]::Copy($s, $t) }\n\
} catch {\n\
$why = $_.Exception.Message\n\
if (-not [IO.File]::Exists($t) -and [IO.File]::Exists($o)) { try { [IO.File]::Move($o, $t) } catch {} }\n\
[Console]::Error.WriteLine('Installing the localswim CLI failed: ' + ($why -replace '\\s+', ' '))\n\
exit 1\n\
}\n\
Remove-Item -LiteralPath $o -Force -ErrorAction SilentlyContinue\n\
try { Remove-Item -LiteralPath $s -Force } catch {\n\
[Console]::Error.WriteLine('The localswim CLI was installed, but its staged copy could not be removed: ' + ($_.Exception.Message -replace '\\s+', ' '))\n\
exit 1\n\
}\n\
exit 0\n";

/// The patch check's command, as operator.md gives it (The patch run and its restart rule; pin
/// P18): the check under PowerShell 7 by its full path, run by Run Command's Windows PowerShell
/// 5.1. Not the encoded form; the caller sends it as a JSON value of `--parameters`.
pub const PATCH_CHECK: &str = r"& 'C:\Program Files\PowerShell\7\pwsh.exe' -NoProfile -NonInteractive -File C:\ProgramData\agentspace\agentspace-patch-check.ps1";

/// The horizon command (The horizon on a Windows host; pins P12, P16 and P17), one line, run by
/// Run Command under Windows PowerShell 5.1 as SYSTEM, never prompting: make
/// `C:\ProgramData\agentspace` when it is missing; write the digits then one LF, never a CR, to a
/// temporary file there with `[IO.File]::WriteAllText`; move it over `lease-horizon`, replacing
/// it; exit 0 only when all three succeeded, and 1 at the first that fails. The digits stand as
/// one word of their own, a space on each side. Not the encoded form, so the digits stay
/// readable; the caller sends it as a JSON value of `--parameters`.
///
/// `[IO.File]::WriteAllText` with no encoding writes UTF-8 with no byte order mark, so the file's
/// bytes are the digits and `0x0A` alone. A horizon past PowerShell's largest integer is read as a
/// decimal, whose text is still its digits.
pub fn horizon(horizon: u64) -> String {
    format!(
        "$ErrorActionPreference = 'Stop'; try {{ $d = '{PROGRAM_DATA}'; $f = $d + '\\lease-horizon'; \
         $t = $f + '.new'; $h = {horizon} ; [void][IO.Directory]::CreateDirectory($d); \
         [IO.File]::WriteAllText($t, [string]$h + [char]10); \
         if ([IO.File]::Exists($f)) {{ [IO.File]::Replace($t, $f, [NullString]::Value) }} else {{ [IO.File]::Move($t, $f) }} \
         }} catch {{ exit 1 }}; exit 0"
    )
}

/// Grow on a Windows host, step 3's remote step, as `agent`, never prompting: extend the `C:`
/// partition to the largest size the disk supports for it, which grows its NTFS filesystem with
/// it, a partition already at that size being no error; only if that succeeded, print the `C:`
/// volume's size and free space in GiB; exit non-zero if either failed, 0 otherwise.
///
/// A partition within 1 MiB of its largest size counts as already there, since Windows refuses a
/// resize smaller than its own alignment.
pub fn grow() -> String {
    plain_errors("Growing the C: partition") + GROW
}

/// [`grow`]'s lines after its header.
const GROW: &str = "try {\n\
$p = Get-Partition -DriveLetter C\n\
$m = (Get-PartitionSupportedSize -DriveLetter C).SizeMax\n\
if ($m -gt $p.Size + 1MB) { Resize-Partition -DriveLetter C -Size $m }\n\
} catch {\n\
[Console]::Error.WriteLine('Growing the C: partition failed: ' + ($_.Exception.Message -replace '\\s+', ' '))\n\
exit 1\n\
}\n\
try {\n\
$v = Get-Volume -DriveLetter C\n\
[Console]::Out.WriteLine([string]::Format([Globalization.CultureInfo]::InvariantCulture, 'C: {0:0.0} GiB, {1:0.0} GiB free', ($v.Size / 1GB), ($v.SizeRemaining / 1GB)))\n\
} catch {\n\
[Console]::Error.WriteLine('Reading the C: volume failed: ' + ($_.Exception.Message -replace '\\s+', ' '))\n\
exit 1\n\
}\n\
exit 0\n";

/// The disk step's remote step (operator.md, disk; D206 E2 to E5), as `agent`, never prompting: run
/// `agentspace-disk.ps1`, which holds every check, under PowerShell 7 by its full path, and exit with
/// its status. A host that has not been synced since the script was added has none: one line on
/// stderr says so, and it exits 1. A PowerShell 7 that could not start says why by the header's
/// trap, and exits 1.
///
/// It runs no cmdlet. Found live (#0546): given `-EncodedCommand` with its stderr on a pipe, Windows
/// PowerShell 5.1 wrote a progress record as CLIXML, the one of its own first module load included,
/// under a header line, and a PowerShell 7 that ran the operator then read the host's one line as
/// broken XML and showed an error in its place.
///
/// `None` for a volume or a letter that is not in its form, since each goes inside the script and is
/// refused rather than quoted, and for a name's check and a rename, since a Windows disk has a letter alone.
pub fn disk(step: DiskStep<'_>) -> Option<String> {
    let (DiskStep::SetUp { volume, name, .. } | DiskStep::Release { volume, name, .. }) = step
    else {
        return None;
    };
    let in_form = volume.strip_prefix("vol-").is_some_and(|hex| {
        !hex.is_empty()
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    });
    if !in_form || !matches!(name, "D" | "E" | "F" | "G") {
        return None;
    }
    let arguments = match step {
        DiskStep::SetUp { gib, .. } => format!("-SetUp -Volume {volume} -Letter {name} -GiB {gib}"),
        _ => format!("-Release -Volume {volume}"),
    };
    let header = plain_errors("Starting the disk step");
    Some(format!(
        "{header}\
         $f = '{PROGRAM_DATA}\\agentspace-disk.ps1'\n\
         if (-not [IO.File]::Exists($f)) {{\n\
         [Console]::Error.WriteLine('agentspace-disk.ps1 is not on this host; run agentspace-operator sync first')\n\
         exit 1\n\
         }}\n\
         & 'C:\\Program Files\\PowerShell\\7\\pwsh.exe' -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $f {arguments}\n\
         $c = $LASTEXITCODE\n\
         if ($null -eq $c) {{ $c = 1 }}\n\
         exit $c\n"
    ))
}

/// The push's remote half (The token push to a Windows host; What the host does, steps 1 to 8),
/// under Windows PowerShell 5.1, with `zone` already checked by the zone's pattern, or empty for
/// no zone. The zone travels inside the script, in single quotes, which the pattern keeps out of
/// it; the token arrives on stdin alone and is never written to stdout or stderr.
///
/// 1. Reads at most three lines from stdin, a byte at a time, stops at once at the end of input and
///    stops reading after 30 seconds.
/// 2. Removes every CR, then a UTF-8 byte order mark at the start of the first line only, then
///    drops every line left empty. The three are counted before the empty ones are dropped.
/// 3. Accepts two lines or three, each ending in LF: first the two, one starting `LOCALSWIM_URL=`
///    and one starting `LOCALSWIM_TOKEN=`, each followed by at least one character, in either
///    order; then, when there is a third, `GITHUB_TOKEN=` and one or more ASCII letters, digits and
///    underscores, compared case-sensitively. Anything else is refused whole.
/// 4. Puts the project's GitHub token in gh's own sign-in file,
///    `<home>\.config\agentspace\gh\hosts.yml` (D206 K; #0551), or takes it out:
///    - **With a third line**, the file becomes exactly three lines, `github.com:`,
///      `    oauth_token: <token>` and `    git_protocol: https`, each ending in LF, whatever it
///      held, and is read back. It, its temporary file and the folder, when the script makes it,
///      are open to the running user, `BUILTIN\Administrators` and SYSTEM alone.
///      A marker, `pushed` in the same folder, which holds no token, is written first with the same
///      rules: it says that the sign-in file there is a push's, whatever gh or a person makes of it
///      later.
///    - **With two lines**, the file is deleted when the marker is there, whatever it holds, and
///      then the marker. With no marker the file is a sign-in made by hand, and is left.
///    - **With either**, a temporary file that a push killed half way left, of this file or of
///      `bot.env`, is deleted first, once it is 5 seconds old, so that no push running at the same
///      moment loses its own; one that cannot be deleted fails the push. The pattern asks for the dash that every GUID has, since
///      Windows' own matching takes `hosts.yml.*` to cover `hosts.yml` itself.
///
///    `install.ps1` has `GH_CONFIG_DIR` name that folder. On a host whose install is older the file
///    is written all the same, and nothing reads it yet.
/// 5. Writes the two `LOCALSWIM_` lines to `<home>\.config\localswim\bot.env`. It, its temporary
///    file and the folder, when the script makes it, are open to the running user and
///    `BUILTIN\Administrators` alone.
/// 6. Prints the SHA-256 of `bot.env`'s bytes and the third line's, so of the content as it was
///    sent: 64 lowercase hex digits, two spaces and `-`.
/// 7. With a zone, sets it with `Set-TimeZone -Id`, giving up after 5 seconds and killing a
///    setter still running 1 second later, then prints `zone <zone>` or `zone-failed`, and exits
///    0 whatever the zone did.
/// 8. Without a zone, exits 0 once the hash is printed. Every failure before the hash line prints
///    nothing, leaves no temporary file and exits 1.
///
/// Its header is [`plain_errors`]' written short, and **its trap MUST stay silent**, since a token
/// is near (#0556): an error that no `catch` takes exits 1 and writes nothing.
///
/// **Each file is written to a new temporary file of its own in its own folder**, a name no other run
/// uses, born with its rules, and replaces the old one in one step. The rules are inheritance off and
/// full control for each account named, and nothing else. A folder that exists is used as it is. An
/// old file is given the rules first, since the replace keeps the replaced file's. `hosts.yml` comes
/// before `bot.env`, so a failure between the two leaves the new `hosts.yml` beside the old
/// `bot.env`, with no hash line, and the laptop pushes again.
///
/// A setter still running at 5 seconds is asked to stop, and one still running 1 second later is
/// killed: the script prints `zone-failed` and ends its own process with `[Environment]::Exit(0)`,
/// since a plain `exit` waits for the setter's thread to end. Whether Windows PowerShell 5.1 as
/// the login shell passes the push's stdin on is T05-S02's to measure (operator.md, What T05-S02
/// measures).
pub fn push(zone: &str) -> String {
    let zone_part = if zone.is_empty() {
        String::new()
    } else {
        PUSH_ZONE.replace("<ZONE>", zone)
    };
    format!("{PUSH}{zone_part}exit 0\n")
}

/// The push's script up to its hash line, steps 1 to 6. It is written short, `using namespace`
/// in place of full type names and one or two letters per variable, since the encoded form of
/// the script and a 64-character zone MUST fit 8,191 characters with at least 40 to spare
/// (#0551, H9). PowerShell's names are case-insensitive, so no two variables differ by case alone.
///
/// - The bytes read are kept as ISO 8859-1 text, one character for each byte, so a line goes back
///   to exactly the bytes it came as.
/// - `$m` holds the content's parts: 1 the two `LOCALSWIM_` lines, 2 the third line, and 3 its
///   token. The pattern is the whole of step 3, but for the last line's LF, which `$c` tells.
/// - `Save-File` makes a file born with its rules, writes it and puts it in place, for both files;
///   its `finally` removes the temporary file, which is gone already once it was put in place.
/// - `$o` is the marker, and `$z` the three accounts of the folder it and `hosts.yml` are in.
/// - Files are compared with `Equals`, by each character: `-ceq` passes over some of them.
const PUSH: &str = r#"using namespace System.Security.AccessControl
using namespace System.Security.Principal
using namespace System.IO
$ProgressPreference=0
$ErrorActionPreference='Stop'
trap{exit 1}
$hm=$HOME
$f="$hm\.config\localswim\bot.env"
$g="$hm\.config\agentspace\gh"
$v="$g\hosts.yml"
$o="$g\pushed"
$y="github.com:`n    oauth_token: {0}`n    git_protocol: https`n"
$e=[Text.Encoding]::GetEncoding(28591)
function Read-File($p){$e.GetString([File]::ReadAllBytes($p))}
function Save-File($p,$s,$u){
$n=$e.GetBytes($s)
$d=[Path]::GetDirectoryName($p)
$ds=[DirectorySecurity]::new();$ds.SetAccessRuleProtection($true,$false)
$fs=[FileSecurity]::new();$fs.SetAccessRuleProtection($true,$false)
foreach($j in $u){$ds.AddAccessRule([FileSystemAccessRule]::new($j,'FullControl','ContainerInherit,ObjectInherit','None','Allow'))
$fs.AddAccessRule([FileSystemAccessRule]::new($j,'FullControl','Allow'))}
if(![Directory]::Exists($d)){[void][Directory]::CreateDirectory([Path]::GetDirectoryName($d))
[void][Directory]::CreateDirectory($d,$ds)}
$t="$p."+[guid]::NewGuid()
try{$x=[File]::Create($t,4096,'None',$fs);try{$x.Write($n,0,$n.Length)}finally{$x.Close()}
if([File]::Exists($p)){[File]::SetAccessControl($p,$fs);[File]::Replace($t,$p,[NullString]::Value)}else{[File]::Move($t,$p)}
}finally{[File]::Delete($t)}}
try{
$i=[Console]::OpenStandardInput();$b=[byte[]]::new(1)
$q=$c='';$l=0
$w=[Diagnostics.Stopwatch]::StartNew()
while($l -lt 3){
$k=30000-$w.ElapsedMilliseconds
if($k -le 0){break}
$a=$i.ReadAsync($b,0,1)
if(-not $a.Wait([int]$k) -or $a.Result -lt 1){break}
if($b[0] -eq 10){if(!$l){$c=$c -creplace '^\xEF\xBB\xBF'}
if($c){$q+="$c`n"}
$c='';$l++}elseif($b[0] -ne 13){$c+=[char]$b[0]}
}
if($c -or $q -cnotmatch '\A(LOCALSWIM_URL=.+\nLOCALSWIM_TOKEN=.+\n|LOCALSWIM_TOKEN=.+\nLOCALSWIM_URL=.+\n)(GITHUB_TOKEN=([A-Za-z0-9_]+)\n)?\z'){exit 1}
$m=$matches
$me=[WindowsIdentity]::GetCurrent().User
$ad=[NTAccount]'BUILTIN\Administrators'
$h=$y -f $m[3]
dir "$v.*-*","$f.*-*" -ea 0|?{$_.LastWriteTime -lt (Get-Date).AddSeconds(-5)}|%{$_.Delete()}
if($m[2]){$z=$me,$ad,[SecurityIdentifier]'S-1-5-18'
Save-File $o 'agentspace' $z
Save-File $v $h $z
if(!$h.Equals((Read-File $v))){exit 1}
}elseif([File]::Exists($o)){[File]::Delete($v);[File]::Delete($o)}
Save-File $f $m[1] ($me,$ad)
$r=[Security.Cryptography.SHA256]::Create().ComputeHash($e.GetBytes((Read-File $f)+$m[2]))
[Console]::Out.Write((-join($r|%{$_.ToString('x2')}))+"  -`n")
}catch{exit 1}
"#;

/// The push's step 7, appended only when a zone is given, `<ZONE>` standing for the checked zone:
/// `Set-TimeZone -Id <zone>` in a runspace of its own, given up after 5 seconds and killed with the
/// process 1 second later, then `zone <zone>` or `zone-failed`. With no zone the script holds no
/// `Set-TimeZone` at all.
const PUSH_ZONE: &str = r#"$ok=$false;$z=$false
try{$p=[PowerShell]::Create().AddScript('param($n) Set-TimeZone -Id $n -ErrorAction Stop').AddArgument('<ZONE>');$a=$p.BeginInvoke()
if($a.AsyncWaitHandle.WaitOne(5000)){[void]$p.EndInvoke($a);$ok=!$p.HadErrors}else{[void]$p.BeginStop($null,$null);$z=!$a.AsyncWaitHandle.WaitOne(1000)}}catch{}
if($ok){[Console]::Out.Write("zone <ZONE>`n")}else{[Console]::Out.Write("zone-failed`n")}
if($z){[Console]::Out.Flush();[Environment]::Exit(0)}
"#;

/// The GPU setup's command of one part (D206 N2, N3): `script`, a file of [`PROGRAM_DATA`], run with
/// `arguments` under PowerShell 7 by its full path, its exit code and last line printed as the one line
/// `agentspace-result <code> <line>`. Run by Run Command under Windows PowerShell 5.1 as SYSTEM, never
/// prompting. Not the encoded form; the caller sends it as a JSON value of `--parameters`.
///
/// - **It MUST exit 0 whatever the script did.** The SSM Agent takes a command that exits 3010 as an
///   order to restart the host and run the command again, so the script's own code is only printed.
/// - `<code>` is the script's exit code, or `none` when it did not start: PowerShell 7 or the script is
///   not there, or another install did not end in time.
/// - `<line>` is the last line that is not blank of its stdout, or of its stderr when its stdout has
///   none, its color sequences dropped, each control character made a space and every other character
///   outside ASCII a `?`, at most 300 characters.
/// - **The script writes to two files, and its own process alone is waited for.** It is started through
///   the Windows shell, which hands down none of this command's own handles, so that a program an install
///   leaves running cannot hold this command open.
/// - With `install` it first does what [`GPU_INSTALL_FIRST`] says.
/// - **It MUST NOT hold two braces in a row**, which Run Command reads as a parameter of its own.
fn gpu_part(script: &str, arguments: &str, install: bool) -> String {
    GPU_PART
        .replace("<FIRST>", if install { GPU_INSTALL_FIRST } else { "" })
        .replace("<START>", &gpu_start(script, arguments))
        .replace("<NEW>", GPU_NEW)
        .replace("<END>", GPU_END)
        .replace("<THROWN>", GPU_THROWN)
        .replace("<SAY>", GPU_SAY)
}

/// [`GPU_START`] for one script and its arguments.
fn gpu_start(script: &str, arguments: &str) -> String {
    GPU_START
        .replace("<SCRIPT>", &format!("{PROGRAM_DATA}\\{script}"))
        .replace("<ARGUMENTS>", arguments)
}

/// [`gpu_part`]'s text, `<FIRST>` standing for what an install does first and each other word in `<>` for
/// a piece that [`GPU_LOOK`] has too.
const GPU_PART: &str = r#"$ErrorActionPreference = 'Continue'
$ProgressPreference = 'SilentlyContinue'
$clear = $true
$held = $false
<NEW><FIRST>try {
if (-not $clear) { $line = 'Another install of the GPU setup may still be running.' }
else {
<START>}
<END>} <THROWN>if ($held) { try { $gate.ReleaseMutex() } catch { } }
<SAY>exit 0
"#;

/// What is known of a script before it is started: nothing.
const GPU_NEW: &str = r#"$resultCode = 'none'
$line = ''
$child = $null
$outPath = $null
$errPath = $null
"#;

/// The start of one script, `<SCRIPT>` with `<ARGUMENTS>`, as `$child`; or `$line`, which says why it cannot
/// be started.
const GPU_START: &str = r#"if (-not (Test-Path -LiteralPath '<SCRIPT>' -PathType Leaf)) { $line = 'The script <SCRIPT> is not there.' }
elseif (-not (Test-Path -LiteralPath 'C:\Program Files\PowerShell\7\pwsh.exe' -PathType Leaf)) { $line = 'PowerShell 7 is not there.' }
else {
$outPath = [IO.Path]::GetTempFileName()
$errPath = [IO.Path]::GetTempFileName()
$run = '/d /s /c ""C:\Program Files\PowerShell\7\pwsh.exe" -NoProfile -NonInteractive -File "<SCRIPT>" <ARGUMENTS> > "' + $outPath + '" 2> "' + $errPath + '""'
$child = Start-Process -FilePath ($env:SystemRoot + '\System32\cmd.exe') -ArgumentList $run -WindowStyle Hidden -PassThru -ErrorAction Stop
$null = $child.Handle
}
"#;

/// The end of `$child`, waited for, and its exit code and last line.
const GPU_END: &str = r#"if ($null -ne $child) {
$child.WaitForExit()
$resultCode = [string]$child.ExitCode
foreach ($path in $outPath, $errPath) {
if ($line -eq '') {
foreach ($text in @(Get-Content -LiteralPath $path -Tail 100 -ErrorAction SilentlyContinue)) {
$piece = (([string]$text -replace '\x1b\[[0-9;]*[A-Za-z]', '') -replace '[\x00-\x1f\x7f-\x9f]', ' ' -replace '[^\x20-\x7e]', '?').Trim()
if ($piece -ne '') { $line = $piece }
}
}
}
}
"#;

/// The `catch` of the two pieces above, whose words are then the script's line.
const GPU_THROWN: &str = r#"catch { $line = ([string]$_.Exception.Message -replace '[\x00-\x1f\x7f-\x9f]', ' ' -replace '[^\x20-\x7e]', '?').Trim() }
"#;

/// The script's one line on stdout, and its two files removed.
const GPU_SAY: &str = r#"foreach ($path in $outPath, $errPath) { if ($path) { Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue } }
if ($resultCode -eq '') { $resultCode = 'none' }
if ($line.Length -gt 300) { $line = $line.Substring(0, 300) }
[Console]::Out.WriteLine('agentspace-result ' + $resultCode + ' ' + $line)
"#;

/// The GPU setup's look at all its parts in one command (#0650): it starts every script of `checks`, each with its
/// arguments, before it waits for any, and prints one line for each, in their order, as that part's own command
/// does. It is sent as [`gpu_part`]'s is and under the same rules; it stamps nothing and takes no mutex.
///
/// - **One that cannot be started, or that fails, MUST NOT cost another its line**: its own says so.
/// - The lines come only once the scripts before them have ended, so one that never ends costs the whole look its
///   answer, at Run Command's limit.
fn gpu_look(checks: &[(&str, String)]) -> String {
    let starts: String = checks
        .iter()
        .map(|(script, arguments)| GPU_LOOK_START.replace("<START>", &gpu_start(script, arguments)))
        .collect();
    GPU_LOOK
        .replace("<STARTS>", &starts)
        .replace("<NEW>", GPU_NEW)
        .replace("<END>", GPU_END)
        .replace("<THROWN>", GPU_THROWN)
        .replace("<SAY>", GPU_SAY)
}

/// [`gpu_look`]'s text: every script started, and then each one's end.
const GPU_LOOK: &str = r#"$ErrorActionPreference = 'Continue'
$ProgressPreference = 'SilentlyContinue'
$looks = @()
<STARTS>foreach ($look in $looks) {
$resultCode = 'none'
$line = $look.Line
$child = $look.Child
$outPath = $look.Out
$errPath = $look.Err
try {
<END>} <THROWN><SAY>}
exit 0
"#;

/// One script's start in [`GPU_LOOK`], kept for its end.
const GPU_LOOK_START: &str = r#"<NEW>try {
<START>} <THROWN>$looks += New-Object PSObject -Property @{ Line = $line; Child = $child; Out = $outPath; Err = $errPath }
"#;

/// What an install's command does before its script:
/// - **It stamps the host's proof of life**: it makes `alive` when it is missing and sets its last write
///   time to now, as `agentspace-boot.ps1` does, so that the host's own idle stop cannot fall in a long
///   setup. A stamp that fails changes nothing else.
/// - **It MUST NOT run beside another install.** A run that died or lost its sign-in leaves its install
///   running, and the AWS CLI can send one command twice by its own retries. So it takes a mutex of the
///   whole machine, and then waits for any PowerShell 7 that still runs an install whose own command is
///   gone, 15 minutes in all, which leaves its script the other 15 of its execution time. **Processes
///   that cannot be listed MUST NOT be taken for none**: they are asked for again. An install that did not
///   end by then is answered `none`, and the script is not run.
const GPU_INSTALL_FIRST: &str = r#"try {
$aliveFile = 'C:\ProgramData\agentspace\alive'
if (-not (Test-Path -LiteralPath $aliveFile -PathType Leaf)) { [IO.File]::WriteAllBytes($aliveFile, [byte[]]@()) }
[IO.File]::SetLastWriteTimeUtc($aliveFile, [DateTime]::UtcNow)
} catch { }
$until = [DateTime]::UtcNow.AddMinutes(15)
try {
$gate = New-Object System.Threading.Mutex($false, 'Global\agentspace-gpu-install')
try { $held = $gate.WaitOne(900000) } catch [System.Threading.AbandonedMutexException] { $held = $true }
} catch { }
$clear = $held
while ($clear) {
$others = @('not known')
try { $others = @(Get-CimInstance -ClassName Win32_Process -Filter "Name = 'pwsh.exe'" -ErrorAction Stop | Where-Object { [string]$_.CommandLine -like '*\agentspace-*.ps1* -Install*' }) } catch { }
if ($others.Count -eq 0) { break }
if ([DateTime]::UtcNow -ge $until) { $clear = $false } else { Start-Sleep -Seconds 5 }
}
"#;

/// The GPU setup's three parts, in the order they are checked and installed: each one's name, its
/// script in [`PROGRAM_DATA`], and whether the script takes the GPU's model.
const GPU_PARTS: [(&str, &str, bool); 3] = [
    ("driver", "agentspace-gpu.ps1", true),
    ("desktop", "agentspace-desktop-setup.ps1", false),
    ("viewer", "agentspace-dcv.ps1", false),
];

/// The GPU setup's ahead command (D244 B5, #0650): on a host whose first sync still runs, it waits for
/// PowerShell 7 and for this build's own scripts, then runs the three `-Fetch` at the same time; with
/// `installs` it runs those of the viewer and Tailscale alone, and beside them the four `-Install`, the
/// driver's among them, which fetches for itself. Run by Run Command under Windows PowerShell 5.1 as SYSTEM,
/// and under [`gpu_part`]'s three rules: it exits 0, its exit codes are only printed, and it holds no two
/// braces in a row.
///
/// - **It prints one line**, `agentspace-result 0 <words>`, the words giving each piece, its exit code,
///   `restart` for the one that asks for a restart, `none` for one that did not start and `late` for an install
///   that was not begun in time, and its whole seconds; or `agentspace-result 1 <words>` when it did not get to
///   its work. **Only a 0 says that nothing of it runs any more.**
/// - **It has one clock from its start, of 7 minutes.** It begins no install after them. One that hangs is
///   never stopped.
/// - **It waits until those 7 minutes are over, and no longer, until PowerShell 7 is there and each of the four scripts has the
///   length and the SHA-256 of the one that this build holds**, and looks each second. So it runs no script of
///   an older version, and none that is half copied. It opens a script for a moment only, and only when its
///   length is right, and shares it with whoever replaces it.
/// - **With `installs` it MUST NOT run beside another install.** It takes the mutex that an install's own
///   command takes ([`GPU_INSTALL_FIRST`]), at its very start and with no wait: when it cannot have it at
///   once, it does nothing. It holds it until its last install has ended, and does not hold it while it waits
///   for the fetches, so an install that is sent meanwhile waits for its installs alone. An install whose own
///   command is gone is waited for too, in the 7 minutes above.
/// - **It MUST NOT make the file `alive`**, whose rules `install.ps1` sets as it makes it: the proof of life is
///   stamped before each piece, and only where the file is there.
/// - One piece that fails does not stop the next. The driver is installed beside the three others, which are
///   installed in a row, since Windows Installer takes one package at a time. Both at once was run three times on a
///   GPU host, 2026-12-28. The desktop is the last of the row: on a host that was set up before and whose driver is
///   missing, its install waits for up to 5 minutes.
fn gpu_ahead(gpu: &str, installs: bool) -> String {
    let scripts: Vec<String> = GPU_AHEAD_SCRIPTS
        .iter()
        .map(|(name, bytes)| ahead_script(name, bytes))
        .collect();
    let (gate, clear, driver, work) = if installs {
        (GPU_AHEAD_GATE, GPU_AHEAD_CLEAR, "", GPU_AHEAD_INSTALLS)
    } else {
        ("", "", GPU_AHEAD_DRIVER, "")
    };
    GPU_AHEAD
        .replace("<GATE>", gate)
        .replace("<CLEAR>", clear)
        .replace("<DRIVER>", driver)
        .replace("<INSTALLS>", work)
        .replace("<SCRIPTS>", &scripts.join(",\n"))
        .replace("<GPU>", gpu)
}

/// One script as the ahead command knows it: its name, its length and its SHA-256.
pub(crate) fn ahead_script(name: &str, bytes: &[u8]) -> String {
    let hash: String = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("'{name} {} {hash}'", bytes.len())
}

/// The scripts that the ahead command runs, and waits for, as `sync` sends them.
pub(crate) const GPU_AHEAD_SCRIPTS: [(&str, &[u8]); 4] = [
    (
        "agentspace-gpu.ps1",
        include_bytes!("../../../box/windows/agentspace-gpu.ps1"),
    ),
    (
        "agentspace-dcv.ps1",
        include_bytes!("../../../box/windows/agentspace-dcv.ps1"),
    ),
    (
        "agentspace-tailscale.ps1",
        include_bytes!("../../../box/windows/agentspace-tailscale.ps1"),
    ),
    (
        "agentspace-desktop-setup.ps1",
        include_bytes!("../../../box/windows/agentspace-desktop-setup.ps1"),
    ),
];

/// [`gpu_ahead`]'s text. Its clock is a stopwatch, since a new host's clock can be set while this runs. `3000 + 10`
/// is the code of a restart, whose digits no command of the setup holds.
const GPU_AHEAD: &str = r#"$ErrorActionPreference = 'Continue'
$ProgressPreference = 'SilentlyContinue'
$clock = [Diagnostics.Stopwatch]::StartNew()
$lateSeconds = 420
$resultCode = '1'
$line = ''
$held = $true
$outputs = @()
$scripts = @(
<SCRIPTS>
)
function Test-AheadScripts {
if (-not (Test-Path -LiteralPath 'C:\Program Files\PowerShell\7\pwsh.exe' -PathType Leaf)) { return $false }
foreach ($wanted in $scripts) {
$name, $length, $hash = $wanted -split ' '
$stream = $null
$sha = $null
try {
$found = New-Object IO.FileInfo(('C:\ProgramData\agentspace\' + $name))
if (-not $found.Exists -or $found.Length -ne [long]$length) { return $false }
$stream = [IO.File]::Open($found.FullName, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]'ReadWrite, Delete')
$sha = [Security.Cryptography.SHA256]::Create()
if (([BitConverter]::ToString($sha.ComputeHash($stream)) -replace '-', '') -ne $hash) { return $false }
} catch { return $false } finally {
if ($null -ne $sha) { $sha.Dispose() }
if ($null -ne $stream) { $stream.Dispose() }
}
}
return $true
}
function Test-AheadClear {
<CLEAR>return $true
}
function Start-AheadPiece([string]$Name, [string]$File, [string]$Arguments) {
$piece = New-Object PSObject -Property @{ Name = $Name; Child = $null }
try { [IO.File]::SetLastWriteTimeUtc('C:\ProgramData\agentspace\alive', [DateTime]::UtcNow) } catch { }
try {
$outPath = [IO.Path]::GetTempFileName()
$errPath = [IO.Path]::GetTempFileName()
$script:outputs += @($outPath, $errPath)
$run = '/d /s /c ""C:\Program Files\PowerShell\7\pwsh.exe" -NoProfile -NonInteractive -File "C:\ProgramData\agentspace\' + $File + '" ' + $Arguments + ' > "' + $outPath + '" 2> "' + $errPath + '""'
$piece.Child = Start-Process -FilePath ($env:SystemRoot + '\System32\cmd.exe') -ArgumentList $run -WindowStyle Hidden -PassThru -ErrorAction Stop
$null = $piece.Child.Handle
} catch { }
return $piece
}
function Wait-AheadPiece($Piece) {
if ($Piece.Late) { return $Piece.Name + ' late' }
try {
$Piece.Child.WaitForExit()
$code = [string]$Piece.Child.ExitCode
if ($code -eq [string](3000 + 10)) { $code = 'restart' }
} catch { return $Piece.Name + ' none' }
$took = ''
try { $took = ' in ' + [int]($Piece.Child.ExitTime - $Piece.Child.StartTime).TotalSeconds + ' s' } catch { }
return $Piece.Name + ' ' + $code + $took
}
<GATE>try {
if (-not $held) { $line = 'Another install of the GPU setup is running, so nothing was done.' }
else {
$come = $true
while (-not (Test-AheadScripts) -or -not (Test-AheadClear)) {
if ($clock.Elapsed.TotalSeconds -ge $lateSeconds) { $come = $false; break }
Start-Sleep -Seconds 1
}
if (-not $come) { $line = 'PowerShell 7 and the scripts of this version were not there within 7 minutes, or another install still ran, so nothing was done.' }
else {
$fetches = @(
<DRIVER>(Start-AheadPiece 'viewer' 'agentspace-dcv.ps1' '-Fetch'),
(Start-AheadPiece 'route' 'agentspace-tailscale.ps1' '-Fetch')
)
$installed = ''
<INSTALLS>$line = 'fetched: ' + (@($fetches | ForEach-Object { Wait-AheadPiece $_ }) -join ', ') + $installed
$resultCode = '0'
}
}
} catch { $line = ([string]$_.Exception.Message -replace '[\x00-\x1f\x7f-\x9f]', ' ' -replace '[^\x20-\x7e]', '?').Trim() }
if ($null -ne $gate) { try { $gate.ReleaseMutex() } catch { } }
foreach ($path in $outputs) { Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue }
if ($line.Length -gt 300) { $line = $line.Substring(0, 300) }
[Console]::Out.WriteLine('agentspace-result ' + $resultCode + ' ' + $line)
exit 0
"#;

/// The mutex of an install's own command, taken at once or not at all. One that an earlier command left as it died
/// is free.
const GPU_AHEAD_GATE: &str = r#"$held = $false
try {
$gate = New-Object System.Threading.Mutex($false, 'Global\agentspace-gpu-install')
try { $held = $gate.WaitOne(0) } catch [System.Threading.AbandonedMutexException] { $held = $true }
} catch { }
"#;

/// Whether no install runs whose own command is gone, as [`GPU_INSTALL_FIRST`] asks it: processes that cannot
/// be listed are not taken for none.
const GPU_AHEAD_CLEAR: &str = r#"$others = @('not known')
try { $others = @(Get-CimInstance -ClassName Win32_Process -Filter "Name = 'pwsh.exe'" -ErrorAction Stop | Where-Object { [string]$_.CommandLine -like '*\agentspace-*.ps1* -Install*' }) } catch { }
if ($others.Count -ne 0) { return $false }
"#;

/// The driver's fetch, of the command that installs nothing.
const GPU_AHEAD_DRIVER: &str = r#"(Start-AheadPiece 'driver' 'agentspace-gpu.ps1' '-Fetch -Gpu <GPU>'),
"#;

/// The installs, each begun only while the command's clock allows it. The driver's is started first and waited for
/// last: its setup is not Windows Installer's, so it goes on beside the three others, which wait for each other. It
/// fetches for itself, since a fetch of the driver beside its install would find that install running. The mutex
/// is then released, before the fetches are waited for.
const GPU_AHEAD_INSTALLS: &str = r#"function Start-AheadInstall([string]$Name, [string]$File, [string]$Arguments) {
if ($clock.Elapsed.TotalSeconds -ge $lateSeconds) { return New-Object PSObject -Property @{ Name = $Name; Child = $null; Late = $true } }
return Start-AheadPiece $Name $File $Arguments
}
$driver = Start-AheadInstall 'driver' 'agentspace-gpu.ps1' '-Install -Gpu <GPU>'
$done = @(
(Wait-AheadPiece (Start-AheadInstall 'route' 'agentspace-tailscale.ps1' '-Install')),
(Wait-AheadPiece (Start-AheadInstall 'viewer' 'agentspace-dcv.ps1' '-Install')),
(Wait-AheadPiece (Start-AheadInstall 'desktop' 'agentspace-desktop-setup.ps1' '-Install')),
(Wait-AheadPiece $driver)
)
try { $gate.ReleaseMutex() } catch { }
$gate = $null
$installed = '; installed: ' + ($done -join ', ')
"#;

/// The host's GPU setup for `gpu`, `l4` or `l40s` (D206 N2, N3); `None` for any other word, which so
/// never reaches a command.
pub fn gpu_setup(gpu: &str) -> Option<GpuSetup> {
    if gpu != "l4" && gpu != "l40s" {
        return None;
    }
    let with = |switch: &str, takes_gpu: bool| {
        if takes_gpu {
            format!("{switch} -Gpu {gpu}")
        } else {
            switch.to_string()
        }
    };
    let parts = GPU_PARTS.map(|(name, script, takes_gpu)| GpuPart {
        name,
        check_command: gpu_part(script, &with("-Check", takes_gpu), false),
        install_command: gpu_part(script, &with("-Install", takes_gpu), true),
    });
    let checks = GPU_PARTS.map(|(_, script, takes_gpu)| (script, with("-Check", takes_gpu)));
    Some(GpuSetup {
        parts: parts.into(),
        look_command: gpu_look(&checks),
        ahead_fetch_command: gpu_ahead(gpu, false),
        ahead_install_command: gpu_ahead(gpu, true),
        mark_command: RESTART_MARK.to_string(),
        restart_command: RESTART.to_string(),
        boot_command: RESTART_BOOT.to_string(),
    })
}

/// The boot mark (D206 N3): the volatile registry key `HKLM\SOFTWARE\agentspace-restart`, which Windows
/// holds in memory alone and so drops at a restart. One that is there already, from an earlier try in this
/// boot, is kept, so that a mark sent twice never takes it away for a moment; nothing else makes a key of
/// that name. It prints `marked` only when the key is read back. No clock is read. The 64-bit view is
/// named, so that the three commands read one key.
const RESTART_MARK: &str = r"$ErrorActionPreference = 'Stop'
try {
$root = [Microsoft.Win32.RegistryKey]::OpenBaseKey([Microsoft.Win32.RegistryHive]::LocalMachine, [Microsoft.Win32.RegistryView]::Registry64)
$made = $root.CreateSubKey('SOFTWARE\agentspace-restart', [Microsoft.Win32.RegistryKeyPermissionCheck]::ReadWriteSubTree, [Microsoft.Win32.RegistryOptions]::Volatile)
$made.Close()
$mark = $root.OpenSubKey('SOFTWARE\agentspace-restart')
if ($null -ne $mark) { [Console]::Out.WriteLine('marked') } else { [Console]::Out.WriteLine('not-marked') }
} catch { [Console]::Out.WriteLine('not-marked') }
exit 0
";

/// The restart, 1 second from now, so that this command can end first. Session Manager's agent is one of the
/// last services to stop, 11 seconds after the restart began on a GPU host on 2026-12-28, so the answer has
/// time to go out; one that is lost is not judged. **A host whose mark is gone MUST NOT be restarted**: it has
/// restarted since it was marked, as when Run Command runs this command again after the restart it asked for. A
/// mark that cannot be read is not one that is gone.
const RESTART: &str = r"$ErrorActionPreference = 'Stop'
$gone = $false
try {
$root = [Microsoft.Win32.RegistryKey]::OpenBaseKey([Microsoft.Win32.RegistryHive]::LocalMachine, [Microsoft.Win32.RegistryView]::Registry64)
$gone = $null -eq $root.OpenSubKey('SOFTWARE\agentspace-restart')
} catch { }
if (-not $gone) { try { & ($env:SystemRoot + '\System32\shutdown.exe') /r /t 1 } catch { } }
exit 0
";

/// The boot question: `same-boot` while the mark is there, `restarted` when it is not, and `unknown` when
/// that cannot be read, which is never the new boot.
const RESTART_BOOT: &str = r"$ErrorActionPreference = 'Stop'
try {
$root = [Microsoft.Win32.RegistryKey]::OpenBaseKey([Microsoft.Win32.RegistryHive]::LocalMachine, [Microsoft.Win32.RegistryView]::Registry64)
$mark = $root.OpenSubKey('SOFTWARE\agentspace-restart')
if ($null -ne $mark) { [Console]::Out.WriteLine('same-boot') } else { [Console]::Out.WriteLine('restarted') }
} catch { [Console]::Out.WriteLine('unknown') }
exit 0
";

/// `desktop`'s certificate script (operator.md, desktop; #0552): one line on stdout, the SHA-1 of
/// the certificate that DCV presents on port 8443 of `address`, one of this host's own, as 40
/// hexadecimal digits. That is the certificate the viewer is shown, so no file's place or permissions
/// matter. A connection that is refused is exit 3, `NOTHING_LISTENS`; one that is not taken, or not
/// answered, within 10 seconds is exit 4, `NOTHING_ANSWERS`; and any other failure is exit 1, with
/// one line of stderr from the header's trap, which `desktop` does not show.
///
/// - **It checks nothing of the certificate, and MUST NOT be taken to**: it reads it for a person to
///   compare, over a connection that ssh has already proved to be the host's.
///
/// It ran on GPU hosts on 2026-12-26, over ssh and under Windows PowerShell 5.1, with `127.0.0.1` and with
/// the host's Tailscale address: its SHA-1 was the one DCV's viewer had shown, and it ended with 3 on a
/// host with no DCV. **Its exit 4 has not been seen on a host.** Those runs were before #0556 gave it
/// its header.
pub fn desktop_certificate(address: Ipv4Addr) -> String {
    plain_errors("Reading the desktop's certificate")
        + &DESKTOP_CERTIFICATE.replace("ADDRESS", &address.to_string())
}

/// [`desktop_certificate`]'s lines after its header.
const DESKTOP_CERTIFICATE: &str = r#"$client = New-Object Net.Sockets.TcpClient
try {
$client.ReceiveTimeout = 10000
$client.SendTimeout = 10000
if (-not $client.ConnectAsync('ADDRESS', 8443).Wait(10000)) { exit 4 }
$any = [Net.Security.RemoteCertificateValidationCallback]{ $true }
$tls = New-Object Net.Security.SslStream($client.GetStream(), $false, $any)
$tls.AuthenticateAsClient('ADDRESS', $null, [Security.Authentication.SslProtocols]::Tls12, $false)
$raw = $tls.RemoteCertificate.GetRawCertData()
$hash = [Security.Cryptography.SHA1]::Create().ComputeHash($raw)
[Console]::Out.Write([BitConverter]::ToString($hash).Replace('-', '') + "`n")
} catch {
$why = $_.Exception.GetBaseException()
if ($why -is [Net.Sockets.SocketException]) {
if ($why.SocketErrorCode -eq 'ConnectionRefused') { exit 3 }
if ($why.SocketErrorCode -eq 'TimedOut') { exit 4 }
}
throw
} finally { $client.Close() }
exit 0
"#;

/// `desktop`'s proof script (operator.md, desktop; D206 V4; #0552), the remote command of the one
/// connection that `desktop` holds, run by PowerShell 7 ([`crate::encoded::remote_command_in_pwsh`]
/// says why). For each line that arrives on its stdin it runs
/// `agentspace-touch.ps1` once, in this process, and answers one line on stdout, `ok` or `failed`,
/// ending in LF. At the end of its stdin it ends.
///
/// - **It stamps on a line alone, never on a timer and never by itself**, so nothing left on the host
///   can keep the proof of life up once the laptop's `desktop` has ended: that closes the stdin.
/// - Its stdin is read a byte at a time through `[Console]::OpenStandardInput()`, as the push's
///   script reads its own. What a line holds is not looked at.
/// - `exit` in a script called with `&` ends that script alone and sets `$LASTEXITCODE`, which is set
///   to 1 before each call so that an earlier one's is never read. A script that is missing answers
///   `failed`.
///
/// It ran on a GPU host on 2026-12-26 from `desktop` itself, over ssh and under PowerShell 7, with the
/// real 5 minutes between two lines, before #0556 gave it its two first lines and put
/// `-OutputFormat Text` in the form of PowerShell 7.
///
/// Its first two lines turn progress off and have PowerShell 7 write its errors with no colour
/// codes (#0556). `$PSStyle` MUST NOT be in a script for 5.1, which has none.
pub const DESKTOP_PROOF: &str = r#"$ProgressPreference = 'SilentlyContinue'
$PSStyle.OutputRendering = 'PlainText'
$ErrorActionPreference = 'Stop'
$source = [Console]::OpenStandardInput()
while ($true) {
$byte = $source.ReadByte()
if ($byte -lt 0) { break }
if ($byte -ne 10) { continue }
$word = 'failed'
try {
$global:LASTEXITCODE = 1
& 'C:\ProgramData\agentspace\bin\agentspace-touch.ps1' | Out-Null
if ($LASTEXITCODE -eq 0) { $word = 'ok' }
} catch {}
[Console]::Out.Write($word + "`n")
[Console]::Out.Flush()
}
exit 0
"#;
