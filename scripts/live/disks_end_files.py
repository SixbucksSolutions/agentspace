# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""A small independent file inventory for D266 L4, on one bound data disk.

The digest covers the full set except filesystem housekeeping. Access time
changes on read, so the probe compares modification time and, on Windows,
creation time. Each disk gets different bytes, including on the same host.
"""

import re
import secrets
from typing import Any

from self_service_copy import guard
from self_service_lab import ARM, WINDOWS, require

LINUX = r"""
import hashlib, json, os, pathlib, struct, sys
seed, size = sys.argv[1:]
root = pathlib.Path('.')
names = {'one', 'two', 'soft'}
if seed != '-':
    if set(os.listdir()) - {'lost+found'}:
        raise ValueError('Unexpected data')
    with open('one','xb') as f:
        f.write(seed.encode())
        for _ in range(int(size)):
            f.write(os.urandom(1 << 20))
    os.link('one','two')
    os.symlink('one','soft')
    acl = struct.pack('<I',2) + b''.join(struct.pack('<HHI',t,p,i & 0xffffffff)
        for t,p,i in [(1,6,-1),(2,4,os.getuid()),(4,0,-1),(16,4,-1),(32,0,-1)])
    os.setxattr('one','system.posix_acl_access',acl)
    os.sync()
if set(os.listdir()) - {'lost+found'} != names:
    raise ValueError('Wrong file set')
if not os.path.samefile('one','two') or os.readlink('soft') != 'one':
    raise ValueError('Wrong links')
rows=[]
for name in sorted(names):
    s=os.lstat(name)
    if name=='soft':
        data=os.readlink(name)
        acl=None
    else:
        if s.st_size!=32+int(size)*(1<<20) or s.st_nlink!=2 or os.path.islink(name):
            raise ValueError('Unexpected length or link')
        acl=os.getxattr(name,'system.posix_acl_access').hex()
        with open(name,'rb') as f:
            data=hashlib.file_digest(f,'sha256').hexdigest()
    rows.append([name,s.st_uid,s.st_gid,s.st_mode,s.st_mtime_ns,data,acl])
print(hashlib.sha256(json.dumps(rows).encode()).hexdigest())
"""

WIN = r"""
$base = (Get-Location).Path
$one = Join-Path $base 'one'
$two = Join-Path $base 'two'
$omit = @('System Volume Information', '$RECYCLE.BIN')
if ($seed -ne '-') {
    if (@([IO.Directory]::GetFileSystemEntries($base) | Where-Object { [IO.Path]::GetFileName($_) -notin $omit }).Count) { throw 'Unexpected data' }
    $stream = [IO.File]::Open($one, 'CreateNew', 'Write', 'None')
    $random = [Security.Cryptography.RandomNumberGenerator]::Create()
    try {
        $stream.Write([Text.Encoding]::ASCII.GetBytes($seed))
        $buffer = [byte[]]::new(1MB)
        for ($i=0; $i -lt $size; $i++) {
            $random.GetBytes($buffer)
            $stream.Write($buffer)
        }
        $stream.Flush($true)
    } finally { $stream.Dispose(); $random.Dispose() }
    New-Item -ItemType HardLink -Path $two -Target $one | Out-Null
    $item = [IO.FileInfo]::new($one)
    $acl = [IO.FileSystemAclExtensions]::GetAccessControl($item)
    $acl.SetAccessRuleProtection($true, $true)
    [IO.FileSystemAclExtensions]::SetAccessControl($item, $acl)
}
$names = @([IO.Directory]::GetFileSystemEntries($base) | ForEach-Object { [IO.Path]::GetFileName($_) } | Where-Object { $_ -notin $omit } | Sort-Object)
if (($names -join ',') -cne 'one,two' -or $names.Count -ne 2) { throw 'Wrong file set' }
$links = @(& 'C:\Windows\System32\fsutil.exe' hardlink list $one)
if ($LASTEXITCODE -ne 0 -or $links.Count -ne 2 -or $links -cnotcontains '\one' -or $links -cnotcontains '\two') { throw 'Wrong links' }
$rows = foreach ($path in $one,$two) {
    $file = [IO.FileInfo]::new($path)
    $file.Refresh()
    if (($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $file.Length -ne (32 + $size * 1MB)) { throw 'Unexpected file' }
    $acl = [IO.FileSystemAclExtensions]::GetAccessControl($file)
    if (-not $acl.AreAccessRulesProtected) { throw 'Wrong ACL' }
    $sddl = $acl.GetSecurityDescriptorSddlForm([Security.AccessControl.AccessControlSections]'Owner,Group,Access')
    $file.Name, $file.CreationTimeUtc.Ticks, $file.LastWriteTimeUtc.Ticks, $sddl, (Get-FileHash -LiteralPath $path).Hash -join '|'
}
[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes(($rows -join '|'))))
"""


def probe(lease: Any, disk: str, gib: int, *, write: bool) -> str:
    """Bind the volume and the actual guest in the same connection as the file work."""
    group = lease.host.group
    require(re.fullmatch(r"v0614-[a-z0-9-]+", group.project), "Wrong project")
    require(group.platform in (ARM, WINDOWS) and gib in (32, 36), "Wrong disk request")
    _, script = guard(lease, disk, gib)
    seed = secrets.token_hex(16) if write else "-"
    size = 2048 if lease.host.name.endswith("-race") else 0
    if group.platform == ARM:
        script += f"python3 - {seed} {size} <<'PROBE'\n{LINUX}\nPROBE\n"
    else:
        script += f"$seed='{seed}'\n$size={size}\n" + WIN
    result = lease.ssh(script, probe="Disk file inventory")
    require(re.fullmatch("[a-fA-F0-9]{64}", result), "Incomplete file inventory")
    return result.lower()
