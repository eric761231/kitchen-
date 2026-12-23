# 建立帳號並印出邀請碼（用系統管理員身分執行）
#   powershell -ExecutionPolicy Bypass -File create-user.ps1 <帳號> <顯示名稱> <admin|buyer|member>
param(
    [Parameter(Mandatory)][string]$Username,
    [Parameter(Mandatory)][string]$DisplayName,
    [ValidateSet('admin', 'buyer', 'member')][string]$Role = 'member',
    [string]$Settings = 'D:\KitchenData\settings.ps1'
)
$ErrorActionPreference = 'Stop'
. $Settings
$env:DATABASE_PATH = Join-Path $DataDir 'kitchen.db'
$env:JWT_SECRET    = $JwtSecret
& $BackendExe create-user $Username $DisplayName $Role
