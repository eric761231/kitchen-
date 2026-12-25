@echo off
chcp 65001 >nul
cd /d "%~dp0"

if "%~4"=="" (
  echo 用法：create-user.bat 帳號 顯示名稱 admin或buyer或member 密碼 [員工編號]
  pause
  exit /b 1
)
if not exist "kitchen-backend.exe" (
  echo 找不到 kitchen-backend.exe
  pause
  exit /b 1
)
if not exist "data\jwt-secret.txt" (
  echo 找不到 data\jwt-secret.txt，請先執行 start.bat
  pause
  exit /b 1
)

set /p JWT_SECRET=<data\jwt-secret.txt
if not exist "data\database.ini" (
  echo 找不到 data\database.ini，請先執行 start.bat
  pause
  exit /b 1
)
set "DATABASE_INI=%~dp0data\database.ini"

if "%~5"=="" (
  kitchen-backend.exe create-user "%~1" "%~2" "%~3" "%~4"
) else (
  kitchen-backend.exe create-user "%~1" "%~2" "%~3" "%~4" "%~5"
)
echo.
pause
