# 直接在目前的登入視窗啟動（不安裝排程）：由後端同時提供 App 網頁與 API，
# 搭配已經開著、轉到 localhost:8081 的 ngrok，就能用手機測試。按 Ctrl+C 停止。
#
#   powershell -ExecutionPolicy Bypass -File deploy\windows\run-local.ps1
#   powershell -ExecutionPolicy Bypass -File deploy\windows\run-local.ps1 -CreateUser amy,小美,admin,密碼12345
#
# 資料放在 backend\data（不進版本控制）。角色：admin / buyer / member。
param([string[]]$CreateUser, [int]$Port = 8081)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$data = Join-Path $root 'backend\data'
$exe  = Join-Path $root 'backend\target\release\kitchen-backend.exe'
$web  = Join-Path $root 'app\build\web'
if (-not (Test-Path $exe)) { throw '找不到後端程式，請先在 backend 執行 cargo build --release' }
if (-not (Test-Path "$web\index.html")) { throw '找不到 App 網頁，請先在 app 執行 flutter build web' }
New-Item -ItemType Directory -Force $data | Out-Null

# 簽章金鑰只產生一次；換掉的話所有人都要重新登入
$secretFile = Join-Path $data 'jwt-secret.txt'
if (-not (Test-Path $secretFile)) {
    $bytes = New-Object byte[] 32
    [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
    [IO.File]::WriteAllText($secretFile, -join ($bytes | ForEach-Object { $_.ToString('x2') }))
}
$env:JWT_SECRET    = [IO.File]::ReadAllText($secretFile).Trim()
$ini = Join-Path $data 'database.ini'
if (-not (Test-Path $ini)) { Copy-Item (Join-Path $root 'deploy\vm\database.ini') $ini }
$env:DATABASE_INI  = $ini
Remove-Item Env:DATABASE_PATH -ErrorAction SilentlyContinue
$env:BIND_ADDR     = "127.0.0.1:$Port"
$env:WEB_DIR       = $web

# 對外網址由執行中的 ngrok 取得
$url = $null
try {
    $tunnels = (Invoke-RestMethod 'http://127.0.0.1:4040/api/tunnels' -TimeoutSec 3).tunnels
    $url = $tunnels | Where-Object { $_.config.addr -match ":$Port`$" } | Select-Object -First 1 -ExpandProperty public_url
} catch { }
if ($url) { $env:VAPID_SUBJECT = $url } # 推播服務用來識別發送者

if ($CreateUser) {
    $CreateUser = @($CreateUser | ForEach-Object { $_ -split ',' })
    if ($CreateUser.Count -ne 4) { throw '格式：-CreateUser 帳號,顯示名稱,角色,密碼' }
    & $exe create-user $CreateUser[0] $CreateUser[1] $CreateUser[2] $CreateUser[3]
    exit $LASTEXITCODE
}
if ($url) { Write-Host "手機請開：$url" } else { Write-Warning "沒有偵測到轉到 $Port 的 ngrok，目前只能在本機開 http://127.0.0.1:$Port；請把 ngrok 轉送目標改成 localhost:$Port" }
& $exe
exit $LASTEXITCODE
