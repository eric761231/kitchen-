# 啟動後端（由排程工作在開機時執行；也可手動執行測試）
param([string]$Settings = 'D:\KitchenData\settings.ps1')
$ErrorActionPreference = 'Stop'
. $Settings

$ini = Join-Path $DataDir 'database.ini'
if (-not (Test-Path $ini)) { throw "找不到 $ini。後端只連接 MySQL，請填 host、port、user、password、database" }
$env:DATABASE_INI  = $ini
Remove-Item Env:DATABASE_PATH -ErrorAction SilentlyContinue
$env:JWT_SECRET    = $JwtSecret
$env:BIND_ADDR     = '127.0.0.1:8081'
$env:CORS_ORIGIN   = $CorsOrigin
$env:RUST_LOG      = 'info'

$logDir = Join-Path $DataDir 'logs'
New-Item -ItemType Directory -Force $logDir | Out-Null
& $BackendExe *>> (Join-Path $logDir "backend-$(Get-Date -Format yyyyMM).log")
exit $LASTEXITCODE
