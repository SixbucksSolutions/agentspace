#Requires -Version 7
# agentspace-desktop-setup.ps1: makes a Windows GPU host's signed-in desktop (D206 P1, P2, P4, N2; docs/operator.md,
# Windows hosts, "The signed-in desktop"), installed in C:\ProgramData\agentspace. RFC 2119 keywords; the capitals
# are load-bearing. It runs under PowerShell 7, as SYSTEM or as agent with its administrator's rights.
#
#   agentspace-desktop-setup.ps1 -Check      Exits 0 when the desktop works and 10 when it does not
#   agentspace-desktop-setup.ps1 -Install    Exits 0 when done, 3010 when a restart is needed, 1 when it failed
#
# The last line of either says which, in words. Each is safe to run twice, and neither leaves a program running. With
# no NVIDIA device on the host both exit 0, say so, and change nothing. Two more forms are internal and run on the
# desktop alone: -SignIn, the sign-in's step, and -Size [-To <w>x<h>], which agentspace-desktop size runs.
#
# - agent is signed in at the console at every boot by Windows' own automatic sign-in. Its password is random, made
#   and set ONCE, held in Windows' protected store (the LSA secret DefaultPassword) and nowhere else. It MUST NOT be
#   set again on a host that has it, since agent's desktop programs would lose what they keep encrypted. It MUST NOT
#   be printed, logged, put on a command line or in an error, so it never leaves the compiled class below: no
#   PowerShell variable ever holds it, and no error's own text is printed.
# - The order of a first run is the secret, then the account's password, then the marker file, so no later run can lose
#   a password that was in use. Without the marker a secret that does not sign agent in may be one that this script did
#   not make. It MUST NOT be made the password: a new one is made in its place, and that finishes a run that died too.
# - -Install answers 3010 until the restart has happened: a registry key that Windows drops when it stops says so. -Check
#   is 10 until then, whatever else holds, since the desktop that is there is not the one that was set up.
# - The screen is set at each sign-in and not by -Install, since the driver's own screen may come only with the
#   restart, and its size does not hold over one. The task \agentspace\agentspace-desktop-screen runs this file with
#   -SignIn, with no window. It looks every 5 seconds for 5 minutes, puts right what it finds, and ends by itself. Only
#   when it put something right in its last looks does it go on, for at most 60 seconds, to see that it stays so.
# - Two kinds of screen are right, alone or together: the NVIDIA device's, and DCV's own, which DCV turns on in its
#   place (D206 P4). DCV's MUST be left as it is, on or off, but for its size. Every other screen is taken out. A screen
#   is taken out, or given its size, at most 3 times in one run, since one that goes back each time would make the
#   desktop flicker. A size that is refused does not count: it changes nothing, and is asked for at each look.
# - The size is 1920 by 1080, or the one that a project keeps in the file desktop-size: <w>x<h> and one LF. Only
#   -Size writes or deletes that file, and it is read at each look, so that the step never puts an old size back over a new one.
# - DCV's screen takes a size from DCV's own command alone, which exits 0 whatever came of it, and Windows' list of sizes
#   says nothing for that screen. So a size counts as set only once the screen reads it. A size MUST pass
#   Test-DesktopSizeRule before DCV is asked: 4096 by 480 turned its screen off.
# - While the NVIDIA device works the step turns Windows' basic adapter off, which draws far slower. While the device
#   does not work, or is not there, it MUST NOT turn the basic adapter off, and turns it back on: with no adapter at
#   all Windows falls back to a plain display of its own at 800 by 600, with agent still signed in, slow and small.
# - Amazon's wallpaper prints the instance's ID, name and addresses on the desktop, so on every picture of it. -Install
#   takes the task that makes it out of EC2Launch's configuration, and the shortcut that task left. The sign-in's step
#   puts a plain background in its place, and leaves any other wallpaper alone.
# - -Check cannot see the desktop's screens from a session with none, and Windows' own list of adapters, read there,
#   does not follow them. So it says what the sign-in's step noted, and only what it noted in this boot. A change after
#   that step has ended is not seen. It reads the basic adapter's own state each time.
# - No port, sshd setting or firewall rule is touched (P2). The firewall's question to a person is turned off, and it
#   still refuses.
#
# AGENTSPACE_DESKTOP_SETUP_STANDIN is the one test-only variable, for box/windows/tests alone (D63): it names a file
# that is dot-sourced in place of every function that touches the machine, and none of the real ones is then defined.

param(
    [switch]$Check,
    [switch]$Install,
    [switch]$SignIn,
    [switch]$Size,
    [string]$To = ''
)

$ErrorActionPreference = 'Stop'
$scriptName = 'agentspace-desktop-setup'
$standIn = [Environment]::GetEnvironmentVariable('AGENTSPACE_DESKTOP_SETUP_STANDIN')
$underSeam = -not [string]::IsNullOrEmpty($standIn)

function Test-DesktopSetupAccount([string]$AccountName, [string]$AccountSid) {
    if ($AccountSid -ceq 'S-1-5-18') { return $true }
    return [string]::Equals($AccountName, ([Environment]::MachineName + '\agent'), [StringComparison]::OrdinalIgnoreCase)
}

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $underSeam -and -not (Test-DesktopSetupAccount $identity.Name $identity.User.Value)) {
    [Console]::Error.WriteLine($scriptName + ': without its test seam it runs only as SYSTEM or agent; nothing was done')
    exit 1
}
if (([int][bool]$Check + [int][bool]$Install + [int][bool]$SignIn + [int][bool]$Size) -ne 1 -or ($To -cne '' -and -not $Size)) {
    [Console]::Error.WriteLine('Usage: agentspace-desktop-setup.ps1 -Check | -Install')
    exit 2
}

# The desktop's size while no other is kept, and the file that keeps one.
$defaultSize = '1920x1080'
$keptSizePath = 'C:\ProgramData\agentspace\desktop-size'
$signInSeconds = 300
# How much longer the sign-in's step may take to see that what it put right last stays so.
$settleSeconds = 60
# How long -Install waits for the sign-in's step once it has started that again: PowerShell's start, then three good looks.
$againSeconds = 90
# How long a size that was set, or put back, is looked at for three good looks in a row.
$sizeSeconds = 30
$winlogon = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
$system = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System'
$reliability = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\Reliability'

