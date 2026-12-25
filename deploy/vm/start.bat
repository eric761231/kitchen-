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

if not exist "data\database.ini" copy /Y "%~dp0database.ini" "data\database.ini" >nul
findstr /I /C:"file =" /C:"file=" "data\database.ini" >nul
if not errorlevel 1 (
  echo data\database.ini 仍指向 SQLite。請改成 MySQL 的 host、port、user、password、database。
  pause
  exit /b 1
)
findstr /R /C:"password[ ]*=[ ]*$" "data\database.ini" >nul
if not errorlevel 1 (
  echo data\database.ini 的 password 是空的。請填入 MySQL 密碼後再執行 start.bat。
  echo start.bat 只讀這個檔：%~dp0data\database.ini
  pause
  exit /b 1
)
set /p JWT_SECRET=<data\jwt-secret.txt
set "DATABASE_INI=%~dp0data\database.ini"
echo 讀取設定：%DATABASE_INI%
for /f "tokens=1,* delims==" %%A in ('findstr /I /B /C:"user" "data\database.ini"') do echo MySQL 帳號：%%B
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
