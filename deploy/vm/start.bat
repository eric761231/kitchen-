@echo off
chcp 65001 >nul
cd /d "%~dp0"

if not exist "kitchen-backend.exe" (
  echo 找不到 kitchen-backend.exe
  pause
  exit /b 1
)
if not exist "web\index.html" (
  echo 找不到 web\index.html
  pause
  exit /b 1
)

if not exist "data" mkdir data
if not exist "data\logs" mkdir data\logs

if not exist "data\jwt-secret.txt" (
  powershell -NoProfile -Command "$b = New-Object byte[] 32; [System.Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($b); [IO.File]::WriteAllText((Join-Path '%~dp0' 'data\jwt-secret.txt'), (-join ($b | ForEach-Object { $_.ToString('x2') })))"
)

set /p JWT_SECRET=<data\jwt-secret.txt
set "DATABASE_PATH=%~dp0data\kitchen.db"
set "WEB_DIR=%~dp0web"
set "BIND_ADDR=0.0.0.0:8081"
set "RUST_LOG=info"
if exist "data\public-url.txt" set /p VAPID_SUBJECT=<data\public-url.txt
if exist "data\cors-origin.txt" set /p CORS_ORIGIN=<data\cors-origin.txt

echo 飽胃站後端啟動中
echo 本機請開 http://127.0.0.1:8081
echo 關閉這個視窗就會停止服務。
echo.
kitchen-backend.exe
echo.
echo 後端已停止，結束代碼 %ERRORLEVEL%
pause
