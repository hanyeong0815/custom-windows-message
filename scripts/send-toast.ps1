#Requires -PSEdition Desktop
# Raises test toasts for the Phase 0 PoC, using Windows PowerShell's own AppId.
param([int]$Count = 1)

$ErrorActionPreference = 'Stop'
$null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
$null = [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom, ContentType = WindowsRuntime]

$appId = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'
$notifier = [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($appId)

for ($i = 1; $i -le $Count; $i++) {
    $xml = New-Object Windows.Data.Xml.Dom.XmlDocument
    $xml.LoadXml("<toast><visual><binding template='ToastGeneric'><text>PoC test toast</text><text>$i / $Count</text></binding></visual></toast>")
    $notifier.Show((New-Object Windows.UI.Notifications.ToastNotification $xml))
}
