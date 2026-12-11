# Release binary checks from docs/REQUIREMENTS.md section 10.
# Run after `cargo build --release`. Reads the exes only; never runs them.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$dumpbin = (Get-Command dumpbin.exe -ErrorAction SilentlyContinue).Source
if (-not $dumpbin) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $dumpbin = & $vswhere -latest -products * -find 'VC\Tools\MSVC\**\bin\Hostx64\x64\dumpbin.exe' | Select-Object -First 1
}
if (-not $dumpbin) { throw 'dumpbin.exe not found' }

$network = 'ws2_32|wsock32|mswsock|winhttp|wininet|urlmon|dnsapi|iphlpapi|httpapi|websocket|webio|netapi32'
$failed = $false
foreach ($name in 'custom-windows-message', 'custom-windows-message-settings') {
    $exe = Join-Path $root "target\release\$name.exe"
    $output = & $dumpbin /nologo /dependents $exe
    if ($LASTEXITCODE -ne 0) { throw "dumpbin failed for $name" }
    $dlls = @($output | ForEach-Object { $_.Trim() } | Where-Object { $_ -match '^\S+\.dll$' })
    $bad = @($dlls | Where-Object { $_ -match "^($network)\.dll$|^(vcruntime|msvcp)" })
    $manifest = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe))
    $asInvoker = $manifest -match 'level=["'']asInvoker["'']'
    # /DEPENDENTLOADFLAG:0x800 (System32 only) must have reached the binary.
    $loadFlag = (& $dumpbin /nologo /loadconfig $exe) -match '0800\s+Dependent Load Flag'
    $size = (Get-Item $exe).Length
    "$name : $size bytes, imports: $($dlls -join ', ')"
    if (-not $dlls) { Write-Host "FAIL $name : no imports parsed"; $failed = $true }
    if ($bad) { Write-Host "FAIL $name : forbidden imports $($bad -join ', ')"; $failed = $true }
    if (-not $asInvoker) { Write-Host "FAIL $name : manifest is not asInvoker"; $failed = $true }
    if (-not $loadFlag) { Write-Host "FAIL $name : DependentLoadFlags is not 0x800"; $failed = $true }
    if ($size -gt 1MB) { Write-Host "FAIL $name : larger than 1 MB (NFR-P5)"; $failed = $true }
}
if ($failed) { exit 1 }
'OK'
