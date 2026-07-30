$ErrorActionPreference = 'Stop'
$keys = @(
    'HKCU:\Software\Classes\*\shell\WinC.ExtractHere',
    'HKCU:\Software\Classes\*\shell\WinC.ExtractFolder',
    'HKCU:\Software\Classes\*\shell\WinC.Compress',
    'HKCU:\Software\Classes\Directory\shell\WinC.Compress'
)
foreach ($key in $keys) {
    if (Test-Path -LiteralPath $key) {
        Remove-Item -LiteralPath $key -Recurse -Force
    }
}
Write-Host 'WinC 右键菜单已移除。'
