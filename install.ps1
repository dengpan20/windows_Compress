$ErrorActionPreference = 'Stop'

$projectRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
$releaseExe = Join-Path $projectRoot 'target\release\winc.exe'

if (-not (Test-Path -LiteralPath $releaseExe)) {
    Write-Host '正在构建 WinC（Release）...'
    cargo build --release --manifest-path (Join-Path $projectRoot 'Cargo.toml')
}

if (-not (Test-Path -LiteralPath $releaseExe)) {
    throw "未找到 $releaseExe"
}

$exe = (Resolve-Path -LiteralPath $releaseExe).Path
$base = 'HKCU:\Software\Classes\*\shell'
$hereKey = Join-Path $base 'WinC.ExtractHere'
$folderKey = Join-Path $base 'WinC.ExtractFolder'

New-Item -Path $hereKey -Force | Out-Null
New-Item -Path $folderKey -Force | Out-Null
New-Item -Path (Join-Path $hereKey 'command') -Force | Out-Null
New-Item -Path (Join-Path $folderKey 'command') -Force | Out-Null

Set-ItemProperty -LiteralPath $hereKey -Name '(default)' -Value 'WinC：解压到此处'
Set-ItemProperty -LiteralPath $hereKey -Name 'Icon' -Value $exe
Set-ItemProperty -LiteralPath (Join-Path $hereKey 'command') -Name '(default)' -Value ('"{0}" --extract-here "%1"' -f $exe)

Set-ItemProperty -LiteralPath $folderKey -Name '(default)' -Value 'WinC：解压到文件夹'
Set-ItemProperty -LiteralPath $folderKey -Name 'Icon' -Value $exe
Set-ItemProperty -LiteralPath (Join-Path $folderKey 'command') -Name '(default)' -Value ('"{0}" --extract-folder "%1"' -f $exe)

Write-Host '安装完成：现在可以在压缩包上右键使用 WinC。'
Write-Host '提示：请安装 7-Zip，或将 7z.exe/7zz.exe 放到 winc.exe 同目录以启用更多格式。'
