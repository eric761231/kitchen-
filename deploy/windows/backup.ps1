# 每日備份：線上備份 SQLite，保留最新 30 份（服務執行中也安全）
param([string]$Settings = 'D:\KitchenData\settings.ps1')
$ErrorActionPreference = 'Stop'
. $Settings

$env:DATABASE_PATH = Join-Path $DataDir 'kitchen.db'
$env:JWT_SECRET    = $JwtSecret
& $BackendExe backup (Join-Path $DataDir 'backups') *>> (Join-Path $DataDir "logs\backup.log")
exit $LASTEXITCODE
