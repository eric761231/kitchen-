# 打包可直接拷到虛擬機的後端資料夾。
#   powershell -ExecutionPolicy Bypass -File deploy\vm\pack.ps1
#   powershell -ExecutionPolicy Bypass -File deploy\vm\pack.ps1 -Dest D:\somewhere
param(
    [string]$Dest = ''
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (-not $Dest) { $Dest = Join-Path $root 'deploy\vm\package' }
$exe = Join-Path $root 'backend\target\release\kitchen-backend.exe'
$web = Join-Path $root 'app\build\web'
$data = Join-Path $root 'backend\data'
$secret = Join-Path $data 'jwt-secret.txt'

if (-not (Test-Path $exe)) { throw "找不到後端程式：$exe" }
if (-not (Test-Path (Join-Path $web 'index.html'))) { throw "找不到網頁：$web" }
if (-not (Test-Path $secret)) { throw "找不到登入金鑰：$secret" }

if (Test-Path $Dest) { Remove-Item -Recurse -Force $Dest }
New-Item -ItemType Directory -Force (Join-Path $Dest 'data'), (Join-Path $Dest 'web'), (Join-Path $Dest 'backup') | Out-Null

Copy-Item $exe (Join-Path $Dest 'kitchen-backend.exe')
Copy-Item (Join-Path $PSScriptRoot 'start.bat') $Dest
Copy-Item (Join-Path $PSScriptRoot 'backup.bat') $Dest
Copy-Item (Join-Path $PSScriptRoot 'create-user.bat') $Dest
Copy-Item -Recurse (Join-Path $web '*') (Join-Path $Dest 'web')
Copy-Item $secret (Join-Path $Dest 'data\jwt-secret.txt')

$urlFile = Join-Path $data 'public-url.txt'
if (Test-Path $urlFile) { Copy-Item $urlFile (Join-Path $Dest 'data\public-url.txt') }
$corsFile = Join-Path $data 'cors-origin.txt'
if (Test-Path $corsFile) { Copy-Item $corsFile (Join-Path $Dest 'data\cors-origin.txt') }

$db = Join-Path $data 'kitchen.db'
if (Test-Path $db) {
    $env:JWT_SECRET = [IO.File]::ReadAllText($secret).Trim()
    $env:DATABASE_PATH = $db
    $tmp = Join-Path $env:TEMP ('kitchen-pack-' + [guid]::NewGuid().ToString('n'))
    New-Item -ItemType Directory -Force $tmp | Out-Null
    & $exe backup $tmp
    if ($LASTEXITCODE -ne 0) { throw '資料庫備份失敗，無法打包現有資料' }
    $packedDb = Get-ChildItem $tmp -Filter 'kitchen-*.db' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $packedDb) { throw '備份完成但找不到資料庫檔' }
    Copy-Item $packedDb.FullName (Join-Path $Dest 'data\kitchen.db')
    $media = Join-Path $tmp 'media'
    if (Test-Path $media) { Copy-Item -Recurse $media (Join-Path $Dest 'data\media') }
    Remove-Item -Recurse -Force $tmp
}

Write-Host "已打包到 $Dest"
Write-Host "把整個資料夾拷到虛擬機後，執行 start.bat"
