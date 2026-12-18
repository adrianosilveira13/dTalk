# Use a separate, temporary profile. The optional call uses the debug build's
# loopback server, synthetic microphone and test video, never a desktop capture.
param(
    [Parameter(Mandatory=$true)][string]$Executable,
    [switch]$WithCall
)
$ErrorActionPreference = "Stop"
$Exe = (Get-Item -LiteralPath $Executable).FullName
if ($WithCall -and (Split-Path $Exe -Leaf) -ne "moxim.exe") { throw "Use the debug executable with -WithCall" }
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class TrayCheck {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern uint RegisterWindowMessageW(string msg);
    [StructLayout(LayoutKind.Sequential)]
    struct Identity {public uint size;public IntPtr hwnd;public uint uid;public Guid guid;}
    [StructLayout(LayoutKind.Sequential)]
    struct Bounds {public int left;public int top;public int right;public int bottom;}
    [DllImport("shell32.dll")] static extern int Shell_NotifyIconGetRect(ref Identity id,out Bounds r);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)]
    static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern uint GetMenuItemID(IntPtr menu, int index);
    [StructLayout(LayoutKind.Sequential)]
    struct Bar {public int size;public Bounds rect;public IntPtr menu;public IntPtr window;public int flags;}
    [DllImport("user32.dll")] static extern bool GetMenuBarInfo(IntPtr hwnd, int obj, int child, ref Bar bar);
    public static bool HasCommands(uint pid) {
        IntPtr popup = IntPtr.Zero;
        while ((popup = FindWindowExW(IntPtr.Zero,popup,"#32768",null)) != IntPtr.Zero) {
            uint owner;
            GetWindowThreadProcessId(popup,out owner);
            if (owner != pid) continue;
            var info = new Bar{size=Marshal.SizeOf(typeof(Bar))};
            if (GetMenuBarInfo(popup, -4, 0, ref info) && GetMenuItemID(info.menu,0)==0x4D01
                && GetMenuItemID(info.menu,2)==0x4D02) return true;
        }
        return false;
    }
    public static bool HasIcon(IntPtr hwnd) {
        var id = new Identity{size=(uint)Marshal.SizeOf(typeof(Identity)),hwnd=hwnd,uid=1};
        Bounds r;
        return Shell_NotifyIconGetRect(ref id,out r)>=0;
    }
}
'@
$Root = Join-Path $env:TEMP ("Manga-Tray-" + [Guid]::NewGuid().ToString("N"))
$null = New-Item -ItemType Directory -Path $Root
$Start = New-Object Diagnostics.ProcessStartInfo
$Start.FileName = $Exe
$Start.WorkingDirectory = Split-Path $Exe -Parent
$Start.UseShellExecute = $false
$Start.CreateNoWindow = $true
$Start.EnvironmentVariables['LOCALAPPDATA'] = $Root
if ($WithCall) { $Start.Arguments = "--qa --test=p2p-tray" }
$Client = [Diagnostics.Process]::Start($Start)
$Handle = [IntPtr]::Zero
function Send-MangaCommand([uint32]$Message,[int]$W,[int]$L) {
    if ($Handle -eq [IntPtr]::Zero -or $Client.HasExited -or
        ![TrayCheck]::PostMessageW($Handle,$Message,[IntPtr]$W,[IntPtr]$L)) { throw "Window command failed" }
}
function Wait-MangaVisible([bool]$Visible,[int]$Timeout=4000) {
    $End = [DateTime]::UtcNow.AddMilliseconds($Timeout)
    do {
        if ($Client.HasExited) { throw "Unexpected exit" }
        if ([TrayCheck]::IsWindowVisible($Handle) -eq $Visible -and ![TrayCheck]::IsIconic($Handle)) { return }
        Start-Sleep -Milliseconds 50
    } while ([DateTime]::UtcNow -lt $End)
    throw "Window did not reach visibility $Visible"
}
try {
    $End = [DateTime]::UtcNow.AddSeconds(18)
    do {
        Start-Sleep -Milliseconds 150
        $Client.Refresh()
        if ($Client.HasExited -or [DateTime]::UtcNow -gt $End) { throw "No desktop or tray icon" }
        if ($Client.MainWindowTitle -ceq "Manga") { $Handle = $Client.MainWindowHandle }
    } until ($Handle -ne [IntPtr]::Zero -and [TrayCheck]::HasIcon($Handle))
    Wait-MangaVisible $true
    if ($WithCall) {
        Wait-MangaVisible $false 12000
        if (![TrayCheck]::HasIcon($Handle)) { throw "Lost icon after X" }
        Start-Sleep -Milliseconds 1850
        Send-MangaCommand 0x8365 1 0x202
        Wait-MangaVisible $true
        if (!$Client.WaitForExit(10000) -or $Client.ExitCode -ne 0) { throw "Debug trial did not end" }
        $Lab = Join-Path $Root "MoximStudio-QA"
        $Snapshots = @(Get-Content -LiteralPath "$Lab\navigation.jsonl" | ForEach-Object { $_ | ConvertFrom-Json } |
            Where-Object { $_.tag -in @("tray-live","tray-return") -and $_.calling -gt 0 -and $_.mics -eq 1 -and $_.broadcasts -eq 1 -and $_.connected -eq 1 })
        if ($Snapshots.Count -ne 2 -or !(Select-String -LiteralPath "$Lab\ui-events.log" -Pattern "hidden voice=[1-9].*connected=true live=Some" -Quiet)) {
            throw "Call and test video were not present throughout the trial"
        }
        Write-Output "PASS: title bar X hid the window, synthetic voice and sharing remained active, tray click restored both"
    } else {
        Start-Sleep -Milliseconds 400
        Send-MangaCommand 0x112 0xF060 0
        Wait-MangaVisible $false
        if (![TrayCheck]::HasIcon($Handle)) { throw "No icon after Alt+F4" }
        Send-MangaCommand 0x8365 1 0x202
        Wait-MangaVisible $true
        Send-MangaCommand 0x10 0 0
        Wait-MangaVisible $false
        Send-MangaCommand ([TrayCheck]::RegisterWindowMessageW("TaskbarCreated")) 0 0
        Start-Sleep -Milliseconds 300
        if (![TrayCheck]::HasIcon($Handle)) { throw "No icon after taskbar refresh" }
        $Second = [Diagnostics.Process]::Start($Start)
        if (!$Second.WaitForExit(6000) -or $Second.ExitCode -ne 0) { throw "Second launch stayed open" }
        $Second.Dispose()
        Wait-MangaVisible $true
        Send-MangaCommand 0x10 0 0
        Wait-MangaVisible $false
        # Inspect the native menu of this hidden client only. Do not move
        # the pointer or send any global input to the desktop.
        Send-MangaCommand 0x8365 1 0x205
        try {
            $End = [DateTime]::UtcNow.AddSeconds(3)
            while (![TrayCheck]::HasCommands($Client.Id)) {
                if ([DateTime]::UtcNow -gt $End) {throw "Tray menu missing Open or Quit"}
                Start-Sleep -Milliseconds 30
            }
        } finally {
            Send-MangaCommand 0x1F 0 0
        }
        Send-MangaCommand 0x111 0x4D01 0
        Wait-MangaVisible $true
        Send-MangaCommand 0x10 0 0
        Wait-MangaVisible $false
        Send-MangaCommand 0x111 0x4D02 0
        if (!$Client.WaitForExit(12000) -or $Client.ExitCode -ne 0) { throw "Explicit Quit failed" }
        Write-Output "PASS: tray icon, Alt+F4, close request, shell refresh, single-instance restore, native menu, Open and Quit"
    }
    if ([TrayCheck]::HasIcon($Handle)) { throw "Icon left behind on exit" }
} finally {
    if (!$Client.HasExited -and $Handle -ne [IntPtr]::Zero) {
        Send-MangaCommand 0x111 0x4D02 0
        [void]$Client.WaitForExit(12000)
    }
    if ($Client.HasExited -and (Split-Path $Root -Leaf) -match '^Manga-Tray-[a-f0-9]{32}$') {
        Remove-Item -Recurse -Force -LiteralPath $Root
    }
    $Client.Dispose()
}
