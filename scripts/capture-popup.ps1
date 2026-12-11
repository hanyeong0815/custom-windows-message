# Collects what FR-12 needs (docs/CHECKLIST.md C-06): class, style and size of the
# windows a messenger shows when a message arrives. Never reads titles or contents,
# keeps nothing on disk, and drops every window of other programs.
#
# Run it, then send yourself a message from another device while it counts down.
param(
    [int]$Seconds = 90,
    [string]$Process = 'LINE|KakaoTalk'
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
$encoding = [Console]::OutputEncoding
try {
    [Console]::OutputEncoding = [Text.Encoding]::UTF8  # the probe writes UTF-8
    cargo build -q -p platform --example poc_probe
    if ($LASTEXITCODE -ne 0) { throw 'build failed' }
    Write-Host "Watching for $Seconds s. Make the messenger window inactive, then send the message now."
    $lines = & (Join-Path $root 'target\debug\examples\poc_probe.exe') --seconds $Seconds
}
finally { [Console]::OutputEncoding = $encoding; Pop-Location }

$pattern = '^\s*\d+ (\S+)\s.*class=(.*?) exe=((?:' + $Process + ')\.exe) style=(\S+) exstyle=(\S+) rect=\((-?\d+),(-?\d+),(-?\d+),(-?\d+)\).*cloaked=(\S+)'
$found = foreach ($line in $lines) {
    if ($line -match $pattern) {
        [pscustomobject]@{
            Event   = $Matches[1]
            Exe     = $Matches[3]
            Class   = $Matches[2]
            Style   = $Matches[4]
            ExStyle = $Matches[5]
            Size    = '{0}x{1}' -f ([int]$Matches[8] - [int]$Matches[6]), ([int]$Matches[9] - [int]$Matches[7])
            At      = '{0},{1}' -f $Matches[6], $Matches[7]
        }
    }
}
if (-not $found) {
    "No window events from: $Process"
    return
}
$found | Group-Object Exe, Class, Style, ExStyle, Size | ForEach-Object {
    $first = $_.Group[0]
    [pscustomobject]@{
        Exe     = $first.Exe
        Class   = $first.Class
        Style   = $first.Style
        ExStyle = $first.ExStyle
        Size    = $first.Size
        At      = $first.At
        Events  = ($_.Group.Event | Select-Object -Unique) -join ','
    }
} | Format-List