# The registry values the desktop needs, and what each is for.
$settings = @(
    @{ Path = $winlogon; Name = 'AutoAdminLogon'; Value = '1'; Type = 'String'; Words = 'the automatic sign-in' },
    @{ Path = $winlogon; Name = 'DefaultUserName'; Value = 'agent'; Type = 'String'; Words = 'the automatic sign-in''s account' },
    @{ Path = $winlogon; Name = 'DefaultDomainName'; Value = '.'; Type = 'String'; Words = 'the automatic sign-in''s domain' },
    @{ Path = $system; Name = 'InactivityTimeoutSecs'; Value = 0; Type = 'DWord'; Words = 'no inactivity lock' },
    @{ Path = $system; Name = 'EnableFirstLogonAnimation'; Value = 0; Type = 'DWord'; Words = 'no first sign-in animation' },
    @{ Path = 'HKLM:\SOFTWARE\Microsoft\ServerManager'; Name = 'DoNotOpenServerManagerAtLogon'; Value = 1; Type = 'DWord'; Words = 'no Server Manager at sign-in' },
    @{ Path = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE'; Name = 'DisablePrivacyExperience'; Value = 1; Type = 'DWord'; Words = 'no privacy page' },
    @{ Path = $reliability; Name = 'ShutdownReasonOn'; Value = 0; Type = 'DWord'; Words = 'no shutdown reason dialog' },
    @{ Path = $reliability; Name = 'ShutdownReasonUI'; Value = 0; Type = 'DWord'; Words = 'no shutdown reason dialog' }
)
# Values that MUST NOT exist: a password in plain text, and a count that ends the automatic sign-in.
$forbidden = @(
    @{ Path = $winlogon; Name = 'DefaultPassword'; Words = 'a password in the registry' },
    @{ Path = $winlogon; Name = 'AutoLogonCount'; Words = 'a count that ends the automatic sign-in' }
)
# What is no plain registry value. Each is a name that Test-DesktopPart and Set-DesktopPart know.
$parts = [ordered]@{
    'never-expires' = 'a password that never expires'
    'power' = 'no sleep and no display timeout'
    'network-question' = 'no network question'
    'server-manager' = 'Server Manager''s own task off'
    'firewall-question' = 'no firewall question'
    'command-task' = 'the task that runs a command on the desktop'
    'screen-task' = 'the task that sets the screen at sign-in'
    'wallpaper' = 'no instance details on the wallpaper'
}
# The screens a GPU host's desktop may have, told by the device ID that Windows gives them (D206 P4). This is the one
# place that says so. The first that is on is made the primary one when a screen that is taken out was that.
$acceptedScreens = [ordered]@{ 'gpu' = 'VEN_10DE'; 'dcv' = 'AWSIddDriver' }
# How often one run takes the same screen out, gives it its size, or turns the basic adapter off.
$mostTries = 3
# The file name of the picture that Amazon's own program makes and sets.
$amazonImage = 'Ec2Wallpaper_Info.jpg'

# --- Everything that touches the machine ----------------------------------------------------------------------------

if ($underSeam) {
    . $standIn
} else {
    $agentspaceDir = 'C:\ProgramData\agentspace'
    $pwshPath = 'C:\Program Files\PowerShell\7\pwsh.exe'
    $conhostPath = 'C:\Windows\System32\conhost.exe'
    $powercfgPath = 'C:\Windows\System32\powercfg.exe'
    $dcvPath = 'C:\Program Files\NICE\DCV\Server\bin\dcv.exe'
    # DCV's settings are SYSTEM's own, since its server runs as that.
    $dcvDisplayKey = 'S-1-5-18\Software\GSettings\com\nicesoftware\dcv\display'
    $dcvLayoutName = 'console-session-default-layout'
    $markerPath = Join-Path $agentspaceDir 'desktop-password-set'
    $bootKey = 'SOFTWARE\agentspace-desktop-this-boot'
    $networkKey = 'HKLM:\SYSTEM\CurrentControlSet\Control\Network\NewNetworkWindowOff'
    $taskPath = '\agentspace\'
    $launchConfigPath = 'C:\ProgramData\Amazon\EC2Launch\config\agent-config.yml'
    $profileList = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList'
    $headless = '--headless "' + $pwshPath + '" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File '
    # Priority 4 is an ordinary program's; a task's own default is below it, and would slow what the desktop draws.
    $desktopTasks = @{
        'command-task' = @{ Name = 'agentspace-desktop'; Arguments = $headless + $agentspaceDir + '\bin\agentspace-desktop.ps1 --worker $(Arg0)'; Limit = 'PT0S'; Instances = 'Parallel'; AtSignIn = $false }
        'screen-task' = @{ Name = 'agentspace-desktop-screen'; Arguments = $headless + $agentspaceDir + '\agentspace-desktop-setup.ps1 -SignIn'; Limit = 'PT10M'; Instances = 'IgnoreNew'; AtSignIn = $true }
    }

    # The password lives in this class alone: no public member returns it or takes it.
    $nativeSource = @'
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Security.Cryptography;

public static class AgentspaceDesktopSecret
{
    [StructLayout(LayoutKind.Sequential)] struct LsaText { public ushort Length; public ushort Maximum; public IntPtr Buffer; }
    [StructLayout(LayoutKind.Sequential)] struct LsaAttributes { public int Length; public IntPtr Root; public IntPtr Name; public int Attributes; public IntPtr Descriptor; public IntPtr Quality; }
    [StructLayout(LayoutKind.Sequential)] struct UserPassword { public IntPtr Password; }
    [DllImport("advapi32")] static extern uint LsaOpenPolicy(IntPtr system, ref LsaAttributes attributes, uint access, out IntPtr policy);
    [DllImport("advapi32")] static extern uint LsaStorePrivateData(IntPtr policy, ref LsaText key, ref LsaText data);
    [DllImport("advapi32")] static extern uint LsaRetrievePrivateData(IntPtr policy, ref LsaText key, out IntPtr data);
    [DllImport("advapi32")] static extern uint LsaClose(IntPtr policy);
    [DllImport("advapi32")] static extern uint LsaFreeMemory(IntPtr memory);
    [DllImport("advapi32")] static extern int LsaNtStatusToWinError(uint status);
    [DllImport("advapi32", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool LogonUserW(string user, string domain, IntPtr password, int type, int provider, out IntPtr token);
    [DllImport("netapi32", CharSet = CharSet.Unicode)] static extern int NetUserSetInfo(string server, string user, int level, ref UserPassword info, IntPtr parameter);
    [DllImport("kernel32")] static extern bool CloseHandle(IntPtr handle);

    const string Key = "DefaultPassword";
    const uint NotFound = 0xC0000034;

    static LsaText Text(IntPtr buffer, int characters)
    {
        var text = new LsaText();
        text.Buffer = buffer;
        text.Length = (ushort)(characters * 2);
        text.Maximum = (ushort)(characters * 2 + 2);
        return text;
    }

    static IntPtr Open(uint access)
    {
        var attributes = new LsaAttributes();
        IntPtr policy;
        uint status = LsaOpenPolicy(IntPtr.Zero, ref attributes, access, out policy);
        if (status != 0) throw new Win32Exception(LsaNtStatusToWinError(status));
        return policy;
    }

    // The secret as a text of its own, ended by a NUL, which the caller wipes; zero when there is none. Any other
    // failure throws, so that a secret that could not be read is never taken for one that is missing.
    static IntPtr Read()
    {
        IntPtr policy = Open(0x4), name = Marshal.StringToHGlobalUni(Key), data;
        uint status;
        try { var key = Text(name, Key.Length); status = LsaRetrievePrivateData(policy, ref key, out data); }
        finally { LsaClose(policy); Marshal.FreeHGlobal(name); }
        if (status == NotFound) return IntPtr.Zero;
        if (status != 0) throw new Win32Exception(LsaNtStatusToWinError(status));
        if (data == IntPtr.Zero) return IntPtr.Zero;
        var found = (LsaText)Marshal.PtrToStructure(data, typeof(LsaText));
        IntPtr copy = Marshal.AllocHGlobal(found.Length + 2);
        for (int i = 0; i < found.Length; i++) { Marshal.WriteByte(copy, i, Marshal.ReadByte(found.Buffer, i)); Marshal.WriteByte(found.Buffer, i, 0); }
        Marshal.WriteInt16(copy, found.Length, 0);
        LsaFreeMemory(data);
        return copy;
    }

    // none, works or refused: whether the secret is there, and whether it signs the account in.
    public static string State(string user)
    {
        IntPtr password = Read();
        if (password == IntPtr.Zero) return "none";
        try
        {
            IntPtr token;
            if (LogonUserW(user, ".", password, 2, 0, out token)) { CloseHandle(token); return "works"; }
            int error = Marshal.GetLastWin32Error();
            if (error == 1326) return "refused";
            throw new Win32Exception(error);
        }
        finally { Marshal.ZeroFreeGlobalAllocUnicode(password); }
    }

    // Makes a random password and stores it. It is not set on the account here.
    public static void Make()
    {
        const string letters = "ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789-_.+=";
        const string end = "aZ7-";
        const int random = 40;
        IntPtr made = Marshal.AllocHGlobal((random + end.Length + 1) * 2), name = Marshal.StringToHGlobalUni(Key);
        try
        {
            for (int i = 0; i < random; i++) Marshal.WriteInt16(made, i * 2, letters[RandomNumberGenerator.GetInt32(letters.Length)]);
            for (int i = 0; i < end.Length; i++) Marshal.WriteInt16(made, (random + i) * 2, end[i]);
            Marshal.WriteInt16(made, (random + end.Length) * 2, 0);
            IntPtr policy = Open(0x20 | 0x4);
            uint status;
            try { var key = Text(name, Key.Length); var data = Text(made, random + end.Length); status = LsaStorePrivateData(policy, ref key, ref data); }
            finally { LsaClose(policy); }
            if (status != 0) throw new Win32Exception(LsaNtStatusToWinError(status));
        }
        finally { Marshal.ZeroFreeGlobalAllocUnicode(made); Marshal.FreeHGlobal(name); }
    }

    // Sets the account's password to the stored one.
    public static void SetOnAccount(string user)
    {
        var info = new UserPassword();
        info.Password = Read();
        if (info.Password == IntPtr.Zero) throw new Win32Exception(2);
        try
        {
            int error = NetUserSetInfo(null, user, 1003, ref info, IntPtr.Zero);
            if (error != 0) throw new Win32Exception(error);
        }
        finally { Marshal.ZeroFreeGlobalAllocUnicode(info.Password); }
    }
}

public sealed class AgentspaceScreen
{
    public string Name;
    public string Id;
    public string Words;
    public bool Primary;
    public int Width;
    public int Height;
}

public static class AgentspaceDisplays
{
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct Device
    {
        public int Size;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Words;
        public int Flags;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Id;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Key;
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct Mode
    {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name;
        public short SpecVersion, DriverVersion, Size, Extra;
        public int Fields, X, Y, Orientation, FixedOutput;
        public short Color, Duplex, YResolution, TrueType, Collate;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Form;
        public short LogPixels;
        public int Bits, Width, Height, Flags, Frequency, IcmMethod, IcmIntent, Media, Dither, Reserved1, Reserved2, PanningWidth, PanningHeight;
    }
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern bool EnumDisplayDevicesW(string name, int index, ref Device device, int flags);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string name, int index, ref Mode mode);
    [DllImport("user32", CharSet = CharSet.Unicode, EntryPoint = "ChangeDisplaySettingsExW")] static extern int Change(string name, ref Mode mode, IntPtr window, int flags, IntPtr parameter);
    [DllImport("user32", CharSet = CharSet.Unicode, EntryPoint = "ChangeDisplaySettingsExW")] static extern int Apply(string name, IntPtr mode, IntPtr window, int flags, IntPtr parameter);
    [DllImport("user32", SetLastError = true)] static extern bool SystemParametersInfoW(int action, int value, IntPtr parameter, int flags);

    const int On = 1, IsPrimary = 4, BadMode = -2, BadParameter = -5, UpdateRegistry = 1, SetPrimary = 0x10, NoReset = 0x10000000;
    const int FieldPosition = 0x20, FieldWidth = 0x80000, FieldHeight = 0x100000, FieldFrequency = 0x400000;

    static Mode Blank() { var mode = new Mode(); mode.Size = (short)Marshal.SizeOf(typeof(Mode)); return mode; }

    // The screens that are on.
    public static AgentspaceScreen[] Screens()
    {
        var all = new List<AgentspaceScreen>();
        for (int i = 0; ; i++)
        {
            var device = new Device();
            device.Size = Marshal.SizeOf(typeof(Device));
            if (!EnumDisplayDevicesW(null, i, ref device, 0)) break;
            if ((device.Flags & On) == 0) continue;
            var screen = new AgentspaceScreen();
            screen.Name = device.Name;
            screen.Id = device.Id;
            screen.Words = device.Words;
            screen.Primary = (device.Flags & IsPrimary) != 0;
            var mode = Blank();
            if (EnumDisplaySettingsW(device.Name, -1, ref mode)) { screen.Width = mode.Width; screen.Height = mode.Height; }
            all.Add(screen);
        }
        return all.ToArray();
    }

    // Gives one screen a size, at the highest frequency it offers there. Returns 0 or ChangeDisplaySettingsExW's code.
    public static int Size(string name, int width, int height)
    {
        int best = 0;
        var mode = Blank();
        for (int i = 0; EnumDisplaySettingsW(name, i, ref mode); i++) if (mode.Width == width && mode.Height == height && mode.Frequency > best) best = mode.Frequency;
        if (best == 0) return BadMode;
        mode = Blank();
        mode.Fields = FieldWidth | FieldHeight | FieldFrequency;
        mode.Width = width;
        mode.Height = height;
        mode.Frequency = best;
        return Change(name, ref mode, IntPtr.Zero, UpdateRegistry, IntPtr.Zero);
    }

    // The sizes that Windows lists for a screen, each once.
    public static string[] Sizes(string name)
    {
        var all = new List<string>();
        var mode = Blank();
        for (int i = 0; EnumDisplaySettingsW(name, i, ref mode); i++)
        {
            string size = mode.Width + "x" + mode.Height;
            if (!all.Contains(size)) all.Add(size);
        }
        return all.ToArray();
    }

    // Takes one screen out. Only when it is the primary one is another made that first, and no other is touched.
    // Returns 0 or ChangeDisplaySettingsExW's code.
    public static int TakeOut(string name, string keep)
    {
        foreach (var screen in Screens())
        {
            if (screen.Name != name || !screen.Primary) continue;
            var first = Blank();
            if (!EnumDisplaySettingsW(keep, -1, ref first)) return BadParameter;
            first.X = 0;
            first.Y = 0;
            first.Fields = FieldPosition | FieldWidth | FieldHeight | FieldFrequency;
            int made = Change(keep, ref first, IntPtr.Zero, UpdateRegistry | NoReset | SetPrimary, IntPtr.Zero);
            if (made != 0) return made;
        }
        var off = Blank();
        off.Fields = FieldPosition | FieldWidth | FieldHeight;
        int taken = Change(name, ref off, IntPtr.Zero, UpdateRegistry | NoReset, IntPtr.Zero);
        int applied = Apply(null, IntPtr.Zero, IntPtr.Zero, 0, IntPtr.Zero);
        return taken != 0 ? taken : applied;
    }

    // No picture: the desktop shows the plain colour the user has.
    public static void PlainBackground()
    {
        IntPtr none = Marshal.StringToHGlobalUni("");
        try { if (!SystemParametersInfoW(0x14, 0, none, 3)) throw new Win32Exception(Marshal.GetLastWin32Error()); }
        finally { Marshal.FreeHGlobal(none); }
    }

    public static void TurnSaverOff() { if (!SystemParametersInfoW(0x11, 0, IntPtr.Zero, 3)) throw new Win32Exception(Marshal.GetLastWin32Error()); }
}
'@
    # Compiled on its first use, so that a host with no NVIDIA device never waits for it.
    function Initialize-DesktopNative {
        if (-not ('AgentspaceDesktopSecret' -as [type])) { Add-Type -TypeDefinition $nativeSource }
    }

    # A device list that cannot be read MUST NOT be taken for a host without the device, so it throws. The whole list is
    # read and searched here: asked for one device, Get-PnpDevice gives an error too when there is simply none.
    #
    # none, works or broken: the host's NVIDIA device, and whether its driver runs.
    function Get-DesktopGpu {
        $devices = @(Get-PnpDevice -PresentOnly -ErrorAction Stop | Where-Object { $_.InstanceId -like 'PCI\VEN_10DE*' })
        if ($devices.Count -eq 0) { return 'none' }
        if (@($devices | Where-Object { [string]$_.Status -ne 'OK' -or [string]$_.Class -ne 'Display' }).Count -gt 0) { return 'broken' }
        return 'works'
    }
    function Get-DesktopBasicDevice {
        return Get-PnpDevice -PresentOnly -ErrorAction Stop | Where-Object { $_.InstanceId -like 'PCI\VEN_1D0F&DEV_1111*' }
    }
    # none, on or off: Windows' basic display adapter.
    function Get-DesktopBasicAdapter {
        $devices = @(Get-DesktopBasicDevice)
        if ($devices.Count -eq 0) { return 'none' }
        if (@($devices | Where-Object { [string]$_.Problem -ne 'CM_PROB_DISABLED' }).Count -gt 0) { return 'on' }
        return 'off'
    }
    function Disable-DesktopBasicAdapter { Get-DesktopBasicDevice | Disable-PnpDevice -Confirm:$false }
    function Enable-DesktopBasicAdapter { Get-DesktopBasicDevice | Enable-PnpDevice -Confirm:$false }

    function Get-DesktopSecretState { Initialize-DesktopNative; return [AgentspaceDesktopSecret]::State('agent') }
    function New-DesktopSecret { Initialize-DesktopNative; [AgentspaceDesktopSecret]::Make() }
    function Set-DesktopAccountPassword { Initialize-DesktopNative; [AgentspaceDesktopSecret]::SetOnAccount('agent') }
    function Test-DesktopMarker { return [IO.File]::Exists($markerPath) }
    function Write-DesktopMarker { [IO.File]::WriteAllText($markerPath, "agent's password was set once by agentspace-desktop-setup.ps1, and MUST NOT be set again.`n") }

    function Get-DesktopSetting([string]$Path, [string]$Name) {
        if (-not (Test-Path -LiteralPath $Path)) { return $null }
        return (Get-Item -LiteralPath $Path).GetValue($Name, $null)
    }
    function Set-DesktopSetting([string]$Path, [string]$Name, $Value, [string]$Type) {
        if (-not (Test-Path -LiteralPath $Path)) { New-Item -Path $Path -Force | Out-Null }
        New-ItemProperty -LiteralPath $Path -Name $Name -Value $Value -PropertyType $Type -Force | Out-Null
    }
    function Remove-DesktopSetting([string]$Path, [string]$Name) { Remove-ItemProperty -LiteralPath $Path -Name $Name -Force }

    # What this boot alone knows, in a registry key that Windows drops when it stops.
    function Read-DesktopBootNote([string]$Name) {
        $key = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey($bootKey)
        if ($null -eq $key) { return $null }
        try { return $key.GetValue($Name, $null) } finally { $key.Dispose() }
    }
    function Write-DesktopBootNote([string]$Name, [string]$Text) {
        $key = [Microsoft.Win32.Registry]::LocalMachine.CreateSubKey($bootKey, $true, [Microsoft.Win32.RegistryOptions]::Volatile)
        try { $key.SetValue($Name, $Text, [Microsoft.Win32.RegistryValueKind]::String) } finally { $key.Dispose() }
    }

    function Get-DesktopUptime { return [long]([Environment]::TickCount64 / 1000) }
    function Start-DesktopWait([int]$Seconds) { Start-Sleep -Seconds $Seconds }
    # Asks a question whose answer may be that there is none, which a cmdlet says by an error of the category ObjectNotFound.
    # Any other error is no answer, and is thrown. So is that of a cmdlet that is not there, whose category is the same.
    # agentspace-idle-check.ps1, agentspace-patch.ps1 and agentspace-desktop-setup.ps1 hold the same function, and agentspace-dcv.ps1
    # does as Get-AgentspaceHostAnswer.
    function Get-AgentspaceAnswer([scriptblock]$Question) {
        try {
            & $Question
        } catch {
            if ($_.Exception -is [Management.Automation.CommandNotFoundException] -or $_.CategoryInfo.Category -ne [Management.Automation.ErrorCategory]::ObjectNotFound) { throw }
        }
    }

    # It throws when that cannot be read, since "nobody" can ask for a restart.
    function Test-DesktopSignedIn {
        $shells = @(Get-AgentspaceAnswer { Get-Process -Name explorer -IncludeUserName -ErrorAction Stop } | Where-Object { $_.SessionId -gt 0 })
        if (@($shells | Where-Object { $_.UserName -like '*\agent' }).Count -gt 0) { return $true }
        # Windows gives no error for a process whose user it cannot tell, only no name.
        if (@($shells | Where-Object { [string]::IsNullOrEmpty($_.UserName) }).Count -gt 0) { throw 'Whose desktop is signed in could not be read' }
        return $false
    }

    # It throws when that cannot be read, since a wrong task is made anew and asks for a restart.
    function Test-DesktopTask($Wanted) {
        $task = Get-AgentspaceAnswer { Get-ScheduledTask -TaskPath $taskPath -TaskName $Wanted.Name -ErrorAction Stop }
        if ($null -eq $task -or @($task.Actions).Count -ne 1) { return $false }
        $right = $task.Actions[0].Execute -eq $conhostPath -and $task.Actions[0].Arguments -ceq $Wanted.Arguments
        $right = $right -and $task.Principal.UserId -match '(^|\\)agent$' -and [string]$task.Principal.LogonType -eq 'Interactive' -and [string]$task.Principal.RunLevel -eq 'Highest'
        $right = $right -and [string]$task.Settings.MultipleInstances -eq $Wanted.Instances -and $task.Settings.Priority -eq 4 -and $task.Settings.Enabled
        $right = $right -and $task.Settings.ExecutionTimeLimit -eq $Wanted.Limit -and -not $task.Settings.DisallowStartIfOnBatteries -and -not $task.Settings.StopIfGoingOnBatteries
        return $right -and (@($task.Triggers | Where-Object { $null -ne $_ }).Count -gt 0) -eq $Wanted.AtSignIn
    }
    function Register-DesktopTask($Wanted) {
        $action = New-ScheduledTaskAction -Execute $conhostPath -Argument $Wanted.Arguments
        $principal = New-ScheduledTaskPrincipal -UserId 'agent' -LogonType Interactive -RunLevel Highest
        $rules = New-ScheduledTaskSettingsSet -MultipleInstances $Wanted.Instances -ExecutionTimeLimit ([Xml.XmlConvert]::ToTimeSpan($Wanted.Limit)) -Priority 4 -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
        $given = @{ TaskPath = $taskPath; TaskName = $Wanted.Name; Action = $action; Principal = $principal; Settings = $rules; Force = $true }
        if ($Wanted.AtSignIn) { $given['Trigger'] = New-ScheduledTaskTrigger -AtLogOn -User 'agent' }
        Register-ScheduledTask @given | Out-Null
    }

    # Whether every power setting that would put the screen or the host to sleep is 0, plugged in or not. A setting
    # this machine does not have prints no index, and is right.
    function Test-DesktopPower {
        if ((Get-DesktopSetting 'HKLM:\SYSTEM\CurrentControlSet\Control\Power' 'HibernateEnabled') -eq 1) { return $false }
        foreach ($setting in @(@('SUB_VIDEO', 'VIDEOIDLE'), @('SUB_SLEEP', 'STANDBYIDLE'), @('SUB_SLEEP', 'HIBERNATEIDLE'))) {
            $text = (& $powercfgPath /query SCHEME_CURRENT $setting[0] $setting[1] 2>$null) -join "`n"
            foreach ($match in [regex]::Matches($text, 'Current (AC|DC) Power Setting Index: 0x([0-9a-fA-F]+)')) {
                if ([Convert]::ToInt64($match.Groups[2].Value, 16) -ne 0) { return $false }
            }
        }
        return $true
    }

    function Test-DesktopPart([string]$Part) {
        switch ($Part) {
            'never-expires' { return $null -eq (Get-LocalUser -Name 'agent').PasswordExpires }
            'power' { return Test-DesktopPower }
            'network-question' { return Test-Path -LiteralPath $networkKey }
            'server-manager' {
                $task = Get-AgentspaceAnswer { Get-ScheduledTask -TaskPath '\Microsoft\Windows\Server Manager\' -TaskName 'ServerManager' -ErrorAction Stop }
                return $null -eq $task -or [string]$task.State -eq 'Disabled'
            }
            'firewall-question' { return @(Get-NetFirewallProfile | Where-Object { [string]$_.NotifyOnListen -ne 'False' }).Count -eq 0 }
            default { return Test-DesktopTask $desktopTasks[$Part] }
        }
    }
    function Set-DesktopPart([string]$Part) {
        switch ($Part) {
            'never-expires' { Set-LocalUser -Name 'agent' -PasswordNeverExpires $true }
            'power' {
                & $powercfgPath /hibernate off 2>$null | Out-Null
                foreach ($name in @('monitor-timeout-ac', 'monitor-timeout-dc', 'standby-timeout-ac', 'standby-timeout-dc', 'hibernate-timeout-ac', 'hibernate-timeout-dc')) {
                    & $powercfgPath /change $name 0 2>$null | Out-Null
                }
            }
            'network-question' { New-Item -Path $networkKey -Force | Out-Null }
            'server-manager' { Disable-ScheduledTask -TaskPath '\Microsoft\Windows\Server Manager\' -TaskName 'ServerManager' | Out-Null }
            'firewall-question' { Set-NetFirewallProfile -All -NotifyOnListen False }
            default { Register-DesktopTask $desktopTasks[$Part] }
        }
    }

    # The sign-in's step, ended when it runs and started anew, with the script that is there now. Task Scheduler ends
    # conhost.exe alone, and the PowerShell under it would go on beside the new one and write its own note. So that is ended
    # too, by its handle, and only when it began when it was seen to, since Windows gives a number again.
    function Restart-DesktopScreenStep {
        $command = $agentspaceDir + '\agentspace-desktop-setup.ps1 -SignIn'
        $steps = @(Get-CimInstance -ClassName Win32_Process -Filter "Name='pwsh.exe'" -ErrorAction Stop | Where-Object { ([string]$_.CommandLine).Contains($command, [StringComparison]::OrdinalIgnoreCase) })
        Stop-ScheduledTask -TaskPath $taskPath -TaskName $desktopTasks['screen-task'].Name
        foreach ($step in $steps) {
            try { $process = [Diagnostics.Process]::GetProcessById([int]$step.ProcessId) } catch [ArgumentException] { continue }
            try {
                [void]$process.Handle
                if ([Math]::Abs(($process.StartTime - $step.CreationDate).TotalSeconds) -lt 1) {
                    $process.Kill()
                    [void]$process.WaitForExit(5000)
                }
            } catch {
                # One that ended by itself meanwhile gives an error too.
                if (-not $process.HasExited) { throw }
            } finally {
                $process.Dispose()
            }
        }
        Start-ScheduledTask -TaskPath $taskPath -TaskName $desktopTasks['screen-task'].Name
    }

    # EC2Launch's configuration, each byte as one character, so that what is not changed goes back as it was. Empty when
    # there is no such file. It is written beside it and put in its place by Windows' own replace, so it is never there in
    # part and keeps its access rules.
    function Read-DesktopLaunchConfig {
        if (-not [IO.File]::Exists($launchConfigPath)) { return '' }
        return [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($launchConfigPath))
    }
    function Write-DesktopLaunchConfig([string]$Text) {
        if (-not [IO.File]::Exists($launchConfigPath)) { return }
        $new = $launchConfigPath + '.agentspace-new'
        try {
            [IO.File]::WriteAllBytes($new, [Text.Encoding]::Latin1.GetBytes($Text))
            [IO.File]::Replace($new, $launchConfigPath, [NullString]::Value)
        # Windows' replace can fail with the old file gone already, and then the new one is the only copy there is.
        } finally { if ([IO.File]::Exists($launchConfigPath)) { [IO.File]::Delete($new) } }
    }
    # The shortcut in agent's own Startup folder, or nothing while agent has no profile.
    function Get-DesktopWallpaperShortcut {
        $folder = Get-DesktopSetting (Join-Path $profileList (Get-LocalUser -Name 'agent').SID.Value) 'ProfileImagePath'
        if ([string]::IsNullOrEmpty($folder)) { return $null }
        return Join-Path $folder 'AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup\setwallpaper.lnk'
    }
    function Test-DesktopWallpaperShortcut { $path = Get-DesktopWallpaperShortcut; return $null -ne $path -and [IO.File]::Exists($path) }
    function Remove-DesktopWallpaperShortcut { [IO.File]::Delete((Get-DesktopWallpaperShortcut)) }

    # The kept size's file, each byte as one character, or $null when there is none. It is written beside its place and
    # moved there, so it is never there in part. No text deletes it.
    function Read-DesktopKeptSize {
        if (-not [IO.File]::Exists($keptSizePath)) { return $null }
        return [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($keptSizePath))
    }
    function Write-DesktopKeptSize([string]$Text) {
        if ($Text -ceq '') { [IO.File]::Delete($keptSizePath); return }
        $new = $keptSizePath + '.agentspace-new'
        try {
            [IO.File]::WriteAllBytes($new, [Text.Encoding]::Latin1.GetBytes($Text))
            [IO.File]::Move($new, $keptSizePath, $true)
        } finally { [IO.File]::Delete($new) }
    }

    # The layout that DCV's server gives its screen at each start, or $null when DCV is not set up here.
    function Read-DesktopDcvLayout {
        $key = [Microsoft.Win32.Registry]::Users.OpenSubKey($dcvDisplayKey)
        if ($null -eq $key) { return $null }
        try { return $key.GetValue($dcvLayoutName, $null) } finally { $key.Dispose() }
    }
    function Write-DesktopDcvLayout([string]$Text) {
        $key = [Microsoft.Win32.Registry]::Users.OpenSubKey($dcvDisplayKey, $true)
        try { $key.SetValue($dcvLayoutName, $Text, [Microsoft.Win32.RegistryValueKind]::String) } finally { $key.Dispose() }
    }

    # One change of the size at a time on the whole host. A turn whose holder died counts as had.
    function Enter-DesktopSizeTurn {
        $script:sizeTurn = [Threading.Mutex]::new($false, 'Global\agentspace-desktop-size')
        try { return $script:sizeTurn.WaitOne(30000) } catch [Threading.AbandonedMutexException] { return $true }
    }
    function Exit-DesktopSizeTurn { $script:sizeTurn.ReleaseMutex() }

    # On the desktop alone. A screen that is off is not among them. The two that change one return the code of what was
    # asked, Windows' call or DCV's command, 0 when it took the order.
    function Get-DesktopScreens { Initialize-DesktopNative; return [AgentspaceDisplays]::Screens() }
    function Get-DesktopScreenSizes([string]$Name) { Initialize-DesktopNative; return [AgentspaceDisplays]::Sizes($Name) }
    function Set-DesktopScreenSize([string]$Name, [int]$Width, [int]$Height, [string]$Kind) {
        Initialize-DesktopNative
        if ($Kind -cne 'dcv') { return [AgentspaceDisplays]::Size($Name, $Width, $Height) }
        $order = [Diagnostics.ProcessStartInfo]::new($dcvPath)
        foreach ($word in 'set-display-layout', '--session', 'console', "${Width}x$Height") { $order.ArgumentList.Add($word) }
        $order.UseShellExecute = $false
        $order.CreateNoWindow = $true
        # What it prints is read and thrown away, since this script's own output is the size alone.
        $order.RedirectStandardOutput = $true
        $order.RedirectStandardError = $true
        $command = [Diagnostics.Process]::Start($order)
        try {
            [void]$command.StandardOutput.ReadToEndAsync()
            [void]$command.StandardError.ReadToEndAsync()
            if (-not $command.WaitForExit(8000)) {
                $command.Kill()
                return 'no answer in 8 seconds'
            }
            $code = $command.ExitCode
        } finally { $command.Dispose() }
        # The screen follows up to a second after the command has ended.
        for ($i = 0; $code -eq 0 -and $i -lt 15; $i++) {
            if (@([AgentspaceDisplays]::Screens() | Where-Object { $_.Name -ceq $Name -and $_.Width -eq $Width -and $_.Height -eq $Height }).Count -gt 0) { break }
            Start-Sleep -Milliseconds 200
        }
        return $code
    }
    function Disable-DesktopScreen([string]$Name, [string]$Keep) { return [AgentspaceDisplays]::TakeOut($Name, $Keep) }
    function Get-DesktopWallpaper { return [string](Get-DesktopSetting 'HKCU:\Control Panel\Desktop' 'Wallpaper') }
    function Set-DesktopPlainBackground { Initialize-DesktopNative; [AgentspaceDisplays]::PlainBackground() }
    function Remove-DesktopWallpaperImage([string]$Path) { [IO.File]::Delete($Path) }
    function Disable-DesktopSaver { Initialize-DesktopNative; [AgentspaceDisplays]::TurnSaverOff() }
}

# --- The words, and what this boot's sign-in noted --------------------------------------------------------------------------

function Write-DesktopLine([string]$Text) { [Console]::Out.WriteLine($Text) }

# An error is told by its number alone: its own text could hold what MUST NOT be printed.
function Format-DesktopError($Record) {
    $code = $Record.Exception.HResult
    $inner = $Record.Exception.InnerException
    if ($inner -is [ComponentModel.Win32Exception]) { $code = $inner.NativeErrorCode }
    return ('error 0x{0:X8}' -f $code)
}

# The note is "<Unix time> <state> <words>", the state one of right, wrong (the GPU works and the desktop is not as it
# MUST be) or waiting (the GPU does not work, or the step itself failed).
function Write-DesktopScreenNote([string]$State, [string]$Words) {
    Write-DesktopBootNote 'Screen' (([DateTimeOffset]::UtcNow.ToUnixTimeSeconds()).ToString([Globalization.CultureInfo]::InvariantCulture) + ' ' + $State + ' ' + $Words)
}

# This boot's note as State and Words. One written before this boot's own time counts as none, whatever kept it; a
# minute is allowed for a clock that was put right after the boot.
function Get-DesktopScreenNote {
    $none = [pscustomobject]@{ State = 'none'; Words = 'the sign-in''s step has not set the screen in this boot' }
    $match = [regex]::Match([string](Read-DesktopBootNote 'Screen'), '^(\d{9,12}) (right|wrong|waiting) (.*)$')
    if (-not $match.Success) { return $none }
    $booted = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - (Get-DesktopUptime)
    if ([long]$match.Groups[1].Value -lt $booted - 60) { return $none }
    return [pscustomobject]@{ State = $match.Groups[2].Value; Words = $match.Groups[3].Value }
}

# --- Amazon's wallpaper, in EC2Launch's configuration ----------------------------------------------------------------------

# What the configuration holds of the task that makes the wallpaper. State is none; one, and Without is then the text
# without that task's lines and otherwise as it was; or unknown, for a shape that is not understood, which MUST be left
# alone. It is read as text, since a file written back by a YAML library would not be the one that was there.
function Get-DesktopWallpaperTask([string]$Text) {
    $unknown = [pscustomobject]@{ State = 'unknown'; Without = $null }
    if ($Text.Contains([char]0)) { return $unknown }
    $lines = @([regex]::Matches($Text, '[^\n]*\n|[^\n]+\z') | ForEach-Object { $_.Value })
    $named = @(for ($i = 0; $i -lt $lines.Count; $i++) { if ($lines[$i] -match 'setWallpaper' -and -not $lines[$i].TrimStart().StartsWith('#')) { $i } })
    if ($named.Count -eq 0) { return [pscustomobject]@{ State = 'none'; Without = $null } }
    if ($named.Count -gt 1 -or @($lines | Where-Object { $_ -match '^ *\t\s*\S' }).Count -gt 0) { return $unknown }
    $at = $named[0]
    if ($lines[$at] -notmatch '^ *- task:[ ]+(["'']?)setWallpaper\1[ ]*(#[^\n]*)?\r?\n?\z') { return $unknown }

    # A line's depth is its spaces, and -1 for one that is blank or a comment alone, which ends nothing.
    $depths = @($lines | ForEach-Object { if ($_ -match '^\s*(#|\z)') { -1 } else { $_.Length - $_.TrimStart(' ').Length } })
    $depth = $depths[$at]
    $end = $at + 1
    for ($i = $at + 1; $i -lt $lines.Count; $i++) {
        if ($depths[$i] -lt 0) { continue }
        if ($depths[$i] -le $depth) { break }
        $end = $i + 1
    }
    # It MUST be one of several in a list named tasks: a list left with nothing in it is no shape that is known.
    $others = $i -lt $lines.Count -and $depths[$i] -eq $depth -and $lines[$i].Substring($depth).StartsWith('- ')
    for ($i = $at - 1; $i -ge 0; $i--) {
        if ($depths[$i] -lt 0 -or $depths[$i] -gt $depth) { continue }
        if ($depths[$i] -lt $depth -or -not $lines[$i].Substring($depth).StartsWith('- ')) { break }
        $others = $true
    }
    if (-not $others -or $i -lt 0 -or $lines[$i] -notmatch '^ *tasks:[ ]*(#[^\n]*)?\r?\n\z') { return $unknown }
    $kept = @(for ($i = 0; $i -lt $lines.Count; $i++) { if ($i -lt $at -or $i -ge $end) { $lines[$i] } })
    return [pscustomobject]@{ State = 'one'; Without = ($kept -join '') }
}

# A shape that is not understood is no fault: Amazon can change that file in any image, and the sign-in's step takes the
# picture off without it. Its shortcut can then come back at each boot, so that is no fault either.
function Test-DesktopWallpaperPart {
    $state = (Get-DesktopWallpaperTask (Read-DesktopLaunchConfig)).State
    return $state -ceq 'unknown' -or ($state -ceq 'none' -and -not (Test-DesktopWallpaperShortcut))
}
# What the last line adds when the configuration was not understood, or nothing.
function Get-DesktopLaunchWords {
    if ((Get-DesktopWallpaperTask (Read-DesktopLaunchConfig)).State -cne 'unknown') { return '' }
    return ' EC2Launch''s configuration was not understood and was left alone, so Amazon''s wallpaper is taken off at each sign-in instead.'
}

# Takes the task out first, since it would make the shortcut again at the next boot.
function Set-DesktopWallpaperPart {
    $task = Get-DesktopWallpaperTask (Read-DesktopLaunchConfig)
    if ($task.State -ceq 'one') { [void](Write-DesktopLaunchConfig $task.Without) }
    if (Test-DesktopWallpaperShortcut) { [void](Remove-DesktopWallpaperShortcut) }
}

# --- The desktop's size -----------------------------------------------------------------------------------------------------

# A size from its text, or $null when the text is of another shape. Fault is for the kept size alone.
function ConvertTo-DesktopSize([string]$Text) {
    $match = [regex]::Match($Text, '\A([1-9][0-9]{2,4})x([1-9][0-9]{2,4})\z')
    if (-not $match.Success) { return $null }
    $width = [int]$match.Groups[1].Value
    $height = [int]$match.Groups[2].Value
    return [pscustomobject]@{ Width = $width; Height = $height; Text = $Text; Words = "$width by $height"; Fault = $null }
}

# The sizes a desktop MAY have, all of which DCV's screen takes. This is the one place that says so. DCV rounds, cuts or
# breaks on others, and says nothing of it.
$sizeRuleWords = 'the width and the height MUST be even numbers, the width 640 to 4096 and the height 480 to 2160, and the shape no wider than 32 to 9'
function Test-DesktopSizeRule($Wanted) {
    if ($null -eq $Wanted -or $Wanted.Width % 2 -ne 0 -or $Wanted.Height % 2 -ne 0) { return $false }
    if ($Wanted.Width -lt 640 -or $Wanted.Width -gt 4096 -or $Wanted.Height -lt 480 -or $Wanted.Height -gt 2160) { return $false }
    return $Wanted.Width * 9 -le $Wanted.Height * 32
}

# The size that is kept. A file with anything else in it is a fault, never no file, and the desktop has the default
# until it is put right.
function Get-DesktopKeptSize {
    $text = Read-DesktopKeptSize
    if ($null -eq $text) { return ConvertTo-DesktopSize $defaultSize }
    $kept = $(if ($text.EndsWith([char]10)) { ConvertTo-DesktopSize $text.Substring(0, $text.Length - 1) })
    if (Test-DesktopSizeRule $kept) { return $kept }
    $kept = ConvertTo-DesktopSize $defaultSize
    $kept.Fault = "the file $keptSizePath does not hold a size that the desktop can have, so $defaultSize is used"
    return $kept
}

# The same text as agentspace-dcv.ps1 makes for DCV's setting.
function Format-DesktopDcvLayout($Wanted) { return "[{'w':<$($Wanted.Width)>, 'h':<$($Wanted.Height)>, 'x':<0>, 'y':<0>}]" }

# --- The sign-in's step, on the desktop ---------------------------------------------------------------------------------

# gpu or dcv, or nothing for a screen that MUST NOT stay on.
function Get-DesktopScreenKind($Screen) {
    foreach ($kind in $acceptedScreens.Keys) { if ([string]$Screen.Id -match $acceptedScreens[$kind]) { return $kind } }
    return $null
}
function Test-DesktopScreenSize($Screen, $Wanted) { return $Screen.Width -eq $Wanted.Width -and $Screen.Height -eq $Wanted.Height }

# What was answered for a screen that was changed, in words, and nothing for one that was not. Of DCV's only the size is
# ever changed, by DCV's command.
function Format-DesktopScreenCode($Screen, $Codes) {
    if (-not $Codes.ContainsKey([string]$Screen.Id)) { return '' }
    $asked = $(if ((Get-DesktopScreenKind $Screen) -ceq 'dcv') { 'dcv.exe' } else { 'ChangeDisplaySettingsExW' })
    return " ($asked gave $($Codes[[string]$Screen.Id]))"
}

# What is wrong with the screens, in words. $Codes holds what was answered for each screen that was changed.
function Get-DesktopScreenFaults($Screens, $Codes, $Wanted) {
    $right = @($Screens | Where-Object { $null -ne (Get-DesktopScreenKind $_) })
    if ($right.Count -eq 0) { return 'the desktop has neither the NVIDIA device''s screen nor DCV''s' }
    foreach ($screen in $Screens) {
        if ($null -eq (Get-DesktopScreenKind $screen)) {
            "a screen that is neither the NVIDIA device's nor DCV's stays on: $($screen.Words)$(Format-DesktopScreenCode $screen $Codes)"
        } elseif (-not (Test-DesktopScreenSize $screen $Wanted)) {
            "the screen is $($screen.Width) by $($screen.Height) and not $($Wanted.Words)$(Format-DesktopScreenCode $screen $Codes)"
        }
    }
}
# Whether a note's words are the line above and nothing else, for one screen or for several.
function Test-DesktopSizeFaultAlone([string]$Words) {
    return $Words -cmatch '\A(the screen is \d+ by \d+ and not \d+ by \d+( \([^()]*\))?(; |\z))+\z'
}

# Counts one more try at the same thing, and says whether it MAY be made.
function Add-DesktopTry($Run, [string]$What) {
    $Run.Tries[$What] = 1 + [int]$Run.Tries[$What]
    return $Run.Tries[$What] -le $mostTries
}

# One look at the screens, with the NVIDIA device at work. It changes nothing when all is well. Faults are what it saw
# last, after its own changes, and Changed says whether it made any.
function Step-DesktopScreens($Run, $Wanted) {
    $changed = $false
    if ((Get-DesktopBasicAdapter) -ceq 'on' -and (Add-DesktopTry $Run 'adapter')) {
        $changed = $true
        [void](Disable-DesktopBasicAdapter)
    }
    $screens = @(Get-DesktopScreens)
    $keep = $null
    # Screens are counted by device ID: one that comes back may have another name.
    foreach ($kind in $acceptedScreens.Keys) {
        $these = @($screens | Where-Object { (Get-DesktopScreenKind $_) -ceq $kind })
        if ($null -eq $keep -and $these.Count -gt 0) { $keep = $these[0].Name }
        foreach ($same in @($these | Where-Object { -not (Test-DesktopScreenSize $_ $Wanted) } | Group-Object { [string]$_.Id })) {
            # Each size has tries of its own, since a new one can be asked for while the step runs.
            $try = 'size ' + $Wanted.Text + ' ' + $same.Name
            if ([int]$Run.Tries[$try] -ge $mostTries) { continue }
            $changed = $true
            $codes = @(foreach ($screen in $same.Group) { Set-DesktopScreenSize $screen.Name $Wanted.Width $Wanted.Height $kind })
            $Run.Codes[$same.Name] = $codes -join ', '
            # A size that is refused changes nothing, so it cannot flicker, and a driver that is late takes it later.
            if ($codes -contains 0) { [void](Add-DesktopTry $Run $try) }
        }
    }
    # With no right screen on, a wrong one stays, since it is the only one.
    if ($null -ne $keep) {
        foreach ($same in @($screens | Where-Object { $null -eq (Get-DesktopScreenKind $_) } | Group-Object { [string]$_.Id })) {
            if (-not (Add-DesktopTry $Run ('screen ' + $same.Name))) { continue }
            $changed = $true
            foreach ($screen in $same.Group) { $Run.Codes[$same.Name] = Disable-DesktopScreen $screen.Name $keep }
        }
    }
    if ($changed) { $screens = @(Get-DesktopScreens) }
    $faults = @(Get-DesktopScreenFaults $screens $Run.Codes $Wanted)
    if ((Get-DesktopBasicAdapter) -ceq 'on') { $faults += 'Windows'' basic display adapter stays on' }
    return [pscustomobject]@{ Faults = $faults; Changed = $changed }
}

function Test-DesktopAmazonWallpaper { return [IO.Path]::GetFileName((Get-DesktopWallpaper)) -ieq $amazonImage }

# Takes Amazon's wallpaper off and deletes its picture. Any other wallpaper stays.
function Step-DesktopWallpaper($Run) {
    $changed = $false
    try {
        if (Test-DesktopAmazonWallpaper) {
            $changed = $true
            $Run.Image = Get-DesktopWallpaper
            [void](Set-DesktopPlainBackground)
            if (Test-DesktopAmazonWallpaper) { return [pscustomobject]@{ Faults = @('Amazon''s wallpaper, which shows the instance''s details, stays on the desktop'); Changed = $changed } }
        }
        if ($null -ne $Run.Image) {
            [void](Remove-DesktopWallpaperImage $Run.Image)
            $Run.Image = $null
        }
    } catch { return [pscustomobject]@{ Faults = @('Amazon''s wallpaper could not be taken off: ' + (Format-DesktopError $_)); Changed = $changed } }
    return [pscustomobject]@{ Faults = @(); Changed = $changed }
}

# Turns the screen saver off, once it can. Gives the words of a failure, or nothing.
function Step-DesktopSaver($Run) {
    if ($Run.SaverOff) { return }
    try {
        [void](Disable-DesktopSaver)
        $Run.SaverOff = $true
    } catch { return 'the screen saver could not be turned off: ' + (Format-DesktopError $_) }
}

# Looks every 5 seconds until 5 minutes have gone, since a screen can come on long after the sign-in, and notes what it
# saw whenever that changes. Windows can undo a change within a second, so a look on which the step changed anything
# MUST NOT count as a good one; right is noted after three good looks in a row, and lost with the first that is not.
# The driver may come up after the sign-in too, so an NVIDIA device that does not work is given 3 looks before the
# basic adapter is turned back on.
# Settling is a last look that found no fault, with three good ones in a row still to come. Then, and only then, it goes
# on past the 5 minutes, so that a change in its last looks is not left as one that is looked at again.
function Invoke-DesktopSignIn {
    $run = @{ Tries = @{}; Codes = @{}; Image = $null; SaverOff = $false }
    $noted = ''
    $good = 0
    $broken = 0
    $started = Get-DesktopUptime
    $settling = $false
    while ((Get-DesktopUptime) - $started -lt $signInSeconds + $(if ($settling) { $settleSeconds } else { 0 })) {
        $faults = @()
        $changed = $false
        $state = 'waiting'
        try {
            $faults += @(Step-DesktopSaver $run)
            $wall = Step-DesktopWallpaper $run
            $faults += $wall.Faults
            $changed = $wall.Changed
            if ((Get-DesktopGpu) -ceq 'works') {
                $broken = 0
                $kept = Get-DesktopKeptSize
                $look = Step-DesktopScreens $run $kept
                $state = 'wrong'
                $faults += $look.Faults
                $changed = $changed -or $look.Changed
            } else {
                $broken++
                $faults += 'the NVIDIA device did not work at the sign-in'
                if ($broken -ge 3 -and (Get-DesktopBasicAdapter) -ceq 'off') { [void](Enable-DesktopBasicAdapter) }
            }
        } catch {
            $state = 'waiting'
            $faults += 'the sign-in''s step failed with ' + (Format-DesktopError $_)
        }
        if ($faults.Count -eq 0 -and -not $changed) { $good++ } else { $good = 0 }
        $words = $faults -join '; '
        if ($changed -and $faults.Count -eq 0) { $words = 'the desktop was just put right, and is looked at again' }
        if ($good -ge 3) { $state = 'right'; $words = $kept.Words }
        if (($good -eq 0 -or $good -ge 3) -and $noted -cne ($state + ' ' + $words)) {
            Write-DesktopScreenNote $state $words
            $noted = $state + ' ' + $words
        }
        $settling = $faults.Count -eq 0 -and $good -lt 3
        Start-DesktopWait 5
    }
    if ($settling) {
        Write-DesktopScreenNote 'wrong' 'the desktop changed in the step''s last looks, and was not seen to stay right'
        return 10
    }
    if ($noted.StartsWith('right ')) { return 0 }
    return 10
}

# --- The size, asked for on the desktop ------------------------------------------------------------------------------------

# In agentspace-desktop's name, since that is what was run.
function Write-DesktopSizeError([string]$Text) { [Console]::Error.WriteLine('agentspace-desktop: ' + $Text) }

function Get-DesktopRightScreens { return @(Get-DesktopScreens | Where-Object { $null -ne (Get-DesktopScreenKind $_) }) }

# The size the desktop has now, on stdout. With two screens on, one that has not the kept size is the one to tell.
function Show-DesktopSize {
    $screens = @(Get-DesktopRightScreens)
    if ($screens.Count -eq 0) {
        Write-DesktopSizeError 'The size cannot be told: the desktop has neither the NVIDIA device''s screen nor DCV''s.'
        return 1
    }
    $kept = Get-DesktopKeptSize
    $other = @($screens | Where-Object { -not (Test-DesktopScreenSize $_ $kept) })
    $shown = @($other + $screens)[0]
    [Console]::Out.Write("$($shown.Width)x$($shown.Height)`n")
    if ($null -ne $kept.Fault) { Write-DesktopSizeError ('No size is kept: ' + $kept.Fault + '.'); return 1 }
    if ($other.Count -eq 0) { return 0 }
    Write-DesktopSizeError "The size that was asked for is $($kept.Text). A connected viewer can be why the desktop has another one now."
    return 1
}

# Looks 1 second apart until three in a row were good, and says whether they were.
function Wait-DesktopGoodLooks([scriptblock]$Look) {
    $goodLooks = 0
    $ends = (Get-DesktopUptime) + $sizeSeconds
    while ((Get-DesktopUptime) -lt $ends) {
        if (& $Look) { $goodLooks++ } else { $goodLooks = 0 }
        if ($goodLooks -ge 3) { return $true }
        Start-DesktopWait 1
    }
    return $false
}

function Format-DesktopScreens($Screens) { return @($Screens | ForEach-Object { "$($_.Id) $($_.Width)x$($_.Height)" } | Sort-Object) -join '|' }

# Sets the size, or changes nothing and returns why not, in words. The file goes first, so that a sign-in's step that
# still runs follows it and does not put the old size back.
function Set-DesktopSize($Wanted) {
    if ((Get-DesktopGpu) -cne 'works') { return 'the NVIDIA device does not work' }
    $before = @(Get-DesktopRightScreens)
    if ($before.Count -eq 0) { return 'the desktop has neither the NVIDIA device''s screen nor DCV''s' }
    # What Windows lists counts for the NVIDIA device's screens alone. DCV's takes every size that passed the rule.
    $takes = $null
    foreach ($screen in @($before | Where-Object { (Get-DesktopScreenKind $_) -ceq 'gpu' })) {
        $listed = @(Get-DesktopScreenSizes $screen.Name)
        $takes = @($(if ($null -eq $takes) { $listed } else { $takes }) | Where-Object { $listed -ccontains $_ -and (Test-DesktopSizeRule (ConvertTo-DesktopSize $_)) })
    }
    if ($null -ne $takes -and $takes -cnotcontains $Wanted.Text) { return 'the NVIDIA device''s screen does not take it. It takes ' + $(if ($takes.Count -gt 0) { $takes -join ', ' } else { 'no size that is allowed' }) }

    $textBefore = Read-DesktopKeptSize
    $layoutBefore = Read-DesktopDcvLayout
    $run = @{ Tries = @{}; Codes = @{} }
    [void](Write-DesktopKeptSize ($Wanted.Text + "`n"))
    try {
        if ($null -ne $layoutBefore) { [void](Write-DesktopDcvLayout (Format-DesktopDcvLayout $Wanted)) }
        # A screen that goes back is set again, with as many tries as the sign-in's step gives it.
        $set = Wait-DesktopGoodLooks {
            $on = @(Get-DesktopRightScreens)
            $wrong = @($on | Where-Object { -not (Test-DesktopScreenSize $_ $Wanted) })
            foreach ($screen in $wrong) {
                if (Add-DesktopTry $run ([string]$screen.Name)) { $run.Codes[[string]$screen.Id] = Set-DesktopScreenSize $screen.Name $Wanted.Width $Wanted.Height (Get-DesktopScreenKind $screen) }
            }
            $on.Count -gt 0 -and $wrong.Count -eq 0
        }
        if ($set) {
            # A note that says anything else is wrong MUST stay, since this step has not looked at that.
            $note = Get-DesktopScreenNote
            if ($note.State -ceq 'right' -or ($note.State -ceq 'wrong' -and (Test-DesktopSizeFaultAlone $note.Words))) { Write-DesktopScreenNote 'right' $Wanted.Words }
            return $null
        }
        $why = @(Get-DesktopScreenFaults @(Get-DesktopScreens) $run.Codes $Wanted) -join '; '
        if ($why -ceq '') { $why = 'the screen did not keep it' }
    } catch { $why = 'this failed with ' + (Format-DesktopError $_) }

    # Each on its own, so that one that fails keeps no other from being put back.
    $lost = $false
    try { [void](Write-DesktopKeptSize $textBefore) } catch { $lost = $true }
    try { if ($null -ne $layoutBefore -and (Read-DesktopDcvLayout) -cne $layoutBefore) { [void](Write-DesktopDcvLayout $layoutBefore) } } catch { $lost = $true }
    $asBefore = Format-DesktopScreens $before
    try {
        if ((Format-DesktopScreens @(Get-DesktopRightScreens)) -cne $asBefore) {
            foreach ($screen in $before) { [void](Set-DesktopScreenSize $screen.Name $screen.Width $screen.Height (Get-DesktopScreenKind $screen)) }
        }
        $back = Wait-DesktopGoodLooks { (Format-DesktopScreens @(Get-DesktopRightScreens)) -ceq $asBefore }
    } catch { $back = $false }
    if ($lost) { return $why + '. The size that is kept, or DCV''s setting, could not be put back as it was, so a size MUST be set again' }
    if ($back) { return $why + '. Everything is as it was before' }
    return $why + '. The desktop could not be put back as it was, so this host MUST be restarted to put it right'
}

function Invoke-DesktopSize([string]$Asked) {
    try {
        if ($Asked -ceq '') { return Show-DesktopSize }
        $wanted = ConvertTo-DesktopSize $Asked
        if (-not (Test-DesktopSizeRule $wanted)) {
            Write-DesktopSizeError "The size was not set to ${Asked}: $sizeRuleWords."
            return 1
        }
        if (-not (Enter-DesktopSizeTurn)) {
            Write-DesktopSizeError "The size was not set to ${Asked}: another command was still setting one after 30 seconds."
            return 1
        }
        try { $why = Set-DesktopSize $wanted } finally { [void](Exit-DesktopSizeTurn) }
        if ($null -ne $why) { Write-DesktopSizeError "The size was not set to ${Asked}: $why."; return 1 }
        [Console]::Out.Write($Asked + "`n")
        return 0
    } catch {
        Write-DesktopSizeError ('The size could not be read or set: ' + (Format-DesktopError $_) + '. Nothing was changed.')
        return 1
    }
}

# --- The checks ------------------------------------------------------------------------------------------------------------

function Get-DesktopWrongSettings {
    return @($settings | Where-Object { [string](Get-DesktopSetting $_.Path $_.Name) -cne [string]$_.Value })
}
function Get-DesktopWrongValues {
    return @($forbidden | Where-Object { $null -ne (Get-DesktopSetting $_.Path $_.Name) })
}
function Test-DesktopAnyPart([string]$Part) {
    if ($Part -ceq 'wallpaper') { return Test-DesktopWallpaperPart }
    return Test-DesktopPart $Part
}
function Get-DesktopWrongParts {
    return @($parts.Keys | Where-Object { -not (Test-DesktopAnyPart $_) })
}

# Everything that keeps the desktop from working, in words. It changes nothing and waits for nothing.
function Get-DesktopFaults {
    $faults = [Collections.Generic.List[string]]::new()
    $held = Get-DesktopSecretState
    if ($held -ceq 'none') { $faults.Add('no password is held for the sign-in') } elseif ($held -cne 'works') { $faults.Add('the password that is held does not sign agent in') }
    if (-not (Test-DesktopMarker)) { $faults.Add('the password''s setup was not finished') }
    foreach ($row in Get-DesktopWrongValues) { $faults.Add('the registry holds ' + $row.Words) }
    foreach ($words in @(Get-DesktopWrongSettings | ForEach-Object { $_.Words } | Select-Object -Unique)) { $faults.Add('this is not set: ' + $words) }
    foreach ($part in Get-DesktopWrongParts) { $faults.Add('this is not set: ' + $parts[$part]) }
    if (-not (Test-DesktopSignedIn)) { $faults.Add('nobody is signed in at the desktop') }
    if ((Get-DesktopGpu) -cne 'works') { $faults.Add('the NVIDIA device does not work') }
    if ((Get-DesktopBasicAdapter) -ceq 'on') { $faults.Add('Windows'' basic display adapter is on') }
    $kept = Get-DesktopKeptSize
    if ($null -ne $kept.Fault) { $faults.Add($kept.Fault) }
    $note = Get-DesktopScreenNote
    if ($note.State -cne 'right') { $faults.Add($note.Words) } elseif ($note.Words -cne $kept.Words) { $faults.Add("the screen was set to $($note.Words) in this boot, and the size that is kept is $($kept.Words)") }
    return , $faults
}

# The same for the waits of -Install, which one look that fails MUST NOT end: it is a fault, and the wait looks again.
function Get-DesktopFaultsNow {
    try { return , (Get-DesktopFaults) } catch { return , @('what works could not be read, by ' + (Format-DesktopError $_)) }
}

# --- The password, once ---------------------------------------------------------------------------------------------------

# Returns the words of a refusal, or $null when the password is in place. A refusal beside a marker changed nothing.
function Initialize-DesktopPassword {
    $marker = Test-DesktopMarker
    $held = Get-DesktopSecretState
    if ($marker -and $held -ceq 'none') { return 'agent''s password was set before and is no longer held, so it is not set again' }
    if ($marker -and $held -cne 'works') { return 'agent''s password was set before and the one that is held does not sign agent in, so it is not set again' }
    if ($marker) { return $null }
    Write-DesktopBootNote 'RestartNeeded' 'yes'
    # One that does not work may be another program's, so it is never set on the account.
    if ($held -cne 'works') {
        [void](New-DesktopSecret)
        [void](Set-DesktopAccountPassword)
        if ((Get-DesktopSecretState) -cne 'works') { return 'the password was set and does not sign agent in' }
    }
    Write-DesktopMarker
    return $null
}

# --- The four forms ---------------------------------------------------------------------------------------------------------

if ($SignIn) { exit (Invoke-DesktopSignIn) }
if ($Size) { exit (Invoke-DesktopSize $To) }

if ($Check) {
    try {
        if ((Get-DesktopGpu) -ceq 'none') { Write-DesktopLine 'There is no NVIDIA device on this host, so it needs no desktop.'; exit 0 }
        if ($null -ne (Read-DesktopBootNote 'RestartNeeded')) { Write-DesktopLine 'The desktop does not work: a restart is still needed, which an install in this boot asked for.'; exit 10 }
        $faults = Get-DesktopFaults
        $also = Get-DesktopLaunchWords
        $kept = Get-DesktopKeptSize
    } catch {
        Write-DesktopLine ('The desktop could not be checked: ' + (Format-DesktopError $_) + '.')
        exit 10
    }
    if ($faults.Count -gt 0) { Write-DesktopLine ('The desktop does not work: ' + ($faults -join '; ') + '.' + $also); exit 10 }
    Write-DesktopLine "The desktop works: agent is signed in, and its screen was set to $($kept.Words) at this boot's sign-in.$also"
    exit 0
}

$step = 'the look for an NVIDIA device'
try {
    if ((Get-DesktopGpu) -ceq 'none') { Write-DesktopLine 'There is no NVIDIA device on this host, so no desktop was set up.'; exit 0 }
    $step = 'agent''s password'
    $refusal = Initialize-DesktopPassword
    if ($null -ne $refusal) { Write-DesktopLine ('The desktop was not set up: ' + $refusal + '.'); exit 1 }

    # The restart is noted before each change, so that a run that dies part way still asks for it.
    foreach ($row in Get-DesktopWrongValues) {
        $step = $row.Words
        Write-DesktopBootNote 'RestartNeeded' 'yes'
        Remove-DesktopSetting $row.Path $row.Name
    }
    foreach ($row in Get-DesktopWrongSettings) {
        $step = $row.Words
        Write-DesktopBootNote 'RestartNeeded' 'yes'
        Set-DesktopSetting $row.Path $row.Name $row.Value $row.Type
    }
    foreach ($part in Get-DesktopWrongParts) {
        $step = $parts[$part]
        Write-DesktopBootNote 'RestartNeeded' 'yes'
        if ($part -ceq 'wallpaper') { Set-DesktopWallpaperPart } else { Set-DesktopPart $part }
        if (-not (Test-DesktopAnyPart $part)) { Write-DesktopLine ('The desktop was not set up: this was set and did not hold: ' + $step + '.'); exit 1 }
    }

    $step = 'the wallpaper''s shortcut'
    $also = Get-DesktopLaunchWords
    # No restart is noted for it: it can be there again after each boot, and each run would then ask for one more.
    if ($also -cne '' -and (Test-DesktopWallpaperShortcut)) { [void](Remove-DesktopWallpaperShortcut) }

    $step = 'the check'
    if ($null -ne (Read-DesktopBootNote 'RestartNeeded')) { Write-DesktopLine ('The desktop is set up, and a restart is needed before agent is signed in with it.' + $also); exit 3010 }
    # Set up before this boot: the sign-in and its step have until 5 minutes after the boot.
    $faults = Get-DesktopFaultsNow
    while ($faults.Count -gt 0 -and (Get-DesktopUptime) -lt $signInSeconds) {
        Start-DesktopWait 10
        $faults = Get-DesktopFaultsNow
    }
    # A wrong screen may be one that an older script could not set, which the step that is there now can. So it runs
    # once more, with no restart, and its note is the one that counts.
    if ($faults.Count -gt 0 -and (Test-DesktopSignedIn) -and (Get-DesktopScreenNote).State -ceq 'wrong') {
        $step = 'the sign-in''s step, run again'
        Write-DesktopScreenNote 'waiting' 'the sign-in''s step was started again and has not said how the screen is'
        Restart-DesktopScreenStep
        $ends = (Get-DesktopUptime) + $againSeconds
        while ($faults.Count -gt 0 -and (Get-DesktopUptime) -lt $ends) {
            Start-DesktopWait 5
            $faults = Get-DesktopFaultsNow
        }
    }
    if ($faults.Count -eq 0) { Write-DesktopLine ('The desktop is set up and works.' + $also); exit 0 }
    # The sign-in's step ran in this boot, so agent was signed in and is no longer. Windows does it again only at a boot.
    if (-not (Test-DesktopSignedIn) -and (Get-DesktopScreenNote).State -cne 'none') { Write-DesktopLine ('The desktop is set up, and a restart is needed: agent was signed out.' + $also); exit 3010 }
    if (-not (Test-DesktopSignedIn)) { Write-DesktopLine ('The desktop was set up before this boot, and nobody was signed in within 5 minutes of it.' + $also); exit 1 }
    # A driver installed since the sign-in is seen by the next sign-in's step. A step that saw it work and could not
    # set the screen would do no better after a restart, but for a size that a project chose: while DCV does not run, the
    # NVIDIA device's screen may not take it, and only an answer of 3010 lets the run go on to DCV's own install, which
    # mends DCV before the restart. A file that holds no size is all that is wrong when the note is right, and stays so.
    $note = Get-DesktopScreenNote
    $kept = Get-DesktopKeptSize
    $again = $note.State -cne 'wrong' -or ($kept.Text -cne $defaultSize -and (Test-DesktopSizeFaultAlone $note.Words))
    if ($again -and -not ($note.State -ceq 'right' -and $null -ne $kept.Fault)) { Write-DesktopLine ('The desktop is set up, and a restart is needed: ' + ($faults -join '; ') + '.' + $also); exit 3010 }
    Write-DesktopLine ('The desktop is set up and does not work: ' + ($faults -join '; ') + '.' + $also)
    exit 1
} catch {
    Write-DesktopLine ('The desktop was not set up: this failed with ' + (Format-DesktopError $_) + ': ' + $step + '.')
    exit 1
}
