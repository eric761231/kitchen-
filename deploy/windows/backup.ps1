# 每日備份：線上備份 MySQL，保留最新 30 份（服務執行中也安全）
param([string]$Settings = 'D:\KitchenData\settings.ps1')
$ErrorActionPreference = 'Stop'
. $Settings

$ini = Join-Path $DataDir 'database.ini'
if (-not (Test-Path $ini)) { throw "找不到 $ini。後端只連接 MySQL，請填 host、port、user、password、database" }
$env:DATABASE_INI  = $ini
Remove-Item Env:DATABASE_PATH -ErrorAction SilentlyContinue
$env:JWT_SECRET    = $JwtSecret
& $BackendExe backup (Join-Path $DataDir 'backups') *>> (Join-Path $DataDir "logs\backup.log")
exit $LASTEXITCODE
