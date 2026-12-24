# 每日備份資料庫與照片到使用者資料夾下的 KitchenBackups（保留最新 30 份，服務執行中也安全）。
param([string]$Dest = (Join-Path $env:USERPROFILE 'KitchenBackups'))
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$data = Join-Path $root 'backend\data'
$exe  = Join-Path $root 'backend\target\release\kitchen-backend.exe'

$env:JWT_SECRET    = [IO.File]::ReadAllText((Join-Path $data 'jwt-secret.txt')).Trim()
$env:DATABASE_PATH = Join-Path $data 'kitchen.db'
New-Item -ItemType Directory -Force $Dest | Out-Null
$log = Join-Path $Dest 'backup.log'
"== $(Get-Date -Format s)" | Add-Content $log
cmd /c "`"$exe`" backup `"$Dest`" >> `"$log`" 2>&1"
exit $LASTEXITCODE
