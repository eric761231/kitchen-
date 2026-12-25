# 安裝開機自動啟動（請用「以系統管理員身分執行」的 PowerShell 執行）
#   powershell -ExecutionPolicy Bypass -File install-tasks.ps1 -NgrokAuthtoken <你的 authtoken>
# 會建立三個排程工作：KitchenBackend、KitchenNgrok（開機啟動、當掉自動重啟）、KitchenBackup（每天 03:00）。
# 移除：Unregister-ScheduledTask -TaskName KitchenBackend,KitchenNgrok,KitchenBackup -Confirm:$false
param(
    [string]$Settings = 'D:\KitchenData\settings.ps1',
    [string]$NgrokAuthtoken = ''
)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path

if (-not ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw '請用系統管理員身分執行'
}
if (-not (Test-Path $Settings)) {
    New-Item -ItemType Directory -Force (Split-Path $Settings) | Out-Null
    Copy-Item (Join-Path $here 'settings.example.ps1') $Settings
    throw "已建立 $Settings，請填好 CorsOrigin 與 NgrokDomain 後再執行一次"
}
. $Settings
foreach ($name in 'CorsOrigin', 'NgrokDomain') {
    if (-not (Get-Variable $name -ValueOnly)) { throw "$Settings 尚未設定 `$$name" }
}
foreach ($exe in $BackendExe, $NgrokExe) {
    if (-not (Test-Path $exe)) { throw "找不到 $exe" }
}

# 自動產生 JWT 金鑰並寫回設定檔
if ($JwtSecret.Length -lt 32) {
    $bytes = New-Object byte[] 32
    [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
    $JwtSecret = -join ($bytes | ForEach-Object { $_.ToString('x2') })
    (Get-Content $Settings -Raw) -replace "\`$JwtSecret\s*=\s*'[^']*'", "`$JwtSecret = '$JwtSecret'" | Set-Content $Settings -Encoding utf8
    Write-Host '已產生 JWT 金鑰'
}

New-Item -ItemType Directory -Force (Join-Path $DataDir 'logs'), (Join-Path $DataDir 'backups') | Out-Null
$ngrokConfig = Join-Path $DataDir 'ngrok.yml'
if ($NgrokAuthtoken) {
    "version: 3`nagent:`n  authtoken: $NgrokAuthtoken`n" | Set-Content $ngrokConfig -Encoding utf8
} elseif (-not (Test-Path $ngrokConfig)) {
    throw '第一次安裝請加上 -NgrokAuthtoken <authtoken>（ngrok 後台 → Your Authtoken）'
}

# 資料資料夾只給系統與管理員存取（內含密鑰與資料庫）
icacls $DataDir /inheritance:r /grant:r 'SYSTEM:(OI)(CI)F' 'Administrators:(OI)(CI)F' | Out-Null

$principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
$restart = New-ScheduledTaskSettingsSet -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) -ExecutionTimeLimit ([TimeSpan]::Zero) -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
function New-PsAction($script) {
    New-ScheduledTaskAction -Execute 'powershell.exe' -Argument "-NoProfile -ExecutionPolicy Bypass -File `"$(Join-Path $here $script)`" -Settings `"$Settings`""
}

Register-ScheduledTask -TaskName KitchenBackend -Action (New-PsAction 'run-backend.ps1') -Trigger (New-ScheduledTaskTrigger -AtStartup) -Principal $principal -Settings $restart -Force | Out-Null
Register-ScheduledTask -TaskName KitchenNgrok -Action (New-PsAction 'run-ngrok.ps1') -Trigger (New-ScheduledTaskTrigger -AtStartup) -Principal $principal -Settings $restart -Force | Out-Null
Register-ScheduledTask -TaskName KitchenBackup -Action (New-PsAction 'backup.ps1') -Trigger (New-ScheduledTaskTrigger -Daily -At 3am) -Principal $principal -Settings (New-ScheduledTaskSettingsSet -StartWhenAvailable) -Force | Out-Null

Start-ScheduledTask KitchenBackend
Start-Sleep 3
Start-ScheduledTask KitchenNgrok
Write-Host "完成。後端：http://127.0.0.1:8081/api/health　對外：https://$NgrokDomain/api/health"
Write-Host "建立第一個管理者：& '$BackendExe' create-user <帳號> <名稱> admin（需先設定 DATABASE_INI=$DataDir\database.ini 與 JWT_SECRET）"
