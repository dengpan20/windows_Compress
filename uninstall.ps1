$ErrorActionPreference = 'Stop'
$base = 'HKCU:\Software\Classes\*\shell'
foreach ($name in @('WinC.ExtractHere', 'WinC.ExtractFolder')) {
    $key = Join-Path $base $name
    if (Test-Path -LiteralPath $key) {
        Remove-Item -LiteralPath $key -Recurse -Force
    }
}
Write-Host 'WinC 右键菜单已移除。'
