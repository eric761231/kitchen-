@echo off
chcp 65001 >nul
cd /d "%~dp0"

if not exist "data\kitchen-mysql.sql" (
  echo 找不到 data\kitchen-mysql.sql
  pause
  exit /b 1
)

set "MYSQL_EXE="
where mysql >nul 2>nul && set "MYSQL_EXE=mysql"
if not defined MYSQL_EXE if exist "C:\Program Files\MySQL\MySQL Server 8.0\bin\mysql.exe" set "MYSQL_EXE=C:\Program Files\MySQL\MySQL Server 8.0\bin\mysql.exe"
if not defined MYSQL_EXE (
  echo 找不到 mysql.exe，請改用 SQL 介面匯入 data\kitchen-mysql.sql
  pause
  exit /b 1
)

set "MYSQL_USER=root"
set /p MYSQL_USER=MySQL 帳號（直接 Enter 使用 root）:
if "%MYSQL_USER%"=="" set "MYSQL_USER=root"
set /p MYSQL_PWD=MySQL 密碼:

echo 正在匯入 data\kitchen-mysql.sql 到 MySQL ...
"%MYSQL_EXE%" -h 127.0.0.1 -P 3306 -u "%MYSQL_USER%" --default-character-set=utf8mb4 < "data\kitchen-mysql.sql"
if errorlevel 1 (
  echo 匯入失敗
  pause
  exit /b 1
)
echo 匯入完成。資料庫名稱是 kitchen。
pause
