# Installs the app on Windows, starts it and checks what unit tests cannot:
# the key works, the indicator appears, and it never takes focus from the user's app.
# The build machine has no microphone, so the indicator reports that instead of listening.
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot
$setup = Get-ChildItem "$repo\target\x86_64-pc-windows-msvc\release\bundle\nsis\*.exe" | Select-Object -First 1
$install = Start-Process $setup.FullName '/S' -Wait -PassThru
if ($install.ExitCode -ne 0) { throw "The installer failed with code $($install.ExitCode)" }
$exe = "$env:ProgramFiles\ZDR Note Taker\zdr-note-taker.exe"
if (-not (Test-Path $exe)) { throw 'The app is not in Program Files after installing' }
& "$env:ProgramFiles\ZDR Note Taker\llama\llama-server.exe" --version
if ($LASTEXITCODE -ne 0) { throw 'The installed answering engine does not run' }
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class Win {
  public delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  public static IntPtr Find(string title) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { var s = new StringBuilder(256); GetWindowText(h, s, 256); if (s.ToString() == title) found = h; return true; }, IntPtr.Zero);
    return found;
  }
}
'@
Add-Type -AssemblyName System.Windows.Forms
# An older version kept its settings and notes under other names. The first start has to move them.
$documents = [Environment]::GetFolderPath('MyDocuments')
$before = "$env:APPDATA\com.local.zeroaudionotes", "$env:LOCALAPPDATA\com.local.zeroaudionotes", "$documents\ZDR Note Taker\Project"
foreach ($folder in $before) { New-Item -ItemType Directory -Force $folder | Out-Null; 'kept' | Set-Content "$folder\upgrade-test.md" }
$old = "$($before[0])\meeting_minutes.sqlite"
python "$PSScriptRoot\old-database.py" $old
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $old)) { throw 'The old database for this test was not made' }
$app = Start-Process $exe -PassThru
try {
    $pill = [IntPtr]::Zero
    foreach ($i in 1..60) {
        Start-Sleep 1
        $pill = [Win]::Find('ZDR Note Taker dictation')
        if ($pill -ne [IntPtr]::Zero) { break }
    }
    if ($pill -eq [IntPtr]::Zero) { throw 'The dictation indicator was never created' }
    Start-Sleep 5
    if ([Win]::IsWindowVisible($pill)) { throw 'The indicator is visible before the key is pressed' }
    foreach ($folder in "$env:APPDATA\com.local.zdr-note-taker", "$env:LOCALAPPDATA\com.local.zdr-note-taker", "$documents\zdr-note-taker\Project") {
        if (-not (Test-Path "$folder\upgrade-test.md")) { throw "Files of an older version were not moved to $folder" }
    }
    $database = "$env:APPDATA\com.local.zdr-note-taker\meeting_minutes.sqlite"
    if (-not (Test-Path $database)) { throw 'The database of an older version is missing' }
    foreach ($file in Get-ChildItem "$database*") {
        $stream = [IO.File]::Open($file.FullName, 'Open', 'Read', 'ReadWrite, Delete')
        $bytes = New-Object byte[] $stream.Length; [void]$stream.Read($bytes, 0, $bytes.Length); $stream.Close()
        $text = [Text.Encoding]::ASCII.GetString($bytes)
        if ($text.Contains('SQLite format 3') -or $text.Contains('purple walrus')) { throw "$($file.Name) is not encrypted" }
    }
    if (Select-String -Quiet 'The database stays closed' "$env:APPDATA\com.local.zdr-note-taker\logs\*") { throw 'The encrypted database did not open' }
    foreach ($folder in $before) { if (Test-Path $folder) { throw "$folder is still there" } }
    'Settings and notes of an older version were moved, and its database is encrypted.'

    $form = New-Object Windows.Forms.Form -Property @{ Text = 'User app'; TopMost = $true }
    $box = New-Object Windows.Forms.TextBox -Property @{ Dock = 'Fill' }
    $form.Controls.Add($box); $form.Show(); $form.Activate(); $box.Focus() | Out-Null
    [Windows.Forms.Application]::DoEvents(); Start-Sleep 1
    if ([Win]::GetForegroundWindow() -ne $form.Handle) { throw 'The test window did not get focus' }

    function Key($down) { [Win]::keybd_event(0xA5, 0x38, $(if ($down) { 1 } else { 3 }), [UIntPtr]::Zero) } # right Alt
    function Tap { Key $true; Start-Sleep -Milliseconds 80; Key $false }
    function Watch($tenths) { # Was the indicator seen? Focus must stay where it is.
        $seen = $false
        foreach ($i in 1..$tenths) {
            [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 100
            if ([Win]::IsWindowVisible($pill)) { $seen = $true }
            if ([Win]::GetForegroundWindow() -ne $form.Handle) { throw 'The user app lost focus' }
        }
        $seen
    }
    Tap
    if (Watch 12) { throw 'One tap started dictation' }
    [Win]::keybd_event(0x58, 0, 0, [UIntPtr]::Zero); [Win]::keybd_event(0x58, 0, 2, [UIntPtr]::Zero) # x
    Watch 3 | Out-Null
    if ($box.Text -ne 'x') { throw "Typing after a tap gave '$($box.Text)', so right Alt opened the menu" }
    Key $true; $seen = Watch 10; Key $false
    if (-not $seen) { throw 'Holding right Alt did not bring up the indicator' }
    Watch 60 | Out-Null
    if ([Win]::IsWindowVisible($pill)) { throw 'The indicator stayed' }
    Tap; Start-Sleep -Milliseconds 100; Tap
    if (-not (Watch 15)) { throw 'A double tap did not bring up the indicator' }
    if ($box.Text -ne 'x') { throw 'The key leaked a character into the user app' }
    $form.Close()
    if ($app.HasExited) { throw 'The app closed by itself' }
    'The dictation key works, indicator appears, focus stays in the user app.'
} finally {
    if (-not $app.HasExited) { Stop-Process $app -Force }
    Get-ChildItem "$env:APPDATA\com.local.zdr-note-taker\logs" -ErrorAction SilentlyContinue | Get-Content -Tail 60
}

# What an administrator relies on: detect the version, install over it, remove it. All silent.
function Entry {
    Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue |
        Where-Object DisplayName -eq 'ZDR Note Taker'
}
$version = (Get-Content "$repo\frontend\package.json" -Raw | ConvertFrom-Json).version
$entry = Entry
if ($entry.DisplayVersion -ne $version) { throw "Windows lists version '$($entry.DisplayVersion)', not $version" }
"Listed at $($entry.PSPath), removed by $($entry.UninstallString)"
$again = Start-Process $setup.FullName '/S' -Wait -PassThru
if ($again.ExitCode -ne 0 -or -not (Test-Path $exe)) { throw 'Installing over the app failed' }
Start-Process $entry.UninstallString.Trim('"') '/S' -Wait
foreach ($i in 1..60) { if (-not (Test-Path $exe) -and -not (Entry)) { break }; Start-Sleep 1 }
if ((Test-Path $exe) -or (Entry)) { throw 'The silent uninstall left the app behind' }
if (-not (Test-Path $database)) { throw 'Uninstalling deleted the meetings' }
'Silent upgrade and uninstall work, and meetings stay.'
