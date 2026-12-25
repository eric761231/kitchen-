# 每日備份資料庫與照片到使用者資料夾下的 KitchenBackups（保留最新 30 份，服務執行中也安全）。
param([string]$Dest = (Join-Path $env:USERPROFILE 'KitchenBackups'))
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$data = Join-Path $root 'backend\data'
$exe  = Join-Path $root 'backend\target\release\kitchen-backend.exe'

$env:JWT_SECRET    = [IO.File]::ReadAllText((Join-Path $data 'jwt-secret.txt')).Trim()
$ini = Join-Path $data 'database.ini'
if (-not (Test-Path $ini)) { throw "找不到 $ini。後端只連接 MySQL，請填 host、port、user、password、database" }
$env:DATABASE_INI  = $ini
Remove-Item Env:DATABASE_PATH -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $Dest | Out-Null
$log = Join-Path $Dest 'backup.log'
"== $(Get-Date -Format s)" | Add-Content $log
cmd /c "`"$exe`" backup `"$Dest`" >> `"$log`" 2>&1"
exit $LASTEXITCODE
