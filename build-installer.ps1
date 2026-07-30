$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $MyInvocation.MyCommand.Path

Write-Host '正在构建 WinC 主程序...'
cargo build --release --manifest-path (Join-Path $projectRoot 'Cargo.toml') --bin winc

Write-Host '正在生成单文件安装程序...'
cargo build --release --manifest-path (Join-Path $projectRoot 'Cargo.toml') --bin winc-setup

$source = Join-Path $projectRoot 'target\release\winc-setup.exe'
$output = Join-Path $projectRoot 'WinC-Setup.exe'
Copy-Item -LiteralPath $source -Destination $output -Force
Write-Host "完成：$output"
