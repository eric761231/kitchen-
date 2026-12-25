# 登入 Windows 後啟動後端（不需系統管理員）。資料沿用 backend\data；當掉 10 秒後自動重啟。
# 由 install-user-tasks.ps1 建立的排程工作執行。對外網址寫在 backend\data\public-url.txt（可省略）。
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$data = Join-Path $root 'backend\data'
$exe  = Join-Path $root 'backend\target\release\kitchen-backend.exe'
$logs = Join-Path $data 'logs'
New-Item -ItemType Directory -Force $logs | Out-Null

$env:JWT_SECRET    = [IO.File]::ReadAllText((Join-Path $data 'jwt-secret.txt')).Trim()
$ini = Join-Path $data 'database.ini'
if (-not (Test-Path $ini)) { Copy-Item (Join-Path $root 'deploy\vm\database.ini') $ini }
$env:DATABASE_INI  = $ini
Remove-Item Env:DATABASE_PATH -ErrorAction SilentlyContinue
$env:BIND_ADDR     = '127.0.0.1:8081'
$env:WEB_DIR       = Join-Path $root 'app\build\web'
$env:RUST_LOG      = 'info'
$urlFile = Join-Path $data 'public-url.txt'
if (Test-Path $urlFile) { $env:VAPID_SUBJECT = [IO.File]::ReadAllText($urlFile).Trim() }
$corsFile = Join-Path $data 'cors-origin.txt'
if (Test-Path $corsFile) { $env:CORS_ORIGIN = [IO.File]::ReadAllText($corsFile).Trim() }

# 程式的訊息寫在 stderr，不能讓 PowerShell 當成錯誤中斷
$ErrorActionPreference = 'Continue'
while ($true) {
    $log = Join-Path $logs "backend-$(Get-Date -Format yyyyMM).log"
    cmd /c "`"$exe`" >> `"$log`" 2>&1"
    Start-Sleep 10
}
