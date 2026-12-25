# 建立帳號（含初始密碼，同事直接用帳號密碼登入；用系統管理員身分執行）
#   powershell -ExecutionPolicy Bypass -File create-user.ps1 <帳號> <顯示名稱> <admin|buyer|member> <密碼> [員工編號]
param(
    [Parameter(Mandatory)][string]$Username,
    [Parameter(Mandatory)][string]$DisplayName,
    [ValidateSet('admin', 'buyer', 'member')][string]$Role = 'member',
    [Parameter(Mandatory)][string]$Password,
    [string]$EmployeeNo = '',
    [string]$Settings = 'D:\KitchenData\settings.ps1'
)
$ErrorActionPreference = 'Stop'
. $Settings
$ini = Join-Path $DataDir 'database.ini'
if (-not (Test-Path $ini)) { throw "找不到 $ini。後端只連接 MySQL，請填 host、port、user、password、database" }
$env:DATABASE_INI  = $ini
Remove-Item Env:DATABASE_PATH -ErrorAction SilentlyContinue
$env:JWT_SECRET    = $JwtSecret
if ($EmployeeNo) { & $BackendExe create-user $Username $DisplayName $Role $Password $EmployeeNo } else { & $BackendExe create-user $Username $DisplayName $Role $Password }
