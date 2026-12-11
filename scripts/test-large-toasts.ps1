#Requires -PSEdition Desktop
# Manual test for CHECKLIST C-04 / C-15 / C-23 (docs/poc/phase2-large-toasts.md).
# Sends large toasts and prints the rects of the shell toast window seen by poc_probe.
# With -Anchor it also runs a portable copy of the release resident exe.
# Build first:  cargo build --release; cargo build -p platform --example poc_probe
param(
    [int]$Count = 1,
    [ValidateSet('', 'top-center', 'bottom-left', 'bottom-right')][string]$Anchor = '',
    [string]$Monitor = 'primary',
    [int]$Seconds = 45,
    [string]$WorkDir = (Join-Path $env:TEMP 'cwm-large-toasts'),
    [switch]$Force  # run even if Windows reports that banners are suppressed
)
$ErrorActionPreference = 'Stop'
$target = Join-Path (Split-Path $PSScriptRoot) 'target'
$null = New-Item -ItemType Directory -Force $WorkDir

Add-Type 'using System.Runtime.InteropServices;public class Quns{[DllImport("shell32.dll")]public static extern int SHQueryUserNotificationState(out int s);}'
$state = 0
$null = [Quns]::SHQueryUserNotificationState([ref]$state)
"notification state=$state (5 = banners are shown)"
if ($state -ne 5 -and -not $Force) { 'Banners are suppressed (full screen app?). Nothing sent.'; return }

$png = Join-Path $WorkDir 'hero.png'
Add-Type -AssemblyName System.Drawing
$bitmap = New-Object Drawing.Bitmap 728, 360
$graphics = [Drawing.Graphics]::FromImage($bitmap)
$graphics.Clear([Drawing.Color]::SteelBlue)
$graphics.Dispose()
$bitmap.Save($png, [Drawing.Imaging.ImageFormat]::Png)
$bitmap.Dispose()

$null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
$null = [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom, ContentType = WindowsRuntime]
$appId = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'
$notifier = [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($appId)
$long = 'cwm layout test body. ' * 20
$xmlText = @"
<toast><visual><binding template='ToastGeneric'>
<image placement='hero' src='$(([Uri]$png).AbsoluteUri)'/>
<text>cwm large toast</text><text>$long</text><text>$long</text>
</binding></visual>
<actions>
<input id='t' type='text' placeHolderContent='reply'/>
<input id='s' type='selection' defaultInput='a'><selection id='a' content='A'/><selection id='b' content='B'/></input>
<action content='1' arguments='1' activationType='background'/>
<action content='2' arguments='2' activationType='background'/>
<action content='3' arguments='3' activationType='background'/>
<action content='4' arguments='4' activationType='background'/>
<action content='5' arguments='5' activationType='background'/>
</actions><audio silent='true'/></toast>
"@

$log = Join-Path $WorkDir 'probe.log'
$app = $null
$probe = $null
try {
    if ($Anchor) {
        # config.ini next to the exe = portable mode: nothing is written to %APPDATA%.
        Copy-Item (Join-Path $target 'release\custom-windows-message.exe') $WorkDir -Force
        Set-Content (Join-Path $WorkDir 'config.ini') "anchor = $Anchor`noffset_y = 0`nmonitor = $Monitor" -Encoding ascii
        $app = Start-Process (Join-Path $WorkDir 'custom-windows-message.exe') -PassThru
        Start-Sleep -Seconds 1
        if ($app.HasExited) { throw 'resident exe exited (is another instance running?)' }
        "resident pid=$($app.Id)"
    }
    $probe = Start-Process (Join-Path $target 'debug\examples\poc_probe.exe') -ArgumentList "--seconds $Seconds" -RedirectStandardOutput $log -WindowStyle Hidden -PassThru
    Start-Sleep -Seconds 1
    for ($i = 1; $i -le $Count; $i++) {
        $xml = New-Object Windows.Data.Xml.Dom.XmlDocument
        $xml.LoadXml($xmlText)
        $toast = New-Object Windows.UI.Notifications.ToastNotification $xml
        $toast.Group = 'cwm-test'
        $toast.Tag = "$i"
        $notifier.Show($toast)
    }
    $probe.WaitForExit()
}
finally {
    if ($probe -and -not $probe.HasExited) { Stop-Process -Id $probe.Id }
    if ($app -and -not $app.HasExited) { Stop-Process -Id $app.Id }
    [Windows.UI.Notifications.ToastNotificationManager]::History.RemoveGroup('cwm-test', $appId)
}

# Only the shell's windows are printed; the raw log (other apps' class names) is deleted.
$last = @{}
$changes = 0
foreach ($line in Get-Content $log) {
    if ($line -notmatch '^\s*(\d+) (\S+).*hwnd=(\S+) .*exe=ShellExperienceHost\.exe .*rect=\((-?\d+),(-?\d+),(-?\d+),(-?\d+)\).*cloaked=(\d+)') { continue }
    $position = "$($Matches[4]),$($Matches[5])"
    if ($last[$Matches[3]] -and $last[$Matches[3]] -ne $position) { $changes++ }
    $last[$Matches[3]] = $position
    "{0,7} {1,-14} {2} ({3},{4},{5},{6}) h={7} cloaked={8}" -f $Matches[1], $Matches[2], $Matches[3], $Matches[4], $Matches[5], $Matches[6], $Matches[7], ($Matches[7] - $Matches[5]), $Matches[8]
}
Remove-Item $log
"position changes seen=$changes"
